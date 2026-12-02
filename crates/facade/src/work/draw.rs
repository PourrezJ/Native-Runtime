//! Draws and dispatches: what a list's state calls kept (`State`) given to Vulkan at the draw
//! or dispatch that needs it, then the call itself.
//!
//! Before each draw (`prepare`): the rendering scope of the bound targets, begun if it is not
//! the one already begun (dynamic rendering: each colour target's view in
//! COLOR_ATTACHMENT_OPTIMAL, the depth-stencil view in DEPTH_STENCIL_ATTACHMENT_OPTIMAL, or
//! GENERAL for a read-only one, all loaded and stored); the targets' formats and sample count
//! checked against the pipeline's (a draw whose pipeline does not fit its targets is left out,
//! and said, as Vulkan's behaviour there is not defined); the pipeline; the heaps' sets
//! (`crate::views`) and the root signature's static samplers; the root's constants and views
//! pushed (`crate::pipelines`: constants written into the allocator's upload memory, views at
//! the buffer their address is in, `crate::card::buffer_at`); the dynamic state (viewports
//! flipped to Vulkan's y axis, scissor rectangles, stencil reference, blend factor, depth
//! bounds, topology and primitive restart); the vertex and index buffers. Each is given only
//! when it differs from what was last given (`Applied`). A dispatch does the same at the
//! compute bind point, outside any rendering scope.
//!
//! ExecuteIndirect: a command signature of one draw, indexed draw, dispatch or mesh dispatch
//! is Vulkan's indirect call of that kind, with its count buffer where one is given (Vulkan's
//! "count" forms); a dispatch with a count buffer has no Vulkan form and is refused, as is a
//! signature that changes root arguments or buffers (NOT YET WRITTEN, said once each).

use super::*;
use crate::descriptors::Slot;
use crate::pipelines::{ParamKind, Pipeline};
use crate::views::once;

/// What a list has given Vulkan: compared at each draw with what its state asks.
#[derive(Default)]
pub(crate) struct Applied {
    scope: Option<Scope>,
    graphics: Point,
    compute: Point,
    viewports: Vec<[f32; 6]>,
    scissors: Vec<raw::Rect2D>,
    stencil: Option<u32>,
    blend: Option<[f32; 4]>,
    bounds: Option<(f32, f32)>,
    topology: Option<(raw::PrimitiveTopology, bool)>,
    vertex: [Option<(raw::Buffer, u64, u64, u64)>; VERTEX_SLOTS],
    index: Option<(raw::Buffer, u64, raw::IndexType)>,
}

/// One bind point's: the pipeline, the layout and sets bound with it, the root arguments pushed.
#[derive(Default)]
struct Point {
    pipeline: raw::Pipeline,
    layout: raw::PipelineLayout,
    sets: [raw::DescriptorSet; 4],
    pushed: Option<Vec<Option<Arg>>>,
}

/// A rendering scope begun: the targets' records it was begun with, and what the attachments are.
struct Scope {
    targets: Vec<Option<Slot>>,
    depth: Option<Slot>,
    colours: Vec<Option<raw::Format>>,
    depth_format: Option<raw::Format>,
    samples: Option<u32>,
    /// The render area's extent and layers.
    area: (raw::Extent2D, u32),
}

/// The rendering scope begun, if one is, ended: whether one was.
pub(super) fn end_rendering(card: &vk::Card, r: &mut Recording) -> bool {
    let begun = r.applied.scope.take().is_some();
    if begun {
        unsafe { card.device.cmd_end_rendering(r.cb) };
    }
    begun
}

/// The sets of the heaps a list has bound (SetDescriptorHeaps): the view heap's picture set,
/// the sampler heap's set and the view heap's buffer set, sets of one slot where no heap of
/// that type is bound.
fn heap_sets(heaps: &[ID3D12DescriptorHeap]) -> std::result::Result<[raw::DescriptorSet; 3], String> {
    let shared = crate::views::shared()?;
    let mut sets = [shared.no_views.set, shared.no_samplers.set, shared.no_views.buffers];
    for h in heaps {
        if let Kind::DescriptorHeap { desc, slots, .. } = &h.0.kind {
            if let Some(s) = slots.set() {
                if desc.Type == D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER {
                    sets[1] = s.set;
                } else {
                    (sets[0], sets[2]) = (s.set, s.buffers);
                }
            }
        }
    }
    Ok(sets)
}

