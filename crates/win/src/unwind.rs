//! Function tables: where code built for Windows says how each of its functions unwinds.
//! Kept and looked up here, and one frame unwound by them (`RtlVirtualUnwind`). Raising and
//! catching an exception is owed.

use std::sync::RwLock;

/// One function's entry (RUNTIME_FUNCTION): its first and one-past-last addresses and its
/// unwind data, all relative to the image's base.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    pub begin: u32,
    pub end: u32,
    pub unwind: u32,
}

/// The registered tables: (the image's base, its table, the entries' count), each sorted by
/// `begin` as the format requires.
static TABLES: RwLock<Vec<(usize, usize, usize)>> = RwLock::new(Vec::new());

#[no_mangle]
pub unsafe extern "win64" fn RtlAddFunctionTable(table: usize, count: u32, base: u64) -> u8 {
    if table == 0 {
        return 0;
    }
    TABLES.write().unwrap().push((base as usize, table, count as usize));
    1
}

/// The entry of the function holding `pc`, and its image's base; null when no registered table
/// covers it. (The history table, a cache on Windows, is not used.)
#[no_mangle]
pub unsafe extern "win64" fn RtlLookupFunctionEntry(pc: usize, image_base: *mut usize, _history: usize) -> *const Entry {
    for &(base, table, count) in TABLES.read().unwrap().iter() {
        if pc < base {
            continue;
        }
        let entries = unsafe { std::slice::from_raw_parts(table as *const Entry, count) };
        let rva = pc - base;
        if rva > u32::MAX as usize {
            continue;
        }
        let rva = rva as u32;
        // The last entry that begins at or before the address, if it reaches it.
        let i = entries.partition_point(|e| e.begin <= rva);
        if i > 0 && rva < entries[i - 1].end {
            if !image_base.is_null() {
                unsafe { *image_base = base };
            }
            return &entries[i - 1];
        }
    }
    std::ptr::null()
}

// ---- One frame unwound: RtlVirtualUnwind. ----
//
// A function's UNWIND_INFO (at its image's base plus `Entry::unwind`): a byte of version (low 3
// bits) and flags (high 5: 1 an exception handler, 2 a termination handler, 4 chained), the
// prolog's size, the count of 16-bit code slots, a byte of frame register (low 4 bits) and its
// offset in 16-byte units (high 4); then the code slots (each the prolog offset after its
// instruction, and a byte of operation (low 4) and information (high 4)), padded to an even
// count; then a chained function's entry, or a handler's address and its data.

/// CONTEXT's place of general register `n` (Windows' numbering: rax, rcx, rdx, rbx, rsp, rbp,
/// rsi, rdi, r8..r15), of rip, and of xmm register `n`.
fn reg_at(n: u8) -> usize {
    0x78 + 8 * n as usize
}
const RIP: usize = 0xf8;
fn xmm_at(n: u8) -> usize {
    0x1a0 + 16 * n as usize
}

unsafe fn rd<T: Copy>(at: usize) -> T {
    unsafe { (at as *const T).read_unaligned() }
}
unsafe fn wr<T>(at: usize, v: T) {
    unsafe { (at as *mut T).write_unaligned(v) }
}

/// How many 16-bit slots an unwind code takes.
fn slots(op: u8, info: u8) -> usize {
    match op {
        1 => if info == 0 { 2 } else { 3 },
        4 | 6 | 8 => 2,
        5 | 7 | 9 => 3,
        _ => 1,
    }
}

/// A general register restored from the stack at `from`, its place noted where the caller asked.
unsafe fn restore(ctx: usize, ptrs: usize, n: u8, from: usize) {
    unsafe {
        wr(ctx + reg_at(n), rd::<u64>(from));
        if ptrs != 0 {
            wr(ptrs + 128 + 8 * n as usize, from); // IntegerContext[n]
        }
    }
}
unsafe fn restore_xmm(ctx: usize, ptrs: usize, n: u8, from: usize) {
    unsafe {
        wr(ctx + xmm_at(n), rd::<u128>(from));
        if ptrs != 0 {
            wr(ptrs + 8 * n as usize, from); // FloatingContext[n]
        }
    }
}

