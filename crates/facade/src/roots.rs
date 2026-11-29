//! Root signatures as Direct3D 12 writes them down: the bytes `D3D12SerializeVersionedRootSignature`
//! makes and `CreateRootSignature` and the deserializers read. None of it needs the card.
//!
//! The bytes are a DXBC container holding one part, `RTS0`:
//! - The container: "DXBC", a 16-byte digest, the format's version (1.0: two 16-bit words), the
//!   container's whole size, the count of parts, then each part's offset from the container's
//!   start; a part is its four-character name, its size, then its bytes. The digest is MD5's
//!   compression over everything after it, with the last block laid out as Direct3D lays it out:
//!   the length in bits first and `2 x length + 1` last, in place of MD5's own padding
//!   (`digest`). Direct3D checks it, and so is it checked here.
//! - `RTS0`, all little-endian 32-bit words, every offset from the part's start: the version
//!   (1 for 1.0, 2 for 1.1, 3 for 1.2), the parameters' count and offset, the static samplers'
//!   count and offset, the flags. Then the parameters, three words each (type, visibility,
//!   offset of what it holds), then each parameter's contents in order: a table is its ranges'
//!   count and offset with its ranges straight after (five words a range at 1.0: type, count,
//!   base register, space, offset in the table; six at 1.1 and 1.2, the flags before the
//!   offset), 32-bit constants are three words (register, space, count), a root view two at
//!   1.0 (register, space) and three after (the flags). Then the static samplers, thirteen
//!   words each (D3D12_STATIC_SAMPLER_DESC's fields in order), fourteen at 1.2 (the flags last).
//!   An empty list's offset is where it would start.
//!
//! What is checked of a description before it is written (E_INVALIDARG, with the reason in the
//! error blob, as Direct3D's serializer does): the version, each parameter's type and
//! visibility, each range's type and a count that is not 0, a table that mixes samplers with
//! views, the flags of ranges and root views against those Direct3D defines, null arrays with
//! counts, and the 64 words a root signature may take. Direct3D's checks of registers that
//! overlap are not made here.

use crate::Win32::Graphics::Direct3D12::*;