/// The view of a target's record: the image view, its format, its samples, its size and layers.
fn target_view(slot: &Slot, depth: bool) -> std::result::Result<(raw::ImageView, raw::Format, u32, raw::Extent2D, u32, bool), String> {
    let resource = crate::descriptors::resource(slot.resource()).ok_or("a target view of a resource that is gone")?;
    let t = resource.texture().ok_or("a target view of a buffer")?;
    let (level, ty, layer, layers, plane, format, read_only);
    if depth {
        let d = slot.desc::<D3D12_DEPTH_STENCIL_VIEW_DESC>();
        let (_, all) = t.counts();
        let dd = d.unwrap_or_default();
        let a = &dd.Anonymous;
        (level, ty, layer, layers) = unsafe {
            match d.map(|d| d.ViewDimension.0) {
                None => (0, if all > 1 { raw::ImageViewType::TYPE_2D_ARRAY } else { raw::ImageViewType::TYPE_2D }, 0, all),
                Some(1) => (a.Texture1D.MipSlice, raw::ImageViewType::TYPE_1D, 0, 1),
                Some(2) => (a.Texture1DArray.MipSlice, raw::ImageViewType::TYPE_1D_ARRAY, a.Texture1DArray.FirstArraySlice, a.Texture1DArray.ArraySize),
                Some(3) => (a.Texture2D.MipSlice, raw::ImageViewType::TYPE_2D, 0, 1),
                Some(4) => (a.Texture2DArray.MipSlice, raw::ImageViewType::TYPE_2D_ARRAY, a.Texture2DArray.FirstArraySlice, a.Texture2DArray.ArraySize),
                Some(5) => (0, raw::ImageViewType::TYPE_2D, 0, 1),
                Some(6) => (0, raw::ImageViewType::TYPE_2D_ARRAY, a.Texture2DMSArray.FirstArraySlice, a.Texture2DMSArray.ArraySize),
                Some(n) => return Err(format!("a depth-stencil view of dimension {n}")),
            }
        };
        plane = 0;
        format = dd.Format;
        // Read-only in every plane the texture has: the view is used in GENERAL, the layout a
        // texture in DEPTH_READ is in (`layout_of_state`).
        let stencil = t.aspects().contains(raw::ImageAspectFlags::STENCIL);
        read_only = dd.Flags.0 & 1 != 0 && (!stencil || dd.Flags.0 & 2 != 0);
    } else {
        let d = slot.desc::<D3D12_RENDER_TARGET_VIEW_DESC>();
        let (_, all) = t.counts();
        let dd = d.unwrap_or_default();
        let a = &dd.Anonymous;
        (level, ty, layer, layers, plane) = unsafe {
            match d.map(|d| d.ViewDimension.0) {
                None => (0, if all > 1 { raw::ImageViewType::TYPE_2D_ARRAY } else { raw::ImageViewType::TYPE_2D }, 0, all, 0),
                Some(2) => (a.Texture1D.MipSlice, raw::ImageViewType::TYPE_1D, 0, 1, 0),
                Some(3) => (a.Texture1DArray.MipSlice, raw::ImageViewType::TYPE_1D_ARRAY, a.Texture1DArray.FirstArraySlice, a.Texture1DArray.ArraySize, 0),
                Some(4) => (a.Texture2D.MipSlice, raw::ImageViewType::TYPE_2D, 0, 1, a.Texture2D.PlaneSlice),
                Some(5) => (a.Texture2DArray.MipSlice, raw::ImageViewType::TYPE_2D_ARRAY, a.Texture2DArray.FirstArraySlice, a.Texture2DArray.ArraySize, a.Texture2DArray.PlaneSlice),
                Some(6) => (0, raw::ImageViewType::TYPE_2D, 0, 1, 0),
                Some(7) => (0, raw::ImageViewType::TYPE_2D_ARRAY, a.Texture2DMSArray.FirstArraySlice, a.Texture2DMSArray.ArraySize, 0),
                Some(8) => (a.Texture3D.MipSlice, raw::ImageViewType::TYPE_2D_ARRAY, a.Texture3D.FirstWSlice, a.Texture3D.WSize, 0),
                Some(n) => return Err(format!("a render-target view of dimension {n}")),
            }
        };
        format = dd.Format;
        read_only = false;
    }
    let usage = if depth { raw::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT } else { raw::ImageUsageFlags::COLOR_ATTACHMENT };
    let (view, vf) = crate::views::image_view(t, crate::views::ViewAsk { format, ty, level, levels: 1, layer, layers, plane, mapping: 0x1688, usage })?;
    let e = t.extent(level);
    let three = t.desc().Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D;
    let all_layers = if three { e.depth } else { t.counts().1 };
    let n = if layers == u32::MAX || layers == 0 { all_layers.saturating_sub(layer) } else { layers.min(all_layers.saturating_sub(layer)) }.max(1);
    Ok((view, vf, t.desc().SampleDesc.Count.max(1), raw::Extent2D { width: e.width, height: e.height }, n, read_only))
}

