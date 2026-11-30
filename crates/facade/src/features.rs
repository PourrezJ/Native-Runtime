//! Direct3D 12's questions about the card (`ID3D12Device::CheckFeatureSupport`, and the
//! feature level a device is made at), answered from what Vulkan says of it (`vk::Facts`).
//!
//! The rule: a field is answered "supported" only where a Vulkan property or feature of the
//! card says the same thing, and each such mapping is written beside it. A field with no such
//! mapping yet is answered with Direct3D's own value for absent (FALSE, tier 0, "not
//! supported"), never with a guess. A question that cannot be answered that way (the card's
//! address bits) answers E_NOTIMPL by name and leaves the caller's structure as it was. A
//! feature the runtime does not ask is not known here and is E_INVALIDARG, which is
//! Direct3D's answer for a feature it does not know.
//!
//! These answers say what the card can do, not what this port has written: a call that would
//! use a capability not written (a ray query, tessellation) still answers "not yet written"
//! itself.
//!
//! Three answers are what pipelines and draws (`crate::pipelines`, `crate::views`) keep:
//! - the shader model (`shader_model`): programs of that model, translated to SPIR-V, run on
//!   this card (the translator's SPIR-V; DXIL itself is refused);
//! - the root signature version (`ROOT_SIGNATURE_VERSION`): root signatures of that version
//!   are read and bound;
//! - the sizes of the shader-visible descriptor heaps (`visible_heap_sizes`, OPTIONS19):
//!   every slot of a heap that large is reachable by a program (each heap is one Vulkan set).

use crate::core::{Error, Result, BOOL};
use crate::Win32::Foundation::E_INVALIDARG;
use crate::Win32::Graphics::Direct3D::*;
use crate::Win32::Graphics::Direct3D12::*;
use std::ffi::c_void;
use vk::ash::vk as raw;

/// Direct3D's tiers and states by their numbers (d3d12.h), where the bindings' names for them
/// are not among those the runtime uses.
const RESOURCE_BINDING_TIER_1: i32 = 1;
const RESOURCE_BINDING_TIER_3: i32 = 3;
const RESOURCE_HEAP_TIER_1: i32 = 1;
const RAYTRACING_TIER_1_0: i32 = 10;
const RAYTRACING_TIER_1_1: i32 = 11;
const MESH_SHADER_TIER_1: i32 = 10;
const TRI_STATE_UNKNOWN: i32 = -1;

/// Resource binding tier 3 (every kind of view in tables of any size, indexed freely by a
/// program, over a heap of a million descriptors) from Vulkan's descriptor indexing: arrays
/// indexed at run time, partly bound and updated after binding for every kind of descriptor
/// (`Facts::descriptor_indexing`), with room for a million such descriptors in all pools
/// (maxUpdateAfterBindDescriptorsInAllPools). Short of that the answer is tier 1, the least
/// Direct3D 12 has.
fn binding_tier(f: &vk::Facts) -> i32 {
    if f.descriptor_indexing && f.max_update_after_bind_descriptors >= 1_000_000 { RESOURCE_BINDING_TIER_3 } else { RESOURCE_BINDING_TIER_1 }
}

/// Typed loads from unordered-access views of the formats Direct3D lists beyond the three
/// 32-bit ones (16- and 8-bit, one and four channels): Vulkan's
/// shaderStorageImageExtendedFormats, which makes those same formats storage formats on the card.
fn typed_uav_loads(f: &vk::Facts) -> bool {
    f.core.shader_storage_image_extended_formats == raw::TRUE
}

/// Direct3D's shader models by their numbers (major * 16 + minor).
const SHADER_MODEL_5_1: i32 = 0x51;
const SHADER_MODEL_6_0: i32 = 0x60;
const SHADER_MODEL_6_6: i32 = 0x66;

