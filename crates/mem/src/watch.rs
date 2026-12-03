//! A measuring switch (`ONYX_MEM_WATCH=1`): how much the processor reads and writes the
//! graphics heap's three parts the card reads as one buffer (tables and constants,
//! write-combined, cached; exe: X-416), per frame, split by who: the game's own code, ours, or
//! anything else (drivers, the system). An instrument, deleted once a run has named each reader:
//! the heap lives in card memory, where processor reads run at 12-51 MB/s, so a reader there is
//! a cost to find (orchestrator, 2026-11-27: reads well under 1 MB a frame).
//!
//! Every view mapped into a part is made inaccessible. The first access to a 4 KiB page faults
//! once: a read is counted and leaves the page readable (so a later write still faults and is
//! counted), a write is counted and leaves it writable; the access then runs. Each second the
//! counts go to the log and the meter as KB a frame, and every part is made inaccessible again.
//! Off, nothing is touched.
//!
//! The placeholder area's pieces on the card (`ONYX_MEM_AREA_ON_CARD`, resources.rs) are watched
//! the same way from their move on, as "area pieces": what the processor reads there it reads
//! from card memory (12-51 MB/s), so its count is the switch's cost on the processor.
//! `ONYX_MEM_WATCH=area` watches them alone.
//!
//! When a range moves onto card memory (`moving` before its bytes are carried, `moved` after),
//! the carry's own reads are not counted and the range stays watched on the card: re-armed each
//! second as a whole. If Windows will not change the protection of the card heap's mapping the
//! watch cannot see it, and says so (a counter and one log line) instead of reading 0; then the
//! fallback run (`ONYX_MEM_GRAPHICS_HEAP_ON_CARD=0`) measures the same processor accesses in
//! PC memory, since where the bytes live does not change what the game reads.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Once;
use windows::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, NTSTATUS};
use windows::Win32::System::Diagnostics::Debug::{AddVectoredExceptionHandler, EXCEPTION_POINTERS};
use windows::Win32::System::Memory::*;

use crate::MapEvent;

const PARTS: [(&str, &str); 5] = [
    ("graphics heap part (tables and constants)", "tables"),
    ("graphics heap part (write-combined)", "write-combined"),
    ("graphics heap part (cached)", "cached"),
    // The write-only pool's ranges the card writes, on card memory (written.rs): watched whole.
    ("write-only pool", "pool on card"),
    // The placeholder area's pieces moved onto card memory (resources.rs): watched whole.
    ("write-only placeholder area", "area pieces"),
];
const N: usize = PARTS.len();
/// The part of the pool's ranges on the card (`card_part`).
pub(crate) const POOL_ON_CARD: usize = 3;
/// The placeholder area's pieces on the card (`moved`; alone with `ONYX_MEM_WATCH=area`).
const AREA_PIECES: usize = 4;
const SYS_PAGE: usize = 4096;
const SOURCES: [&str; 3] = ["game", "ours", "other"];

static RANGES: [(AtomicUsize, AtomicUsize); N] = [const { (AtomicUsize::new(0), AtomicUsize::new(0)) }; N];
/// 4 KiB pages first touched this second: [part][read 0, write 1][source].
static TOUCHED: [[[AtomicU64; 3]; 2]; N] = [const { [const { [const { AtomicU64::new(0) }; 3] }; 2] }; N];
static LOGGED: AtomicU64 = AtomicU64::new(0);
/// Ranges now on card memory, watched whole: (address, length).
static CARD: std::sync::Mutex<Vec<(usize, usize)>> = std::sync::Mutex::new(Vec::new());
static CARD_BLIND: host::Counter = host::Counter::new("mem: watch: card-memory ranges Windows would not protect (the watch cannot see them)");

fn on() -> bool {
    level() > 0
}

/// `ONYX_MEM_WATCH`: 0 off, 1 every part, 2 (`area`) the placeholder area's pieces alone.
fn level() -> u8 {
    static ON: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *ON.get_or_init(|| match std::env::var("ONYX_MEM_WATCH").as_deref() {
        Ok("1") => 1,
        Ok("area") => 2,
        _ => 0,
    })
}

/// After each map: watch what landed in the three parts.
pub(crate) fn mapped(ev: &[MapEvent]) {
    if level() != 1 {
        return;
    }
    for e in ev {
        if let MapEvent::Mapped { va, len, .. } = *e {
            // The graphics heap's parts (the pool and the area are watched only where on the card).
            if let Some((i, r)) = crate::region_at(va).and_then(|r| PARTS[..3].iter().position(|p| p.0 == r.what).map(|i| (i, r))) {
                arm(i, r.base, r.size, va, len);
                start_seconds();
            }
        }
    }
}

