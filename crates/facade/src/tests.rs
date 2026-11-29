//! What the facade answers for real, shown through the bindings' own types: the Win32 memory
//! calls over `win`, the COM root, and the bookkeeping of the Direct3D objects; and that what
//! is not yet written says so.
//!
//! Tests of one process run on several threads: a fixed address used here is far from where
//! Linux places its own mappings (around 0x5300_0000_0000), and each test has its own.

use crate::core::*;
use crate::Win32::Foundation::*;
use crate::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use crate::Win32::Graphics::Direct3D12::*;
use crate::Win32::Graphics::Dxgi::*;
use crate::Win32::System::Diagnostics::Debug::*;
use crate::Win32::System::Memory::*;
use crate::Win32::System::SystemInformation::*;
use crate::Win32::System::Threading::*;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

const PAGE: usize = 0x1000;
const LINE: usize = 0x1_0000;
const SPLIT: VIRTUAL_FREE_TYPE = VIRTUAL_FREE_TYPE(0x8000 | 0x2);
const COALESCE: VIRTUAL_FREE_TYPE = VIRTUAL_FREE_TYPE(0x8000 | 0x1);

unsafe fn ask(at: usize) -> MEMORY_BASIC_INFORMATION {
    let mut m = MEMORY_BASIC_INFORMATION::default();
    assert_eq!(unsafe { VirtualQuery(Some(at as _), &mut m, size_of_val(&m)) }, 48);
    m
}

/// The extended parameter that carries placement requirements, built as the callers build it.
fn placement(req: &mut MEM_ADDRESS_REQUIREMENTS) -> MEM_EXTENDED_PARAMETER {
    let mut p = MEM_EXTENDED_PARAMETER::default();
    p.Anonymous1._bitfield = MemExtendedParameterAddressRequirements.0 as u64;
    p.Anonymous2.Pointer = req as *mut _ as *mut c_void;
    p
}

#[test]
fn memory_is_reserved_committed_protected_and_asked_through_the_bindings_types() {
    unsafe {
        // A reservation anywhere: on the 64 KiB line, reserved, private.
        let r = VirtualAlloc(None, 3 * LINE, MEM_RESERVE, PAGE_READWRITE) as usize;
        assert!(r != 0 && r % LINE == 0);
        let m = ask(r + 0x1234);
        assert_eq!((m.BaseAddress as usize, m.AllocationBase as usize, m.RegionSize), (r + PAGE, r, 3 * LINE - PAGE));
        assert_eq!((m.State, m.Type, m.AllocationProtect), (MEM_RESERVE, MEM_PRIVATE, PAGE_READWRITE));
        // A commit inside it: those pages only, zeroed and writable.
        assert_eq!(VirtualAlloc(Some((r + LINE) as _), 2 * PAGE, MEM_COMMIT, PAGE_READWRITE) as usize, r + LINE);
        let p = (r + LINE) as *mut u8;
        assert_eq!(*p, 0);
        *p = 7;
        let m = ask(r + LINE);
        assert_eq!((m.RegionSize, m.State, m.Protect), (2 * PAGE, MEM_COMMIT, PAGE_READWRITE));
        // A new protection gives the old one back; a page only reserved is refused, with the error.
        let mut old = PAGE_PROTECTION_FLAGS(0);
        VirtualProtect((r + LINE) as _, PAGE, PAGE_READONLY, &mut old).unwrap();
        assert_eq!((old, ask(r + LINE).Protect, ask(r + LINE + PAGE).Protect), (PAGE_READWRITE, PAGE_READONLY, PAGE_READWRITE));
        let refused = VirtualProtect(r as _, PAGE, PAGE_READWRITE, &mut old).unwrap_err();
        assert_eq!((refused.code(), GetLastError()), (ERROR_INVALID_ADDRESS.to_hresult(), ERROR_INVALID_ADDRESS));
        assert_eq!(refused.to_string(), "Attempt to access invalid address. (0x800701E7)");
        // A decommit gives the pages back; a release frees the whole.
        VirtualFree((r + LINE) as _, 2 * PAGE, MEM_DECOMMIT).unwrap();
        assert_eq!(ask(r + LINE).State, MEM_RESERVE);
        assert!(VirtualAlloc(Some(r as _), PAGE, MEM_RESERVE, PAGE_READWRITE).is_null(), "a taken address is refused");
        VirtualFree(r as _, 0, MEM_RELEASE).unwrap();
        assert!(VirtualFree(r as _, 0, MEM_RELEASE).is_err(), "nothing is there any more");
        // Reserved and committed at once at a chosen address, free again once released.
        let at = 0x5301_0000_0000usize;
        assert_eq!(ask(at).State, MEM_FREE);
        assert_eq!(VirtualAlloc2(None, Some(at as _), 2 * LINE, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE.0, None) as usize, at);
        *(at as *mut u64) = 1;
        assert_eq!((ask(at).State, ask(at).RegionSize), (MEM_COMMIT, 2 * LINE));
        VirtualFree(at as _, 0, MEM_RELEASE).unwrap();
        assert_eq!(ask(at).State, MEM_FREE);
        // This process only: its pseudo-handle is taken, another process's is refused.
        let own = VirtualAlloc2(Some(GetCurrentProcess()), None, PAGE, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE.0, None);
        assert!(!own.is_null());
        VirtualFree(own, 0, MEM_RELEASE).unwrap();
        assert!(VirtualAlloc2(Some(HANDLE(0x1234 as _)), None, PAGE, MEM_RESERVE, PAGE_NOACCESS.0, None).is_null());
        assert_eq!(GetLastError(), ERROR_INVALID_HANDLE);
    }
}

#[test]
fn a_placeholder_is_cut_replaced_by_a_section_view_and_joined_again() {
    unsafe {
        let me = GetCurrentProcess();
        // A placeholder of four lines at a chosen address, cut into [1][2][1].
        let at = 0x5300_0000_0000usize;
        assert_eq!(VirtualAlloc2(None, Some(at as _), 4 * LINE, MEM_RESERVE | MEM_RESERVE_PLACEHOLDER, PAGE_NOACCESS.0, None) as usize, at);
        assert_eq!((ask(at).State, ask(at).RegionSize), (MEM_RESERVE, 4 * LINE));
        VirtualFree((at + LINE) as _, 2 * LINE, SPLIT).unwrap();
        assert_eq!((ask(at).RegionSize, ask(at + LINE).AllocationBase as usize, ask(at + LINE).RegionSize, ask(at + 3 * LINE).AllocationBase as usize), (LINE, at + LINE, 2 * LINE, at + 3 * LINE));
        assert!(VirtualFree((at + LINE) as _, LINE / 2 + 1, SPLIT).is_err(), "off the page line");
        // A section of two lines; a view takes the middle placeholder's exact place.
        let section = CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE | SEC_COMMIT, 0, (2 * LINE) as u32, None).unwrap();
        assert!(!section.is_invalid());
        let short = MapViewOfFile3(section, Some(me), Some((at + LINE) as _), 0, LINE, MEM_REPLACE_PLACEHOLDER, PAGE_READWRITE.0, None);
        assert!(short.Value.is_null(), "a view must fill its placeholder exactly");
        assert_eq!(GetLastError(), ERROR_INVALID_ADDRESS);
        let view = MapViewOfFile3(section, Some(me), Some((at + LINE) as _), 0, 2 * LINE, MEM_REPLACE_PLACEHOLDER, PAGE_READWRITE.0, None);
        assert_eq!(view.Value as usize, at + LINE);
        let m = ask(at + LINE);
        assert_eq!((m.State, m.Type, m.Protect, m.RegionSize), (MEM_COMMIT, MEM_MAPPED, PAGE_READWRITE, 2 * LINE));
        *((at + LINE) as *mut u64) = 0x1111;
        // Unmapped with its place kept, the range is a placeholder again, and takes the view again
        // with the bytes the section kept.
        UnmapViewOfFile2(me, view, MEM_PRESERVE_PLACEHOLDER).unwrap();
        assert_eq!((ask(at + LINE).State, ask(at + LINE).RegionSize), (MEM_RESERVE, 2 * LINE));
        let again = MapViewOfFile3(section, Some(me), Some((at + LINE) as _), 0, 2 * LINE, MEM_REPLACE_PLACEHOLDER, PAGE_READWRITE.0, None);
        assert_eq!((again.Value as usize, *((at + LINE) as *const u64)), (at + LINE, 0x1111));
        UnmapViewOfFile2(me, again, MEM_PRESERVE_PLACEHOLDER).unwrap();
        assert!(UnmapViewOfFile2(me, again, MEM_PRESERVE_PLACEHOLDER).is_err(), "no view is there now");
        // The three placeholders join into one, which private memory then replaces.
        VirtualFree(at as _, 4 * LINE, COALESCE).unwrap();
        assert_eq!((ask(at).RegionSize, ask(at + 3 * LINE).AllocationBase as usize), (4 * LINE, at));
        assert!(VirtualAlloc2(None, Some(at as _), 2 * LINE, MEM_RESERVE | MEM_COMMIT | MEM_REPLACE_PLACEHOLDER, PAGE_READWRITE.0, None).is_null(), "not the placeholder's own size");
        assert_eq!(VirtualAlloc2(None, Some(at as _), 4 * LINE, MEM_RESERVE | MEM_COMMIT | MEM_REPLACE_PLACEHOLDER, PAGE_READWRITE.0, None) as usize, at);
        *(at as *mut u8) = 1;
        assert_eq!((ask(at).State, ask(at).Type), (MEM_COMMIT, MEM_PRIVATE));
        CloseHandle(section).unwrap();
        VirtualFree(at as _, 0, MEM_RELEASE).unwrap();
        assert_eq!(ask(at).State, MEM_FREE);
    }
}

