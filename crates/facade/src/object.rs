//! The objects behind the Direct3D 12 and DXGI interfaces. On Windows an interface is a pointer
//! to an object the system made; here it is a counted reference (`Ref`, an `Arc`'s count) to an
//! `Object` of ours, which knows its kind and what it was made with, and is laid out as a COM
//! object (its first word its table's address), because the graphics crate calls Direct3D
//! through the objects' tables as well as through the bindings' methods. An interface answers
//! for the kinds that have it (`Interface::cast` is QueryInterface over that), and a cheap
//! clone is one more reference, as AddRef is.
//!
//! What is real here: kinds, descriptions, the device an object came from, the private data
//! put on it; and what stands behind an object on the card: the process's Vulkan card behind
//! a device and an adapter, a heap's memory, a buffer or a texture in it (`card.rs`), a
//! descriptor heap's records (`descriptors.rs`), a fence, a queue's thread, an allocator's
//! pool and a list's recording (`work.rs`), a swap chain's window surface (`swap.rs`), a root
//! signature's description (`roots.rs`), a command signature's (`signatures.rs`), a query heap's
//! Vulkan query pool (`queries.rs`), a blob's bytes. Pipelines, pipeline libraries and outputs
//! are records only: nothing makes one yet.

use crate::core::{IUnknown, IUnknown_Vtbl, Interface, GUID, HRESULT};
use crate::Win32::Graphics::Direct3D12::{D3D12_COMMAND_LIST_TYPE, D3D12_COMMAND_QUEUE_DESC, D3D12_DESCRIPTOR_HEAP_DESC, D3D12_HEAP_DESC, D3D12_HEAP_FLAGS, D3D12_HEAP_PROPERTIES, D3D12_QUERY_HEAP_DESC, D3D12_RESOURCE_DESC, ID3D12Device};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex, Weak};

/// What an object is, with what it was made with. (Nothing public makes some of them yet:
/// outside this crate's tests those are not constructed, hence the allowance.)
#[allow(dead_code)]
pub(crate) enum Kind {
    /// A device: the process's card, which it shares with every other device and adapter.
    Device { card: Arc<vk::Card> },
    /// A heap, as described at its creation, and the memory behind it (None: a record made
    /// by this crate's tests, with nothing on the card).
    Heap { device: ID3D12Device, desc: D3D12_HEAP_DESC, memory: Option<Arc<crate::card::HeapMemory>> },
    /// A resource: its description, the properties and flags of the heap it lives in, the
    /// buffer or the texture on the card (neither: a record made by this crate's tests), and
    /// the number descriptors name it by.
    Resource { device: ID3D12Device, desc: D3D12_RESOURCE_DESC, heap: D3D12_HEAP_PROPERTIES, heap_flags: D3D12_HEAP_FLAGS, buffer: Option<crate::card::Buffer>, texture: Option<crate::card::Texture>, id: crate::descriptors::Registered },
    /// A descriptor heap, as described at its creation, and its slots' records.
    DescriptorHeap { device: ID3D12Device, desc: D3D12_DESCRIPTOR_HEAP_DESC, slots: crate::descriptors::Slots },
    Fence { device: ID3D12Device, fence: crate::work::Fence },
    /// A root signature: what its serialized bytes say (`crate::roots`), those bytes, and its
    /// Vulkan pipeline layout, made for its first pipeline (or why none can be made).
    RootSignature { device: ID3D12Device, signature: crate::roots::Signature, bytes: Box<[u8]>, layout: std::sync::OnceLock<Result<Arc<crate::pipelines::RootLayout>, String>> },
    /// A pipeline state: the Vulkan pipeline and what draws need to know of it.
    PipelineState { device: ID3D12Device, made: crate::pipelines::Pipeline },
    /// A command queue, as described at its creation, and the thread that runs its calls
    /// (None: a record made by this crate's tests).
    CommandQueue { device: ID3D12Device, desc: D3D12_COMMAND_QUEUE_DESC, queue: Option<crate::work::Queue> },
    /// A command allocator and a command list: the type of list they were made for, the
    /// allocator's Vulkan pool, and what records a list's calls (None: a record made by this
    /// crate's tests).
    CommandAllocator { device: ID3D12Device, list_type: D3D12_COMMAND_LIST_TYPE, pool: crate::work::Allocator },
    CommandList { device: ID3D12Device, list_type: D3D12_COMMAND_LIST_TYPE, list: Option<crate::work::List> },
    /// A command signature, as described and checked at its creation (`crate::signatures`).
    CommandSignature { device: ID3D12Device, signature: crate::signatures::Signature },
    /// A query heap, as described at its creation, and its Vulkan query pool (None: a record
    /// made by this crate's tests).
    QueryHeap { device: ID3D12Device, desc: D3D12_QUERY_HEAP_DESC, pool: Option<crate::queries::Pool> },
    PipelineLibrary { device: ID3D12Device },
    Factory,
    /// An adapter: the process's card, and the events registered on it for a change of the
    /// memory budget (handles of `win`'s table, by their registration's number).
    Adapter { card: Arc<vk::Card>, budget_events: Mutex<Vec<(u32, isize)>> },
    Output,
    /// A swap chain on a window.
    SwapChain { chain: crate::swap::Chain },
    /// The audio endpoint enumerator (`IMMDeviceEnumerator`): it holds nothing, since no
    /// endpoint is known to it yet (sound output is not written for Linux).
    AudioEndpoints,
    /// A block of bytes a serializer made (`ID3DBlob`).
    Blob { bytes: crate::Win32::Graphics::Direct3D::Bytes },
    /// The readers of a serialized root signature: the 1.0 one and the versioned one.
    RootSignatureReader { reader: crate::roots::Reader },
    VersionedRootSignatureReader { reader: crate::roots::Reader },
}

