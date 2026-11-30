//! The C runtime's streams (`FILE`), the `printf` entry points, the "C" locale's tables and
//! the interlocked lists: what msvcp140's start and the game's own text output ask for.
//!
//! A stream here is our own record behind the `FILE*` (Windows-built code never looks inside
//! one: Microsoft's own library hides its layout too), unbuffered over this system's file.

use super::format::{format, Args};
use super::{EINVAL, ERANGE, ERRNO};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicUsize, Ordering::*};

enum Source {
    In,
    Out,
    Err,
    File(File),
}
#[repr(C)]
pub(super) struct Stream {
    /// Three null words first: the buffer's base, place and count, which msvcp140 asks to see
    /// (`_get_stream_buffer_pointers`) and, finding no buffer, goes through the calls instead.
    buffer: [usize; 3],
    lock: crate::sync::CriticalSection,
    source: Source,
    eof: bool,
    error: bool,
    back: Option<u8>,
}
fn stream(source: Source) -> *mut Stream {
    Box::into_raw(Box::new(Stream { buffer: [0; 3], lock: unsafe { std::mem::zeroed() }, source, eof: false, error: false, back: None }))
}
/// The three standard streams, made once.
unsafe extern "win64" fn acrt_iob_func(i: u32) -> *mut Stream {
    static STD: [AtomicUsize; 3] = [AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0)];
    let Some(slot) = STD.get(i as usize) else { return std::ptr::null_mut() };
    let have = slot.load(Acquire);
    if have != 0 {
        return have as *mut Stream;
    }
    let made = stream([Source::In, Source::Out, Source::Err].into_iter().nth(i as usize).unwrap());
    match slot.compare_exchange(0, made as usize, AcqRel, Acquire) {
        Ok(_) => made,
        Err(other) => {
            drop(unsafe { Box::from_raw(made) });
            other as *mut Stream
        }
    }
}

impl Stream {
    fn write(&mut self, data: &[u8]) -> usize {
        let r = match &mut self.source {
            Source::Out => std::io::stdout().write_all(data),
            Source::Err => std::io::stderr().write_all(data),
            Source::File(f) => f.write_all(data),
            Source::In => Err(std::io::ErrorKind::Unsupported.into()),
        };
        self.error |= r.is_err();
        if r.is_ok() { data.len() } else { 0 }
    }
    fn read(&mut self, out: &mut [u8]) -> usize {
        let mut got = 0;
        if let Some(b) = self.back.take().filter(|_| !out.is_empty()) {
            out[0] = b;
            got = 1;
        }
        while got < out.len() {
            let r = match &mut self.source {
                Source::In => std::io::stdin().read(&mut out[got..]),
                Source::File(f) => f.read(&mut out[got..]),
                _ => Err(std::io::ErrorKind::Unsupported.into()),
            };
            match r {
                Ok(0) => {
                    self.eof = true;
                    break;
                }
                Ok(k) => got += k,
                Err(_) => {
                    self.error = true;
                    break;
                }
            }
        }
        got
    }
}

