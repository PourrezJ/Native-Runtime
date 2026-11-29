//! `windows::Win32::Security`: only the structure the creation calls take a pointer to.

/// Who may open an object and whether a child process inherits its handle. `win` keeps no
/// security descriptors: the calls that take one read nothing of it.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SECURITY_ATTRIBUTES {
    pub nLength: u32,
    pub lpSecurityDescriptor: *mut std::ffi::c_void,
    pub bInheritHandle: crate::core::BOOL,
}
