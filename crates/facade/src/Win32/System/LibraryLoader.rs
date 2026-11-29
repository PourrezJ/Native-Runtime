//! `windows::Win32::System::LibraryLoader`: a library asked for by name, and a function of it,
//! over `win::modules`. A library here is one of Windows' own whose functions `win` has
//! written; a file of Windows code (a .dll of some SDK or tool) is not loaded into a Linux
//! process, and asking for one fails as it does on a Windows machine that lacks the file.

use crate::core::{Error, Param, Result, PCSTR, PCWSTR};
use crate::Win32::Foundation::{FARPROC, HMODULE};

/// The library of that name: real, `win`'s LoadLibraryW. A library `win` has no function of
/// is not found (ERROR_MOD_NOT_FOUND), whatever folder the name gives.
pub unsafe fn LoadLibraryW<P0: Param<PCWSTR>>(lplibfilename: P0) -> Result<HMODULE> {
    let name = lplibfilename.param().map_or(std::ptr::null(), |n| n.0);
    let module = HMODULE(unsafe { win::modules::LoadLibraryW(name) } as *mut _);
    if module.is_invalid() { Err(Error::from_thread()) } else { Ok(module) }
}

/// The handle of a library by name, or of the program itself for no name: real, `win`'s
/// GetModuleHandleW. As there, a library is a name: any name has a handle, which gives the
/// functions `win` has written under it.
pub unsafe fn GetModuleHandleW<P0: Param<PCWSTR>>(lpmodulename: P0) -> Result<HMODULE> {
    let name = lpmodulename.param().map_or(std::ptr::null(), |n| n.0);
    let module = HMODULE(unsafe { win::modules::GetModuleHandleW(name) } as *mut _);
    if module.is_invalid() { Err(Error::from_thread()) } else { Ok(module) }
}

/// A function of the library by name: real, `win`'s GetProcAddress, which knows the functions
/// written there. They are in Windows' calling convention, as the type says a function is on
/// Windows; on Linux "system" is this system's own convention, so a caller must not call the
/// pointer through this type but through the function's true one, declared `extern "win64"`.
pub unsafe fn GetProcAddress<P1: Param<PCSTR>>(hmodule: HMODULE, lpprocname: P1) -> FARPROC {
    let name = lpprocname.param().map_or(std::ptr::null(), |n| n.0);
    let at = unsafe { win::modules::GetProcAddress(hmodule.0 as usize, name) };
    // A null address is None; any other is the function's, of a signature its caller knows.
    unsafe { std::mem::transmute::<usize, FARPROC>(at) }
}
