//! The card through Vulkan, with no Direct3D 12 between: the first brick of the native Linux
//! back end. It builds for Linux and for Windows alike and depends on no other crate here.
//!
//! What is here: the card is opened (`Card::open`), and its memory can be mapped at an address
//! we choose (`Card::map_at`, VK_EXT_map_memory_placed). That second thing is the memory model's
//! premise on Linux: a game GPU address is the processor address of the same bytes, so the
//! card's memory must sit at the address the game was given. On Windows the runtime gets there
//! by fencing the address space around the driver's own mapping; here the driver is told.
//!
//! `ONYX_VK_CARD=<part of a name>` picks the card; unset, the discrete card with the most
//! memory of its own, else whatever there is (a software renderer included).
//!
//! Beside that: what the card is and can do, read once (`Facts`); its memory by kind (`Place`),
//! allocated, mapped, measured (`budget`) and taken from the processor's own (`import_host`,
//! VK_EXT_external_memory_host); and buffers of any use with their card address
//! (VK_KHR_buffer_device_address); what the card says of a format; the one queue shared by
//! every caller under a lock (`submit`); the device made with every feature of Vulkan 1.0 to
//! 1.3 the card has (geometry programs, clip and cull distances, the level clamp of a sample,
//! 64-bit integers...) and the extensions draws use (`Enabled`: push descriptors, mutable
//! descriptors, robustness 2, mesh programs, custom border colours, 64-bit image atomics...); and a window's surface with its swap chain
//! (VK_KHR_surface, VK_KHR_xlib_surface, VK_KHR_swapchain: `xlib_surface`, `chain`, `acquire`,
//! `present`). The Direct3D 12 names of the Linux build (`crates/facade`) are answered with these.

/// Vulkan's own names, for a caller that records commands itself (`Card::run`) or holds the
/// handles this crate gives.
pub use ash;
use ash::vk;
use std::ffi::{c_void, CStr};
use std::sync::atomic::{AtomicU64, Ordering};

pub type Res<T> = Result<T, String>;

fn said<T>(what: &str, r: Result<T, vk::Result>) -> Res<T> {
    r.map_err(|e| format!("vk: {what}: {e:?}"))
}

/// An opened card: one device, one queue that draws, computes and copies.
pub struct Card {
    _entry: ash::Entry,
    instance: ash::Instance,
    physical: vk::PhysicalDevice,
    pub device: ash::Device,
    /// The one queue. Vulkan lets one thread at a time use a queue: every use of it goes
    /// through `submit`, `run`, `acquire`'s partner `present`, or holds `queue_lock` itself.
    pub queue: vk::Queue,
    queue_lock: std::sync::Mutex<()>,
    pub family: u32,
    memory: vk::PhysicalDeviceMemoryProperties,
    name: String,
    /// VK_KHR_map_memory2 with VK_EXT_map_memory_placed, when the card has both and can also
    /// end a mapping leaving its range reserved (memoryUnmapReserve): only then can a mapping
    /// take a held range's place and give it back held.
    placed: Option<ash::khr::map_memory2::Device>,
    /// The line a placed mapping's address and size sit on (the card's own answer).
    placed_alignment: u64,
    facts: Facts,
    /// VK_EXT_external_memory_host when the card has it, with the line an imported range sits on.
    host: Option<(ash::ext::external_memory_host::Device, u64)>,
    /// VK_KHR_external_memory_fd with VK_EXT_external_memory_dma_buf when the card has both:
    /// memory behind a dma-buf descriptor can be imported (`import_dmabuf`, `import_memfd`).
    dmabuf: Option<ash::khr::external_memory_fd::Device>,
    /// VK_EXT_memory_budget is there: the heaps' budget and use can be asked.
    budget: bool,
    /// The memory types a buffer made by `buffer` may be bound to (the card's answer for one).
    buffer_types: u32,
    /// VK_KHR_surface and VK_KHR_xlib_surface, when the system's Vulkan has both: a window's surface can be made.
    surface: Option<(ash::khr::surface::Instance, ash::khr::xlib_surface::Instance)>,
    /// VK_KHR_swapchain, when the card has it (and surfaces can be made): pictures can be shown.
    swapchain: Option<ash::khr::swapchain::Device>,
    /// VK_EXT_calibrated_timestamps, when the card has it with the device's and the monotonic
    /// clock's domains: the two clocks read at one moment (`calibrated`).
    calibration: Option<ash::ext::calibrated_timestamps::Device>,
    /// Bytes allocated through `allocate_type` and `import_host` and not yet given to `free`,
    /// by heap: what `budget` says is in use on a card that cannot say it itself.
    in_use: [AtomicU64; vk::MAX_MEMORY_HEAPS],
    /// What draws and dispatches use beyond Vulkan 1.3, turned on where the card has it.
    enabled: Enabled,
    /// VK_KHR_push_descriptor's calls, when it is on.
    pub push: Option<ash::khr::push_descriptor::Device>,
    /// VK_EXT_mesh_shader's calls, when it is on.
    pub mesh: Option<ash::ext::mesh_shader::Device>,
    /// VK_EXT_device_fault's call, when it is on: what a lost device says of its loss.
    fault: Option<ash::ext::device_fault::Device>,
    /// VK_AMD_buffer_marker's call, when the card has it: a value written into a buffer when
    /// the card reaches a point of a command buffer (a diagnostic's breadcrumbs).
    pub marker: Option<ash::amd::buffer_marker::Device>,
    /// The messenger the driver's address-binding reports come to (`bindings`), when on.
    messenger: Option<(ash::ext::debug_utils::Instance, vk::DebugUtilsMessengerEXT)>,
    /// The card's limits (VkPhysicalDeviceLimits), as read when it was opened.
    pub limits: vk::PhysicalDeviceLimits,
    /// A timeline semaphore that orders sparse binds among the queue's submissions
    /// (`bind_sparse`), and its last value; None without timeline semaphores or sparse binding.
    order: Option<(vk::Semaphore, std::sync::Mutex<u64>)>,
    /// A queue of its own, on another family where the card has one, whose tiny submission
    /// waits until the card's address map holds every range made before it (`settle_addresses`).
    settle: Option<Settle>,
    /// Card address ranges made (memory given an address, sparse resources made), and how many
    /// of them the address map is known to hold (`settle_addresses`).
    made: AtomicU64,
    settled: AtomicU64,
}

/// Settles waited for (`Card::settle_addresses_to`, before a descriptor of a range made since is
/// written), the microseconds the waits took in all, and the longest.
pub static SETTLES: AtomicU64 = AtomicU64::new(0);
pub static SETTLE_US: AtomicU64 = AtomicU64::new(0);
pub static SETTLE_MAX_US: AtomicU64 = AtomicU64::new(0);
/// Of the settles a wait found not yet done: how long after its submission each was seen done,
/// in buckets of under 0.25, 1, 4, 16 and 64 ms and longer (`SETTLE_BUCKETS`).
pub static SETTLE_LATENCY: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
pub const SETTLE_BUCKETS: [f64; 5] = [0.25, 1.0, 4.0, 16.0, 64.0];

/// `Card::settle`'s queue, its one command buffer (a fill of four bytes of its own buffer, made
/// for submissions that overlap), and a timeline semaphore each submission raises to its number;
/// behind the lock, the settles submitted: (number, the count of ranges made when it was
/// submitted), the oldest first, those known done let go.
struct Settle {
    queue: vk::Queue,
    pool: vk::CommandPool,
    cb: vk::CommandBuffer,
    timeline: vk::Semaphore,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    lock: std::sync::Mutex<SettleState>,
}

#[derive(Default)]
struct SettleState {
    /// The last settle's number (0: none yet).
    last: u64,
    /// Settles submitted and not known done: (number, ranges made when submitted, when).
    pending: std::collections::VecDeque<(u64, u64, std::time::Instant)>,
}

/// What the device was made with, for draws and dispatches: each is on only where the card
/// has it (`Card::open` turns on every feature of Vulkan 1.0 to 1.3 the card has, and these).
#[derive(Clone, Copy, Debug, Default)]
pub struct Enabled {
    /// VK_KHR_push_descriptor: a set written into the command buffer itself (the root's
    /// constants and views), with at most this many descriptors.
    pub push_descriptors: u32,
    /// VK_EXT_mutable_descriptor_type: one binding whose descriptors are each of any kind of
    /// view (a Direct3D view heap's slots).
    pub mutable: bool,
    /// VK_EXT_robustness2: out-of-range reads give zeros and descriptors may be null, as
    /// Direct3D's do.
    pub robust2: bool,
    pub null_descriptor: bool,
    /// VK_EXT_mesh_shader's mesh and task programs.
    pub mesh: bool,
    pub task: bool,
    /// VK_EXT_custom_border_color (without a format).
    pub custom_border: bool,
    /// VK_EXT_dynamic_rendering_unused_attachments: a pipeline may name a colour format where
    /// no target is bound.
    pub unused_attachments: bool,
    /// VK_KHR_fragment_shader_barycentric.
    pub barycentric: bool,
    /// VK_KHR_vertex_attribute_divisor (or its EXT form): instance data stepped every n
    /// instances, and n = 0.
    pub divisor: bool,
    pub divisor_zero: bool,
    /// VK_EXT_depth_clip_enable: depth clipping apart from clamping.
    pub depth_clip: bool,
    /// VK_EXT_conservative_rasterization.
    pub conservative: bool,
    /// The core features draws read: depth bounds, dual-source blending, logic operations,
    /// multi-draw indirect, indirect draw count, the shader stencil export extension.
    pub depth_bounds: bool,
    pub draw_indirect_count: bool,
    pub stencil_export: bool,
    /// VK_EXT_shader_image_atomic_int64: 64-bit atomics on R64_UINT storage pictures.
    pub image_int64_atomics: bool,
    /// VK_EXT_texel_buffer_alignment (promoted to Vulkan 1.3): a typed buffer view may start
    /// at the alignments of `Facts::texel_alignment` rather than minTexelBufferOffsetAlignment.
    pub texel_buffer_alignment: bool,
    /// VK_KHR_maintenance5: among its additions the one-channel alpha format
    /// VK_FORMAT_A8_UNORM_KHR (Direct3D's A8_UNORM, whose one channel is alpha when sampled,
    /// written, blended and cleared).
    pub maintenance5: bool,
    /// VK_KHR_maintenance8: among its additions, copies between a depth (or stencil) plane and
    /// a colour picture of a matching one-channel format (`depth_colour_copyable`), which
    /// Direct3D makes within a format family (D32_FLOAT and R32_FLOAT, D16_UNORM and R16_FLOAT).
    pub maintenance8: bool,
}

/// VkPhysicalDeviceMaintenance8FeaturesKHR, which the bindings of this crate's `ash` predate.
#[repr(C)]
struct Maintenance8Features {
    s_type: vk::StructureType,
    p_next: *mut c_void,
    maintenance8: vk::Bool32,
}
const MAINTENANCE8_FEATURES: vk::StructureType = vk::StructureType::from_raw(1_000_574_000);
const MAINTENANCE8_NAME: &CStr = c"VK_KHR_maintenance8";

/// Whether a depth plane of `depth` and a colour picture of `colour` may be copied one into the
/// other bit for bit with VK_KHR_maintenance8 (the specification's list of compatible
/// depth-stencil and colour formats: 32-bit depth and the 32-bit one-channel formats, 16-bit
/// depth and the 16-bit ones).
pub fn depth_colour_copyable(depth: vk::Format, colour: vk::Format) -> bool {
    use vk::Format as F;
    match depth {
        F::D32_SFLOAT | F::D32_SFLOAT_S8_UINT | F::X8_D24_UNORM_PACK32 | F::D24_UNORM_S8_UINT => matches!(colour, F::R32_SFLOAT | F::R32_SINT | F::R32_UINT),
        F::D16_UNORM | F::D16_UNORM_S8_UINT => matches!(colour, F::R16_SFLOAT | F::R16_UNORM | F::R16_SNORM | F::R16_UINT | F::R16_SINT),
        _ => false,
    }
}