/// A mode as `fopen` spells it: r, w, a, with + and the b, t and other letters aside.
fn open_mode(path: &str, mode: &str) -> *mut Stream {
    let plus = mode.contains('+');
    let mut o = std::fs::OpenOptions::new();
    match mode.chars().next() {
        Some('r') => o.read(true).write(plus),
        Some('w') => o.write(true).read(plus).create(true).truncate(true),
        Some('a') => o.append(true).read(plus).create(true),
        _ => {
            ERRNO.with(|e| e.set(EINVAL));
            return std::ptr::null_mut();
        }
    };
    match o.open(crate::fs::locate(path)) {
        Ok(f) => stream(Source::File(f)),
        Err(e) => {
            // ENOENT 2, EACCES 13: the same numbers in both worlds.
            ERRNO.with(|n| n.set(if e.kind() == std::io::ErrorKind::NotFound { 2 } else { 13 }));
            std::ptr::null_mut()
        }
    }
}
unsafe extern "win64" fn fopen(path: *const u8, mode: *const u8) -> *mut Stream {
    open_mode(&unsafe { crate::narrow(path) }, &unsafe { crate::narrow(mode) })
}
unsafe extern "win64" fn wfopen(path: *const u16, mode: *const u16) -> *mut Stream {
    open_mode(&unsafe { crate::wide(path) }, &unsafe { crate::wide(mode) })
}
/// (The sharing mode is Windows' own: nothing here refuses a second opening.)
unsafe extern "win64" fn fsopen(path: *const u8, mode: *const u8, _share: i32) -> *mut Stream {
    unsafe { fopen(path, mode) }
}
unsafe extern "win64" fn wfsopen(path: *const u16, mode: *const u16, _share: i32) -> *mut Stream {
    unsafe { wfopen(path, mode) }
}
unsafe extern "win64" fn fclose(s: *mut Stream) -> i32 {
    if s.is_null() {
        return -1;
    }
    // A standard stream stays (its address is handed out again); a file's record goes.
    if matches!(unsafe { &(*s).source }, Source::File(_)) {
        drop(unsafe { Box::from_raw(s) });
    }
    0
}
unsafe extern "win64" fn fflush(s: *mut Stream) -> i32 {
    match unsafe { s.as_mut() }.map(|s| &mut s.source) {
        Some(Source::File(f)) => -(f.flush().is_err() as i32),
        _ => {
            let _ = std::io::stdout().flush();
            0
        }
    }
}
unsafe extern "win64" fn fread(out: *mut u8, size: usize, n: usize, s: *mut Stream) -> usize {
    if size == 0 || n == 0 {
        return 0;
    }
    unsafe { (*s).read(std::slice::from_raw_parts_mut(out, size * n)) / size }
}
unsafe extern "win64" fn fwrite(data: *const u8, size: usize, n: usize, s: *mut Stream) -> usize {
    if size == 0 || n == 0 {
        return 0;
    }
    unsafe { (*s).write(std::slice::from_raw_parts(data, size * n)) / size }
}
const EOF: i32 = -1;
unsafe extern "win64" fn fgetc(s: *mut Stream) -> i32 {
    let mut b = [0u8];
    if unsafe { (*s).read(&mut b) } == 1 { b[0] as i32 } else { EOF }
}
unsafe extern "win64" fn fputc(c: i32, s: *mut Stream) -> i32 {
    if unsafe { (*s).write(&[c as u8]) } == 1 { c as u8 as i32 } else { EOF }
}
unsafe extern "win64" fn fputs(text: *const u8, s: *mut Stream) -> i32 {
    let t = unsafe { std::ffi::CStr::from_ptr(text as _) }.to_bytes();
    if unsafe { (*s).write(t) } == t.len() { 0 } else { EOF }
}
unsafe extern "win64" fn ungetc(c: i32, s: *mut Stream) -> i32 {
    let s = unsafe { &mut *s };
    if c == EOF || s.back.is_some() {
        return EOF;
    }
    (s.back, s.eof) = (Some(c as u8), false);
    c as u8 as i32
}
/// The wide forms on a byte stream: one character is its UTF-8 bytes going out, and one byte
/// coming in (the "C" locale's conversion: bytes below 128 are themselves).
const WEOF: u16 = 0xffff;
unsafe extern "win64" fn fgetwc(s: *mut Stream) -> u16 {
    match unsafe { fgetc(s) } {
        EOF => WEOF,
        c => c as u16,
    }
}
unsafe extern "win64" fn fputwc(c: u16, s: *mut Stream) -> u16 {
    let text = String::from_utf16_lossy(&[c]);
    if unsafe { (*s).write(text.as_bytes()) } == text.len() { c } else { WEOF }
}
unsafe extern "win64" fn ungetwc(c: u16, s: *mut Stream) -> u16 {
    if c == WEOF || unsafe { ungetc(c as u8 as i32, s) } == EOF { WEOF } else { c }
}
unsafe fn seek(s: *mut Stream, to: SeekFrom) -> i64 {
    let s = unsafe { &mut *s };
    (s.back, s.eof) = (None, false);
    match &mut s.source {
        Source::File(f) => f.seek(to).map_or(-1, |at| at as i64),
        _ => -1,
    }
}
fn whence(offset: i64, origin: i32) -> Option<SeekFrom> {
    match origin {
        0 if offset >= 0 => Some(SeekFrom::Start(offset as u64)),
        1 => Some(SeekFrom::Current(offset)),
        2 => Some(SeekFrom::End(offset)),
        _ => None,
    }
}
unsafe extern "win64" fn fseeki64(s: *mut Stream, offset: i64, origin: i32) -> i32 {
    match whence(offset, origin) {
        Some(to) if unsafe { seek(s, to) } >= 0 => 0,
        _ => {
            ERRNO.with(|e| e.set(EINVAL));
            -1
        }
    }
}
/// (`long` is 32 bits: the offset is, and so is `ftell`'s answer.)
unsafe extern "win64" fn fseek(s: *mut Stream, offset: i32, origin: i32) -> i32 {
    unsafe { fseeki64(s, offset as i64, origin) }
}
unsafe fn tell(s: *mut Stream) -> i64 {
    let back = unsafe { (*s).back.is_some() } as i64;
    match unsafe { &mut (*s).source } {
        Source::File(f) => f.stream_position().map_or(-1, |at| at as i64 - back),
        _ => -1,
    }
}
unsafe extern "win64" fn ftell(s: *mut Stream) -> i32 {
    unsafe { tell(s) }.try_into().unwrap_or(-1)
}
unsafe extern "win64" fn rewind(s: *mut Stream) {
    unsafe {
        seek(s, SeekFrom::Start(0));
        (*s).error = false;
    }
}
unsafe extern "win64" fn fgetpos(s: *mut Stream, at: *mut i64) -> i32 {
    let v = unsafe { tell(s) };
    if v < 0 {
        return -1;
    }
    unsafe { *at = v };
    0
}
unsafe extern "win64" fn fsetpos(s: *mut Stream, at: *const i64) -> i32 {
    unsafe { fseeki64(s, *at, 0) }
}
/// Buffering is the caller's wish for speed only: a stream here writes through at once.
unsafe extern "win64" fn setvbuf(_s: *mut Stream, _buf: *mut u8, _mode: i32, _size: usize) -> i32 {
    0
}
unsafe extern "win64" fn get_stream_buffer_pointers(s: *mut Stream, base: *mut *mut usize, place: *mut *mut usize, count: *mut *mut usize) -> i32 {
    let b = unsafe { (*s).buffer.as_mut_ptr() };
    unsafe {
        if !base.is_null() { *base = b; }
        if !place.is_null() { *place = b.add(1); }
        if !count.is_null() { *count = b.add(2); }
    }
    0
}
unsafe extern "win64" fn lock_file(s: *mut Stream) {
    unsafe { crate::sync::EnterCriticalSection(&raw mut (*s).lock) };
}
unsafe extern "win64" fn unlock_file(s: *mut Stream) {
    unsafe { crate::sync::LeaveCriticalSection(&raw mut (*s).lock) };
}
/// The default modes of new files, as words the program may write: read here by nothing.
unsafe extern "win64" fn p_commode() -> *mut i32 {
    static mut COMMODE: i32 = 0;
    &raw mut COMMODE
}
unsafe extern "win64" fn set_fmode(_mode: i32) -> i32 {
    0
}

