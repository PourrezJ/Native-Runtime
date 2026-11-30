//! The write-only pool's ranges the card writes, in card memory (`ONYX_MEM_POOL_WRITTEN_ON_CARD`;
//! Linux, with the pool in PC memory).
//!
//! With the pool in PC memory (`card::in_pc`) everything the card writes there (its shaders'
//! unordered-access buffers: culling lists, indirect arguments, counters) crosses the bus twice,
//! written by one pass and read back by the next. The game makes its resources over the pool as
//! wide ranges and points its unordered-access views anywhere in them, so the card-written ranges
//! are known only as those views are made (`pool_written`, from gfx's view calls, by resource or
//! by address). Then each run of the range's 64 KiB lines not yet on the card takes a GPU upload
//! heap mapped over those very addresses (`windows::onyx::overlay_next`, the card's memory laid
//! over the pool's own pages), the bytes there carried in, registered as their home. The
//! processor then reads and writes the card's memory at the game's addresses (writes cheap, reads
//! slow but right: what it reads is what the card wrote), and the card its own memory. Nothing is
//! copied back: there is one copy of those bytes, on the card.
//!
//! What resolves by address each time sees the move: binds (`gpu_at`), views made at an address,
//! and a resource's parts (gfx `part_at` asks `overlaid` first). What was translated once before
//! the move would go stale (a view written into a table and never written again), so only lines
//! no view or bind of ours ever resolved move: every lookup that lands in the pool (`touched`,
//! from `region_home`, `viewed`, `pool_viewed`) marks its lines, except a resource's own making
//! (`making`), and a line marked before stays where it is, its bytes counted (`LEFT`). Overlays
//! stay for the run (the game makes its per-frame buffers again at the same addresses); anything
//! made over one later has it as its home.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use windows::Win32::Graphics::Direct3D12::*;

use crate::pages::PAGE;

static MOVED: host::Counter = host::Counter::new("mem: write-only pool ranges the card writes moved onto card memory mapped at the game's address");
static MOVED_BYTES: host::Counter = host::Counter::new("mem: write-only pool bytes the card writes moved onto card memory");
static LEFT: host::Counter = host::Counter::new("mem: write-only pool ranges the card writes left in PC memory (a line of them was resolved before, or holds a registered home: a move would leave a stale home)");
static LEFT_HOMED: host::Counter = host::Counter::new("mem: write-only pool ranges the card writes left in PC memory because a registered home lies in them");
static LEFT_BYTES: host::Counter = host::Counter::new("mem: write-only pool bytes the card writes left in PC memory");
static UAV_VIEWS: host::Counter = host::Counter::new("mem: unordered-access views made into the write-only pool kept in PC memory");
static FAILED: host::Counter = host::Counter::new("mem: write-only pool ranges the card writes that card memory could not take (left in PC memory)");

/// Whether the pool's buffers the card writes go to card memory: `ONYX_MEM_POOL_WRITTEN_ON_CARD=1`
/// yes, `=0` no; unset, no.
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| cfg!(not(windows)) && matches!(std::env::var("ONYX_MEM_POOL_WRITTEN_ON_CARD").as_deref(), Ok("1" | "force")))
}

/// `ONYX_MEM_POOL_WRITTEN_ON_CARD=force` (measuring only): lines resolved before move too (a view
/// translated before the move then reads the pages under the overlay until the game writes it again).
fn forced() -> bool {
    static F: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *F.get_or_init(|| std::env::var("ONYX_MEM_POOL_WRITTEN_ON_CARD").as_deref() == Ok("force"))
}

/// The pool's lines (64 KiB) something of ours resolved or made a resource over: one bit each,
/// from the pool's base. Set from any thread, read at a move.
struct Lines {
    base: usize,
    bits: Vec<AtomicU64>,
}

static LINES: std::sync::OnceLock<Lines> = std::sync::OnceLock::new();

