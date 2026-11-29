//! Stand-ins for `std::os::windows`: the standard library's Windows-only extensions that the
//! runtime's crates call on `std`'s own types (a file read at an offset, Windows' record of a
//! file, a file's handle, UTF-16 names). The standard library has that module on Windows only,
//! so here the same trait names, with the same method names and signatures, are answered over
//! this system. A crate takes them in place of `std::os::windows::...` on Linux:
//!
//! ```text
//! #[cfg(windows)]
//! use std::os::windows::fs::FileExt;
//! #[cfg(not(windows))]
//! use windows::os_windows::fs::FileExt;
//! ```
//!
//! This is not part of Microsoft's bindings (the `windows` crate has no such module): it is the
//! one place this crate stands in for the standard library instead.
//!
//! All of it is real: bytes are the file's, times and attributes are `win`'s (the figures its
//! `GetFileInformationByHandle` gives), a handle is one of `win`'s table. Where Linux cannot be
//! Windows, each method says how it differs.

/// `std::os::windows::ffi`.
pub mod ffi {
    use std::ffi::{OsStr, OsString};

    pub trait OsStringExt {
        /// The string of the UTF-16 units `wide`. On Windows a unit that pairs with nothing (a
        /// lone surrogate) is kept as it is; this system's strings cannot hold one, so here it
        /// becomes the replacement character, which is what `to_string_lossy` makes of it on
        /// Windows too.
        fn from_wide(wide: &[u16]) -> Self;
    }
    impl OsStringExt for OsString {
        fn from_wide(wide: &[u16]) -> Self {
            String::from_utf16_lossy(wide).into()
        }
    }

    pub trait OsStrExt {
        /// The string as UTF-16 units, with no NUL at its end. Bytes of a name that are not
        /// UTF-8 (which this system allows and Windows has no way to spell) become the
        /// replacement character.
        fn encode_wide(&self) -> std::vec::IntoIter<u16>;
    }
    impl OsStrExt for OsStr {
        fn encode_wide(&self) -> std::vec::IntoIter<u16> {
            self.to_string_lossy().encode_utf16().collect::<Vec<u16>>().into_iter()
        }
    }
}

/// `std::os::windows::fs`.
pub mod fs {
    use std::fs::{File, Metadata};

    pub trait FileExt {
        /// Reads into `buf` from the file's byte `offset`; the count read, 0 at the file's end
        /// (pread). On Windows the call also leaves the file's own position after the bytes
        /// read; here the position is not moved.
        fn seek_read(&self, buf: &mut [u8], offset: u64) -> std::io::Result<usize>;
    }
    impl FileExt for File {
        fn seek_read(&self, buf: &mut [u8], offset: u64) -> std::io::Result<usize> {
            std::os::unix::fs::FileExt::read_at(self, buf, offset)
        }
    }

    /// Windows' record of a file, from this system's (`win::record`): the attributes are
    /// "directory" or "archive", with "read only" for a file nobody may write; the times are
    /// FILETIMEs (100 ns since 1601), the creation time the file's birth where the file
    /// system keeps one and its last status change where it does not.
    pub trait MetadataExt {
        fn file_attributes(&self) -> u32;
        fn creation_time(&self) -> u64;
        fn last_access_time(&self) -> u64;
        fn last_write_time(&self) -> u64;
        fn file_size(&self) -> u64;
    }
    impl MetadataExt for Metadata {
        fn file_attributes(&self) -> u32 {
            win::record(self).0
        }
        fn creation_time(&self) -> u64 {
            win::record(self).1
        }
        fn last_access_time(&self) -> u64 {
            win::record(self).2
        }
        fn last_write_time(&self) -> u64 {
            win::record(self).3
        }
        fn file_size(&self) -> u64 {
            self.len()
        }
    }
}

/// `std::os::windows::io`.
pub mod io {
    pub type RawHandle = *mut std::ffi::c_void;

    pub trait AsRawHandle {
        /// A Windows handle to the file, for code that passes it to Windows' calls (`win`'s
        /// here). On Windows a `File` is its handle, and this call gives that one handle every
        /// time. Here a `File` is a descriptor, which `win`'s calls do not take, so EACH CALL
        /// MAKES A NEW HANDLE of `win`'s table onto the same open file (`win::files::handle_onto`:
        /// a duplicate descriptor, one position and one file with the original). The handle
        /// stays good after the `File` is dropped and is closed only by `CloseHandle`: a
        /// caller that never closes it, as Windows' rule for a borrowed handle has it, leaves
        /// one descriptor open per call. Null when this system gives no more descriptors.
        fn as_raw_handle(&self) -> RawHandle;
    }
    impl AsRawHandle for std::fs::File {
        fn as_raw_handle(&self) -> RawHandle {
            win::files::handle_onto(self).map_or(std::ptr::null_mut(), |h| h as RawHandle)
        }
    }

    /// The Windows error code of a failed file call. On Windows that is the error's own
    /// `raw_os_error`; here the error's own code is this system's (an errno, whose numbers mean
    /// other things), so the code is the Windows one for the same kind of failure
    /// (`win::win32_error`: not found 2, access denied 5, ...). No trait can stand in for
    /// `raw_os_error`, which is `std`'s own method: a caller names this function instead.
    pub fn win32_error(e: &std::io::Error) -> Option<i32> {
        Some(win::win32_error(e) as i32)
    }
}

/// The file a path spelled the Windows way names here (`win::locate`): `\` separates its
/// parts as `/` does, and each part is found whatever its letters' case, as Windows' file
/// systems find it. Not a stand-in for anything of `std`: on Windows the path is right as it
/// is, and a caller has nothing to call.
pub fn locate(path: &std::path::Path) -> std::path::PathBuf {
    win::locate(&path.to_string_lossy())
}
