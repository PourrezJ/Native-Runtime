//! Windows' libraries as the loader sees them here: a library is a name, and its functions are
//! the ones written in this crate (`written`). The game's own libraries (real files beside its
//! exe) are mapped by `host` itself and never come here.

use std::sync::Mutex;

/// Every function written so far, by its Windows name: what `GetProcAddress` can give, and so
/// what a game import can be bound to. A name not here is owed (`owed.rs`).
pub fn written() -> &'static [(&'static str, usize)] {
    use crate::{files as f, memory as m, process as p};
    static T: std::sync::OnceLock<Vec<(&'static str, usize)>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut all = crate::crt::written();
        all.extend(vec![
            ("GetLastError", p::GetLastError as *const () as usize),
            ("SetLastError", p::SetLastError as *const () as usize),
            ("GetCurrentProcess", p::GetCurrentProcess as *const () as usize),
            ("GetCurrentThread", p::GetCurrentThread as *const () as usize),
            ("GetCurrentProcessId", p::GetCurrentProcessId as *const () as usize),
            ("GetCurrentThreadId", p::GetCurrentThreadId as *const () as usize),
            ("TerminateProcess", p::TerminateProcess as *const () as usize),
            ("Sleep", p::Sleep as *const () as usize),
            ("QueryPerformanceFrequency", p::QueryPerformanceFrequency as *const () as usize),
            ("QueryPerformanceCounter", p::QueryPerformanceCounter as *const () as usize),
            ("GetSystemTimePreciseAsFileTime", p::GetSystemTimePreciseAsFileTime as *const () as usize),
            ("FlushInstructionCache", p::FlushInstructionCache as *const () as usize),
            ("VirtualAlloc", m::VirtualAlloc as *const () as usize),
            ("VirtualFree", m::VirtualFree as *const () as usize),
            ("VirtualProtect", m::VirtualProtect as *const () as usize),
            ("VirtualQuery", m::VirtualQuery as *const () as usize),
            ("CreateMutexW", f::CreateMutexW as *const () as usize),
            ("CloseHandle", f::CloseHandle as *const () as usize),
            ("CreateFileMappingW", f::CreateFileMappingW as *const () as usize),
            ("SetProcessInformation", p::SetProcessInformation as *const () as usize),
            ("timeBeginPeriod", p::timeBeginPeriod as *const () as usize),
            ("NtQueryTimerResolution", p::NtQueryTimerResolution as *const () as usize),
            ("CreateMutexA", f::CreateMutexA as *const () as usize),
            ("CreateEventW", f::CreateEventW as *const () as usize),
            ("CreateEventA", f::CreateEventA as *const () as usize),
            ("SetEvent", f::SetEvent as *const () as usize),
            ("CreateSemaphoreW", f::CreateSemaphoreW as *const () as usize),
            ("CreateSemaphoreExW", f::CreateSemaphoreExW as *const () as usize),
            ("WaitForSingleObject", f::WaitForSingleObject as *const () as usize),
            ("WaitForSingleObjectEx", f::WaitForSingleObjectEx as *const () as usize),
            ("WaitForMultipleObjects", f::WaitForMultipleObjects as *const () as usize),
            ("CreateThread", f::CreateThread as *const () as usize),
            ("ResumeThread", f::ResumeThread as *const () as usize),
            ("SuspendThread", crate::suspend::SuspendThread as *const () as usize),
            ("GetThreadContext", crate::suspend::GetThreadContext as *const () as usize),
            ("CreateToolhelp32Snapshot", f::CreateToolhelp32Snapshot as *const () as usize),
            ("Thread32First", f::Thread32First as *const () as usize),
            ("Thread32Next", f::Thread32Next as *const () as usize),
            ("GetExitCodeThread", f::GetExitCodeThread as *const () as usize),
            ("GetThreadId", f::GetThreadId as *const () as usize),
            ("GetProcessTimes", p::GetProcessTimes as *const () as usize),
            ("ReleaseSemaphore", f::ReleaseSemaphore as *const () as usize),
            ("RtlAddFunctionTable", crate::unwind::RtlAddFunctionTable as *const () as usize),
            ("RtlLookupFunctionEntry", crate::unwind::RtlLookupFunctionEntry as *const () as usize),
            ("RtlVirtualUnwind", crate::unwind::RtlVirtualUnwind as *const () as usize),
            ("RtlCaptureContext", crate::unwind::RtlCaptureContext as *const () as usize),
            ("InitializeCriticalSection", crate::sync::InitializeCriticalSection as *const () as usize),
            ("InitializeCriticalSectionAndSpinCount", crate::sync::InitializeCriticalSectionAndSpinCount as *const () as usize),
            ("InitializeCriticalSectionEx", crate::sync::InitializeCriticalSectionEx as *const () as usize),
            ("DeleteCriticalSection", crate::sync::DeleteCriticalSection as *const () as usize),
            ("EnterCriticalSection", crate::sync::EnterCriticalSection as *const () as usize),
            ("TryEnterCriticalSection", crate::sync::TryEnterCriticalSection as *const () as usize),
            ("LeaveCriticalSection", crate::sync::LeaveCriticalSection as *const () as usize),
            ("InitializeSRWLock", crate::sync::InitializeSRWLock as *const () as usize),
            ("AcquireSRWLockExclusive", crate::sync::AcquireSRWLockExclusive as *const () as usize),
            ("TryAcquireSRWLockExclusive", crate::sync::TryAcquireSRWLockExclusive as *const () as usize),
            ("ReleaseSRWLockExclusive", crate::sync::ReleaseSRWLockExclusive as *const () as usize),
            ("InitializeConditionVariable", crate::sync::InitializeConditionVariable as *const () as usize),
            ("WakeConditionVariable", crate::sync::WakeConditionVariable as *const () as usize),
            ("WakeAllConditionVariable", crate::sync::WakeAllConditionVariable as *const () as usize),
            ("SleepConditionVariableCS", crate::sync::SleepConditionVariableCS as *const () as usize),
            ("SleepConditionVariableSRW", crate::sync::SleepConditionVariableSRW as *const () as usize),
            ("InitOnceExecuteOnce", crate::sync::InitOnceExecuteOnce as *const () as usize),
            ("ResetEvent", f::ResetEvent as *const () as usize),
            ("ReleaseMutex", f::ReleaseMutex as *const () as usize),
            ("GetSystemTimeAsFileTime", crate::system::GetSystemTimeAsFileTime as *const () as usize),
            ("GetSystemTime", crate::system::GetSystemTime as *const () as usize),
            ("GetLocalTime", crate::system::GetLocalTime as *const () as usize),
            ("FileTimeToSystemTime", crate::system::FileTimeToSystemTime as *const () as usize),
            ("SystemTimeToFileTime", crate::system::SystemTimeToFileTime as *const () as usize),
            ("FileTimeToLocalFileTime", crate::system::FileTimeToLocalFileTime as *const () as usize),
            ("LocalFileTimeToFileTime", crate::system::LocalFileTimeToFileTime as *const () as usize),
            ("GetTickCount64", crate::system::GetTickCount64 as *const () as usize),
            ("GetNativeSystemInfo", crate::system::GetNativeSystemInfo as *const () as usize),
            ("GlobalMemoryStatusEx", crate::system::GlobalMemoryStatusEx as *const () as usize),
            ("IsProcessorFeaturePresent", crate::system::IsProcessorFeaturePresent as *const () as usize),
            ("SwitchToThread", crate::system::SwitchToThread as *const () as usize),
            ("IsDebuggerPresent", crate::system::IsDebuggerPresent as *const () as usize),
            ("EncodePointer", crate::system::EncodePointer as *const () as usize),
            ("DecodePointer", crate::system::DecodePointer as *const () as usize),
            ("GetProcessId", crate::system::GetProcessId as *const () as usize),
            ("GetStartupInfoW", crate::system::GetStartupInfoW as *const () as usize),
            ("SetProcessPriorityBoost", crate::system::SetProcessPriorityBoost as *const () as usize),
            ("VirtualQueryEx", crate::system::VirtualQueryEx as *const () as usize),
            ("FlsAlloc", crate::system::FlsAlloc as *const () as usize),
            ("FlsFree", crate::system::FlsFree as *const () as usize),
            ("FlsGetValue", crate::system::FlsGetValue as *const () as usize),
            ("FlsSetValue", crate::system::FlsSetValue as *const () as usize),
            ("CreateFileW", crate::fs::CreateFileW as *const () as usize),
            ("ReadFile", crate::fs::ReadFile as *const () as usize),
            ("WriteFile", crate::fs::WriteFile as *const () as usize),
            ("SetFilePointerEx", crate::fs::SetFilePointerEx as *const () as usize),
            ("GetFileSizeEx", crate::fs::GetFileSizeEx as *const () as usize),
            ("FlushFileBuffers", crate::fs::FlushFileBuffers as *const () as usize),
            ("SetEndOfFile", crate::fs::SetEndOfFile as *const () as usize),
            ("GetFileTime", crate::fs::GetFileTime as *const () as usize),
            ("SetFileTime", crate::fs::SetFileTime as *const () as usize),
            ("GetFileInformationByHandle", crate::fs::GetFileInformationByHandle as *const () as usize),
            ("GetFileAttributesW", crate::fs::GetFileAttributesW as *const () as usize),
            ("GetFileAttributesExW", crate::fs::GetFileAttributesExW as *const () as usize),
            ("SetFileAttributesW", crate::fs::SetFileAttributesW as *const () as usize),
            ("DeleteFileW", crate::fs::DeleteFileW as *const () as usize),
            ("CreateDirectoryW", crate::fs::CreateDirectoryW as *const () as usize),
            ("RemoveDirectoryW", crate::fs::RemoveDirectoryW as *const () as usize),
            ("MoveFileExW", crate::fs::MoveFileExW as *const () as usize),
            ("GetDiskFreeSpaceExW", crate::fs::GetDiskFreeSpaceExW as *const () as usize),
            ("GetTempPathW", crate::fs::GetTempPathW as *const () as usize),
            ("FindFirstFileW", crate::fs::FindFirstFileW as *const () as usize),
            ("FindFirstFileExW", crate::fs::FindFirstFileExW as *const () as usize),
            ("FindNextFileW", crate::fs::FindNextFileW as *const () as usize),
            ("FindClose", crate::fs::FindClose as *const () as usize),
            ("K32GetProcessMemoryInfo", crate::system::K32GetProcessMemoryInfo as *const () as usize),
            ("RtlCaptureStackBackTrace", crate::unwind::RtlCaptureStackBackTrace as *const () as usize),
            ("GetLogicalProcessorInformation", crate::system::GetLogicalProcessorInformation as *const () as usize),
            ("VirtualAlloc2", m::VirtualAlloc2 as *const () as usize),
            ("GetThreadGroupAffinity", crate::affinity::GetThreadGroupAffinity as *const () as usize),
            ("SetThreadGroupAffinity", crate::affinity::SetThreadGroupAffinity as *const () as usize),
            ("TrySubmitThreadpoolCallback", crate::pool::TrySubmitThreadpoolCallback as *const () as usize),
            ("CreateThreadpoolTimer", crate::pool::CreateThreadpoolTimer as *const () as usize),
            ("SetThreadpoolTimer", crate::pool::SetThreadpoolTimer as *const () as usize),
            ("CloseThreadpoolTimer", crate::pool::CloseThreadpoolTimer as *const () as usize),
            ("CoInitializeEx", crate::com::CoInitializeEx as *const () as usize),
            ("CoUninitialize", crate::com::CoUninitialize as *const () as usize),
            ("CoTaskMemAlloc", crate::com::CoTaskMemAlloc as *const () as usize),
            ("CoTaskMemFree", crate::com::CoTaskMemFree as *const () as usize),
            ("CoCreateInstance", crate::com::CoCreateInstance as *const () as usize),
            ("PropVariantClear", crate::audio::PropVariantClear as *const () as usize),
            ("CoCreateGuid", crate::com::CoCreateGuid as *const () as usize),
            ("StringFromGUID2", crate::com::StringFromGUID2 as *const () as usize),
            ("BCryptOpenAlgorithmProvider", crate::system::BCryptOpenAlgorithmProvider as *const () as usize),
            ("BCryptGenRandom", crate::system::BCryptGenRandom as *const () as usize),
            ("BCryptCloseAlgorithmProvider", crate::system::BCryptCloseAlgorithmProvider as *const () as usize),
            ("_wstat64", crate::fs::_wstat64 as *const () as usize),
            ("LoadLibraryW", LoadLibraryW as *const () as usize),
            ("MultiByteToWideChar", crate::text::MultiByteToWideChar as *const () as usize),
            ("WideCharToMultiByte", crate::text::WideCharToMultiByte as *const () as usize),
            ("GetUserDefaultLocaleName", crate::system::GetUserDefaultLocaleName as *const () as usize),
            ("GetUserDefaultGeoName", crate::system::GetUserDefaultGeoName as *const () as usize),
            ("OpenThread", f::OpenThread as *const () as usize),
            ("SetThreadPriority", f::SetThreadPriority as *const () as usize),
            ("GetThreadPriority", f::GetThreadPriority as *const () as usize),
            ("LoadLibraryExW", LoadLibraryExW as *const () as usize),
            ("LoadLibraryExA", LoadLibraryExA as *const () as usize),
            ("GetModuleHandleW", GetModuleHandleW as *const () as usize),
            ("GetModuleHandleA", GetModuleHandleA as *const () as usize),
            ("GetModuleHandleExW", GetModuleHandleExW as *const () as usize),
            ("GetProcAddress", GetProcAddress as *const () as usize),
            ("FreeLibrary", FreeLibrary as *const () as usize),
            ("ReadProcessMemory", p::ReadProcessMemory as *const () as usize),
        ]);
        all.extend(crate::window::written());
        all.extend(crate::extra::written());
        all.extend(crate::env::written());
        all
    })
}

