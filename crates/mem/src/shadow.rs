//! The write-only pool's card home, kept in card memory where only the card works on it
//! (`ONYX_MEM_SHADOW`, `written` by default wherever the pool is in PC memory, `card::in_pc`:
//! Linux; `0` off).
//!
//! With the pool in PC memory the card reads and writes the game's own pages over the bus: its
//! indirect argument records (GPU-written culling output, exe: X-452), and the buffers its shaders
//! write and read back (culling lists, counters, skinning and simulation outputs). Measured on the
//! full scene (runs y-b0, y-b1 against y-w4): with those ranges in card memory the passes that read
//! them run 3 to 25 times faster (hair strands 1.98 -> 0.18 ms a frame, their previous positions
//! 0.76 -> 0.03, their constraints 0.39 -> 0.11, the light proxies 0.31 -> 0.05) and the frame's
//! pass union falls from 46.3 to 41.9 ms at the same memory clock. Here the pool's home is one reserved buffer of the pool's size instead of a buffer over
//! the opened PC memory: each 64 KiB tile is mapped either to the game's own pages (the opened
//! heap, tile for tile: what the card read before) or to a tile of card memory. Every view, bind
//! and copy resolves to the same buffer and offset either way, so a tile moves under all of them
//! at once, including views translated long before.
//!
//! A tile moves onto the card when the card is about to work on it, by the switch's level:
//! - `1`: none (the reserved buffer alone: what the indirection costs);
//! - `args`: the tiles of indirect argument records (gfx's ExecuteIndirect);
//! - `written`: those and every range the card writes (unordered-access views, root unordered
//!   access, copy destinations: home lookups for a write);
//! - `all`: every tile, at the home's making.
//!
//! One copy of the bytes at a time. A moved tile's bytes are the card's; the processor's pages
//! there are made inaccessible. The processor's first touch of one (a read of what the card wrote,
//! or a write) faults, and the tile comes back before the access goes on: the card copies its
//! tile into the game's pages after all work given before and maps the tile onto them again
//! before anything given later (one step on its queue, `copy_then_map_tile`), and the pages'
//! protection is given back. Such a tile is the processor's from then on and never moves again. So the processor reads
//! what the card wrote and the card reads what the processor wrote, as on the console; the price
//! is one card wait per tile the processor touches (a measured count: `BACK`), none per frame
//! once the scene is steady. A move reads the pages behind their protection through their memory file
//! (`win::memory::read_behind`), never through the game's mapping. A tile moves
//! within a submission's step (facade's `before_submission`), the card drained first, so the
//! game's pages then hold what the card and the processor last wrote.
//!
//! Limits: the kernel's own accesses to an inaccessible page (a file read into it) fail instead of
//! faulting; the card-written tiles are no file reads' targets, but such a failure would show as
//! a failed read, not a wrong byte. A protection the game sets itself on a moved tile (XMemProtect)
//! would open it unseen.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::System::Memory::{VirtualProtect, PAGE_NOACCESS, PAGE_PROTECTION_FLAGS};

const TILE: usize = 1 << 16;
/// The card memory tiles are taken from: heaps of this size, mapped for the processor.
const SLAB: usize = 32 << 20;
const SLAB_TILES: usize = SLAB / TILE;

/// Why a range is wanted on the card; it moves when the switch's level reaches it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Why {
    Args = 2,
    Written = 3,
}

/// The switch's level: 0 off, 1 the reserved buffer alone, 2 `args`, 3 `written`, 4 `all`.
/// Unset: `written` wherever the pool is in PC memory (the default on Linux); `0` turns it off.
pub(crate) fn level() -> u8 {
    #[cfg(test)]
    if TEST_LEVEL.load(Ordering::Relaxed) > 0 {
        return TEST_LEVEL.load(Ordering::Relaxed);
    }
    static L: OnceLock<u8> = OnceLock::new();
    *L.get_or_init(|| {
        let usable = cfg!(not(windows)) && crate::card::in_pc();
        let l = match std::env::var("ONYX_MEM_SHADOW").as_deref() {
            Ok("0") => 0,
            Ok("1") => 1,
            Ok("args") => 2,
            Ok("written") => 3,
            Ok("all") => 4,
            _ if usable => 3,
            _ => 0,
        };
        if l > 0 && !usable {
            host::log!("mem: ONYX_MEM_SHADOW set but the pool is not in PC memory: off");
            return 0;
        }
        l
    })
}