// ---- the printf entry points (options, destination, format, locale, arguments) ----
/// The option that makes the buffer forms behave as C99's `snprintf`.
const STANDARD_SNPRINTF: u64 = 2;
unsafe fn narrow_fmt(fmt: *const u8) -> Vec<u16> {
    unsafe { std::ffi::CStr::from_ptr(fmt as _) }.to_bytes().iter().map(|&b| b as u16).collect()
}
unsafe fn wide_fmt(fmt: *const u16) -> Vec<u16> {
    let mut n = 0;
    while unsafe { *fmt.add(n) } != 0 { n += 1; }
    unsafe { std::slice::from_raw_parts(fmt, n) }.to_vec()
}
/// The text into a buffer of `room` units, to the rules of the two families: C99's (cut,
/// always ended, the full length answered) or Microsoft's older one (no end mark when it
/// just fits, -1 when cut).
unsafe fn into<T: Copy + From<u8>>(text: &[T], buf: *mut T, room: usize, standard: bool) -> i32 {
    if buf.is_null() || room == 0 {
        return if standard || buf.is_null() { text.len() as i32 } else { -1 };
    }
    let n = text.len().min(if standard { room - 1 } else { room });
    unsafe {
        std::ptr::copy_nonoverlapping(text.as_ptr(), buf, n);
        if n < room { *buf.add(n) = T::from(0); }
    }
    if standard || text.len() <= room { text.len() as i32 } else { -1 }
}
/// The checked forms: the text and its end mark must fit, or the buffer is emptied and the
/// answer is -1 with the range error.
unsafe fn into_checked<T: Copy + From<u8>>(text: &[T], buf: *mut T, room: usize) -> i32 {
    if buf.is_null() || room == 0 {
        ERRNO.with(|e| e.set(EINVAL));
        return -1;
    }
    if text.len() + 1 > room {
        unsafe { *buf = T::from(0) };
        ERRNO.with(|e| e.set(ERANGE));
        return -1;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(text.as_ptr(), buf, text.len());
        *buf.add(text.len()) = T::from(0);
    }
    text.len() as i32
}
fn bytes(units: Vec<u16>) -> Vec<u8> {
    units.into_iter().map(|u| u as u8).collect()
}
unsafe extern "win64" fn vsprintf(options: u64, buf: *mut u8, room: usize, fmt: *const u8, _locale: usize, args: *const u64) -> i32 {
    let text = bytes(unsafe { format(&narrow_fmt(fmt), &mut Args(args), false) });
    unsafe { into(&text, buf, room, options & STANDARD_SNPRINTF != 0) }
}
unsafe extern "win64" fn vsprintf_s(_options: u64, buf: *mut u8, room: usize, fmt: *const u8, _locale: usize, args: *const u64) -> i32 {
    let text = bytes(unsafe { format(&narrow_fmt(fmt), &mut Args(args), false) });
    unsafe { into_checked(&text, buf, room) }
}
unsafe extern "win64" fn vswprintf(options: u64, buf: *mut u16, room: usize, fmt: *const u16, _locale: usize, args: *const u64) -> i32 {
    let text = unsafe { format(&wide_fmt(fmt), &mut Args(args), true) };
    unsafe { into(&text, buf, room, options & STANDARD_SNPRINTF != 0) }
}
unsafe extern "win64" fn vswprintf_s(_options: u64, buf: *mut u16, room: usize, fmt: *const u16, _locale: usize, args: *const u64) -> i32 {
    let text = unsafe { format(&wide_fmt(fmt), &mut Args(args), true) };
    unsafe { into_checked(&text, buf, room) }
}
/// At most `max` characters; `max` of all ones cuts to the room and answers -1 when it cut.
unsafe extern "win64" fn vsnprintf_s(_options: u64, buf: *mut u8, room: usize, max: usize, fmt: *const u8, _locale: usize, args: *const u64) -> i32 {
    let text = bytes(unsafe { format(&narrow_fmt(fmt), &mut Args(args), false) });
    if buf.is_null() || room == 0 {
        ERRNO.with(|e| e.set(EINVAL));
        return -1;
    }
    if text.len() <= max.min(room - 1) {
        return unsafe { into_checked(&text, buf, room) };
    }
    if max == usize::MAX || max < room {
        let n = max.min(room - 1);
        unsafe { into_checked(&text[..n], buf, room) };
        return -1;
    }
    unsafe { into_checked(&text, buf, room) }
}
/// As `vsnprintf_s`, of wide characters.
unsafe extern "win64" fn vsnwprintf_s(_options: u64, buf: *mut u16, room: usize, max: usize, fmt: *const u16, _locale: usize, args: *const u64) -> i32 {
    let text = unsafe { format(&wide_fmt(fmt), &mut Args(args), true) };
    if buf.is_null() || room == 0 {
        ERRNO.with(|e| e.set(EINVAL));
        return -1;
    }
    if text.len() <= max.min(room - 1) {
        return unsafe { into_checked(&text, buf, room) };
    }
    if max == usize::MAX || max < room {
        let n = max.min(room - 1);
        unsafe { into_checked(&text[..n], buf, room) };
        return -1;
    }
    unsafe { into_checked(&text, buf, room) }
}
unsafe extern "win64" fn vfprintf(_options: u64, s: *mut Stream, fmt: *const u8, _locale: usize, args: *const u64) -> i32 {
    let text = bytes(unsafe { format(&narrow_fmt(fmt), &mut Args(args), false) });
    if unsafe { (*s).write(&text) } == text.len() { text.len() as i32 } else { -1 }
}
unsafe extern "win64" fn vfwprintf(_options: u64, s: *mut Stream, fmt: *const u16, _locale: usize, args: *const u64) -> i32 {
    let text = unsafe { format(&wide_fmt(fmt), &mut Args(args), true) };
    let out = String::from_utf16_lossy(&text);
    if unsafe { (*s).write(out.as_bytes()) } == out.len() { text.len() as i32 } else { -1 }
}