#[test]
fn two_views_of_one_section_show_the_same_bytes() {
    unsafe {
        // 100 KiB asked: 25 pages.
        let section = CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, 100 << 10, PCWSTR::null()).unwrap();
        let whole = MapViewOfFile(section, FILE_MAP_ALL_ACCESS, 0, 0, 0).Value as usize;
        let part = MapViewOfFile(section, FILE_MAP_READ, 0, LINE as u32, PAGE).Value as usize;
        assert!(whole != 0 && part != 0 && whole != part && whole % LINE == 0 && part % LINE == 0);
        *((whole + LINE + 8) as *mut u64) = 0xfeed;
        assert_eq!(*((part + 8) as *const u64), 0xfeed);
        let (w, p) = (ask(whole), ask(part));
        assert_eq!((w.RegionSize, w.Type, w.Protect, p.RegionSize, p.Protect), (25 * PAGE, MEM_MAPPED, PAGE_READWRITE, PAGE, PAGE_READONLY));
        // A third view placed by the caller at a free address, with no placeholder.
        let at = 0x5302_0000_0000usize;
        let placed = MapViewOfFile3(section, None, Some(at as _), LINE as u64, PAGE, VIRTUAL_ALLOCATION_TYPE(0), PAGE_READWRITE.0, None);
        assert_eq!((placed.Value as usize, *((at + 8) as *const u64)), (at, 0xfeed));
        // Refused, each with its error: an offset off the line, a view past the end, a
        // copy-on-write view, a handle that is no section, an allocation type that is not a view's.
        assert!(MapViewOfFile(section, FILE_MAP_READ, 0, PAGE as u32, PAGE).Value.is_null());
        assert_eq!(GetLastError(), ERROR_MAPPED_ALIGNMENT);
        assert!(MapViewOfFile(section, FILE_MAP_READ, 0, LINE as u32, LINE).Value.is_null());
        assert_eq!(GetLastError(), ERROR_ACCESS_DENIED);
        assert!(MapViewOfFile(section, FILE_MAP_COPY, 0, 0, 0).Value.is_null());
        assert_eq!(GetLastError(), ERROR_INVALID_PARAMETER);
        let event = CreateEventW(None, false, false, None).unwrap();
        assert!(MapViewOfFile(event, FILE_MAP_READ, 0, 0, 0).Value.is_null());
        assert_eq!(GetLastError(), ERROR_INVALID_HANDLE);
        assert!(MapViewOfFile3(section, None, None, 0, 0, MEM_RESERVE, PAGE_READWRITE.0, None).Value.is_null());
        assert_eq!(GetLastError(), ERROR_INVALID_PARAMETER);
        // What is not written is refused, not answered wrong: a section over a file, a named one.
        let name: Vec<u16> = "facade-test\0".encode_utf16().collect();
        assert_eq!(CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, 4096, PCWSTR(name.as_ptr())).unwrap_err().code(), ERROR_NOT_SUPPORTED.to_hresult());
        assert_eq!(CreateFileMappingW(event, None, PAGE_READWRITE, 0, 4096, None).unwrap_err().code(), ERROR_NOT_SUPPORTED.to_hresult());
        // The views outlive the section's handle; each is unmapped once.
        CloseHandle(section).unwrap();
        assert!(CloseHandle(section).is_err());
        assert_eq!(*((part + 8) as *const u64), 0xfeed);
        for v in [whole, part, at] {
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: v as _ }).unwrap();
        }
        assert!(UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: whole as _ }).is_err());
        assert_eq!(ask(at).State, MEM_FREE);
        CloseHandle(event).unwrap();
    }
}

#[test]
fn an_allocation_is_placed_within_its_address_requirements() {
    unsafe {
        // Below 4 GiB, as the game's 32-bit-addressed regions need.
        let mut req = MEM_ADDRESS_REQUIREMENTS { HighestEndingAddress: 0xFFFF_FFFFusize as _, ..Default::default() };
        let mut p = [placement(&mut req)];
        let low = VirtualAlloc2(None, None, 2 * LINE, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE.0, Some(&mut p)) as usize;
        assert!(low != 0 && low + 2 * LINE <= 1 << 32 && low % LINE == 0, "placed at {low:#x}");
        *(low as *mut u32) = 5;
        assert_eq!((ask(low).State, ask(low).RegionSize), (MEM_COMMIT, 2 * LINE));
        // A placeholder inside a window, on a 2 MiB alignment.
        let (lo, hi) = (0x5303_0010_0000usize, 0x5303_3fff_ffffusize);
        let mut req = MEM_ADDRESS_REQUIREMENTS { LowestStartingAddress: lo as _, HighestEndingAddress: hi as _, Alignment: 2 << 20 };
        let mut p = [placement(&mut req)];
        let held = VirtualAlloc2(None, None, 3 * LINE, MEM_RESERVE | MEM_RESERVE_PLACEHOLDER, PAGE_NOACCESS.0, Some(&mut p)) as usize;
        assert!(held >= lo && held + 3 * LINE <= hi + 1 && held % (2 << 20) == 0, "placed at {held:#x}");
        // A window too small for the size: refused.
        let mut tight = MEM_ADDRESS_REQUIREMENTS { LowestStartingAddress: 0x5304_0000_0000usize as _, HighestEndingAddress: 0x5304_0000_ffffusize as _, Alignment: 0 };
        let mut p = [placement(&mut tight)];
        assert!(VirtualAlloc2(None, None, 2 * LINE, MEM_RESERVE, PAGE_NOACCESS.0, Some(&mut p)).is_null());
        // Requirements with an address too, and a parameter of a kind not honoured (a NUMA
        // node): refused as a wrong parameter.
        let mut p = [placement(&mut req)];
        assert!(VirtualAlloc2(None, Some(0x5305_0000_0000usize as _), LINE, MEM_RESERVE, PAGE_NOACCESS.0, Some(&mut p)).is_null());
        assert_eq!(GetLastError(), ERROR_INVALID_PARAMETER);
        let mut numa = MEM_EXTENDED_PARAMETER::default();
        numa.Anonymous1._bitfield = MemExtendedParameterNumaNode.0 as u64;
        assert!(VirtualAlloc2(None, None, LINE, MEM_RESERVE, PAGE_NOACCESS.0, Some(&mut [numa])).is_null());
        assert_eq!(GetLastError(), ERROR_INVALID_PARAMETER);
        VirtualFree(low as _, 0, MEM_RELEASE).unwrap();
        VirtualFree(held as _, 0, MEM_RELEASE).unwrap();
    }
}

#[test]
fn events_the_system_and_the_last_error_come_from_win() {
    unsafe {
        // An auto-reset event lets one wait through.
        let event = CreateEventW(None, false, false, None).unwrap();
        assert_eq!(WaitForSingleObject(event, 0), WAIT_TIMEOUT);
        let manual = CreateEventW(None, true, true, PCWSTR::null()).unwrap();
        assert_eq!((WaitForSingleObject(manual, 0), WaitForSingleObject(manual, 0)), (WAIT_OBJECT_0, WAIT_OBJECT_0));
        CloseHandle(event).unwrap();
        CloseHandle(manual).unwrap();
        // A closed handle: the wait fails, the close is an error that carries Windows' code.
        assert_eq!(WaitForSingleObject(event, 0), WAIT_FAILED);
        let e = CloseHandle(event).unwrap_err();
        assert_eq!((e.code(), e.code().0 as u32, GetLastError()), (ERROR_INVALID_HANDLE.to_hresult(), 0x8007_0006, ERROR_INVALID_HANDLE));
        assert_eq!(e.to_string(), "The handle is invalid. (0x80070006)");
        assert_eq!(Error::from_thread(), e);
        assert!(INVALID_HANDLE_VALUE.is_invalid() && HANDLE::default().is_invalid() && !GetCurrentProcess().0.is_null());
        // The system as a Windows x86-64 process is told it.
        let mut si = SYSTEM_INFO::default();
        GetSystemInfo(&mut si);
        assert_eq!((si.Anonymous.Anonymous.wProcessorArchitecture, si.dwPageSize, si.dwAllocationGranularity), (PROCESSOR_ARCHITECTURE_AMD64, 0x1000, 0x1_0000));
        assert_eq!((si.lpMinimumApplicationAddress as usize, si.lpMaximumApplicationAddress as usize), (0x1_0000, 0x7fff_fffe_ffff));
        assert!(si.dwNumberOfProcessors >= 1);
        // Memory figures need the length set first, as on Windows.
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        GlobalMemoryStatusEx(&mut m).unwrap();
        assert!(m.ullTotalPhys > 0 && m.ullAvailPhys <= m.ullTotalPhys && m.dwMemoryLoad <= 100);
        assert_eq!(GlobalMemoryStatusEx(&mut MEMORYSTATUSEX::default()).unwrap_err().code(), ERROR_INVALID_PARAMETER.to_hresult());
    }
}