/// The libraries asked for so far, lower case; a handle is HANDLES + 16 * (index + 1). Handles
/// sit below the first page any mapping can have, so none is ever an address.
static NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());
const HANDLES: usize = 0x8000;
/// The program itself (`GetModuleHandleW(null)`).
pub const SELF: usize = HANDLES;

fn handle(name: &str) -> usize {
    let n = name.rsplit(['\\', '/']).next().unwrap_or(name).to_lowercase();
    let n = if n.contains('.') { n } else { n + ".dll" };
    let mut g = NAMES.lock().unwrap();
    let i = g.iter().position(|x| *x == n).unwrap_or_else(|| {
        g.push(n);
        g.len() - 1
    });
    HANDLES + 16 * (i + 1)
}

fn is_ours(h: usize) -> bool {
    h > HANDLES && (h - HANDLES) % 16 == 0 && (h - HANDLES) / 16 <= NAMES.lock().unwrap().len()
}

#[no_mangle]
pub unsafe extern "win64" fn LoadLibraryExW(name: *const u16, _file: isize, _flags: u32) -> usize {
    handle(&unsafe { crate::wide(name) })
}
/// The Windows libraries of which at least one function is written in this crate (`written`),
/// lower case; with them every `api-ms-win-*` name, the sets Windows forwards to these.
const OURS: [&str; 7] = ["kernel32.dll", "kernelbase.dll", "ntdll.dll", "ole32.dll", "combase.dll", "winmm.dll", "ucrtbase.dll"];
const ERROR_MOD_NOT_FOUND: u32 = 126;