/// The rendering scope of the bound targets: kept if it is the one begun, else the one begun
/// is ended and this one begun. An error names a target that has no view.
fn ensure_rendering(card: &vk::Card, r: &mut Recording) -> std::result::Result<(), String> {
    if let Some(s) = &r.applied.scope {
        if s.targets == r.bound.targets && s.depth == r.bound.depth {
            return Ok(());
        }
    }
    if end_rendering(card, r) {
        crate::census::hit(&crate::census::ENDED_TARGETS);
    }
    crate::census::hit(&crate::census::SCOPES);
    let mut colours = Vec::new();
    let mut infos = Vec::new();
    let (mut area, mut layers, mut samples) = (None::<raw::Extent2D>, u32::MAX, None);
    let mut fit = |e: raw::Extent2D, n: u32| {
        area = Some(area.map_or(e, |a| raw::Extent2D { width: a.width.min(e.width), height: a.height.min(e.height) }));
        layers = layers.min(n);
    };
    for t in &r.bound.targets {
        match t {
            Some(slot) if slot.resource() != 0 => {
                let (view, f, s, e, n, _) = target_view(slot, false)?;
                fit(e, n);
                samples = Some(s);
                colours.push(Some(f));
                infos.push(raw::RenderingAttachmentInfo::default().image_view(view).image_layout(raw::ImageLayout::COLOR_ATTACHMENT_OPTIMAL).load_op(raw::AttachmentLoadOp::LOAD).store_op(raw::AttachmentStoreOp::STORE));
            }
            _ => {
                colours.push(None);
                infos.push(raw::RenderingAttachmentInfo::default().image_view(raw::ImageView::null()));
            }
        }
    }
    let mut depth_info = None;
    let mut depth_format = None;
    let mut stencil = false;
    if let Some(slot) = r.bound.depth.filter(|s| s.resource() != 0) {
        let (view, f, s, e, n, read_only) = target_view(&slot, true)?;
        fit(e, n);
        samples = Some(s);
        depth_format = Some(f);
        stencil = crate::formats::aspects(f).contains(raw::ImageAspectFlags::STENCIL);
        let layout = if read_only { raw::ImageLayout::GENERAL } else { raw::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL };
        depth_info = Some(raw::RenderingAttachmentInfo::default().image_view(view).image_layout(layout).load_op(raw::AttachmentLoadOp::LOAD).store_op(raw::AttachmentStoreOp::STORE));
    }
    // With no target at all (a draw that writes views only): the viewports' extent.
    let area = area.unwrap_or_else(|| {
        let (w, h) = r.bound.viewports.iter().fold((1f32, 1f32), |(w, h), v| (w.max(v.TopLeftX + v.Width), h.max(v.TopLeftY + v.Height)));
        raw::Extent2D { width: w.ceil() as u32, height: h.ceil() as u32 }
    });
    if crate::passdump::armed() {
        let read_only = depth_info.as_ref().is_some_and(|d| d.image_layout == raw::ImageLayout::GENERAL);
        let Recording { cb, bound, dump, .. } = &mut *r;
        crate::passdump::scope(card, *cb, dump, &bound.targets, bound.depth.as_ref(), read_only);
    }
    let mut info = raw::RenderingInfo::default().render_area(raw::Rect2D { offset: raw::Offset2D::default(), extent: area }).layer_count(if layers == u32::MAX { 1 } else { layers }).color_attachments(&infos);
    if let Some(d) = &depth_info {
        info = info.depth_attachment(d);
        if stencil {
            info = info.stencil_attachment(d);
        }
    }
    unsafe { card.device.cmd_begin_rendering(r.cb, &info) };
    r.applied.scope = Some(Scope { targets: r.bound.targets.clone(), depth: r.bound.depth, colours, depth_format, samples, area: (area, if layers == u32::MAX { 1 } else { layers }) });
    Ok(())
}

/// Whether a pipeline fits the scope's targets: each colour target's format is the
/// pipeline's at that place (or one of the two is absent, which the card must allow: unused
/// attachments), the depth-stencil format likewise, and the sample count is the pipeline's.
fn fits(card: &vk::Card, s: &Scope, p: &Pipeline) -> std::result::Result<(), String> {
    let unused = card.enabled().unused_attachments;
    for i in 0..s.colours.len().max(p.colours.len()) {
        let pf = p.colours.get(i).copied().unwrap_or(raw::Format::UNDEFINED);
        match s.colours.get(i).copied().flatten() {
            Some(f) if pf != raw::Format::UNDEFINED && f != pf => return Err(format!("target {i} is {f:?} and the pipeline's is {pf:?}")),
            Some(_) if pf == raw::Format::UNDEFINED && !unused => return Err(format!("target {i} is bound and the pipeline has none there")),
            None if pf != raw::Format::UNDEFINED && !unused => return Err(format!("the pipeline writes target {i} and none is bound")),
            _ => {}
        }
    }
    let pd = p.depth != raw::Format::UNDEFINED;
    match (s.depth_format, pd) {
        (Some(f), true) if f != p.depth => return Err(format!("the depth target is {f:?} and the pipeline's is {:?}", p.depth)),
        (Some(_), false) | (None, true) if !unused => return Err("a depth target and the pipeline's depth format do not agree".into()),
        _ => {}
    }
    if let Some(n) = s.samples {
        if n != p.samples {
            return Err(format!("the targets have {n} samples and the pipeline {}", p.samples));
        }
    }
    Ok(())
}

/// The root signature bound for the pipeline's bind point is the pipeline's (the same object,
/// or one of the same bytes).
fn same_root(bound: &Option<ID3D12RootSignature>, p: &Pipeline) -> bool {
    match bound {
        Some(r) => *r == p.root || r.bytes() == p.root.bytes(),
        None => false,
    }
}

