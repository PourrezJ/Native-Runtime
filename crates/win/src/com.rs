//! ole32's first calls: a thread's COM apartment, and COM's task memory.
//!
//! There is no COM on Linux: no class store, no marshalling, no apartment threads. What is
//! written here is what these calls themselves keep and answer on Windows, which needs none of
//! that: per thread, how often COM was initialized and in which model (it decides S_OK, S_FALSE
//! or RPC_E_CHANGED_MODE), and task memory, which is the C allocator's. Making an object
//! (CoCreateInstance) is not written here.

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

#[cfg(test)]
mod tests {
    use super::*;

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
