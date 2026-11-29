//! A store graphics record's packet and pipeline metadata (the two blobs slot 57's description
//! names), read into the whole Direct3D 12 pipeline state. // exe: X-648, X-709, X-713
//!
//! - **The layout is the console driver's**, read from the kit's driver with symbols. Nothing
//!   here is inferred from values:
//!   - its deserialize (`CGraphicsPipelineState::DeserializeInternal`) for where the packet's
//!     parts sit;
//!   - its packet-to-description function (`ReverseAPIDescsFromPsoContext_2004`) for the
//!     depth-stencil, rasterizer and blend fields;
//!   - the function its deserialize entry calls to rebuild a full
//!     D3D12_GRAPHICS_PIPELINE_STATE_DESC from a serialized pipeline, for the metadata blob:
//!     target and depth formats, topology type, sample description, the input layout, and the
//!     fields with which it overrides the packet's (logic operation, sample mask, multisample,
//!     line and conservative flags).
//!   X-713's offsets, found by grouping the game's records, agree with the packet layout in
//!   both families (depth, stencil, clip, mode and blend words).
//! - **The packet:** a 0x1c-byte header (word +4: the configuration, bit 0 tessellation, bit 1
//!   the geometry stage; byte +0xc: a count), the primary block (its size the u16 at +0x28), the
//!   secondary block (size the u16 at +0x2a). In the primary block, after 0x3c bytes and the
//!   configuration's own parts, sits the standard context: the register words.
//! - **The edition:** the driver takes a packet only with its own two edition words and
//!   rebuilds only from metadata of its own version ([`KIT_EDITION`]). Whether the game's blobs
//!   carry the same is for [`check`] to say; another edition is read by the same layout and
//!   tallied, and stands unproven until the fields compare equal.
//! - **The proof** is [`check`]: every record whose programs name exactly one recorded slot-86
//!   stream (X-717), field by field. A field counts as decoded for the game's records only when
//!   that reads zero.
//!
//! This file stands alone (no other module, no Direct3D types): the values are Direct3D 12's
//! numbers, written into the descriptions' byte layouts by the caller.

use std::collections::{BTreeMap, HashMap};

pub type Res<T> = Result<T, String>;

fn word(b: &[u8], o: usize) -> Option<u32> {
    b.get(o..o + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()))
}

fn bits(w: u32, lo: u32, n: u32) -> u32 {
    (w >> lo) & ((1 << n) - 1)
}

/// The configuration's bits (the header's word +4, its low two bits).
pub const TESSELLATION: u32 = 1;
pub const GEOMETRY: u32 = 2;

/// What the kit's driver accepts: the packet's words +8 and +0x10 without their low four
/// bits, and the metadata's version (its word +4).
pub const KIT_EDITION: [u32; 3] = [0x0010_0060, 0xb505_16a0, 0x1000];

/// A record's edition words, as [`KIT_EDITION`] orders them.
pub fn edition(packet: &[u8], metadata: &[u8]) -> Option<[u32; 3]> {
    Some([word(packet, 8)? & !0xf, word(packet, 0x10)? & !0xf, word(metadata, 4)?])
}

const HEADER: usize = 0x1c;
/// The standard context's bytes read here (to its conservative-rasterization word).
const CONTEXT_BYTES: usize = 0xcc;

/// Where a packet's parts sit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Layout {
    /// 0 to 3: [`TESSELLATION`] | [`GEOMETRY`]. X-713's "VS family" is 0, its "NGG family" 2.
    pub config: u32,
    /// The standard context (the register words).
    pub context: usize,
    /// The secondary block's three words of target data.
    pub targets: usize,
}

pub fn layout(packet: &[u8]) -> Res<Layout> {
    let short = || format!("packet: {} bytes end before its parts", packet.len());
    let config = word(packet, 4).ok_or_else(short)? & 3;
    let (primary, count) = (u16::from_le_bytes(packet.get(0x28..0x2a).ok_or_else(short)?.try_into().unwrap()) as usize, (packet[0xc] & 0x3f) as usize);
    // After the block's first 0x3c bytes: tessellation's part (0x18), the geometry stage's
    // (0x54), tessellation's context (0x10), then the standard context.
    let context = HEADER + 0x3c + if config & TESSELLATION != 0 { 0x18 + 0x10 } else { 0 } + if config & GEOMETRY != 0 { 0x54 } else { 0 };
    let targets = HEADER + primary + 4 * count + 0x38;
    if context + CONTEXT_BYTES > HEADER + primary || targets + 12 > packet.len() {
        return Err(format!("packet: {} bytes with a primary block of {primary} do not hold configuration {config}'s context and the target words", packet.len()));
    }
    Ok(Layout { config, context, targets })
}

/// One face's stencil test (D3D12_DEPTH_STENCILOP_DESC, Direct3D 12's numbers).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Face {
    pub fail: u32,
    pub depth_fail: u32,
    pub pass: u32,
    pub func: u32,
}

/// D3D12_DEPTH_STENCIL_DESC1's fields.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DepthStencil {
    pub depth_enable: bool,
    pub depth_write: bool,
    pub depth_func: u32,
    pub stencil_enable: bool,
    pub read_mask: u8,
    pub write_mask: u8,
    pub front: Face,
    pub back: Face,
    pub depth_bounds: bool,
}

/// D3D12_RASTERIZER_DESC's fields. The packet's context has no forced sample count (0 from
/// [`context`]; the metadata's in a [`Pipeline`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Raster {
    pub fill: u32,
    pub cull: u32,
    pub front_ccw: bool,
    pub depth_bias: i32,
    /// The clamp and the slope scale as their floats' bits.
    pub depth_bias_clamp: u32,
    pub slope_scaled_depth_bias: u32,
    pub depth_clip: bool,
    pub multisample: bool,
    pub antialiased_line: bool,
    pub forced_sample_count: u32,
    pub conservative: bool,
}

/// D3D12_RENDER_TARGET_BLEND_DESC. With blending off the factors are Direct3D's defaults (ONE,
/// ZERO, ADD: the register holds none); with the logic operation off it is NOOP.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target {
    pub enable: bool,
    pub logic_op_enable: bool,
    pub src: u32,
    pub dst: u32,
    pub op: u32,
    pub src_alpha: u32,
    pub dst_alpha: u32,
    pub op_alpha: u32,
    pub logic_op: u32,
    pub write_mask: u8,
}

/// A target as the hardware names it: its colour format, number type and component order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Surface {
    pub format: u32,
    pub number: u32,
    pub swap: u32,
}

/// What the packet alone says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Context {
    pub layout: Layout,
    pub depth_stencil: DepthStencil,
    pub raster: Raster,
    /// 0 off, 1 on, 2 on with the driver's second form (its dither bit clear).
    pub alpha_to_coverage: u32,
    pub targets: [Target; 8],
    pub sample_mask: u32,
    pub target_count: u32,
    pub surfaces: [Surface; 8],
    /// The target data's two sample counts, in the driver's order.
    pub samples: [u32; 2],
}

/// The driver's table: Direct3D 12's stencil operations 1..8 as register values (its own
/// further eight have no Direct3D 12 form).
const STENCIL_OPS: [u32; 8] = [0, 1, 3, 5, 6, 7, 8, 9];
/// The driver's table: D3D12_BLEND_OP 1..5 as register values.
const BLEND_OPS: [u32; 5] = [0, 1, 4, 2, 3];

fn from_table(table: &[u32], v: u32, what: &str) -> Res<u32> {
    table.iter().position(|&x| x == v).map(|i| i as u32 + 1).ok_or_else(|| format!("packet: {what} {v} has no Direct3D 12 form"))
}

/// A register blend factor as D3D12_BLEND: the register's value plus one, where Direct3D 12
/// has that number.
fn factor(v: u32) -> Res<u32> {
    match v + 1 {
        f @ (1..=11 | 14..=21) => Ok(f),
        _ => Err(format!("packet: blend factor {v} has no Direct3D 12 form")),
    }
}

/// The colour control's raster operation as D3D12_LOGIC_OP (the driver's switch; any other
/// value reads as COPY there, and here).
fn logic_op(rop3: u8) -> u32 {
    match rop3 {
        0x00 => 0,  // CLEAR
        0xff => 1,  // SET
        0x33 => 3,  // COPY_INVERTED
        0xaa => 4,  // NOOP
        0x55 => 5,  // INVERT
        0x88 => 6,  // AND
        0x77 => 7,  // NAND
        0xee => 8,  // OR
        0x11 => 9,  // NOR
        0x66 => 10, // XOR
        0x99 => 11, // EQUIV
        0x44 => 12, // AND_REVERSE
        0x22 => 13, // AND_INVERTED
        0xdd => 14, // OR_REVERSE
        0xbb => 15, // OR_INVERTED
        _ => 2,     // COPY
    }
}

