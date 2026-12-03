//! host: maps the game's exe, binds its imports, applies the hash-checked patches and runs
//! its entry point. Also the log and the stop-and-count facility every other crate uses.
//!
//! The seam: `sys`, `mem`, `gfx`, `shader`, `rt` and `stream` depend on this crate for
//! `log!`, `stub!`, `stop!` and `Export`. Each hands back a table of the console-only
//! imports it answers. `app` (the program) collects the tables and calls `run`.

use std::ffi::c_void;
use std::fmt;
use std::fs::File;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

pub mod archlog;
pub mod fast;
pub mod readmostly;
pub use readmostly::ReadMostly;
mod bind;
pub mod contract;
mod crash;
pub use crash::{callers, on_trap, STALL_HOOK};
pub use bind::{emit_thunk, exe_base, FREE_HOOK};
mod listen;
mod loadwatch;
pub use crash::place;
pub use listen::{listen, listen_table, on_write, run_name, set_describer};
pub mod frames;
pub mod inflate;
pub mod meter;
pub mod paths;
mod overlay;
pub use overlay::place_game_window;
// Windows' functions on Linux: linked from the `win` crate, under the names the blocks below declare.
#[cfg(not(windows))]
extern crate win;
mod pe;
pub mod stills;
pub mod timeline;
mod timer;
pub mod verdict;
pub mod waits;

/// One console-only import answered by a crate of ours.
pub struct Export {
    pub dll: &'static str,
    pub name: &'static str,
    pub addr: *const c_void,
}
unsafe impl Sync for Export {}

/// What a platform crate hands the binder.
pub type Exports = &'static [Export];

static LOG: Mutex<Option<File>> = Mutex::new(None);

/// Send the log to a file as well as stderr.
pub fn log_to(path: &std::path::Path) -> std::io::Result<()> {
    *LOG.lock().unwrap() = Some(File::create(path)?);
    Ok(())
}

#[doc(hidden)]
pub fn write_log(args: fmt::Arguments) {
    let line = format!("{args}\n");
    eprint!("{line}");
    if let Some(f) = LOG.lock().unwrap().as_mut() {
        let _ = f.write_all(line.as_bytes());
    }
}

/// A named count that shows in the scorecard once it has fired.
pub struct Counter {
    pub name: &'static str,
    n: AtomicU64,
}

static COUNTERS: Mutex<Vec<&'static Counter>> = Mutex::new(Vec::new());

impl Counter {
    pub const fn new(name: &'static str) -> Self {
        Self { name, n: AtomicU64::new(0) }
    }
    /// Count one. Returns the count after it.
    pub fn hit(&'static self) -> u64 {
        self.add(1)
    }
    pub fn add(&'static self, by: u64) -> u64 {
        // Nothing to add: nothing changes, and a counter still at zero is not listed (each
        // `add(0)` on one listed it again: one name 10,000 times on every totals line).
        if by == 0 {
            return self.get();
        }
        let before = self.n.fetch_add(by, Ordering::Relaxed);
        if before == 0 {
            COUNTERS.lock().unwrap().push(self);
        }
        before + by
    }
    pub fn get(&self) -> u64 {
        self.n.load(Ordering::Relaxed)
    }
    /// Count one, added to the shared count `SOON` at a time by the calling thread (and the
    /// rest when the thread ends): for a count every game thread makes at a high rate, where the
    /// one shared count is a line they all take from each other at each count. The count read
    /// (`get`, the logs) may lack up to `SOON - 1` of each thread's.
    pub fn hit_soon(&'static self) {
        let me = self as *const Counter as usize;
        let full = SOON_COUNTS.try_with(|s| {
            let mut s = s.borrow_mut();
            // Direct-mapped by the counter's address: a cell another counter holds is added to
            // that counter and taken (the counts a thread keeps were a search of a list at each
            // count, on paths the recording threads take a million times a second: run w-base1).
            let e = &mut s.0[soon_cell(me)];
            if e.0 != me {
                let (other, n) = std::mem::replace(e, (me, 0));
                if n > 0 {
                    // SAFETY: the addresses are of `&'static Counter`s.
                    unsafe { &*(other as *const Counter) }.add(n);
                }
            }
            e.1 += 1;
            (e.1 >= SOON).then(|| std::mem::take(&mut e.1))
        });
        match full {
            Ok(Some(n)) => {
                self.add(n);
            }
            Ok(None) => {}
            Err(_) => {
                self.add(1);
            }
        }
    }
}

/// Counts a thread adds to a counter at a time (`Counter::hit_soon`).
const SOON: u64 = 64;
/// Counters a thread keeps counts of at once (`SoonCounts`).
const SOON_CELLS: usize = 64;