#[cfg(test)]
static TEST_LEVEL: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub(crate) fn on() -> bool {
    level() > 0
}

static MOVED: host::Counter = host::Counter::new("mem: write-only pool tiles moved onto card memory (ONYX_MEM_SHADOW)");
static MOVES: host::Counter = host::Counter::new("mem: write-only pool tile moves (batches, the card drained before each)");
static MOVE_US: host::Counter = host::Counter::new("mem: write-only pool tile moves, microseconds (drain, copy, map)");
static BACK: host::Counter = host::Counter::new("mem: write-only pool tiles back on PC memory (the processor touched them: the card drained, its bytes written back)");
static BACK_US: host::Counter = host::Counter::new("mem: write-only pool tiles back on PC memory, microseconds (the faulting thread held)");
static FAILED: host::Counter = host::Counter::new("mem: write-only pool tile moves refused (the tiles stay on PC memory; said once)");

struct Slab {
    heap: ID3D12Heap,
    _buffer: ID3D12Resource,
    /// The processor's mapping of the slab.
    at: usize,
    used: usize,
}
unsafe impl Send for Slab {}

struct Shadow {
    base: usize,
    size: usize,
    home: ID3D12Resource,
    opened: ID3D12Heap,
    /// A buffer over the opened heap: the game's pages as the card writes them back.
    pc: ID3D12Resource,
    /// Per tile: 0 on the game's pages, else 1 + slab * SLAB_TILES + index; and the protection
    /// its pages had before the move.
    slot: Vec<(u32, u32)>,
    slabs: Vec<Slab>,
}
unsafe impl Send for Shadow {}

static SHADOW: Mutex<Option<Shadow>> = Mutex::new(None);
/// The pool's range once the shadow is made (for `want` and the fault handler, no lock).
static RANGE: (AtomicUsize, AtomicUsize) = (AtomicUsize::new(0), AtomicUsize::new(0));
/// Tiles asked for, tiles on the card now, tiles the processor touched (one bit each).
static ASKED: OnceLock<Vec<AtomicU64>> = OnceLock::new();
static ON_CARD: OnceLock<Vec<AtomicU64>> = OnceLock::new();
static TOUCHED: OnceLock<Vec<AtomicU64>> = OnceLock::new();
/// Ranges asked for and not yet moved.
static PENDING: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

fn bit(set: &OnceLock<Vec<AtomicU64>>, t: usize) -> bool {
    set.get().is_some_and(|v| v[t / 64].load(Ordering::Acquire) & 1 << (t % 64) != 0)
}
fn set_bit(set: &OnceLock<Vec<AtomicU64>>, t: usize, on: bool) {
    if let Some(v) = set.get() {
        if on { v[t / 64].fetch_or(1 << (t % 64), Ordering::AcqRel) } else { v[t / 64].fetch_and(!(1 << (t % 64)), Ordering::AcqRel) };
    }
}

/// The card home of the pool region at `base` (`size` bytes, PC memory lent to the card),
/// made at the first ask: the reserved buffer over it. None (said) when the card cannot.
pub(crate) fn home(base: usize, size: usize, dev: &ID3D12Device3) -> Option<ID3D12Resource> {
    let mut g = SHADOW.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = g.as_ref() {
        return (s.base == base).then(|| s.home.clone());
    }
    match make(base, size, dev) {
        Ok(s) => {
            let r = s.home.clone();
            host::log!("mem: write-only pool {} MiB at {base:#x}: its card home is a reserved buffer over its PC memory, tiles moved onto card memory at level {} (ONYX_MEM_SHADOW)", size >> 20, level());
            install(&mut g, s, level() >= 2);
            drop(g);
            if level() >= 4 {
                want_level(base, size, 4);
            }
            Some(r)
        }
        Err(e) => {
            host::log!("mem: write-only pool at {base:#x}: no reserved home ({e}); the opened PC memory stays its home");
            None
        }
    }
}

