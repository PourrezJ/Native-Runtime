//! A SPIR-V module written word by word (SPIR-V 1.6, the Khronos specification, chapter 2.3
//! "Physical Layout of a SPIR-V Module and Instruction" and chapter 3 for the numbers).
//!
//! An instruction is its word count in the high 16 bits of its first word and its opcode in the
//! low 16, then its operands; a string operand is its UTF-8 bytes, a nul, and nuls to the next
//! word, packed low byte first. The module is the five-word header (magic, version, generator,
//! the id bound, 0) then its sections in the order the specification fixes: capabilities,
//! extensions, extended instruction set imports, the memory model, entry points, execution
//! modes, debug names, decorations, then types, constants and global variables together, then
//! the functions. [`Builder`] keeps each section apart while the module is made and joins them
//! in that order at the end, so a caller may add a capability or a type at any time.
//!
//! Types and constants are made once each: asking twice for the same gives the same id
//! ([`Builder::ty`], [`Builder::constant`]), as SPIR-V requires of non-aggregate types. Arrays
//! and structures are told apart by their layout, since one used in a block is decorated with
//! strides and offsets and one in workgroup or private memory must not be.

use std::collections::HashMap;

/// The SPIR-V version written: 1.6, what Vulkan 1.3 takes.
pub const VERSION: u32 = 0x0001_0600;
/// SPIR-V's magic number.
pub const MAGIC: u32 = 0x0723_0203;

