//! Windows' functions answered on Linux: the native Linux program has no Windows under it, so
//! what the runtime and the game ask of kernel32 and its neighbours is written here, in the
//! Windows calling convention (`extern "win64"`), under the Windows names.
//!
//! Two callers, one table: the runtime's own crates link these by name (their `extern` blocks
//! have no library to import from on Linux), and the game's imports are bound to them through
//! `LoadLibraryExW` and `GetProcAddress` (`modules.rs`: a Windows library here is the set of
//! functions written under its name).
//!
//! Windows' windows are X11's (`window.rs`).
//!
//! A function not yet written is named in `owed.rs`: it links, and a call to it ends the run
//! with its name. So what the port still owes shows at the first call, never as a wrong answer.
#![cfg(not(windows))]
#![allow(non_snake_case, clippy::missing_safety_doc)]

pub mod affinity;
pub mod audio;
pub mod com;
mod crt;
pub mod extra;
pub mod fault;
pub mod files;
mod fs;
pub mod memory;
pub mod modules;
mod owed;
pub mod pool;
pub mod process;
pub mod sampler;
mod suspend;
mod sync;
pub mod system;
pub mod teb;
mod text;
pub(crate) mod unwind;
pub mod window;
pub mod writes;

pub use fs::{locate, record, win32_error};
pub use modules::written;
pub use owed::names as owed;

/// The calling thread's last error (SetLastError's value).
pub(crate) fn fail(code: u32) {
    process::LAST.with(|l| l.set(code));
}

pub(crate) const ERROR_ACCESS_DENIED: u32 = 5;
pub(crate) const ERROR_INVALID_HANDLE: u32 = 6;
pub(crate) const ERROR_INVALID_PARAMETER: u32 = 87;
pub(crate) const ERROR_INVALID_ADDRESS: u32 = 487;

/// A NUL-ended UTF-16 string.
pub(crate) unsafe fn wide(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    while unsafe { *p.add(n) } != 0 {
        n += 1;
    }
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) })
}

/// A NUL-ended byte string.
pub(crate) unsafe fn narrow(p: *const u8) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { std::ffi::CStr::from_ptr(p as *const std::ffi::c_char) }.to_string_lossy().into_owned()
}

/// A Windows path as this system's: `Z:\a\b` and `\a\b` are `/a/b`; a relative one keeps its
/// parts. (The run's folders are given as this system's own paths; a drive letter only comes
/// from a path the game or a setting spells the Windows way.)
pub fn path(windows: &str) -> std::path::PathBuf {
    let s = windows.strip_prefix(r"\\?\").unwrap_or(windows);
    let b = s.as_bytes();
    let s = if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() { &s[2..] } else { s };
    std::path::PathBuf::from(s.replace('\\', "/"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_windows_path_is_this_systems() {
        use std::path::Path;
        assert_eq!(super::path(r"Z:\mnt\games\a.exe"), Path::new("/mnt/games/a.exe"));
        assert_eq!(super::path(r"\\?\C:\x\y"), Path::new("/x/y"));
        assert_eq!(super::path("/already/ours"), Path::new("/already/ours"));
        assert_eq!(super::path(r"data\levels.rpf"), Path::new("data/levels.rpf"));
    }
}
