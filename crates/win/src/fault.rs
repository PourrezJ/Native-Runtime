//! What a fault in Windows-built code looks like from here: the system's signal, where the
//! code was, and what called it. Without this a native run that takes the game's own trap ends
//! with the shell's one line and no place.
//!
//! This is the report only. Handing a fault to the handlers a program registered (Windows'
//! vectored and structured exception handling) is not written: every fault caught here ends
//! the run.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

extern "C" {
    fn sigaction(signal: i32, new: *const Action, old: *mut Action) -> i32;
    fn sigaltstack(new: *const [usize; 3], old: *mut [usize; 3]) -> i32;
    fn write(fd: i32, buf: *const c_void, n: usize) -> isize;
    fn _exit(code: i32) -> !;
}

/// The C library's `struct sigaction` on x86-64 Linux: the handler, the mask of signals held
/// while it runs, the flags, the restorer.
#[repr(C)]
struct Action {
    handler: usize,
    mask: [u64; 16],
    flags: u64,
    restorer: usize,
}
const SA_SIGINFO: u64 = 4;
const SA_ONSTACK: u64 = 0x0800_0000;
const SA_NODEFER: u64 = 0x4000_0000;
/// The faults reported: illegal instruction, trap (a breakpoint the code asked for), bus
/// error, arithmetic, and an access to memory that is not there or not allowed.
const SIGNALS: [(i32, &str); 5] = [(4, "an illegal instruction"), (5, "a breakpoint (a trap the code asked for)"), (7, "a bus error"), (8, "an arithmetic fault"), (11, "an access violation")];

/// A code address by the image holding it, when a registered function table covers it:
/// `image at <base>+<offset>`; else the bare address.
pub fn place(at: usize) -> String {
    let mut base = 0usize;
    if unsafe { !crate::unwind::RtlLookupFunctionEntry(at, &mut base, 0).is_null() } {
        format!("image {base:#x}+{:#x}", at - base)
    } else {
        format!("{at:#x}")
    }
}