/// Opcodes (SPIR-V specification 3.52, "Instructions").
#[allow(dead_code)]
pub mod op {
    pub const UNDEF: u16 = 1;
    pub const NAME: u16 = 5;
    pub const MODULE_PROCESSED: u16 = 330;
    pub const MEMBER_NAME: u16 = 6;
    pub const EXTENSION: u16 = 10;
    pub const EXT_INST_IMPORT: u16 = 11;
    pub const EXT_INST: u16 = 12;
    pub const MEMORY_MODEL: u16 = 14;
    pub const ENTRY_POINT: u16 = 15;
    pub const EXECUTION_MODE: u16 = 16;
    pub const CAPABILITY: u16 = 17;
    pub const TYPE_VOID: u16 = 19;
    pub const TYPE_BOOL: u16 = 20;
    pub const TYPE_INT: u16 = 21;
    pub const TYPE_FLOAT: u16 = 22;
    pub const TYPE_VECTOR: u16 = 23;
    pub const TYPE_IMAGE: u16 = 25;
    pub const TYPE_SAMPLER: u16 = 26;
    pub const TYPE_SAMPLED_IMAGE: u16 = 27;
    pub const TYPE_ARRAY: u16 = 28;
    pub const TYPE_RUNTIME_ARRAY: u16 = 29;
    pub const TYPE_STRUCT: u16 = 30;
    pub const TYPE_POINTER: u16 = 32;
    pub const TYPE_FUNCTION: u16 = 33;
    pub const CONSTANT_TRUE: u16 = 41;
    pub const CONSTANT_FALSE: u16 = 42;
    pub const CONSTANT: u16 = 43;
    pub const CONSTANT_COMPOSITE: u16 = 44;
    pub const CONSTANT_NULL: u16 = 46;
    pub const FUNCTION: u16 = 54;
    pub const FUNCTION_END: u16 = 56;
    pub const VARIABLE: u16 = 59;
    pub const IMAGE_TEXEL_POINTER: u16 = 60;
    pub const LOAD: u16 = 61;
    pub const STORE: u16 = 62;
    pub const ACCESS_CHAIN: u16 = 65;
    pub const ARRAY_LENGTH: u16 = 68;
    pub const DECORATE: u16 = 71;
    pub const MEMBER_DECORATE: u16 = 72;
    pub const VECTOR_SHUFFLE: u16 = 79;
    pub const COMPOSITE_CONSTRUCT: u16 = 80;
    pub const COPY_OBJECT: u16 = 83;
    pub const COMPOSITE_EXTRACT: u16 = 81;
    pub const SAMPLED_IMAGE: u16 = 86;
    pub const IMAGE_SAMPLE_IMPLICIT_LOD: u16 = 87;
    pub const IMAGE_SAMPLE_EXPLICIT_LOD: u16 = 88;
    pub const IMAGE_SAMPLE_DREF_IMPLICIT_LOD: u16 = 89;
    pub const IMAGE_SAMPLE_DREF_EXPLICIT_LOD: u16 = 90;
    pub const IMAGE_FETCH: u16 = 95;
    pub const IMAGE_GATHER: u16 = 96;
    pub const IMAGE_DREF_GATHER: u16 = 97;
    pub const IMAGE_READ: u16 = 98;
    pub const IMAGE_WRITE: u16 = 99;
    pub const IMAGE_QUERY_SIZE_LOD: u16 = 103;
    pub const IMAGE_QUERY_SIZE: u16 = 104;
    pub const IMAGE_QUERY_LOD: u16 = 105;
    pub const IMAGE_QUERY_LEVELS: u16 = 106;
    pub const IMAGE_QUERY_SAMPLES: u16 = 107;
    pub const CONVERT_F_TO_U: u16 = 109;
    pub const CONVERT_F_TO_S: u16 = 110;
    pub const CONVERT_S_TO_F: u16 = 111;
    pub const CONVERT_U_TO_F: u16 = 112;
    pub const U_CONVERT: u16 = 113;
    pub const S_CONVERT: u16 = 114;
    pub const F_CONVERT: u16 = 115;
    pub const BITCAST: u16 = 124;
    pub const S_NEGATE: u16 = 126;
    pub const F_NEGATE: u16 = 127;
    pub const I_ADD: u16 = 128;
    pub const F_ADD: u16 = 129;
    pub const I_SUB: u16 = 130;
    pub const F_SUB: u16 = 131;
    pub const I_MUL: u16 = 132;
    pub const F_MUL: u16 = 133;
    pub const U_DIV: u16 = 134;
    pub const S_DIV: u16 = 135;
    pub const F_DIV: u16 = 136;
    pub const U_MOD: u16 = 137;
    pub const S_REM: u16 = 138;
    pub const F_REM: u16 = 140;
    pub const I_ADD_CARRY: u16 = 149;
    pub const I_SUB_BORROW: u16 = 150;
    pub const U_MUL_EXTENDED: u16 = 151;
    pub const S_MUL_EXTENDED: u16 = 152;
    pub const IS_NAN: u16 = 156;
    pub const IS_INF: u16 = 157;
    pub const LOGICAL_EQUAL: u16 = 164;
    pub const LOGICAL_NOT_EQUAL: u16 = 165;
    pub const LOGICAL_OR: u16 = 166;
    pub const LOGICAL_AND: u16 = 167;
    pub const LOGICAL_NOT: u16 = 168;
    pub const SELECT: u16 = 169;
    pub const I_EQUAL: u16 = 170;
    pub const I_NOT_EQUAL: u16 = 171;
    pub const U_GREATER_THAN: u16 = 172;
    pub const S_GREATER_THAN: u16 = 173;
    pub const U_GREATER_THAN_EQUAL: u16 = 174;
    pub const S_GREATER_THAN_EQUAL: u16 = 175;
    pub const U_LESS_THAN: u16 = 176;
    pub const S_LESS_THAN: u16 = 177;
    pub const U_LESS_THAN_EQUAL: u16 = 178;
    pub const S_LESS_THAN_EQUAL: u16 = 179;
    pub const F_ORD_EQUAL: u16 = 180;
    pub const F_UNORD_EQUAL: u16 = 181;
    pub const F_ORD_NOT_EQUAL: u16 = 182;
    pub const F_UNORD_NOT_EQUAL: u16 = 183;
    pub const F_ORD_LESS_THAN: u16 = 184;
    pub const F_UNORD_LESS_THAN: u16 = 185;
    pub const F_ORD_GREATER_THAN: u16 = 186;
    pub const F_UNORD_GREATER_THAN: u16 = 187;
    pub const F_ORD_LESS_THAN_EQUAL: u16 = 188;
    pub const F_UNORD_LESS_THAN_EQUAL: u16 = 189;
    pub const F_ORD_GREATER_THAN_EQUAL: u16 = 190;
    pub const F_UNORD_GREATER_THAN_EQUAL: u16 = 191;
    pub const SHIFT_RIGHT_LOGICAL: u16 = 194;
    pub const SHIFT_RIGHT_ARITHMETIC: u16 = 195;
    pub const SHIFT_LEFT_LOGICAL: u16 = 196;
    pub const BITWISE_OR: u16 = 197;
    pub const BITWISE_XOR: u16 = 198;
    pub const BITWISE_AND: u16 = 199;
    pub const NOT: u16 = 200;
    pub const BIT_FIELD_INSERT: u16 = 201;
    pub const BIT_FIELD_S_EXTRACT: u16 = 202;
    pub const BIT_FIELD_U_EXTRACT: u16 = 203;
    pub const BIT_REVERSE: u16 = 204;
    pub const BIT_COUNT: u16 = 205;
    pub const DPDX: u16 = 207;
    pub const DPDY: u16 = 208;
    pub const DPDX_FINE: u16 = 210;
    pub const DPDY_FINE: u16 = 211;
    pub const DPDX_COARSE: u16 = 213;
    pub const DPDY_COARSE: u16 = 214;
    pub const CONTROL_BARRIER: u16 = 224;
    pub const MEMORY_BARRIER: u16 = 225;
    pub const ATOMIC_LOAD: u16 = 227;
    pub const ATOMIC_EXCHANGE: u16 = 229;
    pub const ATOMIC_COMPARE_EXCHANGE: u16 = 230;
    pub const ATOMIC_I_ADD: u16 = 234;
    pub const ATOMIC_I_SUB: u16 = 235;
    pub const ATOMIC_S_MIN: u16 = 236;
    pub const ATOMIC_U_MIN: u16 = 237;
    pub const ATOMIC_S_MAX: u16 = 238;
    pub const ATOMIC_U_MAX: u16 = 239;
    pub const ATOMIC_AND: u16 = 240;
    pub const ATOMIC_OR: u16 = 241;
    pub const ATOMIC_XOR: u16 = 242;
    pub const PHI: u16 = 245;
    pub const LOOP_MERGE: u16 = 246;
    pub const SELECTION_MERGE: u16 = 247;
    pub const LABEL: u16 = 248;
    pub const BRANCH: u16 = 249;
    pub const BRANCH_CONDITIONAL: u16 = 250;
    pub const RETURN: u16 = 253;
    pub const UNREACHABLE: u16 = 255;
    pub const GROUP_NON_UNIFORM_ELECT: u16 = 333;
    pub const GROUP_NON_UNIFORM_ALL: u16 = 334;
    pub const GROUP_NON_UNIFORM_ANY: u16 = 335;
    pub const GROUP_NON_UNIFORM_ALL_EQUAL: u16 = 336;
    pub const GROUP_NON_UNIFORM_BROADCAST_FIRST: u16 = 338;
    pub const GROUP_NON_UNIFORM_BALLOT: u16 = 339;
    pub const GROUP_NON_UNIFORM_BALLOT_BIT_COUNT: u16 = 342;
    pub const GROUP_NON_UNIFORM_SHUFFLE: u16 = 345;
    pub const GROUP_NON_UNIFORM_I_ADD: u16 = 349;
    pub const GROUP_NON_UNIFORM_F_ADD: u16 = 350;
    pub const GROUP_NON_UNIFORM_I_MUL: u16 = 351;
    pub const GROUP_NON_UNIFORM_F_MUL: u16 = 352;
    pub const GROUP_NON_UNIFORM_S_MIN: u16 = 353;
    pub const GROUP_NON_UNIFORM_U_MIN: u16 = 354;
    pub const GROUP_NON_UNIFORM_F_MIN: u16 = 355;
    pub const GROUP_NON_UNIFORM_S_MAX: u16 = 356;
    pub const GROUP_NON_UNIFORM_U_MAX: u16 = 357;
    pub const GROUP_NON_UNIFORM_F_MAX: u16 = 358;
    pub const GROUP_NON_UNIFORM_BITWISE_AND: u16 = 359;
    pub const GROUP_NON_UNIFORM_BITWISE_OR: u16 = 360;
    pub const GROUP_NON_UNIFORM_BITWISE_XOR: u16 = 361;
    pub const GROUP_NON_UNIFORM_QUAD_BROADCAST: u16 = 365;
    pub const GROUP_NON_UNIFORM_QUAD_SWAP: u16 = 366;
    pub const DEMOTE_TO_HELPER_INVOCATION: u16 = 5380;
    pub const IS_HELPER_INVOCATION: u16 = 5381;
    pub const SET_MESH_OUTPUTS: u16 = 5295;
    pub const EMIT_VERTEX: u16 = 218;
    pub const END_PRIMITIVE: u16 = 219;
}

