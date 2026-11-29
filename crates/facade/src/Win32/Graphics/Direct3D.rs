//! `windows::Win32::Graphics::Direct3D`: the feature levels a device is asked for, the
//! primitive topologies, the blob Direct3D's serializers hand their bytes in, and the names of
//! the two HLSL compilers (`Dxc`, and the old one, `Fxc`).

use crate::core::Interface;
use crate::object::{absent_interface, interface, Kind, Object};
use std::ffi::c_void;

pub mod Dxc;
pub mod Fxc;

newtypes! {
    D3D_FEATURE_LEVEL(i32);
}
values! { D3D_FEATURE_LEVEL:
    D3D_FEATURE_LEVEL_11_0 = 0xb000,
    D3D_FEATURE_LEVEL_11_1 = 0xb100,
    D3D_FEATURE_LEVEL_12_0 = 0xc000,
    D3D_FEATURE_LEVEL_12_1 = 0xc100,
    D3D_FEATURE_LEVEL_12_2 = 0xc200,
}

interface!(
    /// A block of bytes made by one of Direct3D's own serializers: the bytes are the object's
    /// (`Bytes`), for as long as it lives, and its table has Direct3D's two slots after the
    /// root's, so a caller in memory reads it as Direct3D's own. What makes one here: the
    /// root-signature serializers (their blob, and their error blob's text).
    ID3DBlob, 0x8ba5fb08_5195_40e2_ac58_0d989c3a0102, kinds: [Blob], bases: [], vtable: ID3DBlob_Vtbl
);
absent_interface!(
    /// What the old HLSL compiler asks for an included file. A name only: that compiler
    /// (`Fxc::D3DCompile`) is not written for Linux.
    ID3DInclude, 0x00000000_0000_0000_0000_000000000000, bases: []
);

/// A blob's bytes: memory of its own, which its holder may also write through the pointer it
/// is given (Direct3D's blobs are writable), freed with the blob.
pub(crate) struct Bytes {
    at: *mut u8,
    len: usize,
}
// The bytes are plain memory; who writes them while another reads is the holders' to order,
// as with Direct3D's own blobs.
unsafe impl Send for Bytes {}
unsafe impl Sync for Bytes {}
impl Drop for Bytes {
    fn drop(&mut self) {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(self.at, self.len)) });
    }
}

impl ID3DBlob {
    /// A blob holding `bytes`.
    pub(crate) fn of(bytes: Vec<u8>) -> ID3DBlob {
        let b = Box::into_raw(bytes.into_boxed_slice());
        ID3DBlob(Object::new(Kind::Blob { bytes: Bytes { at: b as *mut u8, len: b.len() } }))
    }
    fn bytes(&self) -> &Bytes {
        match &self.0.kind {
            Kind::Blob { bytes } => bytes,
            _ => unreachable!("an ID3DBlob is made over a blob object only"),
        }
    }
    /// The first byte of the blob's bytes.
    pub unsafe fn GetBufferPointer(&self) -> *mut c_void {
        self.bytes().at as *mut c_void
    }
    /// How many bytes the blob holds.
    pub unsafe fn GetBufferSize(&self) -> usize {
        self.bytes().len
    }
}

/// A blob's table: the root's three slots, then GetBufferPointer and GetBufferSize, all in
/// Windows' calling convention, since code built for Windows (the game) calls a blob itself.
#[repr(C)]
#[doc(hidden)]
pub struct ID3DBlob_Vtbl {
    pub base__: crate::object::IUnknown_Vtbl_Windows,
    pub GetBufferPointer: unsafe extern "win64" fn(*mut c_void) -> *mut c_void,
    pub GetBufferSize: unsafe extern "win64" fn(*mut c_void) -> usize,
}
impl ID3DBlob_Vtbl {
    pub(crate) const OURS: Self = Self {
        base__: crate::object::IUnknown_Vtbl_Windows::OURS,
        GetBufferPointer: {
            unsafe extern "win64" fn f(this: *mut c_void) -> *mut c_void {
                unsafe { ID3DBlob::from_raw_borrowed(&this).expect("a blob's table is called on a blob").GetBufferPointer() }
            }
            f
        },
        GetBufferSize: {
            unsafe extern "win64" fn f(this: *mut c_void) -> usize {
                unsafe { ID3DBlob::from_raw_borrowed(&this).expect("a blob's table is called on a blob").GetBufferSize() }
            }
            f
        },
    };
}
pub(crate) static BLOB_TABLE: ID3DBlob_Vtbl = ID3DBlob_Vtbl::OURS;

/// The interfaces of this module that objects answer, for QueryInterface through a table.
pub(crate) const ANSWERS: &[(crate::core::GUID, fn(&Kind) -> bool)] = &[(ID3DBlob::IID, ID3DBlob::answered_by)];

// ---- What the graphics crate names beyond the above: Direct3D's own definitions, as Microsoft's bindings spell them. ----

newtypes! {
    D3D_PRIMITIVE_TOPOLOGY(i32);
}
values! { D3D_PRIMITIVE_TOPOLOGY:
    D3D_PRIMITIVE_TOPOLOGY_POINTLIST = 1,
    D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST = 4,
}
pub const WKPDID_D3DDebugObjectNameW: crate::core::GUID = crate::core::GUID::from_u128(0x4cca5fd8_921f_42c8_8566_70caf2a9b741);
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D_SHADER_MACRO {
    pub Name: crate::core::PCSTR,
    pub Definition: crate::core::PCSTR,
}
// ---- The end of the graphics crate's definitions. ----