/// The root's constants and views pushed for `p`'s layout (set 0), from `args`.
unsafe fn push(card: &vk::Card, cb: raw::CommandBuffer, point: raw::PipelineBindPoint, p: &Pipeline, args: &[Option<Arg>], allocator: &Allocator) -> std::result::Result<(), String> {
    let null = card.enabled().null_descriptor;
    let mut infos: Vec<(u32, raw::DescriptorType, [raw::DescriptorBufferInfo; 1])> = Vec::new();
    for param in &p.layout.params {
        let arg = args.get(param.index as usize).cloned().flatten();
        let (ty, info) = match param.kind {
            ParamKind::Table => continue,
            ParamKind::Constants(n) => {
                let mut words = match arg {
                    Some(Arg::Constants(c)) => c,
                    _ => Vec::new(),
                };
                words.resize((n as usize).max(4).next_multiple_of(4), 0);
                let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
                let (buffer, offset) = allocator.upload(&bytes).map_err(|e| e.message())?;
                (raw::DescriptorType::UNIFORM_BUFFER, raw::DescriptorBufferInfo { buffer, offset, range: bytes.len() as u64 })
            }
            kind => {
                let ty = if kind == ParamKind::Cbv { raw::DescriptorType::UNIFORM_BUFFER } else { raw::DescriptorType::STORAGE_BUFFER };
                let at = match arg {
                    Some(Arg::View(a)) if a != 0 => crate::card::buffer_at(a),
                    _ => None,
                };
                match at {
                    Some((buffer, offset, rest)) => {
                        let most = if ty == raw::DescriptorType::UNIFORM_BUFFER { 65536u64.min(card.limits.max_uniform_buffer_range as u64) } else { card.limits.max_storage_buffer_range as u64 };
                        (ty, raw::DescriptorBufferInfo { buffer, offset, range: rest.min(most) })
                    }
                    None if null => {
                        if let Some(Arg::View(a)) = arg.filter(|a| !matches!(a, Arg::View(0))) {
                            once("a root view at an address no buffer holds", || format!("root parameter {} at {a:#x}: a null view is given", param.index));
                        }
                        (ty, raw::DescriptorBufferInfo { buffer: raw::Buffer::null(), offset: 0, range: raw::WHOLE_SIZE })
                    }
                    None => return Err(format!("root parameter {} has no buffer behind it, and the card has no null descriptors", param.index)),
                }
            }
        };
        infos.push((param.index, ty, [info]));
    }
    let writes: Vec<raw::WriteDescriptorSet> = infos.iter().map(|(b, ty, i)| raw::WriteDescriptorSet::default().dst_binding(*b).descriptor_type(*ty).buffer_info(i)).collect();
    if !writes.is_empty() {
        let push = card.push.as_ref().ok_or("no push descriptors")?;
        unsafe { push.cmd_push_descriptor_set(cb, point, p.layout.layout, crate::pipelines::PUSH, &writes) };
    }
    Ok(())
}

/// The pipeline, the sets and the root's arguments of one bind point given to Vulkan where
/// they differ from what was given.
unsafe fn bind(card: &vk::Card, r: &mut Recording, compute: bool, p: &Pipeline) -> std::result::Result<(), String> {
    let Recording { cb, bound, applied, allocator, .. } = r;
    let point = if compute { raw::PipelineBindPoint::COMPUTE } else { raw::PipelineBindPoint::GRAPHICS };
    let (bindings, at) = if compute { (&bound.compute, &mut applied.compute) } else { (&bound.graphics, &mut applied.graphics) };
    let d = &card.device;
    if at.pipeline != p.raw {
        crate::census::hit(&crate::census::PIPELINES);
        unsafe { d.cmd_bind_pipeline(*cb, point, p.raw) };
        at.pipeline = p.raw;
    }
    let [views, samplers, view_buffers] = heap_sets(&bound.heaps)?;
    let sets = [views, samplers, p.layout.statics, view_buffers];
    let layout_changed = at.layout != p.layout.layout;
    if layout_changed || at.sets != sets {
        crate::census::hit(&crate::census::SETS);
        unsafe { d.cmd_bind_descriptor_sets(*cb, point, p.layout.layout, crate::pipelines::VIEWS, &sets, &[]) };
        at.sets = sets;
    }
    if layout_changed || at.pushed.as_ref() != Some(&bindings.args) {
        let a = allocator.as_ref().ok_or("a list with no allocator")?;
        let pool = pool_of(a).map_err(|e| e.message())?;
        crate::census::hit(&crate::census::PUSHES);
        unsafe { push(card, *cb, point, p, &bindings.args, pool) }?;
        at.pushed = Some(bindings.args.clone());
    }
    at.layout = p.layout.layout;
    Ok(())
}

/// Direct3D's primitive topology as Vulkan's, and whether it is a strip (None: none Vulkan
/// draws here, a patch list among them).
fn topology(t: i32) -> Option<(raw::PrimitiveTopology, bool)> {
    use raw::PrimitiveTopology as T;
    Some(match t {
        1 => (T::POINT_LIST, false),
        2 => (T::LINE_LIST, false),
        3 => (T::LINE_STRIP, true),
        4 => (T::TRIANGLE_LIST, false),
        5 => (T::TRIANGLE_STRIP, true),
        6 => (T::TRIANGLE_FAN, false),
        10 => (T::LINE_LIST_WITH_ADJACENCY, false),
        11 => (T::LINE_STRIP_WITH_ADJACENCY, true),
        12 => (T::TRIANGLE_LIST_WITH_ADJACENCY, false),
        13 => (T::TRIANGLE_STRIP_WITH_ADJACENCY, true),
        _ => return None,
    })
}

