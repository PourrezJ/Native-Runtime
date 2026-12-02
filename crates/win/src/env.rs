//! The process environment and the debug-output calls, as a console title's libraries use them.
//!
//! The environment is this process's own table, empty at start (a title on the console inherits
//! none of this machine's variables): what a library puts there (`_putenv_s`,
//! SetEnvironmentVariableA) is what it reads back (GetEnvironmentVariableA). Names compare
//! without case, as Windows compares them. Debug output goes nowhere (no debugger is attached);
//! a DebugBreak raises the breakpoint exception, as Windows does. FormatMessageW has no message
//! table: it answers 0 with ERROR_MR_MID_NOT_FOUND, and its caller prints the number.

use std::sync::Mutex;

static VARS: Mutex<Vec<(String, Vec<u8>)>> = Mutex::new(Vec::new());

const EINVAL: i32 = 22;
const ERANGE: i32 = 34;
const EILSEQ: i32 = 42;
const STRUNCATE: i32 = 80;
const ERROR_ENVVAR_NOT_FOUND: u32 = 203;
const ERROR_MR_MID_NOT_FOUND: u32 = 317;

unsafe fn bytes(p: *const u8) -> Vec<u8> {
    let n = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
    unsafe { std::slice::from_raw_parts(p, n) }.to_vec()
}

/// `value` under `name` (None or empty: the variable is removed, as both calls remove it).
fn set(name: &[u8], value: Option<&[u8]>) {
    let key = String::from_utf8_lossy(name).to_lowercase();
    let mut v = VARS.lock().unwrap_or_else(|e| e.into_inner());
    v.retain(|(k, _)| *k != key);
    if let Some(value) = value.filter(|x| !x.is_empty()) {
        v.push((key, value.to_vec()));
    }
}

fn get(name: &[u8]) -> Option<Vec<u8>> {
    let key = String::from_utf8_lossy(name).to_lowercase();
    VARS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone())
}

unsafe extern "win64" fn putenv_s(name: *const u8, value: *const u8) -> i32 {
    if name.is_null() || value.is_null() {
        return EINVAL;
    }
    let (n, v) = unsafe { (bytes(name), bytes(value)) };
    if n.is_empty() || n.contains(&b'=') {
        return EINVAL;
    }
    set(&n, Some(&v));
    0
}

/// The value's length without its terminator when it fits `buf` (`size` bytes, terminator
/// included); the size needed, terminator included, when it does not; 0 and
/// ERROR_ENVVAR_NOT_FOUND for no such variable.
#[no_mangle]
pub unsafe extern "win64" fn GetEnvironmentVariableA(name: *const u8, buf: *mut u8, size: u32) -> u32 {
    let Some(v) = (!name.is_null()).then(|| get(&unsafe { bytes(name) })).flatten() else {
        crate::fail(ERROR_ENVVAR_NOT_FOUND);
        return 0;
    };
    if buf.is_null() || (size as usize) < v.len() + 1 {
        return v.len() as u32 + 1;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(v.as_ptr(), buf, v.len());
        *buf.add(v.len()) = 0;
    }
    v.len() as u32
}