/// What is kept on an object under an identifier (SetPrivateData, SetPrivateDataInterface).
enum Private {
    Bytes(Vec<u8>),
    /// A reference the object holds, and gives back when the entry goes or the object is
    /// destroyed (how the ledger learns an object is gone).
    Interface(IUnknown),
}

/// One of this crate's objects, laid out as a COM object: its first word is its table's
/// address, so its address is a COM pointer (`Interface::as_raw`) that code written against
/// Direct3D's tables can call through.
#[repr(C)]
pub struct Object {
    table: &'static IUnknown_Vtbl,
    pub(crate) kind: Kind,
    private: Mutex<BTreeMap<u128, Private>>,
}

/// A resource's or heap's card objects (its buffer, picture, memory) outlive it until the card
/// has done the work given before it went (`crate::work::Engine::after_card`); its number is
/// let go at once (its views are then of a resource that is gone).
impl Drop for Object {
    fn drop(&mut self) {
        let held: Option<Box<dyn Send>> = match &mut self.kind {
            Kind::Resource { buffer, texture, .. } => (buffer.is_some() || texture.is_some()).then(|| Box::new((buffer.take(), texture.take())) as Box<dyn Send>),
            Kind::Heap { memory, .. } => memory.take().map(|m| Box::new(m) as Box<dyn Send>),
            _ => None,
        };
        if let Some(h) = held {
            match crate::work::engine() {
                Ok(e) => e.after_card(h),
                Err(_) => drop(h),
            }
        }
    }
}

/// The identifier Direct3D keeps an object's name under (WKPDID_D3DDebugObjectNameW), as
/// UTF-16 text with no NUL: what SetName writes.
pub(crate) const NAME_KEY: u128 = 0x4cca5fd8_921f_42c8_8566_70caf2a9b741;

const S_OK: HRESULT = HRESULT(0);
const E_NOINTERFACE: HRESULT = HRESULT(0x8000_4002u32 as i32);
const E_POINTER: HRESULT = HRESULT(0x8000_4003u32 as i32);
/// DXGI's two answers for private data: nothing is kept under the identifier, and the
/// caller's buffer is too small for what is.
const DXGI_ERROR_NOT_FOUND: HRESULT = HRESULT(0x887A_0002u32 as i32);
const DXGI_ERROR_MORE_DATA: HRESULT = HRESULT(0x887A_0003u32 as i32);

