//! `windows::Win32::System::SystemInformation`: the system's shape and its memory figures,
//! from `win`.

use crate::core::{Result, BOOL};
use std::ffi::c_void;

newtypes! {
    PROCESSOR_ARCHITECTURE(u16);
}
values! { PROCESSOR_ARCHITECTURE:
    PROCESSOR_ARCHITECTURE_AMD64 = 9,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SYSTEM_INFO {
    pub Anonymous: SYSTEM_INFO_0,
    pub dwPageSize: u32,
    pub lpMinimumApplicationAddress: *mut c_void,
    pub lpMaximumApplicationAddress: *mut c_void,
    pub dwActiveProcessorMask: usize,
    pub dwNumberOfProcessors: u32,
    pub dwProcessorType: u32,
    pub dwAllocationGranularity: u32,
    pub wProcessorLevel: u16,
    pub wProcessorRevision: u16,
}
impl Default for SYSTEM_INFO {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union SYSTEM_INFO_0 {
    pub dwOemId: u32,
    pub Anonymous: SYSTEM_INFO_0_0,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SYSTEM_INFO_0_0 {
    pub wProcessorArchitecture: PROCESSOR_ARCHITECTURE,
    pub wReserved: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MEMORYSTATUSEX {
    pub dwLength: u32,
    pub dwMemoryLoad: u32,
    pub ullTotalPhys: u64,
    pub ullAvailPhys: u64,
    pub ullTotalPageFile: u64,
    pub ullAvailPageFile: u64,
    pub ullTotalVirtual: u64,
    pub ullAvailVirtual: u64,
    pub ullAvailExtendedVirtual: u64,
}

// `win` fills both structures by their Windows layouts: these are the sizes it writes.
const _: () = assert!(size_of::<SYSTEM_INFO>() == 48 && size_of::<MEMORYSTATUSEX>() == 64);

/// The system as an x86-64 Windows process sees it: 4 KiB pages, the 64 KiB allocation line,
/// Windows' user address range, this process's processors. (For a 64-bit process this is
/// GetNativeSystemInfo's answer too, which is the function `win` writes.)
pub unsafe fn GetSystemInfo(lpsysteminfo: *mut SYSTEM_INFO) {
    unsafe { win::system::GetNativeSystemInfo(lpsysteminfo as *mut [u8; 48]) }
}

/// Physical memory and paging figures from this system (/proc/meminfo); the caller sets
/// `dwLength` first, as on Windows.
pub unsafe fn GlobalMemoryStatusEx(lpbuffer: *mut MEMORYSTATUSEX) -> Result<()> {
    BOOL(unsafe { win::system::GlobalMemoryStatusEx(lpbuffer as *mut [u64; 8]) }).ok()
}
