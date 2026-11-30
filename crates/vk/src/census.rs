//! What lives on the card, by kind: a census to find what grows.
//!
//! - Live objects (`made`, `gone`): each place this workspace makes or destroys a Vulkan object
//!   tells the census, so the number alive of each kind can be read at any time (`live`).
//! - The driver's memory report (`ONYX_VK_MEMORY_REPORT=1`, VK_EXT_device_memory_report): the
//!   driver tells each piece of device memory it allocates or frees, with the kind of object it
//!   is for (where a driver reports its own, its command streams, programs and pools too); the
//!   bytes and pieces alive are kept by that kind and by heap (`reported_now`). Off, the
//!   extension is not turned on and nothing is counted. (Mesa 26.1's RADV reports only the
//!   memory made by vkAllocateMemory, not its own command streams or programs: run k-census.
//!   Its own is the card's use less what `Card::allocated` counts.)

use ash::vk;
use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

/// The kinds of object counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Memory,
    Buffer,
    Image,
    ImageView,
    BufferView,
    Sampler,
    ShaderModule,
    Pipeline,
    PipelineLayout,
    SetLayout,
    DescriptorPool,
    QueryPool,
    CommandPool,
    CommandBuffer,
    Fence,
    Semaphore,
}

const KINDS: [(Kind, &str); 16] = [
    (Kind::Memory, "memory objects"),
    (Kind::Buffer, "buffers"),
    (Kind::Image, "images"),
    (Kind::ImageView, "image views"),
    (Kind::BufferView, "buffer views"),
    (Kind::Sampler, "samplers"),
    (Kind::ShaderModule, "shader modules"),
    (Kind::Pipeline, "pipelines"),
    (Kind::PipelineLayout, "pipeline layouts"),
    (Kind::SetLayout, "descriptor set layouts"),
    (Kind::DescriptorPool, "descriptor pools"),
    (Kind::QueryPool, "query pools"),
    (Kind::CommandPool, "command pools"),
    (Kind::CommandBuffer, "command buffers"),
    (Kind::Fence, "fences"),
    (Kind::Semaphore, "semaphores"),
];

static LIVE: [AtomicI64; 16] = [const { AtomicI64::new(0) }; 16];
static MADE: [AtomicU64; 16] = [const { AtomicU64::new(0) }; 16];

fn at(k: Kind) -> usize {
    KINDS.iter().position(|(x, _)| *x == k).expect("every kind is listed")
}

/// `n` objects of `kind` made.
pub fn made(kind: Kind, n: u64) {
    LIVE[at(kind)].fetch_add(n as i64, Relaxed);
    MADE[at(kind)].fetch_add(n, Relaxed);
}

/// `n` objects of `kind` destroyed.
pub fn gone(kind: Kind, n: u64) {
    LIVE[at(kind)].fetch_sub(n as i64, Relaxed);
}

/// The number alive of one kind now.
pub fn alive(kind: Kind) -> i64 {
    LIVE[at(kind)].load(Relaxed)
}

/// Each kind: (its name, alive now, made since the start).
pub fn live() -> Vec<(&'static str, i64, u64)> {
    KINDS.iter().enumerate().map(|(i, (_, name))| (*name, LIVE[i].load(Relaxed), MADE[i].load(Relaxed))).collect()
}

// ---- The driver's memory report. ----

/// `ONYX_VK_MEMORY_REPORT=1`: the driver's memory report is asked for (read once).
pub fn report_asked() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("ONYX_VK_MEMORY_REPORT").as_deref() == Ok("1"))
}

#[derive(Default)]
struct Report {
    /// Each live piece by the driver's id: (object kind, heap, bytes).
    pieces: HashMap<u64, (vk::ObjectType, u32, u64)>,
    /// By (object kind, heap): (bytes alive, pieces alive, pieces made).
    by: HashMap<(vk::ObjectType, u32), (u64, u64, u64)>,
    failed: u64,
}

static REPORT: Mutex<Option<Report>> = Mutex::new(None);

fn take(f: impl FnOnce(&mut Report)) {
    let mut r = REPORT.lock().unwrap_or_else(|e| e.into_inner());
    f(r.get_or_insert_with(Default::default))
}

