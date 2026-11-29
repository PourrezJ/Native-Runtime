//! The thread block (TEB) and thread-local storage, as code compiled for Windows reads them.
//!
//! Such code reaches its thread-local variables with no call: `gs:[0x58]` is the thread's
//! vector of blocks, and the image's index word picks its block. On Windows the loader owns
//! that vector (and the runtime has to trade slots with it); on Linux nothing uses the gs base,
//! so the block and the vector are ours: each thread that runs Windows-built code gets a block
//! here (`enter`), with one storage block per registered image (`register`).

use std::cell::Cell;
use std::sync::Mutex;

extern "C" {
    fn syscall(n: i64, ...) -> i64;
}
const SYS_ARCH_PRCTL: i64 = 158;
const ARCH_SET_GS: i64 = 0x1001;
const ARCH_GET_GS: i64 = 0x1004;

/// Slots in a thread's vector (Windows' own first vector has 64; its expansion 1024).
pub const SLOTS: usize = 1088;

/// The fields of Windows' thread block that are filled here, at Windows' offsets.
#[repr(C, align(64))]
struct Teb {
    _seh: usize,       // 0x00
    stack_base: usize, // 0x08
    stack_limit: usize, // 0x10
    _a: [usize; 3],    // 0x18
    this: usize,       // 0x30: the block's own address
    _b: usize,         // 0x38
    process: usize,    // 0x40
    thread: usize,     // 0x48
    _c: usize,         // 0x50
    vector: usize,     // 0x58: the storage blocks, by slot
    peb: usize,        // 0x60
    last_error: u32,   // 0x68
    _d: u32,
    blocks: [usize; SLOTS],
}

/// One image's storage template: its initial bytes, the zeroed tail's length, its alignment.
#[derive(Clone)]
struct Template {
    slot: usize,
    bytes: Vec<u8>,
    zero: usize,
    align: usize,
}

struct State {
    templates: Vec<Template>,
    /// Every live thread's block (as an address: the blocks never move).
    threads: Vec<usize>,
}

static STATE: Mutex<State> = Mutex::new(State { templates: Vec::new(), threads: Vec::new() });

thread_local! {
    static MINE: Cell<usize> = const { Cell::new(0) };
}

fn block_for(t: &Template) -> usize {
    let size = (t.bytes.len() + t.zero).max(1);
    let layout = std::alloc::Layout::from_size_align(size, t.align.max(16)).unwrap();
    let p = unsafe { std::alloc::alloc_zeroed(layout) };
    unsafe { std::ptr::copy_nonoverlapping(t.bytes.as_ptr(), p, t.bytes.len()) };
    p as usize
}

/// An image's storage: every thread that has a block gets this image's, and so will every
/// thread that enters later. `want`: the slot it must have (the game's exe is compiled for
/// slot 0 wherever it reads its index as a constant); None: the lowest free slot. The slot
/// given, or an error when `want` is taken.
pub fn register(bytes: &[u8], zero: usize, align: usize, want: Option<usize>) -> Result<usize, String> {
    let mut s = STATE.lock().unwrap();
    let taken = |s: &State, k: usize| s.templates.iter().any(|t| t.slot == k);
    let slot = match want {
        Some(k) if taken(&s, k) || k >= SLOTS => return Err(format!("thread-local slot {k} is taken")),
        Some(k) => k,
        // Slot 0 is kept for an image that asks for it by number.
        None => (1..SLOTS).find(|&k| !taken(&s, k)).ok_or("no thread-local slot left")?,
    };
    let t = Template { slot, bytes: bytes.to_vec(), zero, align };
    for &teb in &s.threads {
        unsafe { (*(teb as *mut Teb)).blocks[slot] = block_for(&t) };
    }
    s.templates.push(t);
    Ok(slot)
}

