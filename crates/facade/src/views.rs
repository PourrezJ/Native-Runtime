//! The descriptor heaps as Vulkan sees them: what a program reads through a heap.
//!
//! The model (the binding contract is the translator's, `crate::spirv` lists it):
//! - **A shader-visible view heap is two Vulkan descriptor sets** (`HeapSet`), each of one
//!   binding: an array of Vulkan's mutable descriptors (VK_EXT_mutable_descriptor_type) as long
//!   as the heap, the picture set's of the two kinds a picture's view becomes (sampled, storage),
//!   the buffer set's of the four a buffer's view becomes (uniform or storage, plain or typed).
//!   Slot `k` of the heap is element `k` of both: its view in the set of its kind, the null
//!   descriptor in the other, so a program reading the slot through a variable of the other kind
//!   reads zeros, never a picture's descriptor taken for a buffer's or the reverse. The sets are
//!   made with the heap and live as long; their bindings are updated after binding, partly bound,
//!   of a variable count (descriptor indexing), so binding a heap to a list (SetDescriptorHeaps)
//!   is binding its sets, and a view written into the heap at any time reaches every list that
//!   runs after.
//! - **A shader-visible sampler heap** is likewise a set of one binding of samplers.
//! - **A descriptor is written into the set before any work that may read it reaches the card**:
//!   CreateShaderResourceView, CreateUnorderedAccessView, CreateConstantBufferView and
//!   CreateSampler at a slot of a shader-visible heap, and CopyDescriptorsSimple into one
//!   (`crate::descriptors` calls `HeapSet::write` with the slot's new record), go into the
//!   writing thread's batch of slot writes, made a few hundred at a time and all of them before
//!   every submission and every processor signal; each slot ends with its last write
//!   (`HeapSet::write_after`). A descriptor of a resource whose card address range is not yet in
//!   the card's address map is held until it is, and written before the next submission in any
//!   case: its writer does not wait for the card nor for another writer.
//!   A heap that is not shader-visible has no
//!   set: its records are copied out of it, and the copy makes the Vulkan descriptor from the
//!   record (`descriptor`), as the program will read it.
//! - **The Vulkan objects a descriptor needs** (a picture's view, a typed buffer's view, a
//!   sampler) are made from the record when first needed and kept, one per distinct
//!   description: a picture's and a buffer's views belong to their resource and go when it
//!   goes (`forget_image`, `forget_buffer`), as Direct3D lets a view outlive its resource as
//!   long as it is not used; samplers are kept for the run (there are few distinct ones).
//! - Every view of a picture is in the GENERAL layout (`crate::work`'s rule: a texture is in
//!   GENERAL in every state but the render-target and depth-write ones).
//!
//! The root's own descriptors (constants, root views) and static samplers are not here: the
//! pipeline's layout has them (`crate::pipelines`), the constants and root views pushed with
//! each draw (`crate::work`).

use crate::descriptors::Slot;
use crate::Win32::Graphics::Direct3D12::*;
use crate::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use std::collections::HashMap;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, OnceLock};
use vk::ash::vk as raw;

/// A fault of a kind said on the error stream the first time it is met (with what it was), and
/// counted after.
pub(crate) fn once(kind: &str, what: impl FnOnce() -> String) {
    static SAID: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);
    let mut s = SAID.lock().unwrap_or_else(|e| e.into_inner());
    let n = s.get_or_insert_with(HashMap::new).entry(kind.to_string()).or_insert(0);
    *n += 1;
    if *n == 1 {
        eprintln!("facade: {kind}: {} (said once)", what());
    }
}

/// What the card was given and refused, said on the error stream every five seconds while it
/// changes (started by the first pipeline): pipelines made and refused, draws and dispatches
/// recorded and left out, descriptors written into heaps' sets and not made.
pub(crate) struct Tally {
    pub pipelines: std::sync::atomic::AtomicU64,
    pub refused: std::sync::atomic::AtomicU64,
    pub recorded: std::sync::atomic::AtomicU64,
    pub left_out: std::sync::atomic::AtomicU64,
    pub descriptors: std::sync::atomic::AtomicU64,
    pub not_made: std::sync::atomic::AtomicU64,
}
pub(crate) static TALLY: Tally = Tally { pipelines: AtomicU64::new(0), refused: AtomicU64::new(0), recorded: AtomicU64::new(0), left_out: AtomicU64::new(0), descriptors: AtomicU64::new(0), not_made: AtomicU64::new(0) };

impl Tally {
    pub(crate) fn add(&self, what: &'static std::sync::atomic::AtomicU64) {
        // The draws' count is added to the shared one 64 at a time by each thread: every
        // recording thread counts each draw, and one count all of them wrote at once was a line
        // they passed between them. (The others are rare, and exact where a test reads them.)
        thread_local! {
            static DRAWS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
        }
        let n = if std::ptr::eq(what, &self.recorded) {
            DRAWS.with(|c| {
                let n = c.get() + 1;
                c.set(if n >= 64 { 0 } else { n });
                if n >= 64 { n } else { 0 }
            })
        } else {
            1
        };
        if n != 0 {
            what.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
        }
        static STARTED: std::sync::Once = std::sync::Once::new();
        STARTED.call_once(|| {
            let _ = std::thread::Builder::new().name("facade: the tally".into()).spawn(|| {
                let mut last = [0u64; 6];
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    let t = &TALLY;
                    let now = [&t.pipelines, &t.refused, &t.recorded, &t.left_out, &t.descriptors, &t.not_made].map(|a| a.load(std::sync::atomic::Ordering::Relaxed));
                    if now != last {
                        let kept = crate::work::RELEASED_AFTER_CARD.load(std::sync::atomic::Ordering::Relaxed);
                        let nulled = crate::descriptors::MADE_NULL_AT_RELEASE.load(std::sync::atomic::Ordering::Relaxed);
                        let waits = crate::work::WAITS_ON_CARD.load(std::sync::atomic::Ordering::Relaxed);
                        let empty = EMPTY_MADE_NULL.load(std::sync::atomic::Ordering::Relaxed);
                        let r = std::sync::atomic::Ordering::Relaxed;
                        let (settles, settle_us, settle_max) = (vk::SETTLES.load(r), vk::SETTLE_US.load(r), vk::SETTLE_MAX_US.load(r));
                        // The card's memory as the driver counts it (MiB used of the budget), its own and the processor's.
                        let memory = shared().ok().map_or(String::new(), |s| {
                            let h = s.card.budget();
                            let of = |local: bool, f: fn(&vk::HeapUse) -> u64| h.iter().filter(|x| x.device_local == local).map(f).sum::<u64>() >> 20;
                            let (ours_local, ours_other) = s.card.allocated();
                            format!("; card memory used {} of {} MiB, processor memory given {} of {} MiB (of which allocated or imported by us: {} and {} MiB; pinned processor memory {} MiB, processor-memory heaps {} MiB, allocators' upload blocks {} MiB, allocators {}, their resets {})", of(true, |x| x.usage), of(true, |x| x.budget), of(false, |x| x.usage), of(false, |x| x.budget), ours_local >> 20, ours_other >> 20, crate::card::pinned_bytes() >> 20, crate::card::SYSTEM_HEAPS.load(r) >> 20, crate::work::UPLOAD_CHUNKS.load(r) >> 20, crate::work::ALLOCATORS.load(r), crate::work::RESETS.load(r))
                        });
                        eprintln!("facade: pipelines made {}, refused {}; draws and dispatches recorded {}, left out {}; heap descriptors written {}, not made {}; resources let go while the card had work given before (kept until it was done) {kept}; shown slots of resources that went made null {nulled}; empty records given the null descriptor {empty}; queue waits on the card {waits}; address map settles waited for {settles} ({settle_us} us in all, the longest {settle_max} us); slot writes held for the address map {} (processor signals raised behind them {}; the processor's waits for them: at a submission {}, {} us; at a processor's signal {}, {} us; settles seen done after their submission, under 0.25/1/4/16/64 ms and over: {:?}); typed buffer views made {}, let go {} (shown nowhere) and {} (with their buffer), kept by a write waiting {}{memory}", now[0], now[1], now[2], now[3], now[4], now[5], HELD_EVER.load(r), SIGNALS_HELD.load(r), FLUSH_WAITS[0].load(r), FLUSH_WAIT_US[0].load(r), FLUSH_WAITS[1].load(r), FLUSH_WAIT_US[1].load(r), vk::SETTLE_LATENCY.each_ref().map(|a| a.load(r)), TEXELS_MADE.load(r), TEXELS_SWEPT.load(r), TEXELS_WITH_BUFFER.load(r), TEXELS_KEPT_BY_WRITE.load(r));
                        last = now;
                    }
                }
            });
        });
    }
}

/// The kinds a view heap's picture set may hold: its mutable binding's list.
const PICTURE_KINDS: [raw::DescriptorType; 2] = [raw::DescriptorType::SAMPLED_IMAGE, raw::DescriptorType::STORAGE_IMAGE];
/// The kinds a view heap's buffer set may hold (plain and typed buffers, read or written).
const BUFFER_KINDS: [raw::DescriptorType; 4] = [
    raw::DescriptorType::UNIFORM_TEXEL_BUFFER,
    raw::DescriptorType::STORAGE_TEXEL_BUFFER,
    raw::DescriptorType::UNIFORM_BUFFER,
    raw::DescriptorType::STORAGE_BUFFER,
];
/// Every kind a view heap's slot may hold (the two sets' lists together).
pub(crate) const VIEW_KINDS: usize = PICTURE_KINDS.len() + BUFFER_KINDS.len();

/// What every pipeline's layout shares: the layouts of a view heap's two sets (pictures, and
/// buffers) and a sampler heap's set, as long as the largest heaps the card allows
/// (`crate::features::visible_heap_sizes`), and a heap's sets of one slot for a list that has
/// no heap of that type bound.
pub(crate) struct Shared {
    pub card: Arc<vk::Card>,
    pub views: raw::DescriptorSetLayout,
    pub view_buffers: raw::DescriptorSetLayout,
    pub samplers: raw::DescriptorSetLayout,
    pub most_views: u32,
    pub most_samplers: u32,
    pub no_views: HeapSet,
    pub no_samplers: HeapSet,
}

/// The shared layouts, made at the first ask; why there are none on a card that lacks what
/// they need (descriptor indexing, mutable descriptors, push descriptors, null descriptors),
/// the same at every ask.
pub(crate) fn shared() -> Result<&'static Shared, String> {
    static S: OnceLock<Result<Shared, String>> = OnceLock::new();
    S.get_or_init(|| {
        let card = crate::card::shared()?;
        let e = card.enabled();
        let mut lacks = Vec::new();
        if !card.facts().descriptor_indexing {
            lacks.push("descriptor indexing");
        }
        if !e.mutable {
            lacks.push("mutable descriptors (VK_EXT_mutable_descriptor_type)");
        }
        if e.push_descriptors == 0 {
            lacks.push("push descriptors (VK_KHR_push_descriptor)");
        }
        // A slot's descriptor in the set of the other kind is the null one (`HeapSet::write_made`).
        if !e.null_descriptor {
            lacks.push("null descriptors (VK_EXT_robustness2's nullDescriptor)");
        }
        if !lacks.is_empty() {
            return Err(format!("{} has no {}: no program can be given a descriptor heap", card.name(), lacks.join(", no ")));
        }
        // The diagnostics' clock starts with the heaps (`run_ms`).
        let _ = run_ms();
        let (most_views, most_samplers) = crate::features::visible_heap_sizes(&card);
        let views = set_layout(&card, Some(&PICTURE_KINDS), most_views)?;
        let view_buffers = set_layout(&card, Some(&BUFFER_KINDS), most_views)?;
        let samplers = set_layout(&card, None, most_samplers)?;
        let no_views = HeapSet::made(&card, views, Some(view_buffers), 1)?;
        let no_samplers = HeapSet::made(&card, samplers, None, 1)?;
        Ok(Shared { card, views, view_buffers, samplers, most_views, most_samplers, no_views, no_samplers })
    })
    .as_ref()
    .map_err(|e| e.clone())
}

/// A heap set's layout: one binding of `most` descriptors (mutable ones of the `kinds` given,
/// or samplers), updated after binding, partly bound, of a variable count.
fn set_layout(card: &vk::Card, kinds: Option<&[raw::DescriptorType]>, most: u32) -> Result<raw::DescriptorSetLayout, String> {
    use raw::DescriptorBindingFlags as F;
    let flags = [F::UPDATE_AFTER_BIND | F::UPDATE_UNUSED_WHILE_PENDING | F::PARTIALLY_BOUND | F::VARIABLE_DESCRIPTOR_COUNT];
    let ty = if kinds.is_none() { raw::DescriptorType::SAMPLER } else { raw::DescriptorType::MUTABLE_EXT };
    let bindings = [raw::DescriptorSetLayoutBinding::default().binding(0).descriptor_type(ty).descriptor_count(most).stage_flags(raw::ShaderStageFlags::ALL)];
    let lists = [raw::MutableDescriptorTypeListEXT::default().descriptor_types(kinds.unwrap_or(&[]))];
    let mut mutable = raw::MutableDescriptorTypeCreateInfoEXT::default().mutable_descriptor_type_lists(&lists);
    let mut binding_flags = raw::DescriptorSetLayoutBindingFlagsCreateInfo::default().binding_flags(&flags);
    let mut info = raw::DescriptorSetLayoutCreateInfo::default().flags(raw::DescriptorSetLayoutCreateFlags::UPDATE_AFTER_BIND_POOL).bindings(&bindings).push_next(&mut binding_flags);
    if kinds.is_some() {
        info = info.push_next(&mut mutable);
    }
    unsafe { card.device.create_descriptor_set_layout(&info, None) }.inspect(|_| vk::census::made(vk::census::Kind::SetLayout, 1)).map_err(|e| format!("vk: a descriptor heap's set layout ({most} {}): {e:?}", if kinds.is_none() { "samplers" } else { "views" }))
}

