//! The game's view table and the game-slot to host-slot remap (PLAN section 6).
//!
//! exe: X-230..X-241
//! The game's shader-visible view heap is its own memory (p1 | p2 | p3, the last part a ring of
//! table chunks), with 1,245,184 slots of 32-byte console records; the driver allows 1,000,000.
//! Beside it sits one real shader-visible heap of host slots. A ring slot maps by its offset into
//! a host ring of the same size at the top of the host heap, so a table bound from the ring is a
//! contiguous host range. Any other slot gets a host slot at its first write and keeps it (the
//! game never frees persistent slots, X-237).
//!
//! A shader-visible heap cannot be read by the processor, not even by a descriptor copy, so on
//! Windows every host slot also lives in a CPU-only mirror heap: views are written and copied
//! there, and each written slot is then copied into the shader-visible heap. On Linux the host
//! heap is its own mirror (`MIRROR`).

use std::sync::atomic::{AtomicU32, Ordering::*};
use std::sync::{Arc, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;

mod ring; // lane I2: host ring chunks given per game chunk, freed by the card
pub(crate) mod truth; // lane I1 r3k: ONYX_SLOT_TRUTH, the game's record against the host slot

/// The console's descriptor record (X-241): game slots are this far apart.
pub(crate) const RECORD: usize = 32;
/// The host heap's slots: what the card allows a shader-visible view heap (OPTIONS19), at most
/// The host heap's slots: what the card allows a shader-visible view heap (OPTIONS19), at most
/// 2^21 (the engine slot table's reach); where the card does not say, the largest the driver
/// makes, tried from 2^21 down to 1,000,000 (the tier's guaranteed floor). The game's ring alone
/// takes most of 1,000,000, so at that size the game's other slots share what is left with gfx's
/// own views (gate5i ran out). Sized once, on the device the first caller has (the remainder
/// table at device creation, before gfx's device is registered).
pub(crate) fn host_slots() -> u32 {
    host_slots_on(None)
}

pub(crate) fn host_slots_on(dev: Option<&ID3D12Device>) -> u32 {
    static N: OnceLock<u32> = OnceLock::new();
    *N.get_or_init(|| {
        let held = crate::device();
        let Some(dev) = dev.or(held.as_ref()) else {
            host::log!("gfx: the host view heap sized with no device (1,000,000)");
            return 1_000_000;
        };
        let mut o = D3D12_FEATURE_DATA_D3D12_OPTIONS19::default();
        let said = unsafe { dev.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS19, &mut o as *mut _ as *mut _, std::mem::size_of_val(&o) as u32) }.is_ok();
        let max = if said { o.MaxViewDescriptorHeapSize } else { 0 };
        let n = if max != 0 {
            max.clamp(1_000_000, 1 << 21)
        } else {
            [1u32 << 21, 1_310_720, 1 << 20, 1_000_000]
                .into_iter()
                .find(|&n| {
                    let d = D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: n, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0 };
                    let made = n == 1_000_000 || unsafe { dev.CreateDescriptorHeap::<ID3D12DescriptorHeap>(&d) }.is_ok();
                    if !made {
                        host::log!("gfx: a view heap of {n} slots refused by the driver");
                    }
                    made
                })
                .unwrap()
        };
        host::log!("gfx: the card allows a view heap of {max} slots (OPTIONS19 {}; 0: not said); host heap of {n}", if said { "answered" } else { "not supported" });
        n
    })
}

/// Whether the host heap has a CPU-only mirror. Direct3D 12 lets no descriptor copy read a
/// shader-visible heap, so on Windows every view is written into the mirror and copied from there
/// into the shader-visible heap. The Linux device (facade) reads a shader-visible heap's records
/// as it reads any heap's, so there the host heap is its own mirror: a view is written once, and
/// each descriptor copy between table slots is one copy, not two (with a raw twin, two, not
/// four), each the Vulkan descriptor write it was before.
const MIRROR_ON_WINDOWS: bool = !cfg!(target_os = "linux");
#[allow(non_snake_case)]
fn MIRROR() -> bool {
    MIRROR_ON_WINDOWS || off('m')
}

/// Diag `ONYX_VIEWS2_OFF=<letters>`: round 2 of the view changes turned back, each by its letter
/// (m the mirror heap kept, f twins by game handle in a map, n no per-thread view cache, p no
/// per-thread spare host slots): to find which one a fault follows.
pub(crate) fn off(c: char) -> bool {
    static S: OnceLock<String> = OnceLock::new();
    S.get_or_init(|| std::env::var("ONYX_VIEWS2_OFF").unwrap_or_default()).contains(c)
}

pub(crate) struct Views {
    pub(crate) base: usize,
    slots: usize,
    pub(crate) host: ID3D12DescriptorHeap,
    host_cpu: usize,
    /// Kept alive: the handles above point into it. None where the host heap is its own mirror
    /// (`MIRROR`).
    _mirror: Option<ID3D12DescriptorHeap>,
    mirror_cpu: usize,
    host_gpu: u64,
    incr: usize,
    /// Game slot -> host slot + 1 (0: none yet).
    map: Box<[AtomicU32]>,
    next: AtomicU32,
    /// The ring's game slots [lo, hi), once known.
    ring: OnceLock<(usize, usize)>,
    /// The host ring's slots (a whole number of the game's chunks; the game ring's size where
    /// it fits): game ring slot i is host ring slot i mod this.
    host_ring: OnceLock<usize>,
    /// Per host ring chunk: the game chunk last written there + 1, and the present it was (the
    /// fixed fold, `ONYX_RING_FOLD=1`).
    chunk_owner: OnceLock<Box<[std::sync::atomic::AtomicU64]>>,
    /// (lane I2) A folded ring's host chunks, given per game chunk at its first use (ring.rs).
    chunks: OnceLock<ring::Chunks>,
    /// The slot table (t2 in REMAINDER_SPACE, agreed with lane D): one u32 per game slot, the host
    /// slot behind it (u32::MAX: none yet), for programs that index the view heap directly.
    slot_table: ID3D12Resource,
    slot_ptr: usize,
    /// Host slots gfx has put a view in (a bit each): a copy from one it never wrote hands the
    /// card a stale or never-made descriptor.
    written: Box<[std::sync::atomic::AtomicU64]>,
    /// Per host slot: the game slot whose view it holds + 1 (0: none or one of gfx's own). In a
    /// folded ring a host slot another game slot wrote holds that slot's view, not this one's.
    by: Box<[AtomicU32]>,
    /// Per host slot: the host slot of its raw twin + 1 (0: none yet), given at the first buffer
    /// view there that is not raw and kept with the slot (a twin changes when its slot does, so a
    /// list in flight never reads a twin another slot took).
    twins: Box<[AtomicU32]>,
    /// Per host slot, what its raw twin (in `twins`) was made of (`TwinSrc::key`; zeros: none
    /// known): a copy of the slot's view takes the twin with it when its twin source is that one.
    twin_keys: Box<[[std::sync::atomic::AtomicU64; 3]]>,
    /// Per host slot: the present count when gfx last put a view in it + 1 (0: never). With `by`,
    /// which lap of the game's ring a table entry's view is from (the contract's unwritten line).
    when: Box<[AtomicU32]>,
    /// The null raw view's host slot (`null_raw`).
    null_raw: OnceLock<u32>,
    /// (lane I2) Host slots below the ring given back (a twin whose slot's view needs none now),
    /// each with the present it was given back at: taken again only `SPARE_AFTER` presents later,
    /// when no list in flight can still read it (X-715: the game reuses a ring chunk once the
    /// fence of its last submission has passed, about two frames).
    spare: std::sync::Mutex<std::collections::VecDeque<(u32, u64)>>,
}

/// A thread's own given-back host slots (`Views::give_back`), in the order given back: handed to
/// the shared list when the thread ends.
struct MySpare(std::cell::RefCell<std::collections::VecDeque<(u32, u64)>>);
impl Drop for MySpare {
    fn drop(&mut self) {
        if let Some(v) = get() {
            v.spare.lock().unwrap_or_else(|e| e.into_inner()).extend(self.0.borrow_mut().drain(..));
        }
    }
}
thread_local! {
    static MY_SPARE: MySpare = MySpare(std::cell::RefCell::new(std::collections::VecDeque::new()));
}
const MY_SPARE_MOST: usize = 1 << 14;

/// Presents a given-back host slot waits before it is taken again (lists in flight: two frames).
const SPARE_AFTER: u64 = 3;
/// Tests: presents added to the count (the meter counts none without a window).
#[cfg(test)]
pub(crate) static TEST_PRESENTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
fn presents_now() -> u64 {
    #[cfg(test)]
    return host::meter::presents() + TEST_PRESENTS.load(Relaxed);
    #[cfg(not(test))]
    host::meter::presents()
}
pub(crate) static TWINS_GIVEN_BACK: host::Counter = host::Counter::new("gfx: raw twin host slots given back (their slot's view needs no twin now)");
pub(crate) static SPARES_TAKEN: host::Counter = host::Counter::new("gfx: given-back host slots taken again (three presents later)");

static UNWRITTEN_SOURCES: host::Counter = host::Counter::new("gfx: descriptor copies from a game slot gfx never made a view in (a record the game wrote itself; the card gets a stale or never-made descriptor)");

static VIEWS: OnceLock<Views> = OnceLock::new();
static RING_REUSED_SOON: host::Counter = host::Counter::new("gfx: host ring chunks taken by another game chunk within two presents (a list in flight may read the new views)");
static PERSISTENT: host::Counter = host::Counter::new("gfx: game view slots given a host slot");

pub(crate) fn get() -> Option<&'static Views> {
    VIEWS.get()
}

/// Make the host heap for the game's view table at `base` with `slots` game slots.
pub(crate) fn make(dev: &ID3D12Device, base: usize, slots: usize) -> windows::core::Result<&'static Views> {
    host_slots_on(Some(dev));
    crate::card::view_table(slots, host_slots());
    let d = D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: host_slots(), Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0 };
    let host: ID3D12DescriptorHeap = unsafe { dev.CreateDescriptorHeap(&d) }?;
    mem::ledger::descriptors("gfx: the view table's heap", &host);
    let mirror: Option<ID3D12DescriptorHeap> = if MIRROR() { Some(unsafe { dev.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE, ..d }) }?) } else { None };
    let props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() };
    let tdesc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: slots as u64 * 4, Height: 1, DepthOrArraySize: 1, MipLevels: 1,
        SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ..Default::default()
    };
    let mut table: Option<ID3D12Resource> = None;
    unsafe { dev.CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &tdesc, D3D12_RESOURCE_STATE_GENERIC_READ, None, &mut table) }?;
    let slot_table = table.unwrap();
    let mut slot_ptr = std::ptr::null_mut();
    unsafe { slot_table.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }), Some(&mut slot_ptr)) }?;
    unsafe { std::ptr::write_bytes(slot_ptr as *mut u8, 0xff, slots * 4) };
    let v = Views {
        base,
        slots,
        host_cpu: unsafe { host.GetCPUDescriptorHandleForHeapStart() }.ptr,
        host_gpu: unsafe { host.GetGPUDescriptorHandleForHeapStart() }.ptr,
        mirror_cpu: unsafe { mirror.as_ref().unwrap_or(&host).GetCPUDescriptorHandleForHeapStart() }.ptr,
        _mirror: mirror,
        incr: unsafe { dev.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) } as usize,
        host,
        map: (0..slots).map(|_| AtomicU32::new(0)).collect(),
        next: AtomicU32::new(0),
        ring: OnceLock::new(),
        host_ring: OnceLock::new(),
        chunk_owner: OnceLock::new(),
        chunks: OnceLock::new(),
        slot_table,
        slot_ptr: slot_ptr as usize,
        written: (0..host_slots().div_ceil(64)).map(|_| std::sync::atomic::AtomicU64::new(0)).collect(),
        by: (0..host_slots()).map(|_| AtomicU32::new(0)).collect(),
        twins: (0..host_slots()).map(|_| AtomicU32::new(0)).collect(),
        twin_keys: (0..host_slots()).map(|_| Default::default()).collect(),
        when: (0..host_slots()).map(|_| AtomicU32::new(0)).collect(),
        null_raw: OnceLock::new(),
        spare: Default::default(),
    };
    if VIEWS.set(v).is_err() {
        host::stop!("gfx: a second placed view heap (the first kept: the second's handles reach no view)", ());
    }
    #[cfg(target_os = "linux")]
    twin_check_start();
    host::log!("gfx: the game's view table at {base:#x}, {slots} slots, beside a host heap of {}", host_slots());
    Ok(VIEWS.get().unwrap())
}

