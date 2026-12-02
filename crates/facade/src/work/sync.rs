//! An enhanced barrier's sync and access (Direct3D 12's D3D12_BARRIER_SYNC and
//! D3D12_BARRIER_ACCESS) as Vulkan's pipeline stages and accesses.
//!
//! Each sync scope is the stages in which this crate records the work Direct3D puts in that
//! scope: draws in the graphics stages (index and vertex fetch in vertex input, the argument
//! and count reads of an indirect call in draw indirect), dispatches in the compute stage, the
//! copies, resolves and query resolves in the transfer stage (vkCmdCopy*, vkCmdResolveImage,
//! vkCmdCopyQueryPoolResults); the clears are moved and cleared between barriers of their own
//! over every stage (`List::clear_*`), so they need nothing of a game's barrier. What this
//! crate does not record itself (ray tracing, video, the split barrier's halves) and a scope
//! of none (SYNC_NONE: gfx sends SYNC_ALL there) is every stage. An access is the Vulkan
//! accesses that work makes (a constant buffer read is a uniform read or, gfx's raw views over
//! the home, a storage read); COMMON is every access, NO_ACCESS none.
//!
//! The stages of a side are then widened to hold each of its accesses (Vulkan's rule: an access
//! names a stage of its side), so a barrier is never narrower than what it says, only than the
//! whole card's stop and flush that every barrier was before (a compute-to-compute barrier
//! waited for the graphics stages and flushed their caches too).

use vk::ash::vk as raw;

type S = raw::PipelineStageFlags;
type A = raw::AccessFlags;

const SYNC_ALL: u32 = 0x1;
const SYNC_DRAW: u32 = 0x2;
const SYNC_INDEX_INPUT: u32 = 0x4;
const SYNC_VERTEX_SHADING: u32 = 0x8;
const SYNC_PIXEL_SHADING: u32 = 0x10;
const SYNC_DEPTH_STENCIL: u32 = 0x20;
const SYNC_RENDER_TARGET: u32 = 0x40;
const SYNC_COMPUTE_SHADING: u32 = 0x80;
const SYNC_COPY: u32 = 0x200;
const SYNC_RESOLVE: u32 = 0x400;
const SYNC_EXECUTE_INDIRECT: u32 = 0x800;
const SYNC_ALL_SHADING: u32 = 0x1000;
const SYNC_NON_PIXEL_SHADING: u32 = 0x2000;
const SYNC_CLEAR_UNORDERED_ACCESS_VIEW: u32 = 0x8000;
/// The scopes written here; any other bit (ray tracing, video, split) is every stage.
const SYNC_KNOWN: u32 = SYNC_ALL | SYNC_DRAW | SYNC_INDEX_INPUT | SYNC_VERTEX_SHADING | SYNC_PIXEL_SHADING | SYNC_DEPTH_STENCIL | SYNC_RENDER_TARGET | SYNC_COMPUTE_SHADING | SYNC_COPY | SYNC_RESOLVE | SYNC_EXECUTE_INDIRECT | SYNC_ALL_SHADING | SYNC_NON_PIXEL_SHADING | SYNC_CLEAR_UNORDERED_ACCESS_VIEW;

