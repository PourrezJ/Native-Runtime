//! SPIR-V as a pipeline's programs bring it, read and fitted to the pipeline before Vulkan is
//! given it. A program comes as the translator wrote it (`crates/xlate`, `emit::spirv`), with
//! the binding contract of its module notes:
//!
//! | program's (set, binding)                  | what it is                                        |
//! |-------------------------------------------|---------------------------------------------------|
//! | set 0 binding 0                           | user data: the root's 32-bit constants at b0, space 0 (or a root CBV there) |
//! | set 0 binding 1 + n                       | static sampler `s<n>`, space 0                    |
//! | set 1 binding i                           | root view b/t/u<i>, space 1                       |
//! | set 2, any binding                        | the view heap, indexed directly                   |
//! | set 3 binding 0                           | the sampler heap, indexed directly                |
//!
//! (In set 2 every binding is a kind of view: textures and typed buffers by shape and element,
//! raw and constant buffers, R32_UINT storage images at 112 + shape and R64_UINT storage images
//! at 128 + shape for texture atomics; here the pictures among them read the view heap's
//! picture set and the rest its buffer set, `crate::views`, by the variable's type: `Var::picture`.)
//!
//! What this module does to a program (each change is a literal rewritten, or a decoration,
//! capability or extension added): every resource variable is moved to the place the
//! pipeline's layout gives it (`patch_binding`: the facade's own sets, `crate::pipelines`
//! says which); a pixel program's inputs are moved to the locations (and components) at which
//! the stage before writes the same semantic, since Direct3D links stages by semantic and
//! Vulkan by location (`link`), a per-primitive output of a mesh program making the pixel
//! program's input per-primitive too; and a vertex program's inputs are found by semantic for
//! the input layout (`inputs`). The translator names each interface variable `in.<SEMANTIC><n>`
//! or `out.<SEMANTIC><n>`, which is what is matched (case aside, as Direct3D matches).

/// SPIR-V's first word.
pub(crate) const MAGIC: u32 = 0x0723_0203;

/// Whether a program's bytes are SPIR-V (its magic word, little-endian, and whole words).
pub(crate) fn is_spirv(bytes: &[u8]) -> bool {
    bytes.len() >= 20 && bytes.len() % 4 == 0 && u32::from_le_bytes(bytes[..4].try_into().unwrap()) == MAGIC
}

// Opcodes, decorations, storage classes and execution models read here (SPIR-V's numbers).
const OP_NAME: u32 = 5;
const OP_EXTENSION: u32 = 10;
const OP_CAPABILITY: u32 = 17;
const OP_ENTRY_POINT: u32 = 15;
const OP_DECORATE: u32 = 71;
const OP_MEMBER_DECORATE: u32 = 72;
const OP_DECORATION_GROUP: u32 = 73;
const OP_VARIABLE: u32 = 59;
const OP_TYPE_POINTER: u32 = 32;
const OP_TYPE_IMAGE: u32 = 25;
const OP_TYPE_SAMPLER: u32 = 26;
const OP_TYPE_SAMPLED_IMAGE: u32 = 27;
const OP_TYPE_ARRAY: u32 = 28;
const OP_TYPE_RUNTIME_ARRAY: u32 = 29;
/// OpTypeImage's dimension of a typed buffer.
const DIM_BUFFER: u32 = 5;
const OP_FUNCTION: u32 = 54;

pub(crate) const DEC_BUILTIN: u32 = 11;
const DEC_LOCATION: u32 = 30;
const DEC_COMPONENT: u32 = 31;
const DEC_BINDING: u32 = 33;
const DEC_SET: u32 = 34;
const DEC_PER_PRIMITIVE: u32 = 5271;
const CAP_MESH_SHADING: u32 = 5283;

pub(crate) const CLASS_INPUT: u32 = 1;
pub(crate) const CLASS_UNIFORM: u32 = 2;
pub(crate) const CLASS_OUTPUT: u32 = 3;

