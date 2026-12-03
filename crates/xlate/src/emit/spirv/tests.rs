//! The SPIR-V back end's tests: the writer's exact words, its numbers against SPIRV-Tools'
//! disassembler, the structuriser's layouts (each laid out as a module and validated), and
//! programs converted from upstream's fixture forms: console code through the whole engine
//! (`emit`), and modules built with `Shader` as upstream's tests build them. Every module made
//! is checked by `spirv-val` (SPIRV-Tools) when it is on the path; when it is not, the test says
//! so and only the checks of this file run.

use super::super::bitcode::{Attr, Term, V};
use super::super::container::{self, SigElement};
use super::super::shader::Shader;
use super::cfg::{self, Input, Merge};
use super::words::{self, Builder, Type, builtin, cap, deco, exec, glsl, inst, op};
use crate::dxbc::{Container, FourCC};
use crate::native::{ComputeIo, HwStage, NativeProgram, PsInput, StageIo, Usage, VsOutput};

/// `spirv-val`'s verdict on `w`; a failure panics with the disassembly. Without spirv-val, says
/// so (the caller's own checks still run).
pub(super) fn validated(what: &str, w: &[u32]) {
    match super::external_validate(w) {
        None => eprintln!("{what}: spirv-val is not installed: no external validation"),
        Some(Ok(())) => {}
        Some(Err(e)) => panic!("{what}: spirv-val: {e}\n{}", disassembly(w).unwrap_or_default()),
    }
}

