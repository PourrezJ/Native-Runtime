//! Breadcrumbs (`ONYX_BREADCRUMBS=1`, a diagnostic): which draws and dispatches the card had
//! begun and not finished when it was lost, named by their pipeline and arguments.
//!
//! Each draw and dispatch recorded gets a number `n`. Before the call the list writes `n` into
//! the begun word of entry `n mod ENTRIES` of one buffer in processor memory, when the card's
//! command processor reaches that point (VK_AMD_buffer_marker at TOP_OF_PIPE); after it, `n`
//! into the entry's done word once all work before has finished (BOTTOM_OF_PIPE). Beside it, in
//! processor memory, what call `n` was. When the device is lost (`work::Engine::lost`) the entries
//! begun and not done are said, the oldest first: the call the card was stuck in, or the one
//! that faulted, is among them (later ones may have begun beside it, as the card overlaps calls
//! with no barrier between).
//!
//! `ONYX_BREADCRUMBS=2` also copies each indirect dispatch's arguments, as the card's copy
//! engine reads them just before the dispatch, beside its entry (what the dispatch most likely
//! ran with, where the bytes the processor sees later may have been written since); the copy
//! is the card's own work in the list, so it may change what it watches (said with the report).
//!
//! Off, nothing is recorded and nothing costs. On a card without VK_AMD_buffer_marker the switch
//! is said once and does nothing.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use vk::ash::vk as raw;

/// Entries of the ring: more than any one loss leaves in flight.
const ENTRIES: u32 = 1 << 16;

struct Crumbs {
    buffer: raw::Buffer,
    /// The mapped words: entry i's begun word at 2i, its done word at 2i + 1.
    words: *const AtomicU32,
    next: AtomicU32,
    /// What call each entry is (by `n mod ENTRIES`), and a place in a buffer whose 16 bytes are
    /// said with it (an indirect call's arguments).
    said: Mutex<Vec<(u32, String, Option<(raw::Buffer, u64)>)>>,
}
unsafe impl Send for Crumbs {}
unsafe impl Sync for Crumbs {}

fn crumbs(card: &vk::Card) -> Option<&'static Crumbs> {
    if level() == 0 {
        return None;
    }
    CRUMBS.get_or_init(|| {
        if card.marker.is_none() {
            eprintln!("facade: ONYX_BREADCRUMBS=1, but {} has no VK_AMD_buffer_marker: no breadcrumbs", card.name());
            return None;
        }
        let made = (|| -> Result<Crumbs, String> {
            let size = ENTRIES as u64 * (8 + 16);
            let ty = card.memory_type_for(vk::Place::System).ok_or("no memory the processor reads")?;
            let (buffer, needs) = card.buffer(size, vk::Import::No)?;
            let memory = card.allocate_type(ty, needs.size)?;
            unsafe { card.device.bind_buffer_memory(buffer, memory, 0) }.map_err(|e| format!("vk: the breadcrumbs' place: {e:?}"))?;
            let at = card.map(memory)? as *mut u32;
            unsafe { std::ptr::write_bytes(at, 0, (ENTRIES * 6) as usize) };
            Ok(Crumbs { buffer, words: at as *const AtomicU32, next: AtomicU32::new(1), said: Mutex::new(vec![(0, String::new(), None); ENTRIES as usize]) })
        })();
        match made {
            Ok(c) => {
                eprintln!("facade: breadcrumbs on ({ENTRIES} entries): a loss names the draws and dispatches in flight; calls the card runs over {SLOW_MS} ms are said");
                let _ = std::thread::Builder::new().name("facade: breadcrumbs' watch".into()).spawn(watch);
                Some(c)
            }
            Err(e) => {
                eprintln!("facade: ONYX_BREADCRUMBS=1, but no breadcrumbs: {e}");
                None
            }
        }
    })
    .as_ref()
}

/// A call the card runs longer than this (by the processor's clock, between seeing its begun
/// and done words) is said, with what it is.
const SLOW_MS: u128 = 50;