/// What a root signature holds, in one form for every version: each range keeps its flags
/// (0 for a 1.0 description, which has none), each static sampler the 1.2 form (flags 0 before).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Signature {
    /// D3D_ROOT_SIGNATURE_VERSION's value: 1 (1.0), 2 (1.1) or 3 (1.2).
    pub version: u32,
    pub flags: u32,
    pub parameters: Vec<Parameter>,
    pub samplers: Vec<D3D12_STATIC_SAMPLER_DESC1>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Parameter {
    /// D3D12_ROOT_PARAMETER_TYPE's value.
    pub kind: u32,
    pub visibility: u32,
    pub holds: Holds,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Holds {
    Table(Vec<D3D12_DESCRIPTOR_RANGE1>),
    Constants(D3D12_ROOT_CONSTANTS),
    View(D3D12_ROOT_DESCRIPTOR1),
}

const TABLE: u32 = 0;
const CONSTANTS: u32 = 1;
const SAMPLER_RANGE: u32 = 3;
/// The flags Direct3D defines for a range (D3D12_DESCRIPTOR_RANGE_FLAGS) and a root view
/// (D3D12_ROOT_DESCRIPTOR_FLAGS).
const RANGE_FLAGS: u32 = 0x1 | 0x2 | 0x4 | 0x8 | 0x1_0000;
const VIEW_FLAGS: u32 = 0x2 | 0x4 | 0x8;
/// What a 1.0 description means, written as 1.1's flags: every view range's descriptors and
/// data volatile, a sampler range's descriptors volatile, a root view's data volatile.
const VOLATILE_RANGE: u32 = 0x1 | 0x2;
const VOLATILE_SAMPLERS: u32 = 0x1;
const VOLATILE_VIEW: u32 = 0x2;

/// A slice from a caller's (count, pointer); an error for a null pointer with a count.
unsafe fn array<'a, T>(n: u32, p: *const T, what: &str) -> Result<&'a [T], String> {
    match (n, p.is_null()) {
        (0, _) => Ok(&[]),
        (_, true) => Err(format!("{what}: {n} given at a null pointer")),
        _ => Ok(unsafe { std::slice::from_raw_parts(p, n as usize) }),
    }
}

impl Signature {
    /// A caller's description, read and checked (the module's text says what is checked).
    ///
    /// # Safety
    /// The description's arrays must be as long as their counts say.
    pub(crate) unsafe fn described(d: &D3D12_VERSIONED_ROOT_SIGNATURE_DESC) -> Result<Signature, String> {
        let version = d.Version.0 as u32;
        let sig = unsafe {
            match version {
                1 => {
                    let r = &d.Anonymous.Desc_1_0;
                    let mut parameters = Vec::new();
                    for p in array(r.NumParameters, r.pParameters, "the parameters")? {
                        let holds = match p.ParameterType.0 as u32 {
                            TABLE => {
                                let t = p.Anonymous.DescriptorTable;
                                Holds::Table(array(t.NumDescriptorRanges, t.pDescriptorRanges, "a table's ranges")?.iter().map(|g| D3D12_DESCRIPTOR_RANGE1 { RangeType: g.RangeType, NumDescriptors: g.NumDescriptors, BaseShaderRegister: g.BaseShaderRegister, RegisterSpace: g.RegisterSpace, Flags: D3D12_DESCRIPTOR_RANGE_FLAGS(0), OffsetInDescriptorsFromTableStart: g.OffsetInDescriptorsFromTableStart }).collect())
                            }
                            CONSTANTS => Holds::Constants(p.Anonymous.Constants),
                            _ => Holds::View(D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: p.Anonymous.Descriptor.ShaderRegister, RegisterSpace: p.Anonymous.Descriptor.RegisterSpace, Flags: D3D12_ROOT_DESCRIPTOR_FLAGS(0) }),
                        };
                        parameters.push(Parameter { kind: p.ParameterType.0 as u32, visibility: p.ShaderVisibility.0 as u32, holds });
                    }
                    let samplers = array(r.NumStaticSamplers, r.pStaticSamplers, "the static samplers")?.iter().map(sampler1).collect();
                    Signature { version, flags: r.Flags.0 as u32, parameters, samplers }
                }
                2 | 3 => {
                    // 1.1 and 1.2 differ in their static samplers only.
                    let (n, p, flags) = if version == 2 { (d.Anonymous.Desc_1_1.NumParameters, d.Anonymous.Desc_1_1.pParameters, d.Anonymous.Desc_1_1.Flags) } else { (d.Anonymous.Desc_1_2.NumParameters, d.Anonymous.Desc_1_2.pParameters, d.Anonymous.Desc_1_2.Flags) };
                    let mut parameters = Vec::new();
                    for p in array(n, p, "the parameters")? {
                        let holds = match p.ParameterType.0 as u32 {
                            TABLE => {
                                let t = p.Anonymous.DescriptorTable;
                                Holds::Table(array(t.NumDescriptorRanges, t.pDescriptorRanges, "a table's ranges")?.to_vec())
                            }
                            CONSTANTS => Holds::Constants(p.Anonymous.Constants),
                            _ => Holds::View(p.Anonymous.Descriptor),
                        };
                        parameters.push(Parameter { kind: p.ParameterType.0 as u32, visibility: p.ShaderVisibility.0 as u32, holds });
                    }
                    let samplers = if version == 2 {
                        let r = &d.Anonymous.Desc_1_1;
                        array(r.NumStaticSamplers, r.pStaticSamplers, "the static samplers")?.iter().map(sampler1).collect()
                    } else {
                        let r = &d.Anonymous.Desc_1_2;
                        array(r.NumStaticSamplers, r.pStaticSamplers, "the static samplers")?.to_vec()
                    };
                    Signature { version, flags: flags.0 as u32, parameters, samplers }
                }
                v => return Err(format!("root signature version {v:#x} is none Direct3D has (1.0, 1.1 and 1.2 are 1, 2 and 3)")),
            }
        };
        sig.check()?;
        Ok(sig)
    }

    /// What Direct3D refuses of a root signature, as the module's text lists it.
    fn check(&self) -> Result<(), String> {
        let mut words = 0u32;
        for (i, p) in self.parameters.iter().enumerate() {
            if p.visibility > 7 {
                return Err(format!("parameter {i}: shader visibility {} is none Direct3D has", p.visibility));
            }
            match &p.holds {
                Holds::Table(ranges) => {
                    if p.kind != TABLE {
                        return Err(format!("parameter {i}: type {} is none Direct3D has", p.kind));
                    }
                    words += 1;
                    for (k, r) in ranges.iter().enumerate() {
                        if r.RangeType.0 as u32 > SAMPLER_RANGE || r.NumDescriptors == 0 {
                            return Err(format!("parameter {i}, range {k}: type {} with {} descriptors is no range Direct3D takes", r.RangeType.0, r.NumDescriptors));
                        }
                        if r.Flags.0 as u32 & !RANGE_FLAGS != 0 || (self.version == 1 && r.Flags.0 != 0) {
                            return Err(format!("parameter {i}, range {k}: flags {:#x} are not a range's at version {}", r.Flags.0, self.version));
                        }
                    }
                    let samplers = ranges.iter().filter(|r| r.RangeType.0 as u32 == SAMPLER_RANGE).count();
                    if samplers != 0 && samplers != ranges.len() {
                        return Err(format!("parameter {i}: a table mixes sampler ranges with view ranges"));
                    }
                }
                Holds::Constants(c) => words += c.Num32BitValues,
                Holds::View(v) => {
                    if !(2..=4).contains(&p.kind) {
                        return Err(format!("parameter {i}: type {} is none Direct3D has", p.kind));
                    }
                    if v.Flags.0 as u32 & !VIEW_FLAGS != 0 || (self.version == 1 && v.Flags.0 != 0) {
                        return Err(format!("parameter {i}: flags {:#x} are not a root view's at version {}", v.Flags.0, self.version));
                    }
                    words += 2;
                }
            }
        }
        if words > 64 {
            return Err(format!("the parameters take {words} words of the 64 a root signature has"));
        }
        if let Some((i, s)) = self.samplers.iter().enumerate().find(|(_, s)| s.ShaderVisibility.0 as u32 > 7 || (self.version < 3 && s.Flags.0 != 0)) {
            return Err(format!("static sampler {i}: visibility {} or flags {:#x} are not a static sampler's at version {}", s.ShaderVisibility.0, s.Flags.0, self.version));
        }
        Ok(())
    }

    /// The `RTS0` part's bytes at the signature's own version.
    pub(crate) fn part(&self) -> Vec<u8> {
        let mut w: Vec<u32> = vec![self.version, self.parameters.len() as u32, 24, self.samplers.len() as u32, 0, self.flags];
        let at = |w: &Vec<u32>| (w.len() * 4) as u32;
        let first = w.len();
        for p in &self.parameters {
            w.extend([p.kind, p.visibility, 0]);
        }
        for (i, p) in self.parameters.iter().enumerate() {
            let here = at(&w);
            w[first + 3 * i + 2] = here;
            match &p.holds {
                Holds::Table(ranges) => {
                    w.extend([ranges.len() as u32, here + 8]);
                    for r in ranges {
                        w.extend([r.RangeType.0 as u32, r.NumDescriptors, r.BaseShaderRegister, r.RegisterSpace]);
                        if self.version > 1 {
                            w.push(r.Flags.0 as u32);
                        }
                        w.push(r.OffsetInDescriptorsFromTableStart);
                    }
                }
                Holds::Constants(c) => w.extend([c.ShaderRegister, c.RegisterSpace, c.Num32BitValues]),
                Holds::View(v) => {
                    w.extend([v.ShaderRegister, v.RegisterSpace]);
                    if self.version > 1 {
                        w.push(v.Flags.0 as u32);
                    }
                }
            }
        }
        w[4] = at(&w);
        for s in &self.samplers {
            w.extend([s.Filter.0 as u32, s.AddressU.0 as u32, s.AddressV.0 as u32, s.AddressW.0 as u32, s.MipLODBias.to_bits(), s.MaxAnisotropy, s.ComparisonFunc.0 as u32, s.BorderColor.0 as u32, s.MinLOD.to_bits(), s.MaxLOD.to_bits(), s.ShaderRegister, s.RegisterSpace, s.ShaderVisibility.0 as u32]);
            if self.version > 2 {
                w.push(s.Flags.0 as u32);
            }
        }
        w.iter().flat_map(|x| x.to_le_bytes()).collect()
    }

    /// The serialized root signature: the container with its one `RTS0` part.
    pub(crate) fn serialized(&self) -> Vec<u8> {
        container(&[(*b"RTS0", &self.part())])
    }

    /// A root signature read back from an `RTS0` part's bytes. An error names what in them is
    /// not a root signature (a size, an offset or a value out of place).
    pub(crate) fn read(part: &[u8]) -> Result<Signature, String> {
        let word = |at: usize| -> Result<u32, String> { part.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).ok_or_else(|| format!("RTS0: a word at {at:#x} past its {} bytes", part.len())) };
        let version = word(0)?;
        if !(1..=3).contains(&version) {
            return Err(format!("RTS0: version {version:#x} is none Direct3D writes"));
        }
        let (count, offset, samplers, sampler_offset, flags) = (word(4)?, word(8)? as usize, word(12)?, word(16)? as usize, word(20)?);
        let mut parameters = Vec::new();
        for i in 0..count as usize {
            let at = offset + 12 * i;
            let (kind, visibility, held) = (word(at)?, word(at + 4)?, word(at + 8)? as usize);
            let holds = match kind {
                TABLE => {
                    let (n, first) = (word(held)?, word(held + 4)? as usize);
                    let size = if version == 1 { 20 } else { 24 };
                    let mut ranges = Vec::new();
                    for k in 0..n as usize {
                        let r = first + size * k;
                        let (flags, offset) = if version == 1 { (0, word(r + 16)?) } else { (word(r + 16)?, word(r + 20)?) };
                        ranges.push(D3D12_DESCRIPTOR_RANGE1 { RangeType: D3D12_DESCRIPTOR_RANGE_TYPE(word(r)? as i32), NumDescriptors: word(r + 4)?, BaseShaderRegister: word(r + 8)?, RegisterSpace: word(r + 12)?, Flags: D3D12_DESCRIPTOR_RANGE_FLAGS(flags as i32), OffsetInDescriptorsFromTableStart: offset });
                    }
                    Holds::Table(ranges)
                }
                CONSTANTS => Holds::Constants(D3D12_ROOT_CONSTANTS { ShaderRegister: word(held)?, RegisterSpace: word(held + 4)?, Num32BitValues: word(held + 8)? }),
                2..=4 => Holds::View(D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: word(held)?, RegisterSpace: word(held + 4)?, Flags: D3D12_ROOT_DESCRIPTOR_FLAGS(if version == 1 { 0 } else { word(held + 8)? as i32 }) }),
                k => return Err(format!("RTS0: parameter {i} has type {k}, none Direct3D has")),
            };
            parameters.push(Parameter { kind, visibility, holds });
        }
        let size = if version == 3 { 56 } else { 52 };
        let mut list = Vec::new();
        for i in 0..samplers as usize {
            let s = sampler_offset + size * i;
            let u = |k: usize| word(s + 4 * k);
            let f = |k: usize| word(s + 4 * k).map(f32::from_bits);
            list.push(D3D12_STATIC_SAMPLER_DESC1 {
                Filter: D3D12_FILTER(u(0)? as i32),
                AddressU: D3D12_TEXTURE_ADDRESS_MODE(u(1)? as i32),
                AddressV: D3D12_TEXTURE_ADDRESS_MODE(u(2)? as i32),
                AddressW: D3D12_TEXTURE_ADDRESS_MODE(u(3)? as i32),
                MipLODBias: f(4)?,
                MaxAnisotropy: u(5)?,
                ComparisonFunc: D3D12_COMPARISON_FUNC(u(6)? as i32),
                BorderColor: D3D12_STATIC_BORDER_COLOR(u(7)? as i32),
                MinLOD: f(8)?,
                MaxLOD: f(9)?,
                ShaderRegister: u(10)?,
                RegisterSpace: u(11)?,
                ShaderVisibility: D3D12_SHADER_VISIBILITY(u(12)? as i32),
                Flags: D3D12_SAMPLER_FLAGS(if version == 3 { u(13)? as i32 } else { 0 }),
            });
        }
        let sig = Signature { version, flags, parameters, samplers: list };
        sig.check().map_err(|e| format!("RTS0: {e}"))?;
        Ok(sig)
    }

    /// The root signature in a serialized root signature, or in any DXBC container that holds
    /// one (a compiled program may carry its root signature as its `RTS0` part).
    pub(crate) fn from_container(bytes: &[u8]) -> Result<Signature, String> {
        Signature::read(part(bytes, *b"RTS0")?.ok_or("the container has no RTS0 part: it holds no root signature")?)
    }

    /// The signature as a description of version `want`, built in memory that lives as long as
    /// the answer. A 1.0 signature asked at a later version gets the flags 1.0 means (every
    /// range and root view volatile); a later one asked at an earlier version is answered only
    /// when nothing it holds would change meaning there (its flags are 1.0's, or its samplers
    /// have none at 1.1): else an error says what cannot be said at that version.
    pub(crate) fn at(&self, want: u32) -> Result<Box<Form>, String> {
        let mut ranges: Vec<Vec<D3D12_DESCRIPTOR_RANGE1>> = Vec::new();
        let mut views: Vec<D3D12_ROOT_DESCRIPTOR1> = Vec::new();
        for (i, p) in self.parameters.iter().enumerate() {
            match &p.holds {
                Holds::Table(rs) => ranges.push(
                    rs.iter()
                        .map(|r| {
                            let volatile = if r.RangeType.0 as u32 == SAMPLER_RANGE { VOLATILE_SAMPLERS } else { VOLATILE_RANGE };
                            let flags = match (self.version, want) {
                                (1, 2..) => volatile,
                                (2.., 1) if r.Flags.0 as u32 != volatile => return Err(format!("parameter {i}: a range's flags {:#x} have no 1.0 form", r.Flags.0)),
                                (2.., 1) => 0,
                                _ => r.Flags.0 as u32,
                            };
                            Ok(D3D12_DESCRIPTOR_RANGE1 { Flags: D3D12_DESCRIPTOR_RANGE_FLAGS(flags as i32), ..*r })
                        })
                        .collect::<Result<_, String>>()?,
                ),
                Holds::View(v) => views.push(D3D12_ROOT_DESCRIPTOR1 {
                    Flags: D3D12_ROOT_DESCRIPTOR_FLAGS(match (self.version, want) {
                        (1, 2..) => VOLATILE_VIEW,
                        (2.., 1) if v.Flags.0 as u32 != VOLATILE_VIEW => return Err(format!("parameter {i}: a root view's flags {:#x} have no 1.0 form", v.Flags.0)),
                        (2.., 1) => 0,
                        _ => v.Flags.0 as u32,
                    } as i32),
                    ..*v
                }),
                Holds::Constants(_) => {}
            }
        }
        if want < 3 {
            if let Some((i, s)) = self.samplers.iter().enumerate().find(|(_, s)| s.Flags.0 != 0) {
                return Err(format!("static sampler {i}: flags {:#x} have no form before 1.2", s.Flags.0));
            }
        }
        let mut form = Box::new(Form {
            ranges1: ranges,
            ranges0: Vec::new(),
            params1: Vec::new(),
            params0: Vec::new(),
            samplers0: self.samplers.iter().map(sampler0).collect(),
            samplers1: self.samplers.clone(),
            desc: D3D12_VERSIONED_ROOT_SIGNATURE_DESC::default(),
        });
        form.ranges0 = form.ranges1.iter().map(|rs| rs.iter().map(|r| D3D12_DESCRIPTOR_RANGE { RangeType: r.RangeType, NumDescriptors: r.NumDescriptors, BaseShaderRegister: r.BaseShaderRegister, RegisterSpace: r.RegisterSpace, OffsetInDescriptorsFromTableStart: r.OffsetInDescriptorsFromTableStart }).collect()).collect();
        let (mut table, mut view) = (0, 0);
        for p in &self.parameters {
            let (ty, vis) = (D3D12_ROOT_PARAMETER_TYPE(p.kind as i32), D3D12_SHADER_VISIBILITY(p.visibility as i32));
            let (a1, a0) = match &p.holds {
                Holds::Table(_) => {
                    let (r1, r0) = (&form.ranges1[table], &form.ranges0[table]);
                    table += 1;
                    (D3D12_ROOT_PARAMETER1_0 { DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 { NumDescriptorRanges: r1.len() as u32, pDescriptorRanges: r1.as_ptr() } }, D3D12_ROOT_PARAMETER_0 { DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: r0.len() as u32, pDescriptorRanges: r0.as_ptr() } })
                }
                Holds::Constants(c) => (D3D12_ROOT_PARAMETER1_0 { Constants: *c }, D3D12_ROOT_PARAMETER_0 { Constants: *c }),
                Holds::View(_) => {
                    let v = views[view];
                    view += 1;
                    (D3D12_ROOT_PARAMETER1_0 { Descriptor: v }, D3D12_ROOT_PARAMETER_0 { Descriptor: D3D12_ROOT_DESCRIPTOR { ShaderRegister: v.ShaderRegister, RegisterSpace: v.RegisterSpace } })
                }
            };
            form.params1.push(D3D12_ROOT_PARAMETER1 { ParameterType: ty, Anonymous: a1, ShaderVisibility: vis });
            form.params0.push(D3D12_ROOT_PARAMETER { ParameterType: ty, Anonymous: a0, ShaderVisibility: vis });
        }
        let flags = D3D12_ROOT_SIGNATURE_FLAGS(self.flags as i32);
        let (n, s) = (form.params1.len() as u32, form.samplers1.len() as u32);
        let ptr = |len: usize, p: *const D3D12_STATIC_SAMPLER_DESC| if len == 0 { std::ptr::null() } else { p };
        form.desc = match want {
            1 => D3D12_VERSIONED_ROOT_SIGNATURE_DESC { Version: D3D_ROOT_SIGNATURE_VERSION_1_0, Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 { Desc_1_0: D3D12_ROOT_SIGNATURE_DESC { NumParameters: n, pParameters: form.params0.as_ptr(), NumStaticSamplers: s, pStaticSamplers: ptr(form.samplers0.len(), form.samplers0.as_ptr()), Flags: flags } } },
            2 => D3D12_VERSIONED_ROOT_SIGNATURE_DESC { Version: D3D_ROOT_SIGNATURE_VERSION_1_1, Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 { Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 { NumParameters: n, pParameters: form.params1.as_ptr(), NumStaticSamplers: s, pStaticSamplers: ptr(form.samplers0.len(), form.samplers0.as_ptr()), Flags: flags } } },
            3 => D3D12_VERSIONED_ROOT_SIGNATURE_DESC { Version: D3D_ROOT_SIGNATURE_VERSION_1_2, Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 { Desc_1_2: D3D12_ROOT_SIGNATURE_DESC2 { NumParameters: n, pParameters: form.params1.as_ptr(), NumStaticSamplers: s, pStaticSamplers: form.samplers1.as_ptr(), Flags: flags } } },
            v => return Err(format!("root signature version {v:#x} is none Direct3D has")),
        };
        Ok(form)
    }
}

