use super::*;

/// A function as a game import reaches it: by its Windows name, through the table.
fn by_name(name: &str) -> usize {
    written().iter().find(|w| w.0 == name).unwrap_or_else(|| panic!("{name} is not written")).1
}
macro_rules! call {
    ($name:literal as fn($($t:ty),*) -> $r:ty; $($a:expr),*) => {
        unsafe { std::mem::transmute::<usize, unsafe extern "win64" fn($($t),*) -> $r>(by_name($name))($($a),*) }
    };
}
fn text(p: *const u8) -> String {
    unsafe { String::from_utf8_lossy(bytes(p)).into_owned() }
}

#[test]
fn every_name_is_there_once_and_the_lists_asked_for_are_whole() {
    let mut names: Vec<&str> = written().iter().map(|w| w.0).collect();
    let all = names.len();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), all);
    for n in ["acos", "tanf", "pow", "_fdtest", "malloc", "_set_new_mode", "isalnum", "wcsnlen", "_strtoui64", "strtok_s", "_itoa", "btowc"] {
        by_name(n);
    }
}

#[test]
fn maths_answer_as_the_c_library_and_classes_as_microsofts() {
    assert_eq!(call!("pow" as fn(f64, f64) -> f64; 2.0, 10.0), 1024.0);
    assert_eq!(call!("atan2f" as fn(f32, f32) -> f32; 1.0, 1.0), std::f32::consts::FRAC_PI_4);
    assert_eq!(call!("fmod" as fn(f64, f64) -> f64; -7.5, 2.0), -1.5, "the sign of the first");
    assert_eq!(call!("remainderf" as fn(f32, f32) -> f32; 7.5, 2.0), -0.5, "to the nearest multiple");
    assert_eq!(call!("lroundf" as fn(f32) -> i32; -2.5), -3, "halves away from zero");
    let mut e = 0;
    assert_eq!((call!("frexp" as fn(f64, *mut i32) -> f64; 12.0, &mut e), e), (0.75, 4));
    assert_eq!(call!("ldexp" as fn(f64, i32) -> f64; 0.75, 4), 12.0);
    assert!(call!("nexttowardf" as fn(f32, f64) -> f32; 1.0, 2.0) > 1.0);
    for (v, class) in [(0.0f32, 0i16), (1.5, -1), (1e-40, -2), (f32::INFINITY, 1), (f32::NAN, 2)] {
        assert_eq!(call!("_fdtest" as fn(*const f32) -> i16; &v), class, "{v}");
    }
    assert_eq!((call!("_fdsign" as fn(f32) -> i32; -1.0), call!("_fdsign" as fn(f32) -> i32; 1.0)), (0x8000, 0));
}