fn depth_stencil(control: u32, ops: u32, front: u32, back: u32) -> Res<DepthStencil> {
    let op = |lo: u32| from_table(&STENCIL_OPS, bits(ops, lo, 4), "stencil operation");
    // Bits 30 and 31 are the console's colour-write options on depth fail and pass.
    if control >> 30 != 0 {
        return Err("packet: a colour-write option on the depth test's result: Direct3D 12 has none".into());
    }
    // The masks: bytes 1 (read) and 2 (write) of each face's word. The console can differ by face.
    if bits(front, 8, 16) != bits(back, 8, 16) && bits(control, 0, 1) == 1 {
        return Err(format!("packet: the stencil masks differ by face ({front:#010x}, {back:#010x}): Direct3D 12 has one pair"));
    }
    Ok(DepthStencil {
        stencil_enable: bits(control, 0, 1) == 1,
        depth_enable: bits(control, 1, 1) == 1,
        depth_write: bits(control, 2, 1) == 1,
        depth_bounds: bits(control, 3, 1) == 1,
        depth_func: bits(control, 4, 3) + 1,
        read_mask: bits(front, 8, 8) as u8,
        write_mask: bits(front, 16, 8) as u8,
        front: Face { fail: op(0)?, pass: op(4)?, depth_fail: op(8)?, func: bits(control, 8, 3) + 1 },
        back: Face { fail: op(12)?, pass: op(16)?, depth_fail: op(20)?, func: bits(control, 20, 3) + 1 },
    })
}

/// `bias`: the context's three floats' bits (clamp, scale, offset); `line`: its line-mode
/// word; `conservative`: its conservative-rasterization word.
fn raster(clip: u32, mode: u32, bias: [u32; 3], line: u32, conservative: u32) -> Res<Raster> {
    let cull = match bits(mode, 0, 2) {
        0 => 1, // NONE
        1 => 2, // FRONT
        2 => 3, // BACK
        _ => return Err("packet: both faces culled: Direct3D 12 has no such cull mode".into()),
    };
    // The back face's polygon type: 1 lines, 2 triangles.
    let fill = match bits(mode, 8, 3) + 1 {
        f @ (2 | 3) => f, // WIREFRAME, SOLID
        f => return Err(format!("packet: polygon type {} has no Direct3D 12 fill mode", f - 1)),
    };
    // The offset is the bias as a float (truncated, as the driver's conversion does); the
    // scale is sixteen times Direct3D's slope scale.
    let offset = f32::from_bits(bias[2]);
    let depth_bias = if offset >= -2147483648.0 && offset < 2147483648.0 { offset as i32 } else { i32::MIN };
    Ok(Raster {
        fill,
        cull,
        front_ccw: bits(mode, 2, 1) == 0,
        depth_bias,
        depth_bias_clamp: bias[0],
        slope_scaled_depth_bias: (f32::from_bits(bias[1]) * 0.0625).to_bits(),
        depth_clip: bits(clip, 26, 1) == 0,
        multisample: line == 0xb,
        antialiased_line: line == 0x10,
        forced_sample_count: 0,
        conservative: conservative & 1 == 1,
    })
}

fn target(w: u32, rop3: u8, write_mask: u8) -> Res<Target> {
    let mut t = Target { enable: bits(w, 30, 1) == 1, logic_op_enable: bits(w, 31, 1) == 0, src: 2, dst: 1, op: 1, src_alpha: 2, dst_alpha: 1, op_alpha: 1, logic_op: 4, write_mask };
    if t.logic_op_enable {
        t.logic_op = logic_op(rop3);
    }
    if t.enable {
        (t.src, t.dst, t.src_alpha, t.dst_alpha) = (factor(bits(w, 0, 5))?, factor(bits(w, 8, 5))?, factor(bits(w, 16, 5))?, factor(bits(w, 24, 5))?);
        (t.op, t.op_alpha) = (from_table(&BLEND_OPS, bits(w, 5, 3), "blend function")?, from_table(&BLEND_OPS, bits(w, 21, 3), "blend function")?);
    }
    Ok(t)
}

/// A packet as state. Refused (never approximated): a packet too short for its parts, and any
/// register value Direct3D 12 cannot say.
pub fn context(packet: &[u8]) -> Res<Context> {
    let l = layout(packet)?;
    // In range by `layout`.
    let c = |o: usize| word(packet, l.context + o).unwrap();
    let rop3 = packet[l.context + 0x26];
    let mut targets = [target(0x8000_0000, 0xcc, 0)?; 8];
    for (i, t) in targets.iter_mut().enumerate() {
        *t = target(c(0x78 + 4 * i), rop3, bits(c(0x74), 4 * i as u32, 4) as u8)?;
    }
    let coverage = c(0x70);
    let t = |k: usize| word(packet, l.targets + 4 * k).unwrap();
    let surface = |i: u32| Surface {
        format: if i < 4 { bits(t(1), 8 + 5 * i, 5) } else { bits(t(2), 5 * (i - 4), 5) },
        number: bits(t(0), 3 * i, 3),
        swap: if i < 4 { bits(t(0), 24 + 2 * i, 2) } else { bits(t(1), 2 * (i - 4), 2) },
    };
    Ok(Context {
        layout: l,
        depth_stencil: depth_stencil(c(0x60), c(0x64), c(0x68), c(0x6c))?,
        raster: raster(c(0x44), c(0x48), [c(0x54), c(0x58), c(0x5c)], c(0x4c), c(0xc8))?,
        alpha_to_coverage: if coverage & 1 == 0 { 0 } else if coverage & 0x10000 != 0 { 1 } else { 2 },
        targets,
        sample_mask: c(0x98),
        target_count: t(1) >> 28,
        surfaces: std::array::from_fn(|i| surface(i as u32)),
        samples: [1 << bits(t(2), 20, 3), 1 << bits(t(2), 23, 3)],
    })
}

// ---- the pipeline metadata ----

/// An input element: its semantic name and D3D12_INPUT_ELEMENT_DESC's other six fields
/// (semantic index, format, slot, byte offset, slot class, step rate).
pub type Element = (String, [u32; 6]);

/// What the metadata blob says, as the driver's rebuild reads it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Metadata {
    /// DXGI formats, one byte each in the blob.
    pub target_formats: [u32; 8],
    pub depth_format: u32,
    pub target_count: u32,
    /// D3D12_PIPELINE_STATE_FLAGS.
    pub flags: u32,
    pub sample_mask: u32,
    /// D3D12_PRIMITIVE_TOPOLOGY_TYPE and D3D12_INDEX_BUFFER_STRIP_CUT_VALUE.
    pub topology_type: u32,
    pub strip_cut: u32,
    pub sample_count: u32,
    pub sample_quality: u32,
    pub forced_sample_count: u32,
    pub independent_blend: bool,
    pub multisample: bool,
    pub antialiased_line: bool,
    pub conservative: bool,
    pub logic_op_enable: [bool; 8],
    pub logic_op: [u32; 8],
    pub layout: Vec<Element>,
}

/// The metadata blob. Its fixed part ends at +0x40; then the stream-output section (its size
/// the word at +0x3c, rounded up to four; its first word the entry count), the input element
/// count, and the elements: {name length, name, six words}.
pub fn metadata(m: &[u8]) -> Res<Metadata> {
    let short = |what: &str| format!("metadata: {} bytes end before {what}", m.len());
    if m.len() < 0x44 {
        return Err(short("the fixed part"));
    }
    let w = |o: usize| word(m, o).unwrap();
    if w(0x40) != 0 {
        return Err(format!("metadata: {} stream-output entries: slot 86's stream carries none", w(0x40)));
    }
    let mut at = 0x40 + (w(0x3c) as usize + 3 & !3);
    let count = word(m, at).ok_or_else(|| short("the input element count"))? as usize;
    at += 4;
    let mut layout = Vec::new();
    for i in 0..count {
        let n = word(m, at).ok_or_else(|| short("an input element"))? as usize;
        let (name, rest) = (m.get(at + 4..at + 4 + n), m.get(at + 4 + n..at + 4 + n + 24));
        let (Some(name), Some(rest)) = (name, rest) else { return Err(short(&format!("input element {i}"))) };
        // The driver hands the name on as a C string.
        let name = &name[..name.iter().position(|&b| b == 0).unwrap_or(n)];
        layout.push((String::from_utf8_lossy(name).into_owned(), std::array::from_fn(|k| word(rest, 4 * k).unwrap())));
        at += 4 + n + 24;
    }
    let quality = match m[0x29] & 0xf {
        0xf => 0xffff_ffff, // the standard pattern
        0xe => 0xffff_fffe, // the centre pattern
        q => q as u32,
    };
    Ok(Metadata {
        target_formats: std::array::from_fn(|i| m[0x10 + i] as u32),
        depth_format: m[0x24] as u32,
        target_count: (m[0x25] & 0xf) as u32,
        flags: w(0x18),
        sample_mask: w(0x1c),
        topology_type: (m[0x26] & 0x3f) as u32,
        strip_cut: (m[0x27] & 3) as u32,
        sample_count: (m[0x28] & 0xf) as u32,
        sample_quality: quality,
        forced_sample_count: (m[0x2a] & 0xf) as u32,
        independent_blend: m[0x2c] & 1 != 0,
        multisample: m[0x2c] & 2 != 0,
        antialiased_line: m[0x2c] & 4 != 0,
        conservative: m[0x2c] & 8 != 0,
        logic_op_enable: std::array::from_fn(|i| m[0x2b] >> i & 1 != 0),
        logic_op: std::array::from_fn(|i| m[0x2d + i] as u32),
        layout,
    })
}