/// What the card is and can do, read once when it is opened: Vulkan's own properties and
/// features, as plain values. What a caller derives from them (Direct3D's feature answers) is
/// the caller's; nothing here is a judgement.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub vendor_id: u32,
    pub device_id: u32,
    /// The Vulkan version the card speaks (VK_MAKE_API_VERSION).
    pub api_version: u32,
    /// A discrete card (its own memory), and a software renderer (the processor draws).
    pub discrete: bool,
    pub software: bool,
    /// The card's identifier, and Windows' locally unique one where the driver has one (on
    /// Linux, drivers usually have none).
    pub uuid: [u8; 16],
    pub luid: Option<[u8; 8]>,
    /// Vulkan 1.0's features.
    pub core: vk::PhysicalDeviceFeatures,
    /// Subgroups (Vulkan 1.1): the size, the stages and the operations; and the smallest and
    /// largest size a program may ask (Vulkan 1.3; 0 when the card is older).
    pub subgroup_size: u32,
    pub subgroup_stages: vk::ShaderStageFlags,
    pub subgroup_operations: vk::SubgroupFeatureFlags,
    pub min_subgroup_size: u32,
    pub max_subgroup_size: u32,
    /// The stages a pipeline may require a subgroup size of (Vulkan 1.3's
    /// requiredSubgroupSizeStages; empty when the card is older).
    pub required_subgroup_size_stages: vk::ShaderStageFlags,
    /// Typed buffer views' start (Vulkan 1.3's texel buffer alignment): for storage views and for
    /// uniform views, the alignment in bytes and whether a single texel's size suffices where
    /// smaller (zeros, false when the card is older).
    pub texel_alignment: [(u64, bool); 2],
    /// Vulkan 1.2's: a buffer's card address (enabled on the device when true), layer and
    /// viewport written by a vertex program, and arrays of descriptors indexed freely at run
    /// time, partly bound and updated after binding, for every kind of descriptor.
    pub buffer_device_address: bool,
    pub shader_output_layer: bool,
    pub shader_output_viewport_index: bool,
    pub descriptor_indexing: bool,
    /// How many update-after-bind descriptors all pools may hold together.
    pub max_update_after_bind_descriptors: u32,
    /// Vulkan 1.3's synchronization2 (stages, accesses and layouts given per barrier).
    pub synchronization2: bool,
    /// VK_EXT_mesh_shader's mesh and task programs.
    pub mesh_shader: bool,
    pub task_shader: bool,
    /// Ray tracing: VK_KHR_acceleration_structure, VK_KHR_ray_tracing_pipeline (and its
    /// indirect trace), VK_KHR_ray_query.
    pub acceleration_structure: bool,
    pub ray_tracing_pipeline: bool,
    pub trace_rays_indirect: bool,
    pub ray_query: bool,
    /// VK_EXT_shader_stencil_export: a fragment program writes the stencil reference.
    pub stencil_export: bool,
    /// How many descriptors of each kind one set updated after binding may hold (Vulkan 1.2's
    /// maxDescriptorSetUpdateAfterBind*; 0 when the card is older): sampled pictures, storage
    /// pictures, uniform buffers, storage buffers, samplers.
    pub max_set_sampled_images: u32,
    pub max_set_storage_images: u32,
    pub max_set_uniform_buffers: u32,
    pub max_set_storage_buffers: u32,
    pub max_set_samplers: u32,
    /// How many descriptors updated after binding one stage may reach through all its sets
    /// (maxPerStageUpdateAfterBindResources; 0 when the card is older).
    pub max_stage_update_after_bind: u32,
    /// The largest anisotropy a sampler may ask (maxSamplerAnisotropy).
    pub max_sampler_anisotropy: f32,
    /// Timestamps: how many of a timestamp's bits the queue writes (its family's
    /// timestampValidBits; 0: the queue keeps none), and the nanoseconds one tick is
    /// (timestampPeriod).
    pub timestamp_bits: u32,
    pub timestamp_period: f32,
    /// Occlusion queries that count samples exactly (occlusionQueryPrecise; enabled on the
    /// device when true). Without it a query may only say whether any sample passed.
    pub occlusion_query_precise: bool,
    /// The card's timestamps can be read together with the processor's monotonic clock
    /// (VK_EXT_calibrated_timestamps, with both the device and CLOCK_MONOTONIC domains;
    /// enabled on the device when true).
    pub calibrated_timestamps: bool,
    /// 16-bit floats in programs (Vulkan 1.2's shaderFloat16; enabled on the device when true).
    pub shader_float16: bool,
    /// Float controls (Vulkan 1.2): whether a program may declare the default rounding of
    /// 16-, 32- and 64-bit floats to nearest even (shaderRoundingModeRTEFloat16/32/64) and
    /// toward zero (shaderRoundingModeRTZFloat16/32/64), and which widths may have a mode of
    /// their own (roundingModeIndependence).
    pub rounding_rte: [bool; 3],
    pub rounding_rtz: [bool; 3],
    pub rounding_independence: vk::ShaderFloatControlsIndependence,
}

/// A window's swap chain: the pictures the system shows, their format and size, and whether
/// they can be copied from (for a test's read-back).
pub struct Chain {
    pub swapchain: vk::SwapchainKHR,
    pub images: Vec<vk::Image>,
    pub format: vk::Format,
    pub extent: vk::Extent2D,
    pub readable: bool,
    /// Shown without waiting for the display's refresh (IMMEDIATE or MAILBOX); else FIFO.
    pub immediate: bool,
    /// The present mode it was made with, and those the surface offered.
    pub mode: vk::PresentModeKHR,
    pub offered: Vec<vk::PresentModeKHR>,
}

/// How a chain's pictures are shown against the display's refresh: as the caller's sync
/// interval asks, or in a present mode chosen by name (`ONYX_PRESENT`, read by `facade`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pacing {
    /// `wait`: one refresh a picture (FIFO, which every surface has); else without waiting for
    /// the refresh where the surface can (IMMEDIATE, else MAILBOX), else FIFO.
    Interval { wait: bool },
    /// Exactly this mode; refused, by name, when the surface does not offer it.
    Chosen(vk::PresentModeKHR),
}

impl Pacing {
    /// The present mode this pacing takes among those a surface `offered`, or why there is none.
    pub fn mode(self, offered: &[vk::PresentModeKHR]) -> Res<vk::PresentModeKHR> {
        match self {
            Pacing::Interval { wait: true } => Ok(vk::PresentModeKHR::FIFO),
            Pacing::Interval { wait: false } => Ok([vk::PresentModeKHR::IMMEDIATE, vk::PresentModeKHR::MAILBOX].into_iter().find(|m| offered.contains(m)).unwrap_or(vk::PresentModeKHR::FIFO)),
            Pacing::Chosen(m) if offered.contains(&m) => Ok(m),
            Pacing::Chosen(m) => Err(format!("vk: the surface does not offer the present mode {} (it offers {})", mode_name(m), modes_named(offered))),
        }
    }
}

/// The present modes that can be chosen by name, with their names (Vulkan's, lower case).
const MODE_NAMES: [(&str, vk::PresentModeKHR); 4] = [("immediate", vk::PresentModeKHR::IMMEDIATE), ("mailbox", vk::PresentModeKHR::MAILBOX), ("fifo", vk::PresentModeKHR::FIFO), ("fifo-relaxed", vk::PresentModeKHR::FIFO_RELAXED)];

/// The present mode of a name (`immediate`, `mailbox`, `fifo`, `fifo-relaxed`), or why it is none.
pub fn mode_named(name: &str) -> Res<vk::PresentModeKHR> {
    MODE_NAMES.iter().find(|(n, _)| *n == name).map(|(_, m)| *m).ok_or_else(|| format!("vk: no present mode is named {name:?} (the names are {})", MODE_NAMES.map(|(n, _)| n).join(", ")))
}

/// A present mode's name (its number for one without a name here).
pub fn mode_name(mode: vk::PresentModeKHR) -> String {
    MODE_NAMES.iter().find(|(_, m)| *m == mode).map_or_else(|| format!("{mode:?}"), |(n, _)| n.to_string())
}

/// A device fault report in words: the driver's description, then each address (its kind,
/// and the range it lies in by the reported precision), then each vendor code.
pub fn fault_said(description: &str, addresses: &[vk::DeviceFaultAddressInfoEXT], vendors: &[vk::DeviceFaultVendorInfoEXT]) -> String {
    let mut out = if description.is_empty() { "no description".to_string() } else { description.to_string() };
    for a in addresses {
        let kind = match a.address_type {
            vk::DeviceFaultAddressTypeEXT::NONE => "no address",
            vk::DeviceFaultAddressTypeEXT::READ_INVALID => "a read of an invalid address",
            vk::DeviceFaultAddressTypeEXT::WRITE_INVALID => "a write to an invalid address",
            vk::DeviceFaultAddressTypeEXT::EXECUTE_INVALID => "running code at an invalid address",
            vk::DeviceFaultAddressTypeEXT::INSTRUCTION_POINTER_UNKNOWN => "an instruction pointer (fault unknown)",
            vk::DeviceFaultAddressTypeEXT::INSTRUCTION_POINTER_INVALID => "an instruction pointer (invalid instruction)",
            vk::DeviceFaultAddressTypeEXT::INSTRUCTION_POINTER_FAULT => "an instruction pointer (fault)",
            _ => "an address of an unknown kind",
        };
        // The precision is a power of two: the fault lies in the range of that size around the address.
        let size = a.address_precision.max(1).next_power_of_two();
        let low = a.reported_address & !(size - 1);
        out += &format!("; {kind} at {:#x} (in {low:#x}..{:#x})", a.reported_address, low + size);
    }
    for v in vendors {
        let d = v.description_as_c_str().ok().and_then(|c| c.to_str().ok()).unwrap_or("");
        out += &format!("; vendor fault {:#x} data {:#x}{}", v.vendor_fault_code, v.vendor_fault_data, if d.is_empty() { String::new() } else { format!(" ({d})") });
    }
    out
}

/// Present modes named, comma-separated.
pub fn modes_named(modes: &[vk::PresentModeKHR]) -> String {
    modes.iter().map(|m| mode_name(*m)).collect::<Vec<_>>().join(", ")
}

/// What `acquire` and `present` answer beside an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// Done; `stale`: the surface has changed (its size), and the chain should be made anew.
    Ok { stale: bool },
    /// Nothing done: the chain no longer fits the surface and must be made anew.
    OutOfDate,
}

/// A kind of memory asked of the card, by who reaches it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The card's own memory, which the processor need not reach (a type it cannot reach is
    /// preferred: the card's memory proper).
    Card,
    /// The card's own memory that the processor writes and reads directly.
    CardWritable,
    /// Memory the processor writes and the card reads: system memory where the card has a heap
    /// of it, else the card's own.
    System,
    /// As `System`, for memory the processor reads back: a type the processor caches is preferred.
    SystemCached,
}

/// What memory a buffer will be bound to, as Vulkan asks to be told when the buffer is made:
/// the card's own allocation, processor memory taken by address (`import_host`), or memory
/// behind a dma-buf descriptor (`import_dmabuf`, `import_memfd`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Import {
    No,
    Host,
    DmaBuf,
}

/// One of the card's memory heaps: its size, whether it is the card's own, and how much of it
/// this process may use and does use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeapUse {
    pub size: u64,
    pub device_local: bool,
    pub budget: u64,
    pub usage: u64,
}

/// A card as the choice sees it: (name, discrete, bytes of its own memory).
fn seen(instance: &ash::Instance, p: vk::PhysicalDevice) -> (String, bool, u64) {
    let props = unsafe { instance.get_physical_device_properties(p) };
    let mem = unsafe { instance.get_physical_device_memory_properties(p) };
    let own = mem.memory_heaps[..mem.memory_heap_count as usize].iter().filter(|h| h.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL)).map(|h| h.size).max().unwrap_or(0);
    let name = props.device_name_as_c_str().map(|c| c.to_string_lossy().into_owned()).unwrap_or_default();
    (name, props.device_type == vk::PhysicalDeviceType::DISCRETE_GPU, own)
}

/// The card to open among `cards`: the first whose name holds `want`; with no `want`, the
/// discrete one with the most memory, else the one with the most memory.
fn choose(cards: &[(String, bool, u64)], want: Option<&str>) -> Option<usize> {
    match want {
        Some(w) => cards.iter().position(|c| c.0.to_lowercase().contains(&w.to_lowercase())),
        None => (0..cards.len()).max_by_key(|&i| (cards[i].1, cards[i].2)),
    }
}

impl Card {
    pub fn open() -> Res<Card> {
        Self::open_named(std::env::var("ONYX_VK_CARD").ok().as_deref())
    }

