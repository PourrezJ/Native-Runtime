//! The card behind the Direct3D 12 and DXGI names: the one Vulkan card of the process, and what
//! stands behind a heap and a buffer on it.
//!
//! One card is opened for the process, at the first call that needs it, and shared by every
//! device and adapter object (`shared`): a Vulkan device is not opened per call.
//!
//! A heap is a block of the card's memory (`HeapMemory`), or processor memory the card was
//! given. A buffer is a Vulkan buffer bound into one (`Buffer`).
//!
//! Processor memory is given by file: every allocation of `win` that holds bytes is pages of a
//! memory file (private memory in its arena, a view in its section's file), which `win` lends
//! (`win::memory::lend`: the file, the offset, the size, and no page of it dropped while lent).
//! Those pages are made a dma-buf by the kernel's udmabuf and imported
//! (VK_EXT_external_memory_dma_buf): the card then reads and writes the very pages the game's
//! addresses show, whatever the mapping's kind or its pages' protections (the Radeon driver
//! takes no shared mapping and no partly reserved range by its address, which is why the
//! import by address is not the route). The pages are pinned from then until the heap goes;
//! how many are pinned is said at each import. A card that imports no dma-buf is given the
//! memory by its address (VK_EXT_external_memory_host), the lease held the same.
//!
//! The mapping, which is where this port's memory model rests: a game GPU address is the
//! processor address of the same bytes, so the memory crate needs a card heap mapped at an
//! address it chose. On Windows it cannot tell the driver where to map: it reserves every other
//! free range of the heap's size (its fence), so the one place left for the driver's mapping
//! is the hole it left. Here the same thing is done with the driver told instead of cornered:
//! at a heap's first Map, a range of exactly the heap's size is taken in `win`'s table
//! (`win::memory::held_for_mapping`) and the card's memory is mapped over that very range
//! (VK_EXT_map_memory_placed, `vk::Card::map_at`). The range is the place the calling thread
//! released last, when the heap fits there (the memory crate frees the place it wants a heap
//! at just before it makes the heap, on Windows and here alike); else the lowest free range
//! that fits (under the memory crate's fence, the hole; with no fence, low, as Windows gives
//! addresses). The first rule is this port's one hook into how the memory crate works, and
//! it lives in `win`, not in the memory crate: nothing there was changed. It is needed
//! because a hole is not always the only place under the fence here: the lowest-first
//! placement of `win` can leave a free sliver, too small to be fenced, right before a hole on
//! a coarser line, and "the lowest free range that fits" then starts in the sliver (seen in a
//! run of the game: the pool's first heap landed 1.4 MiB under its place, in the sliver
//! between the window before the pool and the pool's 2 MiB line). Nothing can land in the
//! range between the choice and the mapping, and the memory crate's own check ("heap 0
//! mapped at X, not Y") reads the address it wanted. A card that cannot place a mapping maps
//! where its driver chooses, and the memory crate's check then says where.

use crate::core::{Error, Result};
use crate::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_OUTOFMEMORY, LUID};
use std::sync::{Arc, Mutex, OnceLock};
use vk::ash::vk as raw;

/// DXGI's "this system cannot do that": no card, or a card without what the call needs.
pub(crate) const DXGI_ERROR_UNSUPPORTED: crate::core::HRESULT = crate::core::HRESULT(0x887A_0004u32 as i32);

/// Direct3D's line for heaps and buffers: 64 KiB.
pub(crate) const LINE: u64 = 0x1_0000;

/// The process's card, opened at the first ask (`ONYX_VK_CARD` picks it, see `vk`); the
/// reason when there is none to open, the same at every ask.
pub(crate) fn shared() -> std::result::Result<Arc<vk::Card>, String> {
    shared_ref().cloned()
}

/// `shared`, borrowed: no reference taken (where every game thread asks at each view it makes,
/// the one count they all wrote).
pub(crate) fn shared_ref() -> std::result::Result<&'static Arc<vk::Card>, String> {
    static CARD: OnceLock<std::result::Result<Arc<vk::Card>, String>> = OnceLock::new();
    CARD.get_or_init(|| vk::Card::open().map(Arc::new)).as_ref().map_err(Clone::clone)
}

/// A Vulkan failure as Direct3D says it: out of memory by its name, anything else E_FAIL, with
/// Vulkan's own text as the error's.
pub(crate) fn failed(e: String) -> Error {
    Error::new(if e.contains("OUT_OF_DEVICE_MEMORY") || e.contains("OUT_OF_HOST_MEMORY") { E_OUTOFMEMORY } else { E_FAIL }, e)
}

/// The adapter's locally unique identifier: the driver's own where it has one (Windows'
/// drivers), else the first eight bytes of the card's Vulkan identifier, which is what Linux
/// drivers have that is the card's own and stays the same for the process; and 1 should those
/// bytes all be zero, so that no adapter is named by the identifier that names none.
pub(crate) fn luid(card: &vk::Card) -> LUID {
    let f = card.facts();
    let b = f.luid.unwrap_or_else(|| f.uuid[..8].try_into().unwrap());
    let (low, high) = (u32::from_le_bytes(b[..4].try_into().unwrap()), i32::from_le_bytes(b[4..].try_into().unwrap()));
    if (low, high) == (0, 0) { LUID { LowPart: 1, HighPart: 0 } } else { LUID { LowPart: low, HighPart: high } }
}

/// Where a heap's memory came from.
enum Origin {
    /// Allocated on the card; whether the processor is given a mapping of it. A default
    /// heap's memory is not, as Direct3D refuses its Map, even on a card all of whose memory
    /// the processor could reach.
    Made { visible: bool },
    /// The caller's own memory at this address, given to the card.
    Address(usize),
    /// A view of a section, mapped by us at this address for the heap's life and given to the
    /// card; unmapped when the heap goes.
    Section(usize),
}

/// A heap's mapping for the processor.
enum Mapped {
    No,
    /// The card's memory mapped over a range held in `win`'s table, at this address.
    Held(usize),
    /// Mapped where the driver chose (a card that cannot place a mapping).
    Driver(usize),
}

/// The memory behind a heap. Buffers placed in the heap hold it too, so it lives until the
/// heap and every buffer in it are gone, as a Direct3D heap's memory does.
pub(crate) struct HeapMemory {
    card: Arc<vk::Card>,
    memory: raw::DeviceMemory,
    ty: u32,
    /// The bytes allocated: the heap's size, up to the line a mapping sits on.
    size: u64,
    origin: Origin,
    mapped: Mutex<Mapped>,
    /// How the memory came to the card, as a buffer or picture placed in it must say.
    import: vk::Import,
    /// For processor memory: `win`'s lease on the file behind it, given back after the card's
    /// memory is freed (the field is dropped after `drop` has freed it).
    #[allow(dead_code)]
    lease: Option<win::memory::Lease>,
    /// The card's count of address ranges made when this memory had its own
    /// (`vk::Card::addresses_made`): a descriptor of what is in it waits for that range to be in
    /// the card's address map (`vk::Card::settle_addresses_to`).
    made: u64,
}