/// A library to call into, asked for by the runtime's own code (the game's imports come
/// through LoadLibraryExW above, which takes any name: a function of a library not written is
/// owed, and says so when called). Here the answer has to be true at once, since the caller
/// goes on to call what it finds: a library is given only when it is one of `OURS`. Any other
/// is a file of Windows code, a .dll some SDK or tool installs; none is loaded into this
/// process, and the answer is Windows' own for a machine without the file: null, the last
/// error "module not found".
#[no_mangle]
pub unsafe extern "win64" fn LoadLibraryW(name: *const u16) -> usize {
    let asked = unsafe { crate::wide(name) };
    let base = asked.rsplit(['\\', '/']).next().unwrap_or(&asked).to_lowercase();
    let base = if base.contains('.') { base } else { base + ".dll" };
    if asked.is_empty() || !(OURS.contains(&base.as_str()) || base.starts_with("api-ms-win-")) {
        crate::fail(ERROR_MOD_NOT_FOUND);
        return 0;
    }
    handle(&asked)
}
#[no_mangle]
pub unsafe extern "win64" fn LoadLibraryExA(name: *const u8, _file: isize, _flags: u32) -> usize {
    handle(&unsafe { crate::narrow(name) })
}
#[no_mangle]
pub unsafe extern "win64" fn GetModuleHandleW(name: *const u16) -> usize {
    if name.is_null() { SELF } else { handle(&unsafe { crate::wide(name) }) }
}
#[no_mangle]
pub unsafe extern "win64" fn GetModuleHandleA(name: *const u8) -> usize {
    if name.is_null() { SELF } else { handle(&unsafe { crate::narrow(name) }) }
}
/// GetModuleHandleExW: by name, as GetModuleHandleW (null: the program itself); with
/// GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS (4), the library holding an address. A library here
/// is a name with no memory of its own (this module's text), and the images `host` maps are
/// named by `host` itself: so no address is in a library of this crate's, and the answer to an
/// address is Windows' own for one that no module holds: 0, ERROR_MOD_NOT_FOUND, `out` null.
/// The pin and reference-count flags change nothing (a library here is never unloaded).
#[no_mangle]
pub unsafe extern "win64" fn GetModuleHandleExW(flags: u32, name: *const u16, out: *mut usize) -> i32 {
    const FROM_ADDRESS: u32 = 4;
    if out.is_null() {
        crate::fail(crate::ERROR_INVALID_PARAMETER);
        return 0;
    }
    if flags & FROM_ADDRESS != 0 {
        unsafe { *out = 0 };
        crate::fail(ERROR_MOD_NOT_FOUND);
        return 0;
    }
    unsafe { *out = GetModuleHandleW(name) };
    1
}

