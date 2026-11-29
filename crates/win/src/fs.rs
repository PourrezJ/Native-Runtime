//! Files and folders as Windows' calls give them, over this system's own: a path the Windows
//! way is found whatever its letters' case, a handle is a file of the handle table, and the
//! records (attributes, times, find data) are laid out as Windows lays them.

use crate::files::{open, with_object, Object};
use std::fs::{File, Metadata, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const INVALID_HANDLE: isize = -1;
const ERROR_PATH_NOT_FOUND: u32 = 3;
const ERROR_NO_MORE_FILES: u32 = 18;
const ERROR_HANDLE_EOF: u32 = 38;
const ERROR_FILE_EXISTS: u32 = 80;
const ERROR_DISK_FULL: u32 = 112;
const ERROR_DIR_NOT_EMPTY: u32 = 145;
const ERROR_ALREADY_EXISTS: u32 = 183;
const DIRECTORY: u32 = 0x10;
const ARCHIVE: u32 = 0x20;
const READONLY: u32 = 0x01;

/// A Windows path as the file it names here: as written if that exists, else each part found
/// by its name with the letters' case aside (Windows' file systems do not tell `A` from `a`;
/// the game and its libraries spell their own files' names either way).
pub fn locate(windows: &str) -> PathBuf {
    let p = crate::path(windows);
    if p.exists() {
        return p;
    }
    let mut found = PathBuf::new();
    let mut parts = p.components().peekable();
    while let Some(part) = parts.next() {
        let next = found.join(part);
        if next.exists() || matches!(part, std::path::Component::RootDir | std::path::Component::ParentDir | std::path::Component::CurDir) {
            found = next;
            continue;
        }
        let want = part.as_os_str().to_string_lossy().to_lowercase();
        let same = std::fs::read_dir(if found.as_os_str().is_empty() { Path::new(".") } else { &found }).ok().and_then(|d| d.flatten().find(|e| e.file_name().to_string_lossy().to_lowercase() == want));
        match same {
            Some(e) => found.push(e.file_name()),
            // Not there in any case: the rest as written (the name a creation will give it).
            None => {
                found.push(part);
                found.extend(parts);
                break;
            }
        }
    }
    found
}

/// The Windows error of a failed file call.
fn error(e: &std::io::Error, path: Option<&Path>) -> u32 {
    use std::io::ErrorKind::*;
    match e.kind() {
        NotFound if path.is_some_and(|p| p.parent().is_some_and(|d| !d.as_os_str().is_empty() && !d.exists())) => ERROR_PATH_NOT_FOUND,
        NotFound => 2,
        PermissionDenied => crate::ERROR_ACCESS_DENIED,
        AlreadyExists => ERROR_FILE_EXISTS,
        StorageFull => ERROR_DISK_FULL,
        DirectoryNotEmpty => ERROR_DIR_NOT_EMPTY,
        _ => crate::ERROR_INVALID_PARAMETER,
    }
}
fn failed<T>(e: std::io::Error, path: Option<&Path>, answer: T) -> T {
    crate::fail(error(&e, path));
    answer
}

/// A time as a FILETIME (100 ns since 1601).
fn filetime(t: std::io::Result<SystemTime>) -> u64 {
    let since = t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).unwrap_or_default();
    (since.as_secs() + 11_644_473_600) * 10_000_000 + since.subsec_nanos() as u64 / 100
}
fn system_time(ft: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_nanos((ft.saturating_sub(11_644_473_600 * 10_000_000)) * 100)
}
fn attributes(m: &Metadata) -> u32 {
    let kind = if m.is_dir() { DIRECTORY } else { ARCHIVE };
    kind | if m.permissions().readonly() { READONLY } else { 0 }
}

/// The Windows error code of a failed file call of this system's, for a caller outside this
/// crate that holds the error itself (the facade's stand-ins for `std::os::windows`): "not
/// found" is 2, "access denied" 5, and so on as `error` maps them.
pub fn win32_error(e: &std::io::Error) -> u32 {
    error(e, None)
}

/// What Windows records of a file, read from this system's record of it: (attributes, creation
/// time, last access time, last write time), the times as FILETIMEs. The same figures
/// `GetFileInformationByHandle` gives.
pub fn record(m: &Metadata) -> (u32, u64, u64, u64) {
    (attributes(m), created(m), filetime(m.accessed()), filetime(m.modified()))
}

