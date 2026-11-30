//! The process, the clock and the last error.

use std::cell::Cell;

thread_local! {
    pub(crate) static LAST: Cell<u32> = const { Cell::new(0) };
}

extern "C" {
    fn syscall(n: i64, ...) -> i64;
    fn getpid() -> i32;
    fn clock_gettime(clock: i32, t: *mut [i64; 2]) -> i32;
}
const SYS_GETTID: i64 = 186;
const CLOCK_REALTIME: i32 = 0;
const CLOCK_MONOTONIC: i32 = 1;

fn now(clock: i32) -> (i64, i64) {
    let mut t = [0i64; 2];
    unsafe { clock_gettime(clock, &mut t) };
    (t[0], t[1])
}

#[no_mangle]
pub unsafe extern "win64" fn GetLastError() -> u32 {
    LAST.with(|l| l.get())
}
#[no_mangle]
pub unsafe extern "win64" fn SetLastError(code: u32) {
    LAST.with(|l| l.set(code));
}
/// The pseudo-handle of this process, as on Windows.
#[no_mangle]
pub unsafe extern "win64" fn GetCurrentProcess() -> isize {
    -1
}
/// The pseudo-handle of the calling thread, as on Windows: -2, good only on the thread that
/// asked (no function here takes it yet as a thread to act on).
#[no_mangle]
pub unsafe extern "win64" fn GetCurrentThread() -> isize {
    -2
}
#[no_mangle]
pub unsafe extern "win64" fn GetCurrentProcessId() -> u32 {
    unsafe { getpid() as u32 }
}
#[no_mangle]
pub unsafe extern "win64" fn GetCurrentThreadId() -> u32 {
    unsafe { syscall(SYS_GETTID) as u32 }
}
#[no_mangle]
pub unsafe extern "win64" fn TerminateProcess(process: isize, code: u32) -> i32 {
    if process != -1 {
        crate::fail(crate::ERROR_INVALID_HANDLE);
        return 0;
    }
    // At once, as on Windows: no destructor and no exit handler runs.
    extern "C" {
        fn _exit(code: i32) -> !;
    }
    unsafe { _exit(code as i32) }
}
#[no_mangle]
pub unsafe extern "win64" fn Sleep(ms: u32) {
    if ms == 0 {
        std::thread::yield_now();
    } else {
        std::thread::sleep(std::time::Duration::from_millis(ms as u64));
    }
}
/// 100 ns units, as Windows' counter reads on every PC since Windows 10.
#[no_mangle]
pub unsafe extern "win64" fn QueryPerformanceFrequency(out: *mut i64) -> i32 {
    unsafe { *out = 10_000_000 };
    1
}
#[no_mangle]
pub unsafe extern "win64" fn QueryPerformanceCounter(out: *mut i64) -> i32 {
    let (s, ns) = now(CLOCK_MONOTONIC);
    unsafe { *out = s * 10_000_000 + ns / 100 };
    1
}
/// 100 ns units since 1601, as a FILETIME.
#[no_mangle]
pub unsafe extern "win64" fn GetSystemTimePreciseAsFileTime(out: *mut u64) {
    let (s, ns) = now(CLOCK_REALTIME);
    let s = s as i64 + clock_shift();
    unsafe { *out = (s as u64 + 11_644_473_600) * 10_000_000 + ns as u64 / 100 };
}

/// Diag `ONYX_CLOCK_SHIFT_HOURS=<hours>`: every wall-clock answer (the system time and the C
/// library's `_time64`) moved by that many hours, to see whether the game's picture follows the
/// PC's clock. Said once; 0 without the switch.
pub fn clock_shift() -> i64 {
    static S: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *S.get_or_init(|| match std::env::var("ONYX_CLOCK_SHIFT_HOURS").ok().and_then(|v| v.trim().parse::<f64>().ok()) {
        Some(h) => {
            eprintln!("win: DIAGNOSTIC ONYX_CLOCK_SHIFT_HOURS={h}: the wall clock is answered {h} hours off");
            (h * 3600.0) as i64
        }
        None => 0,
    })
}
/// The processor's instruction cache needs no flush on x86-64.
#[no_mangle]
pub unsafe extern "win64" fn FlushInstructionCache(_process: isize, _addr: usize, _size: usize) -> i32 {
    1
}

