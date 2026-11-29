//! `windows::Win32::Foundation`: handles, error codes and the small types every other module
//! names.

use crate::core::{Result, BOOL, HRESULT};
use std::ffi::c_void;

/// A handle to a kernel object: here, an entry of `win`'s handle table.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HANDLE(pub *mut c_void);

impl HANDLE {
    pub fn is_invalid(&self) -> bool {
        self.0 as isize == -1 || self.0.is_null()
    }
}
impl Default for HANDLE {
    fn default() -> Self {
        Self(std::ptr::null_mut())
    }
}
pub const INVALID_HANDLE_VALUE: HANDLE = HANDLE(-1isize as *mut c_void);

/// A loaded library: here, one of `win`'s library handles (`win::modules`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HMODULE(pub *mut c_void);

impl HMODULE {
    pub fn is_invalid(&self) -> bool {
        self.0.is_null()
    }
}
impl Default for HMODULE {
    fn default() -> Self {
        Self(std::ptr::null_mut())
    }
}

/// A window. No window can be made yet on Linux (`UI::WindowsAndMessaging`), so the only
/// value a run sees is the null one.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HWND(pub *mut c_void);

impl HWND {
    pub fn is_invalid(&self) -> bool {
        self.0.is_null()
    }
}
impl Default for HWND {
    fn default() -> Self {
        Self(std::ptr::null_mut())
    }
}

/// A message's two parameters and its answer, and a rectangle and a point in pixels.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WPARAM(pub usize);
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LPARAM(pub isize);
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LRESULT(pub isize);
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

/// A program or library as a window class names its owner: the same handle as an `HMODULE`.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HINSTANCE(pub *mut c_void);

impl HINSTANCE {
    pub fn is_invalid(&self) -> bool {
        self.0.is_null()
    }
}
impl Default for HINSTANCE {
    fn default() -> Self {
        Self(std::ptr::null_mut())
    }
}
impl From<HMODULE> for HINSTANCE {
    fn from(module: HMODULE) -> Self {
        Self(module.0)
    }
}

/// A function of a library, as GetProcAddress gives it: of no known signature, so its caller
/// turns it into the type it knows the function to have. None: no such function.
pub type FARPROC = Option<unsafe extern "system" fn() -> isize>;

newtypes! {
    /// A Win32 error code (GetLastError's).
    #[must_use] WIN32_ERROR(u32);
    /// A kernel status code; an exception's code is one.
    #[must_use] NTSTATUS(i32);
    /// What a wait came back with.
    WAIT_EVENT(u32);
}

impl WIN32_ERROR {
    pub const fn is_ok(self) -> bool {
        self.0 == 0
    }
    pub const fn to_hresult(self) -> HRESULT {
        HRESULT::from_win32(self.0)
    }
}

values! { WIN32_ERROR:
    ERROR_SUCCESS = 0,
    ERROR_ACCESS_DENIED = 5,
    ERROR_INVALID_HANDLE = 6,
    ERROR_NOT_ENOUGH_MEMORY = 8,
    ERROR_NOT_SUPPORTED = 50,
    ERROR_INVALID_PARAMETER = 87,
    ERROR_MOD_NOT_FOUND = 126,
    ERROR_PROC_NOT_FOUND = 127,
    ERROR_ALREADY_EXISTS = 183,
    ERROR_INVALID_ADDRESS = 487,
    ERROR_NOT_FOUND = 1168,
    ERROR_MAPPED_ALIGNMENT = 1132,
}
values! { NTSTATUS:
    EXCEPTION_ACCESS_VIOLATION = 0xC000_0005u32 as i32,
    EXCEPTION_SINGLE_STEP = 0x8000_0004u32 as i32,
}
values! { WAIT_EVENT:
    WAIT_OBJECT_0 = 0,
    WAIT_TIMEOUT = 258,
    WAIT_FAILED = u32::MAX,
}
values! { HRESULT:
    S_OK = 0,
    S_FALSE = 1,
    E_NOTIMPL = 0x8000_4001u32 as i32,
    E_NOINTERFACE = 0x8000_4002u32 as i32,
    E_FAIL = 0x8000_4005u32 as i32,
    E_INVALIDARG = 0x8007_0057u32 as i32,
    E_HANDLE = 0x8007_0006u32 as i32,
    E_OUTOFMEMORY = 0x8007_000Eu32 as i32,
    E_POINTER = 0x8000_4003u32 as i32,
    // A thread asked for a COM apartment model other than the one it has.
    RPC_E_CHANGED_MODE = 0x8001_0106u32 as i32,
    CLASS_E_NOAGGREGATION = 0x8004_0110u32 as i32,
    // No such class is known to COM or WinRT: what Windows answers for a component that is
    // not installed.
    REGDB_E_CLASSNOTREG = 0x8004_0154u32 as i32,
}

/// A moment or a length of time in 100 ns units, in two halves (as a moment: since 1601).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FILETIME {
    pub dwLowDateTime: u32,
    pub dwHighDateTime: u32,
}

/// A locally unique identifier: how Windows names a graphics adapter.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LUID {
    pub LowPart: u32,
    pub HighPart: i32,
}

/// The handle closed (`win`'s table: an event, a section, a thread...). A section's views
/// stay mapped after its handle is closed, as on Windows.
pub unsafe fn CloseHandle(hobject: HANDLE) -> Result<()> {
    BOOL(unsafe { win::files::CloseHandle(hobject.0 as isize) }).ok()
}

/// The calling thread's last error, as `win`'s functions left it.
pub unsafe fn GetLastError() -> WIN32_ERROR {
    WIN32_ERROR(unsafe { win::process::GetLastError() })
}