/// A program's stage, by its entry point's execution model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    Vertex,
    Hull,
    Domain,
    Geometry,
    Pixel,
    Compute,
    Task,
    Mesh,
}

impl Stage {
    fn of(model: u32) -> Option<Stage> {
        Some(match model {
            0 => Stage::Vertex,
            1 => Stage::Hull,
            2 => Stage::Domain,
            3 => Stage::Geometry,
            4 => Stage::Pixel,
            5 => Stage::Compute,
            5364 => Stage::Task,
            5365 => Stage::Mesh,
            _ => return None,
        })
    }
}

/// A literal of a decoration: its value and the index of its word in the module.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Literal {
    pub value: u32,
    at: usize,
}

/// A global variable and what is said of it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Var {
    pub id: u32,
    pub class: u32,
    pub name: Option<String>,
    pub set: Option<Literal>,
    pub binding: Option<Literal>,
    pub location: Option<Literal>,
    pub component: Option<Literal>,
    pub builtin: bool,
    pub per_primitive: bool,
    /// A picture (an image of any dimension but Buffer, or an array of them) or a sampler: read
    /// through a view heap's picture binding (`crate::views`); anything else of the view heap
    /// (buffers, typed buffers) through its buffer binding.
    pub picture: bool,
}

impl Var {
    /// The semantic of an interface variable: its name without `in.` or `out.`, upper case.
    pub(crate) fn semantic(&self) -> Option<String> {
        let n = self.name.as_deref()?;
        let s = n.strip_prefix("in.").or_else(|| n.strip_prefix("out."))?;
        Some(s.to_ascii_uppercase())
    }
}

/// A program, read: its words, its stage, its global variables, and where words may be added.
pub(crate) struct Module {
    words: Vec<u32>,
    pub stage: Stage,
    pub vars: Vec<Var>,
    capabilities: Vec<u32>,
    extensions: Vec<String>,
    /// Where an OpCapability, an OpExtension and a decoration are added (word indexes: after
    /// the last of each kind; the decorations' place is before the first type).
    after_capabilities: usize,
    after_extensions: usize,
    after_decorations: usize,
    /// Words to put in, by place (applied by `words`).
    added: Vec<(usize, Vec<u32>)>,
}

/// A string literal's words read back (NUL-ended, four bytes a word).
fn string(words: &[u32]) -> (String, usize) {
    let mut bytes = Vec::new();
    for (i, w) in words.iter().enumerate() {
        for b in w.to_le_bytes() {
            if b == 0 {
                return (String::from_utf8_lossy(&bytes).into_owned(), i + 1);
            }
            bytes.push(b);
        }
    }
    (String::from_utf8_lossy(&bytes).into_owned(), words.len())
}

/// A string as SPIR-V's literal words.
fn literal_words(s: &str) -> Vec<u32> {
    let mut b = s.as_bytes().to_vec();
    b.push(0);
    while b.len() % 4 != 0 {
        b.push(0);
    }
    b.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect()
}

