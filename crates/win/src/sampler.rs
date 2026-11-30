//! Diag: where every thread of the process spends its wall time (`ONYX_SAMPLE=<from>-<to>`,
//! seconds since the sampler started; `ONYX_SAMPLE_HZ`, default 200). Linux has no profiler on
//! this machine that reads the game's code, so the process samples itself: a thread of ours
//! sends a signal of our own (tgkill) to every other thread at the rate asked, running or
//! blocked alike, and the handler, on the thread, records the interrupted instruction and the
//! first words of its stack that point into executable memory (the callers, found by a scan:
//! the code has no frame pointers to follow). The stack is read with `process_vm_readv`, which
//! answers a range that is not there with an error, never a fault. The handler takes no lock and
//! allocates nothing: records go into a ring that the sampling thread empties into
//! `<path>.samples` (one line a record: thread, its name, the instruction, the callers, all in
//! hexadecimal), with the process's executable mappings in `<path>.maps` at the end, for
//! naming offline. Nothing of this runs unless asked.

use std::io::Write;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::*};

extern "C" {
    fn syscall(n: i64, ...) -> i64;
    fn getpid() -> i32;
    fn __libc_current_sigrtmin() -> i32;
}
const SYS_TGKILL: i64 = 234;
const SYS_GETTID: i64 = 186;
const SYS_PROCESS_VM_READV: i64 = 310;
const SA_SIGINFO: u64 = 4;
const SA_RESTART: u64 = 0x1000_0000;

/// Callers kept per record.
const CALLERS: usize = 14;
/// Stack bytes scanned per record.
const SCAN: usize = 6144;
/// Records the ring holds (a power of two).
const RING: usize = 1 << 16;

#[repr(C)]
#[derive(Clone, Copy)]
struct Record {
    /// The thread, and the record's state: 0 empty, else its sequence number + 1.
    tid: u64,
    seq: u64,
    rip: u64,
    callers: [u64; CALLERS],
}

struct Ring(std::cell::UnsafeCell<[Record; RING]>);
unsafe impl Sync for Ring {}
static RECORDS: Ring = Ring(std::cell::UnsafeCell::new([Record { tid: 0, seq: 0, rip: 0, callers: [0; CALLERS] }; RING]));
static NEXT: AtomicUsize = AtomicUsize::new(0);
static DONE: [AtomicU64; RING] = [const { AtomicU64::new(0) }; RING];

/// Executable ranges (begin, end), refreshed by the sampling thread; read by the handler.
const RANGES: usize = 256;
static RANGE_LO: [AtomicU64; RANGES] = [const { AtomicU64::new(0) }; RANGES];
static RANGE_HI: [AtomicU64; RANGES] = [const { AtomicU64::new(0) }; RANGES];
static RANGE_N: AtomicUsize = AtomicUsize::new(0);

fn signal() -> i32 {
    unsafe { __libc_current_sigrtmin() + 7 }
}

fn executable(v: u64) -> bool {
    let n = RANGE_N.load(Acquire);
    (0..n).any(|i| v >= RANGE_LO[i].load(Relaxed) && v < RANGE_HI[i].load(Relaxed))
}

unsafe extern "C" fn sampled(_signal: i32, _info: *const u8, context: *const u8) {
    // The saved registers start at byte 40 of the context: r8..r15, rdi, rsi, rbp, rbx, rdx,
    // rax, rcx, rsp, rip.
    let gregs = unsafe { &*(context.add(40) as *const [u64; 23]) };
    let (rsp, rip) = (gregs[15], gregs[16]);
    let mut stack = [0u64; SCAN / 8];
    let local = [stack.as_mut_ptr() as usize, SCAN];
    let remote = [rsp as usize, SCAN];
    let mut got = unsafe { syscall(SYS_PROCESS_VM_READV, getpid() as i64, local.as_ptr(), 1i64, remote.as_ptr(), 1i64, 0i64) };
    if got < 0 {
        // The stack's end is nearer than the scan: up to the end of rsp's page.
        let to_page = (4096 - (rsp as usize & 4095)).max(8);
        let remote = [rsp as usize, to_page];
        got = unsafe { syscall(SYS_PROCESS_VM_READV, getpid() as i64, local.as_ptr(), 1i64, remote.as_ptr(), 1i64, 0i64) };
    }
    let words = if got > 0 { got as usize / 8 } else { 0 };
    let mut callers = [0u64; CALLERS];
    let mut n = 0;
    for &w in &stack[..words] {
        if n == CALLERS {
            break;
        }
        if executable(w) {
            callers[n] = w;
            n += 1;
        }
    }
    let at = NEXT.fetch_add(1, AcqRel);
    let slot = at & (RING - 1);
    if DONE[slot].load(Acquire) != 0 {
        return; // the ring is full: this sample is dropped
    }
    unsafe {
        let r = &mut (*RECORDS.0.get())[slot];
        r.tid = syscall(SYS_GETTID) as u64;
        r.seq = at as u64;
        r.rip = rip;
        r.callers = callers;
    }
    DONE[slot].store(1, Release);
}