/// `s` made the shadow: its range and bit sets set; with `moves`, the moves at each submission
/// and the fault handler that brings a tile back.
fn install(g: &mut Option<Shadow>, s: Shadow, moves: bool) {
    let words = (s.size / TILE).div_ceil(64);
    for set in [&ASKED, &ON_CARD, &TOUCHED] {
        let _ = set.set((0..words).map(|_| AtomicU64::new(0)).collect());
    }
    RANGE.0.store(s.base, Ordering::Release);
    RANGE.1.store(s.size, Ordering::Release);
    *g = Some(s);
    if moves {
        windows::onyx::before_submission(carry);
        start_returns();
        unsafe { windows::Win32::System::Diagnostics::Debug::AddVectoredExceptionHandler(1, Some(touched)) };
    }
}

fn make(base: usize, size: usize, dev: &ID3D12Device3) -> Result<Shadow, String> {
    use windows::core::Interface;
    let size = size.div_ceil(TILE) * TILE;
    let opened: ID3D12Heap = unsafe { dev.OpenExistingHeapFromAddress(base as _) }.map_err(|e| format!("the PC memory as a heap: {e}"))?;
    let have = unsafe { opened.GetDesc() }.SizeInBytes as usize;
    if have < size {
        return Err(format!("the opened heap holds {have:#x} bytes, the pool's tiles {size:#x}"));
    }
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size as u64,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let mut r: Option<ID3D12Resource> = None;
    unsafe { dev.cast::<ID3D12Device>().map_err(|e| e.to_string())?.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_COMMON, None, &mut r) }.map_err(|e| format!("a reserved buffer: {e}"))?;
    let home = r.ok_or("no reserved buffer")?;
    let pc_desc = D3D12_RESOURCE_DESC { Flags: D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, ..desc };
    let mut p: Option<ID3D12Resource> = None;
    unsafe { dev.cast::<ID3D12Device>().map_err(|e| e.to_string())?.CreatePlacedResource(&opened, 0, &pc_desc, D3D12_RESOURCE_STATE_COMMON, None, &mut p) }.map_err(|e| format!("a buffer over the PC memory: {e}"))?;
    let pc = p.ok_or("no buffer over the PC memory")?;
    let tiles = (size / TILE) as u32;
    windows::onyx::map_tiles_now(&home, &[(0, tiles, &opened, 0)]).map_err(|e| format!("its tiles on the PC memory: {e}"))?;
    Ok(Shadow { base, size, home, opened, pc, slot: vec![(0, 0); tiles as usize], slabs: Vec::new() })
}

/// `[va, va+len)` is wanted on the card for `why`: moved at the next submission when the level
/// takes it. Cheap when asked again (indirect records are asked at every call).
pub fn want(va: usize, len: usize, why: Why) {
    want_level(va, len, why as u8)
}

fn want_level(va: usize, len: usize, need: u8) {
    if level() < need {
        return;
    }
    let (base, size) = (RANGE.0.load(Ordering::Acquire), RANGE.1.load(Ordering::Acquire));
    if size == 0 || va < base || va >= base + size {
        return;
    }
    let Some(asked) = ASKED.get() else { return };
    let (lo, hi) = ((va - base) / TILE, ((va + len.max(1)).min(base + size) - base).div_ceil(TILE));
    let mut new = false;
    for t in lo..hi {
        let bit = 1u64 << (t % 64);
        if asked[t / 64].load(Ordering::Relaxed) & bit == 0 && asked[t / 64].fetch_or(bit, Ordering::Relaxed) & bit == 0 {
            new = true;
        }
    }
    if new {
        PENDING.lock().unwrap_or_else(|e| e.into_inner()).push((base + lo * TILE, (hi - lo) * TILE));
    }
}

/// Bytes of the pool on card memory now.
pub(crate) fn card_bytes() -> usize {
    SHADOW.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |s| s.slot.iter().filter(|x| x.0 != 0).count() * TILE)
}

/// Before each submission (facade's `before_submission`): the tiles asked for moved.
fn carry() {
    let wanted = std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner()));
    if wanted.is_empty() {
        return;
    }
    let t = std::time::Instant::now();
    let mut g = SHADOW.lock().unwrap_or_else(|e| e.into_inner());
    let Some(s) = g.as_mut() else { return };
    if let Err(e) = s.move_tiles(&wanted) {
        if FAILED.hit() == 1 {
            host::log!("mem: write-only pool tiles stay on PC memory: {e}");
        }
    }
    MOVE_US.add(t.elapsed().as_micros() as u64);
}

