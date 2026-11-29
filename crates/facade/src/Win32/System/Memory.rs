//! `windows::Win32::System::Memory`: virtual memory, placeholders and section views, real,
//! over `win::memory` (its table of reservations over `mmap`) and `win::files` (sections).
//! Each function here turns the bindings' typed arguments into `win`'s plain ones and its
//! answer back; a failure leaves Windows' error code as the thread's last error.

use crate::core::{Error, Param, Result, BOOL, PCWSTR};
use crate::Win32::Foundation::HANDLE;
use crate::Win32::Security::SECURITY_ATTRIBUTES;
use std::ffi::c_void;
use win::memory as m;

flags! {
    PAGE_PROTECTION_FLAGS(u32);
    VIRTUAL_ALLOCATION_TYPE(u32);
    PAGE_TYPE(u32);
    FILE_MAP(u32);
}
newtypes! {
    VIRTUAL_FREE_TYPE(u32);
    UNMAP_VIEW_OF_FILE_FLAGS(u32);
    MEM_EXTENDED_PARAMETER_TYPE(i32);
}

values! { PAGE_PROTECTION_FLAGS:
    PAGE_NOACCESS = 0x01,
    PAGE_READONLY = 0x02,
    PAGE_READWRITE = 0x04,
    PAGE_WRITECOPY = 0x08,
    PAGE_EXECUTE = 0x10,
    PAGE_EXECUTE_READ = 0x20,
    PAGE_EXECUTE_READWRITE = 0x40,
    PAGE_EXECUTE_WRITECOPY = 0x80,
    PAGE_GUARD = 0x100,
    PAGE_NOCACHE = 0x200,
    PAGE_WRITECOMBINE = 0x400,
    SEC_RESERVE = 0x400_0000,
    SEC_COMMIT = 0x800_0000,
}
values! { VIRTUAL_ALLOCATION_TYPE:
    MEM_COMMIT = 0x1000,
    MEM_RESERVE = 0x2000,
    MEM_REPLACE_PLACEHOLDER = 0x4000,
    MEM_FREE = 0x1_0000,
    MEM_RESERVE_PLACEHOLDER = 0x4_0000,
    MEM_RESET = 0x8_0000,
    MEM_LARGE_PAGES = 0x2000_0000,
}
values! { VIRTUAL_FREE_TYPE:
    MEM_DECOMMIT = 0x4000,
    MEM_RELEASE = 0x8000,
}
values! { PAGE_TYPE:
    MEM_PRIVATE = 0x2_0000,
    MEM_MAPPED = 0x4_0000,
    MEM_IMAGE = 0x100_0000,
}
values! { UNMAP_VIEW_OF_FILE_FLAGS:
    MEM_UNMAP_NONE = 0,
    MEM_UNMAP_WITH_TRANSIENT_BOOST = 1,
    MEM_PRESERVE_PLACEHOLDER = 2,
}
values! { FILE_MAP:
    FILE_MAP_COPY = 0x1,
    FILE_MAP_WRITE = 0x2,
    FILE_MAP_READ = 0x4,
    FILE_MAP_EXECUTE = 0x20,
    FILE_MAP_ALL_ACCESS = 0xF_001F,
}
values! { MEM_EXTENDED_PARAMETER_TYPE:
    MemExtendedParameterInvalidType = 0,
    MemExtendedParameterAddressRequirements = 1,
    MemExtendedParameterNumaNode = 2,
}

/// VirtualQuery's answer for one run of pages.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MEMORY_BASIC_INFORMATION {
    pub BaseAddress: *mut c_void,
    pub AllocationBase: *mut c_void,
    pub AllocationProtect: PAGE_PROTECTION_FLAGS,
    pub PartitionId: u16,
    pub RegionSize: usize,
    pub State: VIRTUAL_ALLOCATION_TYPE,
    pub Protect: PAGE_PROTECTION_FLAGS,
    pub Type: PAGE_TYPE,
}
impl Default for MEMORY_BASIC_INFORMATION {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
// `win` writes its own `Info` through the pointer: the two must be one layout.
const _: () = assert!(size_of::<MEMORY_BASIC_INFORMATION>() == size_of::<m::Info>() && std::mem::offset_of!(MEMORY_BASIC_INFORMATION, RegionSize) == std::mem::offset_of!(m::Info, size) && std::mem::offset_of!(MEMORY_BASIC_INFORMATION, Type) == std::mem::offset_of!(m::Info, kind));

/// A view's address.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MEMORY_MAPPED_VIEW_ADDRESS {
    pub Value: *mut c_void,
}
impl Default for MEMORY_MAPPED_VIEW_ADDRESS {
    fn default() -> Self {
        Self { Value: std::ptr::null_mut() }
    }
}