impl Module {
    /// The program in `bytes` read. An error for bytes that are no SPIR-V, an instruction
    /// that runs past the end, or a program with no entry point of a stage known here.
    pub(crate) fn read(bytes: &[u8]) -> Result<Module, String> {
        if !is_spirv(bytes) {
            return Err("not SPIR-V (no magic word)".into());
        }
        let words: Vec<u32> = bytes.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        let mut vars: Vec<Var> = Vec::new();
        let mut names = std::collections::HashMap::new();
        let mut decorations: Vec<(u32, u32, Option<Literal>)> = Vec::new();
        // Types read as pictures (images not of dimension Buffer, samplers, arrays and pointers
        // of them), by result id; and each variable's pointer type.
        let mut pictures = std::collections::HashSet::new();
        let mut types: Vec<(u32, u32)> = Vec::new();
        let mut stage = None;
        let (mut capabilities, mut extensions) = (Vec::new(), Vec::new());
        let (mut after_capabilities, mut after_extensions, mut after_decorations, mut first_type) = (5, 0, 0, 0);
        let mut i = 5;
        while i < words.len() {
            let (count, op) = ((words[i] >> 16) as usize, words[i] & 0xffff);
            if count == 0 || i + count > words.len() {
                return Err(format!("an instruction at word {i} runs past the program's end"));
            }
            let w = &words[i + 1..i + count];
            match op {
                OP_CAPABILITY => {
                    capabilities.push(w[0]);
                    after_capabilities = i + count;
                }
                OP_EXTENSION => {
                    extensions.push(string(w).0);
                    after_extensions = i + count;
                }
                OP_ENTRY_POINT if stage.is_none() => stage = Some(Stage::of(w[0]).ok_or_else(|| format!("an entry point of execution model {}", w[0]))?),
                OP_NAME => {
                    names.insert(w[0], string(&w[1..]).0);
                }
                OP_DECORATE => {
                    decorations.push((w[0], w[1], w.get(2).map(|&v| Literal { value: v, at: i + 3 })));
                    after_decorations = i + count;
                }
                OP_MEMBER_DECORATE | OP_DECORATION_GROUP => after_decorations = i + count,
                OP_VARIABLE if w.len() >= 3 => {
                    types.push((w[1], w[0]));
                    vars.push(Var { id: w[1], class: w[2], ..Default::default() })
                }
                OP_TYPE_IMAGE if w.len() >= 3 && w[2] != DIM_BUFFER => {
                    pictures.insert(w[0]);
                }
                OP_TYPE_SAMPLER | OP_TYPE_SAMPLED_IMAGE if !w.is_empty() => {
                    pictures.insert(w[0]);
                }
                OP_TYPE_ARRAY | OP_TYPE_RUNTIME_ARRAY if w.len() >= 2 && pictures.contains(&w[1]) => {
                    pictures.insert(w[0]);
                }
                OP_TYPE_POINTER if w.len() >= 3 && pictures.contains(&w[2]) => {
                    pictures.insert(w[0]);
                }
                OP_FUNCTION => break,
                _ => {}
            }
            if first_type == 0 && (OP_TYPE_POINTER == op || (19..=39).contains(&op)) {
                first_type = i;
            }
            i += count;
        }
        let stage = stage.ok_or("no entry point")?;
        for v in &mut vars {
            v.name = names.get(&v.id).cloned();
            v.picture = types.iter().any(|&(id, ty)| id == v.id && pictures.contains(&ty));
            for &(target, dec, lit) in decorations.iter().filter(|d| d.0 == v.id) {
                let _ = target;
                match dec {
                    DEC_SET => v.set = lit,
                    DEC_BINDING => v.binding = lit,
                    DEC_LOCATION => v.location = lit,
                    DEC_COMPONENT => v.component = lit,
                    DEC_BUILTIN => v.builtin = true,
                    DEC_PER_PRIMITIVE => v.per_primitive = true,
                    _ => {}
                }
            }
        }
        if after_decorations == 0 {
            after_decorations = if first_type != 0 { first_type } else { words.len() };
        }
        if after_extensions == 0 {
            after_extensions = after_capabilities;
        }
        Ok(Module { words, stage, vars, capabilities, extensions, after_capabilities, after_extensions, after_decorations, added: Vec::new() })
    }

    /// The resource variables: those with a descriptor set.
    pub(crate) fn resources(&self) -> impl Iterator<Item = &Var> {
        self.vars.iter().filter(|v| v.set.is_some())
    }

    /// The interface variables of `class` (Input or Output) that have a location.
    pub(crate) fn interface(&self, class: u32) -> impl Iterator<Item = &Var> {
        self.vars.iter().filter(move |v| v.class == class && !v.builtin && v.location.is_some())
    }

