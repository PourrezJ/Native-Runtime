//! The C runtime's start and end as code built for Windows drives them: the tables of
//! initializers, the exit lists, `errno`, and the small utilities (sorting, random numbers).

use super::{EINVAL, ERRNO};
use std::cell::Cell;
use std::ffi::c_void;
use std::sync::Mutex;

type Void = unsafe extern "win64" fn();
type Int = unsafe extern "win64" fn() -> i32;

/// The thread's `errno`, by address: Windows-built code reads and writes through it.
unsafe extern "win64" fn errno() -> *mut i32 {
    ERRNO.with(|e| e.as_ptr())
}
unsafe extern "win64" fn get_errno(out: *mut i32) -> i32 {
    if out.is_null() {
        return EINVAL;
    }
    unsafe { *out = ERRNO.with(|e| e.get()) };
    0
}
unsafe extern "win64" fn set_errno(v: i32) -> i32 {
    ERRNO.with(|e| e.set(v));
    0
}

/// Every non-null function between two addresses, in order: the image's static initializers.
unsafe extern "win64" fn initterm(first: *const Option<Void>, last: *const Option<Void>) {
    let mut p = first;
    while p < last {
        if let Some(f) = unsafe { *p } {
            unsafe { f() };
        }
        p = unsafe { p.add(1) };
    }
}
/// The same for initializers that can fail: the first non-zero answer stops the walk and is returned.
unsafe extern "win64" fn initterm_e(first: *const Option<Int>, last: *const Option<Int>) -> i32 {
    let mut p = first;
    while p < last {
        if let Some(f) = unsafe { *p } {
            let r = unsafe { f() };
            if r != 0 {
                return r;
            }
        }
        p = unsafe { p.add(1) };
    }
    0
}

/// An image's own list of functions to run at its end (_onexit_table_t): three pointers,
/// first, one past the last used, one past the room; grown on this system's heap.
#[repr(C)]
struct OnExit {
    first: *mut Option<Void>,
    last: *mut Option<Void>,
    end: *mut Option<Void>,
}
extern "C" {
    fn realloc(p: *mut c_void, n: usize) -> *mut c_void;
    fn free(p: *mut c_void);
}
unsafe extern "win64" fn initialize_onexit_table(t: *mut OnExit) -> i32 {
    if t.is_null() {
        return -1;
    }
    unsafe { *t = OnExit { first: std::ptr::null_mut(), last: std::ptr::null_mut(), end: std::ptr::null_mut() } };
    0
}
unsafe extern "win64" fn register_onexit_function(t: *mut OnExit, f: Option<Void>) -> i32 {
    let Some(t) = (unsafe { t.as_mut() }) else { return -1 };
    if t.last == t.end {
        let used = if t.first.is_null() { 0 } else { (unsafe { t.last.offset_from(t.first) }) as usize };
        let room = (used * 2).max(32);
        let p = unsafe { realloc(t.first as *mut c_void, room * 8) } as *mut Option<Void>;
        if p.is_null() {
            return -1;
        }
        (t.first, t.last, t.end) = (p, unsafe { p.add(used) }, unsafe { p.add(room) });
    }
    unsafe {
        *t.last = f;
        t.last = t.last.add(1);
    }
    0
}
/// Last registered first; a function registered while the list runs is run too.
unsafe extern "win64" fn execute_onexit_table(t: *mut OnExit) -> i32 {
    let Some(t) = (unsafe { t.as_mut() }) else { return -1 };
    while !t.first.is_null() && t.last > t.first {
        unsafe {
            t.last = t.last.sub(1);
            if let Some(f) = *t.last {
                f();
            }
        }
    }
    unsafe { free(t.first as *mut c_void) };
    (t.first, t.last, t.end) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
    0
}