impl Object {
    pub(crate) fn new(kind: Kind) -> Ref {
        let table = crate::Win32::Graphics::Direct3D12::table_of(&kind);
        Ref(unsafe { NonNull::new_unchecked(Arc::into_raw(Arc::new(Object { table, kind, private: Mutex::new(BTreeMap::new()) })) as *mut Object) })
    }

    /// The object at a COM pointer, when it is one of this crate's: its table is one of the
    /// tables this crate's objects are made with. None for null and for any other COM object.
    ///
    /// # Safety
    /// `raw` must be null or point at a live COM object.
    pub(crate) unsafe fn at<'a>(raw: *mut c_void) -> Option<&'a Object> {
        if raw.is_null() {
            return None;
        }
        let table = unsafe { *(raw as *const *const IUnknown_Vtbl) };
        crate::Win32::Graphics::Direct3D12::tables().iter().any(|&t| std::ptr::eq(t, table)).then(|| unsafe { &*(raw as *const Object) })
    }

    /// The device a child object was made by; None for a device itself and for DXGI's objects.
    pub(crate) fn device(&self) -> Option<&ID3D12Device> {
        match &self.kind {
            Kind::Heap { device, .. } | Kind::Resource { device, .. } | Kind::DescriptorHeap { device, .. } | Kind::Fence { device, .. } | Kind::RootSignature { device, .. } | Kind::PipelineState { device, .. } => Some(device),
            Kind::CommandQueue { device, .. } | Kind::CommandAllocator { device, .. } | Kind::CommandList { device, .. } | Kind::CommandSignature { device, .. } | Kind::QueryHeap { device, .. } | Kind::PipelineLibrary { device } => Some(device),
            Kind::Device { .. } | Kind::Factory | Kind::Adapter { .. } | Kind::Output | Kind::SwapChain { .. } | Kind::AudioEndpoints | Kind::Blob { .. } | Kind::RootSignatureReader { .. } | Kind::VersionedRootSignatureReader { .. } => None,
        }
    }

    /// `value` kept under `guid` in place of what was there (None: nothing kept). What it
    /// replaces is dropped after the table's lock is left, since giving a reference back may
    /// run the other side's code.
    fn keep(&self, guid: u128, value: Option<Private>) {
        let old = {
            let mut t = self.private.lock().unwrap_or_else(|e| e.into_inner());
            match value {
                Some(v) => t.insert(guid, v),
                None => t.remove(&guid),
            }
        };
        drop(old);
    }

    /// SetPrivateDataInterface: the object holds a reference to `data` under `guid`.
    pub(crate) fn set_private(&self, guid: u128, data: Option<IUnknown>) {
        self.keep(guid, data.map(Private::Interface));
    }

    /// SetPrivateData: a copy of `data` kept under `guid` (None: nothing kept).
    pub(crate) fn set_private_bytes(&self, guid: u128, data: Option<&[u8]>) {
        self.keep(guid, data.map(|d| Private::Bytes(d.to_vec())));
    }

    /// GetPrivateData's answer: the bytes kept under `guid`; for a reference kept there, the
    /// COM pointer's eight bytes, one more reference taken for the caller (as Direct3D does).
    /// `room` is the caller's buffer size, None when it only asks for the size: the bytes are
    /// given (and a reference taken) only when they fit.
    pub(crate) fn private(&self, guid: u128, room: Option<usize>) -> Option<(usize, Option<Vec<u8>>)> {
        let t = self.private.lock().unwrap_or_else(|e| e.into_inner());
        Some(match t.get(&guid)? {
            Private::Bytes(b) => (b.len(), room.filter(|&r| r >= b.len()).map(|_| b.clone())),
            Private::Interface(u) => (8, room.filter(|&r| r >= 8).map(|_| (u.clone().into_raw() as usize).to_le_bytes().to_vec())),
        })
    }

