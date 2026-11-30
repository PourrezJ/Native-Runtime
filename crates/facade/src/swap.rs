//! A DXGI swap chain on a window, over Vulkan's.
//!
//! The two are not the same thing: DXGI gives a ring of buffers the caller draws to by index
//! and shows them in turn; Vulkan hands out whichever picture of its own chain is free next,
//! in the size of the window's surface and in a format the surface chooses from. So the DXGI
//! buffers here are textures of this crate's own (render targets of the format and size
//! asked, in the present state), and a Present copies the current one to Vulkan's next
//! picture and hands that to the system:
//! - the copy is a scaled one (vkCmdBlitImage) of the buffer's shown part (`SetSourceSize`;
//!   all of it to begin with) onto the whole of the window's picture, which is DXGI's
//!   stretch scaling, the only one asked here; filtered linearly when the sizes differ;
//! - an 8- or 10-bit buffer holds colours already encoded for the screen, and goes to a plain
//!   8-bit Vulkan picture; a 16-bit float buffer holds linear light (scRGB), and goes to a
//!   picture of an sRGB format, which encodes it as it is written. Values past the screen's
//!   range are clamped: high dynamic range output is not written;
//! - the present runs on the Direct3D queue's own thread after the queue's earlier calls, so
//!   it shows what the lists executed before it drew; the call waits for it;
//! - sync interval 0 asks Vulkan to show without waiting for the refresh (IMMEDIATE, else
//!   MAILBOX; FIFO when the surface has neither); any other interval is FIFO, one refresh a
//!   present (intervals above 1 are not written: they show as 1);
//! - `ONYX_PRESENT=immediate|mailbox|fifo|fifo-relaxed` sets the present mode of every chain
//!   instead, whatever the interval asks: for a display that paces FIFO at other than its
//!   refresh (an X server with no output on paces it at 1 Hz), or to measure frames unpaced.
//!   A surface that does not offer the mode refuses the chain, by the mode's name; a value
//!   that is no mode's name refuses every chain. Each chain made says its mode, why, and the
//!   modes the surface offers;
//! - a surface that has changed (the window resized) has its Vulkan chain made anew at the
//!   next present; the DXGI buffers keep their size.
//! The back buffer's index is DXGI's own count: presents so far, modulo the buffers.
//!
//! The frame-latency waitable object is an event set when a present has been handed over and
//! the next frame may start (and set to begin with), which is what DXGI's is at a latency of
//! one frame. NOT YET WRITTEN: frame statistics (Vulkan has no count of refreshes to answer
//! them from), full-screen modes, resizing the buffers, the DXGI output, HDR and colour spaces.

use crate::core::{Error, Result, HRESULT};
use crate::Win32::Foundation::{E_FAIL, E_INVALIDARG, S_OK};
use crate::Win32::Graphics::Direct3D12::*;
use crate::Win32::Graphics::Dxgi::DXGI_SWAP_CHAIN_DESC1;
use std::sync::{Arc, Mutex};
use vk::ash::vk as raw;

/// DXGI's "the call is not valid as made".
pub(crate) const DXGI_ERROR_INVALID_CALL: HRESULT = HRESULT(0x887A_0001u32 as i32);

/// What a test asked to see of the next present: the window's picture as it is handed over.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct Captured {
    pub width: u32,
    pub height: u32,
    pub format: raw::Format,
    /// Four bytes a texel, rows from the top, no padding.
    pub bytes: Vec<u8>,
}

/// The Vulkan side, used on the queue's thread only (the lock is for the rare other reader).
struct Shown {
    surface: raw::SurfaceKHR,
    chain: Option<vk::Chain>,
    /// The chain no longer fits the surface: made anew before the next present.
    stale: bool,
    /// Signalled when the acquired picture may be written, and when the copy to it is done.
    acquired: raw::Semaphore,
    copied: raw::Semaphore,
    pool: raw::CommandPool,
    list: raw::CommandBuffer,
    /// Signalled when the last present's copy is done: its command buffer may be recorded again.
    done: raw::Fence,
    pending: bool,
    presents: u32,
    source: (u32, u32),
    capture: bool,
    captured: Option<Captured>,
    /// The pacing the chain was last made for.
    asked: vk::Pacing,
}

pub(crate) struct Chain {
    card: Arc<vk::Card>,
    queue: ID3D12CommandQueue,
    desc: DXGI_SWAP_CHAIN_DESC1,
    buffers: Vec<ID3D12Resource>,
    shown: Arc<Mutex<Shown>>,
    /// The frame-latency event (a handle of `win`'s table); 0 when the chain was not made with one.
    waitable: isize,
}

