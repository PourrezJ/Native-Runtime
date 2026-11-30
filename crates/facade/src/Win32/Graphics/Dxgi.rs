//! `windows::Win32::Graphics::Dxgi`: the factory, the adapters, the outputs and the swap
//! chain, by name and layout.
//!
//! Written over Vulkan: the factory and its one adapter, which is the process's card
//! (`crate::card::shared`: this port opens one card for the process, the one
//! `ONYX_VK_CARD` names or `vk` chooses, so that card is the list of adapters); the
//! adapter's description and its memory figures; and a swap chain on a window
//! (`crate::swap`: DXGI's buffers are textures of this crate's own, and a present copies the
//! current one to the window's Vulkan swap chain). Outputs, full-screen modes and frame
//! statistics are NOT YET WRITTEN OVER VULKAN and answer E_NOTIMPL by name.

use crate::core::{Error, Interface, Result};
use crate::object::{absent_interface, interface, Kind, Object};
use crate::Win32::Foundation::{E_INVALIDARG, HANDLE, LUID};
use std::sync::Mutex;

pub mod Common;

flags! {
    DXGI_CREATE_FACTORY_FLAGS(u32);
}
newtypes! {
    DXGI_MEMORY_SEGMENT_GROUP(i32);
}
values! { DXGI_CREATE_FACTORY_FLAGS:
    DXGI_CREATE_FACTORY_DEBUG = 1,
}
values! { DXGI_MEMORY_SEGMENT_GROUP:
    DXGI_MEMORY_SEGMENT_GROUP_LOCAL = 0,
    DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL = 1,
}

/// An adapter's name, identifiers and memory.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DXGI_ADAPTER_DESC {
    pub Description: [u16; 128],
    pub VendorId: u32,
    pub DeviceId: u32,
    pub SubSysId: u32,
    pub Revision: u32,
    pub DedicatedVideoMemory: usize,
    pub DedicatedSystemMemory: usize,
    pub SharedSystemMemory: usize,
    pub AdapterLuid: LUID,
}
impl Default for DXGI_ADAPTER_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

/// One memory segment group's budget and use, as Windows reports them for a process.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DXGI_QUERY_VIDEO_MEMORY_INFO {
    pub Budget: u64,
    pub CurrentUsage: u64,
    pub AvailableForReservation: u64,
    pub CurrentReservation: u64,
}

interface!(IDXGIObject, 0xaec22fb8_76f3_4639_9be0_28eb43a67a2e, kinds: [Factory, Adapter, Output, SwapChain], bases: [], vtable: crate::core::IUnknown_Vtbl);
interface!(IDXGIFactory, 0x7b7166ec_21c7_44ae_b21a_c9ae321ae369, kinds: [Factory], bases: [IDXGIObject], parent: IDXGIObject, vtable: crate::core::IUnknown_Vtbl);
interface!(IDXGIFactory1, 0x770aae78_f26f_4dba_a829_253c83d1b387, kinds: [Factory], bases: [IDXGIObject, IDXGIFactory], parent: IDXGIFactory, vtable: crate::core::IUnknown_Vtbl);
interface!(IDXGIFactory2, 0x50c83a1c_e072_4c48_87b0_3630fa36a6d0, kinds: [Factory], bases: [IDXGIObject, IDXGIFactory, IDXGIFactory1], parent: IDXGIFactory1, vtable: crate::core::IUnknown_Vtbl);
interface!(IDXGIFactory3, 0x25483823_cd46_4c7d_86ca_47aa95b837bd, kinds: [Factory], bases: [IDXGIObject, IDXGIFactory, IDXGIFactory1, IDXGIFactory2], parent: IDXGIFactory2, vtable: crate::core::IUnknown_Vtbl);
interface!(IDXGIFactory4, 0x1bc6ea02_ef36_464f_bf0c_21ca39e5168a, kinds: [Factory], bases: [IDXGIObject, IDXGIFactory, IDXGIFactory1, IDXGIFactory2, IDXGIFactory3], parent: IDXGIFactory3, vtable: crate::core::IUnknown_Vtbl);
interface!(IDXGIAdapter, 0x2411e7e1_12ac_4ccf_bd14_9798e8534dc0, kinds: [Adapter], bases: [IDXGIObject], parent: IDXGIObject, vtable: crate::core::IUnknown_Vtbl);
interface!(IDXGIAdapter1, 0x29038f61_3839_4626_91fd_086879011a05, kinds: [Adapter], bases: [IDXGIObject, IDXGIAdapter], parent: IDXGIAdapter, vtable: crate::core::IUnknown_Vtbl);
interface!(IDXGIAdapter2, 0x0aa1ae0a_fa0e_4b84_8644_e05ff8e5acb5, kinds: [Adapter], bases: [IDXGIObject, IDXGIAdapter, IDXGIAdapter1], parent: IDXGIAdapter1, vtable: crate::core::IUnknown_Vtbl);
interface!(IDXGIAdapter3, 0x645967a4_1392_4310_a798_8053ce3e93fd, kinds: [Adapter], bases: [IDXGIObject, IDXGIAdapter, IDXGIAdapter1, IDXGIAdapter2], parent: IDXGIAdapter2, vtable: crate::core::IUnknown_Vtbl);

