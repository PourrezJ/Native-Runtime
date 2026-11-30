//! `windows::Win32::Graphics::Direct3D12`: the device and what it makes (heaps, resources,
//! fences, queues, lists, pipelines), as the runtime's memory, shader and graphics crates name
//! them, with Direct3D's own structures and values.
//!
//! What answers for real: an object's description, the device it came from, its name and
//! private data, its casts and its reference count, by method and through its table alike;
//! and, over the process's Vulkan card: the device (`D3D12CreateDevice`) and its feature
//! answers (`crate::features`); heaps, buffers and textures, placed and committed, their sizes
//! and their footprints in a buffer (`crate::card`, `crate::formats`); descriptor heaps and the
//! views and samplers written into them (`crate::descriptors`); fences, command queues,
//! allocators and lists: barriers, copies, clears, the state a list's calls set, draws,
//! dispatches, mesh dispatches and indirect execution (`crate::work`); queries and the queue's
//! clock (`crate::queries`); root signatures and their serialized form, its writer and readers
//! (`crate::roots`), and their Vulkan layouts; pipelines of SPIR-V programs
//! (`crate::pipelines`; DXIL is refused with the reason); the shader-visible heaps as Vulkan
//! descriptor sets (`crate::views`); command signatures (`crate::signatures`). Everything
//! else that needs the card (reserved resources, ray tracing, pipeline libraries, bundles) is
//! NOT YET WRITTEN OVER VULKAN and says E_NOTIMPL or, where Direct3D's signature
//! has no result, does nothing or answers a value that claims nothing (0), and says so once
//! on the error stream the first time it is called (`work::owed`).
//!
//! The file has three parts: what the memory and shader crates name, written by hand; the
//! tables; and the larger part the graphics crate names, whose data and signatures are
//! Microsoft's bindings' own.

use crate::core::{Error, Interface, IUnknown, Param, Result, BOOL, GUID, HRESULT, PCSTR, PCWSTR};
use crate::object::{not_written, unspelled, UnspelledSlot};
use crate::object::{absent_interface, interface, Kind, Object};
use crate::Win32::Foundation::{E_INVALIDARG, E_OUTOFMEMORY, HANDLE, LUID, RECT, S_OK};
use vk::ash::vk as raw;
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
    /// A root signature: its description, read from the bytes it was made from
    /// (`ID3D12Device::CreateRootSignature`).
    ID3D12RootSignature, 0xc54a6b66_72df_4ee8_8be5_a946a1429214, kinds: [RootSignature], bases: [ID3D12Object, ID3D12DeviceChild], parent: ID3D12DeviceChild, vtable: ID3D12DeviceChild_Vtbl
);
impl ID3D12RootSignature {
    /// What the root signature holds.
    pub(crate) fn signature(&self) -> &crate::roots::Signature {
        match &self.0.kind {
            Kind::RootSignature { signature, .. } => signature,
            _ => unreachable!("an ID3D12RootSignature is made over a root signature object only"),
        }
    }
    /// The bytes it was made from.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn bytes(&self) -> &[u8] {
        match &self.0.kind {
            Kind::RootSignature { bytes, .. } => bytes,
            _ => unreachable!("an ID3D12RootSignature is made over a root signature object only"),
        }
    }
}
interface!(
    /// A pipeline state: a Vulkan pipeline from SPIR-V programs (`crate::pipelines`).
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

/// The device over the process's card (`crate::card::shared`: opened once, at the first call
/// that needs it, and shared; a Vulkan device is not opened per call). `padapter` is none (the
/// default adapter) or one of DXGI's adapters here, which are that same card. As Direct3D
/// gives one device per adapter in a process, the device object is the same one for as long
/// as it lives. DXGI_ERROR_UNSUPPORTED, with the reason as the error's text, when there is no
/// card to open or the card does not reach `minimumfeaturelevel` (`features::feature_level`
/// says how a level is read from Vulkan); E_INVALIDARG for an adapter that is not DXGI's;
/// E_NOINTERFACE for an interface a device has not. `result__` is written on success only.
pub unsafe fn D3D12CreateDevice<P0: Param<IUnknown>, T: Interface>(padapter: P0, minimumfeaturelevel: D3D_FEATURE_LEVEL, result__: *mut Option<T>) -> Result<()> {
    let card = match padapter.param() {
        None => crate::card::shared().map_err(|e| Error::new(crate::card::DXGI_ERROR_UNSUPPORTED, e))?,
        Some(adapter) => match adapter.ours().map(|o| &o.kind) {
            Some(Kind::Adapter { card, .. }) => card.clone(),
            _ => return Err(Error::new(E_INVALIDARG, "D3D12CreateDevice: the adapter given is not one of DXGI's")),
        },
    };
    let level = crate::features::feature_level(&card).map_err(|e| Error::new(crate::card::DXGI_ERROR_UNSUPPORTED, e))?;
    if minimumfeaturelevel.0 > level.0 {
        return Err(Error::new(crate::card::DXGI_ERROR_UNSUPPORTED, format!("{} is read as Direct3D feature level {:#x}, below the {:#x} asked", card.name(), level.0, minimumfeaturelevel.0)));
    }
    // The one device, found while it lives and made when there is none.
    static DEVICE: std::sync::Mutex<std::sync::Weak<Object>> = std::sync::Mutex::new(std::sync::Weak::new());
    let device = {
        let mut held = DEVICE.lock().unwrap_or_else(|e| e.into_inner());
        match crate::object::Ref::alive(&held) {
            Some(d) => ID3D12Device(d),
            None => {
                let d = ID3D12Device::over(card);
                *held = d.0.weak();
                d
            }
        }
    };
    let typed = device.cast::<T>()?;
    if !result__.is_null() {
        unsafe { result__.write(Some(typed)) };
    }
    Ok(())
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
    pub unsafe fn GetNumMessagesDiscardedByMessageCountLimit(&self) -> u64 {
        match self.0 {}
    }
}

/// Not yet written over Vulkan: no debug layer is given, `result__` is left as it was and the
/// answer is E_NOTIMPL. (Vulkan's counterpart is its validation layers; turning them on and
/// reading their messages is not written.)
pub unsafe fn D3D12GetDebugInterface<T: Interface>(_result__: *mut Option<T>) -> Result<()> {
    Err(Error::not_yet("D3D12GetDebugInterface"))
}

/// A root signature's description written down as Direct3D writes it (`crate::roots`: a DXBC
/// container with its `RTS0` part, at the description's own version), handed back as a blob.
/// A description Direct3D refuses (`crate::roots` lists the checks) is E_INVALIDARG, with the
/// reason as the error's text and, where asked for, in an error blob, as Direct3D's serializer
/// gives it; `ppblob` is then left as it was. E_POINTER for no description or no place for the blob.
pub unsafe fn D3D12SerializeVersionedRootSignature(prootsignature: *const D3D12_VERSIONED_ROOT_SIGNATURE_DESC, ppblob: *mut Option<ID3DBlob>, pperrorblob: Option<*mut Option<ID3DBlob>>) -> Result<()> {
    let Some(desc) = (unsafe { prootsignature.as_ref() }) else { return Err(Error::new(crate::Win32::Foundation::E_POINTER, "D3D12SerializeVersionedRootSignature: no description")) };
    if ppblob.is_null() {
        return Err(Error::new(crate::Win32::Foundation::E_POINTER, "D3D12SerializeVersionedRootSignature: no place for the blob"));
    }
    match unsafe { crate::roots::Signature::described(desc) } {
        Ok(sig) => {
            unsafe { ppblob.write(Some(ID3DBlob::of(sig.serialized()))) };
            Ok(())
        }
        Err(why) => {
            let text = format!("D3D12SerializeVersionedRootSignature: {why}");
            if let Some(e) = pperrorblob.filter(|e| !e.is_null()) {
                unsafe { e.write(Some(ID3DBlob::of(text.clone().into_bytes().into_iter().chain([0]).collect()))) };
            }
            Err(Error::new(E_INVALIDARG, text))
        }
    }
}

/// A 1.0 description written down as `D3D12SerializeVersionedRootSignature` writes it. The
/// version must be 1.0, the only one a 1.0 description is (E_INVALIDARG for another).
pub unsafe fn D3D12SerializeRootSignature(prootsignature: *const D3D12_ROOT_SIGNATURE_DESC, version: D3D_ROOT_SIGNATURE_VERSION, ppblob: *mut Option<ID3DBlob>, pperrorblob: Option<*mut Option<ID3DBlob>>) -> Result<()> {
    let Some(desc) = (unsafe { prootsignature.as_ref() }) else { return Err(Error::new(crate::Win32::Foundation::E_POINTER, "D3D12SerializeRootSignature: no description")) };
    if version != D3D_ROOT_SIGNATURE_VERSION_1_0 {
        return Err(Error::new(E_INVALIDARG, format!("D3D12SerializeRootSignature: a 1.0 description asked as version {:#x}", version.0)));
    }
    let v = D3D12_VERSIONED_ROOT_SIGNATURE_DESC { Version: D3D_ROOT_SIGNATURE_VERSION_1_0, Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 { Desc_1_0: *desc } };
    unsafe { D3D12SerializeVersionedRootSignature(&v, ppblob, pperrorblob) }
}

/// A serialized root signature, or the bytes `psrcdata` read and checked as one (a DXBC
/// container with an `RTS0` part, its digest right; `crate::roots`).
unsafe fn signature_at(psrcdata: *const c_void, size: usize, call: &str) -> Result<crate::roots::Signature> {
    if psrcdata.is_null() || size == 0 {
        return Err(Error::new(E_INVALIDARG, format!("{call}: no bytes")));
    }
    let bytes = unsafe { std::slice::from_raw_parts(psrcdata as *const u8, size) };
    crate::roots::Signature::from_container(bytes).map_err(|e| Error::new(E_INVALIDARG, format!("{call}: {e}")))
}

/// A reader of a serialized root signature as a 1.0 description
/// (`ID3D12RootSignatureDeserializer`): the bytes are read and checked now, and a signature of
/// a later version that cannot be said at 1.0 without changing its meaning is refused
/// (`crate::roots::Signature::at`). E_INVALIDARG for bytes that are no root signature, or such a
/// signature; E_NOINTERFACE for an interface the reader has not. The out pointer is written on
/// success only.
pub unsafe fn D3D12CreateRootSignatureDeserializer(psrcdata: *const c_void, srcdatasizeinbytes: usize, prootsignaturedeserializerinterface: *const GUID, pprootsignaturedeserializer: *mut *mut c_void) -> Result<()> {
    let reader = crate::roots::Reader::new(unsafe { signature_at(psrcdata, srcdatasizeinbytes, "D3D12CreateRootSignatureDeserializer") }?);
    reader.at(1).map_err(|e| Error::new(E_INVALIDARG, format!("D3D12CreateRootSignatureDeserializer: {e}")))?;
    unsafe { handed(Object::new(Kind::RootSignatureReader { reader }), prootsignaturedeserializerinterface, pprootsignaturedeserializer) }
}

/// A reader of a serialized root signature at any version
/// (`ID3D12VersionedRootSignatureDeserializer`): the bytes are read and checked now; each
/// version's description is made at its first ask. E_INVALIDARG for bytes that are no root
/// signature; E_NOINTERFACE for an interface the reader has not.
pub unsafe fn D3D12CreateVersionedRootSignatureDeserializer(psrcdata: *const c_void, srcdatasizeinbytes: usize, prootsignaturedeserializerinterface: *const GUID, pprootsignaturedeserializer: *mut *mut c_void) -> Result<()> {
    let reader = crate::roots::Reader::new(unsafe { signature_at(psrcdata, srcdatasizeinbytes, "D3D12CreateVersionedRootSignatureDeserializer") }?);
    unsafe { handed(Object::new(Kind::VersionedRootSignatureReader { reader }), prootsignaturedeserializerinterface, pprootsignaturedeserializer) }
}

/// A new object handed out through the interface asked (QueryInterface on it), or that call's
/// refusal; `out` is written by QueryInterface.
unsafe fn handed(object: crate::object::Ref, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
    if out.is_null() || iid.is_null() {
        return Err(Error::new(crate::Win32::Foundation::E_POINTER, "no interface asked or no place for it"));
    }
    unsafe { (crate::core::IUnknown_Vtbl::OURS.QueryInterface)(object.as_raw(), iid, out) }.ok()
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
        unsafe { result__.write(Some(device.cast::<T>()?)) };
        Ok(())
    }
}

impl ID3D12Device {
    /// The device over the process's card: the one place a device comes into being.
    pub(crate) fn over(card: std::sync::Arc<vk::Card>) -> ID3D12Device {
        ID3D12Device(Object::new(Kind::Device { card }))
    }

    /// The card behind the device.
    pub(crate) fn card(&self) -> &std::sync::Arc<vk::Card> {
        match &self.0.kind {
            Kind::Device { card } => card,
            _ => unreachable!("an ID3D12Device is made over a device object only"),
        }
    }

    /// The identifier of the device's adapter, by which DXGI finds it again
    /// (`IDXGIFactory4::EnumAdapterByLuid`): `crate::card::luid` says where it comes from.
    pub unsafe fn GetAdapterLuid(&self) -> LUID {
        crate::card::luid(self.card())
    }

    /// What the card can do, as Direct3D asks it: the caller's structure for `feature` is
    /// filled from the card's Vulkan properties and features, each field by a mapping written
    /// at its place in `crate::features`, and a field with no such mapping yet reads "absent".
    /// Answered: D3D12_OPTIONS, OPTIONS1, OPTIONS5, OPTIONS7, OPTIONS12, OPTIONS13 and
    /// OPTIONS16. Not yet written over Vulkan (E_NOTIMPL by name, the structure left as it
    /// was): the shader model, the root signature version, OPTIONS19 (the descriptor heaps'
    /// sizes) and a format's support and planes. E_INVALIDARG for any other feature, a null
    /// structure, or a size that is not the structure's, as Direct3D answers those.
    pub unsafe fn CheckFeatureSupport(&self, feature: D3D12_FEATURE, pfeaturesupportdata: *mut c_void, featuresupportdatasize: u32) -> Result<()> {
        unsafe { crate::features::check(self.card(), feature, pfeaturesupportdata, featuresupportdatasize) }
    }

    /// A heap of the card's memory, zeroed unless D3D12_HEAP_FLAG_CREATE_NOT_ZEROED is given.
    /// The heap's type chooses the Vulkan memory (`place_of`): a default heap is the card's
    /// own memory; an upload and a read-back heap are system memory the card reaches; a GPU
    /// upload heap is the card's own memory that the processor writes. E_INVALIDARG for a size
    /// of 0, an alignment Direct3D has not, a type the card has no memory for (a GPU upload
    /// heap where OPTIONS16 says there is none) or an interface a heap has not;
    /// E_OUTOFMEMORY when the card has no more. `result__` is written on success only.
    pub unsafe fn CreateHeap<T: Interface>(&self, pdesc: *const D3D12_HEAP_DESC, result__: *mut Option<T>) -> Result<()> {
        let Some(desc) = (unsafe { pdesc.as_ref() }) else { return Err(Error::new(E_INVALIDARG, "CreateHeap: no description")) };
        if desc.SizeInBytes == 0 || ![0, 0x1_0000, 0x40_0000].contains(&desc.Alignment) {
            return Err(Error::new(E_INVALIDARG, format!("CreateHeap: {:#x} bytes on a {:#x} line is no heap Direct3D makes", desc.SizeInBytes, desc.Alignment)));
        }
        let memory = crate::card::HeapMemory::made(self.card(), place_of(&desc.Properties)?, desc.SizeInBytes, !desc.Flags.contains(D3D12_HEAP_FLAG_CREATE_NOT_ZEROED))?;
        let heap = ID3D12Heap(Object::new(Kind::Heap { device: self.clone(), desc: *desc, memory: Some(memory) })).cast::<T>()?;
        if !result__.is_null() {
            unsafe { result__.write(Some(heap)) };
        }
        Ok(())
    }

    /// A buffer or a texture in a heap, at `heapoffset` (on Direct3D's 64 KiB line). A buffer
    /// is a Vulkan buffer bound there, usable every way Direct3D uses a buffer; its initial
    /// state and the clear value say nothing about its memory and are not kept. A texture is
    /// a Vulkan picture bound there (`crate::card::Texture` says of what format and uses),
    /// which the next submission takes to the layout of `initialstate` (`crate::work`'s rule);
    /// its clear value is advice for a faster clear that Vulkan has no place for. E_INVALIDARG
    /// for no heap, a heap with no memory, a heap whose flags deny it this kind of resource,
    /// a description that is nothing Direct3D makes or the card cannot make, an offset off
    /// the line, or a resource that does not fit the heap. `result__` is written on success only.
    pub unsafe fn CreatePlacedResource<P0: Param<ID3D12Heap>, T: Interface>(&self, pheap: P0, heapoffset: u64, pdesc: *const D3D12_RESOURCE_DESC, initialstate: D3D12_RESOURCE_STATES, _poptimizedclearvalue: Option<*const D3D12_CLEAR_VALUE>, result__: *mut Option<T>) -> Result<()> {
        let Some(desc) = (unsafe { pdesc.as_ref() }) else { return Err(Error::new(E_INVALIDARG, "CreatePlacedResource: no resource description")) };
        let made = if is_texture(desc) { self.texture_placed(pheap.param(), heapoffset, desc, crate::work::layout_of_state(initialstate), &[], "CreatePlacedResource")? } else { self.placed(pheap.param(), heapoffset, buffer_described(pdesc)?, "CreatePlacedResource")? }.cast::<T>()?;
        if !result__.is_null() {
            unsafe { result__.write(Some(made)) };
        }
        Ok(())
    }

    /// The resource object over what was made on the card: it gets its number (by which
    /// descriptors name it) and, a texture, its first layout owed to the next submission.
    fn resource(&self, desc: D3D12_RESOURCE_DESC, heap: D3D12_HEAP_PROPERTIES, heap_flags: D3D12_HEAP_FLAGS, buffer: Option<crate::card::Buffer>, texture: Option<crate::card::Texture>, first: raw::ImageLayout) -> Result<ID3D12Resource> {
        let made = ID3D12Resource(Object::new(Kind::Resource { device: self.clone(), desc, heap, heap_flags, buffer, texture, id: crate::descriptors::Registered::new() }));
        crate::descriptors::list(&made);
        if let Some(t) = made.texture() {
            crate::work::engine()?.first(t, first);
        }
        Ok(made)
    }

    /// The work of placing a buffer, for CreatePlacedResource and CreatePlacedResource2 (`call`
    /// names which in an error's text): the checks, and a Vulkan buffer bound in the heap's memory.
    pub(crate) fn placed(&self, heap: Option<ID3D12Heap>, heapoffset: u64, desc: D3D12_RESOURCE_DESC, call: &'static str) -> Result<ID3D12Resource> {
        let Some(heap) = heap else { return Err(Error::new(E_INVALIDARG, format!("{call}: no heap"))) };
        let Kind::Heap { desc: heap_desc, memory: Some(memory), .. } = &heap.0.kind else { return Err(Error::new(E_INVALIDARG, format!("{call}: the heap has no memory on the card"))) };
        if heap_desc.Flags.contains(D3D12_HEAP_FLAG_DENY_BUFFERS) {
            return Err(Error::new(E_INVALIDARG, format!("{call}: the heap's flags ({:#x}) deny it this resource", heap_desc.Flags.0)));
        }
        if heapoffset % crate::card::LINE != 0 {
            return Err(Error::new(E_INVALIDARG, format!("{call}: offset {heapoffset:#x} is off the 64 KiB line")));
        }
        let buffer = crate::card::Buffer::placed(memory, heapoffset, desc.Width)?;
        self.resource(desc, heap_desc.Properties, heap_desc.Flags, Some(buffer), None, raw::ImageLayout::UNDEFINED)
    }

    /// The work of placing a texture, for CreatePlacedResource and CreatePlacedResource2: the
    /// checks, and a Vulkan picture bound in the heap's memory, to be found in layout `first`.
    /// The offset is on the line the texture's own size was answered with (4 KiB for a small
    /// one asked so, else 64 KiB).
    pub(crate) fn texture_placed(&self, heap: Option<ID3D12Heap>, heapoffset: u64, desc: &D3D12_RESOURCE_DESC, first: raw::ImageLayout, castable: &[DXGI_FORMAT], call: &'static str) -> Result<ID3D12Resource> {
        let Some(heap) = heap else { return Err(Error::new(E_INVALIDARG, format!("{call}: no heap"))) };
        let Kind::Heap { desc: heap_desc, memory: Some(memory), .. } = &heap.0.kind else { return Err(Error::new(E_INVALIDARG, format!("{call}: the heap has no memory on the card"))) };
        // A heap made for some kinds of resource only takes no other, as Direct3D refuses it.
        let target = (desc.Flags & (D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL)).0 != 0;
        if heap_desc.Flags.contains(if target { D3D12_HEAP_FLAG_DENY_RT_DS_TEXTURES } else { D3D12_HEAP_FLAG_DENY_NON_RT_DS_TEXTURES }) {
            return Err(Error::new(E_INVALIDARG, format!("{call}: the heap's flags ({:#x}) deny it this resource", heap_desc.Flags.0)));
        }
        let (_, line) = crate::card::Texture::needs(self.card(), desc, castable)?;
        if heapoffset % line != 0 {
            return Err(Error::new(E_INVALIDARG, format!("{call}: offset {heapoffset:#x} is off the texture's {line:#x} line")));
        }
        let texture = crate::card::Texture::placed(memory, heapoffset, desc, castable)?;
        self.resource(*texture.desc(), heap_desc.Properties, heap_desc.Flags, None, Some(texture), first)
    }

