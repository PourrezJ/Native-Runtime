//! A finished DXIL module (`Shader` after its clean-up, before its bitcode is written) as a
//! SPIR-V module: the same function, value for value.
//!
//! The lowering's instructions are LLVM's (binary operations, casts, compares, selects, joins,
//! loads and stores through pointers to group-shared or private arrays, atomics) and calls of
//! `dx.op` functions, each named by its opcode (the first argument). The LLVM instructions map
//! one to one onto SPIR-V's; each `dx.op` call becomes the SPIR-V that does what DXIL's
//! specification says that opcode does, on the bindings of `super` (module notes there). An
//! opcode or a value kind this file does not write fails the conversion by name; nothing is
//! approximated.
//!
//! Values: every `i32` is SPIR-V's 32-bit unsigned integer (SPIR-V's integer instructions do
//! not care about a type's sign, and those that do name it), `i1` is `bool`, `i64` the 64-bit
//! unsigned integer, `float` and `double` themselves. A call returning a DXIL structure (a
//! buffer load's four channels and status, a constant buffer row) is kept as its fields, which
//! `extractvalue` reads; such a structure used any other way fails by name.

use std::collections::HashMap;

use super::super::bitcode::{Bin, Cast, Const, Module, Op, Rmw, Term, Ty, TypeDef, V, for_each_operand, pred};
use super::super::container::SigElement;
use super::super::shader::{ROOT_CBV_SPACE, SAMPLER_SPACE, Shader, USER_DATA_SPACE};
use super::cfg::{self, Merge, PTy, PVal};
use super::words::{Builder, Type, builtin, cap, class, deco, exec, glsl, inst, mem, op};
use super::{binding, set};

type R<T> = Result<T, String>;

/// The stages written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    Vertex,
    Pixel,
    Compute,
    /// A mesh program (VK_EXT_mesh_shader): per-vertex and per-primitive outputs as arrays.
    Mesh,
    /// A geometry program: triangles in (each input an array over the three vertices), triangle
    /// strips out, its outputs as a vertex program's.
    Geometry,
}

/// A field of a structure a call returned: its value, or why there is none.
#[derive(Debug, Clone, Copy)]
enum Field {
    Id(u32),
    No(&'static str),
}

/// What a handle names.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Res {
    UserData,
    RootCbv(u8),
    RootSrv(u8),
    RootUav(u8),
    /// Immediate sampler `s<n>`.
    Static(u32),
    /// A descriptor heap entry: the index (its id is taken where the handle is used, which the
    /// structuriser may have given a join of its own), whether a sampler, whether it may differ
    /// between lanes.
    Heap { index: V, sampler: bool, nonuniform: bool },
}

#[derive(Debug, Clone, Copy)]
struct Handle {
    res: Res,
    /// `annotateHandle`'s two property words (DXIL's `ResourceProperties`).
    props: Option<(u32, u32)>,
}

/// DXIL resource kinds (the low byte of the first property word).
mod kind {
    pub const TEXTURE_1D: u32 = 1;
    pub const TEXTURE_2D: u32 = 2;
    pub const TEXTURE_2D_MS: u32 = 3;
    pub const TEXTURE_3D: u32 = 4;
    pub const TEXTURE_CUBE: u32 = 5;
    pub const TEXTURE_1D_ARRAY: u32 = 6;
    pub const TEXTURE_2D_ARRAY: u32 = 7;
    pub const TEXTURE_2D_MS_ARRAY: u32 = 8;
    pub const TEXTURE_CUBE_ARRAY: u32 = 9;
    pub const TYPED_BUFFER: u32 = 10;
    pub const RAW_BUFFER: u32 = 11;
    pub const STRUCTURED_BUFFER: u32 = 12;
    pub const CBUFFER: u32 = 13;
}

/// An image's shape as SPIR-V declares it, from a DXIL texture kind: (dim, arrayed,
/// multisampled, the heap binding's shape number, coordinates).
fn image_shape(k: u32) -> Option<(u32, u32, u32, u32, u32)> {
    // SPIR-V dims: 0 1D, 1 2D, 2 3D, 3 Cube, 5 Buffer.
    Some(match k {
        kind::TEXTURE_1D => (0, 0, 0, binding::SHAPE_1D, 1),
        kind::TEXTURE_1D_ARRAY => (0, 1, 0, binding::SHAPE_1D_ARRAY, 2),
        kind::TEXTURE_2D => (1, 0, 0, binding::SHAPE_2D, 2),
        kind::TEXTURE_2D_ARRAY => (1, 1, 0, binding::SHAPE_2D_ARRAY, 3),
        kind::TEXTURE_2D_MS => (1, 0, 1, binding::SHAPE_2D_MS, 2),
        kind::TEXTURE_2D_MS_ARRAY => (1, 1, 1, binding::SHAPE_2D_MS_ARRAY, 3),
        kind::TEXTURE_3D => (2, 0, 0, binding::SHAPE_3D, 3),
        kind::TEXTURE_CUBE => (3, 0, 0, binding::SHAPE_CUBE, 3),
        kind::TEXTURE_CUBE_ARRAY => (3, 1, 0, binding::SHAPE_CUBE_ARRAY, 4),
        _ => return None,
    })
}

/// The element type of a texture or typed buffer from the second property word: 0 float,
/// 1 unsigned, 2 signed (DXIL component types: 4 i32, 5 u32, 9 f32, the normalised float forms
/// 11-14 read as float).
fn sampled_kind(props1: u32) -> Option<u32> {
    match props1 & 0xFF {
        9 | 11..=14 => Some(0),
        5 => Some(1),
        4 => Some(2),
        _ => None,
    }
}

/// An interface variable of a signature element: its pointer, the type of one channel (and
/// whether that is signed), how many channels, whether it is an array of one (the sample
/// mask), and how a read converts (a built-in that is no plain copy).
#[derive(Debug, Clone, Copy)]
struct Io {
    var: u32,
    scalar: u32,
    signed: bool,
    cols: u32,
    array: bool,
    read: Read,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    Plain,
    /// `SV_Position` in a pixel program: w is 1 / FragCoord.w.
    FragCoord,
    /// `SV_IsFrontFace`: all bits set when front facing.
    FrontFace,
    /// `SV_VertexID`, `SV_InstanceID`: less the draw's base (this variable is the base's).
    LessBase(u32),
    /// A geometry program's clip or cull distance element: its channels from this entry of the
    /// kind's built-in array (`distance_slot`), per vertex.
    Distance(u32),
}

pub(crate) struct Conv<'a> {
    s: &'a Shader,
    m: &'a Module,
    pub b: Builder,
    stage: Stage,
    ids: HashMap<V, u32>,
    synth: HashMap<usize, u32>,
    /// The node being written is a copy: the values it defines get new ids.
    copying: bool,
    /// What the node being written reads for a value instead (`cfg::Plan::rename`).
    renamed: HashMap<V, PVal>,
    aggs: HashMap<V, Vec<Field>>,
    handles: HashMap<V, Handle>,
    types: HashMap<u32, u32>,
    interface: Vec<u32>,
    inputs: HashMap<usize, Io>,
    outputs: HashMap<usize, Io>,
    builtins: HashMap<(u32, u32), u32>,
    resources: HashMap<(u32, u32, u32), u32>,
    globals: HashMap<u32, u32>,
    /// The function's words.
    f: Vec<u32>,
    /// The label the next instruction is in.
    label: u32,
    pub ops_used: Vec<(u32, String)>,
    depth_mode: Option<u32>,
    stencil: bool,
    /// Pixel inputs read per vertex (`attributeAtVertex`) anywhere in the program.
    per_vertex: Vec<usize>,
    /// A mesh program's per-vertex block holding the position.
    mesh_position: Option<u32>,
    /// Clip and cull distance outputs (by output key): (the member of the mesh per-vertex block
    /// holding them, 0 outside mesh programs; their first entry in the built-in array).
    distance_at: HashMap<usize, (u32, u32)>,
    /// Heap buffer arrays: the pointer type to one of their blocks.
    block_pointers: HashMap<u32, u32>,
    /// The Vulkan memory model (`uav_exchange`): the scope its per-access operations name.
    vmm: Option<u32>,
    /// A conversion to 16-bit floats relies on RoundingModeRTE (written at the entry point).
    rte16: bool,
}

/// A view the program may write (a root UAV, or a heap view with the UAV bit).
fn writable_view(h: Handle) -> bool {
    matches!(h.res, Res::RootUav(_)) || h.props.is_some_and(|p| p.0 & 0x1000 != 0)
}

/// Converts a finished DXIL module to SPIR-V words.
pub(crate) fn convert(s: &Shader) -> R<Vec<u32>> {
    let mut c = Conv::new(s)?;
    c.run()?;
    if let Some(lanes) = s.wave_size {
        c.b.wave(lanes);
    }
    Ok(c.b.words())
}

/// The dx.op opcodes (and names) a finished module calls, each once, in first-use order.
#[cfg(test)]
pub(crate) fn ops_of(m: &Module) -> Vec<(u32, String)> {
    let mut out: Vec<(u32, String)> = Vec::new();
    for block in &m.blocks {
        for &i in &block.body {
            if let Op::Call(f, args) = &m.insts[i as usize].op {
                let name = &m.funcs[*f as usize].name;
                let code = args.first().and_then(|&a| m.int_value(a)).unwrap_or(-1) as u32;
                if name.starts_with("dx.op.") && !out.iter().any(|(c, n)| *c == code && n == name) {
                    out.push((code, name.clone()));
                }
            }
        }
    }
    out
}

/// Where the clip (`kind` 6) or cull (7) distance element of semantic index `index` sits in its
/// built-in array: the elements of that kind in `sig` in semantic-index order, each its
/// channels: (its first entry, the entries of all).
pub(crate) fn distance_slot(sig: &[SigElement], kind: u8, index: u32) -> (u32, u32) {
    let mut els: Vec<&SigElement> = sig.iter().filter(|x| x.kind == kind).collect();
    els.sort_by_key(|x| x.index);
    let (mut base, mut total) = (0, 0);
    for x in els {
        if x.index == index {
            base = total;
        }
        total += u32::from(x.cols.max(1));
    }
    (base, total)
}

impl<'a> Conv<'a> {
    fn new(s: &'a Shader) -> R<Self> {
        let stage = if s.mesh.is_some() && !s.mesh_twin {
            if s.mesh.is_some_and(|m| m.topology != 2) {
                return Err("a mesh program of lines (only triangles are written)".into());
            }
            Stage::Mesh
        } else if s.geometry.is_some() {
            Stage::Geometry
        } else if s.threads.is_some() {
            Stage::Compute
        } else if s.pixel {
            Stage::Pixel
        } else {
            Stage::Vertex
        };
        Ok(Conv {
            s,
            m: &s.m,
            b: Builder::new(),
            stage,
            ids: HashMap::new(),
            synth: HashMap::new(),
            copying: false,
            renamed: HashMap::new(),
            aggs: HashMap::new(),
            handles: HashMap::new(),
            types: HashMap::new(),
            interface: Vec::new(),
            inputs: HashMap::new(),
            outputs: HashMap::new(),
            builtins: HashMap::new(),
            resources: HashMap::new(),
            globals: HashMap::new(),
            f: Vec::new(),
            label: 0,
            ops_used: Vec::new(),
            depth_mode: None,
            stencil: false,
            per_vertex: Vec::new(),
            mesh_position: None,
            distance_at: HashMap::new(),
            block_pointers: HashMap::new(),
            vmm: None,
            rte16: false,
        })
    }

    /// Whether the program's threads hand each other what they write to its views across a
    /// memory barrier (`barrier` with a device or group-visible memory fence): then the module
    /// takes the Vulkan memory model, and each view access is made available (a write) or
    /// visible (a read) at the widest of those barriers' scopes. Under the GLSL memory model
    /// only a `Coherent` view is visible to the group's other threads after a barrier, and RADV
    /// keeps no such qualifier on a texel buffer's loads: a group of 1,024 threads runs on both
    /// compute units of a work-group processor, each with its own cache, and a thread read the
    /// line its unit had cached before another unit's thread wrote it (the face network's
    /// FormulaOperation read 0 or an old value in 1 of 10 of its results, l-fo2). On the
    /// console the group's waves share one cache and the title's program needs nothing more.
    fn uav_exchange(&self) -> Option<u32> {
        let mut scope = None;
        for blk in &self.m.blocks {
            for &i in &blk.body {
                if let Op::Call(_, args) = &self.m.insts[i as usize].op
                    && args.len() > 1
                    && self.m.int_value(args[0]) == Some(80)
                    && let Some(flags) = self.m.int_value(args[1])
                    && flags & 6 != 0
                {
                    scope = Some(if flags & 2 != 0 || scope == Some(mem::DEVICE) { mem::DEVICE } else { mem::WORKGROUP });
                }
            }
        }
        scope
    }

    /// The image operands that order a view read (`write` false) or write with the other
    /// threads' accesses under the memory model (none outside it), after `mask`'s own operands.
    fn texel_ops(&mut self, write: bool, mask: u32, own: &[u32]) -> Vec<u32> {
        let Some(scope) = self.vmm else {
            return if mask == 0 { vec![] } else { std::iter::once(mask).chain(own.iter().copied()).collect() };
        };
        let m = mask | mem::NON_PRIVATE_TEXEL | if write { mem::MAKE_TEXEL_AVAILABLE } else { mem::MAKE_TEXEL_VISIBLE };
        let sc = self.u32c(scope);
        std::iter::once(m).chain(own.iter().copied()).chain([sc]).collect()
    }

    /// The memory operands of a load (`store` false) or store through a view's pointer under
    /// the memory model (none outside it).
    fn pointer_ops(&mut self, store: bool) -> Vec<u32> {
        let Some(scope) = self.vmm else { return vec![] };
        let sc = self.u32c(scope);
        vec![mem::NON_PRIVATE_POINTER | if store { mem::MAKE_POINTER_AVAILABLE } else { mem::MAKE_POINTER_VISIBLE }, sc]
    }

    // ---- types and values ----

    fn ty(&mut self, t: Ty) -> R<u32> {
        if let Some(&id) = self.types.get(&t.0) {
            return Ok(id);
        }
        let id = match self.m.types[t.0 as usize].clone() {
            TypeDef::Void => self.b.void(),
            TypeDef::Int(1) => self.b.bool(),
            TypeDef::Int(32) => self.b.u32(),
            TypeDef::Int(64) => {
                self.b.capability(cap::INT64);
                self.b.ty(Type::Int(64, false))
            }
            TypeDef::Int(n) => return Err(format!("a {n}-bit integer value")),
            TypeDef::Float => self.b.f32(),
            TypeDef::Double => {
                self.b.capability(cap::FLOAT64);
                self.b.ty(Type::Float(64))
            }
            TypeDef::Array(n, e) => {
                let e = self.ty(e)?;
                let n = self.b.const_u32(n);
                self.b.ty(Type::Array(e, n, None))
            }
            TypeDef::Ptr(to, space) => {
                let class = match space {
                    0 => class::PRIVATE,
                    3 => class::WORKGROUP,
                    s => return Err(format!("a pointer in address space {s}")),
                };
                let to = self.ty(to)?;
                self.b.pointer(class, to)
            }
            TypeDef::Struct(name, _) => return Err(format!("a structure value ({})", name.unwrap_or_default())),
            TypeDef::Func(..) => return Err("a function value".into()),
        };
        self.types.insert(t.0, id);
        Ok(id)
    }

    fn type_of(&self, v: V) -> Ty {
        self.m.type_of(v)
    }

    fn is_float(&self, t: Ty) -> bool {
        matches!(self.m.types[t.0 as usize], TypeDef::Float | TypeDef::Double)
    }

    fn is_bool(&self, t: Ty) -> bool {
        self.m.types[t.0 as usize] == TypeDef::Int(1)
    }

    fn bits(&self, t: Ty) -> u32 {
        match self.m.types[t.0 as usize] {
            TypeDef::Int(n) => n,
            TypeDef::Float => 32,
            TypeDef::Double => 64,
            _ => 0,
        }
    }

    /// The id of a value: a constant (made on first use), a global, an instruction's result
    /// (an id made ahead of its definition where a join reads it first).
    fn val(&mut self, v: V) -> R<u32> {
        match v {
            V::Const(i) => self.constant(i),
            V::Global(g) => self.global(g),
            V::Inst(_) => {
                if let Some(&r) = self.renamed.get(&v)
                    && r != PVal::Orig(v)
                {
                    let ty = self.ty(self.type_of(v))?;
                    return self.pval(r, ty);
                }
                if self.aggs.contains_key(&v) {
                    return Err("a DXIL structure used whole".into());
                }
                if self.handles.contains_key(&v) {
                    return Err("a resource handle used as a value".into());
                }
                if let Some(&id) = self.ids.get(&v) {
                    return Ok(id);
                }
                let id = self.b.id();
                self.ids.insert(v, id);
                Ok(id)
            }
            V::Func(_) => Err("a function used as a value".into()),
        }
    }

    /// The id an instruction's result is defined with.
    fn def(&mut self, v: V) -> u32 {
        if !self.copying
            && let Some(&id) = self.ids.get(&v)
        {
            return id;
        }
        let id = self.b.id();
        self.ids.insert(v, id);
        id
    }