#[test]
fn codes_identifiers_and_flags_read_as_windows_writes_them() {
    assert_eq!(HRESULT::from_win32(5), HRESULT(0x8007_0005u32 as i32));
    assert_eq!((HRESULT::from_win32(0), HRESULT::from_win32(0x8000_4001)), (S_OK, E_NOTIMPL), "no error, and a code that is one already");
    assert!(S_OK.is_ok() && E_FAIL.is_err() && S_OK.ok().is_ok());
    assert_eq!(E_NOINTERFACE.ok().unwrap_err().to_string(), "No such interface supported (0x80004002)");
    assert_eq!(Error::from(HRESULT(0x8899_0001u32 as i32)).to_string(), "0x88990001", "a code with no text here reads as its number");
    assert!(BOOL::from(true).as_bool() && !BOOL(0).as_bool());
    let g = GUID::from_u128(0x189819f1_1db6_4b57_be54_1821339b85f7);
    assert_eq!((g.data1, g.data2, g.data3, g.data4), (0x189819f1, 0x1db6, 0x4b57, [0xbe, 0x54, 0x18, 0x21, 0x33, 0x9b, 0x85, 0xf7]));
    assert_eq!((g.to_u128(), g, format!("{g:?}")), (0x189819f1_1db6_4b57_be54_1821339b85f7, ID3D12Device::IID, "189819F1-1DB6-4B57-BE54-1821339B85F7".to_string()));
    assert_eq!(size_of::<GUID>(), 16);
    // Flags join and mask; the values are Windows'.
    let both = MEM_RESERVE | MEM_COMMIT;
    assert_eq!((both.0, both.contains(MEM_COMMIT), (both & MEM_COMMIT), (PAGE_READWRITE | SEC_COMMIT).0), (0x3000, true, MEM_COMMIT, 0x800_0004));
    assert_eq!((D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS | D3D12_HEAP_FLAG_CREATE_NOT_ZEROED).0, 0x10c0);
    assert_eq!((EXCEPTION_ACCESS_VIOLATION.0 as u32, EXCEPTION_SINGLE_STEP.0 as u32, D3D12_RESIDENCY_PRIORITY_HIGH.0 as u32, D3D_FEATURE_LEVEL_11_0.0), (0xC000_0005, 0x8000_0004, 0xa001_0000, 0xb000));
}

/// A COM object written by hand, as the runtime's ledger writes its tag: a table, a count, and
/// a counter of ours that says when it was destroyed.
#[repr(C)]
struct Tag {
    vtbl: *const IUnknown_Vtbl,
    refs: AtomicU32,
    destroyed: Arc<AtomicU32>,
}
unsafe extern "system" fn tag_query(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if unsafe { *iid } == IUnknown::IID {
        unsafe {
            tag_add_ref(this);
            *out = this;
        }
        return S_OK;
    }
    E_NOINTERFACE
}
unsafe extern "system" fn tag_add_ref(this: *mut c_void) -> u32 {
    unsafe { &*(this as *const Tag) }.refs.fetch_add(1, Ordering::AcqRel) + 1
}
unsafe extern "system" fn tag_release(this: *mut c_void) -> u32 {
    let n = unsafe { &*(this as *const Tag) }.refs.fetch_sub(1, Ordering::AcqRel) - 1;
    if n == 0 {
        unsafe { Box::from_raw(this as *mut Tag) }.destroyed.fetch_add(1, Ordering::AcqRel);
    }
    n
}
static TAG_VTBL: IUnknown_Vtbl = IUnknown_Vtbl { QueryInterface: tag_query, AddRef: tag_add_ref, Release: tag_release };

/// A tag with one reference, held by the `IUnknown` given; and its (count, destroyed) reader.
fn tag() -> (IUnknown, impl Fn() -> (u32, u32)) {
    let destroyed = Arc::new(AtomicU32::new(0));
    let t = Box::into_raw(Box::new(Tag { vtbl: &TAG_VTBL, refs: AtomicU32::new(1), destroyed: destroyed.clone() }));
    let read = move || {
        let gone = destroyed.load(Ordering::Acquire);
        (if gone == 0 { unsafe { &*t }.refs.load(Ordering::Acquire) } else { 0 }, gone)
    };
    (unsafe { IUnknown::from_raw(t as *mut c_void) }, read)
}

#[test]
fn a_com_reference_counts_through_the_objects_own_table() {
    let (u, read) = tag();
    assert_eq!(read(), (1, 0));
    assert!(!u.as_raw().is_null());
    let second = u.clone();
    assert_eq!((read(), second == u), ((2, 0), true));
    // It answers IUnknown, and nothing typed.
    let third: IUnknown = u.cast().unwrap();
    assert_eq!(read(), (3, 0));
    assert_eq!(u.cast::<ID3D12Heap>().unwrap_err().code(), E_NOINTERFACE);
    assert_eq!(read(), (3, 0), "the refused cast kept no reference");
    drop((second, third));
    assert_eq!(read(), (1, 0));
    drop(u);
    assert_eq!(read(), (0, 1), "the last reference destroys it, once");
}