    /// Variable `id` moved to (`set`, `binding`).
    pub(crate) fn patch_binding(&mut self, id: u32, set: u32, binding: u32) -> Result<(), String> {
        let v = self.vars.iter().find(|v| v.id == id).ok_or_else(|| format!("no variable %{id}"))?.clone();
        let (Some(s), Some(b)) = (v.set, v.binding) else { return Err(format!("variable %{id} has no set and binding")) };
        self.words[s.at] = set;
        self.words[b.at] = binding;
        Ok(())
    }

    /// Variable `id` moved to `location` and `component` (a Component decoration is added
    /// where the variable has none and the component is not 0).
    pub(crate) fn patch_location(&mut self, id: u32, location: u32, component: u32) -> Result<(), String> {
        let v = self.vars.iter().find(|v| v.id == id).ok_or_else(|| format!("no variable %{id}"))?.clone();
        let l = v.location.ok_or_else(|| format!("variable %{id} has no location"))?;
        self.words[l.at] = location;
        match v.component {
            Some(c) => self.words[c.at] = component,
            None if component != 0 => self.decorate(id, DEC_COMPONENT, &[component]),
            None => {}
        }
        Ok(())
    }

    /// A decoration added to `id`.
    pub(crate) fn decorate(&mut self, id: u32, decoration: u32, literals: &[u32]) {
        let mut w = vec![((3 + literals.len() as u32) << 16) | OP_DECORATE, id, decoration];
        w.extend_from_slice(literals);
        self.added.push((self.after_decorations, w));
    }

    /// Variable `id` made per-primitive (an input of a pixel program that a mesh program writes
    /// per primitive), with the capability and extension that needs.
    pub(crate) fn make_per_primitive(&mut self, id: u32) {
        self.decorate(id, DEC_PER_PRIMITIVE, &[]);
        if !self.capabilities.contains(&CAP_MESH_SHADING) {
            self.capabilities.push(CAP_MESH_SHADING);
            self.added.push((self.after_capabilities, vec![(2 << 16) | OP_CAPABILITY, CAP_MESH_SHADING]));
        }
        if !self.extensions.iter().any(|e| e == "SPV_EXT_mesh_shader") {
            self.extensions.push("SPV_EXT_mesh_shader".into());
            let name = literal_words("SPV_EXT_mesh_shader");
            let mut w = vec![((1 + name.len() as u32) << 16) | OP_EXTENSION];
            w.extend(name);
            self.added.push((self.after_extensions, w));
        }
    }

    /// The program's words with every change made.
    pub(crate) fn words(&self) -> Vec<u32> {
        let mut added = self.added.clone();
        added.sort_by_key(|a| a.0);
        let mut out = Vec::with_capacity(self.words.len() + added.iter().map(|a| a.1.len()).sum::<usize>());
        let mut from = 0;
        for (at, w) in added {
            out.extend_from_slice(&self.words[from..at]);
            out.extend(w);
            from = at;
        }
        out.extend_from_slice(&self.words[from..]);
        out
    }
}