/// The driver's call for each event (VkDeviceMemoryReportCallbackDataEXT).
pub(crate) unsafe extern "system" fn reported(data: *const vk::DeviceMemoryReportCallbackDataEXT<'_>, _user: *mut std::ffi::c_void) {
    let Some(d) = (unsafe { data.as_ref() }) else { return };
    use vk::DeviceMemoryReportEventTypeEXT as E;
    take(|r| match d.ty {
        E::ALLOCATE | E::IMPORT => {
            if let Some(old) = r.pieces.insert(d.memory_object_id, (d.object_type, d.heap_index, d.size)) {
                // An id given again before its free was seen: the old piece is taken as gone.
                if let Some(b) = r.by.get_mut(&(old.0, old.1)) {
                    b.0 = b.0.saturating_sub(old.2);
                    b.1 = b.1.saturating_sub(1);
                }
            }
            let b = r.by.entry((d.object_type, d.heap_index)).or_default();
            b.0 += d.size;
            b.1 += 1;
            b.2 += 1;
        }
        E::FREE | E::UNIMPORT => {
            if let Some(old) = r.pieces.remove(&d.memory_object_id) {
                if let Some(b) = r.by.get_mut(&(old.0, old.1)) {
                    b.0 = b.0.saturating_sub(old.2);
                    b.1 = b.1.saturating_sub(1);
                }
            }
        }
        E::ALLOCATION_FAILED => r.failed += 1,
        _ => {}
    });
}

/// The driver's memory alive, by the kind of object it is for and its heap: (kind, heap, bytes
/// alive, pieces alive, pieces made), the most bytes first; and the allocations that failed.
/// Empty when the report is off.
pub fn reported_now() -> (Vec<(vk::ObjectType, u32, u64, u64, u64)>, u64) {
    let r = REPORT.lock().unwrap_or_else(|e| e.into_inner());
    let Some(r) = r.as_ref() else { return (Vec::new(), 0) };
    let mut v: Vec<_> = r.by.iter().map(|(&(k, h), &(b, n, m))| (k, h, b, n, m)).collect();
    v.sort_by(|a, b| b.2.cmp(&a.2));
    (v, r.failed)
}

/// A short name of a Vulkan object kind, for the report's lines.
pub fn kind_name(k: vk::ObjectType) -> String {
    use vk::ObjectType as O;
    match k {
        O::UNKNOWN => "unknown (driver's own)".into(),
        O::DEVICE => "device".into(),
        O::QUEUE => "queue".into(),
        O::COMMAND_BUFFER => "command buffer".into(),
        O::COMMAND_POOL => "command pool".into(),
        O::DEVICE_MEMORY => "device memory".into(),
        O::BUFFER => "buffer".into(),
        O::IMAGE => "image".into(),
        O::PIPELINE => "pipeline".into(),
        O::PIPELINE_CACHE => "pipeline cache".into(),
        O::SHADER_MODULE => "shader module".into(),
        O::DESCRIPTOR_POOL => "descriptor pool".into(),
        O::DESCRIPTOR_SET => "descriptor set".into(),
        O::QUERY_POOL => "query pool".into(),
        O::FENCE => "fence".into(),
        O::SEMAPHORE => "semaphore".into(),
        O::EVENT => "event".into(),
        O::SAMPLER => "sampler".into(),
        O::IMAGE_VIEW => "image view".into(),
        O::BUFFER_VIEW => "buffer view".into(),
        O::PIPELINE_LAYOUT => "pipeline layout".into(),
        O::DESCRIPTOR_SET_LAYOUT => "descriptor set layout".into(),
        O::SWAPCHAIN_KHR => "swap chain".into(),
        o => format!("{o:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_made_and_destroyed_counts_alive_and_made() {
        let (a, m) = (alive(Kind::QueryPool), live().iter().find(|x| x.0 == "query pools").unwrap().2);
        made(Kind::QueryPool, 3);
        gone(Kind::QueryPool, 2);
        assert_eq!(alive(Kind::QueryPool) - a, 1);
        assert_eq!(live().iter().find(|x| x.0 == "query pools").unwrap().2 - m, 3);
        gone(Kind::QueryPool, 1);
    }
}
