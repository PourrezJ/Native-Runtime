//! The card's work, as Direct3D 12 hands it over: fences, command queues, allocators and
//! lists, over the card's one Vulkan queue.
//!
//! How it runs:
//! - A command allocator is a Vulkan command pool, and a list records into one command buffer
//!   of the allocator it was last reset with (`Close` ends the buffer; `Reset` takes a fresh
//!   one from the allocator; the allocator's own `Reset` takes all of them back at once).
//! - A queue is a thread of its own with its calls in the order they were made
//!   (ExecuteCommandLists, Signal, Wait, a swap chain's present). The thread gives each to
//!   the card's one Vulkan queue (`vk::Card::submit`, under the card's lock), so every
//!   Direct3D queue's work reaches the card in one order; a `Wait` holds the thread, and so
//!   the queue's later calls, until the fence has the value, as Direct3D holds a queue.
//! - A fence is a number of ours (`Fence`). A queue's `Signal` submits nothing but a Vulkan
//!   fence, which the card signals when all that was submitted before it is done; one thread
//!   (`waiter`) waits for those in order and then writes the Direct3D fence's value, sets the
//!   events waiting for it and wakes the queues waiting on it. So a fence gets a value only
//!   after the work submitted before its `Signal` is done by the card. (Since all queues
//!   share the Vulkan queue, "before" is over all of them, never less than Direct3D's own.)
//!
//! Layouts. A Vulkan picture is in one layout at a time and each command names it, so the
//! layout must be known where a list is recorded, whatever other lists did. It is, because a
//! Direct3D state or barrier layout is turned into a Vulkan layout by a rule with no memory
//! (`layout_of_state`, `layout_of`):
//! - RENDER_TARGET is COLOR_ATTACHMENT_OPTIMAL, DEPTH_WRITE (DEPTH_STENCIL_WRITE) is
//!   DEPTH_STENCIL_ATTACHMENT_OPTIMAL, UNDEFINED is UNDEFINED;
//! - every other one (common, present, the copy and resolve ones, the shader-resource ones,
//!   generic read, unordered access, and DEPTH_READ / DEPTH_STENCIL_READ) is GENERAL, the one
//!   Vulkan layout that allows all the uses Direct3D allows a texture in several of those at
//!   once (a copy from a texture in COMMON or GENERIC_READ or COPY_SOURCE must name one layout
//!   for all three; a depth texture in DEPTH_READ is read by programs and as a read-only
//!   depth target at once, and a program's view of a picture names GENERAL, `crate::views`).
//! So a copy names GENERAL, a clear of a render target finds it in COLOR_ATTACHMENT_OPTIMAL
//! and a clear of depth in DEPTH_STENCIL_ATTACHMENT_OPTIMAL, since Direct3D asks those states
//! of the caller. A new texture is taken from Vulkan's UNDEFINED to its first layout by a
//! small list of ours that runs before the next submission of any queue (`Engine::first`).
//! Sampling a picture in GENERAL is allowed and may cost on some cards; that is a later
//! refinement, not a fault. A depth-stencil picture's two planes move together here (Vulkan
//! moves them apart only with separateDepthStencilLayouts, which is not turned on).
//!
//! A list's state calls (descriptor heaps, root signatures and arguments, the pipeline,
//! viewports, scissors, input assembly, targets, blend factor, stencil reference, depth bounds,
//! shading rate, markers) are kept in the list as given (`State`), and given to Vulkan at the
//! next draw or dispatch that needs them (`draw.rs`: the pipeline, the heaps' sets, the root's
//! constants and views pushed, the dynamic state, the vertex and index buffers, and the
//! rendering scope of the targets). A rendering scope (dynamic rendering) is begun at a draw
//! and ended by the first command that cannot be inside one (any other command of the list,
//! a change of targets, Close). Queries are recorded over Vulkan query pools
//! (`crate::queries`). The root's constants are written by the list into memory of its
//! allocator's (`Upload`), which the allocator's Reset takes back, as Direct3D lets a list's
//! memory be reused once the allocator is reset.
//!
//! NOT YET WRITTEN, each said where it would be: bundles; a clear of rectangles of a
//! depth-stencil view; a copy whose buffer rows are not whole texels; shading rates; command
//! signatures that change root arguments or buffers in ExecuteIndirect.

use crate::core::{Error, Result};
use crate::formats::Numbers;
use crate::object::{Kind, Object};
use crate::Win32::Foundation::{E_FAIL, E_INVALIDARG, RECT};
use crate::Win32::Graphics::Direct3D12::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use vk::ash::vk as raw;

mod draw;
pub(crate) use draw::Draw;

/// DXGI's word for a device the card has dropped.
const DXGI_ERROR_DEVICE_REMOVED: crate::core::HRESULT = crate::core::HRESULT(0x887A_0005u32 as i32);

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A call that is not yet written over Vulkan and has no result to say so with: said once,
/// on the error stream, the first time it is made.
macro_rules! owed {
    ($what:expr) => {{
        static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
            eprintln!("facade: NOT YET WRITTEN over Vulkan: {} (nothing is done; said once)", $what);
        }
    }};
}
pub(crate) use owed;

// ---- Layouts. ----

/// The Vulkan layout of a texture in a Direct3D resource state (the module's text has the rule).
pub(crate) fn layout_of_state(state: D3D12_RESOURCE_STATES) -> raw::ImageLayout {
    if state.0 & D3D12_RESOURCE_STATE_RENDER_TARGET.0 != 0 {
        raw::ImageLayout::COLOR_ATTACHMENT_OPTIMAL
    } else if state.0 & D3D12_RESOURCE_STATE_DEPTH_WRITE.0 != 0 {
        raw::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL
    } else {
        raw::ImageLayout::GENERAL
    }
}

/// The Vulkan layout of a texture in a Direct3D barrier layout (the module's text has the rule).
pub(crate) fn layout_of(layout: D3D12_BARRIER_LAYOUT) -> raw::ImageLayout {
    match layout {
        D3D12_BARRIER_LAYOUT_UNDEFINED => raw::ImageLayout::UNDEFINED,
        D3D12_BARRIER_LAYOUT_RENDER_TARGET => raw::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
        D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE => raw::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        _ => raw::ImageLayout::GENERAL,
    }
}

/// A layout a picture of these planes can be in: a colour picture asked a depth layout (or
/// the other way) by a caller's mistake stays in GENERAL, which every picture may be in.
fn fitting(layout: raw::ImageLayout, aspects: raw::ImageAspectFlags) -> raw::ImageLayout {
    let colour = aspects == raw::ImageAspectFlags::COLOR;
    match layout {
        raw::ImageLayout::COLOR_ATTACHMENT_OPTIMAL if !colour => raw::ImageLayout::GENERAL,
        raw::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL | raw::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL if colour => raw::ImageLayout::GENERAL,
        l => l,
    }
}

/// Everything a barrier may have read or written before it, and may after it.
const ANY_ACCESS: raw::AccessFlags = raw::AccessFlags::from_raw(raw::AccessFlags::MEMORY_READ.as_raw() | raw::AccessFlags::MEMORY_WRITE.as_raw());

/// A picture's move from one layout to another, after everything recorded before it and
/// before everything after.
fn moved(image: raw::Image, range: raw::ImageSubresourceRange, from: raw::ImageLayout, to: raw::ImageLayout) -> raw::ImageMemoryBarrier<'static> {
    raw::ImageMemoryBarrier::default().old_layout(from).new_layout(to).src_access_mask(if from == raw::ImageLayout::UNDEFINED { raw::AccessFlags::empty() } else { ANY_ACCESS }).dst_access_mask(ANY_ACCESS).src_queue_family_index(raw::QUEUE_FAMILY_IGNORED).dst_queue_family_index(raw::QUEUE_FAMILY_IGNORED).image(image).subresource_range(range)
}

unsafe fn barriers(card: &vk::Card, cb: raw::CommandBuffer, memory: bool, images: &[raw::ImageMemoryBarrier]) {
    if !memory && images.is_empty() {
        return;
    }
    let all = [raw::MemoryBarrier::default().src_access_mask(ANY_ACCESS).dst_access_mask(ANY_ACCESS)];
    unsafe { card.device.cmd_pipeline_barrier(cb, raw::PipelineStageFlags::ALL_COMMANDS, raw::PipelineStageFlags::ALL_COMMANDS, raw::DependencyFlags::empty(), if memory { &all[..] } else { &[] }, &[], images) };
}

/// Whether one picture is of a depth format with no stencil and the other of a colour
/// format, of one texel size: a copy Direct3D makes bit for bit within a format family.
fn depth_and_colour(a: &crate::card::Texture, b: &crate::card::Texture) -> bool {
    let only = |t: &crate::card::Texture| t.aspects() == raw::ImageAspectFlags::DEPTH;
    let colour = |t: &crate::card::Texture| t.aspects() == raw::ImageAspectFlags::COLOR;
    let size = |t: &crate::card::Texture| crate::formats::info(t.desc().Format).map(|i| (i.bytes, i.block));
    ((only(a) && colour(b)) || (colour(a) && only(b))) && size(a).is_some() && size(a) == size(b)
}

// ---- The engine: what all queues share. ----

/// A buffer copy's regions into `dst` from `dst_offset` (from `src_offset` of the source),
/// `bytes` long: the whole when `dst` is not reserved, else only the runs on its mapped tiles
/// (`crate::card::Sparse::mapped_runs`: Direct3D drops a copy's bytes bound for an unmapped tile).
fn into_mapped(dst: &crate::card::Buffer, dst_offset: u64, src_offset: u64, bytes: u64) -> Vec<raw::BufferCopy> {
    match dst.sparse() {
        None => vec![raw::BufferCopy { src_offset, dst_offset, size: bytes }],
        Some(s) => s.mapped_runs(dst_offset, bytes).into_iter().map(|(at, n)| raw::BufferCopy { src_offset: src_offset + (at - dst_offset), dst_offset: at, size: n }).collect(),
    }
}