/// A shader-visible heap's Vulkan sets: its pool, the set its slots' pictures are in (for a
/// sampler heap: its samplers), for a view heap the set its slots' buffers are in, and a lock
/// (Vulkan asks a set's writes to be made one at a time). Slot `k` of a view heap is element
/// `k` of both sets: a picture's view there, with the null descriptor at `k` of the buffer set;
/// a buffer's (plain or typed) there, with the null picture at `k` of the picture set. A
/// program's picture variables read the picture set, its buffer variables the buffer set
/// (`crate::pipelines`), so a read of a slot through a variable of the other kind than its view
/// (the game's programs read table entries raw that may hold a texture's view) reads the null
/// descriptor, zeros, never one kind's descriptor taken for the other's: on an AMD card a
/// picture's descriptor read as a buffer's is a wild address, and a scalar load there never
/// returns (the world's device loss: runs r-census1, q-held1 and before).
pub(crate) struct HeapSet {
    card: Arc<vk::Card>,
    pool: raw::DescriptorPool,
    pub set: raw::DescriptorSet,
    /// A view heap's buffer set (null for a sampler heap).
    pub buffers: raw::DescriptorSet,
    count: u32,
    samplers: bool,
    /// Under the lock: each slot's kind now (`KIND_*`), so that the null descriptor of the other
    /// set is written only when a slot changes kind; and the typed buffer view each shows.
    writing: Mutex<Writing>,
    /// Diag `ONYX_SLOT_LOG=1`: each slot's last Vulkan descriptor written, when and how
    /// (`SlotLog`), for the census at a loss (`crate::descriptors::census`).
    pub(crate) log: Option<SlotLog>,
    /// A view heap's slots: the resource each was last noted as showing (`crate::descriptors`'
    /// list of where each resource is shown), 0 for none.
    shown: Box<[AtomicU64]>,
    /// Per slot, the number of its last write (`write_after` takes the next): a write waiting in
    /// a thread's batch (`Batch`) or held for the address map is made only while it is still its
    /// slot's last, so a slot ends with the write made last, whichever thread's batch goes first.
    vers: Box<[std::sync::atomic::AtomicU32]>,
}

/// What a set's writer keeps of each slot (`HeapSet::writing`): its kind (`KIND_*`), and the
/// typed buffer view it shows (its index + 1 in `TEXELS`; 0: none), counted as shown there.
pub(crate) struct Writing {
    pub(crate) kinds: Box<[u8]>,
    texels: Box<[u32]>,
}

/// A view heap's slot's kind (`HeapSet::writing`): none written yet, a picture (the buffer set
/// holds the null descriptor there), a buffer (the picture set holds the null one), or null in
/// both sets.
const KIND_NONE: u8 = 0;
const KIND_PICTURE: u8 = 1;
const KIND_BUFFER: u8 = 2;
const KIND_NULL: u8 = 3;

/// Diag `ONYX_SLOT_LOG=1`: per slot of a view heap's set, the Vulkan descriptor last written
/// (in a kept descriptor's cell form) and, in one word, the milliseconds since the run's start
/// it was written at (high bits) and how (low 8 bits: `WRITTEN_*`).
pub(crate) struct SlotLog {
    pub cells: Box<[crate::descriptors::Made]>,
    pub when: Box<[std::sync::atomic::AtomicU64]>,
}

/// How a slot's descriptor was written (`SlotLog`): made from a record (a view or sampler
/// created there, or a copy that made it), a copy's kept descriptor, the null one at its
/// resource's release.
pub(crate) const WRITTEN_MADE: u8 = 1;
pub(crate) const WRITTEN_KEPT: u8 = 2;
pub(crate) const WRITTEN_NULL_AT_RELEASE: u8 = 3;

/// Empty records written or copied into a view heap's slot, given the null descriptor there.
pub(crate) static EMPTY_MADE_NULL: AtomicU64 = AtomicU64::new(0);

/// Whether `ONYX_SLOT_LOG=1` is set (read once).
pub(crate) fn slot_log_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("ONYX_SLOT_LOG").is_ok_and(|v| v == "1"))
}

/// Milliseconds since the first ask (the diagnostics' clock).
pub(crate) fn run_ms() -> u64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

// The handles are Vulkan's; who writes is ordered by `writing`.
unsafe impl Send for HeapSet {}
unsafe impl Sync for HeapSet {}

impl HeapSet {
    /// The sets of a shader-visible heap of `count` slots (samplers or views).
    pub(crate) fn new(samplers: bool, count: u32) -> Result<HeapSet, String> {
        let s = shared()?;
        let most = if samplers { s.most_samplers } else { s.most_views };
        if count > most {
            return Err(format!("a heap of {count} slots is more than the {most} its set may hold"));
        }
        if samplers {
            Self::made(&s.card, s.samplers, None, count)
        } else {
            Self::made(&s.card, s.views, Some(s.view_buffers), count)
        }
    }

    /// A heap's sets: of `layout` (pictures, or samplers) and, for a view heap, of `buffers`.
    fn made(card: &Arc<vk::Card>, layout: raw::DescriptorSetLayout, buffers: Option<raw::DescriptorSetLayout>, count: u32) -> Result<HeapSet, String> {
        let samplers = buffers.is_none();
        let mut sizes = vec![raw::DescriptorPoolSize { ty: if samplers { raw::DescriptorType::SAMPLER } else { raw::DescriptorType::MUTABLE_EXT }, descriptor_count: count }];
        let mut lists = vec![raw::MutableDescriptorTypeListEXT::default().descriptor_types(if samplers { &[] } else { &PICTURE_KINDS })];
        if !samplers {
            sizes.push(raw::DescriptorPoolSize { ty: raw::DescriptorType::MUTABLE_EXT, descriptor_count: count });
            lists.push(raw::MutableDescriptorTypeListEXT::default().descriptor_types(&BUFFER_KINDS));
        }
        let mut mutable = raw::MutableDescriptorTypeCreateInfoEXT::default().mutable_descriptor_type_lists(&lists);
        let mut info = raw::DescriptorPoolCreateInfo::default().flags(raw::DescriptorPoolCreateFlags::UPDATE_AFTER_BIND).max_sets(sizes.len() as u32).pool_sizes(&sizes);
        if !samplers {
            info = info.push_next(&mut mutable);
        }
        let d = &card.device;
        let pool = unsafe { d.create_descriptor_pool(&info, None) }.inspect(|_| vk::census::made(vk::census::Kind::DescriptorPool, 1)).map_err(|e| format!("vk: a descriptor heap's pool of {count}: {e:?}"))?;
        let layouts: Vec<raw::DescriptorSetLayout> = std::iter::once(layout).chain(buffers).collect();
        let counts = vec![count; layouts.len()];
        let mut variable = raw::DescriptorSetVariableDescriptorCountAllocateInfo::default().descriptor_counts(&counts);
        let sets = match unsafe { d.allocate_descriptor_sets(&raw::DescriptorSetAllocateInfo::default().descriptor_pool(pool).set_layouts(&layouts).push_next(&mut variable)) } {
            Ok(s) => s,
            Err(e) => {
                unsafe { d.destroy_descriptor_pool(pool, None) };
                vk::census::gone(vk::census::Kind::DescriptorPool, 1);
                return Err(format!("vk: a descriptor heap's set of {count}: {e:?}"));
            }
        };
        let log = (slot_log_on() && !samplers && count > 1).then(|| {
            let _ = run_ms();
            SlotLog { cells: (0..count).map(|_| crate::descriptors::Made::default()).collect(), when: (0..count).map(|_| std::sync::atomic::AtomicU64::new(0)).collect() }
        });
        let kinds = if samplers { Box::default() } else { vec![KIND_NULL; count as usize].into_boxed_slice() };
        let texels = if samplers { Box::default() } else { vec![0u32; count as usize].into_boxed_slice() };
        let shown = if samplers { Box::default() } else { (0..count).map(|_| AtomicU64::new(0)).collect() };
        let vers = (0..count).map(|_| std::sync::atomic::AtomicU32::new(0)).collect();
        let made = HeapSet { card: card.clone(), pool, set: sets[0], buffers: sets.get(1).copied().unwrap_or_default(), count, samplers, writing: Mutex::new(Writing { kinds, texels }), log, shown, vers };
        // Every slot of a view heap null in both sets from the start: a slot never written reads
        // zeros, as a zeroed console descriptor does, never what the pool's memory held.
        if !samplers {
            made.all_null();
        }
        Ok(made)
    }

    /// Every slot of a view heap's two sets given the null descriptor (at its making).
    fn all_null(&self) {
        const RUN: u32 = 4096;
        let images = vec![raw::DescriptorImageInfo { sampler: raw::Sampler::null(), image_view: raw::ImageView::null(), image_layout: raw::ImageLayout::GENERAL }; RUN as usize];
        let buffers = vec![raw::DescriptorBufferInfo { buffer: raw::Buffer::null(), offset: 0, range: raw::WHOLE_SIZE }; RUN as usize];
        let mut at = 0;
        while at < self.count {
            let n = RUN.min(self.count - at) as usize;
            let w = [
                raw::WriteDescriptorSet::default().dst_set(self.set).dst_binding(0).dst_array_element(at).descriptor_type(raw::DescriptorType::SAMPLED_IMAGE).image_info(&images[..n]),
                raw::WriteDescriptorSet::default().dst_set(self.buffers).dst_binding(0).dst_array_element(at).descriptor_type(raw::DescriptorType::STORAGE_BUFFER).buffer_info(&buffers[..n]),
            ];
            unsafe { self.card.device.update_descriptor_sets(&w, &[]) };
            at += n as u32;
        }
    }

    /// What a descriptor of `slot`'s resource written into a shader-visible slot waits for: the
    /// card's count of address ranges made (`vk::Card::addresses_made`) up to which the address
    /// map must hold ranges before the descriptor is in the set; 0 when it is known to hold the
    /// resource's already. Work already given to the card may read the slot (the game writes
    /// slots the frame on the card reads, as the console allows), and a range is put in the map
    /// on the card's own time, after work given before it was made has begun: such work reading
    /// the range before then faults, and on the Radeon its waves never return (the queue is
    /// reset two seconds later and the device is lost). So such a write is held (`write_after`)
    /// until the map holds the range, not written at once.
    pub(crate) fn needs(&self, slot: &Slot) -> u64 {
        if self.card.addresses_settled() {
            return 0;
        }
        crate::descriptors::resource(slot.resource()).map_or(0, |r| self.needs_of(&r))
    }
    /// Whether the card's address map holds every range made (no write waits for it).
    pub(crate) fn card_settled(&self) -> bool {
        self.card.addresses_settled()
    }
    /// `needs` of a view of resource `r`.
    pub(crate) fn needs_of(&self, r: &ID3D12Resource) -> u64 {
        let card = &self.card;
        if card.addresses_settled() {
            return 0;
        }
        let made = r.texture().map(|t| t.address_made()).or_else(|| r.buffer().map(|b| b.address_made())).unwrap_or(0);
        if card.settled_to(made) {
            0
        } else {
            made
        }
    }