    /// A texture with memory of its own of the kind the heap properties name, to be found in
    /// layout `first`: CreateCommittedResource's and CreateCommittedResource3's work for a
    /// texture, and how a swap chain's buffers are made.
    pub(crate) fn texture_committed(&self, heap: &D3D12_HEAP_PROPERTIES, heapflags: D3D12_HEAP_FLAGS, desc: &D3D12_RESOURCE_DESC, first: raw::ImageLayout, castable: &[DXGI_FORMAT]) -> Result<ID3D12Resource> {
        let texture = crate::card::Texture::committed(self.card(), place_of(heap)?, desc, castable)?;
        self.resource(*texture.desc(), *heap, heapflags, None, Some(texture), first)
    }

    /// A buffer or a texture with memory of its own, of the kind the heap properties name
    /// (`place_of`, as CreateHeap). A buffer's memory is zeroed, and its initial state and
    /// the clear value are not kept; a texture is as CreatePlacedResource makes one, its
    /// first bytes not defined (Direct3D asks a target to be cleared before it is read; a
    /// texture that is no target is filled by its maker). E_INVALIDARG for a description
    /// that is nothing Direct3D makes or the card cannot make, or heap properties the card
    /// has no memory for; E_OUTOFMEMORY when the card has no more. `result__` is written on
    /// success only.
    pub unsafe fn CreateCommittedResource<T: Interface>(&self, pheapproperties: *const D3D12_HEAP_PROPERTIES, heapflags: D3D12_HEAP_FLAGS, pdesc: *const D3D12_RESOURCE_DESC, initialresourcestate: D3D12_RESOURCE_STATES, _poptimizedclearvalue: Option<*const D3D12_CLEAR_VALUE>, result__: *mut Option<T>) -> Result<()> {
        let made = unsafe { self.committed(pheapproperties, heapflags, pdesc, crate::work::layout_of_state(initialresourcestate), &[]) }?.cast::<T>()?;
        if !result__.is_null() {
            unsafe { result__.write(Some(made)) };
        }
        Ok(())
    }

    /// CreateCommittedResource's work, for the methods and for the table's slots.
    unsafe fn committed(&self, pheapproperties: *const D3D12_HEAP_PROPERTIES, heapflags: D3D12_HEAP_FLAGS, pdesc: *const D3D12_RESOURCE_DESC, first: raw::ImageLayout, castable: &[DXGI_FORMAT]) -> Result<ID3D12Resource> {
        let Some(desc) = (unsafe { pdesc.as_ref() }) else { return Err(Error::new(E_INVALIDARG, "CreateCommittedResource: no resource description")) };
        let Some(heap) = (unsafe { pheapproperties.as_ref() }) else { return Err(Error::new(E_INVALIDARG, "CreateCommittedResource: no heap properties")) };
        if is_texture(desc) {
            return self.texture_committed(heap, heapflags, desc, first, castable);
        }
        let desc = buffer_described(pdesc)?;
        let buffer = crate::card::Buffer::committed(self.card(), place_of(heap)?, desc.Width)?;
        self.resource(desc, *heap, heapflags, Some(buffer), None, raw::ImageLayout::UNDEFINED)
    }

    /// The bytes and the line an allocation holding the described resources needs, each after
    /// the one before on its own line. For a buffer: what the card needs for it
    /// (vkGetBufferMemoryRequirements), on Direct3D's 64 KiB line at least. For a texture:
    /// what the card needs for such a picture (vkGetImageMemoryRequirements), rounded as
    /// Direct3D rounds (`crate::card::Texture::needs`). For a description that is nothing
    /// Direct3D makes or the card cannot make (the reason is in that function's errors):
    /// SizeInBytes u64::MAX, Direct3D's own answer for a description it cannot size.
    pub unsafe fn GetResourceAllocationInfo(&self, _visiblemask: u32, presourcedescs: &[D3D12_RESOURCE_DESC]) -> D3D12_RESOURCE_ALLOCATION_INFO {
        let all: Vec<_> = presourcedescs.iter().map(|d| (*d, &[][..])).collect();
        unsafe { self.allocation_info(&all, std::ptr::null_mut()) }
    }

    /// GetResourceAllocationInfo's work for all its forms: each description with the formats
    /// its texture may be cast to, and where each one's own offset, line and size are written
    /// (null: nowhere).
    pub(crate) unsafe fn allocation_info(&self, descs: &[(D3D12_RESOURCE_DESC, &[DXGI_FORMAT])], each: *mut D3D12_RESOURCE_ALLOCATION_INFO1) -> D3D12_RESOURCE_ALLOCATION_INFO {
        let unsized_ = D3D12_RESOURCE_ALLOCATION_INFO { SizeInBytes: u64::MAX, Alignment: 0 };
        let (mut end, mut line) = (0u64, 0u64);
        for (i, (d, castable)) in descs.iter().enumerate() {
            let needs = if is_texture(d) { crate::card::Texture::needs(self.card(), d, castable) } else { buffer_described(d).and_then(|d| crate::card::buffer_needs(self.card(), d.Width)) };
            let Ok((bytes, on)) = needs else { return unsized_ };
            let at = end.next_multiple_of(on);
            if !each.is_null() {
                unsafe { *each.add(i) = D3D12_RESOURCE_ALLOCATION_INFO1 { Offset: at, Alignment: on, SizeInBytes: bytes } };
            }
            end = at + bytes;
            line = line.max(on);
        }
        if descs.is_empty() { unsized_ } else { D3D12_RESOURCE_ALLOCATION_INFO { SizeInBytes: end, Alignment: line } }
    }

    /// The step from one slot of a descriptor heap to the next: the size of this crate's
    /// record of a slot (`crate::descriptors::STEP`), the same for the four kinds of heap; 0
    /// for a type Direct3D has not.
    pub unsafe fn GetDescriptorHandleIncrementSize(&self, descriptorheaptype: D3D12_DESCRIPTOR_HEAP_TYPE) -> u32 {
        if (0..4).contains(&descriptorheaptype.0) { crate::descriptors::STEP as u32 } else { 0 }
    }

    /// A root signature from its serialized bytes (a serialized root signature, or a compiled
    /// program that carries one as its `RTS0` part): the bytes are read and checked
    /// (`crate::roots`), and the signature keeps its description and its bytes. Nothing is made
    /// on the card: a root signature becomes Vulkan's pipeline layout with the pipelines that
    /// use it, which are not yet written. E_INVALIDARG for bytes that are no root signature or
    /// a node mask naming a node this one card has not; E_NOINTERFACE for an interface a root
    /// signature has not.
    pub unsafe fn CreateRootSignature<T: Interface>(&self, nodemask: u32, pblobwithrootsignature: &[u8]) -> Result<T> {
        if nodemask > 1 {
            return Err(Error::new(E_INVALIDARG, format!("CreateRootSignature: node mask {nodemask:#x} names a node this one card has not")));
        }
        let signature = crate::roots::Signature::from_container(pblobwithrootsignature).map_err(|e| Error::new(E_INVALIDARG, format!("CreateRootSignature: {e}")))?;
        ID3D12RootSignature(Object::new(Kind::RootSignature { device: self.clone(), signature, bytes: pblobwithrootsignature.into(), layout: Default::default() })).cast()
    }

    /// A graphics pipeline over Vulkan (`crate::pipelines`): its programs must be SPIR-V
    /// (DXIL is refused, E_NOTIMPL with the reason: Vulkan runs SPIR-V only, and none is made
    /// from DXIL here); they are fitted to the root signature's Vulkan layout and to each
    /// other, and the pipeline is made with dynamic rendering. E_INVALIDARG for a description
    /// Vulkan cannot be given, with the reason; E_NOTIMPL by name for what is not yet written.
    pub unsafe fn CreateGraphicsPipelineState<T: Interface>(&self, pdesc: *const D3D12_GRAPHICS_PIPELINE_STATE_DESC) -> Result<T> {
        let Some(d) = (unsafe { pdesc.as_ref() }) else { return Err(Error::new(E_INVALIDARG, "CreateGraphicsPipelineState: no description")) };
        crate::pipelines::counted(crate::pipelines::graphics(self, &crate::pipelines::Graphics::described(d))).map_err(|e| Error::new(e.code(), format!("ID3D12Device::CreateGraphicsPipelineState: {}", e.message())))?.cast()
    }

    /// A fence with the value given (`crate::work::Fence`: a number of this crate's own,
    /// which a queue's Signal writes once the card is done with what came before it). The
    /// flags say the fence may later be shared with another process or adapter; that sharing
    /// is a call of its own (CreateSharedHandle), which is not written and says so, so a
    /// fence made with those flags is a fence like any other until then.
    pub unsafe fn CreateFence<T: Interface>(&self, initialvalue: u64, _flags: D3D12_FENCE_FLAGS) -> Result<T> {
        crate::work::engine()?;
        ID3D12Fence(Object::new(Kind::Fence { device: self.clone(), fence: crate::work::Fence::new(initialvalue) })).cast()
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
    /// The allocation of this process that starts at `paddress` (VirtualAlloc's, or a
    /// section's view) as a heap of the card, which then reads and writes those very pages:
    /// VK_EXT_external_memory_host. The heap is as large as the allocation and described as
    /// Direct3D describes such a heap: a custom heap of system memory (pool L0, write-back),
    /// shared across adapters. E_INVALIDARG when no allocation starts at `paddress`;
    /// DXGI_ERROR_UNSUPPORTED when the card takes no processor memory at all; and when the
    /// card's driver refuses this memory, E_INVALIDARG with the driver's code as the text (or
    /// E_OUTOFMEMORY, when that is its word). A driver decides which mappings it takes: this
    /// machine's Radeon driver takes anonymous memory and refuses a shared file's pages.
    /// Nothing is tried in a refusal's place: the caller's own fallback is the answer to it.
    pub unsafe fn OpenExistingHeapFromAddress<T: Interface>(&self, paddress: *const c_void) -> Result<T> {
        self.opened(crate::card::HeapMemory::over_address(self.card(), paddress as usize)?)
    }

    /// The section behind `hfilemapping` as a heap of the card: a view of the whole section is
    /// mapped by this call, given to the card as `OpenExistingHeapFromAddress` gives memory,
    /// and kept mapped for the heap's life (Vulkan has no way to take a section by its handle).
    /// The handle's own error when it is no section; the card's refusal as
    /// `OpenExistingHeapFromAddress` says it, with the view unmapped again. A section's pages
    /// are a shared file's: on this machine's Radeon driver the answer is that refusal.
    pub unsafe fn OpenExistingHeapFromFileMapping<T: Interface>(&self, hfilemapping: HANDLE) -> Result<T> {
        self.opened(crate::card::HeapMemory::over_section(self.card(), hfilemapping.0 as isize)?)
    }

    /// The heap object over processor memory given to the card, described as Direct3D
    /// describes an opened heap.
    fn opened<T: Interface>(&self, memory: std::sync::Arc<crate::card::HeapMemory>) -> Result<T> {
        let desc = D3D12_HEAP_DESC {
            SizeInBytes: memory.size(),
            Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_CUSTOM, CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_BACK, MemoryPoolPreference: D3D12_MEMORY_POOL_L0, CreationNodeMask: 0, VisibleNodeMask: 0 },
            Alignment: crate::card::LINE,
            Flags: D3D12_HEAP_FLAG_SHARED | D3D12_HEAP_FLAG_SHARED_CROSS_ADAPTER,
        };
        ID3D12Heap(Object::new(Kind::Heap { device: self.cast()?, desc, memory: Some(memory) })).cast()
    }
}

/// The Vulkan memory a Direct3D heap of these properties is made of (`vk::Place` says which
/// memory types each kind takes):
/// - D3D12_HEAP_TYPE_DEFAULT: the card's own memory (`Place::Card`: device-local, and a type
///   the processor cannot reach where the card has one).
/// - D3D12_HEAP_TYPE_UPLOAD: memory the processor writes and the card reads (`Place::System`:
///   host-visible and coherent, in system memory where the card has a heap of it, as a
///   discrete card has; else the card's own, as on an integrated one).
/// - D3D12_HEAP_TYPE_READBACK: the same, of a type the processor caches where there is one
///   (`Place::SystemCached`), since the processor reads it.
/// - D3D12_HEAP_TYPE_GPU_UPLOAD: the card's own memory that the processor writes directly
///   (`Place::CardWritable`: device-local, host-visible and coherent, in a heap of the card's own).
/// - D3D12_HEAP_TYPE_CUSTOM, by its page property and pool: not available to the processor
///   (in pool L1, or in L0 as a card with no memory of its own names it:
///   `GetCustomHeapProperties`) is a default heap's memory; write-combined in L0 an upload
///   heap's; write-back in L0 a read-back heap's; either of those two in L1 a GPU upload heap's.
/// Anything else is no heap Direct3D makes: E_INVALIDARG.
///
/// `ONYX_UPLOAD_ON_CARD=1` (a measuring switch, off unless set): upload heaps, and the custom
/// heaps that are theirs, take the card's own memory the processor writes (`Place::CardWritable`,
/// as a GPU upload heap), so the card reads what the processor wrote there from its own memory.
fn place_of(p: &D3D12_HEAP_PROPERTIES) -> Result<vk::Place> {
    static UPLOAD_ON_CARD: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let upload = if *UPLOAD_ON_CARD.get_or_init(|| std::env::var("ONYX_UPLOAD_ON_CARD").as_deref() == Ok("1")) { vk::Place::CardWritable } else { vk::Place::System };
    Ok(match (p.Type, p.CPUPageProperty, p.MemoryPoolPreference) {
        (D3D12_HEAP_TYPE_DEFAULT, ..) => vk::Place::Card,
        (D3D12_HEAP_TYPE_UPLOAD, ..) => upload,
        (D3D12_HEAP_TYPE_READBACK, ..) => vk::Place::SystemCached,
        (D3D12_HEAP_TYPE_GPU_UPLOAD, ..) => vk::Place::CardWritable,
        (D3D12_HEAP_TYPE_CUSTOM, D3D12_CPU_PAGE_PROPERTY_NOT_AVAILABLE, D3D12_MEMORY_POOL_L1 | D3D12_MEMORY_POOL_L0) => vk::Place::Card,
        (D3D12_HEAP_TYPE_CUSTOM, D3D12_CPU_PAGE_PROPERTY_WRITE_COMBINE, D3D12_MEMORY_POOL_L0) => upload,
        (D3D12_HEAP_TYPE_CUSTOM, D3D12_CPU_PAGE_PROPERTY_WRITE_BACK, D3D12_MEMORY_POOL_L0) => vk::Place::SystemCached,
        (D3D12_HEAP_TYPE_CUSTOM, D3D12_CPU_PAGE_PROPERTY_WRITE_COMBINE | D3D12_CPU_PAGE_PROPERTY_WRITE_BACK, D3D12_MEMORY_POOL_L1) => vk::Place::CardWritable,
        _ => return Err(Error::new(E_INVALIDARG, format!("heap type {} with page property {} in pool {} is no heap Direct3D makes", p.Type.0, p.CPUPageProperty.0, p.MemoryPoolPreference.0))),
    })
}

/// Whether a description is a texture's (one, two or three dimensions).
fn is_texture(d: &D3D12_RESOURCE_DESC) -> bool {
    [D3D12_RESOURCE_DIMENSION_TEXTURE1D, D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_DIMENSION_TEXTURE3D].contains(&d.Dimension)
}

/// The description at `pdesc` when it is a buffer's as Direct3D asks one (one row, one
/// element, one level, no format, row-major, one sample, some bytes): E_INVALIDARG when it is
/// not so, or null.
fn buffer_described(pdesc: *const D3D12_RESOURCE_DESC) -> Result<D3D12_RESOURCE_DESC> {
    let Some(d) = (unsafe { pdesc.as_ref() }) else { return Err(Error::new(E_INVALIDARG, "no resource description")) };
    if d.Dimension != D3D12_RESOURCE_DIMENSION_BUFFER {
        return Err(Error::new(E_INVALIDARG, format!("resource dimension {} is no buffer's", d.Dimension.0)));
    }
    let ok = d.Width != 0 && d.Height == 1 && d.DepthOrArraySize == 1 && d.MipLevels == 1 && d.Format.0 == 0 && d.Layout == D3D12_TEXTURE_LAYOUT_ROW_MAJOR && d.SampleDesc.Count == 1 && d.SampleDesc.Quality == 0 && [0, 0x1_0000].contains(&d.Alignment);
    if ok { Ok(*d) } else { Err(Error::new(E_INVALIDARG, format!("not a buffer's description as Direct3D asks it: {d:?}"))) }
}

impl ID3D12Heap {
    /// A heap object as described: the record only, with no memory behind it (CreateHeap makes
    /// the real ones). Only this crate's tests make one.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn made(device: &ID3D12Device, desc: D3D12_HEAP_DESC) -> ID3D12Heap {
        ID3D12Heap(Object::new(Kind::Heap { device: device.clone(), desc, memory: None }))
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
    /// only, with nothing on the card behind it (the device's Create calls make the real
    /// ones). Only this crate's tests make one.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn made(device: &ID3D12Device, desc: D3D12_RESOURCE_DESC, heap: D3D12_HEAP_PROPERTIES, heap_flags: D3D12_HEAP_FLAGS) -> ID3D12Resource {
        ID3D12Resource(Object::new(Kind::Resource { device: device.clone(), desc, heap, heap_flags, buffer: None, texture: None, id: crate::descriptors::Registered::new() }))
    }

    /// The buffer on the card behind the resource; None for a record with nothing behind it.
    pub(crate) fn buffer(&self) -> Option<&crate::card::Buffer> {
        match &self.0.kind {
            Kind::Resource { buffer, .. } => buffer.as_ref(),
            _ => unreachable!("an ID3D12Resource is made over a resource object only"),
        }
    }

    /// The texture on the card behind the resource; None for a buffer and for a record.
    pub(crate) fn texture(&self) -> Option<&crate::card::Texture> {
        match &self.0.kind {
            Kind::Resource { texture, .. } => texture.as_ref(),
            _ => unreachable!("an ID3D12Resource is made over a resource object only"),
        }
    }

    /// The number descriptors name the resource by (`crate::descriptors`).
    pub(crate) fn number(&self) -> u64 {
        match &self.0.kind {
            Kind::Resource { id, .. } => id.number(),
            _ => unreachable!("an ID3D12Resource is made over a resource object only"),
        }
    }

    /// The description the resource was made with (a texture's with its level count filled
    /// in where 0 asked for all of them, as Direct3D gives it back).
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

    /// The address the card reads a buffer at: Vulkan's own address for the buffer
    /// (VK_KHR_buffer_device_address), which is to Vulkan what this address is to Direct3D,
    /// the card's address of the buffer's first byte, good in a program, unique to the buffer
    /// and its bytes, and the same for the buffer's life. It is not the processor's address
    /// of those bytes (Map's answer), as on Windows it is not: the memory crate keeps the two
    /// apart (a home's `gpu` is this address plus an offset). 0, Direct3D's own answer for a
    /// resource with no such address, for a card that gives buffers none and for a resource
    /// with no buffer behind it.
    pub unsafe fn GetGPUVirtualAddress(&self) -> u64 {
        self.buffer().map_or(0, |b| b.gpu())
    }

    /// The processor's address of a buffer's bytes, written to `ppdata`: its heap's mapping
    /// plus its offset in the heap. A heap is mapped whole at the first Map of a buffer in it,
    /// at an address this crate chooses and the card's driver is told (`crate::card` says
    /// which and why: it is how the memory crate's heaps land at the game's addresses), and
    /// stays mapped until the heap is destroyed; a heap over processor memory is that memory.
    /// The read range is advice Vulkan has no use for. E_INVALIDARG for a subresource other
    /// than 0 and for a buffer in card memory the processor cannot reach (a default heap's);
    /// E_OUTOFMEMORY when no address range is free; E_NOTIMPL by name for a resource with no
    /// buffer behind it (a texture's bytes are not mapped: Vulkan gives no address for a
    /// picture's texels, and Direct3D's own texture mappings are not written). `ppdata` is
    /// written on success only.
    pub unsafe fn Map(&self, subresource: u32, _preadrange: Option<*const D3D12_RANGE>, ppdata: Option<*mut *mut c_void>) -> Result<()> {
        let Some(buffer) = self.buffer() else { return Err(Error::not_yet("ID3D12Resource::Map of a resource that is not a buffer on the card")) };
        if subresource != 0 {
            return Err(Error::new(E_INVALIDARG, format!("Map: a buffer has no subresource {subresource}")));
        }
        let at = buffer.address()?;
        if let Some(p) = ppdata.filter(|p| !p.is_null()) {
            unsafe { *p = at as *mut c_void };
        }
        Ok(())
    }

    /// Nothing to do: a heap's mapping stays for the heap's life (Direct3D too keeps a
    /// mapping it has made, and an address Map gave stays good after Unmap there as well), and
    /// the written range is advice Vulkan has no use for, the memory types used being
    /// coherent (what the processor writes is the card's to read with no flush).
    pub unsafe fn Unmap(&self, _subresource: u32, _pwrittenrange: Option<*const D3D12_RANGE>) {}
}