#[test]
fn direct3d_objects_keep_their_records_and_say_what_is_not_yet_written() {
    unsafe {
        // Nothing public makes a device or a factory yet, and each says so by name.
        let mut none: Option<ID3D12Device> = None;
        let e = D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut none).unwrap_err();
        assert_eq!((e.code(), e.to_string(), none.is_none()), (E_NOTIMPL, "D3D12CreateDevice is not yet written over Vulkan (0x80004001)".to_string(), true));
        let e = CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap_err();
        assert_eq!((e.code(), e.message()), (E_NOTIMPL, "CreateDXGIFactory2 is not yet written over Vulkan".to_string()));

        // The seam: a device over the opened card. Its interfaces are a device's, not a child's.
        let dev = ID3D12Device::over(vk::Card::open().unwrap());
        assert!(!dev.card().name().is_empty());
        let dev3: ID3D12Device3 = dev.cast().unwrap();
        assert!(dev3.cast::<ID3D12Device>().unwrap() == dev && dev.cast::<ID3D12Device1>().is_ok() && dev.cast::<ID3D12Object>().is_ok());
        assert_eq!(dev.cast::<ID3D12DeviceChild>().unwrap_err().code(), E_NOINTERFACE);
        assert_eq!(dev.cast::<IDXGIAdapter>().unwrap_err().code(), E_NOINTERFACE);

        // What needs the card is not yet written: E_NOTIMPL with its name, nothing given back;
        // where Direct3D's signature has no result, a value that claims nothing.
        let desc = D3D12_HEAP_DESC { SizeInBytes: 64 << 20, Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_GPU_UPLOAD, ..Default::default() }, Alignment: 0x1_0000, Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS };
        let buffer = D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: 64 << 20, Height: 1, DepthOrArraySize: 1, MipLevels: 1, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ..Default::default() };
        let mut no_heap: Option<ID3D12Heap> = None;
        let e = dev.CreateHeap(&desc, &mut no_heap).unwrap_err();
        assert_eq!((e.code(), e.to_string(), no_heap.is_none()), (E_NOTIMPL, "ID3D12Device::CreateHeap is not yet written over Vulkan (0x80004001)".to_string(), true));
        let mut no_res: Option<ID3D12Resource> = None;
        assert_eq!(dev.CreateCommittedResource(&desc.Properties, D3D12_HEAP_FLAG_NONE, &buffer, D3D12_RESOURCE_STATE_COMMON, None, &mut no_res).unwrap_err().code(), E_NOTIMPL);
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS16::default();
        assert_eq!(dev.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS16, &mut options as *mut _ as _, size_of_val(&options) as u32).unwrap_err().code(), E_NOTIMPL);
        assert!(!options.GPUUploadHeapSupported.as_bool() && no_res.is_none());
        assert_eq!(dev.CreateFence::<ID3D12Fence>(0, D3D12_FENCE_FLAG_NONE).unwrap_err().code(), E_NOTIMPL);
        assert_eq!(dev3.OpenExistingHeapFromAddress::<ID3D12Heap>(0x1000 as _).unwrap_err().code(), E_NOTIMPL);
        assert_eq!(dev3.OpenExistingHeapFromFileMapping::<ID3D12Heap>(INVALID_HANDLE_VALUE).unwrap_err().code(), E_NOTIMPL);
        // A derived interface has its bases' methods (the device's, on an ID3D12Device3).
        assert_eq!((dev3.GetAdapterLuid(), dev3.GetResourceAllocationInfo(0, &[buffer]).SizeInBytes, dev3.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)), (LUID::default(), 0, 0));

        // The records are real. A heap as described: its description, its device, its casts.
        let heap = ID3D12Heap::made(&dev, desc);
        assert_eq!(heap.GetDesc(), desc);
        let pageable: ID3D12Pageable = heap.cast().unwrap();
        assert!(pageable.cast::<ID3D12Heap>().unwrap() == heap && heap.clone() == heap && ID3D12Heap::made(&dev, desc) != heap);
        assert_eq!(heap.cast::<ID3D12Resource>().unwrap_err().code(), E_NOINTERFACE);
        let mut from: Option<ID3D12Device> = None;
        heap.GetDevice(&mut from).unwrap();
        assert!(from.as_ref() == Some(&dev));
        let mut no_adapter: Option<IDXGIAdapter> = None;
        assert_eq!(heap.cast::<ID3D12DeviceChild>().unwrap().GetDevice(&mut no_adapter).unwrap_err().code(), E_NOINTERFACE);
        assert_eq!(dev.CreatePlacedResource(&heap, 0, &buffer, D3D12_RESOURCE_STATE_COMMON, None, &mut no_res).unwrap_err().code(), E_NOTIMPL);
        assert_eq!(dev.cast::<ID3D12Device1>().unwrap().SetResidencyPriority(1, &Some(pageable.clone()), &D3D12_RESIDENCY_PRIORITY_LOW).unwrap_err().code(), E_NOTIMPL);

        // A resource: its description, and its heap's properties and flags.
        let res = ID3D12Resource::made(&dev, buffer, desc.Properties, desc.Flags);
        assert_eq!((res.GetDesc(), res.GetGPUVirtualAddress()), (buffer, 0));
        let (mut props, mut flags) = (D3D12_HEAP_PROPERTIES::default(), D3D12_HEAP_FLAGS::default());
        res.GetHeapProperties(Some(&mut props), Some(&mut flags)).unwrap();
        assert_eq!((props.Type, flags), (D3D12_HEAP_TYPE_GPU_UPLOAD, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS));
        res.GetHeapProperties(None, None).unwrap();
        let mut mapped = std::ptr::null_mut();
        assert_eq!(res.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }), Some(&mut mapped)).unwrap_err().code(), E_NOTIMPL);
        assert!(mapped.is_null());
        res.Unmap(0, None);
        let table_desc = D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, NumDescriptors: 16, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0 };
        let table = ID3D12DescriptorHeap::made(&dev, table_desc);
        assert_eq!(table.GetDesc(), table_desc);
        assert!(table.cast::<ID3D12Object>().is_ok() && table.cast::<ID3D12Heap>().is_err());

        // Private data: the object holds a reference to what is put on it, gives it back when
        // the entry is replaced or taken off, and when the object itself is destroyed.
        let key = GUID::from_u128(0x5e1c0a7d_4b1e_4f0b_9a51_3c2d6e8f7a10);
        let other_key = GUID::from_u128(0x5e1c0a7d_4b1e_4f0b_9a51_3c2d6e8f7a11);
        let (first, first_read) = tag();
        let (second, second_read) = tag();
        let (third, third_read) = tag();
        let object: ID3D12Object = heap.cast().unwrap();
        object.SetPrivateDataInterface(&key, &first).unwrap();
        heap.SetPrivateDataInterface(&other_key, &third).unwrap();
        drop((first, third));
        assert_eq!((first_read(), third_read()), ((1, 0), (1, 0)), "the heap's reference is the only one left");
        object.SetPrivateDataInterface(&key, &second).unwrap();
        drop(second);
        assert_eq!((first_read(), second_read()), ((0, 1), (1, 0)), "replaced: the first is given back");
        object.SetPrivateDataInterface(&other_key, None).unwrap();
        assert_eq!(third_read(), (0, 1), "taken off");
        drop((object, pageable));
        assert_eq!(second_read(), (1, 0), "the heap still lives through its last reference");
        drop(heap);
        assert_eq!(second_read(), (0, 1), "destroyed with the heap");
    }
}

unsafe extern "system" fn passes_on(_: *mut EXCEPTION_POINTERS) -> i32 {
    0
}
unsafe extern "system" fn continues(_: *mut EXCEPTION_POINTERS) -> i32 {
    -1
}

#[test]
fn a_vectored_handler_is_recorded_and_no_stack_is_walked_yet() {
    unsafe {
        // Recorded in Windows' calling order (a "first" handler goes before the others), each
        // with its own non-null token. Nothing calls them yet: that is all this test can say.
        let last = AddVectoredExceptionHandler(0, Some(passes_on));
        let first = AddVectoredExceptionHandler(1, Some(continues));
        assert!(!last.is_null() && !first.is_null() && last != first);
        assert!(AddVectoredExceptionHandler(1, None).is_null());
        let list = vectored_handlers();
        let at = |f: unsafe extern "system" fn(*mut EXCEPTION_POINTERS) -> i32| list.iter().position(|h| *h as usize == f as usize).unwrap();
        assert!(at(continues) < at(passes_on));
        assert_eq!((list[at(continues)](std::ptr::null_mut()), list[at(passes_on)](std::ptr::null_mut())), (-1, 0));
        // No frame is captured, and the caller's array is left as it was.
        let mut frames = [0x1234 as *mut c_void; 4];
        assert_eq!(RtlCaptureStackBackTrace(0, &mut frames, None), 0);
        assert_eq!(frames, [0x1234 as *mut c_void; 4]);
    }
}

// ---- what `sys` uses: strings and errors, the thread pool, COM, and the subsystems not yet written ----

#[test]
fn strings_guids_and_errors_with_a_text_of_their_own() {
    let h = HSTRING::from("Press A".to_string());
    assert_eq!((h.to_string(), h.len(), h.is_empty()), ("Press A".to_string(), 7, false));
    assert_eq!(h, HSTRING::from("Press A"));
    assert_eq!((HSTRING::new().to_string(), HSTRING::new().is_empty()), (String::new(), true));
    assert_eq!(h.as_wide()[6], 'A' as u16);
    // The wave-format tag 0x704F as a media subtype, built from its fields as `sys` builds it.
    let opus = GUID::from_values(0x0000_704F, 0x0000, 0x0010, [0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71]);
    assert_eq!(opus, GUID::from_u128(0x0000704f_0000_0010_8000_00aa00389b71));
    let e = Error::new(E_NOINTERFACE, "no Opus decoder on this system");
    assert_eq!((e.code(), e.to_string()), (E_NOINTERFACE, "no Opus decoder on this system (0x80004002)".to_string()));
    assert_eq!(Error::from_hresult(REGDB_E_CLASSNOTREG).to_string(), "Class not registered (0x80040154)");
}

mod pool_through_the_bindings {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::time::{Duration, Instant};

    fn wait_for(count: &AtomicUsize, at_least: usize) {
        let end = Instant::now() + Duration::from_secs(10);
        while (count.load(Ordering::SeqCst) as usize) < at_least && Instant::now() < end {
            std::thread::yield_now();
        }
    }

    static RAN: AtomicUsize = AtomicUsize::new(0);
    // In this system's convention, as the runtime's crates declare their pool callbacks.
    unsafe extern "system" fn job(instance: PTP_CALLBACK_INSTANCE, context: *mut c_void) {
        RAN.fetch_add(context as usize + instance.0 as usize, Ordering::SeqCst);
    }

