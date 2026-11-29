//! `windows::Win32::Graphics::Direct3D`: the feature levels a device is asked for, the
//! primitive topologies, the blob Direct3D's serializers hand their bytes in, and the names of
//! the two HLSL compilers (`Dxc`, and the old one, `Fxc`).

use crate::object::absent_interface;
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

absent_interface!(
    /// A block of bytes made by one of Direct3D's own serializers or compilers. A name only on
    /// Linux: nothing here makes one (`D3D12SerializeVersionedRootSignature` is not written).
    ID3DBlob, 0x8ba5fb08_5195_40e2_ac58_0d989c3a0102, bases: []
);
absent_interface!(
    /// What the old HLSL compiler asks for an included file. A name only: that compiler
    /// (`Fxc::D3DCompile`) is not written for Linux.
    ID3DInclude, 0x00000000_0000_0000_0000_000000000000, bases: []
);

impl ID3DBlob {
    pub unsafe fn GetBufferPointer(&self) -> *mut c_void {
        match self.0 {}
    }
    pub unsafe fn GetBufferSize(&self) -> usize {
        match self.0 {}
    }
}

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