    pub fn open_named(want: Option<&str>) -> Res<Card> {
        let entry = unsafe { ash::Entry::load() }.map_err(|e| format!("vk: no Vulkan loader on this system: {e}"))?;
        let app = vk::ApplicationInfo::default().application_name(c"onyx-win").api_version(vk::API_VERSION_1_3);
        // A window's surface needs two instance extensions; asked for where the system has both.
        let instance_has = unsafe { entry.enumerate_instance_extension_properties(None) }.unwrap_or_default();
        let surface_named = cfg!(target_os = "linux") && [ash::khr::surface::NAME, ash::khr::xlib_surface::NAME].iter().all(|n| instance_has.iter().any(|e| e.extension_name_as_c_str() == Ok(*n)));
        let mut instance_names = if surface_named { vec![ash::khr::surface::NAME.as_ptr(), ash::khr::xlib_surface::NAME.as_ptr()] } else { Vec::new() };
        // VK_EXT_debug_utils, for the driver's reports of the card addresses it binds
        // (`bindings`: what a faulting address was).
        let utils_named = instance_has.iter().any(|e| e.extension_name_as_c_str() == Ok(ash::ext::debug_utils::NAME));
        if utils_named {
            instance_names.push(ash::ext::debug_utils::NAME.as_ptr());
        }
        let instance = said("the instance", unsafe { entry.create_instance(&vk::InstanceCreateInfo::default().application_info(&app).enabled_extension_names(&instance_names), None) })?;
        let physicals = said("the cards' list", unsafe { instance.enumerate_physical_devices() })?;
        let cards: Vec<_> = physicals.iter().map(|&p| seen(&instance, p)).collect();
        let Some(i) = choose(&cards, want) else {
            let names: Vec<&str> = cards.iter().map(|c| c.0.as_str()).collect();
            unsafe { instance.destroy_instance(None) };
            return Err(format!("vk: no card named like {want:?} among {names:?}"));
        };
        let physical = physicals[i];
        let families = unsafe { instance.get_physical_device_queue_family_properties(physical) };
        let need = vk::QueueFlags::GRAPHICS | vk::QueueFlags::COMPUTE;
        let family = families.iter().position(|f| f.queue_flags.contains(need)).ok_or("vk: the card has no queue that draws and computes")? as u32;
        let have = said("the card's extensions", unsafe { instance.enumerate_device_extension_properties(physical) })?;
        let has = |n: &CStr| have.iter().any(|e| e.extension_name_as_c_str() == Ok(n));
        let props = unsafe { instance.get_physical_device_properties(physical) };
        let (v12, v13) = (props.api_version >= vk::API_VERSION_1_2, props.api_version >= vk::API_VERSION_1_3);
        let placed_named = has(ash::khr::map_memory2::NAME) && has(ash::ext::map_memory_placed::NAME);
        let (mesh_named, host_named) = (has(ash::ext::mesh_shader::NAME), has(ash::ext::external_memory_host::NAME));
        let dmabuf_named = has(ash::khr::external_memory_fd::NAME) && has(ash::ext::external_memory_dma_buf::NAME);
        let (accel_named, pipeline_named, query_named) = (has(ash::khr::acceleration_structure::NAME), has(ash::khr::ray_tracing_pipeline::NAME), has(ash::khr::ray_query::NAME));
        // The card's clock and the processor's monotonic one read together: the extension, and
        // both domains among those it calibrates.
        let calibrated_named = has(ash::ext::calibrated_timestamps::NAME) && {
            let domains = unsafe { ash::ext::calibrated_timestamps::Instance::new(&entry, &instance).get_physical_device_calibrateable_time_domains(physical) }.unwrap_or_default();
            domains.contains(&vk::TimeDomainEXT::DEVICE) && domains.contains(&vk::TimeDomainEXT::CLOCK_MONOTONIC)
        };

        // What the card can do: each structure is asked only where the card knows it (its
        // version, or the extension that defines it).
        let mut f11 = vk::PhysicalDeviceVulkan11Features::default();
        let mut f12 = vk::PhysicalDeviceVulkan12Features::default();
        let mut f13 = vk::PhysicalDeviceVulkan13Features::default();
        // The extensions draws use, each asked where the card names it.
        let (push_named, mutable_named, robust2_named) = (has(ash::khr::push_descriptor::NAME), has(ash::ext::mutable_descriptor_type::NAME), has(ash::ext::robustness2::NAME));
        let (border_named, unused_named, bary_named) = (has(ash::ext::custom_border_color::NAME), has(ash::ext::dynamic_rendering_unused_attachments::NAME), has(ash::khr::fragment_shader_barycentric::NAME));
        let divisor_khr = has(ash::khr::vertex_attribute_divisor::NAME);
        let divisor_named = divisor_khr || has(ash::ext::vertex_attribute_divisor::NAME);
        let (clip_named, conservative_named) = (has(ash::ext::depth_clip_enable::NAME), has(ash::ext::conservative_rasterization::NAME));
        let mut mutable = vk::PhysicalDeviceMutableDescriptorTypeFeaturesEXT::default();
        let mut robust2 = vk::PhysicalDeviceRobustness2FeaturesEXT::default();
        let mut border = vk::PhysicalDeviceCustomBorderColorFeaturesEXT::default();
        let mut unused = vk::PhysicalDeviceDynamicRenderingUnusedAttachmentsFeaturesEXT::default();
        let mut bary = vk::PhysicalDeviceFragmentShaderBarycentricFeaturesKHR::default();
        let mut divisor = vk::PhysicalDeviceVertexAttributeDivisorFeaturesKHR::default();
        let mut clip = vk::PhysicalDeviceDepthClipEnableFeaturesEXT::default();
        let int64_named = has(ash::ext::shader_image_atomic_int64::NAME);
        let tba_named = has(ash::ext::texel_buffer_alignment::NAME);
        let mut tba = vk::PhysicalDeviceTexelBufferAlignmentFeaturesEXT::default();
        let mut int64 = vk::PhysicalDeviceShaderImageAtomicInt64FeaturesEXT::default();
        let m5_named = v13 && has(ash::khr::maintenance5::NAME);
        let mut m5 = vk::PhysicalDeviceMaintenance5FeaturesKHR::default();
        let m8_named = v13 && has(MAINTENANCE8_NAME);
        let mut m8 = Maintenance8Features { s_type: MAINTENANCE8_FEATURES, p_next: std::ptr::null_mut(), maintenance8: vk::FALSE };
        let fault_named = has(ash::ext::device_fault::NAME);
        let marker_named = has(ash::amd::buffer_marker::NAME);
        let mut fault = vk::PhysicalDeviceFaultFeaturesEXT::default();
        let report_named = utils_named && has(ash::ext::device_address_binding_report::NAME);
        let mut report = vk::PhysicalDeviceAddressBindingReportFeaturesEXT::default();
        // The driver's memory report (`census`), asked only with ONYX_VK_MEMORY_REPORT=1.
        let memory_report_named = census::report_asked() && has(ash::ext::device_memory_report::NAME);
        let mut memory_report = vk::PhysicalDeviceDeviceMemoryReportFeaturesEXT::default();
        let mut placed_has = vk::PhysicalDeviceMapMemoryPlacedFeaturesEXT::default();
        let mut mesh = vk::PhysicalDeviceMeshShaderFeaturesEXT::default();
        let mut accel = vk::PhysicalDeviceAccelerationStructureFeaturesKHR::default();
        let mut pipeline = vk::PhysicalDeviceRayTracingPipelineFeaturesKHR::default();
        let mut query = vk::PhysicalDeviceRayQueryFeaturesKHR::default();
        let core = {
            let mut f = vk::PhysicalDeviceFeatures2::default();
            if v12 {
                f = f.push_next(&mut f11).push_next(&mut f12);
            }
            if mutable_named {
                f = f.push_next(&mut mutable);
            }
            if robust2_named {
                f = f.push_next(&mut robust2);
            }
            if border_named {
                f = f.push_next(&mut border);
            }
            if unused_named {
                f = f.push_next(&mut unused);
            }
            if bary_named {
                f = f.push_next(&mut bary);
            }
            if divisor_named {
                f = f.push_next(&mut divisor);
            }
            if clip_named {
                f = f.push_next(&mut clip);
            }
            if tba_named {
                f = f.push_next(&mut tba);
            }
            if int64_named {
                f = f.push_next(&mut int64);
            }
            if m5_named {
                f = f.push_next(&mut m5);
            }
            if fault_named {
                f = f.push_next(&mut fault);
            }
            if report_named {
                f = f.push_next(&mut report);
            }
            if memory_report_named {
                f = f.push_next(&mut memory_report);
            }
            if v13 {
                f = f.push_next(&mut f13);
            }
            if placed_named {
                f = f.push_next(&mut placed_has);
            }
            if mesh_named {
                f = f.push_next(&mut mesh);
            }
            if accel_named {
                f = f.push_next(&mut accel);
            }
            if pipeline_named {
                f = f.push_next(&mut pipeline);
            }
            if query_named {
                f = f.push_next(&mut query);
            }
            if m8_named {
                m8.p_next = f.p_next;
                f.p_next = &mut m8 as *mut Maintenance8Features as *mut c_void;
            }
            unsafe { instance.get_physical_device_features2(physical, &mut f) };
            if m8_named {
                f.p_next = m8.p_next;
                m8.p_next = std::ptr::null_mut();
            }
            f.features
        };
        let mut p11 = vk::PhysicalDeviceVulkan11Properties::default();
        let mut p12 = vk::PhysicalDeviceVulkan12Properties::default();
        let mut p13 = vk::PhysicalDeviceVulkan13Properties::default();
        let mut id = vk::PhysicalDeviceIDProperties::default();
        let mut placed_props = vk::PhysicalDeviceMapMemoryPlacedPropertiesEXT::default();
        let mut host_props = vk::PhysicalDeviceExternalMemoryHostPropertiesEXT::default();
        let mut push_props = vk::PhysicalDevicePushDescriptorPropertiesKHR::default();
        {
            let mut p = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
            if push_named {
                p = p.push_next(&mut push_props);
            }
            if v12 {
                p = p.push_next(&mut p11).push_next(&mut p12);
            }
            if v13 {
                p = p.push_next(&mut p13);
            }
            if placed_named {
                p = p.push_next(&mut placed_props);
            }
            if host_named {
                p = p.push_next(&mut host_props);
            }
            unsafe { instance.get_physical_device_properties2(physical, &mut p) };
        }
        let on = |b: vk::Bool32| b == vk::TRUE;
        // Every kind of descriptor in arrays indexed at run time, partly bound, updated after binding.
        let descriptor_indexing = [
            f12.descriptor_indexing, f12.runtime_descriptor_array, f12.descriptor_binding_partially_bound, f12.descriptor_binding_variable_descriptor_count,
            f12.shader_sampled_image_array_non_uniform_indexing, f12.shader_storage_image_array_non_uniform_indexing, f12.shader_uniform_buffer_array_non_uniform_indexing,
            f12.shader_storage_buffer_array_non_uniform_indexing, f12.shader_uniform_texel_buffer_array_non_uniform_indexing, f12.shader_storage_texel_buffer_array_non_uniform_indexing,
            f12.descriptor_binding_sampled_image_update_after_bind, f12.descriptor_binding_storage_image_update_after_bind, f12.descriptor_binding_uniform_buffer_update_after_bind,
            f12.descriptor_binding_storage_buffer_update_after_bind, f12.descriptor_binding_uniform_texel_buffer_update_after_bind, f12.descriptor_binding_storage_texel_buffer_update_after_bind,
        ]
        .into_iter()
        .all(on);
        let facts = Facts {
            vendor_id: props.vendor_id,
            device_id: props.device_id,
            api_version: props.api_version,
            discrete: props.device_type == vk::PhysicalDeviceType::DISCRETE_GPU,
            software: props.device_type == vk::PhysicalDeviceType::CPU,
            uuid: id.device_uuid,
            luid: on(id.device_luid_valid).then_some(id.device_luid),
            core,
            subgroup_size: p11.subgroup_size,
            subgroup_stages: p11.subgroup_supported_stages,
            subgroup_operations: p11.subgroup_supported_operations,
            min_subgroup_size: p13.min_subgroup_size,
            max_subgroup_size: p13.max_subgroup_size,
            required_subgroup_size_stages: p13.required_subgroup_size_stages,
            texel_alignment: [(p13.storage_texel_buffer_offset_alignment_bytes, on(p13.storage_texel_buffer_offset_single_texel_alignment)), (p13.uniform_texel_buffer_offset_alignment_bytes, on(p13.uniform_texel_buffer_offset_single_texel_alignment))],
            buffer_device_address: on(f12.buffer_device_address),
            shader_output_layer: on(f12.shader_output_layer),
            shader_output_viewport_index: on(f12.shader_output_viewport_index),
            descriptor_indexing,
            max_update_after_bind_descriptors: p12.max_update_after_bind_descriptors_in_all_pools,
            synchronization2: on(f13.synchronization2),
            mesh_shader: on(mesh.mesh_shader),
            task_shader: on(mesh.task_shader),
            acceleration_structure: on(accel.acceleration_structure),
            ray_tracing_pipeline: on(pipeline.ray_tracing_pipeline),
            trace_rays_indirect: on(pipeline.ray_tracing_pipeline_trace_rays_indirect),
            ray_query: on(query.ray_query),
            stencil_export: has(ash::ext::shader_stencil_export::NAME),
            max_set_sampled_images: p12.max_descriptor_set_update_after_bind_sampled_images,
            max_set_storage_images: p12.max_descriptor_set_update_after_bind_storage_images,
            max_set_uniform_buffers: p12.max_descriptor_set_update_after_bind_uniform_buffers,
            max_set_storage_buffers: p12.max_descriptor_set_update_after_bind_storage_buffers,
            max_set_samplers: p12.max_descriptor_set_update_after_bind_samplers,
            max_stage_update_after_bind: p12.max_per_stage_update_after_bind_resources,
            max_sampler_anisotropy: props.limits.max_sampler_anisotropy,
            timestamp_bits: families[family as usize].timestamp_valid_bits,
            timestamp_period: props.limits.timestamp_period,
            occlusion_query_precise: on(core.occlusion_query_precise),
            calibrated_timestamps: calibrated_named,
            shader_float16: on(f12.shader_float16),
            rounding_rte: [on(p12.shader_rounding_mode_rte_float16), on(p12.shader_rounding_mode_rte_float32), on(p12.shader_rounding_mode_rte_float64)],
            rounding_rtz: [on(p12.shader_rounding_mode_rtz_float16), on(p12.shader_rounding_mode_rtz_float32), on(p12.shader_rounding_mode_rtz_float64)],
            rounding_independence: p12.rounding_mode_independence,
        };

        // What is turned on: placed mappings (with the unmap that leaves the range reserved),
        // the heaps' budget and the import of processor memory, each where the card has it;
        // every feature of Vulkan 1.0 to 1.3 the card has (programs translated from the
        // console's ask for many of them: 64-bit integers, storage images without a format,
        // descriptor indexing, demotion, subgroup sizes, dynamic rendering...); the calibrated
        // clocks for Direct3D's queries; the swap chain; and the extensions draws use
        // (`Enabled` lists them).
        let placed = placed_named && on(placed_has.memory_map_placed) && on(placed_has.memory_unmap_reserve);
        let budget = has(ash::ext::memory_budget::NAME);
        let mut names = Vec::new();
        let mut placed_features = vk::PhysicalDeviceMapMemoryPlacedFeaturesEXT::default().memory_map_placed(true).memory_unmap_reserve(true);
        // The card's own answers, given back as what is turned on (each chain link emptied first).
        let (mut on11, mut on12, mut on13) = (f11, f12, f13);
        on11.p_next = std::ptr::null_mut();
        on12.p_next = std::ptr::null_mut();
        on13.p_next = std::ptr::null_mut();
        // Capture and replay of addresses is a tool's: left off.
        on12.buffer_device_address_capture_replay = vk::FALSE;
        let mut on_mutable = vk::PhysicalDeviceMutableDescriptorTypeFeaturesEXT::default().mutable_descriptor_type(on(mutable.mutable_descriptor_type));
        let mut on_robust2 = vk::PhysicalDeviceRobustness2FeaturesEXT::default().robust_buffer_access2(on(robust2.robust_buffer_access2) && on(core.robust_buffer_access)).robust_image_access2(on(robust2.robust_image_access2)).null_descriptor(on(robust2.null_descriptor));
        let mut on_mesh = vk::PhysicalDeviceMeshShaderFeaturesEXT::default().mesh_shader(on(mesh.mesh_shader)).task_shader(on(mesh.task_shader));
        let mut on_border = vk::PhysicalDeviceCustomBorderColorFeaturesEXT::default().custom_border_colors(on(border.custom_border_colors)).custom_border_color_without_format(on(border.custom_border_color_without_format));
        let mut on_unused = vk::PhysicalDeviceDynamicRenderingUnusedAttachmentsFeaturesEXT::default().dynamic_rendering_unused_attachments(on(unused.dynamic_rendering_unused_attachments));
        let mut on_bary = vk::PhysicalDeviceFragmentShaderBarycentricFeaturesKHR::default().fragment_shader_barycentric(on(bary.fragment_shader_barycentric));
        let mut on_divisor = vk::PhysicalDeviceVertexAttributeDivisorFeaturesKHR::default().vertex_attribute_instance_rate_divisor(on(divisor.vertex_attribute_instance_rate_divisor)).vertex_attribute_instance_rate_zero_divisor(on(divisor.vertex_attribute_instance_rate_zero_divisor));
        let mut on_clip = vk::PhysicalDeviceDepthClipEnableFeaturesEXT::default().depth_clip_enable(on(clip.depth_clip_enable));
        let mut on_tba = vk::PhysicalDeviceTexelBufferAlignmentFeaturesEXT::default().texel_buffer_alignment(true);
        let mut on_int64 = vk::PhysicalDeviceShaderImageAtomicInt64FeaturesEXT::default().shader_image_int64_atomics(on(int64.shader_image_int64_atomics));
        let mut on_m5 = vk::PhysicalDeviceMaintenance5FeaturesKHR::default().maintenance5(true);
        let mut on_fault = vk::PhysicalDeviceFaultFeaturesEXT::default().device_fault(true);
        let mut on_report = vk::PhysicalDeviceAddressBindingReportFeaturesEXT::default().report_address_binding(true);
        let mut on_memory_report = vk::PhysicalDeviceDeviceMemoryReportFeaturesEXT::default().device_memory_report(true);
        let mut memory_report_info = vk::DeviceDeviceMemoryReportCreateInfoEXT::default().pfn_user_callback(Some(census::reported));
        // The settle queue (`settle_addresses`): a compute family's queue, or a second queue of the
        // one family, where the card has one.
        let settle_at = families.iter().enumerate().position(|(k, f)| k as u32 != family && f.queue_flags.contains(vk::QueueFlags::COMPUTE) && !f.queue_flags.contains(vk::QueueFlags::GRAPHICS)).map(|k| (k as u32, 0u32)).or((families[family as usize].queue_count > 1).then_some((family, 1)));
        let priorities = [1.0f32; 2];
        let mut queues = vec![vk::DeviceQueueCreateInfo::default().queue_family_index(family).queue_priorities(&priorities[..if settle_at == Some((family, 1)) { 2 } else { 1 }])];
        if let Some((f, k)) = settle_at.filter(|&(f, _)| f != family) {
            queues.push(vk::DeviceQueueCreateInfo::default().queue_family_index(f).queue_priorities(&priorities[..k as usize + 1]));
        }
        let features = core;
        let mut info = vk::DeviceCreateInfo::default().queue_create_infos(&queues).enabled_features(&features);
        let mut enabled = Enabled { depth_bounds: on(core.depth_bounds), draw_indirect_count: on(f12.draw_indirect_count), ..Enabled::default() };
        if v12 {
            info = info.push_next(&mut on11).push_next(&mut on12);
        }
        if v13 {
            info = info.push_next(&mut on13);
        }
        if push_named {
            names.push(ash::khr::push_descriptor::NAME.as_ptr());
            enabled.push_descriptors = push_props.max_push_descriptors;
        }
        if mutable_named && on(mutable.mutable_descriptor_type) {
            names.push(ash::ext::mutable_descriptor_type::NAME.as_ptr());
            info = info.push_next(&mut on_mutable);
            enabled.mutable = true;
        }
        if robust2_named && (on(robust2.robust_buffer_access2) || on(robust2.null_descriptor)) {
            names.push(ash::ext::robustness2::NAME.as_ptr());
            info = info.push_next(&mut on_robust2);
            (enabled.robust2, enabled.null_descriptor) = (on(robust2.robust_buffer_access2) && on(core.robust_buffer_access), on(robust2.null_descriptor));
        }
        if mesh_named && on(mesh.mesh_shader) {
            names.push(ash::ext::mesh_shader::NAME.as_ptr());
            info = info.push_next(&mut on_mesh);
            (enabled.mesh, enabled.task) = (true, on(mesh.task_shader));
        }
        if border_named && on(border.custom_border_colors) && on(border.custom_border_color_without_format) {
            names.push(ash::ext::custom_border_color::NAME.as_ptr());
            info = info.push_next(&mut on_border);
            enabled.custom_border = true;
        }
        if unused_named && on(unused.dynamic_rendering_unused_attachments) {
            names.push(ash::ext::dynamic_rendering_unused_attachments::NAME.as_ptr());
            info = info.push_next(&mut on_unused);
            enabled.unused_attachments = true;
        }
        if bary_named && on(bary.fragment_shader_barycentric) {
            names.push(ash::khr::fragment_shader_barycentric::NAME.as_ptr());
            info = info.push_next(&mut on_bary);
            enabled.barycentric = true;
        }
        if divisor_named && on(divisor.vertex_attribute_instance_rate_divisor) {
            names.push(if divisor_khr { ash::khr::vertex_attribute_divisor::NAME.as_ptr() } else { ash::ext::vertex_attribute_divisor::NAME.as_ptr() });
            info = info.push_next(&mut on_divisor);
            (enabled.divisor, enabled.divisor_zero) = (true, on(divisor.vertex_attribute_instance_rate_zero_divisor));
        }
        if clip_named && on(clip.depth_clip_enable) {
            names.push(ash::ext::depth_clip_enable::NAME.as_ptr());
            info = info.push_next(&mut on_clip);
            enabled.depth_clip = true;
        }
        if tba_named && on(tba.texel_buffer_alignment) {
            names.push(ash::ext::texel_buffer_alignment::NAME.as_ptr());
            info = info.push_next(&mut on_tba);
            enabled.texel_buffer_alignment = true;
        }
        if int64_named && on(int64.shader_image_int64_atomics) {
            names.push(ash::ext::shader_image_atomic_int64::NAME.as_ptr());
            info = info.push_next(&mut on_int64);
            enabled.image_int64_atomics = true;
        }
        if m5_named && on(m5.maintenance5) {
            names.push(ash::khr::maintenance5::NAME.as_ptr());
            info = info.push_next(&mut on_m5);
            enabled.maintenance5 = true;
        }
        // VK_EXT_device_fault: a lost device says why (`fault`).
        let fault = fault_named && on(fault.device_fault);
        if fault {
            names.push(ash::ext::device_fault::NAME.as_ptr());
            info = info.push_next(&mut on_fault);
        }
        // VK_AMD_buffer_marker: no feature to turn on, only its call (`marker`).
        if marker_named {
            names.push(ash::amd::buffer_marker::NAME.as_ptr());
        }
        // VK_EXT_device_address_binding_report: the driver says each card address range it
        // binds and unbinds, of every object (its own too), to the messenger made below.
        let report = report_named && on(report.report_address_binding);
        let messenger = if report {
            names.push(ash::ext::device_address_binding_report::NAME.as_ptr());
            info = info.push_next(&mut on_report);
            let utils = ash::ext::debug_utils::Instance::new(&entry, &instance);
            let m = vk::DebugUtilsMessengerCreateInfoEXT::default()
                .message_severity(vk::DebugUtilsMessageSeverityFlagsEXT::VERBOSE | vk::DebugUtilsMessageSeverityFlagsEXT::INFO | vk::DebugUtilsMessageSeverityFlagsEXT::WARNING | vk::DebugUtilsMessageSeverityFlagsEXT::ERROR)
                .message_type(vk::DebugUtilsMessageTypeFlagsEXT::DEVICE_ADDRESS_BINDING)
                .pfn_user_callback(Some(bindings::reported));
            unsafe { utils.create_debug_utils_messenger(&m, None) }.ok().map(|h| (utils, h))
        } else {
            None
        };
        // VK_EXT_device_memory_report (ONYX_VK_MEMORY_REPORT=1): each piece of device memory the
        // driver allocates and frees, its own too, told to `census`.
        if memory_report_named && on(memory_report.device_memory_report) {
            names.push(ash::ext::device_memory_report::NAME.as_ptr());
            info = info.push_next(&mut on_memory_report).push_next(&mut memory_report_info);
            eprintln!("vk: ONYX_VK_MEMORY_REPORT=1: the driver's memory report is on");
        }
        if conservative_named {
            names.push(ash::ext::conservative_rasterization::NAME.as_ptr());
            enabled.conservative = true;
        }
        if facts.stencil_export {
            names.push(ash::ext::shader_stencil_export::NAME.as_ptr());
            enabled.stencil_export = true;
        }
        let swapchain_named = surface_named && has(ash::khr::swapchain::NAME);
        if swapchain_named {
            names.push(ash::khr::swapchain::NAME.as_ptr());
        }
        if placed {
            names.extend([ash::khr::map_memory2::NAME.as_ptr(), ash::ext::map_memory_placed::NAME.as_ptr()]);
            info = info.push_next(&mut placed_features);
        }
        if budget {
            names.push(ash::ext::memory_budget::NAME.as_ptr());
        }
        if host_named {
            names.push(ash::ext::external_memory_host::NAME.as_ptr());
        }
        if dmabuf_named {
            names.extend([ash::khr::external_memory_fd::NAME.as_ptr(), ash::ext::external_memory_dma_buf::NAME.as_ptr()]);
        }
        if calibrated_named {
            names.push(ash::ext::calibrated_timestamps::NAME.as_ptr());
        }
        // VK_KHR_maintenance8 (`Enabled::maintenance8`), linked by hand (`Maintenance8Features`).
        let mut on_m8 = Maintenance8Features { s_type: MAINTENANCE8_FEATURES, p_next: std::ptr::null_mut(), maintenance8: vk::TRUE };
        if m8_named && on(m8.maintenance8) {
            names.push(MAINTENANCE8_NAME.as_ptr());
            on_m8.p_next = info.p_next as *mut c_void;
            info.p_next = &on_m8 as *const Maintenance8Features as *const c_void;
            enabled.maintenance8 = true;
        }
        let info = info.enabled_extension_names(&names);
        let device = said("the device", unsafe { instance.create_device(physical, &info, None) })?;
        let queue = unsafe { device.get_device_queue(family, 0) };
        let memory = unsafe { instance.get_physical_device_memory_properties(physical) };
        let placed_alignment = placed_props.min_placed_memory_map_alignment;
        let placed = placed.then(|| ash::khr::map_memory2::Device::new(&instance, &device));
        let host = host_named.then(|| (ash::ext::external_memory_host::Device::new(&instance, &device), host_props.min_imported_host_pointer_alignment.max(1)));
        let dmabuf = dmabuf_named.then(|| ash::khr::external_memory_fd::Device::new(&instance, &device));
        let surface = surface_named.then(|| (ash::khr::surface::Instance::new(&entry, &instance), ash::khr::xlib_surface::Instance::new(&entry, &instance)));
        let swapchain = swapchain_named.then(|| ash::khr::swapchain::Device::new(&instance, &device));
        let calibration = calibrated_named.then(|| ash::ext::calibrated_timestamps::Device::new(&instance, &device));
        let push = (enabled.push_descriptors > 0).then(|| ash::khr::push_descriptor::Device::new(&instance, &device));
        let mesh = enabled.mesh.then(|| ash::ext::mesh_shader::Device::new(&instance, &device));
        let fault = fault.then(|| ash::ext::device_fault::Device::new(&instance, &device));
        let marker = marker_named.then(|| ash::amd::buffer_marker::Device::new(&instance, &device));
        let limits = props.limits;
        let mut card = Card { surface, swapchain, calibration, queue_lock: std::sync::Mutex::new(()), _entry: entry, instance, physical, device, queue, family, memory, name: cards[i].0.clone(), placed, placed_alignment, facts, host, dmabuf, budget, buffer_types: 0, in_use: Default::default(), enabled, push, mesh, fault, marker, messenger, limits, order: None, settle: None, made: AtomicU64::new(0), settled: AtomicU64::new(0) };
        // Sparse binds are ordered by a timeline semaphore, where the card has both.
        if core.sparse_binding == vk::TRUE && f12.timeline_semaphore == vk::TRUE && families[family as usize].queue_flags.contains(vk::QueueFlags::SPARSE_BINDING) {
            let mut kind = vk::SemaphoreTypeCreateInfo::default().semaphore_type(vk::SemaphoreType::TIMELINE).initial_value(0);
            let made = unsafe { card.device.create_semaphore(&vk::SemaphoreCreateInfo::default().push_next(&mut kind), None) };
            card.order = made.ok().map(|s| {
                census::made(census::Kind::Semaphore, 1);
                (s, std::sync::Mutex::new(0))
            });
        }
        // The memory types a buffer of ours may live in: asked once, of a buffer of one page.
        let (probe, needs) = card.buffer(4096, Import::No)?;
        unsafe { card.destroy_buffer(probe) };
        card.buffer_types = needs.memory_type_bits;
        // Diagnostic: ONYX_ADDRESS_SETTLE=0 makes no settle (the fault they prevent comes back).
        let off = std::env::var("ONYX_ADDRESS_SETTLE").as_deref() == Ok("0");
        match settle_at {
            Some((f, k)) if !off => card.settle = Some(card.settle_made(f, k)?),
            Some(_) => eprintln!("vk: ONYX_ADDRESS_SETTLE=0: no settles of the card's address map (work given before a range is made may fault reading it)"),
            None => eprintln!("vk: {} has no second queue: no settles of the card's address map (work given before a range is made may fault reading it)", card.name),
        }
        Ok(card)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// What the card says of its loss, once the device is lost (VK_EXT_device_fault): the
    /// driver's description, each faulting address with its kind, and each vendor code. None
    /// when the card cannot say (the extension is not there) or the driver gives nothing.
    /// With the words, the faulting addresses (those of the reads, writes and code run at an
    /// invalid address, not instruction pointers).
    pub fn fault(&self) -> Option<(String, Vec<u64>)> {
        let f = self.fault.as_ref()?;
        unsafe {
            let mut counts = vk::DeviceFaultCountsEXT::default();
            // (The count is asked first; a failure here shows again in the read below.)
            let _ = (f.fp().get_device_fault_info_ext)(self.device.handle(), &mut counts, std::ptr::null_mut());
            let mut addresses = vec![vk::DeviceFaultAddressInfoEXT::default(); counts.address_info_count as usize];
            let mut vendors = vec![vk::DeviceFaultVendorInfoEXT::default(); counts.vendor_info_count as usize];
            counts.vendor_binary_size = 0;
            let mut info = vk::DeviceFaultInfoEXT { p_address_infos: addresses.as_mut_ptr(), p_vendor_infos: vendors.as_mut_ptr(), ..Default::default() };
            let r = (f.fp().get_device_fault_info_ext)(self.device.handle(), &mut counts, &mut info);
            if r != vk::Result::SUCCESS && r != vk::Result::INCOMPLETE {
                return Some((format!("the card's fault report could not be read: {r:?}"), Vec::new()));
            }
            addresses.truncate(counts.address_info_count as usize);
            vendors.truncate(counts.vendor_info_count as usize);
            let at: Vec<u64> = addresses.iter().filter(|a| [vk::DeviceFaultAddressTypeEXT::READ_INVALID, vk::DeviceFaultAddressTypeEXT::WRITE_INVALID, vk::DeviceFaultAddressTypeEXT::EXECUTE_INVALID].contains(&a.address_type)).map(|a| a.reported_address).collect();
            let mut words = fault_said(info.description_as_c_str().ok().and_then(|c| c.to_str().ok()).unwrap_or(""), &addresses, &vendors);
            if self.messenger.is_some() {
                for a in &at {
                    for (how, r) in bindings::readings(*a) {
                        words += &format!("; by the driver's address reports, read {how}: {}", bindings::holder(r));
                    }
                }
            }
            Some((words, at))
        }
    }

    /// A diagnostic's watch of the card's fault report (VK_EXT_device_fault) for another thread:
    /// None on a card without it. The watch must not outlive the device.
    pub fn fault_watch(&self) -> Option<FaultWatch> {
        self.fault.clone().map(FaultWatch)
    }

    fn settle_made(&self, family: u32, index: u32) -> Res<Settle> {
        unsafe {
            let d = &self.device;
            let queue = d.get_device_queue(family, index);
            let pool = said("the settle queue's pool", d.create_command_pool(&vk::CommandPoolCreateInfo::default().queue_family_index(family), None))?;
            census::made(census::Kind::CommandPool, 1);
            let cb = said("the settle queue's list", d.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(pool).level(vk::CommandBufferLevel::PRIMARY).command_buffer_count(1)))?[0];
            census::made(census::Kind::CommandBuffer, 1);
            let (buffer, needs) = self.buffer(256, Import::No)?;
            let ty = self.memory_type(needs.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL).ok_or("vk: no card memory for the settle queue's buffer")?;
            let memory = self.allocate_type(ty, needs.size)?;
            said("the settle queue's buffer", d.bind_buffer_memory(buffer, memory, 0))?;
            said("the settle queue's list", d.begin_command_buffer(cb, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::SIMULTANEOUS_USE)))?;
            d.cmd_fill_buffer(cb, buffer, 0, 4, 0);
            said("the settle queue's list", d.end_command_buffer(cb))?;
            let timeline = self.timeline(0)?;
            Ok(Settle { queue, pool, cb, timeline, buffer, memory, lock: std::sync::Mutex::new(SettleState::default()) })
        }
    }

    /// A card address range was made (memory given an address, a sparse resource made): work
    /// already given to the card may not see it in the address map until it is settled
    /// (`settle_addresses_to`). A settle is submitted now, not waited for, so that by the time a
    /// descriptor of the range is written it is mostly done.
    pub fn address_made(&self) {
        self.made.fetch_add(1, Ordering::SeqCst);
        if let Some(s) = &self.settle {
            let mut st = s.lock.lock().unwrap_or_else(|e| e.into_inner());
            if let Err(e) = self.settle_submitted(s, &mut st) {
                eprintln!("vk: a settle of the card's address map not submitted: {e}");
            }
        }
    }

    /// How many card address ranges have been made (`address_made`): a range made by now is
    /// settled by `settle_addresses_to` this number.
    pub fn addresses_made(&self) -> u64 {
        self.made.load(Ordering::SeqCst)
    }

    /// Whether every range made at or before `made` (`addresses_made`) is known to be in the
    /// card's address map (a settle covering it was waited for); always, with no settle queue
    /// (`settle_addresses_to` then waits for nothing).
    pub fn settled_to(&self, made: u64) -> bool {
        self.settle.is_none() || self.settled.load(Ordering::SeqCst) >= made
    }

    /// Whether every range made is in the card's address map.
    pub fn addresses_settled(&self) -> bool {
        self.settled.load(Ordering::SeqCst) >= self.made.load(Ordering::SeqCst)
    }

    /// A settle covering every range made by now: the last one submitted when it covers them,
    /// else a new one. Its number.
    fn settle_submitted(&self, s: &Settle, st: &mut SettleState) -> Res<u64> {
        let made = self.made.load(Ordering::SeqCst);
        if let Some(&(n, m, _)) = st.pending.back() {
            if m >= made {
                return Ok(n);
            }
        }
        let n = st.last + 1;
        let mut values = vk::TimelineSemaphoreSubmitInfo::default().signal_semaphore_values(std::slice::from_ref(&n));
        let sem = [s.timeline];
        let batch = vk::SubmitInfo::default().command_buffers(std::slice::from_ref(&s.cb)).signal_semaphores(&sem).push_next(&mut values);
        said("the settle submission", unsafe { self.device.queue_submit(s.queue, &[batch], vk::Fence::null()) })?;
        st.last = n;
        st.pending.push_back((n, made, std::time::Instant::now()));
        Ok(n)
    }

    /// Waits until the card's address map holds every range made at or before `made`
    /// (`addresses_made`), so that work already given to the card reads them as it reads any
    /// other: the driver puts a new range in the map on the card's own time, and only work given
    /// after waits for it (on the Radeon a read of the range by earlier work before then faults
    /// and its waves never return). A settle is a tiny submission on a queue of its own, which the
    /// driver starts once the map holds every range made before it was submitted; the first
    /// submitted since the range was made (`address_made` submits one) is waited for. Nothing
    /// to do for ranges settled before; with no queue for it, nothing.
    pub fn settle_addresses_to(&self, made: u64) -> Res<()> {
        if self.settled.load(Ordering::SeqCst) >= made {
            return Ok(());
        }
        let Some(s) = &self.settle else { return Ok(()) };
        let t = std::time::Instant::now();
        let (n, covers, submitted) = {
            let mut st = s.lock.lock().unwrap_or_else(|e| e.into_inner());
            match st.pending.iter().find(|p| p.1 >= made).copied() {
                Some(p) => p,
                None => {
                    let n = self.settle_submitted(s, &mut st)?;
                    st.pending.back().copied().unwrap_or((n, made, t))
                }
            }
        };
        let values = [n];
        let sems = [s.timeline];
        said("the settle wait", unsafe { self.device.wait_semaphores(&vk::SemaphoreWaitInfo::default().semaphores(&sems).values(&values), u64::MAX) })?;
        self.settled.fetch_max(covers, Ordering::SeqCst);
        {
            let mut st = s.lock.lock().unwrap_or_else(|e| e.into_inner());
            while st.pending.front().is_some_and(|p| p.0 <= n) {
                st.pending.pop_front();
            }
        }
        SETTLES.fetch_add(1, Ordering::Relaxed);
        if t.elapsed() > std::time::Duration::from_micros(20) {
            let ms = submitted.elapsed().as_secs_f64() * 1e3;
            SETTLE_LATENCY[SETTLE_BUCKETS.iter().position(|&b| ms < b).unwrap_or(5)].fetch_add(1, Ordering::Relaxed);
        }
        let us = t.elapsed().as_micros() as u64;
        SETTLE_US.fetch_add(us, Ordering::Relaxed);
        SETTLE_MAX_US.fetch_max(us, Ordering::Relaxed);
        Ok(())
    }

    /// `settle_addresses_to` every range made by now.
    pub fn settle_addresses(&self) -> Res<()> {
        self.settle_addresses_to(self.made.load(Ordering::SeqCst))
    }

    /// The line a placed mapping sits on; None when the card cannot place a mapping.
    pub fn placed_alignment(&self) -> Option<u64> {
        self.placed.as_ref().map(|_| self.placed_alignment.max(1))
    }

    /// The memory type among `allowed` (a requirement's bit mask) that has all of `flags`.
    pub fn memory_type(&self, allowed: u32, flags: vk::MemoryPropertyFlags) -> Option<u32> {
        (0..self.memory.memory_type_count).find(|&i| allowed & (1 << i) != 0 && self.memory.memory_types[i as usize].property_flags.contains(flags))
    }

    /// Memory of `size` bytes for `requirements`, with `flags`.
    pub fn allocate(&self, requirements: vk::MemoryRequirements, size: u64, flags: vk::MemoryPropertyFlags) -> Res<vk::DeviceMemory> {
        let ty = self.memory_type(requirements.memory_type_bits, flags).ok_or_else(|| format!("vk: no memory type with {flags:?} for this resource"))?;
        let m = said("memory", unsafe { self.device.allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(size.max(requirements.size)).memory_type_index(ty), None) })?;
        census::made(census::Kind::Memory, 1);
        self.address_made();
        Ok(m)
    }

    /// All of `memory` (`size` bytes) mapped at `at`, an address range the caller holds (reserved,
    /// on the card's placed line): the mapping takes the range's place.
    ///
    /// # Safety
    /// `[at, at + size)` must be a range of this process that nothing else uses.
    pub unsafe fn map_at(&self, memory: vk::DeviceMemory, size: u64, at: *mut c_void) -> Res<()> {
        let Some(m) = &self.placed else {
            return Err(format!("vk: {} cannot map its memory at a chosen address (VK_EXT_map_memory_placed)", self.name));
        };
        let line = self.placed_alignment.max(1);
        if at as u64 % line != 0 || size % line != 0 {
            return Err(format!("vk: a placed mapping of {size:#x} bytes at {at:p} is off the card's {line:#x} line"));
        }
        let mut place = vk::MemoryMapPlacedInfoEXT::default().placed_address(at);
        let info = vk::MemoryMapInfoKHR::default().flags(vk::MemoryMapFlags::PLACED_EXT).memory(memory).offset(0).size(size).push_next(&mut place);
        let mut got = std::ptr::null_mut();
        let r = unsafe { (m.fp().map_memory2_khr)(m.device(), &info, &mut got) };
        match r {
            vk::Result::SUCCESS if got == at => Ok(()),
            vk::Result::SUCCESS => Err(format!("vk: asked a mapping at {at:p}, the card gave {got:p}")),
            e => Err(format!("vk: a placed mapping at {at:p}: {e:?}")),
        }
    }

    /// What the card is and can do, as read when it was opened.
    pub fn facts(&self) -> &Facts {
        &self.facts
    }

    /// What the device was made with beyond Vulkan 1.3 (`Enabled`).
    pub fn enabled(&self) -> &Enabled {
        &self.enabled
    }

    /// The memory type for `place` among the types a buffer may live in; None when the card has
    /// no memory of that kind (a card whose own memory the processor cannot reach has no
    /// `CardWritable`).
    pub fn memory_type_for(&self, place: Place) -> Option<u32> {
        use vk::MemoryPropertyFlags as F;
        let seen = F::HOST_VISIBLE | F::HOST_COHERENT;
        let types = &self.memory.memory_types[..self.memory.memory_type_count as usize];
        let own = |i: usize| self.memory.memory_heaps[types[i].heap_index as usize].flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL);
        // The first type that has `need` and, when one does, `like` and none of `unlike`:
        // Vulkan lists a type before any other that has all its properties and more, so the
        // first match is the plainest.
        let pick = |need: F, like: F, unlike: F, in_own_heap: Option<bool>| {
            let fits = |i: &usize| self.buffer_types & (1 << *i) != 0 && types[*i].property_flags.contains(need) && in_own_heap.is_none_or(|o| own(*i) == o);
            let all = || (0..types.len()).filter(fits);
            all().find(|&i| types[i].property_flags.contains(like) && !types[i].property_flags.intersects(unlike)).or_else(|| all().next()).map(|i| i as u32)
        };
        match place {
            Place::Card => pick(F::DEVICE_LOCAL, F::empty(), F::HOST_VISIBLE, Some(true)),
            Place::CardWritable => pick(F::DEVICE_LOCAL | seen, F::empty(), F::empty(), Some(true)),
            Place::System => pick(seen, F::empty(), F::HOST_CACHED, Some(false)).or_else(|| pick(seen, F::empty(), F::HOST_CACHED, None)),
            Place::SystemCached => pick(seen, F::HOST_CACHED, F::empty(), Some(false)).or_else(|| pick(seen, F::HOST_CACHED, F::empty(), None)),
        }
    }

    /// Whether memory of type `ty` is the card's own (its heap is), and whether the processor
    /// reaches it.
    pub fn type_is(&self, ty: u32) -> (bool, bool) {
        let t = self.memory.memory_types[ty as usize];
        (self.memory.memory_heaps[t.heap_index as usize].flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL), t.property_flags.contains(vk::MemoryPropertyFlags::HOST_VISIBLE))
    }

    /// `size` bytes of memory of type `ty`, counted as in use until `free`. A buffer in it has a
    /// card address when the card gives those (`address`).
    pub fn allocate_type(&self, ty: u32, size: u64) -> Res<vk::DeviceMemory> {
        let mut addressed = vk::MemoryAllocateFlagsInfo::default().flags(vk::MemoryAllocateFlags::DEVICE_ADDRESS);
        let mut info = vk::MemoryAllocateInfo::default().allocation_size(size).memory_type_index(ty);
        if self.facts.buffer_device_address {
            info = info.push_next(&mut addressed);
        }
        let m = said("memory", unsafe { self.device.allocate_memory(&info, None) })?;
        census::made(census::Kind::Memory, 1);
        self.address_made();
        self.in_use[self.memory.memory_types[ty as usize].heap_index as usize].fetch_add(size, Ordering::Relaxed);
        Ok(m)
    }

    /// Memory from `allocate_type` or `import_host` given back, with the type and size it was made with.
    ///
    /// # Safety
    /// Nothing may use `memory` any more: no buffer bound to it is used again, no mapping read.
    pub unsafe fn free(&self, memory: vk::DeviceMemory, ty: u32, size: u64) {
        unsafe { self.device.free_memory(memory, None) };
        census::gone(census::Kind::Memory, 1);
        self.in_use[self.memory.memory_types[ty as usize].heap_index as usize].fetch_sub(size, Ordering::Relaxed);
    }

    /// A buffer of `size` bytes for any use Direct3D 12 puts a buffer to (copies, constants,
    /// storage, indices, vertices, indirect arguments, typed views), with a card address when
    /// the card gives those, and what memory it needs. `import`: the kind of imported memory it
    /// will be bound to (Vulkan asks a buffer to say so when it is made).
    pub fn buffer(&self, size: u64, import: Import) -> Res<(vk::Buffer, vk::MemoryRequirements)> {
        use vk::BufferUsageFlags as U;
        let mut usage = U::TRANSFER_SRC | U::TRANSFER_DST | U::UNIFORM_BUFFER | U::STORAGE_BUFFER | U::INDEX_BUFFER | U::VERTEX_BUFFER | U::INDIRECT_BUFFER | U::UNIFORM_TEXEL_BUFFER | U::STORAGE_TEXEL_BUFFER;
        if self.facts.buffer_device_address {
            usage |= U::SHADER_DEVICE_ADDRESS;
        }
        let kind = match import {
            Import::No => vk::ExternalMemoryHandleTypeFlags::empty(),
            Import::Host => vk::ExternalMemoryHandleTypeFlags::HOST_ALLOCATION_EXT,
            Import::DmaBuf => vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT,
        };
        let mut external = vk::ExternalMemoryBufferCreateInfo::default().handle_types(kind);
        let mut info = vk::BufferCreateInfo::default().size(size).usage(usage);
        if import != Import::No {
            info = info.push_next(&mut external);
        }
        let b = said("a buffer", unsafe { self.device.create_buffer(&info, None) })?;
        census::made(census::Kind::Buffer, 1);
        Ok((b, unsafe { self.device.get_buffer_memory_requirements(b) }))
    }

    /// The address the card reads `buffer` at (bound to memory already); 0 when the card gives
    /// no such address (no bufferDeviceAddress).
    pub fn address(&self, buffer: vk::Buffer) -> u64 {
        if !self.facts.buffer_device_address {
            return 0;
        }
        unsafe { self.device.get_buffer_device_address(&vk::BufferDeviceAddressInfo::default().buffer(buffer)) }
    }

    /// All of `memory` mapped where the driver chooses.
    pub fn map(&self, memory: vk::DeviceMemory) -> Res<*mut c_void> {
        said("a mapping", unsafe { self.device.map_memory(memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty()) })
    }

    /// The end of `map`'s mapping: its range is free again.
    pub fn unmap(&self, memory: vk::DeviceMemory) {
        unsafe { self.device.unmap_memory(memory) };
    }

    /// The end of `map_at`'s mapping, its range left reserved (no access, nothing behind it)
    /// and the caller's again, as it was before the mapping: no other thread's allocation can
    /// land there between the unmapping and what the caller does with the range next.
    pub fn unmap_reserving(&self, memory: vk::DeviceMemory) -> Res<()> {
        let Some(m) = &self.placed else {
            return Err(format!("vk: {} has no placed mappings to end", self.name));
        };
        let info = vk::MemoryUnmapInfoKHR::default().flags(vk::MemoryUnmapFlagsKHR::RESERVE_EXT).memory(memory);
        match unsafe { (m.fp().unmap_memory2_khr)(m.device(), &info) } {
            vk::Result::SUCCESS => Ok(()),
            e => Err(format!("vk: the end of a placed mapping: {e:?}")),
        }
    }

    /// The first `size` bytes of `memory` set to zero by the card itself (a fill it runs and is
    /// waited for), whatever the memory's type and whether or not it is mapped: Vulkan promises
    /// nothing about new memory's bytes, and Direct3D promises zeros.
    pub fn zero(&self, memory: vk::DeviceMemory, size: u64) -> Res<()> {
        let (over, _) = self.buffer(size, Import::No)?;
        let d = &self.device;
        let r = said("a buffer's place in memory", unsafe { d.bind_buffer_memory(over, memory, 0) }).and_then(|()| self.run(|list| unsafe { d.cmd_fill_buffer(list, over, 0, vk::WHOLE_SIZE, 0) }));
        unsafe { self.destroy_buffer(over) };
        r
    }

    /// `size` bytes of `memory` from `offset` set to zero by the card itself, as `zero` does for a
    /// whole allocation (a proving switch's: the memory a new picture is placed in).
    pub fn zero_range(&self, memory: vk::DeviceMemory, offset: u64, size: u64) -> Res<()> {
        let (over, _) = self.buffer(size, Import::No)?;
        let d = &self.device;
        let r = said("a buffer's place in memory", unsafe { d.bind_buffer_memory(over, memory, offset) }).and_then(|()| self.run(|list| unsafe { d.cmd_fill_buffer(list, over, 0, vk::WHOLE_SIZE, 0) }));
        unsafe { self.destroy_buffer(over) };
        r
    }

    /// A buffer of `buffer`'s (or `sparse_buffer`'s) destroyed, and counted gone (`census`).
    ///
    /// # Safety
    /// Nothing may use `buffer` any more.
    pub unsafe fn destroy_buffer(&self, buffer: vk::Buffer) {
        unsafe { self.device.destroy_buffer(buffer, None) };
        census::gone(census::Kind::Buffer, 1);
    }

    /// The line the address and size of processor memory given to the card sit on
    /// (VK_EXT_external_memory_host); None when the card takes no such memory.
    pub fn host_import_alignment(&self) -> Option<u64> {
        self.host.as_ref().map(|h| h.1)
    }

    /// The `size` bytes of this process's memory at `at` as memory of the card, which then
    /// reads and writes those very pages: the memory and its type, counted as in use until
    /// `free`. The driver decides what it takes (which mappings, which protections); a refusal
    /// is an error with Vulkan's own code in it, and nothing is changed.
    ///
    /// # Safety
    /// `[at, at + size)` must stay mapped, as it is, until the memory is freed.
    pub unsafe fn import_host(&self, at: *mut c_void, size: u64) -> Res<(vk::DeviceMemory, u32)> {
        let Some((h, line)) = &self.host else {
            return Err(format!("vk: {} takes no processor memory (VK_EXT_external_memory_host)", self.name));
        };
        if at as u64 % line != 0 || size % line != 0 || size == 0 {
            return Err(format!("vk: processor memory of {size:#x} bytes at {at:p} is off the card's {line:#x} line"));
        }
        let kind = vk::ExternalMemoryHandleTypeFlags::HOST_ALLOCATION_EXT;
        let mut found = vk::MemoryHostPointerPropertiesEXT::default();
        match unsafe { (h.fp().get_memory_host_pointer_properties_ext)(h.device(), kind, at, &mut found) } {
            vk::Result::SUCCESS => {}
            e => return Err(format!("vk: processor memory at {at:p} is not the card's to take: {e:?}")),
        }
        let allowed = found.memory_type_bits & self.buffer_types;
        let ty = (0..self.memory.memory_type_count).find(|i| allowed & (1 << i) != 0).ok_or_else(|| format!("vk: no memory type takes processor memory at {at:p} (the card allows {:#x}, buffers {:#x})", found.memory_type_bits, self.buffer_types))?;
        let mut import = vk::ImportMemoryHostPointerInfoEXT::default().handle_type(kind).host_pointer(at);
        let mut addressed = vk::MemoryAllocateFlagsInfo::default().flags(vk::MemoryAllocateFlags::DEVICE_ADDRESS);
        let mut info = vk::MemoryAllocateInfo::default().allocation_size(size).memory_type_index(ty).push_next(&mut import);
        if self.facts.buffer_device_address {
            info = info.push_next(&mut addressed);
        }
        let m = unsafe { self.device.allocate_memory(&info, None) }.map_err(|e| format!("vk: the card refused {size:#x} bytes of processor memory at {at:p}: {e:?}"))?;
        census::made(census::Kind::Memory, 1);
        self.address_made();
        self.in_use[self.memory.memory_types[ty as usize].heap_index as usize].fetch_add(size, Ordering::Relaxed);
        Ok((m, ty))
    }

    /// Whether the card imports memory behind a dma-buf descriptor (VK_KHR_external_memory_fd
    /// and VK_EXT_external_memory_dma_buf).
    pub fn takes_dmabuf(&self) -> bool {
        self.dmabuf.is_some()
    }

    /// The `size` bytes behind the dma-buf `fd` as memory of the card: the memory and its type,
    /// counted as in use until `free`. The descriptor is Vulkan's once the import succeeds, and
    /// closed here when it fails. The type is the first one the driver allows for this
    /// descriptor (vkGetMemoryFdPropertiesKHR) that a buffer made for dma-buf memory may live
    /// in; a refusal is an error with Vulkan's own code in it.
    #[cfg(target_os = "linux")]
    pub fn import_dmabuf(&self, fd: std::os::fd::OwnedFd, size: u64) -> Res<(vk::DeviceMemory, u32)> {
        use std::os::fd::{AsRawFd, IntoRawFd};
        let Some(x) = &self.dmabuf else {
            return Err(format!("vk: {} imports no dma-buf (VK_KHR_external_memory_fd and VK_EXT_external_memory_dma_buf)", self.name));
        };
        let kind = vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT;
        let mut found = vk::MemoryFdPropertiesKHR::default();
        said("a dma-buf's memory types", unsafe { x.get_memory_fd_properties(kind, fd.as_raw_fd(), &mut found) })?;
        let (probe, needs) = self.buffer(size.min(1 << 20), Import::DmaBuf)?;
        unsafe { self.destroy_buffer(probe) };
        let allowed = found.memory_type_bits & needs.memory_type_bits;
        let ty = (0..self.memory.memory_type_count).find(|i| allowed & (1 << i) != 0).ok_or_else(|| format!("vk: no memory type takes this dma-buf (the driver allows {:#x}, buffers {:#x})", found.memory_type_bits, needs.memory_type_bits))?;
        let raw = fd.into_raw_fd();
        let mut import = vk::ImportMemoryFdInfoKHR::default().handle_type(kind).fd(raw);
        let mut addressed = vk::MemoryAllocateFlagsInfo::default().flags(vk::MemoryAllocateFlags::DEVICE_ADDRESS);
        let mut info = vk::MemoryAllocateInfo::default().allocation_size(size).memory_type_index(ty).push_next(&mut import);
        if self.facts.buffer_device_address {
            info = info.push_next(&mut addressed);
        }
        match unsafe { self.device.allocate_memory(&info, None) } {
            Ok(m) => {
                census::made(census::Kind::Memory, 1);
                self.address_made();
                self.in_use[self.memory.memory_types[ty as usize].heap_index as usize].fetch_add(size, Ordering::Relaxed);
                Ok((m, ty))
            }
            Err(e) => {
                // A failed import leaves the descriptor the caller's (here: ours to close).
                drop(unsafe { <std::os::fd::OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(raw) });
                Err(format!("vk: the card refused a dma-buf of {size:#x} bytes: {e:?}"))
            }
        }
    }

    /// The `size` bytes at `offset` of the memory file `memfd` (made with MFD_ALLOW_SEALING and
    /// sealed against shrinking) as memory of the card: the file's pages are made a dma-buf
    /// (`udmabuf`) and imported (`import_dmabuf`). The card then reads and writes those very
    /// pages, which every mapping of the file shows. The pages stay pinned (in memory, never
    /// moved) until the memory is freed: a caller that drops pages from the file in that time
    /// (a hole punched, a truncation) leaves the card on the old ones.
    #[cfg(target_os = "linux")]
    pub fn import_memfd(&self, memfd: i32, offset: u64, size: u64) -> Res<(vk::DeviceMemory, u32)> {
        if self.dmabuf.is_none() {
            return Err(format!("vk: {} imports no dma-buf (VK_KHR_external_memory_fd and VK_EXT_external_memory_dma_buf)", self.name));
        }
        self.import_dmabuf(udmabuf(memfd, offset, size)?, size)
    }

    /// The bytes allocated through `allocate_type` and the imports and not yet freed, in the
    /// card's own heaps and in the others: (device-local, not).
    pub fn allocated(&self) -> (u64, u64) {
        let n = self.memory.memory_heap_count as usize;
        (0..n).fold((0, 0), |(l, o), i| {
            let b = self.in_use[i].load(Ordering::Relaxed);
            if self.memory.memory_heaps[i].flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL) {
                (l + b, o)
            } else {
                (l, o + b)
            }
        })
    }

    /// Each heap's size, budget and use for this process: the driver's own figures
    /// (VK_EXT_memory_budget) where it gives them; else the heap's size as the budget, and as
    /// the use what was allocated through `allocate_type` and `import_host` and not freed.
    pub fn budget(&self) -> Vec<HeapUse> {
        let mut said = vk::PhysicalDeviceMemoryBudgetPropertiesEXT::default();
        let mut m = vk::PhysicalDeviceMemoryProperties2::default();
        if self.budget {
            m = m.push_next(&mut said);
        }
        unsafe { self.instance.get_physical_device_memory_properties2(self.physical, &mut m) };
        let heaps = m.memory_properties.memory_heaps;
        let n = m.memory_properties.memory_heap_count as usize;
        (0..n)
            .map(|i| HeapUse {
                size: heaps[i].size,
                device_local: heaps[i].flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL),
                budget: if self.budget { said.heap_budget[i] } else { heaps[i].size },
                usage: if self.budget { said.heap_usage[i] } else { self.in_use[i].load(Ordering::Relaxed) },
            })
            .collect()
    }

    /// The queue, held: for a caller that must do several things on it with nothing between.
    pub fn queue_lock(&self) -> std::sync::MutexGuard<'_, ()> {
        self.queue_lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `lists` given to the queue, in order, as one submission: it starts once every one of
    /// `wait` is signalled (each at the stage given), and when it is done `signal` are
    /// signalled and so is `fence` (null: none). With no list, `fence` is signalled when all
    /// that was submitted before is done.
    pub fn submit(&self, lists: &[vk::CommandBuffer], wait: &[(vk::Semaphore, vk::PipelineStageFlags)], signal: &[vk::Semaphore], fence: vk::Fence) -> Res<()> {
        let (semaphores, stages): (Vec<_>, Vec<_>) = wait.iter().copied().unzip();
        let batch = vk::SubmitInfo::default().command_buffers(lists).wait_semaphores(&semaphores).wait_dst_stage_mask(&stages).signal_semaphores(signal);
        let batches = [batch];
        let _held = self.queue_lock();
        // With nothing to run and nothing to signal but the fence, no batch at all: the fence then follows all earlier work.
        let batches = if lists.is_empty() && wait.is_empty() && signal.is_empty() { &batches[..0] } else { &batches[..] };
        said("submit", unsafe { self.device.queue_submit(self.queue, batches, fence) })
    }

    /// `lists` in one batch that first waits for each timeline semaphore of `waits` to reach its
    /// value (every stage) and then raises each of `signals` to its value, and `fence` (null:
    /// none) after it; with nothing to run, wait for or signal, the fence alone.
    pub fn submit_timeline(&self, lists: &[vk::CommandBuffer], waits: &[(vk::Semaphore, u64)], signals: &[(vk::Semaphore, u64)], fence: vk::Fence) -> Res<()> {
        let (ws, wv): (Vec<_>, Vec<_>) = waits.iter().copied().unzip();
        let (ss, sv): (Vec<_>, Vec<_>) = signals.iter().copied().unzip();
        let stages = vec![vk::PipelineStageFlags::ALL_COMMANDS; ws.len()];
        let mut values = vk::TimelineSemaphoreSubmitInfo::default().wait_semaphore_values(&wv).signal_semaphore_values(&sv);
        let batch = vk::SubmitInfo::default().command_buffers(lists).wait_semaphores(&ws).wait_dst_stage_mask(&stages).signal_semaphores(&ss).push_next(&mut values);
        let batches = [batch];
        let _held = self.queue_lock();
        let batches = if lists.is_empty() && waits.is_empty() && signals.is_empty() { &batches[..0] } else { &batches[..] };
        said("submit", unsafe { self.device.queue_submit(self.queue, batches, fence) })
    }

    /// One batch with both kinds of semaphore: it waits for the binary ones of `wait` (at their
    /// stages) and for each timeline one of `waits` to reach its value (every stage), then
    /// signals the binary ones of `signal` and raises each of `signals` to its value; `fence`
    /// (null: none) after it. A binary semaphore's value in the list is ignored (0).
    pub fn submit_both(&self, lists: &[vk::CommandBuffer], wait: &[(vk::Semaphore, vk::PipelineStageFlags)], signal: &[vk::Semaphore], waits: &[(vk::Semaphore, u64)], signals: &[(vk::Semaphore, u64)], fence: vk::Fence) -> Res<()> {
        let (mut ws, mut stages): (Vec<_>, Vec<_>) = wait.iter().copied().unzip();
        let mut wv = vec![0u64; ws.len()];
        for &(s, v) in waits {
            ws.push(s);
            stages.push(vk::PipelineStageFlags::ALL_COMMANDS);
            wv.push(v);
        }
        let mut ss = signal.to_vec();
        let mut sv = vec![0u64; ss.len()];
        for &(s, v) in signals {
            ss.push(s);
            sv.push(v);
        }
        let mut values = vk::TimelineSemaphoreSubmitInfo::default().wait_semaphore_values(&wv).signal_semaphore_values(&sv);
        let batch = vk::SubmitInfo::default().command_buffers(lists).wait_semaphores(&ws).wait_dst_stage_mask(&stages).signal_semaphores(&ss).push_next(&mut values);
        let _held = self.queue_lock();
        said("submit", unsafe { self.device.queue_submit(self.queue, &[batch], fence) })
    }

    /// A timeline semaphore at `initial` (a Direct3D fence's card side).
    pub fn timeline(&self, initial: u64) -> Res<vk::Semaphore> {
        let mut kind = vk::SemaphoreTypeCreateInfo::default().semaphore_type(vk::SemaphoreType::TIMELINE).initial_value(initial);
        let s = said("a timeline semaphore", unsafe { self.device.create_semaphore(&vk::SemaphoreCreateInfo::default().push_next(&mut kind), None) })?;
        census::made(census::Kind::Semaphore, 1);
        Ok(s)
    }

    /// A semaphore of `timeline`'s destroyed, and counted gone (`census`).
    ///
    /// # Safety
    /// Nothing given to the card may still wait for or signal it.
    pub unsafe fn destroy_semaphore(&self, semaphore: vk::Semaphore) {
        unsafe { self.device.destroy_semaphore(semaphore, None) };
        census::gone(census::Kind::Semaphore, 1);
    }

    /// A timeline semaphore raised to `value` from the processor.
    pub fn signal_timeline(&self, semaphore: vk::Semaphore, value: u64) -> Res<()> {
        said("a semaphore's signal", unsafe { self.device.signal_semaphore(&vk::SemaphoreSignalInfo::default().semaphore(semaphore).value(value)) })
    }

    /// A timeline semaphore's value now.
    pub fn timeline_value(&self, semaphore: vk::Semaphore) -> Res<u64> {
        said("a semaphore's value", unsafe { self.device.get_semaphore_counter_value(semaphore) })
    }

    /// Whether sparse resources can be made and bound here: sparse binding on the card and its
    /// queue, and the timeline semaphore that orders the binds (`bind_sparse`).
    pub fn sparse(&self) -> bool {
        self.order.is_some()
    }

    /// A buffer of `size` bytes whose memory is bound in pieces later (sparse binding and
    /// residency: its unbound pieces read zeros where the card says so), usable as `buffer`'s
    /// are; with what its memory must be (types, line, whole size).
    pub fn sparse_buffer(&self, size: u64) -> Res<(vk::Buffer, vk::MemoryRequirements)> {
        use vk::BufferUsageFlags as U;
        if !self.sparse() {
            return Err(format!("vk: {} binds no sparse memory (sparseBinding, a queue that binds, timeline semaphores)", self.name));
        }
        let mut usage = U::TRANSFER_SRC | U::TRANSFER_DST | U::UNIFORM_BUFFER | U::STORAGE_BUFFER | U::INDEX_BUFFER | U::VERTEX_BUFFER | U::INDIRECT_BUFFER | U::UNIFORM_TEXEL_BUFFER | U::STORAGE_TEXEL_BUFFER;
        if self.facts.buffer_device_address {
            usage |= U::SHADER_DEVICE_ADDRESS;
        }
        let info = vk::BufferCreateInfo::default().size(size).usage(usage).flags(vk::BufferCreateFlags::SPARSE_BINDING | vk::BufferCreateFlags::SPARSE_RESIDENCY);
        let b = said("a sparse buffer", unsafe { self.device.create_buffer(&info, None) })?;
        census::made(census::Kind::Buffer, 1);
        self.address_made();
        Ok((b, unsafe { self.device.get_buffer_memory_requirements(b) }))
    }

    /// A sparse picture's memory: what it must be (types, line, whole size) and how its
    /// planes lie in it (block shape, mip tail).
    pub fn sparse_image_needs(&self, image: vk::Image) -> (vk::MemoryRequirements, Vec<vk::SparseImageMemoryRequirements>) {
        unsafe { (self.device.get_image_memory_requirements(image), self.device.get_image_sparse_memory_requirements(image)) }
    }

    /// The sparse shapes a picture of this kind may have; empty when the card makes no
    /// sparse picture of it.
    pub fn sparse_image_format(&self, format: vk::Format, ty: vk::ImageType, samples: vk::SampleCountFlags, usage: vk::ImageUsageFlags) -> Vec<vk::SparseImageFormatProperties> {
        unsafe { self.instance.get_physical_device_sparse_image_format_properties(self.physical, format, ty, samples, usage, vk::ImageTiling::OPTIMAL) }
    }

    /// Sparse memory bound and unbound (a bind with no memory takes it back): after all
    /// that was submitted before is done on the card, and before anything submitted after
    /// starts, as Direct3D orders UpdateTileMappings on its queue. Under the queue's lock, a
    /// submission that signals the order semaphore, the bind waiting for it and signalling
    /// the next value, and a submission that waits for that (a wait holds all that is
    /// submitted later). An error is the driver's word.
    pub fn bind_sparse(&self, buffers: &[vk::SparseBufferMemoryBindInfo<'_>], opaque: &[vk::SparseImageOpaqueMemoryBindInfo<'_>], images: &[vk::SparseImageMemoryBindInfo<'_>]) -> Res<()> {
        self.bind_sparse_after(&[], buffers, opaque, images, vk::Fence::null())
    }

    /// `bind_sparse` with `lists` run first, in the same step under the queue's lock (nothing
    /// submitted by others comes between them), and `fence` (null: none) signalled once the
    /// bind is done.
    pub fn bind_sparse_after(&self, lists: &[vk::CommandBuffer], buffers: &[vk::SparseBufferMemoryBindInfo<'_>], opaque: &[vk::SparseImageOpaqueMemoryBindInfo<'_>], images: &[vk::SparseImageMemoryBindInfo<'_>], fence: vk::Fence) -> Res<()> {
        let Some((order, value)) = &self.order else { return Err(format!("vk: {} binds no sparse memory", self.name)) };
        let _held = self.queue_lock();
        let mut v = value.lock().unwrap_or_else(|e| e.into_inner());
        let (before, bound) = (*v + 1, *v + 2);
        let s = [*order];
        let all = [vk::PipelineStageFlags::ALL_COMMANDS];
        unsafe {
            // All earlier work done: an empty batch's signal follows everything before it.
            let mut t = vk::TimelineSemaphoreSubmitInfo::default().signal_semaphore_values(std::slice::from_ref(&before));
            said("a submission before a sparse bind", self.device.queue_submit(self.queue, &[vk::SubmitInfo::default().command_buffers(lists).signal_semaphores(&s).push_next(&mut t)], vk::Fence::null()))?;
            let (w, g) = ([before], [bound]);
            let mut t = vk::TimelineSemaphoreSubmitInfo::default().wait_semaphore_values(&w).signal_semaphore_values(&g);
            let info = vk::BindSparseInfo::default().wait_semaphores(&s).signal_semaphores(&s).buffer_binds(buffers).image_opaque_binds(opaque).image_binds(images).push_next(&mut t);
            said("a sparse bind", self.device.queue_bind_sparse(self.queue, &[info], vk::Fence::null()))?;
            // Nothing later starts before the bind is done: an empty batch's wait holds all after it.
            let mut t = vk::TimelineSemaphoreSubmitInfo::default().wait_semaphore_values(std::slice::from_ref(&bound));
            said("a submission after a sparse bind", self.device.queue_submit(self.queue, &[vk::SubmitInfo::default().wait_semaphores(&s).wait_dst_stage_mask(&all).push_next(&mut t)], fence))?;
        }
        *v = bound;
        Ok(())
    }

    /// What the card says of a format: what a picture of it may be used for (linear and
    /// optimal tiling) and what a buffer of it may.
    pub fn format_properties(&self, format: vk::Format) -> vk::FormatProperties {
        unsafe { self.instance.get_physical_device_format_properties(self.physical, format) }
    }

    /// What a picture of this format, type, use and flags may be on the card (its largest
    /// size, levels, layers and sample counts); None when the card makes no such picture.
    pub fn image_format_properties(&self, format: vk::Format, ty: vk::ImageType, usage: vk::ImageUsageFlags, flags: vk::ImageCreateFlags) -> Option<vk::ImageFormatProperties> {
        unsafe { self.instance.get_physical_device_image_format_properties(self.physical, format, ty, vk::ImageTiling::OPTIMAL, usage, flags) }.ok()
    }

    /// Whether pictures can be shown on a window at all: the system's Vulkan makes surfaces
    /// and the card has swap chains.
    pub fn shows(&self) -> bool {
        self.swapchain.is_some()
    }

    /// The surface of an X window (Xlib's display and window), when the card's queue can show
    /// on it.
    ///
    /// # Safety
    /// `display` must be an open Xlib display and `window` a window of it, both alive for as
    /// long as the surface is.
    #[cfg(target_os = "linux")]
    pub unsafe fn xlib_surface(&self, display: *mut c_void, window: u64) -> Res<vk::SurfaceKHR> {
        let (Some((s, x)), Some(_)) = (&self.surface, &self.swapchain) else {
            return Err(format!("vk: {} cannot show on a window (VK_KHR_surface, VK_KHR_xlib_surface and VK_KHR_swapchain are needed)", self.name));
        };
        let surface = said("a window's surface", unsafe { x.create_xlib_surface(&vk::XlibSurfaceCreateInfoKHR::default().dpy(display as *mut _).window(window as _), None) })?;
        match unsafe { s.get_physical_device_surface_support(self.physical, self.family, surface) } {
            Ok(true) => Ok(surface),
            other => {
                unsafe { s.destroy_surface(surface, None) };
                Err(format!("vk: {} cannot show on this window's surface ({other:?})", self.name))
            }
        }
    }

    /// A surface given back; its chain must be gone already.
    ///
    /// # Safety
    /// Nothing may use `surface` any more.
    pub unsafe fn destroy_surface(&self, surface: vk::SurfaceKHR) {
        if let Some((s, _)) = &self.surface {
            unsafe { s.destroy_surface(surface, None) };
        }
    }

    /// A swap chain on `surface`, at the surface's own size (`size` where the surface leaves
    /// it open). `srgb`: its pictures are of a format that encodes what is written to them
    /// with the sRGB curve (for linear content); else of a plain 8-bit format (for content
    /// that is already encoded). `pacing`: the present mode (see `Pacing`). `old`: the chain
    /// this one replaces, which is then retired but not destroyed.
    /// An error names what the surface lacks.
    pub fn chain(&self, surface: vk::SurfaceKHR, size: (u32, u32), srgb: bool, pacing: Pacing, old: Option<&Chain>) -> Res<Chain> {
        let (Some((s, _)), Some(sw)) = (&self.surface, &self.swapchain) else { return Err(format!("vk: {} has no swap chains", self.name)) };
        unsafe {
            let caps = said("the surface's capabilities", s.get_physical_device_surface_capabilities(self.physical, surface))?;
            let formats = said("the surface's formats", s.get_physical_device_surface_formats(self.physical, surface))?;
            let modes = said("the surface's present modes", s.get_physical_device_surface_present_modes(self.physical, surface))?;
            let wanted: &[vk::Format] = if srgb { &[vk::Format::B8G8R8A8_SRGB, vk::Format::R8G8B8A8_SRGB] } else { &[vk::Format::B8G8R8A8_UNORM, vk::Format::R8G8B8A8_UNORM] };
            let format = wanted.iter().find_map(|w| formats.iter().find(|f| f.format == *w && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR)).ok_or_else(|| format!("vk: the surface shows none of {wanted:?} (it has {:?})", formats.iter().map(|f| f.format).collect::<Vec<_>>()))?;
            let extent = if caps.current_extent.width == u32::MAX {
                vk::Extent2D { width: size.0.clamp(caps.min_image_extent.width, caps.max_image_extent.width), height: size.1.clamp(caps.min_image_extent.height, caps.max_image_extent.height) }
            } else {
                caps.current_extent
            };
            if extent.width == 0 || extent.height == 0 {
                return Err("vk: the surface has no size (its window is minimised or gone)".to_string());
            }
            let mode = pacing.mode(&modes)?;
            let readable = caps.supported_usage_flags.contains(vk::ImageUsageFlags::TRANSFER_SRC);
            if !caps.supported_usage_flags.contains(vk::ImageUsageFlags::TRANSFER_DST) {
                return Err("vk: the surface's pictures cannot be copied to".to_string());
            }
            let count = (caps.min_image_count + 1).min(if caps.max_image_count == 0 { u32::MAX } else { caps.max_image_count });
            let alpha = [vk::CompositeAlphaFlagsKHR::OPAQUE, vk::CompositeAlphaFlagsKHR::INHERIT].into_iter().find(|a| caps.supported_composite_alpha.contains(*a)).unwrap_or(vk::CompositeAlphaFlagsKHR::OPAQUE);
            let info = vk::SwapchainCreateInfoKHR::default()
                .surface(surface)
                .min_image_count(count)
                .image_format(format.format)
                .image_color_space(format.color_space)
                .image_extent(extent)
                .image_array_layers(1)
                .image_usage(vk::ImageUsageFlags::TRANSFER_DST | if readable { vk::ImageUsageFlags::TRANSFER_SRC } else { vk::ImageUsageFlags::empty() })
                .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
                .pre_transform(caps.current_transform)
                .composite_alpha(alpha)
                .present_mode(mode)
                .clipped(true)
                .old_swapchain(old.map_or(vk::SwapchainKHR::null(), |o| o.swapchain));
            let swapchain = said("a swap chain", sw.create_swapchain(&info, None))?;
            let images = match sw.get_swapchain_images(swapchain) {
                Ok(i) => i,
                Err(e) => {
                    sw.destroy_swapchain(swapchain, None);
                    return Err(format!("vk: the swap chain's pictures: {e:?}"));
                }
            };
            Ok(Chain { swapchain, images, format: format.format, extent, readable, immediate: mode == vk::PresentModeKHR::IMMEDIATE || mode == vk::PresentModeKHR::MAILBOX, mode, offered: modes })
        }
    }

    /// A chain given back.
    ///
    /// # Safety
    /// The card must be done with the chain's pictures, and nothing may use them any more.
    pub unsafe fn destroy_chain(&self, chain: &Chain) {
        if let Some(sw) = &self.swapchain {
            unsafe { sw.destroy_swapchain(chain.swapchain, None) };
        }
    }

    /// The chain's next picture to draw to: its index, and `signal` is signalled when the
    /// picture may be written. Waits for one to be free.
    pub fn acquire(&self, chain: &Chain, signal: vk::Semaphore) -> Res<(u32, Shown)> {
        let Some(sw) = &self.swapchain else { return Err(format!("vk: {} has no swap chains", self.name)) };
        match unsafe { sw.acquire_next_image(chain.swapchain, u64::MAX, signal, vk::Fence::null()) } {
            Ok((index, stale)) => Ok((index, Shown::Ok { stale })),
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => Ok((0, Shown::OutOfDate)),
            Err(e) => Err(format!("vk: the swap chain's next picture: {e:?}")),
        }
    }

    /// Picture `index` of the chain handed to the system to show, once `wait` is signalled.
    pub fn present(&self, chain: &Chain, index: u32, wait: vk::Semaphore) -> Res<Shown> {
        let Some(sw) = &self.swapchain else { return Err(format!("vk: {} has no swap chains", self.name)) };
        let (chains, indices, waits) = ([chain.swapchain], [index], [wait]);
        let info = vk::PresentInfoKHR::default().swapchains(&chains).image_indices(&indices).wait_semaphores(&waits);
        let _held = self.queue_lock();
        match unsafe { sw.queue_present(self.queue, &info) } {
            Ok(stale) => Ok(Shown::Ok { stale }),
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => Ok(Shown::OutOfDate),
            Err(e) => Err(format!("vk: the present: {e:?}")),
        }
    }

    /// The card's clock and the processor's monotonic clock (CLOCK_MONOTONIC) read at one
    /// moment: (card ticks, as `vkCmdWriteTimestamp` writes them; nanoseconds of the monotonic
    /// clock; how far apart the two reads may be, in nanoseconds). An error when the card cannot
    /// calibrate the two (VK_EXT_calibrated_timestamps with both domains).
    pub fn calibrated(&self) -> Res<(u64, u64, u64)> {
        let Some(c) = &self.calibration else {
            return Err(format!("vk: {} cannot read its clock together with the monotonic clock (VK_EXT_calibrated_timestamps with the device and CLOCK_MONOTONIC domains)", self.name));
        };
        let info = [vk::CalibratedTimestampInfoEXT::default().time_domain(vk::TimeDomainEXT::DEVICE), vk::CalibratedTimestampInfoEXT::default().time_domain(vk::TimeDomainEXT::CLOCK_MONOTONIC)];
        let (t, deviation) = said("the calibrated clocks", unsafe { c.get_calibrated_timestamps(&info) })?;
        Ok((t[0], t[1], deviation))
    }

    /// Record with `record`, submit, and wait until the card is done.
    pub fn run(&self, record: impl FnOnce(vk::CommandBuffer)) -> Res<()> {
        let d = &self.device;
        unsafe {
            let pool = said("a command pool", d.create_command_pool(&vk::CommandPoolCreateInfo::default().queue_family_index(self.family), None))?;
            let r = (|| {
                let list = said("a command list", d.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(pool).level(vk::CommandBufferLevel::PRIMARY).command_buffer_count(1)))?[0];
                said("begin", d.begin_command_buffer(list, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT)))?;
                record(list);
                said("end", d.end_command_buffer(list))?;
                let fence = said("a fence", d.create_fence(&vk::FenceCreateInfo::default(), None))?;
                let lists = [list];
                let r = self.submit(&lists, &[], &[], fence).and_then(|()| said("the wait for the card", d.wait_for_fences(&[fence], true, 10_000_000_000)));
                d.destroy_fence(fence, None);
                r
            })();
            d.destroy_command_pool(pool, None);
            r
        }
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            if let Some((o, _)) = self.order.take() {
                self.device.destroy_semaphore(o, None);
            }
            if let Some(s) = self.settle.take() {
                self.device.destroy_semaphore(s.timeline, None);
                self.device.destroy_command_pool(s.pool, None);
                self.device.destroy_buffer(s.buffer, None);
                self.device.free_memory(s.memory, None);
            }
            self.device.destroy_device(None);
            if let Some((utils, m)) = self.messenger.take() {
                utils.destroy_debug_utils_messenger(m, None);
            }
            self.instance.destroy_instance(None);
        }
    }
}

