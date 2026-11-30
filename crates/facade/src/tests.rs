//! What the facade answers for real, shown through the bindings' own types: the Win32 memory
//! calls over `win`, the COM root, and the bookkeeping of the Direct3D objects; and that what
//! is not yet written says so.
//!
//! Tests of one process run on several threads: a fixed address used here is far from where
//! Linux places its own mappings (around 0x5300_0000_0000), and each test has its own.

use crate::core::*;
use crate::Win32::Foundation::*;
use crate::Win32::Graphics::Direct3D::{D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_12_2};
use crate::Win32::Graphics::Direct3D12::*;
use crate::Win32::Graphics::Dxgi::*;
use crate::Win32::System::Diagnostics::Debug::*;
use crate::Win32::System::Memory::*;
use crate::Win32::System::SystemInformation::*;
use crate::Win32::System::Threading::*;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

mod draws;

/// An allocator's upload memory, used the same way between Resets, stays the same: an ask larger
/// than a block (a copy's way between pictures) once each time does not make every later ask
/// take a new block (it did: a new block went after the last, past the blocks still free); and
/// an allocator keeps what its lists use, not the most they ever used (the game's allocators
/// grew by gigabytes in minutes until the card refused a submission).
#[test]
fn an_allocators_upload_memory_used_alike_between_resets_does_not_grow() {
    let _dev = device();
    let a = crate::work::Allocator::new().unwrap();
    // Each round: 9000 small asks (root constants) with one large ask among them, at one of a
    // few places, as a frame's lists vary.
    let round = |a: &crate::work::Allocator, at: usize| {
        for i in 0..9000 {
            if i == at {
                a.space(3 << 20).unwrap();
            }
            a.upload(&[7u8; 80]).unwrap();
        }
        a.reset().unwrap();
    };
    let places = [1000, 4000, 7000, 2500];
    for at in places {
        round(&a, at);
    }
    let settled = a.upload_bytes();
    for k in 0..40 {
        round(&a, places[k % places.len()]);
    }
    assert!(a.upload_bytes() <= settled, "the blocks after one round of each kind suffice for every later round ({} bytes, {settled} before)", a.upload_bytes());
    // Rounds of small asks only: the large blocks, and the blocks no round uses, go.
    for _ in 0..12 {
        for _ in 0..9000 {
            a.upload(&[7u8; 80]).unwrap();
        }
        a.reset().unwrap();
    }
    assert!(a.upload_bytes() <= 3 << 20, "an allocator keeps what its lists use: {} bytes for 9000 asks of 256", a.upload_bytes());
}
mod graphics;
mod state;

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

/// The process's device, as the runtime asks for it: on the default adapter.
pub(crate) fn device() -> ID3D12Device {
    let mut d: Option<ID3D12Device> = None;
    unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut d) }.unwrap();
    d.unwrap()
}

/// A buffer's description as Direct3D asks one.
fn buffer_of(width: u64, flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: width, Height: 1, DepthOrArraySize: 1, MipLevels: 1, SampleDesc: Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, Flags: flags, ..Default::default() }
}

/// A buffer with memory of its own in a heap of type `ty`.
unsafe fn committed(dev: &ID3D12Device, ty: D3D12_HEAP_TYPE, width: u64) -> ID3D12Resource {
    let mut r: Option<ID3D12Resource> = None;
    unsafe { dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: ty, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &buffer_of(width, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COMMON, None, &mut r) }.unwrap();
    r.unwrap()
}

/// Whether the card reads, in `from`'s first `len` bytes, the pattern `written` put there
/// through the processor's address: the card copies them into a read-back buffer, which is
/// then mapped and compared with the pattern (not with the source's own mapping: reading card
/// memory back through a write-combined mapping takes seconds a megabyte). The copy is
/// recorded with `vk::Card::run` on the Vulkan buffers behind the two Direct3D resources, so
/// these tests of memory stand apart from command lists (which `graphics` proves).
unsafe fn the_card_reads(dev: &ID3D12Device, from: &ID3D12Resource, len: usize) -> bool {
    unsafe {
        let back = committed(dev, D3D12_HEAP_TYPE_READBACK, len as u64);
        let (src, dst) = (from.buffer().unwrap().raw(), back.buffer().unwrap().raw());
        let card = dev.card();
        card.run(|list| card.device.cmd_copy_buffer(list, src, dst, &[vk::ash::vk::BufferCopy { src_offset: 0, dst_offset: 0, size: len as u64 }])).unwrap();
        let mut p = std::ptr::null_mut();
        back.Map(0, None, Some(&mut p)).unwrap();
        let same = std::slice::from_raw_parts(p as *const u8, len).iter().enumerate().all(|(i, &b)| b == pattern(i));
        back.Unmap(0, None);
        same
    }
}

/// The test pattern's byte `i`: no two pages alike, no page of one value.
fn pattern(i: usize) -> u8 {
    (i * 29 + i / 4096) as u8
}

/// The pattern written over `len` bytes at `at`.
unsafe fn written(at: *mut u8, len: usize) {
    for (i, b) in unsafe { std::slice::from_raw_parts_mut(at, len) }.iter_mut().enumerate() {
        *b = pattern(i);
    }
}

#[test]
fn a_device_is_made_over_the_process_one_card_and_dxgi_describes_it() {
    unsafe {
        // One device for the process, however often and through whichever adapter it is asked.
        let dev = device();
        let card = dev.card().clone();
        assert!(device() == dev && std::sync::Arc::ptr_eq(device().card(), &card), "the same device over the same card");
        assert!(dev.cast::<ID3D12Device10>().is_ok() && dev.cast::<ID3D12Device14>().is_ok());
        let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
        let adapter = factory.EnumAdapters(0).unwrap();
        assert_eq!(factory.EnumAdapters(1).unwrap_err().code(), DXGI_ERROR_NOT_FOUND, "one card, one adapter");
        assert_eq!(factory.EnumAdapters1(1).unwrap_err().code(), DXGI_ERROR_NOT_FOUND);
        let mut through: Option<ID3D12Device3> = None;
        D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut through).unwrap();
        assert!(through.unwrap().cast::<ID3D12Device>().unwrap() == dev);
        // Not an adapter; a level no card is read as reaching; an interface a device has not.
        let mut none: Option<ID3D12Device> = None;
        assert_eq!(D3D12CreateDevice(&factory, D3D_FEATURE_LEVEL_11_0, &mut none).unwrap_err().code(), E_INVALIDARG);
        let e = D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_2, &mut none).unwrap_err();
        assert_eq!(e.code(), HRESULT(0x887A_0004u32 as i32), "{e}");
        let mut no_heap: Option<ID3D12Heap> = None;
        assert_eq!(D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut no_heap).unwrap_err().code(), E_NOINTERFACE);
        assert!(none.is_none() && no_heap.is_none());

        // The adapter is the card: its name, its identifiers, its memory.
        let (d, d1) = (adapter.GetDesc().unwrap(), factory.EnumAdapters1(0).unwrap().GetDesc1().unwrap());
        let name = String::from_utf16_lossy(&d.Description[..d.Description.iter().position(|&c| c == 0).unwrap()]);
        assert_eq!((name.as_str(), d.VendorId, d.DeviceId), (card.name(), card.facts().vendor_id, card.facts().device_id));
        assert_eq!((d1.Description, d1.AdapterLuid, d1.Flags & 2 != 0), (d.Description, d.AdapterLuid, card.facts().software));
        assert!(d.DedicatedVideoMemory + d.SharedSystemMemory > 0 && (d.DedicatedVideoMemory > 0) == card.facts().discrete, "{} + {}", d.DedicatedVideoMemory, d.SharedSystemMemory);
        // Found again by the identifier the device gives, and by no other.
        let luid = dev.GetAdapterLuid();
        assert!(luid == d.AdapterLuid && luid != LUID::default());
        let again: IDXGIAdapter3 = factory.EnumAdapterByLuid(luid).unwrap();
        assert_eq!(factory.EnumAdapterByLuid::<IDXGIAdapter3>(LUID { LowPart: luid.LowPart ^ 1, HighPart: luid.HighPart }).unwrap_err().code(), DXGI_ERROR_NOT_FOUND);
        // A software adapter only when the card opened is a software renderer.
        let warp = factory.EnumWarpAdapter::<IDXGIAdapter>();
        assert_eq!(warp.is_ok(), card.facts().software, "{:?}", warp.err().map(|e| e.to_string()));

        // The memory budget is read: this process's budget and use of the card's own memory
        // and of the system memory it reaches.
        let (mut local, mut other) = (DXGI_QUERY_VIDEO_MEMORY_INFO::default(), DXGI_QUERY_VIDEO_MEMORY_INFO::default());
        again.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut local).unwrap();
        again.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, &mut other).unwrap();
        assert!(local.Budget > 0 && (other.Budget > 0) == card.budget().iter().any(|h| !h.device_local), "{local:?} {other:?}");
        assert_eq!((local.AvailableForReservation, local.CurrentReservation), (0, 0));
        // A heap made shows in the use (the driver's own count, or ours where it has none).
        let mut heap: Option<ID3D12Heap> = None;
        dev.CreateHeap(&D3D12_HEAP_DESC { SizeInBytes: 64 << 20, Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, Alignment: 0, Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS }, &mut heap).unwrap();
        let mut with = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        again.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut with).unwrap();
        eprintln!("{name}: local budget {} MiB, in use {} MiB, {} MiB with a 64 MiB heap more; non-local budget {} MiB, in use {} MiB", local.Budget >> 20, local.CurrentUsage >> 20, with.CurrentUsage >> 20, other.Budget >> 20, other.CurrentUsage >> 20);
        assert_eq!(again.QueryVideoMemoryInfo(1, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut local).unwrap_err().code(), E_INVALIDARG);
        assert_eq!(again.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP(7), &mut local).unwrap_err().code(), E_INVALIDARG);
        // A budget event is taken and numbered (nothing signals it yet, as its text says).
        let event = CreateEventW(None, false, false, None).unwrap();
        assert_eq!((again.RegisterVideoMemoryBudgetChangeNotificationEvent(event).unwrap(), again.RegisterVideoMemoryBudgetChangeNotificationEvent(event).unwrap()), (1, 2));
        assert_eq!(again.RegisterVideoMemoryBudgetChangeNotificationEvent(HANDLE::default()).unwrap_err().code(), E_INVALIDARG);
        assert_eq!(WaitForSingleObject(event, 0), WAIT_TIMEOUT);
        CloseHandle(event).unwrap();
        // What DXGI does with a window is not yet written.
        assert_eq!(adapter.CheckInterfaceSupport(&IDXGIDevice::IID).unwrap_err().code(), E_NOTIMPL);
    }
}

