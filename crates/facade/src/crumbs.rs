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
//! `ONYX_BREADCRUMBS=2` also copies each indirect call's arguments (its first record, and its
//! count buffer's word where it has one), as the card's copy engine reads them just before the
//! call, beside its entry (what the call most likely ran with, where the bytes the processor
//! sees later may have been written since). A draw's copy is made outside its rendering scope
//! (the scope is ended before it and begun again, all loaded and stored). The copy is the
//! card's own work in the list, so it may change what it watches (said with the report). Each
//! call done is then checked against Direct3D's limits on its group counts (a dispatch's each at
//! most 65,535; a mesh dispatch's each at most 65,535 and their product at most 2^22): one over
//! is counted and said (the first `SAID_OVER`), with the call and where its record is.
//!
//! Off, nothing is recorded and nothing costs. On a card without VK_AMD_buffer_marker the switch
//! is said once and does nothing.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use vk::ash::vk as raw;

/// Entries of the ring: more than any one loss leaves in flight.
const ENTRIES: u32 = 1 << 16;
/// Bytes of an entry's arguments' copy: the record's words (at most 5), then the count's word.
const ARGS_BYTES: u64 = 32;
/// Of the copy's words: where the count buffer's word is.
const COUNT_WORD: usize = 5;

/// An indirect call's record as Direct3D gives it: its argument buffer and the offset of its first
/// record, the call's kind (D3D12_INDIRECT_ARGUMENT_TYPE: 0 draw, 1 indexed draw, 2 dispatch, 10
/// mesh dispatch), its most commands and stride, and its count buffer and offset.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Args {
    pub buffer: raw::Buffer,
    pub offset: u64,
    pub kind: i32,
    pub max: u32,
    pub stride: u32,
    pub count: Option<(raw::Buffer, u64)>,
}

impl Args {
    /// The words of one record of this kind.
    fn words(&self) -> u32 {
        match self.kind {
            0 => 4,
            1 => 5,
            _ => 3,
        }
    }
}

/// What a recorded call is: its number, its command buffer, its words, its arguments (an
/// indirect call's).
type Said = (u32, raw::CommandBuffer, String, Option<Args>, Option<std::time::Instant>);