    /// Slot `index` is noted as showing resource `number`: true when it was not already (the
    /// caller then notes it in the list of where each resource is shown).
    pub(crate) fn note_shown(&self, index: u32, number: u64) -> bool {
        self.shown.get(index as usize).is_none_or(|s| s.load(std::sync::atomic::Ordering::Relaxed) != number && s.swap(number, std::sync::atomic::Ordering::Relaxed) != number)
    }
    /// Whether slot `index` is noted as showing resource `number` now.
    pub(crate) fn shows(&self, index: u32, number: u64) -> bool {
        self.shown.get(index as usize).is_some_and(|s| s.load(std::sync::atomic::Ordering::Relaxed) == number)
    }
    /// Slot `index` no longer shows resource `number` (made null at its release).
    pub(crate) fn forget_shown(&self, index: u32, number: u64) {
        if let Some(s) = self.shown.get(index as usize) {
            let _ = s.compare_exchange(number, 0, std::sync::atomic::Ordering::Relaxed, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// Slot `index` given `slot`'s record, as the program will read it (`descriptor`): the
    /// descriptor written, which the record's heap keeps (`crate::descriptors::Made`). A
    /// record that makes no descriptor (an empty slot, a kind of view not written, a view
    /// whose resource is gone) leaves the slot's descriptor as it was, and is said.
    pub(crate) fn write(&self, index: u32, slot: &Slot) -> Option<Descriptor> {
        if index >= self.count {
            return None;
        }
        // Made and written as one step for a typed buffer view's going (`texel_sweep`): one found
        // in the list of views is in the batch before the sweep looks there.
        in_batch(|| self.write_in_batch(index, slot))
    }
    fn write_in_batch(&self, index: u32, slot: &Slot) -> Option<Descriptor> {
        let d = match descriptor(slot) {
            Ok(Some(d)) => d,
            // An empty record (zero bytes: the console's null descriptor) or one that makes no
            // descriptor: the slot reads zeros through any kind, never what it held before.
            Ok(None) => {
                if !self.samplers {
                    EMPTY_MADE_NULL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    self.write_made(index, Descriptor::Null(raw::DescriptorType::SAMPLED_IMAGE), WRITTEN_MADE);
                }
                return None;
            }
            Err(e) => {
                TALLY.add(&TALLY.not_made);
                let kind = e.split(&[':', '('][..]).next().unwrap_or("").trim().to_string();
                once(&format!("a descriptor not made ({kind}); the slot is given the null descriptor"), || e);
                if !self.samplers {
                    self.write_made(index, Descriptor::Null(raw::DescriptorType::SAMPLED_IMAGE), WRITTEN_MADE);
                }
                return None;
            }
        };
        let needs = self.needs(slot);
        self.write_after(index, d, WRITTEN_MADE, needs).then_some(d)
    }

    /// `write_after` with nothing to wait for (a descriptor whose resource's range the map
    /// holds, or a null one).
    pub(crate) fn write_made(&self, index: u32, d: Descriptor, how: u8) -> bool {
        self.write_after(index, d, how, 0)
    }

    /// Slot `index` given the descriptor `d` (`apply_all`), once the card's address map holds the
    /// ranges made up to `needs` (`needs`; 0: at once), and in any case before the next
    /// submission to the card and before the processor signals a fence (`flush_held`), which are
    /// the only ways work on the card can be told to read what the processor wrote.
    /// - A write with nothing to wait for goes into its thread's batch (`Batch`), which its thread
    ///   makes once it holds `BATCH` writes, with one lock of the set and one Vulkan call for all
    ///   of them, and every flush makes whatever any thread's batch holds: the game's threads
    ///   write views by the hundred thousand a second into the one view heap, and a lock and a
    ///   Vulkan call for each write was where they queued (runs t-samp1, t-cc1).
    /// - A write that must wait is held, in the order of the writes (`Held`): every later write of
    ///   the same slot is held behind it; the held writes are made as soon as the map holds their
    ///   ranges (a thread of ours waits for that).
    /// Each write takes its slot's next number (`vers`) and is made only while it is the slot's
    /// last, so a slot ends with its last write whichever batch or held queue is made first. So
    /// the writer never waits for the card's map nor for another writer. False when it is not
    /// written (of the wrong kind of heap, said).
    pub(crate) fn write_after(&self, index: u32, d: Descriptor, how: u8, needs: u64) -> bool {
        if index >= self.count {
            return false;
        }
        if self.samplers != matches!(d, Descriptor::Sampler(_)) {
            once("a descriptor of the wrong kind of heap", || format!("{d:?} into a {} heap", if self.samplers { "sampler" } else { "view" }));
            return false;
        }
        let set = self as *const HeapSet as usize;
        let ver = self.vers[index as usize].fetch_add(1, std::sync::atomic::Ordering::AcqRel).wrapping_add(1);
        if needs == 0 && HELD_N.load(std::sync::atomic::Ordering::Acquire) == 0 {
            batched(Write { set, index, ver, d, how });
            return true;
        }
        let key = (set, index);
        let mut h = held();
        let needs = if needs != 0 && self.card.settled_to(needs) { 0 } else { needs };
        if needs == 0 && !h.slots.contains_key(&key) {
            drop(h);
            batched(Write { set, index, ver, d, how });
            return true;
        }
        h.writes.push_back(Held { set: key.0, index, d, how, needs, signal: None, ver });
        *h.slots.entry(key).or_insert(0) += 1;
        HELD_N.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        HELD_EVER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        drop(h);
        applier().notify_one();
        true
    }

    /// The writes `ws` of this set made now, each only while it is its slot's last write
    /// (`vers`; older ones are passed over): one lock of the set and one Vulkan call for all of
    /// them. Each slot's descriptor goes into the set of its kind; in the other set the null
    /// descriptor, when the slot held something else of that set's kind before. The handles of
    /// each live (a write naming a view or buffer about to go is made null first: `unhold`).
    fn apply_all(&self, ws: &[Write]) {
        let mut w = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        if writes_free() {
            // Measuring switch `ONYX_HEAP_WRITES=free`: the set's lock is held for the slots'
            // bookkeeping only, and the Vulkan call is made after it is given back. Five
            // recording threads make their batches under this one lock (run k-p1: a tenth of
            // their time waiting for it); the run tells what that wait costs a frame. Two
            // threads' writes of one slot may then reach the card in either order.
            let made = self.prepare(&mut w, ws);
            drop(w);
            return self.send(made);
        }
        self.apply_locked(&mut w, ws);
    }

    fn apply_locked(&self, writing: &mut Writing, ws: &[Write]) {
        let made = self.prepare(writing, ws);
        self.send(made);
    }

    /// The writes `ws` that are still their slots' last, as what the Vulkan call needs: the
    /// infos, and for each (index, the descriptor's kind of write, its info's place, null in
    /// pictures, null in buffers, its type). The slots' kinds and typed views are noted here.
    #[allow(clippy::type_complexity)]
    fn prepare(&self, writing: &mut Writing, ws: &[Write]) -> (Vec<raw::DescriptorImageInfo>, Vec<raw::DescriptorBufferInfo>, Vec<raw::BufferView>, Vec<(u32, u8, usize, bool, bool, raw::DescriptorType)>) {
        let Writing { kinds, texels: shows } = writing;
        use std::sync::atomic::Ordering::Acquire;
        // The infos first, so that the writes can point into them (no vector grows after).
        let mut images: Vec<raw::DescriptorImageInfo> = Vec::with_capacity(ws.len());
        let mut buffers: Vec<raw::DescriptorBufferInfo> = Vec::with_capacity(ws.len());
        let mut texels: Vec<raw::BufferView> = Vec::with_capacity(ws.len());
        // (index, the descriptor's kind of write, its info's place, null in pictures, null in buffers)
        let mut plan: Vec<(u32, u8, usize, bool, bool, raw::DescriptorType)> = Vec::with_capacity(ws.len());
        for w in ws {
            if w.index >= self.count || self.vers[w.index as usize].load(Acquire) != w.ver {
                continue;
            }
            if self.samplers != matches!(w.d, Descriptor::Sampler(_)) {
                once("a descriptor of the wrong kind of heap", || format!("{:?} into a {} heap", w.d, if self.samplers { "sampler" } else { "view" }));
                continue;
            }
            if let Some(log) = &self.log {
                log.cells[w.index as usize].set(&w.d);
                log.when[w.index as usize].store(run_ms() << 8 | w.how as u64, std::sync::atomic::Ordering::Relaxed);
            }
            // (0: picture info, 1: buffer info, 2: texel view, 3: none)
            let (what, at, ty, kind) = match w.d {
                Descriptor::Image(ty, view) => {
                    images.push(raw::DescriptorImageInfo { sampler: raw::Sampler::null(), image_view: view, image_layout: raw::ImageLayout::GENERAL });
                    (0u8, images.len() - 1, ty, KIND_PICTURE)
                }
                Descriptor::Sampler(sm) => {
                    images.push(raw::DescriptorImageInfo { sampler: sm, image_view: raw::ImageView::null(), image_layout: raw::ImageLayout::UNDEFINED });
                    (0, images.len() - 1, raw::DescriptorType::SAMPLER, KIND_NONE)
                }
                Descriptor::Buffer(ty, buffer, offset, range) => {
                    buffers.push(raw::DescriptorBufferInfo { buffer, offset, range });
                    (1, buffers.len() - 1, ty, KIND_BUFFER)
                }
                Descriptor::Texel(ty, view, _) => {
                    texels.push(view);
                    (2, texels.len() - 1, ty, KIND_BUFFER)
                }
                // A null view of any kind: null in both sets, a read through either kind gives zeros.
                Descriptor::Null(ty) => (3, 0, ty, KIND_NULL),
            };
            if self.samplers {
                plan.push((w.index, what, at, false, false, ty));
                continue;
            }
            // The typed buffer view the slot shows now, counted (`texel_shown`).
            let now = match w.d {
                Descriptor::Texel(_, _, id) => id as u32 + 1,
                _ => 0,
            };
            let before = std::mem::replace(&mut shows[w.index as usize], now);
            if before != now {
                if now != 0 {
                    texel_shown(now - 1, true);
                }
                if before != 0 {
                    texel_shown(before - 1, false);
                }
            }
            let was = std::mem::replace(&mut kinds[w.index as usize], kind);
            // The other set's null descriptor, unless the slot's last write left it there already.
            let (pictures_null, buffers_null) = (matches!(was, KIND_BUFFER | KIND_NULL), matches!(was, KIND_PICTURE | KIND_NULL));
            plan.push((w.index, what, at, kind != KIND_PICTURE && !pictures_null, kind != KIND_BUFFER && !buffers_null, ty));
        }
        (images, buffers, texels, plan)
    }

    /// The Vulkan call for what `prepare` gave.
    #[allow(clippy::type_complexity)]
    fn send(&self, (images, buffers, texels, plan): (Vec<raw::DescriptorImageInfo>, Vec<raw::DescriptorBufferInfo>, Vec<raw::BufferView>, Vec<(u32, u8, usize, bool, bool, raw::DescriptorType)>)) {
        if plan.is_empty() {
            return;
        }
        TALLY.descriptors.fetch_add(plan.len() as u64, std::sync::atomic::Ordering::Relaxed);
        let null_picture = [raw::DescriptorImageInfo { sampler: raw::Sampler::null(), image_view: raw::ImageView::null(), image_layout: raw::ImageLayout::GENERAL }];
        let null_buffer = [raw::DescriptorBufferInfo { buffer: raw::Buffer::null(), offset: 0, range: raw::WHOLE_SIZE }];
        let at = |set: raw::DescriptorSet, index: u32| raw::WriteDescriptorSet::default().dst_set(set).dst_binding(0).dst_array_element(index);
        let mut all: Vec<raw::WriteDescriptorSet> = Vec::with_capacity(plan.len() * 2);
        for &(index, what, i, null_pictures, null_buffers, ty) in &plan {
            match what {
                0 => all.push(at(self.set, index).descriptor_type(ty).image_info(std::slice::from_ref(&images[i]))),
                1 => all.push(at(self.buffers, index).descriptor_type(ty).buffer_info(std::slice::from_ref(&buffers[i]))),
                2 => all.push(at(self.buffers, index).descriptor_type(ty).texel_buffer_view(std::slice::from_ref(&texels[i]))),
                _ => {}
            }
            if null_pictures {
                all.push(at(self.set, index).descriptor_type(raw::DescriptorType::SAMPLED_IMAGE).image_info(&null_picture));
            }
            if null_buffers {
                all.push(at(self.buffers, index).descriptor_type(raw::DescriptorType::STORAGE_BUFFER).buffer_info(&null_buffer));
            }
        }
        if !all.is_empty() {
            unsafe { self.card.device.update_descriptor_sets(&all, &[]) };
        }
    }
}

/// `ONYX_HEAP_WRITES=free` (`HeapSet::apply_all`), read once.
fn writes_free() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("ONYX_HEAP_WRITES").as_deref() == Ok("free"))
}

/// One slot write not yet made: the set (its address; a set going takes its writes out first),
/// the slot, its number (`HeapSet::vers`), the descriptor and how it was made.
#[derive(Clone, Copy)]
struct Write {
    set: usize,
    index: u32,
    ver: u32,
    d: Descriptor,
    how: u8,
}

/// Writes a thread makes at once, in one call (`batched`).
const BATCH: usize = 256;

/// One thread's slot writes not yet made, under a lock of its own (`writes`): its thread adds to
/// it, and whoever must see every write made (a flush) or none naming what goes (`unhold`) takes
/// it. A flush by another thread takes the writes out under that lock and makes them under
/// `applying` only, so the thread goes on adding meanwhile (a flush at each submission held each
/// recording thread's batch while it made the writes: run w-c4). Whoever waits for every write
/// taken before its look (`each_batch`) takes `applying` after `writes`, as a flush does.
struct Batch {
    writes: Mutex<Vec<Write>>,
    applying: Mutex<()>,
}

/// Every thread's batch.
static BATCHES: Mutex<Vec<Arc<Batch>>> = Mutex::new(Vec::new());

thread_local! {
    static BATCH_OF_THREAD: Arc<Batch> = {
        let b: Arc<Batch> = Arc::new(Batch { writes: Mutex::new(Vec::with_capacity(BATCH)), applying: Mutex::new(()) });
        BATCHES.lock().unwrap_or_else(|e| e.into_inner()).push(b.clone());
        b
    };
    /// The batch whose taken writes this thread is making now (`flush_batches`; null: none): a
    /// look from inside that (`each_batch`) does not wait for itself.
    static APPLYING: std::cell::Cell<*const Batch> = const { std::cell::Cell::new(std::ptr::null()) };
}

/// The writes of `ws` made, by set (in their order; a batch is mostly one set's).
fn apply_writes(ws: &[Write]) {
    let mut from = 0;
    while from < ws.len() {
        let set = ws[from].set;
        let to = ws[from..].iter().position(|w| w.set != set).map_or(ws.len(), |n| from + n);
        // SAFETY: a set takes its writes out of every batch under the batch's lock before it goes.
        unsafe { &*(set as *const HeapSet) }.apply_all(&ws[from..to]);
        from = to;
    }
}

thread_local! {
    /// The calling thread's batch while `in_batch` holds its lock (null: not held).
    static BATCH_HELD: std::cell::Cell<*mut Vec<Write>> = const { std::cell::Cell::new(std::ptr::null_mut()) };
}

/// `w` into the calling thread's batch; the batch made once full. Under the batch's lock
/// throughout, so that a view or buffer going (`unhold`) is never named by a write made after.
fn batched(w: Write) {
    let add = |b: &mut Vec<Write>| {
        b.push(w);
        if b.len() >= BATCH {
            apply_writes(b);
            b.clear();
        }
    };
    let held = BATCH_HELD.with(|h| h.get());
    if !held.is_null() {
        // SAFETY: `in_batch` holds the lock of this thread's batch and gave its vector.
        return add(unsafe { &mut *held });
    }
    BATCH_OF_THREAD.with(|b| add(&mut b.writes.lock().unwrap_or_else(|e| e.into_inner())))
}

/// `f` with the calling thread's batch locked: what it checks and what it writes (`batched`
/// from there) are one step for a view or buffer going (`unhold` waits for the lock), so a
/// write of a view found alive is never added after its handles were let go.
pub(crate) fn in_batch<R>(f: impl FnOnce() -> R) -> R {
    if !BATCH_HELD.with(|h| h.get()).is_null() {
        return f();
    }
    BATCH_OF_THREAD.with(|b| {
        let mut g = b.writes.lock().unwrap_or_else(|e| e.into_inner());
        BATCH_HELD.with(|h| h.set(&mut *g as *mut Vec<Write>));
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                BATCH_HELD.with(|h| h.set(std::ptr::null_mut()));
            }
        }
        let _reset = Reset;
        f()
    })
}