/// The cell of a thread's `SoonCounts` for the counter at `addr`.
fn soon_cell(addr: usize) -> usize {
    (addr as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) as usize >> (usize::BITS - SOON_CELLS.trailing_zeros())
}

/// A thread's counts not yet added (`Counter::hit_soon`): (counter's address, count) by cell.
struct SoonCounts([(usize, u64); SOON_CELLS]);
impl Drop for SoonCounts {
    fn drop(&mut self) {
        for &(c, n) in &self.0 {
            if n > 0 {
                // SAFETY: the addresses are of `&'static Counter`s.
                unsafe { &*(c as *const Counter) }.add(n);
            }
        }
    }
}
thread_local! {
    static SOON_COUNTS: std::cell::RefCell<SoonCounts> = const { std::cell::RefCell::new(SoonCounts([(0, 0); SOON_CELLS])) };
}

/// Every counter that has fired, with its count.
pub fn counters() -> Vec<(&'static str, u64)> {
    COUNTERS.lock().unwrap().iter().map(|c| (c.name, c.get())).collect()
}

/// Log every counter and end the process. Rule 7: a stop is loud, named and counted.
pub fn stop_now(name: &str) -> ! {
    write_log(format_args!("STOP {name}"));
    stop_counts();
    exit(3)
}

pub(crate) fn stop_counts() {
    listen::write();
    verdict::write();
    for (n, c) in counters() {
        write_log(format_args!("  count {c:>12}  {n}"));
    }
}

/// End the process at once. Not `process::exit`: once game code has run, the shared C
/// runtime's exit list belongs to a live game and must not run under it.
pub(crate) fn exit(code: u32) -> ! {
    listen::write();
    verdict::write();
    meter::scorecard();
    unsafe { pe::TerminateProcess(pe::GetCurrentProcess(), code) };
    std::process::abort()
}

#[macro_export]
macro_rules! log {
    ($($t:tt)*) => { $crate::write_log(format_args!($($t)*)) };
}

/// Something not written yet that the game can survive: counted, logged at its first hit.
#[macro_export]
macro_rules! stub {
    ($name:literal) => {{
        static C: $crate::Counter = $crate::Counter::new($name);
        if C.hit() == 1 {
            $crate::log!("STUB {}", $name);
        }
    }};
}

/// A function address the game may call that stops loudly, naming `what!name`, when it is
/// called (and shows in the census at its first touch): for methods of interfaces nobody has
/// written yet, handed out where the game expects a table of functions.
pub fn unwritten(what: &str, name: &str) -> *const c_void {
    bind::make_thunk_as(what, name, 0, 0, true) as *const c_void
}

/// Bind every import of `name` from the game's own DLL `dll` to `wrapper` instead, and store
/// the real export's address in `real` when it is bound (forwards followed). Registered before
/// `run`; the DLL stays the game's (its other exports bind as before).
pub fn wrap_game_export(dll: &str, name: &str, wrapper: usize, real: &'static std::sync::atomic::AtomicUsize) {
    bind::wrap_game_export(dll, name, wrapper, real)
}

/// An export of the game's exe (by name, or "#ordinal"), once host has mapped it; None
/// before. For example the exe's allocation hook table, `__XMemAllocationHooks__`.
pub fn exe_export(name: &str) -> Option<usize> {
    bind::exe_export(name)
}

/// A stop. `stop!("name", fallback)`: in a run it goes on: `WENT ON name` logged at its first
/// hit, a counter of that name, and `fallback` is the macro's value (the answer that lets the
/// game go on: not found, the failure the game handles, a plain result); `ONYX_STRICT=1` and
/// the calling crate's unit tests keep the stop. `stop!("name")` (no fallback) still ends the
/// run: the form for sites not given their answer yet.
#[macro_export]
macro_rules! stop {
    ($name:literal) => {
        $crate::stop_now($name)
    };
    ($name:literal, $fallback:expr) => {{
        if cfg!(test) {
            $crate::stop_now($name)
        }
        $crate::go_on($name);
        $fallback
    }};
}

/// Whether Windows here is Wine (or Proton): its ntdll exports `wine_get_version`. Asked where a
/// Direct3D 12 made on Vulkan (vkd3d-proton) needs another call than Windows' own for one thing.
pub fn on_wine() -> bool {
    use pe::{GetModuleHandleA, GetProcAddress};
    static W: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *W.get_or_init(|| unsafe {
        let m = GetModuleHandleA(b"ntdll.dll\0".as_ptr());
        m != 0 && GetProcAddress(m, b"wine_get_version\0".as_ptr()) != 0
    })
}

/// Whether a stop ends the run (`ONYX_STRICT=1`).
pub fn strict() -> bool {
    static S: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *S.get_or_init(|| std::env::var("ONYX_STRICT").as_deref() == Ok("1"))
}