/// `ONYX_PRESENT`'s value read: the present mode it names, none when unset, or why it is none.
pub(crate) fn chosen_mode(value: Option<&str>) -> std::result::Result<Option<raw::PresentModeKHR>, String> {
    value.map(|v| vk::mode_named(v).map_err(|e| format!("ONYX_PRESENT: {e}"))).transpose()
}

/// The process's `ONYX_PRESENT`, read once.
fn chosen() -> &'static std::result::Result<Option<raw::PresentModeKHR>, String> {
    static CHOSEN: std::sync::OnceLock<std::result::Result<Option<raw::PresentModeKHR>, String>> = std::sync::OnceLock::new();
    CHOSEN.get_or_init(|| chosen_mode(std::env::var("ONYX_PRESENT").ok().as_deref()))
}

/// How a present of `sync_interval` is paced: in the chosen mode when there is one, else as
/// the interval asks.
pub(crate) fn pacing_of(chosen: Option<raw::PresentModeKHR>, sync_interval: u32) -> vk::Pacing {
    chosen.map_or(vk::Pacing::Interval { wait: sync_interval != 0 }, vk::Pacing::Chosen)
}

/// The line a chain made says: its size, format, mode and why, and the surface's modes.
pub(crate) fn made_line(c: &vk::Chain, pacing: vk::Pacing) -> String {
    let why = match pacing {
        vk::Pacing::Chosen(_) => "as ONYX_PRESENT chose".to_string(),
        vk::Pacing::Interval { wait } => format!("as a sync interval of {} asks", if wait { "1 or more" } else { "0" }),
    };
    format!("facade: a swap chain of {}x{} {:?} shows in present mode {} ({why}); the surface offers {}", c.extent.width, c.extent.height, c.format, vk::mode_name(c.mode), vk::modes_named(&c.offered))
}

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Chain {
    /// A swap chain of `desc` on the window `hwnd`, presenting through `queue`.
    /// E_INVALIDARG for a handle that is no window's or a description DXGI's flip model does
    /// not take (a size of 0, a format other than its four, fewer than 2 or more than 16
    /// buffers, more than one sample); DXGI_ERROR_UNSUPPORTED, with the reason, when the
    /// card cannot show on the window.
    pub(crate) fn new(device: &ID3D12Device, queue: ID3D12CommandQueue, hwnd: isize, desc: &DXGI_SWAP_CHAIN_DESC1) -> Result<Chain> {
        const FRAME_LATENCY_WAITABLE_OBJECT: u32 = 64;
        let card = device.card().clone();
        let Some((display, window)) = win::window::x11_of(hwnd) else { return Err(Error::new(E_INVALIDARG, "CreateSwapChainForHwnd: the handle is no window's")) };
        let (window_w, window_h) = win::window::client_size(hwnd).unwrap_or((0, 0));
        let mut desc = *desc;
        // A size of 0 is the window's own, as DXGI takes it.
        if desc.Width == 0 {
            desc.Width = window_w.max(0) as u32;
        }
        if desc.Height == 0 {
            desc.Height = window_h.max(0) as u32;
        }
        let float = desc.Format.0 == 10;
        if desc.Width == 0 || desc.Height == 0 || ![28, 87, 24, 10].contains(&desc.Format.0) || !(2..=16).contains(&desc.BufferCount) || desc.SampleDesc.Count != 1 || desc.Stereo.as_bool() {
            return Err(Error::new(E_INVALIDARG, format!("CreateSwapChainForHwnd: not a swap chain DXGI's flip model makes: {desc:?}")));
        }
        let unsupported = |e: String| Error::new(crate::card::DXGI_ERROR_UNSUPPORTED, e);
        let chosen = match chosen() {
            Ok(c) => *c,
            Err(e) => return Err(Error::new(E_INVALIDARG, format!("CreateSwapChainForHwnd: {e}"))),
        };
        // Made for a sync interval of 1 (or the chosen mode); a present asking otherwise makes it anew.
        let pacing = pacing_of(chosen, 1);
        let surface = unsafe { card.xlib_surface(display, window) }.map_err(unsupported)?;
        let d = &card.device;
        // Everything Vulkan the chain needs; on a failure what was made is given back.
        let made = (|| unsafe {
            let chain = card.chain(surface, (desc.Width, desc.Height), float, pacing, None)?;
            eprintln!("{}", made_line(&chain, pacing));
            let fail = |what: &str, e: raw::Result| format!("vk: {what}: {e:?}");
            let acquired = d.create_semaphore(&raw::SemaphoreCreateInfo::default(), None).map_err(|e| fail("a semaphore", e))?;
            let copied = d.create_semaphore(&raw::SemaphoreCreateInfo::default(), None).map_err(|e| fail("a semaphore", e))?;
            let done = d.create_fence(&raw::FenceCreateInfo::default(), None).map_err(|e| fail("a fence", e))?;
            let pool = d.create_command_pool(&raw::CommandPoolCreateInfo::default().queue_family_index(card.family).flags(raw::CommandPoolCreateFlags::RESET_COMMAND_BUFFER), None).map_err(|e| fail("a command pool", e))?;
            let list = d.allocate_command_buffers(&raw::CommandBufferAllocateInfo::default().command_pool(pool).level(raw::CommandBufferLevel::PRIMARY).command_buffer_count(1)).map_err(|e| fail("a command buffer", e))?[0];
            Ok::<_, String>(Shown { surface, chain: Some(chain), stale: false, acquired, copied, pool, list, done, pending: false, presents: 0, source: (desc.Width, desc.Height), capture: false, captured: None, asked: pacing })
        })();
        let shown = match made {
            Ok(s) => s,
            Err(e) => {
                // (A partial set of the small objects is left to the device's end; the surface is given back.)
                unsafe { card.destroy_surface(surface) };
                return Err(unsupported(e));
            }
        };
        // DXGI's buffers: render targets of the format asked, in the present state.
        let buffer = D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D, Width: desc.Width as u64, Height: desc.Height, DepthOrArraySize: 1, MipLevels: 1, Format: desc.Format, SampleDesc: desc.SampleDesc, Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, ..Default::default() };
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let mut chain = Chain { card, queue, desc, buffers: Vec::new(), shown: Arc::new(Mutex::new(shown)), waitable: 0 };
        for _ in 0..desc.BufferCount {
            chain.buffers.push(device.texture_committed(&heap, D3D12_HEAP_FLAG_NONE, &buffer, crate::work::layout_of_state(D3D12_RESOURCE_STATE_PRESENT), &[])?);
        }
        if desc.Flags & FRAME_LATENCY_WAITABLE_OBJECT != 0 {
            chain.waitable = unsafe { win::files::CreateEventW(0, 0, 1, std::ptr::null()) };
        }
        Ok(chain)
    }

    /// GetBuffer: one of DXGI's buffers.
    pub(crate) fn buffer(&self, index: u32) -> Option<&ID3D12Resource> {
        self.buffers.get(index as usize)
    }

    /// GetCurrentBackBufferIndex: the buffer the next present shows.
    pub(crate) fn current(&self) -> u32 {
        locked(&self.shown).presents % self.desc.BufferCount
    }

    /// GetLastPresentCount: how many presents were handed over.
    pub(crate) fn presents(&self) -> u32 {
        locked(&self.shown).presents
    }

    pub(crate) fn waitable(&self) -> isize {
        self.waitable
    }

    /// SetSourceSize: the part of the buffers, from their top left, that a present shows.
    /// E_INVALIDARG for a size of 0 or past the buffers'.
    pub(crate) fn set_source(&self, width: u32, height: u32) -> Result<()> {
        if width == 0 || height == 0 || width > self.desc.Width || height > self.desc.Height {
            return Err(Error::new(E_INVALIDARG, format!("SetSourceSize: {width}x{height} is no part of buffers of {}x{}", self.desc.Width, self.desc.Height)));
        }
        locked(&self.shown).source = (width, height);
        Ok(())
    }
    pub(crate) fn source(&self) -> (u32, u32) {
        locked(&self.shown).source
    }

    /// The next present also copies the window's picture back, as it is handed to the system
    /// (tests read it with `captured`). Not every surface lets its pictures be read.
    #[cfg(test)]
    pub(crate) fn capture_next(&self) {
        locked(&self.shown).capture = true;
    }
    #[cfg(test)]
    pub(crate) fn captured(&self) -> Option<Captured> {
        locked(&self.shown).captured.take()
    }
    /// The present mode of the Vulkan chain, and those its surface offers.
    #[cfg(test)]
    pub(crate) fn mode(&self) -> Option<(raw::PresentModeKHR, Vec<raw::PresentModeKHR>)> {
        locked(&self.shown).chain.as_ref().map(|c| (c.mode, c.offered.clone()))
    }

    /// Present: the current buffer's shown part onto the window's next picture, handed to the
    /// system; on the queue's thread, after the queue's earlier calls, and waited for.
    /// S_OK when shown; the device's removal code when the card has stopped; E_FAIL, with the
    /// reason printed, when Vulkan refuses (a window that is gone, a surface with no size).
    pub(crate) fn present(&self, sync_interval: u32) -> HRESULT {
        crate::passdump::on_present();
        let (card, shown, desc, waitable) = (self.card.clone(), self.shown.clone(), self.desc, self.waitable);
        let index = self.current();
        let buffer = self.buffers[index as usize].clone();
        let answer = self.queue.queue().and_then(|q| {
            q.call(move || {
                // (`chosen` was read when the chain was made: it is set here.)
                let pacing = pacing_of(chosen().clone().ok().flatten(), sync_interval);
                let r = unsafe { show(&card, &mut locked(&shown), &desc, &buffer, pacing) };
                if waitable != 0 {
                    unsafe { win::files::SetEvent(waitable) };
                }
                r
            })
        });
        match answer {
            Some(Ok(())) => S_OK,
            Some(Err(e)) => {
                eprintln!("facade: a present was not shown: {e}");
                crate::work::engine().and_then(|e| e.removed()).err().map_or(E_FAIL, |e| e.code())
            }
            None => E_FAIL,
        }
    }
}

