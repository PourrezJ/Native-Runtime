//! Virtual memory as Windows gives it: reserved or committed, on the 64 KiB line, with a
//! protection per page, and askable (`VirtualQuery`). Kept in a table of our own over `mmap`:
//! Linux has no word for "reserved" and does not remember an allocation's base.
//!
//! Every page that holds bytes is a page of a memory file, so that it can be given to the card
//! by file (a dma-buf made of the file's pages: the Radeon driver takes no shared or partly
//! reserved mapping by its address). Private memory lives in one memory file of the process
//! (the arena): an allocation is plain reserved address space until its first commit, and from
//! then on a shared mapping of its own range of the arena (`back`), each page's protection
//! being its state (none: reserved). A section's view is a mapping of the section's own file.
//! `lend` gives the file and offset behind an allocation, and while it is lent no page of it is
//! dropped from the file: a decommit there writes zeros over the pages instead of giving them
//! back (the card holds those very pages, and a page dropped would be replaced under the
//! processor's mapping by a new one the card never sees). Elsewhere a decommit and a release
//! give the pages back (a hole punched in the file), and a page committed again reads zero.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::sync::{Arc, Mutex};

extern "C" {
    fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> i32;
    fn mprotect(addr: *mut c_void, len: usize, prot: i32) -> i32;
    fn memfd_create(name: *const u8, flags: u32) -> i32;
    fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    fn fallocate(fd: i32, mode: i32, offset: i64, len: i64) -> i32;
    fn ioctl(fd: i32, request: u64, ...) -> i32;
}
/// memfd_create: closed at exec; seals may be added (udmabuf asks F_SEAL_SHRINK).
pub(crate) const MFD_CLOEXEC: u32 = 1;
pub(crate) const MFD_ALLOW_SEALING: u32 = 2;
const F_ADD_SEALS: i32 = 1033;
const F_SEAL_SHRINK: i32 = 2;
const FALLOC_FL_KEEP_SIZE: i32 = 1;
const FALLOC_FL_PUNCH_HOLE: i32 = 2;
const MAP_SHARED: i32 = 1;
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
    /// The memory file the allocation's pages are pages of: the arena's range for private
    /// memory once committed (`back`), the section's file for a view; none for a reservation
    /// never committed, a placeholder, or a range held for the card's own mapping.
    backing: Option<Backing>,
}

/// A memory file and where in it an allocation's first byte is.
#[derive(Clone)]
struct Backing {
    file: Arc<File>,
    offset: u64,
}

/// A memory file sealed against shrinking (udmabuf takes no other), `len` bytes long: no page
/// of it exists until it is touched. The reason when there is none.
pub(crate) fn memory_file(name: &std::ffi::CStr, len: u64) -> Result<File, String> {
    use std::os::fd::{AsRawFd, FromRawFd};
    let fd = unsafe { memfd_create(name.as_ptr() as _, MFD_CLOEXEC | MFD_ALLOW_SEALING) };
    if fd < 0 {
        return Err(format!("memfd_create: {}", std::io::Error::last_os_error()));
    }
    let file = unsafe { File::from_raw_fd(fd) };
    file.set_len(len).map_err(|e| format!("a memory file of {len:#x} bytes: {e}"))?;
    if unsafe { fcntl(file.as_raw_fd(), F_ADD_SEALS, F_SEAL_SHRINK) } != 0 {
        return Err(format!("a memory file sealed against shrinking: {}", std::io::Error::last_os_error()));
    }
    Ok(file)
}

/// The memory file private memory lives in: one for the process, as long as the address space
/// and grown should more be needed (a range of it is never used twice: a range released is a
/// hole, and the next allocation takes the next range).
struct Arena {
    file: Arc<File>,
    len: u64,
    next: u64,
}
static ARENA: Mutex<Option<Result<Arena, String>>> = Mutex::new(None);

/// A range of `size` bytes of the arena: its file and offset. The reason when there is no
/// arena (said once, loudly, when that is first found: private memory then stays anonymous,
/// and `lend` refuses it with that reason).
fn arena_range(size: usize) -> Result<(Arc<File>, u64), String> {
    let mut g = ARENA.lock().unwrap_or_else(|e| e.into_inner());
    let a = g.get_or_insert_with(|| {
        let made = memory_file(c"win-private", 1 << 40).map(|f| Arena { file: Arc::new(f), len: 1 << 40, next: 0 });
        if let Err(e) = &made {
            eprintln!("win: no memory file for private memory ({e}): private memory is anonymous, and no allocation can be given to the card by file");
        }
        made
    });
    let a = a.as_mut().map_err(|e| e.clone())?;
    let (at, end) = (a.next, a.next + size.next_multiple_of(LINE) as u64);
    if end > a.len {
        let len = end.max(a.len * 2);
        a.file.set_len(len).map_err(|e| format!("the private memory file grown to {len:#x} bytes: {e}"))?;
        a.len = len;
    }
    a.next = end;
    Ok((a.file.clone(), at))
}