#[test]
fn strings_copy_compare_and_cut_to_the_contract() {
    let mut buf = [0xaau8; 16];
    let d = buf.as_mut_ptr();
    call!("strcpy" as fn(*mut u8, *const u8) -> *mut u8; d, c"abc".as_ptr() as _);
    call!("strcat" as fn(*mut u8, *const u8) -> *mut u8; d, c"def".as_ptr() as _);
    assert_eq!((text(d), call!("strlen" as fn(*const u8) -> usize; d)), ("abcdef".to_string(), 6));
    call!("strncpy" as fn(*mut u8, *const u8, usize) -> *mut u8; d, c"xy".as_ptr() as _, 5);
    assert_eq!(&buf[..7], b"xy\0\0\0f\0", "the rest of the count zeroed, nothing past it");
    assert_eq!(call!("strcmp" as fn(*const u8, *const u8) -> i32; c"a\x7f".as_ptr() as _, c"a\xff".as_ptr() as _), -1, "bytes compare unsigned");
    assert_eq!(call!("_stricmp" as fn(*const u8, *const u8) -> i32; c"HeLLo".as_ptr() as _, c"hello".as_ptr() as _), 0);
    assert_eq!(call!("_strnicmp" as fn(*const u8, *const u8, usize) -> i32; c"abcX".as_ptr() as _, c"ABCy".as_ptr() as _, 3), 0);
    assert_eq!(call!("strcspn" as fn(*const u8, *const u8) -> usize; c"key=value".as_ptr() as _, c"=:".as_ptr() as _), 3);
    // The checked copies: too small empties the destination and says so.
    let mut small = [b'z'; 4];
    assert_eq!(call!("strcpy_s" as fn(*mut u8, usize, *const u8) -> i32; small.as_mut_ptr(), 4, c"abcd".as_ptr() as _), ERANGE);
    assert_eq!(small[0], 0);
    assert_eq!(call!("strcpy_s" as fn(*mut u8, usize, *const u8) -> i32; small.as_mut_ptr(), 4, c"abc".as_ptr() as _), 0);
    assert_eq!(call!("strcat_s" as fn(*mut u8, usize, *const u8) -> i32; small.as_mut_ptr(), 4, c"d".as_ptr() as _), ERANGE);
    assert_eq!(call!("strncpy_s" as fn(*mut u8, usize, *const u8, usize) -> i32; small.as_mut_ptr(), 4, c"abcdef".as_ptr() as _, usize::MAX), 80, "cut to fit when asked to");
    assert_eq!(text(small.as_ptr()), "abc");
    assert_eq!(call!("strcpy_s" as fn(*mut u8, usize, *const u8) -> i32; std::ptr::null_mut(), 4, c"a".as_ptr() as _), EINVAL);
    // Tokens: the string is cut in place; each thread keeps its own place.
    let mut line = *b"a, b,,c\0";
    let mut state = std::ptr::null_mut();
    let mut seen = Vec::new();
    let mut t = call!("strtok_s" as fn(*mut u8, *const u8, *mut *mut u8) -> *mut u8; line.as_mut_ptr(), c", ".as_ptr() as _, &mut state);
    while !t.is_null() {
        seen.push(text(t));
        t = call!("strtok_s" as fn(*mut u8, *const u8, *mut *mut u8) -> *mut u8; std::ptr::null_mut(), c", ".as_ptr() as _, &mut state);
    }
    assert_eq!(seen, ["a", "b", "c"]);
    // Wide strings are 16 bits a character.
    let w: Vec<u16> = "Héllo\0".encode_utf16().collect();
    assert_eq!(call!("wcslen" as fn(*const u16) -> usize; w.as_ptr()), 5);
    let mut wd = [0u16; 8];
    assert_eq!(call!("wcscpy_s" as fn(*mut u16, usize, *const u16) -> i32; wd.as_mut_ptr(), 8, w.as_ptr()), 0);
    assert_eq!(call!("wcscat_s" as fn(*mut u16, usize, *const u16) -> i32; wd.as_mut_ptr(), 8, w.as_ptr()), ERANGE);
    let upper: Vec<u16> = "HELLO\0".encode_utf16().collect();
    let lower: Vec<u16> = "hello\0".encode_utf16().collect();
    assert_eq!(call!("_wcsnicmp" as fn(*const u16, *const u16, usize) -> i32; upper.as_ptr(), lower.as_ptr(), 5), 0);
    let copy = call!("_wcsdup" as fn(*const u16) -> *mut u16; w.as_ptr());
    assert_eq!(call!("wcscmp" as fn(*const u16, *const u16) -> i32; copy, w.as_ptr()), 0);
    call!("free" as fn(*mut c_void) -> (); copy as *mut c_void);
    assert_eq!((call!("isalnum" as fn(i32) -> i32; 'z' as i32), call!("isalnum" as fn(i32) -> i32; 0xe9), call!("toupper" as fn(i32) -> i32; 'q' as i32)), (1, 0, 'Q' as i32));
    assert_eq!((call!("btowc" as fn(i32) -> u16; 65), call!("btowc" as fn(i32) -> u16; -1)), (65, 0xffff));
}

