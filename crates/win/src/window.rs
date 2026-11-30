//! Windows' windows, over X11: a window class, a top-level window, its messages.
//!
//! What a Windows window is here: an ordinary top-level X window on the display `DISPLAY`
//! names, made through Xlib (declared by hand below; no crate). The window manager draws its
//! frame and title bar outside it, so the size a caller gives is the size of the window's own
//! area, which is Windows' client area (on Windows the size given includes the frame; here
//! nothing of the frame is ours to subtract).
//!
//! What is written: classes by name (`RegisterClassW`, `RegisterClassExA`/`W`), top-level
//! windows (`CreateWindowExA`/`W`, `DestroyWindow`, `ShowWindow`, `SetWindowPos`), a thread's
//! message queue (`PeekMessageA`/`W`, `DispatchMessageA`/`W`, `TranslateMessage`),
//! `DefWindowProcA`/`W`, and what is asked of a window (`GetClientRect`, `IsWindowVisible`,
//! `GetWindowThreadProcessId`, `EnumWindows`, a thread's windows and a window's styles for the
//! facade), and the work area of the screen (`SystemParametersInfoW(SPI_GETWORKAREA)`).
//!
//! The messages a window's procedure gets, and from what:
//! - at creation, sent (the procedure is called before CreateWindowEx returns): WM_NCCREATE
//!   and WM_CREATE, each with Windows' CREATESTRUCT (the creation parameter is in it);
//! - at ShowWindow, sent: WM_SHOWWINDOW when the visibility changes;
//! - at DestroyWindow, sent: WM_DESTROY, then WM_NCDESTROY;
//! - from X, queued on the window's thread and handed over by DispatchMessage: WM_CLOSE (the
//!   window manager's close button, WM_DELETE_WINDOW), WM_SIZE and WM_MOVE (ConfigureNotify),
//!   WM_PAINT (Expose), WM_ACTIVATEAPP, WM_ACTIVATE and WM_SETFOCUS or WM_KILLFOCUS (FocusIn,
//!   FocusOut). On Windows the activation and size messages are sent, not queued; here they
//!   reach the procedure when the thread dispatches, which is when Windows would call it too
//!   (inside the thread's own message retrieval).
//! The keyboard: X's key presses and releases on a window (while it has the focus, as X gives
//! them) keep the set of keys held down, by Windows' virtual key and scan code ([`keys_down`],
//! what the input layer reads, as GameInput reads the keyboard on Windows); losing the focus
//! lets every key go, as Windows' key state does for a window without it. X's auto-repeat is
//! asked to be detectable (a held key sends no release until it is let go).
//! NOT YET WRITTEN, and nothing is made up for it: keyboard, mouse and character messages (no
//! WM_KEYDOWN or WM_CHAR is queued, and TranslateMessage has nothing to translate); the mouse;
//! child windows, menus, icons, cursors and class or window extra bytes; minimised and
//! maximised states (ShowWindow shows or hides); the Z order in SetWindowPos; GetMessage (a
//! blocking wait) and PostMessage; any SystemParametersInfo action but the work area.
//!
//! With no display (`DISPLAY` unset, or no X server answering), CreateWindowEx makes no window:
//! it answers null with the last error ERROR_REQUIRES_INTERACTIVE_WINDOWSTATION, which is
//! Windows' own word for a process with no desktop to show a window on, and the reason is
//! printed once.

use std::collections::{HashMap, VecDeque};
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::sync::{Mutex, MutexGuard, OnceLock};

// ---- Xlib, as far as it is used here (X11/Xlib.h). ----

/// An X event: Xlib's union, 24 longs. Read by the offsets of the event's own structure.
#[repr(C)]
#[derive(Clone, Copy)]
struct XEvent([c_long; 24]);

#[link(name = "X11")]
#[allow(dead_code)]
extern "C" {
    fn XInitThreads() -> c_int;
    fn XOpenDisplay(name: *const c_char) -> *mut c_void;
    fn XDefaultScreen(d: *mut c_void) -> c_int;
    fn XRootWindow(d: *mut c_void, screen: c_int) -> c_ulong;
    fn XDisplayWidth(d: *mut c_void, screen: c_int) -> c_int;
    fn XDisplayHeight(d: *mut c_void, screen: c_int) -> c_int;
    fn XBlackPixel(d: *mut c_void, screen: c_int) -> c_ulong;
    fn XCreateSimpleWindow(d: *mut c_void, parent: c_ulong, x: c_int, y: c_int, w: c_uint, h: c_uint, border_width: c_uint, border: c_ulong, background: c_ulong) -> c_ulong;
    fn XDestroyWindow(d: *mut c_void, w: c_ulong) -> c_int;
    fn XStoreName(d: *mut c_void, w: c_ulong, name: *const c_char) -> c_int;
    fn XInternAtom(d: *mut c_void, name: *const c_char, only_if_exists: c_int) -> c_ulong;
    fn XSetWMProtocols(d: *mut c_void, w: c_ulong, protocols: *mut c_ulong, count: c_int) -> c_int;
    fn XChangeProperty(d: *mut c_void, w: c_ulong, property: c_ulong, ty: c_ulong, format: c_int, mode: c_int, data: *const u8, n: c_int) -> c_int;
    fn XGetWindowProperty(d: *mut c_void, w: c_ulong, property: c_ulong, offset: c_long, length: c_long, delete: c_int, req_type: c_ulong, actual_type: *mut c_ulong, actual_format: *mut c_int, nitems: *mut c_ulong, bytes_after: *mut c_ulong, prop: *mut *mut u8) -> c_int;
    fn XFree(data: *mut c_void) -> c_int;
    fn XSelectInput(d: *mut c_void, w: c_ulong, mask: c_long) -> c_int;
    fn XMapWindow(d: *mut c_void, w: c_ulong) -> c_int;
    fn XUnmapWindow(d: *mut c_void, w: c_ulong) -> c_int;
    fn XMoveWindow(d: *mut c_void, w: c_ulong, x: c_int, y: c_int) -> c_int;
    fn XResizeWindow(d: *mut c_void, w: c_ulong, width: c_uint, height: c_uint) -> c_int;
    fn XPending(d: *mut c_void) -> c_int;
    fn XNextEvent(d: *mut c_void, event: *mut XEvent) -> c_int;
    fn XFlush(d: *mut c_void) -> c_int;
    fn XSync(d: *mut c_void, discard: c_int) -> c_int;
    fn XLookupKeysym(key_event: *mut XEvent, index: c_int) -> c_ulong;
    fn XKeysymToKeycode(d: *mut c_void, sym: c_ulong) -> u8;
    fn XSendEvent(d: *mut c_void, w: c_ulong, propagate: c_int, mask: c_long, event: *mut XEvent) -> c_int;
    fn XkbSetDetectableAutoRepeat(d: *mut c_void, detectable: c_int, supported: *mut c_int) -> c_int;
}

/// X's event numbers and input masks (X11/X.h).
const KEY_PRESS: c_int = 2;
const KEY_RELEASE: c_int = 3;
const FOCUS_IN: c_int = 9;
const FOCUS_OUT: c_int = 10;
const EXPOSE: c_int = 12;
const UNMAP_NOTIFY: c_int = 18;
const MAP_NOTIFY: c_int = 19;
const CONFIGURE_NOTIFY: c_int = 22;
const CLIENT_MESSAGE: c_int = 33;
const KEY_PRESS_MASK: c_long = 1 << 0;
const KEY_RELEASE_MASK: c_long = 1 << 1;
const EXPOSURE_MASK: c_long = 1 << 15;
const STRUCTURE_NOTIFY_MASK: c_long = 1 << 17;
const FOCUS_CHANGE_MASK: c_long = 1 << 21;
/// X's predefined atom for a property of numbers.
const XA_CARDINAL: c_ulong = 6;

// ---- Windows' numbers. ----