/// `f` on every thread's batch, each under its lock; the calling thread's without it where
/// `in_batch` holds it already (a resource let go inside may make its views go: `unhold`). After
/// each, the writes a flush took out of it before are made (`applying` waited for), so on return
/// every write added before the look is made or was seen by `f`.
fn each_batch(mut f: impl FnMut(&mut Vec<Write>)) {
    let all: Vec<Arc<Batch>> = BATCHES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let held = BATCH_HELD.with(|h| h.get());
    let mine = if held.is_null() { None } else { BATCH_OF_THREAD.try_with(|b| Arc::as_ptr(b)).ok() };
    let applying = APPLYING.with(|a| a.get());
    for b in all {
        if Some(Arc::as_ptr(&b)) == mine {
            // SAFETY: this thread holds its batch's lock (`in_batch`) and gave its vector.
            f(unsafe { &mut *held });
        } else {
            f(&mut b.writes.lock().unwrap_or_else(|e| e.into_inner()));
        }
        if Arc::as_ptr(&b) != applying {
            drop(b.applying.lock().unwrap_or_else(|e| e.into_inner()));
        }
    }
}

/// Every thread's batch made now: on return every write added to any batch before the call is
/// made (by this thread, or by the one that took it out first, waited for).
pub(crate) fn flush_batches() {
    let all: Vec<Arc<Batch>> = BATCHES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let held = BATCH_HELD.with(|h| h.get());
    let mine = if held.is_null() { None } else { BATCH_OF_THREAD.try_with(|b| Arc::as_ptr(b)).ok() };
    for b in all {
        if Some(Arc::as_ptr(&b)) == mine {
            // SAFETY: this thread holds its batch's lock (`in_batch`) and gave its vector.
            let v = unsafe { &mut *held };
            if !v.is_empty() {
                apply_writes(v);
                v.clear();
            }
            continue;
        }
        if Arc::as_ptr(&b) == APPLYING.with(|a| a.get()) {
            continue;
        }
        let mut w = b.writes.lock().unwrap_or_else(|e| e.into_inner());
        // After any other flush's making of what it took out of this batch (it holds `applying`).
        let a = b.applying.lock().unwrap_or_else(|e| e.into_inner());
        if w.is_empty() {
            continue;
        }
        let taken = std::mem::replace(&mut *w, Vec::with_capacity(BATCH));
        drop(w);
        FLUSHED_APART.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        APPLYING.with(|c| c.set(Arc::as_ptr(&b)));
        apply_writes(&taken);
        APPLYING.with(|c| c.set(std::ptr::null()));
        drop(a);
    }
}

/// Batches a flush took out and made apart from their thread's lock (`flush_batches`).
pub(crate) static FLUSHED_APART: AtomicU64 = AtomicU64::new(0);

/// A slot write held until the card's address map holds its resource's range
/// (`HeapSet::write_after`): the set (its address; a set going takes its writes out first), the
/// slot, the descriptor, how it was made, and the count of ranges made it waits for.
struct Held {
    set: usize,
    index: u32,
    d: Descriptor,
    how: u8,
    needs: u64,
    /// Not a write: a fence's timeline raised to its value from the processor once every write
    /// held before it is made (`signal_after_held`; `set` is 0).
    signal: Option<(raw::Semaphore, u64)>,
    /// The write's number (`HeapSet::vers`).
    ver: u32,
}

/// The held writes in the order they were made, and per (set, slot) how many of them there are.
#[derive(Default)]
struct HeldWrites {
    writes: std::collections::VecDeque<Held>,
    slots: HashMap<(usize, u32), u32>,
}

/// Held writes now (read without the lock: none held lets a write go at once).
static HELD_N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// Writes ever held, and the processor's waits for held writes at a submission or a signal
/// (`flush_held`) that found their ranges not yet in the map: the count and microseconds.
pub(crate) static HELD_EVER: AtomicU64 = AtomicU64::new(0);
/// Index 0: at a submission; 1: at a processor signal.
pub(crate) static FLUSH_WAITS: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
pub(crate) static FLUSH_WAIT_US: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];

fn held_writes() -> &'static (Mutex<HeldWrites>, std::sync::Condvar) {
    static H: OnceLock<(Mutex<HeldWrites>, std::sync::Condvar)> = OnceLock::new();
    H.get_or_init(Default::default)
}

fn held() -> std::sync::MutexGuard<'static, HeldWrites> {
    held_writes().0.lock().unwrap_or_else(|e| e.into_inner())
}

/// The condition the applier thread waits on, the thread started at the first ask: it waits
/// for the card's map to hold the first held write's range, then makes every held write whose
/// range it holds, in order.
fn applier() -> &'static std::sync::Condvar {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new().name("facade: held slot writes".into()).spawn(|| {
            let Ok(card) = crate::card::shared() else { return };
            loop {
                let first = {
                    let mut h = held();
                    while h.writes.is_empty() {
                        h = held_writes().1.wait(h).unwrap_or_else(|e| e.into_inner());
                    }
                    h.writes.front().map_or(0, |w| w.needs)
                };
                if let Err(e) = card.settle_addresses_to(first) {
                    // The card takes no more work: what is held is let go (null) rather than kept.
                    once("a held slot write's settle of the card's address map", || e);
                    let mut h = held();
                    HELD_N.fetch_sub(h.writes.len(), std::sync::atomic::Ordering::AcqRel);
                    h.writes.clear();
                    h.slots.clear();
                    continue;
                }
                apply_settled(&card, &mut held());
            }
        });
    });
    &held_writes().1
}

/// The held writes from the first on whose ranges the map holds (`settled_to`), made, in order,
/// up to the first that must wait.
fn apply_settled(card: &vk::Card, h: &mut HeldWrites) {
    while let Some(w) = h.writes.front() {
        if !card.settled_to(w.needs) {
            break;
        }
        let w = h.writes.pop_front().unwrap();
        if let Some((semaphore, value)) = w.signal {
            if let Err(e) = card.signal_timeline(semaphore, value) {
                once("a fence's raise held behind slot writes", || e);
            }
            HELD_N.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
            continue;
        }
        let key = (w.set, w.index);
        if let Some(n) = h.slots.get_mut(&key) {
            *n -= 1;
            if *n == 0 {
                h.slots.remove(&key);
            }
        }
        // SAFETY: a set takes its held writes out under this lock before it goes (`Drop`).
        let set = unsafe { &*(w.set as *const HeapSet) };
        set.apply_all(&[Write { set: w.set, index: w.index, ver: w.ver, d: w.d, how: w.how }]);
        HELD_N.fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    }
}

/// Every write held so far made now, the processor waiting for the card's map to hold their
/// ranges if it does not yet: before work is given to the card and before the processor
/// signals a fence, since either may let work on the card read the slots (the writes came
/// before it). With none held, nothing.
pub(crate) fn flush_held(at_signal: bool) {
    // Every thread's batch first: a held write of a slot is later than its batched ones, or
    // passed over when it is not (`HeapSet::vers`).
    flush_batches();
    if HELD_N.load(std::sync::atomic::Ordering::Acquire) == 0 {
        return;
    }
    let Ok(card) = crate::card::shared() else { return };
    let most = held().writes.iter().map(|w| w.needs).max().unwrap_or(0);
    if !card.settled_to(most) {
        let t = std::time::Instant::now();
        if let Err(e) = card.settle_addresses_to(most) {
            once("a held slot write's settle of the card's address map", || e);
        }
        FLUSH_WAITS[at_signal as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        FLUSH_WAIT_US[at_signal as usize].fetch_add(t.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
    }
    // Writes held after `most` was read came after the caller's point: they may stay held.
    apply_settled(&card, &mut held());
}

/// A processor's signal of a fence (`crate::work::Fence::signal_now`) while slot writes are
/// held: its timeline raised to `value` once they are made (work on the card waiting for it may
/// read them), the signaller not waiting. False when none is held: the caller raises it itself.
pub(crate) fn signal_after_held(semaphore: raw::Semaphore, value: u64) -> bool {
    // The batched writes are made here, by the signaller: they need no wait for the card.
    flush_batches();
    if HELD_N.load(std::sync::atomic::Ordering::Acquire) == 0 {
        return false;
    }
    let mut h = held();
    if h.writes.is_empty() {
        return false;
    }
    h.writes.push_back(Held { set: 0, index: 0, d: Descriptor::Null(raw::DescriptorType::SAMPLED_IMAGE), how: 0, needs: 0, signal: Some((semaphore, value)), ver: 0 });
    HELD_N.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    SIGNALS_HELD.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    drop(h);
    applier().notify_one();
    true
}

/// Processor signals whose card side waited for held slot writes (`signal_after_held`).
pub(crate) static SIGNALS_HELD: AtomicU64 = AtomicU64::new(0);

/// Held writes of descriptors naming views or a buffer about to be destroyed (`forget_image`,
/// `forget_buffer`) made null instead: the handles must not reach a set once destroyed, and a
/// slot showing a resource that went reads zeros (`crate::descriptors`'s rule at a release).
fn unhold(images: &[u64], texels: &[u64], buffer: Option<raw::Buffer>) {
    use raw::Handle;
    let gone = |d: &Descriptor| match *d {
        Descriptor::Image(_, v) => images.contains(&v.as_raw()),
        Descriptor::Texel(_, v, _) => texels.contains(&v.as_raw()),
        Descriptor::Buffer(_, b, _, _) => Some(b) == buffer,
        _ => false,
    };
    let null = |d: &Descriptor| match *d {
        Descriptor::Image(t, _) | Descriptor::Texel(t, ..) | Descriptor::Buffer(t, ..) => Descriptor::Null(t),
        _ => Descriptor::Null(raw::DescriptorType::SAMPLED_IMAGE),
    };
    // Every thread's batch, each under its lock: a writer adds under it (`batched`), so no write
    // naming them is added after this look.
    each_batch(|b| {
        for w in b.iter_mut() {
            if gone(&w.d) {
                w.d = null(&w.d);
            }
        }
    });
    if HELD_N.load(std::sync::atomic::Ordering::Acquire) == 0 {
        return;
    }
    for w in held().writes.iter_mut() {
        if gone(&w.d) {
            w.d = null(&w.d);
            w.needs = 0;
        }
    }
}

impl Drop for HeapSet {
    fn drop(&mut self) {
        // The typed buffer views its slots show are shown there no more.
        for &t in self.writing.get_mut().unwrap_or_else(|e| e.into_inner()).texels.iter() {
            if t != 0 {
                texel_shown(t - 1, false);
            }
        }
        // Its writes out of every thread's batch (they name its sets).
        let me = self as *const HeapSet as usize;
        each_batch(|b| b.retain(|w| w.set != me));
        if HELD_N.load(std::sync::atomic::Ordering::Acquire) != 0 {
            let me = self as *const HeapSet as usize;
            let mut h = held();
            let before = h.writes.len();
            h.writes.retain(|w| w.set != me);
            h.slots.retain(|k, _| k.0 != me);
            HELD_N.fetch_sub(before - h.writes.len(), std::sync::atomic::Ordering::AcqRel);
        }
        unsafe { self.card.device.destroy_descriptor_pool(self.pool, None) };
        vk::census::gone(vk::census::Kind::DescriptorPool, 1);
    }
}

/// Diag `ONYX_VIEWS2_OFF=<letters>`: round 2 of the view changes turned back, each by its letter
/// (t no typed-view sweep, h no per-thread list of heaps, g no handed resource and no descriptor
/// made at a create into a heap no program reads, s where views are shown kept by slot).
pub(crate) fn off(c: char) -> bool {
    static S: OnceLock<String> = OnceLock::new();
    S.get_or_init(|| std::env::var("ONYX_VIEWS2_OFF").unwrap_or_default()).contains(c)
}

/// One Vulkan descriptor, as a slot's record makes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Descriptor {
    Image(raw::DescriptorType, raw::ImageView),
    /// A uniform or storage buffer: (kind, buffer, offset, range).
    Buffer(raw::DescriptorType, raw::Buffer, u64, u64),
    /// A typed buffer view: (kind, view, its id in the list of typed views: `texel_live`).
    Texel(raw::DescriptorType, raw::BufferView, u64),
    Sampler(raw::Sampler),
    /// A null view of this kind (Direct3D's null descriptor: reads give zeros).
    Null(raw::DescriptorType),
}

/// The Vulkan descriptor a slot's record makes: Ok(None) for an empty slot (nothing to write);
/// an error naming what could not be made.
pub(crate) fn descriptor(slot: &Slot) -> Result<Option<Descriptor>, String> {
    use crate::descriptors::{CBV, SAMPLER, SRV, UAV};
    match slot.kind {
        SRV => shader_resource(slot).map(Some),
        UAV => unordered_access(slot).map(Some),
        CBV => constant_buffer(slot.desc::<D3D12_CONSTANT_BUFFER_VIEW_DESC>()).map(Some),
        SAMPLER => sampler(&sampler_of(&slot.sampler())).map(|s| Some(Descriptor::Sampler(s))),
        0 => Ok(None),
        k => Err(format!("a record of kind {k} in a view heap")),
    }
}

thread_local! {
    /// The resource the caller making a view handed (its number and the reference it holds),
    /// while `with_given` runs.
    static GIVEN: std::cell::Cell<(u64, *const ID3D12Resource)> = const { std::cell::Cell::new((0, std::ptr::null())) };
}

/// `f` with `res`, which the caller holds, taken for its number's resource by `resource_of`: a
/// view made where the game hands its resource looks it up by number nowhere (each look took
/// a reference to it, a count the game's threads wrote at once for the few homes all their views
/// are over).
pub(crate) fn with_given<R>(res: Option<&ID3D12Resource>, f: impl FnOnce() -> R) -> R {
    let Some(r) = res.filter(|_| !off('g')) else { return f() };
    let before = GIVEN.replace((r.number(), r as *const ID3D12Resource));
    struct Back((u64, *const ID3D12Resource));
    impl Drop for Back {
        fn drop(&mut self) {
            GIVEN.set(self.0);
        }
    }
    let _back = Back(before);
    f()
}

/// A view's resource: the one its maker handed (`with_given`), or one more reference taken.
enum HeldRes {
    Given(std::mem::ManuallyDrop<ID3D12Resource>),
    Taken(ID3D12Resource),
}
impl std::ops::Deref for HeldRes {
    type Target = ID3D12Resource;
    fn deref(&self) -> &ID3D12Resource {
        match self {
            HeldRes::Given(r) => r,
            HeldRes::Taken(r) => r,
        }
    }
}

/// The live resource a view's record names (None: a null view).
fn resource_of(slot: &Slot) -> Result<Option<HeldRes>, String> {
    match slot.resource() {
        0 => Ok(None),
        n => {
            let (given, at) = GIVEN.get();
            if given == n && !at.is_null() {
                // SAFETY: the caller of `with_given` holds it while this runs; no reference is
                // taken nor let go (ManuallyDrop).
                return Ok(Some(HeldRes::Given(std::mem::ManuallyDrop::new(unsafe { std::ptr::read(at) }))));
            }
            crate::descriptors::resource(n).map(|r| Some(HeldRes::Taken(r))).ok_or_else(|| "a view of a resource that is gone".to_string())
        }
    }
}

/// The kind of a buffer view, for the line its start must be on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Line {
    /// A storage buffer (raw or structured): minStorageBufferOffsetAlignment.
    Storage,
    /// A typed view (a texel buffer), read only or written: with Vulkan 1.3's texel buffer
    /// alignment, the card's alignment for the kind or, where the card allows it, a texel's size
    /// if smaller (a channel's for a three-channel format); else minTexelBufferOffsetAlignment.
    Texel { written: bool, channels: u32 },
}