/// A new texture's first move, from Vulkan's undefined layout to its first Direct3D one.
struct First {
    image: raw::Image,
    aspects: raw::ImageAspectFlags,
    to: raw::ImageLayout,
    /// Where the number of the submission that makes the move is written (`Texture::started`).
    started: *const AtomicU64,
}
unsafe impl Send for First {}

/// What the waiting thread is handed: a Vulkan fence to wait for, and what to do once the
/// card has signalled it.
struct Done {
    fence: raw::Fence,
    /// Direct3D fences that then get a value.
    signals: Vec<(ID3D12Fence, u64)>,
    /// Command buffers of the engine's own pool that are then free.
    scratch: Vec<raw::CommandBuffer>,
    /// The number of a submission of first moves that is then done (0: none).
    first: u64,
    /// The ticket of an ExecuteCommandLists that is then done (0: none).
    ticket: u64,
}

pub(crate) struct Engine {
    card: Arc<vk::Card>,
    /// The first moves not yet recorded. Held from taking them to their submission.
    firsts: Mutex<Vec<First>>,
    /// The number of the last submission of first moves made, and of the last the card has done.
    first_made: AtomicU64,
    first_done: Mutex<u64>,
    first_reached: Condvar,
    /// A command pool for the engine's own small lists.
    scratch: Mutex<raw::CommandPool>,
    done: Mutex<Sender<Done>>,
    /// Why the card stopped taking work, once it has (a failed submission): the device is removed.
    removed: Mutex<Option<String>>,
    /// ExecuteCommandLists calls by ticket: the last given, and those not yet done by the card
    /// (from the call until the card has done its lists), with a condition for each one done.
    tickets: AtomicU64,
    running: Mutex<std::collections::HashSet<u64>>,
    ran: Condvar,
}

/// The engine over the process's card, started at the first ask.
pub(crate) fn engine() -> Result<&'static Engine> {
    static E: OnceLock<std::result::Result<Engine, String>> = OnceLock::new();
    E.get_or_init(|| {
        let card = crate::card::shared()?;
        let pool = unsafe { card.device.create_command_pool(&raw::CommandPoolCreateInfo::default().queue_family_index(card.family).flags(raw::CommandPoolCreateFlags::TRANSIENT), None) }.map_err(|e| format!("vk: a command pool: {e:?}"))?;
        let (tx, rx) = channel();
        std::thread::Builder::new().name("facade: the card's fences".into()).spawn(move || waiter(rx)).map_err(|e| format!("no thread to wait for the card: {e}"))?;
        Ok(Engine { card, firsts: Mutex::new(Vec::new()), first_made: AtomicU64::new(0), first_done: Mutex::new(0), first_reached: Condvar::new(), scratch: Mutex::new(pool), done: Mutex::new(tx), removed: Mutex::new(None), tickets: AtomicU64::new(0), running: Mutex::new(Default::default()), ran: Condvar::new() })
    })
    .as_ref()
    .map_err(|e| Error::new(E_FAIL, e))
}

/// The thread that waits for the card: each Vulkan fence in the order it was submitted, and
/// then what was to follow it.
fn waiter(rx: Receiver<Done>) {
    let Ok(e) = engine() else { return };
    for d in rx {
        // The card signals the fence when all work submitted before it is done. A card that
        // is lost signals nothing more: that is said, and what waits is let go, since no
        // work will ever finish on it (Direct3D too completes a removed device's fences).
        loop {
            match unsafe { e.card.device.wait_for_fences(&[d.fence], true, 1_000_000_000) } {
                Ok(()) => break,
                Err(raw::Result::TIMEOUT) => continue,
                Err(err) => {
                    e.lost(format!("vk: the wait for the card: {err:?}"));
                    break;
                }
            }
        }
        unsafe { e.card.device.destroy_fence(d.fence, None) };
        if !d.scratch.is_empty() {
            let pool = locked(&e.scratch);
            unsafe { e.card.device.free_command_buffers(*pool, &d.scratch) };
        }
        if d.first != 0 {
            *locked(&e.first_done) = d.first;
            e.first_reached.notify_all();
        }
        for (fence, value) in d.signals {
            fence.fence().signal(value);
        }
        if d.ticket != 0 {
            locked(&e.running).remove(&d.ticket);
            e.ran.notify_all();
        }
    }
}

impl Engine {
    /// The card stopped taking work (`lost`), for a caller outside this module.
    pub(crate) fn lost_now(&self, why: String) {
        self.lost(why)
    }

    /// The card stopped taking work: said once, and kept as the device's removal reason.
    fn lost(&self, why: String) {
        let mut r = locked(&self.removed);
        if r.is_none() {
            // The card's own word on its loss, where it can give one (VK_EXT_device_fault).
            let why = match self.card.fault() {
                Some((f, at)) => format!("{why}; the card says: {f}{}", at.iter().flat_map(|a| vk::bindings::readings(*a)).map(|(how, a)| format!("; of our buffers, read {how}: {}", crate::card::holder_of(a | if a >> 47 & 1 == 1 { 0xffff << 48 } else { 0 }))).collect::<String>()),
                None => format!("{why}; the card says nothing of why (no VK_EXT_device_fault)"),
            };
            eprintln!("facade: the card takes no more work: {why}");
            for line in crate::crumbs::in_flight(&self.card, 48).unwrap_or_default() {
                eprintln!("facade: in flight at the loss: {line}");
            }
            *r = Some(why);
        }
    }

    /// GetDeviceRemovedReason's answer: nothing while the card takes work.
    pub(crate) fn removed(&self) -> Result<()> {
        match &*locked(&self.removed) {
            None => Ok(()),
            Some(why) => Err(Error::new(DXGI_ERROR_DEVICE_REMOVED, why)),
        }
    }

    /// A new texture's first move is owed: made before the next submission.
    pub(crate) fn first(&self, texture: &crate::card::Texture, to: raw::ImageLayout) {
        let to = fitting(to, texture.aspects());
        if to == raw::ImageLayout::UNDEFINED {
            texture.started().store(u64::MAX, Ordering::Release);
            return;
        }
        locked(&self.firsts).push(First { image: texture.image(), aspects: texture.aspects(), to, started: texture.started() });
    }

    /// `lists` to the card, after the first moves owed: one submission that starts once
    /// `wait` are signalled and signals `signal` and `fence` (null: none) when it is done.
    /// A failure is the card's loss: said, and kept.
    pub(crate) fn submit(&self, lists: &[raw::CommandBuffer], wait: &[(raw::Semaphore, raw::PipelineStageFlags)], signal: &[raw::Semaphore], fence: raw::Fence) {
        let mut firsts = locked(&self.firsts);
        if firsts.is_empty() {
            drop(firsts);
            if let Err(e) = self.card.submit(lists, wait, signal, fence) {
                self.lost(e);
            }
            return;
        }
        // The first moves, in a list of the engine's own, ahead of the caller's lists in the
        // same submission; a Vulkan fence of its own says when the list can be freed.
        let d = &self.card.device;
        let number = self.first_made.load(Ordering::Relaxed) + 1;
        let made = (|| unsafe {
            let pool = locked(&self.scratch);
            let cb = d.allocate_command_buffers(&raw::CommandBufferAllocateInfo::default().command_pool(*pool).level(raw::CommandBufferLevel::PRIMARY).command_buffer_count(1)).map_err(|e| format!("vk: a command buffer: {e:?}"))?[0];
            d.begin_command_buffer(cb, &raw::CommandBufferBeginInfo::default().flags(raw::CommandBufferUsageFlags::ONE_TIME_SUBMIT)).map_err(|e| format!("vk: begin: {e:?}"))?;
            let moves: Vec<_> = firsts.iter().map(|f| moved(f.image, raw::ImageSubresourceRange { aspect_mask: f.aspects, base_mip_level: 0, level_count: raw::REMAINING_MIP_LEVELS, base_array_layer: 0, layer_count: raw::REMAINING_ARRAY_LAYERS }, raw::ImageLayout::UNDEFINED, f.to)).collect();
            barriers(&self.card, cb, false, &moves);
            d.end_command_buffer(cb).map_err(|e| format!("vk: end: {e:?}"))?;
            Ok::<_, String>(cb)
        })();
        let cb = match made {
            Ok(cb) => cb,
            Err(e) => return self.lost(e),
        };
        let own = match unsafe { d.create_fence(&raw::FenceCreateInfo::default(), None) } {
            Ok(f) => f,
            Err(e) => return self.lost(format!("vk: a fence: {e:?}")),
        };
        // Two submissions with nothing between them (the queue is held): the first moves with
        // their fence, then the caller's lists with the caller's.
        let (semaphores, stages): (Vec<_>, Vec<_>) = wait.iter().copied().unzip();
        let nothing = lists.is_empty() && wait.is_empty() && signal.is_empty();
        let r = {
            let _queue = self.card.queue_lock();
            unsafe { d.queue_submit(self.card.queue, &[raw::SubmitInfo::default().command_buffers(&[cb])], own) }.and_then(|()| {
                if nothing && fence == raw::Fence::null() {
                    Ok(())
                } else if nothing {
                    unsafe { d.queue_submit(self.card.queue, &[], fence) }
                } else {
                    unsafe { d.queue_submit(self.card.queue, &[raw::SubmitInfo::default().command_buffers(lists).wait_semaphores(&semaphores).wait_dst_stage_mask(&stages).signal_semaphores(signal)], fence) }
                }
            })
        };
        if let Err(e) = r {
            self.lost(format!("vk: submit: {e:?}"));
        }
        for f in firsts.drain(..) {
            unsafe { (*f.started).store(number, Ordering::Release) };
        }
        self.first_made.store(number, Ordering::Relaxed);
        drop(firsts);
        let _ = locked(&self.done).send(Done { fence: own, signals: Vec::new(), scratch: vec![cb], first: number, ticket: 0 });
    }

    /// A ticket for an ExecuteCommandLists: running from now until the card has done its lists.
    fn ticket(&self) -> u64 {
        let t = self.tickets.fetch_add(1, Ordering::Relaxed) + 1;
        locked(&self.running).insert(t);
        t
    }

    /// Of `tickets`, how many the card has not yet done.
    fn running_of(&self, tickets: &[u64]) -> usize {
        let r = locked(&self.running);
        tickets.iter().filter(|t| r.contains(t)).count()
    }

