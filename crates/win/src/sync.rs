//! The locks code built for Windows keeps in its own memory: critical sections, slim locks,
//! condition variables and run-once blocks. Each is the caller's structure, used in place, and
//! waits in the kernel only when contended (a futex on a word of the structure).

use std::sync::atomic::{AtomicI32, AtomicU32, Ordering::*};

extern "C" {
    fn syscall(n: i64, ...) -> i64;
}
const SYS_FUTEX: i64 = 202;
const WAIT: i32 = 128; // FUTEX_WAIT | FUTEX_PRIVATE
const WAKE: i32 = 129; // FUTEX_WAKE | FUTEX_PRIVATE

/// Sleep while `*word == seen`, at most `ms` (None: until woken). False: the time ran out.
pub(crate) fn futex_wait(word: &AtomicU32, seen: u32, ms: Option<u32>) -> bool {
    let ts = ms.map(|m| [(m / 1000) as i64, (m % 1000) as i64 * 1_000_000]);
    let p = ts.as_ref().map_or(std::ptr::null(), |t| t.as_ptr());
    let r = unsafe { syscall(SYS_FUTEX, word.as_ptr(), WAIT, seen, p) };
    // ETIMEDOUT is 110; a wake, a changed word and an interrupted sleep all mean "look again".
    !(r == -1 && std::io::Error::last_os_error().raw_os_error() == Some(110))
}
pub(crate) fn futex_wake(word: &AtomicU32, n: i32) {
    unsafe { syscall(SYS_FUTEX, word.as_ptr(), WAKE, n) };
}

/// A lock in one word: 0 free, 1 held, 2 held with someone asleep on it.
fn lock(word: &AtomicU32) {
    for _ in 0..100 {
        if word.compare_exchange_weak(0, 1, Acquire, Relaxed).is_ok() {
            return;
        }
        std::hint::spin_loop();
    }
    while word.swap(2, Acquire) != 0 {
        futex_wait(word, 2, None);
    }
}
fn try_lock(word: &AtomicU32) -> bool {
    word.compare_exchange(0, 1, Acquire, Relaxed).is_ok()
}
fn unlock(word: &AtomicU32) {
    if word.swap(0, Release) == 2 {
        futex_wake(word, 1);
    }
}

/// CRITICAL_SECTION, at Windows' size and offsets; `lock` is where Windows keeps its count.
#[repr(C)]
pub struct CriticalSection {
    debug: usize,
    lock: AtomicU32,
    depth: AtomicI32,
    owner: AtomicU32,
    _owner_high: u32,
    semaphore: usize,
    spin: usize,
}

fn me() -> u32 {
    unsafe { crate::process::GetCurrentThreadId() }
}

#[no_mangle]
pub unsafe extern "win64" fn InitializeCriticalSection(cs: *mut CriticalSection) {
    unsafe { std::ptr::write_bytes(cs, 0, 1) };
}
#[no_mangle]
pub unsafe extern "win64" fn InitializeCriticalSectionAndSpinCount(cs: *mut CriticalSection, _spin: u32) -> i32 {
    unsafe { std::ptr::write_bytes(cs, 0, 1) };
    1
}
#[no_mangle]
pub unsafe extern "win64" fn InitializeCriticalSectionEx(cs: *mut CriticalSection, _spin: u32, _flags: u32) -> i32 {
    unsafe { std::ptr::write_bytes(cs, 0, 1) };
    1
}
#[no_mangle]
pub unsafe extern "win64" fn DeleteCriticalSection(cs: *mut CriticalSection) {
    unsafe { std::ptr::write_bytes(cs, 0, 1) };
}
#[no_mangle]
pub unsafe extern "win64" fn EnterCriticalSection(cs: *mut CriticalSection) {
    let (cs, me) = (unsafe { &*cs }, me());
    if cs.owner.load(Relaxed) == me {
        cs.depth.fetch_add(1, Relaxed);
        return;
    }
    lock(&cs.lock);
    cs.owner.store(me, Relaxed);
    cs.depth.store(1, Relaxed);
}
#[no_mangle]
pub unsafe extern "win64" fn TryEnterCriticalSection(cs: *mut CriticalSection) -> i32 {
    let (cs, me) = (unsafe { &*cs }, me());
    if cs.owner.load(Relaxed) == me {
        cs.depth.fetch_add(1, Relaxed);
        return 1;
    }
    if !try_lock(&cs.lock) {
        return 0;
    }
    cs.owner.store(me, Relaxed);
    cs.depth.store(1, Relaxed);
    1
}
#[no_mangle]
pub unsafe extern "win64" fn LeaveCriticalSection(cs: *mut CriticalSection) {
    let cs = unsafe { &*cs };
    if cs.depth.fetch_sub(1, Relaxed) == 1 {
        cs.owner.store(0, Relaxed);
        unlock(&cs.lock);
    }
}