/// The line a buffer view of kind `line` and `bytes` bytes an element must start on.
pub(crate) fn line_of(card: &vk::Card, line: Line, bytes: u64) -> u64 {
    match line {
        Line::Storage => card.limits.min_storage_buffer_offset_alignment.max(1),
        Line::Texel { written, channels } => {
            let (align, single) = card.facts().texel_alignment[!written as usize];
            if card.enabled().texel_buffer_alignment && align != 0 {
                let texel = if channels == 3 { bytes / 3 } else { bytes };
                if single { align.min(texel.max(1)) } else { align }
            } else {
                card.limits.min_texel_buffer_offset_alignment.max(1)
            }
        }
    }
}

/// A buffer view's range in bytes: (first byte, bytes), or why it is none Vulkan takes.
fn buffer_range(buffer: &ID3D12Resource, first: u64, count: u32, bytes: u64, line: Line) -> Result<(raw::Buffer, u64, u64), String> {
    let b = buffer.buffer().ok_or("a buffer view of a resource with no buffer on the card")?;
    let size = unsafe { buffer.GetDesc() }.Width;
    let offset = first * bytes;
    let card = crate::card::shared_ref()?;
    let kind = line;
    let line = line_of(&card, line, bytes);
    if offset % line != 0 {
        return Err(format!("a buffer view at byte {offset}, off the card's {line}-byte line ({kind:?}, elements of {bytes} bytes)"));
    }
    if offset >= size {
        return Err(format!("a buffer view at byte {offset} of a buffer of {size}"));
    }
    Ok((b.raw(), offset, (count as u64 * bytes).min(size - offset)))
}

fn shader_resource(slot: &Slot) -> Result<Descriptor, String> {
    let desc = slot.desc::<D3D12_SHADER_RESOURCE_VIEW_DESC>();
    let Some(res) = resource_of(slot)? else {
        // A null view: of the kind its description names.
        let ty = match desc.map(|d| (d.ViewDimension.0, unsafe { d.Anonymous.Buffer })) {
            Some((1, b)) if b.Flags.0 & 1 != 0 || b.StructureByteStride != 0 => raw::DescriptorType::STORAGE_BUFFER,
            Some((1, _)) => raw::DescriptorType::UNIFORM_TEXEL_BUFFER,
            _ => raw::DescriptorType::SAMPLED_IMAGE,
        };
        return Ok(Descriptor::Null(ty));
    };
    if let Some(t) = res.texture() {
        let d = desc.unwrap_or_else(|| default_srv(t));
        let mapping = d.Shader4ComponentMapping;
        let a = &d.Anonymous;
        // (view type, levels, layers, plane) by Direct3D's dimension numbers.
        let (ty, (level, levels), (layer, layers), plane) = unsafe {
            match d.ViewDimension.0 {
                2 => (raw::ImageViewType::TYPE_1D, (a.Texture1D.MostDetailedMip, a.Texture1D.MipLevels), (0, 1), 0),
                3 => (raw::ImageViewType::TYPE_1D_ARRAY, (a.Texture1DArray.MostDetailedMip, a.Texture1DArray.MipLevels), (a.Texture1DArray.FirstArraySlice, a.Texture1DArray.ArraySize), 0),
                4 => (raw::ImageViewType::TYPE_2D, (a.Texture2D.MostDetailedMip, a.Texture2D.MipLevels), (0, 1), a.Texture2D.PlaneSlice),
                5 => (raw::ImageViewType::TYPE_2D_ARRAY, (a.Texture2DArray.MostDetailedMip, a.Texture2DArray.MipLevels), (a.Texture2DArray.FirstArraySlice, a.Texture2DArray.ArraySize), a.Texture2DArray.PlaneSlice),
                6 => (raw::ImageViewType::TYPE_2D, (0, 1), (0, 1), 0),
                7 => (raw::ImageViewType::TYPE_2D_ARRAY, (0, 1), (a.Texture2DMSArray.FirstArraySlice, a.Texture2DMSArray.ArraySize), 0),
                8 => (raw::ImageViewType::TYPE_3D, (a.Texture3D.MostDetailedMip, a.Texture3D.MipLevels), (0, 1), 0),
                9 => (raw::ImageViewType::CUBE, (a.TextureCube.MostDetailedMip, a.TextureCube.MipLevels), (0, 6), 0),
                10 => (raw::ImageViewType::CUBE_ARRAY, (a.TextureCubeArray.MostDetailedMip, a.TextureCubeArray.MipLevels), (a.TextureCubeArray.First2DArrayFace, a.TextureCubeArray.NumCubes.saturating_mul(6)), 0),
                n => return Err(format!("a shader-resource view of dimension {n} on a texture")),
            }
        };
        let (view, _) = image_view(t, ViewAsk { format: d.Format, ty, level, levels, layer, layers, plane, mapping, usage: raw::ImageUsageFlags::SAMPLED })?;
        return Ok(Descriptor::Image(raw::DescriptorType::SAMPLED_IMAGE, view));
    }
    let d = desc.ok_or("a shader-resource view of a buffer with no description")?;
    match d.ViewDimension.0 {
        1 => {
            let b = unsafe { d.Anonymous.Buffer };
            if b.Flags.0 & 1 != 0 || b.StructureByteStride != 0 {
                let stride = if b.Flags.0 & 1 != 0 { 4 } else { b.StructureByteStride as u64 };
                let (buffer, offset, range) = buffer_range(&res, b.FirstElement, b.NumElements, stride, Line::Storage)?;
                Ok(Descriptor::Buffer(raw::DescriptorType::STORAGE_BUFFER, buffer, offset, range))
            } else {
                let (v, id) = texel_view(&res, d.Format, b.FirstElement, b.NumElements, false)?;
                Ok(Descriptor::Texel(raw::DescriptorType::UNIFORM_TEXEL_BUFFER, v, id))
            }
        }
        11 => Err("a ray-tracing acceleration structure's view (ray tracing is not written over Vulkan)".into()),
        n => Err(format!("a shader-resource view of dimension {n} on a buffer")),
    }
}

/// A texture's view with no description: its own format, every level and layer.
fn default_srv(t: &crate::card::Texture) -> D3D12_SHADER_RESOURCE_VIEW_DESC {
    let d = t.desc();
    let mut v = D3D12_SHADER_RESOURCE_VIEW_DESC { Format: d.Format, Shader4ComponentMapping: 0x1688, ..Default::default() };
    let (_, layers) = t.counts();
    let many = d.SampleDesc.Count > 1;
    v.ViewDimension.0 = match (d.Dimension, layers > 1, many) {
        (D3D12_RESOURCE_DIMENSION_TEXTURE1D, false, _) => 2,
        (D3D12_RESOURCE_DIMENSION_TEXTURE1D, true, _) => 3,
        (D3D12_RESOURCE_DIMENSION_TEXTURE3D, ..) => 8,
        (_, false, false) => 4,
        (_, true, false) => 5,
        (_, false, true) => 6,
        (_, true, true) => 7,
    };
    match v.ViewDimension.0 {
        3 => v.Anonymous.Texture1DArray = D3D12_TEX1D_ARRAY_SRV { MostDetailedMip: 0, MipLevels: u32::MAX, FirstArraySlice: 0, ArraySize: layers, ResourceMinLODClamp: 0.0 },
        5 => v.Anonymous.Texture2DArray = D3D12_TEX2D_ARRAY_SRV { MostDetailedMip: 0, MipLevels: u32::MAX, FirstArraySlice: 0, ArraySize: layers, PlaneSlice: 0, ResourceMinLODClamp: 0.0 },
        7 => v.Anonymous.Texture2DMSArray.ArraySize = layers,
        _ => v.Anonymous.Texture2D = D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: u32::MAX, PlaneSlice: 0, ResourceMinLODClamp: 0.0 },
    }
    v
}

