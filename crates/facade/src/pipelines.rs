//! Pipeline states over Vulkan: a root signature's pipeline layout, and graphics, mesh and
//! compute pipelines made from SPIR-V programs.
//!
//! **Programs.** Vulkan runs SPIR-V only: a pipeline's programs must be SPIR-V (the
//! translator's, `crates/xlate`'s `emit::spirv`, which the Linux build of gfx hands over in the
//! same D3D12_SHADER_BYTECODE fields that carry DXIL on Windows). A program is recognised by
//! SPIR-V's magic word; DXIL is refused by name (E_NOTIMPL: no DXIL is turned into SPIR-V
//! here). Each program is fitted to the pipeline before Vulkan is given it (`crate::spirv`):
//! its resources moved to the layout's sets, a pixel program's inputs to where the stage
//! before writes their semantics, a vertex program's inputs found for the input layout.
//!
//! **The layout of a root signature** (`RootLayout`, made at its first pipeline), four sets:
//! - set 0 (`PUSH`), pushed with each draw (VK_KHR_push_descriptor): at binding `p`, root
//!   parameter `p` when it is constants (a uniform buffer the list fills from its upload
//!   ring), a root CBV (a uniform buffer at the address set) or a root SRV or UAV (a storage
//!   buffer at the address set). A descriptor table has no binding: the contract's programs
//!   reach the heaps directly, and a program that would read a table finds nothing to bind
//!   (its pipeline is refused, by name).
//! - set 1 (`VIEWS`): the view heap's picture set (`crate::views`), shared by every layout:
//!   what a program's picture variables of the heap read.
//! - set 2 (`SAMPLERS`): the sampler heap's set, likewise.
//! - set 3 (`STATICS`): the static samplers, binding `k` the signature's `k`th, immutable: the
//!   layout's own set, made with it and bound with every draw.
//! - set 4 (`BUFFER_VIEWS`): the view heap's buffer set, what its buffer variables (plain and
//!   typed) read: the same slots, so that a read of a slot through the other kind than its
//!   view's reads the null descriptor (`crate::views::HeapSet`).
//!
//! **Graphics pipelines** use dynamic rendering (the colour and depth formats are the
//! pipeline's, no render pass object) and, as dynamic state, what Direct3D sets on the list:
//! viewports and scissor rectangles (with their count), the stencil reference, the blend
//! factor, the depth bounds (where the card has them), and for a vertex pipeline the
//! topology (within the pipeline's type), primitive restart (on for strips with a cut value)
//! and the vertex buffers' strides. A mesh pipeline (VK_EXT_mesh_shader) has none of the last
//! three. Direct3D's y axis points up in clip space and Vulkan's down: draws give Vulkan the
//! viewport flipped (`crate::work`), so a triangle's winding is the same on screen in both,
//! and the rasterizer's front face is Direct3D's as given.
//!
//! **Made once**: a Vulkan pipeline cache, kept on disk under `ONYX_CACHE` (`pipelines/`, by
//! card), loaded at the first pipeline and written every 30 s while new pipelines are made.
//!
//! NOT YET WRITTEN, each refused by name: hull and domain programs (tessellation), stream
//! output, view instancing, forced sample counts, a rasterizer, depth-stencil or other
//! subobject of a later version than the ones read here (`stream`), pipeline libraries.

use crate::core::Interface;
use crate::roots::{Holds, Signature};
use crate::spirv::{self, Module, Stage};
use crate::Win32::Graphics::Direct3D12::*;
use crate::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
use std::sync::{Arc, OnceLock};
use vk::ash::vk as raw;

/// The sets of every layout (the module's text says what each holds).
pub(crate) const PUSH: u32 = 0;
pub(crate) const VIEWS: u32 = 1;
pub(crate) const SAMPLERS: u32 = 2;
pub(crate) const STATICS: u32 = 3;
pub(crate) const BUFFER_VIEWS: u32 = 4;

/// What a root parameter is, for the push set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ParamKind {
    /// 32-bit constants: so many of them.
    Constants(u32),
    Cbv,
    Srv,
    Uav,
    Table,
}

/// A root parameter as the layout keeps it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Param {
    pub index: u32,
    pub kind: ParamKind,
    register: u32,
    space: u32,
    visibility: u32,
}

/// A root signature's Vulkan layout (the module's text).
pub(crate) struct RootLayout {
    card: Arc<vk::Card>,
    pub layout: raw::PipelineLayout,
    push: raw::DescriptorSetLayout,
    statics_layout: raw::DescriptorSetLayout,
    statics_pool: raw::DescriptorPool,
    /// The static samplers' set.
    pub statics: raw::DescriptorSet,
    /// Every root parameter, by index.
    pub params: Vec<Param>,
    /// The static samplers: (register, space, visibility).
    samplers: Vec<(u32, u32, u32)>,
}
unsafe impl Send for RootLayout {}
unsafe impl Sync for RootLayout {}

impl Drop for RootLayout {
    fn drop(&mut self) {
        let d = &self.card.device;
        unsafe {
            d.destroy_pipeline_layout(self.layout, None);
            d.destroy_descriptor_set_layout(self.push, None);
            d.destroy_descriptor_pool(self.statics_pool, None);
            d.destroy_descriptor_set_layout(self.statics_layout, None);
        }
        use vk::census::{gone, Kind};
        gone(Kind::PipelineLayout, 1);
        gone(Kind::SetLayout, 2);
        gone(Kind::DescriptorPool, 1);
    }
}

/// A root signature's layout, made at the first ask and kept with it (or why none can be made).
pub(crate) fn layout_of(root: &ID3D12RootSignature) -> Result<Arc<RootLayout>, String> {
    let crate::object::Kind::RootSignature { signature, layout, .. } = &root.0.kind else { return Err("not a root signature".into()) };
    layout.get_or_init(|| RootLayout::new(signature).map(Arc::new)).clone()
}

impl RootLayout {
    fn new(sig: &Signature) -> Result<RootLayout, String> {
        let shared = crate::views::shared()?;
        let card = shared.card.clone();
        let d = &card.device;
        let mut params = Vec::new();
        let mut push = Vec::new();
        for (i, p) in sig.parameters.iter().enumerate() {
            let (kind, register, space) = match &p.holds {
                Holds::Table(_) => (ParamKind::Table, 0, 0),
                Holds::Constants(c) => (ParamKind::Constants(c.Num32BitValues), c.ShaderRegister, c.RegisterSpace),
                Holds::View(v) => (
                    match p.kind {
                        2 => ParamKind::Cbv,
                        3 => ParamKind::Srv,
                        _ => ParamKind::Uav,
                    },
                    v.ShaderRegister,
                    v.RegisterSpace,
                ),
            };
            let ty = match kind {
                ParamKind::Table => None,
                ParamKind::Constants(_) | ParamKind::Cbv => Some(raw::DescriptorType::UNIFORM_BUFFER),
                ParamKind::Srv | ParamKind::Uav => Some(raw::DescriptorType::STORAGE_BUFFER),
            };
            if let Some(ty) = ty {
                push.push(raw::DescriptorSetLayoutBinding::default().binding(i as u32).descriptor_type(ty).descriptor_count(1).stage_flags(raw::ShaderStageFlags::ALL));
            }
            params.push(Param { index: i as u32, kind, register, space, visibility: p.visibility });
        }
        let most = card.enabled().push_descriptors;
        if push.len() as u32 > most {
            return Err(format!("a root signature of {} constants and root views, more than the {most} descriptors the card pushes", push.len()));
        }
        let samplers: Vec<raw::Sampler> = sig.samplers.iter().map(|s| crate::views::sampler(&crate::views::static_sampler_of(s))).collect::<Result<_, _>>()?;
        let statics: Vec<raw::DescriptorSetLayoutBinding> = (0..samplers.len()).map(|k| raw::DescriptorSetLayoutBinding::default().binding(k as u32).descriptor_type(raw::DescriptorType::SAMPLER).descriptor_count(1).stage_flags(raw::ShaderStageFlags::ALL).immutable_samplers(&samplers[k..k + 1])).collect();
        unsafe {
            let push_layout = d.create_descriptor_set_layout(&raw::DescriptorSetLayoutCreateInfo::default().flags(raw::DescriptorSetLayoutCreateFlags::PUSH_DESCRIPTOR_KHR).bindings(&push), None).map_err(|e| format!("vk: a root signature's push set layout: {e:?}"))?;
            let statics_layout = match d.create_descriptor_set_layout(&raw::DescriptorSetLayoutCreateInfo::default().bindings(&statics), None) {
                Ok(l) => l,
                Err(e) => {
                    d.destroy_descriptor_set_layout(push_layout, None);
                    return Err(format!("vk: a root signature's static samplers' set layout: {e:?}"));
                }
            };
            let sizes = [raw::DescriptorPoolSize { ty: raw::DescriptorType::SAMPLER, descriptor_count: samplers.len().max(1) as u32 }];
            let made = d.create_descriptor_pool(&raw::DescriptorPoolCreateInfo::default().max_sets(1).pool_sizes(&sizes), None).and_then(|pool| match d.allocate_descriptor_sets(&raw::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&[statics_layout])) {
                Ok(s) => Ok((pool, s[0])),
                Err(e) => {
                    d.destroy_descriptor_pool(pool, None);
                    Err(e)
                }
            });
            let (statics_pool, statics_set) = match made {
                Ok(m) => m,
                Err(e) => {
                    d.destroy_descriptor_set_layout(push_layout, None);
                    d.destroy_descriptor_set_layout(statics_layout, None);
                    return Err(format!("vk: a root signature's static samplers' set: {e:?}"));
                }
            };
            let sets = [push_layout, shared.views, shared.samplers, statics_layout, shared.view_buffers];
            let layout = match d.create_pipeline_layout(&raw::PipelineLayoutCreateInfo::default().set_layouts(&sets), None) {
                Ok(l) => l,
                Err(e) => {
                    d.destroy_descriptor_pool(statics_pool, None);
                    d.destroy_descriptor_set_layout(push_layout, None);
                    d.destroy_descriptor_set_layout(statics_layout, None);
                    return Err(format!("vk: a root signature's pipeline layout: {e:?}"));
                }
            };
            {
                use vk::census::{made, Kind};
                made(Kind::PipelineLayout, 1);
                made(Kind::SetLayout, 2);
                made(Kind::DescriptorPool, 1);
            }
            Ok(RootLayout {
                card: card.clone(),
                layout,
                push: push_layout,
                statics_layout,
                statics_pool,
                statics: statics_set,
                params,
                samplers: sig.samplers.iter().map(|s| (s.ShaderRegister, s.RegisterSpace, s.ShaderVisibility.0 as u32)).collect(),
            })
        }
    }
}