/// Bytes of processor memory pinned for the card now (given as dma-bufs and not yet freed).
static PINNED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The bytes of heaps of ours in processor memory (upload, read-back and custom heaps, and the
/// resources made with one of their own) alive now.
pub(crate) static SYSTEM_HEAPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The bytes of processor memory the card holds pinned now.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn pinned_bytes() -> u64 {
    PINNED.load(std::sync::atomic::Ordering::Relaxed)
}

impl HeapMemory {
    /// `bytes` of the card's memory of kind `place`, zeroed unless `zeroed` is false (Direct3D
    /// gives a heap zeroed unless asked not to; Vulkan promises nothing, so the card fills it).
    /// E_INVALIDARG when the card has no memory of that kind; E_OUTOFMEMORY when it has no more.
    pub(crate) fn made(card: &Arc<vk::Card>, place: vk::Place, bytes: u64, zeroed: bool) -> Result<Arc<HeapMemory>> {
        let ty = card.memory_type_for(place).ok_or_else(|| Error::new(E_INVALIDARG, format!("{} has no memory of the kind asked ({place:?})", card.name())))?;
        // On the line a placed mapping sits on (and the page's), so the whole of it can be mapped at an address.
        let size = bytes.next_multiple_of(card.placed_alignment().unwrap_or(1).max(0x1000));
        let memory = card.allocate_type(ty, size).map_err(failed)?;
        let heap = HeapMemory { card: card.clone(), memory, ty, size, origin: Origin::Made { visible: place != vk::Place::Card && card.type_is(ty).1 }, mapped: Mutex::new(Mapped::No), import: vk::Import::No, lease: None, made: card.addresses_made() };
        if !card.type_is(ty).0 {
            SYSTEM_HEAPS.fetch_add(size, std::sync::atomic::Ordering::Relaxed);
        }
        if zeroed {
            card.zero(memory, size).map_err(failed)?;
        }
        Ok(Arc::new(heap))
    }

    /// The allocation of this process that starts at `at` (one of `win`'s) as a heap of the
    /// card: the file behind it lent by `win` and its pages imported as a dma-buf (see the
    /// module's text), or, on a card that imports no dma-buf, the range taken by its address
    /// (VK_EXT_external_memory_host). E_INVALIDARG when `win` has no file behind `at` (no
    /// allocation starts there; card memory's own mapping), with its reason;
    /// DXGI_ERROR_UNSUPPORTED when the card takes processor memory in neither way; the
    /// driver's or the kernel's refusal as E_INVALIDARG with its code in the text, or
    /// E_OUTOFMEMORY when that is the word. Nothing is tried in a refusal's place.
    fn given(card: &Arc<vk::Card>, at: usize, origin: Origin) -> Result<Arc<HeapMemory>> {
        let refused = |e: String| Error::new(if e.contains("OUT_OF_") || e.contains("Cannot allocate memory") { E_OUTOFMEMORY } else { E_INVALIDARG }, e);
        let lease = win::memory::lend(at).map_err(|e| Error::new(E_INVALIDARG, e))?;
        let size = lease.len();
        let (memory, ty, import) = if card.takes_dmabuf() {
            let (m, ty) = card.import_memfd(lease.fd(), lease.offset(), size).map_err(refused)?;
            let all = PINNED.fetch_add(size, std::sync::atomic::Ordering::Relaxed) + size;
            eprintln!("facade: {:.1} MiB of processor memory at {at:#x} given to the card as a dma-buf ({:.1} MiB pinned in all)", size as f64 / 1048576.0, all as f64 / 1048576.0);
            (m, ty, vk::Import::DmaBuf)
        } else if card.host_import_alignment().is_some() {
            let (m, ty) = unsafe { card.import_host(at as *mut _, size) }.map_err(refused)?;
            (m, ty, vk::Import::Host)
        } else {
            return Err(Error::new(DXGI_ERROR_UNSUPPORTED, format!("{} takes no processor memory as a heap (neither VK_EXT_external_memory_dma_buf nor VK_EXT_external_memory_host)", card.name())));
        };
        Ok(Arc::new(HeapMemory { card: card.clone(), memory, ty, size, origin, mapped: Mutex::new(Mapped::No), import, lease: Some(lease), made: card.addresses_made() }))
    }

    /// The allocation of this process that starts at `at` (one of `win`'s: VirtualAlloc's, or a
    /// section's view) as a heap, as `given` makes it.
    pub(crate) fn over_address(card: &Arc<vk::Card>, at: usize) -> Result<Arc<HeapMemory>> {
        Self::given(card, at, Origin::Address(at))
    }

    /// The section behind `section` as a heap: a view of all of it is mapped (readable and
    /// writable, anywhere) and given to the card, and stays mapped for the heap's life. The
    /// handle's error when it is no section or cannot be seen so; the card's refusal as
    /// `given` says it, the view unmapped again.
    pub(crate) fn over_section(card: &Arc<vk::Card>, section: isize) -> Result<Arc<HeapMemory>> {
        const PAGE_READWRITE: u32 = 4;
        let view = unsafe { win::files::section_view(section, 0, 0, 0, PAGE_READWRITE, false) };
        if view == 0 {
            return Err(Error::from_thread());
        }
        Self::given(card, view, Origin::Section(view)).inspect_err(|_| unsafe {
            win::memory::unmap_view(view, false);
        })
    }

    pub(crate) fn card(&self) -> &Arc<vk::Card> {
        &self.card
    }

    /// The bytes behind the heap (its size, up to the mapping's line).
    pub(crate) fn size(&self) -> u64 {
        self.size
    }

    /// The processor address of the heap's first byte, mapping the heap at its first ask (see
    /// the module's text for where). The mapping then stays until the heap is destroyed, as
    /// Direct3D keeps a heap's. E_INVALIDARG for card memory the processor cannot reach (a
    /// default heap, as Direct3D refuses its Map); E_OUTOFMEMORY when no address range is free.
    pub(crate) fn address(&self) -> Result<usize> {
        let visible = match self.origin {
            Origin::Address(at) | Origin::Section(at) => return Ok(at),
            Origin::Made { visible } => visible,
        };
        if !visible {
            return Err(Error::new(E_INVALIDARG, "the heap is card memory the processor cannot reach: it has no mapping"));
        }
        let mut mapped = self.mapped.lock().unwrap_or_else(|e| e.into_inner());
        match *mapped {
            Mapped::Held(at) | Mapped::Driver(at) => Ok(at),
            Mapped::No => {
                let Some(line) = self.card.placed_alignment() else {
                    let at = self.card.map(self.memory).map_err(failed)? as usize;
                    *mapped = Mapped::Driver(at);
                    return Ok(at);
                };
                // The place this thread released last when the heap fits there, else the lowest
                // free range of the heap's size (`held_for_mapping` says which is which and why).
                let at = unsafe { win::memory::held_for_mapping(self.size as usize, win::memory::Requirements { lowest: 0, highest_end: 0, alignment: line.max(LINE) as usize }) };
                if at == 0 {
                    return Err(Error::new(E_OUTOFMEMORY, format!("no free address range of {:#x} bytes for the heap's mapping", self.size)));
                }
                if let Err(e) = unsafe { self.card.map_at(self.memory, self.size, at as *mut _) } {
                    // The range is still the reservation it was: given back.
                    unsafe { win::memory::unmap_view(at, false) };
                    return Err(failed(e));
                }
                *mapped = Mapped::Held(at);
                Ok(at)
            }
        }
    }
}

impl Drop for HeapMemory {
    fn drop(&mut self) {
        match *self.mapped.get_mut().unwrap_or_else(|e| e.into_inner()) {
            // The mapping ends with its range left reserved, then the range is given back to
            // `win`'s table and the system in one step: no other mapping can take the range
            // in between and be unmapped in its place. Should the driver refuse to end it so,
            // the range stays in the table, held for the rest of the run, and that is said.
            Mapped::Held(at) => match self.card.unmap_reserving(self.memory) {
                Ok(()) => unsafe {
                    win::memory::unmap_view(at, false);
                },
                Err(e) => eprintln!("facade: a heap's mapping at {at:#x} could not be ended ({e}): its {:#x} bytes of address space stay held", self.size),
            },
            Mapped::Driver(_) => self.card.unmap(self.memory),
            Mapped::No => {}
        }
        unsafe { self.card.free(self.memory, self.ty, self.size) };
        if self.import == vk::Import::No && !self.card.type_is(self.ty).0 {
            SYSTEM_HEAPS.fetch_sub(self.size, std::sync::atomic::Ordering::Relaxed);
        }
        if self.import == vk::Import::DmaBuf {
            PINNED.fetch_sub(self.size, std::sync::atomic::Ordering::Relaxed);
        }
        if let Origin::Section(view) = self.origin {
            unsafe { win::memory::unmap_view(view, false) };
        }
    }
}

/// A buffer on the card: a Vulkan buffer bound at an offset of a heap's memory, or a
/// reserved one whose tiles are bound to heaps' memory one by one (`Sparse`).
pub(crate) struct Buffer {
    card: Arc<vk::Card>,
    /// The heap's memory (None: a reserved buffer).
    memory: Option<Arc<HeapMemory>>,
    offset: u64,
    buffer: raw::Buffer,
    /// The address the card reads the buffer at (VK_KHR_buffer_device_address); 0: the card gives none.
    gpu: u64,
    sparse: Option<Sparse>,
    /// The count of card address ranges made when the range it is in was made: its memory's,
    /// or its own for a reserved buffer (`HeapMemory::made`).
    made: u64,
}

/// A reserved resource's tiles: where each is (`crate::tiles`), what memory its tiles may be
/// in (the types, and the line a tile's place in a heap sits on), and the heap memory of each
/// tile mapped now, held while it is mapped (the card reads it through the mapping).
pub(crate) struct Sparse {
    pub tiling: crate::tiles::Tiling,
    types: u32,
    line: u64,
    held: Mutex<std::collections::HashMap<u32, Arc<HeapMemory>>>,
    /// A buffer's: the zero tiles every tile of it that Direct3D has not mapped is bound to
    /// (`zero_tiles`); None for a texture, whose unmapped tiles stay unbound.
    zero: Option<Arc<HeapMemory>>,
}

/// Diag `ONYX_PLACED_CHECK=1`: each placed texture's bytes in its heap (Vulkan's size for it),
/// and those that overlap another live texture's when placed, counted and the first said.
static PLACED: Mutex<Option<std::collections::HashMap<u64, (u64, u64, u64)>>> = Mutex::new(None);
fn placed_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("ONYX_PLACED_CHECK").as_deref() == Ok("1"))
}
/// Proving switch `ONYX_ZERO_TARGETS=1`: the memory under a new texture the card writes (a
/// target, a depth texture, one with unordered access) is set to zero where it is placed. A heap
/// is zero when made, but a texture placed where another lay starts with that one's bytes; this
/// asks whether pictures that differ from launch to launch (a character's clothes red or
/// stained) come from such bytes read before the game writes them. The fill is run and waited
/// for at each placing: a cost no run should keep. Off unless set.
fn zero_new_target(memory: &HeapMemory, offset: u64, size: u64, desc: &crate::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DESC) {
    use crate::Win32::Graphics::Direct3D12::*;
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static DONE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static BYTES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    if !*ON.get_or_init(|| std::env::var("ONYX_ZERO_TARGETS").as_deref() == Ok("1")) {
        return;
    }
    if (desc.Flags & (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS)).0 == 0 {
        return;
    }
    match memory.card.zero_range(memory.memory, offset, size) {
        Ok(()) => {
            let n = DONE.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            let b = BYTES.fetch_add(size, std::sync::atomic::Ordering::Relaxed) + size;
            if n.is_power_of_two() {
                eprintln!("facade: zero targets: {n} new card-written textures' memory set to zero so far ({} MB)", b >> 20);
            }
        }
        Err(e) => eprintln!("facade: zero targets: a {size:#x}-byte fill at {offset:#x} refused: {e}"),
    }
}

