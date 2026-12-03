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
mod sync;

/// `ONYX_BARRIERS_FULL=1` (`sync::full`).
pub(crate) fn barriers_full() -> bool {
    sync::full()
}
pub(crate) use draw::Draw;

/// Queue Waits given to the card (a timeline wait on the next submissions), not held on a
/// processor thread until the other queue's work was done.
pub(crate) static WAITS_ON_CARD: AtomicU64 = AtomicU64::new(0);

/// Resources' and heaps' card objects dropped only once the card was past work given before
/// their release (`Engine::after_card`).
pub(crate) static RELEASED_AFTER_CARD: AtomicU64 = AtomicU64::new(0);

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
    crate::census::hit(&crate::census::FULL_BARRIERS);
    crate::census::add(&crate::census::MOVES, images.len() as u64);
    crate::census::barrier(raw::PipelineStageFlags::ALL_COMMANDS, raw::PipelineStageFlags::ALL_COMMANDS);
    let all = [raw::MemoryBarrier::default().src_access_mask(ANY_ACCESS).dst_access_mask(ANY_ACCESS)];
    unsafe { card.device.cmd_pipeline_barrier(cb, raw::PipelineStageFlags::ALL_COMMANDS, raw::PipelineStageFlags::ALL_COMMANDS, raw::DependencyFlags::empty(), if memory { &all[..] } else { &[] }, &[], images) };
}

