//! Handles, and the objects a thread can wait on: events, semaphores, mutexes, threads.
//! (Files come next.)
//!
//! One table under one lock. A thread that waits notes itself beside each handle it waits on
//! (`Handles::waiting`) and sleeps on a word of its own (`Waiter`); whatever makes a handle
//! signalled wakes the threads noted beside that handle, and only them. (One condition that
//! every signal woke was the first form: the game sets events and releases semaphores ten
//! thousand times a second among some seventy threads, and each SetEvent woke every thread
//! waiting on anything, all of them then queueing for this table's lock to look and sleep
//! again: a fifth of the recording threads' time in a run was that queue, run p-smp30.)

use std::collections::BTreeMap as HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub(crate) enum Object {
    Mutex { name: String, owner: u32, depth: u32 },
    Event { manual: bool, set: bool },
    Semaphore { count: i32, max: i32 },
    /// A thread. Several handles may be onto one thread (CreateThread's, and each OpenThread's).
    Thread(std::sync::Arc<Thread>),
    File(std::fs::File),
    /// A listing: the entries found, and the next to give.
    Find(Vec<(String, std::fs::Metadata)>, usize),
    /// A section (a file mapping object): memory of its own behind a descriptor, shown by views;
    /// its size in bytes and the protection it was made with.
    Section { file: std::sync::Arc<std::fs::File>, size: u64, protect: u32 },
    /// A snapshot of the process's threads (CreateToolhelp32Snapshot): their system ids, and
    /// the next to give.
    Threads(Vec<u32>, usize),
}

/// Look at (and change) the object behind a handle, under the table's lock.
pub(crate) fn with_object<T>(h: isize, f: impl FnOnce(Option<&mut Object>) -> T) -> T {
    f(table().open.get_mut(&h))
}

/// What is kept of a thread: this system's id for it (0 until it has started), whether it has
/// ended and with what code, whether it still waits to be resumed, and the priority it was
/// given (kept and given back; not applied to this system's scheduler, which lets a plain
/// process raise nothing).
pub(crate) struct Thread {
    pub(crate) id: std::sync::atomic::AtomicU32,
    done: std::sync::atomic::AtomicBool,
    code: std::sync::atomic::AtomicU32,
    suspended: std::sync::atomic::AtomicBool,
    priority: std::sync::atomic::AtomicI32,
}
impl Thread {
    fn new(id: u32, suspended: bool) -> std::sync::Arc<Thread> {
        use std::sync::atomic::*;
        std::sync::Arc::new(Thread { id: AtomicU32::new(id), done: AtomicBool::new(false), code: AtomicU32::new(0), suspended: AtomicBool::new(suspended), priority: AtomicI32::new(0) })
    }
    pub(crate) fn ended(&self) -> bool {
        self.done.load(std::sync::atomic::Ordering::Acquire)
    }
}
/// The threads known by id: those CreateThread made that still run, and any other thread of
/// the process once a handle was opened onto it.
static THREADS: Mutex<Vec<std::sync::Arc<Thread>>> = Mutex::new(Vec::new());

/// The record of the thread with this system's id `id`: the known one, or a new one when a
/// thread with that id runs in this process (the main thread, a thread the runtime itself
/// made). None: no such thread.
fn thread_by_id(id: u32) -> Option<std::sync::Arc<Thread>> {
    use std::sync::atomic::Ordering::Relaxed;
    let mut all = THREADS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = all.iter().find(|t| t.id.load(Relaxed) == id) {
        return Some(t.clone());
    }
    if id == 0 || !std::path::Path::new(&format!("/proc/self/task/{id}")).exists() {
        return None;
    }
    let t = Thread::new(id, false);
    all.push(t.clone());
    Some(t)
}

pub(crate) struct Handles {
    next: isize,
    open: HashMap<isize, Object>,
    /// The threads waiting on each handle now: each notes itself here, under the table's lock,
    /// before it sleeps, and takes itself out once awake.
    waiting: HashMap<isize, Vec<Arc<Waiter>>>,
}

static HANDLES: Mutex<Handles> = Mutex::new(Handles { next: 0x100, open: HashMap::new(), waiting: HashMap::new() });

fn table() -> MutexGuard<'static, Handles> {
    HANDLES.lock().unwrap_or_else(|e| e.into_inner())
}

/// A waiting thread's word: 0 while it sleeps, 1 once woken. Set and woken only under the
/// table's lock, and cleared by its thread under the lock before it notes itself, so a wake
/// between the note and the sleep is never lost (the futex sleeps only while the word is 0).
pub(crate) struct Waiter {
    word: AtomicU32,
}

thread_local! {
    static WAITER: Arc<Waiter> = Arc::new(Waiter { word: AtomicU32::new(0) });
}

impl Handles {
    /// The threads waiting on `h` woken (after it became signalled, or went).
    fn wake(&self, h: isize) {
        for w in self.waiting.get(&h).into_iter().flatten() {
            Self::wake_one(w);
        }
    }
    /// The threads waiting on any handle onto `thread` woken (its end is seen through each of
    /// them), and the thread itself if it waits to be resumed (`thread_key`).
    fn wake_thread(&self, thread: &Arc<Thread>) {
        for (&h, o) in &self.open {
            if matches!(o, Object::Thread(x) if Arc::ptr_eq(x, thread)) {
                self.wake(h);
            }
        }
        self.wake(thread_key(thread));
    }
    fn wake_one(w: &Waiter) {
        if w.word.swap(1, Ordering::Release) == 0 {
            crate::sync::futex_wake(&w.word, 1);
        }
    }
    /// The calling thread noted as waiting on each of `handles` (its word cleared first).
    fn note(&mut self, w: &Arc<Waiter>, handles: &[isize]) {
        w.word.store(0, Ordering::Relaxed);
        for &h in handles {
            self.waiting.entry(h).or_default().push(w.clone());
        }
    }
    /// The calling thread's notes taken out.
    fn unnote(&mut self, w: &Arc<Waiter>, handles: &[isize]) {
        for &h in handles {
            if let Some(v) = self.waiting.get_mut(&h) {
                if let Some(i) = v.iter().position(|x| Arc::ptr_eq(x, w)) {
                    v.swap_remove(i);
                }
                if v.is_empty() {
                    self.waiting.remove(&h);
                }
            }
        }
    }
}