/// Direct3D's visibility of a stage (D3D12_SHADER_VISIBILITY; compute: all).
fn visibility(stage: Stage) -> u32 {
    match stage {
        Stage::Vertex => 1,
        Stage::Hull => 2,
        Stage::Domain => 3,
        Stage::Geometry => 4,
        Stage::Pixel => 5,
        Stage::Task => 6,
        Stage::Mesh => 7,
        Stage::Compute => 0,
    }
}

/// A root parameter or static sampler of visibility `v` is seen by a stage of visibility `stage`.
fn sees(v: u32, stage: u32) -> bool {
    v == 0 || stage == 0 || v == stage
}

/// Every resource of a program moved to its place in the layout (the binding contract's place
/// to the layout's: the module's text). An error names a resource the layout has no place for.
fn fit(m: &mut Module, layout: &RootLayout) -> Result<(), String> {
    let stage = visibility(m.stage);
    let resources: Vec<spirv::Var> = m.resources().cloned().collect();
    for v in resources {
        let (set, binding) = (v.set.map_or(0, |s| s.value), v.binding.map_or(0, |b| b.value));
        let to = match (set, binding) {
            (0, 0) => layout.params.iter().find(|p| matches!(p.kind, ParamKind::Constants(_) | ParamKind::Cbv) && p.register == 0 && p.space == 0 && sees(p.visibility, stage)).map(|p| (PUSH, p.index)),
            (0, n) => layout.samplers.iter().position(|s| s.0 == n - 1 && s.1 == 0 && sees(s.2, stage)).map(|k| (STATICS, k as u32)),
            (1, i) => {
                let want = match v.class {
                    spirv::CLASS_UNIFORM => Some(ParamKind::Cbv),
                    _ => None,
                };
                let views = || layout.params.iter().filter(|p| matches!(p.kind, ParamKind::Cbv | ParamKind::Srv | ParamKind::Uav) && p.register == i && p.space == 1 && sees(p.visibility, stage));
                views().find(|p| want.is_none_or(|w| p.kind == w) && (want.is_some() || p.kind != ParamKind::Cbv)).or_else(|| views().next()).map(|p| (PUSH, p.index))
            }
            (2, _) => Some((if v.picture { VIEWS } else { BUFFER_VIEWS }, 0)),
            (3, _) => Some((SAMPLERS, 0)),
            _ => None,
        };
        let (s, b) = to.ok_or_else(|| format!("its {:?} program reads (set {set}, binding {binding}), which the root signature does not give it (no such root parameter or static sampler visible to it)", m.stage))?;
        m.patch_binding(v.id, s, b)?;
    }
    Ok(())
}

/// A pipeline's programs: read, checked to be SPIR-V of the stage their place says, and kept.
struct Program {
    module: Module,
}

/// The program in a description's bytecode field (None: none given). DXIL, or anything that
/// is not SPIR-V, is refused by name.
fn program(code: &D3D12_SHADER_BYTECODE, place: &str, stages: &[Stage]) -> Result<Option<Program>, crate::core::Error> {
    if code.pShaderBytecode.is_null() || code.BytecodeLength == 0 {
        return Ok(None);
    }
    let bytes = unsafe { std::slice::from_raw_parts(code.pShaderBytecode as *const u8, code.BytecodeLength) };
    if !spirv::is_spirv(bytes) {
        let what = if bytes.starts_with(b"DXBC") { "DXIL (a DXBC container)" } else { "no SPIR-V" };
        return Err(crate::core::Error::new(crate::Win32::Foundation::E_NOTIMPL, format!("the {place} program is {what}: only SPIR-V programs run over Vulkan, and no DXIL is turned into SPIR-V here")));
    }
    let module = Module::read(bytes).map_err(|e| invalid(format!("the {place} program: {e}")))?;
    if !stages.contains(&module.stage) {
        return Err(invalid(format!("the {place} program is a {:?} program", module.stage)));
    }
    Ok(Some(Program { module }))
}

fn invalid(why: String) -> crate::core::Error {
    crate::core::Error::new(crate::Win32::Foundation::E_INVALIDARG, why)
}

fn refused(why: String) -> crate::core::Error {
    crate::core::Error::new(crate::Win32::Foundation::E_NOTIMPL, why)
}

/// A shader module of fitted words, destroyed when dropped.
struct ShaderModule<'a>(&'a vk::Card, raw::ShaderModule);
impl Drop for ShaderModule<'_> {
    fn drop(&mut self) {
        unsafe { self.0.device.destroy_shader_module(self.1, None) };
        vk::census::gone(vk::census::Kind::ShaderModule, 1);
    }
}
fn shader_module<'a>(card: &'a vk::Card, words: &[u32]) -> Result<ShaderModule<'a>, crate::core::Error> {
    offered(card.facts(), words).map_err(|e| refused(format!("{e}: {} does not offer it", card.name())))?;
    unsafe { card.device.create_shader_module(&raw::ShaderModuleCreateInfo::default().code(words), None) }.map(|m| {
        vk::census::made(vk::census::Kind::ShaderModule, 1);
        ShaderModule(card, m)
    }).map_err(|e| crate::card::failed(format!("vk: a shader module: {e:?}")))
}

