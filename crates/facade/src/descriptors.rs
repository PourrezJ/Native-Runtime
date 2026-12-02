//! Descriptor heaps: a heap is a table of this crate's own, one record of 64 bytes a slot,
//! holding what the view or sampler written there describes (which resource, and Direct3D's
//! description of the view, as given). A handle is the address of its slot's record, as on
//! Windows a handle is an address in the driver's table; the step from one slot to the next
//! (GetDescriptorHandleIncrementSize) is the record's size for every kind of heap.
//!
//! A heap of a million slots is its records' memory and nothing else: the memory is asked
//! zeroed from the system, which gives pages only as they are written, and a zeroed record
//! is an empty slot. What reads a slot makes what it needs from the record: a clear needs the
//! picture and the view's range only; a draw reads a shader-visible heap through its Vulkan
//! descriptor set (`crate::views`: one set a shader-visible heap, made with it), into which
//! each record written or copied into the heap is written as the Vulkan descriptor it makes.
//! The records keep all that needs: the resource, the counter resource of an
//! unordered-access view, and the description in full.
//!
//! A record names its resource by a number that no other resource of the process ever has
//! (`Registered`), not by its address: Direct3D lets a view outlive its resource (it must
//! then not be used), and a number that is gone is found gone, where an address could be
//! another resource's by then.

use crate::object::{Kind, Object, Ref};
use crate::Win32::Graphics::Direct3D12::*;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, RwLock, Weak};

/// The size of a slot's record, and so the step between two handles.
pub(crate) const STEP: usize = 64;
/// The line a heap's records are allocated on (see `Slots::new`).
const LINE: usize = 16;

/// What a slot holds (0: nothing, an empty slot).
pub(crate) const RTV: u8 = 1;
pub(crate) const DSV: u8 = 2;
pub(crate) const SRV: u8 = 3;
pub(crate) const UAV: u8 = 4;
pub(crate) const CBV: u8 = 5;
pub(crate) const SAMPLER: u8 = 6;

/// One slot's record. A view: the resource's number, the counter resource's (an
/// unordered-access view's; 0: none), then the description's bytes (up to 40). A sampler:
/// its description's 52 bytes from the start of `data`. All zero: an empty slot.
#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Slot {
    pub kind: u8,
    /// A description was given (else the view is the resource's default one).
    pub described: u8,
    _pad: [u8; 2],
    data: [u8; 60],
}
const _: () = assert!(size_of::<Slot>() == STEP && size_of::<D3D12_SAMPLER_DESC>() <= 60 && size_of::<D3D12_SHADER_RESOURCE_VIEW_DESC>() <= 40 && size_of::<D3D12_UNORDERED_ACCESS_VIEW_DESC>() <= 40);

impl Slot {
    /// A view of `resource` (None: a null view) with `desc` as its description.
    fn view<T: Copy>(kind: u8, resource: Option<&ID3D12Resource>, counter: Option<&ID3D12Resource>, desc: Option<&T>) -> Slot {
        let mut s = Slot { kind, described: desc.is_some() as u8, _pad: [0; 2], data: [0; 60] };
        s.data[..8].copy_from_slice(&resource.map_or(0, |r| r.number()).to_le_bytes());
        s.data[8..16].copy_from_slice(&counter.map_or(0, |r| r.number()).to_le_bytes());
        if let Some(d) = desc {
            unsafe { std::ptr::copy_nonoverlapping(d as *const T as *const u8, s.data[16..].as_mut_ptr(), size_of::<T>()) };
        }
        s
    }
    /// The number of the resource a view is of (0: none).
    pub(crate) fn resource(&self) -> u64 {
        u64::from_le_bytes(self.data[..8].try_into().unwrap())
    }
    /// The number of an unordered-access view's counter resource (0: none).
    pub(crate) fn counter(&self) -> u64 {
        u64::from_le_bytes(self.data[8..16].try_into().unwrap())
    }
    /// A view's description, read as `T` (the caller knows the kind); None when none was given.
    pub(crate) fn desc<T: Copy>(&self) -> Option<T> {
        (self.described != 0).then(|| unsafe { std::ptr::read_unaligned(self.data[16..].as_ptr() as *const T) })
    }
    /// A sampler's description.
    pub(crate) fn sampler(&self) -> D3D12_SAMPLER_DESC {
        unsafe { std::ptr::read_unaligned(self.data.as_ptr() as *const D3D12_SAMPLER_DESC) }
    }
}

/// A heap's records: `count` slots of zeroed memory, known to the process's list of heaps
/// for as long as it lives; beside them, each slot's Vulkan descriptor once made (`Made`).
pub(crate) struct Slots {
    base: *mut Slot,
    count: usize,
    /// A shader-visible heap's Vulkan set (`crate::views::HeapSet`).
    set: Option<std::sync::Arc<crate::views::HeapSet>>,
    /// `count` cells of zeroed memory: the Vulkan descriptor each slot's record made.
    made: *mut Made,
}

/// The Vulkan descriptor a slot's record made, kept beside the record and carried with it by
/// copies, so that a view made once and copied many times (gfx's view cache, its mirror of the
/// game's table) is made into a Vulkan descriptor once, not at each copy into a shader-visible
/// heap (each such copy made it again: the resource looked up, its view found under a lock).
/// Word 0: the kind (0: none made, the cell's zeroed state) and the Vulkan descriptor type; the
/// rest the handles and range. Kept only for views of a resource by its number and samplers (a
/// constant-buffer view names an address, whose buffer may change, and is made at each copy);
/// a kept view is used only while its resource lives (its Vulkan views live as long), checked
/// at each use, else it is made as before (and what it cannot make said as before).
#[derive(Default)]
pub(crate) struct Made([AtomicU64; 4]);