    /// The name SetName gave the object; empty: none.
    pub(crate) fn name(&self) -> String {
        match self.private(NAME_KEY, Some(usize::MAX)) {
            Some((_, Some(b))) => String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
            _ => String::new(),
        }
    }
}

impl std::fmt::Debug for Object {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kind = match &self.kind {
            Kind::Device { .. } => "device",
            Kind::Heap { .. } => "heap",
            Kind::Resource { .. } => "resource",
            Kind::DescriptorHeap { .. } => "descriptor heap",
            Kind::Fence { .. } => "fence",
            Kind::RootSignature { .. } => "root signature",
            Kind::PipelineState { .. } => "pipeline state",
            Kind::CommandQueue { .. } => "command queue",
            Kind::CommandAllocator { .. } => "command allocator",
            Kind::CommandList { .. } => "command list",
            Kind::CommandSignature { .. } => "command signature",
            Kind::QueryHeap { .. } => "query heap",
            Kind::PipelineLibrary { .. } => "pipeline library",
            Kind::Factory => "factory",
            Kind::Adapter { .. } => "adapter",
            Kind::Output => "output",
            Kind::SwapChain { .. } => "swap chain",
            Kind::AudioEndpoints => "audio endpoint enumerator",
            Kind::Blob { .. } => "blob",
            Kind::RootSignatureReader { .. } => "root signature deserializer",
            Kind::VersionedRootSignatureReader { .. } => "versioned root signature deserializer",
        };
        match self.name() {
            name if name.is_empty() => write!(f, "{kind} at {:p}", self),
            name => write!(f, "{kind} {name:?} at {:p}", self),
        }
    }
}

/// A counted reference to an object: the COM pointer itself (the object's address), so an
/// interface, which is one of these under a transparent wrapper, has a COM pointer's size and
/// bits (the runtime's code copies them into Direct3D's structures as such). The count is an
/// `Arc`'s: a clone is one more reference, as AddRef is, and the last drop destroys the object.
#[repr(transparent)]
pub(crate) struct Ref(NonNull<Object>);

// The object is shared as an `Arc` shares it; the same bounds hold.
unsafe impl Send for Ref where Arc<Object>: Send {}
unsafe impl Sync for Ref where Arc<Object>: Sync {}

impl Ref {
    /// The COM pointer.
    pub(crate) fn as_raw(&self) -> *mut c_void {
        self.0.as_ptr() as *mut c_void
    }
    /// A hold on the object that does not keep it alive: how the one device of the process
    /// is found again while it lives, and made anew once it is gone.
    pub(crate) fn weak(&self) -> Weak<Object> {
        let a = std::mem::ManuallyDrop::new(unsafe { Arc::from_raw(self.0.as_ptr() as *const Object) });
        Arc::downgrade(&a)
    }
    /// One more reference to the object behind `weak`, while it still lives.
    pub(crate) fn alive(weak: &Weak<Object>) -> Option<Ref> {
        weak.upgrade().map(|a| Ref(unsafe { NonNull::new_unchecked(Arc::into_raw(a) as *mut Object) }))
    }
    /// The same object?
    pub(crate) fn same(&self, other: &Ref) -> bool {
        self.0 == other.0
    }
}
impl Clone for Ref {
    fn clone(&self) -> Self {
        unsafe { Arc::increment_strong_count(self.0.as_ptr()) };
        Ref(self.0)
    }
}
impl Drop for Ref {
    fn drop(&mut self) {
        unsafe { Arc::decrement_strong_count(self.0.as_ptr()) };
    }
}
impl std::ops::Deref for Ref {
    type Target = Object;
    fn deref(&self) -> &Object {
        unsafe { self.0.as_ref() }
    }
}
impl std::fmt::Debug for Ref {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (**self).fmt(f)
    }
}

/// One more reference to `object`, with no type.
pub(crate) fn unknown(object: &Ref) -> IUnknown {
    unsafe { IUnknown::from_raw(object.clone().into_raw()) }
}
impl Ref {
    /// The COM pointer, the reference going with it.
    pub(crate) fn into_raw(self) -> *mut c_void {
        let raw = self.as_raw();
        std::mem::forget(self);
        raw
    }
}