/// Capabilities (3.31).
#[allow(dead_code)]
pub mod cap {
    pub const SHADER: u32 = 1;
    pub const FLOAT16: u32 = 9;
    /// SPIR-V 1.4's float controls (SPV_KHR_float_controls): the RoundingModeRTE mode.
    pub const ROUNDING_MODE_RTE: u32 = 4467;
    pub const GEOMETRY: u32 = 2;
    pub const VULKAN_MEMORY_MODEL: u32 = 5345;
    pub const VULKAN_MEMORY_MODEL_DEVICE_SCOPE: u32 = 5346;
    pub const FLOAT64: u32 = 10;
    pub const INT64: u32 = 11;
    pub const INT64_ATOMICS: u32 = 12;
    pub const INT64_IMAGE_EXT: u32 = 5016;
    pub const IMAGE_GATHER_EXTENDED: u32 = 25;
    pub const STORAGE_IMAGE_MULTISAMPLE: u32 = 27;
    pub const CLIP_DISTANCE: u32 = 32;
    pub const CULL_DISTANCE: u32 = 33;
    pub const IMAGE_CUBE_ARRAY: u32 = 34;
    pub const SAMPLE_RATE_SHADING: u32 = 35;
    pub const MIN_LOD: u32 = 42;
    pub const SAMPLED_1D: u32 = 43;
    pub const IMAGE_1D: u32 = 44;
    pub const SAMPLED_CUBE_ARRAY: u32 = 45;
    pub const SAMPLED_BUFFER: u32 = 46;
    pub const IMAGE_BUFFER: u32 = 47;
    pub const IMAGE_MS_ARRAY: u32 = 48;
    pub const IMAGE_QUERY: u32 = 50;
    pub const DERIVATIVE_CONTROL: u32 = 51;
    pub const STORAGE_IMAGE_READ_WITHOUT_FORMAT: u32 = 55;
    pub const STORAGE_IMAGE_WRITE_WITHOUT_FORMAT: u32 = 56;
    pub const GROUP_NON_UNIFORM: u32 = 61;
    pub const GROUP_NON_UNIFORM_VOTE: u32 = 62;
    pub const GROUP_NON_UNIFORM_ARITHMETIC: u32 = 63;
    pub const GROUP_NON_UNIFORM_BALLOT: u32 = 64;
    pub const GROUP_NON_UNIFORM_SHUFFLE: u32 = 65;
    pub const GROUP_NON_UNIFORM_QUAD: u32 = 68;
    pub const SHADER_LAYER: u32 = 69;
    pub const SHADER_VIEWPORT_INDEX: u32 = 70;
    pub const DRAW_PARAMETERS: u32 = 4427;
    pub const STENCIL_EXPORT: u32 = 5013;
    pub const SHADER_NON_UNIFORM: u32 = 5301;
    pub const RUNTIME_DESCRIPTOR_ARRAY: u32 = 5302;
    pub const UNIFORM_TEXEL_BUFFER_ARRAY_DYNAMIC_INDEXING: u32 = 5304;
    pub const STORAGE_TEXEL_BUFFER_ARRAY_DYNAMIC_INDEXING: u32 = 5305;
    pub const UNIFORM_BUFFER_ARRAY_NON_UNIFORM_INDEXING: u32 = 5306;
    pub const SAMPLED_IMAGE_ARRAY_NON_UNIFORM_INDEXING: u32 = 5307;
    pub const STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING: u32 = 5308;
    pub const STORAGE_IMAGE_ARRAY_NON_UNIFORM_INDEXING: u32 = 5309;
    pub const UNIFORM_TEXEL_BUFFER_ARRAY_NON_UNIFORM_INDEXING: u32 = 5311;
    pub const STORAGE_TEXEL_BUFFER_ARRAY_NON_UNIFORM_INDEXING: u32 = 5312;
    pub const DEMOTE_TO_HELPER_INVOCATION: u32 = 5379;
    pub const FRAGMENT_BARYCENTRIC: u32 = 5284;
    pub const MESH_SHADING: u32 = 5283;
    pub const SAMPLED_IMAGE_ARRAY_DYNAMIC_INDEXING: u32 = 29;
    pub const STORAGE_BUFFER_ARRAY_DYNAMIC_INDEXING: u32 = 30;
    pub const STORAGE_IMAGE_ARRAY_DYNAMIC_INDEXING: u32 = 31;
    pub const UNIFORM_BUFFER_ARRAY_DYNAMIC_INDEXING: u32 = 28;
}