impl Made {
    fn clear(&self) {
        self.0[0].store(0, Ordering::Release);
    }
    pub(crate) fn set(&self, d: &crate::views::Descriptor) {
        use crate::views::Descriptor as D;
        use vk::ash::vk::Handle;
        let (kind, ty, a, b, c) = match *d {
            D::Image(ty, v) => (1, ty, v.as_raw(), 0, 0),
            D::Buffer(ty, buffer, offset, range) => (2, ty, buffer.as_raw(), offset, range),
            D::Texel(ty, v, id) => (3, ty, v.as_raw(), id, 0),
            D::Sampler(s) => (4, vk::ash::vk::DescriptorType::SAMPLER, s.as_raw(), 0, 0),
            D::Null(ty) => (5, ty, 0, 0, 0),
        };
        self.0[0].store(0, Ordering::Release);
        self.0[1].store(a, Ordering::Relaxed);
        self.0[2].store(b, Ordering::Relaxed);
        self.0[3].store(c, Ordering::Relaxed);
        self.0[0].store(kind | (ty.as_raw() as u32 as u64) << 8, Ordering::Release);
    }
    pub(crate) fn get(&self) -> Option<crate::views::Descriptor> {
        use crate::views::Descriptor as D;
        use vk::ash::vk::{self as raw, Handle};
        let w = self.0[0].load(Ordering::Acquire);
        let (a, b, c) = (self.0[1].load(Ordering::Relaxed), self.0[2].load(Ordering::Relaxed), self.0[3].load(Ordering::Relaxed));
        // Changed while read (a caller writing the slot it copies from, which Direct3D forbids): none.
        if self.0[0].load(Ordering::Acquire) != w {
            return None;
        }
        let ty = raw::DescriptorType::from_raw((w >> 8) as u32 as i32);
        Some(match w & 0xff {
            1 => D::Image(ty, raw::ImageView::from_raw(a)),
            2 => D::Buffer(ty, raw::Buffer::from_raw(a), b, c),
            3 => D::Texel(ty, raw::BufferView::from_raw(a), b),
            4 => D::Sampler(raw::Sampler::from_raw(a)),
            5 => D::Null(ty),
            _ => return None,
        })
    }
    fn copy_from(&self, o: &Made) {
        for i in [1, 2, 3, 0] {
            self.0[i].store(o.0[i].load(Ordering::Acquire), Ordering::Release);
        }
    }
}

/// Whether a record's descriptor may be kept (`Made`): a view of a resource by its number, a
/// null view, a sampler; not a constant-buffer view.
fn keepable(slot: &Slot) -> bool {
    matches!(slot.kind, SRV | UAV | SAMPLER)
}
// The records are plain memory; who writes a slot while another reads it is the caller's to
// order, as Direct3D asks of its callers.
unsafe impl Send for Slots {}
unsafe impl Sync for Slots {}

/// A live heap as the list of heaps keeps it: one past its last record, its type, its Vulkan
/// set when it is shader-visible, and its made descriptors' cells.
type Entry = (usize, i32, Option<std::sync::Arc<crate::views::HeapSet>>, usize);

/// Every live heap's records, by their first address.
fn heaps() -> &'static RwLock<BTreeMap<usize, Entry>> {
    static H: OnceLock<RwLock<BTreeMap<usize, Entry>>> = OnceLock::new();
    H.get_or_init(Default::default)
}

/// Raised at every heap made or gone: a thread's remembered heap (`Heap::at`) is good while this
/// is what it was when remembered.
static HEAPS_CHANGED: AtomicU64 = AtomicU64::new(1);

/// Keys that are the runtime's own numbers and addresses: a multiply-and-rotate hash (the
/// standard SipHash took a good part of each lookup made at every descriptor copy).
#[derive(Default, Clone, Copy)]
pub(crate) struct WordHasher(u64);
impl std::hash::Hasher for WordHasher {
    fn write(&mut self, bytes: &[u8]) {
        for c in bytes.chunks(8) {
            let mut w = [0u8; 8];
            w[..c.len()].copy_from_slice(c);
            self.write_u64(u64::from_le_bytes(w));
        }
    }
    fn write_u32(&mut self, i: u32) {
        self.write_u64(i as u64)
    }
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    fn write_usize(&mut self, i: usize) {
        self.write_u64(i as u64)
    }
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 29
    }
}
pub(crate) type FastBuild = std::hash::BuildHasherDefault<WordHasher>;
type FastMap<K, V> = HashMap<K, V, FastBuild>;

impl Slots {
    /// Records for `count` slots of a heap of type `ty`, and its Vulkan set when it is
    /// shader-visible (`visible`; a set the card cannot make is said, and the heap is made
    /// without: no program can then read it). None when the system has no memory for the records.
    pub(crate) fn new(ty: D3D12_DESCRIPTOR_HEAP_TYPE, count: usize, visible: bool) -> Option<Slots> {
        // Zeroed memory on the allocator's plain line: that is the C library's calloc, which
        // for a table this large takes fresh pages from the system and leaves them untouched
        // (a wider line would make the allocator write the zeros itself, over every page).
        let layout = std::alloc::Layout::from_size_align(count.max(1).checked_mul(STEP)?, LINE).ok()?;
        let base = unsafe { std::alloc::alloc_zeroed(layout) } as *mut Slot;
        if base.is_null() {
            return None;
        }
        let made = unsafe { std::alloc::alloc_zeroed(made_layout(count)?) } as *mut Made;
        if made.is_null() {
            unsafe { std::alloc::dealloc(base as *mut u8, layout) };
            return None;
        }
        let set = if visible {
            match crate::views::HeapSet::new(ty == D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, count as u32) {
                Ok(s) => Some(std::sync::Arc::new(s)),
                Err(e) => {
                    crate::views::once("a shader-visible heap without its Vulkan set", || e);
                    None
                }
            }
        } else {
            None
        };
        heaps().write().unwrap_or_else(|e| e.into_inner()).insert(base as usize, (base as usize + count * STEP, ty.0, set.clone(), made as usize));
        HEAPS_CHANGED.fetch_add(1, Ordering::AcqRel);
        Some(Slots { base, count, set, made })
    }
    /// The shader-visible heap's Vulkan set (None: not shader-visible, or none made).
    pub(crate) fn set(&self) -> Option<&crate::views::HeapSet> {
        self.set.as_deref()
    }
    /// The first slot's handle.
    pub(crate) fn start(&self) -> usize {
        self.base as usize
    }
}