const ACCESS_VERTEX_BUFFER: u32 = 0x1;
const ACCESS_CONSTANT_BUFFER: u32 = 0x2;
const ACCESS_INDEX_BUFFER: u32 = 0x4;
const ACCESS_RENDER_TARGET: u32 = 0x8;
const ACCESS_UNORDERED_ACCESS: u32 = 0x10;
const ACCESS_DEPTH_STENCIL_WRITE: u32 = 0x20;
const ACCESS_DEPTH_STENCIL_READ: u32 = 0x40;
const ACCESS_SHADER_RESOURCE: u32 = 0x80;
const ACCESS_INDIRECT_ARGUMENT: u32 = 0x200;
const ACCESS_COPY_DEST: u32 = 0x400;
const ACCESS_COPY_SOURCE: u32 = 0x800;
const ACCESS_RESOLVE_DEST: u32 = 0x1000;
const ACCESS_RESOLVE_SOURCE: u32 = 0x2000;
const ACCESS_NO_ACCESS: u32 = 0x8000_0000;
/// The accesses written here; any other bit (stream output, ray tracing, shading rate, video)
/// is every access.
const ACCESS_KNOWN: u32 = ACCESS_VERTEX_BUFFER | ACCESS_CONSTANT_BUFFER | ACCESS_INDEX_BUFFER | ACCESS_RENDER_TARGET | ACCESS_UNORDERED_ACCESS | ACCESS_DEPTH_STENCIL_WRITE | ACCESS_DEPTH_STENCIL_READ | ACCESS_SHADER_RESOURCE | ACCESS_INDIRECT_ARGUMENT | ACCESS_COPY_DEST | ACCESS_COPY_SOURCE | ACCESS_RESOLVE_DEST | ACCESS_RESOLVE_SOURCE;

/// The shader stages before the rasterizer: vertex, tessellation, geometry, and with `mesh`
/// the task and mesh stages.
fn pre_raster(mesh: bool) -> S {
    let s = S::VERTEX_SHADER | S::TESSELLATION_CONTROL_SHADER | S::TESSELLATION_EVALUATION_SHADER | S::GEOMETRY_SHADER;
    if mesh {
        s | S::TASK_SHADER_EXT | S::MESH_SHADER_EXT
    } else {
        s
    }
}

/// Every shader stage this crate records (`mesh`: the card has mesh programs).
fn shaders(mesh: bool) -> S {
    pre_raster(mesh) | S::FRAGMENT_SHADER | S::COMPUTE_SHADER
}

/// The stages a sync scope (D3D12_BARRIER_SYNC's bits) is recorded in.
pub(crate) fn stages(sync: u32, mesh: bool) -> S {
    if sync == 0 || sync & SYNC_ALL != 0 || sync & !SYNC_KNOWN != 0 {
        return S::ALL_COMMANDS;
    }
    let mut s = S::empty();
    let mut on = |bit: u32, stages: S| {
        if sync & bit != 0 {
            s |= stages;
        }
    };
    on(SYNC_DRAW, S::ALL_GRAPHICS);
    // Vertex fetch takes vertex buffers in vertex shading's scope too.
    on(SYNC_INDEX_INPUT, S::VERTEX_INPUT);
    on(SYNC_VERTEX_SHADING, S::VERTEX_INPUT | pre_raster(mesh));
    on(SYNC_PIXEL_SHADING, S::FRAGMENT_SHADER);
    on(SYNC_DEPTH_STENCIL, S::EARLY_FRAGMENT_TESTS | S::LATE_FRAGMENT_TESTS);
    on(SYNC_RENDER_TARGET, S::COLOR_ATTACHMENT_OUTPUT);
    on(SYNC_COMPUTE_SHADING, S::COMPUTE_SHADER);
    on(SYNC_COPY | SYNC_RESOLVE, S::TRANSFER);
    on(SYNC_EXECUTE_INDIRECT, S::DRAW_INDIRECT);
    on(SYNC_ALL_SHADING, S::VERTEX_INPUT | shaders(mesh));
    on(SYNC_NON_PIXEL_SHADING, S::VERTEX_INPUT | pre_raster(mesh) | S::COMPUTE_SHADER);
    // A view's clear is not written yet (`ClearUnorderedAccessView*`): the stages it would be.
    on(SYNC_CLEAR_UNORDERED_ACCESS_VIEW, S::TRANSFER | S::COMPUTE_SHADER);
    s
}