    #[test]
    fn a_callback_runs_on_the_pool_with_its_context() {
        unsafe {
            TrySubmitThreadpoolCallback(Some(job), Some(7 as *mut c_void), None).unwrap();
            wait_for(&RAN, 1);
            assert_eq!(RAN.load(Ordering::SeqCst), 7, "once, with its context, and instance 0");
            // Refused, each with its error: no callback, and a callback environment (not written).
            assert_eq!(TrySubmitThreadpoolCallback(None, None, None).unwrap_err().code(), ERROR_INVALID_PARAMETER.to_hresult());
            let environment = std::mem::MaybeUninit::<TP_CALLBACK_ENVIRON_V3>::uninit();
            assert_eq!(TrySubmitThreadpoolCallback(Some(job), None, Some(environment.as_ptr())).unwrap_err().code(), ERROR_NOT_SUPPORTED.to_hresult());
            assert_eq!(GetLastError(), ERROR_NOT_SUPPORTED);
            assert_eq!(CreateThreadpoolTimer(None, None, None).unwrap_err().code(), ERROR_INVALID_PARAMETER.to_hresult());
        }
    }

    static TIMED: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "system" fn timer_job(_: PTP_CALLBACK_INSTANCE, context: *mut c_void, timer: PTP_TIMER) {
        // As `sys` does: the timer closes itself, then does its work.
        unsafe { CloseThreadpoolTimer(timer) };
        TIMED.fetch_add(context as usize, Ordering::SeqCst);
    }

    #[test]
    fn a_timer_set_with_a_relative_time_runs_once_it_is_due_and_may_close_itself() {
        unsafe {
            let t = CreateThreadpoolTimer(Some(timer_job), Some(3 as *mut c_void), None).unwrap();
            assert_ne!(t.0, 0);
            // 50 ms from now: negative, in 100 ns units, in the two halves of a FILETIME.
            let rel = -500_000i64;
            let due = FILETIME { dwLowDateTime: rel as u32, dwHighDateTime: (rel >> 32) as u32 };
            let start = Instant::now();
            SetThreadpoolTimer(t, Some(&due), 0, None);
            wait_for(&TIMED, 1);
            assert_eq!(TIMED.load(Ordering::SeqCst), 3);
            assert!(start.elapsed() >= Duration::from_millis(50), "not before its time: {:?}", start.elapsed());
            // A timer never set, then closed, runs nothing.
            let never = CreateThreadpoolTimer(Some(timer_job), Some(100 as *mut c_void), None).unwrap();
            CloseThreadpoolTimer(never);
            std::thread::sleep(Duration::from_millis(60));
            assert_eq!(TIMED.load(Ordering::SeqCst), 3);
        }
    }
}

#[test]
fn a_threads_com_apartment_is_counted_and_task_memory_of_nothing_is_freed() {
    use crate::Win32::System::Com::*;
    // On a thread of its own: the apartment is the thread's.
    std::thread::spawn(|| unsafe {
        let first = CoInitializeEx(None, COINIT_MULTITHREADED);
        assert_eq!((first, first.is_ok()), (S_OK, true));
        assert_eq!(CoInitializeEx(None, COINIT_MULTITHREADED | COINIT_DISABLE_OLE1DDE), S_FALSE, "again, the same model");
        let other = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        assert_eq!((other, other.is_ok()), (RPC_E_CHANGED_MODE, false));
        CoUninitialize();
        CoUninitialize();
        assert_eq!(CoInitializeEx(None, COINIT_APARTMENTTHREADED), S_OK, "all given back: the other model may be chosen");
        CoUninitialize();
        CoTaskMemFree(None);
        CoTaskMemFree(Some(std::ptr::null()));
    })
    .join()
    .unwrap();
}

#[test]
fn sound_output_is_not_written_and_says_so_as_a_windows_with_no_device_does() {
    use crate::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use crate::Win32::Media::Audio::*;
    use crate::Win32::System::Com::*;
    unsafe {
        // The endpoint enumerator is made, and knows no endpoint: E_NOTFOUND for every flow and role.
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
        for (flow, role) in [(eRender, eConsole), (eRender, eMultimedia), (eCapture, eCommunications), (eAll, eConsole)] {
            let none = e.GetDefaultAudioEndpoint(flow, role).unwrap_err();
            assert_eq!((none.code(), none.code().0 as u32, none.to_string()), (E_NOTFOUND, 0x8007_0490, "Element not found. (0x80070490)".to_string()));
        }
        assert_eq!(E_NOTFOUND, ERROR_NOT_FOUND.to_hresult());
        // It is a COM object like the others: it answers IUnknown and itself, and nothing else.
        let unknown: IUnknown = e.cast().unwrap();
        assert_eq!(unknown.cast::<IMMDeviceEnumerator>().unwrap(), e);
        assert_eq!(e.cast::<IMMDevice>().unwrap_err().code(), E_NOINTERFACE);
        assert_eq!(e.cast::<IAudioSessionManager2>().unwrap_err().code(), E_NOINTERFACE);
        assert_eq!(e.cast::<IAudioMeterInformation>().unwrap_err().code(), E_NOINTERFACE);
        assert_eq!(e.cast::<ID3D12Device>().unwrap_err().code(), E_NOINTERFACE);
        // Asked for through an interface it has not got, or as a part of another object.
        assert_eq!(CoCreateInstance::<_, IMMDevice>(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap_err().code(), E_NOINTERFACE);
        assert_eq!(CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, &unknown, CLSCTX_ALL).unwrap_err().code(), CLASS_E_NOAGGREGATION);
        // Any other class: not registered. (Here the class of DirectSound's device.)
        let other = GUID::from_u128(0x47d4d946_62e8_11cf_93bc_444553540000);
        let e = CoCreateInstance::<_, IUnknown>(&other, None, CLSCTX_INPROC_SERVER).unwrap_err();
        assert_eq!((e.code(), e.code().0 as u32), (REGDB_E_CLASSNOTREG, 0x8004_0154));
        assert_eq!(CoCreateInstance::<_, IUnknown>(std::ptr::null(), None, CLSCTX_ALL).unwrap_err().code(), REGDB_E_CLASSNOTREG);
    }
}

#[test]
fn media_foundation_is_not_written_and_lists_no_decoder() {
    use crate::Win32::Media::MediaFoundation::*;
    unsafe {
        MFStartup(MF_VERSION, MFSTARTUP_LITE).unwrap();
        assert_eq!(MFStartup(MF_VERSION + 1, MFSTARTUP_LITE).unwrap_err().code(), MF_E_BAD_STARTUP_VERSION);
        // The decoders for Opus, asked as `sys` asks: none, as an empty list and a success.
        let opus = GUID::from_values(0x0000_704F, 0x0000, 0x0010, [0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71]);
        let input = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Audio, guidSubtype: opus };
        let mut list: *mut Option<IMFActivate> = 8 as *mut _;
        let mut n = 77u32;
        MFTEnumEx(MFT_CATEGORY_AUDIO_DECODER, MFT_ENUM_FLAG_ALL, Some(&input), None, &mut list, &mut n).unwrap();
        assert_eq!((list.is_null(), n), (true, 0));
        assert_eq!(MFTEnumEx(MFT_CATEGORY_AUDIO_DECODER, MFT_ENUM_FLAG_ALL, None, None, std::ptr::null_mut(), &mut n).unwrap_err().code().0 as u32, 0x8000_4003, "nowhere to put the list");
        // The makers of types, buffers and samples: not written, each by its name.
        let e = MFCreateMediaType().unwrap_err();
        assert_eq!((e.code(), e.to_string()), (E_NOTIMPL, "MFCreateMediaType is not yet written for Linux (0x80004001)".to_string()));
        assert_eq!(MFCreateMemoryBuffer(64).unwrap_err().message(), "MFCreateMemoryBuffer is not yet written for Linux");
        assert_eq!(MFCreateSample().unwrap_err().message(), "MFCreateSample is not yet written for Linux");
        // The structure a decode loop hands over starts with no sample and no events.
        let buf = MFT_OUTPUT_DATA_BUFFER::default();
        assert!(buf.pSample.is_none() && buf.pEvents.is_none());
        assert_eq!((MF_E_TRANSFORM_NEED_MORE_INPUT.0 as u32, MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0), (0xC00D_6D72, 256));
    }
}

#[test]
fn speech_is_not_written_and_lists_no_voice() {
    use crate::Foundation::Collections::E_BOUNDS;
    use crate::Media::SpeechSynthesis::*;
    // No voice is installed: an empty list, read by index as `sys` reads it.
    let voices = SpeechSynthesizer::AllVoices().unwrap();
    assert_eq!(voices.Size().unwrap(), 0);
    assert_eq!((voices.GetAt(0).unwrap_err().code(), E_BOUNDS.0 as u32), (E_BOUNDS, 0x8000_000B));
    // And no synthesizer can be made: not written, by its name.
    let e = SpeechSynthesizer::new().unwrap_err();
    assert_eq!((e.code(), e.to_string()), (E_NOTIMPL, "SpeechSynthesizer::new is not yet written for Linux (0x80004001)".to_string()));
    assert_eq!((VoiceGender::Male.0, VoiceGender::Female.0), (0, 1));
}