fn sampler1(s: &D3D12_STATIC_SAMPLER_DESC) -> D3D12_STATIC_SAMPLER_DESC1 {
    D3D12_STATIC_SAMPLER_DESC1 { Filter: s.Filter, AddressU: s.AddressU, AddressV: s.AddressV, AddressW: s.AddressW, MipLODBias: s.MipLODBias, MaxAnisotropy: s.MaxAnisotropy, ComparisonFunc: s.ComparisonFunc, BorderColor: s.BorderColor, MinLOD: s.MinLOD, MaxLOD: s.MaxLOD, ShaderRegister: s.ShaderRegister, RegisterSpace: s.RegisterSpace, ShaderVisibility: s.ShaderVisibility, Flags: D3D12_SAMPLER_FLAGS(0) }
}
fn sampler0(s: &D3D12_STATIC_SAMPLER_DESC1) -> D3D12_STATIC_SAMPLER_DESC {
    D3D12_STATIC_SAMPLER_DESC { Filter: s.Filter, AddressU: s.AddressU, AddressV: s.AddressV, AddressW: s.AddressW, MipLODBias: s.MipLODBias, MaxAnisotropy: s.MaxAnisotropy, ComparisonFunc: s.ComparisonFunc, BorderColor: s.BorderColor, MinLOD: s.MinLOD, MaxLOD: s.MaxLOD, ShaderRegister: s.ShaderRegister, RegisterSpace: s.RegisterSpace, ShaderVisibility: s.ShaderVisibility }
}

