//! The C runtime as code built for Windows imports it (`api-ms-win-crt-*`, that is ucrtbase):
//! maths, strings, the heap and number conversions. Written to Windows' own contract where it
//! differs from this system's C library: `long` is 32 bits, a wide character is 16, the
//! locale is the "C" one, and `errno` is this runtime's own per thread.
//!
//! These are reached only through `GetProcAddress` (a game import), never linked by name: the
//! names are the C library's own and must not shadow it in this program.

use std::cell::Cell;
use std::ffi::c_void;

thread_local! {
    /// The thread's `errno` as Windows-built code sees it (`_errno()` hands out its address).
    pub(crate) static ERRNO: Cell<i32> = const { Cell::new(0) };
    static TOKEN: Cell<*mut u8> = const { Cell::new(std::ptr::null_mut()) };
}
pub(crate) const EINVAL: i32 = 22;
pub(crate) const ERANGE: i32 = 34;

extern "C" {
    fn malloc(n: usize) -> *mut c_void;
    fn calloc(n: usize, size: usize) -> *mut c_void;
    fn realloc(p: *mut c_void, n: usize) -> *mut c_void;
    fn free(p: *mut c_void);
    fn strtod(s: *const u8, end: *mut *mut u8) -> f64;
    fn strtof(s: *const u8, end: *mut *mut u8) -> f32;
    fn strtoll(s: *const u8, end: *mut *mut u8, base: i32) -> i64;
    fn strtoull(s: *const u8, end: *mut *mut u8, base: i32) -> u64;
    fn __errno_location() -> *mut i32;
    fn erff(x: f32) -> f32;
    fn frexp(x: f64, e: *mut i32) -> f64;
    fn ldexp(x: f64, e: i32) -> f64;
    fn modf(x: f64, i: *mut f64) -> f64;
    fn modff(x: f32, i: *mut f32) -> f32;
    fn nextafterf(x: f32, y: f32) -> f32;
    fn remainderf(x: f32, y: f32) -> f32;
}