#[no_mangle]
pub unsafe extern "win64" fn CreateFileW(path: *const u16, access: u32, _share: u32, _sa: usize, disposition: u32, _flags: u32, _template: isize) -> isize {
    let p = locate(&unsafe { crate::wide(path) });
    let existed = p.exists();
    let (read, write) = (access & 0x8000_0000 != 0 || access & 0x1 != 0 || access == 0, access & 0x4000_0000 != 0 || access & 0x2 != 0);
    let mut o = OpenOptions::new();
    o.read(read || !write).write(write);
    match disposition {
        1 => o.write(true).create_new(true),
        2 => o.write(true).create(true).truncate(true),
        3 => &mut o,
        4 => o.write(true).create(true),
        5 => o.write(true).truncate(true),
        _ => {
            crate::fail(crate::ERROR_INVALID_PARAMETER);
            return INVALID_HANDLE;
        }
    };
    // A folder is opened to be asked about, as Windows' backup-semantics flag allows.
    let opened = if p.is_dir() { File::open(&p) } else { o.open(&p) };
    match opened {
        Ok(f) => {
            // "It was there already" is said on a success of the two creating dispositions.
            crate::fail(if existed && matches!(disposition, 2 | 4) { ERROR_ALREADY_EXISTS } else { 0 });
            open(Object::File(f))
        }
        Err(e) => failed(e, Some(&p), INVALID_HANDLE),
    }
}

fn file<T>(h: isize, bad: T, f: impl FnOnce(&mut File) -> T) -> T {
    with_object(h, |o| match o {
        Some(Object::File(file)) => Some(f(file)),
        _ => None,
    })
    .unwrap_or_else(|| {
        crate::fail(crate::ERROR_INVALID_HANDLE);
        bad
    })
}

/// `VICTORY_WIN_FILES=1`: every read and write is said on standard error (handle, bytes asked,
/// the overlapped offset if any, bytes moved).
fn trace() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_WIN_FILES").is_some())
}

/// OVERLAPPED: (status, bytes moved, the offset's two halves, an event).
#[repr(C)]
pub struct Overlapped {
    status: usize,
    moved: usize,
    offset: u64,
    event: isize,
}