#[test]
fn the_cards_features_are_answered_from_vulkan_or_said_absent() {
    unsafe {
        let dev = device();
        let f = dev.card().facts().clone();
        unsafe fn ask<T: Default>(dev: &ID3D12Device, feature: D3D12_FEATURE) -> Result<T> {
            let mut t = T::default();
            unsafe { dev.CheckFeatureSupport(feature, &mut t as *mut T as _, size_of::<T>() as u32) }.map(|()| t)
        }
        // Each field with a Vulkan counterpart says what Vulkan says.
        let o: D3D12_FEATURE_DATA_D3D12_OPTIONS = ask(&dev, D3D12_FEATURE_D3D12_OPTIONS).unwrap();
        assert_eq!((o.OutputMergerLogicOp.as_bool(), o.TypedUAVLoadAdditionalFormats.as_bool()), (f.core.logic_op == 1, f.core.shader_storage_image_extended_formats == 1));
        assert_eq!(o.ResourceBindingTier.0, if f.descriptor_indexing && f.max_update_after_bind_descriptors >= 1_000_000 { 3 } else { 1 });
        // What has no mapping yet reads absent, never a guess.
        assert_eq!((o.TiledResourcesTier.0, o.ConservativeRasterizationTier.0, o.ROVsSupported.as_bool(), o.MaxGPUVirtualAddressBitsPerResource), (0, 0, false, 0));
        let o1: D3D12_FEATURE_DATA_D3D12_OPTIONS1 = ask(&dev, D3D12_FEATURE_D3D12_OPTIONS1).unwrap();
        assert_eq!((o1.Int64ShaderOps.as_bool(), o1.TotalLaneCount), (f.core.shader_int64 == 1, 0));
        assert!(o1.WaveLaneCountMin <= o1.WaveLaneCountMax && (!o1.WaveOps.as_bool() || o1.WaveLaneCountMin > 0));
        let o5: D3D12_FEATURE_DATA_D3D12_OPTIONS5 = ask(&dev, D3D12_FEATURE_D3D12_OPTIONS5).unwrap();
        assert_eq!(o5.RaytracingTier.0 >= 11, f.acceleration_structure && f.ray_tracing_pipeline && f.trace_rays_indirect && f.ray_query);
        let o7: D3D12_FEATURE_DATA_D3D12_OPTIONS7 = ask(&dev, D3D12_FEATURE_D3D12_OPTIONS7).unwrap();
        assert_eq!((o7.MeshShaderTier.0 == 10, o7.SamplerFeedbackTier.0), (f.mesh_shader && f.task_shader, 0));
        let o12: D3D12_FEATURE_DATA_D3D12_OPTIONS12 = ask(&dev, D3D12_FEATURE_D3D12_OPTIONS12).unwrap();
        assert_eq!((o12.EnhancedBarriersSupported.as_bool(), o12.RelaxedFormatCastingSupported.as_bool()), (f.synchronization2, false));
        let o13: D3D12_FEATURE_DATA_D3D12_OPTIONS13 = ask(&dev, D3D12_FEATURE_D3D12_OPTIONS13).unwrap();
        assert!(o13.UnrestrictedBufferTextureCopyPitchSupported.as_bool() && !o13.AlphaBlendFactorSupported.as_bool());
        let o16: D3D12_FEATURE_DATA_D3D12_OPTIONS16 = ask(&dev, D3D12_FEATURE_D3D12_OPTIONS16).unwrap();
        // A GPU upload heap is said to be there exactly when one can be made.
        let mut heap: Option<ID3D12Heap> = None;
        let made = dev.CreateHeap(&D3D12_HEAP_DESC { SizeInBytes: 1 << 20, Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_GPU_UPLOAD, ..Default::default() }, Alignment: 0, Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS }, &mut heap);
        assert_eq!(o16.GPUUploadHeapSupported.as_bool(), made.is_ok(), "{:?}", made.err().map(|e| e.to_string()));
        assert!(made.is_ok() || made.unwrap_err().code() == E_INVALIDARG);
        eprintln!(
            "{}: binding tier {}, typed UAV loads {}, waves {} ({}..{} lanes), int64 {}, ray tracing tier {}, mesh tier {}, enhanced barriers {}, GPU upload heaps {}",
            dev.card().name(), o.ResourceBindingTier.0, o.TypedUAVLoadAdditionalFormats.as_bool(), o1.WaveOps.as_bool(), o1.WaveLaneCountMin, o1.WaveLaneCountMax, o1.Int64ShaderOps.as_bool(), o5.RaytracingTier.0, o7.MeshShaderTier.0, o12.EnhancedBarriersSupported.as_bool(), o16.GPUUploadHeapSupported.as_bool()
        );

        // The three promises (`features`): the shader model and the root signature version
        // are the lower of what is asked and what the card's Vulkan allows the later work;
        // the shader-visible heaps' sizes come from the card's descriptor limits.
        let indexed = f.descriptor_indexing && f.max_update_after_bind_descriptors >= 1_000_000;
        let promised = if indexed && f.api_version >= vk::ash::vk::API_VERSION_1_3 { 0x66 } else if f.api_version >= vk::ash::vk::API_VERSION_1_1 { 0x60 } else { 0x51 };
        for (asked, answered) in [(D3D_SHADER_MODEL_6_8.0, promised), (D3D_SHADER_MODEL_6_6.0, promised), (0x60, promised.min(0x60)), (0x51, 0x51)] {
            let mut model = D3D12_FEATURE_DATA_SHADER_MODEL { HighestShaderModel: D3D_SHADER_MODEL(asked) };
            dev.CheckFeatureSupport(D3D12_FEATURE_SHADER_MODEL, &mut model as *mut _ as _, size_of_val(&model) as u32).unwrap();
            assert_eq!(model.HighestShaderModel.0, answered, "asked {asked:#x}");
        }
        for (asked, answered) in [(D3D_ROOT_SIGNATURE_VERSION_1_2, D3D_ROOT_SIGNATURE_VERSION_1_1), (D3D_ROOT_SIGNATURE_VERSION_1_1, D3D_ROOT_SIGNATURE_VERSION_1_1), (D3D_ROOT_SIGNATURE_VERSION_1_0, D3D_ROOT_SIGNATURE_VERSION_1_0)] {
            let mut root = D3D12_FEATURE_DATA_ROOT_SIGNATURE { HighestVersion: asked };
            dev.CheckFeatureSupport(D3D12_FEATURE_ROOT_SIGNATURE, &mut root as *mut _ as _, size_of_val(&root) as u32).unwrap();
            assert_eq!(root.HighestVersion, answered);
        }
        let o19: D3D12_FEATURE_DATA_D3D12_OPTIONS19 = ask(&dev, D3D12_FEATURE_D3D12_OPTIONS19).unwrap();
        let least = f.max_set_sampled_images.min(f.max_set_storage_images).min(f.max_set_uniform_buffers).min(f.max_set_storage_buffers).min(f.max_update_after_bind_descriptors / 4).min(f.max_stage_update_after_bind.saturating_sub(f.max_set_samplers.min(2048) + 4096) / 6);
        assert_eq!((o19.MaxViewDescriptorHeapSize, o19.MaxSamplerDescriptorHeapSize), if f.descriptor_indexing { (least, f.max_set_samplers.min(2048)) } else { (0, 0) });
        assert_eq!((o19.MaxSamplerDescriptorHeapSizeWithStaticSamplers, o19.RasterizerDesc2Supported.as_bool()), (o19.MaxSamplerDescriptorHeapSize, false));
        // A shader-visible heap is made up to those sizes and refused past them.
        let visible = |ty, n| dev.CreateDescriptorHeap::<ID3D12DescriptorHeap>(&D3D12_DESCRIPTOR_HEAP_DESC { Type: ty, NumDescriptors: n, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0 });
        if o19.MaxSamplerDescriptorHeapSize > 0 {
            assert!(visible(D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, o19.MaxSamplerDescriptorHeapSize).is_ok());
        }
        assert_eq!(visible(D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, o19.MaxSamplerDescriptorHeapSize + 1).unwrap_err().code(), E_INVALIDARG);
        if o19.MaxViewDescriptorHeapSize < u32::MAX {
            assert_eq!(visible(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, o19.MaxViewDescriptorHeapSize + 1).unwrap_err().code(), E_INVALIDARG);
        }
        eprintln!("{}: shader model promised {promised:#x}, view heap {} slots, sampler heap {} slots", dev.card().name(), o19.MaxViewDescriptorHeapSize, o19.MaxSamplerDescriptorHeapSize);

        // A format's support is what Vulkan says of its counterpart, in Direct3D's bits.
        let support = |format: i32| {
            let mut s = D3D12_FEATURE_DATA_FORMAT_SUPPORT { Format: Common::DXGI_FORMAT(format), ..Default::default() };
            dev.CheckFeatureSupport(D3D12_FEATURE_FORMAT_SUPPORT, &mut s as *mut _ as _, size_of_val(&s) as u32).map(|()| (s.Support1.0, s.Support2.0))
        };
        let features = |format| dev.card().format_properties(format).optimal_tiling_features;
        use vk::ash::vk::{Format as V, FormatFeatureFlags as F};
        let (rgba, _) = support(28).unwrap();
        // Every Vulkan card samples, filters, renders to and blends R8G8B8A8_UNORM (the specification's required formats).
        assert_eq!(rgba & (0x20 | 0x100 | 0x200 | 0x1000 | 0x4000 | 0x8000 | 0x10_0000), 0x20 | 0x100 | 0x200 | 0x1000 | 0x4000 | 0x8000 | 0x10_0000, "{rgba:#x}");
        assert_eq!(rgba & D3D12_FORMAT_SUPPORT1_DEPTH_STENCIL.0, 0);
        assert_eq!(rgba & D3D12_FORMAT_SUPPORT1_TYPED_UNORDERED_ACCESS_VIEW.0 != 0, features(V::R8G8B8A8_UNORM).contains(F::STORAGE_IMAGE));
        let (d32, _) = support(40).unwrap();
        assert_eq!((d32 & D3D12_FORMAT_SUPPORT1_DEPTH_STENCIL.0 != 0, d32 & D3D12_FORMAT_SUPPORT1_RENDER_TARGET.0), (features(V::D32_SFLOAT).contains(F::DEPTH_STENCIL_ATTACHMENT), 0));
        // The typeless form of a depth family is no target itself; D24S8 is supported only where the card has it.
        assert_eq!(support(19).unwrap().0 & (D3D12_FORMAT_SUPPORT1_DEPTH_STENCIL.0 | D3D12_FORMAT_SUPPORT1_RENDER_TARGET.0), 0);
        assert_eq!(support(45).unwrap().0 & D3D12_FORMAT_SUPPORT1_DEPTH_STENCIL.0 != 0, features(V::D24_UNORM_S8_UINT).contains(F::DEPTH_STENCIL_ATTACHMENT));
        assert_eq!(support(71).unwrap().0 & 0x20 != 0, f.core.texture_compression_bc == 1, "BC1 as a texture where the card has BC");
        let (r32u, r32u2) = support(42).unwrap();
        assert_eq!((r32u & 0x4, r32u2 & 0x40 != 0), (0x4, features(V::R32_UINT).contains(F::STORAGE_IMAGE)), "R32_UINT: an index format, and read as storage where it is storage");
        // A format's planes; and a format the table has not says so and leaves the structure alone.
        let planes = |format: i32| {
            let mut i = D3D12_FEATURE_DATA_FORMAT_INFO { Format: Common::DXGI_FORMAT(format), PlaneCount: 99 };
            dev.CheckFeatureSupport(D3D12_FEATURE_FORMAT_INFO, &mut i as *mut _ as _, size_of_val(&i) as u32).map(|()| i.PlaneCount).map_err(|e| (e.code(), i.PlaneCount))
        };
        assert_eq!((planes(28), planes(20), planes(44), planes(40), planes(71)), (Ok(1), Ok(2), Ok(2), Ok(1), Ok(1)));
        assert_eq!(planes(88), Err((E_NOTIMPL, 99)));
        let e = support(88).unwrap_err();
        assert_eq!((e.code(), e.message()), (E_NOTIMPL, "CheckFeatureSupport: DXGI format 88 is not in the table of formats written over Vulkan".to_string()));
        // What Vulkan cannot say answers by name and leaves the structure alone.
        let mut room = [0u8; 8];
        let e = dev.CheckFeatureSupport(D3D12_FEATURE(6), room.as_mut_ptr() as _, 8).unwrap_err();
        assert_eq!((e.code(), e.message(), room), (E_NOTIMPL, "ID3D12Device::CheckFeatureSupport of the card's address bits is not yet written over Vulkan".to_string(), [0u8; 8]));
        // A feature not known here, a structure of another size, no structure: E_INVALIDARG, as Direct3D.
        let mut o16 = D3D12_FEATURE_DATA_D3D12_OPTIONS16::default();
        assert_eq!(dev.CheckFeatureSupport(D3D12_FEATURE(2), &mut o16 as *mut _ as _, 8).unwrap_err().code(), E_INVALIDARG);
        assert_eq!(dev.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS16, &mut o16 as *mut _ as _, 4).unwrap_err().code(), E_INVALIDARG);
        assert_eq!(dev.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS16, std::ptr::null_mut(), 8).unwrap_err().code(), E_INVALIDARG);
        assert_eq!(o16, D3D12_FEATURE_DATA_D3D12_OPTIONS16::default());
    }
}

