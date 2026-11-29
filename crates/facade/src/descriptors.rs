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
/// for as long as it lives.
pub(crate) struct Slots {
    base: *mut Slot,
    count: usize,
    /// A shader-visible heap's Vulkan set (`crate::views::HeapSet`).
    set: Option<std::sync::Arc<crate::views::HeapSet>>,
}
// The records are plain memory; who writes a slot while another reads it is the caller's to
// order, as Direct3D asks of its callers.
unsafe impl Send for Slots {}
unsafe impl Sync for Slots {}

/// A live heap as the list of heaps keeps it: one past its last record, its type, and its
/// Vulkan set when it is shader-visible.
type Entry = (usize, i32, Option<std::sync::Arc<crate::views::HeapSet>>);

/// Every live heap's records, by their first address.
fn heaps() -> &'static RwLock<BTreeMap<usize, Entry>> {
    static H: OnceLock<RwLock<BTreeMap<usize, Entry>>> = OnceLock::new();
    H.get_or_init(Default::default)
}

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
        heaps().write().unwrap_or_else(|e| e.into_inner()).insert(base as usize, (base as usize + count * STEP, ty.0, set.clone()));
        Some(Slots { base, count, set })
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
        unsafe { std::alloc::dealloc(self.base as *mut u8, std::alloc::Layout::from_size_align(self.count.max(1) * STEP, LINE).unwrap()) };
    }
}

/// The slot a handle names, and its heap's type: the handle is on a slot of a live heap.
/// None for any other address.
fn slot_at(handle: usize) -> Option<(*mut Slot, i32)> {
    let h = heaps().read().unwrap_or_else(|e| e.into_inner());
    let (&base, &(end, ty, _)) = h.range(..=handle).next_back()?;
    (handle < end && (handle - base) % STEP == 0).then_some((handle as *mut Slot, ty))
}

/// The Vulkan set of the heap a handle is a slot of, and the slot's index (None: no heap's
/// slot, or a heap with no set).
fn set_at(handle: usize) -> Option<(std::sync::Arc<crate::views::HeapSet>, u32)> {
    let h = heaps().read().unwrap_or_else(|e| e.into_inner());
    let (&base, (end, _, set)) = h.range(..=handle).next_back()?;
    (handle < *end).then(|| set.clone().map(|s| (s, ((handle - base) / STEP) as u32))).flatten()
}

/// The record at `handle`, when the handle is a slot's.
pub(crate) fn read(handle: D3D12_CPU_DESCRIPTOR_HANDLE) -> Option<Slot> {
    slot_at(handle.ptr).map(|(p, _)| unsafe { p.read() })
}

/// `slot` written at `handle`, when the handle is a slot of a heap of type `ty`. A handle
/// that is no slot's, or a heap of another type, is said (once a kind) and nothing is written.
fn write(handle: D3D12_CPU_DESCRIPTOR_HANDLE, ty: D3D12_DESCRIPTOR_HEAP_TYPE, slot: Slot, what: &str) {
    match slot_at(handle.ptr) {
        Some((p, t)) if t == ty.0 => {
            unsafe { p.write(slot) };
            if let Some((set, index)) = set_at(handle.ptr) {
                set.write(index, &slot);
            }
        }
        Some((_, t)) => eprintln!("facade: {what} at a handle of a descriptor heap of type {t}, which holds no such thing: nothing is written"),
        None => eprintln!("facade: {what} at {:#x}, which is no slot of a descriptor heap: nothing is written", handle.ptr),
    }
}