    /// Waits until the card has done every one of `tickets` (or has stopped taking work).
    fn wait_tickets(&self, tickets: &[u64]) {
        let mut r = locked(&self.running);
        while tickets.iter().any(|t| r.contains(t)) && locked(&self.removed).is_none() {
            r = self.ran.wait_timeout(r, std::time::Duration::from_millis(100)).unwrap_or_else(|p| p.into_inner()).0;
        }
    }

    /// Everything submitted so far is done by the card: waited for here. (For a caller that
    /// is about to destroy what lists may still use, as a swap chain's pictures.)
    pub(crate) fn settle(&self) {
        let d = &self.card.device;
        let Ok(f) = (unsafe { d.create_fence(&raw::FenceCreateInfo::default(), None) }) else { return };
        if self.card.submit(&[], &[], &[], f).is_ok() {
            while let Err(raw::Result::TIMEOUT) = unsafe { d.wait_for_fences(&[f], true, 1_000_000_000) } {}
        }
        unsafe { d.destroy_fence(f, None) };
    }
}

/// A texture is going: its first move is taken off the list when it was never recorded
/// (`started` 0), or waited for when the card may still be making it.
pub(crate) fn forget(image: raw::Image, started: u64) {
    let Ok(e) = engine() else { return };
    let started = if started == 0 {
        // Under the list's lock: either it is still there (and is taken off), or a
        // submission took it meanwhile and has written its number.
        let mut firsts = locked(&e.firsts);
        match firsts.iter().position(|f| f.image == image) {
            Some(i) => {
                firsts.remove(i);
                return;
            }
            None => e.first_made.load(Ordering::Relaxed),
        }
    } else {
        started
    };
    if started == u64::MAX || started == 0 {
        return;
    }
    let mut done = locked(&e.first_done);
    while *done < started && locked(&e.removed).is_none() {
        done = e.first_reached.wait_timeout(done, std::time::Duration::from_millis(100)).unwrap_or_else(|p| p.into_inner()).0;
    }
}

// ---- Fences. ----

#[derive(Default)]
struct FenceState {
    value: u64,
    /// Events to set when the value reaches theirs: (value, a handle of `win`'s table).
    events: Vec<(u64, isize)>,
}

/// A Direct3D fence: a number, events set when it reaches a value, and threads waiting for one.
#[derive(Default)]
pub(crate) struct Fence {
    state: Mutex<FenceState>,
    reached: Condvar,
}

impl Fence {
    pub(crate) fn new(value: u64) -> Fence {
        Fence { state: Mutex::new(FenceState { value, events: Vec::new() }), reached: Condvar::new() }
    }

    /// GetCompletedValue: the value last signalled.
    pub(crate) fn completed(&self) -> u64 {
        locked(&self.state).value
    }

    /// The fence gets `value` (Direct3D takes any, a lower one too): the events waiting for
    /// a value it now has are set, and the waiting threads look again.
    pub(crate) fn signal(&self, value: u64) {
        let ready: Vec<isize> = {
            let mut s = locked(&self.state);
            s.value = value;
            let (ready, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut s.events).into_iter().partition(|e| e.0 <= value);
            s.events = rest;
            ready.into_iter().map(|e| e.1).collect()
        };
        self.reached.notify_all();
        for event in ready {
            unsafe { win::files::SetEvent(event) };
        }
    }

    /// SetEventOnCompletion: `event` is set once the fence has `value` (at once when it has
    /// it already). With no event the call itself waits until then, as Direct3D's does.
    pub(crate) fn on_completion(&self, value: u64, event: isize) {
        let mut s = locked(&self.state);
        if event == 0 {
            while s.value < value {
                s = self.reached.wait(s).unwrap_or_else(|e| e.into_inner());
            }
        } else if s.value >= value {
            drop(s);
            unsafe { win::files::SetEvent(event) };
        } else {
            s.events.push((value, event));
        }
    }

    /// Waits until the fence has `value` or `stop` is set (looked at ten times a second).
    fn wait(&self, value: u64, stop: &AtomicBool) {
        let mut s = locked(&self.state);
        while s.value < value && !stop.load(Ordering::Relaxed) {
            s = self.reached.wait_timeout(s, std::time::Duration::from_millis(100)).unwrap_or_else(|e| e.into_inner()).0;
        }
    }
}

// ---- Queues. ----

enum Op {
    /// Command buffers and the ticket of the ExecuteCommandLists that gave them.
    Run(Vec<raw::CommandBuffer>, u64),
    Signal(ID3D12Fence, u64),
    Wait(ID3D12Fence, u64),
    Call(Box<dyn FnOnce() + Send>),
}

/// A Direct3D command queue: a thread that hands its calls to the card in their order.
pub(crate) struct Queue {
    tx: Mutex<Option<Sender<Op>>>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    stop: Arc<AtomicBool>,
}

impl Queue {
    pub(crate) fn new() -> Result<Queue> {
        let e = engine()?;
        let (tx, rx) = channel::<Op>();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let thread = std::thread::Builder::new()
            .name("facade: a command queue".into())
            .spawn(move || {
                for op in rx {
                    match op {
                        // With a fence of its own, so the ticket is known done (`Allocator::reset`).
                        Op::Run(lists, ticket) => match unsafe { e.card.device.create_fence(&raw::FenceCreateInfo::default(), None) } {
                            Ok(f) => {
                                e.submit(&lists, &[], &[], f);
                                let _ = locked(&e.done).send(Done { fence: f, signals: Vec::new(), scratch: Vec::new(), first: 0, ticket });
                            }
                            Err(err) => e.lost(format!("vk: a fence: {err:?}")),
                        },
                        Op::Signal(fence, value) => match unsafe { e.card.device.create_fence(&raw::FenceCreateInfo::default(), None) } {
                            Ok(f) => {
                                e.submit(&[], &[], &[], f);
                                let _ = locked(&e.done).send(Done { fence: f, signals: vec![(fence, value)], scratch: Vec::new(), first: 0, ticket: 0 });
                            }
                            Err(err) => e.lost(format!("vk: a fence: {err:?}")),
                        },
                        Op::Wait(fence, value) => fence.fence().wait(value, &stopping),
                        Op::Call(f) => f(),
                    }
                }
            })
            .map_err(|e| Error::new(E_FAIL, format!("no thread for a command queue: {e}")))?;
        Ok(Queue { tx: Mutex::new(Some(tx)), thread: Mutex::new(Some(thread)), stop })
    }

    fn send(&self, op: Op) {
        if let Some(tx) = &*locked(&self.tx) {
            let _ = tx.send(op);
        }
    }

    /// ExecuteCommandLists: the closed lists' command buffers to the card, in order, after
    /// the queue's earlier calls. A list still open is left out (Direct3D drops such a call
    /// with an error message; here the open list alone is dropped, and it is said).
    /// Each list's allocator is told of the call's ticket: its Reset waits for the card to be
    /// done with it (`Allocator::reset`).
    pub(crate) fn execute(&self, lists: &[&Object]) {
        let Ok(e) = engine() else { return };
        let ticket = e.ticket();
        let mut buffers = Vec::with_capacity(lists.len());
        for l in lists {
            let Kind::CommandList { list: Some(list), .. } = &l.kind else { continue };
            let r = locked(&list.state);
            if r.open || r.cb == raw::CommandBuffer::null() {
                eprintln!("facade: ExecuteCommandLists was given {l:?}, which is not closed: it is left out");
                continue;
            }
            if let Some(t) = &r.tickets {
                locked(t).push(ticket);
            }
            buffers.push(r.cb);
        }
        self.send(Op::Run(buffers, ticket));
    }

    /// Signal: `fence` gets `value` once all the card was given before this call is done.
    pub(crate) fn signal(&self, fence: ID3D12Fence, value: u64) {
        self.send(Op::Signal(fence, value));
    }

    /// Wait: the queue's later calls are held until `fence` has `value`.
    pub(crate) fn wait(&self, fence: ID3D12Fence, value: u64) {
        self.send(Op::Wait(fence, value));
    }

    /// `f` run on the queue's thread after its earlier calls; not waited for.
    pub(crate) fn later(&self, f: impl FnOnce() + Send + 'static) {
        self.send(Op::Call(Box::new(f)));
    }

    /// `f` run on the queue's thread after its earlier calls, and waited for: its answer.
    pub(crate) fn call<R: Send + 'static>(&self, f: impl FnOnce() -> R + Send + 'static) -> Option<R> {
        let (tx, rx) = channel();
        self.send(Op::Call(Box::new(move || {
            let _ = tx.send(f());
        })));
        rx.recv().ok()
    }
}

impl Drop for Queue {
    fn drop(&mut self) {
        // The thread ends when it has done what it was sent (a Wait is let go), and is waited for.
        self.stop.store(true, Ordering::Relaxed);
        *locked(&self.tx) = None;
        if let Some(t) = locked(&self.thread).take() {
            let _ = t.join();
        }
    }
}

// ---- Allocators and lists. ----

struct Pool {
    pool: raw::CommandPool,
    free: Vec<raw::CommandBuffer>,
    used: Vec<raw::CommandBuffer>,
    /// Lists recording into one of its buffers now.
    recording: u32,
}

/// A command allocator: a Vulkan command pool and its command buffers, and the memory its
/// lists write the root's constants into (`Upload`).
pub(crate) struct Allocator {
    card: Arc<vk::Card>,
    pool: Mutex<Pool>,
    upload: Mutex<Upload>,
    /// The tickets of the ExecuteCommandLists calls that gave the card a command buffer of its
    /// pool since its last Reset (`Engine::ticket`).
    tickets: Arc<Mutex<Vec<u64>>>,
}

/// Allocator resets (and allocators let go) while the card still ran lists recorded with them:
/// Direct3D's COMMAND_ALLOCATOR_SYNC error, which Vulkan forbids outright (a pool is never
/// reset or destroyed with a command buffer pending). Each such reset waits for the card.
static EARLY_RESETS: AtomicU64 = AtomicU64::new(0);