/// A target's move into the layout a clear takes (`move.new_layout` TRANSFER_DST_OPTIMAL) or
/// back, ordered against the target's own work only: Direct3D clears a render target in its
/// render-target scope and a depth-stencil view in its depth-stencil scope (the caller's
/// barriers bring the picture's earlier uses there, and take its later ones from there), and
/// Vulkan chains the two barriers through those stages. (A barrier over every stage here
/// stopped the whole card twice per clear.)
unsafe fn around_clear(card: &vk::Card, cb: raw::CommandBuffer, r#move: raw::ImageMemoryBarrier, depth: bool) {
    use raw::{AccessFlags as A, PipelineStageFlags as S};
    let (stages, accesses) = if depth {
        (S::EARLY_FRAGMENT_TESTS | S::LATE_FRAGMENT_TESTS, A::DEPTH_STENCIL_ATTACHMENT_READ | A::DEPTH_STENCIL_ATTACHMENT_WRITE)
    } else {
        (S::COLOR_ATTACHMENT_OUTPUT, A::COLOR_ATTACHMENT_READ | A::COLOR_ATTACHMENT_WRITE)
    };
    let into = r#move.new_layout == raw::ImageLayout::TRANSFER_DST_OPTIMAL;
    let (src, dst, sa, da) = if into { (stages, S::TRANSFER, accesses, A::TRANSFER_WRITE) } else { (S::TRANSFER, stages, A::TRANSFER_WRITE, accesses) };
    crate::census::hit(&crate::census::NARROW_BARRIERS);
    crate::census::hit(&crate::census::MOVES);
    unsafe { card.device.cmd_pipeline_barrier(cb, src, dst, raw::DependencyFlags::empty(), &[], &[], &[r#move.src_access_mask(sa).dst_access_mask(da)]) };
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
    /// The tickets of the ExecuteCommandLists calls that are then done.
    tickets: Vec<u64>,
    /// Its place in the order fences are waited for (`Engine::send_done`).
    seq: u64,
    /// When it was given to the card, and how many command buffers it holds.
    at: std::time::Instant,
    lists: usize,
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
    /// Fences sent to the waiter, in order.
    sent: AtomicU64,
    /// What goes once the card has done every ExecuteCommandLists up to a ticket: (the ticket,
    /// what to drop).
    deferred: Mutex<std::collections::VecDeque<(u64, Box<dyn Send>)>>,
}

/// Called before every submission (`crate::onyx::before_submission`), each with its submission
/// under `STEP`. A list leaked once a hook is added: hooks are few and live for the run.
static HOOKS: std::sync::RwLock<&'static [fn()]> = std::sync::RwLock::new(&[]);
static STEP: Mutex<()> = Mutex::new(());

pub(crate) fn before_submission(f: fn()) {
    let mut h = HOOKS.write().unwrap_or_else(|e| e.into_inner());
    if h.contains(&f) {
        return;
    }
    let mut v = h.to_vec();
    v.push(f);
    *h = Box::leak(v.into_boxed_slice());
}

/// The engine over the process's card, started at the first ask.
pub(crate) fn engine() -> Result<&'static Engine> {
    static E: OnceLock<std::result::Result<Engine, String>> = OnceLock::new();
    E.get_or_init(|| {
        let card = crate::card::shared()?;
        let pool = unsafe { card.device.create_command_pool(&raw::CommandPoolCreateInfo::default().queue_family_index(card.family).flags(raw::CommandPoolCreateFlags::TRANSIENT), None) }.map_err(|e| format!("vk: a command pool: {e:?}"))?;
        vk::census::made(vk::census::Kind::CommandPool, 1);
        let (tx, rx) = channel();
        std::thread::Builder::new().name("facade: the card's fences".into()).spawn(move || waiter(rx)).map_err(|e| format!("no thread to wait for the card: {e}"))?;
        Ok(Engine { card, firsts: Mutex::new(Vec::new()), first_made: AtomicU64::new(0), first_done: Mutex::new(0), first_reached: Condvar::new(), scratch: Mutex::new(pool), done: Mutex::new(tx), removed: Mutex::new(None), tickets: AtomicU64::new(0), running: Mutex::new(Default::default()), ran: Condvar::new(), sent: AtomicU64::new(0), deferred: Mutex::new(Default::default()) })
    })
    .as_ref()
    .map_err(|e| Error::new(E_FAIL, e))
}

/// The thread that waits for the card: each Vulkan fence in the order it was submitted, and
/// then what was to follow it.
fn waiter(rx: Receiver<Done>) {
    let Ok(e) = engine() else { return };
    // How long each submission ran on the card: from when it was given (or the one before it
    // was done, if later) to its fence; the longest of each five seconds said, and any of a
    // second or more (the kernel resets a queue whose one submission runs past its timeout).
    let mut last_done = std::time::Instant::now();
    let (mut longest, mut longest_lists, mut since) = (std::time::Duration::ZERO, 0usize, std::time::Instant::now());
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
        host::timeline::mark("card:done", d.seq, d.lists as u64);
        let now = std::time::Instant::now();
        let ran = now.duration_since(d.at.max(last_done));
        last_done = now;
        if ran > longest {
            (longest, longest_lists) = (ran, d.lists);
        }
        if ran >= std::time::Duration::from_secs(1) {
            eprintln!("facade: a submission of {} command buffers ran {:.0} ms on the card", d.lists, ran.as_secs_f64() * 1000.0);
        }
        if since.elapsed() >= std::time::Duration::from_secs(5) {
            if longest >= std::time::Duration::from_millis(100) {
                eprintln!("facade: the longest submission of the last {:.0} s ran {:.0} ms on the card ({longest_lists} command buffers)", since.elapsed().as_secs_f64(), longest.as_secs_f64() * 1000.0);
            }
            (longest, since) = (std::time::Duration::ZERO, std::time::Instant::now());
        }
        unsafe { e.card.device.destroy_fence(d.fence, None) };
        vk::census::gone(vk::census::Kind::Fence, 1);
        if !d.scratch.is_empty() {
            let pool = locked(&e.scratch);
            unsafe { e.card.device.free_command_buffers(*pool, &d.scratch) };
            vk::census::gone(vk::census::Kind::CommandBuffer, d.scratch.len() as u64);
        }
        if d.first != 0 {
            *locked(&e.first_done) = d.first;
            e.first_reached.notify_all();
        }
        for (fence, value) in d.signals {
            fence.fence().signal(value);
        }
        if !d.tickets.is_empty() {
            let mut running = locked(&e.running);
            for t in &d.tickets {
                running.remove(t);
            }
            drop(running);
            e.ran.notify_all();
        }
        e.release_passed();
    }
}

impl Engine {
    /// `d` to the waiter, numbered in the order it is sent (the order it is waited for).
    fn send_done(&self, mut d: Done) {
        let tx = locked(&self.done);
        d.seq = self.sent.fetch_add(1, Ordering::AcqRel) + 1;
        host::timeline::mark("card:sent", d.seq, d.lists as u64);
        let _ = tx.send(d);
    }

    /// `what` dropped once the card has done every ExecuteCommandLists made so far (those a
    /// queue holds behind a Wait too): at once when it has. What a resource or heap holds on the card (its buffer, picture and memory) goes
    /// this way: a resource let go while work given to the card may still read it (a list
    /// submitted before its owner's fence was waited for) is kept until that work is done, as
    /// Windows keeps an allocation until the last command buffer naming it has run; its
    /// address could otherwise be taken by a new resource that the work then reads (the
    /// card's fault in a picture made two seconds before: run q-bis1).
    pub(crate) fn after_card(&self, what: Box<dyn Send>) {
        // Every ExecuteCommandLists made so far, those a queue still holds behind a Wait too.
        let at = self.tickets.load(Ordering::Acquire);
        if self.before_all_running() > at || locked(&self.removed).is_some() {
            return drop(what);
        }
        locked(&self.deferred).push_back((at, what));
        // The last of them may have been done before the push: looked at again.
        self.release_passed();
    }

    /// The lowest ticket the card has not yet done (u64::MAX: none).
    fn before_all_running(&self) -> u64 {
        locked(&self.running).iter().copied().min().unwrap_or(u64::MAX)
    }

    /// What waited for tickets the card has now done, dropped.
    fn release_passed(&self) {
        let low = self.before_all_running();
        let gone: Vec<Box<dyn Send>> = {
            let mut q = locked(&self.deferred);
            let mut out = Vec::new();
            while q.front().is_some_and(|(at, _)| *at < low) {
                out.push(q.pop_front().unwrap().1);
            }
            out
        };
        if gone.is_empty() {
            return;
        }
        RELEASED_AFTER_CARD.fetch_add(gone.len() as u64, Ordering::Relaxed);
        // Dropped on a thread of their own: a picture's drop may wait for its first move's
        // fence, which the waiter (this caller, often) is the one to see.
        static RELEASER: OnceLock<Mutex<Sender<Vec<Box<dyn Send>>>>> = OnceLock::new();
        let tx = RELEASER.get_or_init(|| {
            let (tx, rx) = channel::<Vec<Box<dyn Send>>>();
            let _ = std::thread::Builder::new().name("facade: releases".into()).spawn(move || rx.into_iter().for_each(drop));
            Mutex::new(tx)
        });
        let _ = locked(tx).send(gone);
    }

    /// The card stopped taking work (`lost`), for a caller outside this module.
    pub(crate) fn lost_now(&self, why: String) {
        self.lost(why)
    }

    /// The card stopped taking work: said once, and kept as the device's removal reason.
    fn lost(&self, why: String) {
        let mut r = locked(&self.removed);
        if r.is_none() {
            // The card's own word on its loss, where it can give one (VK_EXT_device_fault).
            let fault = self.card.fault();
            let why = match &fault {
                Some((f, at)) => format!("{why}; the card says: {f}{}", at.iter().flat_map(|a| vk::bindings::readings(*a)).map(|(how, a)| format!("; of our buffers, read {how}: {}", crate::card::holder_of(a | if a >> 47 & 1 == 1 { 0xffff << 48 } else { 0 }))).collect::<String>()),
                None => format!("{why}; the card says nothing of why (no VK_EXT_device_fault)"),
            };
            eprintln!("facade: at run ms {}, the card takes no more work: {why}", crate::views::run_ms());
            eprintln!("facade: at the loss, {}", crate::descriptors::stale_said());
            if crate::views::slot_log_on() {
                for line in crate::descriptors::census(fault.as_ref().map_or(&[][..], |f| &f.1[..])) {
                    eprintln!("facade: at the loss, {line}");
                }
            }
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
        self.submit_any(lists, wait, signal, &[], &[], fence)
    }

    /// `submit` that also waits for timeline semaphores at their values (a present's copy behind
    /// the queue's waits on the card).
    pub(crate) fn submit_after(&self, lists: &[raw::CommandBuffer], wait: &[(raw::Semaphore, raw::PipelineStageFlags)], signal: &[raw::Semaphore], after: &[(raw::Semaphore, u64)], fence: raw::Fence) {
        self.submit_any(lists, wait, signal, after, &[], fence)
    }

    /// `submit` waiting for timeline semaphores at their values (every stage) and raising
    /// others to theirs (a queue's Waits and Signals on fences, `Fence::card_wait`).
    pub(crate) fn submit_timeline(&self, lists: &[raw::CommandBuffer], waits: &[(raw::Semaphore, u64)], signals: &[(raw::Semaphore, u64)], fence: raw::Fence) {
        self.submit_any(lists, &[], &[], waits, signals, fence)
    }

    /// `submit` (binary semaphores), `submit_timeline` (timeline ones), or both kinds in one batch.
    fn submit_any(&self, lists: &[raw::CommandBuffer], wait: &[(raw::Semaphore, raw::PipelineStageFlags)], signal: &[raw::Semaphore], tw: &[(raw::Semaphore, u64)], ts: &[(raw::Semaphore, u64)], fence: raw::Fence) {
        // The hooks (`before_submission`) and this submission as one step.
        let hooks = *HOOKS.read().unwrap_or_else(|e| e.into_inner());
        let _step = (!hooks.is_empty()).then(|| locked(&STEP));
        for f in hooks {
            f();
        }
        // Slot writes made before this submission and held for the card's address map are in
        // the sets first (`crate::views::flush_held`): the work may read them.
        host::timeline::mark("flush<", lists.len() as u64, 0);
        crate::views::flush_held(false);
        host::timeline::mark("flush>", lists.len() as u64, 0);
        crate::passdump::submitted(lists);
        crate::crumbs::submitted(lists);
        let timeline = !tw.is_empty() || !ts.is_empty();
        let mut firsts = locked(&self.firsts);
        if firsts.is_empty() {
            drop(firsts);
            let r = if timeline && (!wait.is_empty() || !signal.is_empty()) {
                self.card.submit_both(lists, wait, signal, tw, ts, fence)
            } else if timeline {
                self.card.submit_timeline(lists, tw, ts, fence)
            } else {
                self.card.submit(lists, wait, signal, fence)
            };
            if let Err(e) = r {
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
            vk::census::made(vk::census::Kind::CommandBuffer, 1);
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
            Ok(f) => {
                vk::census::made(vk::census::Kind::Fence, 1);
                f
            }
            Err(e) => return self.lost(format!("vk: a fence: {e:?}")),
        };
        // Two submissions with nothing between them (the queue is held): the first moves with
        // their fence, then the caller's lists with the caller's.
        let (mut semaphores, mut stages): (Vec<_>, Vec<_>) = wait.iter().copied().unzip();
        let mut signals = signal.to_vec();
        let (mut wait_values, mut signal_values) = (Vec::new(), Vec::new());
        for &(t, v) in tw {
            semaphores.push(t);
            stages.push(raw::PipelineStageFlags::ALL_COMMANDS);
            wait_values.push(v);
        }
        for &(t, v) in ts {
            signals.push(t);
            signal_values.push(v);
        }
        let nothing = lists.is_empty() && semaphores.is_empty() && signals.is_empty();
        let r = {
            let _queue = self.card.queue_lock();
            unsafe { d.queue_submit(self.card.queue, &[raw::SubmitInfo::default().command_buffers(&[cb])], own) }.and_then(|()| {
                if nothing && fence == raw::Fence::null() {
                    Ok(())
                } else if nothing {
                    unsafe { d.queue_submit(self.card.queue, &[], fence) }
                } else {
                    let mut values = raw::TimelineSemaphoreSubmitInfo::default().wait_semaphore_values(&wait_values).signal_semaphore_values(&signal_values);
                    let mut batch = raw::SubmitInfo::default().command_buffers(lists).wait_semaphores(&semaphores).wait_dst_stage_mask(&stages).signal_semaphores(&signals);
                    if timeline {
                        batch = batch.push_next(&mut values);
                    }
                    unsafe { d.queue_submit(self.card.queue, &[batch], fence) }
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
        let _ = self.send_done(Done { fence: own, signals: Vec::new(), scratch: vec![cb], first: number, tickets: Vec::new(), seq: 0, at: std::time::Instant::now(), lists: 1 });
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
    /// The highest value a signal already given to the card (or made here) brings the fence to:
    /// a queue's Wait for a value up to it is the card's own wait on the timeline (`Timeline`).
    promised: u64,
    /// The fence was set lower than a value it had or was promised (Direct3D allows it; a
    /// timeline only rises): from then on its waits are the processor's.
    fell: bool,
}

/// A fence's card side: a timeline semaphore that queues' signals raise on the card and that
/// their waits wait for there, so a queue's Wait for another queue's Signal holds the card's
/// work, not a thread of the processor until the card has finished the other queue's work.
struct Timeline {
    card: Arc<vk::Card>,
    semaphore: raw::Semaphore,
}

impl Drop for Timeline {
    fn drop(&mut self) {
        // A raise of it still held behind slot writes is made first (`signal_now`).
        crate::views::flush_held(true);
        // Destroyed once the card is past what was given it before (a wait may still name it).
        struct Gone(Arc<vk::Card>, raw::Semaphore);
        impl Drop for Gone {
            fn drop(&mut self) {
                unsafe { self.0.destroy_semaphore(self.1) };
            }
        }
        let gone = Gone(self.card.clone(), self.semaphore);
        match engine() {
            Ok(e) => e.after_card(Box::new(gone)),
            Err(_) => drop(gone),
        }
    }
}

/// A Direct3D fence: a number, events set when it reaches a value, and threads waiting for one;
/// on the card, its timeline (`Timeline`; none where the card has no timeline semaphores).
#[derive(Default)]
pub(crate) struct Fence {
    state: Mutex<FenceState>,
    reached: Condvar,
    timeline: Option<Timeline>,
}

impl Fence {
    pub(crate) fn new(value: u64) -> Fence {
        let timeline = crate::card::shared().ok().and_then(|card| card.timeline(value).ok().map(|semaphore| Timeline { card, semaphore }));
        Fence { state: Mutex::new(FenceState { value, events: Vec::new(), promised: value, fell: false }), reached: Condvar::new(), timeline }
    }

    /// GetCompletedValue: the value last signalled.
    pub(crate) fn completed(&self) -> u64 {
        locked(&self.state).value
    }

    /// The fence gets `value` (Direct3D takes any, a lower one too): the events waiting for
    /// a value it now has are set, and the waiting threads look again. (The card's side of a
    /// queue's signal is raised by the card; this is its processor side.)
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

    /// ID3D12Fence::Signal: the fence gets `value` from the processor, on the card's side too.
    /// Work on the card waiting for the value may read slots written before the signal: while
    /// slot writes are held for the card's address map (`crate::views::signal_after_held`), the
    /// card's side is raised once they are in the sets, by the thread that makes them, and the
    /// caller does not wait for them. The processor's side has the value at once.
    pub(crate) fn signal_now(&self, value: u64) {
        host::timeline::mark("f:cpu", self as *const Fence as u64, value);
        {
            let mut s = locked(&self.state);
            match &self.timeline {
                Some(t) if !s.fell && value > s.promised => {
                    if !crate::views::signal_after_held(t.semaphore, value) && t.card.signal_timeline(t.semaphore, value).is_err() {
                        s.fell = true;
                    }
                    s.promised = value;
                }
                // At or below a value already promised: the card's side stays (it rises to the
                // promise); below the value it has, the fence falls.
                _ => {
                    if value < s.value || value < s.promised {
                        s.fell = true;
                    }
                }
            }
        }
        self.signal(value);
    }

    /// A queue's Signal to `value`, about to be given to the card: the semaphore value its
    /// submission raises the fence's timeline to (None: the processor's side alone, as for a
    /// fence that fell, or a value at or below one already promised: a timeline only rises).
    /// The promise is made once the submission is on the card's queue (`promised`): a wait
    /// given to the card before its signal would hold that queue, the signal's too.
    fn to_signal(&self, value: u64) -> Option<(raw::Semaphore, u64)> {
        let t = self.timeline.as_ref()?;
        let mut s = locked(&self.state);
        if s.fell || value <= s.promised {
            if value < s.promised {
                s.fell = true;
            }
            return None;
        }
        Some((t.semaphore, value))
    }

    /// A signal to `value` is on the card's queue: waits up to it may be the card's.
    fn promised(&self, value: u64) {
        let mut s = locked(&self.state);
        s.promised = s.promised.max(value);
        drop(s);
        self.reached.notify_all();
    }

    /// A queue's Wait for `value`: None when the fence has it, else the card's wait to give the
    /// queue's next submissions: once a signal that brings it there has been given to the card
    /// (or made here), its timeline at `value`. A fence with no timeline, or one that fell, is
    /// waited for here until it has the value, and needs nothing more (None). Looked at ten
    /// times a second for `stop`.
    fn card_wait(&self, value: u64, stop: &AtomicBool) -> Option<(raw::Semaphore, u64)> {
        let mut s = locked(&self.state);
        loop {
            if s.value >= value || stop.load(Ordering::Relaxed) {
                return None;
            }
            if let Some(t) = &self.timeline {
                if !s.fell && s.promised >= value {
                    return Some((t.semaphore, value));
                }
            }
            s = self.reached.wait_timeout(s, std::time::Duration::from_millis(100)).unwrap_or_else(|e| e.into_inner()).0;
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
    /// A present (`Queue::call_shown`): given the card's waits the queue carries.
    Shown(Box<dyn FnOnce(&[(raw::Semaphore, u64)]) + Send>),
}

/// What one submission takes of a queue's calls (`batch`).
#[derive(Default)]
struct Batch {
    lists: Vec<raw::CommandBuffer>,
    tickets: Vec<u64>,
    signals: Vec<(ID3D12Fence, u64)>,
}

/// The calls already sent from `first` on that one submission can take: the lists of every
/// ExecuteCommandLists in a row, then the Signals after them (each fence gets its value when
/// all the card was given before it is done, as a Signal of its own would give it); the first
/// call it cannot take is given back (a Wait, a call, or lists after a Signal, which must not
/// hold that Signal back). Each submission costs the kernel a look at every buffer the card may
/// touch (thousands here), and each fence a wake of the thread that waits for the card: a
/// game frame's tens of list parts and signals were as many submissions.
fn batch(first: Op, mut more: impl FnMut() -> Option<Op>) -> (Batch, Option<Op>) {
    let mut b = Batch::default();
    let mut op = Some(first);
    while let Some(o) = op.take() {
        match o {
            Op::Run(lists, ticket) if b.signals.is_empty() => {
                b.lists.extend(lists);
                b.tickets.push(ticket);
            }
            Op::Signal(fence, value) => b.signals.push((fence, value)),
            other => return (b, Some(other)),
        }
        op = more();
    }
    (b, None)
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
                let mut next: Option<Op> = None;
                // The card's waits this queue's submissions carry: each until its fence has the
                // value (every later submission of the queue waits, as Direct3D's Wait holds
                // all the queue's later work).
                let mut waits: Vec<(ID3D12Fence, raw::Semaphore, u64)> = Vec::new();
                while let Some(op) = next.take().or_else(|| rx.recv().ok()) {
                    waits.retain(|(f, _, v)| f.fence().completed() < *v);
                    match op {
                        Op::Run(..) | Op::Signal(..) => {
                            let (batch, after) = batch(op, || rx.try_recv().ok());
                            next = after;
                            let on_card: Vec<(raw::Semaphore, u64)> = waits.iter().map(|w| (w.1, w.2)).collect();
                            let raised: Vec<(raw::Semaphore, u64)> = batch.signals.iter().filter_map(|(f, v)| f.fence().to_signal(*v)).collect();
                            // One submission with a fence of its own, so its tickets are known
                            // done (`Allocator::reset`) and its fences get their values after it.
                            match unsafe { e.card.device.create_fence(&raw::FenceCreateInfo::default(), None) } {
                                Ok(f) => {
                                    host::timeline::mark("fq:submit<", batch.lists.len() as u64, on_card.len() as u64);
                                    vk::census::made(vk::census::Kind::Fence, 1);
                                    e.submit_timeline(&batch.lists, &on_card, &raised, f);
                                    host::timeline::mark("fq:submit>", batch.lists.len() as u64, batch.signals.len() as u64);
                                    for (fence, value) in &batch.signals {
                                        fence.fence().promised(*value);
                                    }
                                    let lists = batch.lists.len();
                                    let _ = e.send_done(Done { fence: f, signals: batch.signals, scratch: Vec::new(), first: 0, tickets: batch.tickets, seq: 0, at: std::time::Instant::now(), lists });
                                }
                                Err(err) => e.lost(format!("vk: a fence: {err:?}")),
                            }
                        }
                        Op::Wait(fence, value) => {
                            host::timeline::mark("fq:wait<", fence.fence() as *const Fence as u64, value);
                            let w = fence.fence().card_wait(value, &stopping);
                            host::timeline::mark("fq:wait>", fence.fence() as *const Fence as u64, w.is_some() as u64);
                            if let Some((semaphore, v)) = w {
                                WAITS_ON_CARD.fetch_add(1, Ordering::Relaxed);
                                waits.push((fence, semaphore, v));
                            }
                        }
                        // A call runs on the processor in the queue's order: after the card's
                        // waits before it are met, as it was after a processor wait.
                        Op::Call(f) => {
                            host::timeline::mark("fq:call<", waits.len() as u64, 0);
                            for (fence, _, v) in waits.drain(..) {
                                fence.fence().wait(v, &stopping);
                            }
                            f();
                            host::timeline::mark("fq:call>", 0, 0);
                        }
                        // A present, in the queue's order: after the card's waits before it are
                        // met, on this thread (its copy cannot carry them to the card: the
                        // driver's present may wait for the copy while it holds the card's
                        // queue, and what the copy waited for could then never be submitted).
                        Op::Shown(f) => {
                            host::timeline::mark("fq:call<", waits.len() as u64, 1);
                            for (fence, _, v) in waits.drain(..) {
                                fence.fence().wait(v, &stopping);
                            }
                            host::timeline::mark("fq:drained", 0, 1);
                            let on_card: Vec<(raw::Semaphore, u64)> = Vec::new();
                            f(&on_card);
                            host::timeline::mark("fq:call>", 0, 1);
                        }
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
            if r.prologue != raw::CommandBuffer::null() {
                buffers.push(r.prologue);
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

    /// A present: `f` run on the queue's thread after its earlier calls with the card's waits
    /// the queue carries then (what its own submission must wait for), and waited for: its answer.
    pub(crate) fn call_shown<R: Send + 'static>(&self, f: impl FnOnce(&[(raw::Semaphore, u64)]) -> R + Send + 'static) -> Option<R> {
        let (tx, rx) = channel();
        self.send(Op::Shown(Box::new(move |waits| {
            let _ = tx.send(f(waits));
        })));
        rx.recv().ok()
    }

    /// A present not waited for: `f` run on the queue's thread after its earlier calls.
    pub(crate) fn later_shown(&self, f: impl FnOnce(&[(raw::Semaphore, u64)]) + Send + 'static) {
        self.send(Op::Shown(Box::new(f)));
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

/// An allocator's lists now recording, and (diag `ONYX_CARD_CENSUS`) its takes since its Reset.
#[derive(Default)]
struct Pool {
    /// Lists recording with it now.
    recording: u32,
    /// Diag: buffers taken with it since its last Reset, when one was last taken, when it was last
    /// Reset, and whether one was taken since.
    taken: u64,
    taken_at: Option<std::time::Instant>,
    reset_at: Option<std::time::Instant>,
    taken_since_reset: bool,
}

/// A command allocator: what frees the command buffers its lists recorded into (`epoch`; the
/// buffers are the lists', `Buffers`), and the memory its lists write the root's constants into
/// (`Upload`).
pub(crate) struct Allocator {
    card: Arc<vk::Card>,
    pool: Mutex<Pool>,
    /// Its Resets (and its end) so far: a command buffer recorded with it is free once this has
    /// moved past its value at the take (`Buffers`), the card being done with it by then.
    epoch: Arc<AtomicU64>,
    upload: Mutex<Upload>,
    /// The tickets of the ExecuteCommandLists calls that gave the card a command buffer of its
    /// pool since its last Reset (`Engine::ticket`).
    tickets: Arc<Mutex<Vec<u64>>>,
    /// The resources its lists name in what they record (targets, copies, resolves, clears,
    /// barriers, indirect arguments), by object: held until the allocator's Reset, when the card
    /// is done with them, so a resource let go after its list was recorded and before it ran
    /// keeps its picture or buffer (and the address they hold) for that run.
    held: Mutex<std::collections::HashMap<usize, ID3D12Resource>>,
}

/// Allocator resets (and allocators let go) while the card still ran lists recorded with them:
/// Direct3D's COMMAND_ALLOCATOR_SYNC error, which Vulkan forbids outright (a pool is never
/// reset or destroyed with a command buffer pending). Each such reset waits for the card.
static EARLY_RESETS: AtomicU64 = AtomicU64::new(0);

/// Memory the processor writes and the card reads, given out in order and all taken back at
/// the allocator's Reset: blocks of `CHUNK` bytes (or one as large as a bigger ask), each a
/// buffer mapped for its life. A block larger than `CHUNK` lives until the next Reset, and a
/// block of `CHUNK` until `IDLE` Resets in a row have not used it: an allocator keeps what its
/// lists use, not the most they ever used (the game's nine hundred allocators each kept a depth
/// copy's block of megabytes, until the card's memory for the processor's side ran out).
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
    /// Given out from since the last Reset.
    used: bool,
    /// Resets in a row it was not given out from.
    idle: u32,
    /// Made for an ask larger than `CHUNK`.
    large: bool,
}

/// Resets in a row after which a block of `CHUNK` no list used, or a command buffer no list
/// took, is let go.
const IDLE: u32 = 8;

/// A list's takes in a row after which a free command buffer of its own that it did not take is
/// let go (`Buffers`).
const IDLE_TAKES: u32 = 64;

/// Command buffers let go for having been free `IDLE_TAKES` takes of their list.
pub(crate) static BUFFERS_GIVEN_BACK: AtomicU64 = AtomicU64::new(0);

/// A list's command buffers: the pool of its own they come from, those taken and not yet free,
/// oldest first, each with what frees it (its allocator's `epoch` and the value it had at the
/// take), and those free, each with the list's takes in a row it was not taken.
///
/// Why a pool a list and not an allocator: the driver keeps with each command buffer, in card
/// memory, the largest command stream and upload block any recording into it needed (Mesa's
/// RADV frees neither at a reset: a stream starts at 80 KiB, an upload block at 16 KiB). Direct3D
/// frees a recording at its allocator's Reset, and this game Resets an allocator just before it
/// uses it again, some frames later (99 of its 103 Resets a frame came over 100 ms after the
/// allocator's last recording, run v-cen0), from a ring of 1,300 to 1,900 that its threads take in
/// turn. With the buffers an allocator's, each held the most any of its uses had needed: about
/// 30,000 buffers and 3.2 GB of the driver's card memory for some 440 recordings a frame (run
/// m-final2); let go after 8 idle Resets, they were made again at once (14 ms a frame, runs
/// m-nokeep, m-keep), as an allocator's uses differ (one list, or a list cut in dozens of parts).
/// A list takes one buffer a recording (and one for its prologue), every time, so its own buffers
/// are as many as its recordings not yet freed by their allocators' Resets, and a buffer comes
/// free for the list's next recording without being made again. A pool a list is also what
/// Vulkan's rule allows: a pool's buffers are recorded by one thread at a time, and Direct3D asks
/// the same of a list.
struct Buffers {
    pool: raw::CommandPool,
    held: std::collections::VecDeque<(raw::CommandBuffer, Arc<AtomicU64>, u64)>,
    free: Vec<(raw::CommandBuffer, u32)>,
}

/// `held`'s buffers whose allocator was Reset (or let go) since their take join `free`, and every
/// free one is one take more idle; those idle `IDLE_TAKES` takes come back apart (to be let go).
/// The last free one is the next taken: the most recently used.
fn freed<T>(held: &mut std::collections::VecDeque<(T, Arc<AtomicU64>, u64)>, free: &mut Vec<(T, u32)>) -> Vec<T> {
    let mut gone = Vec::new();
    for (b, idle) in std::mem::take(free) {
        if idle + 1 >= IDLE_TAKES {
            gone.push(b);
        } else {
            free.push((b, idle + 1));
        }
    }
    let mut kept = std::collections::VecDeque::with_capacity(held.len());
    for (b, epoch, at) in held.drain(..) {
        if epoch.load(Ordering::Acquire) != at {
            free.push((b, 0));
        } else {
            kept.push_back((b, epoch, at));
        }
    }
    *held = kept;
    gone
}

impl Buffers {
    fn new(card: &vk::Card) -> Result<Buffers> {
        // Each buffer is reset on its own when begun again (`take`).
        let info = raw::CommandPoolCreateInfo::default().queue_family_index(card.family).flags(raw::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        let pool = unsafe { card.device.create_command_pool(&info, None) }.map_err(|e| crate::card::failed(format!("vk: a command pool: {e:?}")))?;
        vk::census::made(vk::census::Kind::CommandPool, 1);
        Ok(Buffers { pool, held: Default::default(), free: Vec::new() })
    }

    /// A command buffer, begun (for simultaneous use: Direct3D runs a closed list as often as it
    /// is given, again before the card is done with it too), freed by `allocator`'s next Reset.
    fn take(&mut self, card: &vk::Card, allocator: &Allocator) -> Result<raw::CommandBuffer> {
        let d = &card.device;
        let gone = freed(&mut self.held, &mut self.free);
        if !gone.is_empty() {
            // Given back to the pool, and the pool's hold on them ended (Mesa's pools keep a
            // freed buffer, its streams with it, for reuse until trimmed).
            unsafe {
                d.free_command_buffers(self.pool, &gone);
                d.trim_command_pool(self.pool, raw::CommandPoolTrimFlags::empty());
            }
            vk::census::gone(vk::census::Kind::CommandBuffer, gone.len() as u64);
            BUFFERS_GIVEN_BACK.fetch_add(gone.len() as u64, Ordering::Relaxed);
        }
        let cb = match self.free.pop() {
            Some((cb, _)) => cb,
            None => {
                let cb = unsafe { d.allocate_command_buffers(&raw::CommandBufferAllocateInfo::default().command_pool(self.pool).level(raw::CommandBufferLevel::PRIMARY).command_buffer_count(1)) }.map_err(|e| crate::card::failed(format!("vk: a command buffer: {e:?}")))?[0];
                vk::census::made(vk::census::Kind::CommandBuffer, 1);
                crate::census::hit(&crate::census::MADE);
                cb
            }
        };
        if let Err(e) = unsafe { d.begin_command_buffer(cb, &raw::CommandBufferBeginInfo::default().flags(raw::CommandBufferUsageFlags::SIMULTANEOUS_USE)) } {
            self.free.push((cb, 0));
            return Err(crate::card::failed(format!("vk: begin: {e:?}")));
        }
        self.held.push_back((cb, allocator.epoch.clone(), allocator.epoch.load(Ordering::Acquire)));
        allocator.taken(self.held.len() + self.free.len());
        Ok(cb)
    }

    /// A list's prologue (`Recording::prologue`): a command buffer with the resets of `queries`,
    /// a range for each run of one pool's indices, recorded and ended.
    fn prologue(&mut self, card: &vk::Card, allocator: &Allocator, queries: &[(raw::QueryPool, u32)]) -> Result<raw::CommandBuffer> {
        let cb = self.take(card, allocator)?;
        let d = &card.device;
        let mut q = queries.to_vec();
        q.sort_by_key(|&(p, i)| (raw::Handle::as_raw(p), i));
        let mut k = 0;
        while k < q.len() {
            let (pool, first) = q[k];
            let mut n = 1;
            while k + (n as usize) < q.len() && q[k + n as usize] == (pool, first + n) {
                n += 1;
            }
            unsafe { d.cmd_reset_query_pool(cb, pool, first, n) };
            k += n as usize;
        }
        unsafe { d.end_command_buffer(cb) }.map_err(|e| crate::card::failed(format!("vk: end: {e:?}")))?;
        Ok(cb)
    }

    /// The pool and its buffers let go once the card is done with what was given it so far (a
    /// list let go may have been given to a queue just before).
    fn end(self, card: &Arc<vk::Card>) {
        struct Gone(Arc<vk::Card>, raw::CommandPool, u64);
        impl Drop for Gone {
            fn drop(&mut self) {
                unsafe { self.0.device.destroy_command_pool(self.1, None) };
                vk::census::gone(vk::census::Kind::CommandPool, 1);
                vk::census::gone(vk::census::Kind::CommandBuffer, self.2);
            }
        }
        let gone = Gone(card.clone(), self.pool, (self.held.len() + self.free.len()) as u64);
        match engine() {
            Ok(e) => e.after_card(Box::new(gone)),
            Err(_) => drop(gone),
        }
    }
}

unsafe impl Send for Chunk {}

const CHUNK: u64 = 1 << 20;
/// Command allocator resets.
pub(crate) static RESETS: AtomicU64 = AtomicU64::new(0);
/// Command allocators alive now.
pub(crate) static ALLOCATORS: AtomicU64 = AtomicU64::new(0);
/// The bytes of command allocators' upload blocks alive now.
pub(crate) static UPLOAD_CHUNKS: AtomicU64 = AtomicU64::new(0);
/// The line each piece of upload memory starts on (Vulkan's offsets of uniform buffers are on
/// at most 256 bytes' line).
const UPLOAD_LINE: u64 = 256;

impl Allocator {
    pub(crate) fn new() -> Result<Allocator> {
        let card = engine()?.card.clone();
        ALLOCATORS.fetch_add(1, Ordering::Relaxed);
        Ok(Allocator { card, pool: Mutex::new(Pool::default()), epoch: Default::default(), upload: Mutex::new(Upload::default()), tickets: Default::default(), held: Default::default() })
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
                    let c = u.current;
                    u.chunks[c].used = true;
                    return Ok((buffer, at));
                }
                // The next block after this one that holds the ask (smaller ones are passed over
                // until the Reset).
                if let Some(j) = (u.current + 1..u.chunks.len()).find(|&j| u.chunks[j].size >= need) {
                    u.current = j;
                    u.used = 0;
                    continue;
                }
            }
            // A new block, right after the one in use: the blocks after it are still given out
            // in order after it, so a large ask never leaves them behind until the Reset (which
            // made every cycle with one add blocks without end).
            let size = need.max(CHUNK).next_multiple_of(UPLOAD_LINE);
            let card = &self.card;
            let ty = card.memory_type_for(vk::Place::System).ok_or_else(|| Error::new(E_FAIL, "the card has no memory the processor writes"))?;
            let (buffer, needs) = card.buffer(size, vk::Import::No).map_err(crate::card::failed)?;
            let memory = match card.allocate_type(ty, needs.size) {
                Ok(m) => m,
                Err(e) => {
                    unsafe { card.destroy_buffer(buffer) };
                    return Err(crate::card::failed(e));
                }
            };
            let at = unsafe { card.device.bind_buffer_memory(buffer, memory, 0) }.map_err(|e| format!("vk: an upload block's place: {e:?}")).and_then(|()| card.map(memory));
            let at = match at {
                Ok(a) => a as *mut u8,
                Err(e) => {
                    unsafe {
                        card.destroy_buffer(buffer);
                        card.free(memory, ty, needs.size);
                    }
                    return Err(crate::card::failed(e));
                }
            };
            let next = if u.chunks.is_empty() { 0 } else { (u.current + 1).min(u.chunks.len()) };
            u.chunks.insert(next, Chunk { buffer, memory, ty, size: needs.size, at, used: false, idle: 0, large: need > CHUNK });
            UPLOAD_CHUNKS.fetch_add(needs.size, Ordering::Relaxed);
            u.current = next;
            u.used = 0;
        }
    }

    /// Reset: every command buffer its lists recorded into is free again (`epoch`). E_FAIL while
    /// a list is recording with it, as Direct3D refuses it. A reset while the card still runs
    /// lists recorded with the allocator (Direct3D's COMMAND_ALLOCATOR_SYNC error: the caller has
    /// not waited for its fence) waits for the card first, and is said and counted, since Vulkan
    /// forbids recording again into a command buffer that is pending.
    pub(crate) fn reset(&self) -> Result<()> {
        let mut p = locked(&self.pool);
        if p.recording != 0 {
            return Err(Error::new(E_FAIL, "ID3D12CommandAllocator::Reset: a command list is recording with this allocator"));
        }
        self.settle("ID3D12CommandAllocator::Reset");
        RESETS.fetch_add(1, Ordering::Relaxed);
        if crate::census::on() {
            use crate::census as c;
            c::hit(&c::RESETS);
            c::add(&c::RESET_TAKEN, p.taken);
            if p.taken == 0 {
                c::hit(&c::RESET_EMPTY);
            }
            if p.taken_at.is_some_and(|t| t.elapsed() > std::time::Duration::from_millis(100)) {
                c::hit(&c::RESET_LATE);
            }
            p.reset_at = Some(std::time::Instant::now());
            p.taken_since_reset = false;
            p.taken = 0;
        }
        // The card is done with every list of it: what they named may go, and the command
        // buffers they recorded into are free for their lists.
        let held = std::mem::take(&mut *locked(&self.held));
        drop(held);
        self.epoch.fetch_add(1, Ordering::Release);
        let mut u = locked(&self.upload);
        (u.current, u.used) = (0, 0);
        // The card is done with them (`settle` above): blocks larger than `CHUNK`, and those
        // idle for `IDLE` Resets, let go.
        let card = &self.card;
        u.chunks.retain_mut(|c| {
            c.idle = if c.used { 0 } else { c.idle + 1 };
            c.used = false;
            let keep = !c.large && c.idle < IDLE;
            if !keep {
                unsafe {
                    card.unmap(c.memory);
                    card.destroy_buffer(c.buffer);
                    card.free(c.memory, c.ty, c.size);
                }
                UPLOAD_CHUNKS.fetch_sub(c.size, Ordering::Relaxed);
            }
            keep
        });
        Ok(())
    }

    /// The bytes of its upload blocks (a test's look).
    #[cfg(test)]
    pub(crate) fn upload_bytes(&self) -> u64 {
        locked(&self.upload).chunks.iter().map(|c| c.size).sum()
    }

    /// Diag: one more buffer taken for a list recording with it (the list holding `holds`).
    fn taken(&self, holds: usize) {
        if crate::census::on() {
            use crate::census as c;
            let mut p = locked(&self.pool);
            c::hit(&c::TAKEN);
            c::add(&c::HOLDS, holds as u64);
            p.taken += 1;
            let now = std::time::Instant::now();
            if !std::mem::replace(&mut p.taken_since_reset, true) && p.reset_at.is_some_and(|t| now - t > std::time::Duration::from_millis(100)) {
                c::hit(&c::TAKEN_LATE);
            }
            p.taken_at = Some(now);
        }
    }

    /// A list begins recording with it.
    fn begin(&self) {
        crate::census::hit(&crate::census::BEGUN);
        locked(&self.pool).recording += 1;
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
        ALLOCATORS.fetch_sub(1, Ordering::Relaxed);
        self.settle("an allocator let go");
        // The command buffers its lists recorded into are free for them.
        self.epoch.fetch_add(1, Ordering::Release);
        for c in self.upload.get_mut().unwrap_or_else(|e| e.into_inner()).chunks.drain(..) {
            unsafe {
                self.card.unmap(c.memory);
                self.card.destroy_buffer(c.buffer);
                self.card.free(c.memory, c.ty, c.size);
            }
            UPLOAD_CHUNKS.fetch_sub(c.size, Ordering::Relaxed);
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
    /// Diag `ONYX_PASS_DUMP` (`crate::passdump`): this recording's part of the frame caught.
    dump: crate::passdump::ListDump,
    /// The queries this recording uses (`List::query_used`): reset by its prologue.
    queries: Vec<(raw::QueryPool, u32)>,
    /// A command buffer the card runs right before `cb` each time the list is executed (null:
    /// none): the resets of the queries the recording uses, made at Close.
    prologue: raw::CommandBuffer,
    /// The list's command buffers (`Buffers`); None only while it is let go.
    buffers: Option<Buffers>,
}

/// A command list: what it records goes into a command buffer of its own pool (`Buffers`).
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
    /// `resources` named by what the list records: held by its allocator until its Reset.
    pub(super) fn hold<'r>(&self, resources: impl IntoIterator<Item = &'r ID3D12Resource>) {
        let r = locked(&self.state);
        let Some(a) = r.allocator.as_ref().and_then(|a| pool_of(a).ok()) else { return };
        let mut held = locked(&a.held);
        for res in resources {
            held.entry(crate::core::Interface::as_raw(res) as usize).or_insert_with(|| res.clone());
        }
    }

    /// A list, open and recording with `allocator`, as Direct3D makes one, with `initial` as
    /// its pipeline.
    pub(crate) fn new(allocator: ID3D12CommandAllocator, initial: Option<ID3D12PipelineState>) -> Result<List> {
        let card = engine()?.card.clone();
        let a = pool_of(&allocator)?;
        let mut buffers = Buffers::new(&card)?;
        let cb = match buffers.take(&card, a) {
            Ok(cb) => cb,
            Err(e) => {
                buffers.end(&card);
                return Err(e);
            }
        };
        a.begin();
        let tickets = Some(a.tickets.clone());
        Ok(List { card, state: Mutex::new(Recording { allocator: Some(allocator), tickets, cb, open: true, bound: State { pipeline: initial, ..Default::default() }, applied: Default::default(), dump: Default::default(), queries: Vec::new(), prologue: raw::CommandBuffer::null(), buffers: Some(buffers) }) })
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
        let targets: Vec<Option<crate::descriptors::Slot>> = (0..count as usize).map(|i| handle(i).and_then(crate::descriptors::read)).collect();
        let depth = depth.and_then(crate::descriptors::read);
        let named: Vec<ID3D12Resource> = targets.iter().flatten().chain(depth.iter()).filter_map(|s| crate::descriptors::resource(s.resource())).collect();
        self.hold(&named);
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
        if draw::end_rendering(&self.card, &mut r) {
            crate::census::hit(&crate::census::ENDED_CLOSE);
        }
        if crate::passdump::armed() {
            let cb = r.cb;
            crate::passdump::close(&self.card, cb, &mut r.dump);
        }
        if !r.queries.is_empty() {
            let Recording { allocator, buffers, queries, prologue, .. } = &mut *r;
            if let (Some(a), Some(b)) = (allocator.as_ref(), buffers.as_mut()) {
                *prologue = b.prologue(&self.card, pool_of(a)?, queries)?;
            }
        }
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
        let a = pool_of(&allocator)?;
        r.cb = r.buffers.as_mut().ok_or_else(|| Error::new(E_FAIL, "a list let go"))?.take(&self.card, a)?;
        a.begin();
        r.tickets = Some(a.tickets.clone());
        r.allocator = Some(allocator);
        r.open = true;
        // A list starts its recording anew with nothing set, as Direct3D's does, but the pipeline given.
        r.bound = State { pipeline: initial, ..Default::default() };
        r.applied = Default::default();
        r.dump = Default::default();
        r.queries.clear();
        r.prologue = raw::CommandBuffer::null();
        let cb = r.cb;
        r.dump.begun(cb);
        Ok(())
    }

    /// Query `index` of `pool` is used by the open recording: whether this is its first use in
    /// it, which the recording's prologue then resets (`Recording::prologue`), before anything
    /// of the list runs; a query used again in one recording is reset where it is used again
    /// (by the caller).
    ///
    /// Why: Vulkan asks a query to be reset before each use and Direct3D does not, and a reset
    /// recorded among the list's work stops the card there until all its earlier work is done
    /// (Mesa's RADV makes a reset after an ended query wait for the bottom of the pipe), so each
    /// occlusion query and each timestamp drained the whole card. In a prologue nothing of the
    /// list is before it.
    pub(crate) fn query_used(&self, pool: raw::QueryPool, index: u32) -> bool {
        let mut r = locked(&self.state);
        if !r.open || r.queries.contains(&(pool, index)) {
            return false;
        }
        r.queries.push((pool, index));
        true
    }

    /// `record`, inside the rendering scope begun if one is (for the commands Vulkan allows
    /// there: a timestamp); a closed list records nothing.
    pub(crate) fn record_here(&self, record: impl FnOnce(&vk::Card, raw::CommandBuffer)) {
        let r = locked(&self.state);
        if r.open {
            record(&self.card, r.cb);
        }
    }

    /// The open list's command buffer given to `record`, outside any rendering scope (one
    /// begun is ended first); a closed list records nothing.
    #[track_caller]
    pub(crate) fn record(&self, record: impl FnOnce(&vk::Card, raw::CommandBuffer)) {
        let at = std::panic::Location::caller();
        let mut r = locked(&self.state);
        if r.open {
            if draw::end_rendering(&self.card, &mut r) {
                crate::census::hit(&crate::census::ENDED_COMMAND);
            }
            // (Breadcrumbs: copies, clears, barriers and queries are calls the card runs too.)
            let crumb = crate::crumbs::begin(&self.card, r.cb, 0, None, || format!("recorded at {}:{}", at.file(), at.line()));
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
        self.hold(list.iter().filter(|b| b.Type == D3D12_RESOURCE_BARRIER_TYPE_TRANSITION).filter_map(|b| unsafe { b.Anonymous.Transition.pResource.as_ref() }));
        let dumped = crate::passdump::armed();
        let mut seen = Vec::new();
        // Each barrier's scopes from its states (`sync::state_scope`), all of the call's in one
        // Vulkan barrier: a transition waits for the work of its before state and holds back
        // the work of its after state, a UAV barrier orders unordered accesses, an aliasing
        // barrier (or a type Direct3D has not) orders everything. The first half of a split
        // transition (BEGIN_ONLY) orders nothing: a call of those alone records nothing.
        let mesh = self.card.mesh.is_some();
        let mut scope = sync::Legacy::default();
        let mut moves = Vec::new();
        for b in list {
            match b.Type {
                D3D12_RESOURCE_BARRIER_TYPE_TRANSITION if b.Flags.0 & D3D12_RESOURCE_BARRIER_FLAG_BEGIN_ONLY.0 != 0 => continue,
                D3D12_RESOURCE_BARRIER_TYPE_TRANSITION => {}
                D3D12_RESOURCE_BARRIER_TYPE_UAV => {
                    scope.add_uav(mesh);
                    continue;
                }
                _ => {
                    scope.add_all();
                    continue;
                }
            }
            let t = unsafe { &b.Anonymous.Transition };
            let (src_access, dst_access) = scope.add_transition(t.StateBefore.0 as u32, t.StateAfter.0 as u32, mesh);
            let Some(texture) = t.pResource.as_ref().and_then(|r| r.texture()) else { continue };
            let (from, to) = (fitting(layout_of_state(t.StateBefore), texture.aspects()), fitting(layout_of_state(t.StateAfter), texture.aspects()));
            if dumped {
                let (level, layer, _) = crate::formats::subresource(texture.desc(), t.Subresource).unwrap_or((0, 0, 0));
                seen.push(((*t.pResource).clone().expect("a texture"), level, layer, t.StateBefore.0, t.StateAfter.0, to));
            }
            if from == to {
                continue;
            }
            match whole_planes(texture, subresources(texture, t.Subresource)) {
                Some(range) => moves.push(moved(texture.image(), range, from, to).src_access_mask(src_access).dst_access_mask(dst_access)),
                None => eprintln!("facade: ResourceBarrier names subresource {} of a texture that has no such one: left out", t.Subresource),
            }
        }
        if !scope.is_empty() {
            self.record(|card, cb| unsafe { scope.record(card, cb, &moves) });
        }
        if dumped {
            self.dumped(|card, cb, d, _| {
                for (r, level, layer, before, after, to) in &seen {
                    crate::passdump::barrier(card, cb, d, r, *level, *layer, *before, *after, true, *to);
                }
            });
        }
    }

    /// Diag `ONYX_PASS_DUMP`: `f` given the open list's command buffer and its part of the frame.
    fn dumped(&self, f: impl FnOnce(&vk::Card, raw::CommandBuffer, &mut crate::passdump::ListDump, Option<&ID3D12PipelineState>)) {
        let mut r = locked(&self.state);
        if r.open {
            draw::end_rendering(&self.card, &mut r);
            let Recording { cb, dump, bound, .. } = &mut *r;
            f(&self.card, *cb, dump, bound.pipeline.as_ref());
        }
    }

    /// Barrier (enhanced barriers): a texture barrier is the texture's move between the two
    /// layouts over the subresources named (from UNDEFINED, or with the discard flag, its
    /// old contents are let go); every group, buffers' and global ones too, orders all reads
    /// and writes before it against all after it.
    pub(crate) fn barrier(&self, groups: &[D3D12_BARRIER_GROUP]) {
        for g in groups.iter().filter(|g| g.NumBarriers > 0) {
            let n = g.NumBarriers as usize;
            match g.Type.0 {
                1 => self.hold(unsafe { std::slice::from_raw_parts(g.Anonymous.pTextureBarriers, n) }.iter().filter_map(|b| b.pResource.as_ref())),
                2 => self.hold(unsafe { std::slice::from_raw_parts(g.Anonymous.pBufferBarriers, n) }.iter().filter_map(|b| b.pResource.as_ref())),
                _ => {}
            }
        }
        let dumped = crate::passdump::armed();
        let mut seen = Vec::new();
        self.record(|card, cb| {
            let mut moves = Vec::new();
            // Each barrier's sync and access, of every kind, ordered by one Vulkan barrier.
            let mesh = card.mesh.is_some();
            let mut scope = sync::Scope::default();
            for g in groups {
                if g.NumBarriers == 0 {
                    continue;
                }
                let n = g.NumBarriers as usize;
                match g.Type.0 {
                    0 => {
                        for b in unsafe { std::slice::from_raw_parts(g.Anonymous.pGlobalBarriers, n) } {
                            scope.add(b.SyncBefore.0 as u32, b.SyncAfter.0 as u32, b.AccessBefore.0 as u32, b.AccessAfter.0 as u32, mesh);
                        }
                        continue;
                    }
                    2 => {
                        for b in unsafe { std::slice::from_raw_parts(g.Anonymous.pBufferBarriers, n) } {
                            scope.add(b.SyncBefore.0 as u32, b.SyncAfter.0 as u32, b.AccessBefore.0 as u32, b.AccessAfter.0 as u32, mesh);
                        }
                        continue;
                    }
                    1 => {}
                    // A kind of group Direct3D does not have: every stage and access, as before.
                    _ => {
                        scope.add(1, 1, 0, 0, mesh);
                        continue;
                    }
                }
                for b in unsafe { std::slice::from_raw_parts(g.Anonymous.pTextureBarriers, n) } {
                    let discard = b.Flags.0 & D3D12_TEXTURE_BARRIER_FLAG_DISCARD.0 != 0;
                    // A layout move reads and writes the picture in the barrier itself: from
                    // UNDEFINED (or a discard) nothing before it is kept.
                    let before = if discard || b.LayoutBefore == D3D12_BARRIER_LAYOUT_UNDEFINED { 0x8000_0000 } else { b.AccessBefore.0 as u32 };
                    scope.add(b.SyncBefore.0 as u32, b.SyncAfter.0 as u32, before, b.AccessAfter.0 as u32, mesh);
                    let Some(texture) = b.pResource.as_ref().and_then(|r| r.texture()) else { continue };
                    let (from, to) = (if discard { raw::ImageLayout::UNDEFINED } else { fitting(layout_of(b.LayoutBefore), texture.aspects()) }, fitting(layout_of(b.LayoutAfter), texture.aspects()));
                    if dumped {
                        let s = &b.Subresources;
                        let (level, layer) = if s.NumMipLevels == 0 { crate::formats::subresource(texture.desc(), s.IndexOrFirstMipLevel).map_or((0, 0), |(l, a, _)| (l, a)) } else { (s.IndexOrFirstMipLevel, s.FirstArraySlice) };
                        seen.push(((*b.pResource).clone().expect("a texture"), level, layer, b.LayoutBefore.0, b.LayoutAfter.0, to));
                    }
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
                        Some(range) => moves.push(moved(texture.image(), range, from, to).src_access_mask(sync::accesses(before)).dst_access_mask(sync::accesses(b.AccessAfter.0 as u32))),
                        None => eprintln!("facade: Barrier names subresources {s:?} that the texture has not: left out"),
                    }
                }
            }
            unsafe { scope.record(card, cb, &moves, mesh) };
        });
        if dumped {
            self.dumped(|card, cb, d, _| {
                for (r, level, layer, before, after, to) in &seen {
                    crate::passdump::barrier(card, cb, d, r, *level, *layer, *before, *after, false, *to);
                }
            });
        }
    }

    /// CopyBufferRegion: `bytes` from one buffer to another.
    pub(crate) fn copy_buffer(&self, dst: &ID3D12Resource, dst_offset: u64, src: &ID3D12Resource, src_offset: u64, bytes: u64) {
        self.hold([dst, src]);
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
        crate::census::hit(&crate::census::COPIES);
        self.record(|card, cb| unsafe { card.device.cmd_copy_buffer(cb, s.raw(), d.raw(), &regions) });
    }

    /// CopyTextureRegion: a box of one subresource to a place in another, between two
    /// textures, or between a texture and a buffer laid out as a footprint says. Both
    /// pictures are in the layout their Direct3D state gives them for a copy (GENERAL).
    pub(crate) fn copy_texture_region(&self, dst: &D3D12_TEXTURE_COPY_LOCATION, at: (u32, u32, u32), src: &D3D12_TEXTURE_COPY_LOCATION, src_box: Option<&D3D12_BOX>) {
        self.hold(dst.pResource.as_ref().into_iter().chain(src.pResource.as_ref()));
        let (Some(d), Some(s)) = (dst.pResource.as_ref(), src.pResource.as_ref()) else { return };
        crate::census::hit(&crate::census::COPIES);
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
        self.hold([dst, src]);
        crate::census::hit(&crate::census::COPIES);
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
                    // With VK_KHR_maintenance8 the card copies a depth plane and a colour picture
                    // of a matching format one into the other itself: one copy, no buffer.
                    let (depth, colour) = if s.aspects().contains(raw::ImageAspectFlags::DEPTH) { (s, d) } else { (d, s) };
                    if self.card.enabled().maintenance8 && vk::depth_colour_copyable(depth.format(), colour.format()) {
                        let plane = |t: &crate::card::Texture| if t.aspects().contains(raw::ImageAspectFlags::DEPTH) { raw::ImageAspectFlags::DEPTH } else { raw::ImageAspectFlags::COLOR };
                        let regions: Vec<_> = (0..levels)
                            .map(|level| {
                                let l = |t: &crate::card::Texture| raw::ImageSubresourceLayers { aspect_mask: plane(t), mip_level: level, base_array_layer: 0, layer_count: layers };
                                raw::ImageCopy { src_subresource: l(s), src_offset: raw::Offset3D::default(), dst_subresource: l(d), dst_offset: raw::Offset3D::default(), extent: s.extent(level) }
                            })
                            .collect();
                        return self.record(|card, cb| unsafe { card.device.cmd_copy_image(cb, s.image(), raw::ImageLayout::GENERAL, d.image(), raw::ImageLayout::GENERAL, &regions) });
                    }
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
            // The second copy reads what the first wrote: a copy after a copy, nothing else
            // (a barrier over every stage here stopped the whole card twice per depth twin's sync).
            crate::census::hit(&crate::census::NARROW_BARRIERS);
            let between = [raw::MemoryBarrier::default().src_access_mask(raw::AccessFlags::TRANSFER_WRITE).dst_access_mask(raw::AccessFlags::TRANSFER_READ)];
            card.device.cmd_pipeline_barrier(cb, raw::PipelineStageFlags::TRANSFER, raw::PipelineStageFlags::TRANSFER, raw::DependencyFlags::empty(), &between, &[], &[]);
            card.device.cmd_copy_buffer_to_image(cb, buffer, d.image(), raw::ImageLayout::GENERAL, &into);
        });
    }

    /// ResolveSubresource: a multisampled subresource resolved into one of one sample
    /// (vkCmdResolveImage), both in the layout Direct3D's resolve states give them (GENERAL).
    /// The format given must be the two's (a resolve in another format, which Direct3D allows
    /// for typeless textures, is not written and is said).
    pub(crate) fn resolve(&self, dst: &ID3D12Resource, dst_sub: u32, src: &ID3D12Resource, src_sub: u32, format: crate::Win32::Graphics::Dxgi::Common::DXGI_FORMAT) {
        self.hold([dst, src]);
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
        self.hold([&resource]);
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
        crate::census::hit(&crate::census::CLEARS);
        let (target, clear) = (raw::ImageLayout::COLOR_ATTACHMENT_OPTIMAL, raw::ImageLayout::TRANSFER_DST_OPTIMAL);
        self.record(|card, cb| unsafe {
            around_clear(card, cb, moved(texture.image(), range, target, clear), false);
            card.device.cmd_clear_color_image(cb, texture.image(), clear, &value, &[range]);
            around_clear(card, cb, moved(texture.image(), range, clear, target), false);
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
        self.hold([&resource]);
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
        crate::census::hit(&crate::census::CLEARS);
        let (target, clear) = (raw::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL, raw::ImageLayout::TRANSFER_DST_OPTIMAL);
        self.record(|card, cb| unsafe {
            around_clear(card, cb, moved(texture.image(), both, target, clear), true);
            card.device.cmd_clear_depth_stencil_image(cb, texture.image(), clear, &raw::ClearDepthStencilValue { depth, stencil: stencil as u32 }, &[range]);
            around_clear(card, cb, moved(texture.image(), both, clear, target), true);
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
        if let Some(b) = r.buffers.take() {
            b.end(&self.card);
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

#[cfg(test)]
mod batch_tests {
    use super::*;

    /// A list's command buffer comes free once the allocator it was recorded with is Reset (or let
    /// go), not before; a free one the list does not take for `IDLE_TAKES` takes goes.
    #[test]
    fn a_lists_buffers_come_free_at_their_allocators_reset_and_idle_ones_go() {
        let (a, b) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(5)));
        let mut held: std::collections::VecDeque<(u32, Arc<AtomicU64>, u64)> = [(1, a.clone(), 0), (2, b.clone(), 5), (3, a.clone(), 0)].into_iter().collect();
        let mut free = Vec::new();
        assert!(freed(&mut held, &mut free).is_empty());
        assert_eq!((held.len(), free.len()), (3, 0), "no allocator was Reset: nothing is free");
        a.fetch_add(1, Ordering::Release);
        assert!(freed(&mut held, &mut free).is_empty());
        assert_eq!(held.iter().map(|h| h.0).collect::<Vec<_>>(), vec![2], "the other allocator's buffer is still held");
        assert_eq!(free, vec![(1, 0), (3, 0)]);
        // A list recorded every frame takes one buffer back each time: the last freed first.
        let taken = free.pop().unwrap().0;
        assert_eq!(taken, 3);
        held.push_back((taken, a.clone(), 1));
        // Buffer 1, never taken again, goes at its IDLE_TAKES-th take of the list; buffer 3 is
        // taken again each time, its allocator Reset before each recording.
        for k in 1..=IDLE_TAKES {
            a.fetch_add(1, Ordering::Release);
            let gone = freed(&mut held, &mut free);
            assert_eq!(gone, if k == IDLE_TAKES { vec![1] } else { vec![] }, "take {k}");
            let t = free.pop().unwrap().0;
            assert_eq!(t, 3, "the buffer freed last is taken");
            held.push_back((t, a.clone(), a.load(Ordering::Acquire)));
        }
        assert!(free.is_empty());
        b.fetch_add(1, Ordering::Release);
        assert!(freed(&mut held, &mut free).is_empty());
        assert!(free.iter().any(|f| f.0 == 2), "a buffer comes free when its allocator is let go or Reset");
    }

    /// A queue's calls in a row go to the card as one submission: lists then signals; a wait,
    /// a call, or lists after a signal start the next.
    #[test]
    fn runs_then_signals_are_one_submission_and_a_wait_ends_it() {
        let dev = crate::tests::device();
        let fence: ID3D12Fence = unsafe { dev.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.unwrap();
        let cb = |n: u64| raw::CommandBuffer::from_raw(n);
        use raw::Handle;
        let mut sent = vec![Op::Run(vec![cb(2)], 2), Op::Signal(fence.clone(), 1), Op::Signal(fence.clone(), 2), Op::Run(vec![cb(3)], 3), Op::Wait(fence.clone(), 5)].into_iter();
        let (b, after) = batch(Op::Run(vec![cb(1)], 1), || sent.next());
        assert_eq!((b.lists, b.tickets, b.signals.iter().map(|s| s.1).collect::<Vec<_>>()), (vec![cb(1), cb(2)], vec![1, 2], vec![1, 2]));
        assert!(matches!(after, Some(Op::Run(_, 3))), "lists after a signal are the next submission's");
        let (b, after) = batch(after.unwrap(), || sent.next());
        assert_eq!((b.tickets, b.signals.len()), (vec![3], 0));
        assert!(matches!(after, Some(Op::Wait(_, 5))), "a wait is not taken");
        let (b, after) = batch(Op::Signal(fence, 7), || None);
        assert_eq!((b.lists.len(), b.signals.len(), after.is_none()), (0, 1, true), "nothing more sent: the batch ends");
    }
}