fn refresh_ranges() -> Vec<String> {
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
    let mut lines = Vec::new();
    let mut n = 0;
    for l in maps.lines() {
        let mut f = l.split_whitespace();
        let (Some(range), Some(perms)) = (f.next(), f.next()) else { continue };
        if !perms.contains('x') {
            continue;
        }
        let Some((a, b)) = range.split_once('-') else { continue };
        let (Ok(a), Ok(b)) = (u64::from_str_radix(a, 16), u64::from_str_radix(b, 16)) else { continue };
        if n < RANGES {
            RANGE_LO[n].store(a, Relaxed);
            RANGE_HI[n].store(b, Relaxed);
            n += 1;
        }
        lines.push(l.to_string());
    }
    RANGE_N.store(n, Release);
    lines
}

/// Starts the sampler when `ONYX_SAMPLE` asks (any build: it costs nothing unless asked, and a
/// build without debug assertions is the one whose time is worth sampling), writing to
/// `path` + `.samples`.
pub fn start(path: std::path::PathBuf) {
    let Ok(spec) = std::env::var("ONYX_SAMPLE") else { return };
    let Some((from, to)) = spec.split_once('-').and_then(|(a, b)| Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?))) else {
        eprintln!("win: ONYX_SAMPLE wants <from>-<to> in seconds, not {spec:?}");
        return;
    };
    let hz: f64 = std::env::var("ONYX_SAMPLE_HZ").ok().and_then(|v| v.parse().ok()).unwrap_or(200.0);
    unsafe { crate::fault::on_signal(signal(), sampled as *const () as usize, SA_SIGINFO | SA_RESTART) };
    let _ = std::thread::Builder::new().name("win: sampler".into()).spawn(move || {
        let me = unsafe { syscall(SYS_GETTID) } as u64;
        let pid = unsafe { getpid() } as i64;
        let start = std::time::Instant::now();
        let mut samples = path.clone().into_os_string();
        samples.push(".samples");
        let Ok(mut out) = std::fs::File::create(&samples).map(std::io::BufWriter::new) else { return };
        let mut names: std::collections::HashMap<u64, String> = Default::default();
        let mut read = 0usize;
        let period = std::time::Duration::from_secs_f64(1.0 / hz);
        let mut last_maps = std::time::Instant::now() - std::time::Duration::from_secs(10);
        let mut tids: Vec<u64> = Vec::new();
        let mut last_tids = std::time::Instant::now() - std::time::Duration::from_secs(10);
        let mut maps = Vec::new();
        loop {
            let t = start.elapsed().as_secs_f64();
            if t > to {
                break;
            }
            if t >= from {
                if last_maps.elapsed().as_secs() >= 2 {
                    maps = refresh_ranges();
                    last_maps = std::time::Instant::now();
                }
                if last_tids.elapsed().as_millis() >= 250 {
                    tids = std::fs::read_dir("/proc/self/task").map(|d| d.filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok()).filter(|&t| t != me).collect()).unwrap_or_default();
                    for &t in &tids {
                        names.entry(t).or_insert_with(|| std::fs::read_to_string(format!("/proc/self/task/{t}/comm")).unwrap_or_default().trim().replace(' ', "_"));
                    }
                    last_tids = std::time::Instant::now();
                }
                for &t in &tids {
                    unsafe { syscall(SYS_TGKILL, pid, t as i64, signal() as i64) };
                }
            }
            // What the handlers wrote, out in order.
            loop {
                let slot = read & (RING - 1);
                if DONE[slot].load(Acquire) == 0 {
                    // Not written yet, or a number a handler took and dropped (long behind).
                    if NEXT.load(Acquire) > read + 4096 {
                        read += 1;
                        continue;
                    }
                    break;
                }
                let r = unsafe { (*RECORDS.0.get())[slot] };
                if r.seq as usize != read {
                    // A handler took this number but has not written yet, or one was dropped.
                    if NEXT.load(Acquire) > read + RING / 2 {
                        DONE[slot].store(0, Release);
                        read += 1;
                        continue;
                    }
                    break;
                }
                let name = names.get(&r.tid).map(String::as_str).unwrap_or("?");
                let _ = write!(out, "{:.3}\t{}\t{}\t{:x}", t, r.tid, name, r.rip);
                for c in r.callers.iter().take_while(|&&c| c != 0) {
                    let _ = write!(out, "\t{c:x}");
                }
                let _ = writeln!(out);
                DONE[slot].store(0, Release);
                read += 1;
            }
            std::thread::sleep(period);
        }
        let _ = out.flush();
        let mut m = path.into_os_string();
        m.push(".maps");
        let _ = std::fs::write(m, maps.join("\n"));
        eprintln!("win: sampler done ({read} records)");
    });
}