    fn constant(&mut self, i: u32) -> R<u32> {
        let (t, c) = self.m.consts[i as usize].clone();
        let ty = self.ty(t)?;
        Ok(match c {
            Const::Undef => self.b.undef(ty),
            Const::Int(x) => match self.m.types[t.0 as usize] {
                TypeDef::Int(1) => self.b.const_bool(x != 0),
                TypeDef::Int(32) => self.b.constant(ty, &[x as u32]),
                TypeDef::Int(64) => self.b.constant(ty, &[x as u32, (x as u64 >> 32) as u32]),
                _ => return Err("an integer constant of an unwritten width".into()),
            },
            Const::Float(bits) => match self.m.types[t.0 as usize] {
                TypeDef::Float => self.b.constant(ty, &[bits]),
                _ => return Err("a double constant".into()),
            },
            Const::Aggregate(parts) => {
                let mut ids = Vec::new();
                for p in parts {
                    ids.push(self.constant(p)?);
                }
                self.b.constant_composite(ty, &ids)
            }
        })
    }

    /// A module global: group-shared memory, a thread's own variable, a constant table.
    fn global(&mut self, g: u32) -> R<u32> {
        if let Some(&id) = self.globals.get(&g) {
            return Ok(id);
        }
        let gl = &self.m.globals[g as usize];
        let (ty, space, init, writable, name) = (gl.ty, gl.space, gl.init, gl.writable, gl.name.clone());
        let ptr = self.ty(self.m.globals[g as usize].ptr)?;
        let class = if space == 3 { class::WORKGROUP } else { class::PRIVATE };
        let _ = self.ty(ty)?;
        let init = match init {
            Some(i) if !writable => Some(self.constant(i)?),
            _ => None,
        };
        let id = self.b.variable(ptr, class, init);
        self.b.name(id, &name);
        self.interface.push(id);
        self.globals.insert(g, id);
        Ok(id)
    }

    fn u32c(&mut self, v: u32) -> u32 {
        self.b.const_u32(v)
    }

    fn f32c(&mut self, v: f32) -> u32 {
        self.b.const_f32(v.to_bits())
    }

    /// Writes an instruction with a result of type `ty`; its id.
    fn emit(&mut self, opcode: u16, ty: u32, operands: &[u32]) -> u32 {
        let id = self.b.id();
        self.emit_to(id, opcode, ty, operands);
        id
    }

    /// Every instruction with a result is written here. A float add, subtract, multiply,
    /// divide or remainder is decorated NoContraction: the console's code rounds each of its
    /// operations as written (a `v_mad_f32` is a rounded product, then a rounded sum; a fused
    /// one is its own `v_fma_f32`, written as GLSL's Fma), and SPIR-V without the decoration
    /// lets the card's compiler fuse a multiply and an add into one rounding wherever it likes.
    /// It does so differently in two programs that compute the same position (a depth-only pass
    /// and the colour pass after it): the depths then differ in their last bits and the colour
    /// pass's depth test fails in scattered patches, which stay unwritten (the characters'
    /// black blotches: the depth-only pass and the G-buffer pass of the skinned peds).
    fn emit_to(&mut self, id: u32, opcode: u16, ty: u32, operands: &[u32]) {
        let mut ops = vec![ty, id];
        ops.extend_from_slice(operands);
        inst(&mut self.f, opcode, &ops);
        if matches!(opcode, op::F_ADD | op::F_SUB | op::F_MUL | op::F_DIV | op::F_REM) {
            self.b.decorate(id, deco::NO_CONTRACTION, &[]);
        }
    }

    fn void(&mut self, opcode: u16, operands: &[u32]) {
        inst(&mut self.f, opcode, operands);
    }

    fn ext(&mut self, which: u32, ty: u32, args: &[u32]) -> u32 {
        let g = self.b.glsl();
        let mut ops = vec![g, which];
        ops.extend_from_slice(args);
        self.emit(op::EXT_INST, ty, &ops)
    }

    fn label_now(&mut self, id: u32) {
        inst(&mut self.f, op::LABEL, &[id]);
        self.label = id;
    }

    /// An integer argument that must be a constant.
    fn int_arg(&self, v: V, what: &'static str) -> R<i64> {
        self.m.int_value(v).ok_or_else(|| format!("{what} that is not a constant"))
    }

    fn is_undef(&self, v: V) -> bool {
        matches!(v, V::Const(i) if self.m.consts[i as usize].1 == Const::Undef)
    }

    // ---- the module ----

    fn run(&mut self) -> R<()> {
        self.b.capability(cap::SHADER);
        if self.stage == Stage::Geometry {
            self.b.capability(cap::GEOMETRY);
        }
        if self.stage == Stage::Mesh {
            self.b.extension("SPV_EXT_mesh_shader");
            self.b.capability(cap::MESH_SHADING);
        }
        self.vmm = self.uav_exchange();
        if self.vmm.is_some() {
            self.b.capability(cap::VULKAN_MEMORY_MODEL);
            self.b.capability(cap::VULKAN_MEMORY_MODEL_DEVICE_SCOPE);
            self.b.memory_model(0, 3);
        } else {
            self.b.memory_model(0, 1);
        }
        let void = self.b.void();
        let fnty = self.b.ty(Type::Function(void, vec![]));
        let main = self.b.id();
        self.b.name(main, "main");

        // The pixel inputs read per vertex, whatever reads them first.
        for blk in &self.m.blocks {
            for &i in &blk.body {
                if let Op::Call(_, args) = &self.m.insts[i as usize].op
                    && args.len() > 1
                    && self.m.int_value(args[0]) == Some(137)
                    && let Some(id) = self.m.int_value(args[1])
                    && !self.per_vertex.contains(&(id as usize))
                {
                    self.per_vertex.push(id as usize);
                }
            }
        }
        // The blocks, laid out as structured control flow.
        let live = self.m.live();
        let n = self.m.blocks.len();
        let mut succ = Vec::with_capacity(n);
        let mut phis = Vec::with_capacity(n);
        let mut copyable = Vec::with_capacity(n);
        // Where each instruction is defined, whether its value can be joined, and what each
        // block reads from others (a heap handle read as its index, which is what its use takes).
        let mut def_of = vec![usize::MAX; self.m.insts.len()];
        for (b, blk) in self.m.blocks.iter().enumerate() {
            for &i in blk.phis.iter().chain(&blk.body) {
                def_of[i as usize] = b;
            }
        }
        let joinable: Vec<bool> = self.m.insts.iter().map(|ins| matches!(self.m.types[ins.ty.0 as usize], TypeDef::Int(1 | 32 | 64) | TypeDef::Float | TypeDef::Double)).collect();
        let mut uses: Vec<Vec<V>> = vec![Vec::new(); n];
        for (b, blk) in self.m.blocks.iter().enumerate() {
            let read = |v: V, uses: &mut Vec<Vec<V>>| {
                if let Some(V::Inst(i)) = self.read_of(v)
                    && def_of[i as usize] != b
                    && !uses[b].contains(&V::Inst(i))
                {
                    uses[b].push(V::Inst(i));
                }
            };
            for &i in &blk.body {
                for_each_operand(&self.m.insts[i as usize].op, |v| read(v, &mut uses));
            }
            if let Some(Term::CondBr(c, ..)) = blk.term {
                read(c, &mut uses);
            }
        }
        for blk in &self.m.blocks {
            succ.push(match blk.term {
                Some(Term::Br(t)) => vec![t],
                Some(Term::CondBr(_, t, f)) => vec![t, f],
                _ => vec![],
            });
            let mut ps = Vec::new();
            for &i in &blk.phis {
                if !live[i as usize] {
                    continue;
                }
                let Op::Phi(inc) = &self.m.insts[i as usize].op else { unreachable!("a phi") };
                ps.push((i, inc.clone()));
            }
            copyable.push(ps.is_empty() && blk.body.len() <= 2 && matches!(blk.term, Some(Term::Ret)));
            phis.push(ps);
        }
        for (b, blk) in self.m.blocks.iter().enumerate() {
            if blk.term.is_none() && !blk.body.is_empty() {
                return Err(format!("block {b} has no terminator"));
            }
        }
        let plan = cfg::plan(&cfg::Input { succ, phis, copyable, def_of, joinable, uses })?;
        let heads: HashMap<usize, u32> = plan.order.iter().map(|&k| (k, self.b.id())).collect();
        let mut tails: HashMap<usize, u32> = HashMap::new();
        // (word index of a join's parent label, the node whose last label goes there)
        let mut patches: Vec<(usize, usize)> = Vec::new();

        inst(&mut self.f, op::FUNCTION, &[void, main, 0, fnty]);
        for &k in &plan.order {
            let node = plan.nodes[k].clone();
            self.label_now(heads[&k]);
            for phi in &node.phis {
                let ty = match phi.ty {
                    PTy::Of(i) => {
                        let t = self.m.insts[i as usize].ty;
                        self.ty(t)?
                    }
                    PTy::Selector => self.b.u32(),
                };
                let id = match phi.key {
                    PVal::Orig(v) => self.def(v),
                    PVal::Synth(s) => self.synth_id(s),
                    _ => return Err("a join that is no value".into()),
                };
                let mut ops = vec![ty, id];
                for &(v, from) in &phi.incoming {
                    let vid = self.pval(v, ty)?;
                    ops.push(vid);
                    patches.push((self.f.len() + 1 + ops.len(), from));
                    ops.push(0);
                }
                inst(&mut self.f, op::PHI, &ops);
            }
            // (A join's incoming values are the predecessors' own, rewritten in the plan where
            // renamed; the block's instructions and branch read the renames.)
            self.renamed = plan.rename.iter().filter(|((at, _), _)| *at == k).map(|(&(_, v), &r)| (v, r)).collect();
            self.copying = node.copy;
            let mut cond = None;
            if let Some(b) = node.content {
                let body = self.m.blocks[b].body.clone();
                for i in body {
                    self.inst(V::Inst(i))?;
                }
                if let Some(Term::CondBr(c, ..)) = self.m.blocks[b].term {
                    cond = Some(self.val(c)?);
                }
            }
            if let Some((sel, k)) = node.test {
                let u = self.b.u32();
                let s = self.pval(sel, u)?;
                let kk = self.u32c(k);
                let bool_t = self.b.bool();
                cond = Some(self.emit(op::I_EQUAL, bool_t, &[s, kk]));
            }
            self.copying = false;
            self.renamed.clear();
            match node.merge {
                Merge::None => {}
                Merge::Selection(m) => self.void(op::SELECTION_MERGE, &[heads[&m], 0]),
                Merge::Loop(m, c) => self.void(op::LOOP_MERGE, &[heads[&m], heads[&c], 0]),
            }
            match node.succ[..] {
                [] if node.content.is_some() => self.void(op::RETURN, &[]),
                [] => self.void(op::UNREACHABLE, &[]),
                [t] => self.void(op::BRANCH, &[heads[&t]]),
                [t, f] => {
                    let c = cond.ok_or("a two-way branch without its condition")?;
                    self.void(op::BRANCH_CONDITIONAL, &[c, heads[&t], heads[&f]]);
                }
                _ => return Err("a block with more than two successors".into()),
            }
            tails.insert(k, self.label);
        }
        inst(&mut self.f, op::FUNCTION_END, &[]);
        for (at, from) in patches {
            self.f[at] = *tails.get(&from).ok_or("a join from a block not written")?;
        }

        // The entry point, its modes, and the function.
        let model = match self.stage {
            Stage::Vertex => exec::VERTEX,
            Stage::Geometry => exec::GEOMETRY,
            Stage::Pixel => exec::FRAGMENT,
            Stage::Compute => exec::GL_COMPUTE,
            Stage::Mesh => exec::MESH,
        };
        let interface = self.interface.clone();
        self.b.entry_point(model, main, "main", &interface);
        match self.stage {
            Stage::Pixel => {
                self.b.execution_mode(main, exec::ORIGIN_UPPER_LEFT, &[]);
                if self.s.flags & super::super::shader::flags::EARLY_DEPTH_STENCIL != 0 {
                    self.b.execution_mode(main, exec::EARLY_FRAGMENT_TESTS, &[]);
                }
                if let Some(m) = self.depth_mode {
                    self.b.execution_mode(main, exec::DEPTH_REPLACING, &[]);
                    if m != exec::DEPTH_REPLACING {
                        self.b.execution_mode(main, m, &[]);
                    }
                }
                if self.stencil {
                    self.b.execution_mode(main, exec::STENCIL_REF_REPLACING, &[]);
                }
            }
            Stage::Compute => {
                let t = self.s.threads.unwrap_or([1, 1, 1]);
                self.b.execution_mode(main, exec::LOCAL_SIZE, &t);
            }
            Stage::Mesh => {
                let t = self.s.threads.unwrap_or([1, 1, 1]);
                let m = self.s.mesh.ok_or("a mesh program without its maxima")?;
                self.b.execution_mode(main, exec::LOCAL_SIZE, &t);
                self.b.execution_mode(main, exec::OUTPUT_VERTICES, &[m.max_vertices]);
                self.b.execution_mode(main, exec::OUTPUT_PRIMITIVES, &[m.max_primitives]);
                self.b.execution_mode(main, exec::OUTPUT_TRIANGLES, &[]);
            }
            Stage::Geometry => {
                let g = self.s.geometry.ok_or("a geometry program without its state")?;
                self.b.execution_mode(main, exec::TRIANGLES, &[]);
                self.b.execution_mode(main, exec::INVOCATIONS, &[1]);
                self.b.execution_mode(main, exec::OUTPUT_TRIANGLE_STRIP, &[]);
                self.b.execution_mode(main, exec::OUTPUT_VERTICES, &[g.max_vertices]);
            }
            Stage::Vertex => {}
        }
        // A conversion to 16-bit floats that relies on the host's rounding to nearest even
        // (opcode 130 for a host of `fp16_rte`): RoundingModeRTE declared for 16-bit floats, and
        // for 32 and 64 bits as well (the console's own rounding of those too), so that every
        // reading of the mode's target width for a conversion between widths and every
        // `roundingModeIndependence` a card reports (RADV's: one mode for 16 and 64 bits) takes
        // the module. The card must offer all three (`shaderRoundingModeRTEFloat16/32/64`):
        // the runtime checks that at pipeline creation (facade's `pipelines::offered`).
        if self.rte16 {
            self.b.capability(cap::ROUNDING_MODE_RTE);
            for width in [16, 32, 64] {
                self.b.execution_mode(main, exec::ROUNDING_MODE_RTE, &[width]);
            }
        }
        let f = std::mem::take(&mut self.f);
        self.b.function(&f);
        Ok(())
    }

    /// The id of a join's value (or a renamed read's) of type `ty`.
    fn pval(&mut self, v: PVal, ty: u32) -> R<u32> {
        Ok(match v {
            PVal::Orig(v) => self.val(v)?,
            PVal::Synth(s) => self.synth_id(s),
            PVal::Undef => self.b.undef(ty),
            PVal::Const(k) => self.u32c(k),
        })
    }

    /// What a block's read of `v` takes from where it is defined: a heap handle's index (the
    /// handle itself is no value; its use takes the index's id), nothing for a handle to a
    /// binding, else `v`.
    fn read_of(&self, v: V) -> Option<V> {
        let mut v = v;
        for _ in 0..8 {
            let V::Inst(i) = v else { return Some(v) };
            let Op::Call(_, args) = &self.m.insts[i as usize].op else { return Some(v) };
            match args.first().and_then(|&a| self.m.int_value(a)) {
                Some(218) if args.len() > 1 => return Some(args[1]),
                Some(216) if args.len() > 1 => v = args[1],
                Some(217) => return None,
                _ => return Some(v),
            }
        }
        Some(v)
    }

    fn synth_id(&mut self, s: usize) -> u32 {
        if let Some(&id) = self.synth.get(&s) {
            return id;
        }
        let id = self.b.id();
        self.synth.insert(s, id);
        id
    }

    // ---- LLVM instructions ----