/// `unknown` as a typed reference to this crate's object behind it, when it is one and its
/// kind is one `answers` accepts: the reference passes from the one to the other.
pub(crate) fn typed(unknown: IUnknown, answers: fn(&Kind) -> bool) -> Option<Ref> {
    let object = unknown.ours()?;
    answers(&object.kind).then(|| Ref(unsafe { NonNull::new_unchecked(unknown.into_raw() as *mut Object) }))
}

// ---- The root of every table of ours: IUnknown's three functions. ----

/// QueryInterface on one of this crate's objects: `IUnknown` and the interfaces of the
/// object's kind answer, with one more reference; any other is E_NOINTERFACE and a null.
unsafe extern "system" fn query_interface(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    let object = unsafe { &*(this as *const Object) };
    let iid = unsafe { *iid };
    let known = iid == IUnknown::IID || {
        use crate::Win32::{Graphics::{Direct3D12, Dxgi}, Media::Audio};
        Direct3D12::ANSWERS.iter().chain(Direct3D12::ANSWERS_MORE).chain(Direct3D12::ANSWERS_READERS).chain(crate::Win32::Graphics::Direct3D::ANSWERS).chain(Dxgi::ANSWERS).chain(Dxgi::ANSWERS_MORE).chain(Audio::ANSWERS)
    }
    .any(|(i, answers)| *i == iid && answers(&object.kind));
    unsafe {
        if known {
            add_ref(this);
            *out = this;
            S_OK
        } else {
            *out = std::ptr::null_mut();
            E_NOINTERFACE
        }
    }
}
/// AddRef: one more reference; the answer is the count after it (a figure for diagnosis, as
/// COM says: another thread may have changed it already).
pub(crate) unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
    unsafe {
        Arc::increment_strong_count(this as *const Object);
        let a = std::mem::ManuallyDrop::new(Arc::from_raw(this as *const Object));
        Arc::strong_count(&a) as u32
    }
}
/// Release: one reference given back; the answer is the count left, and at 0 the object is
/// destroyed (its private references given back, its children's hold on their device let go).
pub(crate) unsafe extern "system" fn release(this: *mut c_void) -> u32 {
    unsafe {
        let a = Arc::from_raw(this as *const Object);
        let left = Arc::strong_count(&a) as u32 - 1;
        drop(a);
        left
    }
}

/// The root's three functions in Windows' own calling convention, for the tables of the
/// objects that code built for Windows calls itself (a blob and a root-signature reader, handed
/// to the game): on Linux the other tables' "system" convention is this system's, which is not
/// the one that code calls with. (Rust code reaches these objects by their methods, and
/// `IUnknown`'s count of one of ours goes straight to `add_ref` and `release`.)
#[repr(C)]
#[doc(hidden)]
pub struct IUnknown_Vtbl_Windows {
    pub QueryInterface: unsafe extern "win64" fn(this: *mut c_void, iid: *const GUID, interface: *mut *mut c_void) -> HRESULT,
    pub AddRef: unsafe extern "win64" fn(this: *mut c_void) -> u32,
    pub Release: unsafe extern "win64" fn(this: *mut c_void) -> u32,
}
impl IUnknown_Vtbl_Windows {
    pub(crate) const OURS: Self = Self {
        QueryInterface: {
            unsafe extern "win64" fn f(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
                unsafe { query_interface(this, iid, out) }
            }
            f
        },
        AddRef: {
            unsafe extern "win64" fn f(this: *mut c_void) -> u32 {
                unsafe { add_ref(this) }
            }
            f
        },
        Release: {
            unsafe extern "win64" fn f(this: *mut c_void) -> u32 {
                unsafe { release(this) }
            }
            f
        },
    };
}

/// The table of an object whose interfaces have no slot of their own spelled here (DXGI's
/// objects and the audio endpoint enumerator): the root's three functions.
pub(crate) static ROOT_TABLE: IUnknown_Vtbl = IUnknown_Vtbl::OURS;

