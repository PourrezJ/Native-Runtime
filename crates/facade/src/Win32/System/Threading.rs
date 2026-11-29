//! `windows::Win32::System::Threading`: the events and waits the runtime's crates use, over
//! `win`'s handle table, and the process's thread pool and its timers, over `win::pool`.

use crate::core::{Error, Param, Result, PCWSTR};
use crate::Win32::Foundation::{FILETIME, HANDLE, WAIT_EVENT};
use crate::Win32::Security::SECURITY_ATTRIBUTES;
use std::ffi::c_void;

/// An event, auto-reset unless `bmanualreset`. As in `win`, the name is not kept: two
/// creations of one name are two events.
pub unsafe fn CreateEventW<P3: Param<PCWSTR>>(_lpeventattributes: Option<*const SECURITY_ATTRIBUTES>, bmanualreset: bool, binitialstate: bool, lpname: P3) -> Result<HANDLE> {
    let name = lpname.param().map_or(std::ptr::null(), |n| n.0);
    let h = HANDLE(unsafe { win::files::CreateEventW(0, bmanualreset as i32, binitialstate as i32, name) } as *mut _);
    if h.is_invalid() { Err(Error::from_thread()) } else { Ok(h) }
}

/// A wait on one object of `win`'s table, up to `dwmilliseconds` (u32::MAX: without end).
pub unsafe fn WaitForSingleObject(hhandle: HANDLE, dwmilliseconds: u32) -> WAIT_EVENT {
    WAIT_EVENT(unsafe { win::files::WaitForSingleObject(hhandle.0 as isize, dwmilliseconds) })
}

/// A wait as `WaitForSingleObject`'s. `balertable` changes nothing: no queued call (APC) is
/// ever delivered to a thread here, since nothing queues one.
pub unsafe fn WaitForSingleObjectEx(hhandle: HANDLE, dwmilliseconds: u32, balertable: bool) -> WAIT_EVENT {
    WAIT_EVENT(unsafe { win::files::WaitForSingleObjectEx(hhandle.0 as isize, dwmilliseconds, balertable as i32) })
}

/// A wait without end.
pub const INFINITE: u32 = 4294967295;

/// The event set: real, `win`'s SetEvent.
pub unsafe fn SetEvent(hevent: HANDLE) -> Result<()> {
    crate::core::BOOL(unsafe { win::files::SetEvent(hevent.0 as isize) }).ok()
}

/// The calling thread's identifier: real, `win`'s (this system's thread id).
pub unsafe fn GetCurrentThreadId() -> u32 {
    unsafe { win::process::GetCurrentThreadId() }
}

/// The pseudo-handle of the calling thread (-2), as on Windows.
pub unsafe fn GetCurrentThread() -> HANDLE {
    HANDLE(unsafe { win::process::GetCurrentThread() } as *mut _)
}

newtypes! {
    /// A thread's priority within its process's class.
    THREAD_PRIORITY(i32);
    SYNCHRONIZATION_ACCESS_RIGHTS(u32);
}
values! { THREAD_PRIORITY:
    THREAD_PRIORITY_IDLE = -15,
    THREAD_PRIORITY_BELOW_NORMAL = -1,
    THREAD_PRIORITY_NORMAL = 0,
}
values! { SYNCHRONIZATION_ACCESS_RIGHTS:
    TIMER_ALL_ACCESS = 2031619,
}
/// GetThreadPriority's answer when it fails.
pub const THREAD_PRIORITY_ERROR_RETURN: u32 = 0x7fff_ffff;
pub const CREATE_WAITABLE_TIMER_HIGH_RESOLUTION: u32 = 2;

/// Not yet written for Linux: a thread's priority is not read. The answer is Windows' own
/// for a failure, THREAD_PRIORITY_ERROR_RETURN, with the last error ERROR_CALL_NOT_IMPLEMENTED.
pub unsafe fn GetThreadPriority(_hthread: HANDLE) -> i32 {
    unsafe { win::process::SetLastError(ERROR_CALL_NOT_IMPLEMENTED) };
    THREAD_PRIORITY_ERROR_RETURN as i32
}

/// Not yet written for Linux: no thread's priority is changed, and the call fails with the
/// last error ERROR_CALL_NOT_IMPLEMENTED. (This system's counterpart is a thread's nice
/// value, which a process may lower but not raise again without a privilege; what the
/// runtime's "idle" and "back to normal" should be over that is not decided.)
pub unsafe fn SetThreadPriority(_hthread: HANDLE, _npriority: THREAD_PRIORITY) -> Result<()> {
    Err(refused(ERROR_CALL_NOT_IMPLEMENTED))
}

/// The routine a waitable timer queues to its setter's thread when it is due.
pub type PTIMERAPCROUTINE = Option<unsafe extern "system" fn(lpargtocompletionroutine: *const c_void, dwtimerlowvalue: u32, dwtimerhighvalue: u32)>;

/// Not yet written for Linux: no waitable timer is made, and the call fails with the last
/// error ERROR_CALL_NOT_IMPLEMENTED, so a caller falls back on what it does without one.
/// (`win`'s handle table has no timer object yet; this system's counterpart is a timerfd.)
pub unsafe fn CreateWaitableTimerExW<P1: Param<PCWSTR>>(_lptimerattributes: Option<*const SECURITY_ATTRIBUTES>, _lptimername: P1, _dwflags: u32, _dwdesiredaccess: u32) -> Result<HANDLE> {
    Err(refused(ERROR_CALL_NOT_IMPLEMENTED))
}