pub(crate) fn render_target_view(resource: Option<&ID3D12Resource>, desc: Option<&D3D12_RENDER_TARGET_VIEW_DESC>, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
    write(at, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, Slot::view(RTV, resource, None, desc), "CreateRenderTargetView");
}
pub(crate) fn depth_stencil_view(resource: Option<&ID3D12Resource>, desc: Option<&D3D12_DEPTH_STENCIL_VIEW_DESC>, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
    write(at, D3D12_DESCRIPTOR_HEAP_TYPE_DSV, Slot::view(DSV, resource, None, desc), "CreateDepthStencilView");
}
pub(crate) fn shader_resource_view(resource: Option<&ID3D12Resource>, desc: Option<&D3D12_SHADER_RESOURCE_VIEW_DESC>, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
    write(at, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, Slot::view(SRV, resource, None, desc), "CreateShaderResourceView");
}
pub(crate) fn unordered_access_view(resource: Option<&ID3D12Resource>, counter: Option<&ID3D12Resource>, desc: Option<&D3D12_UNORDERED_ACCESS_VIEW_DESC>, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
    write(at, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, Slot::view(UAV, resource, counter, desc), "CreateUnorderedAccessView");
}
pub(crate) fn constant_buffer_view(desc: Option<&D3D12_CONSTANT_BUFFER_VIEW_DESC>, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
    write(at, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, Slot::view(CBV, None, None, desc), "CreateConstantBufferView");
}
pub(crate) fn sampler(desc: &D3D12_SAMPLER_DESC, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
    let mut s = Slot { kind: SAMPLER, described: 1, _pad: [0; 2], data: [0; 60] };
    unsafe { std::ptr::copy_nonoverlapping(desc as *const D3D12_SAMPLER_DESC as *const u8, s.data.as_mut_ptr(), size_of::<D3D12_SAMPLER_DESC>()) };
    write(at, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, s, "CreateSampler");
}

/// CopyDescriptorsSimple: `count` records from `from` on to `to` on, both in heaps of type
/// `ty`. A range that is not all in one heap of that type is said, and nothing is copied.
pub(crate) fn copy(count: u32, to: D3D12_CPU_DESCRIPTOR_HANDLE, from: D3D12_CPU_DESCRIPTOR_HANDLE, ty: D3D12_DESCRIPTOR_HEAP_TYPE) {
    if count == 0 {
        return;
    }
    // A whole range: its first slot is a slot of a heap of the type, and the heap has `count` from there.
    let bytes = count as usize * STEP;
    let whole = |h: usize| slot_at(h).is_some_and(|(_, t)| t == ty.0) && heaps().read().unwrap_or_else(|e| e.into_inner()).range(..=h).next_back().is_some_and(|(_, (end, _, _))| h + bytes <= *end);
    if !whole(to.ptr) || !whole(from.ptr) {
        return eprintln!("facade: CopyDescriptorsSimple of {count} slots from {:#x} to {:#x}: not both ranges of slots in descriptor heaps of type {}: nothing is copied", from.ptr, to.ptr, ty.0);
    }
    // Direct3D says the ranges must not overlap; a copy that is right when they do costs nothing.
    unsafe { std::ptr::copy(from.ptr as *const Slot, to.ptr as *mut Slot, count as usize) };
    // Into a shader-visible heap: each slot's Vulkan descriptor too, made from its new record.
    if let Some((set, first)) = set_at(to.ptr) {
        for i in 0..count {
            set.write(first + i, unsafe { &*(to.ptr as *const Slot).add(i as usize) });
        }
    }
}

// ---- Resources by number. ----

fn resources() -> &'static RwLock<HashMap<u64, Weak<Object>>> {
    static R: OnceLock<RwLock<HashMap<u64, Weak<Object>>>> = OnceLock::new();
    R.get_or_init(Default::default)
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
        resources().write().unwrap_or_else(|e| e.into_inner()).remove(&self.0);
    }
}

/// The resource object is listed under its number.
pub(crate) fn list(resource: &ID3D12Resource) {
    resources().write().unwrap_or_else(|e| e.into_inner()).insert(resource.number(), resource.0.weak());
}

/// The live resource with this number, with one more reference; None when it is gone.
pub(crate) fn resource(number: u64) -> Option<ID3D12Resource> {
    let weak = resources().read().unwrap_or_else(|e| e.into_inner()).get(&number).cloned()?;
    let object = Ref::alive(&weak)?;
    matches!(object.kind, Kind::Resource { .. }).then(|| ID3D12Resource(object))
}

/// What a clear needs of a target's handle: the live resource the view of kind `kind` at
/// `handle` is of, and the view's description when one was given. None for a handle that is
/// no slot's, a slot of another kind, a null view, or a view whose resource is gone.
pub(crate) fn target<T: Copy>(handle: D3D12_CPU_DESCRIPTOR_HANDLE, kind: u8) -> Option<(ID3D12Resource, Option<T>)> {
    let slot = read(handle).filter(|s| s.kind == kind)?;
    Some((resource(slot.resource())?, slot.desc()))
}
