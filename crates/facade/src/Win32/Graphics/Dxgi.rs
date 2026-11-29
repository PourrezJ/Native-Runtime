//! `windows::Win32::Graphics::Dxgi`: the factory, the adapters, the outputs and the swap
//! chain, by name and layout. No factory can be made yet (`CreateDXGIFactory2` says so), so
//! the methods below are not reached by a run; each is answered E_NOTIMPL until it is written
//! over Vulkan.

use crate::core::{Error, Interface, Result};
use crate::object::{absent_interface, interface};
use crate::Win32::Foundation::{HANDLE, LUID};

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

/// Not yet written over Vulkan: no factory is made, and the answer is E_NOTIMPL. (It will
/// list the cards Vulkan sees, as `vk::Card::open` chooses among them.)
pub unsafe fn CreateDXGIFactory2<T: Interface>(_flags: DXGI_CREATE_FACTORY_FLAGS) -> Result<T> {
    Err(Error::not_yet("CreateDXGIFactory2"))
}

impl IDXGIFactory {
    /// Not yet written over Vulkan: E_NOTIMPL, whatever the index.
    pub unsafe fn EnumAdapters(&self, _adapter: u32) -> Result<IDXGIAdapter> {
        Err(Error::not_yet("IDXGIFactory::EnumAdapters"))
    }
}

impl IDXGIFactory4 {
    /// Not yet written over Vulkan: E_NOTIMPL.
    pub unsafe fn EnumAdapterByLuid<T: Interface>(&self, _adapterluid: LUID) -> Result<T> {
        Err(Error::not_yet("IDXGIFactory4::EnumAdapterByLuid"))
    }
    /// Not yet written over Vulkan: E_NOTIMPL. (Windows' software adapter has a Vulkan
    /// counterpart, a software renderer such as llvmpipe; choosing it is not written.)
    pub unsafe fn EnumWarpAdapter<T: Interface>(&self) -> Result<T> {
        Err(Error::not_yet("IDXGIFactory4::EnumWarpAdapter"))
    }
}

impl IDXGIAdapter {
    /// Not yet written over Vulkan: E_NOTIMPL. (The card's name and memory are known to
    /// `vk::Card`; they are not yet given in this structure.)
    pub unsafe fn GetDesc(&self) -> Result<DXGI_ADAPTER_DESC> {
        Err(Error::not_yet("IDXGIAdapter::GetDesc"))
    }
}