impl Drop for Slots {
    fn drop(&mut self) {
        heaps().write().unwrap_or_else(|e| e.into_inner()).remove(&(self.base as usize));
        HEAPS_CHANGED.fetch_add(1, Ordering::AcqRel);
        unsafe { std::alloc::dealloc(self.base as *mut u8, std::alloc::Layout::from_size_align(self.count.max(1) * STEP, LINE).unwrap()) };
        unsafe { std::alloc::dealloc(self.made as *mut u8, made_layout(self.count).unwrap()) };
    }
}

/// The made descriptors' cells of a heap of `count` slots (zeroed memory: none made).
fn made_layout(count: usize) -> Option<std::alloc::Layout> {
    std::alloc::Layout::from_size_align(count.max(1).checked_mul(size_of::<Made>())?, LINE).ok()
}

/// The heap a handle is in, as one look in the list of heaps finds it.
#[derive(Clone)]
struct Heap {
    base: usize,
    end: usize,
    ty: i32,
    set: Option<std::sync::Arc<crate::views::HeapSet>>,
    made: *const Made,
}

thread_local! {
    /// The list of heaps as this thread last took it (the list's state then, and every live heap
    /// by first address), so that a thread finds a heap with no lock and no reference while the
    /// list does not change. (Four heaps remembered were too few: a thread copies from many of
    /// the view cache's heaps, and each miss took the list's lock, a line every thread wrote.)
    static LAST_HEAPS: std::cell::RefCell<(u64, Vec<Heap>)> = const { std::cell::RefCell::new((0, Vec::new())) };
}

impl Heap {
    /// The heap `handle` is in (None: no live heap's memory), with `f`. While the list of heaps
    /// does not change, found in the thread's own copy of it, with no lock.
    fn with<R>(handle: usize, f: impl FnOnce(Option<&Heap>) -> R) -> R {
        if crate::views::off('h') {
            let found = {
                let h = heaps().read().unwrap_or_else(|e| e.into_inner());
                h.range(..=handle).next_back().and_then(|(&base, (end, ty, set, made))| (handle < *end).then(|| Heap { base, end: *end, ty: *ty, set: set.clone(), made: *made as *const Made }))
            };
            return f(found.as_ref());
        }
        let now = HEAPS_CHANGED.load(Ordering::Acquire);
        LAST_HEAPS.with(|c| {
            let mut c = c.borrow_mut();
            if c.0 != now {
                let all: Vec<Heap> = heaps().read().unwrap_or_else(|e| e.into_inner()).iter().map(|(&base, (end, ty, set, made))| Heap { base, end: *end, ty: *ty, set: set.clone(), made: *made as *const Made }).collect();
                // Changed meanwhile: used for this look only (the next takes the new list).
                *c = (if HEAPS_CHANGED.load(Ordering::Acquire) == now { now } else { 0 }, all);
            }
            let i = c.1.partition_point(|h| h.base <= handle);
            f(i.checked_sub(1).map(|i| &c.1[i]).filter(|h| handle < h.end))
        })
    }
    /// The heap `handle` is in (None: no live heap's memory).
    fn at(handle: usize) -> Option<Heap> {
        Self::with(handle, |h| h.cloned())
    }
    /// The index of the slot `handle` names (None: between two slots).
    fn index(&self, handle: usize) -> Option<usize> {
        ((handle - self.base) % STEP == 0).then_some((handle - self.base) / STEP)
    }
    /// Slot `i`'s made descriptor cell.
    fn made(&self, i: usize) -> &Made {
        // SAFETY: `i` is a slot of this heap, which lives while its handle is used (Direct3D's rule).
        unsafe { &*self.made.add(i) }
    }
}

/// The slot a handle names, and its heap's type: the handle is on a slot of a live heap.
/// None for any other address.
fn slot_at(handle: usize) -> Option<(*mut Slot, i32)> {
    let heap = Heap::at(handle)?;
    heap.index(handle).map(|_| (handle as *mut Slot, heap.ty))
}

/// The record at `handle`, when the handle is a slot's.
pub(crate) fn read(handle: D3D12_CPU_DESCRIPTOR_HANDLE) -> Option<Slot> {
    slot_at(handle.ptr).map(|(p, _)| unsafe { p.read() })
}

