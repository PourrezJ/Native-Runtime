//! The register packet of a store graphics record (the bytes slot 57's description names as its
//! packet), read into Direct3D 12 state. // exe: X-648, X-709, X-713
//!
//! - **The layout is the console driver's**, read from the kit's driver with symbols: its
//!   deserialize (`CGraphicsPipelineState::DeserializeInternal`) for where the parts sit, its own
//!   packet-to-description function (`ReverseAPIDescsFromPsoContext_2004`) for every state field,
//!   and `PsoSecondaryBlockRTVDataHelper::ConstructFromRTVData` for the targets. Nothing here is
//!   inferred from values; X-713's offsets, found by grouping the game's records, agree with it
//!   in both families (depth, stencil, clip, mode and blend words).
//! - **The packet:** a 0x1c-byte header (word +4: the configuration, bit 0 tessellation, bit 1
//!   the geometry stage; byte +0xc: a count), the primary block (its size the u16 at +0x28), the
//!   secondary block (size the u16 at +0x2a). In the primary block, after 0x3c bytes and the
//!   configuration's own parts, sits the standard context: the register words.
//! - **Not in the packet's parts read here:** the topology, the depth format, the input layout,
//!   and Direct3D's own format of each target (the packet holds the hardware's format, number
//!   type and component order). [`find`] and [`format_table`] are the instruments for them.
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

/// D3D12_RASTERIZER_DESC's fields but the forced sample count (not in the packet's context).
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

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct State {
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

/// A record's packet as state. Refused (never approximated): a packet too short for its parts,
/// and any register value Direct3D 12 cannot say.
pub fn decode(packet: &[u8]) -> Res<State> {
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
    Ok(State {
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

// ---- the check against recorded slot-86 streams ----

/// The descriptions' places in the game's slot-86 stream. // exe: X-717
pub const STREAM_BLEND: usize = 0x8c;
pub const STREAM_SAMPLE_MASK: usize = 0x1dc;
pub const STREAM_RASTER: usize = 0x1e4;
pub const STREAM_DEPTH_STENCIL: usize = 0x214;
pub const STREAM_SAMPLE_COUNT: usize = 0x254;
pub const STREAM_FORMATS: usize = 0x284;
pub const STREAM_TARGET_COUNT: usize = 0x2a4;
pub const STREAM_BYTES: usize = 0x2b0;

/// The decoded fields that differ from a recorded stream, by name. A field whose value cannot
/// act (a face's test with stencil off, a depth function with depth off, the factors of a
/// target with blending off, anything of a target past the count) is named with "(inert)":
/// equal pictures, unequal bytes, so unequal keys.
pub fn differences(st: &State, stream: &[u8]) -> Res<Vec<String>> {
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
    let (d, at) = (&st.depth_stencil, STREAM_DEPTH_STENCIL);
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
    let (r, at) = (&st.raster, STREAM_RASTER);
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
        ("raster.conservative", r.conservative as u32, 40),
    ] {
        cmp(name, ours, u(at + o), true);
    }
    cmp("blend.alpha_to_coverage", (st.alpha_to_coverage != 0) as u32, (u(STREAM_BLEND) != 0) as u32, true);
    cmp("sample_mask", st.sample_mask, u(STREAM_SAMPLE_MASK), true);
    cmp("sample.count", st.samples[0], u(STREAM_SAMPLE_COUNT), true);
    cmp("target_count", st.target_count, u(STREAM_TARGET_COUNT), true);
    // Without independent blending Direct3D 12 reads target 0's description for every target.
    let independent = u(STREAM_BLEND + 4) != 0;
    for (i, t) in st.targets.iter().enumerate() {
        let o = STREAM_BLEND + 8 + 40 * if independent { i } else { 0 };
        let name = if independent || i == 0 { format!("blend[{i}]") } else { format!("blend[{i}] against target 0") };
        let used = (i as u32) < st.target_count;
        cmp(&format!("{name}.enable"), t.enable as u32, u(o), used);
        for (part, v, k) in [("src", t.src, 8), ("dst", t.dst, 12), ("op", t.op, 16), ("src_alpha", t.src_alpha, 20), ("dst_alpha", t.dst_alpha, 24), ("op_alpha", t.op_alpha, 28)] {
            cmp(&format!("{name}.{part}"), v, u(o + k), used && t.enable);
        }
        cmp(&format!("{name}.logic_op_enable"), t.logic_op_enable as u32, u(o + 4), used);
        cmp(&format!("{name}.logic_op"), t.logic_op, u(o + 32), used && t.logic_op_enable);
        cmp(&format!("{name}.write_mask"), t.write_mask as u32, stream[o + 36] as u32, used);
    }
    Ok(out)
}

/// A store graphics record as the check needs it: its id (K0), its packet, and each filled
/// stage's layout hash (the join to a container's HASH, X-328).
pub struct Record<'a> {
    pub id: u64,
    pub packet: &'a [u8],
    pub stages: Vec<String>,
}

/// A recorded slot-86 description: each stage's container hash and the stream, pointers zeroed.
pub struct Description {
    pub stages: Vec<String>,
    pub stream: Vec<u8>,
}

fn set(stages: &[String]) -> Vec<String> {
    let mut v = stages.to_vec();
    v.sort();
    v.dedup();
    v
}

/// The pairs the proof stands on: a record that alone in the store names its set of programs,
/// with the one stream every description of that set agrees on over `same` (byte ranges of the
/// stream). A set with two records, or with two recorded values, says nothing and is left out.
pub fn single<'r, 'd>(records: &'r [Record], descriptions: &'d [Description], same: &[std::ops::Range<usize>]) -> Vec<(&'r Record<'r>, &'d Description)> {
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
            ds.iter().all(|d| same.iter().all(|s| d.stream[s.clone()] == ds[0].stream[s.clone()])).then(|| (r, ds[0]))
        })
        .collect()
}