/// A description built from a `Signature` (`Signature::at`): `desc` points into the arrays
/// beside it, which do not move while the box lives.
pub(crate) struct Form {
    ranges1: Vec<Vec<D3D12_DESCRIPTOR_RANGE1>>,
    ranges0: Vec<Vec<D3D12_DESCRIPTOR_RANGE>>,
    params1: Vec<D3D12_ROOT_PARAMETER1>,
    params0: Vec<D3D12_ROOT_PARAMETER>,
    samplers0: Vec<D3D12_STATIC_SAMPLER_DESC>,
    samplers1: Vec<D3D12_STATIC_SAMPLER_DESC1>,
    pub desc: D3D12_VERSIONED_ROOT_SIGNATURE_DESC,
}
// A form is written once, when it is built, and only read after: its pointers are into its
// own arrays, which any thread may read.
unsafe impl Send for Form {}
unsafe impl Sync for Form {}

/// What a root-signature deserializer holds: the signature read from the bytes, and each
/// version's description of it, built at the first ask and kept for the reader's life (the
/// caller is given a pointer into it).
pub(crate) struct Reader {
    pub signature: Signature,
    forms: [std::sync::OnceLock<Result<Box<Form>, String>>; 3],
}

impl Reader {
    pub(crate) fn new(signature: Signature) -> Reader {
        Reader { signature, forms: Default::default() }
    }
    /// The description at version `want` (1, 2 or 3), or why it has none there.
    pub(crate) fn at(&self, want: u32) -> Result<&D3D12_VERSIONED_ROOT_SIGNATURE_DESC, String> {
        let slot = self.forms.get((want as usize).wrapping_sub(1)).ok_or_else(|| format!("root signature version {want:#x} is none Direct3D has"))?;
        slot.get_or_init(|| self.signature.at(want)).as_ref().map(|f| &f.desc).map_err(|e| e.clone())
    }
}