/// Diag `ONYX_TWIN_CHECK=1` (Linux, where a descriptor handle is the address of the facade's
/// record of the slot: its kind byte first, its resource's number at byte 4, a view's
/// description from byte 20, its dimension at byte 24): once a second, every game slot's raw-read entry (the slot table's twin run, the
/// host slot a raw read of that game slot reads) is looked at, and the entries naming a host slot
/// whose view is a texture are counted and the first few said: a raw read there takes a
/// texture's descriptor for a buffer's.
#[cfg(target_os = "linux")]
fn twin_check_start() {
    if std::env::var("ONYX_TWIN_CHECK").as_deref() != Ok("1") {
        return;
    }
    let _ = std::thread::Builder::new().name("gfx: twin check".into()).spawn(|| {
        let mut last = 0u64;
        loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
        let Some(v) = get() else { continue };
        let null = v.null_raw.get().copied();
        let (mut tex, mut checked, mut ex) = (0u64, 0u64, Vec::new());
        for g in 0..v.slots.min(1 << 21) {
            let Some((remap, twin)) = crate::engine::slot_entries(g) else { break };
            if Some(twin) == null || twin >= host_slots() {
                continue;
            }
            checked += 1;
            let at = v.host_cpu + twin as usize * v.incr;
            let (kind, described, resource, dim) = unsafe { (*(at as *const u8), *((at + 1) as *const u8), std::ptr::read_unaligned((at + 4) as *const u64), *((at + 24) as *const i32)) };
            // A null view (no resource) reads zeros as any kind: not counted.
            let texture = matches!(kind, 3 | 4) && resource != 0 && (described == 0 || dim != 1);
            if texture {
                tex += 1;
                let by = v.by[twin as usize].load(Relaxed);
                let when = v.when[twin as usize].load(Relaxed);
                ex.push((when, format!("game slot {g}: remap {remap}, twin {twin} (kind {kind}, dimension {dim}; holds game slot {}'s view, written at present {}; facts {:?}; the remap slot's twin {})", by as i64 - 1, when as i64 - 1, v.host_facts(twin), v.twins.get(remap as usize).map_or(0, |t| t.load(Relaxed)) as i64 - 1)));
            }
        }
        if tex > 0 && tex != last {
            // The latest written first.
            ex.sort_by(|a, b| b.0.cmp(&a.0));
            let zero_facts = ex.iter().filter(|e| e.1.contains("facts [0, 0, 0, 0, 0, 0, 0, 0]")).count();
            host::log!("gfx: twin check at present {}: {tex} of {checked} raw-read entries name a host slot holding a texture view ({zero_facts} of them with no facts at their host slot); the latest written: {}", presents_now(), ex.iter().take(8).map(|e| e.1.as_str()).collect::<Vec<_>>().join("; "));
        }
        last = tex;
        }
    });
}

/// The game's ring chunk in slots (X-715): tables are cut inside one, and a chunk is used again
/// only once the fence of its last submission has passed. READ from the game at the ring's naming
/// (`ring_chunk`), never ours: 0 until then. (It was a constant 8,192, 256 KiB, inferred from the
/// 27 MiB total; the game's is 128 KiB, 4,096 records, 216 chunks: two game chunks with their own
/// fences shared one host chunk, the odd one's retirement unread: run 40's 1,791 "no ring chunk's
/// start".)
static CHUNK_SLOTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The game's ring chunk in slots (0 before the ring is named).
pub(crate) fn chunk() -> usize {
    CHUNK_SLOTS.load(Relaxed)
}

/// (lane I2, F32) The game's ring chunk, read where the game keeps it: site `view_ring_chunk`
/// (gfx.sites.txt, X-715), the u32 chunk bytes then the u32 chunk count the ring is made of
/// (copied there from the game's settings, +0x158 of its 0x1e8-byte block: 0x20000 and 216). The
/// slots of one chunk, if they are whole records and the count of them is the ring's `bytes`.
fn ring_chunk(bytes: usize) -> Result<usize, String> {
    // (tests: the game's 128 KiB chunks over the test's ring; the view table is one a process)
    #[cfg(test)]
    return chunk_of(0x20000, bytes / 0x20000, bytes);
    #[cfg(not(test))]
    {
        let at = site("view_ring_chunk").ok_or("no view_ring_chunk in sites gfx.sites.txt")?;
        let (Some(size), Some(count)) = (read::<u32>(at), read::<u32>(at + 4)) else { return Err(format!("view_ring_chunk {at:#x} not readable")) };
        chunk_of(size as usize, count as usize, bytes)
    }
}

/// The slots of a chunk of `size` bytes, `count` of them making a ring of `bytes`.
fn chunk_of(size: usize, count: usize, bytes: usize) -> Result<usize, String> {
    if size == 0 || size % RECORD != 0 || size.checked_mul(count) != Some(bytes) {
        return Err(format!("the game's ring chunk ({size:#x} bytes x {count}) is not whole records making the ring's {bytes:#x} bytes"));
    }
    Ok(size / RECORD)
}

/// The ring's game addresses: [start, end) (None before it is named).
pub(crate) fn ring_bounds() -> Option<(usize, usize)> {
    let v = get()?;
    let &(a, b) = v.ring.get()?;
    Some((v.base + a * RECORD, v.base + b * RECORD))
}
/// Host slots kept beside the game's own for gfx's views (directory, null, ray tracing, twins).
const OWN_RESERVE: usize = 65_536;

/// The host ring for a game ring of `n` slots in chunks of `chunk` slots beside `others` slots
/// kept elsewhere, in a host heap of `host`: `n` where it fits, else the most whole game chunks
/// that divide its chunk count.
pub(crate) fn ring_size(n: usize, chunk: usize, others: usize, host: usize) -> Option<usize> {
    let room = host.saturating_sub(others + OWN_RESERVE);
    if n <= room {
        return Some(n);
    }
    let c = (chunk > 0 && n % chunk == 0).then_some(n / chunk)?;
    (1..=c).rev().find(|d| c % d == 0 && d * chunk <= room).map(|d| d * chunk)
}

/// The ring part of the game's view table: `bytes` from game address `lo`. Its slots map by offset
/// into a host ring at the top of the host heap: the game ring's size where the heap holds it
/// beside the game's other slots, else a whole divisor of its chunks (the 3080's 1,000,000 hold
/// 108 of the game's 216; the chunk is the game's, read: `ring_chunk`): game chunk k is host chunk
/// k mod that (with ONYX_RING_FOLD=1; else given per use, ring.rs), so a table stays contiguous and
/// the chunks in flight (the game takes them in ring order, about two frames' worth) never share
/// one; a host chunk taken again within two presents is counted and logged.
pub fn set_view_ring(lo: usize, bytes: usize) {
    let Some(v) = get() else { return host::stop!("gfx: the view ring named before the view table exists (no ring)", ()) };
    let (a, b) = ((lo - v.base) / RECORD, (lo - v.base + bytes) / RECORD);
    let n = b - a;
    let chunk = match ring_chunk(bytes) {
        Ok(c) => c,
        Err(e) => {
            host::log!("gfx: {e}");
            return host::stop!("gfx: the view ring's chunk could not be read from the game (no ring: its slots get host slots one by one)", ());
        }
    };
    CHUNK_SLOTS.store(chunk, Relaxed);
    host::log!("gfx: the game's ring chunk: {} bytes ({chunk} records), {} chunks (read from the game, X-715)", chunk * RECORD, n / chunk);
    let r = ring_size(n, chunk, v.slots.saturating_sub(n) + v.next.load(Relaxed) as usize, host_slots() as usize);
    let Some(r) = r.filter(|_| b <= v.slots) else {
        host::log!("gfx: view ring slots [{a}, {b}) of {}; {} persistent host slots taken", v.slots, v.next.load(Relaxed));
        return host::stop!("gfx: the view ring does not fit the host heap (no ring: its slots get host slots one by one)", ());
    };
    if v.ring.set((a, b)).is_err() {
        return host::stop!("gfx: the view ring named twice (the first kept)", ());
    }
    let _ = v.host_ring.set(r);
    let _ = v.chunk_owner.set((0..r.div_ceil(chunk)).map(|_| std::sync::atomic::AtomicU64::new(0)).collect());
    // (lane I2) A folded ring: host chunks given per game chunk as it is used (its slot-table
    // entries then); the fixed fold with ONYX_RING_FOLD=1.
    if r < n && std::env::var("ONYX_RING_FOLD").as_deref() != Ok("1") {
        // As many host chunks as the game has, the heap's room permitting (`GameTokens::room`).
        let _ = v.chunks.set(ring::Chunks::new(n / chunk, (n / chunk).min(host_slots() as usize / chunk)));
        host::log!("gfx: view ring host chunks given per game chunk at its first use, taken back once no list in flight bound them");
    } else {
        for s in a..b {
            unsafe { *(v.slot_ptr as *mut u32).add(s) = v.in_ring(s).unwrap() };
        }
    }
    host::log!("gfx: view ring = game slots [{a}, {b}) -> host slots [{}, {}) ({} game chunks on {} host chunks)", host_slots() as usize - r, host_slots(), n / chunk, r / chunk);
    mem::census::range("gfx: the game's view table ring", lo, bytes);
}