/// The process's own exit list (`_crt_atexit`), run by `exit` and `_cexit`.
static AT_EXIT: Mutex<Vec<usize>> = Mutex::new(Vec::new());
unsafe extern "win64" fn crt_atexit(f: usize) -> i32 {
    AT_EXIT.lock().unwrap().push(f);
    0
}
fn run_exit_list() {
    loop {
        let next = AT_EXIT.lock().unwrap().pop();
        match next {
            Some(f) => unsafe { std::mem::transmute::<usize, Void>(f)() },
            None => break,
        }
    }
}
unsafe extern "win64" fn cexit() {
    run_exit_list();
}
unsafe extern "win64" fn c_exit() {}
unsafe extern "win64" fn exit(code: i32) -> ! {
    run_exit_list();
    unsafe { crate::process::TerminateProcess(-1, code as u32) };
    unreachable!()
}
unsafe extern "win64" fn quick_exit(code: i32) -> ! {
    unsafe { crate::process::TerminateProcess(-1, code as u32) };
    unreachable!()
}
/// Windows' `abort` ends the process with code 3; so does an unhandled C++ `terminate`.
unsafe extern "win64" fn abort() -> ! {
    eprintln!("win: the game's C runtime called abort (or terminate)");
    unsafe { crate::process::TerminateProcess(-1, 3) };
    unreachable!()
}

/// Settings a Windows program gives its C runtime at start that change nothing here: the
/// kind of program, whether `malloc` calls the new-handler, the handlers kept for later.
static INVALID_PARAMETER: Mutex<usize> = Mutex::new(0);
unsafe extern "win64" fn set_app_type(_kind: i32) {}
unsafe extern "win64" fn set_invalid_parameter_handler(h: usize) -> usize {
    std::mem::replace(&mut INVALID_PARAMETER.lock().unwrap(), h)
}
/// A C runtime function was handed a bad argument: the function's own error answer follows.
unsafe extern "win64" fn invalid_parameter_noinfo() {}
unsafe extern "win64" fn invalid_parameter_noinfo_noreturn() -> ! {
    eprintln!("win: the game's C runtime met an invalid parameter it does not return from");
    unsafe { abort() }
}
unsafe extern "win64" fn set_new_handler(_h: usize) -> usize {
    0
}
/// The program's arguments and environment: the runtime's own start (`host`) hands the game
/// its command line, so there is nothing more to set up here.
unsafe extern "win64" fn configure_narrow_argv(_mode: i32) -> i32 {
    0
}
unsafe extern "win64" fn initialize_narrow_environment() -> i32 {
    0
}
unsafe extern "win64" fn get_narrow_winmain_command_line() -> *const u8 {
    c"".as_ptr() as *const u8
}
unsafe extern "win64" fn register_thread_local_exe_atexit_callback(_cb: usize) {}
/// The filters of the runtime's own start-up `__try` blocks: "not mine, keep searching".
unsafe extern "win64" fn seh_filter(_code: u32, _info: usize) -> i32 {
    0
}

// ---- utilities ----
type Compare = unsafe extern "win64" fn(*const c_void, *const c_void) -> i32;
/// Sort `n` elements of `width` bytes in place by the caller's comparison (not stable, as the
/// standard allows; the elements are moved through a copy).
unsafe extern "win64" fn qsort(base: *mut u8, n: usize, width: usize, cmp: Compare) {
    if n < 2 || width == 0 {
        return;
    }
    let copy = unsafe { std::slice::from_raw_parts(base, n * width) }.to_vec();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_unstable_by(|&a, &b| unsafe { cmp(copy.as_ptr().add(a * width) as _, copy.as_ptr().add(b * width) as _) }.cmp(&0));
    for (to, &from) in order.iter().enumerate() {
        unsafe { std::ptr::copy_nonoverlapping(copy.as_ptr().add(from * width), base.add(to * width), width) };
    }
}
unsafe extern "win64" fn bsearch(key: *const c_void, base: *const u8, n: usize, width: usize, cmp: Compare) -> *const u8 {
    let (mut lo, mut hi) = (0, n);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let at = unsafe { base.add(mid * width) };
        match unsafe { cmp(key, at as _) } {
            0 => return at,
            c if c < 0 => hi = mid,
            _ => lo = mid + 1,
        }
    }
    std::ptr::null()
}
thread_local! {
    static SEED: Cell<u32> = const { Cell::new(1) };
}
/// Microsoft's generator, per thread: 15 bits from a 32-bit linear step.
unsafe extern "win64" fn rand() -> i32 {
    SEED.with(|s| {
        let v = s.get().wrapping_mul(214_013).wrapping_add(2_531_011);
        s.set(v);
        ((v >> 16) & 0x7fff) as i32
    })
}
unsafe extern "win64" fn srand(seed: u32) {
    SEED.with(|s| s.set(seed));
}
unsafe extern "win64" fn rand_s(out: *mut u32) -> i32 {
    if out.is_null() {
        return EINVAL;
    }
    let mut b = [0u8; 4];
    if !crate::system::random(&mut b) {
        return EINVAL;
    }
    unsafe { *out = u32::from_le_bytes(b) };
    0
}