impl Shadow {
    /// The tiles of `wanted` not yet on the card and never touched by the processor since a
    /// move, moved there (the card drained first).
    fn move_tiles(&mut self, wanted: &[(usize, usize)]) -> Result<(), String> {
        let mut tiles: Vec<usize> = wanted.iter().flat_map(|&(va, len)| (va - self.base) / TILE..(va - self.base + len) / TILE).filter(|&t| self.slot[t].0 == 0 && !bit(&TOUCHED, t)).collect();
        tiles.sort_unstable();
        tiles.dedup();
        if tiles.is_empty() {
            return Ok(());
        }
        let dev = crate::card::device0().ok_or("no device")?;
        windows::onyx::drain()?;
        let mut binds: Vec<(u32, u32, usize, u32)> = Vec::new();
        for &t in &tiles {
            if self.slabs.last().is_none_or(|s| s.used == SLAB_TILES) {
                let (heap, buffer, at, _) = crate::card::make_heap(&dev, D3D12_HEAP_TYPE_GPU_UPLOAD, SLAB, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS).map_err(|e| format!("a card heap of {} MiB: {e}", SLAB >> 20))?;
                crate::ledger::heap("mem: the write-only pool's tiles on the card", &heap);
                self.slabs.push(Slab { heap, _buffer: buffer, at, used: 0 });
            }
            let k = self.slabs.len() - 1;
            let slab = self.slabs.last_mut().unwrap();
            let i = slab.used;
            let va = self.base + t * TILE;
            // The processor's pages closed first, then their bytes read behind the protection:
            // a write racing the move either lands before the read or faults and waits for it.
            // Marked on the card before its pages close: a processor access from then on faults
            // into `touched`, which waits for this move (the shadow's lock) and brings it back.
            set_bit(&ON_CARD, t, true);
            let mut old = PAGE_PROTECTION_FLAGS(0);
            if let Err(e) = unsafe { VirtualProtect(va as _, TILE, PAGE_NOACCESS, &mut old) } {
                set_bit(&ON_CARD, t, false);
                return Err(format!("the tile at {va:#x} could not be closed to the processor: {e}"));
            }
            let card = unsafe { std::slice::from_raw_parts_mut((slab.at + i * TILE) as *mut u8, TILE) };
            if let Err(e) = windows::onyx::read_behind(va, card) {
                let _ = unsafe { VirtualProtect(va as _, TILE, old, &mut PAGE_PROTECTION_FLAGS(0)) };
                set_bit(&ON_CARD, t, false);
                return Err(e);
            }
            slab.used += 1;
            self.slot[t] = ((1 + k * SLAB_TILES + i) as u32, old.0);
            match binds.last_mut() {
                Some(b) if b.0 + b.1 == t as u32 && b.2 == k && b.3 + b.1 == i as u32 => b.1 += 1,
                _ => binds.push((t as u32, 1, k, i as u32)),
            }
        }
        let runs: Vec<(u32, u32, &ID3D12Heap, u32)> = binds.iter().map(|&(t, n, k, i)| (t, n, &self.slabs[k].heap, i)).collect();
        windows::onyx::map_tiles_now(&self.home, &runs)?;
        MOVES.hit();
        MOVED.add(tiles.len() as u64);
        if MOVES.get() <= 8 || MOVES.get() % 64 == 0 {
            host::log!("mem: write-only pool: {} tiles moved onto card memory ({} moved in all, {} back, {} MiB on the card now)", tiles.len(), MOVED.get(), BACK.get(), self.slot.iter().filter(|x| x.0 != 0).count() * TILE >> 20);
        }
        Ok(())
    }