    fn inst(&mut self, v: V) -> R<()> {
        let V::Inst(i) = v else { unreachable!() };
        let ins = self.m.insts[i as usize].clone();
        match ins.op {
            Op::Bin(o, a, b) => self.bin(v, ins.ty, o, a, b),
            Op::Cast(o, a) => self.cast(v, ins.ty, o, a),
            Op::Cmp(p, a, b) => self.cmp(v, p, a, b),
            Op::Select(c, t, f) => {
                if !matches!(self.m.types[ins.ty.0 as usize], TypeDef::Int(_) | TypeDef::Float | TypeDef::Double) {
                    return Err("a select of a structure or pointer".into());
                }
                let ty = self.ty(ins.ty)?;
                let (c, t, f) = (self.val(c)?, self.val(t)?, self.val(f)?);
                let id = self.def(v);
                self.emit_to(id, op::SELECT, ty, &[c, t, f]);
                Ok(())
            }
            Op::Extract(agg, k) => {
                let field = self.aggs.get(&agg).and_then(|f| f.get(k as usize).copied()).ok_or("a field of a structure that is not a call's result")?;
                match field {
                    Field::Id(id) => {
                        // The field's value is the instruction's (an id given ahead of time is
                        // made a copy of it).
                        if let Some(&pre) = self.ids.get(&v)
                            && !self.copying
                        {
                            let ty = self.ty(ins.ty)?;
                            self.emit_to(pre, op::COPY_OBJECT, ty, &[id]);
                        } else {
                            self.ids.insert(v, id);
                        }
                        Ok(())
                    }
                    Field::No(why) => Err(why.into()),
                }
            }
            Op::Call(f, args) => self.call(v, ins.ty, f, &args),
            Op::Phi(_) => Err("a join in a block's body".into()),
            Op::Gep(_, p, idx) => {
                if idx.len() != 2 || self.m.int_value(idx[0]) != Some(0) {
                    return Err("an address computation other than an array element".into());
                }
                let ty = self.ty(ins.ty)?;
                let (p, k) = (self.val(p)?, self.val(idx[1])?);
                let id = self.def(v);
                self.emit_to(id, op::ACCESS_CHAIN, ty, &[p, k]);
                Ok(())
            }
            Op::Load(p) => {
                let ty = self.ty(ins.ty)?;
                let shared = self.scope_of(p) == mem::WORKGROUP;
                let p = self.val(p)?;
                let id = self.def(v);
                // (group-shared memory under the memory model: ordered by the barriers)
                let mut ops = vec![p];
                if shared && self.vmm.is_some() {
                    ops.push(mem::NON_PRIVATE_POINTER);
                }
                self.emit_to(id, op::LOAD, ty, &ops);
                Ok(())
            }
            Op::Store(p, x) => {
                let shared = self.scope_of(p) == mem::WORKGROUP;
                let (p, x) = (self.val(p)?, self.val(x)?);
                let mut ops = vec![p, x];
                if shared && self.vmm.is_some() {
                    ops.push(mem::NON_PRIVATE_POINTER);
                }
                self.void(op::STORE, &ops);
                Ok(())
            }
            Op::AtomicRmw(o, p, x) => {
                let ty = self.ty(ins.ty)?;
                let scope = self.scope_of(p);
                let opcode = match o {
                    Rmw::Xchg => op::ATOMIC_EXCHANGE,
                    Rmw::Add => op::ATOMIC_I_ADD,
                    Rmw::Sub => op::ATOMIC_I_SUB,
                    Rmw::And => op::ATOMIC_AND,
                    Rmw::Or => op::ATOMIC_OR,
                    Rmw::Xor => op::ATOMIC_XOR,
                    Rmw::Max => op::ATOMIC_S_MAX,
                    Rmw::Min => op::ATOMIC_S_MIN,
                    Rmw::UMax => op::ATOMIC_U_MAX,
                    Rmw::UMin => op::ATOMIC_U_MIN,
                };
                let (p, x) = (self.val(p)?, self.val(x)?);
                let (sc, sem) = (self.u32c(scope), self.u32c(0));
                let id = self.def(v);
                self.emit_to(id, opcode, ty, &[p, sc, sem, x]);
                Ok(())
            }
            Op::CmpXchg(p, cmp, new) => {
                let ty = self.ty(self.type_of(new))?;
                let scope = self.scope_of(p);
                let (p, cmp, new) = (self.val(p)?, self.val(cmp)?, self.val(new)?);
                let (sc, sem) = (self.u32c(scope), self.u32c(0));
                let old = self.emit(op::ATOMIC_COMPARE_EXCHANGE, ty, &[p, sc, sem, sem, new, cmp]);
                let bool_t = self.b.bool();
                let same = self.emit(op::I_EQUAL, bool_t, &[old, cmp]);
                self.aggs.insert(v, vec![Field::Id(old), Field::Id(same)]);
                Ok(())
            }
        }
    }

    /// The scope of an atomic through pointer `p`: the group's for group-shared memory.
    fn scope_of(&self, p: V) -> u32 {
        match self.m.types[self.type_of(p).0 as usize] {
            TypeDef::Ptr(_, 3) => mem::WORKGROUP,
            _ => mem::INVOCATION,
        }
    }

    fn bin(&mut self, v: V, t: Ty, o: Bin, a: V, b: V) -> R<()> {
        let ty = self.ty(t)?;
        let opcode = if self.is_bool(t) {
            match o {
                Bin::And => op::LOGICAL_AND,
                Bin::Or => op::LOGICAL_OR,
                Bin::Xor => op::LOGICAL_NOT_EQUAL,
                _ => return Err(format!("a {o:?} of booleans")),
            }
        } else if self.is_float(t) {
            match o {
                Bin::Add => op::F_ADD,
                Bin::Sub => op::F_SUB,
                Bin::Mul => op::F_MUL,
                // (LLVM's code 4 is `fdiv` on floats)
                Bin::SDiv => op::F_DIV,
                _ => return Err(format!("a float {o:?}")),
            }
        } else {
            match o {
                Bin::Add => op::I_ADD,
                Bin::Sub => op::I_SUB,
                Bin::Mul => op::I_MUL,
                Bin::UDiv => op::U_DIV,
                Bin::SDiv => op::S_DIV,
                Bin::URem => op::U_MOD,
                Bin::Shl => op::SHIFT_LEFT_LOGICAL,
                Bin::LShr => op::SHIFT_RIGHT_LOGICAL,
                Bin::AShr => op::SHIFT_RIGHT_ARITHMETIC,
                Bin::And => op::BITWISE_AND,
                Bin::Or => op::BITWISE_OR,
                Bin::Xor => op::BITWISE_XOR,
            }
        };
        let (a, b) = (self.val(a)?, self.val(b)?);
        let id = self.def(v);
        self.emit_to(id, opcode, ty, &[a, b]);
        Ok(())
    }

    fn cast(&mut self, v: V, to: Ty, o: Cast, a: V) -> R<()> {
        let from = self.type_of(a);
        let ty = self.ty(to)?;
        let x = self.val(a)?;
        let id = self.def(v);
        let (fb, tb) = (self.bits(from), self.bits(to));
        match o {
            Cast::ZExt | Cast::SExt if fb == 1 => {
                let one = if o == Cast::ZExt { 1u64 } else { u64::MAX };
                let (yes, no) = match tb {
                    32 => (self.u32c(one as u32), self.u32c(0)),
                    64 => {
                        let (lo, hi) = (one as u32, (one >> 32) as u32);
                        (self.b.constant(ty, &[lo, hi]), self.b.constant(ty, &[0, 0]))
                    }
                    _ => return Err(format!("a boolean widened to {tb} bits")),
                };
                self.emit_to(id, op::SELECT, ty, &[x, yes, no]);
            }
            Cast::Trunc if tb == 1 => {
                let ft = self.ty(from)?;
                let one = if fb == 64 { self.b.constant(ft, &[1, 0]) } else { self.u32c(1) };
                let zero = if fb == 64 { self.b.constant(ft, &[0, 0]) } else { self.u32c(0) };
                let low = self.emit(op::BITWISE_AND, ft, &[x, one]);
                self.emit_to(id, op::I_NOT_EQUAL, ty, &[low, zero]);
            }
            Cast::Trunc | Cast::ZExt => self.emit_to(id, op::U_CONVERT, ty, &[x]),
            Cast::SExt => self.emit_to(id, op::S_CONVERT, ty, &[x]),
            Cast::FpToUi => self.emit_to(id, op::CONVERT_F_TO_U, ty, &[x]),
            Cast::FpToSi => self.emit_to(id, op::CONVERT_F_TO_S, ty, &[x]),
            Cast::UiToFp => self.emit_to(id, op::CONVERT_U_TO_F, ty, &[x]),
            Cast::SiToFp => self.emit_to(id, op::CONVERT_S_TO_F, ty, &[x]),
            Cast::Bitcast => self.emit_to(id, op::BITCAST, ty, &[x]),
        }
        Ok(())
    }

    fn cmp(&mut self, v: V, p: u8, a: V, b: V) -> R<()> {
        let bool_t = self.b.bool();
        let t = self.type_of(a);
        let (x, y) = (self.val(a)?, self.val(b)?);
        let id = self.def(v);
        if self.is_bool(t) {
            let opcode = match p {
                pred::EQ => op::LOGICAL_EQUAL,
                pred::NE => op::LOGICAL_NOT_EQUAL,
                _ => return Err(format!("a compare {p} of booleans")),
            };
            self.emit_to(id, opcode, bool_t, &[x, y]);
            return Ok(());
        }
        let opcode = match p {
            pred::FALSE | pred::TRUE => {
                let c = self.b.const_bool(p == pred::TRUE);
                // (a constant compare: the value itself, as a copy under the instruction's id)
                self.emit_to(id, op::COPY_OBJECT, bool_t, &[c]);
                return Ok(());
            }
            pred::OEQ => op::F_ORD_EQUAL,
            pred::OGT => op::F_ORD_GREATER_THAN,
            pred::OGE => op::F_ORD_GREATER_THAN_EQUAL,
            pred::OLT => op::F_ORD_LESS_THAN,
            pred::OLE => op::F_ORD_LESS_THAN_EQUAL,
            pred::ONE => op::F_ORD_NOT_EQUAL,
            pred::UEQ => op::F_UNORD_EQUAL,
            pred::UGT => op::F_UNORD_GREATER_THAN,
            pred::UGE => op::F_UNORD_GREATER_THAN_EQUAL,
            pred::ULT => op::F_UNORD_LESS_THAN,
            pred::ULE => op::F_UNORD_LESS_THAN_EQUAL,
            pred::UNE => op::F_UNORD_NOT_EQUAL,
            pred::ORD | pred::UNO => {
                // Neither a NaN (ordered), or either (unordered).
                let (na, nb) = (self.emit(op::IS_NAN, bool_t, &[x]), self.emit(op::IS_NAN, bool_t, &[y]));
                let either = self.emit(op::LOGICAL_OR, bool_t, &[na, nb]);
                if p == pred::UNO {
                    self.emit_to(id, op::COPY_OBJECT, bool_t, &[either]);
                } else {
                    self.emit_to(id, op::LOGICAL_NOT, bool_t, &[either]);
                }
                return Ok(());
            }
            pred::EQ => op::I_EQUAL,
            pred::NE => op::I_NOT_EQUAL,
            pred::IUGT => op::U_GREATER_THAN,
            pred::IUGE => op::U_GREATER_THAN_EQUAL,
            pred::IULT => op::U_LESS_THAN,
            pred::IULE => op::U_LESS_THAN_EQUAL,
            pred::SGT => op::S_GREATER_THAN,
            pred::SGE => op::S_GREATER_THAN_EQUAL,
            pred::SLT => op::S_LESS_THAN,
            pred::SLE => op::S_LESS_THAN_EQUAL,
            _ => return Err(format!("compare predicate {p}")),
        };
        self.emit_to(id, opcode, bool_t, &[x, y]);
        Ok(())
    }

    // ---- dx.op calls ----