impl Views {
    fn slot_of(&self, game: usize) -> Option<usize> {
        (game >= self.base && game < self.base + self.slots * RECORD).then(|| (game - self.base) / RECORD)
    }
    fn in_ring(&self, s: usize) -> Option<u32> {
        let r = *self.host_ring.get()?;
        let &(a, _) = self.ring.get().filter(|(a, b)| (*a..*b).contains(&s))?;
        let i = s - a;
        match self.chunks.get() {
            None => Some((host_slots() as usize - r + i % r) as u32),
            Some(c) => Some((chunk_start(self.host_chunk(c, i / chunk())) + i % chunk()) as u32),
        }
    }
    /// (lane I2) The host chunk of game ring chunk `g`, given at its first use: the slot table's
    /// entries for its slots are written then (before anyone else sees the chunk).
    fn host_chunk(&self, c: &ring::Chunks, g: usize) -> usize {
        let a = self.ring.get().unwrap().0;
        c.host_of(g, &GameTokens, &|g, h| {
            let first = chunk_start(h);
            for i in 0..chunk() {
                unsafe { *(self.slot_ptr as *mut u32).add(a + g * chunk() + i) = (first + i) as u32 };
            }
        })
    }
    /// The first host slot of the ring (the persistent slots and gfx's own end below it). With
    /// host chunks given per game chunk, the ring is as many chunks as it has now (ring.rs).
    fn ring_base(&self) -> u32 {
        match self.chunks.get() {
            Some(c) => (host_slots() as usize - c.count() * chunk()) as u32,
            None => host_slots() - self.host_ring.get().copied().unwrap_or(0) as u32,
        }
    }
    /// A write into ring slot `s`: its game chunk takes its host chunk; one taken from another
    /// game chunk within two presents may still be read by a list in flight (counted, logged).
    fn chunk_written(&self, s: usize) {
        let (Some(&(a, b)), Some(&r), Some(owners)) = (self.ring.get(), self.host_ring.get(), self.chunk_owner.get()) else { return };
        if r == b - a || !(a..b).contains(&s) {
            return;
        }
        if let Some(c) = self.chunks.get() {
            return c.written((s - a) / chunk());
        }
        let g = ((s - a) / chunk()) as u64;
        let o = &owners[(s - a) % r / chunk()];
        let w = o.load(Relaxed);
        if w >> 40 == g + 1 {
            return;
        }
        let now = host::meter::presents();
        o.store((g + 1) << 40 | now & ((1 << 40) - 1), Relaxed);
        if w != 0 && now.saturating_sub(w & ((1 << 40) - 1)) < 2 && RING_REUSED_SOON.hit() <= 8 {
            host::log!("gfx: host ring chunk {} taken by game chunk {g} from game chunk {} within two presents (present {now}): a list in flight may read the new views", (s - a) % r / chunk(), (w >> 40) - 1);
        }
    }
    /// A host slot below the ring: a given-back one old enough, else the next never used; None
    /// when both run out.
    fn take_slot(&self) -> Option<u32> {
        let now = presents_now();
        // The thread's own given-back slots first: no lock.
        if let Some(h) = (!off('p')).then(|| MY_SPARE.with(|m| {
            let mut m = m.0.borrow_mut();
            m.front().is_some_and(|&(_, at)| at + SPARE_AFTER <= now).then(|| m.pop_front().unwrap().0)
        })).flatten() {
            crate::soon(&SPARES_TAKEN);
            return Some(h);
        }
        {
            let mut s = self.spare.lock().unwrap_or_else(|e| e.into_inner());
            if s.front().is_some_and(|&(_, at)| at + SPARE_AFTER <= now) {
                crate::soon(&SPARES_TAKEN);
                return s.pop_front().map(|x| x.0);
            }
        }
        let n = self.next.fetch_add(1, SeqCst);
        (n < self.ring_base()).then_some(n)
    }
    /// Host slot `h` (below the ring) is free from now on.
    /// Into the thread's own list (`MY_SPARE`), which hands its oldest half to the shared one
    /// once it holds `MY_SPARE_MOST`: a ring slot whose view changes between one with a twin and
    /// one without gives its twin's slot back and takes one again, 87,000 times a second over
    /// the game's threads under one lock (run u-s1).
    fn give_back(&self, h: u32) {
        let now = presents_now();
        if off('p') {
            return self.spare.lock().unwrap_or_else(|e| e.into_inner()).push_back((h, now));
        }
        let over = MY_SPARE.with(|m| {
            let mut m = m.0.borrow_mut();
            m.push_back((h, now));
            (m.len() > MY_SPARE_MOST).then(|| m.drain(..MY_SPARE_MOST / 2).collect::<Vec<_>>())
        });
        if let Some(over) = over {
            self.spare.lock().unwrap_or_else(|e| e.into_inner()).extend(over);
        }
    }
    /// The host slot of a game slot, given at its first use.
    fn host_slot(&self, s: usize) -> u32 {
        if let Some(h) = self.in_ring(s) {
            return h;
        }
        let m = self.map[s].load(Acquire);
        if m != 0 {
            return m - 1;
        }
        let cap = self.ring_base();
        let Some(n) = self.take_slot() else {
            // ponytail: one spill slot past the cap (views there overwrite each other); a second
            // host heap if the count is ever reached. Twins are given back (`give_back`), so only
            // live game slots and live twins count against the cap.
            return host::stop!("gfx: more live game views than the driver's 1,000,000 host slots hold (the last slot shared)", cap.saturating_sub(1));
        };
        match self.map[s].compare_exchange(0, n + 1, AcqRel, Acquire) {
            Ok(_) => {
                PERSISTENT.hit();
                // X-506..508 watch: slots the game hands out itself from a ring gfx does not
                // know would show here as a steady rise per frame.
                host::meter::count("gfx: game view slots outside the known ring given a host slot", 1, false);
                unsafe { *(self.slot_ptr as *mut u32).add(s) = n };
                n
            }
            Err(other) => other - 1,
        }
    }
    /// A host slot of its own holding a null view, for what the engine's slot table maps no game
    /// slot to (engine.rs).
    /// `raw`: a null raw buffer view (what a raw twin reads), else a null 2D texture.
    pub(crate) fn null_slot(&self, dev: &ID3D12Device, raw: bool) -> u32 {
        let n = self.next.fetch_add(1, SeqCst);
        let d = if raw {
            D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32_TYPELESS,
                ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D12_BUFFER_SRV { Flags: D3D12_BUFFER_SRV_FLAG_RAW, ..Default::default() } },
            }
        } else {
            D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
            }
        };
        for base in if MIRROR() { vec![self.host_cpu, self.mirror_cpu] } else { vec![self.host_cpu] } {
            unsafe { dev.CreateShaderResourceView(None, Some(&d), D3D12_CPU_DESCRIPTOR_HANDLE { ptr: base + n as usize * self.incr }) };
        }
        n
    }
    /// The game slot index of a game address in the table.
    pub(crate) fn game_slot(&self, game: usize) -> Option<usize> {
        self.slot_of(game)
    }
    /// The game table's base address (a view table's user-data value is its offset from here).
    pub(crate) fn base(&self) -> usize {
        self.base
    }
    /// The mirror (CPU-only) handle for a game CPU address in the table: where views are written.
    pub(crate) fn host_cpu(&self, game: usize) -> Option<D3D12_CPU_DESCRIPTOR_HANDLE> {
        self.slot_of(game).map(|s| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.mirror_cpu + self.host_slot(s) as usize * self.incr })
    }
    /// The host slot behind a game address in the table.
    pub(crate) fn slot_at(&self, game: usize) -> Option<u32> {
        self.slot_of(game).map(|s| self.host_slot(s))
    }
    fn mark(&self, h: u32) {
        let w = &self.written[h as usize / 64];
        if w.load(Relaxed) & 1 << (h % 64) == 0 {
            w.fetch_or(1 << (h % 64), Relaxed);
        }
    }
    fn was_written(&self, h: u32) -> bool {
        self.written[h as usize / 64].load(Relaxed) & (1 << (h % 64)) != 0
    }
    /// After a write into the mirror at a game address: show it to the card.
    pub(crate) fn publish(&self, dev: &ID3D12Device, game: usize) {
        if let Some(s) = self.slot_of(game) {
            // A copy from another table slot (`carry_twin`) takes that slot's twin.
            let from = match take_fresh(game) {
                Some(Fresh::From(h)) => Some((h, self.twin_key(h))),
                Some(f) => {
                    FRESH.with(|c| *c.borrow_mut() = Some((game, f)));
                    None
                }
                None => None,
            };
            self.publish_slot(dev, game, s, self.host_slot(s), from);
        }
    }
    /// `publish` of game slot `s` at game address `game`, host slot `hs`; `from`: the host slot of
    /// the table slot it was just copied from, whose raw twin is then this one's too.
    fn publish_slot(&self, dev: &ID3D12Device, game: usize, s: usize, hs: u32, from: Option<(u32, [u64; 3])>) {
        let _part = crate::part(212, "part publish (twin, the copy into the shader-visible heap)");
        {
            self.chunk_written(s);
            self.mark(hs);
            self.by[hs as usize].store(s as u32 + 1, Relaxed);
            self.when[hs as usize].store(host::meter::presents() as u32 + 1, Relaxed);
            let tw = crate::part(224, "part publish: the twin");
            let twin = match from {
                // A copy between table slots: the source's twin, by host slot (`twin_keys`).
                Some((_, [0, 0, 0])) if !off('f') => self.no_twin(dev, hs),
                Some((f, key)) if off('f') => match self.twin_copied(dev, hs, s, f, key) {
                    Some(t) => Some(t),
                    None => self.twin(dev, game, hs, s),
                },
                Some((f, key)) => match self.twin_copied(dev, hs, s, f, key) {
                    Some(t) => Some(t),
                    None => {
                        if TWINS_NOT_COPIED.hit() <= 4 {
                            host::log!("gfx: the raw twin of host slot {f} not copied with its view to host slot {hs} (game slot {s}): none there");
                        }
                        self.no_twin(dev, hs)
                    }
                },
                None => self.twin(dev, game, hs, s),
            };
            drop(tw);
            let sm = crate::part(225, "part publish: engine slot_mapped");
            crate::engine::slot_mapped(s, hs, twin);
            drop(sm);
            let _part = crate::part(213, "part publish's copy into the shader-visible heap (the device's)");
            self.mirrored(dev, hs);
            truth::published(game, hs, twin);
        }
    }
    /// The raw twin of a view just copied into game slot `s` (host slot `hs`) from the table slot
    /// at host slot `from`, whose twin source the copy carried (`key`, `TwinSrc::key`): the
    /// source's twin, copied, when it was made of that same source (`twin_keys`); its twin
    /// source keeps its resource, so the twin's view lives. None: made as at a write (`twin`).
    fn twin_copied(&self, dev: &ID3D12Device, hs: u32, s: usize, from: u32, key: [u64; 3]) -> Option<u32> {
        if !crate::engine::raw_twins() || key == [0; 3] {
            return None;
        }
        let src_twin = self.twins[from as usize].load(Acquire).checked_sub(1)?;
        if self.twin_keys[from as usize].each_ref().map(|k| k.load(Acquire)) != key {
            return None;
        }
        let th = match self.twins[hs as usize].load(Acquire) {
            0 => {
                let n = self.take_slot()?;
                crate::soon(&TWIN_SLOTS);
                self.twins[hs as usize].store(n + 1, Release);
                n
            }
            n => n - 1,
        };
        let (at, from_at) = (D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.mirror_cpu + th as usize * self.incr }, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.mirror_cpu + src_twin as usize * self.incr });
        unsafe { dev.CopyDescriptorsSimple(1, at, from_at, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) };
        self.mirrored(dev, th);
        self.mark(th);
        self.by[th as usize].store(s as u32 + 1, Relaxed);
        if let Some(r) = REMAINDERS.get() {
            r.set_rem(th, r.rem(src_twin));
            r.set_facts(th, r.facts(src_twin));
        }
        self.set_twin_key(hs, key);
        crate::soon(&TWINS_COPIED);
        Some(th)
    }
    /// Host slot `h`'s view, just written into the mirror, copied into the shader-visible heap
    /// (nothing where the host heap is its own mirror: `MIRROR`).
    fn mirrored(&self, dev: &ID3D12Device, h: u32) {
        if MIRROR() {
            let at = h as usize * self.incr;
            unsafe { dev.CopyDescriptorsSimple(1, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.host_cpu + at }, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.mirror_cpu + at }, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) };
        }
    }
    fn set_twin_key(&self, hs: u32, key: [u64; 3]) {
        for (k, v) in self.twin_keys[hs as usize].iter().zip(key) {
            if k.load(Relaxed) != v {
                k.store(v, Release);
            }
        }
    }
    /// The raw twin of the view just written at game handle `game` (host slot `hs`, game slot `s`):
    /// for a buffer view that is not raw, a raw view of the same bytes in the twin host slot of
    /// `hs`, with its remainder and facts there (the program reads both by the host slot it reads).
    fn twin(&self, dev: &ID3D12Device, game: usize, hs: u32, s: usize) -> Option<u32> {
        if !crate::engine::raw_twins() {
            return None;
        }
        let Some(t) = twin_src_of(game) else { return self.no_twin(dev, hs) };
        let th = match self.twins[hs as usize].load(Acquire) {
            0 => {
                let Some(n) = self.take_slot() else {
                    return host::stop!("gfx: no host slot left for a raw twin (the slot's own view read raw)", None);
                };
                crate::soon(&TWIN_SLOTS);
                self.twins[hs as usize].store(n + 1, Release);
                n
            }
            n => n - 1,
        };
        let at = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.mirror_cpu + th as usize * self.incr };
        if t.uav {
            crate::viewcache::uav(dev, windows::core::Interface::as_raw(&t.res), std::ptr::null_mut(), Some(&crate::raw_uav(t.first, t.n)), at);
        } else {
            crate::viewcache::srv(dev, windows::core::Interface::as_raw(&t.res), Some(&crate::raw_srv(t.first, t.n)), at);
        }
        self.mirrored(dev, th);
        self.mark(th);
        self.by[th as usize].store(s as u32 + 1, Relaxed);
        if let Some(r) = REMAINDERS.get() {
            r.set_rem(th, t.rem);
            r.set_facts(th, t.facts());
        }
        self.set_twin_key(hs, t.key());
        crate::soon(&TWINS_MADE);
        Some(th)
    }
    /// Host slot `hs`'s view needs no twin of its own (raw, structured: raw in its own slot, a
    /// texture, null): a twin the slot had is given back (lane I2). The twin then: none (a raw
    /// read reads the slot's own view), or for a texture the null raw view.
    fn no_twin(&self, dev: &ID3D12Device, hs: u32) -> Option<u32> {
        if !crate::engine::raw_twins() {
            return None;
        }
        self.set_twin_key(hs, [0; 3]);
        // Read first: most slots have none, and a locked exchange at each copy waited for memory
        // (a fortieth of the recording threads' time, run u-s1).
        let t = &self.twins[hs as usize];
        if let Some(th) = (t.load(Acquire) != 0).then(|| t.swap(0, AcqRel)).and_then(|x| x.checked_sub(1)) {
            crate::soon(&TWINS_GIVEN_BACK);
            self.give_back(th);
        }
        // A texture has no raw form: its twin is the null raw view (xlate's contract,
        // `raw_views`: "a null raw view of everything else"), never the texture's own
        // descriptor, which a raw read would take for a buffer's (on an AMD card a texture's
        // descriptor read as a buffer's is a wild address: the card faults or stops).
        if twin_is_null(self.host_facts(hs)) {
            crate::soon(&TEXTURE_TWINS_NULL);
            return Some(self.null_raw(dev));
        }
        None
    }
    /// What the raw twin of host slot `h` was made of (`TwinSrc::key`; zeros: it has none).
    fn twin_key(&self, h: u32) -> [u64; 3] {
        self.twin_keys[h as usize].each_ref().map(|k| k.load(Acquire))
    }
    /// The facts of the view in host slot `h` (zeros before any, or with no facts table).
    fn host_facts(&self, h: u32) -> [u32; FACT_WORDS] {
        match REMAINDERS.get() {
            Some(r) if h < host_slots() => r.facts(h),
            _ => [0; FACT_WORDS],
        }
    }
    /// The host slot of the null raw view every raw twin of a view with no raw form maps to
    /// (made at the first ask, one for the run; the engine slot table's twin run starts there).
    pub(crate) fn null_raw(&self, dev: &ID3D12Device) -> u32 {
        *self.null_raw.get_or_init(|| self.null_slot(dev, true))
    }
    /// The facts of the raw twin behind game handle `game` (None: it has none; a raw read there
    /// reads the slot's own view).
    fn twin_facts(&self, game: usize) -> Option<[u32; FACT_WORDS]> {
        let s = self.slot_of(game)?;
        let h = self.in_ring(s).or_else(|| self.map[s].load(Acquire).checked_sub(1))?;
        let th = self.twins[h as usize].load(Acquire).checked_sub(1)?;
        // A twin is the slot's only while the slot's view has one.
        if self.twin_key(h) == [0; 3] {
            return None;
        }
        REMAINDERS.get().map(|r| r.facts(th))
    }
    /// The host GPU handle for a table bound at a game GPU handle (the game's GPU handles equal
    /// its CPU addresses here: slot 10 answers the same start as slot 9). Tables are ring slots
    /// (X-240); a table anywhere else would not be contiguous on the host.
    /// The host slot a table bound at a game address starts at (a ring slot), for the remainders.
    pub(crate) fn table_start(&self, game: u64) -> Option<u32> {
        self.in_ring(self.slot_of(game as usize)?)
    }
    pub(crate) fn host_table(&self, game: u64) -> Option<D3D12_GPU_DESCRIPTOR_HANDLE> {
        let s = self.slot_of(game as usize)?;
        match self.in_ring(s) {
            Some(h) => Some(D3D12_GPU_DESCRIPTOR_HANDLE { ptr: self.host_gpu + h as u64 * self.incr as u64 }),
            None => {
                host::log!("gfx: a descriptor table bound at game slot {s}, outside the view ring");
                host::stop!("gfx: a descriptor table outside the view ring (no contiguous host range; not bound)", None)
            }
        }
    }
}

