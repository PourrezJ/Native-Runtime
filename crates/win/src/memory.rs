//! Virtual memory as Windows gives it: reserved or committed, on the 64 KiB line, with a
//! protection per page, and askable (`VirtualQuery`). Kept in a table of our own over `mmap`:
//! Linux has no word for "reserved" and does not remember an allocation's base.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::Mutex;

extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
    fn mprotect(addr: *mut c_void, len: usize, prot: i32) -> i32;
}
const MAP_PRIVATE: i32 = 2;
const MAP_FIXED: i32 = 0x10;
const MAP_ANONYMOUS: i32 = 0x20;
const MAP_NORESERVE: i32 = 0x4000;
const MAP_FIXED_NOREPLACE: i32 = 0x10_0000;
const FAILED: usize = usize::MAX;

/// Where the address space a program may allocate ends, as Windows says it (one past
/// GetSystemInfo's highest application address): free space is not read as reaching further,
/// and nothing is placed past it. Linux's own end is a little above (0x7fff_ffff_f000).
const USER_END: usize = 0x7fff_ffff_0000;

pub const PAGE: usize = 0x1000;
/// Windows' allocation line.
pub const LINE: usize = 0x1_0000;
pub const MEM_COMMIT: u32 = 0x1000;
pub const MEM_RESERVE: u32 = 0x2000;
pub const MEM_DECOMMIT: u32 = 0x4000;
pub const MEM_RELEASE: u32 = 0x8000;
pub const MEM_FREE: u32 = 0x1_0000;
pub const MEM_PRIVATE: u32 = 0x2_0000;
pub const MEM_IMAGE: u32 = 0x100_0000;
pub const MEM_MAPPED: u32 = 0x4_0000;
/// With MEM_RESERVE: the reservation is a placeholder.
pub const MEM_RESERVE_PLACEHOLDER: u32 = 0x4_0000;
/// With MEM_RESERVE or a view: it takes a placeholder's exact place.
pub const MEM_REPLACE_PLACEHOLDER: u32 = 0x4000;
/// With MEM_RELEASE or an unmap: the range stays, as a placeholder (a release cuts it out of a larger one).
pub const MEM_PRESERVE_PLACEHOLDER: u32 = 0x2;
/// With MEM_RELEASE: the placeholders that exactly fill the range become one.
pub const MEM_COALESCE_PLACEHOLDERS: u32 = 0x1;
pub const PAGE_NOACCESS: u32 = 1;

/// A Windows page protection as `mprotect`'s bits (the guard and cache modifiers aside); None:
/// no protection Windows has.
pub fn prot(protect: u32) -> Option<i32> {
    Some(match protect & 0xff {
        0x01 => 0,
        0x02 => 1,
        0x04 | 0x08 => 3,
        0x10 => 4,
        0x20 => 5,
        0x40 | 0x80 => 7,
        _ => return None,
    })
}

/// What an allocation is: private memory, a placeholder (an address range held for a later
/// mapping, which can be cut in pieces and joined again), or a view of a section.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Private,
    Placeholder,
    View,
}

/// One allocation: its base, and each page's protection (0: reserved, not committed).
struct Alloc {
    size: usize,
    protect: u32,
    pages: Pages,
    kind: Kind,
}

/// Each page's protection (0: reserved, not committed). A range none of whose pages was ever
/// committed keeps no list: the runtime's memory crate reserves every free range of the address
/// space for a moment (its fence around a card heap's placement), a hundred terabytes at a
/// time, and a word a page for those is more memory than the machine has.
struct Pages {
    count: usize,
    /// One protection a page; empty: every page 0.
    each: Vec<u32>,
}

impl Pages {
    fn reserved(count: usize) -> Pages {
        Pages { count, each: Vec::new() }
    }
    fn all(count: usize, protect: u32) -> Pages {
        Pages { count, each: vec![protect; count] }
    }
    fn at(&self, i: usize) -> u32 {
        self.each.get(i).copied().unwrap_or(0)
    }
    fn fill(&mut self, pages: std::ops::Range<usize>, protect: u32) {
        if self.each.is_empty() {
            if protect == 0 {
                return;
            }
            self.each = vec![0; self.count];
        }
        self.each[pages].fill(protect);
    }
    /// How many pages from `i` on have page `i`'s protection.
    fn run(&self, i: usize) -> usize {
        if self.each.is_empty() { self.count - i } else { self.each[i..].iter().take_while(|&&p| p == self.each[i]).count() }
    }
    fn any_reserved(&self, pages: std::ops::Range<usize>) -> bool {
        self.each.is_empty() || self.each[pages].iter().any(|&p| p == 0)
    }
}

static TABLE: Mutex<BTreeMap<usize, Alloc>> = Mutex::new(BTreeMap::new());

fn containing(t: &BTreeMap<usize, Alloc>, addr: usize) -> Option<(usize, &Alloc)> {
    t.range(..=addr).next_back().filter(|(b, a)| addr < **b + a.size).map(|(b, a)| (*b, a))
}

