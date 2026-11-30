//! Functions the game calls once or twice on its way in (seen as "unwritten" in the runs before
//! they were written here): its stack's limits, a locale's number, thread placement hints,
//! vectored exception handlers with RaiseException, the event-tracing provider calls, and the
//! few socket-library calls the game makes before it learns there is no network.

use std::sync::Mutex;

extern "C" {
    fn pthread_self() -> usize;
    fn pthread_getattr_np(thread: usize, attr: *mut [u64; 8]) -> i32;
    fn pthread_attr_getstack(attr: *const [u64; 8], addr: *mut usize, size: *mut usize) -> i32;
    fn pthread_attr_destroy(attr: *mut [u64; 8]) -> i32;
    fn gethostname(name: *mut u8, len: usize) -> i32;
}

// --- The stack -------------------------------------------------------------------------------

/// The calling thread's stack as this system gave it: its lowest and its highest address.
pub fn stack_limits() -> (usize, usize) {
    let mut attr = [0u64; 8];
    let (mut at, mut size) = (0usize, 0usize);
    unsafe {
        if pthread_getattr_np(pthread_self(), &mut attr) != 0 {
            return (0, 0);
        }
        pthread_attr_getstack(&attr, &mut at, &mut size);
        pthread_attr_destroy(&mut attr);
    }
    (at, at + size)
}

#[no_mangle]
pub unsafe extern "win64" fn GetCurrentThreadStackLimits(low: *mut usize, high: *mut usize) {
    let (l, h) = stack_limits();
    unsafe {
        if !low.is_null() {
            *low = l;
        }
        if !high.is_null() {
            *high = h;
        }
    }
}

// --- Locales ---------------------------------------------------------------------------------

/// Windows' locale numbers (LCIDs) for the names a game asks: the languages a console title
/// ships in, each with its usual regions, and the neutral languages.
const LCIDS: &[(&str, u32)] = &[
    ("ar-SA", 0x0401), ("zh-TW", 0x0404), ("cs-CZ", 0x0405), ("da-DK", 0x0406), ("de-DE", 0x0407),
    ("el-GR", 0x0408), ("en-US", 0x0409), ("fi-FI", 0x040b), ("fr-FR", 0x040c), ("he-IL", 0x040d),
    ("hu-HU", 0x040e), ("it-IT", 0x0410), ("ja-JP", 0x0411), ("ko-KR", 0x0412), ("nl-NL", 0x0413),
    ("nb-NO", 0x0414), ("pl-PL", 0x0415), ("pt-BR", 0x0416), ("ro-RO", 0x0418), ("ru-RU", 0x0419),
    ("sk-SK", 0x041b), ("sv-SE", 0x041d), ("th-TH", 0x041e), ("tr-TR", 0x041f), ("uk-UA", 0x0422),
    ("id-ID", 0x0421), ("vi-VN", 0x042a), ("zh-CN", 0x0804), ("de-CH", 0x0807), ("en-GB", 0x0809),
    ("es-MX", 0x080a), ("fr-BE", 0x080c), ("it-CH", 0x0810), ("nl-BE", 0x0813), ("pt-PT", 0x0816),
    ("zh-HK", 0x0c04), ("de-AT", 0x0c07), ("en-AU", 0x0c09), ("es-ES", 0x0c0a), ("fr-CA", 0x0c0c),
    ("en-CA", 0x1009), ("fr-CH", 0x100c), ("zh-SG", 0x1004), ("en-NZ", 0x1409), ("en-IE", 0x1809),
    ("es-AR", 0x2c0a), ("es-CO", 0x240a), ("es-CL", 0x340a), ("es-US", 0x540a), ("en-IN", 0x4009),
    ("ar", 0x01), ("cs", 0x05), ("da", 0x06), ("de", 0x07), ("el", 0x08), ("en", 0x09), ("es", 0x0a),
    ("fi", 0x0b), ("fr", 0x0c), ("he", 0x0d), ("hu", 0x0e), ("it", 0x10), ("ja", 0x11), ("ko", 0x12),
    ("nl", 0x13), ("nb", 0x14), ("pl", 0x15), ("pt", 0x16), ("ro", 0x18), ("ru", 0x19), ("sk", 0x1b),
    ("sv", 0x1d), ("th", 0x1e), ("tr", 0x1f), ("id", 0x21), ("uk", 0x22), ("vi", 0x2a), ("zh", 0x7804),
];
const LOCALE_INVARIANT: u32 = 0x007f;