    fn call(&mut self, v: V, ret: Ty, f: u32, args: &[V]) -> R<()> {
        let name = self.m.funcs[f as usize].name.clone();
        let Some(dx) = name.strip_prefix("dx.op.") else {
            return Err(format!("a call of {name}"));
        };
        let code = self.int_arg(args[0], "a dx.op opcode")? as u32;
        let a = &args[1..];
        if !self.ops_used.iter().any(|(c, _)| *c == code) {
            self.ops_used.push((code, dx.to_string()));
        }
        let unwritten = || Err(format!("dx.op.{dx} (opcode {code}) has no SPIR-V form written yet"));
        let f32t = self.b.f32();
        let u32t = self.b.u32();
        let bool_t = self.b.bool();
        let rty = if matches!(self.m.types[ret.0 as usize], TypeDef::Int(_) | TypeDef::Float | TypeDef::Double) { Some(self.ty(ret)?) } else { None };
        // A one-value result under the call's id.
        macro_rules! put {
            ($e:expr) => {{
                let r: u32 = $e;
                let id = self.def(v);
                let t = rty.ok_or("a value-less call read")?;
                self.emit_to(id, op::COPY_OBJECT, t, &[r]);
                return Ok(());
            }};
        }
        match code {
            // loadInput(id, row, col, vertex)
            4 => {
                let id = self.int_arg(a[0], "an input element")? as usize;
                if self.int_arg(a[1], "an input row")? != 0 {
                    return Err("an input read past its element's first row".into());
                }
                let col = self.int_arg(a[2], "an input channel")? as u32;
                if self.stage == Stage::Geometry {
                    let k = self.int_arg(a[3], "an input vertex")? as u32;
                    let r = self.load_geometry_input(id, col, k)?;
                    put!(r)
                }
                let r = self.load_input(id, col)?;
                put!(r)
            }
            // storeOutput(id, row, col, value)
            5 => {
                let id = self.int_arg(a[0], "an output element")? as usize;
                if self.int_arg(a[1], "an output row")? != 0 {
                    return Err("an output written past its element's first row".into());
                }
                let col = self.int_arg(a[2], "an output channel")? as u32;
                let x = self.val(a[3])?;
                let xt = self.type_of(a[3]);
                self.store_output(id, col, x, self.is_float(xt))
            }
            // Unary float math.
            6..=29 => {
                let x = self.val(a[0])?;
                let t = rty.ok_or("a unary without a type")?;
                if self.bits(self.type_of(a[0])) != 32 && !(code == 6 || code == 7) {
                    return Err(format!("dx.op.{dx} (opcode {code}) on a double"));
                }
                let e = |c: &mut Self, w: u32| c.ext(w, t, &[x]);
                let r = match code {
                    6 => e(self, glsl::F_ABS),
                    7 => {
                        // saturate: NaN to 0, as D3D's
                        let (z, o) = if self.bits(ret) == 64 {
                            (self.b.constant(t, &[0, 0]), self.b.constant(t, &[0, 0x3FF0_0000]))
                        } else {
                            (self.f32c(0.0), self.f32c(1.0))
                        };
                        self.ext(glsl::N_CLAMP, t, &[x, z, o])
                    }
                    8 => put!(self.emit(op::IS_NAN, bool_t, &[x])),
                    9 => put!(self.emit(op::IS_INF, bool_t, &[x])),
                    10 => {
                        let (n, i) = (self.emit(op::IS_NAN, bool_t, &[x]), self.emit(op::IS_INF, bool_t, &[x]));
                        let either = self.emit(op::LOGICAL_OR, bool_t, &[n, i]);
                        put!(self.emit(op::LOGICAL_NOT, bool_t, &[either]))
                    }
                    12 => e(self, glsl::COS),
                    13 => e(self, glsl::SIN),
                    14 => e(self, glsl::TAN),
                    15 => e(self, glsl::ACOS),
                    16 => e(self, glsl::ASIN),
                    17 => e(self, glsl::ATAN),
                    18 => e(self, glsl::COSH),
                    19 => e(self, glsl::SINH),
                    20 => e(self, glsl::TANH),
                    // DXIL's Exp and Log are base 2.
                    21 => e(self, glsl::EXP2),
                    22 => e(self, glsl::FRACT),
                    23 => e(self, glsl::LOG2),
                    24 => e(self, glsl::SQRT),
                    25 => e(self, glsl::INVERSE_SQRT),
                    26 => e(self, glsl::ROUND_EVEN),
                    27 => e(self, glsl::FLOOR),
                    28 => e(self, glsl::CEIL),
                    29 => e(self, glsl::TRUNC),
                    _ => return unwritten(),
                };
                put!(r)
            }
            // Unary bit operations on i32.
            30..=34 => {
                if self.bits(self.type_of(a[0])) != 32 {
                    return Err(format!("dx.op.{dx} (opcode {code}) on a 64-bit value"));
                }
                let x = self.val(a[0])?;
                let r = match code {
                    30 => self.emit(op::BIT_REVERSE, u32t, &[x]),
                    31 => self.emit(op::BIT_COUNT, u32t, &[x]),
                    32 => self.ext(glsl::FIND_I_LSB, u32t, &[x]),
                    // Counted from the top bit, all ones when there is none (DXIL FirstbitHi,
                    // FirstbitSHi): 31 - FindUMsb or FindSMsb, whose "none" is all ones too.
                    _ => {
                        let msb = self.ext(if code == 33 { glsl::FIND_U_MSB } else { glsl::FIND_S_MSB }, u32t, &[x]);
                        let (all, k31) = (self.u32c(u32::MAX), self.u32c(31));
                        let none = self.emit(op::I_EQUAL, bool_t, &[msb, all]);
                        let from_top = self.emit(op::I_SUB, u32t, &[k31, msb]);
                        self.emit(op::SELECT, u32t, &[none, all, from_top])
                    }
                };
                put!(r)
            }
            // Binary float and integer math.
            35..=40 => {
                let t = rty.ok_or("a binary without a type")?;
                if self.bits(ret) != 32 {
                    return Err(format!("dx.op.{dx} (opcode {code}) on 64-bit values"));
                }
                let (x, y) = (self.val(a[0])?, self.val(a[1])?);
                let w = match code {
                    35 => glsl::N_MAX,
                    36 => glsl::N_MIN,
                    37 => glsl::S_MAX,
                    38 => glsl::S_MIN,
                    39 => glsl::U_MAX,
                    _ => glsl::U_MIN,
                };
                put!(self.ext(w, t, &[x, y]))
            }
            // FMad: a * b + c (not fused, as DXIL leaves it).
            46 => {
                let t = rty.ok_or("an fmad without a type")?;
                let (x, y, z) = (self.val(a[0])?, self.val(a[1])?, self.val(a[2])?);
                let p = self.emit(op::F_MUL, t, &[x, y]);
                put!(self.emit(op::F_ADD, t, &[p, z]))
            }
            // Fma (doubles in DXIL).
            47 => {
                let t = rty.ok_or("an fma without a type")?;
                let (x, y, z) = (self.val(a[0])?, self.val(a[1])?, self.val(a[2])?);
                put!(self.ext(glsl::FMA, t, &[x, y, z]))
            }
            // IMad, UMad.
            48 | 49 => {
                let t = rty.ok_or("an integer mad without a type")?;
                let (x, y, z) = (self.val(a[0])?, self.val(a[1])?, self.val(a[2])?);
                let p = self.emit(op::I_MUL, t, &[x, y]);
                put!(self.emit(op::I_ADD, t, &[p, z]))
            }
            // Ibfe, Ubfe (width, offset, value): D3D's, widths and offsets taken mod 32; a
            // field running past bit 31 is the value shifted down.
            51 | 52 => {
                let (w, o, x) = (self.val(a[0])?, self.val(a[1])?, self.val(a[2])?);
                let k31 = self.u32c(31);
                let (w, o) = (self.emit(op::BITWISE_AND, u32t, &[w, k31]), self.emit(op::BITWISE_AND, u32t, &[o, k31]));
                let signed = code == 51;
                let end = self.emit(op::I_ADD, u32t, &[w, o]);
                let k32 = self.u32c(32);
                let past = self.emit(op::U_GREATER_THAN_EQUAL, bool_t, &[end, k32]);
                let shifted = self.emit(if signed { op::SHIFT_RIGHT_ARITHMETIC } else { op::SHIFT_RIGHT_LOGICAL }, u32t, &[x, o]);
                let field = self.emit(if signed { op::BIT_FIELD_S_EXTRACT } else { op::BIT_FIELD_U_EXTRACT }, u32t, &[x, o, w]);
                let zero = self.u32c(0);
                let none = self.emit(op::I_EQUAL, bool_t, &[w, zero]);
                let r = self.emit(op::SELECT, u32t, &[past, shifted, field]);
                put!(self.emit(op::SELECT, u32t, &[none, zero, r]))
            }
            // Bfi(width, offset, value, replaced).
            53 => {
                let (w, o, x, y) = (self.val(a[0])?, self.val(a[1])?, self.val(a[2])?, self.val(a[3])?);
                let k31 = self.u32c(31);
                let (w, o) = (self.emit(op::BITWISE_AND, u32t, &[w, k31]), self.emit(op::BITWISE_AND, u32t, &[o, k31]));
                // mask = ((1 << w) - 1) << o, then (x << o & mask) | (y & ~mask)
                let one = self.u32c(1);
                let wide = self.emit(op::SHIFT_LEFT_LOGICAL, u32t, &[one, w]);
                let low = self.emit(op::I_SUB, u32t, &[wide, one]);
                let mask = self.emit(op::SHIFT_LEFT_LOGICAL, u32t, &[low, o]);
                let xs = self.emit(op::SHIFT_LEFT_LOGICAL, u32t, &[x, o]);
                let xin = self.emit(op::BITWISE_AND, u32t, &[xs, mask]);
                let keep = self.emit(op::NOT, u32t, &[mask]);
                let yk = self.emit(op::BITWISE_AND, u32t, &[y, keep]);
                put!(self.emit(op::BITWISE_OR, u32t, &[xin, yk]))
            }
            // Dot2, Dot3, Dot4: the products summed in order.
            54..=56 => {
                let n = (code - 52) as usize;
                let mut sum = None;
                for k in 0..n {
                    let (x, y) = (self.val(a[k])?, self.val(a[n + k])?);
                    let p = self.emit(op::F_MUL, f32t, &[x, y]);
                    sum = Some(match sum {
                        None => p,
                        Some(s) => self.emit(op::F_ADD, f32t, &[s, p]),
                    });
                }
                put!(sum.unwrap())
            }
            // cbufferLoadLegacy(handle, row): a 16-byte row.
            59 => {
                let h = self.handle(a[0])?;
                let row = self.val(a[1])?;
                let ptr = self.constant_row(h, row)?;
                let v4 = self.b.vector(u32t, 4);
                let loaded = self.emit(op::LOAD, v4, &[ptr]);
                let float = dx.ends_with(".f32");
                let mut fields = Vec::new();
                for k in 0..4 {
                    let x = self.emit(op::COMPOSITE_EXTRACT, u32t, &[loaded, k]);
                    fields.push(Field::Id(if float { self.emit(op::BITCAST, f32t, &[x]) } else { x }));
                }
                self.aggs.insert(v, fields);
                Ok(())
            }
            // textureLoad(handle, mip or sample, c0, c1, c2, o0, o1, o2)
            66 => self.texture_load(v, dx, a),
            // bufferLoad(handle, index, offset)
            68 => self.buffer_load(v, dx, a),
            // getDimensions(handle, mip)
            72 => self.dimensions(v, a),
            // atomicBinOp(handle, op, c0, c1, c2, value)
            78 => {
                let h = self.handle(a[0])?;
                let ptr = if self.is_texture(h) { self.texel_ptr(h, &a[2..5])? } else { self.raw_dword_ptr(h, a[2], None, "an atomic")? };
                let x = self.val(a[5])?;
                let opcode = match self.int_arg(a[1], "an atomic operation")? {
                    0 => op::ATOMIC_I_ADD,
                    1 => op::ATOMIC_AND,
                    2 => op::ATOMIC_OR,
                    3 => op::ATOMIC_XOR,
                    4 => op::ATOMIC_S_MIN,
                    5 => op::ATOMIC_S_MAX,
                    6 => op::ATOMIC_U_MIN,
                    7 => op::ATOMIC_U_MAX,
                    8 => op::ATOMIC_EXCHANGE,
                    o => return Err(format!("atomic operation {o}")),
                };
                let (sc, sem) = (self.u32c(mem::DEVICE), self.u32c(0));
                let t = self.ty(ret)?;
                put!(self.emit(opcode, t, &[ptr, sc, sem, x]))
            }
            // atomicCompareExchange(handle, c0, c1, c2, compare, new)
            79 => {
                let h = self.handle(a[0])?;
                let ptr = if self.is_texture(h) { self.texel_ptr(h, &a[1..4])? } else { self.raw_dword_ptr(h, a[1], None, "an atomic compare-exchange")? };
                let (cmp, new) = (self.val(a[4])?, self.val(a[5])?);
                let (sc, sem) = (self.u32c(mem::DEVICE), self.u32c(0));
                let t = self.ty(ret)?;
                put!(self.emit(op::ATOMIC_COMPARE_EXCHANGE, t, &[ptr, sc, sem, sem, new, cmp]))
            }
            // emitStream(stream), cutStream(stream), emitThenCutStream(stream): one stream.
            97..=99 => {
                if self.stage != Stage::Geometry {
                    return Err(format!("dx.op.{dx} outside a geometry program"));
                }
                if self.int_arg(a[0], "a stream")? != 0 {
                    return Err("a geometry stream other than 0".into());
                }
                if code != 98 {
                    self.void(op::EMIT_VERTEX, &[]);
                }
                if code != 97 {
                    self.void(op::END_PRIMITIVE, &[]);
                }
                Ok(())
            }
            // barrier(flags): 1 the group waits, 2 device memory, 4 group-visible device
            // memory, 8 group-shared memory.
            80 => {
                let flags = self.int_arg(a[0], "barrier flags")? as u32;
                let mut sem = mem::ACQUIRE_RELEASE;
                if flags & 8 != 0 {
                    sem |= mem::WORKGROUP_MEMORY;
                }
                if flags & 6 != 0 {
                    sem |= mem::UNIFORM_MEMORY | mem::IMAGE_MEMORY;
                }
                if self.vmm.is_some() && flags & 14 != 0 {
                    sem |= mem::MAKE_AVAILABLE | mem::MAKE_VISIBLE;
                }
                let scope = if flags & 2 != 0 { mem::DEVICE } else { mem::WORKGROUP };
                let (wg, ms, sm) = (self.u32c(mem::WORKGROUP), self.u32c(scope), self.u32c(sem));
                if flags & 1 != 0 {
                    self.void(op::CONTROL_BARRIER, &[wg, ms, sm]);
                } else {
                    self.void(op::MEMORY_BARRIER, &[ms, sm]);
                }
                Ok(())
            }
            // discard(condition): the pixel becomes a helper (D3D's discard: the quad's
            // derivatives go on).
            82 => {
                if self.stage != Stage::Pixel {
                    return Err("a discard outside a pixel program".into());
                }
                self.b.capability(cap::DEMOTE_TO_HELPER_INVOCATION);
                match self.m.int_value(a[0]) {
                    Some(0) => Ok(()),
                    Some(_) => {
                        self.void(op::DEMOTE_TO_HELPER_INVOCATION, &[]);
                        Ok(())
                    }
                    None => {
                        let c = self.val(a[0])?;
                        let (kill, cont) = (self.b.id(), self.b.id());
                        self.void(op::SELECTION_MERGE, &[cont, 0]);
                        self.void(op::BRANCH_CONDITIONAL, &[c, kill, cont]);
                        self.label_now(kill);
                        self.void(op::DEMOTE_TO_HELPER_INVOCATION, &[]);
                        self.void(op::BRANCH, &[cont]);
                        self.label_now(cont);
                        Ok(())
                    }
                }
            }
            // Derivatives: coarse x, coarse y, fine x, fine y.
            83..=86 => {
                if self.stage != Stage::Pixel {
                    return Err("a derivative outside a pixel program".into());
                }
                self.b.capability(cap::DERIVATIVE_CONTROL);
                let x = self.val(a[0])?;
                let o = [op::DPDX_COARSE, op::DPDY_COARSE, op::DPDX_FINE, op::DPDY_FINE][(code - 83) as usize];
                put!(self.emit(o, f32t, &[x]))
            }
            // threadId, groupId, threadIdInGroup (component), flattenedThreadIdInGroup.
            93..=96 => {
                let (b, n) = match code {
                    93 => (builtin::GLOBAL_INVOCATION_ID, 3),
                    94 => (builtin::WORKGROUP_ID, 3),
                    95 => (builtin::LOCAL_INVOCATION_ID, 3),
                    _ => (builtin::LOCAL_INVOCATION_INDEX, 1),
                };
                let ty = if n == 3 { self.b.vector(u32t, 3) } else { u32t };
                let var = self.builtin_in(b, ty, false);
                let whole = self.emit(op::LOAD, ty, &[var]);
                let r = if n == 3 {
                    let k = self.int_arg(a[0], "a thread id component")? as u32;
                    self.emit(op::COMPOSITE_EXTRACT, u32t, &[whole, k])
                } else {
                    whole
                };
                put!(r)
            }
            // makeDouble(lo, hi), splitDouble(d).
            101 => {
                self.b.capability(cap::FLOAT64);
                let (lo, hi) = (self.val(a[0])?, self.val(a[1])?);
                let v2 = self.b.vector(u32t, 2);
                let pair = self.emit(op::COMPOSITE_CONSTRUCT, v2, &[lo, hi]);
                let f64t = self.b.ty(Type::Float(64));
                put!(self.emit(op::BITCAST, f64t, &[pair]))
            }
            102 => {
                let d = self.val(a[0])?;
                let v2 = self.b.vector(u32t, 2);
                let pair = self.emit(op::BITCAST, v2, &[d]);
                let lo = self.emit(op::COMPOSITE_EXTRACT, u32t, &[pair, 0]);
                let hi = self.emit(op::COMPOSITE_EXTRACT, u32t, &[pair, 1]);
                self.aggs.insert(v, vec![Field::Id(lo), Field::Id(hi)]);
                Ok(())
            }
            // primitiveID (pixel)
            108 => {
                if self.stage != Stage::Pixel {
                    return Err("a primitive id outside a pixel program".into());
                }
                self.b.capability(cap::GEOMETRY);
                let var = self.builtin_in(builtin::PRIMITIVE_ID, u32t, true);
                put!(self.emit(op::LOAD, u32t, &[var]))
            }
            // Wave operations.
            110..=123 | 135 | 136 => self.wave(v, ret, code, dx, a),
            // legacyF32ToF16: the half's bits in the low 16; legacyF16ToF32.
            // For a host of `fp16_rte` (`shader::fp16_rte`), OpFConvert under the declared
            // RoundingModeRTE (the Vulkan specification's "conversions between types: correctly
            // rounded", which obey the mode; PackHalf2x16 is "correctly rounded with
            // implementation-defined rounding mode", which no mode changes): the console's round
            // to nearest even, which the lowering then takes as given (`Lower::f16_console`).
            130 if super::super::shader::fp16_rte() => {
                let x = self.val(a[0])?;
                self.b.capability(cap::FLOAT16);
                self.rte16 = true;
                let f16t = self.b.ty(Type::Float(16));
                let h = self.emit(op::F_CONVERT, f16t, &[x]);
                let v2h = self.b.vector(f16t, 2);
                let zero = self.b.constant(f16t, &[0]);
                let pair = self.emit(op::COMPOSITE_CONSTRUCT, v2h, &[h, zero]);
                put!(self.emit(op::BITCAST, u32t, &[pair]))
            }
            130 => {
                let x = self.val(a[0])?;
                let v2f = self.b.vector(f32t, 2);
                let zero = self.f32c(0.0);
                let pair = self.emit(op::COMPOSITE_CONSTRUCT, v2f, &[x, zero]);
                put!(self.ext(glsl::PACK_HALF_2X16, u32t, &[pair]))
            }
            131 => {
                let x = self.val(a[0])?;
                let v2f = self.b.vector(f32t, 2);
                let pair = self.ext(glsl::UNPACK_HALF_2X16, v2f, &[x]);
                put!(self.emit(op::COMPOSITE_EXTRACT, f32t, &[pair, 0]))
            }
            // rawBufferLoad(handle, index, element offset, mask, alignment)
            139 => {
                let h = self.handle(a[0])?;
                let mask = self.int_arg(a[3], "a load mask")? as u32;
                let float = dx.ends_with(".f32");
                if !(float || dx.ends_with(".i32")) {
                    return Err(format!("dx.op.{dx}: a raw load of other than 32-bit values"));
                }
                let mut fields = Vec::new();
                for k in 0..4 {
                    if mask >> k & 1 == 0 {
                        fields.push(Field::No("a channel a raw load did not load"));
                        continue;
                    }
                    let ptr = self.raw_dword_ptr(h, a[1], Some((a[2], k)), "a raw load")?;
                    let mut ops = vec![ptr];
                    if writable_view(h) {
                        ops.extend(self.pointer_ops(false));
                    }
                    let x = self.emit(op::LOAD, u32t, &ops);
                    fields.push(Field::Id(if float { self.emit(op::BITCAST, f32t, &[x]) } else { x }));
                }
                fields.push(Field::No("a raw load's status (CheckAccessFullyMapped)"));
                self.aggs.insert(v, fields);
                Ok(())
            }
            // rawBufferStore(handle, index, element offset, v0..v3, mask, alignment)
            140 => {
                let h = self.handle(a[0])?;
                let mask = self.int_arg(a[7], "a store mask")? as u32;
                for k in 0..4u32 {
                    if mask >> k & 1 == 0 {
                        continue;
                    }
                    let x = a[3 + k as usize];
                    let xt = self.type_of(x);
                    let mut xv = self.val(x)?;
                    if self.is_float(xt) {
                        xv = self.emit(op::BITCAST, u32t, &[xv]);
                    }
                    let ptr = self.raw_dword_ptr(h, a[1], Some((a[2], k)), "a raw store")?;
                    let mut ops = vec![ptr, xv];
                    ops.extend(self.pointer_ops(true));
                    self.void(op::STORE, &ops);
                }
                Ok(())
            }
            // createHandleFromBinding(bind, index, nonuniform)
            217 => {
                let V::Const(bind) = a[0] else { return Err("a binding that is not a constant".into()) };
                let Const::Aggregate(parts) = self.m.consts[bind as usize].1.clone() else {
                    return Err("a binding that is not a structure".into());
                };
                let word = |c: &Self, k: usize| match c.m.consts[parts[k] as usize].1 {
                    Const::Int(x) => x as u32 & if k == 3 { 0xFF } else { u32::MAX },
                    _ => u32::MAX,
                };
                let (lower, space, class_) = (word(self, 0), word(self, 2), word(self, 3));
                let res = match (class_, space) {
                    (2, s) if s == USER_DATA_SPACE && lower == 0 => Res::UserData,
                    (2, ROOT_CBV_SPACE) => Res::RootCbv(lower as u8),
                    (0, ROOT_CBV_SPACE) => Res::RootSrv(lower as u8),
                    (1, ROOT_CBV_SPACE) => Res::RootUav(lower as u8),
                    (3, s) if s == SAMPLER_SPACE => Res::Static(lower),
                    _ => return Err(format!("a binding of class {class_} in space {space}")),
                };
                self.handles.insert(v, Handle { res, props: None });
                Ok(())
            }
            // createHandleFromHeap(index, sampler, nonuniform)
            218 => {
                let index = a[0];
                if !matches!(index, V::Inst(_) | V::Const(_)) {
                    return Err("a heap index that is not a value".into());
                }
                let sampler = self.int_arg(a[1], "a heap kind")? != 0;
                let nonuniform = self.int_arg(a[2], "a heap index's uniformity")? != 0;
                self.handles.insert(v, Handle { res: Res::Heap { index, sampler, nonuniform }, props: None });
                Ok(())
            }
            // annotateHandle(handle, properties)
            216 => {
                let mut h = self.handle(a[0])?;
                let V::Const(p) = a[1] else { return Err("handle properties that are not constant".into()) };
                let Const::Aggregate(parts) = self.m.consts[p as usize].1.clone() else {
                    return Err("handle properties that are not a structure".into());
                };
                let w = |k: usize| match self.m.consts[parts[k] as usize].1 {
                    Const::Int(x) => x as u32,
                    _ => 0,
                };
                h.props = Some((w(0), w(1)));
                self.handles.insert(v, h);
                Ok(())
            }
            // sample, sampleBias, sampleLevel, sampleGrad, sampleCmp, sampleCmpLevelZero
            60..=65 => self.sample(v, code, a),
            // textureGather, textureGatherCmp
            73 | 74 => self.gather(v, code, dx, a),
            // calculateLOD(handle, sampler, c0, c1, c2, clamped)
            81 => self.lod(v, a),
            // dot4AddPacked i8 (163): acc + the dot product of four signed bytes.
            163 => {
                let (acc, x, y) = (self.val(a[0])?, self.val(a[1])?, self.val(a[2])?);
                let mut sum = acc;
                for k in 0..4u32 {
                    let (off, eight) = (self.u32c(8 * k), self.u32c(8));
                    let xb = self.emit(op::BIT_FIELD_S_EXTRACT, u32t, &[x, off, eight]);
                    let yb = self.emit(op::BIT_FIELD_S_EXTRACT, u32t, &[y, off, eight]);
                    let p = self.emit(op::I_MUL, u32t, &[xb, yb]);
                    sum = self.emit(op::I_ADD, u32t, &[sum, p]);
                }
                put!(sum)
            }
            // textureStore(handle, c0, c1, c2, v0..v3, mask), bufferStore(handle, index, c1,
            // v0..v3, mask): the texel's channels the mask leaves out are as undefined as the
            // store's own registers make them on Direct3D.
            67 | 69 => {
                let h = self.handle(a[0])?;
                let k = h.props.map_or(0, |p| p.0 & 0xFF);
                if (code == 69) != (k == kind::TYPED_BUFFER) {
                    return Err(format!("dx.op.{dx} through a resource of kind {k}"));
                }
                let (img, _, _, _) = self.image(h)?;
                let st = sampled_kind(h.props.map_or(0, |p| p.1)).unwrap_or(0);
                let n = if code == 69 { 1 } else { image_shape(k).map_or(0, |s| s.4).min(3) };
                let coords = if code == 69 { self.val(a[1])? } else { self.coords(&a[1..4], n, u32t)? };
                let scalar = match st {
                    0 => f32t,
                    1 => u32t,
                    _ => self.b.ty(Type::Int(32, true)),
                };
                // (a buffer's two coordinates, a texture's three; then the values and the mask)
                let first = if code == 69 { 3 } else { 4 };
                let mask = self.int_arg(a[first + 4], "a store mask")? as u32;
                let mut parts = Vec::new();
                for c in 0..4 {
                    let x = a[first + c];
                    if mask >> c & 1 == 0 || self.is_undef(x) {
                        parts.push(self.b.undef(scalar));
                        continue;
                    }
                    let xt = self.type_of(x);
                    let xv = self.val(x)?;
                    let is_f = self.is_float(xt);
                    parts.push(if (st == 0) == is_f && st != 2 { xv } else { self.emit(op::BITCAST, scalar, &[xv]) });
                }
                let v4 = self.b.vector(scalar, 4);
                let texel = self.emit(op::COMPOSITE_CONSTRUCT, v4, &parts);
                let mut ops = vec![img, coords, texel];
                ops.extend(self.texel_ops(true, 0, &[]));
                self.void(op::IMAGE_WRITE, &ops);
                Ok(())
            }
            // attributeAtVertex(id, row, col, vertex)
            137 => {
                let id = self.int_arg(a[0], "an input element")? as usize;
                if self.int_arg(a[1], "an input row")? != 0 {
                    return Err("an input read past its element's first row".into());
                }
                let col = self.int_arg(a[2], "an input channel")? as u32;
                let k = self.int_arg(a[3], "a vertex of the primitive")? as u32;
                let r = self.load_vertex_input(id, col, k)?;
                put!(r)
            }
            // setMeshOutputCounts(vertices, primitives)
            168 => {
                if self.stage != Stage::Mesh {
                    return Err("mesh output counts outside a mesh program".into());
                }
                let (nv, np) = (self.val(a[0])?, self.val(a[1])?);
                self.void(op::SET_MESH_OUTPUTS, &[nv, np]);
                Ok(())
            }
            // emitIndices(primitive, v0, v1, v2)
            169 => {
                if self.stage != Stage::Mesh {
                    return Err("primitive indices outside a mesh program".into());
                }
                let m = self.s.mesh.ok_or("a mesh program without its maxima")?;
                let v3 = self.b.vector(u32t, 3);
                let var = match self.builtins.get(&(class::OUTPUT, builtin::PRIMITIVE_TRIANGLE_INDICES)) {
                    Some(&v) => v,
                    None => {
                        let n = self.u32c(m.max_primitives);
                        let arr = self.b.ty(Type::Array(v3, n, None));
                        self.builtin_out(builtin::PRIMITIVE_TRIANGLE_INDICES, arr)
                    }
                };
                let prim = self.val(a[0])?;
                let idx = [self.val(a[1])?, self.val(a[2])?, self.val(a[3])?];
                let tri = self.emit(op::COMPOSITE_CONSTRUCT, v3, &idx);
                let p = self.b.pointer(class::OUTPUT, v3);
                let at = self.emit(op::ACCESS_CHAIN, p, &[var, prim]);
                self.void(op::STORE, &[at, tri]);
                Ok(())
            }
            // storeVertexOutput / storePrimitiveOutput(id, row, col, value, vertex or primitive)
            171 | 172 => {
                if self.stage != Stage::Mesh {
                    return Err("mesh outputs outside a mesh program".into());
                }
                let id = self.int_arg(a[0], "an output element")? as usize;
                if self.int_arg(a[1], "an output row")? != 0 {
                    return Err("an output written past its element's first row".into());
                }
                let col = self.int_arg(a[2], "an output channel")? as u32;
                let x = self.val(a[3])?;
                let float = self.is_float(self.type_of(a[3]));
                let at = self.val(a[4])?;
                self.store_mesh_output(code == 172, id, col, x, float, at)
            }
            // isHelperLane
            221 => {
                if self.stage != Stage::Pixel {
                    return Err("a helper-lane test outside a pixel program".into());
                }
                self.b.extension("SPV_EXT_demote_to_helper_invocation");
                self.b.capability(cap::DEMOTE_TO_HELPER_INVOCATION);
                put!(self.emit(op::IS_HELPER_INVOCATION, bool_t, &[]))
            }
            _ => unwritten(),
        }
    }