/// The highest shader model programs can be promised on this card (a promise the pipeline
/// work must keep: see the module's text). From what a model needs of the card that Vulkan
/// can say:
/// - 6.6, which the runtime's translated programs are written to: views and samplers taken
///   straight from the descriptor heaps by index (Vulkan's descriptor indexing, the same test
///   as resource binding tier 3), on a card that speaks Vulkan 1.3 (SPIR-V 1.6, the 8- and
///   16-bit and 64-bit integer types by their own features, demoting discards). The models
///   between 6.0 and 6.6 add only what is optional in Direct3D and answered by its own
///   feature bits (wave operations, 16-bit types, mesh programs, ray tracing), so they are
///   not told apart here;
/// - 6.0 on a card with Vulkan 1.1 at least (SPIR-V 1.3): the first model of the DXIL form;
/// - else 5.1, the model every Direct3D 12 device has.
/// 6.7 and 6.8 are not promised on any card: what they add has not been read against Vulkan.
fn shader_model(card: &vk::Card) -> i32 {
    let f = card.facts();
    if binding_tier(f) >= RESOURCE_BINDING_TIER_3 && f.api_version >= raw::API_VERSION_1_3 {
        SHADER_MODEL_6_6
    } else if f.api_version >= raw::API_VERSION_1_1 {
        SHADER_MODEL_6_0
    } else {
        SHADER_MODEL_5_1
    }
}

/// The highest root signature version promised: 1.1 (2). A version is a form of the
/// description, not a capability of the card: 1.1 adds flags that say how static a range's
/// descriptors and data are, which are advice a reader may ignore. 1.2 (static samplers'
/// flags for integer border colours) is not promised: it has not been read against Vulkan's
/// samplers.
const ROOT_SIGNATURE_VERSION: i32 = 2;

/// The descriptors one stage may reach beside the two heaps: the root's own (constants and
/// views, at most 64 a root signature) and static samplers (at most 2032), rounded up.
const VIEWS_MARGIN: u32 = 4096;

/// The views a heap may have (`visible_heap_sizes`), for a sampler heap of `samplers`.
pub(crate) fn views_most(f: &vk::Facts, samplers: u32) -> u32 {
    let mutable = f.max_stage_update_after_bind.saturating_sub(samplers + VIEWS_MARGIN) / crate::views::VIEW_KINDS as u32;
    f.max_set_sampled_images.min(f.max_set_storage_images).min(f.max_set_uniform_buffers).min(f.max_set_storage_buffers).min(f.max_update_after_bind_descriptors / 4).min(mutable)
}

/// Direct3D's own limit for a shader-visible sampler heap.
const MAX_SHADER_VISIBLE_SAMPLERS: u32 = 2048;

/// The most slots a shader-visible heap may have on this card: (views, samplers). A heap
/// here is this crate's own table, so the limit is what the later work can give a program
/// (a promise: see the module's text). A slot of a view heap may hold any kind of view, and
/// a program indexes the heap freely, so each of Vulkan's kinds of descriptor needs an array
/// as long as the heap, updated after binding: the answer for views is the least of the
/// card's per-set limits for sampled pictures, storage pictures, uniform buffers and storage
/// buffers (maxDescriptorSetUpdateAfterBind*), and no more than a quarter of what all pools
/// may hold together, so the four arrays fit. For samplers: the card's per-set limit, and
/// Direct3D's own 2048 at most. Both 0 on a card without descriptor indexing: there no
/// program could be given a heap at all.
///
/// Since draws are written, a view heap is two arrays of Vulkan's mutable descriptors (pictures
/// of two kinds, buffers of four: `crate::views`), each of which counts against a stage's limit
/// of all descriptors updated after binding once for each kind of its list: the views are also
/// at most a sixth (`crate::views::VIEW_KINDS`) of what one
/// stage may reach (maxPerStageUpdateAfterBindResources), less the sampler heap's and a
/// margin for the root's own (`VIEWS_MARGIN`).
pub(crate) fn visible_heap_sizes(card: &vk::Card) -> (u32, u32) {
    let f = card.facts();
    if !f.descriptor_indexing {
        return (0, 0);
    }
    let samplers = f.max_set_samplers.min(MAX_SHADER_VISIBLE_SAMPLERS);
    (views_most(f, samplers), samplers)
}