/// The LCID of a locale name (any case); null or "!x-sys-default-locale" name the user's own,
/// "" the invariant locale. A name with no number here: 0, ERROR_INVALID_PARAMETER, as Windows
/// answers a name it does not know.
#[no_mangle]
pub unsafe extern "win64" fn LocaleNameToLCID(name: *const u16, _flags: u32) -> u32 {
    let n = if name.is_null() { "!x-sys-default-locale".to_string() } else { unsafe { crate::wide(name) } };
    lcid_of(&n).unwrap_or_else(|| {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        0
    })
}
fn lcid_of(name: &str) -> Option<u32> {
    let name = match name {
        "" => return Some(LOCALE_INVARIANT),
        "!x-sys-default-locale" => crate::system::user_locale().0,
        n => n.to_string(),
    };
    LCIDS.iter().find(|(n, _)| n.eq_ignore_ascii_case(&name)).map(|&(_, id)| id)
}

// --- Thread placement ------------------------------------------------------------------------

/// SetThreadAffinityMask: the thread moved to the processors of `mask` (group 0), and the mask it
/// had before; 0 and the last error when refused (as SetThreadGroupAffinity refuses).
#[no_mangle]
pub unsafe extern "win64" fn SetThreadAffinityMask(thread: isize, mask: usize) -> usize {
    let new = crate::affinity::GroupAffinity { mask: mask as u64, group: 0, reserved: [0; 3] };
    let mut was = crate::affinity::GroupAffinity::default();
    if unsafe { crate::affinity::SetThreadGroupAffinity(thread, &new, &mut was) } == 0 {
        return 0;
    }
    was.mask as usize
}

/// PROCESSOR_NUMBER.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct ProcessorNumber {
    pub group: u16,
    pub number: u8,
    pub reserved: u8,
}

/// Each thread's ideal processor as last set (by this system's thread id; the caller itself is 0
/// in `thread_id`'s answer, so it is looked up by its own id).
static IDEAL: Mutex<Vec<(i32, u8)>> = Mutex::new(Vec::new());

/// SetThreadIdealProcessorEx: the processor the thread would rather run on. This system's
/// scheduler takes no such hint (only a hard mask, which would be a different request), so the
/// choice is kept and given back as the previous one at the next call, as Windows does; a
/// group other than 0 or a processor this machine has not got is refused with
/// ERROR_INVALID_PARAMETER. A thread never set reads processor 0 as its previous one.
#[no_mangle]
pub unsafe extern "win64" fn SetThreadIdealProcessorEx(thread: isize, ideal: *const ProcessorNumber, previous: *mut ProcessorNumber) -> i32 {
    let Some(ideal) = (unsafe { ideal.as_ref() }) else {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    };
    let count = crate::system::processors().iter().find(|r| r.relation == 3).map_or(1, |r| (r.mask as u64).count_ones());
    if ideal.group != 0 || u32::from(ideal.number) >= count {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    let Some(id) = crate::affinity::thread_of(thread) else { return 0 };
    let id = if id == 0 { (unsafe { crate::process::GetCurrentThreadId() }) as i32 } else { id };
    let mut list = IDEAL.lock().unwrap_or_else(|e| e.into_inner());
    let before = match list.iter_mut().find(|(t, _)| *t == id) {
        Some(e) => std::mem::replace(&mut e.1, ideal.number),
        None => {
            list.push((id, ideal.number));
            0
        }
    };
    if !previous.is_null() {
        unsafe { *previous = ProcessorNumber { group: 0, number: before, reserved: 0 } };
    }
    1
}

// --- Vectored exception handlers and RaiseException ------------------------------------------

/// A handler the game registered: it takes EXCEPTION_POINTERS and answers -1 (continue where the
/// exception was raised) or 0 (pass it on).
type Handler = unsafe extern "win64" fn(*mut [usize; 2]) -> i32;

/// The registered handlers, first to be called first, each with its token.
static HANDLERS: Mutex<Vec<(usize, Handler)>> = Mutex::new(Vec::new());
static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0x1000);