/// `slot` written at `handle`, when the handle is a slot of a heap of type `ty`. A handle
/// that is no slot's, or a heap of another type, is said (once a kind) and nothing is written.
fn write(handle: D3D12_CPU_DESCRIPTOR_HANDLE, ty: D3D12_DESCRIPTOR_HEAP_TYPE, slot: Slot, what: &str, res: Option<&ID3D12Resource>) {
    let heap = Heap::at(handle.ptr);
    match heap.as_ref().and_then(|h| h.index(handle.ptr).map(|i| (h, i))) {
        Some((heap, i)) if heap.ty == ty.0 => {
            unsafe { (handle.ptr as *mut Slot).write(slot) };
            // A new record: its descriptor is made anew, here, with the resource the caller
            // holds: into the set of a shader-visible heap, kept beside a view's record in any
            // view heap (a view made in a heap that is not shader-visible is there to be copied
            // into one: each copy then takes it as it is). One that cannot be made here is made
            // at its copy, which says why.
            heap.made(i).clear();
            crate::views::with_given(res, || {
                if let Some(set) = &heap.set {
                    if let Some(d) = set.write(i as u32, &slot) {
                        show(set, &slot, heap.base, i as u32);
                        if keepable(&slot) {
                            heap.made(i).set(&d);
                        }
                    }
                } else if ty == D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV && keepable(&slot) && !crate::views::off('g') {
                    if let Ok(Some(d)) = crate::views::descriptor(&slot) {
                        heap.made(i).set(&d);
                    }
                }
            });
        }
        Some((heap, _)) => eprintln!("facade: {what} at a handle of a descriptor heap of type {}, which holds no such thing: nothing is written", heap.ty),
        None => eprintln!("facade: {what} at {:#x}, which is no slot of a descriptor heap: nothing is written", handle.ptr),
    }
}

pub(crate) fn render_target_view(resource: Option<&ID3D12Resource>, desc: Option<&D3D12_RENDER_TARGET_VIEW_DESC>, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
    write(at, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, Slot::view(RTV, resource, None, desc), "CreateRenderTargetView", None);
}
pub(crate) fn depth_stencil_view(resource: Option<&ID3D12Resource>, desc: Option<&D3D12_DEPTH_STENCIL_VIEW_DESC>, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
    write(at, D3D12_DESCRIPTOR_HEAP_TYPE_DSV, Slot::view(DSV, resource, None, desc), "CreateDepthStencilView", None);
}
pub(crate) fn shader_resource_view(resource: Option<&ID3D12Resource>, desc: Option<&D3D12_SHADER_RESOURCE_VIEW_DESC>, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
    write(at, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, Slot::view(SRV, resource, None, desc), "CreateShaderResourceView", resource);
}
pub(crate) fn unordered_access_view(resource: Option<&ID3D12Resource>, counter: Option<&ID3D12Resource>, desc: Option<&D3D12_UNORDERED_ACCESS_VIEW_DESC>, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
    write(at, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, Slot::view(UAV, resource, counter, desc), "CreateUnorderedAccessView", resource);
}
pub(crate) fn constant_buffer_view(desc: Option<&D3D12_CONSTANT_BUFFER_VIEW_DESC>, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
    write(at, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, Slot::view(CBV, None, None, desc), "CreateConstantBufferView", None);
}
pub(crate) fn sampler(desc: &D3D12_SAMPLER_DESC, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
    let mut s = Slot { kind: SAMPLER, described: 1, _pad: [0; 2], data: [0; 60] };
    unsafe { std::ptr::copy_nonoverlapping(desc as *const D3D12_SAMPLER_DESC as *const u8, s.data.as_mut_ptr(), size_of::<D3D12_SAMPLER_DESC>()) };
    write(at, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, s, "CreateSampler", None);
}

/// CopyDescriptorsSimple: `count` records from `from` on to `to` on, both in heaps of type
/// `ty`. A range that is not all in one heap of that type is said, and nothing is copied.
pub(crate) fn copy(count: u32, to: D3D12_CPU_DESCRIPTOR_HANDLE, from: D3D12_CPU_DESCRIPTOR_HANDLE, ty: D3D12_DESCRIPTOR_HEAP_TYPE) {
    if count == 0 {
        return;
    }
    // A whole range: its first slot is a slot of a heap of the type, and the heap has `count` from there.
    let bytes = count as usize * STEP;
    // The set by its address, not a reference taken: every thread's copies into the one view heap
    // took and let go of a reference to its set, a line they all wrote (run t-samp1).
    let whole = |h: usize| Heap::with(h, |heap| heap.filter(|heap| heap.ty == ty.0 && h + bytes <= heap.end).and_then(|heap| heap.index(h).map(|i| (heap.base, heap.made, heap.set.as_ref().map(std::sync::Arc::as_ptr), i))));
    let (Some((dst_base, dst_made, dst_set, d0)), Some((_, src_made, _, s0))) = (whole(to.ptr), whole(from.ptr)) else {
        return eprintln!("facade: CopyDescriptorsSimple of {count} slots from {:#x} to {:#x}: not both ranges of slots in descriptor heaps of type {}: nothing is copied", from.ptr, to.ptr, ty.0);
    };
    // SAFETY: both ranges are slots of live heaps, which live while their handles are used (Direct3D's rule).
    let (dmade, smade) = unsafe { (std::slice::from_raw_parts(dst_made.add(d0), count as usize), std::slice::from_raw_parts(src_made.add(s0), count as usize)) };
    let n = count as usize;
    // Direct3D says the ranges must not overlap; a copy that is right when they do costs nothing.
    unsafe { std::ptr::copy(from.ptr as *const Slot, to.ptr as *mut Slot, n) };
    // The made descriptors go with their records (in the copy's direction, as `ptr::copy` does).
    if to.ptr > from.ptr {
        (0..n).rev().for_each(|i| dmade[i].copy_from(&smade[i]));
    } else {
        (0..n).for_each(|i| dmade[i].copy_from(&smade[i]));
    }
    // Into a heap that is not shader-visible: a record of a view that has no descriptor made yet
    // gets it here, in both cells, once (a view the game or gfx made in such a heap is copied
    // from there again and again, and each copy into a shader-visible heap made it anew: the
    // view cache's views, the game's staged views). A record that makes none is left to the
    // copy into a shader-visible heap, which says why.
    if dst_set.is_none() && ty == D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV {
        for i in 0..n {
            let slot = unsafe { &*(to.ptr as *const Slot).add(i) };
            if !keepable(slot) || slot.kind == SAMPLER || dmade[i].get().is_some() {
                continue;
            }
            if let Ok(Some(d)) = crate::views::descriptor(slot) {
                dmade[i].set(&d);
                smade[i].set(&d);
            }
        }
    }
    // Into a shader-visible heap: each slot's Vulkan descriptor too: the one its record made
    // before while its resource lives, else made from the record (and kept, here and at the source).
    if let Some(set) = dst_set {
        // SAFETY: the heap lives while its handles are used (Direct3D's rule), and its set with it.
        let set = unsafe { &*set };
        for i in 0..n {
            let slot = unsafe { &*(to.ptr as *const Slot).add(i) };
            let index = (d0 + i) as u32;
            if let Some(d) = dmade[i].get() {
                // The kept descriptor while its resource lives, checked and written as one step
                // for the resource's going (`crate::views::in_batch`): its handles live until the
                // write is made or made null. No reference to the resource is taken where the
                // card's map holds every range (the shared count every copying thread wrote).
                // (A reference taken is let go after: its going may make views go, `unhold`.)
                let mut taken = None;
                let kept = crate::views::in_batch(|| match slot.resource() {
                    // A typed buffer view that went (shown nowhere for a while: views.rs's sweep): made again.
                    _ if matches!(d, crate::views::Descriptor::Texel(_, _, id) if !crate::views::texel_live(id)) => None,
                    _ if slot.kind == SAMPLER => Some(set.write_after(index, d, crate::views::WRITTEN_KEPT, 0)),
                    0 => Some(set.write_after(index, d, crate::views::WRITTEN_KEPT, 0)),
                    n if set.card_settled() => live(n).then(|| set.write_after(index, d, crate::views::WRITTEN_KEPT, 0)),
                    n => resource(n).map(|r| {
                        let w = set.write_after(index, d, crate::views::WRITTEN_KEPT, set.needs_of(&r));
                        taken = Some(r);
                        w
                    }),
                });
                drop(taken);
                if let Some(written) = kept {
                    if written {
                        show(set, slot, dst_base, index);
                    }
                    continue;
                }
            }
            if let Some(d) = set.write(index, slot) {
                show(set, slot, dst_base, index);
                if keepable(slot) {
                    dmade[i].set(&d);
                    smade[i].set(&d);
                }
            }
        }
    }
}

