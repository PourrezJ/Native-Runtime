//! Direct3D 12's queries over Vulkan's: a query heap is a Vulkan query pool, and a list's
//! BeginQuery, EndQuery and ResolveQueryData are Vulkan's query commands in its command buffer.
//!
//! - Timestamps (D3D12_QUERY_HEAP_TYPE_TIMESTAMP, and COPY_QUEUE_TIMESTAMP: every Direct3D queue
//!   here runs on the card's one Vulkan queue, which copies too): a query is a timestamp the card
//!   writes once everything recorded before it is done (vkCmdWriteTimestamp at the bottom of the
//!   pipeline). Its ticks are the card's own, `GetTimestampFrequency` of them a second (from
//!   Vulkan's timestampPeriod); a queue that keeps no timestamps (timestampValidBits 0) has no
//!   timestamp heap (DXGI_ERROR_UNSUPPORTED).
//! - Occlusion (D3D12_QUERY_HEAP_TYPE_OCCLUSION): a query counts the samples that pass between
//!   its BeginQuery and EndQuery (vkCmdBeginQuery, precise where the card counts exactly, which
//!   is told once on the error stream where it does not). Draws are not yet written over Vulkan,
//!   so every count is that of no draw: 0.
//! - Vulkan asks a query to be reset before it is used again, Direct3D does not: the queries a
//!   recording uses are reset by a command buffer of its own that the card runs right before
//!   the list (`List::query_used`; a reset among the list's work stopped the whole card there),
//!   and a query used twice in one recording is reset again before its second use. A pool is made with every query
//!   written once (a timestamp; an occlusion query of nothing, 0), so that a query resolved
//!   before the game ever issued it has a value to give, where Vulkan's wait for it would hold
//!   the card for ever (Direct3D calls that value undefined).
//! - ResolveQueryData: the values, 64 bits each, copied into a buffer at an offset on 8 bytes
//!   (vkCmdCopyQueryPoolResults, waiting for each to be written: its WAIT flag holds the copy
//!   until each query is, with no barrier before it, as the public vkd3d-proton records it; a
//!   barrier over every stage there stopped the whole card at each resolve), the copy a transfer
//!   in Direct3D's copy scope (the caller's barriers order the buffer's other uses, as for any
//!   copy), and its writes made visible to every later stage and to the processor's reads.
//!
//! NOT YET WRITTEN (E_NOTIMPL by name at CreateQueryHeap, or said once at a list's call):
//! pipeline and stream-output statistics, video decode statistics; the 0-or-1 answer of a
//! binary occlusion query (Vulkan gives a count, and turning it into 0 or 1 needs a program).

use crate::core::{Error, Result};
use crate::Win32::Foundation::E_INVALIDARG;
use crate::Win32::Graphics::Direct3D12::*;
use std::sync::Arc;
use vk::ash::vk as raw;

/// A query heap on the card: its Vulkan pool and what kind of queries it holds.
pub(crate) struct Pool {
    card: Arc<vk::Card>,
    pub(crate) pool: raw::QueryPool,
    pub(crate) timestamps: bool,
    pub(crate) count: u32,
}