impl IUnknown_Vtbl {
    /// The root's three functions for one of this crate's objects.
    pub(crate) const OURS: Self = Self { QueryInterface: query_interface, AddRef: add_ref, Release: release };
}

/// GetPrivateData's work for a table's slot: see `Object::private`. With no buffer, the size
/// kept is written to `*size`; with one too small, the size and DXGI_ERROR_MORE_DATA.
pub(crate) unsafe extern "system" fn get_private_data(this: *mut c_void, guid: *const GUID, size: *mut u32, data: *mut c_void) -> HRESULT {
    if guid.is_null() || size.is_null() {
        return E_POINTER;
    }
    let object = unsafe { &*(this as *const Object) };
    let room = (!data.is_null()).then(|| unsafe { *size } as usize);
    match object.private(unsafe { *guid }.to_u128(), room) {
        None => {
            unsafe { *size = 0 };
            DXGI_ERROR_NOT_FOUND
        }
        Some((n, bytes)) => {
            unsafe { *size = n as u32 };
            match bytes {
                Some(b) => {
                    unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), data as *mut u8, b.len()) };
                    S_OK
                }
                None if data.is_null() => S_OK,
                None => DXGI_ERROR_MORE_DATA,
            }
        }
    }
}

/// A slot of a table whose signature is not spelled in this crate, since nothing in the
/// runtime calls it through the table. It is not yet written over Vulkan either: a call
/// (which only code indexing the table by number could make) ends the run with its name.
pub type UnspelledSlot = unsafe extern "system" fn() -> usize;

/// The end of a run that called an unspelled slot.
pub(crate) fn unspelled_slot(name: &str) -> ! {
    eprintln!("facade: {name} was called through its table: the slot is not yet written over Vulkan, and its signature is not spelled (crates/facade): the run ends here");
    std::process::abort()
}

/// An unspelled slot's function, which names the method.
macro_rules! unspelled {
    ($name:literal) => {{
        unsafe extern "system" fn f() -> usize {
            $crate::object::unspelled_slot($name)
        }
        f
    }};
}
pub(crate) use unspelled;

/// A spelled slot's function for a method not yet written over Vulkan, named `$name`: it
/// does nothing but say so once on the error stream (`work::owed`), and answers E_NOTIMPL
/// where the method has a result code, else a zero value, which claims nothing (no address,
/// no size, nothing completed).
macro_rules! not_written {
    ($name:literal, ($($t:ty),*)) => {{
        unsafe extern "system" fn f($(_: $t),*) {
            $crate::work::owed!($name);
        }
        f
    }};
    ($name:literal, ($($t:ty),*) -> HRESULT) => {{
        unsafe extern "system" fn f($(_: $t),*) -> $crate::core::HRESULT {
            $crate::work::owed!($name);
            $crate::core::HRESULT(0x8000_4001u32 as i32)
        }
        f
    }};
    ($name:literal, ($($t:ty),*) -> $r:ty) => {{
        unsafe extern "system" fn f($(_: $t),*) -> $r {
            $crate::work::owed!($name);
            unsafe { std::mem::zeroed() }
        }
        f
    }};
}
pub(crate) use not_written;