/// A reservation of `size` bytes at `at` (0: anywhere), on the 64 KiB line. FAILED: not free.
unsafe fn reserve(at: usize, size: usize) -> usize {
    let flags = MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE;
    if at != 0 {
        let p = unsafe { mmap(at as *mut c_void, size, 0, flags | MAP_FIXED_NOREPLACE, -1, 0) } as usize;
        if p != at && p != FAILED {
            unsafe { munmap(p as *mut c_void, size) };
            return FAILED;
        }
        return p;
    }
    // Anywhere: a range one line longer, cut to the line.
    let p = unsafe { mmap(std::ptr::null_mut(), size + LINE, 0, flags, -1, 0) } as usize;
    if p == FAILED {
        return FAILED;
    }
    let base = p.next_multiple_of(LINE);
    unsafe {
        if base > p {
            munmap(p as *mut c_void, base - p);
        }
        let end = p + size + LINE;
        if end > base + size {
            munmap((base + size) as *mut c_void, end - (base + size));
        }
    }
    base
}

#[no_mangle]
pub unsafe extern "win64" fn VirtualAlloc(addr: usize, size: usize, kind: u32, protect: u32) -> usize {
    unsafe { alloc(&mut TABLE.lock().unwrap(), addr, size, kind, protect) }
}

/// One MEM_EXTENDED_PARAMETER as it lies in memory: its type in the low 8 bits of the first
/// word, then a pointer (or a handle or a number, by the type).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ExtendedParameter {
    pub kind: u64,
    pub value: u64,
}
/// The one parameter type honoured: a pointer to a MEM_ADDRESS_REQUIREMENTS (lowest starting
/// address, highest ending address, alignment).
const ADDRESS_REQUIREMENTS: u64 = 1;

/// VirtualAlloc2 under its Windows name, for this process only (`process` 0 or the pseudo-handle
/// -1; another is refused, ERROR_INVALID_HANDLE): see `virtual_alloc2` for what it does. The
/// extended parameters may carry placement requirements; any other type (a NUMA node, a
/// partition...) is refused (ERROR_INVALID_PARAMETER), as are requirements together with an
/// address, as on Windows.
#[no_mangle]
pub unsafe extern "win64" fn VirtualAlloc2(process: isize, addr: usize, size: usize, kind: u32, protect: u32, parameters: *const ExtendedParameter, count: u32) -> usize {
    if process != 0 && process != -1 {
        crate::fail(crate::ERROR_INVALID_HANDLE);
        return 0;
    }
    let mut required = None;
    if !parameters.is_null() {
        for p in unsafe { std::slice::from_raw_parts(parameters, count as usize) } {
            let r = p.value as *const [usize; 3];
            if p.kind & 0xff != ADDRESS_REQUIREMENTS || r.is_null() || addr != 0 {
                crate::fail(crate::ERROR_INVALID_PARAMETER);
                return 0;
            }
            let [lowest, highest_end, alignment] = unsafe { *r };
            required = Some(Requirements { lowest, highest_end, alignment });
        }
    }
    unsafe { virtual_alloc2(addr, size, kind, protect, required) }
}