/// A slim lock is one pointer-sized word; its low half is the lock here. (Only the exclusive
/// side is asked for by the game's libraries; the shared side is owed.)
#[no_mangle]
pub unsafe extern "win64" fn InitializeSRWLock(l: *mut usize) {
    unsafe { *l = 0 };
}
#[no_mangle]
pub unsafe extern "win64" fn AcquireSRWLockExclusive(l: *mut usize) {
    lock(unsafe { &*(l as *const AtomicU32) });
}
#[no_mangle]
pub unsafe extern "win64" fn TryAcquireSRWLockExclusive(l: *mut usize) -> u8 {
    try_lock(unsafe { &*(l as *const AtomicU32) }) as u8
}
#[no_mangle]
pub unsafe extern "win64" fn ReleaseSRWLockExclusive(l: *mut usize) {
    unlock(unsafe { &*(l as *const AtomicU32) });
}

/// A condition variable is one pointer-sized word; its low half counts the wakes here, so a
/// wake between the caller's unlock and its sleep is never lost.
#[no_mangle]
pub unsafe extern "win64" fn InitializeConditionVariable(cv: *mut usize) {
    unsafe { *cv = 0 };
}
#[no_mangle]
pub unsafe extern "win64" fn WakeConditionVariable(cv: *mut usize) {
    let w = unsafe { &*(cv as *const AtomicU32) };
    w.fetch_add(1, Release);
    futex_wake(w, 1);
}
#[no_mangle]
pub unsafe extern "win64" fn WakeAllConditionVariable(cv: *mut usize) {
    let w = unsafe { &*(cv as *const AtomicU32) };
    w.fetch_add(1, Release);
    futex_wake(w, i32::MAX);
}
const ERROR_TIMEOUT: u32 = 1460;
fn sleep_on(cv: *mut usize, ms: u32, release: impl FnOnce(), take: impl FnOnce()) -> i32 {
    let w = unsafe { &*(cv as *const AtomicU32) };
    let seen = w.load(Acquire);
    release();
    let woken = futex_wait(w, seen, (ms != u32::MAX).then_some(ms));
    take();
    if !woken {
        crate::fail(ERROR_TIMEOUT);
    }
    woken as i32
}
/// The critical section is held once by the caller, as Windows requires.
#[no_mangle]
pub unsafe extern "win64" fn SleepConditionVariableCS(cv: *mut usize, cs: *mut CriticalSection, ms: u32) -> i32 {
    sleep_on(cv, ms, || unsafe { LeaveCriticalSection(cs) }, || unsafe { EnterCriticalSection(cs) })
}
#[no_mangle]
pub unsafe extern "win64" fn SleepConditionVariableSRW(cv: *mut usize, l: *mut usize, ms: u32, _flags: u32) -> i32 {
    sleep_on(cv, ms, || unsafe { ReleaseSRWLockExclusive(l) }, || unsafe { AcquireSRWLockExclusive(l) })
}