fn lines() -> Option<&'static Lines> {
    if let Some(l) = LINES.get() {
        return Some(l);
    }
    let r = crate::regions().into_iter().find(|r| r.home == crate::Home::WriteOnlyPool)?;
    let n = r.size.div_ceil(PAGE).div_ceil(64);
    Some(LINES.get_or_init(|| Lines { base: r.base, bits: (0..n).map(|_| AtomicU64::new(0)).collect() }))
}

impl Lines {
    fn range(&self, va: usize, len: usize) -> std::ops::Range<usize> {
        let lo = va.saturating_sub(self.base) / PAGE;
        let hi = (va + len.max(1)).saturating_sub(self.base).div_ceil(PAGE);
        lo.min(self.bits.len() * 64)..hi.min(self.bits.len() * 64)
    }
    fn mark(&self, va: usize, len: usize) {
        for i in self.range(va, len) {
            self.bits[i / 64].fetch_or(1 << (i % 64), Ordering::Relaxed);
        }
    }
    fn any(&self, va: usize, len: usize) -> bool {
        self.range(va, len).any(|i| self.bits[i / 64].load(Ordering::Relaxed) & (1 << (i % 64)) != 0)
    }
}

/// Something of ours resolved or placed `[va, va+len)` of the pool (a home lookup, a resource
/// made): those lines keep their home from now on.
pub(crate) fn touched(va: usize, len: usize, by: &str) {
    if !on() || MAKING.with(|m| m.get()) {
        return;
    }
    if let Some(l) = lines() {
        if va >= l.base && !l.any(va, len) && FIRST.hit() <= 24 {
            host::log!("mem: write-only pool lines first resolved: {} KiB at {va:#x} by {by}", len >> 10);
        }
        l.mark(va, len);
    }
}
static FIRST: host::Counter = host::Counter::new("mem: write-only pool line runs first resolved (diag)");

/// A view the card reads made over `[va, va+len)`: those lines of the pool keep their home.
pub fn pool_viewed(va: usize, len: usize) {
    touched(va, len, "a view of a resource");
}

/// The overlays made: base -> (length, heap, buffer). Kept for the run.
struct Overlay {
    len: usize,
    _heap: ID3D12Heap,
    _buffer: ID3D12Resource,
}
unsafe impl Send for Overlay {}
static OVERLAYS: Mutex<BTreeMap<usize, Overlay>> = Mutex::new(BTreeMap::new());

/// Bytes of the pool now on card memory.
pub(crate) fn moved_bytes() -> usize {
    OVERLAYS.lock().unwrap().values().map(|o| o.len).sum()
}

/// The card is to write `[va, va+len)` (an unordered-access view made over it, by resource or by
/// address): where that range is in the write-only pool kept in PC memory, each run of its lines
/// not yet on the card moves onto card memory, unless a line of the run was resolved before or
/// holds a registered home (a texture's) (`LEFT`). Then every line of it is marked. Called before
/// the view's home is looked up.
pub fn pool_written(va: usize, len: usize) {
    crate::shadow::want(va, len, crate::shadow::Why::Written);
    if !on() || len == 0 {
        return;
    }
    let Some(l) = lines() else { return };
    if va < l.base || va >= l.base + l.bits.len() * 64 * PAGE || crate::card::pool_bytes().1 {
        return;
    }
    UAV_VIEWS.hit();
    let (lo, hi) = (va / PAGE * PAGE, (va + len).div_ceil(PAGE) * PAGE);
    // The runs of lines in [lo, hi) not under an overlay.
    let runs: Vec<(usize, usize)> = {
        let o = OVERLAYS.lock().unwrap();
        let mut runs = Vec::new();
        let mut at = lo;
        for (&b, x) in o.range(..hi) {
            let e = b + x.len;
            if e <= at {
                continue;
            }
            if b > at {
                runs.push((at, b.min(hi)));
            }
            at = at.max(e);
        }
        if at < hi {
            runs.push((at, hi));
        }
        runs
    };
    for (a, b) in runs {
        let (seen, homed) = (l.any(a, b - a) && !forced(), crate::homes::any_inner(a, b - a));
        if seen || homed {
            if LEFT.hit() <= 16 {
                host::log!("mem: a write-only pool range the card writes, {} KiB at {a:#x}, stays in PC memory: {}", (b - a) >> 10, if seen { "a line of it was resolved before" } else { "a registered home lies in it" });
            }
            if homed {
                LEFT_HOMED.hit();
            }
            LEFT_BYTES.add((b - a) as u64);
            continue;
        }
        match overlay(a, b - a) {
            Ok(()) => {
                MOVED.hit();
                MOVED_BYTES.add((b - a) as u64);
            }
            Err(why) => {
                if FAILED.hit() <= 16 {
                    host::log!("mem: a write-only pool range the card writes, {} KiB at {a:#x}, stays in PC memory: {why}", (b - a) >> 10);
                }
            }
        }
    }
    l.mark(va, len);
}