/// The scanf entry points over a buffer: (options, the text, its length in characters or all
/// ones for "up to the NUL", the format, the locale, the destinations).
unsafe extern "win64" fn vsscanf(_options: u64, text: *const u8, count: usize, fmt: *const u8, _locale: usize, args: *const u64) -> i32 {
    // Read as the scan gets there: up to the NUL or the count, no further.
    let input = super::scan::Input::new(|i| (i < count).then(|| unsafe { *text.add(i) }).filter(|&b| b != 0).map(|b| b as u16));
    unsafe { super::scan::scan(&input, &narrow_fmt(fmt), &mut Args(args), false) }
}
unsafe extern "win64" fn vswscanf(_options: u64, text: *const u16, count: usize, fmt: *const u16, _locale: usize, args: *const u64) -> i32 {
    let input = super::scan::Input::new(|i| (i < count).then(|| unsafe { *text.add(i) }).filter(|&c| c != 0));
    unsafe { super::scan::scan(&input, &wide_fmt(fmt), &mut Args(args), true) }
}

// ---- the "C" locale ----
/// Each byte's classes as Microsoft's table numbers them: upper 1, lower 2, digit 4, space 8,
/// punctuation 0x10, control 0x20, blank 0x40, hexadecimal 0x80, alphabetic 0x100. One entry
/// stands before the first, for the end-of-file value.
static CTYPE: [u16; 257] = {
    let mut t = [0u16; 257];
    let mut c = 0;
    while c < 128 {
        let b = c as u8;
        t[c + 1] = match b {
            b'\t' => 0x68,
            0x0a..=0x0d => 0x28,
            0..=0x1f | 0x7f => 0x20,
            b' ' => 0x48,
            b'0'..=b'9' => 0x84,
            b'A'..=b'F' => 0x181,
            b'G'..=b'Z' => 0x101,
            b'a'..=b'f' => 0x182,
            b'g'..=b'z' => 0x102,
            _ => 0x10,
        };
        c += 1;
    }
    t
};
unsafe extern "win64" fn pctype_func() -> *const u16 {
    CTYPE[1..].as_ptr()
}
/// The code pages of the "C" locale: none (0), one byte a character.
unsafe extern "win64" fn lc_codepage_func() -> u32 {
    0
}
unsafe extern "win64" fn mb_cur_max_func() -> i32 {
    1
}
/// The six categories' locale names: none set, as in the "C" locale.
unsafe extern "win64" fn lc_locale_name_func() -> *const usize {
    static NAMES: [usize; 6] = [0; 6];
    NAMES.as_ptr()
}
/// Only the "C" locale exists here: asking for it, or asking which is set, answers "C".
unsafe extern "win64" fn setlocale(_category: i32, name: *const u8) -> *const u8 {
    let n = unsafe { crate::narrow(name) };
    if name.is_null() || n.is_empty() || n == "C" { c"C".as_ptr() as *const u8 } else { std::ptr::null() }
}
/// Per-thread locales were off (2) and stay off.
unsafe extern "win64" fn configthreadlocale(_flag: i32) -> i32 {
    2
}
static LOCALES: std::sync::Mutex<()> = std::sync::Mutex::new(());
thread_local! {
    static HELD: std::cell::RefCell<Vec<std::sync::MutexGuard<'static, ()>>> = const { std::cell::RefCell::new(Vec::new()) };
    static DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}