/// Map's slot: the method's work, its answer as a result code. A null `data` asks for no address.
unsafe extern "system" fn slot_map(this: *mut c_void, subresource: u32, range: *const D3D12_RANGE, data: *mut *mut c_void) -> HRESULT {
    let res = unsafe { ID3D12Resource::from_raw_borrowed(&this) }.expect("a resource's table is called on a resource");
    match unsafe { res.Map(subresource, Some(range), Some(data)) } {
        Ok(()) => S_OK,
        Err(e) => e.code(),
    }
}
/// Unmap's slot: the method's (nothing to do).
unsafe extern "system" fn slot_unmap(_this: *mut c_void, _subresource: u32, _range: *const D3D12_RANGE) {}
/// GetGPUVirtualAddress's slot: the method's answer.
unsafe extern "system" fn slot_gpu_address(this: *mut c_void) -> u64 {
    let res = unsafe { ID3D12Resource::from_raw_borrowed(&this) }.expect("a resource's table is called on a resource");
    unsafe { res.GetGPUVirtualAddress() }
}
/// CreateCommittedResource's slot: the method's work, the resource given through the
/// interface asked (`out` null: only checked, S_FALSE, as Direct3D answers that).
unsafe extern "system" fn slot_create_committed_resource(this: *mut c_void, heap: *const D3D12_HEAP_PROPERTIES, flags: D3D12_HEAP_FLAGS, desc: *const D3D12_RESOURCE_DESC, state: D3D12_RESOURCE_STATES, _clear: *const D3D12_CLEAR_VALUE, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    let dev = unsafe { ID3D12Device::from_raw_borrowed(&this) }.expect("a device's table is called on a device");
    match unsafe { dev.committed(heap, flags, desc, crate::work::layout_of_state(state), &[]) } {
        Ok(_) if out.is_null() => HRESULT(1),
        Ok(made) => unsafe { (made.vtable().base__.base__.base__.base__.QueryInterface)(made.as_raw(), iid, out) },
        Err(e) => e.code(),
    }
}

impl ID3D12DescriptorHeap {
    /// The description the descriptor heap was made with.
    pub unsafe fn GetDesc(&self) -> D3D12_DESCRIPTOR_HEAP_DESC {
        match &self.0.kind {
            Kind::DescriptorHeap { desc, .. } => *desc,
            _ => unreachable!("an ID3D12DescriptorHeap is made over a descriptor heap object only"),
        }
    }

    /// The heap's records.
    fn slots(&self) -> &crate::descriptors::Slots {
        match &self.0.kind {
            Kind::DescriptorHeap { slots, .. } => slots,
            _ => unreachable!("an ID3D12DescriptorHeap is made over a descriptor heap object only"),
        }
    }
}

impl ID3D12Fence {
    /// The fence behind the interface.
    pub(crate) fn fence(&self) -> &crate::work::Fence {
        match &self.0.kind {
            Kind::Fence { fence, .. } => fence,
            _ => unreachable!("an ID3D12Fence is made over a fence object only"),
        }
    }

    /// The value the fence last got: from its own Signal at once, from a queue's Signal once
    /// the card was done with everything submitted before it (`crate::work`).
    pub unsafe fn GetCompletedValue(&self) -> u64 {
        self.fence().completed()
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
/// A slot's COM pointer argument read as one of this crate's interfaces, no reference taken.
unsafe fn arg<'a, T: Interface>(raw: &'a *mut c_void) -> Option<&'a T> {
    unsafe { T::from_raw_borrowed(raw) }
}
/// A slot's (count, pointer) argument as a slice; empty for a null pointer.
unsafe fn args<'a, T>(n: u32, p: *const T) -> &'a [T] {
    if p.is_null() || n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(p, n as usize) } }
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
/// The command list's: GetType, which is a record, and what `crate::work::List` records;
/// the rest not yet written over Vulkan.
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
        Kind::Factory | Kind::Adapter { .. } | Kind::Output | Kind::SwapChain { .. } | Kind::AudioEndpoints => &crate::object::ROOT_TABLE,
        Kind::Blob { .. } => root(&crate::Win32::Graphics::Direct3D::BLOB_TABLE),
        Kind::RootSignatureReader { .. } => root(&READER_TABLE),
        Kind::VersionedRootSignatureReader { .. } => root(&VERSIONED_READER_TABLE),
    }
}

/// Every table this crate's objects are made with: how one of them is told from any other
/// COM object in memory (`Object::at`).
pub(crate) fn tables() -> [&'static crate::core::IUnknown_Vtbl; 11] {
    [root(&DEVICE_TABLE), root(&QUEUE_TABLE), root(&ALLOCATOR_TABLE), root(&LIST_TABLE), root(&RESOURCE_TABLE), root(&FENCE_TABLE), root(&CHILD_TABLE), &crate::object::ROOT_TABLE, root(&crate::Win32::Graphics::Direct3D::BLOB_TABLE), root(&READER_TABLE), root(&VERSIONED_READER_TABLE)]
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
// identifiers and what they derive from. Each method in this part says in its own text
// whether it is written (over `crate::work`, `crate::descriptors`, `crate::card`) or NOT YET
// WRITTEN OVER VULKAN: such a one answers E_NOTIMPL naming itself or, where Direct3D's
// signature has no result code, does nothing or answers a zero value (no address, no size,
// nothing completed), and says so once on the error stream (`work::owed`). The same holds
// for the slots of the tables (`*_Vtbl::OURS`).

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
    /// The queue's thread behind the interface; None for a record with nothing behind it.
    pub(crate) fn queue(&self) -> Option<&crate::work::Queue> {
        match &self.0.kind {
            Kind::CommandQueue { queue, .. } => queue.as_ref(),
            _ => unreachable!("an ID3D12CommandQueue is made over a command queue object only"),
        }
    }

    /// The closed lists given to the card, in order, after everything this queue was asked
    /// before (`crate::work::Queue`: the queue's own thread submits them to the card's one
    /// Vulkan queue). The call returns at once, as Direct3D's does. A list that is still open
    /// is left out, and said.
    pub unsafe fn ExecuteCommandLists(&self, ppcommandlists: &[Option<ID3D12CommandList>]) {
        let lists: Vec<&Object> = ppcommandlists.iter().flatten().map(|l| &*l.0).collect();
        if let Some(q) = self.queue() {
            q.execute(&lists);
        }
    }

    /// `pfence` gets `value` once the card is done with all that was submitted before this
    /// call (`crate::work`): a submission of nothing but a Vulkan fence follows the queue's
    /// earlier calls, and the Direct3D fence is written when the card signals it.
    /// E_INVALIDARG for no fence.
    pub unsafe fn Signal<P0>(&self, pfence: P0, value: u64) -> crate::core::Result<()>
    where
        P0: crate::core::Param<ID3D12Fence>,
    {
        let (Some(fence), Some(q)) = (pfence.param(), self.queue()) else { return Err(Error::new(E_INVALIDARG, "ID3D12CommandQueue::Signal: no fence, or a queue with no thread")) };
        q.signal(fence, value);
        Ok(())
    }

    /// The queue's later calls are held until `pfence` has `value`: its thread waits there,
    /// so nothing it is asked afterwards reaches the card before. The call returns at once.
    /// E_INVALIDARG for no fence.
    pub unsafe fn Wait<P0>(&self, pfence: P0, value: u64) -> crate::core::Result<()>
    where
        P0: crate::core::Param<ID3D12Fence>,
    {
        let (Some(fence), Some(q)) = (pfence.param(), self.queue()) else { return Err(Error::new(E_INVALIDARG, "ID3D12CommandQueue::Wait: no fence, or a queue with no thread")) };
        q.wait(fence, value);
        Ok(())
    }

    /// The card's timestamp ticks a second (`crate::queries::frequency`: from Vulkan's
    /// timestampPeriod). DXGI_ERROR_UNSUPPORTED where the queue keeps no timestamps.
    pub unsafe fn GetTimestampFrequency(&self) -> crate::core::Result<u64> {
        crate::queries::frequency(self.card())
    }

    /// The card's timestamp and the processor's QueryPerformanceCounter at one moment
    /// (`crate::queries::calibration`: VK_EXT_calibrated_timestamps with the monotonic clock,
    /// which is what QueryPerformanceCounter counts here, in 100 ns units). The two are written
    /// on success only; DXGI_ERROR_UNSUPPORTED, with the reason, on a card that cannot read its
    /// clock with the monotonic one; E_POINTER for a null place.
    pub unsafe fn GetClockCalibration(&self, pgputimestamp: *mut u64, pcputimestamp: *mut u64) -> crate::core::Result<()> {
        if pgputimestamp.is_null() || pcputimestamp.is_null() {
            return Err(Error::new(crate::Win32::Foundation::E_POINTER, "GetClockCalibration: no place for the timestamps"));
        }
        let (gpu, cpu) = crate::queries::calibration(self.card())?;
        unsafe {
            *pgputimestamp = gpu;
            *pcputimestamp = cpu;
        }
        Ok(())
    }

    /// The card behind the queue's device.
    fn card(&self) -> &std::sync::Arc<vk::Card> {
        self.0.device().expect("a queue has its device").card()
    }
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12CommandQueue_Vtbl {
    pub base__: ID3D12Pageable_Vtbl,
    pub UpdateTileMappings: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, u32, *const D3D12_TILED_RESOURCE_COORDINATE, *const D3D12_TILE_REGION_SIZE, *mut std::ffi::c_void, u32, *const D3D12_TILE_RANGE_FLAGS, *const u32, *const u32, D3D12_TILE_MAPPING_FLAGS),
    pub CopyTileMappings: UnspelledSlot,
    pub ExecuteCommandLists: unsafe extern "system" fn(*mut std::ffi::c_void, u32, *const *mut std::ffi::c_void),
    pub SetMarker: unsafe extern "system" fn(*mut std::ffi::c_void, u32, *const std::ffi::c_void, u32),
    pub BeginEvent: UnspelledSlot,
    pub EndEvent: UnspelledSlot,
    pub Signal: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, u64) -> crate::core::HRESULT,
    pub Wait: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, u64) -> crate::core::HRESULT,
    pub GetTimestampFrequency: unsafe extern "system" fn(*mut std::ffi::c_void, *mut u64) -> crate::core::HRESULT,
    pub GetClockCalibration: unsafe extern "system" fn(*mut std::ffi::c_void, *mut u64, *mut u64) -> crate::core::HRESULT,
    pub GetDesc: unsafe extern "system" fn(*mut std::ffi::c_void, *mut D3D12_COMMAND_QUEUE_DESC) -> *mut D3D12_COMMAND_QUEUE_DESC,
}
impl ID3D12CommandQueue_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Pageable_Vtbl::OURS,
        UpdateTileMappings: not_written!("ID3D12CommandQueue::UpdateTileMappings", (*mut std::ffi::c_void, *mut std::ffi::c_void, u32, *const D3D12_TILED_RESOURCE_COORDINATE, *const D3D12_TILE_REGION_SIZE, *mut std::ffi::c_void, u32, *const D3D12_TILE_RANGE_FLAGS, *const u32, *const u32, D3D12_TILE_MAPPING_FLAGS)),
        CopyTileMappings: unspelled!("ID3D12CommandQueue::CopyTileMappings"),
        ExecuteCommandLists: {
            unsafe extern "system" fn f(this: *mut c_void, n: u32, lists: *const *mut c_void) {
                let q = unsafe { arg::<ID3D12CommandQueue>(&this) }.expect("a queue's table is called on a queue");
                let lists: Vec<&Object> = unsafe { args(n, lists) }.iter().filter_map(|l| unsafe { Object::at(*l) }).collect();
                if let Some(q) = q.queue() {
                    q.execute(&lists);
                }
            }
            f
        },
        SetMarker: not_written!("ID3D12CommandQueue::SetMarker", (*mut std::ffi::c_void, u32, *const std::ffi::c_void, u32)),
        BeginEvent: unspelled!("ID3D12CommandQueue::BeginEvent"),
        EndEvent: unspelled!("ID3D12CommandQueue::EndEvent"),
        Signal: {
            unsafe extern "system" fn f(this: *mut c_void, fence: *mut c_void, value: u64) -> HRESULT {
                let q = unsafe { arg::<ID3D12CommandQueue>(&this) }.expect("a queue's table is called on a queue");
                unsafe { q.Signal(arg::<ID3D12Fence>(&fence), value) }.map_or_else(|e| e.code(), |()| S_OK)
            }
            f
        },
        Wait: {
            unsafe extern "system" fn f(this: *mut c_void, fence: *mut c_void, value: u64) -> HRESULT {
                let q = unsafe { arg::<ID3D12CommandQueue>(&this) }.expect("a queue's table is called on a queue");
                unsafe { q.Wait(arg::<ID3D12Fence>(&fence), value) }.map_or_else(|e| e.code(), |()| S_OK)
            }
            f
        },
        GetTimestampFrequency: {
            unsafe extern "system" fn f(this: *mut c_void, out: *mut u64) -> HRESULT {
                if out.is_null() {
                    return crate::Win32::Foundation::E_POINTER;
                }
                match unsafe { arg::<ID3D12CommandQueue>(&this).expect("a queue's table is called on a queue").GetTimestampFrequency() } {
                    Ok(f) => {
                        unsafe { *out = f };
                        S_OK
                    }
                    Err(e) => e.code(),
                }
            }
            f
        },
        GetClockCalibration: {
            unsafe extern "system" fn f(this: *mut c_void, gpu: *mut u64, cpu: *mut u64) -> HRESULT {
                unsafe { arg::<ID3D12CommandQueue>(&this).expect("a queue's table is called on a queue").GetClockCalibration(gpu, cpu) }.map_or_else(|e| e.code(), |()| S_OK)
            }
            f
        },
        GetDesc: {
            /// The description, written where the caller asks (Direct3D's table returns the
            /// structure through a hidden pointer, which is also the answer).
            unsafe extern "system" fn f(this: *mut c_void, out: *mut D3D12_COMMAND_QUEUE_DESC) -> *mut D3D12_COMMAND_QUEUE_DESC {
                unsafe { *out = arg::<ID3D12CommandQueue>(&this).expect("a queue's table is called on a queue").GetDesc() };
                out
            }
            f
        },
    };
}

interface!(ID3D12CommandAllocator, 0x6102dee4_af59_4b09_b999_b44d73f09b24, kinds: [CommandAllocator], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12Pageable], parent: ID3D12Pageable, vtable: ID3D12CommandAllocator_Vtbl);
impl ID3D12CommandAllocator {
    /// Every command buffer its lists recorded into is free to record again (each list's own,
    /// `work::Allocator::reset`). As Direct3D asks, the card must be done with what was recorded
    /// with the allocator; E_FAIL while a list is still recording with it.
    pub unsafe fn Reset(&self) -> crate::core::Result<()> {
        match &self.0.kind {
            Kind::CommandAllocator { pool, .. } => pool.reset(),
            _ => unreachable!("an ID3D12CommandAllocator is made over a command allocator object only"),
        }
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
        Reset: {
            unsafe extern "system" fn f(this: *mut c_void) -> HRESULT {
                unsafe { arg::<ID3D12CommandAllocator>(&this).expect("an allocator's table is called on an allocator").Reset() }.map_or_else(|e| e.code(), |()| S_OK)
            }
            f
        },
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
    /// The table as this crate answers it: the slots of the interfaces it derives from; Map, Unmap and GetGPUVirtualAddress
    /// as the methods answer them; the others' signatures are not spelled (`object::unspelled`).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Pageable_Vtbl::OURS,
        Map: slot_map,
        Unmap: slot_unmap,
        GetDesc: unspelled!("ID3D12Resource::GetDesc"),
        GetGPUVirtualAddress: slot_gpu_address,
        WriteToSubresource: unspelled!("ID3D12Resource::WriteToSubresource"),
        ReadFromSubresource: unspelled!("ID3D12Resource::ReadFromSubresource"),
        GetHeapProperties: unspelled!("ID3D12Resource::GetHeapProperties"),
    };
}

impl ID3D12Fence {
    /// `hevent` (an event of `win`'s) is set once the fence has `value`, at once when it has
    /// it already. With no event the call itself returns only then, as Direct3D's does.
    pub unsafe fn SetEventOnCompletion(&self, value: u64, hevent: super::super::Foundation::HANDLE) -> crate::core::Result<()> {
        self.fence().on_completion(value, hevent.0 as isize);
        Ok(())
    }

    /// The fence gets `value` now, from the processor's side: the events waiting for a value
    /// it then has are set.
    pub unsafe fn Signal(&self, value: u64) -> crate::core::Result<()> {
        self.fence().signal_now(value);
        Ok(())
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
    /// The table as this crate answers it: the slots of the interfaces it derives from; GetCompletedValue and Signal as
    /// the methods answer them; SetEventOnCompletion's signature is not spelled (`object::unspelled`: the method is written).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Pageable_Vtbl::OURS,
        GetCompletedValue: {
            unsafe extern "system" fn f(this: *mut c_void) -> u64 {
                unsafe { arg::<ID3D12Fence>(&this).expect("a fence's table is called on a fence").GetCompletedValue() }
            }
            f
        },
        SetEventOnCompletion: unspelled!("ID3D12Fence::SetEventOnCompletion"),
        Signal: {
            unsafe extern "system" fn f(this: *mut c_void, value: u64) -> HRESULT {
                unsafe { arg::<ID3D12Fence>(&this).expect("a fence's table is called on a fence").Signal(value) }.map_or_else(|e| e.code(), |()| S_OK)
            }
            f
        },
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
        GetType: not_written!("ID3D12CommandList::GetType", (*mut std::ffi::c_void) -> D3D12_COMMAND_LIST_TYPE),
    };
}

interface!(ID3D12GraphicsCommandList, 0x5b160d0f_ac1b_4185_8ba8_b3ae42a5a455, kinds: [CommandList], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12CommandList], parent: ID3D12CommandList, vtable: ID3D12GraphicsCommandList_Vtbl);
impl ID3D12GraphicsCommandList {
    /// What records the list's calls; None for a record with nothing behind it (its calls
    /// then do nothing: only this crate's tests make such a list).
    pub(crate) fn list(&self) -> Option<&crate::work::List> {
        match &self.0.kind {
            Kind::CommandList { list, .. } => list.as_ref(),
            _ => unreachable!("an ID3D12GraphicsCommandList is made over a command list object only"),
        }
    }

    /// The recording ends: the list's Vulkan command buffer is complete and can be executed.
    /// E_FAIL for a list that is closed already.
    pub unsafe fn Close(&self) -> crate::core::Result<()> {
        self.list().ok_or_else(|| Error::not_yet("ID3D12GraphicsCommandList::Close of a list that records nothing"))?.close()
    }

    /// The list records anew, into a fresh command buffer of `pallocator`, with nothing set
    /// but the initial pipeline (kept: `crate::work::State`). E_FAIL for a list that is still
    /// open, E_INVALIDARG for no allocator.
    pub unsafe fn Reset<P0, P1>(&self, pallocator: P0, pinitialstate: P1) -> crate::core::Result<()>
    where
        P0: crate::core::Param<ID3D12CommandAllocator>,
        P1: crate::core::Param<ID3D12PipelineState>,
    {
        let Some(allocator) = pallocator.param() else { return Err(Error::new(E_INVALIDARG, "ID3D12GraphicsCommandList::Reset: no allocator")) };
        self.list().ok_or_else(|| Error::not_yet("ID3D12GraphicsCommandList::Reset of a list that records nothing"))?.reset(allocator, pinitialstate.param())
    }

    /// Transitions, aliasing and unordered-access barriers (`crate::work::List::resource_barrier`:
    /// a texture's transition is its move between the layouts of the two states; every
    /// barrier orders what was recorded before it against what comes after).
    pub unsafe fn ResourceBarrier(&self, pbarriers: &[D3D12_RESOURCE_BARRIER]) {
        if let Some(l) = self.list() {
            l.resource_barrier(pbarriers);
        }
    }

    /// A box of one subresource copied to a place in another: between two textures, or
    /// between a texture and a buffer laid out by a footprint (`crate::work::List::copy_texture_region`).
    pub unsafe fn CopyTextureRegion(&self, pdst: *const D3D12_TEXTURE_COPY_LOCATION, dstx: u32, dsty: u32, dstz: u32, psrc: *const D3D12_TEXTURE_COPY_LOCATION, psrcbox: Option<*const D3D12_BOX>) {
        if let (Some(l), Some(dst), Some(src)) = (self.list(), unsafe { pdst.as_ref() }, unsafe { psrc.as_ref() }) {
            l.copy_texture_region(dst, (dstx, dsty, dstz), src, psrcbox.and_then(|b| unsafe { b.as_ref() }));
        }
    }

    /// The whole of a render-target view set to a colour (`crate::work::List::clear_render_target`).
    /// A clear of rectangles is not yet written: it does nothing, and says so once.
    pub unsafe fn ClearRenderTargetView(&self, rendertargetview: D3D12_CPU_DESCRIPTOR_HANDLE, colorrgba: &[f32; 4], prects: Option<&[super::super::Foundation::RECT]>) {
        if let Some(l) = self.list() {
            l.clear_render_target(rendertargetview, colorrgba, prects.unwrap_or(&[]));
        }
    }