/// Seconds since 1970, also written through the pointer when one is given.
unsafe extern "win64" fn time64(out: *mut i64) -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + crate::process::clock_shift();
    if !out.is_null() {
        unsafe { *out = now };
    }
    now
}

/// The C library's `struct tm` on Windows: nine ints (seconds, minutes, hours, day of the
/// month, month from 0, years since 1900, day of the week, day of the year, summer time).
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct Tm([i32; 9]);

// This system's `struct tm`: the nine, then its offset from UTC and its zone's name (56 bytes,
// as `crate::system` declares it too).
extern "C" {
    fn gmtime_r(t: *const i64, out: *mut [i32; 14]) -> *mut [i32; 14];
    fn localtime_r(t: *const i64, out: *mut [i32; 14]) -> *mut [i32; 14];
}

/// The latest time Microsoft's library converts: the end of the year 3000 (23:59:59, 31
/// December), seconds since 1970.
const LAST_TIME: i64 = 32_535_215_999;

/// `t` broken down in UTC (`local`: in this system's time zone, its summer time included), as
/// Microsoft's library gives it: None for a time before 1970 or after the year 3000.
fn broken(t: i64, local: bool) -> Option<Tm> {
    if !(0..=LAST_TIME).contains(&t) {
        return None;
    }
    let mut out = [0i32; 14];
    let r = unsafe { if local { localtime_r(&t, &mut out) } else { gmtime_r(&t, &mut out) } };
    (!r.is_null()).then(|| Tm(out[..9].try_into().unwrap()))
}

thread_local! {
    /// The calling thread's own `struct tm` that `_gmtime64` and `_localtime64` answer with, as
    /// Microsoft's library keeps one a thread.
    static TM: std::cell::UnsafeCell<Tm> = std::cell::UnsafeCell::new(Tm::default());
}

/// `*t` in UTC, in the calling thread's own structure; null with errno EINVAL for no time or one
/// out of range (before 1970, after the year 3000).
unsafe extern "win64" fn gmtime64(t: *const i64) -> *mut Tm {
    unsafe { into_thread_tm(t, false) }
}
/// `*t` in the system's time zone, as `_gmtime64` otherwise.
unsafe extern "win64" fn localtime64(t: *const i64) -> *mut Tm {
    unsafe { into_thread_tm(t, true) }
}
unsafe fn into_thread_tm(t: *const i64, local: bool) -> *mut Tm {
    match (!t.is_null()).then(|| broken(unsafe { *t }, local)).flatten() {
        Some(tm) => TM.with(|c| {
            unsafe { *c.get() = tm };
            c.get()
        }),
        None => {
            super::ERRNO.with(|e| e.set(EINVAL));
            std::ptr::null_mut()
        }
    }
}
/// `*t` in UTC written to `out`: 0, or EINVAL for no place, no time or one out of range (the
/// structure then all -1, as Microsoft's library leaves it).
unsafe extern "win64" fn gmtime64_s(out: *mut Tm, t: *const i64) -> i32 {
    unsafe { into_tm(out, t, false) }
}
/// `*t` in the system's time zone written to `out`, as `_gmtime64_s` otherwise.
unsafe extern "win64" fn localtime64_s(out: *mut Tm, t: *const i64) -> i32 {
    unsafe { into_tm(out, t, true) }
}
unsafe fn into_tm(out: *mut Tm, t: *const i64, local: bool) -> i32 {
    if out.is_null() {
        return EINVAL;
    }
    match (!t.is_null()).then(|| broken(unsafe { *t }, local)).flatten() {
        Some(tm) => {
            unsafe { *out = tm };
            0
        }
        None => {
            unsafe { *out = Tm([-1; 9]) };
            EINVAL
        }
    }
}