/// The accesses a barrier access (D3D12_BARRIER_ACCESS's bits) is made of.
pub(crate) fn accesses(access: u32) -> A {
    if access == ACCESS_NO_ACCESS {
        return A::empty();
    }
    if access == 0 || access & !(ACCESS_KNOWN | ACCESS_NO_ACCESS) != 0 {
        return A::MEMORY_READ | A::MEMORY_WRITE;
    }
    let mut a = A::empty();
    let mut on = |bit: u32, accesses: A| {
        if access & bit != 0 {
            a |= accesses;
        }
    };
    on(ACCESS_VERTEX_BUFFER, A::VERTEX_ATTRIBUTE_READ);
    on(ACCESS_CONSTANT_BUFFER, A::UNIFORM_READ | A::SHADER_READ);
    on(ACCESS_INDEX_BUFFER, A::INDEX_READ);
    on(ACCESS_RENDER_TARGET, A::COLOR_ATTACHMENT_READ | A::COLOR_ATTACHMENT_WRITE);
    on(ACCESS_UNORDERED_ACCESS, A::SHADER_READ | A::SHADER_WRITE);
    on(ACCESS_DEPTH_STENCIL_WRITE, A::DEPTH_STENCIL_ATTACHMENT_READ | A::DEPTH_STENCIL_ATTACHMENT_WRITE);
    on(ACCESS_DEPTH_STENCIL_READ, A::DEPTH_STENCIL_ATTACHMENT_READ);
    on(ACCESS_SHADER_RESOURCE, A::SHADER_READ);
    on(ACCESS_INDIRECT_ARGUMENT, A::INDIRECT_COMMAND_READ);
    on(ACCESS_COPY_DEST | ACCESS_RESOLVE_DEST, A::TRANSFER_WRITE);
    on(ACCESS_COPY_SOURCE | ACCESS_RESOLVE_SOURCE, A::TRANSFER_READ);
    a
}

/// `stages` widened to hold each of `accesses` (a stage that makes it), every stage where one
/// is wanted and none of its stages is there.
pub(crate) fn fit(stages: S, accesses: A, mesh: bool) -> S {
    if stages.contains(S::ALL_COMMANDS) {
        return stages;
    }
    let mut s = stages;
    let need = |a: A, by: S, s: &mut S| {
        if accesses.intersects(a) && !s.intersects(by) {
            *s |= by;
        }
    };
    need(A::INDIRECT_COMMAND_READ, S::DRAW_INDIRECT, &mut s);
    need(A::INDEX_READ | A::VERTEX_ATTRIBUTE_READ, S::VERTEX_INPUT, &mut s);
    need(A::COLOR_ATTACHMENT_READ | A::COLOR_ATTACHMENT_WRITE, S::COLOR_ATTACHMENT_OUTPUT, &mut s);
    need(A::DEPTH_STENCIL_ATTACHMENT_READ | A::DEPTH_STENCIL_ATTACHMENT_WRITE, S::EARLY_FRAGMENT_TESTS | S::LATE_FRAGMENT_TESTS, &mut s);
    need(A::TRANSFER_READ | A::TRANSFER_WRITE, S::TRANSFER, &mut s);
    let shading = shaders(mesh);
    if accesses.intersects(A::UNIFORM_READ | A::SHADER_READ | A::SHADER_WRITE) && !s.intersects(shading) {
        return S::ALL_COMMANDS;
    }
    if s.is_empty() {
        S::ALL_COMMANDS
    } else {
        s
    }
}

