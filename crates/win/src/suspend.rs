//! Holding another thread still and reading its registers: SuspendThread, ResumeThread (of a
//! thread suspended so) and GetThreadContext, as the runtime's stack reports use them (a thread
//! held while its stack is walked).
//!
//! Linux has no call that stops one thread of a process, so the thread is asked to stop itself:
//! a signal of our own (`signal`) is sent to it (tgkill); its handler, running on that thread,
//! copies the registers the kernel saved for it (the interrupted place) into a slot, says it is
//! parked, and waits on a futex until it is let go. So a held thread runs nothing of its own,
//! and its registers are those of the place it was stopped at. Windows' suspend count is kept
//! per thread: the thread runs again when every SuspendThread has had its ResumeThread.
//!
//! What a held thread may have been holding stays held: a caller must not need a lock the held
//! thread could own, as on Windows. Every call here reaches a held thread's slot without a lock
//! of the handle table (a held thread may be inside a call that holds it).
//!
//! NOT WRITTEN, each refused with its error: a thread suspending itself (ERROR_NOT_SUPPORTED);
//! GetThreadContext of a thread that is not held (ERROR_INVALID_PARAMETER), and the debug
//! registers (left as they were in the caller's record: Linux gives a thread no access to
//! another's). A thread that does not take the signal within two seconds (it blocks the
//! signal) is not held, and SuspendThread fails (ERROR_NOT_SUPPORTED).

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::*};
use std::sync::Mutex;

extern "C" {
    fn syscall(n: i64, ...) -> i64;
    fn getpid() -> i32;
    fn __libc_current_sigrtmin() -> i32;
}
const SYS_FUTEX: i64 = 202;
const SYS_TGKILL: i64 = 234;
const SYS_GETTID: i64 = 186;
const FUTEX_WAIT_PRIVATE: i64 = 128;
const FUTEX_WAKE_PRIVATE: i64 = 129;

const SA_SIGINFO: u64 = 4;
const SA_RESTART: u64 = 0x1000_0000;

const ERROR_NOT_SUPPORTED: u32 = 50;

/// A slot's states.
const FREE: u32 = 0;
/// The signal is sent; the thread has not taken it yet.
const ASKED: u32 = 1;
/// The thread's handler is copying its registers.
const COPYING: u32 = 2;
/// The thread waits in its handler until let go.
const PARKED: u32 = 3;
/// Let go: the handler returns, and frees the slot.
const GOING: u32 = 4;

/// One held thread: its system id, the handle it was suspended through, its suspend count, its
/// state, and the registers its handler found (the kernel's saved general registers, in its
/// order, and the processor's FXSAVE area).
struct Slot {
    tid: AtomicU32,
    handle: AtomicIsize,
    count: AtomicU32,
    state: AtomicU32,
    regs: UnsafeCell<[u64; 23]>,
    fx: UnsafeCell<[u8; 512]>,
    has_fx: AtomicU32,
}
struct Slots([Slot; 64]);
// The registers are written by the held thread while its slot is COPYING and read by others
// only once it is PARKED (the state's release and acquire order the two).
unsafe impl Sync for Slots {}

static SLOTS: Slots = Slots([const { Slot { tid: AtomicU32::new(0), handle: AtomicIsize::new(0), count: AtomicU32::new(0), state: AtomicU32::new(FREE), regs: UnsafeCell::new([0; 23]), fx: UnsafeCell::new([0; 512]), has_fx: AtomicU32::new(0) } }; 64]);
/// One suspender or resumer at a time (a slot's count and life are changed under it).
static CHANGING: Mutex<()> = Mutex::new(());

fn futex_wait(word: &AtomicU32, was: u32, timeout_ms: Option<u64>) {
    let t = timeout_ms.map(|ms| [(ms / 1000) as i64, ((ms % 1000) * 1_000_000) as i64]);
    let tp = t.as_ref().map_or(std::ptr::null(), |t| t as *const [i64; 2]);
    unsafe { syscall(SYS_FUTEX, word.as_ptr(), FUTEX_WAIT_PRIVATE, was as i64, tp, 0i64, 0i64) };
}
fn futex_wake(word: &AtomicU32) {
    unsafe { syscall(SYS_FUTEX, word.as_ptr(), FUTEX_WAKE_PRIVATE, i32::MAX as i64, 0i64, 0i64, 0i64) };
}