fn unordered_access(slot: &Slot) -> Result<Descriptor, String> {
    let desc = slot.desc::<D3D12_UNORDERED_ACCESS_VIEW_DESC>();
    let Some(res) = resource_of(slot)? else {
        let ty = match desc.map(|d| (d.ViewDimension.0, unsafe { d.Anonymous.Buffer })) {
            Some((1, b)) if b.Flags.0 & 1 != 0 || b.StructureByteStride != 0 => raw::DescriptorType::STORAGE_BUFFER,
            Some((1, _)) => raw::DescriptorType::STORAGE_TEXEL_BUFFER,
            _ => raw::DescriptorType::STORAGE_IMAGE,
        };
        return Ok(Descriptor::Null(ty));
    };
    if slot.counter() != 0 {
        once("an unordered-access view's counter", || "a counter resource is named; counters are not written over Vulkan (the view is made without it)".into());
    }
    if let Some(t) = res.texture() {
        let d = desc.unwrap_or_else(|| {
            let mut v = D3D12_UNORDERED_ACCESS_VIEW_DESC { Format: t.desc().Format, ..Default::default() };
            let (_, layers) = t.counts();
            v.ViewDimension.0 = match (t.desc().Dimension, layers > 1) {
                (D3D12_RESOURCE_DIMENSION_TEXTURE1D, false) => 2,
                (D3D12_RESOURCE_DIMENSION_TEXTURE1D, true) => 3,
                (D3D12_RESOURCE_DIMENSION_TEXTURE3D, _) => 8,
                (_, false) => 4,
                (_, true) => 5,
            };
            v.Anonymous.Texture2DArray.ArraySize = layers;
            if v.ViewDimension.0 == 8 {
                v.Anonymous.Texture3D = D3D12_TEX3D_UAV { MipSlice: 0, FirstWSlice: 0, WSize: u32::MAX };
            }
            v
        });
        let a = &d.Anonymous;
        let (ty, level, (layer, layers), plane) = unsafe {
            match d.ViewDimension.0 {
                2 => (raw::ImageViewType::TYPE_1D, a.Texture1D.MipSlice, (0, 1), 0),
                3 => (raw::ImageViewType::TYPE_1D_ARRAY, a.Texture1DArray.MipSlice, (a.Texture1DArray.FirstArraySlice, a.Texture1DArray.ArraySize), 0),
                4 => (raw::ImageViewType::TYPE_2D, a.Texture2D.MipSlice, (0, 1), a.Texture2D.PlaneSlice),
                5 => (raw::ImageViewType::TYPE_2D_ARRAY, a.Texture2DArray.MipSlice, (a.Texture2DArray.FirstArraySlice, a.Texture2DArray.ArraySize), a.Texture2DArray.PlaneSlice),
                6 => (raw::ImageViewType::TYPE_2D, 0, (0, 1), 0),
                7 => (raw::ImageViewType::TYPE_2D_ARRAY, 0, (a.Texture2DMSArray.FirstArraySlice, a.Texture2DMSArray.ArraySize), 0),
                8 => {
                    let w = a.Texture3D;
                    if w.FirstWSlice != 0 || (w.WSize != u32::MAX && w.WSize < t.extent(w.MipSlice).depth) {
                        once("an unordered-access view of some of a volume's slices", || format!("slices {}..+{} of a volume of {}: Vulkan views a volume's level whole, and the whole level is given", w.FirstWSlice, w.WSize, t.extent(w.MipSlice).depth));
                    }
                    (raw::ImageViewType::TYPE_3D, w.MipSlice, (0, 1), 0)
                }
                n => return Err(format!("an unordered-access view of dimension {n} on a texture")),
            }
        };
        let (view, _) = image_view(t, ViewAsk { format: d.Format, ty, level, levels: 1, layer, layers, plane, mapping: 0x1688, usage: raw::ImageUsageFlags::STORAGE })?;
        return Ok(Descriptor::Image(raw::DescriptorType::STORAGE_IMAGE, view));
    }
    let d = desc.ok_or("an unordered-access view of a buffer with no description")?;
    if d.ViewDimension.0 != 1 {
        return Err(format!("an unordered-access view of dimension {} on a buffer", d.ViewDimension.0));
    }
    let b = unsafe { d.Anonymous.Buffer };
    if b.Flags.0 & 1 != 0 || b.StructureByteStride != 0 {
        let stride = if b.Flags.0 & 1 != 0 { 4 } else { b.StructureByteStride as u64 };
        let (buffer, offset, range) = buffer_range(&res, b.FirstElement, b.NumElements, stride, Line::Storage)?;
        Ok(Descriptor::Buffer(raw::DescriptorType::STORAGE_BUFFER, buffer, offset, range))
    } else {
        let (v, id) = texel_view(&res, d.Format, b.FirstElement, b.NumElements, true)?;
        Ok(Descriptor::Texel(raw::DescriptorType::STORAGE_TEXEL_BUFFER, v, id))
    }
}

/// A constant-buffer view: the buffer at its card address, as a uniform buffer of its size (64
/// KiB at most, as Direct3D's are).
fn constant_buffer(desc: Option<D3D12_CONSTANT_BUFFER_VIEW_DESC>) -> Result<Descriptor, String> {
    let Some(d) = desc.filter(|d| d.BufferLocation != 0 && d.SizeInBytes != 0) else { return Ok(Descriptor::Null(raw::DescriptorType::UNIFORM_BUFFER)) };
    let (buffer, offset, rest) = crate::card::buffer_at(d.BufferLocation).ok_or_else(|| format!("a constant-buffer view at {:#x}, which no buffer holds", d.BufferLocation))?;
    Ok(Descriptor::Buffer(raw::DescriptorType::UNIFORM_BUFFER, buffer, offset, (d.SizeInBytes as u64).min(rest).min(65536)))
}

// ---- Pictures' views. ----

/// What a view of a picture is asked as, in Direct3D's terms: its DXGI format (UNKNOWN: the
/// picture's own), Vulkan's view type, the levels (count u32::MAX: all from the first) and
/// layers (likewise), the plane (0, or 1 for stencil), Direct3D's component mapping and the
/// one use the view is for.
#[derive(Clone, Copy)]
pub(crate) struct ViewAsk {
    pub format: DXGI_FORMAT,
    pub ty: raw::ImageViewType,
    pub level: u32,
    pub levels: u32,
    pub layer: u32,
    pub layers: u32,
    pub plane: u32,
    pub mapping: u32,
    pub usage: raw::ImageUsageFlags,
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct ViewKey {
    format: i32,
    ty: i32,
    aspect: u32,
    level: u32,
    levels: u32,
    layer: u32,
    layers: u32,
    swizzle: [i32; 4],
    usage: u32,
}

/// Every picture's views, by picture: made once per distinct view, destroyed with the picture.
fn image_views() -> &'static Mutex<HashMap<u64, HashMap<ViewKey, raw::ImageView>>> {
    static V: OnceLock<Mutex<HashMap<u64, HashMap<ViewKey, raw::ImageView>>>> = OnceLock::new();
    V.get_or_init(Default::default)
}

/// Every buffer's typed views, by buffer: (format, offset, range) -> the view and its id
/// (`TEXELS`); and by index, what each live one is of.
#[derive(Default)]
struct BufferViews {
    by_buffer: HashMap<u64, HashMap<TexelKey, (raw::BufferView, u64)>>,
    /// By index: (buffer, key, view) of each live view (None: free).
    of: Vec<Option<(u64, TexelKey, raw::BufferView)>>,
    /// Views kept by a sweep after their place in `by_buffer` was given to another (a write of
    /// them was found waiting): let go at the next sweep that finds them shown nowhere.
    stray: Vec<(u64, TexelKey, raw::BufferView, u32)>,
}
type TexelKey = (i32, u64, u64);
fn buffer_views() -> &'static Mutex<BufferViews> {
    static V: OnceLock<Mutex<BufferViews>> = OnceLock::new();
    V.get_or_init(Default::default)
}

// ---- Typed buffer views' lives. ----
//
// A typed buffer view is one per (buffer, format, offset, range), made at its first ask; the
// game's typed views are over its few large home buffers, at an offset of their own each frame,
// so one kept until its buffer goes was a leak (1.63 million views at second 450, 5,800 more a
// second: run t-final). Each view has an index in `TEXELS` and an id (its index and the index's
// generation): a descriptor of it (`Descriptor::Texel`) and a slot's kept descriptor
// (`crate::descriptors::Made`) carry the id. Each shader-visible slot showing a view counts it
// (`HeapSet::apply_locked`). A view shown by no slot for two sweeps running (`texel_sweep`,
// twice a second) goes: taken out of the list (a new ask makes a new one), marked dead (a kept
// descriptor of it is made again: `texel_live`), and destroyed once the card has done the work
// given before (`crate::work::Engine::after_card`). A write of it found waiting in a batch keeps
// it. Its index is taken again, with the next generation, once no slot counts it.

/// One view's cell: its state (generation << 3 | `USED` | `DEAD` | `FREED`), the slots showing
/// it, and the sweep at which it was first seen shown nowhere (0: shown, or not seen yet).
struct TexelCell {
    state: AtomicU64,
    shown: std::sync::atomic::AtomicU32,
    idle_since: std::sync::atomic::AtomicU32,
}
const USED: u64 = 4;
const DEAD: u64 = 1;
const FREED: u64 = 2;
const TEXEL_CHUNK: usize = 1 << 16;
const TEXEL_CHUNKS: usize = 1 << 8;
static TEXELS: [std::sync::atomic::AtomicPtr<TexelCell>; TEXEL_CHUNKS] = [const { std::sync::atomic::AtomicPtr::new(std::ptr::null_mut()) }; TEXEL_CHUNKS];
/// Indices given back (dead, shown nowhere), taken again before new ones.
static TEXEL_FREE: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// The next index never given.
static TEXEL_NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Typed buffer views made, and let go by the sweep (shown nowhere) or with their buffer.
pub(crate) static TEXELS_MADE: AtomicU64 = AtomicU64::new(0);
pub(crate) static TEXELS_SWEPT: AtomicU64 = AtomicU64::new(0);
pub(crate) static TEXELS_WITH_BUFFER: AtomicU64 = AtomicU64::new(0);
pub(crate) static TEXELS_KEPT_BY_WRITE: AtomicU64 = AtomicU64::new(0);

/// Cell `i` (made when `make` and not yet; None past the table or not made).
fn texel_cell(i: u32, make: bool) -> Option<&'static TexelCell> {
    use std::sync::atomic::Ordering::*;
    let c = TEXELS.get(i as usize / TEXEL_CHUNK)?;
    let mut p = c.load(Acquire);
    if p.is_null() {
        if !make {
            return None;
        }
        let cells: Box<[TexelCell]> = (0..TEXEL_CHUNK).map(|_| TexelCell { state: AtomicU64::new(0), shown: Default::default(), idle_since: Default::default() }).collect();
        let new = Box::into_raw(cells) as *mut TexelCell;
        p = match c.compare_exchange(std::ptr::null_mut(), new, AcqRel, Acquire) {
            Ok(_) => new,
            Err(other) => {
                // SAFETY: ours, never shared.
                drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(new, TEXEL_CHUNK)) });
                other
            }
        };
    }
    // SAFETY: a chunk is never freed, and the index is inside it.
    Some(unsafe { &*p.add(i as usize % TEXEL_CHUNK) })
}

/// Whether the typed view of id `id` lives (not marked dead, its index not taken again since).
pub(crate) fn texel_live(id: u64) -> bool {
    texel_cell(id as u32, false).is_some_and(|c| c.state.load(std::sync::atomic::Ordering::Acquire) == ((id >> 32) << 3 | USED))
}

/// A new view's index and id (under the list's lock).
fn texel_new() -> Option<(u32, u64)> {
    use std::sync::atomic::Ordering::*;
    let i = match TEXEL_FREE.lock().unwrap_or_else(|e| e.into_inner()).pop() {
        Some(i) => i,
        None => TEXEL_NEXT.fetch_add(1, AcqRel),
    };
    let c = texel_cell(i, true)?;
    let generation = (c.state.load(Acquire) >> 3).wrapping_add(1) & 0xffff_ffff;
    c.shown.store(0, Relaxed);
    c.idle_since.store(0, Relaxed);
    c.state.store(generation << 3 | USED, Release);
    TEXELS_MADE.fetch_add(1, Relaxed);
    texel_sweeper();
    Some((i, generation << 32 | i as u64))
}

/// A slot shows view `i` (`on`), or no longer does.
fn texel_shown(i: u32, on: bool) {
    use std::sync::atomic::Ordering::*;
    let Some(c) = texel_cell(i, false) else { return };
    if on {
        c.shown.fetch_add(1, AcqRel);
        c.idle_since.store(0, Relaxed);
    } else if c.shown.fetch_sub(1, AcqRel) == 1 && c.state.load(Acquire) & DEAD != 0 {
        texel_free(i);
    }
}

/// Index `i` taken back when its view is dead and shown nowhere (once: the state says so).
fn texel_free(i: u32) {
    use std::sync::atomic::Ordering::*;
    let Some(c) = texel_cell(i, false) else { return };
    let s = c.state.load(Acquire);
    if s & (USED | DEAD | FREED) != USED | DEAD || c.shown.load(Acquire) != 0 {
        return;
    }
    if c.state.compare_exchange(s, (s & !(USED | DEAD)) | FREED, AcqRel, Acquire).is_ok() {
        TEXEL_FREE.lock().unwrap_or_else(|e| e.into_inner()).push(i);
    }
}

/// Typed views about to be destroyed (dead), destroyed once the card has done the work given
/// before their last write was replaced.
struct TexelsGone(Arc<vk::Card>, Vec<raw::BufferView>);
impl Drop for TexelsGone {
    fn drop(&mut self) {
        for v in self.1.drain(..) {
            destroyed(raw::Handle::as_raw(v));
            unsafe { self.0.device.destroy_buffer_view(v, None) };
            vk::census::gone(vk::census::Kind::BufferView, 1);
        }
    }
}

/// The sweeper's thread, started with the first typed view.
fn texel_sweeper() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new().name("facade: typed views".into()).spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_millis(500));
            texel_sweep();
        });
    });
}