/// A parse reads no further than the bytes it needs: a field at the end of a page with no NUL
/// before the next, unreadable, page is read whole (a scan of the string to its NUL first made
/// a parse of a large text, a call a field, take time by the square of its length).
#[test]
fn a_parse_reads_only_what_it_needs() {
    extern "C" {
        fn mmap(a: *mut c_void, n: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut c_void;
        fn mprotect(a: *mut c_void, n: usize, prot: i32) -> i32;
        fn munmap(a: *mut c_void, n: usize) -> i32;
    }
    let page = 4096;
    let base = unsafe {
        let base = mmap(std::ptr::null_mut(), 2 * page, 3, 0x22, -1, 0) as *mut u8;
        assert!(!base.is_null() && base as isize != -1);
        assert_eq!(mprotect(base.add(page) as *mut c_void, page, 0), 0);
        std::ptr::write_bytes(base, b'7', page);
        let text = b"  -12 ,";
        std::ptr::copy_nonoverlapping(text.as_ptr(), base.add(page - text.len()), text.len());
        base
    };
    let mut end = std::ptr::null_mut();
    let s = unsafe { base.add(page - 7) } as *const u8;
    assert_eq!(call!("strtoul" as fn(*const u8, *mut *mut u8, i32) -> u32; s, &mut end, 10), (-12i32) as u32);
    assert_eq!(end as usize, s as usize + 5);
    assert_eq!(call!("strcspn" as fn(*const u8, *const u8) -> usize; s, c",".as_ptr() as _), 6);
    assert_eq!(call!("strpbrk" as fn(*const u8, *const u8) -> *const u8; s, c",".as_ptr() as _) as usize, s as usize + 6);
    // A scan of the text with no length given (up to its NUL): it reads its fields and stops.
    let mut v = 0i32;
    let dst = [&mut v as *mut i32 as u64];
    assert_eq!(call!("__stdio_common_vsscanf" as fn(u64, *const u8, usize, *const u8, usize, *const u64) -> i32; 0, s, usize::MAX, c"%d".as_ptr() as _, 0, dst.as_ptr()), 1);
    assert_eq!(v, -12);
    unsafe { munmap(base as *mut c_void, 2 * page) };
    // Their answers at a string's end are unchanged.
    assert_eq!(call!("strcspn" as fn(*const u8, *const u8) -> usize; c"abc".as_ptr() as _, c",".as_ptr() as _), 3);
    assert!(call!("strpbrk" as fn(*const u8, *const u8) -> *const u8; c"abc".as_ptr() as _, c",".as_ptr() as _).is_null());
    assert_eq!(call!("strtoul" as fn(*const u8, *mut *mut u8, i32) -> u32; c"   ".as_ptr() as _, &mut end, 10), 0);
}

#[test]
fn numbers_are_read_with_windows_32_bit_long() {
    let mut end = std::ptr::null_mut();
    let s = c"  -123abc".as_ptr() as *const u8;
    assert_eq!(call!("strtol" as fn(*const u8, *mut *mut u8, i32) -> i32; s, &mut end, 10), -123);
    assert_eq!(text(end), "abc");
    ERRNO.with(|e| e.set(0));
    assert_eq!(call!("strtol" as fn(*const u8, *mut *mut u8, i32) -> i32; c"99999999999".as_ptr() as _, &mut end, 10), i32::MAX, "past 32 bits: held");
    assert_eq!(ERRNO.with(|e| e.get()), ERANGE);
    assert_eq!(call!("strtoul" as fn(*const u8, *mut *mut u8, i32) -> u32; c"0xFFFFFFFF".as_ptr() as _, &mut end, 16), u32::MAX);
    assert_eq!(call!("strtoul" as fn(*const u8, *mut *mut u8, i32) -> u32; c"-1".as_ptr() as _, &mut end, 10), u32::MAX, "a minus negates within 32 bits");
    assert_eq!(call!("strtoul" as fn(*const u8, *mut *mut u8, i32) -> u32; c"4294967296".as_ptr() as _, &mut end, 10), u32::MAX);
    assert_eq!(call!("_strtoi64" as fn(*const u8, *mut *mut u8, i32) -> i64; c"-9000000000".as_ptr() as _, &mut end, 10), -9_000_000_000);
    assert_eq!(call!("atoi" as fn(*const u8) -> i32; c"42 apples".as_ptr() as _), 42);
    assert_eq!(call!("atof" as fn(*const u8) -> f64; c"1.5e2".as_ptr() as _), 150.0);
    assert_eq!(call!("strtof" as fn(*const u8, *mut *mut u8) -> f32; c"0.25".as_ptr() as _, &mut end), 0.25);
    let mut out = [0u8; 40];
    for (v, radix, want) in [(255, 16, "ff"), (-255, 10, "-255"), (-1, 16, "ffffffff"), (0, 2, "0"), (i32::MIN, 10, "-2147483648")] {
        assert_eq!(text(call!("_itoa" as fn(i32, *mut u8, i32) -> *mut u8; v, out.as_mut_ptr(), radix)), want);
    }
    let p = call!("calloc" as fn(usize, usize) -> *mut c_void; 4, 8) as *mut u64;
    assert_eq!(unsafe { *p.add(3) }, 0);
    let p = call!("realloc" as fn(*mut c_void, usize) -> *mut c_void; p as *mut c_void, 4096);
    assert!(!p.is_null());
    call!("free" as fn(*mut c_void) -> (); p);
}