#[test]
fn buffers_live_in_the_cards_memory_and_are_mapped_addressed_and_sized() {
    unsafe {
        let dev = device();
        // A buffer with memory of its own in an upload heap: zeroed, mapped, written by the
        // processor, read by the card; the same through its table.
        let len = 3 * LINE + 100;
        let up = committed(&dev, D3D12_HEAP_TYPE_UPLOAD, len as u64);
        let (mut p, mut q) = (std::ptr::null_mut(), std::ptr::null_mut());
        up.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }), Some(&mut p)).unwrap();
        assert_eq!((up.vtable().Map)(up.as_raw(), 0, std::ptr::null(), &mut q), S_OK);
        assert!(!p.is_null() && p == q, "one mapping for the buffer's life");
        assert!(std::slice::from_raw_parts(p as *const u8, len).iter().all(|&b| b == 0), "a committed buffer is given zeroed");
        written(p as *mut u8, len);
        assert!(the_card_reads(&dev, &up, len));
        up.Map(0, None, None).unwrap();
        (up.vtable().Unmap)(up.as_raw(), 0, std::ptr::null());
        assert_eq!(up.Map(1, None, Some(&mut q)).unwrap_err().code(), E_INVALIDARG, "a buffer has one subresource");
        // Its description and its heap's properties are what it was made with.
        let (mut props, mut flags) = (D3D12_HEAP_PROPERTIES::default(), D3D12_HEAP_FLAG_SHARED);
        up.GetHeapProperties(Some(&mut props), Some(&mut flags)).unwrap();
        assert_eq!((up.GetDesc(), props.Type, flags), (buffer_of(len as u64, D3D12_RESOURCE_FLAG_NONE), D3D12_HEAP_TYPE_UPLOAD, D3D12_HEAP_FLAG_NONE));

        // The card's address of a buffer: Vulkan's own, where the card gives one; each buffer its own.
        let default = committed(&dev, D3D12_HEAP_TYPE_DEFAULT, len as u64);
        let (a, b) = (up.GetGPUVirtualAddress(), default.GetGPUVirtualAddress());
        assert_eq!((a != 0, b != 0, (default.vtable().GetGPUVirtualAddress)(default.as_raw())), (dev.card().facts().buffer_device_address, dev.card().facts().buffer_device_address, b));
        assert!(a == 0 || a != b);
        // A default heap's buffer is the card's alone: no mapping, as Direct3D refuses it.
        assert_eq!(default.Map(0, None, Some(&mut q)).unwrap_err().code(), E_INVALIDARG);

        // Through the device's table, as the graphics crate makes its buffers.
        let v = dev.cast::<ID3D12Device10>().unwrap();
        let mut made = std::ptr::null_mut();
        let props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() };
        let desc = buffer_of(4096, D3D12_RESOURCE_FLAG_NONE);
        assert_eq!((v.vtable().base__.base__.base__.base__.base__.base__.base__.base__.base__.base__.CreateCommittedResource)(dev.as_raw(), &props, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_GENERIC_READ, std::ptr::null(), &ID3D12Resource::IID, &mut made), S_OK);
        let through = ID3D12Resource::from_raw(made);
        assert_eq!(through.GetDesc().Width, 4096);
        through.Map(0, None, Some(&mut q)).unwrap();
        *(q as *mut u32) = 7;
        assert_eq!((v.vtable().base__.base__.base__.base__.base__.base__.base__.base__.base__.base__.CreateCommittedResource)(dev.as_raw(), &props, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_GENERIC_READ, std::ptr::null(), &ID3D12Heap::IID, &mut made), E_NOINTERFACE);

        // Buffers placed in a heap: each at its offset of the heap's one mapping.
        let mut heap: Option<ID3D12Heap> = None;
        let heap_desc = D3D12_HEAP_DESC { SizeInBytes: 4 * LINE as u64, Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() }, Alignment: 0x1_0000, Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS };
        dev.CreateHeap(&heap_desc, &mut heap).unwrap();
        let heap = heap.unwrap();
        assert_eq!(heap.GetDesc(), heap_desc);
        let placed = |offset: u64, width: u64| {
            let mut r: Option<ID3D12Resource> = None;
            dev.CreatePlacedResource(&heap, offset, &buffer_of(width, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_GENERIC_READ, None, &mut r).map(|()| r.unwrap())
        };
        let (first, third) = (placed(0, LINE as u64).unwrap(), placed(2 * LINE as u64, 2 * LINE as u64).unwrap());
        let (mut at0, mut at2) = (std::ptr::null_mut(), std::ptr::null_mut());
        third.Map(0, None, Some(&mut at2)).unwrap();
        first.Map(0, None, Some(&mut at0)).unwrap();
        assert_eq!(at2 as usize, at0 as usize + 2 * LINE);
        // Where this crate chooses the address (a card that places mappings), it is on Windows' 64 KiB line.
        assert!(dev.card().placed_alignment().is_none() || at0 as usize % LINE == 0, "a heap's mapping sits on the 64 KiB line: {at0:p}");
        written(at2 as *mut u8, 2 * LINE);
        assert!(the_card_reads(&dev, &third, 2 * LINE));
        third.GetHeapProperties(Some(&mut props.clone()), Some(&mut flags)).unwrap();
        assert_eq!(flags, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS, "a placed buffer answers with its heap's flags");
        // What does not fit is refused: past the heap's end, off the 64 KiB line, no buffer's description.
        assert_eq!(placed(3 * LINE as u64, 2 * LINE as u64).unwrap_err().code(), E_INVALIDARG);
        assert_eq!(placed(0x1000, 0x1000).unwrap_err().code(), E_INVALIDARG);
        let mut r: Option<ID3D12Resource> = None;
        assert_eq!(dev.CreatePlacedResource(&heap, 0, &D3D12_RESOURCE_DESC { Height: 2, ..buffer_of(64, D3D12_RESOURCE_FLAG_NONE) }, D3D12_RESOURCE_STATE_COMMON, None, &mut r).unwrap_err().code(), E_INVALIDARG);
        assert_eq!(dev.CreatePlacedResource(None, 0, &buffer_of(64, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COMMON, None, &mut r).unwrap_err().code(), E_INVALIDARG);
        // The heap's memory lives while a buffer in it does: the mapping stays good.
        drop((heap, first));
        assert!(the_card_reads(&dev, &third, 2 * LINE));
        // A heap that is nothing Direct3D makes.
        let mut none: Option<ID3D12Heap> = None;
        assert_eq!(dev.CreateHeap(&D3D12_HEAP_DESC { SizeInBytes: 0, ..heap_desc }, &mut none).unwrap_err().code(), E_INVALIDARG);
        assert_eq!(dev.CreateHeap(&D3D12_HEAP_DESC { Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_CUSTOM, ..Default::default() }, ..heap_desc }, &mut none).unwrap_err().code(), E_INVALIDARG);
        assert!(none.is_none());
        // A custom heap that is a read-back heap's memory by its page property and pool.
        dev.CreateHeap(&D3D12_HEAP_DESC { Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_CUSTOM, CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_BACK, MemoryPoolPreference: D3D12_MEMORY_POOL_L0, ..Default::default() }, ..heap_desc }, &mut none).unwrap();
        assert!(none.is_some());

        // What an allocation needs: a buffer's bytes on the 64 KiB line, several one after
        // another; a description that is nothing's (a texture with no format) and no
        // description at all read as Direct3D's "cannot say", and nothing is made of them.
        let nothing = D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D, Width: 64, Height: 64, DepthOrArraySize: 1, MipLevels: 1, SampleDesc: Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, ..Default::default() };
        let one = dev.GetResourceAllocationInfo(0, &[buffer_of(100, D3D12_RESOURCE_FLAG_NONE)]);
        assert_eq!((one.SizeInBytes, one.Alignment), (LINE as u64, LINE as u64));
        assert_eq!(dev.GetResourceAllocationInfo(0, &[buffer_of(100, D3D12_RESOURCE_FLAG_NONE), buffer_of(LINE as u64 + 1, D3D12_RESOURCE_FLAG_NONE)]).SizeInBytes, 3 * LINE as u64);
        assert_eq!(dev.GetResourceAllocationInfo(0, &[nothing]).SizeInBytes, u64::MAX);
        assert_eq!(dev.GetResourceAllocationInfo(0, &[]).SizeInBytes, u64::MAX);
        let e = dev.CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &nothing, D3D12_RESOURCE_STATE_COMMON, None, &mut r).unwrap_err();
        assert_eq!((e.code(), e.message(), r.is_none()), (E_INVALIDARG, "DXGI format 0 is not in the table of formats written over Vulkan".to_string(), true));
    }
}

/// A page protected to be told of its first touch: the access reaches the vectored handler
/// (read or write, the address), which opens the page and continues it; the access then runs.
#[test]
fn an_access_to_a_protected_page_reaches_the_vectored_handler_which_continues_it() {
    static SEEN: std::sync::Mutex<Vec<(usize, usize)>> = std::sync::Mutex::new(Vec::new());
    unsafe extern "system" fn opened(p: *mut EXCEPTION_POINTERS) -> i32 {
        unsafe {
            let r = &*(*p).ExceptionRecord;
            if r.ExceptionCode != EXCEPTION_ACCESS_VIOLATION || (*(*p).ContextRecord).Rip == 0 {
                return 0;
            }
            let (write, at) = (r.ExceptionInformation[0], r.ExceptionInformation[1]);
            let page = at & !(PAGE - 1);
            if page != BASE.load(Ordering::Relaxed) && page != BASE.load(Ordering::Relaxed) + PAGE {
                return 0;
            }
            SEEN.lock().unwrap().push((write, at));
            let mut old = PAGE_PROTECTION_FLAGS(0);
            VirtualProtect(page as _, PAGE, PAGE_READWRITE, &mut old).unwrap();
            -1
        }
    }
    static BASE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    unsafe {
        win::fault::install();
        let r = VirtualAlloc(None, LINE, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) as usize;
        BASE.store(r, Ordering::Relaxed);
        *((r + PAGE + 8) as *mut u64) = 0x1234;
        let mut old = PAGE_PROTECTION_FLAGS(0);
        VirtualProtect(r as _, 2 * PAGE, PAGE_NOACCESS, &mut old).unwrap();
        let token = AddVectoredExceptionHandler(1, Some(opened));
        assert!(!token.is_null());
        // A read of the second page, then a write to the first.
        assert_eq!(std::ptr::read_volatile((r + PAGE + 8) as *const u64), 0x1234);
        std::ptr::write_volatile((r + 16) as *mut u64, 7);
        assert_eq!(*(r as *const u64).add(2), 7);
        assert_eq!(*SEEN.lock().unwrap(), [(0, r + PAGE + 8), (1, r + 16)]);
        VirtualFree(r as _, 0, MEM_RELEASE).unwrap();
    }
}

/// Faults on several threads at once each reach the vectored handlers, even while another
/// thread's fault is in a handler that takes its time (the mem crate's pool tiles: a tile comes
/// back while its toucher waits). Runs y-f1 and y-f2 ended at such a moment: the list's
/// try-lock failed for the second faulting thread.
#[test]
fn faults_on_several_threads_at_once_all_reach_the_handler() {
    static BASE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    static HANDLED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    const THREADS: usize = 8;
    unsafe extern "system" fn slow(p: *mut EXCEPTION_POINTERS) -> i32 {
        unsafe {
            let r = &*(*p).ExceptionRecord;
            let (base, at) = (BASE.load(Ordering::Relaxed), r.ExceptionInformation[1]);
            if r.ExceptionCode != EXCEPTION_ACCESS_VIOLATION || at < base || at >= base + THREADS * PAGE {
                return 0;
            }
            // Held a while, as a tile's return holds its toucher: the others fault meanwhile.
            std::thread::sleep(std::time::Duration::from_millis(20));
            let mut old = PAGE_PROTECTION_FLAGS(0);
            VirtualProtect((at & !(PAGE - 1)) as _, PAGE, PAGE_READWRITE, &mut old).unwrap();
            HANDLED.fetch_add(1, Ordering::Relaxed);
            -1
        }
    }
    unsafe {
        win::fault::install();
        let r = VirtualAlloc(None, LINE, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) as usize;
        BASE.store(r, Ordering::Relaxed);
        let mut old = PAGE_PROTECTION_FLAGS(0);
        VirtualProtect(r as _, THREADS * PAGE, PAGE_NOACCESS, &mut old).unwrap();
        AddVectoredExceptionHandler(1, Some(slow));
        let go = std::sync::Arc::new(std::sync::Barrier::new(THREADS));
        let ts: Vec<_> = (0..THREADS)
            .map(|i| {
                let go = go.clone();
                std::thread::spawn(move || {
                    win::fault::enter_thread();
                    go.wait();
                    std::ptr::write_volatile((r + i * PAGE) as *mut u64, i as u64 + 1);
                })
            })
            .collect();
        for t in ts {
            t.join().unwrap();
        }
        assert_eq!(HANDLED.load(Ordering::Relaxed), THREADS);
        assert!((0..THREADS).all(|i| *((r + i * PAGE) as *const u64) == i as u64 + 1));
        VirtualFree(r as _, 0, MEM_RELEASE).unwrap();
    }
}