/// Decorations (3.20).
#[allow(dead_code)]
pub mod deco {
    pub const BLOCK: u32 = 2;
    pub const ARRAY_STRIDE: u32 = 6;
    pub const BUILT_IN: u32 = 11;
    pub const NO_PERSPECTIVE: u32 = 13;
    pub const FLAT: u32 = 14;
    pub const CENTROID: u32 = 16;
    pub const SAMPLE: u32 = 17;
    pub const COHERENT: u32 = 23;
    pub const NON_WRITABLE: u32 = 24;
    pub const NON_READABLE: u32 = 25;
    pub const LOCATION: u32 = 30;
    pub const COMPONENT: u32 = 31;
    pub const BINDING: u32 = 33;
    pub const DESCRIPTOR_SET: u32 = 34;
    pub const OFFSET: u32 = 35;
    pub const NO_CONTRACTION: u32 = 42;
    pub const NON_UNIFORM: u32 = 5300;
    pub const PER_PRIMITIVE: u32 = 5271;
    pub const PER_VERTEX: u32 = 5285;
}

/// Built-in variables (3.21).
#[allow(dead_code)]
pub mod builtin {
    pub const POSITION: u32 = 0;
    pub const CLIP_DISTANCE: u32 = 3;
    pub const CULL_DISTANCE: u32 = 4;
    pub const PRIMITIVE_ID: u32 = 7;
    pub const LAYER: u32 = 9;
    pub const VIEWPORT_INDEX: u32 = 10;
    pub const FRAG_COORD: u32 = 15;
    pub const FRONT_FACING: u32 = 17;
    pub const SAMPLE_ID: u32 = 18;
    pub const SAMPLE_MASK: u32 = 20;
    pub const FRAG_DEPTH: u32 = 22;
    pub const WORKGROUP_ID: u32 = 26;
    pub const LOCAL_INVOCATION_ID: u32 = 27;
    pub const GLOBAL_INVOCATION_ID: u32 = 28;
    pub const LOCAL_INVOCATION_INDEX: u32 = 29;
    pub const SUBGROUP_SIZE: u32 = 36;
    pub const SUBGROUP_LOCAL_INVOCATION_ID: u32 = 41;
    pub const VERTEX_INDEX: u32 = 42;
    pub const INSTANCE_INDEX: u32 = 43;
    pub const BASE_VERTEX: u32 = 4424;
    pub const BASE_INSTANCE: u32 = 4425;
    pub const FRAG_STENCIL_REF: u32 = 5014;
    pub const BARY_COORD: u32 = 5286;
    pub const BARY_COORD_NO_PERSP: u32 = 5287;
    pub const PRIMITIVE_TRIANGLE_INDICES: u32 = 5296;
}