/// Whether the code at `pc` is an epilog of the function `[begin, end)`, as Windows' x64
/// conventions allow one: an optional `add rsp, imm` or `lea rsp, [reg + disp]`, pops of
/// registers, then `ret`, or a `jmp` out of the function (a tail call). With `run`, the epilog's
/// work is done on the context as it goes (the registers popped, the return taken).
unsafe fn epilog(pc: usize, begin: usize, end: usize, ctx: usize, ptrs: usize, run: bool) -> bool {
    let b = |i: usize| unsafe { *((pc + i) as *const u8) };
    let mut i = 0;
    let rsp = |c: usize| unsafe { rd::<u64>(c + reg_at(4)) };
    if b(0) & 0xf8 == 0x48 {
        if b(0) == 0x48 && b(1) == 0x83 && b(2) == 0xc4 {
            if run {
                unsafe { wr(ctx + reg_at(4), rsp(ctx).wrapping_add(b(3) as i8 as i64 as u64)) };
            }
            i = 4;
        } else if b(0) == 0x48 && b(1) == 0x81 && b(2) == 0xc4 {
            if run {
                let imm = unsafe { rd::<i32>(pc + 3) } as i64 as u64;
                unsafe { wr(ctx + reg_at(4), rsp(ctx).wrapping_add(imm)) };
            }
            i = 7;
        } else if b(0) & 0xfe == 0x48 && b(1) == 0x8d && (b(2) >> 3) & 7 == 4 && b(2) & 7 != 4 {
            // lea rsp, [base + disp8 or disp32]: the base is the r/m register (REX.B its high bit).
            let base = (b(2) & 7) | (b(0) & 1) << 3;
            let (disp, len) = match b(2) >> 6 {
                1 => (b(3) as i8 as i64, 4),
                2 => (unsafe { rd::<i32>(pc + 3) } as i64, 7),
                _ => return false,
            };
            if run {
                unsafe { wr(ctx + reg_at(4), rd::<u64>(ctx + reg_at(base)).wrapping_add(disp as u64)) };
            }
            i = len;
        } else {
            return false;
        }
    }
    loop {
        let rex = if b(i) & 0xf0 == 0x40 { b(i) } else { 0 };
        let at = i + (rex != 0) as usize;
        match b(at) {
            0x58..=0x5f => {
                if run {
                    let n = (b(at) - 0x58) | (rex & 1) << 3;
                    let sp = rsp(ctx) as usize;
                    unsafe {
                        restore(ctx, ptrs, n, sp);
                        wr(ctx + reg_at(4), sp as u64 + 8);
                    }
                }
                i = at + 1;
            }
            0xc3 | 0xc2 if rex == 0 => break,
            0xf3 if rex == 0 && b(at + 1) == 0xc3 => break,
            0xe9 => {
                // A jump out of the function is a tail call; one inside it is no epilog.
                let target = (pc + at + 5).wrapping_add(unsafe { rd::<i32>(pc + at + 1) } as isize as usize);
                if (begin..end).contains(&target) {
                    return false;
                }
                break;
            }
            0xff if b(at + 1) == 0x25 => break,
            _ => return false,
        }
    }
    if run {
        // The return (or the tail call's caller's return address, now on top).
        let sp = rsp(ctx) as usize;
        unsafe {
            wr(ctx + RIP, rd::<u64>(sp));
            wr(ctx + reg_at(4), sp as u64 + 8);
        }
    }
    true
}

