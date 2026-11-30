//! Which pages of a range the processor wrote, asked again and again: the kernel's own record
//! of writes (userfaultfd's write-protect in its asynchronous form, Linux 6.7 and later), read and
//! re-armed in one call (`PAGEMAP_SCAN` on `/proc/self/pagemap`).
//!
//! A range is tracked (`track`): every page of it write-protected for the userfaultfd, present or
//! not. The first write to a page after that is let through by the kernel itself (no signal, no
//! thread of ours: the page's protection bit is cleared in the fault and the write goes on, about
//! a microsecond once a page), and the page reads as written until `take` reports it and protects
//! it again, atomically with the report. Writes from the kernel on the process's behalf (a file
//! read into the range) are seen the same way; a device's writes to the pages (the card's, through
//! a dma-buf of them) are not processor writes and are not seen.
//!
//! The userfaultfd is opened for faults of user mode only (`UFFD_USER_MODE_ONLY`), which needs
//! no privilege; the asynchronous form never hands a fault to user space, so kernel-mode writes
//! are still let through and recorded. The range must be private anonymous memory or a shared
//! mapping of a memory file (every page `memory` gives a game allocation is the latter); a later
//! mapping laid over part of it (an overlay) is a new mapping, no longer tracked there.

use std::sync::{Mutex, OnceLock};

extern "C" {
    fn syscall(n: i64, ...) -> i64;
    fn ioctl(fd: i32, request: u64, ...) -> i32;
}

const SYS_USERFAULTFD: i64 = 323;
const O_CLOEXEC: i64 = 0o2000000;
const O_NONBLOCK: i64 = 0o4000;
const UFFD_USER_MODE_ONLY: i64 = 1;
const UFFD_API: u64 = 0xaa;
const UFFDIO_API: u64 = 0xc018_aa3f;
const UFFDIO_REGISTER: u64 = 0xc020_aa00;
const UFFDIO_WRITEPROTECT: u64 = 0xc018_aa06;
const UFFDIO_REGISTER_MODE_WP: u64 = 1 << 1;
const UFFDIO_WRITEPROTECT_MODE_WP: u64 = 1 << 0;
const UFFD_FEATURE_WP_HUGETLBFS_SHMEM: u64 = 1 << 12;
const UFFD_FEATURE_WP_UNPOPULATED: u64 = 1 << 13;
const UFFD_FEATURE_WP_ASYNC: u64 = 1 << 15;
const PAGEMAP_SCAN: u64 = 0xc060_6610;
const PM_SCAN_WP_MATCHING: u64 = 1 << 0;
const PM_SCAN_CHECK_WPASYNC: u64 = 1 << 1;
const PAGE_IS_WRITTEN: u64 = 1 << 1;
const PAGE: usize = 0x1000;

#[repr(C)]
struct Api {
    api: u64,
    features: u64,
    ioctls: u64,
}

#[repr(C)]
struct Range {
    start: u64,
    len: u64,
}

#[repr(C)]
struct Register {
    range: Range,
    mode: u64,
    ioctls: u64,
}

#[repr(C)]
struct Protect {
    range: Range,
    mode: u64,
}

#[repr(C)]
#[derive(Default)]
struct ScanArg {
    size: u64,
    flags: u64,
    start: u64,
    end: u64,
    walk_end: u64,
    vec: u64,
    vec_len: u64,
    max_pages: u64,
    category_inverted: u64,
    category_mask: u64,
    category_anyof_mask: u64,
    return_mask: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct PageRegion {
    start: u64,
    end: u64,
    categories: u64,
}

/// The process's userfaultfd and its pagemap file, opened at the first `track`; or why not.
fn opened() -> Result<&'static (i32, std::fs::File), String> {
    static OPENED: OnceLock<Result<(i32, std::fs::File), String>> = OnceLock::new();
    OPENED
        .get_or_init(|| {
            let fd = unsafe { syscall(SYS_USERFAULTFD, O_CLOEXEC | O_NONBLOCK | UFFD_USER_MODE_ONLY) };
            if fd < 0 {
                return Err(format!("no userfaultfd: {}", std::io::Error::last_os_error()));
            }
            let fd = fd as i32;
            let mut api = Api { api: UFFD_API, features: UFFD_FEATURE_WP_ASYNC | UFFD_FEATURE_WP_UNPOPULATED | UFFD_FEATURE_WP_HUGETLBFS_SHMEM, ioctls: 0 };
            if unsafe { ioctl(fd, UFFDIO_API, &mut api) } != 0 {
                return Err(format!("the userfaultfd refuses asynchronous write-protect (Linux 6.7 or later): {}", std::io::Error::last_os_error()));
            }
            let pagemap = std::fs::File::open("/proc/self/pagemap").map_err(|e| format!("no pagemap: {e}"))?;
            Ok((fd, pagemap))
        })
        .as_ref()
        .map_err(|e| e.clone())
}

/// Serialises scans (one result buffer).
static SCAN: Mutex<Vec<PageRegion>> = Mutex::new(Vec::new());