/// The stages and accesses of the work a resource in a legacy Direct3D state
/// (D3D12_RESOURCE_STATES' bits) is used by, as this crate records that work: what a
/// ResourceBarrier's transition waits for on its before side and holds back on its after side.
/// COMMON (and PRESENT, its alias) is every stage and access: a resource in it may be promoted
/// to any use without a barrier, and decays to it between ExecuteCommandLists. A state this crate
/// does not record (stream output, ray tracing, shading rate, video) is every stage and access.
/// (The public vkd3d-proton maps the states the same way: `vk_access_and_stage_flags_from_d3d12_resource_state`.)
///
/// `ONYX_BARRIERS_FULL=1` (a measurement's switch, read once): every state is every stage and
/// access, as each legacy barrier was before (the whole card stopped and its caches flushed).
pub(crate) fn state_scope(state: u32, mesh: bool) -> (S, A) {
    if full() {
        return (S::ALL_COMMANDS, A::MEMORY_READ | A::MEMORY_WRITE);
    }
    const VERTEX_AND_CONSTANT_BUFFER: u32 = 0x1;
    const INDEX_BUFFER: u32 = 0x2;
    const RENDER_TARGET: u32 = 0x4;
    const UNORDERED_ACCESS: u32 = 0x8;
    const DEPTH_WRITE: u32 = 0x10;
    const DEPTH_READ: u32 = 0x20;
    const NON_PIXEL_SHADER_RESOURCE: u32 = 0x40;
    const PIXEL_SHADER_RESOURCE: u32 = 0x80;
    const INDIRECT_ARGUMENT: u32 = 0x200;
    const COPY_DEST: u32 = 0x400;
    const COPY_SOURCE: u32 = 0x800;
    const RESOLVE_DEST: u32 = 0x1000;
    const RESOLVE_SOURCE: u32 = 0x2000;
    const KNOWN: u32 = VERTEX_AND_CONSTANT_BUFFER | INDEX_BUFFER | RENDER_TARGET | UNORDERED_ACCESS | DEPTH_WRITE | DEPTH_READ | NON_PIXEL_SHADER_RESOURCE | PIXEL_SHADER_RESOURCE | INDIRECT_ARGUMENT | COPY_DEST | COPY_SOURCE | RESOLVE_DEST | RESOLVE_SOURCE;
    if state == 0 || state & !KNOWN != 0 {
        return (S::ALL_COMMANDS, A::MEMORY_READ | A::MEMORY_WRITE);
    }
    let (mut s, mut a) = (S::empty(), A::empty());
    let mut on = |bit: u32, stages: S, accesses: A| {
        if state & bit != 0 {
            s |= stages;
            a |= accesses;
        }
    };
    // A constant buffer may be read as a storage buffer too (gfx's raw views over the home).
    on(VERTEX_AND_CONSTANT_BUFFER, S::VERTEX_INPUT | shaders(mesh), A::VERTEX_ATTRIBUTE_READ | A::UNIFORM_READ | A::SHADER_READ);
    on(INDEX_BUFFER, S::VERTEX_INPUT, A::INDEX_READ);
    on(RENDER_TARGET, S::COLOR_ATTACHMENT_OUTPUT, A::COLOR_ATTACHMENT_READ | A::COLOR_ATTACHMENT_WRITE);
    on(UNORDERED_ACCESS, shaders(mesh), A::SHADER_READ | A::SHADER_WRITE);
    on(DEPTH_WRITE, S::EARLY_FRAGMENT_TESTS | S::LATE_FRAGMENT_TESTS, A::DEPTH_STENCIL_ATTACHMENT_READ | A::DEPTH_STENCIL_ATTACHMENT_WRITE);
    on(DEPTH_READ, S::EARLY_FRAGMENT_TESTS | S::LATE_FRAGMENT_TESTS, A::DEPTH_STENCIL_ATTACHMENT_READ);
    on(NON_PIXEL_SHADER_RESOURCE, pre_raster(mesh) | S::COMPUTE_SHADER, A::SHADER_READ);
    on(PIXEL_SHADER_RESOURCE, S::FRAGMENT_SHADER, A::SHADER_READ);
    // (PREDICATION is the same bit: predication is not recorded here.)
    on(INDIRECT_ARGUMENT, S::DRAW_INDIRECT, A::INDIRECT_COMMAND_READ);
    on(COPY_DEST | RESOLVE_DEST, S::TRANSFER, A::TRANSFER_WRITE);
    on(COPY_SOURCE | RESOLVE_SOURCE, S::TRANSFER, A::TRANSFER_READ);
    (s, a)
}

/// `ONYX_BARRIERS_FULL=1`: legacy barriers and query resolves over every stage, as before.
pub(crate) fn full() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ONYX_BARRIERS_FULL").as_deref() == Ok("1"))
}