/// One frame of the function `entry` (of the image at `base`), stopped at `pc`, unwound on the
/// context at `ctx` (Windows' CONTEXT): the registers its prolog saved are restored from the
/// stack, as far as the prolog had gone at `pc` (all of it past the prolog), and the return
/// taken; from inside an epilog, the rest of the epilog is done instead. `frame` gets the
/// function's establisher frame (its frame register's value less its offset, else the stack
/// pointer on entry to the unwind). When the function has a handler of a kind `kind` asks
/// (1 exception, 2 termination) and `pc` is past its prolog, the handler's address is the
/// answer and its data's address is written to `data`; else null. `ptrs` (a
/// KNONVOLATILE_CONTEXT_POINTERS, may be null) gets where each restored register was read.
/// Unwind information of a version Windows does not write (other than 1 and 2) unwinds as far
/// as its codes go and is said once on the error stream.
#[no_mangle]
pub unsafe extern "win64" fn RtlVirtualUnwind(kind: u32, base: usize, pc: usize, entry: *const Entry, ctx: usize, data: *mut usize, frame: *mut u64, ptrs: usize) -> usize {
    if entry.is_null() || ctx == 0 {
        return 0;
    }
    let mut f = unsafe { *entry };
    // An entry whose unwind address has its low bit set names another entry, whose info it uses.
    if f.unwind & 1 != 0 {
        f = unsafe { rd::<Entry>(base + (f.unwind & !1) as usize) };
    }
    if !data.is_null() {
        unsafe { *data = 0 };
    }
    let (begin, end) = (base + f.begin as usize, base + f.end as usize);
    let mut establisher = unsafe { rd::<u64>(ctx + reg_at(4)) };
    let mut machine_frame = false;
    let mut first = true;
    let mut in_prolog = false;
    let (flags, tail) = loop {
        let info = base + f.unwind as usize;
        let (version, flags) = unsafe { (rd::<u8>(info) & 7, rd::<u8>(info) >> 3) };
        let (prolog, count, fp) = unsafe { (rd::<u8>(info + 1) as usize, rd::<u8>(info + 2) as usize, rd::<u8>(info + 3)) };
        let (frame_reg, frame_off) = (fp & 15, (fp >> 4) as u64 * 16);
        if version != 1 && version != 2 {
            static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
                eprintln!("win: RtlVirtualUnwind: unwind information of version {version} at {info:#x} (Windows writes 1 and 2)");
            }
        }
        if frame_reg != 0 {
            establisher = unsafe { rd::<u64>(ctx + reg_at(frame_reg)) }.wrapping_sub(frame_off);
        }
        // How far the prolog had gone (only the first function's: a chained one's is all done).
        let offset = if first && pc >= begin && pc < begin + prolog {
            in_prolog = true;
            pc - begin
        } else {
            if first && count != 0 && unsafe { epilog(pc, begin, end, ctx, ptrs, false) } {
                unsafe { epilog(pc, begin, end, ctx, ptrs, true) };
                if !frame.is_null() {
                    unsafe { *frame = establisher };
                }
                return 0;
            }
            usize::MAX
        };
        first = false;
        let code = |k: usize| unsafe { rd::<u16>(info + 4 + 2 * k) };
        let mut k = 0;
        while k < count {
            let (at, op, opinfo) = ((code(k) & 0xff) as usize, ((code(k) >> 8) & 15) as u8, (code(k) >> 12) as u8);
            let n = slots(op, opinfo);
            if offset < at {
                k += n; // not done yet at `pc`
                continue;
            }
            let sp = unsafe { rd::<u64>(ctx + reg_at(4)) };
            unsafe {
                match op {
                    0 => {
                        restore(ctx, ptrs, opinfo, sp as usize);
                        wr(ctx + reg_at(4), sp + 8);
                    }
                    1 => wr(ctx + reg_at(4), sp + if opinfo == 0 { code(k + 1) as u64 * 8 } else { code(k + 1) as u64 | (code(k + 2) as u64) << 16 }),
                    2 => wr(ctx + reg_at(4), sp + opinfo as u64 * 8 + 8),
                    3 => wr(ctx + reg_at(4), establisher),
                    4 => restore(ctx, ptrs, opinfo, (establisher + code(k + 1) as u64 * 8) as usize),
                    5 => restore(ctx, ptrs, opinfo, (establisher + (code(k + 1) as u64 | (code(k + 2) as u64) << 16)) as usize),
                    8 => restore_xmm(ctx, ptrs, opinfo, (establisher + code(k + 1) as u64 * 16) as usize),
                    9 => restore_xmm(ctx, ptrs, opinfo, (establisher + (code(k + 1) as u64 | (code(k + 2) as u64) << 16)) as usize),
                    10 => {
                        // A machine frame (an interrupt's): rip, cs, eflags, rsp, ss, after an
                        // error code when the information says there is one.
                        let at = sp + if opinfo != 0 { 8 } else { 0 };
                        wr(ctx + RIP, rd::<u64>(at as usize));
                        wr(ctx + reg_at(4), rd::<u64>(at as usize + 24));
                        machine_frame = true;
                    }
                    // An epilog's description (version 2) changes nothing here.
                    _ => {}
                }
            }
            k += n;
        }
        let tail = info + 4 + 2 * (count + (count & 1));
        if flags & 4 == 0 {
            break (flags, tail);
        }
        f = unsafe { rd::<Entry>(tail) };
    };
    if !machine_frame {
        let sp = unsafe { rd::<u64>(ctx + reg_at(4)) };
        unsafe {
            wr(ctx + RIP, rd::<u64>(sp as usize));
            wr(ctx + reg_at(4), sp + 8);
        }
    }
    if !frame.is_null() {
        unsafe { *frame = establisher };
    }
    if in_prolog || (flags as u32 & kind) == 0 || flags & 3 == 0 {
        return 0;
    }
    if !data.is_null() {
        unsafe { *data = tail + 4 };
    }
    base + unsafe { rd::<u32>(tail) } as usize
}