/// Storage classes (3.7).
#[allow(dead_code)]
pub mod class {
    pub const UNIFORM_CONSTANT: u32 = 0;
    pub const INPUT: u32 = 1;
    pub const UNIFORM: u32 = 2;
    pub const OUTPUT: u32 = 3;
    pub const WORKGROUP: u32 = 4;
    pub const PRIVATE: u32 = 6;
    pub const FUNCTION: u32 = 7;
    pub const PUSH_CONSTANT: u32 = 9;
    pub const IMAGE: u32 = 11;
    pub const STORAGE_BUFFER: u32 = 12;
}

/// Execution models (3.4) and modes (3.6).
#[allow(dead_code)]
pub mod exec {
    pub const VERTEX: u32 = 0;
    pub const GEOMETRY: u32 = 3;
    pub const INVOCATIONS: u32 = 0;
    pub const TRIANGLES: u32 = 22;
    pub const OUTPUT_TRIANGLE_STRIP: u32 = 29;
    pub const FRAGMENT: u32 = 4;
    pub const GL_COMPUTE: u32 = 5;
    pub const MESH: u32 = 5365;
    pub const OUTPUT_VERTICES: u32 = 26;
    pub const OUTPUT_PRIMITIVES: u32 = 5270;
    pub const OUTPUT_LINES: u32 = 5269;
    pub const OUTPUT_TRIANGLES: u32 = 5298;
    pub const ORIGIN_UPPER_LEFT: u32 = 7;
    pub const EARLY_FRAGMENT_TESTS: u32 = 9;
    pub const DEPTH_REPLACING: u32 = 12;
    pub const DEPTH_GREATER: u32 = 14;
    pub const DEPTH_LESS: u32 = 15;
    pub const LOCAL_SIZE: u32 = 17;
    pub const STENCIL_REF_REPLACING: u32 = 5027;
    /// Float controls (SPIR-V 1.4): the default rounding of a width, to nearest even; its
    /// literal is the width.
    pub const ROUNDING_MODE_RTE: u32 = 4462;
}

/// Scopes (3.27) and memory semantics (3.25).
#[allow(dead_code)]
pub mod mem {
    pub const DEVICE: u32 = 1;
    pub const WORKGROUP: u32 = 2;
    pub const SUBGROUP: u32 = 3;
    pub const INVOCATION: u32 = 4;
    pub const ACQUIRE_RELEASE: u32 = 0x8;
    pub const UNIFORM_MEMORY: u32 = 0x40;
    pub const WORKGROUP_MEMORY: u32 = 0x100;
    pub const IMAGE_MEMORY: u32 = 0x800;
    pub const MAKE_AVAILABLE: u32 = 0x2000;
    pub const MAKE_VISIBLE: u32 = 0x4000;
    /// Image operands (the Vulkan memory model's per-access operations): a read made visible,
    /// a write made available, both ordered with other invocations (not private).
    pub const MAKE_TEXEL_AVAILABLE: u32 = 0x100;
    pub const MAKE_TEXEL_VISIBLE: u32 = 0x200;
    pub const NON_PRIVATE_TEXEL: u32 = 0x400;
    /// Memory operands of a load or store, the same for a pointer.
    pub const MAKE_POINTER_AVAILABLE: u32 = 0x8;
    pub const MAKE_POINTER_VISIBLE: u32 = 0x10;
    pub const NON_PRIVATE_POINTER: u32 = 0x20;
}