/// What the raw twin of a buffer view that is not raw is a view of: `n` 4-byte words of `res`
/// from word `first`, its start `rem` bytes below the title's (a raw view starts on 16 bytes).
pub(crate) struct TwinSrc {
    pub(crate) res: ID3D12Resource,
    pub(crate) first: u64,
    pub(crate) n: u32,
    pub(crate) rem: u32,
    pub(crate) uav: bool,
}
unsafe impl Send for TwinSrc {}

impl TwinSrc {
    fn facts(&self) -> [u32; FACT_WORDS] {
        // A raw buffer: 4-byte elements, R32_TYPELESS, the identity mapping, the raw flag.
        [1 | (self.uav as u32) << 8, 4, self.n, self.n * 4, 39, 0x1688, 1, 0]
    }
    fn copy(&self) -> Self {
        TwinSrc { res: self.res.clone(), ..*self }
    }
    /// What its raw view is made of, in three words (never all zeros).
    fn key(&self) -> [u64; 3] {
        [windows::core::Interface::as_raw(&self.res) as u64, self.first, self.n as u64 | (self.rem as u64) << 32 | (self.uav as u64) << 63]
    }
}

// By game handle (a slot of the view table, or a handle in one of the game's CPU-only heaps,
// which the game copies into the table): what the raw twin of the view written there covers. A
// handle whose view is anything else (a raw or constant-buffer view, a texture, a null view) has
// none: its twin is its own view. Kept by slot, never by a map: a table slot's twin goes with its
// view by host slot (`twin_keys`, the twin's own host slot) and its source is kept only from the
// view maker's call to the `publish` that makes the twin (`FRESH`); a handle of one of the game's
// CPU-only heaps keeps its source beside it (`Side`). (A map by handle in shards, read and written
// at every copy, was where the game's threads queued: a sixth of their recording time, run u-base1.)
thread_local! {
    static FRESH: std::cell::RefCell<Option<(usize, Fresh)>> = const { std::cell::RefCell::new(None) };
}

/// What gfx keeps beside the view at a handle of one of the game's CPU-only view heaps
/// (`crate::side`): its constant remainder, facts, title address and raw twin's source, which a
/// copy into the view table carries. One per slot, beside the heap: no lock but the twin's own
/// (the game's threads make views in those heaps and copy them on, all at once).
#[derive(Default)]
pub(crate) struct Side {
    rem: AtomicU32,
    facts: [AtomicU32; FACT_WORDS],
    addr: std::sync::atomic::AtomicU64,
    twin: std::sync::Mutex<Option<Arc<TwinSrc>>>,
}

/// A table slot's raw twin as given to its next `publish` (`FRESH`): of this source (None: the
/// view needs none), or the twin of the table slot at this host slot, the view copied from there.
enum Fresh {
    Src(Option<Arc<TwinSrc>>),
    From(u32),
}

/// What `FRESH` holds for game handle `game`, taken (None: nothing for it).
fn take_fresh(game: usize) -> Option<Fresh> {
    FRESH.with(|f| {
        let mut f = f.borrow_mut();
        match f.take() {
            Some((g, t)) if g == game => Some(t),
            other => {
                *f = other;
                None
            }
        }
    })
}

/// Whether game handle `game` is a slot of the view table.
fn in_table(game: usize) -> bool {
    get().is_some_and(|v| v.slot_of(game).is_some())
}

/// `off('f')`: the twin sources by game handle in a map, as before round 2.
static TWIN_MAP: Shards<Arc<TwinSrc>> = Shards::new();

/// The raw twin's source of the view at game handle `game` is `t`.
fn put_twin_src(game: usize, t: Option<Arc<TwinSrc>>) {
    if off('f') {
        return TWIN_MAP.put(game, t);
    }
    if in_table(game) {
        FRESH.with(|f| *f.borrow_mut() = Some((game, Fresh::Src(t))));
    } else if let Some(e) = crate::side(game) {
        *e.twin.lock().unwrap_or_else(|e| e.into_inner()) = t;
    }
}

/// The raw twin's source of the view at game handle `game`: a table slot's as its view maker or
/// copy gave it (taken: none is kept at a table slot after its `publish`), a CPU-only heap slot's
/// as kept beside it.
fn twin_src_of(game: usize) -> Option<Arc<TwinSrc>> {
    if off('f') {
        return TWIN_MAP.get(game, Arc::clone);
    }
    if in_table(game) {
        return match take_fresh(game) {
            Some(Fresh::Src(t)) => t,
            _ => None,
        };
    }
    crate::side(game).and_then(|e| e.twin.lock().unwrap_or_else(|e| e.into_inner()).clone())
}
static TWINS_NOT_COPIED: host::Counter = host::Counter::new("gfx: raw twins not copied with their view between table slots (none there: the source's twin slot was gone)");
static TWINS_OUT_OF_TABLE: host::Counter = host::Counter::new("gfx: views with a raw twin copied out of the view table into a CPU-only heap (the twin's source is not kept for table slots: none carried)");