// ---- The caller's registers: RtlCaptureContext. ----

// RtlCaptureContext(CONTEXT*) in Windows' calling convention (the record in rcx): every general
// register as the caller has it, rsp and rip as they will be once this call returns (the
// caller's own stack pointer, the return address), the flags, the segment selectors, the
// floating-point and vector state (FXSAVE at 0x100, MxCsr at 0x34), and ContextFlags (at 0x30)
// saying all of those are there (CONTEXT_FULL | CONTEXT_SEGMENTS: 0x10000f). The debug
// registers are not read (a thread on Linux cannot read its own). The record must be on 16
// bytes, as Windows asks of a CONTEXT.
std::arch::global_asm!(
    ".globl RtlCaptureContext",
    ".type RtlCaptureContext, @function",
    "RtlCaptureContext:",
    "pushfq",
    "mov [rcx + 0x78], rax",
    "mov [rcx + 0x80], rcx",
    "mov [rcx + 0x88], rdx",
    "mov [rcx + 0x90], rbx",
    "lea rax, [rsp + 16]",
    "mov [rcx + 0x98], rax",
    "mov [rcx + 0xa0], rbp",
    "mov [rcx + 0xa8], rsi",
    "mov [rcx + 0xb0], rdi",
    "mov [rcx + 0xb8], r8",
    "mov [rcx + 0xc0], r9",
    "mov [rcx + 0xc8], r10",
    "mov [rcx + 0xd0], r11",
    "mov [rcx + 0xd8], r12",
    "mov [rcx + 0xe0], r13",
    "mov [rcx + 0xe8], r14",
    "mov [rcx + 0xf0], r15",
    "mov rax, [rsp + 8]",
    "mov [rcx + 0xf8], rax",
    "pop rax",
    "mov [rcx + 0x44], eax",
    "mov word ptr [rcx + 0x38], cs",
    "mov word ptr [rcx + 0x3a], ds",
    "mov word ptr [rcx + 0x3c], es",
    "mov word ptr [rcx + 0x3e], fs",
    "mov word ptr [rcx + 0x40], gs",
    "mov word ptr [rcx + 0x42], ss",
    "fxsave [rcx + 0x100]",
    "stmxcsr [rcx + 0x34]",
    "mov dword ptr [rcx + 0x30], 0x10000f",
    "mov rax, [rcx + 0x78]",
    "ret",
    ".size RtlCaptureContext, . - RtlCaptureContext",
);
extern "win64" {
    pub fn RtlCaptureContext(context: *mut u8);
}

