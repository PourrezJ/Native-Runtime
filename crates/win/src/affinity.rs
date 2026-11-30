//! Which processors a thread may run on (kernel32's thread group affinity calls), over this
//! system's own affinity calls.
//!
//! One processor group, as `system::processors` describes the machine: group 0 holds the first
//! 64 logical processors, bit n being this system's processor n. A machine with more shows
//! Windows-built code only those.

extern "C" {
    fn sched_setaffinity(thread: i32, size: usize, mask: *const [u64; WORDS]) -> i32;
    fn sched_getaffinity(thread: i32, size: usize, mask: *mut [u64; WORDS]) -> i32;
}
/// Room for 1024 processors, the most this system's C library describes in one set.
const WORDS: usize = 16;

/// GROUP_AFFINITY: a mask of processors within one group.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct GroupAffinity {
    pub mask: u64,
    pub group: u16,
    pub reserved: [u16; 3],
}

/// The pseudo-handle of the calling thread (GetCurrentThread's), as on Windows.
pub const CURRENT_THREAD: isize = -2;

/// This system's id for the thread behind a handle: 0 (which its calls read as "the caller")
/// for the pseudo-handle, the id of a thread CreateThread made, or None (the last error set).
pub(crate) fn thread_of(handle: isize) -> Option<i32> {
    if handle == CURRENT_THREAD {
        return Some(0);
    }
    let id = crate::files::with_object(handle, |o| match o {
        Some(crate::files::Object::Thread(t)) if !t.ended() => Some(t.id.load(std::sync::atomic::Ordering::Acquire) as i32).filter(|id| *id != 0),
        _ => None,
    });
    if id.is_none() {
        crate::fail(crate::ERROR_INVALID_HANDLE);
    }
    id
}

/// The processors of group 0 the thread may run on now.
fn allowed(thread: i32) -> Option<u64> {
    let mut set = [0u64; WORDS];
    if unsafe { sched_getaffinity(thread, std::mem::size_of_val(&set), &mut set) } != 0 {
        crate::fail(crate::ERROR_INVALID_HANDLE);
        return None;
    }
    Some(set[0])
}