/// VirtualAlloc on the table given, whose lock the caller holds: so a caller that first looks
/// for a free range (`find`) reserves it before any other thread can take it.
unsafe fn alloc(t: &mut BTreeMap<usize, Alloc>, addr: usize, size: usize, kind: u32, protect: u32) -> usize {
    let Some(bits) = prot(protect) else {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    };
    if size == 0 || kind & (MEM_COMMIT | MEM_RESERVE) == 0 {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    let inside = if addr != 0 { containing(t, addr).map(|(b, _)| b) } else { None };
    // A commit with no reservation under it reserves too, as on Windows.
    let reserving = kind & MEM_RESERVE != 0 || inside.is_none();
    // No address asked: the lowest free range from 256 MiB up, as Windows gives low addresses
    // first. The game keeps some addresses in fewer than 64 bits (its card addresses are 40
    // bits wide on the console), so this system's own choice near the top of the address
    // space would not do; only when nothing low is free is that choice taken.
    let addr = if addr == 0 && reserving {
        find(t, (size + LINE).next_multiple_of(PAGE), Requirements { lowest: 0x1000_0000, highest_end: 0, alignment: 0 }).unwrap_or(0)
    } else {
        addr
    };
    let (base, from, len) = if reserving {
        if inside.is_some() {
            crate::fail(crate::ERROR_INVALID_ADDRESS);
            return 0;
        }
        let at = addr & !(LINE - 1);
        let len = (addr + size - at).next_multiple_of(PAGE);
        let base = unsafe { reserve(at, len) };
        if base == FAILED {
            crate::fail(crate::ERROR_INVALID_ADDRESS);
            return 0;
        }
        t.insert(base, Alloc { size: len, protect, pages: Pages::reserved(len / PAGE), kind: Kind::Private });
        (base, base, len)
    } else {
        let base = inside.unwrap();
        let from = addr & !(PAGE - 1);
        let len = (addr + size - from).next_multiple_of(PAGE);
        if from + len > base + t[&base].size {
            crate::fail(crate::ERROR_INVALID_ADDRESS);
            return 0;
        }
        (base, from, len)
    };
    if kind & MEM_COMMIT != 0 {
        if unsafe { mprotect(from as *mut c_void, len, bits) } != 0 {
            crate::fail(crate::ERROR_INVALID_ADDRESS);
            return 0;
        }
        let a = t.get_mut(&base).unwrap();
        a.pages.fill((from - base) / PAGE..(from - base + len) / PAGE, protect);
    }
    from
}

/// VirtualFree: a release of a whole allocation, a decommit of pages, and the two placeholder
/// forms (a placeholder cut in pieces, pieces joined into one: `placeholder_free`), which the
/// game uses on the placeholders it reserves.
#[no_mangle]
pub unsafe extern "win64" fn VirtualFree(addr: usize, size: usize, kind: u32) -> i32 {
    if kind == MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER || kind == MEM_RELEASE | MEM_COALESCE_PLACEHOLDERS {
        return unsafe { placeholder_free(addr, size, kind) } as i32;
    }
    let mut t = TABLE.lock().unwrap();
    let Some(base) = containing(&t, addr).map(|(b, _)| b) else {
        crate::fail(crate::ERROR_INVALID_ADDRESS);
        return 0;
    };
    match kind {
        MEM_RELEASE if addr == base && size == 0 => {
            let a = t.remove(&base).unwrap();
            unsafe { munmap(base as *mut c_void, a.size) };
            released(base, a.size);
            1
        }
        MEM_DECOMMIT => {
            let a = t.get_mut(&base).unwrap();
            let from = addr & !(PAGE - 1);
            // Size 0 at the base: the whole allocation.
            let len = if size == 0 && addr == base { a.size } else { (addr + size - from).next_multiple_of(PAGE) };
            if size == 0 && addr != base || from + len > base + a.size {
                crate::fail(crate::ERROR_INVALID_PARAMETER);
                return 0;
            }
            // Mapped again in place: the pages go back to the system and read zero at the next commit.
            unsafe { mmap(from as *mut c_void, len, 0, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE | MAP_FIXED, -1, 0) };
            a.pages.fill((from - base) / PAGE..(from - base + len) / PAGE, 0);
            1
        }
        _ => {
            crate::fail(crate::ERROR_INVALID_PARAMETER);
            0
        }
    }
}

#[no_mangle]
pub unsafe extern "win64" fn VirtualProtect(addr: usize, size: usize, protect: u32, old: *mut u32) -> i32 {
    let Some(bits) = prot(protect) else {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    };
    let mut t = TABLE.lock().unwrap();
    let Some(base) = containing(&t, addr).map(|(b, _)| b) else {
        crate::fail(crate::ERROR_INVALID_ADDRESS);
        return 0;
    };
    let a = t.get_mut(&base).unwrap();
    let from = addr & !(PAGE - 1);
    let len = (addr + size - from).next_multiple_of(PAGE).max(PAGE);
    let range = (from - base) / PAGE..((from - base + len) / PAGE).min(a.pages.count);
    if from + len > base + a.size || a.pages.any_reserved(range.clone()) {
        // Past the allocation, or a page that is only reserved.
        crate::fail(crate::ERROR_INVALID_ADDRESS);
        return 0;
    }
    if unsafe { mprotect(from as *mut c_void, len, bits) } != 0 {
        crate::fail(crate::ERROR_ACCESS_DENIED);
        return 0;
    }
    if !old.is_null() {
        unsafe { *old = a.pages.at(range.start) };
    }
    a.pages.fill(range, protect);
    1
}

/// Where an allocation may sit (MEM_ADDRESS_REQUIREMENTS): bounds (0: none) and an alignment
/// (0: the 64 KiB line).
#[derive(Clone, Copy, Default, Debug)]
pub struct Requirements {
    pub lowest: usize,
    pub highest_end: usize,
    pub alignment: usize,
}

/// A free range of `size` bytes within the requirements: the lowest that fits, among the gaps
/// between this system's mappings and ours.
fn find(t: &BTreeMap<usize, Alloc>, size: usize, r: Requirements) -> Option<usize> {
    let align = if r.alignment == 0 { LINE } else { r.alignment };
    let (lowest, highest) = (r.lowest.max(LINE), if r.highest_end == 0 { USER_END } else { (r.highest_end + 1).min(USER_END) });
    let mut taken: Vec<(usize, usize)> = system_maps().iter().map(|m| (m.0, m.1)).chain(t.iter().map(|(b, a)| (*b, b + a.size))).collect();
    taken.sort();
    let mut at = lowest.next_multiple_of(align);
    for (start, end) in taken {
        if at + size <= start {
            break;
        }
        if end > at {
            at = end.next_multiple_of(align);
        }
    }
    (at + size <= highest).then_some(at)
}

/// VirtualAlloc2 for this process: VirtualAlloc, with placeholders and placement requirements.
/// - MEM_RESERVE | MEM_RESERVE_PLACEHOLDER: the reservation is a placeholder.
/// - MEM_RESERVE (| MEM_COMMIT) | MEM_REPLACE_PLACEHOLDER: private memory in a placeholder's exact place.
/// - `requirements` with no address: the lowest free range that meets them.
pub unsafe fn virtual_alloc2(addr: usize, size: usize, kind: u32, protect: u32, requirements: Option<Requirements>) -> usize {
    // One hold of the table's lock from the search to the reservation: two threads asking at
    // once are never given the same free range.
    let mut t = TABLE.lock().unwrap();
    if kind & MEM_REPLACE_PLACEHOLDER != 0 && kind & MEM_RESERVE != 0 {
        match t.get_mut(&addr) {
            Some(a) if a.kind == Kind::Placeholder && a.size == size => {
                a.kind = Kind::Private;
                a.protect = protect;
            }
            _ => {
                crate::fail(crate::ERROR_INVALID_ADDRESS);
                return 0;
            }
        }
        return if kind & MEM_COMMIT != 0 { unsafe { alloc(&mut t, addr, size, MEM_COMMIT, protect) } } else { addr };
    }
    let at = match (addr, requirements) {
        (0, Some(r)) => match find(&t, size.next_multiple_of(PAGE), r) {
            Some(at) => at,
            None => {
                crate::fail(8); // not enough address space within the bounds
                return 0;
            }
        },
        _ => addr,
    };
    let got = unsafe { alloc(&mut t, at, size, kind & (MEM_COMMIT | MEM_RESERVE), if kind & MEM_RESERVE_PLACEHOLDER != 0 { PAGE_NOACCESS } else { protect }) };
    if got != 0 && kind & MEM_RESERVE_PLACEHOLDER != 0 {
        t.get_mut(&got).unwrap().kind = Kind::Placeholder;
    }
    got
}

/// VirtualFree's two placeholder forms. MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER: `[addr, addr +
/// size)` is cut out of the placeholder holding it, which becomes up to three. MEM_RELEASE |
/// MEM_COALESCE_PLACEHOLDERS: the placeholders that exactly fill the range become one.
pub unsafe fn placeholder_free(addr: usize, size: usize, kind: u32) -> bool {
    let mut t = TABLE.lock().unwrap();
    let whole = |a: &Alloc| a.kind == Kind::Placeholder;
    let made = |size: usize| Alloc { size, protect: PAGE_NOACCESS, pages: Pages::reserved(size / PAGE), kind: Kind::Placeholder };
    let ok = if kind == MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER {
        match containing(&t, addr).map(|(b, a)| (b, a.size, whole(a))) {
            Some((base, len, true)) if size != 0 && addr % PAGE == 0 && size % PAGE == 0 && addr + size <= base + len && (addr, size) != (base, len) => {
                t.remove(&base);
                for (b, n) in [(base, addr - base), (addr, size), (addr + size, base + len - addr - size)] {
                    if n != 0 {
                        t.insert(b, made(n));
                    }
                }
                true
            }
            _ => false,
        }
    } else if kind == MEM_RELEASE | MEM_COALESCE_PLACEHOLDERS {
        let parts: Vec<(usize, usize)> = t.range(addr..addr + size).map(|(b, a)| (*b, a.size)).collect();
        let exact = parts.first().is_some_and(|p| p.0 == addr) && parts.windows(2).all(|w| w[0].0 + w[0].1 == w[1].0) && parts.last().is_some_and(|p| p.0 + p.1 == addr + size);
        if exact && parts.len() > 1 && parts.iter().all(|p| whole(&t[&p.0])) {
            for p in &parts {
                t.remove(&p.0);
            }
            t.insert(addr, made(size));
            true
        } else {
            false
        }
    } else {
        false
    };
    if !ok {
        crate::fail(crate::ERROR_INVALID_ADDRESS);
    }
    ok
}

/// A section's bytes shown at an address. `replace`: `at` is a placeholder of exactly `len`
/// bytes and the view takes its place; else `at` 0 is anywhere and any other must be free.
/// The view's address, or 0.
pub unsafe fn map_view(fd: i32, offset: u64, len: usize, at: usize, protect: u32, replace: bool) -> usize {
    const MAP_SHARED: i32 = 1;
    let Some(bits) = prot(protect) else {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    };
    let mut t = TABLE.lock().unwrap();
    let base = if replace {
        if !t.get(&at).is_some_and(|a| a.kind == Kind::Placeholder && a.size == len) {
            crate::fail(crate::ERROR_INVALID_ADDRESS);
            return 0;
        }
        at
    } else if at == 0 {
        match find(&t, len, Requirements::default()) {
            Some(b) => b,
            None => {
                crate::fail(8);
                return 0;
            }
        }
    } else {
        at
    };
    let flags = MAP_SHARED | if replace { MAP_FIXED } else { MAP_FIXED_NOREPLACE };
    let p = unsafe { mmap(base as *mut c_void, len, bits, flags, fd, offset as i64) } as usize;
    if p != base {
        if p != FAILED {
            unsafe { munmap(p as *mut c_void, len) };
        }
        crate::fail(crate::ERROR_INVALID_ADDRESS);
        return 0;
    }
    t.insert(base, Alloc { size: len, protect, pages: Pages::all(len / PAGE, protect), kind: Kind::View });
    base
}

thread_local! {
    /// The ranges this thread released last with VirtualFree, one right after another, as one
    /// range: (start, end); (0, 0): none, or already taken by `held_for_mapping`.
    static RELEASED: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

/// A release by this thread, noted for `held_for_mapping`: a range released right after the
/// one before it (a caller freeing a range piece by piece) makes one range with it.
fn released(base: usize, size: usize) {
    RELEASED.with(|r| {
        let (start, end) = r.get();
        r.set(if base == end && start != 0 { (start, base + size) } else { (base, base + size) });
    });
}

/// A range for a mapping that someone else makes: the card's driver, asked to map the card's
/// memory at an address (Vulkan's placed mappings). `len` bytes (whole pages) within `r` are
/// reserved; in the table the range reads as a view (mapped, committed, readable and
/// writable), which it is once the caller has mapped over it. The caller maps at once, and
/// ends with `unmap_view` (after putting a reservation of its own kind back over the range, or
/// with the mapping still there: either way the range is unmapped whole). The range's
/// address, or 0.
///
/// Which range. On Windows a driver that maps a heap asks the system for any address, and the
/// runtime's memory crate, which needs the heap at an address of its own, frees that place
/// just before it makes the heap and reserves every other free range of the heap's size
/// around the call (its fence). Linux has this function instead of that guess, so the place
/// is taken where the caller left it:
/// - first, the start of the range the calling thread released last with VirtualFree (pieces
///   released one right after another count as one range), when `len` bytes fit in it, it is
///   within `r` and it is still free. That is the place the memory crate has just freed for
///   the heap; it is taken once, and a later call does not see it again.
/// - else the lowest free range within `r` that fits, from 256 MiB up as `VirtualAlloc` gives
///   any address, and below that only when nothing above is free. Under a fence that is the
///   hole left in it; with no fence it is where Windows too puts an allocation first: low.
pub unsafe fn held_for_mapping(len: usize, r: Requirements) -> usize {
    let mut t = TABLE.lock().unwrap();
    let align = if r.alignment == 0 { LINE } else { r.alignment };
    let (start, end) = RELEASED.with(|x| x.get());
    let fits = start != 0 && start + len <= end && start % align == 0 && start >= r.lowest && (r.highest_end == 0 || start + len - 1 <= r.highest_end);
    let at = if fits && unsafe { reserve(start, len) } == start {
        RELEASED.with(|x| x.set((0, 0)));
        start
    } else {
        let Some(at) = find(&t, len, Requirements { lowest: r.lowest.max(0x1000_0000), ..r }).or_else(|| find(&t, len, r)) else {
            crate::fail(8); // not enough address space within the bounds
            return 0;
        };
        if unsafe { reserve(at, len) } != at {
            crate::fail(crate::ERROR_INVALID_ADDRESS);
            return 0;
        }
        at
    };
    const PAGE_READWRITE: u32 = 4;
    t.insert(at, Alloc { size: len, protect: PAGE_READWRITE, pages: Pages::all(len / PAGE, PAGE_READWRITE), kind: Kind::View });
    at
}

/// The allocation that starts at `base`: its size; None when no allocation of ours starts
/// there (Windows' own question is VirtualQuery's AllocationBase and a walk of its regions).
pub fn allocation_size(base: usize) -> Option<usize> {
    TABLE.lock().unwrap().get(&base).map(|a| a.size)
}

/// A view unmapped. `preserve`: its range becomes a placeholder again; else it is free.
pub unsafe fn unmap_view(at: usize, preserve: bool) -> bool {
    let mut t = TABLE.lock().unwrap();
    let Some(len) = t.get(&at).filter(|a| a.kind == Kind::View).map(|a| a.size) else {
        crate::fail(crate::ERROR_INVALID_ADDRESS);
        return false;
    };
    if preserve {
        unsafe { mmap(at as *mut c_void, len, 0, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE | MAP_FIXED, -1, 0) };
        t.insert(at, Alloc { size: len, protect: PAGE_NOACCESS, pages: Pages::reserved(len / PAGE), kind: Kind::Placeholder });
    } else {
        unsafe { munmap(at as *mut c_void, len) };
        t.remove(&at);
    }
    true
}

/// MEMORY_BASIC_INFORMATION.
#[repr(C)]
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Info {
    pub base: usize,
    pub alloc_base: usize,
    pub alloc_protect: u32,
    pub partition: u16,
    pub size: usize,
    pub state: u32,
    pub protect: u32,
    pub kind: u32,
}

/// This system's own mappings (the program, its libraries, its stacks): (start, end, protection
/// as Windows says it), in address order.
fn system_maps() -> Vec<(usize, usize, u32)> {
    let text = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let mut f = l.split_ascii_whitespace();
            let (a, b) = f.next()?.split_once('-')?;
            let p = f.next()?.as_bytes();
            let protect = match (p[0] == b'r', p[1] == b'w', p[2] == b'x') {
                (_, true, true) => 0x40,
                (_, false, true) => 0x20,
                (_, true, false) => 0x04,
                (true, false, false) => 0x02,
                _ => PAGE_NOACCESS,
            };
            Some((usize::from_str_radix(a, 16).ok()?, usize::from_str_radix(b, 16).ok()?, protect))
        })
        .collect()
}