/// The lock around locale changes, taken again by its owner without waiting.
unsafe extern "win64" fn lock_locales() {
    if DEPTH.with(|d| d.replace(d.get() + 1)) == 0 {
        let g = LOCALES.lock().unwrap_or_else(|e| e.into_inner());
        HELD.with(|h| h.borrow_mut().push(g));
    }
}
unsafe extern "win64" fn unlock_locales() {
    if DEPTH.with(|d| d.replace(d.get().saturating_sub(1))) == 1 {
        HELD.with(|h| h.borrow_mut().pop());
    }
}
/// `lconv` of the "C" locale as Microsoft lays it out: ten strings, eight small numbers (all
/// "not available"), then the wide forms of eight of the strings.
unsafe extern "win64" fn localeconv() -> *const usize {
    #[repr(C)]
    struct Lconv([usize; 10], [u8; 8], [usize; 8]);
    static mut L: Lconv = Lconv([0; 10], [127; 8], [0; 8]);
    static DOT: [u16; 2] = ['.' as u16, 0];
    static EMPTY: [u16; 1] = [0];
    unsafe {
        let l = &raw mut L;
        if (*l).0[0] == 0 {
            let e = c"".as_ptr() as usize;
            (*l).0 = [c".".as_ptr() as usize, e, e, e, e, e, e, e, e, e];
            let w = EMPTY.as_ptr() as usize;
            (*l).2 = [DOT.as_ptr() as usize, w, w, w, w, w, w, w];
        }
        l as *const usize
    }
}