/// A map by game handle in shards, each under a lock of its own: every descriptor copy of the
/// game's threads reads and writes these maps, and one lock for all of them was where those
/// threads queued (a single lock held, in `twin`, across the making of the twin's view).
pub(crate) struct Shards<V>([std::sync::Mutex<Option<host::fast::FastMap<usize, V>>>; SHARDS]);
const SHARDS: usize = 64;

impl<V> Shards<V> {
    pub(crate) const fn new() -> Self {
        Shards([const { std::sync::Mutex::new(None) }; SHARDS])
    }
    fn shard(&self, key: usize) -> std::sync::MutexGuard<'_, Option<host::fast::FastMap<usize, V>>> {
        // Handles are 32- or 64-byte records: the bits above them spread neighbours over shards.
        self.0[(key >> 5) % SHARDS].lock().unwrap_or_else(|e| e.into_inner())
    }
    /// `f` of the value at `key`, if there is one.
    pub(crate) fn get<R>(&self, key: usize, f: impl FnOnce(&V) -> R) -> Option<R> {
        self.shard(key).as_ref().and_then(|m| m.get(&key)).map(f)
    }
    /// The value at `key` (its default if none) changed by `f`.
    pub(crate) fn update(&self, key: usize, f: impl FnOnce(&mut V))
    where
        V: Default,
    {
        f(self.shard(key).get_or_insert_with(Default::default).entry(key).or_default())
    }
    /// The value at `key` set (None: removed).
    pub(crate) fn put(&self, key: usize, v: Option<V>) {
        let mut g = self.shard(key);
        match v {
            Some(v) => {
                g.get_or_insert_with(Default::default).insert(key, v);
            }
            None => {
                if let Some(m) = g.as_mut() {
                    m.remove(&key);
                }
            }
        }
    }
}
static TEXTURE_TWINS_NULL: host::Counter = host::Counter::new("gfx: raw twins of texture views given the null raw view (a texture has no raw form)");

/// Whether a view of these facts has no raw form, so that its raw twin is the null raw view: a
/// texture (shader-resource or unordered-access, facts kind 2). A buffer of any form keeps its
/// own descriptor or a raw twin of its bytes; a null view (kind 0) reads zeros either way.
pub(crate) fn twin_is_null(f: [u32; FACT_WORDS]) -> bool {
    f[0] & 0xff == 2
}

static TWINS_MADE: host::Counter = host::Counter::new("gfx: raw twins made for buffer views that are not raw (programs read them as raw bytes)");
static TWINS_COPIED: host::Counter = host::Counter::new("gfx: raw twins copied with their view from the table slot it was copied from");
static TWIN_SLOTS: host::Counter = host::Counter::new("gfx: host slots given to raw twins");

/// The view at game handle `game` has a raw twin over `t` (None: its twin is its own view). Set
/// by every view maker before its view is shown (`publish` makes the twin).
pub(crate) fn set_twin(game: usize, t: Option<TwinSrc>) {
    // Every view maker starts here with None: a view kept at the slot (pending.rs) is replaced.
    if t.is_none() {
        crate::pending::forget(game);
    }
    if !crate::engine::raw_twins() {
        return;
    }
    put_twin_src(game, t.map(Arc::new));
}

/// A descriptor copy from game handle `src` to `dst` carries the twin's source with it.
pub(crate) fn carry_twin(dst: usize, src: usize) {
    // Every descriptor copy passes here: a kept view goes with it (pending.rs).
    let p = crate::part(226, "part carry: pending (kept and noted views)");
    crate::pending::carry(dst, src);
    drop(p);
    if !crate::engine::raw_twins() {
        return;
    }
    let _p = crate::part(227, "part carry: the twin's source");
    if off('f') {
        return TWIN_MAP.put(dst, TWIN_MAP.get(src, Arc::clone));
    }
    let t = match get().and_then(|v| v.slot_of(src).map(|s| (v, s))) {
        // Between table slots (the device's copy): the source's twin, by host slot, at `publish`.
        Some((v, s)) if in_table(dst) => {
            let h = v.host_slot(s);
            FRESH.with(|f| *f.borrow_mut() = Some((dst, Fresh::From(h))));
            return;
        }
        // Out of the table: its twin's source is not kept (a table slot's twin goes by host slot).
        Some((v, s)) => {
            let h = v.in_ring(s).or_else(|| v.map[s].load(Acquire).checked_sub(1));
            if h.is_some_and(|h| v.twin_key(h) != [0; 3]) && TWINS_OUT_OF_TABLE.hit() <= 4 {
                host::log!("gfx: a view with a raw twin copied from table slot {s} to {dst:#x}: its twin's source is not carried");
            }
            None
        }
        None => crate::side(src).and_then(|e| e.twin.lock().unwrap_or_else(|e| e.into_inner()).clone()),
    };
    put_twin_src(dst, t);
}

/// A copy between table slots (`src` at host slot `hsrc`): a kept view goes with it, and what
/// the source's twin is made of (`TwinSrc::key`; zeros: none), which `publish` copies by host slot.
fn carry_twin_key(v: &Views, dst: usize, src: usize, hsrc: u32) -> [u64; 3] {
    let p = crate::part(226, "part carry: pending (kept and noted views)");
    crate::pending::carry(dst, src);
    drop(p);
    if !crate::engine::raw_twins() {
        return [0; 3];
    }
    if off('f') {
        let t = TWIN_MAP.get(src, Arc::clone);
        let key = t.as_ref().map_or([0; 3], |t| t.key());
        TWIN_MAP.put(dst, t);
        return key;
    }
    v.twin_key(hsrc)
}

/// Whether the view at game handle `game` has a raw twin's source (diag: the contract's form line).
pub(crate) fn twin_src(game: usize) -> bool {
    match get().and_then(|v| v.slot_of(game).map(|s| (v, s))) {
        Some((v, s)) => v.in_ring(s).or_else(|| v.map[s].load(Acquire).checked_sub(1)).is_some_and(|h| v.twin_key(h) != [0; 3]),
        None => crate::side(game).is_some_and(|e| e.twin.lock().unwrap_or_else(|e| e.into_inner()).is_some()),
    }
}

/// (lane I2) A table bound at game handle `game` on game list `_list`: in a folded ring, its game
/// chunk gets its host chunk now if it has none (a bind before any write: counted when the chunk's
/// views were given back since they were written).
pub(crate) fn bound(_list: *mut std::ffi::c_void, game: u64) {
    let Some(v) = get() else { return };
    let (Some(c), Some(&(a, b))) = (v.chunks.get(), v.ring.get()) else { return };
    let Some(s) = v.slot_of(game as usize).filter(|s| (a..b).contains(s)) else { return };
    let g = (s - a) / chunk();
    v.host_chunk(c, g);
    if c.lost(g) && ring::LOST_BOUND.hit() <= 8 {
        host::log!("gfx: a table bound at game slot {s} (game ring chunk {g}) whose host chunk was given back since its views were written");
    }
}

// --- (lane I2) The game's chunk retirements (exe: X-249, X-251, X-256, X-715) -----------------
// A retired record (0x58 bytes, X-715): +0x10 the chunk's address in the game's view table,
// +0x18 its token (queue byte << 56 | 56-bit fence value; -1: no submission used it), +0x24 its
// count of takes, +0x38 the next record of the retired list.

/// The game addresses gfx reads at run time, from `gfx.sites.txt` beside the patch lists (outside
/// the tree): one per line, `<name> <address> # <ledger id>`.
pub(crate) fn site(name: &str) -> Option<usize> {
    let text = std::fs::read_to_string(host::paths::sites_dir().join("gfx.sites.txt")).ok()?;
    let line = text.lines().find(|l| l.split_whitespace().next() == Some(name))?;
    usize::from_str_radix(line.split_whitespace().nth(1)?.trim_start_matches("0x"), 16).ok()
}

/// Per game fence object: the largest value the game asked a queue to signal on it (slot 16).
static SIGNALLED: std::sync::Mutex<Option<std::collections::HashMap<usize, u64>>> = std::sync::Mutex::new(None);

/// (lane I2) The game asked a queue to signal `fence` with `value` (queue slot 16).
pub(crate) fn signalled(fence: *mut std::ffi::c_void, value: u64) {
    let mut g = SIGNALLED.lock().unwrap_or_else(|e| e.into_inner());
    let v = g.get_or_insert_with(Default::default).entry(fence as usize).or_insert(0);
    *v = (*v).max(value);
}

/// A word of the game's chunk records or fence table. Those live as long as the device (the
/// records are one fixed pool, X-715; the table and its wrappers are made at device setup), so
/// each 4 KiB page is asked of Windows once: a VirtualQuery per read, on the game's retiring thread
/// at every retirement and sweep, contended with every map and unmap for the address-space lock,
/// held the game's frames (run 16: that thread in VirtualQuery in all six stall reports, the
/// other game threads waiting on it).
static PAGES: std::sync::Mutex<Option<std::collections::HashSet<usize>>> = std::sync::Mutex::new(None);

fn read<T: Copy>(at: usize) -> Option<T> {
    let n = std::mem::size_of::<T>();
    let pages = (at >> 12)..=((at + n - 1) >> 12);
    let ok = {
        let mut g = PAGES.lock().unwrap_or_else(|e| e.into_inner());
        let known = g.get_or_insert_with(Default::default);
        pages.clone().all(|p| known.contains(&p)) || {
            let ok = crate::readable(at, n);
            PAGE_CHECKS.hit();
            if ok {
                known.extend(pages);
            }
            ok
        }
    };
    ok.then(|| unsafe { std::ptr::read_unaligned(at as *const T) })
}
static RETIRE_CALLS: host::Counter = host::Counter::new("gfx: retirement hook calls (gfx_chunk_retired, on the game's render thread)");
// ponytail: known pages are never dropped (the records and table live until the device goes);
// drop them at device release if one ever does before exit.
static PAGE_CHECKS: host::Counter = host::Counter::new("gfx: pages of the game's chunk records and fence table checked readable (once a page)");

/// The game's fence object for queue byte `byte` (X-256: the fence table's entry + 0x10), if it is
/// one the game signals through a queue (gfx's own fence then).
fn fence_of(byte: u64) -> Option<usize> {
    static TABLE: OnceLock<Option<usize>> = OnceLock::new();
    let Some(table) = *TABLE.get_or_init(|| {
        let t = site("fence_table");
        if t.is_none() {
            host::log!("gfx: no fence_table in sites gfx.sites.txt: retired ring chunks' tokens cannot be read (only -1 ones come back)");
        }
        t
    }) else {
        return None;
    };
    let f = read::<usize>(read::<usize>(table + 8 * (byte as usize & 0xff))? + 0x10)?;
    let known = SIGNALLED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|m| m.contains_key(&f));
    if !known && FENCE_UNKNOWN.hit() <= 4 {
        host::log!("gfx: queue byte {byte}'s fence {f:#x} is no fence the game signals through a queue (its tokens are not read)");
    }
    known.then_some(f)
}
static FENCE_UNKNOWN: host::Counter = host::Counter::new("gfx: retirement tokens whose queue's fence is not one the game signals (not read)");