#[no_mangle]
pub unsafe extern "win64" fn VirtualQuery(addr: usize, info: *mut Info, len: usize) -> usize {
    if info.is_null() || len < std::mem::size_of::<Info>() {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    let page = addr & !(PAGE - 1);
    let t = TABLE.lock().unwrap();
    let out = if let Some((base, a)) = containing(&t, page) {
        // The run of pages in one state and protection, from the asked page on.
        let i = (page - base) / PAGE;
        let n = a.pages.run(i);
        let committed = a.pages.at(i) != 0;
        Info { base: page, alloc_base: base, alloc_protect: a.protect, partition: 0, size: n * PAGE, state: if committed { MEM_COMMIT } else { MEM_RESERVE }, protect: a.pages.at(i), kind: if a.kind == Kind::View { MEM_MAPPED } else { MEM_PRIVATE } }
    } else {
        let maps = system_maps();
        let ours_after = t.range(page..).next().map(|(b, _)| *b);
        match maps.iter().find(|m| m.0 <= page && page < m.1) {
            // The program's own memory: committed, as an image's is.
            Some(&(start, end, protect)) => Info { base: page, alloc_base: start, alloc_protect: protect, partition: 0, size: end - page, state: MEM_COMMIT, protect, kind: MEM_IMAGE },
            // Free up to whatever comes next, ours or the system's, or the end of what a
            // program may allocate: a caller that reserves a whole free range (the memory
            // crate's fence) is given one Linux can reserve.
            None => {
                let next = maps.iter().map(|m| m.0).filter(|&s| s > page).min().into_iter().chain(ours_after).min().unwrap_or(USER_END).min(USER_END.max(page + PAGE));
                Info { base: page, alloc_base: 0, alloc_protect: 0, partition: 0, size: next.saturating_sub(page).max(PAGE), state: MEM_FREE, protect: PAGE_NOACCESS, kind: 0 }
            }
        }
    };
    unsafe { *info = out };
    std::mem::size_of::<Info>()
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn ask(at: usize) -> Info {
        let mut i = Info::default();
        assert_eq!(unsafe { VirtualQuery(at, &mut i, std::mem::size_of::<Info>()) }, 48);
        i
    }

    #[test]
    fn virtual_alloc2_under_its_windows_name_places_by_the_requirements_it_is_handed() {
        use crate::process::GetLastError;
        unsafe {
            // As the runtime's audio asks for a block: within bounds, on a 4 MiB alignment.
            let mut req = [0x5400_1000_0000usize, 0x5400_1fff_ffff, 0x40_0000];
            let p = [ExtendedParameter { kind: 1, value: req.as_mut_ptr() as u64 }];
            let at = VirtualAlloc2(-1, 0, 0x3000, MEM_RESERVE | MEM_COMMIT, 0x04, p.as_ptr(), 1);
            assert!(at >= 0x5400_1000_0000 && at + 0x3000 <= 0x5400_2000_0000 && at % 0x40_0000 == 0, "placed at {at:#x}");
            *(at as *mut u8) = 1;
            // Refused, each with its error: requirements with an address, a parameter of
            // another type, another process.
            assert_eq!((VirtualAlloc2(-1, at + 0x40_0000, 0x1000, MEM_RESERVE, 0x04, p.as_ptr(), 1), GetLastError()), (0, crate::ERROR_INVALID_PARAMETER));
            let node = [ExtendedParameter { kind: 2, value: 0 }];
            assert_eq!((VirtualAlloc2(-1, 0, 0x1000, MEM_RESERVE, 0x04, node.as_ptr(), 1), GetLastError()), (0, crate::ERROR_INVALID_PARAMETER));
            assert_eq!((VirtualAlloc2(0x44, 0, 0x1000, MEM_RESERVE, 0x04, std::ptr::null(), 0), GetLastError()), (0, crate::ERROR_INVALID_HANDLE));
            // No parameter: VirtualAlloc.
            let plain = VirtualAlloc2(0, 0, 0x1000, MEM_RESERVE | MEM_COMMIT, 0x04, std::ptr::null(), 0);
            assert!(plain != 0 && plain % LINE == 0);
            assert_eq!((VirtualFree(at, 0, MEM_RELEASE), VirtualFree(plain, 0, MEM_RELEASE)), (1, 1));
        }
    }

    #[test]
    fn memory_is_reserved_committed_protected_and_asked_as_on_windows() {
        unsafe {
            assert_eq!(std::mem::size_of::<Info>(), 48);
            // A reservation anywhere sits on the 64 KiB line, low in the address space as
            // Windows' are, and reads as reserved.
            let r = VirtualAlloc(0, 0x30000, MEM_RESERVE, 0x04);
            assert!(r != 0 && r % LINE == 0 && (0x1000_0000..1 << 40).contains(&r), "at {r:#x}");
            let i = ask(r + 0x1234);
            assert_eq!((i.base, i.alloc_base, i.size, i.state, i.kind), (r + 0x1000, r, 0x2f000, MEM_RESERVE, MEM_PRIVATE));
            // A commit inside it: those pages only, zeroed and writable.
            assert_eq!(VirtualAlloc(r + 0x10000, 0x2000, MEM_COMMIT, 0x04), r + 0x10000);
            let p = (r + 0x10000) as *mut u8;
            assert_eq!(*p, 0);
            *p = 7;
            let i = ask(r + 0x10000);
            assert_eq!((i.size, i.state, i.protect, i.alloc_protect), (0x2000, MEM_COMMIT, 0x04, 0x04));
            assert_eq!(ask(r).size, 0x10000, "the reserved run before the committed pages");
            // Protection: the old one comes back; a page only reserved is refused.
            let mut old = 0;
            assert_eq!(VirtualProtect(r + 0x10000, 0x1000, 0x02, &mut old), 1);
            assert_eq!(old, 0x04);
            assert_eq!((ask(r + 0x10000).size, ask(r + 0x10000).protect, ask(r + 0x11000).protect), (0x1000, 0x02, 0x04));
            assert_eq!(VirtualProtect(r, 0x1000, 0x04, &mut old), 0);
            assert_eq!(crate::process::GetLastError(), crate::ERROR_INVALID_ADDRESS);
            // A decommit gives the pages back: reserved again, zero at the next commit.
            assert_eq!(VirtualFree(r + 0x10000, 0x2000, MEM_DECOMMIT), 1);
            assert_eq!(ask(r + 0x10000).state, MEM_RESERVE);
            assert_eq!(VirtualAlloc(r + 0x10000, 0x1000, MEM_COMMIT, 0x04), r + 0x10000);
            assert_eq!(*p, 0);
            // A reservation at a taken address is refused.
            assert_eq!(VirtualAlloc(r, 0x1000, MEM_RESERVE, 0x04), 0);
            assert_eq!(VirtualFree(r, 0, MEM_RELEASE), 1);
            // A placement at a chosen address (one far from where this system puts its own
            // mappings, so no other thread's allocation lands there meanwhile): free before,
            // there after, on the 64 KiB line under the address asked, free again once released.
            let at = 0x5123_4567_0000usize;
            assert_eq!(ask(at).state, MEM_FREE);
            assert_eq!(VirtualAlloc(at + 0x234, 0x30000, MEM_RESERVE | MEM_COMMIT, 0x40), at);
            assert_eq!((ask(at).state, ask(at).protect, ask(at).size, ask(at).alloc_base), (MEM_COMMIT, 0x40, 0x31000, at));
            assert_eq!(VirtualFree(at, 0, MEM_RELEASE), 1);
            assert_eq!(ask(at).state, MEM_FREE);
            // The program's own code reads as committed and executable, not as free.
            let me = ask(memory_is_reserved_committed_protected_and_asked_as_on_windows as *const () as usize);
            assert_eq!((me.state, me.kind), (MEM_COMMIT, MEM_IMAGE));
            assert!(me.protect == 0x20 || me.protect == 0x40);
            assert_eq!(VirtualAlloc(0, 0x1000, MEM_COMMIT, 0x33), 0, "no such protection");
        }
    }

    #[test]
    fn a_reservation_of_terabytes_keeps_no_list_and_a_range_is_held_for_anothers_mapping() {
        unsafe {
            // As the memory crate's fence reserves a free range: 16 TiB, only reserved, read as
            // one reserved run, released whole. (A list of its pages would be 16 GiB.)
            let (at, len) = (0x5700_0000_0000usize, 16usize << 40);
            assert_eq!(VirtualAlloc(at, len, MEM_RESERVE, PAGE_NOACCESS), at);
            let i = ask(at + (8 << 40));
            assert_eq!((i.alloc_base, i.size, i.state), (at, 8 << 40, MEM_RESERVE));
            assert_eq!(VirtualProtect(at, PAGE, 0x04, std::ptr::null_mut()), 0, "a page only reserved");
            assert_eq!(allocation_size(at), Some(len));
            assert_eq!(VirtualFree(at, 0, MEM_RELEASE), 1);
            assert_eq!((ask(at).state, allocation_size(at)), (MEM_FREE, None));

            // A range held for a mapping made by someone else: the lowest free range of the
            // bounds that fits exactly, so with the range before it taken it is the next one.
            let window = Requirements { lowest: 0x5701_0000_0000, highest_end: 0x5701_0fff_ffff, alignment: 0 };
            assert_eq!(VirtualAlloc(window.lowest, 4 * LINE, MEM_RESERVE, PAGE_NOACCESS), window.lowest);
            let held = held_for_mapping(2 * LINE, window);
            assert_eq!(held, window.lowest + 4 * LINE);
            let i = ask(held);
            assert_eq!((i.alloc_base, i.size, i.state, i.kind, i.protect), (held, 2 * LINE, MEM_COMMIT, MEM_MAPPED, 0x04));
            // What stands in for the other's mapping here: plain memory put over the range.
            assert_eq!(mmap(held as *mut c_void, 2 * LINE, 3, MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED, -1, 0) as usize, held);
            *(held as *mut u64) = 9;
            assert!(unmap_view(held, false));
            assert_eq!(ask(held).state, MEM_FREE);
            // No room within the bounds: refused, error 8.
            assert_eq!((held_for_mapping(1 << 30, window), crate::process::GetLastError()), (0, 8));
            assert_eq!(VirtualFree(window.lowest, 0, MEM_RELEASE), 1);

            // The last free range of the address space ends where Windows says a program's
            // space ends, and can be reserved whole, as the fence reserves it.
            let mut si = [0u8; 48];
            crate::system::GetNativeSystemInfo(&mut si);
            let top = usize::from_le_bytes(si[16..24].try_into().unwrap());
            let last = ask(top - LINE);
            if last.state == MEM_FREE {
                assert_eq!(last.base + last.size, top + 1, "free space ends with the application's addresses");
                let from = ask(top - (1 << 30));
                if from.state == MEM_FREE && from.base + from.size == top + 1 {
                    let lo = from.base.next_multiple_of(LINE);
                    assert_eq!(VirtualAlloc(lo, top + 1 - lo, MEM_RESERVE, PAGE_NOACCESS), lo, "the top of the address space is reserved whole");
                    assert_eq!(VirtualFree(lo, 0, MEM_RELEASE), 1);
                }
            }

            // The place this thread has just released comes before the lowest: here three
            // pieces released one after another, with a free sliver before them that is lower
            // (as the memory crate's pool has one before it). Taken once: the next call is
            // given the lowest range again.
            let wide = Requirements { lowest: 0x5701_0000_0000, highest_end: 0x5701_ffff_ffff, alignment: 0 };
            let place = wide.lowest + 16 * LINE;
            for i in 0..3 {
                assert_eq!(VirtualAlloc(place + i * 2 * LINE, 2 * LINE, MEM_RESERVE, PAGE_NOACCESS), place + i * 2 * LINE);
            }
            for i in 0..3 {
                assert_eq!(VirtualFree(place + i * 2 * LINE, 0, MEM_RELEASE), 1);
            }
            let (first, second) = (held_for_mapping(6 * LINE, wide), held_for_mapping(6 * LINE, wide));
            assert_eq!((first, second), (place, wide.lowest));
            assert!(unmap_view(first, false) && unmap_view(second, false));
            // A release that the range asked for does not fit in is no place for it.
            assert_eq!(VirtualAlloc(place, LINE, MEM_RESERVE, PAGE_NOACCESS), place);
            assert_eq!(VirtualFree(place, 0, MEM_RELEASE), 1);
            let lowest = held_for_mapping(2 * LINE, wide);
            assert_eq!(lowest, wide.lowest);
            assert!(unmap_view(lowest, false));
        }
    }

    #[test]
    fn threads_asking_at_once_within_one_window_get_ranges_of_their_own() {
        // Eight threads each ask sixteen ranges in the same window: every ask is answered, and
        // no two answers are the same range (the search and the reservation are one step).
        let window = Requirements { lowest: 0x5210_0000_0000, highest_end: 0x5210_3fff_ffff, alignment: 0 };
        let threads: Vec<_> = (0..8).map(|_| std::thread::spawn(move || (0..16).map(|_| unsafe { virtual_alloc2(0, LINE, MEM_RESERVE, PAGE_NOACCESS, Some(window)) }).collect::<Vec<usize>>())).collect();
        let mut got: Vec<usize> = threads.into_iter().flat_map(|t| t.join().unwrap()).collect();
        assert!(got.iter().all(|&a| a >= window.lowest && a + LINE <= window.highest_end + 1 && a % LINE == 0), "{got:x?}");
        got.sort();
        got.dedup();
        assert_eq!(got.len(), 8 * 16);
        for a in got {
            assert_eq!(unsafe { VirtualFree(a, 0, MEM_RELEASE) }, 1);
        }
    }

    #[test]
    fn placeholders_are_cut_joined_and_replaced_by_views_of_a_section() {
        extern "C" {
            fn memfd_create(name: *const u8, flags: u32) -> i32;
            fn ftruncate(fd: i32, len: i64) -> i32;
            fn close(fd: i32) -> i32;
        }
        unsafe {
            // A placement below 4 GiB, as the game's 32-bit-addressed regions need.
            let low = virtual_alloc2(0, 0x20000, MEM_RESERVE | MEM_COMMIT, 0x04, Some(Requirements { lowest: 0, highest_end: 0xffff_ffff, alignment: 0 }));
            assert!(low != 0 && low < 1 << 32 && low % LINE == 0);
            *(low as *mut u32) = 5;
            // A placeholder of 4 lines at a chosen address, cut into [1][2][1].
            let at = 0x5222_0000_0000usize;
            assert_eq!(virtual_alloc2(at, 4 * LINE, MEM_RESERVE | MEM_RESERVE_PLACEHOLDER, PAGE_NOACCESS, None), at);
            assert_eq!((ask(at).state, ask(at).size), (MEM_RESERVE, 4 * LINE));
            assert!(placeholder_free(at + LINE, 2 * LINE, MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER));
            assert_eq!((ask(at).size, ask(at + LINE).alloc_base, ask(at + LINE).size, ask(at + 3 * LINE).alloc_base), (LINE, at + LINE, 2 * LINE, at + 3 * LINE));
            assert!(!placeholder_free(at + LINE, LINE / 2 + 1, MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER), "off the page line");
            // A section of 2 lines seen twice: in the middle placeholder and anywhere.
            let fd = memfd_create(c"win-test-section".as_ptr() as _, 0);
            assert!(fd >= 0 && ftruncate(fd, 2 * LINE as i64) == 0);
            assert_eq!(map_view(fd, 0, LINE, at + LINE, 0x04, true), 0, "a view must fill its placeholder exactly");
            assert_eq!(map_view(fd, 0, 2 * LINE, at + LINE, 0x04, true), at + LINE);
            let other = map_view(fd, LINE as u64, LINE, 0, 0x04, false);
            assert!(other != 0 && other % LINE == 0);
            *((at + 2 * LINE + 8) as *mut u64) = 0xfeed;
            assert_eq!(*((other + 8) as *const u64), 0xfeed, "two views of one section show the same bytes");
            let v = ask(at + LINE);
            assert_eq!((v.state, v.kind, v.protect, v.size), (MEM_COMMIT, MEM_MAPPED, 0x04, 2 * LINE));
            // Unmapped with its place kept, the range is a placeholder again; the three join into one.
            assert!(unmap_view(at + LINE, true));
            assert_eq!(ask(at + LINE).state, MEM_RESERVE);
            assert!(placeholder_free(at, 4 * LINE, MEM_RELEASE | MEM_COALESCE_PLACEHOLDERS));
            assert_eq!((ask(at).size, ask(at + 3 * LINE).alloc_base), (4 * LINE, at));
            // Private memory in a placeholder's exact place.
            assert_eq!(virtual_alloc2(at, 2 * LINE, MEM_RESERVE | MEM_COMMIT | MEM_REPLACE_PLACEHOLDER, 0x04, None), 0, "not the placeholder's own size");
            assert_eq!(virtual_alloc2(at, 4 * LINE, MEM_RESERVE | MEM_COMMIT | MEM_REPLACE_PLACEHOLDER, 0x04, None), at);
            *(at as *mut u8) = 1;
            assert_eq!((ask(at).state, ask(at).kind), (MEM_COMMIT, MEM_PRIVATE));
            assert!(unmap_view(other, false) && !unmap_view(other, false));
            assert_eq!((VirtualFree(at, 0, MEM_RELEASE), VirtualFree(low, 0, MEM_RELEASE), close(fd)), (1, 1, 0));
        }
    }
}