/// The calling thread's block, made at the first call on the thread and set as its gs base.
/// Every thread must pass here before it runs code built for Windows: Linux hands a new thread
/// its maker's gs base, so without this it would read and write its maker's storage.
pub fn enter() -> usize {
    let mine = MINE.with(|m| m.get());
    if mine != 0 {
        return mine;
    }
    let mut s = STATE.lock().unwrap();
    let teb = Box::leak(Box::new(Teb {
        _seh: usize::MAX, stack_base: 0, stack_limit: 0, _a: [0; 3], this: 0, _b: 0,
        process: std::process::id() as usize, thread: unsafe { crate::process::GetCurrentThreadId() } as usize,
        _c: 0, vector: 0, peb: 0, last_error: 0, _d: 0, blocks: [0; SLOTS],
    }));
    let at = teb as *mut Teb as usize;
    teb.this = at;
    teb.vector = teb.blocks.as_ptr() as usize;
    // The stack as this thread has it now: its limits are not read by anything written yet.
    let here = &at as *const usize as usize;
    (teb.stack_base, teb.stack_limit) = (here.next_multiple_of(0x1_0000), here.saturating_sub(0x10_0000));
    for t in &s.templates {
        teb.blocks[t.slot] = block_for(t);
    }
    s.threads.push(at);
    drop(s);
    unsafe { syscall(SYS_ARCH_PRCTL, ARCH_SET_GS, at) };
    MINE.with(|m| m.set(at));
    // A thread that runs Windows-built code can fault in it: its fault report needs a stack.
    crate::fault::enter_thread();
    at
}

/// The gs base of the calling thread.
pub fn gs_base() -> usize {
    let mut at = 0usize;
    unsafe { syscall(SYS_ARCH_PRCTL, ARCH_GET_GS, &mut at as *mut usize) };
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Windows-built code does to read a thread-local: `mov rax, gs:[0x58]`, then the
    /// slot, then the variable's offset.
    fn read_as_windows_code(slot: usize, offset: usize) -> u8 {
        let vector: usize;
        unsafe { std::arch::asm!("mov {}, gs:[0x58]", out(reg) vector, options(nostack, readonly)) };
        unsafe { *((*((vector + 8 * slot) as *const usize) + offset) as *const u8) }
    }

    #[test]
    fn each_thread_reads_its_own_storage_through_gs_as_windows_code_does() {
        assert_eq!(std::mem::offset_of!(Teb, this), 0x30);
        assert_eq!(std::mem::offset_of!(Teb, vector), 0x58);
        assert_eq!(std::mem::offset_of!(Teb, last_error), 0x68);
        let slot = register(&[1, 2, 3, 4], 12, 16, None).unwrap();
        assert!(slot >= 1, "slot 0 is only given when asked for by number");
        let teb = enter();
        assert_eq!((gs_base(), enter()), (teb, teb), "one block a thread, set as its gs base");
        let own: usize;
        unsafe { std::arch::asm!("mov {}, gs:[0x30]", out(reg) own, options(nostack, readonly)) };
        assert_eq!(own, teb);
        assert_eq!((read_as_windows_code(slot, 2), read_as_windows_code(slot, 9)), (3, 0), "the template, then the zeroed tail");
        // A write on this thread is not seen by another, which starts from the template.
        let vector: usize;
        unsafe { std::arch::asm!("mov {}, gs:[0x58]", out(reg) vector, options(nostack, readonly)) };
        unsafe { *(*((vector + 8 * slot) as *const usize) as *mut u8) = 99 };
        std::thread::spawn(move || {
            assert_eq!(gs_base(), teb, "a new thread starts with its maker's gs base: it must enter before any Windows-built code");
            assert_ne!(enter(), teb);
            assert_eq!(read_as_windows_code(slot, 0), 1);
        })
        .join()
        .unwrap();
        assert_eq!(read_as_windows_code(slot, 0), 99);
        // An image registered after a thread entered reaches that thread too.
        let late = register(&[7], 0, 16, None).unwrap();
        assert_ne!(late, slot);
        assert_eq!(read_as_windows_code(late, 0), 7);
        // A slot asked for by number is given once.
        let zero = register(&[5], 0, 16, Some(0));
        assert!(zero == Ok(0) || zero.is_err(), "slot 0 once in the process");
        assert!(register(&[5], 0, 16, Some(slot)).is_err());
    }
}