    /// Whether a handle names a texture (an atomic on it goes through a texel pointer).
    fn is_texture(&self, h: Handle) -> bool {
        matches!(h.res, Res::Heap { sampler: false, .. }) && h.props.is_some_and(|p| image_shape(p.0 & 0xFF).is_some())
    }

    /// A pointer to the 32-bit texel of a storage texture at coordinates `cs`, for atomics: the
    /// view read as a single 32-bit unsigned channel (R32_UINT), as the DXIL contract binds it.
    fn texel_ptr(&mut self, h: Handle, cs: &[V]) -> R<u32> {
        let Res::Heap { index, nonuniform, .. } = h.res else { unreachable!() };
        let index = self.val(index)?;
        let props = h.props.ok_or("an atomic without the handle's properties")?;
        if props.0 & 0x1000 == 0 {
            return Err("an atomic on a texture that is not written".into());
        }
        let k = props.0 & 0xFF;
        let (dim, arrayed, ms, shape, n) = image_shape(k).ok_or("an atomic on an unknown texture kind")?;
        let wide = match props.1 & 0xFF {
            4 | 5 => false,
            6 | 7 => true,
            c => return Err(format!("a texture atomic of component type {c}")),
        };
        if ms == 1 {
            return Err("an atomic on a multisampled texture".into());
        }
        let u = self.b.u32();
        if dim == 0 {
            self.b.capability(cap::IMAGE_1D);
        }
        if dim == 3 && arrayed == 1 {
            self.b.capability(cap::IMAGE_CUBE_ARRAY);
        }
        self.heap_caps(nonuniform, cap::STORAGE_IMAGE_ARRAY_DYNAMIC_INDEXING, cap::STORAGE_IMAGE_ARRAY_NON_UNIFORM_INDEXING);
        // R32ui (33), R64ui (40): an atomic's image names its format.
        let (texel_t, format, bind) = if wide {
            self.b.extension("SPV_EXT_shader_image_int64");
            self.b.capability(cap::INT64);
            self.b.capability(cap::INT64_ATOMICS);
            self.b.capability(cap::INT64_IMAGE_EXT);
            (self.b.ty(Type::Int(64, false)), 40, binding::image_atomic64(shape))
        } else {
            (u, 33, binding::image_atomic(shape))
        };
        let img = self.b.ty(Type::Image(texel_t, dim, 0, arrayed, 0, 2, format));
        let var = self.resource(set::VIEWS, bind, 0, |c| {
            let arr = c.b.ty(Type::RuntimeArray(img, None));
            (c.b.pointer(class::UNIFORM_CONSTANT, arr), class::UNIFORM_CONSTANT)
        });
        let ptr = self.b.pointer(class::UNIFORM_CONSTANT, img);
        let p = self.emit(op::ACCESS_CHAIN, ptr, &[var, index]);
        if nonuniform {
            self.b.decorate(index, deco::NON_UNIFORM, &[]);
            self.b.decorate(p, deco::NON_UNIFORM, &[]);
        }
        let coords = self.coords(cs, n, u)?;
        let tp = self.b.pointer(class::IMAGE, texel_t);
        let zero = self.u32c(0);
        let texel = self.emit(op::IMAGE_TEXEL_POINTER, tp, &[p, coords, zero]);
        if nonuniform {
            self.b.decorate(texel, deco::NON_UNIFORM, &[]);
        }
        Ok(texel)
    }

    fn handle(&self, v: V) -> R<Handle> {
        self.handles.get(&v).copied().ok_or_else(|| "a resource handle that is not a handle call's result".to_string())
    }

    // ---- resources ----

    /// A resource variable, made once per (set, binding, which).
    fn resource(&mut self, set: u32, bind: u32, which: u32, make: impl FnOnce(&mut Self) -> (u32, u32)) -> u32 {
        if let Some(&v) = self.resources.get(&(set, bind, which)) {
            return v;
        }
        let (ptr, class) = make(self);
        let var = self.b.variable(ptr, class, None);
        self.b.decorate(var, deco::DESCRIPTOR_SET, &[set]);
        self.b.decorate(var, deco::BINDING, &[bind]);
        self.interface.push(var);
        self.resources.insert((set, bind, which), var);
        var
    }

    /// `struct { uvec4 rows[n]; }` (a block, 16 bytes a row).
    fn rows_block(&mut self, n: u32) -> u32 {
        let u = self.b.u32();
        let v4 = self.b.vector(u, 4);
        let len = self.b.const_u32(n);
        let arr = self.b.ty(Type::Array(v4, len, Some(16)));
        let s = self.b.structure(&[arr]);
        self.b.decorate(s, deco::BLOCK, &[]);
        self.b.member_decorate(s, 0, deco::OFFSET, &[0]);
        s
    }

    /// `struct { uint dwords[]; }` (a block, 4 bytes a dword), read-only when `read_only`.
    fn dwords_block(&mut self, read_only: bool, coherent: bool) -> u32 {
        let u = self.b.u32();
        let arr = self.b.ty(Type::RuntimeArray(u, Some(4)));
        let s = self.b.structure(&[arr]);
        self.b.decorate(s, deco::BLOCK, &[]);
        self.b.member_decorate(s, 0, deco::OFFSET, &[0]);
        if read_only {
            self.b.member_decorate(s, 0, deco::NON_WRITABLE, &[]);
        }
        // (under the memory model each access says it instead: `Coherent` is not allowed there)
        if coherent && self.vmm.is_none() {
            self.b.member_decorate(s, 0, deco::COHERENT, &[]);
        }
        s
    }

    /// A pointer to a constant buffer's row `row` (16 bytes).
    fn constant_row(&mut self, h: Handle, row: u32) -> R<u32> {
        let u = self.b.u32();
        let v4 = self.b.vector(u, 4);
        let zero = self.u32c(0);
        let (var, chain) = match h.res {
            Res::UserData => {
                let rows = (self.s.user_data * 4).next_multiple_of(16) / 16;
                let var = self.resource(set::FIXED, binding::USER_DATA, 0, |c| {
                    let s = c.rows_block(rows.max(1));
                    (c.b.pointer(class::UNIFORM, s), class::UNIFORM)
                });
                (var, vec![zero, row])
            }
            Res::RootCbv(slot) => {
                let var = self.resource(set::ROOT, u32::from(slot), 0, |c| {
                    let s = c.rows_block(4096);
                    (c.b.pointer(class::UNIFORM, s), class::UNIFORM)
                });
                (var, vec![zero, row])
            }
            Res::Heap { index, sampler: false, nonuniform } if h.props.is_some_and(|p| p.0 & 0xFF == kind::CBUFFER) => {
                let index = self.val(index)?;
                self.heap_caps(nonuniform, cap::UNIFORM_BUFFER_ARRAY_DYNAMIC_INDEXING, cap::UNIFORM_BUFFER_ARRAY_NON_UNIFORM_INDEXING);
                let var = self.resource(set::VIEWS, binding::HEAP_CBV, 0, |c| {
                    let s = c.rows_block(4096);
                    let arr = c.b.ty(Type::RuntimeArray(s, None));
                    (c.b.pointer(class::UNIFORM, arr), class::UNIFORM)
                });
                if nonuniform {
                    self.b.decorate(index, deco::NON_UNIFORM, &[]);
                }
                (var, vec![index, zero, row])
            }
            other => return Err(format!("a constant buffer read through {other:?}")),
        };
        let ptr = self.b.pointer(class::UNIFORM, v4);
        let mut ops = vec![var];
        ops.extend(chain);
        let p = self.emit(op::ACCESS_CHAIN, ptr, &ops);
        if let Res::Heap { nonuniform: true, .. } = h.res {
            self.b.decorate(p, deco::NON_UNIFORM, &[]);
        }
        Ok(p)
    }

    /// The pointer type to one block of a heap's runtime array of blocks `var`.
    fn type_of_pointer_element(&mut self, var: u32) -> R<u32> {
        self.block_pointers.get(&var).copied().ok_or_else(|| "a heap buffer's block type".to_string())
    }

    fn heap_caps(&mut self, nonuniform: bool, dynamic: u32, non_uniform: u32) {
        self.b.capability(cap::RUNTIME_DESCRIPTOR_ARRAY);
        self.b.capability(dynamic);
        if nonuniform {
            self.b.capability(cap::SHADER_NON_UNIFORM);
            self.b.capability(non_uniform);
        }
    }

    /// A pointer to the dword of a raw or structured buffer at byte `at` (raw), or at element
    /// `at`, byte `offset` in it, plus `k` dwords (structured; `elem` is the offset and `k`).
    fn raw_dword_ptr(&mut self, h: Handle, at: V, elem: Option<(V, u32)>, what: &str) -> R<u32> {
        let u = self.b.u32();
        let zero = self.u32c(0);
        let (var, prefix, nonuniform) = self.raw_var(h, what)?;
        // The byte address: raw, `at`; structured, at * stride + offset.
        let structured = matches!(h.props, Some(p) if p.0 & 0xFF == kind::STRUCTURED_BUFFER);
        let mut byte = self.val(at)?;
        if structured {
            let stride = self.u32c(h.props.map_or(0, |p| p.1));
            let first = self.emit(op::I_MUL, u, &[byte, stride]);
            let off = match elem {
                Some((o, _)) if !self.is_undef(o) => self.val(o)?,
                _ => zero,
            };
            byte = self.emit(op::I_ADD, u, &[first, off]);
        }
        let two = self.u32c(2);
        let mut dword = self.emit(op::SHIFT_RIGHT_LOGICAL, u, &[byte, two]);
        if let Some((_, k)) = elem
            && k != 0
        {
            let kk = self.u32c(k);
            dword = self.emit(op::I_ADD, u, &[dword, kk]);
        }
        let ptr = self.b.pointer(class::STORAGE_BUFFER, u);
        let mut ops = vec![var];
        ops.extend(prefix);
        ops.extend([zero, dword]);
        let p = self.emit(op::ACCESS_CHAIN, ptr, &ops);
        if nonuniform {
            self.b.decorate(p, deco::NON_UNIFORM, &[]);
        }
        Ok(p)
    }

    /// The variable of a raw or structured buffer, the access chain's indices to its block (a
    /// heap's: the index), and whether that index may differ between lanes.
    fn raw_var(&mut self, h: Handle, what: &str) -> R<(u32, Vec<u32>, bool)> {
        Ok(match h.res {
            Res::RootSrv(slot) | Res::RootUav(slot) => {
                let read_only = matches!(h.res, Res::RootSrv(_));
                let coherent = !read_only && self.s.root_uavs_coherent;
                let var = self.resource(set::ROOT, u32::from(slot), 0, |c| {
                    let s = c.dwords_block(read_only, coherent);
                    (c.b.pointer(class::STORAGE_BUFFER, s), class::STORAGE_BUFFER)
                });
                (var, vec![], false)
            }
            Res::Heap { index, sampler: false, nonuniform } => {
                let index = self.val(index)?;
                let props = h.props.ok_or("a heap buffer without its properties")?;
                if !matches!(props.0 & 0xFF, kind::RAW_BUFFER | kind::STRUCTURED_BUFFER) {
                    return Err(format!("{what} through a heap resource of kind {}", props.0 & 0xFF));
                }
                let uav = props.0 & 0x1000 != 0;
                let coherent = props.0 & 0x4000 != 0;
                self.heap_caps(nonuniform, cap::STORAGE_BUFFER_ARRAY_DYNAMIC_INDEXING, cap::STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING);
                let bind = if uav { binding::HEAP_RW_BUFFER } else { binding::HEAP_BUFFER };
                let mut block_ptr = 0;
                let var = self.resource(set::VIEWS, bind, u32::from(coherent), |c| {
                    let s = c.dwords_block(!uav, coherent);
                    block_ptr = c.b.pointer(class::STORAGE_BUFFER, s);
                    let arr = c.b.ty(Type::RuntimeArray(s, None));
                    (c.b.pointer(class::STORAGE_BUFFER, arr), class::STORAGE_BUFFER)
                });
                if block_ptr != 0 {
                    self.block_pointers.insert(var, block_ptr);
                }
                if nonuniform {
                    self.b.decorate(index, deco::NON_UNIFORM, &[]);
                }
                (var, vec![index], nonuniform)
            }
            other => return Err(format!("{what} through {other:?}")),
        })
    }