/// A record's whole state: the packet's, with what the driver's rebuild takes from the
/// metadata instead (each target's logic operation, the sample mask, the rasterizer's
/// multisample, line and conservative flags and forced sample count) and what only the
/// metadata holds.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pipeline {
    pub config: u32,
    pub depth_stencil: DepthStencil,
    pub raster: Raster,
    pub alpha_to_coverage: u32,
    pub independent_blend: bool,
    pub targets: [Target; 8],
    pub sample_mask: u32,
    pub sample_count: u32,
    pub sample_quality: u32,
    pub topology_type: u32,
    pub strip_cut: u32,
    pub target_count: u32,
    pub target_formats: [u32; 8],
    pub depth_format: u32,
    pub flags: u32,
    pub layout: Vec<Element>,
    pub surfaces: [Surface; 8],
    /// Where the packet and the metadata say one thing twice and differ, by name.
    pub disagreements: Vec<&'static str>,
}

pub fn pipeline(packet: &[u8], meta: &[u8]) -> Res<Pipeline> {
    let (c, m) = (context(packet)?, metadata(meta)?);
    let used = m.target_count.min(8) as usize;
    let mut disagreements = Vec::new();
    for (name, differs) in [
        ("target count", c.target_count != m.target_count),
        ("sample mask", c.sample_mask != m.sample_mask),
        ("sample count", c.samples[0] != m.sample_count),
        ("multisample", c.raster.multisample != m.multisample),
        ("antialiased line", c.raster.antialiased_line != m.antialiased_line),
        ("conservative", c.raster.conservative != m.conservative),
        ("logic operation enable", (0..used).any(|i| c.targets[i].logic_op_enable != m.logic_op_enable[i])),
        ("logic operation", (0..used).any(|i| m.logic_op_enable[i] && c.targets[i].logic_op_enable && c.targets[i].logic_op != m.logic_op[i])),
    ] {
        if differs {
            disagreements.push(name);
        }
    }
    let mut targets = c.targets;
    for (i, t) in targets.iter_mut().enumerate() {
        (t.logic_op_enable, t.logic_op) = (m.logic_op_enable[i], m.logic_op[i]);
    }
    Ok(Pipeline {
        config: c.layout.config,
        depth_stencil: c.depth_stencil,
        raster: Raster { multisample: m.multisample, antialiased_line: m.antialiased_line, conservative: m.conservative, forced_sample_count: m.forced_sample_count, ..c.raster },
        alpha_to_coverage: c.alpha_to_coverage,
        independent_blend: m.independent_blend,
        targets,
        sample_mask: m.sample_mask,
        sample_count: m.sample_count,
        sample_quality: m.sample_quality,
        topology_type: m.topology_type,
        strip_cut: m.strip_cut,
        target_count: m.target_count,
        target_formats: m.target_formats,
        depth_format: m.depth_format,
        flags: m.flags,
        layout: m.layout,
        surfaces: c.surfaces,
        disagreements,
    })
}

// ---- the pipeline as slot 86's stream ----

/// The stream's pointer fields, for the caller to fill: the root signature, each stage's
/// {pointer, length} by the container's kind, the input elements. // exe: X-160
pub const STREAM_ROOT: usize = 0x08;
pub const STREAM_ELEMENTS: usize = 0x268;

/// Where a container of this kind (the DXIL chunk's: "vs", "ps", "ds", "hs", "gs") has its
/// {pointer, length} in the stream. A mesh or amplification program is refused: the game gives
/// those other subobject types (X-717), which this stream does not write.
pub fn stage_field(kind: &str) -> Res<usize> {
    Ok(match kind {
        "vs" => 0x18,
        "ps" => 0x30,
        "ds" => 0x48,
        "hs" => 0x60,
        "gs" => 0x78,
        k => return Err(format!("record: a program of kind {k} has no place in the stream written here")),
    })
}

/// The pipeline as the 0x2b0-byte stream the game hands slot 86 (X-160: its subobject types at
/// their fixed places), every pointer null and the input element count set. Padding is zero.
pub fn stream(p: &Pipeline) -> Vec<u8> {
    let mut s = vec![0u8; STREAM_BYTES];
    let mut put = |o: usize, v: u32| s[o..o + 4].copy_from_slice(&v.to_le_bytes());
    for (at, ty) in [(0x00, 0), (0x10, 1), (0x28, 2), (0x40, 3), (0x58, 4), (0x70, 5), (0x88, 8), (0x1d8, 9), (0x1e0, 10), (0x210, 0x15), (0x250, 0x11), (0x260, 0x0c), (0x278, 0x0e), (0x280, 0x0f), (0x2a8, 0x10)] {
        put(at, ty);
    }
    put(STREAM_BLEND, (p.alpha_to_coverage != 0) as u32);
    put(STREAM_BLEND + 4, p.independent_blend as u32);
    for (i, t) in p.targets.iter().enumerate() {
        for (k, v) in [t.enable as u32, t.logic_op_enable as u32, t.src, t.dst, t.op, t.src_alpha, t.dst_alpha, t.op_alpha, t.logic_op, t.write_mask as u32].into_iter().enumerate() {
            put(STREAM_BLEND + 8 + 40 * i + 4 * k, v);
        }
        put(STREAM_FORMATS + 4 * i, p.target_formats[i]);
    }
    put(STREAM_SAMPLE_MASK, p.sample_mask);
    let r = &p.raster;
    for (k, v) in [r.fill, r.cull, r.front_ccw as u32, r.depth_bias as u32, r.depth_bias_clamp, r.slope_scaled_depth_bias, r.depth_clip as u32, r.multisample as u32, r.antialiased_line as u32, r.forced_sample_count, r.conservative as u32].into_iter().enumerate() {
        put(STREAM_RASTER + 4 * k, v);
    }
    let (d, at) = (&p.depth_stencil, STREAM_DEPTH_STENCIL);
    for (o, v) in [(0, d.depth_enable as u32), (4, d.depth_write as u32), (8, d.depth_func), (12, d.stencil_enable as u32), (16, d.read_mask as u32 | (d.write_mask as u32) << 8), (52, d.depth_bounds as u32)] {
        put(at + o, v);
    }
    for (f, o) in [(d.front, at + 20), (d.back, at + 36)] {
        for (k, v) in [f.fail, f.depth_fail, f.pass, f.func].into_iter().enumerate() {
            put(o + 4 * k, v);
        }
    }
    put(STREAM_SAMPLE, p.sample_count);
    put(STREAM_SAMPLE + 4, p.sample_quality);
    put(STREAM_ELEMENTS + 8, p.layout.len() as u32);
    put(STREAM_TOPOLOGY, p.topology_type);
    put(STREAM_TARGET_COUNT, p.target_count);
    put(STREAM_DEPTH_FORMAT, p.depth_format);
    s
}

// ---- the check against recorded slot-86 streams ----

/// The descriptions' places in the game's slot-86 stream. // exe: X-717
pub const STREAM_BLEND: usize = 0x8c;
pub const STREAM_SAMPLE_MASK: usize = 0x1dc;
pub const STREAM_RASTER: usize = 0x1e4;
pub const STREAM_DEPTH_STENCIL: usize = 0x214;
pub const STREAM_SAMPLE: usize = 0x254;
pub const STREAM_TOPOLOGY: usize = 0x27c;
pub const STREAM_FORMATS: usize = 0x284;
pub const STREAM_TARGET_COUNT: usize = 0x2a4;
pub const STREAM_DEPTH_FORMAT: usize = 0x2ac;
pub const STREAM_BYTES: usize = 0x2b0;

