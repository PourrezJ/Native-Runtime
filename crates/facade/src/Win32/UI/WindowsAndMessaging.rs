//! `windows::Win32::UI::WindowsAndMessaging`: windows. NOT YET WRITTEN FOR LINUX: this port
//! makes no window yet (no X11 or Wayland code is written), so no window exists in a run, and
//! each call here answers as Windows answers where there is none.

use crate::core::{Error, Param, Result, BOOL, PCWSTR};
use crate::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use crate::Win32::Graphics::Gdi::HBRUSH;
use std::ffi::c_void;

newtypes! {
    /// Which of a window's values GetWindowLongW reads.
    WINDOW_LONG_PTR_INDEX(i32);
}
flags! {
    WINDOW_STYLE(u32);
    WINDOW_EX_STYLE(u32);
    WNDCLASS_STYLES(u32);
}
values! { WINDOW_LONG_PTR_INDEX:
    GWL_STYLE = -16,
}
values! { WINDOW_STYLE:
    WS_CAPTION = 12582912,
    WS_OVERLAPPEDWINDOW = 13565952,
}

/// An icon, a cursor and a menu. None can be made on Linux, so the only value of each is null.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HICON(pub *mut c_void);
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HCURSOR(pub *mut c_void);
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HMENU(pub *mut c_void);
impl Default for HICON {
    fn default() -> Self {
        Self(std::ptr::null_mut())
    }
}
impl Default for HCURSOR {
    fn default() -> Self {
        Self(std::ptr::null_mut())
    }
}
impl Default for HMENU {
    fn default() -> Self {
        Self(std::ptr::null_mut())
    }
}

/// A window's procedure: what its messages are given to.
pub type WNDPROC = Option<unsafe extern "system" fn(param0: HWND, param1: u32, param2: WPARAM, param3: LPARAM) -> LRESULT>;

/// A window class as RegisterClassW takes it, in Windows' layout.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct WNDCLASSW {
    pub style: WNDCLASS_STYLES,
    pub lpfnWndProc: WNDPROC,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HICON,
    pub hCursor: HCURSOR,
    pub hbrBackground: HBRUSH,
    pub lpszMenuName: PCWSTR,
    pub lpszClassName: PCWSTR,
}
const _: () = assert!(size_of::<WNDCLASSW>() == 72);

const ERROR_CALL_NOT_IMPLEMENTED: u32 = 120;

/// Not yet written for Linux: no class is registered. The answer is Windows' own for a
/// failure, the atom 0, with the last error ERROR_CALL_NOT_IMPLEMENTED.
pub unsafe fn RegisterClassW(_lpwndclass: *const WNDCLASSW) -> u16 {
    unsafe { win::process::SetLastError(ERROR_CALL_NOT_IMPLEMENTED) };
    0
}

/// Not yet written for Linux: no window is made (no X11 or Wayland code is written). The
/// answer is Windows' own for a failure, a null window, which the bindings give as the
/// thread's last error: ERROR_CALL_NOT_IMPLEMENTED.
pub unsafe fn CreateWindowExW<P1, P2>(_dwexstyle: WINDOW_EX_STYLE, _lpclassname: P1, _lpwindowname: P2, _dwstyle: WINDOW_STYLE, _x: i32, _y: i32, _nwidth: i32, _nheight: i32, _hwndparent: Option<HWND>, _hmenu: Option<HMENU>, _hinstance: Option<HINSTANCE>, _lpparam: Option<*const c_void>) -> Result<HWND>
where
    P1: Param<PCWSTR>,
    P2: Param<PCWSTR>,
{
    unsafe { win::process::SetLastError(ERROR_CALL_NOT_IMPLEMENTED) };
    Err(Error::from_thread())
}

/// Windows' own handling of a message a window procedure leaves to it. Not yet written for
/// Linux: no window exists whose message this could be, and the answer is 0, as Windows
/// answers for a handle that is no window's.
pub unsafe fn DefWindowProcW(_hwnd: HWND, _msg: u32, _wparam: WPARAM, _lparam: LPARAM) -> LRESULT {
    LRESULT(0)
}

/// What EnumThreadWindows calls for each window; FALSE from it ends the listing.
pub type WNDENUMPROC = Option<unsafe extern "system" fn(param0: HWND, param1: LPARAM) -> BOOL>;

const ERROR_INVALID_WINDOW_HANDLE: u32 = 1400;

/// The windows of a thread, each given to `lpfn`. Not yet written for Linux: no window can be
/// made, so no thread has one; `lpfn` is not called and the answer is FALSE, as Windows
/// answers for a thread without windows.
pub unsafe fn EnumThreadWindows(_dwthreadid: u32, _lpfn: WNDENUMPROC, _lparam: LPARAM) -> BOOL {
    BOOL(0)
}

/// One of a window's values. Not yet written for Linux: no handle is a window's, so the
/// answer is Windows' own for such a handle, 0 with the last error
/// ERROR_INVALID_WINDOW_HANDLE.
pub unsafe fn GetWindowLongW(_hwnd: HWND, _nindex: WINDOW_LONG_PTR_INDEX) -> i32 {
    unsafe { win::process::SetLastError(ERROR_INVALID_WINDOW_HANDLE) };
    0
}