/// The factory: the object that lists the adapters. It needs nothing of the card itself (the
/// card is opened when an adapter is first asked for), and the debug flag asks for a checking
/// layer that is not written, which changes nothing here. E_NOINTERFACE for an interface a
/// factory has not.
pub unsafe fn CreateDXGIFactory2<T: Interface>(_flags: DXGI_CREATE_FACTORY_FLAGS) -> Result<T> {
    IDXGIFactory(Object::new(Kind::Factory)).cast()
}

/// DXGI's flag for an adapter that is software (DXGI_ADAPTER_FLAG_SOFTWARE).
const DXGI_ADAPTER_FLAG_SOFTWARE: u32 = 2;

/// An adapter object over the process's card, through the interface asked. DXGI_ERROR_NOT_FOUND,
/// with the reason as the error's text, when there is no card to open: then no adapter is listed.
fn the_adapter<T: Interface>() -> Result<T> {
    let card = crate::card::shared().map_err(|e| Error::new(DXGI_ERROR_NOT_FOUND, e))?;
    IDXGIAdapter(Object::new(Kind::Adapter { card, budget_events: Mutex::new(Vec::new()) })).cast()
}

impl IDXGIFactory {
    /// Adapter 0 is the process's card, and there is no other: DXGI_ERROR_NOT_FOUND for any
    /// other index, as DXGI ends its list, and for 0 when no card can be opened.
    pub unsafe fn EnumAdapters(&self, adapter: u32) -> Result<IDXGIAdapter> {
        if adapter != 0 {
            return Err(Error::from_hresult(DXGI_ERROR_NOT_FOUND));
        }
        the_adapter()
    }
}

impl IDXGIFactory4 {
    /// The adapter whose identifier is `adapterluid`: the process's card when it is that
    /// card's (`ID3D12Device::GetAdapterLuid` gives it), else DXGI_ERROR_NOT_FOUND.
    pub unsafe fn EnumAdapterByLuid<T: Interface>(&self, adapterluid: LUID) -> Result<T> {
        let card = crate::card::shared().map_err(|e| Error::new(DXGI_ERROR_NOT_FOUND, e))?;
        if crate::card::luid(&card) != adapterluid {
            return Err(Error::from_hresult(DXGI_ERROR_NOT_FOUND));
        }
        the_adapter()
    }
    /// Windows' software adapter (WARP) is a software Direct3D, and there is none here. Its
    /// Vulkan counterpart is a software renderer such as Mesa's llvmpipe: when that is the
    /// card the process opened (`ONYX_VK_CARD=llvmpipe`, or a machine with no other), it is
    /// the answer. With a real card opened the answer is DXGI_ERROR_NOT_FOUND, saying so: the
    /// process has one card, and a second one is not opened beside it.
    pub unsafe fn EnumWarpAdapter<T: Interface>(&self) -> Result<T> {
        let card = crate::card::shared().map_err(|e| Error::new(DXGI_ERROR_NOT_FOUND, e))?;
        if !card.facts().software {
            return Err(Error::new(DXGI_ERROR_NOT_FOUND, format!("no software adapter: the process's card is {}, and there is no software Direct3D here (ONYX_VK_CARD=llvmpipe opens Mesa's software renderer as the card)", card.name())));
        }
        the_adapter()
    }
}