/// The fields that differ from a recorded stream and its input layout, by name. A field whose
/// value cannot act (a face's test with stencil off, a depth function with depth off, the
/// factors of a target with blending off, anything of a target past the count) is named with
/// "(inert)": equal pictures, unequal bytes, so unequal keys.
pub fn differences(p: &Pipeline, stream: &[u8], layout: &[Element]) -> Res<Vec<String>> {
    if stream.len() < STREAM_BYTES {
        return Err(format!("stream: {} bytes, not the slot-86 stream's {STREAM_BYTES:#x}", stream.len()));
    }
    let u = |o: usize| u32::from_le_bytes(stream[o..o + 4].try_into().unwrap());
    let mut out = Vec::new();
    let mut cmp = |name: &str, ours: u32, theirs: u32, live: bool| {
        if ours != theirs {
            out.push(format!("{name}{}", if live { "" } else { " (inert)" }));
        }
    };
    let (d, at) = (&p.depth_stencil, STREAM_DEPTH_STENCIL);
    cmp("depth.enable", d.depth_enable as u32, u(at), true);
    cmp("depth.write", d.depth_write as u32, u(at + 4), d.depth_enable);
    cmp("depth.func", d.depth_func, u(at + 8), d.depth_enable);
    cmp("stencil.enable", d.stencil_enable as u32, u(at + 12), true);
    cmp("stencil.read_mask", d.read_mask as u32, stream[at + 16] as u32, d.stencil_enable);
    cmp("stencil.write_mask", d.write_mask as u32, stream[at + 17] as u32, d.stencil_enable);
    for (name, f, o) in [("stencil.front", d.front, at + 20), ("stencil.back", d.back, at + 36)] {
        for (part, v, k) in [("fail", f.fail, 0), ("depth_fail", f.depth_fail, 4), ("pass", f.pass, 8), ("func", f.func, 12)] {
            cmp(&format!("{name}.{part}"), v, u(o + k), d.stencil_enable);
        }
    }
    cmp("depth.bounds", d.depth_bounds as u32, u(at + 52), true);
    let (r, at) = (&p.raster, STREAM_RASTER);
    for (name, ours, o) in [
        ("raster.fill", r.fill, 0),
        ("raster.cull", r.cull, 4),
        ("raster.front_ccw", r.front_ccw as u32, 8),
        ("raster.depth_bias", r.depth_bias as u32, 12),
        ("raster.depth_bias_clamp", r.depth_bias_clamp, 16),
        ("raster.slope_scaled_depth_bias", r.slope_scaled_depth_bias, 20),
        ("raster.depth_clip", r.depth_clip as u32, 24),
        ("raster.multisample", r.multisample as u32, 28),
        ("raster.antialiased_line", r.antialiased_line as u32, 32),
        ("raster.forced_sample_count", r.forced_sample_count, 36),
        ("raster.conservative", r.conservative as u32, 40),
    ] {
        cmp(name, ours, u(at + o), true);
    }
    cmp("blend.alpha_to_coverage", (p.alpha_to_coverage != 0) as u32, (u(STREAM_BLEND) != 0) as u32, true);
    cmp("blend.independent", p.independent_blend as u32, (u(STREAM_BLEND + 4) != 0) as u32, true);
    cmp("sample_mask", p.sample_mask, u(STREAM_SAMPLE_MASK), true);
    cmp("sample.count", p.sample_count, u(STREAM_SAMPLE), true);
    cmp("sample.quality", p.sample_quality, u(STREAM_SAMPLE + 4), true);
    cmp("topology_type", p.topology_type, u(STREAM_TOPOLOGY), true);
    cmp("target_count", p.target_count, u(STREAM_TARGET_COUNT), true);
    cmp("depth_format", p.depth_format, u(STREAM_DEPTH_FORMAT), true);
    // Without independent blending Direct3D 12 reads target 0's description for every target.
    let independent = u(STREAM_BLEND + 4) != 0;
    for (i, t) in p.targets.iter().enumerate() {
        let used = (i as u32) < p.target_count;
        cmp(&format!("target_format[{i}]"), p.target_formats[i], u(STREAM_FORMATS + 4 * i), used);
        let o = STREAM_BLEND + 8 + 40 * if independent { i } else { 0 };
        let name = if independent || i == 0 { format!("blend[{i}]") } else { format!("blend[{i}] against target 0") };
        cmp(&format!("{name}.enable"), t.enable as u32, u(o), used);
        for (part, v, k) in [("src", t.src, 8), ("dst", t.dst, 12), ("op", t.op, 16), ("src_alpha", t.src_alpha, 20), ("dst_alpha", t.dst_alpha, 24), ("op_alpha", t.op_alpha, 28)] {
            cmp(&format!("{name}.{part}"), v, u(o + k), used && t.enable);
        }
        cmp(&format!("{name}.logic_op_enable"), t.logic_op_enable as u32, u(o + 4), used);
        cmp(&format!("{name}.logic_op"), t.logic_op, u(o + 32), used && t.logic_op_enable);
        cmp(&format!("{name}.write_mask"), t.write_mask as u32, stream[o + 36] as u32, used);
    }
    if p.layout.len() != layout.len() {
        out.push("input_layout.count".into());
    } else {
        for (i, (ours, theirs)) in p.layout.iter().zip(layout).enumerate() {
            if ours.0 != theirs.0 {
                out.push(format!("input_layout[{i}].name"));
            }
            for (k, part) in ["index", "format", "slot", "offset", "class", "step"].into_iter().enumerate() {
                if ours.1[k] != theirs.1[k] {
                    out.push(format!("input_layout[{i}].{part}"));
                }
            }
        }
    }
    for d in &p.disagreements {
        out.push(format!("packet against metadata: {d}"));
    }
    Ok(out)
}

/// A store graphics record as the check needs it: its id (K0), its two blobs, and each filled
/// stage's layout hash (the join to a container's HASH, X-328).
pub struct Record<'a> {
    pub id: u64,
    pub packet: &'a [u8],
    pub metadata: &'a [u8],
    pub stages: Vec<String>,
}

/// A recorded slot-86 description: each stage's container hash, the stream with its pointers
/// zeroed, and the input layout.
pub struct Description {
    pub stages: Vec<String>,
    pub stream: Vec<u8>,
    pub layout: Vec<Element>,
}

fn set(stages: &[String]) -> Vec<String> {
    let mut v = stages.to_vec();
    v.sort();
    v.dedup();
    v
}

/// The stream bytes [`differences`] reads.
const READ: [std::ops::Range<usize>; 8] = [
    STREAM_BLEND..STREAM_BLEND + 0x148,
    STREAM_SAMPLE_MASK..STREAM_SAMPLE_MASK + 4,
    STREAM_RASTER..STREAM_RASTER + 0x2c,
    STREAM_DEPTH_STENCIL..STREAM_DEPTH_STENCIL + 0x38,
    STREAM_SAMPLE..STREAM_SAMPLE + 8,
    STREAM_TOPOLOGY..STREAM_TOPOLOGY + 4,
    STREAM_FORMATS..STREAM_TARGET_COUNT + 4,
    STREAM_DEPTH_FORMAT..STREAM_DEPTH_FORMAT + 4,
];

/// The pairs the proof stands on: a record that alone in the store names its set of programs,
/// with the one state every description of that set agrees on (the stream bytes the check
/// reads, and the input layout). A set with two records, or with two recorded states, says
/// nothing and is left out.
pub fn single<'r, 'd>(records: &'r [Record], descriptions: &'d [Description]) -> Vec<(&'r Record<'r>, &'d Description)> {
    let mut by_set: HashMap<Vec<String>, Vec<&Description>> = HashMap::new();
    for d in descriptions.iter().filter(|d| d.stream.len() >= STREAM_BYTES) {
        by_set.entry(set(&d.stages)).or_default().push(d);
    }
    let mut owners: HashMap<Vec<String>, usize> = HashMap::new();
    for r in records {
        *owners.entry(set(&r.stages)).or_default() += 1;
    }
    records
        .iter()
        .filter_map(|r| {
            let k = set(&r.stages);
            let ds = by_set.get(&k).filter(|_| owners[&k] == 1 && !k.is_empty())?;
            ds.iter().all(|d| d.layout == ds[0].layout && READ.iter().all(|s| d.stream[s.clone()] == ds[0].stream[s.clone()])).then(|| (r, ds[0]))
        })
        .collect()
}