const WM_CREATE: u32 = 0x0001;
const WM_DESTROY: u32 = 0x0002;
const WM_MOVE: u32 = 0x0003;
const WM_SIZE: u32 = 0x0005;
const WM_ACTIVATE: u32 = 0x0006;
const WM_SETFOCUS: u32 = 0x0007;
const WM_KILLFOCUS: u32 = 0x0008;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_SHOWWINDOW: u32 = 0x0018;
const WM_ACTIVATEAPP: u32 = 0x001C;
const WM_NCCREATE: u32 = 0x0081;
const WM_NCDESTROY: u32 = 0x0082;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const CW_USEDEFAULT: i32 = 0x8000_0000u32 as i32;
const ERROR_CALL_NOT_IMPLEMENTED: u32 = 120;
const ERROR_CLASS_ALREADY_EXISTS: u32 = 1410;
const ERROR_CLASS_DOES_NOT_EXIST: u32 = 1411;
const ERROR_INVALID_WINDOW_HANDLE: u32 = 1400;
const ERROR_INVALID_INDEX: u32 = 1413;
const ERROR_REQUIRES_INTERACTIVE_WINDOWSTATION: u32 = 1459;

/// The size of a window whose maker leaves it to the system (CW_USEDEFAULT).
const DEFAULT_SIZE: (i32, i32) = (1920, 1080);

/// A window's procedure, as the game gives it (Windows' calling convention).
type Proc = unsafe extern "win64" fn(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
/// A window's procedure in this system's own calling convention: what the runtime's crates
/// give through the bindings' names (`extern "system"` is the C convention on Linux).
pub type NativeProc = unsafe extern "C" fn(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;

/// A class's procedure, with the convention it is called by.
#[derive(Clone, Copy)]
enum Called {
    Windows(usize),
    Native(usize),
}

/// Windows' MSG.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Msg {
    pub hwnd: isize,
    pub message: u32,
    pub wparam: usize,
    pub lparam: isize,
    pub time: u32,
    pub pt: [i32; 2],
    pub private: u32,
}
const _: () = assert!(size_of::<Msg>() == 48);

/// Windows' CREATESTRUCT (A and W have one layout; the two strings are in the window's own form).
#[repr(C)]
struct CreateStruct {
    params: usize,
    instance: usize,
    menu: usize,
    parent: isize,
    cy: i32,
    cx: i32,
    y: i32,
    x: i32,
    style: i32,
    name: *const c_void,
    class: *const c_void,
    ex_style: u32,
}
const _: () = assert!(size_of::<CreateStruct>() == 80);

struct Class {
    /// Lower case: Windows compares class names without case.
    name: String,
    atom: u16,
    proc: Called,
}

struct Window {
    hwnd: isize,
    xid: c_ulong,
    proc: Called,
    style: u32,
    ex_style: u32,
    /// The thread that made it: its messages are queued there, as on Windows.
    thread: u32,
    visible: bool,
    /// Its own area's size, and its place as X last said it.
    size: (i32, i32),
    at: (i32, i32),
}

#[derive(Default)]
struct State {
    classes: Vec<Class>,
    windows: Vec<Window>,
    queues: HashMap<u32, VecDeque<Msg>>,
    next_atom: u16,
    next_hwnd: isize,
}

fn state() -> MutexGuard<'static, State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(State { next_atom: 0xC000, next_hwnd: 0x0001_0100, ..Default::default() })).lock().unwrap_or_else(|e| e.into_inner())
}

/// The X display and what was asked of it once.
struct Display {
    d: usize,
    root: c_ulong,
    screen: c_int,
    wm_protocols: c_ulong,
    wm_delete: c_ulong,
    net_wm_name: c_ulong,
    utf8_string: c_ulong,
    net_workarea: c_ulong,
}

/// The process's one connection to the X server, opened at the first ask; the reason when
/// there is none, the same at every ask. Xlib is told first that several threads use it
/// (the windows' threads here, and the card's driver when a swap chain shows on a window).
fn display() -> Result<&'static Display, &'static str> {
    static D: OnceLock<Result<Display, String>> = OnceLock::new();
    D.get_or_init(|| {
        if std::env::var_os("DISPLAY").is_none_or(|v| v.is_empty()) {
            return Err("DISPLAY is not set: there is no X display to make a window on".to_string());
        }
        unsafe {
            XInitThreads();
            let d = XOpenDisplay(std::ptr::null());
            if d.is_null() {
                return Err(format!("the X display {:?} (DISPLAY) cannot be opened", std::env::var_os("DISPLAY").unwrap_or_default()));
            }
            let screen = XDefaultScreen(d);
            // A held key repeats as presses alone (no release between them): what is held is
            // what X says is held. (This connection's own setting; where the server has no
            // such thing, a repeat is a release and a press, a blink of the key.)
            let mut supported = 0;
            XkbSetDetectableAutoRepeat(d, 1, &mut supported);
            let atom = |n: &std::ffi::CStr| XInternAtom(d, n.as_ptr(), 0);
            Ok(Display { d: d as usize, root: XRootWindow(d, screen), screen, wm_protocols: atom(c"WM_PROTOCOLS"), wm_delete: atom(c"WM_DELETE_WINDOW"), net_wm_name: atom(c"_NET_WM_NAME"), utf8_string: atom(c"UTF8_STRING"), net_workarea: atom(c"_NET_WORKAREA") })
        }
    })
    .as_ref()
    .map_err(|e| e.as_str())
}

impl Display {
    fn ptr(&self) -> *mut c_void {
        self.d as *mut c_void
    }
}

/// Whether a window can be made at all: an X display answers. (Tests that need a window ask.)
pub fn display_available() -> Result<(), String> {
    display().map(|_| ()).map_err(str::to_string)
}

/// The X display (Xlib's `Display*`) and the X window behind a window handle: what a Vulkan
/// surface on the window is made with. None for a handle that is no window's.
pub fn x11_of(hwnd: isize) -> Option<(*mut c_void, u64)> {
    let xid = state().windows.iter().find(|w| w.hwnd == hwnd)?.xid;
    Some((display().ok()?.ptr(), xid as u64))
}

/// The windows a thread made, in the order it made them (EnumThreadWindows' list).
pub fn thread_windows(thread: u32) -> Vec<isize> {
    state().windows.iter().filter(|w| w.thread == thread).map(|w| w.hwnd).collect()
}

/// A window's style and extended style (GetWindowLong's GWL_STYLE and GWL_EXSTYLE); None for
/// a handle that is no window's.
pub fn styles(hwnd: isize) -> Option<(u32, u32)> {
    state().windows.iter().find(|w| w.hwnd == hwnd).map(|w| (w.style, w.ex_style))
}

/// The size of a window's own area as X last said it; None for a handle that is no window's.
pub fn client_size(hwnd: isize) -> Option<(i32, i32)> {
    pump();
    state().windows.iter().find(|w| w.hwnd == hwnd).map(|w| w.size)
}

/// GetWindowLong for the two values kept: the style (index -16) and the extended style (-20).
/// Any other index is ERROR_INVALID_INDEX (window extra bytes are not written), a handle that
/// is no window's ERROR_INVALID_WINDOW_HANDLE; both answer 0.
pub fn window_long(hwnd: isize, index: i32) -> i32 {
    match (styles(hwnd), index) {
        (None, _) => {
            crate::fail(ERROR_INVALID_WINDOW_HANDLE);
            0
        }
        (Some((style, _)), -16) => style as i32,
        (Some((_, ex)), -20) => ex as i32,
        _ => {
            crate::fail(ERROR_INVALID_INDEX);
            0
        }
    }
}

fn me() -> u32 {
    unsafe { crate::process::GetCurrentThreadId() }
}