/// Windows' power throttling of a background process: nothing of the kind is applied to a
/// Linux process, so a request to leave it is granted.
#[no_mangle]
pub unsafe extern "win64" fn SetProcessInformation(_process: isize, _class: u32, _info: usize, _size: u32) -> i32 {
    1
}
/// The timer's period in milliseconds: Linux' sleeps are not on a tick, so any period holds.
#[no_mangle]
pub unsafe extern "win64" fn timeBeginPeriod(_ms: u32) -> u32 {
    0
}
/// (coarsest, finest, current) in 100 ns units, as a Windows asked for 1 ms answers: a Linux
/// sleep ends within tens of microseconds of its time.
#[no_mangle]
pub unsafe extern "win64" fn NtQueryTimerResolution(coarsest: *mut u32, finest: *mut u32, current: *mut u32) -> i32 {
    unsafe { (*coarsest, *finest, *current) = (156_250, 5_000, 10_000) };
    0
}

/// When this process started, as a FILETIME: the system's start time for it (clock ticks
/// since the system started, /proc/self/stat's 22nd field) on the system's own start time
/// (/proc/stat's `btime`). 0 when either cannot be read.
fn created() -> u64 {
    extern "C" {
        fn sysconf(name: i32) -> i64;
    }
    static AT: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *AT.get_or_init(|| {
        let read = || -> Option<u64> {
            let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
            // The fields after the name, which is in brackets and may hold spaces.
            let ticks: u64 = stat.rsplit_once(')')?.1.split_ascii_whitespace().nth(19)?.parse().ok()?;
            let boot: u64 = std::fs::read_to_string("/proc/stat").ok()?.lines().find_map(|l| l.strip_prefix("btime "))?.trim().parse().ok()?;
            let per_second = unsafe { sysconf(2) }.max(1) as u64; // _SC_CLK_TCK
            Some((boot + 11_644_473_600) * 10_000_000 + ticks * 10_000_000 / per_second)
        };
        read().unwrap_or(0)
    })
}