/// `ONYX_BARRIERS_SKIP=memory` (a measurement's switch, read once; the picture may be wrong with
/// it): a barrier call that moves no picture's layout records nothing. What is left out is the
/// memory dependency alone (the game's buffer barriers and unordered-access barriers), which on
/// the card is a wait for the stages before it and a flush of its caches: the run tells what
/// those cost a frame, not what may be dropped.
pub(crate) fn skip_memory() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ONYX_BARRIERS_SKIP").as_deref() == Ok("memory"))
}

/// `ONYX_BARRIERS_SKIP=access` (a measurement's switch too): such a call keeps its stages (the
/// wait for the work before it) and names no access (no cache is flushed for it): what the
/// flushes cost apart from the waits. Run k-s1 with `memory` stopped presenting at the world's
/// load: something the game waits for needs the dependency.
pub(crate) fn skip_access() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ONYX_BARRIERS_SKIP").as_deref() == Ok("access"))
}

/// Barrier calls with no layout move (the memory dependency alone), and those left out.
pub(crate) static MEMORY_ONLY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(crate) static WITH_MOVES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Counts the call; true when it is to be left out (`skip_memory`). One line every 2^k calls.
fn memory_only(images: usize, src: S, dst: S) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    if images > 0 {
        WITH_MOVES.fetch_add(1, Relaxed);
        return false;
    }
    let n = MEMORY_ONLY.fetch_add(1, Relaxed) + 1;
    if n.is_power_of_two() && n >= 1 << 16 {
        eprintln!("facade: barrier calls so far: {n} with no layout move (the memory dependency alone{}), {} with moves; this one from {src:?} to {dst:?}", if skip_memory() { ", left out: ONYX_BARRIERS_SKIP=memory" } else { "" }, WITH_MOVES.load(Relaxed));
    }
    skip_memory()
}

/// One ResourceBarrier call's scopes (legacy barriers): the union of its barriers' stages and
/// accesses on each side (`add_*`), recorded as one Vulkan barrier with the layout moves.
#[derive(Default)]
pub(crate) struct Legacy {
    src: S,
    dst: S,
    src_access: A,
    dst_access: A,
}

impl Legacy {
    /// A transition from `before` to `after` (D3D12_RESOURCE_STATES): its two sides' accesses,
    /// for the picture's layout move.
    pub(crate) fn add_transition(&mut self, before: u32, after: u32, mesh: bool) -> (A, A) {
        let (s, sa) = state_scope(before, mesh);
        let (d, da) = state_scope(after, mesh);
        self.add(s, d, sa, da);
        (sa, da)
    }

    /// A UAV barrier: every unordered access (shader reads and writes) before it against every
    /// one after it.
    pub(crate) fn add_uav(&mut self, mesh: bool) {
        let (s, a) = state_scope(0x8, mesh);
        self.add(s, s, a, a);
    }

    /// An aliasing barrier, or one of a type Direct3D has not: everything against everything.
    pub(crate) fn add_all(&mut self) {
        let any = A::MEMORY_READ | A::MEMORY_WRITE;
        self.add(S::ALL_COMMANDS, S::ALL_COMMANDS, any, any);
    }

    fn add(&mut self, s: S, d: S, sa: A, da: A) {
        self.src |= s;
        self.dst |= d;
        self.src_access |= sa;
        self.dst_access |= da;
    }

    /// Nothing added: the call has nothing to order (each of its barriers was a split
    /// transition's first half).
    pub(crate) fn is_empty(&self) -> bool {
        self.src.is_empty()
    }

    /// (source stages, destination stages, source accesses, destination accesses).
    pub(crate) fn masks(&self) -> (S, S, A, A) {
        (self.src, self.dst, self.src_access, self.dst_access)
    }

