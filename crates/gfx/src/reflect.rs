//! `ONYX_REFLECT_HOLD=<multiple>`: the specular reflections the game resolves are held, texel by
//! texel, to that multiple of the light around them, hue kept. Off unless set (the owner's
//! choice is pending); Linux only.
//!
//! This exists ONLY because ray-tracing structures are answered empty on Linux (`rt`): every
//! reflection ray misses and the game's miss program (`sr_tracing:CS_RayMiss`) shades it with its
//! environment, the open sky, indoors as well: every glossy surface reflects the sky (the
//! heroine's irises and sclera glow violet-white, run y-e1; withholding the miss program removes
//! it, run y-a1). Once the structures are real this switch goes; it is no model of anything the
//! console does.
//!
//! What it does: right after each dispatch of the programs that resolve the reflections
//! (`sr_denoising:CS_TemporalResolve2_Opaque_*`, `sr_denoising:CS_TemporalResolve1_Alpha_*`,
//! named by the engine cache's index), one pass of ours (`reflect.comp`) over the resolved
//! texture: each texel whose luminance is above the multiple of the light around it is scaled
//! down to it. The resolved texture is the last texture view the resolve writes in its table
//! (an R32_UINT view of an RGB9E5 picture: the program packs the colour itself before that store,
//! the shared-exponent packing `reflect.comp` undoes and does again). The light around is the
//! light the visible surfaces sent out the frame before: the float colour texture the game's own
//! screen traces read it from, written by `tiled_lighting:CS_CacheScreenSpaceRadiance_*` (a 2 x 2
//! mean of the lit picture), the last one seen; with none seen yet, nothing is held. The resolved texture feeds the
//! game's blur, its history and the passes that read reflections (the eyes' among them), so all
//! of them see the held picture.
//!
//! Why here: the programs are marked once per pipeline where their programs become known (as
//! `probes.rs` marks its own), and the two calls that run a compute program, Dispatch and
//! ExecuteIndirect, call [`after`]. The game's own state on the PC list is put back after the
//! pass (its pipeline, and its root signature at its next call).

use std::collections::HashSet;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::OnceLock;
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D12::*;

/// The resolves whose result is held.
const HELD: [&str; 2] = ["sr_denoising:CS_TemporalResolve2_Opaque_", "sr_denoising:CS_TemporalResolve1_Alpha_"];
/// The program whose result is the light around.
const LIGHT: &str = "tiled_lighting:CS_CacheScreenSpaceRadiance_";
/// The light is gathered 3 x 3 this many texels of the held texture apart.
const RADIUS: u32 = 24;

static HOLDS: host::Counter = host::Counter::new("gfx: reflections held to a multiple of the light around (ONYX_REFLECT_HOLD: only while ray-tracing structures are answered empty on Linux)");
static NO_LIGHT: host::Counter = host::Counter::new("gfx: reflections not held: no light seen yet this run (ONYX_REFLECT_HOLD)");
static NO_TEXTURE: host::Counter = host::Counter::new("gfx: reflections not held: the resolve's table names no R32_UINT texture it writes (ONYX_REFLECT_HOLD)");

/// The multiple (None: off). Linux only: on Windows the structures are built.
pub(crate) fn multiple() -> Option<f32> {
    static M: OnceLock<Option<f32>> = OnceLock::new();
    *M.get_or_init(|| {
        if cfg!(windows) {
            return None;
        }
        // On by default on Linux at a multiple of 1 (the owner's decision, 2026-12-02);
        // `ONYX_REFLECT_HOLD=off` (or 0) leaves the game's reflections as it made them.
        let v = std::env::var("ONYX_REFLECT_HOLD").unwrap_or_else(|_| "1".into());
        let m = v.split(',').next()?.trim().parse::<f32>().ok().filter(|m| m.is_finite() && *m > 0.0)?;
        host::log!("gfx: ONYX_REFLECT_HOLD={v}: the resolved reflections are held to {m} times the light around them{} (only while ray-tracing structures are answered empty on Linux)", if opaque_only() { ", the opaque ones only" } else { "" });
        Some(m)
    })
}