/// What [`check`] found.
#[derive(Default, Debug)]
pub struct Report {
    /// Records paired with one known state.
    pub pairs: usize,
    /// Of those: every field equal to the recorded one.
    pub equal: usize,
    /// Of those: equal but for inert fields.
    pub equal_but_inert: usize,
    /// Refused records, by reason.
    pub refused: BTreeMap<String, usize>,
    /// Differing fields, each with its count and the first record id showing it.
    pub fields: BTreeMap<String, (usize, u64)>,
    /// Paired records by configuration, and by edition words (`None`: a blob too short for them).
    pub configs: BTreeMap<u32, usize>,
    pub editions: BTreeMap<Option<[u32; 3]>, usize>,
    /// Paired packets whose two blocks do not end at the packet's end.
    pub loose_ends: usize,
}

/// The proof run: every single-state pair decoded and compared.
pub fn check(records: &[Record], descriptions: &[Description]) -> Report {
    let mut rep = Report::default();
    for (r, d) in single(records, descriptions) {
        rep.pairs += 1;
        *rep.editions.entry(edition(r.packet, r.metadata)).or_default() += 1;
        if let Ok(l) = layout(r.packet) {
            *rep.configs.entry(l.config).or_default() += 1;
            let blocks = |o: usize| u16::from_le_bytes(r.packet[o..o + 2].try_into().unwrap()) as usize;
            rep.loose_ends += (HEADER + blocks(0x28) + blocks(0x2a) != r.packet.len()) as usize;
        }
        let diffs = match pipeline(r.packet, r.metadata).and_then(|p| differences(&p, &d.stream, &d.layout)) {
            Ok(v) => v,
            Err(e) => {
                *rep.refused.entry(e).or_default() += 1;
                continue;
            }
        };
        if diffs.is_empty() {
            rep.equal += 1;
        } else if diffs.iter().all(|f| f.ends_with("(inert)")) {
            rep.equal_but_inert += 1;
        }
        for f in diffs {
            let e = rep.fields.entry(f).or_insert((0, r.id));
            e.0 += 1;
        }
    }
    rep
}