/// One read or write, at the file's own place or at the overlapped record's offset. The
/// overlapped form is done before the call returns (the record filled, its event set): a
/// caller that then waits on it finds it complete.
unsafe fn transfer(h: isize, n: u32, done: *mut u32, ov: *mut Overlapped, mut io: impl FnMut(&mut File, Option<u64>) -> std::io::Result<usize>, reading: bool) -> i32 {
    let at = unsafe { ov.as_ref() }.map(|o| o.offset);
    let r = file(h, Err(std::io::Error::from_raw_os_error(9)), |f| io(f, at));
    let moved = match r {
        Ok(k) => k,
        Err(e) => {
            if e.raw_os_error() != Some(9) {
                crate::fail(error(&e, None));
            }
            return 0;
        }
    };
    if trace() {
        eprintln!("win: {} handle {h:#x}: {n} bytes asked at {:?}, {moved} moved", if reading { "ReadFile" } else { "WriteFile" }, at);
    }
    if !done.is_null() {
        unsafe { *done = moved as u32 };
    }
    if let Some(o) = unsafe { ov.as_mut() } {
        (o.status, o.moved) = (0, moved);
        if o.event != 0 {
            unsafe { crate::files::SetEvent(o.event) };
        }
        // Past the end, an overlapped read fails with "end of file"; a plain one reads 0 bytes.
        if reading && moved == 0 && n != 0 {
            crate::fail(ERROR_HANDLE_EOF);
            return 0;
        }
    }
    1
}
#[no_mangle]
pub unsafe extern "win64" fn ReadFile(h: isize, buf: *mut u8, n: u32, read: *mut u32, ov: *mut Overlapped) -> i32 {
    let out = unsafe { std::slice::from_raw_parts_mut(buf, n as usize) };
    unsafe { transfer(h, n, read, ov, |f, at| {
        // As much as the file has, up to the count: a short read only at the end.
        let mut got = 0;
        while got < out.len() {
            let k = match at { Some(a) => f.read_at(&mut out[got..], a + got as u64)?, None => f.read(&mut out[got..])? };
            if k == 0 { break; }
            got += k;
        }
        Ok(got)
    }, true) }
}
#[no_mangle]
pub unsafe extern "win64" fn WriteFile(h: isize, buf: *const u8, n: u32, written: *mut u32, ov: *mut Overlapped) -> i32 {
    let data = unsafe { std::slice::from_raw_parts(buf, n as usize) };
    unsafe { transfer(h, n, written, ov, |f, at| {
        match at { Some(a) => f.write_all_at(data, a)?, None => f.write_all(data)? };
        Ok(data.len())
    }, false) }
}
#[no_mangle]
pub unsafe extern "win64" fn SetFilePointerEx(h: isize, distance: i64, new: *mut i64, method: u32) -> i32 {
    let to = match method {
        0 if distance >= 0 => SeekFrom::Start(distance as u64),
        1 => SeekFrom::Current(distance),
        2 => SeekFrom::End(distance),
        _ => {
            crate::fail(crate::ERROR_INVALID_PARAMETER);
            return 0;
        }
    };
    match file(h, Err(std::io::Error::from_raw_os_error(9)), |f| f.seek(to)) {
        Ok(at) => {
            if !new.is_null() {
                unsafe { *new = at as i64 };
            }
            1
        }
        Err(e) => {
            if e.raw_os_error() != Some(9) {
                crate::fail(131); // a seek before the file's start
            }
            0
        }
    }
}
#[no_mangle]
pub unsafe extern "win64" fn GetFileSizeEx(h: isize, size: *mut i64) -> i32 {
    match file(h, None, |f| f.metadata().ok()) {
        Some(m) => {
            unsafe { *size = m.len() as i64 };
            1
        }
        None => 0,
    }
}
#[no_mangle]
pub unsafe extern "win64" fn FlushFileBuffers(h: isize) -> i32 {
    file(h, false, |f| f.sync_all().is_ok()) as i32
}
/// The file ends at its present place.
#[no_mangle]
pub unsafe extern "win64" fn SetEndOfFile(h: isize) -> i32 {
    file(h, false, |f| f.stream_position().and_then(|at| f.set_len(at)).is_ok()) as i32
}
/// (creation, last access, last write); this system keeps no creation time on every file
/// system: its last status change stands where it has none.
#[no_mangle]
pub unsafe extern "win64" fn GetFileTime(h: isize, creation: *mut u64, access: *mut u64, write: *mut u64) -> i32 {
    let Some(m) = file(h, None, |f| f.metadata().ok()) else { return 0 };
    unsafe {
        if !creation.is_null() { *creation = created(&m); }
        if !access.is_null() { *access = filetime(m.accessed()); }
        if !write.is_null() { *write = filetime(m.modified()); }
    }
    1
}
fn created(m: &Metadata) -> u64 {
    m.created().map(|t| filetime(Ok(t))).unwrap_or_else(|_| (m.ctime() as u64 + 11_644_473_600) * 10_000_000)
}
/// The access and write times are set; a creation time cannot be set on this system and is
/// left as it is.
#[no_mangle]
pub unsafe extern "win64" fn SetFileTime(h: isize, _creation: *const u64, access: *const u64, write: *const u64) -> i32 {
    let mut t = std::fs::FileTimes::new();
    if let Some(a) = unsafe { access.as_ref() } { t = t.set_accessed(system_time(*a)); }
    if let Some(w) = unsafe { write.as_ref() } { t = t.set_modified(system_time(*w)); }
    file(h, false, |f| f.set_times(t).is_ok()) as i32
}
/// BY_HANDLE_FILE_INFORMATION: attributes, three times, the volume, the size, the link count
/// and the file's number (this system's device and inode).
#[no_mangle]
pub unsafe extern "win64" fn GetFileInformationByHandle(h: isize, out: *mut [u32; 13]) -> i32 {
    let Some(m) = file(h, None, |f| f.metadata().ok()) else { return 0 };
    let two = |v: u64| [v as u32, (v >> 32) as u32];
    let (c, a, w) = (two(created(&m)), two(filetime(m.accessed())), two(filetime(m.modified())));
    unsafe { *out = [attributes(&m), c[0], c[1], a[0], a[1], w[0], w[1], m.dev() as u32, (m.len() >> 32) as u32, m.len() as u32, m.nlink() as u32, (m.ino() >> 32) as u32, m.ino() as u32] };
    1
}

