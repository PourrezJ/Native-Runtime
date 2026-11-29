//! What the port still owes: Windows functions the runtime's own crates declare and nothing
//! here answers yet. Each links, and a call to one ends the run with its name: a function is
//! moved out of this list when it is written (and entered in `modules::written`).

fn owed(name: &str) -> ! {
    eprintln!("win: {name} is not written for Linux yet (crates/win/src/owed.rs): the run ends here");
    std::process::abort()
}

macro_rules! owed {
    ($($name:ident)*) => {
        $(#[no_mangle] pub unsafe extern "win64" fn $name() -> usize { owed(stringify!($name)) })*
        /// The names owed, for the count the dry run prints.
        pub fn names() -> &'static [&'static str] { &[$(stringify!($name)),*] }
    };
}

owed! {
    AddVectoredExceptionHandler BeginPaint CreateCompatibleBitmap CreateCompatibleDC 
    CreateFontW 
    CreateSolidBrush CreateToolhelp32Snapshot
    DeleteDC DeleteObject
    DisableThreadLibraryCalls DrawTextW DwmGetCompositionTimingInfo EndPaint
    FillRect GetDC
    GetDIBits 
    GetMessageW GetModuleFileNameA GetModuleFileNameW GetModuleHandleExW
    GetStockObject GetThreadContext InvalidateRect NtQueryInformationThread 
    PrintWindow     RegCloseKey RegOpenKeyW RegQueryValueExW ReleaseDC
    RtlCaptureContext 
    RtlPcToFileHeader RtlVirtualUnwind SelectObject SetBkMode
    SetLayeredWindowAttributes 
    SetTextColor SetUnhandledExceptionFilter SuspendThread Thread32First Thread32Next 
    _wstat64 
    RaiseException
}