/// One-argument and two-argument maths, by the standard library's own functions.
macro_rules! maths {
    ($($name:ident($($a:ident),+): $t:ty = $e:expr;)*) => {
        $(unsafe extern "win64" fn $name($($a: $t),+) -> $t { $e })*
        fn maths() -> Vec<(&'static str, usize)> { vec![$((stringify!($name), $name as *const () as usize)),*] }
    };
}
maths! {
    acos(x): f64 = x.acos(); acosf(x): f32 = x.acos(); asin(x): f64 = x.asin(); asinf(x): f32 = x.asin();
    atan(x): f64 = x.atan(); atanf(x): f32 = x.atan(); atan2(y, x): f64 = y.atan2(x); atan2f(y, x): f32 = y.atan2(x);
    cbrtf(x): f32 = x.cbrt(); ceilf(x): f32 = x.ceil();
    cos(x): f64 = x.cos(); cosf(x): f32 = x.cos(); sin(x): f64 = x.sin(); sinf(x): f32 = x.sin();
    tan(x): f64 = x.tan(); tanf(x): f32 = x.tan(); sinhf(x): f32 = x.sinh();
    exp(x): f64 = x.exp(); expf(x): f32 = x.exp(); exp2(x): f64 = x.exp2(); exp2f(x): f32 = x.exp2();
    log(x): f64 = x.ln(); logf(x): f32 = x.ln(); log2(x): f64 = x.log2(); log2f(x): f32 = x.log2(); log10f(x): f32 = x.log10();
    pow(x, y): f64 = x.powf(y); powf(x, y): f32 = x.powf(y);
    fmod(x, y): f64 = x % y; fmodf(x, y): f32 = x % y;
}
unsafe extern "win64" fn c_erff(x: f32) -> f32 { unsafe { erff(x) } }
unsafe extern "win64" fn c_frexp(x: f64, e: *mut i32) -> f64 { unsafe { frexp(x, e) } }
unsafe extern "win64" fn c_ldexp(x: f64, e: i32) -> f64 { unsafe { ldexp(x, e) } }
unsafe extern "win64" fn c_modf(x: f64, i: *mut f64) -> f64 { unsafe { modf(x, i) } }
unsafe extern "win64" fn c_modff(x: f32, i: *mut f32) -> f32 { unsafe { modff(x, i) } }
unsafe extern "win64" fn c_nextafterf(x: f32, y: f32) -> f32 { unsafe { nextafterf(x, y) } }
/// (`long double` is `double` on Windows.)
unsafe extern "win64" fn c_nexttowardf(x: f32, y: f64) -> f32 {
    match () {
        _ if x.is_nan() || y.is_nan() => f32::NAN,
        _ if x as f64 == y => y as f32,
        _ => unsafe { nextafterf(x, if (x as f64) < y { f32::INFINITY } else { f32::NEG_INFINITY }) },
    }
}
unsafe extern "win64" fn c_remainderf(x: f32, y: f32) -> f32 { unsafe { remainderf(x, y) } }
/// Halfway cases away from zero; `long` is 32 bits.
unsafe extern "win64" fn lroundf(x: f32) -> i32 { x.round() as i32 }
/// The class of a value as Microsoft's library numbers it: 0 zero, -1 finite, -2 denormal,
/// 1 infinite, 2 not a number.
fn class(c: std::num::FpCategory) -> i16 {
    use std::num::FpCategory::*;
    match c { Zero => 0, Normal => -1, Subnormal => -2, Infinite => 1, Nan => 2 }
}
unsafe extern "win64" fn dtest(x: *const f64) -> i16 { class(unsafe { *x }.classify()) }
unsafe extern "win64" fn fdtest(x: *const f32) -> i16 { class(unsafe { *x }.classify()) }
/// The sign as Microsoft's header tests it: the top bit of the value's high 16 bits.
unsafe extern "win64" fn fdsign(x: f32) -> i32 { ((x.to_bits() >> 16) & 0x8000) as i32 }
/// A user's maths-error handler: this runtime calls none (its maths set no such error).
unsafe extern "win64" fn setusermatherr(_handler: usize) {}

// ---- the heap: this system's own (blocks only ever go back through these four) ----
unsafe extern "win64" fn c_malloc(n: usize) -> *mut c_void { unsafe { malloc(n) } }
unsafe extern "win64" fn c_calloc(n: usize, size: usize) -> *mut c_void { unsafe { calloc(n, size) } }
unsafe extern "win64" fn c_realloc(p: *mut c_void, n: usize) -> *mut c_void { unsafe { realloc(p, n) } }
unsafe extern "win64" fn c_free(p: *mut c_void) { unsafe { free(p) } }
/// The C++ new-handler: none is installed here, so a failed allocation is not retried.
unsafe extern "win64" fn callnewh(_size: usize) -> i32 { 0 }
/// Whether `malloc` calls the new-handler: always "no" here; the mode before is returned.
unsafe extern "win64" fn set_new_mode(_mode: i32) -> i32 { 0 }

// ---- characters, in the "C" locale ----
fn ascii(c: i32) -> Option<u8> { (0..128).contains(&c).then_some(c as u8) }
unsafe extern "win64" fn isalnum(c: i32) -> i32 { ascii(c).is_some_and(|b| b.is_ascii_alphanumeric()) as i32 }
unsafe extern "win64" fn isalpha(c: i32) -> i32 { ascii(c).is_some_and(|b| b.is_ascii_alphabetic()) as i32 }
unsafe extern "win64" fn isdigit(c: i32) -> i32 { ascii(c).is_some_and(|b| b.is_ascii_digit()) as i32 }
unsafe extern "win64" fn islower(c: i32) -> i32 { ascii(c).is_some_and(|b| b.is_ascii_lowercase()) as i32 }
unsafe extern "win64" fn isupper(c: i32) -> i32 { ascii(c).is_some_and(|b| b.is_ascii_uppercase()) as i32 }
unsafe extern "win64" fn isxdigit(c: i32) -> i32 { ascii(c).is_some_and(|b| b.is_ascii_hexdigit()) as i32 }
/// Space, and the five controls from tab to carriage return.
fn space(c: u32) -> bool { c == 32 || (9..=13).contains(&c) }
unsafe extern "win64" fn isspace(c: i32) -> i32 { (c >= 0 && space(c as u32)) as i32 }
unsafe extern "win64" fn tolower(c: i32) -> i32 { ascii(c).map_or(c, |b| b.to_ascii_lowercase() as i32) }
unsafe extern "win64" fn toupper(c: i32) -> i32 { ascii(c).map_or(c, |b| b.to_ascii_uppercase() as i32) }
fn wide_char(c: u16) -> Option<char> { char::from_u32(c as u32) }
unsafe extern "win64" fn iswalnum(c: u16) -> i32 { wide_char(c).is_some_and(char::is_alphanumeric) as i32 }
unsafe extern "win64" fn iswdigit(c: u16) -> i32 { (c as u8 as u16 == c && (c as u8).is_ascii_digit()) as i32 }
unsafe extern "win64" fn iswspace(c: u16) -> i32 { wide_char(c).is_some_and(char::is_whitespace) as i32 }
unsafe extern "win64" fn iswxdigit(c: u16) -> i32 { (c as u8 as u16 == c && (c as u8).is_ascii_hexdigit()) as i32 }
/// A byte as a wide character: itself below 128, else "none" (as is the end-of-file value).
unsafe extern "win64" fn btowc(c: i32) -> u16 { ascii(c).map_or(0xffff, |b| b as u16) }

// ---- strings of bytes ----
unsafe fn len(s: *const u8) -> usize {
    let mut n = 0;
    while unsafe { *s.add(n) } != 0 { n += 1; }
    n
}
unsafe fn bytes<'a>(s: *const u8) -> &'a [u8] { unsafe { std::slice::from_raw_parts(s, len(s)) } }
unsafe extern "win64" fn strlen(s: *const u8) -> usize { unsafe { len(s) } }
/// The length, at most `max` (the bytes after a NUL within `max` are not read).
unsafe extern "win64" fn strncnt(s: *const u8, max: usize) -> usize {
    (0..max).find(|&i| unsafe { *s.add(i) } == 0).unwrap_or(max)
}
/// Bytes compared as unsigned up to the first difference or `n`; `fold`: letters' case aside.
unsafe fn compare(a: *const u8, b: *const u8, n: usize, fold: bool) -> i32 {
    for i in 0..n {
        let (mut x, mut y) = unsafe { (*a.add(i), *b.add(i)) };
        if fold { (x, y) = (x.to_ascii_lowercase(), y.to_ascii_lowercase()); }
        if x != y { return if x < y { -1 } else { 1 }; }
        if x == 0 { break; }
    }
    0
}
unsafe extern "win64" fn strcmp(a: *const u8, b: *const u8) -> i32 { unsafe { compare(a, b, usize::MAX, false) } }
unsafe extern "win64" fn strncmp(a: *const u8, b: *const u8, n: usize) -> i32 { unsafe { compare(a, b, n, false) } }
unsafe extern "win64" fn stricmp(a: *const u8, b: *const u8) -> i32 { unsafe { compare(a, b, usize::MAX, true) } }
unsafe extern "win64" fn strnicmp(a: *const u8, b: *const u8, n: usize) -> i32 { unsafe { compare(a, b, n, true) } }
unsafe extern "win64" fn strcpy(d: *mut u8, s: *const u8) -> *mut u8 {
    unsafe { std::ptr::copy(s, d, len(s) + 1) };
    d
}
unsafe extern "win64" fn strcat(d: *mut u8, s: *const u8) -> *mut u8 {
    unsafe { std::ptr::copy(s, d.add(len(d)), len(s) + 1) };
    d
}
/// At most `n` bytes of `s`, the rest of the `n` zeroed: no NUL when `s` has `n` or more.
unsafe extern "win64" fn strncpy(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    let k = unsafe { strncnt(s, n) };
    unsafe {
        std::ptr::copy(s, d, k);
        std::ptr::write_bytes(d.add(k), 0, n - k);
    }
    d
}
unsafe extern "win64" fn strncat(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    let (at, k) = unsafe { (len(d), strncnt(s, n)) };
    unsafe {
        std::ptr::copy(s, d.add(at), k);
        *d.add(at + k) = 0;
    }
    d
}
/// The checked copies: a bad pointer or a destination too small empties the destination and
/// answers the error (EINVAL, ERANGE); Microsoft's library also calls the program's
/// invalid-parameter handler there, which this runtime does not have.
unsafe fn checked(d: *mut u8, cap: usize, at: usize, s: *const u8, k: usize) -> i32 {
    if d.is_null() || cap == 0 { return EINVAL; }
    if s.is_null() || at >= cap {
        unsafe { *d = 0 };
        return EINVAL;
    }
    if at + k + 1 > cap {
        unsafe { *d = 0 };
        return ERANGE;
    }
    unsafe {
        std::ptr::copy(s, d.add(at), k);
        *d.add(at + k) = 0;
    }
    0
}
unsafe extern "win64" fn strcpy_s(d: *mut u8, cap: usize, s: *const u8) -> i32 {
    unsafe { checked(d, cap, 0, s, if s.is_null() { 0 } else { len(s) }) }
}
unsafe extern "win64" fn strcat_s(d: *mut u8, cap: usize, s: *const u8) -> i32 {
    let at = if d.is_null() { 0 } else { unsafe { strncnt(d, cap) } };
    unsafe { checked(d, cap, at, s, if s.is_null() { 0 } else { len(s) }) }
}
/// `n` of all ones (`_TRUNCATE`): as much as fits, and the answer 80 (STRUNCATE) when cut.
unsafe extern "win64" fn strncpy_s(d: *mut u8, cap: usize, s: *const u8, n: usize) -> i32 {
    let k = if s.is_null() { 0 } else { unsafe { strncnt(s, n) } };
    if n == usize::MAX && !d.is_null() && cap != 0 && !s.is_null() && k + 1 > cap {
        unsafe { checked(d, cap, 0, s, cap - 1) };
        return 80;
    }
    unsafe { checked(d, cap, 0, s, k) }
}
/// The first byte of `s` from its start that `stop` takes, or its NUL: read up to there and no
/// further (a scan of the whole string first made a parse of a large text, one call a field,
/// take time by the square of its length).
unsafe fn first(s: *const u8, stop: impl Fn(u8) -> bool) -> usize {
    let mut n = 0;
    while unsafe { *s.add(n) } != 0 && !stop(unsafe { *s.add(n) }) { n += 1; }
    n
}
unsafe extern "win64" fn strcspn(s: *const u8, reject: *const u8) -> usize {
    let r = unsafe { bytes(reject) };
    unsafe { first(s, |c| r.contains(&c)) }
}
unsafe extern "win64" fn strpbrk(s: *const u8, accept: *const u8) -> *const u8 {
    let a = unsafe { bytes(accept) };
    let i = unsafe { first(s, |c| a.contains(&c)) };
    if unsafe { *s.add(i) } == 0 { std::ptr::null() } else { unsafe { s.add(i) } }
}
unsafe extern "win64" fn strtok_s(s: *mut u8, delims: *const u8, state: *mut *mut u8) -> *mut u8 {
    let d = unsafe { bytes(delims) };
    let mut p = if s.is_null() { unsafe { *state } } else { s };
    if p.is_null() { return p; }
    unsafe {
        while *p != 0 && d.contains(&*p) { p = p.add(1); }
        if *p == 0 {
            *state = p;
            return std::ptr::null_mut();
        }
        let token = p;
        while *p != 0 && !d.contains(&*p) { p = p.add(1); }
        if *p != 0 {
            *p = 0;
            p = p.add(1);
        }
        *state = p;
        token
    }
}
/// The unchecked form keeps its place per thread, as Microsoft's does.
unsafe extern "win64" fn strtok(s: *mut u8, delims: *const u8) -> *mut u8 {
    let mut state = TOKEN.with(|t| t.get());
    let r = unsafe { strtok_s(s, delims, &mut state) };
    TOKEN.with(|t| t.set(state));
    r
}

// ---- strings of 16-bit characters ----
unsafe fn wlen(s: *const u16) -> usize {
    let mut n = 0;
    while unsafe { *s.add(n) } != 0 { n += 1; }
    n
}
unsafe extern "win64" fn wcslen(s: *const u16) -> usize { unsafe { wlen(s) } }
unsafe extern "win64" fn wcsnlen(s: *const u16, max: usize) -> usize {
    (0..max).find(|&i| unsafe { *s.add(i) } == 0).unwrap_or(max)
}
fn wfold(c: u16) -> u16 { if (b'A' as u16..=b'Z' as u16).contains(&c) { c + 32 } else { c } }
unsafe fn wcompare(a: *const u16, b: *const u16, n: usize, fold: bool) -> i32 {
    for i in 0..n {
        let (mut x, mut y) = unsafe { (*a.add(i), *b.add(i)) };
        if fold { (x, y) = (wfold(x), wfold(y)); }
        if x != y { return if x < y { -1 } else { 1 }; }
        if x == 0 { break; }
    }
    0
}
unsafe extern "win64" fn wcscmp(a: *const u16, b: *const u16) -> i32 { unsafe { wcompare(a, b, usize::MAX, false) } }
/// (The "C" locale collates by code.)
unsafe extern "win64" fn wcscoll(a: *const u16, b: *const u16) -> i32 { unsafe { wcompare(a, b, usize::MAX, false) } }
unsafe extern "win64" fn wcsicoll(a: *const u16, b: *const u16) -> i32 { unsafe { wcompare(a, b, usize::MAX, true) } }
unsafe extern "win64" fn wcsnicmp(a: *const u16, b: *const u16, n: usize) -> i32 { unsafe { wcompare(a, b, n, true) } }
unsafe extern "win64" fn wcsncpy(d: *mut u16, s: *const u16, n: usize) -> *mut u16 {
    let k = unsafe { wcsnlen(s, n) };
    unsafe {
        std::ptr::copy(s, d, k);
        std::ptr::write_bytes(d.add(k), 0, n - k);
    }
    d
}
unsafe fn wchecked(d: *mut u16, cap: usize, at: usize, s: *const u16) -> i32 {
    if d.is_null() || cap == 0 { return EINVAL; }
    if s.is_null() || at >= cap {
        unsafe { *d = 0 };
        return EINVAL;
    }
    let k = unsafe { wlen(s) };
    if at + k + 1 > cap {
        unsafe { *d = 0 };
        return ERANGE;
    }
    unsafe { std::ptr::copy(s, d.add(at), k + 1) };
    0
}
unsafe extern "win64" fn wcscpy_s(d: *mut u16, cap: usize, s: *const u16) -> i32 { unsafe { wchecked(d, cap, 0, s) } }
unsafe extern "win64" fn wcscat_s(d: *mut u16, cap: usize, s: *const u16) -> i32 {
    let at = if d.is_null() { 0 } else { unsafe { wcsnlen(d, cap) } };
    unsafe { wchecked(d, cap, at, s) }
}
unsafe extern "win64" fn wcsdup(s: *const u16) -> *mut u16 {
    if s.is_null() { return std::ptr::null_mut(); }
    let n = unsafe { wlen(s) } + 1;
    let p = unsafe { malloc(n * 2) } as *mut u16;
    if !p.is_null() { unsafe { std::ptr::copy_nonoverlapping(s, p, n) }; }
    p
}

// ---- numbers from text ----
/// This system's parser, its range error carried into this runtime's `errno`.
unsafe fn ranged<T>(f: impl FnOnce() -> T) -> T {
    unsafe { *__errno_location() = 0 };
    let v = f();
    if unsafe { *__errno_location() } == ERANGE { ERRNO.with(|e| e.set(ERANGE)); }
    v
}
/// A 64-bit result as Windows' 32-bit `long`: held to its range, with the range error.
fn long(v: i64) -> i32 {
    v.try_into().unwrap_or_else(|_| {
        ERRNO.with(|e| e.set(ERANGE));
        if v < 0 { i32::MIN } else { i32::MAX }
    })
}
unsafe extern "win64" fn c_strtod(s: *const u8, end: *mut *mut u8) -> f64 { unsafe { ranged(|| strtod(s, end)) } }
unsafe extern "win64" fn c_strtof(s: *const u8, end: *mut *mut u8) -> f32 { unsafe { ranged(|| strtof(s, end)) } }
unsafe extern "win64" fn atof(s: *const u8) -> f64 { unsafe { strtod(s, std::ptr::null_mut()) } }
unsafe extern "win64" fn c_strtoll(s: *const u8, end: *mut *mut u8, base: i32) -> i64 { unsafe { ranged(|| strtoll(s, end, base)) } }
unsafe extern "win64" fn c_strtoull(s: *const u8, end: *mut *mut u8, base: i32) -> u64 { unsafe { ranged(|| strtoull(s, end, base)) } }
unsafe extern "win64" fn strtol(s: *const u8, end: *mut *mut u8, base: i32) -> i32 { long(unsafe { ranged(|| strtoll(s, end, base)) }) }
unsafe extern "win64" fn strtoul(s: *const u8, end: *mut *mut u8, base: i32) -> u32 {
    // A minus sign negates within 32 bits, as the standard says; past 32 bits is the range error.
    let negative = unsafe { *s.add(first(s, |c| !space(c as u32))) } == b'-';
    let v = unsafe { ranged(|| strtoull(s, end, base)) };
    let magnitude = if negative { v.wrapping_neg() } else { v };
    if magnitude > u32::MAX as u64 {
        ERRNO.with(|e| e.set(ERANGE));
        return u32::MAX;
    }
    if negative { (magnitude as u32).wrapping_neg() } else { magnitude as u32 }
}
/// The `ato` family: no error is reported; out of range is the range's end.
unsafe extern "win64" fn atoll(s: *const u8) -> i64 { unsafe { strtoll(s, std::ptr::null_mut(), 10) } }
unsafe extern "win64" fn atoi(s: *const u8) -> i32 {
    let v = unsafe { strtoll(s, std::ptr::null_mut(), 10) };
    v.clamp(i32::MIN as i64, i32::MAX as i64) as i32
}
/// The number as text in `radix` (2 to 36); in radix 10 a negative number has its sign, in any
/// other its 32 bits are written as unsigned.
unsafe extern "win64" fn itoa(v: i32, out: *mut u8, radix: i32) -> *mut u8 {
    if !(2..=36).contains(&radix) {
        ERRNO.with(|e| e.set(EINVAL));
        unsafe { *out = 0 };
        return out;
    }
    let negative = radix == 10 && v < 0;
    let mut n = if negative { (v as i64).unsigned_abs() } else { v as u32 as u64 };
    let mut digits = Vec::new();
    loop {
        digits.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(n % radix as u64) as usize]);
        n /= radix as u64;
        if n == 0 { break; }
    }
    if negative { digits.push(b'-'); }
    digits.reverse();
    digits.push(0);
    unsafe { std::ptr::copy_nonoverlapping(digits.as_ptr(), out, digits.len()) };
    out
}