/// Whether the card offers the floating-point environment a translated program declares: 16-bit
/// floats (`Float16`: shaderFloat16) and its execution modes' default rounding per width
/// (`RoundingModeRTE` / `RoundingModeRTZ`: shaderRoundingModeRTE/RTZFloat16/32/64, and
/// roundingModeIndependence: one mode for 16 and 64 bits, or for all widths). The translator
/// declares round to nearest even where it relies on the host's own conversion to 16-bit floats
/// (`xlate::emit::fp16_rte`, a cache built for such a card): run on a card without it, the
/// conversion would round as that card likes. The other float controls (denormals, signed
/// zeros, infinities and NaNs) are not checked here: a program declaring one is refused by name.
/// Err: what the card lacks.
fn offered(f: &vk::Facts, words: &[u32]) -> std::result::Result<(), String> {
    // (entry point, width) -> the rounding mode it declares
    let mut modes: std::collections::BTreeMap<(u32, u32), u32> = std::collections::BTreeMap::new();
    let mut entries = std::collections::BTreeSet::new();
    let mut i = 5;
    while i < words.len() {
        let (n, op) = ((words[i] >> 16) as usize, words[i] & 0xffff);
        if n == 0 || op == 54 {
            break;
        }
        let ops = words.get(i + 1..i + n).ok_or("a module whose last instruction runs past its end")?;
        match (op, ops) {
            // OpCapability Float16
            (17, [9]) if !f.shader_float16 => return Err("the program uses 16-bit floats (shaderFloat16)".into()),
            // OpEntryPoint: the function
            (15, [_, e, ..]) => {
                entries.insert(*e);
            }
            // OpExecutionMode RoundingModeRTE / RoundingModeRTZ <width>
            (16, [e, mode @ (4462 | 4463), width]) => {
                let (name, offers) = if *mode == 4462 { ("RTE", f.rounding_rte) } else { ("RTZ", f.rounding_rtz) };
                let k = match width {
                    16 => 0,
                    32 => 1,
                    64 => 2,
                    _ => return Err(format!("the program declares RoundingMode{name} for {width}-bit floats")),
                };
                if !offers[k] {
                    return Err(format!("the program declares RoundingMode{name} for {width}-bit floats (shaderRoundingMode{name}Float{width})"));
                }
                modes.insert((*e, *width), *mode);
            }
            // DenormPreserve, DenormFlushToZero, SignedZeroInfNanPreserve, FPFastMathDefault
            (16 | 331, [_, mode @ (4459 | 4460 | 4461 | 6028), ..]) => return Err(format!("the program declares float control execution mode {mode}, which the runtime does not check")),
            _ => {}
        }
        i += n;
    }
    use raw::ShaderFloatControlsIndependence as I;
    for e in entries {
        let [h, s, d] = [16, 32, 64].map(|w| modes.get(&(e, w)).copied());
        let same = match f.rounding_independence {
            I::ALL => true,
            I::TYPE_32_ONLY => h == d,
            _ => h == s && s == d,
        };
        if !same {
            return Err(format!("the program declares rounding modes per width (16: {h:?}, 32: {s:?}, 64: {d:?}) that roundingModeIndependence {:?} does not let differ", f.rounding_independence));
        }
    }
    Ok(())
}

/// What a draw needs to know of the pipeline it binds.
pub(crate) struct Pipeline {
    card: Arc<vk::Card>,
    pub raw: raw::Pipeline,
    pub layout: Arc<RootLayout>,
    /// The root signature it was made with, held.
    pub root: ID3D12RootSignature,
    pub compute: bool,
    pub mesh: bool,
    /// The colour targets' formats (UNDEFINED where none), the depth-stencil format, the samples.
    pub colours: Vec<raw::Format>,
    pub depth: raw::Format,
    pub samples: u32,
    /// The input layout's slots (bit n: slot n is read).
    pub slots: u32,
    /// Strips are cut at the index of all ones (IBStripCutValue).
    pub strip_cut: bool,
    /// Its fixed state in Direct3D's words, for a diagnostic's lines (`crate::passdump`).
    pub summary: String,
}
unsafe impl Send for Pipeline {}
unsafe impl Sync for Pipeline {}

impl Drop for Pipeline {
    fn drop(&mut self) {
        unsafe { self.card.device.destroy_pipeline(self.raw, None) };
        vk::census::gone(vk::census::Kind::Pipeline, 1);
    }
}

impl ID3D12PipelineState {
    /// The pipeline behind the object.
    pub(crate) fn made(&self) -> &Pipeline {
        match &self.0.kind {
            crate::object::Kind::PipelineState { made, .. } => made,
            _ => unreachable!("an ID3D12PipelineState is made over a pipeline object only"),
        }
    }
}

// ---- The pipeline cache. ----

struct Cache {
    cache: raw::PipelineCache,
    file: Option<std::path::PathBuf>,
    made: std::sync::atomic::AtomicU64,
}

/// The process's pipeline cache, read from its file at the first ask (`ONYX_CACHE`'s
/// `pipelines/vulkan-<vendor>-<device>.bin`; none without `ONYX_CACHE`), and a thread that
/// writes it back every 30 s while new pipelines are made. A file Vulkan finds of another card
/// or driver is ignored by Vulkan itself (an empty cache).
fn cache(card: &Arc<vk::Card>) -> raw::PipelineCache {
    static C: OnceLock<Cache> = OnceLock::new();
    let c = C.get_or_init(|| {
        let f = card.facts();
        let file = std::env::var_os("ONYX_CACHE").map(|d| std::path::PathBuf::from(d).join("pipelines").join(format!("vulkan-{:04x}-{:04x}.bin", f.vendor_id, f.device_id)));
        let data = file.as_ref().and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
        let cache = unsafe { card.device.create_pipeline_cache(&raw::PipelineCacheCreateInfo::default().initial_data(&data), None) }
            .or_else(|_| unsafe { card.device.create_pipeline_cache(&raw::PipelineCacheCreateInfo::default(), None) })
            .unwrap_or(raw::PipelineCache::null());
        if let (Some(path), false) = (file.clone(), cache == raw::PipelineCache::null()) {
            let card = card.clone();
            let _ = std::thread::Builder::new().name("facade: the pipeline cache's writer".into()).spawn(move || {
                let mut written = 0;
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(30));
                    let Some(c) = C.get() else { continue };
                    let made = c.made.load(std::sync::atomic::Ordering::Relaxed);
                    if made == written {
                        continue;
                    }
                    if let Ok(bytes) = unsafe { card.device.get_pipeline_cache_data(c.cache) } {
                        let tmp = path.with_extension("tmp");
                        let ok = path.parent().is_some_and(|p| std::fs::create_dir_all(p).is_ok()) && std::fs::write(&tmp, &bytes).is_ok() && std::fs::rename(&tmp, &path).is_ok();
                        if !ok {
                            crate::views::once("the pipeline cache's file", || format!("{} could not be written", path.display()));
                        }
                    }
                    written = made;
                }
            });
        }
        Cache { cache, file, made: Default::default() }
    });
    let _ = &c.file;
    c.made.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    c.cache
}

// ---- Descriptions. ----

/// A graphics pipeline's description in one form for the description structure and the
/// stream (`stream`).
pub(crate) struct Graphics {
    pub root: Option<ID3D12RootSignature>,
    pub vs: D3D12_SHADER_BYTECODE,
    pub ps: D3D12_SHADER_BYTECODE,
    pub ds: D3D12_SHADER_BYTECODE,
    pub hs: D3D12_SHADER_BYTECODE,
    pub gs: D3D12_SHADER_BYTECODE,
    pub r#as: D3D12_SHADER_BYTECODE,
    pub ms: D3D12_SHADER_BYTECODE,
    pub stream_output: bool,
    pub blend: D3D12_BLEND_DESC,
    pub sample_mask: u32,
    pub raster: D3D12_RASTERIZER_DESC,
    pub depth: D3D12_DEPTH_STENCIL_DESC1,
    pub input: Vec<D3D12_INPUT_ELEMENT_DESC>,
    pub strip_cut: i32,
    pub topology: i32,
    pub targets: D3D12_RT_FORMAT_ARRAY,
    pub depth_format: DXGI_FORMAT,
    pub samples: DXGI_SAMPLE_DESC,
    pub view_instancing: bool,
}

/// Direct3D's defaults for a subobject a stream leaves out (CD3DX12's D3D12_DEFAULT forms).
fn default_blend() -> D3D12_BLEND_DESC {
    let mut b = D3D12_BLEND_DESC::default();
    for t in &mut b.RenderTarget {
        *t = D3D12_RENDER_TARGET_BLEND_DESC { SrcBlend: D3D12_BLEND(2), DestBlend: D3D12_BLEND(1), BlendOp: D3D12_BLEND_OP(1), SrcBlendAlpha: D3D12_BLEND(2), DestBlendAlpha: D3D12_BLEND(1), BlendOpAlpha: D3D12_BLEND_OP(1), LogicOp: D3D12_LOGIC_OP(4), RenderTargetWriteMask: 0xf, ..Default::default() };
    }
    b
}
fn default_raster() -> D3D12_RASTERIZER_DESC {
    D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE(3), CullMode: D3D12_CULL_MODE(3), DepthClipEnable: true.into(), ..Default::default() }
}
fn default_depth() -> D3D12_DEPTH_STENCIL_DESC1 {
    let op = D3D12_DEPTH_STENCILOP_DESC { StencilFailOp: D3D12_STENCIL_OP(1), StencilDepthFailOp: D3D12_STENCIL_OP(1), StencilPassOp: D3D12_STENCIL_OP(1), StencilFunc: D3D12_COMPARISON_FUNC(8) };
    D3D12_DEPTH_STENCIL_DESC1 { DepthEnable: true.into(), DepthWriteMask: D3D12_DEPTH_WRITE_MASK(1), DepthFunc: D3D12_COMPARISON_FUNC(2), StencilEnable: false.into(), StencilReadMask: 0xff, StencilWriteMask: 0xff, FrontFace: op, BackFace: op, DepthBoundsTestEnable: false.into() }
}