/// A measurement (cardmem), run alone: `cargo test -p facade --offline card_read_rates --
/// --ignored --nocapture`. How fast the card reads 256 MiB of its own memory, of system memory its
/// driver allocated (an upload heap), and of the process's own memory given to it by file (a
/// dma-buf of a memory file's 4 KiB pages, as the game's memory is given): once whole, and as
/// 16,384 copies of 4 KiB scattered over it (a page each, in a shuffled order). Wall time of one
/// submission of each, the best of three; the figures are printed, nothing is asserted.
#[test]
#[ignore]
fn card_read_rates() {
    unsafe {
        let dev = device();
        let dev3: ID3D12Device3 = dev.cast().unwrap();
        let len = 256usize << 20;
        let own = committed(&dev, D3D12_HEAP_TYPE_DEFAULT, len as u64);
        let driver = committed(&dev, D3D12_HEAP_TYPE_UPLOAD, len as u64);
        let at = VirtualAlloc(None, len, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) as usize;
        written(at as *mut u8, len);
        let heap = dev3.OpenExistingHeapFromAddress::<ID3D12Heap>(at as _).unwrap();
        let mut given: Option<ID3D12Resource> = None;
        dev.CreatePlacedResource(&heap, 0, &buffer_of(len as u64, D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER), D3D12_RESOURCE_STATE_COMMON, None, &mut given).unwrap();
        let given = given.unwrap();
        let dst = committed(&dev, D3D12_HEAP_TYPE_DEFAULT, len as u64);
        let card = dev.card();
        let mut order: Vec<u64> = (0..(len / 0x4000) as u64).map(|i| i * 0x4000).collect();
        // A fixed shuffle (no randomness source needed).
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for i in (1..order.len()).rev() {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            order.swap(i, (x % (i as u64 + 1)) as usize);
        }
        for (name, src) in [("the card's own memory", &own), ("system memory its driver allocated", &driver), ("the process's memory given by file", &given)] {
            let (s, d) = (src.buffer().unwrap().raw(), dst.buffer().unwrap().raw());
            let time = |regions: &[vk::ash::vk::BufferCopy]| {
                (0..3)
                    .map(|_| {
                        let t = std::time::Instant::now();
                        card.run(|list| card.device.cmd_copy_buffer(list, s, d, regions)).unwrap();
                        t.elapsed().as_secs_f64()
                    })
                    .fold(f64::MAX, f64::min)
            };
            let whole = time(&[vk::ash::vk::BufferCopy { src_offset: 0, dst_offset: 0, size: len as u64 }]);
            let pages: Vec<vk::ash::vk::BufferCopy> = order.iter().map(|&o| vk::ash::vk::BufferCopy { src_offset: o, dst_offset: o, size: 0x1000 }).collect();
            let scattered = time(&pages);
            eprintln!("cardmem: {name}: whole {:.0} MB/s ({:.1} ms); 4 KiB pages scattered {:.0} MB/s ({:.1} ms)", len as f64 / 1e6 / whole, whole * 1e3, (pages.len() * 0x1000) as f64 / 1e6 / scattered, scattered * 1e3);
        }
        drop((given, heap));
        VirtualFree(at as _, 0, MEM_RELEASE).unwrap();
    }
}

/// The card's bytes `[off, off+len)` of `from`, copied into a read-back buffer by the card.
unsafe fn card_bytes(dev: &ID3D12Device, from: &ID3D12Resource, off: u64, len: usize) -> Vec<u8> {
    unsafe {
        let back = committed(dev, D3D12_HEAP_TYPE_READBACK, len as u64);
        let (src, dst) = (from.buffer().unwrap().raw(), back.buffer().unwrap().raw());
        let card = dev.card();
        card.run(|list| card.device.cmd_copy_buffer(list, src, dst, &[vk::ash::vk::BufferCopy { src_offset: off, dst_offset: 0, size: len as u64 }])).unwrap();
        let mut p = std::ptr::null_mut();
        back.Map(0, None, Some(&mut p)).unwrap();
        let v = std::slice::from_raw_parts(p as *const u8, len).to_vec();
        back.Unmap(0, None);
        v
    }
}

/// An overlay (`onyx::overlay_next`): a GPU upload heap's card memory mapped over part of
/// private memory already opened for the card, as the memory crate moves the ranges of the
/// game's pool the card writes. The processor then reads and writes the card's memory at those
/// addresses (the very bytes the card reads through the new heap's buffer); the pages under it
/// keep what they held, and the allocation around it is untouched; when the heap goes, the pages
/// are the processor's again. Refused: a range off the line, outside one committed private
/// allocation, or over another overlay.
#[test]
fn a_card_heap_laid_over_private_memory_is_what_the_processor_sees_there_until_it_goes() {
    unsafe {
        let dev = device();
        if dev.card().placed_alignment().is_none() {
            eprintln!("skipped: {} cannot place a mapping", dev.card().name());
            return;
        }
        let dev3: ID3D12Device3 = dev.cast().unwrap();
        let (at, len) = (0x5601_2000_0000usize, 64 * LINE); // an address no other test uses
        assert_eq!(VirtualAlloc(Some(at as _), len, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) as usize, at);
        written(at as *mut u8, len);
        // The whole allocation opened for the card first (the pool's slow form).
        let opened = dev3.OpenExistingHeapFromAddress::<ID3D12Heap>(at as _).unwrap();
        let mut whole: Option<ID3D12Resource> = None;
        dev.CreatePlacedResource(&opened, 0, &buffer_of(len as u64, D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER), D3D12_RESOURCE_STATE_COMMON, None, &mut whole).unwrap();
        let whole = whole.unwrap();
        // Refusals: off the line, past the allocation, outside any allocation.
        assert!(!crate::onyx::overlay_next(at + 0x1000, LINE));
        assert!(!crate::onyx::overlay_next(at + len - LINE, 2 * LINE));
        assert!(!crate::onyx::overlay_next(0x5601_3000_0000, LINE));
        // Over 16 lines from line 8: the bytes there kept, as the memory crate carries them.
        let (o, olen) = (at + 8 * LINE, 16 * LINE);
        let before = std::slice::from_raw_parts(o as *const u8, olen).to_vec();
        assert!(crate::onyx::overlay_next(o, olen));
        let ty = D3D12_HEAP_TYPE_GPU_UPLOAD;
        let mut heap: Option<ID3D12Heap> = None;
        dev.CreateHeap(&D3D12_HEAP_DESC { SizeInBytes: olen as u64, Properties: D3D12_HEAP_PROPERTIES { Type: ty, ..Default::default() }, Alignment: 0, Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS }, &mut heap).unwrap();
        let heap = heap.unwrap();
        let mut card: Option<ID3D12Resource> = None;
        dev.CreatePlacedResource(&heap, 0, &buffer_of(olen as u64, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_COMMON, None, &mut card).unwrap();
        let card = card.unwrap();
        let mut p = std::ptr::null_mut();
        card.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }), Some(&mut p)).unwrap();
        assert_eq!(p as usize, o, "the card's memory is mapped over the range asked");
        assert!(crate::onyx::overlaid(o + LINE, 1) && !crate::onyx::overlaid(at, 8 * LINE));
        assert!(!crate::onyx::overlay_next(o + LINE, LINE), "not over another overlay");
        // A fresh heap is zeroed: the processor sees the card's memory, not the pages under it.
        assert!(std::slice::from_raw_parts(o as *const u8, LINE).iter().all(|&b| b == 0));
        std::ptr::copy_nonoverlapping(before.as_ptr(), o as *mut u8, olen);
        // The processor's writes at the address are what the card reads through the new buffer.
        let mark: Vec<u8> = (0..olen).map(|i| (i * 7 + 3) as u8).collect();
        std::ptr::copy_nonoverlapping(mark.as_ptr(), o as *mut u8, olen);
        assert!(card_bytes(&dev, &card, 0, olen) == mark, "the card reads what the processor wrote over the range");
        // The pages under it keep their bytes, and the rest of the allocation is as it was.
        assert!(card_bytes(&dev, &whole, (o - at) as u64, olen) == before, "the pages under the overlay are untouched");
        assert!(card_bytes(&dev, &whole, 0, 8 * LINE).iter().enumerate().all(|(i, &b)| b == pattern(i)));
        let m = ask(o);
        assert_eq!((m.AllocationBase as usize, m.State), (at, MEM_COMMIT), "the allocation stays whole");
        // Gone: the pages under it are the processor's again.
        // (Card memory goes once the work recorded before it has run: other tests' lists may
        // hold it a moment.)
        drop((card, heap));
        let t = std::time::Instant::now();
        while crate::onyx::overlaid(o, olen) && t.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!crate::onyx::overlaid(o, olen), "the overlay ends with its heap");
        assert!(std::slice::from_raw_parts(o as *const u8, olen) == &before[..], "the file's pages are mapped back");
        drop((whole, opened));
        VirtualFree(at as _, 0, MEM_RELEASE).unwrap();
    }
}

#[test]
fn the_processors_own_memory_is_opened_as_a_heap_or_refused_as_documented() {
    unsafe {
        let dev = device();
        let dev3: ID3D12Device3 = dev.cast().unwrap();
        let unsupported = HRESULT(0x887A_0004u32 as i32);
        // Memory of this process: the card takes it and reads the very pages, or the answer
        // is one of the two documented refusals; a card that imports dma-bufs takes it (`win`
        // lends the memory file behind it).
        let (at, len) = (0x5600_5000_0000usize, 16 * LINE);
        assert_eq!(VirtualAlloc(Some(at as _), len, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) as usize, at);
        written(at as *mut u8, len);
        match dev3.OpenExistingHeapFromAddress::<ID3D12Heap>(at as _) {
            Ok(heap) => {
                let d = heap.GetDesc();
                assert_eq!((d.SizeInBytes, d.Properties.Type, d.Properties.MemoryPoolPreference, d.Flags), (len as u64, D3D12_HEAP_TYPE_CUSTOM, D3D12_MEMORY_POOL_L0, D3D12_HEAP_FLAG_SHARED | D3D12_HEAP_FLAG_SHARED_CROSS_ADAPTER));
                let mut over: Option<ID3D12Resource> = None;
                dev.CreatePlacedResource(&heap, 0, &buffer_of(len as u64, D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_COMMON, None, &mut over).unwrap();
                let over = over.unwrap();
                let mut p = std::ptr::null_mut();
                over.Map(0, None, Some(&mut p)).unwrap();
                assert_eq!(p as usize, at, "the heap's bytes are the memory given");
                assert!(the_card_reads(&dev, &over, len));
                eprintln!("{}: anonymous processor memory opened as a heap and read by the card", dev.card().name());
            }
            Err(e) => {
                assert!(!dev.card().takes_dmabuf() && (e.code() == E_INVALIDARG || e.code() == unsupported), "{e}");
                eprintln!("{}: anonymous processor memory refused as a heap: {e}", dev.card().name());
            }
        }
        // Not the start of an allocation: refused by us.
        assert_eq!(dev3.OpenExistingHeapFromAddress::<ID3D12Heap>((at + LINE) as _).unwrap_err().code(), E_INVALIDARG);
        assert_eq!(dev3.OpenExistingHeapFromAddress::<ID3D12Heap>(0x5600_5800_0000usize as _).unwrap_err().code(), E_INVALIDARG);
        VirtualFree(at as _, 0, MEM_RELEASE).unwrap();

        // A section: its pages are a memory file's, given as a dma-buf where the card imports
        // those; else taken by address or refused, as the driver says.
        let section = CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, len as u32, None).unwrap();
        match dev3.OpenExistingHeapFromFileMapping::<ID3D12Heap>(section) {
            Ok(heap) => {
                let mut over: Option<ID3D12Resource> = None;
                dev.CreatePlacedResource(&heap, 0, &buffer_of(len as u64, D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER), D3D12_RESOURCE_STATE_COMMON, None, &mut over).unwrap();
                let over = over.unwrap();
                // The heap's bytes are the section's: written through a view of ours, read by the card.
                let view = MapViewOfFile(section, FILE_MAP_ALL_ACCESS, 0, 0, 0).Value;
                written(view as *mut u8, len);
                assert!(the_card_reads(&dev, &over, len));
                UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: view }).unwrap();
                eprintln!("{}: a section opened as a heap and read by the card", dev.card().name());
            }
            Err(e) => {
                assert!(!dev.card().takes_dmabuf() && (e.code() == E_INVALIDARG || e.code() == unsupported), "{e}");
                eprintln!("{}: a section refused as a heap: {e}", dev.card().name());
            }
        }
        CloseHandle(section).unwrap();
        // No section behind the handle: the handle's own error.
        assert_eq!(dev3.OpenExistingHeapFromFileMapping::<ID3D12Heap>(INVALID_HANDLE_VALUE).unwrap_err().code(), E_HANDLE);
    }
}

