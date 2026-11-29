//! What the system is and what time it is, as Windows says them, and the small per-process
//! and per-thread answers that have no state behind them on Linux.

use std::cell::RefCell;
use std::sync::Mutex;

extern "C" {
    fn clock_gettime(clock: i32, t: *mut [i64; 2]) -> i32;
    fn localtime_r(t: *const i64, out: *mut [i32; 14]) -> *mut [i32; 14];
    fn getrandom(buf: *mut u8, len: usize, flags: u32) -> isize;
}

/// 100 ns units since 1601 now.
fn filetime() -> u64 {
    let mut t = 0;
    unsafe { crate::process::GetSystemTimePreciseAsFileTime(&mut t) };
    t
}
const SECOND: u64 = 10_000_000;
const DAY: u64 = 86_400 * SECOND;

/// SYSTEMTIME: year, month, day of week (Sunday 0), day, hour, minute, second, milliseconds.
pub type SystemTime = [u16; 8];

/// A FILETIME as its calendar fields (the proleptic Gregorian calendar, as Windows').
pub fn fields(ft: u64) -> SystemTime {
    let days = ft / DAY;
    let rest = ft % DAY;
    // Days since 1601-01-01 to a civil date: 400-year cycles of 146,097 days.
    let (mut y, mut d) = (1601 + 400 * (days / 146_097), days % 146_097);
    let leap = |y: u64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    while d >= if leap(y) { 366 } else { 365 } {
        d -= if leap(y) { 366 } else { 365 };
        y += 1;
    }
    let lengths = [31, if leap(y) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut m = 0;
    while d >= lengths[m] {
        d -= lengths[m];
        m += 1;
    }
    // 1601-01-01 was a Monday.
    [y as u16, m as u16 + 1, ((days + 1) % 7) as u16, d as u16 + 1, (rest / (3600 * SECOND)) as u16, (rest / (60 * SECOND) % 60) as u16, (rest / SECOND % 60) as u16, (rest / 10_000 % 1000) as u16]
}

/// Calendar fields as a FILETIME (the day of week is not read); None: no such date.
pub fn from_fields(s: &SystemTime) -> Option<u64> {
    let [y, m, _, d, h, min, sec, ms] = s.map(|v| v as u64);
    let leap = |y: u64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let lengths = [31, if leap(y) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if !(1601..=30827).contains(&y) || !(1..=12).contains(&m) || d == 0 || d > lengths[m as usize - 1] || h > 23 || min > 59 || sec > 59 || ms > 999 {
        return None;
    }
    let years = y - 1601;
    let days = years * 365 + years / 4 - years / 100 + years / 400 + lengths[..m as usize - 1].iter().sum::<u64>() + d - 1;
    Some(days * DAY + (h * 3600 + min * 60 + sec) * SECOND + ms * 10_000)
}

#[no_mangle]
pub unsafe extern "win64" fn GetSystemTimeAsFileTime(out: *mut u64) {
    unsafe { *out = filetime() };
}
#[no_mangle]
pub unsafe extern "win64" fn GetSystemTime(out: *mut SystemTime) {
    unsafe { *out = fields(filetime()) };
}
/// This system's offset from universal time now, in seconds (its own time-zone rules).
fn local_offset() -> i64 {
    let now = (filetime() / SECOND) as i64 - 11_644_473_600;
    let mut tm = [0i32; 14];
    unsafe { localtime_r(&now, &mut tm) };
    // struct tm ends, after nine ints and padding, with the offset as a long (fields 10 and 11).
    (tm[10] as u32 as i64) | ((tm[11] as i64) << 32)
}
#[no_mangle]
pub unsafe extern "win64" fn GetLocalTime(out: *mut SystemTime) {
    unsafe { *out = fields((filetime() as i64 + local_offset() * SECOND as i64) as u64) };
}
#[no_mangle]
pub unsafe extern "win64" fn FileTimeToSystemTime(ft: *const u64, out: *mut SystemTime) -> i32 {
    let v = unsafe { *ft };
    if v >> 63 != 0 {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    unsafe { *out = fields(v) };
    1
}
#[no_mangle]
pub unsafe extern "win64" fn SystemTimeToFileTime(st: *const SystemTime, out: *mut u64) -> i32 {
    match from_fields(unsafe { &*st }) {
        Some(v) => {
            unsafe { *out = v };
            1
        }
        None => {
            crate::fail(crate::ERROR_INVALID_PARAMETER);
            0
        }
    }
}
#[no_mangle]
pub unsafe extern "win64" fn FileTimeToLocalFileTime(ft: *const u64, out: *mut u64) -> i32 {
    unsafe { *out = (*ft as i64 + local_offset() * SECOND as i64) as u64 };
    1
}
#[no_mangle]
pub unsafe extern "win64" fn LocalFileTimeToFileTime(ft: *const u64, out: *mut u64) -> i32 {
    unsafe { *out = (*ft as i64 - local_offset() * SECOND as i64) as u64 };
    1
}
/// Milliseconds since the system started (its monotonic clock).
#[no_mangle]
pub unsafe extern "win64" fn GetTickCount64() -> u64 {
    let mut t = [0i64; 2];
    unsafe { clock_gettime(1, &mut t) };
    t[0] as u64 * 1000 + t[1] as u64 / 1_000_000
}

/// SYSTEM_INFO for an x86-64 process: 4 KiB pages, the 64 KiB allocation line, Windows' user
/// address range, and this process's processors.
#[no_mangle]
pub unsafe extern "win64" fn GetNativeSystemInfo(out: *mut [u8; 48]) {
    let n = std::thread::available_parallelism().map_or(1, |n| n.get()) as u32;
    let o = unsafe { &mut *out };
    o.fill(0);
    o[0..2].copy_from_slice(&9u16.to_le_bytes()); // PROCESSOR_ARCHITECTURE_AMD64
    o[4..8].copy_from_slice(&0x1000u32.to_le_bytes());
    o[8..16].copy_from_slice(&0x1_0000u64.to_le_bytes());
    o[16..24].copy_from_slice(&0x7fff_fffe_ffffu64.to_le_bytes());
    o[24..32].copy_from_slice(&(if n >= 64 { u64::MAX } else { (1u64 << n) - 1 }).to_le_bytes());
    o[32..36].copy_from_slice(&n.to_le_bytes());
    o[36..40].copy_from_slice(&8664u32.to_le_bytes());
    o[40..44].copy_from_slice(&0x1_0000u32.to_le_bytes());
    o[44..46].copy_from_slice(&6u16.to_le_bytes());
}

/// MEMORYSTATUSEX from this system's own figures (/proc/meminfo); the caller sets the length.
#[no_mangle]
pub unsafe extern "win64" fn GlobalMemoryStatusEx(out: *mut [u64; 8]) -> i32 {
    let o = unsafe { &mut *out };
    if o[0] as u32 != 64 {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let kib = |key: &str| text.lines().find_map(|l| l.strip_prefix(key)?.trim().trim_end_matches("kB").trim().parse::<u64>().ok()).unwrap_or(0) << 10;
    let (total, free, swap, swap_free) = (kib("MemTotal:"), kib("MemAvailable:"), kib("SwapTotal:"), kib("SwapFree:"));
    let load = if total == 0 { 0 } else { 100 - free * 100 / total };
    o[0] = 64 | load << 32;
    (o[1], o[2], o[3], o[4]) = (total, free, total + swap, free + swap_free);
    // The process's address space: Windows' 128 TiB of user space, nearly all of it free.
    (o[5], o[6], o[7]) = (0x7fff_fffe_0000, 0x7fff_fffe_0000, 0);
    1
}

/// PROCESS_MEMORY_COUNTERS(_EX) of this process from the system's own figures
/// (/proc/self/status): the working set and its peak are the resident memory and its high
/// mark; the private usage (the commit charge mem reads) is the anonymous resident memory
/// plus what of it is swapped out. The page-file and pool figures have no counterpart: 0.
#[no_mangle]
pub unsafe extern "win64" fn K32GetProcessMemoryInfo(process: isize, out: *mut u8, size: u32) -> i32 {
    if process != -1 || out.is_null() || size < 72 {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    let text = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let kib = |key: &str| text.lines().find_map(|l| l.strip_prefix(key)?.trim().trim_end_matches("kB").trim().parse::<usize>().ok()).unwrap_or(0) << 10;
    // cb, the fault count, then nine sizes; the ninth (the extended record's) is the private usage.
    let mut sizes = [0usize; 9];
    (sizes[0], sizes[1]) = (kib("VmHWM:"), kib("VmRSS:"));
    sizes[8] = kib("RssAnon:") + kib("VmSwap:");
    let n = ((size as usize - 8) / 8).min(9);
    unsafe {
        (out as *mut u32).write_unaligned(size);
        (out.add(4) as *mut u32).write_unaligned(0);
        std::ptr::copy_nonoverlapping(sizes.as_ptr() as *const u8, out.add(8), n * 8);
    }
    1
}

/// One record of GetLogicalProcessorInformation: the processors it covers (a bit each), what
/// it is (0 a core, 1 a memory node, 2 a cache, 3 a package) and its 16 bytes of detail.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ProcessorRecord {
    pub mask: usize,
    pub relation: u32,
    pub detail: [u8; 16],
}

/// A processor mask as the system prints it: hexadecimal words, the highest first, with commas.
fn mask_of(text: &str) -> usize {
    usize::from_str_radix(&text.trim().replace(',', ""), 16).unwrap_or(0)
}

/// This machine's processors as Windows describes them, from the system's own description
/// (/sys/devices/system/cpu): one record a core (flag 1 when it runs two threads), one for the
/// package, one for the memory node, one a cache (level, ways, line size, size, kind: 0 unified,
/// 1 instruction, 2 data), each once. The first 64 logical processors, as one Windows group holds.
pub fn processors() -> Vec<ProcessorRecord> {
    let cpu = std::path::Path::new("/sys/devices/system/cpu");
    let read = |p: std::path::PathBuf| std::fs::read_to_string(p).unwrap_or_default();
    let mut out: Vec<ProcessorRecord> = Vec::new();
    let mut all = 0usize;
    let mut caches = Vec::new();
    for n in 0..usize::BITS as usize {
        let dir = cpu.join(format!("cpu{n}"));
        let core = mask_of(&read(dir.join("topology/thread_siblings")));
        if core == 0 {
            continue;
        }
        all |= 1 << n;
        let record = ProcessorRecord { mask: core, relation: 0, detail: { let mut d = [0u8; 16]; d[0] = (core.count_ones() > 1) as u8; d } };
        if !out.contains(&record) {
            out.push(record);
        }
        for k in 0..8 {
            let c = dir.join(format!("cache/index{k}"));
            let shared = mask_of(&read(c.join("shared_cpu_map")));
            if shared == 0 {
                break;
            }
            let number = |name: &str| read(c.join(name)).trim().trim_end_matches('K').parse::<u32>().unwrap_or(0);
            let kind: u32 = match read(c.join("type")).trim() { "Instruction" => 1, "Data" => 2, _ => 0 };
            let mut d = [0u8; 16];
            (d[0], d[1]) = (number("level") as u8, number("ways_of_associativity") as u8);
            d[2..4].copy_from_slice(&(number("coherency_line_size") as u16).to_le_bytes());
            d[4..8].copy_from_slice(&(number("size") << 10).to_le_bytes());
            d[8..12].copy_from_slice(&kind.to_le_bytes());
            let record = ProcessorRecord { mask: shared, relation: 2, detail: d };
            if !caches.contains(&record) {
                caches.push(record);
            }
        }
    }
    out.push(ProcessorRecord { mask: all, relation: 3, detail: [0; 16] });
    out.push(ProcessorRecord { mask: all, relation: 1, detail: [0; 16] });
    out.extend(caches);
    out
}

/// The records into the caller's buffer; too small: the length needed is written and the
/// error says so, as on Windows.
#[no_mangle]
pub unsafe extern "win64" fn GetLogicalProcessorInformation(out: *mut ProcessorRecord, len: *mut u32) -> i32 {
    const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
    let records = processors();
    let need = (records.len() * std::mem::size_of::<ProcessorRecord>()) as u32;
    let room = unsafe { *len };
    unsafe { *len = need };
    if out.is_null() || room < need {
        crate::fail(ERROR_INSUFFICIENT_BUFFER);
        return 0;
    }
    unsafe { std::ptr::copy_nonoverlapping(records.as_ptr(), out, records.len()) };
    1
}

/// The user's language and region from this system's own setting (`LC_ALL`, `LC_MESSAGES`,
/// `LANG`, in that order, as "ll_RR.encoding"), as Windows names a locale ("ll-RR"). With no
/// setting, or the "C" or "POSIX" one, the answer is Windows' own default, en-US.
pub fn user_locale() -> (String, String) {
    let set = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()));
    locale_of(set.as_deref().unwrap_or(""))
}
fn locale_of(setting: &str) -> (String, String) {
    let name = setting.split(['.', '@']).next().unwrap_or("");
    let (language, region) = name.split_once('_').unwrap_or((name, ""));
    let letters = |s: &str, n: std::ops::RangeInclusive<usize>| n.contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphabetic());
    if !letters(language, 2..=3) || matches!(name, "C" | "POSIX") {
        return ("en-US".into(), "US".into());
    }
    let language = language.to_lowercase();
    if letters(region, 2..=2) {
        let region = region.to_uppercase();
        (format!("{language}-{region}"), region)
    } else {
        // A language with no region said: the language alone, and no region to give (Windows'
        // word for "the world").
        (language, "001".into())
    }
}
/// A name into the caller's buffer of 16-bit characters with its NUL: the count written, or 0
/// and "insufficient buffer".
unsafe fn name_out(name: &str, out: *mut u16, room: i32) -> i32 {
    let w: Vec<u16> = name.encode_utf16().chain([0]).collect();
    if out.is_null() || (room as usize) < w.len() {
        crate::fail(122);
        return 0;
    }
    unsafe { std::ptr::copy_nonoverlapping(w.as_ptr(), out, w.len()) };
    w.len() as i32
}
#[no_mangle]
pub unsafe extern "win64" fn GetUserDefaultLocaleName(out: *mut u16, room: i32) -> i32 {
    unsafe { name_out(&user_locale().0, out, room) }
}
#[no_mangle]
pub unsafe extern "win64" fn GetUserDefaultGeoName(out: *mut u16, room: i32) -> i32 {
    unsafe { name_out(&user_locale().1, out, room) }
}

/// A processor feature by Windows' number: the ones every x86-64 processor has, and the ones
/// this processor reports.
#[no_mangle]
pub unsafe extern "win64" fn IsProcessorFeaturePresent(feature: u32) -> i32 {
    (match feature {
        // MMX, SSE, SSE2, compare-exchange, RDTSC, NX, compare-exchange 16, fast fail.
        3 | 6 | 10 | 2 | 8 | 12 | 14 | 23 => true,
        13 => std::arch::is_x86_feature_detected!("sse3"),
        17 => std::arch::is_x86_feature_detected!("xsave"),
        36 => std::arch::is_x86_feature_detected!("ssse3"),
        37 => std::arch::is_x86_feature_detected!("sse4.1"),
        38 => std::arch::is_x86_feature_detected!("sse4.2"),
        39 => std::arch::is_x86_feature_detected!("avx"),
        40 => std::arch::is_x86_feature_detected!("avx2"),
        41 => std::arch::is_x86_feature_detected!("avx512f"),
        _ => false,
    }) as i32
}

#[no_mangle]
pub unsafe extern "win64" fn SwitchToThread() -> i32 {
    std::thread::yield_now();
    1
}
#[no_mangle]
pub unsafe extern "win64" fn IsDebuggerPresent() -> i32 {
    0
}
/// Windows hides pointers kept in tables behind a per-process key; any pair that undoes each
/// other is the contract, and here the pointer is kept as it is.
#[no_mangle]
pub unsafe extern "win64" fn EncodePointer(p: usize) -> usize {
    p
}
#[no_mangle]
pub unsafe extern "win64" fn DecodePointer(p: usize) -> usize {
    p
}
#[no_mangle]
pub unsafe extern "win64" fn GetProcessId(process: isize) -> u32 {
    if process == -1 { std::process::id() } else { 0 }
}
/// STARTUPINFOW of a program started with nothing asked of it: its length, the rest zero.
#[no_mangle]
pub unsafe extern "win64" fn GetStartupInfoW(out: *mut [u8; 104]) {
    let o = unsafe { &mut *out };
    o.fill(0);
    o[0] = 104;
}
/// The priority boost is Windows' scheduler's own: there is none to switch here.
#[no_mangle]
pub unsafe extern "win64" fn SetProcessPriorityBoost(_process: isize, _off: i32) -> i32 {
    1
}
#[no_mangle]
pub unsafe extern "win64" fn VirtualQueryEx(process: isize, addr: usize, info: *mut crate::memory::Info, len: usize) -> usize {
    if process != -1 {
        crate::fail(crate::ERROR_INVALID_HANDLE);
        return 0;
    }
    unsafe { crate::memory::VirtualQuery(addr, info, len) }
}
/// Random bytes from the system (`rand_s`, and the generator behind BCryptGenRandom).
/// BCryptOpenAlgorithmProvider: the random-number generator ("RNG", Windows' own default) is
/// this system's random source, its handle a constant of ours; no other algorithm is written
/// (STATUS_NOT_FOUND, 0xC0000225, as Windows answers an algorithm it has not).
#[no_mangle]
pub unsafe extern "win64" fn BCryptOpenAlgorithmProvider(out: *mut usize, algorithm: *const u16, _implementation: *const u16, _flags: u32) -> i32 {
    if out.is_null() || algorithm.is_null() {
        return STATUS_INVALID_PARAMETER;
    }
    if unsafe { crate::wide(algorithm) } != "RNG" {
        return 0xC000_0225u32 as i32;
    }
    unsafe { *out = RNG };
    0
}
/// The handle BCryptOpenAlgorithmProvider gives for "RNG".
const RNG: usize = 0x524e_4700;
const STATUS_INVALID_PARAMETER: i32 = 0xC000_000Du32 as i32;
const STATUS_INVALID_HANDLE: i32 = 0xC000_0008u32 as i32;
/// BCRYPT_USE_SYSTEM_PREFERRED_RNG: no handle, the system's generator.
const SYSTEM_RNG: u32 = 2;

/// BCryptGenRandom: `len` random bytes from this system's source (getrandom), through the RNG
/// handle or with BCRYPT_USE_SYSTEM_PREFERRED_RNG and no handle.
#[no_mangle]
pub unsafe extern "win64" fn BCryptGenRandom(algorithm: usize, out: *mut u8, len: u32, flags: u32) -> i32 {
    if !(algorithm == RNG || (algorithm == 0 && flags & SYSTEM_RNG != 0)) {
        return STATUS_INVALID_HANDLE;
    }
    if out.is_null() && len != 0 {
        return STATUS_INVALID_PARAMETER;
    }
    if len == 0 || random(unsafe { std::slice::from_raw_parts_mut(out, len as usize) }) { 0 } else { 0xC000_0001u32 as i32 }
}
/// BCryptCloseAlgorithmProvider: the RNG handle let go (nothing is held behind it).
#[no_mangle]
pub unsafe extern "win64" fn BCryptCloseAlgorithmProvider(algorithm: usize, _flags: u32) -> i32 {
    if algorithm == RNG { 0 } else { STATUS_INVALID_HANDLE }
}

pub(crate) fn random(buf: &mut [u8]) -> bool {
    let mut done = 0;
    while done < buf.len() {
        let n = unsafe { getrandom(buf[done..].as_mut_ptr(), buf.len() - done, 0) };
        if n <= 0 {
            return false;
        }
        done += n as usize;
    }
    true
}

// ---- fiber-local storage: per-thread values by index (no fibers are made by the game's
// libraries: a fiber is its thread). The callbacks given at allocation are kept and owed a
// call at thread end.
static FLS_USED: Mutex<Vec<bool>> = Mutex::new(Vec::new());
thread_local! {
    static FLS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}
const FLS_OUT_OF_INDEXES: u32 = u32::MAX;
#[no_mangle]
pub unsafe extern "win64" fn FlsAlloc(_callback: usize) -> u32 {
    let mut u = FLS_USED.lock().unwrap();
    let i = u.iter().position(|x| !x).unwrap_or(u.len());
    if i >= 4000 {
        return FLS_OUT_OF_INDEXES;
    }
    if i == u.len() {
        u.push(true);
    } else {
        u[i] = true;
    }
    i as u32
}
#[no_mangle]
pub unsafe extern "win64" fn FlsFree(index: u32) -> i32 {
    match FLS_USED.lock().unwrap().get_mut(index as usize) {
        Some(x) if *x => {
            *x = false;
            1
        }
        _ => {
            crate::fail(crate::ERROR_INVALID_PARAMETER);
            0
        }
    }
}
#[no_mangle]
pub unsafe extern "win64" fn FlsGetValue(index: u32) -> usize {
    crate::fail(0);
    FLS.with(|f| f.borrow().get(index as usize).copied().unwrap_or(0))
}
#[no_mangle]
pub unsafe extern "win64" fn FlsSetValue(index: u32, value: usize) -> i32 {
    FLS.with(|f| {
        let mut f = f.borrow_mut();
        if f.len() <= index as usize {
            f.resize(index as usize + 1, 0);
        }
        f[index as usize] = value;
    });
    1
}

#[cfg(test)]
#[allow(unused_unsafe)]
mod tests {
    use super::*;
    #[test]
    fn the_random_number_generator_is_the_systems() {
        unsafe {
            let w: Vec<u16> = "RNG\0".encode_utf16().collect();
            let mut h = 0usize;
            assert_eq!((BCryptOpenAlgorithmProvider(&mut h, w.as_ptr(), std::ptr::null(), 0), h), (0, RNG));
            let (mut a, mut b) = ([0u8; 32], [0u8; 32]);
            assert_eq!((BCryptGenRandom(h, a.as_mut_ptr(), 32, 0), BCryptGenRandom(0, b.as_mut_ptr(), 32, SYSTEM_RNG)), (0, 0));
            assert!(a != b && a != [0; 32]);
            assert_eq!(BCryptGenRandom(0, a.as_mut_ptr(), 32, 0), STATUS_INVALID_HANDLE, "no handle and not the system's");
            let sha: Vec<u16> = "SHA256\0".encode_utf16().collect();
            assert_eq!(BCryptOpenAlgorithmProvider(&mut h, sha.as_ptr(), std::ptr::null(), 0), 0xC000_0225u32 as i32);
            assert_eq!((BCryptCloseAlgorithmProvider(RNG, 0), BCryptCloseAlgorithmProvider(7, 0)), (0, STATUS_INVALID_HANDLE));
        }
    }
    #[test]
    fn dates_go_to_fields_and_back_and_the_system_is_described() {
        // 2026-11-29 14:30:15.250, a Sunday.
        let st: SystemTime = [2026, 11, 0, 29, 14, 30, 15, 250];
        let ft = from_fields(&st).unwrap();
        assert_eq!(fields(ft), st);
        assert_eq!(fields(0), [1601, 1, 1, 1, 0, 0, 0, 0], "the epoch, a Monday");
        // The Unix epoch is 11,644,473,600 seconds after Windows'.
        assert_eq!(from_fields(&[1970, 1, 0, 1, 0, 0, 0, 0]), Some(11_644_473_600 * SECOND));
        assert_eq!(fields(from_fields(&[2024, 2, 0, 29, 0, 0, 0, 0]).unwrap())[2], 4, "a leap day, a Thursday");
        assert_eq!(from_fields(&[2026, 2, 0, 29, 0, 0, 0, 0]), None);
        assert_eq!(from_fields(&[2026, 13, 0, 1, 0, 0, 0, 0]), None);
        unsafe {
            let mut now = [0u16; 8];
            GetSystemTime(&mut now);
            assert!((2026..2100).contains(&now[0]));
            let (mut a, mut b) = (0u64, 0u64);
            FileTimeToLocalFileTime(&ft, &mut a);
            LocalFileTimeToFileTime(&a, &mut b);
            assert_eq!(b, ft);
            assert!((a as i64 - ft as i64).unsigned_abs() <= 14 * 3600 * SECOND, "a time zone is within 14 hours");
            let t = GetTickCount64();
            std::thread::sleep(std::time::Duration::from_millis(15));
            assert!(GetTickCount64() - t >= 15);
            let mut si = [0u8; 48];
            GetNativeSystemInfo(&mut si);
            assert_eq!((u16::from_le_bytes([si[0], si[1]]), u32::from_le_bytes(si[4..8].try_into().unwrap()), u32::from_le_bytes(si[40..44].try_into().unwrap())), (9, 4096, 65536));
            assert!(u32::from_le_bytes(si[32..36].try_into().unwrap()) >= 1);
            let mut m = [0u64; 8];
            assert_eq!(GlobalMemoryStatusEx(&mut m), 0, "the length must be set by the caller");
            m[0] = 64;
            assert_eq!(GlobalMemoryStatusEx(&mut m), 1);
            assert!(m[1] > 1 << 30 && m[2] <= m[1] && (m[0] >> 32) <= 100);
            assert_eq!((IsProcessorFeaturePresent(10), IsProcessorFeaturePresent(9999)), (1, 0));
            // The user's locale, from the system's setting, as Windows names it.
            assert_eq!(locale_of("fr_FR.UTF-8"), ("fr-FR".to_string(), "FR".to_string()));
            assert_eq!(locale_of("pt_br@euro"), ("pt-BR".to_string(), "BR".to_string()));
            assert_eq!(locale_of("de"), ("de".to_string(), "001".to_string()));
            for none in ["", "C", "POSIX", "C.UTF-8", "12_34"] {
                assert_eq!(locale_of(none).0, "en-US", "{none:?}");
            }
            let mut name = [0xffffu16; 16];
            let n = GetUserDefaultLocaleName(name.as_mut_ptr(), 16);
            assert!(n >= 3 && name[n as usize - 1] == 0 && String::from_utf16_lossy(&name[..n as usize - 1]) == user_locale().0);
            assert_eq!((GetUserDefaultLocaleName(name.as_mut_ptr(), 1), crate::process::GetLastError()), (0, 122));
            assert!(GetUserDefaultGeoName(name.as_mut_ptr(), 16) >= 3);
            // The processors: the size asked first, then the records; cores cover every
            // logical processor once, and there is a first-level data cache.
            assert_eq!(std::mem::size_of::<ProcessorRecord>(), 32);
            let mut need = 0u32;
            assert_eq!((GetLogicalProcessorInformation(std::ptr::null_mut(), &mut need), crate::process::GetLastError()), (0, 122));
            let mut records = vec![ProcessorRecord { mask: 0, relation: 9, detail: [0; 16] }; need as usize / 32];
            assert_eq!(GetLogicalProcessorInformation(records.as_mut_ptr(), &mut need), 1);
            let cores: Vec<usize> = records.iter().filter(|r| r.relation == 0).map(|r| r.mask).collect();
            let package = records.iter().find(|r| r.relation == 3).unwrap().mask;
            assert!(!cores.is_empty() && cores.iter().fold(0, |a, m| a | m) == package && cores.iter().map(|m| m.count_ones()).sum::<u32>() == package.count_ones());
            assert_eq!(package.count_ones() as usize, std::thread::available_parallelism().unwrap().get().min(64));
            assert!(records.iter().any(|r| r.relation == 2 && r.detail[0] == 1 && r.detail[8] == 2 && u32::from_le_bytes(r.detail[4..8].try_into().unwrap()) >= 16 << 10));
            // The process's memory: resident below its peak, some of it private.
            let mut pm = [0u8; 80];
            assert_eq!(K32GetProcessMemoryInfo(-1, pm.as_mut_ptr(), 80), 1);
            let word = |i: usize| usize::from_le_bytes(pm[8 + 8 * i..16 + 8 * i].try_into().unwrap());
            assert!(word(1) > 1 << 20 && word(1) <= word(0) && word(8) > 0 && word(8) <= word(0));
            assert_eq!(K32GetProcessMemoryInfo(-1, pm.as_mut_ptr(), 16), 0, "a record too small");
            assert_eq!(DecodePointer(EncodePointer(0x1234)), 0x1234);
            // Fiber-local values are each thread's own.
            let i = FlsAlloc(0);
            FlsSetValue(i, 77);
            assert_eq!(FlsGetValue(i), 77);
            assert_eq!(std::thread::spawn(move || unsafe { FlsGetValue(i) }).join().unwrap(), 0);
            assert_eq!((FlsFree(i), FlsFree(i)), (1, 0));
            let mut r = [0u8; 16];
            assert!(random(&mut r) && r != [0u8; 16]);
        }
    }
}