fn placed_check(memory: &HeapMemory, offset: u64, size: u64, image: raw::Image, desc: &crate::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DESC) {
    use raw::Handle;
    if !placed_on() {
        return;
    }
    static OVERLAPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut g = PLACED.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(Default::default);
    let mem = memory.memory.as_raw();
    if let Some((other, (_, s, e))) = m.iter().find(|(_, (mm, s, e))| *mm == mem && *s < offset + size && offset < *e) {
        let n = OVERLAPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if n <= 20 || n.is_power_of_two() {
            eprintln!("facade: placed check: a texture ({}x{}x{} levels {} format {}) at {offset:#x}..{:#x} of heap memory {mem:#x} overlaps live texture {other:#x} at {s:#x}..{e:#x} ({n} so far)", desc.Width, desc.Height, desc.DepthOrArraySize, desc.MipLevels, desc.Format.0, offset + size);
        }
    }
    m.insert(image.as_raw(), (mem, offset, offset + size));
}
fn placed_gone(image: raw::Image) {
    use raw::Handle;
    if placed_on() {
        if let Some(m) = PLACED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            m.remove(&image.as_raw());
        }
    }
}

/// Heap memory let go by a tile's new mapping as the call made it, its last holder (diagnostics:
/// freed then, before the card ran the bind and the work given before it).
pub(crate) static TILE_MEMORY_LAST_HELD: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Tiles in the card's run of zero tiles (`zero_tiles`): 4 MiB.
const ZERO_TILES: u64 = 64;

/// The card's run of zero tiles: memory that every unmapped tile of a reserved buffer is bound
/// to, in place of no memory at all, so that a read there finds memory and reads zeros, as
/// Direct3D's reads of an unmapped (NULL) tile do.
///
/// Why not leave such a tile unbound, as Vulkan's sparse residency allows: on an AMD card an
/// unbound page of a sparse resource is a partially-resident (PRT) page, which the vector
/// memory path reads as zeros but the scalar one does not: a scalar load there (a program's
/// uniform read of a buffer, `s_buffer_load`) never returns, the waves stop, and the queue is
/// reset after its timeout (the device lost, with no page fault said). Programs read buffers
/// with scalar loads wherever the address is the same for every lane, and the game's streaming
/// window (reserved buffers) is read before all of it has arrived: the device loss in the first
/// world frames. The console reads such pages as memory too: its window is mapped memory.
///
/// Memory the processor reads (cached), so that what is written there can be seen (`zero_kept`):
/// Direct3D drops writes to an unmapped tile, where here they land in these shared tiles, which
/// later reads of any unmapped tile would see.
fn zero_tiles(card: &Arc<vk::Card>, types: u32) -> Result<Arc<HeapMemory>> {
    static Z: OnceLock<std::result::Result<Arc<HeapMemory>, String>> = OnceLock::new();
    let z = Z
        .get_or_init(|| {
            let m = HeapMemory::made(card, vk::Place::SystemCached, ZERO_TILES * crate::tiles::TILE, true).map_err(|e| e.message())?;
            let _ = m.address();
            Ok(m)
        })
        .clone()
        .map_err(|e| Error::new(E_OUTOFMEMORY, format!("the card's zero tiles: {e}")))?;
    if types & (1 << z.ty) == 0 {
        return Err(Error::new(E_INVALIDARG, format!("the card's zero tiles are of a memory type (number {}) a reserved buffer's tiles may not be in (they may be in {types:#x})", z.ty)));
    }
    Ok(z)
}

/// Writes that landed in the zero tiles (`zero_tiles`), looked for at most once a second and
/// said at each new finding: Direct3D would have dropped them.
fn zero_kept(z: &HeapMemory) {
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    static FOUND: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    {
        let mut l = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if l.is_some_and(|t| t.elapsed().as_secs() < 1) {
            return;
        }
        *l = Some(std::time::Instant::now());
    }
    let Ok(at) = z.address() else { return };
    let words = unsafe { std::slice::from_raw_parts(at as *const u64, (z.size / 8) as usize) };
    if let Some(i) = words.iter().position(|&w| w != 0) {
        let n = FOUND.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        eprintln!("facade: a write into an unmapped tile of a reserved buffer (found {n} times): the zero tiles hold {:#x} at byte {:#x}; Direct3D drops such writes, here later reads of unmapped tiles see them (they are zeroed again)", words[i], i * 8);
        // Zeroed again, so later reads of unmapped tiles read zeros once more.
        unsafe { std::ptr::write_bytes(at as *mut u8, 0, z.size as usize) };
    }
}

/// The binds one UpdateTileMappings makes on one resource, ready for the queue's thread.
pub(crate) struct Binds {
    buffer: raw::Buffer,
    image: raw::Image,
    /// Byte ranges (a buffer's, or a texture's mip tail) and blocks of a texture's levels.
    bytes: Vec<raw::SparseMemoryBind>,
    blocks: Vec<raw::SparseImageMemoryBind>,
}
// The handles are Vulkan's; they are only read on the queue's thread.
unsafe impl Send for Binds {}

impl Binds {
    /// A buffer's binds given to the card after `lists` in one step, `fence` signalled once
    /// they are made (`vk::Card::bind_sparse_after`).
    pub(crate) fn run_after(&self, card: &vk::Card, lists: &[raw::CommandBuffer], fence: raw::Fence) -> std::result::Result<(), String> {
        card.bind_sparse_after(lists, &[raw::SparseBufferMemoryBindInfo::default().buffer(self.buffer).binds(&self.bytes)], &[], &[], fence)
    }

    /// The binds given to the card (`vk::Card::bind_sparse`, in the queue's order).
    pub(crate) fn run(&self, card: &vk::Card) -> std::result::Result<(), String> {
        if self.bytes.is_empty() && self.blocks.is_empty() {
            return Ok(());
        }
        if self.buffer != raw::Buffer::null() {
            return card.bind_sparse(&[raw::SparseBufferMemoryBindInfo::default().buffer(self.buffer).binds(&self.bytes)], &[], &[]);
        }
        let opaque = [raw::SparseImageOpaqueMemoryBindInfo::default().image(self.image).binds(&self.bytes)];
        let blocks = [raw::SparseImageMemoryBindInfo::default().image(self.image).binds(&self.blocks)];
        card.bind_sparse(&[], if self.bytes.is_empty() { &[] } else { &opaque }, if self.blocks.is_empty() { &[] } else { &blocks })
    }
}