// ---- The container. ----

/// A DXBC container of `parts` (each its name and bytes), its digest written in.
pub(crate) fn container(parts: &[([u8; 4], &[u8])]) -> Vec<u8> {
    let head = 32 + 4 * parts.len();
    let total = head + parts.iter().map(|(_, b)| 8 + b.len()).sum::<usize>();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"DXBC");
    out.extend_from_slice(&[0; 16]);
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(parts.len() as u32).to_le_bytes());
    let mut at = head;
    for (_, b) in parts {
        out.extend_from_slice(&(at as u32).to_le_bytes());
        at += 8 + b.len();
    }
    for (name, b) in parts {
        out.extend_from_slice(name);
        out.extend_from_slice(&(b.len() as u32).to_le_bytes());
        out.extend_from_slice(b);
    }
    let d = digest(&out[20..]);
    out[4..20].copy_from_slice(&d);
    out
}

/// The part named `name` of the DXBC container `bytes`; None when it has none. An error when
/// the bytes are no container (the magic, the sizes, the parts' places) or its digest is not
/// the one of its bytes.
pub(crate) fn part(bytes: &[u8], name: [u8; 4]) -> Result<Option<&[u8]>, String> {
    let word = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    if bytes.len() < 32 || &bytes[..4] != b"DXBC" {
        return Err(format!("{} bytes that are no DXBC container", bytes.len()));
    }
    if word(24) != Some(bytes.len() as u32) {
        return Err(format!("a container that says it is {:?} bytes is given as {}", word(24), bytes.len()));
    }
    if bytes[4..20] != digest(&bytes[20..]) {
        return Err("the container's digest is not the one of its bytes".into());
    }
    let count = word(28).unwrap_or(0) as usize;
    for i in 0..count {
        let at = word(32 + 4 * i).ok_or("the container's part table runs past its end")? as usize;
        let (Some(head), Some(size)) = (bytes.get(at..at + 4), word(at + 4)) else { return Err(format!("part {i} at {at:#x} lies past the container's end")) };
        let body = bytes.get(at + 8..at + 8 + size as usize).ok_or_else(|| format!("part {i} of {size} bytes runs past the container's end"))?;
        if head == name {
            return Ok(Some(body));
        }
    }
    Ok(None)
}