/// The stream bytes [`differences`] reads.
pub fn state_ranges() -> [std::ops::Range<usize>; 6] {
    [
        STREAM_BLEND..STREAM_BLEND + 0x148,
        STREAM_SAMPLE_MASK..STREAM_SAMPLE_MASK + 4,
        STREAM_RASTER..STREAM_RASTER + 0x2c,
        STREAM_DEPTH_STENCIL..STREAM_DEPTH_STENCIL + 0x38,
        STREAM_SAMPLE_COUNT..STREAM_SAMPLE_COUNT + 4,
        STREAM_TARGET_COUNT..STREAM_TARGET_COUNT + 4,
    ]
}

/// What [`check`] found.
#[derive(Default, Debug)]
pub struct Report {
    /// Records paired with one known state.
    pub pairs: usize,
    /// Of those: every decoded field equal to the recorded one.
    pub equal: usize,
    /// Of those: equal but for inert fields.
    pub equal_but_inert: usize,
    /// Refused packets, by reason.
    pub refused: BTreeMap<String, usize>,
    /// Differing fields, each with its count and the first record id showing it.
    pub fields: BTreeMap<String, (usize, u64)>,
    /// Paired packets by configuration, and those whose two blocks do not end at the packet's end.
    pub configs: BTreeMap<u32, usize>,
    pub loose_ends: usize,
}