// ---- what `shader` and `xlate` use: NUL-ended strings, libraries by name, and the shader tools not written ----

#[test]
fn strings_are_nul_ended_where_windows_reads_them_so() {
    unsafe fn wide(p: *const u16) -> Vec<u16> {
        let mut n = 0;
        while unsafe { *p.add(n) } != 0 {
            n += 1;
        }
        unsafe { std::slice::from_raw_parts(p, n) }.to_vec()
    }
    let h = HSTRING::from(r"C:\tools\dxil.dll");
    let text: Vec<u16> = r"C:\tools\dxil.dll".encode_utf16().collect();
    assert_eq!((h.len(), h.as_wide()), (17, &text[..]));
    assert_eq!(unsafe { wide(h.as_ptr()) }, text, "a NUL follows the text in memory");
    assert_eq!(unsafe { wide(Param::<PCWSTR>::param(&h).unwrap().0) }, text, "and so a call takes the string as its name");
    // The empty string: no text, and still a string to read.
    let empty = HSTRING::from("");
    assert_eq!((empty.len(), empty.as_wide().len(), empty == HSTRING::new()), (0, 0, true));
    assert_eq!(unsafe { *empty.as_ptr() }, 0);
    assert_eq!(unsafe { *HSTRING::new().as_ptr() }, 0);
    // A literal as bytes with its NUL.
    let s = crate::core::s!("DxcCreateInstance");
    assert_eq!(unsafe { std::ffi::CStr::from_ptr(s.as_ptr() as _) }.to_bytes(), b"DxcCreateInstance");
    assert!(PCSTR::null().is_null() && PCSTR::default().is_null() && !s.is_null());
}

#[test]
fn a_library_is_loaded_by_name_when_win_has_it_and_a_windows_file_is_not_found() {
    use crate::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    unsafe {
        // One of Windows' own, written in `win`: its functions are found by name.
        let k = LoadLibraryW(&HSTRING::from("kernel32.dll")).unwrap();
        assert!(!k.is_invalid());
        let f = GetProcAddress(k, crate::core::s!("GetLastError")).expect("a function `win` has written");
        assert_eq!(f as usize, win::process::GetLastError as *const () as usize);
        assert!(GetProcAddress(k, crate::core::s!("DxcCreateInstance")).is_none());
        assert_eq!(GetLastError(), ERROR_PROC_NOT_FOUND);
        // The shader compiler and the validator are files of Windows code: not found, by a bare
        // name or in a folder, with Windows' own error and its text.
        for name in ["dxil.dll", r"C:\Program Files\Microsoft PIX\2611.19\AgilitySDK\dxcompiler.dll"] {
            let e = LoadLibraryW(&HSTRING::from(name)).unwrap_err();
            assert_eq!(e.code(), ERROR_MOD_NOT_FOUND.to_hresult(), "{name}");
            assert_eq!(e.to_string(), "The specified module could not be found. (0x8007007E)");
        }
        assert_eq!(GetProcAddress(HMODULE::default(), crate::core::s!("GetLastError")), None, "no library, no function");
    }
}

#[test]
fn a_com_pointer_is_taken_as_iunknown_only() {
    // Through the trait, as generic code takes it: the same as `IUnknown::from_raw`.
    let (u, read) = tag();
    let raw = u.as_raw();
    let again = unsafe { <IUnknown as Interface>::from_raw(raw) };
    assert_eq!(again, u);
    // The trait's `from_raw` took the reference over without an AddRef: forget one holder so
    // the count stays the one reference that was made.
    std::mem::forget(again);
    drop(u);
    assert_eq!(read().1, 1, "destroyed once");
    // No other interface can hold an object in memory: the call says which, and gives the
    // reference it was handed back first.
    let (u, read) = tag();
    let raw = u.as_raw();
    std::mem::forget(u);
    let refused = std::panic::catch_unwind(|| unsafe { crate::Win32::Graphics::Direct3D::Dxc::IDxcCompiler3::from_raw(raw) });
    let said = refused.unwrap_err().downcast::<String>().unwrap();
    assert!(said.contains("IDxcCompiler3") && said.contains("on Linux"), "{said}");
    assert_eq!(read().1, 1, "the reference was released");
}

#[test]
fn root_signatures_pipelines_and_the_shader_compiler_are_not_written_and_say_so() {
    use crate::Win32::Graphics::Direct3D::Dxc::*;
    use crate::Win32::Graphics::Direct3D::ID3DBlob;
    use crate::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM;
    unsafe {
        let dev = ID3D12Device::over(vk::Card::open().unwrap());
        // Descriptions are data: built as the callers build them, with Direct3D's values.
        let range = D3D12_DESCRIPTOR_RANGE1 { RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_CBV, NumDescriptors: 1, Flags: D3D12_DESCRIPTOR_RANGE_FLAG_DATA_VOLATILE | D3D12_DESCRIPTOR_RANGE_FLAG_DESCRIPTORS_VOLATILE, OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND, ..Default::default() };
        assert_eq!((range.RangeType.0, range.Flags.0, range.OffsetInDescriptorsFromTableStart), (2, 3, u32::MAX));
        let param = D3D12_ROOT_PARAMETER1 { ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE, Anonymous: D3D12_ROOT_PARAMETER1_0 { DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 { NumDescriptorRanges: 1, pDescriptorRanges: &range } }, ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL };
        let desc = D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
            Version: D3D_ROOT_SIGNATURE_VERSION_1_1,
            Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 { Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 { NumParameters: 1, pParameters: &param, NumStaticSamplers: 0, pStaticSamplers: std::ptr::null(), Flags: D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT | D3D12_ROOT_SIGNATURE_FLAG_SAMPLER_HEAP_DIRECTLY_INDEXED } },
        };
        assert_eq!((desc.Version.0, desc.Anonymous.Desc_1_1.Flags.0), (2, 2049));
        // The serializer is not written: no blob, and the error names it.
        let (mut blob, mut errors): (Option<ID3DBlob>, Option<ID3DBlob>) = (None, None);
        let e = D3D12SerializeVersionedRootSignature(&desc, &mut blob, Some(&mut errors)).unwrap_err();
        assert_eq!((e.code(), e.message()), (E_NOTIMPL, "D3D12SerializeVersionedRootSignature is not yet written for Linux".to_string()));
        assert!(blob.is_none() && errors.is_none());
        // Nor are root signatures and pipelines over Vulkan.
        let e = dev.CreateRootSignature::<ID3D12RootSignature>(0, &[]).unwrap_err();
        assert_eq!((e.code(), e.message()), (E_NOTIMPL, "ID3D12Device::CreateRootSignature is not yet written over Vulkan".to_string()));
        let mut p = D3D12_GRAPHICS_PIPELINE_STATE_DESC { SampleMask: u32::MAX, RasterizerState: D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, DepthClipEnable: true.into(), ..Default::default() }, PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE, NumRenderTargets: 1, ..Default::default() };
        p.RTVFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
        p.BlendState.RenderTarget[0].RenderTargetWriteMask = 0xf;
        assert!(p.pRootSignature.is_none() && p.VS.pShaderBytecode.is_null(), "an empty description names no root signature and no program");
        let e = dev.CreateGraphicsPipelineState::<ID3D12PipelineState>(&p).unwrap_err();
        assert_eq!((e.code(), e.message()), (E_NOTIMPL, "ID3D12Device::CreateGraphicsPipelineState is not yet written over Vulkan".to_string()));
        // No debug layer: none is given, and a device has no message queue, as with the layer off.
        let mut debug: Option<ID3D12Debug> = None;
        assert_eq!(D3D12GetDebugInterface(&mut debug).unwrap_err().code(), E_NOTIMPL);
        assert!(debug.is_none());
        assert_eq!(dev.cast::<ID3D12InfoQueue>().unwrap_err().code(), E_NOINTERFACE);
        // The compiler's buffer is data; its interfaces are names no object answers.
        let text = "float4 main() : SV_Target0 { return 0; }";
        let buffer = DxcBuffer { Ptr: text.as_ptr() as _, Size: text.len(), Encoding: DXC_CP_UTF8.0 };
        assert_eq!((buffer.Encoding, DXC_OUT_OBJECT.0, DXC_OUT_ERRORS.0, DXC_OUT_DISASSEMBLY.0), (65001, 1, 2, 5));
        assert_eq!(dev.cast::<IDxcCompiler3>().unwrap_err().code(), E_NOINTERFACE);
        assert_eq!(IDxcCompiler3::IID, GUID::from_u128(0x228b4687_5a6a_4730_900c_9702b2203f54));
    }
}