/// The Vulkan descriptor kept for the slot at `handle` (tests).
#[cfg(test)]
pub(crate) fn made_at(handle: D3D12_CPU_DESCRIPTOR_HANDLE) -> Option<crate::views::Descriptor> {
    let heap = Heap::at(handle.ptr)?;
    heap.made(heap.index(handle.ptr)?).get()
}

/// Whether the record at `handle` may be written from its kept descriptor: its resource lives (tests).
#[cfg(test)]
pub(crate) fn usable(handle: D3D12_CPU_DESCRIPTOR_HANDLE) -> bool {
    read(handle).is_some_and(|s| alive(&s).is_some())
}

/// A record's resource held while its kept descriptor is written (`Some(None)`: it names none;
/// None: it is gone, and the descriptor is made as at first, which says so).
#[cfg(test)]
fn alive(slot: &Slot) -> Option<Option<ID3D12Resource>> {
    match slot.resource() {
        _ if slot.kind == SAMPLER => Some(None),
        0 => Some(None),
        n => resource(n).map(Some),
    }
}

// ---- Resources by number. ----

/// The live resources by number, in shards by number (every descriptor copy looks one up).
const RESOURCE_SHARDS: usize = 64;
static RESOURCES: [RwLock<Option<FastMap<u64, Weak<Object>>>>; RESOURCE_SHARDS] = [const { RwLock::new(None) }; RESOURCE_SHARDS];

fn resources_of(number: u64) -> &'static RwLock<Option<FastMap<u64, Weak<Object>>>> {
    &RESOURCES[(number % RESOURCE_SHARDS as u64) as usize]
}

/// Whether resource `number` is listed (it lives).
fn listed(number: u64) -> bool {
    live(number)
}

/// Resource numbers that live, a bit each, in chunks made at the first number of each: whether
/// a number lives is one load, no lock and no write (every descriptor copy asks).
const LIVE_CHUNK: u64 = 1 << 20;
const LIVE_CHUNKS: usize = 1 << 14;
static LIVE: [std::sync::atomic::AtomicPtr<AtomicU64>; LIVE_CHUNKS] = [const { std::sync::atomic::AtomicPtr::new(std::ptr::null_mut()) }; LIVE_CHUNKS];

/// The word and bit of number `n` (None past the table, or a chunk not made when `make` is false).
fn live_bit(n: u64, make: bool) -> Option<(&'static AtomicU64, u64)> {
    let c = (n / LIVE_CHUNK) as usize;
    let slot = LIVE.get(c)?;
    let mut p = slot.load(Ordering::Acquire);
    if p.is_null() {
        if !make {
            return None;
        }
        let words: Box<[AtomicU64]> = (0..LIVE_CHUNK / 64).map(|_| AtomicU64::new(0)).collect();
        let new = Box::into_raw(words) as *mut AtomicU64;
        p = match slot.compare_exchange(std::ptr::null_mut(), new, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => new,
            Err(other) => {
                // SAFETY: ours, never shared.
                drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(new, (LIVE_CHUNK / 64) as usize)) });
                other
            }
        };
    }
    let i = n % LIVE_CHUNK;
    // SAFETY: a chunk is never freed, and `i / 64` is inside it.
    Some((unsafe { &*p.add((i / 64) as usize) }, 1 << (i % 64)))
}

/// Whether resource number `n` lives (listed and not yet gone).
fn live(n: u64) -> bool {
    live_bit(n, false).is_some_and(|(w, b)| w.load(Ordering::Acquire) & b != 0)
}