    /// An occlusion query begins counting (`crate::queries`).
    pub unsafe fn BeginQuery<P0>(&self, pqueryheap: P0, r#type: D3D12_QUERY_TYPE, index: u32)
    where
        P0: crate::core::Param<ID3D12QueryHeap>,
    {
        if let (Some(l), Some(h)) = (self.list(), pqueryheap.param()) {
            l.begin_query(&h, r#type, index);
        }
    }

    /// An occlusion query ends, or a timestamp is written (`crate::queries`).
    pub unsafe fn EndQuery<P0>(&self, pqueryheap: P0, r#type: D3D12_QUERY_TYPE, index: u32)
    where
        P0: crate::core::Param<ID3D12QueryHeap>,
    {
        if let (Some(l), Some(h)) = (self.list(), pqueryheap.param()) {
            l.end_query(&h, r#type, index);
        }
    }

    /// Queries' values copied into a buffer, 64 bits each (`crate::queries`).
    pub unsafe fn ResolveQueryData<P0, P4>(&self, pqueryheap: P0, r#type: D3D12_QUERY_TYPE, startindex: u32, numqueries: u32, pdestinationbuffer: P4, aligneddestinationbufferoffset: u64)
    where
        P0: crate::core::Param<ID3D12QueryHeap>,
        P4: crate::core::Param<ID3D12Resource>,
    {
        if let (Some(l), Some(h), Some(b)) = (self.list(), pqueryheap.param(), pdestinationbuffer.param()) {
            l.resolve_queries(&h, r#type, startindex, numqueries, &b, aligneddestinationbufferoffset);
        }
    }

    /// All of one resource copied to another like it: a buffer's bytes, or every subresource
    /// of a texture (`crate::work::List::copy_resource`).
    pub unsafe fn CopyResource<P0, P1>(&self, pdstresource: P0, psrcresource: P1)
    where
        P0: crate::core::Param<ID3D12Resource>,
        P1: crate::core::Param<ID3D12Resource>,
    {
        if let (Some(l), Some(dst), Some(src)) = (self.list(), pdstresource.param(), psrcresource.param()) {
            l.copy_resource(&dst, &src);
        }
    }

    /// Bytes copied from one buffer to another (vkCmdCopyBuffer).
    pub unsafe fn CopyBufferRegion<P0, P2>(&self, pdstbuffer: P0, dstoffset: u64, psrcbuffer: P2, srcoffset: u64, numbytes: u64)
    where
        P0: crate::core::Param<ID3D12Resource>,
        P2: crate::core::Param<ID3D12Resource>,
    {
        if let (Some(l), Some(dst), Some(src)) = (self.list(), pdstbuffer.param(), psrcbuffer.param()) {
            l.copy_buffer(&dst, dstoffset, &src, srcoffset, numbytes);
        }
    }

    /// The graphics root signature, kept in the list (`crate::work::State`; a different one
    /// leaves no root argument set).
    pub unsafe fn SetGraphicsRootSignature<P0>(&self, prootsignature: P0)
    where
        P0: crate::core::Param<ID3D12RootSignature>,
    {
        if let Some(l) = self.list() {
            l.set_root(false, prootsignature.param());
        }
    }

    /// The pipeline, kept in the list (`crate::work::State`).
    pub unsafe fn SetPipelineState<P0>(&self, ppipelinestate: P0)
    where
        P0: crate::core::Param<ID3D12PipelineState>,
    {
        if let Some(l) = self.list() {
            l.set_pipeline(ppipelinestate.param());
        }
    }

    /// The viewports, kept in the list (`crate::work::State`).
    pub unsafe fn RSSetViewports(&self, pviewports: &[D3D12_VIEWPORT]) {
        if let Some(l) = self.list() {
            l.set_viewports(pviewports);
        }
    }

    /// The scissor rectangles, kept in the list (`crate::work::State`).
    pub unsafe fn RSSetScissorRects(&self, prects: &[super::super::Foundation::RECT]) {
        if let Some(l) = self.list() {
            l.set_scissors(prects);
        }
    }

    /// The primitive topology, kept in the list (`crate::work::State`).
    pub unsafe fn IASetPrimitiveTopology(&self, primitivetopology: super::Direct3D::D3D_PRIMITIVE_TOPOLOGY) {
        if let Some(l) = self.list() {
            l.set_topology(primitivetopology);
        }
    }

    /// A graphics root unordered-access view's address, kept in the list (`crate::work::State`).
    pub unsafe fn SetGraphicsRootUnorderedAccessView(&self, rootparameterindex: u32, bufferlocation: u64) {
        if let Some(l) = self.list() {
            l.set_arg(false, rootparameterindex, crate::work::Arg::View(bufferlocation));
        }
    }

    /// Draws or dispatches whose arguments the card reads from a buffer (`crate::work`'s
    /// draw.rs: a signature of one draw, indexed draw, dispatch or mesh dispatch is Vulkan's
    /// indirect call of that kind; any other is left out, and said).
    pub unsafe fn ExecuteIndirect<P0, P2, P4>(&self, pcommandsignature: P0, maxcommandcount: u32, pargumentbuffer: P2, argumentbufferoffset: u64, pcountbuffer: P4, countbufferoffset: u64)
    where
        P0: crate::core::Param<ID3D12CommandSignature>,
        P2: crate::core::Param<ID3D12Resource>,
        P4: crate::core::Param<ID3D12Resource>,
    {
        if let (Some(l), Some(sig), Some(args)) = (self.list(), pcommandsignature.param(), pargumentbuffer.param()) {
            let count = pcountbuffer.param();
            l.execute_indirect(sig.signature(), maxcommandcount, &args, argumentbufferoffset, count.as_ref().map(|c| (c, countbufferoffset)));
        }
    }

    /// The render targets and the depth-stencil view: each record read now, as Direct3D reads
    /// them at the call (`crate::work::List::set_targets`), from the handles given or, with
    /// `single`, from the range starting at the first.
    pub unsafe fn OMSetRenderTargets(&self, numrendertargetdescriptors: u32, prendertargetdescriptors: Option<*const D3D12_CPU_DESCRIPTOR_HANDLE>, rtssinglehandletodescriptorrange: impl Into<crate::core::BOOL>, pdepthstencildescriptor: Option<*const D3D12_CPU_DESCRIPTOR_HANDLE>) {
        if let Some(l) = self.list() {
            let depth = pdepthstencildescriptor.and_then(|d| unsafe { d.as_ref() }).copied();
            l.set_targets(numrendertargetdescriptors, prendertargetdescriptors.unwrap_or(std::ptr::null()), rtssinglehandletodescriptorrange.into().as_bool(), depth);
        }
    }

    /// The index buffer (none: unbound), kept in the list (`crate::work::State`).
    pub unsafe fn IASetIndexBuffer(&self, pview: Option<*const D3D12_INDEX_BUFFER_VIEW>) {
        if let Some(l) = self.list() {
            l.set_index_buffer(pview.and_then(|v| unsafe { v.as_ref() }).copied());
        }
    }

    /// The compute root signature, kept in the list (`crate::work::State`; a different one
    /// leaves no root argument set).
    pub unsafe fn SetComputeRootSignature<P0>(&self, prootsignature: P0)
    where
        P0: crate::core::Param<ID3D12RootSignature>,
    {
        if let Some(l) = self.list() {
            l.set_root(true, prootsignature.param());
        }
    }

    /// A compute root unordered-access view's address, kept in the list (`crate::work::State`).
    pub unsafe fn SetComputeRootUnorderedAccessView(&self, rootparameterindex: u32, bufferlocation: u64) {
        if let Some(l) = self.list() {
            l.set_arg(true, rootparameterindex, crate::work::Arg::View(bufferlocation));
        }
    }

    /// A draw (`crate::work`'s draw.rs: the list's state given to Vulkan, then vkCmdDraw).
    pub unsafe fn DrawInstanced(&self, vertexcountperinstance: u32, instancecount: u32, startvertexlocation: u32, startinstancelocation: u32) {
        if let Some(l) = self.list() {
            l.draw(crate::work::Draw::Plain { vertices: vertexcountperinstance, instances: instancecount, first_vertex: startvertexlocation, first_instance: startinstancelocation });
        }
    }

    /// An indexed draw (vkCmdDrawIndexed, as DrawInstanced).
    pub unsafe fn DrawIndexedInstanced(&self, indexcountperinstance: u32, instancecount: u32, startindexlocation: u32, basevertexlocation: i32, startinstancelocation: u32) {
        if let Some(l) = self.list() {
            l.draw(crate::work::Draw::Indexed { indices: indexcountperinstance, instances: instancecount, first_index: startindexlocation, base_vertex: basevertexlocation, first_instance: startinstancelocation });
        }
    }

    /// A dispatch (the compute state given to Vulkan, then vkCmdDispatch).
    pub unsafe fn Dispatch(&self, threadgroupcountx: u32, threadgroupcounty: u32, threadgroupcountz: u32) {
        if let Some(l) = self.list() {
            l.dispatch([threadgroupcountx, threadgroupcounty, threadgroupcountz], None);
        }
    }

    /// The whole of a depth-stencil view's depth, stencil or both set to a value
    /// (`crate::work::List::clear_depth_stencil`). A clear of rectangles is not yet written:
    /// it does nothing, and says so once.
    pub unsafe fn ClearDepthStencilView(&self, depthstencilview: D3D12_CPU_DESCRIPTOR_HANDLE, clearflags: D3D12_CLEAR_FLAGS, depth: f32, stencil: u8, prects: Option<&[super::super::Foundation::RECT]>) {
        if let Some(l) = self.list() {
            l.clear_depth_stencil(depthstencilview, clearflags, depth, stencil, prects.unwrap_or(&[]));
        }
    }

    /// The shader-visible descriptor heaps, kept in the list (`crate::work::State`).
    pub unsafe fn SetDescriptorHeaps(&self, ppdescriptorheaps: &[Option<ID3D12DescriptorHeap>]) {
        if let Some(l) = self.list() {
            l.set_heaps(ppdescriptorheaps);
        }
    }

    /// Not yet written over Vulkan: nothing is done.
    pub unsafe fn ClearUnorderedAccessViewUint<P2>(&self, _viewgpuhandleincurrentheap: D3D12_GPU_DESCRIPTOR_HANDLE, _viewcpuhandle: D3D12_CPU_DESCRIPTOR_HANDLE, _presource: P2, _values: &[u32; 4], _prects: &[super::super::Foundation::RECT])
    where
        P2: crate::core::Param<ID3D12Resource>,
    {
        crate::work::owed!("ID3D12GraphicsCommandList::ClearUnorderedAccessViewUint");
    }

    /// Compute root constants, kept in the list (`crate::work::State`).
    pub unsafe fn SetComputeRoot32BitConstants(&self, rootparameterindex: u32, num32bitvaluestoset: u32, psrcdata: *const std::ffi::c_void, destoffsetin32bitvalues: u32) {
        if let Some(l) = self.list() {
            l.set_constants(true, rootparameterindex, destoffsetin32bitvalues, unsafe { args(num32bitvaluestoset, psrcdata as *const u32) });
        }
    }

    /// A compute root constant, kept in the list (`crate::work::State`).
    pub unsafe fn SetComputeRoot32BitConstant(&self, rootparameterindex: u32, srcdata: u32, destoffsetin32bitvalues: u32) {
        if let Some(l) = self.list() {
            l.set_constants(true, rootparameterindex, destoffsetin32bitvalues, &[srcdata]);
        }
    }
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
    pub BeginEvent: unsafe extern "system" fn(*mut std::ffi::c_void, u32, *const std::ffi::c_void, u32),
    pub EndEvent: unsafe extern "system" fn(*mut std::ffi::c_void),
    pub ExecuteIndirect: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, u32, *mut std::ffi::c_void, u64, *mut std::ffi::c_void, u64),
}
/// The command list at a table slot's `this`.
unsafe fn list_at<'a>(this: &'a *mut c_void) -> &'a ID3D12GraphicsCommandList {
    unsafe { arg::<ID3D12GraphicsCommandList>(this) }.expect("a command list's table is called on a command list")
}

impl ID3D12GraphicsCommandList_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from; Close, Reset, the copies, the
    /// barriers, the two clears and the queries as the methods answer them (`crate::work::List`, `crate::queries`); the
    /// state calls and markers, kept in the list (`crate::work::State`); every other slot of its own not yet written
    /// over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12CommandList_Vtbl::OURS,
        Close: {
            unsafe extern "system" fn f(this: *mut c_void) -> HRESULT {
                unsafe { list_at(&this).Close() }.map_or_else(|e| e.code(), |()| S_OK)
            }
            f
        },
        Reset: {
            unsafe extern "system" fn f(this: *mut c_void, allocator: *mut c_void, pipeline: *mut c_void) -> HRESULT {
                unsafe { list_at(&this).Reset(arg::<ID3D12CommandAllocator>(&allocator), arg::<ID3D12PipelineState>(&pipeline)) }.map_or_else(|e| e.code(), |()| S_OK)
            }
            f
        },
        ClearState: unspelled!("ID3D12GraphicsCommandList::ClearState"),
        DrawInstanced: {
            unsafe extern "system" fn f(this: *mut c_void, vertices: u32, instances: u32, first_vertex: u32, first_instance: u32) {
                unsafe { list_at(&this).DrawInstanced(vertices, instances, first_vertex, first_instance) }
            }
            f
        },
        DrawIndexedInstanced: {
            unsafe extern "system" fn f(this: *mut c_void, indices: u32, instances: u32, first_index: u32, base_vertex: i32, first_instance: u32) {
                unsafe { list_at(&this).DrawIndexedInstanced(indices, instances, first_index, base_vertex, first_instance) }
            }
            f
        },
        Dispatch: {
            unsafe extern "system" fn f(this: *mut c_void, x: u32, y: u32, z: u32) {
                unsafe { list_at(&this).Dispatch(x, y, z) }
            }
            f
        },
        CopyBufferRegion: {
            unsafe extern "system" fn f(this: *mut c_void, dst: *mut c_void, dst_offset: u64, src: *mut c_void, src_offset: u64, bytes: u64) {
                unsafe { list_at(&this).CopyBufferRegion(arg::<ID3D12Resource>(&dst), dst_offset, arg::<ID3D12Resource>(&src), src_offset, bytes) }
            }
            f
        },
        CopyTextureRegion: {
            unsafe extern "system" fn f(this: *mut c_void, dst: *const D3D12_TEXTURE_COPY_LOCATION, x: u32, y: u32, z: u32, src: *const D3D12_TEXTURE_COPY_LOCATION, src_box: *const D3D12_BOX) {
                unsafe { list_at(&this).CopyTextureRegion(dst, x, y, z, src, Some(src_box)) }
            }
            f
        },
        CopyResource: {
            unsafe extern "system" fn f(this: *mut c_void, dst: *mut c_void, src: *mut c_void) {
                unsafe { list_at(&this).CopyResource(arg::<ID3D12Resource>(&dst), arg::<ID3D12Resource>(&src)) }
            }
            f
        },
        CopyTiles: unspelled!("ID3D12GraphicsCommandList::CopyTiles"),
        ResolveSubresource: {
            /// A multisampled subresource resolved into another (`crate::work::List::resolve`).
            unsafe extern "system" fn f(this: *mut c_void, dst: *mut c_void, dst_sub: u32, src: *mut c_void, src_sub: u32, format: super::Dxgi::Common::DXGI_FORMAT) {
                if let (Some(l), Some(d), Some(s)) = (unsafe { list_at(&this) }.list(), unsafe { arg::<ID3D12Resource>(&dst) }, unsafe { arg::<ID3D12Resource>(&src) }) {
                    l.resolve(d, dst_sub, s, src_sub, format);
                }
            }
            f
        },
        IASetPrimitiveTopology: {
            unsafe extern "system" fn f(this: *mut c_void, topology: super::Direct3D::D3D_PRIMITIVE_TOPOLOGY) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_topology(topology) }
            }
            f
        },
        RSSetViewports: {
            unsafe extern "system" fn f(this: *mut c_void, n: u32, viewports: *const D3D12_VIEWPORT) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_viewports(unsafe { args(n, viewports) }) }
            }
            f
        },
        RSSetScissorRects: {
            unsafe extern "system" fn f(this: *mut c_void, n: u32, rects: *const RECT) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_scissors(unsafe { args(n, rects) }) }
            }
            f
        },
        OMSetBlendFactor: {
            unsafe extern "system" fn f(this: *mut c_void, factor: *const f32) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_blend_factor(unsafe { (factor as *const [f32; 4]).as_ref() }.copied()) }
            }
            f
        },
        OMSetStencilRef: {
            unsafe extern "system" fn f(this: *mut c_void, value: u32) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_stencil_ref(value) }
            }
            f
        },
        SetPipelineState: {
            unsafe extern "system" fn f(this: *mut c_void, pipeline: *mut c_void) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_pipeline(unsafe { arg::<ID3D12PipelineState>(&pipeline) }.cloned()) }
            }
            f
        },
        ResourceBarrier: {
            unsafe extern "system" fn f(this: *mut c_void, n: u32, barriers: *const D3D12_RESOURCE_BARRIER) {
                unsafe { list_at(&this).ResourceBarrier(args(n, barriers)) }
            }
            f
        },
        ExecuteBundle: unspelled!("ID3D12GraphicsCommandList::ExecuteBundle"),
        SetDescriptorHeaps: {
            unsafe extern "system" fn f(this: *mut c_void, n: u32, heaps: *const *mut c_void) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_heaps(&unsafe { args(n, heaps) }.iter().map(|h| unsafe { arg::<ID3D12DescriptorHeap>(h) }.cloned()).collect::<Vec<_>>()) }
            }
            f
        },
        SetComputeRootSignature: {
            unsafe extern "system" fn f(this: *mut c_void, root: *mut c_void) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_root(true, unsafe { arg::<ID3D12RootSignature>(&root) }.cloned()) }
            }
            f
        },
        SetGraphicsRootSignature: {
            unsafe extern "system" fn f(this: *mut c_void, root: *mut c_void) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_root(false, unsafe { arg::<ID3D12RootSignature>(&root) }.cloned()) }
            }
            f
        },
        SetComputeRootDescriptorTable: {
            unsafe extern "system" fn f(this: *mut c_void, index: u32, table: D3D12_GPU_DESCRIPTOR_HANDLE) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_arg(true, index, crate::work::Arg::Table(table.ptr)) }
            }
            f
        },
        SetGraphicsRootDescriptorTable: {
            unsafe extern "system" fn f(this: *mut c_void, index: u32, table: D3D12_GPU_DESCRIPTOR_HANDLE) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_arg(false, index, crate::work::Arg::Table(table.ptr)) }
            }
            f
        },
        SetComputeRoot32BitConstant: {
            unsafe extern "system" fn f(this: *mut c_void, index: u32, value: u32, offset: u32) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_constants(true, index, offset, &[value]) }
            }
            f
        },
        SetGraphicsRoot32BitConstant: {
            unsafe extern "system" fn f(this: *mut c_void, index: u32, value: u32, offset: u32) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_constants(false, index, offset, &[value]) }
            }
            f
        },
        SetComputeRoot32BitConstants: {
            unsafe extern "system" fn f(this: *mut c_void, index: u32, n: u32, values: *const c_void, offset: u32) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_constants(true, index, offset, unsafe { args(n, values as *const u32) }) }
            }
            f
        },
        SetGraphicsRoot32BitConstants: {
            unsafe extern "system" fn f(this: *mut c_void, index: u32, n: u32, values: *const c_void, offset: u32) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_constants(false, index, offset, unsafe { args(n, values as *const u32) }) }
            }
            f
        },
        SetComputeRootConstantBufferView: {
            unsafe extern "system" fn f(this: *mut c_void, index: u32, at: u64) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_arg(true, index, crate::work::Arg::View(at)) }
            }
            f
        },
        SetGraphicsRootConstantBufferView: {
            unsafe extern "system" fn f(this: *mut c_void, index: u32, at: u64) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_arg(false, index, crate::work::Arg::View(at)) }
            }
            f
        },
        SetComputeRootShaderResourceView: {
            unsafe extern "system" fn f(this: *mut c_void, index: u32, at: u64) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_arg(true, index, crate::work::Arg::View(at)) }
            }
            f
        },
        SetGraphicsRootShaderResourceView: {
            unsafe extern "system" fn f(this: *mut c_void, index: u32, at: u64) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_arg(false, index, crate::work::Arg::View(at)) }
            }
            f
        },
        SetComputeRootUnorderedAccessView: {
            unsafe extern "system" fn f(this: *mut c_void, index: u32, at: u64) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_arg(true, index, crate::work::Arg::View(at)) }
            }
            f
        },
        SetGraphicsRootUnorderedAccessView: {
            unsafe extern "system" fn f(this: *mut c_void, index: u32, at: u64) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_arg(false, index, crate::work::Arg::View(at)) }
            }
            f
        },
        IASetIndexBuffer: {
            unsafe extern "system" fn f(this: *mut c_void, view: *const D3D12_INDEX_BUFFER_VIEW) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_index_buffer(unsafe { view.as_ref() }.copied()) }
            }
            f
        },
        IASetVertexBuffers: {
            unsafe extern "system" fn f(this: *mut c_void, start: u32, n: u32, views: *const D3D12_VERTEX_BUFFER_VIEW) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_vertex_buffers(start, n, (!views.is_null()).then(|| unsafe { args(n, views) })) }
            }
            f
        },
        SOSetTargets: unspelled!("ID3D12GraphicsCommandList::SOSetTargets"),
        OMSetRenderTargets: {
            unsafe extern "system" fn f(this: *mut c_void, n: u32, targets: *const D3D12_CPU_DESCRIPTOR_HANDLE, single: crate::core::BOOL, depth: *const D3D12_CPU_DESCRIPTOR_HANDLE) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.set_targets(n, targets, single.as_bool(), unsafe { depth.as_ref() }.copied()) }
            }
            f
        },
        ClearDepthStencilView: {
            unsafe extern "system" fn f(this: *mut c_void, view: D3D12_CPU_DESCRIPTOR_HANDLE, flags: D3D12_CLEAR_FLAGS, depth: f32, stencil: u8, n: u32, rects: *const RECT) {
                unsafe { list_at(&this).ClearDepthStencilView(view, flags, depth, stencil, Some(args(n, rects))) }
            }
            f
        },
        ClearRenderTargetView: {
            unsafe extern "system" fn f(this: *mut c_void, view: D3D12_CPU_DESCRIPTOR_HANDLE, colour: *const f32, n: u32, rects: *const RECT) {
                if let Some(colour) = unsafe { (colour as *const [f32; 4]).as_ref() } {
                    unsafe { list_at(&this).ClearRenderTargetView(view, colour, Some(args(n, rects))) }
                }
            }
            f
        },
        ClearUnorderedAccessViewUint: unspelled!("ID3D12GraphicsCommandList::ClearUnorderedAccessViewUint"),
        ClearUnorderedAccessViewFloat: unspelled!("ID3D12GraphicsCommandList::ClearUnorderedAccessViewFloat"),
        DiscardResource: unspelled!("ID3D12GraphicsCommandList::DiscardResource"),
        BeginQuery: {
            unsafe extern "system" fn f(this: *mut c_void, heap: *mut c_void, ty: D3D12_QUERY_TYPE, index: u32) {
                unsafe { list_at(&this).BeginQuery(arg::<ID3D12QueryHeap>(&heap), ty, index) }
            }
            f
        },
        EndQuery: {
            unsafe extern "system" fn f(this: *mut c_void, heap: *mut c_void, ty: D3D12_QUERY_TYPE, index: u32) {
                unsafe { list_at(&this).EndQuery(arg::<ID3D12QueryHeap>(&heap), ty, index) }
            }
            f
        },
        ResolveQueryData: {
            unsafe extern "system" fn f(this: *mut c_void, heap: *mut c_void, ty: D3D12_QUERY_TYPE, first: u32, n: u32, buffer: *mut c_void, offset: u64) {
                unsafe { list_at(&this).ResolveQueryData(arg::<ID3D12QueryHeap>(&heap), ty, first, n, arg::<ID3D12Resource>(&buffer), offset) }
            }
            f
        },
        SetPredication: unspelled!("ID3D12GraphicsCommandList::SetPredication"),
        SetMarker: {
            unsafe extern "system" fn f(this: *mut c_void, _metadata: u32, data: *const c_void, size: u32) {
                if let Some(l) = unsafe { list_at(&this) }.list() { unsafe { l.marker(data, size) } }
            }
            f
        },
        BeginEvent: {
            unsafe extern "system" fn f(this: *mut c_void, _metadata: u32, data: *const c_void, size: u32) {
                if let Some(l) = unsafe { list_at(&this) }.list() { unsafe { l.begin_event(data, size) } }
            }
            f
        },
        EndEvent: {
            unsafe extern "system" fn f(this: *mut c_void) {
                if let Some(l) = unsafe { list_at(&this) }.list() { l.end_event() }
            }
            f
        },
        ExecuteIndirect: {
            unsafe extern "system" fn f(this: *mut c_void, signature: *mut c_void, max: u32, arguments: *mut c_void, offset: u64, count: *mut c_void, count_offset: u64) {
                unsafe { list_at(&this).ExecuteIndirect(arg::<ID3D12CommandSignature>(&signature), max, arg::<ID3D12Resource>(&arguments), offset, arg::<ID3D12Resource>(&count), count_offset) }
            }
            f
        },
    };
}