fn ds1(d: &D3D12_DEPTH_STENCIL_DESC) -> D3D12_DEPTH_STENCIL_DESC1 {
    D3D12_DEPTH_STENCIL_DESC1 { DepthEnable: d.DepthEnable, DepthWriteMask: d.DepthWriteMask, DepthFunc: d.DepthFunc, StencilEnable: d.StencilEnable, StencilReadMask: d.StencilReadMask, StencilWriteMask: d.StencilWriteMask, FrontFace: d.FrontFace, BackFace: d.BackFace, DepthBoundsTestEnable: false.into() }
}

impl Graphics {
    /// From D3D12_GRAPHICS_PIPELINE_STATE_DESC.
    pub(crate) fn described(d: &D3D12_GRAPHICS_PIPELINE_STATE_DESC) -> Graphics {
        let input = if d.InputLayout.pInputElementDescs.is_null() { Vec::new() } else { unsafe { std::slice::from_raw_parts(d.InputLayout.pInputElementDescs, d.InputLayout.NumElements as usize) }.to_vec() };
        let mut targets = D3D12_RT_FORMAT_ARRAY { RTFormats: d.RTVFormats, NumRenderTargets: d.NumRenderTargets };
        targets.NumRenderTargets = targets.NumRenderTargets.min(8);
        Graphics {
            root: (*d.pRootSignature).clone(),
            vs: d.VS,
            ps: d.PS,
            ds: d.DS,
            hs: d.HS,
            gs: d.GS,
            r#as: D3D12_SHADER_BYTECODE::default(),
            ms: D3D12_SHADER_BYTECODE::default(),
            stream_output: d.StreamOutput.NumEntries != 0,
            blend: d.BlendState,
            sample_mask: d.SampleMask,
            raster: d.RasterizerState,
            depth: ds1(&d.DepthStencilState),
            input,
            strip_cut: d.IBStripCutValue.0,
            topology: d.PrimitiveTopologyType.0,
            targets,
            depth_format: d.DSVFormat,
            samples: d.SampleDesc,
            view_instancing: false,
        }
    }

    /// From a pipeline-state stream: each subobject in turn, as Direct3D lays one out (its
    /// type, then its value on the value's own line, each subobject on the pointer's line).
    /// What a stream leaves out takes Direct3D's default. A subobject of a type not read here
    /// is refused by name (its size is not known, so nothing after it could be read).
    pub(crate) unsafe fn stream(bytes: &[u8]) -> Result<(Option<Graphics>, Option<(Option<ID3D12RootSignature>, D3D12_SHADER_BYTECODE)>), crate::core::Error> {
        let mut g = Graphics {
            root: None,
            vs: Default::default(),
            ps: Default::default(),
            ds: Default::default(),
            hs: Default::default(),
            gs: Default::default(),
            r#as: Default::default(),
            ms: Default::default(),
            stream_output: false,
            blend: default_blend(),
            sample_mask: u32::MAX,
            raster: default_raster(),
            depth: default_depth(),
            input: Vec::new(),
            strip_cut: 0,
            topology: 0,
            targets: D3D12_RT_FORMAT_ARRAY::default(),
            depth_format: DXGI_FORMAT(0),
            samples: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            view_instancing: false,
        };
        let mut cs = None;
        let mut at = 0usize;
        while at + 4 <= bytes.len() {
            let ty = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
            // (alignment of the value, its size) by type.
            let (align, size) = match ty {
                0 => (8, 8),
                1..=6 | 24 | 25 => (8, 16),
                7 => (8, 32),
                8 => (4, 328),
                9 | 13 | 14 | 16 | 18 | 20 => (4, 4),
                10 => (4, 44),
                11 => (4, 52),
                12 => (8, 16),
                15 => (4, 36),
                17 => (4, 8),
                19 => (8, 16),
                21 => (4, 56),
                22 => (8, 24),
                26 => (4, 60),
                other => return Err(refused(format!("CreatePipelineState: a stream subobject of type {other}, which is not read here"))),
            };
            let value = at + 4usize.next_multiple_of(align);
            if value + size > bytes.len() {
                return Err(invalid(format!("CreatePipelineState: subobject {ty} at byte {at} runs past the stream's {} bytes", bytes.len())));
            }
            let p = bytes[value..].as_ptr();
            unsafe {
                match ty {
                    0 => {
                        let raw = (p as *const *mut std::ffi::c_void).read_unaligned();
                        g.root = ID3D12RootSignature::from_raw_borrowed(&raw).cloned();
                    }
                    1 => g.vs = (p as *const D3D12_SHADER_BYTECODE).read_unaligned(),
                    2 => g.ps = (p as *const D3D12_SHADER_BYTECODE).read_unaligned(),
                    3 => g.ds = (p as *const D3D12_SHADER_BYTECODE).read_unaligned(),
                    4 => g.hs = (p as *const D3D12_SHADER_BYTECODE).read_unaligned(),
                    5 => g.gs = (p as *const D3D12_SHADER_BYTECODE).read_unaligned(),
                    6 => cs = Some((p as *const D3D12_SHADER_BYTECODE).read_unaligned()),
                    7 => g.stream_output = (p as *const D3D12_STREAM_OUTPUT_DESC).read_unaligned().NumEntries != 0,
                    8 => g.blend = (p as *const D3D12_BLEND_DESC).read_unaligned(),
                    9 => g.sample_mask = (p as *const u32).read_unaligned(),
                    10 => g.raster = (p as *const D3D12_RASTERIZER_DESC).read_unaligned(),
                    11 => g.depth = ds1(&(p as *const D3D12_DEPTH_STENCIL_DESC).read_unaligned()),
                    12 => {
                        let l = (p as *const D3D12_INPUT_LAYOUT_DESC).read_unaligned();
                        g.input = if l.pInputElementDescs.is_null() { Vec::new() } else { std::slice::from_raw_parts(l.pInputElementDescs, l.NumElements as usize).to_vec() };
                    }
                    13 => g.strip_cut = (p as *const i32).read_unaligned(),
                    14 => g.topology = (p as *const i32).read_unaligned(),
                    15 => {
                        g.targets = (p as *const D3D12_RT_FORMAT_ARRAY).read_unaligned();
                        g.targets.NumRenderTargets = g.targets.NumRenderTargets.min(8);
                    }
                    16 => g.depth_format = (p as *const DXGI_FORMAT).read_unaligned(),
                    17 => g.samples = (p as *const DXGI_SAMPLE_DESC).read_unaligned(),
                    21 => g.depth = (p as *const D3D12_DEPTH_STENCIL_DESC1).read_unaligned(),
                    22 => g.view_instancing = (p as *const u32).read_unaligned() != 0,
                    24 => g.r#as = (p as *const D3D12_SHADER_BYTECODE).read_unaligned(),
                    25 => g.ms = (p as *const D3D12_SHADER_BYTECODE).read_unaligned(),
                    26 => {
                        // D3D12_DEPTH_STENCIL_DESC2: each face its own 20 bytes (its four
                        // operations, then its two masks), then the depth-bounds switch. Read as
                        // the first form where both faces' masks agree; else refused.
                        let w = |o: usize| (p.add(o) as *const u32).read_unaligned();
                        let b = |o: usize| p.add(o).read();
                        let face = |o: usize| (D3D12_DEPTH_STENCILOP_DESC { StencilFailOp: D3D12_STENCIL_OP(w(o) as i32), StencilDepthFailOp: D3D12_STENCIL_OP(w(o + 4) as i32), StencilPassOp: D3D12_STENCIL_OP(w(o + 8) as i32), StencilFunc: D3D12_COMPARISON_FUNC(w(o + 12) as i32) }, b(o + 16), b(o + 17));
                        let (front, fr, fw) = face(16);
                        let (back, br, bw) = face(36);
                        if (fr, fw) != (br, bw) {
                            return Err(refused("CreatePipelineState: stencil masks that differ between the two faces (Vulkan's are per face too, and not written here)".into()));
                        }
                        g.depth = D3D12_DEPTH_STENCIL_DESC1 { DepthEnable: (w(0) != 0).into(), DepthWriteMask: D3D12_DEPTH_WRITE_MASK(w(4) as i32), DepthFunc: D3D12_COMPARISON_FUNC(w(8) as i32), StencilEnable: (w(12) != 0).into(), StencilReadMask: fr, StencilWriteMask: fw, FrontFace: front, BackFace: back, DepthBoundsTestEnable: (w(56) != 0).into() };
                    }
                    _ => {} // node mask, cached pipeline, flags: nothing to do.
                }
            }
            at = (value + size).next_multiple_of(8);
        }
        Ok(match cs {
            Some(c) => (None, Some((g.root, c))),
            None => (Some(g), None),
        })
    }
}