#[no_mangle]
pub unsafe extern "win64" fn FreeLibrary(module: usize) -> i32 {
    is_ours(module) as i32
}

const ERROR_PROC_NOT_FOUND: u32 = 127;

/// A written function by name, from any of our libraries; an ordinal (a name below 64 KiB) or
/// a name not written: 0, the last error "procedure not found".
#[no_mangle]
pub unsafe extern "win64" fn GetProcAddress(module: usize, name: *const u8) -> usize {
    if !is_ours(module) {
        crate::fail(crate::ERROR_INVALID_HANDLE);
        return 0;
    }
    let n = if (name as usize) < 0x1_0000 {
        // By ordinal: the libraries whose numbers are known here (ws2_32's).
        let library = NAMES.lock().unwrap().get((module - HANDLES) / 16 - 1).cloned().unwrap_or_default();
        match (library.as_str(), (library == "ws2_32.dll").then(|| crate::extra::ws2_32_ordinal(name as usize)).flatten()) {
            (_, Some(n)) => n.to_string(),
            _ => {
                crate::fail(ERROR_PROC_NOT_FOUND);
                return 0;
            }
        }
    } else {
        unsafe { crate::narrow(name) }
    };
    match written().iter().find(|(w, _)| *w == n) {
        Some(&(_, at)) => at,
        None => {
            crate::fail(ERROR_PROC_NOT_FOUND);
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_library_is_a_name_and_gives_the_written_functions() {
        unsafe {
            let k = LoadLibraryExA(c"KERNEL32.dll".as_ptr() as _, 0, 0);
            let w: Vec<u16> = "C:\\Windows\\System32\\kernel32\0".encode_utf16().collect();
            assert_eq!(GetModuleHandleW(w.as_ptr()), k, "one handle whatever the spelling");
            assert_ne!(LoadLibraryExA(c"user32.dll".as_ptr() as _, 0, 0), k);
            assert_eq!(GetProcAddress(k, c"VirtualAlloc".as_ptr() as _), crate::memory::VirtualAlloc as *const () as usize);
            assert_eq!(GetProcAddress(k, c"NoSuchFunction".as_ptr() as _), 0);
            assert_eq!(crate::process::GetLastError(), ERROR_PROC_NOT_FOUND);
            assert_eq!(GetProcAddress(k, 12 as *const u8), 0, "an ordinal: none here");
            assert_eq!(GetProcAddress(0x1_4000_0000, c"VirtualAlloc".as_ptr() as _), 0, "an image host mapped is not ours");
            assert_eq!((FreeLibrary(k), FreeLibrary(4)), (1, 0));
            assert_eq!(GetModuleHandleW(std::ptr::null()), SELF);
            // The extended form: by name the same handle; by address none (a library here has no memory).
            let mut m = 1usize;
            assert_eq!((GetModuleHandleExW(2, w.as_ptr(), &mut m), m), (1, k));
            assert_eq!((GetModuleHandleExW(6, GetProcAddress as *const u16, &mut m), m, crate::process::GetLastError()), (0, 0, ERROR_MOD_NOT_FOUND));
        }
    }
    #[test]
    fn a_library_to_call_into_is_one_of_ours_or_not_found() {
        let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        unsafe {
            let k = LoadLibraryW(w("kernel32.dll").as_ptr());
            assert_eq!(k, LoadLibraryExA(c"KERNEL32".as_ptr() as _, 0, 0), "the same handle as the binder's");
            assert_eq!(GetProcAddress(k, c"VirtualAlloc".as_ptr() as _), crate::memory::VirtualAlloc as *const () as usize);
            assert_ne!(LoadLibraryW(w("api-ms-win-crt-math-l1-1-0.dll").as_ptr()), 0);
            // A DLL that is a file on a Windows machine with the SDK: not here, by name or by path.
            for name in ["dxil.dll", r"C:\Program Files\Microsoft PIX\AgilitySDK\dxcompiler.dll", "/opt/tools/dxil.dll", ""] {
                crate::fail(0);
                assert_eq!(LoadLibraryW(w(name).as_ptr()), 0, "{name}");
                assert_eq!(crate::process::GetLastError(), ERROR_MOD_NOT_FOUND, "{name}");
            }
            crate::fail(0);
            assert_eq!((LoadLibraryW(std::ptr::null()), crate::process::GetLastError()), (0, ERROR_MOD_NOT_FOUND));
        }
    }
    #[test]
    fn every_written_name_is_there_once() {
        let mut n: Vec<&str> = written().iter().map(|w| w.0).collect();
        n.sort();
        let all = n.len();
        n.dedup();
        assert_eq!(n.len(), all);
    }
}