/// Memory the processor writes and the card reads, given out in order and all taken back at
/// the allocator's Reset: blocks of `CHUNK` bytes (or one as large as a bigger ask), each a
/// buffer mapped for its life.
#[derive(Default)]
struct Upload {
    chunks: Vec<Chunk>,
    /// The block in use and the bytes of it given out.
    current: usize,
    used: u64,
}

struct Chunk {
    buffer: raw::Buffer,
    memory: raw::DeviceMemory,
    ty: u32,
    size: u64,
    at: *mut u8,
}
unsafe impl Send for Chunk {}

const CHUNK: u64 = 1 << 20;
/// The line each piece of upload memory starts on (Vulkan's offsets of uniform buffers are on
/// at most 256 bytes' line).
const UPLOAD_LINE: u64 = 256;

impl Allocator {
    pub(crate) fn new() -> Result<Allocator> {
        let card = engine()?.card.clone();
        let pool = unsafe { card.device.create_command_pool(&raw::CommandPoolCreateInfo::default().queue_family_index(card.family), None) }.map_err(|e| crate::card::failed(format!("vk: a command pool: {e:?}")))?;
        Ok(Allocator { card, pool: Mutex::new(Pool { pool, free: Vec::new(), used: Vec::new(), recording: 0 }), upload: Mutex::new(Upload::default()), tickets: Default::default() })
    }

    /// `bytes` written into the allocator's upload memory: the buffer and offset where they are.
    pub(crate) fn upload(&self, bytes: &[u8]) -> Result<(raw::Buffer, u64)> {
        self.upload_or_space(bytes, bytes.len() as u64)
    }

    /// `len` bytes of the allocator's upload memory for the card's own use until the
    /// allocator's Reset (a copy's way between two pictures): the buffer and offset.
    pub(crate) fn space(&self, len: u64) -> Result<(raw::Buffer, u64)> {
        self.upload_or_space(&[], len)
    }

    /// `upload`'s work: room for `len` bytes, `bytes` (at most `len`) written at its start.
    fn upload_or_space(&self, bytes: &[u8], len: u64) -> Result<(raw::Buffer, u64)> {
        let mut u = locked(&self.upload);
        let need = len.max(1);
        loop {
            if let Some((size, buffer, base)) = u.chunks.get(u.current).map(|c| (c.size, c.buffer, c.at)) {
                let at = u.used.next_multiple_of(UPLOAD_LINE);
                if at + need <= size {
                    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), base.add(at as usize), bytes.len()) };
                    u.used = at + need;
                    return Ok((buffer, at));
                }
                if u.current + 1 < u.chunks.len() && u.chunks[u.current + 1].size >= need {
                    u.current += 1;
                    u.used = 0;
                    continue;
                }
            }
            // A new block, after the last.
            let size = need.max(CHUNK).next_multiple_of(UPLOAD_LINE);
            let card = &self.card;
            let ty = card.memory_type_for(vk::Place::System).ok_or_else(|| Error::new(E_FAIL, "the card has no memory the processor writes"))?;
            let (buffer, needs) = card.buffer(size, vk::Import::No).map_err(crate::card::failed)?;
            let memory = match card.allocate_type(ty, needs.size) {
                Ok(m) => m,
                Err(e) => {
                    unsafe { card.device.destroy_buffer(buffer, None) };
                    return Err(crate::card::failed(e));
                }
            };
            let at = unsafe { card.device.bind_buffer_memory(buffer, memory, 0) }.map_err(|e| format!("vk: an upload block's place: {e:?}")).and_then(|()| card.map(memory));
            let at = match at {
                Ok(a) => a as *mut u8,
                Err(e) => {
                    unsafe {
                        card.device.destroy_buffer(buffer, None);
                        card.free(memory, ty, needs.size);
                    }
                    return Err(crate::card::failed(e));
                }
            };
            let end = u.chunks.len();
            u.chunks.push(Chunk { buffer, memory, ty, size: needs.size, at });
            u.current = end;
            u.used = 0;
        }
    }

    /// Reset: every command buffer of the pool is empty and free again. E_FAIL while a list
    /// is recording into one, as Direct3D refuses it. A reset while the card still runs lists
    /// recorded with the allocator (Direct3D's COMMAND_ALLOCATOR_SYNC error: the caller has
    /// not waited for its fence) waits for the card first, and is said and counted, since
    /// Vulkan forbids resetting a pool whose command buffers are pending (their memory goes).
    pub(crate) fn reset(&self) -> Result<()> {
        let mut p = locked(&self.pool);
        if p.recording != 0 {
            return Err(Error::new(E_FAIL, "ID3D12CommandAllocator::Reset: a command list is recording with this allocator"));
        }
        self.settle("ID3D12CommandAllocator::Reset");
        unsafe { self.card.device.reset_command_pool(p.pool, raw::CommandPoolResetFlags::empty()) }.map_err(|e| crate::card::failed(format!("vk: a command pool's reset: {e:?}")))?;
        let used = std::mem::take(&mut p.used);
        p.free.extend(used);
        let mut u = locked(&self.upload);
        (u.current, u.used) = (0, 0);
        Ok(())
    }

    /// A command buffer of the pool, begun.
    fn begin(&self) -> Result<raw::CommandBuffer> {
        let mut p = locked(&self.pool);
        let d = &self.card.device;
        let cb = match p.free.pop() {
            Some(cb) => cb,
            None => unsafe { d.allocate_command_buffers(&raw::CommandBufferAllocateInfo::default().command_pool(p.pool).level(raw::CommandBufferLevel::PRIMARY).command_buffer_count(1)) }.map_err(|e| crate::card::failed(format!("vk: a command buffer: {e:?}")))?[0],
        };
        // Direct3D runs a closed list as often as it is given, again before the card is done
        // with it too: Vulkan's simultaneous use (a one-time buffer is spent once run).
        if let Err(e) = unsafe { d.begin_command_buffer(cb, &raw::CommandBufferBeginInfo::default().flags(raw::CommandBufferUsageFlags::SIMULTANEOUS_USE)) } {
            p.free.push(cb);
            return Err(crate::card::failed(format!("vk: begin: {e:?}")));
        }
        p.used.push(cb);
        p.recording += 1;
        Ok(cb)
    }
}

impl Allocator {
    /// The card is done with every list given it from this allocator since its last reset;
    /// waited for, and said, when it is not yet (`reset`). `what`: the call, for the words.
    fn settle(&self, what: &str) {
        let tickets = std::mem::take(&mut *locked(&self.tickets));
        let Ok(e) = engine() else { return };
        let running = e.running_of(&tickets);
        if running != 0 {
            let n = EARLY_RESETS.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_power_of_two() {
                eprintln!("facade: {what} while the card still runs {running} ExecuteCommandLists of its lists (Direct3D's COMMAND_ALLOCATOR_SYNC; Vulkan forbids it): waited for the card ({n} such so far)");
            }
            e.wait_tickets(&tickets);
        }
    }
}

/// How many allocator resets waited for the card (`Allocator::reset`).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn early_resets() -> u64 {
    EARLY_RESETS.load(Ordering::Relaxed)
}

impl Drop for Allocator {
    fn drop(&mut self) {
        self.settle("an allocator let go");
        let p = self.pool.get_mut().unwrap_or_else(|e| e.into_inner());
        unsafe { self.card.device.destroy_command_pool(p.pool, None) };
        for c in self.upload.get_mut().unwrap_or_else(|e| e.into_inner()).chunks.drain(..) {
            unsafe {
                self.card.unmap(c.memory);
                self.card.device.destroy_buffer(c.buffer, None);
                self.card.free(c.memory, c.ty, c.size);
            }
        }
    }
}

struct Recording {
    /// The allocator the list records with; None once closed.
    allocator: Option<ID3D12CommandAllocator>,
    /// The tickets of the allocator its command buffer is of (`Allocator::tickets`).
    tickets: Option<Arc<Mutex<Vec<u64>>>>,
    cb: raw::CommandBuffer,
    open: bool,
    /// What the list's state calls set since its creation or last reset.
    bound: State,
    /// What of it has been given to Vulkan, and the rendering scope begun (`draw.rs`).
    applied: draw::Applied,
}

/// A command list: what it records goes into a command buffer of its allocator.
pub(crate) struct List {
    card: Arc<vk::Card>,
    state: Mutex<Recording>,
}

/// A root argument as a list's root setters give it, by parameter index.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Arg {
    /// A descriptor table: the GPU handle of its first slot.
    Table(u64),
    /// 32-bit constants, from the parameter's first value (values never set read 0).
    Constants(Vec<u32>),
    /// A root view (constant buffer, shader resource or unordered access): the card address.
    View(u64),
}

/// One pipeline kind's (graphics or compute) root signature and the arguments set for it.
#[derive(Clone, Default)]
pub(crate) struct Bindings {
    pub root: Option<ID3D12RootSignature>,
    /// By root parameter index; None where nothing was set.
    pub args: Vec<Option<Arg>>,
}

impl Bindings {
    /// A root signature set: one other than the last one leaves no argument set, as in
    /// Direct3D, where a new root signature's arguments are all undefined until set.
    fn root(&mut self, root: Option<ID3D12RootSignature>) {
        if self.root != root {
            self.args.clear();
        }
        self.root = root;
    }
    fn arg(&mut self, index: u32, arg: Arg) {
        let i = index as usize;
        if self.args.len() <= i {
            self.args.resize(i + 1, None);
        }
        self.args[i] = Some(arg);
    }
    /// `values` written from 32-bit value `offset` of constants parameter `index`.
    fn constants(&mut self, index: u32, offset: u32, values: &[u32]) {
        let i = index as usize;
        if self.args.len() <= i {
            self.args.resize(i + 1, None);
        }
        if !matches!(self.args[i], Some(Arg::Constants(_))) {
            self.args[i] = Some(Arg::Constants(Vec::new()));
        }
        if let Some(Arg::Constants(c)) = &mut self.args[i] {
            let end = offset as usize + values.len();
            if c.len() < end {
                c.resize(end, 0);
            }
            c[offset as usize..end].copy_from_slice(values);
        }
    }
}