/// AddVectoredExceptionHandler: `handler` put first (`first` non-zero) or last in the list; the
/// token to remove it with. A null handler gives null.
#[no_mangle]
pub unsafe extern "win64" fn AddVectoredExceptionHandler(first: u32, handler: Option<Handler>) -> usize {
    let Some(handler) = handler else { return 0 };
    let token = NEXT.fetch_add(16, std::sync::atomic::Ordering::Relaxed);
    let mut list = HANDLERS.lock().unwrap_or_else(|e| e.into_inner());
    let at = if first != 0 { 0 } else { list.len() };
    list.insert(at, (token, handler));
    token
}

/// RemoveVectoredExceptionHandler: 1 when `token` was in the list, else 0.
#[no_mangle]
pub unsafe extern "win64" fn RemoveVectoredExceptionHandler(token: usize) -> u32 {
    let mut list = HANDLERS.lock().unwrap_or_else(|e| e.into_inner());
    match list.iter().position(|(t, _)| *t == token) {
        Some(i) => {
            list.remove(i);
            1
        }
        None => 0,
    }
}

/// EXCEPTION_RECORD (x64): 152 bytes.
#[repr(C)]
struct Record {
    code: u32,
    flags: u32,
    record: usize,
    address: usize,
    count: u32,
    _pad: u32,
    info: [usize; 15],
}
const _: () = assert!(std::mem::size_of::<Record>() == 152);

// RaiseException: the exception offered to the vectored handlers in their order, with the
// caller's registers as its context (the raise is at the caller's return address, as on
// Windows). A handler answering -1 ends the raise: the call returns. Windows then searches the
// frames' own handlers (structured exception handling); that search is not written here, so an
// exception no vectored handler takes ends the run with its code and place, never silently.
// The entry is a stub that passes its own return address on as a fifth argument.
std::arch::global_asm!(
    ".globl RaiseException",
    "RaiseException:",
    "sub rsp, 0x38",
    "mov rax, [rsp + 0x38]",
    "mov [rsp + 0x20], rax",
    "call {raise}",
    "add rsp, 0x38",
    "ret",
    raise = sym raise,
);
extern "win64" {
    pub fn RaiseException(code: u32, flags: u32, count: u32, args: *const usize);
}

extern "win64" fn raise(code: u32, flags: u32, count: u32, args: *const usize, at: usize) {
    let n = (count as usize).min(15);
    let mut record = Record { code, flags: flags & 1, record: 0, address: at, count: n as u32, _pad: 0, info: [0; 15] };
    if !args.is_null() {
        record.info[..n].copy_from_slice(unsafe { std::slice::from_raw_parts(args, n) });
    }
    // CONTEXT: 1232 bytes, 16-aligned; the caller's registers as this point sees them.
    #[repr(C, align(16))]
    struct Context([u8; 1232]);
    let mut context = Context([0; 1232]);
    unsafe { crate::unwind::RtlCaptureContext(context.0.as_mut_ptr()) };
    context.0[0xf8..0x100].copy_from_slice(&at.to_le_bytes());
    let handlers: Vec<Handler> = HANDLERS.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|h| h.1).collect();
    for h in handlers {
        let mut pointers = [&mut record as *mut Record as usize, context.0.as_mut_ptr() as usize];
        if unsafe { h(&mut pointers) } == -1 {
            return;
        }
    }
    let text = format!("win: exception {code:#x} raised at {} and taken by no handler (the frames' own handlers are not searched on Linux): the run ends here\n", crate::fault::place(at));
    eprint!("{text}");
    std::process::abort()
}