/// The thread's processors, in group 0.
#[no_mangle]
pub unsafe extern "win64" fn GetThreadGroupAffinity(thread: isize, out: *mut GroupAffinity) -> i32 {
    if out.is_null() {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    let Some(mask) = thread_of(thread).and_then(allowed) else { return 0 };
    unsafe { *out = GroupAffinity { mask, group: 0, reserved: [0; 3] } };
    1
}

/// The thread moved to the processors of `new`'s mask, and what it had before written to
/// `previous` (when not null). Refused with ERROR_INVALID_PARAMETER, as on Windows: a group
/// other than 0 (there is one), an empty mask, a mask naming a processor this machine has not
/// got in the group, or reserved fields not zero. A mask this system then refuses (processors
/// it keeps from this process) is answered the same.
#[no_mangle]
pub unsafe extern "win64" fn SetThreadGroupAffinity(thread: isize, new: *const GroupAffinity, previous: *mut GroupAffinity) -> i32 {
    let Some(new) = (unsafe { new.as_ref() }) else {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    };
    let present = crate::system::processors().iter().find(|r| r.relation == 3).map_or(0, |r| r.mask as u64);
    if new.group != 0 || new.mask == 0 || new.mask & !present != 0 || new.reserved != [0; 3] {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    let Some(id) = thread_of(thread) else { return 0 };
    let Some(before) = allowed(id) else { return 0 };
    let mut set = [0u64; WORDS];
    set[0] = new.mask;
    if unsafe { sched_setaffinity(id, std::mem::size_of_val(&set), &set) } != 0 {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    if !previous.is_null() {
        unsafe { *previous = GroupAffinity { mask: before, group: 0, reserved: [0; 3] } };
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::GetLastError;

    #[test]
    fn a_thread_is_moved_to_the_processors_asked_and_told_where_it_was() {
        // On a thread of its own: the affinity is the thread's, and the test's other threads
        // keep theirs.
        std::thread::spawn(|| unsafe {
            let mut was = GroupAffinity::default();
            assert_eq!(GetThreadGroupAffinity(CURRENT_THREAD, &mut was), 1);
            assert!(was.mask != 0 && was.group == 0, "this thread runs somewhere: {was:?}");
            // To the lowest processor it may run on, alone.
            let one = GroupAffinity { mask: was.mask & was.mask.wrapping_neg(), ..Default::default() };
            let mut previous = GroupAffinity { mask: 0, group: 9, reserved: [1; 3] };
            assert_eq!(SetThreadGroupAffinity(CURRENT_THREAD, &one, &mut previous), 1);
            assert_eq!(previous, was, "what it had before");
            let mut now = GroupAffinity::default();
            assert_eq!(GetThreadGroupAffinity(CURRENT_THREAD, &mut now), 1);
            assert_eq!(now, one, "this system moved it: its own call reads the one processor");
            // And back, with no interest in what it was.
            assert_eq!(SetThreadGroupAffinity(CURRENT_THREAD, &was, std::ptr::null_mut()), 1);
            assert_eq!(GetThreadGroupAffinity(CURRENT_THREAD, &mut now), 1);
            assert_eq!(now, was);
            // Refused, and nothing moved: another group, no processor, a processor the machine
            // has not got (when the group is not full), no handle of a thread.
            let refused = |a: GroupAffinity| (SetThreadGroupAffinity(CURRENT_THREAD, &a, std::ptr::null_mut()), GetLastError());
            assert_eq!(refused(GroupAffinity { group: 1, ..one }), (0, crate::ERROR_INVALID_PARAMETER));
            assert_eq!(refused(GroupAffinity { mask: 0, ..one }), (0, crate::ERROR_INVALID_PARAMETER));
            let present = crate::system::processors().iter().find(|r| r.relation == 3).unwrap().mask as u64;
            if present != u64::MAX {
                assert_eq!(refused(GroupAffinity { mask: !present, ..one }), (0, crate::ERROR_INVALID_PARAMETER));
            }
            assert_eq!((SetThreadGroupAffinity(CURRENT_THREAD, std::ptr::null(), std::ptr::null_mut()), GetLastError()), (0, crate::ERROR_INVALID_PARAMETER));
            assert_eq!((SetThreadGroupAffinity(0x7777_0000, &one, std::ptr::null_mut()), GetLastError()), (0, crate::ERROR_INVALID_HANDLE));
            assert_eq!((GetThreadGroupAffinity(0x7777_0000, &mut now), GetLastError()), (0, crate::ERROR_INVALID_HANDLE));
            assert_eq!(GetThreadGroupAffinity(CURRENT_THREAD, &mut now), 1);
            assert_eq!(now, was, "the refused calls moved nothing");
        })
        .join()
        .unwrap();
    }

    unsafe extern "win64" fn body(go: *mut std::ffi::c_void) -> u32 {
        unsafe { crate::files::WaitForSingleObject(go as isize, 10_000) };
        0
    }

    #[test]
    fn another_thread_is_moved_through_its_handle() {
        unsafe {
            let go = crate::files::CreateEventW(0, 1, 0, std::ptr::null());
            let mut id = 0;
            let th = crate::files::CreateThread(0, 0, body, go as *mut _, 0, &mut id);
            assert!(th != 0);
            let mut was = GroupAffinity::default();
            assert_eq!(GetThreadGroupAffinity(th, &mut was), 1);
            let one = GroupAffinity { mask: was.mask & was.mask.wrapping_neg(), ..Default::default() };
            assert_eq!(SetThreadGroupAffinity(th, &one, std::ptr::null_mut()), 1);
            let mut now = GroupAffinity::default();
            assert_eq!(GetThreadGroupAffinity(th, &mut now), 1);
            assert_eq!(now, one);
            // Once the thread has ended, its handle names no thread to move.
            crate::files::SetEvent(go);
            assert_eq!(crate::files::WaitForSingleObject(th, 10_000), crate::files::WAIT_OBJECT_0);
            assert_eq!((GetThreadGroupAffinity(th, &mut now), GetLastError()), (0, crate::ERROR_INVALID_HANDLE));
            crate::files::CloseHandle(th);
            crate::files::CloseHandle(go);
        }
    }
}