/// The Vulkan format of a target's DXGI format (UNDEFINED for UNKNOWN); an error for one not
/// in the table.
fn target_format(f: DXGI_FORMAT, depth: bool) -> Result<raw::Format, String> {
    if f.0 == 0 {
        return Ok(raw::Format::UNDEFINED);
    }
    let flags = if depth { D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL } else { D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET };
    crate::formats::image_format(f, flags).ok_or_else(|| format!("target format {} is not in the table of formats", f.0))
}

/// Direct3D's blend factor as Vulkan's (Direct3D's numbers; SRC_ALPHA_SAT is the same name).
fn blend_factor(b: i32) -> raw::BlendFactor {
    use raw::BlendFactor as F;
    match b {
        1 => F::ZERO,
        2 => F::ONE,
        3 => F::SRC_COLOR,
        4 => F::ONE_MINUS_SRC_COLOR,
        5 => F::SRC_ALPHA,
        6 => F::ONE_MINUS_SRC_ALPHA,
        7 => F::DST_ALPHA,
        8 => F::ONE_MINUS_DST_ALPHA,
        9 => F::DST_COLOR,
        10 => F::ONE_MINUS_DST_COLOR,
        11 => F::SRC_ALPHA_SATURATE,
        14 => F::CONSTANT_COLOR,
        15 => F::ONE_MINUS_CONSTANT_COLOR,
        16 => F::SRC1_COLOR,
        17 => F::ONE_MINUS_SRC1_COLOR,
        18 => F::SRC1_ALPHA,
        19 => F::ONE_MINUS_SRC1_ALPHA,
        20 => F::CONSTANT_ALPHA,
        21 => F::ONE_MINUS_CONSTANT_ALPHA,
        _ => F::ONE,
    }
}

fn blend_op(o: i32) -> raw::BlendOp {
    match o {
        2 => raw::BlendOp::SUBTRACT,
        3 => raw::BlendOp::REVERSE_SUBTRACT,
        4 => raw::BlendOp::MIN,
        5 => raw::BlendOp::MAX,
        _ => raw::BlendOp::ADD,
    }
}

fn logic_op(o: i32) -> raw::LogicOp {
    use raw::LogicOp as L;
    [L::CLEAR, L::SET, L::COPY, L::COPY_INVERTED, L::NO_OP, L::INVERT, L::AND, L::NAND, L::OR, L::NOR, L::XOR, L::EQUIVALENT, L::AND_REVERSE, L::AND_INVERTED, L::OR_REVERSE, L::OR_INVERTED].get(o as usize).copied().unwrap_or(L::NO_OP)
}

fn stencil(f: &D3D12_DEPTH_STENCILOP_DESC, read: u8, write: u8) -> raw::StencilOpState {
    let op = |o: D3D12_STENCIL_OP| raw::StencilOp::from_raw((o.0 - 1).clamp(0, 7));
    raw::StencilOpState { fail_op: op(f.StencilFailOp), pass_op: op(f.StencilPassOp), depth_fail_op: op(f.StencilDepthFailOp), compare_op: crate::views::compare_op(f.StencilFunc.0), compare_mask: read as u32, write_mask: write as u32, reference: 0 }
}

/// A sample count as Vulkan's flag (an error for one Direct3D has not).
fn samples(n: u32) -> Result<raw::SampleCountFlags, String> {
    Ok(match n {
        0 | 1 => raw::SampleCountFlags::TYPE_1,
        2 => raw::SampleCountFlags::TYPE_2,
        4 => raw::SampleCountFlags::TYPE_4,
        8 => raw::SampleCountFlags::TYPE_8,
        16 => raw::SampleCountFlags::TYPE_16,
        n => return Err(format!("{n} samples")),
    })
}

/// A semantic as an input layout element names it: its name and index, upper case.
unsafe fn semantic_of(e: &D3D12_INPUT_ELEMENT_DESC) -> String {
    let name = if e.SemanticName.0.is_null() { String::new() } else { unsafe { std::ffi::CStr::from_ptr(e.SemanticName.0 as *const std::ffi::c_char) }.to_string_lossy().into_owned() };
    format!("{}{}", name.to_ascii_uppercase(), e.SemanticIndex)
}