const INVALID_ATTRIBUTES: u32 = u32::MAX;
#[no_mangle]
pub unsafe extern "win64" fn GetFileAttributesW(path: *const u16) -> u32 {
    let p = locate(&unsafe { crate::wide(path) });
    match std::fs::metadata(&p) {
        Ok(m) => attributes(&m),
        Err(e) => failed(e, Some(&p), INVALID_ATTRIBUTES),
    }
}
/// WIN32_FILE_ATTRIBUTE_DATA (level 0, the only one): attributes, three times, the size.
#[no_mangle]
pub unsafe extern "win64" fn GetFileAttributesExW(path: *const u16, level: u32, out: *mut [u32; 9]) -> i32 {
    if level != 0 {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    let p = locate(&unsafe { crate::wide(path) });
    match std::fs::metadata(&p) {
        Ok(m) => {
            let two = |v: u64| [v as u32, (v >> 32) as u32];
            let (c, a, w) = (two(created(&m)), two(filetime(m.accessed())), two(filetime(m.modified())));
            unsafe { *out = [attributes(&m), c[0], c[1], a[0], a[1], w[0], w[1], (m.len() >> 32) as u32, m.len() as u32] };
            1
        }
        Err(e) => failed(e, Some(&p), 0),
    }
}
/// Microsoft's `struct _stat64`: device (u32), inode (u16), mode (u16), links, user, group (i16
/// each), the device again (u32 at 16), the size (i64 at 24) and three times (seconds since 1970:
/// access, change of the contents, creation). 56 bytes.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Stat64 {
    pub dev: u32,
    pub ino: u16,
    pub mode: u16,
    pub nlink: i16,
    pub uid: i16,
    pub gid: i16,
    pub rdev: u32,
    pub size: i64,
    pub atime: i64,
    pub mtime: i64,
    pub ctime: i64,
}
const _: () = assert!(std::mem::size_of::<Stat64>() == 56 && std::mem::offset_of!(Stat64, rdev) == 16 && std::mem::offset_of!(Stat64, size) == 24);

/// `_wstat64`: what Microsoft's library says of a file or folder, the path found as the other
/// calls here find it (`locate`). As that library fills it: the mode is a folder's or a file's,
/// readable, writable unless read-only, executable for a folder and for a name ending .exe,
/// .com, .bat or .cmd, the user's bits copied to the group's and the others'; one link; no
/// user, group or inode (Windows has none to give); the device the file is on; the size; the
/// times in seconds. -1 with errno ENOENT (2) for a path that names nothing, EINVAL (22) for no
/// path or no place for the answer.
#[no_mangle]
pub unsafe extern "win64" fn _wstat64(path: *const u16, out: *mut Stat64) -> i32 {
    const ENOENT: i32 = 2;
    if path.is_null() || out.is_null() {
        crate::crt::ERRNO.with(|e| e.set(crate::crt::EINVAL));
        return -1;
    }
    let asked = unsafe { crate::wide(path) };
    let Ok(m) = std::fs::metadata(locate(&asked)) else {
        crate::crt::ERRNO.with(|e| e.set(ENOENT));
        return -1;
    };
    let lower = asked.to_lowercase();
    let exec = m.is_dir() || [".exe", ".com", ".bat", ".cmd"].iter().any(|x| lower.ends_with(x));
    let mut mode: u16 = if m.is_dir() { 0x4000 } else { 0x8000 } | 0x0100 | if m.permissions().readonly() { 0 } else { 0x0080 } | if exec { 0x0040 } else { 0 };
    mode |= (mode & 0o700) >> 3 | (mode & 0o700) >> 6;
    let secs = |t: std::io::Result<SystemTime>| t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
    let created = m.created().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(m.ctime(), |d| d.as_secs() as i64);
    unsafe { *out = Stat64 { dev: m.dev() as u32, ino: 0, mode, nlink: 1, uid: 0, gid: 0, rdev: m.dev() as u32, size: m.len() as i64, atime: secs(m.accessed()), mtime: secs(m.modified()), ctime: created } };
    0
}