/// The arena's ranges lent (`lend`): first byte, (bytes, how many leases). No page of them is
/// dropped from the file while they are.
static LENT: Mutex<BTreeMap<u64, (u64, u32)>> = Mutex::new(BTreeMap::new());

/// Whether any of the arena's `[at, at + len)` is lent.
fn lent(at: u64, len: u64) -> bool {
    // The ranges are disjoint (each an allocation's): the last one starting before the end is
    // the only one that can reach in.
    LENT.lock().unwrap_or_else(|e| e.into_inner()).range(..at + len).next_back().is_some_and(|(s, (n, _))| s + n > at)
}

/// The bytes lent now, in all.
pub fn lent_bytes() -> u64 {
    LENT.lock().unwrap_or_else(|e| e.into_inner()).values().map(|v| v.0).sum()
}

/// A private allocation's pages made pages of the arena: at its first commit, while nothing in
/// it is committed (so nothing is there to keep), the whole range is mapped shared over a range
/// of the arena, every page reserved. True when the allocation has a file behind it (already, or
/// now); false, with the reason said, when the arena gave none or the mapping failed.
unsafe fn back(a: &mut Alloc, base: usize) -> bool {
    use std::os::fd::AsRawFd;
    if a.backing.is_some() {
        return true;
    }
    if a.kind != Kind::Private || a.pages.any_committed() {
        return false;
    }
    let Ok((file, offset)) = arena_range(a.size) else { return false };
    let p = unsafe { mmap(base as *mut c_void, a.size, 0, MAP_SHARED | MAP_FIXED, file.as_raw_fd(), offset as i64) } as usize;
    if p != base {
        eprintln!("win: the private allocation at {base:#x} ({:#x} bytes) could not be put in the memory file: {}", a.size, std::io::Error::last_os_error());
        return false;
    }
    a.backing = Some(Backing { file, offset });
    true
}

/// `len` bytes of `file` from `at` given back to the system (a hole punched): they read zero
/// from then on.
fn punch(file: &File, at: u64, len: u64) {
    use std::os::fd::AsRawFd;
    if unsafe { fallocate(file.as_raw_fd(), FALLOC_FL_PUNCH_HOLE | FALLOC_FL_KEEP_SIZE, at as i64, len as i64) } != 0 {
        eprintln!("win: {len:#x} bytes of a memory file at {at:#x} could not be given back: {}", std::io::Error::last_os_error());
    }
}

/// `len` bytes of `file` from `at` written with zeros, its pages kept.
fn zeroed(file: &File, mut at: u64, len: u64) {
    static ZEROS: [u8; 1 << 16] = [0; 1 << 16];
    let end = at + len;
    while at < end {
        let n = ((end - at) as usize).min(ZEROS.len());
        if let Err(e) = file.write_all_at(&ZEROS[..n], at) {
            eprintln!("win: {len:#x} bytes of a memory file at {at:#x} could not be zeroed: {e}");
            return;
        }
        at += n as u64;
    }
}

/// The file behind an allocation, lent (`lend`): the file, the offset of the allocation's
/// first byte in it, and the allocation's size. While a lease lives no page of the range is
/// dropped from the file (a decommit zeroes them instead).
pub struct Lease {
    file: Arc<File>,
    offset: u64,
    len: u64,
    /// The range is the arena's, counted in `LENT` (a section's pages are never dropped).
    arena: bool,
}