/// What a thread made suspended is noted beside while it waits for its resume: no handle (any
/// handle onto it may resume it, and its first may be closed before), a key no handle takes
/// (handles are positive; the pseudo-handles are -1 and -2).
fn thread_key(t: &Arc<Thread>) -> isize {
    -(Arc::as_ptr(t) as isize)
}

/// The table's lock let go while the calling thread sleeps until woken (`Handles::wake`) or
/// `until` passes; it is noted beside `handles` meanwhile. The lock again, taken after.
fn sleep_on(mut t: MutexGuard<'static, Handles>, handles: &[isize], until: Option<Instant>) -> MutexGuard<'static, Handles> {
    WAITER.with(|w| {
        t.note(w, handles);
        drop(t);
        let ms = until.map(|u| {
            let left = u.saturating_duration_since(Instant::now());
            // Whole milliseconds, rounded up: never woken before the time asked.
            (left.as_nanos().div_ceil(1_000_000)).min(u32::MAX as u128 - 1) as u32
        });
        if ms != Some(0) {
            crate::sync::futex_wait(&w.word, 0, ms);
        }
        let mut t = table();
        t.unnote(w, handles);
        t
    })
}

pub(crate) fn open(o: Object) -> isize {
    let mut h = table();
    // Handles are multiples of 4, as Windows' are.
    h.next += 4;
    let k = h.next;
    h.open.insert(k, o);
    k
}

/// A new handle onto the open file behind `file`: a duplicate of its descriptor, so the two
/// are one open file (one position, one set of locks), as two handles to one file object are
/// on Windows. The handle is closed by `CloseHandle` like any other; closing it leaves `file`
/// open, and the other way round.
pub fn handle_onto(file: &std::fs::File) -> std::io::Result<isize> {
    Ok(open(Object::File(file.try_clone()?)))
}

const ERROR_ALREADY_EXISTS: u32 = 183;
pub const WAIT_OBJECT_0: u32 = 0;
pub const WAIT_TIMEOUT: u32 = 258;
pub const WAIT_FAILED: u32 = u32::MAX;
pub const INFINITE: u32 = u32::MAX;

/// A mutex, by name when it has one: a second creation of a name gives a handle to the same
/// name and says so in the last error (how a program finds another instance of itself here;
/// across processes it is not yet seen).
#[no_mangle]
pub unsafe extern "win64" fn CreateMutexW(_attr: usize, owner: i32, name: *const u16) -> isize {
    mutex(unsafe { crate::wide(name) }, owner != 0)
}
#[no_mangle]
pub unsafe extern "win64" fn CreateMutexA(_attr: usize, owner: i32, name: *const u8) -> isize {
    mutex(unsafe { crate::narrow(name) }, owner != 0)
}
fn mutex(name: String, owned: bool) -> isize {
    let existed = !name.is_empty() && table().open.values().any(|o| matches!(o, Object::Mutex { name: n, .. } if *n == name));
    crate::fail(if existed { ERROR_ALREADY_EXISTS } else { 0 });
    let me = unsafe { crate::process::GetCurrentThreadId() };
    open(Object::Mutex { name, owner: if owned { me } else { 0 }, depth: owned as u32 })
}

#[no_mangle]
pub unsafe extern "win64" fn CreateEventW(_attr: usize, manual: i32, set: i32, _name: *const u16) -> isize {
    open(Object::Event { manual: manual != 0, set: set != 0 })
}
#[no_mangle]
pub unsafe extern "win64" fn CreateEventA(_attr: usize, manual: i32, set: i32, _name: *const u8) -> isize {
    open(Object::Event { manual: manual != 0, set: set != 0 })
}
#[no_mangle]
pub unsafe extern "win64" fn SetEvent(h: isize) -> i32 {
    let mut t = table();
    match t.open.get_mut(&h) {
        Some(Object::Event { set, .. }) => {
            *set = true;
            t.wake(h);
            1
        }
        _ => {
            crate::fail(crate::ERROR_INVALID_HANDLE);
            0
        }
    }
}
#[no_mangle]
pub unsafe extern "win64" fn ResetEvent(h: isize) -> i32 {
    match table().open.get_mut(&h) {
        Some(Object::Event { set, .. }) => {
            *set = false;
            1
        }
        _ => {
            crate::fail(crate::ERROR_INVALID_HANDLE);
            0
        }
    }
}
/// One release by the owner; the mutex is free when its owner has released as often as taken.
#[no_mangle]
pub unsafe extern "win64" fn ReleaseMutex(h: isize) -> i32 {
    const ERROR_NOT_OWNER: u32 = 288;
    let me = unsafe { crate::process::GetCurrentThreadId() };
    let mut t = table();
    match t.open.get_mut(&h) {
        Some(Object::Mutex { owner, depth, .. }) if *owner == me && *depth > 0 => {
            *depth -= 1;
            if *depth == 0 {
                *owner = 0;
                t.wake(h);
            }
            1
        }
        Some(Object::Mutex { .. }) => {
            crate::fail(ERROR_NOT_OWNER);
            0
        }
        _ => {
            crate::fail(crate::ERROR_INVALID_HANDLE);
            0
        }
    }
}
#[no_mangle]
pub unsafe extern "win64" fn CreateSemaphoreW(_attr: usize, initial: i32, max: i32, _name: *const u16) -> isize {
    semaphore(initial, max)
}
#[no_mangle]
pub unsafe extern "win64" fn CreateSemaphoreExW(_attr: usize, initial: i32, max: i32, _name: *const u16, _flags: u32, _access: u32) -> isize {
    semaphore(initial, max)
}
fn semaphore(initial: i32, max: i32) -> isize {
    if max <= 0 || initial < 0 || initial > max {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    open(Object::Semaphore { count: initial, max })
}

/// `n` more to the count; refused whole when it would pass the maximum, as on Windows.
#[no_mangle]
pub unsafe extern "win64" fn ReleaseSemaphore(h: isize, n: i32, previous: *mut i32) -> i32 {
    const ERROR_TOO_MANY_POSTS: u32 = 298;
    let mut t = table();
    match t.open.get_mut(&h) {
        Some(Object::Semaphore { count, max }) if n > 0 && *count <= *max - n => {
            if !previous.is_null() {
                unsafe { *previous = *count };
            }
            *count += n;
            t.wake(h);
            1
        }
        Some(Object::Semaphore { .. }) => {
            crate::fail(ERROR_TOO_MANY_POSTS);
            0
        }
        _ => {
            crate::fail(crate::ERROR_INVALID_HANDLE);
            0
        }
    }
}

#[no_mangle]
pub unsafe extern "win64" fn CloseHandle(h: isize) -> i32 {
    let mut t = table();
    match t.open.remove(&h) {
        // A thread still waiting on it looks again (and finds no such handle).
        Some(_) => {
            t.wake(h);
            1
        }
        None => {
            crate::fail(crate::ERROR_INVALID_HANDLE);
            0
        }
    }
}

const ERROR_NOT_SUPPORTED: u32 = 50;
const ERROR_MAPPED_ALIGNMENT: u32 = 1132;
const SEC_RESERVE: u32 = 0x400_0000;
const SEC_COMMIT: u32 = 0x800_0000;

/// A section of `size_high:size_low` bytes backed by the paging file (`file` is
/// INVALID_HANDLE_VALUE): here, anonymous memory behind a descriptor (`memfd_create`), its size
/// rounded up to the page, which views then show (`section_view`). The file is sealed against
/// shrinking (`memory::memory_file`), as the card's import of its pages by file (udmabuf) asks;
/// nothing here changes a section's size after it is made. Its pages come into being
/// when first touched, under SEC_COMMIT and SEC_RESERVE alike. A section over a real file, a
/// named section (two creations of one name must give one object) and the other SEC_ kinds
/// (image, large pages) are not written: each is refused with its error, never answered wrong.
#[no_mangle]
pub unsafe extern "win64" fn CreateFileMappingW(file: isize, _attr: usize, protect: u32, size_high: u32, size_low: u32, name: *const u16) -> isize {
    let size = (size_high as u64) << 32 | size_low as u64;
    if file != -1 || !unsafe { crate::wide(name) }.is_empty() {
        crate::fail(ERROR_NOT_SUPPORTED);
        return 0;
    }
    if size == 0 || protect & !(0xff | SEC_COMMIT | SEC_RESERVE) != 0 || crate::memory::prot(protect).is_none_or(|bits| bits & 1 == 0) {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    let size = size.next_multiple_of(crate::memory::PAGE as u64);
    // The descriptor closes with the object and its last view.
    let Ok(file) = crate::memory::memory_file(c"win-section", size) else {
        crate::fail(8); // not enough memory
        return 0;
    };
    crate::fail(0);
    open(Object::Section { file: std::sync::Arc::new(file), size, protect: protect & 0xff })
}

/// A view of the section behind `section`: `len` bytes from `offset` (0: to the section's end)
/// shown at `at`, as `memory::map_view` places it (`replace`: in a placeholder's exact place;
/// else `at` 0 is anywhere). The offset sits on the 64 KiB line, or on the page line when the
/// view replaces a placeholder, as Windows asks; a view past the section's end, or a writable
/// view of a section made read-only, is refused. The view's address, or 0 with the last error.
pub unsafe fn section_view(section: isize, offset: u64, len: usize, at: usize, protect: u32, replace: bool) -> usize {
    let t = table();
    let Some(Object::Section { file, size, protect: made }) = t.open.get(&section) else {
        crate::fail(crate::ERROR_INVALID_HANDLE);
        return 0;
    };
    let line = if replace { crate::memory::PAGE } else { crate::memory::LINE } as u64;
    if offset % line != 0 {
        crate::fail(ERROR_MAPPED_ALIGNMENT);
        return 0;
    }
    let len = if len == 0 { size.saturating_sub(offset) as usize } else { len.next_multiple_of(crate::memory::PAGE) };
    let writes = |p: u32| crate::memory::prot(p).is_some_and(|bits| bits & 2 != 0);
    if len == 0 || offset + len as u64 > *size || writes(protect) && !writes(*made) {
        crate::fail(crate::ERROR_ACCESS_DENIED);
        return 0;
    }
    // A view outlives its section's handle, as on Windows: the view holds the file.
    unsafe { crate::memory::map_view(file, offset, len, at, protect, replace) }
}

/// Take the object if it is signalled, as a wait that succeeds does. None: no such handle.
fn take(t: &mut Handles, h: isize, me: u32) -> Option<bool> {
    Some(match t.open.get_mut(&h)? {
        Object::Event { manual, set } => {
            let was = *set;
            if was && !*manual {
                *set = false;
            }
            was
        }
        Object::Semaphore { count, .. } => {
            let was = *count > 0;
            if was {
                *count -= 1;
            }
            was
        }
        Object::Mutex { owner, depth, .. } => {
            let free = *owner == 0 || *owner == me;
            if free {
                (*owner, *depth) = (me, *depth + 1);
            }
            free
        }
        Object::Thread(t) => t.ended(),
        // A file is always signalled (its transfers are complete at their return).
        Object::File(_) | Object::Find(..) => true,
        // A section or a snapshot is nothing a thread can wait on: its handle is refused.
        Object::Section { .. } | Object::Threads(..) => return None,
    })
}

/// Whether the object is signalled, taking nothing.
fn ready(t: &Handles, h: isize, me: u32) -> Option<bool> {
    Some(match t.open.get(&h)? {
        Object::Event { set, .. } => *set,
        Object::Semaphore { count, .. } => *count > 0,
        Object::Mutex { owner, .. } => *owner == 0 || *owner == me,
        Object::Thread(t) => t.ended(),
        Object::File(_) | Object::Find(..) => true,
        Object::Section { .. } | Object::Threads(..) => return None,
    })
}

fn wait(handles: &[isize], all: bool, ms: u32) -> u32 {
    let me = unsafe { crate::process::GetCurrentThreadId() };
    let until = (ms != INFINITE).then(|| Instant::now() + Duration::from_millis(ms as u64));
    let mut t = table();
    loop {
        if all {
            // All at once or none: nothing is taken until every one is ready.
            match handles.iter().map(|&h| ready(&t, h, me)).collect::<Option<Vec<bool>>>() {
                None => break,
                Some(r) if r.iter().all(|&x| x) => {
                    for &h in handles {
                        take(&mut t, h, me);
                    }
                    return WAIT_OBJECT_0;
                }
                Some(_) => {}
            }
        } else {
            for (i, &h) in handles.iter().enumerate() {
                match take(&mut t, h, me) {
                    None => {
                        crate::fail(crate::ERROR_INVALID_HANDLE);
                        return WAIT_FAILED;
                    }
                    Some(true) => return WAIT_OBJECT_0 + i as u32,
                    Some(false) => {}
                }
            }
        }
        if until.is_some_and(|u| Instant::now() >= u) {
            return WAIT_TIMEOUT;
        }
        t = sleep_on(t, handles, until);
    }
    crate::fail(crate::ERROR_INVALID_HANDLE);
    WAIT_FAILED
}

#[no_mangle]
pub unsafe extern "win64" fn WaitForSingleObject(h: isize, ms: u32) -> u32 {
    wait(&[h], false, ms)
}
/// (Alertable waits are answered as plain ones: no queued procedure call is written yet.)
#[no_mangle]
pub unsafe extern "win64" fn WaitForSingleObjectEx(h: isize, ms: u32, _alertable: i32) -> u32 {
    wait(&[h], false, ms)
}
#[no_mangle]
pub unsafe extern "win64" fn WaitForMultipleObjects(n: u32, handles: *const isize, all: i32, ms: u32) -> u32 {
    if n == 0 || n > 64 || handles.is_null() {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return WAIT_FAILED;
    }
    wait(unsafe { std::slice::from_raw_parts(handles, n as usize) }, all != 0, ms)
}

type Start = unsafe extern "win64" fn(*mut c_void) -> u32;
const CREATE_SUSPENDED: u32 = 4;

/// The stack a new thread gets, by Windows' rule: the size asked is the stack's first commit,
/// and its reserve is the program's default (1 MiB, the linker's default, which the images here
/// do not change for us: `host` maps them) or the size asked rounded up to whole MiB when that is
/// larger; with STACK_SIZE_PARAM_IS_A_RESERVATION (0x10000) the size asked is the reserve itself
/// (at least 64 KiB, Windows' allocation line). A thread's stack is reserved whole here, as Linux
/// gives one.
fn stack_reserve(asked: usize, flags: u32) -> usize {
    const RESERVATION: u32 = 0x1_0000;
    const DEFAULT: usize = 1 << 20;
    if flags & RESERVATION != 0 && asked != 0 {
        asked.max(64 << 10)
    } else {
        DEFAULT.max(asked.next_multiple_of(1 << 20))
    }
}

/// A thread of this system that enters Windows' world first (its thread block, `teb::enter`),
/// waits if it was made suspended, runs `start`, and leaves its exit code for every handle onto it.
#[no_mangle]
pub unsafe extern "win64" fn CreateThread(_attr: usize, stack: usize, start: Start, arg: *mut c_void, flags: u32, id: *mut u32) -> isize {
    use std::sync::atomic::Ordering::*;
    let thread = Thread::new(0, flags & CREATE_SUSPENDED != 0);
    let h = open(Object::Thread(thread.clone()));
    let arg = arg as usize;
    let (told, hear) = std::sync::mpsc::channel();
    let made = std::thread::Builder::new().stack_size(stack_reserve(stack, flags)).spawn(move || {
        crate::teb::enter();
        let me = unsafe { crate::process::GetCurrentThreadId() };
        thread.id.store(me, Release);
        THREADS.lock().unwrap_or_else(|e| e.into_inner()).push(thread.clone());
        let _ = told.send(me);
        {
            let mut t = table();
            while thread.suspended.load(Acquire) {
                t = sleep_on(t, &[thread_key(&thread)], None);
            }
        }
        let code = unsafe { start(arg as *mut c_void) };
        THREADS.lock().unwrap_or_else(|e| e.into_inner()).retain(|t| !std::sync::Arc::ptr_eq(t, &thread));
        // Under the table's lock, so a waiter cannot look, miss this and sleep past the wake.
        let t = table();
        thread.code.store(code, Release);
        thread.done.store(true, Release);
        t.wake_thread(&thread);
    });
    if made.is_err() {
        table().open.remove(&h);
        crate::fail(8); // not enough memory
        return 0;
    }
    let tid = hear.recv().unwrap_or(0);
    if !id.is_null() {
        unsafe { *id = tid };
    }
    h
}

/// The thread behind a handle: the pseudo-handle -2 is the calling thread.
fn thread_of(h: isize) -> Option<std::sync::Arc<Thread>> {
    let t = if h == -2 {
        thread_by_id(unsafe { crate::process::GetCurrentThreadId() })
    } else {
        match table().open.get(&h) {
            Some(Object::Thread(t)) => Some(t.clone()),
            _ => None,
        }
    };
    if t.is_none() {
        crate::fail(crate::ERROR_INVALID_HANDLE);
    }
    t
}

/// A new handle onto the thread with that id (the access asked is not checked: every handle
/// here can do everything). 0, "invalid parameter", when the process has no such thread.
#[no_mangle]
pub unsafe extern "win64" fn OpenThread(_access: u32, _inherit: i32, id: u32) -> isize {
    match thread_by_id(id) {
        Some(t) => open(Object::Thread(t)),
        None => {
            crate::fail(crate::ERROR_INVALID_PARAMETER);
            0
        }
    }
}

/// The system id of the thread behind `h` (0 for one not started yet); None, with the error,
/// for a handle that is no thread's.
pub(crate) fn thread_id(h: isize) -> Option<u32> {
    thread_of(h).map(|t| t.id.load(std::sync::atomic::Ordering::Acquire))
}

/// A thread held by SuspendThread has its suspend count lowered, and runs again at 0
/// (`crate::suspend`); a thread made suspended starts; any other is answered "was not
/// suspended" (0). The count before the call, or u32::MAX for a handle that is no thread's.
#[no_mangle]
pub unsafe extern "win64" fn ResumeThread(h: isize) -> u32 {
    // A held thread is found by its handle first, with no lock it may hold.
    if let Some(was) = crate::suspend::resume(h, None) {
        return was;
    }
    let Some(t) = thread_of(h) else { return u32::MAX };
    if let Some(was) = crate::suspend::resume(h, Some(t.id.load(std::sync::atomic::Ordering::Acquire))) {
        return was;
    }
    let lock = table();
    let was = t.suspended.swap(false, std::sync::atomic::Ordering::AcqRel) as u32;
    lock.wake_thread(&t);
    was
}
/// CreateToolhelp32Snapshot of the threads (TH32CS_SNAPTHREAD): the threads of this process as
/// they are now (Linux's own list of them), for Thread32First and Thread32Next. Windows lists
/// every process's threads there, each with its process's id; here only this process's are
/// listed, its own threads being the only Windows ones. Any other kind of snapshot (processes,
/// modules, heaps) is not written: refused with ERROR_NOT_SUPPORTED (INVALID_HANDLE_VALUE).
#[no_mangle]
pub unsafe extern "win64" fn CreateToolhelp32Snapshot(flags: u32, _pid: u32) -> isize {
    const TH32CS_SNAPTHREAD: u32 = 4;
    if flags & !0x8000_0000 != TH32CS_SNAPTHREAD {
        crate::fail(ERROR_NOT_SUPPORTED);
        return -1;
    }
    let mut ids: Vec<u32> = std::fs::read_dir("/proc/self/task").map(|d| d.flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect()).unwrap_or_default();
    ids.sort_unstable();
    open(Object::Threads(ids, 0))
}

/// THREADENTRY32: its size (asked of the caller), a use count, the thread's and its process's
/// ids, its base and delta priorities, flags.
#[repr(C)]
pub struct ThreadEntry {
    pub size: u32,
    pub usage: u32,
    pub tid: u32,
    pub pid: u32,
    pub base_priority: i32,
    pub delta_priority: i32,
    pub flags: u32,
}

/// The snapshot's next thread written to `entry`; 0 with ERROR_NO_MORE_FILES past the last,
/// ERROR_INVALID_HANDLE for a handle that is no thread snapshot, ERROR_BAD_LENGTH for an entry
/// whose size is too small. A thread's base priority is Windows' normal one (8) and its delta
/// the priority SetThreadPriority gave it (0 for one never set).
unsafe fn next_thread(snap: isize, entry: *mut ThreadEntry, first: bool) -> i32 {
    const ERROR_NO_MORE_FILES: u32 = 18;
    const ERROR_BAD_LENGTH: u32 = 24;
    if entry.is_null() || unsafe { (*entry).size } < std::mem::size_of::<ThreadEntry>() as u32 {
        crate::fail(ERROR_BAD_LENGTH);
        return 0;
    }
    let tid = {
        let mut t = table();
        let Some(Object::Threads(ids, next)) = t.open.get_mut(&snap) else {
            crate::fail(crate::ERROR_INVALID_HANDLE);
            return 0;
        };
        if first {
            *next = 0;
        }
        let Some(&tid) = ids.get(*next) else {
            crate::fail(ERROR_NO_MORE_FILES);
            return 0;
        };
        *next += 1;
        tid
    };
    let delta = THREADS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|t| t.id.load(std::sync::atomic::Ordering::Relaxed) == tid).map_or(0, |t| t.priority.load(std::sync::atomic::Ordering::Relaxed));
    unsafe { *entry = ThreadEntry { size: (*entry).size, usage: 0, tid, pid: crate::process::GetCurrentProcessId(), base_priority: 8, delta_priority: delta, flags: 0 } };
    1
}
#[no_mangle]
pub unsafe extern "win64" fn Thread32First(snap: isize, entry: *mut ThreadEntry) -> i32 {
    unsafe { next_thread(snap, entry, true) }
}
#[no_mangle]
pub unsafe extern "win64" fn Thread32Next(snap: isize, entry: *mut ThreadEntry) -> i32 {
    unsafe { next_thread(snap, entry, false) }
}

const STILL_ACTIVE: u32 = 259;
#[no_mangle]
pub unsafe extern "win64" fn GetExitCodeThread(h: isize, code: *mut u32) -> i32 {
    let Some(t) = thread_of(h) else { return 0 };
    unsafe { *code = if t.ended() { t.code.load(std::sync::atomic::Ordering::Acquire) } else { STILL_ACTIVE } };
    1
}
#[no_mangle]
pub unsafe extern "win64" fn GetThreadId(h: isize) -> u32 {
    thread_of(h).map_or(0, |t| t.id.load(std::sync::atomic::Ordering::Acquire))
}
/// The priority is kept for the thread and given back by GetThreadPriority. It is not applied:
/// this system gives every thread of a plain process the same standing, and raising one needs
/// rights the process does not have.
#[no_mangle]
pub unsafe extern "win64" fn SetThreadPriority(h: isize, priority: i32) -> i32 {
    // Windows' levels: -15 (idle), -2..=2, and 15 (time critical).
    if !matches!(priority, -15 | -2..=2 | 15) {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    match thread_of(h) {
        Some(t) => {
            t.priority.store(priority, std::sync::atomic::Ordering::Release);
            1
        }
        None => 0,
    }
}
/// The priority last set (0, normal, when none was); 0x7fffffff for a bad handle, as on Windows.
#[no_mangle]
pub unsafe extern "win64" fn GetThreadPriority(h: isize) -> i32 {
    thread_of(h).map_or(0x7fff_ffff, |t| t.priority.load(std::sync::atomic::Ordering::Acquire))
}

#[cfg(test)]
#[allow(unused_unsafe)]
mod tests {
    use super::*;

    #[test]
    fn a_named_mutex_made_twice_says_it_existed() {
        unsafe {
            let n: Vec<u16> = "win-test-mutex\0".encode_utf16().collect();
            let a = CreateMutexW(0, 0, n.as_ptr());
            assert!(a != 0 && a % 4 == 0);
            assert_eq!(crate::process::GetLastError(), 0);
            let b = CreateMutexW(0, 0, n.as_ptr());
            assert_eq!(crate::process::GetLastError(), ERROR_ALREADY_EXISTS);
            assert_ne!(a, b);
            assert_eq!((CloseHandle(a), CloseHandle(b), CloseHandle(a)), (1, 1, 0));
            assert_eq!(crate::process::GetLastError(), crate::ERROR_INVALID_HANDLE);
        }
    }

    unsafe extern "win64" fn body(arg: *mut c_void) -> u32 {
        // The thread is in Windows' world: its own block is its gs base.
        assert_eq!(crate::teb::gs_base(), crate::teb::enter());
        let go = arg as isize;
        assert_eq!(unsafe { WaitForSingleObject(go, 5000) }, WAIT_OBJECT_0);
        41 + 1
    }

    #[test]
    fn threads_events_and_semaphores_wait_as_on_windows() {
        unsafe {
            // An auto-reset event lets one wait through; a manual one stays set.
            let auto = CreateEventW(0, 0, 0, std::ptr::null());
            assert_eq!(WaitForSingleObject(auto, 0), WAIT_TIMEOUT);
            assert_eq!(SetEvent(auto), 1);
            assert_eq!((WaitForSingleObject(auto, 0), WaitForSingleObject(auto, 0)), (WAIT_OBJECT_0, WAIT_TIMEOUT));
            let manual = CreateEventW(0, 1, 1, std::ptr::null());
            assert_eq!((WaitForSingleObject(manual, 0), WaitForSingleObject(manual, 0)), (WAIT_OBJECT_0, WAIT_OBJECT_0));
            // A semaphore counts down; its bounds are checked.
            let s = CreateSemaphoreW(0, 2, 2, std::ptr::null());
            assert_eq!((WaitForSingleObject(s, 0), WaitForSingleObject(s, 0), WaitForSingleObject(s, 0)), (0, 0, WAIT_TIMEOUT));
            assert_eq!(CreateSemaphoreW(0, 3, 2, std::ptr::null()), 0);
            let mut before = -1;
            assert_eq!((ReleaseSemaphore(s, 2, &mut before), before), (1, 0));
            assert_eq!(ReleaseSemaphore(s, 1, std::ptr::null_mut()), 0, "past its maximum: refused whole");
            assert_eq!((WaitForSingleObject(s, 0), WaitForSingleObject(s, 0)), (0, 0));
            // A timed wait takes about its time.
            let t0 = Instant::now();
            assert_eq!(WaitForSingleObject(auto, 30), WAIT_TIMEOUT);
            assert!(t0.elapsed() >= Duration::from_millis(30));
            // A thread made suspended runs only once resumed; its handle is signalled at its end.
            let mut id = 0;
            let go = CreateEventW(0, 0, 0, std::ptr::null());
            let th = CreateThread(0, 0, body, go as *mut c_void, CREATE_SUSPENDED, &mut id);
            assert!(th != 0 && id != 0 && id != crate::process::GetCurrentThreadId());
            assert_eq!(GetThreadId(th), id);
            let mut code = 0;
            assert_eq!((GetExitCodeThread(th, &mut code), code), (1, STILL_ACTIVE));
            assert_eq!(ResumeThread(th), 1);
            // Any of two: the event is not set and the thread waits on it, so nothing yet.
            assert_eq!(WaitForMultipleObjects(2, [auto, th].as_ptr(), 0, 20), WAIT_TIMEOUT);
            SetEvent(go);
            assert_eq!(WaitForMultipleObjects(2, [auto, th].as_ptr(), 0, 5000), WAIT_OBJECT_0 + 1, "the second of the two");
            assert_eq!((GetExitCodeThread(th, &mut code), code), (1, 42));
            // A second handle onto a thread, by its id: the calling thread's own here. It is
            // not signalled while the thread runs; its priority is kept; the pseudo-handle is
            // the same thread.
            let me = OpenThread(0x1f_ffff, 0, crate::process::GetCurrentThreadId());
            assert!(me != 0 && GetThreadId(me) == crate::process::GetCurrentThreadId());
            assert_eq!(WaitForSingleObject(me, 0), WAIT_TIMEOUT);
            assert_eq!((GetThreadPriority(me), SetThreadPriority(-2, 2), GetThreadPriority(me), SetThreadPriority(me, 7)), (0, 1, 2, 0));
            assert_eq!((OpenThread(0, 0, 0x7fff_fff0), GetThreadPriority(0x7777_0000)), (0, 0x7fff_ffff));
            // A handle opened onto a running thread is signalled when it ends, even after
            // the first handle was closed.
            let go2 = CreateEventW(0, 0, 0, std::ptr::null());
            let mut id2 = 0;
            let first = CreateThread(0, 0, body, go2 as *mut c_void, 0, &mut id2);
            let second = OpenThread(0, 0, id2);
            assert!(second != 0 && second != first && CloseHandle(first) == 1);
            assert_eq!(WaitForSingleObject(second, 20), WAIT_TIMEOUT);
            SetEvent(go2);
            assert_eq!(WaitForSingleObject(second, 5000), WAIT_OBJECT_0);
            assert_eq!((GetExitCodeThread(second, &mut code), code), (1, 42));
            for h in [me, second, go2] {
                CloseHandle(h);
            }
            // All of two: only when both are ready, and both are taken together.
            SetEvent(auto);
            assert_eq!(WaitForMultipleObjects(2, [auto, s].as_ptr(), 1, 0), WAIT_TIMEOUT);
            assert_eq!(WaitForSingleObject(auto, 0), WAIT_OBJECT_0, "the failed wait took nothing");
            assert_eq!(WaitForSingleObject(0x7777_0000, 0), WAIT_FAILED);
            // A mutex is its owner's until released as often as taken; a reset event is unset.
            let m = CreateMutexW(0, 1, std::ptr::null());
            assert_eq!(WaitForSingleObject(m, 0), WAIT_OBJECT_0, "the owner again");
            let mh = m as usize;
            assert_eq!(std::thread::spawn(move || unsafe { (WaitForSingleObject(mh as isize, 0), ReleaseMutex(mh as isize)) }).join().unwrap(), (WAIT_TIMEOUT, 0));
            assert_eq!((ReleaseMutex(m), ReleaseMutex(m), ReleaseMutex(m)), (1, 1, 0));
            assert_eq!(std::thread::spawn(move || unsafe { WaitForSingleObject(mh as isize, 0) }).join().unwrap(), WAIT_OBJECT_0);
            SetEvent(manual);
            assert_eq!((ResetEvent(manual), WaitForSingleObject(manual, 0)), (1, WAIT_TIMEOUT));
            CloseHandle(m);
            for h in [auto, manual, s, go, th] {
                assert_eq!(CloseHandle(h), 1);
            }
        }
    }

    /// A signal wakes the threads waiting on its handle and no others: six threads each wait on
    /// an event of its own; the first event set, its thread returns, and the five others are
    /// still asleep, never woken (the form with one condition for every signal woke all of them,
    /// each then queueing for the table's lock: run p-smp30). A wait over leaves no note.
    #[test]
    fn a_signal_wakes_only_the_threads_waiting_on_its_handle() {
        unsafe {
            let events: Vec<isize> = (0..6).map(|_| CreateEventW(0, 0, 0, std::ptr::null())).collect();
            let mut threads: Vec<_> = events.iter().map(|&e| std::thread::spawn(move || unsafe { WaitForSingleObject(e, 20_000) })).collect();
            let t0 = Instant::now();
            while events.iter().any(|e| !table().waiting.contains_key(e)) {
                assert!(t0.elapsed() < Duration::from_secs(10), "every thread noted beside its event");
                std::thread::yield_now();
            }
            let words = |e: isize| table().waiting.get(&e).map(|v| v.iter().map(|w| w.word.load(Ordering::Acquire)).collect::<Vec<u32>>());
            assert_eq!(SetEvent(events[0]), 1);
            assert_eq!(threads.remove(0).join().unwrap(), WAIT_OBJECT_0);
            for &e in &events[1..] {
                assert_eq!(words(e), Some(vec![0]), "a thread waiting on another event is not woken");
            }
            // A semaphore's release wakes its own waiter likewise.
            let s = CreateSemaphoreW(0, 0, 1, std::ptr::null());
            let on_s = std::thread::spawn(move || unsafe { WaitForSingleObject(s, 20_000) });
            while !table().waiting.contains_key(&s) {
                assert!(t0.elapsed() < Duration::from_secs(10));
                std::thread::yield_now();
            }
            assert_eq!(ReleaseSemaphore(s, 1, std::ptr::null_mut()), 1);
            assert_eq!(on_s.join().unwrap(), WAIT_OBJECT_0);
            for &e in &events[1..] {
                assert_eq!(words(e), Some(vec![0]));
                SetEvent(e);
            }
            for t in threads {
                assert_eq!(t.join().unwrap(), WAIT_OBJECT_0);
            }
            assert!(events.iter().chain([&s]).all(|e| !table().waiting.contains_key(e)), "no note left once the waits are over");
            for h in events.into_iter().chain([s]) {
                assert_eq!(CloseHandle(h), 1);
            }
        }
    }

    /// A measure, not a check (ignored; run alone with `--ignored --nocapture`): two threads
    /// hand an auto-reset event back and forth while sixty others wait on events of their own,
    /// as the game's job threads do: the time of one hand-over (66.9 us with one condition every
    /// signal woke, 4.8 us with each waiter woken alone: 2026-12-02, Ryzen 7 5800X).
    #[test]
    #[ignore]
    fn what_a_hand_over_costs_beside_sixty_waiting_threads() {
        unsafe {
            let idle: Vec<isize> = (0..60).map(|_| CreateEventW(0, 0, 0, std::ptr::null())).collect();
            let sleepers: Vec<_> = idle.iter().map(|&e| std::thread::spawn(move || unsafe { WaitForSingleObject(e, INFINITE) })).collect();
            let (ping, pong) = (CreateEventW(0, 0, 0, std::ptr::null()), CreateEventW(0, 0, 0, std::ptr::null()));
            const N: u32 = 20_000;
            let other = std::thread::spawn(move || unsafe {
                for _ in 0..N {
                    assert_eq!(WaitForSingleObject(ping, 5000), WAIT_OBJECT_0, "a hand-over lost");
                    SetEvent(pong);
                }
            });
            let t = Instant::now();
            for _ in 0..N {
                SetEvent(ping);
                assert_eq!(WaitForSingleObject(pong, 5000), WAIT_OBJECT_0, "a hand-over lost");
            }
            let each = t.elapsed().as_nanos() as f64 / N as f64 / 2.0;
            other.join().unwrap();
            for &e in &idle {
                SetEvent(e);
            }
            for s in sleepers {
                assert_eq!(s.join().unwrap(), WAIT_OBJECT_0);
            }
            eprintln!("one hand-over beside sixty waiting threads: {each:.0} ns");
            for h in idle.into_iter().chain([ping, pong]) {
                CloseHandle(h);
            }
        }
    }

    #[test]
    fn a_threads_stack_is_its_reserve_not_its_first_commit() {
        assert_eq!(stack_reserve(0, 0), 1 << 20, "the default");
        assert_eq!(stack_reserve(64 << 10, 0), 1 << 20, "a small first commit keeps the default reserve");
        assert_eq!(stack_reserve((1 << 20) + 1, 0), 2 << 20, "a larger one rounded up to whole MiB");
        assert_eq!(stack_reserve(256 << 10, 0x1_0000), 256 << 10, "a reservation asked as such");
        assert_eq!(stack_reserve(4096, 0x1_0000), 64 << 10);
    }

    #[test]
    fn a_snapshot_lists_the_processs_threads() {
        unsafe {
            let (tx, rx) = std::sync::mpsc::channel();
            let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
            let t = std::thread::spawn(move || {
                tx.send(crate::process::GetCurrentThreadId()).unwrap();
                let _ = stop_rx.recv();
            });
            let other = rx.recv().unwrap();
            let snap = CreateToolhelp32Snapshot(4, 0);
            assert!(snap != 0 && snap != -1);
            let mut e = ThreadEntry { size: 28, usage: 0, tid: 0, pid: 0, base_priority: 0, delta_priority: 0, flags: 0 };
            let mut seen = Vec::new();
            let mut more = Thread32First(snap, &mut e);
            while more != 0 {
                assert_eq!((e.pid, e.base_priority), (crate::process::GetCurrentProcessId(), 8));
                seen.push(e.tid);
                more = Thread32Next(snap, &mut e);
            }
            assert_eq!(crate::process::GetLastError(), 18, "the list ends with ERROR_NO_MORE_FILES");
            assert!(seen.contains(&crate::process::GetCurrentThreadId()) && seen.contains(&other), "{seen:?}");
            assert_eq!(Thread32First(snap, &mut ThreadEntry { size: 4, ..e }), 0, "an entry too small");
            assert_eq!((Thread32First(snap, &mut e), e.tid), (1, seen[0]), "First starts again");
            assert_eq!(WaitForSingleObject(snap, 0), WAIT_FAILED);
            assert_eq!(CloseHandle(snap), 1);
            assert_eq!((CreateToolhelp32Snapshot(2, 0), crate::process::GetLastError()), (-1, ERROR_NOT_SUPPORTED), "processes are not written");
            stop_tx.send(()).unwrap();
            t.join().unwrap();
        }
    }

    #[test]
    fn a_section_is_memory_of_its_own_shown_by_views() {
        use crate::memory::{unmap_view, LINE, PAGE};
        use crate::process::GetLastError;
        unsafe {
            // 100 KiB asked: a section of 25 pages, read and written.
            let s = CreateFileMappingW(-1, 0, 0x04 | SEC_COMMIT, 0, 100 << 10, std::ptr::null());
            assert!(s != 0 && s % 4 == 0);
            // What is not written is refused with its error: a file's section, a name, an image.
            let n: Vec<u16> = "win-test-section\0".encode_utf16().collect();
            assert_eq!((CreateFileMappingW(-1, 0, 0x04, 0, 4096, n.as_ptr()), GetLastError()), (0, ERROR_NOT_SUPPORTED));
            assert_eq!((CreateFileMappingW(0x1234, 0, 0x04, 0, 4096, std::ptr::null()), GetLastError()), (0, ERROR_NOT_SUPPORTED));
            assert_eq!((CreateFileMappingW(-1, 0, 0x04 | 0x100_0000, 0, 4096, std::ptr::null()), GetLastError()), (0, crate::ERROR_INVALID_PARAMETER));
            assert_eq!((CreateFileMappingW(-1, 0, 0x04, 0, 0, std::ptr::null()), GetLastError()), (0, crate::ERROR_INVALID_PARAMETER), "no size");
            assert_eq!((CreateFileMappingW(-1, 0, 0x01, 0, 4096, std::ptr::null()), GetLastError()), (0, crate::ERROR_INVALID_PARAMETER), "a section nothing could read");
            // Two views anywhere, the whole and its second line: one memory.
            let whole = section_view(s, 0, 0, 0, 0x04, false);
            let part = section_view(s, LINE as u64, PAGE, 0, 0x02, false);
            assert!(whole != 0 && part != 0 && whole % LINE == 0 && part % LINE == 0);
            *((whole + LINE + 16) as *mut u32) = 0xabcd;
            assert_eq!(*((part + 16) as *const u32), 0xabcd);
            let mut i = crate::memory::Info::default();
            crate::memory::VirtualQuery(whole, &mut i, 48);
            assert_eq!((i.size, i.kind), (25 * PAGE, crate::memory::MEM_MAPPED), "to the section's end, in whole pages");
            // Off the line, past the end, or on no section: refused, each with its error.
            assert_eq!((section_view(s, PAGE as u64, PAGE, 0, 0x04, false), GetLastError()), (0, ERROR_MAPPED_ALIGNMENT));
            assert_eq!((section_view(s, LINE as u64, LINE, 0, 0x04, false), GetLastError()), (0, crate::ERROR_ACCESS_DENIED));
            let event = CreateEventW(0, 0, 0, std::ptr::null());
            assert_eq!((section_view(event, 0, 0, 0, 0x04, false), GetLastError()), (0, crate::ERROR_INVALID_HANDLE));
            // A section made read-only gives no writable view.
            let ro = CreateFileMappingW(-1, 0, 0x02, 0, 4096, std::ptr::null());
            assert_eq!((section_view(ro, 0, 0, 0, 0x04, false), GetLastError()), (0, crate::ERROR_ACCESS_DENIED));
            let seen = section_view(ro, 0, 0, 0, 0x02, false);
            assert!(seen != 0 && *(seen as *const u8) == 0);
            // A section is not waited on; its views outlive its handle.
            assert_eq!(WaitForSingleObject(s, 0), WAIT_FAILED);
            assert_eq!((CloseHandle(s), CloseHandle(ro), CloseHandle(event), CloseHandle(s)), (1, 1, 1, 0));
            assert_eq!(*((part + 16) as *const u32), 0xabcd);
            assert!(unmap_view(whole, false) && unmap_view(part, false) && unmap_view(seen, false));
        }
    }
}
