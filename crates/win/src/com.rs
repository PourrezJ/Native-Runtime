//! ole32's first calls: a thread's COM apartment, and COM's task memory.
//!
//! There is no COM on Linux: no class store, no marshalling, no apartment threads. What is
//! written here is what these calls themselves keep and answer on Windows, which needs none of
//! that: per thread, how often COM was initialized and in which model (it decides S_OK, S_FALSE
//! or RPC_E_CHANGED_MODE), and task memory, which is the C allocator's. Making an object
//! (CoCreateInstance) knows one class, the sound endpoint enumerator (`audio.rs`); for every
//! other class it answers as Windows does where a component is not installed: no class is
//! registered here.

use std::cell::Cell;
use std::ffi::c_void;

extern "C" {
    fn malloc(n: usize) -> *mut c_void;
    fn free(p: *mut c_void);
}

pub const S_OK: i32 = 0;
pub const S_FALSE: i32 = 1;
pub const E_INVALIDARG: i32 = 0x8007_0057u32 as i32;
pub const RPC_E_CHANGED_MODE: i32 = 0x8001_0106u32 as i32;
/// The one bit of CoInitializeEx's flags that names the model: set, an apartment of the
/// thread's own; clear (COINIT_MULTITHREADED is 0), the multithreaded one.
pub const COINIT_APARTMENTTHREADED: u32 = 2;

thread_local! {
    /// How often this thread initialized COM (and has not given back), and its model bit.
    static APARTMENT: Cell<(u32, u32)> = const { Cell::new((0, 0)) };
}

/// COM initialized on the calling thread: S_OK the first time, S_FALSE each further time in
/// the same model (each to be given back with CoUninitialize), and RPC_E_CHANGED_MODE, nothing
/// counted, when the thread already has the other model.
#[no_mangle]
pub unsafe extern "win64" fn CoInitializeEx(reserved: usize, flags: u32) -> i32 {
    if reserved != 0 {
        return E_INVALIDARG;
    }
    let model = flags & COINIT_APARTMENTTHREADED;
    APARTMENT.with(|a| match a.get() {
        (0, _) => {
            a.set((1, model));
            S_OK
        }
        (n, m) if m == model => {
            a.set((n + 1, m));
            S_FALSE
        }
        _ => RPC_E_CHANGED_MODE,
    })
}

/// One initialization of the calling thread given back; with none left, nothing.
#[no_mangle]
pub unsafe extern "win64" fn CoUninitialize() {
    APARTMENT.with(|a| {
        let (n, m) = a.get();
        a.set((n.saturating_sub(1), m));
    });
}

/// COM's task memory: a block one side allocates and the other frees. The C allocator's; a
/// block of no bytes is still a block of its own, as on Windows.
#[no_mangle]
pub unsafe extern "win64" fn CoTaskMemAlloc(size: usize) -> *mut c_void {
    unsafe { malloc(size.max(1)) }
}

/// A block from CoTaskMemAlloc freed; null: nothing.
#[no_mangle]
pub unsafe extern "win64" fn CoTaskMemFree(block: *mut c_void) {
    unsafe { free(block) }
}

pub const REGDB_E_CLASSNOTREG: i32 = 0x8004_0154u32 as i32;
pub const E_POINTER: i32 = 0x8000_4003u32 as i32;

/// CoCreateInstance for code built for Windows (the game's import): there is no class store on
/// Linux. The one class made is the sound endpoint enumerator (CLSID_MMDeviceEnumerator, see
/// `audio.rs`), asked through `iid`. Every other class is not registered, and the answer is
/// Windows' own for a component that is not installed: REGDB_E_CLASSNOTREG, with the out
/// pointer null (E_POINTER where there is none). Each such class is said once on the error
/// stream, so a run names what the game looked for. (The runtime's own crates have their
/// CoCreateInstance in `facade`, for Rust callers only.)
#[no_mangle]
pub unsafe extern "win64" fn CoCreateInstance(clsid: *const [u8; 16], outer: *mut c_void, _context: u32, iid: *const [u8; 16], out: *mut *mut c_void) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = std::ptr::null_mut() };
    if !clsid.is_null() && unsafe { *clsid } == crate::audio::CLSID_MMDEVICE_ENUMERATOR {
        return unsafe { crate::audio::create_enumerator(outer, iid, out) };
    }
    if !clsid.is_null() {
        static SAID: std::sync::Mutex<Vec<[u8; 16]>> = std::sync::Mutex::new(Vec::new());
        let c = unsafe { *clsid };
        let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
        if !said.contains(&c) {
            said.push(c);
            let d1 = u32::from_le_bytes(c[..4].try_into().unwrap());
            let (d2, d3) = (u16::from_le_bytes([c[4], c[5]]), u16::from_le_bytes([c[6], c[7]]));
            eprintln!("win: CoCreateInstance of class {d1:08x}-{d2:04x}-{d3:04x}-{:02x}{:02x}-{}: no class is registered here (REGDB_E_CLASSNOTREG)", c[8], c[9], c[10..].iter().map(|b| format!("{b:02x}")).collect::<String>());
        }
    }
    REGDB_E_CLASSNOTREG
}