/// How many viewports and scissor rectangles, render targets and vertex buffers a list may set
/// (Direct3D's D3D12_VIEWPORT_AND_SCISSORRECT_OBJECT_COUNT_PER_PIPELINE,
/// D3D12_SIMULTANEOUS_RENDER_TARGET_COUNT, D3D12_IA_VERTEX_INPUT_RESOURCE_SLOT_COUNT).
const VIEWPORTS: usize = 16;
const TARGETS: usize = 8;
const VERTEX_SLOTS: usize = 32;

/// What a list's state calls set: kept as given, for what records draws and dispatches once
/// pipelines exist over Vulkan. None of it reaches Vulkan yet, and none of it needs to: nothing
/// that reads it can be recorded (no pipeline can be made). A value never set is None (or
/// empty), not Direct3D's default, which this list does not claim to know for each.
#[derive(Clone, Default)]
pub(crate) struct State {
    /// SetDescriptorHeaps: the shader-visible heaps, as given.
    pub heaps: Vec<ID3D12DescriptorHeap>,
    pub graphics: Bindings,
    pub compute: Bindings,
    /// SetPipelineState (and Reset's initial pipeline).
    pub pipeline: Option<ID3D12PipelineState>,
    pub viewports: Vec<D3D12_VIEWPORT>,
    pub scissors: Vec<RECT>,
    pub topology: Option<crate::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY>,
    /// IASetIndexBuffer (None: none set, or unbound with a null view).
    pub index_buffer: Option<D3D12_INDEX_BUFFER_VIEW>,
    pub vertex_buffers: [Option<D3D12_VERTEX_BUFFER_VIEW>; VERTEX_SLOTS],
    /// OMSetRenderTargets: the records of the views named, as they were at the call (Direct3D
    /// reads a target's descriptor when the call is made); None for a handle that held none.
    pub targets: Vec<Option<crate::descriptors::Slot>>,
    pub depth: Option<crate::descriptors::Slot>,
    pub blend_factor: Option<[f32; 4]>,
    pub stencil_ref: Option<u32>,
    pub depth_bounds: Option<(f32, f32)>,
    /// RSSetShadingRate: the base rate and the two combiners (None: the combiners not given,
    /// which Direct3D reads as passing the base rate through).
    pub shading_rate: Option<(D3D12_SHADING_RATE, Option<[D3D12_SHADING_RATE_COMBINER; 2]>)>,
    /// PIX's markers: the events begun and not yet ended (their data, as given), the last
    /// marker set, and how many markers and events the list was given.
    pub events: Vec<Vec<u8>>,
    pub marker: Vec<u8>,
    pub markers: u64,
}

/// A marker's or an event's data as given: (metadata, data, size).
unsafe fn marker_bytes(data: *const std::ffi::c_void, size: u32) -> Vec<u8> {
    if data.is_null() { Vec::new() } else { unsafe { std::slice::from_raw_parts(data as *const u8, size as usize) }.to_vec() }
}

/// The allocator behind its interface.
fn pool_of(a: &ID3D12CommandAllocator) -> Result<&Allocator> {
    match &a.0.kind {
        Kind::CommandAllocator { pool, .. } => Ok(pool),
        _ => Err(Error::new(E_INVALIDARG, "not a command allocator")),
    }
}

impl List {
    /// A list, open and recording with `allocator`, as Direct3D makes one, with `initial` as
    /// its pipeline.
    pub(crate) fn new(allocator: ID3D12CommandAllocator, initial: Option<ID3D12PipelineState>) -> Result<List> {
        let card = engine()?.card.clone();
        let cb = pool_of(&allocator)?.begin()?;
        let tickets = Some(pool_of(&allocator)?.tickets.clone());
        Ok(List { card, state: Mutex::new(Recording { allocator: Some(allocator), tickets, cb, open: true, bound: State { pipeline: initial, ..Default::default() }, applied: Default::default() }) })
    }