/// `ONYX_REFLECT_HOLD=<multiple>,opaque`: the opaque surfaces' reflections only (the alpha
/// resolve's result left as the game made it).
fn opaque_only() -> bool {
    std::env::var("ONYX_REFLECT_HOLD").is_ok_and(|v| v.split(',').skip(1).any(|w| w.trim() == "opaque"))
}

/// What a pipeline is to the hold: 0 nothing, 1 a resolve whose result is held, 2 the light.
pub(crate) fn role(programs: &str) -> u8 {
    if multiple().is_none() {
        return 0;
    }
    static K: OnceLock<(HashSet<String>, HashSet<String>)> = OnceLock::new();
    let (held, light) = K.get_or_init(|| {
        let text = std::fs::read_to_string(crate::engine::dir().join("index.tsv")).unwrap_or_default();
        (keys_in(&text, if opaque_only() { &HELD[..1] } else { &HELD[..] }), keys_in(&text, &[LIGHT]))
    });
    let is = |k: &HashSet<String>| programs.split([' ', ',']).any(|w| k.contains(w));
    if is(held) {
        1
    } else if is(light) {
        2
    } else {
        0
    }
}

/// The keys of an engine cache index's compute rows whose name begins with one of `prefixes`.
fn keys_in(index: &str, prefixes: &[&str]) -> HashSet<String> {
    index
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() > 4 && f[3] == "cs" && prefixes.iter().any(|p| f[4].starts_with(p))).then(|| f[0].to_string())
        })
        .collect()
}

/// The host slot of the light around (the last one seen; u32::MAX none).
static LIGHT_SLOT: AtomicU32 = AtomicU32::new(u32::MAX);

/// A view gfx made at a title table entry: (host slot, facts).
fn entry(st: &crate::engine::ListState, param: u8, i: u32) -> Option<(u32, [u32; crate::views::FACT_WORDS])> {
    let h = st.table_of(param as u32)?;
    let game = h as usize + i as usize * crate::views::RECORD;
    let slot = crate::views::get()?.game_slot(game)?;
    let (own, _) = crate::engine::slot_entries(slot)?;
    Some((own, crate::views::facts(game)))
}

/// By program key: the table entries the program writes through as textures, from its container
/// (the console program's used resources: an unordered-access range of 8-dword descriptors in a
/// table at title root parameter `slot`, entry = offset / 8), in the container's order. The
/// engine cache's bind files say nothing of views (no `view` lines), so they come from here.
static WRITES: std::sync::Mutex<Option<std::collections::HashMap<String, Vec<(u8, u32)>>>> = std::sync::Mutex::new(None);

/// A compute pipeline is being made from container `cs`: the entries it writes are kept, for the
/// programs the hold needs.
pub(crate) fn note(cs: &[u8]) {
    if multiple().is_none() {
        return;
    }
    let Some(key) = shader::overrides::digest(cs) else { return };
    if role(&key) == 0 {
        return;
    }
    let entries = (|| {
        let c = xlate::dxbc::Container::parse(cs).ok()?;
        let part = c.part(xlate::dxbc::FourCC(*b"DXIL"))?;
        let programs = xlate::native::native_programs(part.data).ok()?;
        Some(
            programs
                .iter()
                .flat_map(|p| p.used.iter())
                .filter(|u| u.kind == xlate::native::ResourceType::Uav && u.root == xlate::native::RootType::Table && u.dwords == 8)
                .map(|u| (u.slot, u.table_offset_dwords / 8))
                .collect::<Vec<_>>(),
        )
    })()
    .unwrap_or_default();
    WRITES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).insert(key, entries);
}

/// The texture views program `key` writes, as the list's tables have them: (host slot, facts).
fn written(st: &crate::engine::ListState, key: &str) -> Vec<(u32, [u32; crate::views::FACT_WORDS])> {
    let entries = WRITES.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(key).cloned()).unwrap_or_default();
    entries.into_iter().filter_map(|(param, i)| entry(st, param, i)).filter(|(_, f)| f[0] == 0x102).collect()
}