impl Pool {
    /// A query heap of `desc` on the card (the module's text says which types are written).
    pub(crate) fn new(card: &Arc<vk::Card>, desc: &D3D12_QUERY_HEAP_DESC) -> Result<Pool> {
        let timestamps = match desc.Type.0 {
            0 => false,
            1 | 5 => true,
            2 => return Err(Error::not_yet("ID3D12Device::CreateQueryHeap of pipeline statistics")),
            3 => return Err(Error::not_yet("ID3D12Device::CreateQueryHeap of stream-output statistics")),
            4 => return Err(Error::not_yet("ID3D12Device::CreateQueryHeap of video decode statistics")),
            7 => return Err(Error::not_yet("ID3D12Device::CreateQueryHeap of pipeline statistics (the newer form)")),
            t => return Err(Error::new(E_INVALIDARG, format!("CreateQueryHeap: query heap type {t} is none Direct3D has"))),
        };
        if desc.Count == 0 || desc.NodeMask > 1 {
            return Err(Error::new(E_INVALIDARG, format!("CreateQueryHeap: {} queries on node mask {:#x} is no query heap Direct3D makes", desc.Count, desc.NodeMask)));
        }
        if timestamps && card.facts().timestamp_bits == 0 {
            return Err(Error::new(crate::card::DXGI_ERROR_UNSUPPORTED, format!("CreateQueryHeap: {}'s queue keeps no timestamps (timestampValidBits 0)", card.name())));
        }
        if !timestamps && !card.facts().occlusion_query_precise {
            static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
                eprintln!("facade: {} counts occlusion samples inexactly (no occlusionQueryPrecise): a query where samples passed may answer any count but 0", card.name());
            }
        }
        let d = &card.device;
        let info = raw::QueryPoolCreateInfo::default().query_type(if timestamps { raw::QueryType::TIMESTAMP } else { raw::QueryType::OCCLUSION }).query_count(desc.Count);
        let pool = unsafe { d.create_query_pool(&info, None) }.map_err(|e| crate::card::failed(format!("vk: a query pool: {e:?}")))?;
        vk::census::made(vk::census::Kind::QueryPool, 1);
        let made = Pool { card: card.clone(), pool, timestamps, count: desc.Count };
        // Every query written once (the module's text says why), and waited for.
        let precise = made.precise(D3D12_QUERY_TYPE_OCCLUSION);
        card.run(|cb| unsafe {
            d.cmd_reset_query_pool(cb, pool, 0, desc.Count);
            for i in 0..desc.Count {
                if timestamps {
                    d.cmd_write_timestamp(cb, raw::PipelineStageFlags::BOTTOM_OF_PIPE, pool, i);
                } else {
                    d.cmd_begin_query(cb, pool, i, precise);
                    d.cmd_end_query(cb, pool, i);
                }
            }
        })
        .map_err(crate::card::failed)?;
        Ok(made)
    }

    /// The flags an occlusion query of Direct3D's `ty` is begun with: precise for a count
    /// where the card counts exactly.
    fn precise(&self, ty: D3D12_QUERY_TYPE) -> raw::QueryControlFlags {
        if ty.0 == 0 && self.card.facts().occlusion_query_precise { raw::QueryControlFlags::PRECISE } else { raw::QueryControlFlags::empty() }
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        // As Direct3D asks, the card is done with what used the heap before it is let go.
        unsafe { self.card.device.destroy_query_pool(self.pool, None) };
        vk::census::gone(vk::census::Kind::QueryPool, 1);
    }
}

/// The pool behind a query heap; None for a record with nothing on the card.
fn pool_of(heap: &ID3D12QueryHeap) -> Option<&Pool> {
    match &heap.0.kind {
        crate::object::Kind::QueryHeap { pool, .. } => pool.as_ref(),
        _ => None,
    }
}

/// Whether query `index` of `heap` exists and is of a type the heap holds, else said (Direct3D
/// drops such a call with an error from its debug layer).
fn fits(call: &str, pool: &Pool, ty: D3D12_QUERY_TYPE, first: u32, count: u32) -> bool {
    let typed = match ty.0 {
        0 | 1 => !pool.timestamps,
        2 => pool.timestamps,
        _ => false,
    };
    let inside = first.checked_add(count).is_some_and(|end| end <= pool.count);
    if !typed || !inside {
        eprintln!("facade: {call} of queries {first}..+{count} of type {} on a heap of {} {} queries: left out", ty.0, pool.count, if pool.timestamps { "timestamp" } else { "occlusion" });
    }
    typed && inside
}

impl crate::work::List {
    /// BeginQuery: an occlusion query starts counting (a timestamp has no beginning: left out).
    pub(crate) fn begin_query(&self, heap: &ID3D12QueryHeap, ty: D3D12_QUERY_TYPE, index: u32) {
        let Some(p) = pool_of(heap) else { return };
        if ty.0 == 2 || !fits("BeginQuery", p, ty, index, 1) {
            if ty.0 == 2 {
                eprintln!("facade: BeginQuery of a timestamp, which has no beginning: left out");
            }
            return;
        }
        let flags = p.precise(ty);
        crate::census::hit(&crate::census::OCCLUSION);
        let first = self.query_used(p.pool, index);
        self.record(|card, cb| unsafe {
            if !first {
                card.device.cmd_reset_query_pool(cb, p.pool, index, 1);
            }
            card.device.cmd_begin_query(cb, p.pool, index, flags);
        });
    }