fn set_live(n: u64, on: bool) {
    if let Some((w, b)) = live_bit(n, on) {
        if on {
            w.fetch_or(b, Ordering::AcqRel);
        } else {
            w.fetch_and(!b, Ordering::AcqRel);
        }
    }
}

/// Every listed resource's number.
fn numbers() -> Vec<u64> {
    RESOURCES.iter().flat_map(|r| r.read().unwrap_or_else(|e| e.into_inner()).as_ref().map(|m| m.keys().copied().collect::<Vec<_>>()).unwrap_or_default()).collect()
}

/// A resource's number, for as long as the resource lives: taken off the list when it goes.
pub(crate) struct Registered(u64);

impl Registered {
    /// A number no resource had before; the resource is listed under it once it exists (`list`).
    pub(crate) fn new() -> Registered {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Registered(NEXT.fetch_add(1, Ordering::Relaxed))
    }
    pub(crate) fn number(&self) -> u64 {
        self.0
    }
}
impl Drop for Registered {
    fn drop(&mut self) {
        set_live(self.0, false);
        if let Some(m) = resources_of(self.0).write().unwrap_or_else(|e| e.into_inner()).as_mut() {
            m.remove(&self.0);
        }
        unshow(self.0);
    }
}

/// At a loss (diagnostics): the shader-visible slots whose record names a resource that is
/// gone, in words: how many, by kind, and whether each was made null at the release.
pub(crate) fn stale_said() -> String {
    let h = heaps().read().unwrap_or_else(|e| e.into_inner());
    let (mut views, mut kept, mut nulled, mut examples) = (0u64, 0u64, 0u64, Vec::new());
    for (&base, (end, _, set, made)) in h.iter() {
        if set.is_none() {
            continue;
        }
        let mut at = base;
        while at < *end {
            let slot = unsafe { (at as *const Slot).read() };
            let n = slot.resource();
            if n != 0 && matches!(slot.kind, SRV | UAV) && !listed(n) {
                views += 1;
                let i = (at - base) / STEP;
                let cell = unsafe { &*(*made as *const Made).add(i) };
                match cell.get() {
                    Some(crate::views::Descriptor::Null(_)) => nulled += 1,
                    Some(_) => {
                        kept += 1;
                        if examples.len() < 6 {
                            examples.push(format!("heap {base:#x} slot {i} kind {} resource {n}", slot.kind));
                        }
                    }
                    None => {}
                }
            }
            at += STEP;
        }
    }
    format!("{views} shader-visible slots name a resource that is gone: {nulled} made null at its release, {kept} still with the descriptor made of it{}", if examples.is_empty() { String::new() } else { format!(" (e.g. {})", examples.join(", ")) })
}