/// The game's records and fences, as `ring::Chunks` asks of them.
struct GameTokens;
impl ring::Tokens for GameTokens {
    fn done(&self, t: u64) -> bool {
        // The real fence's value only: the game's slot 8 entry would also deliver every queue's
        // finished values and copies out (`deliver_all`), at each pending record of each sweep.
        fence_of(t >> 56).is_some_and(|f| ring::reached(unsafe { crate::typed::<windows::Win32::Graphics::Direct3D12::ID3D12Fence>(f as *mut std::ffi::c_void).GetCompletedValue() }, t))
    }
    fn coming(&self, t: u64) -> bool {
        let Some(f) = fence_of(t >> 56) else { return false };
        SIGNALLED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&f).copied()).is_some_and(|v| ring::reached(v, t))
    }
    fn takes(&self, rec: usize) -> Option<u32> {
        read::<u32>(rec + 0x24)
    }
    fn room(&self, chunks: usize) -> bool {
        let Some(v) = get() else { return false };
        let bottom = v.next.load(SeqCst) as usize;
        let fits = bottom <= (host_slots() as usize).saturating_sub(chunks * chunk());
        if !fits && NO_ROOM.hit() <= 4 {
            host::log!("gfx: the host ring cannot grow to {chunks} chunks: the persistent slots, twins and gfx's own reach host slot {bottom} of {}", host_slots());
        }
        fits
    }
}
static NO_ROOM: host::Counter = host::Counter::new("gfx: host ring growths refused (the bottom's slots reach the new boundary)");

/// The first host slot of host ring chunk `h` (chunks from the top of the heap down).
fn chunk_start(h: usize) -> usize {
    host_slots() as usize - (h + 1) * chunk()
}

/// (lane I2) Site `gfx_chunk_retired`: called after each of the game's three retirement calls
/// (X-251) with their arguments (queue byte, held list, retired list, token). Each record of the
/// retired list (by +0x38) is read for its chunk, token and takes: its own token, not the
/// argument (records no submission used get -1). A pop on another thread may unlink a record
/// meanwhile and end the walk early: such a chunk keeps its host chunk until the game takes it
/// again (later, never too early).
pub(crate) unsafe extern "win64" fn chunk_retired(_returned: usize, _queue: usize, _held: usize, retired: usize, _token: usize) {
    // On the game's render thread (X-715's retirements; run 16: FUN_1443c38a0's packets): its time
    // is ours, counted with gfx's entries (ONYX_CALL_COSTS=1 names it).
    let _ours = crate::ours_at(118, "chunk_retired");
    RETIRE_CALLS.hit();
    let Some(v) = get() else { return };
    let (Some(c), Some(&(a, b))) = (v.chunks.get(), v.ring.get()) else { return };
    let k = chunk();
    let out = walk(retired, 4 * c.game_chunks(), &|at| v.slot_of(at).and_then(|s| chunk_at(s, a, b, k)));
    c.retired(&out, &GameTokens);
}

/// The game ring chunk whose first slot is `s` (ring slots [a, b) in chunks of `chunk` slots):
/// None for a slot inside a chunk or outside the ring.
fn chunk_at(s: usize, a: usize, b: usize, chunk: usize) -> Option<usize> {
    ((a..b).contains(&s) && chunk > 0 && (s - a) % chunk == 0).then(|| (s - a) / chunk)
}

/// The retired list from record `rec` (by +0x38, at most `limit`): (game chunk, record, takes,
/// token) of each record whose chunk `chunk_of` names.
fn walk(mut rec: usize, limit: usize, chunk_of: &dyn Fn(usize) -> Option<usize>) -> Vec<(usize, usize, u32, u64)> {
    let mut out = Vec::new();
    let mut seen = 0;
    while rec != 0 && seen < limit {
        seen += 1;
        let (Some(chunk), Some(token), Some(takes)) = (read::<usize>(rec + 0x10), read::<u64>(rec + 0x18), read::<u32>(rec + 0x24)) else { break };
        match chunk_of(chunk) {
            Some(g) => out.push((g, rec, takes, token)),
            None => {
                if NOT_RING.hit() <= 4 {
                    host::log!("gfx: a retired record's chunk {chunk:#x} is no ring chunk's start");
                }
            }
        }
        let Some(next) = read::<usize>(rec + 0x38) else { break };
        rec = next;
    }
    out
}

#[cfg(test)]
mod retire_tests {
    /// Records as the game lays them out (X-715): the walk follows +0x38 and reads +0x10, +0x18 and
    /// +0x24; a chunk that is no ring chunk is left out; a loop ends at the limit.
    #[test]
    fn the_retired_list_is_read_from_the_records() {
        let mut recs = vec![[0u64; 11]; 3];
        let base = recs.as_mut_ptr() as usize;
        let at = |i: usize| base + i * 88;
        for (i, (chunk, token, takes)) in [(0x1000u64, 1u64 << 56 | 7, 3u64), (0x9999, 5, 1), (0x3000, u64::MAX, 2)].into_iter().enumerate() {
            recs[i][2] = chunk;
            recs[i][3] = token;
            recs[i][4] = takes << 32; // +0x20 users (low half), +0x24 takes (high half)
            recs[i][7] = if i < 2 { at(i + 1) as u64 } else { 0 };
        }
        let chunk_of = |c: usize| (c % 0x1000 == 0).then_some(c / 0x1000);
        let got = super::walk(at(0), 16, &chunk_of);
        assert_eq!(got, vec![(1, at(0), 3, 1 << 56 | 7), (3, at(2), 2, u64::MAX)]);
        recs[2][7] = at(0) as u64;
        assert_eq!(super::walk(at(0), 7, &chunk_of).len(), 5, "a loop in the list ends at the limit");
    }

    /// (F32) The ring's chunk is the game's words, checked against the ring: 0x20000 bytes x 216
    /// is 4,096 records each over the 27 MiB ring; words that are not whole records, or whose
    /// count is not the ring, are refused (no ring, a stop: never a size of ours).
    #[test]
    fn the_ring_chunk_is_read_from_the_games_words() {
        let ring = 884_736 * super::RECORD;
        assert_eq!(super::chunk_of(0x20000, 216, ring), Ok(4096));
        assert!(super::chunk_of(0x20000, 108, ring).is_err(), "a count that is not the ring");
        assert!(super::chunk_of(0x20010, 216, ring).is_err());
        assert!(super::chunk_of(0, 216, ring).is_err());
    }

    /// (F32) With the game's 4,096-slot chunks every 128 KiB chunk start is its own game chunk, the
    /// odd ones too (with 8,192 they were "no ring chunk's start": run 40's 1,791, their
    /// retirements unread); a slot inside a chunk or outside the ring is none.
    #[test]
    fn every_128_kib_chunk_start_is_its_own_game_chunk() {
        let (a, b) = (1000, 1000 + 216 * 4096);
        for k in 0..216 {
            assert_eq!(super::chunk_at(a + k * 4096, a, b, 4096), Some(k));
        }
        assert_eq!(super::chunk_at(a + 4096 + 1, a, b, 4096), None, "inside chunk 1");
        assert_eq!(super::chunk_at(b, a, b, 4096), None, "past the ring");
        assert_eq!(super::chunk_at(a + 4096, a, b, 8192), None, "the old size: the odd chunk unread");
        assert_eq!(super::chunk_at(a, a, b, 0), None, "no chunk read yet");
    }

    /// (F32) The retired list walked over 216 chunks: every record's chunk named, in order, at the
    /// hook's limit (4 x the game's chunks).
    #[test]
    fn the_retired_list_walk_names_all_216_chunks() {
        let n = 216;
        let mut recs = vec![[0u64; 11]; n];
        let base = recs.as_mut_ptr() as usize;
        let at = |i: usize| base + i * 88;
        let ring = 0x24f7_0000usize;
        for i in 0..n {
            let k = (i * 7) % n; // retired in another order than the ring's
            recs[i][2] = (ring + k * 0x20000) as u64;
            recs[i][3] = 1 << 56 | (100 + i) as u64;
            recs[i][4] = 1 << 32;
            recs[i][7] = if i + 1 < n { at(i + 1) as u64 } else { 0 };
        }
        let chunk_of = |c: usize| c.checked_sub(ring).filter(|o| o % super::RECORD == 0).and_then(|o| super::chunk_at(o / super::RECORD, 0, n * 4096, 4096));
        let got = super::walk(at(0), 4 * n, &chunk_of);
        assert_eq!(got.len(), n, "every record");
        assert!(got.iter().enumerate().all(|(i, &(g, rec, takes, token))| g == (i * 7) % n && rec == at(i) && takes == 1 && token == 1 << 56 | (100 + i) as u64));
        let mut gs: Vec<usize> = got.iter().map(|x| x.0).collect();
        gs.sort();
        gs.dedup();
        assert_eq!(gs.len(), n, "216 distinct game chunks");
    }

    /// The records' pages are asked of Windows once, not at every read; an unreadable address is
    /// still refused.
    #[test]
    fn a_records_page_is_remembered_readable_after_its_first_check() {
        let rec = Box::new([0x5au8; 64]);
        let at = rec.as_ptr() as usize;
        let known = || super::PAGES.lock().unwrap().as_ref().is_some_and(|s| s.contains(&(at >> 12)));
        assert_eq!(super::read::<u8>(at), Some(0x5a));
        assert!(known(), "the page is known readable after its first check");
        for k in 0..32 {
            assert_eq!(super::read::<u8>(at + k), Some(0x5a), "read from the known page");
        }
        assert_eq!(super::read::<u64>(8), None, "below 64 KiB: never readable");
        assert!(!super::PAGES.lock().unwrap().as_ref().unwrap().contains(&0), "an unreadable page is not kept");
    }
}
static NOT_RING: host::Counter = host::Counter::new("gfx: retired records whose chunk is no ring chunk's start (left alone)");

/// The facts of the raw twin behind game handle `game`, for the contract check (None: none).
pub(crate) fn twin_facts(game: usize) -> Option<[u32; FACT_WORDS]> {
    get()?.twin_facts(game)
}

/// The remainder of the raw twin behind game handle `game` (what a program reading the twin's
/// host slot adds), for the tests.
#[cfg(test)]
pub(crate) fn twin_remainder(game: usize) -> Option<u32> {
    let v = get()?;
    let s = v.slot_of(game)?;
    let h = v.in_ring(s).or_else(|| v.map[s].load(Acquire).checked_sub(1))?;
    let th = v.twins[h as usize].load(Acquire).checked_sub(1)?;
    REMAINDERS.get().map(|r| r.rem(th))
}

/// A view of gfx's own in a persistent host slot (lane D's heap-indexed programs read it): its
/// host slot. No resource for a ray-tracing structure's view (its address is in `d`).
pub(crate) fn own_view(res: Option<&ID3D12Resource>, d: &D3D12_SHADER_RESOURCE_VIEW_DESC) -> Option<u32> {
    let v = get()?;
    let dev = crate::device()?;
    let n = v.next.fetch_add(1, SeqCst);
    let cap = v.ring_base();
    if n >= cap {
        return host::stop!("gfx: more live views than the driver's 1,000,000 host slots hold (none made)", None);
    }
    let at = n as usize * v.incr;
    v.mark(n);
    unsafe {
        dev.CreateShaderResourceView(res, Some(d), D3D12_CPU_DESCRIPTOR_HANDLE { ptr: v.mirror_cpu + at });
    }
    v.mirrored(&dev, n);
    Some(n)
}

