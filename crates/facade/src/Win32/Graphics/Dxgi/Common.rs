//! `windows::Win32::Graphics::Dxgi::Common`: the formats and the sample description that
//! resource descriptions carry, and the few other values DXGI and Direct3D share. Data only.

newtypes! {
    DXGI_FORMAT(i32);
}
values! { DXGI_FORMAT:
    DXGI_FORMAT_UNKNOWN = 0,
    DXGI_FORMAT_R8G8B8A8_UNORM = 28,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DXGI_SAMPLE_DESC {
    pub Count: u32,
    pub Quality: u32,
}

// ---- What the graphics crate names beyond the above: Direct3D's own definitions, as Microsoft's bindings spell them. ----

newtypes! {
    DXGI_ALPHA_MODE(i32);
    DXGI_MODE_SCALING(i32);
    DXGI_MODE_SCANLINE_ORDER(i32);
}
values! { DXGI_ALPHA_MODE:
    DXGI_ALPHA_MODE_IGNORE = 3,
}
values! { DXGI_FORMAT:
    DXGI_FORMAT_A8_UNORM = 65,
    DXGI_FORMAT_B5G5R5A1_UNORM = 86,
    DXGI_FORMAT_B8G8R8A8_TYPELESS = 90,
    DXGI_FORMAT_B8G8R8A8_UNORM = 87,
    DXGI_FORMAT_B8G8R8A8_UNORM_SRGB = 91,
    DXGI_FORMAT_D16_UNORM = 55,
    DXGI_FORMAT_D24_UNORM_S8_UINT = 45,
    DXGI_FORMAT_D32_FLOAT = 40,
    DXGI_FORMAT_D32_FLOAT_S8X24_UINT = 20,
    DXGI_FORMAT_R10G10B10A2_TYPELESS = 23,
    DXGI_FORMAT_R10G10B10A2_UNORM = 24,
    DXGI_FORMAT_R16G16B16A16_FLOAT = 10,
    DXGI_FORMAT_R16G16B16A16_TYPELESS = 9,
    DXGI_FORMAT_R16_FLOAT = 54,
    DXGI_FORMAT_R16_TYPELESS = 53,
    DXGI_FORMAT_R16_UNORM = 56,
    DXGI_FORMAT_R24G8_TYPELESS = 44,
    DXGI_FORMAT_R24_UNORM_X8_TYPELESS = 46,
    DXGI_FORMAT_R32G32B32A32_FLOAT = 2,
    DXGI_FORMAT_R32G32B32_FLOAT = 6,
    DXGI_FORMAT_R32G32_UINT = 17,
    DXGI_FORMAT_R32G8X24_TYPELESS = 19,
    DXGI_FORMAT_R32_FLOAT = 41,
    DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS = 21,
    DXGI_FORMAT_R32_TYPELESS = 39,
    DXGI_FORMAT_R32_UINT = 42,
    DXGI_FORMAT_R8G8B8A8_TYPELESS = 27,
    DXGI_FORMAT_R8G8B8A8_UNORM_SRGB = 29,
    DXGI_FORMAT_R8_TYPELESS = 60,
    DXGI_FORMAT_R8_UINT = 62,
    DXGI_FORMAT_R9G9B9E5_SHAREDEXP = 67,
    DXGI_FORMAT_X24_TYPELESS_G8_UINT = 47,
    DXGI_FORMAT_X32_TYPELESS_G8X24_UINT = 22,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DXGI_RATIONAL {
    pub Numerator: u32,
    pub Denominator: u32,
}
// ---- The end of the graphics crate's definitions. ----

// ---- What the ray-tracing crate names beyond the above (the formats of a geometry's vertices and indices). ----

values! { DXGI_FORMAT:
    DXGI_FORMAT_R32G32B32_TYPELESS = 5,
    DXGI_FORMAT_R16G16B16A16_UNORM = 11,
    DXGI_FORMAT_R16G16B16A16_SNORM = 13,
    DXGI_FORMAT_R32G32_TYPELESS = 15,
    DXGI_FORMAT_R32G32_FLOAT = 16,
    DXGI_FORMAT_R8G8B8A8_SNORM = 31,
    DXGI_FORMAT_R16G16_FLOAT = 34,
    DXGI_FORMAT_R16G16_UNORM = 35,
    DXGI_FORMAT_R16G16_SNORM = 37,
    DXGI_FORMAT_R8G8_UNORM = 49,
    DXGI_FORMAT_R8G8_SNORM = 51,
    DXGI_FORMAT_R16_UINT = 57,
}

// ---- What the streaming and ray-tracing crates' own tests name beyond the above. ----

values! { DXGI_FORMAT:
    DXGI_FORMAT_R8_UNORM = 61,
    DXGI_FORMAT_BC1_UNORM = 71,
}