/// Only "read only" can be set here; the other attributes have no counterpart and are accepted.
#[no_mangle]
pub unsafe extern "win64" fn SetFileAttributesW(path: *const u16, attrs: u32) -> i32 {
    let p = locate(&unsafe { crate::wide(path) });
    match std::fs::metadata(&p) {
        Ok(m) => {
            let mut perm = m.permissions();
            perm.set_readonly(attrs & READONLY != 0);
            std::fs::set_permissions(&p, perm).is_ok() as i32
        }
        Err(e) => failed(e, Some(&p), 0),
    }
}
fn done(r: std::io::Result<()>, p: &Path) -> i32 {
    match r {
        Ok(()) => 1,
        Err(e) => failed(e, Some(p), 0),
    }
}
#[no_mangle]
pub unsafe extern "win64" fn DeleteFileW(path: *const u16) -> i32 {
    let p = locate(&unsafe { crate::wide(path) });
    done(std::fs::remove_file(&p), &p)
}
#[no_mangle]
pub unsafe extern "win64" fn CreateDirectoryW(path: *const u16, _sa: usize) -> i32 {
    let p = locate(&unsafe { crate::wide(path) });
    match std::fs::create_dir(&p) {
        Ok(()) => 1,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            crate::fail(ERROR_ALREADY_EXISTS);
            0
        }
        Err(e) => failed(e, Some(&p), 0),
    }
}
#[no_mangle]
pub unsafe extern "win64" fn RemoveDirectoryW(path: *const u16) -> i32 {
    let p = locate(&unsafe { crate::wide(path) });
    done(std::fs::remove_dir(&p), &p)
}
/// A move within one file system; over an existing file only when asked (flag 1).
#[no_mangle]
pub unsafe extern "win64" fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32 {
    let (a, b) = (locate(&unsafe { crate::wide(from) }), locate(&unsafe { crate::wide(to) }));
    if b.exists() && flags & 1 == 0 {
        crate::fail(ERROR_ALREADY_EXISTS);
        return 0;
    }
    done(std::fs::rename(&a, &b), &a)
}
/// (free to the caller, total, free in all) of the file system holding the path.
#[no_mangle]
pub unsafe extern "win64" fn GetDiskFreeSpaceExW(path: *const u16, caller: *mut u64, total: *mut u64, free: *mut u64) -> i32 {
    extern "C" {
        fn statvfs(path: *const std::ffi::c_char, out: *mut [u64; 11]) -> i32;
    }
    let p = if path.is_null() { PathBuf::from(".") } else { locate(&unsafe { crate::wide(path) }) };
    let c = std::ffi::CString::new(p.as_os_str().as_encoded_bytes()).unwrap_or_default();
    // statvfs: block size, fragment size, blocks, free, available to the caller, ...
    let mut s = [0u64; 11];
    if unsafe { statvfs(c.as_ptr(), &mut s) } != 0 {
        return failed(std::io::Error::last_os_error(), Some(&p), 0);
    }
    unsafe {
        if !caller.is_null() { *caller = s[4] * s[1]; }
        if !total.is_null() { *total = s[2] * s[1]; }
        if !free.is_null() { *free = s[3] * s[1]; }
    }
    1
}
/// The temporary folder, ended by a separator, as characters copied (or the room needed).
#[no_mangle]
pub unsafe extern "win64" fn GetTempPathW(room: u32, out: *mut u16) -> u32 {
    let mut s: Vec<u16> = std::env::temp_dir().to_string_lossy().encode_utf16().collect();
    s.push('/' as u16);
    if (room as usize) < s.len() + 1 {
        return s.len() as u32 + 1;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(s.as_ptr(), out, s.len());
        *out.add(s.len()) = 0;
    }
    s.len() as u32
}

/// A name against a pattern of `*` and `?`, letters' case aside.
fn matches(pattern: &[char], name: &[char]) -> bool {
    match (pattern.first(), name.first()) {
        (None, None) => true,
        (Some('*'), _) => matches(&pattern[1..], name) || (!name.is_empty() && matches(pattern, &name[1..])),
        (Some('?'), Some(_)) => matches(&pattern[1..], &name[1..]),
        (Some(p), Some(n)) => p.to_lowercase().eq(n.to_lowercase()) && matches(&pattern[1..], &name[1..]),
        _ => false,
    }
}