/// The process's times as FILETIMEs: its creation (from the system's record of its start), no
/// exit (0) while it runs; kernel and user are
/// the processor time this process has used, from the system's own count.
#[no_mangle]
pub unsafe extern "win64" fn GetProcessTimes(process: isize, creation: *mut u64, exit: *mut u64, kernel: *mut u64, user: *mut u64) -> i32 {
    extern "C" {
        fn getrusage(who: i32, usage: *mut [i64; 18]) -> i32;
    }
    if process != -1 {
        crate::fail(crate::ERROR_INVALID_HANDLE);
        return 0;
    }
    // rusage starts with the user time and the system time, each (seconds, microseconds).
    let mut u = [0i64; 18];
    unsafe {
        getrusage(0, &mut u);
        (*creation, *exit) = (created(), 0);
        *user = (u[0] * 1_000_000 + u[1]) as u64 * 10;
        *kernel = (u[2] * 1_000_000 + u[3]) as u64 * 10;
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_process_and_the_thread_have_windows_pseudo_handles() {
        unsafe {
            assert_eq!((GetCurrentProcess(), GetCurrentThread()), (-1, -2));
            assert_eq!(crate::modules::GetProcAddress(crate::modules::LoadLibraryExA(c"kernel32.dll".as_ptr() as _, 0, 0), c"GetCurrentThread".as_ptr() as _), GetCurrentThread as *const () as usize);
        }
    }
    #[test]
    fn the_clock_counts_in_100_ns_and_the_last_error_is_the_threads() {
        unsafe {
            let (mut a, mut b, mut f) = (0, 0, 0);
            QueryPerformanceFrequency(&mut f);
            QueryPerformanceCounter(&mut a);
            Sleep(20);
            QueryPerformanceCounter(&mut b);
            assert_eq!(f, 10_000_000);
            assert!((b - a) >= 200_000 && (b - a) < 5_000_000, "20 ms read as {} units", b - a);
            let mut ft = 0u64;
            GetSystemTimePreciseAsFileTime(&mut ft);
            // 2026 lies between these two FILETIME values (2020 and 2100).
            assert!(ft > 132_223_104_000_000_000 && ft < 157_469_184_000_000_000);
            SetLastError(5);
            assert_eq!(GetLastError(), 5);
            std::thread::spawn(|| assert_eq!(GetLastError(), 0, "another thread's own")).join().unwrap();
            assert_ne!(GetCurrentThreadId(), 0);
            // Processor time only grows, and a spin shows in the user time.
            let (mut c, mut e, mut k, mut u0, mut u1) = (1, 1, 0, 0, 0);
            assert_eq!(GetProcessTimes(-1, &mut c, &mut e, &mut k, &mut u0), 1);
            // Created before now, and not long ago: this test process is seconds old.
            let mut now = 0u64;
            GetSystemTimePreciseAsFileTime(&mut now);
            assert!(c <= now && now - c < 600 * 10_000_000, "created {} units before now", now.wrapping_sub(c));
            let t = std::time::Instant::now();
            while t.elapsed().as_millis() < 30 {}
            GetProcessTimes(-1, &mut c, &mut e, &mut k, &mut u1);
            assert!(u1 - u0 >= 200_000, "30 ms of spinning read as {} units", u1 - u0);
            assert_eq!(GetProcessTimes(4, &mut c, &mut e, &mut k, &mut u1), 0);
        }
    }
}

/// ReadProcessMemory, for this process only (its pseudo-handle): `n` bytes at `at` copied to
/// `out`, read through the system (process_vm_readv) so that an address with nothing behind
/// it is an answer and not a fault, which is what its callers use it for. All read: TRUE.
/// Not all readable: FALSE with ERROR_PARTIAL_COPY, as Windows; `got` is the bytes read
/// either way. Another process's handle is ERROR_INVALID_HANDLE (none is ever opened here).
#[no_mangle]
pub unsafe extern "win64" fn ReadProcessMemory(process: isize, at: usize, out: *mut u8, n: usize, got: *mut usize) -> i32 {
    #[repr(C)]
    struct IoVec {
        base: *mut u8,
        len: usize,
    }
    extern "C" {
        fn process_vm_readv(pid: i32, local: *const IoVec, local_count: u64, remote: *const IoVec, remote_count: u64, flags: u64) -> isize;
    }
    const ERROR_PARTIAL_COPY: u32 = 299;
    if process != -1 {
        crate::fail(crate::ERROR_INVALID_HANDLE);
        return 0;
    }
    let (to, from) = (IoVec { base: out, len: n }, IoVec { base: at as *mut u8, len: n });
    let read = if n == 0 { 0 } else { unsafe { process_vm_readv(getpid(), &to, 1, &from, 1, 0) } };
    if !got.is_null() {
        unsafe { *got = read.max(0) as usize };
    }
    if read == n as isize {
        1
    } else {
        crate::fail(ERROR_PARTIAL_COPY);
        0
    }
}

#[cfg(test)]
mod read_tests {
    use super::*;
    #[test]
    fn this_process_memory_is_read_and_an_address_with_nothing_behind_it_is_an_answer() {
        unsafe {
            let (here, mut out, mut got) = (0x1122_3344_5566_7788u64, 0u64, 0usize);
            assert_eq!(ReadProcessMemory(GetCurrentProcess(), &here as *const u64 as usize, &mut out as *mut u64 as *mut u8, 8, &mut got), 1);
            assert_eq!((out, got), (here, 8));
            // Nothing is mapped in the first page: no fault, FALSE, and Windows' word for it.
            assert_eq!(ReadProcessMemory(GetCurrentProcess(), 0x10, &mut out as *mut u64 as *mut u8, 8, &mut got), 0);
            assert_eq!((got, GetLastError()), (0, 299));
            assert_eq!((ReadProcessMemory(0x1234, &here as *const u64 as usize, &mut out as *mut u64 as *mut u8, 8, &mut got), GetLastError()), (0, crate::ERROR_INVALID_HANDLE));
        }
    }
}