/// The signal a thread is asked to stop with: a real-time one past those the C library keeps.
fn signal() -> i32 {
    unsafe { __libc_current_sigrtmin() + 6 }
}

/// The handler, on the thread asked to stop: the registers into its slot, then parked until let go.
/// It takes no lock and allocates nothing (the thread may hold either where it was stopped).
unsafe extern "C" fn parked(_signal: i32, _info: *const u8, context: *const u8) {
    let me = unsafe { syscall(SYS_GETTID) } as u32;
    let Some(slot) = SLOTS.0.iter().find(|s| s.tid.load(Acquire) == me && s.state.load(Acquire) == ASKED) else { return };
    if slot.state.compare_exchange(ASKED, COPYING, AcqRel, Acquire).is_err() {
        return; // the suspender gave up waiting
    }
    if slot.tid.load(Acquire) != me {
        // The slot was given up and asked again for another thread between the two looks: it
        // is that thread's, and this signal a late one.
        slot.state.store(ASKED, Release);
        return;
    }
    // The kernel's ucontext: the saved general registers start at byte 40 (r8..r15, rdi, rsi,
    // rbp, rbx, rdx, rax, rcx, rsp, rip, eflags, cs/gs/fs, err, trapno, oldmask, cr2), then the
    // pointer to the FXSAVE area.
    unsafe {
        let gregs = context.add(40) as *const [u64; 23];
        *slot.regs.get() = *gregs;
        let fp = *(context.add(40 + 23 * 8) as *const *const [u8; 512]);
        if fp.is_null() {
            slot.has_fx.store(0, Relaxed);
        } else {
            *slot.fx.get() = *fp;
            slot.has_fx.store(1, Relaxed);
        }
    }
    slot.state.store(PARKED, Release);
    futex_wake(&slot.state);
    while slot.state.load(Acquire) == PARKED {
        futex_wait(&slot.state, PARKED, None);
    }
    slot.tid.store(0, Relaxed);
    slot.handle.store(0, Relaxed);
    slot.state.store(FREE, Release);
    futex_wake(&slot.state);
}

/// The handler, installed once.
fn installed() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        unsafe { crate::fault::on_signal(signal(), parked as *const () as usize, SA_SIGINFO | SA_RESTART) };
    });
}

/// The held slot of the thread suspended through `handle`, or of system id `tid` (0: by handle only).
fn held(handle: isize, tid: u32) -> Option<&'static Slot> {
    SLOTS.0.iter().find(|s| s.state.load(Acquire) == PARKED && (s.handle.load(Relaxed) == handle || (tid != 0 && s.tid.load(Relaxed) == tid)))
}

/// SuspendThread: the thread behind `h` is held (the module's text says how); the answer is its
/// suspend count before the call, or u32::MAX with the error.
#[no_mangle]
pub unsafe extern "win64" fn SuspendThread(h: isize) -> u32 {
    installed();
    let _one = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = held(h, 0) {
        return s.count.fetch_add(1, AcqRel);
    }
    let Some(tid) = crate::files::thread_id(h) else { return u32::MAX };
    if let Some(s) = held(0, tid) {
        return s.count.fetch_add(1, AcqRel);
    }
    if tid == unsafe { syscall(SYS_GETTID) } as u32 {
        crate::fail(ERROR_NOT_SUPPORTED);
        return u32::MAX;
    }
    // A free slot taken (GOING keeps every handler off it), filled, then asked: a handler finds
    // it only whole.
    let Some(slot) = SLOTS.0.iter().find(|s| s.state.compare_exchange(FREE, GOING, AcqRel, Acquire).is_ok()) else {
        crate::fail(ERROR_NOT_SUPPORTED);
        return u32::MAX;
    };
    slot.tid.store(tid, Release);
    slot.handle.store(h, Release);
    slot.count.store(0, Release);
    slot.state.store(ASKED, Release);
    if unsafe { syscall(SYS_TGKILL, getpid() as i64, tid as i64, signal() as i64) } != 0 {
        give_up(slot);
        crate::fail(crate::ERROR_INVALID_HANDLE);
        return u32::MAX;
    }
    let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        match slot.state.load(Acquire) {
            PARKED => break,
            ASKED if std::time::Instant::now() >= until => {
                // Not taken in time: given up, unless the handler took it this very moment.
                if give_up(slot) {
                    crate::fail(ERROR_NOT_SUPPORTED);
                    return u32::MAX;
                }
            }
            s => futex_wait(&slot.state, s, Some(10)),
        }
    }
    slot.count.store(1, Release);
    0
}