    /// What the list's state calls have set (a copy). Read by this crate's tests until draws
    /// and dispatches are written.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn bound(&self) -> State {
        locked(&self.state).bound.clone()
    }

    /// `set` applied to the list's state while it is open; a closed list takes no call (as
    /// Direct3D drops a call to a closed list).
    fn set(&self, set: impl FnOnce(&mut State)) {
        let mut r = locked(&self.state);
        if r.open {
            set(&mut r.bound);
        }
    }

    /// SetDescriptorHeaps: the heaps kept as given.
    pub(crate) fn set_heaps(&self, heaps: &[Option<ID3D12DescriptorHeap>]) {
        self.set(|s| s.heaps = heaps.iter().flatten().cloned().collect());
    }
    /// SetGraphicsRootSignature and SetComputeRootSignature.
    pub(crate) fn set_root(&self, compute: bool, root: Option<ID3D12RootSignature>) {
        self.set(|s| if compute { s.compute.root(root) } else { s.graphics.root(root) });
    }
    /// The root setters but the constants: a table's handle or a root view's address at `index`.
    pub(crate) fn set_arg(&self, compute: bool, index: u32, arg: Arg) {
        self.set(|s| if compute { s.compute.arg(index, arg) } else { s.graphics.arg(index, arg) });
    }
    /// SetGraphicsRoot32BitConstant(s) and SetComputeRoot32BitConstant(s).
    pub(crate) fn set_constants(&self, compute: bool, index: u32, offset: u32, values: &[u32]) {
        self.set(|s| if compute { s.compute.constants(index, offset, values) } else { s.graphics.constants(index, offset, values) });
    }
    /// SetPipelineState.
    pub(crate) fn set_pipeline(&self, pipeline: Option<ID3D12PipelineState>) {
        self.set(|s| s.pipeline = pipeline);
    }
    /// RSSetViewports: at most Direct3D's 16; more are left out, and said.
    pub(crate) fn set_viewports(&self, viewports: &[D3D12_VIEWPORT]) {
        if viewports.len() > VIEWPORTS {
            eprintln!("facade: RSSetViewports was given {} viewports, more than Direct3D's {VIEWPORTS}: the call is left out", viewports.len());
            return;
        }
        self.set(|s| s.viewports = viewports.to_vec());
    }
    /// RSSetScissorRects: at most Direct3D's 16; more are left out, and said.
    pub(crate) fn set_scissors(&self, rects: &[RECT]) {
        if rects.len() > VIEWPORTS {
            eprintln!("facade: RSSetScissorRects was given {} rectangles, more than Direct3D's {VIEWPORTS}: the call is left out", rects.len());
            return;
        }
        self.set(|s| s.scissors = rects.to_vec());
    }
    /// IASetPrimitiveTopology.
    pub(crate) fn set_topology(&self, topology: crate::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY) {
        self.set(|s| s.topology = Some(topology));
    }
    /// IASetIndexBuffer (None: unbound).
    pub(crate) fn set_index_buffer(&self, view: Option<D3D12_INDEX_BUFFER_VIEW>) {
        self.set(|s| s.index_buffer = view);
    }
    /// IASetVertexBuffers: `views` at slots from `start` (None for the slots unbound with no
    /// views given); slots past Direct3D's 32 leave the call out, and are said.
    pub(crate) fn set_vertex_buffers(&self, start: u32, count: u32, views: Option<&[D3D12_VERTEX_BUFFER_VIEW]>) {
        let end = start as usize + count as usize;
        if end > VERTEX_SLOTS {
            eprintln!("facade: IASetVertexBuffers names slots {start}..{end}, past Direct3D's {VERTEX_SLOTS}: the call is left out");
            return;
        }
        self.set(|s| {
            for (i, slot) in s.vertex_buffers[start as usize..end].iter_mut().enumerate() {
                *slot = views.map(|v| v[i]);
            }
        });
    }
    /// OMSetRenderTargets: each target's record read now (Direct3D reads a target's descriptor
    /// at the call), from the handles given or, with `single`, from the range starting at the
    /// first; the depth-stencil view's likewise. More than Direct3D's 8 targets leave the call
    /// out, and are said.
    pub(crate) fn set_targets(&self, count: u32, handles: *const D3D12_CPU_DESCRIPTOR_HANDLE, single: bool, depth: Option<D3D12_CPU_DESCRIPTOR_HANDLE>) {
        if count as usize > TARGETS {
            return eprintln!("facade: OMSetRenderTargets was given {count} targets, more than Direct3D's {TARGETS}: the call is left out");
        }
        let handle = |i: usize| -> Option<D3D12_CPU_DESCRIPTOR_HANDLE> {
            if handles.is_null() {
                None
            } else if single {
                Some(D3D12_CPU_DESCRIPTOR_HANDLE { ptr: unsafe { (*handles).ptr } + i * crate::descriptors::STEP })
            } else {
                Some(unsafe { *handles.add(i) })
            }
        };
        let targets = (0..count as usize).map(|i| handle(i).and_then(crate::descriptors::read)).collect();
        let depth = depth.and_then(crate::descriptors::read);
        self.set(|s| {
            s.targets = targets;
            s.depth = depth;
        });
    }
    pub(crate) fn set_blend_factor(&self, factor: Option<[f32; 4]>) {
        self.set(|s| s.blend_factor = factor);
    }
    pub(crate) fn set_stencil_ref(&self, value: u32) {
        self.set(|s| s.stencil_ref = Some(value));
    }
    pub(crate) fn set_depth_bounds(&self, min: f32, max: f32) {
        self.set(|s| s.depth_bounds = Some((min, max)));
    }
    pub(crate) fn set_shading_rate(&self, rate: D3D12_SHADING_RATE, combiners: Option<[D3D12_SHADING_RATE_COMBINER; 2]>) {
        self.set(|s| s.shading_rate = Some((rate, combiners)));
    }
    /// SetMarker, BeginEvent and EndEvent: PIX's markers, kept (`State::events`).
    pub(crate) unsafe fn marker(&self, data: *const std::ffi::c_void, size: u32) {
        let bytes = unsafe { marker_bytes(data, size) };
        self.set(|s| {
            s.marker = bytes;
            s.markers += 1;
        });
    }
    pub(crate) unsafe fn begin_event(&self, data: *const std::ffi::c_void, size: u32) {
        let bytes = unsafe { marker_bytes(data, size) };
        self.set(|s| {
            s.events.push(bytes);
            s.markers += 1;
        });
    }
    pub(crate) fn end_event(&self) {
        self.set(|s| {
            s.events.pop();
        });
    }

    /// Close: the recording ends. E_FAIL for a list already closed.
    pub(crate) fn close(&self) -> Result<()> {
        let mut r = locked(&self.state);
        if !r.open {
            return Err(Error::new(E_FAIL, "ID3D12GraphicsCommandList::Close: the list is closed already"));
        }
        draw::end_rendering(&self.card, &mut r);
        r.open = false;
        if let Some(a) = r.allocator.take() {
            if let Ok(p) = pool_of(&a) {
                locked(&p.pool).recording -= 1;
            }
        }
        unsafe { self.card.device.end_command_buffer(r.cb) }.map_err(|e| crate::card::failed(format!("vk: end: {e:?}")))
    }

    /// Reset: the list records anew, into a fresh command buffer of `allocator`. E_FAIL for
    /// a list that is still open. What it recorded before stays in its old command buffer,
    /// which the card may still be given or be running.
    pub(crate) fn reset(&self, allocator: ID3D12CommandAllocator, initial: Option<ID3D12PipelineState>) -> Result<()> {
        let mut r = locked(&self.state);
        if r.open {
            return Err(Error::new(E_FAIL, "ID3D12GraphicsCommandList::Reset: the list is still open"));
        }
        r.cb = pool_of(&allocator)?.begin()?;
        r.tickets = Some(pool_of(&allocator)?.tickets.clone());
        r.allocator = Some(allocator);
        r.open = true;
        // A list starts its recording anew with nothing set, as Direct3D's does, but the pipeline given.
        r.bound = State { pipeline: initial, ..Default::default() };
        r.applied = Default::default();
        Ok(())
    }

    /// The open list's command buffer given to `record`, outside any rendering scope (one
    /// begun is ended first); a closed list records nothing.
    #[track_caller]
    pub(crate) fn record(&self, record: impl FnOnce(&vk::Card, raw::CommandBuffer)) {
        let at = std::panic::Location::caller();
        let mut r = locked(&self.state);
        if r.open {
            draw::end_rendering(&self.card, &mut r);
            // (Breadcrumbs: copies, clears, barriers and queries are calls the card runs too.)
            let crumb = crate::crumbs::begin(&self.card, r.cb, None, || format!("recorded at {}:{}", at.file(), at.line()));
            record(&self.card, r.cb);
            crate::crumbs::end(&self.card, r.cb, crumb);
        }
    }

    /// ResourceBarrier: each transition of a texture is its move between the two states'
    /// layouts (a subresource or all of them), after what was recorded before; every barrier,
    /// of a buffer too, also orders all reads and writes before it against all after it.
    /// The first half of a split transition (BEGIN_ONLY) does nothing: the move is made at
    /// its second half.
    pub(crate) fn resource_barrier(&self, list: &[D3D12_RESOURCE_BARRIER]) {
        self.record(|card, cb| {
            let mut moves = Vec::new();
            for b in list {
                if b.Type != D3D12_RESOURCE_BARRIER_TYPE_TRANSITION || b.Flags.0 & D3D12_RESOURCE_BARRIER_FLAG_BEGIN_ONLY.0 != 0 {
                    continue;
                }
                let t = unsafe { &b.Anonymous.Transition };
                let Some(texture) = t.pResource.as_ref().and_then(|r| r.texture()) else { continue };
                let (from, to) = (fitting(layout_of_state(t.StateBefore), texture.aspects()), fitting(layout_of_state(t.StateAfter), texture.aspects()));
                if from == to {
                    continue;
                }
                match whole_planes(texture, subresources(texture, t.Subresource)) {
                    Some(range) => moves.push(moved(texture.image(), range, from, to)),
                    None => eprintln!("facade: ResourceBarrier names subresource {} of a texture that has no such one: left out", t.Subresource),
                }
            }
            unsafe { barriers(card, cb, true, &moves) };
        });
    }

    /// Barrier (enhanced barriers): a texture barrier is the texture's move between the two
    /// layouts over the subresources named (from UNDEFINED, or with the discard flag, its
    /// old contents are let go); every group, buffers' and global ones too, orders all reads
    /// and writes before it against all after it.
    pub(crate) fn barrier(&self, groups: &[D3D12_BARRIER_GROUP]) {
        self.record(|card, cb| {
            let mut moves = Vec::new();
            for g in groups {
                if g.Type != D3D12_BARRIER_TYPE_TEXTURE || g.NumBarriers == 0 {
                    continue;
                }
                for b in unsafe { std::slice::from_raw_parts(g.Anonymous.pTextureBarriers, g.NumBarriers as usize) } {
                    let Some(texture) = b.pResource.as_ref().and_then(|r| r.texture()) else { continue };
                    let discard = b.Flags.0 & D3D12_TEXTURE_BARRIER_FLAG_DISCARD.0 != 0;
                    let (from, to) = (if discard { raw::ImageLayout::UNDEFINED } else { fitting(layout_of(b.LayoutBefore), texture.aspects()) }, fitting(layout_of(b.LayoutAfter), texture.aspects()));
                    if from == to || to == raw::ImageLayout::UNDEFINED {
                        continue;
                    }
                    let s = &b.Subresources;
                    let range = if s.NumMipLevels == 0 {
                        subresources(texture, s.IndexOrFirstMipLevel)
                    } else {
                        let (levels, layers) = texture.counts();
                        let aspects = (s.FirstPlane..s.FirstPlane + s.NumPlanes.max(1)).filter_map(|p| texture.plane(p)).fold(raw::ImageAspectFlags::empty(), |a, b| a | b);
                        (s.IndexOrFirstMipLevel < levels && s.FirstArraySlice < layers && !aspects.is_empty()).then(|| raw::ImageSubresourceRange { aspect_mask: aspects, base_mip_level: s.IndexOrFirstMipLevel, level_count: s.NumMipLevels.min(levels - s.IndexOrFirstMipLevel), base_array_layer: s.FirstArraySlice, layer_count: s.NumArraySlices.max(1).min(layers - s.FirstArraySlice) })
                    };
                    match whole_planes(texture, range) {
                        Some(range) => moves.push(moved(texture.image(), range, from, to)),
                        None => eprintln!("facade: Barrier names subresources {s:?} that the texture has not: left out"),
                    }
                }
            }
            unsafe { barriers(card, cb, true, &moves) };
        });
    }

    /// CopyBufferRegion: `bytes` from one buffer to another.
    pub(crate) fn copy_buffer(&self, dst: &ID3D12Resource, dst_offset: u64, src: &ID3D12Resource, src_offset: u64, bytes: u64) {
        let (Some(d), Some(s)) = (dst.buffer(), src.buffer()) else {
            return eprintln!("facade: CopyBufferRegion between resources that are not both buffers on the card: nothing is copied");
        };
        if bytes == 0 {
            return;
        }
        let regions = into_mapped(d, dst_offset, src_offset, bytes);
        if regions.is_empty() {
            return;
        }
        self.record(|card, cb| unsafe { card.device.cmd_copy_buffer(cb, s.raw(), d.raw(), &regions) });
    }

    /// CopyTextureRegion: a box of one subresource to a place in another, between two
    /// textures, or between a texture and a buffer laid out as a footprint says. Both
    /// pictures are in the layout their Direct3D state gives them for a copy (GENERAL).
    pub(crate) fn copy_texture_region(&self, dst: &D3D12_TEXTURE_COPY_LOCATION, at: (u32, u32, u32), src: &D3D12_TEXTURE_COPY_LOCATION, src_box: Option<&D3D12_BOX>) {
        let (Some(d), Some(s)) = (dst.pResource.as_ref(), src.pResource.as_ref()) else { return };
        let general = raw::ImageLayout::GENERAL;
        let offset = |x: u32, y: u32, z: u32| raw::Offset3D { x: x as i32, y: y as i32, z: z as i32 };
        // A subresource of a texture as Vulkan names it: one level, one layer, one plane.
        let layers = |t: &crate::card::Texture, index: u32| {
            let (level, layer, plane) = crate::formats::subresource(t.desc(), index)?;
            Some((raw::ImageSubresourceLayers { aspect_mask: t.plane(plane)?, mip_level: level, base_array_layer: layer, layer_count: 1 }, t.extent(level)))
        };
        // The box copied, in the source's texels: all of the source when none is given.
        let boxed = |whole: raw::Extent3D| match src_box {
            Some(b) => (offset(b.left, b.top, b.front), raw::Extent3D { width: b.right.saturating_sub(b.left), height: b.bottom.saturating_sub(b.top), depth: b.back.saturating_sub(b.front) }),
            None => (offset(0, 0, 0), whole),
        };
        // A footprint's rows as Vulkan counts them: in texels, so the pitch must be whole blocks.
        let rows = |f: &D3D12_PLACED_SUBRESOURCE_FOOTPRINT| {
            let i = crate::formats::info(f.Footprint.Format)?;
            (f.Footprint.RowPitch % i.bytes == 0).then(|| (f.Footprint.RowPitch / i.bytes * i.block.0, f.Footprint.Height.next_multiple_of(i.block.1)))
        };
        unsafe {
            match (d.texture(), dst.Type, s.texture(), src.Type) {
                (Some(dt), D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, Some(st), D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX) => {
                    let (Some((dl, _)), Some((sl, whole))) = (layers(dt, dst.Anonymous.SubresourceIndex), layers(st, src.Anonymous.SubresourceIndex)) else {
                        return eprintln!("facade: CopyTextureRegion names a subresource a texture has not: nothing is copied");
                    };
                    let (from, extent) = boxed(whole);
                    self.record(|card, cb| card.device.cmd_copy_image(cb, st.image(), general, dt.image(), general, &[raw::ImageCopy { src_subresource: sl, src_offset: from, dst_subresource: dl, dst_offset: offset(at.0, at.1, at.2), extent }]));
                }
                (Some(dt), D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, None, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT) => {
                    let (Some(sb), f) = (s.buffer(), &src.Anonymous.PlacedFootprint) else { return };
                    let (Some((dl, _)), Some((row, height))) = (layers(dt, dst.Anonymous.SubresourceIndex), rows(f)) else {
                        return owed!("ID3D12GraphicsCommandList::CopyTextureRegion from a buffer whose rows are not whole texels of a format in the table, or to a subresource the texture has not");
                    };
                    let (from, extent) = boxed(raw::Extent3D { width: f.Footprint.Width, height: f.Footprint.Height, depth: f.Footprint.Depth });
                    // The box's first texel lies in the buffer at the footprint's start plus its rows and blocks before it.
                    let i = crate::formats::info(f.Footprint.Format).expect("checked by rows");
                    let start = f.Offset + (from.z as u64 * (height / i.block.1) as u64 + (from.y as u32 / i.block.1) as u64) * f.Footprint.RowPitch as u64 + (from.x as u32 / i.block.0) as u64 * i.bytes as u64;
                    self.record(|card, cb| card.device.cmd_copy_buffer_to_image(cb, sb.raw(), dt.image(), general, &[raw::BufferImageCopy { buffer_offset: start, buffer_row_length: row, buffer_image_height: height, image_subresource: dl, image_offset: offset(at.0, at.1, at.2), image_extent: extent }]));
                }
                (None, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT, Some(st), D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX) => {
                    let (Some(db), f) = (d.buffer(), &dst.Anonymous.PlacedFootprint) else { return };
                    let (Some((sl, whole)), Some((row, height))) = (layers(st, src.Anonymous.SubresourceIndex), rows(f)) else {
                        return owed!("ID3D12GraphicsCommandList::CopyTextureRegion to a buffer whose rows are not whole texels of a format in the table, or from a subresource the texture has not");
                    };
                    let (from, extent) = boxed(whole);
                    let i = crate::formats::info(f.Footprint.Format).expect("checked by rows");
                    let start = f.Offset + (at.2 as u64 * (height / i.block.1) as u64 + (at.1 / i.block.1) as u64) * f.Footprint.RowPitch as u64 + (at.0 / i.block.0) as u64 * i.bytes as u64;
                    self.record(|card, cb| card.device.cmd_copy_image_to_buffer(cb, st.image(), general, db.raw(), &[raw::BufferImageCopy { buffer_offset: start, buffer_row_length: row, buffer_image_height: height, image_subresource: sl, image_offset: from, image_extent: extent }]));
                }
                _ => eprintln!("facade: CopyTextureRegion between locations that are neither two texture subresources nor a texture subresource and a buffer footprint: nothing is copied"),
            }
        }
    }

    /// CopyResource: all of one resource to another of the same kind and size: a buffer's
    /// bytes, or every subresource of a texture.
    pub(crate) fn copy_resource(&self, dst: &ID3D12Resource, src: &ID3D12Resource) {
        match ((dst.buffer(), src.buffer()), (dst.texture(), src.texture())) {
            ((Some(d), Some(s)), _) => {
                let bytes = unsafe { dst.GetDesc() }.Width.min(unsafe { src.GetDesc() }.Width);
                let regions = into_mapped(d, 0, 0, bytes);
                if !regions.is_empty() {
                    self.record(|card, cb| unsafe { card.device.cmd_copy_buffer(cb, s.raw(), d.raw(), &regions) });
                }
            }
            (_, (Some(d), Some(s))) => {
                let ((levels, layers), aspects) = (s.counts(), s.aspects());
                // A depth picture and a colour one of one texel size: Direct3D copies the bits
                // between a depth format and a colour format of its family (D16_UNORM and
                // R16_FLOAT, both R16_TYPELESS); Vulkan copies a depth plane only to and from a
                // buffer, so the bits go through one of the allocator's.
                if d.counts() == (levels, layers) && d.extent(0) == s.extent(0) && depth_and_colour(d, s) {
                    return self.copy_through_buffer(d, s);
                }
                if d.counts() != (levels, layers) || d.aspects() != aspects || d.extent(0) != s.extent(0) {
                    let said = |t: &crate::card::Texture| format!("{:?} {}x{}x{} levels {} layers {} {:?}", t.format(), t.extent(0).width, t.extent(0).height, t.extent(0).depth, t.counts().0, t.counts().1, t.aspects());
                    return eprintln!("facade: CopyResource between textures that differ in size, levels, layers or planes: nothing is copied (to {}, from {})", said(d), said(s));
                }
                // One region a level and a plane, all layers at once.
                let planes: Vec<_> = [raw::ImageAspectFlags::COLOR, raw::ImageAspectFlags::DEPTH, raw::ImageAspectFlags::STENCIL].into_iter().filter(|a| aspects.contains(*a)).collect();
                let regions: Vec<_> = (0..levels)
                    .flat_map(|level| planes.iter().map(move |a| (level, *a)))
                    .map(|(level, a)| {
                        let l = raw::ImageSubresourceLayers { aspect_mask: a, mip_level: level, base_array_layer: 0, layer_count: layers };
                        raw::ImageCopy { src_subresource: l, src_offset: raw::Offset3D::default(), dst_subresource: l, dst_offset: raw::Offset3D::default(), extent: s.extent(level) }
                    })
                    .collect();
                self.record(|card, cb| unsafe { card.device.cmd_copy_image(cb, s.image(), raw::ImageLayout::GENERAL, d.image(), raw::ImageLayout::GENERAL, &regions) });
            }
            _ => eprintln!("facade: CopyResource between resources that are not two buffers or two textures on the card: nothing is copied"),
        }
    }

    /// CopyResource from a depth picture to a colour one or back (`depth_and_colour`): each
    /// level, all layers, copied into the allocator's memory and from there into the other,
    /// tightly packed. A copy left out when the allocator has no room is said.
    fn copy_through_buffer(&self, d: &crate::card::Texture, s: &crate::card::Texture) {
        let Some(allocator) = locked(&self.state).allocator.clone() else { return };
        let Some(bytes) = crate::formats::info(s.desc().Format).map(|i| i.bytes as u64) else { return };
        let (levels, layers) = s.counts();
        let plane = |t: &crate::card::Texture| if t.aspects().contains(raw::ImageAspectFlags::DEPTH) { raw::ImageAspectFlags::DEPTH } else { raw::ImageAspectFlags::COLOR };
        let (mut out, mut into, mut at) = (Vec::new(), Vec::new(), 0u64);
        for level in 0..levels {
            let e = s.extent(level);
            let region = |t: &crate::card::Texture, offset: u64| raw::BufferImageCopy { buffer_offset: offset, buffer_row_length: 0, buffer_image_height: 0, image_subresource: raw::ImageSubresourceLayers { aspect_mask: plane(t), mip_level: level, base_array_layer: 0, layer_count: layers }, image_offset: raw::Offset3D::default(), image_extent: e };
            out.push(region(s, at));
            into.push(region(d, at));
            // A depth plane's place in a buffer is on a 4-byte line.
            at += (e.width as u64 * e.height as u64 * e.depth as u64 * layers as u64 * bytes).next_multiple_of(4);
        }
        let (buffer, base) = match pool_of(&allocator).and_then(|a| a.space(at)) {
            Ok(b) => b,
            Err(e) => return eprintln!("facade: CopyResource between a depth and a colour texture left out: no room for its {at} bytes ({})", e.message()),
        };
        for r in out.iter_mut().chain(into.iter_mut()) {
            r.buffer_offset += base;
        }
        self.record(|card, cb| unsafe {
            card.device.cmd_copy_image_to_buffer(cb, s.image(), raw::ImageLayout::GENERAL, buffer, &out);
            barriers(card, cb, true, &[]);
            card.device.cmd_copy_buffer_to_image(cb, buffer, d.image(), raw::ImageLayout::GENERAL, &into);
        });
    }

    /// ResolveSubresource: a multisampled subresource resolved into one of one sample
    /// (vkCmdResolveImage), both in the layout Direct3D's resolve states give them (GENERAL).
    /// The format given must be the two's (a resolve in another format, which Direct3D allows
    /// for typeless textures, is not written and is said).
    pub(crate) fn resolve(&self, dst: &ID3D12Resource, dst_sub: u32, src: &ID3D12Resource, src_sub: u32, format: crate::Win32::Graphics::Dxgi::Common::DXGI_FORMAT) {
        let (Some(d), Some(s)) = (dst.texture(), src.texture()) else {
            return eprintln!("facade: ResolveSubresource between resources that are not two textures: nothing is resolved");
        };
        let layers = |t: &crate::card::Texture, index: u32| {
            let (level, layer, plane) = crate::formats::subresource(t.desc(), index)?;
            Some((raw::ImageSubresourceLayers { aspect_mask: t.plane(plane)?, mip_level: level, base_array_layer: layer, layer_count: 1 }, t.extent(level)))
        };
        let (Some((dl, _)), Some((sl, extent))) = (layers(d, dst_sub), layers(s, src_sub)) else {
            return eprintln!("facade: ResolveSubresource names a subresource a texture has not: nothing is resolved");
        };
        if let Some(i) = crate::formats::info(format) {
            if i.vk != d.format() || i.vk != s.format() {
                return owed!("ID3D12GraphicsCommandList::ResolveSubresource in a format other than the two textures'");
            }
        }
        let region = raw::ImageResolve { src_subresource: sl, src_offset: raw::Offset3D::default(), dst_subresource: dl, dst_offset: raw::Offset3D::default(), extent };
        self.record(|card, cb| unsafe { card.device.cmd_resolve_image(cb, s.image(), raw::ImageLayout::GENERAL, d.image(), raw::ImageLayout::GENERAL, &[region]) });
    }

    /// ClearRenderTargetView: the view's level and layers set to a colour. Direct3D asks the
    /// texture to be in the render-target state, so the picture is found in
    /// COLOR_ATTACHMENT_OPTIMAL: it is moved to the layout a clear takes, cleared
    /// (vkCmdClearColorImage), and moved back. The colour is given as Direct3D gives it,
    /// floats in linear light: for an integer format the floats' whole parts, and where the
    /// view and the picture differ in the sRGB curve the colour is put through it here, so
    /// the bytes written are the ones the view's format means. Rectangles are not yet written.
    pub(crate) fn clear_render_target(&self, view: D3D12_CPU_DESCRIPTOR_HANDLE, colour: &[f32; 4], rects: &[RECT]) {
        let Some((resource, desc)) = crate::descriptors::target(view, crate::descriptors::RTV) else {
            return eprintln!("facade: ClearRenderTargetView of a handle that holds no render-target view: nothing is cleared");
        };
        let Some(texture) = resource.texture() else { return };
        if !rects.is_empty() {
            return owed!("ID3D12GraphicsCommandList::ClearRenderTargetView of rectangles");
        }
        let Some((format, range)) = render_target_range(texture, desc.as_ref()) else {
            return owed!("ID3D12GraphicsCommandList::ClearRenderTargetView of a view of a part of a volume's depth, or of a kind not written");
        };
        let (Some(view_format), Some(picture)) = (crate::formats::info(format), crate::formats::info(texture.desc().Format)) else { return };
        // The picture's own Vulkan format decides how the card reads the colour; the view's says what was meant.
        let stored_srgb = matches!(texture.format(), raw::Format::R8G8B8A8_SRGB | raw::Format::B8G8R8A8_SRGB);
        let _ = picture;
        let mut c = *colour;
        if view_format.srgb != stored_srgb {
            for x in &mut c[..3] {
                *x = if view_format.srgb { crate::formats::linear_to_srgb(x.clamp(0.0, 1.0)) } else { crate::formats::srgb_to_linear(x.clamp(0.0, 1.0)) };
            }
        }
        // A8_UNORM kept as R8_UNORM (a card without A8_UNORM_KHR): its one byte is the alpha.
        if format.0 == 65 && texture.format() == raw::Format::R8_UNORM {
            c[0] = c[3];
        }
        let value = match view_format.numbers {
            Numbers::Uint => raw::ClearColorValue { uint32: c.map(|x| x as u32) },
            Numbers::Sint => raw::ClearColorValue { int32: c.map(|x| x as i32) },
            _ => raw::ClearColorValue { float32: c },
        };
        let (target, clear) = (raw::ImageLayout::COLOR_ATTACHMENT_OPTIMAL, raw::ImageLayout::TRANSFER_DST_OPTIMAL);
        self.record(|card, cb| unsafe {
            barriers(card, cb, false, &[moved(texture.image(), range, target, clear)]);
            card.device.cmd_clear_color_image(cb, texture.image(), clear, &value, &[range]);
            barriers(card, cb, false, &[moved(texture.image(), range, clear, target)]);
        });
    }

    /// ClearDepthStencilView: the view's level and layers set to a depth, a stencil, or both.
    /// Direct3D asks the texture to be in the depth-write state, so the picture is found in
    /// DEPTH_STENCIL_ATTACHMENT_OPTIMAL: moved to the layout a clear takes, cleared
    /// (vkCmdClearDepthStencilImage) and moved back. Rectangles are not yet written.
    pub(crate) fn clear_depth_stencil(&self, view: D3D12_CPU_DESCRIPTOR_HANDLE, flags: D3D12_CLEAR_FLAGS, depth: f32, stencil: u8, rects: &[RECT]) {
        let Some((resource, desc)) = crate::descriptors::target(view, crate::descriptors::DSV) else {
            return eprintln!("facade: ClearDepthStencilView of a handle that holds no depth-stencil view: nothing is cleared");
        };
        let Some(texture) = resource.texture() else { return };
        if !rects.is_empty() {
            return owed!("ID3D12GraphicsCommandList::ClearDepthStencilView of rectangles");
        }
        let Some(mut range) = depth_stencil_range(texture, desc.as_ref()) else {
            return owed!("ID3D12GraphicsCommandList::ClearDepthStencilView of a view of a kind not written");
        };
        let mut planes = raw::ImageAspectFlags::empty();
        if flags.0 & D3D12_CLEAR_FLAG_DEPTH.0 != 0 {
            planes |= raw::ImageAspectFlags::DEPTH;
        }
        if flags.0 & D3D12_CLEAR_FLAG_STENCIL.0 != 0 {
            planes |= raw::ImageAspectFlags::STENCIL;
        }
        let planes = planes & texture.aspects();
        if planes.is_empty() || texture.aspects() == raw::ImageAspectFlags::COLOR {
            return;
        }
        // Both planes move (they share one layout); the planes asked are cleared.
        let both = range;
        range.aspect_mask = planes;
        let (target, clear) = (raw::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL, raw::ImageLayout::TRANSFER_DST_OPTIMAL);
        self.record(|card, cb| unsafe {
            barriers(card, cb, false, &[moved(texture.image(), both, target, clear)]);
            card.device.cmd_clear_depth_stencil_image(cb, texture.image(), clear, &raw::ClearDepthStencilValue { depth, stencil: stencil as u32 }, &[range]);
            barriers(card, cb, false, &[moved(texture.image(), both, clear, target)]);
        });
    }
}