/// A graphics or mesh pipeline: its programs fitted to the root signature's layout and to each
/// other, and Vulkan's pipeline made with dynamic rendering. Errors: E_NOTIMPL by name for a
/// program that is not SPIR-V and for what is not written (the module's text); E_INVALIDARG
/// for a description Vulkan cannot be given (with the reason); Vulkan's refusal as its error.
pub(crate) fn graphics(device: &ID3D12Device, g: &Graphics) -> Result<ID3D12PipelineState, crate::core::Error> {
    let root = g.root.clone().ok_or_else(|| invalid("a graphics pipeline with no root signature".into()))?;
    let layout = layout_of(&root).map_err(|e| refused(format!("the root signature's Vulkan layout: {e}")))?;
    let card = layout.card.clone();
    if g.stream_output || g.view_instancing || !g.hs.pShaderBytecode.is_null() || !g.ds.pShaderBytecode.is_null() {
        return Err(refused("a graphics pipeline with stream output, view instancing or tessellation (hull and domain programs) is not yet written over Vulkan".into()));
    }
    if g.raster.ForcedSampleCount > 1 {
        return Err(refused("a forced sample count is not yet written over Vulkan".into()));
    }
    if g.raster.ConservativeRaster.0 != 0 && !card.enabled().conservative {
        return Err(refused(format!("{} has no conservative rasterization", card.name())));
    }
    let mut vs = program(&g.vs, "vertex", &[Stage::Vertex])?;
    let mut ms = program(&g.ms, "mesh", &[Stage::Mesh])?;
    let mut ts = program(&g.r#as, "amplification", &[Stage::Task])?;
    let mut gs = program(&g.gs, "geometry", &[Stage::Geometry])?;
    let mut ps = program(&g.ps, "pixel", &[Stage::Pixel])?;
    let mesh = ms.is_some();
    if mesh == vs.is_some() {
        return Err(invalid("a graphics pipeline needs one vertex program or one mesh program".into()));
    }
    if mesh && !card.enabled().mesh || ts.is_some() && !card.enabled().task {
        return Err(refused(format!("{} has no mesh or task programs (VK_EXT_mesh_shader)", card.name())));
    }
    for p in [&mut vs, &mut ms, &mut ts, &mut gs, &mut ps].into_iter().flatten() {
        fit(&mut p.module, &layout).map_err(refused)?;
    }
    // Direct3D links stages by semantic: the pixel program's inputs to what the stage before writes.
    if let Some(p) = ps.as_mut() {
        let before = gs.as_ref().or(ms.as_ref()).or(vs.as_ref()).expect("a vertex or mesh program, checked");
        spirv::link(&before.module, &mut p.module).map_err(invalid)?;
    }
    if let (Some(gp), Some(v)) = (gs.as_mut(), vs.as_ref()) {
        // A geometry program's inputs, likewise (its inputs are arrays, located alike).
        spirv::link(&v.module, &mut gp.module).map_err(invalid)?;
    }
    // The vertex input: each element at the location the vertex program reads its semantic.
    let (mut attributes, mut bindings, mut divisors) = (Vec::new(), Vec::<raw::VertexInputBindingDescription>::new(), Vec::new());
    let mut slots = 0u32;
    if let Some(v) = vs.as_ref() {
        let inputs: Vec<spirv::Var> = v.module.interface(spirv::CLASS_INPUT).cloned().collect();
        let mut ends = std::collections::HashMap::<u32, u32>::new();
        let mut covered = Vec::new();
        for e in &g.input {
            let info = crate::formats::info(e.Format).filter(|i| i.block == (1, 1)).ok_or_else(|| invalid(format!("an input element of DXGI format {}, which is not in the table of formats", e.Format.0)))?;
            let offset = if e.AlignedByteOffset == u32::MAX { ends.get(&e.InputSlot).copied().unwrap_or(0) } else { e.AlignedByteOffset };
            ends.insert(e.InputSlot, offset + info.bytes);
            if e.InputSlot >= 32 {
                return Err(invalid(format!("an input element in slot {}", e.InputSlot)));
            }
            let sem = unsafe { semantic_of(e) };
            let Some(var) = inputs.iter().find(|i| i.semantic().as_deref() == Some(&sem)) else { continue };
            covered.push(var.id);
            attributes.push(raw::VertexInputAttributeDescription { location: var.location.map_or(0, |l| l.value), binding: e.InputSlot, format: info.vk, offset });
            if slots & 1 << e.InputSlot == 0 {
                slots |= 1 << e.InputSlot;
                let instance = e.InputSlotClass.0 == 1;
                bindings.push(raw::VertexInputBindingDescription { binding: e.InputSlot, stride: 0, input_rate: if instance { raw::VertexInputRate::INSTANCE } else { raw::VertexInputRate::VERTEX } });
                if instance && e.InstanceDataStepRate != 1 {
                    let e2 = card.enabled();
                    if !e2.divisor || e.InstanceDataStepRate == 0 && !e2.divisor_zero {
                        return Err(refused(format!("instance data stepped every {} instances: {} has no such divisor", e.InstanceDataStepRate, card.name())));
                    }
                    divisors.push(raw::VertexInputBindingDivisorDescriptionKHR { binding: e.InputSlot, divisor: e.InstanceDataStepRate });
                }
            }
        }
        if let Some(missed) = inputs.iter().find(|i| !covered.contains(&i.id)) {
            return Err(invalid(format!("the vertex program reads {:?}, which the input layout does not give", missed.name)));
        }
    }
    // Shader modules and stages.
    let mut modules = Vec::new();
    let mut stages = Vec::new();
    for (p, stage) in [(&vs, raw::ShaderStageFlags::VERTEX), (&ts, raw::ShaderStageFlags::TASK_EXT), (&ms, raw::ShaderStageFlags::MESH_EXT), (&gs, raw::ShaderStageFlags::GEOMETRY), (&ps, raw::ShaderStageFlags::FRAGMENT)] {
        if let Some(p) = p {
            let words = p.module.words();
            modules.push((shader_module(&card, &words)?, stage, lane_dependent(&words), wave_said(&words)));
        }
    }
    let mut waves = [raw::PipelineShaderStageRequiredSubgroupSizeCreateInfo::default(); 5];
    for ((m, stage, lanes, said), w) in modules.iter().zip(waves.iter_mut()) {
        stages.push(in_waves_of_32(&card, raw::PipelineShaderStageCreateInfo::default().stage(*stage).module(m.1).name(c"main"), w, *lanes, *said).map_err(refused)?);
    }
    // Fixed state.
    // A mesh pipeline has no input assembly: its primitives are its program's.
    let topology = match g.topology {
        _ if mesh => raw::PrimitiveTopology::TRIANGLE_LIST,
        1 => raw::PrimitiveTopology::POINT_LIST,
        2 => raw::PrimitiveTopology::LINE_LIST,
        3 => raw::PrimitiveTopology::TRIANGLE_LIST,
        4 => return Err(refused("a patch topology (tessellation) is not yet written over Vulkan".into())),
        t => return Err(invalid(format!("primitive topology type {t}"))),
    };
    let mut divisor_info = raw::PipelineVertexInputDivisorStateCreateInfoKHR::default().vertex_binding_divisors(&divisors);
    let mut vertex_input = raw::PipelineVertexInputStateCreateInfo::default().vertex_binding_descriptions(&bindings).vertex_attribute_descriptions(&attributes);
    if !divisors.is_empty() {
        vertex_input = vertex_input.push_next(&mut divisor_info);
    }
    let assembly = raw::PipelineInputAssemblyStateCreateInfo::default().topology(topology);
    let viewport = raw::PipelineViewportStateCreateInfo::default();
    let r = &g.raster;
    let enabled = card.enabled();
    let mut clip = raw::PipelineRasterizationDepthClipStateCreateInfoEXT::default().depth_clip_enable(r.DepthClipEnable.as_bool());
    let mut conservative = raw::PipelineRasterizationConservativeStateCreateInfoEXT::default().conservative_rasterization_mode(raw::ConservativeRasterizationModeEXT::OVERESTIMATE);
    let mut raster = raw::PipelineRasterizationStateCreateInfo::default()
        // Direct3D clamps depth to the viewport's range always, and clips at it unless asked
        // not to: with VK_EXT_depth_clip_enable, both; else clamping only where clipping is off.
        .depth_clamp_enable(if enabled.depth_clip { true } else { !r.DepthClipEnable.as_bool() })
        .polygon_mode(if r.FillMode.0 == 2 { raw::PolygonMode::LINE } else { raw::PolygonMode::FILL })
        .cull_mode(match r.CullMode.0 {
            2 => raw::CullModeFlags::FRONT,
            3 => raw::CullModeFlags::BACK,
            _ => raw::CullModeFlags::NONE,
        })
        .front_face(if r.FrontCounterClockwise.as_bool() { raw::FrontFace::COUNTER_CLOCKWISE } else { raw::FrontFace::CLOCKWISE })
        .depth_bias_enable(r.DepthBias != 0 || r.SlopeScaledDepthBias != 0.0)
        .depth_bias_constant_factor(r.DepthBias as f32)
        .depth_bias_clamp(r.DepthBiasClamp)
        .depth_bias_slope_factor(r.SlopeScaledDepthBias)
        .line_width(1.0);
    if enabled.depth_clip {
        raster = raster.push_next(&mut clip);
    }
    if r.ConservativeRaster.0 != 0 {
        raster = raster.push_next(&mut conservative);
    }
    let count = samples(g.samples.Count).map_err(invalid)?;
    let mask = [g.sample_mask];
    let multisample = raw::PipelineMultisampleStateCreateInfo::default().rasterization_samples(count).sample_mask(&mask).alpha_to_coverage_enable(g.blend.AlphaToCoverageEnable.as_bool());
    let has_depth = g.depth_format.0 != 0;
    let dsf = target_format(g.depth_format, true).map_err(invalid)?;
    let has_stencil = has_depth && crate::formats::aspects(dsf).contains(raw::ImageAspectFlags::STENCIL);
    let d = &g.depth;
    let depth_on = has_depth && d.DepthEnable.as_bool();
    let stencil_on = has_stencil && d.StencilEnable.as_bool();
    let depth_stencil = raw::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(depth_on)
        .depth_write_enable(depth_on && d.DepthWriteMask.0 != 0)
        .depth_compare_op(crate::views::compare_op(d.DepthFunc.0))
        .depth_bounds_test_enable(has_depth && d.DepthBoundsTestEnable.as_bool() && enabled.depth_bounds)
        .stencil_test_enable(stencil_on)
        .front(stencil(&d.FrontFace, d.StencilReadMask, d.StencilWriteMask))
        .back(stencil(&d.BackFace, d.StencilReadMask, d.StencilWriteMask))
        .min_depth_bounds(0.0)
        .max_depth_bounds(1.0);
    let n = g.targets.NumRenderTargets as usize;
    if g.targets.RTFormats[..n].iter().any(|f| f.0 == 65) && !crate::formats::a8_native() {
        return Err(refused(format!("an A8_UNORM target: {} has no VK_FORMAT_A8_UNORM_KHR (VK_KHR_maintenance5), and in R8_UNORM the program's alpha would land in red", card.name())));
    }
    let colours: Vec<raw::Format> = (0..n).map(|i| target_format(g.targets.RTFormats[i], false)).collect::<Result<_, _>>().map_err(invalid)?;
    let blends: Vec<raw::PipelineColorBlendAttachmentState> = (0..n)
        .map(|i| {
            let t = &g.blend.RenderTarget[if g.blend.IndependentBlendEnable.as_bool() { i } else { 0 }];
            raw::PipelineColorBlendAttachmentState::default()
                .blend_enable(t.BlendEnable.as_bool())
                .src_color_blend_factor(blend_factor(t.SrcBlend.0))
                .dst_color_blend_factor(blend_factor(t.DestBlend.0))
                .color_blend_op(blend_op(t.BlendOp.0))
                .src_alpha_blend_factor(blend_factor(t.SrcBlendAlpha.0))
                .dst_alpha_blend_factor(blend_factor(t.DestBlendAlpha.0))
                .alpha_blend_op(blend_op(t.BlendOpAlpha.0))
                .color_write_mask(raw::ColorComponentFlags::from_raw(t.RenderTargetWriteMask as u32 & 0xf))
        })
        .collect();
    let logic = g.blend.RenderTarget[0].LogicOpEnable.as_bool();
    let blend = raw::PipelineColorBlendStateCreateInfo::default().attachments(&blends).logic_op_enable(logic).logic_op(logic_op(g.blend.RenderTarget[0].LogicOp.0));
    let mut dynamic = vec![raw::DynamicState::VIEWPORT_WITH_COUNT, raw::DynamicState::SCISSOR_WITH_COUNT, raw::DynamicState::STENCIL_REFERENCE, raw::DynamicState::BLEND_CONSTANTS];
    if enabled.depth_bounds {
        dynamic.push(raw::DynamicState::DEPTH_BOUNDS);
    }
    if !mesh {
        dynamic.extend([raw::DynamicState::PRIMITIVE_TOPOLOGY, raw::DynamicState::PRIMITIVE_RESTART_ENABLE, raw::DynamicState::VERTEX_INPUT_BINDING_STRIDE]);
    }
    let dynamic = raw::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic);
    let mut rendering = raw::PipelineRenderingCreateInfo::default().color_attachment_formats(&colours).depth_attachment_format(if has_depth { dsf } else { raw::Format::UNDEFINED }).stencil_attachment_format(if has_stencil { dsf } else { raw::Format::UNDEFINED });
    let mut info = raw::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .viewport_state(&viewport)
        .rasterization_state(&raster)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth_stencil)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic)
        .layout(layout.layout)
        .push_next(&mut rendering);
    if !mesh {
        info = info.vertex_input_state(&vertex_input).input_assembly_state(&assembly);
    }
    let made = unsafe { card.device.create_graphics_pipelines(cache(&card), &[info], None) };
    drop(modules);
    let raw_pipeline = made.map_err(|(_, e)| crate::card::failed(format!("vk: a graphics pipeline: {e:?}")))?[0];
    vk::census::made(vk::census::Kind::Pipeline, 1);
    let summary = format!(
        "depth {} func {} write {} stencil {} cull {} front-ccw {} bias {}/{} clip {} blend0 {}",
        depth_on,
        g.depth.DepthFunc.0,
        g.depth.DepthWriteMask.0,
        stencil_on,
        g.raster.CullMode.0,
        g.raster.FrontCounterClockwise.as_bool(),
        g.raster.DepthBias,
        g.raster.SlopeScaledDepthBias,
        g.raster.DepthClipEnable.as_bool(),
        g.blend.RenderTarget[0].BlendEnable.as_bool()
    );
    let made = Pipeline { card: card.clone(), raw: raw_pipeline, layout, root, compute: false, mesh, colours, depth: if has_depth { dsf } else { raw::Format::UNDEFINED }, samples: count.as_raw(), slots, strip_cut: g.strip_cut != 0, summary };
    Ok(ID3D12PipelineState(crate::object::Object::new(crate::object::Kind::PipelineState { device: device.clone(), made })))
}