impl std::fmt::Debug for Lease {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Lease {{ fd: {}, offset: {:#x}, len: {:#x} }}", self.fd(), self.offset, self.len)
    }
}

impl Lease {
    pub fn fd(&self) -> i32 {
        use std::os::fd::AsRawFd;
        self.file.as_raw_fd()
    }
    pub fn offset(&self) -> u64 {
        self.offset
    }
    pub fn len(&self) -> u64 {
        self.len
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if self.arena {
            let mut l = LENT.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(e) = l.get_mut(&self.offset) {
                e.1 -= 1;
                if e.1 == 0 {
                    l.remove(&self.offset);
                }
            }
        }
    }
}

/// The memory file behind the allocation that starts at `base`, lent to a caller that gives
/// the pages to someone else by file (the card, as a dma-buf): private memory (put in the
/// arena now when it was never committed) or a section's view. The reason when there is none:
/// no allocation starts there, or it is a range held for the card's own mapping, or private
/// memory the arena could not take.
pub fn lend(base: usize) -> Result<Lease, String> {
    let mut t = TABLE.lock().unwrap();
    let Some(a) = t.get_mut(&base) else {
        return Err(format!("{base:#x} is not the start of an allocation of this process"));
    };
    if !unsafe { back(a, base) } {
        return Err(match a.kind {
            Kind::Private => format!("the private allocation at {base:#x} has no memory file behind it (see the reason said before)"),
            Kind::Placeholder => format!("{base:#x} is a placeholder: no memory is behind it"),
            Kind::View => format!("{base:#x} is a range held for the card's own mapping, not memory of a file"),
        });
    }
    let b = a.backing.clone().unwrap();
    let arena = a.kind == Kind::Private;
    if arena {
        LENT.lock().unwrap_or_else(|e| e.into_inner()).entry(b.offset).or_insert((a.size as u64, 0)).1 += 1;
    }
    Ok(Lease { file: b.file, offset: b.offset, len: a.size as u64, arena })
}

/// The bytes behind `[at, at+out.len())` read through the memory file holding them, whatever
/// the pages' protections (one private allocation or view with a file behind it).
pub fn read_behind(at: usize, out: &mut [u8]) -> Result<(), String> {
    let (file, offset) = behind(at, out.len())?;
    file.read_exact_at(out, offset).map_err(|e| format!("{:#x} bytes at {at:#x} unread from its file: {e}", out.len()))
}

/// `bytes` written behind `[at, at+bytes.len())` through the memory file holding them, whatever
/// the pages' protections.
pub fn write_behind(at: usize, bytes: &[u8]) -> Result<(), String> {
    let (file, offset) = behind(at, bytes.len())?;
    file.write_all_at(bytes, offset).map_err(|e| format!("{:#x} bytes at {at:#x} unwritten to its file: {e}", bytes.len()))
}

fn behind(at: usize, len: usize) -> Result<(Arc<File>, u64), String> {
    let t = TABLE.lock().unwrap();
    let (base, a) = containing(&t, at).ok_or_else(|| format!("{at:#x} is in no allocation"))?;
    let b = a.backing.as_ref().ok_or_else(|| format!("the allocation at {base:#x} has no memory file behind it"))?;
    if at + len > base + a.size {
        return Err(format!("{len:#x} bytes at {at:#x} run past the allocation at {base:#x}"));
    }
    Ok((b.file.clone(), b.offset + (at - base) as u64))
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
    fn any_committed(&self) -> bool {
        self.each.iter().any(|&p| p != 0)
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
        t.insert(base, Alloc { size: len, protect, pages: Pages::reserved(len / PAGE), kind: Kind::Private, backing: None });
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
        let a = t.get_mut(&base).unwrap();
        // From its first commit on, the allocation's pages are the arena's (`back`).
        unsafe { back(a, base) };
        if unsafe { mprotect(from as *mut c_void, len, bits) } != 0 {
            crate::fail(crate::ERROR_INVALID_ADDRESS);
            return 0;
        }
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
            // Private memory's pages go back to the system. (Its range of the arena is never
            // used again: a card still holding pages of it, lent and not yet given back, keeps
            // its own and shows them to no one.)
            if let (Kind::Private, Some(b)) = (a.kind, &a.backing) {
                punch(&b.file, b.offset, a.size as u64);
            }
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
            match (a.kind, &a.backing) {
                // Private memory in the arena: no access, and the pages given back (a hole in
                // the file) so they read zero at the next commit; or, where the range is lent,
                // the pages kept and zeroed, as whoever holds them must go on seeing these.
                (Kind::Private, Some(b)) => unsafe {
                    mprotect(from as *mut c_void, len, 0);
                    let at = b.offset + (from - base) as u64;
                    if lent(at, len as u64) {
                        zeroed(&b.file, at, len as u64);
                    } else {
                        punch(&b.file, at, len as u64);
                    }
                },
                // Mapped again in place: the pages go back to the system and read zero at the next commit.
                _ => unsafe {
                    mmap(from as *mut c_void, len, 0, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE | MAP_FIXED, -1, 0);
                },
            }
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
    let mut at = lowest.next_multiple_of(align);
    // From the lowest place up, past each mapping, ours or the system's, that the range at `at`
    // would meet: the first place that meets none.
    while at.checked_add(size).is_some_and(|end| end <= highest) {
        // Ours do not overlap one another: only the last that starts below the range's end can
        // reach into it.
        if let Some((b, a)) = t.range(..at + size).next_back().filter(|(b, a)| *b + a.size > at) {
            at = (b + a.size).next_multiple_of(align);
            continue;
        }
        match system_map(at, true) {
            Some((start, end, _)) if start < at + size => at = end.next_multiple_of(align),
            _ => return Some(at),
        }
    }
    None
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
    let made = |size: usize| Alloc { size, protect: PAGE_NOACCESS, pages: Pages::reserved(size / PAGE), kind: Kind::Placeholder, backing: None };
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

/// A section's bytes shown at an address: `len` bytes of its memory file `file` from `offset`.
/// `replace`: `at` is a placeholder of exactly `len` bytes and the view takes its place; else
/// `at` 0 is anywhere and any other must be free. The view's address, or 0.
pub unsafe fn map_view(file: &Arc<File>, offset: u64, len: usize, at: usize, protect: u32, replace: bool) -> usize {
    use std::os::fd::AsRawFd;
    let fd = file.as_raw_fd();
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
    t.insert(base, Alloc { size: len, protect, pages: Pages::all(len / PAGE, protect), kind: Kind::View, backing: Some(Backing { file: file.clone(), offset }) });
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
    let align = if r.alignment == 0 { LINE } else { r.alignment };
    // A place asked by this thread (`overlay_next`, `place_next`) for exactly this length.
    let (o, ol, over) = OVERLAY.with(|x| x.replace((0, 0, false)));
    let asked = o != 0 && ol == len && o % align == 0;
    if asked && over {
        OVERLAYS.lock().unwrap().insert(o, len);
        return o;
    }
    let mut t = TABLE.lock().unwrap();
    let (start, end) = RELEASED.with(|x| x.get());
    let fits = start != 0 && start + len <= end && start % align == 0 && start >= r.lowest && (r.highest_end == 0 || start + len - 1 <= r.highest_end);
    let at = if asked && unsafe { reserve(o, len) } == o {
        o
    } else if fits && unsafe { reserve(start, len) } == start {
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
    t.insert(at, Alloc { size: len, protect: PAGE_READWRITE, pages: Pages::all(len / PAGE, PAGE_READWRITE), kind: Kind::View, backing: None });
    at
}

thread_local! {
    /// The overlay this thread asked for its next `held_for_mapping` (`overlay_next`): (start,
    /// length); (0, 0): none.
    static OVERLAY: std::cell::Cell<(usize, usize, bool)> = const { std::cell::Cell::new((0, 0, false)) };
}

/// Card mappings laid over private memory of ours (`overlay_next`): start -> length.
static OVERLAYS: Mutex<BTreeMap<usize, usize>> = Mutex::new(BTreeMap::new());

/// The next `held_for_mapping` of this thread, for exactly `len` bytes, answers `[at, at+len)`:
/// a range inside private memory of ours, whose pages a mapping of the card's memory is to
/// replace for the processor (an overlay). The allocation stays whole in the table, as the
/// game made it, and its file keeps its pages (a lease on them, the card's dma-buf of them, still
/// holds them): only what the processor sees at those addresses changes, from the call that
/// maps there on. When that mapping ends (`unmap_view` of `at`) the file's pages are mapped there
/// again. False, and nothing asked, unless the range lies on the 64 KiB line inside one private
/// allocation whose pages are all committed and backed by its file, and over no other overlay.
pub fn overlay_next(at: usize, len: usize) -> bool {
    // (0 bytes: whatever this thread asked and no mapping took is forgotten.)
    OVERLAY.with(|x| x.set((0, 0, false)));
    if len == 0 || at % LINE != 0 || len % LINE != 0 {
        return false;
    }
    let t = TABLE.lock().unwrap();
    let Some((base, a)) = containing(&t, at) else { return false };
    let first = (at - base) / PAGE;
    let ok = a.kind == Kind::Private && a.backing.is_some() && at + len <= base + a.size && !a.pages.any_reserved(first..first + len / PAGE);
    drop(t);
    if !ok || OVERLAYS.lock().unwrap().range(..at + len).next_back().is_some_and(|(&s, &l)| s + l > at) {
        return false;
    }
    OVERLAY.with(|x| x.set((at, len, true)));
    true
}

/// The next `held_for_mapping` of this thread, for exactly `len` bytes, takes `[at, at+len)` when
/// that range is free then (a caller that has just freed the place it wants a heap at says so,
/// rather than leave it to be found: the memory crate's moves onto the card). Elsewhere, or not
/// free: as `held_for_mapping` chooses. False for a range off the 64 KiB line.
pub fn place_next(at: usize, len: usize) -> bool {
    OVERLAY.with(|x| x.set((0, 0, false)));
    if len == 0 || at % LINE != 0 || len % LINE != 0 {
        return false;
    }
    OVERLAY.with(|x| x.set((at, len, false)));
    true
}

/// Whether `[at, at+len)` meets a card mapping laid over our memory (`overlay_next`).
pub fn overlaid(at: usize, len: usize) -> bool {
    OVERLAYS.lock().unwrap().range(..at + len).next_back().is_some_and(|(&s, &l)| s + l > at)
}

/// An overlay's end: the file's pages of the allocation under `[at, at+len)` mapped there again,
/// with the allocation's protection (their bytes are what they were when the overlay began).
unsafe fn overlay_end(at: usize, len: usize) -> bool {
    use std::os::fd::AsRawFd;
    let t = TABLE.lock().unwrap();
    let Some((base, a)) = containing(&t, at) else { return false };
    let Some(b) = a.backing.as_ref() else { return false };
    let bits = prot(a.pages.at((at - base) / PAGE)).unwrap_or(3);
    let p = unsafe { mmap(at as *mut c_void, len, bits, MAP_SHARED | MAP_FIXED, b.file.as_raw_fd(), (b.offset + (at - base) as u64) as i64) } as usize;
    p == at
}

/// The allocation that starts at `base`: its size; None when no allocation of ours starts
/// there (Windows' own question is VirtualQuery's AllocationBase and a walk of its regions).
pub fn allocation_size(base: usize) -> Option<usize> {
    TABLE.lock().unwrap().get(&base).map(|a| a.size)
}

/// A view unmapped. `preserve`: its range becomes a placeholder again; else it is free.
pub unsafe fn unmap_view(at: usize, preserve: bool) -> bool {
    if let Some(len) = OVERLAYS.lock().unwrap().remove(&at) {
        return unsafe { overlay_end(at, len) };
    }
    let mut t = TABLE.lock().unwrap();
    let Some(len) = t.get(&at).filter(|a| a.kind == Kind::View).map(|a| a.size) else {
        crate::fail(crate::ERROR_INVALID_ADDRESS);
        return false;
    };
    if preserve {
        unsafe { mmap(at as *mut c_void, len, 0, MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE | MAP_FIXED, -1, 0) };
        t.insert(at, Alloc { size: len, protect: PAGE_NOACCESS, pages: Pages::reserved(len / PAGE), kind: Kind::Placeholder, backing: None });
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

/// A mapping's protection as Windows says it, from its readable, writable and executable bits.
fn protection(r: bool, w: bool, x: bool) -> u32 {
    match (r, w, x) {
        (_, true, true) => 0x40,
        (_, false, true) => 0x20,
        (_, true, false) => 0x04,
        (true, false, false) => 0x02,
        _ => PAGE_NOACCESS,
    }
}

/// This system's own mappings (the program, its libraries, its stacks): (start, end, protection
/// as Windows says it), in address order, read from the kernel's text list.
fn system_maps() -> Vec<(usize, usize, u32)> {
    let text = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let mut f = l.split_ascii_whitespace();
            let (a, b) = f.next()?.split_once('-')?;
            let p = f.next()?.as_bytes();
            Some((usize::from_str_radix(a, 16).ok()?, usize::from_str_radix(b, 16).ok()?, protection(p[0] == b'r', p[1] == b'w', p[2] == b'x')))
        })
        .collect()
}

/// The kernel has no PROCMAP_QUERY: the system's mappings are read from the text list.
static NO_QUERY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The system's mapping that holds `addr`, or with `or_next` the first above it when none does:
/// (start, end, protection). One mapping asked of the kernel (PROCMAP_QUERY, Linux 6.11), not
/// the whole list as text: with the tens of thousands of mappings a run has (each card buffer's,
/// each section view's) the text is megabytes, and reading it took the wait watcher's stack
/// walks (a query a frame) and every placement search 10 to 20 ms each, much of it under the
/// table's lock. The text list where the kernel has no such query.
fn system_map(addr: usize, or_next: bool) -> Option<(usize, usize, u32)> {
    #[repr(C)]
    #[derive(Default)]
    struct Query {
        size: u64,
        flags: u64,
        addr: u64,
        start: u64,
        end: u64,
        vma_flags: u64,
        page_size: u64,
        offset: u64,
        inode: u64,
        dev_major: u32,
        dev_minor: u32,
        name_size: u32,
        build_id_size: u32,
        name_addr: u64,
        build_id_addr: u64,
    }
    const _: () = assert!(std::mem::size_of::<Query>() == 104);
    // _IOWR('f', 17, struct procmap_query)
    const PROCMAP_QUERY: u64 = 3 << 30 | (std::mem::size_of::<Query>() as u64) << 16 | (b'f' as u64) << 8 | 17;
    const COVERING_OR_NEXT: u64 = 0x10;
    const ENOENT: i32 = 2;
    static MAPS: std::sync::OnceLock<Option<File>> = std::sync::OnceLock::new();
    use std::os::fd::AsRawFd;
    if !NO_QUERY.load(std::sync::atomic::Ordering::Relaxed) {
        if let Some(f) = MAPS.get_or_init(|| File::open("/proc/self/maps").ok()) {
            let mut q = Query { size: std::mem::size_of::<Query>() as u64, flags: if or_next { COVERING_OR_NEXT } else { 0 }, addr: addr as u64, ..Default::default() };
            if unsafe { ioctl(f.as_raw_fd(), PROCMAP_QUERY, &mut q as *mut Query) } == 0 {
                return Some((q.start as usize, q.end as usize, protection(q.vma_flags & 1 != 0, q.vma_flags & 2 != 0, q.vma_flags & 4 != 0)));
            }
            if std::io::Error::last_os_error().raw_os_error() == Some(ENOENT) {
                return None;
            }
            // Any other answer: the kernel has no such query; the text from now on.
            NO_QUERY.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }
    let maps = system_maps();
    maps.iter().find(|m| m.0 <= addr && addr < m.1).or_else(|| if or_next { maps.iter().filter(|m| m.0 > addr).min_by_key(|m| m.0) } else { None }).copied()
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
        let ours_after = t.range(page..).next().map(|(b, _)| *b);
        // The system is asked with the table's lock let go: no allocation of ours is in question.
        drop(t);
        match system_map(page, true) {
            // The program's own memory: committed, as an image's is.
            Some((start, end, protect)) if start <= page => Info { base: page, alloc_base: start, alloc_protect: protect, partition: 0, size: end - page, state: MEM_COMMIT, protect, kind: MEM_IMAGE },
            // Free up to whatever comes next, ours or the system's, or the end of what a
            // program may allocate: a caller that reserves a whole free range (the memory
            // crate's fence) is given one Linux can reserve.
            next => {
                let next = next.map(|m| m.0).into_iter().chain(ours_after).min().unwrap_or(USER_END).min(USER_END.max(page + PAGE));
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

    /// The system's mappings asked one at a time are the text list's: the one holding an
    /// address (the stack, the program, a library), the next above a free one, none past them all.
    #[test]
    fn a_system_mapping_asked_by_address_is_the_text_lists() {
        let maps = system_maps();
        let local = 0u64;
        let stack = &local as *const u64 as usize;
        let code = a_system_mapping_asked_by_address_is_the_text_lists as usize;
        let lib = mmap as usize;
        for at in [stack, code, lib] {
            let want = maps.iter().find(|m| m.0 <= at && at < m.1).copied();
            assert!(want.is_some());
            assert_eq!(system_map(at, false), want, "{at:#x}");
            assert_eq!(system_map(at, true), want, "{at:#x}");
        }
        // A free page between two mappings: none holds it; the next is the one above. (Other
        // tests map and unmap meanwhile: the text and the query are asked again until they agree
        // on a gap, a few times at most.)
        let agree = (0..20).any(|_| {
            let maps = system_maps();
            let Some(gap) = maps.windows(2).find(|w| w[1].0 > w[0].1) else { return false };
            system_map(gap[0].1, false).is_none() && system_map(gap[0].1, true) == Some(gap[1])
        });
        assert!(agree, "the next mapping above a free page is the text list's");
        assert_eq!(system_map(usize::MAX - PAGE + 1, true), None);
        eprintln!("mappings asked of the kernel one at a time: {}", !NO_QUERY.load(std::sync::atomic::Ordering::Relaxed));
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

    /// A dma-buf of a lease's pages (what the card is given), mapped: the pages the kernel pinned
    /// at its making, as the card sees them. None when this system has no udmabuf to use.
    unsafe fn pinned_view(l: &Lease) -> Option<(*mut u8, usize)> {
        extern "C" {
            fn ioctl(fd: i32, request: u64, ...) -> i32;
        }
        use std::os::fd::AsRawFd;
        #[repr(C)]
        struct Create {
            memfd: u32,
            flags: u32,
            offset: u64,
            size: u64,
        }
        let dev = match std::fs::OpenOptions::new().read(true).write(true).open("/dev/udmabuf") {
            Ok(d) => d,
            Err(e) => {
                eprintln!("skipped: no udmabuf here ({e})");
                return None;
            }
        };
        let ask = Create { memfd: l.fd() as u32, flags: 1, offset: l.offset(), size: l.len() };
        let fd = unsafe { ioctl(dev.as_raw_fd(), 0x4018_7542, &ask) };
        assert!(fd >= 0, "udmabuf takes the lease's file: {}", std::io::Error::last_os_error());
        let p = unsafe { mmap(std::ptr::null_mut(), l.len() as usize, 3, MAP_SHARED, fd, 0) };
        assert_ne!(p as usize, FAILED);
        // The mapping holds the dma-buf (and so the pins) until it is unmapped.
        drop(unsafe { <std::os::fd::OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(fd) });
        Some((p as *mut u8, l.len() as usize))
    }

    /// Where the next byte that is data (not a hole) lies in `file` from `at`, or None.
    fn data_from(file: &File, at: u64) -> Option<u64> {
        extern "C" {
            fn lseek(fd: i32, off: i64, whence: i32) -> i64;
        }
        use std::os::fd::AsRawFd;
        const SEEK_DATA: i32 = 3;
        let r = unsafe { lseek(file.as_raw_fd(), at as i64, SEEK_DATA) };
        (r >= 0).then_some(r as u64)
    }

    /// Private memory is pages of the arena from its first commit: the bytes written at the
    /// address are the file's at the lease's offset, a part only reserved is the file's too
    /// (zero, then what is written once committed); a decommit gives the pages back (a hole)
    /// and a commit again reads zero; and while the range is lent, the pages the card was given
    /// stay the ones the address shows: a decommit zeroes them in place, and what is written
    /// after a commit again is seen by the card.
    #[test]
    fn private_memory_is_a_memory_files_pages_and_a_lent_range_keeps_them() {
        unsafe {
            let at = 0x5230_0000_0000usize;
            let len = 8 * LINE;
            assert_eq!(VirtualAlloc(at, len, MEM_RESERVE, 0x04), at);
            assert_eq!(VirtualAlloc(at, 2 * LINE, MEM_COMMIT, 0x04), at);
            *(at as *mut u64) = 0x1122_3344;
            let l = lend(at).unwrap();
            assert_eq!(l.len(), len as u64);
            let mut word = [0u8; 8];
            l.file.read_exact_at(&mut word, l.offset()).unwrap();
            assert_eq!(u64::from_le_bytes(word), 0x1122_3344, "the address shows the file's bytes");
            assert!(lent(l.offset(), 1) && LENT.lock().unwrap()[&l.offset()] == (len as u64, 1));
            // Asked as before: committed and reserved runs, private memory.
            let (c, r) = (ask(at), ask(at + 2 * LINE));
            assert_eq!((c.state, c.size, c.kind, r.state, r.size, r.kind), (MEM_COMMIT, 2 * LINE, MEM_PRIVATE, MEM_RESERVE, 6 * LINE, MEM_PRIVATE));
            let card = pinned_view(&l);
            if let Some((p, _)) = card {
                assert_eq!(*(p as *const u64), 0x1122_3344, "the card's pages hold what was written");
                // A part reserved at the lease, committed and written after: the card's pages too.
                assert_eq!(VirtualAlloc(at + 4 * LINE, LINE, MEM_COMMIT, 0x04), at + 4 * LINE);
                *((at + 4 * LINE + 8) as *mut u32) = 77;
                assert_eq!(*(p.add(4 * LINE + 8) as *const u32), 77, "pages committed after the lease are the card's");
            }
            // Decommitted while lent: zero, pages kept (no hole), and still the card's.
            assert_eq!(VirtualFree(at, LINE, MEM_DECOMMIT), 1);
            assert_eq!(ask(at).state, MEM_RESERVE);
            assert_eq!(data_from(&l.file, l.offset()), Some(l.offset()), "a lent range's pages are not given back");
            assert_eq!(VirtualAlloc(at, LINE, MEM_COMMIT, 0x04), at);
            assert_eq!(*(at as *const u64), 0, "committed again: zero");
            *(at as *mut u64) = 0x55;
            if let Some((p, n)) = card {
                assert_eq!(*(p as *const u64), 0x55, "a page decommitted and committed again while lent is still the card's");
                assert_eq!(munmap(p as *mut c_void, n), 0);
            }
            let (file, offset) = (l.file.clone(), l.offset());
            drop(l);
            assert!(!LENT.lock().unwrap().contains_key(&offset), "the lease is given back");
            // Not lent: a decommit gives the pages back (a hole in the file), zero again after.
            assert_eq!(VirtualFree(at, 2 * LINE, MEM_DECOMMIT), 1);
            assert!(data_from(&file, offset).is_none_or(|d| d >= offset + 2 * LINE as u64), "the pages are given back");
            assert_eq!(VirtualAlloc(at, LINE, MEM_COMMIT, 0x04), at);
            assert_eq!(*((at + 16) as *const u64), 0);
            // Released: the whole range is a hole.
            assert_eq!(VirtualFree(at, 0, MEM_RELEASE), 1);
            assert!(data_from(&file, offset).is_none_or(|d| d >= offset + len as u64), "a release gives every page back");
            assert!(lend(at).is_err(), "no allocation starts there any more");
        }
    }

    /// What can be lent and what cannot: a reservation never committed is put in the arena at
    /// the lease (and reads zero once committed); a section's view lends the section's own file
    /// at the view's offset; a placeholder, a range held for the card's own mapping and an
    /// address inside an allocation are refused, each with its reason.
    #[test]
    fn a_view_lends_its_sections_file_and_what_has_no_file_is_refused() {
        unsafe {
            let at = 0x5231_0000_0000usize;
            assert_eq!(VirtualAlloc(at, 2 * LINE, MEM_RESERVE, 0x04), at);
            let l = lend(at).unwrap();
            assert!(lend(at + PAGE).unwrap_err().contains("not the start"));
            assert_eq!(VirtualAlloc(at + LINE, PAGE, MEM_COMMIT, 0x04), at + LINE);
            *((at + LINE) as *mut u32) = 9;
            let mut word = [0u8; 4];
            l.file.read_exact_at(&mut word, l.offset() + LINE as u64).unwrap();
            assert_eq!(u32::from_le_bytes(word), 9);
            drop(l);
            assert_eq!(VirtualFree(at, 0, MEM_RELEASE), 1);

            let s = crate::files::CreateFileMappingW(-1, 0, 0x04, 0, 4 * LINE as u32, std::ptr::null());
            let view = crate::files::section_view(s, 2 * LINE as u64, 2 * LINE, 0, 0x04, false);
            assert!(view != 0);
            *((view + 8) as *mut u32) = 0xbeef;
            let l = lend(view).unwrap();
            assert_eq!((l.offset(), l.len()), (2 * LINE as u64, 2 * LINE as u64));
            l.file.read_exact_at(&mut word, l.offset() + 8).unwrap();
            assert_eq!(u32::from_le_bytes(word), 0xbeef, "the view's bytes are its section's at the view's offset");
            if let Some((p, n)) = pinned_view(&l) {
                assert_eq!(*(p.add(8) as *const u32), 0xbeef);
                *((view + 12) as *mut u32) = 3;
                assert_eq!(*(p.add(12) as *const u32), 3);
                assert_eq!(munmap(p as *mut c_void, n), 0);
            }
            drop(l);
            assert_eq!(crate::files::CloseHandle(s), 1);
            assert!(unmap_view(view, false));

            let ph = 0x5231_1000_0000usize;
            assert_eq!(virtual_alloc2(ph, LINE, MEM_RESERVE | MEM_RESERVE_PLACEHOLDER, PAGE_NOACCESS, None), ph);
            assert!(lend(ph).unwrap_err().contains("placeholder"));
            assert_eq!(VirtualFree(ph, 0, MEM_RELEASE), 1);
            let held = held_for_mapping(LINE, Requirements { lowest: 0x5231_2000_0000, highest_end: 0x5231_2fff_ffff, alignment: 0 });
            assert!(held != 0 && lend(held).unwrap_err().contains("card's own mapping"));
            assert!(unmap_view(held, false));
        }
    }

    #[test]
    fn placeholders_are_cut_joined_and_replaced_by_views_of_a_section() {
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
            let file = Arc::new(memory_file(c"win-test-section", 2 * LINE as u64).unwrap());
            assert_eq!(map_view(&file, 0, LINE, at + LINE, 0x04, true), 0, "a view must fill its placeholder exactly");
            assert_eq!(map_view(&file, 0, 2 * LINE, at + LINE, 0x04, true), at + LINE);
            let other = map_view(&file, LINE as u64, LINE, 0, 0x04, false);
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
            assert_eq!((VirtualFree(at, 0, MEM_RELEASE), VirtualFree(low, 0, MEM_RELEASE)), (1, 1));
        }
    }
}