struct Crumbs {
    buffer: raw::Buffer,
    /// The mapped words: entry i's begun word at 2i, its done word at 2i + 1; the arguments'
    /// copies after (`args_at`).
    words: *const AtomicU32,
    next: AtomicU32,
    said: Mutex<Vec<Said>>,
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
            let size = ENTRIES as u64 * (8 + ARGS_BYTES);
            let ty = card.memory_type_for(vk::Place::System).ok_or("no memory the processor reads")?;
            let (buffer, needs) = card.buffer(size, vk::Import::No)?;
            let memory = card.allocate_type(ty, needs.size)?;
            unsafe { card.device.bind_buffer_memory(buffer, memory, 0) }.map_err(|e| format!("vk: the breadcrumbs' place: {e:?}"))?;
            let at = card.map(memory)? as *mut u8;
            unsafe { std::ptr::write_bytes(at, 0, size as usize) };
            Ok(Crumbs { buffer, words: at as *const AtomicU32, next: AtomicU32::new(1), said: Mutex::new(vec![(0, raw::CommandBuffer::null(), String::new(), None, None); ENTRIES as usize]) })
        })();
        match made {
            Ok(c) => {
                let _ = FAULTS.set(card.fault_watch());
                eprintln!("facade: breadcrumbs on ({ENTRIES} entries{}): a loss names the draws and dispatches in flight; calls the card runs over {SLOW_MS} ms are said", if level() >= 2 { ", each indirect call's arguments copied and checked" } else { "" });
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
/// Calls over Direct3D's limits said by the watch (all are counted).
const SAID_OVER: u64 = 32;
/// Indirect calls whose copied arguments were checked, and those over Direct3D's limits.
pub(crate) static CHECKED: AtomicU64 = AtomicU64::new(0);
pub(crate) static OVER: AtomicU64 = AtomicU64::new(0);

/// Why an indirect call's copied record (and count) is over Direct3D's limits, if it is.
pub(crate) fn over_limits(kind: i32, words: &[u32]) -> Option<String> {
    const DIM: u32 = 65535;
    match kind {
        2 if words[..3].iter().any(|&w| w > DIM) => Some(format!("a dispatch of {}x{}x{} groups (Direct3D: each at most {DIM})", words[0], words[1], words[2])),
        10 => {
            let total = words[..3].iter().map(|&w| w as u64).product::<u64>();
            (words[..3].iter().any(|&w| w > DIM) || total > 1 << 22).then(|| format!("a mesh dispatch of {}x{}x{} groups, {total} in all (Direct3D: each at most {DIM}, at most 4194304 in all)", words[0], words[1], words[2]))
        }
        _ => None,
    }
}

/// The copied words of entry `n` (the record's, then the count's), read from processor memory.
fn copied(c: &Crumbs, n: u32) -> [u32; 6] {
    let w = unsafe { std::slice::from_raw_parts((c.words as *const u8).add(args_at(n % ENTRIES) as usize) as *const AtomicU32, 6) };
    std::array::from_fn(|k| w[k].load(Relaxed))
}

/// An indirect call's arguments in words: where its record is, what the card's copy before it
/// held, and what the processor reads there now (where it can).
fn args_said(c: &Crumbs, n: u32, a: &Args) -> String {
    let at = crate::card::address_of(a.buffer).map(|b| b + a.offset);
    let now = match at {
        Some(addr) => match crate::card::bytes_at(addr, a.words() as usize * 4) {
            Some(b) => format!("now {:?}", b.chunks(4).filter(|w| w.len() == 4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect::<Vec<_>>()),
            None => "now not readable by the processor".into(),
        },
        None => "its buffer has no card address now".into(),
    };
    let count = a.count.map_or(String::from("no count buffer"), |(b, o)| format!("count buffer {b:?} at {o:#x}"));
    let mut s = format!("; arguments: kind {} max {} stride {} in {:?} at {:#x} (card {}), {count}; {now}", a.kind, a.max, a.stride, a.buffer, a.offset, at.map_or("?".into(), |a| format!("{a:#x}")));
    if level() >= 2 {
        let w = copied(c, n);
        s += &format!("; the card's copy before it: {:?}", &w[..a.words() as usize]);
        if a.count.is_some() {
            s += &format!(", count {}", w[COUNT_WORD]);
        }
        if let Some(why) = over_limits(a.kind, &w) {
            s += &format!(" (OVER DIRECT3D'S LIMITS: {why})");
        }
    }
    s
}

/// Entry `n`'s words with its arguments (an indirect call's), at most 400 characters of what it
/// is.
fn said_of(c: &Crumbs, s: &Said) -> String {
    let w: String = s.2.chars().take(400).collect();
    let now = std::time::Instant::now();
    let ago = |t: std::time::Instant| now.saturating_duration_since(t).as_millis();
    let at = |t: std::time::Instant| crate::views::run_ms().saturating_sub(ago(t) as u64);
    let when = match (s.4, submitted_at(s.1)) {
        (Some(r), Some(sub)) => format!(" [recorded at run ms {}; its command buffer last submitted at run ms {}]", at(r), at(sub)),
        (Some(r), None) => format!(" [recorded at run ms {}; its command buffer not submitted]", at(r)),
        _ => String::new(),
    };
    format!("#{} {w}{}{when}", s.0, s.3.as_ref().map(|a| args_said(c, s.0, a)).unwrap_or_default())
}

/// When each command buffer was last given to the card (`submitted`).
static SUBMITTED: Mutex<Option<std::collections::HashMap<raw::CommandBuffer, std::time::Instant>>> = Mutex::new(None);

/// At a submission (breadcrumbs on): its command buffers, given to the card now.
pub(crate) fn submitted(lists: &[raw::CommandBuffer]) {
    if level() == 0 {
        return;
    }
    let now = std::time::Instant::now();
    let mut m = SUBMITTED.lock().unwrap_or_else(|e| e.into_inner());
    let m = m.get_or_insert_with(Default::default);
    for &cb in lists {
        m.insert(cb, now);
    }
}

fn submitted_at(cb: raw::CommandBuffer) -> Option<std::time::Instant> {
    SUBMITTED.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(&cb).copied()
}

/// The watch: every millisecond, the calls recorded lately (the last `WINDOW`) the card has begun
/// and not yet done are timed by the processor's clock; one done after more than `SLOW_MS`, or
/// still running at each further second, is said (the first time, with the calls recorded before
/// it in its command buffer). With the arguments' copies (level 2), each indirect call done is
/// checked against Direct3D's limits once.
fn watch() {
    const WINDOW: u32 = 16384;
    let c = loop {
        if let Some(Some(c)) = CRUMBS.get() {
            break c;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    let mut seen: std::collections::HashMap<u32, (std::time::Instant, u64)> = Default::default();
    // By entry: the number last checked there.
    let mut checked = vec![0u32; ENTRIES as usize];
    let mut ticks = 0u64;
    let mut fault_seen = false;
    loop {
        std::thread::sleep(std::time::Duration::from_millis(1));
        let last = c.next.load(Relaxed);
        let now = std::time::Instant::now();
        ticks += 1;
        // The card's fault report, every 10 ms: the first fault it reports is said when it is
        // seen, with the calls begun and not done then.
        if !fault_seen && ticks % 10 == 0 {
            if let Some(Some(w)) = FAULTS.get() {
                if let Some(at) = w.addresses().filter(|a| !a.is_empty()) {
                    fault_seen = true;
                    eprintln!("facade: at run ms {}, the card reports a fault: {:x?}", crate::views::run_ms(), at.iter().map(|a| (a.0, a.1.as_raw())).collect::<Vec<_>>());
                    let said = c.said.lock().unwrap_or_else(|e| e.into_inner());
                    for n in last.saturating_sub(WINDOW).max(1)..last {
                        let i = (n % ENTRIES) as usize;
                        let (begun, done) = unsafe { ((*c.words.add(2 * i)).load(Relaxed), (*c.words.add(2 * i + 1)).load(Relaxed)) };
                        if begun == n && done != n && said[i].0 == n {
                            eprintln!("facade:   running as the fault is seen: {}", said_of(c, &said[i]));
                        }
                    }
                }
            }
        }
        for n in last.saturating_sub(WINDOW).max(1)..last {
            let i = (n % ENTRIES) as usize;
            let (begun, done) = unsafe { ((*c.words.add(2 * i)).load(Relaxed), (*c.words.add(2 * i + 1)).load(Relaxed)) };
            if begun != n {
                continue;
            }
            if done == n {
                if level() >= 2 && checked[i] != n {
                    checked[i] = n;
                    let s = c.said.lock().unwrap_or_else(|e| e.into_inner())[i].clone();
                    if let (true, Some(a)) = (s.0 == n, s.3) {
                        CHECKED.fetch_add(1, Relaxed);
                        if let Some(why) = over_limits(a.kind, &copied(c, n)) {
                            if OVER.fetch_add(1, Relaxed) < SAID_OVER {
                                eprintln!("facade: an indirect call over Direct3D's limits ({why}): {}", said_of(c, &s));
                            }
                        }
                    }
                }
                if let Some((t, _)) = seen.remove(&n) {
                    let ms = now.duration_since(t).as_millis();
                    if ms > SLOW_MS {
                        let s = c.said.lock().unwrap_or_else(|e| e.into_inner())[i].clone();
                        eprintln!("facade: at run ms {}, a call ran about {ms} ms on the card: {}", crate::views::run_ms(), said_of(c, &s));
                    }
                }
            } else {
                let e = seen.entry(n).or_insert((now, 0));
                let secs = now.duration_since(e.0).as_secs();
                if secs > e.1 {
                    e.1 = secs;
                    let said = c.said.lock().unwrap_or_else(|e| e.into_inner());
                    let s = said[i].clone();
                    eprintln!("facade: at run ms {}, a call has run {secs} s on the card and is not done: {}", crate::views::run_ms(), said_of(c, &s));
                    if secs == 1 && s.0 == n {
                        // The calls recorded before it in its command buffer (the last 8).
                        let before: Vec<&Said> = (n.saturating_sub(ENTRIES - 1).max(1)..n).rev().map(|m| &said[(m % ENTRIES) as usize]).filter(|b| b.1 == s.1 && b.0 != 0).take(8).collect();
                        for b in before.iter().rev() {
                            let j = (b.0 % ENTRIES) as usize;
                            let (bg, dn) = unsafe { ((*c.words.add(2 * j)).load(Relaxed), (*c.words.add(2 * j + 1)).load(Relaxed)) };
                            eprintln!("facade:   before #{n} in its command buffer: begun {} done {}: {}", bg == b.0, dn == b.0, said_of(c, b));
                        }
                    }
                }
            }
        }
        seen.retain(|&n, _| n + WINDOW >= last);
    }
}

static CRUMBS: OnceLock<Option<Crumbs>> = OnceLock::new();
/// The card's fault report, read by the watch (the device lives as long as the process).
static FAULTS: OnceLock<Option<vk::FaultWatch>> = OnceLock::new();

/// `ONYX_BREADCRUMBS`: 0 off, 1 on, 2 on with the arguments' copies.
fn level() -> u32 {
    static L: OnceLock<u32> = OnceLock::new();
    *L.get_or_init(|| std::env::var("ONYX_BREADCRUMBS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(0))
}

/// Whether indirect calls' arguments are copied (`ONYX_BREADCRUMBS=2`).
pub(crate) fn copying() -> bool {
    level() >= 2
}

/// Where entry i's arguments' copy is (`ARGS_BYTES` each, after the words).
fn args_at(i: u32) -> u64 {
    ENTRIES as u64 * 8 + i as u64 * ARGS_BYTES
}

/// A number for a call whose arguments are copied before it is begun (`copy_args`, then `begin`
/// with it); 0 with breadcrumbs off.
pub(crate) fn reserve(card: &vk::Card) -> u32 {
    let Some(c) = crumbs(card) else { return 0 };
    c.next.fetch_add(1, Relaxed).max(1)
}

/// Into `cb`, outside any rendering scope, before call `n` (from `reserve`): its first record
/// (`at`) and its count buffer's word copied beside its entry by the card (`ONYX_BREADCRUMBS=2`).
pub(crate) fn copy_args(card: &vk::Card, cb: raw::CommandBuffer, n: u32, at: &Args) {
    if n == 0 || level() < 2 {
        return;
    }
    let Some(c) = crumbs(card) else { return };
    let base = args_at(n % ENTRIES);
    let region = [raw::BufferCopy { src_offset: at.offset, dst_offset: base, size: at.words() as u64 * 4 }];
    unsafe {
        card.device.cmd_copy_buffer(cb, at.buffer, c.buffer, &region);
        if let Some((b, o)) = at.count {
            card.device.cmd_copy_buffer(cb, b, c.buffer, &[raw::BufferCopy { src_offset: o, dst_offset: base + COUNT_WORD as u64 * 4, size: 4 }]);
        }
    }
}

/// Before a call recorded into `cb`: its number (`reserved`, or a new one), its begun word
/// written when the card reaches it, and `what` kept, with its arguments (an indirect call's)
/// whose bytes a report reads (0: breadcrumbs off).
pub(crate) fn begin(card: &vk::Card, cb: raw::CommandBuffer, reserved: u32, args: Option<Args>, what: impl FnOnce() -> String) -> u32 {
    let Some(c) = crumbs(card) else { return 0 };
    let n = if reserved != 0 { reserved } else { c.next.fetch_add(1, Relaxed).max(1) };
    let i = n % ENTRIES;
    c.said.lock().unwrap_or_else(|e| e.into_inner())[i as usize] = (n, cb, format!("[cb {cb:?}] {}", what()), args, Some(std::time::Instant::now()));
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
    let mut open: Vec<&Said> = (0..ENTRIES)
        .filter_map(|i| {
            let (begun, done) = unsafe { ((*c.words.add(2 * i as usize)).load(Relaxed), (*c.words.add(2 * i as usize + 1)).load(Relaxed)) };
            let s = &said[i as usize];
            (begun != 0 && begun == s.0 && done != begun).then_some(s)
        })
        .collect();
    open.sort_by_key(|o| o.0);
    let last = c.next.load(Relaxed);
    let mut words: Vec<String> = open.iter().take(most).map(|s| said_of(c, s)).collect();
    words.insert(0, format!("{} of the calls begun were not done (of {} recorded); indirect calls' arguments checked {}, over Direct3D's limits {}", open.len(), last.saturating_sub(1), CHECKED.load(Relaxed), OVER.load(Relaxed)));
    // The calls recorded about the oldest one not done (by number: lists recorded at once
    // interleave), each begun or not and done or not, for what ran beside it.
    if let Some(&&(first, ..)) = open.first() {
        for n in first.saturating_sub(12).max(1)..(first + 12).min(last) {
            let i = (n % ENTRIES) as usize;
            let (begun, done) = unsafe { ((*c.words.add(2 * i)).load(Relaxed), (*c.words.add(2 * i + 1)).load(Relaxed)) };
            let s = &said[i];
            if s.0 == n {
                let w: String = s.2.chars().take(240).collect();
                words.push(format!("  near #{n}: begun {} done {}: {w}", begun == n, done == n));
            }
        }
    }
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::over_limits;

    #[test]
    fn group_counts_over_direct3d_limits_are_named() {
        assert!(over_limits(2, &[65535, 65535, 65535, 0, 0, 0]).is_none());
        assert!(over_limits(2, &[65536, 1, 1, 0, 0, 0]).is_some());
        assert!(over_limits(2, &[0xffff_ffff, 1, 1, 0, 0, 0]).is_some());
        assert!(over_limits(10, &[4096, 1024, 1, 0, 0, 0]).is_none(), "2^22 in all is allowed");
        assert!(over_limits(10, &[4096, 1025, 1, 0, 0, 0]).is_some(), "over 2^22 in all");
        assert!(over_limits(10, &[65536, 1, 1, 0, 0, 0]).is_some());
        assert!(over_limits(0, &[u32::MAX, u32::MAX, 0, 0, 0, 0]).is_none(), "draws have no such limit");
    }
}