/// The result as text for the hand-back: counts first.
pub fn report_text(rep: &Report) -> String {
    use std::fmt::Write;
    let mut t = format!("packet check: {} records paired with one known state; {} equal in every field, {} more equal but for inert fields, {} refused\n", rep.pairs, rep.equal, rep.equal_but_inert, rep.refused.values().sum::<usize>());
    writeln!(t, "  editions (packet word +8, word +0x10, metadata version; the kit driver's: {:#x}, {:#x}, {:#x}):", KIT_EDITION[0], KIT_EDITION[1], KIT_EDITION[2]).unwrap();
    for (e, n) in &rep.editions {
        match e {
            Some(e) => writeln!(t, "    {:#x}, {:#x}, {:#x} x{n}{}", e[0], e[1], e[2], if *e == KIT_EDITION { "" } else { " (NOT the kit driver's: this layout is unproven for it)" }).unwrap(),
            None => writeln!(t, "    a blob too short for its edition words x{n}").unwrap(),
        }
    }
    let configs: Vec<String> = rep.configs.iter().map(|(c, n)| format!("{c} x{n}")).collect();
    writeln!(t, "  configurations (1 tessellation, 2 geometry stage): {}; packets whose two blocks do not end at the packet's end: {}", configs.join(", "), rep.loose_ends).unwrap();
    for (why, n) in &rep.refused {
        writeln!(t, "  refused x{n}: {why}").unwrap();
    }
    for (f, (n, id)) in &rep.fields {
        writeln!(t, "  differs x{n}: {f} (first record {id:016x})").unwrap();
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(p: &mut [u8], o: usize, v: u32) {
        p[o..o + 4].copy_from_slice(&v.to_le_bytes());
    }

    /// A packet of a configuration with every state word at rest (depth off, no cull, blending
    /// off, one target written in full), its secondary block opening with `count` words.
    fn packet(config: u32, count: u8) -> Vec<u8> {
        let context = HEADER + 0x3c + if config & 1 != 0 { 0x28 } else { 0 } + if config & 2 != 0 { 0x54 } else { 0 };
        let primary = context - HEADER + 0xf0;
        let mut p = vec![0u8; HEADER + primary + 4 * count as usize + 0x38 + 12];
        put(&mut p, 4, 4 | config);
        put(&mut p, 8, KIT_EDITION[0] | 3);
        p[0xc] = count;
        put(&mut p, 0x10, KIT_EDITION[1] | 5);
        p[0x28..0x2a].copy_from_slice(&(primary as u16).to_le_bytes());
        p[0x2a..0x2c].copy_from_slice(&(4 * count as u16 + 0x38 + 12).to_le_bytes());
        put(&mut p, context + 0x44, 0x0008_0000);
        put(&mut p, context + 0x48, 0x0020_1a40);
        put(&mut p, context + 0x60, 0x0070_07f0);
        put(&mut p, context + 0x68, 0x0100_ff00);
        put(&mut p, context + 0x6c, 0x0100_ff00);
        put(&mut p, context + 0x74, 0xf);
        for i in 0..8 {
            put(&mut p, context + 0x78 + 4 * i, 0x8000_0000);
        }
        put(&mut p, context + 0x98, 0xffff_ffff);
        p[context + 0x26] = 0xcc;
        let t = p.len() - 12;
        put(&mut p, t + 4, 1 << 28 | 0x0a << 8);
        p
    }
    fn ctx(p: &[u8]) -> usize {
        layout(p).unwrap().context
    }

    /// Metadata to go with [`packet`]: one R8G8B8A8_UNORM target, D32_FLOAT, triangles, one
    /// sample, no logic operation, independent blending, and `elements` after a stream-output
    /// section of `so` bytes.
    fn meta(so: u32, elements: &[(&str, [u32; 6])]) -> Vec<u8> {
        let mut m = vec![0u8; 0x40 + (so as usize + 3 & !3)];
        put(&mut m, 4, KIT_EDITION[2]);
        m[0x10] = 28;
        put(&mut m, 0x1c, 0xffff_ffff);
        (m[0x24], m[0x25], m[0x26], m[0x28], m[0x2c]) = (40, 1, 3, 1, 1);
        m[0x2d..0x35].fill(4);
        put(&mut m, 0x3c, so);
        m.extend((elements.len() as u32).to_le_bytes());
        for (name, f) in elements {
            // A terminated name, as the driver expects, with a byte of padding in its length.
            m.extend((name.len() as u32 + 2).to_le_bytes());
            m.extend(name.bytes().chain([0, 0x55]));
            m.extend(f.iter().flat_map(|v| v.to_le_bytes()));
        }
        m
    }
    const SO: u32 = 12;
    fn elements() -> [(&'static str, [u32; 6]); 2] {
        [("POSITION", [0, 6, 0, 0, 0, 0]), ("TEXCOORD", [1, 16, 0, 12, 0, 0])]
    }

    /// The parts sit where the driver's deserialize puts them; X-713's offsets of both families
    /// (depth control at +0xb8 and +0x10c, blend at +0xd0 and +0x124, clip and mode at +0x9c,
    /// +0xa0 and +0xf0, +0xf4) are those of configurations 0 and 2.
    #[test]
    fn the_context_sits_after_the_configurations_own_parts() {
        for (config, context) in [(0, 0x58), (1, 0x80), (2, 0xac), (3, 0xd4)] {
            let p = packet(config, 3);
            let l = layout(&p).unwrap();
            assert_eq!((l.config, l.context, l.targets), (config, context, p.len() - 12));
        }
        assert_eq!((0x58 + 0x60, 0xac + 0x60, 0x58 + 0x78, 0xac + 0x78), (0xb8, 0x10c, 0xd0, 0x124));
        assert_eq!((0x58 + 0x44, 0xac + 0x44, 0x58 + 0x48, 0xac + 0x48), (0x9c, 0xf0, 0xa0, 0xf4));
        // Too short for the header, for the target words, for the context.
        let p = packet(2, 1);
        assert!(layout(&p[..0x20]).is_err());
        assert!(layout(&p[..p.len() - 1]).is_err());
        let mut q = p.clone();
        q[0x28..0x2a].copy_from_slice(&0x100u16.to_le_bytes());
        assert!(layout(&q).unwrap_err().contains("do not hold"));
        // The edition words lose their low four bits.
        assert_eq!(edition(&p, &meta(SO, &[])), Some(KIT_EDITION));
        assert_eq!(edition(&p[..0x10], &meta(SO, &[])), None);
    }

    /// The register values X-713 lists from the game's records, each as the state its note names.
    #[test]
    fn the_ledgers_values_read_as_the_states_it_names() {
        let keep_always = Face { fail: 1, depth_fail: 1, pass: 1, func: 8 };
        // Depth off.
        let d = depth_stencil(0x0070_07f0, 0, 0x0100_ff00, 0x0100_ff00).unwrap();
        assert_eq!((d.depth_enable, d.depth_write, d.stencil_enable, d.front, d.back), (false, false, false, keep_always, keep_always));
        assert_eq!((d.read_mask, d.write_mask), (0xff, 0));
        // Depth on, GREATER_EQUAL (reverse Z), no write.
        let d = depth_stencil(0x0070_07e2, 0, 0x0100_ff00, 0x0100_ff00).unwrap();
        assert_eq!((d.depth_enable, d.depth_write, d.depth_func, d.stencil_enable), (true, false, 7, false));
        // Depth on, write, stencil on; pass = INCR on both faces, then pass = REPLACE.
        let d = depth_stencil(0x0070_07e7, 0x0008_0080, 0x01ff_ff00, 0x01ff_ff00).unwrap();
        assert_eq!((d.depth_enable, d.depth_write, d.stencil_enable, d.write_mask), (true, true, true, 0xff));
        assert_eq!((d.front, d.back), (Face { pass: 7, ..keep_always }, Face { pass: 7, ..keep_always }));
        let d = depth_stencil(0x0070_07e7, 0x0003_0030, 0x01ff_ff00, 0x01ff_ff00).unwrap();
        assert_eq!((d.front.pass, d.back.pass), (3, 3));
        // Stencil EQUAL front and back, depth off.
        let d = depth_stencil(0x0020_02f1, 0, 0x0100_ff00, 0x0100_ff00).unwrap();
        assert_eq!((d.stencil_enable, d.depth_enable, d.front.func, d.back.func), (true, false, 3, 3));
        // Rasterizer: no cull, cull back; depth clip on, off; the bias floats 0.003 and 29.0
        // are the clamp and sixteen times the slope scale.
        let r = raster(0x0008_0000, 0x0020_1a40, [0, 0, 0], 0, 0).unwrap();
        assert_eq!((r.fill, r.cull, r.front_ccw, r.depth_clip, r.depth_bias, r.slope_scaled_depth_bias), (3, 1, true, true, 0, 0));
        let r = raster(0x0c08_0000, 0x0020_1a42, [0x3b44_9ba6, 0x41e8_0000, 0], 0, 0).unwrap();
        assert_eq!((r.cull, r.depth_clip, r.depth_bias_clamp, f32::from_bits(r.slope_scaled_depth_bias)), (3, false, 0x3b44_9ba6, 1.8125));
        // Blend: off; SRC_ALPHA / INV_SRC_ALPHA with alpha ONE / INV_SRC_ALPHA; and the rest.
        let f = |w: u32| {
            let t = target(w, 0xcc, 0xf).unwrap();
            (t.enable, t.logic_op_enable, [t.src, t.dst, t.op, t.src_alpha, t.dst_alpha, t.op_alpha])
        };
        assert_eq!(f(0x8000_0000), (false, false, [2, 1, 1, 2, 1, 1]));
        assert_eq!(f(0xe501_0504), (true, false, [5, 6, 1, 2, 6, 1]));
        assert_eq!(f(0xe501_0508), (true, false, [9, 6, 1, 2, 6, 1]));
        assert_eq!(f(0xe100_0104), (true, false, [5, 2, 1, 1, 2, 1]));
        // Dual source: ONE / SRC1_COLOR, alpha ONE / SRC1_ALPHA.
        assert_eq!(f(0xf101_0f01), (true, false, [2, 16, 1, 2, 18, 1]));
    }

    #[test]
    fn rasterizer_fields_follow_the_drivers_reverse() {
        // The back face's polygon type gives the fill mode: lines are wireframe.
        assert_eq!(raster(0, 0x0020_1a40 & !0x700 | 1 << 8, [0; 3], 0, 0).unwrap().fill, 2);
        assert!(raster(0, 0x0020_1a40 & !0x700, [0; 3], 0, 0).unwrap_err().contains("polygon type"));
        assert!(raster(0, 0x0020_1a43, [0; 3], 0, 0).unwrap_err().contains("both faces"));
        assert_eq!(raster(0, 0x0020_1a41, [0; 3], 0, 0).unwrap().cull, 2);
        // Clockwise front; only the near bit says depth clip.
        assert!(!raster(0, 0x0020_1a44, [0; 3], 0, 0).unwrap().front_ccw);
        assert!(raster(0x0800_0000, 0x0020_1a40, [0; 3], 0, 0).unwrap().depth_clip);
        // The offset float truncates to the bias; a float no integer holds reads as the
        // processor's conversion does.
        assert_eq!(raster(0, 0x0020_1a40, [0, 0, (-100.75f32).to_bits()], 0, 0).unwrap().depth_bias, -100);
        assert_eq!(raster(0, 0x0020_1a40, [0, 0, f32::NAN.to_bits()], 0, 0).unwrap().depth_bias, i32::MIN);
        assert_eq!(raster(0, 0x0020_1a40, [0, 0, 3e9f32.to_bits()], 0, 0).unwrap().depth_bias, i32::MIN);
        // The line-mode word and the conservative word.
        let r = |line, cons| raster(0, 0x0020_1a40, [0; 3], line, cons).unwrap();
        assert_eq!((r(0xb, 0).multisample, r(0xb, 0).antialiased_line), (true, false));
        assert_eq!((r(0x10, 0).multisample, r(0x10, 0).antialiased_line), (false, true));
        assert_eq!((r(0, 1).conservative, r(0, 2).conservative), (true, false));
    }

    #[test]
    fn blend_logic_and_masks_follow_the_drivers_reverse() {
        // Alpha comes from the alpha fields whatever the separate bit says; the function table.
        let t = target(0x4024_0028, 0xcc, 0x7).unwrap();
        assert_eq!((t.src, t.dst, t.op, t.src_alpha, t.dst_alpha, t.op_alpha, t.write_mask), (9, 1, 2, 5, 1, 2, 7));
        assert_eq!(target(0xc000_0080, 0xcc, 0).unwrap().op, 3); // register 4: reverse subtract
        assert_eq!((target(0xc000_0040, 0xcc, 0).unwrap().op, target(0xc000_0060, 0xcc, 0).unwrap().op), (4, 5));
        assert!(target(0xc000_00a0, 0xcc, 0).unwrap_err().contains("blend function"));
        // Factors are the register's value plus one where Direct3D 12 has the number.
        assert_eq!(target(0xd413_0e0d, 0xcc, 0).map(|t| (t.src, t.dst, t.src_alpha, t.dst_alpha)).unwrap(), (14, 15, 20, 21));
        assert!(target(0xc000_000b, 0xcc, 0).unwrap_err().contains("blend factor"));
        assert!(target(0xc000_0015, 0xcc, 0).unwrap_err().contains("blend factor"));
        // The logic operation is on when the word's top bit is clear, named by the raster operation.
        let l = |rop| target(0, rop, 0).map(|t| (t.logic_op_enable, t.logic_op)).unwrap();
        assert_eq!([l(0x00), l(0xff), l(0xcc), l(0x66), l(0xaa), l(0x12)], [(true, 0), (true, 1), (true, 2), (true, 10), (true, 4), (true, 2)]);
        assert_eq!(target(0x8000_0000, 0x66, 0).map(|t| (t.logic_op_enable, t.logic_op)).unwrap(), (false, 4));
    }

    #[test]
    fn a_whole_packet_is_read_at_its_configurations_places() {
        for config in 0..4 {
            let mut p = packet(config, 2);
            let c = ctx(&p);
            put(&mut p, c + 0x60, 0x0070_07e7);
            put(&mut p, c + 0x64, 0x0008_0080);
            put(&mut p, c + 0x48, 0x0020_1a42);
            put(&mut p, c + 0x44, 0x0c08_0000);
            put(&mut p, c + 0x5c, 4.0f32.to_bits());
            put(&mut p, c + 0x70, 0x0001_0001);
            put(&mut p, c + 0x74, 0x0000_3f0f);
            put(&mut p, c + 0x78 + 8, 0xe501_0504);
            put(&mut p, c + 0xc8, 1);
            let t = p.len() - 12;
            // Three targets: formats 0x0a, 0x04, 0x1f; number types 0, 6, 1; orders 1, 0, 2;
            // target 4's fields in the next words; sample counts 4 and 2.
            put(&mut p, t, 6 << 3 | 1 << 6 | 5 << 12 | 1 << 24 | 2 << 28);
            put(&mut p, t + 4, 3 << 28 | 0x0a << 8 | 0x04 << 13 | 0x1f << 18 | 3);
            put(&mut p, t + 8, 0x11 | 2 << 20 | 1 << 23);
            let s = context(&p).unwrap();
            assert_eq!(s.layout.config, config);
            assert_eq!((s.depth_stencil.depth_write, s.depth_stencil.front.pass, s.raster.cull, s.raster.depth_clip, s.raster.depth_bias, s.raster.conservative), (true, 7, 3, false, 4, true));
            assert_eq!((s.alpha_to_coverage, s.sample_mask, s.target_count, s.samples), (1, 0xffff_ffff, 3, [4, 2]));
            assert!(!s.targets[0].enable && s.targets[2].enable && !s.targets[3].enable);
            assert_eq!([s.targets[0].write_mask, s.targets[1].write_mask, s.targets[2].write_mask, s.targets[3].write_mask], [0xf, 0, 0xf, 3]);
            assert_eq!(s.surfaces[..3], [Surface { format: 0x0a, number: 0, swap: 1 }, Surface { format: 4, number: 6, swap: 0 }, Surface { format: 0x1f, number: 1, swap: 2 }]);
            assert_eq!(s.surfaces[4], Surface { format: 0x11, number: 5, swap: 3 });
        }
        // Alpha to coverage's second form.
        let mut p = packet(0, 0);
        let c = ctx(&p);
        put(&mut p, c + 0x70, 1);
        assert_eq!(context(&p).unwrap().alpha_to_coverage, 2);
    }

    #[test]
    fn what_direct3d_cannot_say_is_refused() {
        let base = packet(0, 0);
        let c = ctx(&base);
        assert!(context(&base).is_ok());
        let bad = |o: usize, v: u32| {
            let mut p = base.clone();
            put(&mut p, c + o, v);
            context(&p).unwrap_err()
        };
        assert!(bad(0x48, 0x0020_1a43).contains("both faces"));
        assert!(bad(0x64, 0x0000_00a0).contains("stencil operation")); // the console's AND
        assert!(bad(0x64, 0x0020_0000).contains("stencil operation")); // its ONES, on the back face
        assert!(bad(0x60, 0x4070_07f0).contains("colour-write option"));
        assert!(bad(0x78, 0xc000_000b).contains("blend factor"));
        assert!(bad(0x78 + 28, 0xc000_00a0).contains("blend function"));
        // Masks that differ by face matter only with stencil on.
        let mut p = base.clone();
        put(&mut p, c + 0x6c, 0x01ff_ff00);
        assert!(context(&p).is_ok());
        put(&mut p, c + 0x60, 0x0070_07f1);
        assert!(context(&p).unwrap_err().contains("differ by face"));
    }

    /// Every metadata field at the place the driver's rebuild reads it.
    #[test]
    fn the_metadata_is_read_as_the_drivers_rebuild_reads_it() {
        let mut m = meta(SO, &elements());
        m[0x10..0x18].copy_from_slice(&[28, 10, 24, 0, 0, 0, 0, 87]);
        put(&mut m, 0x18, 0x0000_0004);
        put(&mut m, 0x1c, 0x0000_00ff);
        (m[0x24], m[0x25], m[0x26], m[0x27]) = (45, 0xf3, 0xc2, 0xfe);
        (m[0x28], m[0x29], m[0x2a], m[0x2b], m[0x2c]) = (0xf4, 0xff, 0xf8, 0b0000_0101, 0b1111_1010);
        m[0x2d..0x35].copy_from_slice(&[10, 4, 6, 4, 4, 4, 4, 15]);
        let d = metadata(&m).unwrap();
        assert_eq!((d.target_formats, d.depth_format, d.target_count), ([28, 10, 24, 0, 0, 0, 0, 87], 45, 3));
        assert_eq!((d.flags, d.sample_mask, d.topology_type, d.strip_cut), (4, 0xff, 2, 2));
        assert_eq!((d.sample_count, d.sample_quality, d.forced_sample_count), (4, 0xffff_ffff, 8));
        assert_eq!((d.independent_blend, d.multisample, d.antialiased_line, d.conservative), (false, true, false, true));
        assert_eq!((d.logic_op_enable, d.logic_op), ([true, false, true, false, false, false, false, false], [10, 4, 6, 4, 4, 4, 4, 15]));
        // The elements, their names cut at the terminator, the six words in Direct3D's order.
        assert_eq!(d.layout, [("POSITION".to_string(), [0, 6, 0, 0, 0, 0]), ("TEXCOORD".to_string(), [1, 16, 0, 12, 0, 0])]);
        // The quality's other forms.
        m[0x29] = 0x0e;
        assert_eq!(metadata(&m).unwrap().sample_quality, 0xffff_fffe);
        m[0x29] = 0x03;
        assert_eq!(metadata(&m).unwrap().sample_quality, 3);
        // The stream-output section's size is rounded up to four before the element count.
        assert_eq!(metadata(&meta(13, &elements())).unwrap().layout.len(), 2);
        assert_eq!(metadata(&meta(SO, &[])).unwrap().layout.len(), 0);
        // Refused: stream-output entries, and a blob cut anywhere.
        let mut so = m.clone();
        put(&mut so, 0x40, 1);
        assert!(metadata(&so).unwrap_err().contains("stream-output entries"));
        assert!(metadata(&m[..0x43]).unwrap_err().contains("the fixed part"));
        assert!(metadata(&m[..0x4e]).unwrap_err().contains("element count"));
        assert!(metadata(&m[..m.len() - 1]).unwrap_err().contains("input element 1"));
        assert!(metadata(&m[..0x52]).unwrap_err().contains("input element"));
    }

    /// The metadata's fields replace the packet's as in the driver's rebuild, and a pair of
    /// blobs that say one thing two ways is named.
    #[test]
    fn a_pipeline_is_the_packet_with_the_metadatas_fields_over_it() {
        let (p, mut m) = (packet(2, 1), meta(SO, &elements()));
        let whole = pipeline(&p, &m).unwrap();
        assert_eq!(whole.disagreements, Vec::<&str>::new());
        assert_eq!((whole.config, whole.target_count, whole.target_formats[0], whole.depth_format, whole.topology_type, whole.sample_count), (2, 1, 28, 40, 3, 1));
        assert_eq!((whole.independent_blend, whole.layout.len(), whole.raster.cull), (true, 2, 1));
        // The metadata's logic operation, flags and forced sample count stand in the result.
        (m[0x2a], m[0x2b], m[0x2c], m[0x2d]) = (4, 1, 1 | 2 | 8, 10);
        m[0x25] = 2;
        put(&mut m, 0x1c, 0xf);
        let whole = pipeline(&p, &m).unwrap();
        assert_eq!((whole.targets[0].logic_op_enable, whole.targets[0].logic_op, whole.targets[1].logic_op_enable), (true, 10, false));
        assert_eq!((whole.raster.multisample, whole.raster.conservative, whole.raster.forced_sample_count, whole.sample_mask, whole.target_count), (true, true, 4, 0xf, 2));
        assert_eq!(whole.disagreements, ["target count", "sample mask", "multisample", "conservative", "logic operation enable"]);
        // The same said in the packet too: no disagreement left.
        let (mut q, c) = (p.clone(), ctx(&p));
        put(&mut q, c + 0x78, 0);
        q[c + 0x26] = 0x66;
        put(&mut q, c + 0x4c, 0xb);
        put(&mut q, c + 0xc8, 1);
        put(&mut q, c + 0x98, 0xf);
        let t = q.len() - 12;
        put(&mut q, t + 4, 2 << 28 | 0x0a << 8);
        assert_eq!(pipeline(&q, &m).unwrap().disagreements, Vec::<&str>::new());
        q[c + 0x26] = 0x88;
        assert_eq!(pipeline(&q, &m).unwrap().disagreements, ["logic operation"]);
        // Either blob refused refuses the pipeline.
        assert!(pipeline(&p[..0x40], &m).is_err() && pipeline(&p, &m[..0x20]).is_err());
    }

    #[test]
    fn a_pipeline_is_equal_to_its_own_stream_and_differences_are_named() {
        let mut p = packet(2, 4);
        let c = ctx(&p);
        put(&mut p, c + 0x60, 0x0070_07e2);
        put(&mut p, c + 0x78, 0xe501_0504);
        put(&mut p, c + 0x58, 29.0f32.to_bits());
        let st = pipeline(&p, &meta(SO, &elements())).unwrap();
        let (mut s, mut l) = (stream(&st), st.layout.clone());
        assert_eq!(differences(&st, &s, &l).unwrap(), Vec::<String>::new());
        put(&mut s, STREAM_RASTER + 4, 3);
        put(&mut s, STREAM_RASTER + 20, 2.0f32.to_bits());
        put(&mut s, STREAM_BLEND + 8 + 8, 2);
        put(&mut s, STREAM_BLEND + 8 + 36, 7);
        put(&mut s, STREAM_BLEND + 8 + 40 + 12, 9); // target 1 is past the count: inert
        put(&mut s, STREAM_DEPTH_STENCIL + 20, 2); // stencil is off: the face's operation is inert
        put(&mut s, STREAM_TOPOLOGY, 2);
        put(&mut s, STREAM_DEPTH_FORMAT, 45);
        put(&mut s, STREAM_FORMATS, 29);
        put(&mut s, STREAM_FORMATS + 4, 29);
        l[1].0 = "COLOR".into();
        l[1].1[3] = 16;
        assert_eq!(
            differences(&st, &s, &l).unwrap(),
            ["stencil.front.fail (inert)", "raster.cull", "raster.slope_scaled_depth_bias", "topology_type", "depth_format", "target_format[0]", "blend[0].src", "blend[0].write_mask", "target_format[1] (inert)", "blend[1].dst (inert)", "input_layout[1].name", "input_layout[1].offset"]
        );
        assert_eq!(differences(&st, &stream(&st), &l[..1]).unwrap(), ["input_layout.count"]);
        // A shared blend: every register target is held against target 0's description.
        put(&mut s, STREAM_BLEND + 4, 0);
        let d = differences(&st, &s, &l).unwrap();
        assert!(d.contains(&"blend.independent".to_string()) && d.contains(&"blend[1] against target 0.enable (inert)".to_string()), "{d:?}");
        assert!(differences(&st, &s[..0x200], &l).is_err());
        // The blobs' own disagreements come last.
        let mut m = meta(SO, &elements());
        put(&mut m, 0x1c, 1);
        let st = pipeline(&p, &m).unwrap();
        assert_eq!(differences(&st, &stream(&st), &st.layout).unwrap(), ["packet against metadata: sample mask"]);
    }

    /// The stream is slot 86's: the game's subobject types at X-160's places, every field where
    /// the check reads it, pointers null, padding zero.
    #[test]
    fn the_stream_carries_the_types_and_every_field_at_x160s_places() {
        let mut p = packet(0, 1);
        let c = ctx(&p);
        put(&mut p, c + 0x60, 0x0070_07e7);
        put(&mut p, c + 0x64, 0x0008_0080);
        put(&mut p, c + 0x68, 0x01ee_dd00);
        put(&mut p, c + 0x6c, 0x01ee_dd00);
        put(&mut p, c + 0x78, 0xe501_0504);
        put(&mut p, c + 0x5c, 7.0f32.to_bits());
        let st = pipeline(&p, &meta(SO, &elements())).unwrap();
        let s = stream(&st);
        assert_eq!(s.len(), STREAM_BYTES);
        assert_eq!(differences(&st, &s, &st.layout).unwrap(), Vec::<String>::new());
        let u = |o: usize| u32::from_le_bytes(s[o..o + 4].try_into().unwrap());
        assert_eq!([u(0), u(0x10), u(0x28), u(0x40), u(0x58), u(0x70), u(0x88)], [0, 1, 2, 3, 4, 5, 8]);
        assert_eq!([u(0x1d8), u(0x1e0), u(0x210), u(0x250), u(0x260), u(0x278), u(0x280), u(0x2a8)], [9, 10, 0x15, 0x11, 0x0c, 0x0e, 0x0f, 0x10]);
        // The stencil masks are two bytes, then padding; the bias an integer; the count of elements.
        assert_eq!((s[STREAM_DEPTH_STENCIL + 16], s[STREAM_DEPTH_STENCIL + 17], &s[STREAM_DEPTH_STENCIL + 18..STREAM_DEPTH_STENCIL + 20]), (0xdd, 0xee, &[0u8, 0][..]));
        assert_eq!((u(STREAM_RASTER + 12), u(STREAM_ELEMENTS + 8), u(STREAM_BLEND + 8 + 36)), (7, 2, 0xf));
        // Every pointer field is null: the root, the five stages, the elements.
        for o in [STREAM_ROOT, 0x18, 0x20, 0x30, 0x38, 0x48, 0x50, 0x60, 0x68, 0x78, 0x80, STREAM_ELEMENTS] {
            assert_eq!(s[o..o + 8], [0u8; 8], "{o:#x}");
        }
        assert_eq!([stage_field("vs"), stage_field("ps"), stage_field("ds"), stage_field("hs"), stage_field("gs")].map(|r| r.unwrap()), [0x18, 0x30, 0x48, 0x60, 0x78]);
        assert!(stage_field("ms").is_err() && stage_field("as").is_err() && stage_field("cs").is_err());
    }

    fn rec<'a>(id: u64, packet: &'a [u8], metadata: &'a [u8], stages: &[&str]) -> Record<'a> {
        Record { id, packet, metadata, stages: stages.iter().map(|s| s.to_string()).collect() }
    }
    fn desc(stages: &[&str], stream: Vec<u8>, layout: &[Element]) -> Description {
        Description { stages: stages.iter().map(|s| s.to_string()).collect(), stream, layout: layout.to_vec() }
    }

    #[test]
    fn only_a_record_alone_on_its_programs_with_one_recorded_state_is_a_pair() {
        let (a, m) = (packet(0, 1), meta(SO, &elements()));
        let mut b = a.clone();
        put(&mut b, ctx(&a) + 0x48, 0x0020_1a42);
        let (pa, pb) = (pipeline(&a, &m).unwrap(), pipeline(&b, &m).unwrap());
        let (sa, sb, l) = (stream(&pa), stream(&pb), pa.layout.clone());
        let records = [rec(1, &a, &m, &["ps1", "vs1"]), rec(2, &a, &m, &["ps2", "vs2"]), rec(3, &b, &m, &["ps2", "vs2"]), rec(4, &b, &m, &["ps4", "vs4"]), rec(5, &a, &m, &["ps5", "vs5"]), rec(6, &b, &m, &["ps6", "vs6"]), rec(7, &a, &m, &["ps7", "vs7"])];
        let mut again = sa.clone();
        put(&mut again, 0x10, 4); // a byte the check does not read
        let descriptions = [
            desc(&["vs1", "ps1"], sa.clone(), &l),  // record 1: the order of stages does not matter
            desc(&["ps1", "vs1"], again, &l),       // the same state again
            desc(&["ps2", "vs2"], sa.clone(), &l),  // two records name these programs: no pair
            desc(&["ps4", "vs4"], sa.clone(), &l),  // record 4: paired, and its cull differs
            desc(&["ps5", "vs5"], sa.clone(), &l),  // record 5: two recorded states: no pair
            desc(&["ps5", "vs5"], sb.clone(), &l),
            desc(&["ps6", "vs6"], vec![0; 16], &l), // a compute row's empty stream: not a description of state
            desc(&["ps7", "vs7"], sa.clone(), &l),  // record 7: two recorded input layouts: no pair
            desc(&["ps7", "vs7"], sa.clone(), &l[..1]),
        ];
        let pairs = single(&records, &descriptions);
        assert_eq!(pairs.iter().map(|p| p.0.id).collect::<Vec<_>>(), [1, 4]);
        let rep = check(&records, &descriptions);
        assert_eq!((rep.pairs, rep.equal, rep.equal_but_inert, rep.loose_ends), (2, 1, 0, 0));
        assert_eq!((rep.fields.get("raster.cull"), rep.configs.get(&0), rep.editions.get(&Some(KIT_EDITION))), (Some(&(1, 4)), Some(&2), Some(&2)));
        let text = report_text(&rep);
        assert!(text.starts_with("packet check: 2 records paired with one known state; 1 equal"), "{text}");
        assert!(text.contains("differs x1: raster.cull (first record 0000000000000004)"), "{text}");
        assert!(text.contains("0x100060, 0xb50516a0, 0x1000 x2\n"), "{text}");
    }

    #[test]
    fn a_refused_record_and_another_edition_are_counted() {
        let (mut a, mut m) = (packet(0, 0), meta(SO, &[]));
        let c = ctx(&a);
        put(&mut a, c + 0x48, 0x0020_1a43);
        put(&mut m, 4, 0x0f00);
        let rep = check(&[rec(1, &a, &m, &["p", "v"])], &[desc(&["p", "v"], vec![0; STREAM_BYTES], &[])]);
        assert_eq!((rep.pairs, rep.equal, rep.refused.len()), (1, 0, 1));
        let text = report_text(&rep);
        assert!(text.contains("0x100060, 0xb50516a0, 0xf00 x1 (NOT the kit driver's"), "{text}");
        assert!(text.contains("refused x1: packet: both faces culled"), "{text}");
    }
}