    /// EndQuery: an occlusion query stops counting; a timestamp is written once all the work
    /// recorded before it is done.
    pub(crate) fn end_query(&self, heap: &ID3D12QueryHeap, ty: D3D12_QUERY_TYPE, index: u32) {
        let Some(p) = pool_of(heap) else { return };
        if !fits("EndQuery", p, ty, index, 1) {
            return;
        }
        crate::census::hit(if p.timestamps { &crate::census::TIMESTAMPS } else { &crate::census::OCCLUSION });
        if p.timestamps {
            // Reset by the list's prologue (`List::query_used`); written where the list is, in
            // its rendering scope too (a timestamp does not end it).
            if self.query_used(p.pool, index) {
                self.record_here(|card, cb| unsafe { card.device.cmd_write_timestamp(cb, raw::PipelineStageFlags::BOTTOM_OF_PIPE, p.pool, index) });
            } else {
                self.record(|card, cb| unsafe {
                    card.device.cmd_reset_query_pool(cb, p.pool, index, 1);
                    card.device.cmd_write_timestamp(cb, raw::PipelineStageFlags::BOTTOM_OF_PIPE, p.pool, index);
                });
            }
        } else {
            self.record(|card, cb| unsafe { card.device.cmd_end_query(cb, p.pool, index) });
        }
    }

    /// ResolveQueryData: `count` queries' values from `first`, 64 bits each, into `buffer` at
    /// `offset` (a multiple of 8), as the module's text says.
    pub(crate) fn resolve_queries(&self, heap: &ID3D12QueryHeap, ty: D3D12_QUERY_TYPE, first: u32, count: u32, buffer: &ID3D12Resource, offset: u64) {
        let Some(p) = pool_of(heap) else { return };
        if !fits("ResolveQueryData", p, ty, first, count) || count == 0 {
            return;
        }
        if ty.0 == 1 {
            return crate::work::owed!("ID3D12GraphicsCommandList::ResolveQueryData of binary occlusion queries (Vulkan counts samples; 0 or 1 needs a program)");
        }
        let Some(b) = buffer.buffer() else {
            return eprintln!("facade: ResolveQueryData into a resource that is no buffer on the card: left out");
        };
        let size = unsafe { buffer.GetDesc() }.Width;
        if offset % 8 != 0 || offset + 8 * count as u64 > size {
            return eprintln!("facade: ResolveQueryData of {count} queries at offset {offset:#x} of a buffer of {size:#x} bytes (on 8 bytes, inside it): left out");
        }
        let all = raw::AccessFlags::MEMORY_READ | raw::AccessFlags::MEMORY_WRITE;
        crate::census::hit(&crate::census::RESOLVES);
        crate::census::hit(&crate::census::NARROW_BARRIERS);
        self.record(|card, cb| unsafe {
            let d = &card.device;
            if crate::work::barriers_full() {
                d.cmd_pipeline_barrier(cb, raw::PipelineStageFlags::ALL_COMMANDS, raw::PipelineStageFlags::TRANSFER, raw::DependencyFlags::empty(), &[raw::MemoryBarrier::default().src_access_mask(all).dst_access_mask(all)], &[], &[]);
            }
            d.cmd_copy_query_pool_results(cb, p.pool, first, count, b.raw(), offset, 8, raw::QueryResultFlags::TYPE_64 | raw::QueryResultFlags::WAIT);
            d.cmd_pipeline_barrier(cb, raw::PipelineStageFlags::TRANSFER, raw::PipelineStageFlags::ALL_COMMANDS | raw::PipelineStageFlags::HOST, raw::DependencyFlags::empty(), &[raw::MemoryBarrier::default().src_access_mask(raw::AccessFlags::TRANSFER_WRITE).dst_access_mask(all | raw::AccessFlags::HOST_READ)], &[], &[]);
        });
    }
}

/// GetTimestampFrequency: the card's timestamp ticks a second, from Vulkan's timestampPeriod
/// (nanoseconds a tick), rounded to a whole number. DXGI_ERROR_UNSUPPORTED where the queue keeps
/// no timestamps.
pub(crate) fn frequency(card: &vk::Card) -> Result<u64> {
    let f = card.facts();
    if f.timestamp_bits == 0 || f.timestamp_period <= 0.0 {
        return Err(Error::new(crate::card::DXGI_ERROR_UNSUPPORTED, format!("GetTimestampFrequency: {}'s queue keeps no timestamps", card.name())));
    }
    Ok((1e9 / f.timestamp_period as f64).round() as u64)
}

/// GetClockCalibration: the card's timestamp and the processor's (QueryPerformanceCounter's,
/// which here is the monotonic clock in 100 ns units) at one moment, through
/// VK_EXT_calibrated_timestamps. DXGI_ERROR_UNSUPPORTED, with the reason, on a card that
/// cannot read the two together.
pub(crate) fn calibration(card: &vk::Card) -> Result<(u64, u64)> {
    let (gpu, monotonic_ns, _) = card.calibrated().map_err(|e| Error::new(crate::card::DXGI_ERROR_UNSUPPORTED, format!("GetClockCalibration: {e}")))?;
    Ok((gpu, monotonic_ns / 100))
}