impl Drop for List {
    fn drop(&mut self) {
        // A list dropped while open no longer records with its allocator; its command buffer
        // stays the allocator's.
        let r = self.state.get_mut().unwrap_or_else(|e| e.into_inner());
        if let (true, Some(a)) = (r.open, r.allocator.take()) {
            if let Ok(p) = pool_of(&a) {
                locked(&p.pool).recording -= 1;
            }
        }
    }
}

/// The subresources a Direct3D index names, as a Vulkan range: all of them for all ones,
/// else one level of one layer of one plane. None for an index the texture has not.
fn subresources(texture: &crate::card::Texture, index: u32) -> Option<raw::ImageSubresourceRange> {
    if index == D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES {
        return Some(raw::ImageSubresourceRange { aspect_mask: texture.aspects(), base_mip_level: 0, level_count: raw::REMAINING_MIP_LEVELS, base_array_layer: 0, layer_count: raw::REMAINING_ARRAY_LAYERS });
    }
    let (level, layer, plane) = crate::formats::subresource(texture.desc(), index)?;
    Some(raw::ImageSubresourceRange { aspect_mask: texture.plane(plane)?, base_mip_level: level, level_count: 1, base_array_layer: layer, layer_count: 1 })
}

/// A range with all the picture's planes: a layout is the whole picture's, depth and stencil together.
fn whole_planes(texture: &crate::card::Texture, range: Option<raw::ImageSubresourceRange>) -> Option<raw::ImageSubresourceRange> {
    range.map(|r| raw::ImageSubresourceRange { aspect_mask: texture.aspects(), ..r })
}