/// The return addresses up the calling thread's stack. Walking a stack of Windows-built
/// frames needs their unwind data applied (`RtlVirtualUnwind`, owed), so for now no frame is
/// captured: the answer is 0 and the array is left as it was. What reads it (the runtime's
/// "called from" notes in its log) shows no caller on Linux until then.
#[no_mangle]
pub unsafe extern "win64" fn RtlCaptureStackBackTrace(_skip: u32, _capture: u32, _frames: *mut usize, _hash: *mut u32) -> u16 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The caller's registers: its stack pointer near its own locals, a return address in this
    /// test's code, every part flagged, the vector state's control word the processor's own.
    #[test]
    fn the_callers_registers_are_captured() {
        #[repr(C, align(16))]
        struct Context([u8; 1232]);
        let mut ctx = Context([0; 1232]);
        let local = 0u64;
        unsafe { RtlCaptureContext(ctx.0.as_mut_ptr()) };
        let c = ctx.0.as_ptr() as usize;
        unsafe {
            let (rsp, rip, flags) = (rd::<u64>(c + 0x98) as usize, rd::<u64>(c + RIP) as usize, rd::<u32>(c + 0x30));
            assert_eq!(flags, 0x10_000f);
            assert!(rsp.abs_diff(&local as *const u64 as usize) < 4096, "rsp {rsp:#x}");
            assert!(rip != 0 && rd::<u16>(c + 0x38) != 0, "rip {rip:#x}, cs");
            let mut csr = 0u32;
            std::arch::asm!("stmxcsr [{}]", in(reg) &mut csr);
            assert_eq!(rd::<u32>(c + 0x34), csr);
            assert_eq!(rd::<u32>(c + 0x100 + 24), csr, "FXSAVE's MxCsr");
        }
    }

    /// A function built as a Windows compiler builds one, unwound from its body, from inside its
    /// prolog and from inside its epilog: each time the caller's registers and return come back.
    #[test]
    fn a_frame_is_unwound_by_its_codes_from_the_body_the_prolog_and_the_epilog() {
        // push rbp; push rbx; sub rsp, 0x28; (body) nop; nop; add rsp, 0x28; pop rbx; pop rbp; ret
        let code: [u8; 17] = [0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x90, 0x90, 0x48, 0x83, 0xc4, 0x28, 0x5b, 0x5d, 0xc3, 0, 0];
        // Version 1, no flags, a prolog of 6 bytes, 3 codes (most recent first): at 6 alloc small
        // 0x28 ((4 + 1) * 8), at 2 push rbx (3), at 1 push rbp (5).
        let info: [u8; 12] = [1, 6, 3, 0, 6, 0x42, 2, 0x30, 1, 0x50, 0, 0];
        let mut image = vec![0u8; 0x100];
        image[..17].copy_from_slice(&code);
        image[0x40..0x4c].copy_from_slice(&info);
        let base = image.as_ptr() as usize;
        let entry = Entry { begin: 0, end: 15, unwind: 0x40 };
        // The stack as the body sees it: 0x28 bytes, then rbx's and rbp's saved values, then the return.
        let mut stack = [0u64; 16];
        stack[5] = 0xbbbb; // saved rbx
        stack[6] = 0x5555; // saved rbp
        stack[7] = 0x1234_5678; // the return address
        let top = stack.as_ptr() as u64;
        let unwind = |pc: usize, rsp: u64| -> (u64, u64, u64, u64) {
            let mut ctx = [0u8; 1232];
            let c = ctx.as_mut_ptr() as usize;
            unsafe {
                wr(c + reg_at(4), rsp);
                wr(c + RIP, pc as u64);
                wr(c + reg_at(3), 0x1111u64);
                wr(c + reg_at(5), 0x2222u64);
                let (mut data, mut frame) = (0usize, 0u64);
                assert_eq!(RtlVirtualUnwind(0, base, pc, &entry, c, &mut data, &mut frame, 0), 0);
                (rd::<u64>(c + RIP), rd::<u64>(c + reg_at(4)), rd::<u64>(c + reg_at(3)), rd::<u64>(c + reg_at(5)))
            }
        };
        // From the body: everything the prolog did is undone.
        assert_eq!(unwind(base + 6, top), (0x1234_5678, top + 64, 0xbbbb, 0x5555));
        // From inside the prolog, after its first push only: rbp popped, rbx untouched.
        assert_eq!(unwind(base + 1, top + 48), (0x1234_5678, top + 64, 0x1111, 0x5555));
        // From the epilog, after the add: the pops and the return are done as the code says.
        assert_eq!(unwind(base + 12, top + 40), (0x1234_5678, top + 64, 0xbbbb, 0x5555));
        // At the ret itself: only the return is left.
        assert_eq!(unwind(base + 14, top + 56), (0x1234_5678, top + 64, 0x1111, 0x2222));
    }
    #[test]
    fn a_registered_table_gives_the_function_holding_an_address() {
        let t: &'static [Entry] = Box::leak(Box::new([Entry { begin: 0x1000, end: 0x1040, unwind: 1 }, Entry { begin: 0x1040, end: 0x1100, unwind: 2 }, Entry { begin: 0x2000, end: 0x2010, unwind: 3 }]));
        let base = 0x7abc_0000_0000usize;
        unsafe {
            assert_eq!(RtlAddFunctionTable(t.as_ptr() as usize, 3, base as u64), 1);
            let mut b = 0;
            let look = |pc: usize, b: &mut usize| RtlLookupFunctionEntry(base + pc, b, 0).as_ref().map(|e| e.unwind);
            assert_eq!((look(0x1000, &mut b), b), (Some(1), base));
            assert_eq!(look(0x103f, &mut b), Some(1));
            assert_eq!(look(0x1040, &mut b), Some(2), "one past a function's end is the next one");
            assert_eq!(look(0x200f, &mut b), Some(3));
            assert_eq!(look(0x1100, &mut b), None, "a gap between functions");
            assert_eq!(look(0x0fff, &mut b), None);
            assert_eq!(look(0x2010, &mut b), None);
            assert_eq!(RtlAddFunctionTable(0, 3, 0), 0);
        }
    }
}