/// `spirv-dis` of `w`, when installed.
pub(super) fn disassembly(w: &[u32]) -> Option<String> {
    use std::io::Write;
    let mut child = std::process::Command::new("spirv-dis")
        .args(["--raw-id", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    child.stdin.take()?.write_all(&words::bytes(w)).ok()?;
    let out = child.wait_with_output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
}

// ---- the writer ----

#[test]
fn the_smallest_compute_module_is_these_words() {
    let mut b = Builder::new();
    b.capability(cap::SHADER);
    b.memory_model(0, 1);
    let void = b.void();
    let fnty = b.ty(Type::Function(void, vec![]));
    let main = b.id();
    b.entry_point(exec::GL_COMPUTE, main, "main", &[]);
    b.execution_mode(main, exec::LOCAL_SIZE, &[1, 1, 1]);
    let label = b.id();
    let mut f = Vec::new();
    inst(&mut f, op::FUNCTION, &[void, main, 0, fnty]);
    inst(&mut f, op::LABEL, &[label]);
    inst(&mut f, op::RETURN, &[]);
    inst(&mut f, op::FUNCTION_END, &[]);
    b.function(&f);
    let w = b.words();
    #[rustfmt::skip]
    let want = [
        0x0723_0203, 0x0001_0600, 0, 5, 0,      // header: magic, 1.6, generator, bound 5, schema
        0x0002_0011, 1,                         // OpCapability Shader
        0x0003_000E, 0, 1,                      // OpMemoryModel Logical GLSL450
        0x0005_000F, 5, 3, 0x6E69_616D, 0,      // OpEntryPoint GLCompute %3 "main"
        0x0006_0010, 3, 17, 1, 1, 1,            // OpExecutionMode %3 LocalSize 1 1 1
        0x0002_0013, 1,                         // %1 = OpTypeVoid
        0x0003_0021, 2, 1,                      // %2 = OpTypeFunction %1
        0x0005_0036, 1, 3, 0, 2,                // %3 = OpFunction %1 None %2
        0x0002_00F8, 4,                         // %4 = OpLabel
        0x0001_00FD,                            // OpReturn
        0x0001_0038,                            // OpFunctionEnd
    ];
    assert_eq!(w, want);
    validated("the smallest module", &w);
}

#[test]
fn strings_are_nul_terminated_and_padded_low_byte_first() {
    assert_eq!(words::string(""), vec![0]);
    assert_eq!(words::string("abc"), vec![0x0063_6261]);
    assert_eq!(words::string("abcd"), vec![0x6463_6261, 0]);
    assert_eq!(words::string("GLSL.std.450").len(), 4);
}

#[test]
fn types_and_constants_are_made_once() {
    let mut b = Builder::new();
    let u = b.u32();
    assert_eq!(b.u32(), u);
    let v4 = b.vector(u, 4);
    assert_eq!(b.vector(u, 4), v4);
    let k = b.const_u32(7);
    assert_eq!(b.const_u32(7), k);
    assert_ne!(b.const_u32(8), k);
    let (t, f) = (b.const_bool(true), b.const_bool(false));
    assert_ne!(t, f);
    assert_eq!(b.const_bool(true), t);
    // An array laid out with a stride is another type than one without.
    let n = b.const_u32(4);
    assert_ne!(b.ty(Type::Array(u, n, Some(4))), b.ty(Type::Array(u, n, None)));
    // Structures are never shared.
    assert_ne!(b.structure(&[u]), b.structure(&[u]));
}

/// The numbers of the tables in `words` as SPIRV-Tools names them: each capability, decoration,
/// built-in, execution mode, GLSL.std.450 instruction and opcode written once into a module the
/// disassembler reads (it parses by the grammar without validating).
#[test]
fn the_numbers_are_the_specifications() {
    let mut w = vec![words::MAGIC, words::VERSION, 0, 1000, 0];
    let caps = [
        (cap::SHADER, "Shader"),
        (cap::GEOMETRY, "Geometry"),
        (cap::FLOAT64, "Float64"),
        (cap::INT64, "Int64"),
        (cap::IMAGE_GATHER_EXTENDED, "ImageGatherExtended"),
        (cap::STORAGE_IMAGE_MULTISAMPLE, "StorageImageMultisample"),
        (cap::IMAGE_CUBE_ARRAY, "ImageCubeArray"),
        (cap::SAMPLE_RATE_SHADING, "SampleRateShading"),
        (cap::SAMPLED_1D, "Sampled1D"),
        (cap::IMAGE_1D, "Image1D"),
        (cap::SAMPLED_CUBE_ARRAY, "SampledCubeArray"),
        (cap::SAMPLED_BUFFER, "SampledBuffer"),
        (cap::IMAGE_BUFFER, "ImageBuffer"),
        (cap::IMAGE_MS_ARRAY, "ImageMSArray"),
        (cap::IMAGE_QUERY, "ImageQuery"),
        (cap::DERIVATIVE_CONTROL, "DerivativeControl"),
        (cap::STORAGE_IMAGE_READ_WITHOUT_FORMAT, "StorageImageReadWithoutFormat"),
        (cap::STORAGE_IMAGE_WRITE_WITHOUT_FORMAT, "StorageImageWriteWithoutFormat"),
        (cap::GROUP_NON_UNIFORM, "GroupNonUniform"),
        (cap::GROUP_NON_UNIFORM_VOTE, "GroupNonUniformVote"),
        (cap::GROUP_NON_UNIFORM_ARITHMETIC, "GroupNonUniformArithmetic"),
        (cap::GROUP_NON_UNIFORM_BALLOT, "GroupNonUniformBallot"),
        (cap::GROUP_NON_UNIFORM_SHUFFLE, "GroupNonUniformShuffle"),
        (cap::GROUP_NON_UNIFORM_QUAD, "GroupNonUniformQuad"),
        (cap::SHADER_LAYER, "ShaderLayer"),
        (cap::SHADER_VIEWPORT_INDEX, "ShaderViewportIndex"),
        (cap::DRAW_PARAMETERS, "DrawParameters"),
        (cap::STENCIL_EXPORT, "StencilExportEXT"),
        (cap::SHADER_NON_UNIFORM, "ShaderNonUniform"),
        (cap::RUNTIME_DESCRIPTOR_ARRAY, "RuntimeDescriptorArray"),
        (cap::UNIFORM_TEXEL_BUFFER_ARRAY_DYNAMIC_INDEXING, "UniformTexelBufferArrayDynamicIndexing"),
        (cap::STORAGE_TEXEL_BUFFER_ARRAY_DYNAMIC_INDEXING, "StorageTexelBufferArrayDynamicIndexing"),
        (cap::UNIFORM_BUFFER_ARRAY_NON_UNIFORM_INDEXING, "UniformBufferArrayNonUniformIndexing"),
        (cap::SAMPLED_IMAGE_ARRAY_NON_UNIFORM_INDEXING, "SampledImageArrayNonUniformIndexing"),
        (cap::STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING, "StorageBufferArrayNonUniformIndexing"),
        (cap::STORAGE_IMAGE_ARRAY_NON_UNIFORM_INDEXING, "StorageImageArrayNonUniformIndexing"),
        (cap::UNIFORM_TEXEL_BUFFER_ARRAY_NON_UNIFORM_INDEXING, "UniformTexelBufferArrayNonUniformIndexing"),
        (cap::STORAGE_TEXEL_BUFFER_ARRAY_NON_UNIFORM_INDEXING, "StorageTexelBufferArrayNonUniformIndexing"),
        (cap::DEMOTE_TO_HELPER_INVOCATION, "DemoteToHelperInvocation"),
        (cap::FRAGMENT_BARYCENTRIC, "FragmentBarycentricKHR"),
        (cap::MESH_SHADING, "MeshShadingEXT"),
        (cap::SAMPLED_IMAGE_ARRAY_DYNAMIC_INDEXING, "SampledImageArrayDynamicIndexing"),
        (cap::STORAGE_BUFFER_ARRAY_DYNAMIC_INDEXING, "StorageBufferArrayDynamicIndexing"),
        (cap::STORAGE_IMAGE_ARRAY_DYNAMIC_INDEXING, "StorageImageArrayDynamicIndexing"),
        (cap::UNIFORM_BUFFER_ARRAY_DYNAMIC_INDEXING, "UniformBufferArrayDynamicIndexing"),
    ];
    let mut want: Vec<String> = Vec::new();
    for (c, n) in caps {
        inst(&mut w, op::CAPABILITY, &[c]);
        want.push(format!("OpCapability {n}"));
    }
    let mut ops = vec![1];
    ops.extend(words::string("GLSL.std.450"));
    inst(&mut w, op::EXT_INST_IMPORT, &ops);
    inst(&mut w, op::MEMORY_MODEL, &[0, 1]);
    let modes = [
        (exec::ORIGIN_UPPER_LEFT, "OriginUpperLeft"),
        (exec::EARLY_FRAGMENT_TESTS, "EarlyFragmentTests"),
        (exec::DEPTH_REPLACING, "DepthReplacing"),
        (exec::DEPTH_GREATER, "DepthGreater"),
        (exec::DEPTH_LESS, "DepthLess"),
        (exec::STENCIL_REF_REPLACING, "StencilRefReplacingEXT"),
        (exec::OUTPUT_TRIANGLES, "OutputTrianglesEXT"),
        (exec::OUTPUT_LINES, "OutputLinesEXT"),
    ];
    for (m, n) in modes {
        inst(&mut w, op::EXECUTION_MODE, &[2, m]);
        want.push(format!("OpExecutionMode %2 {n}"));
    }
    let decos = [
        (deco::BLOCK, "Block"),
        (deco::NO_PERSPECTIVE, "NoPerspective"),
        (deco::FLAT, "Flat"),
        (deco::CENTROID, "Centroid"),
        (deco::SAMPLE, "Sample"),
        (deco::COHERENT, "Coherent"),
        (deco::NON_WRITABLE, "NonWritable"),
        (deco::NON_READABLE, "NonReadable"),
        (deco::NON_UNIFORM, "NonUniform"),
        (deco::PER_PRIMITIVE, "PerPrimitiveEXT"),
        (deco::PER_VERTEX, "PerVertexKHR"),
    ];
    for (d, n) in decos {
        inst(&mut w, op::DECORATE, &[3, d]);
        want.push(format!("OpDecorate %3 {n}"));
    }
    for (d, n) in [(deco::ARRAY_STRIDE, "ArrayStride"), (deco::LOCATION, "Location"), (deco::COMPONENT, "Component"), (deco::BINDING, "Binding"), (deco::DESCRIPTOR_SET, "DescriptorSet"), (deco::OFFSET, "Offset")] {
        inst(&mut w, op::DECORATE, &[3, d, 5]);
        want.push(format!("OpDecorate %3 {n} 5"));
    }
    let builtins = [
        (builtin::POSITION, "Position"),
        (builtin::PRIMITIVE_ID, "PrimitiveId"),
        (builtin::LAYER, "Layer"),
        (builtin::VIEWPORT_INDEX, "ViewportIndex"),
        (builtin::FRAG_COORD, "FragCoord"),
        (builtin::FRONT_FACING, "FrontFacing"),
        (builtin::SAMPLE_ID, "SampleId"),
        (builtin::SAMPLE_MASK, "SampleMask"),
        (builtin::FRAG_DEPTH, "FragDepth"),
        (builtin::WORKGROUP_ID, "WorkgroupId"),
        (builtin::LOCAL_INVOCATION_ID, "LocalInvocationId"),
        (builtin::GLOBAL_INVOCATION_ID, "GlobalInvocationId"),
        (builtin::LOCAL_INVOCATION_INDEX, "LocalInvocationIndex"),
        (builtin::SUBGROUP_SIZE, "SubgroupSize"),
        (builtin::SUBGROUP_LOCAL_INVOCATION_ID, "SubgroupLocalInvocationId"),
        (builtin::VERTEX_INDEX, "VertexIndex"),
        (builtin::INSTANCE_INDEX, "InstanceIndex"),
        (builtin::BASE_VERTEX, "BaseVertex"),
        (builtin::BASE_INSTANCE, "BaseInstance"),
        (builtin::FRAG_STENCIL_REF, "FragStencilRefEXT"),
        (builtin::BARY_COORD, "BaryCoordKHR"),
        (builtin::BARY_COORD_NO_PERSP, "BaryCoordNoPerspKHR"),
        (builtin::PRIMITIVE_TRIANGLE_INDICES, "PrimitiveTriangleIndicesEXT"),
    ];
    for (b, n) in builtins {
        inst(&mut w, op::DECORATE, &[3, deco::BUILT_IN, b]);
        want.push(format!("OpDecorate %3 BuiltIn {n}"));
    }
    let gl = [
        (glsl::ROUND_EVEN, "RoundEven"),
        (glsl::TRUNC, "Trunc"),
        (glsl::F_ABS, "FAbs"),
        (glsl::FLOOR, "Floor"),
        (glsl::CEIL, "Ceil"),
        (glsl::FRACT, "Fract"),
        (glsl::SIN, "Sin"),
        (glsl::COS, "Cos"),
        (glsl::TAN, "Tan"),
        (glsl::ASIN, "Asin"),
        (glsl::ACOS, "Acos"),
        (glsl::ATAN, "Atan"),
        (glsl::SINH, "Sinh"),
        (glsl::COSH, "Cosh"),
        (glsl::TANH, "Tanh"),
        (glsl::EXP2, "Exp2"),
        (glsl::LOG2, "Log2"),
        (glsl::SQRT, "Sqrt"),
        (glsl::INVERSE_SQRT, "InverseSqrt"),
        (glsl::FIND_I_LSB, "FindILsb"),
        (glsl::FIND_S_MSB, "FindSMsb"),
        (glsl::FIND_U_MSB, "FindUMsb"),
    ];
    // (in a function: OpExtInst is no module-level instruction)
    inst(&mut w, op::FUNCTION, &[4, 5, 0, 6]);
    inst(&mut w, op::LABEL, &[7]);
    // (each result an id of its own: the disassembler checks that much)
    let mut next = 100u32;
    let mut fresh = || {
        next += 1;
        next
    };
    for (g, n) in gl {
        let r = fresh();
        inst(&mut w, op::EXT_INST, &[8, r, 1, g, 10]);
        want.push(format!("%{r} = OpExtInst %8 %1 {n} %10"));
    }
    for (g, n) in [(glsl::U_MIN, "UMin"), (glsl::S_MIN, "SMin"), (glsl::U_MAX, "UMax"), (glsl::S_MAX, "SMax"), (glsl::N_MIN, "NMin"), (glsl::N_MAX, "NMax")] {
        let r = fresh();
        inst(&mut w, op::EXT_INST, &[8, r, 1, g, 10, 11]);
        want.push(format!("%{r} = OpExtInst %8 %1 {n} %10 %11"));
    }
    for (g, n) in [(glsl::FMA, "Fma"), (glsl::N_CLAMP, "NClamp")] {
        let r = fresh();
        inst(&mut w, op::EXT_INST, &[8, r, 1, g, 10, 11, 12]);
        want.push(format!("%{r} = OpExtInst %8 %1 {n} %10 %11 %12"));
    }
    for (g, n) in [(glsl::PACK_HALF_2X16, "PackHalf2x16"), (glsl::UNPACK_HALF_2X16, "UnpackHalf2x16")] {
        let r = fresh();
        inst(&mut w, op::EXT_INST, &[8, r, 1, g, 10]);
        want.push(format!("%{r} = OpExtInst %8 %1 {n} %10"));
    }
    // Opcodes whose operands are all ids: (opcode, name, operand count after type and result).
    let ids = [
        (op::CONVERT_F_TO_U, "OpConvertFToU", 1),
        (op::CONVERT_F_TO_S, "OpConvertFToS", 1),
        (op::CONVERT_S_TO_F, "OpConvertSToF", 1),
        (op::CONVERT_U_TO_F, "OpConvertUToF", 1),
        (op::U_CONVERT, "OpUConvert", 1),
        (op::S_CONVERT, "OpSConvert", 1),
        (op::BITCAST, "OpBitcast", 1),
        (op::COPY_OBJECT, "OpCopyObject", 1),
        (op::NOT, "OpNot", 1),
        (op::BIT_REVERSE, "OpBitReverse", 1),
        (op::BIT_COUNT, "OpBitCount", 1),
        (op::LOGICAL_NOT, "OpLogicalNot", 1),
        (op::IS_NAN, "OpIsNan", 1),
        (op::IS_INF, "OpIsInf", 1),
        (op::DPDX_COARSE, "OpDPdxCoarse", 1),
        (op::DPDY_COARSE, "OpDPdyCoarse", 1),
        (op::DPDX_FINE, "OpDPdxFine", 1),
        (op::DPDY_FINE, "OpDPdyFine", 1),
        (op::LOAD, "OpLoad", 1),
        (op::IMAGE_QUERY_SIZE, "OpImageQuerySize", 1),
        (op::IMAGE_QUERY_LEVELS, "OpImageQueryLevels", 1),
        (op::IMAGE_QUERY_SAMPLES, "OpImageQuerySamples", 1),
        (op::I_ADD, "OpIAdd", 2),
        (op::F_ADD, "OpFAdd", 2),
        (op::I_SUB, "OpISub", 2),
        (op::F_SUB, "OpFSub", 2),
        (op::I_MUL, "OpIMul", 2),
        (op::F_MUL, "OpFMul", 2),
        (op::U_DIV, "OpUDiv", 2),
        (op::S_DIV, "OpSDiv", 2),
        (op::F_DIV, "OpFDiv", 2),
        (op::U_MOD, "OpUMod", 2),
        (op::LOGICAL_EQUAL, "OpLogicalEqual", 2),
        (op::LOGICAL_NOT_EQUAL, "OpLogicalNotEqual", 2),
        (op::LOGICAL_OR, "OpLogicalOr", 2),
        (op::LOGICAL_AND, "OpLogicalAnd", 2),
        (op::I_EQUAL, "OpIEqual", 2),
        (op::I_NOT_EQUAL, "OpINotEqual", 2),
        (op::U_GREATER_THAN, "OpUGreaterThan", 2),
        (op::S_GREATER_THAN, "OpSGreaterThan", 2),
        (op::U_GREATER_THAN_EQUAL, "OpUGreaterThanEqual", 2),
        (op::S_GREATER_THAN_EQUAL, "OpSGreaterThanEqual", 2),
        (op::U_LESS_THAN, "OpULessThan", 2),
        (op::S_LESS_THAN, "OpSLessThan", 2),
        (op::U_LESS_THAN_EQUAL, "OpULessThanEqual", 2),
        (op::S_LESS_THAN_EQUAL, "OpSLessThanEqual", 2),
        (op::F_ORD_EQUAL, "OpFOrdEqual", 2),
        (op::F_UNORD_EQUAL, "OpFUnordEqual", 2),
        (op::F_ORD_NOT_EQUAL, "OpFOrdNotEqual", 2),
        (op::F_UNORD_NOT_EQUAL, "OpFUnordNotEqual", 2),
        (op::F_ORD_LESS_THAN, "OpFOrdLessThan", 2),
        (op::F_UNORD_LESS_THAN, "OpFUnordLessThan", 2),
        (op::F_ORD_GREATER_THAN, "OpFOrdGreaterThan", 2),
        (op::F_UNORD_GREATER_THAN, "OpFUnordGreaterThan", 2),
        (op::F_ORD_LESS_THAN_EQUAL, "OpFOrdLessThanEqual", 2),
        (op::F_UNORD_LESS_THAN_EQUAL, "OpFUnordLessThanEqual", 2),
        (op::F_ORD_GREATER_THAN_EQUAL, "OpFOrdGreaterThanEqual", 2),
        (op::F_UNORD_GREATER_THAN_EQUAL, "OpFUnordGreaterThanEqual", 2),
        (op::SHIFT_RIGHT_LOGICAL, "OpShiftRightLogical", 2),
        (op::SHIFT_RIGHT_ARITHMETIC, "OpShiftRightArithmetic", 2),
        (op::SHIFT_LEFT_LOGICAL, "OpShiftLeftLogical", 2),
        (op::BITWISE_OR, "OpBitwiseOr", 2),
        (op::BITWISE_XOR, "OpBitwiseXor", 2),
        (op::BITWISE_AND, "OpBitwiseAnd", 2),
        (op::SAMPLED_IMAGE, "OpSampledImage", 2),
        (op::IMAGE_QUERY_SIZE_LOD, "OpImageQuerySizeLod", 2),
        (op::IMAGE_QUERY_LOD, "OpImageQueryLod", 2),
        (op::SELECT, "OpSelect", 3),
        (op::BIT_FIELD_S_EXTRACT, "OpBitFieldSExtract", 3),
        (op::BIT_FIELD_U_EXTRACT, "OpBitFieldUExtract", 3),
        (op::ACCESS_CHAIN, "OpAccessChain", 3),
        (op::COMPOSITE_CONSTRUCT, "OpCompositeConstruct", 3),
        (op::GROUP_NON_UNIFORM_ELECT, "OpGroupNonUniformElect", 1),
        (op::GROUP_NON_UNIFORM_ALL, "OpGroupNonUniformAll", 2),
        (op::GROUP_NON_UNIFORM_ANY, "OpGroupNonUniformAny", 2),
        (op::GROUP_NON_UNIFORM_BROADCAST_FIRST, "OpGroupNonUniformBroadcastFirst", 2),
        (op::GROUP_NON_UNIFORM_BALLOT, "OpGroupNonUniformBallot", 2),
        (op::GROUP_NON_UNIFORM_SHUFFLE, "OpGroupNonUniformShuffle", 3),
        (op::GROUP_NON_UNIFORM_QUAD_BROADCAST, "OpGroupNonUniformQuadBroadcast", 3),
        (op::GROUP_NON_UNIFORM_QUAD_SWAP, "OpGroupNonUniformQuadSwap", 3),
        (op::ATOMIC_COMPARE_EXCHANGE, "OpAtomicCompareExchange", 6),
        (op::ATOMIC_EXCHANGE, "OpAtomicExchange", 4),
        (op::ATOMIC_I_ADD, "OpAtomicIAdd", 4),
        (op::ATOMIC_I_SUB, "OpAtomicISub", 4),
        (op::ATOMIC_S_MIN, "OpAtomicSMin", 4),
        (op::ATOMIC_U_MIN, "OpAtomicUMin", 4),
        (op::ATOMIC_S_MAX, "OpAtomicSMax", 4),
        (op::ATOMIC_U_MAX, "OpAtomicUMax", 4),
        (op::ATOMIC_AND, "OpAtomicAnd", 4),
        (op::ATOMIC_OR, "OpAtomicOr", 4),
        (op::ATOMIC_XOR, "OpAtomicXor", 4),
        (op::IMAGE_FETCH, "OpImageFetch", 2),
        (op::IMAGE_READ, "OpImageRead", 2),
        (op::IMAGE_SAMPLE_IMPLICIT_LOD, "OpImageSampleImplicitLod", 2),
        (op::IMAGE_SAMPLE_EXPLICIT_LOD, "OpImageSampleExplicitLod", 2),
        (op::IMAGE_GATHER, "OpImageGather", 3),
        (op::IMAGE_DREF_GATHER, "OpImageDrefGather", 3),
        (op::IMAGE_SAMPLE_DREF_IMPLICIT_LOD, "OpImageSampleDrefImplicitLod", 3),
        (op::IMAGE_SAMPLE_DREF_EXPLICIT_LOD, "OpImageSampleDrefExplicitLod", 3),
    ];
    for (o, n, k) in ids {
        let r = fresh();
        let mut operands = vec![8, r];
        operands.extend((0..k).map(|i| 10 + i));
        // (the explicit-level sample needs its image operands: Lod %13)
        if o == op::IMAGE_SAMPLE_EXPLICIT_LOD || o == op::IMAGE_SAMPLE_DREF_EXPLICIT_LOD {
            operands.extend([2, 13]);
        }
        inst(&mut w, o, &operands);
        let args: Vec<String> = (0..k).map(|i| format!("%{}", 10 + i)).collect();
        let tail = if o == op::IMAGE_SAMPLE_EXPLICIT_LOD || o == op::IMAGE_SAMPLE_DREF_EXPLICIT_LOD { " Lod %13" } else { "" };
        want.push(format!("%{r} = {n} %8 {}{tail}", args.join(" ")));
    }
    inst(&mut w, op::EXECUTION_MODE, &[2, exec::OUTPUT_VERTICES, 3]);
    want.push("OpExecutionMode %2 OutputVertices 3".into());
    inst(&mut w, op::EXECUTION_MODE, &[2, exec::OUTPUT_PRIMITIVES, 1]);
    want.push("OpExecutionMode %2 OutputPrimitivesEXT 1".into());
    inst(&mut w, op::ENTRY_POINT, &[exec::MESH, 2, 0]);
    want.push("OpEntryPoint MeshEXT %2 \"\"".into());
    let r = fresh();
    inst(&mut w, op::IMAGE_TEXEL_POINTER, &[8, r, 10, 11, 12]);
    want.push(format!("%{r} = OpImageTexelPointer %8 %10 %11 %12"));
    let r = fresh();
    inst(&mut w, op::IS_HELPER_INVOCATION, &[8, r]);
    want.push(format!("%{r} = OpIsHelperInvocationEXT %8"));
    let r = fresh();
    inst(&mut w, op::ARRAY_LENGTH, &[8, r, 10, 0]);
    want.push(format!("%{r} = OpArrayLength %8 %10 0"));
    inst(&mut w, op::SET_MESH_OUTPUTS, &[10, 11]);
    want.push("OpSetMeshOutputsEXT %10 %11".into());
    inst(&mut w, op::IMAGE_WRITE, &[10, 11, 12]);
    want.push("OpImageWrite %10 %11 %12".into());
    let r = fresh();
    inst(&mut w, op::TYPE_POINTER, &[r, super::words::class::IMAGE, 8]);
    want.push(format!("%{r} = OpTypePointer Image %8"));
    let r = fresh();
    inst(&mut w, op::TYPE_IMAGE, &[r, 8, 1, 0, 0, 0, 2, 33]);
    want.push(format!("%{r} = OpTypeImage %8 2D 0 0 0 2 R32ui"));
    inst(&mut w, op::DEMOTE_TO_HELPER_INVOCATION, &[]);
    want.push("OpDemoteToHelperInvocation".into());
    inst(&mut w, op::SELECTION_MERGE, &[20, 0]);
    want.push("OpSelectionMerge %20 None".into());
    inst(&mut w, op::LOOP_MERGE, &[20, 21, 0]);
    want.push("OpLoopMerge %20 %21 None".into());
    inst(&mut w, op::BRANCH_CONDITIONAL, &[22, 20, 21]);
    want.push("OpBranchConditional %22 %20 %21".into());
    inst(&mut w, op::UNREACHABLE, &[]);
    want.push("OpUnreachable".into());
    let Some(text) = disassembly(&w) else {
        eprintln!("spirv-dis is not installed: the numbers are not checked against SPIRV-Tools");
        return;
    };
    let lines: Vec<String> = text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
    for want in &want {
        assert!(lines.iter().any(|l| l == want), "spirv-dis does not print {want:?}:\n{text}");
    }
}

// ---- the structuriser ----

/// `succ` as an [`Input`] without joins; `copyable` blocks may be copied.
fn graph(succ: &[&[usize]], copyable: &[usize]) -> Input {
    Input {
        succ: succ.iter().map(|s| s.to_vec()).collect(),
        phis: vec![Vec::new(); succ.len()],
        copyable: (0..succ.len()).map(|b| copyable.contains(&b)).collect(),
        def_of: Vec::new(),
        joinable: Vec::new(),
        uses: vec![Vec::new(); succ.len()],
    }
}

/// A plan laid out as a module: every block a label, its merge, and its branch on a constant
/// (the conditions are no part of the structure), validated.
fn laid_out(what: &str, plan: &cfg::Plan) -> Vec<u32> {
    let mut b = Builder::new();
    b.capability(cap::SHADER);
    b.memory_model(0, 1);
    let void = b.void();
    let fnty = b.ty(Type::Function(void, vec![]));
    let main = b.id();
    let cond = b.const_bool(true);
    b.entry_point(exec::GL_COMPUTE, main, "main", &[]);
    b.execution_mode(main, exec::LOCAL_SIZE, &[1, 1, 1]);
    let labels: std::collections::HashMap<usize, u32> = plan.order.iter().map(|&k| (k, b.id())).collect();
    let mut f = Vec::new();
    inst(&mut f, op::FUNCTION, &[void, main, 0, fnty]);
    for &k in &plan.order {
        let n = &plan.nodes[k];
        inst(&mut f, op::LABEL, &[labels[&k]]);
        match n.merge {
            Merge::None => {}
            Merge::Selection(m) => inst(&mut f, op::SELECTION_MERGE, &[labels[&m], 0]),
            Merge::Loop(m, c) => inst(&mut f, op::LOOP_MERGE, &[labels[&m], labels[&c], 0]),
        }
        match n.succ[..] {
            [] if n.content.is_some() => inst(&mut f, op::RETURN, &[]),
            [] => inst(&mut f, op::UNREACHABLE, &[]),
            [t] => inst(&mut f, op::BRANCH, &[labels[&t]]),
            [t, e] => inst(&mut f, op::BRANCH_CONDITIONAL, &[cond, labels[&t], labels[&e]]),
            _ => unreachable!(),
        }
    }
    inst(&mut f, op::FUNCTION_END, &[]);
    b.function(&f);
    let w = b.words();
    validated(what, &w);
    w
}

#[test]
fn an_if_else_merges_where_its_arms_meet() {
    let p = cfg::plan(&graph(&[&[1, 2], &[3], &[3], &[]], &[])).unwrap();
    assert_eq!(p.nodes[0].merge, Merge::Selection(3));
    laid_out("if-else", &p);
}

#[test]
fn a_loop_gets_one_continue_block_and_its_exit_as_merge() {
    // 0 -> 1 (header) -> 2 -> {1, 3}; 3 ends.
    let p = cfg::plan(&graph(&[&[1], &[2], &[1, 3], &[]], &[])).unwrap();
    let Merge::Loop(m, c) = p.nodes[1].merge else { panic!("no loop merge on the header: {:?}", p.nodes[1]) };
    assert_eq!(m, 3);
    assert_eq!(p.nodes[c].succ, vec![1], "the continue block branches back");
    assert!(p.nodes[c].content.is_none());
    assert_eq!(p.nodes[2].succ, vec![c, 3], "the latch goes through the continue block");
    // The header keeps only its joins and the merge; its code moved to the block after it.
    assert!(p.nodes[1].content.is_none());
    laid_out("loop", &p);
}

#[test]
fn nested_ifs_ending_together_get_a_merge_each() {
    // 0 -> {1, 4}; 1 -> {2, 3}; 2, 3 -> 4; 4 ends: the inner if's paths meet at 4 too.
    let p = cfg::plan(&graph(&[&[1, 4], &[2, 3], &[4], &[4], &[]], &[])).unwrap();
    let (Merge::Selection(outer), Merge::Selection(inner)) = (p.nodes[0].merge, p.nodes[1].merge) else { panic!() };
    assert_eq!(outer, 4);
    assert_ne!(inner, 4, "one block cannot merge two constructs");
    assert_eq!(p.nodes[inner].succ, vec![4]);
    laid_out("nested ifs", &p);
}

#[test]
fn a_shared_stop_block_is_copied_into_each_loop_exit() {
    // The loop limit's stop: 0 -> 1 (header); 1 -> {2, 5}; 2 -> {3, 5}; 3 -> {1 (back while
    // below the limit), 4}; 4 ends; 5 ends (one stop block, two edges into it).
    let p = cfg::plan(&graph(&[&[1], &[2, 5], &[3, 5], &[1, 4], &[], &[]], &[5])).unwrap();
    let stops: Vec<usize> = (0..p.nodes.len()).filter(|&k| p.nodes[k].content == Some(5) && p.order.contains(&k)).collect();
    assert_eq!(stops.len(), 2, "one copy per edge: {:?}", p.nodes);
    laid_out("stop copies", &p);
}

#[test]
fn a_break_and_a_continue_need_no_merge() {
    // 0 -> 1 (header); 1 -> 2; 2 -> {5 (break), 3}; 3 -> {1 (continue), 4}; 4 -> 1; 5 ends.
    let p = cfg::plan(&graph(&[&[1], &[2], &[5, 3], &[1, 4], &[1], &[]], &[])).unwrap();
    assert!(matches!(p.nodes[1].merge, Merge::Loop(5, _)), "{:?}", p.nodes[1]);
    laid_out("break and continue", &p);
}

#[test]
fn a_selection_whose_one_side_returns_merges_at_the_other() {
    // 0 -> 1 (header); 1 -> 2; 2 -> {3 (returns), 4}; 4 -> {1, 5}; 5 ends.
    let p = cfg::plan(&graph(&[&[1], &[2], &[3, 4], &[], &[1, 5], &[]], &[])).unwrap();
    laid_out("return inside a loop", &p);
}

#[test]
fn two_loops_in_a_row_and_one_inside_another() {
    // 0 -> 1 (loop A) -> 2 -> {1, 3}; 3 (loop B) -> 4 -> {5 (loop C) , 7}; 5 -> 6 -> {5, 4};
    // 7 -> {3, 8}; 8 ends.
    let p = cfg::plan(&graph(&[&[1], &[2], &[1, 3], &[4], &[5, 7], &[6], &[5, 4], &[3, 8], &[]], &[])).unwrap();
    laid_out("loops", &p);
}

#[test]
fn an_irreducible_graph_is_refused_by_name() {
    // 0 -> {1, 2}; 1 -> 2; 2 -> 1: a loop entered at two blocks.
    let e = cfg::plan(&graph(&[&[1, 2], &[2], &[1, 3], &[]], &[])).err().unwrap_or_default();
    assert!(e.contains("irreducible"), "{e}");
}

/// A graph with values: block `b` defines value `b` (instruction `b`) and reads `reads[b]`
/// (instructions); `phis` are (block, instruction, incoming (instruction, block)), the
/// instructions numbered from the block count on.
fn valued(succ: &[&[usize]], copyable: &[usize], reads: &[&[u32]], phis: &[(usize, u32, &[(u32, usize)])]) -> Input {
    let n = succ.len();
    let mut g = graph(succ, copyable);
    let count = n + phis.len();
    g.def_of = (0..count).map(|i| if i < n { i } else { phis[i - n].0 }).collect();
    g.joinable = vec![true; count];
    for (b, r) in reads.iter().enumerate() {
        g.uses[b] = r.iter().map(|&i| V::Inst(i)).filter(|v| matches!(v, V::Inst(i) if g.def_of[*i as usize] != b)).collect();
    }
    for &(b, i, inc) in phis {
        g.phis[b].push((i, inc.iter().map(|&(v, p)| (V::Inst(v), p)).collect()));
    }
    g
}

/// A plan laid out as a module with its values: block `b` defines its value as a sum of 1 and
/// the values it reads (`input.uses[b]` and its own joins, renamed as the plan says), all 32-bit
/// unsigned; joins as the plan has them; a block's two-way branch tests its value, an added
/// block's its selector. Validated, so the values' dominance and the joins' parents are checked
/// with the structure.
fn laid_out_with_values(what: &str, input: &Input, plan: &cfg::Plan) -> Vec<u32> {
    use cfg::PVal;
    let mut b = Builder::new();
    b.capability(cap::SHADER);
    b.memory_model(0, 1);
    let void = b.void();
    let fnty = b.ty(Type::Function(void, vec![]));
    let main = b.id();
    let u = b.u32();
    let boolt = b.bool();
    let one = b.const_u32(1);
    let five = b.const_u32(5);
    b.entry_point(exec::GL_COMPUTE, main, "main", &[]);
    b.execution_mode(main, exec::LOCAL_SIZE, &[1, 1, 1]);
    let labels: std::collections::HashMap<usize, u32> = plan.order.iter().map(|&k| (k, b.id())).collect();
    let ids: Vec<u32> = (0..input.def_of.len().max(input.succ.len())).map(|_| b.id()).collect();
    let mut synth: std::collections::HashMap<usize, u32> = std::collections::HashMap::new();
    let mut pval = |b: &mut Builder, v: PVal| -> u32 {
        match v {
            PVal::Orig(V::Inst(i)) => ids[i as usize],
            PVal::Synth(s) => *synth.entry(s).or_insert_with(|| b.id()),
            PVal::Const(k) => b.const_u32(k),
            _ => b.undef(u),
        }
    };
    let mut f = Vec::new();
    inst(&mut f, op::FUNCTION, &[void, main, 0, fnty]);
    for &k in &plan.order {
        let n = &plan.nodes[k];
        inst(&mut f, op::LABEL, &[labels[&k]]);
        for phi in &n.phis {
            let mut ops = vec![u, pval(&mut b, phi.key)];
            for &(v, from) in &phi.incoming {
                ops.push(pval(&mut b, v));
                ops.push(labels[&from]);
            }
            inst(&mut f, op::PHI, &ops);
        }
        let mut value = None;
        if let Some(c) = n.content {
            let mut acc = one;
            let own: Vec<V> = input.phis[c].iter().map(|(i, _)| V::Inst(*i)).collect();
            for &v in input.uses[c].iter().chain(&own) {
                let r = match plan.rename.get(&(k, v)) {
                    Some(&r) => pval(&mut b, r),
                    None => pval(&mut b, PVal::Orig(v)),
                };
                let next = b.id();
                inst(&mut f, op::I_ADD, &[u, next, acc, r]);
                acc = next;
            }
            let id = if n.copy { b.id() } else { ids[c] };
            inst(&mut f, op::I_ADD, &[u, id, acc, one]);
            value = Some(id);
        }
        let cond = (n.succ.len() == 2).then(|| {
            let c = b.id();
            match (n.test, value) {
                (Some((sel, k)), _) => {
                    let s = pval(&mut b, sel);
                    let kk = b.const_u32(k);
                    inst(&mut f, op::I_EQUAL, &[boolt, c, s, kk]);
                }
                (None, Some(v)) => inst(&mut f, op::U_GREATER_THAN, &[boolt, c, v, five]),
                (None, None) => panic!("{what}: a two-way branch with no condition: {n:?}"),
            }
            c
        });
        match n.merge {
            Merge::None => {}
            Merge::Selection(m) => inst(&mut f, op::SELECTION_MERGE, &[labels[&m], 0]),
            Merge::Loop(m, c) => inst(&mut f, op::LOOP_MERGE, &[labels[&m], labels[&c], 0]),
        }
        match n.succ[..] {
            [] if n.content.is_some() => inst(&mut f, op::RETURN, &[]),
            [] => inst(&mut f, op::UNREACHABLE, &[]),
            [t] => inst(&mut f, op::BRANCH, &[labels[&t]]),
            [t, e] => inst(&mut f, op::BRANCH_CONDITIONAL, &[cond.unwrap(), labels[&t], labels[&e]]),
            _ => unreachable!(),
        }
    }
    inst(&mut f, op::FUNCTION_END, &[]);
    b.function(&f);
    let w = b.words();
    validated(what, &w);
    w
}

#[test]
fn a_jump_past_an_enclosing_constructs_code_leaves_through_its_merge() {
    // The console's skip: 0 -> {1, 3}; 1 -> {4 (past 3), 2}; 2 -> 3; 3 -> 4; 4 ends. 3 is a
    // join of 0's paths that 1's jump to 4 does not pass: no construct of 1 can end at 4.
    let g = valued(&[&[1, 3], &[4, 2], &[3], &[4], &[]], &[], &[&[], &[0], &[1], &[0], &[0]], &[(4, 5, &[(1, 1), (3, 3)])]);
    let p = cfg::plan(&g).unwrap();
    let Merge::Selection(m0) = p.nodes[0].merge else { panic!("{:?}", p.nodes[0]) };
    assert!(p.nodes[m0].content.is_none() && p.nodes[m0].test.is_some(), "0 merges at a block that sends each path on: {:?}", p.nodes[m0]);
    laid_out_with_values("jump past", &g, &p);
}

#[test]
fn a_selection_whose_paths_meet_only_past_a_shared_block_is_laid_out() {
    // 0 -> {1, 2}; 1 -> {3, 5}; 2 -> {3, 4}; 3 -> 5; 4 -> 5; 5 ends: 1's paths meet at 5 only,
    // through 3, which 2 reaches too (the paths of 1 meet only at a block 1 does not reach first).
    let g = valued(&[&[1, 2], &[3, 5], &[3, 4], &[5], &[5], &[]], &[], &[&[], &[0], &[0], &[0], &[2], &[0]], &[(3, 6, &[(1, 1), (2, 2)])]);
    let p = cfg::plan(&g).unwrap();
    laid_out_with_values("shared block", &g, &p);
}

#[test]
fn a_loop_whose_exits_meet_after_code_reached_from_outside_gets_one_merge() {
    // 0 -> {1, 6}; 1 (header) -> 2; 2 -> {5, 3}; 3 -> {1, 4}; 4 -> 6; 5 -> 7; 6 -> 7; 7 ends.
    // The exits (to 5 and 4) meet at 7 only after 6, which 0 reaches past the loop.
    let g = valued(
        &[&[1, 6], &[2], &[5, 3], &[1, 4], &[6], &[7], &[7], &[]],
        &[],
        &[&[], &[0], &[1], &[2], &[3], &[2], &[0], &[0]],
        &[(6, 8, &[(0, 0), (3, 4)])],
    );
    let p = cfg::plan(&g).unwrap();
    let Merge::Loop(m, _) = p.nodes[1].merge else { panic!("{:?}", p.nodes[1]) };
    assert!(p.nodes[m].test.is_some(), "the loop's merge sends each exit on: {:?}", p.nodes[m]);
    laid_out_with_values("loop exits past outside code", &g, &p);
}

#[test]
fn a_loop_whose_exits_never_meet_gets_one_merge() {
    // 0 -> 1 (header) -> {2, 4}; 2 -> {1, 3}; 3 -> 5 (returns after more code); 4 returns;
    // 5 -> {6, 7}; 6, 7 return: the exits 4 and 3 never meet.
    let g = valued(&[&[1], &[2, 4], &[1, 3], &[5], &[], &[6, 7], &[], &[]], &[], &[&[], &[0], &[1], &[2], &[1], &[3], &[5], &[5]], &[]);
    let p = cfg::plan(&g).unwrap();
    laid_out_with_values("loop exits never meet", &g, &p);
}

#[test]
fn a_value_read_past_a_loops_merge_is_joined() {
    // 0 -> {1, 7}; 1 (header) -> {2, 5}; 2 -> {3, 6}; 3 -> {1, 4}; 4 -> 7; 5 -> 7; 6 -> 8;
    // 7 -> 8; 8 ends. The exits meet at 8 only after 7, which 0 reaches too, so they go through
    // one merge block; 6 reads 2's value, which no longer dominates 6 then.
    let g = valued(
        &[&[1, 7], &[2, 5], &[3, 6], &[1, 4], &[7], &[7], &[8], &[8], &[]],
        &[],
        &[&[], &[0], &[1], &[2], &[3], &[1], &[2], &[0], &[0]],
        &[],
    );
    let p = cfg::plan(&g).unwrap();
    assert!(!p.rename.is_empty(), "6's read of 2's value is joined");
    laid_out_with_values("value past a loop", &g, &p);
}

/// A small deterministic generator (xorshift64*).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// A random reducible graph of `n` blocks with values: forward edges to the next few blocks
/// (every block reached), back edges to a dominator, blocks that end the program (some
/// copyable), each block reading values of blocks that dominate it, and joins whose incoming
/// values dominate their edges.
fn random_graph(r: &mut Rng, n: usize) -> Input {
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut has_pred = vec![false; n];
    has_pred[0] = true;
    for i in 0..n - 1 {
        let reach = |r: &mut Rng| i + 1 + r.below((n - i - 1).min(5));
        let mut first = reach(r);
        if !has_pred[i + 1] {
            first = i + 1;
        }
        match r.below(10) {
            0 if i > 0 && has_pred[i + 1] => {}
            1..=5 => succ[i].push(first),
            _ => {
                succ[i].push(first);
                let second = reach(r);
                if second != first {
                    succ[i].push(second);
                }
            }
        }
        for &s in &succ[i] {
            has_pred[s] = true;
        }
    }
    // Dominators of the forward graph (unchanged by back edges to dominators).
    let mut idom = vec![usize::MAX; n];
    idom[0] = 0;
    let doms = |idom: &[usize], b: usize| -> Vec<usize> {
        let mut d = vec![b];
        let mut x = b;
        while idom[x] != x {
            x = idom[x];
            d.push(x);
        }
        d
    };
    for b in 1..n {
        let preds: Vec<usize> = (0..b).filter(|&p| succ[p].contains(&b)).collect();
        let mut chains: Vec<Vec<usize>> = preds.iter().map(|&p| doms(&idom, p)).collect();
        let first = chains.remove(0);
        idom[b] = *first.iter().find(|x| chains.iter().all(|c| c.contains(x))).unwrap();
    }
    for u in 1..n {
        if succ[u].len() == 1 && r.below(4) == 0 {
            let d = doms(&idom, u);
            let h = d[r.below(d.len())];
            succ[u].push(h);
        }
    }
    let copyable: Vec<usize> = (1..n).filter(|&b| succ[b].is_empty() && r.below(2) == 0).collect();
    let mut reads: Vec<Vec<u32>> = vec![Vec::new(); n];
    for (b, rd) in reads.iter_mut().enumerate() {
        let d = doms(&idom, b);
        for _ in 0..r.below(3) {
            let x = d[r.below(d.len())];
            if x != b && !rd.contains(&(x as u32)) {
                rd.push(x as u32);
            }
        }
    }
    let mut phis: Vec<(usize, u32, Vec<(u32, usize)>)> = Vec::new();
    for b in 1..n {
        let preds: Vec<usize> = (0..n).filter(|&p| succ[p].contains(&b)).collect();
        if preds.len() >= 2 && !copyable.contains(&b) && r.below(2) == 0 {
            let inc = preds
                .iter()
                .map(|&p| {
                    let d = doms(&idom, p);
                    (d[r.below(d.len())] as u32, p)
                })
                .collect();
            phis.push((b, (n + phis.len()) as u32, inc));
        }
    }
    let succ_refs: Vec<&[usize]> = succ.iter().map(|s| s.as_slice()).collect();
    let read_refs: Vec<&[u32]> = reads.iter().map(|s| s.as_slice()).collect();
    let phi_refs: Vec<(usize, u32, &[(u32, usize)])> = phis.iter().map(|(b, i, inc)| (*b, *i, inc.as_slice())).collect();
    valued(&succ_refs, &copyable, &read_refs, &phi_refs)
}

#[test]
fn random_reducible_graphs_come_out_valid() {
    // Every reducible graph is laid out, and its module (structure, values, joins) validates.
    if super::external_validate(&[]).is_none() {
        eprintln!("spirv-val is not installed: the random graphs are not checked");
        return;
    }
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    let cases: usize = std::env::var("XLATE_CFG_CASES").ok().and_then(|c| c.parse().ok()).unwrap_or(1500);
    if let Ok(seed) = std::env::var("XLATE_CFG_SEED") {
        r = Rng(seed.parse().unwrap_or(1));
    }
    for case in 0..cases {
        let n = 3 + r.below(if case < 1000 { 12 } else { 40 });
        let g = random_graph(&mut r, n);
        let p = cfg::plan(&g).unwrap_or_else(|e| panic!("case {case}: {e}: {:?}", g.succ));
        laid_out_with_values(&format!("case {case}: {:?}", g.succ), &g, &p);
    }
}

// ---- programs ----

/// The opcode of instruction `name` in encoding `e` (the console ISA's tables in `shader`).
fn code(e: shader::isa::Enc, name: &str) -> u32 {
    (0..1024u16).find(|&k| shader::isa::name(e, k) == Some(name)).unwrap_or_else(|| panic!("{name}")) as u32
}
use shader::isa::Enc;
pub(super) const VCC: u32 = 106;
pub(super) const EXEC: u32 = 126;
/// A VGPR as a source operand.
pub(super) const fn vr(n: u32) -> u32 {
    256 + n
}
/// Inline constants: an integer 0..64, and the float ones.
pub(super) const fn int(k: u32) -> u32 {
    128 + k
}
pub(super) const F_ONE: u32 = 242;
pub(super) const F_MINUS_ONE: u32 = 243;
pub(super) const F_TWO: u32 = 244;
pub(super) const F_FOUR: u32 = 246;

pub(super) fn sop1(n: &str, d: u32, s0: u32) -> u32 {
    0xBE80_0000 | d << 16 | code(Enc::Sop1, n) << 8 | s0
}
pub(super) fn sop2(n: &str, d: u32, s0: u32, s1: u32) -> u32 {
    0x8000_0000 | code(Enc::Sop2, n) << 23 | d << 16 | s1 << 8 | s0
}
pub(super) fn sopc(n: &str, s0: u32, s1: u32) -> u32 {
    0xBF00_0000 | code(Enc::Sopc, n) << 16 | s1 << 8 | s0
}
pub(super) fn sopp(n: &str, imm: i16) -> u32 {
    0xBF80_0000 | code(Enc::Sopp, n) << 16 | u32::from(imm as u16)
}
pub(super) fn vop1(n: &str, d: u32, s0: u32) -> u32 {
    0x7E00_0000 | d << 17 | code(Enc::Vop1, n) << 9 | s0
}
pub(super) fn vop2(n: &str, d: u32, s0: u32, v1: u32) -> u32 {
    code(Enc::Vop2, n) << 25 | d << 17 | v1 << 9 | s0
}
pub(super) fn vopc(n: &str, s0: u32, v1: u32) -> u32 {
    0x7C00_0000 | code(Enc::Vopc, n) << 17 | v1 << 9 | s0
}
/// `exp <target> v[a], v[b], v[c], v[d]`, all channels, `done` and `vm` as given.
pub(super) fn exp(target: u32, done: bool, v: [u32; 4]) -> [u32; 2] {
    // (`vm`, the valid mask, on a pixel program's last colour export)
    let vm = done && target < 8;
    [0xF800_0000 | u32::from(vm) << 12 | u32::from(done) << 11 | target << 4 | 0xF, v[0] | v[1] << 8 | v[2] << 16 | v[3] << 24]
}
/// `v_interp_p1_f32` (op 0) or `p2` (1) of attribute `attr` channel `chan` into `dst` from `src`.
pub(super) fn interp(p2: bool, dst: u32, attr: u32, chan: u32, src: u32) -> u32 {
    0xC800_0000 | dst << 18 | u32::from(p2) << 16 | attr << 10 | chan << 8 | src
}
pub(super) fn endpgm() -> u32 {
    sopp("s_endpgm", 0)
}

/// A signature element as upstream's fixtures make them.
pub(super) fn element(name: &str, index: u32, kind: u8, comp: u8, row: u32, usage: u8) -> SigElement {
    SigElement { name: name.into(), index, kind, comp, interp: 0, row: Some(row), col: 0, cols: if kind == 1 { 1 } else { 4 }, usage, half: false }
}

/// Runs `native` through the whole engine (`emit`, as upstream's fixtures do) with the given
/// signatures: the host shader and its SPIR-V.
pub(super) fn through_engine(native: &NativeProgram, inputs: &[SigElement], outputs: &[SigElement]) -> (super::super::HostShader, Result<Vec<u32>, String>) {
    let isg1 = container::signature(inputs, true);
    let osg1 = container::signature(outputs, false);
    let bytes = crate::dxbc::build(&[(FourCC::ISG1, &isg1), (FourCC::OSG1, &osg1)]);
    let c = Container::parse(&bytes).unwrap();
    let p = crate::ir::build(&native.patched_code(), native.wave64, native.vgprs).unwrap();
    let st = crate::structure::structure(&p).unwrap();
    let res = crate::resource::track(&p, &native.layout, native.stage, Some(&st)).unwrap();
    let io = crate::io::raise(&p, native).unwrap();
    let (h, made) = super::with_spirv(|| super::super::emit(&c, native, &p, &st, &io, &res));
    let h = h.unwrap();
    let spirv = super::spirv_of(&made, &h.dxil);
    (h, spirv)
}

pub(super) fn bytes_of(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// The pixel program of the card test: from SV_Position, x * y doubled in even columns,
/// x + y, the row as a float, and x.
pub(super) fn position_pixel() -> NativeProgram {
    let words = [
        vop1("v_cvt_u32_f32", 2, vr(0)),
        vop1("v_cvt_u32_f32", 3, vr(1)),
        vop2("v_and_b32", 4, int(1), 2),
        vop2("v_mul_f32", 5, vr(0), 1),
        vopc("v_cmp_eq_u32", int(0), 4),
        sop1("s_and_saveexec_b32", 0, VCC),
        sopp("s_cbranch_execz", 1),
        vop2("v_mul_f32", 5, F_TWO, 5),
        sop2("s_or_b32", EXEC, EXEC, 0),
        vop2("v_add_f32", 6, vr(0), 1),
        vop1("v_cvt_f32_u32", 7, vr(3)),
    ];
    let mut code: Vec<u32> = words.to_vec();
    code.extend(exp(0, true, [5, 6, 7, 0]));
    code.push(endpgm());
    NativeProgram {
        stage: HwStage::Ps,
        wave64: false,
        vgprs: 8,
        layout: vec![],
        used: vec![],
        io: StageIo::Ps { inputs: vec![], input_addr: 1 << 8 | 1 << 9, db_shader_control: 0, patches: vec![] },
        code: bytes_of(&code),
    }
}

pub(super) fn position_pixel_signatures() -> (Vec<SigElement>, Vec<SigElement>) {
    let mut pos = element("SV_Position", 0, 3, 9, 0, 0b11);
    pos.usage = 0b11;
    (vec![pos], vec![element("SV_Target", 0, 16, 9, 0, 15)])
}

/// The vertex program of the card test: a triangle over the whole screen from the vertex id
/// ((-1, -1), (3, -1), (-1, 3)), its position also as TEXCOORD0.
pub(super) fn full_screen_vertex() -> NativeProgram {
    let mut code = vec![
        vop2("v_and_b32", 1, int(1), 0),
        vop2("v_lshrrev_b32", 2, int(1), 0),
        vop1("v_cvt_f32_u32", 1, vr(1)),
        vop1("v_cvt_f32_u32", 2, vr(2)),
        vop2("v_mul_f32", 1, F_FOUR, 1),
        vop2("v_add_f32", 1, F_MINUS_ONE, 1),
        vop2("v_mul_f32", 2, F_FOUR, 2),
        vop2("v_add_f32", 2, F_MINUS_ONE, 2),
        vop1("v_mov_b32", 3, int(0)),
        vop1("v_mov_b32", 4, F_ONE),
    ];
    code.extend(exp(32, false, [1, 2, 3, 4]));
    code.extend(exp(12, true, [1, 2, 3, 4]));
    code.push(endpgm());
    NativeProgram {
        stage: HwStage::Vs,
        wave64: false,
        vgprs: 8,
        layout: vec![],
        used: vec![],
        io: StageIo::Vs { inputs: vec![], outputs: vec![VsOutput { usage: Usage::Generic, row: 1, param: 0, fp16: false, pack2: false }] },
        code: bytes_of(&code),
    }
}

pub(super) fn full_screen_vertex_signatures() -> (Vec<SigElement>, Vec<SigElement>) {
    let mut id = element("SV_VertexID", 0, 1, 5, 0, 1);
    id.cols = 1;
    (vec![id], vec![element("SV_Position", 0, 3, 9, 0, 15), element("TEXCOORD", 0, 0, 9, 1, 15)])
}

/// A pixel program reading TEXCOORD0 interpolated (`v_interp_p1/p2` with the perspective
/// centre's i and j in v0 and v1) and exporting its x and y, and 1 - x.
pub(super) fn interpolating_pixel() -> NativeProgram {
    let mut code = vec![interp(false, 2, 0, 0, 0), interp(true, 2, 0, 0, 1), interp(false, 3, 0, 1, 0), interp(true, 3, 0, 1, 1), vop2("v_sub_f32", 4, F_ONE, 2), vop1("v_mov_b32", 5, F_ONE)];
    code.extend(exp(0, true, [2, 3, 4, 5]));
    code.push(endpgm());
    NativeProgram {
        stage: HwStage::Ps,
        wave64: false,
        vgprs: 8,
        layout: vec![],
        used: vec![],
        io: StageIo::Ps {
            inputs: vec![PsInput { usage: Usage::Generic, row: 1, mask: 0b0011, attr: 0, flat: false, fp16: false, pack2: false, row2: 0 }],
            input_addr: 1 << 1,
            db_shader_control: 0,
            patches: vec![],
        },
        code: bytes_of(&code),
    }
}

pub(super) fn interpolating_pixel_signatures() -> (Vec<SigElement>, Vec<SigElement>) {
    let mut t = element("TEXCOORD", 0, 0, 9, 1, 0b11);
    t.cols = 4;
    (vec![t], vec![element("SV_Target", 0, 16, 9, 0, 15)])
}

#[test]
fn a_console_pixel_program_with_a_lane_branch_converts_and_validates() {
    let (i, o) = position_pixel_signatures();
    let (_, spirv) = through_engine(&position_pixel(), &i, &o);
    let w = spirv.unwrap();
    validated("position pixel program", &w);
    if let Some(text) = disassembly(&w) {
        assert!(text.contains("BuiltIn FragCoord"), "{text}");
        assert!(text.contains("OpSelectionMerge"), "{text}");
        assert!(text.contains("OpExecutionMode %") && text.contains("OriginUpperLeft"), "{text}");
    }
}

/// Every float add, subtract, multiply and divide the program makes is decorated NoContraction:
/// the console's `v_mul_f32` then `v_add_f32` are two roundings, and without the decoration the
/// card's compiler may fuse them into one, differently in two programs computing the same value
/// (a depth-only pass and the colour pass after it: their depths then differ in the last bits
/// and the colour pass's depth test fails in patches, the characters' black blotches).
#[test]
fn float_arithmetic_is_never_contracted() {
    let (i, o) = position_pixel_signatures();
    let (_, spirv) = through_engine(&position_pixel(), &i, &o);
    let w = spirv.unwrap();
    let (mut arith, mut exact) = (Vec::new(), std::collections::HashSet::new());
    let mut at = 5;
    while at < w.len() {
        let (n, opcode) = ((w[at] >> 16) as usize, (w[at] & 0xffff) as u16);
        if matches!(opcode, op::F_ADD | op::F_SUB | op::F_MUL | op::F_DIV | op::F_REM) {
            arith.push(w[at + 2]);
        }
        if opcode == op::DECORATE && w[at + 2] == deco::NO_CONTRACTION {
            exact.insert(w[at + 1]);
        }
        at += n.max(1);
    }
    assert!(arith.len() >= 3, "the program's multiplies and add are there: {arith:?}");
    let loose: Vec<u32> = arith.iter().copied().filter(|r| !exact.contains(r)).collect();
    assert!(loose.is_empty(), "float results the card may contract: {loose:?} of {arith:?}");
    validated("position pixel program", &w);
}

#[test]
fn a_console_vertex_program_converts_and_validates() {
    let (i, o) = full_screen_vertex_signatures();
    let (_, spirv) = through_engine(&full_screen_vertex(), &i, &o);
    let w = spirv.unwrap();
    validated("full-screen vertex program", &w);
    if let Some(text) = disassembly(&w) {
        assert!(text.contains("BuiltIn VertexIndex") && text.contains("BuiltIn BaseVertex"), "{text}");
        assert!(text.contains("BuiltIn Position"), "{text}");
        assert!(text.contains("Location 1"), "TEXCOORD0 at its register: {text}");
    }
}

#[test]
fn a_console_interpolating_pixel_program_converts_and_validates() {
    let (i, o) = interpolating_pixel_signatures();
    let (_, spirv) = through_engine(&interpolating_pixel(), &i, &o);
    let w = spirv.unwrap();
    validated("interpolating pixel program", &w);
}

/// A console loop: a counter in s1 from 0 to the user-data dword 0 (a root constant in s0),
/// adding the lane's thread id each time; stored to a heap raw buffer through a table (the
/// upstream fixture's way of reaching a UAV).
pub(super) fn looping_compute() -> NativeProgram {
    let mut words = vec![
        sop1("s_mov_b32", 1, int(0)),            // s1 = 0 (the counter)
        vop1("v_mov_b32", 1, int(0)),            // v1 = 0 (the sum)
        // loop:
        vop2("v_add_nc_u32", 1, vr(0), 1),       // v1 += thread id
        sop2("s_add_u32", 1, 1, int(1)),         // s1 += 1
        sopc("s_cmp_lt_u32", 1, 0),              // scc = s1 < s0
        sopp("s_cbranch_scc1", -4),              // back to loop
        sop1("s_mov_b32", 5, int(0)),            // s5 = 0 (the table pointer's high half)
    ];
    // s_load_dwordx4 s[12:15], s[4:5], 0x0 (the UAV's descriptor from the table in s4)
    words.extend([0xF408_0302, 0xFA00_0000]);
    words.extend([
        vop2("v_lshlrev_b32", 2, int(2), 0),     // v2 = thread id * 4
        // buffer_store_dword v1, v2, s[12:15], 0 offen
        0x38 << 26 | 0x1C << 18 | 1 << 12,
        0x80 << 24 | (12 >> 2) << 16 | 1 << 8 | 2,
        endpgm(),
    ]);
    NativeProgram {
        stage: HwStage::Cs,
        wave64: false,
        vgprs: 4,
        layout: vec![
            crate::RootParam { root: crate::RootType::Constants, table_offset_dwords: 0, sgprs: 1, base_register: 0, user_data: 0, slot: 0 },
            crate::RootParam { root: crate::RootType::Table, table_offset_dwords: 0, sgprs: 1, base_register: 0, user_data: 4, slot: 1 },
        ],
        used: vec![crate::UsedResource { kind: crate::ResourceType::Uav, root: crate::RootType::Table, table_offset_dwords: 0, lower_bound: 0, stride: 4, dwords: 4, user_data: 4, slot: 1 }],
        io: StageIo::Cs(ComputeIo { rsrc2: 5 << 1, threads: [64, 1, 1] }),
        code: bytes_of(&words),
    }
}

/// A console compute program that converts a buffer of f32 values to 16-bit floats in place:
/// 64 threads, each `v_cvt_f16_f32` of the dword at its id, then 64 dwords on, as many times as
/// root constant 0 says; each dword becomes its half in the low 16 bits, 0 above.
pub(super) fn half_conversion_compute() -> NativeProgram {
    let mut words = vec![sop1("s_mov_b32", 5, int(0))]; // s5 = 0 (the table pointer's high half)
    // s_load_dwordx4 s[12:15], s[4:5], 0x0 (the UAV's descriptor from the table in s4)
    words.extend([0xF408_0302, 0xFA00_0000]);
    words.extend([
        sop1("s_mov_b32", 1, int(0)),              // s1 = 0 (the counter)
        sop2("s_lshl_b32", 3, int(64), int(2)),    // s3 = 256 (64 dwords)
        vop2("v_lshlrev_b32", 2, int(2), 0),       // v2 = thread id * 4
        // loop:
        vop1("v_mov_b32", 4, int(0)),              // v4 = 0
        // buffer_load_dword v3, v2, s[12:15], 0 offen
        0x38 << 26 | 0x0C << 18 | 1 << 12,
        0x80 << 24 | (12 >> 2) << 16 | 3 << 8 | 2,
        sopp("s_waitcnt", 0),
        vop1("v_cvt_f16_f32", 4, vr(3)),           // v4.lo = half(v3)
        // buffer_store_dword v4, v2, s[12:15], 0 offen
        0x38 << 26 | 0x1C << 18 | 1 << 12,
        0x80 << 24 | (12 >> 2) << 16 | 4 << 8 | 2,
        vop2("v_add_nc_u32", 2, 3, 2),             // v2 += s3
        sop2("s_add_u32", 1, 1, int(1)),           // s1 += 1
        sopc("s_cmp_lt_u32", 1, 0),                // scc = s1 < s0
        sopp("s_cbranch_scc1", -11),               // back to loop
        endpgm(),
    ]);
    NativeProgram {
        stage: HwStage::Cs,
        wave64: false,
        vgprs: 8,
        layout: vec![
            crate::RootParam { root: crate::RootType::Constants, table_offset_dwords: 0, sgprs: 1, base_register: 0, user_data: 0, slot: 0 },
            crate::RootParam { root: crate::RootType::Table, table_offset_dwords: 0, sgprs: 1, base_register: 0, user_data: 4, slot: 1 },
        ],
        used: vec![crate::UsedResource { kind: crate::ResourceType::Uav, root: crate::RootType::Table, table_offset_dwords: 0, lower_bound: 0, stride: 4, dwords: 4, user_data: 4, slot: 1 }],
        io: StageIo::Cs(ComputeIo { rsrc2: 5 << 1, threads: [64, 1, 1] }),
        code: bytes_of(&words),
    }
}

/// A console compute program of 64 threads that applies instructions `op` (`v7 = op(v4, v5,
/// v6)`, v7 first 0) to records of four dwords (A, B, C, result): each thread its record, then
/// 64 records on, as many times as root constant 0 says.
pub(super) fn three_operand_compute(op: &[u32]) -> NativeProgram {
    let load = |vdata: u32, offset: u32| [0x38 << 26 | 0x0C << 18 | 1 << 12 | offset, 0x80 << 24 | (12 >> 2) << 16 | vdata << 8 | 2];
    let mut words = vec![sop1("s_mov_b32", 5, int(0))]; // s5 = 0 (the table pointer's high half)
    // s_load_dwordx4 s[12:15], s[4:5], 0x0 (the UAV's descriptor from the table in s4)
    words.extend([0xF408_0302, 0xFA00_0000]);
    words.extend([
        sop1("s_mov_b32", 1, int(0)),              // s1 = 0 (the counter)
        sop2("s_lshl_b32", 3, int(64), int(4)),    // s3 = 1024 (64 records)
        vop2("v_lshlrev_b32", 2, int(4), 0),       // v2 = thread id * 16
    ]);
    // loop: buffer_load_dword v4, v5, v6 at +0, +4, +8
    words.extend(load(4, 0));
    words.extend(load(5, 4));
    words.extend(load(6, 8));
    words.extend([sopp("s_waitcnt", 0), vop1("v_mov_b32", 7, int(0))]);
    words.extend(op);
    let back = -14 - op.len() as i16;
    words.extend([
        // buffer_store_dword v7, v2, s[12:15], 0 offen offset:12
        0x38 << 26 | 0x1C << 18 | 1 << 12 | 12,
        0x80 << 24 | (12 >> 2) << 16 | 7 << 8 | 2,
        vop2("v_add_nc_u32", 2, 3, 2),             // v2 += s3
        sop2("s_add_u32", 1, 1, int(1)),           // s1 += 1
        sopc("s_cmp_lt_u32", 1, 0),                // scc = s1 < s0
        sopp("s_cbranch_scc1", back),              // back to loop
        endpgm(),
    ]);
    NativeProgram { code: bytes_of(&words), ..half_conversion_compute() }
}

/// `v_fma_f16 v7, v4, v5, v6` (VOP3) and `v_pk_fma_f16 v7, v4, v5, v6` (VOP3P, op_sel_hi on
/// every source).
pub(super) const V_FMA_F16: [u32; 2] = [0xD400_0000 | 0x34b << 16 | 7, 262 << 18 | 261 << 9 | 260];
pub(super) const V_PK_FMA_F16: [u32; 2] = [0xCC00_0000 | 0x0e << 16 | 1 << 14 | 7, 3 << 27 | 262 << 18 | 261 << 9 | 260];
/// `v_add_f16 v7, v4, v5` (VOP3), `v_pk_add_f16` and `v_pk_mul_f16 v7, v4, v5` (VOP3P).
pub(super) const V_ADD_F16: [u32; 2] = [0xD400_0000 | 0x132 << 16 | 7, 261 << 9 | 260];
pub(super) const V_PK_ADD_F16: [u32; 2] = [0xCC00_0000 | 0x0f << 16 | 1 << 14 | 7, 3 << 27 | 261 << 9 | 260];
/// `v_add_f16 v7, v4, v5 src1_sel:WORD_1` (SDWA: the low half of v4 and the high half of v5).
pub(super) const V_ADD_F16_SDWA: [u32; 2] = [0x32 << 25 | 7 << 17 | 5 << 9 | 0xF9, 4 | 6 << 8 | 6 << 16 | 5 << 24];
pub(super) const V_PK_MUL_F16: [u32; 2] = [0xCC00_0000 | 0x10 << 16 | 1 << 14 | 7, 3 << 27 | 261 << 9 | 260];

/// [`three_operand_compute`] of `op` translated with the host fact `fp16_rte` on or off.
pub(super) fn three_operand(op: &[u32], rte: bool) -> (super::super::HostShader, Result<Vec<u32>, String>) {
    let was = super::super::shader::TEST_FP16_RTE.replace(Some(rte));
    let r = through_engine(&three_operand_compute(op), &[], &[]);
    super::super::shader::TEST_FP16_RTE.set(was);
    r
}

/// [`half_conversion_compute`] translated with the host fact `fp16_rte` on or off (`Some`), or
/// as the process has it (`None`).
pub(super) fn half_conversion(rte: Option<bool>) -> (super::super::HostShader, Result<Vec<u32>, String>) {
    let was = super::super::shader::TEST_FP16_RTE.replace(rte);
    let r = through_engine(&half_conversion_compute(), &[], &[]);
    super::super::shader::TEST_FP16_RTE.set(was);
    r
}

/// The console's `v_cvt_f16_f32` rounds to nearest even. For a host of `fp16_rte` it is the
/// host's conversion, OpFConvert to a 16-bit float, with that rounding declared
/// (RoundingModeRTE for 16, 32 and 64 bits, the capabilities Float16 and RoundingModeRTE);
/// for any other host, the software rounding around PackHalf2x16, with no mode declared. Both
/// validate.
#[test]
fn a_half_conversion_is_the_hosts_where_the_host_rounds_to_nearest_even() {
    let (_, rte) = half_conversion(Some(true));
    let rte = rte.unwrap_or_else(|e| panic!("{e}"));
    validated("half conversion, fp16_rte", &rte);
    let (_, soft) = half_conversion(Some(false));
    let soft = soft.unwrap_or_else(|e| panic!("{e}"));
    validated("half conversion, software rounding", &soft);
    // The words themselves: the capabilities, the modes, the instructions.
    let has = |w: &[u32], opcode: u16, operands: &[u32]| {
        let mut i = 5;
        while i < w.len() {
            let n = (w[i] >> 16) as usize;
            if w[i] & 0xffff == u32::from(opcode) && w[i + 1..i + n].ends_with(operands) {
                return true;
            }
            i += n.max(1);
        }
        false
    };
    let count = |w: &[u32], opcode: u16| {
        let (mut i, mut k) = (5, 0);
        while i < w.len() {
            k += usize::from(w[i] & 0xffff == u32::from(opcode));
            i += ((w[i] >> 16) as usize).max(1);
        }
        k
    };
    for width in [16, 32, 64] {
        assert!(has(&rte, op::EXECUTION_MODE, &[exec::ROUNDING_MODE_RTE, width]), "RoundingModeRTE {width}");
        assert!(!has(&soft, op::EXECUTION_MODE, &[exec::ROUNDING_MODE_RTE, width]));
    }
    assert!(has(&rte, op::CAPABILITY, &[cap::FLOAT16]) && has(&rte, op::CAPABILITY, &[cap::ROUNDING_MODE_RTE]));
    assert!(!has(&soft, op::CAPABILITY, &[cap::ROUNDING_MODE_RTE]));
    assert_eq!(count(&rte, op::F_CONVERT), 1, "one conversion, the host's");
    assert_eq!(count(&soft, op::F_CONVERT), 0);
    // (an extended instruction: type, result, set, its number, operands)
    let pack = |w: &[u32]| {
        let (mut i, mut found) = (5, false);
        while i < w.len() {
            found |= w[i] & 0xffff == u32::from(op::EXT_INST) && w.get(i + 4) == Some(&glsl::PACK_HALF_2X16);
            i += ((w[i] >> 16) as usize).max(1);
        }
        found
    };
    assert!(!pack(&rte), "no PackHalf2x16 for a host of fp16_rte");
    assert!(pack(&soft), "the software rounding converts with PackHalf2x16");
    if let Some(text) = disassembly(&rte) {
        assert!(text.contains("RoundingModeRTE 16") && text.contains("OpFConvert"), "{text}");
    }
    // The software rounding is about a dozen instructions more.
    assert!(soft.len() > rte.len() + 40, "{} words against {}", soft.len(), rte.len());
}

#[test]
fn a_console_compute_loop_with_a_heap_buffer_converts_and_validates() {
    let (h, spirv) = through_engine(&looping_compute(), &[], &[]);
    let w = spirv.unwrap_or_else(|e| panic!("{e}"));
    validated("looping compute program", &w);
    let text = disassembly(&w).unwrap_or_default();
    if !text.is_empty() {
        assert!(text.contains("OpLoopMerge"), "{text}");
        assert!(text.contains("LocalSize 64 1 1"), "{text}");
    }
    assert!(!h.user_data.is_empty(), "the loop's bound comes from the user data");
}

/// Upstream's own fixture (`scalar_buffer_loads_read_the_same_dwords_one_call_or_four`, a
/// Windows test there): scalar loads of a table SRV at constant and computed offsets, stored to
/// a table UAV. Its words, as upstream writes them.
pub(super) fn upstream_scalar_loads() -> NativeProgram {
    const LOADS: [(u32, u32); 3] = [(16, 8), (24, 4), (32, 16)];
    let mut words: Vec<u32> = vec![0xBE85_0380, 0xF408_0202, 0xFA00_0000, 0xF408_0302, 0xFA00_0020, 0xF42C_0404, 0x0000_0000, 0xF428_0604, 0xFA00_0008, 0xF430_0804, 0x0200_0004];
    let mut out_dword = 0u32;
    for (first, n) in LOADS {
        for k in 0..n {
            words.push(0x7E00_0000 | 1 << 17 | 0x001 << 9 | (first + k));
            words.push(0x38 << 26 | 0x1C << 18 | (4 * out_dword));
            words.push(0x80 << 24 | (12 >> 2) << 16 | 1 << 8);
            out_dword += 1;
        }
    }
    words.push(0xBF81_0000);
    let table = |kind, at| crate::UsedResource { kind, root: crate::RootType::Table, table_offset_dwords: at, lower_bound: 0, stride: 4, dwords: 4, user_data: 4, slot: 1 };
    NativeProgram {
        stage: HwStage::Cs,
        wave64: false,
        vgprs: 4,
        layout: vec![
            crate::RootParam { root: crate::RootType::Constants, table_offset_dwords: 0, sgprs: 4, base_register: 0, user_data: 0, slot: 0 },
            crate::RootParam { root: crate::RootType::Table, table_offset_dwords: 0, sgprs: 1, base_register: 0, user_data: 4, slot: 1 },
        ],
        used: vec![table(crate::ResourceType::Srv, 0), table(crate::ResourceType::Uav, 8)],
        io: StageIo::Cs(ComputeIo { rsrc2: 5 << 1, threads: [1, 1, 1] }),
        code: bytes_of(&words),
    }
}

#[test]
fn upstreams_scalar_load_fixture_converts_and_validates() {
    let (_, spirv) = through_engine(&upstream_scalar_loads(), &[], &[]);
    let w = spirv.unwrap_or_else(|e| panic!("{e}"));
    validated("upstream's scalar loads", &w);
}

// ---- modules built with `Shader`, as upstream's tests build them ----

/// Upstream's `constant_color` (a pixel program writing one colour), finished with SPIR-V.
#[test]
fn upstreams_constant_colour_module_converts_and_validates() {
    let mut s = Shader::new(true);
    s.outputs.push(element("SV_Target", 0, 16, 9, 0, 15));
    let b = s.entry;
    for (c, v) in [1.0f32, 0.5, 0.25, 1.0].into_iter().enumerate() {
        let args = [s.m.i32(0), s.m.i32(0), s.m.i8(c as u8), s.m.f32(v.to_bits())];
        s.op(b, "storeOutput.f32", Attr::NoUnwind, s.t.void, 5, &args);
    }
    s.m.terminate(b, Term::Ret);
    let (dxil, made) = super::with_spirv(|| s.finish());
    let w = super::spirv_of(&made, &dxil).unwrap();
    validated("constant colour", &w);
}

/// A compute module of upstream's `root_views_made_globally_coherent_validate` form: the
/// value 7 stored at dword 0 of root UAV u3, plain and globally coherent.
#[test]
fn upstreams_root_uav_store_converts_and_validates() {
    for coherent in [false, true] {
        let mut s = Shader::new(false);
        s.threads = Some([1, 1, 1]);
        s.root_uavs_coherent = coherent;
        let h = s.root_uav_handle(3);
        let (entry, void, iu) = (s.entry, s.t.void, s.m.undef(s.t.i32));
        let (zero, seven, mask, align) = (s.m.i32(0), s.m.i32(7), s.m.i8(1), s.m.i32(4));
        s.op(entry, "rawBufferStore.i32", Attr::NoUnwind, void, 140, &[h, zero, iu, seven, iu, iu, iu, mask, align]);
        s.m.terminate(entry, Term::Ret);
        let (dxil, made) = super::with_spirv(|| s.finish());
        let w = super::spirv_of(&made, &dxil).unwrap();
        validated("root UAV store", &w);
        let text = disassembly(&w).unwrap_or_default();
        if !text.is_empty() {
            assert!(text.contains("DescriptorSet 1") && text.contains("Binding 3"), "{text}");
            assert_eq!(text.contains("Coherent"), coherent, "{text}");
        }
    }
}

/// An operation with no SPIR-V form written fails the program by its name, never a guess.
#[test]
fn an_unwritten_operation_fails_by_name() {
    let mut s = Shader::new(false);
    s.threads = Some([1, 1, 1]);
    let (entry, i32t) = (s.entry, s.t.i32);
    let x = s.m.i32(5);
    // Msad (opcode 50) is no operation this back end writes.
    let r = s.op(entry, "tertiary.i32", Attr::ReadNone, i32t, 50, &[x, x, x]);
    let h = s.root_uav_handle(0);
    let (void, iu, zero, mask, align) = (s.t.void, s.m.undef(i32t), s.m.i32(0), s.m.i8(1), s.m.i32(4));
    s.op(entry, "rawBufferStore.i32", Attr::NoUnwind, void, 140, &[h, zero, iu, r, iu, iu, iu, mask, align]);
    s.m.terminate(entry, Term::Ret);
    let (dxil, made) = super::with_spirv(|| s.finish());
    let e = super::spirv_of(&made, &dxil).unwrap_err();
    assert!(e.contains("tertiary.i32") && e.contains("50"), "{e}");
    // and the DXIL is made all the same
    assert!(Container::parse(&dxil).is_ok());
}

#[test]
fn a_mesh_program_of_lines_fails_by_name() {
    let mut s = Shader::new(false);
    s.threads = Some([32, 1, 1]);
    s.mesh = Some(super::super::shader::Mesh { max_vertices: 2, max_primitives: 1, topology: 1 });
    let b = s.entry;
    s.m.terminate(b, Term::Ret);
    let (dxil, made) = super::with_spirv(|| s.finish());
    let e = super::spirv_of(&made, &dxil).unwrap_err();
    assert!(e.contains("mesh program of lines"), "{e}");
}

/// Upstream's `triangle_mesh` fixture (a Linux test there too): a one-wave mesh program whose
/// lanes all export primitive `prim` and, as vertex `lane`, the position (lane & 1 ? 3 : -1,
/// lane & 2 ? 3 : -1, 0.5, 1), so triangle (0, 1, 2) covers the target. Its words as upstream
/// writes them.
pub(super) fn upstream_triangle_mesh(prim: u32) -> (NativeProgram, Vec<SigElement>) {
    let (x, y) = (4f32.to_bits(), 2f32.to_bits());
    let words = [
        0xD765_0001u32, 0x0001_00C1, 0x3604_0281, 0x3606_0282, 0x7E04_0D02, 0x7E06_0D03, 0x1008_04FF, x, 0x0608_08F3, 0x100A_06FF, y, 0x060A_0AF3, 0x7E0C_02F0, 0x7E0E_02F2,
        0x7E12_02FF, prim, 0xF800_0941, 0x0000_0009, 0xF800_08CF, 0x0706_0504, 0xBF81_0000,
    ];
    let native = NativeProgram {
        stage: HwStage::Ms,
        wave64: false,
        vgprs: 10,
        layout: vec![],
        used: vec![],
        io: StageIo::Ms(crate::native::MeshIo { outputs: vec![], clip_cntl: 0, threads: 32, max_vertices: 32, max_primitives: 32, topology: 2, lds_bytes: 0 }),
        code: bytes_of(&words),
    };
    (native, vec![element("SV_Position", 0, 3, 9, 0, 15)])
}

#[test]
fn upstreams_triangle_mesh_converts_and_validates() {
    // (primitive 0 = (0, 1, 2), with edge flags, and culled)
    for prim in [0x0020_0400u32, 0x2028_0600, 1 << 31] {
        let (native, outputs) = upstream_triangle_mesh(prim);
        let (_, spirv) = through_engine(&native, &[], &outputs);
        let w = spirv.unwrap_or_else(|e| panic!("{prim:#x}: {e}"));
        validated("triangle mesh", &w);
        if let Some(text) = disassembly(&w) {
            assert!(text.contains("OpSetMeshOutputsEXT") && text.contains("PrimitiveTriangleIndicesEXT") && text.contains("OutputVertices 32"), "{text}");
        }
    }
}

/// The SPIR-V hook leaves the DXIL as it is: the same program finished with and without it
/// gives the same bytes.
#[test]
fn the_dxil_is_the_same_with_spirv_made_or_not() {
    let (i, o) = position_pixel_signatures();
    let native = position_pixel();
    let isg1 = container::signature(&i, true);
    let osg1 = container::signature(&o, false);
    let bytes = crate::dxbc::build(&[(FourCC::ISG1, &isg1), (FourCC::OSG1, &osg1)]);
    let c = Container::parse(&bytes).unwrap();
    let p = crate::ir::build(&native.patched_code(), native.wave64, native.vgprs).unwrap();
    let st = crate::structure::structure(&p).unwrap();
    let res = crate::resource::track(&p, &native.layout, native.stage, Some(&st)).unwrap();
    let io = crate::io::raise(&p, &native).unwrap();
    let plain = super::super::emit(&c, &native, &p, &st, &io, &res).unwrap();
    let (with, made) = super::with_spirv(|| super::super::emit(&c, &native, &p, &st, &io, &res));
    assert_eq!(plain.dxil, with.unwrap().dxil);
    assert_eq!(made.len(), 1);
    for (n, prog) in [looping_compute(), upstream_scalar_loads()].into_iter().enumerate() {
        let (a, _) = through_engine(&prog, &[], &[]);
        let p = crate::ir::build(&prog.patched_code(), prog.wave64, prog.vgprs).unwrap();
        let st = crate::structure::structure(&p).unwrap();
        let res = crate::resource::track(&p, &prog.layout, prog.stage, Some(&st)).unwrap();
        let io = crate::io::raise(&p, &prog).unwrap();
        let empty = crate::dxbc::build(&[(FourCC::ISG1, &container::signature(&[], true)), (FourCC::OSG1, &container::signature(&[], false))]);
        let c = Container::parse(&empty).unwrap();
        let b = super::super::emit(&c, &prog, &p, &st, &io, &res).unwrap();
        assert_eq!(a.dxil, b.dxil, "compute fixture {n}");
    }
}

#[test]
fn the_opcodes_a_module_calls_are_listed() {
    let mut s = Shader::new(true);
    s.outputs.push(element("SV_Target", 0, 16, 9, 0, 15));
    let b = s.entry;
    let args = [s.m.i32(0), s.m.i32(0), s.m.i8(0), s.m.f32(0)];
    s.op(b, "storeOutput.f32", Attr::NoUnwind, s.t.void, 5, &args);
    s.m.terminate(b, Term::Ret);
    assert_eq!(super::body::ops_of(&s.m), vec![(5, "dx.op.storeOutput.f32".to_string())]);
    let _ = V::Const(0);
}

/// Results a thread of [`ops_program`] stores, each at dword `thread * OPS + k`.
pub(super) const OPS: u32 = 38;

/// A compute module of 64 threads, built with `Shader` as upstream's tests build modules,
/// storing for its thread `t` (with `a = t * 0x9E3779B9` and `f = (t - 30) / 16`) the results
/// of the operations whose SPIR-V is more than one instruction, in order: countbits,
/// firstbitLo, firstbitHi, firstbitSHi, bfrev of `a`; Ibfe, Ubfe (t, 7t, a); Bfi (t, 3t, a,
/// !a); saturate f (NaN at thread 63); FMax and FMin of f with NaN (even threads) or 0.25;
/// round_ne, round_ni, round_pi, round_z of 8f; frc 8f; f through a half and back; f's half;
/// UMin and SMax of a and 1000t; a / (t + 1), a % (t + 1); 100f to a signed integer; t - 30
/// to a float; the wave's lane index, lane count, first lane's t, sum of t, prefix sum of t,
/// count of odd t, prefix count of odd t, ballot of odd t (low dword), whether t = 5 is in
/// it; group-shared memory: thread 63 - t's id after a barrier, the sum of every t added
/// atomically, whether this thread's compare-exchange won, the winner's t + 1; and the old
/// value of an atomic add of 1 to dword 0 of root UAV u1.
pub(super) fn ops_program() -> (Vec<u8>, Result<Vec<u32>, String>) {
    use super::super::bitcode::{Bin, Cast, Rmw, pred};
    let mut s = Shader::new(false);
    s.threads = Some([64, 1, 1]);
    s.lds_dwords = 66;
    let e = s.entry;
    let (i32t, f32t, void) = (s.t.i32, s.t.f32, s.t.void);
    let i8 = |s: &mut Shader, x: u8| s.m.i8(x);
    let t = s.op(e, "flattenedThreadIdInGroup.i32", Attr::ReadNone, i32t, 96, &[]);
    let out = s.root_uav_handle(0);
    let counter = s.root_uav_handle(1);
    let mut results: Vec<V> = Vec::new();
    let k = s.m.i32(0x9E37_79B9);
    let a = s.m.bin(e, Bin::Mul, t, k);
    for code in [31, 32, 33, 34, 30] {
        results.push(s.op(e, "unaryBits.i32", Attr::ReadNone, i32t, code, &[a]));
    }
    let seven = s.m.i32(7);
    let t7 = s.m.bin(e, Bin::Mul, t, seven);
    results.push(s.op(e, "tertiary.i32", Attr::ReadNone, i32t, 51, &[t, t7, a]));
    results.push(s.op(e, "tertiary.i32", Attr::ReadNone, i32t, 52, &[t, t7, a]));
    let three = s.m.i32(3);
    let t3 = s.m.bin(e, Bin::Mul, t, three);
    let all = s.m.i32(u32::MAX);
    let na = s.m.bin(e, Bin::Xor, a, all);
    results.push(s.op(e, "quaternary.i32", Attr::ReadNone, i32t, 53, &[t, t3, a, na]));
    let as_int = |s: &mut Shader, x: V| s.m.cast(e, Cast::Bitcast, x, i32t);
    let k30 = s.m.i32(30);
    let tm30 = s.m.bin(e, Bin::Sub, t, k30);
    let tf = s.m.cast(e, Cast::SiToFp, tm30, f32t);
    let sixteenth = s.m.f32(0.0625f32.to_bits());
    let f = s.m.bin(e, Bin::Mul, tf, sixteenth);
    let nan = s.m.f32(0x7FC0_0000);
    let k63 = s.m.i32(63);
    let last = s.m.cmp(e, pred::EQ, t, k63);
    let fnan = s.m.select(e, last, nan, f);
    let sat = s.op(e, "unary.f32", Attr::ReadNone, f32t, 7, &[fnan]);
    results.push(as_int(&mut s, sat));
    let one = s.m.i32(1);
    let odd = s.m.bin(e, Bin::And, t, one);
    let zero = s.m.i32(0);
    let even = s.m.cmp(e, pred::EQ, odd, zero);
    let quarter = s.m.f32(0.25f32.to_bits());
    let other = s.m.select(e, even, nan, quarter);
    for code in [35, 36] {
        let r = s.op(e, "binary.f32", Attr::ReadNone, f32t, code, &[f, other]);
        results.push(as_int(&mut s, r));
    }
    let eight = s.m.f32(8f32.to_bits());
    let f8 = s.m.bin(e, Bin::Mul, f, eight);
    for code in [26, 27, 28, 29, 22] {
        let r = s.op(e, "unary.f32", Attr::ReadNone, f32t, code, &[f8]);
        results.push(as_int(&mut s, r));
    }
    let half = s.op(e, "legacyF32ToF16", Attr::ReadNone, i32t, 130, &[f]);
    let back = s.op(e, "legacyF16ToF32", Attr::ReadNone, f32t, 131, &[half]);
    results.push(as_int(&mut s, back));
    results.push(half);
    let k1000 = s.m.i32(1000);
    let b = s.m.bin(e, Bin::Mul, t, k1000);
    results.push(s.op(e, "binary.i32", Attr::ReadNone, i32t, 40, &[a, b]));
    results.push(s.op(e, "binary.i32", Attr::ReadNone, i32t, 37, &[a, b]));
    let t1 = s.m.bin(e, Bin::Add, t, one);
    results.push(s.m.bin(e, Bin::UDiv, a, t1));
    results.push(s.m.bin(e, Bin::URem, a, t1));
    let hundred = s.m.f32(100f32.to_bits());
    let f100 = s.m.bin(e, Bin::Mul, f, hundred);
    results.push(s.m.cast(e, Cast::FpToSi, f100, i32t));
    results.push(as_int(&mut s, tf));
    // the wave
    results.push(s.op(e, "waveGetLaneIndex", Attr::ReadNone, i32t, 111, &[]));
    results.push(s.op(e, "waveGetLaneCount", Attr::ReadNone, i32t, 112, &[]));
    results.push(s.op(e, "waveReadLaneFirst.i32", Attr::NoUnwind, i32t, 118, &[t]));
    let (sum_op, unsigned) = (i8(&mut s, 0), i8(&mut s, 0));
    results.push(s.op(e, "waveActiveOp.i32", Attr::NoUnwind, i32t, 119, &[t, sum_op, unsigned]));
    results.push(s.op(e, "wavePrefixOp.i32", Attr::NoUnwind, i32t, 121, &[t, sum_op, unsigned]));
    let is_odd = s.m.cmp(e, pred::NE, odd, zero);
    results.push(s.op(e, "waveAllOp", Attr::NoUnwind, i32t, 135, &[is_odd]));
    results.push(s.op(e, "wavePrefixOp", Attr::NoUnwind, i32t, 136, &[is_odd]));
    let four = s.m.named_struct("dx.types.fouri32", vec![i32t; 4]);
    let ballot = s.op(e, "waveActiveBallot", Attr::NoUnwind, four, 116, &[is_odd]);
    results.push(s.m.extract(e, ballot, 0));
    let k5 = s.m.i32(5);
    let is5 = s.m.cmp(e, pred::EQ, t, k5);
    let any = s.op(e, "waveAnyTrue", Attr::NoUnwind, s.t.i1, 113, &[is5]);
    results.push(s.m.cast(e, Cast::ZExt, any, i32t));
    // group-shared memory
    let lds = s.lds();
    let mine = s.m.element(e, lds, t);
    s.m.store(e, mine, t);
    let k64 = s.m.i32(64);
    let k65 = s.m.i32(65);
    let (sum_at, swap_at) = (s.m.element(e, lds, k64), s.m.element(e, lds, k65));
    s.m.store(e, sum_at, zero);
    s.m.store(e, swap_at, zero);
    let sync = s.m.i32(9);
    s.op(e, "barrier", Attr::NoDuplicate, void, 80, &[sync]);
    let mirror = s.m.bin(e, Bin::Sub, k63, t);
    let theirs = s.m.element(e, lds, mirror);
    let theirs = s.m.load(e, theirs);
    s.m.atomic(e, Rmw::Add, sum_at, t);
    let old = s.m.cmpxchg(e, swap_at, zero, t1);
    let won = s.m.cmp(e, pred::EQ, old, zero);
    s.op(e, "barrier", Attr::NoDuplicate, void, 80, &[sync]);
    results.push(theirs);
    results.push(s.m.load(e, sum_at));
    results.push(s.m.cast(e, Cast::ZExt, won, i32t));
    results.push(s.m.load(e, swap_at));
    let iu = s.m.undef(i32t);
    results.push(s.op(e, "atomicBinOp.i32", Attr::NoUnwind, i32t, 78, &[counter, zero, zero, iu, iu, one]));
    assert_eq!(results.len() as u32, OPS);
    let (mask, align) = (s.m.i8(1), s.m.i32(4));
    let ops = s.m.i32(OPS * 4);
    let base = s.m.bin(e, Bin::Mul, t, ops);
    for (n, r) in results.into_iter().enumerate() {
        let off = s.m.i32(4 * n as u32);
        let at = s.m.bin(e, Bin::Add, base, off);
        s.op(e, "rawBufferStore.i32", Attr::NoUnwind, void, 140, &[out, at, iu, r, iu, iu, iu, mask, align]);
    }
    s.m.terminate(e, Term::Ret);
    let (dxil, made) = super::with_spirv(|| s.finish());
    let spirv = super::spirv_of(&made, &dxil);
    (dxil, spirv)
}

#[test]
fn the_operations_module_converts_and_validates() {
    let (_, w) = ops_program();
    validated("operations", &w.unwrap());
}


/// A pixel module reading a heap texture through every sampling operation the back end writes
/// (sample, bias, level, gradient, compare, compare at level 0, gather, a texel load, its size
/// and level count, its level of detail), with an immediate and a heap sampler, and a heap raw
/// buffer's size; and a compute module writing a heap texture and a typed buffer, reading the
/// typed buffer, and adding atomically to a texel. Each converted and validated.
#[test]
fn the_texture_operations_convert_and_validate() {
    // pixel
    let mut s = Shader::new(true);
    s.outputs.push(element("SV_Target", 0, 16, 9, 0, 15));
    let mut tc = element("TEXCOORD", 0, 0, 9, 0, 3);
    tc.interp = 2;
    s.inputs.push(tc);
    s.samplers = 1;
    s.cmp_samplers = 0;
    let e = s.entry;
    let (i32t, f32t, i1t, void, res) = (s.t.i32, s.t.f32, s.t.i1, s.t.void, s.t.res_ret);
    let (z, iu, fu) = (s.m.i32(0), s.m.undef(i32t), s.m.undef(f32t));
    let load = |s: &mut Shader, col: u8| {
        let a = [s.m.i32(0), s.m.i32(0), s.m.i8(col), s.m.undef(s.t.i32)];
        s.op(e, "loadInput.f32", Attr::ReadNone, s.t.f32, 4, &a)
    };
    let (u, v) = (load(&mut s, 0), load(&mut s, 1));
    let idx = s.m.i32(3);
    // Texture2D<float4> (kind 2; component type f32, four of them)
    let tex = s.heap_handle(e, idx, false, false, (2, 9 | 4 << 8));
    let smp = s.sampler_handle(e, 0);
    let sidx = s.m.i32(1);
    let heap_smp = s.heap_handle(e, sidx, true, false, (14, 0));
    let mut acc = s.m.f32(0);
    let mut add = |s: &mut Shader, r: V| {
        let x = s.m.extract(e, r, 0);
        acc = s.m.bin(e, super::super::bitcode::Bin::Add, acc, x);
    };
    let (bias, lod, d) = (s.m.f32(0.5f32.to_bits()), s.m.f32(1f32.to_bits()), s.m.f32(0.01f32.to_bits()));
    let one = s.m.i32(1);
    let r = s.op(e, "sample.f32", Attr::ReadOnly, res, 60, &[tex, smp, u, v, fu, fu, iu, iu, iu, fu]);
    add(&mut s, r);
    let r = s.op(e, "sample.f32", Attr::ReadOnly, res, 60, &[tex, heap_smp, u, v, fu, fu, one, iu, iu, fu]);
    add(&mut s, r);
    let r = s.op(e, "sampleBias.f32", Attr::ReadOnly, res, 61, &[tex, smp, u, v, fu, fu, iu, iu, iu, bias, fu]);
    add(&mut s, r);
    let r = s.op(e, "sampleLevel.f32", Attr::ReadOnly, res, 62, &[tex, smp, u, v, fu, fu, iu, iu, iu, lod]);
    add(&mut s, r);
    let r = s.op(e, "sampleGrad.f32", Attr::ReadOnly, res, 63, &[tex, smp, u, v, fu, fu, iu, iu, iu, d, d, fu, d, d, fu, fu]);
    add(&mut s, r);
    let r = s.op(e, "sampleCmp.f32", Attr::ReadOnly, res, 64, &[tex, smp, u, v, fu, fu, iu, iu, iu, bias, fu]);
    add(&mut s, r);
    let r = s.op(e, "sampleCmpLevelZero.f32", Attr::ReadOnly, res, 65, &[tex, smp, u, v, fu, fu, iu, iu, iu, bias]);
    add(&mut s, r);
    let two = s.m.i32(2);
    let r = s.op(e, "textureGather.f32", Attr::ReadOnly, res, 73, &[tex, smp, u, v, fu, fu, iu, iu, two]);
    add(&mut s, r);
    let r = s.op(e, "textureLoad.f32", Attr::ReadOnly, res, 66, &[tex, z, one, two, iu, iu, iu, iu]);
    add(&mut s, r);
    let clamped = s.m.bool(true);
    let lod_r = s.op(e, "calculateLOD.f32", Attr::ReadOnly, f32t, 81, &[tex, smp, u, v, fu, clamped]);
    acc = s.m.bin(e, super::super::bitcode::Bin::Add, acc, lod_r);
    let dims_t = s.m.named_struct("dx.types.Dimensions", vec![i32t; 4]);
    let dims = s.op(e, "getDimensions", Attr::ReadOnly, dims_t, 72, &[tex, z]);
    let w = s.m.extract(e, dims, 0);
    let levels = s.m.extract(e, dims, 3);
    let n = s.m.bin(e, super::super::bitcode::Bin::Add, w, levels);
    // a raw buffer's size
    let bidx = s.m.i32(4);
    let raw = s.heap_handle(e, bidx, false, false, (11, 0));
    let bdims = s.op(e, "getDimensions", Attr::ReadOnly, dims_t, 72, &[raw, iu]);
    let bytes = s.m.extract(e, bdims, 0);
    let n = s.m.bin(e, super::super::bitcode::Bin::Add, n, bytes);
    let nf = s.m.cast(e, super::super::bitcode::Cast::UiToFp, n, f32t);
    for (c, x) in [(0u8, acc), (1, nf), (2, u), (3, v)] {
        let a = [s.m.i32(0), s.m.i32(0), s.m.i8(c), x];
        s.op(e, "storeOutput.f32", Attr::NoUnwind, void, 5, &a);
    }
    let _ = i1t;
    s.m.terminate(e, Term::Ret);
    let (dxil, made) = super::with_spirv(|| s.finish());
    let w = super::spirv_of(&made, &dxil).unwrap_or_else(|e| panic!("{e}"));
    validated("texture reads", &w);

    // compute
    let mut s = Shader::new(false);
    s.threads = Some([8, 8, 1]);
    let e = s.entry;
    let (i32t, f32t, void, res) = (s.t.i32, s.t.f32, s.t.void, s.t.res_ret);
    let iu = s.m.undef(i32t);
    let (x, y) = {
        let (c0, c1) = (s.m.i32(0), s.m.i32(1));
        (s.op(e, "threadId.i32", Attr::ReadNone, i32t, 93, &[c0]), s.op(e, "threadId.i32", Attr::ReadNone, i32t, 93, &[c1]))
    };
    let (i5, i6, i7) = (s.m.i32(5), s.m.i32(6), s.m.i32(7));
    // RWTexture2D<float4> (UAV bit 0x1000), RWBuffer<uint4> (typed buffer 10, u32), RWTexture2D<uint> for atomics
    let rw = s.heap_handle(e, i5, false, true, (2 | 0x1000, 9 | 4 << 8));
    let tb = s.heap_handle(e, i6, false, false, (10 | 0x1000, 5 | 4 << 8));
    let at = s.heap_handle(e, i7, false, false, (2 | 0x1000, 5 | 1 << 8));
    let xf = s.m.cast(e, super::super::bitcode::Cast::UiToFp, x, f32t);
    let mask = s.m.i8(0xF);
    s.op(e, "textureStore.f32", Attr::NoUnwind, void, 67, &[rw, x, y, iu, xf, xf, xf, xf, mask]);
    let loaded = s.op(e, "bufferLoad.i32", Attr::ReadOnly, res, 68, &[tb, x, iu]);
    let l0 = s.m.extract(e, loaded, 0);
    let l0 = s.m.cast(e, super::super::bitcode::Cast::Bitcast, l0, i32t);
    s.op(e, "bufferStore.i32", Attr::NoUnwind, void, 69, &[tb, y, iu, l0, l0, l0, l0, mask]);
    let add = s.m.i32(0);
    let old = s.op(e, "atomicBinOp.i32", Attr::NoUnwind, i32t, 78, &[at, add, x, y, iu, l0]);
    s.op(e, "atomicCompareExchange.i32", Attr::NoUnwind, i32t, 79, &[at, y, x, iu, old, l0]);
    s.m.terminate(e, Term::Ret);
    let (dxil, made) = super::with_spirv(|| s.finish());
    let w = super::spirv_of(&made, &dxil).unwrap_or_else(|e| panic!("{e}"));
    validated("texture writes", &w);
    if let Some(text) = disassembly(&w) {
        assert!(text.contains("OpImageTexelPointer") && text.contains("R32ui") && text.contains("NonUniform"), "{text}");
    }
}

/// A whole console container as the title passes one to pipeline creation, built here: a DXBC
/// container whose `ACCC` part is an `FSPX` compute program (the form `native::fspx_program`
/// reads, laid out as its notes say), around the loop fixture's code with a constant count of 3
/// (FSPX programs have no root constants): each of 64 threads stores 3 x its id to the table's
/// raw UAV.
pub(super) fn fspx_container() -> Vec<u8> {
    let mut code = vec![sop1("s_mov_b32", 0, int(3))];
    code.extend(&{
        let p = looping_compute();
        p.code.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect::<Vec<u32>>()
    });
    let code: Vec<u8> = bytes_of(&code);
    // the pipeline registers: threads, flags (wave32), RSRC1 (one granule of 8 VGPRs), RSRC2
    let mut packet = vec![0u8; 0x1c];
    packet[0x0c..0x0e].copy_from_slice(&64u16.to_le_bytes());
    packet[0x0e..0x10].copy_from_slice(&1u16.to_le_bytes());
    packet[0x10..0x12].copy_from_slice(&1u16.to_le_bytes());
    packet[0x12..0x14].copy_from_slice(&(1u16 << 4).to_le_bytes());
    packet[0x18..0x1c].copy_from_slice(&(5u32 << 1).to_le_bytes());
    // the metadata: the header, one resource (a UAV through a table at user-data dword 4,
    // root slot 1), the end
    let mut meta = Vec::new();
    meta.extend(0x403u32.to_le_bytes());
    meta.extend(0u32.to_le_bytes());
    meta.extend((code.len() as u32 / 4).to_le_bytes());
    meta.extend(0u64.to_le_bytes());
    meta.extend([0x40, 4, 1, 0]);
    let mut uav = [0u8; 32];
    uav[0] = 0x41;
    uav[4] = 3; // UAV
    uav[5] = 3; // through a table
    uav[16] = 1; // a buffer view
    uav[20] = 4;
    uav[21] = 4;
    uav[22] = 1;
    meta.extend(uav);
    let mut end = [0u8; 32];
    end[0] = 0x43;
    meta.extend(end);
    let size = meta.len() as u32 - 0x14;
    meta[4..8].copy_from_slice(&size.to_le_bytes());
    let entries = [(0u32, &packet), (6, &code), (7, &meta)];
    let mut fspx = Vec::new();
    fspx.extend(b"FSPX");
    fspx.extend(1u32.to_le_bytes());
    fspx.extend((entries.len() as u32).to_le_bytes());
    fspx.extend(0u32.to_le_bytes());
    let mut at = 0x10 + 16 * entries.len();
    let mut blobs = Vec::new();
    for (kind, blob) in entries {
        fspx.extend(kind.to_le_bytes());
        fspx.extend((at as u32).to_le_bytes());
        fspx.extend((blob.len() as u32).to_le_bytes());
        fspx.extend(0u32.to_le_bytes());
        at += blob.len();
        blobs.extend_from_slice(blob);
    }
    fspx.extend(blobs);
    let total = fspx.len() as u32;
    fspx[12..16].copy_from_slice(&total.to_le_bytes());
    crate::dxbc::build(&[(FourCC::ACCC, &fspx)])
}

/// A container translated through the public entry point (`translate_spirv`, what `xlate one
/// --spirv` and `xlate build --spirv` call): the host shader as `translate` gives it, and
/// SPIR-V that validates.
#[test]
fn a_container_translates_to_spirv_through_the_public_entry() {
    let c = fspx_container();
    let (h, spirv) = super::translate_spirv(&c).unwrap();
    assert_eq!(h.stage, HwStage::Cs);
    assert_eq!(h.dxil, super::super::translate(&c).unwrap().dxil, "the DXIL is translate's");
    let w = spirv.unwrap();
    validated("the FSPX container", &w);
}

/// Writes [`fspx_container`] to `XLATE_WRITE_CONTAINER` (for trying `xlate one <container>
/// <stem> --spirv` on a container that is no game file).
#[test]
#[ignore]
fn write_the_fspx_container() {
    std::fs::write(std::env::var("XLATE_WRITE_CONTAINER").expect("XLATE_WRITE_CONTAINER"), fspx_container()).unwrap();
}


/// Runs `g` from its entry for at most `steps` blocks, each branch decided by `decide(block,
/// its visit)`: the blocks run with the values they define (a mix of the block, its visit and
/// the values it reads and its joins).
fn run_graph(g: &Input, steps: usize, decide: &dyn Fn(usize, usize) -> bool) -> Vec<(usize, u64)> {
    let mix = |b: usize, visit: usize, reads: &[u64]| -> u64 {
        let mut h = (b as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ visit as u64;
        for &r in reads {
            h = (h ^ r).wrapping_mul(0x100_0000_01B3).rotate_left(17);
        }
        h
    };
    let mut vals: std::collections::HashMap<u32, u64> = std::collections::HashMap::new();
    let mut visits = vec![0usize; g.succ.len()];
    let mut trace = Vec::new();
    let (mut b, mut from) = (0usize, usize::MAX);
    while trace.len() < steps {
        let joined: Vec<(u32, u64)> = g.phis[b].iter().map(|(i, inc)| (*i, inc.iter().find(|x| x.1 == from).map(|&(v, _)| match v {
            V::Inst(j) => vals[&j],
            _ => 0,
        }).expect("a join's value from its predecessor"))).collect();
        vals.extend(joined);
        let own: Vec<V> = g.phis[b].iter().map(|(i, _)| V::Inst(*i)).collect();
        let reads: Vec<u64> = g.uses[b]
            .iter()
            .chain(&own)
            .map(|v| match v {
                V::Inst(j) => vals[j],
                _ => 0,
            })
            .collect();
        let x = mix(b, visits[b], &reads);
        vals.insert(b as u32, x);
        trace.push((b, x));
        let next = match g.succ[b][..] {
            [] => break,
            [t] => t,
            [t, f] => if decide(b, visits[b]) { t } else { f },
            _ => unreachable!(),
        };
        visits[b] += 1;
        from = b;
        b = next;
    }
    trace
}

/// Runs the plan of `g` the same way (its added blocks and joins, the renamed reads, the tests
/// on selectors): the program's blocks it runs and their values. An undefined value read, or
/// tested, fails.
fn run_plan(g: &Input, p: &cfg::Plan, steps: usize, decide: &dyn Fn(usize, usize) -> bool) -> Vec<(usize, u64)> {
    use cfg::PVal;
    const UNDEF: u64 = u64::MAX;
    let mix = |b: usize, visit: usize, reads: &[u64]| -> u64 {
        let mut h = (b as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ visit as u64;
        for &r in reads {
            h = (h ^ r).wrapping_mul(0x100_0000_01B3).rotate_left(17);
        }
        h
    };
    let mut vals: std::collections::HashMap<u32, u64> = std::collections::HashMap::new();
    let mut synth: std::collections::HashMap<usize, u64> = std::collections::HashMap::new();
    let eval = |v: PVal, vals: &std::collections::HashMap<u32, u64>, synth: &std::collections::HashMap<usize, u64>| -> u64 {
        match v {
            PVal::Orig(V::Inst(j)) => vals.get(&j).copied().unwrap_or(UNDEF),
            PVal::Synth(s) => synth.get(&s).copied().unwrap_or(UNDEF),
            PVal::Const(c) => u64::from(c),
            _ => UNDEF,
        }
    };
    let mut visits = vec![0usize; g.succ.len()];
    let mut trace = Vec::new();
    let mut k = p.order[0];
    let mut from = usize::MAX;
    for _ in 0..steps * 64 {
        let n = &p.nodes[k];
        let joined: Vec<(PVal, u64)> = n.phis.iter().map(|phi| (phi.key, phi.incoming.iter().find(|x| x.1 == from).map_or(UNDEF, |&(v, _)| eval(v, &vals, &synth)))).collect();
        for (key, x) in joined {
            match key {
                PVal::Orig(V::Inst(j)) => {
                    vals.insert(j, x);
                }
                PVal::Synth(s) => {
                    synth.insert(s, x);
                }
                _ => unreachable!(),
            }
        }
        let mut cond = None;
        if let Some(b) = n.content {
            let own: Vec<V> = g.phis[b].iter().map(|(i, _)| V::Inst(*i)).collect();
            let reads: Vec<u64> = g.uses[b]
                .iter()
                .chain(&own)
                .map(|&v| {
                    let x = eval(p.rename.get(&(k, v)).copied().unwrap_or(PVal::Orig(v)), &vals, &synth);
                    assert_ne!(x, UNDEF, "block {b} (node {k}) reads {v:?} undefined");
                    x
                })
                .collect();
            let x = mix(b, visits[b], &reads);
            vals.insert(b as u32, x);
            trace.push((b, x));
            if trace.len() >= steps {
                break;
            }
            cond = Some(decide(b, visits[b]));
            visits[b] += 1;
        }
        if let Some((s, c)) = n.test {
            let x = eval(s, &vals, &synth);
            assert_ne!(x, UNDEF, "node {k} tests an undefined selector");
            cond = Some(x == u64::from(c));
        }
        let next = match n.succ[..] {
            [] => break,
            [t] => t,
            [t, f] => if cond.expect("a two-way branch with a condition") { t } else { f },
            _ => unreachable!(),
        };
        from = k;
        k = next;
    }
    trace
}

#[test]
fn random_reducible_graphs_compute_what_they_did() {
    // The plan runs the program's blocks in the same order with the same values, whatever the
    // branches decide (several deciders per graph).
    let mut r = Rng(0x0DDB_A11C_AFE5_EED5);
    let cases: usize = std::env::var("XLATE_CFG_CASES").ok().and_then(|c| c.parse().ok()).unwrap_or(1500);
    for case in 0..cases {
        let n = 3 + r.below(if case < 1000 { 12 } else { 40 });
        let g = random_graph(&mut r, n);
        let p = cfg::plan(&g).unwrap_or_else(|e| panic!("case {case}: {e}: {:?}", g.succ));
        for seed in 0..4u64 {
            let decide = move |b: usize, visit: usize| -> bool {
                let h = (b as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (visit as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ seed.wrapping_mul(0x94D0_49BB_1331_11EB);
                (h >> 29) % 3 != 0 || visit > 6
            };
            let want = run_graph(&g, 300, &decide);
            let got = run_plan(&g, &p, 300, &decide);
            assert_eq!(got, want, "case {case} seed {seed}: {:?}", g.succ);
        }
    }
}

#[test]
fn a_geometry_program_converts_and_validates() {
    // The rectangle stage (`emit::rect`): triangles in, a strip of six out, each input an array
    // over the three vertices, the position from `gl_in[]`.
    let (i, o) = full_screen_vertex_signatures();
    let (vs, _) = through_engine(&full_screen_vertex(), &i, &o);
    let (gs, made) = super::with_spirv(|| super::super::rect::rect_list_gs(&vs.dxil, None));
    let gs = gs.unwrap();
    let w = super::spirv_of(&made, &gs).unwrap_or_else(|e| panic!("{e}"));
    validated("geometry program", &w);
    if let Some(text) = disassembly(&w) {
        for want in ["OpEntryPoint Geometry", "Triangles", "OutputTriangleStrip", "OutputVertices 6", "OpEmitVertex", "OpEndPrimitive", "BuiltIn Position"] {
            assert!(text.contains(want), "{want}: {text}");
        }
    }
}

#[test]
fn clip_distances_are_one_array_in_semantic_order() {
    // SV_ClipDistance1 (two channels) and SV_ClipDistance0 (one): the array is 0's channel,
    // then 1's two.
    let sig = |kind, index, cols| element_with("SV_ClipDistance", index, kind, cols);
    let outs = [sig(6, 1, 2), sig(6, 0, 1), sig(7, 0, 3)];
    assert_eq!(super::body::distance_slot(&outs, 6, 0), (0, 3));
    assert_eq!(super::body::distance_slot(&outs, 6, 1), (1, 3));
    assert_eq!(super::body::distance_slot(&outs, 7, 0), (0, 3));
}

fn element_with(name: &str, index: u32, kind: u8, cols: u8) -> SigElement {
    SigElement { name: name.into(), index, kind, comp: 9, interp: 0, row: Some(index + 1), col: 0, cols, usage: (1 << cols) - 1, half: false }
}

#[test]
fn a_sample_with_a_level_clamp_and_a_64_bit_texture_atomic_convert_and_validate() {
    // pixel: sample and sampleBias with their clamp (MinLod)
    let mut s = Shader::new(true);
    s.outputs.push(element("SV_Target", 0, 16, 9, 0, 15));
    let mut tc = element("TEXCOORD", 0, 0, 9, 0, 3);
    tc.interp = 2;
    s.inputs.push(tc);
    s.samplers = 1;
    let e = s.entry;
    let (i32t, f32t, void, res) = (s.t.i32, s.t.f32, s.t.void, s.t.res_ret);
    let (iu, fu) = (s.m.undef(i32t), s.m.undef(f32t));
    let load = |s: &mut Shader, col: u8| {
        let a = [s.m.i32(0), s.m.i32(0), s.m.i8(col), s.m.undef(s.t.i32)];
        s.op(e, "loadInput.f32", Attr::ReadNone, s.t.f32, 4, &a)
    };
    let (u, v) = (load(&mut s, 0), load(&mut s, 1));
    let idx = s.m.i32(3);
    let tex = s.heap_handle(e, idx, false, false, (2, 9 | 4 << 8));
    let smp = s.sampler_handle(e, 0);
    let (clamp, bias) = (s.m.f32(2f32.to_bits()), s.m.f32(0.5f32.to_bits()));
    let r0 = s.op(e, "sample.f32", Attr::ReadOnly, res, 60, &[tex, smp, u, v, fu, fu, iu, iu, iu, clamp]);
    let r1 = s.op(e, "sampleBias.f32", Attr::ReadOnly, res, 61, &[tex, smp, u, v, fu, fu, iu, iu, iu, bias, clamp]);
    let (x0, x1) = (s.m.extract(e, r0, 0), s.m.extract(e, r1, 0));
    let x = s.m.bin(e, super::super::bitcode::Bin::Add, x0, x1);
    for c in 0..4u8 {
        let a = [s.m.i32(0), s.m.i32(0), s.m.i8(c), x];
        s.op(e, "storeOutput.f32", Attr::NoUnwind, void, 5, &a);
    }
    s.m.terminate(e, Term::Ret);
    let (dxil, made) = super::with_spirv(|| s.finish());
    let w = super::spirv_of(&made, &dxil).unwrap_or_else(|e| panic!("{e}"));
    validated("level clamp", &w);
    if let Some(text) = disassembly(&w) {
        assert!(text.contains("MinLod"), "{text}");
    }

    // compute: InterlockedMax on an RWTexture2D<uint64_t> (component type u64, 7)
    let mut s = Shader::new(false);
    s.threads = Some([8, 8, 1]);
    let e = s.entry;
    let i32t = s.t.i32;
    let i64t = s.m.int(64);
    let iu = s.m.undef(i32t);
    let (c0, c1) = (s.m.i32(0), s.m.i32(1));
    let x = s.op(e, "threadId.i32", Attr::ReadNone, i32t, 93, &[c0]);
    let y = s.op(e, "threadId.i32", Attr::ReadNone, i32t, 93, &[c1]);
    let i7 = s.m.i32(7);
    let at = s.heap_handle(e, i7, false, true, (2 | 0x1000, 7 | 1 << 8));
    let wide = s.m.cast(e, super::super::bitcode::Cast::ZExt, x, i64t);
    let umax = s.m.i32(7);
    s.op(e, "atomicBinOp.i64", Attr::NoUnwind, i64t, 78, &[at, umax, x, y, iu, wide]);
    s.m.terminate(e, Term::Ret);
    let (dxil, made) = super::with_spirv(|| s.finish());
    let w = super::spirv_of(&made, &dxil).unwrap_or_else(|e| panic!("{e}"));
    validated("64-bit texture atomic", &w);
    if let Some(text) = disassembly(&w) {
        assert!(text.contains("Int64ImageEXT") && text.contains("R64ui") && text.contains("OpAtomicUMax") && text.contains("OpTypeInt 64 0"), "{text}");
        assert!(text.contains(&format!("Binding {}", super::binding::image_atomic64(super::binding::SHAPE_2D))), "{text}");
        // NonUniform on each id once.
        let lines: Vec<&str> = text.lines().filter(|l| l.contains("NonUniform")).collect();
        let mut seen = std::collections::HashSet::new();
        assert!(lines.iter().all(|l| seen.insert(*l)), "a decoration twice: {lines:?}");
    }
}

/// A console compute program of one wave of 32 that keeps values in the lanes of v1 (`lane_mirror`):
/// every lane sets v1 = its id + 40, then lane 4 alone (`v_cmpx`) writes 37 into lane 6 of v1,
/// reads lane 6 and lane 9 back and stores them at dwords 4 and 36 of the table's UAV. The
/// console gives 37 and 49 whatever EXEC holds (RDNA ISA guide 12.12).
pub(super) fn lane_array_compute(wave64: bool) -> NativeProgram {
    let writelane = |n: u32, x: u32, lane: u32| [0xD761_0000 | n, (128 + lane) << 9 | x];
    let readlane = |x: u32, n: u32, lane: u32| [0xD760_0000 | x, (128 + lane) << 9 | (256 + n)];
    let mut words = vec![sop1("s_mov_b32", 5, int(0))];
    // s_load_dwordx4 s[12:15], s[4:5], 0x0 (the UAV's descriptor from the table in s4)
    words.extend([0xF408_0302, 0xFA00_0000]);
    words.extend([
        vop2("v_lshlrev_b32", 2, int(2), 0),   // v2 = thread id * 4
        vop2("v_add_nc_u32", 1, int(40), 0),   // v1 = thread id + 40
        vopc("v_cmpx_eq_u32", int(4), 0),      // EXEC = lane 4
        sopp("s_cbranch_execz", 13),
        sop1("s_mov_b32", 1, int(37)),         // s1 = 37
    ]);
    words.extend(writelane(1, 1, 6)); // v_writelane_b32 v1, s1, 6
    words.extend(readlane(2, 1, 6)); // v_readlane_b32 s2, v1, 6
    words.extend(readlane(3, 1, 9)); // v_readlane_b32 s3, v1, 9
    words.extend([
        vop1("v_mov_b32", 3, 2), // v3 = s2
        vop1("v_mov_b32", 4, 3), // v4 = s3
        // buffer_store_dword v3, v2, s[12:15], 0 offen
        0x38 << 26 | 0x1C << 18 | 1 << 12,
        0x80 << 24 | (12 >> 2) << 16 | 3 << 8 | 2,
        // buffer_store_dword v4, v2, s[12:15], 0 offen offset:128
        0x38 << 26 | 0x1C << 18 | 1 << 12 | 128,
        0x80 << 24 | (12 >> 2) << 16 | 4 << 8 | 2,
        endpgm(),
    ]);
    NativeProgram {
        stage: HwStage::Cs,
        wave64,
        vgprs: 8,
        layout: vec![
            crate::RootParam { root: crate::RootType::Constants, table_offset_dwords: 0, sgprs: 1, base_register: 0, user_data: 0, slot: 0 },
            crate::RootParam { root: crate::RootType::Table, table_offset_dwords: 0, sgprs: 1, base_register: 0, user_data: 4, slot: 1 },
        ],
        used: vec![crate::UsedResource { kind: crate::ResourceType::Uav, root: crate::RootType::Table, table_offset_dwords: 0, lower_bound: 0, stride: 4, dwords: 4, user_data: 4, slot: 1 }],
        io: StageIo::Cs(ComputeIo { rsrc2: 5 << 1, threads: [if wave64 { 64 } else { 32 }, 1, 1] }),
        code: bytes_of(&words),
    }
}

/// A lane array (`lane_mirror`): v1, read and written by lane number where only lane 4 runs, is
/// kept in LDS past the program's own (one row of 32 dwords for the one wave), no lane read of it
/// is a shuffle any more, and the module validates.
#[test]
fn a_lane_array_read_where_not_every_lane_runs_is_kept_in_lds() {
    let _ = super::super::take_lane_census();
    let (_, spirv) = through_engine(&lane_array_compute(false), &[], &[]);
    let census = super::super::take_lane_census().expect("the lowering's census");
    assert_eq!((census.stage.as_str(), census.regs.as_slice(), census.refused), ("Cs", &[1u8][..], None));
    let w = spirv.unwrap_or_else(|e| panic!("{e}"));
    validated("lane array program", &w);
    if let Some(text) = disassembly(&w) {
        assert!(text.contains("OpName") && text.contains("\"lds\"") && text.contains("OpMemoryBarrier"), "the lane array's LDS and its fence: {text}");
        assert!(!text.contains("OpGroupNonUniformShuffle "), "a lane read left as a shuffle: {text}");
    }
}

/// A program with no lane read where not every lane runs gets no lane array: the census says
/// none and its LDS is not grown.
#[test]
fn a_program_without_lane_reads_gets_no_lane_array() {
    let _ = super::super::take_lane_census();
    let (_, spirv) = through_engine(&looping_compute(), &[], &[]);
    let census = super::super::take_lane_census().expect("the lowering's census");
    assert!(census.regs.is_empty() && census.refused.is_none(), "{census:?}");
    let w = spirv.unwrap_or_else(|e| panic!("{e}"));
    if let Some(text) = disassembly(&w) {
        assert!(!text.contains("Workgroup"), "LDS in a program that has none: {text}");
    }
}

/// A lane array in a program that also indexes VGPRs through M0 (`v_movrels_b32`), whose writes
/// the copy cannot follow: refused by name in the census, the translation what it was (a lane
/// read of v1 still a shuffle).
#[test]
fn a_lane_array_with_vgprs_indexed_through_m0_is_refused_by_name() {
    let mut native = lane_array_compute(false);
    let mut words: Vec<u32> = native.code.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    // s_mov_b32 m0, 0; v_movrels_b32 v5, v0 (before the rest)
    words.splice(0..0, [sop1("s_mov_b32", 124, int(0)), vop1("v_movrels_b32", 5, vr(0))]);
    native.code = bytes_of(&words);
    let _ = super::super::take_lane_census();
    let (_, spirv) = through_engine(&native, &[], &[]);
    let census = super::super::take_lane_census().expect("the lowering's census");
    assert_eq!((census.regs.as_slice(), census.refused), (&[1u8][..], Some("a lane array with VGPRs indexed through M0")), "{census:?}");
    let w = spirv.unwrap_or_else(|e| panic!("{e}"));
    validated("lane array program with M0 indexing", &w);
    if let Some(text) = disassembly(&w) {
        assert!(text.contains("OpGroupNonUniformShuffle "), "{text}");
    }
}
