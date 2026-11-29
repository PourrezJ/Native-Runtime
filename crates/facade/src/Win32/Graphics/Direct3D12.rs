//! `windows::Win32::Graphics::Direct3D12`: the device and what it makes (heaps, resources,
//! fences, queues, lists, pipelines), as the runtime's memory, shader and graphics crates name
//! them, with Direct3D's own structures and values.
//!
//! What answers for real is what needs no card: an object's description, the device it came
//! from, its name and private data, its casts and its reference count, by method and through
//! its table alike. Every call that would make or touch card memory is NOT YET WRITTEN OVER
//! VULKAN and says E_NOTIMPL (or, where Direct3D's signature has no result, a value that
//! claims nothing: 0). No device can be made yet (`D3D12CreateDevice`), so a run reaches none
//! of them; they are here so the crates above build, and so each one's place and signature is
//! ready for the change that writes it over `vk::Card`.
//!
//! The file has three parts: what the memory and shader crates name, written by hand; the
//! tables; and the larger part the graphics crate names, whose data and signatures are
//! Microsoft's bindings' own.

use crate::core::{Error, Interface, IUnknown, Param, Result, BOOL, GUID, HRESULT, PCSTR, PCWSTR};
use crate::object::{not_written, unspelled, UnspelledSlot};
use crate::object::{absent_interface, interface, Kind, Object};
use crate::Win32::Foundation::{E_INVALIDARG, HANDLE, LUID, S_OK};
use crate::Win32::Graphics::Direct3D::{D3D_FEATURE_LEVEL, ID3DBlob};
use crate::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
use std::ffi::c_void;

newtypes! {
    D3D12_HEAP_TYPE(i32);
    D3D12_CPU_PAGE_PROPERTY(i32);
    D3D12_MEMORY_POOL(i32);
    D3D12_RESOURCE_DIMENSION(i32);
    D3D12_TEXTURE_LAYOUT(i32);
    D3D12_RESIDENCY_PRIORITY(i32);
    D3D12_FEATURE(i32);
    D3D12_DESCRIPTOR_HEAP_TYPE(i32);
}
flags! {
    D3D12_HEAP_FLAGS(i32);
    D3D12_RESOURCE_FLAGS(i32);
    D3D12_RESOURCE_STATES(i32);
    D3D12_DESCRIPTOR_HEAP_FLAGS(i32);
    D3D12_FENCE_FLAGS(i32);
}