/// DXGI formats the light is read from (float colour, storage-readable).
fn light_format(f: u32) -> bool {
    matches!(f, 2 | 10 | 26)
}

/// The dispatch just recorded on `list` ran pipeline `p` of role `role` ([`role`]).
pub(crate) fn after(list: *mut c_void, p: *mut c_void, role: u8) {
    let Some(k) = multiple() else { return };
    let Some((_, layout)) = crate::pre(p).engine.get() else { return };
    let Some(bind) = layout.binds.first() else { return };
    let st = crate::pre(list).ceng.lock().unwrap();
    let views = written(&st, &bind.key);
    drop(st);
    // Each pipeline's first call: what it writes, said once (which view is held, which is light).
    static SAID: std::sync::Mutex<Option<HashSet<usize>>> = std::sync::Mutex::new(None);
    if SAID.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(p as usize) {
        let w: Vec<String> = views.iter().map(|(s, f)| format!("slot {s} format {} {}x{}", f[1], f[2], f[3])).collect();
        host::log!("gfx: ONYX_REFLECT_HOLD: program {} ({}): textures it writes: [{}]", bind.key, if role == 1 { "held" } else { "light" }, w.join("; "));
    }
    match role {
        2 => {
            if let Some(&(slot, _)) = views.iter().find(|(_, f)| light_format(f[1]) && f[2] >= 64) {
                LIGHT_SLOT.store(slot, Relaxed);
            }
        }
        1 => {
            let light = LIGHT_SLOT.load(Relaxed);
            if light == u32::MAX {
                NO_LIGHT.hit();
                return;
            }
            // The resolve's colour: the last R32_UINT texture it writes (its RGB9E5).
            let Some(&(slot, f)) = views.iter().rev().find(|(_, f)| f[1] == 42) else {
                NO_TEXTURE.hit();
                return;
            };
            let Some(pass) = pass() else { return };
            unsafe {
                let (v, r) = crate::pc::<crate::List>(list);
                record(v, r, pass, [slot, light, k.to_bits(), RADIUS], f[2], f[3]);
                // The game's pipeline again; its root signature at its next call.
                (v.SetPipelineState)(r, crate::real_of(p));
            }
            crate::pre(list).ceng.lock().unwrap().forget_root();
            HOLDS.hit();
        }
        _ => {}
    }
}

/// The pass: its root signature (the user data's four words at b0, both heaps indexed directly)
/// and pipeline.
pub(crate) struct Pass {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}
unsafe impl Send for Pass {}
unsafe impl Sync for Pass {}

static SPIRV: &[u8] = include_bytes!("spv/reflect.spv");

fn pass() -> Option<&'static Pass> {
    static P: OnceLock<Option<Pass>> = OnceLock::new();
    P.get_or_init(|| {
        let dev = crate::device()?;
        let made = make(&dev);
        if let Err(e) = &made {
            host::log!("gfx: ONYX_REFLECT_HOLD: the pass was refused ({e}): nothing is held");
        }
        made.ok()
    })
    .as_ref()
}

pub(crate) fn make(dev: &ID3D12Device) -> Result<Pass, String> {
    let bind = crate::engine::parse("stage\tCs\nspaces\t0\t1\t0\nuser_dwords\t4\n")?;
    let (root, _) = crate::engine::root_signature(dev, &[(D3D12_SHADER_VISIBILITY_ALL, &bind)])?;
    let d = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        pRootSignature: std::mem::ManuallyDrop::new(Some(root.clone())),
        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: SPIRV.as_ptr() as *const c_void, BytecodeLength: SPIRV.len() },
        ..Default::default()
    };
    let pso = unsafe { dev.CreateComputePipelineState::<ID3D12PipelineState>(&d) };
    let _ = std::mem::ManuallyDrop::into_inner(d.pRootSignature);
    Ok(Pass { root, pso: pso.map_err(|e| e.to_string())? })
}