    /// Tile `t` back on the game's pages: the card drained, its bytes written there, the tile
    /// mapped onto them, their protection given back. (Its slab tile is not reused.)
    fn back(&mut self, t: usize) -> Result<(), String> {
        let (slot, protect) = self.slot[t];
        if slot == 0 {
            return Ok(());
        }
        let (k, i) = ((slot - 1) as usize / SLAB_TILES, (slot - 1) as usize % SLAB_TILES);
        let va = self.base + t * TILE;
        // The card copies its tile into the game's pages after all it was given, and the tile is
        // mapped onto them before anything given later: no submission is held meanwhile.
        windows::onyx::copy_then_map_tile(&self.home, t as u32, &self.opened, t as u32, &self.slabs[k]._buffer, (i * TILE) as u64, &self.pc, (t * TILE) as u64, TILE as u64)?;
        unsafe { VirtualProtect(va as _, TILE, PAGE_PROTECTION_FLAGS(protect), &mut PAGE_PROTECTION_FLAGS(0)) }.map_err(|e| format!("the tile at {va:#x} could not be opened again: {e}"))?;
        self.slot[t] = (0, 0);
        set_bit(&TOUCHED, t, true);
        set_bit(&ON_CARD, t, false);
        Ok(())
    }
}

/// The tile a faulting thread waits for (the work runs on a thread of its own, off the fault's
/// small stack): (asked, done) sequence numbers and the tile.
struct Returns {
    asked: u64,
    done: u64,
    tile: Option<usize>,
    /// What touched it: a write (else a read), and the instruction's address.
    by: (bool, usize),
}
static RETURNS: Mutex<Returns> = Mutex::new(Returns { asked: 0, done: 0, tile: None, by: (false, 0) });
static RETURNED: Condvar = Condvar::new();

fn start_returns() {
    let _ = std::thread::Builder::new().name("mem: pool tiles back to the processor".into()).spawn(|| loop {
        let (t, by) = {
            let mut r = RETURNS.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(t) = r.tile {
                    break (t, r.by);
                }
                r = RETURNED.wait(r).unwrap_or_else(|e| e.into_inner());
            }
        };
        if BACK.get() < 256 {
            host::log!("mem: write-only pool: the processor {} the card's tile {t} at {:#x} (instruction {:#x}): it comes back to PC memory", if by.0 { "writes" } else { "reads" }, RANGE.0.load(Ordering::Acquire) + t * TILE, by.1);
        }
        let at = std::time::Instant::now();
        {
            let mut g = SHADOW.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(s) = g.as_mut() {
                if let Err(e) = s.back(t) {
                    host::log!("mem: write-only pool: tile {t} could not come back to the processor: {e}");
                }
            }
        }
        BACK.hit();
        BACK_US.add(at.elapsed().as_micros() as u64);
        let mut r = RETURNS.lock().unwrap_or_else(|e| e.into_inner());
        r.tile = None;
        r.done += 1;
        RETURNED.notify_all();
    });
}

/// The processor touched a page: when it lies in a tile on the card, the tile comes back before
/// the access goes on (`back`, on the returns thread; this thread waits).
unsafe extern "system" fn touched(p: *mut windows::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS) -> i32 {
    let r = unsafe { &*(*p).ExceptionRecord };
    if r.ExceptionCode != windows::Win32::Foundation::EXCEPTION_ACCESS_VIOLATION || r.NumberParameters < 2 {
        return 0;
    }
    let at = r.ExceptionInformation[1];
    let (base, size) = (RANGE.0.load(Ordering::Acquire), RANGE.1.load(Ordering::Acquire));
    if at < base || at >= base + size {
        return 0;
    }
    let t = (at - base) / TILE;
    if !bit(&ON_CARD, t) {
        // Already back (another thread's fault brought it): the access may go on.
        return if bit(&TOUCHED, t) { -1 } else { 0 };
    }
    back_now(t, (r.ExceptionInformation[0] == 1, r.ExceptionAddress as usize));
    -1
}

/// Tile `t` back to the processor if it is on the card (`back`, on the returns thread; this
/// thread waits for it). `by`: the access that asks (a write, its instruction), for the log.
fn back_now(t: usize, by: (bool, usize)) {
    let mut g = RETURNS.lock().unwrap_or_else(|e| e.into_inner());
    while g.tile.is_some() {
        g = RETURNED.wait(g).unwrap_or_else(|e| e.into_inner());
    }
    if !bit(&ON_CARD, t) {
        return;
    }
    g.asked += 1;
    let mine = g.asked;
    g.tile = Some(t);
    g.by = by;
    RETURNED.notify_all();
    while g.done < mine {
        g = RETURNED.wait(g).unwrap_or_else(|e| e.into_inner());
    }
}