// --- Event tracing (advapi32) ----------------------------------------------------------------
// No tracing session ever listens here: a provider registers and is never enabled, so what it
// writes goes nowhere, which is what Windows does with a provider no session has enabled.

static PROVIDERS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[no_mangle]
pub unsafe extern "win64" fn EventRegister(_provider: *const u8, _callback: usize, _context: usize, handle: *mut u64) -> u32 {
    if handle.is_null() {
        return crate::ERROR_INVALID_PARAMETER;
    }
    unsafe { *handle = PROVIDERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) };
    0
}
#[no_mangle]
pub unsafe extern "win64" fn EventUnregister(_handle: u64) -> u32 {
    0
}
#[no_mangle]
pub unsafe extern "win64" fn EventSetInformation(_handle: u64, _class: u32, _info: usize, _len: u32) -> u32 {
    0
}
/// Never enabled: no session listens.
#[no_mangle]
pub unsafe extern "win64" fn EventEnabled(_handle: u64, _descriptor: usize) -> u8 {
    0
}
#[no_mangle]
pub unsafe extern "win64" fn EventProviderEnabled(_handle: u64, _level: u8, _keyword: u64) -> u8 {
    0
}
#[no_mangle]
pub unsafe extern "win64" fn EventWrite(_handle: u64, _descriptor: usize, _count: u32, _data: usize) -> u32 {
    0
}
#[no_mangle]
pub unsafe extern "win64" fn EventWriteTransfer(_handle: u64, _descriptor: usize, _activity: usize, _related: usize, _count: u32, _data: usize) -> u32 {
    0
}

// --- Sockets (ws2_32) ------------------------------------------------------------------------
// The run has no network: the library starts, the machine has a name, and a name lookup finds
// nothing (WSAHOST_NOT_FOUND), as on a machine with no connection.

const WSAHOST_NOT_FOUND: i32 = 11001;
const WSAEFAULT: i32 = 10014;
const WSANOTINITIALISED: i32 = 10093;

static STARTED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

thread_local! {
    static WSA_LAST: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
}

/// WSAStartup: version 2.2 at most, its description written to `data` (WSADATA, 408 bytes on
/// x64: versions, socket limits, vendor pointer, then the two texts).
#[no_mangle]
pub unsafe extern "win64" fn WSAStartup(asked: u16, data: *mut u8) -> i32 {
    if data.is_null() {
        return WSAEFAULT;
    }
    let (major, minor) = (asked & 0xff, asked >> 8);
    if major < 1 || (major == 1 && minor < 1) {
        return 10092; // WSAVERNOTSUPPORTED
    }
    let version: u16 = if major > 2 || (major == 2 && minor > 2) { 0x0202 } else { asked };
    unsafe {
        std::ptr::write_bytes(data, 0, 408);
        (data as *mut u16).write_unaligned(version);
        (data.add(2) as *mut u16).write_unaligned(0x0202);
        let text = b"WinSock 2.0";
        std::ptr::copy_nonoverlapping(text.as_ptr(), data.add(16), text.len());
        let status = b"Running";
        std::ptr::copy_nonoverlapping(status.as_ptr(), data.add(16 + 257), status.len());
    }
    STARTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    0
}
#[no_mangle]
pub unsafe extern "win64" fn WSACleanup() -> i32 {
    let was = STARTED.load(std::sync::atomic::Ordering::Relaxed);
    if was == 0 {
        WSA_LAST.with(|l| l.set(WSANOTINITIALISED));
        return -1;
    }
    STARTED.store(was - 1, std::sync::atomic::Ordering::Relaxed);
    0
}
#[no_mangle]
pub unsafe extern "win64" fn WSAGetLastError() -> i32 {
    WSA_LAST.with(|l| l.get())
}
#[no_mangle]
pub unsafe extern "win64" fn WSASetLastError(e: i32) {
    WSA_LAST.with(|l| l.set(e))
}