    /// The Vulkan barrier: the memory dependency of every barrier added, with the layout moves.
    pub(crate) unsafe fn record(&self, card: &vk::Card, cb: raw::CommandBuffer, images: &[raw::ImageMemoryBarrier]) {
        let (src, dst, sa, da) = self.masks();
        if memory_only(images.len(), src, dst) {
            return;
        }
        crate::census::hit(if src == S::ALL_COMMANDS && dst == S::ALL_COMMANDS { &crate::census::FULL_BARRIERS } else { &crate::census::NARROW_BARRIERS });
        crate::census::add(&crate::census::MOVES, images.len() as u64);
        crate::census::barrier(src, dst);
        let memory = [raw::MemoryBarrier::default().src_access_mask(sa).dst_access_mask(da)];
        let memory: &[raw::MemoryBarrier] = if images.is_empty() && skip_access() { &[] } else { &memory };
        unsafe { card.device.cmd_pipeline_barrier(cb, src, dst, raw::DependencyFlags::empty(), memory, &[], images) };
    }
}

/// One Barrier call's scopes: the union of its barriers' stages and accesses on each side.
#[derive(Default)]
pub(crate) struct Scope {
    src: S,
    dst: S,
    src_access: A,
    dst_access: A,
    /// Barriers added (none: the call orders everything, as an empty one always did here).
    n: usize,
}

impl Scope {
    /// One barrier's sync and access (Direct3D's bits), before and after.
    pub(crate) fn add(&mut self, sync_before: u32, sync_after: u32, access_before: u32, access_after: u32, mesh: bool) {
        self.src |= stages(sync_before, mesh);
        self.dst |= stages(sync_after, mesh);
        self.src_access |= accesses(access_before);
        self.dst_access |= accesses(access_after);
        self.n += 1;
    }

    /// (source stages, destination stages, source accesses, destination accesses) for the
    /// barriers added and the layout moves `images`, each side widened to its accesses.
    pub(crate) fn masks(&self, images: &[raw::ImageMemoryBarrier], mesh: bool) -> (S, S, A, A) {
        if self.n == 0 {
            let any = A::MEMORY_READ | A::MEMORY_WRITE;
            return (S::ALL_COMMANDS, S::ALL_COMMANDS, any, any);
        }
        let (sa, da) = images.iter().fold((self.src_access, self.dst_access), |(s, d), i| (s | i.src_access_mask, d | i.dst_access_mask));
        (fit(self.src, sa, mesh), fit(self.dst, da, mesh), self.src_access, self.dst_access)
    }