/// The picture's whole first level, colour.
const WHOLE: raw::ImageSubresourceRange = raw::ImageSubresourceRange { aspect_mask: raw::ImageAspectFlags::COLOR, base_mip_level: 0, level_count: 1, base_array_layer: 0, layer_count: 1 };
const FIRST: raw::ImageSubresourceLayers = raw::ImageSubresourceLayers { aspect_mask: raw::ImageAspectFlags::COLOR, mip_level: 0, base_array_layer: 0, layer_count: 1 };

/// One present's work on the queue's thread.
unsafe fn show(card: &Arc<vk::Card>, s: &mut Shown, desc: &DXGI_SWAP_CHAIN_DESC1, buffer: &ID3D12Resource, pacing: vk::Pacing) -> std::result::Result<(), String> {
    let engine = crate::work::engine().map_err(|e| e.message())?;
    let d = &card.device;
    let fail = |what: &str, e: raw::Result| format!("vk: {what}: {e:?}");
    let Some(source) = buffer.texture() else { return Err("the swap chain's buffer has no picture".into()) };
    unsafe {
        // The last present's copy is done before its command buffer is recorded again.
        if s.pending {
            while let Err(e) = d.wait_for_fences(&[s.done], true, 1_000_000_000) {
                if e != raw::Result::TIMEOUT {
                    return Err(fail("the wait for the last present", e));
                }
            }
            d.reset_fences(&[s.done]).map_err(|e| fail("a fence's reset", e))?;
            s.pending = false;
        }
        // Vulkan's next picture; a chain that no longer fits its surface, or was made for the
        // other pacing than is asked now, is made anew first.
        let mut tries = 0;
        let (index, target) = loop {
            if s.stale || s.chain.is_none() || s.asked != pacing {
                engine.settle();
                let old = s.chain.take();
                let new = card.chain(s.surface, (desc.Width, desc.Height), desc.Format.0 == 10, pacing, old.as_ref());
                if let Some(o) = &old {
                    card.destroy_chain(o);
                }
                let new = new?;
                eprintln!("{}", made_line(&new, pacing));
                s.chain = Some(new);
                s.stale = false;
                s.asked = pacing;
            }
            let chain = s.chain.as_ref().expect("made above");
            match card.acquire(chain, s.acquired)? {
                (index, vk::Shown::Ok { stale }) => {
                    s.stale = stale;
                    break (index, chain.images[index as usize]);
                }
                (_, vk::Shown::OutOfDate) if tries < 2 => {
                    s.stale = true;
                    tries += 1;
                }
                _ => return Err("vk: the swap chain stays out of date with its surface".into()),
            }
        };
        let chain = s.chain.as_ref().expect("made above");
        let (extent, readable) = (chain.extent, chain.readable);
        let capture = s.capture && readable;
        // The read-back's buffer, when a test asked for one.
        let back = if capture { Some(crate::card::Buffer::committed(card, vk::Place::SystemCached, extent.width as u64 * extent.height as u64 * 4).map_err(|e| e.message())?) } else { None };
        d.reset_command_buffer(s.list, raw::CommandBufferResetFlags::empty()).map_err(|e| fail("a command buffer's reset", e))?;
        d.begin_command_buffer(s.list, &raw::CommandBufferBeginInfo::default().flags(raw::CommandBufferUsageFlags::ONE_TIME_SUBMIT)).map_err(|e| fail("begin", e))?;
        let moved = |from, to| raw::ImageMemoryBarrier::default().old_layout(from).new_layout(to).src_access_mask(raw::AccessFlags::MEMORY_READ | raw::AccessFlags::MEMORY_WRITE).dst_access_mask(raw::AccessFlags::MEMORY_READ | raw::AccessFlags::MEMORY_WRITE).src_queue_family_index(raw::QUEUE_FAMILY_IGNORED).dst_queue_family_index(raw::QUEUE_FAMILY_IGNORED).image(target).subresource_range(WHOLE);
        let barrier = |b: raw::ImageMemoryBarrier| d.cmd_pipeline_barrier(s.list, raw::PipelineStageFlags::ALL_COMMANDS, raw::PipelineStageFlags::ALL_COMMANDS, raw::DependencyFlags::empty(), &[], &[], &[b]);
        barrier(moved(raw::ImageLayout::UNDEFINED, raw::ImageLayout::TRANSFER_DST_OPTIMAL).src_access_mask(raw::AccessFlags::empty()));
        let corner = |w: u32, h: u32| [raw::Offset3D::default(), raw::Offset3D { x: w as i32, y: h as i32, z: 1 }];
        let region = raw::ImageBlit { src_subresource: FIRST, src_offsets: corner(s.source.0, s.source.1), dst_subresource: FIRST, dst_offsets: corner(extent.width, extent.height) };
        let filter = if s.source == (extent.width, extent.height) { raw::Filter::NEAREST } else { raw::Filter::LINEAR };
        // The buffer is in the present state, whose layout is GENERAL (`work`'s rule).
        d.cmd_blit_image(s.list, source.image(), raw::ImageLayout::GENERAL, target, raw::ImageLayout::TRANSFER_DST_OPTIMAL, &[region], filter);
        if let Some(b) = &back {
            barrier(moved(raw::ImageLayout::TRANSFER_DST_OPTIMAL, raw::ImageLayout::TRANSFER_SRC_OPTIMAL));
            d.cmd_copy_image_to_buffer(s.list, target, raw::ImageLayout::TRANSFER_SRC_OPTIMAL, b.raw(), &[raw::BufferImageCopy::default().image_subresource(FIRST).image_extent(raw::Extent3D { width: extent.width, height: extent.height, depth: 1 })]);
            barrier(moved(raw::ImageLayout::TRANSFER_SRC_OPTIMAL, raw::ImageLayout::PRESENT_SRC_KHR));
        } else {
            barrier(moved(raw::ImageLayout::TRANSFER_DST_OPTIMAL, raw::ImageLayout::PRESENT_SRC_KHR));
        }
        d.end_command_buffer(s.list).map_err(|e| fail("end", e))?;
        engine.submit(&[s.list], &[(s.acquired, raw::PipelineStageFlags::ALL_COMMANDS)], &[s.copied], s.done);
        engine.removed().map_err(|e| e.message())?;
        s.pending = true;
        if let Some(b) = &back {
            // The picture as it is handed over: read once the card has written it.
            while let Err(e) = d.wait_for_fences(&[s.done], true, 1_000_000_000) {
                if e != raw::Result::TIMEOUT {
                    return Err(fail("the wait for the present's copy", e));
                }
            }
            let at = b.address().map_err(|e| e.message())? as *const u8;
            s.captured = Some(Captured { width: extent.width, height: extent.height, format: chain.format, bytes: std::slice::from_raw_parts(at, extent.width as usize * extent.height as usize * 4).to_vec() });
            s.capture = false;
        }
        match card.present(chain, index, s.copied)? {
            vk::Shown::Ok { stale } => s.stale |= stale,
            vk::Shown::OutOfDate => s.stale = true,
        }
        s.presents = s.presents.wrapping_add(1);
    }
    Ok(())
}

impl Drop for Chain {
    fn drop(&mut self) {
        // The queue's thread may still be in a present of this chain only while a call of
        // ours waits for it, so none is; the card finishes what it was given, then all goes.
        if let Ok(e) = crate::work::engine() {
            e.settle();
        }
        let s = locked(&self.shown);
        let d = &self.card.device;
        unsafe {
            if let Some(c) = &s.chain {
                self.card.destroy_chain(c);
            }
            self.card.destroy_surface(s.surface);
            d.destroy_semaphore(s.acquired, None);
            d.destroy_semaphore(s.copied, None);
            d.destroy_fence(s.done, None);
            d.destroy_command_pool(s.pool, None);
            if self.waitable != 0 {
                win::files::CloseHandle(self.waitable);
            }
        }
    }
}