/// The GLSL.std.450 extended instructions (the "GLSL.std.450" specification, table 1).
#[allow(dead_code)]
pub mod glsl {
    pub const ROUND_EVEN: u32 = 2;
    pub const TRUNC: u32 = 3;
    pub const F_ABS: u32 = 4;
    pub const FLOOR: u32 = 8;
    pub const CEIL: u32 = 9;
    pub const FRACT: u32 = 10;
    pub const SIN: u32 = 13;
    pub const COS: u32 = 14;
    pub const TAN: u32 = 15;
    pub const ASIN: u32 = 16;
    pub const ACOS: u32 = 17;
    pub const ATAN: u32 = 18;
    pub const SINH: u32 = 19;
    pub const COSH: u32 = 20;
    pub const TANH: u32 = 21;
    pub const EXP2: u32 = 29;
    pub const LOG2: u32 = 30;
    pub const SQRT: u32 = 31;
    pub const INVERSE_SQRT: u32 = 32;
    pub const U_MIN: u32 = 38;
    pub const S_MIN: u32 = 39;
    pub const U_MAX: u32 = 41;
    pub const S_MAX: u32 = 42;
    pub const FMA: u32 = 50;
    pub const PACK_HALF_2X16: u32 = 58;
    pub const UNPACK_HALF_2X16: u32 = 62;
    pub const FIND_I_LSB: u32 = 73;
    pub const FIND_S_MSB: u32 = 74;
    pub const FIND_U_MSB: u32 = 75;
    pub const N_MIN: u32 = 79;
    pub const N_MAX: u32 = 80;
    pub const N_CLAMP: u32 = 81;
}

/// A type, as made once by [`Builder::ty`]. Ids inside are other types' (or, for an array's
/// length, a constant's).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Type {
    Void,
    Bool,
    /// Width, signed.
    Int(u32, bool),
    Float(u32),
    Vector(u32, u32),
    /// Element, length constant, the stride it is decorated with (None: none, for memory with
    /// no explicit layout).
    Array(u32, u32, Option<u32>),
    RuntimeArray(u32, Option<u32>),
    /// Storage class, pointee.
    Pointer(u32, u32),
    /// Return, parameters.
    Function(u32, Vec<u32>),
    /// Sampled type, dim, depth, arrayed, multisampled, sampled (1 with a sampler, 2 storage),
    /// format.
    Image(u32, u32, u32, u32, u32, u32, u32),
    Sampler,
    SampledImage(u32),
}

/// A module being made.
pub struct Builder {
    bound: u32,
    capabilities: Vec<u32>,
    extensions: Vec<String>,
    imports: Vec<u32>,
    memory_model: Vec<u32>,
    entry_points: Vec<u32>,
    modes: Vec<u32>,
    names: Vec<u32>,
    decorations: Vec<u32>,
    /// The decorations written ((id, decoration, literals)): each once, as SPIR-V allows a
    /// decoration such as NonUniform on an id only once.
    decorated: std::collections::HashSet<Vec<u32>>,
    globals: Vec<u32>,
    functions: Vec<u32>,
    types: HashMap<Type, u32>,
    /// (type, the constant's words; empty for `false`, [1] for `true` of a bool) to its id.
    constants: HashMap<(u32, Vec<u32>), u32>,
    undefs: HashMap<u32, u32>,
    nulls: HashMap<u32, u32>,
    glsl: Option<u32>,
}

/// Appends one instruction to `out`.
pub fn inst(out: &mut Vec<u32>, opcode: u16, operands: &[u32]) {
    out.push(((operands.len() as u32 + 1) << 16) | u32::from(opcode));
    out.extend_from_slice(operands);
}