/// Watch part `i` at `[base, base+size)` and make `len` bytes at `va` in it inaccessible.
pub(crate) fn arm(i: usize, base: usize, size: usize, va: usize, len: usize) {
    static HANDLER: Once = Once::new();
    HANDLER.call_once(|| unsafe {
        crate::residue::our_image();
        game_image();
        AddVectoredExceptionHandler(1, Some(touched));
    });
    RANGES[i].0.store(base, Ordering::Release);
    RANGES[i].1.store(base + size, Ordering::Release);
    protect(va, len, PAGE_NOACCESS);
}

/// `[va, va+len)` is about to be carried onto card memory: open its watched views, so the carry's
/// reads are not counted.
pub(crate) fn moving(va: usize, len: usize) {
    if !on() {
        return;
    }
    let views = crate::state().pages.views_in(va, va + len);
    for (v, l) in views {
        protect(v, l, PAGE_READWRITE);
    }
}

/// `[va, va+len)` of part `i`, whose region is `[base, base+size)`, now lives in card memory
/// mapped there: watch it whole from now on (the pool's ranges the card writes, written.rs).
pub(crate) fn card_part(i: usize, base: usize, size: usize, va: usize, len: usize) {
    if !on() || (level() == 2 && i != AREA_PIECES) {
        return;
    }
    static HANDLER: Once = Once::new();
    HANDLER.call_once(|| unsafe {
        crate::residue::our_image();
        game_image();
        AddVectoredExceptionHandler(1, Some(touched));
    });
    RANGES[i].0.store(base, Ordering::Release);
    RANGES[i].1.store(base + size, Ordering::Release);
    CARD.lock().unwrap().push((va, len));
    arm_card(va, len);
    start_seconds();
}

/// `[va, va+len)` now lives in a card heap mapped there: watch it whole from now on.
pub(crate) fn moved(va: usize, len: usize) {
    if !on() {
        return;
    }
    // The parts in it (a move can come before any page is mapped into a part, so before `arm`).
    let parts: Vec<(usize, crate::Region)> = crate::regions().into_iter().filter(|r| r.base < va + len && r.base + r.size > va).filter_map(|r| PARTS.iter().position(|p| p.0 == r.what).filter(|&i| i != POOL_ON_CARD && (level() == 1 || i == AREA_PIECES)).map(|i| (i, r))).collect();
    if parts.is_empty() {
        return;
    }
    for (i, r) in parts {
        card_part(i, r.base, r.size, r.base.max(va), (r.base + r.size).min(va + len) - r.base.max(va));
    }
}

fn arm_card(va: usize, len: usize) {
    if !protect(va, len, PAGE_NOACCESS) && CARD_BLIND.hit() == 1 {
        host::log!("mem: watch: Windows would not protect the card heap at {va:#x} ({} MiB): {:?}; this range is not watched (read its accesses with ONYX_MEM_GRAPHICS_HEAP_ON_CARD=0)", len >> 20, unsafe { windows::Win32::Foundation::GetLastError() });
    }
}

fn protect(va: usize, len: usize, p: PAGE_PROTECTION_FLAGS) -> bool {
    let mut old = PAGE_PROTECTION_FLAGS(0);
    unsafe { VirtualProtect(va as _, len, p, &mut old) }.is_ok()
}

/// The game's image, found from one of its exports: (base, size), or empty before it is mapped.
fn game_image() -> (usize, usize) {
    static IMAGE: std::sync::OnceLock<(usize, usize)> = std::sync::OnceLock::new();
    let at = || -> Option<(usize, usize)> {
        let e = host::exe_export("__XMemAllocationHooks__")?;
        let mut m = MEMORY_BASIC_INFORMATION::default();
        unsafe { VirtualQuery(Some(e as _), &mut m, size_of_val(&m)) };
        let base = m.AllocationBase as usize;
        (unsafe { *(base as *const u16) } == 0x5a4d).then(|| (base, unsafe { *((base + *((base + 0x3c) as *const u32) as usize + 0x50) as *const u32) } as usize))
    };
    match IMAGE.get() {
        Some(&g) => g,
        None => at().map_or((0, 0), |g| *IMAGE.get_or_init(|| g)),
    }
}

/// game, ours or other, for an instruction address.
pub(crate) fn source_name(from: usize) -> &'static str {
    SOURCES[source(from)]
}

fn source(from: usize) -> usize {
    let (ob, os) = crate::residue::our_image();
    let (gb, gs) = game_image();
    if from.wrapping_sub(gb) < gs {
        0
    } else if from.wrapping_sub(ob) < os {
        1
    } else {
        2
    }
}