/// A dma-buf of the `size` bytes at `offset` of the memory file `memfd`, made by the kernel's
/// udmabuf device (`/dev/udmabuf`, UDMABUF_CREATE): the file must have been made with
/// MFD_ALLOW_SEALING and carry F_SEAL_SHRINK (and not F_SEAL_WRITE), and `offset` and `size`
/// must sit on the page. The kernel pins the file's pages of that range at once (allocating
/// those not yet there) and holds them while the dma-buf lives. The refusal is the kernel's
/// word (its errno) with what was asked.
#[cfg(target_os = "linux")]
pub fn udmabuf(memfd: i32, offset: u64, size: u64) -> Res<std::os::fd::OwnedFd> {
    use std::os::fd::{AsRawFd, FromRawFd};
    extern "C" {
        fn ioctl(fd: i32, request: u64, ...) -> i32;
    }
    #[repr(C)]
    struct Create {
        memfd: u32,
        flags: u32,
        offset: u64,
        size: u64,
    }
    // _IOW('u', 0x42, struct udmabuf_create): write, 24 bytes, type 'u', number 0x42.
    const UDMABUF_CREATE: u64 = 1 << 30 | (std::mem::size_of::<Create>() as u64) << 16 | (b'u' as u64) << 8 | 0x42;
    const UDMABUF_FLAGS_CLOEXEC: u32 = 1;
    static DEVICE: std::sync::OnceLock<Result<std::fs::File, String>> = std::sync::OnceLock::new();
    let device = DEVICE.get_or_init(|| std::fs::OpenOptions::new().read(true).write(true).open("/dev/udmabuf").map_err(|e| format!("vk: /dev/udmabuf cannot be opened: {e}"))).as_ref().map_err(|e| e.clone())?;
    let ask = Create { memfd: memfd as u32, flags: UDMABUF_FLAGS_CLOEXEC, offset, size };
    let fd = unsafe { ioctl(device.as_raw_fd(), UDMABUF_CREATE, &ask as *const Create) };
    if fd < 0 {
        return Err(format!("vk: udmabuf refused {size:#x} bytes at offset {offset:#x} of memory file {memfd}: {}", std::io::Error::last_os_error()));
    }
    Ok(unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) })
}