/// gethostname: this machine's name, NUL-ended; -1 and WSAEFAULT when it does not fit.
#[no_mangle]
pub unsafe extern "win64" fn ws_gethostname(out: *mut u8, room: i32) -> i32 {
    let mut name = [0u8; 256];
    if unsafe { gethostname(name.as_mut_ptr(), name.len()) } != 0 {
        name[..9].copy_from_slice(b"localhost");
    }
    let len = name.iter().position(|&b| b == 0).unwrap_or(255);
    if out.is_null() || room < 0 || (room as usize) < len + 1 {
        WSA_LAST.with(|l| l.set(WSAEFAULT));
        return -1;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(name.as_ptr(), out, len);
        *out.add(len) = 0;
    }
    0
}

/// getaddrinfo: nothing is found (no network); `*result` set null.
#[no_mangle]
pub unsafe extern "win64" fn ws_getaddrinfo(_node: *const u8, _service: *const u8, _hints: usize, result: *mut usize) -> i32 {
    if !result.is_null() {
        unsafe { *result = 0 };
    }
    WSA_LAST.with(|l| l.set(WSAHOST_NOT_FOUND));
    WSAHOST_NOT_FOUND
}
#[no_mangle]
pub unsafe extern "win64" fn ws_GetAddrInfoW(_node: *const u16, _service: *const u16, _hints: usize, result: *mut usize) -> i32 {
    unsafe { ws_getaddrinfo(std::ptr::null(), std::ptr::null(), 0, result) }
}
/// freeaddrinfo: no list is ever given, so there is nothing to free.
#[no_mangle]
pub unsafe extern "win64" fn ws_freeaddrinfo(_list: usize) {}

/// The socket library's functions by their Windows names (some named `ws_` here so as not to
/// stand in for this system's own C library functions of the same name).
pub(crate) fn written() -> Vec<(&'static str, usize)> {
    vec![
        ("WSAStartup", WSAStartup as *const () as usize),
        ("WSACleanup", WSACleanup as *const () as usize),
        ("WSAGetLastError", WSAGetLastError as *const () as usize),
        ("WSASetLastError", WSASetLastError as *const () as usize),
        ("gethostname", ws_gethostname as *const () as usize),
        ("getaddrinfo", ws_getaddrinfo as *const () as usize),
        ("GetAddrInfoW", ws_GetAddrInfoW as *const () as usize),
        ("freeaddrinfo", ws_freeaddrinfo as *const () as usize),
        ("GetCurrentThreadStackLimits", GetCurrentThreadStackLimits as *const () as usize),
        ("LocaleNameToLCID", LocaleNameToLCID as *const () as usize),
        ("SetThreadAffinityMask", SetThreadAffinityMask as *const () as usize),
        ("SetThreadIdealProcessorEx", SetThreadIdealProcessorEx as *const () as usize),
        ("AddVectoredExceptionHandler", AddVectoredExceptionHandler as *const () as usize),
        ("RemoveVectoredExceptionHandler", RemoveVectoredExceptionHandler as *const () as usize),
        ("RaiseException", RaiseException as *const () as usize),
        ("EventRegister", EventRegister as *const () as usize),
        ("EventUnregister", EventUnregister as *const () as usize),
        ("EventSetInformation", EventSetInformation as *const () as usize),
        ("EventEnabled", EventEnabled as *const () as usize),
        ("EventProviderEnabled", EventProviderEnabled as *const () as usize),
        ("EventWrite", EventWrite as *const () as usize),
        ("EventWriteTransfer", EventWriteTransfer as *const () as usize),
    ]
}

