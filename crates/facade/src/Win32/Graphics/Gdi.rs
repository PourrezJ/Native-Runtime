//! `windows::Win32::Graphics::Gdi`: the one name of Windows' drawing interface the runtime's
//! crates use, a brush's handle in a window class. Nothing here draws.

use std::ffi::c_void;

/// A brush. No brush can be made on Linux (GDI is not written), so the only value is null.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HBRUSH(pub *mut c_void);

impl HBRUSH {
    pub fn is_invalid(&self) -> bool {
        self.0 as isize == -1 || self.0.is_null()
    }
}
impl Default for HBRUSH {
    fn default() -> Self {
        Self(std::ptr::null_mut())
    }
}