impl Sparse {
    fn new(tiling: crate::tiles::Tiling, needs: raw::MemoryRequirements) -> Result<Sparse> {
        if crate::tiles::TILE % needs.alignment.max(1) != 0 {
            return Err(Error::new(E_INVALIDARG, format!("the card's sparse memory line of {:#x} bytes is not a 64 KiB tile's", needs.alignment)));
        }
        Ok(Sparse { tiling, types: needs.memory_type_bits, line: needs.alignment.max(1), held: Mutex::new(Default::default()), zero: None })
    }

    /// Every tile of a reserved buffer bound to the card's zero tiles (`zero_tiles`), as it is
    /// made: what Direct3D reads at its tiles before any is mapped.
    fn zeroed(self, card: &Arc<vk::Card>, buffer: raw::Buffer) -> Result<Sparse> {
        self.zeroed_resource(card, buffer, raw::Image::null(), raw::ImageAspectFlags::empty())
    }

    fn zeroed_resource(mut self, card: &Arc<vk::Card>, buffer: raw::Buffer, image: raw::Image, aspects: raw::ImageAspectFlags) -> Result<Sparse> {
        self.zero = Some(zero_tiles(card, self.types)?);
        let all: Vec<(u32, Option<(Arc<HeapMemory>, u64)>)> = (0..self.tiling.total).map(|t| (t, None)).collect();
        self.binds(buffer, image, aspects, &all)?.run(card).map_err(failed)?;
        Ok(self)
    }

    /// Tiles mapped: each tile to a heap's memory at a byte offset, or unmapped (None). The
    /// Vulkan binds for them, contiguous byte ranges merged; the memory of each mapped tile is
    /// held from now on, and let go when it is unmapped. E_INVALIDARG for a tile past the
    /// resource, memory of a type its tiles may not be in, or an offset off the line or past
    /// the heap's end; nothing is mapped then.
    pub(crate) fn binds(&self, buffer: raw::Buffer, image: raw::Image, aspects: raw::ImageAspectFlags, tiles: &[(u32, Option<(Arc<HeapMemory>, u64)>)]) -> Result<Binds> {
        use crate::tiles::{Place, TILE};
        let mut out = Binds { buffer, image, bytes: Vec::new(), blocks: Vec::new() };
        for (t, to) in tiles {
            let Some(place) = self.tiling.place(*t) else { return Err(Error::new(E_INVALIDARG, format!("UpdateTileMappings: tile {t} is past the resource's {} tiles", self.tiling.total))) };
            let (memory, offset) = match to {
                Some((m, o)) => {
                    if self.types & (1 << m.ty) == 0 {
                        return Err(Error::new(E_INVALIDARG, format!("UpdateTileMappings: the heap's memory is of a type (number {}) the resource's tiles may not be in (they may be in {:#x})", m.ty, self.types)));
                    }
                    if o % self.line != 0 || o + TILE > m.size {
                        return Err(Error::new(E_INVALIDARG, format!("UpdateTileMappings: a tile at heap offset {o:#x} is off the {:#x} line or past the heap's {:#x} bytes", self.line, m.size)));
                    }
                    (m.memory, *o)
                }
                // Unmapped: a buffer's tile on the zero tiles (`zero_tiles`), by its place in
                // the buffer; a texture's unbound.
                None => match (&self.zero, place) {
                    (Some(z), Place::Bytes { offset: at, .. }) => (z.memory, at / TILE % ZERO_TILES * TILE),
                    _ => (raw::DeviceMemory::null(), 0),
                },
            };
            match place {
                Place::Bytes { offset: at, size } => match out.bytes.last_mut() {
                    // Contiguous with the last range, in the resource and in the same memory: one bind.
                    Some(b) if b.resource_offset + b.size == at && b.memory == memory && (memory == raw::DeviceMemory::null() || b.memory_offset + b.size == offset) => b.size += size,
                    _ => out.bytes.push(raw::SparseMemoryBind { resource_offset: at, size, memory, memory_offset: offset, flags: raw::SparseMemoryBindFlags::empty() }),
                },
                Place::Block { level, offset: (x, y, z), extent: (w, h, d) } => out.blocks.push(raw::SparseImageMemoryBind {
                    subresource: raw::ImageSubresource { aspect_mask: aspects, mip_level: level, array_layer: 0 },
                    offset: raw::Offset3D { x: x as i32, y: y as i32, z: z as i32 },
                    extent: raw::Extent3D { width: w, height: h, depth: d },
                    memory,
                    memory_offset: offset,
                    flags: raw::SparseMemoryBindFlags::empty(),
                }),
            }
        }
        if let Some(z) = &self.zero {
            zero_kept(z);
        }
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        for (t, to) in tiles {
            let old = match to {
                Some((m, _)) => held.insert(*t, m.clone()),
                None => held.remove(t),
            };
            if old.is_some_and(|o| Arc::strong_count(&o) == 1) {
                TILE_MEMORY_LAST_HELD.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }
        Ok(out)
    }

    /// Of a buffer's bytes `[at, at + len)`, the runs on mapped tiles (as mapped now): where a
    /// copy into the buffer may write. Direct3D drops a write into an unmapped tile; here such a
    /// tile is bound to the shared zero tiles (`zero_tiles`), so the copy engine is given only
    /// the mapped runs. A texture's (or a buffer with no zero tiles): the whole range.
    pub(crate) fn mapped_runs(&self, at: u64, len: u64) -> Vec<(u64, u64)> {
        use crate::tiles::TILE;
        if self.zero.is_none() {
            return vec![(at, len)];
        }
        let held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        let mut runs: Vec<(u64, u64)> = Vec::new();
        let end = at + len;
        let mut x = at;
        while x < end {
            let t = x / TILE;
            let stop = ((t + 1) * TILE).min(end);
            if held.contains_key(&(t as u32)) {
                match runs.last_mut() {
                    Some(r) if r.0 + r.1 == x => r.1 += stop - x,
                    _ => runs.push((x, stop - x)),
                }
            }
            x = stop;
        }
        runs
    }

    /// Diagnostics: the first `most` tiles mapped now, with their heap memory's handle.
    pub(crate) fn mapped_tiles(&self, most: usize) -> Vec<(u32, String)> {
        use raw::Handle;
        let held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        let mut v: Vec<(u32, String)> = held.iter().map(|(t, m)| (*t, format!("memory {:#x} of {:#x} bytes, type {}, {}", m.memory.as_raw(), m.size, m.ty, match m.origin { Origin::Made { visible } => format!("made (processor-visible {visible})"), Origin::Address(a) => format!("the process's memory at {a:#x} ({:?})", m.import), Origin::Section(a) => format!("a section's view at {a:#x} ({:?})", m.import) }))).collect();
        v.sort();
        v.truncate(most);
        v
    }

    /// How many tiles are mapped now.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn mapped(&self) -> usize {
        self.held.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}

impl Buffer {
    /// A buffer of `width` bytes at `offset` of `memory`. E_INVALIDARG when it does not fit
    /// there: past the heap's end, off the line the card needs, or in memory of a type the
    /// card does not put buffers in.
    pub(crate) fn placed(memory: &Arc<HeapMemory>, offset: u64, width: u64) -> Result<Buffer> {
        let card = memory.card();
        let (buffer, needs) = card.buffer(width, memory.import).map_err(failed)?;
        let fits = if offset % needs.alignment != 0 {
            Err(format!("a buffer at offset {offset:#x} is off the {:#x} line the card needs", needs.alignment))
        } else if offset + needs.size > memory.size {
            Err(format!("a buffer of {:#x} bytes at offset {offset:#x} runs past the heap's {:#x}", needs.size, memory.size))
        } else if needs.memory_type_bits & (1 << memory.ty) == 0 {
            Err("the heap's memory is of a type the card puts no buffer in".to_string())
        } else {
            Ok(())
        };
        let bound = fits.map_err(|e| Error::new(E_INVALIDARG, e)).and_then(|()| unsafe { card.device.bind_buffer_memory(buffer, memory.memory, offset) }.map_err(|e| failed(format!("vk: a buffer's place in memory: {e:?}"))));
        if let Err(e) = bound {
            unsafe { card.destroy_buffer(buffer) };
            return Err(e);
        }
        let gpu = card.address(buffer);
        if gpu != 0 {
            addresses().write().entry(gpu).or_default().push((gpu + width, buffer, Arc::downgrade(memory), offset));
            made_by(buffer, width);
        }
        Ok(Buffer { card: card.clone(), memory: Some(memory.clone()), offset, buffer, gpu, sparse: None, made: memory.made })
    }