impl Views {
    /// A raw unordered-access view of gfx's own in a host slot of its own (title memory by
    /// address, memdir.rs): over `res` from 4-byte element `first`, `n` of them; None: a null one.
    pub(crate) fn own_uav(&self, dev: &ID3D12Device, res: Option<(&ID3D12Resource, u64, u32)>) -> Option<u32> {
        let n = self.next.fetch_add(1, SeqCst);
        let cap = self.ring_base();
        if n >= cap {
            return host::stop!("gfx: more live views than the driver's 1,000,000 host slots hold (none made) ", None);
        }
        let (r, first, count) = res.map_or((None, 0, 0), |(r, f, c)| (Some(r), f, c));
        let d = D3D12_UNORDERED_ACCESS_VIEW_DESC {
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R32_TYPELESS,
            ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Buffer: D3D12_BUFFER_UAV { FirstElement: first, NumElements: count, Flags: D3D12_BUFFER_UAV_FLAG_RAW, ..Default::default() } },
        };
        let at = n as usize * self.incr;
        self.mark(n);
        unsafe {
            dev.CreateUnorderedAccessView(r, None, Some(&d), D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.mirror_cpu + at });
        }
        self.mirrored(dev, n);
        Some(n)
    }
}

impl Views {
    /// Whether the host slot behind game handle `game` holds that slot's own view (None: not in
    /// the table). Gives no slot a host slot.
    fn holds_own(&self, game: usize) -> Option<bool> {
        let s = self.slot_of(game)?;
        let h = self.in_ring(s).or_else(|| self.map[s].load(Acquire).checked_sub(1));
        Some(h.is_some_and(|h| self.was_written(h) && self.by[h as usize].load(Relaxed) == s as u32 + 1))
    }
}

/// The table at game handle `base`: its first `n` entries (at most 32) that hold a view of their
/// own, each with the present it was written at, and the present now. Which entries the game laid
/// out at this address and in which lap: a run of entries written this present is the table the
/// game filled; entries from older presents are an earlier lap's.
pub(crate) fn table_laps(base: usize, n: u32) -> String {
    let Some(v) = get() else { return String::new() };
    let mut s = String::new();
    for i in 0..n.min(32) as usize {
        let game = base + i * RECORD;
        if v.holds_own(game) != Some(true) {
            continue;
        }
        let Some(h) = v.slot_of(game).and_then(|g| v.in_ring(g).or_else(|| v.map[g].load(Acquire).checked_sub(1))) else { continue };
        let w = v.when[h as usize].load(Relaxed);
        s += &format!("{}{i}@{}", if s.is_empty() { "" } else { " " }, w.saturating_sub(1));
    }
    format!("entries with a view of their own (entry@present written): [{s}], present now {}", host::meter::presents())
}

/// Whether game handle `game` holds a view of its own: written by gfx and not since taken by
/// another game slot sharing its host slot (None: not in the view table).
pub(crate) fn holds_own(game: usize) -> Option<bool> {
    get()?.holds_own(game)
}

pub(crate) static NULLS_FILLED: host::Counter = host::Counter::new("gfx: table entries a program reads given a null view (never written, or their host slot another slot's)");

/// A null view at game handle `game` of what the program reads there (a raw buffer, or a texture
/// of view dimension `dim`; `uav` an unordered one): a hole in a table reads zeros, never a stale
/// or never-made descriptor.
pub(crate) fn fill_null(dev: &ID3D12Device, game: usize, uav: bool, dim: u32) {
    use windows::Win32::Graphics::Dxgi::Common::*;
    let Some(v) = get() else { return };
    let Some(h) = v.host_cpu(game) else { return };
    NULLS_FILLED.hit();
    set_twin(game, None);
    unsafe {
        if uav {
            let mut d = D3D12_UNORDERED_ACCESS_VIEW_DESC { Format: DXGI_FORMAT_R32_TYPELESS, ViewDimension: D3D12_UAV_DIMENSION_BUFFER, ..Default::default() };
            if (2..=10).contains(&dim) {
                // Cube views are arrays of slices to an unordered view.
                d.ViewDimension = D3D12_UAV_DIMENSION(if dim >= 9 { 5 } else { dim as i32 });
                d.Format = DXGI_FORMAT_R32_FLOAT;
                *(&mut d.Anonymous as *mut _ as *mut [u32; 4]) = [0, 0, 1, 0];
            } else {
                d.Anonymous.Buffer.Flags = D3D12_BUFFER_UAV_FLAG_RAW;
            }
            dev.CreateUnorderedAccessView(None, None, Some(&d), h);
        } else {
            let mut d = D3D12_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT_R32_TYPELESS, ViewDimension: D3D12_SRV_DIMENSION_BUFFER, Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING, ..Default::default() };
            if (2..=10).contains(&dim) {
                d.ViewDimension = D3D12_SRV_DIMENSION(dim as i32);
                d.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
                // Every texture form's first words: most detailed mip 0, one level, slice 0, one.
                *(&mut d.Anonymous as *mut _ as *mut [u32; 4]) = [0, 1, 0, 1];
            } else {
                d.Anonymous.Buffer.Flags = D3D12_BUFFER_SRV_FLAG_RAW;
            }
            dev.CreateShaderResourceView(None, Some(&d), h);
        }
    }
    v.publish(dev, game);
    if let Some(hs) = v.slot_at(game) {
        truth::own(hs);
    }
    set_remainder(game, 0);
    set_facts(game, [0; FACT_WORDS]);
    set_address(game, 0);
    set_owner(game, 0, dim);
}

/// The slot table's GPU address, for the root SRV at t2.
pub(crate) fn slot_table_va() -> Option<u64> {
    get().map(|v| unsafe { v.slot_table.GetGPUVirtualAddress() })
}

/// The host slot behind a game slot, for the converted shaders' remap (lane D).
pub fn host_slot_of(game_slot: usize) -> Option<u32> {
    let v = get()?;
    (game_slot < v.slots).then(|| v.host_slot(game_slot))
}

/// One 32-byte descriptor copy the game makes inline (its six copy sites, patched by `host` to
/// call this): game CPU address `dst` takes the view at game CPU address `src`.
///
/// # Safety
/// Both are addresses inside the game's view table.
pub unsafe extern "win64" fn copy_descriptor(dst: usize, src: usize) {
    let _part = crate::part(220, "part copy_descriptor (whole)");
    let looks = crate::part(221, "part copy_descriptor: lookups and the unwritten check");
    let (Some(v), Some(dev)) = (get(), crate::device_ref()) else { return host::stop!("gfx: a descriptor copy before the view table exists (left out)", ()) };
    // Both ends in the game's view table (the game's own memory, never one of the heaps it made
    // through us): each slot's host slot looked up once, and what gfx keeps beside a view copied
    // by host slot, with no lookup by handle (the six sites' copies, 800,000 a second: t-cc2).
    if let (Some(sd), Some(ss)) = (v.slot_of(dst), v.slot_of(src)) {
        let (hd, hsrc) = (v.host_slot(sd), v.host_slot(ss));
        if !v.was_written(hsrc) {
            unwritten_source(dst, src);
        }
        drop(looks);
        let (d, s) = (D3D12_CPU_DESCRIPTOR_HANDLE { ptr: v.mirror_cpu + hd as usize * v.incr }, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: v.mirror_cpu + hsrc as usize * v.incr });
        let mirror = crate::part(222, "part copy_descriptor: the copy into the mirror (the device's)");
        unsafe { dev.CopyDescriptorsSimple(1, d, s, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) };
        drop(mirror);
        let carry = crate::part(223, "part copy_descriptor: twin, remainder, facts, address carried");
        let key = carry_twin_key(v, dst, src, hsrc);
        truth::copied(dst, src);
        let rfa = crate::part(228, "part carry: remainder, facts, address");
        if let Some(r) = REMAINDERS.get() {
            r.set_rem(hd, r.rem(hsrc));
            let f = r.facts(hsrc);
            crate::engine::slot_facts(sd, &f);
            r.set_facts(hd, f);
        } else {
            crate::engine::slot_facts(sd, &[0; FACT_WORDS]);
        }
        if crate::engine::on() {
            crate::engine::slot_address(sd, crate::engine::slot_address_of(ss));
        }
        carry_owner(dst, src);
        drop(rfa);
        drop(carry);
        return v.publish_slot(dev, dst, sd, hd, Some((hsrc, key)));
    }
    // Either end may be a handle in a CPU-only heap the game made (it builds views there and
    // copies them into its table).
    let at = |h: usize| crate::in_heaps(h).map(|ptr| D3D12_CPU_DESCRIPTOR_HANDLE { ptr }).or_else(|| v.host_cpu(h));
    let (Some(d), Some(s)) = (at(dst), at(src)) else {
        host::log!("gfx: descriptor copy {src:#x} -> {dst:#x} outside the view table");
        return host::stop!("gfx: a descriptor copy outside the view table (left out)", ());
    };
    // A source in the table that gfx never made a view in: the game wrote that record itself
    // (the constants function's no-call path writes card address + tag and size + tag, X-569).
    if crate::in_heaps(src).is_none() && v.slot_at(src).is_some_and(|h| !v.was_written(h)) {
        unwritten_source(dst, src);
    }
    drop(looks);
    let mirror = crate::part(222, "part copy_descriptor: the copy into the mirror (the device's)");
    unsafe { dev.CopyDescriptorsSimple(1, d, s, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) };
    drop(mirror);
    let carry = crate::part(223, "part copy_descriptor: twin, remainder, facts, address carried");
    carry_twin(dst, src);
    truth::copied(dst, src);
    // What gfx keeps beside the view goes with it before it is shown: the twin `publish` gives
    // reads the view's facts (a texture's twin is the null raw view).
    let rfa = crate::part(228, "part carry: remainder, facts, address");
    set_remainder(dst, remainder(src));
    set_facts(dst, facts(src));
    set_address(dst, address(src));
    carry_owner(dst, src);
    drop(rfa);
    drop(carry);
    v.publish(dev, dst);
}

/// A copy from table slot `src` that gfx never made a view in: counted, the first ones logged.
fn unwritten_source(dst: usize, src: usize) {
    UNWRITTEN_SOURCES.hit();
    if UNWRITTEN_SOURCES.get() <= 8 {
        let rec: [u64; 4] = unsafe { std::ptr::read_unaligned(src as *const [u64; 4]) };
        host::log!("gfx: a descriptor copy {src:#x} -> {dst:#x} from a slot gfx never wrote; the game's record there: {rec:x?}");
    }
}

// --- Constant-buffer remainders (agreed with lane D) -------------------------------------------
// Every constant buffer is a raw buffer view over its home, its start aligned down to 16 bytes.
// The 0, 4, 8 or 12 bytes it was aligned down by sit in one u32 per host slot, which converted
// shaders add to every constant read. The table is a root SRV the game's root signatures get as
// their last parameter, at register t0 in this space.
pub const REMAINDER_SPACE: u32 = 900;