#[no_mangle]
pub unsafe extern "win64" fn SetEnvironmentVariableA(name: *const u8, value: *const u8) -> i32 {
    if name.is_null() || unsafe { *name } == 0 {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    let v = (!value.is_null()).then(|| unsafe { bytes(value) });
    // A null value removes the variable; an empty one is a variable that is there and empty.
    let key = unsafe { bytes(name) };
    match v {
        Some(v) if v.is_empty() => {
            let k = String::from_utf8_lossy(&key).to_lowercase();
            let mut all = VARS.lock().unwrap_or_else(|e| e.into_inner());
            all.retain(|(x, _)| *x != k);
            all.push((k, Vec::new()));
        }
        v => set(&key, v.as_deref()),
    }
    1
}

#[no_mangle]
pub unsafe extern "win64" fn OutputDebugStringA(_text: *const u8) {}
#[no_mangle]
pub unsafe extern "win64" fn OutputDebugStringW(_text: *const u16) {}

/// The breakpoint exception (0x80000003), as Windows raises it with no debugger attached.
#[no_mangle]
pub unsafe extern "win64" fn DebugBreak() {
    unsafe { crate::extra::RaiseException(0x8000_0003, 0, 0, std::ptr::null()) };
}

#[no_mangle]
pub unsafe extern "win64" fn FormatMessageW(_flags: u32, _source: usize, _id: u32, _lang: u32, _buf: *mut u16, _size: u32, _args: usize) -> u32 {
    crate::fail(ERROR_MR_MID_NOT_FOUND);
    0
}

/// The sign as Microsoft's header tests it: the top bit of the value's high 16 bits (a long
/// double is a double in this ABI).
unsafe extern "win64" fn dsign(x: f64) -> i32 {
    ((x.to_bits() >> 48) & 0x8000) as i32
}

/// wcstombs_s in the "C" locale: each character under 256 is one byte, any other is EILSEQ.
/// `count` characters at most (`usize::MAX`, _TRUNCATE: what fits, answered STRUNCATE when cut);
/// `*converted` is the bytes written with the terminator. A null `out` asks for the size.
unsafe extern "win64" fn wcstombs_s(converted: *mut usize, out: *mut u8, size: usize, text: *const u16, count: usize) -> i32 {
    let put = |n: usize| {
        if !converted.is_null() {
            unsafe { *converted = n };
        }
    };
    put(0);
    if text.is_null() || (out.is_null() != (size == 0)) {
        return EINVAL;
    }
    let len = (0..).take_while(|&i| unsafe { *text.add(i) } != 0).count();
    let src = unsafe { std::slice::from_raw_parts(text, len) };
    if src.iter().any(|&c| c > 255) {
        if !out.is_null() {
            unsafe { *out = 0 };
        }
        return EILSEQ;
    }
    if out.is_null() {
        put(len + 1);
        return 0;
    }
    let truncate = count == usize::MAX;
    let want = len.min(count);
    let (n, r) = if want < size {
        (want, 0)
    } else if truncate {
        (size - 1, STRUNCATE)
    } else {
        unsafe { *out = 0 };
        return ERANGE;
    };
    for (i, &c) in src[..n].iter().enumerate() {
        unsafe { *out.add(i) = c as u8 };
    }
    unsafe { *out.add(n) = 0 };
    put(n + 1);
    r
}

pub(crate) fn written() -> Vec<(&'static str, usize)> {
    vec![
        ("_putenv_s", putenv_s as *const () as usize),
        ("GetEnvironmentVariableA", GetEnvironmentVariableA as *const () as usize),
        ("SetEnvironmentVariableA", SetEnvironmentVariableA as *const () as usize),
        ("OutputDebugStringA", OutputDebugStringA as *const () as usize),
        ("OutputDebugStringW", OutputDebugStringW as *const () as usize),
        ("DebugBreak", DebugBreak as *const () as usize),
        ("FormatMessageW", FormatMessageW as *const () as usize),
        ("_dsign", dsign as *const () as usize),
        ("_ldsign", dsign as *const () as usize),
        ("wcstombs_s", wcstombs_s as *const () as usize),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variable_put_is_read_back_whatever_its_case_and_a_missing_one_is_said_so() {
        unsafe {
            assert_eq!(putenv_s(c"Onyx_Test_A".as_ptr() as _, c"value".as_ptr() as _), 0);
            let mut buf = [0xccu8; 16];
            assert_eq!(GetEnvironmentVariableA(c"ONYX_TEST_A".as_ptr() as _, buf.as_mut_ptr(), 16), 5);
            assert_eq!(&buf[..6], b"value\0");
            assert_eq!(GetEnvironmentVariableA(c"onyx_test_a".as_ptr() as _, buf.as_mut_ptr(), 3), 6, "too small: the size needed");
            assert_eq!(SetEnvironmentVariableA(c"onyx_test_a".as_ptr() as _, std::ptr::null()), 1);
            assert_eq!(GetEnvironmentVariableA(c"onyx_test_a".as_ptr() as _, buf.as_mut_ptr(), 16), 0);
            assert_eq!(putenv_s(c"a=b".as_ptr() as _, c"x".as_ptr() as _), EINVAL);
        }
    }

    #[test]
    fn wide_text_becomes_bytes_with_the_sizes_the_c_library_gives() {
        unsafe {
            let text: Vec<u16> = "abcdef\0".encode_utf16().collect();
            let (mut n, mut out) = (0usize, [0xccu8; 8]);
            assert_eq!(wcstombs_s(&mut n, std::ptr::null_mut(), 0, text.as_ptr(), 0), 0);
            assert_eq!(n, 7);
            assert_eq!(wcstombs_s(&mut n, out.as_mut_ptr(), 8, text.as_ptr(), usize::MAX), 0);
            assert_eq!((n, &out[..7]), (7, &b"abcdef\0"[..]));
            assert_eq!(wcstombs_s(&mut n, out.as_mut_ptr(), 4, text.as_ptr(), usize::MAX), STRUNCATE);
            assert_eq!((n, &out[..4]), (4, &b"abc\0"[..]));
            assert_eq!(wcstombs_s(&mut n, out.as_mut_ptr(), 4, text.as_ptr(), 6), ERANGE);
            let far: Vec<u16> = vec![0x4e2d, 0];
            assert_eq!(wcstombs_s(&mut n, out.as_mut_ptr(), 8, far.as_ptr(), usize::MAX), EILSEQ);
            assert_eq!(dsign(-0.0), 0x8000);
            assert_eq!(dsign(1.5), 0);
        }
    }
}