interface!(ID3D12GraphicsCommandList1, 0x553103fb_1fe7_4557_bb38_946d7d0e7ca7, kinds: [CommandList], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12CommandList, ID3D12GraphicsCommandList], parent: ID3D12GraphicsCommandList, vtable: ID3D12GraphicsCommandList1_Vtbl);
impl ID3D12GraphicsCommandList1 {
    /// The depth bounds, kept in the list (`crate::work::State`).
    pub unsafe fn OMSetDepthBounds(&self, min: f32, max: f32) {
        if let Some(l) = self.list() {
            l.set_depth_bounds(min, max);
        }
    }
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12GraphicsCommandList1_Vtbl {
    pub base__: ID3D12GraphicsCommandList_Vtbl,
    pub AtomicCopyBufferUINT: UnspelledSlot,
    pub AtomicCopyBufferUINT64: UnspelledSlot,
    pub OMSetDepthBounds: unsafe extern "system" fn(*mut std::ffi::c_void, f32, f32),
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
        OMSetDepthBounds: {
            unsafe extern "system" fn f(this: *mut c_void, min: f32, max: f32) {
                if let Some(l) = unsafe { list_at(&this) }.list() {
                    l.set_depth_bounds(min, max)
                }
            }
            f
        },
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
    pub BuildRaytracingAccelerationStructure: unsafe extern "system" fn(*mut std::ffi::c_void, *const D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC, u32, *const D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC),
    pub EmitRaytracingAccelerationStructurePostbuildInfo: unsafe extern "system" fn(*mut std::ffi::c_void, *const D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC, u32, *const u64),
    pub CopyRaytracingAccelerationStructure: unsafe extern "system" fn(*mut std::ffi::c_void, u64, u64, D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE),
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
        BuildRaytracingAccelerationStructure: not_written!("ID3D12GraphicsCommandList4::BuildRaytracingAccelerationStructure", (*mut std::ffi::c_void, *const D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC, u32, *const D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC)),
        EmitRaytracingAccelerationStructurePostbuildInfo: not_written!("ID3D12GraphicsCommandList4::EmitRaytracingAccelerationStructurePostbuildInfo", (*mut std::ffi::c_void, *const D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC, u32, *const u64)),
        CopyRaytracingAccelerationStructure: not_written!("ID3D12GraphicsCommandList4::CopyRaytracingAccelerationStructure", (*mut std::ffi::c_void, u64, u64, D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE)),
        SetPipelineState1: unspelled!("ID3D12GraphicsCommandList4::SetPipelineState1"),
        DispatchRays: unspelled!("ID3D12GraphicsCommandList4::DispatchRays"),
    };
}

interface!(ID3D12GraphicsCommandList5, 0x55050859_4024_474c_87f5_6472eaee44ea, kinds: [CommandList], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12CommandList, ID3D12GraphicsCommandList, ID3D12GraphicsCommandList1, ID3D12GraphicsCommandList2, ID3D12GraphicsCommandList3, ID3D12GraphicsCommandList4], parent: ID3D12GraphicsCommandList4, vtable: ID3D12GraphicsCommandList5_Vtbl);
impl ID3D12GraphicsCommandList5 {
    /// The shading rate and its two combiners, kept in the list (`crate::work::State`).
    pub unsafe fn RSSetShadingRate(&self, baseshadingrate: D3D12_SHADING_RATE, combiners: Option<*const D3D12_SHADING_RATE_COMBINER>) {
        if let Some(l) = self.list() {
            l.set_shading_rate(baseshadingrate, combiners.filter(|c| !c.is_null()).map(|c| unsafe { *(c as *const [D3D12_SHADING_RATE_COMBINER; 2]) }));
        }
    }
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12GraphicsCommandList5_Vtbl {
    pub base__: ID3D12GraphicsCommandList4_Vtbl,
    pub RSSetShadingRate: unsafe extern "system" fn(*mut std::ffi::c_void, D3D12_SHADING_RATE, *const D3D12_SHADING_RATE_COMBINER),
    pub RSSetShadingRateImage: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void),
}
impl ID3D12GraphicsCommandList5_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from, and every slot of its own not yet
    /// written over Vulkan (`object::not_written`; `object::unspelled` where the signature is not spelled).
    pub(crate) const OURS: Self = Self {
        base__: ID3D12GraphicsCommandList4_Vtbl::OURS,
        RSSetShadingRate: {
            unsafe extern "system" fn f(this: *mut c_void, rate: D3D12_SHADING_RATE, combiners: *const D3D12_SHADING_RATE_COMBINER) {
                unsafe { list_at(&this).cast::<ID3D12GraphicsCommandList5>().expect("a list is a fifth list").RSSetShadingRate(rate, Some(combiners)) }
            }
            f
        },
        RSSetShadingRateImage: not_written!("ID3D12GraphicsCommandList5::RSSetShadingRateImage", (*mut std::ffi::c_void, *mut std::ffi::c_void)),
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
        DispatchMesh: {
            /// A mesh pipeline's dispatch (vkCmdDrawMeshTasksEXT, as DrawInstanced).
            unsafe extern "system" fn f(this: *mut c_void, x: u32, y: u32, z: u32) {
                if let Some(l) = unsafe { list_at(&this) }.list() {
                    l.draw(crate::work::Draw::Mesh { x, y, z });
                }
            }
            f
        },
    };
}

interface!(ID3D12GraphicsCommandList7, 0xdd171223_8b61_4769_90e3_160ccde4e2c1, kinds: [CommandList], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12CommandList, ID3D12GraphicsCommandList, ID3D12GraphicsCommandList1, ID3D12GraphicsCommandList2, ID3D12GraphicsCommandList3, ID3D12GraphicsCommandList4, ID3D12GraphicsCommandList5, ID3D12GraphicsCommandList6], parent: ID3D12GraphicsCommandList6, vtable: ID3D12GraphicsCommandList7_Vtbl);
impl ID3D12GraphicsCommandList7 {
    /// Enhanced barriers (`crate::work::List::barrier`: a texture barrier is the texture's
    /// move between the two layouts over the subresources named; every group orders what
    /// was recorded before it against what comes after).
    pub unsafe fn Barrier(&self, pbarriergroups: &[D3D12_BARRIER_GROUP]) {
        if let Some(l) = self.list() {
            l.barrier(pbarriergroups);
        }
    }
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
        Barrier: {
            unsafe extern "system" fn f(this: *mut c_void, n: u32, groups: *const D3D12_BARRIER_GROUP) {
                if let Some(l) = unsafe { list_at(&this) }.list() {
                    l.barrier(unsafe { args(n, groups) });
                }
            }
            f
        },
    };
}

impl ID3D12Device {
    /// A descriptor heap: a table of this crate's own with a record a slot
    /// (`crate::descriptors`: zeroed memory the system gives as it is written, so a heap of
    /// a million slots costs its address range until slots are used; no Vulkan object is
    /// made per slot). E_INVALIDARG for no description, a type Direct3D has not, no slots, a
    /// shader-visible heap of render-target or depth-stencil views, or a shader-visible heap
    /// of more slots than the card's answer to OPTIONS19 allows (`crate::features`);
    /// E_OUTOFMEMORY when the system has no memory for the records.
    pub unsafe fn CreateDescriptorHeap<T>(&self, pdescriptorheapdesc: *const D3D12_DESCRIPTOR_HEAP_DESC) -> crate::core::Result<T>
    where
        T: crate::core::Interface,
    {
        let Some(desc) = (unsafe { pdescriptorheapdesc.as_ref() }) else { return Err(Error::new(E_INVALIDARG, "CreateDescriptorHeap: no description")) };
        let visible = desc.Flags.contains(D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE);
        if !(0..4).contains(&desc.Type.0) || desc.NumDescriptors == 0 || (visible && desc.Type.0 >= 2) {
            return Err(Error::new(E_INVALIDARG, format!("CreateDescriptorHeap: not a descriptor heap Direct3D makes: {desc:?}")));
        }
        if visible {
            let (views, samplers) = crate::features::visible_heap_sizes(self.card());
            let most = if desc.Type == D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER { samplers } else { views };
            if desc.NumDescriptors > most {
                return Err(Error::new(E_INVALIDARG, format!("CreateDescriptorHeap: a shader-visible heap of type {} with {} slots is more than the {most} this card's programs could be given", desc.Type.0, desc.NumDescriptors)));
            }
        }
        let slots = crate::descriptors::Slots::new(desc.Type, desc.NumDescriptors as usize, visible).ok_or_else(|| Error::new(E_OUTOFMEMORY, format!("CreateDescriptorHeap: no memory for {} slots", desc.NumDescriptors)))?;
        ID3D12DescriptorHeap(Object::new(Kind::DescriptorHeap { device: self.clone(), desc: *desc, slots })).cast()
    }

    /// `numdescriptors` slots' records copied from one range of a heap to another of the
    /// same type (`crate::descriptors::copy`). Ranges that are not slots of heaps of that
    /// type are said, and nothing is copied.
    pub unsafe fn CopyDescriptorsSimple(&self, numdescriptors: u32, destdescriptorrangestart: D3D12_CPU_DESCRIPTOR_HANDLE, srcdescriptorrangestart: D3D12_CPU_DESCRIPTOR_HANDLE, descriptorheapstype: D3D12_DESCRIPTOR_HEAP_TYPE) {
        crate::descriptors::copy(numdescriptors, destdescriptorrangestart, srcdescriptorrangestart, descriptorheapstype);
    }

    /// A compute pipeline over Vulkan: its program as `CreateGraphicsPipelineState` takes one.
    pub unsafe fn CreateComputePipelineState<T>(&self, pdesc: *const D3D12_COMPUTE_PIPELINE_STATE_DESC) -> crate::core::Result<T>
    where
        T: crate::core::Interface,
    {
        let Some(d) = (unsafe { pdesc.as_ref() }) else { return Err(Error::new(E_INVALIDARG, "CreateComputePipelineState: no description")) };
        crate::pipelines::counted(crate::pipelines::compute(self, (*d.pRootSignature).clone(), &d.CS)).map_err(|e| Error::new(e.code(), format!("ID3D12Device::CreateComputePipelineState: {}", e.message())))?.cast()
    }