/// CoCreateGuid: a new identifier of version 4 (random, RFC 4122's variant), from this system's
/// random source. E_POINTER for no place; E_FAIL (0x80004005) should the source fail.
#[no_mangle]
pub unsafe extern "win64" fn CoCreateGuid(out: *mut [u8; 16]) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    let mut g = [0u8; 16];
    if !crate::system::random(&mut g) {
        return 0x8000_4005u32 as i32;
    }
    // Version 4 in the high nibble of the third field (bytes 6..8 little-endian: byte 7), the
    // variant 10 in the top bits of byte 8.
    g[7] = (g[7] & 0x0f) | 0x40;
    g[8] = (g[8] & 0x3f) | 0x80;
    unsafe { *out = g };
    S_OK
}

/// StringFromGUID2: the identifier as COM writes it, `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`
/// in capitals, NUL-ended, into `out` of `room` characters: the count written with the NUL (39),
/// or 0 when it does not fit (nothing written).
#[no_mangle]
pub unsafe extern "win64" fn StringFromGUID2(guid: *const [u8; 16], out: *mut u16, room: i32) -> i32 {
    if guid.is_null() || out.is_null() || room < 39 {
        return 0;
    }
    let g = unsafe { *guid };
    let d1 = u32::from_le_bytes(g[..4].try_into().unwrap());
    let (d2, d3) = (u16::from_le_bytes([g[4], g[5]]), u16::from_le_bytes([g[6], g[7]]));
    let text = format!("{{{d1:08X}-{d2:04X}-{d3:04X}-{:02X}{:02X}-{}}}", g[8], g[9], g[10..].iter().map(|b| format!("{b:02X}")).collect::<String>());
    for (i, c) in text.encode_utf16().chain([0]).enumerate() {
        unsafe { *out.add(i) = c };
    }
    39
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_made_new_and_written_as_com_writes_them() {
        let (mut a, mut b) = ([0u8; 16], [0u8; 16]);
        unsafe {
            assert_eq!((CoCreateGuid(&mut a), CoCreateGuid(&mut b)), (S_OK, S_OK));
            assert_ne!(a, b);
            assert_eq!((a[7] >> 4, a[8] >> 6), (4, 2), "version 4, RFC 4122's variant");
            // IID_IUnknown, as COM spells it.
            let unknown = [0u8, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];
            let mut text = [0u16; 40];
            assert_eq!(StringFromGUID2(&unknown, text.as_mut_ptr(), 40), 39);
            assert_eq!(String::from_utf16_lossy(&text[..38]), "{00000000-0000-0000-C000-000000000046}");
            assert_eq!((text[38], StringFromGUID2(&unknown, text.as_mut_ptr(), 38)), (0, 0), "38 characters are too few");
            assert_eq!(CoCreateGuid(std::ptr::null_mut()), E_POINTER);
        }
    }

    #[test]
    fn no_class_is_registered() {
        let clsid = [0x11u8; 16];
        let mut out = 7usize as *mut c_void;
        unsafe {
            assert_eq!(CoCreateInstance(&clsid, std::ptr::null_mut(), 1, &clsid, &mut out), REGDB_E_CLASSNOTREG);
            assert!(out.is_null());
            assert_eq!(CoCreateInstance(&clsid, std::ptr::null_mut(), 1, &clsid, std::ptr::null_mut()), E_POINTER);
        }
    }

    #[test]
    fn a_threads_apartment_is_counted_and_keeps_its_model() {
        // On a thread of its own: the count is the thread's.
        std::thread::spawn(|| unsafe {
            assert_eq!(CoInitializeEx(1, 0), E_INVALIDARG, "the reserved argument must be null");
            assert_eq!(CoInitializeEx(0, 0), S_OK, "the first time");
            assert_eq!(CoInitializeEx(0, 0), S_FALSE, "again, the same model");
            assert_eq!(CoInitializeEx(0, COINIT_APARTMENTTHREADED), RPC_E_CHANGED_MODE);
            // Other flags do not change the model (4: no OLE1 DDE).
            assert_eq!(CoInitializeEx(0, 4), S_FALSE);
            for _ in 0..3 {
                CoUninitialize();
            }
            // All given back: the thread may now choose the other model.
            assert_eq!(CoInitializeEx(0, COINIT_APARTMENTTHREADED), S_OK);
            assert_eq!(CoInitializeEx(0, 0), RPC_E_CHANGED_MODE);
            CoUninitialize();
            CoUninitialize(); // one too many: nothing
            assert_eq!(CoInitializeEx(0, 0), S_OK);
            // Another thread has its own.
            std::thread::spawn(|| assert_eq!(CoInitializeEx(0, COINIT_APARTMENTTHREADED), S_OK)).join().unwrap();
        })
        .join()
        .unwrap();
    }

    #[test]
    fn task_memory_is_a_block_to_write_and_free() {
        unsafe {
            let p = CoTaskMemAlloc(64) as *mut u8;
            assert!(!p.is_null());
            std::ptr::write_bytes(p, 0x5a, 64);
            assert_eq!(*p.add(63), 0x5a);
            let empty = CoTaskMemAlloc(0);
            assert!(!empty.is_null() && empty as *mut u8 != p, "no bytes, still a block of its own");
            CoTaskMemFree(p as *mut c_void);
            CoTaskMemFree(empty);
            CoTaskMemFree(std::ptr::null_mut());
        }
    }
}
