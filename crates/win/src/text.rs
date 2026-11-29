//! Text between Windows' two forms: bytes in a code page, and 16-bit characters.
//!
//! Three code pages are known: UTF-8 (65001), and the process's own "ANSI" and "OEM" pages
//! (0 and 1), which on this system are UTF-8 as well (a Linux process's text is UTF-8; there
//! is no legacy page to honour). Any other page is refused: converting through the wrong
//! table would silently corrupt text.

const CP_ACP: u32 = 0;
const CP_OEMCP: u32 = 1;
const CP_THREAD_ACP: u32 = 3;
const CP_UTF8: u32 = 65001;
const MB_ERR_INVALID_CHARS: u32 = 8;
const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
const ERROR_NO_UNICODE_TRANSLATION: u32 = 1113;

fn known(page: u32) -> bool {
    matches!(page, CP_ACP | CP_OEMCP | CP_THREAD_ACP | CP_UTF8)
}

/// `count` units from `p`; a count of -1 means "up to and including the NUL".
unsafe fn units<'a, T: Copy + PartialEq + Default>(p: *const T, count: i32) -> &'a [T] {
    let n = if count < 0 {
        let mut n = 0;
        while unsafe { *p.add(n) } != T::default() {
            n += 1;
        }
        n + 1
    } else {
        count as usize
    };
    unsafe { std::slice::from_raw_parts(p, n) }
}

/// The converted text into the caller's buffer, as both calls answer: the count written; with
/// no room given (0), the count needed; too little room, 0 and "insufficient buffer".
unsafe fn give<T: Copy>(text: &[T], out: *mut T, room: i32) -> i32 {
    if room == 0 {
        return text.len() as i32;
    }
    if out.is_null() || (room as usize) < text.len() {
        crate::fail(ERROR_INSUFFICIENT_BUFFER);
        return 0;
    }
    unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), out, text.len()) };
    text.len() as i32
}

/// Bytes to 16-bit characters. Bytes that are not valid UTF-8 become U+FFFD, or fail the call
/// when the caller asked for that (`MB_ERR_INVALID_CHARS`).
#[no_mangle]
pub unsafe extern "win64" fn MultiByteToWideChar(page: u32, flags: u32, src: *const u8, count: i32, out: *mut u16, room: i32) -> i32 {
    if src.is_null() || count == 0 || room < 0 || !known(page) {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    let bytes = unsafe { units(src, count) };
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => std::borrow::Cow::Borrowed(t),
        Err(_) if flags & MB_ERR_INVALID_CHARS != 0 => {
            crate::fail(ERROR_NO_UNICODE_TRANSLATION);
            return 0;
        }
        Err(_) => String::from_utf8_lossy(bytes),
    };
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe { give(&wide, out, room) }
}

/// 16-bit characters to bytes. An unpaired surrogate becomes U+FFFD. The "default character"
/// arguments belong to legacy pages: UTF-8 can say every character, so none is ever used.
#[no_mangle]
pub unsafe extern "win64" fn WideCharToMultiByte(page: u32, _flags: u32, src: *const u16, count: i32, out: *mut u8, room: i32, _default: *const u8, used_default: *mut i32) -> i32 {
    if src.is_null() || count == 0 || room < 0 || !known(page) {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    if !used_default.is_null() {
        unsafe { *used_default = 0 };
    }
    let text = String::from_utf16_lossy(unsafe { units(src, count) });
    unsafe { give(text.as_bytes(), out, room) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_goes_between_bytes_and_16_bit_characters_as_windows_counts_it() {
        unsafe {
            let s = "héllo €\0";
            // With -1 the NUL is counted and copied; the size is asked with no room.
            let need = MultiByteToWideChar(CP_UTF8, 0, s.as_ptr(), -1, std::ptr::null_mut(), 0);
            assert_eq!(need, 8, "seven characters and the NUL");
            let mut w = [0xffffu16; 8];
            assert_eq!(MultiByteToWideChar(CP_ACP, 0, s.as_ptr(), -1, w.as_mut_ptr(), 8), 8);
            assert_eq!(String::from_utf16(&w[..7]).unwrap(), "héllo €");
            assert_eq!(w[7], 0);
            // A counted piece has no NUL added.
            assert_eq!(MultiByteToWideChar(CP_UTF8, 0, s.as_ptr(), 3, w.as_mut_ptr(), 8), 2, "h and é");
            // Too little room: nothing, and the error says so.
            assert_eq!((MultiByteToWideChar(CP_UTF8, 0, s.as_ptr(), -1, w.as_mut_ptr(), 3), crate::process::GetLastError()), (0, ERROR_INSUFFICIENT_BUFFER));
            // Bad bytes: replaced, or refused when asked.
            let bad = [b'a', 0xff, b'b', 0];
            assert_eq!(MultiByteToWideChar(CP_UTF8, 0, bad.as_ptr(), -1, w.as_mut_ptr(), 8), 4);
            assert_eq!(w[1], 0xfffd);
            assert_eq!((MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, bad.as_ptr(), -1, w.as_mut_ptr(), 8), crate::process::GetLastError()), (0, ERROR_NO_UNICODE_TRANSLATION));
            assert_eq!(MultiByteToWideChar(1252, 0, s.as_ptr(), -1, w.as_mut_ptr(), 8), 0, "a legacy page is refused, not guessed");
            // And back.
            let wide: Vec<u16> = "héllo €\0".encode_utf16().collect();
            let mut b = [0xeeu8; 16];
            let mut used = 7;
            let n = WideCharToMultiByte(CP_UTF8, 0, wide.as_ptr(), -1, b.as_mut_ptr(), 16, std::ptr::null(), &mut used);
            assert_eq!((n, &b[..n as usize], used), (11, s.as_bytes(), 0));
            assert_eq!(WideCharToMultiByte(CP_UTF8, 0, wide.as_ptr(), 5, std::ptr::null_mut(), 0, std::ptr::null(), std::ptr::null_mut()), 6);
            assert_eq!(WideCharToMultiByte(CP_UTF8, 0, [0xd800u16, 0].as_ptr(), -1, b.as_mut_ptr(), 16, std::ptr::null(), std::ptr::null_mut()), 4, "a lone surrogate becomes U+FFFD");
        }
    }
}