pub(super) fn written() -> Vec<(&'static str, usize)> {
    macro_rules! t { ($($name:literal = $f:expr),* $(,)?) => { vec![$(($name, $f as *const () as usize)),*] } }
    t![
        "_errno" = errno, "_get_errno" = get_errno, "_set_errno" = set_errno, "_initterm" = initterm, "_initterm_e" = initterm_e,
        "_initialize_onexit_table" = initialize_onexit_table, "_register_onexit_function" = register_onexit_function,
        "_execute_onexit_table" = execute_onexit_table, "_crt_atexit" = crt_atexit, "_cexit" = cexit, "_c_exit" = c_exit,
        "exit" = exit, "_exit" = quick_exit, "abort" = abort, "terminate" = abort, "_set_app_type" = set_app_type,
        "_set_invalid_parameter_handler" = set_invalid_parameter_handler, "_invalid_parameter_noinfo" = invalid_parameter_noinfo,
        "_invalid_parameter_noinfo_noreturn" = invalid_parameter_noinfo_noreturn, "_set_new_handler" = set_new_handler,
        "_configure_narrow_argv" = configure_narrow_argv, "_initialize_narrow_environment" = initialize_narrow_environment,
        "_get_narrow_winmain_command_line" = get_narrow_winmain_command_line,
        "_register_thread_local_exe_atexit_callback" = register_thread_local_exe_atexit_callback,
        "_seh_filter_exe" = seh_filter, "_seh_filter_dll" = seh_filter,
        "_time64" = time64, "_gmtime64" = gmtime64, "_localtime64" = localtime64, "_gmtime64_s" = gmtime64_s, "_localtime64_s" = localtime64_s, "qsort" = qsort, "bsearch" = bsearch, "rand" = rand, "srand" = srand, "rand_s" = rand_s,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering::SeqCst};

    #[test]
    fn times_are_broken_down_as_microsofts_library_does() {
        unsafe {
            // 2026-11-29 12:34:56 UTC, a Sunday, day 332 of the year (from 0).
            let t: i64 = 1_795_955_696;
            let tm = &*gmtime64(&t);
            assert_eq!(tm.0, [56, 34, 12, 29, 10, 126, 0, 332, 0]);
            let mut mine = Tm::default();
            assert_eq!((gmtime64_s(&mut mine, &t), mine), (0, *tm));
            // The epoch, and the last time converted; before and after them, nothing.
            assert_eq!((&*gmtime64(&0)).0, [0, 0, 0, 1, 0, 70, 4, 0, 0]);
            assert_eq!((&*gmtime64(&LAST_TIME)).0[..6], [59, 59, 23, 31, 11, 1100]);
            assert!(gmtime64(&-1).is_null() && gmtime64(&(LAST_TIME + 1)).is_null() && gmtime64(std::ptr::null()).is_null());
            assert_eq!((gmtime64_s(&mut mine, &-1), mine), (EINVAL, Tm([-1; 9])));
            assert_eq!(localtime64_s(std::ptr::null_mut(), &t), EINVAL);
            // Local time is the system's zone: the same instant, so the same minutes and seconds
            // in any zone on whole quarter hours.
            assert_eq!(localtime64_s(&mut mine, &t), 0);
            assert_eq!(mine.0[0], 56);
            assert_eq!((&*localtime64(&t)).0[0], 56);
        }
    }

    static TRAIL: AtomicU32 = AtomicU32::new(0);
    unsafe extern "win64" fn one() { TRAIL.store(TRAIL.load(SeqCst) * 10 + 1, SeqCst); }
    unsafe extern "win64" fn two() { TRAIL.store(TRAIL.load(SeqCst) * 10 + 2, SeqCst); }
    static FIRST: AtomicU32 = AtomicU32::new(0);
    static RAN: AtomicU32 = AtomicU32::new(0);
    unsafe extern "win64" fn early() { let _ = FIRST.compare_exchange(0, 1, SeqCst, SeqCst); RAN.fetch_add(1, SeqCst); }
    unsafe extern "win64" fn late() { let _ = FIRST.compare_exchange(0, 2, SeqCst, SeqCst); RAN.fetch_add(1, SeqCst); }
    unsafe extern "win64" fn fails() -> i32 { 7 }
    unsafe extern "win64" fn fine() -> i32 { TRAIL.store(TRAIL.load(SeqCst) * 10 + 5, SeqCst); 0 }
    unsafe extern "win64" fn by_int(a: *const c_void, b: *const c_void) -> i32 {
        unsafe { (*(a as *const i32)).cmp(&*(b as *const i32)) as i32 }
    }

    #[test]
    fn the_runtime_starts_ends_sorts_and_keeps_errno_as_windows_code_expects() {
        unsafe {
            // Initializers in order, nulls skipped; a failing one stops the walk.
            let list = [Some(one as Void), None, Some(two as Void)];
            initterm(list.as_ptr(), list.as_ptr().add(3));
            assert_eq!(TRAIL.swap(0, SeqCst), 12);
            let list = [Some(fine as Int), Some(fails as Int), Some(fine as Int)];
            assert_eq!(initterm_e(list.as_ptr(), list.as_ptr().add(3)), 7);
            assert_eq!(TRAIL.swap(0, SeqCst), 5, "nothing after the failure ran");
            // An image's exit list runs last in, first out, and is empty after.
            let mut t = std::mem::zeroed::<OnExit>();
            assert_eq!(initialize_onexit_table(&mut t), 0);
            for i in 0..40 {
                assert_eq!(register_onexit_function(&mut t, Some(if i == 39 { late } else { early })), 0);
            }
            assert_eq!(execute_onexit_table(&mut t), 0);
            assert_eq!((FIRST.load(SeqCst), RAN.load(SeqCst)), (2, 40), "the last registered ran first, and all forty ran");
            assert!(t.first.is_null());
            // errno through its address is the thread's own.
            *errno() = 34;
            let mut v = 0;
            assert_eq!((get_errno(&mut v), v), (0, 34));
            assert_eq!(std::thread::spawn(|| ERRNO.with(|e| e.get())).join().unwrap(), 0);
            // Sorting and searching by the caller's comparison.
            let mut a = [5i32, -3, 9, 0, 9, 2];
            qsort(a.as_mut_ptr() as *mut u8, a.len(), 4, by_int);
            assert_eq!(a, [-3, 0, 2, 5, 9, 9]);
            let found = bsearch(&5i32 as *const i32 as _, a.as_ptr() as _, a.len(), 4, by_int) as *const i32;
            assert_eq!(found, &a[3] as *const i32);
            assert!(bsearch(&4i32 as *const i32 as _, a.as_ptr() as _, a.len(), 4, by_int).is_null());
            // Microsoft's generator: the known first values from seed 1.
            srand(1);
            assert_eq!((rand(), rand(), rand()), (41, 18467, 6334));
            let (mut x, mut y) = (0, 0);
            assert_eq!((rand_s(&mut x), rand_s(&mut y), rand_s(std::ptr::null_mut())), (0, 0, EINVAL));
            assert_ne!(x, y);
            let mut t = 0;
            let now = time64(&mut t);
            assert!(now == t && now > 1_700_000_000 && time64(std::ptr::null_mut()) >= now);
        }
    }
}