/// The pass recorded on the PC list `(v, r)` over a `width` x `height` texture: `words` are its
/// user data (held slot, light slot, multiple, radius); then a barrier over every unordered
/// access, so what follows reads the held texels.
pub(crate) unsafe fn record(v: &<crate::List as Interface>::Vtable, r: *mut c_void, pass: &Pass, words: [u32; 4], width: u32, height: u32) {
    unsafe {
        (v.SetComputeRootSignature)(r, pass.root.as_raw());
        (v.SetPipelineState)(r, pass.pso.as_raw());
        (v.SetComputeRoot32BitConstants)(r, 0, 4, words.as_ptr() as *const c_void, 0);
        (v.Dispatch)(r, width.div_ceil(8), height.div_ceil(8), 1);
        // D3D12_RESOURCE_BARRIER: type 2 (unordered access), flags 0, no resource (every one).
        let b = [2usize, 0, 0, 0];
        (v.ResourceBarrier)(r, 1, b.as_ptr() as *const D3D12_RESOURCE_BARRIER);
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    //! The pass on the software renderer (Mesa's llvmpipe through the facade): an RGB9E5 picture
    //! in an R32_UINT view and a float light, bound in a heap as the game's views are; the bright
    //! texel is held to the multiple of the light (hue kept), the dim ones are left as they were.
    use super::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::*;

    /// The title's packing (reflect.comp's pack9e5), on the processor.
    fn pack(c: [f32; 3]) -> u32 {
        let c = c.map(|x| x.clamp(0.0, 65408.0));
        let m = c[0].max(c[1]).max(c[2].max(1.525_878_9e-5));
        let e = m.to_bits().wrapping_add(0x0780_4000) & 0x7f80_0000;
        let p = f32::from_bits(e);
        let q = c.map(|x| (x + p).to_bits() & 0x1ff);
        (e << 4).wrapping_add(0x1000_0000) | q[2] << 18 | q[1] << 9 | q[0]
    }
    fn unpack(v: u32) -> [f32; 3] {
        let s = 2f32.powi((v >> 27) as i32 - 24);
        [(v & 0x1ff) as f32 * s, (v >> 9 & 0x1ff) as f32 * s, (v >> 18 & 0x1ff) as f32 * s]
    }
    fn lum(c: [f32; 3]) -> f32 {
        0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
    }

    #[test]
    fn bright_reflections_are_held_to_the_light_around_hue_kept() {
        if std::env::var_os("ONYX_VK_CARD").is_none() {
            std::env::set_var("ONYX_VK_CARD", "llvmpipe");
        }
        let (w, h) = (16u32, 8u32);
        let pitch = 256u64;
        // Texel (0, 0): a bright sky blue (luminance about 9.9); every other: dim. The light: 1.0.
        let bright = [4.0f32, 10.0, 30.0];
        let dim = [0.1f32, 0.2, 0.3];
        let mut words = vec![pack(dim); (w * h) as usize];
        words[0] = pack(bright);
        let light_px: Vec<u16> = (0..w * h * 4).map(|_| 0x3c00u16).collect();
        unsafe {
            let f: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
            let a: IDXGIAdapter = f.EnumWarpAdapter().unwrap();
            let mut d: Option<ID3D12Device> = None;
            D3D12CreateDevice(&a, windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0, &mut d).unwrap();
            let dev = d.unwrap();
            let pass = make(&dev).unwrap();
            let tex = |format: DXGI_FORMAT| {
                let desc = D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D, Width: w as u64, Height: h, DepthOrArraySize: 1, MipLevels: 1, Format: format,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, ..Default::default()
                };
                let mut r: Option<ID3D12Resource> = None;
                dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut r).unwrap();
                r.unwrap()
            };
            let buffer = |bytes: u64, ty: D3D12_HEAP_TYPE, state: D3D12_RESOURCE_STATES| {
                let desc = D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: bytes, Height: 1, DepthOrArraySize: 1, MipLevels: 1, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ..Default::default() };
                let mut r: Option<ID3D12Resource> = None;
                dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: ty, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut r).unwrap();
                r.unwrap()
            };
            let held = tex(DXGI_FORMAT_R32_UINT);
            let light = tex(DXGI_FORMAT_R16G16B16A16_FLOAT);
            let up_held = buffer(pitch * h as u64, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
            let up_light = buffer(pitch * h as u64, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
            let back = buffer(pitch * h as u64, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST);
            let fill = |r: &ID3D12Resource, bytes: &[u8], row: usize| {
                let mut p = std::ptr::null_mut();
                r.Map(0, None, Some(&mut p)).unwrap();
                for y in 0..h as usize {
                    std::ptr::copy_nonoverlapping(bytes.as_ptr().add(y * row), (p as *mut u8).add(y * pitch as usize), row);
                }
                r.Unmap(0, None);
            };
            fill(&up_held, std::slice::from_raw_parts(words.as_ptr() as *const u8, words.len() * 4), w as usize * 4);
            fill(&up_light, std::slice::from_raw_parts(light_px.as_ptr() as *const u8, light_px.len() * 2), w as usize * 8);
            // The heap: slot 0 the held texture's R32_UINT view, slot 1 the light's.
            let heap: ID3D12DescriptorHeap = dev.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: 2, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0 }).unwrap();
            let step = dev.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
            let at = heap.GetCPUDescriptorHandleForHeapStart();
            for (i, (r, format)) in [(&held, DXGI_FORMAT_R32_UINT), (&light, DXGI_FORMAT_R16G16B16A16_FLOAT)].into_iter().enumerate() {
                let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC { Format: format, ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D, ..Default::default() };
                dev.CreateUnorderedAccessView(r, None, Some(&desc), D3D12_CPU_DESCRIPTOR_HANDLE { ptr: at.ptr + i * step });
            }
            let alloc: ID3D12CommandAllocator = dev.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let list: ID3D12GraphicsCommandList = dev.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).unwrap();
            let copy = |dst: &ID3D12Resource, src: &ID3D12Resource, format: DXGI_FORMAT, into_texture: bool| {
                let foot = D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: 0, Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: w, Height: h, Depth: 1, RowPitch: pitch as u32 } };
                let tex_loc = |r: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION { pResource: std::mem::transmute_copy(r), Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 } };
                let buf_loc = |r: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION { pResource: std::mem::transmute_copy(r), Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT, Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: foot } };
                if into_texture {
                    list.CopyTextureRegion(&tex_loc(dst), 0, 0, 0, &buf_loc(src), None);
                } else {
                    list.CopyTextureRegion(&buf_loc(dst), 0, 0, 0, &tex_loc(src), None);
                }
            };
            copy(&held, &up_held, DXGI_FORMAT_R32_UINT, true);
            copy(&light, &up_light, DXGI_FORMAT_R16G16B16A16_FLOAT, true);
            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            let v = &**(list.as_raw() as *const *const <crate::List as Interface>::Vtable);
            record(v, list.as_raw(), &pass, [0, 1, 2.0f32.to_bits(), 4], w, h);
            copy(&back, &held, DXGI_FORMAT_R32_UINT, false);
            list.Close().unwrap();
            let q: ID3D12CommandQueue = dev.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }).unwrap();
            q.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
            let fence: ID3D12Fence = dev.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            q.Signal(&fence, 1).unwrap();
            let t = std::time::Instant::now();
            while fence.GetCompletedValue() < 1 {
                assert!(t.elapsed().as_secs() < 60, "the card never finished");
                std::thread::yield_now();
            }
            let mut p = std::ptr::null_mut();
            back.Map(0, None, Some(&mut p)).unwrap();
            let row = |y: usize| std::slice::from_raw_parts((p as *const u8).add(y * pitch as usize) as *const u32, w as usize).to_vec();
            let (r0, r1) = (row(0), row(1));
            back.Unmap(0, None);
            let got = unpack(r0[0]);
            assert!((lum(got) - 2.0).abs() < 0.05, "held to twice the light: {got:?} (luminance {})", lum(got));
            let (b, g) = (got[2] / got[0], got[1] / got[0]);
            assert!((b - 7.5).abs() < 0.4 && (g - 2.5).abs() < 0.15, "hue kept: {got:?}");
            assert_eq!(r0[1], pack(dim), "a dim texel is left as it was");
            assert!(r1.iter().all(|&x| x == pack(dim)), "the rest too");
        }
    }
}