/// Every free range of at least `min` bytes reserved, but `[keep, keep + len)`: the memory
/// crate's fence around a card heap's placement (its `card::fence`), with the same calls.
unsafe fn fence(min: usize, keep: usize, len: usize) -> Vec<usize> {
    let mut si = SYSTEM_INFO::default();
    unsafe { GetSystemInfo(&mut si) };
    let (mut va, top) = (si.lpMinimumApplicationAddress as usize, si.lpMaximumApplicationAddress as usize);
    let mut held = Vec::new();
    while va < top {
        let m = unsafe { ask(va) };
        let (b, e) = (m.BaseAddress as usize, m.BaseAddress as usize + m.RegionSize);
        if m.State == MEM_FREE {
            for (lo, hi) in [(b, e.min(keep)), (b.max(keep + len), e)] {
                let (lo, hi) = (lo.next_multiple_of(LINE), hi & !(LINE - 1));
                if hi > lo && hi - lo >= min {
                    if unsafe { VirtualAlloc2(None, Some(lo as _), hi - lo, MEM_RESERVE, PAGE_NOACCESS.0, None) } as usize == lo {
                        held.push(lo);
                    } else {
                        // Said, not hidden: a range `win` reads as free that Linux will not give.
                        eprintln!("fenced: {} MiB read as free at {lo:#x} could not be reserved (error {})", (hi - lo) >> 20, unsafe { GetLastError() }.0);
                    }
                }
            }
        }
        va = e;
    }
    held
}

/// The memory model's premise through the Direct3D names, as the memory crate does it: a hole
/// of a heap's size is left in a fenced address space, a GPU upload heap is made with a buffer
/// over it and mapped, and the mapping is in the hole; the processor writes there and the card
/// reads those bytes. A fence takes every large free range of the process, which no other
/// test could run beside: this test runs its work in a process of its own (this same test
/// binary, started again for this one test with FACADE_FENCED set).
#[test]
fn a_gpu_upload_heaps_buffer_is_mapped_in_the_hole_a_fence_leaves_and_the_card_reads_it() {
    if std::env::var_os("FACADE_FENCED").is_none() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::a_gpu_upload_heaps_buffer_is_mapped_in_the_hole_a_fence_leaves_and_the_card_reads_it", "--nocapture", "--test-threads=1"])
            .env("FACADE_FENCED", "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        eprint!("{}", said.lines().filter(|l| l.starts_with("fenced:")).map(|l| format!("{l}
")).collect::<String>());
        assert!(out.status.success() && said.contains("fenced: done"), "the fenced process failed:
{}
{said}", String::from_utf8_lossy(&out.stdout));
        return;
    }
    unsafe {
        let dev = device();
        let o16 = {
            let mut o = D3D12_FEATURE_DATA_D3D12_OPTIONS16::default();
            dev.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS16, &mut o as *mut _ as _, size_of_val(&o) as u32).unwrap();
            o
        };
        // As the memory crate chooses: a GPU upload heap where the card has them, else an upload heap.
        let ty = if o16.GPUUploadHeapSupported.as_bool() { D3D12_HEAP_TYPE_GPU_UPLOAD } else { D3D12_HEAP_TYPE_UPLOAD };
        let len = 64usize << 20;
        // The hole: an address in the window the game's pools live in, on the 2 MiB line,
        // reserved to learn it and released to leave it free.
        let mut req = MEM_ADDRESS_REQUIREMENTS { LowestStartingAddress: (1usize << 32) as _, HighestEndingAddress: ((1usize << 37) - 1) as _, Alignment: 2 << 20 };
        let hole = VirtualAlloc2(None, None, len, MEM_RESERVE, PAGE_NOACCESS.0, Some(&mut [placement(&mut req)])) as usize;
        assert!(hole >= 1 << 32 && hole + len <= 1 << 37 && hole % (2 << 20) == 0, "{hole:#x}");
        VirtualFree(hole as _, 0, MEM_RELEASE).unwrap();
        let fenced = fence(len, hole, len);
        assert!(!fenced.is_empty());
        let mut heap: Option<ID3D12Heap> = None;
        dev.CreateHeap(&D3D12_HEAP_DESC { SizeInBytes: len as u64, Properties: D3D12_HEAP_PROPERTIES { Type: ty, ..Default::default() }, Alignment: 0, Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS }, &mut heap).unwrap();
        let heap = heap.unwrap();
        let mut over: Option<ID3D12Resource> = None;
        dev.CreatePlacedResource(&heap, 0, &buffer_of(len as u64, if ty == D3D12_HEAP_TYPE_GPU_UPLOAD { D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS } else { D3D12_RESOURCE_FLAG_NONE }), D3D12_RESOURCE_STATE_COMMON, None, &mut over).unwrap();
        let over = over.unwrap();
        let mut p = std::ptr::null_mut();
        over.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }), Some(&mut p)).unwrap();
        let n = fenced.len();
        for f in fenced {
            VirtualFree(f as _, 0, MEM_RELEASE).unwrap();
        }
        let at = p as usize;
        if dev.card().placed_alignment().is_some() {
            assert_eq!(at, hole, "the heap is mapped in the hole the fence left");
            // The range reads as Windows shows a driver's mapping: mapped and committed.
            let m = ask(at);
            assert_eq!((m.AllocationBase as usize, m.RegionSize, m.State, m.Type), (hole, len, MEM_COMMIT, MEM_MAPPED));
        } else {
            // No placed mapping: the driver chose, among what the fence left it, as Windows' drivers do.
            eprintln!("fenced: {} cannot be told where to map: its driver chose {at:#x} (the hole is at {hole:#x})", dev.card().name());
        }
        // Given zeroed; the processor writes at the address and the card reads those bytes.
        let bytes = std::slice::from_raw_parts(at as *const u8, len);
        assert!(bytes[..LINE].iter().chain(&bytes[len - LINE..]).all(|&b| b == 0), "a heap is given zeroed");
        written(at as *mut u8, len);
        assert!(the_card_reads(&dev, &over, len), "the card read the bytes written at {at:#x}");
        let gpu = over.GetGPUVirtualAddress();
        assert_eq!(gpu != 0, dev.card().facts().buffer_device_address);
        eprintln!("fenced: {}: a {} heap of {} MiB mapped at {at:#x} (the hole at {hole:#x}, {n} ranges fenced), its card address {gpu:#x}", dev.card().name(), if ty == D3D12_HEAP_TYPE_GPU_UPLOAD { "GPU upload" } else { "upload" }, len >> 20);
        // Destroyed, the heap gives its range back at once: it is free and can be taken again.
        drop((over, heap));
        if dev.card().placed_alignment().is_some() {
            assert_eq!(ask(hole).State, MEM_FREE);
            assert_eq!(VirtualAlloc2(None, Some(hole as _), len, MEM_RESERVE, PAGE_NOACCESS.0, None) as usize, hole);
            VirtualFree(hole as _, 0, MEM_RELEASE).unwrap();
        }
        eprintln!("fenced: done");
    }
}