/// One sweep: the views shown by no slot since the sweep before last go.
pub(crate) fn texel_sweep() {
    if off('t') {
        return;
    }
    use std::sync::atomic::Ordering::*;
    static SWEEPS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let sweep = SWEEPS.fetch_add(1, AcqRel) + 1;
    let n = TEXEL_NEXT.load(Acquire);
    let mut idle = Vec::new();
    for i in 0..n {
        let Some(c) = texel_cell(i, false) else { continue };
        if c.state.load(Acquire) & (USED | DEAD) != USED || c.shown.load(Acquire) != 0 {
            continue;
        }
        match c.idle_since.load(Relaxed) {
            0 => c.idle_since.store(sweep, Relaxed),
            s if sweep.wrapping_sub(s) >= 2 => idle.push(i),
            _ => {}
        }
    }
    if idle.is_empty() {
        return;
    }
    // Out of the list (no new ask finds them), marked dead (no kept descriptor of them is
    // written again: `texel_live`, checked in the writer's batch).
    let mut gone: Vec<(u32, u64, TexelKey, raw::BufferView)> = Vec::new();
    {
        let mut all = buffer_views().lock().unwrap_or_else(|e| e.into_inner());
        for i in idle {
            let c = texel_cell(i, false).unwrap();
            if c.shown.load(Acquire) != 0 || c.idle_since.load(Relaxed) == 0 {
                continue;
            }
            let Some(Some((buffer, key, view))) = all.of.get_mut(i as usize).map(Option::take) else { continue };
            if let Some(m) = all.by_buffer.get_mut(&buffer) {
                if m.get(&key).is_some_and(|e| e.0 == view) {
                    m.remove(&key);
                }
            }
            all.stray.retain(|s| s.3 != i);
            c.state.fetch_or(DEAD, AcqRel);
            gone.push((i, buffer, key, view));
        }
    }
    // A write of one already in a batch or held (found alive before it was marked): it stays.
    let mut kept: std::collections::HashSet<u32> = Default::default();
    {
        let mut note = |w: &Descriptor| {
            if let Descriptor::Texel(_, _, id) = *w {
                kept.insert(id as u32);
            }
        };
        each_batch(|b| b.iter().for_each(|w| note(&w.d)));
        if HELD_N.load(Acquire) != 0 {
            held().writes.iter().for_each(|w| note(&w.d));
        }
    }
    let mut views = Vec::new();
    let mut back = Vec::new();
    for (i, buffer, key, view) in gone {
        let c = texel_cell(i, false).unwrap();
        // Every write made since was in a batch the look above waited for: a count of 0 now stays.
        if kept.contains(&i) || c.shown.load(Acquire) != 0 {
            c.state.fetch_and(!DEAD, AcqRel);
            c.idle_since.store(0, Relaxed);
            back.push((i, buffer, key, view));
            continue;
        }
        views.push(view);
        texel_free(i);
    }
    if !back.is_empty() {
        TEXELS_KEPT_BY_WRITE.fetch_add(back.len() as u64, Relaxed);
        let mut all = buffer_views().lock().unwrap_or_else(|e| e.into_inner());
        for (i, buffer, key, view) in back {
            all.of[i as usize] = Some((buffer, key, view));
            let id = (texel_cell(i, false).unwrap().state.load(Acquire) >> 3) << 32 | i as u64;
            match all.by_buffer.entry(buffer).or_default().entry(key) {
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert((view, id));
                }
                std::collections::hash_map::Entry::Occupied(_) => all.stray.push((buffer, key, view, i)),
            }
        }
    }
    if views.is_empty() {
        return;
    }
    TEXELS_SWEPT.fetch_add(views.len() as u64, Relaxed);
    let Ok(card) = crate::card::shared() else { return };
    let gone = TexelsGone(card, views);
    match crate::work::engine() {
        Ok(e) => e.after_card(Box::new(gone)),
        Err(_) => drop(gone),
    }
}

/// Diagnostics (a loss's census): each live picture view's picture, by view handle.
pub(crate) fn view_images() -> HashMap<u64, u64> {
    let all = image_views().lock().unwrap_or_else(|e| e.into_inner());
    all.iter().flat_map(|(&image, views)| views.values().map(move |v| (raw::Handle::as_raw(*v), image))).collect()
}

/// Diagnostics (a loss's census): each live typed buffer view's (buffer, offset, range), by view handle.
pub(crate) fn texel_ranges() -> HashMap<u64, (u64, u64, u64)> {
    let all = buffer_views().lock().unwrap_or_else(|e| e.into_inner());
    all.of.iter().flatten().map(|&(buffer, k, v)| (raw::Handle::as_raw(v), (buffer, k.1, k.2))).collect()
}

/// Diag `ONYX_SLOT_LOG=1`: picture and typed-buffer views destroyed, with when (`run_ms`), for
/// the census at a loss (the last 1 << 18).
static DESTROYED: Mutex<Option<(HashMap<u64, u64>, std::collections::VecDeque<u64>)>> = Mutex::new(None);
fn destroyed(view: u64) {
    if !slot_log_on() {
        return;
    }
    let mut g = DESTROYED.lock().unwrap_or_else(|e| e.into_inner());
    let (m, q) = g.get_or_insert_with(Default::default);
    if q.len() == 1 << 18 {
        if let Some(old) = q.pop_front() {
            m.remove(&old);
        }
    }
    m.insert(view, run_ms());
    q.push_back(view);
}
/// When a view was destroyed (`run_ms`), if it was lately.
pub(crate) fn destroyed_at(view: u64) -> Option<u64> {
    DESTROYED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|(m, _)| m.get(&view).copied())
}

/// The picture is going: its views go first.
pub(crate) fn forget_image(card: &vk::Card, image: raw::Image) {
    use raw::Handle;
    let views = image_views().lock().unwrap_or_else(|e| e.into_inner()).remove(&image.as_raw());
    if let Some(views) = views {
        unhold(&views.values().map(|v| v.as_raw()).collect::<Vec<_>>(), &[], None);
        for v in views.into_values() {
            destroyed(v.as_raw());
            unsafe { card.device.destroy_image_view(v, None) };
            vk::census::gone(vk::census::Kind::ImageView, 1);
        }
    }
}

/// The buffer is going: its typed views go first.
pub(crate) fn forget_buffer(card: &vk::Card, buffer: raw::Buffer) {
    use raw::Handle;
    use std::sync::atomic::Ordering::*;
    let views: Vec<(raw::BufferView, u32)> = {
        let mut all = buffer_views().lock().unwrap_or_else(|e| e.into_inner());
        let mut v: Vec<(raw::BufferView, u32)> = all.by_buffer.remove(&buffer.as_raw()).map_or(Vec::new(), |m| m.into_values().map(|(v, id)| (v, id as u32)).collect());
        let b = buffer.as_raw();
        all.stray.retain(|s| {
            if s.0 == b {
                v.push((s.2, s.3));
            }
            s.0 != b
        });
        for &(_, i) in &v {
            if let Some(e) = all.of.get_mut(i as usize) {
                *e = None;
            }
            if let Some(c) = texel_cell(i, false) {
                c.state.fetch_or(DEAD, AcqRel);
            }
        }
        v
    };
    unhold(&[], &views.iter().map(|v| v.0.as_raw()).collect::<Vec<_>>(), Some(buffer));
    TEXELS_WITH_BUFFER.fetch_add(views.len() as u64, Relaxed);
    for (v, i) in views {
        // Its index is taken again once no slot shows it (`texel_shown`).
        texel_free(i);
        destroyed(v.as_raw());
        unsafe { card.device.destroy_buffer_view(v, None) };
        vk::census::gone(vk::census::Kind::BufferView, 1);
    }
}

/// The component one of Direct3D's mapping's three-bit fields selects: a channel of the view
/// (0 to 3), or a constant (4: 0, 5: 1).
fn swizzle(field: u32, base: [raw::ComponentSwizzle; 4]) -> raw::ComponentSwizzle {
    match field {
        0..=3 => base[field as usize],
        4 => raw::ComponentSwizzle::ZERO,
        _ => raw::ComponentSwizzle::ONE,
    }
}

/// The view a Direct3D view of a picture asks for: made at the first ask, then the same one.
/// The Vulkan format is the view format's (a depth picture's own, with the plane the DXGI
/// format names); a view format other than the picture's on a picture made without a mutable
/// format (no typeless format, no castable list) is the picture's own, and said. A stencil
/// plane is read in the second channel, as Direct3D's X24_TYPELESS_G8_UINT and
/// X32_TYPELESS_G8X24_UINT give it; A8_UNORM's one channel is alpha.
pub(crate) fn image_view(t: &crate::card::Texture, a: ViewAsk) -> Result<(raw::ImageView, raw::Format), String> {
    use raw::ComponentSwizzle as C;
    let card = crate::card::shared_ref()?;
    let aspects = t.aspects();
    let (levels_all, layers_all) = t.counts();
    let depth = aspects != raw::ImageAspectFlags::COLOR;
    let dxgi = if a.format.0 == 0 { t.desc().Format } else { a.format };
    let mut base = [C::R, C::G, C::B, C::A];
    let (format, aspect) = if depth {
        // The plane: stencil for the formats that name it or plane 1; else depth. A target's
        // view (depth-stencil) takes every plane.
        let stencil = matches!(dxgi.0, 22 | 47) || a.plane == 1;
        let aspect = if a.usage == raw::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT {
            aspects
        } else if stencil {
            base = [C::ZERO, C::R, C::ZERO, C::ONE];
            raw::ImageAspectFlags::STENCIL & aspects
        } else {
            raw::ImageAspectFlags::DEPTH & aspects
        };
        (t.format(), aspect)
    } else {
        let info = crate::formats::info(dxgi).ok_or_else(|| format!("a view of DXGI format {}, which is not in the table of formats", dxgi.0))?;
        // (A8_UNORM kept as R8_UNORM on a card without A8_UNORM_KHR: its byte is alpha)
        if dxgi.0 == 65 && info.vk == raw::Format::R8_UNORM {
            base = [C::ZERO, C::ZERO, C::ZERO, C::R];
        }
        let mut f = info.vk;
        // The contract's 64-bit texture atomics read a storage view of R32G32_UINT (Direct3D's
        // form of a 64-bit integer view) as R64_UINT (set 2 binding 128 + shape): the view of
        // that format for programs' storage use is R64_UINT where the picture allows it.
        if dxgi.0 == 17 && a.usage == raw::ImageUsageFlags::STORAGE && t.r64() {
            f = raw::Format::R64_UINT;
        }
        if f != t.format() && !t.mutable() {
            once("a view in another format of a picture not made for it", || format!("DXGI format {} on a picture of {:?}: the picture's own is used", dxgi.0, t.format()));
            f = t.format();
        }
        (f, raw::ImageAspectFlags::COLOR)
    };
    if aspect.is_empty() {
        return Err(format!("a view of plane {} of a picture of {:?}", a.plane, t.format()));
    }
    if a.level >= levels_all {
        return Err(format!("a view of level {} of a picture of {levels_all} levels", a.level));
    }
    let levels = if a.levels == u32::MAX || a.levels == 0 { levels_all - a.level } else { a.levels.min(levels_all - a.level) };
    let three = t.desc().Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D;
    // A 2D view of a volume's slices (a render target's): its layers are slices of one level.
    let slices = if three { t.extent(a.level).depth } else { layers_all };
    if a.ty != raw::ImageViewType::TYPE_3D && a.layer >= slices {
        return Err(format!("a view of layer {} of a picture of {slices} layers", a.layer));
    }
    let layers = if a.ty == raw::ImageViewType::TYPE_3D { 1 } else if a.layers == u32::MAX || a.layers == 0 { slices.saturating_sub(a.layer).max(1) } else { a.layers.min(slices.saturating_sub(a.layer)).max(1) };
    let m = if a.mapping & 0x1000 != 0 { a.mapping } else { 0x1688 };
    let sw = [swizzle(m & 7, base), swizzle(m >> 3 & 7, base), swizzle(m >> 6 & 7, base), swizzle(m >> 9 & 7, base)];
    let key = ViewKey { format: format.as_raw(), ty: a.ty.as_raw(), aspect: aspect.as_raw(), level: a.level, levels, layer: a.layer, layers, swizzle: sw.map(|s| s.as_raw()), usage: a.usage.as_raw() };
    use raw::Handle;
    let mut all = image_views().lock().unwrap_or_else(|e| e.into_inner());
    let views = all.entry(t.image().as_raw()).or_default();
    if let Some(v) = views.get(&key) {
        return Ok((*v, format));
    }
    let mut usage = raw::ImageViewUsageCreateInfo::default().usage(a.usage);
    let info = raw::ImageViewCreateInfo::default()
        .image(t.image())
        .view_type(a.ty)
        .format(format)
        .components(raw::ComponentMapping { r: sw[0], g: sw[1], b: sw[2], a: sw[3] })
        .subresource_range(raw::ImageSubresourceRange { aspect_mask: aspect, base_mip_level: a.level, level_count: levels, base_array_layer: a.layer, layer_count: layers })
        .push_next(&mut usage);
    let v = unsafe { card.device.create_image_view(&info, None) }.map_err(|e| format!("vk: a picture's view ({:?} as {format:?}, {:?}): {e:?}", t.format(), a.ty))?;
    vk::census::made(vk::census::Kind::ImageView, 1);
    views.insert(key, v);
    Ok((v, format))
}

/// A typed buffer's view: `count` elements of `format` from element `first`.
fn texel_view(res: &ID3D12Resource, format: DXGI_FORMAT, first: u64, count: u32, written: bool) -> Result<(raw::BufferView, u64), String> {
    let info = crate::formats::info(format).filter(|i| i.block == (1, 1)).ok_or_else(|| format!("a typed buffer view of DXGI format {}, which is not in the table of formats", format.0))?;
    let channels = if matches!(format.0, 5..=8) { 3 } else { 1 };
    let (buffer, offset, range) = buffer_range(res, first, count, info.bytes as u64, Line::Texel { written, channels })?;
    let card = crate::card::shared_ref()?;
    let range = range.min(card.limits.max_texel_buffer_elements as u64 * info.bytes as u64);
    use raw::Handle;
    let mut all = buffer_views().lock().unwrap_or_else(|e| e.into_inner());
    let key = (info.vk.as_raw(), offset, range);
    if let Some(v) = all.by_buffer.get(&buffer.as_raw()).and_then(|m| m.get(&key)) {
        return Ok(*v);
    }
    let (i, id) = texel_new().ok_or("more typed buffer views than the list of them holds")?;
    let v = match unsafe { card.device.create_buffer_view(&raw::BufferViewCreateInfo::default().buffer(buffer).format(info.vk).offset(offset).range(range), None) } {
        Ok(v) => v,
        Err(e) => {
            // The index back, dead and shown nowhere.
            if let Some(c) = texel_cell(i, false) {
                c.state.fetch_or(DEAD, std::sync::atomic::Ordering::AcqRel);
            }
            texel_free(i);
            return Err(format!("vk: a buffer's view as {:?}: {e:?}", info.vk));
        }
    };
    vk::census::made(vk::census::Kind::BufferView, 1);
    all.by_buffer.entry(buffer.as_raw()).or_default().insert(key, (v, id));
    if all.of.len() <= i as usize {
        all.of.resize(i as usize + 1, None);
    }
    all.of[i as usize] = Some((buffer.as_raw(), key, v));
    Ok((v, id))
}

