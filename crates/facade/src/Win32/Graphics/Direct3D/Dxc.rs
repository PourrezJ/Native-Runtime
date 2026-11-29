//! `windows::Win32::Graphics::Direct3D::Dxc`: Microsoft's shader compiler (dxcompiler.dll) and
//! validator (dxil.dll), as far as the runtime's crates name them.
//!
//! Both are files of Windows code, and neither is loaded into a Linux process: `LoadLibraryW`
//! does not find them, which is where a caller's "no compiler on this PC" path starts. So the
//! structures and values below are real, and every interface is a name only: no object of it
//! can exist here, and none of its methods can be reached.

use crate::core::{Interface, Param, Result, GUID, HRESULT, PCSTR, PCWSTR};
use crate::object::absent_interface;
use std::ffi::c_void;

/// The class of the compiler, for the library's `DxcCreateInstance`.
pub const CLSID_DxcCompiler: GUID = GUID::from_u128(0x73e22d93_e6ce_47f3_b5bf_f0664f39c1b0);

newtypes! {
    /// A code page, as a source buffer's encoding.
    DXC_CP(u32);
    /// Which of a compilation's outputs is asked for.
    DXC_OUT_KIND(i32);
}
values! { DXC_CP:
    DXC_CP_UTF8 = 65001,
}
values! { DXC_OUT_KIND:
    DXC_OUT_OBJECT = 1,
    DXC_OUT_ERRORS = 2,
    DXC_OUT_DISASSEMBLY = 5,
}

/// Bytes handed to the compiler: a source text or a compiled container, and its code page
/// (0: binary, or a text whose encoding the compiler is to find).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DxcBuffer {
    pub Ptr: *const c_void,
    pub Size: usize,
    pub Encoding: u32,
}
impl Default for DxcBuffer {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
const _: () = assert!(size_of::<DxcBuffer>() == 24);

absent_interface!(
    /// Bytes the compiler made. A name only on Linux: there is no compiler to make one.
    IDxcBlob, 0x8ba5fb08_5195_40e2_ac58_0d989c3a0102, bases: []
);
impl IDxcBlob {
    pub unsafe fn GetBufferPointer(&self) -> *mut c_void {
        match self.0 {}
    }
    pub unsafe fn GetBufferSize(&self) -> usize {
        match self.0 {}
    }
}

absent_interface!(
    /// A text the compiler made, in UTF-8. A name only on Linux.
    IDxcBlobUtf8, 0x3da636c9_ba71_4024_a301_30cbf125305b, bases: [IDxcBlob]
);
impl IDxcBlobUtf8 {
    pub unsafe fn GetStringPointer(&self) -> PCSTR {
        match self.0 {}
    }
    pub unsafe fn GetStringLength(&self) -> usize {
        match self.0 {}
    }
}

absent_interface!(
    /// A text the compiler made, in UTF-16 (an output's name). A name only on Linux.
    IDxcBlobUtf16, 0xa3f84eab_0faa_497e_a39c_ee6ed60b2d84, bases: [IDxcBlob]
);
absent_interface!(
    /// What the compiler asks for an `#include`d file. A name only on Linux.
    IDxcIncludeHandler, 0x7f61fc7d_950d_467f_b3e3_3c02fb49187c, bases: []
);

absent_interface!(
    /// How an operation of the compiler ended. A name only on Linux.
    IDxcOperationResult, 0xcedb484a_d4e9_445a_b991_ca21ca157dc2, bases: []
);
impl IDxcOperationResult {
    pub unsafe fn GetStatus(&self) -> Result<HRESULT> {
        match self.0 {}
    }
}

absent_interface!(
    /// A compilation's outputs. A name only on Linux.
    IDxcResult, 0x58346cda_dde7_4497_9461_6f87af5e0659, bases: [IDxcOperationResult]
);
impl std::ops::Deref for IDxcResult {
    type Target = IDxcOperationResult;
    /// The operation's own methods, as the bindings give them to a result. Not reached: no
    /// result exists.
    fn deref(&self) -> &IDxcOperationResult {
        match self.0 {}
    }
}
impl IDxcResult {
    pub unsafe fn GetOutput<T: Interface>(&self, _dxcoutkind: DXC_OUT_KIND, _ppoutputname: *mut Option<IDxcBlobUtf16>, _result__: *mut Option<T>) -> Result<()> {
        match self.0 {}
    }
}

absent_interface!(
    /// The compiler. A name only on Linux: dxcompiler.dll, whose `DxcCreateInstance` makes it,
    /// is not loaded (`LoadLibraryW` does not find it).
    IDxcCompiler3, 0x228b4687_5a6a_4730_900c_9702b2203f54, bases: []
);
impl IDxcCompiler3 {
    pub unsafe fn Compile<P3: Param<IDxcIncludeHandler>, T: Interface>(&self, _psource: *const DxcBuffer, _parguments: Option<&[PCWSTR]>, _pincludehandler: P3) -> Result<T> {
        match self.0 {}
    }
    pub unsafe fn Disassemble<T: Interface>(&self, _pobject: *const DxcBuffer) -> Result<T> {
        match self.0 {}
    }
}
