//! `windows::Win32::System::Diagnostics::Debug`: exceptions and stack walks. The structures
//! are Windows' own; the two functions are NOT yet working parts of the port, and say so.

use crate::Win32::Foundation::NTSTATUS;
use std::ffi::c_void;

newtypes! {
    CONTEXT_FLAGS(u32);
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EXCEPTION_POINTERS {
    pub ExceptionRecord: *mut EXCEPTION_RECORD,
    pub ContextRecord: *mut CONTEXT,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EXCEPTION_RECORD {
    pub ExceptionCode: NTSTATUS,
    pub ExceptionFlags: u32,
    pub ExceptionRecord: *mut EXCEPTION_RECORD,
    pub ExceptionAddress: *mut c_void,
    pub NumberParameters: u32,
    pub ExceptionInformation: [usize; 15],
}
impl Default for EXCEPTION_RECORD {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct M128A {
    pub Low: u64,
    pub High: i64,
}

/// The processor's floating-point and vector state as FXSAVE lays it out.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct XSAVE_FORMAT {
    pub ControlWord: u16,
    pub StatusWord: u16,
    pub TagWord: u8,
    pub Reserved1: u8,
    pub ErrorOpcode: u16,
    pub ErrorOffset: u32,
    pub ErrorSelector: u16,
    pub Reserved2: u16,
    pub DataOffset: u32,
    pub DataSelector: u16,
    pub Reserved3: u16,
    pub MxCsr: u32,
    pub MxCsr_Mask: u32,
    pub FloatRegisters: [M128A; 8],
    pub XmmRegisters: [M128A; 16],
    pub Reserved4: [u8; 96],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CONTEXT_0_0 {
    pub Header: [M128A; 2],
    pub Legacy: [M128A; 8],
    pub Xmm0: M128A,
    pub Xmm1: M128A,
    pub Xmm2: M128A,
    pub Xmm3: M128A,
    pub Xmm4: M128A,
    pub Xmm5: M128A,
    pub Xmm6: M128A,
    pub Xmm7: M128A,
    pub Xmm8: M128A,
    pub Xmm9: M128A,
    pub Xmm10: M128A,
    pub Xmm11: M128A,
    pub Xmm12: M128A,
    pub Xmm13: M128A,
    pub Xmm14: M128A,
    pub Xmm15: M128A,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union CONTEXT_0 {
    pub FltSave: XSAVE_FORMAT,
    pub Anonymous: CONTEXT_0_0,
}

/// A thread's registers at an exception, in Windows' x86-64 layout.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CONTEXT {
    pub P1Home: u64,
    pub P2Home: u64,
    pub P3Home: u64,
    pub P4Home: u64,
    pub P5Home: u64,
    pub P6Home: u64,
    pub ContextFlags: CONTEXT_FLAGS,
    pub MxCsr: u32,
    pub SegCs: u16,
    pub SegDs: u16,
    pub SegEs: u16,
    pub SegFs: u16,
    pub SegGs: u16,
    pub SegSs: u16,
    pub EFlags: u32,
    pub Dr0: u64,
    pub Dr1: u64,
    pub Dr2: u64,
    pub Dr3: u64,
    pub Dr6: u64,
    pub Dr7: u64,
    pub Rax: u64,
    pub Rcx: u64,
    pub Rdx: u64,
    pub Rbx: u64,
    pub Rsp: u64,
    pub Rbp: u64,
    pub Rsi: u64,
    pub Rdi: u64,
    pub R8: u64,
    pub R9: u64,
    pub R10: u64,
    pub R11: u64,
    pub R12: u64,
    pub R13: u64,
    pub R14: u64,
    pub R15: u64,
    pub Rip: u64,
    pub Anonymous: CONTEXT_0,
    pub VectorRegister: [M128A; 26],
    pub VectorControl: u64,
    pub DebugControl: u64,
    pub LastBranchToRip: u64,
    pub LastBranchFromRip: u64,
    pub LastExceptionToRip: u64,
    pub LastExceptionFromRip: u64,
}
impl Default for CONTEXT {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

// Windows' own sizes and the offsets a handler reads at: a wrong field above fails the build.
const _: () = assert!(size_of::<CONTEXT>() == 1232 && size_of::<XSAVE_FORMAT>() == 512 && size_of::<EXCEPTION_RECORD>() == 152);
const _: () = assert!(std::mem::offset_of!(CONTEXT, EFlags) == 0x44 && std::mem::offset_of!(CONTEXT, Rsp) == 0x98 && std::mem::offset_of!(CONTEXT, Rip) == 0xf8 && std::mem::offset_of!(CONTEXT, Anonymous) == 0x100);

/// A vectored exception handler: -1 to continue the faulting instruction, 0 to pass on.
pub type PVECTORED_EXCEPTION_HANDLER = Option<unsafe extern "system" fn(exceptioninfo: *mut EXCEPTION_POINTERS) -> i32>;

/// The handlers registered, in the order Windows would call them.
/// A read-write lock: faults on several threads at once each read the list (a mutex's try-lock
/// failed for all but one of them, whose faults then ended the run: runs y-f1, y-f2).
static HANDLERS: std::sync::RwLock<Vec<(usize, unsafe extern "system" fn(*mut EXCEPTION_POINTERS) -> i32)>> = std::sync::RwLock::new(Vec::new());
static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

/// The handler is put in the list (`first` non-zero: before the others, as on Windows) and a
/// non-null token comes back; a null handler gives null. Access violations only are delivered
/// (`delivered`, through `win::fault`'s access hook): a page a crate protects to be told of its
/// first touch (mem's watch, census and residue) reaches its handler, which sees the record's
/// code, the read or write and the address, and the context's instruction address (the other
/// registers read zero, and a change to them is not applied). Any other fault, or one no handler
/// continues, ends the run with `win::fault`'s report.
pub unsafe fn AddVectoredExceptionHandler(first: u32, handler: PVECTORED_EXCEPTION_HANDLER) -> *mut c_void {
    let Some(handler) = handler else {
        return std::ptr::null_mut();
    };
    win::fault::set_access_hook(delivered);
    let token = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut list = HANDLERS.write().unwrap_or_else(|e| e.into_inner());
    let at = if first != 0 { 0 } else { list.len() };
    list.insert(at, (token, handler));
    token as *mut c_void
}

/// An access violation at `at` (a write or a read) by the instruction at `rip`, handed to the
/// handlers in order: true when one continues it (-1).
fn delivered(at: usize, write: bool, rip: usize) -> bool {
    // No wait: the faulting thread may hold the list's lock to write (a handler being added); it
    // is then passed. Other faulting threads read it at the same time. Nothing allocated here
    // either (the faulting code may be in the allocator): the first 16.
    let Ok(list) = HANDLERS.try_read() else { return false };
    let mut handlers = [None; 16];
    for (i, h) in list.iter().take(16).enumerate() {
        handlers[i] = Some(h.1);
    }
    drop(list);
    let mut record = EXCEPTION_RECORD { ExceptionCode: crate::Win32::Foundation::EXCEPTION_ACCESS_VIOLATION, ExceptionAddress: rip as *mut c_void, NumberParameters: 2, ..Default::default() };
    record.ExceptionInformation[0] = write as usize;
    record.ExceptionInformation[1] = at;
    let mut context: CONTEXT = unsafe { std::mem::zeroed() };
    context.Rip = rip as u64;
    let mut p = EXCEPTION_POINTERS { ExceptionRecord: &mut record, ContextRecord: &mut context };
    handlers.into_iter().flatten().any(|h| unsafe { h(&mut p) } == -1)
}

/// The handlers registered so far, first to be called first. Not a Windows function.
pub fn vectored_handlers() -> Vec<unsafe extern "system" fn(*mut EXCEPTION_POINTERS) -> i32> {
    HANDLERS.read().unwrap_or_else(|e| e.into_inner()).iter().map(|h| h.1).collect()
}

/// NOT YET WORKING ON LINUX: no frame is captured. The answer is 0 frames and `backtrace` is
/// left as it was, which is what Windows itself answers when it cannot walk the stack; a
/// caller that names its caller from frame 0 gets none. (The walk needs the unwind tables of
/// both this program and the game's Windows code; it is not written.)
pub unsafe fn RtlCaptureStackBackTrace(_framestoskip: u32, _backtrace: &mut [*mut c_void], _backtracehash: Option<*mut u32>) -> u16 {
    0
}
