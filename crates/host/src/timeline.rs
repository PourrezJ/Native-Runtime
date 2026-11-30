//! Diag `ONYX_TIMELINE=<from>-<to>` (seconds since launch): a frame's moments on one clock, from
//! every thread, to build the frame's timeline offline (who waits for whom, and for how long).
//! The crates mark what they see (`mark`): the game's waits and releases (host::waits), its list
//! resets, closes, submits, signals and presents (gfx), our queue threads' holds and submissions
//! and the card's completions (facade). Each mark is a slot of a fixed table taken with one
//! atomic add, written with no lock and no allocation; once the window is over a thread of ours
//! writes `<logs>\<run>.timeline.tsv` (microseconds since launch, thread, its name, what, two
//! numbers). Nothing is marked outside the window or when it is not asked for.

use std::sync::atomic::{AtomicU64, AtomicU8, AtomicUsize, Ordering::*};
use std::sync::OnceLock;
use std::time::Instant;

/// Marks the table holds (beyond them a mark is dropped, and the file says how many were).
const MOST: usize = 1 << 21;

struct Mark {
    /// Microseconds since launch + 1 (0: not yet written).
    t: AtomicU64,
    tid: AtomicU64,
    what: AtomicUsize,
    len: AtomicUsize,
    a: AtomicU64,
    b: AtomicU64,
}

struct Window {
    /// Launch-relative seconds of `t0`.
    base: f64,
    t0: Instant,
    from_us: u64,
    to_us: u64,
    marks: Box<[Mark]>,
}

/// 0: not looked at, 1: off, 2: on.
static STATE: AtomicU8 = AtomicU8::new(0);
static WINDOW: OnceLock<Option<Window>> = OnceLock::new();
static NEXT: AtomicUsize = AtomicUsize::new(0);

#[cfg_attr(windows, link(name = "kernel32", kind = "raw-dylib"))]
extern "win64" {
    fn GetCurrentThreadId() -> u32;
}

fn window() -> Option<&'static Window> {
    WINDOW
        .get_or_init(|| {
            let spec = std::env::var("ONYX_TIMELINE").ok()?;
            let (a, b) = spec.split_once('-')?;
            let (from, to): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
            let base = crate::meter::since_launch();
            let marks = (0..MOST).map(|_| Mark { t: AtomicU64::new(0), tid: AtomicU64::new(0), what: AtomicUsize::new(0), len: AtomicUsize::new(0), a: AtomicU64::new(0), b: AtomicU64::new(0) }).collect();
            let w = Window { base, t0: Instant::now(), from_us: (from * 1e6) as u64, to_us: (to * 1e6) as u64, marks };
            let wait = ((to - base).max(0.0) + 1.0).max(1.0);
            let _ = std::thread::Builder::new().name("host: timeline".into()).spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs_f64(wait));
                write();
            });
            Some(w)
        })
        .as_ref()
}

/// Whether marks are taken (asked for): one load after the first look.
#[inline]
pub fn on() -> bool {
    match STATE.load(Relaxed) {
        1 => false,
        2 => true,
        _ => {
            let on = window().is_some();
            STATE.store(if on { 2 } else { 1 }, Relaxed);
            on
        }
    }
}

fn tid() -> u64 {
    thread_local! {
        static TID: u64 = unsafe { GetCurrentThreadId() } as u64;
    }
    TID.with(|t| *t)
}

/// A moment of the calling thread: `what` with two numbers (an object, a value).
#[inline]
pub fn mark(what: &'static str, a: u64, b: u64) {
    if !on() {
        return;
    }
    mark_slow(what, a, b)
}

#[inline(never)]
fn mark_slow(what: &'static str, a: u64, b: u64) {
    let Some(w) = window() else { return };
    let us = (w.base * 1e6) as u64 + w.t0.elapsed().as_micros() as u64;
    if us < w.from_us || us > w.to_us {
        return;
    }
    let i = NEXT.fetch_add(1, Relaxed);
    let Some(m) = w.marks.get(i) else { return };
    m.tid.store(tid(), Relaxed);
    m.what.store(what.as_ptr() as usize, Relaxed);
    m.len.store(what.len(), Relaxed);
    m.a.store(a, Relaxed);
    m.b.store(b, Relaxed);
    m.t.store(us + 1, Release);
}

fn thread_name(tid: u64) -> String {
    std::fs::read_to_string(format!("/proc/self/task/{tid}/comm")).map(|s| s.trim().replace([' ', '\t'], "_")).unwrap_or_else(|_| "-".into())
}

/// The window's marks to `<logs>\<run>.timeline.tsv`, in time order.
fn write() {
    let Some(w) = window() else { return };
    let taken = NEXT.load(Acquire);
    let n = taken.min(MOST);
    let mut rows: Vec<(u64, u64, &'static str, u64, u64)> = Vec::with_capacity(n);
    for m in &w.marks[..n] {
        let t = m.t.load(Acquire);
        if t == 0 {
            continue;
        }
        // SAFETY: `what` and `len` are a &'static str's parts, stored before `t` was released.
        let what: &'static str = unsafe { std::str::from_utf8_unchecked(std::slice::from_raw_parts(m.what.load(Relaxed) as *const u8, m.len.load(Relaxed))) };
        rows.push((t - 1, m.tid.load(Relaxed), what, m.a.load(Relaxed), m.b.load(Relaxed)));
    }
    rows.sort_by_key(|r| r.0);
    let mut names: std::collections::HashMap<u64, String> = Default::default();
    let mut out = String::with_capacity(rows.len() * 48);
    use std::fmt::Write as _;
    let _ = writeln!(out, "# marks {} (dropped {})", rows.len(), taken.saturating_sub(MOST));
    for (t, tid, what, a, b) in rows {
        let name = names.entry(tid).or_insert_with(|| thread_name(tid));
        let _ = writeln!(out, "{t}\t{tid}\t{name}\t{what}\t{a:#x}\t{b}");
    }
    let mut p = crate::paths::logs_dir().join(crate::run_name());
    p.as_mut_os_string().push(".timeline.tsv");
    match std::fs::write(&p, out) {
        Ok(()) => crate::log!("host: timeline written: {}", p.display()),
        Err(e) => crate::log!("host: timeline {}: {e}", p.display()),
    }
}