// ---- Samplers. ----

/// A sampler as Direct3D describes it, in one form for heap samplers and static ones: the
/// filter, the three address modes, the bias, anisotropy, comparison, border colour and the
/// range of levels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SamplerAsk {
    pub filter: i32,
    pub address: [i32; 3],
    pub bias: f32,
    pub anisotropy: u32,
    pub compare: i32,
    pub border: [f32; 4],
    /// The border colour is of integers (a static sampler's _UINT colours).
    pub border_uint: bool,
    pub min_lod: f32,
    pub max_lod: f32,
}

/// A heap sampler's description.
pub(crate) fn sampler_of(d: &D3D12_SAMPLER_DESC) -> SamplerAsk {
    SamplerAsk { filter: d.Filter.0, address: [d.AddressU.0, d.AddressV.0, d.AddressW.0], bias: d.MipLODBias, anisotropy: d.MaxAnisotropy, compare: d.ComparisonFunc.0, border: d.BorderColor, border_uint: false, min_lod: d.MinLOD, max_lod: d.MaxLOD }
}

/// A static sampler's description (Direct3D's three border colours, and their integer forms).
pub(crate) fn static_sampler_of(d: &D3D12_STATIC_SAMPLER_DESC1) -> SamplerAsk {
    let (border, border_uint) = match d.BorderColor.0 {
        0 => ([0.0; 4], false),
        1 => ([0.0, 0.0, 0.0, 1.0], false),
        2 => ([1.0; 4], false),
        3 => ([0.0, 0.0, 0.0, 1.0], true),
        _ => ([1.0; 4], true),
    };
    SamplerAsk { filter: d.Filter.0, address: [d.AddressU.0, d.AddressV.0, d.AddressW.0], bias: d.MipLODBias, anisotropy: d.MaxAnisotropy, compare: d.ComparisonFunc.0, border, border_uint, min_lod: d.MinLOD, max_lod: d.MaxLOD }
}

/// Direct3D's comparison function as Vulkan's (Direct3D's numbers are Vulkan's plus one; 0,
/// "none", is never).
pub(crate) fn compare_op(f: i32) -> raw::CompareOp {
    raw::CompareOp::from_raw((f - 1).clamp(0, 7))
}

/// The sampler for a description: made at the first ask, then the same one (kept for the run).
/// Direct3D's filter is read by its fields: bit 0 the level filter, bit 2 the magnifying one,
/// bit 4 the minifying one, bit 6 anisotropy, bits 7 and 8 the reduction (comparison, minimum,
/// maximum). A border colour that is none of Vulkan's three is a custom one where the card has
/// those, else the nearest of the three, and said.
pub(crate) fn sampler(a: &SamplerAsk) -> Result<raw::Sampler, String> {
    static MADE: Mutex<Vec<(SamplerAsk, raw::Sampler)>> = Mutex::new(Vec::new());
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, s)) = made.iter().find(|(k, _)| k == a) {
        return Ok(*s);
    }
    let card = crate::card::shared()?;
    let linear = |bit: i32| if a.filter >> bit & 1 != 0 { raw::Filter::LINEAR } else { raw::Filter::NEAREST };
    let reduction = a.filter >> 7 & 3;
    let anisotropic = a.filter & 0x40 != 0;
    let address = |m: i32| match m {
        1 => raw::SamplerAddressMode::REPEAT,
        2 => raw::SamplerAddressMode::MIRRORED_REPEAT,
        4 => raw::SamplerAddressMode::CLAMP_TO_BORDER,
        5 => raw::SamplerAddressMode::MIRROR_CLAMP_TO_EDGE,
        _ => raw::SamplerAddressMode::CLAMP_TO_EDGE,
    };
    let b = a.border;
    let standard = match (b, a.border_uint) {
        ([0.0, 0.0, 0.0, 0.0], false) => Some(raw::BorderColor::FLOAT_TRANSPARENT_BLACK),
        ([0.0, 0.0, 0.0, 1.0], false) => Some(raw::BorderColor::FLOAT_OPAQUE_BLACK),
        ([1.0, 1.0, 1.0, 1.0], false) => Some(raw::BorderColor::FLOAT_OPAQUE_WHITE),
        ([0.0, 0.0, 0.0, 1.0], true) => Some(raw::BorderColor::INT_OPAQUE_BLACK),
        ([1.0, 1.0, 1.0, 1.0], true) => Some(raw::BorderColor::INT_OPAQUE_WHITE),
        _ => None,
    };
    let bordered = a.address.contains(&4);
    let mut custom = raw::SamplerCustomBorderColorCreateInfoEXT::default().custom_border_color(raw::ClearColorValue { float32: b }).format(raw::Format::UNDEFINED);
    let mut minmax = raw::SamplerReductionModeCreateInfo::default().reduction_mode(if reduction == 2 { raw::SamplerReductionMode::MIN } else { raw::SamplerReductionMode::MAX });
    let max_aniso = card.facts().max_sampler_anisotropy.max(1.0);
    let mut info = raw::SamplerCreateInfo::default()
        .mag_filter(linear(2))
        .min_filter(linear(4))
        .mipmap_mode(if a.filter & 1 != 0 { raw::SamplerMipmapMode::LINEAR } else { raw::SamplerMipmapMode::NEAREST })
        .address_mode_u(address(a.address[0]))
        .address_mode_v(address(a.address[1]))
        .address_mode_w(address(a.address[2]))
        .mip_lod_bias(a.bias)
        .anisotropy_enable(anisotropic && a.anisotropy > 1)
        .max_anisotropy((a.anisotropy as f32).clamp(1.0, max_aniso))
        .compare_enable(reduction == 1)
        .compare_op(compare_op(a.compare))
        .min_lod(a.min_lod)
        .max_lod(a.max_lod.max(a.min_lod))
        .border_color(standard.unwrap_or(raw::BorderColor::FLOAT_TRANSPARENT_BLACK));
    if bordered && standard.is_none() {
        if card.enabled().custom_border {
            info = info.border_color(if a.border_uint { raw::BorderColor::INT_CUSTOM_EXT } else { raw::BorderColor::FLOAT_CUSTOM_EXT }).push_next(&mut custom);
        } else {
            once("a sampler's border colour", || format!("{b:?} is none of Vulkan's three and the card has no custom border colours: transparent black is used"));
        }
    }
    if reduction >= 2 {
        info = info.push_next(&mut minmax);
    }
    let s = unsafe { card.device.create_sampler(&info, None) }.map_err(|e| format!("vk: a sampler: {e:?}"))?;
    vk::census::made(vk::census::Kind::Sampler, 1);
    made.push((*a, s));
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slot write that waits for the card's address map (`write_after` with a count of ranges
    /// not yet settled) does not hold its writer; a later write of the same slot with nothing to
    /// wait for goes behind it, so the slot ends with the later one; a slot with no held write is
    /// written at the next flush of the threads' batches; and `flush_held` (at every submission and processor signal) leaves
    /// nothing of the set held, each slot with its last write.
    #[test]
    fn a_write_waiting_for_the_address_map_is_held_its_slots_later_writes_go_behind_it_and_a_flush_makes_them() {
        let Ok(s) = shared() else { return println!("skipped: no card with the views' layouts") };
        let card = s.card.clone();
        if card.settled_to(u64::MAX) {
            return println!("skipped: {} has no settle queue (writes never wait)", card.name());
        }
        let set = HeapSet::new(false, 8).unwrap();
        let (buffer, needs_memory) = card.buffer(256, vk::Import::No).unwrap();
        let ty = card.memory_type(needs_memory.memory_type_bits, raw::MemoryPropertyFlags::DEVICE_LOCAL).unwrap();
        let memory = card.allocate_type(ty, needs_memory.size).unwrap();
        unsafe { card.device.bind_buffer_memory(buffer, memory, 0) }.unwrap();
        let buf = Descriptor::Buffer(raw::DescriptorType::STORAGE_BUFFER, buffer, 0, 256);
        let null = Descriptor::Null(raw::DescriptorType::STORAGE_BUFFER);
        let kind = |i: usize| set.writing.lock().unwrap().kinds[i];
        // A range made now, which no settle has been waited for yet.
        card.address_made();
        let needs = card.addresses_made();
        assert!(set.write_after(3, buf, WRITTEN_MADE, needs));
        assert!(set.write_after(3, null, WRITTEN_MADE, 0), "a later write of a held slot is taken");
        assert!(set.write_after(5, buf, WRITTEN_MADE, needs));
        assert!(set.write_after(4, buf, WRITTEN_MADE, 0));
        assert_eq!(kind(4), KIND_NULL, "a write with nothing to wait for waits in its thread's batch");
        flush_batches();
        assert_eq!(kind(4), KIND_BUFFER, "a slot with no held write is written at the batches' flush");
        // A processor's signal meanwhile: raised behind the held writes, or by its caller when
        // none is held any more.
        let timeline = card.timeline(0).unwrap();
        let behind = signal_after_held(timeline, 5);
        if !behind {
            card.signal_timeline(timeline, 5).unwrap();
        }
        flush_held(false);
        assert_eq!(card.timeline_value(timeline).unwrap(), 5, "the fence's card side has its value after the flush (raised behind the writes: {behind})");
        unsafe { card.device.destroy_semaphore(timeline, None) };
        assert!(card.settled_to(needs), "the flush waited for the map to hold the range");
        let me = &set as *const HeapSet as usize;
        assert!(held().writes.iter().all(|w| w.set != me), "nothing of the set is held after a flush");
        assert_eq!(kind(5), KIND_BUFFER, "the held write is in the set");
        assert_eq!(kind(3), KIND_NULL, "the slot ends with its last write, made after the held one");
        drop(set);
        unsafe {
            card.device.destroy_buffer(buffer, None);
            card.free(memory, ty, needs_memory.size);
        }
    }

    /// Slot writes wait in their thread's batch; a flush makes every thread's, and a slot ends
    /// with the write made last even where the batch holding an earlier write of it is made
    /// after (each write is made only while it is its slot's last); a set going takes its
    /// writes out of every batch, and a view going makes the writes naming it null.
    #[test]
    fn batched_slot_writes_end_with_each_slots_last_write_whichever_batch_is_made_first() {
        let Ok(s) = shared() else { return println!("skipped: no card with the views' layouts") };
        let card = s.card.clone();
        // In a box, as a heap holds it: its writes name it by its address.
        let set = Box::new(HeapSet::new(false, 8).unwrap());
        let (buffer, needs_memory) = card.buffer(256, vk::Import::No).unwrap();
        let ty = card.memory_type(needs_memory.memory_type_bits, raw::MemoryPropertyFlags::DEVICE_LOCAL).unwrap();
        let memory = card.allocate_type(ty, needs_memory.size).unwrap();
        unsafe { card.device.bind_buffer_memory(buffer, memory, 0) }.unwrap();
        let buf = Descriptor::Buffer(raw::DescriptorType::STORAGE_BUFFER, buffer, 0, 256);
        let null = Descriptor::Null(raw::DescriptorType::STORAGE_BUFFER);
        let kind = |i: usize| set.writing.lock().unwrap().kinds[i];
        // This thread's batch is listed before the other thread's: made first by a flush.
        assert!(set.write_made(1, buf, WRITTEN_MADE));
        let addr = &*set as *const HeapSet as usize;
        std::thread::spawn(move || {
            let set = unsafe { &*(addr as *const HeapSet) };
            assert!(set.write_made(2, buf, WRITTEN_MADE), "the other thread's write, first");
        })
        .join()
        .unwrap();
        assert!(set.write_made(2, null, WRITTEN_MADE), "this thread's write of the same slot, after");
        flush_batches();
        assert_eq!(kind(1), KIND_BUFFER);
        assert_eq!(kind(2), KIND_NULL, "the slot ends with its last write, though the batch with the earlier one was made after");
        // A buffer going: a write naming it, not yet made, is made null.
        assert!(set.write_made(3, buf, WRITTEN_MADE));
        unhold(&[], &[], Some(buffer));
        flush_batches();
        assert_eq!(kind(3), KIND_NULL, "a write naming a buffer that went is made null");
        // A set going: its writes leave every batch.
        assert!(set.write_made(4, buf, WRITTEN_MADE));
        drop(set);
        assert!(BATCHES.lock().unwrap().iter().all(|b| b.writes.lock().unwrap().iter().all(|w| w.set != addr)), "no batch names a set that went");
        flush_batches();
        unsafe {
            card.device.destroy_buffer(buffer, None);
            card.free(memory, ty, needs_memory.size);
        }
    }
}
