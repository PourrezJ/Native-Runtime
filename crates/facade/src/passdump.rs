//! Diag: what each pass of one frame left in its targets (`ONYX_PASS_DUMP=<present>[,<dir>]`,
//! or `world+K` in place of the present: the Kth present after a frame of over 100 draws and
//! dispatches (`world<N>+K`: over N); or `s<seconds>`: the first present that many seconds after
//! the swap chain's first). Off unless the switch is set; then one relaxed load per hook.
//!
//! The frame is the one recorded between that present and the next (lists are recorded at the
//! game's pace, so a list begun just before the present and recorded across it is caught from
//! the present on). In that frame:
//! - every draw and dispatch is a line of `events.tsv` (its list, the pipeline's name, the
//!   targets of a draw), every rendering scope begun and every texture barrier too (the game's
//!   Direct3D layouts or states, before and after);
//! - a texture is snapshot (copied, every k-th row, to processor memory, by the card, in the
//!   list's own order) when a barrier moves it out of a layout it is written in (render
//!   target, depth-stencil write, unordered access, copy destination), and a render target or
//!   depth target when the rendering scope that wrote it is followed by one without it, and at
//!   the list's close. So each pass's output is caught once, at the point its writer is done.
//!
//! Three presents later the card is waited for (`Engine::settle`) and each snapshot is written
//! into `<dir>` (default `$ONYX_LOGS/<ONYX_RUN>-passes`, else `passes` in the working folder):
//! `NNNN.ppm` (at most 480 by 270, a picture: normalised floats and depth between their 0.5th
//! and 99.5th percentiles, NaN magenta, infinities cyan), `NNNN.bin` (the copied rows as the
//! card gave them), and a line of `index.tsv` with the pass, the texture, the format and per
//! channel min / max / mean of the finite values and the counts of NaN, infinite and zero
//! values. Numbered in the order the card ran the lists (their submissions), then the order of
//! recording within a list. `events.tsv` is in that order too. Pipelines are named as gfx
//! names them ("game pipeline N: <stage> <digest>"); where `ONYX_ENGINE_CACHE` has an
//! `shader/index.tsv`, each digest's program name is added.

use crate::Win32::Graphics::Direct3D12::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use vk::ash::vk as raw;

/// Presents the recording is caught over: the game records a frame's lists while the one before
/// is on the card, so two intervals hold all of one frame's recordings (the `present` lines of
/// `events.tsv` show where the submissions of each frame begin).
const FRAMES: u64 = 2;
/// Rows a snapshot keeps at most (every k-th), and columns its picture keeps.
const ROWS: u32 = 270;
const COLUMNS: u32 = 480;
/// Snapshots in one frame at most, and their bytes.
const MOST: usize = 4000;
const BUDGET: u64 = 6 << 30;

struct Config {
    /// The present after which the frame is caught (None: `world`, or `after`).
    at: Option<u64>,
    world: u64,
    /// `world<calls>+K`: a frame counts as the world's with over this many calls (default 100).
    over: u64,
    /// `s<seconds>`: the first present that many seconds after the swap chain's first.
    after: Option<std::time::Instant>,
    dir: std::path::PathBuf,
}

fn config() -> Option<&'static Config> {
    static C: OnceLock<Option<Config>> = OnceLock::new();
    C.get_or_init(|| {
        let v = std::env::var("ONYX_PASS_DUMP").ok()?;
        let mut p = v.splitn(2, ',');
        let first = p.next()?.trim();
        let mut after = None;
        let mut over = 100;
        let (at, world) = match (first.strip_prefix("world"), first.strip_prefix('s')) {
            (Some(k), _) => {
                let (calls, k) = k.split_once('+').unwrap_or((k, "1"));
                if !calls.is_empty() {
                    over = calls.parse().ok()?;
                }
                (None, k.parse().unwrap_or(1).max(1))
            }
            (_, Some(t)) => {
                after = Some(std::time::Instant::now() + std::time::Duration::from_secs_f64(t.parse::<f64>().ok()?));
                (None, 0u64)
            }
            _ => (Some(first.parse::<u64>().ok()?), 0u64),
        };
        let dir = match p.next() {
            Some(d) => d.into(),
            None => match (std::env::var_os("ONYX_LOGS"), std::env::var_os("ONYX_RUN")) {
                (Some(l), Some(r)) => std::path::Path::new(&l).join(format!("{}-passes", r.to_string_lossy())),
                _ => "passes".into(),
            },
        };
        let when = match (at, after) {
            (Some(a), _) => format!("present {a}"),
            (None, Some(_)) => format!("the first present after {first}"),
            (None, None) => format!("the {world}th present after a frame of over {over} draws and dispatches"),
        };
        eprintln!("facade: ONYX_PASS_DUMP: the frame after {when} goes to {}", dir.display());
        Some(Config { at, world, over, after, dir })
    })
    .as_ref()
}

/// The frame is being recorded (hooks act), and lists submitted are still being ordered.
static ARMED: AtomicBool = AtomicBool::new(false);
static ORDERING: AtomicBool = AtomicBool::new(false);
static DONE: AtomicBool = AtomicBool::new(false);
static PRESENTS: AtomicU64 = AtomicU64::new(0);
static WORLD_SEEN: AtomicU64 = AtomicU64::new(0);
static LAST_CALLS: AtomicU64 = AtomicU64::new(0);
static ARMED_AT: AtomicU64 = AtomicU64::new(0);
static SEQ: AtomicU64 = AtomicU64::new(0);
static IDS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
static LEFT: AtomicU64 = AtomicU64::new(0);

/// The hooks act (the frame is being recorded).
#[inline]
pub(crate) fn armed() -> bool {
    ARMED.load(Relaxed)
}

/// One list recording's part: its number, and the targets its rendering scopes wrote that are
/// not yet snapshot.
#[derive(Default)]
pub(crate) struct ListDump {
    id: u64,
    dirty: Vec<Target>,
    /// The last call's pipeline name, and how many calls in a row had it (events are joined).
    last: Option<(String, u64)>,
    /// The short names of the last pipelines that ran calls (a barrier's writer, when it names
    /// no target of a scope: a dispatch's).
    recent: String,
    barred: bool,
}

#[derive(Clone)]
struct Target {
    resource: ID3D12Resource,
    level: u32,
    layer: u32,
    layout: raw::ImageLayout,
    by: String,
}

struct Shot {
    seq: u64,
    list: u64,
    label: String,
    by: String,
    name: String,
    size: u64,
    mapped: *mut u8,
    format: raw::Format,
    dxgi: i32,
    width: u32,
    height: u32,
    level: u32,
    layer: u32,
    step: u32,
    rows: u32,
    pitch: u64,
    texel: u32,
    depth: bool,
}
unsafe impl Send for Shot {}

static SHOTS: Mutex<Vec<Shot>> = Mutex::new(Vec::new());