    /// A reserved buffer of `width` bytes: no memory until its tiles are mapped
    /// (UpdateTileMappings), its card address its own. E_NOTIMPL by name where the card binds
    /// no sparse memory.
    pub(crate) fn reserved(card: &Arc<vk::Card>, width: u64) -> Result<Buffer> {
        if !card.sparse() {
            return Err(Error::not_yet("a reserved buffer on a card that binds no sparse memory"));
        }
        let (buffer, needs) = card.sparse_buffer(width).map_err(failed)?;
        let sparse = match Sparse::new(crate::tiles::Tiling::of_buffer(needs.size), needs).and_then(|s| s.zeroed(card, buffer)) {
            Ok(s) => s,
            Err(e) => {
                unsafe { card.destroy_buffer(buffer) };
                return Err(e);
            }
        };
        let gpu = card.address(buffer);
        if gpu != 0 {
            addresses().write().entry(gpu).or_default().push((gpu + width, buffer, std::sync::Weak::new(), 0));
        }
        Ok(Buffer { card: card.clone(), memory: None, offset: 0, buffer, gpu, sparse: Some(sparse), made: card.addresses_made() })
    }

    /// A reserved buffer's tiles (None: a buffer in a heap).
    pub(crate) fn sparse(&self) -> Option<&Sparse> {
        self.sparse.as_ref()
    }

    /// The card it is on.
    pub(crate) fn card(&self) -> &Arc<vk::Card> {
        &self.card
    }

    /// A buffer of `width` bytes in memory of its own of kind `place`, zeroed: a committed resource's.
    pub(crate) fn committed(card: &Arc<vk::Card>, place: vk::Place, width: u64) -> Result<Buffer> {
        // What the card needs for such a buffer, asked of one that is then let go.
        let (probe, needs) = card.buffer(width, vk::Import::No).map_err(failed)?;
        unsafe { card.destroy_buffer(probe) };
        Self::placed(&HeapMemory::made(card, place, needs.size, true)?, 0, width)
    }

    /// The processor address of the buffer's first byte (its heap's mapping, made at the
    /// first ask, plus its offset).
    pub(crate) fn address(&self) -> Result<usize> {
        let Some(memory) = &self.memory else { return Err(Error::new(E_INVALIDARG, "a reserved buffer has no memory of its own for the processor to reach")) };
        Ok(memory.address()? + self.offset as usize)
    }

    pub(crate) fn gpu(&self) -> u64 {
        self.gpu
    }

    /// Whether its memory is the card's own (None: a reserved buffer, its tiles anywhere).
    pub(crate) fn on_card(&self) -> Option<bool> {
        self.memory.as_ref().map(|m| m.card.type_is(m.ty).0)
    }

    /// The Vulkan buffer, for what records commands on it.
    #[cfg_attr(not(test), allow(dead_code))]
    /// See `made`: a descriptor of the buffer is settled to it (`vk::Card::settle_addresses_to`).
    pub(crate) fn address_made(&self) -> u64 {
        self.made
    }

    pub(crate) fn raw(&self) -> raw::Buffer {
        self.buffer
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        if self.gpu != 0 {
            let mut a = addresses().write();
            if let Some(list) = a.get_mut(&self.gpu) {
                if let Some(b) = list.iter().find(|b| b.1 == self.buffer) {
                    gone(self.gpu, b.0, self.buffer);
                }
                list.retain(|b| b.1 != self.buffer);
                if list.is_empty() {
                    a.remove(&self.gpu);
                }
            }
        }
        // Its views go with it (`crate::views`), then the buffer, before its memory can (the
        // field after it holds the memory).
        crate::views::forget_buffer(&self.card, self.buffer);
        unsafe { self.card.destroy_buffer(self.buffer) };
    }
}

/// Every live buffer with a card address, by its first address: (one past its last byte, the
/// buffer). Buffers placed over the same bytes share an address, so a start may hold several.
/// Each with its memory and its offset there (for `bytes_at`).
pub(crate) type Placed = (u64, raw::Buffer, std::sync::Weak<HeapMemory>, u64);
fn addresses() -> &'static host::ReadMostly<std::collections::BTreeMap<u64, Vec<Placed>>> {
    // Read at every root view, vertex and index buffer of every list, on many threads at once.
    static A: host::ReadMostly<std::collections::BTreeMap<u64, Vec<Placed>>> = host::ReadMostly::new(std::collections::BTreeMap::new());
    &A
}

/// The card address ranges of the buffers given back most recently (at most `GONE` of them),
/// each with when: what a card fault at an address no live buffer holds is matched against.
const GONE: usize = 1 << 16;
fn gone_list() -> &'static Mutex<std::collections::VecDeque<(u64, u64, std::time::Instant)>> {
    static G: OnceLock<Mutex<std::collections::VecDeque<(u64, u64, std::time::Instant)>>> = OnceLock::new();
    G.get_or_init(Default::default)
}
fn gone(start: u64, end: u64, buffer: raw::Buffer) {
    use raw::Handle;
    let by = MADE_BY.lock().unwrap_or_else(|e| e.into_inner()).remove(&buffer.as_raw());
    let mut g = gone_list().lock().unwrap_or_else(|e| e.into_inner());
    if g.len() == GONE {
        g.pop_front();
    }
    g.push_back((start, end, std::time::Instant::now()));
    if let Some(by) = by {
        let mut w = GONE_BY.lock().unwrap_or_else(|e| e.into_inner());
        if w.len() == 64 {
            w.pop_front();
        }
        w.push_back((start, end, by));
    }
}

/// Buffers of 16 MiB or more: who made them (the thread, the size, when, for a fault
/// report that finds one gone where the card read), by handle while they live, then the last 64 gone.
static MADE_BY: Mutex<std::collections::BTreeMap<u64, String>> = Mutex::new(std::collections::BTreeMap::new());
static START: OnceLock<std::time::Instant> = OnceLock::new();
static GONE_BY: Mutex<std::collections::VecDeque<(u64, u64, String)>> = Mutex::new(std::collections::VecDeque::new());

fn made_by(buffer: raw::Buffer, width: u64) {
    use raw::Handle;
    if width < 16 << 20 {
        return;
    }
    // The thread that made it and when (a backtrace would map the program's debug sections).
    let callers = format!("thread {:?}, {width:#x} bytes, {:.1} s into the run", std::thread::current().name().unwrap_or("of the game"), START.get_or_init(std::time::Instant::now).elapsed().as_secs_f64());
    MADE_BY.lock().unwrap_or_else(|e| e.into_inner()).insert(buffer.as_raw(), callers);
}

/// What holds a card address, in words, for a fault report: the live buffers over it, else
/// the nearest live buffers on either side and the buffers given back most recently that held it.
pub(crate) fn holder_of(address: u64) -> String {
    let a = addresses().read();
    let g = gone_list().lock().unwrap_or_else(|e| e.into_inner());
    holder_in(address, &a, &g)
}

/// `holder_of` over the live buffers `a` and those given back `g`.
pub(crate) fn holder_in(address: u64, a: &std::collections::BTreeMap<u64, Vec<Placed>>, g: &std::collections::VecDeque<(u64, u64, std::time::Instant)>) -> String {
    let over: Vec<String> = a.range(..=address).rev().flat_map(|(&start, list)| list.iter().filter(|b| b.0 > address).map(move |b| format!("{start:#x}..{:#x} ({} bytes, the address at +{:#x})", b.0, b.0 - start, address - start))).take(4).collect();
    if !over.is_empty() {
        return format!("{address:#x} is in the live buffer(s) {}", over.join(", "));
    }
    let below = a.range(..=address).next_back().and_then(|(&start, list)| list.iter().map(|b| b.0).max().map(|end| format!("{start:#x}..{end:#x}, the address {:#x} bytes past its end", address - end)));
    let above = a.range(address + 1..).next().map(|(&start, _)| format!("from {start:#x}, {:#x} bytes above", start - address));
    let by = GONE_BY.lock().unwrap_or_else(|e| e.into_inner());
    let freed: Vec<String> = g.iter().rev().filter(|(s, e, _)| (*s..*e).contains(&address)).take(4).map(|(s, e, at)| {
        let who = by.iter().rev().find(|w| w.0 == *s && w.1 == *e).map_or(String::new(), |w| format!(" (made by {})", w.2));
        format!("{s:#x}..{e:#x} given back {:.3} s ago{who}", at.elapsed().as_secs_f64())
    }).collect();
    format!(
        "{address:#x} is in no live buffer (nearest below: {}; nearest above: {}); of the last {} buffers given back, {}",
        below.unwrap_or_else(|| "none".into()),
        above.unwrap_or_else(|| "none".into()),
        g.len(),
        if freed.is_empty() { "none held it".to_string() } else { format!("these held it: {}", freed.join(", ")) }
    )
}