unsafe extern "system" fn touched(p: *mut EXCEPTION_POINTERS) -> i32 {
    let r = unsafe { &*(*p).ExceptionRecord };
    if r.ExceptionCode != NTSTATUS(EXCEPTION_ACCESS_VIOLATION.0) || r.NumberParameters < 2 {
        return 0; // EXCEPTION_CONTINUE_SEARCH
    }
    let at = r.ExceptionInformation[1];
    let Some(i) = (0..N).find(|&i| at >= RANGES[i].0.load(Ordering::Acquire) && at < RANGES[i].1.load(Ordering::Acquire)) else {
        return 0;
    };
    let write = r.ExceptionInformation[0] == 1;
    let page = at & !(SYS_PAGE - 1);
    if !protect(page, SYS_PAGE, if write { PAGE_READWRITE } else { PAGE_READONLY }) {
        return 0; // not ours to settle: let the crash reporter see it
    }
    let from = r.ExceptionAddress as usize;
    let src = source(from);
    TOUCHED[i][write as usize][src].fetch_add(1, Ordering::Relaxed);
    if src != 1 && LOGGED.fetch_add(1, Ordering::Relaxed) < 24 {
        host::log!("mem: watch: {} {} at {at:#x} from {from:#x} ({})", PARTS[i].1, if write { "write" } else { "read" }, SOURCES[src]);
    }
    -1 // EXCEPTION_CONTINUE_EXECUTION: the page now allows the access
}

/// Each second: the counts as KB a frame to the log and the meter; every part watched again.
fn start_seconds() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        std::thread::Builder::new()
            .name("mem watch".into())
            .spawn(|| {
                let mut frames0 = host::meter::presents();
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    let frames = host::meter::presents();
                    host::log!("{}", second(frames - frames0));
                    frames0 = frames;
                    rearm();
                }
            })
            .expect("the mem watch thread");
    });
}

/// Take this second's counts: the line, and the gauges (KB a frame, all sources).
pub(crate) fn second(frames: u64) -> String {
    static GAUGES: [[&str; 2]; N] = [
        ["mem: watch: tables reads KB/frame", "mem: watch: tables writes KB/frame"],
        ["mem: watch: write-combined reads KB/frame", "mem: watch: write-combined writes KB/frame"],
        ["mem: watch: cached reads KB/frame", "mem: watch: cached writes KB/frame"],
        ["mem: watch: pool on card reads KB/frame", "mem: watch: pool on card writes KB/frame"],
        ["mem: watch: area pieces reads KB/frame", "mem: watch: area pieces writes KB/frame"],
    ];
    let per = frames.max(1) as f64;
    let kb = |pages: u64| (pages * SYS_PAGE as u64) as f64 / 1024.0 / per;
    let mut parts = Vec::new();
    for (i, part) in TOUCHED.iter().enumerate() {
        let mut rw = Vec::new();
        for (k, by) in part.iter().enumerate() {
            let n: Vec<u64> = by.iter().map(|c| c.swap(0, Ordering::Relaxed)).collect();
            host::meter::gauge(GAUGES[i][k], kb(n.iter().sum()));
            rw.push(format!("{} {:.0} KB/frame (game {:.0}, ours {:.0}, other {:.0})", if k == 0 { "reads" } else { "writes" }, kb(n.iter().sum()), kb(n[0]), kb(n[1]), kb(n[2])));
        }
        parts.push(format!("{}: {}", PARTS[i].1, rw.join(", ")));
    }
    format!("mem: watch over {frames} frames, 4 KiB pages first touched: {}", parts.join(" | "))
}