values! { D3D12_HEAP_TYPE:
    D3D12_HEAP_TYPE_DEFAULT = 1,
    D3D12_HEAP_TYPE_UPLOAD = 2,
    D3D12_HEAP_TYPE_READBACK = 3,
    D3D12_HEAP_TYPE_CUSTOM = 4,
    D3D12_HEAP_TYPE_GPU_UPLOAD = 5,
}
values! { D3D12_CPU_PAGE_PROPERTY:
    D3D12_CPU_PAGE_PROPERTY_UNKNOWN = 0,
    D3D12_CPU_PAGE_PROPERTY_NOT_AVAILABLE = 1,
    D3D12_CPU_PAGE_PROPERTY_WRITE_COMBINE = 2,
    D3D12_CPU_PAGE_PROPERTY_WRITE_BACK = 3,
}
values! { D3D12_MEMORY_POOL:
    D3D12_MEMORY_POOL_UNKNOWN = 0,
    D3D12_MEMORY_POOL_L0 = 1,
    D3D12_MEMORY_POOL_L1 = 2,
}
values! { D3D12_HEAP_FLAGS:
    D3D12_HEAP_FLAG_NONE = 0,
    D3D12_HEAP_FLAG_SHARED = 1,
    D3D12_HEAP_FLAG_DENY_BUFFERS = 4,
    D3D12_HEAP_FLAG_ALLOW_DISPLAY = 8,
    D3D12_HEAP_FLAG_SHARED_CROSS_ADAPTER = 32,
    D3D12_HEAP_FLAG_DENY_RT_DS_TEXTURES = 64,
    D3D12_HEAP_FLAG_DENY_NON_RT_DS_TEXTURES = 128,
    D3D12_HEAP_FLAG_HARDWARE_PROTECTED = 256,
    D3D12_HEAP_FLAG_ALLOW_WRITE_WATCH = 512,
    D3D12_HEAP_FLAG_ALLOW_SHADER_ATOMICS = 1024,
    D3D12_HEAP_FLAG_CREATE_NOT_RESIDENT = 2048,
    D3D12_HEAP_FLAG_CREATE_NOT_ZEROED = 4096,
    D3D12_HEAP_FLAG_ALLOW_ALL_BUFFERS_AND_TEXTURES = 0,
    D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS = 192,
    D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES = 68,
    D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES = 132,
}
values! { D3D12_RESOURCE_DIMENSION:
    D3D12_RESOURCE_DIMENSION_UNKNOWN = 0,
    D3D12_RESOURCE_DIMENSION_BUFFER = 1,
    D3D12_RESOURCE_DIMENSION_TEXTURE1D = 2,
    D3D12_RESOURCE_DIMENSION_TEXTURE2D = 3,
    D3D12_RESOURCE_DIMENSION_TEXTURE3D = 4,
}
values! { D3D12_TEXTURE_LAYOUT:
    D3D12_TEXTURE_LAYOUT_UNKNOWN = 0,
    D3D12_TEXTURE_LAYOUT_ROW_MAJOR = 1,
    D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE = 2,
    D3D12_TEXTURE_LAYOUT_64KB_STANDARD_SWIZZLE = 3,
}
values! { D3D12_RESOURCE_FLAGS:
    D3D12_RESOURCE_FLAG_NONE = 0,
    D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET = 1,
    D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL = 2,
    D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS = 4,
    D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE = 8,
    D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER = 16,
    D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS = 32,
    D3D12_RESOURCE_FLAG_RAYTRACING_ACCELERATION_STRUCTURE = 256,
}
values! { D3D12_RESOURCE_STATES:
    D3D12_RESOURCE_STATE_COMMON = 0,
    D3D12_RESOURCE_STATE_GENERIC_READ = 2755,
}
values! { D3D12_RESIDENCY_PRIORITY:
    D3D12_RESIDENCY_PRIORITY_MINIMUM = 0x2800_0000,
    D3D12_RESIDENCY_PRIORITY_LOW = 0x5000_0000,
    D3D12_RESIDENCY_PRIORITY_NORMAL = 0x7800_0000,
    D3D12_RESIDENCY_PRIORITY_HIGH = 0xa001_0000u32 as i32,
    D3D12_RESIDENCY_PRIORITY_MAXIMUM = 0xc800_0000u32 as i32,
}
values! { D3D12_FEATURE:
    D3D12_FEATURE_D3D12_OPTIONS16 = 45,
}
values! { D3D12_DESCRIPTOR_HEAP_TYPE:
    D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV = 0,
    D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER = 1,
    D3D12_DESCRIPTOR_HEAP_TYPE_RTV = 2,
    D3D12_DESCRIPTOR_HEAP_TYPE_DSV = 3,
}
values! { D3D12_DESCRIPTOR_HEAP_FLAGS:
    D3D12_DESCRIPTOR_HEAP_FLAG_NONE = 0,
    D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE = 1,
}
values! { D3D12_FENCE_FLAGS:
    D3D12_FENCE_FLAG_NONE = 0,
    D3D12_FENCE_FLAG_SHARED = 1,
    D3D12_FENCE_FLAG_SHARED_CROSS_ADAPTER = 2,
    D3D12_FENCE_FLAG_NON_MONITORED = 4,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_HEAP_PROPERTIES {
    pub Type: D3D12_HEAP_TYPE,
    pub CPUPageProperty: D3D12_CPU_PAGE_PROPERTY,
    pub MemoryPoolPreference: D3D12_MEMORY_POOL,
    pub CreationNodeMask: u32,
    pub VisibleNodeMask: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_HEAP_DESC {
    pub SizeInBytes: u64,
    pub Properties: D3D12_HEAP_PROPERTIES,
    pub Alignment: u64,
    pub Flags: D3D12_HEAP_FLAGS,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_RESOURCE_DESC {
    pub Dimension: D3D12_RESOURCE_DIMENSION,
    pub Alignment: u64,
    pub Width: u64,
    pub Height: u32,
    pub DepthOrArraySize: u16,
    pub MipLevels: u16,
    pub Format: DXGI_FORMAT,
    pub SampleDesc: DXGI_SAMPLE_DESC,
    pub Layout: D3D12_TEXTURE_LAYOUT,
    pub Flags: D3D12_RESOURCE_FLAGS,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_RESOURCE_ALLOCATION_INFO {
    pub SizeInBytes: u64,
    pub Alignment: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_RANGE {
    pub Begin: usize,
    pub End: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_DESCRIPTOR_HEAP_DESC {
    pub Type: D3D12_DESCRIPTOR_HEAP_TYPE,
    pub NumDescriptors: u32,
    pub Flags: D3D12_DESCRIPTOR_HEAP_FLAGS,
    pub NodeMask: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_FEATURE_DATA_D3D12_OPTIONS16 {
    pub DynamicDepthBiasSupported: BOOL,
    pub GPUUploadHeapSupported: BOOL,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_DEPTH_STENCIL_VALUE {
    pub Depth: f32,
    pub Stencil: u8,
}

/// The value a target is expected to be cleared to: a colour, or a depth and a stencil.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct D3D12_CLEAR_VALUE {
    pub Format: DXGI_FORMAT,
    pub Anonymous: D3D12_CLEAR_VALUE_0,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union D3D12_CLEAR_VALUE_0 {
    pub Color: [f32; 4],
    pub DepthStencil: D3D12_DEPTH_STENCIL_VALUE,
}

// Direct3D's own sizes: a wrong field above fails the build.
const _: () = assert!(size_of::<D3D12_HEAP_DESC>() == 48 && size_of::<D3D12_RESOURCE_DESC>() == 56 && size_of::<D3D12_HEAP_PROPERTIES>() == 20 && size_of::<D3D12_CLEAR_VALUE>() == 20);

// What a root signature and a graphics pipeline are described with: the structures in full,
// since a description is laid out by all its fields, and of each enumeration only the values
// the runtime's crates name.
newtypes! {
    D3D_ROOT_SIGNATURE_VERSION(i32);
    D3D12_DESCRIPTOR_RANGE_TYPE(i32);
    D3D12_ROOT_PARAMETER_TYPE(i32);
    D3D12_SHADER_VISIBILITY(i32);
    D3D12_FILTER(i32);
    D3D12_TEXTURE_ADDRESS_MODE(i32);
    D3D12_COMPARISON_FUNC(i32);
    D3D12_STATIC_BORDER_COLOR(i32);
    D3D12_BLEND(i32);
    D3D12_BLEND_OP(i32);
    D3D12_LOGIC_OP(i32);
    D3D12_FILL_MODE(i32);
    D3D12_CULL_MODE(i32);
    D3D12_CONSERVATIVE_RASTERIZATION_MODE(i32);
    D3D12_DEPTH_WRITE_MASK(i32);
    D3D12_STENCIL_OP(i32);
    D3D12_INPUT_CLASSIFICATION(i32);
    D3D12_INDEX_BUFFER_STRIP_CUT_VALUE(i32);
    D3D12_PRIMITIVE_TOPOLOGY_TYPE(i32);
    D3D12_MESSAGE_CATEGORY(i32);
    D3D12_MESSAGE_SEVERITY(i32);
    D3D12_MESSAGE_ID(i32);
}
flags! {
    D3D12_DESCRIPTOR_RANGE_FLAGS(i32);
    D3D12_ROOT_DESCRIPTOR_FLAGS(i32);
    D3D12_ROOT_SIGNATURE_FLAGS(i32);
    D3D12_PIPELINE_STATE_FLAGS(i32);
}
values! { D3D_ROOT_SIGNATURE_VERSION:
    D3D_ROOT_SIGNATURE_VERSION_1_1 = 2,
}
values! { D3D12_DESCRIPTOR_RANGE_TYPE:
    D3D12_DESCRIPTOR_RANGE_TYPE_SRV = 0,
    D3D12_DESCRIPTOR_RANGE_TYPE_UAV = 1,
    D3D12_DESCRIPTOR_RANGE_TYPE_CBV = 2,
    D3D12_DESCRIPTOR_RANGE_TYPE_SAMPLER = 3,
}
values! { D3D12_DESCRIPTOR_RANGE_FLAGS:
    D3D12_DESCRIPTOR_RANGE_FLAG_DESCRIPTORS_VOLATILE = 1,
    D3D12_DESCRIPTOR_RANGE_FLAG_DATA_VOLATILE = 2,
}
/// A range's place in its table: straight after the range before it.
pub const D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND: u32 = 0xffff_ffff;
values! { D3D12_ROOT_PARAMETER_TYPE:
    D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE = 0,
}
values! { D3D12_SHADER_VISIBILITY:
    D3D12_SHADER_VISIBILITY_ALL = 0,
}
values! { D3D12_ROOT_SIGNATURE_FLAGS:
    D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT = 1,
    D3D12_ROOT_SIGNATURE_FLAG_CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED = 1024,
    D3D12_ROOT_SIGNATURE_FLAG_SAMPLER_HEAP_DIRECTLY_INDEXED = 2048,
}
values! { D3D12_FILL_MODE:
    D3D12_FILL_MODE_SOLID = 3,
}
values! { D3D12_CULL_MODE:
    D3D12_CULL_MODE_NONE = 1,
}
values! { D3D12_PRIMITIVE_TOPOLOGY_TYPE:
    D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE = 3,
}
values! { D3D12_MESSAGE_SEVERITY:
    D3D12_MESSAGE_SEVERITY_ERROR = 1,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_DESCRIPTOR_RANGE1 {
    pub RangeType: D3D12_DESCRIPTOR_RANGE_TYPE,
    pub NumDescriptors: u32,
    pub BaseShaderRegister: u32,
    pub RegisterSpace: u32,
    pub Flags: D3D12_DESCRIPTOR_RANGE_FLAGS,
    pub OffsetInDescriptorsFromTableStart: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_ROOT_DESCRIPTOR_TABLE1 {
    pub NumDescriptorRanges: u32,
    pub pDescriptorRanges: *const D3D12_DESCRIPTOR_RANGE1,
}
impl Default for D3D12_ROOT_DESCRIPTOR_TABLE1 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_ROOT_CONSTANTS {
    pub ShaderRegister: u32,
    pub RegisterSpace: u32,
    pub Num32BitValues: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_ROOT_DESCRIPTOR1 {
    pub ShaderRegister: u32,
    pub RegisterSpace: u32,
    pub Flags: D3D12_ROOT_DESCRIPTOR_FLAGS,
}

/// One root parameter: a table of ranges, constants, or one descriptor, by `ParameterType`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct D3D12_ROOT_PARAMETER1 {
    pub ParameterType: D3D12_ROOT_PARAMETER_TYPE,
    pub Anonymous: D3D12_ROOT_PARAMETER1_0,
    pub ShaderVisibility: D3D12_SHADER_VISIBILITY,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union D3D12_ROOT_PARAMETER1_0 {
    pub DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1,
    pub Constants: D3D12_ROOT_CONSTANTS,
    pub Descriptor: D3D12_ROOT_DESCRIPTOR1,
}
impl Default for D3D12_ROOT_PARAMETER1 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_STATIC_SAMPLER_DESC {
    pub Filter: D3D12_FILTER,
    pub AddressU: D3D12_TEXTURE_ADDRESS_MODE,
    pub AddressV: D3D12_TEXTURE_ADDRESS_MODE,
    pub AddressW: D3D12_TEXTURE_ADDRESS_MODE,
    pub MipLODBias: f32,
    pub MaxAnisotropy: u32,
    pub ComparisonFunc: D3D12_COMPARISON_FUNC,
    pub BorderColor: D3D12_STATIC_BORDER_COLOR,
    pub MinLOD: f32,
    pub MaxLOD: f32,
    pub ShaderRegister: u32,
    pub RegisterSpace: u32,
    pub ShaderVisibility: D3D12_SHADER_VISIBILITY,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_ROOT_SIGNATURE_DESC1 {
    pub NumParameters: u32,
    pub pParameters: *const D3D12_ROOT_PARAMETER1,
    pub NumStaticSamplers: u32,
    pub pStaticSamplers: *const D3D12_STATIC_SAMPLER_DESC,
    pub Flags: D3D12_ROOT_SIGNATURE_FLAGS,
}
impl Default for D3D12_ROOT_SIGNATURE_DESC1 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

/// A root signature's description in the form its `Version` names: Direct3D's three forms
/// (1.0, 1.1, 1.2), all of one size and alignment.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
    pub Version: D3D_ROOT_SIGNATURE_VERSION,
    pub Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 {
    pub Desc_1_0: D3D12_ROOT_SIGNATURE_DESC,
    pub Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1,
    pub Desc_1_2: D3D12_ROOT_SIGNATURE_DESC2,
}
impl Default for D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

/// A compiled program: its container's bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_SHADER_BYTECODE {
    pub pShaderBytecode: *const c_void,
    pub BytecodeLength: usize,
}
impl Default for D3D12_SHADER_BYTECODE {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_SO_DECLARATION_ENTRY {
    pub Stream: u32,
    pub SemanticName: PCSTR,
    pub SemanticIndex: u32,
    pub StartComponent: u8,
    pub ComponentCount: u8,
    pub OutputSlot: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_STREAM_OUTPUT_DESC {
    pub pSODeclaration: *const D3D12_SO_DECLARATION_ENTRY,
    pub NumEntries: u32,
    pub pBufferStrides: *const u32,
    pub NumStrides: u32,
    pub RasterizedStream: u32,
}
impl Default for D3D12_STREAM_OUTPUT_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_RENDER_TARGET_BLEND_DESC {
    pub BlendEnable: BOOL,
    pub LogicOpEnable: BOOL,
    pub SrcBlend: D3D12_BLEND,
    pub DestBlend: D3D12_BLEND,
    pub BlendOp: D3D12_BLEND_OP,
    pub SrcBlendAlpha: D3D12_BLEND,
    pub DestBlendAlpha: D3D12_BLEND,
    pub BlendOpAlpha: D3D12_BLEND_OP,
    pub LogicOp: D3D12_LOGIC_OP,
    pub RenderTargetWriteMask: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_BLEND_DESC {
    pub AlphaToCoverageEnable: BOOL,
    pub IndependentBlendEnable: BOOL,
    pub RenderTarget: [D3D12_RENDER_TARGET_BLEND_DESC; 8],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_RASTERIZER_DESC {
    pub FillMode: D3D12_FILL_MODE,
    pub CullMode: D3D12_CULL_MODE,
    pub FrontCounterClockwise: BOOL,
    pub DepthBias: i32,
    pub DepthBiasClamp: f32,
    pub SlopeScaledDepthBias: f32,
    pub DepthClipEnable: BOOL,
    pub MultisampleEnable: BOOL,
    pub AntialiasedLineEnable: BOOL,
    pub ForcedSampleCount: u32,
    pub ConservativeRaster: D3D12_CONSERVATIVE_RASTERIZATION_MODE,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_DEPTH_STENCILOP_DESC {
    pub StencilFailOp: D3D12_STENCIL_OP,
    pub StencilDepthFailOp: D3D12_STENCIL_OP,
    pub StencilPassOp: D3D12_STENCIL_OP,
    pub StencilFunc: D3D12_COMPARISON_FUNC,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_DEPTH_STENCIL_DESC {
    pub DepthEnable: BOOL,
    pub DepthWriteMask: D3D12_DEPTH_WRITE_MASK,
    pub DepthFunc: D3D12_COMPARISON_FUNC,
    pub StencilEnable: BOOL,
    pub StencilReadMask: u8,
    pub StencilWriteMask: u8,
    pub FrontFace: D3D12_DEPTH_STENCILOP_DESC,
    pub BackFace: D3D12_DEPTH_STENCILOP_DESC,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_INPUT_ELEMENT_DESC {
    pub SemanticName: PCSTR,
    pub SemanticIndex: u32,
    pub Format: DXGI_FORMAT,
    pub InputSlot: u32,
    pub AlignedByteOffset: u32,
    pub InputSlotClass: D3D12_INPUT_CLASSIFICATION,
    pub InstanceDataStepRate: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_INPUT_LAYOUT_DESC {
    pub pInputElementDescs: *const D3D12_INPUT_ELEMENT_DESC,
    pub NumElements: u32,
}
impl Default for D3D12_INPUT_LAYOUT_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_CACHED_PIPELINE_STATE {
    pub pCachedBlob: *const c_void,
    pub CachedBlobSizeInBytes: usize,
}
impl Default for D3D12_CACHED_PIPELINE_STATE {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

/// A graphics pipeline as it is asked of the device. It holds a reference to its root
/// signature that it does not give back by itself (`ManuallyDrop`, as in the bindings: the
/// structure is Direct3D's plain one, and its maker drops the reference when done).
#[repr(C)]
#[derive(Clone, Debug, PartialEq)]
pub struct D3D12_GRAPHICS_PIPELINE_STATE_DESC {
    pub pRootSignature: std::mem::ManuallyDrop<Option<ID3D12RootSignature>>,
    pub VS: D3D12_SHADER_BYTECODE,
    pub PS: D3D12_SHADER_BYTECODE,
    pub DS: D3D12_SHADER_BYTECODE,
    pub HS: D3D12_SHADER_BYTECODE,
    pub GS: D3D12_SHADER_BYTECODE,
    pub StreamOutput: D3D12_STREAM_OUTPUT_DESC,
    pub BlendState: D3D12_BLEND_DESC,
    pub SampleMask: u32,
    pub RasterizerState: D3D12_RASTERIZER_DESC,
    pub DepthStencilState: D3D12_DEPTH_STENCIL_DESC,
    pub InputLayout: D3D12_INPUT_LAYOUT_DESC,
    pub IBStripCutValue: D3D12_INDEX_BUFFER_STRIP_CUT_VALUE,
    pub PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE,
    pub NumRenderTargets: u32,
    pub RTVFormats: [DXGI_FORMAT; 8],
    pub DSVFormat: DXGI_FORMAT,
    pub SampleDesc: DXGI_SAMPLE_DESC,
    pub NodeMask: u32,
    pub CachedPSO: D3D12_CACHED_PIPELINE_STATE,
    pub Flags: D3D12_PIPELINE_STATE_FLAGS,
}
impl Default for D3D12_GRAPHICS_PIPELINE_STATE_DESC {
    /// All zero, as Direct3D's own empty description is: no root signature, no program.
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

/// One message of the debug layer; its text follows the structure in the caller's buffer.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_MESSAGE {
    pub Category: D3D12_MESSAGE_CATEGORY,
    pub Severity: D3D12_MESSAGE_SEVERITY,
    pub ID: D3D12_MESSAGE_ID,
    pub pDescription: *const u8,
    pub DescriptionByteLength: usize,
}
impl Default for D3D12_MESSAGE {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}

// Direct3D's own sizes on a 64-bit system: a wrong field above fails the build.
const _: () = assert!(size_of::<D3D12_DESCRIPTOR_RANGE1>() == 24 && size_of::<D3D12_ROOT_PARAMETER1>() == 32 && size_of::<D3D12_STATIC_SAMPLER_DESC>() == 52 && size_of::<D3D12_ROOT_SIGNATURE_DESC1>() == 40 && size_of::<D3D12_VERSIONED_ROOT_SIGNATURE_DESC>() == 48);
const _: () = assert!(size_of::<D3D12_STREAM_OUTPUT_DESC>() == 32 && size_of::<D3D12_SO_DECLARATION_ENTRY>() == 24 && size_of::<D3D12_BLEND_DESC>() == 328 && size_of::<D3D12_RASTERIZER_DESC>() == 44 && size_of::<D3D12_DEPTH_STENCIL_DESC>() == 52 && size_of::<D3D12_INPUT_ELEMENT_DESC>() == 32);
const _: () = assert!(size_of::<D3D12_GRAPHICS_PIPELINE_STATE_DESC>() == 656 && std::mem::offset_of!(D3D12_GRAPHICS_PIPELINE_STATE_DESC, CachedPSO) == 632 && size_of::<D3D12_MESSAGE>() == 32);

interface!(ID3D12Object, 0xc4fec28f_7966_4e95_9f94_f431cb56c3b8, kinds: [Device, Heap, Resource, DescriptorHeap, Fence, RootSignature, PipelineState, CommandQueue, CommandAllocator, CommandList, CommandSignature, QueryHeap, PipelineLibrary], bases: [], vtable: ID3D12Object_Vtbl);
interface!(ID3D12DeviceChild, 0x905db94b_a00c_4140_9df5_2b64ca9ea357, kinds: [Heap, Resource, DescriptorHeap, Fence, RootSignature, PipelineState, CommandQueue, CommandAllocator, CommandList, CommandSignature, QueryHeap, PipelineLibrary], bases: [ID3D12Object], parent: ID3D12Object, vtable: ID3D12DeviceChild_Vtbl);
interface!(ID3D12Pageable, 0x63ee58fb_1268_4835_86da_f008ce62f0d6, kinds: [Heap, Resource, DescriptorHeap, Fence, PipelineState, CommandQueue, CommandAllocator, CommandSignature, QueryHeap], bases: [ID3D12Object, ID3D12DeviceChild], parent: ID3D12DeviceChild, vtable: ID3D12Pageable_Vtbl);
interface!(
    /// A root signature. Nothing makes one yet: `ID3D12Device::CreateRootSignature` is not
    /// written over Vulkan.
    ID3D12RootSignature, 0xc54a6b66_72df_4ee8_8be5_a946a1429214, kinds: [RootSignature], bases: [ID3D12Object, ID3D12DeviceChild], parent: ID3D12DeviceChild, vtable: ID3D12DeviceChild_Vtbl
);
interface!(
    /// A pipeline state. Nothing makes one yet: `ID3D12Device::CreateGraphicsPipelineState` is
    /// not written over Vulkan.
    ID3D12PipelineState, 0x765a30f3_f624_4c6f_a828_ace948622445, kinds: [PipelineState], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12Pageable], parent: ID3D12Pageable, vtable: ID3D12Pageable_Vtbl
);
interface!(ID3D12Heap, 0x6b3b2502_6e51_45b3_90ee_9884265e8df3, kinds: [Heap], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12Pageable], parent: ID3D12Pageable, vtable: ID3D12Pageable_Vtbl);
interface!(ID3D12Resource, 0x696442be_a72e_4059_bc79_5b5c98040fad, kinds: [Resource], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12Pageable], parent: ID3D12Pageable, vtable: ID3D12Resource_Vtbl);
interface!(ID3D12DescriptorHeap, 0x8efb471d_616c_4f49_90f7_127bb763fa51, kinds: [DescriptorHeap], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12Pageable], parent: ID3D12Pageable, vtable: ID3D12Pageable_Vtbl);
interface!(ID3D12Fence, 0x0a753dcf_c4d8_4b91_adf6_be5a60d95a76, kinds: [Fence], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12Pageable], parent: ID3D12Pageable, vtable: ID3D12Fence_Vtbl);
interface!(
    /// The device. Its object holds the opened Vulkan card (`object::Kind::Device`): every
    /// method below that says "not yet written over Vulkan" is to be written against it.
    ID3D12Device, 0x189819f1_1db6_4b57_be54_1821339b85f7, kinds: [Device], bases: [ID3D12Object], parent: ID3D12Object, vtable: ID3D12Device_Vtbl
);
interface!(ID3D12Device1, 0x77acce80_638e_4e65_8895_c1f23386863e, kinds: [Device], bases: [ID3D12Object, ID3D12Device], parent: ID3D12Device, vtable: ID3D12Device1_Vtbl);
interface!(ID3D12Device2, 0x30baa41e_b15b_475c_a0bb_1af5c5b64328, kinds: [Device], bases: [ID3D12Object, ID3D12Device, ID3D12Device1], parent: ID3D12Device1, vtable: ID3D12Device2_Vtbl);
interface!(ID3D12Device3, 0x81dadc15_2bad_4392_93c5_101345c4aa98, kinds: [Device], bases: [ID3D12Object, ID3D12Device, ID3D12Device1, ID3D12Device2], parent: ID3D12Device2, vtable: ID3D12Device3_Vtbl);

/// Not yet written over Vulkan: no device is made, `result__` is left as it was and the
/// answer is E_NOTIMPL. (It will open the card, `vk::Card::open`, and put it behind an
/// `ID3D12Device`; until then no Direct3D object exists in a Linux run.)
pub unsafe fn D3D12CreateDevice<P0: Param<IUnknown>, T: Interface>(_padapter: P0, _minimumfeaturelevel: D3D_FEATURE_LEVEL, _result__: *mut Option<T>) -> Result<()> {
    Err(Error::not_yet("D3D12CreateDevice"))
}

absent_interface!(
    /// Direct3D's debug layer. A name only: no checking layer is written over Vulkan yet
    /// (`D3D12GetDebugInterface` gives none).
    ID3D12Debug, 0x344488b7_6846_474b_b989_f027448245e0, bases: []
);
impl ID3D12Debug {
    pub unsafe fn EnableDebugLayer(&self) {
        match self.0 {}
    }
}

absent_interface!(
    /// The debug layer's messages, an interface a device has when the layer is on. A name
    /// only: no device answers a cast to it, as on Windows with the layer off.
    ID3D12InfoQueue, 0x0742a90b_c387_483f_b946_30a7e4e61458, bases: []
);
impl ID3D12InfoQueue {
    pub unsafe fn GetNumStoredMessages(&self) -> u64 {
        match self.0 {}
    }
    pub unsafe fn GetMessage(&self, _messageindex: u64, _pmessage: Option<*mut D3D12_MESSAGE>, _pmessagebytelength: *mut usize) -> Result<()> {
        match self.0 {}
    }
    pub unsafe fn ClearStoredMessages(&self) {
        match self.0 {}
    }
}

/// Not yet written over Vulkan: no debug layer is given, `result__` is left as it was and the
/// answer is E_NOTIMPL. (Vulkan's counterpart is its validation layers; turning them on and
/// reading their messages is not written.)
pub unsafe fn D3D12GetDebugInterface<T: Interface>(_result__: *mut Option<T>) -> Result<()> {
    Err(Error::not_yet("D3D12GetDebugInterface"))
}

/// Not yet written for Linux: no blob is made, `ppblob` and `pperrorblob` are left as they
/// were and the answer is E_NOTIMPL. (On Windows d3d12.dll writes the description out as the
/// bytes `CreateRootSignature` reads. It needs no card, only that format written here, and
/// nothing can use the bytes until root signatures themselves are written over Vulkan.)
pub unsafe fn D3D12SerializeVersionedRootSignature(_prootsignature: *const D3D12_VERSIONED_ROOT_SIGNATURE_DESC, _ppblob: *mut Option<ID3DBlob>, _pperrorblob: Option<*mut Option<ID3DBlob>>) -> Result<()> {
    Err(Error::not_for_linux("D3D12SerializeVersionedRootSignature"))
}

/// Not yet written for Linux: no blob is made, and the answer is E_NOTIMPL, as
/// `D3D12SerializeVersionedRootSignature`'s is (this is its form for a 1.0 description).
pub unsafe fn D3D12SerializeRootSignature(_prootsignature: *const D3D12_ROOT_SIGNATURE_DESC, _version: D3D_ROOT_SIGNATURE_VERSION, _ppblob: *mut Option<ID3DBlob>, _pperrorblob: Option<*mut Option<ID3DBlob>>) -> Result<()> {
    Err(Error::not_for_linux("D3D12SerializeRootSignature"))
}

/// Not yet written for Linux: no reader is made, `pprootsignaturedeserializer` is left as it
/// was and the answer is E_NOTIMPL. (On Windows d3d12.dll reads a serialized root signature
/// back into its 1.0 description. It needs no card, only that format read here.)
pub unsafe fn D3D12CreateRootSignatureDeserializer(_psrcdata: *const c_void, _srcdatasizeinbytes: usize, _prootsignaturedeserializerinterface: *const GUID, _pprootsignaturedeserializer: *mut *mut c_void) -> Result<()> {
    Err(Error::not_for_linux("D3D12CreateRootSignatureDeserializer"))
}

/// Not yet written for Linux: no reader is made, `pprootsignaturedeserializer` is left as it
/// was and the answer is E_NOTIMPL. (As `D3D12CreateRootSignatureDeserializer`, for a
/// description of any version.)
pub unsafe fn D3D12CreateVersionedRootSignatureDeserializer(_psrcdata: *const c_void, _srcdatasizeinbytes: usize, _prootsignaturedeserializerinterface: *const GUID, _pprootsignaturedeserializer: *mut *mut c_void) -> Result<()> {
    Err(Error::not_for_linux("D3D12CreateVersionedRootSignatureDeserializer"))
}

impl ID3D12Object {
    /// `pdata` kept on the object under `guid`, in place of what was there (None: nothing
    /// kept). The object holds one reference to it and gives it back when it is destroyed
    /// itself or the entry is replaced. Bookkeeping only, and written in full.
    pub unsafe fn SetPrivateDataInterface<P1: Param<IUnknown>>(&self, guid: *const GUID, pdata: P1) -> Result<()> {
        self.0.set_private(unsafe { *guid }.to_u128(), pdata.param());
        Ok(())
    }
}

impl ID3D12DeviceChild {
    /// The device the object was made by, through the interface asked (E_NOINTERFACE when a
    /// device does not have it). Bookkeeping only, and written in full.
    pub unsafe fn GetDevice<T: Interface>(&self, result__: *mut Option<T>) -> Result<()> {
        let device = self.0.device().expect("a device child is a heap, a resource, a descriptor heap or a fence");
        unsafe { *result__ = Some(device.cast::<T>()?) };
        Ok(())
    }
}

impl ID3D12Device {
    /// The device over an opened card: the one place a device comes into being.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn over(card: vk::Card) -> ID3D12Device {
        ID3D12Device(Object::new(Kind::Device { card }))
    }

    /// The card behind the device.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn card(&self) -> &vk::Card {
        match &self.0.kind {
            Kind::Device { card } => card,
            _ => unreachable!("an ID3D12Device is made over a device object only"),
        }
    }

    /// Not yet written over Vulkan: the answer is a zero identifier, which names no adapter.
    pub unsafe fn GetAdapterLuid(&self) -> LUID {
        LUID::default()
    }

    /// Not yet written over Vulkan: E_NOTIMPL for every feature, and the caller's structure is
    /// left as it was (so a feature reads as not supported).
    pub unsafe fn CheckFeatureSupport(&self, _feature: D3D12_FEATURE, _pfeaturesupportdata: *mut c_void, _featuresupportdatasize: u32) -> Result<()> {
        Err(Error::not_yet("ID3D12Device::CheckFeatureSupport"))
    }

    /// Not yet written over Vulkan: no heap is made, `result__` is left as it was, E_NOTIMPL.
    pub unsafe fn CreateHeap<T: Interface>(&self, _pdesc: *const D3D12_HEAP_DESC, _result__: *mut Option<T>) -> Result<()> {
        Err(Error::not_yet("ID3D12Device::CreateHeap"))
    }

    /// Not yet written over Vulkan: no resource is made, `result__` is left as it was, E_NOTIMPL.
    pub unsafe fn CreatePlacedResource<P0: Param<ID3D12Heap>, T: Interface>(&self, _pheap: P0, _heapoffset: u64, _pdesc: *const D3D12_RESOURCE_DESC, _initialstate: D3D12_RESOURCE_STATES, _poptimizedclearvalue: Option<*const D3D12_CLEAR_VALUE>, _result__: *mut Option<T>) -> Result<()> {
        Err(Error::not_yet("ID3D12Device::CreatePlacedResource"))
    }

    /// Not yet written over Vulkan: no resource is made, `result__` is left as it was, E_NOTIMPL.
    pub unsafe fn CreateCommittedResource<T: Interface>(&self, _pheapproperties: *const D3D12_HEAP_PROPERTIES, _heapflags: D3D12_HEAP_FLAGS, _pdesc: *const D3D12_RESOURCE_DESC, _initialresourcestate: D3D12_RESOURCE_STATES, _poptimizedclearvalue: Option<*const D3D12_CLEAR_VALUE>, _result__: *mut Option<T>) -> Result<()> {
        Err(Error::not_yet("ID3D12Device::CreateCommittedResource"))
    }

    /// Not yet written over Vulkan: the answer is 0 bytes on a 0 alignment, which is no
    /// allocation's size (the card's own figure for a description is not asked yet).
    pub unsafe fn GetResourceAllocationInfo(&self, _visiblemask: u32, _presourcedescs: &[D3D12_RESOURCE_DESC]) -> D3D12_RESOURCE_ALLOCATION_INFO {
        D3D12_RESOURCE_ALLOCATION_INFO::default()
    }

    /// Not yet written over Vulkan: the answer is 0, which is no descriptor's size.
    pub unsafe fn GetDescriptorHandleIncrementSize(&self, _descriptorheaptype: D3D12_DESCRIPTOR_HEAP_TYPE) -> u32 {
        0
    }

    /// Not yet written over Vulkan: no root signature is made, E_NOTIMPL.
    pub unsafe fn CreateRootSignature<T: Interface>(&self, _nodemask: u32, _pblobwithrootsignature: &[u8]) -> Result<T> {
        Err(Error::not_yet("ID3D12Device::CreateRootSignature"))
    }

    /// Not yet written over Vulkan: no pipeline is made, E_NOTIMPL.
    pub unsafe fn CreateGraphicsPipelineState<T: Interface>(&self, _pdesc: *const D3D12_GRAPHICS_PIPELINE_STATE_DESC) -> Result<T> {
        Err(Error::not_yet("ID3D12Device::CreateGraphicsPipelineState"))
    }

    /// Not yet written over Vulkan: no fence is made, E_NOTIMPL.
    pub unsafe fn CreateFence<T: Interface>(&self, _initialvalue: u64, _flags: D3D12_FENCE_FLAGS) -> Result<T> {
        Err(Error::not_yet("ID3D12Device::CreateFence"))
    }
}

impl ID3D12Device1 {
    /// Not yet written over Vulkan: no priority is set, E_NOTIMPL. (Vulkan's counterpart is
    /// VK_EXT_pageable_device_local_memory; whether it serves is not yet looked at.)
    pub unsafe fn SetResidencyPriority(&self, _numobjects: u32, _ppobjects: *const Option<ID3D12Pageable>, _ppriorities: *const D3D12_RESIDENCY_PRIORITY) -> Result<()> {
        Err(Error::not_yet("ID3D12Device1::SetResidencyPriority"))
    }
}

impl ID3D12Device3 {
    /// Not yet written over Vulkan: no heap is opened over the memory at `paddress`, E_NOTIMPL.
    /// (This is how the memory crate puts the game's own pages on the card on Windows; over
    /// Vulkan the same end is reached the other way round, the card's memory mapped at the
    /// game's address, `vk::Card::map_at`. That design is not written here.)
    pub unsafe fn OpenExistingHeapFromAddress<T: Interface>(&self, _paddress: *const c_void) -> Result<T> {
        Err(Error::not_yet("ID3D12Device3::OpenExistingHeapFromAddress"))
    }

    /// Not yet written over Vulkan: no heap is opened over the section, E_NOTIMPL.
    pub unsafe fn OpenExistingHeapFromFileMapping<T: Interface>(&self, _hfilemapping: HANDLE) -> Result<T> {
        Err(Error::not_yet("ID3D12Device3::OpenExistingHeapFromFileMapping"))
    }
}

impl ID3D12Heap {
    /// A heap object as described: the record only. No card memory is behind it yet (that is
    /// CreateHeap's work, not yet written over Vulkan), so only this crate's tests make one.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn made(device: &ID3D12Device, desc: D3D12_HEAP_DESC) -> ID3D12Heap {
        ID3D12Heap(Object::new(Kind::Heap { device: device.clone(), desc }))
    }

    /// The description the heap was made with.
    pub unsafe fn GetDesc(&self) -> D3D12_HEAP_DESC {
        match &self.0.kind {
            Kind::Heap { desc, .. } => *desc,
            _ => unreachable!("an ID3D12Heap is made over a heap object only"),
        }
    }
}

impl ID3D12Resource {
    /// A resource object as described, in a heap of the given properties and flags: the record
    /// only. No card memory is behind it yet, so only this crate's tests make one.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn made(device: &ID3D12Device, desc: D3D12_RESOURCE_DESC, heap: D3D12_HEAP_PROPERTIES, heap_flags: D3D12_HEAP_FLAGS) -> ID3D12Resource {
        ID3D12Resource(Object::new(Kind::Resource { device: device.clone(), desc, heap, heap_flags }))
    }

    /// The description the resource was made with.
    pub unsafe fn GetDesc(&self) -> D3D12_RESOURCE_DESC {
        match &self.0.kind {
            Kind::Resource { desc, .. } => *desc,
            _ => unreachable!("an ID3D12Resource is made over a resource object only"),
        }
    }

    /// The properties and flags of the heap the resource lives in, as given at its creation.
    pub unsafe fn GetHeapProperties(&self, pheapproperties: Option<*mut D3D12_HEAP_PROPERTIES>, pheapflags: Option<*mut D3D12_HEAP_FLAGS>) -> Result<()> {
        let Kind::Resource { heap, heap_flags, .. } = &self.0.kind else { unreachable!("an ID3D12Resource is made over a resource object only") };
        unsafe {
            if let Some(p) = pheapproperties.filter(|p| !p.is_null()) {
                *p = *heap;
            }
            if let Some(f) = pheapflags.filter(|f| !f.is_null()) {
                *f = *heap_flags;
            }
        }
        Ok(())
    }

    /// Not yet written over Vulkan: the answer is 0, Direct3D's own answer for a resource with
    /// no GPU address (the address of a buffer on the card is not given yet).
    pub unsafe fn GetGPUVirtualAddress(&self) -> u64 {
        0
    }

    /// Not yet written over Vulkan: nothing is mapped, `ppdata` is left as it was, E_NOTIMPL.
    pub unsafe fn Map(&self, _subresource: u32, _preadrange: Option<*const D3D12_RANGE>, _ppdata: Option<*mut *mut c_void>) -> Result<()> {
        Err(Error::not_yet("ID3D12Resource::Map"))
    }

    /// Not yet written over Vulkan: nothing is done (Map gives no mapping to end).
    pub unsafe fn Unmap(&self, _subresource: u32, _pwrittenrange: Option<*const D3D12_RANGE>) {}
}

impl ID3D12DescriptorHeap {
    /// A descriptor heap object as described: the record only, made by this crate's tests.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn made(device: &ID3D12Device, desc: D3D12_DESCRIPTOR_HEAP_DESC) -> ID3D12DescriptorHeap {
        ID3D12DescriptorHeap(Object::new(Kind::DescriptorHeap { device: device.clone(), desc }))
    }

    /// The description the descriptor heap was made with.
    pub unsafe fn GetDesc(&self) -> D3D12_DESCRIPTOR_HEAP_DESC {
        match &self.0.kind {
            Kind::DescriptorHeap { desc, .. } => *desc,
            _ => unreachable!("an ID3D12DescriptorHeap is made over a descriptor heap object only"),
        }
    }
}

impl ID3D12Fence {
    /// Not yet written over Vulkan: the answer is 0, "nothing has completed", so nothing that
    /// waits on a fence value is released on a guess.
    pub unsafe fn GetCompletedValue(&self) -> u64 {
        0
    }
}

// ---- The tables: what a COM pointer to one of this crate's Direct3D 12 objects points at. ----
//
// The graphics crate calls Direct3D through the objects' tables (`Interface::vtable`) as well
// as through the bindings' methods, so the tables it reads are laid out here in Direct3D's own
// slot order: the device's up to ID3D12Device10, the command list's up to
// ID3D12GraphicsCommandList7, the queue's, the allocator's, the resource's and the fence's.
// Every other Direct3D 12 object has the slots all of them start with (IUnknown, ID3D12Object,
// ID3D12DeviceChild), which is a true beginning of its table and no more.

#[repr(C)]
#[doc(hidden)]
pub struct ID3D12Object_Vtbl {
    pub base__: crate::core::IUnknown_Vtbl,
    pub GetPrivateData: unsafe extern "system" fn(*mut c_void, *const GUID, *mut u32, *mut c_void) -> HRESULT,
    pub SetPrivateData: unsafe extern "system" fn(*mut c_void, *const GUID, u32, *const c_void) -> HRESULT,
    pub SetPrivateDataInterface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut c_void) -> HRESULT,
    pub SetName: unsafe extern "system" fn(*mut c_void, PCWSTR) -> HRESULT,
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12DeviceChild_Vtbl {
    pub base__: ID3D12Object_Vtbl,
    pub GetDevice: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12Pageable_Vtbl {
    pub base__: ID3D12DeviceChild_Vtbl,
}

/// This crate's object at a table slot's `this`.
unsafe fn this_object<'a>(this: *mut c_void) -> &'a Object {
    unsafe { &*(this as *const Object) }
}

/// SetPrivateData's slot: a copy of the `size` bytes at `data` kept under `guid`; a null
/// `data` takes the entry off. Bookkeeping only, and written in full.
unsafe extern "system" fn slot_set_private_data(this: *mut c_void, guid: *const GUID, size: u32, data: *const c_void) -> HRESULT {
    if guid.is_null() {
        return E_INVALIDARG;
    }
    let bytes = (!data.is_null()).then(|| unsafe { std::slice::from_raw_parts(data as *const u8, size as usize) });
    unsafe { this_object(this) }.set_private_bytes(unsafe { *guid }.to_u128(), bytes);
    S_OK
}
/// SetPrivateDataInterface's slot: one more reference to the COM object at `data` kept under
/// `guid`; null takes the entry off. Bookkeeping only, and written in full.
unsafe extern "system" fn slot_set_private_data_interface(this: *mut c_void, guid: *const GUID, data: *mut c_void) -> HRESULT {
    if guid.is_null() {
        return E_INVALIDARG;
    }
    let held = unsafe { IUnknown::from_raw_borrowed(&data) }.cloned();
    unsafe { this_object(this) }.set_private(unsafe { *guid }.to_u128(), held);
    S_OK
}
/// SetName's slot: the name kept as Direct3D keeps it, the text's UTF-16 units with no NUL
/// under WKPDID_D3DDebugObjectNameW; a null name takes it off. Bookkeeping only.
unsafe extern "system" fn slot_set_name(this: *mut c_void, name: PCWSTR) -> HRESULT {
    let bytes = (!name.is_null()).then(|| {
        let mut n = 0;
        while unsafe { *name.0.add(n) } != 0 {
            n += 1;
        }
        unsafe { std::slice::from_raw_parts(name.0 as *const u8, n * 2) }
    });
    unsafe { this_object(this) }.set_private_bytes(crate::object::NAME_KEY, bytes);
    S_OK
}
/// GetDevice's slot: the device the object was made by, through the interface asked, with
/// one more reference (E_NOINTERFACE when a device has not got it). Bookkeeping only.
unsafe extern "system" fn slot_get_device(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    let device = unsafe { this_object(this) }.device().expect("a device child's table is given to device children only");
    unsafe { (device.vtable().base__.base__.QueryInterface)(device.as_raw(), iid, out) }
}
/// GetType's slot of a command list: the type it was made with. Bookkeeping only.
unsafe extern "system" fn slot_list_type(this: *mut c_void) -> D3D12_COMMAND_LIST_TYPE {
    match &unsafe { this_object(this) }.kind {
        Kind::CommandList { list_type, .. } => *list_type,
        _ => unreachable!("a command list's table is given to command lists only"),
    }
}

impl ID3D12Object_Vtbl {
    /// The table as this crate answers it: private data and the name are kept for real.
    pub(crate) const OURS: Self = Self { base__: crate::core::IUnknown_Vtbl::OURS, GetPrivateData: crate::object::get_private_data, SetPrivateData: slot_set_private_data, SetPrivateDataInterface: slot_set_private_data_interface, SetName: slot_set_name };
}
impl ID3D12DeviceChild_Vtbl {
    pub(crate) const OURS: Self = Self { base__: ID3D12Object_Vtbl::OURS, GetDevice: slot_get_device };
}
impl ID3D12Pageable_Vtbl {
    pub(crate) const OURS: Self = Self { base__: ID3D12DeviceChild_Vtbl::OURS };
}

static DEVICE_TABLE: ID3D12Device10_Vtbl = ID3D12Device10_Vtbl::OURS;
static QUEUE_TABLE: ID3D12CommandQueue_Vtbl = ID3D12CommandQueue_Vtbl::OURS;
static ALLOCATOR_TABLE: ID3D12CommandAllocator_Vtbl = ID3D12CommandAllocator_Vtbl::OURS;
static RESOURCE_TABLE: ID3D12Resource_Vtbl = ID3D12Resource_Vtbl::OURS;
static FENCE_TABLE: ID3D12Fence_Vtbl = ID3D12Fence_Vtbl::OURS;
static CHILD_TABLE: ID3D12Pageable_Vtbl = ID3D12Pageable_Vtbl::OURS;
/// The command list's: all of it not yet written over Vulkan but GetType, which is a record.
static LIST_TABLE: ID3D12GraphicsCommandList7_Vtbl = {
    let mut t = ID3D12GraphicsCommandList7_Vtbl::OURS;
    t.base__.base__.base__.base__.base__.base__.base__.base__.GetType = slot_list_type;
    t
};

/// A table read from its first slots: every table above starts with the root's three.
const fn root<T>(table: &'static T) -> &'static crate::core::IUnknown_Vtbl {
    unsafe { &*(table as *const T as *const crate::core::IUnknown_Vtbl) }
}

/// The table an object of a kind is made with.
pub(crate) fn table_of(kind: &Kind) -> &'static crate::core::IUnknown_Vtbl {
    match kind {
        Kind::Device { .. } => root(&DEVICE_TABLE),
        Kind::CommandQueue { .. } => root(&QUEUE_TABLE),
        Kind::CommandAllocator { .. } => root(&ALLOCATOR_TABLE),
        Kind::CommandList { .. } => root(&LIST_TABLE),
        Kind::Resource { .. } => root(&RESOURCE_TABLE),
        Kind::Fence { .. } => root(&FENCE_TABLE),
        Kind::Heap { .. } | Kind::DescriptorHeap { .. } | Kind::RootSignature { .. } | Kind::PipelineState { .. } | Kind::CommandSignature { .. } | Kind::QueryHeap { .. } | Kind::PipelineLibrary { .. } => root(&CHILD_TABLE),
        Kind::Factory | Kind::Adapter | Kind::Output | Kind::SwapChain { .. } | Kind::AudioEndpoints => &crate::object::ROOT_TABLE,
    }
}

/// Every table this crate's objects are made with: how one of them is told from any other
/// COM object in memory (`Object::at`).
pub(crate) fn tables() -> [&'static crate::core::IUnknown_Vtbl; 8] {
    [root(&DEVICE_TABLE), root(&QUEUE_TABLE), root(&ALLOCATOR_TABLE), root(&LIST_TABLE), root(&RESOURCE_TABLE), root(&FENCE_TABLE), root(&CHILD_TABLE), &crate::object::ROOT_TABLE]
}

/// The interfaces written by hand above that objects answer, for QueryInterface through an
/// object's table; with `ANSWERS_MORE`, all of this module's.
pub(crate) const ANSWERS: &[(GUID, fn(&Kind) -> bool)] = &[
    (ID3D12Object::IID, ID3D12Object::answered_by),
    (ID3D12DeviceChild::IID, ID3D12DeviceChild::answered_by),
    (ID3D12Pageable::IID, ID3D12Pageable::answered_by),
    (ID3D12RootSignature::IID, ID3D12RootSignature::answered_by),
    (ID3D12PipelineState::IID, ID3D12PipelineState::answered_by),
    (ID3D12Heap::IID, ID3D12Heap::answered_by),
    (ID3D12Resource::IID, ID3D12Resource::answered_by),
    (ID3D12DescriptorHeap::IID, ID3D12DescriptorHeap::answered_by),
    (ID3D12Fence::IID, ID3D12Fence::answered_by),
    (ID3D12Device::IID, ID3D12Device::answered_by),
    (ID3D12Device1::IID, ID3D12Device1::answered_by),
    (ID3D12Device2::IID, ID3D12Device2::answered_by),
    (ID3D12Device3::IID, ID3D12Device3::answered_by),
];

// ---- What the graphics crate names beyond the above: Direct3D's own definitions, as Microsoft's bindings spell them. ----
//
// Data is Direct3D's own: each structure in full, with its layout, and of each enumeration the
// values the runtime's crates name, with their true numbers. Interfaces carry their true
// identifiers and what they derive from. Every method in this part needs the card and is NOT
// YET WRITTEN OVER VULKAN: it answers E_NOTIMPL naming itself or, where Direct3D's signature
// has no result code, does nothing or answers a zero value (no address, no size, nothing
// completed). The same holds for the slots of the tables (`*_Vtbl::OURS`). What is a record
// and needs no card is written by hand after this part.

newtypes! {
    D3D12_AUTO_BREADCRUMB_OP(i32);
    D3D12_BARRIER_LAYOUT(i32);
    D3D12_BARRIER_TYPE(i32);
    D3D12_COMMAND_LIST_TYPE(i32);
    D3D12_CONSERVATIVE_RASTERIZATION_TIER(i32);
    D3D12_CROSS_NODE_SHARING_TIER(i32);
    D3D12_DRED_ALLOCATION_TYPE(i32);
    D3D12_DRED_ENABLEMENT(i32);
    D3D12_DSV_DIMENSION(i32);
    D3D12_INDIRECT_ARGUMENT_TYPE(i32);
    D3D12_MESH_SHADER_TIER(i32);
    D3D12_PIPELINE_STATE_SUBOBJECT_TYPE(i32);
    D3D12_QUERY_HEAP_TYPE(i32);
    D3D12_QUERY_TYPE(i32);
    D3D12_RAYTRACING_TIER(i32);
    D3D12_RENDER_PASS_TIER(i32);
    D3D12_RESOURCE_BARRIER_TYPE(i32);
    D3D12_RESOURCE_BINDING_TIER(i32);
    D3D12_RESOURCE_HEAP_TIER(i32);
    D3D12_RTV_DIMENSION(i32);
    D3D12_SAMPLER_FEEDBACK_TIER(i32);
    D3D12_SHADING_RATE(i32);
    D3D12_SHADING_RATE_COMBINER(i32);
    D3D12_SRV_DIMENSION(i32);
    D3D12_STATE_OBJECT_TYPE(i32);
    D3D12_STATE_SUBOBJECT_TYPE(i32);
    D3D12_TEXTURE_COPY_TYPE(i32);
    D3D12_TILED_RESOURCES_TIER(i32);
    D3D12_TRI_STATE(i32);
    D3D12_UAV_DIMENSION(i32);
    D3D_SHADER_MODEL(i32);
}
flags! {
    D3D12_BARRIER_ACCESS(i32);
    D3D12_BARRIER_SYNC(i32);
    D3D12_BUFFER_SRV_FLAGS(i32);
    D3D12_BUFFER_UAV_FLAGS(i32);
    D3D12_CLEAR_FLAGS(i32);
    D3D12_COMMAND_QUEUE_FLAGS(i32);
    D3D12_DSV_FLAGS(i32);
    D3D12_EXPORT_FLAGS(i32);
    D3D12_FORMAT_SUPPORT1(i32);
    D3D12_FORMAT_SUPPORT2(i32);
    D3D12_MESSAGE_CALLBACK_FLAGS(i32);
    D3D12_RESOURCE_BARRIER_FLAGS(i32);
    D3D12_SAMPLER_FLAGS(i32);
    D3D12_SHADER_MIN_PRECISION_SUPPORT(i32);
    D3D12_TEXTURE_BARRIER_FLAGS(i32);
}
values! { D3D12_BARRIER_ACCESS:
    D3D12_BARRIER_ACCESS_COMMON = 0,
    D3D12_BARRIER_ACCESS_COPY_DEST = 1024,
    D3D12_BARRIER_ACCESS_COPY_SOURCE = 2048,
    D3D12_BARRIER_ACCESS_DEPTH_STENCIL_READ = 64,
    D3D12_BARRIER_ACCESS_DEPTH_STENCIL_WRITE = 32,
    D3D12_BARRIER_ACCESS_NO_ACCESS = -2147483648,
    D3D12_BARRIER_ACCESS_RENDER_TARGET = 8,
    D3D12_BARRIER_ACCESS_RESOLVE_DEST = 4096,
    D3D12_BARRIER_ACCESS_RESOLVE_SOURCE = 8192,
    D3D12_BARRIER_ACCESS_SHADER_RESOURCE = 128,
    D3D12_BARRIER_ACCESS_SHADING_RATE_SOURCE = 65536,
    D3D12_BARRIER_ACCESS_UNORDERED_ACCESS = 16,
}
values! { D3D12_BARRIER_LAYOUT:
    D3D12_BARRIER_LAYOUT_COMMON = 0,
    D3D12_BARRIER_LAYOUT_COMPUTE_QUEUE_COMMON = 24,
    D3D12_BARRIER_LAYOUT_COMPUTE_QUEUE_COPY_DEST = 29,
    D3D12_BARRIER_LAYOUT_COMPUTE_QUEUE_COPY_SOURCE = 28,
    D3D12_BARRIER_LAYOUT_COMPUTE_QUEUE_GENERIC_READ = 25,
    D3D12_BARRIER_LAYOUT_COMPUTE_QUEUE_SHADER_RESOURCE = 27,
    D3D12_BARRIER_LAYOUT_COMPUTE_QUEUE_UNORDERED_ACCESS = 26,
    D3D12_BARRIER_LAYOUT_COPY_DEST = 8,
    D3D12_BARRIER_LAYOUT_COPY_SOURCE = 7,
    D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_READ = 5,
    D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE = 4,
    D3D12_BARRIER_LAYOUT_DIRECT_QUEUE_COMMON = 18,
    D3D12_BARRIER_LAYOUT_DIRECT_QUEUE_COPY_DEST = 23,
    D3D12_BARRIER_LAYOUT_DIRECT_QUEUE_COPY_SOURCE = 22,
    D3D12_BARRIER_LAYOUT_DIRECT_QUEUE_GENERIC_READ = 19,
    D3D12_BARRIER_LAYOUT_DIRECT_QUEUE_SHADER_RESOURCE = 21,
    D3D12_BARRIER_LAYOUT_DIRECT_QUEUE_UNORDERED_ACCESS = 20,
    D3D12_BARRIER_LAYOUT_GENERIC_READ = 1,
    D3D12_BARRIER_LAYOUT_RENDER_TARGET = 2,
    D3D12_BARRIER_LAYOUT_RESOLVE_DEST = 10,
    D3D12_BARRIER_LAYOUT_RESOLVE_SOURCE = 9,
    D3D12_BARRIER_LAYOUT_SHADER_RESOURCE = 6,
    D3D12_BARRIER_LAYOUT_SHADING_RATE_SOURCE = 11,
    D3D12_BARRIER_LAYOUT_UNDEFINED = -1,
    D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS = 3,
}
values! { D3D12_BARRIER_SYNC:
    D3D12_BARRIER_SYNC_ALL = 1,
    D3D12_BARRIER_SYNC_CLEAR_UNORDERED_ACCESS_VIEW = 32768,
    D3D12_BARRIER_SYNC_COPY = 512,
    D3D12_BARRIER_SYNC_NONE = 0,
}
values! { D3D12_BARRIER_TYPE:
    D3D12_BARRIER_TYPE_GLOBAL = 0,
    D3D12_BARRIER_TYPE_TEXTURE = 1,
}
values! { D3D12_BLEND:
    D3D12_BLEND_ONE = 2,
    D3D12_BLEND_ZERO = 1,
}
values! { D3D12_BLEND_OP:
    D3D12_BLEND_OP_ADD = 1,
}
values! { D3D12_BUFFER_SRV_FLAGS:
    D3D12_BUFFER_SRV_FLAG_NONE = 0,
    D3D12_BUFFER_SRV_FLAG_RAW = 1,
}
values! { D3D12_BUFFER_UAV_FLAGS:
    D3D12_BUFFER_UAV_FLAG_NONE = 0,
    D3D12_BUFFER_UAV_FLAG_RAW = 1,
}
values! { D3D12_CLEAR_FLAGS:
    D3D12_CLEAR_FLAG_DEPTH = 1,
    D3D12_CLEAR_FLAG_STENCIL = 2,
}
values! { D3D12_COMMAND_LIST_TYPE:
    D3D12_COMMAND_LIST_TYPE_COMPUTE = 2,
    D3D12_COMMAND_LIST_TYPE_COPY = 3,
    D3D12_COMMAND_LIST_TYPE_DIRECT = 0,
}
values! { D3D12_COMMAND_QUEUE_FLAGS:
    D3D12_COMMAND_QUEUE_FLAG_NONE = 0,
}
values! { D3D12_COMPARISON_FUNC:
    D3D12_COMPARISON_FUNC_ALWAYS = 8,
    D3D12_COMPARISON_FUNC_NEVER = 1,
}
values! { D3D12_DRED_ENABLEMENT:
    D3D12_DRED_ENABLEMENT_FORCED_ON = 2,
}
values! { D3D12_DSV_DIMENSION:
    D3D12_DSV_DIMENSION_TEXTURE2D = 3,
    D3D12_DSV_DIMENSION_TEXTURE2DARRAY = 4,
}
values! { D3D12_DSV_FLAGS:
    D3D12_DSV_FLAG_NONE = 0,
}
values! { D3D12_FEATURE:
    D3D12_FEATURE_D3D12_OPTIONS = 0,
    D3D12_FEATURE_D3D12_OPTIONS1 = 8,
    D3D12_FEATURE_D3D12_OPTIONS12 = 41,
    D3D12_FEATURE_D3D12_OPTIONS13 = 42,
    D3D12_FEATURE_D3D12_OPTIONS19 = 48,
    D3D12_FEATURE_D3D12_OPTIONS5 = 27,
    D3D12_FEATURE_D3D12_OPTIONS7 = 32,
    D3D12_FEATURE_FORMAT_INFO = 5,
    D3D12_FEATURE_FORMAT_SUPPORT = 3,
    D3D12_FEATURE_ROOT_SIGNATURE = 12,
    D3D12_FEATURE_SHADER_MODEL = 7,
}
values! { D3D12_FILTER:
    D3D12_FILTER_COMPARISON_MIN_MAG_MIP_POINT = 128,
    D3D12_FILTER_MAXIMUM_ANISOTROPIC = 469,
    D3D12_FILTER_MIN_MAG_MIP_LINEAR = 21,
}
values! { D3D12_FORMAT_SUPPORT1:
    D3D12_FORMAT_SUPPORT1_DEPTH_STENCIL = 65536,
    D3D12_FORMAT_SUPPORT1_MULTISAMPLE_RESOLVE = 262144,
    D3D12_FORMAT_SUPPORT1_RENDER_TARGET = 16384,
    D3D12_FORMAT_SUPPORT1_TYPED_UNORDERED_ACCESS_VIEW = 33554432,
}
values! { D3D12_INDIRECT_ARGUMENT_TYPE:
    D3D12_INDIRECT_ARGUMENT_TYPE_DISPATCH = 2,
    D3D12_INDIRECT_ARGUMENT_TYPE_DRAW = 0,
    D3D12_INDIRECT_ARGUMENT_TYPE_DRAW_INDEXED = 1,
}
values! { D3D12_INPUT_CLASSIFICATION:
    D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA = 0,
}
values! { D3D12_LOGIC_OP:
    D3D12_LOGIC_OP_NOOP = 4,
}
values! { D3D12_MESH_SHADER_TIER:
    D3D12_MESH_SHADER_TIER_1 = 10,
}
values! { D3D12_MESSAGE_CALLBACK_FLAGS:
    D3D12_MESSAGE_CALLBACK_FLAG_NONE = 0,
}
values! { D3D12_MESSAGE_SEVERITY:
    D3D12_MESSAGE_SEVERITY_CORRUPTION = 0,
    D3D12_MESSAGE_SEVERITY_WARNING = 2,
}
values! { D3D12_PIPELINE_STATE_SUBOBJECT_TYPE:
    D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_BLEND = 8,
    D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL = 11,
    D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_MS = 25,
    D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RASTERIZER = 10,
    D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_ROOT_SIGNATURE = 0,
}
values! { D3D12_PRIMITIVE_TOPOLOGY_TYPE:
    D3D12_PRIMITIVE_TOPOLOGY_TYPE_POINT = 1,
}
values! { D3D12_QUERY_HEAP_TYPE:
    D3D12_QUERY_HEAP_TYPE_COPY_QUEUE_TIMESTAMP = 5,
    D3D12_QUERY_HEAP_TYPE_OCCLUSION = 0,
    D3D12_QUERY_HEAP_TYPE_TIMESTAMP = 1,
}
values! { D3D12_QUERY_TYPE:
    D3D12_QUERY_TYPE_OCCLUSION = 0,
    D3D12_QUERY_TYPE_TIMESTAMP = 2,
}
values! { D3D12_RAYTRACING_TIER:
    D3D12_RAYTRACING_TIER_1_1 = 11,
}
values! { D3D12_RESOURCE_BARRIER_FLAGS:
    D3D12_RESOURCE_BARRIER_FLAG_BEGIN_ONLY = 1,
    D3D12_RESOURCE_BARRIER_FLAG_NONE = 0,
}
values! { D3D12_RESOURCE_BARRIER_TYPE:
    D3D12_RESOURCE_BARRIER_TYPE_ALIASING = 1,
    D3D12_RESOURCE_BARRIER_TYPE_TRANSITION = 0,
    D3D12_RESOURCE_BARRIER_TYPE_UAV = 2,
}
values! { D3D12_RESOURCE_STATES:
    D3D12_RESOURCE_STATE_COPY_DEST = 1024,
    D3D12_RESOURCE_STATE_COPY_SOURCE = 2048,
    D3D12_RESOURCE_STATE_DEPTH_READ = 32,
    D3D12_RESOURCE_STATE_DEPTH_WRITE = 16,
    D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT = 512,
    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE = 64,
    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE = 128,
    D3D12_RESOURCE_STATE_PRESENT = 0,
    D3D12_RESOURCE_STATE_RENDER_TARGET = 4,
    D3D12_RESOURCE_STATE_RESOLVE_DEST = 4096,
    D3D12_RESOURCE_STATE_RESOLVE_SOURCE = 8192,
    D3D12_RESOURCE_STATE_STREAM_OUT = 256,
    D3D12_RESOURCE_STATE_UNORDERED_ACCESS = 8,
}
values! { D3D12_ROOT_DESCRIPTOR_FLAGS:
    D3D12_ROOT_DESCRIPTOR_FLAG_DATA_STATIC_WHILE_SET_AT_EXECUTE = 4,
    D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE = 2,
    D3D12_ROOT_DESCRIPTOR_FLAG_NONE = 0,
}
values! { D3D12_ROOT_PARAMETER_TYPE:
    D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS = 1,
    D3D12_ROOT_PARAMETER_TYPE_CBV = 2,
    D3D12_ROOT_PARAMETER_TYPE_SRV = 3,
    D3D12_ROOT_PARAMETER_TYPE_UAV = 4,
}
values! { D3D12_ROOT_SIGNATURE_FLAGS:
    D3D12_ROOT_SIGNATURE_FLAG_NONE = 0,
}
values! { D3D12_RTV_DIMENSION:
    D3D12_RTV_DIMENSION_TEXTURE2D = 4,
}
values! { D3D12_SHADER_VISIBILITY:
    D3D12_SHADER_VISIBILITY_AMPLIFICATION = 6,
    D3D12_SHADER_VISIBILITY_DOMAIN = 3,
    D3D12_SHADER_VISIBILITY_GEOMETRY = 4,
    D3D12_SHADER_VISIBILITY_HULL = 2,
    D3D12_SHADER_VISIBILITY_MESH = 7,
    D3D12_SHADER_VISIBILITY_PIXEL = 5,
    D3D12_SHADER_VISIBILITY_VERTEX = 1,
}
values! { D3D12_SRV_DIMENSION:
    D3D12_SRV_DIMENSION_BUFFER = 1,
    D3D12_SRV_DIMENSION_RAYTRACING_ACCELERATION_STRUCTURE = 11,
    D3D12_SRV_DIMENSION_TEXTURE2D = 4,
    D3D12_SRV_DIMENSION_TEXTURE2DARRAY = 5,
}
values! { D3D12_STATE_OBJECT_TYPE:
    D3D12_STATE_OBJECT_TYPE_RAYTRACING_PIPELINE = 3,
}
values! { D3D12_STATE_SUBOBJECT_TYPE:
    D3D12_STATE_SUBOBJECT_TYPE_DXIL_LIBRARY = 5,
    D3D12_STATE_SUBOBJECT_TYPE_HIT_GROUP = 11,
}
values! { D3D12_TEXTURE_ADDRESS_MODE:
    D3D12_TEXTURE_ADDRESS_MODE_WRAP = 1,
}
values! { D3D12_TEXTURE_BARRIER_FLAGS:
    D3D12_TEXTURE_BARRIER_FLAG_DISCARD = 1,
    D3D12_TEXTURE_BARRIER_FLAG_NONE = 0,
}
values! { D3D12_TEXTURE_COPY_TYPE:
    D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT = 1,
    D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX = 0,
}
values! { D3D12_UAV_DIMENSION:
    D3D12_UAV_DIMENSION_BUFFER = 1,
    D3D12_UAV_DIMENSION_TEXTURE2D = 4,
    D3D12_UAV_DIMENSION_TEXTURE2DARRAY = 5,
}
values! { D3D_ROOT_SIGNATURE_VERSION:
    D3D_ROOT_SIGNATURE_VERSION_1 = 1,
    D3D_ROOT_SIGNATURE_VERSION_1_0 = 1,
    D3D_ROOT_SIGNATURE_VERSION_1_2 = 3,
}
values! { D3D_SHADER_MODEL:
    D3D_SHADER_MODEL_6_6 = 102,
    D3D_SHADER_MODEL_6_8 = 104,
}
pub type D3D12MessageFunc = Option<unsafe extern "system" fn(category: D3D12_MESSAGE_CATEGORY, severity: D3D12_MESSAGE_SEVERITY, id: D3D12_MESSAGE_ID, pdescription: crate::core::PCSTR, pcontext: *mut std::ffi::c_void)>;
pub const D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT: u32 = 65536u32;
pub const D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING: u32 = 5768u32;
pub const D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES: u32 = 4294967295u32;
pub const D3D12_TEXTURE_DATA_PITCH_ALIGNMENT: u32 = 256u32;
pub const D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT: u32 = 512u32;
#[repr(C)]
#[derive(Clone, Debug, PartialEq)]
pub struct D3D12_AUTO_BREADCRUMB_NODE1 {
    pub pCommandListDebugNameA: *const u8,
    pub pCommandListDebugNameW: crate::core::PCWSTR,
    pub pCommandQueueDebugNameA: *const u8,
    pub pCommandQueueDebugNameW: crate::core::PCWSTR,
    pub pCommandList: std::mem::ManuallyDrop<Option<ID3D12GraphicsCommandList>>,
    pub pCommandQueue: std::mem::ManuallyDrop<Option<ID3D12CommandQueue>>,
    pub BreadcrumbCount: u32,
    pub pLastBreadcrumbValue: *const u32,
    pub pCommandHistory: *const D3D12_AUTO_BREADCRUMB_OP,
    pub pNext: *const D3D12_AUTO_BREADCRUMB_NODE1,
    pub BreadcrumbContextsCount: u32,
    pub pBreadcrumbContexts: *mut D3D12_DRED_BREADCRUMB_CONTEXT,
}
impl Default for D3D12_AUTO_BREADCRUMB_NODE1 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct D3D12_BARRIER_GROUP {
    pub Type: D3D12_BARRIER_TYPE,
    pub NumBarriers: u32,
    pub Anonymous: D3D12_BARRIER_GROUP_0,
}
impl Default for D3D12_BARRIER_GROUP {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union D3D12_BARRIER_GROUP_0 {
    pub pGlobalBarriers: *const D3D12_GLOBAL_BARRIER,
    pub pTextureBarriers: *const D3D12_TEXTURE_BARRIER,
    pub pBufferBarriers: *const D3D12_BUFFER_BARRIER,
}
impl Default for D3D12_BARRIER_GROUP_0 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_BARRIER_SUBRESOURCE_RANGE {
    pub IndexOrFirstMipLevel: u32,
    pub NumMipLevels: u32,
    pub FirstArraySlice: u32,
    pub NumArraySlices: u32,
    pub FirstPlane: u32,
    pub NumPlanes: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_BOX {
    pub left: u32,
    pub top: u32,
    pub front: u32,
    pub right: u32,
    pub bottom: u32,
    pub back: u32,
}
#[repr(C)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct D3D12_BUFFER_BARRIER {
    pub SyncBefore: D3D12_BARRIER_SYNC,
    pub SyncAfter: D3D12_BARRIER_SYNC,
    pub AccessBefore: D3D12_BARRIER_ACCESS,
    pub AccessAfter: D3D12_BARRIER_ACCESS,
    pub pResource: std::mem::ManuallyDrop<Option<ID3D12Resource>>,
    pub Offset: u64,
    pub Size: u64,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_BUFFER_RTV {
    pub FirstElement: u64,
    pub NumElements: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_BUFFER_SRV {
    pub FirstElement: u64,
    pub NumElements: u32,
    pub StructureByteStride: u32,
    pub Flags: D3D12_BUFFER_SRV_FLAGS,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_BUFFER_UAV {
    pub FirstElement: u64,
    pub NumElements: u32,
    pub StructureByteStride: u32,
    pub CounterOffsetInBytes: u64,
    pub Flags: D3D12_BUFFER_UAV_FLAGS,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_COMMAND_QUEUE_DESC {
    pub Type: D3D12_COMMAND_LIST_TYPE,
    pub Priority: i32,
    pub Flags: D3D12_COMMAND_QUEUE_FLAGS,
    pub NodeMask: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_COMMAND_SIGNATURE_DESC {
    pub ByteStride: u32,
    pub NumArgumentDescs: u32,
    pub pArgumentDescs: *const D3D12_INDIRECT_ARGUMENT_DESC,
    pub NodeMask: u32,
}
impl Default for D3D12_COMMAND_SIGNATURE_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct D3D12_COMPUTE_PIPELINE_STATE_DESC {
    pub pRootSignature: std::mem::ManuallyDrop<Option<ID3D12RootSignature>>,
    pub CS: D3D12_SHADER_BYTECODE,
    pub NodeMask: u32,
    pub CachedPSO: D3D12_CACHED_PIPELINE_STATE,
    pub Flags: D3D12_PIPELINE_STATE_FLAGS,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_CONSTANT_BUFFER_VIEW_DESC {
    pub BufferLocation: u64,
    pub SizeInBytes: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_CPU_DESCRIPTOR_HANDLE {
    pub ptr: usize,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_DEPTH_STENCIL_DESC1 {
    pub DepthEnable: crate::core::BOOL,
    pub DepthWriteMask: D3D12_DEPTH_WRITE_MASK,
    pub DepthFunc: D3D12_COMPARISON_FUNC,
    pub StencilEnable: crate::core::BOOL,
    pub StencilReadMask: u8,
    pub StencilWriteMask: u8,
    pub FrontFace: D3D12_DEPTH_STENCILOP_DESC,
    pub BackFace: D3D12_DEPTH_STENCILOP_DESC,
    pub DepthBoundsTestEnable: crate::core::BOOL,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct D3D12_DEPTH_STENCIL_VIEW_DESC {
    pub Format: super::Dxgi::Common::DXGI_FORMAT,
    pub ViewDimension: D3D12_DSV_DIMENSION,
    pub Flags: D3D12_DSV_FLAGS,
    pub Anonymous: D3D12_DEPTH_STENCIL_VIEW_DESC_0,
}
impl Default for D3D12_DEPTH_STENCIL_VIEW_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union D3D12_DEPTH_STENCIL_VIEW_DESC_0 {
    pub Texture1D: D3D12_TEX1D_DSV,
    pub Texture1DArray: D3D12_TEX1D_ARRAY_DSV,
    pub Texture2D: D3D12_TEX2D_DSV,
    pub Texture2DArray: D3D12_TEX2D_ARRAY_DSV,
    pub Texture2DMS: D3D12_TEX2DMS_DSV,
    pub Texture2DMSArray: D3D12_TEX2DMS_ARRAY_DSV,
}
impl Default for D3D12_DEPTH_STENCIL_VIEW_DESC_0 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_DESCRIPTOR_RANGE {
    pub RangeType: D3D12_DESCRIPTOR_RANGE_TYPE,
    pub NumDescriptors: u32,
    pub BaseShaderRegister: u32,
    pub RegisterSpace: u32,
    pub OffsetInDescriptorsFromTableStart: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_DRED_ALLOCATION_NODE {
    pub ObjectNameA: *const u8,
    pub ObjectNameW: crate::core::PCWSTR,
    pub AllocationType: D3D12_DRED_ALLOCATION_TYPE,
    pub pNext: *const D3D12_DRED_ALLOCATION_NODE,
}
impl Default for D3D12_DRED_ALLOCATION_NODE {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_DRED_AUTO_BREADCRUMBS_OUTPUT1 {
    pub pHeadAutoBreadcrumbNode: *const D3D12_AUTO_BREADCRUMB_NODE1,
}
impl Default for D3D12_DRED_AUTO_BREADCRUMBS_OUTPUT1 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_DRED_BREADCRUMB_CONTEXT {
    pub BreadcrumbIndex: u32,
    pub pContextString: crate::core::PCWSTR,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_DRED_PAGE_FAULT_OUTPUT {
    pub PageFaultVA: u64,
    pub pHeadExistingAllocationNode: *const D3D12_DRED_ALLOCATION_NODE,
    pub pHeadRecentFreedAllocationNode: *const D3D12_DRED_ALLOCATION_NODE,
}
impl Default for D3D12_DRED_PAGE_FAULT_OUTPUT {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_DXIL_LIBRARY_DESC {
    pub DXILLibrary: D3D12_SHADER_BYTECODE,
    pub NumExports: u32,
    pub pExports: *const D3D12_EXPORT_DESC,
}
impl Default for D3D12_DXIL_LIBRARY_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_EXPORT_DESC {
    pub Name: crate::core::PCWSTR,
    pub ExportToRename: crate::core::PCWSTR,
    pub Flags: D3D12_EXPORT_FLAGS,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_FEATURE_DATA_D3D12_OPTIONS {
    pub DoublePrecisionFloatShaderOps: crate::core::BOOL,
    pub OutputMergerLogicOp: crate::core::BOOL,
    pub MinPrecisionSupport: D3D12_SHADER_MIN_PRECISION_SUPPORT,
    pub TiledResourcesTier: D3D12_TILED_RESOURCES_TIER,
    pub ResourceBindingTier: D3D12_RESOURCE_BINDING_TIER,
    pub PSSpecifiedStencilRefSupported: crate::core::BOOL,
    pub TypedUAVLoadAdditionalFormats: crate::core::BOOL,
    pub ROVsSupported: crate::core::BOOL,
    pub ConservativeRasterizationTier: D3D12_CONSERVATIVE_RASTERIZATION_TIER,
    pub MaxGPUVirtualAddressBitsPerResource: u32,
    pub StandardSwizzle64KBSupported: crate::core::BOOL,
    pub CrossNodeSharingTier: D3D12_CROSS_NODE_SHARING_TIER,
    pub CrossAdapterRowMajorTextureSupported: crate::core::BOOL,
    pub VPAndRTArrayIndexFromAnyShaderFeedingRasterizerSupportedWithoutGSEmulation: crate::core::BOOL,
    pub ResourceHeapTier: D3D12_RESOURCE_HEAP_TIER,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_FEATURE_DATA_D3D12_OPTIONS1 {
    pub WaveOps: crate::core::BOOL,
    pub WaveLaneCountMin: u32,
    pub WaveLaneCountMax: u32,
    pub TotalLaneCount: u32,
    pub ExpandedComputeResourceStates: crate::core::BOOL,
    pub Int64ShaderOps: crate::core::BOOL,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_FEATURE_DATA_D3D12_OPTIONS12 {
    pub MSPrimitivesPipelineStatisticIncludesCulledPrimitives: D3D12_TRI_STATE,
    pub EnhancedBarriersSupported: crate::core::BOOL,
    pub RelaxedFormatCastingSupported: crate::core::BOOL,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_FEATURE_DATA_D3D12_OPTIONS13 {
    pub UnrestrictedBufferTextureCopyPitchSupported: crate::core::BOOL,
    pub UnrestrictedVertexElementAlignmentSupported: crate::core::BOOL,
    pub InvertedViewportHeightFlipsYSupported: crate::core::BOOL,
    pub InvertedViewportDepthFlipsZSupported: crate::core::BOOL,
    pub TextureCopyBetweenDimensionsSupported: crate::core::BOOL,
    pub AlphaBlendFactorSupported: crate::core::BOOL,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_FEATURE_DATA_D3D12_OPTIONS19 {
    pub MismatchingOutputDimensionsSupported: crate::core::BOOL,
    pub SupportedSampleCountsWithNoOutputs: u32,
    pub PointSamplingAddressesNeverRoundUp: crate::core::BOOL,
    pub RasterizerDesc2Supported: crate::core::BOOL,
    pub NarrowQuadrilateralLinesSupported: crate::core::BOOL,
    pub AnisoFilterWithPointMipSupported: crate::core::BOOL,
    pub MaxSamplerDescriptorHeapSize: u32,
    pub MaxSamplerDescriptorHeapSizeWithStaticSamplers: u32,
    pub MaxViewDescriptorHeapSize: u32,
    pub ComputeOnlyCustomHeapSupported: crate::core::BOOL,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_FEATURE_DATA_D3D12_OPTIONS5 {
    pub SRVOnlyTiledResourceTier3: crate::core::BOOL,
    pub RenderPassesTier: D3D12_RENDER_PASS_TIER,
    pub RaytracingTier: D3D12_RAYTRACING_TIER,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_FEATURE_DATA_D3D12_OPTIONS7 {
    pub MeshShaderTier: D3D12_MESH_SHADER_TIER,
    pub SamplerFeedbackTier: D3D12_SAMPLER_FEEDBACK_TIER,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_FEATURE_DATA_FORMAT_INFO {
    pub Format: super::Dxgi::Common::DXGI_FORMAT,
    pub PlaneCount: u8,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_FEATURE_DATA_FORMAT_SUPPORT {
    pub Format: super::Dxgi::Common::DXGI_FORMAT,
    pub Support1: D3D12_FORMAT_SUPPORT1,
    pub Support2: D3D12_FORMAT_SUPPORT2,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_FEATURE_DATA_ROOT_SIGNATURE {
    pub HighestVersion: D3D_ROOT_SIGNATURE_VERSION,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_FEATURE_DATA_SHADER_MODEL {
    pub HighestShaderModel: D3D_SHADER_MODEL,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_GLOBAL_BARRIER {
    pub SyncBefore: D3D12_BARRIER_SYNC,
    pub SyncAfter: D3D12_BARRIER_SYNC,
    pub AccessBefore: D3D12_BARRIER_ACCESS,
    pub AccessAfter: D3D12_BARRIER_ACCESS,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_GPU_DESCRIPTOR_HANDLE {
    pub ptr: u64,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_INDEX_BUFFER_VIEW {
    pub BufferLocation: u64,
    pub SizeInBytes: u32,
    pub Format: super::Dxgi::Common::DXGI_FORMAT,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct D3D12_INDIRECT_ARGUMENT_DESC {
    pub Type: D3D12_INDIRECT_ARGUMENT_TYPE,
    pub Anonymous: D3D12_INDIRECT_ARGUMENT_DESC_0,
}
impl Default for D3D12_INDIRECT_ARGUMENT_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union D3D12_INDIRECT_ARGUMENT_DESC_0 {
    pub VertexBuffer: D3D12_INDIRECT_ARGUMENT_DESC_0_0,
    pub Constant: D3D12_INDIRECT_ARGUMENT_DESC_0_1,
    pub ConstantBufferView: D3D12_INDIRECT_ARGUMENT_DESC_0_2,
    pub ShaderResourceView: D3D12_INDIRECT_ARGUMENT_DESC_0_3,
    pub UnorderedAccessView: D3D12_INDIRECT_ARGUMENT_DESC_0_4,
    pub IncrementingConstant: D3D12_INDIRECT_ARGUMENT_DESC_0_5,
}
impl Default for D3D12_INDIRECT_ARGUMENT_DESC_0 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_INDIRECT_ARGUMENT_DESC_0_0 {
    pub Slot: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_INDIRECT_ARGUMENT_DESC_0_1 {
    pub RootParameterIndex: u32,
    pub DestOffsetIn32BitValues: u32,
    pub Num32BitValuesToSet: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_INDIRECT_ARGUMENT_DESC_0_2 {
    pub RootParameterIndex: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_INDIRECT_ARGUMENT_DESC_0_3 {
    pub RootParameterIndex: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_INDIRECT_ARGUMENT_DESC_0_4 {
    pub RootParameterIndex: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_INDIRECT_ARGUMENT_DESC_0_5 {
    pub RootParameterIndex: u32,
    pub DestOffsetIn32BitValues: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_MIP_REGION {
    pub Width: u32,
    pub Height: u32,
    pub Depth: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_PIPELINE_STATE_STREAM_DESC {
    pub SizeInBytes: usize,
    pub pPipelineStateSubobjectStream: *mut std::ffi::c_void,
}
impl Default for D3D12_PIPELINE_STATE_STREAM_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
    pub Offset: u64,
    pub Footprint: D3D12_SUBRESOURCE_FOOTPRINT,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_QUERY_HEAP_DESC {
    pub Type: D3D12_QUERY_HEAP_TYPE,
    pub Count: u32,
    pub NodeMask: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_RAYTRACING_ACCELERATION_STRUCTURE_SRV {
    pub Location: u64,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct D3D12_RENDER_TARGET_VIEW_DESC {
    pub Format: super::Dxgi::Common::DXGI_FORMAT,
    pub ViewDimension: D3D12_RTV_DIMENSION,
    pub Anonymous: D3D12_RENDER_TARGET_VIEW_DESC_0,
}
impl Default for D3D12_RENDER_TARGET_VIEW_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union D3D12_RENDER_TARGET_VIEW_DESC_0 {
    pub Buffer: D3D12_BUFFER_RTV,
    pub Texture1D: D3D12_TEX1D_RTV,
    pub Texture1DArray: D3D12_TEX1D_ARRAY_RTV,
    pub Texture2D: D3D12_TEX2D_RTV,
    pub Texture2DArray: D3D12_TEX2D_ARRAY_RTV,
    pub Texture2DMS: D3D12_TEX2DMS_RTV,
    pub Texture2DMSArray: D3D12_TEX2DMS_ARRAY_RTV,
    pub Texture3D: D3D12_TEX3D_RTV,
}
impl Default for D3D12_RENDER_TARGET_VIEW_DESC_0 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct D3D12_RESOURCE_ALIASING_BARRIER {
    pub pResourceBefore: std::mem::ManuallyDrop<Option<ID3D12Resource>>,
    pub pResourceAfter: std::mem::ManuallyDrop<Option<ID3D12Resource>>,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_RESOURCE_ALLOCATION_INFO1 {
    pub Offset: u64,
    pub Alignment: u64,
    pub SizeInBytes: u64,
}
#[repr(C)]
pub struct D3D12_RESOURCE_BARRIER {
    pub Type: D3D12_RESOURCE_BARRIER_TYPE,
    pub Flags: D3D12_RESOURCE_BARRIER_FLAGS,
    pub Anonymous: D3D12_RESOURCE_BARRIER_0,
}
impl Clone for D3D12_RESOURCE_BARRIER {
    fn clone(&self) -> Self {
        unsafe { std::mem::transmute_copy(self) }
    }
}
impl Default for D3D12_RESOURCE_BARRIER {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
pub union D3D12_RESOURCE_BARRIER_0 {
    pub Transition: std::mem::ManuallyDrop<D3D12_RESOURCE_TRANSITION_BARRIER>,
    pub Aliasing: std::mem::ManuallyDrop<D3D12_RESOURCE_ALIASING_BARRIER>,
    pub UAV: std::mem::ManuallyDrop<D3D12_RESOURCE_UAV_BARRIER>,
}
impl Clone for D3D12_RESOURCE_BARRIER_0 {
    fn clone(&self) -> Self {
        unsafe { std::mem::transmute_copy(self) }
    }
}
impl Default for D3D12_RESOURCE_BARRIER_0 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_RESOURCE_DESC1 {
    pub Dimension: D3D12_RESOURCE_DIMENSION,
    pub Alignment: u64,
    pub Width: u64,
    pub Height: u32,
    pub DepthOrArraySize: u16,
    pub MipLevels: u16,
    pub Format: super::Dxgi::Common::DXGI_FORMAT,
    pub SampleDesc: super::Dxgi::Common::DXGI_SAMPLE_DESC,
    pub Layout: D3D12_TEXTURE_LAYOUT,
    pub Flags: D3D12_RESOURCE_FLAGS,
    pub SamplerFeedbackMipRegion: D3D12_MIP_REGION,
}
#[repr(C)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct D3D12_RESOURCE_TRANSITION_BARRIER {
    pub pResource: std::mem::ManuallyDrop<Option<ID3D12Resource>>,
    pub Subresource: u32,
    pub StateBefore: D3D12_RESOURCE_STATES,
    pub StateAfter: D3D12_RESOURCE_STATES,
}
#[repr(C)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct D3D12_RESOURCE_UAV_BARRIER {
    pub pResource: std::mem::ManuallyDrop<Option<ID3D12Resource>>,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_ROOT_DESCRIPTOR {
    pub ShaderRegister: u32,
    pub RegisterSpace: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_ROOT_DESCRIPTOR_TABLE {
    pub NumDescriptorRanges: u32,
    pub pDescriptorRanges: *const D3D12_DESCRIPTOR_RANGE,
}
impl Default for D3D12_ROOT_DESCRIPTOR_TABLE {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct D3D12_ROOT_PARAMETER {
    pub ParameterType: D3D12_ROOT_PARAMETER_TYPE,
    pub Anonymous: D3D12_ROOT_PARAMETER_0,
    pub ShaderVisibility: D3D12_SHADER_VISIBILITY,
}
impl Default for D3D12_ROOT_PARAMETER {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union D3D12_ROOT_PARAMETER_0 {
    pub DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE,
    pub Constants: D3D12_ROOT_CONSTANTS,
    pub Descriptor: D3D12_ROOT_DESCRIPTOR,
}
impl Default for D3D12_ROOT_PARAMETER_0 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_ROOT_SIGNATURE_DESC {
    pub NumParameters: u32,
    pub pParameters: *const D3D12_ROOT_PARAMETER,
    pub NumStaticSamplers: u32,
    pub pStaticSamplers: *const D3D12_STATIC_SAMPLER_DESC,
    pub Flags: D3D12_ROOT_SIGNATURE_FLAGS,
}
impl Default for D3D12_ROOT_SIGNATURE_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_ROOT_SIGNATURE_DESC2 {
    pub NumParameters: u32,
    pub pParameters: *const D3D12_ROOT_PARAMETER1,
    pub NumStaticSamplers: u32,
    pub pStaticSamplers: *const D3D12_STATIC_SAMPLER_DESC1,
    pub Flags: D3D12_ROOT_SIGNATURE_FLAGS,
}
impl Default for D3D12_ROOT_SIGNATURE_DESC2 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_RT_FORMAT_ARRAY {
    pub RTFormats: [super::Dxgi::Common::DXGI_FORMAT; 8],
    pub NumRenderTargets: u32,
}
impl Default for D3D12_RT_FORMAT_ARRAY {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_SAMPLER_DESC {
    pub Filter: D3D12_FILTER,
    pub AddressU: D3D12_TEXTURE_ADDRESS_MODE,
    pub AddressV: D3D12_TEXTURE_ADDRESS_MODE,
    pub AddressW: D3D12_TEXTURE_ADDRESS_MODE,
    pub MipLODBias: f32,
    pub MaxAnisotropy: u32,
    pub ComparisonFunc: D3D12_COMPARISON_FUNC,
    pub BorderColor: [f32; 4],
    pub MinLOD: f32,
    pub MaxLOD: f32,
}
impl Default for D3D12_SAMPLER_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct D3D12_SHADER_RESOURCE_VIEW_DESC {
    pub Format: super::Dxgi::Common::DXGI_FORMAT,
    pub ViewDimension: D3D12_SRV_DIMENSION,
    pub Shader4ComponentMapping: u32,
    pub Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0,
}
impl Default for D3D12_SHADER_RESOURCE_VIEW_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
    pub Buffer: D3D12_BUFFER_SRV,
    pub Texture1D: D3D12_TEX1D_SRV,
    pub Texture1DArray: D3D12_TEX1D_ARRAY_SRV,
    pub Texture2D: D3D12_TEX2D_SRV,
    pub Texture2DArray: D3D12_TEX2D_ARRAY_SRV,
    pub Texture2DMS: D3D12_TEX2DMS_SRV,
    pub Texture2DMSArray: D3D12_TEX2DMS_ARRAY_SRV,
    pub Texture3D: D3D12_TEX3D_SRV,
    pub TextureCube: D3D12_TEXCUBE_SRV,
    pub TextureCubeArray: D3D12_TEXCUBE_ARRAY_SRV,
    pub RaytracingAccelerationStructure: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_SRV,
}
impl Default for D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_STATE_OBJECT_DESC {
    pub Type: D3D12_STATE_OBJECT_TYPE,
    pub NumSubobjects: u32,
    pub pSubobjects: *const D3D12_STATE_SUBOBJECT,
}
impl Default for D3D12_STATE_OBJECT_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_STATE_SUBOBJECT {
    pub Type: D3D12_STATE_SUBOBJECT_TYPE,
    pub pDesc: *const std::ffi::c_void,
}
impl Default for D3D12_STATE_SUBOBJECT {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_STATIC_SAMPLER_DESC1 {
    pub Filter: D3D12_FILTER,
    pub AddressU: D3D12_TEXTURE_ADDRESS_MODE,
    pub AddressV: D3D12_TEXTURE_ADDRESS_MODE,
    pub AddressW: D3D12_TEXTURE_ADDRESS_MODE,
    pub MipLODBias: f32,
    pub MaxAnisotropy: u32,
    pub ComparisonFunc: D3D12_COMPARISON_FUNC,
    pub BorderColor: D3D12_STATIC_BORDER_COLOR,
    pub MinLOD: f32,
    pub MaxLOD: f32,
    pub ShaderRegister: u32,
    pub RegisterSpace: u32,
    pub ShaderVisibility: D3D12_SHADER_VISIBILITY,
    pub Flags: D3D12_SAMPLER_FLAGS,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_SUBRESOURCE_FOOTPRINT {
    pub Format: super::Dxgi::Common::DXGI_FORMAT,
    pub Width: u32,
    pub Height: u32,
    pub Depth: u32,
    pub RowPitch: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX1D_ARRAY_DSV {
    pub MipSlice: u32,
    pub FirstArraySlice: u32,
    pub ArraySize: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX1D_ARRAY_RTV {
    pub MipSlice: u32,
    pub FirstArraySlice: u32,
    pub ArraySize: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX1D_ARRAY_SRV {
    pub MostDetailedMip: u32,
    pub MipLevels: u32,
    pub FirstArraySlice: u32,
    pub ArraySize: u32,
    pub ResourceMinLODClamp: f32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX1D_ARRAY_UAV {
    pub MipSlice: u32,
    pub FirstArraySlice: u32,
    pub ArraySize: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX1D_DSV {
    pub MipSlice: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX1D_RTV {
    pub MipSlice: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX1D_SRV {
    pub MostDetailedMip: u32,
    pub MipLevels: u32,
    pub ResourceMinLODClamp: f32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX1D_UAV {
    pub MipSlice: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX2DMS_ARRAY_DSV {
    pub FirstArraySlice: u32,
    pub ArraySize: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX2DMS_ARRAY_RTV {
    pub FirstArraySlice: u32,
    pub ArraySize: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX2DMS_ARRAY_SRV {
    pub FirstArraySlice: u32,
    pub ArraySize: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX2DMS_ARRAY_UAV {
    pub FirstArraySlice: u32,
    pub ArraySize: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX2DMS_DSV {
    pub UnusedField_NothingToDefine: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX2DMS_RTV {
    pub UnusedField_NothingToDefine: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX2DMS_SRV {
    pub UnusedField_NothingToDefine: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX2DMS_UAV {
    pub UnusedField_NothingToDefine: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX2D_ARRAY_DSV {
    pub MipSlice: u32,
    pub FirstArraySlice: u32,
    pub ArraySize: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX2D_ARRAY_RTV {
    pub MipSlice: u32,
    pub FirstArraySlice: u32,
    pub ArraySize: u32,
    pub PlaneSlice: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX2D_ARRAY_SRV {
    pub MostDetailedMip: u32,
    pub MipLevels: u32,
    pub FirstArraySlice: u32,
    pub ArraySize: u32,
    pub PlaneSlice: u32,
    pub ResourceMinLODClamp: f32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX2D_ARRAY_UAV {
    pub MipSlice: u32,
    pub FirstArraySlice: u32,
    pub ArraySize: u32,
    pub PlaneSlice: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX2D_DSV {
    pub MipSlice: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX2D_RTV {
    pub MipSlice: u32,
    pub PlaneSlice: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX2D_SRV {
    pub MostDetailedMip: u32,
    pub MipLevels: u32,
    pub PlaneSlice: u32,
    pub ResourceMinLODClamp: f32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX2D_UAV {
    pub MipSlice: u32,
    pub PlaneSlice: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX3D_RTV {
    pub MipSlice: u32,
    pub FirstWSlice: u32,
    pub WSize: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX3D_SRV {
    pub MostDetailedMip: u32,
    pub MipLevels: u32,
    pub ResourceMinLODClamp: f32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEX3D_UAV {
    pub MipSlice: u32,
    pub FirstWSlice: u32,
    pub WSize: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEXCUBE_ARRAY_SRV {
    pub MostDetailedMip: u32,
    pub MipLevels: u32,
    pub First2DArrayFace: u32,
    pub NumCubes: u32,
    pub ResourceMinLODClamp: f32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TEXCUBE_SRV {
    pub MostDetailedMip: u32,
    pub MipLevels: u32,
    pub ResourceMinLODClamp: f32,
}
#[repr(C)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct D3D12_TEXTURE_BARRIER {
    pub SyncBefore: D3D12_BARRIER_SYNC,
    pub SyncAfter: D3D12_BARRIER_SYNC,
    pub AccessBefore: D3D12_BARRIER_ACCESS,
    pub AccessAfter: D3D12_BARRIER_ACCESS,
    pub LayoutBefore: D3D12_BARRIER_LAYOUT,
    pub LayoutAfter: D3D12_BARRIER_LAYOUT,
    pub pResource: std::mem::ManuallyDrop<Option<ID3D12Resource>>,
    pub Subresources: D3D12_BARRIER_SUBRESOURCE_RANGE,
    pub Flags: D3D12_TEXTURE_BARRIER_FLAGS,
}
#[repr(C)]
pub struct D3D12_TEXTURE_COPY_LOCATION {
    pub pResource: std::mem::ManuallyDrop<Option<ID3D12Resource>>,
    pub Type: D3D12_TEXTURE_COPY_TYPE,
    pub Anonymous: D3D12_TEXTURE_COPY_LOCATION_0,
}
impl Clone for D3D12_TEXTURE_COPY_LOCATION {
    fn clone(&self) -> Self {
        unsafe { std::mem::transmute_copy(self) }
    }
}
impl Default for D3D12_TEXTURE_COPY_LOCATION {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union D3D12_TEXTURE_COPY_LOCATION_0 {
    pub PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    pub SubresourceIndex: u32,
}
impl Default for D3D12_TEXTURE_COPY_LOCATION_0 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct D3D12_UNORDERED_ACCESS_VIEW_DESC {
    pub Format: super::Dxgi::Common::DXGI_FORMAT,
    pub ViewDimension: D3D12_UAV_DIMENSION,
    pub Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0,
}
impl Default for D3D12_UNORDERED_ACCESS_VIEW_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
    pub Buffer: D3D12_BUFFER_UAV,
    pub Texture1D: D3D12_TEX1D_UAV,
    pub Texture1DArray: D3D12_TEX1D_ARRAY_UAV,
    pub Texture2D: D3D12_TEX2D_UAV,
    pub Texture2DArray: D3D12_TEX2D_ARRAY_UAV,
    pub Texture2DMS: D3D12_TEX2DMS_UAV,
    pub Texture2DMSArray: D3D12_TEX2DMS_ARRAY_UAV,
    pub Texture3D: D3D12_TEX3D_UAV,
}
impl Default for D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_VERTEX_BUFFER_VIEW {
    pub BufferLocation: u64,
    pub SizeInBytes: u32,
    pub StrideInBytes: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_VIEWPORT {
    pub TopLeftX: f32,
    pub TopLeftY: f32,
    pub Width: f32,
    pub Height: f32,
    pub MinDepth: f32,
    pub MaxDepth: f32,
}

interface!(ID3D12CommandQueue, 0x0ec870a6_5d7e_4c22_8cfc_5baae07616ed, kinds: [CommandQueue], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12Pageable], parent: ID3D12Pageable, vtable: ID3D12CommandQueue_Vtbl);
impl ID3D12CommandQueue {
    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn ExecuteCommandLists(&self, _ppcommandlists: &[Option<ID3D12CommandList>]) {}

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn Signal<P0>(&self, _pfence: P0, _value: u64) -> crate::core::Result<()>
    where
        P0: crate::core::Param<ID3D12Fence>,
    {
        Err(crate::core::Error::not_yet("ID3D12CommandQueue::Signal"))
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn Wait<P0>(&self, _pfence: P0, _value: u64) -> crate::core::Result<()>
    where
        P0: crate::core::Param<ID3D12Fence>,
    {
        Err(crate::core::Error::not_yet("ID3D12CommandQueue::Wait"))
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn GetTimestampFrequency(&self) -> crate::core::Result<u64> {
        Err(crate::core::Error::not_yet("ID3D12CommandQueue::GetTimestampFrequency"))
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn GetClockCalibration(&self, _pgputimestamp: *mut u64, _pcputimestamp: *mut u64) -> crate::core::Result<()> {
        Err(crate::core::Error::not_yet("ID3D12CommandQueue::GetClockCalibration"))
    }
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12CommandQueue_Vtbl {
    pub base__: ID3D12Pageable_Vtbl,
    pub UpdateTileMappings: UnspelledSlot,
    pub CopyTileMappings: UnspelledSlot,
    pub ExecuteCommandLists: unsafe extern "system" fn(*mut std::ffi::c_void, u32, *const *mut std::ffi::c_void),
    pub SetMarker: unsafe extern "system" fn(*mut std::ffi::c_void, u32, *const std::ffi::c_void, u32),
    pub BeginEvent: UnspelledSlot,
    pub EndEvent: UnspelledSlot,
    pub Signal: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, u64) -> crate::core::HRESULT,
    pub Wait: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, u64) -> crate::core::HRESULT,
    pub GetTimestampFrequency: unsafe extern "system" fn(*mut std::ffi::c_void, *mut u64) -> crate::core::HRESULT,
    pub GetClockCalibration: UnspelledSlot,
    pub GetDesc: UnspelledSlot,
}
impl ID3D12CommandQueue_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Pageable_Vtbl::OURS,
        UpdateTileMappings: unspelled!("ID3D12CommandQueue::UpdateTileMappings"),
        CopyTileMappings: unspelled!("ID3D12CommandQueue::CopyTileMappings"),
        ExecuteCommandLists: not_written!((*mut std::ffi::c_void, u32, *const *mut std::ffi::c_void)),
        SetMarker: not_written!((*mut std::ffi::c_void, u32, *const std::ffi::c_void, u32)),
        BeginEvent: unspelled!("ID3D12CommandQueue::BeginEvent"),
        EndEvent: unspelled!("ID3D12CommandQueue::EndEvent"),
        Signal: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void, u64) -> HRESULT),
        Wait: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void, u64) -> HRESULT),
        GetTimestampFrequency: not_written!((*mut std::ffi::c_void, *mut u64) -> HRESULT),
        GetClockCalibration: unspelled!("ID3D12CommandQueue::GetClockCalibration"),
        GetDesc: unspelled!("ID3D12CommandQueue::GetDesc"),
    };
}

interface!(ID3D12CommandAllocator, 0x6102dee4_af59_4b09_b999_b44d73f09b24, kinds: [CommandAllocator], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12Pageable], parent: ID3D12Pageable, vtable: ID3D12CommandAllocator_Vtbl);
impl ID3D12CommandAllocator {
    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn Reset(&self) -> crate::core::Result<()> {
        Err(crate::core::Error::not_yet("ID3D12CommandAllocator::Reset"))
    }
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12CommandAllocator_Vtbl {
    pub base__: ID3D12Pageable_Vtbl,
    pub Reset: unsafe extern "system" fn(*mut std::ffi::c_void) -> crate::core::HRESULT,
}
impl ID3D12CommandAllocator_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Pageable_Vtbl::OURS,
        Reset: not_written!((*mut std::ffi::c_void) -> HRESULT),
    };
}

#[repr(C)]
#[doc(hidden)]
pub struct ID3D12Resource_Vtbl {
    pub base__: ID3D12Pageable_Vtbl,
    pub Map: unsafe extern "system" fn(*mut std::ffi::c_void, u32, *const D3D12_RANGE, *mut *mut std::ffi::c_void) -> crate::core::HRESULT,
    pub Unmap: unsafe extern "system" fn(*mut std::ffi::c_void, u32, *const D3D12_RANGE),
    pub GetDesc: UnspelledSlot,
    pub GetGPUVirtualAddress: unsafe extern "system" fn(*mut std::ffi::c_void) -> u64,
    pub WriteToSubresource: UnspelledSlot,
    pub ReadFromSubresource: UnspelledSlot,
    pub GetHeapProperties: UnspelledSlot,
}
impl ID3D12Resource_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Pageable_Vtbl::OURS,
        Map: not_written!((*mut std::ffi::c_void, u32, *const D3D12_RANGE, *mut *mut std::ffi::c_void) -> HRESULT),
        Unmap: not_written!((*mut std::ffi::c_void, u32, *const D3D12_RANGE)),
        GetDesc: unspelled!("ID3D12Resource::GetDesc"),
        GetGPUVirtualAddress: not_written!((*mut std::ffi::c_void) -> u64),
        WriteToSubresource: unspelled!("ID3D12Resource::WriteToSubresource"),
        ReadFromSubresource: unspelled!("ID3D12Resource::ReadFromSubresource"),
        GetHeapProperties: unspelled!("ID3D12Resource::GetHeapProperties"),
    };
}

impl ID3D12Fence {
    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn SetEventOnCompletion(&self, _value: u64, _hevent: super::super::Foundation::HANDLE) -> crate::core::Result<()> {
        Err(crate::core::Error::not_yet("ID3D12Fence::SetEventOnCompletion"))
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn Signal(&self, _value: u64) -> crate::core::Result<()> {
        Err(crate::core::Error::not_yet("ID3D12Fence::Signal"))
    }
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12Fence_Vtbl {
    pub base__: ID3D12Pageable_Vtbl,
    pub GetCompletedValue: unsafe extern "system" fn(*mut std::ffi::c_void) -> u64,
    pub SetEventOnCompletion: UnspelledSlot,
    pub Signal: unsafe extern "system" fn(*mut std::ffi::c_void, u64) -> crate::core::HRESULT,
}
impl ID3D12Fence_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Pageable_Vtbl::OURS,
        GetCompletedValue: not_written!((*mut std::ffi::c_void) -> u64),
        SetEventOnCompletion: unspelled!("ID3D12Fence::SetEventOnCompletion"),
        Signal: not_written!((*mut std::ffi::c_void, u64) -> HRESULT),
    };
}

interface!(ID3D12CommandList, 0x7116d91c_e7e4_47ce_b8c6_ec8168f437e5, kinds: [CommandList], bases: [ID3D12Object, ID3D12DeviceChild], parent: ID3D12DeviceChild, vtable: ID3D12CommandList_Vtbl);
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12CommandList_Vtbl {
    pub base__: ID3D12DeviceChild_Vtbl,
    pub GetType: unsafe extern "system" fn(*mut std::ffi::c_void) -> D3D12_COMMAND_LIST_TYPE,
}
impl ID3D12CommandList_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12DeviceChild_Vtbl::OURS,
        GetType: not_written!((*mut std::ffi::c_void) -> D3D12_COMMAND_LIST_TYPE),
    };
}

interface!(ID3D12GraphicsCommandList, 0x5b160d0f_ac1b_4185_8ba8_b3ae42a5a455, kinds: [CommandList], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12CommandList], parent: ID3D12CommandList, vtable: ID3D12GraphicsCommandList_Vtbl);
impl ID3D12GraphicsCommandList {
    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn Close(&self) -> crate::core::Result<()> {
        Err(crate::core::Error::not_yet("ID3D12GraphicsCommandList::Close"))
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn Reset<P0, P1>(&self, _pallocator: P0, _pinitialstate: P1) -> crate::core::Result<()>
    where
        P0: crate::core::Param<ID3D12CommandAllocator>,
        P1: crate::core::Param<ID3D12PipelineState>,
    {
        Err(crate::core::Error::not_yet("ID3D12GraphicsCommandList::Reset"))
    }

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn ResourceBarrier(&self, _pbarriers: &[D3D12_RESOURCE_BARRIER]) {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn CopyTextureRegion(&self, _pdst: *const D3D12_TEXTURE_COPY_LOCATION, _dstx: u32, _dsty: u32, _dstz: u32, _psrc: *const D3D12_TEXTURE_COPY_LOCATION, _psrcbox: Option<*const D3D12_BOX>) {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn ClearRenderTargetView(&self, _rendertargetview: D3D12_CPU_DESCRIPTOR_HANDLE, _colorrgba: &[f32; 4], _prects: Option<&[super::super::Foundation::RECT]>) {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn EndQuery<P0>(&self, _pqueryheap: P0, _type: D3D12_QUERY_TYPE, _index: u32)
    where
        P0: crate::core::Param<ID3D12QueryHeap>,
    {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn ResolveQueryData<P0, P4>(&self, _pqueryheap: P0, _type: D3D12_QUERY_TYPE, _startindex: u32, _numqueries: u32, _pdestinationbuffer: P4, _aligneddestinationbufferoffset: u64)
    where
        P0: crate::core::Param<ID3D12QueryHeap>,
        P4: crate::core::Param<ID3D12Resource>,
    {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn CopyResource<P0, P1>(&self, _pdstresource: P0, _psrcresource: P1)
    where
        P0: crate::core::Param<ID3D12Resource>,
        P1: crate::core::Param<ID3D12Resource>,
    {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn CopyBufferRegion<P0, P2>(&self, _pdstbuffer: P0, _dstoffset: u64, _psrcbuffer: P2, _srcoffset: u64, _numbytes: u64)
    where
        P0: crate::core::Param<ID3D12Resource>,
        P2: crate::core::Param<ID3D12Resource>,
    {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn SetGraphicsRootSignature<P0>(&self, _prootsignature: P0)
    where
        P0: crate::core::Param<ID3D12RootSignature>,
    {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn SetPipelineState<P0>(&self, _ppipelinestate: P0)
    where
        P0: crate::core::Param<ID3D12PipelineState>,
    {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn RSSetViewports(&self, _pviewports: &[D3D12_VIEWPORT]) {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn RSSetScissorRects(&self, _prects: &[super::super::Foundation::RECT]) {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn IASetPrimitiveTopology(&self, _primitivetopology: super::Direct3D::D3D_PRIMITIVE_TOPOLOGY) {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn SetGraphicsRootUnorderedAccessView(&self, _rootparameterindex: u32, _bufferlocation: u64) {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn ExecuteIndirect<P0, P2, P4>(&self, _pcommandsignature: P0, _maxcommandcount: u32, _pargumentbuffer: P2, _argumentbufferoffset: u64, _pcountbuffer: P4, _countbufferoffset: u64)
    where
        P0: crate::core::Param<ID3D12CommandSignature>,
        P2: crate::core::Param<ID3D12Resource>,
        P4: crate::core::Param<ID3D12Resource>,
    {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn IASetIndexBuffer(&self, _pview: Option<*const D3D12_INDEX_BUFFER_VIEW>) {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn SetComputeRootSignature<P0>(&self, _prootsignature: P0)
    where
        P0: crate::core::Param<ID3D12RootSignature>,
    {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn SetComputeRootUnorderedAccessView(&self, _rootparameterindex: u32, _bufferlocation: u64) {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn DrawInstanced(&self, _vertexcountperinstance: u32, _instancecount: u32, _startvertexlocation: u32, _startinstancelocation: u32) {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn DrawIndexedInstanced(&self, _indexcountperinstance: u32, _instancecount: u32, _startindexlocation: u32, _basevertexlocation: i32, _startinstancelocation: u32) {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn Dispatch(&self, _threadgroupcountx: u32, _threadgroupcounty: u32, _threadgroupcountz: u32) {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn ClearDepthStencilView(&self, _depthstencilview: D3D12_CPU_DESCRIPTOR_HANDLE, _clearflags: D3D12_CLEAR_FLAGS, _depth: f32, _stencil: u8, _prects: Option<&[super::super::Foundation::RECT]>) {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn SetDescriptorHeaps(&self, _ppdescriptorheaps: &[Option<ID3D12DescriptorHeap>]) {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn ClearUnorderedAccessViewUint<P2>(&self, _viewgpuhandleincurrentheap: D3D12_GPU_DESCRIPTOR_HANDLE, _viewcpuhandle: D3D12_CPU_DESCRIPTOR_HANDLE, _presource: P2, _values: &[u32; 4], _prects: &[super::super::Foundation::RECT])
    where
        P2: crate::core::Param<ID3D12Resource>,
    {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn SetComputeRoot32BitConstants(&self, _rootparameterindex: u32, _num32bitvaluestoset: u32, _psrcdata: *const std::ffi::c_void, _destoffsetin32bitvalues: u32) {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn SetComputeRoot32BitConstant(&self, _rootparameterindex: u32, _srcdata: u32, _destoffsetin32bitvalues: u32) {}
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12GraphicsCommandList_Vtbl {
    pub base__: ID3D12CommandList_Vtbl,
    pub Close: unsafe extern "system" fn(*mut std::ffi::c_void) -> crate::core::HRESULT,
    pub Reset: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, *mut std::ffi::c_void) -> crate::core::HRESULT,
    pub ClearState: UnspelledSlot,
    pub DrawInstanced: unsafe extern "system" fn(*mut std::ffi::c_void, u32, u32, u32, u32),
    pub DrawIndexedInstanced: unsafe extern "system" fn(*mut std::ffi::c_void, u32, u32, u32, i32, u32),
    pub Dispatch: unsafe extern "system" fn(*mut std::ffi::c_void, u32, u32, u32),
    pub CopyBufferRegion: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, u64, *mut std::ffi::c_void, u64, u64),
    pub CopyTextureRegion: unsafe extern "system" fn(*mut std::ffi::c_void, *const D3D12_TEXTURE_COPY_LOCATION, u32, u32, u32, *const D3D12_TEXTURE_COPY_LOCATION, *const D3D12_BOX),
    pub CopyResource: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, *mut std::ffi::c_void),
    pub CopyTiles: UnspelledSlot,
    pub ResolveSubresource: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, u32, *mut std::ffi::c_void, u32, super::Dxgi::Common::DXGI_FORMAT),
    pub IASetPrimitiveTopology: unsafe extern "system" fn(*mut std::ffi::c_void, super::Direct3D::D3D_PRIMITIVE_TOPOLOGY),
    pub RSSetViewports: unsafe extern "system" fn(*mut std::ffi::c_void, u32, *const D3D12_VIEWPORT),
    pub RSSetScissorRects: unsafe extern "system" fn(*mut std::ffi::c_void, u32, *const super::super::Foundation::RECT),
    pub OMSetBlendFactor: unsafe extern "system" fn(*mut std::ffi::c_void, *const f32),
    pub OMSetStencilRef: unsafe extern "system" fn(*mut std::ffi::c_void, u32),
    pub SetPipelineState: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void),
    pub ResourceBarrier: unsafe extern "system" fn(*mut std::ffi::c_void, u32, *const D3D12_RESOURCE_BARRIER),
    pub ExecuteBundle: UnspelledSlot,
    pub SetDescriptorHeaps: unsafe extern "system" fn(*mut std::ffi::c_void, u32, *const *mut std::ffi::c_void),
    pub SetComputeRootSignature: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void),
    pub SetGraphicsRootSignature: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void),
    pub SetComputeRootDescriptorTable: unsafe extern "system" fn(*mut std::ffi::c_void, u32, D3D12_GPU_DESCRIPTOR_HANDLE),
    pub SetGraphicsRootDescriptorTable: unsafe extern "system" fn(*mut std::ffi::c_void, u32, D3D12_GPU_DESCRIPTOR_HANDLE),
    pub SetComputeRoot32BitConstant: unsafe extern "system" fn(*mut std::ffi::c_void, u32, u32, u32),
    pub SetGraphicsRoot32BitConstant: unsafe extern "system" fn(*mut std::ffi::c_void, u32, u32, u32),
    pub SetComputeRoot32BitConstants: unsafe extern "system" fn(*mut std::ffi::c_void, u32, u32, *const std::ffi::c_void, u32),
    pub SetGraphicsRoot32BitConstants: unsafe extern "system" fn(*mut std::ffi::c_void, u32, u32, *const std::ffi::c_void, u32),
    pub SetComputeRootConstantBufferView: unsafe extern "system" fn(*mut std::ffi::c_void, u32, u64),
    pub SetGraphicsRootConstantBufferView: unsafe extern "system" fn(*mut std::ffi::c_void, u32, u64),
    pub SetComputeRootShaderResourceView: unsafe extern "system" fn(*mut std::ffi::c_void, u32, u64),
    pub SetGraphicsRootShaderResourceView: unsafe extern "system" fn(*mut std::ffi::c_void, u32, u64),
    pub SetComputeRootUnorderedAccessView: unsafe extern "system" fn(*mut std::ffi::c_void, u32, u64),
    pub SetGraphicsRootUnorderedAccessView: unsafe extern "system" fn(*mut std::ffi::c_void, u32, u64),
    pub IASetIndexBuffer: unsafe extern "system" fn(*mut std::ffi::c_void, *const D3D12_INDEX_BUFFER_VIEW),
    pub IASetVertexBuffers: unsafe extern "system" fn(*mut std::ffi::c_void, u32, u32, *const D3D12_VERTEX_BUFFER_VIEW),
    pub SOSetTargets: UnspelledSlot,
    pub OMSetRenderTargets: unsafe extern "system" fn(*mut std::ffi::c_void, u32, *const D3D12_CPU_DESCRIPTOR_HANDLE, crate::core::BOOL, *const D3D12_CPU_DESCRIPTOR_HANDLE),
    pub ClearDepthStencilView: unsafe extern "system" fn(*mut std::ffi::c_void, D3D12_CPU_DESCRIPTOR_HANDLE, D3D12_CLEAR_FLAGS, f32, u8, u32, *const super::super::Foundation::RECT),
    pub ClearRenderTargetView: unsafe extern "system" fn(*mut std::ffi::c_void, D3D12_CPU_DESCRIPTOR_HANDLE, *const f32, u32, *const super::super::Foundation::RECT),
    pub ClearUnorderedAccessViewUint: UnspelledSlot,
    pub ClearUnorderedAccessViewFloat: UnspelledSlot,
    pub DiscardResource: UnspelledSlot,
    pub BeginQuery: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, D3D12_QUERY_TYPE, u32),
    pub EndQuery: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, D3D12_QUERY_TYPE, u32),
    pub ResolveQueryData: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, D3D12_QUERY_TYPE, u32, u32, *mut std::ffi::c_void, u64),
    pub SetPredication: UnspelledSlot,
    pub SetMarker: unsafe extern "system" fn(*mut std::ffi::c_void, u32, *const std::ffi::c_void, u32),
    pub BeginEvent: UnspelledSlot,
    pub EndEvent: UnspelledSlot,
    pub ExecuteIndirect: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, u32, *mut std::ffi::c_void, u64, *mut std::ffi::c_void, u64),
}
impl ID3D12GraphicsCommandList_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12CommandList_Vtbl::OURS,
        Close: not_written!((*mut std::ffi::c_void) -> HRESULT),
        Reset: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void, *mut std::ffi::c_void) -> HRESULT),
        ClearState: unspelled!("ID3D12GraphicsCommandList::ClearState"),
        DrawInstanced: not_written!((*mut std::ffi::c_void, u32, u32, u32, u32)),
        DrawIndexedInstanced: not_written!((*mut std::ffi::c_void, u32, u32, u32, i32, u32)),
        Dispatch: not_written!((*mut std::ffi::c_void, u32, u32, u32)),
        CopyBufferRegion: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void, u64, *mut std::ffi::c_void, u64, u64)),
        CopyTextureRegion: not_written!((*mut std::ffi::c_void, *const D3D12_TEXTURE_COPY_LOCATION, u32, u32, u32, *const D3D12_TEXTURE_COPY_LOCATION, *const D3D12_BOX)),
        CopyResource: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void, *mut std::ffi::c_void)),
        CopyTiles: unspelled!("ID3D12GraphicsCommandList::CopyTiles"),
        ResolveSubresource: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void, u32, *mut std::ffi::c_void, u32, super::Dxgi::Common::DXGI_FORMAT)),
        IASetPrimitiveTopology: not_written!((*mut std::ffi::c_void, super::Direct3D::D3D_PRIMITIVE_TOPOLOGY)),
        RSSetViewports: not_written!((*mut std::ffi::c_void, u32, *const D3D12_VIEWPORT)),
        RSSetScissorRects: not_written!((*mut std::ffi::c_void, u32, *const super::super::Foundation::RECT)),
        OMSetBlendFactor: not_written!((*mut std::ffi::c_void, *const f32)),
        OMSetStencilRef: not_written!((*mut std::ffi::c_void, u32)),
        SetPipelineState: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void)),
        ResourceBarrier: not_written!((*mut std::ffi::c_void, u32, *const D3D12_RESOURCE_BARRIER)),
        ExecuteBundle: unspelled!("ID3D12GraphicsCommandList::ExecuteBundle"),
        SetDescriptorHeaps: not_written!((*mut std::ffi::c_void, u32, *const *mut std::ffi::c_void)),
        SetComputeRootSignature: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void)),
        SetGraphicsRootSignature: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void)),
        SetComputeRootDescriptorTable: not_written!((*mut std::ffi::c_void, u32, D3D12_GPU_DESCRIPTOR_HANDLE)),
        SetGraphicsRootDescriptorTable: not_written!((*mut std::ffi::c_void, u32, D3D12_GPU_DESCRIPTOR_HANDLE)),
        SetComputeRoot32BitConstant: not_written!((*mut std::ffi::c_void, u32, u32, u32)),
        SetGraphicsRoot32BitConstant: not_written!((*mut std::ffi::c_void, u32, u32, u32)),
        SetComputeRoot32BitConstants: not_written!((*mut std::ffi::c_void, u32, u32, *const std::ffi::c_void, u32)),
        SetGraphicsRoot32BitConstants: not_written!((*mut std::ffi::c_void, u32, u32, *const std::ffi::c_void, u32)),
        SetComputeRootConstantBufferView: not_written!((*mut std::ffi::c_void, u32, u64)),
        SetGraphicsRootConstantBufferView: not_written!((*mut std::ffi::c_void, u32, u64)),
        SetComputeRootShaderResourceView: not_written!((*mut std::ffi::c_void, u32, u64)),
        SetGraphicsRootShaderResourceView: not_written!((*mut std::ffi::c_void, u32, u64)),
        SetComputeRootUnorderedAccessView: not_written!((*mut std::ffi::c_void, u32, u64)),
        SetGraphicsRootUnorderedAccessView: not_written!((*mut std::ffi::c_void, u32, u64)),
        IASetIndexBuffer: not_written!((*mut std::ffi::c_void, *const D3D12_INDEX_BUFFER_VIEW)),
        IASetVertexBuffers: not_written!((*mut std::ffi::c_void, u32, u32, *const D3D12_VERTEX_BUFFER_VIEW)),
        SOSetTargets: unspelled!("ID3D12GraphicsCommandList::SOSetTargets"),
        OMSetRenderTargets: not_written!((*mut std::ffi::c_void, u32, *const D3D12_CPU_DESCRIPTOR_HANDLE, crate::core::BOOL, *const D3D12_CPU_DESCRIPTOR_HANDLE)),
        ClearDepthStencilView: not_written!((*mut std::ffi::c_void, D3D12_CPU_DESCRIPTOR_HANDLE, D3D12_CLEAR_FLAGS, f32, u8, u32, *const super::super::Foundation::RECT)),
        ClearRenderTargetView: not_written!((*mut std::ffi::c_void, D3D12_CPU_DESCRIPTOR_HANDLE, *const f32, u32, *const super::super::Foundation::RECT)),
        ClearUnorderedAccessViewUint: unspelled!("ID3D12GraphicsCommandList::ClearUnorderedAccessViewUint"),
        ClearUnorderedAccessViewFloat: unspelled!("ID3D12GraphicsCommandList::ClearUnorderedAccessViewFloat"),
        DiscardResource: unspelled!("ID3D12GraphicsCommandList::DiscardResource"),
        BeginQuery: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void, D3D12_QUERY_TYPE, u32)),
        EndQuery: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void, D3D12_QUERY_TYPE, u32)),
        ResolveQueryData: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void, D3D12_QUERY_TYPE, u32, u32, *mut std::ffi::c_void, u64)),
        SetPredication: unspelled!("ID3D12GraphicsCommandList::SetPredication"),
        SetMarker: not_written!((*mut std::ffi::c_void, u32, *const std::ffi::c_void, u32)),
        BeginEvent: unspelled!("ID3D12GraphicsCommandList::BeginEvent"),
        EndEvent: unspelled!("ID3D12GraphicsCommandList::EndEvent"),
        ExecuteIndirect: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void, u32, *mut std::ffi::c_void, u64, *mut std::ffi::c_void, u64)),
    };
}

interface!(ID3D12GraphicsCommandList1, 0x553103fb_1fe7_4557_bb38_946d7d0e7ca7, kinds: [CommandList], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12CommandList, ID3D12GraphicsCommandList], parent: ID3D12GraphicsCommandList, vtable: ID3D12GraphicsCommandList1_Vtbl);
impl ID3D12GraphicsCommandList1 {
    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn OMSetDepthBounds(&self, _min: f32, _max: f32) {}
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12GraphicsCommandList1_Vtbl {
    pub base__: ID3D12GraphicsCommandList_Vtbl,
    pub AtomicCopyBufferUINT: UnspelledSlot,
    pub AtomicCopyBufferUINT64: UnspelledSlot,
    pub OMSetDepthBounds: UnspelledSlot,
    pub SetSamplePositions: UnspelledSlot,
    pub ResolveSubresourceRegion: UnspelledSlot,
    pub SetViewInstanceMask: UnspelledSlot,
}
impl ID3D12GraphicsCommandList1_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12GraphicsCommandList_Vtbl::OURS,
        AtomicCopyBufferUINT: unspelled!("ID3D12GraphicsCommandList1::AtomicCopyBufferUINT"),
        AtomicCopyBufferUINT64: unspelled!("ID3D12GraphicsCommandList1::AtomicCopyBufferUINT64"),
        OMSetDepthBounds: unspelled!("ID3D12GraphicsCommandList1::OMSetDepthBounds"),
        SetSamplePositions: unspelled!("ID3D12GraphicsCommandList1::SetSamplePositions"),
        ResolveSubresourceRegion: unspelled!("ID3D12GraphicsCommandList1::ResolveSubresourceRegion"),
        SetViewInstanceMask: unspelled!("ID3D12GraphicsCommandList1::SetViewInstanceMask"),
    };
}

interface!(ID3D12GraphicsCommandList2, 0x38c3e585_ff17_412c_9150_4fc6f9d72a28, kinds: [CommandList], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12CommandList, ID3D12GraphicsCommandList, ID3D12GraphicsCommandList1], parent: ID3D12GraphicsCommandList1, vtable: ID3D12GraphicsCommandList2_Vtbl);
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12GraphicsCommandList2_Vtbl {
    pub base__: ID3D12GraphicsCommandList1_Vtbl,
    pub WriteBufferImmediate: UnspelledSlot,
}
impl ID3D12GraphicsCommandList2_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12GraphicsCommandList1_Vtbl::OURS,
        WriteBufferImmediate: unspelled!("ID3D12GraphicsCommandList2::WriteBufferImmediate"),
    };
}

interface!(ID3D12GraphicsCommandList3, 0x6fda83a7_b84c_4e38_9ac8_c7bd22016b3d, kinds: [CommandList], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12CommandList, ID3D12GraphicsCommandList, ID3D12GraphicsCommandList1, ID3D12GraphicsCommandList2], parent: ID3D12GraphicsCommandList2, vtable: ID3D12GraphicsCommandList3_Vtbl);
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12GraphicsCommandList3_Vtbl {
    pub base__: ID3D12GraphicsCommandList2_Vtbl,
    pub SetProtectedResourceSession: UnspelledSlot,
}
impl ID3D12GraphicsCommandList3_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12GraphicsCommandList2_Vtbl::OURS,
        SetProtectedResourceSession: unspelled!("ID3D12GraphicsCommandList3::SetProtectedResourceSession"),
    };
}

interface!(ID3D12GraphicsCommandList4, 0x8754318e_d3a9_4541_98cf_645b50dc4874, kinds: [CommandList], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12CommandList, ID3D12GraphicsCommandList, ID3D12GraphicsCommandList1, ID3D12GraphicsCommandList2, ID3D12GraphicsCommandList3], parent: ID3D12GraphicsCommandList3, vtable: ID3D12GraphicsCommandList4_Vtbl);
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12GraphicsCommandList4_Vtbl {
    pub base__: ID3D12GraphicsCommandList3_Vtbl,
    pub BeginRenderPass: UnspelledSlot,
    pub EndRenderPass: UnspelledSlot,
    pub InitializeMetaCommand: UnspelledSlot,
    pub ExecuteMetaCommand: UnspelledSlot,
    pub BuildRaytracingAccelerationStructure: UnspelledSlot,
    pub EmitRaytracingAccelerationStructurePostbuildInfo: UnspelledSlot,
    pub CopyRaytracingAccelerationStructure: UnspelledSlot,
    pub SetPipelineState1: UnspelledSlot,
    pub DispatchRays: UnspelledSlot,
}
impl ID3D12GraphicsCommandList4_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12GraphicsCommandList3_Vtbl::OURS,
        BeginRenderPass: unspelled!("ID3D12GraphicsCommandList4::BeginRenderPass"),
        EndRenderPass: unspelled!("ID3D12GraphicsCommandList4::EndRenderPass"),
        InitializeMetaCommand: unspelled!("ID3D12GraphicsCommandList4::InitializeMetaCommand"),
        ExecuteMetaCommand: unspelled!("ID3D12GraphicsCommandList4::ExecuteMetaCommand"),
        BuildRaytracingAccelerationStructure: unspelled!("ID3D12GraphicsCommandList4::BuildRaytracingAccelerationStructure"),
        EmitRaytracingAccelerationStructurePostbuildInfo: unspelled!("ID3D12GraphicsCommandList4::EmitRaytracingAccelerationStructurePostbuildInfo"),
        CopyRaytracingAccelerationStructure: unspelled!("ID3D12GraphicsCommandList4::CopyRaytracingAccelerationStructure"),
        SetPipelineState1: unspelled!("ID3D12GraphicsCommandList4::SetPipelineState1"),
        DispatchRays: unspelled!("ID3D12GraphicsCommandList4::DispatchRays"),
    };
}

interface!(ID3D12GraphicsCommandList5, 0x55050859_4024_474c_87f5_6472eaee44ea, kinds: [CommandList], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12CommandList, ID3D12GraphicsCommandList, ID3D12GraphicsCommandList1, ID3D12GraphicsCommandList2, ID3D12GraphicsCommandList3, ID3D12GraphicsCommandList4], parent: ID3D12GraphicsCommandList4, vtable: ID3D12GraphicsCommandList5_Vtbl);
impl ID3D12GraphicsCommandList5 {
    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn RSSetShadingRate(&self, _baseshadingrate: D3D12_SHADING_RATE, _combiners: Option<*const D3D12_SHADING_RATE_COMBINER>) {}
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12GraphicsCommandList5_Vtbl {
    pub base__: ID3D12GraphicsCommandList4_Vtbl,
    pub RSSetShadingRate: UnspelledSlot,
    pub RSSetShadingRateImage: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void),
}
impl ID3D12GraphicsCommandList5_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12GraphicsCommandList4_Vtbl::OURS,
        RSSetShadingRate: unspelled!("ID3D12GraphicsCommandList5::RSSetShadingRate"),
        RSSetShadingRateImage: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void)),
    };
}

interface!(ID3D12GraphicsCommandList6, 0xc3827890_e548_4cfa_96cf_5689a9370f80, kinds: [CommandList], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12CommandList, ID3D12GraphicsCommandList, ID3D12GraphicsCommandList1, ID3D12GraphicsCommandList2, ID3D12GraphicsCommandList3, ID3D12GraphicsCommandList4, ID3D12GraphicsCommandList5], parent: ID3D12GraphicsCommandList5, vtable: ID3D12GraphicsCommandList6_Vtbl);
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12GraphicsCommandList6_Vtbl {
    pub base__: ID3D12GraphicsCommandList5_Vtbl,
    pub DispatchMesh: unsafe extern "system" fn(*mut std::ffi::c_void, u32, u32, u32),
}
impl ID3D12GraphicsCommandList6_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12GraphicsCommandList5_Vtbl::OURS,
        DispatchMesh: not_written!((*mut std::ffi::c_void, u32, u32, u32)),
    };
}

interface!(ID3D12GraphicsCommandList7, 0xdd171223_8b61_4769_90e3_160ccde4e2c1, kinds: [CommandList], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12CommandList, ID3D12GraphicsCommandList, ID3D12GraphicsCommandList1, ID3D12GraphicsCommandList2, ID3D12GraphicsCommandList3, ID3D12GraphicsCommandList4, ID3D12GraphicsCommandList5, ID3D12GraphicsCommandList6], parent: ID3D12GraphicsCommandList6, vtable: ID3D12GraphicsCommandList7_Vtbl);
impl ID3D12GraphicsCommandList7 {
    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn Barrier(&self, _pbarriergroups: &[D3D12_BARRIER_GROUP]) {}
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12GraphicsCommandList7_Vtbl {
    pub base__: ID3D12GraphicsCommandList6_Vtbl,
    pub Barrier: unsafe extern "system" fn(*mut std::ffi::c_void, u32, *const D3D12_BARRIER_GROUP),
}
impl ID3D12GraphicsCommandList7_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12GraphicsCommandList6_Vtbl::OURS,
        Barrier: not_written!((*mut std::ffi::c_void, u32, *const D3D12_BARRIER_GROUP)),
    };
}

impl ID3D12Device {
    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn CreateDescriptorHeap<T>(&self, _pdescriptorheapdesc: *const D3D12_DESCRIPTOR_HEAP_DESC) -> crate::core::Result<T>
    where
        T: crate::core::Interface,
    {
        Err(crate::core::Error::not_yet("ID3D12Device::CreateDescriptorHeap"))
    }

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn CopyDescriptorsSimple(&self, _numdescriptors: u32, _destdescriptorrangestart: D3D12_CPU_DESCRIPTOR_HANDLE, _srcdescriptorrangestart: D3D12_CPU_DESCRIPTOR_HANDLE, _descriptorheapstype: D3D12_DESCRIPTOR_HEAP_TYPE) {}

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn CreateComputePipelineState<T>(&self, _pdesc: *const D3D12_COMPUTE_PIPELINE_STATE_DESC) -> crate::core::Result<T>
    where
        T: crate::core::Interface,
    {
        Err(crate::core::Error::not_yet("ID3D12Device::CreateComputePipelineState"))
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn CreateCommandAllocator<T>(&self, _type: D3D12_COMMAND_LIST_TYPE) -> crate::core::Result<T>
    where
        T: crate::core::Interface,
    {
        Err(crate::core::Error::not_yet("ID3D12Device::CreateCommandAllocator"))
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn CreateCommandList<P2, P3, T>(&self, _nodemask: u32, _type: D3D12_COMMAND_LIST_TYPE, _pcommandallocator: P2, _pinitialstate: P3) -> crate::core::Result<T>
    where
        P2: crate::core::Param<ID3D12CommandAllocator>,
        P3: crate::core::Param<ID3D12PipelineState>,
        T: crate::core::Interface,
    {
        Err(crate::core::Error::not_yet("ID3D12Device::CreateCommandList"))
    }

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn CreateRenderTargetView<P0>(&self, _presource: P0, _pdesc: Option<*const D3D12_RENDER_TARGET_VIEW_DESC>, _destdescriptor: D3D12_CPU_DESCRIPTOR_HANDLE)
    where
        P0: crate::core::Param<ID3D12Resource>,
    {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn GetCopyableFootprints(&self, _presourcedesc: *const D3D12_RESOURCE_DESC, _firstsubresource: u32, _numsubresources: u32, _baseoffset: u64, _playouts: Option<*mut D3D12_PLACED_SUBRESOURCE_FOOTPRINT>, _pnumrows: Option<*mut u32>, _prowsizeinbytes: Option<*mut u64>, _ptotalbytes: Option<*mut u64>) {}

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn CreateQueryHeap<T>(&self, _pdesc: *const D3D12_QUERY_HEAP_DESC, _result__: *mut Option<T>) -> crate::core::Result<()>
    where
        T: crate::core::Interface,
    {
        Err(crate::core::Error::not_yet("ID3D12Device::CreateQueryHeap"))
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn CreateCommandQueue<T>(&self, _pdesc: *const D3D12_COMMAND_QUEUE_DESC) -> crate::core::Result<T>
    where
        T: crate::core::Interface,
    {
        Err(crate::core::Error::not_yet("ID3D12Device::CreateCommandQueue"))
    }

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn CreateShaderResourceView<P0>(&self, _presource: P0, _pdesc: Option<*const D3D12_SHADER_RESOURCE_VIEW_DESC>, _destdescriptor: D3D12_CPU_DESCRIPTOR_HANDLE)
    where
        P0: crate::core::Param<ID3D12Resource>,
    {}

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn CreateUnorderedAccessView<P0, P1>(&self, _presource: P0, _pcounterresource: P1, _pdesc: Option<*const D3D12_UNORDERED_ACCESS_VIEW_DESC>, _destdescriptor: D3D12_CPU_DESCRIPTOR_HANDLE)
    where
        P0: crate::core::Param<ID3D12Resource>,
        P1: crate::core::Param<ID3D12Resource>,
    {}

    /// Not yet written over Vulkan: the answer is a zero value, which claims nothing.
    pub unsafe fn GetNodeCount(&self) -> u32 {
        unsafe { std::mem::zeroed() }
    }

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn CreateSampler(&self, _pdesc: *const D3D12_SAMPLER_DESC, _destdescriptor: D3D12_CPU_DESCRIPTOR_HANDLE) {}

    /// Not yet written over Vulkan: the answer is a zero value, which claims nothing.
    pub unsafe fn GetCustomHeapProperties(&self, _nodemask: u32, _heaptype: D3D12_HEAP_TYPE) -> D3D12_HEAP_PROPERTIES {
        unsafe { std::mem::zeroed() }
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn GetDeviceRemovedReason(&self) -> crate::core::Result<()> {
        Err(crate::core::Error::not_yet("ID3D12Device::GetDeviceRemovedReason"))
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn CreateCommandSignature<P1, T>(&self, _pdesc: *const D3D12_COMMAND_SIGNATURE_DESC, _prootsignature: P1, _result__: *mut Option<T>) -> crate::core::Result<()>
    where
        P1: crate::core::Param<ID3D12RootSignature>,
        T: crate::core::Interface,
    {
        Err(crate::core::Error::not_yet("ID3D12Device::CreateCommandSignature"))
    }

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn CreateDepthStencilView<P0>(&self, _presource: P0, _pdesc: Option<*const D3D12_DEPTH_STENCIL_VIEW_DESC>, _destdescriptor: D3D12_CPU_DESCRIPTOR_HANDLE)
    where
        P0: crate::core::Param<ID3D12Resource>,
    {}

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn CreateReservedResource<T>(&self, _pdesc: *const D3D12_RESOURCE_DESC, _initialstate: D3D12_RESOURCE_STATES, _poptimizedclearvalue: Option<*const D3D12_CLEAR_VALUE>, _result__: *mut Option<T>) -> crate::core::Result<()>
    where
        T: crate::core::Interface,
    {
        Err(crate::core::Error::not_yet("ID3D12Device::CreateReservedResource"))
    }
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12Device_Vtbl {
    pub base__: ID3D12Object_Vtbl,
    pub GetNodeCount: UnspelledSlot,
    pub CreateCommandQueue: UnspelledSlot,
    pub CreateCommandAllocator: UnspelledSlot,
    pub CreateGraphicsPipelineState: UnspelledSlot,
    pub CreateComputePipelineState: UnspelledSlot,
    pub CreateCommandList: UnspelledSlot,
    pub CheckFeatureSupport: UnspelledSlot,
    pub CreateDescriptorHeap: UnspelledSlot,
    pub GetDescriptorHandleIncrementSize: UnspelledSlot,
    pub CreateRootSignature: UnspelledSlot,
    pub CreateConstantBufferView: unsafe extern "system" fn(*mut std::ffi::c_void, *const D3D12_CONSTANT_BUFFER_VIEW_DESC, D3D12_CPU_DESCRIPTOR_HANDLE),
    pub CreateShaderResourceView: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, *const D3D12_SHADER_RESOURCE_VIEW_DESC, D3D12_CPU_DESCRIPTOR_HANDLE),
    pub CreateUnorderedAccessView: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, *mut std::ffi::c_void, *const D3D12_UNORDERED_ACCESS_VIEW_DESC, D3D12_CPU_DESCRIPTOR_HANDLE),
    pub CreateRenderTargetView: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, *const D3D12_RENDER_TARGET_VIEW_DESC, D3D12_CPU_DESCRIPTOR_HANDLE),
    pub CreateDepthStencilView: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, *const D3D12_DEPTH_STENCIL_VIEW_DESC, D3D12_CPU_DESCRIPTOR_HANDLE),
    pub CreateSampler: UnspelledSlot,
    pub CopyDescriptors: UnspelledSlot,
    pub CopyDescriptorsSimple: UnspelledSlot,
    pub GetResourceAllocationInfo: UnspelledSlot,
    pub GetCustomHeapProperties: UnspelledSlot,
    pub CreateCommittedResource: unsafe extern "system" fn(*mut std::ffi::c_void, *const D3D12_HEAP_PROPERTIES, D3D12_HEAP_FLAGS, *const D3D12_RESOURCE_DESC, D3D12_RESOURCE_STATES, *const D3D12_CLEAR_VALUE, *const crate::core::GUID, *mut *mut std::ffi::c_void) -> crate::core::HRESULT,
    pub CreateHeap: UnspelledSlot,
    pub CreatePlacedResource: UnspelledSlot,
    pub CreateReservedResource: UnspelledSlot,
    pub CreateSharedHandle: UnspelledSlot,
    pub OpenSharedHandle: UnspelledSlot,
    pub OpenSharedHandleByName: UnspelledSlot,
    pub MakeResident: UnspelledSlot,
    pub Evict: UnspelledSlot,
    pub CreateFence: UnspelledSlot,
    pub GetDeviceRemovedReason: UnspelledSlot,
    pub GetCopyableFootprints: UnspelledSlot,
    pub CreateQueryHeap: UnspelledSlot,
    pub SetStablePowerState: UnspelledSlot,
    pub CreateCommandSignature: unsafe extern "system" fn(*mut std::ffi::c_void, *const D3D12_COMMAND_SIGNATURE_DESC, *mut std::ffi::c_void, *const crate::core::GUID, *mut *mut std::ffi::c_void) -> crate::core::HRESULT,
    pub GetResourceTiling: UnspelledSlot,
    pub GetAdapterLuid: UnspelledSlot,
}
impl ID3D12Device_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Object_Vtbl::OURS,
        GetNodeCount: unspelled!("ID3D12Device::GetNodeCount"),
        CreateCommandQueue: unspelled!("ID3D12Device::CreateCommandQueue"),
        CreateCommandAllocator: unspelled!("ID3D12Device::CreateCommandAllocator"),
        CreateGraphicsPipelineState: unspelled!("ID3D12Device::CreateGraphicsPipelineState"),
        CreateComputePipelineState: unspelled!("ID3D12Device::CreateComputePipelineState"),
        CreateCommandList: unspelled!("ID3D12Device::CreateCommandList"),
        CheckFeatureSupport: unspelled!("ID3D12Device::CheckFeatureSupport"),
        CreateDescriptorHeap: unspelled!("ID3D12Device::CreateDescriptorHeap"),
        GetDescriptorHandleIncrementSize: unspelled!("ID3D12Device::GetDescriptorHandleIncrementSize"),
        CreateRootSignature: unspelled!("ID3D12Device::CreateRootSignature"),
        CreateConstantBufferView: not_written!((*mut std::ffi::c_void, *const D3D12_CONSTANT_BUFFER_VIEW_DESC, D3D12_CPU_DESCRIPTOR_HANDLE)),
        CreateShaderResourceView: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void, *const D3D12_SHADER_RESOURCE_VIEW_DESC, D3D12_CPU_DESCRIPTOR_HANDLE)),
        CreateUnorderedAccessView: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void, *mut std::ffi::c_void, *const D3D12_UNORDERED_ACCESS_VIEW_DESC, D3D12_CPU_DESCRIPTOR_HANDLE)),
        CreateRenderTargetView: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void, *const D3D12_RENDER_TARGET_VIEW_DESC, D3D12_CPU_DESCRIPTOR_HANDLE)),
        CreateDepthStencilView: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void, *const D3D12_DEPTH_STENCIL_VIEW_DESC, D3D12_CPU_DESCRIPTOR_HANDLE)),
        CreateSampler: unspelled!("ID3D12Device::CreateSampler"),
        CopyDescriptors: unspelled!("ID3D12Device::CopyDescriptors"),
        CopyDescriptorsSimple: unspelled!("ID3D12Device::CopyDescriptorsSimple"),
        GetResourceAllocationInfo: unspelled!("ID3D12Device::GetResourceAllocationInfo"),
        GetCustomHeapProperties: unspelled!("ID3D12Device::GetCustomHeapProperties"),
        CreateCommittedResource: not_written!((*mut std::ffi::c_void, *const D3D12_HEAP_PROPERTIES, D3D12_HEAP_FLAGS, *const D3D12_RESOURCE_DESC, D3D12_RESOURCE_STATES, *const D3D12_CLEAR_VALUE, *const crate::core::GUID, *mut *mut std::ffi::c_void) -> HRESULT),
        CreateHeap: unspelled!("ID3D12Device::CreateHeap"),
        CreatePlacedResource: unspelled!("ID3D12Device::CreatePlacedResource"),
        CreateReservedResource: unspelled!("ID3D12Device::CreateReservedResource"),
        CreateSharedHandle: unspelled!("ID3D12Device::CreateSharedHandle"),
        OpenSharedHandle: unspelled!("ID3D12Device::OpenSharedHandle"),
        OpenSharedHandleByName: unspelled!("ID3D12Device::OpenSharedHandleByName"),
        MakeResident: unspelled!("ID3D12Device::MakeResident"),
        Evict: unspelled!("ID3D12Device::Evict"),
        CreateFence: unspelled!("ID3D12Device::CreateFence"),
        GetDeviceRemovedReason: unspelled!("ID3D12Device::GetDeviceRemovedReason"),
        GetCopyableFootprints: unspelled!("ID3D12Device::GetCopyableFootprints"),
        CreateQueryHeap: unspelled!("ID3D12Device::CreateQueryHeap"),
        SetStablePowerState: unspelled!("ID3D12Device::SetStablePowerState"),
        CreateCommandSignature: not_written!((*mut std::ffi::c_void, *const D3D12_COMMAND_SIGNATURE_DESC, *mut std::ffi::c_void, *const crate::core::GUID, *mut *mut std::ffi::c_void) -> HRESULT),
        GetResourceTiling: unspelled!("ID3D12Device::GetResourceTiling"),
        GetAdapterLuid: unspelled!("ID3D12Device::GetAdapterLuid"),
    };
}

impl ID3D12Device1 {
    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn CreatePipelineLibrary<T>(&self, _plibraryblob: &[u8]) -> crate::core::Result<T>
    where
        T: crate::core::Interface,
    {
        Err(crate::core::Error::not_yet("ID3D12Device1::CreatePipelineLibrary"))
    }
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12Device1_Vtbl {
    pub base__: ID3D12Device_Vtbl,
    pub CreatePipelineLibrary: UnspelledSlot,
    pub SetEventOnMultipleFenceCompletion: UnspelledSlot,
    pub SetResidencyPriority: UnspelledSlot,
}
impl ID3D12Device1_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Device_Vtbl::OURS,
        CreatePipelineLibrary: unspelled!("ID3D12Device1::CreatePipelineLibrary"),
        SetEventOnMultipleFenceCompletion: unspelled!("ID3D12Device1::SetEventOnMultipleFenceCompletion"),
        SetResidencyPriority: unspelled!("ID3D12Device1::SetResidencyPriority"),
    };
}

impl ID3D12Device2 {
    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn CreatePipelineState<T>(&self, _pdesc: *const D3D12_PIPELINE_STATE_STREAM_DESC) -> crate::core::Result<T>
    where
        T: crate::core::Interface,
    {
        Err(crate::core::Error::not_yet("ID3D12Device2::CreatePipelineState"))
    }
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12Device2_Vtbl {
    pub base__: ID3D12Device1_Vtbl,
    pub CreatePipelineState: UnspelledSlot,
}
impl ID3D12Device2_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Device1_Vtbl::OURS,
        CreatePipelineState: unspelled!("ID3D12Device2::CreatePipelineState"),
    };
}

#[repr(C)]
#[doc(hidden)]
pub struct ID3D12Device3_Vtbl {
    pub base__: ID3D12Device2_Vtbl,
    pub OpenExistingHeapFromAddress: UnspelledSlot,
    pub OpenExistingHeapFromFileMapping: UnspelledSlot,
    pub EnqueueMakeResident: UnspelledSlot,
}
impl ID3D12Device3_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Device2_Vtbl::OURS,
        OpenExistingHeapFromAddress: unspelled!("ID3D12Device3::OpenExistingHeapFromAddress"),
        OpenExistingHeapFromFileMapping: unspelled!("ID3D12Device3::OpenExistingHeapFromFileMapping"),
        EnqueueMakeResident: unspelled!("ID3D12Device3::EnqueueMakeResident"),
    };
}

interface!(ID3D12Device4, 0xe865df17_a9ee_46f9_a463_3098315aa2e5, kinds: [Device], bases: [ID3D12Object, ID3D12Device, ID3D12Device1, ID3D12Device2, ID3D12Device3], parent: ID3D12Device3, vtable: ID3D12Device4_Vtbl);
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12Device4_Vtbl {
    pub base__: ID3D12Device3_Vtbl,
    pub CreateCommandList1: UnspelledSlot,
    pub CreateProtectedResourceSession: UnspelledSlot,
    pub CreateCommittedResource1: UnspelledSlot,
    pub CreateHeap1: UnspelledSlot,
    pub CreateReservedResource1: UnspelledSlot,
    pub GetResourceAllocationInfo1: UnspelledSlot,
}
impl ID3D12Device4_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Device3_Vtbl::OURS,
        CreateCommandList1: unspelled!("ID3D12Device4::CreateCommandList1"),
        CreateProtectedResourceSession: unspelled!("ID3D12Device4::CreateProtectedResourceSession"),
        CreateCommittedResource1: unspelled!("ID3D12Device4::CreateCommittedResource1"),
        CreateHeap1: unspelled!("ID3D12Device4::CreateHeap1"),
        CreateReservedResource1: unspelled!("ID3D12Device4::CreateReservedResource1"),
        GetResourceAllocationInfo1: unspelled!("ID3D12Device4::GetResourceAllocationInfo1"),
    };
}

interface!(ID3D12Device5, 0x8b4f173b_2fea_4b80_8f58_4307191ab95d, kinds: [Device], bases: [ID3D12Object, ID3D12Device, ID3D12Device1, ID3D12Device2, ID3D12Device3, ID3D12Device4], parent: ID3D12Device4, vtable: ID3D12Device5_Vtbl);
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12Device5_Vtbl {
    pub base__: ID3D12Device4_Vtbl,
    pub CreateLifetimeTracker: UnspelledSlot,
    pub RemoveDevice: UnspelledSlot,
    pub EnumerateMetaCommands: UnspelledSlot,
    pub EnumerateMetaCommandParameters: UnspelledSlot,
    pub CreateMetaCommand: UnspelledSlot,
    pub CreateStateObject: UnspelledSlot,
    pub GetRaytracingAccelerationStructurePrebuildInfo: UnspelledSlot,
    pub CheckDriverMatchingIdentifier: UnspelledSlot,
}
impl ID3D12Device5_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Device4_Vtbl::OURS,
        CreateLifetimeTracker: unspelled!("ID3D12Device5::CreateLifetimeTracker"),
        RemoveDevice: unspelled!("ID3D12Device5::RemoveDevice"),
        EnumerateMetaCommands: unspelled!("ID3D12Device5::EnumerateMetaCommands"),
        EnumerateMetaCommandParameters: unspelled!("ID3D12Device5::EnumerateMetaCommandParameters"),
        CreateMetaCommand: unspelled!("ID3D12Device5::CreateMetaCommand"),
        CreateStateObject: unspelled!("ID3D12Device5::CreateStateObject"),
        GetRaytracingAccelerationStructurePrebuildInfo: unspelled!("ID3D12Device5::GetRaytracingAccelerationStructurePrebuildInfo"),
        CheckDriverMatchingIdentifier: unspelled!("ID3D12Device5::CheckDriverMatchingIdentifier"),
    };
}

interface!(ID3D12Device6, 0xc70b221b_40e4_4a17_89af_025a0727a6dc, kinds: [Device], bases: [ID3D12Object, ID3D12Device, ID3D12Device1, ID3D12Device2, ID3D12Device3, ID3D12Device4, ID3D12Device5], parent: ID3D12Device5, vtable: ID3D12Device6_Vtbl);
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12Device6_Vtbl {
    pub base__: ID3D12Device5_Vtbl,
    pub SetBackgroundProcessingMode: UnspelledSlot,
}
impl ID3D12Device6_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Device5_Vtbl::OURS,
        SetBackgroundProcessingMode: unspelled!("ID3D12Device6::SetBackgroundProcessingMode"),
    };
}

interface!(ID3D12Device7, 0x5c014b53_68a1_4b9b_8bd1_dd6046b9358b, kinds: [Device], bases: [ID3D12Object, ID3D12Device, ID3D12Device1, ID3D12Device2, ID3D12Device3, ID3D12Device4, ID3D12Device5, ID3D12Device6], parent: ID3D12Device6, vtable: ID3D12Device7_Vtbl);
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12Device7_Vtbl {
    pub base__: ID3D12Device6_Vtbl,
    pub AddToStateObject: UnspelledSlot,
    pub CreateProtectedResourceSession1: UnspelledSlot,
}
impl ID3D12Device7_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Device6_Vtbl::OURS,
        AddToStateObject: unspelled!("ID3D12Device7::AddToStateObject"),
        CreateProtectedResourceSession1: unspelled!("ID3D12Device7::CreateProtectedResourceSession1"),
    };
}

interface!(ID3D12Device8, 0x9218e6bb_f944_4f7e_a75c_b1b2c7b701f3, kinds: [Device], bases: [ID3D12Object, ID3D12Device, ID3D12Device1, ID3D12Device2, ID3D12Device3, ID3D12Device4, ID3D12Device5, ID3D12Device6, ID3D12Device7], parent: ID3D12Device7, vtable: ID3D12Device8_Vtbl);
impl ID3D12Device8 {
    /// Not yet written over Vulkan: the answer is a zero value, which claims nothing.
    pub unsafe fn GetResourceAllocationInfo2(&self, _visiblemask: u32, _numresourcedescs: u32, _presourcedescs: *const D3D12_RESOURCE_DESC1, _presourceallocationinfo1: Option<*mut D3D12_RESOURCE_ALLOCATION_INFO1>) -> D3D12_RESOURCE_ALLOCATION_INFO {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12Device8_Vtbl {
    pub base__: ID3D12Device7_Vtbl,
    pub GetResourceAllocationInfo2: UnspelledSlot,
    pub CreateCommittedResource2: UnspelledSlot,
    pub CreatePlacedResource1: UnspelledSlot,
    pub CreateSamplerFeedbackUnorderedAccessView: UnspelledSlot,
    pub GetCopyableFootprints1: UnspelledSlot,
}
impl ID3D12Device8_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Device7_Vtbl::OURS,
        GetResourceAllocationInfo2: unspelled!("ID3D12Device8::GetResourceAllocationInfo2"),
        CreateCommittedResource2: unspelled!("ID3D12Device8::CreateCommittedResource2"),
        CreatePlacedResource1: unspelled!("ID3D12Device8::CreatePlacedResource1"),
        CreateSamplerFeedbackUnorderedAccessView: unspelled!("ID3D12Device8::CreateSamplerFeedbackUnorderedAccessView"),
        GetCopyableFootprints1: unspelled!("ID3D12Device8::GetCopyableFootprints1"),
    };
}

interface!(ID3D12Device9, 0x4c80e962_f032_4f60_bc9e_ebc2cfa1d83c, kinds: [Device], bases: [ID3D12Object, ID3D12Device, ID3D12Device1, ID3D12Device2, ID3D12Device3, ID3D12Device4, ID3D12Device5, ID3D12Device6, ID3D12Device7, ID3D12Device8], parent: ID3D12Device8, vtable: ID3D12Device9_Vtbl);
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12Device9_Vtbl {
    pub base__: ID3D12Device8_Vtbl,
    pub CreateShaderCacheSession: UnspelledSlot,
    pub ShaderCacheControl: UnspelledSlot,
    pub CreateCommandQueue1: UnspelledSlot,
}
impl ID3D12Device9_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Device8_Vtbl::OURS,
        CreateShaderCacheSession: unspelled!("ID3D12Device9::CreateShaderCacheSession"),
        ShaderCacheControl: unspelled!("ID3D12Device9::ShaderCacheControl"),
        CreateCommandQueue1: unspelled!("ID3D12Device9::CreateCommandQueue1"),
    };
}

interface!(ID3D12Device10, 0x517f8718_aa66_49f9_b02b_a7ab89c06031, kinds: [Device], bases: [ID3D12Object, ID3D12Device, ID3D12Device1, ID3D12Device2, ID3D12Device3, ID3D12Device4, ID3D12Device5, ID3D12Device6, ID3D12Device7, ID3D12Device8, ID3D12Device9], parent: ID3D12Device9, vtable: ID3D12Device10_Vtbl);
impl ID3D12Device10 {
    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn CreateCommittedResource3<P5, T>(&self, _pheapproperties: *const D3D12_HEAP_PROPERTIES, _heapflags: D3D12_HEAP_FLAGS, _pdesc: *const D3D12_RESOURCE_DESC1, _initiallayout: D3D12_BARRIER_LAYOUT, _poptimizedclearvalue: Option<*const D3D12_CLEAR_VALUE>, _pprotectedsession: P5, _pcastableformats: Option<&[super::Dxgi::Common::DXGI_FORMAT]>, _result__: *mut Option<T>) -> crate::core::Result<()>
    where
        P5: crate::core::Param<ID3D12ProtectedResourceSession>,
        T: crate::core::Interface,
    {
        Err(crate::core::Error::not_yet("ID3D12Device10::CreateCommittedResource3"))
    }
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12Device10_Vtbl {
    pub base__: ID3D12Device9_Vtbl,
    pub CreateCommittedResource3: unsafe extern "system" fn(*mut std::ffi::c_void, *const D3D12_HEAP_PROPERTIES, D3D12_HEAP_FLAGS, *const D3D12_RESOURCE_DESC1, D3D12_BARRIER_LAYOUT, *const D3D12_CLEAR_VALUE, *mut std::ffi::c_void, u32, *const super::Dxgi::Common::DXGI_FORMAT, *const crate::core::GUID, *mut *mut std::ffi::c_void) -> crate::core::HRESULT,
    pub CreatePlacedResource2: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, u64, *const D3D12_RESOURCE_DESC1, D3D12_BARRIER_LAYOUT, *const D3D12_CLEAR_VALUE, u32, *const super::Dxgi::Common::DXGI_FORMAT, *const crate::core::GUID, *mut *mut std::ffi::c_void) -> crate::core::HRESULT,
    pub CreateReservedResource2: UnspelledSlot,
}
impl ID3D12Device10_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Device9_Vtbl::OURS,
        CreateCommittedResource3: not_written!((*mut std::ffi::c_void, *const D3D12_HEAP_PROPERTIES, D3D12_HEAP_FLAGS, *const D3D12_RESOURCE_DESC1, D3D12_BARRIER_LAYOUT, *const D3D12_CLEAR_VALUE, *mut std::ffi::c_void, u32, *const super::Dxgi::Common::DXGI_FORMAT, *const crate::core::GUID, *mut *mut std::ffi::c_void) -> HRESULT),
        CreatePlacedResource2: not_written!((*mut std::ffi::c_void, *mut std::ffi::c_void, u64, *const D3D12_RESOURCE_DESC1, D3D12_BARRIER_LAYOUT, *const D3D12_CLEAR_VALUE, u32, *const super::Dxgi::Common::DXGI_FORMAT, *const crate::core::GUID, *mut *mut std::ffi::c_void) -> HRESULT),
        CreateReservedResource2: unspelled!("ID3D12Device10::CreateReservedResource2"),
    };
}

interface!(ID3D12CommandSignature, 0xc36a797c_ec80_4f0a_8985_a7b2475082d1, kinds: [CommandSignature], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12Pageable], parent: ID3D12Pageable, vtable: ID3D12Pageable_Vtbl);

absent_interface!(
    /// The debug layer's later settings. A name only, as `ID3D12Debug` is.
    ID3D12Debug1, 0xaffaa4ca_63fe_4d8e_b8ad_159000af4304, bases: []
);
impl ID3D12Debug1 {
    pub unsafe fn SetEnableGPUBasedValidation(&self, _enable: bool) {
        match self.0 {}
    }
}

interface!(ID3D12Device11, 0x5405c344_d457_444e_b4dd_2366e45aee39, kinds: [Device], bases: [ID3D12Object, ID3D12Device, ID3D12Device1, ID3D12Device2, ID3D12Device3, ID3D12Device4, ID3D12Device5, ID3D12Device6, ID3D12Device7, ID3D12Device8, ID3D12Device9, ID3D12Device10], parent: ID3D12Device10, vtable: ID3D12Device10_Vtbl);

interface!(ID3D12Device12, 0x5af5c532_4c91_4cd0_b541_15a405395fc5, kinds: [Device], bases: [ID3D12Object, ID3D12Device, ID3D12Device1, ID3D12Device2, ID3D12Device3, ID3D12Device4, ID3D12Device5, ID3D12Device6, ID3D12Device7, ID3D12Device8, ID3D12Device9, ID3D12Device10, ID3D12Device11], parent: ID3D12Device11, vtable: ID3D12Device10_Vtbl);
impl ID3D12Device12 {
    /// Not yet written over Vulkan: the answer is a zero value, which claims nothing.
    pub unsafe fn GetResourceAllocationInfo3(&self, _visiblemask: u32, _numresourcedescs: u32, _presourcedescs: *const D3D12_RESOURCE_DESC1, _pnumcastableformats: Option<*const u32>, _ppcastableformats: Option<*const *const super::Dxgi::Common::DXGI_FORMAT>, _presourceallocationinfo1: Option<*mut D3D12_RESOURCE_ALLOCATION_INFO1>) -> D3D12_RESOURCE_ALLOCATION_INFO {
        unsafe { std::mem::zeroed() }
    }
}

interface!(ID3D12Device13, 0x14eecffc_4df8_40f7_a118_5c816f45695e, kinds: [Device], bases: [ID3D12Object, ID3D12Device, ID3D12Device1, ID3D12Device2, ID3D12Device3, ID3D12Device4, ID3D12Device5, ID3D12Device6, ID3D12Device7, ID3D12Device8, ID3D12Device9, ID3D12Device10, ID3D12Device11, ID3D12Device12], parent: ID3D12Device12, vtable: ID3D12Device10_Vtbl);

interface!(ID3D12Device14, 0x5f6e592d_d895_44c2_8e4a_88ad4926d323, kinds: [Device], bases: [ID3D12Object, ID3D12Device, ID3D12Device1, ID3D12Device2, ID3D12Device3, ID3D12Device4, ID3D12Device5, ID3D12Device6, ID3D12Device7, ID3D12Device8, ID3D12Device9, ID3D12Device10, ID3D12Device11, ID3D12Device12, ID3D12Device13], parent: ID3D12Device13, vtable: ID3D12Device10_Vtbl);

absent_interface!(
    /// What Direct3D recorded before a device was lost (DRED). A name only: no device answers a cast to it, as on Windows with the recording off; nothing of the kind is written over Vulkan.
    ID3D12DeviceRemovedExtendedData, 0x98931d33_5ae8_4791_aa3c_1a73a2934e71, bases: []
);
impl ID3D12DeviceRemovedExtendedData {
    pub unsafe fn GetPageFaultAllocationOutput(&self) -> crate::core::Result<D3D12_DRED_PAGE_FAULT_OUTPUT> {
        match self.0 {}
    }
}

absent_interface!(
    /// DRED's later form. A name only, as `ID3D12DeviceRemovedExtendedData` is.
    ID3D12DeviceRemovedExtendedData1, 0x9727a022_cf1d_4dda_9eba_effa653fc506, bases: [ID3D12DeviceRemovedExtendedData]
);
impl ID3D12DeviceRemovedExtendedData1 {
    pub unsafe fn GetAutoBreadcrumbsOutput1(&self) -> crate::core::Result<D3D12_DRED_AUTO_BREADCRUMBS_OUTPUT1> {
        match self.0 {}
    }
}

absent_interface!(
    /// The switches of DRED's recording. A name only: `D3D12GetDebugInterface` gives none.
    ID3D12DeviceRemovedExtendedDataSettings, 0x82bc481c_6b9b_4030_aedb_7ee3d1df1e63, bases: []
);
impl ID3D12DeviceRemovedExtendedDataSettings {
    pub unsafe fn SetAutoBreadcrumbsEnablement(&self, _enablement: D3D12_DRED_ENABLEMENT) {
        match self.0 {}
    }

    pub unsafe fn SetPageFaultEnablement(&self, _enablement: D3D12_DRED_ENABLEMENT) {
        match self.0 {}
    }
}

absent_interface!(
    /// DRED's later switches. A name only, as `ID3D12DeviceRemovedExtendedDataSettings` is.
    ID3D12DeviceRemovedExtendedDataSettings1, 0xdbd5ae51_3317_4f0a_adf9_1d7cedcaae0b, bases: [ID3D12DeviceRemovedExtendedDataSettings]
);
impl ID3D12DeviceRemovedExtendedDataSettings1 {
    pub unsafe fn SetBreadcrumbContextEnablement(&self, _enablement: D3D12_DRED_ENABLEMENT) {
        match self.0 {}
    }
}

interface!(ID3D12Fence1, 0x433685fe_e22b_4ca0_a8db_b5b4f4dd0e4a, kinds: [Fence], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12Pageable, ID3D12Fence], parent: ID3D12Fence, vtable: ID3D12Fence_Vtbl);

interface!(ID3D12GraphicsCommandList10, 0x7013c015_d161_4b63_a08c_238552dd8acc, kinds: [CommandList], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12CommandList, ID3D12GraphicsCommandList, ID3D12GraphicsCommandList1, ID3D12GraphicsCommandList2, ID3D12GraphicsCommandList3, ID3D12GraphicsCommandList4, ID3D12GraphicsCommandList5, ID3D12GraphicsCommandList6, ID3D12GraphicsCommandList7, ID3D12GraphicsCommandList8, ID3D12GraphicsCommandList9], parent: ID3D12GraphicsCommandList9, vtable: ID3D12GraphicsCommandList7_Vtbl);

interface!(ID3D12GraphicsCommandList8, 0xee936ef9_599d_4d28_938e_23c4ad05ce51, kinds: [CommandList], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12CommandList, ID3D12GraphicsCommandList, ID3D12GraphicsCommandList1, ID3D12GraphicsCommandList2, ID3D12GraphicsCommandList3, ID3D12GraphicsCommandList4, ID3D12GraphicsCommandList5, ID3D12GraphicsCommandList6, ID3D12GraphicsCommandList7], parent: ID3D12GraphicsCommandList7, vtable: ID3D12GraphicsCommandList7_Vtbl);

interface!(ID3D12GraphicsCommandList9, 0x34ed2808_ffe6_4c2b_b11a_cabd2b0c59e1, kinds: [CommandList], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12CommandList, ID3D12GraphicsCommandList, ID3D12GraphicsCommandList1, ID3D12GraphicsCommandList2, ID3D12GraphicsCommandList3, ID3D12GraphicsCommandList4, ID3D12GraphicsCommandList5, ID3D12GraphicsCommandList6, ID3D12GraphicsCommandList7, ID3D12GraphicsCommandList8], parent: ID3D12GraphicsCommandList8, vtable: ID3D12GraphicsCommandList7_Vtbl);

absent_interface!(
    /// The debug layer's messages with a callback. A name only: no device answers a cast to it, as on Windows with the layer off.
    ID3D12InfoQueue1, 0x2852dd88_b484_4c0c_b6b1_67168500e600, bases: [ID3D12InfoQueue]
);
impl ID3D12InfoQueue1 {
    pub unsafe fn RegisterMessageCallback(&self, _callbackfunc: D3D12MessageFunc, _callbackfilterflags: D3D12_MESSAGE_CALLBACK_FLAGS, _pcontext: *mut std::ffi::c_void, _pcallbackcookie: *mut u32) -> crate::core::Result<()> {
        match self.0 {}
    }
}

interface!(ID3D12PipelineLibrary1, 0x80eabf42_2568_4e5e_bd82_c37f86961dc3, kinds: [PipelineLibrary], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12PipelineLibrary], parent: ID3D12PipelineLibrary, vtable: ID3D12DeviceChild_Vtbl);
impl ID3D12PipelineLibrary1 {
    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn LoadPipeline<P0, T>(&self, _pname: P0, _pdesc: *const D3D12_PIPELINE_STATE_STREAM_DESC) -> crate::core::Result<T>
    where
        P0: crate::core::Param<crate::core::PCWSTR>,
        T: crate::core::Interface,
    {
        Err(crate::core::Error::not_yet("ID3D12PipelineLibrary1::LoadPipeline"))
    }
}

interface!(ID3D12PipelineLibrary, 0xc64226a8_9201_46af_b4cc_53fb9ff7414f, kinds: [PipelineLibrary], bases: [ID3D12Object, ID3D12DeviceChild], parent: ID3D12DeviceChild, vtable: ID3D12DeviceChild_Vtbl);
impl ID3D12PipelineLibrary {
    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn StorePipeline<P0, P1>(&self, _pname: P0, _ppipeline: P1) -> crate::core::Result<()>
    where
        P0: crate::core::Param<crate::core::PCWSTR>,
        P1: crate::core::Param<ID3D12PipelineState>,
    {
        Err(crate::core::Error::not_yet("ID3D12PipelineLibrary::StorePipeline"))
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn LoadComputePipeline<P0, T>(&self, _pname: P0, _pdesc: *const D3D12_COMPUTE_PIPELINE_STATE_DESC) -> crate::core::Result<T>
    where
        P0: crate::core::Param<crate::core::PCWSTR>,
        T: crate::core::Interface,
    {
        Err(crate::core::Error::not_yet("ID3D12PipelineLibrary::LoadComputePipeline"))
    }

    /// Not yet written over Vulkan: the answer is a zero value, which claims nothing.
    pub unsafe fn GetSerializedSize(&self) -> usize {
        unsafe { std::mem::zeroed() }
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back.
    pub unsafe fn Serialize(&self, _pdata: &mut [u8]) -> crate::core::Result<()> {
        Err(crate::core::Error::not_yet("ID3D12PipelineLibrary::Serialize"))
    }
}

absent_interface!(
    /// A session for protected content. A name only: nothing makes one, and the calls that take one are handed none.
    ID3D12ProtectedResourceSession, 0x6cd696f4_f289_40cc_8091_5a6c0a099c3d, bases: [ID3D12Object, ID3D12DeviceChild, ID3D12ProtectedSession]
);

absent_interface!(
    /// The base of the sessions for protected content. A name only, as `ID3D12ProtectedResourceSession` is.
    ID3D12ProtectedSession, 0xa1533d18_0ac1_4084_85b9_89a96116806b, bases: [ID3D12Object, ID3D12DeviceChild]
);

interface!(ID3D12QueryHeap, 0x0d9658ae_ed45_469e_a61d_970ec583cab4, kinds: [QueryHeap], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12Pageable], parent: ID3D12Pageable, vtable: ID3D12Pageable_Vtbl);

interface!(ID3D12Resource1, 0x9d5e227a_4430_4161_88b3_3eca6bb16e19, kinds: [Resource], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12Pageable, ID3D12Resource], parent: ID3D12Resource, vtable: ID3D12Resource_Vtbl);

interface!(ID3D12Resource2, 0xbe36ec3b_ea85_4aeb_a45a_e9d76404a495, kinds: [Resource], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12Pageable, ID3D12Resource, ID3D12Resource1], parent: ID3D12Resource1, vtable: ID3D12Resource_Vtbl);

absent_interface!(
    /// A root signature's bytes read back into its 1.0 description. A name only: the reader (`D3D12CreateRootSignatureDeserializer`) is not written for Linux.
    ID3D12RootSignatureDeserializer, 0x34ab647b_3cc8_46ac_841b_c0965645c046, bases: []
);
impl ID3D12RootSignatureDeserializer {
    pub unsafe fn GetRootSignatureDesc(&self) -> *mut D3D12_ROOT_SIGNATURE_DESC {
        match self.0 {}
    }
}

absent_interface!(
    /// A root signature's bytes read back into its description. A name only: the reader (`D3D12CreateVersionedRootSignatureDeserializer`) is not written for Linux.
    ID3D12VersionedRootSignatureDeserializer, 0x7f91ce67_090c_4bb7_b78e_ed8ff2e31da0, bases: []
);
impl ID3D12VersionedRootSignatureDeserializer {
    pub unsafe fn GetRootSignatureDescAtVersion(&self, _converttoversion: D3D_ROOT_SIGNATURE_VERSION) -> crate::core::Result<*mut D3D12_VERSIONED_ROOT_SIGNATURE_DESC> {
        match self.0 {}
    }
}

impl ID3D12DescriptorHeap {
    /// Not yet written over Vulkan: the answer is a zero value, which claims nothing.
    pub unsafe fn GetCPUDescriptorHandleForHeapStart(&self) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        unsafe { std::mem::zeroed() }
    }

    /// Not yet written over Vulkan: the answer is a zero value, which claims nothing.
    pub unsafe fn GetGPUDescriptorHandleForHeapStart(&self) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        unsafe { std::mem::zeroed() }
    }
}

/// The interfaces above that objects answer, for QueryInterface through an object's table.
pub(crate) const ANSWERS_MORE: &[(crate::core::GUID, fn(&crate::object::Kind) -> bool)] = &[
    (<ID3D12CommandQueue as crate::core::Interface>::IID, ID3D12CommandQueue::answered_by),
    (<ID3D12CommandAllocator as crate::core::Interface>::IID, ID3D12CommandAllocator::answered_by),
    (<ID3D12CommandList as crate::core::Interface>::IID, ID3D12CommandList::answered_by),
    (<ID3D12GraphicsCommandList as crate::core::Interface>::IID, ID3D12GraphicsCommandList::answered_by),
    (<ID3D12GraphicsCommandList1 as crate::core::Interface>::IID, ID3D12GraphicsCommandList1::answered_by),
    (<ID3D12GraphicsCommandList2 as crate::core::Interface>::IID, ID3D12GraphicsCommandList2::answered_by),
    (<ID3D12GraphicsCommandList3 as crate::core::Interface>::IID, ID3D12GraphicsCommandList3::answered_by),
    (<ID3D12GraphicsCommandList4 as crate::core::Interface>::IID, ID3D12GraphicsCommandList4::answered_by),
    (<ID3D12GraphicsCommandList5 as crate::core::Interface>::IID, ID3D12GraphicsCommandList5::answered_by),
    (<ID3D12GraphicsCommandList6 as crate::core::Interface>::IID, ID3D12GraphicsCommandList6::answered_by),
    (<ID3D12GraphicsCommandList7 as crate::core::Interface>::IID, ID3D12GraphicsCommandList7::answered_by),
    (<ID3D12Device4 as crate::core::Interface>::IID, ID3D12Device4::answered_by),
    (<ID3D12Device5 as crate::core::Interface>::IID, ID3D12Device5::answered_by),
    (<ID3D12Device6 as crate::core::Interface>::IID, ID3D12Device6::answered_by),
    (<ID3D12Device7 as crate::core::Interface>::IID, ID3D12Device7::answered_by),
    (<ID3D12Device8 as crate::core::Interface>::IID, ID3D12Device8::answered_by),
    (<ID3D12Device9 as crate::core::Interface>::IID, ID3D12Device9::answered_by),
    (<ID3D12Device10 as crate::core::Interface>::IID, ID3D12Device10::answered_by),
    (<ID3D12CommandSignature as crate::core::Interface>::IID, ID3D12CommandSignature::answered_by),
    (<ID3D12Device11 as crate::core::Interface>::IID, ID3D12Device11::answered_by),
    (<ID3D12Device12 as crate::core::Interface>::IID, ID3D12Device12::answered_by),
    (<ID3D12Device13 as crate::core::Interface>::IID, ID3D12Device13::answered_by),
    (<ID3D12Device14 as crate::core::Interface>::IID, ID3D12Device14::answered_by),
    (<ID3D12Fence1 as crate::core::Interface>::IID, ID3D12Fence1::answered_by),
    (<ID3D12GraphicsCommandList10 as crate::core::Interface>::IID, ID3D12GraphicsCommandList10::answered_by),
    (<ID3D12GraphicsCommandList8 as crate::core::Interface>::IID, ID3D12GraphicsCommandList8::answered_by),
    (<ID3D12GraphicsCommandList9 as crate::core::Interface>::IID, ID3D12GraphicsCommandList9::answered_by),
    (<ID3D12PipelineLibrary1 as crate::core::Interface>::IID, ID3D12PipelineLibrary1::answered_by),
    (<ID3D12PipelineLibrary as crate::core::Interface>::IID, ID3D12PipelineLibrary::answered_by),
    (<ID3D12QueryHeap as crate::core::Interface>::IID, ID3D12QueryHeap::answered_by),
    (<ID3D12Resource1 as crate::core::Interface>::IID, ID3D12Resource1::answered_by),
    (<ID3D12Resource2 as crate::core::Interface>::IID, ID3D12Resource2::answered_by),
];
// ---- The end of the graphics crate's definitions. ----

// ---- Of those, what is a record and needs no card: written in full. ----

impl ID3D12Object {
    /// The object's name, kept as Direct3D keeps it (its UTF-16 text under
    /// WKPDID_D3DDebugObjectNameW, where GetPrivateData reads it back). Bookkeeping only.
    pub unsafe fn SetName<P0: Param<PCWSTR>>(&self, name: P0) -> Result<()> {
        unsafe { slot_set_name(self.as_raw(), name.param().unwrap_or(PCWSTR::null())) }.ok()
    }
}

impl ID3D12Object {
    /// What is kept on the object under `guid` (SetPrivateData's bytes, SetName's text, or the
    /// COM pointer SetPrivateDataInterface put there, with one more reference for the caller).
    /// With no buffer the size kept is written to `*pdatasize`; a buffer too small gets
    /// nothing, with the size and DXGI_ERROR_MORE_DATA; nothing kept is DXGI_ERROR_NOT_FOUND.
    /// Bookkeeping only, and written in full.
    pub unsafe fn GetPrivateData(&self, guid: *const GUID, pdatasize: *mut u32, pdata: Option<*mut c_void>) -> Result<()> {
        unsafe { crate::object::get_private_data(self.as_raw(), guid, pdatasize, pdata.unwrap_or(std::ptr::null_mut())) }.ok()
    }
}

impl ID3D12CommandQueue {
    /// A command queue object as described: the record only. Nothing runs lists behind it yet
    /// (CreateCommandQueue is not yet written over Vulkan), so only this crate's tests make one.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn made(device: &ID3D12Device, desc: D3D12_COMMAND_QUEUE_DESC) -> ID3D12CommandQueue {
        ID3D12CommandQueue(Object::new(Kind::CommandQueue { device: device.clone(), desc }))
    }

    /// The description the queue was made with.
    pub unsafe fn GetDesc(&self) -> D3D12_COMMAND_QUEUE_DESC {
        match &self.0.kind {
            Kind::CommandQueue { desc, .. } => *desc,
            _ => unreachable!("an ID3D12CommandQueue is made over a command queue object only"),
        }
    }
}

impl ID3D12GraphicsCommandList {
    /// A command list object of a type: the record only. It records nothing yet
    /// (CreateCommandList is not yet written over Vulkan), so only this crate's tests make one.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn made(device: &ID3D12Device, list_type: D3D12_COMMAND_LIST_TYPE) -> ID3D12GraphicsCommandList {
        ID3D12GraphicsCommandList(Object::new(Kind::CommandList { device: device.clone(), list_type }))
    }
}

impl ID3D12CommandList {
    /// The type the list was made with.
    pub unsafe fn GetType(&self) -> D3D12_COMMAND_LIST_TYPE {
        unsafe { slot_list_type(self.as_raw()) }
    }
}

// Direct3D's own sizes on a 64-bit system, for the structures the game hands the graphics
// crate through its tables or that are laid out by hand there (barriers and copy locations
// are written as raw words): a wrong field in the definitions above fails the build.
const _: () = assert!(size_of::<D3D12_RESOURCE_BARRIER>() == 32 && size_of::<D3D12_RESOURCE_TRANSITION_BARRIER>() == 24 && size_of::<D3D12_TEXTURE_COPY_LOCATION>() == 48 && size_of::<D3D12_PLACED_SUBRESOURCE_FOOTPRINT>() == 32 && size_of::<D3D12_BOX>() == 24);
const _: () = assert!(size_of::<D3D12_VIEWPORT>() == 24 && size_of::<D3D12_VERTEX_BUFFER_VIEW>() == 16 && size_of::<D3D12_INDEX_BUFFER_VIEW>() == 16 && size_of::<D3D12_CPU_DESCRIPTOR_HANDLE>() == 8 && size_of::<D3D12_GPU_DESCRIPTOR_HANDLE>() == 8);
const _: () = assert!(size_of::<D3D12_SHADER_RESOURCE_VIEW_DESC>() == 40 && size_of::<D3D12_UNORDERED_ACCESS_VIEW_DESC>() == 40 && size_of::<D3D12_RENDER_TARGET_VIEW_DESC>() == 24 && size_of::<D3D12_DEPTH_STENCIL_VIEW_DESC>() == 24 && size_of::<D3D12_CONSTANT_BUFFER_VIEW_DESC>() == 16 && size_of::<D3D12_SAMPLER_DESC>() == 52);
const _: () = assert!(size_of::<D3D12_RESOURCE_DESC1>() == 64 && size_of::<D3D12_RESOURCE_ALLOCATION_INFO1>() == 24 && size_of::<D3D12_COMMAND_QUEUE_DESC>() == 16 && size_of::<D3D12_QUERY_HEAP_DESC>() == 12 && size_of::<D3D12_COMPUTE_PIPELINE_STATE_DESC>() == 56 && size_of::<D3D12_PIPELINE_STATE_STREAM_DESC>() == 16);
const _: () = assert!(size_of::<D3D12_COMMAND_SIGNATURE_DESC>() == 24 && size_of::<D3D12_INDIRECT_ARGUMENT_DESC>() == 16);
const _: () = assert!(size_of::<D3D12_BARRIER_GROUP>() == 16 && size_of::<D3D12_TEXTURE_BARRIER>() == 64 && size_of::<D3D12_BUFFER_BARRIER>() == 40 && size_of::<D3D12_BARRIER_SUBRESOURCE_RANGE>() == 24);
const _: () = assert!(size_of::<D3D12_ROOT_SIGNATURE_DESC>() == 40 && size_of::<D3D12_ROOT_SIGNATURE_DESC2>() == 40 && size_of::<D3D12_ROOT_PARAMETER>() == 32 && size_of::<D3D12_DESCRIPTOR_RANGE>() == 20 && size_of::<D3D12_STATIC_SAMPLER_DESC1>() == 56);