#[test]
fn direct3d_objects_keep_their_records_and_say_what_is_not_yet_written() {
    unsafe {
        // A device's interfaces are a device's, not a child's.
        let dev = device();
        assert!(!dev.card().name().is_empty());
        let dev3: ID3D12Device3 = dev.cast().unwrap();
        assert!(dev3.cast::<ID3D12Device>().unwrap() == dev && dev.cast::<ID3D12Device1>().is_ok() && dev.cast::<ID3D12Object>().is_ok());
        assert_eq!(dev.cast::<ID3D12DeviceChild>().unwrap_err().code(), E_NOINTERFACE);
        assert_eq!(dev.cast::<IDXGIAdapter>().unwrap_err().code(), E_NOINTERFACE);

        // What needs the card and is not yet written: E_NOTIMPL with its name, nothing given
        // back; where Direct3D's signature has no result, a value that claims nothing.
        let desc = D3D12_HEAP_DESC { SizeInBytes: 64 << 20, Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_GPU_UPLOAD, ..Default::default() }, Alignment: 0x1_0000, Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS };
        let buffer = D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: 64 << 20, Height: 1, DepthOrArraySize: 1, MipLevels: 1, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ..Default::default() };
        let mut no_res: Option<ID3D12Resource> = None;
        let e = dev.CreateQueryHeap::<ID3D12QueryHeap>(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE(2), Count: 8, NodeMask: 0 }, &mut None).unwrap_err();
        assert_eq!((e.code(), e.to_string()), (E_NOTIMPL, "ID3D12Device::CreateQueryHeap of pipeline statistics is not yet written over Vulkan (0x80004001)".to_string()));
        // A derived interface has its bases' methods (the device's, on an ID3D12Device3).
        assert_eq!((dev3.GetAdapterLuid(), dev3.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)), (dev.GetAdapterLuid(), 64));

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
        // A record has no memory on the card: nothing can be placed in it.
        assert_eq!(dev.CreatePlacedResource(&heap, 0, &buffer, D3D12_RESOURCE_STATE_COMMON, None, &mut no_res).unwrap_err().code(), E_INVALIDARG);
        assert!(no_res.is_none());
        assert_eq!(dev.cast::<ID3D12Device1>().unwrap().SetResidencyPriority(1, &Some(pageable.clone()), &D3D12_RESIDENCY_PRIORITY_LOW).unwrap_err().code(), E_NOTIMPL);

        // A resource: its description, and its heap's properties and flags.
        let res = ID3D12Resource::made(&dev, buffer, desc.Properties, desc.Flags);
        assert_eq!((res.GetDesc(), res.GetGPUVirtualAddress()), (buffer, 0));
        let (mut props, mut flags) = (D3D12_HEAP_PROPERTIES::default(), D3D12_HEAP_FLAGS::default());
        res.GetHeapProperties(Some(&mut props), Some(&mut flags)).unwrap();
        assert_eq!((props.Type, flags), (D3D12_HEAP_TYPE_GPU_UPLOAD, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS));
        res.GetHeapProperties(None, None).unwrap();
        // A record with no buffer on the card behind it has nothing to map, and says so.
        let mut mapped = std::ptr::null_mut();
        let e = res.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }), Some(&mut mapped)).unwrap_err();
        assert_eq!((e.code(), e.message()), (E_NOTIMPL, "ID3D12Resource::Map of a resource that is not a buffer on the card is not yet written over Vulkan".to_string()));
        assert!(mapped.is_null());
        res.Unmap(0, None);
        let table_desc = D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, NumDescriptors: 16, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0 };
        let table: ID3D12DescriptorHeap = dev.CreateDescriptorHeap(&table_desc).unwrap();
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
fn root_signatures_are_written_and_a_pipeline_and_the_shader_compiler_say_why_they_are_not() {
    use crate::Win32::Graphics::Direct3D::Dxc::*;
    use crate::Win32::Graphics::Direct3D::ID3DBlob;
    use crate::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM;
    unsafe {
        let dev = device();
        // Descriptions are data: built as the callers build them, with Direct3D's values.
        let range = D3D12_DESCRIPTOR_RANGE1 { RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_CBV, NumDescriptors: 1, Flags: D3D12_DESCRIPTOR_RANGE_FLAG_DATA_VOLATILE | D3D12_DESCRIPTOR_RANGE_FLAG_DESCRIPTORS_VOLATILE, OffsetInDescriptorsFromTableStart: D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND, ..Default::default() };
        assert_eq!((range.RangeType.0, range.Flags.0, range.OffsetInDescriptorsFromTableStart), (2, 3, u32::MAX));
        let param = D3D12_ROOT_PARAMETER1 { ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE, Anonymous: D3D12_ROOT_PARAMETER1_0 { DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 { NumDescriptorRanges: 1, pDescriptorRanges: &range } }, ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL };
        let desc = D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
            Version: D3D_ROOT_SIGNATURE_VERSION_1_1,
            Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 { Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 { NumParameters: 1, pParameters: &param, NumStaticSamplers: 0, pStaticSamplers: std::ptr::null(), Flags: D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT | D3D12_ROOT_SIGNATURE_FLAG_SAMPLER_HEAP_DIRECTLY_INDEXED } },
        };
        assert_eq!((desc.Version.0, desc.Anonymous.Desc_1_1.Flags.0), (2, 2049));
        // The serializer writes it (tests::state reads its bytes); no error blob for a good one.
        let (mut blob, mut errors): (Option<ID3DBlob>, Option<ID3DBlob>) = (None, None);
        D3D12SerializeVersionedRootSignature(&desc, &mut blob, Some(&mut errors)).unwrap();
        assert!(blob.is_some() && errors.is_none());
        let bytes = std::slice::from_raw_parts(blob.as_ref().unwrap().GetBufferPointer() as *const u8, blob.as_ref().unwrap().GetBufferSize());
        assert!(dev.CreateRootSignature::<ID3D12RootSignature>(0, bytes).is_ok());
        // No bytes are no root signature; a pipeline with none is refused, saying so.
        let e = dev.CreateRootSignature::<ID3D12RootSignature>(0, &[]).unwrap_err();
        assert_eq!(e.code(), E_INVALIDARG);
        let mut p = D3D12_GRAPHICS_PIPELINE_STATE_DESC { SampleMask: u32::MAX, RasterizerState: D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, DepthClipEnable: true.into(), ..Default::default() }, PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE, NumRenderTargets: 1, ..Default::default() };
        p.RTVFormats[0] = DXGI_FORMAT_R8G8B8A8_UNORM;
        p.BlendState.RenderTarget[0].RenderTargetWriteMask = 0xf;
        assert!(p.pRootSignature.is_none() && p.VS.pShaderBytecode.is_null(), "an empty description names no root signature and no program");
        let e = dev.CreateGraphicsPipelineState::<ID3D12PipelineState>(&p).unwrap_err();
        assert_eq!((e.code(), e.message()), (E_INVALIDARG, "ID3D12Device::CreateGraphicsPipelineState: a graphics pipeline with no root signature".to_string()));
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
        let dev = device();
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
        let dev = device();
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
fn queues_and_lists_keep_what_they_were_made_with_and_what_is_not_yet_written_says_so() {
    unsafe {
        let dev = device();
        // A queue keeps its description; a list its type, by method and through the table.
        let desc = D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_COMPUTE, Priority: 100, Flags: D3D12_COMMAND_QUEUE_FLAG_NONE, NodeMask: 1 };
        let queue: ID3D12CommandQueue = dev.CreateCommandQueue(&desc).unwrap();
        assert_eq!(queue.GetDesc(), desc);
        assert!(queue.cast::<ID3D12Pageable>().is_ok() && queue.cast::<ID3D12CommandList>().is_err());
        let allocator: ID3D12CommandAllocator = dev.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_COPY).unwrap();
        let list: ID3D12GraphicsCommandList = dev.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_COPY, &allocator, None).unwrap();
        let list7: ID3D12GraphicsCommandList7 = list.cast().unwrap();
        assert_eq!((list.GetType(), (list7.vtable().base__.base__.base__.base__.base__.base__.base__.base__.GetType)(list.as_raw())), (D3D12_COMMAND_LIST_TYPE_COPY, D3D12_COMMAND_LIST_TYPE_COPY));
        assert!(list.cast::<ID3D12GraphicsCommandList10>().is_ok() && list.cast::<ID3D12DeviceChild>().is_ok() && list.cast::<ID3D12Pageable>().is_err(), "a list is a device child, not pageable");
        // What is no queue, allocator or list Direct3D makes; and a bundle, which is not yet written.
        assert_eq!(dev.CreateCommandQueue::<ID3D12CommandQueue>(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE(1), ..desc }).unwrap_err().code(), E_INVALIDARG);
        assert_eq!(dev.CreateCommandQueue::<ID3D12CommandQueue>(std::ptr::null()).unwrap_err().code(), E_INVALIDARG);
        let e = dev.CreateCommandAllocator::<ID3D12CommandAllocator>(D3D12_COMMAND_LIST_TYPE(1)).unwrap_err();
        assert_eq!((e.code(), e.message()), (E_NOTIMPL, "ID3D12Device::CreateCommandAllocator of a bundle allocator is not yet written over Vulkan".to_string()));
        assert_eq!(dev.CreateCommandAllocator::<ID3D12CommandAllocator>(D3D12_COMMAND_LIST_TYPE(9)).unwrap_err().code(), E_INVALIDARG);
        assert_eq!(dev.CreateCommandList::<_, _, ID3D12GraphicsCommandList>(0, D3D12_COMMAND_LIST_TYPE_DIRECT, None::<&ID3D12CommandAllocator>, None::<&ID3D12PipelineState>).unwrap_err().code(), E_INVALIDARG, "no allocator");
        assert_eq!(dev.CreateCommandList::<_, _, ID3D12GraphicsCommandList>(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None::<&ID3D12PipelineState>).unwrap_err().code(), E_INVALIDARG, "an allocator for another type of list");
        assert_eq!(queue.Signal(None::<&ID3D12Fence>, 1).unwrap_err().code(), E_INVALIDARG);
        // Draws and dispatches are not yet written: the calls do nothing (and say so once on the
        // error stream), by method and through the tables. Queries' and command signatures'
        // makers are written (tests::state): a signature of no arguments is none Direct3D makes.
        let v = list.vtable();
        (v.DrawInstanced)(list.as_raw(), 3, 1, 0, 0);
        list.Dispatch(1, 1, 1);
        list.SetDescriptorHeaps(&[]);
        let mut frequency = 7u64;
        match queue.GetTimestampFrequency() {
            Ok(f) => assert_eq!(((queue.vtable().GetTimestampFrequency)(queue.as_raw(), &mut frequency), frequency), (S_OK, f)),
            Err(e) => assert_eq!(((queue.vtable().GetTimestampFrequency)(queue.as_raw(), &mut frequency), frequency), (e.code(), 7)),
        }
        let mut signature = std::ptr::null_mut();
        assert_eq!(((dev.vtable().CreateCommandSignature)(dev.as_raw(), &D3D12_COMMAND_SIGNATURE_DESC::default(), std::ptr::null_mut(), &ID3D12CommandSignature::IID, &mut signature), signature), (E_INVALIDARG, std::ptr::null_mut()));
        // A record of a list (only this crate's tests make one) records nothing, and says so.
        let record = ID3D12GraphicsCommandList::made(&dev, D3D12_COMMAND_LIST_TYPE_COPY);
        assert_eq!(record.Close().unwrap_err().message(), "ID3D12GraphicsCommandList::Close of a list that records nothing is not yet written over Vulkan");
        assert_eq!((record.vtable().Close)(record.as_raw()), E_NOTIMPL);
        list.Close().unwrap();
        let res = ID3D12Resource::made(&dev, D3D12_RESOURCE_DESC::default(), D3D12_HEAP_PROPERTIES::default(), D3D12_HEAP_FLAG_NONE);
        assert_eq!((res.vtable().GetGPUVirtualAddress)(res.as_raw()), 0);
        // A reader of a serialized root signature refuses bytes that are none, and gives nothing.
        let mut reader = std::ptr::null_mut();
        let e = D3D12CreateVersionedRootSignatureDeserializer([0u8; 4].as_ptr() as _, 4, &ID3D12VersionedRootSignatureDeserializer::IID, &mut reader).unwrap_err();
        assert_eq!((e.code(), reader), (E_INVALIDARG, std::ptr::null_mut()));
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
fn timers_and_priorities_are_not_written_and_a_thread_without_windows_lists_none() {
    use crate::Win32::System::LibraryLoader::GetModuleHandleW;
    use crate::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn never(_: HWND, _: LPARAM) -> BOOL {
        panic!("this thread has no window to be listed")
    }
    unsafe {
        // This thread has made no window: none is listed, and no handle is one. (A window
        // made, listed and shown on is the swap chain test's, in `graphics`.)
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


/// A buffer's description in the newer form CreatePlacedResource2 takes.
fn buffer1_of(width: u64) -> D3D12_RESOURCE_DESC1 {
    D3D12_RESOURCE_DESC1 { Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: width, Height: 1, DepthOrArraySize: 1, MipLevels: 1, SampleDesc: Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ..Default::default() }
}

#[test]
fn the_newer_maker_places_a_buffer_as_the_older_one_does_by_method_and_by_slot() {
    unsafe {
        let dev = device();
        let dev10: ID3D12Device10 = dev.cast().unwrap();
        let mut heap: Option<ID3D12Heap> = None;
        dev.CreateHeap(&D3D12_HEAP_DESC { SizeInBytes: 4 * LINE as u64, Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() }, Alignment: 0x1_0000, Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS }, &mut heap).unwrap();
        let heap = heap.unwrap();
        // One buffer by the older maker, one by the newer, one through the table: three places of one mapping.
        let mut old: Option<ID3D12Resource> = None;
        dev.CreatePlacedResource(&heap, 0, &buffer_of(LINE as u64, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COMMON, None, &mut old).unwrap();
        let mut new: Option<ID3D12Resource> = None;
        dev10.CreatePlacedResource2(&heap, LINE as u64, &buffer1_of(LINE as u64), D3D12_BARRIER_LAYOUT_COMMON, None, None, &mut new).unwrap();
        let mut raw = std::ptr::null_mut();
        let slot = dev10.vtable().CreatePlacedResource2;
        assert_eq!(slot(dev.as_raw(), heap.as_raw(), 2 * LINE as u64, &buffer1_of(2 * LINE as u64), D3D12_BARRIER_LAYOUT_COMMON, std::ptr::null(), 0, std::ptr::null(), &ID3D12Resource::IID, &mut raw), S_OK);
        let (old, new, through) = (old.unwrap(), new.unwrap(), ID3D12Resource::from_raw(raw));
        let (mut a, mut b, mut c) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
        old.Map(0, None, Some(&mut a)).unwrap();
        new.Map(0, None, Some(&mut b)).unwrap();
        through.Map(0, None, Some(&mut c)).unwrap();
        assert_eq!((b as usize, c as usize), (a as usize + LINE, a as usize + 2 * LINE));
        assert_eq!((new.GetDesc(), through.GetDesc().Width), (buffer_of(LINE as u64, D3D12_RESOURCE_FLAG_NONE), 2 * LINE as u64), "described in the older form, as every resource is");
        // The card reads what the processor wrote through each.
        written(b as *mut u8, LINE);
        written(c as *mut u8, 2 * LINE);
        assert!(the_card_reads(&dev, &new, LINE) && the_card_reads(&dev, &through, 2 * LINE));
        // Only checked (no place for the result): S_FALSE. An interface a resource has not: E_NOINTERFACE.
        assert_eq!(slot(dev.as_raw(), heap.as_raw(), 0, &buffer1_of(64), D3D12_BARRIER_LAYOUT_COMMON, std::ptr::null(), 0, std::ptr::null(), &ID3D12Resource::IID, std::ptr::null_mut()), HRESULT(1));
        assert_eq!(slot(dev.as_raw(), heap.as_raw(), 0, &buffer1_of(64), D3D12_BARRIER_LAYOUT_COMMON, std::ptr::null(), 0, std::ptr::null(), &ID3D12Heap::IID, &mut raw), E_NOINTERFACE);
        // The refusals: the older maker's, and a buffer with a sampler-feedback region.
        let mut r: Option<ID3D12Resource> = None;
        let refused = |r: &mut Option<ID3D12Resource>, heap: Option<&ID3D12Heap>, offset: u64, d: D3D12_RESOURCE_DESC1| dev10.CreatePlacedResource2(heap, offset, &d, D3D12_BARRIER_LAYOUT_COMMON, None, None, r).unwrap_err();
        assert_eq!(refused(&mut r, Some(&heap), 0x1000, buffer1_of(0x1000)).code(), E_INVALIDARG, "off the 64 KiB line");
        assert_eq!(refused(&mut r, Some(&heap), 3 * LINE as u64, buffer1_of(2 * LINE as u64)).code(), E_INVALIDARG, "past the heap's end");
        assert_eq!(refused(&mut r, None, 0, buffer1_of(64)).code(), E_INVALIDARG, "no heap");
        assert_eq!(refused(&mut r, Some(&heap), 0, D3D12_RESOURCE_DESC1 { SamplerFeedbackMipRegion: D3D12_MIP_REGION { Width: 4, Height: 4, Depth: 1 }, ..buffer1_of(64) }).code(), E_INVALIDARG);
        assert_eq!(dev10.CreatePlacedResource2(&heap, 0, std::ptr::null(), D3D12_BARRIER_LAYOUT_COMMON, None, None, &mut r).unwrap_err().code(), E_INVALIDARG);
        // A heap made for buffers only takes no texture, by method and by slot (a texture's
        // own heap is the textures' test's matter); a texture with a sampler-feedback region
        // is not yet written, and says so by name.
        let texture = D3D12_RESOURCE_DESC1 { Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D, Width: 64, Height: 64, Format: Common::DXGI_FORMAT_R8G8B8A8_UNORM, Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN, ..buffer1_of(64) };
        let e = refused(&mut r, Some(&heap), 0, texture);
        assert_eq!((e.code(), e.message(), r.is_none()), (E_INVALIDARG, "CreatePlacedResource2: the heap's flags (0xc0) deny it this resource".to_string(), true));
        raw = std::ptr::null_mut();
        assert_eq!((slot(dev.as_raw(), heap.as_raw(), 0, &texture, D3D12_BARRIER_LAYOUT_COMMON, std::ptr::null(), 0, std::ptr::null(), &ID3D12Resource::IID, &mut raw), raw), (E_INVALIDARG, std::ptr::null_mut()));
        let e = refused(&mut r, Some(&heap), 0, D3D12_RESOURCE_DESC1 { SamplerFeedbackMipRegion: D3D12_MIP_REGION { Width: 4, Height: 4, Depth: 1 }, ..texture });
        assert_eq!((e.code(), e.message()), (E_NOTIMPL, "ID3D12Device10::CreatePlacedResource2 of a texture with a sampler-feedback region is not yet written over Vulkan".to_string()));
    }
}

#[test]
fn reserved_resources_slots_and_ray_tracing_structures_are_not_yet_written_and_say_so() {
    unsafe {
        let dev = device();
        // No reserved resource is made by the table's slot (the methods make them: the
        // reserved resources' own tests), and nothing is given back.
        let mut raw = std::ptr::null_mut();
        let v10 = dev.cast::<ID3D12Device10>().unwrap();
        assert_eq!(((v10.vtable().CreateReservedResource2)(dev.as_raw(), &buffer_of(LINE as u64, D3D12_RESOURCE_FLAG_NONE), D3D12_BARRIER_LAYOUT_UNDEFINED, std::ptr::null(), std::ptr::null_mut(), 0, std::ptr::null(), &ID3D12Resource::IID, &mut raw), raw), (E_NOTIMPL, std::ptr::null_mut()));
        // The card's address bits are not read from Vulkan: E_NOTIMPL by name, the structure as it was.
        let mut va = D3D12_FEATURE_DATA_GPU_VIRTUAL_ADDRESS_SUPPORT { MaxGPUVirtualAddressBitsPerResource: 7, MaxGPUVirtualAddressBitsPerProcess: 9 };
        let e = dev.CheckFeatureSupport(D3D12_FEATURE_GPU_VIRTUAL_ADDRESS_SUPPORT, &mut va as *mut _ as *mut c_void, size_of_val(&va) as u32).unwrap_err();
        assert_eq!((e.code(), e.message(), va.MaxGPUVirtualAddressBitsPerResource, va.MaxGPUVirtualAddressBitsPerProcess), (E_NOTIMPL, "ID3D12Device::CheckFeatureSupport of the card's address bits is not yet written over Vulkan".to_string(), 7, 9));
        // The calls with no result code do nothing and write nothing for a resource that is no
        // reserved one: what the caller put in its structures stays.
        let queue = ID3D12CommandQueue::made(&dev, D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_COPY, ..Default::default() });
        assert_eq!(queue.Signal(None::<&ID3D12Fence>, 1).unwrap_err().code(), E_INVALIDARG, "a record of a queue has no thread to signal from");
        let res = ID3D12Resource::made(&dev, D3D12_RESOURCE_DESC::default(), D3D12_HEAP_PROPERTIES::default(), D3D12_HEAP_FLAG_NONE);
        let (at, size, flag) = (D3D12_TILED_RESOURCE_COORDINATE::default(), D3D12_TILE_REGION_SIZE { NumTiles: 1, ..Default::default() }, D3D12_TILE_RANGE_FLAG_NULL);
        queue.UpdateTileMappings(&res, 1, Some(&at), Some(&size), None::<&ID3D12Heap>, 1, Some(&flag), None, None, D3D12_TILE_MAPPING_FLAG_NONE);
        (queue.vtable().UpdateTileMappings)(queue.as_raw(), res.as_raw(), 1, &at, &size, std::ptr::null_mut(), 1, &flag, std::ptr::null(), std::ptr::null(), D3D12_TILE_MAPPING_FLAG_NONE);
        let (mut tiles, mut packed, mut shape, mut n, mut tiling) = (77u32, D3D12_PACKED_MIP_INFO { NumStandardMips: 3, ..Default::default() }, D3D12_TILE_SHAPE::default(), 1u32, D3D12_SUBRESOURCE_TILING { WidthInTiles: 5, ..Default::default() });
        dev.GetResourceTiling(&res, Some(&mut tiles), Some(&mut packed), Some(&mut shape), Some(&mut n), 0, &mut tiling);
        (dev.vtable().GetResourceTiling)(dev.as_raw(), res.as_raw(), &mut tiles, &mut packed, &mut shape, &mut n, 0, &mut tiling);
        assert_eq!((tiles, packed.NumStandardMips, n, tiling.WidthInTiles), (77, 3, 1, 5));
        let dev5: ID3D12Device5 = dev.cast().unwrap();
        let inputs = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS { Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL, NumDescs: 1, ..Default::default() };
        let mut info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO { ResultDataMaxSizeInBytes: 11, ..Default::default() };
        dev5.GetRaytracingAccelerationStructurePrebuildInfo(&inputs, &mut info);
        (dev5.vtable().GetRaytracingAccelerationStructurePrebuildInfo)(dev.as_raw(), &inputs, &mut info);
        assert_eq!(info, D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO { ResultDataMaxSizeInBytes: 11, ..Default::default() });
        let list: ID3D12GraphicsCommandList4 = ID3D12GraphicsCommandList::made(&dev, D3D12_COMMAND_LIST_TYPE_DIRECT).cast().unwrap();
        let build = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC { Inputs: inputs, ..Default::default() };
        let post = [D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC { DestBuffer: 0, InfoType: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_COMPACTED_SIZE }];
        list.BuildRaytracingAccelerationStructure(&build, Some(&post));
        list.EmitRaytracingAccelerationStructurePostbuildInfo(&post[0], &[0]);
        list.CopyRaytracingAccelerationStructure(0, 0, D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE_COMPACT);
        list.SetComputeRootShaderResourceView(1, 0);
        let v = list.vtable();
        (v.BuildRaytracingAccelerationStructure)(list.as_raw(), &build, 1, post.as_ptr());
        (v.EmitRaytracingAccelerationStructurePostbuildInfo)(list.as_raw(), &post[0], 1, [0u64].as_ptr());
        (v.CopyRaytracingAccelerationStructure)(list.as_raw(), 0, 0, D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE_CLONE);
    }
    // The slots sit where Direct3D has them (a table is called by slot number by code that reads Direct3D's headers).
    use std::mem::offset_of;
    assert_eq!((offset_of!(ID3D12CommandQueue_Vtbl, UpdateTileMappings) / 8, offset_of!(ID3D12Device_Vtbl, GetResourceTiling) / 8, offset_of!(ID3D12Device5_Vtbl, GetRaytracingAccelerationStructurePrebuildInfo) / 8), (8, 42, 63));
    assert_eq!((offset_of!(ID3D12Device10_Vtbl, CreatePlacedResource2) / 8, offset_of!(ID3D12Device10_Vtbl, CreateReservedResource2) / 8), (77, 78));
    assert_eq!((offset_of!(ID3D12GraphicsCommandList4_Vtbl, BuildRaytracingAccelerationStructure) / 8, offset_of!(ID3D12GraphicsCommandList4_Vtbl, EmitRaytracingAccelerationStructurePostbuildInfo) / 8, offset_of!(ID3D12GraphicsCommandList4_Vtbl, CopyRaytracingAccelerationStructure) / 8), (72, 73, 74));
    // The data: sizes and offsets as Direct3D lays them out, values as it numbers them.
    assert_eq!((size_of::<D3D12_RAYTRACING_GEOMETRY_DESC>(), offset_of!(D3D12_RAYTRACING_GEOMETRY_DESC, Anonymous), offset_of!(D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC, VertexBuffer), offset_of!(D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC, SourceAccelerationStructureData), offset_of!(D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS, Anonymous)), (56, 8, 32, 32, 16));
    assert_eq!((offset_of!(D3D12_PACKED_MIP_INFO, NumTilesForPackedMips), offset_of!(D3D12_TILE_REGION_SIZE, Height), offset_of!(D3D12_SERIALIZED_RAYTRACING_ACCELERATION_STRUCTURE_HEADER, SerializedSizeInBytesIncludingHeader)), (4, 12, 32));
    assert_eq!((D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE.0, D3D12_FEATURE_GPU_VIRTUAL_ADDRESS_SUPPORT.0, D3D12_TILE_RANGE_FLAG_NULL.0, D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PERFORM_UPDATE.0, D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_CURRENT_SIZE.0, D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BYTE_ALIGNMENT), (0x40_0000, 6, 1, 32, 3, 256));
    assert_eq!((D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_ALLOW_UPDATE | D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE).0, 5);
    assert_eq!((Common::DXGI_FORMAT_R16_UINT.0, Common::DXGI_FORMAT_R32G32_FLOAT.0, Common::DXGI_FORMAT_R32G32_TYPELESS.0, Common::DXGI_FORMAT_R32G32B32_TYPELESS.0, Common::DXGI_FORMAT_BC1_UNORM.0, Common::DXGI_FORMAT_R8G8_SNORM.0), (57, 16, 15, 5, 71, 51));
    assert_eq!(unsafe { PCSTR(c"rt main".as_ptr() as *const u8).display() }.to_string(), "rt main");
}

#[test]
fn the_standard_librarys_windows_extensions_are_answered_over_this_system() {
    use crate::os_windows::ffi::{OsStrExt, OsStringExt};
    use crate::os_windows::fs::{FileExt, MetadataExt};
    use crate::os_windows::io::AsRawHandle;
    let dir = std::env::temp_dir().join(format!("facade-os-windows-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("Data")).unwrap();
    let path = dir.join("Data").join("Pack.RPF");
    // A file of bytes that tell their own place, longer than one read's buffer.
    let bytes: Vec<u8> = (0..300_000usize).map(pattern).collect();
    std::fs::write(&path, &bytes).unwrap();
    let file = std::fs::File::open(&path).unwrap();
    // A read at an offset gives the file's bytes there: at the start, across pages, at the end, past it.
    for (offset, len) in [(0usize, 16usize), (4095, 8200), (299_990, 10), (150_000, 150_000)] {
        let mut buf = vec![0u8; len];
        let mut got = 0;
        while got < len {
            let n = file.seek_read(&mut buf[got..], (offset + got) as u64).unwrap();
            assert!(n > 0, "the file ends at {} of {len} bytes from {offset}", got);
            got += n;
        }
        assert_eq!(buf, bytes[offset..offset + len], "{len} bytes at {offset}");
    }
    let mut buf = [0u8; 32];
    assert_eq!(file.seek_read(&mut buf, 299_990).unwrap(), 10, "a read over the end is short");
    assert_eq!(file.seek_read(&mut buf, 300_000).unwrap(), 0, "a read at the end reads nothing");
    // Windows' record of the file: the figures `win`'s GetFileInformationByHandle gives.
    let m = file.metadata().unwrap();
    assert_eq!((m.file_size(), m.file_attributes()), (300_000, 0x20), "an archive file, not read-only, not a directory");
    assert_eq!(std::fs::metadata(dir.join("Data")).unwrap().file_attributes() & 0x10, 0x10, "a directory");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let seconds = |filetime: u64| filetime / 10_000_000 - 11_644_473_600;
    for t in [m.creation_time(), m.last_access_time(), m.last_write_time()] {
        assert!(seconds(t) <= now + 2 && seconds(t) + 600 > now, "a FILETIME of the last minutes: {t:#x}");
    }
    // A handle of `win`'s onto the same open file: its reads are the file's, at an overlapped record's offset.
    let handle = file.as_raw_handle();
    assert!(!handle.is_null());
    unsafe {
        let mut info = [0u32; 13];
        assert_eq!(win::written().iter().filter(|(name, _)| *name == "GetFileInformationByHandle").count(), 1, "the game's imports bind to the same function");
        #[repr(C)]
        struct Overlapped {
            status: usize,
            moved: usize,
            offset: u64,
            event: isize,
        }
        extern "win64" {
            fn GetFileInformationByHandle(h: isize, out: *mut [u32; 13]) -> i32;
            fn ReadFile(h: isize, buf: *mut u8, n: u32, read: *mut u32, ov: *mut Overlapped) -> i32;
            fn CloseHandle(h: isize) -> i32;
        }
        assert_eq!(GetFileInformationByHandle(handle as isize, &mut info), 1);
        assert_eq!((info[0], info[9], (info[6] as u64) << 32 | info[5] as u64), (m.file_attributes(), 300_000, m.last_write_time()));
        let mut ov = Overlapped { status: 1, moved: 0, offset: 123_456, event: 0 };
        let mut n = 0u32;
        assert_eq!((ReadFile(handle as isize, buf.as_mut_ptr(), 32, &mut n, &mut ov), n, ov.moved), (1, 32, 32));
        assert_eq!(buf[..], bytes[123_456..123_488]);
        // The handle is the caller's to close, and the file stays open without it.
        assert_eq!(CloseHandle(handle as isize), 1);
        assert_eq!((file.seek_read(&mut buf, 5).unwrap(), buf[0]), (32, bytes[5]));
    }
    // UTF-16 names both ways; a unit that pairs with nothing reads as the replacement character.
    let wide: Vec<u16> = "G:\\Données\\pack.rpf".encode_utf16().collect();
    assert_eq!(std::ffi::OsString::from_wide(&wide), std::ffi::OsString::from("G:\\Données\\pack.rpf"));
    assert_eq!(std::ffi::OsString::from_wide(&[0x61, 0xd800, 0x62]).to_string_lossy(), "a\u{fffd}b");
    assert_eq!(std::ffi::OsStr::new("é.bin").encode_wide().collect::<Vec<u16>>(), [0xe9, 0x2e, 0x62, 0x69, 0x6e]);
    // A path joined the Windows way onto a folder of this system is found, whatever its letters' case.
    let asked = dir.join("data\\pack.rpf");
    assert!(!asked.exists(), "this system does not find it as spelled");
    assert_eq!(crate::os_windows::locate(&asked), path);
    assert_eq!(crate::os_windows::locate(&dir.join("data\\none.rpf")), dir.join("Data").join("none.rpf"), "what is not there keeps the name asked");
    // A failure's code is Windows' for that failure, not this system's number for it.
    let missing = std::fs::File::open(dir.join("none")).unwrap_err();
    assert_eq!(crate::os_windows::io::win32_error(&missing), Some(2));
    assert_eq!(crate::os_windows::io::win32_error(&std::io::Error::from_raw_os_error(13)), Some(5), "errno 13 (permission denied) is Windows' 5 (access denied), not its 13");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn onyx_present_names_the_mode_every_chain_shows_in_or_leaves_it_to_the_sync_interval() {
    use crate::swap::{chosen_mode, pacing_of};
    use vk::ash::vk::PresentModeKHR as M;
    // Unset: each present's interval decides (0 without waiting for the refresh, else by it).
    assert_eq!(chosen_mode(None), Ok(None));
    assert_eq!((pacing_of(None, 1), pacing_of(None, 2), pacing_of(None, 0)), (vk::Pacing::Interval { wait: true }, vk::Pacing::Interval { wait: true }, vk::Pacing::Interval { wait: false }));
    // Set: that mode, whatever the interval.
    assert_eq!(chosen_mode(Some("immediate")), Ok(Some(M::IMMEDIATE)));
    assert_eq!(chosen_mode(Some("mailbox")), Ok(Some(M::MAILBOX)));
    assert_eq!((pacing_of(Some(M::IMMEDIATE), 1), pacing_of(Some(M::FIFO), 0)), (vk::Pacing::Chosen(M::IMMEDIATE), vk::Pacing::Chosen(M::FIFO)));
    // A value that is no mode's name is refused, saying where it came from and what the names are.
    assert_eq!(chosen_mode(Some("off")), Err("ONYX_PRESENT: vk: no present mode is named \"off\" (the names are immediate, mailbox, fifo, fifo-relaxed)".to_string()));
    assert!(chosen_mode(Some("")).is_err());
}

#[test]
fn a_card_fault_address_is_named_by_the_live_buffer_over_it_or_the_buffers_given_back() {
    use crate::card::{holder_in, Placed};
    use std::collections::{BTreeMap, VecDeque};
    let placed = |end: u64| -> Placed { (end, vk::ash::vk::Buffer::null(), std::sync::Weak::new(), 0) };
    let mut live = BTreeMap::new();
    live.insert(0x1000u64, vec![placed(0x2000)]);
    live.insert(0x8000u64, vec![placed(0x9000)]);
    let mut gone = VecDeque::new();
    let now = std::time::Instant::now();
    gone.push_back((0x4000u64, 0x6000u64, now));
    assert_eq!(holder_in(0x1800, &live, &gone), "0x1800 is in the live buffer(s) 0x1000..0x2000 (4096 bytes, the address at +0x800)");
    let s = holder_in(0x5000, &live, &gone);
    assert!(s.starts_with("0x5000 is in no live buffer (nearest below: 0x1000..0x2000, the address 0x3000 bytes past its end; nearest above: from 0x8000, 0x3000 bytes above); of the last 1 buffers given back, these held it: 0x4000..0x6000 given back "), "{s}");
    assert_eq!(holder_in(0x7000, &live, &gone), "0x7000 is in no live buffer (nearest below: 0x1000..0x2000, the address 0x5000 bytes past its end; nearest above: from 0x8000, 0x1000 bytes above); of the last 1 buffers given back, none held it");
    assert_eq!(holder_in(0x10, &BTreeMap::new(), &VecDeque::new()), "0x10 is in no live buffer (nearest below: none; nearest above: none); of the last 0 buffers given back, none held it");
}

/// A measure, not a check (ignored; run alone with `--ignored --nocapture`): what a view made
/// into a processor-only heap, and a one-slot copy of it into a shader-visible heap, cost on the
/// processor, on one thread and on five at once (the game's render workers make and copy views
/// all at once).
#[test]
#[ignore]
fn what_a_view_and_a_copy_into_a_shader_visible_heap_cost() {
    unsafe {
        let dev = device();
        let buffer = committed(&dev, D3D12_HEAP_TYPE_DEFAULT, 1 << 20);
        let heap = |n: u32, flags| dev.CreateDescriptorHeap::<ID3D12DescriptorHeap>(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: n, Flags: flags, NodeMask: 0 }).unwrap();
        let cpu = heap(1 << 16, D3D12_DESCRIPTOR_HEAP_FLAG_NONE);
        let visible = heap(1 << 20, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE);
        let step = dev.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
        let (c0, v0) = (cpu.GetCPUDescriptorHandleForHeapStart().ptr, visible.GetCPUDescriptorHandleForHeapStart().ptr);
        let raw = |first: u64| D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: Common::DXGI_FORMAT_R32_TYPELESS,
            ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D12_BUFFER_SRV { FirstElement: first, NumElements: 64, StructureByteStride: 0, Flags: D3D12_BUFFER_SRV_FLAG_RAW } },
        };
        const N: usize = 20_000;
        let t = std::time::Instant::now();
        for i in 0..N {
            dev.CreateShaderResourceView(Some(&buffer), Some(&raw((i % 4096) as u64 * 64)), D3D12_CPU_DESCRIPTOR_HANDLE { ptr: c0 + (i % 4096) * step });
        }
        let make = t.elapsed().as_nanos() as f64 / N as f64;
        let t = std::time::Instant::now();
        for i in 0..N {
            dev.CopyDescriptorsSimple(1, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: v0 + i * step }, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: c0 + (i % 4096) * step }, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
        }
        let copy = t.elapsed().as_nanos() as f64 / N as f64;
        let t = std::time::Instant::now();
        for i in 0..N {
            dev.CopyDescriptorsSimple(1, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: v0 + i * step }, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: c0 + (i % 4096) * step }, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
        }
        let again = t.elapsed().as_nanos() as f64 / N as f64;
        eprintln!("the same copies again (each source's bytes kept, each slot shown before): {again:.0} ns");
        // Five threads, each its own range of both heaps.
        let t = std::time::Instant::now();
        std::thread::scope(|s| {
            for k in 0..5usize {
                let (dev, buffer) = (dev.clone(), buffer.clone());
                s.spawn(move || {
                    for i in 0..N {
                        let c = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: c0 + (k * 8192 + i % 8192) * step };
                        dev.CreateShaderResourceView(Some(&buffer), Some(&raw((i % 4096) as u64 * 64)), c);
                        dev.CopyDescriptorsSimple(1, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: v0 + (k * 200_000 + i) * step }, c, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
                    }
                });
            }
        });
        let both5 = t.elapsed().as_nanos() as f64 / N as f64;
        eprintln!("one thread: a view made {make:.0} ns, a copy into the shader-visible heap {copy:.0} ns; five threads at once: a view made and copied {both5:.0} ns of wall time per pair on each");
        // Its parts.
        let crate::object::Kind::DescriptorHeap { slots, .. } = &visible.0.kind else { panic!() };
        let set = slots.set().unwrap();
        let number = buffer.number();
        let t = std::time::Instant::now();
        for _ in 0..N {
            std::hint::black_box(crate::descriptors::resource(number));
        }
        let lookup = t.elapsed().as_nanos() as f64 / N as f64;
        let d = crate::views::Descriptor::Buffer(vk::ash::vk::DescriptorType::STORAGE_BUFFER, buffer.buffer().unwrap().raw(), 0, 256);
        let t = std::time::Instant::now();
        for i in 0..N {
            set.write_made((i % 4096) as u32, d, crate::views::WRITTEN_MADE);
        }
        let apply = t.elapsed().as_nanos() as f64 / N as f64;
        let t = std::time::Instant::now();
        for _ in 0..N {
            std::hint::black_box(crate::views::descriptor(&crate::descriptors::read(D3D12_CPU_DESCRIPTOR_HANDLE { ptr: c0 }).unwrap()).unwrap());
        }
        let made = t.elapsed().as_nanos() as f64 / N as f64;
        eprintln!("parts: a resource looked up by number {lookup:.0} ns, a Vulkan descriptor written into the set {apply:.0} ns, a raw view's descriptor made from its record {made:.0} ns");
    }
}