#[test]
fn an_object_of_ours_is_a_com_object_in_memory() {
    unsafe {
        let dev = ID3D12Device::over(vk::Card::open().unwrap());
        let heap = ID3D12Heap::made(&dev, D3D12_HEAP_DESC::default());
        // The COM pointer is the object's address, and an interface is that pointer and no more.
        let raw = heap.as_raw();
        assert!(!raw.is_null() && size_of::<ID3D12Heap>() == 8 && size_of::<Option<ID3D12Heap>>() == 8);
        assert_eq!(std::mem::transmute_copy::<ID3D12Heap, usize>(&heap), raw as usize);
        assert!(ID3D12Heap::from_raw_borrowed(&raw) == Some(&heap) && ID3D12Heap::from_raw_borrowed(&std::ptr::null_mut()).is_none());
        // The root's three functions, through the table as a caller in memory reaches them.
        let table = &*(*(raw as *const *const IUnknown_Vtbl));
        assert_eq!(((table.AddRef)(raw), (table.Release)(raw)), (2, 1));
        let mut out = std::ptr::null_mut();
        assert_eq!((table.QueryInterface)(raw, &ID3D12Pageable::IID, &mut out), S_OK);
        assert_eq!(out, raw, "one object, one pointer, whatever the interface");
        let pageable = ID3D12Pageable::from_raw(out);
        assert_eq!((table.AddRef)(raw) - 1, 2, "the query took a reference, which `from_raw` took over");
        (table.Release)(raw);
        for other in [ID3D12Resource::IID, ID3D12Device::IID, IDXGIAdapter::IID, ID3D12InfoQueue::IID] {
            let mut out = raw;
            assert_eq!(((table.QueryInterface)(raw, &other, &mut out), out), (E_NOINTERFACE, std::ptr::null_mut()));
        }
        assert_eq!((table.QueryInterface)(raw, &IUnknown::IID, std::ptr::null_mut()), E_POINTER);
        // An untyped reference to it is the same pointer, and comes back typed by its kind only.
        let unknown: IUnknown = pageable.into();
        assert_eq!(unknown.as_raw(), raw);
        assert!(unknown.cast::<ID3D12Heap>().unwrap() == heap && unknown.cast::<ID3D12Resource>().is_err());
        let refused = std::panic::catch_unwind(|| ID3D12Resource::from_raw(heap.clone().into_raw()));
        assert!(refused.unwrap_err().downcast::<String>().unwrap().contains("ID3D12Resource"));
        // `into_raw` passes the reference on; `from_raw` takes it back.
        let passed = heap.clone().into_raw();
        drop((ID3D12Heap::from_raw(passed), unknown));
        assert_eq!(((table.AddRef)(raw), (table.Release)(raw)), (2, 1), "every reference but the first was given back");
        // The device's table answers too: a child holds its device, the device nothing.
        let mut d = std::ptr::null_mut();
        assert_eq!((heap.vtable().base__.GetDevice)(raw, &ID3D12Device3::IID, &mut d), S_OK);
        assert_eq!(d, dev.as_raw());
        drop(ID3D12Device3::from_raw(d));
        assert_eq!((heap.vtable().base__.GetDevice)(raw, &ID3D12Heap::IID, &mut d), E_NOINTERFACE);
    }
}

#[test]
fn a_name_and_private_data_are_kept_and_read_back_through_the_table() {
    unsafe {
        let dev = ID3D12Device::over(vk::Card::open().unwrap());
        let res = ID3D12Resource::made(&dev, D3D12_RESOURCE_DESC::default(), D3D12_HEAP_PROPERTIES::default(), D3D12_HEAP_FLAG_NONE);
        let (raw, v) = (res.as_raw(), &res.vtable().base__.base__.base__);
        let name_key = GUID::from_u128(0x4cca5fd8_921f_42c8_8566_70caf2a9b741);
        let (mut size, mut text) = (0u32, [0u16; 16]);
        assert_eq!(((v.GetPrivateData)(raw, &name_key, &mut size, std::ptr::null_mut()), size), (HRESULT(0x887A_0002u32 as i32), 0), "no name yet: not found");
        assert_eq!(format!("{res:?}"), format!("ID3D12Resource(resource at {raw:p})"));
        // SetName keeps the text where Direct3D keeps it; the size is asked first, as callers do.
        res.SetName(w!("depth \u{e9}")).unwrap();
        assert_eq!(((v.GetPrivateData)(raw, &name_key, &mut size, std::ptr::null_mut()), size), (S_OK, 14));
        size = 4;
        assert_eq!(((v.GetPrivateData)(raw, &name_key, &mut size, text.as_mut_ptr() as _), size, text[0]), (HRESULT(0x887A_0003u32 as i32), 14, 0), "too small a buffer: the size, and nothing written");
        size = 32;
        assert_eq!((v.GetPrivateData)(raw, &name_key, &mut size, text.as_mut_ptr() as _), S_OK);
        assert_eq!((size, String::from_utf16_lossy(&text[..7])), (14, "depth \u{e9}".to_string()));
        assert_eq!(format!("{res:?}"), format!("ID3D12Resource(resource \"depth \u{e9}\" at {raw:p})"));
        // The bindings' method reads the same record.
        let (mut asked, mut short) = (0u32, [0u16; 2]);
        res.GetPrivateData(&name_key, &mut asked, None).unwrap();
        assert_eq!(asked, 14);
        asked = 4;
        assert_eq!(res.GetPrivateData(&name_key, &mut asked, Some(short.as_mut_ptr() as _)).unwrap_err().code(), HRESULT(0x887A_0003u32 as i32));
        // The table's own SetName and SetPrivateData are the same record; null takes it off.
        assert_eq!((v.SetName)(raw, w!("z")), S_OK);
        assert_eq!(((v.GetPrivateData)(raw, &name_key, &mut size, std::ptr::null_mut()), size), (S_OK, 2));
        let key = GUID::from_u128(0x5e1c0a7d_4b1e_4f0b_9a51_3c2d6e8f7a20);
        assert_eq!((v.SetPrivateData)(raw, &key, 3, [7u8, 8, 9].as_ptr() as _), S_OK);
        let mut three = [0u8; 3];
        size = 3;
        assert_eq!(((v.GetPrivateData)(raw, &key, &mut size, three.as_mut_ptr() as _), three), (S_OK, [7, 8, 9]));
        assert_eq!((v.SetPrivateData)(raw, &key, 0, std::ptr::null()), S_OK);
        assert_eq!((v.GetPrivateData)(raw, &key, &mut size, std::ptr::null_mut()), HRESULT(0x887A_0002u32 as i32));
        // A reference put on it through the table is held, read back with one more, and given back.
        let (held, read) = tag();
        assert_eq!((v.SetPrivateDataInterface)(raw, &key, held.as_raw()), S_OK);
        assert_eq!(read(), (2, 0));
        let mut back = 0usize;
        size = 8;
        assert_eq!(((v.GetPrivateData)(raw, &key, &mut size, &mut back as *mut usize as _), back), (S_OK, held.as_raw() as usize));
        assert_eq!(read(), (3, 0), "GetPrivateData gave a reference of its own");
        drop(IUnknown::from_raw(back as _));
        assert_eq!((v.SetPrivateDataInterface)(raw, &key, std::ptr::null_mut()), S_OK);
        assert_eq!(read(), (1, 0));
    }
}