/// The dynamic state, vertex and index buffers of a draw given to Vulkan where they differ.
unsafe fn dynamic(card: &vk::Card, r: &mut Recording, p: &Pipeline, indexed: bool) -> std::result::Result<(), String> {
    let Recording { cb, bound, applied, .. } = r;
    let cb = *cb;
    let d = &card.device;
    // Viewports, flipped: Direct3D's y goes up in clip space, Vulkan's down.
    if bound.viewports.is_empty() {
        return Err("a draw with no viewport set".into());
    }
    let viewports: Vec<raw::Viewport> = bound.viewports.iter().map(|v| raw::Viewport { x: v.TopLeftX, y: v.TopLeftY + v.Height, width: v.Width.max(1e-3), height: -v.Height.max(1e-3), min_depth: v.MinDepth, max_depth: v.MaxDepth }).collect();
    let seen: Vec<[f32; 6]> = viewports.iter().map(|v| [v.x, v.y, v.width, v.height, v.min_depth, v.max_depth]).collect();
    if applied.viewports != seen {
        unsafe { d.cmd_set_viewport_with_count(cb, &viewports) };
        applied.viewports = seen;
    }
    // A scissor rectangle a viewport has none for is empty, as Direct3D's are until set.
    let scissors: Vec<raw::Rect2D> = (0..bound.viewports.len())
        .map(|i| match bound.scissors.get(i) {
            Some(s) => {
                let (x, y) = (s.left.max(0), s.top.max(0));
                raw::Rect2D { offset: raw::Offset2D { x, y }, extent: raw::Extent2D { width: (s.right - x).max(0) as u32, height: (s.bottom - y).max(0) as u32 } }
            }
            None => raw::Rect2D::default(),
        })
        .collect();
    if applied.scissors != scissors {
        unsafe { d.cmd_set_scissor_with_count(cb, &scissors) };
        applied.scissors = scissors;
    }
    let stencil = bound.stencil_ref.unwrap_or(0);
    if applied.stencil != Some(stencil) {
        unsafe { d.cmd_set_stencil_reference(cb, raw::StencilFaceFlags::FRONT_AND_BACK, stencil) };
        applied.stencil = Some(stencil);
    }
    // OMSetBlendFactor with none is (1, 1, 1, 1), as Direct3D reads it.
    let blend = bound.blend_factor.unwrap_or([1.0; 4]);
    if applied.blend != Some(blend) {
        unsafe { d.cmd_set_blend_constants(cb, &blend) };
        applied.blend = Some(blend);
    }
    if card.enabled().depth_bounds {
        let b = bound.depth_bounds.unwrap_or((0.0, 1.0));
        if applied.bounds != Some(b) {
            unsafe { d.cmd_set_depth_bounds(cb, b.0, b.1) };
            applied.bounds = Some(b);
        }
    }
    if p.mesh {
        return Ok(());
    }
    let t = bound.topology.ok_or("a draw with no primitive topology set")?;
    let (topo, strip) = topology(t.0).ok_or_else(|| format!("primitive topology {} (patch lists are not written over Vulkan)", t.0))?;
    let restart = strip && p.strip_cut;
    if applied.topology != Some((topo, restart)) {
        unsafe {
            d.cmd_set_primitive_topology(cb, topo);
            d.cmd_set_primitive_restart_enable(cb, restart);
        }
        applied.topology = Some((topo, restart));
    }
    // The vertex buffers the pipeline reads, at their addresses.
    for slot in 0..VERTEX_SLOTS {
        if p.slots & 1 << slot == 0 {
            continue;
        }
        let want = match bound.vertex_buffers[slot] {
            Some(v) if v.BufferLocation != 0 => {
                let (b, off, rest) = crate::card::buffer_at(v.BufferLocation).ok_or_else(|| format!("vertex buffer {slot} at {:#x}, which no buffer holds", v.BufferLocation))?;
                Some((b, off, (v.SizeInBytes as u64).min(rest), v.StrideInBytes as u64))
            }
            _ if card.enabled().null_descriptor => Some((raw::Buffer::null(), 0, 0, 0)),
            _ => return Err(format!("the pipeline reads vertex buffer {slot} and none is set")),
        };
        if applied.vertex[slot] != want {
            let (b, off, size, stride) = want.unwrap();
            let size = if b == raw::Buffer::null() { raw::WHOLE_SIZE } else { size };
            unsafe { d.cmd_bind_vertex_buffers2(cb, slot as u32, &[b], &[off], Some(&[size]), Some(&[stride])) };
            applied.vertex[slot] = want;
        }
    }
    if indexed {
        let v = bound.index_buffer.filter(|v| v.BufferLocation != 0).ok_or("an indexed draw with no index buffer set")?;
        let ty = match v.Format.0 {
            57 => raw::IndexType::UINT16,
            42 => raw::IndexType::UINT32,
            f => return Err(format!("an index buffer of DXGI format {f}")),
        };
        let (b, off, _) = crate::card::buffer_at(v.BufferLocation).ok_or_else(|| format!("the index buffer at {:#x}, which no buffer holds", v.BufferLocation))?;
        if applied.index != Some((b, off, ty)) {
            unsafe { d.cmd_bind_index_buffer(cb, b, off, ty) };
            applied.index = Some((b, off, ty));
        }
    }
    Ok(())
}

/// A draw or dispatch left out: said (once by reason) and counted (`crate::views::TALLY`).
fn left_out(what: &str, why: String) {
    crate::views::TALLY.add(&crate::views::TALLY.left_out);
    let kind = why.split(':').next().unwrap_or("").to_string();
    once(&format!("{what} left out ({kind})"), || why);
}