/// `msg` at the end of the queue of the thread that owns its window.
fn post(s: &mut State, hwnd: isize, message: u32, wparam: usize, lparam: isize) {
    let Some(thread) = s.windows.iter().find(|w| w.hwnd == hwnd).map(|w| w.thread) else { return };
    let time = unsafe { crate::system::GetTickCount64() } as u32;
    s.queues.entry(thread).or_default().push_back(Msg { hwnd, message, wparam, lparam, time, ..Default::default() });
}

/// Two 16-bit values as Windows packs them in a message's parameter (MAKELPARAM).
fn pair(low: i32, high: i32) -> isize {
    ((low as u16 as u32) | ((high as u16 as u32) << 16)) as isize
}

/// Every event X has for the process, turned into the messages of the windows they are for.
/// One thread at a time reads the connection; any thread may be the one.
fn pump() {
    let Ok(dpy) = display() else { return };
    static READER: Mutex<()> = Mutex::new(());
    let _one = READER.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        while XPending(dpy.ptr()) > 0 {
            let mut e = XEvent([0; 24]);
            XNextEvent(dpy.ptr(), &mut e);
            // The fields by their places in Xlib's structures: the type first; then, after the
            // serial, the send flag and the display, the window the event is for.
            let ty = e.0[0] as c_int;
            let words = e.0.as_ptr() as *const u8;
            let int_at = |offset: usize| (words.add(offset) as *const c_int).read();
            let mut s = state();
            // ConfigureNotify names the window in its second window field (the first is the
            // one the event was selected on, the same here); every other event in its first.
            let xid = e.0[4] as c_ulong;
            let Some(i) = s.windows.iter().position(|w| w.xid == xid) else { continue };
            let hwnd = s.windows[i].hwnd;
            match ty {
                KEY_PRESS | KEY_RELEASE => {
                    // XKeyEvent: after the window, root, subwindow and time (longs), then x, y,
                    // x_root, y_root and the state (ints), then the key code.
                    let code = int_at(84) as u32;
                    let sym = XLookupKeysym(&mut e, 0);
                    if let Some(vk) = virtual_key(sym, code) {
                        let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
                        held.retain(|k| k.0 != vk);
                        if ty == KEY_PRESS {
                            held.push((vk, scan_code(code)));
                        }
                    }
                }
                CLIENT_MESSAGE => {
                    // XClientMessageEvent: message_type after the window, then the format, then five longs.
                    if e.0[5] as c_ulong == dpy.wm_protocols && e.0[7] as c_ulong == dpy.wm_delete {
                        post(&mut s, hwnd, WM_CLOSE, 0, 0);
                    }
                }
                CONFIGURE_NOTIFY => {
                    // XConfigureEvent: event, window, then x, y, width, height as ints.
                    let (x, y, w, h) = (int_at(48), int_at(52), int_at(56), int_at(60));
                    let (size, at) = (s.windows[i].size, s.windows[i].at);
                    s.windows[i].size = (w, h);
                    s.windows[i].at = (x, y);
                    if (w, h) != size {
                        post(&mut s, hwnd, WM_SIZE, 0, pair(w, h));
                    }
                    if (x, y) != at {
                        post(&mut s, hwnd, WM_MOVE, 0, pair(x, y));
                    }
                }
                EXPOSE => {
                    // XExposeEvent: x, y, width, height, then how many more follow; one WM_PAINT for the last.
                    if int_at(56) == 0 {
                        post(&mut s, hwnd, WM_PAINT, 0, 0);
                    }
                }
                FOCUS_IN => {
                    post(&mut s, hwnd, WM_ACTIVATEAPP, 1, 0);
                    post(&mut s, hwnd, WM_ACTIVATE, 1, 0);
                    post(&mut s, hwnd, WM_SETFOCUS, 0, 0);
                }
                FOCUS_OUT => {
                    HELD.lock().unwrap_or_else(|e| e.into_inner()).clear();
                    post(&mut s, hwnd, WM_ACTIVATE, 0, 0);
                    post(&mut s, hwnd, WM_KILLFOCUS, 0, 0);
                    post(&mut s, hwnd, WM_ACTIVATEAPP, 0, 0);
                }
                MAP_NOTIFY => s.windows[i].visible = true,
                UNMAP_NOTIFY => s.windows[i].visible = false,
                _ => {}
            }
        }
    }
}

/// The keys held down on the process's windows: (virtual key, scan code), in pressing order.
static HELD: Mutex<Vec<(u8, u32)>> = Mutex::new(Vec::new());