#[test]
fn queues_and_lists_keep_what_they_were_made_with_and_their_calls_are_not_yet_written() {
    unsafe {
        let dev = ID3D12Device::over(vk::Card::open().unwrap());
        // Nothing public makes either, and each maker says so by name.
        let desc = D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_COMPUTE, Priority: 100, Flags: D3D12_COMMAND_QUEUE_FLAG_NONE, NodeMask: 1 };
        let e = dev.CreateCommandQueue::<ID3D12CommandQueue>(&desc).unwrap_err();
        assert_eq!((e.code(), e.message()), (E_NOTIMPL, "ID3D12Device::CreateCommandQueue is not yet written over Vulkan".to_string()));
        assert_eq!(dev.CreateCommandAllocator::<ID3D12CommandAllocator>(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap_err().message(), "ID3D12Device::CreateCommandAllocator is not yet written over Vulkan");
        assert_eq!(dev.CreateCommandList::<_, _, ID3D12GraphicsCommandList>(0, D3D12_COMMAND_LIST_TYPE_DIRECT, None::<&ID3D12CommandAllocator>, None::<&ID3D12PipelineState>).unwrap_err().code(), E_NOTIMPL);
        // The records: a queue's description, a list's type, by method and through the table.
        let queue = ID3D12CommandQueue::made(&dev, desc);
        assert_eq!(queue.GetDesc(), desc);
        assert!(queue.cast::<ID3D12Pageable>().is_ok() && queue.cast::<ID3D12CommandList>().is_err());
        let list = ID3D12GraphicsCommandList::made(&dev, D3D12_COMMAND_LIST_TYPE_COPY);
        let list7: ID3D12GraphicsCommandList7 = list.cast().unwrap();
        assert_eq!((list.GetType(), (list7.vtable().base__.base__.base__.base__.base__.base__.base__.base__.GetType)(list.as_raw())), (D3D12_COMMAND_LIST_TYPE_COPY, D3D12_COMMAND_LIST_TYPE_COPY));
        assert!(list.cast::<ID3D12GraphicsCommandList10>().is_ok() && list.cast::<ID3D12DeviceChild>().is_ok() && list.cast::<ID3D12Pageable>().is_err(), "a list is a device child, not pageable");
        // What needs the card: E_NOTIMPL by name from the methods, E_NOTIMPL or nothing from
        // the tables' slots, and a zero where the answer is a value.
        let fence = dev.CreateFence::<ID3D12Fence>(0, D3D12_FENCE_FLAG_NONE);
        assert!(fence.is_err());
        assert_eq!(queue.Signal(None::<&ID3D12Fence>, 1).unwrap_err().message(), "ID3D12CommandQueue::Signal is not yet written over Vulkan");
        assert_eq!(list.Close().unwrap_err().message(), "ID3D12GraphicsCommandList::Close is not yet written over Vulkan");
        let v = list.vtable();
        assert_eq!((v.Close)(list.as_raw()), E_NOTIMPL);
        (v.DrawInstanced)(list.as_raw(), 3, 1, 0, 0);
        (queue.vtable().ExecuteCommandLists)(queue.as_raw(), 1, &list.as_raw());
        let mut made = std::ptr::null_mut();
        let hr = (dev.cast::<ID3D12Device10>().unwrap().vtable().CreateCommittedResource3)(dev.as_raw(), &D3D12_HEAP_PROPERTIES::default(), D3D12_HEAP_FLAG_NONE, &D3D12_RESOURCE_DESC1::default(), D3D12_BARRIER_LAYOUT_COMMON, std::ptr::null(), std::ptr::null_mut(), 0, std::ptr::null(), &ID3D12Resource::IID, &mut made);
        assert_eq!((hr, made), (E_NOTIMPL, std::ptr::null_mut()));
        let res = ID3D12Resource::made(&dev, D3D12_RESOURCE_DESC::default(), D3D12_HEAP_PROPERTIES::default(), D3D12_HEAP_FLAG_NONE);
        assert_eq!((res.vtable().GetGPUVirtualAddress)(res.as_raw()), 0);
        // The readers of a serialized root signature are not written for Linux.
        let mut reader = std::ptr::null_mut();
        let e = D3D12CreateVersionedRootSignatureDeserializer([0u8; 4].as_ptr() as _, 4, &ID3D12VersionedRootSignatureDeserializer::IID, &mut reader).unwrap_err();
        assert_eq!((e.code(), e.message(), reader), (E_NOTIMPL, "D3D12CreateVersionedRootSignatureDeserializer is not yet written for Linux".to_string(), std::ptr::null_mut()));
        assert_eq!(dev.cast::<ID3D12DeviceRemovedExtendedData>().unwrap_err().code(), E_NOINTERFACE);
    }
}

#[test]
fn direct3ds_structures_and_values_are_its_own() {
    use crate::Win32::Graphics::Dxgi::Common::*;
    // Sizes the graphics crate relies on when it writes these as raw words, as Direct3D lays
    // them out on a 64-bit system (the build asserts more of them where they are defined).
    assert_eq!((size_of::<D3D12_RESOURCE_BARRIER>(), size_of::<D3D12_TEXTURE_COPY_LOCATION>(), size_of::<D3D12_RESOURCE_DESC1>(), size_of::<D3D12_TEXTURE_BARRIER>(), size_of::<D3D12_BARRIER_GROUP>()), (32, 48, 64, 64, 16));
    assert_eq!((size_of::<D3D12_SHADER_RESOURCE_VIEW_DESC>(), size_of::<D3D12_VIEWPORT>(), size_of::<RECT>(), size_of::<DXGI_SWAP_CHAIN_DESC1>(), std::mem::offset_of!(D3D12_RESOURCE_TRANSITION_BARRIER, StateBefore)), (40, 24, 16, 48, 12));
    // A legacy transition as the graphics crate writes it, four words, read as the structure.
    let words = [0usize, 0, 0xffff_ffff | (D3D12_RESOURCE_STATE_COPY_DEST.0 as usize) << 32, D3D12_RESOURCE_STATE_UNORDERED_ACCESS.0 as usize];
    let b = unsafe { &*(words.as_ptr() as *const D3D12_RESOURCE_BARRIER) };
    let t = unsafe { &b.Anonymous.Transition };
    assert_eq!((b.Type, b.Flags, t.pResource.is_none(), t.Subresource, t.StateBefore, t.StateAfter), (D3D12_RESOURCE_BARRIER_TYPE_TRANSITION, D3D12_RESOURCE_BARRIER_FLAG_NONE, true, D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS));
    // Values, as Direct3D numbers them.
    assert_eq!((D3D12_RESOURCE_STATE_COPY_DEST.0, D3D12_RESOURCE_STATE_UNORDERED_ACCESS.0, D3D12_RESOURCE_STATE_RESOLVE_SOURCE.0, D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS.0, D3D12_BARRIER_LAYOUT_COMMON.0), (0x400, 0x8, 0x2000, 3, 0));
    assert_eq!((DXGI_FORMAT_D32_FLOAT.0, DXGI_FORMAT_R16G16B16A16_FLOAT.0, DXGI_FORMAT_B8G8R8A8_UNORM.0, D3D12_COMMAND_LIST_TYPE_COMPUTE.0, D3D12_QUERY_TYPE_TIMESTAMP.0, D3D_ROOT_SIGNATURE_VERSION_1_2.0), (40, 10, 87, 2, 2, 3));
    assert_eq!((ID3D12GraphicsCommandList::IID, ID3D12CommandQueue::IID), (GUID::from_u128(0x5b160d0f_ac1b_4185_8ba8_b3ae42a5a455), GUID::from_u128(0x0ec870a6_5d7e_4c22_8cfc_5baae07616ed)));
}

#[test]
fn windows_timers_and_priorities_are_not_written_and_answer_as_windows_does_without_them() {
    use crate::Win32::System::LibraryLoader::GetModuleHandleW;
    use crate::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn never(_: HWND, _: LPARAM) -> BOOL {
        panic!("no window exists to be listed")
    }
    unsafe {
        // No window: none is listed, and no handle is one.
        assert!(!EnumThreadWindows(GetCurrentThreadId(), Some(never), LPARAM(0)).as_bool());
        win::process::SetLastError(0);
        assert_eq!((GetWindowLongW(HWND::default(), GWL_STYLE), GetLastError().0, WS_CAPTION.0, GWL_STYLE.0), (0, 1400, 0x00C0_0000, -16));
        // No waitable timer, no thread priority: each fails with Windows' "not supported here".
        let e = CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0).unwrap_err();
        assert_eq!((e.code(), e.message()), (HRESULT::from_win32(120), "This function is not supported on this system.".to_string()));
        assert_eq!(SetWaitableTimer(HANDLE::default(), &-10_000, 0, None, None, false).unwrap_err().code(), HRESULT::from_win32(6));
        assert_eq!((GetThreadPriority(GetCurrentThread()) as u32, GetLastError().0), (THREAD_PRIORITY_ERROR_RETURN, 120));
        assert_eq!(SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_IDLE).unwrap_err().code(), HRESULT::from_win32(120));
        // What is real beside them: the thread's pseudo-handle, an event set through the
        // bindings, the program's own module handle.
        assert_eq!(GetCurrentThread().0 as isize, -2);
        let event = CreateEventW(None, true, false, PCWSTR::null()).unwrap();
        assert_eq!(WaitForSingleObjectEx(event, 0, true), WAIT_TIMEOUT);
        SetEvent(event).unwrap();
        assert_eq!(WaitForSingleObjectEx(event, INFINITE, false), WAIT_OBJECT_0);
        CloseHandle(event).unwrap();
        assert!(!GetModuleHandleW(PCWSTR::null()).unwrap().is_invalid());
        // Strings: a wide literal made at compile time, and both kinds read back.
        let wide = w!("a\u{e9}\u{1f600}");
        assert_eq!((wide.as_wide(), wide.to_string().unwrap()), (&[0x61, 0xe9, 0xd83d, 0xde00][..], "a\u{e9}\u{1f600}".to_string()));
        assert_eq!((s!("main").to_string().unwrap(), s!("main").as_bytes().len(), w!("").as_wide().len()), ("main".to_string(), 4, 0));
    }
}