/// The card behind an adapter object, and the events registered on it.
fn behind(adapter: &crate::object::Ref) -> (&vk::Card, &Mutex<Vec<(u32, isize)>>) {
    match &adapter.kind {
        Kind::Adapter { card, budget_events } => (card, budget_events),
        _ => unreachable!("an IDXGIAdapter is made over an adapter object only"),
    }
}

/// The card's description, as DXGI's fields:
/// - the name: Vulkan's device name, as UTF-16 (cut at 127 units);
/// - the vendor and device identifiers: Vulkan's (PCI's, for a real card);
/// - the subsystem and the revision: Vulkan does not tell them, so 0;
/// - DedicatedVideoMemory: for a discrete card, the sizes of its device-local heaps together
///   (the card's own memory); for an integrated card or a software renderer 0, since what
///   they call device-local is the system's memory;
/// - DedicatedSystemMemory: 0 (Vulkan has no such thing);
/// - SharedSystemMemory: the sizes of the heaps that are system memory together (for a
///   discrete card those not device-local; else all of them);
/// - the identifier: `crate::card::luid`; the software flag: Vulkan's device type "CPU".
fn described(card: &vk::Card) -> DXGI_ADAPTER_DESC1 {
    let f = card.facts();
    let mut d = DXGI_ADAPTER_DESC1 { VendorId: f.vendor_id, DeviceId: f.device_id, AdapterLuid: crate::card::luid(card), Flags: if f.software { DXGI_ADAPTER_FLAG_SOFTWARE } else { 0 }, ..Default::default() };
    for (to, from) in d.Description[..127].iter_mut().zip(card.name().encode_utf16()) {
        *to = from;
    }
    let heaps = card.budget();
    let sum = |own: bool| heaps.iter().filter(|h| h.device_local == own).map(|h| h.size).sum::<u64>() as usize;
    (d.DedicatedVideoMemory, d.SharedSystemMemory) = if f.discrete { (sum(true), sum(false)) } else { (0, sum(true) + sum(false)) };
    d
}

impl IDXGIAdapter {
    /// The card's name, identifiers and memory (`described` says where each field comes from).
    pub unsafe fn GetDesc(&self) -> Result<DXGI_ADAPTER_DESC> {
        let d = described(behind(&self.0).0);
        Ok(DXGI_ADAPTER_DESC { Description: d.Description, VendorId: d.VendorId, DeviceId: d.DeviceId, SubSysId: d.SubSysId, Revision: d.Revision, DedicatedVideoMemory: d.DedicatedVideoMemory, DedicatedSystemMemory: d.DedicatedSystemMemory, SharedSystemMemory: d.SharedSystemMemory, AdapterLuid: d.AdapterLuid })
    }
}