/// The container's digest of `data` (all of the container after the digest): MD5's
/// compression over the whole 64-byte blocks, then a last one or two blocks laid out as
/// Direct3D lays them out. With fewer than 56 bytes left: the length in bits, the bytes left,
/// 0x80, zeros, and `2 x length + 1` in the last word. With 56 or more: the bytes left, 0x80,
/// zeros to the block's end, then a block of the length in bits, zeros, and `2 x length + 1`.
/// The four state words are the digest, little-endian.
pub(crate) fn digest(data: &[u8]) -> [u8; 16] {
    let len = data.len();
    let whole = len - len % 64;
    let left = &data[whole..];
    let bits = (len as u32).wrapping_mul(8);
    let last = (len as u32).wrapping_mul(2) | 1;
    let mut tail = Vec::with_capacity(128);
    if left.len() < 56 {
        tail.extend_from_slice(&bits.to_le_bytes());
        tail.extend_from_slice(left);
        tail.push(0x80);
        tail.resize(60, 0);
    } else {
        tail.extend_from_slice(left);
        tail.push(0x80);
        tail.resize(64, 0);
        tail.extend_from_slice(&bits.to_le_bytes());
        tail.resize(124, 0);
    }
    tail.extend_from_slice(&last.to_le_bytes());
    let mut state = [0x6745_2301u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    for block in data[..whole].chunks_exact(64).chain(tail.chunks_exact(64)) {
        md5_block(&mut state, block);
    }
    let mut out = [0u8; 16];
    for (o, s) in out.chunks_exact_mut(4).zip(state) {
        o.copy_from_slice(&s.to_le_bytes());
    }
    out
}

/// MD5's compression of one 64-byte block into the state (RFC 1321, section 3.4).
pub(crate) fn md5_block(state: &mut [u32; 4], block: &[u8]) {
    // The per-step shift amounts, by round, and the sine table's constants.
    const SHIFT: [[u32; 4]; 4] = [[7, 12, 17, 22], [5, 9, 14, 20], [4, 11, 16, 23], [6, 10, 15, 21]];
    // K[i] is the integer part of 2^32 x |sin(i + 1)|, as the RFC defines it.
    static K: std::sync::OnceLock<[u32; 64]> = std::sync::OnceLock::new();
    let table = K.get_or_init(|| std::array::from_fn(|i| ((i as f64 + 1.0).sin().abs() * 4_294_967_296.0) as u32));
    let k = |i: usize| table[i];
    let x: Vec<u32> = block.chunks_exact(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect();
    let [mut a, mut b, mut c, mut d] = *state;
    for i in 0..64 {
        let (f, g) = match i / 16 {
            0 => ((b & c) | (!b & d), i),
            1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
            2 => (b ^ c ^ d, (3 * i + 5) % 16),
            _ => (c ^ (b | !d), (7 * i) % 16),
        };
        let t = a.wrapping_add(f).wrapping_add(k(i)).wrapping_add(x[g]).rotate_left(SHIFT[i / 16][i % 4]);
        a = d;
        d = c;
        c = b;
        b = b.wrapping_add(t);
    }
    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
}