thread_local! {
    /// A resource is being made (`making`): its lookups do not mark lines.
    static MAKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Held while a resource is made over game memory: the home lookups made meanwhile on this
/// thread mark no line of the pool, since a resource's views, copies and binds resolve by address
/// each time (gfx `part_at`, over `overlaid`), so an overlay made later is still what they reach.
pub struct Making(bool);

/// Start a resource's making (`Making`, until dropped).
pub fn making() -> Making {
    Making(MAKING.with(|m| m.replace(true)))
}

impl Drop for Making {
    fn drop(&mut self) {
        MAKING.with(|m| m.set(self.0));
    }
}

/// Whether any overlay lies at `va` (gfx resolves a resource's part there by address then).
pub fn overlaid(va: usize) -> bool {
    if MOVED.get() == 0 {
        return false;
    }
    OVERLAYS.lock().unwrap().range(..=va).next_back().is_some_and(|(&b, o)| va < b + o.len)
}

/// `[va, va+len)` of the pool onto a GPU upload heap mapped there, its bytes carried in, its home
/// registered.
#[cfg(not(windows))]
fn overlay(va: usize, len: usize) -> Result<(), String> {
    let dev = crate::card::device0().ok_or("no device yet")?;
    if crate::card::upload_heap_type(&dev) != D3D12_HEAP_TYPE_GPU_UPLOAD {
        return Err("no GPU upload heaps on this card".into());
    }
    // ponytail: a processor write between this copy and the mapping is lost (the lines are ones
    // no resource of the game's covered yet; the game writes a buffer's bytes after making it).
    let bytes = unsafe { std::slice::from_raw_parts(va as *const u8, len) }.to_vec();
    if !windows::onyx::overlay_next(va, len) {
        return Err("the range cannot take an overlay".into());
    }
    let made = crate::card::make_heap(&dev, D3D12_HEAP_TYPE_GPU_UPLOAD, len, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS);
    let (heap, buffer, at, _) = match made {
        Ok(m) => m,
        Err(e) => {
            // Not taken by a mapping: no overlay is left asked for the next one.
            let _ = windows::onyx::overlay_next(0, 0);
            return Err(e.to_string());
        }
    };
    if at != va {
        return Err(format!("the heap mapped at {at:#x}"));
    }
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), va as *mut u8, len) };
    crate::set_home(va, len, &buffer, 0);
    OVERLAYS.lock().unwrap().insert(va, Overlay { len, _heap: heap, _buffer: buffer });
    // `ONYX_MEM_WATCH=1`: the processor's reads and writes of it, per frame.
    if let Some(l) = lines() {
        crate::watch::card_part(crate::watch::POOL_ON_CARD, l.base, l.bits.len() * 64 * PAGE, va, len);
    }
    Ok(())
}

#[cfg(windows)]
fn overlay(_va: usize, _len: usize) -> Result<(), String> {
    Err("no overlay on Windows".into())
}