/// A slot still only asked is freed (a late signal then finds nothing to take); false when
/// its thread took it meanwhile.
fn give_up(slot: &Slot) -> bool {
    if slot.state.compare_exchange(ASKED, GOING, AcqRel, Acquire).is_err() {
        return false;
    }
    slot.tid.store(0, Release);
    slot.handle.store(0, Release);
    slot.state.store(FREE, Release);
    true
}

/// ResumeThread's part for a thread held here: its count less one, and at 0 it runs again. The
/// count before the call; None when the thread behind `h` is not held here.
pub(crate) fn resume(h: isize, tid: Option<u32>) -> Option<u32> {
    let _one = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
    let slot = held(h, tid.unwrap_or(0))?;
    let was = slot.count.fetch_sub(1, AcqRel);
    if was == 1 {
        slot.state.store(GOING, Release);
        futex_wake(&slot.state);
        // Its slot is free once the handler has left it.
        while slot.state.load(Acquire) == GOING {
            futex_wait(&slot.state, GOING, Some(10));
        }
    }
    Some(was)
}

/// GetThreadContext: the registers of a held thread, as Windows' CONTEXT lays them out, for
/// the parts its ContextFlags (at byte 0x30) ask: control (rip, rsp, rbp... the segment of code
/// and stack, the flags), integer (the other general registers), segments, floating point (the
/// FXSAVE area and MxCsr). 0 with ERROR_INVALID_PARAMETER for a thread that is not held.
#[no_mangle]
pub unsafe extern "win64" fn GetThreadContext(h: isize, context: *mut u8) -> i32 {
    let slot = match held(h, 0) {
        Some(s) => Some(s),
        None => crate::files::thread_id(h).and_then(|tid| held(0, tid)),
    };
    let Some(slot) = slot.filter(|_| !context.is_null()) else {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    };
    let g = unsafe { *slot.regs.get() };
    // The kernel's order: r8..r15 (0..7), rdi 8, rsi 9, rbp 10, rbx 11, rdx 12, rax 13, rcx 14,
    // rsp 15, rip 16, eflags 17, cs/gs/fs 18.
    let flags = unsafe { (context.add(0x30) as *const u32).read_unaligned() };
    let put = |at: usize, v: u64| unsafe { (context.add(at) as *mut u64).write_unaligned(v) };
    let put16 = |at: usize, v: u16| unsafe { (context.add(at) as *mut u16).write_unaligned(v) };
    const CONTROL: u32 = 0x10_0001;
    const INTEGER: u32 = 0x10_0002;
    const SEGMENTS: u32 = 0x10_0004;
    const FLOATING: u32 = 0x10_0008;
    if flags & CONTROL == CONTROL {
        put16(0x38, g[18] as u16); // SegCs
        put16(0x42, 0x2b); // SegSs: Linux's user stack segment
        unsafe { (context.add(0x44) as *mut u32).write_unaligned(g[17] as u32) }; // EFlags
        put(0x98, g[15]); // Rsp
        put(0xa0, g[10]); // Rbp
        put(0xf8, g[16]); // Rip
    }
    if flags & INTEGER == INTEGER {
        put(0x78, g[13]); // Rax
        put(0x80, g[14]); // Rcx
        put(0x88, g[12]); // Rdx
        put(0x90, g[11]); // Rbx
        put(0xa8, g[9]); // Rsi
        put(0xb0, g[8]); // Rdi
        for i in 0..8 {
            put(0xb8 + 8 * i, g[i]); // R8..R15
        }
    }
    if flags & SEGMENTS == SEGMENTS {
        put16(0x3a, 0); // SegDs: flat, as on Linux
        put16(0x3c, 0); // SegEs
        put16(0x3e, (g[18] >> 32) as u16); // SegFs
        put16(0x40, (g[18] >> 16) as u16); // SegGs
    }
    if flags & FLOATING == FLOATING && slot.has_fx.load(Relaxed) != 0 {
        let fx = unsafe { &*slot.fx.get() };
        unsafe { std::ptr::copy_nonoverlapping(fx.as_ptr(), context.add(0x100), 512) }; // FltSave
        unsafe { (context.add(0x34) as *mut u32).write_unaligned(u32::from_le_bytes(fx[24..28].try_into().unwrap())) }; // MxCsr
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU64};
    use std::sync::Arc;

    /// A thread that counts, held and let go: it stops counting while held (twice suspended, it
    /// runs again only after two resumes), and its registers are those of its own stack.
    #[test]
    fn a_running_thread_is_held_read_and_let_go() {
        let count = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel();
        let (c, s) = (count.clone(), stop.clone());
        let t = std::thread::spawn(move || {
            let here = 0u8;
            tx.send((unsafe { crate::process::GetCurrentThreadId() }, &here as *const u8 as usize)).unwrap();
            while !s.load(Relaxed) {
                c.fetch_add(1, Relaxed);
            }
        });
        let (tid, stack) = rx.recv().unwrap();
        unsafe {
            let h = crate::files::OpenThread(0x1f_ffff, 0, tid);
            assert!(h != 0);
            assert_eq!(GetThreadContext(h, [0u8; 1232].as_mut_ptr()), 0, "a thread not held has no context to give");
            assert_eq!(SuspendThread(h), 0);
            let a = count.load(Relaxed);
            std::thread::sleep(std::time::Duration::from_millis(50));
            assert_eq!(count.load(Relaxed), a, "held: it counts no more");
            let mut ctx = [0u8; 1232];
            (ctx.as_mut_ptr().add(0x30) as *mut u32).write_unaligned(0x10_000b);
            assert_eq!(GetThreadContext(h, ctx.as_mut_ptr()), 1);
            let rsp = u64::from_le_bytes(ctx[0x98..0xa0].try_into().unwrap()) as usize;
            let rip = u64::from_le_bytes(ctx[0xf8..0x100].try_into().unwrap());
            assert!(rip != 0 && rsp.abs_diff(stack) < 1 << 16, "rsp {rsp:#x} near the thread's own local at {stack:#x}");
            // A second hold through another handle: two resumes to run again.
            let h2 = crate::files::OpenThread(0x1f_ffff, 0, tid);
            assert_eq!((SuspendThread(h2), crate::files::ResumeThread(h)), (1, 2));
            std::thread::sleep(std::time::Duration::from_millis(20));
            assert_eq!(count.load(Relaxed), a, "still held once");
            assert_eq!(crate::files::ResumeThread(h2), 1);
            let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while count.load(Relaxed) == a && std::time::Instant::now() < until {
                std::thread::yield_now();
            }
            assert!(count.load(Relaxed) > a, "let go: it counts again");
            // The calling thread does not suspend itself here; a closed handle is no thread.
            let me = crate::files::OpenThread(0x1f_ffff, 0, crate::process::GetCurrentThreadId());
            assert_eq!((SuspendThread(me), crate::process::GetLastError()), (u32::MAX, ERROR_NOT_SUPPORTED));
            for x in [h, h2, me] {
                crate::files::CloseHandle(x);
            }
            assert_eq!(SuspendThread(h), u32::MAX);
        }
        stop.store(true, Relaxed);
        t.join().unwrap();
    }
}