/// `ONYX_FACADE_TRACE=draws`: the first 400 draws said with their state, on the error stream.
/// Diag `ONYX_DRAWS_SAID=<first>-<last>,<text>`: the draws of pipelines whose name holds the text,
/// recorded in presents first..=last, said one line each (at most 400): the call (mesh group
/// counts), the render area, viewports and scissors, a scissor of no area or outside the area
/// flagged, and for a scissor smaller than the area the root arguments. After the window, one
/// line counts what was seen. Off unless set; then one relaxed load per draw.
fn said(pipeline: &ID3D12PipelineState, call: &Draw, b: &State, area: raw::Extent2D) {
    static C: std::sync::OnceLock<Option<(u64, u64, String)>> = std::sync::OnceLock::new();
    let Some((first, last, text)) = C.get_or_init(|| {
        let v = std::env::var("ONYX_DRAWS_SAID").ok()?;
        let (range, text) = v.split_once(',')?;
        let (a, z) = range.split_once('-')?;
        Some((a.trim().parse().ok()?, z.trim().parse().ok()?, text.trim().to_string()))
    }) else {
        return;
    };
    static LINES: AtomicU64 = AtomicU64::new(0);
    static SEEN: AtomicU64 = AtomicU64::new(0);
    static FLAGGED: AtomicU64 = AtomicU64::new(0);
    static PART: AtomicU64 = AtomicU64::new(0);
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let now = host::meter::presents();
    if now > *last {
        if !DONE.swap(true, Ordering::Relaxed) {
            eprintln!("facade: draws said ({text}, presents {first}-{last}): {} draws, {} with a scissor smaller than the area, {} flagged (no area, or outside the area)", SEEN.load(Ordering::Relaxed), PART.load(Ordering::Relaxed), FLAGGED.load(Ordering::Relaxed));
        }
        return;
    }
    if now < *first || !pipeline.0.name().contains(text.as_str()) {
        return;
    }
    SEEN.fetch_add(1, Ordering::Relaxed);
    let (w, h) = (area.width as i32, area.height as i32);
    let sc: Vec<(i32, i32, i32, i32)> = b.scissors.iter().map(|r| (r.left, r.top, r.right, r.bottom)).collect();
    let flagged = sc.is_empty() || sc.iter().any(|&(l, t, r, bo)| r <= l || bo <= t || r <= 0 || bo <= 0 || l >= w || t >= h);
    let part = !flagged && sc.iter().any(|&(l, t, r, bo)| l > 0 || t > 0 || r < w || bo < h);
    if flagged {
        FLAGGED.fetch_add(1, Ordering::Relaxed);
    }
    if part {
        PART.fetch_add(1, Ordering::Relaxed);
    }
    if LINES.fetch_add(1, Ordering::Relaxed) >= 400 {
        return;
    }
    let vp: Vec<(f32, f32, f32, f32)> = b.viewports.iter().map(|v| (v.TopLeftX, v.TopLeftY, v.Width, v.Height)).collect();
    let args = if part || flagged { format!("; args {:?}", b.graphics.args) } else { String::new() };
    eprintln!("facade: draw said at present {now}: {} with {:?}: area {w}x{h}; viewports {vp:?}; scissors {sc:?}{}{args}", call_name(call), pipeline.0.name(), if flagged { " FLAGGED" } else { "" });
}

fn traced() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static N: AtomicU64 = AtomicU64::new(0);
    *ON.get_or_init(|| std::env::var("ONYX_FACADE_TRACE").is_ok_and(|v| v == "draws")) && N.fetch_add(1, Ordering::Relaxed) < 400
}

/// `ONYX_FACADE_WATCH=<text>`: every draw of a pipeline whose name holds the text said as
/// `ONYX_FACADE_TRACE=draws` says the first 400 (a diagnostic).
fn watched(p: &ID3D12PipelineState) -> bool {
    static W: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    W.get_or_init(|| std::env::var("ONYX_FACADE_WATCH").ok().filter(|w| !w.is_empty())).as_ref().is_some_and(|w| p.0.name().contains(w.as_str()))
}

fn call_name(c: &Draw) -> String {
    match c {
        Draw::Plain { vertices, instances, first_vertex, first_instance } => format!("draw {vertices}x{instances} from {first_vertex}/{first_instance}"),
        Draw::Indexed { indices, instances, first_index, base_vertex, first_instance } => format!("indexed {indices}x{instances} from {first_index}/{base_vertex}/{first_instance}"),
        Draw::Mesh { x, y, z } => format!("mesh {x}x{y}x{z}"),
        Draw::Indirect { kind, max, count, .. } => format!("indirect {kind} max {max} count {}", count.is_some()),
    }
}

/// The call a draw makes once its state is given.
pub(crate) enum Draw {
    Plain { vertices: u32, instances: u32, first_vertex: u32, first_instance: u32 },
    Indexed { indices: u32, instances: u32, first_index: u32, base_vertex: i32, first_instance: u32 },
    Mesh { x: u32, y: u32, z: u32 },
    /// Vulkan's indirect forms: (kind 0 draw, 1 indexed, 10 mesh; arguments' buffer and
    /// offset; most commands; stride; count buffer and offset).
    Indirect { kind: i32, buffer: raw::Buffer, offset: u64, max: u32, stride: u32, count: Option<(raw::Buffer, u64)> },
}