impl IDXGIAdapter3 {
    /// This process's budget and use of the card's memory, written to `pvideomemoryinfo`: the
    /// local group is the card's device-local heaps together, the non-local group its other
    /// heaps (system memory the card reaches; a card with none answers zeros there). The
    /// figures are the driver's own (VK_EXT_memory_budget: heapBudget and heapUsage) where it
    /// gives them; else the budget is the heaps' sizes and the use what this crate itself
    /// holds there (`vk::Card::budget`). There is no reservation over Vulkan
    /// (SetVideoMemoryReservation is not written): both reservation fields are 0.
    /// E_INVALIDARG for a node other than 0, a group DXGI has not, or no structure.
    pub unsafe fn QueryVideoMemoryInfo(&self, nodeindex: u32, memorysegmentgroup: DXGI_MEMORY_SEGMENT_GROUP, pvideomemoryinfo: *mut DXGI_QUERY_VIDEO_MEMORY_INFO) -> Result<()> {
        let local = match memorysegmentgroup {
            DXGI_MEMORY_SEGMENT_GROUP_LOCAL => true,
            DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL => false,
            _ => return Err(Error::from_hresult(E_INVALIDARG)),
        };
        if nodeindex != 0 || pvideomemoryinfo.is_null() {
            return Err(Error::from_hresult(E_INVALIDARG));
        }
        let heaps = behind(&self.0).0.budget();
        let of = |f: fn(&vk::HeapUse) -> u64| heaps.iter().filter(|h| h.device_local == local).map(f).sum::<u64>();
        // (cardmem) The driver's figure is all the process holds, its own allocations too; beside
        // it, what was allocated through us: the difference is the driver's (programs, page tables).
        let (ours_local, ours_other) = behind(&self.0).0.allocated();
        host::meter::gauge(if local { "facade: card memory allocated through vk::Card MB" } else { "facade: system memory allocated or imported through vk::Card MB" }, ((if local { ours_local } else { ours_other }) >> 20) as f64);
        if local {
            crate::census::gauges();
        }
        unsafe { *pvideomemoryinfo = DXGI_QUERY_VIDEO_MEMORY_INFO { Budget: of(|h| h.budget), CurrentUsage: of(|h| h.usage), AvailableForReservation: 0, CurrentReservation: 0 } };
        Ok(())
    }
    /// The event is taken and kept on the adapter under the number given back (the
    /// registration's cookie), and NO CHANGE IS EVER SIGNALLED YET: Vulkan has no notice of a
    /// budget change, and the watch that would read the budget on a clock and set the event
    /// is not written. A caller that also reads the budget on its own clock, as the memory
    /// crate does each second, loses nothing; one that only waits on the event would wait
    /// for ever. E_INVALIDARG for no handle.
    pub unsafe fn RegisterVideoMemoryBudgetChangeNotificationEvent(&self, hevent: HANDLE) -> Result<u32> {
        if hevent.0.is_null() {
            return Err(Error::from_hresult(E_INVALIDARG));
        }
        let mut events = behind(&self.0).1.lock().unwrap_or_else(|e| e.into_inner());
        let cookie = events.last().map_or(1, |e| e.0 + 1);
        events.push((cookie, hevent.0 as isize));
        Ok(cookie)
    }
}

/// The interfaces written by hand above that objects answer, for QueryInterface through an
/// object's table; with `ANSWERS_MORE`, all of this module's.
pub(crate) const ANSWERS: &[(crate::core::GUID, fn(&crate::object::Kind) -> bool)] = &[
    (<IDXGIObject as Interface>::IID, IDXGIObject::answered_by),
    (<IDXGIFactory as Interface>::IID, IDXGIFactory::answered_by),
    (<IDXGIFactory1 as Interface>::IID, IDXGIFactory1::answered_by),
    (<IDXGIFactory2 as Interface>::IID, IDXGIFactory2::answered_by),
    (<IDXGIFactory3 as Interface>::IID, IDXGIFactory3::answered_by),
    (<IDXGIFactory4 as Interface>::IID, IDXGIFactory4::answered_by),
    (<IDXGIAdapter as Interface>::IID, IDXGIAdapter::answered_by),
    (<IDXGIAdapter1 as Interface>::IID, IDXGIAdapter1::answered_by),
    (<IDXGIAdapter2 as Interface>::IID, IDXGIAdapter2::answered_by),
    (<IDXGIAdapter3 as Interface>::IID, IDXGIAdapter3::answered_by),
];