    /// The Vulkan barrier: the memory dependency of every barrier added, with the layout moves.
    pub(crate) unsafe fn record(&self, card: &vk::Card, cb: raw::CommandBuffer, images: &[raw::ImageMemoryBarrier], mesh: bool) {
        let (src, dst, sa, da) = self.masks(images, mesh);
        if memory_only(images.len(), src, dst) {
            return;
        }
        crate::census::hit(if src == S::ALL_COMMANDS && dst == S::ALL_COMMANDS { &crate::census::FULL_BARRIERS } else { &crate::census::NARROW_BARRIERS });
        crate::census::add(&crate::census::MOVES, images.len() as u64);
        crate::census::barrier(src, dst);
        let memory = [raw::MemoryBarrier::default().src_access_mask(sa).dst_access_mask(da)];
        let memory: &[raw::MemoryBarrier] = if images.is_empty() && skip_access() { &[] } else { &memory };
        unsafe { card.device.cmd_pipeline_barrier(cb, src, dst, raw::DependencyFlags::empty(), memory, &[], images) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_is_the_union_of_its_barriers_and_an_empty_call_orders_everything() {
        let any = A::MEMORY_READ | A::MEMORY_WRITE;
        assert_eq!(Scope::default().masks(&[], true), (S::ALL_COMMANDS, S::ALL_COMMANDS, any, any));
        let mut s = Scope::default();
        // A compute write read by a copy, then a render target read by pixel shading.
        s.add(0x80, 0x200, 0x10, 0x800, true);
        s.add(0x40, 0x10, 0x8, 0x80, true);
        let (src, dst, sa, da) = s.masks(&[], true);
        assert_eq!(src, S::COMPUTE_SHADER | S::COLOR_ATTACHMENT_OUTPUT);
        assert_eq!(dst, S::TRANSFER | S::FRAGMENT_SHADER);
        assert_eq!(sa, A::SHADER_READ | A::SHADER_WRITE | A::COLOR_ATTACHMENT_READ | A::COLOR_ATTACHMENT_WRITE);
        assert_eq!(da, A::TRANSFER_READ | A::SHADER_READ);
        // A layout move's own accesses widen the sides too.
        let image = raw::ImageMemoryBarrier::default().src_access_mask(A::TRANSFER_WRITE).dst_access_mask(A::SHADER_READ);
        let (src, dst, _, _) = s.masks(&[image], true);
        assert!(src.contains(S::TRANSFER) && dst.contains(S::FRAGMENT_SHADER));
    }

    #[test]
    fn a_legacy_barrier_waits_for_the_work_of_its_states_only() {
        let any = A::MEMORY_READ | A::MEMORY_WRITE;
        // A render target read by pixel shading next.
        let mut l = Legacy::default();
        let (sa, da) = l.add_transition(0x4, 0x80, true);
        assert_eq!(l.masks(), (S::COLOR_ATTACHMENT_OUTPUT, S::FRAGMENT_SHADER, A::COLOR_ATTACHMENT_READ | A::COLOR_ATTACHMENT_WRITE, A::SHADER_READ));
        assert_eq!((sa, da), (A::COLOR_ATTACHMENT_READ | A::COLOR_ATTACHMENT_WRITE, A::SHADER_READ));
        // A UAV barrier: shader work against shader work, no copies, no targets.
        let mut u = Legacy::default();
        u.add_uav(true);
        let (src, dst, sa, da) = u.masks();
        assert_eq!((src, dst), (shaders(true), shaders(true)));
        assert_eq!((sa, da), (A::SHADER_READ | A::SHADER_WRITE, A::SHADER_READ | A::SHADER_WRITE));
        assert!(!src.intersects(S::TRANSFER | S::COLOR_ATTACHMENT_OUTPUT));
        // COMMON (promotion and decay), an unknown state and an aliasing barrier: everything.
        assert_eq!(state_scope(0, true), (S::ALL_COMMANDS, any));
        assert_eq!(state_scope(0x400000, true), (S::ALL_COMMANDS, any), "ray tracing structures: every stage");
        assert_eq!(state_scope(0x8 | 0x100, true), (S::ALL_COMMANDS, any), "a known state beside one not recorded here");
        let mut a = Legacy::default();
        a.add_all();
        assert_eq!(a.masks(), (S::ALL_COMMANDS, S::ALL_COMMANDS, any, any));
        // Copies, indirect arguments, depth, the reads of generic read (0xAC3).
        assert_eq!(state_scope(0x400, true), (S::TRANSFER, A::TRANSFER_WRITE));
        assert_eq!(state_scope(0x200, true), (S::DRAW_INDIRECT, A::INDIRECT_COMMAND_READ));
        assert_eq!(state_scope(0x10, true).0, S::EARLY_FRAGMENT_TESTS | S::LATE_FRAGMENT_TESTS);
        let (gs, ga) = state_scope(0xAC3, true);
        assert!(gs.contains(S::VERTEX_INPUT | S::TRANSFER | S::DRAW_INDIRECT | S::COMPUTE_SHADER | S::FRAGMENT_SHADER));
        assert!(!ga.intersects(A::SHADER_WRITE | A::TRANSFER_WRITE | A::MEMORY_WRITE), "generic read writes nothing");
        assert!(!state_scope(0x40, false).0.intersects(S::MESH_SHADER_EXT | S::TASK_SHADER_EXT | S::FRAGMENT_SHADER));
        // Nothing added (a split transition's first half alone): nothing to record.
        assert!(Legacy::default().is_empty());
    }

    #[test]
    fn a_compute_barrier_waits_for_compute_only() {
        // UNORDERED_ACCESS after COMPUTE_SHADING, to SHADER_RESOURCE | UNORDERED_ACCESS before it.
        let (src, dst) = (stages(0x80, true), stages(0x80, true));
        let (sa, da) = (accesses(0x10), accesses(0x90));
        assert_eq!((fit(src, sa, true), fit(dst, da, true)), (S::COMPUTE_SHADER, S::COMPUTE_SHADER));
        assert_eq!((sa, da), (A::SHADER_READ | A::SHADER_WRITE, A::SHADER_READ | A::SHADER_WRITE));
    }

    #[test]
    fn every_scope_holds_the_stages_its_work_is_recorded_in() {
        let m = true;
        assert_eq!(stages(0x1, m), S::ALL_COMMANDS);
        assert_eq!(stages(0, m), S::ALL_COMMANDS, "SYNC_NONE: every stage");
        assert_eq!(stages(0x100, m), S::ALL_COMMANDS, "ray tracing: every stage");
        assert_eq!(stages(0x8000_0000, m), S::ALL_COMMANDS, "a split barrier: every stage");
        assert_eq!(stages(0x80 | 0x100, m), S::ALL_COMMANDS, "a known scope beside an unknown one");
        assert!(stages(0x2, m).contains(S::ALL_GRAPHICS));
        assert!(stages(0x8, m).contains(S::VERTEX_INPUT | S::VERTEX_SHADER | S::GEOMETRY_SHADER | S::MESH_SHADER_EXT | S::TASK_SHADER_EXT));
        assert!(!stages(0x8, false).intersects(S::MESH_SHADER_EXT | S::TASK_SHADER_EXT), "no mesh stages on a card without them");
        assert_eq!(stages(0x10, m), S::FRAGMENT_SHADER);
        assert_eq!(stages(0x20, m), S::EARLY_FRAGMENT_TESTS | S::LATE_FRAGMENT_TESTS);
        assert_eq!(stages(0x40, m), S::COLOR_ATTACHMENT_OUTPUT);
        assert_eq!((stages(0x200, m), stages(0x400, m)), (S::TRANSFER, S::TRANSFER), "copies, resolves and query resolves are transfers");
        assert_eq!(stages(0x800, m), S::DRAW_INDIRECT);
        assert!(stages(0x1000, m).contains(S::FRAGMENT_SHADER | S::COMPUTE_SHADER | S::VERTEX_SHADER | S::MESH_SHADER_EXT));
        let np = stages(0x2000, m);
        assert!(np.contains(S::COMPUTE_SHADER | S::VERTEX_SHADER) && !np.contains(S::FRAGMENT_SHADER));
    }

    #[test]
    fn accesses_are_what_the_work_makes_and_common_is_every_access() {
        assert_eq!(accesses(0), A::MEMORY_READ | A::MEMORY_WRITE);
        assert_eq!(accesses(0x8000_0000), A::empty());
        assert_eq!(accesses(0x100), A::MEMORY_READ | A::MEMORY_WRITE, "stream output: every access");
        assert_eq!(accesses(0x2), A::UNIFORM_READ | A::SHADER_READ, "a constant buffer may be read as a storage buffer");
        assert_eq!(accesses(0x400 | 0x800), A::TRANSFER_READ | A::TRANSFER_WRITE);
        assert_eq!(accesses(0x200), A::INDIRECT_COMMAND_READ);
    }

    #[test]
    fn a_side_is_widened_to_hold_its_accesses() {
        // Indirect arguments written by compute and read by an indirect call named in compute's scope only.
        assert_eq!(fit(S::COMPUTE_SHADER, A::INDIRECT_COMMAND_READ, true), S::COMPUTE_SHADER | S::DRAW_INDIRECT);
        assert_eq!(fit(S::TRANSFER, A::SHADER_READ, true), S::ALL_COMMANDS, "a shader access in a copy's scope: every stage");
        assert_eq!(fit(S::FRAGMENT_SHADER, A::COLOR_ATTACHMENT_WRITE, true), S::FRAGMENT_SHADER | S::COLOR_ATTACHMENT_OUTPUT);
        assert_eq!(fit(S::empty(), A::empty(), true), S::ALL_COMMANDS);
        assert_eq!(fit(S::ALL_COMMANDS, A::SHADER_READ, true), S::ALL_COMMANDS);
    }
}