    /// A command allocator for direct, compute or copy lists: a Vulkan command pool
    /// (`crate::work::Allocator`). E_NOTIMPL by name for a bundle's (bundles are not yet
    /// written); E_INVALIDARG for any other type.
    pub unsafe fn CreateCommandAllocator<T>(&self, r#type: D3D12_COMMAND_LIST_TYPE) -> crate::core::Result<T>
    where
        T: crate::core::Interface,
    {
        check_list_type(r#type, "ID3D12Device::CreateCommandAllocator of a bundle allocator")?;
        ID3D12CommandAllocator(Object::new(Kind::CommandAllocator { device: self.clone(), list_type: r#type, pool: crate::work::Allocator::new()? })).cast()
    }

    /// A command list, open and recording with `pcommandallocator` (`crate::work::List`), with
    /// the initial pipeline kept as its pipeline. E_INVALIDARG for
    /// no allocator, an allocator of another list type, or a type Direct3D has not;
    /// E_NOTIMPL by name for a bundle.
    pub unsafe fn CreateCommandList<P2, P3, T>(&self, _nodemask: u32, r#type: D3D12_COMMAND_LIST_TYPE, pcommandallocator: P2, pinitialstate: P3) -> crate::core::Result<T>
    where
        P2: crate::core::Param<ID3D12CommandAllocator>,
        P3: crate::core::Param<ID3D12PipelineState>,
        T: crate::core::Interface,
    {
        check_list_type(r#type, "ID3D12Device::CreateCommandList of a bundle")?;
        let Some(allocator) = pcommandallocator.param() else { return Err(Error::new(E_INVALIDARG, "CreateCommandList: no allocator")) };
        if !matches!(&allocator.0.kind, Kind::CommandAllocator { list_type, .. } if *list_type == r#type) {
            return Err(Error::new(E_INVALIDARG, format!("CreateCommandList: the allocator is not one for lists of type {}", r#type.0)));
        }
        ID3D12GraphicsCommandList(Object::new(Kind::CommandList { device: self.clone(), list_type: r#type, list: Some(crate::work::List::new(allocator, pinitialstate.param())?) })).cast()
    }

    /// A render-target view written at a slot of a render-target heap: the slot's record
    /// names the resource and keeps the description (none: the resource's default view).
    /// No Vulkan view is made here (`crate::descriptors`).
    pub unsafe fn CreateRenderTargetView<P0>(&self, presource: P0, pdesc: Option<*const D3D12_RENDER_TARGET_VIEW_DESC>, destdescriptor: D3D12_CPU_DESCRIPTOR_HANDLE)
    where
        P0: crate::core::Param<ID3D12Resource>,
    {
        crate::descriptors::render_target_view(presource.param().as_ref(), pdesc.and_then(|d| unsafe { d.as_ref() }), destdescriptor);
    }

    /// Where a texture's subresources lie in a buffer, and the bytes they take: Direct3D's
    /// own arithmetic (`crate::formats::footprints` has the rule), which needs no card. For
    /// a description or subresources it cannot lay out, every output asked is written all
    /// ones, as Direct3D writes them.
    pub unsafe fn GetCopyableFootprints(&self, presourcedesc: *const D3D12_RESOURCE_DESC, firstsubresource: u32, numsubresources: u32, baseoffset: u64, playouts: Option<*mut D3D12_PLACED_SUBRESOURCE_FOOTPRINT>, pnumrows: Option<*mut u32>, prowsizeinbytes: Option<*mut u64>, ptotalbytes: Option<*mut u64>) {
        let laid = unsafe { presourcedesc.as_ref() }.and_then(|d| crate::formats::footprints(d, firstsubresource, numsubresources, baseoffset));
        let (layouts, rows, sizes, total) = (playouts.filter(|p| !p.is_null()), pnumrows.filter(|p| !p.is_null()), prowsizeinbytes.filter(|p| !p.is_null()), ptotalbytes.filter(|p| !p.is_null()));
        for i in 0..numsubresources as usize {
            let f = laid.as_ref().map(|l| l.0[i]);
            unsafe {
                if let Some(p) = layouts {
                    *p.add(i) = f.map_or(D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: u64::MAX, Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: super::Dxgi::Common::DXGI_FORMAT(-1), Width: u32::MAX, Height: u32::MAX, Depth: u32::MAX, RowPitch: u32::MAX } }, |f| D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: f.offset, Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: f.format, Width: f.width, Height: f.height, Depth: f.depth, RowPitch: f.row_pitch } });
                }
                if let Some(p) = rows {
                    *p.add(i) = f.map_or(u32::MAX, |f| f.rows);
                }
                if let Some(p) = sizes {
                    *p.add(i) = f.map_or(u64::MAX, |f| f.row_bytes);
                }
            }
        }
        if let Some(p) = total {
            unsafe { *p = laid.map_or(u64::MAX, |l| l.1) };
        }
    }

    /// A query heap: a Vulkan query pool of timestamps or occlusion counts (`crate::queries`
    /// says how each is written, and which heap types are not yet). E_INVALIDARG for no
    /// description, no queries or a type Direct3D has not; DXGI_ERROR_UNSUPPORTED for a timestamp
    /// heap where the card's queue keeps no timestamps; E_NOINTERFACE for an interface a query
    /// heap has not. `result__` is written on success only.
    pub unsafe fn CreateQueryHeap<T>(&self, pdesc: *const D3D12_QUERY_HEAP_DESC, result__: *mut Option<T>) -> crate::core::Result<()>
    where
        T: crate::core::Interface,
    {
        let Some(desc) = (unsafe { pdesc.as_ref() }) else { return Err(Error::new(E_INVALIDARG, "CreateQueryHeap: no description")) };
        let pool = crate::queries::Pool::new(self.card(), desc)?;
        let made = ID3D12QueryHeap(Object::new(Kind::QueryHeap { device: self.clone(), desc: *desc, pool: Some(pool) })).cast::<T>()?;
        if !result__.is_null() {
            unsafe { result__.write(Some(made)) };
        }
        Ok(())
    }

    /// A command queue for direct, compute or copy lists: a thread of its own that hands the
    /// queue's calls, in their order, to the card's one Vulkan queue (`crate::work::Queue`;
    /// the three types differ in what Direct3D lets their lists record, not in the card's
    /// queue they run on). The priority is not used (Vulkan has none for a queue here).
    /// E_INVALIDARG for no description or a type Direct3D has no queue for.
    pub unsafe fn CreateCommandQueue<T>(&self, pdesc: *const D3D12_COMMAND_QUEUE_DESC) -> crate::core::Result<T>
    where
        T: crate::core::Interface,
    {
        let Some(desc) = (unsafe { pdesc.as_ref() }) else { return Err(Error::new(E_INVALIDARG, "CreateCommandQueue: no description")) };
        if ![D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_LIST_TYPE_COMPUTE, D3D12_COMMAND_LIST_TYPE_COPY].contains(&desc.Type) {
            return Err(Error::new(E_INVALIDARG, format!("CreateCommandQueue: no queue of type {}", desc.Type.0)));
        }
        ID3D12CommandQueue(Object::new(Kind::CommandQueue { device: self.clone(), desc: *desc, queue: Some(crate::work::Queue::new()?) })).cast()
    }

    /// A shader-resource view written at a slot of a view heap: the slot's record names the
    /// resource and keeps the description (`crate::descriptors`). No Vulkan view is made
    /// here: what gives a program its views at a draw is not yet written, and will read the record.
    pub unsafe fn CreateShaderResourceView<P0>(&self, presource: P0, pdesc: Option<*const D3D12_SHADER_RESOURCE_VIEW_DESC>, destdescriptor: D3D12_CPU_DESCRIPTOR_HANDLE)
    where
        P0: crate::core::Param<ID3D12Resource>,
    {
        crate::descriptors::shader_resource_view(presource.param().as_ref(), pdesc.and_then(|d| unsafe { d.as_ref() }), destdescriptor);
    }

    /// An unordered-access view written at a slot of a view heap: the slot's record names
    /// the resource and its counter resource and keeps the description (as
    /// CreateShaderResourceView).
    pub unsafe fn CreateUnorderedAccessView<P0, P1>(&self, presource: P0, pcounterresource: P1, pdesc: Option<*const D3D12_UNORDERED_ACCESS_VIEW_DESC>, destdescriptor: D3D12_CPU_DESCRIPTOR_HANDLE)
    where
        P0: crate::core::Param<ID3D12Resource>,
        P1: crate::core::Param<ID3D12Resource>,
    {
        crate::descriptors::unordered_access_view(presource.param().as_ref(), pcounterresource.param().as_ref(), pdesc.and_then(|d| unsafe { d.as_ref() }), destdescriptor);
    }

    /// One: the process's one card.
    pub unsafe fn GetNodeCount(&self) -> u32 {
        1
    }

    /// A sampler written at a slot of a sampler heap: the slot's record keeps the
    /// description (`crate::descriptors`). No Vulkan sampler is made here.
    pub unsafe fn CreateSampler(&self, pdesc: *const D3D12_SAMPLER_DESC, destdescriptor: D3D12_CPU_DESCRIPTOR_HANDLE) {
        if let Some(d) = unsafe { pdesc.as_ref() } {
            crate::descriptors::sampler(d, destdescriptor);
        }
    }

    /// The custom heap properties that make the same heap as a heap type does: the reverse of
    /// what CreateHeap reads (`place_of`), in Direct3D's own words for the two kinds of card.
    /// A discrete card has memory of its own (pool L1) beside the system's (L0): a default
    /// heap is L1 the processor cannot reach, an upload heap L0 write-combined, a read-back
    /// heap L0 write-back, a GPU upload heap L1 write-combined. A card whose memory is the
    /// system's (an integrated one, a software renderer) has the one pool L0, with the same
    /// page properties. A custom type, or one Direct3D has not, has no such answer: all
    /// zero, as the structure was.
    pub unsafe fn GetCustomHeapProperties(&self, nodemask: u32, heaptype: D3D12_HEAP_TYPE) -> D3D12_HEAP_PROPERTIES {
        let own = if self.card().facts().discrete { D3D12_MEMORY_POOL_L1 } else { D3D12_MEMORY_POOL_L0 };
        let (page, pool) = match heaptype {
            D3D12_HEAP_TYPE_DEFAULT => (D3D12_CPU_PAGE_PROPERTY_NOT_AVAILABLE, own),
            D3D12_HEAP_TYPE_UPLOAD => (D3D12_CPU_PAGE_PROPERTY_WRITE_COMBINE, D3D12_MEMORY_POOL_L0),
            D3D12_HEAP_TYPE_READBACK => (D3D12_CPU_PAGE_PROPERTY_WRITE_BACK, D3D12_MEMORY_POOL_L0),
            D3D12_HEAP_TYPE_GPU_UPLOAD if self.card().facts().discrete => (D3D12_CPU_PAGE_PROPERTY_WRITE_COMBINE, D3D12_MEMORY_POOL_L1),
            _ => return D3D12_HEAP_PROPERTIES::default(),
        };
        D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_CUSTOM, CPUPageProperty: page, MemoryPoolPreference: pool, CreationNodeMask: nodemask, VisibleNodeMask: nodemask }
    }

    /// Nothing while the card takes work. Once a submission to it has failed (Vulkan's lost
    /// device, or any other refusal of work), DXGI_ERROR_DEVICE_REMOVED with Vulkan's own
    /// words as the error's text (`crate::work::Engine`).
    pub unsafe fn GetDeviceRemovedReason(&self) -> crate::core::Result<()> {
        crate::work::engine()?.removed()
    }

    /// A command signature: its description checked as Direct3D checks it and kept
    /// (`crate::signatures`), for ExecuteIndirect (which is not yet written over Vulkan).
    /// E_INVALIDARG with the reason for a description Direct3D refuses; E_NOINTERFACE for an
    /// interface a command signature has not. `result__` is written on success only.
    pub unsafe fn CreateCommandSignature<P1, T>(&self, pdesc: *const D3D12_COMMAND_SIGNATURE_DESC, prootsignature: P1, result__: *mut Option<T>) -> crate::core::Result<()>
    where
        P1: crate::core::Param<ID3D12RootSignature>,
        T: crate::core::Interface,
    {
        let made = unsafe { self.command_signature(pdesc, prootsignature.param()) }?.cast::<T>()?;
        if !result__.is_null() {
            unsafe { result__.write(Some(made)) };
        }
        Ok(())
    }

    /// CreateCommandSignature's work, for the method and for the table's slot.
    unsafe fn command_signature(&self, pdesc: *const D3D12_COMMAND_SIGNATURE_DESC, root: Option<ID3D12RootSignature>) -> crate::core::Result<ID3D12CommandSignature> {
        let signature = unsafe { crate::signatures::described(pdesc.as_ref(), root) }?;
        Ok(ID3D12CommandSignature(Object::new(Kind::CommandSignature { device: self.clone(), signature })))
    }

    /// A depth-stencil view written at a slot of a depth-stencil heap (as CreateRenderTargetView).
    pub unsafe fn CreateDepthStencilView<P0>(&self, presource: P0, pdesc: Option<*const D3D12_DEPTH_STENCIL_VIEW_DESC>, destdescriptor: D3D12_CPU_DESCRIPTOR_HANDLE)
    where
        P0: crate::core::Param<ID3D12Resource>,
    {
        crate::descriptors::depth_stencil_view(presource.param().as_ref(), pdesc.and_then(|d| unsafe { d.as_ref() }), destdescriptor);
    }

    /// A reserved buffer or texture: a Vulkan sparse resource with no memory until its tiles
    /// are mapped (`ID3D12CommandQueue::UpdateTileMappings`), its unmapped tiles reading zeros
    /// where the card says so (residencyNonResidentStrict). A buffer is usable every way a
    /// placed one is, at a card address of its own; a texture (`crate::card::Texture::reserved`
    /// says which are written) is to be found in the layout of `initialstate`. E_INVALIDARG
    /// for no description or one the card cannot make; E_NOTIMPL by name for a kind not yet
    /// written. `result__` is written on success only.
    pub unsafe fn CreateReservedResource<T>(&self, pdesc: *const D3D12_RESOURCE_DESC, initialstate: D3D12_RESOURCE_STATES, _poptimizedclearvalue: Option<*const D3D12_CLEAR_VALUE>, result__: *mut Option<T>) -> crate::core::Result<()>
    where
        T: crate::core::Interface,
    {
        let Some(desc) = (unsafe { pdesc.as_ref() }) else { return Err(Error::new(E_INVALIDARG, "CreateReservedResource: no resource description")) };
        let made = self.reserved(desc, crate::work::layout_of_state(initialstate), &[])?.cast::<T>()?;
        if !result__.is_null() {
            unsafe { result__.write(Some(made)) };
        }
        Ok(())
    }

    /// CreateReservedResource's work, for its forms: the resource, in a default heap's place.
    pub(crate) fn reserved(&self, desc: &D3D12_RESOURCE_DESC, first: raw::ImageLayout, castable: &[DXGI_FORMAT]) -> Result<ID3D12Resource> {
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        if is_texture(desc) {
            let texture = crate::card::Texture::reserved(self.card(), desc, castable)?;
            return self.resource(*texture.desc(), heap, D3D12_HEAP_FLAG_NONE, None, Some(texture), first);
        }
        let desc = buffer_described(desc)?;
        let buffer = crate::card::Buffer::reserved(self.card(), desc.Width)?;
        self.resource(desc, heap, D3D12_HEAP_FLAG_NONE, Some(buffer), None, raw::ImageLayout::UNDEFINED)
    }
}
/// A list type a queue, an allocator and a list can be made for: direct, compute or copy.
/// A bundle's is E_NOTIMPL, named `bundle`; any other is none Direct3D makes those for.
fn check_list_type(ty: D3D12_COMMAND_LIST_TYPE, bundle: &'static str) -> Result<()> {
    match ty {
        D3D12_COMMAND_LIST_TYPE_DIRECT | D3D12_COMMAND_LIST_TYPE_COMPUTE | D3D12_COMMAND_LIST_TYPE_COPY => Ok(()),
        D3D12_COMMAND_LIST_TYPE(1) => Err(Error::not_yet(bundle)),
        other => Err(Error::new(E_INVALIDARG, format!("command list type {} is none a list can be made for", other.0))),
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
    pub GetResourceTiling: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, *mut u32, *mut D3D12_PACKED_MIP_INFO, *mut D3D12_TILE_SHAPE, *mut u32, u32, *mut D3D12_SUBRESOURCE_TILING),
    pub GetAdapterLuid: UnspelledSlot,
}
impl ID3D12Device_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from; CreateCommittedResource and the
    /// five view makers as the methods answer them; and every other slot of its own not yet written over Vulkan
    /// (`object::not_written`), or with its signature not spelled (`object::unspelled`: of those, many methods are
    /// written (the makers of queues, allocators, lists, fences, heaps and descriptor heaps, the feature and size
    /// questions), their slots are not: nothing in the runtime calls them through the table).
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
        CreateConstantBufferView: {
            /// A constant-buffer view written at a slot of a view heap: the record keeps the
            /// buffer's card address and the size, as given (`crate::descriptors`).
            unsafe extern "system" fn f(_this: *mut c_void, desc: *const D3D12_CONSTANT_BUFFER_VIEW_DESC, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
                crate::descriptors::constant_buffer_view(unsafe { desc.as_ref() }, at);
            }
            f
        },
        CreateShaderResourceView: {
            unsafe extern "system" fn f(_this: *mut c_void, resource: *mut c_void, desc: *const D3D12_SHADER_RESOURCE_VIEW_DESC, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
                crate::descriptors::shader_resource_view(unsafe { arg::<ID3D12Resource>(&resource) }, unsafe { desc.as_ref() }, at);
            }
            f
        },
        CreateUnorderedAccessView: {
            unsafe extern "system" fn f(_this: *mut c_void, resource: *mut c_void, counter: *mut c_void, desc: *const D3D12_UNORDERED_ACCESS_VIEW_DESC, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
                crate::descriptors::unordered_access_view(unsafe { arg::<ID3D12Resource>(&resource) }, unsafe { arg::<ID3D12Resource>(&counter) }, unsafe { desc.as_ref() }, at);
            }
            f
        },
        CreateRenderTargetView: {
            unsafe extern "system" fn f(_this: *mut c_void, resource: *mut c_void, desc: *const D3D12_RENDER_TARGET_VIEW_DESC, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
                crate::descriptors::render_target_view(unsafe { arg::<ID3D12Resource>(&resource) }, unsafe { desc.as_ref() }, at);
            }
            f
        },
        CreateDepthStencilView: {
            unsafe extern "system" fn f(_this: *mut c_void, resource: *mut c_void, desc: *const D3D12_DEPTH_STENCIL_VIEW_DESC, at: D3D12_CPU_DESCRIPTOR_HANDLE) {
                crate::descriptors::depth_stencil_view(unsafe { arg::<ID3D12Resource>(&resource) }, unsafe { desc.as_ref() }, at);
            }
            f
        },
        CreateSampler: unspelled!("ID3D12Device::CreateSampler"),
        CopyDescriptors: unspelled!("ID3D12Device::CopyDescriptors"),
        CopyDescriptorsSimple: unspelled!("ID3D12Device::CopyDescriptorsSimple"),
        GetResourceAllocationInfo: unspelled!("ID3D12Device::GetResourceAllocationInfo"),
        GetCustomHeapProperties: unspelled!("ID3D12Device::GetCustomHeapProperties"),
        CreateCommittedResource: slot_create_committed_resource,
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
        CreateCommandSignature: {
            /// The method's work, the signature given through the interface asked (`out` null:
            /// only checked, S_FALSE, as Direct3D answers that).
            unsafe extern "system" fn f(this: *mut c_void, desc: *const D3D12_COMMAND_SIGNATURE_DESC, root: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
                let dev = unsafe { arg::<ID3D12Device>(&this) }.expect("a device's table is called on a device");
                match unsafe { dev.command_signature(desc, arg::<ID3D12RootSignature>(&root).cloned()) } {
                    Ok(_) if out.is_null() => HRESULT(1),
                    Ok(made) => unsafe { (made.vtable().base__.base__.base__.QueryInterface)(made.as_raw(), iid, out) },
                    Err(e) => e.code(),
                }
            }
            f
        },
        GetResourceTiling: not_written!("ID3D12Device::GetResourceTiling", (*mut std::ffi::c_void, *mut std::ffi::c_void, *mut u32, *mut D3D12_PACKED_MIP_INFO, *mut D3D12_TILE_SHAPE, *mut u32, u32, *mut D3D12_SUBRESOURCE_TILING)),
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
    /// A pipeline from a stream of subobjects (`crate::pipelines::Graphics::stream` reads it):
    /// graphics, mesh or compute, as `ID3D12Device::CreateGraphicsPipelineState` makes them.
    pub unsafe fn CreatePipelineState<T>(&self, pdesc: *const D3D12_PIPELINE_STATE_STREAM_DESC) -> crate::core::Result<T>
    where
        T: crate::core::Interface,
    {
        let Some(d) = (unsafe { pdesc.as_ref() }) else { return Err(Error::new(E_INVALIDARG, "CreatePipelineState: no description")) };
        let dev: ID3D12Device = self.cast()?;
        crate::pipelines::counted(unsafe { crate::pipelines::from_stream(&dev, d) }).map_err(|e| Error::new(e.code(), format!("ID3D12Device2::CreatePipelineState: {}", e.message())))?.cast()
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
    pub GetRaytracingAccelerationStructurePrebuildInfo: unsafe extern "system" fn(*mut std::ffi::c_void, *const D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS, *mut D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO),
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
        GetRaytracingAccelerationStructurePrebuildInfo: not_written!("ID3D12Device5::GetRaytracingAccelerationStructurePrebuildInfo", (*mut std::ffi::c_void, *const D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS, *mut D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO)),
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
    /// As `ID3D12Device::GetResourceAllocationInfo`, for descriptions of the newer form, and
    /// with each resource's own offset, line and size written to `presourceallocationinfo1`.
    /// A description with a sampler-feedback region (not written) is one that cannot be sized.
    pub unsafe fn GetResourceAllocationInfo2(&self, _visiblemask: u32, numresourcedescs: u32, presourcedescs: *const D3D12_RESOURCE_DESC1, presourceallocationinfo1: Option<*mut D3D12_RESOURCE_ALLOCATION_INFO1>) -> D3D12_RESOURCE_ALLOCATION_INFO {
        let descs = unsafe { args(numresourcedescs, presourcedescs) };
        if descs.iter().any(|d| d.SamplerFeedbackMipRegion != D3D12_MIP_REGION::default()) {
            return D3D12_RESOURCE_ALLOCATION_INFO { SizeInBytes: u64::MAX, Alignment: 0 };
        }
        let all: Vec<_> = descs.iter().map(|d| (desc_of(d), &[][..])).collect();
        unsafe { self.allocation_info(&all, presourceallocationinfo1.unwrap_or(std::ptr::null_mut())) }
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
    /// A buffer or a texture with memory of its own, as `ID3D12Device::CreateCommittedResource`
    /// makes one, for a description of the newer form: a texture is to be found in the
    /// layout given (`crate::work`'s rule turns it into Vulkan's), and may be viewed in the
    /// castable formats (the picture's list of view formats, `crate::card::Texture`). No
    /// protected session exists to be given. A description with a sampler-feedback region
    /// is E_NOTIMPL by name.
    pub unsafe fn CreateCommittedResource3<P5, T>(&self, pheapproperties: *const D3D12_HEAP_PROPERTIES, heapflags: D3D12_HEAP_FLAGS, pdesc: *const D3D12_RESOURCE_DESC1, initiallayout: D3D12_BARRIER_LAYOUT, _poptimizedclearvalue: Option<*const D3D12_CLEAR_VALUE>, _pprotectedsession: P5, pcastableformats: Option<&[super::Dxgi::Common::DXGI_FORMAT]>, result__: *mut Option<T>) -> crate::core::Result<()>
    where
        P5: crate::core::Param<ID3D12ProtectedResourceSession>,
        T: crate::core::Interface,
    {
        let made = unsafe { self.committed3(pheapproperties, heapflags, pdesc, initiallayout, pcastableformats.unwrap_or(&[])) }?.cast::<T>()?;
        if !result__.is_null() {
            unsafe { result__.write(Some(made)) };
        }
        Ok(())
    }

    /// CreateCommittedResource3's work, for the method and for the table's slot.
    unsafe fn committed3(&self, heap: *const D3D12_HEAP_PROPERTIES, flags: D3D12_HEAP_FLAGS, pdesc: *const D3D12_RESOURCE_DESC1, layout: D3D12_BARRIER_LAYOUT, castable: &[super::Dxgi::Common::DXGI_FORMAT]) -> crate::core::Result<ID3D12Resource> {
        let Some(d1) = (unsafe { pdesc.as_ref() }) else { return Err(Error::new(E_INVALIDARG, "CreateCommittedResource3: no resource description")) };
        if d1.SamplerFeedbackMipRegion != D3D12_MIP_REGION::default() {
            return Err(Error::not_yet("ID3D12Device10::CreateCommittedResource3 of a texture with a sampler-feedback region"));
        }
        unsafe { self.committed(heap, flags, &desc_of(d1), crate::work::layout_of(layout), castable) }
    }
}

/// CreateCommittedResource3's slot: the method's work, the resource given through the
/// interface asked (`out` null: only checked, S_FALSE, as Direct3D answers that).
unsafe extern "system" fn slot_create_committed_resource3(this: *mut c_void, heap: *const D3D12_HEAP_PROPERTIES, flags: D3D12_HEAP_FLAGS, desc: *const D3D12_RESOURCE_DESC1, layout: D3D12_BARRIER_LAYOUT, _clear: *const D3D12_CLEAR_VALUE, _session: *mut c_void, formats: u32, pformats: *const super::Dxgi::Common::DXGI_FORMAT, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    let dev = unsafe { ID3D12Device10::from_raw_borrowed(&this) }.expect("a device's table is called on a device");
    match unsafe { dev.committed3(heap, flags, desc, layout, args(formats, pformats)) } {
        Ok(_) if out.is_null() => HRESULT(1),
        Ok(made) => unsafe { (made.vtable().base__.base__.base__.base__.QueryInterface)(made.as_raw(), iid, out) },
        Err(e) => e.code(),
    }
}
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12Device10_Vtbl {
    pub base__: ID3D12Device9_Vtbl,
    pub CreateCommittedResource3: unsafe extern "system" fn(*mut std::ffi::c_void, *const D3D12_HEAP_PROPERTIES, D3D12_HEAP_FLAGS, *const D3D12_RESOURCE_DESC1, D3D12_BARRIER_LAYOUT, *const D3D12_CLEAR_VALUE, *mut std::ffi::c_void, u32, *const super::Dxgi::Common::DXGI_FORMAT, *const crate::core::GUID, *mut *mut std::ffi::c_void) -> crate::core::HRESULT,
    pub CreatePlacedResource2: unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void, u64, *const D3D12_RESOURCE_DESC1, D3D12_BARRIER_LAYOUT, *const D3D12_CLEAR_VALUE, u32, *const super::Dxgi::Common::DXGI_FORMAT, *const crate::core::GUID, *mut *mut std::ffi::c_void) -> crate::core::HRESULT,
    pub CreateReservedResource2: unsafe extern "system" fn(*mut std::ffi::c_void, *const D3D12_RESOURCE_DESC, D3D12_BARRIER_LAYOUT, *const D3D12_CLEAR_VALUE, *mut std::ffi::c_void, u32, *const super::Dxgi::Common::DXGI_FORMAT, *const crate::core::GUID, *mut *mut std::ffi::c_void) -> crate::core::HRESULT,
}
impl ID3D12Device10_Vtbl {
    /// The table as this crate answers it: the slots of the interfaces it derives from; CreateCommittedResource3 and
    /// CreatePlacedResource2 as the methods answer them; CreateReservedResource2 not yet written over Vulkan.
    pub(crate) const OURS: Self = Self {
        base__: ID3D12Device9_Vtbl::OURS,
        CreateCommittedResource3: slot_create_committed_resource3,
        CreatePlacedResource2: slot_create_placed_resource2,
        CreateReservedResource2: not_written!("ID3D12Device10::CreateReservedResource2", (*mut std::ffi::c_void, *const D3D12_RESOURCE_DESC, D3D12_BARRIER_LAYOUT, *const D3D12_CLEAR_VALUE, *mut std::ffi::c_void, u32, *const super::Dxgi::Common::DXGI_FORMAT, *const crate::core::GUID, *mut *mut std::ffi::c_void) -> HRESULT),
    };
}

interface!(ID3D12CommandSignature, 0xc36a797c_ec80_4f0a_8985_a7b2475082d1, kinds: [CommandSignature], bases: [ID3D12Object, ID3D12DeviceChild, ID3D12Pageable], parent: ID3D12Pageable, vtable: ID3D12Pageable_Vtbl);
impl ID3D12CommandSignature {
    /// The signature as described at its creation.
    pub(crate) fn signature(&self) -> &crate::signatures::Signature {
        match &self.0.kind {
            Kind::CommandSignature { signature, .. } => signature,
            _ => unreachable!("an ID3D12CommandSignature is made over a command signature object only"),
        }
    }
}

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
    /// As `ID3D12Device8::GetResourceAllocationInfo2`, each texture sized as a picture that
    /// may be viewed in its castable formats (the same picture CreatePlacedResource2 and
    /// CreateCommittedResource3 then make for those formats).
    pub unsafe fn GetResourceAllocationInfo3(&self, _visiblemask: u32, numresourcedescs: u32, presourcedescs: *const D3D12_RESOURCE_DESC1, pnumcastableformats: Option<*const u32>, ppcastableformats: Option<*const *const super::Dxgi::Common::DXGI_FORMAT>, presourceallocationinfo1: Option<*mut D3D12_RESOURCE_ALLOCATION_INFO1>) -> D3D12_RESOURCE_ALLOCATION_INFO {
        let descs = unsafe { args(numresourcedescs, presourcedescs) };
        if descs.iter().any(|d| d.SamplerFeedbackMipRegion != D3D12_MIP_REGION::default()) {
            return D3D12_RESOURCE_ALLOCATION_INFO { SizeInBytes: u64::MAX, Alignment: 0 };
        }
        let (counts, lists) = (pnumcastableformats.filter(|p| !p.is_null()), ppcastableformats.filter(|p| !p.is_null()));
        let all: Vec<_> = descs
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let castable = match (counts, lists) {
                    (Some(n), Some(l)) => unsafe { args(*n.add(i), *l.add(i)) },
                    _ => &[][..],
                };
                (desc_of(d), castable)
            })
            .collect();
        unsafe { self.allocation_info(&all, presourceallocationinfo1.unwrap_or(std::ptr::null_mut())) }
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
        crate::work::owed!("ID3D12PipelineLibrary::GetSerializedSize");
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

interface!(
    /// A root signature's bytes read back into its 1.0 description
    /// (`D3D12CreateRootSignatureDeserializer`), with Direct3D's table: the root's three slots,
    /// then GetRootSignatureDesc.
    ID3D12RootSignatureDeserializer, 0x34ab647b_3cc8_46ac_841b_c0965645c046, kinds: [RootSignatureReader], bases: [], vtable: ID3D12RootSignatureDeserializer_Vtbl
);
impl ID3D12RootSignatureDeserializer {
    fn reader(&self) -> &crate::roots::Reader {
        match &self.0.kind {
            Kind::RootSignatureReader { reader } => reader,
            _ => unreachable!("an ID3D12RootSignatureDeserializer is made over a reader object only"),
        }
    }
    /// The 1.0 description, in memory the reader keeps for its life. (Made when the reader was:
    /// a signature with no 1.0 form makes no reader.)
    pub unsafe fn GetRootSignatureDesc(&self) -> *mut D3D12_ROOT_SIGNATURE_DESC {
        match self.reader().at(1) {
            Ok(d) => unsafe { &d.Anonymous.Desc_1_0 as *const D3D12_ROOT_SIGNATURE_DESC as *mut _ },
            Err(_) => std::ptr::null_mut(),
        }
    }
}
/// The reader's table, in Windows' calling convention (code built for Windows, the game's
/// libraries, calls a reader itself).
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12RootSignatureDeserializer_Vtbl {
    pub base__: crate::object::IUnknown_Vtbl_Windows,
    pub GetRootSignatureDesc: unsafe extern "win64" fn(*mut c_void) -> *const D3D12_ROOT_SIGNATURE_DESC,
}
impl ID3D12RootSignatureDeserializer_Vtbl {
    pub(crate) const OURS: Self = Self {
        base__: crate::object::IUnknown_Vtbl_Windows::OURS,
        GetRootSignatureDesc: {
            unsafe extern "win64" fn f(this: *mut c_void) -> *const D3D12_ROOT_SIGNATURE_DESC {
                unsafe { arg::<ID3D12RootSignatureDeserializer>(&this).expect("a reader's table is called on a reader").GetRootSignatureDesc() }
            }
            f
        },
    };
}

interface!(
    /// A root signature's bytes read back into its description at any version
    /// (`D3D12CreateVersionedRootSignatureDeserializer`), with Direct3D's table: the root's
    /// three slots, then GetRootSignatureDescAtVersion and GetUnconvertedRootSignatureDesc.
    ID3D12VersionedRootSignatureDeserializer, 0x7f91ce67_090c_4bb7_b78e_ed8ff2e31da0, kinds: [VersionedRootSignatureReader], bases: [], vtable: ID3D12VersionedRootSignatureDeserializer_Vtbl
);
impl ID3D12VersionedRootSignatureDeserializer {
    fn reader(&self) -> &crate::roots::Reader {
        match &self.0.kind {
            Kind::VersionedRootSignatureReader { reader } => reader,
            _ => unreachable!("an ID3D12VersionedRootSignatureDeserializer is made over a reader object only"),
        }
    }
    /// The description at `converttoversion`, in memory the reader keeps for its life
    /// (`crate::roots::Signature::at` says how a version is converted). E_INVALIDARG for a
    /// version Direct3D has not, or one the signature cannot be said at without changing its meaning.
    pub unsafe fn GetRootSignatureDescAtVersion(&self, converttoversion: D3D_ROOT_SIGNATURE_VERSION) -> crate::core::Result<*mut D3D12_VERSIONED_ROOT_SIGNATURE_DESC> {
        self.reader().at(converttoversion.0 as u32).map(|d| d as *const _ as *mut _).map_err(|e| Error::new(E_INVALIDARG, format!("GetRootSignatureDescAtVersion: {e}")))
    }
    /// The description at the version it was written at.
    pub unsafe fn GetUnconvertedRootSignatureDesc(&self) -> *const D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
        let r = self.reader();
        r.at(r.signature.version).map_or(std::ptr::null(), |d| d as *const _)
    }
}
/// The reader's table, in Windows' calling convention (as `ID3D12RootSignatureDeserializer_Vtbl`).
#[repr(C)]
#[doc(hidden)]
pub struct ID3D12VersionedRootSignatureDeserializer_Vtbl {
    pub base__: crate::object::IUnknown_Vtbl_Windows,
    pub GetRootSignatureDescAtVersion: unsafe extern "win64" fn(*mut c_void, D3D_ROOT_SIGNATURE_VERSION, *mut *const D3D12_VERSIONED_ROOT_SIGNATURE_DESC) -> HRESULT,
    pub GetUnconvertedRootSignatureDesc: unsafe extern "win64" fn(*mut c_void) -> *const D3D12_VERSIONED_ROOT_SIGNATURE_DESC,
}
impl ID3D12VersionedRootSignatureDeserializer_Vtbl {
    pub(crate) const OURS: Self = Self {
        base__: crate::object::IUnknown_Vtbl_Windows::OURS,
        GetRootSignatureDescAtVersion: {
            unsafe extern "win64" fn f(this: *mut c_void, version: D3D_ROOT_SIGNATURE_VERSION, out: *mut *const D3D12_VERSIONED_ROOT_SIGNATURE_DESC) -> HRESULT {
                if out.is_null() {
                    return crate::Win32::Foundation::E_POINTER;
                }
                match unsafe { arg::<ID3D12VersionedRootSignatureDeserializer>(&this).expect("a reader's table is called on a reader").GetRootSignatureDescAtVersion(version) } {
                    Ok(d) => {
                        unsafe { *out = d };
                        S_OK
                    }
                    Err(e) => e.code(),
                }
            }
            f
        },
        GetUnconvertedRootSignatureDesc: {
            unsafe extern "win64" fn f(this: *mut c_void) -> *const D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
                unsafe { arg::<ID3D12VersionedRootSignatureDeserializer>(&this).expect("a reader's table is called on a reader").GetUnconvertedRootSignatureDesc() }
            }
            f
        },
    };
}
static READER_TABLE: ID3D12RootSignatureDeserializer_Vtbl = ID3D12RootSignatureDeserializer_Vtbl::OURS;
static VERSIONED_READER_TABLE: ID3D12VersionedRootSignatureDeserializer_Vtbl = ID3D12VersionedRootSignatureDeserializer_Vtbl::OURS;

/// The readers' interfaces, for QueryInterface through a table.
pub(crate) const ANSWERS_READERS: &[(GUID, fn(&Kind) -> bool)] = &[(ID3D12RootSignatureDeserializer::IID, ID3D12RootSignatureDeserializer::answered_by), (ID3D12VersionedRootSignatureDeserializer::IID, ID3D12VersionedRootSignatureDeserializer::answered_by)];

impl ID3D12DescriptorHeap {
    /// The first slot's handle: the address of its record (`crate::descriptors`); the next
    /// slots follow by `GetDescriptorHandleIncrementSize`.
    pub unsafe fn GetCPUDescriptorHandleForHeapStart(&self) -> D3D12_CPU_DESCRIPTOR_HANDLE {
        D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.slots().start() }
    }

    /// The first slot's handle as a program's table is given it: for a shader-visible heap
    /// the same number as the processor's handle (one record is both); 0 for a heap that is
    /// not shader-visible, as Direct3D gives none.
    pub unsafe fn GetGPUDescriptorHandleForHeapStart(&self) -> D3D12_GPU_DESCRIPTOR_HANDLE {
        let visible = unsafe { self.GetDesc() }.Flags.contains(D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE);
        D3D12_GPU_DESCRIPTOR_HANDLE { ptr: if visible { self.slots().start() as u64 } else { 0 } }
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
    /// A command queue object as described: the record only, with no thread behind it
    /// (CreateCommandQueue makes the real ones). Only this crate's tests make one.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn made(device: &ID3D12Device, desc: D3D12_COMMAND_QUEUE_DESC) -> ID3D12CommandQueue {
        ID3D12CommandQueue(Object::new(Kind::CommandQueue { device: device.clone(), desc, queue: None }))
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
    /// A command list object of a type: the record only, which records nothing
    /// (CreateCommandList makes the real ones). Only this crate's tests make one.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn made(device: &ID3D12Device, list_type: D3D12_COMMAND_LIST_TYPE) -> ID3D12GraphicsCommandList {
        ID3D12GraphicsCommandList(Object::new(Kind::CommandList { device: device.clone(), list_type, list: None }))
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

// ---- What the streaming and ray-tracing crates name beyond the above: Direct3D's own definitions, as Microsoft's bindings spell them. ----
//
// Tiled (reserved) resources and their mappings, the newer makers of placed and reserved
// resources, and ray-tracing structures. Of these, one thing is written over Vulkan: a buffer
// or a texture placed in a heap through CreatePlacedResource2, which is CreatePlacedResource's
// own work. Everything else is not yet written over Vulkan and says so, by method and by table slot.

newtypes! {
    D3D12_ELEMENTS_LAYOUT(i32);
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE(i32);
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_TYPE(i32);
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE(i32);
    D3D12_RAYTRACING_GEOMETRY_TYPE(i32);
    D3D12_TILE_RANGE_FLAGS(i32);
}
flags! {
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAGS(i32);
    D3D12_RAYTRACING_GEOMETRY_FLAGS(i32);
    D3D12_TILE_MAPPING_FLAGS(i32);
}
values! { D3D12_ELEMENTS_LAYOUT:
    D3D12_ELEMENTS_LAYOUT_ARRAY = 0,
    D3D12_ELEMENTS_LAYOUT_ARRAY_OF_POINTERS = 1,
}
values! { D3D12_FEATURE:
    D3D12_FEATURE_GPU_VIRTUAL_ADDRESS_SUPPORT = 6,
}
values! { D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAGS:
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_ALLOW_UPDATE = 1,
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_ALLOW_COMPACTION = 2,
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE = 4,
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_BUILD = 8,
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PERFORM_UPDATE = 32,
}
values! { D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE:
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE_CLONE = 0,
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE_COMPACT = 1,
}
values! { D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_TYPE:
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_COMPACTED_SIZE = 0,
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_SERIALIZATION = 2,
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_CURRENT_SIZE = 3,
}
values! { D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE:
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL = 0,
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL = 1,
}
values! { D3D12_RAYTRACING_GEOMETRY_FLAGS:
    D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE = 1,
}
values! { D3D12_RAYTRACING_GEOMETRY_TYPE:
    D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES = 0,
    D3D12_RAYTRACING_GEOMETRY_TYPE_PROCEDURAL_PRIMITIVE_AABBS = 1,
}
values! { D3D12_RESOURCE_STATES:
    D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE = 4194304,
}
values! { D3D12_TILE_MAPPING_FLAGS:
    D3D12_TILE_MAPPING_FLAG_NONE = 0,
}
values! { D3D12_TILE_RANGE_FLAGS:
    D3D12_TILE_RANGE_FLAG_NONE = 0,
    D3D12_TILE_RANGE_FLAG_NULL = 1,
    D3D12_TILE_RANGE_FLAG_SKIP = 2,
    D3D12_TILE_RANGE_FLAG_REUSE_SINGLE_TILE = 4,
}
pub const D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BYTE_ALIGNMENT: u32 = 256u32;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
    pub DestAccelerationStructureData: u64,
    pub Inputs: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS,
    pub SourceAccelerationStructureData: u64,
    pub ScratchAccelerationStructureData: u64,
}
impl Default for D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
    pub Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE,
    pub Flags: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAGS,
    pub NumDescs: u32,
    pub DescsLayout: D3D12_ELEMENTS_LAYOUT,
    pub Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0,
}
impl Default for D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 {
    pub InstanceDescs: u64,
    pub pGeometryDescs: *const D3D12_RAYTRACING_GEOMETRY_DESC,
    pub ppGeometryDescs: *const *const D3D12_RAYTRACING_GEOMETRY_DESC,
}
impl Default for D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_FEATURE_DATA_GPU_VIRTUAL_ADDRESS_SUPPORT {
    pub MaxGPUVirtualAddressBitsPerResource: u32,
    pub MaxGPUVirtualAddressBitsPerProcess: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE {
    pub StartAddress: u64,
    pub StrideInBytes: u64,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_PACKED_MIP_INFO {
    pub NumStandardMips: u8,
    pub NumPackedMips: u8,
    pub NumTilesForPackedMips: u32,
    pub StartTileIndexInOverallResource: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC {
    pub DestBuffer: u64,
    pub InfoType: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_TYPE,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO {
    pub ResultDataMaxSizeInBytes: u64,
    pub ScratchDataSizeInBytes: u64,
    pub UpdateScratchDataSizeInBytes: u64,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_RAYTRACING_GEOMETRY_AABBS_DESC {
    pub AABBCount: u64,
    pub AABBs: D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct D3D12_RAYTRACING_GEOMETRY_DESC {
    pub Type: D3D12_RAYTRACING_GEOMETRY_TYPE,
    pub Flags: D3D12_RAYTRACING_GEOMETRY_FLAGS,
    pub Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0,
}
impl Default for D3D12_RAYTRACING_GEOMETRY_DESC {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union D3D12_RAYTRACING_GEOMETRY_DESC_0 {
    pub Triangles: D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC,
    pub AABBs: D3D12_RAYTRACING_GEOMETRY_AABBS_DESC,
}
impl Default for D3D12_RAYTRACING_GEOMETRY_DESC_0 {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC {
    pub Transform3x4: u64,
    pub IndexFormat: super::Dxgi::Common::DXGI_FORMAT,
    pub VertexFormat: super::Dxgi::Common::DXGI_FORMAT,
    pub IndexCount: u32,
    pub VertexCount: u32,
    pub IndexBuffer: u64,
    pub VertexBuffer: D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct D3D12_SERIALIZED_DATA_DRIVER_MATCHING_IDENTIFIER {
    pub DriverOpaqueGUID: crate::core::GUID,
    pub DriverOpaqueVersioningData: [u8; 16],
}
impl Default for D3D12_SERIALIZED_DATA_DRIVER_MATCHING_IDENTIFIER {
    fn default() -> Self {
        unsafe { std::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_SERIALIZED_RAYTRACING_ACCELERATION_STRUCTURE_HEADER {
    pub DriverMatchingIdentifier: D3D12_SERIALIZED_DATA_DRIVER_MATCHING_IDENTIFIER,
    pub SerializedSizeInBytesIncludingHeader: u64,
    pub DeserializedSizeInBytes: u64,
    pub NumBottomLevelAccelerationStructurePointersAfterHeader: u64,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_SUBRESOURCE_TILING {
    pub WidthInTiles: u32,
    pub HeightInTiles: u16,
    pub DepthInTiles: u16,
    pub StartTileIndexInOverallResource: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TILED_RESOURCE_COORDINATE {
    pub X: u32,
    pub Y: u32,
    pub Z: u32,
    pub Subresource: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TILE_REGION_SIZE {
    pub NumTiles: u32,
    pub UseBox: BOOL,
    pub Width: u32,
    pub Height: u16,
    pub Depth: u16,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12_TILE_SHAPE {
    pub WidthInTexels: u32,
    pub HeightInTexels: u32,
    pub DepthInTexels: u32,
}

impl ID3D12CommandQueue {
    /// Tiles of a reserved resource mapped to a heap's memory, or unmapped, on the queue in
    /// its order (`crate::card::Sparse::binds`, `vk::Card::bind_sparse`). The regions name the
    /// resource's tiles in Direct3D's order (`crate::tiles::Tiling::run`; none given with one
    /// region: the whole resource; a region's size none given: one tile); the ranges name the
    /// heap's tiles: flag NONE from a start offset, NULL unmapped, SKIP left as they are,
    /// REUSE_SINGLE_TILE all to one tile (no flags given: all NONE; no counts with one range:
    /// all the regions' tiles). Said and left out, as Direct3D drops such a call: a resource
    /// that is not reserved, a region or range past its resource or heap, regions and ranges
    /// of different tile counts, a region in a box (UseBox: not yet written), a heap with no
    /// memory where one is named.
    pub unsafe fn UpdateTileMappings<P0, P4>(&self, presource: P0, numresourceregions: u32, presourceregionstartcoordinates: Option<*const D3D12_TILED_RESOURCE_COORDINATE>, presourceregionsizes: Option<*const D3D12_TILE_REGION_SIZE>, pheap: P4, numranges: u32, prangeflags: Option<*const D3D12_TILE_RANGE_FLAGS>, pheaprangestartoffsets: Option<*const u32>, prangetilecounts: Option<*const u32>, _flags: D3D12_TILE_MAPPING_FLAGS)
    where
        P0: crate::core::Param<ID3D12Resource>,
        P4: crate::core::Param<ID3D12Heap>,
    {
        let Some(resource) = presource.param() else { return eprintln!("facade: UpdateTileMappings of no resource: left out") };
        let made = unsafe { tile_mappings(&resource, numresourceregions, presourceregionstartcoordinates, presourceregionsizes, pheap.param(), numranges, prangeflags, pheaprangestartoffsets, prangetilecounts) };
        let binds = match made {
            Ok(Some(b)) => b,
            Ok(None) => return,
            Err(e) => return eprintln!("facade: UpdateTileMappings left out: {}", e.message()),
        };
        let Some(q) = self.queue() else { return };
        let card = resource.0.device().map(|d| d.card().clone());
        let Some(card) = card else { return };
        // The resource lives until its binds are made.
        q.later(move || {
            if let Err(e) = binds.run(&card) {
                eprintln!("facade: UpdateTileMappings' sparse bind refused: {e}");
                if let Ok(engine) = crate::work::engine() {
                    engine.lost_now(format!("vk: a sparse bind: {e}"));
                }
            }
            drop(resource);
        });
    }
}

/// UpdateTileMappings' reading of its arguments: the binds to make, None for a resource
/// with no tiles named, or why the call is left out.
#[allow(clippy::too_many_arguments)]
unsafe fn tile_mappings(resource: &ID3D12Resource, regions: u32, starts: Option<*const D3D12_TILED_RESOURCE_COORDINATE>, sizes: Option<*const D3D12_TILE_REGION_SIZE>, heap: Option<ID3D12Heap>, ranges: u32, flags: Option<*const D3D12_TILE_RANGE_FLAGS>, offsets: Option<*const u32>, counts: Option<*const u32>) -> Result<Option<crate::card::Binds>> {
    let bad = |why: String| Error::new(E_INVALIDARG, why);
    let (buffer, texture) = (resource.buffer(), resource.texture());
    let Some(sparse) = buffer.and_then(|b| b.sparse()).or_else(|| texture.and_then(|t| t.sparse())) else { return Err(bad("the resource is not a reserved one".into())) };
    let tiling = &sparse.tiling;
    let nonnull = |p: Option<*const u32>| p.filter(|p| !p.is_null());
    let (starts, sizes) = (starts.filter(|p| !p.is_null()), sizes.filter(|p| !p.is_null()));
    // The resource's tiles the regions name, in order.
    let mut tiles: Vec<u32> = Vec::new();
    if regions == 1 && starts.is_none() && sizes.is_none() {
        tiles.extend(0..tiling.total);
    } else {
        for i in 0..regions as usize {
            let at = starts.map_or(D3D12_TILED_RESOURCE_COORDINATE::default(), |p| unsafe { *p.add(i) });
            let size = sizes.map_or(D3D12_TILE_REGION_SIZE { NumTiles: 1, ..Default::default() }, |p| unsafe { *p.add(i) });
            if size.UseBox.as_bool() {
                return Err(Error::not_yet("ID3D12CommandQueue::UpdateTileMappings of a region in a box"));
            }
            tiles.extend(tiling.run(at.Subresource, (at.X, at.Y, at.Z), size.NumTiles).map_err(bad)?);
        }
    }
    // The heap's tiles the ranges give them, in order: Some(heap tile) mapped, None unmapped,
    // and SKIP's tiles left out of the binds.
    let memory = match &heap {
        Some(h) => match &h.0.kind {
            Kind::Heap { memory: Some(m), .. } => Some(m.clone()),
            _ => return Err(bad("the heap has no memory on the card".into())),
        },
        None => None,
    };
    let flags = flags.filter(|p| !p.is_null());
    let mut given: Vec<Option<Option<u32>>> = Vec::with_capacity(tiles.len());
    for i in 0..ranges as usize {
        let flag = flags.map_or(D3D12_TILE_RANGE_FLAG_NONE, |p| unsafe { *p.add(i) });
        let count = match nonnull(counts) {
            Some(p) => unsafe { *p.add(i) },
            None if ranges == 1 => tiles.len() as u32,
            None => return Err(bad(format!("{ranges} ranges with no tile counts"))),
        };
        let start = nonnull(offsets).map_or(0, |p| unsafe { *p.add(i) });
        let one = |k: u32| -> Result<Option<Option<u32>>> {
            match flag {
                f if f == D3D12_TILE_RANGE_FLAG_NULL => Ok(Some(None)),
                f if f == D3D12_TILE_RANGE_FLAG_SKIP => Ok(None),
                f if f == D3D12_TILE_RANGE_FLAG_REUSE_SINGLE_TILE => Ok(Some(Some(start))),
                f if f == D3D12_TILE_RANGE_FLAG_NONE => Ok(Some(Some(start + k))),
                f => Err(bad(format!("tile range flag {:#x} is none Direct3D has", f.0))),
            }
        };
        for k in 0..count {
            given.push(one(k)?);
        }
    }
    if given.len() != tiles.len() {
        return Err(bad(format!("the regions name {} tiles and the ranges {}", tiles.len(), given.len())));
    }
    let mut binds = Vec::with_capacity(tiles.len());
    for (t, g) in tiles.into_iter().zip(given) {
        match g {
            None => {}
            Some(None) => binds.push((t, None)),
            Some(Some(h)) => match &memory {
                Some(m) => binds.push((t, Some((m.clone(), h as u64 * crate::tiles::TILE)))),
                None => return Err(bad("tiles mapped to no heap".into())),
            },
        }
    }
    if binds.is_empty() {
        return Ok(None);
    }
    let aspects = texture.map_or(raw::ImageAspectFlags::empty(), |t| t.aspects());
    let made = sparse.binds(buffer.map_or(raw::Buffer::null(), |b| b.raw()), texture.map_or(raw::Image::null(), |t| t.image()), aspects, &binds)?;
    Ok(Some(made))
}

/// (port, `crate::onyx::map_tiles_now`) Runs of a reserved buffer's tiles mapped, each run
/// (first tile, tile count, heap, the heap's first tile) to consecutive tiles of its heap, in one
/// sparse bind made on the calling thread: after all work given to the card before, and before
/// any given after (`vk::Card::bind_sparse`), with no queue of the game's involved.
pub(crate) fn map_tiles_now(resource: &ID3D12Resource, runs: &[(u32, u32, &ID3D12Heap, u32)]) -> std::result::Result<(), String> {
    let buffer = resource.buffer().ok_or("not a buffer")?;
    let sparse = buffer.sparse().ok_or("not a reserved buffer")?;
    let mut binds = Vec::new();
    for &(first, count, heap, at) in runs {
        let Kind::Heap { memory: Some(m), .. } = &heap.0.kind else { return Err("a heap with no memory on the card".into()) };
        for k in 0..count {
            binds.push((first + k, Some((m.clone(), (at + k) as u64 * crate::tiles::TILE))));
        }
    }
    let made = sparse.binds(buffer.raw(), raw::Image::null(), raw::ImageAspectFlags::empty(), &binds).map_err(|e| e.message())?;
    made.run(buffer.card())
}

/// (port, `crate::onyx::copy_then_map_tile`) `bytes` of buffer `from` at `from_at` copied into
/// buffer `to` at `to_at` by the card, then tile `tile` of reserved buffer `resource` mapped to
/// tile `at` of `heap`: the copy after all work given before (a barrier over everything earlier
/// on the queue), the bind after the copy, and nothing given by others in between. Returns once
/// both are done, the copy's bytes visible to the processor.
#[allow(clippy::too_many_arguments)]
pub(crate) fn copy_then_map_tile(resource: &ID3D12Resource, tile: u32, heap: &ID3D12Heap, at: u32, from: &ID3D12Resource, from_at: u64, to: &ID3D12Resource, to_at: u64, bytes: u64) -> std::result::Result<(), String> {
    let buffer = resource.buffer().ok_or("not a buffer")?;
    let sparse = buffer.sparse().ok_or("not a reserved buffer")?;
    let (src, dst) = (from.buffer().ok_or("the source is no buffer")?.raw(), to.buffer().ok_or("the destination is no buffer")?.raw());
    let Kind::Heap { memory: Some(m), .. } = &heap.0.kind else { return Err("a heap with no memory on the card".into()) };
    let binds = sparse.binds(buffer.raw(), raw::Image::null(), raw::ImageAspectFlags::empty(), &[(tile, Some((m.clone(), at as u64 * crate::tiles::TILE)))]).map_err(|e| e.message())?;
    let card = buffer.card();
    let d = &card.device;
    unsafe {
        let pool = d.create_command_pool(&raw::CommandPoolCreateInfo::default().queue_family_index(card.family), None).map_err(|e| format!("vk: a command pool: {e:?}"))?;
        let r = (|| {
            let cb = d.allocate_command_buffers(&raw::CommandBufferAllocateInfo::default().command_pool(pool).level(raw::CommandBufferLevel::PRIMARY).command_buffer_count(1)).map_err(|e| format!("vk: a command buffer: {e:?}"))?[0];
            d.begin_command_buffer(cb, &raw::CommandBufferBeginInfo::default().flags(raw::CommandBufferUsageFlags::ONE_TIME_SUBMIT)).map_err(|e| format!("vk: begin: {e:?}"))?;
            let all = raw::MemoryBarrier::default().src_access_mask(raw::AccessFlags::MEMORY_WRITE).dst_access_mask(raw::AccessFlags::TRANSFER_READ | raw::AccessFlags::TRANSFER_WRITE);
            d.cmd_pipeline_barrier(cb, raw::PipelineStageFlags::ALL_COMMANDS, raw::PipelineStageFlags::TRANSFER, raw::DependencyFlags::empty(), &[all], &[], &[]);
            d.cmd_copy_buffer(cb, src, dst, &[raw::BufferCopy { src_offset: from_at, dst_offset: to_at, size: bytes }]);
            let out = raw::MemoryBarrier::default().src_access_mask(raw::AccessFlags::TRANSFER_WRITE).dst_access_mask(raw::AccessFlags::HOST_READ | raw::AccessFlags::MEMORY_READ | raw::AccessFlags::MEMORY_WRITE);
            d.cmd_pipeline_barrier(cb, raw::PipelineStageFlags::TRANSFER, raw::PipelineStageFlags::HOST | raw::PipelineStageFlags::ALL_COMMANDS, raw::DependencyFlags::empty(), &[out], &[], &[]);
            d.end_command_buffer(cb).map_err(|e| format!("vk: end: {e:?}"))?;
            let fence = d.create_fence(&raw::FenceCreateInfo::default(), None).map_err(|e| format!("vk: a fence: {e:?}"))?;
            let r = binds.run_after(card, &[cb], fence).and_then(|()| d.wait_for_fences(&[fence], true, 10_000_000_000).map_err(|e| format!("vk: the wait for the card: {e:?}")));
            d.destroy_fence(fence, None);
            r
        })();
        d.destroy_command_pool(pool, None);
        r
    }
}

impl ID3D12Device {
    /// How a reserved resource's tiles lie (`crate::tiles`): their count, the packed levels,
    /// a standard tile's shape in texels, and from subresource `first` on as many subresource
    /// tilings as `*pnumsubresourcetilings` asks (the count written back is how many were;
    /// a packed level's is all zeros but its start, 0xFFFFFFFF, as Direct3D gives it). A
    /// resource that is not reserved has nothing written, as Direct3D does for one.
    pub unsafe fn GetResourceTiling<P0>(&self, ptiledresource: P0, pnumtilesforentireresource: Option<*mut u32>, ppackedmipdesc: Option<*mut D3D12_PACKED_MIP_INFO>, pstandardtileshapefornonpackedmips: Option<*mut D3D12_TILE_SHAPE>, pnumsubresourcetilings: Option<*mut u32>, firstsubresourcetilingtoget: u32, psubresourcetilingsfornonpackedmips: *mut D3D12_SUBRESOURCE_TILING)
    where
        P0: crate::core::Param<ID3D12Resource>,
    {
        let Some(r) = ptiledresource.param() else { return };
        let Some(sparse) = r.buffer().and_then(|b| b.sparse()).or_else(|| r.texture().and_then(|t| t.sparse())) else { return };
        let t = &sparse.tiling;
        unsafe {
            if let Some(p) = pnumtilesforentireresource.filter(|p| !p.is_null()) {
                *p = t.total;
            }
            if let Some(p) = ppackedmipdesc.filter(|p| !p.is_null()) {
                *p = match t.tail {
                    Some(tail) => D3D12_PACKED_MIP_INFO { NumStandardMips: t.levels.len() as u8, NumPackedMips: t.packed_levels as u8, NumTilesForPackedMips: tail.tiles, StartTileIndexInOverallResource: tail.start },
                    None => D3D12_PACKED_MIP_INFO { NumStandardMips: t.levels.len() as u8, NumPackedMips: 0, NumTilesForPackedMips: 0, StartTileIndexInOverallResource: 0 },
                };
            }
            if let Some(p) = pstandardtileshapefornonpackedmips.filter(|p| !p.is_null()) {
                *p = D3D12_TILE_SHAPE { WidthInTexels: t.shape.0, HeightInTexels: t.shape.1, DepthInTexels: t.shape.2 };
            }
            if let Some(n) = pnumsubresourcetilings.filter(|p| !p.is_null()) {
                // A buffer is one subresource of tiles in a row; a texture's are its levels'.
                let all: Vec<D3D12_SUBRESOURCE_TILING> = if t.buffer.is_some() {
                    vec![D3D12_SUBRESOURCE_TILING { WidthInTiles: t.total, HeightInTiles: 1, DepthInTiles: 1, StartTileIndexInOverallResource: 0 }]
                } else {
                    t.levels.iter().map(|l| D3D12_SUBRESOURCE_TILING { WidthInTiles: l.tiles.0, HeightInTiles: l.tiles.1 as u16, DepthInTiles: l.tiles.2 as u16, StartTileIndexInOverallResource: l.start }).chain((0..t.packed_levels).map(|_| D3D12_SUBRESOURCE_TILING { StartTileIndexInOverallResource: u32::MAX, ..Default::default() })).collect()
                };
                let want = *n as usize;
                let given: Vec<_> = all.into_iter().skip(firstsubresourcetilingtoget as usize).take(want).collect();
                if !psubresourcetilingsfornonpackedmips.is_null() {
                    std::ptr::copy_nonoverlapping(given.as_ptr(), psubresourcetilingsfornonpackedmips, given.len());
                }
                *n = given.len() as u32;
            }
        }
    }
}

impl ID3D12Device5 {
    /// Not yet written over Vulkan: nothing is done, and `pinfo` is left as it was. (Vulkan's
    /// counterpart is vkGetAccelerationStructureBuildSizesKHR; no ray-tracing structure is
    /// built over Vulkan yet.)
    pub unsafe fn GetRaytracingAccelerationStructurePrebuildInfo(&self, _pdesc: *const D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS, _pinfo: *mut D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO) {
        crate::work::owed!("ID3D12Device5::GetRaytracingAccelerationStructurePrebuildInfo");
    }
}

/// A resource description of the newer form as the older one: the newer form adds only a
/// sampler-feedback region, which its callers look at themselves.
fn desc_of(d: &D3D12_RESOURCE_DESC1) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC { Dimension: d.Dimension, Alignment: d.Alignment, Width: d.Width, Height: d.Height, DepthOrArraySize: d.DepthOrArraySize, MipLevels: d.MipLevels, Format: d.Format, SampleDesc: d.SampleDesc, Layout: d.Layout, Flags: d.Flags }
}

impl ID3D12Device10 {
    /// A buffer or a texture in a heap, as `ID3D12Device::CreatePlacedResource` places one,
    /// for a description of the newer form: a texture is to be found in the layout given, and
    /// may be viewed in the castable formats (as CreateCommittedResource3). A buffer's
    /// description with a sampler-feedback region is none Direct3D takes (E_INVALIDARG); a
    /// texture's is E_NOTIMPL by name. The other refusals are CreatePlacedResource's.
    /// `result__` is written on success only.
    pub unsafe fn CreatePlacedResource2<P0, T>(&self, pheap: P0, heapoffset: u64, pdesc: *const D3D12_RESOURCE_DESC1, initiallayout: D3D12_BARRIER_LAYOUT, _poptimizedclearvalue: Option<*const D3D12_CLEAR_VALUE>, pcastableformats: Option<&[super::Dxgi::Common::DXGI_FORMAT]>, result__: *mut Option<T>) -> crate::core::Result<()>
    where
        P0: crate::core::Param<ID3D12Heap>,
        T: crate::core::Interface,
    {
        let made = unsafe { self.placed2(pheap.param(), heapoffset, pdesc, initiallayout, pcastableformats.unwrap_or(&[])) }?.cast::<T>()?;
        if !result__.is_null() {
            unsafe { result__.write(Some(made)) };
        }
        Ok(())
    }

    /// CreatePlacedResource2's work, for the method and for the table's slot.
    unsafe fn placed2(&self, heap: Option<ID3D12Heap>, heapoffset: u64, pdesc: *const D3D12_RESOURCE_DESC1, layout: D3D12_BARRIER_LAYOUT, castable: &[super::Dxgi::Common::DXGI_FORMAT]) -> crate::core::Result<ID3D12Resource> {
        let Some(d1) = (unsafe { pdesc.as_ref() }) else { return Err(Error::new(E_INVALIDARG, "CreatePlacedResource2: no resource description")) };
        let desc = desc_of(d1);
        let feedback = d1.SamplerFeedbackMipRegion != D3D12_MIP_REGION::default();
        if is_texture(&desc) {
            if feedback {
                return Err(Error::not_yet("ID3D12Device10::CreatePlacedResource2 of a texture with a sampler-feedback region"));
            }
            return self.texture_placed(heap, heapoffset, &desc, crate::work::layout_of(layout), castable, "CreatePlacedResource2");
        }
        let desc = buffer_described(&desc)?;
        if feedback {
            return Err(Error::new(E_INVALIDARG, "CreatePlacedResource2: a buffer has no sampler-feedback region"));
        }
        self.placed(heap, heapoffset, desc, "CreatePlacedResource2")
    }

    /// Not yet written over Vulkan: E_NOTIMPL, and nothing is made or given back. (A reserved
    /// resource is address range with no memory until tiles are mapped; Vulkan's counterpart
    /// is a sparse buffer or image.)
    pub unsafe fn CreateReservedResource2<P3, T>(&self, pdesc: *const D3D12_RESOURCE_DESC, initiallayout: D3D12_BARRIER_LAYOUT, _poptimizedclearvalue: Option<*const D3D12_CLEAR_VALUE>, pprotectedsession: P3, pcastableformats: Option<&[super::Dxgi::Common::DXGI_FORMAT]>, result__: *mut Option<T>) -> crate::core::Result<()>
    where
        P3: crate::core::Param<ID3D12ProtectedResourceSession>,
        T: crate::core::Interface,
    {
        if pprotectedsession.param().is_some() {
            return Err(crate::core::Error::not_yet("ID3D12Device10::CreateReservedResource2 in a protected session"));
        }
        let Some(desc) = (unsafe { pdesc.as_ref() }) else { return Err(Error::new(E_INVALIDARG, "CreateReservedResource2: no resource description")) };
        let made = self.reserved(desc, crate::work::layout_of(initiallayout), pcastableformats.unwrap_or(&[]))?.cast::<T>()?;
        if !result__.is_null() {
            unsafe { result__.write(Some(made)) };
        }
        Ok(())
    }
}

/// CreatePlacedResource2's slot: the method's work, the resource given through the interface
/// asked (`out` null: only checked, S_FALSE, as Direct3D answers that).
unsafe extern "system" fn slot_create_placed_resource2(this: *mut c_void, heap: *mut c_void, offset: u64, desc: *const D3D12_RESOURCE_DESC1, layout: D3D12_BARRIER_LAYOUT, _clear: *const D3D12_CLEAR_VALUE, formats: u32, pformats: *const super::Dxgi::Common::DXGI_FORMAT, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    let dev = unsafe { ID3D12Device10::from_raw_borrowed(&this) }.expect("a device's table is called on a device");
    let heap = unsafe { ID3D12Heap::from_raw_borrowed(&heap) }.cloned();
    match unsafe { dev.placed2(heap, offset, desc, layout, args(formats, pformats)) } {
        Ok(_) if out.is_null() => HRESULT(1),
        Ok(made) => unsafe { (made.vtable().base__.base__.base__.base__.QueryInterface)(made.as_raw(), iid, out) },
        Err(e) => e.code(),
    }
}

impl ID3D12GraphicsCommandList {
    /// A compute root shader-resource view's address, kept in the list (`crate::work::State`).
    pub unsafe fn SetComputeRootShaderResourceView(&self, rootparameterindex: u32, bufferlocation: u64) {
        if let Some(l) = self.list() {
            l.set_arg(true, rootparameterindex, crate::work::Arg::View(bufferlocation));
        }
    }
}

impl ID3D12GraphicsCommandList4 {
    /// Not yet written over Vulkan: nothing is done, so no structure is built and nothing is
    /// written at the post-build destinations.
    pub unsafe fn BuildRaytracingAccelerationStructure(&self, _pdesc: *const D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC, _ppostbuildinfodescs: Option<&[D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC]>) {
        crate::work::owed!("ID3D12GraphicsCommandList4::BuildRaytracingAccelerationStructure");
    }

    /// Not yet written over Vulkan: nothing is done, and nothing is written at the destination.
    pub unsafe fn EmitRaytracingAccelerationStructurePostbuildInfo(&self, _pdesc: *const D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC, _psourceaccelerationstructuredata: &[u64]) {
        crate::work::owed!("ID3D12GraphicsCommandList4::EmitRaytracingAccelerationStructurePostbuildInfo");
    }

    /// Not yet written over Vulkan: nothing is done, so nothing is copied.
    pub unsafe fn CopyRaytracingAccelerationStructure(&self, _destaccelerationstructuredata: u64, _sourceaccelerationstructuredata: u64, _mode: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_COPY_MODE) {
        crate::work::owed!("ID3D12GraphicsCommandList4::CopyRaytracingAccelerationStructure");
    }
}

const _: () = assert!(size_of::<D3D12_TILED_RESOURCE_COORDINATE>() == 16 && size_of::<D3D12_TILE_REGION_SIZE>() == 16 && size_of::<D3D12_PACKED_MIP_INFO>() == 12 && size_of::<D3D12_SUBRESOURCE_TILING>() == 12 && size_of::<D3D12_TILE_SHAPE>() == 12 && size_of::<D3D12_FEATURE_DATA_GPU_VIRTUAL_ADDRESS_SUPPORT>() == 8);
const _: () = assert!(size_of::<D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE>() == 16 && size_of::<D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC>() == 48 && size_of::<D3D12_RAYTRACING_GEOMETRY_AABBS_DESC>() == 24 && size_of::<D3D12_RAYTRACING_GEOMETRY_DESC>() == 56 && size_of::<D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS>() == 24 && size_of::<D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC>() == 48);
const _: () = assert!(size_of::<D3D12_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO_DESC>() == 16 && size_of::<D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO>() == 24 && size_of::<D3D12_SERIALIZED_DATA_DRIVER_MATCHING_IDENTIFIER>() == 32 && size_of::<D3D12_SERIALIZED_RAYTRACING_ACCELERATION_STRUCTURE_HEADER>() == 56);