/// A pixel program's inputs moved to where the program before it (`before`: vertex, domain,
/// geometry or mesh) writes each one's semantic. An input that program does not write goes
/// to a location of its own past every written one (its values are not defined, as in
/// Direct3D an input no stage writes is not; it must not land on another's). An output the
/// mesh program writes per primitive makes the input per-primitive.
pub(crate) fn link(before: &Module, pixel: &mut Module) -> Result<(), String> {
    let outputs: Vec<(String, u32, u32, bool)> = before.interface(CLASS_OUTPUT).filter_map(|v| Some((v.semantic()?, v.location?.value, v.component.map_or(0, |c| c.value), v.per_primitive))).collect();
    let mut free = outputs.iter().map(|o| o.1 + 1).max().unwrap_or(0);
    let inputs: Vec<Var> = pixel.interface(CLASS_INPUT).cloned().collect();
    for v in inputs {
        let found = v.semantic().and_then(|s| outputs.iter().find(|o| o.0 == s));
        match found {
            Some(&(_, location, component, per_primitive)) => {
                pixel.patch_location(v.id, location, component)?;
                if per_primitive && !v.per_primitive {
                    pixel.make_per_primitive(v.id);
                }
            }
            None => {
                pixel.patch_location(v.id, free, v.component.map_or(0, |c| c.value))?;
                free += 1;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod words {
    //! Hand-written SPIR-V for this crate's tests: an assembler of the few instructions they
    //! use, with ids handed out in order.

    pub(crate) struct Asm {
        pub words: Vec<u32>,
        next: u32,
    }

    impl Asm {
        pub(crate) fn new() -> Asm {
            Asm { words: vec![super::MAGIC, 0x0001_0600, 0, 0, 0], next: 1 }
        }
        pub(crate) fn id(&mut self) -> u32 {
            self.next += 1;
            self.next - 1
        }
        pub(crate) fn op(&mut self, op: u32, operands: &[u32]) {
            self.words.push(((1 + operands.len() as u32) << 16) | op);
            self.words.extend_from_slice(operands);
        }
        /// An instruction with a string literal after `before` and `after` after it.
        pub(crate) fn op_str(&mut self, op: u32, before: &[u32], s: &str, after: &[u32]) {
            let mut o = before.to_vec();
            o.extend(super::literal_words(s));
            o.extend_from_slice(after);
            self.op(op, &o);
        }
        pub(crate) fn bytes(mut self) -> Vec<u8> {
            self.words[3] = self.next;
            self.words.iter().flat_map(|w| w.to_le_bytes()).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::words::Asm;
    use super::*;

    /// A module of `model` with one interface variable a semantic for each of `vars`:
    /// (class, semantic, location, component; None: no Component decoration, per primitive).
    fn module(model: u32, vars: &[(u32, &str, u32, Option<u32>, bool)]) -> (Vec<u8>, Vec<u32>) {
        let mut a = Asm::new();
        let main = a.id();
        let ids: Vec<u32> = vars.iter().map(|_| a.id()).collect();
        let (float, v2, p_in, p_out) = (a.id(), a.id(), a.id(), a.id());
        a.op(OP_CAPABILITY, &[1]);
        a.op(14, &[0, 1]);
        a.op_str(OP_ENTRY_POINT, &[model, main], "main", &ids);
        for (id, v) in ids.iter().zip(vars) {
            a.op_str(OP_NAME, &[*id], &format!("{}.{}", if v.0 == CLASS_INPUT { "in" } else { "out" }, v.1), &[]);
            a.op(OP_DECORATE, &[*id, DEC_LOCATION, v.2]);
            if let Some(c) = v.3 {
                a.op(OP_DECORATE, &[*id, DEC_COMPONENT, c]);
            }
            if v.4 {
                a.op(OP_DECORATE, &[*id, DEC_PER_PRIMITIVE]);
            }
        }
        a.op(22, &[float, 32]);
        a.op(23, &[v2, float, 2]);
        a.op(OP_TYPE_POINTER, &[p_in, CLASS_INPUT, v2]);
        a.op(OP_TYPE_POINTER, &[p_out, CLASS_OUTPUT, v2]);
        for (id, v) in ids.iter().zip(vars) {
            a.op(OP_VARIABLE, &[if v.0 == CLASS_INPUT { p_in } else { p_out }, *id, v.0]);
        }
        (a.bytes(), ids)
    }

    /// A pixel program's inputs are moved to where the stage before writes their semantics
    /// (case aside), a Component decoration added where one is needed; one no stage writes goes
    /// past every written location; a per-primitive output makes the input per-primitive, with
    /// the capability and extension it needs.
    #[test]
    fn pixel_inputs_follow_the_semantics_the_stage_before_writes() {
        let (before, _) = module(5365, &[(CLASS_OUTPUT, "TEXCOORD5", 3, Some(2), false), (CLASS_OUTPUT, "COLOR0", 6, None, true)]);
        let (pixel, ids) = module(4, &[(CLASS_INPUT, "texcoord5", 0, None, false), (CLASS_INPUT, "OTHER0", 1, Some(2), false), (CLASS_INPUT, "COLOR0", 2, Some(1), false)]);
        let b = Module::read(&before).unwrap();
        let mut p = Module::read(&pixel).unwrap();
        assert_eq!((b.stage, p.stage), (Stage::Mesh, Stage::Pixel));
        link(&b, &mut p).unwrap();
        let words: Vec<u8> = p.words().iter().flat_map(|w| w.to_le_bytes()).collect();
        let again = Module::read(&words).unwrap();
        let at = |id: u32| {
            let v = again.vars.iter().find(|v| v.id == id).unwrap();
            (v.location.unwrap().value, v.component.map(|c| c.value), v.per_primitive)
        };
        assert_eq!(at(ids[0]), (3, Some(2), false), "TEXCOORD5 where the mesh program writes it, its component added");
        assert_eq!(at(ids[1]), (7, Some(2), false), "OTHER0, written by no one, past every written location");
        assert_eq!(at(ids[2]), (6, Some(0), true), "COLOR0 per primitive");
        assert!(again.capabilities.contains(&CAP_MESH_SHADING) && again.extensions.iter().any(|e| e == "SPV_EXT_mesh_shader"));
        assert!(!is_spirv(b"DXBC0123456789abcdef") && Module::read(b"nope").is_err());
    }

    /// The view heap's variables are told apart by type: pictures (images of any dimension but
    /// Buffer, arrays of them) from buffers (blocks, typed buffers), whose variables read the
    /// heap's two sets (`crate::views::HeapSet`).
    #[test]
    fn a_heap_variable_is_a_picture_by_its_type() {
        let mut a = Asm::new();
        let main = a.id();
        let (float, uint, img2d, imgbuf, rt_img, rt_buf, rt_u, blk, rt_blk) = (a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id());
        let (p_img, p_buf, p_blk, v_img, v_buf, v_blk) = (a.id(), a.id(), a.id(), a.id(), a.id(), a.id());
        a.op(OP_CAPABILITY, &[1]);
        a.op(14, &[0, 1]);
        a.op_str(OP_ENTRY_POINT, &[5, main], "main", &[]);
        for (v, b) in [(v_img, 2), (v_buf, 9), (v_blk, 96)] {
            a.op(OP_DECORATE, &[v, DEC_SET, 2]);
            a.op(OP_DECORATE, &[v, DEC_BINDING, b]);
        }
        a.op(22, &[float, 32]);
        a.op(21, &[uint, 32, 0]);
        a.op(OP_TYPE_IMAGE, &[img2d, float, 1, 0, 0, 0, 1, 0]);
        a.op(OP_TYPE_IMAGE, &[imgbuf, uint, DIM_BUFFER, 0, 0, 0, 1, 0]);
        a.op(OP_TYPE_RUNTIME_ARRAY, &[rt_img, img2d]);
        a.op(OP_TYPE_RUNTIME_ARRAY, &[rt_buf, imgbuf]);
        a.op(OP_TYPE_RUNTIME_ARRAY, &[rt_u, uint]);
        a.op(30, &[blk, rt_u]);
        a.op(OP_TYPE_RUNTIME_ARRAY, &[rt_blk, blk]);
        a.op(OP_TYPE_POINTER, &[p_img, 0, rt_img]);
        a.op(OP_TYPE_POINTER, &[p_buf, 0, rt_buf]);
        a.op(OP_TYPE_POINTER, &[p_blk, 12, rt_blk]);
        a.op(OP_VARIABLE, &[p_img, v_img, 0]);
        a.op(OP_VARIABLE, &[p_buf, v_buf, 0]);
        a.op(OP_VARIABLE, &[p_blk, v_blk, 12]);
        let m = Module::read(&a.bytes()).unwrap();
        let picture = |id: u32| m.vars.iter().find(|v| v.id == id).unwrap().picture;
        assert_eq!((picture(v_img), picture(v_buf), picture(v_blk)), (true, false, false));
    }
}