/// The feature level a device on this card is made at, or what the card lacks for the least
/// one. Read from Vulkan's features where Direct3D's table of levels has a counterpart there:
/// - 11_0: geometry and tessellation programs, independent blend, cube arrays, per-sample
///   shading, dual-source blend, depth clamp and bias clamp, wireframe fill, precise occlusion
///   queries, clip and cull distances, a first instance in indirect draws, 32-bit indices,
///   anisotropic filtering, several viewports, BC textures, storage writes in fragment programs.
/// - 11_1: also logic operations at the output and storage writes in every stage.
/// - 12_0: also resource binding tier 2 or more (only tier 3 is derived here) and the typed
///   loads above.
/// - 12_1 needs conservative rasterization and rasterizer-ordered views, neither of which is
///   answered from Vulkan yet, so no card is said to reach it.
pub(crate) fn feature_level(card: &vk::Card) -> std::result::Result<D3D_FEATURE_LEVEL, String> {
    let f = card.facts();
    let c = &f.core;
    let floor = [
        ("geometryShader", c.geometry_shader),
        ("tessellationShader", c.tessellation_shader),
        ("independentBlend", c.independent_blend),
        ("imageCubeArray", c.image_cube_array),
        ("sampleRateShading", c.sample_rate_shading),
        ("dualSrcBlend", c.dual_src_blend),
        ("depthClamp", c.depth_clamp),
        ("depthBiasClamp", c.depth_bias_clamp),
        ("fillModeNonSolid", c.fill_mode_non_solid),
        ("occlusionQueryPrecise", c.occlusion_query_precise),
        ("shaderClipDistance", c.shader_clip_distance),
        ("shaderCullDistance", c.shader_cull_distance),
        ("drawIndirectFirstInstance", c.draw_indirect_first_instance),
        ("fullDrawIndexUint32", c.full_draw_index_uint32),
        ("samplerAnisotropy", c.sampler_anisotropy),
        ("multiViewport", c.multi_viewport),
        ("textureCompressionBC", c.texture_compression_bc),
        ("fragmentStoresAndAtomics", c.fragment_stores_and_atomics),
    ];
    let lacks: Vec<&str> = floor.iter().filter(|x| x.1 != raw::TRUE).map(|x| x.0).collect();
    if !lacks.is_empty() {
        return Err(format!("{} lacks what Direct3D feature level 11_0 needs: {}", card.name(), lacks.join(", ")));
    }
    if c.logic_op != raw::TRUE || c.vertex_pipeline_stores_and_atomics != raw::TRUE {
        return Ok(D3D_FEATURE_LEVEL_11_0);
    }
    if binding_tier(f) < RESOURCE_BINDING_TIER_3 || !typed_uav_loads(f) {
        return Ok(D3D_FEATURE_LEVEL_11_1);
    }
    Ok(D3D_FEATURE_LEVEL_12_0)
}