// ---- What the graphics crate names beyond the above: Direct3D's own definitions, as Microsoft's bindings spell them. ----
//
// Data is DXGI's own, with its layouts and numbers. Of the methods in this part, the adapter's
// description (`GetDesc1`), the adapters' list (`EnumAdapters1`) and the swap chain's
// (`CreateSwapChainForHwnd`, `GetBuffer`, `Present`, `GetCurrentBackBufferIndex`, the source
// size, the frame-latency object, the present count) are written; what is not answers
// E_NOTIMPL naming itself.

newtypes! {
    DXGI_FRAME_PRESENTATION_MODE(i32);
    DXGI_SCALING(i32);
    DXGI_SWAP_EFFECT(i32);
}
flags! {
    DXGI_MWA_FLAGS(u32);
    DXGI_PRESENT(u32);
    DXGI_SWAP_CHAIN_FLAG(i32);
    DXGI_USAGE(u32);
}
values! { DXGI_FRAME_PRESENTATION_MODE:
    DXGI_FRAME_PRESENTATION_MODE_COMPOSED = 0,
    DXGI_FRAME_PRESENTATION_MODE_NONE = 2,
    DXGI_FRAME_PRESENTATION_MODE_OVERLAY = 1,
}
values! { DXGI_MWA_FLAGS:
    DXGI_MWA_NO_ALT_ENTER = 2,
}
values! { DXGI_SCALING:
    DXGI_SCALING_STRETCH = 0,
}
values! { DXGI_SWAP_CHAIN_FLAG:
    DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT = 64,
}
values! { DXGI_SWAP_EFFECT:
    DXGI_SWAP_EFFECT_FLIP_DISCARD = 4,
}
values! { DXGI_USAGE:
    DXGI_USAGE_RENDER_TARGET_OUTPUT = 32,
}
pub const DXGI_ERROR_NOT_FOUND: crate::core::HRESULT = crate::core::HRESULT(0x887A0002_u32 as _);
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DXGI_ADAPTER_DESC1 {
    pub Description: [u16; 128],
    pub VendorId: u32,
    pub DeviceId: u32,
    pub SubSysId: u32,
    pub Revision: u32,
    pub DedicatedVideoMemory: usize,
    pub DedicatedSystemMemory: usize,
    pub SharedSystemMemory: usize,
    pub AdapterLuid: super::super::Foundation::LUID,
    pub Flags: u32,
}
impl Default for DXGI_ADAPTER_DESC1 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DXGI_FRAME_STATISTICS {
    pub PresentCount: u32,
    pub PresentRefreshCount: u32,
    pub SyncRefreshCount: u32,
    pub SyncQPCTime: i64,
    pub SyncGPUTime: i64,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DXGI_FRAME_STATISTICS_MEDIA {
    pub PresentCount: u32,
    pub PresentRefreshCount: u32,
    pub SyncRefreshCount: u32,
    pub SyncQPCTime: i64,
    pub SyncGPUTime: i64,
    pub CompositionMode: DXGI_FRAME_PRESENTATION_MODE,
    pub ApprovedPresentDuration: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DXGI_SWAP_CHAIN_DESC1 {
    pub Width: u32,
    pub Height: u32,
    pub Format: Common::DXGI_FORMAT,
    pub Stereo: crate::core::BOOL,
    pub SampleDesc: Common::DXGI_SAMPLE_DESC,
    pub BufferUsage: DXGI_USAGE,
    pub BufferCount: u32,
    pub Scaling: DXGI_SCALING,
    pub SwapEffect: DXGI_SWAP_EFFECT,
    pub AlphaMode: Common::DXGI_ALPHA_MODE,
    pub Flags: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DXGI_SWAP_CHAIN_FULLSCREEN_DESC {
    pub RefreshRate: Common::DXGI_RATIONAL,
    pub ScanlineOrdering: Common::DXGI_MODE_SCANLINE_ORDER,
    pub Scaling: Common::DXGI_MODE_SCALING,
    pub Windowed: crate::core::BOOL,
}

absent_interface!(
    /// A device as DXGI sees it. A name only: no object answers a cast to it.
    IDXGIDevice, 0x54ec77fa_1377_44e6_8c32_88fd5f44c84c, bases: [IDXGIObject]
);

interface!(IDXGIOutput, 0xae02eedb_c735_4690_8d52_5a8dc20213aa, kinds: [Output], bases: [IDXGIObject], parent: IDXGIObject, vtable: crate::core::IUnknown_Vtbl);

interface!(IDXGISwapChain3, 0x94d99bdb_f1f8_4ab0_b236_7da0170edab1, kinds: [SwapChain], bases: [IDXGIObject, IDXGIDeviceSubObject, IDXGISwapChain, IDXGISwapChain1, IDXGISwapChain2], parent: IDXGISwapChain2, vtable: crate::core::IUnknown_Vtbl);
impl IDXGISwapChain3 {
    /// The buffer the next present shows: DXGI's own count, the presents so far modulo the
    /// number of buffers (`crate::swap`).
    pub unsafe fn GetCurrentBackBufferIndex(&self) -> u32 {
        chain(&self.0).current()
    }
}

/// The swap chain behind its object.
fn chain(object: &crate::object::Ref) -> &crate::swap::Chain {
    match &object.kind {
        Kind::SwapChain { chain } => chain,
        _ => unreachable!("an IDXGISwapChain is made over a swap chain object only"),
    }
}

interface!(IDXGIDeviceSubObject, 0x3d3e0379_f9de_4d58_bb6c_18d62992f1a6, kinds: [SwapChain], bases: [IDXGIObject], parent: IDXGIObject, vtable: crate::core::IUnknown_Vtbl);

interface!(IDXGISwapChain, 0x310d36a0_d2e7_4c0a_aa04_6a9d23b8886a, kinds: [SwapChain], bases: [IDXGIObject, IDXGIDeviceSubObject], parent: IDXGIDeviceSubObject, vtable: crate::core::IUnknown_Vtbl);
impl IDXGISwapChain {
    /// How many presents the swap chain has handed to the system.
    pub unsafe fn GetLastPresentCount(&self) -> crate::core::Result<u32> {
        Ok(chain(&self.0).presents())
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is written. (DXGI answers with
    /// counts of the display's refreshes and the time of one; Vulkan's swap chain has no
    /// such count to answer from, and none is made up.)
    pub unsafe fn GetFrameStatistics(&self, _pstats: *mut DXGI_FRAME_STATISTICS) -> crate::core::Result<()> {
        Err(crate::core::Error::not_yet("IDXGISwapChain::GetFrameStatistics"))
    }

    /// One of the swap chain's buffers: a texture of this crate's own, a render target of
    /// the chain's format and size in the present state (`crate::swap`). DXGI_ERROR_INVALID_CALL
    /// for an index the chain has no buffer for; E_NOINTERFACE for an interface a resource has not.
    pub unsafe fn GetBuffer<T>(&self, buffer: u32) -> crate::core::Result<T>
    where
        T: crate::core::Interface,
    {
        chain(&self.0).buffer(buffer).ok_or_else(|| Error::new(crate::swap::DXGI_ERROR_INVALID_CALL, format!("GetBuffer: the swap chain has no buffer {buffer}")))?.cast()
    }

    /// The current buffer's shown part copied to the window's next picture and handed to the
    /// system, after what the swap chain's queue was asked before; the call waits for that
    /// (`crate::swap` says how, and what a sync interval means here). The flags are not
    /// used (none of DXGI's present flags is written: a test-only present or one that may
    /// tear is shown as any other). S_OK when shown; the device's removal code when the card
    /// has stopped taking work; E_FAIL, with the reason printed, when Vulkan refuses.
    pub unsafe fn Present(&self, syncinterval: u32, _flags: DXGI_PRESENT) -> crate::core::HRESULT {
        chain(&self.0).present(syncinterval)
    }
}

interface!(IDXGISwapChain1, 0x790a45f7_0d42_4876_983a_0a55cfe6f4aa, kinds: [SwapChain], bases: [IDXGIObject, IDXGIDeviceSubObject, IDXGISwapChain], parent: IDXGISwapChain, vtable: crate::core::IUnknown_Vtbl);

interface!(IDXGISwapChain2, 0xa8be2ac4_199f_4946_b331_79599fb98de7, kinds: [SwapChain], bases: [IDXGIObject, IDXGIDeviceSubObject, IDXGISwapChain, IDXGISwapChain1], parent: IDXGISwapChain1, vtable: crate::core::IUnknown_Vtbl);
impl IDXGISwapChain2 {
    /// The event that is set when the next frame may start: set to begin with, and after
    /// each present has been handed over (an event of `win`'s, reset by the wait that takes
    /// it). Null for a swap chain not made with the waitable-object flag, as DXGI gives none.
    /// The swap chain closes it when it goes.
    pub unsafe fn GetFrameLatencyWaitableObject(&self) -> super::super::Foundation::HANDLE {
        HANDLE(chain(&self.0).waitable() as *mut std::ffi::c_void)
    }

    /// The part of the buffers, from their top left, that a present shows on the whole
    /// window. E_INVALIDARG for a size of 0 or larger than the buffers.
    pub unsafe fn SetSourceSize(&self, width: u32, height: u32) -> crate::core::Result<()> {
        chain(&self.0).set_source(width, height)
    }

    /// The part of the buffers a present shows (the buffers' whole size until SetSourceSize).
    pub unsafe fn GetSourceSize(&self, pwidth: *mut u32, pheight: *mut u32) -> crate::core::Result<()> {
        let (w, h) = chain(&self.0).source();
        unsafe {
            if !pwidth.is_null() {
                *pwidth = w;
            }
            if !pheight.is_null() {
                *pheight = h;
            }
        }
        Ok(())
    }
}

absent_interface!(
    /// A swap chain's frame statistics for media. A name only: no swap chain answers a cast to it.
    IDXGISwapChainMedia, 0xdd95b90b_f05f_4f6a_bd65_25bfb264bd84, bases: []
);
impl IDXGISwapChainMedia {
    pub unsafe fn GetFrameStatisticsMedia(&self, _pstats: *mut DXGI_FRAME_STATISTICS_MEDIA) -> crate::core::Result<()> {
        match self.0 {}
    }
}

impl IDXGIAdapter1 {
    /// The card's name, identifiers and memory, and whether it is a software renderer
    /// (`described` says where each field comes from).
    pub unsafe fn GetDesc1(&self) -> crate::core::Result<DXGI_ADAPTER_DESC1> {
        Ok(described(behind(&self.0).0))
    }
}

impl IDXGIAdapter {
    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn CheckInterfaceSupport(&self, _interfacename: *const crate::core::GUID) -> crate::core::Result<i64> {
        Err(crate::core::Error::not_yet("IDXGIAdapter::CheckInterfaceSupport"))
    }
}

impl IDXGIFactory2 {
    /// A swap chain on a window, presenting through the command queue given as `pdevice`
    /// (Direct3D 12's way: the device argument is the queue). `crate::swap` says what the
    /// chain is over Vulkan. A full-screen description asks for a mode that is not written:
    /// E_NOTIMPL by name unless it asks for a window; no output can be given to restrict to.
    /// E_INVALIDARG for no description, a `pdevice` that is not one of this crate's command
    /// queues with a thread, a handle that is no window's, or a description DXGI's flip
    /// model does not take; DXGI_ERROR_UNSUPPORTED, with the reason, when the card cannot
    /// show on the window (no surface or swap chain extension, or a surface it cannot use).
    pub unsafe fn CreateSwapChainForHwnd<P0, P4>(&self, pdevice: P0, hwnd: super::super::Foundation::HWND, pdesc: *const DXGI_SWAP_CHAIN_DESC1, pfullscreendesc: Option<*const DXGI_SWAP_CHAIN_FULLSCREEN_DESC>, _prestricttooutput: P4) -> crate::core::Result<IDXGISwapChain1>
    where
        P0: crate::core::Param<crate::core::IUnknown>,
        P4: crate::core::Param<IDXGIOutput>,
    {
        let Some(desc) = (unsafe { pdesc.as_ref() }) else { return Err(Error::new(E_INVALIDARG, "CreateSwapChainForHwnd: no description")) };
        if pfullscreendesc.and_then(|f| unsafe { f.as_ref() }).is_some_and(|f| !f.Windowed.as_bool()) {
            return Err(Error::not_yet("IDXGIFactory2::CreateSwapChainForHwnd of a full-screen swap chain"));
        }
        let queue = pdevice.param().and_then(|u| u.cast::<crate::Win32::Graphics::Direct3D12::ID3D12CommandQueue>().ok()).filter(|q| q.queue().is_some());
        let Some(queue) = queue else { return Err(Error::new(E_INVALIDARG, "CreateSwapChainForHwnd: the device given is not a Direct3D 12 command queue")) };
        let device = queue.0.device().expect("a queue has its device").clone();
        let chain = crate::swap::Chain::new(&device, queue, hwnd.0 as isize, desc)?;
        IDXGISwapChain(Object::new(Kind::SwapChain { chain })).cast()
    }
}

impl IDXGIFactory {
    /// How DXGI is to treat a window's own keys: the one thing it would do by itself is
    /// switch to full screen at Alt+Enter, and nothing here ever does that (no full-screen
    /// mode and no keyboard are written), so every flag is already kept. E_INVALIDARG for a
    /// handle that is no window's.
    pub unsafe fn MakeWindowAssociation(&self, windowhandle: super::super::Foundation::HWND, _flags: DXGI_MWA_FLAGS) -> crate::core::Result<()> {
        if win::window::styles(windowhandle.0 as isize).is_none() {
            return Err(Error::from_hresult(E_INVALIDARG));
        }
        Ok(())
    }
}

impl IDXGIFactory1 {
    /// As `IDXGIFactory::EnumAdapters`: adapter 0 is the process's card, and there is no other.
    pub unsafe fn EnumAdapters1(&self, adapter: u32) -> crate::core::Result<IDXGIAdapter1> {
        if adapter != 0 {
            return Err(Error::from_hresult(DXGI_ERROR_NOT_FOUND));
        }
        the_adapter()
    }
}

/// The interfaces above that objects answer, for QueryInterface through an object's table.
pub(crate) const ANSWERS_MORE: &[(crate::core::GUID, fn(&crate::object::Kind) -> bool)] = &[
    (<IDXGIOutput as crate::core::Interface>::IID, IDXGIOutput::answered_by),
    (<IDXGISwapChain3 as crate::core::Interface>::IID, IDXGISwapChain3::answered_by),
    (<IDXGIDeviceSubObject as crate::core::Interface>::IID, IDXGIDeviceSubObject::answered_by),
    (<IDXGISwapChain as crate::core::Interface>::IID, IDXGISwapChain::answered_by),
    (<IDXGISwapChain1 as crate::core::Interface>::IID, IDXGISwapChain1::answered_by),
    (<IDXGISwapChain2 as crate::core::Interface>::IID, IDXGISwapChain2::answered_by),
];
// ---- The end of the graphics crate's definitions. ----

// DXGI's own sizes on a 64-bit system: a wrong field in the definitions above fails the build.
const _: () = assert!(size_of::<DXGI_SWAP_CHAIN_DESC1>() == 48 && size_of::<DXGI_ADAPTER_DESC1>() == 312 && size_of::<DXGI_ADAPTER_DESC>() == 304);