/// Not yet written for Linux: no handle is a waitable timer (none can be made), so the call
/// fails with the last error ERROR_INVALID_HANDLE, as Windows fails it for a handle that is
/// not a timer's.
pub unsafe fn SetWaitableTimer(_htimer: HANDLE, _lpduetime: *const i64, _lperiod: i32, _pfncompletionroutine: PTIMERAPCROUTINE, _lpargtocompletionroutine: Option<*const c_void>, _fresume: bool) -> Result<()> {
    Err(refused(ERROR_INVALID_HANDLE))
}

/// The pseudo-handle of this process (-1), as on Windows.
pub unsafe fn GetCurrentProcess() -> HANDLE {
    HANDLE(unsafe { win::process::GetCurrentProcess() } as *mut _)
}

newtypes! {
    /// What a pool callback is handed to name its own run. None of the calls that take one
    /// (CallbackMayRunLong and the like) is written: a callback here is handed 0.
    PTP_CALLBACK_INSTANCE(isize);
    /// A thread-pool timer: a handle of `win::pool`.
    PTP_TIMER(isize);
}

/// A pool callback, in this system's calling convention ("system" is that, off Windows): the
/// runtime's own crates are compiled for this system. The game's callbacks, in Windows'
/// convention, go to `win`'s functions of the same names instead.
pub type PTP_SIMPLE_CALLBACK = Option<unsafe extern "system" fn(instance: PTP_CALLBACK_INSTANCE, context: *mut c_void)>;
pub type PTP_TIMER_CALLBACK = Option<unsafe extern "system" fn(instance: PTP_CALLBACK_INSTANCE, context: *mut c_void, timer: PTP_TIMER)>;

/// A callback environment (a pool of one's own, a cleanup group, a priority). Not written:
/// the structure is only a name to point at, and a call handed one is refused.
#[repr(C)]
pub struct TP_CALLBACK_ENVIRON_V3 {
    _not_written: [u8; 0],
}

const ERROR_INVALID_HANDLE: u32 = 6;
const ERROR_NOT_ENOUGH_MEMORY: u32 = 8;
const ERROR_CALL_NOT_IMPLEMENTED: u32 = 120;
const ERROR_NOT_SUPPORTED: u32 = 50;
const ERROR_INVALID_PARAMETER: u32 = 87;

/// The error for `code`, left as the thread's last error too, as the Windows call leaves it.
fn refused(code: u32) -> Error {
    unsafe { win::process::SetLastError(code) };
    Error::from_thread()
}

/// `pfns(instance, pv)` run on a thread of the process's pool (`win::pool`): real. Refused:
/// no callback (ERROR_INVALID_PARAMETER), a callback environment (not written,
/// ERROR_NOT_SUPPORTED), or no thread to be had (ERROR_NOT_ENOUGH_MEMORY).
pub unsafe fn TrySubmitThreadpoolCallback(pfns: PTP_SIMPLE_CALLBACK, pv: Option<*mut c_void>, pcbe: Option<*const TP_CALLBACK_ENVIRON_V3>) -> Result<()> {
    let Some(callback) = pfns else { return Err(refused(ERROR_INVALID_PARAMETER)) };
    if pcbe.is_some_and(|e| !e.is_null()) {
        return Err(refused(ERROR_NOT_SUPPORTED));
    }
    let context = pv.unwrap_or(std::ptr::null_mut()) as usize;
    win::pool::submit(Box::new(move || unsafe { callback(PTP_CALLBACK_INSTANCE(0), context as *mut c_void) })).map_err(|_| refused(ERROR_NOT_ENOUGH_MEMORY))
}

/// A timer of the process's pool (`win::pool`), not set until SetThreadpoolTimer: real. Its
/// callback is `pfnti(instance, pv, timer)` on a pool thread. Refused as
/// TrySubmitThreadpoolCallback is.
pub unsafe fn CreateThreadpoolTimer(pfnti: PTP_TIMER_CALLBACK, pv: Option<*mut c_void>, pcbe: Option<*const TP_CALLBACK_ENVIRON_V3>) -> Result<PTP_TIMER> {
    let Some(callback) = pfnti else { return Err(refused(ERROR_INVALID_PARAMETER)) };
    if pcbe.is_some_and(|e| !e.is_null()) {
        return Err(refused(ERROR_NOT_SUPPORTED));
    }
    let context = pv.unwrap_or(std::ptr::null_mut()) as usize;
    match win::pool::timer_new(Box::new(move |timer| unsafe { callback(PTP_CALLBACK_INSTANCE(0), context as *mut c_void, PTP_TIMER(timer as isize)) })) {
        0 => Err(refused(ERROR_NOT_ENOUGH_MEMORY)),
        timer => Ok(PTP_TIMER(timer as isize)),
    }
}

/// The timer's due time (negative: that many 100 ns units from now; positive: a moment since
/// 1601) and its period in milliseconds (0: once); no due time unsets it. The window, how far
/// Windows may delay a callback to batch it with others, is not used.
pub unsafe fn SetThreadpoolTimer(pti: PTP_TIMER, pftduetime: Option<*const FILETIME>, msperiod: u32, _mswindowlength: Option<u32>) {
    let due = pftduetime.filter(|p| !p.is_null()).map(|p| {
        let ft = unsafe { p.read_unaligned() };
        std::time::Instant::now() + win::pool::until(((ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64) as i64)
    });
    win::pool::timer_set(pti.0 as usize, due, std::time::Duration::from_millis(msperiod as u64));
}

/// The timer closed: it runs no more (a callback already on its way still runs).
pub unsafe fn CloseThreadpoolTimer(pti: PTP_TIMER) {
    win::pool::timer_close(pti.0 as usize);
}
