//! What this crate gives the card, counted (a diagnostic).
//!
//! - Live Vulkan objects by kind (`vk::census`): gauges on the per-second line, always.
//! - The driver's memory by the kind of object it is for (`ONYX_VK_MEMORY_REPORT=1`,
//!   `vk::census`): a line on the error stream every ten seconds, and the largest kinds as gauges.
//! - `ONYX_CARD_CENSUS=1`: the commands lists record, by kind, as counts on the per-second line
//!   (per frame: the count over the frames of that second): rendering scopes begun and why each
//!   was ended, barriers (over every stage or narrowed) and layout moves, binds of pipelines and
//!   sets, pushed sets, draws and dispatches, copies, clears, timestamps and query resolves. Off,
//!   each is one test of a flag read once.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::OnceLock;

/// `ONYX_CARD_CENSUS=1`, read once.
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("ONYX_CARD_CENSUS").as_deref() == Ok("1"))
}

/// A count of the census: a named count of the frame (`host::meter::count`).
pub(crate) struct Counter(&'static str);

/// One more of `c`, when the census is on.
pub(crate) fn hit(c: &'static Counter) {
    add(c, 1)
}

/// `n` more of `c`, when the census is on.
pub(crate) fn add(c: &'static Counter, n: u64) {
    if on() {
        host::meter::count(c.0, n, false);
    }
}

pub(crate) static SCOPES: Counter = Counter("facade: rendering scopes begun");
pub(crate) static ENDED_TARGETS: Counter = Counter("facade: rendering scopes ended by a change of targets");
pub(crate) static ENDED_COMMAND: Counter = Counter("facade: rendering scopes ended by a command outside rendering (barrier, copy, clear, query)");
pub(crate) static ENDED_DISPATCH: Counter = Counter("facade: rendering scopes ended by a dispatch");
pub(crate) static ENDED_CLOSE: Counter = Counter("facade: rendering scopes ended by Close");
pub(crate) static FULL_BARRIERS: Counter = Counter("facade: barriers over every stage and access");
pub(crate) static NARROW_BARRIERS: Counter = Counter("facade: barriers narrowed to their sync and access");
pub(crate) static MOVES: Counter = Counter("facade: picture layout moves");
pub(crate) static PIPELINES: Counter = Counter("facade: pipeline binds");
pub(crate) static SETS: Counter = Counter("facade: descriptor set binds");
pub(crate) static PUSHES: Counter = Counter("facade: pushed sets (root constants and views)");
pub(crate) static DRAWS: Counter = Counter("facade: draw calls");
pub(crate) static INDIRECT: Counter = Counter("facade: indirect draw calls");
pub(crate) static INDIRECT_MAX: Counter = Counter("facade: indirect draw calls' most commands, summed");
pub(crate) static DISPATCHES: Counter = Counter("facade: dispatches");
pub(crate) static COPIES: Counter = Counter("facade: copies");
pub(crate) static CLEARS: Counter = Counter("facade: clears");
pub(crate) static TIMESTAMPS: Counter = Counter("facade: timestamps written");
pub(crate) static RESOLVES: Counter = Counter("facade: query resolves");
pub(crate) static RESETS: Counter = Counter("facade: allocator Resets");
pub(crate) static RESET_TAKEN: Counter = Counter("facade: command buffers taken since the allocator's Reset before (at each Reset)");
pub(crate) static HOLDS: Counter = Counter("facade: command buffers the list holds (at each take)");
pub(crate) static MADE: Counter = Counter("facade: command buffers made");
pub(crate) static RESET_EMPTY: Counter = Counter("facade: allocator Resets with no buffer taken since the one before");
pub(crate) static RESET_LATE: Counter = Counter("facade: allocator Resets over 100 ms after its last buffer was taken");
pub(crate) static TAKEN: Counter = Counter("facade: command buffers taken (recordings, parts after a cut, prologues)");
pub(crate) static BEGUN: Counter = Counter("facade: command buffers taken for a list's recording (the rest: prologues)");
pub(crate) static TAKEN_LATE: Counter = Counter("facade: first buffers taken over 100 ms after their allocator's Reset");
pub(crate) static TARGETS: Counter = Counter("facade: colour target pictures made");
pub(crate) static TARGETS_NO_LIST: Counter = Counter("facade: colour target pictures made of many formats with no list of them (typeless)");
pub(crate) static TARGETS_STORAGE: Counter = Counter("facade: colour target pictures made that programs may write too (storage)");
pub(crate) static INDIRECT_ARGS_PC: Counter = Counter("facade: indirect calls whose arguments are in processor memory");
pub(crate) static INDIRECT_ARGS_TILED: Counter = Counter("facade: indirect calls whose arguments are in a reserved (tiled) buffer");
pub(crate) static INDIRECT_COUNTED: Counter = Counter("facade: indirect calls with a count buffer");
pub(crate) static INDIRECT_COUNT_PC: Counter = Counter("facade: indirect calls whose count is in processor memory");
pub(crate) static OCCLUSION: Counter = Counter("facade: occlusion queries");

/// Barriers by their (source stages, destination stages), counted while the census is on and
/// said every ten seconds, the most first.
static MASKS: std::sync::Mutex<Option<std::collections::HashMap<(u32, u32), u64>>> = std::sync::Mutex::new(None);

/// One barrier of these stages, when the census is on.
pub(crate) fn barrier(src: vk::ash::vk::PipelineStageFlags, dst: vk::ash::vk::PipelineStageFlags) {
    if on() {
        let mut m = MASKS.lock().unwrap_or_else(|e| e.into_inner());
        *m.get_or_insert_with(Default::default).entry((src.as_raw(), dst.as_raw())).or_default() += 1;
    }
}

/// The gauges' names, one per kind, made once.
fn names() -> &'static Vec<&'static str> {
    static N: OnceLock<Vec<&'static str>> = OnceLock::new();
    N.get_or_init(|| vk::census::live().iter().map(|(name, ..)| &*Box::leak(format!("vk: live {name}").into_boxed_str())).collect())
}

/// The census's gauges, and every ten seconds the driver's memory by kind: called once a
/// second (with the budget's read, `IDXGIAdapter3::QueryVideoMemoryInfo`).
pub(crate) fn gauges() {
    for ((_, alive, _), name) in vk::census::live().iter().zip(names()) {
        host::meter::gauge(name, *alive as f64);
    }
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = crate::views::run_ms();
    static SAID_MASKS: AtomicU64 = AtomicU64::new(0);
    if on() && now.saturating_sub(SAID_MASKS.load(Relaxed)) >= 10_000 {
        SAID_MASKS.store(now, Relaxed);
        let m = MASKS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = m.as_ref() {
            let mut v: Vec<_> = m.iter().collect();
            v.sort_by(|a, b| b.1.cmp(a.1));
            let said: Vec<String> = v.iter().take(16).map(|((s, d), n)| format!("{n} {:?} -> {:?}", vk::ash::vk::PipelineStageFlags::from_raw(*s), vk::ash::vk::PipelineStageFlags::from_raw(*d))).collect();
            eprintln!("facade: at run ms {now}, barriers by stages so far: {}", said.join("; "));
        }
    }
    let (by, failed) = vk::census::reported_now();
    if by.is_empty() || now.saturating_sub(LAST.load(Relaxed)) < 10_000 {
        return;
    }
    LAST.store(now, Relaxed);
    let total: u64 = by.iter().map(|x| x.2).sum();
    let lines: Vec<String> = by.iter().take(12).map(|(k, heap, bytes, alive, made)| format!("{} heap {heap}: {:.1} MB in {alive} pieces ({made} made)", vk::census::kind_name(*k), *bytes as f64 / 1048576.0)).collect();
    eprintln!("facade: at run ms {now}, the driver's memory: {:.1} MB in all{}; {}", total as f64 / 1048576.0, if failed > 0 { format!(", {failed} allocations failed") } else { String::new() }, lines.join("; "));
}