impl IDXGIAdapter3 {
    /// Not yet written over Vulkan: E_NOTIMPL, and `pvideomemoryinfo` is left as it was. (The
    /// figures exist in Vulkan as VK_EXT_memory_budget; reading them is not written.)
    pub unsafe fn QueryVideoMemoryInfo(&self, _nodeindex: u32, _memorysegmentgroup: DXGI_MEMORY_SEGMENT_GROUP, _pvideomemoryinfo: *mut DXGI_QUERY_VIDEO_MEMORY_INFO) -> Result<()> {
        Err(Error::not_yet("IDXGIAdapter3::QueryVideoMemoryInfo"))
    }
    /// Not yet written over Vulkan: E_NOTIMPL, and the event is never set. (Vulkan has no
    /// notification of a budget change: it will have to be a figure read on a clock.)
    pub unsafe fn RegisterVideoMemoryBudgetChangeNotificationEvent(&self, _hevent: HANDLE) -> Result<u32> {
        Err(Error::not_yet("IDXGIAdapter3::RegisterVideoMemoryBudgetChangeNotificationEvent"))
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
// Data is DXGI's own, with its layouts and numbers. Every method in this part needs the card
// or a window and is NOT YET WRITTEN OVER VULKAN: it answers E_NOTIMPL naming itself or,
// where DXGI's signature has no result code, a zero value. No swap chain can be made yet
// (there is no window to show in, and `CreateSwapChainForHwnd` says so), so none is reached.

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
    /// Not yet written over Vulkan: the answer is a zero value, which claims nothing.
    pub unsafe fn GetCurrentBackBufferIndex(&self) -> u32 {
        unsafe { std::mem::zeroed() }
    }
}

interface!(IDXGIDeviceSubObject, 0x3d3e0379_f9de_4d58_bb6c_18d62992f1a6, kinds: [SwapChain], bases: [IDXGIObject], parent: IDXGIObject, vtable: crate::core::IUnknown_Vtbl);

interface!(IDXGISwapChain, 0x310d36a0_d2e7_4c0a_aa04_6a9d23b8886a, kinds: [SwapChain], bases: [IDXGIObject, IDXGIDeviceSubObject], parent: IDXGIDeviceSubObject, vtable: crate::core::IUnknown_Vtbl);
impl IDXGISwapChain {
    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn GetLastPresentCount(&self) -> crate::core::Result<u32> {
        Err(crate::core::Error::not_yet("IDXGISwapChain::GetLastPresentCount"))
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn GetFrameStatistics(&self, _pstats: *mut DXGI_FRAME_STATISTICS) -> crate::core::Result<()> {
        Err(crate::core::Error::not_yet("IDXGISwapChain::GetFrameStatistics"))
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn GetBuffer<T>(&self, _buffer: u32) -> crate::core::Result<T>
    where
        T: crate::core::Interface,
    {
        Err(crate::core::Error::not_yet("IDXGISwapChain::GetBuffer"))
    }

    /// Not yet written over Vulkan: the answer is a zero value, which claims nothing.
    pub unsafe fn Present(&self, _syncinterval: u32, _flags: DXGI_PRESENT) -> crate::core::HRESULT {
        unsafe { std::mem::zeroed() }
    }
}

interface!(IDXGISwapChain1, 0x790a45f7_0d42_4876_983a_0a55cfe6f4aa, kinds: [SwapChain], bases: [IDXGIObject, IDXGIDeviceSubObject, IDXGISwapChain], parent: IDXGISwapChain, vtable: crate::core::IUnknown_Vtbl);

interface!(IDXGISwapChain2, 0xa8be2ac4_199f_4946_b331_79599fb98de7, kinds: [SwapChain], bases: [IDXGIObject, IDXGIDeviceSubObject, IDXGISwapChain, IDXGISwapChain1], parent: IDXGISwapChain1, vtable: crate::core::IUnknown_Vtbl);
impl IDXGISwapChain2 {
    /// Not yet written over Vulkan: the answer is a zero value, which claims nothing.
    pub unsafe fn GetFrameLatencyWaitableObject(&self) -> super::super::Foundation::HANDLE {
        unsafe { std::mem::zeroed() }
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn SetSourceSize(&self, _width: u32, _height: u32) -> crate::core::Result<()> {
        Err(crate::core::Error::not_yet("IDXGISwapChain2::SetSourceSize"))
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn GetSourceSize(&self, _pwidth: *mut u32, _pheight: *mut u32) -> crate::core::Result<()> {
        Err(crate::core::Error::not_yet("IDXGISwapChain2::GetSourceSize"))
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
    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn GetDesc1(&self) -> crate::core::Result<DXGI_ADAPTER_DESC1> {
        Err(crate::core::Error::not_yet("IDXGIAdapter1::GetDesc1"))
    }
}

impl IDXGIAdapter {
    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn CheckInterfaceSupport(&self, _interfacename: *const crate::core::GUID) -> crate::core::Result<i64> {
        Err(crate::core::Error::not_yet("IDXGIAdapter::CheckInterfaceSupport"))
    }
}

impl IDXGIFactory2 {
    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn CreateSwapChainForHwnd<P0, P4>(&self, _pdevice: P0, _hwnd: super::super::Foundation::HWND, _pdesc: *const DXGI_SWAP_CHAIN_DESC1, _pfullscreendesc: Option<*const DXGI_SWAP_CHAIN_FULLSCREEN_DESC>, _prestricttooutput: P4) -> crate::core::Result<IDXGISwapChain1>
    where
        P0: crate::core::Param<crate::core::IUnknown>,
        P4: crate::core::Param<IDXGIOutput>,
    {
        Err(crate::core::Error::not_yet("IDXGIFactory2::CreateSwapChainForHwnd"))
    }
}

impl IDXGIFactory {
    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn MakeWindowAssociation(&self, _windowhandle: super::super::Foundation::HWND, _flags: DXGI_MWA_FLAGS) -> crate::core::Result<()> {
        Err(crate::core::Error::not_yet("IDXGIFactory::MakeWindowAssociation"))
    }
}

impl IDXGIFactory1 {
    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn EnumAdapters1(&self, _adapter: u32) -> crate::core::Result<IDXGIAdapter1> {
        Err(crate::core::Error::not_yet("IDXGIFactory1::EnumAdapters1"))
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