/// The keys held down on the process's windows now (X's events read first): each key's
/// Windows virtual key (the left or right one for Shift, Ctrl and Alt, as GameInput reports
/// them) and its scan code (0xE0xx for an extended key, as MapVirtualKey's VSC_EX form gives
/// it). None while no window of ours has the focus.
pub fn keys_down() -> Vec<(u8, u32)> {
    pump();
    HELD.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Windows' virtual key for an X key: by its symbol in the present layout (as Windows names a
/// letter key by the letter the layout gives it), the top row's digits by place (a layout
/// whose top row types other signs unshifted still has them there, as Windows' VK_0..VK_9).
/// None for a key not in the table (it is not held).
pub fn virtual_key(sym: c_ulong, code: u32) -> Option<u8> {
    let sym = sym as u32;
    Some(match sym {
        0x61..=0x7a => (sym - 0x20) as u8,
        0x41..=0x5a | 0x30..=0x39 => sym as u8,
        _ if (10..=19).contains(&code) => if code == 19 { b'0' } else { b'1' + (code - 10) as u8 },
        0x20 => 0x20,
        0xff08 => 0x08,
        0xff09 | 0xfe20 => 0x09,
        0xff0d | 0xff8d => 0x0D,
        0xff13 => 0x13,
        0xff1b => 0x1B,
        0xff50 => 0x24,
        0xff51 => 0x25,
        0xff52 => 0x26,
        0xff53 => 0x27,
        0xff54 => 0x28,
        0xff55 => 0x21,
        0xff56 => 0x22,
        0xff57 => 0x23,
        0xff63 => 0x2D,
        0xffff => 0x2E,
        0xffb0..=0xffb9 => (0x60 + sym - 0xffb0) as u8,
        0xffaa => 0x6A,
        0xffab => 0x6B,
        0xffad => 0x6D,
        0xffae => 0x6E,
        0xffaf => 0x6F,
        0xffbe..=0xffc9 => (0x70 + sym - 0xffbe) as u8,
        0xffe1 => 0xA0,
        0xffe2 => 0xA1,
        0xffe3 => 0xA2,
        0xffe4 => 0xA3,
        0xffe9 => 0xA4,
        0xffea | 0xfe03 => 0xA5,
        0xffe5 => 0x14,
        0x3b => 0xBA,
        0x3d => 0xBB,
        0x2c => 0xBC,
        0x2d => 0xBD,
        0x2e => 0xBE,
        0x2f => 0xBF,
        0x60 => 0xC0,
        0x5b => 0xDB,
        0x5c => 0xDC,
        0x5d => 0xDD,
        0x27 => 0xDE,
        _ => return None,
    })
}

/// The scan code of an X key code (X's evdev codes are the Linux input codes plus 8, which for
/// the main block are the PC's set-1 scan codes); the keys that send 0xE0 first on a PC
/// keyboard (arrows, the editing block, right Ctrl and Alt, the keypad's Enter and slash) as
/// 0xE0xx, as MapVirtualKey's VSC_EX form gives them.
pub fn scan_code(code: u32) -> u32 {
    match code.wrapping_sub(8) {
        96 => 0xE01C, // keypad Enter
        97 => 0xE01D, // right Ctrl
        98 => 0xE035, // keypad slash
        100 => 0xE038, // right Alt
        102 => 0xE047, // Home
        103 => 0xE048, // Up
        104 => 0xE049, // Page Up
        105 => 0xE04B, // Left
        106 => 0xE04D, // Right
        107 => 0xE04F, // End
        108 => 0xE050, // Down
        109 => 0xE051, // Page Down
        110 => 0xE052, // Insert
        111 => 0xE053, // Delete
        c if c < 0x59 => c,
        _ => 0,
    }
}

/// The scan code of a virtual key as a PC keyboard (US) sends it (MapVirtualKey's VK_TO_VSC_EX):
/// for keys the input layer presses itself (scripted keys), which no X key code comes with. 0
/// for a key not in the table.
pub fn scan_code_of(vk: u8) -> u32 {
    const LETTERS: [u32; 26] = [0x1E, 0x30, 0x2E, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18, 0x19, 0x10, 0x13, 0x1F, 0x14, 0x16, 0x2F, 0x11, 0x2D, 0x15, 0x2C];
    match vk {
        b'A'..=b'Z' => LETTERS[(vk - b'A') as usize],
        b'1'..=b'9' => 2 + (vk - b'1') as u32,
        b'0' => 0x0B,
        0x08 => 0x0E,
        0x09 => 0x0F,
        0x0D => 0x1C,
        0x1B => 0x01,
        0x20 => 0x39,
        0x14 => 0x3A,
        0x21 => 0xE049,
        0x22 => 0xE051,
        0x23 => 0xE04F,
        0x24 => 0xE047,
        0x25 => 0xE04B,
        0x26 => 0xE048,
        0x27 => 0xE04D,
        0x28 => 0xE050,
        0x2D => 0xE052,
        0x2E => 0xE053,
        0x70..=0x79 => 0x3B + (vk - 0x70) as u32,
        0x7A => 0x57,
        0x7B => 0x58,
        0xA0 => 0x2A,
        0xA1 => 0x36,
        0xA2 => 0x1D,
        0xA3 => 0xE01D,
        0xA4 => 0x38,
        0xA5 => 0xE038,
        _ => 0,
    }
}

/// A class registered under `name`, to be found again by name or by the atom given back.
/// 0 with ERROR_CLASS_ALREADY_EXISTS for a name already registered, 0 with
/// ERROR_INVALID_PARAMETER for no name or no procedure.
fn register(name: String, proc: Called) -> u16 {
    if name.is_empty() || matches!(proc, Called::Windows(0) | Called::Native(0)) {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    let mut s = state();
    let name = name.to_lowercase();
    if s.classes.iter().any(|c| c.name == name) {
        crate::fail(ERROR_CLASS_ALREADY_EXISTS);
        return 0;
    }
    let atom = s.next_atom;
    s.next_atom += 1;
    s.classes.push(Class { name, atom, proc });
    atom
}

/// A class registered by the runtime's own code, whose procedure is in this system's calling
/// convention: otherwise as RegisterClassW (0 and the last error for a name registered already).
pub fn register_native(name: &str, proc: NativeProc) -> u16 {
    register(name.to_string(), Called::Native(proc as usize))
}

/// A class's name as a caller gives it: a string, or an atom in the pointer's low word.
enum ClassName {
    Name(String),
    Atom(u16),
}

/// WNDCLASSW and WNDCLASSA: the procedure at offset 8, the name at offset 64.
unsafe fn class_fields(c: *const u8, base: usize) -> (usize, usize) {
    unsafe { ((c.add(base + 8) as *const usize).read_unaligned(), (c.add(base + 64) as *const usize).read_unaligned()) }
}

/// RegisterClassW: the class's procedure under its name. The style, the icon, the cursor, the
/// background brush, the menu and the extra bytes are not used (none is written here).
#[no_mangle]
pub unsafe extern "win64" fn RegisterClassW(class: *const u8) -> u16 {
    if class.is_null() {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    let (proc, name) = unsafe { class_fields(class, 0) };
    register(unsafe { crate::wide(name as *const u16) }, Called::Windows(proc))
}
/// RegisterClassExW: as RegisterClassW (WNDCLASSEXW is WNDCLASSW after a size, with a small
/// icon at its end); a size that is not the structure's is ERROR_INVALID_PARAMETER.
#[no_mangle]
pub unsafe extern "win64" fn RegisterClassExW(class: *const u8) -> u16 {
    if class.is_null() || unsafe { (class as *const u32).read_unaligned() } != 80 {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    // WNDCLASSEX: the size and the style, then WNDCLASS's fields from the procedure on, at the same places.
    let (proc, name) = unsafe { class_fields(class, 0) };
    register(unsafe { crate::wide(name as *const u16) }, Called::Windows(proc))
}
/// RegisterClassExA: as RegisterClassExW, the name a byte string.
#[no_mangle]
pub unsafe extern "win64" fn RegisterClassExA(class: *const u8) -> u16 {
    if class.is_null() || unsafe { (class as *const u32).read_unaligned() } != 80 {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    let (proc, name) = unsafe { class_fields(class, 0) };
    register(unsafe { crate::narrow(name as *const u8) }, Called::Windows(proc))
}

/// One message sent to a window: its procedure called now, on this thread. 0 for no window.
unsafe fn send(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> isize {
    let proc = state().windows.iter().find(|w| w.hwnd == hwnd).map(|w| w.proc);
    match proc {
        Some(Called::Windows(p)) => unsafe { std::mem::transmute::<usize, Proc>(p)(hwnd, message, wparam, lparam) },
        Some(Called::Native(p)) => unsafe { std::mem::transmute::<usize, NativeProc>(p)(hwnd, message, wparam, lparam) },
        None => 0,
    }
}

/// CreateWindowEx's work. `name` and `class_text` are the caller's own strings (bytes or
/// UTF-16), handed on to the procedure in the CREATESTRUCT as they came.
unsafe fn create(ex_style: u32, class: ClassName, class_text: *const c_void, title: String, name: *const c_void, style: u32, x: i32, y: i32, w: i32, h: i32, parent: isize, menu: usize, instance: usize, params: usize) -> isize {
    let proc = {
        let s = state();
        match &class {
            ClassName::Name(n) => s.classes.iter().find(|c| c.name == n.to_lowercase()),
            ClassName::Atom(a) => s.classes.iter().find(|c| c.atom == *a),
        }
        .map(|c| c.proc)
    };
    let Some(proc) = proc else {
        crate::fail(ERROR_CLASS_DOES_NOT_EXIST);
        return 0;
    };
    if style & WS_CHILD != 0 || parent != 0 {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| eprintln!("win: CreateWindowEx of a child or owned window is not written for Linux yet: no window is made"));
        crate::fail(ERROR_CALL_NOT_IMPLEMENTED);
        return 0;
    }
    let dpy = match display() {
        Ok(d) => d,
        Err(why) => {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| eprintln!("win: CreateWindowEx makes no window: {why}"));
            crate::fail(ERROR_REQUIRES_INTERACTIVE_WINDOWSTATION);
            return 0;
        }
    };
    let (w, h) = (if w == CW_USEDEFAULT || w <= 0 { DEFAULT_SIZE.0 } else { w }, if h == CW_USEDEFAULT || h <= 0 { DEFAULT_SIZE.1 } else { h });
    let (x, y) = (if x == CW_USEDEFAULT { 0 } else { x }, if y == CW_USEDEFAULT { 0 } else { y });
    let (xid, hwnd) = unsafe {
        let d = dpy.ptr();
        let xid = XCreateSimpleWindow(d, dpy.root, x, y, w as c_uint, h as c_uint, 0, 0, XBlackPixel(d, dpy.screen));
        // The title for old and new window managers: Latin-1 bytes, and UTF-8.
        let c_title = std::ffi::CString::new(title.replace('\0', "")).unwrap_or_default();
        XStoreName(d, xid, c_title.as_ptr());
        XChangeProperty(d, xid, dpy.net_wm_name, dpy.utf8_string, 8, 0, c_title.as_bytes().as_ptr(), c_title.as_bytes().len() as c_int);
        // ONYX_DESKTOP=<n>: the window is made on the window manager's n-th desktop (from 1)
        // and takes no focus when shown, so a run does not come up over what the person at
        // the screen is doing (EWMH: _NET_WM_DESKTOP, and a _NET_WM_USER_TIME of 0).
        if let Some(n) = std::env::var("ONYX_DESKTOP").ok().and_then(|v| v.parse::<c_ulong>().ok()).filter(|n| *n >= 1) {
            const XA_CARDINAL: c_ulong = 6;
            let (desktop, never): ([c_ulong; 1], [c_ulong; 1]) = ([n - 1], [0]);
            XChangeProperty(d, xid, XInternAtom(d, c"_NET_WM_DESKTOP".as_ptr(), 0), XA_CARDINAL, 32, 0, desktop.as_ptr() as *const u8, 1);
            XChangeProperty(d, xid, XInternAtom(d, c"_NET_WM_USER_TIME".as_ptr(), 0), XA_CARDINAL, 32, 0, never.as_ptr() as *const u8, 1);
        }
        // The close button asks us (a WM_CLOSE message) instead of cutting the connection.
        let mut protocols = [dpy.wm_delete];
        XSetWMProtocols(d, xid, protocols.as_mut_ptr(), 1);
        XSelectInput(d, xid, KEY_PRESS_MASK | KEY_RELEASE_MASK | EXPOSURE_MASK | STRUCTURE_NOTIFY_MASK | FOCUS_CHANGE_MASK);
        XFlush(d);
        let mut s = state();
        let hwnd = s.next_hwnd;
        s.next_hwnd += 2;
        s.windows.push(Window { hwnd, xid, proc, style: style & !WS_VISIBLE, ex_style, thread: me(), visible: false, size: (w, h), at: (x, y) });
        (xid, hwnd)
    };
    let _ = xid;
    // The two messages every window gets while it is made; either may refuse it.
    let cs = CreateStruct { params, instance, menu, parent, cy: h, cx: w, y, x, style: style as i32, name, class: class_text, ex_style };
    let made = unsafe { send(hwnd, WM_NCCREATE, 0, &cs as *const CreateStruct as isize) != 0 && send(hwnd, WM_CREATE, 0, &cs as *const CreateStruct as isize) != -1 };
    if !made {
        unsafe { destroy(hwnd, false) };
        return 0;
    }
    if style & WS_VISIBLE != 0 {
        unsafe { ShowWindow(hwnd, 5) };
    }
    hwnd
}

/// A class name argument: below 64 KiB it is an atom.
unsafe fn class_arg(class: usize, wide: bool) -> ClassName {
    if class < 0x1_0000 {
        ClassName::Atom(class as u16)
    } else if wide {
        ClassName::Name(unsafe { crate::wide(class as *const u16) })
    } else {
        ClassName::Name(unsafe { crate::narrow(class as *const u8) })
    }
}

/// CreateWindowExW: a top-level window of a registered class (the module's text says what a
/// window is here, what its procedure is sent while it is made, and what is not written).
/// Null with ERROR_CLASS_DOES_NOT_EXIST for a class not registered, with
/// ERROR_REQUIRES_INTERACTIVE_WINDOWSTATION when there is no display, with
/// ERROR_CALL_NOT_IMPLEMENTED for a child or owned window; null too when the procedure
/// refuses WM_NCCREATE or WM_CREATE (the window is destroyed again).
#[no_mangle]
pub unsafe extern "win64" fn CreateWindowExW(ex_style: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: isize, menu: usize, instance: usize, params: usize) -> isize {
    unsafe { create(ex_style, class_arg(class as usize, true), class as *const c_void, crate::wide(title), title as *const c_void, style, x, y, w, h, parent, menu, instance, params) }
}
/// CreateWindowExA: as CreateWindowExW, the class and the title byte strings.
#[no_mangle]
pub unsafe extern "win64" fn CreateWindowExA(ex_style: u32, class: *const u8, title: *const u8, style: u32, x: i32, y: i32, w: i32, h: i32, parent: isize, menu: usize, instance: usize, params: usize) -> isize {
    unsafe { create(ex_style, class_arg(class as usize, false), class as *const c_void, crate::narrow(title), title as *const c_void, style, x, y, w, h, parent, menu, instance, params) }
}

/// The end of a window: its procedure told when `tell` (WM_DESTROY, WM_NCDESTROY), its X
/// window destroyed, its queued messages dropped.
unsafe fn destroy(hwnd: isize, tell: bool) -> bool {
    if !state().windows.iter().any(|w| w.hwnd == hwnd) {
        return false;
    }
    if tell {
        unsafe {
            send(hwnd, WM_DESTROY, 0, 0);
            send(hwnd, WM_NCDESTROY, 0, 0);
        }
    }
    let mut s = state();
    let Some(i) = s.windows.iter().position(|w| w.hwnd == hwnd) else { return false };
    let w = s.windows.remove(i);
    if let Some(q) = s.queues.get_mut(&w.thread) {
        q.retain(|m| m.hwnd != hwnd);
    }
    drop(s);
    if let Ok(dpy) = display() {
        unsafe {
            XDestroyWindow(dpy.ptr(), w.xid);
            XFlush(dpy.ptr());
        }
    }
    true
}

/// DestroyWindow: by the thread that made the window (any other is refused, as on Windows).
/// Its procedure is sent WM_DESTROY and WM_NCDESTROY, then the window is gone.
#[no_mangle]
pub unsafe extern "win64" fn DestroyWindow(hwnd: isize) -> i32 {
    let owner = state().windows.iter().find(|w| w.hwnd == hwnd).map(|w| w.thread);
    match owner {
        None => {
            crate::fail(ERROR_INVALID_WINDOW_HANDLE);
            0
        }
        Some(t) if t != me() => {
            crate::fail(crate::ERROR_ACCESS_DENIED);
            0
        }
        Some(_) => i32::from(unsafe { destroy(hwnd, true) }),
    }
}

/// ShowWindow: the window shown (any command but SW_HIDE) or hidden (SW_HIDE, 0); the answer
/// is whether it was visible before. Its procedure is sent WM_SHOWWINDOW when that changes.
/// Minimised and maximised states are not written: their commands show the window as it is.
#[no_mangle]
pub unsafe extern "win64" fn ShowWindow(hwnd: isize, command: i32) -> i32 {
    let show = command != 0;
    let (xid, was) = {
        let mut s = state();
        let Some(w) = s.windows.iter_mut().find(|w| w.hwnd == hwnd) else {
            crate::fail(ERROR_INVALID_WINDOW_HANDLE);
            return 0;
        };
        let was = w.visible;
        w.visible = show;
        (w.xid, was)
    };
    if was != show {
        unsafe { send(hwnd, WM_SHOWWINDOW, show as usize, 0) };
        if let Ok(dpy) = display() {
            unsafe {
                if show { XMapWindow(dpy.ptr(), xid) } else { XUnmapWindow(dpy.ptr(), xid) };
                XFlush(dpy.ptr());
            }
        }
    }
    was as i32
}

/// SetWindowPos: the window moved (unless SWP_NOMOVE), resized (unless SWP_NOSIZE), shown
/// (SWP_SHOWWINDOW) or hidden (SWP_HIDEWINDOW). The size is the window's own area's, as at its
/// creation. The Z order (`after`) is not written: the window manager keeps its own.
#[no_mangle]
pub unsafe extern "win64" fn SetWindowPos(hwnd: isize, _after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32 {
    const SWP_NOSIZE: u32 = 1;
    const SWP_NOMOVE: u32 = 2;
    const SWP_SHOWWINDOW: u32 = 0x40;
    const SWP_HIDEWINDOW: u32 = 0x80;
    let Some(xid) = state().windows.iter().find(|w| w.hwnd == hwnd).map(|w| w.xid) else {
        crate::fail(ERROR_INVALID_WINDOW_HANDLE);
        return 0;
    };
    if let Ok(dpy) = display() {
        unsafe {
            if flags & SWP_NOMOVE == 0 {
                XMoveWindow(dpy.ptr(), xid, x, y);
            }
            if flags & SWP_NOSIZE == 0 && cx > 0 && cy > 0 {
                XResizeWindow(dpy.ptr(), xid, cx as c_uint, cy as c_uint);
            }
            XFlush(dpy.ptr());
        }
    }
    if flags & SWP_SHOWWINDOW != 0 {
        unsafe { ShowWindow(hwnd, 5) };
    } else if flags & SWP_HIDEWINDOW != 0 {
        unsafe { ShowWindow(hwnd, 0) };
    }
    1
}

/// PeekMessage's work: X's events are read, then the first message of this thread's queue
/// that is for `hwnd` (0: any of the thread's windows) and within `min..=max` (both 0: any) is
/// copied to `msg`, and taken off the queue when `flags` has PM_REMOVE (1).
unsafe fn peek(msg: *mut Msg, hwnd: isize, min: u32, max: u32, flags: u32) -> i32 {
    pump();
    let mut s = state();
    let Some(q) = s.queues.get_mut(&me()) else { return 0 };
    let fits = |m: &Msg| (hwnd == 0 || m.hwnd == hwnd) && ((min == 0 && max == 0) || (min..=max).contains(&m.message));
    let Some(i) = q.iter().position(fits) else { return 0 };
    let m = if flags & 1 != 0 { q.remove(i).unwrap() } else { q[i] };
    if !msg.is_null() {
        unsafe { msg.write_unaligned(m) };
    }
    1
}
/// PeekMessageW: the next message of the calling thread's windows, without waiting.
#[no_mangle]
pub unsafe extern "win64" fn PeekMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32, flags: u32) -> i32 {
    unsafe { peek(msg, hwnd, min, max, flags) }
}
/// PeekMessageA: as PeekMessageW (no message made here carries text).
#[no_mangle]
pub unsafe extern "win64" fn PeekMessageA(msg: *mut Msg, hwnd: isize, min: u32, max: u32, flags: u32) -> i32 {
    unsafe { peek(msg, hwnd, min, max, flags) }
}

/// DispatchMessageW: the message given to its window's procedure; the answer is the
/// procedure's. 0 for a message with no window, or whose window is gone.
#[no_mangle]
pub unsafe extern "win64" fn DispatchMessageW(msg: *const Msg) -> isize {
    if msg.is_null() {
        return 0;
    }
    let m = unsafe { msg.read_unaligned() };
    unsafe { send(m.hwnd, m.message, m.wparam, m.lparam) }
}
/// DispatchMessageA: as DispatchMessageW.
#[no_mangle]
pub unsafe extern "win64" fn DispatchMessageA(msg: *const Msg) -> isize {
    unsafe { DispatchMessageW(msg) }
}

/// TranslateMessage: a key message turned into a character message. No key message is made
/// here yet (keyboard input is not written), so there is never one to translate: FALSE, which
/// is Windows' answer for a message that is no key's.
#[no_mangle]
pub unsafe extern "win64" fn TranslateMessage(_msg: *const Msg) -> i32 {
    0
}

/// DefWindowProcW: what Windows does with a message a procedure leaves to it, for the messages
/// made here: WM_NCCREATE is accepted (1), WM_CLOSE destroys the window, and every other is
/// answered 0 with nothing done (WM_PAINT included: nothing here draws a window's background).
#[no_mangle]
pub unsafe extern "win64" fn DefWindowProcW(hwnd: isize, message: u32, _wparam: usize, _lparam: isize) -> isize {
    match message {
        WM_NCCREATE => 1,
        WM_CLOSE => {
            unsafe { DestroyWindow(hwnd) };
            0
        }
        _ => 0,
    }
}
/// DefWindowProcA: as DefWindowProcW.
#[no_mangle]
pub unsafe extern "win64" fn DefWindowProcA(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> isize {
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// GetClientRect: (0, 0, width, height) of the window's own area, as X last said it.
#[no_mangle]
pub unsafe extern "win64" fn GetClientRect(hwnd: isize, rect: *mut [i32; 4]) -> i32 {
    match client_size(hwnd) {
        Some((w, h)) if !rect.is_null() => {
            unsafe { rect.write_unaligned([0, 0, w, h]) };
            1
        }
        _ => {
            crate::fail(ERROR_INVALID_WINDOW_HANDLE);
            0
        }
    }
}

/// IsWindowVisible: whether the window is shown (ShowWindow's word, and X's when it maps or
/// unmaps the window).
#[no_mangle]
pub unsafe extern "win64" fn IsWindowVisible(hwnd: isize) -> i32 {
    pump();
    state().windows.iter().any(|w| w.hwnd == hwnd && w.visible) as i32
}

/// GetWindowThreadProcessId: the thread that made the window, and this process (every window
/// here is this process's own); 0 for a handle that is no window's.
#[no_mangle]
pub unsafe extern "win64" fn GetWindowThreadProcessId(hwnd: isize, process: *mut u32) -> u32 {
    let Some(thread) = state().windows.iter().find(|w| w.hwnd == hwnd).map(|w| w.thread) else {
        crate::fail(ERROR_INVALID_WINDOW_HANDLE);
        return 0;
    };
    if !process.is_null() {
        unsafe { process.write_unaligned(crate::process::GetCurrentProcessId()) };
    }
    thread
}

/// EnumWindows: each top-level window given to `f` until it answers FALSE. The windows are
/// this process's own: another program's windows are not seen through X here.
#[no_mangle]
pub unsafe extern "win64" fn EnumWindows(f: Option<unsafe extern "win64" fn(isize, isize) -> i32>, param: isize) -> i32 {
    let Some(f) = f else {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    };
    let all: Vec<isize> = state().windows.iter().map(|w| w.hwnd).collect();
    for hwnd in all {
        if unsafe { f(hwnd, param) } == 0 {
            break;
        }
    }
    1
}

/// SystemParametersInfoW, for the one action written: SPI_GETWORKAREA (0x30), the part of the
/// screen windows may cover, as a RECT at `out`. It is the window manager's own figure for the
/// current desktop (the root window's _NET_WORKAREA) where it gives one, else the whole
/// screen. FALSE with ERROR_REQUIRES_INTERACTIVE_WINDOWSTATION when there is no display, and
/// FALSE with ERROR_CALL_NOT_IMPLEMENTED for any other action (none is written; the first such
/// call names its action).
#[no_mangle]
pub unsafe extern "win64" fn SystemParametersInfoW(action: u32, _n: u32, out: *mut [i32; 4], _flags: u32) -> i32 {
    const SPI_GETWORKAREA: u32 = 0x30;
    if action != SPI_GETWORKAREA {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| eprintln!("win: SystemParametersInfoW action {action:#x} is not written for Linux yet: answered FALSE"));
        crate::fail(ERROR_CALL_NOT_IMPLEMENTED);
        return 0;
    }
    let Ok(dpy) = display() else {
        crate::fail(ERROR_REQUIRES_INTERACTIVE_WINDOWSTATION);
        return 0;
    };
    if out.is_null() {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    unsafe {
        let d = dpy.ptr();
        let mut area = [0, 0, XDisplayWidth(d, dpy.screen), XDisplayHeight(d, dpy.screen)];
        let (mut ty, mut format, mut n, mut left, mut data) = (0 as c_ulong, 0 as c_int, 0 as c_ulong, 0 as c_ulong, std::ptr::null_mut::<u8>());
        // The property is a list of (x, y, width, height), one per desktop; format 32 comes as longs.
        if XGetWindowProperty(d, dpy.root, dpy.net_workarea, 0, 4, 0, XA_CARDINAL, &mut ty, &mut format, &mut n, &mut left, &mut data) == 0 && !data.is_null() {
            if ty == XA_CARDINAL && format == 32 && n >= 4 {
                let v = std::slice::from_raw_parts(data as *const c_long, 4);
                if v[2] > 0 && v[3] > 0 {
                    area = [v[0] as i32, v[1] as i32, (v[0] + v[2]) as i32, (v[1] + v[3]) as i32];
                }
            }
            XFree(data as *mut c_void);
        }
        out.write_unaligned(area);
    }
    1
}

/// What X has been told is done (the tests wait on this before they read a window's state).
#[cfg(test)]
fn settle() {
    if let Ok(dpy) = display() {
        unsafe { XSync(dpy.ptr(), 0) };
    }
    pump();
}

/// DWM_E_COMPOSITIONDISABLED: Windows' answer where no desktop compositor runs.
const DWM_E_COMPOSITIONDISABLED: i32 = 0x8026_3001u32 as i32;

/// DwmGetCompositionTimingInfo: the desktop compositor's timing (its refresh period, its last
/// vertical blank, the frames it composed). A Windows window here is an X11 window, and X11 has
/// no compositor that gives such timing to a client: the answer is Windows' own where no
/// compositor runs, DWM_E_COMPOSITIONDISABLED, and the caller's record is left as it was.
#[no_mangle]
pub unsafe extern "win64" fn DwmGetCompositionTimingInfo(_hwnd: isize, _info: *mut u8) -> i32 {
    DWM_E_COMPOSITIONDISABLED
}

/// The functions written here, by their Windows names (`modules::written`).
pub(crate) fn written() -> Vec<(&'static str, usize)> {
    vec![
        ("RegisterClassW", RegisterClassW as *const () as usize),
        ("RegisterClassExW", RegisterClassExW as *const () as usize),
        ("RegisterClassExA", RegisterClassExA as *const () as usize),
        ("CreateWindowExW", CreateWindowExW as *const () as usize),
        ("CreateWindowExA", CreateWindowExA as *const () as usize),
        ("DestroyWindow", DestroyWindow as *const () as usize),
        ("ShowWindow", ShowWindow as *const () as usize),
        ("SetWindowPos", SetWindowPos as *const () as usize),
        ("PeekMessageW", PeekMessageW as *const () as usize),
        ("PeekMessageA", PeekMessageA as *const () as usize),
        ("DispatchMessageW", DispatchMessageW as *const () as usize),
        ("DispatchMessageA", DispatchMessageA as *const () as usize),
        ("TranslateMessage", TranslateMessage as *const () as usize),
        ("DefWindowProcW", DefWindowProcW as *const () as usize),
        ("DefWindowProcA", DefWindowProcA as *const () as usize),
        ("GetClientRect", GetClientRect as *const () as usize),
        ("IsWindowVisible", IsWindowVisible as *const () as usize),
        ("GetWindowThreadProcessId", GetWindowThreadProcessId as *const () as usize),
        ("EnumWindows", EnumWindows as *const () as usize),
        ("SystemParametersInfoW", SystemParametersInfoW as *const () as usize),
        ("DwmGetCompositionTimingInfo", DwmGetCompositionTimingInfo as *const () as usize),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

    #[test]
    fn no_compositor_gives_its_timing() {
        let mut info = [7u8; 300];
        assert_eq!(unsafe { DwmGetCompositionTimingInfo(0, info.as_mut_ptr()) }, DWM_E_COMPOSITIONDISABLED);
        assert!(info.iter().all(|&b| b == 7), "the record is left as it was");
    }

    /// A WNDCLASSEXA for `name` with `proc`, as a program fills one.
    fn class_ex(name: &std::ffi::CStr, proc: Proc) -> [u8; 80] {
        let mut c = [0u8; 80];
        c[..4].copy_from_slice(&80u32.to_le_bytes());
        c[8..16].copy_from_slice(&(proc as usize).to_le_bytes());
        c[64..72].copy_from_slice(&(name.as_ptr() as usize).to_le_bytes());
        c
    }

    #[test]
    fn a_class_is_registered_once_and_a_window_needs_its_class() {
        unsafe extern "win64" fn proc(h: isize, m: u32, w: usize, l: isize) -> isize {
            unsafe { DefWindowProcA(h, m, w, l) }
        }
        unsafe {
            let c = class_ex(c"win-test-class-once", proc);
            let atom = RegisterClassExA(c.as_ptr());
            assert!(atom >= 0xC000, "an atom is given");
            assert_eq!(RegisterClassExA(c.as_ptr()), 0, "a name is registered once");
            assert_eq!(crate::process::GetLastError(), ERROR_CLASS_ALREADY_EXISTS);
            let mut short = c;
            short[0] = 72;
            assert_eq!((RegisterClassExA(short.as_ptr()), crate::process::GetLastError()), (0, crate::ERROR_INVALID_PARAMETER), "a structure of another size");
            assert_eq!(CreateWindowExA(0, c"win-test-no-such-class".as_ptr() as _, c"x".as_ptr() as _, 0, 0, 0, 64, 64, 0, 0, 0, 0), 0);
            assert_eq!(crate::process::GetLastError(), ERROR_CLASS_DOES_NOT_EXIST);
            // Calls on a handle that is no window's answer as Windows does.
            assert_eq!((ShowWindow(0x7777, 5), crate::process::GetLastError()), (0, ERROR_INVALID_WINDOW_HANDLE));
            assert_eq!(IsWindowVisible(0x7777), 0);
            assert_eq!(DestroyWindow(0x7777), 0);
            assert_eq!(window_long(0x7777, -16), 0);
            assert_eq!(TranslateMessage(std::ptr::null()), 0, "no key message exists to translate");
            let mut m = Msg::default();
            assert_eq!(PeekMessageA(&mut m, 0, 0, 0, 1), 0, "a thread with no window has no message");
        }
    }

    /// X's keys as Windows names them: letters by the layout's letter, the top row's digits by
    /// place, the left and right modifiers apart; scan codes as a PC keyboard sends them.
    #[test]
    fn x_keys_are_windows_virtual_keys_and_scan_codes() {
        assert_eq!(virtual_key(0x61, 38), Some(b'A'), "a");
        assert_eq!(virtual_key(0x51, 24), Some(b'Q'), "Q");
        assert_eq!(virtual_key(0x26, 10), Some(b'1'), "a top-row key typing & unshifted (AZERTY) is VK_1");
        assert_eq!(virtual_key(0xe0, 19), Some(b'0'));
        assert_eq!([0xff0d, 0xff1b, 0xff09, 0xff08, 0xff52, 0xffe1, 0xffe4, 0xffbe].map(|k| virtual_key(k, 0)), [0x0D, 0x1B, 0x09, 0x08, 0x26, 0xA0, 0xA3, 0x70].map(Some));
        assert_eq!(virtual_key(0x1008_ff11, 122), None, "a key not in the table is not held");
        assert_eq!((scan_code(9), scan_code(36), scan_code(111), scan_code(113)), (0x01, 0x1C, 0xE048, 0xE04B), "Esc, Enter, Up, Left (evdev + 8)");
        assert_eq!((scan_code_of(b'A'), scan_code_of(0x0D), scan_code_of(0x26), scan_code_of(b'0')), (0x1E, 0x1C, 0xE048, 0x0B));
    }

    /// A key pressed on a window of ours is held, by virtual key and scan code, until it is
    /// released, and losing the focus lets every key go: real X events, sent to the window.
    #[test]
    fn keys_pressed_on_a_window_are_held_until_released_or_the_focus_goes() {
        unsafe extern "win64" fn proc(h: isize, m: u32, w: usize, l: isize) -> isize {
            unsafe { DefWindowProcA(h, m, w, l) }
        }
        if let Err(why) = display_available() {
            println!("skipped: no window can be made here ({why})");
            return;
        }
        unsafe {
            let c = class_ex(c"win-test-class-keys", proc);
            assert_ne!(RegisterClassExA(c.as_ptr()), 0);
            let hwnd = CreateWindowExA(0, c"win-test-class-keys".as_ptr() as _, c"win test keys".as_ptr() as _, 0, 0, 0, 64, 64, 0, 0, 0, 0);
            assert_ne!(hwnd, 0);
            let (d, xid) = x11_of(hwnd).unwrap();
            // An X event for the window: a key's (XKeyEvent) or a focus change's (XFocusChangeEvent).
            let send = |ty: c_int, code: u8| {
                let mut e = XEvent([0; 24]);
                e.0[0] = ty as c_long;
                e.0[3] = d as c_long;
                e.0[4] = xid as c_long;
                let w = e.0.as_mut_ptr() as *mut u8;
                if ty == KEY_PRESS || ty == KEY_RELEASE {
                    e.0[5] = display().unwrap().root as c_long;
                    (w.add(84) as *mut c_int).write(code as c_int);
                    (w.add(88) as *mut c_int).write(1);
                }
                let mask = if ty == FOCUS_OUT { FOCUS_CHANGE_MASK } else if ty == KEY_PRESS { KEY_PRESS_MASK } else { KEY_RELEASE_MASK };
                assert_ne!(XSendEvent(d, xid, 0, mask, &mut e), 0);
                XSync(d, 0);
            };
            let (a, up) = (XKeysymToKeycode(d, 0x61), XKeysymToKeycode(d, 0xff52));
            assert!(a != 0 && up != 0, "the server's keyboard has a and Up");
            let held = || {
                let t = std::time::Instant::now();
                loop {
                    let k = keys_down();
                    if t.elapsed() > std::time::Duration::from_millis(200) {
                        return k;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            };
            send(KEY_PRESS, a);
            send(KEY_PRESS, up);
            assert_eq!(held(), [(b'A', scan_code(a as u32)), (0x26, 0xE048)]);
            send(KEY_RELEASE, a);
            assert_eq!(held(), [(0x26, 0xE048)], "a is let go, Up still held");
            send(FOCUS_OUT, 0);
            assert_eq!(held(), [], "the focus gone, no key is held");
            DestroyWindow(hwnd);
        }
    }

    #[test]
    fn a_window_is_made_shown_asked_and_closed_or_refused_without_a_display() {
        static CREATED_WITH: AtomicIsize = AtomicIsize::new(0);
        static SEEN: Mutex<Vec<u32>> = Mutex::new(Vec::new());
        static SIZE: AtomicU32 = AtomicU32::new(0);
        unsafe extern "win64" fn proc(h: isize, m: u32, w: usize, l: isize) -> isize {
            SEEN.lock().unwrap().push(m);
            if m == WM_CREATE {
                let cs = unsafe { &*(l as *const CreateStruct) };
                CREATED_WITH.store(cs.params as isize, Ordering::Relaxed);
                assert_eq!((cs.cx, cs.cy), (320, 200));
                assert_eq!(unsafe { crate::narrow(cs.name as *const u8) }, "win test window");
            }
            if m == WM_SIZE {
                SIZE.store(l as u32, Ordering::Relaxed);
            }
            unsafe { DefWindowProcA(h, m, w, l) }
        }
        unsafe {
            let c = class_ex(c"win-test-class-window", proc);
            assert_ne!(RegisterClassExA(c.as_ptr()), 0);
            let hwnd = CreateWindowExA(0, c"WIN-TEST-CLASS-WINDOW".as_ptr() as _, c"win test window".as_ptr() as _, 0x00CF_0000, CW_USEDEFAULT, CW_USEDEFAULT, 320, 200, 0, 0, 0, 0x1234);
            if let Err(why) = display_available() {
                // No display: no window, and Windows' word for a process with no desktop.
                assert_eq!((hwnd, crate::process::GetLastError()), (0, ERROR_REQUIRES_INTERACTIVE_WINDOWSTATION));
                let mut area = [0; 4];
                assert_eq!(SystemParametersInfoW(0x30, 0, &mut area, 0), 0);
                println!("skipped: no window can be made here ({why})");
                return;
            }
            assert_ne!(hwnd, 0, "a window on the display");
            assert_eq!(CREATED_WITH.load(Ordering::Relaxed), 0x1234, "the creation parameter reached WM_CREATE");
            assert_eq!(SEEN.lock().unwrap()[..2], [WM_NCCREATE, WM_CREATE]);
            // What is asked of it: its thread, its styles, its size, its X window.
            let mut pid = 0;
            assert_eq!(GetWindowThreadProcessId(hwnd, &mut pid), me());
            assert_eq!(pid, crate::process::GetCurrentProcessId());
            assert_eq!(thread_windows(me()), [hwnd]);
            assert_eq!(window_long(hwnd, -16) as u32, 0x00CF_0000);
            assert_eq!((window_long(hwnd, -4), crate::process::GetLastError()), (0, ERROR_INVALID_INDEX), "window extra values are not written");
            let mut r = [9; 4];
            assert_eq!(GetClientRect(hwnd, &mut r), 1);
            assert_eq!(r, [0, 0, 320, 200]);
            assert!(x11_of(hwnd).is_some_and(|(d, x)| !d.is_null() && x != 0));
            extern "win64" fn find(h: isize, out: isize) -> i32 {
                unsafe { (*(out as *mut Vec<isize>)).push(h) };
                1
            }
            let mut all = Vec::<isize>::new();
            assert_eq!(EnumWindows(Some(std::mem::transmute::<extern "win64" fn(isize, isize) -> i32, unsafe extern "win64" fn(isize, isize) -> i32>(find)), &mut all as *mut _ as isize), 1);
            assert!(all.contains(&hwnd));
            // Shown, then hidden: the answer is what it was before, and the procedure is told.
            assert_eq!(IsWindowVisible(hwnd), 0);
            assert_eq!(ShowWindow(hwnd, 5), 0);
            assert_eq!(ShowWindow(hwnd, 5), 1);
            assert!(SEEN.lock().unwrap().contains(&WM_SHOWWINDOW));
            settle();
            assert_eq!(IsWindowVisible(hwnd), 1);
            // The work area is a rectangle of the screen.
            let mut area = [0; 4];
            assert_eq!(SystemParametersInfoW(0x30, 0, &mut area, 0), 1);
            assert!(area[2] > area[0] && area[3] > area[1], "{area:?}");
            assert_eq!((SystemParametersInfoW(0x10, 0, &mut area, 0), crate::process::GetLastError()), (0, ERROR_CALL_NOT_IMPLEMENTED));
            // Another thread has no message of this window, and may not destroy it.
            std::thread::spawn(move || {
                let mut m = Msg::default();
                assert_eq!(PeekMessageA(&mut m, 0, 0, 0, 1), 0);
                assert_eq!((DestroyWindow(hwnd), crate::process::GetLastError()), (0, crate::ERROR_ACCESS_DENIED));
            })
            .join()
            .unwrap();
            // The window manager's close button, as X delivers it, is WM_CLOSE on the window's
            // thread; left to DefWindowProc it destroys the window.
            {
                let mut s = state();
                post(&mut s, hwnd, WM_CLOSE, 0, 0);
            }
            let mut m = Msg::default();
            let mut closed = false;
            while PeekMessageA(&mut m, 0, 0, 0, 1) != 0 {
                closed |= m.message == WM_CLOSE;
                TranslateMessage(&m);
                DispatchMessageA(&m);
            }
            assert!(closed);
            let seen = SEEN.lock().unwrap().clone();
            assert_eq!(seen[seen.len() - 2..], [WM_DESTROY, WM_NCDESTROY], "{seen:x?}");
            assert_eq!((IsWindowVisible(hwnd), GetClientRect(hwnd, &mut r)), (0, 0), "the window is gone");
            assert!(thread_windows(me()).is_empty());
        }
    }
}