/// The fault's first line, built in a buffer on the stack: "FAULT signal <n> at <rip> touching
/// <address> rsp <rsp> thread <id>", numbers in hexadecimal but the signal and the thread.
unsafe fn first_line(signal: i32, rip: usize, touched: usize, rsp: usize) {
    let mut buf = [0u8; 160];
    let mut n = 0;
    let mut put = |s: &[u8]| {
        for &b in s {
            if n < buf.len() {
                buf[n] = b;
                n += 1;
            }
        }
    };
    let hex = |v: usize| {
        let mut d = [0u8; 18];
        d[0] = b'0';
        d[1] = b'x';
        for i in 0..16 {
            let x = (v >> (60 - 4 * i)) & 15;
            d[2 + i] = if x < 10 { b'0' + x as u8 } else { b'a' + x as u8 - 10 };
        }
        d
    };
    let dec = |v: u64| {
        let mut d = [b' '; 20];
        let mut v = v;
        let mut i = 20;
        loop {
            i -= 1;
            d[i] = b'0' + (v % 10) as u8;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        (d, i)
    };
    put(b"FAULT signal ");
    let (d, i) = dec(signal as u64);
    put(&d[i..]);
    put(b" at ");
    put(&hex(rip));
    put(b" touching ");
    put(&hex(touched));
    put(b" rsp ");
    put(&hex(rsp));
    put(b" thread ");
    let (d, i) = dec(unsafe { crate::process::GetCurrentThreadId() } as u64);
    put(&d[i..]);
    put(b"\n");
    unsafe { write(2, buf.as_ptr() as *const c_void, n) };
}

/// The addresses on a stack that lie in registered functions: the callers, most recent first,
/// with whatever stale return addresses the frames still hold (no unwind data is applied).
pub fn callers(stack: &[usize], most: usize) -> Vec<usize> {
    stack.iter().copied().filter(|&v| unsafe { !crate::unwind::RtlLookupFunctionEntry(v, std::ptr::null_mut(), 0).is_null() }).take(most).collect()
}

/// The access hook (`set_access_hook`): 0, or a `fn(address, write, rip) -> bool`.
static ACCESS_HOOK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// `hook(address touched, whether a write, the instruction's address)` is asked first at every
/// access violation: true when it made the access allowed (a page it had protected to be told of
/// its first touch), and the instruction then runs again; false, and the fault is reported as
/// any other. It runs in the signal handler, on the faulting thread: it must not take a lock the
/// faulting code may hold. The handlers our own crates register by Windows' name
/// (AddVectoredExceptionHandler, the facade's) are reached this way; the game's are not.
pub fn set_access_hook(hook: fn(usize, bool, usize) -> bool) {
    ACCESS_HOOK.store(hook as usize, SeqCst);
}

unsafe extern "C" fn caught(signal: i32, info: *const [usize; 4], context: *const [usize; 64]) {
    // The saved registers start at word 5 of the context: r8..r15, rdi, rsi, rbp, rbx, rdx,
    // rax, rcx, rsp, rip, eflags, cs/gs/fs, the page fault's error code (bit 1: a write).
    let r = unsafe { &(&(*context))[5..] };
    let (rsp, rip) = (r[15], r[16]);
    let hook = ACCESS_HOOK.load(SeqCst);
    if signal == 11 && hook != 0 {
        let hook: fn(usize, bool, usize) -> bool = unsafe { std::mem::transmute(hook) };
        if hook(unsafe { (&(*info))[2] }, r[19] & 2 != 0, rip) {
            return;
        }
    }
    static ONCE: AtomicBool = AtomicBool::new(false);
    if ONCE.swap(true, SeqCst) {
        // A second fault while reporting the first: nothing more can be said.
        unsafe { _exit(128 + signal) };
    }
    // First a line made with no allocation and no lock (the report below allocates, and a fault
    // on an exhausted stack or in the allocator would lose it): the signal, the place, the
    // address touched, the stack pointer and the thread.
    unsafe { first_line(signal, rip, (&(*info))[2], rsp) };
    let what = SIGNALS.iter().find(|s| s.0 == signal).map_or("a fault", |s| s.1);
    let mut text = format!("FAULT {what} (signal {signal}) at {}", place(rip));
    if matches!(signal, 7 | 11) {
        // siginfo: the signal, the error, the code, then (for these two) the address touched.
        text += &format!(", touching {:#x}", unsafe { (&(*info))[2] });
    }
    text += &format!("\n  rax {:#x} rcx {:#x} rdx {:#x} r8 {:#x} r9 {:#x} rsp {rsp:#x}\n", r[13], r[14], r[12], r[0], r[1]);
    // The stack is read only as far as the system says it is mapped and readable.
    let readable = std::fs::read_to_string("/proc/self/maps").ok().and_then(|m| {
        m.lines().find_map(|l| {
            let (a, b) = l.split_ascii_whitespace().next()?.split_once('-')?;
            let (a, b) = (usize::from_str_radix(a, 16).ok()?, usize::from_str_radix(b, 16).ok()?);
            (a <= rsp && rsp < b && l.split_ascii_whitespace().nth(1)?.starts_with('r')).then_some(b)
        })
    });
    if let Some(end) = readable {
        let words = ((end - rsp) / 8).min(4096);
        let stack = unsafe { std::slice::from_raw_parts(rsp as *const usize, words) };
        for (i, c) in callers(stack, 16).iter().enumerate() {
            text += &format!("  {i:2} {}\n", place(*c));
        }
    }
    // `ONYX_FAULT_DUMP=<address>,<bytes>` (hexadecimal): that memory as it is at the fault,
    // for reading a name or a record the faulting code had in hand. Read only if readable.
    if let Some((at, n)) = std::env::var("ONYX_FAULT_DUMP").ok().and_then(|v| {
        let (a, n) = v.split_once(',')?;
        Some((usize::from_str_radix(a.trim_start_matches("0x"), 16).ok()?, usize::from_str_radix(n.trim_start_matches("0x"), 16).ok()?))
    }) {
        let mut info = crate::memory::Info::default();
        let ok = unsafe { crate::memory::VirtualQuery(at, &mut info, 48) } != 0 && info.state == crate::memory::MEM_COMMIT && info.protect & 0xff != 1 && at + n <= info.base + info.size;
        if ok {
            let bytes = unsafe { std::slice::from_raw_parts(at as *const u8, n.min(512)) };
            let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
            let shown: String = bytes.iter().map(|&b| if (32..127).contains(&b) { b as char } else { '.' }).collect();
            text += &format!("  memory at {at:#x}: {}\n  as text: {shown}\n", hex.join(" "));
        } else {
            text += &format!("  memory at {at:#x}: not readable\n");
        }
    }
    unsafe {
        write(2, text.as_ptr() as *const c_void, text.len());
        _exit(128 + signal)
    }
}

/// Catch the faults listed above on every thread of the process and report them (once: the
/// run ends with the fault's report). Each handler runs on a stack of its own, so a fault from
/// a stack overflow is reported too; the stack is this thread's, set for threads made later by
/// `enter_thread`.
pub fn install() {
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.swap(true, SeqCst) {
        return;
    }
    enter_thread();
    for (signal, _) in SIGNALS {
        unsafe { on_signal(signal, caught as *const c_void as usize, SA_SIGINFO | SA_ONSTACK | SA_NODEFER) };
    }
}

/// `handler` (taking the signal, its information and the interrupted context) installed for
/// `signal` with `flags`, no other signal held while it runs.
pub(crate) unsafe fn on_signal(signal: i32, handler: usize, flags: u64) {
    let a = Action { handler, mask: [0; 16], flags, restorer: 0 };
    unsafe { sigaction(signal, &a, std::ptr::null_mut()) };
}

/// A stack for the calling thread's fault handler (64 KiB, kept for the thread's life).
pub fn enter_thread() {
    thread_local! {
        static STACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    if STACK.with(|s| s.replace(true)) {
        return;
    }
    let size = 64 << 10;
    let stack = Box::leak(vec![0u8; size].into_boxed_slice());
    // stack_t: the base, the flags, the size.
    unsafe { sigaltstack(&[stack.as_mut_ptr() as usize, 0, size], std::ptr::null_mut()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_address_is_named_by_its_image_and_a_stack_gives_its_callers() {
        let table: &'static [crate::unwind::Entry] = Box::leak(Box::new([crate::unwind::Entry { begin: 0x1000, end: 0x1800, unwind: 0 }]));
        let base = 0x7ace_0000_0000usize;
        unsafe { crate::unwind::RtlAddFunctionTable(table.as_ptr() as usize, 1, base as u64) };
        assert_eq!(place(base + 0x1234), format!("image {base:#x}+0x1234"));
        assert_eq!(place(base + 0x1800), format!("{:#x}", base + 0x1800), "outside every function: the bare address");
        let stack = [7, base + 0x1010, 0xdead_beef, base + 0x17ff, base + 0x2000, base + 0x1020];
        assert_eq!(callers(&stack, 2), [base + 0x1010, base + 0x17ff], "in stack order, at most the count asked");
        assert_eq!(callers(&stack, 9).len(), 3);
    }

    /// The report itself, in a child process: this test binary run again takes a trap on
    /// purpose, and its standard error names the fault.
    #[test]
    fn a_trap_ends_the_process_with_its_report() {
        if std::env::var_os("WIN_FAULT_TEST_CHILD").is_some() {
            install();
            unsafe { std::arch::asm!("int3") };
            unreachable!();
        }
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "fault::tests::a_trap_ends_the_process_with_its_report", "--nocapture"])
            .env("WIN_FAULT_TEST_CHILD", "1")
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(128 + 5), "{err}");
        assert!(err.contains("FAULT a breakpoint (a trap the code asked for) (signal 5) at 0x") && err.contains("rsp 0x"), "{err}");
    }
}