/// Processor memory the copies land in: chunks of 256 MiB (one buffer each), handed out in
/// order; all given back once the frame is written.
struct Chunk {
    buffer: raw::Buffer,
    memory: raw::DeviceMemory,
    ty: u32,
    size: u64,
    mapped: *mut u8,
    used: u64,
}
unsafe impl Send for Chunk {}
static CHUNKS: Mutex<Vec<Chunk>> = Mutex::new(Vec::new());
const CHUNK: u64 = 256 << 20;

/// `size` bytes of processor memory the card copies into: (buffer, offset, the bytes), filled
/// with 0xa5 (a copy that never ran leaves them so).
fn space(card: &vk::Card, size: u64) -> std::result::Result<(raw::Buffer, u64, *mut u8), String> {
    let size = size.next_multiple_of(16);
    let mut chunks = locked(&CHUNKS);
    if chunks.last().is_none_or(|c| c.used + size > c.size) {
        let want = CHUNK.max(size);
        let ty = card.memory_type_for(vk::Place::SystemCached).ok_or("no processor memory")?;
        let (buffer, req) = card.buffer(want, vk::Import::No)?;
        let memory = card.allocate_type(ty, req.size)?;
        unsafe { card.device.bind_buffer_memory(buffer, memory, 0) }.map_err(|e| format!("bind: {e:?}"))?;
        let mapped = card.map(memory)? as *mut u8;
        chunks.push(Chunk { buffer, memory, ty, size: req.size, mapped, used: 0 });
    }
    let c = chunks.last_mut().expect("made");
    let at = c.used;
    c.used += size;
    let p = unsafe { c.mapped.add(at as usize) };
    unsafe { std::ptr::write_bytes(p, 0xa5, size as usize) };
    Ok((c.buffer, at, p))
}

fn free_chunks(card: &vk::Card) {
    for c in std::mem::take(&mut *locked(&CHUNKS)) {
        unsafe {
            card.unmap(c.memory);
            card.device.destroy_buffer(c.buffer, None);
            card.free(c.memory, c.ty, c.size);
        }
    }
}

/// An ExecuteIndirect's arguments as the card had them at the call: the count (when a count
/// buffer is given) and the first records.
struct Args {
    seq: u64,
    list: u64,
    label: String,
    kind: i32,
    max: u32,
    stride: u32,
    records: u32,
    counted: bool,
    mapped: *mut u8,
}
unsafe impl Send for Args {}
static ARGS: Mutex<Vec<Args>> = Mutex::new(Vec::new());
/// Records of an ExecuteIndirect copied at most.
const RECORDS: u32 = 4096;