/// Diagnostics (`ONYX_FACADE_TRACE`): up to `n` bytes at a card address as the processor sees
/// them, where the buffer's memory has a processor mapping already (none is made for this).
pub(crate) fn bytes_at(address: u64, n: usize) -> Option<Vec<u8>> {
    let a = addresses().read();
    let (&start, list) = a.range(..=address).next_back()?;
    let (end, _, memory, offset) = list.iter().find(|b| b.0 > address)?;
    let memory = memory.upgrade()?;
    let base = match memory.origin {
        Origin::Address(at) | Origin::Section(at) => at,
        Origin::Made { .. } => match *memory.mapped.lock().unwrap_or_else(|e| e.into_inner()) {
            Mapped::Held(at) | Mapped::Driver(at) => at,
            Mapped::No => return None,
        },
    };
    let at = base + *offset as usize + (address - start) as usize;
    let n = n.min((end - address) as usize);
    Some(unsafe { std::slice::from_raw_parts(at as *const u8, n) }.to_vec())
}

/// The buffer a card address is in, as Vulkan names a place in one: (the buffer, the offset
/// of the address in it, the bytes from there to the buffer's end). What Direct3D gives as an
/// address alone (a root view, a constant-buffer view, a vertex or index buffer, an indirect
/// argument) is given to Vulkan so. None for an address no live buffer holds. Where buffers
/// overlap (placed over the same memory), the one that starts last before the address and
/// still holds it.
pub(crate) fn buffer_at(address: u64) -> Option<(raw::Buffer, u64, u64)> {
    let a = addresses().read();
    for (&start, list) in a.range(..=address).rev().take(64) {
        if let Some((end, b, _, _)) = list.iter().filter(|b| b.0 > address).max_by_key(|b| b.0) {
            return Some((*b, address - start, end - address));
        }
    }
    None
}

/// Diagnostics (a loss's census): every live buffer's card range, by its handle.
pub(crate) fn buffer_ranges() -> std::collections::HashMap<u64, (u64, u64)> {
    use raw::Handle;
    let a = addresses().read();
    a.iter().flat_map(|(&start, list)| list.iter().map(move |b| (b.1.as_raw(), (start, b.0)))).collect()
}

/// The card address of a live buffer's first byte (a diagnostic's: every buffer is looked at).
pub(crate) fn address_of(buffer: raw::Buffer) -> Option<u64> {
    let a = addresses().read();
    a.iter().find(|(_, list)| list.iter().any(|b| b.1 == buffer)).map(|(&start, _)| start)
}

/// What the card needs to hold a buffer of `width` bytes: (bytes, line), each at least
/// Direct3D's own 64 KiB line, which is what Direct3D itself answers for a buffer.
pub(crate) fn buffer_needs(card: &vk::Card, width: u64) -> Result<(u64, u64)> {
    let (probe, needs) = card.buffer(width, vk::Import::No).map_err(failed)?;
    unsafe { card.destroy_buffer(probe) };
    Ok((needs.size.max(width).next_multiple_of(LINE), needs.alignment.max(LINE)))
}

/// A texture on the card: a Vulkan picture bound at an offset of a heap's memory.
///
/// Its Vulkan format is the table's for its DXGI format (`formats::image_format`). Its uses
/// are what its Direct3D flags allow: copies always; sampling unless the flags deny it (and
/// where the card samples the format); a colour target, a depth-stencil target, storage
/// (unordered access) by their flags. A typeless format, or a list of castable formats, makes
/// the picture one whose views may be of another format of the same texel size (Vulkan's
/// mutable format, with the castable formats as its list of view formats); a depth picture
/// is never so, as Vulkan views one in its own format only.
pub(crate) struct Texture {
    card: Arc<vk::Card>,
    /// The heap's memory (None: a reserved texture, `sparse`). Held for the picture's life.
    #[allow(dead_code)]
    memory: Option<Arc<HeapMemory>>,
    sparse: Option<Sparse>,
    image: raw::Image,
    format: raw::Format,
    aspects: raw::ImageAspectFlags,
    /// The description with its level count filled in.
    desc: crate::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DESC,
    /// The number of the submission that takes it from Vulkan's undefined layout to its first
    /// one (`work::Engine`); 0 until that is recorded, u64::MAX when there is none to make.
    started: std::sync::atomic::AtomicU64,
    /// The count of card address ranges made when the range it is in was made: its memory's,
    /// or its own for a reserved texture (`HeapMemory::made`).
    made: u64,
    /// Its views may be of another format than its own (Vulkan's mutable format).
    mutable: bool,
    /// It may be viewed as R64_UINT (a 64-bit integer picture programs write: `picture`).
    r64: bool,
}

impl Texture {
    /// The Vulkan picture a description asks for, made and not yet bound to memory.
    /// E_INVALIDARG, with the reason, for a description that is no texture Direct3D makes, a
    /// format not in the table, or a picture the card does not make (its format with these
    /// uses, its size, its sample count).
    fn picture(card: &vk::Card, desc: &crate::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DESC, castable: &[crate::Win32::Graphics::Dxgi::Common::DXGI_FORMAT]) -> Result<(raw::Image, raw::Format, bool, bool)> {
        Self::picture_of(card, desc, castable, false)
    }