/// WIN32_FIND_DATAW: attributes, three times, the size, the name (260 characters).
unsafe fn find_data(out: *mut u8, name: &str, m: &Metadata) {
    unsafe { std::ptr::write_bytes(out, 0, 592) };
    let put = |at: usize, v: u32| unsafe { (out.add(at) as *mut u32).write_unaligned(v) };
    put(0, attributes(m));
    for (at, t) in [(4, created(m)), (12, filetime(m.accessed())), (20, filetime(m.modified()))] {
        put(at, t as u32);
        put(at + 4, (t >> 32) as u32);
    }
    put(28, (m.len() >> 32) as u32);
    put(32, m.len() as u32);
    for (i, c) in name.encode_utf16().take(259).enumerate() {
        unsafe { (out.add(44 + 2 * i) as *mut u16).write_unaligned(c) };
    }
}

unsafe fn find_first(pattern: *const u16, out: *mut u8) -> isize {
    let s = unsafe { crate::wide(pattern) }.replace('\\', "/");
    let (dir, last) = s.rsplit_once('/').unwrap_or((".", &s));
    let dir = locate(if dir.is_empty() { "/" } else { dir });
    let pat: Vec<char> = (if last == "*.*" { "*" } else { last }).chars().collect();
    let entries = match std::fs::read_dir(&dir) {
        Ok(d) => d,
        Err(e) => return failed(e, Some(&dir.join("x")), INVALID_HANDLE),
    };
    let mut found: Vec<(String, Metadata)> = entries.flatten().filter_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        matches(&pat, &name.chars().collect::<Vec<_>>()).then(|| e.metadata().ok().map(|m| (name, m))).flatten()
    }).collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    let Some((name, m)) = found.first() else {
        crate::fail(2);
        return INVALID_HANDLE;
    };
    unsafe { find_data(out, name, m) };
    open(Object::Find(found, 1))
}
#[no_mangle]
pub unsafe extern "win64" fn FindFirstFileW(pattern: *const u16, out: *mut u8) -> isize {
    unsafe { find_first(pattern, out) }
}
/// (The extended form's levels and filters change nothing here: every entry is given whole.)
#[no_mangle]
pub unsafe extern "win64" fn FindFirstFileExW(pattern: *const u16, _level: u32, out: *mut u8, _search: u32, _filter: usize, _flags: u32) -> isize {
    unsafe { find_first(pattern, out) }
}
#[no_mangle]
pub unsafe extern "win64" fn FindNextFileW(h: isize, out: *mut u8) -> i32 {
    let next = with_object(h, |o| match o {
        Some(Object::Find(found, at)) => Some(found.get(*at).cloned().inspect(|_| *at += 1)),
        _ => None,
    });
    match next {
        Some(Some((name, m))) => {
            unsafe { find_data(out, &name, &m) };
            1
        }
        Some(None) => {
            crate::fail(ERROR_NO_MORE_FILES);
            0
        }
        None => {
            crate::fail(crate::ERROR_INVALID_HANDLE);
            0
        }
    }
}
#[no_mangle]
pub unsafe extern "win64" fn FindClose(h: isize) -> i32 {
    unsafe { crate::files::CloseHandle(h) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }
    fn name_in(data: &[u8; 592]) -> String {
        let n: Vec<u16> = data[44..564].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
        String::from_utf16_lossy(&n)
    }

    #[test]
    fn files_are_found_read_written_listed_and_removed_the_windows_way() {
        let dir = std::env::temp_dir().join(format!("win-fs-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let d = dir.to_string_lossy().into_owned();
        unsafe {
            assert_eq!(CreateDirectoryW(w(&d).as_ptr(), 0), 1);
            assert_eq!((CreateDirectoryW(w(&d).as_ptr(), 0), crate::process::GetLastError()), (0, ERROR_ALREADY_EXISTS));
            // Created with Windows separators; found again whatever the letters' case.
            let h = CreateFileW(w(&format!("{d}\\Data.BIN")).as_ptr(), 0xc000_0000, 0, 0, 1, 0, 0);
            assert_ne!(h, INVALID_HANDLE);
            let mut n = 0;
            assert_eq!((WriteFile(h, b"hello world".as_ptr(), 11, &mut n, std::ptr::null_mut()), n), (1, 11));
            assert_eq!(crate::files::CloseHandle(h), 1);
            assert_eq!(CreateFileW(w(&format!("{d}\\Data.BIN")).as_ptr(), 0x4000_0000, 0, 0, 1, 0, 0), INVALID_HANDLE, "create-new on a file that is there");
            assert_eq!(crate::process::GetLastError(), ERROR_FILE_EXISTS);
            let h = CreateFileW(w(&format!("{d}/data.bin")).as_ptr(), 0x8000_0000, 1, 0, 3, 0, 0);
            assert_ne!(h, INVALID_HANDLE, "the same file by another case");
            let mut size = 0;
            assert_eq!((GetFileSizeEx(h, &mut size), size), (1, 11));
            let mut buf = [0u8; 16];
            assert_eq!((ReadFile(h, buf.as_mut_ptr(), 5, &mut n, std::ptr::null_mut()), n, &buf[..5]), (1, 5, &b"hello"[..]));
            let mut at = 0;
            assert_eq!((SetFilePointerEx(h, -5, &mut at, 2), at), (1, 6));
            assert_eq!((ReadFile(h, buf.as_mut_ptr(), 16, &mut n, std::ptr::null_mut()), n, &buf[..5]), (1, 5, &b"world"[..]));
            assert_eq!((ReadFile(h, buf.as_mut_ptr(), 16, &mut n, std::ptr::null_mut()), n), (1, 0), "at the end: nothing read, no failure");
            // An overlapped read is at its own offset, complete at the return, its event set.
            let ev = crate::files::CreateEventW(0, 1, 0, std::ptr::null());
            let mut ov = Overlapped { status: 99, moved: 0, offset: 6, event: ev };
            assert_eq!(ReadFile(h, buf.as_mut_ptr(), 3, std::ptr::null_mut(), &mut ov), 1);
            assert_eq!((&buf[..3], ov.status, ov.moved, crate::files::WaitForSingleObject(ev, 0)), (&b"wor"[..], 0, 3, 0));
            ov.offset = 100;
            assert_eq!((ReadFile(h, buf.as_mut_ptr(), 3, std::ptr::null_mut(), &mut ov), crate::process::GetLastError()), (0, ERROR_HANDLE_EOF));
            let mut info = [0u32; 13];
            assert_eq!(GetFileInformationByHandle(h, &mut info), 1);
            assert_eq!((info[0] & DIRECTORY, info[9]), (0, 11));
            crate::files::CloseHandle(h);
            assert_eq!(ReadFile(h, buf.as_mut_ptr(), 1, &mut n, std::ptr::null_mut()), 0, "a closed handle");
            // Attributes, and the two "not found" errors Windows tells apart.
            assert_eq!(GetFileAttributesW(w(&d).as_ptr()) & DIRECTORY, DIRECTORY);
            let mut a = [0u32; 9];
            assert_eq!((GetFileAttributesExW(w(&format!("{d}\\DATA.bin")).as_ptr(), 0, &mut a), a[8]), (1, 11));
            assert!(a[6] > 0x01d0_0000, "a write time of this century");
            let mut st = Stat64::default();
            assert_eq!(_wstat64(w(&format!("{d}\\data.BIN")).as_ptr(), &mut st), 0);
            assert_eq!((st.mode, st.size, st.nlink), (0x81b6, 11, 1), "a file, read and written by all, 11 bytes");
            assert!(st.mtime > 1_700_000_000);
            assert_eq!((_wstat64(w(&d).as_ptr(), &mut st), st.mode & 0xf000, st.mode & 0o111), (0, 0x4000, 0o111), "a folder, executable");
            assert_eq!((_wstat64(w(&format!("{d}\\none")).as_ptr(), &mut st), crate::crt::ERRNO.with(|e| e.get())), (-1, 2));
            assert_eq!((GetFileAttributesW(w(&format!("{d}\\none")).as_ptr()), crate::process::GetLastError()), (INVALID_ATTRIBUTES, 2));
            assert_eq!((GetFileAttributesW(w(&format!("{d}\\no\\none")).as_ptr()), crate::process::GetLastError()), (INVALID_ATTRIBUTES, ERROR_PATH_NOT_FOUND));
            // A listing by pattern, in name order.
            std::fs::write(dir.join("b.rpf"), b"").unwrap();
            std::fs::write(dir.join("A.RPF"), b"12").unwrap();
            let mut data = [0u8; 592];
            let f = FindFirstFileW(w(&format!("{d}\\*.rpf")).as_ptr(), data.as_mut_ptr());
            assert_ne!(f, INVALID_HANDLE);
            let mut seen = vec![name_in(&data)];
            while FindNextFileW(f, data.as_mut_ptr()) != 0 {
                seen.push(name_in(&data));
            }
            assert_eq!((seen, crate::process::GetLastError()), (vec!["A.RPF".to_string(), "b.rpf".to_string()], ERROR_NO_MORE_FILES));
            assert_eq!(FindClose(f), 1);
            assert_eq!(FindFirstFileW(w(&format!("{d}\\*.none")).as_ptr(), data.as_mut_ptr()), INVALID_HANDLE);
            // Moves, removals, and room on the disk.
            assert_eq!(MoveFileExW(w(&format!("{d}\\a.rpf")).as_ptr(), w(&format!("{d}\\b.rpf")).as_ptr(), 0), 0, "not over a file unless asked");
            assert_eq!(MoveFileExW(w(&format!("{d}\\a.rpf")).as_ptr(), w(&format!("{d}\\b.rpf")).as_ptr(), 1), 1);
            assert_eq!((RemoveDirectoryW(w(&d).as_ptr()), crate::process::GetLastError()), (0, ERROR_DIR_NOT_EMPTY));
            assert_eq!((DeleteFileW(w(&format!("{d}\\B.RPF")).as_ptr()), DeleteFileW(w(&format!("{d}\\data.bin")).as_ptr())), (1, 1));
            assert_eq!(RemoveDirectoryW(w(&d).as_ptr()), 1);
            let (mut c, mut t, mut fr) = (0, 0, 0);
            assert_eq!(GetDiskFreeSpaceExW(w("/").as_ptr(), &mut c, &mut t, &mut fr), 1);
            assert!(t > 1 << 30 && c <= fr && fr <= t);
            let mut tmp = [0u16; 260];
            let k = GetTempPathW(260, tmp.as_mut_ptr()) as usize;
            assert!(k > 1 && tmp[k - 1] == '/' as u16 && GetTempPathW(1, tmp.as_mut_ptr()) as usize == k + 1);
        }
        assert!(matches(&['*', '.', 'D', 'L', 'L'], &"bink2scarlett.dll".chars().collect::<Vec<_>>()));
        assert!(!matches(&['a', '?'], &['a']));
    }

    /// The record and the error code given to callers outside the crate are the ones the
    /// Windows calls here give: one file asked both ways answers the same.
    #[test]
    fn a_files_record_and_a_failures_code_are_given_as_the_calls_give_them() {
        let path = std::env::temp_dir().join(format!("win-fs-record-{}.bin", std::process::id()));
        std::fs::write(&path, b"twelve bytes").unwrap();
        let (attrs, created, accessed, written) = record(&std::fs::metadata(&path).unwrap());
        unsafe {
            let h = CreateFileW(w(&path.to_string_lossy()).as_ptr(), 0x8000_0000, 1, 0, 3, 0, 0);
            let mut info = [0u32; 13];
            assert_eq!(GetFileInformationByHandle(h, &mut info), 1);
            let two = |lo: u32, hi: u32| (hi as u64) << 32 | lo as u64;
            assert_eq!((attrs, created, written), (info[0], two(info[1], info[2]), two(info[5], info[6])));
            assert_eq!((attrs & DIRECTORY, attrs & ARCHIVE), (0, ARCHIVE));
            assert!(accessed > 0x01d0_0000_0000_0000 && written > 0x01d0_0000_0000_0000, "times of this century");
            crate::files::CloseHandle(h);
            // A second handle onto an open file reads the same bytes, and outlives nothing it should not.
            let f = File::open(&path).unwrap();
            let h = crate::files::handle_onto(&f).unwrap();
            let (mut buf, mut n) = ([0u8; 12], 0);
            assert_eq!((ReadFile(h, buf.as_mut_ptr(), 12, &mut n, std::ptr::null_mut()), n, &buf), (1, 12, b"twelve bytes"));
            assert_eq!(crate::files::CloseHandle(h), 1);
            let mut again = [0u8; 6];
            assert_eq!((f.read_at(&mut again, 7).unwrap(), &again[..5]), (5, &b"bytes"[..]), "the file itself is still open");
        }
        std::fs::remove_file(&path).unwrap();
        assert_eq!(win32_error(&File::open(&path).unwrap_err()), 2, "not found");
        assert_eq!(win32_error(&std::io::Error::from(std::io::ErrorKind::PermissionDenied)), crate::ERROR_ACCESS_DENIED);
    }
}