/// The proof run: every single-state pair decoded and compared.
pub fn check(records: &[Record], descriptions: &[Description]) -> Report {
    let mut rep = Report::default();
    for (r, d) in single(records, descriptions, &state_ranges()) {
        rep.pairs += 1;
        if let Ok(l) = layout(r.packet) {
            *rep.configs.entry(l.config).or_default() += 1;
            let blocks = |o: usize| u16::from_le_bytes(r.packet[o..o + 2].try_into().unwrap()) as usize;
            rep.loose_ends += (HEADER + blocks(0x28) + blocks(0x2a) != r.packet.len()) as usize;
        }
        let diffs = match decode(r.packet).and_then(|s| differences(&s, &d.stream)) {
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

/// Each hardware surface (format, number type, component order) of a used target, with the
/// Direct3D formats the recorded streams give it and their counts. One format per surface is
/// the table that turns the packet's targets into Direct3D's; two is a surface the packet
/// cannot tell apart.
pub fn format_table(records: &[Record], descriptions: &[Description]) -> BTreeMap<Surface, BTreeMap<u32, usize>> {
    let mut out: BTreeMap<Surface, BTreeMap<u32, usize>> = BTreeMap::new();
    for (r, d) in single(records, descriptions, &[STREAM_FORMATS..STREAM_FORMATS + 32, STREAM_TARGET_COUNT..STREAM_TARGET_COUNT + 4]) {
        let Ok(st) = decode(r.packet) else { continue };
        for i in 0..st.target_count.min(8) as usize {
            *out.entry(st.surfaces[i]).or_default().entry(word(&d.stream, STREAM_FORMATS + 4 * i).unwrap()).or_default() += 1;
        }
    }
    out
}

// ---- the finder: where an undecoded stream field sits in the packet ----

/// The stream fields the decode does not give: (name, offset, bytes). // exe: X-717
pub const OPEN_FIELDS: [(&str, usize, usize); 6] = [
    ("blend.independent", STREAM_BLEND + 4, 4),
    ("raster.forced_sample_count", STREAM_RASTER + 36, 4),
    ("sample.quality", 0x258, 4),
    ("topology_type", 0x27c, 4),
    ("the word between the topology and the formats", 0x280, 4),
    ("depth_format", 0x2ac, 4),
];

/// One stream field over a configuration's single-valued pairs.
#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    pub config: u32,
    pub field: &'static str,
    pub pairs: usize,
    /// The field's values seen, with counts.
    pub values: BTreeMap<u32, usize>,
    /// Packet word offsets whose value fixes the field's (the fewest distinct words first, at
    /// most four), each with its word -> field table. Empty when the field never varies (nothing
    /// to tell words apart by) or when no word below the configuration's shortest packet fixes it.
    pub places: Vec<(usize, BTreeMap<u32, u32>)>,
}

/// For every open field and configuration: the packet words that fix it. A word qualifies when
/// no value of it is seen with two values of the field and it takes fewer distinct values than
/// there are pairs (a word unique per record fixes everything and says nothing).
pub fn find(records: &[Record], descriptions: &[Description]) -> Vec<Found> {
    let mut out = Vec::new();
    for config in 0..4 {
        for (field, at, n) in OPEN_FIELDS {
            let pairs: Vec<(&[u8], u32)> = single(records, descriptions, &[at..at + n])
                .into_iter()
                .filter(|(r, _)| word(r.packet, 4).map(|w| w & 3) == Some(config))
                .map(|(r, d)| (r.packet, d.stream[at..at + n].iter().rev().fold(0u32, |a, &b| a << 8 | b as u32)))
                .collect();
            if pairs.is_empty() {
                continue;
            }
            let mut values = BTreeMap::new();
            for &(_, v) in &pairs {
                *values.entry(v).or_default() += 1;
            }
            let shortest = pairs.iter().map(|p| p.0.len()).min().unwrap_or(0);
            let mut places = Vec::new();
            if values.len() > 1 {
                for o in (0..shortest.saturating_sub(3)).step_by(4) {
                    let mut table: BTreeMap<u32, u32> = BTreeMap::new();
                    if pairs.iter().all(|&(p, v)| *table.entry(word(p, o).unwrap()).or_insert(v) == v) && table.len() < pairs.len() {
                        places.push((o, table));
                    }
                }
                places.sort_by_key(|(o, t)| (t.len(), *o));
                places.truncate(4);
            }
            out.push(Found { config, field, pairs: pairs.len(), values, places });
        }
    }
    out
}

/// The results as text for the hand-back: counts first.
pub fn report_text(rep: &Report, formats: &BTreeMap<Surface, BTreeMap<u32, usize>>, found: &[Found]) -> String {
    use std::fmt::Write;
    let mut t = format!("packet check: {} records paired with one known state; {} equal in every decoded field, {} more equal but for inert fields, {} refused\n", rep.pairs, rep.equal, rep.equal_but_inert, rep.refused.values().sum::<usize>());
    let configs: Vec<String> = rep.configs.iter().map(|(c, n)| format!("{c} x{n}")).collect();
    writeln!(t, "  configurations (1 tessellation, 2 geometry stage): {}; packets whose two blocks do not end at the packet's end: {}", configs.join(", "), rep.loose_ends).unwrap();
    for (why, n) in &rep.refused {
        writeln!(t, "  refused x{n}: {why}").unwrap();
    }
    for (f, (n, id)) in &rep.fields {
        writeln!(t, "  differs x{n}: {f} (first record {id:016x})").unwrap();
    }
    writeln!(t, "target surfaces (hardware format, number type, component order -> Direct3D format x count): {} surfaces, {} with more than one format", formats.len(), formats.values().filter(|v| v.len() > 1).count()).unwrap();
    for (s, v) in formats {
        let m: Vec<String> = v.iter().map(|(f, n)| format!("{f} x{n}")).collect();
        writeln!(t, "  {:#x}, {}, {} -> {}", s.format, s.number, s.swap, m.join(", ")).unwrap();
    }
    t += "open fields (stream field: values seen; packet words that fix it):\n";
    let mut config = None;
    for f in found {
        if config != Some(f.config) {
            config = Some(f.config);
            writeln!(t, " configuration {}", f.config).unwrap();
        }
        let vals: Vec<String> = f.values.iter().take(12).map(|(v, n)| format!("{v:#x} x{n}")).collect();
        writeln!(t, "  {} over {} pairs: {}{}", f.field, f.pairs, vals.join(", "), if f.values.len() > 12 { ", ..." } else { "" }).unwrap();
        for (o, table) in &f.places {
            let m: Vec<String> = table.iter().take(16).map(|(w, v)| format!("{w:#010x}->{v:#x}")).collect();
            writeln!(t, "    word +{o:#x} ({} values): {}{}", table.len(), m.join(" "), if table.len() > 16 { " ..." } else { "" }).unwrap();
        }
        if f.values.len() > 1 && f.places.is_empty() {
            t += "    no fixed word fixes it (a part that moves, or not in the packet)\n";
        }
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
        p[0xc] = count;
        p[0x28..0x2a].copy_from_slice(&(primary as u16).to_le_bytes());
        p[0x2a..0x2c].copy_from_slice(&(4 * count as u16 + 0x38 + 12).to_le_bytes());
        p[context + 0x26] = 0xcc;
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
        let t = p.len() - 12;
        put(&mut p, t + 4, 1 << 28 | 0x0a << 8);
        p
    }
    fn ctx(p: &[u8]) -> usize {
        layout(p).unwrap().context
    }

    /// The slot-86 stream Direct3D 12's numbers would give for `st`, independent blending on.
    fn stream(st: &State) -> Vec<u8> {
        let mut s = vec![0u8; STREAM_BYTES];
        let (d, at) = (&st.depth_stencil, STREAM_DEPTH_STENCIL);
        for (o, v) in [(0, d.depth_enable as u32), (4, d.depth_write as u32), (8, d.depth_func), (12, d.stencil_enable as u32), (52, d.depth_bounds as u32)] {
            put(&mut s, at + o, v);
        }
        s[at + 16] = d.read_mask;
        s[at + 17] = d.write_mask;
        for (f, o) in [(d.front, at + 20), (d.back, at + 36)] {
            for (k, v) in [f.fail, f.depth_fail, f.pass, f.func].into_iter().enumerate() {
                put(&mut s, o + 4 * k, v);
            }
        }
        let (r, at) = (&st.raster, STREAM_RASTER);
        for (k, v) in [r.fill, r.cull, r.front_ccw as u32, r.depth_bias as u32, r.depth_bias_clamp, r.slope_scaled_depth_bias, r.depth_clip as u32, r.multisample as u32, r.antialiased_line as u32, 0, r.conservative as u32].into_iter().enumerate() {
            put(&mut s, at + 4 * k, v);
        }
        put(&mut s, STREAM_BLEND, (st.alpha_to_coverage != 0) as u32);
        put(&mut s, STREAM_BLEND + 4, 1);
        for (i, t) in st.targets.iter().enumerate() {
            for (k, v) in [t.enable as u32, t.logic_op_enable as u32, t.src, t.dst, t.op, t.src_alpha, t.dst_alpha, t.op_alpha, t.logic_op, t.write_mask as u32].into_iter().enumerate() {
                put(&mut s, STREAM_BLEND + 8 + 40 * i + 4 * k, v);
            }
        }
        put(&mut s, STREAM_SAMPLE_MASK, st.sample_mask);
        put(&mut s, STREAM_SAMPLE_COUNT, st.samples[0]);
        put(&mut s, STREAM_TARGET_COUNT, st.target_count);
        s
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
            let s = decode(&p).unwrap();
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
        assert_eq!(decode(&p).unwrap().alpha_to_coverage, 2);
    }

    #[test]
    fn what_direct3d_cannot_say_is_refused() {
        let base = packet(0, 0);
        let c = ctx(&base);
        assert!(decode(&base).is_ok());
        let bad = |o: usize, v: u32| {
            let mut p = base.clone();
            put(&mut p, c + o, v);
            decode(&p).unwrap_err()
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
        assert!(decode(&p).is_ok());
        put(&mut p, c + 0x60, 0x0070_07f1);
        assert!(decode(&p).unwrap_err().contains("differ by face"));
    }

    #[test]
    fn a_decoded_state_is_equal_to_its_own_stream_and_differences_are_named() {
        let mut p = packet(2, 4);
        let c = ctx(&p);
        put(&mut p, c + 0x60, 0x0070_07e2);
        put(&mut p, c + 0x78, 0xe501_0504);
        put(&mut p, c + 0x58, 29.0f32.to_bits());
        let st = decode(&p).unwrap();
        let mut s = stream(&st);
        assert_eq!(differences(&st, &s).unwrap(), Vec::<String>::new());
        put(&mut s, STREAM_RASTER + 4, 3);
        put(&mut s, STREAM_RASTER + 20, 2.0f32.to_bits());
        put(&mut s, STREAM_BLEND + 8 + 8, 2);
        put(&mut s, STREAM_BLEND + 8 + 36, 7);
        put(&mut s, STREAM_BLEND + 8 + 40 + 12, 9); // target 1 is past the count: inert
        put(&mut s, STREAM_DEPTH_STENCIL + 20, 2); // stencil is off: the face's operation is inert
        assert_eq!(differences(&st, &s).unwrap(), ["stencil.front.fail (inert)", "raster.cull", "raster.slope_scaled_depth_bias", "blend[0].src", "blend[0].write_mask", "blend[1].dst (inert)"]);
        // A shared blend: every register target is held against target 0's description.
        put(&mut s, STREAM_BLEND + 4, 0);
        let d = differences(&st, &s).unwrap();
        assert!(d.contains(&"blend[1] against target 0.enable (inert)".to_string()), "{d:?}");
        assert!(differences(&st, &s[..0x200]).is_err());
    }

    fn rec<'a>(id: u64, packet: &'a [u8], stages: &[&str]) -> Record<'a> {
        Record { id, packet, stages: stages.iter().map(|s| s.to_string()).collect() }
    }
    fn desc(stages: &[&str], stream: Vec<u8>) -> Description {
        Description { stages: stages.iter().map(|s| s.to_string()).collect(), stream }
    }

    #[test]
    fn only_a_record_alone_on_its_programs_with_one_recorded_state_is_a_pair() {
        let a = packet(0, 1);
        let mut b = a.clone();
        put(&mut b, ctx(&a) + 0x48, 0x0020_1a42);
        let (sa, sb) = (stream(&decode(&a).unwrap()), stream(&decode(&b).unwrap()));
        let records = [rec(1, &a, &["ps1", "vs1"]), rec(2, &a, &["ps2", "vs2"]), rec(3, &b, &["ps2", "vs2"]), rec(4, &b, &["ps4", "vs4"]), rec(5, &a, &["ps5", "vs5"]), rec(6, &b, &["ps6", "vs6"])];
        let mut again = sa.clone();
        put(&mut again, 0x27c, 4); // another topology: not a byte the check reads
        let descriptions = [
            desc(&["vs1", "ps1"], sa.clone()),  // record 1: the order of stages does not matter
            desc(&["ps1", "vs1"], again),       // the same state again
            desc(&["ps2", "vs2"], sa.clone()),  // two records name these programs: no pair
            desc(&["ps4", "vs4"], sa.clone()),  // record 4: paired, and its cull differs
            desc(&["ps5", "vs5"], sa.clone()),  // record 5: two recorded states: no pair
            desc(&["ps5", "vs5"], sb.clone()),
            desc(&["ps6", "vs6"], vec![0; 16]), // a compute row's empty stream: not a description of state
        ];
        let pairs = single(&records, &descriptions, &state_ranges());
        assert_eq!(pairs.iter().map(|p| p.0.id).collect::<Vec<_>>(), [1, 4]);
        let rep = check(&records, &descriptions);
        assert_eq!((rep.pairs, rep.equal, rep.equal_but_inert, rep.loose_ends), (2, 1, 0, 0));
        assert_eq!((rep.fields.get("raster.cull"), rep.configs.get(&0)), (Some(&(1, 4)), Some(&2)));
        let text = report_text(&rep, &BTreeMap::new(), &[]);
        assert!(text.starts_with("packet check: 2 records paired with one known state; 1 equal"), "{text}");
        assert!(text.contains("differs x1: raster.cull (first record 0000000000000004)"), "{text}");
    }

    #[test]
    fn a_refused_packet_is_counted_by_its_reason() {
        let mut a = packet(0, 0);
        let c = ctx(&a);
        put(&mut a, c + 0x48, 0x0020_1a43);
        let rep = check(&[rec(1, &a, &["p", "v"])], &[desc(&["p", "v"], vec![0; STREAM_BYTES])]);
        assert_eq!((rep.pairs, rep.equal, rep.refused.len()), (1, 0, 1));
    }

    /// Each used target's hardware surface is tabled against the recorded Direct3D format; a
    /// surface recorded with two formats shows both.
    #[test]
    fn the_format_table_joins_surfaces_to_recorded_formats() {
        let mk = |fmt: u32, number: u32| {
            let mut p = packet(0, 0);
            let t = p.len() - 12;
            put(&mut p, t, number);
            put(&mut p, t + 4, 1 << 28 | fmt << 8);
            p
        };
        let (a, b, c) = (mk(0x0a, 0), mk(0x0a, 6), mk(0x0a, 0));
        let with = |p: &[u8], dxgi: u32| {
            let mut s = stream(&decode(p).unwrap());
            put(&mut s, STREAM_FORMATS, dxgi);
            put(&mut s, STREAM_FORMATS + 4, 99); // past the count: not tabled
            s
        };
        let records = [rec(1, &a, &["a"]), rec(2, &b, &["b"]), rec(3, &c, &["c"])];
        let descriptions = [desc(&["a"], with(&a, 28)), desc(&["b"], with(&b, 29)), desc(&["c"], with(&c, 27))];
        let t = format_table(&records, &descriptions);
        assert_eq!(t.len(), 2);
        assert_eq!(t[&Surface { format: 0x0a, number: 0, swap: 0 }], BTreeMap::from([(27, 1), (28, 1)]));
        assert_eq!(t[&Surface { format: 0x0a, number: 6, swap: 0 }], BTreeMap::from([(29, 1)]));
        let text = report_text(&Report::default(), &t, &[]);
        assert!(text.contains("2 surfaces, 1 with more than one format") && text.contains("0xa, 6, 0 -> 29 x1"), "{text}");
    }

    /// A field planted in one packet word is found there, with its table; a word unique per
    /// record is not offered; a field that never varies has no place.
    #[test]
    fn the_finder_names_the_word_that_fixes_a_field() {
        let topo = [(0x11u32, 3u32), (0x12, 3), (0x21, 1), (0x22, 2)];
        let mut packets = Vec::new();
        for i in 0..40u32 {
            let mut p = packet(2, (i % 2) as u8);
            put(&mut p, 0x20, topo[i as usize % 4].0);
            put(&mut p, 0x30, 0x1000 + i); // unique per record
            put(&mut p, 0x40, i % 2); // fixes nothing: both values meet topology 3
            packets.push(p);
        }
        let names: Vec<[String; 2]> = (0..40).map(|i| [format!("p{i}"), format!("g{i}")]).collect();
        let records: Vec<Record> = packets.iter().enumerate().map(|(i, p)| Record { id: i as u64, packet: p, stages: names[i].to_vec() }).collect();
        let descriptions: Vec<Description> = (0..40usize)
            .map(|i| {
                let mut s = vec![0u8; STREAM_BYTES];
                put(&mut s, 0x27c, topo[i % 4].1);
                put(&mut s, 0x2ac, 40);
                Description { stages: names[i].to_vec(), stream: s }
            })
            .collect();
        let found = find(&records, &descriptions);
        assert!(found.iter().all(|f| f.config == 2));
        let f = found.iter().find(|f| f.field == "topology_type").unwrap();
        assert_eq!((f.pairs, f.values.len()), (40, 3));
        assert_eq!(f.places.iter().map(|p| p.0).collect::<Vec<_>>(), [0x20]);
        assert_eq!(f.places[0].1.iter().map(|(&w, &v)| (w, v)).collect::<Vec<_>>(), topo);
        let c = found.iter().find(|f| f.field == "depth_format").unwrap();
        assert_eq!((c.values.len(), c.places.len()), (1, 0));
        let text = report_text(&Report::default(), &BTreeMap::new(), &found);
        assert!(text.contains(" configuration 2\n") && text.contains("word +0x20 (4 values): 0x00000011->0x3"), "{text}");
    }
}