/// What a render-target view covers: its format, and the level and layers as a Vulkan range.
/// With no description: the texture's own format, level 0, every layer. None for a view of
/// some of a volume's depth slices only (Vulkan clears a volume's level whole) and for a
/// buffer's view.
fn render_target_range(texture: &crate::card::Texture, desc: Option<&D3D12_RENDER_TARGET_VIEW_DESC>) -> Option<(crate::Win32::Graphics::Dxgi::Common::DXGI_FORMAT, raw::ImageSubresourceRange)> {
    let (levels, layers) = texture.counts();
    let range = |level: u32, first: u32, count: u32| (level < levels && first < layers).then(|| raw::ImageSubresourceRange { aspect_mask: raw::ImageAspectFlags::COLOR, base_mip_level: level, level_count: 1, base_array_layer: first, layer_count: count.min(layers - first) });
    let Some(d) = desc else { return Some((texture.desc().Format, range(0, 0, layers)?)) };
    let format = if d.Format.0 == 0 { texture.desc().Format } else { d.Format };
    let a = &d.Anonymous;
    // The view's dimension by Direct3D's numbers: 2 and 3 one-dimensional (and its array), 4
    // and 5 two-dimensional, 6 and 7 multisampled, 8 a volume.
    let r = unsafe {
        match d.ViewDimension.0 {
            2 => range(a.Texture1D.MipSlice, 0, 1),
            3 => range(a.Texture1DArray.MipSlice, a.Texture1DArray.FirstArraySlice, a.Texture1DArray.ArraySize),
            4 if a.Texture2D.PlaneSlice == 0 => range(a.Texture2D.MipSlice, 0, 1),
            5 if a.Texture2DArray.PlaneSlice == 0 => range(a.Texture2DArray.MipSlice, a.Texture2DArray.FirstArraySlice, a.Texture2DArray.ArraySize),
            6 => range(0, 0, 1),
            7 => range(0, a.Texture2DMSArray.FirstArraySlice, a.Texture2DMSArray.ArraySize),
            8 if a.Texture3D.FirstWSlice == 0 && a.Texture3D.WSize >= texture.extent(a.Texture3D.MipSlice).depth => range(a.Texture3D.MipSlice, 0, 1),
            _ => None,
        }
    }?;
    Some((format, r))
}

/// What a depth-stencil view covers, as a Vulkan range of both planes. With no description:
/// level 0, every layer.
fn depth_stencil_range(texture: &crate::card::Texture, desc: Option<&D3D12_DEPTH_STENCIL_VIEW_DESC>) -> Option<raw::ImageSubresourceRange> {
    let (levels, layers) = texture.counts();
    let range = |level: u32, first: u32, count: u32| (level < levels && first < layers).then(|| raw::ImageSubresourceRange { aspect_mask: texture.aspects(), base_mip_level: level, level_count: 1, base_array_layer: first, layer_count: count.min(layers - first) });
    let Some(d) = desc else { return range(0, 0, layers) };
    let a = &d.Anonymous;
    // Direct3D's numbers: 1 and 2 one-dimensional (and its array), 3 and 4 two-dimensional, 5 and 6 multisampled.
    unsafe {
        match d.ViewDimension.0 {
            1 => range(a.Texture1D.MipSlice, 0, 1),
            2 => range(a.Texture1DArray.MipSlice, a.Texture1DArray.FirstArraySlice, a.Texture1DArray.ArraySize),
            3 => range(a.Texture2D.MipSlice, 0, 1),
            4 => range(a.Texture2DArray.MipSlice, a.Texture2DArray.FirstArraySlice, a.Texture2DArray.ArraySize),
            5 => range(0, 0, 1),
            6 => range(0, a.Texture2DMSArray.FirstArraySlice, a.Texture2DMSArray.ArraySize),
            _ => None,
        }
    }
}