/// A compute pipeline: its program fitted to the root signature's layout.
pub(crate) fn compute(device: &ID3D12Device, root: Option<ID3D12RootSignature>, cs: &D3D12_SHADER_BYTECODE) -> Result<ID3D12PipelineState, crate::core::Error> {
    let root = root.ok_or_else(|| invalid("a compute pipeline with no root signature".into()))?;
    let layout = layout_of(&root).map_err(|e| refused(format!("the root signature's Vulkan layout: {e}")))?;
    let card = layout.card.clone();
    let mut p = program(cs, "compute", &[Stage::Compute])?.ok_or_else(|| invalid("a compute pipeline with no program".into()))?;
    fit(&mut p.module, &layout).map_err(refused)?;
    let words = p.module.words();
    let m = shader_module(&card, &words)?;
    let mut wave = raw::PipelineShaderStageRequiredSubgroupSizeCreateInfo::default();
    let stage = in_waves_of_32(&card, raw::PipelineShaderStageCreateInfo::default().stage(raw::ShaderStageFlags::COMPUTE).module(m.1).name(c"main"), &mut wave, lane_dependent(&words), wave_said(&words)).map_err(refused)?;
    let info = raw::ComputePipelineCreateInfo::default().stage(stage).layout(layout.layout);
    let made = unsafe { card.device.create_compute_pipelines(cache(&card), &[info], None) };
    drop(m);
    let raw_pipeline = made.map_err(|(_, e)| crate::card::failed(format!("vk: a compute pipeline: {e:?}")))?[0];
    vk::census::made(vk::census::Kind::Pipeline, 1);
    let made = Pipeline { card: card.clone(), raw: raw_pipeline, layout, root, compute: true, mesh: false, colours: Vec::new(), depth: raw::Format::UNDEFINED, samples: 1, slots: 0, strip_cut: false, summary: String::new() };
    Ok(ID3D12PipelineState(crate::object::Object::new(crate::object::Kind::PipelineState { device: device.clone(), made })))
}

/// The lanes a program's waves have: 32, which the translator's programs are lowered for (it
/// takes the host's waves to be 32 lanes: the cache's `max_wave=32`; a program that depends on
/// its lanes declares `WaveSize(32)` in DXIL, which SPIR-V has no word for), and which any other
/// program accepts (Direct3D leaves an undeclared wave size to the driver). A card that reports
/// 64-lane subgroups (AMD's) runs a program 64 wide unless the pipeline asks
/// (VK_EXT_subgroup_size_control, Vulkan 1.3): the stage is given the required size where the
/// card allows it for that stage.
///
/// Where the card cannot be asked (on AMD: vertex and geometry programs, which it runs 64 wide):
/// a program with no wave operation (`lane_dependent`) runs the same at any width; one with
/// them is a console vertex program, and every one of the game's is a console wave64 program
/// (532 of its vertex programs use wave operations, 531 only a broadcast of the first lane, one
/// also wave minimum, maximum and or; all 567 containers behind them are `wave64` in their console
/// code; no geometry program uses one), whose wave operations then span the console's own wave:
/// right at 64 lanes, refused by name at any other width rather than run wrong.
fn in_waves_of_32<'a>(card: &vk::Card, stage: raw::PipelineShaderStageCreateInfo<'a>, wave: &'a mut raw::PipelineShaderStageRequiredSubgroupSizeCreateInfo<'a>, lane_dependent: bool, said: Option<u32>) -> std::result::Result<raw::PipelineShaderStageCreateInfo<'a>, String> {
    let f = card.facts();
    let lanes = f.subgroup_size;
    if lanes == 32 && (f.min_subgroup_size == 0 || f.max_subgroup_size == 32) {
        return Ok(stage);
    }
    // Measuring switch `ONYX_WAVE_FREE=1`: a program with no wave operation is left at the width
    // the card runs it by itself (64 lanes on AMD), not held to 32: what holding every program
    // to 32 costs. Counted by kind, said every 2^k programs.
    {
        use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
        static FREE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        static COUNTS: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
        let free = *FREE.get_or_init(|| std::env::var("ONYX_WAVE_FREE").as_deref() == Ok("1"));
        let n = COUNTS[lane_dependent as usize].fetch_add(1, Relaxed) + 1;
        let all = COUNTS[0].load(Relaxed) + COUNTS[1].load(Relaxed);
        if all.is_power_of_two() && all >= 256 {
            eprintln!("facade: programs given a wave width so far: {} with no wave operation ({}), {} with wave operations (held to 32 lanes); the card's own width is {lanes}", COUNTS[0].load(Relaxed), if free { "left at the card's width: ONYX_WAVE_FREE=1" } else { "held to 32 lanes" }, COUNTS[1].load(Relaxed));
        }
        let _ = n;
        if free && !lane_dependent {
            return Ok(stage);
        }
    }
    if !(f.min_subgroup_size..=f.max_subgroup_size).contains(&32) || !f.required_subgroup_size_stages.contains(stage.stage) {
        return unpinned(lanes, lane_dependent).map(|()| stage).map_err(|e| format!("a {:?} program with wave operations: {} {e}", stage.stage, card.name()));
    }
    // A program translated for a host of 64-lane waves that keeps the console's wave operations
    // says so (`onyx wave 64`, the translator's line): its waves are the console's.
    let wanted = if said == Some(64) && f.max_subgroup_size >= 64 { 64 } else { 32 };
    if said == Some(64) && wanted != 64 {
        return Err(format!("a {:?} program translated for 64-lane waves: {} runs waves of {} lanes at most", stage.stage, card.name(), f.max_subgroup_size));
    }
    *wave = raw::PipelineShaderStageRequiredSubgroupSizeCreateInfo::default().required_subgroup_size(wanted);
    Ok(stage.push_next(wave))
}