// ---- interlocked lists: a head of two words (the first entry, a count) ----
#[repr(C, align(16))]
pub(super) struct ListHead(AtomicUsize, AtomicUsize);
unsafe extern "win64" fn initialize_slist_head(h: *mut ListHead) {
    unsafe { (*h).0.store(0, Release) };
    unsafe { (*h).1.store(0, Release) };
}
/// The entry is linked in front; the entry that was first is answered.
unsafe extern "win64" fn interlocked_push_entry_slist(h: *mut ListHead, entry: *mut usize) -> usize {
    let head = unsafe { &*h };
    let mut first = head.0.load(Acquire);
    loop {
        unsafe { *entry = first };
        match head.0.compare_exchange_weak(first, entry as usize, AcqRel, Acquire) {
            Ok(_) => break,
            Err(now) => first = now,
        }
    }
    head.1.fetch_add(1, Relaxed);
    first
}
/// The whole list taken at once: its first entry is answered and the head is empty.
unsafe extern "win64" fn interlocked_flush_slist(h: *mut ListHead) -> usize {
    let head = unsafe { &*h };
    head.1.store(0, Relaxed);
    head.0.swap(0, AcqRel)
}

pub(super) fn written() -> Vec<(&'static str, usize)> {
    macro_rules! t { ($($name:literal = $f:expr),* $(,)?) => { vec![$(($name, $f as *const () as usize)),*] } }
    t![
        "__acrt_iob_func" = acrt_iob_func, "fopen" = fopen, "_wfopen" = wfopen, "_fsopen" = fsopen, "_wfsopen" = wfsopen, "fclose" = fclose,
        "fflush" = fflush, "fread" = fread, "fwrite" = fwrite, "fgetc" = fgetc, "fputc" = fputc, "fputs" = fputs, "ungetc" = ungetc,
        "fgetwc" = fgetwc, "fputwc" = fputwc, "ungetwc" = ungetwc, "fseek" = fseek, "_fseeki64" = fseeki64, "ftell" = ftell, "rewind" = rewind,
        "fgetpos" = fgetpos, "fsetpos" = fsetpos, "setvbuf" = setvbuf, "_get_stream_buffer_pointers" = get_stream_buffer_pointers,
        "_lock_file" = lock_file, "_unlock_file" = unlock_file, "__p__commode" = p_commode, "_set_fmode" = set_fmode,
        "__stdio_common_vsprintf" = vsprintf, "__stdio_common_vsprintf_s" = vsprintf_s, "__stdio_common_vswprintf" = vswprintf,
        "__stdio_common_vswprintf_s" = vswprintf_s, "__stdio_common_vsnwprintf_s" = vsnwprintf_s, "__stdio_common_vsnprintf_s" = vsnprintf_s, "__stdio_common_vfprintf" = vfprintf,
        "__stdio_common_vfwprintf" = vfwprintf, "__stdio_common_vsscanf" = vsscanf, "__stdio_common_vswscanf" = vswscanf,
        "__pctype_func" = pctype_func, "___lc_codepage_func" = lc_codepage_func, "___lc_collate_cp_func" = lc_codepage_func,
        "___mb_cur_max_func" = mb_cur_max_func, "___lc_locale_name_func" = lc_locale_name_func, "setlocale" = setlocale,
        "_configthreadlocale" = configthreadlocale, "_lock_locales" = lock_locales, "_unlock_locales" = unlock_locales, "localeconv" = localeconv,
        "InitializeSListHead" = initialize_slist_head, "InterlockedPushEntrySList" = interlocked_push_entry_slist,
        "InterlockedFlushSList" = interlocked_flush_slist,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_printf_the_locale_and_lists_answer_as_microsofts_library() {
        let path = std::env::temp_dir().join(format!("win-stdio-test-{}.txt", std::process::id()));
        let p = std::ffi::CString::new(path.to_string_lossy().as_bytes()).unwrap();
        unsafe {
            // A file written through the stream calls and read back.
            let f = fopen(p.as_ptr() as _, c"w+b".as_ptr() as _);
            assert!(!f.is_null());
            let args = [42u64, c"text".as_ptr() as u64];
            assert_eq!(vfprintf(0, f, c"n=%d s=%s\n".as_ptr() as _, 0, args.as_ptr()), 12);
            assert_eq!((fputs(c"line two".as_ptr() as _, f), fputc(b'!' as i32, f)), (0, b'!' as i32));
            assert_eq!(ftell(f), 21);
            rewind(f);
            let mut buf = [0u8; 12];
            assert_eq!((fread(buf.as_mut_ptr(), 1, 12, f), &buf), (12, b"n=42 s=text\n"));
            assert_eq!((fgetc(f), ungetc(b'L' as i32, f), ftell(f), fgetc(f)), (b'l' as i32, b'L' as i32, 12, b'L' as i32));
            assert_eq!(fseeki64(f, -1, 2), 0);
            assert_eq!((fgetc(f), fgetc(f), (*f).eof), (b'!' as i32, EOF, true));
            let (mut b, mut pl, mut c) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            assert_eq!(get_stream_buffer_pointers(f, &mut b, &mut pl, &mut c), 0);
            assert_eq!((*b, *pl, *c), (0, 0, 0), "no buffer to look into");
            lock_file(f);
            unlock_file(f);
            assert_eq!(fclose(f), 0);
            assert!(fopen(c"/no/such/folder/x".as_ptr() as _, c"r".as_ptr() as _).is_null());
            assert_eq!(ERRNO.with(|e| e.get()), 2);
            assert_eq!(acrt_iob_func(1), acrt_iob_func(1), "one record a standard stream");
            assert!(acrt_iob_func(3).is_null());
            // The buffer forms: Microsoft's older rule, C99's rule, the checked rule.
            let mut out = [0x7fu8; 8];
            let a = [12345u64];
            assert_eq!(vsprintf(0, out.as_mut_ptr(), 5, c"%d".as_ptr() as _, 0, a.as_ptr()), 5);
            assert_eq!(&out[..6], b"12345\x7f", "just fits: no end mark");
            assert_eq!(vsprintf(0, out.as_mut_ptr(), 3, c"%d".as_ptr() as _, 0, a.as_ptr()), -1);
            assert_eq!(vsprintf(STANDARD_SNPRINTF, out.as_mut_ptr(), 3, c"%d".as_ptr() as _, 0, a.as_ptr()), 5);
            assert_eq!(&out[..3], b"12\0", "cut and ended, the full length answered");
            assert_eq!(vsprintf(STANDARD_SNPRINTF, std::ptr::null_mut(), 0, c"%d".as_ptr() as _, 0, a.as_ptr()), 5, "the length alone");
            assert_eq!(vsprintf_s(0, out.as_mut_ptr(), 5, c"%d".as_ptr() as _, 0, a.as_ptr()), -1);
            assert_eq!((out[0], ERRNO.with(|e| e.get())), (0, ERANGE));
            let mut w = [0u16; 8];
            let wf: Vec<u16> = "%d-%s\0".encode_utf16().collect();
            let ws: Vec<u16> = "ok\0".encode_utf16().collect();
            let wa = [7u64, ws.as_ptr() as u64];
            assert_eq!(vswprintf_s(0, w.as_mut_ptr(), 8, wf.as_ptr(), 0, wa.as_ptr()), 4);
            assert_eq!(String::from_utf16_lossy(&w[..4]), "7-ok");
            assert_eq!(vsnwprintf_s(0, w.as_mut_ptr(), 3, usize::MAX, wf.as_ptr(), 0, wa.as_ptr()), -1);
            assert_eq!(String::from_utf16_lossy(&w[..3]), "7-\0", "cut to the room when asked to");
            // Reading back through the buffer entry point, the length given or left to the NUL.
            let (mut major, mut minor) = (0i32, 0i32);
            let dst = [&mut major as *mut i32 as u64, &mut minor as *mut i32 as u64];
            assert_eq!(vsscanf(0, c"v12.7 rest".as_ptr() as _, usize::MAX, c"v%d.%d".as_ptr() as _, 0, dst.as_ptr()), 2);
            assert_eq!((major, minor), (12, 7));
            assert_eq!(vsscanf(0, c"v12.7".as_ptr() as _, 3, c"v%d.%d".as_ptr() as _, 0, dst.as_ptr()), 1, "only the three characters given");
            // The "C" locale's tables.
            let t = pctype_func();
            assert_eq!((*t.add(b'A' as usize), *t.add(b'z' as usize), *t.add(b'7' as usize), *t.add(b' ' as usize), *t.add(200), *t.sub(1)), (0x181, 0x102, 0x84, 0x48, 0, 0));
            assert_eq!(std::ffi::CStr::from_ptr(setlocale(0, std::ptr::null()) as _).to_bytes(), b"C");
            assert!(setlocale(0, c"fr-FR".as_ptr() as _).is_null());
            let l = localeconv();
            assert_eq!(*(*l as *const u8), b'.');
            assert_eq!(*(*l.add(11) as *const u16), '.' as u16, "the wide decimal point after the eight small numbers");
            lock_locales();
            lock_locales();
            unlock_locales();
            unlock_locales();
            // A list: pushed in front, taken whole.
            let mut head = ListHead(AtomicUsize::new(9), AtomicUsize::new(9));
            initialize_slist_head(&mut head);
            let (mut a, mut b) = ([0usize; 2], [0usize; 2]);
            assert_eq!(interlocked_push_entry_slist(&mut head, a.as_mut_ptr()), 0);
            assert_eq!(interlocked_push_entry_slist(&mut head, b.as_mut_ptr()), a.as_ptr() as usize);
            assert_eq!((interlocked_flush_slist(&mut head), b[0], interlocked_flush_slist(&mut head)), (b.as_ptr() as usize, a.as_ptr() as usize, 0));
        }
        let _ = std::fs::remove_file(path);
    }
}