fn rearm() {
    let views = {
        let s = crate::state();
        (0..3).flat_map(|i| s.pages.views_in(RANGES[i].0.load(Ordering::Acquire), RANGES[i].1.load(Ordering::Acquire))).collect::<Vec<_>>()
    };
    for (va, len) in views {
        protect(va, len, PAGE_NOACCESS);
    }
    let card = CARD.lock().unwrap().clone();
    for (va, len) in card {
        arm_card(va, len);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The counts can fire: a watched range counts a read and a later write of one page apart,
    /// once each, as ours; another page is untouched.
    #[test]
    fn reads_and_writes_of_a_watched_part_are_counted_apart() {
    let _serial = crate::serial();
        let len = 4 * SYS_PAGE;
        let va = unsafe { VirtualAlloc(None, len, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) } as usize;
        assert_ne!(va, 0);
        arm(2, va, len, va, len);
        let at = |k: usize| TOUCHED[2][k][1].load(Ordering::Relaxed);
        let (r, w) = (at(0), at(1));
        assert_eq!(unsafe { std::ptr::read_volatile(va as *const u64) }, 0);
        assert_eq!(unsafe { std::ptr::read_volatile((va + 8) as *const u64) }, 0);
        assert_eq!((at(0), at(1)), (r + 1, w), "one read of the page");
        unsafe { std::ptr::write_volatile((va + 16) as *mut u64, 5) };
        unsafe { std::ptr::write_volatile((va + SYS_PAGE + 16) as *mut u64, 6) };
        assert_eq!((at(0), at(1)), (r + 1, w + 2), "then its write, and a write of the next page");
        assert_eq!(unsafe { *((va + 16) as *const u64) }, 5);
        // A writer outside our image (Windows' code filling a buffer) is "other".
        let other = TOUCHED[2][1][2].load(Ordering::Relaxed);
        unsafe { windows::Win32::System::SystemInformation::GetSystemInfo((va + 2 * SYS_PAGE) as *mut _) };
        assert_eq!(TOUCHED[2][1][2].load(Ordering::Relaxed), other + 1);
        assert!(second(10).contains("cached: reads"), "the line");
    }

    /// A range moved onto the card is watched whole, re-armed each second with the rest.
    #[test]
    fn a_moved_range_is_rearmed_whole() {
    let _serial = crate::serial();
        let len = 2 * SYS_PAGE;
        let va = unsafe { VirtualAlloc(None, len, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) } as usize;
        arm(0, va, len, va, len);
        CARD.lock().unwrap().push((va, len));
        let at = |k: usize| TOUCHED[0][k][1].load(Ordering::Relaxed);
        let r = at(0);
        let _ = unsafe { std::ptr::read_volatile(va as *const u64) };
        assert_eq!(at(0), r + 1);
        let _ = unsafe { std::ptr::read_volatile(va as *const u64) };
        assert_eq!(at(0), r + 1, "once until re-armed");
        rearm();
        let _ = unsafe { std::ptr::read_volatile(va as *const u64) };
        assert_eq!(at(0), r + 2, "re-armed with the views: counted again");
        CARD.lock().unwrap().retain(|c| c.0 != va);
    }

    /// On the card (the orchestrator's probe): whether the watch sees a GPU upload heap's pages,
    /// as the graphics heap's are after the move. Passes when a read and a write of a card page are
    /// counted; fails naming "cannot see" when Windows refuses to protect the mapping.
    /// `cargo test -p mem --release --offline card_watch_sees_card_pages -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn card_watch_sees_card_pages() {
        watch_sees_gpu_upload_pages(false)
    }

    /// The same on WARP's GPU upload heaps (PC memory underneath, so only the card's run settles it).
    #[test]
    #[ignore]
    fn warp_watch_sees_gpu_upload_pages() {
        watch_sees_gpu_upload_pages(true)
    }

    fn watch_sees_gpu_upload_pages(warp: bool) {
        use windows::Win32::Graphics::Direct3D12::*;
        let dev = crate::card::probe::device(warp);
        assert_eq!(crate::card::upload_heap_type(&dev), D3D12_HEAP_TYPE_GPU_UPLOAD, "no GPU upload heaps on this adapter");
        let len = 1 << 20;
        let (_heap, _res, at, _) = crate::card::make_heap(&dev, D3D12_HEAP_TYPE_GPU_UPLOAD, len, D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS).unwrap();
        let mut m = MEMORY_BASIC_INFORMATION::default();
        unsafe { VirtualQuery(Some(at as _), &mut m, size_of_val(&m)) };
        println!("the GPU upload heap's mapping: protection {:#x}, type {:#x}", m.Protect.0, m.Type.0);
        arm(1, at, len, at, len);
        unsafe { VirtualQuery(Some(at as _), &mut m, size_of_val(&m)) };
        assert_eq!(m.Protect, PAGE_NOACCESS, "the watch cannot see card memory: Windows will not protect a GPU upload heap's mapping");
        let at_ = |k: usize| TOUCHED[1][k][1].load(Ordering::Relaxed);
        let (r, w) = (at_(0), at_(1));
        let _ = unsafe { std::ptr::read_volatile(at as *const u32) };
        unsafe { std::ptr::write_volatile((at + SYS_PAGE) as *mut u32, 7) };
        assert_eq!((at_(0), at_(1)), (r + 1, w + 1), "a read and a write of card pages counted");
        assert_eq!(unsafe { std::ptr::read_volatile((at + SYS_PAGE) as *const u32) }, 7);
        println!("the watch sees card pages: a read and a write counted");
    }
}