/// Where an allocation may sit: bounds (null: none) and an alignment (0: the 64 KiB line).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MEM_ADDRESS_REQUIREMENTS {
    pub LowestStartingAddress: *mut c_void,
    pub HighestEndingAddress: *mut c_void,
    pub Alignment: usize,
}
impl Default for MEM_ADDRESS_REQUIREMENTS {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

/// One extended parameter of VirtualAlloc2 and MapViewOfFile3: its type in the low 8 bits of
/// the first word, its value (here a pointer to the requirements) in the second.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MEM_EXTENDED_PARAMETER {
    pub Anonymous1: MEM_EXTENDED_PARAMETER_0,
    pub Anonymous2: MEM_EXTENDED_PARAMETER_1,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MEM_EXTENDED_PARAMETER_0 {
    pub _bitfield: u64,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union MEM_EXTENDED_PARAMETER_1 {
    pub ULong64: u64,
    pub Pointer: *mut c_void,
    pub Size: usize,
    pub Handle: HANDLE,
    pub ULong: u32,
}
impl Default for MEM_EXTENDED_PARAMETER_1 {
    fn default() -> Self {
        Self { ULong64: 0 }
    }
}

/// VirtualFree's placeholder flags (the bindings give them no name of this type).
const PRESERVE_PLACEHOLDER: u32 = m::MEM_PRESERVE_PLACEHOLDER;
const COALESCE_PLACEHOLDERS: u32 = m::MEM_COALESCE_PLACEHOLDERS;

const ERROR_INVALID_HANDLE: u32 = 6;
const ERROR_INVALID_PARAMETER: u32 = 87;

fn fail(code: u32) {
    unsafe { win::process::SetLastError(code) };
}

/// Whether `process` is this process: no handle, or GetCurrentProcess's. Memory in another
/// process is not something this port does: any other handle is refused (ERROR_INVALID_HANDLE).
fn ours(process: Option<HANDLE>) -> bool {
    let own = process.is_none_or(|h| h.0.is_null() || h.0 as isize == -1);
    if !own {
        fail(ERROR_INVALID_HANDLE);
    }
    own
}

/// The placement requirements among a call's extended parameters. Ok(None): no parameter.
/// Err: a parameter of another type (a NUMA node, a partition...), which nothing here honours,
/// or a requirement with no structure behind it.
unsafe fn requirements(parameters: Option<&mut [MEM_EXTENDED_PARAMETER]>) -> std::result::Result<Option<m::Requirements>, ()> {
    let mut found = None;
    for p in parameters.into_iter().flatten() {
        let pointer = unsafe { p.Anonymous2.Pointer } as *const MEM_ADDRESS_REQUIREMENTS;
        if p.Anonymous1._bitfield & 0xff != MemExtendedParameterAddressRequirements.0 as u64 || pointer.is_null() {
            return Err(());
        }
        let r = unsafe { *pointer };
        found = Some(m::Requirements { lowest: r.LowestStartingAddress as usize, highest_end: r.HighestEndingAddress as usize, alignment: r.Alignment });
    }
    Ok(found)
}

/// Memory reserved, committed, or both: at `lpaddress` (down to the 64 KiB line for a new
/// reservation) or anywhere. Null with the last error when it cannot be.
pub unsafe fn VirtualAlloc(lpaddress: Option<*const c_void>, dwsize: usize, flallocationtype: VIRTUAL_ALLOCATION_TYPE, flprotect: PAGE_PROTECTION_FLAGS) -> *mut c_void {
    unsafe { m::VirtualAlloc(lpaddress.unwrap_or(std::ptr::null()) as usize, dwsize, flallocationtype.0, flprotect.0) as *mut c_void }
}

/// VirtualAlloc with placeholders and placement:
/// - MEM_RESERVE | MEM_RESERVE_PLACEHOLDER: the reservation is a placeholder (an address range
///   held for a later mapping, which VirtualFree can cut and join);
/// - MEM_RESERVE (| MEM_COMMIT) | MEM_REPLACE_PLACEHOLDER: private memory in the exact place of
///   the placeholder at `baseaddress`;
/// - a MEM_ADDRESS_REQUIREMENTS parameter with no address: the lowest free range within its
///   bounds, on its alignment. With an address too, the call is refused, as on Windows.
///
/// MEM_TOP_DOWN (0x100000) is not honoured: the lowest fit is given where Windows would give
/// the highest. Any other extended parameter is refused (ERROR_INVALID_PARAMETER).
pub unsafe fn VirtualAlloc2(process: Option<HANDLE>, baseaddress: Option<*const c_void>, size: usize, allocationtype: VIRTUAL_ALLOCATION_TYPE, pageprotection: u32, extendedparameters: Option<&mut [MEM_EXTENDED_PARAMETER]>) -> *mut c_void {
    if !ours(process) {
        return std::ptr::null_mut();
    }
    let at = baseaddress.unwrap_or(std::ptr::null()) as usize;
    let required = match unsafe { requirements(extendedparameters) } {
        Ok(r) if r.is_none() || at == 0 => r,
        _ => {
            fail(ERROR_INVALID_PARAMETER);
            return std::ptr::null_mut();
        }
    };
    unsafe { m::virtual_alloc2(at, size, allocationtype.0, pageprotection, required) as *mut c_void }
}

/// Memory given back: MEM_DECOMMIT (pages back to reserved), MEM_RELEASE (the whole
/// allocation, size 0), and the two placeholder forms: MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER
/// (0x8002) cuts `[lpaddress, lpaddress + dwsize)` out of the placeholder holding it, and
/// MEM_RELEASE | MEM_COALESCE_PLACEHOLDERS (0x8001) joins the placeholders that fill the range.
pub unsafe fn VirtualFree(lpaddress: *mut c_void, dwsize: usize, dwfreetype: VIRTUAL_FREE_TYPE) -> Result<()> {
    let done = if dwfreetype.0 & (PRESERVE_PLACEHOLDER | COALESCE_PLACEHOLDERS) != 0 {
        unsafe { m::placeholder_free(lpaddress as usize, dwsize, dwfreetype.0) }
    } else {
        unsafe { m::VirtualFree(lpaddress as usize, dwsize, dwfreetype.0) != 0 }
    };
    BOOL::from(done).ok()
}

/// Committed pages given a new protection; the first page's old one is written to
/// `lpfloldprotect`. (The guard and cache modifiers are kept in the table and asked back by
/// VirtualQuery; Linux is given the access bits only.)
pub unsafe fn VirtualProtect(lpaddress: *const c_void, dwsize: usize, flnewprotect: PAGE_PROTECTION_FLAGS, lpfloldprotect: *mut PAGE_PROTECTION_FLAGS) -> Result<()> {
    BOOL(unsafe { m::VirtualProtect(lpaddress as usize, dwsize, flnewprotect.0, lpfloldprotect as *mut u32) }).ok()
}

/// What is at an address: the run of pages in one state and protection from its page on, in
/// our allocations, in this program's own mappings (read as an image's) or in free space.
/// The bytes written (48), or 0.
pub unsafe fn VirtualQuery(lpaddress: Option<*const c_void>, lpbuffer: *mut MEMORY_BASIC_INFORMATION, dwlength: usize) -> usize {
    unsafe { m::VirtualQuery(lpaddress.unwrap_or(std::ptr::null()) as usize, lpbuffer as *mut m::Info, dwlength) }
}

/// A section backed by the paging file (`hfile` is INVALID_HANDLE_VALUE): anonymous memory of
/// `dwmaximumsizehigh:dwmaximumsizelow` bytes behind a descriptor (`memfd_create`), which the
/// MapViewOfFile calls show. A section over a real file and a named section are not written
/// (ERROR_NOT_SUPPORTED), nor image or large-page sections (ERROR_INVALID_PARAMETER).
pub unsafe fn CreateFileMappingW<P5: Param<PCWSTR>>(hfile: HANDLE, _lpfilemappingattributes: Option<*const SECURITY_ATTRIBUTES>, flprotect: PAGE_PROTECTION_FLAGS, dwmaximumsizehigh: u32, dwmaximumsizelow: u32, lpname: P5) -> Result<HANDLE> {
    let name = lpname.param().map_or(std::ptr::null(), |n| n.0);
    let h = HANDLE(unsafe { win::files::CreateFileMappingW(hfile.0 as isize, 0, flprotect.0, dwmaximumsizehigh, dwmaximumsizelow, name) } as *mut c_void);
    if h.is_invalid() { Err(Error::from_thread()) } else { Ok(h) }
}

/// A view of a section anywhere in the address space, on the 64 KiB line: `dwnumberofbytestomap`
/// bytes (0: to the section's end) from the offset, which must sit on the 64 KiB line. The
/// access asked gives the protection: write (FILE_MAP_WRITE, FILE_MAP_ALL_ACCESS) is
/// read-write, else read is read-only, each executable with FILE_MAP_EXECUTE. A copy-on-write
/// view (FILE_MAP_COPY alone) is not written and is refused. A null address on failure.
pub unsafe fn MapViewOfFile(hfilemappingobject: HANDLE, dwdesiredaccess: FILE_MAP, dwfileoffsethigh: u32, dwfileoffsetlow: u32, dwnumberofbytestomap: usize) -> MEMORY_MAPPED_VIEW_ADDRESS {
    let execute = dwdesiredaccess.contains(FILE_MAP_EXECUTE);
    let protect = if dwdesiredaccess.contains(FILE_MAP_WRITE) {
        if execute { PAGE_EXECUTE_READWRITE } else { PAGE_READWRITE }
    } else if dwdesiredaccess.contains(FILE_MAP_READ) {
        if execute { PAGE_EXECUTE_READ } else { PAGE_READONLY }
    } else {
        fail(ERROR_INVALID_PARAMETER);
        return MEMORY_MAPPED_VIEW_ADDRESS::default();
    };
    let offset = (dwfileoffsethigh as u64) << 32 | dwfileoffsetlow as u64;
    MEMORY_MAPPED_VIEW_ADDRESS { Value: unsafe { win::files::section_view(hfilemappingobject.0 as isize, offset, dwnumberofbytestomap, 0, protect.0, false) } as *mut c_void }
}

/// A view of a section placed by the caller:
/// - `allocationtype` MEM_REPLACE_PLACEHOLDER: the view takes the exact place of the
///   placeholder at `baseaddress` (its size is the view's; the offset sits on the page line);
/// - `allocationtype` 0: at `baseaddress` if it is free, or anywhere (the offset on the 64 KiB
///   line).
///
/// Any other allocation type, and any extended parameter (a placement requirement for a view
/// is not written), is refused with ERROR_INVALID_PARAMETER. A null address on failure.
pub unsafe fn MapViewOfFile3(filemapping: HANDLE, process: Option<HANDLE>, baseaddress: Option<*const c_void>, offset: u64, viewsize: usize, allocationtype: VIRTUAL_ALLOCATION_TYPE, pageprotection: u32, extendedparameters: Option<&mut [MEM_EXTENDED_PARAMETER]>) -> MEMORY_MAPPED_VIEW_ADDRESS {
    if !ours(process) {
        return MEMORY_MAPPED_VIEW_ADDRESS::default();
    }
    let at = baseaddress.unwrap_or(std::ptr::null()) as usize;
    let replace = allocationtype == MEM_REPLACE_PLACEHOLDER;
    if (!replace && allocationtype.0 != 0) || (replace && at == 0) || extendedparameters.is_some_and(|p| !p.is_empty()) {
        fail(ERROR_INVALID_PARAMETER);
        return MEMORY_MAPPED_VIEW_ADDRESS::default();
    }
    MEMORY_MAPPED_VIEW_ADDRESS { Value: unsafe { win::files::section_view(filemapping.0 as isize, offset, viewsize, at, pageprotection, replace) } as *mut c_void }
}

/// The view that starts at the address unmapped; its range is free again.
pub unsafe fn UnmapViewOfFile(lpbaseaddress: MEMORY_MAPPED_VIEW_ADDRESS) -> Result<()> {
    BOOL::from(unsafe { m::unmap_view(lpbaseaddress.Value as usize, false) }).ok()
}

/// The view that starts at the address unmapped. MEM_PRESERVE_PLACEHOLDER: its range becomes a
/// placeholder again, ready for the next view; else it is free. (MEM_UNMAP_WITH_TRANSIENT_BOOST
/// is a hint about the pages' priority on Windows and changes nothing here.)
pub unsafe fn UnmapViewOfFile2(process: HANDLE, baseaddress: MEMORY_MAPPED_VIEW_ADDRESS, unmapflags: UNMAP_VIEW_OF_FILE_FLAGS) -> Result<()> {
    if !ours(Some(process)) {
        return Err(Error::from_thread());
    }
    if unmapflags.0 & !(MEM_PRESERVE_PLACEHOLDER.0 | MEM_UNMAP_WITH_TRANSIENT_BOOST.0) != 0 {
        fail(ERROR_INVALID_PARAMETER);
        return Err(Error::from_thread());
    }
    BOOL::from(unsafe { m::unmap_view(baseaddress.Value as usize, unmapflags.0 & MEM_PRESERVE_PLACEHOLDER.0 != 0) }).ok()
}