    /// The image (or texel buffer) a handle names, loaded: (its id, its image type, DXIL kind,
    /// whether it may differ between lanes).
    fn image(&mut self, h: Handle) -> R<(u32, u32, u32, bool)> {
        let Res::Heap { index, sampler: false, nonuniform } = h.res else {
            return Err(format!("an image through {:?}", h.res));
        };
        let index = self.val(index)?;
        let props = h.props.ok_or("an image without its properties")?;
        let k = props.0 & 0xFF;
        let uav = props.0 & 0x1000 != 0;
        let st = sampled_kind(props.1).ok_or_else(|| format!("an image of component type {}", props.1 & 0xFF))?;
        let scalar = match st {
            0 => self.b.f32(),
            1 => self.b.u32(),
            _ => self.b.ty(Type::Int(32, true)),
        };
        let (dim, arrayed, ms, shape) = if k == kind::TYPED_BUFFER {
            (5, 0, 0, binding::SHAPE_BUFFER)
        } else {
            let (d, a, m, s, _) = image_shape(k).ok_or_else(|| format!("an image of DXIL kind {k}"))?;
            (d, a, m, s)
        };
        match (dim, arrayed, uav) {
            (0, _, false) => self.b.capability(cap::SAMPLED_1D),
            (0, _, true) => self.b.capability(cap::IMAGE_1D),
            (5, _, false) => self.b.capability(cap::SAMPLED_BUFFER),
            (5, _, true) => self.b.capability(cap::IMAGE_BUFFER),
            (3, 1, false) => self.b.capability(cap::SAMPLED_CUBE_ARRAY),
            (3, 1, true) => self.b.capability(cap::IMAGE_CUBE_ARRAY),
            (1, 1, false) if ms == 1 => self.b.capability(cap::IMAGE_MS_ARRAY),
            _ => {}
        }
        if uav {
            self.b.capability(cap::STORAGE_IMAGE_READ_WITHOUT_FORMAT);
            self.b.capability(cap::STORAGE_IMAGE_WRITE_WITHOUT_FORMAT);
            if ms == 1 {
                self.b.capability(cap::STORAGE_IMAGE_MULTISAMPLE);
            }
        }
        let img = self.b.ty(Type::Image(scalar, dim, 0, arrayed, ms, if uav { 2 } else { 1 }, 0));
        let (dynamic, non_uniform) = match (dim == 5, uav) {
            (true, false) => (cap::UNIFORM_TEXEL_BUFFER_ARRAY_DYNAMIC_INDEXING, cap::UNIFORM_TEXEL_BUFFER_ARRAY_NON_UNIFORM_INDEXING),
            (true, true) => (cap::STORAGE_TEXEL_BUFFER_ARRAY_DYNAMIC_INDEXING, cap::STORAGE_TEXEL_BUFFER_ARRAY_NON_UNIFORM_INDEXING),
            (false, false) => (cap::SAMPLED_IMAGE_ARRAY_DYNAMIC_INDEXING, cap::SAMPLED_IMAGE_ARRAY_NON_UNIFORM_INDEXING),
            (false, true) => (cap::STORAGE_IMAGE_ARRAY_DYNAMIC_INDEXING, cap::STORAGE_IMAGE_ARRAY_NON_UNIFORM_INDEXING),
        };
        self.heap_caps(nonuniform, dynamic, non_uniform);
        let bind = binding::image(uav, st, shape);
        let var = self.resource(set::VIEWS, bind, 0, |c| {
            let arr = c.b.ty(Type::RuntimeArray(img, None));
            (c.b.pointer(class::UNIFORM_CONSTANT, arr), class::UNIFORM_CONSTANT)
        });
        let ptr = self.b.pointer(class::UNIFORM_CONSTANT, img);
        let p = self.emit(op::ACCESS_CHAIN, ptr, &[var, index]);
        let loaded = self.emit(op::LOAD, img, &[p]);
        if nonuniform {
            self.b.decorate(index, deco::NON_UNIFORM, &[]);
            self.b.decorate(p, deco::NON_UNIFORM, &[]);
            self.b.decorate(loaded, deco::NON_UNIFORM, &[]);
        }
        Ok((loaded, img, k, nonuniform))
    }

    /// The sampler a handle names, loaded.
    fn sampler(&mut self, h: Handle) -> R<u32> {
        let st = self.b.ty(Type::Sampler);
        let ptr = self.b.pointer(class::UNIFORM_CONSTANT, st);
        match h.res {
            Res::Static(n) => {
                let var = self.resource(set::FIXED, binding::STATIC_SAMPLER + n, 0, |_| (ptr, class::UNIFORM_CONSTANT));
                Ok(self.emit(op::LOAD, st, &[var]))
            }
            Res::Heap { index, sampler: true, nonuniform } => {
                let index = self.val(index)?;
                self.heap_caps(nonuniform, cap::SAMPLED_IMAGE_ARRAY_DYNAMIC_INDEXING, cap::SAMPLED_IMAGE_ARRAY_NON_UNIFORM_INDEXING);
                let var = self.resource(set::SAMPLERS, 0, 0, |c| {
                    let arr = c.b.ty(Type::RuntimeArray(st, None));
                    (c.b.pointer(class::UNIFORM_CONSTANT, arr), class::UNIFORM_CONSTANT)
                });
                let p = self.emit(op::ACCESS_CHAIN, ptr, &[var, index]);
                let s = self.emit(op::LOAD, st, &[p]);
                if nonuniform {
                    self.b.decorate(index, deco::NON_UNIFORM, &[]);
                    self.b.decorate(p, deco::NON_UNIFORM, &[]);
                    self.b.decorate(s, deco::NON_UNIFORM, &[]);
                }
                Ok(s)
            }
            other => Err(format!("a sampler through {other:?}")),
        }
    }

    /// The coordinates `cs` (as many as the kind takes) as one value of floats or integers.
    fn coords(&mut self, cs: &[V], n: u32, scalar: u32) -> R<u32> {
        let mut ids = Vec::new();
        for &c in &cs[..n as usize] {
            if self.is_undef(c) {
                return Err("a coordinate left undefined".into());
            }
            ids.push(self.val(c)?);
        }
        Ok(if n == 1 {
            ids[0]
        } else {
            let t = self.b.vector(scalar, n);
            self.emit(op::COMPOSITE_CONSTRUCT, t, &ids)
        })
    }

    /// Constant offsets (`ConstOffset`), or None when all are undefined or zero.
    fn offsets(&mut self, os: &[V], n: u32) -> R<Option<u32>> {
        let mut vals = Vec::new();
        for &o in &os[..n as usize] {
            if self.is_undef(o) {
                vals.push(0);
                continue;
            }
            vals.push(self.m.int_value(o).ok_or("a sample offset that is not constant")? as i32);
        }
        if vals.iter().all(|&x| x == 0) {
            return Ok(None);
        }
        let it = self.b.ty(Type::Int(32, true));
        let parts: Vec<u32> = vals.iter().map(|&x| self.b.constant(it, &[x as u32])).collect();
        Ok(Some(if n == 1 {
            parts[0]
        } else {
            let t = self.b.vector(it, n);
            self.b.constant_composite(t, &parts)
        }))
    }

    /// The four channels of a sample or fetch result as the call's fields (status not given).
    fn four(&mut self, v: V, r: u32, scalar_float: bool, st: u32) -> R<()> {
        let f32t = self.b.f32();
        let u32t = self.b.u32();
        let scalar = match st {
            0 => f32t,
            1 => u32t,
            _ => self.b.ty(Type::Int(32, true)),
        };
        let mut fields = Vec::new();
        for k in 0..4 {
            let x = self.emit(op::COMPOSITE_EXTRACT, scalar, &[r, k]);
            let x = match (st, scalar_float) {
                (0, true) | (1, false) => x,
                (0, false) => self.emit(op::BITCAST, u32t, &[x]),
                (_, true) => self.emit(op::BITCAST, f32t, &[x]),
                (_, false) => self.emit(op::BITCAST, u32t, &[x]),
            };
            fields.push(Field::Id(x));
        }
        fields.push(Field::No("a resource read's status (CheckAccessFullyMapped)"));
        self.aggs.insert(v, fields);
        Ok(())
    }

    fn sample(&mut self, v: V, code: u32, a: &[V]) -> R<()> {
        if self.stage != Stage::Pixel && matches!(code, 60 | 61 | 64) {
            return Err("an implicit-level sample outside a pixel program".into());
        }
        let h = self.handle(a[0])?;
        let sh = self.handle(a[1])?;
        let (img, img_t, k, nonuniform) = self.image(h)?;
        let (_, _, _, _, n) = image_shape(k).ok_or("a sample of a buffer")?;
        let st = sampled_kind(h.props.map_or(0, |p| p.1)).unwrap_or(0);
        let smp = self.sampler(sh)?;
        let si_t = self.b.ty(Type::SampledImage(img_t));
        let si = self.emit(op::SAMPLED_IMAGE, si_t, &[img, smp]);
        if nonuniform {
            self.b.decorate(si, deco::NON_UNIFORM, &[]);
        }
        let f32t = self.b.f32();
        let coords = self.coords(&a[2..6], n, f32t)?;
        let offs = if k == kind::TEXTURE_CUBE || k == kind::TEXTURE_CUBE_ARRAY { None } else { self.offsets(&a[6..9], n - u32::from(matches!(k, kind::TEXTURE_1D_ARRAY | kind::TEXTURE_2D_ARRAY)))? };
        // image operands: mask then values in bit order (Bias 1, Lod 2, Grad 4, ConstOffset 8,
        // MinLod 0x80)
        let mut mask = 0u32;
        let mut vals = Vec::new();
        let mut dref = None;
        let tail = &a[9..];
        // The level clamp (Direct3D's `clamp` argument): MinLod, after the other operands.
        let mut clamp = None;
        let opcode = match code {
            60 => {
                clamp = Some(tail[0]);
                op::IMAGE_SAMPLE_IMPLICIT_LOD
            }
            61 => {
                clamp = Some(tail[1]);
                mask |= 1;
                vals.push(self.val(tail[0])?);
                op::IMAGE_SAMPLE_IMPLICIT_LOD
            }
            62 => {
                mask |= 2;
                vals.push(self.val(tail[0])?);
                op::IMAGE_SAMPLE_EXPLICIT_LOD
            }
            63 => {
                let m = match k {
                    kind::TEXTURE_1D | kind::TEXTURE_1D_ARRAY => 1,
                    kind::TEXTURE_3D | kind::TEXTURE_CUBE | kind::TEXTURE_CUBE_ARRAY => 3,
                    _ => 2,
                };
                clamp = Some(tail[6]);
                mask |= 4;
                let dx = self.coords(&tail[0..3], m, f32t)?;
                let dy = self.coords(&tail[3..6], m, f32t)?;
                vals.extend([dx, dy]);
                op::IMAGE_SAMPLE_EXPLICIT_LOD
            }
            64 => {
                clamp = Some(tail[1]);
                dref = Some(self.val(tail[0])?);
                op::IMAGE_SAMPLE_DREF_IMPLICIT_LOD
            }
            _ => {
                dref = Some(self.val(tail[0])?);
                mask |= 2;
                let z = self.f32c(0.0);
                vals.push(z);
                op::IMAGE_SAMPLE_DREF_EXPLICIT_LOD
            }
        };
        if let Some(o) = offs {
            mask |= 8;
            vals.push(o);
            self.b.capability(cap::IMAGE_GATHER_EXTENDED);
        }
        if let Some(c) = clamp
            && !self.is_undef(c)
        {
            mask |= 0x80;
            vals.push(self.val(c)?);
            self.b.capability(cap::MIN_LOD);
        }
        let mut ops = vec![si, coords];
        ops.extend(dref);
        if mask != 0 {
            ops.push(mask);
            ops.extend(vals);
        }
        if let Some(_d) = dref {
            // a compare gives one float, the same in every channel D3D returns
            let r = self.emit(opcode, f32t, &ops);
            let fields = vec![Field::Id(r), Field::Id(r), Field::Id(r), Field::Id(r), Field::No("a resource read's status (CheckAccessFullyMapped)")];
            self.aggs.insert(v, fields);
            return Ok(());
        }
        let scalar = match st {
            0 => f32t,
            1 => self.b.u32(),
            _ => self.b.ty(Type::Int(32, true)),
        };
        let v4 = self.b.vector(scalar, 4);
        let r = self.emit(opcode, v4, &ops);
        self.four(v, r, true, st)
    }

    fn gather(&mut self, v: V, code: u32, dx: &str, a: &[V]) -> R<()> {
        let h = self.handle(a[0])?;
        let sh = self.handle(a[1])?;
        let (img, img_t, k, nonuniform) = self.image(h)?;
        let (_, _, _, _, n) = image_shape(k).ok_or("a gather of a buffer")?;
        let st = sampled_kind(h.props.map_or(0, |p| p.1)).unwrap_or(0);
        let smp = self.sampler(sh)?;
        let si_t = self.b.ty(Type::SampledImage(img_t));
        let si = self.emit(op::SAMPLED_IMAGE, si_t, &[img, smp]);
        if nonuniform {
            self.b.decorate(si, deco::NON_UNIFORM, &[]);
        }
        let f32t = self.b.f32();
        let coords = self.coords(&a[2..6], n, f32t)?;
        let offs = if matches!(k, kind::TEXTURE_CUBE | kind::TEXTURE_CUBE_ARRAY) { None } else { self.offsets(&a[6..8], 2)? };
        let scalar = match st {
            0 => f32t,
            1 => self.b.u32(),
            _ => self.b.ty(Type::Int(32, true)),
        };
        let v4 = self.b.vector(scalar, 4);
        let mut ops = vec![si, coords];
        let opcode = if code == 73 {
            let ch = self.int_arg(a[8], "a gather channel")? as u32;
            ops.push(self.u32c(ch));
            op::IMAGE_GATHER
        } else {
            ops.push(self.val(a[9])?);
            op::IMAGE_DREF_GATHER
        };
        if let Some(o) = offs {
            self.b.capability(cap::IMAGE_GATHER_EXTENDED);
            ops.extend([8, o]);
        }
        let r = self.emit(opcode, v4, &ops);
        self.four(v, r, dx.ends_with(".f32"), st)
    }

    fn lod(&mut self, v: V, a: &[V]) -> R<()> {
        if self.stage != Stage::Pixel {
            return Err("a level query outside a pixel program".into());
        }
        let h = self.handle(a[0])?;
        let sh = self.handle(a[1])?;
        let (img, img_t, k, _) = self.image(h)?;
        let (_, arrayed, _, _, n) = image_shape(k).ok_or("a level query of a buffer")?;
        let smp = self.sampler(sh)?;
        let si_t = self.b.ty(Type::SampledImage(img_t));
        let si = self.emit(op::SAMPLED_IMAGE, si_t, &[img, smp]);
        let f32t = self.b.f32();
        let coords = self.coords(&a[2..5], n - arrayed, f32t)?;
        self.b.capability(cap::IMAGE_QUERY);
        let v2 = self.b.vector(f32t, 2);
        let q = self.emit(op::IMAGE_QUERY_LOD, v2, &[si, coords]);
        let clamped = self.int_arg(a[5], "a level query's clamp")? != 0;
        let r = self.emit(op::COMPOSITE_EXTRACT, f32t, &[q, if clamped { 0 } else { 1 }]);
        let id = self.def(v);
        self.emit_to(id, op::COPY_OBJECT, f32t, &[r]);
        Ok(())
    }

    fn texture_load(&mut self, v: V, dx: &str, a: &[V]) -> R<()> {
        let h = self.handle(a[0])?;
        let (img, _, k, _) = self.image(h)?;
        let uav = h.props.is_some_and(|p| p.0 & 0x1000 != 0);
        let st = sampled_kind(h.props.map_or(0, |p| p.1)).unwrap_or(0);
        let (_, _, ms, _, n) = image_shape(k).ok_or("a texture load of a buffer")?;
        let u32t = self.b.u32();
        let coords = self.coords(&a[2..5], n.min(3), u32t)?;
        let scalar = match st {
            0 => self.b.f32(),
            1 => u32t,
            _ => self.b.ty(Type::Int(32, true)),
        };
        let v4 = self.b.vector(scalar, 4);
        let mut ops = vec![img, coords];
        if !self.offsets(&a[5..8], 3).map(|o| o.is_none()).unwrap_or(false) {
            return Err("a texture load with offsets".into());
        }
        let r = if uav {
            let own = if ms == 1 { (0x40, vec![self.val(a[1])?]) } else { (0, vec![]) };
            let more = self.texel_ops(false, own.0, &own.1);
            ops.extend(more);
            self.emit(op::IMAGE_READ, v4, &ops)
        } else {
            if ms == 1 {
                ops.extend([0x40, self.val(a[1])?]);
            } else {
                ops.extend([2, self.val(a[1])?]);
            }
            self.emit(op::IMAGE_FETCH, v4, &ops)
        };
        self.four(v, r, dx.ends_with(".f32"), st)
    }