/// ExecuteIndirect (`kind`: Direct3D's argument type; `at`: the arguments' buffer, offset and
/// the buffer's width; `gpu`: the card addresses of the first record and of the count): the count
/// and the first records copied, before the call, to processor memory, and said in events with
/// the pipeline.
pub(crate) fn indirect(card: &vk::Card, cb: raw::CommandBuffer, d: &mut ListDump, pipeline: Option<&ID3D12PipelineState>, kind: i32, at: (raw::Buffer, u64, u64), max: u32, stride: u32, count: Option<(raw::Buffer, u64)>, gpu: (u64, Option<u64>)) {
    d.flush(cb);
    let name = pipeline.map_or(String::new(), |p| p.0.name());
    let label = format!("kind {kind} max {max} stride {stride} count buffer {} args at {:#x}{}\t{name}", count.is_some(), gpu.0, gpu.1.map_or(String::new(), |c| format!(" count at {c:#x}")));
    let r = (|| -> std::result::Result<Args, String> {
        let (buffer_in, offset, width) = at;
        let records = max.min(RECORDS).min((width.saturating_sub(offset) / stride.max(1) as u64) as u32);
        let bytes = records as u64 * stride as u64;
        let size = 16 + bytes.max(4);
        let (buffer, base, mapped) = space(card, size)?;
        let any = raw::AccessFlags::MEMORY_READ | raw::AccessFlags::MEMORY_WRITE;
        let all = raw::PipelineStageFlags::ALL_COMMANDS;
        let mb = [raw::MemoryBarrier::default().src_access_mask(any).dst_access_mask(any)];
        unsafe {
            card.device.cmd_pipeline_barrier(cb, all, all, raw::DependencyFlags::empty(), &mb, &[], &[]);
            if let Some((c, co)) = count {
                card.device.cmd_copy_buffer(cb, c, buffer, &[raw::BufferCopy { src_offset: co, dst_offset: base, size: 4 }]);
            }
            if bytes > 0 {
                card.device.cmd_copy_buffer(cb, buffer_in, buffer, &[raw::BufferCopy { src_offset: offset, dst_offset: base + 16, size: bytes }]);
            }
            card.device.cmd_pipeline_barrier(cb, all, all, raw::DependencyFlags::empty(), &mb, &[], &[]);
        }
        Ok(Args { seq: 0, list: 0, label: label.clone(), kind, max, stride, records, counted: count.is_some(), mapped })
    })();
    match r {
        Ok(mut a) => {
            a.list = d.id(cb);
            a.seq = SEQ.fetch_add(1, Relaxed);
            let seq = a.seq;
            locked(&ARGS).push(a);
            d.event(cb, format!("indirect\t{label}\targs seq {seq}"));
        }
        Err(e) => d.event(cb, format!("indirect\t{label}\tnot copied: {e}")),
    }
}
/// (seq, list id, text).
static EVENTS: Mutex<Vec<(u64, u64, String)>> = Mutex::new(Vec::new());
/// A command buffer's recording number while the frame is ordered, and the submission order.
static CBS: Mutex<Option<HashMap<raw::CommandBuffer, u64>>> = Mutex::new(None);
static ORDER: Mutex<Vec<u64>> = Mutex::new(Vec::new());

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A present (the swap chain's): arms the frame after the chosen one, disarms after it, and
/// three presents later writes it.
pub(crate) fn on_present() {
    let Some(c) = config() else { return };
    if DONE.load(Relaxed) {
        return;
    }
    let n = PRESENTS.fetch_add(1, Relaxed) + 1;
    let calls = crate::views::TALLY.recorded.load(Relaxed);
    let frame = calls - LAST_CALLS.swap(calls, Relaxed);
    if ORDERING.load(Relaxed) {
        // A present's place among the submissions.
        let id = IDS.fetch_add(1, Relaxed) + 1;
        locked(&ORDER).push(id);
        locked(&EVENTS).push((SEQ.fetch_add(1, Relaxed), id, format!("present\t{n} (the frame before it had {frame} draws and dispatches)")));
    }
    if ARMED.load(Relaxed) && n < ARMED_AT.load(Relaxed) + FRAMES {
        return;
    }
    if ARMED.load(Relaxed) {
        ARMED.store(false, Relaxed);
        eprintln!("facade: ONYX_PASS_DUMP: frame recorded (presents {}..{n}), {} snapshots, {} left out", ARMED_AT.load(Relaxed), locked(&SHOTS).len(), LEFT.load(Relaxed));
        return;
    }
    let at = ARMED_AT.load(Relaxed);
    if at != 0 {
        if n >= at + FRAMES + 3 {
            DONE.store(true, Relaxed);
            ORDERING.store(false, Relaxed);
            let _ = std::thread::Builder::new().name("facade: pass dump".into()).spawn(|| {
                if let Err(e) = write(&config().expect("set").dir) {
                    eprintln!("facade: ONYX_PASS_DUMP: not written: {e}");
                }
            });
        }
        return;
    }
    let go = match (c.at, c.after) {
        (Some(a), _) => n == a,
        (None, Some(t)) => std::time::Instant::now() >= t,
        (None, None) => frame > c.over && WORLD_SEEN.fetch_add(1, Relaxed) + 1 == c.world,
    };
    if go {
        *locked(&CBS) = Some(HashMap::new());
        ARMED_AT.store(n, Relaxed);
        ORDERING.store(true, Relaxed);
        ARMED.store(true, Relaxed);
        eprintln!("facade: ONYX_PASS_DUMP: armed after present {n} (the frame before had {frame} draws and dispatches)");
    }
}

/// Lists handed to the card (`Engine::submit`): their order, while the frame is ordered.
pub(crate) fn submitted(lists: &[raw::CommandBuffer]) {
    if !ORDERING.load(Relaxed) {
        return;
    }
    let cbs = locked(&CBS);
    let Some(m) = cbs.as_ref() else { return };
    let mut o = locked(&ORDER);
    let mut unseen = 0;
    for cb in lists {
        match m.get(cb) {
            Some(&id) => {
                if !o.contains(&id) {
                    o.push(id);
                }
            }
            None => unseen += 1,
        }
    }
    // Lists recorded before the frame (a recording the game runs again): their place in the
    // order, said, since what they draw is not seen here.
    if unseen > 0 {
        let id = IDS.fetch_add(1, Relaxed) + 1;
        o.push(id);
        locked(&EVENTS).push((SEQ.fetch_add(1, Relaxed), id, format!("unseen\t{unseen} of the {} lists of this submission were begun before the frame (or run again) and had no draw, dispatch or barrier caught: what they hold is not in this dump", lists.len())));
    }
}

impl ListDump {
    /// A list begins recording (made or reset): numbered now while the frame is caught, so even
    /// a list with no draw, dispatch or barrier has its place in the order.
    pub(crate) fn begun(&mut self, cb: raw::CommandBuffer) {
        if armed() {
            self.id(cb);
        }
    }

    /// The recording's number, given at its first hook in the frame.
    fn id(&mut self, cb: raw::CommandBuffer) -> u64 {
        if self.id == 0 {
            self.id = IDS.fetch_add(1, Relaxed) + 1;
            if let Some(m) = locked(&CBS).as_mut() {
                m.insert(cb, self.id);
            }
        }
        self.id
    }

    fn event(&mut self, cb: raw::CommandBuffer, text: String) {
        let id = self.id(cb);
        let seq = SEQ.fetch_add(1, Relaxed);
        locked(&EVENTS).push((seq, id, text));
    }

    /// The joined calls said, if any.
    fn flush(&mut self, cb: raw::CommandBuffer) {
        if let Some((name, n)) = self.last.take() {
            self.event(cb, format!("calls\t{n}\t{name}"));
        }
    }
}

/// A short form of a pipeline's name for labels: "p<N>" from "game pipeline N: ...".
fn short(name: &str) -> String {
    name.strip_prefix("game pipeline ").and_then(|r| r.split(':').next()).map_or_else(|| if name.is_empty() { "-".into() } else { name.chars().take(24).collect() }, |n| format!("p{n}"))
}

fn res_label(r: &ID3D12Resource) -> String {
    let t = r.texture();
    let n = r.0.name();
    match t {
        Some(t) => {
            let d = t.desc();
            format!("{:?}#{} {}x{}x{} fmt {} levels {}{}", t.image(), r.number(), d.Width, d.Height, d.DepthOrArraySize, d.Format.0, d.MipLevels, if n.is_empty() { String::new() } else { format!(" \"{n}\"") })
        }
        None => format!("buffer#{}", r.number()),
    }
}

/// A call (draw or dispatch) with `pipeline`: joined with the calls before it of the same
/// pipeline; the targets of the scope are marked as written by it.
pub(crate) fn call(d: &mut ListDump, cb: raw::CommandBuffer, pipeline: &ID3D12PipelineState, what: &str) {
    let made = pipeline.made();
    let name = if made.summary.is_empty() { format!("{what} {}", pipeline.0.name()) } else { format!("{what} {} {{{}}}", pipeline.0.name(), made.summary) };
    let s = short(&pipeline.0.name());
    if std::mem::take(&mut d.barred) {
        d.recent.clear();
    }
    if !d.recent.split(',').any(|b| b == s) {
        if d.recent.split(',').count() >= 6 {
            d.recent.clear();
        }
        if !d.recent.is_empty() {
            d.recent.push(',');
        }
        d.recent.push_str(&s);
    }
    match &mut d.last {
        Some((n, k)) if *n == name => *k += 1,
        _ => {
            d.flush(cb);
            d.last = Some((name, 1));
        }
    }
    if what != "dispatch" {
        let s = short(&pipeline.0.name());
        for t in &mut d.dirty {
            if !t.by.split(',').any(|b| b == s) {
                if !t.by.is_empty() {
                    t.by.push(',');
                }
                t.by.push_str(&s);
            }
        }
    }
}

/// The record of a target view: its resource, level and layer.
fn target_of(slot: &crate::descriptors::Slot, depth: bool) -> Option<(ID3D12Resource, u32, u32)> {
    let r = crate::descriptors::resource(slot.resource())?;
    let (level, layer) = unsafe {
        if depth {
            match slot.desc::<D3D12_DEPTH_STENCIL_VIEW_DESC>() {
                None => (0, 0),
                Some(d) => match d.ViewDimension.0 {
                    1 => (d.Anonymous.Texture1D.MipSlice, 0),
                    2 => (d.Anonymous.Texture1DArray.MipSlice, d.Anonymous.Texture1DArray.FirstArraySlice),
                    3 => (d.Anonymous.Texture2D.MipSlice, 0),
                    4 => (d.Anonymous.Texture2DArray.MipSlice, d.Anonymous.Texture2DArray.FirstArraySlice),
                    6 => (0, d.Anonymous.Texture2DMSArray.FirstArraySlice),
                    _ => (0, 0),
                },
            }
        } else {
            match slot.desc::<D3D12_RENDER_TARGET_VIEW_DESC>() {
                None => (0, 0),
                Some(d) => match d.ViewDimension.0 {
                    2 => (d.Anonymous.Texture1D.MipSlice, 0),
                    3 => (d.Anonymous.Texture1DArray.MipSlice, d.Anonymous.Texture1DArray.FirstArraySlice),
                    4 => (d.Anonymous.Texture2D.MipSlice, 0),
                    5 => (d.Anonymous.Texture2DArray.MipSlice, d.Anonymous.Texture2DArray.FirstArraySlice),
                    7 => (0, d.Anonymous.Texture2DMSArray.FirstArraySlice),
                    8 => (d.Anonymous.Texture3D.MipSlice, d.Anonymous.Texture3D.FirstWSlice),
                    _ => (0, 0),
                },
            }
        }
    };
    Some((r, level, layer))
}

/// A rendering scope is about to begin with these targets (the one before is ended): the
/// targets written before that are not among them are snapshot, and these are marked.
pub(crate) fn scope(card: &vk::Card, cb: raw::CommandBuffer, d: &mut ListDump, targets: &[Option<crate::descriptors::Slot>], depth: Option<&crate::descriptors::Slot>, depth_read_only: bool) {
    d.flush(cb);
    let mut now: Vec<Target> = Vec::new();
    for s in targets.iter().flatten().filter(|s| s.resource() != 0) {
        if let Some((resource, level, layer)) = target_of(s, false) {
            now.push(Target { resource, level, layer, layout: raw::ImageLayout::COLOR_ATTACHMENT_OPTIMAL, by: String::new() });
        }
    }
    if let Some(s) = depth.filter(|s| s.resource() != 0) {
        if let Some((resource, level, layer)) = target_of(s, true) {
            now.push(Target { resource, level, layer, layout: if depth_read_only { raw::ImageLayout::GENERAL } else { raw::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL }, by: String::new() });
        }
    }
    let same = |a: &Target, b: &Target| a.resource.number() == b.resource.number() && a.level == b.level && a.layer == b.layer;
    let old = std::mem::take(&mut d.dirty);
    for t in old {
        if now.iter().any(|n| same(n, &t)) {
            d.dirty.push(t);
        } else {
            shoot(card, cb, d, &t, "scope-end");
        }
    }
    let text = now.iter().map(|t| format!("[{} level {} layer {}{}]", res_label(&t.resource), t.level, t.layer, if t.layout == raw::ImageLayout::GENERAL { " read-only" } else { "" })).collect::<Vec<_>>().join(" ");
    d.event(cb, format!("scope\t{text}"));
    for n in now {
        if !d.dirty.iter().any(|t| same(t, &n)) && n.layout != raw::ImageLayout::GENERAL {
            d.dirty.push(n);
        }
    }
}

/// The list closes: what its scopes wrote is snapshot.
pub(crate) fn close(card: &vk::Card, cb: raw::CommandBuffer, d: &mut ListDump) {
    d.flush(cb);
    for t in std::mem::take(&mut d.dirty) {
        shoot(card, cb, d, &t, "close");
    }
}

/// Whether a Direct3D barrier layout is one a texture is written in.
fn writes(layout: D3D12_BARRIER_LAYOUT) -> bool {
    matches!(layout, D3D12_BARRIER_LAYOUT_RENDER_TARGET | D3D12_BARRIER_LAYOUT_DEPTH_STENCIL_WRITE | D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS | D3D12_BARRIER_LAYOUT_COPY_DEST | D3D12_BARRIER_LAYOUT_DIRECT_QUEUE_UNORDERED_ACCESS | D3D12_BARRIER_LAYOUT_COMPUTE_QUEUE_UNORDERED_ACCESS | D3D12_BARRIER_LAYOUT_DIRECT_QUEUE_COPY_DEST | D3D12_BARRIER_LAYOUT_COMPUTE_QUEUE_COPY_DEST)
}
fn state_writes(s: D3D12_RESOURCE_STATES) -> bool {
    s.0 & (D3D12_RESOURCE_STATE_RENDER_TARGET.0 | D3D12_RESOURCE_STATE_DEPTH_WRITE.0 | D3D12_RESOURCE_STATE_UNORDERED_ACCESS.0 | D3D12_RESOURCE_STATE_COPY_DEST.0) != 0
}

/// A texture barrier (enhanced: layouts; legacy: states) recorded already: said, and its
/// texture snapshot when it leaves a layout it is written in. `to` is the Vulkan layout the
/// texture is in after it.
pub(crate) fn barrier(card: &vk::Card, cb: raw::CommandBuffer, d: &mut ListDump, resource: &ID3D12Resource, level: u32, layer: u32, before: i32, after: i32, legacy: bool, to: raw::ImageLayout) {
    d.flush(cb);
    d.barred = true;
    let leaving = if legacy { state_writes(D3D12_RESOURCE_STATES(before)) && before != after } else { writes(D3D12_BARRIER_LAYOUT(before)) && before != after };
    d.event(cb, format!("barrier\t{} {before} -> {after}\t{} level {level} layer {layer}", if legacy { "states" } else { "layouts" }, res_label(resource)));
    if !leaving {
        return;
    }
    let by = d.dirty.iter().position(|t| t.resource.number() == resource.number() && t.level == level && t.layer == layer).map(|i| d.dirty.remove(i).by).unwrap_or_default();
    let by = if by.is_empty() { d.recent.clone() } else { by };
    let t = Target { resource: resource.clone(), level, layer, layout: to, by };
    shoot(card, cb, d, &t, &format!("barrier {before}->{after}"));
}

/// Bytes of one texel of a Vulkan format as copied (a depth plane alone for depth formats).
fn texel_bytes(f: raw::Format) -> Option<u32> {
    use raw::Format as F;
    Some(match f {
        F::R8_UNORM | F::R8_SNORM | F::R8_UINT | F::R8_SINT | F::A8_UNORM_KHR | F::S8_UINT => 1,
        F::R8G8_UNORM | F::R8G8_SNORM | F::R8G8_UINT | F::R8G8_SINT | F::R16_SFLOAT | F::R16_UNORM | F::R16_SNORM | F::R16_UINT | F::R16_SINT | F::D16_UNORM | F::R5G6B5_UNORM_PACK16 | F::A1R5G5B5_UNORM_PACK16 | F::A4R4G4B4_UNORM_PACK16 => 2,
        F::R8G8B8A8_UNORM | F::R8G8B8A8_SRGB | F::R8G8B8A8_SNORM | F::R8G8B8A8_UINT | F::R8G8B8A8_SINT | F::B8G8R8A8_UNORM | F::B8G8R8A8_SRGB | F::R16G16_SFLOAT | F::R16G16_UNORM | F::R16G16_SNORM | F::R16G16_UINT | F::R16G16_SINT | F::R32_SFLOAT | F::R32_UINT | F::R32_SINT | F::D32_SFLOAT | F::D32_SFLOAT_S8_UINT | F::D24_UNORM_S8_UINT | F::X8_D24_UNORM_PACK32 | F::B10G11R11_UFLOAT_PACK32 | F::E5B9G9R9_UFLOAT_PACK32 | F::A2B10G10R10_UNORM_PACK32 | F::A2B10G10R10_UINT_PACK32 => 4,
        F::R16G16B16A16_SFLOAT | F::R16G16B16A16_UNORM | F::R16G16B16A16_SNORM | F::R16G16B16A16_UINT | F::R16G16B16A16_SINT | F::R32G32_SFLOAT | F::R32G32_UINT | F::R32G32_SINT => 8,
        F::R32G32B32_SFLOAT | F::R32G32B32_UINT | F::R32G32B32_SINT => 12,
        F::R32G32B32A32_SFLOAT | F::R32G32B32A32_UINT | F::R32G32B32A32_SINT => 16,
        _ => return None,
    })
}

/// A snapshot of `t` recorded on `cb`: every k-th row of its level and layer copied to a
/// buffer the processor reads. Left out (counted, said in events) when it cannot be.
fn shoot(card: &vk::Card, cb: raw::CommandBuffer, d: &mut ListDump, t: &Target, why: &str) {
    let label = format!("{why}\t{}\tlevel {} layer {}", res_label(&t.resource), t.level, t.layer);
    let r = (|| -> std::result::Result<Shot, String> {
        let tex = t.resource.texture().ok_or("not a texture")?;
        let desc = tex.desc();
        if desc.SampleDesc.Count > 1 {
            return Err("multisampled".into());
        }
        let (levels, layers) = tex.counts();
        if t.level >= levels {
            return Err("no such level".into());
        }
        let three = desc.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D;
        let e = tex.extent(t.level);
        let (layer, z) = if three { (0, e.depth / 2) } else { (t.layer.min(layers.saturating_sub(1)), 0) };
        let depth = tex.aspects().contains(raw::ImageAspectFlags::DEPTH);
        let format = tex.format();
        let texel = if depth { if format == raw::Format::D16_UNORM { 2 } else { 4 } } else { texel_bytes(format).ok_or_else(|| format!("format {format:?} not decoded"))? };
        let step = e.height.div_ceil(ROWS).max(1);
        let rows = e.height.div_ceil(step);
        let mut pitch = e.width as u64 * texel as u64;
        while pitch % 4 != 0 {
            pitch += texel as u64;
        }
        let size = pitch * rows as u64;
        if locked(&SHOTS).len() >= MOST || BYTES.fetch_add(size, Relaxed) + size > BUDGET {
            return Err("over the frame's budget".into());
        }
        let (buffer, base, mapped) = space(card, size)?;
        let aspect = if depth { raw::ImageAspectFlags::DEPTH } else { raw::ImageAspectFlags::COLOR };
        let range = raw::ImageSubresourceRange { aspect_mask: tex.aspects(), base_mip_level: t.level, level_count: 1, base_array_layer: layer, layer_count: 1 };
        let any = raw::AccessFlags::MEMORY_READ | raw::AccessFlags::MEMORY_WRITE;
        let into = raw::ImageMemoryBarrier::default().old_layout(t.layout).new_layout(raw::ImageLayout::GENERAL).src_access_mask(any).dst_access_mask(any).src_queue_family_index(raw::QUEUE_FAMILY_IGNORED).dst_queue_family_index(raw::QUEUE_FAMILY_IGNORED).image(tex.image()).subresource_range(range);
        let back = raw::ImageMemoryBarrier::default().old_layout(raw::ImageLayout::GENERAL).new_layout(t.layout).src_access_mask(any).dst_access_mask(any).src_queue_family_index(raw::QUEUE_FAMILY_IGNORED).dst_queue_family_index(raw::QUEUE_FAMILY_IGNORED).image(tex.image()).subresource_range(range);
        let regions: Vec<raw::BufferImageCopy> = (0..rows)
            .map(|i| raw::BufferImageCopy {
                buffer_offset: base + i as u64 * pitch,
                buffer_row_length: 0,
                buffer_image_height: 0,
                image_subresource: raw::ImageSubresourceLayers { aspect_mask: aspect, mip_level: t.level, base_array_layer: layer, layer_count: 1 },
                image_offset: raw::Offset3D { x: 0, y: (i * step) as i32, z: z as i32 },
                image_extent: raw::Extent3D { width: e.width, height: 1, depth: 1 },
            })
            .collect();
        let all = raw::PipelineStageFlags::ALL_COMMANDS;
        unsafe {
            card.device.cmd_pipeline_barrier(cb, all, all, raw::DependencyFlags::empty(), &[], &[], &[into]);
            card.device.cmd_copy_image_to_buffer(cb, tex.image(), raw::ImageLayout::GENERAL, buffer, &regions);
            card.device.cmd_pipeline_barrier(cb, all, all, raw::DependencyFlags::empty(), &[], &[], &[back]);
        }
        Ok(Shot { seq: 0, list: 0, label: label.clone(), by: t.by.clone(), name: t.resource.0.name(), size, mapped, format, dxgi: desc.Format.0, width: e.width, height: e.height, level: t.level, layer, step, rows, pitch, texel, depth })
    })();
    match r {
        Ok(mut s) => {
            s.list = d.id(cb);
            s.seq = SEQ.fetch_add(1, Relaxed);
            let seq = s.seq;
            locked(&SHOTS).push(s);
            d.event(cb, format!("snapshot\t{label}\tby {}\tshot seq {seq}", t.by));
        }
        Err(e) => {
            LEFT.fetch_add(1, Relaxed);
            d.event(cb, format!("snapshot-left-out\t{label}\t{e}"));
        }
    }
}

// ---- Reading back. ----

fn half(h: u16) -> f32 {
    let s = (h >> 15) & 1;
    let e = ((h >> 10) & 0x1f) as i32;
    let m = (h & 0x3ff) as f32;
    let v = match e {
        0 => m * (2f32).powi(-24),
        31 => {
            if m == 0.0 {
                f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => (1.0 + m / 1024.0) * (2f32).powi(e - 15),
    };
    if s == 1 { -v } else { v }
}

/// A small unsigned float of `mbits` mantissa bits and 5 exponent bits.
fn ufloat(bits: u32, mbits: u32) -> f32 {
    let e = (bits >> mbits) as i32;
    let m = (bits & ((1 << mbits) - 1)) as f32 / (1u32 << mbits) as f32;
    match e {
        0 => m * (2f32).powi(-14),
        31 => {
            if m == 0.0 {
                f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => (1.0 + m) * (2f32).powi(e - 15),
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// Normalised, shown as it is.
    Norm,
    Snorm,
    Float,
    Uint,
    Depth,
}

/// One texel's channels (at most 4), how many, and what they are.
fn decode(f: raw::Format, b: &[u8]) -> ([f32; 4], usize, Kind) {
    use raw::Format as F;
    let u8n = |i: usize| b[i] as f32 / 255.0;
    let s8n = |i: usize| (b[i] as i8 as f32 / 127.0).max(-1.0);
    let u16v = |i: usize| u16::from_le_bytes([b[2 * i], b[2 * i + 1]]);
    let u32v = |i: usize| u32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]);
    let f32v = |i: usize| f32::from_bits(u32v(i));
    let mut c = [0f32; 4];
    let (n, k) = match f {
        F::R8_UNORM | F::A8_UNORM_KHR => {
            c[0] = u8n(0);
            (1, Kind::Norm)
        }
        F::R8_SNORM => {
            c[0] = s8n(0);
            (1, Kind::Snorm)
        }
        F::R8_UINT | F::S8_UINT => {
            c[0] = b[0] as f32;
            (1, Kind::Uint)
        }
        F::R8G8_UNORM => {
            c[..2].copy_from_slice(&[u8n(0), u8n(1)]);
            (2, Kind::Norm)
        }
        F::R8G8_SNORM => {
            c[..2].copy_from_slice(&[s8n(0), s8n(1)]);
            (2, Kind::Snorm)
        }
        F::R8G8_UINT => {
            c[..2].copy_from_slice(&[b[0] as f32, b[1] as f32]);
            (2, Kind::Uint)
        }
        F::R8G8B8A8_UNORM | F::R8G8B8A8_SRGB => {
            c = [u8n(0), u8n(1), u8n(2), u8n(3)];
            (4, Kind::Norm)
        }
        F::B8G8R8A8_UNORM | F::B8G8R8A8_SRGB => {
            c = [u8n(2), u8n(1), u8n(0), u8n(3)];
            (4, Kind::Norm)
        }
        F::R8G8B8A8_SNORM => {
            c = [s8n(0), s8n(1), s8n(2), s8n(3)];
            (4, Kind::Snorm)
        }
        F::R8G8B8A8_UINT => {
            c = [b[0] as f32, b[1] as f32, b[2] as f32, b[3] as f32];
            (4, Kind::Uint)
        }
        F::R16_SFLOAT => {
            c[0] = half(u16v(0));
            (1, Kind::Float)
        }
        F::R16G16_SFLOAT => {
            c[..2].copy_from_slice(&[half(u16v(0)), half(u16v(1))]);
            (2, Kind::Float)
        }
        F::R16G16B16A16_SFLOAT => {
            c = [half(u16v(0)), half(u16v(1)), half(u16v(2)), half(u16v(3))];
            (4, Kind::Float)
        }
        F::R16_UNORM | F::D16_UNORM => {
            c[0] = u16v(0) as f32 / 65535.0;
            (1, if f == F::D16_UNORM { Kind::Depth } else { Kind::Norm })
        }
        F::R16G16_UNORM => {
            c[..2].copy_from_slice(&[u16v(0) as f32 / 65535.0, u16v(1) as f32 / 65535.0]);
            (2, Kind::Norm)
        }
        F::R16G16B16A16_UNORM => {
            c = [0, 1, 2, 3].map(|i| u16v(i) as f32 / 65535.0);
            (4, Kind::Norm)
        }
        F::R16_SNORM => {
            c[0] = (u16v(0) as i16 as f32 / 32767.0).max(-1.0);
            (1, Kind::Snorm)
        }
        F::R16G16_SNORM => {
            c[..2].copy_from_slice(&[(u16v(0) as i16 as f32 / 32767.0).max(-1.0), (u16v(1) as i16 as f32 / 32767.0).max(-1.0)]);
            (2, Kind::Snorm)
        }
        F::R16G16B16A16_SNORM => {
            c = [0, 1, 2, 3].map(|i| (u16v(i) as i16 as f32 / 32767.0).max(-1.0));
            (4, Kind::Snorm)
        }
        F::R16_UINT => {
            c[0] = u16v(0) as f32;
            (1, Kind::Uint)
        }
        F::R16G16_UINT => {
            c[..2].copy_from_slice(&[u16v(0) as f32, u16v(1) as f32]);
            (2, Kind::Uint)
        }
        F::R16G16B16A16_UINT => {
            c = [0, 1, 2, 3].map(|i| u16v(i) as f32);
            (4, Kind::Uint)
        }
        F::R32_SFLOAT => {
            c[0] = f32v(0);
            (1, Kind::Float)
        }
        F::D32_SFLOAT | F::D32_SFLOAT_S8_UINT => {
            c[0] = f32v(0);
            (1, Kind::Depth)
        }
        F::D24_UNORM_S8_UINT | F::X8_D24_UNORM_PACK32 => {
            c[0] = (u32v(0) & 0xff_ffff) as f32 / 16_777_215.0;
            (1, Kind::Depth)
        }
        F::R32G32_SFLOAT => {
            c[..2].copy_from_slice(&[f32v(0), f32v(1)]);
            (2, Kind::Float)
        }
        F::R32G32B32_SFLOAT => {
            c[..3].copy_from_slice(&[f32v(0), f32v(1), f32v(2)]);
            (3, Kind::Float)
        }
        F::R32G32B32A32_SFLOAT => {
            c = [f32v(0), f32v(1), f32v(2), f32v(3)];
            (4, Kind::Float)
        }
        F::R32_UINT | F::R32_SINT => {
            c[0] = if f == F::R32_SINT { u32v(0) as i32 as f32 } else { u32v(0) as f32 };
            (1, Kind::Uint)
        }
        F::R32G32_UINT | F::R32G32_SINT => {
            c[..2].copy_from_slice(&[u32v(0) as f32, u32v(1) as f32]);
            (2, Kind::Uint)
        }
        F::R32G32B32_UINT => {
            c[..3].copy_from_slice(&[u32v(0) as f32, u32v(1) as f32, u32v(2) as f32]);
            (3, Kind::Uint)
        }
        F::R32G32B32A32_UINT | F::R32G32B32A32_SINT => {
            c = [0, 1, 2, 3].map(|i| u32v(i) as f32);
            (4, Kind::Uint)
        }
        F::B10G11R11_UFLOAT_PACK32 => {
            let v = u32v(0);
            c[..3].copy_from_slice(&[ufloat(v & 0x7ff, 6), ufloat((v >> 11) & 0x7ff, 6), ufloat(v >> 22, 5)]);
            (3, Kind::Float)
        }
        F::E5B9G9R9_UFLOAT_PACK32 => {
            let v = u32v(0);
            let s = (2f32).powi((v >> 27) as i32 - 15 - 9);
            c[..3].copy_from_slice(&[(v & 0x1ff) as f32 * s, ((v >> 9) & 0x1ff) as f32 * s, ((v >> 18) & 0x1ff) as f32 * s]);
            (3, Kind::Float)
        }
        F::A2B10G10R10_UNORM_PACK32 => {
            let v = u32v(0);
            c = [(v & 0x3ff) as f32 / 1023.0, ((v >> 10) & 0x3ff) as f32 / 1023.0, ((v >> 20) & 0x3ff) as f32 / 1023.0, (v >> 30) as f32 / 3.0];
            (4, Kind::Norm)
        }
        F::A2B10G10R10_UINT_PACK32 => {
            let v = u32v(0);
            c = [(v & 0x3ff) as f32, ((v >> 10) & 0x3ff) as f32, ((v >> 20) & 0x3ff) as f32, (v >> 30) as f32];
            (4, Kind::Uint)
        }
        F::R5G6B5_UNORM_PACK16 => {
            let v = u16v(0) as u32;
            c[..3].copy_from_slice(&[(v >> 11) as f32 / 31.0, ((v >> 5) & 63) as f32 / 63.0, (v & 31) as f32 / 31.0]);
            (3, Kind::Norm)
        }
        _ => {
            c[0] = b[0] as f32 / 255.0;
            (1, Kind::Norm)
        }
    };
    (c, n, k)
}

/// Per channel: (min, max, sum, finite count, NaN count, infinite count, zero count).
#[derive(Clone, Copy)]
struct Stat {
    min: f64,
    max: f64,
    sum: f64,
    finite: u64,
    nan: u64,
    inf: u64,
    zero: u64,
}
impl Default for Stat {
    fn default() -> Self {
        Stat { min: f64::INFINITY, max: f64::NEG_INFINITY, sum: 0.0, finite: 0, nan: 0, inf: 0, zero: 0 }
    }
}

fn program_names() -> HashMap<String, String> {
    let mut m = HashMap::new();
    let Some(dir) = std::env::var_os("ONYX_ENGINE_CACHE") else { return m };
    let Ok(text) = std::fs::read_to_string(std::path::Path::new(&dir).join("shader").join("index.tsv")) else { return m };
    for line in text.lines().skip(2) {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() >= 5 && !f[4].is_empty() {
            m.insert(f[0].to_string(), f[4].to_string());
        }
    }
    m
}

/// A pipeline's name with its programs' names added: "game pipeline N: VS d, PS d" ->
/// "... [VS name, PS name]".
fn named(name: &str, names: &HashMap<String, String>) -> String {
    let progs: Vec<String> = name.split(|c: char| c == ',' || c == ':' || c == ' ').filter(|w| w.len() == 32).filter_map(|d| names.get(d).cloned()).collect();
    if progs.is_empty() { name.to_string() } else { format!("{name} [{}]", progs.join(", ")) }
}

fn write(dir: &std::path::Path) -> std::result::Result<(), String> {
    use std::io::Write;
    let e = crate::work::engine().map_err(|e| e.message())?;
    e.settle();
    let card = crate::card::shared()?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let names = program_names();
    let order: HashMap<u64, usize> = locked(&ORDER).iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let rank = |list: u64, seq: u64| (order.get(&list).copied().unwrap_or(usize::MAX), seq);
    let mut events = std::mem::take(&mut *locked(&EVENTS));
    events.sort_by_key(|(seq, list, _)| rank(*list, *seq));
    let mut shots = std::mem::take(&mut *locked(&SHOTS));
    shots.sort_by_key(|s| rank(s.list, s.seq));
    let number: HashMap<u64, usize> = shots.iter().enumerate().map(|(i, s)| (s.seq, i)).collect();
    let mut ev = std::fs::File::create(dir.join("events.tsv")).map_err(|e| e.to_string())?;
    writeln!(ev, "submission\tlist\tseq\tkind\tdetail").ok();
    for (seq, list, text) in &events {
        let sub = order.get(list).map_or("unsubmitted".to_string(), |i| i.to_string());
        let text = if text.starts_with("calls") { named(text, &names) } else { text.clone() };
        // A snapshot's line names its shot's own number ("shot seq N"): the file it went to.
        let shot = text.rsplit_once("shot seq ").and_then(|(_, n)| n.trim().parse::<u64>().ok()).unwrap_or(*seq);
        let text = match number.get(&shot) {
            Some(n) => format!("{text}\tfile {n:04}"),
            None => text,
        };
        writeln!(ev, "{sub}\t{list}\t{seq}\t{text}").ok();
    }
    let mut ix = std::fs::File::create(dir.join("index.tsv")).map_err(|e| e.to_string())?;
    writeln!(ix, "file\tsubmission\tlist\twhen\tresource\tsubresource\tby\tformat\tdxgi\twidth\theight\tran\tshown range\tper channel: min max mean nan inf zero").ok();
    for (i, s) in shots.iter().enumerate() {
        let bytes = unsafe { std::slice::from_raw_parts(s.mapped, s.size.min(s.pitch * s.rows as u64) as usize) };
        let ran = bytes.iter().any(|&b| b != 0xa5);
        std::fs::write(dir.join(format!("{i:04}.bin")), bytes).ok();
        let cols = s.width.min(COLUMNS);
        let mut stats = [Stat::default(); 4];
        let mut channels = 1;
        let mut kind = Kind::Norm;
        let mut px: Vec<[f32; 4]> = Vec::with_capacity((cols * s.rows) as usize);
        for y in 0..s.rows {
            for xi in 0..cols {
                let x = (xi as u64 * s.width as u64 / cols as u64) as u64;
                let at = (y as u64 * s.pitch + x * s.texel as u64) as usize;
                let (c, n, k) = decode(if s.depth && s.format == raw::Format::D32_SFLOAT_S8_UINT { raw::Format::D32_SFLOAT } else { s.format }, &bytes[at..at + s.texel as usize]);
                channels = n;
                kind = k;
                for ch in 0..n {
                    let v = c[ch];
                    let st = &mut stats[ch];
                    if v.is_nan() {
                        st.nan += 1;
                    } else if v.is_infinite() {
                        st.inf += 1;
                    } else {
                        st.finite += 1;
                        st.sum += v as f64;
                        st.min = st.min.min(v as f64);
                        st.max = st.max.max(v as f64);
                        if v == 0.0 {
                            st.zero += 1;
                        }
                    }
                }
                px.push(c);
            }
        }
        // The shown range: for floats, depth and integers, the 0.5th to 99.5th percentile of
        // the finite values of the first three channels.
        let (lo, hi) = match kind {
            Kind::Norm => (0.0, 1.0),
            Kind::Snorm => (-1.0, 1.0),
            _ => {
                let mut v: Vec<f32> = px.iter().flat_map(|c| c[..channels.min(3)].to_vec()).filter(|v| v.is_finite()).collect();
                if v.is_empty() {
                    (0.0, 1.0)
                } else {
                    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
                    let lo = v[v.len() / 200];
                    let hi = v[(v.len() - 1) - v.len() / 200];
                    if hi > lo { (lo, hi) } else { (lo, lo + 1e-6f32.max(lo.abs() * 1e-3)) }
                }
            }
        };
        let mut ppm = format!("P6\n{cols} {}\n255\n", s.rows).into_bytes();
        for c in &px {
            let rgb: [f32; 3] = match channels {
                1 => [c[0]; 3],
                2 => [c[0], c[1], 0.0],
                _ => [c[0], c[1], c[2]],
            };
            if rgb.iter().any(|v| v.is_nan()) {
                ppm.extend([255, 0, 255]);
            } else if rgb.iter().any(|v| v.is_infinite()) {
                ppm.extend([0, 255, 255]);
            } else {
                for v in rgb {
                    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
                    // Floats get a display curve so dark values show.
                    let t = if kind == Kind::Float { t.powf(1.0 / 2.2) } else { t };
                    ppm.push((t * 255.0 + 0.5) as u8);
                }
            }
        }
        std::fs::write(dir.join(format!("{i:04}.ppm")), ppm).ok();
        let st: Vec<String> = stats[..channels]
            .iter()
            .map(|st| if st.finite == 0 { format!("none-finite nan {} inf {}", st.nan, st.inf) } else { format!("{:.5} {:.5} {:.5} {} {} {}", st.min, st.max, st.sum / st.finite as f64, st.nan, st.inf, st.zero) })
            .collect();
        let sub = order.get(&s.list).map_or("unsubmitted".to_string(), |i| i.to_string());
        let mut fields = s.label.splitn(3, '\t');
        let (when, res, subres) = (fields.next().unwrap_or(""), fields.next().unwrap_or(""), fields.next().unwrap_or(""));
        let by = s.by.split(',').map(|b| b.to_string()).collect::<Vec<_>>().join(",");
        writeln!(ix, "{i:04}\t{sub}\t{}\t{when}\t{res}\t{subres}\t{by}\t{:?}{}\t{}\t{}\t{}\t{}\t{lo:.5}..{hi:.5}\t{}", s.list, s.format, if s.depth { " (depth)" } else { "" }, s.dxgi, s.width, s.height, if ran { "ran" } else { "NOT RUN" }, st.join(" | ")).ok();
        let _ = (&s.name, s.level, s.layer, s.step);
    }
    // ExecuteIndirect arguments.
    let mut args = std::mem::take(&mut *locked(&ARGS));
    args.sort_by_key(|a| rank(a.list, a.seq));
    let mut af = std::fs::File::create(dir.join("indirect.tsv")).map_err(|e| e.to_string())?;
    writeln!(af, "submission\tlist\tseq\tcall\tpipeline\tcount (of max)\tcalls made\twork (groups or vertices x instances)\tfirst records").ok();
    for a in &args {
        let words = |at: usize, n: usize| -> Vec<u32> { (0..n).map(|k| unsafe { (a.mapped.add(at + 4 * k) as *const u32).read_unaligned() }).collect() };
        let count = if a.counted { words(0, 1)[0] } else { a.max };
        let ran = (0..16 + (a.records as usize * a.stride as usize).max(4)).any(|i| unsafe { *a.mapped.add(i) } != 0xa5);
        let n = count.min(a.max).min(a.records) as usize;
        let per = (a.stride as usize / 4).max(1);
        let mut work = 0u64;
        let mut first = Vec::new();
        for k in 0..n {
            let w = words(16 + k * a.stride as usize, per.min(5));
            work += match a.kind {
                0 => w[0] as u64 * w.get(1).copied().unwrap_or(1) as u64,
                1 => w[0] as u64 * w.get(1).copied().unwrap_or(1) as u64,
                _ => w[0] as u64 * w.get(1).copied().unwrap_or(1) as u64 * w.get(2).copied().unwrap_or(1) as u64,
            };
            if k < 6 {
                first.push(format!("{w:?}"));
            }
        }
        let sub = order.get(&a.list).map_or("unsubmitted".to_string(), |i| i.to_string());
        let (call, p) = a.label.split_once('\t').unwrap_or((&a.label, ""));
        writeln!(af, "{sub}\t{}\t{}\t{call}\t{}\t{count} of {}{}\t{n}\t{work}\t{}", a.list, a.seq, named(p, &names), a.max, if ran { "" } else { " (NOT RUN)" }, first.join(" ")).ok();
    }
    free_chunks(&card);
    // Pipelines by short name, with their programs.
    let mut seen = std::collections::BTreeMap::new();
    for (_, _, t) in &events {
        if let Some(rest) = t.strip_prefix("calls\t") {
            if let Some((_, name)) = rest.split_once('\t') {
                let p = name.split_once(' ').map_or(name, |x| x.1);
                seen.entry(short(p)).or_insert_with(|| named(p, &names));
            }
        }
    }
    let mut pf = std::fs::File::create(dir.join("pipelines.tsv")).map_err(|e| e.to_string())?;
    for (k, v) in seen {
        writeln!(pf, "{k}\t{v}").ok();
    }
    eprintln!("facade: ONYX_PASS_DUMP: {} snapshots and {} events written to {}", shots.len(), events.len(), dir.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The decoders read each format's texel as its specification lays it out.
    #[test]
    fn texels_decode_by_their_formats() {
        use raw::Format as F;
        // Halves: 1.0, -2.0, infinity, NaN, the smallest subnormal.
        assert_eq!(half(0x3c00), 1.0);
        assert_eq!(half(0xc000), -2.0);
        assert!(half(0x7c00).is_infinite() && half(0x7e00).is_nan());
        assert_eq!(half(0x0001), 2f32.powi(-24));
        let (c, n, k) = decode(F::R16G16B16A16_SFLOAT, &[0x00, 0x3c, 0x00, 0xc0, 0x00, 0x00, 0x00, 0x38]);
        assert_eq!((c, n, k), ([1.0, -2.0, 0.0, 0.5], 4, Kind::Float));
        // B10G11R11: R and G of 6 mantissa bits, B of 5; 1.0 in each (exponent 15).
        let v: u32 = 15 << 6 | (15 << 6) << 11 | (15 << 5) << 22;
        assert_eq!(decode(F::B10G11R11_UFLOAT_PACK32, &v.to_le_bytes()).0, [1.0, 1.0, 1.0, 0.0]);
        // E5B9G9R9: exponent 16 with mantissas 256, 128, 0 -> 1.0, 0.5, 0.
        let v: u32 = 256 | 128 << 9 | 16 << 27;
        assert_eq!(decode(F::E5B9G9R9_UFLOAT_PACK32, &v.to_le_bytes()).0, [1.0, 0.5, 0.0, 0.0]);
        // BGRA swaps red and blue back; D24 takes the low 24 bits.
        assert_eq!(decode(F::B8G8R8A8_UNORM, &[0, 0, 255, 255]).0, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(decode(F::D24_UNORM_S8_UINT, &[0xff, 0xff, 0xff, 0x12]), ([1.0, 0.0, 0.0, 0.0], 1, Kind::Depth));
        // A2B10G10R10: red in the low bits.
        assert_eq!(decode(F::A2B10G10R10_UNORM_PACK32, &1023u32.to_le_bytes()).0, [1.0, 0.0, 0.0, 0.0]);
    }

    /// Bytes per copied texel: a depth plane alone for depth formats, unknown formats refused.
    #[test]
    fn texel_sizes() {
        use raw::Format as F;
        assert_eq!(texel_bytes(F::R32G32B32_SFLOAT), Some(12));
        assert_eq!(texel_bytes(F::D32_SFLOAT_S8_UINT), Some(4));
        assert_eq!(texel_bytes(F::BC1_RGBA_UNORM_BLOCK), None);
    }

    /// A pipeline's short label and its programs' names from the cache index.
    #[test]
    fn pipeline_names() {
        assert_eq!(short("game pipeline 1924: VS 7ef3, PS adea"), "p1924");
        let d = "7ef3295df7184d124b14f6724c8866bd";
        let names = HashMap::from([(d.to_string(), "MS_VS_TransformD".to_string())]);
        assert_eq!(named(&format!("draw game pipeline 1: VS {d}"), &names), format!("draw game pipeline 1: VS {d} [MS_VS_TransformD]"));
    }
}