/// An interface of ours: its name, its identifier (Microsoft's own), the kinds of object that
/// answer it, the interfaces it derives from, and the one it gives its methods to (`Deref`,
/// as the bindings do, so a device's methods can be called on an `ID3D12Device3`).
macro_rules! interface {
    ($(#[$m:meta])* $name:ident, $iid:literal, kinds: [$($kind:ident),+], bases: [$($base:ty),*] $(, parent: $parent:ty)?, vtable: $vt:ty) => {
        $(#[$m])*
        #[repr(transparent)]
        #[derive(Clone)]
        pub struct $name(pub(crate) $crate::object::Ref);

        impl $name {
            /// Whether an object of this kind has the interface.
            pub(crate) fn answered_by(kind: &$crate::object::Kind) -> bool {
                matches!(kind, $($crate::object::Kind::$kind { .. })|+)
            }
        }
        impl $crate::core::Interface for $name {
            const IID: $crate::core::GUID = $crate::core::GUID::from_u128($iid);
            type Vtable = $vt;
            fn as_raw(&self) -> *mut std::ffi::c_void {
                self.0.as_raw()
            }
            fn unknown(&self) -> $crate::core::IUnknown {
                $crate::object::unknown(&self.0)
            }
            fn from_unknown(unknown: $crate::core::IUnknown) -> Option<Self> {
                $crate::object::typed(unknown, Self::answered_by).map($name)
            }
            unsafe fn from_raw_borrowed(raw: &*mut std::ffi::c_void) -> Option<&Self> {
                // An interface is one non-null COM pointer under transparent wrappers.
                if raw.is_null() { None } else { Some(unsafe { &*(raw as *const *mut std::ffi::c_void as *const Self) }) }
            }
        }
        impl $crate::core::CanInto<$crate::core::IUnknown> for $name {}
        impl From<$name> for $crate::core::IUnknown {
            fn from(value: $name) -> Self {
                unsafe { $crate::core::IUnknown::from_raw(value.0.into_raw()) }
            }
        }
        impl From<&$name> for $crate::core::IUnknown {
            fn from(value: &$name) -> Self {
                $crate::object::unknown(&value.0)
            }
        }
        $(impl $crate::core::CanInto<$base> for $name {})*
        $(
            impl std::ops::Deref for $name {
                type Target = $parent;
                fn deref(&self) -> &$parent {
                    // Both are one COM pointer under transparent wrappers: the same reference,
                    // read as the interface this one derives from.
                    unsafe { &*(self as *const Self as *const $parent) }
                }
            }
        )?
        impl PartialEq for $name {
            /// The same object, as COM compares identities.
            fn eq(&self, other: &Self) -> bool {
                self.0.same(&other.0)
            }
        }
        impl Eq for $name {}
        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}({:?})", stringify!($name), self.0)
            }
        }
    };
}
pub(crate) use interface;

/// A value that cannot exist: what stands behind an interface or class no object of which can
/// be made yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Never {}

/// An interface of a subsystem not yet written for Linux: its name and its identifier
/// (Microsoft's own) exist, so the runtime's code that names it compiles and can ask for it,
/// but nothing can make one, and no object answers a cast to it. Its methods are written
/// beside it with the bindings' signatures; none can be reached (there is no `self` to call
/// them on), which the compiler checks: each body is `match self.0 {}`.
macro_rules! absent_interface {
    ($(#[$m:meta])* $name:ident, $iid:literal, bases: [$($base:ty),*]) => {
        $(#[$m])*
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct $name(pub(crate) $crate::object::Never);

        impl $crate::core::Interface for $name {
            const IID: $crate::core::GUID = $crate::core::GUID::from_u128($iid);
            type Vtable = $crate::core::IUnknown_Vtbl;
            fn as_raw(&self) -> *mut std::ffi::c_void {
                match self.0 {}
            }
            fn unknown(&self) -> $crate::core::IUnknown {
                match self.0 {}
            }
            fn from_unknown(_: $crate::core::IUnknown) -> Option<Self> {
                None
            }
            unsafe fn from_raw_borrowed(_: &*mut std::ffi::c_void) -> Option<&Self> {
                None
            }
        }
        impl $crate::core::CanInto<$crate::core::IUnknown> for $name {}
        $(impl $crate::core::CanInto<$base> for $name {})*
    };
}
pub(crate) use absent_interface;

/// A WinRT class of a subsystem not yet written for Linux: the name exists, nothing can make
/// one (its maker says so), and so its methods cannot be reached.
macro_rules! absent_class {
    ($($(#[$m:meta])* $name:ident;)*) => {
        $($(#[$m])* #[derive(Clone, Debug, PartialEq, Eq)] pub struct $name(pub(crate) $crate::object::Never);)*
    };
}
pub(crate) use absent_class;