impl List {
    /// A draw: its state given to Vulkan (`prepare`), then the call. One that cannot be made
    /// is left out, said once by reason and counted.
    pub(crate) fn draw(&self, call: Draw) {
        let mut r = locked(&self.state);
        if !r.open {
            return;
        }
        let card = &self.card;
        let made = (|| -> std::result::Result<(), String> {
            let pipeline = r.bound.pipeline.clone().ok_or("no pipeline set")?;
            let p = pipeline.made();
            if p.compute {
                return Err("the pipeline set is a compute pipeline".into());
            }
            if matches!(call, Draw::Mesh { .. } | Draw::Indirect { kind: 10, .. }) != p.mesh {
                return Err("a mesh dispatch with a vertex pipeline, or a draw with a mesh pipeline".into());
            }
            if !same_root(&r.bound.graphics.root, p) {
                return Err("the graphics root signature set is not the pipeline's".into());
            }
            // Breadcrumbs with the arguments' copies: an indirect draw's record copied before
            // its scope is begun (the scope begun before is ended: its targets are loaded again).
            let args = match call {
                Draw::Indirect { kind, buffer, offset, max, stride, count } => Some(crate::crumbs::Args { buffer, offset, kind, max, stride, count }),
                _ => None,
            };
            let reserved = match &args {
                Some(a) if crate::crumbs::copying() => {
                    end_rendering(card, &mut r);
                    let n = crate::crumbs::reserve(card);
                    crate::crumbs::copy_args(card, r.cb, n, a);
                    n
                }
                _ => 0,
            };
            ensure_rendering(card, &mut r)?;
            fits(card, r.applied.scope.as_ref().expect("begun"), p).map_err(|e| format!("the pipeline does not fit the targets: {e}"))?;
            unsafe {
                bind(card, &mut r, false, p)?;
                dynamic(card, &mut r, p, matches!(call, Draw::Indexed { .. } | Draw::Indirect { kind: 1, .. }))?;
            }
            said(&pipeline, &call, &r.bound, r.applied.scope.as_ref().expect("begun").area.0);
            if traced() || watched(&pipeline) {
                let b = &r.bound;
                let s = r.applied.scope.as_ref().expect("begun");
                let vbs: Vec<String> = (0..VERTEX_SLOTS).filter(|i| p.slots & 1 << i != 0).map(|i| format!("{i}: {:?} at {:?}", b.vertex_buffers[i].map(|v| (v.BufferLocation, v.SizeInBytes, v.StrideInBytes)), b.vertex_buffers[i].and_then(|v| crate::card::buffer_at(v.BufferLocation).map(|x| (x, crate::card::bytes_at(v.BufferLocation, 24).map(|b| b.chunks(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect::<Vec<_>>())))))).collect();
                eprintln!("facade: vertex buffers {vbs:?} index {:?}", b.index_buffer.map(|v| (v.BufferLocation, v.SizeInBytes, v.Format.0, crate::card::buffer_at(v.BufferLocation))));
                eprintln!("facade: draw {:?} with {:?}: area {:?}; pipeline colours {:?} depth {:?} samples {}; targets {:?} depth {:?}; viewports {:?}; scissors {:?}; topology {:?}; args {:?}", call_name(&call), pipeline.0.name(), s.area, p.colours, p.depth, p.samples, s.colours, s.depth_format, b.viewports.iter().map(|v| (v.TopLeftX, v.TopLeftY, v.Width, v.Height, v.MinDepth, v.MaxDepth)).collect::<Vec<_>>(), b.scissors.iter().map(|r| (r.left, r.top, r.right, r.bottom)).collect::<Vec<_>>(), b.topology.map(|t| t.0), b.graphics.args);
            }
            let (d, cb) = (&card.device, r.cb);
            let crumb = crate::crumbs::begin(card, cb, reserved, args, || format!("{} with {:?}: root args {:?}", call_name(&call), pipeline.0.name(), r.bound.graphics.args));
            match call {
                Draw::Indirect { max, .. } => {
                    crate::census::hit(&crate::census::INDIRECT);
                    crate::census::add(&crate::census::INDIRECT_MAX, max as u64);
                }
                _ => crate::census::hit(&crate::census::DRAWS),
            }
            unsafe {
                match call {
                    Draw::Plain { vertices, instances, first_vertex, first_instance } => d.cmd_draw(cb, vertices, instances, first_vertex, first_instance),
                    Draw::Indexed { indices, instances, first_index, base_vertex, first_instance } => d.cmd_draw_indexed(cb, indices, instances, first_index, base_vertex, first_instance),
                    Draw::Mesh { x, y, z } => card.mesh.as_ref().ok_or("no mesh programs")?.cmd_draw_mesh_tasks(cb, x, y, z),
                    Draw::Indirect { kind, buffer, offset, max, stride, count } => match (kind, count) {
                        (0, None) => d.cmd_draw_indirect(cb, buffer, offset, max, stride),
                        (0, Some((c, co))) => d.cmd_draw_indirect_count(cb, buffer, offset, c, co, max, stride),
                        (1, None) => d.cmd_draw_indexed_indirect(cb, buffer, offset, max, stride),
                        (1, Some((c, co))) => d.cmd_draw_indexed_indirect_count(cb, buffer, offset, c, co, max, stride),
                        (_, None) => card.mesh.as_ref().ok_or("no mesh programs")?.cmd_draw_mesh_tasks_indirect(cb, buffer, offset, max, stride),
                        (_, Some((c, co))) => card.mesh.as_ref().ok_or("no mesh programs")?.cmd_draw_mesh_tasks_indirect_count(cb, buffer, offset, c, co, max, stride),
                    },
                }
            }
            crate::crumbs::end(card, cb, crumb);
            if crate::passdump::armed() {
                crate::passdump::call(&mut r.dump, cb, &pipeline, if p.mesh { "mesh" } else { "draw" });
            }
            Ok(())
        })();
        match made {
            Ok(()) => crate::views::TALLY.add(&crate::views::TALLY.recorded),
            Err(e) => left_out("a draw", e),
        }
    }

    /// A dispatch (`indirect`: Vulkan's indirect dispatch at that buffer and offset), outside
    /// any rendering scope.
    pub(crate) fn dispatch(&self, groups: [u32; 3], indirect: Option<crate::crumbs::Args>) {
        let mut r = locked(&self.state);
        if !r.open {
            return;
        }
        let card = &self.card;
        if end_rendering(card, &mut r) {
            crate::census::hit(&crate::census::ENDED_DISPATCH);
        }
        crate::census::hit(&crate::census::DISPATCHES);
        let made = (|| -> std::result::Result<(), String> {
            let pipeline = r.bound.pipeline.clone().ok_or("no pipeline set")?;
            let p = pipeline.made();
            if !p.compute {
                return Err("the pipeline set is not a compute pipeline".into());
            }
            if !same_root(&r.bound.compute.root, p) {
                return Err("the compute root signature set is not the pipeline's".into());
            }
            unsafe { bind(card, &mut r, true, p) }?;
            let reserved = match &indirect {
                Some(a) if crate::crumbs::copying() => {
                    let n = crate::crumbs::reserve(card);
                    crate::crumbs::copy_args(card, r.cb, n, a);
                    n
                }
                _ => 0,
            };
            let crumb = crate::crumbs::begin(card, r.cb, reserved, indirect, || match indirect {
                None => format!("dispatch {groups:?} with {:?}: root args {:?}", pipeline.0.name(), r.bound.compute.args),
                Some(_) => format!("indirect dispatch with {:?}: root args {:?}", pipeline.0.name(), r.bound.compute.args),
            });
            unsafe {
                match indirect {
                    None => card.device.cmd_dispatch(r.cb, groups[0], groups[1], groups[2]),
                    Some(a) => card.device.cmd_dispatch_indirect(r.cb, a.buffer, a.offset),
                }
            }
            crate::crumbs::end(card, r.cb, crumb);
            if crate::passdump::armed() {
                let cb = r.cb;
                crate::passdump::call(&mut r.dump, cb, &pipeline, "dispatch");
            }
            Ok(())
        })();
        match made {
            Ok(()) => crate::views::TALLY.add(&crate::views::TALLY.recorded),
            Err(e) => left_out("a dispatch", e),
        }
    }

    /// ExecuteIndirect (the module's text says which signatures are written).
    pub(crate) fn execute_indirect(&self, signature: &crate::signatures::Signature, max: u32, arguments: &ID3D12Resource, offset: u64, count: Option<(&ID3D12Resource, u64)>) {
        self.hold(std::iter::once(arguments).chain(count.map(|c| c.0)));
        let [a] = &signature.arguments[..] else {
            return left_out("an ExecuteIndirect", format!("a command signature of {} arguments: only one draw or dispatch is written over Vulkan", signature.arguments.len()));
        };
        let Some(b) = arguments.buffer() else { return left_out("an ExecuteIndirect", "an argument buffer with no buffer on the card".into()) };
        let count_res = count;
        let count_at = count.and_then(|(c, o)| c.buffer().map(|c| c.gpu() + o));
        let count = match count {
            Some((c, o)) => match c.buffer() {
                Some(cb) => Some((cb.raw(), o)),
                None => return left_out("an ExecuteIndirect", "a count buffer with no buffer on the card".into()),
            },
            None => None,
        };
        if max == 0 {
            return;
        }
        if crate::census::on() {
            // Diag: the command processor reads an indirect call's arguments (and count) before
            // the call: over the bus where they are processor memory.
            use crate::census as c;
            match b.on_card() {
                Some(false) => c::hit(&c::INDIRECT_ARGS_PC),
                None => c::hit(&c::INDIRECT_ARGS_TILED),
                Some(true) => {}
            }
            if let Some((cr, _)) = count_res {
                if cr.buffer().and_then(|x| x.on_card()) == Some(false) {
                    c::hit(&c::INDIRECT_COUNT_PC);
                }
                c::hit(&c::INDIRECT_COUNTED);
            }
        }
        if crate::passdump::armed() {
            let width = unsafe { arguments.GetDesc() }.Width;
            let gpu = (b.gpu() + offset, count_at);
            self.dumped(|card, cb, d, p| crate::passdump::indirect(card, cb, d, p, a.Type.0, (b.raw(), offset, width), max, signature.stride, count, gpu));
        }
        match a.Type.0 {
            0 | 1 | 10 => {
                if count.is_some() && !self.card.enabled().draw_indirect_count && a.Type.0 != 10 {
                    return left_out("an ExecuteIndirect", "a count buffer, and the card has no indirect draw count".into());
                }
                self.draw(Draw::Indirect { kind: a.Type.0, buffer: b.raw(), offset, max, stride: signature.stride, count })
            }
            2 => {
                if count.is_some() {
                    return left_out("an ExecuteIndirect", "dispatches with a count buffer: Vulkan has no indirect dispatch with a count (NOT YET WRITTEN)".into());
                }
                for i in 0..max as u64 {
                    self.dispatch([0; 3], Some(crate::crumbs::Args { buffer: b.raw(), offset: offset + i * signature.stride as u64, kind: 2, max, stride: signature.stride, count: None }));
                }
            }
            t => left_out("an ExecuteIndirect", format!("a command signature of argument type {t}: NOT YET WRITTEN over Vulkan")),
        }
    }
}