/// Track the processor's writes to `[at, at+len)` (page-aligned) from now on: every page is
/// unwritten until written. The reason when the kernel will not.
pub fn track(at: usize, len: usize) -> Result<(), String> {
    if at % PAGE != 0 || len % PAGE != 0 || len == 0 {
        return Err(format!("{len:#x} bytes at {at:#x}: not whole pages"));
    }
    let (fd, _) = opened()?;
    let mut r = Register { range: Range { start: at as u64, len: len as u64 }, mode: UFFDIO_REGISTER_MODE_WP, ioctls: 0 };
    if unsafe { ioctl(*fd, UFFDIO_REGISTER, &mut r) } != 0 {
        return Err(format!("{len:#x} bytes at {at:#x} refused for write tracking: {}", std::io::Error::last_os_error()));
    }
    let mut p = Protect { range: Range { start: at as u64, len: len as u64 }, mode: UFFDIO_WRITEPROTECT_MODE_WP };
    if unsafe { ioctl(*fd, UFFDIO_WRITEPROTECT, &mut p) } != 0 {
        return Err(format!("{len:#x} bytes at {at:#x} could not be write-protected: {}", std::io::Error::last_os_error()));
    }
    Ok(())
}

/// The pages of `[at, at+len)` (tracked) written since they were tracked or last taken, as
/// runs (start, bytes) appended to `out` in address order; each is unwritten again from this
/// call on (a write racing the call is in this answer or the next, never lost). The number of
/// pages, or the kernel's refusal.
pub fn take(at: usize, len: usize, out: &mut Vec<(usize, usize)>) -> Result<usize, String> {
    let (_, pagemap) = opened()?;
    use std::os::fd::AsRawFd;
    let mut buf = SCAN.lock().unwrap_or_else(|e| e.into_inner());
    if buf.is_empty() {
        buf.resize(4096, PageRegion::default());
    }
    let (mut start, end) = (at as u64, (at + len) as u64);
    let mut pages = 0;
    while start < end {
        let mut a = ScanArg {
            size: std::mem::size_of::<ScanArg>() as u64,
            flags: PM_SCAN_WP_MATCHING | PM_SCAN_CHECK_WPASYNC,
            start,
            end,
            vec: buf.as_mut_ptr() as u64,
            vec_len: buf.len() as u64,
            category_mask: PAGE_IS_WRITTEN,
            return_mask: PAGE_IS_WRITTEN,
            ..Default::default()
        };
        let n = unsafe { ioctl(pagemap.as_raw_fd(), PAGEMAP_SCAN, &mut a) };
        if n < 0 {
            return Err(format!("the written pages of {len:#x} bytes at {at:#x} could not be read: {}", std::io::Error::last_os_error()));
        }
        for r in &buf[..n as usize] {
            let (s, e) = (r.start as usize, r.end as usize);
            pages += (e - s) / PAGE;
            match out.last_mut() {
                Some(l) if l.0 + l.1 == s => l.1 += e - s,
                _ => out.push((s, e - s)),
            }
        }
        if a.walk_end <= start {
            break;
        }
        start = a.walk_end;
    }
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::{VirtualAlloc, VirtualFree, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE};

    /// Writes to a tracked game allocation (pages of the arena's memory file, as `memory` gives
    /// them) are reported page by page, once: a second take reports nothing until the page is
    /// written again; reads are not writes; a write to a page never touched before counts.
    #[test]
    fn the_pages_the_processor_wrote_are_reported_once_until_written_again() {
        unsafe {
            let len = 64 * PAGE;
            let at = VirtualAlloc(0, len, MEM_RESERVE | MEM_COMMIT, 4);
            assert_ne!(at, 0);
            // The allocation becomes pages of the arena's file, as a lent one is.
            let lease = crate::memory::lend(at).unwrap();
            *(at as *mut u8) = 1;
            if let Err(e) = track(at, len) {
                eprintln!("skipped: {e}");
                return;
            }
            let mut out = Vec::new();
            assert_eq!(take(at, len, &mut out), Ok(0), "{out:x?}");
            *((at + 3 * PAGE + 17) as *mut u8) = 7;
            *((at + 4 * PAGE) as *mut u32) = 9;
            *((at + 40 * PAGE + 96) as *mut u64) = 11;
            let _ = std::ptr::read_volatile((at + 50 * PAGE) as *const u8);
            assert_eq!(take(at, len, &mut out), Ok(3));
            assert_eq!(out, vec![(at + 3 * PAGE, 2 * PAGE), (at + 40 * PAGE, PAGE)]);
            out.clear();
            assert_eq!(take(at, len, &mut out), Ok(0), "{out:x?}");
            *((at + 40 * PAGE) as *mut u8) = 1;
            assert_eq!(take(at, len, &mut out), Ok(1));
            assert_eq!(out, vec![(at + 40 * PAGE, PAGE)]);
            drop(lease);
            assert_eq!(VirtualFree(at, 0, MEM_RELEASE), 1);
        }
    }
}