    /// `picture`, of a sparse picture (memory bound block by block) when `sparse`.
    fn picture_of(card: &vk::Card, desc: &crate::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DESC, castable: &[crate::Win32::Graphics::Dxgi::Common::DXGI_FORMAT], sparse: bool) -> Result<(raw::Image, raw::Format, bool, bool)> {
        use crate::Win32::Graphics::Direct3D12::*;
        use raw::ImageUsageFlags as U;
        let no = |why: String| Error::new(E_INVALIDARG, why);
        let d = crate::formats::resolved(desc);
        let ty = match d.Dimension {
            D3D12_RESOURCE_DIMENSION_TEXTURE1D => raw::ImageType::TYPE_1D,
            D3D12_RESOURCE_DIMENSION_TEXTURE2D => raw::ImageType::TYPE_2D,
            D3D12_RESOURCE_DIMENSION_TEXTURE3D => raw::ImageType::TYPE_3D,
            other => return Err(no(format!("resource dimension {} is no texture's", other.0))),
        };
        let three = ty == raw::ImageType::TYPE_3D;
        if d.Width == 0 || d.Width > u32::MAX as u64 || d.Height == 0 || d.DepthOrArraySize == 0 || (ty == raw::ImageType::TYPE_1D && d.Height != 1) || ![D3D12_TEXTURE_LAYOUT_UNKNOWN, D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE].contains(&d.Layout) {
            return Err(no(format!("not a texture's description as Direct3D asks it: {d:?}")));
        }
        let info = crate::formats::info(d.Format).ok_or_else(|| no(format!("DXGI format {} is not in the table of formats written over Vulkan", d.Format.0)))?;
        let format = crate::formats::image_format(d.Format, d.Flags).expect("a format in the table has a picture format");
        let aspects = crate::formats::aspects(format);
        let depth = aspects != raw::ImageAspectFlags::COLOR;
        let samples = match d.SampleDesc.Count {
            1 => raw::SampleCountFlags::TYPE_1,
            2 => raw::SampleCountFlags::TYPE_2,
            4 => raw::SampleCountFlags::TYPE_4,
            8 => raw::SampleCountFlags::TYPE_8,
            16 => raw::SampleCountFlags::TYPE_16,
            n => return Err(no(format!("{n} samples a texel is no count Direct3D has"))),
        };
        let mut usage = U::TRANSFER_SRC | U::TRANSFER_DST;
        if !d.Flags.contains(D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE) && card.format_properties(format).optimal_tiling_features.contains(raw::FormatFeatureFlags::SAMPLED_IMAGE) {
            usage |= U::SAMPLED;
        }
        if d.Flags.contains(D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET) {
            usage |= U::COLOR_ATTACHMENT;
        }
        if d.Flags.contains(D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL) {
            usage |= U::DEPTH_STENCIL_ATTACHMENT;
        }
        if d.Flags.contains(D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS) {
            usage |= U::STORAGE;
        }
        if depth && usage.intersects(U::COLOR_ATTACHMENT | U::STORAGE) || !depth && usage.contains(U::DEPTH_STENCIL_ATTACHMENT) {
            return Err(no(format!("DXGI format {} cannot be used as its flags {:#x} ask", d.Format.0, d.Flags.0)));
        }
        // The formats its views may have: any of its texel size for a typeless one (no list),
        // its own and the castable ones for a list. A depth picture is viewed as itself only.
        let mut views = vec![format];
        for c in castable {
            let v = crate::formats::info(*c).ok_or_else(|| no(format!("castable DXGI format {} is not in the table of formats written over Vulkan", c.0)))?;
            if (v.bytes, v.block) != (info.bytes, info.block) {
                return Err(no(format!("DXGI format {} cannot be cast to {}: their texels differ in size", d.Format.0, c.0)));
            }
            if !views.contains(&v.vk) {
                views.push(v.vk);
            }
        }
        // A 64-bit two-channel integer picture that programs may write: viewable as R64_UINT
        // too, the form 64-bit texture atomics read it in (`crate::views`), where the card has
        // those atomics on such a picture.
        let r64 = info.family == 15 && d.Flags.contains(D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS) && card.enabled().image_int64_atomics && card.format_properties(raw::Format::R64_UINT).optimal_tiling_features.contains(raw::FormatFeatureFlags::STORAGE_IMAGE_ATOMIC);
        if r64 {
            // A list of view formats allows those only: a typeless picture's family is named.
            for f in [raw::Format::R32G32_SFLOAT, raw::Format::R32G32_UINT, raw::Format::R32G32_SINT, raw::Format::R64_UINT] {
                if !views.contains(&f) && (info.typeless || f == raw::Format::R64_UINT) {
                    views.push(f);
                }
            }
        }
        let mutable = !depth && (info.typeless || views.len() > 1);
        let mut flags = raw::ImageCreateFlags::empty();
        if mutable {
            // With the extended-usage flag a use need only be one some view format has (a
            // typeless picture written as storage through one of its family's formats).
            flags |= raw::ImageCreateFlags::MUTABLE_FORMAT | raw::ImageCreateFlags::EXTENDED_USAGE;
        }
        if ty == raw::ImageType::TYPE_2D && d.Width == d.Height as u64 && d.DepthOrArraySize >= 6 && d.SampleDesc.Count == 1 {
            flags |= raw::ImageCreateFlags::CUBE_COMPATIBLE;
        }
        if three && d.Flags.contains(D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET) {
            flags |= raw::ImageCreateFlags::TYPE_2D_ARRAY_COMPATIBLE;
        }
        if sparse {
            flags |= raw::ImageCreateFlags::SPARSE_BINDING | raw::ImageCreateFlags::SPARSE_RESIDENCY;
            if card.sparse_image_format(format, ty, samples, usage).is_empty() {
                return Err(no(format!("{} makes no sparse picture of {format:?} (DXGI format {}) with uses {usage:?}", card.name(), d.Format.0)));
            }
        }
        let extent = raw::Extent3D { width: d.Width as u32, height: d.Height, depth: if three { d.DepthOrArraySize as u32 } else { 1 } };
        let layers = if three { 1 } else { d.DepthOrArraySize as u32 };
        let Some(limits) = card.image_format_properties(format, ty, usage, flags) else {
            return Err(no(format!("{} makes no picture of {format:?} (DXGI format {}) with uses {usage:?} and flags {flags:?}", card.name(), d.Format.0)));
        };
        if extent.width > limits.max_extent.width || extent.height > limits.max_extent.height || extent.depth > limits.max_extent.depth || layers > limits.max_array_layers || d.MipLevels as u32 > limits.max_mip_levels.max(1) || !limits.sample_counts.contains(samples) {
            return Err(no(format!("{} makes no picture of {format:?} this large: {}x{}x{}, {layers} layers, {} levels, {} samples (its limits: {limits:?})", card.name(), extent.width, extent.height, extent.depth, d.MipLevels, d.SampleDesc.Count)));
        }
        let mut list = raw::ImageFormatListCreateInfo::default().view_formats(&views);
        let mut create = raw::ImageCreateInfo::default().flags(flags).image_type(ty).format(format).extent(extent).mip_levels(d.MipLevels as u32).array_layers(layers).samples(samples).tiling(raw::ImageTiling::OPTIMAL).usage(usage).sharing_mode(raw::SharingMode::EXCLUSIVE).initial_layout(raw::ImageLayout::UNDEFINED);
        if mutable && (!info.typeless || r64) && card.facts().api_version >= raw::API_VERSION_1_2 {
            create = create.push_next(&mut list);
        }
        let image = unsafe { card.device.create_image(&create, None) }.map_err(|e| failed(format!("vk: a picture: {e:?}")))?;
        vk::census::made(vk::census::Kind::Image, 1);
        if usage.contains(U::COLOR_ATTACHMENT) {
            // Diag (`ONYX_CARD_CENSUS`): colour targets the driver may not compress (Mesa's RADV
            // keeps no colour compression for a picture of many formats with no list of them).
            use crate::census as c;
            c::hit(&c::TARGETS);
            if mutable && (info.typeless && !r64 || card.facts().api_version < raw::API_VERSION_1_2) {
                c::hit(&c::TARGETS_NO_LIST);
            }
            if usage.contains(U::STORAGE) {
                c::hit(&c::TARGETS_STORAGE);
            }
        }
        if sparse {
            // A sparse picture is a card address range of its own, made now.
            card.address_made();
        }
        Ok((image, format, mutable, r64))
    }

    /// What the card needs to hold the described texture: (bytes, line), from
    /// vkGetImageMemoryRequirements on such a picture, as Direct3D rounds them: the line is
    /// Direct3D's 64 KiB at least (4 MiB for a multisampled texture, as Direct3D places
    /// those), and the bytes are whole lines. A description that asks the 4 KiB line
    /// (`Alignment` 4096) gets it only where Direct3D gives it: one sample, no target, and a
    /// picture the card itself holds in 64 KiB on a 4 KiB line; else E_INVALIDARG, which the
    /// caller answers as Direct3D does (it asks again with the default line).
    pub(crate) fn needs(card: &vk::Card, desc: &crate::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DESC, castable: &[crate::Win32::Graphics::Dxgi::Common::DXGI_FORMAT]) -> Result<(u64, u64)> {
        use crate::Win32::Graphics::Direct3D12::*;
        let (image, ..) = Self::picture(card, desc, castable)?;
        let needs = unsafe { card.device.get_image_memory_requirements(image) };
        unsafe { card.device.destroy_image(image, None) };
        vk::census::gone(vk::census::Kind::Image, 1);
        let many = desc.SampleDesc.Count > 1;
        let line = match desc.Alignment {
            0 => if many { 0x40_0000 } else { LINE },
            0x1000 if !many && (desc.Flags & (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL)).0 == 0 && needs.size <= LINE && needs.alignment <= 0x1000 => 0x1000,
            0x1_0000 if !many => LINE,
            0x1_0000 if many && needs.size <= 0x40_0000 => LINE,
            0x40_0000 if many => 0x40_0000,
            other => return Err(Error::new(E_INVALIDARG, format!("a texture on a {other:#x} line is none Direct3D places so"))),
        };
        let line = line.max(needs.alignment);
        Ok((needs.size.next_multiple_of(line), line))
    }