static READ_BACKS: host::Counter = host::Counter::new("mem: write-only pool tiles brought back for a processor read that checks the pages' protection first (stream's conversions of processor-written textures)");

/// The processor is about to read `[va, va + len)` by a path that checks the pages' protection
/// before it reads (a readability test, a read of the kernel's), so it would not fault: every
/// pool tile of it on the card comes back first, as such an access's fault would bring it
/// (`touched`), and the pages are the processor's again with the bytes last written there. A
/// tile on the card is closed to the processor only because its bytes live on the card: it is
/// never "not there" (stream's readability test took such a tile's texture for one whose bytes
/// are missing and skipped its conversion). Returns the tiles brought back.
pub fn processor_reads(va: usize, len: usize) -> usize {
    let (base, size) = (RANGE.0.load(Ordering::Acquire), RANGE.1.load(Ordering::Acquire));
    if len == 0 || size == 0 || va + len <= base || va >= base + size {
        return 0;
    }
    let (first, last) = ((va.max(base) - base) / TILE, ((va + len).min(base + size) - 1 - base) / TILE);
    let mut n = 0;
    for t in first..=last {
        if bit(&ON_CARD, t) {
            back_now(t, (false, 0));
            n += 1;
        }
    }
    if n > 0 {
        READ_BACKS.add(n as u64);
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On the card (Linux): the pool's reserved home over its PC memory reads the processor's
    /// bytes; a tile moved onto card memory holds what the card writes there while the
    /// processor's pages are closed; the processor's first read of the tile brings it back with
    /// the card's bytes, and the card then reads what the processor writes there; a tile left
    /// in place reads the processor's page throughout.
    #[test]
    #[cfg(not(windows))]
    fn a_tile_on_the_card_comes_back_with_the_cards_bytes_when_the_processor_touches_it() {
        use windows::core::Interface;
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
        use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
        use windows::Win32::Graphics::Dxgi::*;
        use windows::Win32::System::Memory::*;
        use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
        let _serial = crate::serial();
        windows::onyx::catch_faults();
        let dev: ID3D12Device = unsafe {
            let f: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
            let a: IDXGIAdapter = f.EnumAdapters(0).unwrap();
            let mut d: Option<ID3D12Device> = None;
            D3D12CreateDevice(&a, D3D_FEATURE_LEVEL_11_0, &mut d).unwrap();
            d.unwrap()
        };
        if crate::card::upload_heap_type(&dev) != D3D12_HEAP_TYPE_GPU_UPLOAD {
            return eprintln!("skipped: no GPU upload heaps");
        }
        crate::attach_device(&dev);
        TEST_LEVEL.store(3, Ordering::Relaxed);
        let len = 4 * TILE;
        let at = unsafe { VirtualAlloc(None, len, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) } as usize;
        let pc = |i: usize| (i / 8) as u64 * 3 + 1;
        for i in (0..len).step_by(8) {
            unsafe { *((at + i) as *mut u64) = pc(i) };
        }
        let s = make(at, len, &dev.cast().unwrap()).unwrap();
        let home = s.home.clone();
        install(&mut SHADOW.lock().unwrap(), s, true);
        let q: ID3D12CommandQueue = unsafe { dev.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }) }.unwrap();
        let buffer = |ty: D3D12_HEAP_TYPE, n: usize, state: D3D12_RESOURCE_STATES| {
            let d = D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: n as u64, Height: 1, DepthOrArraySize: 1, MipLevels: 1, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ..Default::default() };
            let mut r: Option<ID3D12Resource> = None;
            unsafe { dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: ty, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &d, state, None, &mut r) }.unwrap();
            r.unwrap()
        };
        let back = buffer(D3D12_HEAP_TYPE_READBACK, len, D3D12_RESOURCE_STATE_COPY_DEST);
        let up = buffer(D3D12_HEAP_TYPE_UPLOAD, 256, D3D12_RESOURCE_STATE_GENERIC_READ);
        let run = |record: &dyn Fn(&ID3D12GraphicsCommandList)| unsafe {
            let al: ID3D12CommandAllocator = dev.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let l: ID3D12GraphicsCommandList = dev.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &al, None).unwrap();
            record(&l);
            l.Close().unwrap();
            q.ExecuteCommandLists(&[Some(l.cast().unwrap())]);
            let f: ID3D12Fence = dev.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            q.Signal(&f, 1).unwrap();
            let e = CreateEventW(None, false, false, None).unwrap();
            f.SetEventOnCompletion(1, e).unwrap();
            WaitForSingleObject(e, INFINITE);
        };
        let mut p = std::ptr::null_mut();
        unsafe { back.Map(0, None, Some(&mut p)) }.unwrap();
        let card = |i: usize| unsafe { *((p as usize + i) as *const u64) };
        run(&|l| unsafe { l.CopyBufferRegion(&back, 0, &home, 0, len as u64) });
        assert!((0..len).step_by(8).all(|i| card(i) == pc(i)), "the reserved home reads the processor's bytes");
        // Tile 1 wanted for a write: moved at the next submission.
        want(at + TILE + 100, 8, Why::Written);
        let mut u = std::ptr::null_mut();
        unsafe { up.Map(0, None, Some(&mut u)) }.unwrap();
        unsafe { *(u as *mut u64) = 0xcafe };
        run(&|l| unsafe { l.CopyBufferRegion(&home, (TILE + 16) as u64, &up, 0, 8) });
        assert!(bit(&ON_CARD, 1) && !bit(&ON_CARD, 0) && !bit(&ON_CARD, 2), "tile 1 alone moved");
        assert_eq!(unsafe { std::ptr::read_volatile((at + 2 * TILE + 8) as *const u64) }, pc(2 * TILE + 8), "a tile in place stays the processor's");
        let before = BACK.get();
        // The processor reads what the card wrote: the tile comes back first.
        assert_eq!(unsafe { std::ptr::read_volatile((at + TILE + 16) as *const u64) }, 0xcafe, "the processor reads the card's write");
        assert_eq!(BACK.get(), before + 1);
        assert!(!bit(&ON_CARD, 1) && bit(&TOUCHED, 1));
        unsafe { *((at + TILE + 4096) as *mut u64) = 0xbeef };
        run(&|l| unsafe { l.CopyBufferRegion(&back, 0, &home, 0, len as u64) });
        assert_eq!((card(TILE + 16), card(TILE + 4096)), (0xcafe, 0xbeef), "the card reads the processor's page again");
        assert!((TILE..2 * TILE).step_by(8).filter(|&i| i != 16 + TILE && i != 4096 + TILE).all(|i| card(i) == pc(i)), "the rest of the tile as it was");
        // A touched tile is not moved again.
        want(at + TILE, 8, Why::Written);
        run(&|_| {});
        assert!(!bit(&ON_CARD, 1));
        // A read that checks the pages' protection first (stream's readability test) brings a
        // tile on the card back first: the pages are readable again, with the bytes last written.
        want(at + 2 * TILE + 100, 8, Why::Written);
        run(&|_| {});
        assert!(bit(&ON_CARD, 2), "tile 2 on the card");
        let readable = || {
            let mut m = MEMORY_BASIC_INFORMATION::default();
            unsafe { VirtualQuery(Some((at + 2 * TILE) as _), &mut m, size_of::<MEMORY_BASIC_INFORMATION>()) };
            m.Protect.0 & (PAGE_READONLY.0 | PAGE_READWRITE.0) != 0
        };
        assert!(!readable(), "closed to the processor while on the card");
        let before = BACK.get();
        assert_eq!(processor_reads(at + 2 * TILE + 8, 16), 1, "one tile brought back");
        assert!(!bit(&ON_CARD, 2) && bit(&TOUCHED, 2) && BACK.get() == before + 1);
        assert!(readable(), "readable again");
        assert_eq!(unsafe { std::ptr::read_volatile((at + 2 * TILE + 8) as *const u64) }, pc(2 * TILE + 8), "its bytes");
        assert_eq!(processor_reads(at + 2 * TILE, 8), 0, "nothing on the card any more");
        assert_eq!(processor_reads(at + len, 8), 0, "outside the pool: nothing");
        *SHADOW.lock().unwrap() = None;
        RANGE.1.store(0, Ordering::Release);
        TEST_LEVEL.store(0, Ordering::Relaxed);
        unsafe { VirtualFree(at as _, 0, MEM_RELEASE) }.unwrap();
    }
}