/// A string operand's words.
pub fn string(s: &str) -> Vec<u32> {
    let mut bytes = s.as_bytes().to_vec();
    bytes.push(0);
    while bytes.len() % 4 != 0 {
        bytes.push(0);
    }
    bytes.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

impl Default for Builder {
    fn default() -> Self {
        Self::new()
    }
}

impl Builder {
    pub fn new() -> Self {
        Builder {
            bound: 1,
            capabilities: Vec::new(),
            extensions: Vec::new(),
            imports: Vec::new(),
            memory_model: Vec::new(),
            entry_points: Vec::new(),
            modes: Vec::new(),
            names: Vec::new(),
            decorations: Vec::new(),
            decorated: std::collections::HashSet::new(),
            globals: Vec::new(),
            functions: Vec::new(),
            types: HashMap::new(),
            constants: HashMap::new(),
            undefs: HashMap::new(),
            nulls: HashMap::new(),
            glsl: None,
        }
    }

    /// A new id.
    pub fn id(&mut self) -> u32 {
        self.bound += 1;
        self.bound - 1
    }

    /// The id bound: one past every id made.
    pub fn bound(&self) -> u32 {
        self.bound
    }

    /// Declares a capability, once.
    pub fn capability(&mut self, c: u32) {
        if !self.capabilities.contains(&c) {
            self.capabilities.push(c);
        }
    }

    /// Declares an extension, once.
    pub fn extension(&mut self, name: &str) {
        if !self.extensions.iter().any(|e| e == name) {
            self.extensions.push(name.to_string());
        }
    }

    /// The GLSL.std.450 set's id (imported on first use).
    pub fn glsl(&mut self) -> u32 {
        if let Some(g) = self.glsl {
            return g;
        }
        let g = self.id();
        let mut ops = vec![g];
        ops.extend(string("GLSL.std.450"));
        inst(&mut self.imports, op::EXT_INST_IMPORT, &ops);
        self.glsl = Some(g);
        g
    }

    pub fn memory_model(&mut self, addressing: u32, model: u32) {
        self.memory_model.clear();
        inst(&mut self.memory_model, op::MEMORY_MODEL, &[addressing, model]);
    }

    pub fn entry_point(&mut self, model: u32, function: u32, name: &str, interface: &[u32]) {
        let mut ops = vec![model, function];
        ops.extend(string(name));
        ops.extend_from_slice(interface);
        inst(&mut self.entry_points, op::ENTRY_POINT, &ops);
    }

    pub fn execution_mode(&mut self, function: u32, mode: u32, literals: &[u32]) {
        let mut ops = vec![function, mode];
        ops.extend_from_slice(literals);
        inst(&mut self.modes, op::EXECUTION_MODE, &ops);
    }

    /// A debug name for `id` (what a disassembly shows; nothing reads it otherwise).
    pub fn name(&mut self, id: u32, name: &str) {
        let mut ops = vec![id];
        ops.extend(string(name));
        inst(&mut self.names, op::NAME, &ops);
    }

    /// The wave size the program requires, as an OpModuleProcessed line `onyx wave N` after the
    /// debug names (said last, when the module is finished): SPIR-V has no word for a required subgroup size (the pipeline asks for it,
    /// VK_EXT_subgroup_size_control), so whoever makes the pipeline reads it here.
    pub fn wave(&mut self, lanes: u32) {
        inst(&mut self.names, op::MODULE_PROCESSED, &string(&format!("onyx wave {lanes}")));
    }

    pub fn decorate(&mut self, id: u32, decoration: u32, literals: &[u32]) {
        let mut ops = vec![id, decoration];
        ops.extend_from_slice(literals);
        if self.decorated.insert(ops.clone()) {
            inst(&mut self.decorations, op::DECORATE, &ops);
        }
    }

    pub fn member_decorate(&mut self, id: u32, member: u32, decoration: u32, literals: &[u32]) {
        let mut ops = vec![id, member, decoration];
        ops.extend_from_slice(literals);
        inst(&mut self.decorations, op::MEMBER_DECORATE, &ops);
    }

    /// The id of type `t`, made on first use (an array's or runtime array's stride decorated
    /// with it).
    pub fn ty(&mut self, t: Type) -> u32 {
        if let Some(&id) = self.types.get(&t) {
            return id;
        }
        let id = self.id();
        let g = &mut self.globals;
        match &t {
            Type::Void => inst(g, op::TYPE_VOID, &[id]),
            Type::Bool => inst(g, op::TYPE_BOOL, &[id]),
            Type::Int(w, s) => inst(g, op::TYPE_INT, &[id, *w, u32::from(*s)]),
            Type::Float(w) => inst(g, op::TYPE_FLOAT, &[id, *w]),
            Type::Vector(e, n) => inst(g, op::TYPE_VECTOR, &[id, *e, *n]),
            Type::Array(e, n, _) => inst(g, op::TYPE_ARRAY, &[id, *e, *n]),
            Type::RuntimeArray(e, _) => inst(g, op::TYPE_RUNTIME_ARRAY, &[id, *e]),
            Type::Pointer(c, p) => inst(g, op::TYPE_POINTER, &[id, *c, *p]),
            Type::Function(r, ps) => {
                let mut ops = vec![id, *r];
                ops.extend_from_slice(ps);
                inst(g, op::TYPE_FUNCTION, &ops)
            }
            Type::Image(s, dim, depth, arrayed, ms, sampled, format) => inst(g, op::TYPE_IMAGE, &[id, *s, *dim, *depth, *arrayed, *ms, *sampled, *format]),
            Type::Sampler => inst(g, op::TYPE_SAMPLER, &[id]),
            Type::SampledImage(i) => inst(g, op::TYPE_SAMPLED_IMAGE, &[id, *i]),
        }
        if let Type::Array(_, _, Some(stride)) | Type::RuntimeArray(_, Some(stride)) = t {
            self.decorate(id, deco::ARRAY_STRIDE, &[stride]);
        }
        self.types.insert(t, id);
        id
    }

    pub fn void(&mut self) -> u32 {
        self.ty(Type::Void)
    }
    pub fn bool(&mut self) -> u32 {
        self.ty(Type::Bool)
    }
    /// The 32-bit unsigned integer, every integer value's type here.
    pub fn u32(&mut self) -> u32 {
        self.ty(Type::Int(32, false))
    }
    pub fn f32(&mut self) -> u32 {
        self.ty(Type::Float(32))
    }
    pub fn vector(&mut self, e: u32, n: u32) -> u32 {
        self.ty(Type::Vector(e, n))
    }
    pub fn pointer(&mut self, class: u32, to: u32) -> u32 {
        self.ty(Type::Pointer(class, to))
    }

    /// A structure of `members` (never shared: each gets its own id, so its decorations are its
    /// own).
    pub fn structure(&mut self, members: &[u32]) -> u32 {
        let id = self.id();
        let mut ops = vec![id];
        ops.extend_from_slice(members);
        inst(&mut self.globals, op::TYPE_STRUCT, &ops);
        id
    }

    /// A scalar constant of type `ty` with these words (one for 32 bits, two for 64, low first).
    pub fn constant(&mut self, ty: u32, words: &[u32]) -> u32 {
        if let Some(&id) = self.constants.get(&(ty, words.to_vec())) {
            return id;
        }
        let id = self.id();
        let mut ops = vec![ty, id];
        ops.extend_from_slice(words);
        inst(&mut self.globals, op::CONSTANT, &ops);
        self.constants.insert((ty, words.to_vec()), id);
        id
    }

    pub fn const_u32(&mut self, v: u32) -> u32 {
        let t = self.u32();
        self.constant(t, &[v])
    }

    pub fn const_f32(&mut self, bits: u32) -> u32 {
        let t = self.f32();
        self.constant(t, &[bits])
    }

    pub fn const_bool(&mut self, v: bool) -> u32 {
        let t = self.bool();
        let key = (t, if v { vec![1] } else { vec![] });
        if let Some(&id) = self.constants.get(&key) {
            return id;
        }
        let id = self.id();
        inst(&mut self.globals, if v { op::CONSTANT_TRUE } else { op::CONSTANT_FALSE }, &[t, id]);
        self.constants.insert(key, id);
        id
    }

    /// A composite constant of type `ty` from constants `parts` (not shared).
    pub fn constant_composite(&mut self, ty: u32, parts: &[u32]) -> u32 {
        let id = self.id();
        let mut ops = vec![ty, id];
        ops.extend_from_slice(parts);
        inst(&mut self.globals, op::CONSTANT_COMPOSITE, &ops);
        id
    }

    /// An undefined value of type `ty`, once per type.
    pub fn undef(&mut self, ty: u32) -> u32 {
        if let Some(&id) = self.undefs.get(&ty) {
            return id;
        }
        let id = self.id();
        inst(&mut self.globals, op::UNDEF, &[ty, id]);
        self.undefs.insert(ty, id);
        id
    }

    /// The null constant of type `ty`, once per type.
    pub fn null(&mut self, ty: u32) -> u32 {
        if let Some(&id) = self.nulls.get(&ty) {
            return id;
        }
        let id = self.id();
        inst(&mut self.globals, op::CONSTANT_NULL, &[ty, id]);
        self.nulls.insert(ty, id);
        id
    }

    /// A global variable of pointer type `ptr` in storage class `class` (with an initialiser).
    pub fn variable(&mut self, ptr: u32, class: u32, init: Option<u32>) -> u32 {
        let id = self.id();
        let mut ops = vec![ptr, id, class];
        ops.extend(init);
        inst(&mut self.globals, op::VARIABLE, &ops);
        id
    }

    /// Appends a whole function's words (from `OpFunction` to `OpFunctionEnd`).
    pub fn function(&mut self, words: &[u32]) {
        self.functions.extend_from_slice(words);
    }

    /// The finished module's words.
    pub fn words(&self) -> Vec<u32> {
        let mut w = vec![MAGIC, VERSION, 0, self.bound, 0];
        for &c in &self.capabilities {
            inst(&mut w, op::CAPABILITY, &[c]);
        }
        for e in &self.extensions {
            inst(&mut w, op::EXTENSION, &string(e));
        }
        w.extend(&self.imports);
        w.extend(&self.memory_model);
        w.extend(&self.entry_points);
        w.extend(&self.modes);
        w.extend(&self.names);
        w.extend(&self.decorations);
        w.extend(&self.globals);
        w.extend(&self.functions);
        w
    }
}

/// The words as bytes, little-endian (what a `.spv` file holds).
pub fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}