    fn buffer_load(&mut self, v: V, dx: &str, a: &[V]) -> R<()> {
        let h = self.handle(a[0])?;
        let k = h.props.map_or(0, |p| p.0 & 0xFF);
        if k != kind::TYPED_BUFFER {
            return Err(format!("a typed buffer load through a resource of kind {k}"));
        }
        let (img, _, _, _) = self.image(h)?;
        let uav = h.props.is_some_and(|p| p.0 & 0x1000 != 0);
        let st = sampled_kind(h.props.map_or(0, |p| p.1)).unwrap_or(0);
        let i = self.val(a[1])?;
        let scalar = match st {
            0 => self.b.f32(),
            1 => self.b.u32(),
            _ => self.b.ty(Type::Int(32, true)),
        };
        let v4 = self.b.vector(scalar, 4);
        let mut ops = vec![img, i];
        if uav {
            ops.extend(self.texel_ops(false, 0, &[]));
        }
        let r = self.emit(if uav { op::IMAGE_READ } else { op::IMAGE_FETCH }, v4, &ops);
        self.four(v, r, dx.ends_with(".f32"), st)
    }

    fn dimensions(&mut self, v: V, a: &[V]) -> R<()> {
        let h = self.handle(a[0])?;
        let u32t = self.b.u32();
        let props = h.props.ok_or("a size query without the handle's properties")?;
        let k = props.0 & 0xFF;
        if k == kind::STRUCTURED_BUFFER {
            return Err("the size of a structured buffer".into());
        }
        if k == kind::RAW_BUFFER {
            // a raw view's bytes: its dwords (the block's runtime array) times 4
            let (var, prefix, nonuniform) = self.raw_var(h, "a size query")?;
            let block = if prefix.is_empty() {
                var
            } else {
                let ptr_t = self.type_of_pointer_element(var)?;
                let p = self.emit(op::ACCESS_CHAIN, ptr_t, &[var, prefix[0]]);
                if nonuniform {
                    self.b.decorate(p, deco::NON_UNIFORM, &[]);
                }
                p
            };
            let n = self.emit(op::ARRAY_LENGTH, u32t, &[block, 0]);
            let four = self.u32c(4);
            let bytes = self.emit(op::I_MUL, u32t, &[n, four]);
            let mut fields = vec![Field::No("a size component a raw buffer does not have"); 4];
            fields[0] = Field::Id(bytes);
            self.aggs.insert(v, fields);
            return Ok(());
        }
        let (img, _, _, _) = self.image(h)?;
        self.b.capability(cap::IMAGE_QUERY);
        let uav = props.0 & 0x1000 != 0;
        let mut fields = vec![Field::No("a size component the resource does not have"); 4];
        if k == kind::TYPED_BUFFER {
            let w = self.emit(op::IMAGE_QUERY_SIZE, u32t, &[img]);
            fields[0] = Field::Id(w);
            self.aggs.insert(v, fields);
            return Ok(());
        }
        let (_, arrayed, ms, _, n) = image_shape(k).ok_or("a size query of an unknown kind")?;
        // size components: the coordinate count (a cube's 2 plus its array layer)
        let comps = match k {
            kind::TEXTURE_CUBE => 2,
            kind::TEXTURE_CUBE_ARRAY => 3,
            _ => n,
        };
        let st = if comps == 1 { u32t } else { self.b.vector(u32t, comps) };
        let size = if uav || ms == 1 {
            self.emit(op::IMAGE_QUERY_SIZE, st, &[img])
        } else {
            let mip = self.val(a[1])?;
            self.emit(op::IMAGE_QUERY_SIZE_LOD, st, &[img, mip])
        };
        for c in 0..comps {
            fields[c as usize] = Field::Id(if comps == 1 { size } else { self.emit(op::COMPOSITE_EXTRACT, u32t, &[size, c]) });
        }
        let _ = arrayed;
        // the fourth: mip levels (samples for a multisampled texture; none for a storage one)
        fields[3] = if ms == 1 {
            Field::Id(self.emit(op::IMAGE_QUERY_SAMPLES, u32t, &[img]))
        } else if uav {
            Field::No("the level count of a storage texture")
        } else {
            Field::Id(self.emit(op::IMAGE_QUERY_LEVELS, u32t, &[img]))
        };
        self.aggs.insert(v, fields);
        Ok(())
    }

    // ---- inputs and outputs ----

    fn builtin_in(&mut self, b: u32, ty: u32, flat: bool) -> u32 {
        if let Some(&v) = self.builtins.get(&(class::INPUT, b)) {
            return v;
        }
        let ptr = self.b.pointer(class::INPUT, ty);
        let var = self.b.variable(ptr, class::INPUT, None);
        self.b.decorate(var, deco::BUILT_IN, &[b]);
        if flat && self.stage == Stage::Pixel {
            self.b.decorate(var, deco::FLAT, &[]);
        }
        self.interface.push(var);
        self.builtins.insert((class::INPUT, b), var);
        var
    }

    fn builtin_out(&mut self, b: u32, ty: u32) -> u32 {
        if let Some(&v) = self.builtins.get(&(class::OUTPUT, b)) {
            return v;
        }
        let ptr = self.b.pointer(class::OUTPUT, ty);
        let var = self.b.variable(ptr, class::OUTPUT, None);
        self.b.decorate(var, deco::BUILT_IN, &[b]);
        self.interface.push(var);
        self.builtins.insert((class::OUTPUT, b), var);
        var
    }

    /// The scalar type of a signature element's channel: (type, signed).
    fn element_scalar(&mut self, e: &SigElement) -> R<(u32, bool)> {
        Ok(match e.comp {
            9 => (self.b.f32(), false),
            5 => (self.b.u32(), false),
            4 => (self.b.ty(Type::Int(32, true)), true),
            1 => (self.b.u32(), false),
            c => return Err(format!("a signature element of component type {c}")),
        })
    }

    /// A user (located) interface variable for `e`: a vector of its channels at its register
    /// and first channel.
    fn located(&mut self, class_: u32, e: &SigElement, location: u32) -> R<Io> {
        let (scalar, signed) = self.element_scalar(e)?;
        let cols = u32::from(e.cols.max(1));
        let ty = if cols == 1 { scalar } else { self.b.vector(scalar, cols) };
        let ptr = self.b.pointer(class_, ty);
        let var = self.b.variable(ptr, class_, None);
        self.b.decorate(var, deco::LOCATION, &[location]);
        if e.col != 0 {
            self.b.decorate(var, deco::COMPONENT, &[u32::from(e.col)]);
        }
        let dir = if class_ == class::INPUT { "in" } else { "out" };
        self.b.name(var, &format!("{dir}.{}{}", e.name, e.index));
        if class_ == class::INPUT && self.stage == Stage::Pixel {
            // DXIL interpolation modes: 1 constant, 2 linear, 3 centroid, 4 noperspective,
            // 5 noperspective centroid, 6 sample, 7 noperspective sample.
            let mode = if e.comp != 9 { 1 } else { e.interp };
            match mode {
                0 | 2 => {}
                1 => self.b.decorate(var, deco::FLAT, &[]),
                3 => self.b.decorate(var, deco::CENTROID, &[]),
                4 => self.b.decorate(var, deco::NO_PERSPECTIVE, &[]),
                5 => {
                    self.b.decorate(var, deco::NO_PERSPECTIVE, &[]);
                    self.b.decorate(var, deco::CENTROID, &[]);
                }
                6 | 7 => {
                    self.b.capability(cap::SAMPLE_RATE_SHADING);
                    if mode == 7 {
                        self.b.decorate(var, deco::NO_PERSPECTIVE, &[]);
                    }
                    self.b.decorate(var, deco::SAMPLE, &[]);
                }
                m => return Err(format!("interpolation mode {m}")),
            }
        }
        self.interface.push(var);
        Ok(Io { var, scalar, signed, cols, array: false, read: Read::Plain })
    }

    fn load_input(&mut self, id: usize, col: u32) -> R<u32> {
        let e = self.s.inputs.get(id).cloned().ok_or("an input element the signature does not have")?;
        let io = match self.inputs.get(&id) {
            Some(io) => *io,
            None => {
                let u32t = self.b.u32();
                let f32t = self.b.f32();
                let io = match (self.stage, e.kind) {
                    (Stage::Pixel, 0) if self.per_vertex.contains(&id) => self.per_vertex_input(id, &e)?,
                    (Stage::Vertex, 0) | (Stage::Pixel, 0) => {
                        let row = e.row.ok_or("an arbitrary input without a register")?;
                        self.located(class::INPUT, &e, row)?
                    }
                    (Stage::Vertex, 1 | 2) => {
                        self.b.capability(cap::DRAW_PARAMETERS);
                        let (b, base) = if e.kind == 1 { (builtin::VERTEX_INDEX, builtin::BASE_VERTEX) } else { (builtin::INSTANCE_INDEX, builtin::BASE_INSTANCE) };
                        let var = self.builtin_in(b, u32t, false);
                        let base = self.builtin_in(base, u32t, false);
                        Io { var, scalar: u32t, signed: false, cols: 1, array: false, read: Read::LessBase(base) }
                    }
                    (Stage::Pixel, 3) => {
                        let v4 = self.b.vector(f32t, 4);
                        let var = self.builtin_in(builtin::FRAG_COORD, v4, false);
                        Io { var, scalar: f32t, signed: false, cols: 4, array: false, read: Read::FragCoord }
                    }
                    (Stage::Pixel, 13) => {
                        let bool_t = self.b.bool();
                        let var = self.builtin_in(builtin::FRONT_FACING, bool_t, false);
                        Io { var, scalar: bool_t, signed: false, cols: 1, array: false, read: Read::FrontFace }
                    }
                    (Stage::Pixel, 12) => {
                        self.b.capability(cap::SAMPLE_RATE_SHADING);
                        let var = self.builtin_in(builtin::SAMPLE_ID, u32t, true);
                        Io { var, scalar: u32t, signed: false, cols: 1, array: false, read: Read::Plain }
                    }
                    (Stage::Pixel, 10) => {
                        self.b.capability(cap::GEOMETRY);
                        let var = self.builtin_in(builtin::PRIMITIVE_ID, u32t, true);
                        Io { var, scalar: u32t, signed: false, cols: 1, array: false, read: Read::Plain }
                    }
                    // SV_Barycentrics: the weights of the primitive's three vertices, with
                    // perspective (linear) or without (noperspective).
                    (Stage::Pixel, 28) => {
                        let b = match e.interp {
                            2 => builtin::BARY_COORD,
                            4 => builtin::BARY_COORD_NO_PERSP,
                            m => return Err(format!("barycentrics of interpolation mode {m}")),
                        };
                        self.b.extension("SPV_KHR_fragment_shader_barycentric");
                        self.b.capability(cap::FRAGMENT_BARYCENTRIC);
                        let v3 = self.b.vector(f32t, 3);
                        let var = self.builtin_in(b, v3, false);
                        Io { var, scalar: f32t, signed: false, cols: 3, array: false, read: Read::Plain }
                    }
                    (_, k) => return Err(format!("an input of system value {k} ({})", e.name)),
                };
                self.inputs.insert(id, io);
                io
            }
        };
        if col >= io.cols {
            return Err("an input channel past its element".into());
        }
        let u32t = self.b.u32();
        let f32t = self.b.f32();
        let x = if io.array {
            // a per-vertex element read as a constant: the provoking vertex's (vertex 0)
            return self.load_vertex_input(id, col, 0);
        } else if io.cols == 1 {
            self.emit(op::LOAD, io.scalar, &[io.var])
        } else {
            let p = self.b.pointer(class::INPUT, io.scalar);
            let k = self.u32c(col);
            let ptr = self.emit(op::ACCESS_CHAIN, p, &[io.var, k]);
            self.emit(op::LOAD, io.scalar, &[ptr])
        };
        Ok(match io.read {
            Read::Plain if io.signed => self.emit(op::BITCAST, u32t, &[x]),
            Read::Plain => x,
            Read::FragCoord if col == 3 => {
                let one = self.f32c(1.0);
                self.emit(op::F_DIV, f32t, &[one, x])
            }
            Read::FragCoord => x,
            Read::FrontFace => {
                let (all, none) = (self.u32c(u32::MAX), self.u32c(0));
                self.emit(op::SELECT, u32t, &[x, all, none])
            }
            Read::LessBase(base) => {
                let b = self.emit(op::LOAD, u32t, &[base]);
                self.emit(op::I_SUB, u32t, &[x, b])
            }
            Read::Distance(_) => return Err("a geometry program's distance read as another stage's input".into()),
        })
    }

    /// An arbitrary pixel input read per vertex (`attributeAtVertex`): an array of the three
    /// vertices' values (`PerVertexKHR`) at the element's register.
    fn per_vertex_input(&mut self, id: usize, e: &SigElement) -> R<Io> {
        let row = e.row.ok_or("a per-vertex input without a register")?;
        let (scalar, signed) = self.element_scalar(e)?;
        let cols = u32::from(e.cols.max(1));
        let ty = if cols == 1 { scalar } else { self.b.vector(scalar, cols) };
        let three = self.u32c(3);
        let arr = self.b.ty(Type::Array(ty, three, None));
        let ptr = self.b.pointer(class::INPUT, arr);
        let var = self.b.variable(ptr, class::INPUT, None);
        self.b.extension("SPV_KHR_fragment_shader_barycentric");
        self.b.capability(cap::FRAGMENT_BARYCENTRIC);
        self.b.decorate(var, deco::PER_VERTEX, &[]);
        self.b.decorate(var, deco::LOCATION, &[row]);
        if e.col != 0 {
            self.b.decorate(var, deco::COMPONENT, &[u32::from(e.col)]);
        }
        self.b.name(var, &format!("in.{}{}", e.name, e.index));
        self.interface.push(var);
        let _ = id;
        Ok(Io { var, scalar, signed, cols, array: true, read: Read::Plain })
    }

    /// Channel `col` of vertex `k` (of the three) of a geometry program's input: an arbitrary
    /// element an array at its location, the position the `gl_in[]` block's.
    fn load_geometry_input(&mut self, id: usize, col: u32, k: u32) -> R<u32> {
        let e = self.s.inputs.get(id).cloned().ok_or("an input element the signature does not have")?;
        let f32t = self.b.f32();
        let three = self.u32c(3);
        let io = match self.inputs.get(&id) {
            Some(io) => *io,
            None => {
                let io = match e.kind {
                    0 => {
                        let row = e.row.ok_or("an arbitrary input without a register")?;
                        let (scalar, signed) = self.element_scalar(&e)?;
                        let cols = u32::from(e.cols.max(1));
                        let ty = if cols == 1 { scalar } else { self.b.vector(scalar, cols) };
                        let arr = self.b.ty(Type::Array(ty, three, None));
                        let ptr = self.b.pointer(class::INPUT, arr);
                        let var = self.b.variable(ptr, class::INPUT, None);
                        self.b.decorate(var, deco::LOCATION, &[row]);
                        if e.col != 0 {
                            self.b.decorate(var, deco::COMPONENT, &[u32::from(e.col)]);
                        }
                        self.b.name(var, &format!("in.{}{}", e.name, e.index));
                        self.interface.push(var);
                        Io { var, scalar, signed, cols, array: true, read: Read::Plain }
                    }
                    3 => {
                        let v4 = self.b.vector(f32t, 4);
                        let block = self.b.structure(&[v4]);
                        self.b.decorate(block, deco::BLOCK, &[]);
                        self.b.member_decorate(block, 0, deco::BUILT_IN, &[builtin::POSITION]);
                        let arr = self.b.ty(Type::Array(block, three, None));
                        let ptr = self.b.pointer(class::INPUT, arr);
                        let var = self.b.variable(ptr, class::INPUT, None);
                        self.b.name(var, "gl_in");
                        self.interface.push(var);
                        Io { var, scalar: f32t, signed: false, cols: 4, array: true, read: Read::FragCoord }
                    }
                    6 | 7 => {
                        // The vertex program's ClipDistance / CullDistance array (one per kind,
                        // the elements in semantic-index order, each its channels), per vertex.
                        let (b, c) = if e.kind == 6 { (builtin::CLIP_DISTANCE, cap::CLIP_DISTANCE) } else { (builtin::CULL_DISTANCE, cap::CULL_DISTANCE) };
                        self.b.capability(c);
                        let (base, total) = distance_slot(&self.s.inputs, e.kind, e.index);
                        let len = self.u32c(total);
                        let one = self.b.ty(Type::Array(f32t, len, None));
                        let arr = self.b.ty(Type::Array(one, three, None));
                        let var = self.builtin_in(b, arr, false);
                        Io { var, scalar: f32t, signed: false, cols: u32::from(e.cols.max(1)), array: true, read: Read::Distance(base) }
                    }
                    k => return Err(format!("a geometry input of system value {k} ({})", e.name)),
                };
                self.inputs.insert(id, io);
                io
            }
        };
        if col >= io.cols || k > 2 {
            return Err("a geometry input read past its element".into());
        }
        let p = self.b.pointer(class::INPUT, io.scalar);
        let kk = self.u32c(k);
        let c = self.u32c(col);
        let ptr = if io.read == Read::FragCoord {
            let member = self.u32c(0);
            self.emit(op::ACCESS_CHAIN, p, &[io.var, kk, member, c])
        } else if let Read::Distance(base) = io.read {
            let at = self.u32c(base + col);
            self.emit(op::ACCESS_CHAIN, p, &[io.var, kk, at])
        } else if io.cols == 1 {
            self.emit(op::ACCESS_CHAIN, p, &[io.var, kk])
        } else {
            self.emit(op::ACCESS_CHAIN, p, &[io.var, kk, c])
        };
        let x = self.emit(op::LOAD, io.scalar, &[ptr]);
        let u32t = self.b.u32();
        Ok(if io.signed { self.emit(op::BITCAST, u32t, &[x]) } else { x })
    }