/// The wave size a translated program says it requires: its OpModuleProcessed line
/// `onyx wave N` (opcode 330; `xlate`'s `spirv::words::Builder::wave`), which sits before the
/// first decoration. None: it says none.
fn wave_said(words: &[u32]) -> Option<u32> {
    let mut i = 5;
    while i < words.len() {
        let (n, op) = ((words[i] >> 16) as usize, words[i] & 0xffff);
        if n == 0 || op == 54 {
            return None;
        }
        if op == 330 {
            let text: Vec<u8> = words.get(i + 1..i + n)?.iter().flat_map(|w| w.to_le_bytes()).take_while(|&b| b != 0).collect();
            if let Some(lanes) = std::str::from_utf8(&text).ok().and_then(|t| t.strip_prefix("onyx wave ")).and_then(|t| t.parse().ok()) {
                return Some(lanes);
            }
        }
        i += n;
    }
    None
}

/// A program in a stage whose width the card fixes at `lanes`: one with wave operations only at
/// 64, the width the console ran every such program of the game's in these stages.
fn unpinned(lanes: u32, lane_dependent: bool) -> std::result::Result<(), String> {
    if lane_dependent && lanes != 64 {
        return Err(format!("runs it {lanes} lanes wide and its wave operations are the console's 64-lane wave's"));
    }
    Ok(())
}

/// Whether a SPIR-V module uses a wave (subgroup) operation: any OpGroupNonUniform* instruction
/// (opcodes 333 to 366), whose result depends on which threads share the wave.
fn lane_dependent(words: &[u32]) -> bool {
    let mut i = 5;
    while i < words.len() {
        let (n, op) = ((words[i] >> 16) as usize, words[i] & 0xffff);
        if (333..=366).contains(&op) {
            return true;
        }
        if n == 0 {
            return false;
        }
        i += n;
    }
    false
}

#[cfg(test)]
mod wave_tests {
    /// A module's wave operations are found by opcode; a vertex or geometry program with them
    /// runs only where the card's fixed width is the console's 64.
    #[test]
    fn lane_dependence_and_unpinned_stages() {
        // Header, then OpCapability Shader, OpGroupNonUniformBroadcastFirst (opcode 338, 4 words).
        let with = [0x0723_0203, 0x0001_0600, 0, 10, 0, 2 << 16 | 17, 1, 4 << 16 | 338, 1, 2, 3];
        let without = [0x0723_0203, 0x0001_0600, 0, 10, 0, 2 << 16 | 17, 1];
        assert!(super::lane_dependent(&with));
        assert!(!super::lane_dependent(&without));
        assert!(super::unpinned(64, true).is_ok());
        assert!(super::unpinned(32, false).is_ok());
        assert!(super::unpinned(32, true).is_err());
    }

    /// The translator's wave line is read as it writes it (OpModuleProcessed, text nul-ended
    /// and padded, low byte first); a module without it, or with another's line, says none.
    #[test]
    fn the_wave_line_is_read() {
        let line = |text: &str| {
            let mut b = text.as_bytes().to_vec();
            b.push(0);
            b.resize(b.len().div_ceil(4) * 4, 0);
            let w: Vec<u32> = b.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
            let mut m = vec![0x0723_0203, 0x0001_0600, 0, 10, 0, 2 << 16 | 17, 1, ((w.len() as u32 + 1) << 16) | 330];
            m.extend(w);
            // (a decoration, then the first function)
            m.extend([3 << 16 | 71, 1, 0, 5 << 16 | 54, 1, 2, 0, 3]);
            m
        };
        assert_eq!(super::wave_said(&line("onyx wave 64")), Some(64));
        assert_eq!(super::wave_said(&line("onyx wave 32")), Some(32));
        assert_eq!(super::wave_said(&line("some other tool")), None);
        assert_eq!(super::wave_said(&[0x0723_0203, 0x0001_0600, 0, 10, 0, 2 << 16 | 17, 1]), None);
    }

    /// A module's declared float environment against the card's: 16-bit floats and the rounding
    /// modes per width are taken where the card offers them (and lets the widths differ as
    /// declared), refused by what it lacks otherwise; another float control is refused by name.
    #[test]
    fn the_declared_rounding_is_checked_against_the_card() {
        use vk::ash::vk::ShaderFloatControlsIndependence as I;
        // Header, OpCapability Shader, Float16; OpEntryPoint GLCompute %1 "main"; the modes;
        // then OpFunction.
        let module = |modes: &[(u32, u32)]| {
            let mut m = vec![0x0723_0203, 0x0001_0600, 0, 10, 0, 2 << 16 | 17, 1, 2 << 16 | 17, 9, 5 << 16 | 15, 5, 1, u32::from_le_bytes(*b"main"), 0];
            for &(mode, width) in modes {
                m.extend([4 << 16 | 16, 1, mode, width]);
            }
            m.extend([5 << 16 | 54, 2, 1, 0, 3]);
            m
        };
        let rte_all = [(4462, 16), (4462, 32), (4462, 64)];
        let radv = vk::Facts { shader_float16: true, rounding_rte: [true; 3], rounding_rtz: [true; 3], rounding_independence: I::TYPE_32_ONLY, ..Default::default() };
        assert_eq!(super::offered(&radv, &module(&rte_all)), Ok(()));
        assert_eq!(super::offered(&radv, &module(&[])), Ok(()));
        // 16 and 64 bits must share a mode on such a card; 32 may differ
        assert!(super::offered(&radv, &module(&[(4462, 16)])).unwrap_err().contains("roundingModeIndependence"));
        assert_eq!(super::offered(&radv, &module(&[(4462, 16), (4462, 64)])), Ok(()));
        let none = vk::Facts { rounding_independence: I::NONE, ..radv.clone() };
        assert!(super::offered(&none, &module(&[(4462, 16), (4462, 64)])).is_err());
        assert_eq!(super::offered(&none, &module(&rte_all)), Ok(()));
        let all = vk::Facts { rounding_independence: I::ALL, ..radv.clone() };
        assert_eq!(super::offered(&all, &module(&[(4462, 16)])), Ok(()));
        let no64 = vk::Facts { rounding_rte: [true, true, false], ..radv.clone() };
        assert!(super::offered(&no64, &module(&rte_all)).unwrap_err().contains("shaderRoundingModeRTEFloat64"));
        let no16 = vk::Facts { shader_float16: false, ..radv.clone() };
        assert!(super::offered(&no16, &module(&[])).unwrap_err().contains("shaderFloat16"));
        assert!(super::offered(&radv, &module(&[(4461, 16)])).unwrap_err().contains("4461"));
    }
}

/// A pipeline made or refused, counted (`crate::views::TALLY`); a refusal said once by its reason.
pub(crate) fn counted(r: Result<ID3D12PipelineState, crate::core::Error>) -> Result<ID3D12PipelineState, crate::core::Error> {
    let t = &crate::views::TALLY;
    match &r {
        Ok(_) => t.add(&t.pipelines),
        Err(e) => {
            t.add(&t.refused);
            let m = e.message();
            let kind: String = m.split(&[':', '('][..]).take(2).collect::<Vec<_>>().join(":");
            crate::views::once(&format!("a pipeline refused ({kind})"), || m.clone());
        }
    }
    r
}

/// A pipeline from a stream: graphics (vertex or mesh) or compute, by the programs it names.
pub(crate) unsafe fn from_stream(device: &ID3D12Device, d: &D3D12_PIPELINE_STATE_STREAM_DESC) -> Result<ID3D12PipelineState, crate::core::Error> {
    if d.pPipelineStateSubobjectStream.is_null() || d.SizeInBytes == 0 {
        return Err(invalid("CreatePipelineState: no stream".into()));
    }
    let bytes = unsafe { std::slice::from_raw_parts(d.pPipelineStateSubobjectStream as *const u8, d.SizeInBytes) };
    match unsafe { Graphics::stream(bytes) }? {
        (Some(g), _) => graphics(device, &g),
        (None, Some((root, cs))) => compute(device, root, &cs),
        (None, None) => Err(invalid("CreatePipelineState: an empty stream".into())),
    }
}