/// Diag `ONYX_SLOT_LOG=1`, at a loss: for each fault address, the shader-visible slots whose
/// Vulkan descriptor (as last written) reads a card range holding it; the slots whose
/// descriptor names an object that is gone, by kind; and the resource whose picture or buffer
/// holds the address. In lines.
pub(crate) fn census(faults: &[u64]) -> Vec<String> {
    use crate::views::Descriptor as D;
    use vk::ash::vk::Handle;
    let mut out = Vec::new();
    let buffers = crate::card::buffer_ranges();
    let texels = crate::views::texel_ranges();
    let pictures = crate::views::view_images();
    let bound = vk::bindings::bound_ranges();
    let mut images: HashMap<u64, Vec<(u64, u64, f64)>> = HashMap::new();
    for (s, e, ty, h, ago) in &bound {
        if *ty == vk::ash::vk::ObjectType::IMAGE {
            images.entry(*h).or_default().push((*s, *e, *ago));
        }
    }
    const LOW48: u64 = (1 << 48) - 1;
    let now = crate::views::run_ms();
    // A descriptor's card range(s), or None: its object is gone.
    let range = |d: &D| -> Option<Vec<(u64, u64)>> {
        match *d {
            D::Buffer(_, b, off, len) => buffers.get(&b.as_raw()).map(|&(s, e)| vec![((s + off) & LOW48, ((s + off + len).min(e)) & LOW48)]),
            D::Texel(_, v, _) => texels.get(&v.as_raw()).and_then(|&(b, off, len)| buffers.get(&b).map(|&(s, e)| vec![((s + off) & LOW48, ((s + off + len).min(e)) & LOW48)])),
            D::Image(_, v) => pictures.get(&v.as_raw()).map(|i| images.get(i).map(|l| l.iter().map(|r| (r.0, r.1)).collect()).unwrap_or_default()),
            D::Sampler(_) | D::Null(_) => Some(Vec::new()),
        }
    };
    let how = |w: u64| match (w & 0xff) as u8 {
        crate::views::WRITTEN_MADE => "made",
        crate::views::WRITTEN_KEPT => "kept",
        crate::views::WRITTEN_NULL_AT_RELEASE => "null at release",
        _ => "?",
    };
    let h = heaps().read().unwrap_or_else(|e| e.into_inner());
    let mut gone: BTreeMap<String, (u64, Vec<String>, Vec<u64>)> = BTreeMap::new();
    let mut over: Vec<Vec<String>> = vec![Vec::new(); faults.len()];
    let mut logged = 0u64;
    for (&base, (_, _, set, _)) in h.iter() {
        let Some(set) = set else { continue };
        let Some(log) = &set.log else { continue };
        for (i, cell) in log.cells.iter().enumerate() {
            let Some(d) = cell.get() else { continue };
            logged += 1;
            let w = log.when[i].load(Ordering::Relaxed);
            let said = || {
                let rec = unsafe { ((base + i * STEP) as *const Slot).read() };
                let view = match d {
                    D::Image(_, v) => Some(v.as_raw()),
                    D::Texel(_, v, _) => Some(v.as_raw()),
                    _ => None,
                };
                let gone = view.and_then(crate::views::destroyed_at).map_or(String::new(), |t| format!(", its view destroyed {} ms ago", now.saturating_sub(t)));
                format!("heap {base:#x} slot {i}: {d:?} written {} ms ago (run ms {}, {}){gone}; the record: kind {} resource {} ({})", now.saturating_sub(w >> 8), w >> 8, how(w), rec.kind, rec.resource(), if rec.resource() == 0 { "none" } else if listed(rec.resource()) { "live" } else { "gone" })
            };
            match range(&d) {
                None => {
                    let kind = format!("{:?}", match d {
                        D::Buffer(t, ..) | D::Texel(t, ..) | D::Image(t, _) | D::Null(t) => t,
                        D::Sampler(_) => vk::ash::vk::DescriptorType::SAMPLER,
                    });
                    let g = gone.entry(kind).or_default();
                    g.0 += 1;
                    // The oldest written kept (they name what went before the loss began).
                    let age = now.saturating_sub(w >> 8);
                    if g.1.len() < 6 || g.2.iter().any(|&a| a < age) {
                        if g.1.len() == 6 {
                            let k = (0..6).min_by_key(|&k| g.2[k]).unwrap();
                            g.1.remove(k);
                            g.2.remove(k);
                        }
                        g.1.push(said());
                        g.2.push(age);
                    }
                }
                Some(rs) => {
                    for (k, &f) in faults.iter().enumerate() {
                        let a = f & LOW48;
                        if rs.iter().any(|&(s, e)| s <= a && a < e) && over[k].len() < 24 {
                            over[k].push(said());
                        }
                    }
                }
            }
        }
    }
    drop(h);
    out.push(format!("slot census: {logged} slots logged; descriptors naming an object that is gone: {}", if gone.is_empty() { "none".to_string() } else { gone.iter().map(|(k, (n, ex, _))| format!("{k} {n} (the oldest written: {})", ex.join(", "))).collect::<Vec<_>>().join("; ") }));
    for (k, &f) in faults.iter().enumerate() {
        out.push(format!("slot census: fault at {f:#x}: {} slots read a range holding it{}", over[k].len(), if over[k].is_empty() { String::new() } else { format!(": {}", over[k].join("; ")) }));
        out.push(format!("slot census: the driver's binds over the fault's page: {}", vk::bindings::history(f & !0xfff, 0x1000, 24)));
        // The resource whose picture holds it.
        let a = f & LOW48;
        let holders: Vec<u64> = images.iter().filter(|(_, l)| l.iter().any(|r| r.0 <= a && a < r.1)).map(|(h, _)| *h).collect();
        for n in numbers() {
            let Some(r) = resource(n) else { continue };
            let Some(t) = r.texture() else { continue };
            if !holders.contains(&t.image().as_raw()) {
                continue;
            }
            let d = t.desc();
            let shown = shown_at(n).as_ref().and_then(|m| m.get(&n).map(|s| s.len())).unwrap_or(0);
            let tiles = t.sparse().map(|s| format!("reserved: {} tiles, tail {:?}, packed levels {}, mapped now {:?}", s.tiling.total, s.tiling.tail.map(|x| (x.start, x.tiles)), s.tiling.packed_levels, s.mapped_tiles(16))).unwrap_or_else(|| "placed or committed".into());
            out.push(format!("slot census: the fault's picture is resource {n}: {}x{}x{} levels {} format {} flags {:#x}, {tiles}; shown in {shown} slots; ranges {:?}", d.Width, d.Height, d.DepthOrArraySize, d.MipLevels, d.Format.0, d.Flags.0, images.get(&t.image().as_raw())));
        }
    }
    out.push(format!("slot census: heap memory freed by a tile's new mapping as the call was made, before the card ran it: {}", crate::card::TILE_MEMORY_LAST_HELD.load(Ordering::Relaxed)));
    out
}

// ---- Where each resource's views are shown. ----

/// By resource number, the shader-visible slots (heap's first address, index) whose Vulkan
/// descriptor was made from a view of it, in shards by number.
/// By run of `SHOWN_RUN` slots (heap's first address, run): a resource's view shown in a slot of
/// the run since it was last looked through. At its release the runs are looked through for the
/// slots showing it now (`HeapSet::shows`). (A set by slot was a fortieth of the game's threads'
/// recording time, run u-base1, hashed at every note: their ring slots show a home's views by the
/// hundred thousand; a list by slot kept short by looking through it, more, run u-s3.)
type ShownSlots = std::collections::HashSet<(usize, u32), FastBuild>;
const SHOWN_RUN: u32 = 256;
fn shown_run() -> u32 {
    if crate::views::off('s') { 1 } else { SHOWN_RUN }
}
static SHOWN: [std::sync::Mutex<Option<FastMap<u64, ShownSlots>>>; 64] = [const { std::sync::Mutex::new(None) }; 64];

/// Slots whose Vulkan descriptor was of a resource that went, made null descriptors.
pub(crate) static MADE_NULL_AT_RELEASE: AtomicU64 = AtomicU64::new(0);

fn shown_at(number: u64) -> std::sync::MutexGuard<'static, Option<FastMap<u64, ShownSlots>>> {
    SHOWN[(number % 64) as usize].lock().unwrap_or_else(|e| e.into_inner())
}

/// Each thread's notes of where resources are shown, not yet in `SHOWN`: (resource, heap's
/// first address, slot), under a lock of the thread's own. Added to `SHOWN` once a thread has
/// `SHOWN_LOG` of them, and all of them before a resource's slots are looked up (`unshow`): the
/// game's threads note a new resource in a ring slot at most of their copies, and each note
/// under a lock of `SHOWN` was where those threads queued (run t-samp2).
type ShownLog = std::sync::Mutex<Vec<(u64, usize, u32)>>;
const SHOWN_LOG: usize = 4096;
static SHOWN_LOGS: std::sync::Mutex<Vec<std::sync::Arc<ShownLog>>> = std::sync::Mutex::new(Vec::new());
thread_local! {
    static SHOWN_LOG_OF_THREAD: std::sync::Arc<ShownLog> = {
        let l: std::sync::Arc<ShownLog> = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        SHOWN_LOGS.lock().unwrap_or_else(|e| e.into_inner()).push(l.clone());
        l
    };
}