/// ws2_32's exports by ordinal (the numbers every Windows version keeps for them), for imports
/// that name a function by number only.
pub(crate) fn ws2_32_ordinal(n: usize) -> Option<&'static str> {
    Some(match n {
        57 => "gethostname",
        111 => "WSAGetLastError",
        112 => "WSASetLastError",
        115 => "WSAStartup",
        116 => "WSACleanup",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stack_limits_hold_a_local() {
        let mut here = 0usize;
        let (mut lo, mut hi) = (0, 0);
        unsafe { GetCurrentThreadStackLimits(&mut lo, &mut hi) };
        let at = &mut here as *mut usize as usize;
        assert!(lo < at && at < hi, "{lo:#x} {at:#x} {hi:#x}");
    }

    #[test]
    fn a_locale_name_gives_its_number() {
        let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        unsafe {
            assert_eq!(LocaleNameToLCID(w("en-US").as_ptr(), 0), 0x409);
            assert_eq!(LocaleNameToLCID(w("FR-fr").as_ptr(), 0), 0x40c);
            assert_eq!(LocaleNameToLCID(w("").as_ptr(), 0), 0x7f);
            assert_eq!(LocaleNameToLCID(w("xx-YY").as_ptr(), 0), 0);
            assert_eq!(crate::process::GetLastError(), crate::ERROR_INVALID_PARAMETER);
        }
    }

    static SEEN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    unsafe extern "win64" fn takes_it(p: *mut [usize; 2]) -> i32 {
        let record = unsafe { (*p)[0] as *const Record };
        let r = unsafe { &*record };
        if r.code != 0x406d_1388 {
            return 0;
        }
        SEEN.store(r.info[0] + r.info[1] * 10 + r.count as usize * 100, std::sync::atomic::Ordering::SeqCst);
        -1
    }
    unsafe extern "win64" fn passes_on(_p: *mut [usize; 2]) -> i32 {
        0
    }

    #[test]
    fn a_raised_exception_reaches_the_handlers_and_one_that_takes_it_ends_the_raise() {
        unsafe {
            let a = AddVectoredExceptionHandler(0, Some(passes_on));
            let b = AddVectoredExceptionHandler(1, Some(takes_it));
            assert!(a != 0 && b != 0 && a != b);
            RaiseException(0x406d_1388, 0, 2, [3usize, 4].as_ptr());
            assert_eq!(SEEN.load(std::sync::atomic::Ordering::SeqCst), 3 + 40 + 200);
            assert_eq!(RemoveVectoredExceptionHandler(b), 1);
            assert_eq!(RemoveVectoredExceptionHandler(b), 0, "once only");
            assert_eq!(RemoveVectoredExceptionHandler(a), 1);
        }
    }

    #[test]
    fn the_socket_library_starts_and_finds_no_name() {
        unsafe {
            let mut data = [0xccu8; 408];
            assert_eq!(WSAStartup(0x0202, data.as_mut_ptr()), 0);
            assert_eq!(u16::from_le_bytes([data[0], data[1]]), 0x0202);
            let mut name = [0u8; 256];
            assert_eq!(ws_gethostname(name.as_mut_ptr(), 256), 0);
            assert!(name[0] != 0);
            assert_eq!(ws_gethostname(name.as_mut_ptr(), 1), -1);
            let mut result = 5usize;
            assert_eq!(ws_getaddrinfo(c"example.com".as_ptr() as _, std::ptr::null(), 0, &mut result), WSAHOST_NOT_FOUND);
            assert_eq!(result, 0);
            assert_eq!(WSACleanup(), 0);
            assert_eq!(ws2_32_ordinal(115), Some("WSAStartup"));
        }
    }
}