    /// The described texture at `offset` of `memory`. E_INVALIDARG when it does not fit
    /// there: past the heap's end, off the line the card needs, or in memory of a type the
    /// card does not put this picture in.
    pub(crate) fn placed(memory: &Arc<HeapMemory>, offset: u64, desc: &crate::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DESC, castable: &[crate::Win32::Graphics::Dxgi::Common::DXGI_FORMAT]) -> Result<Texture> {
        let card = memory.card();
        let (image, format, mutable, r64) = Self::picture(card, desc, castable)?;
        let needs = unsafe { card.device.get_image_memory_requirements(image) };
        let fits = if offset % needs.alignment != 0 {
            Err(format!("a texture at offset {offset:#x} is off the {:#x} line the card needs", needs.alignment))
        } else if offset + needs.size > memory.size {
            Err(format!("a texture of {:#x} bytes at offset {offset:#x} runs past the heap's {:#x}", needs.size, memory.size))
        } else if needs.memory_type_bits & (1 << memory.ty) == 0 {
            Err(format!("the heap's memory is of a type (number {}) the card does not put this picture in (it allows {:#x})", memory.ty, needs.memory_type_bits))
        } else {
            Ok(())
        };
        let bound = fits.map_err(|e| Error::new(E_INVALIDARG, e)).and_then(|()| unsafe { card.device.bind_image_memory(image, memory.memory, offset) }.map_err(|e| failed(format!("vk: a picture's place in memory: {e:?}"))));
        if let Err(e) = bound {
            unsafe { card.device.destroy_image(image, None) };
            vk::census::gone(vk::census::Kind::Image, 1);
            return Err(e);
        }
        placed_check(memory, offset, needs.size, image, desc);
        zero_new_target(memory, offset, needs.size, desc);
        Ok(Texture { card: card.clone(), memory: Some(memory.clone()), sparse: None, image, format, aspects: crate::formats::aspects(format), desc: crate::formats::resolved(desc), started: std::sync::atomic::AtomicU64::new(0), mutable, r64, made: memory.made })
    }

    /// A reserved texture: a sparse picture with no memory until its tiles are mapped
    /// (UpdateTileMappings). Written for one array slice whose sparse block is one 64 KiB
    /// tile and whose card layout has no metadata plane; anything else is E_NOTIMPL by name.
    /// E_INVALIDARG as `placed` for a description the card cannot make.
    pub(crate) fn reserved(card: &Arc<vk::Card>, desc: &crate::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DESC, castable: &[crate::Win32::Graphics::Dxgi::Common::DXGI_FORMAT]) -> Result<Texture> {
        use crate::Win32::Graphics::Direct3D12::*;
        if !card.sparse() {
            return Err(Error::not_yet("a reserved texture on a card that binds no sparse memory"));
        }
        let d = crate::formats::resolved(desc);
        let three = d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D;
        if !three && d.DepthOrArraySize != 1 {
            return Err(Error::not_yet("a reserved texture of more than one array slice"));
        }
        if d.SampleDesc.Count != 1 {
            return Err(Error::not_yet("a reserved multisampled texture"));
        }
        let (image, format, mutable, r64) = Self::picture_of(card, desc, castable, true)?;
        let aspects = crate::formats::aspects(format);
        let made = (|| {
            let (needs, sparse) = card.sparse_image_needs(image);
            if sparse.iter().any(|r| r.format_properties.aspect_mask.contains(raw::ImageAspectFlags::METADATA)) {
                return Err(Error::not_yet("a reserved texture whose card layout has a metadata plane"));
            }
            let Some(r) = sparse.iter().find(|r| r.format_properties.aspect_mask.intersects(aspects)) else {
                return Err(Error::new(E_INVALIDARG, format!("the card gives no sparse layout of the picture's planes {aspects:?}")));
            };
            if sparse.len() != 1 {
                return Err(Error::not_yet("a reserved texture of more than one plane"));
            }
            if r.format_properties.flags.contains(raw::SparseImageFormatFlags::NONSTANDARD_BLOCK_SIZE) {
                return Err(Error::not_yet("a reserved texture whose sparse block is not the standard one"));
            }
            let info = crate::formats::info(d.Format).expect("a picture's format is in the table");
            let g = r.format_properties.image_granularity;
            let extent = (d.Width as u32, d.Height, if three { d.DepthOrArraySize as u32 } else { 1 });
            let tiling = crate::tiles::Tiling::of_texture(extent, d.MipLevels as u32, (g.width, g.height, g.depth), info.block, info.bytes, r.image_mip_tail_first_lod, r.image_mip_tail_size, r.image_mip_tail_offset).map_err(|e| Error::new(E_INVALIDARG, e))?;
            Sparse::new(tiling, needs)
        })();
        let sparse = match made {
            Ok(s) => s,
            Err(e) => {
                unsafe { card.device.destroy_image(image, None) };
                vk::census::gone(vk::census::Kind::Image, 1);
                return Err(e);
            }
        };
        Ok(Texture { card: card.clone(), memory: None, sparse: Some(sparse), image, format, aspects, desc: d, started: std::sync::atomic::AtomicU64::new(0), mutable, r64, made: card.addresses_made() })
    }

    /// A reserved texture's tiles (None: a texture in a heap).
    pub(crate) fn sparse(&self) -> Option<&Sparse> {
        self.sparse.as_ref()
    }

    /// The described texture in memory of its own of kind `place`: a committed resource's.
    /// The memory is not zeroed: a texture's first bytes are not defined in Vulkan whatever
    /// its memory held, and Direct3D asks a target to be cleared before it is read.
    pub(crate) fn committed(card: &Arc<vk::Card>, place: vk::Place, desc: &crate::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DESC, castable: &[crate::Win32::Graphics::Dxgi::Common::DXGI_FORMAT]) -> Result<Texture> {
        let (probe, ..) = Self::picture(card, desc, castable)?;
        let needs = unsafe { card.device.get_image_memory_requirements(probe) };
        unsafe { card.device.destroy_image(probe, None) };
        vk::census::gone(vk::census::Kind::Image, 1);
        Self::placed(&HeapMemory::made(card, place, needs.size, false)?, 0, desc, castable)
    }

    /// See `made`: a descriptor of the texture is settled to it (`vk::Card::settle_addresses_to`).
    pub(crate) fn address_made(&self) -> u64 {
        self.made
    }

    pub(crate) fn image(&self) -> raw::Image {
        self.image
    }
    /// The Vulkan format the picture was made as.
    pub(crate) fn format(&self) -> raw::Format {
        self.format
    }
    /// All its planes.
    pub(crate) fn aspects(&self) -> raw::ImageAspectFlags {
        self.aspects
    }
    /// Its description, the level count filled in.
    pub(crate) fn desc(&self) -> &crate::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DESC {
        &self.desc
    }
    /// Levels and array layers.
    pub(crate) fn counts(&self) -> (u32, u32) {
        (self.desc.MipLevels as u32, crate::formats::layers_planes(&self.desc).0)
    }
    /// The size of one level in texels.
    pub(crate) fn extent(&self, level: u32) -> raw::Extent3D {
        let three = self.desc.Dimension == crate::Win32::Graphics::Direct3D12::D3D12_RESOURCE_DIMENSION_TEXTURE3D;
        raw::Extent3D { width: ((self.desc.Width >> level) as u32).max(1), height: (self.desc.Height >> level).max(1), depth: if three { (self.desc.DepthOrArraySize as u32 >> level).max(1) } else { 1 } }
    }
    /// The plane of a format's aspects that Direct3D numbers `plane` (0: colour or depth; 1: stencil).
    pub(crate) fn plane(&self, plane: u32) -> Option<raw::ImageAspectFlags> {
        match (self.aspects, plane) {
            (a, 0) if a.contains(raw::ImageAspectFlags::DEPTH) => Some(raw::ImageAspectFlags::DEPTH),
            (a, 1) if a.contains(raw::ImageAspectFlags::DEPTH | raw::ImageAspectFlags::STENCIL) => Some(raw::ImageAspectFlags::STENCIL),
            (a, 0) => Some(a),
            _ => None,
        }
    }
    pub(crate) fn started(&self) -> &std::sync::atomic::AtomicU64 {
        &self.started
    }
    /// Whether its views may be of another format than its own.
    pub(crate) fn mutable(&self) -> bool {
        self.mutable
    }
    /// Whether it may be viewed as R64_UINT.
    pub(crate) fn r64(&self) -> bool {
        self.r64
    }
}

impl Drop for Texture {
    fn drop(&mut self) {
        // Its first layout's submission, if one is on its way, is done before the picture
        // goes; and one not yet recorded is taken off the list.
        crate::work::forget(self.image, self.started.load(std::sync::atomic::Ordering::Acquire));
        crate::views::forget_image(&self.card, self.image);
        if self.memory.is_some() {
            placed_gone(self.image);
        }
        unsafe { self.card.device.destroy_image(self.image, None) };
        vk::census::gone(vk::census::Kind::Image, 1);
    }
}
