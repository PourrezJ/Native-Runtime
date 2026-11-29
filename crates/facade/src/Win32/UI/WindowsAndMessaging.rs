//! `windows::Win32::UI::WindowsAndMessaging`: windows, as far as the runtime's crates name
//! them. Real, over `win::window` (a Windows window there is a top-level X11 window; its
//! module says what is written of windows and what is not): a class, a window, Windows' own
//! handling of a message, a thread's windows and a window's style.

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

/// An icon, a cursor and a menu. None can be made on Linux (none is written), so the only
/// value of each is null.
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

/// A window class: its procedure under its name, found again by `CreateWindowExW`. The
/// procedure is in this system's own calling convention (the bindings' `extern "system"`),
/// and is called so. The style, the icon, the cursor, the brush, the menu and the extra bytes
/// are not used (none is written). 0 with the last error ERROR_INVALID_PARAMETER for no
/// class, no name or no procedure, ERROR_CLASS_ALREADY_EXISTS for a name registered already.
pub unsafe fn RegisterClassW(lpwndclass: *const WNDCLASSW) -> u16 {
    const ERROR_INVALID_PARAMETER: u32 = 87;
    let Some((class, proc)) = (unsafe { lpwndclass.as_ref() }).and_then(|c| Some((c, c.lpfnWndProc?))) else {
        unsafe { win::process::SetLastError(ERROR_INVALID_PARAMETER) };
        return 0;
    };
    if class.lpszClassName.is_null() {
        unsafe { win::process::SetLastError(ERROR_INVALID_PARAMETER) };
        return 0;
    }
    let name = String::from_utf16_lossy(unsafe { class.lpszClassName.as_wide() });
    // The bindings' handle and parameter types are one pointer or integer each, under
    // transparent wrappers: the procedure's convention is `win`'s native one.
    win::window::register_native(&name, unsafe { std::mem::transmute::<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT, win::window::NativeProc>(proc) })
}

/// A top-level window of a registered class, on the X display (`win::window`: the size given
/// is that of the window's own area; its procedure is sent WM_NCCREATE and WM_CREATE before
/// this returns). The thread's last error when no window is made: the class is not
/// registered, there is no display (ERROR_REQUIRES_INTERACTIVE_WINDOWSTATION, with the reason
/// printed), or it is a child or owned window (not written: ERROR_CALL_NOT_IMPLEMENTED).
pub unsafe fn CreateWindowExW<P1, P2>(dwexstyle: WINDOW_EX_STYLE, lpclassname: P1, lpwindowname: P2, dwstyle: WINDOW_STYLE, x: i32, y: i32, nwidth: i32, nheight: i32, hwndparent: Option<HWND>, hmenu: Option<HMENU>, hinstance: Option<HINSTANCE>, lpparam: Option<*const c_void>) -> Result<HWND>
where
    P1: Param<PCWSTR>,
    P2: Param<PCWSTR>,
{
    let (class, name) = (lpclassname.param().unwrap_or_default(), lpwindowname.param().unwrap_or_default());
    let made = unsafe {
        win::window::CreateWindowExW(dwexstyle.0, class.0, name.0, dwstyle.0, x, y, nwidth, nheight, hwndparent.map_or(0, |h| h.0 as isize), hmenu.map_or(0, |h| h.0 as usize), hinstance.map_or(0, |h| h.0 as usize), lpparam.map_or(0, |p| p as usize))
    };
    if made == 0 { Err(Error::from_thread()) } else { Ok(HWND(made as *mut c_void)) }
}

/// Windows' own handling of a message a window procedure leaves to it (`win::window`:
/// WM_NCCREATE is accepted, WM_CLOSE destroys the window, any other is answered 0).
pub unsafe fn DefWindowProcW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    LRESULT(unsafe { win::window::DefWindowProcW(hwnd.0 as isize, msg, wparam.0, lparam.0) })
}

/// What EnumThreadWindows calls for each window; FALSE from it ends the listing.
pub type WNDENUMPROC = Option<unsafe extern "system" fn(param0: HWND, param1: LPARAM) -> BOOL>;

/// The windows a thread made, each given to `lpfn` in the order they were made, until it
/// answers FALSE. The answer is what the last call answered; FALSE for a thread with no
/// window (as Windows answers) and for no function.
pub unsafe fn EnumThreadWindows(dwthreadid: u32, lpfn: WNDENUMPROC, lparam: LPARAM) -> BOOL {
    let Some(f) = lpfn else { return BOOL(0) };
    let mut last = BOOL(0);
    for hwnd in win::window::thread_windows(dwthreadid) {
        last = unsafe { f(HWND(hwnd as *mut c_void), lparam) };
        if !last.as_bool() {
            break;
        }
    }
    last
}

/// One of a window's values: its style (GWL_STYLE) or its extended style (index -20). Any
/// other index answers 0 with the last error ERROR_INVALID_INDEX (window extra values are not
/// written), a handle that is no window's 0 with ERROR_INVALID_WINDOW_HANDLE.
pub unsafe fn GetWindowLongW(hwnd: HWND, nindex: WINDOW_LONG_PTR_INDEX) -> i32 {
    win::window::window_long(hwnd.0 as isize, nindex.0)
}