    /// Channel `col` of vertex `k` of a per-vertex pixel input.
    fn load_vertex_input(&mut self, id: usize, col: u32, k: u32) -> R<u32> {
        if !self.per_vertex.contains(&id) {
            return Err("a per-vertex read of an input not read per vertex".into());
        }
        let io = match self.inputs.get(&id) {
            Some(io) => *io,
            None => {
                let e = self.s.inputs.get(id).cloned().ok_or("an input element the signature does not have")?;
                let io = self.per_vertex_input(id, &e)?;
                self.inputs.insert(id, io);
                io
            }
        };
        if col >= io.cols || k > 2 {
            return Err("a per-vertex read past its element".into());
        }
        let p = self.b.pointer(class::INPUT, io.scalar);
        let kk = self.u32c(k);
        let ptr = if io.cols == 1 {
            self.emit(op::ACCESS_CHAIN, p, &[io.var, kk])
        } else {
            let c = self.u32c(col);
            self.emit(op::ACCESS_CHAIN, p, &[io.var, kk, c])
        };
        let x = self.emit(op::LOAD, io.scalar, &[ptr]);
        let u32t = self.b.u32();
        Ok(if io.signed { self.emit(op::BITCAST, u32t, &[x]) } else { x })
    }

    /// A mesh program's output: channel `col` of element `id` (of the per-primitive signature
    /// when `prim`) of vertex or primitive `at`, each element an array over the declared maximum.
    fn store_mesh_output(&mut self, prim: bool, id: usize, col: u32, x: u32, float: bool, at: u32) -> R<()> {
        let m = self.s.mesh.ok_or("a mesh program without its maxima")?;
        let key = if prim { id + (1 << 16) } else { id };
        let io = match self.outputs.get(&key) {
            Some(io) => *io,
            None => {
                let e = if prim { self.s.prims.get(id) } else { self.s.outputs.get(id) }.cloned().ok_or("a mesh output the signature does not have")?;
                let n = self.u32c(if prim { m.max_primitives } else { m.max_vertices });
                let f32t = self.b.f32();
                let io = match (prim, e.kind) {
                    (_, 0) => {
                        let row = e.row.ok_or("a mesh output without a register")?;
                        let (scalar, signed) = self.element_scalar(&e)?;
                        let cols = u32::from(e.cols.max(1));
                        let ty = if cols == 1 { scalar } else { self.b.vector(scalar, cols) };
                        let arr = self.b.ty(Type::Array(ty, n, None));
                        let ptr = self.b.pointer(class::OUTPUT, arr);
                        let var = self.b.variable(ptr, class::OUTPUT, None);
                        self.b.decorate(var, deco::LOCATION, &[row]);
                        if e.col != 0 {
                            self.b.decorate(var, deco::COMPONENT, &[u32::from(e.col)]);
                        }
                        if prim {
                            self.b.decorate(var, deco::PER_PRIMITIVE, &[]);
                        }
                        self.b.name(var, &format!("out.{}{}", e.name, e.index));
                        self.interface.push(var);
                        Io { var, scalar, signed, cols, array: true, read: Read::Plain }
                    }
                    (false, 3 | 6 | 7) => {
                        // The position (and the clip and cull distances) in a per-vertex
                        // block, as GLSL's gl_MeshVerticesEXT[] (the form drivers expect;
                        // llvmpipe draws nothing from a bare array).
                        let var = match self.mesh_position {
                            Some(var) => var,
                            None => {
                                let v4 = self.b.vector(f32t, 4);
                                let mut members = vec![v4];
                                let mut built = vec![builtin::POSITION];
                                for (kind, b, c) in [(6, builtin::CLIP_DISTANCE, cap::CLIP_DISTANCE), (7, builtin::CULL_DISTANCE, cap::CULL_DISTANCE)] {
                                    let total = distance_slot(&self.s.outputs, kind, u32::MAX).1;
                                    if total > 0 {
                                        self.b.capability(c);
                                        let len = self.u32c(total);
                                        members.push(self.b.ty(Type::Array(f32t, len, None)));
                                        built.push(b);
                                    }
                                }
                                let block = self.b.structure(&members);
                                self.b.decorate(block, deco::BLOCK, &[]);
                                for (k, &b) in built.iter().enumerate() {
                                    self.b.member_decorate(block, k as u32, deco::BUILT_IN, &[b]);
                                }
                                let arr = self.b.ty(Type::Array(block, n, None));
                                let ptr = self.b.pointer(class::OUTPUT, arr);
                                let var = self.b.variable(ptr, class::OUTPUT, None);
                                self.b.name(var, "gl_MeshVerticesEXT");
                                self.interface.push(var);
                                self.mesh_position = Some(var);
                                var
                            }
                        };
                        if e.kind != 3 {
                            let member = 1 + u32::from(e.kind == 7 && distance_slot(&self.s.outputs, 6, u32::MAX).1 > 0);
                            let (base, _) = distance_slot(&self.s.outputs, e.kind, e.index);
                            self.distance_at.insert(key, (member, base));
                        }
                        let cols = if e.kind == 3 { 4 } else { u32::from(e.cols.max(1)) };
                        Io { var, scalar: f32t, signed: false, cols, array: true, read: Read::Plain }
                    }
                    (p, k) => return Err(format!("a mesh {} output of system value {k} ({})", if p { "primitive" } else { "vertex" }, e.name)),
                };
                self.outputs.insert(key, io);
                io
            }
        };
        if col >= io.cols {
            return Err("an output channel past its element".into());
        }
        let f32t = self.b.f32();
        let is_f = io.scalar == f32t;
        let value = if is_f == float && !io.signed { x } else { self.emit(op::BITCAST, io.scalar, &[x]) };
        let ptr_t = self.b.pointer(class::OUTPUT, io.scalar);
        let p = if self.mesh_position == Some(io.var) {
            let (member, base) = self.distance_at.get(&key).copied().unwrap_or((0, 0));
            let (member, k) = (self.u32c(member), self.u32c(base + col));
            self.emit(op::ACCESS_CHAIN, ptr_t, &[io.var, at, member, k])
        } else if io.cols == 1 {
            self.emit(op::ACCESS_CHAIN, ptr_t, &[io.var, at])
        } else {
            let k = self.u32c(col);
            self.emit(op::ACCESS_CHAIN, ptr_t, &[io.var, at, k])
        };
        self.void(op::STORE, &[p, value]);
        Ok(())
    }

    fn store_output(&mut self, id: usize, col: u32, x: u32, float: bool) -> R<()> {
        let e = self.s.outputs.get(id).cloned().ok_or("an output element the signature does not have")?;
        let io = match self.outputs.get(&id) {
            Some(io) => *io,
            None => {
                let f32t = self.b.f32();
                let u32t = self.b.u32();
                // A geometry program's outputs are a vertex program's.
                let stage = if self.stage == Stage::Geometry { Stage::Vertex } else { self.stage };
                let io = match (stage, e.kind) {
                    (Stage::Vertex, 0) => {
                        let row = e.row.ok_or("an arbitrary output without a register")?;
                        self.located(class::OUTPUT, &e, row)?
                    }
                    (Stage::Pixel, 16) => self.located(class::OUTPUT, &e, e.index)?,
                    (Stage::Vertex, 3) => {
                        let v4 = self.b.vector(f32t, 4);
                        let var = self.builtin_out(builtin::POSITION, v4);
                        Io { var, scalar: f32t, signed: false, cols: 4, array: false, read: Read::Plain }
                    }
                    (Stage::Vertex, 6 | 7) => {
                        // One float array per kind: the elements in semantic-index order, each
                        // its channels (as Direct3D numbers the distances).
                        let (b, c) = if e.kind == 6 { (builtin::CLIP_DISTANCE, cap::CLIP_DISTANCE) } else { (builtin::CULL_DISTANCE, cap::CULL_DISTANCE) };
                        self.b.capability(c);
                        let (base, total) = distance_slot(&self.s.outputs, e.kind, e.index);
                        let len = self.u32c(total);
                        let arr = self.b.ty(Type::Array(f32t, len, None));
                        let var = self.builtin_out(b, arr);
                        self.distance_at.insert(id, (0, base));
                        Io { var, scalar: f32t, signed: false, cols: u32::from(e.cols.max(1)), array: true, read: Read::Plain }
                    }
                    (Stage::Vertex, 4 | 5) => {
                        let (b, c) = if e.kind == 4 { (builtin::LAYER, cap::SHADER_LAYER) } else { (builtin::VIEWPORT_INDEX, cap::SHADER_VIEWPORT_INDEX) };
                        self.b.capability(c);
                        let var = self.builtin_out(b, u32t);
                        Io { var, scalar: u32t, signed: false, cols: 1, array: false, read: Read::Plain }
                    }
                    (Stage::Pixel, 17..=19) => {
                        self.depth_mode = Some(match e.kind {
                            18 => exec::DEPTH_LESS,
                            19 => exec::DEPTH_GREATER,
                            _ => exec::DEPTH_REPLACING,
                        });
                        let var = self.builtin_out(builtin::FRAG_DEPTH, f32t);
                        Io { var, scalar: f32t, signed: false, cols: 1, array: false, read: Read::Plain }
                    }
                    (Stage::Pixel, 20) => {
                        self.b.extension("SPV_EXT_shader_stencil_export");
                        self.b.capability(cap::STENCIL_EXPORT);
                        self.stencil = true;
                        let it = self.b.ty(Type::Int(32, true));
                        let var = self.builtin_out(builtin::FRAG_STENCIL_REF, it);
                        Io { var, scalar: it, signed: true, cols: 1, array: false, read: Read::Plain }
                    }
                    (Stage::Pixel, 14) => {
                        let one = self.u32c(1);
                        let arr = self.b.ty(Type::Array(u32t, one, None));
                        let var = self.builtin_out(builtin::SAMPLE_MASK, arr);
                        Io { var, scalar: u32t, signed: false, cols: 1, array: true, read: Read::Plain }
                    }
                    (_, k) => return Err(format!("an output of system value {k} ({})", e.name)),
                };
                self.outputs.insert(id, io);
                io
            }
        };
        if col >= io.cols {
            return Err("an output channel past its element".into());
        }
        let f32t = self.b.f32();
        // the value as the variable's channel type
        let is_f = io.scalar == f32t;
        let value = if is_f == float && !io.signed { x } else { self.emit(op::BITCAST, io.scalar, &[x]) };
        let ptr_t = self.b.pointer(class::OUTPUT, io.scalar);
        if io.array {
            let at = self.distance_at.get(&id).map_or(0, |&(_, base)| base + col);
            let z = self.u32c(at);
            let p = self.emit(op::ACCESS_CHAIN, ptr_t, &[io.var, z]);
            self.void(op::STORE, &[p, value]);
        } else if io.cols == 1 {
            self.void(op::STORE, &[io.var, value]);
        } else {
            let k = self.u32c(col);
            let p = self.emit(op::ACCESS_CHAIN, ptr_t, &[io.var, k]);
            self.void(op::STORE, &[p, value]);
        }
        Ok(())
    }

    // ---- wave operations ----

    fn wave(&mut self, v: V, ret: Ty, code: u32, dx: &str, a: &[V]) -> R<()> {
        let u32t = self.b.u32();
        let bool_t = self.b.bool();
        self.b.capability(cap::GROUP_NON_UNIFORM);
        let sg = self.u32c(mem::SUBGROUP);
        let r = match code {
            // waveIsFirstLane
            110 => self.emit(op::GROUP_NON_UNIFORM_ELECT, bool_t, &[sg]),
            // waveGetLaneIndex, waveGetLaneCount
            111 => {
                let var = self.builtin_in(builtin::SUBGROUP_LOCAL_INVOCATION_ID, u32t, true);
                self.emit(op::LOAD, u32t, &[var])
            }
            112 => {
                let var = self.builtin_in(builtin::SUBGROUP_SIZE, u32t, true);
                self.emit(op::LOAD, u32t, &[var])
            }
            // waveAnyTrue, waveAllTrue, waveActiveAllEqual
            113 | 114 => {
                self.b.capability(cap::GROUP_NON_UNIFORM_VOTE);
                let x = self.val(a[0])?;
                self.emit(if code == 113 { op::GROUP_NON_UNIFORM_ANY } else { op::GROUP_NON_UNIFORM_ALL }, bool_t, &[sg, x])
            }
            // waveActiveBallot: four dwords
            116 => {
                self.b.capability(cap::GROUP_NON_UNIFORM_BALLOT);
                let x = self.val(a[0])?;
                let v4 = self.b.vector(u32t, 4);
                let b = self.emit(op::GROUP_NON_UNIFORM_BALLOT, v4, &[sg, x]);
                let mut fields = Vec::new();
                for k in 0..4 {
                    fields.push(Field::Id(self.emit(op::COMPOSITE_EXTRACT, u32t, &[b, k])));
                }
                self.aggs.insert(v, fields);
                return Ok(());
            }
            // waveReadLaneAt(value, lane), waveReadLaneFirst(value)
            117 => {
                self.b.capability(cap::GROUP_NON_UNIFORM_SHUFFLE);
                let t = self.ty(self.type_of(a[0]))?;
                let (x, l) = (self.val(a[0])?, self.val(a[1])?);
                self.emit(op::GROUP_NON_UNIFORM_SHUFFLE, t, &[sg, x, l])
            }
            118 => {
                self.b.capability(cap::GROUP_NON_UNIFORM_BALLOT);
                let t = self.ty(self.type_of(a[0]))?;
                let x = self.val(a[0])?;
                self.emit(op::GROUP_NON_UNIFORM_BROADCAST_FIRST, t, &[sg, x])
            }
            // waveActiveOp(value, op, signed), wavePrefixOp(value, op, signed): op 0 sum,
            // 1 product, 2 min, 3 max; signed 1 for signed integers.
            119 | 121 => {
                self.b.capability(cap::GROUP_NON_UNIFORM_ARITHMETIC);
                let xt = self.type_of(a[0]);
                let t = self.ty(xt)?;
                let x = self.val(a[0])?;
                let which = self.int_arg(a[1], "a wave operation")?;
                let signed = self.int_arg(a[2], "a wave operation's sign")? != 0;
                let float = self.is_float(xt);
                let o = match (which, float, signed) {
                    (0, true, _) => op::GROUP_NON_UNIFORM_F_ADD,
                    (0, false, _) => op::GROUP_NON_UNIFORM_I_ADD,
                    (1, true, _) => op::GROUP_NON_UNIFORM_F_MUL,
                    (1, false, _) => op::GROUP_NON_UNIFORM_I_MUL,
                    (2, true, _) => op::GROUP_NON_UNIFORM_F_MIN,
                    (2, false, true) => op::GROUP_NON_UNIFORM_S_MIN,
                    (2, false, false) => op::GROUP_NON_UNIFORM_U_MIN,
                    (3, true, _) => op::GROUP_NON_UNIFORM_F_MAX,
                    (3, false, true) => op::GROUP_NON_UNIFORM_S_MAX,
                    (3, false, false) => op::GROUP_NON_UNIFORM_U_MAX,
                    _ => return Err(format!("wave operation {which}")),
                };
                // Reduce 0, ExclusiveScan 2 (DXIL's prefix operations exclude the lane).
                let group = if code == 119 { 0 } else { 2 };
                self.emit(o, t, &[sg, group, x])
            }
            // waveActiveBit(value, op): 0 and, 1 or, 2 xor
            120 => {
                self.b.capability(cap::GROUP_NON_UNIFORM_ARITHMETIC);
                let t = self.ty(self.type_of(a[0]))?;
                let x = self.val(a[0])?;
                let o = match self.int_arg(a[1], "a wave bit operation")? {
                    0 => op::GROUP_NON_UNIFORM_BITWISE_AND,
                    1 => op::GROUP_NON_UNIFORM_BITWISE_OR,
                    2 => op::GROUP_NON_UNIFORM_BITWISE_XOR,
                    w => return Err(format!("wave bit operation {w}")),
                };
                self.emit(o, t, &[sg, 0, x])
            }
            // quadReadLaneAt(value, lane), quadOp(value, op: 0 across x, 1 across y, 2 diagonal)
            122 | 123 => {
                self.b.capability(cap::GROUP_NON_UNIFORM_QUAD);
                let t = self.ty(self.type_of(a[0]))?;
                let x = self.val(a[0])?;
                let k = self.int_arg(a[1], "a quad lane or direction")? as u32;
                let kc = self.u32c(k);
                self.emit(if code == 122 { op::GROUP_NON_UNIFORM_QUAD_BROADCAST } else { op::GROUP_NON_UNIFORM_QUAD_SWAP }, t, &[sg, x, kc])
            }
            // waveAllBitCount, wavePrefixBitCount
            135 | 136 => {
                self.b.capability(cap::GROUP_NON_UNIFORM_BALLOT);
                let x = self.val(a[0])?;
                let v4 = self.b.vector(u32t, 4);
                let b = self.emit(op::GROUP_NON_UNIFORM_BALLOT, v4, &[sg, x]);
                self.emit(op::GROUP_NON_UNIFORM_BALLOT_BIT_COUNT, u32t, &[sg, if code == 135 { 0 } else { 2 }, b])
            }
            _ => return Err(format!("dx.op.{dx} (opcode {code}) has no SPIR-V form written yet")),
        };
        let rt = self.ty(ret)?;
        let id = self.def(v);
        self.emit_to(id, op::COPY_OBJECT, rt, &[r]);
        Ok(())
    }
}