pub mod bindings;
pub mod census;

#[cfg(test)]
mod tests;

/// The card's fault report read from any thread (`Card::fault_watch`).
#[derive(Clone)]
pub struct FaultWatch(ash::ext::device_fault::Device);

impl FaultWatch {
    /// The addresses the card reports faults at, with their kinds (empty: none reported); None
    /// when the report cannot be read.
    pub fn addresses(&self) -> Option<Vec<(u64, vk::DeviceFaultAddressTypeEXT)>> {
        unsafe {
            let mut counts = vk::DeviceFaultCountsEXT::default();
            let r = (self.0.fp().get_device_fault_info_ext)(self.0.device(), &mut counts, std::ptr::null_mut());
            if r != vk::Result::SUCCESS && r != vk::Result::INCOMPLETE {
                return None;
            }
            if counts.address_info_count == 0 {
                return Some(Vec::new());
            }
            let mut addresses = vec![vk::DeviceFaultAddressInfoEXT::default(); counts.address_info_count as usize];
            let mut vendors = vec![vk::DeviceFaultVendorInfoEXT::default(); counts.vendor_info_count as usize];
            counts.vendor_binary_size = 0;
            let mut info = vk::DeviceFaultInfoEXT { p_address_infos: addresses.as_mut_ptr(), p_vendor_infos: vendors.as_mut_ptr(), ..Default::default() };
            let r = (self.0.fp().get_device_fault_info_ext)(self.0.device(), &mut counts, &mut info);
            if r != vk::Result::SUCCESS && r != vk::Result::INCOMPLETE {
                return None;
            }
            addresses.truncate(counts.address_info_count as usize);
            Some(addresses.iter().map(|a| (a.reported_address, a.address_type)).collect())
        }
    }
}