/// CheckFeatureSupport's work: `data`'s `size` bytes are the structure of `feature`, filled
/// with the card's answers. E_INVALIDARG for a null structure, a size that is not the
/// structure's, and a feature not known here; E_NOTIMPL by name for a question that waits on
/// a part of Direct3D not yet written over Vulkan.
pub(crate) unsafe fn check(card: &vk::Card, feature: D3D12_FEATURE, data: *mut c_void, size: u32) -> Result<()> {
    let f = card.facts();
    let on = |b: raw::Bool32| BOOL::from(b == raw::TRUE);
    // The caller's structure as `T`, when it is one of `T`'s size.
    unsafe fn out<'a, T>(data: *mut c_void, size: u32) -> Result<&'a mut T> {
        if data.is_null() || size as usize != size_of::<T>() {
            return Err(Error::new(E_INVALIDARG, "CheckFeatureSupport: the structure given is not the feature's"));
        }
        Ok(unsafe { &mut *(data as *mut T) })
    }
    match feature {
        D3D12_FEATURE_D3D12_OPTIONS => {
            *unsafe { out::<D3D12_FEATURE_DATA_D3D12_OPTIONS>(data, size) }? = D3D12_FEATURE_DATA_D3D12_OPTIONS {
                // Vulkan's shaderFloat64: 64-bit floats in programs.
                DoublePrecisionFloatShaderOps: on(f.core.shader_float64),
                // Vulkan's logicOp: logic operations at the output.
                OutputMergerLogicOp: on(f.core.logic_op),
                // No mapping yet (Vulkan's 16-bit types are another thing than HLSL's minimum precision): none.
                MinPrecisionSupport: D3D12_SHADER_MIN_PRECISION_SUPPORT(0),
                // No mapping yet (Vulkan's sparse resources are the counterpart; which of their features make which tier is not written): not supported.
                TiledResourcesTier: D3D12_TILED_RESOURCES_TIER(0),
                ResourceBindingTier: D3D12_RESOURCE_BINDING_TIER(binding_tier(f)),
                // VK_EXT_shader_stencil_export: a fragment program writes the stencil reference.
                PSSpecifiedStencilRefSupported: f.stencil_export.into(),
                TypedUAVLoadAdditionalFormats: typed_uav_loads(f).into(),
                // No mapping yet (VK_EXT_fragment_shader_interlock is the counterpart, not asked yet): absent.
                ROVsSupported: false.into(),
                // No mapping yet (VK_EXT_conservative_rasterization is the counterpart, not asked yet): not supported.
                ConservativeRasterizationTier: D3D12_CONSERVATIVE_RASTERIZATION_TIER(0),
                // Vulkan has no figure for the width of a buffer's card address: 0, "not said".
                MaxGPUVirtualAddressBitsPerResource: 0,
                // Direct3D's 64 KiB standard swizzle has no Vulkan counterpart: absent.
                StandardSwizzle64KBSupported: false.into(),
                // One card is opened: no sharing between nodes or adapters.
                CrossNodeSharingTier: D3D12_CROSS_NODE_SHARING_TIER(0),
                CrossAdapterRowMajorTextureSupported: false.into(),
                // Vulkan 1.2's shaderOutputLayer and shaderOutputViewportIndex: a vertex program writes both.
                VPAndRTArrayIndexFromAnyShaderFeedingRasterizerSupportedWithoutGSEmulation: (f.shader_output_layer && f.shader_output_viewport_index).into(),
                // Tier 1, the least (a heap for one class of resource): what a card's memory types allow for textures is not asked yet.
                ResourceHeapTier: D3D12_RESOURCE_HEAP_TIER(RESOURCE_HEAP_TIER_1),
            };
        }
        D3D12_FEATURE_D3D12_OPTIONS1 => {
            use raw::SubgroupFeatureFlags as S;
            // HLSL's wave operations are Vulkan's subgroup operations (basic, vote, arithmetic,
            // ballot, shuffle for a lane read, quad for the quad reads), in compute and
            // fragment programs at least, which is where Direct3D has them.
            let waves = f.subgroup_operations.contains(S::BASIC | S::VOTE | S::ARITHMETIC | S::BALLOT | S::SHUFFLE | S::QUAD) && f.subgroup_stages.contains(raw::ShaderStageFlags::COMPUTE | raw::ShaderStageFlags::FRAGMENT);
            // The smallest and largest subgroup a program may run with (Vulkan 1.3's
            // minSubgroupSize and maxSubgroupSize), else the card's one subgroup size.
            let (least, most) = if f.max_subgroup_size != 0 { (f.min_subgroup_size, f.max_subgroup_size) } else { (f.subgroup_size, f.subgroup_size) };
            *unsafe { out::<D3D12_FEATURE_DATA_D3D12_OPTIONS1>(data, size) }? = D3D12_FEATURE_DATA_D3D12_OPTIONS1 {
                WaveOps: waves.into(),
                WaveLaneCountMin: least,
                WaveLaneCountMax: most,
                // Vulkan has no figure for the lanes of the whole card: 0, "not said".
                TotalLaneCount: 0,
                // A rule of Direct3D's about which states a compute or copy list may name; nothing here checks states: absent.
                ExpandedComputeResourceStates: false.into(),
                // Vulkan's shaderInt64: 64-bit integers in programs.
                Int64ShaderOps: on(f.core.shader_int64),
            };
        }
        D3D12_FEATURE_D3D12_OPTIONS5 => {
            // Ray tracing tier 1.0 is acceleration structures and ray tracing pipelines
            // (VK_KHR_acceleration_structure, VK_KHR_ray_tracing_pipeline); 1.1 adds inline
            // queries (VK_KHR_ray_query) and indirect traces (rayTracingPipelineTraceRaysIndirect).
            let pipelines = f.acceleration_structure && f.ray_tracing_pipeline;
            let tier = if pipelines && f.ray_query && f.trace_rays_indirect { RAYTRACING_TIER_1_1 } else if pipelines { RAYTRACING_TIER_1_0 } else { 0 };
            *unsafe { out::<D3D12_FEATURE_DATA_D3D12_OPTIONS5>(data, size) }? = D3D12_FEATURE_DATA_D3D12_OPTIONS5 {
                // Tiled resources are not answered (see OPTIONS): absent.
                SRVOnlyTiledResourceTier3: false.into(),
                // Tier 0: render passes are the runtime's to emulate, as Direct3D says of that tier.
                RenderPassesTier: D3D12_RENDER_PASS_TIER(0),
                RaytracingTier: D3D12_RAYTRACING_TIER(tier),
            };
        }
        D3D12_FEATURE_D3D12_OPTIONS7 => {
            *unsafe { out::<D3D12_FEATURE_DATA_D3D12_OPTIONS7>(data, size) }? = D3D12_FEATURE_DATA_D3D12_OPTIONS7 {
                // VK_EXT_mesh_shader with both its programs (Direct3D's mesh and amplification shaders).
                MeshShaderTier: D3D12_MESH_SHADER_TIER(if f.mesh_shader && f.task_shader { MESH_SHADER_TIER_1 } else { 0 }),
                // Sampler feedback has no Vulkan counterpart: not supported.
                SamplerFeedbackTier: D3D12_SAMPLER_FEEDBACK_TIER(0),
            };
        }
        D3D12_FEATURE_D3D12_OPTIONS12 => {
            *unsafe { out::<D3D12_FEATURE_DATA_D3D12_OPTIONS12>(data, size) }? = D3D12_FEATURE_DATA_D3D12_OPTIONS12 {
                // Not known from Vulkan (it is a detail of the statistic's counting): Direct3D's "unknown".
                MSPrimitivesPipelineStatisticIncludesCulledPrimitives: D3D12_TRI_STATE(TRI_STATE_UNKNOWN),
                // Enhanced barriers give a barrier its stages, its accesses and a texture's
                // layout, each named: Vulkan's own model, with Vulkan 1.3's synchronization2.
                EnhancedBarriersSupported: f.synchronization2.into(),
                // Casts between formats outside one typeless family (Vulkan's mutable format needs only the same texel size, but a texture here checks the castable list by that alone, not by Direct3D's relaxed rules): absent.
                RelaxedFormatCastingSupported: false.into(),
            };
        }
        D3D12_FEATURE_D3D12_OPTIONS13 => {
            *unsafe { out::<D3D12_FEATURE_DATA_D3D12_OPTIONS13>(data, size) }? = D3D12_FEATURE_DATA_D3D12_OPTIONS13 {
                // Every Vulkan card: a copy between a buffer and a texture takes any row length
                // and any buffer offset on the texel's own size (the 256- and 512-byte lines
                // are Direct3D's; Vulkan's "optimal" alignments are advice, not a rule).
                UnrestrictedBufferTextureCopyPitchSupported: true.into(),
                // The rest: not looked at against Vulkan yet, so absent.
                UnrestrictedVertexElementAlignmentSupported: false.into(),
                InvertedViewportHeightFlipsYSupported: false.into(),
                InvertedViewportDepthFlipsZSupported: false.into(),
                TextureCopyBetweenDimensionsSupported: false.into(),
                AlphaBlendFactorSupported: false.into(),
            };
        }
        D3D12_FEATURE_D3D12_OPTIONS16 => {
            *unsafe { out::<D3D12_FEATURE_DATA_D3D12_OPTIONS16>(data, size) }? = D3D12_FEATURE_DATA_D3D12_OPTIONS16 {
                // Vulkan sets the depth bias, its clamp and its slope while drawing
                // (vkCmdSetDepthBias); the clamp needs depthBiasClamp.
                DynamicDepthBiasSupported: on(f.core.depth_bias_clamp),
                // A GPU upload heap is the card's own memory written by the processor: a
                // Vulkan memory type that is device-local and host-visible in a heap of the
                // card's own. The same question CreateHeap asks for such a heap.
                GPUUploadHeapSupported: card.memory_type_for(vk::Place::CardWritable).is_some().into(),
            };
        }
        D3D12_FEATURE_SHADER_MODEL => {
            // The caller writes the highest model it knows; the answer is that or the card's, whichever is lower.
            let d = unsafe { out::<D3D12_FEATURE_DATA_SHADER_MODEL>(data, size) }?;
            d.HighestShaderModel = D3D_SHADER_MODEL(d.HighestShaderModel.0.min(shader_model(card)));
        }
        D3D12_FEATURE_ROOT_SIGNATURE => {
            // As the shader model: the lower of the version asked and the one promised.
            let d = unsafe { out::<D3D12_FEATURE_DATA_ROOT_SIGNATURE>(data, size) }?;
            d.HighestVersion = D3D_ROOT_SIGNATURE_VERSION(d.HighestVersion.0.min(ROOT_SIGNATURE_VERSION));
        }
        D3D12_FEATURE_D3D12_OPTIONS19 => {
            let (views, samplers) = visible_heap_sizes(card);
            *unsafe { out::<D3D12_FEATURE_DATA_D3D12_OPTIONS19>(data, size) }? = D3D12_FEATURE_DATA_D3D12_OPTIONS19 {
                // Rules of drawing, none looked at against Vulkan yet (no draw is written): absent.
                MismatchingOutputDimensionsSupported: false.into(),
                SupportedSampleCountsWithNoOutputs: 1,
                PointSamplingAddressesNeverRoundUp: false.into(),
                RasterizerDesc2Supported: false.into(),
                NarrowQuadrilateralLinesSupported: false.into(),
                AnisoFilterWithPointMipSupported: false.into(),
                MaxSamplerDescriptorHeapSize: samplers,
                // Static samplers will be samplers of the pipeline's own, not slots of the heap: the same size.
                MaxSamplerDescriptorHeapSizeWithStaticSamplers: samplers,
                MaxViewDescriptorHeapSize: views,
                // No heap for compute programs alone is told apart here: absent.
                ComputeOnlyCustomHeapSupported: false.into(),
            };
        }
        D3D12_FEATURE_FORMAT_SUPPORT => {
            // What Vulkan says of the format's counterpart (`formats::support` has each bit's
            // source). A format not in the table is not known here: that is said, and the
            // structure is left as it was.
            let d = unsafe { out::<D3D12_FEATURE_DATA_FORMAT_SUPPORT>(data, size) }?;
            let Some((s1, s2)) = crate::formats::support(card, d.Format) else {
                return Err(Error::new(crate::Win32::Foundation::E_NOTIMPL, format!("CheckFeatureSupport: DXGI format {} is not in the table of formats written over Vulkan", d.Format.0)));
            };
            (d.Support1, d.Support2) = (D3D12_FORMAT_SUPPORT1(s1), D3D12_FORMAT_SUPPORT2(s2));
        }
        D3D12_FEATURE_FORMAT_INFO => {
            // The planes of a format: two for a depth-stencil family, else one (the table's).
            let d = unsafe { out::<D3D12_FEATURE_DATA_FORMAT_INFO>(data, size) }?;
            let Some(i) = crate::formats::info(d.Format) else {
                return Err(Error::new(crate::Win32::Foundation::E_NOTIMPL, format!("CheckFeatureSupport: DXGI format {} is not in the table of formats written over Vulkan", d.Format.0)));
            };
            d.PlaneCount = i.planes as u8;
        }
        // Vulkan says nothing of how many address bits one resource or the process may have.
        D3D12_FEATURE_GPU_VIRTUAL_ADDRESS_SUPPORT => return Err(Error::not_yet("ID3D12Device::CheckFeatureSupport of the card's address bits")),
        other => return Err(Error::new(E_INVALIDARG, format!("CheckFeatureSupport: feature {} is not one the runtime asks, and is not answered", other.0))),
    }
    Ok(())
}