/// Every function here by the name code built for Windows imports it under.
pub(crate) fn written() -> Vec<(&'static str, usize)> {
    macro_rules! t { ($($name:literal = $f:expr),* $(,)?) => { vec![$(($name, $f as *const () as usize)),*] } }
    let mut v = maths();
    v.extend(t![
        "erff" = c_erff, "frexp" = c_frexp, "ldexp" = c_ldexp, "modf" = c_modf, "modff" = c_modff, "nextafterf" = c_nextafterf,
        "nexttowardf" = c_nexttowardf, "remainderf" = c_remainderf, "lroundf" = lroundf, "_dtest" = dtest, "_fdtest" = fdtest,
        "_fdsign" = fdsign, "__setusermatherr" = setusermatherr,
        "malloc" = c_malloc, "calloc" = c_calloc, "realloc" = c_realloc, "free" = c_free, "_callnewh" = callnewh, "_set_new_mode" = set_new_mode,
        "isalnum" = isalnum, "isalpha" = isalpha, "isdigit" = isdigit, "islower" = islower, "isupper" = isupper, "isxdigit" = isxdigit,
        "isspace" = isspace, "tolower" = tolower, "toupper" = toupper, "iswalnum" = iswalnum, "iswdigit" = iswdigit, "iswspace" = iswspace,
        "iswxdigit" = iswxdigit, "btowc" = btowc,
        "strlen" = strlen, "__strncnt" = strncnt, "strcmp" = strcmp, "strncmp" = strncmp, "_stricmp" = stricmp, "_strnicmp" = strnicmp,
        "strcpy" = strcpy, "strcat" = strcat, "strncpy" = strncpy, "strncat" = strncat, "strcpy_s" = strcpy_s, "strcat_s" = strcat_s,
        "strncpy_s" = strncpy_s, "strcspn" = strcspn, "strpbrk" = strpbrk, "strtok" = strtok, "strtok_s" = strtok_s,
        "wcslen" = wcslen, "wcsnlen" = wcsnlen, "wcscmp" = wcscmp, "wcscoll" = wcscoll, "_wcsicoll" = wcsicoll, "_wcsnicmp" = wcsnicmp,
        "wcsncpy" = wcsncpy, "wcscpy_s" = wcscpy_s, "wcscat_s" = wcscat_s, "_wcsdup" = wcsdup,
        "strtod" = c_strtod, "strtof" = c_strtof, "atof" = atof, "strtoll" = c_strtoll, "_strtoi64" = c_strtoll, "strtoull" = c_strtoull,
        "_strtoui64" = c_strtoull, "strtol" = strtol, "strtoul" = strtoul, "atol" = atoi, "atoi" = atoi, "atoll" = atoll, "_itoa" = itoa,
    ]);
    v.extend(start::written());
    v.extend(stdio::written());
    v
}

mod format;
mod scan;
mod start;
mod stdio;
#[cfg(test)]
mod tests;