struct Remainders {
    buf: ID3D12Resource,
    ptr: usize,
    /// The view facts (t1 in REMAINDER_SPACE): FACT_WORDS u32s per host slot.
    facts: ID3D12Resource,
    facts_ptr: usize,
    /// The processor's copies of both tables, read in their place: the tables are memory the card
    /// reads, which the processor writes through a combining buffer and reads uncached (every
    /// descriptor copy read a remainder and a view's facts there: runs t-samp2, t-cc3).
    rem_copy: Box<[std::sync::atomic::AtomicU32]>,
    facts_copy: Box<[[std::sync::atomic::AtomicU32; FACT_WORDS]]>,
}

impl Remainders {
    /// Host slot `h`'s remainder.
    fn rem(&self, h: u32) -> u32 {
        self.rem_copy[h as usize].load(Relaxed)
    }
    /// Host slot `h`'s remainder set (in the card's table when it changes).
    fn set_rem(&self, h: u32, v: u32) {
        let c = &self.rem_copy[h as usize];
        if c.load(Relaxed) != v {
            c.store(v, Relaxed);
            unsafe { std::ptr::write_volatile((self.ptr as *mut u32).add(h as usize), v) };
        }
    }
    /// Host slot `h`'s view facts.
    fn facts(&self, h: u32) -> [u32; FACT_WORDS] {
        self.facts_copy[h as usize].each_ref().map(|w| w.load(Relaxed))
    }
    /// Host slot `h`'s view facts set (in the card's table when they change).
    fn set_facts(&self, h: u32, f: [u32; FACT_WORDS]) {
        // Read first, written only where it changed: a locked exchange of each of the eight words
        // at every copy was a twentieth of the game's threads' recording time (run u-base1).
        let c = &self.facts_copy[h as usize];
        let mut changed = false;
        for (w, v) in c.iter().zip(f) {
            if w.load(Relaxed) != v {
                w.store(v, Relaxed);
                changed = true;
            }
        }
        if changed {
            unsafe { std::ptr::write_volatile((self.facts_ptr as *mut [u32; FACT_WORDS]).add(h as usize), f) };
        }
    }
}

/// u32s per host slot in the view facts table (agreed with lane D). What a converted shader needs
/// of a view that a Direct3D 12 view hides, filled by gfx from the view's description:
/// word 0: kind (0 none, 1 buffer, 2 texture, 3 constant buffer) | 0x100 for an unordered view;
/// a buffer: 1 element bytes, 2 element count, 3 byte size, 4 DXGI format, 5 component mapping,
/// 6 flags (1 raw, 2 structured); a texture: 1 DXGI format, 2 width, 3 height, 4 depth or array
/// size, 5 mip levels in the view, 6 most detailed mip (an unordered view: its mip slice),
/// 7 component mapping.
pub const FACT_WORDS: usize = 8;
unsafe impl Send for Remainders {}
unsafe impl Sync for Remainders {}
static REMAINDERS: OnceLock<Remainders> = OnceLock::new();

/// Make the remainder table (one u32 per host slot, in processor-written card memory).
pub(crate) fn make_remainders(dev: &ID3D12Device) -> windows::core::Result<()> {
    host_slots_on(Some(dev));
    let props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: host_slots() as u64 * 4, Height: 1, DepthOrArraySize: 1, MipLevels: 1,
        SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ..Default::default()
    };
    let mut buf: Option<ID3D12Resource> = None;
    unsafe { dev.CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_GENERIC_READ, None, &mut buf) }?;
    let buf = buf.unwrap();
    let mut ptr = std::ptr::null_mut();
    unsafe { buf.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }), Some(&mut ptr)) }?;
    unsafe { std::ptr::write_bytes(ptr as *mut u8, 0, host_slots() as usize * 4) };
    let fdesc = D3D12_RESOURCE_DESC { Width: host_slots() as u64 * FACT_WORDS as u64 * 4, ..desc };
    let mut facts: Option<ID3D12Resource> = None;
    unsafe { dev.CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &fdesc, D3D12_RESOURCE_STATE_GENERIC_READ, None, &mut facts) }?;
    let facts = facts.unwrap();
    let mut fptr = std::ptr::null_mut();
    unsafe { facts.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }), Some(&mut fptr)) }?;
    unsafe { std::ptr::write_bytes(fptr as *mut u8, 0, host_slots() as usize * FACT_WORDS * 4) };
    let rem_copy = (0..host_slots()).map(|_| std::sync::atomic::AtomicU32::new(0)).collect();
    let facts_copy = (0..host_slots()).map(|_| Default::default()).collect();
    let _ = REMAINDERS.set(Remainders { buf, ptr: ptr as usize, facts, facts_ptr: fptr as usize, rem_copy, facts_copy });
    Ok(())
}

/// The view facts table's GPU address, for the root SRV at t1.
pub(crate) fn facts_va() -> Option<u64> {
    REMAINDERS.get().map(|r| unsafe { r.facts.GetGPUVirtualAddress() })
}

// Remainder, facts and title address of views at handles outside the view table (the game's
// CPU-only heaps) are kept beside their slots (`Side`): a copy into the table carries them.

/// Engine runs: the title address the buffer view at game address `game` starts at (0: none).
pub(crate) fn set_address(game: usize, va: u64) {
    if !crate::engine::on() {
        return;
    }
    match get().and_then(|v| v.slot_of(game)) {
        Some(s) => crate::engine::slot_address(s, va),
        None => {
            if let Some(e) = crate::side(game) {
                e.addr.store(va, Relaxed);
            }
        }
    }
}
pub(crate) fn address(game: usize) -> u64 {
    if !crate::engine::on() {
        return 0;
    }
    match get().and_then(|v| v.slot_of(game)) {
        Some(s) => crate::engine::slot_address_of(s),
        None => crate::side(game).map_or(0, |e| e.addr.load(Relaxed)),
    }
}

/// Set the facts of the view at game address `game`.
pub(crate) fn set_facts(game: usize, f: [u32; FACT_WORDS]) {
    if let Some(s) = get().and_then(|v| v.slot_of(game)) {
        crate::engine::slot_facts(s, &f);
    }
    if let (Some(v), Some(r)) = (get(), REMAINDERS.get()) {
        match v.slot_at(game) {
            Some(h) => r.set_facts(h, f),
            None => {
                if let Some(e) = crate::side(game) {
                    for (w, v) in e.facts.iter().zip(f) {
                        w.store(v, Relaxed);
                    }
                }
            }
        }
    }
}
pub(crate) fn facts(game: usize) -> [u32; FACT_WORDS] {
    match (get(), REMAINDERS.get()) {
        (Some(v), Some(r)) => match v.slot_at(game) {
            Some(h) => r.facts(h),
            None => crate::side(game).map_or([0; FACT_WORDS], |e| e.facts.each_ref().map(|w| w.load(Relaxed))),
        },
        _ => [0; FACT_WORDS],
    }
}

/// The remainder table's GPU address, for the root SRV.
pub(crate) fn remainders_va() -> Option<u64> {
    REMAINDERS.get().map(|r| unsafe { r.buf.GetGPUVirtualAddress() })
}

/// Set the remainder of the view at game address `game`.
pub(crate) fn set_remainder(game: usize, rem: u32) {
    if let (Some(v), Some(r)) = (get(), REMAINDERS.get()) {
        match v.slot_at(game) {
            Some(h) => r.set_rem(h, rem),
            None => {
                if let Some(e) = crate::side(game) {
                    e.rem.store(rem, Relaxed);
                }
            }
        }
    }
}
pub(crate) fn remainder(game: usize) -> u32 {
    match (get(), REMAINDERS.get()) {
        (Some(v), Some(r)) => match v.slot_at(game) {
            Some(h) => r.rem(h),
            None => crate::side(game).map_or(0, |e| e.rem.load(Relaxed)),
        },
        _ => 0,
    }
}

static RECORDS: host::Counter = host::Counter::new("gfx: inlined descriptor copies (the game's six sites)");
static RECORDS_SAME: host::Counter = host::Counter::new("gfx: inlined descriptor copies whose destination held the source's 32 bytes already");

// exe: X-241
/// The patch at each of the game's six inlined copies: `VMOVUPS ymm0,[src]; VMOVUPS [off+base],ymm0`
/// becomes this call with the site's registers. It makes the same 32-byte copy in game memory (the
/// game reads its records back), then the copy between the host slots behind them.
///
/// # Safety
/// Called by the patched sites only, with the registers they name.
pub(crate) unsafe extern "win64" fn copy_record(src: usize, off: usize, base: usize, _: usize) {
    let dst = base + off;
    crate::soon(&RECORDS);
    // (Diag counter: how many copies find the destination holding the source's bytes already.)
    if unsafe { std::ptr::read_unaligned(src as *const [u64; 4]) == std::ptr::read_unaligned(dst as *const [u64; 4]) } {
        crate::soon(&RECORDS_SAME);
    }
    unsafe { std::ptr::copy_nonoverlapping(src as *const u8, dst as *mut u8, RECORD) };
    unsafe { copy_descriptor(dst, src) };
}

/// A descriptor copy between game handles carries what gfx keeps beside the view: its twin, title
/// address, remainder, facts and owner, wherever either end is (a handle in a CPU-only heap keeps
/// them beside the slot, `Side`): a view staged through CPU-only heaps reaches the table with all of them.
pub(crate) fn copy_remainder(dst: usize, src: usize) {
    carry_twin(dst, src);
    set_address(dst, address(src));
    set_remainder(dst, remainder(src));
    set_facts(dst, facts(src));
    carry_owner(dst, src);
}

// --- Owners (diag builds) ----------------------------------------------------------------------
// The object a view at a game handle was made over (a game resource, or a real resource | 1 for a
// view at an address), carried by copies: what the first draws of each pipeline log.
// With it, the view's Direct3D 12 view dimension (0 a constant buffer), for the contract check.
static OWNERS: Shards<(usize, u32)> = Shards::new();

/// Diag: the view at game handle `game` was made over `owner`, of view dimension `dim`.
pub(crate) fn set_owner(game: usize, owner: usize, dim: u32) {
    if cfg!(debug_assertions) {
        OWNERS.put(game, Some((owner, dim)));
    }
}
/// Diag: the view dimension of the view at game handle `game` (None: unknown).
pub(crate) fn dim(game: usize) -> Option<u32> {
    OWNERS.get(game, |e| e.1)
}
/// Whether gfx put a view in the host slot behind game handle `game` (None: not in the table).
pub(crate) fn written(game: usize) -> Option<bool> {
    let v = get()?;
    v.slot_at(game).map(|h| v.was_written(h))
}
fn carry_owner(dst: usize, src: usize) {
    if cfg!(debug_assertions) {
        OWNERS.put(dst, OWNERS.get(src, |o| *o));
    }
}
/// Diag: what the view at game handle `game` was made over (0: unknown).
pub(crate) fn owner(game: usize) -> usize {
    OWNERS.get(game, |e| e.0).unwrap_or(0)
}

#[cfg(test)]
/// A slot-table entry, for the tests.
pub(crate) fn slot_table_entry(s: usize) -> u32 {
    get().map_or(u32::MAX, |v| unsafe { *(v.slot_ptr as *const u32).add(s) })
}
