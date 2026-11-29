//! Function tables: where code built for Windows says how each of its functions unwinds.
//! Kept and looked up here; the unwinding itself (`RtlVirtualUnwind`, raising and catching an
//! exception) is owed.

use std::sync::RwLock;

/// One function's entry (RUNTIME_FUNCTION): its first and one-past-last addresses and its
/// unwind data, all relative to the image's base.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    pub begin: u32,
    pub end: u32,
    pub unwind: u32,
}

/// The registered tables: (the image's base, its table, the entries' count), each sorted by
/// `begin` as the format requires.
static TABLES: RwLock<Vec<(usize, usize, usize)>> = RwLock::new(Vec::new());

#[no_mangle]
pub unsafe extern "win64" fn RtlAddFunctionTable(table: usize, count: u32, base: u64) -> u8 {
    if table == 0 {
        return 0;
    }
    TABLES.write().unwrap().push((base as usize, table, count as usize));
    1
}

/// The entry of the function holding `pc`, and its image's base; null when no registered table
/// covers it. (The history table, a cache on Windows, is not used.)
#[no_mangle]
pub unsafe extern "win64" fn RtlLookupFunctionEntry(pc: usize, image_base: *mut usize, _history: usize) -> *const Entry {
    for &(base, table, count) in TABLES.read().unwrap().iter() {
        if pc < base {
            continue;
        }
        let entries = unsafe { std::slice::from_raw_parts(table as *const Entry, count) };
        let rva = pc - base;
        if rva > u32::MAX as usize {
            continue;
        }
        let rva = rva as u32;
        // The last entry that begins at or before the address, if it reaches it.
        let i = entries.partition_point(|e| e.begin <= rva);
        if i > 0 && rva < entries[i - 1].end {
            if !image_base.is_null() {
                unsafe { *image_base = base };
            }
            return &entries[i - 1];
        }
    }
    std::ptr::null()
}

/// The return addresses up the calling thread's stack. Walking a stack of Windows-built
/// frames needs their unwind data applied (`RtlVirtualUnwind`, owed), so for now no frame is
/// captured: the answer is 0 and the array is left as it was. What reads it (the runtime's
/// "called from" notes in its log) shows no caller on Linux until then.
#[no_mangle]
pub unsafe extern "win64" fn RtlCaptureStackBackTrace(_skip: u32, _capture: u32, _frames: *mut usize, _hash: *mut u32) -> u16 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_registered_table_gives_the_function_holding_an_address() {
        let t: &'static [Entry] = Box::leak(Box::new([Entry { begin: 0x1000, end: 0x1040, unwind: 1 }, Entry { begin: 0x1040, end: 0x1100, unwind: 2 }, Entry { begin: 0x2000, end: 0x2010, unwind: 3 }]));
        let base = 0x7abc_0000_0000usize;
        unsafe {
            assert_eq!(RtlAddFunctionTable(t.as_ptr() as usize, 3, base as u64), 1);
            let mut b = 0;
            let look = |pc: usize, b: &mut usize| RtlLookupFunctionEntry(base + pc, b, 0).as_ref().map(|e| e.unwind);
            assert_eq!((look(0x1000, &mut b), b), (Some(1), base));
            assert_eq!(look(0x103f, &mut b), Some(1));
            assert_eq!(look(0x1040, &mut b), Some(2), "one past a function's end is the next one");
            assert_eq!(look(0x200f, &mut b), Some(3));
            assert_eq!(look(0x1100, &mut b), None, "a gap between functions");
            assert_eq!(look(0x0fff, &mut b), None);
            assert_eq!(look(0x2010, &mut b), None);
            assert_eq!(RtlAddFunctionTable(0, 3, 0), 0);
        }
    }
}