/// Notes into `SHOWN`.
fn note_all(notes: &mut Vec<(u64, usize, u32)>) {
    // By run, once each; by shard, each shard's lock taken once.
    for e in notes.iter_mut() {
        e.2 /= shown_run();
    }
    notes.sort_unstable_by_key(|&(n, base, run)| (n % 64, n, base, run));
    notes.dedup();
    let mut at = 0;
    while at < notes.len() {
        let shard = notes[at].0 % 64;
        let to = notes[at..].iter().position(|e| e.0 % 64 != shard).map_or(notes.len(), |k| at + k);
        let mut g = shown_at(notes[at].0);
        let m = g.get_or_insert_with(Default::default);
        for &(n, base, run) in &notes[at..to] {
            m.entry(n).or_default().insert((base, run));
        }
        drop(g);
        at = to;
    }
    notes.clear();
}

/// Every thread's notes into `SHOWN`.
fn note_logs() {
    let all: Vec<std::sync::Arc<ShownLog>> = SHOWN_LOGS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for l in all {
        note_all(&mut l.lock().unwrap_or_else(|e| e.into_inner()));
    }
}

/// Slot `index` of the shader-visible heap at `base` (its sets `set`) was given a descriptor made
/// from `slot`. A slot already noted for the same resource (the set remembers which it was noted
/// for last) is not noted again: the views the game writes over and over cost no lock here. A
/// note goes into the thread's own log (`ShownLog`) first.
fn show(set: &crate::views::HeapSet, slot: &Slot, base: usize, index: u32) {
    let n = slot.resource();
    if n == 0 || !matches!(slot.kind, SRV | UAV) {
        return;
    }
    if !set.note_shown(index, n) {
        return;
    }
    SHOWN_LOG_OF_THREAD.with(|l| {
        let mut l = l.lock().unwrap_or_else(|e| e.into_inner());
        l.push((n, base, index));
        if l.len() >= SHOWN_LOG {
            note_all(&mut l);
        }
    });
    // Gone meanwhile (its number let go before this was noted): made null now. A resource going
    // after the note finds it (`unshow` takes every log); one gone before is seen gone here.
    if !listed(n) {
        unshow(n);
    }
}

/// Resource `number` is gone: each shader-visible slot still showing a view of it is given the
/// null descriptor of that kind of view. A view outlives its resource as a record (Direct3D's
/// rule: then it must not be read); the Vulkan descriptor made from it named the resource's
/// buffer or picture, whose memory and address go too, and a program that read the slot later
/// read whatever took that address (the card's fault in a picture made two seconds after a
/// 64 MiB buffer went, read through such a slot by a draw: runs q-long1, q-crumb1). A read of
/// the slot now gives zeros, and each slot so made is counted.
fn unshow(number: u64) {
    note_logs();
    let Some(runs) = shown_at(number).as_mut().and_then(|m| m.remove(&number)) else { return };
    for (base, run) in runs {
        let Some(heap) = Heap::at(base).filter(|h| h.base == base) else { continue };
        let Some(set) = &heap.set else { continue };
        for index in run * shown_run()..(run + 1) * shown_run() {
            if set.shows(index, number) {
                null_at_release(&heap, set, index, number);
            }
        }
    }
}

/// Slot `index` of `heap` (its set `set`), noted as showing resource `number` that went: given
/// the null descriptor of its kind of view, when its record still names it.
fn null_at_release(heap: &Heap, set: &crate::views::HeapSet, index: u32, number: u64) {
    let base = heap.base;
    {
        let at = base + index as usize * STEP;
        if at >= heap.end {
            return;
        }
        let slot = unsafe { (at as *const Slot).read() };
        if slot.resource() != number || !matches!(slot.kind, SRV | UAV) {
            return;
        }
        // The same view of no resource: its null descriptor of that kind.
        let mut null = slot;
        null.data[..8].copy_from_slice(&0u64.to_le_bytes());
        set.forget_shown(index, number);
        if let Ok(Some(d)) = crate::views::descriptor(&null) {
            heap.made(index as usize).set(&d);
            if set.write_made(index, d, crate::views::WRITTEN_NULL_AT_RELEASE) {
                MADE_NULL_AT_RELEASE.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

/// The resource object is listed under its number.
pub(crate) fn list(resource: &ID3D12Resource) {
    let n = resource.number();
    resources_of(n).write().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).insert(n, resource.0.weak());
    set_live(n, true);
}

/// The live resource with this number, with one more reference; None when it is gone.
pub(crate) fn resource(number: u64) -> Option<ID3D12Resource> {
    let object = {
        let g = resources_of(number).read().unwrap_or_else(|e| e.into_inner());
        Ref::alive(g.as_ref()?.get(&number)?)?
    };
    matches!(object.kind, Kind::Resource { .. }).then(|| ID3D12Resource(object))
}

/// What a clear needs of a target's handle: the live resource the view of kind `kind` at
/// `handle` is of, and the view's description when one was given. None for a handle that is
/// no slot's, a slot of another kind, a null view, or a view whose resource is gone.
pub(crate) fn target<T: Copy>(handle: D3D12_CPU_DESCRIPTOR_HANDLE, kind: u8) -> Option<(ID3D12Resource, Option<T>)> {
    let slot = read(handle).filter(|s| s.kind == kind)?;
    Some((resource(slot.resource())?, slot.desc()))
}