type Once = unsafe extern "win64" fn(*mut usize, usize, *mut usize) -> i32;
/// A run-once block: its word is 0 before, 1 while one thread runs the function, 2 after a
/// run that answered true. A run that answers false leaves it to be tried again.
#[no_mangle]
pub unsafe extern "win64" fn InitOnceExecuteOnce(once: *mut usize, f: Once, param: usize, context: *mut usize) -> i32 {
    let w = unsafe { &*(once as *const AtomicU32) };
    loop {
        match w.compare_exchange(0, 1, Acquire, Acquire) {
            Ok(_) => {
                let ok = unsafe { f(once, param, context) } != 0;
                w.store(if ok { 2 } else { 0 }, Release);
                futex_wake(w, i32::MAX);
                return ok as i32;
            }
            Err(2) => return 1,
            Err(_) => {
                futex_wait(w, 1, None);
            }
        }
    }
}

#[cfg(test)]
#[allow(unused_unsafe)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    static RUNS: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "win64" fn once(_o: *mut usize, param: usize, _c: *mut usize) -> i32 {
        RUNS.fetch_add(1, SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(10));
        param as i32
    }

    #[test]
    fn the_in_place_locks_exclude_recurse_wake_and_run_once() {
        assert_eq!(std::mem::size_of::<CriticalSection>(), 40);
        unsafe {
            // A critical section excludes other threads and lets its owner in again.
            static mut CS: CriticalSection = unsafe { std::mem::zeroed() };
            static mut SUM: u64 = 0;
            let cs = &raw mut CS;
            InitializeCriticalSectionAndSpinCount(cs, 4000);
            EnterCriticalSection(cs);
            assert_eq!(TryEnterCriticalSection(cs), 1, "its owner again");
            LeaveCriticalSection(cs);
            let other = std::thread::spawn(|| unsafe { TryEnterCriticalSection(&raw mut CS) }).join().unwrap();
            assert_eq!(other, 0, "held: another thread is refused");
            LeaveCriticalSection(cs);
            let threads: Vec<_> = (0..8).map(|_| std::thread::spawn(|| for _ in 0..20_000 {
                unsafe {
                    EnterCriticalSection(&raw mut CS);
                    SUM += 1;
                    LeaveCriticalSection(&raw mut CS);
                }
            })).collect();
            threads.into_iter().for_each(|t| t.join().unwrap());
            assert_eq!({ SUM }, 160_000);
            // A slim lock, exclusive.
            static mut SRW: usize = 0;
            AcquireSRWLockExclusive(&raw mut SRW);
            assert_eq!(TryAcquireSRWLockExclusive(&raw mut SRW), 0, "not recursive");
            ReleaseSRWLockExclusive(&raw mut SRW);
            assert_eq!(TryAcquireSRWLockExclusive(&raw mut SRW), 1);
            // A condition variable: a timed sleep ends false; a wake ends it true, lock held again.
            static mut CV: usize = 0;
            static mut READY: bool = false;
            let t0 = std::time::Instant::now();
            assert_eq!(SleepConditionVariableSRW(&raw mut CV, &raw mut SRW, 30, 0), 0);
            assert!(t0.elapsed().as_millis() >= 30 && crate::process::GetLastError() == ERROR_TIMEOUT);
            let waker = std::thread::spawn(|| unsafe {
                AcquireSRWLockExclusive(&raw mut SRW);
                READY = true;
                ReleaseSRWLockExclusive(&raw mut SRW);
                WakeAllConditionVariable(&raw mut CV);
            });
            while !READY {
                assert_eq!(SleepConditionVariableSRW(&raw mut CV, &raw mut SRW, 5000, 0), 1);
            }
            ReleaseSRWLockExclusive(&raw mut SRW);
            waker.join().unwrap();
            // Run once: a failed run is tried again; many threads at once run it one time.
            static mut ONCE: usize = 0;
            assert_eq!(InitOnceExecuteOnce(&raw mut ONCE, once, 0, std::ptr::null_mut()), 0);
            let threads: Vec<_> = (0..6).map(|_| std::thread::spawn(|| unsafe { InitOnceExecuteOnce(&raw mut ONCE, once, 1, std::ptr::null_mut()) })).collect();
            assert!(threads.into_iter().all(|t| t.join().unwrap() == 1));
            assert_eq!(RUNS.load(SeqCst), 2, "the failed run, then one");
        }
    }
}