/// A stop that goes on (see `stop!`): counted under its name, `WENT ON <name>` logged at its
/// first hit; true then (the site may log its facts once). Strict, or host's own unit tests:
/// the stop.
pub fn go_on(name: &str) -> bool {
    if strict() || cfg!(test) {
        stop_now(name)
    }
    static SEEN: Mutex<Option<std::collections::HashMap<String, &'static Counter>>> = Mutex::new(None);
    let c = {
        let mut g = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        let seen = g.get_or_insert_with(Default::default);
        // Found by the name as given (no copy of it made at each pass: this is on hot paths).
        match seen.get(name) {
            Some(c) => *c,
            None => *seen.entry(name.to_string()).or_insert_with(|| Box::leak(Box::new(Counter::new(Box::leak(format!("WENT ON {name}").into_boxed_str()))))),
        }
    };
    let first = c.hit() == 1;
    if first {
        write_log(format_args!("WENT ON {name}"));
    }
    first
}

#[cfg_attr(windows, link(name = "kernel32", kind = "raw-dylib"))]
extern "win64" {
    fn CreateMutexW(attr: usize, owner: i32, name: *const u16) -> isize;
    fn GetLastError() -> u32;
    #[link_name = "CloseHandle"]
    fn close_handle(h: isize) -> i32;
    #[link_name = "Sleep"]
    fn sleep_ms(ms: u32);
}

/// One game instance on this PC at a time (the owner's rule: a second one takes the machine past
/// its commit limit and freezes it). A named object lives as long as its process; a later
/// instance waits here until the earlier one has ended.
fn one_instance() {
    let name: Vec<u16> = "Local\\onyx-one-instance\0".encode_utf16().collect();
    let mut said = false;
    loop {
        let h = unsafe { CreateMutexW(0, 0, name.as_ptr()) };
        if unsafe { GetLastError() } != 183 {
            return; // ours; kept open until the process ends
        }
        if !said {
            eprintln!("host: another game instance is running; waiting for it to end (one at a time)");
            said = true;
        }
        unsafe {
            close_handle(h);
            sleep_ms(2000);
        }
    }
}

/// Map the exe, bind imports (Windows' own straight to Windows, console-only to `tables`),
/// apply patches, call the entry point. Lane A writes this; gate 0 is its first proof.
///
/// Switches: `ONYX_CENSUS=1` logs, in order, the first touch of every import and every
/// run-time load; `ONYX_DRY=1` maps and binds everything and ends before any game code
/// runs; `ONYX_RUN=<name>` also writes the log to `logs_dir()\<name>.log`;
/// `ONYX_EXE` names another exe (the tests' own).
pub fn run(tables: &[Exports]) -> ! {
    if let Some(run) = std::env::var_os("ONYX_RUN") {
        one_instance();
        let dir = paths::logs_dir();
        let _ = std::fs::create_dir_all(&dir);
        let mut p = dir.join(run);
        p.as_mut_os_string().push(".log");
        if let Err(e) = log_to(&p) {
            log!("host: log file {}: {e}", p.display());
        }
    }
    bind::run(tables)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soon_counts_all_arrive_when_the_thread_ends() {
        // More counters than a thread keeps cells for: some share a cell and push each other out.
        static CS: [Counter; 100] = [const { Counter::new("test: soon") }; 100];
        std::thread::spawn(|| {
            for round in 0..200u64 {
                for (i, c) in CS.iter().enumerate() {
                    if (round + i as u64) % 3 != 0 {
                        c.hit_soon();
                    }
                }
            }
        })
        .join()
        .unwrap();
        for (i, c) in CS.iter().enumerate() {
            let want = (0..200u64).filter(|r| (r + i as u64) % 3 != 0).count() as u64;
            assert_eq!(c.get(), want, "counter {i}");
        }
    }

    #[test]
    fn a_counter_shows_only_after_it_fires() {
        static C: Counter = Counter::new("test: fires");
        assert!(!counters().iter().any(|(n, _)| *n == "test: fires"));
        assert_eq!(C.hit(), 1);
        assert_eq!(C.add(2), 3);
        assert!(counters().contains(&("test: fires", 3)));
    }

    #[test]
    fn adding_nothing_lists_a_counter_never_and_once_at_most() {
        static Z: Counter = Counter::new("test: adds nothing");
        for _ in 0..3 {
            assert_eq!(Z.add(0), 0);
        }
        assert!(!counters().iter().any(|(n, _)| *n == "test: adds nothing"));
        Z.add(2);
        Z.add(0);
        assert_eq!(counters().iter().filter(|(n, _)| *n == "test: adds nothing").count(), 1);
    }
}