/// The watch: every millisecond, the calls recorded lately (the last `WINDOW`) the card has begun
/// and not yet done are timed by the processor's clock; one done after more than `SLOW_MS`, or
/// still running at each further second, is said.
fn watch() {
    const WINDOW: u32 = 16384;
    let c = loop {
        if let Some(Some(c)) = CRUMBS.get() {
            break c;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    let mut seen: std::collections::HashMap<u32, (std::time::Instant, u64)> = Default::default();
    loop {
        std::thread::sleep(std::time::Duration::from_millis(1));
        let last = c.next.load(Relaxed);
        let now = std::time::Instant::now();
        for n in last.saturating_sub(WINDOW).max(1)..last {
            let i = (n % ENTRIES) as usize;
            let (begun, done) = unsafe { ((*c.words.add(2 * i)).load(Relaxed), (*c.words.add(2 * i + 1)).load(Relaxed)) };
            if begun != n {
                continue;
            }
            if done == n {
                if let Some((t, _)) = seen.remove(&n) {
                    let ms = now.duration_since(t).as_millis();
                    if ms > SLOW_MS {
                        let w: String = c.said.lock().unwrap_or_else(|e| e.into_inner())[i].1.chars().take(400).collect();
                        eprintln!("facade: a call ran about {ms} ms on the card: #{n} {w}");
                    }
                }
            } else {
                let e = seen.entry(n).or_insert((now, 0));
                let secs = now.duration_since(e.0).as_secs();
                if secs > e.1 {
                    e.1 = secs;
                    let w: String = c.said.lock().unwrap_or_else(|e| e.into_inner())[i].1.chars().take(400).collect();
                    eprintln!("facade: a call has run {secs} s on the card and is not done: #{n} {w}");
                }
            }
        }
        seen.retain(|&n, _| n + WINDOW >= last);
    }
}

static CRUMBS: OnceLock<Option<Crumbs>> = OnceLock::new();

/// `ONYX_BREADCRUMBS`: 0 off, 1 on, 2 on with the arguments' copies.
fn level() -> u32 {
    static L: OnceLock<u32> = OnceLock::new();
    *L.get_or_init(|| std::env::var("ONYX_BREADCRUMBS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0))
}

/// Where entry i's arguments' copy is (16 bytes each, after the words).
fn args_at(i: u32) -> u64 {
    ENTRIES as u64 * 8 + i as u64 * 16
}

/// Before indirect call `n` (from `begin`) recorded into `cb`, outside any rendering scope: its
/// arguments (`at`, 12 bytes) copied beside its entry by the card (`ONYX_BREADCRUMBS=2`).
pub(crate) fn copy_args(card: &vk::Card, cb: raw::CommandBuffer, n: u32, at: (raw::Buffer, u64)) {
    if n == 0 || level() < 2 {
        return;
    }
    let Some(c) = crumbs(card) else { return };
    let region = [raw::BufferCopy { src_offset: at.1, dst_offset: args_at(n % ENTRIES), size: 12 }];
    unsafe { card.device.cmd_copy_buffer(cb, at.0, c.buffer, &region) };
}

/// Before a call recorded into `cb`: its number, its begun word written when the card reaches
/// it, and `what` kept, with the place `at` (a buffer, an offset) whose bytes a loss reads (0:
/// breadcrumbs off).
pub(crate) fn begin(card: &vk::Card, cb: raw::CommandBuffer, at: Option<(raw::Buffer, u64)>, what: impl FnOnce() -> String) -> u32 {
    let Some(c) = crumbs(card) else { return 0 };
    let n = c.next.fetch_add(1, Relaxed).max(1);
    let i = n % ENTRIES;
    c.said.lock().unwrap_or_else(|e| e.into_inner())[i as usize] = (n, format!("[cb {cb:?}] {}", what()), at);
    let m = card.marker.as_ref().expect("crumbs need the marker");
    unsafe { m.cmd_write_buffer_marker(cb, raw::PipelineStageFlags::TOP_OF_PIPE, c.buffer, i as u64 * 8, n) };
    n
}

/// After call `n` (from `begin`) recorded into `cb`: its done word, written once it has finished.
pub(crate) fn end(card: &vk::Card, cb: raw::CommandBuffer, n: u32) {
    if n == 0 {
        return;
    }
    let Some(c) = crumbs(card) else { return };
    let m = card.marker.as_ref().expect("crumbs need the marker");
    unsafe { m.cmd_write_buffer_marker(cb, raw::PipelineStageFlags::BOTTOM_OF_PIPE, c.buffer, (n % ENTRIES) as u64 * 8 + 4, n) };
}

/// The calls begun and not done, oldest first (at most `most`), in words; None with
/// breadcrumbs off.
pub(crate) fn in_flight(card: &vk::Card, most: usize) -> Option<Vec<String>> {
    let c = crumbs(card)?;
    let said = c.said.lock().unwrap_or_else(|e| e.into_inner());
    let mut open: Vec<(u32, &str, Option<(raw::Buffer, u64)>)> = (0..ENTRIES)
        .filter_map(|i| {
            let (begun, done) = unsafe { ((*c.words.add(2 * i as usize)).load(Relaxed), (*c.words.add(2 * i as usize + 1)).load(Relaxed)) };
            let (n, what, at) = &said[i as usize];
            (begun != 0 && begun == *n && done != begun).then_some((*n, what.as_str(), *at))
        })
        .collect();
    open.sort_by_key(|o| o.0);
    let last = c.next.load(Relaxed);
    let bytes = |(b, o): (raw::Buffer, u64)| match crate::card::address_of(b).map(|a| a + o) {
        Some(a) => match crate::card::bytes_at(a, 16) {
            Some(b) => format!("; at {a:#x} now {:?}", b.chunks(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect::<Vec<_>>()),
            None => format!("; at {a:#x} (not readable)"),
        },
        None => "; its buffer has no card address now".into(),
    };
    let copied = |n: u32| -> String {
        if level() < 2 {
            return String::new();
        }
        let w = unsafe { std::slice::from_raw_parts((c.words as *const u8).add(args_at(n % ENTRIES) as usize) as *const u32, 3) };
        format!("; the card's copy before it: {w:?}")
    };
    let mut words: Vec<String> = open.iter().take(most).map(|(n, w, at)| format!("#{n} {w}{}{}", at.map(bytes).unwrap_or_default(), if at.is_some() { copied(*n) } else { String::new() })).collect();
    words.insert(0, format!("{} of the calls begun were not done (of {} recorded)", open.len(), last.saturating_sub(1)));
    // The calls recorded about the oldest one not done (by number: lists recorded at once
    // interleave), each begun or not and done or not, for what ran beside it.
    if let Some(&(first, ..)) = open.first() {
        for n in first.saturating_sub(12).max(1)..(first + 12).min(last) {
            let i = (n % ENTRIES) as usize;
            let (begun, done) = unsafe { ((*c.words.add(2 * i)).load(Relaxed), (*c.words.add(2 * i + 1)).load(Relaxed)) };
            let (m, w, _) = &said[i];
            if *m == n {
                let w: String = w.chars().take(240).collect();
                words.push(format!("  near #{n}: begun {} done {}: {w}", begun == n, done == n));
            }
        }
    }
    Some(words)
}
