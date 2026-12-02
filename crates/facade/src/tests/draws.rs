//! Pipelines, draws and dispatches through the bindings' own names, on the process's card:
//! hand-written SPIR-V programs in the translator's binding contract (`crate::spirv`), drawn
//! and dispatched through Direct3D's calls, their results read back to the byte.

use super::graphics::{heap_of, slot, texture, texture_of, transition, Rig};
use super::*;
use crate::spirv::words::Asm;
use crate::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
use std::mem::ManuallyDrop;

// SPIR-V's numbers used below.
const CAPABILITY: u32 = 17;
const MEMORY_MODEL: u32 = 14;
const ENTRY_POINT: u32 = 15;
const EXECUTION_MODE: u32 = 16;
const NAME: u32 = 5;
const DECORATE: u32 = 71;
const MEMBER_DECORATE: u32 = 72;
const TYPE_VOID: u32 = 19;
const TYPE_INT: u32 = 21;
const TYPE_FLOAT: u32 = 22;
const TYPE_VECTOR: u32 = 23;
const TYPE_IMAGE: u32 = 25;
const TYPE_SAMPLER: u32 = 26;
const TYPE_SAMPLED_IMAGE: u32 = 27;
const TYPE_ARRAY: u32 = 28;
const TYPE_RUNTIME_ARRAY: u32 = 29;
const TYPE_STRUCT: u32 = 30;
const TYPE_POINTER: u32 = 32;
const TYPE_FUNCTION: u32 = 33;
const CONSTANT: u32 = 43;
const CONSTANT_COMPOSITE: u32 = 44;
const FUNCTION: u32 = 54;
const FUNCTION_END: u32 = 56;
const VARIABLE: u32 = 59;
const LOAD: u32 = 61;
const STORE: u32 = 62;
const ACCESS_CHAIN: u32 = 65;
const COMPOSITE_CONSTRUCT: u32 = 80;
const COMPOSITE_EXTRACT: u32 = 81;
const SAMPLED_IMAGE: u32 = 86;
const IMAGE_SAMPLE_EXPLICIT_LOD: u32 = 88;
const CONVERT_F_TO_U: u32 = 109;
const BITCAST: u32 = 124;
const IADD: u32 = 128;
const FMUL: u32 = 133;
const LABEL: u32 = 248;
const RETURN: u32 = 253;
// Decorations, storage classes.
const BLOCK: u32 = 2;
const ARRAY_STRIDE: u32 = 6;
const BUILTIN: u32 = 11;
const NON_WRITABLE: u32 = 24;
const LOCATION: u32 = 30;
const BINDING: u32 = 33;
const SET: u32 = 34;
const OFFSET: u32 = 35;
const INPUT: u32 = 1;
const UNIFORM: u32 = 2;
const OUTPUT: u32 = 3;
const UNIFORM_CONSTANT: u32 = 0;
const STORAGE_BUFFER: u32 = 12;

/// The vertex program: `in.POSITION0` (location 0) as the position, `in.COLOR0` (location 1)
/// written to `out.COLOR0` at location 5.
fn vertex_program() -> Vec<u8> {
    let mut a = Asm::new();
    let (main, pos, col, out_col, gl_pos) = (a.id(), a.id(), a.id(), a.id(), a.id());
    let (void, fn_t, float, v3, v4, p_in3, p_in4, p_out4, one) = (a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id());
    a.op(CAPABILITY, &[1]);
    a.op(MEMORY_MODEL, &[0, 1]);
    a.op_str(ENTRY_POINT, &[0, main], "main", &[pos, col, out_col, gl_pos]);
    a.op_str(NAME, &[pos], "in.POSITION0", &[]);
    a.op_str(NAME, &[col], "in.COLOR0", &[]);
    a.op_str(NAME, &[out_col], "out.COLOR0", &[]);
    a.op(DECORATE, &[pos, LOCATION, 0]);
    a.op(DECORATE, &[col, LOCATION, 1]);
    a.op(DECORATE, &[out_col, LOCATION, 5]);
    a.op(DECORATE, &[gl_pos, BUILTIN, 0]);
    a.op(TYPE_VOID, &[void]);
    a.op(TYPE_FUNCTION, &[fn_t, void]);
    a.op(TYPE_FLOAT, &[float, 32]);
    a.op(TYPE_VECTOR, &[v3, float, 3]);
    a.op(TYPE_VECTOR, &[v4, float, 4]);
    a.op(TYPE_POINTER, &[p_in3, INPUT, v3]);
    a.op(TYPE_POINTER, &[p_in4, INPUT, v4]);
    a.op(TYPE_POINTER, &[p_out4, OUTPUT, v4]);
    a.op(CONSTANT, &[float, one, 1.0f32.to_bits()]);
    a.op(VARIABLE, &[p_in3, pos, INPUT]);
    a.op(VARIABLE, &[p_in4, col, INPUT]);
    a.op(VARIABLE, &[p_out4, out_col, OUTPUT]);
    a.op(VARIABLE, &[p_out4, gl_pos, OUTPUT]);
    a.op(FUNCTION, &[void, main, 0, fn_t]);
    let l = a.id();
    a.op(LABEL, &[l]);
    let (p, x, y, z, v, c) = (a.id(), a.id(), a.id(), a.id(), a.id(), a.id());
    a.op(LOAD, &[v3, p, pos]);
    a.op(COMPOSITE_EXTRACT, &[float, x, p, 0]);
    a.op(COMPOSITE_EXTRACT, &[float, y, p, 1]);
    a.op(COMPOSITE_EXTRACT, &[float, z, p, 2]);
    a.op(COMPOSITE_CONSTRUCT, &[v4, v, x, y, z, one]);
    a.op(STORE, &[gl_pos, v]);
    a.op(LOAD, &[v4, c, col]);
    a.op(STORE, &[out_col, c]);
    a.op(RETURN, &[]);
    a.op(FUNCTION_END, &[]);
    a.bytes()
}

/// The pixel program: `in.COLOR0` at location 2 (the vertex program writes it at 5: the
/// pipeline must link them by semantic), its alpha replaced by user data dword 0 (set 0
/// binding 0, read as a float).
fn pixel_program() -> Vec<u8> {
    let mut a = Asm::new();
    let (main, in_col, out, ubo) = (a.id(), a.id(), a.id(), a.id());
    let (void, fn_t, float, uint, v4f, v4u, c0, c1, arr, ubo_t, p_ubo, p_u4, p_in, p_out) = (a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id());
    a.op(CAPABILITY, &[1]);
    a.op(MEMORY_MODEL, &[0, 1]);
    a.op_str(ENTRY_POINT, &[4, main], "main", &[in_col, out, ubo]);
    a.op(EXECUTION_MODE, &[main, 7]);
    a.op_str(NAME, &[in_col], "in.COLOR0", &[]);
    a.op_str(NAME, &[out], "out.SV_Target0", &[]);
    a.op(DECORATE, &[in_col, LOCATION, 2]);
    a.op(DECORATE, &[out, LOCATION, 0]);
    a.op(DECORATE, &[arr, ARRAY_STRIDE, 16]);
    a.op(DECORATE, &[ubo_t, BLOCK]);
    a.op(MEMBER_DECORATE, &[ubo_t, 0, OFFSET, 0]);
    a.op(DECORATE, &[ubo, SET, 0]);
    a.op(DECORATE, &[ubo, BINDING, 0]);
    a.op(TYPE_VOID, &[void]);
    a.op(TYPE_FUNCTION, &[fn_t, void]);
    a.op(TYPE_FLOAT, &[float, 32]);
    a.op(TYPE_INT, &[uint, 32, 0]);
    a.op(TYPE_VECTOR, &[v4f, float, 4]);
    a.op(TYPE_VECTOR, &[v4u, uint, 4]);
    a.op(CONSTANT, &[uint, c0, 0]);
    a.op(CONSTANT, &[uint, c1, 1]);
    a.op(TYPE_ARRAY, &[arr, v4u, c1]);
    a.op(TYPE_STRUCT, &[ubo_t, arr]);
    a.op(TYPE_POINTER, &[p_ubo, UNIFORM, ubo_t]);
    a.op(TYPE_POINTER, &[p_u4, UNIFORM, v4u]);
    a.op(TYPE_POINTER, &[p_in, INPUT, v4f]);
    a.op(TYPE_POINTER, &[p_out, OUTPUT, v4f]);
    a.op(VARIABLE, &[p_in, in_col, INPUT]);
    a.op(VARIABLE, &[p_out, out, OUTPUT]);
    a.op(VARIABLE, &[p_ubo, ubo, UNIFORM]);
    a.op(FUNCTION, &[void, main, 0, fn_t]);
    let l = a.id();
    a.op(LABEL, &[l]);
    let (c, r, row, x, xf, cr, cg, cb, o) = (a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id());
    a.op(LOAD, &[v4f, c, in_col]);
    a.op(ACCESS_CHAIN, &[p_u4, r, ubo, c0, c0]);
    a.op(LOAD, &[v4u, row, r]);
    a.op(COMPOSITE_EXTRACT, &[uint, x, row, 0]);
    a.op(BITCAST, &[float, xf, x]);
    a.op(COMPOSITE_EXTRACT, &[float, cr, c, 0]);
    a.op(COMPOSITE_EXTRACT, &[float, cg, c, 1]);
    a.op(COMPOSITE_EXTRACT, &[float, cb, c, 2]);
    a.op(COMPOSITE_CONSTRUCT, &[v4f, o, cr, cg, cb, xf]);
    a.op(STORE, &[out, o]);
    a.op(RETURN, &[]);
    a.op(FUNCTION_END, &[]);
    a.bytes()
}

/// The compute program, one thread: from the root SRV (set 1 binding 3) three numbers: a
/// view heap slot `k`, another `t`, a sampler heap slot `s`. It writes to the root UAV (set 1
/// binding 4): word 0, the first word of the raw buffer at heap slot `k` (set 2 binding 96)
/// plus user data dword 0 (set 0 binding 0); word 1, the red channel (0 to 255) of the
/// texture at heap slot `t` (set 2 binding 2: a float 2D picture) sampled with the sampler at
/// slot `s` (set 3) at its middle.
fn compute_program() -> Vec<u8> {
    compute_program_reading(false)
}

/// `compute_program`, the texture read by a fetch of texel (0, 0) of level 0 (`fetch`: HLSL's
/// Load, SPIR-V's OpImageFetch) in place of its sample.
fn compute_program_reading(fetch: bool) -> Vec<u8> {
    let mut a = Asm::new();
    let (main, srv, uav, heap, ubo, tex, smp) = (a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id());
    let (void, fn_t, uint, float, v2f, v4f, v4u, c0, c1, c2) = (a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id());
    let (rt_u, sb, sb_ro, p_sb, p_sb_ro, rt_sb, p_rt_sb, arr, ubo_t, p_ubo, p_u4, p_su) = (a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id());
    let (img, rt_img, p_rt_img, p_img, smp_t, rt_smp, p_rt_smp, p_smp, si_t, half, uv, f0, f255) = (a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id());
    for cap in [1, 5302, 29, 30] {
        a.op(CAPABILITY, &[cap]);
    }
    a.op(MEMORY_MODEL, &[0, 1]);
    a.op_str(ENTRY_POINT, &[5, main], "main", &[srv, uav, heap, ubo, tex, smp]);
    a.op(EXECUTION_MODE, &[main, 17, 1, 1, 1]);
    a.op(DECORATE, &[rt_u, ARRAY_STRIDE, 4]);
    a.op(DECORATE, &[sb, BLOCK]);
    a.op(MEMBER_DECORATE, &[sb, 0, OFFSET, 0]);
    a.op(DECORATE, &[sb_ro, BLOCK]);
    a.op(MEMBER_DECORATE, &[sb_ro, 0, OFFSET, 0]);
    a.op(MEMBER_DECORATE, &[sb_ro, 0, NON_WRITABLE]);
    a.op(DECORATE, &[arr, ARRAY_STRIDE, 16]);
    a.op(DECORATE, &[ubo_t, BLOCK]);
    a.op(MEMBER_DECORATE, &[ubo_t, 0, OFFSET, 0]);
    for (v, s, b) in [(srv, 1, 3), (uav, 1, 4), (heap, 2, 96), (ubo, 0, 0), (tex, 2, 2), (smp, 3, 0)] {
        a.op(DECORATE, &[v, SET, s]);
        a.op(DECORATE, &[v, BINDING, b]);
    }
    a.op(TYPE_VOID, &[void]);
    a.op(TYPE_FUNCTION, &[fn_t, void]);
    a.op(TYPE_INT, &[uint, 32, 0]);
    a.op(TYPE_FLOAT, &[float, 32]);
    a.op(TYPE_VECTOR, &[v2f, float, 2]);
    a.op(TYPE_VECTOR, &[v4f, float, 4]);
    a.op(TYPE_VECTOR, &[v4u, uint, 4]);
    a.op(CONSTANT, &[uint, c0, 0]);
    a.op(CONSTANT, &[uint, c1, 1]);
    a.op(CONSTANT, &[uint, c2, 2]);
    a.op(CONSTANT, &[float, half, 0.5f32.to_bits()]);
    a.op(CONSTANT, &[float, f0, 0]);
    a.op(CONSTANT, &[float, f255, 255.0f32.to_bits()]);
    a.op(CONSTANT_COMPOSITE, &[v2f, uv, half, half]);
    // (For a fetch: an integer texel coordinate.)
    let (int, v2i, i0, xy) = (a.id(), a.id(), a.id(), a.id());
    if fetch {
        a.op(TYPE_INT, &[int, 32, 1]);
        a.op(TYPE_VECTOR, &[v2i, int, 2]);
        a.op(CONSTANT, &[int, i0, 0]);
        a.op(CONSTANT_COMPOSITE, &[v2i, xy, i0, i0]);
    }
    a.op(TYPE_RUNTIME_ARRAY, &[rt_u, uint]);
    a.op(TYPE_STRUCT, &[sb, rt_u]);
    a.op(TYPE_STRUCT, &[sb_ro, rt_u]);
    a.op(TYPE_POINTER, &[p_sb, STORAGE_BUFFER, sb]);
    a.op(TYPE_POINTER, &[p_sb_ro, STORAGE_BUFFER, sb_ro]);
    a.op(TYPE_RUNTIME_ARRAY, &[rt_sb, sb_ro]);
    a.op(TYPE_POINTER, &[p_rt_sb, STORAGE_BUFFER, rt_sb]);
    a.op(TYPE_ARRAY, &[arr, v4u, c1]);
    a.op(TYPE_STRUCT, &[ubo_t, arr]);
    a.op(TYPE_POINTER, &[p_ubo, UNIFORM, ubo_t]);
    a.op(TYPE_POINTER, &[p_u4, UNIFORM, v4u]);
    a.op(TYPE_POINTER, &[p_su, STORAGE_BUFFER, uint]);
    a.op(TYPE_IMAGE, &[img, float, 1, 0, 0, 0, 1, 0]);
    a.op(TYPE_RUNTIME_ARRAY, &[rt_img, img]);
    a.op(TYPE_POINTER, &[p_rt_img, UNIFORM_CONSTANT, rt_img]);
    a.op(TYPE_POINTER, &[p_img, UNIFORM_CONSTANT, img]);
    a.op(TYPE_SAMPLER, &[smp_t]);
    a.op(TYPE_RUNTIME_ARRAY, &[rt_smp, smp_t]);
    a.op(TYPE_POINTER, &[p_rt_smp, UNIFORM_CONSTANT, rt_smp]);
    a.op(TYPE_POINTER, &[p_smp, UNIFORM_CONSTANT, smp_t]);
    a.op(TYPE_SAMPLED_IMAGE, &[si_t, img]);
    a.op(VARIABLE, &[p_sb_ro, srv, STORAGE_BUFFER]);
    a.op(VARIABLE, &[p_sb, uav, STORAGE_BUFFER]);
    a.op(VARIABLE, &[p_rt_sb, heap, STORAGE_BUFFER]);
    a.op(VARIABLE, &[p_ubo, ubo, UNIFORM]);
    a.op(VARIABLE, &[p_rt_img, tex, UNIFORM_CONSTANT]);
    a.op(VARIABLE, &[p_rt_smp, smp, UNIFORM_CONSTANT]);
    a.op(FUNCTION, &[void, main, 0, fn_t]);
    let l = a.id();
    a.op(LABEL, &[l]);
    // Word `i` of the root SRV.
    let word = |a: &mut Asm, i: u32| {
        let (p, v) = (a.id(), a.id());
        a.op(ACCESS_CHAIN, &[p_su, p, srv, c0, i]);
        a.op(LOAD, &[uint, v, p]);
        v
    };
    let k = word(&mut a, c0);
    let t = word(&mut a, c1);
    let s = word(&mut a, c2);
    let (hp, hv, up, row, u0, sum, out0) = (a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id());
    a.op(ACCESS_CHAIN, &[p_su, hp, heap, k, c0, c0]);
    a.op(LOAD, &[uint, hv, hp]);
    a.op(ACCESS_CHAIN, &[p_u4, up, ubo, c0, c0]);
    a.op(LOAD, &[v4u, row, up]);
    a.op(COMPOSITE_EXTRACT, &[uint, u0, row, 0]);
    a.op(IADD, &[uint, sum, hv, u0]);
    a.op(ACCESS_CHAIN, &[p_su, out0, uav, c0, c0]);
    a.op(STORE, &[out0, sum]);
    let (ip, iv, sp, sv, sampled, colour, red, red255, redu, out1) = (a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id());
    a.op(ACCESS_CHAIN, &[p_img, ip, tex, t]);
    a.op(LOAD, &[img, iv, ip]);
    a.op(ACCESS_CHAIN, &[p_smp, sp, smp, s]);
    a.op(LOAD, &[smp_t, sv, sp]);
    a.op(SAMPLED_IMAGE, &[si_t, sampled, iv, sv]);
    if fetch {
        // OpImageFetch: the image itself (not sampled), Lod 0.
        a.op(95, &[v4f, colour, iv, xy, 2, i0]);
        let _ = sampled;
    } else {
        a.op(IMAGE_SAMPLE_EXPLICIT_LOD, &[v4f, colour, sampled, uv, 2, f0]);
    }
    a.op(COMPOSITE_EXTRACT, &[float, red, colour, 0]);
    a.op(FMUL, &[float, red255, red, f255]);
    a.op(CONVERT_F_TO_U, &[uint, redu, red255]);
    a.op(ACCESS_CHAIN, &[p_su, out1, uav, c0, c1]);
    a.op(STORE, &[out1, redu]);
    a.op(RETURN, &[]);
    a.op(FUNCTION_END, &[]);
    a.bytes()
}

/// A root signature from its parameters and flags.
unsafe fn root(dev: &ID3D12Device, params: &[D3D12_ROOT_PARAMETER1], statics: &[D3D12_STATIC_SAMPLER_DESC]) -> ID3D12RootSignature {
    let desc = D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
        Version: D3D_ROOT_SIGNATURE_VERSION_1_1,
        Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 {
            Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 {
                NumParameters: params.len() as u32,
                pParameters: params.as_ptr(),
                NumStaticSamplers: statics.len() as u32,
                pStaticSamplers: statics.as_ptr(),
                Flags: D3D12_ROOT_SIGNATURE_FLAGS(D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT.0 | D3D12_ROOT_SIGNATURE_FLAG_CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED.0 | D3D12_ROOT_SIGNATURE_FLAG_SAMPLER_HEAP_DIRECTLY_INDEXED.0),
            },
        },
    };
    let mut blob = None;
    unsafe { D3D12SerializeVersionedRootSignature(&desc, &mut blob, None) }.unwrap();
    let blob = blob.unwrap();
    unsafe { dev.CreateRootSignature(0, std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize())) }.unwrap()
}

fn constants(register: u32, count: u32) -> D3D12_ROOT_PARAMETER1 {
    D3D12_ROOT_PARAMETER1 { ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS, Anonymous: D3D12_ROOT_PARAMETER1_0 { Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: register, RegisterSpace: 0, Num32BitValues: count } }, ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL }
}

fn root_view(ty: D3D12_ROOT_PARAMETER_TYPE, register: u32) -> D3D12_ROOT_PARAMETER1 {
    D3D12_ROOT_PARAMETER1 { ParameterType: ty, Anonymous: D3D12_ROOT_PARAMETER1_0 { Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: register, RegisterSpace: 1, Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE } }, ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL }
}

/// A buffer in an upload heap holding `words`.
unsafe fn uploaded(dev: &ID3D12Device, words: &[u32]) -> ID3D12Resource {
    unsafe {
        let b = committed(dev, D3D12_HEAP_TYPE_UPLOAD, (words.len() * 4).max(256) as u64);
        let mut p = std::ptr::null_mut();
        b.Map(0, None, Some(&mut p)).unwrap();
        std::ptr::copy_nonoverlapping(words.as_ptr(), p as *mut u32, words.len());
        b
    }
}

/// A shader-visible descriptor heap of `slots` and its first handle.
unsafe fn visible(dev: &ID3D12Device, ty: D3D12_DESCRIPTOR_HEAP_TYPE, slots: u32) -> (ID3D12DescriptorHeap, D3D12_CPU_DESCRIPTOR_HANDLE) {
    let heap: ID3D12DescriptorHeap = unsafe { dev.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: ty, NumDescriptors: slots, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE, NodeMask: 0 }) }.unwrap();
    let start = unsafe { heap.GetCPUDescriptorHandleForHeapStart() };
    (heap, start)
}

/// A pipeline-state stream as Direct3D's helpers lay one out: each subobject's type, then its
/// value on its own line, each subobject on the pointer's line.
struct Stream(Vec<u8>);
impl Stream {
    fn put<T: Copy>(&mut self, ty: u32, value: &T) {
        let align = std::mem::align_of::<T>().max(4);
        let start = self.0.len().next_multiple_of(8);
        self.0.resize(start, 0);
        self.0.extend_from_slice(&ty.to_le_bytes());
        let at = (start + 4).next_multiple_of(align);
        self.0.resize(at, 0);
        self.0.extend_from_slice(unsafe { std::slice::from_raw_parts(value as *const T as *const u8, size_of::<T>()) });
    }
}

const RGBA8: i32 = 28;

/// A triangle over the top-left half of an 8 by 8 target, drawn through a pipeline made from a
/// stream: its colour comes from the vertex buffer through the vertex program to the pixel
/// program (whose input is at another location: linked by semantic), its alpha from a root
/// constant. Read back: the pixels inside are the colour, those outside the clear; the
/// triangle is where Direct3D puts it (y up in clip space), and wound as Direct3D winds it
/// (it is not culled).
#[test]
fn a_triangle_is_drawn_through_a_stream_pipeline_and_read_back() {
    unsafe { triangle(false) }
}

/// The same triangle drawn by ExecuteIndirect: a signature of one draw, its arguments and
/// their count read by the card from buffers (vkCmdDrawIndirectCount).
#[test]
fn an_indirect_draw_reads_its_arguments_and_count_from_buffers() {
    unsafe { triangle(true) }
}

/// A command signature of one argument of type `ty` and stride `stride`.
unsafe fn signature(dev: &ID3D12Device, ty: i32, stride: u32) -> ID3D12CommandSignature {
    let arg = D3D12_INDIRECT_ARGUMENT_DESC { Type: D3D12_INDIRECT_ARGUMENT_TYPE(ty), ..Default::default() };
    let mut s: Option<ID3D12CommandSignature> = None;
    unsafe { dev.CreateCommandSignature(&D3D12_COMMAND_SIGNATURE_DESC { ByteStride: stride, NumArgumentDescs: 1, pArgumentDescs: &arg, NodeMask: 0 }, None, &mut s) }.unwrap();
    s.unwrap()
}

/// An A8_UNORM target (the game's interface draws its masks into one): the pixel program's
/// alpha is what lands in its one channel, not its red, and a clear sets it to the colour's
/// alpha. The triangle of the test above, its red 1 and alpha 0.5 from a root constant: the
/// texels inside read 128, those outside the cleared 0.2 (51).
#[test]
fn an_alpha_target_takes_the_programs_alpha_and_the_clears_alpha() {
    unsafe { alpha_target() }
}

const A8: i32 = 65;

unsafe fn alpha_target() {
    unsafe {
        let dev = device();
        let mut rig = Rig::new(&dev);
        let root = root(&dev, &[constants(0, 4)], &[]);
        let (vs, ps) = (vertex_program(), pixel_program());
        let names = [c"POSITION".as_ptr() as *const u8, c"COLOR".as_ptr() as *const u8];
        let elements = [
            D3D12_INPUT_ELEMENT_DESC { SemanticName: PCSTR(names[0]), SemanticIndex: 0, Format: DXGI_FORMAT(6), InputSlot: 0, AlignedByteOffset: 0, InputSlotClass: D3D12_INPUT_CLASSIFICATION(0), InstanceDataStepRate: 0 },
            D3D12_INPUT_ELEMENT_DESC { SemanticName: PCSTR(names[1]), SemanticIndex: 0, Format: DXGI_FORMAT(2), InputSlot: 0, AlignedByteOffset: u32::MAX, InputSlotClass: D3D12_INPUT_CLASSIFICATION(0), InstanceDataStepRate: 0 },
        ];
        let mut s = Stream(Vec::new());
        s.put(0, &root.as_raw());
        s.put(1, &D3D12_SHADER_BYTECODE { pShaderBytecode: vs.as_ptr() as _, BytecodeLength: vs.len() });
        s.put(2, &D3D12_SHADER_BYTECODE { pShaderBytecode: ps.as_ptr() as _, BytecodeLength: ps.len() });
        let mut blend = D3D12_BLEND_DESC::default();
        blend.RenderTarget[0].RenderTargetWriteMask = 0xf;
        s.put(8, &blend);
        s.put(9, &u32::MAX);
        s.put(10, &D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE(3), CullMode: D3D12_CULL_MODE(3), DepthClipEnable: true.into(), ..Default::default() });
        s.put(11, &D3D12_DEPTH_STENCIL_DESC::default());
        s.put(12, &D3D12_INPUT_LAYOUT_DESC { pInputElementDescs: elements.as_ptr(), NumElements: 2 });
        s.put(14, &3i32);
        let mut formats = D3D12_RT_FORMAT_ARRAY { NumRenderTargets: 1, ..Default::default() };
        formats.RTFormats[0] = DXGI_FORMAT(A8);
        s.put(15, &formats);
        s.put(17, &DXGI_SAMPLE_DESC { Count: 1, Quality: 0 });
        let dev2: ID3D12Device2 = dev.cast().unwrap();
        let pipeline: ID3D12PipelineState = dev2.CreatePipelineState(&D3D12_PIPELINE_STATE_STREAM_DESC { SizeInBytes: s.0.len(), pPipelineStateSubobjectStream: s.0.as_mut_ptr() as _ }).unwrap();

        let target = texture(&dev, &texture_of(8, 8, 1, 1, A8, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET), D3D12_RESOURCE_STATE_RENDER_TARGET);
        let (_rtvs, rtv) = heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 1);
        dev.CreateRenderTargetView(&target, None, rtv);
        // Clip space (Direct3D's: y up): top-left, top-right, bottom-left; colour (1, 0.5, 0, _).
        let vertex = |x: f32, y: f32| [x, y, 0.5, 1.0, 0.5, 0.0, 1.0].map(f32::to_bits);
        let vertices: Vec<u32> = [vertex(-1.0, 1.0), vertex(1.0, 1.0), vertex(-1.0, -1.0)].concat();
        let vb = uploaded(&dev, &vertices);
        rig.list.ClearRenderTargetView(rtv, &[1.0, 1.0, 1.0, 0.2], None);
        let list = &rig.list;
        let v = list.vtable();
        (v.SetGraphicsRootSignature)(list.as_raw(), root.as_raw());
        list.SetPipelineState(&pipeline);
        (v.SetGraphicsRoot32BitConstant)(list.as_raw(), 0, 0.5f32.to_bits(), 0);
        (v.IASetPrimitiveTopology)(list.as_raw(), crate::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY(4));
        (v.IASetVertexBuffers)(list.as_raw(), 0, 1, &D3D12_VERTEX_BUFFER_VIEW { BufferLocation: vb.GetGPUVirtualAddress(), SizeInBytes: 84, StrideInBytes: 28 });
        list.RSSetViewports(&[D3D12_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: 8.0, Height: 8.0, MinDepth: 0.0, MaxDepth: 1.0 }]);
        list.RSSetScissorRects(&[RECT { left: 0, top: 0, right: 8, bottom: 8 }]);
        (v.OMSetRenderTargets)(list.as_raw(), 1, &rtv, false.into(), std::ptr::null());
        (v.DrawInstanced)(list.as_raw(), 3, 1, 0, 0);
        let (pixels, _) = rig.read(&target, 0, D3D12_RESOURCE_STATE_RENDER_TARGET);
        assert_eq!(pixels.len(), 64, "one byte a texel");
        let at = |x: usize, y: usize| pixels[y * 8 + x];
        assert_eq!((at(0, 0), at(5, 1), at(1, 5)), (128, 128, 128), "inside: the program's alpha, on {}: {pixels:?}", dev.card().name());
        assert_eq!((at(6, 6), at(7, 7)), (51, 51), "outside: the clear's alpha");
    }
}

unsafe fn triangle(indirect: bool) {
    unsafe {
        let dev = device();
        let mut rig = Rig::new(&dev);
        let root = root(&dev, &[constants(0, 4)], &[]);
        let (vs, ps) = (vertex_program(), pixel_program());
        let names = [c"POSITION".as_ptr() as *const u8, c"COLOR".as_ptr() as *const u8];
        let elements = [
            D3D12_INPUT_ELEMENT_DESC { SemanticName: PCSTR(names[0]), SemanticIndex: 0, Format: DXGI_FORMAT(6), InputSlot: 0, AlignedByteOffset: 0, InputSlotClass: D3D12_INPUT_CLASSIFICATION(0), InstanceDataStepRate: 0 },
            D3D12_INPUT_ELEMENT_DESC { SemanticName: PCSTR(names[1]), SemanticIndex: 0, Format: DXGI_FORMAT(2), InputSlot: 0, AlignedByteOffset: u32::MAX, InputSlotClass: D3D12_INPUT_CLASSIFICATION(0), InstanceDataStepRate: 0 },
        ];
        let mut s = Stream(Vec::new());
        s.put(0, &root.as_raw());
        s.put(1, &D3D12_SHADER_BYTECODE { pShaderBytecode: vs.as_ptr() as _, BytecodeLength: vs.len() });
        s.put(2, &D3D12_SHADER_BYTECODE { pShaderBytecode: ps.as_ptr() as _, BytecodeLength: ps.len() });
        let mut blend = D3D12_BLEND_DESC::default();
        blend.RenderTarget[0].RenderTargetWriteMask = 0xf;
        s.put(8, &blend);
        s.put(9, &u32::MAX);
        s.put(10, &D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE(3), CullMode: D3D12_CULL_MODE(3), DepthClipEnable: true.into(), ..Default::default() });
        s.put(11, &D3D12_DEPTH_STENCIL_DESC::default());
        s.put(12, &D3D12_INPUT_LAYOUT_DESC { pInputElementDescs: elements.as_ptr(), NumElements: 2 });
        s.put(14, &3i32);
        let mut formats = D3D12_RT_FORMAT_ARRAY { NumRenderTargets: 1, ..Default::default() };
        formats.RTFormats[0] = DXGI_FORMAT(RGBA8);
        s.put(15, &formats);
        s.put(17, &DXGI_SAMPLE_DESC { Count: 1, Quality: 0 });
        let dev2: ID3D12Device2 = dev.cast().unwrap();
        let pipeline: ID3D12PipelineState = dev2.CreatePipelineState(&D3D12_PIPELINE_STATE_STREAM_DESC { SizeInBytes: s.0.len(), pPipelineStateSubobjectStream: s.0.as_mut_ptr() as _ }).unwrap();

        let target = texture(&dev, &texture_of(8, 8, 1, 1, RGBA8, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET), D3D12_RESOURCE_STATE_RENDER_TARGET);
        let (_rtvs, rtv) = heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 1);
        dev.CreateRenderTargetView(&target, None, rtv);
        // Clip space (Direct3D's: y up): top-left, top-right, bottom-left; colour (1, 0.5, 0, _).
        let vertex = |x: f32, y: f32| [x, y, 0.5, 1.0, 0.5, 0.0, 1.0].map(f32::to_bits);
        let vertices: Vec<u32> = [vertex(-1.0, 1.0), vertex(1.0, 1.0), vertex(-1.0, -1.0)].concat();
        let vb = uploaded(&dev, &vertices);
        rig.list.ClearRenderTargetView(rtv, &[0.0, 0.0, 1.0, 1.0], None);
        let list = &rig.list;
        let v = list.vtable();
        (v.SetGraphicsRootSignature)(list.as_raw(), root.as_raw());
        list.SetPipelineState(&pipeline);
        (v.SetGraphicsRoot32BitConstant)(list.as_raw(), 0, 0.5f32.to_bits(), 0);
        (v.IASetPrimitiveTopology)(list.as_raw(), crate::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY(4));
        (v.IASetVertexBuffers)(list.as_raw(), 0, 1, &D3D12_VERTEX_BUFFER_VIEW { BufferLocation: vb.GetGPUVirtualAddress(), SizeInBytes: 84, StrideInBytes: 28 });
        list.RSSetViewports(&[D3D12_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: 8.0, Height: 8.0, MinDepth: 0.0, MaxDepth: 1.0 }]);
        list.RSSetScissorRects(&[RECT { left: 0, top: 0, right: 8, bottom: 8 }]);
        (v.OMSetRenderTargets)(list.as_raw(), 1, &rtv, false.into(), std::ptr::null());
        if indirect {
            // Two draws' arguments, the second of no vertices; the count buffer says 2 (at its byte 4).
            let (args, count) = (uploaded(&dev, &[3, 1, 0, 0, 0, 1, 0, 0]), uploaded(&dev, &[0, 2]));
            let sig = signature(&dev, 0, 16);
            (v.ExecuteIndirect)(list.as_raw(), sig.as_raw(), 4, args.as_raw(), 0, count.as_raw(), 4);
            let (pixels, _) = rig.read(&target, 0, D3D12_RESOURCE_STATE_RENDER_TARGET);
            assert_eq!((&pixels[..4], &pixels[(6 * 8 + 6) * 4..][..4]), (&[255, 128, 0, 128][..], &[0, 0, 255, 255][..]), "on {}", dev.card().name());
            return;
        }
        (v.DrawInstanced)(list.as_raw(), 3, 1, 0, 0);
        let (pixels, _) = rig.read(&target, 0, D3D12_RESOURCE_STATE_RENDER_TARGET);
        let at = |x: usize, y: usize| &pixels[(y * 8 + x) * 4..][..4];
        assert_eq!(at(0, 0), [255, 128, 0, 128], "inside, at the top left, on {}: {pixels:?}", dev.card().name());
        assert_eq!(at(5, 1), [255, 128, 0, 128], "inside, near the top right");
        assert_eq!(at(1, 5), [255, 128, 0, 128], "inside, near the bottom left");
        assert_eq!(at(6, 6), [0, 0, 255, 255], "outside: the clear");
        assert_eq!(at(7, 7), [0, 0, 255, 255], "outside: the clear");
    }
}

/// A compute dispatch reads the view heap directly (a raw buffer view and a texture's view, by
/// index), the sampler heap, a root SRV and a root constant, and writes a root UAV; the views
/// are written into the shader-visible heap both directly and by a copy from a heap that is
/// not shader-visible. Read back to the word.
#[test]
fn a_dispatch_reads_the_heaps_directly_the_root_views_and_constants() {
    unsafe { dispatch(false) }
}

/// The same dispatch by ExecuteIndirect: its group counts read by the card from a buffer.
#[test]
fn an_indirect_dispatch_reads_its_group_counts_from_a_buffer() {
    unsafe { dispatch(true) }
}

unsafe fn dispatch(indirect: bool) {
    unsafe {
        let dev = device();
        let mut rig = Rig::new(&dev);
        let root = root(&dev, &[constants(0, 4), root_view(D3D12_ROOT_PARAMETER_TYPE_SRV, 3), root_view(D3D12_ROOT_PARAMETER_TYPE_UAV, 4)], &[]);
        let cs = compute_program();
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: ManuallyDrop::new(Some(root.clone())), CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr() as _, BytecodeLength: cs.len() }, ..Default::default() };
        let pipeline: ID3D12PipelineState = dev.CreateComputePipelineState(&desc).unwrap();
        drop(ManuallyDrop::into_inner(desc.pRootSignature));

        // Heap slot 5: a raw view of a buffer whose word 4 is 1000 (the view starts there, on
        // the 16-byte line Direct3D asks of a raw view);
        // slot 7: a 1x1 texture of red 51; sampler slot 2: point sampling.
        let data = uploaded(&dev, &[9, 9, 9, 9, 1000, 9]);
        let (views, start) = visible(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 16);
        let raw_view = D3D12_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT(39), ViewDimension: D3D12_SRV_DIMENSION(1), Shader4ComponentMapping: 0x1688, Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D12_BUFFER_SRV { FirstElement: 4, NumElements: 2, StructureByteStride: 0, Flags: D3D12_BUFFER_SRV_FLAGS(1) } } };
        // Written in a heap the programs cannot see, then copied into the visible one.
        let (_cpu, cpu) = heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 4);
        dev.CreateShaderResourceView(&data, Some(&raw_view), slot(cpu, 1));
        dev.CopyDescriptorsSimple(1, slot(start, 5), slot(cpu, 1), D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
        let picture = texture(&dev, &texture_of(1, 1, 1, 1, RGBA8, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COPY_DEST);
        let texel = uploaded(&dev, &[0xff00_0033; 64]);
        let fp = D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: 0, Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT(RGBA8), Width: 1, Height: 1, Depth: 1, RowPitch: 256 } };
        rig.list.CopyTextureRegion(&super::graphics::indexed(&picture, 0), 0, 0, 0, &super::graphics::placed(&texel, fp), None);
        rig.list.ResourceBarrier(&[transition(&picture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
        dev.CreateShaderResourceView(&picture, None, slot(start, 7));
        let (samplers, sstart) = visible(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, 4);
        dev.CreateSampler(&D3D12_SAMPLER_DESC { Filter: D3D12_FILTER(0), AddressU: D3D12_TEXTURE_ADDRESS_MODE(3), AddressV: D3D12_TEXTURE_ADDRESS_MODE(3), AddressW: D3D12_TEXTURE_ADDRESS_MODE(3), MaxLOD: 1000.0, ..Default::default() }, slot(sstart, 2));

        let indices = uploaded(&dev, &[5, 7, 2, 0]);
        let mut out: Option<ID3D12Resource> = None;
        dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &buffer_of(256, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, None, &mut out).unwrap();
        let out = out.unwrap();
        let list = &rig.list;
        let v = list.vtable();
        (v.SetDescriptorHeaps)(list.as_raw(), 2, [views.as_raw(), samplers.as_raw()].as_ptr());
        (v.SetComputeRootSignature)(list.as_raw(), root.as_raw());
        list.SetPipelineState(&pipeline);
        (v.SetComputeRoot32BitConstants)(list.as_raw(), 0, 1, [234u32].as_ptr() as _, 0);
        (v.SetComputeRootShaderResourceView)(list.as_raw(), 1, indices.GetGPUVirtualAddress());
        (v.SetComputeRootUnorderedAccessView)(list.as_raw(), 2, out.GetGPUVirtualAddress());
        // The arguments live until the list has run, as Direct3D asks.
        let (args, sig) = (uploaded(&dev, &[7, 7, 7, 1, 1, 1]), signature(&dev, 2, 12));
        if indirect {
            list.ExecuteIndirect(&sig, 1, &args, 12, None::<&ID3D12Resource>, 0);
        } else {
            (v.Dispatch)(list.as_raw(), 1, 1, 1);
        }
        let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, 256);
        list.ResourceBarrier(&[transition(&out, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        list.CopyBufferRegion(&back, 0, &out, 0, 8);
        rig.run();
        let mut p = std::ptr::null_mut();
        back.Map(0, None, Some(&mut p)).unwrap();
        let words = std::slice::from_raw_parts(p as *const u32, 2);
        assert_eq!(words, [1234, 0x33], "on {}: the heap's raw view plus the constant, then the texture's red", dev.card().name());
    }
}

/// A compute program (glslc -O, Vulkan 1.3) that reads a root SRV (t3 in space 1) at dword
/// 16,389 (byte 0x10014: in the buffer's second 64 KiB tile) and at dword 5 (its first), both
/// with the same address in every lane (the card's scalar loads), and writes each plus 1 and 2
/// to a root UAV (u4):
/// `layout(set = 1, binding = 3) restrict readonly buffer S { uint s[]; } src;
/// layout(set = 1, binding = 4) restrict writeonly buffer U { uint u[]; } dst;
/// void main() { dst.u[0] = src.s[16384u + 5u] + 1u; dst.u[1] = src.s[5u] + 2u; }`
const TILE_READS: &[u32] = &[0x07230203, 0x00010600, 0x000d000b, 0x0000001f, 0x00000000, 0x00020011, 0x00000001, 0x0006000b, 0x00000001, 0x4c534c47, 0x6474732e, 0x3035342e, 0x00000000, 0x0003000e, 0x00000000, 0x00000001, 0x0007000f, 0x00000005, 0x00000004, 0x6e69616d, 0x00000000, 0x0000000a, 0x00000010, 0x00060010, 0x00000004, 0x00000011, 0x00000001, 0x00000001, 0x00000001, 0x00040047, 0x00000007, 0x00000006, 0x00000004, 0x00030047, 0x00000008, 0x00000002, 0x00040048, 0x00000008, 0x00000000, 0x00000013, 0x00040048, 0x00000008, 0x00000000, 0x00000019, 0x00050048, 0x00000008, 0x00000000, 0x00000023, 0x00000000, 0x00030047, 0x0000000a, 0x00000013, 0x00030047, 0x0000000a, 0x00000019, 0x00040047, 0x0000000a, 0x00000021, 0x00000004, 0x00040047, 0x0000000a, 0x00000022, 0x00000001, 0x00040047, 0x0000000d, 0x00000006, 0x00000004, 0x00030047, 0x0000000e, 0x00000002, 0x00040048, 0x0000000e, 0x00000000, 0x00000013, 0x00040048, 0x0000000e, 0x00000000, 0x00000018, 0x00050048, 0x0000000e, 0x00000000, 0x00000023, 0x00000000, 0x00030047, 0x00000010, 0x00000013, 0x00030047, 0x00000010, 0x00000018, 0x00040047, 0x00000010, 0x00000021, 0x00000003, 0x00040047, 0x00000010, 0x00000022, 0x00000001, 0x00020013, 0x00000002, 0x00030021, 0x00000003, 0x00000002, 0x00040015, 0x00000006, 0x00000020, 0x00000000, 0x0003001d, 0x00000007, 0x00000006, 0x0003001e, 0x00000008, 0x00000007, 0x00040020, 0x00000009, 0x0000000c, 0x00000008, 0x0004003b, 0x00000009, 0x0000000a, 0x0000000c, 0x00040015, 0x0000000b, 0x00000020, 0x00000001, 0x0004002b, 0x0000000b, 0x0000000c, 0x00000000, 0x0003001d, 0x0000000d, 0x00000006, 0x0003001e, 0x0000000e, 0x0000000d, 0x00040020, 0x0000000f, 0x0000000c, 0x0000000e, 0x0004003b, 0x0000000f, 0x00000010, 0x0000000c, 0x0004002b, 0x0000000b, 0x00000011, 0x00004005, 0x00040020, 0x00000012, 0x0000000c, 0x00000006, 0x0004002b, 0x00000006, 0x00000015, 0x00000001, 0x0004002b, 0x0000000b, 0x00000018, 0x00000001, 0x0004002b, 0x0000000b, 0x00000019, 0x00000005, 0x0004002b, 0x00000006, 0x0000001c, 0x00000002, 0x00050036, 0x00000002, 0x00000004, 0x00000000, 0x00000003, 0x000200f8, 0x00000005, 0x00060041, 0x00000012, 0x00000013, 0x00000010, 0x0000000c, 0x00000011, 0x0004003d, 0x00000006, 0x00000014, 0x00000013, 0x00050080, 0x00000006, 0x00000016, 0x00000014, 0x00000015, 0x00060041, 0x00000012, 0x00000017, 0x0000000a, 0x0000000c, 0x0000000c, 0x0003003e, 0x00000017, 0x00000016, 0x00060041, 0x00000012, 0x0000001a, 0x00000010, 0x0000000c, 0x00000019, 0x0004003d, 0x00000006, 0x0000001b, 0x0000001a, 0x00050080, 0x00000006, 0x0000001d, 0x0000001b, 0x0000001c, 0x00060041, 0x00000012, 0x0000001e, 0x0000000a, 0x0000000c, 0x00000018, 0x0003003e, 0x0000001e, 0x0000001d, 0x000100fd, 0x00010038];

/// A uniform read of a reserved buffer's unmapped tile reads zeros, as Direct3D's read of a NULL
/// tile does, and the program goes on: on an AMD card a scalar load from an unbound (partially
/// resident) page never returns, the queue is reset at its timeout and the device is lost (the
/// game's first world frames). The buffer's first tile is mapped to a heap holding known words;
/// its second is not.
#[test]
fn a_uniform_read_of_a_reserved_buffers_unmapped_tile_reads_zero_and_the_card_goes_on() {
    unsafe {
        let dev = device();
        if !dev.card().sparse() {
            return println!("skipped: {} binds no sparse memory", dev.card().name());
        }
        let mut rig = Rig::new(&dev);
        const TILE: u64 = 0x1_0000;
        let root = root(&dev, &[root_view(D3D12_ROOT_PARAMETER_TYPE_SRV, 3), root_view(D3D12_ROOT_PARAMETER_TYPE_UAV, 4)], &[]);
        let cs: Vec<u8> = TILE_READS.iter().flat_map(|w| w.to_le_bytes()).collect();
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: ManuallyDrop::new(Some(root.clone())), CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr() as _, BytecodeLength: cs.len() }, ..Default::default() };
        let pipeline: ID3D12PipelineState = dev.CreateComputePipelineState(&desc).unwrap();
        drop(ManuallyDrop::into_inner(desc.pRootSignature));
        let mut r: Option<ID3D12Resource> = None;
        dev.CreateReservedResource(&buffer_of(2 * TILE, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COMMON, None, &mut r).unwrap();
        let reserved = r.unwrap();
        // Tile 0 on a heap's tile 0, its words copied in from an upload buffer: word i is i + 100.
        let mut heap: Option<ID3D12Heap> = None;
        dev.CreateHeap(&D3D12_HEAP_DESC { SizeInBytes: TILE, Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, Alignment: 0, Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS }, &mut heap).unwrap();
        let heap = heap.unwrap();
        let (start, size, offset, count) = (D3D12_TILED_RESOURCE_COORDINATE::default(), D3D12_TILE_REGION_SIZE { NumTiles: 1, ..Default::default() }, 0u32, 1u32);
        rig.queue.UpdateTileMappings(&reserved, 1, Some(&start), Some(&size), &heap, 1, None, Some(&offset), Some(&count), D3D12_TILE_MAPPING_FLAG_NONE);
        let words: Vec<u32> = (0..(TILE / 4) as u32).map(|i| i + 100).collect();
        let up = uploaded(&dev, &words);
        rig.list.CopyBufferRegion(&reserved, 0, &up, 0, TILE);
        rig.list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, ..Default::default() }]);
        let mut out: Option<ID3D12Resource> = None;
        dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &buffer_of(256, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, None, &mut out).unwrap();
        let out = out.unwrap();
        let list = &rig.list;
        let v = list.vtable();
        (v.SetComputeRootSignature)(list.as_raw(), root.as_raw());
        list.SetPipelineState(&pipeline);
        (v.SetComputeRootShaderResourceView)(list.as_raw(), 0, reserved.GetGPUVirtualAddress());
        (v.SetComputeRootUnorderedAccessView)(list.as_raw(), 1, out.GetGPUVirtualAddress());
        (v.Dispatch)(list.as_raw(), 1, 1, 1);
        let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, 256);
        list.ResourceBarrier(&[transition(&out, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        list.CopyBufferRegion(&back, 0, &out, 0, 8);
        let t = std::time::Instant::now();
        rig.run();
        let took = t.elapsed();
        dev.GetDeviceRemovedReason().unwrap();
        let mut p = std::ptr::null_mut();
        back.Map(0, None, Some(&mut p)).unwrap();
        assert_eq!(std::slice::from_raw_parts(p as *const u32, 2), [1, 107], "on {}: the unmapped tile's word reads 0 (+1), the mapped one's 105 (+2); in {took:?}", dev.card().name());
        assert!(took < std::time::Duration::from_secs(1), "the card ran the program at once (no queue reset): {took:?}");
    }
}

/// A compute program (glslc -O, Vulkan 1.3) that reads word 5 of two view-heap slots as raw
/// buffers, by indices from root constant b0 (the same in every lane: the card's scalar loads),
/// and writes them plus 1 and 2 to a root UAV (u4):
/// `layout(set = 0, binding = 0) uniform C { uvec4 v[1]; } c;
/// layout(set = 2, binding = 96) restrict readonly buffer B { uint w[]; } heap[];
/// layout(set = 1, binding = 4) restrict writeonly buffer U { uint u[]; } dst;
/// void main() { dst.u[0] = heap[c.v[0].x].w[5] + 1u; dst.u[1] = heap[c.v[0].y].w[5] + 2u; }`
const RAW_SLOT_READS: &[u32] = &[0x07230203, 0x00010600, 0x000d000b, 0x0000002a, 0x00000000, 0x00020011, 0x00000001, 0x00020011, 0x000014b6, 0x0006000b, 0x00000001, 0x4c534c47, 0x6474732e, 0x3035342e, 0x00000000, 0x0003000e, 0x00000000, 0x00000001, 0x0008000f, 0x00000005, 0x00000004, 0x6e69616d, 0x00000000, 0x0000000a, 0x00000011, 0x00000017, 0x00060010, 0x00000004, 0x00000011, 0x00000001, 0x00000001, 0x00000001, 0x00040047, 0x00000007, 0x00000006, 0x00000004, 0x00030047, 0x00000008, 0x00000002, 0x00040048, 0x00000008, 0x00000000, 0x00000013, 0x00040048, 0x00000008, 0x00000000, 0x00000019, 0x00050048, 0x00000008, 0x00000000, 0x00000023, 0x00000000, 0x00030047, 0x0000000a, 0x00000013, 0x00030047, 0x0000000a, 0x00000019, 0x00040047, 0x0000000a, 0x00000021, 0x00000004, 0x00040047, 0x0000000a, 0x00000022, 0x00000001, 0x00040047, 0x0000000d, 0x00000006, 0x00000004, 0x00030047, 0x0000000e, 0x00000002, 0x00040048, 0x0000000e, 0x00000000, 0x00000013, 0x00040048, 0x0000000e, 0x00000000, 0x00000018, 0x00050048, 0x0000000e, 0x00000000, 0x00000023, 0x00000000, 0x00030047, 0x00000011, 0x00000013, 0x00030047, 0x00000011, 0x00000018, 0x00040047, 0x00000011, 0x00000021, 0x00000060, 0x00040047, 0x00000011, 0x00000022, 0x00000002, 0x00040047, 0x00000014, 0x00000006, 0x00000010, 0x00030047, 0x00000015, 0x00000002, 0x00050048, 0x00000015, 0x00000000, 0x00000023, 0x00000000, 0x00040047, 0x00000017, 0x00000021, 0x00000000, 0x00040047, 0x00000017, 0x00000022, 0x00000000, 0x00020013, 0x00000002, 0x00030021, 0x00000003, 0x00000002, 0x00040015, 0x00000006, 0x00000020, 0x00000000, 0x0003001d, 0x00000007, 0x00000006, 0x0003001e, 0x00000008, 0x00000007, 0x00040020, 0x00000009, 0x0000000c, 0x00000008, 0x0004003b, 0x00000009, 0x0000000a, 0x0000000c, 0x00040015, 0x0000000b, 0x00000020, 0x00000001, 0x0004002b, 0x0000000b, 0x0000000c, 0x00000000, 0x0003001d, 0x0000000d, 0x00000006, 0x0003001e, 0x0000000e, 0x0000000d, 0x0003001d, 0x0000000f, 0x0000000e, 0x00040020, 0x00000010, 0x0000000c, 0x0000000f, 0x0004003b, 0x00000010, 0x00000011, 0x0000000c, 0x00040017, 0x00000012, 0x00000006, 0x00000004, 0x0004002b, 0x00000006, 0x00000013, 0x00000001, 0x0004001c, 0x00000014, 0x00000012, 0x00000013, 0x0003001e, 0x00000015, 0x00000014, 0x00040020, 0x00000016, 0x00000002, 0x00000015, 0x0004003b, 0x00000016, 0x00000017, 0x00000002, 0x0004002b, 0x00000006, 0x00000018, 0x00000000, 0x00040020, 0x00000019, 0x00000002, 0x00000006, 0x0004002b, 0x0000000b, 0x0000001c, 0x00000005, 0x00040020, 0x0000001d, 0x0000000c, 0x00000006, 0x0004002b, 0x0000000b, 0x00000022, 0x00000001, 0x0004002b, 0x00000006, 0x00000027, 0x00000002, 0x00050036, 0x00000002, 0x00000004, 0x00000000, 0x00000003, 0x000200f8, 0x00000005, 0x00070041, 0x00000019, 0x0000001a, 0x00000017, 0x0000000c, 0x0000000c, 0x00000018, 0x0004003d, 0x00000006, 0x0000001b, 0x0000001a, 0x00070041, 0x0000001d, 0x0000001e, 0x00000011, 0x0000001b, 0x0000000c, 0x0000001c, 0x0004003d, 0x00000006, 0x0000001f, 0x0000001e, 0x00050080, 0x00000006, 0x00000020, 0x0000001f, 0x00000013, 0x00060041, 0x0000001d, 0x00000021, 0x0000000a, 0x0000000c, 0x0000000c, 0x0003003e, 0x00000021, 0x00000020, 0x00070041, 0x00000019, 0x00000023, 0x00000017, 0x0000000c, 0x0000000c, 0x00000013, 0x0004003d, 0x00000006, 0x00000024, 0x00000023, 0x00070041, 0x0000001d, 0x00000025, 0x00000011, 0x00000024, 0x0000000c, 0x0000001c, 0x0004003d, 0x00000006, 0x00000026, 0x00000025, 0x00050080, 0x00000006, 0x00000028, 0x00000026, 0x00000027, 0x00060041, 0x0000001d, 0x00000029, 0x0000000a, 0x0000000c, 0x00000022, 0x0003003e, 0x00000029, 0x00000028, 0x000100fd, 0x00010038];

/// A program's raw (buffer) read of a view-heap slot that holds a texture's view reads zeros
/// and the card goes on. Direct3D leaves such a read undefined; the game's programs make it
/// (the console lets a program read any descriptor as a buffer's) wherever a table entry read
/// raw holds a texture. On an AMD card a texture's descriptor read as a buffer's is a wild
/// address (its first word is the picture's address shifted down by eight bits), and a scalar
/// load there never returns: the queue is reset at its timeout and the device is lost (the
/// world's loss, runs r-census1 and r-twin1). Slot 3 holds the view of a reserved texture none
/// of whose tiles is mapped (as the game's streamed ones are when first read), slot 6 that of a
/// placed texture; slot 4 a raw view whose word 5 is 77.
#[test]
fn a_raw_read_of_a_heap_slot_holding_a_texture_reads_zero_and_the_card_goes_on() {
    unsafe {
        let dev = device();
        if !dev.card().sparse() {
            return println!("skipped: {} binds no sparse memory", dev.card().name());
        }
        let root = root(&dev, &[constants(0, 4), root_view(D3D12_ROOT_PARAMETER_TYPE_UAV, 4)], &[]);
        let cs: Vec<u8> = RAW_SLOT_READS.iter().flat_map(|w| w.to_le_bytes()).collect();
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: ManuallyDrop::new(Some(root.clone())), CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr() as _, BytecodeLength: cs.len() }, ..Default::default() };
        let pipeline: ID3D12PipelineState = dev.CreateComputePipelineState(&desc).unwrap();
        drop(ManuallyDrop::into_inner(desc.pRootSignature));
        let (views, start) = visible(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 16);
        // The game's streamed texture as it was at the loss: 256 x 256 BC1, 7 levels, all in its
        // one tile's mip tail, unmapped.
        let tdesc = D3D12_RESOURCE_DESC { Layout: D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE, ..super::graphics::texture_of(256, 256, 1, 7, 71, D3D12_RESOURCE_FLAG_NONE) };
        let mut r: Option<ID3D12Resource> = None;
        dev.CreateReservedResource(&tdesc, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, None, &mut r).unwrap();
        let reserved = r.unwrap();
        dev.CreateShaderResourceView(&reserved, None, slot(start, 3));
        let placed = texture(&dev, &texture_of(64, 64, 1, 1, RGBA8, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
        dev.CreateShaderResourceView(&placed, None, slot(start, 6));
        let data = uploaded(&dev, &[0, 0, 0, 0, 0, 77, 0, 0]);
        let raw_view = D3D12_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT(39), ViewDimension: D3D12_SRV_DIMENSION(1), Shader4ComponentMapping: 0x1688, Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D12_BUFFER_SRV { FirstElement: 0, NumElements: 8, StructureByteStride: 0, Flags: D3D12_BUFFER_SRV_FLAGS(1) } } };
        dev.CreateShaderResourceView(&data, Some(&raw_view), slot(start, 4));
        for (a, b, want, what) in [(3u32, 4u32, [1u32, 79], "the reserved texture's slot, then the raw view's"), (6, 3, [1, 2], "the placed texture's slot, then the reserved one's")] {
            let mut rig = Rig::new(&dev);
            let mut out: Option<ID3D12Resource> = None;
            dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &buffer_of(256, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, None, &mut out).unwrap();
            let out = out.unwrap();
            let list = &rig.list;
            let v = list.vtable();
            (v.SetDescriptorHeaps)(list.as_raw(), 1, [views.as_raw()].as_ptr());
            (v.SetComputeRootSignature)(list.as_raw(), root.as_raw());
            list.SetPipelineState(&pipeline);
            (v.SetComputeRoot32BitConstants)(list.as_raw(), 0, 2, [a, b].as_ptr() as _, 0);
            (v.SetComputeRootUnorderedAccessView)(list.as_raw(), 1, out.GetGPUVirtualAddress());
            (v.Dispatch)(list.as_raw(), 1, 1, 1);
            let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, 256);
            list.ResourceBarrier(&[transition(&out, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            list.CopyBufferRegion(&back, 0, &out, 0, 8);
            let t = std::time::Instant::now();
            rig.run();
            let took = t.elapsed();
            dev.GetDeviceRemovedReason().unwrap_or_else(|e| panic!("on {}, {what}: the card was lost ({}) after {took:?}", dev.card().name(), e.message()));
            let mut p = std::ptr::null_mut();
            back.Map(0, None, Some(&mut p)).unwrap();
            assert_eq!(std::slice::from_raw_parts(p as *const u32, 2), want, "on {}, {what}: a texture's slot read raw gives 0 (+1, +2), the raw view its word 77 (+2)", dev.card().name());
            assert!(took < std::time::Duration::from_secs(1), "{what}: the card ran the program at once (no queue reset): {took:?}");
        }
    }
}

/// A compute program (glslc -O, Vulkan 1.3) that reads four view-heap slots by indices from root
/// constant b0 (uniform: scalar loads where they can be), each through another kind of variable,
/// and writes what it read to a root UAV (u4):
/// `layout(set = 2, binding = 2) uniform texture2D pictures[];
/// layout(set = 2, binding = 96) restrict readonly buffer B { uint w[]; } heap[];
/// layout(set = 2, binding = 9) uniform utextureBuffer typed[];
/// dst.u[0] = floatBitsToUint(texelFetch(pictures[c.x], ivec2(0), 0).x); dst.u[1] = heap[c.y].w[5];
/// dst.u[2] = texelFetch(typed[c.z], 5).x; dst.u[3] = heap[c.w].w[5];`
const KIND_READS: &[u32] = &[0x07230203, 0x00010600, 0x000d000b, 0x00000048, 0x00000000, 0x00020011, 0x00000001, 0x00020011, 0x0000002e, 0x00020011, 0x000014b6, 0x00020011, 0x000014b8, 0x0006000b, 0x00000001, 0x4c534c47, 0x6474732e, 0x3035342e, 0x00000000, 0x0003000e, 0x00000000, 0x00000001, 0x000a000f, 0x00000005, 0x00000004, 0x6e69616d, 0x00000000, 0x0000000a, 0x00000011, 0x00000017, 0x0000002c, 0x00000037, 0x00060010, 0x00000004, 0x00000011, 0x00000001, 0x00000001, 0x00000001, 0x00040047, 0x00000007, 0x00000006, 0x00000004, 0x00030047, 0x00000008, 0x00000002, 0x00040048, 0x00000008, 0x00000000, 0x00000013, 0x00040048, 0x00000008, 0x00000000, 0x00000019, 0x00050048, 0x00000008, 0x00000000, 0x00000023, 0x00000000, 0x00030047, 0x0000000a, 0x00000013, 0x00030047, 0x0000000a, 0x00000019, 0x00040047, 0x0000000a, 0x00000021, 0x00000004, 0x00040047, 0x0000000a, 0x00000022, 0x00000001, 0x00040047, 0x00000011, 0x00000021, 0x00000002, 0x00040047, 0x00000011, 0x00000022, 0x00000002, 0x00040047, 0x00000014, 0x00000006, 0x00000010, 0x00030047, 0x00000015, 0x00000002, 0x00050048, 0x00000015, 0x00000000, 0x00000023, 0x00000000, 0x00040047, 0x00000017, 0x00000021, 0x00000000, 0x00040047, 0x00000017, 0x00000022, 0x00000000, 0x00040047, 0x00000028, 0x00000006, 0x00000004, 0x00030047, 0x00000029, 0x00000002, 0x00040048, 0x00000029, 0x00000000, 0x00000013, 0x00040048, 0x00000029, 0x00000000, 0x00000018, 0x00050048, 0x00000029, 0x00000000, 0x00000023, 0x00000000, 0x00030047, 0x0000002c, 0x00000013, 0x00030047, 0x0000002c, 0x00000018, 0x00040047, 0x0000002c, 0x00000021, 0x00000060, 0x00040047, 0x0000002c, 0x00000022, 0x00000002, 0x00040047, 0x00000037, 0x00000021, 0x00000009, 0x00040047, 0x00000037, 0x00000022, 0x00000002, 0x00020013, 0x00000002, 0x00030021, 0x00000003, 0x00000002, 0x00040015, 0x00000006, 0x00000020, 0x00000000, 0x0003001d, 0x00000007, 0x00000006, 0x0003001e, 0x00000008, 0x00000007, 0x00040020, 0x00000009, 0x0000000c, 0x00000008, 0x0004003b, 0x00000009, 0x0000000a, 0x0000000c, 0x00040015, 0x0000000b, 0x00000020, 0x00000001, 0x0004002b, 0x0000000b, 0x0000000c, 0x00000000, 0x00030016, 0x0000000d, 0x00000020, 0x00090019, 0x0000000e, 0x0000000d, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x0003001d, 0x0000000f, 0x0000000e, 0x00040020, 0x00000010, 0x00000000, 0x0000000f, 0x0004003b, 0x00000010, 0x00000011, 0x00000000, 0x00040017, 0x00000012, 0x00000006, 0x00000004, 0x0004002b, 0x00000006, 0x00000013, 0x00000001, 0x0004001c, 0x00000014, 0x00000012, 0x00000013, 0x0003001e, 0x00000015, 0x00000014, 0x00040020, 0x00000016, 0x00000002, 0x00000015, 0x0004003b, 0x00000016, 0x00000017, 0x00000002, 0x0004002b, 0x00000006, 0x00000018, 0x00000000, 0x00040020, 0x00000019, 0x00000002, 0x00000006, 0x00040020, 0x0000001c, 0x00000000, 0x0000000e, 0x00040017, 0x0000001f, 0x0000000b, 0x00000002, 0x0005002c, 0x0000001f, 0x00000020, 0x0000000c, 0x0000000c, 0x00040017, 0x00000021, 0x0000000d, 0x00000004, 0x00040020, 0x00000025, 0x0000000c, 0x00000006, 0x0004002b, 0x0000000b, 0x00000027, 0x00000001, 0x0003001d, 0x00000028, 0x00000006, 0x0003001e, 0x00000029, 0x00000028, 0x0003001d, 0x0000002a, 0x00000029, 0x00040020, 0x0000002b, 0x0000000c, 0x0000002a, 0x0004003b, 0x0000002b, 0x0000002c, 0x0000000c, 0x0004002b, 0x0000000b, 0x0000002f, 0x00000005, 0x0004002b, 0x0000000b, 0x00000033, 0x00000002, 0x00090019, 0x00000034, 0x00000006, 0x00000005, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x0003001d, 0x00000035, 0x00000034, 0x00040020, 0x00000036, 0x00000000, 0x00000035, 0x0004003b, 0x00000036, 0x00000037, 0x00000000, 0x0004002b, 0x00000006, 0x00000038, 0x00000002, 0x00040020, 0x0000003b, 0x00000000, 0x00000034, 0x0004002b, 0x0000000b, 0x00000041, 0x00000003, 0x0004002b, 0x00000006, 0x00000042, 0x00000003, 0x00050036, 0x00000002, 0x00000004, 0x00000000, 0x00000003, 0x000200f8, 0x00000005, 0x00070041, 0x00000019, 0x0000001a, 0x00000017, 0x0000000c, 0x0000000c, 0x00000018, 0x0004003d, 0x00000006, 0x0000001b, 0x0000001a, 0x00050041, 0x0000001c, 0x0000001d, 0x00000011, 0x0000001b, 0x0004003d, 0x0000000e, 0x0000001e, 0x0000001d, 0x0007005f, 0x00000021, 0x00000022, 0x0000001e, 0x00000020, 0x00000002, 0x0000000c, 0x00050051, 0x0000000d, 0x00000023, 0x00000022, 0x00000000, 0x0004007c, 0x00000006, 0x00000024, 0x00000023, 0x00060041, 0x00000025, 0x00000026, 0x0000000a, 0x0000000c, 0x0000000c, 0x0003003e, 0x00000026, 0x00000024, 0x00070041, 0x00000019, 0x0000002d, 0x00000017, 0x0000000c, 0x0000000c, 0x00000013, 0x0004003d, 0x00000006, 0x0000002e, 0x0000002d, 0x00070041, 0x00000025, 0x00000030, 0x0000002c, 0x0000002e, 0x0000000c, 0x0000002f, 0x0004003d, 0x00000006, 0x00000031, 0x00000030, 0x00060041, 0x00000025, 0x00000032, 0x0000000a, 0x0000000c, 0x00000027, 0x0003003e, 0x00000032, 0x00000031, 0x00070041, 0x00000019, 0x00000039, 0x00000017, 0x0000000c, 0x0000000c, 0x00000038, 0x0004003d, 0x00000006, 0x0000003a, 0x00000039, 0x00050041, 0x0000003b, 0x0000003c, 0x00000037, 0x0000003a, 0x0004003d, 0x00000034, 0x0000003d, 0x0000003c, 0x0006005f, 0x00000012, 0x0000003e, 0x0000003d, 0x0000002f, 0x00002000, 0x00050051, 0x00000006, 0x0000003f, 0x0000003e, 0x00000000, 0x00060041, 0x00000025, 0x00000040, 0x0000000a, 0x0000000c, 0x00000033, 0x0003003e, 0x00000040, 0x0000003f, 0x00070041, 0x00000019, 0x00000043, 0x00000017, 0x0000000c, 0x0000000c, 0x00000042, 0x0004003d, 0x00000006, 0x00000044, 0x00000043, 0x00070041, 0x00000025, 0x00000045, 0x0000002c, 0x00000044, 0x0000000c, 0x0000002f, 0x0004003d, 0x00000006, 0x00000046, 0x00000045, 0x00060041, 0x00000025, 0x00000047, 0x0000000a, 0x0000000c, 0x00000041, 0x0003003e, 0x00000047, 0x00000046, 0x000100fd, 0x00010038];

/// Every slot read through every kind of variable: a picture's, a raw buffer's and a typed
/// buffer's. A read through the kind of the slot's view gives the view's value; through a picture
/// variable a buffer's slot, and through a buffer variable a picture's slot, reads zeros (the
/// view heap's picture and buffer sets: `crate::views::HeapSet`), and a null view reads zeros
/// either way. A plain and a typed buffer's slots share the buffer set: on the Radeon a raw read
/// of a typed view reads the buffer's bytes (the two descriptors' address is the same) and a
/// typed read of a raw view reads zeros (its descriptor has no element size), and the card goes
/// on: no wild address either way, so the two kinds need no sets of their own. The slots are written directly, by copies whose kept descriptor changes the
/// slot's kind (a texture's view, then a buffer's, then the texture's), and rewritten in place
/// from a texture to a buffer and back.
#[test]
fn each_kind_of_read_of_a_heap_slot_reads_its_view_or_zeros_and_the_card_goes_on() {
    unsafe {
        let dev = device();
        let root = root(&dev, &[constants(0, 4), root_view(D3D12_ROOT_PARAMETER_TYPE_UAV, 4)], &[]);
        let cs: Vec<u8> = KIND_READS.iter().flat_map(|w| w.to_le_bytes()).collect();
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: ManuallyDrop::new(Some(root.clone())), CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr() as _, BytecodeLength: cs.len() }, ..Default::default() };
        let pipeline: ID3D12PipelineState = dev.CreateComputePipelineState(&desc).unwrap();
        drop(ManuallyDrop::into_inner(desc.pRootSignature));
        let (views, start) = visible(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 16);
        let (_cpu, cpu) = heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 4);
        // A 1x1 R32_FLOAT texture of 3.0 (0x40400000), filled by a copy.
        let mut rig = Rig::new(&dev);
        let picture = texture(&dev, &texture_of(1, 1, 1, 1, 41, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COPY_DEST);
        let texel = uploaded(&dev, &[0x4040_0000; 64]);
        let fp = D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: 0, Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT(41), Width: 1, Height: 1, Depth: 1, RowPitch: 256 } };
        rig.list.CopyTextureRegion(&super::graphics::indexed(&picture, 0), 0, 0, 0, &super::graphics::placed(&texel, fp), None);
        rig.list.ResourceBarrier(&[transition(&picture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
        rig.run();
        let tex = 0x4040_0000u32;
        let data = uploaded(&dev, &[0, 0, 0, 0, 0, 77, 0, 0]);
        let raw_view = D3D12_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT(39), ViewDimension: D3D12_SRV_DIMENSION(1), Shader4ComponentMapping: 0x1688, Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D12_BUFFER_SRV { FirstElement: 0, NumElements: 8, StructureByteStride: 0, Flags: D3D12_BUFFER_SRV_FLAGS(1) } } };
        let typed_view = D3D12_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT(42), ViewDimension: D3D12_SRV_DIMENSION(1), Shader4ComponentMapping: 0x1688, Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D12_BUFFER_SRV { FirstElement: 0, NumElements: 8, StructureByteStride: 0, Flags: D3D12_BUFFER_SRV_FLAGS(0) } } };
        let tdesc = D3D12_RESOURCE_DESC { Layout: D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE, ..super::graphics::texture_of(256, 256, 1, 7, 71, D3D12_RESOURCE_FLAG_NONE) };
        let mut r: Option<ID3D12Resource> = None;
        let reserved = if dev.card().sparse() {
            dev.CreateReservedResource(&tdesc, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, None, &mut r).unwrap();
            r
        } else {
            None
        };
        dev.CreateShaderResourceView(&picture, None, slot(start, 1));
        dev.CreateShaderResourceView(&data, Some(&raw_view), slot(start, 2));
        dev.CreateShaderResourceView(&data, Some(&typed_view), slot(start, 3));
        dev.CreateShaderResourceView(reserved.as_ref().unwrap_or(&picture), None, slot(start, 4));
        dev.CreateShaderResourceView(None::<&ID3D12Resource>, Some(&raw_view), slot(start, 5));
        let read = |at: [u32; 4], what: &str| -> [u32; 4] {
            let mut rig = Rig::new(&dev);
            let mut out: Option<ID3D12Resource> = None;
            dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &buffer_of(256, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, None, &mut out).unwrap();
            let out = out.unwrap();
            let list = &rig.list;
            let v = list.vtable();
            (v.SetDescriptorHeaps)(list.as_raw(), 1, [views.as_raw()].as_ptr());
            (v.SetComputeRootSignature)(list.as_raw(), root.as_raw());
            list.SetPipelineState(&pipeline);
            (v.SetComputeRoot32BitConstants)(list.as_raw(), 0, 4, at.as_ptr() as _, 0);
            (v.SetComputeRootUnorderedAccessView)(list.as_raw(), 1, out.GetGPUVirtualAddress());
            (v.Dispatch)(list.as_raw(), 1, 1, 1);
            let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, 256);
            list.ResourceBarrier(&[transition(&out, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            list.CopyBufferRegion(&back, 0, &out, 0, 16);
            let t = std::time::Instant::now();
            rig.run();
            let took = t.elapsed();
            dev.GetDeviceRemovedReason().unwrap_or_else(|e| panic!("on {}, {what}: the card was lost ({}) after {took:?}", dev.card().name(), e.message()));
            assert!(took < std::time::Duration::from_secs(1), "{what}: the card ran the program at once (no queue reset): {took:?}");
            let mut p = std::ptr::null_mut();
            back.Map(0, None, Some(&mut p)).unwrap();
            std::slice::from_raw_parts(p as *const u32, 4).try_into().unwrap()
        };
        let name = dev.card().name();
        assert_eq!(read([1, 2, 3, 2], "each slot through its own kind"), [tex, 77, 77, 77], "on {name}: each view through its own kind");
        assert_eq!(read([2, 1, 1, 4], "pictures read as buffers, a buffer as a picture"), [0, 0, 0, 0], "on {name}: a buffer's slot read as a picture, a picture's (placed, then reserved) read as buffers: zeros");
        assert_eq!(read([3, 3, 2, 3], "plain and typed buffers read as each other"), [0, 77, 0, 77], "on {name}: a typed view read raw reads the buffer's bytes, a raw view read typed zeros");
        assert_eq!(read([5, 5, 5, 5], "a null view"), [0, 0, 0, 0], "on {name}: a null view reads zeros through every kind");
        // Copies whose kept descriptors change the slot's kind: a raw view, then a texture's, then the raw view again.
        dev.CreateShaderResourceView(&picture, None, slot(cpu, 0));
        dev.CreateShaderResourceView(&data, Some(&raw_view), slot(cpu, 1));
        for (from, want, what) in [(1, [0, 77, 77, 77], "a raw view copied in"), (0, [tex, 0, 77, 0], "a texture's view copied over it"), (1, [0, 77, 77, 77], "the raw view copied over that, from its kept descriptor"), (0, [tex, 0, 77, 0], "the texture's again, from its kept descriptor")] {
            dev.CopyDescriptorsSimple(1, slot(start, 7), slot(cpu, from), D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            assert_eq!(read([7, 7, 3, 7], what), want, "on {name}: {what}");
        }
        // A slot rewritten in place: a texture's view, a buffer's, the texture's.
        for (raw, want, what) in [(false, [tex, 0, 77, 0], "a texture's view"), (true, [0, 77, 77, 77], "a raw view written over it"), (false, [tex, 0, 77, 0], "the texture's view written over that")] {
            if raw {
                dev.CreateShaderResourceView(&data, Some(&raw_view), slot(start, 9));
            } else {
                dev.CreateShaderResourceView(&picture, None, slot(start, 9));
            }
            assert_eq!(read([9, 9, 3, 9], what), want, "on {name}: {what}");
        }
    }
}

/// A compute program (glslc -O, Vulkan 1.3) of 8 x 8 lanes a group in which every lane samples
/// view-heap picture `c.x` with sampler `c.y` at its own place and level (0 to 7) and counts the
/// samples (u[1]) and those not all zero (u[0]) in a root UAV (u4).
const FLOOD_SAMPLES: &[u32] = &[0x07230203, 0x00010600, 0x000d000b, 0x00000075, 0x00000000, 0x00020011, 0x00000001, 0x00020011, 0x000014b6, 0x0006000b, 0x00000001, 0x4c534c47, 0x6474732e, 0x3035342e, 0x00000000, 0x0003000e, 0x00000000, 0x00000001, 0x000a000f, 0x00000005, 0x00000004, 0x6e69616d, 0x00000000, 0x0000000d, 0x00000027, 0x0000002d, 0x00000039, 0x00000065, 0x00060010, 0x00000004, 0x00000011, 0x00000008, 0x00000008, 0x00000001, 0x00040047, 0x0000000d, 0x0000000b, 0x0000001c, 0x00040047, 0x00000027, 0x00000021, 0x00000002, 0x00040047, 0x00000027, 0x00000022, 0x00000002, 0x00040047, 0x0000002a, 0x00000006, 0x00000010, 0x00030047, 0x0000002b, 0x00000002, 0x00050048, 0x0000002b, 0x00000000, 0x00000023, 0x00000000, 0x00040047, 0x0000002d, 0x00000021, 0x00000000, 0x00040047, 0x0000002d, 0x00000022, 0x00000000, 0x00040047, 0x00000039, 0x00000021, 0x00000000, 0x00040047, 0x00000039, 0x00000022, 0x00000003, 0x00040047, 0x00000062, 0x00000006, 0x00000004, 0x00030047, 0x00000063, 0x00000002, 0x00050048, 0x00000063, 0x00000000, 0x00000023, 0x00000000, 0x00040047, 0x00000065, 0x00000021, 0x00000004, 0x00040047, 0x00000065, 0x00000022, 0x00000001, 0x00020013, 0x00000002, 0x00030021, 0x00000003, 0x00000002, 0x00030016, 0x00000006, 0x00000020, 0x00040017, 0x00000007, 0x00000006, 0x00000002, 0x00040015, 0x0000000a, 0x00000020, 0x00000000, 0x00040017, 0x0000000b, 0x0000000a, 0x00000003, 0x00040020, 0x0000000c, 0x00000001, 0x0000000b, 0x0004003b, 0x0000000c, 0x0000000d, 0x00000001, 0x00040017, 0x0000000e, 0x0000000a, 0x00000002, 0x0004002b, 0x00000006, 0x00000012, 0x3f000000, 0x0004002b, 0x0000000a, 0x0000001a, 0x00000000, 0x00040020, 0x0000001b, 0x00000001, 0x0000000a, 0x0004002b, 0x0000000a, 0x0000001e, 0x00000008, 0x00040017, 0x00000021, 0x00000006, 0x00000004, 0x00090019, 0x00000024, 0x00000006, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x0003001d, 0x00000025, 0x00000024, 0x00040020, 0x00000026, 0x00000000, 0x00000025, 0x0004003b, 0x00000026, 0x00000027, 0x00000000, 0x00040017, 0x00000028, 0x0000000a, 0x00000004, 0x0004002b, 0x0000000a, 0x00000029, 0x00000001, 0x0004001c, 0x0000002a, 0x00000028, 0x00000029, 0x0003001e, 0x0000002b, 0x0000002a, 0x00040020, 0x0000002c, 0x00000002, 0x0000002b, 0x0004003b, 0x0000002c, 0x0000002d, 0x00000002, 0x00040015, 0x0000002e, 0x00000020, 0x00000001, 0x0004002b, 0x0000002e, 0x0000002f, 0x00000000, 0x00040020, 0x00000030, 0x00000002, 0x0000000a, 0x00040020, 0x00000033, 0x00000000, 0x00000024, 0x0002001a, 0x00000036, 0x0003001d, 0x00000037, 0x00000036, 0x00040020, 0x00000038, 0x00000000, 0x00000037, 0x0004003b, 0x00000038, 0x00000039, 0x00000000, 0x00040020, 0x0000003c, 0x00000000, 0x00000036, 0x0003001b, 0x0000003f, 0x00000024, 0x00020014, 0x00000044, 0x0004002b, 0x00000006, 0x00000047, 0x00000000, 0x0003001d, 0x00000062, 0x0000000a, 0x0003001e, 0x00000063, 0x00000062, 0x00040020, 0x00000064, 0x0000000c, 0x00000063, 0x0004003b, 0x00000064, 0x00000065, 0x0000000c, 0x00040020, 0x00000066, 0x0000000c, 0x0000000a, 0x0004002b, 0x0000002e, 0x00000069, 0x00000001, 0x0005002c, 0x00000007, 0x00000071, 0x00000012, 0x00000012, 0x0004002b, 0x00000006, 0x00000073, 0x3b000000, 0x0005002c, 0x00000007, 0x00000074, 0x00000073, 0x00000073, 0x00050036, 0x00000002, 0x00000004, 0x00000000, 0x00000003, 0x000200f8, 0x00000005, 0x0004003d, 0x0000000b, 0x0000000f, 0x0000000d, 0x0007004f, 0x0000000e, 0x00000010, 0x0000000f, 0x0000000f, 0x00000000, 0x00000001, 0x00040070, 0x00000007, 0x00000011, 0x00000010, 0x00050081, 0x00000007, 0x00000014, 0x00000011, 0x00000071, 0x00050085, 0x00000007, 0x00000017, 0x00000014, 0x00000074, 0x00050041, 0x0000001b, 0x0000001c, 0x0000000d, 0x0000001a, 0x0004003d, 0x0000000a, 0x0000001d, 0x0000001c, 0x00050089, 0x0000000a, 0x0000001f, 0x0000001d, 0x0000001e, 0x00040070, 0x00000006, 0x00000020, 0x0000001f, 0x00070041, 0x00000030, 0x00000031, 0x0000002d, 0x0000002f, 0x0000002f, 0x0000001a, 0x0004003d, 0x0000000a, 0x00000032, 0x00000031, 0x00050041, 0x00000033, 0x00000034, 0x00000027, 0x00000032, 0x0004003d, 0x00000024, 0x00000035, 0x00000034, 0x00070041, 0x00000030, 0x0000003a, 0x0000002d, 0x0000002f, 0x0000002f, 0x00000029, 0x0004003d, 0x0000000a, 0x0000003b, 0x0000003a, 0x00050041, 0x0000003c, 0x0000003d, 0x00000039, 0x0000003b, 0x0004003d, 0x00000036, 0x0000003e, 0x0000003d, 0x00050056, 0x0000003f, 0x00000040, 0x00000035, 0x0000003e, 0x00070058, 0x00000021, 0x00000043, 0x00000040, 0x00000017, 0x00000002, 0x00000020, 0x00050051, 0x00000006, 0x00000046, 0x00000043, 0x00000000, 0x000500b7, 0x00000044, 0x00000048, 0x00000046, 0x00000047, 0x000400a8, 0x00000044, 0x00000049, 0x00000048, 0x000300f7, 0x0000004b, 0x00000000, 0x000400fa, 0x00000049, 0x0000004a, 0x0000004b, 0x000200f8, 0x0000004a, 0x00050051, 0x00000006, 0x0000004d, 0x00000043, 0x00000001, 0x000500b7, 0x00000044, 0x0000004e, 0x0000004d, 0x00000047, 0x000200f9, 0x0000004b, 0x000200f8, 0x0000004b, 0x000700f5, 0x00000044, 0x0000004f, 0x00000048, 0x00000005, 0x0000004e, 0x0000004a, 0x000400a8, 0x00000044, 0x00000050, 0x0000004f, 0x000300f7, 0x00000052, 0x00000000, 0x000400fa, 0x00000050, 0x00000051, 0x00000052, 0x000200f8, 0x00000051, 0x00050051, 0x00000006, 0x00000055, 0x00000043, 0x00000002, 0x000500b7, 0x00000044, 0x00000056, 0x00000055, 0x00000047, 0x000200f9, 0x00000052, 0x000200f8, 0x00000052, 0x000700f5, 0x00000044, 0x00000057, 0x0000004f, 0x0000004b, 0x00000056, 0x00000051, 0x000400a8, 0x00000044, 0x00000058, 0x00000057, 0x000300f7, 0x0000005a, 0x00000000, 0x000400fa, 0x00000058, 0x00000059, 0x0000005a, 0x000200f8, 0x00000059, 0x00050051, 0x00000006, 0x0000005d, 0x00000043, 0x00000003, 0x000500b7, 0x00000044, 0x0000005e, 0x0000005d, 0x00000047, 0x000200f9, 0x0000005a, 0x000200f8, 0x0000005a, 0x000700f5, 0x00000044, 0x0000005f, 0x00000057, 0x00000052, 0x0000005e, 0x00000059, 0x000300f7, 0x00000061, 0x00000000, 0x000400fa, 0x0000005f, 0x00000060, 0x00000061, 0x000200f8, 0x00000060, 0x00060041, 0x00000066, 0x00000067, 0x00000065, 0x0000002f, 0x0000002f, 0x000700ea, 0x0000000a, 0x00000068, 0x00000067, 0x00000029, 0x0000001a, 0x00000029, 0x000200f9, 0x00000061, 0x000200f8, 0x00000061, 0x00060041, 0x00000066, 0x0000006a, 0x00000065, 0x0000002f, 0x00000069, 0x000700ea, 0x0000000a, 0x0000006b, 0x0000006a, 0x00000029, 0x0000001a, 0x00000029, 0x000100fd, 0x00010038];

/// A whole screen's worth of samples of a reserved texture none of whose tiles is bound on the
/// card reads zeros and the card goes on, as Direct3D's reads of NULL tiles do: the game's
/// streamed textures (one tile, all in their mip tail: BC1 256 x 256 of 7 levels, BC7 128 x 256
/// of 6) are sampled by its pixel programs before the tile's mapping has reached the card (runs
/// r-census1 and r-split1: the card was lost two seconds after such a texture's first use, its
/// mapping still behind the work).
#[test]
fn a_screen_of_samples_of_an_unbound_reserved_texture_reads_zero_and_the_card_goes_on() {
    unsafe {
        let dev = device();
        if !dev.card().sparse() {
            return println!("skipped: {} binds no sparse memory", dev.card().name());
        }
        let root = root(&dev, &[constants(0, 4), root_view(D3D12_ROOT_PARAMETER_TYPE_UAV, 4)], &[]);
        let cs: Vec<u8> = FLOOD_SAMPLES.iter().flat_map(|w| w.to_le_bytes()).collect();
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: ManuallyDrop::new(Some(root.clone())), CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr() as _, BytecodeLength: cs.len() }, ..Default::default() };
        let pipeline: ID3D12PipelineState = dev.CreateComputePipelineState(&desc).unwrap();
        drop(ManuallyDrop::into_inner(desc.pRootSignature));
        let (views, start) = visible(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 16);
        let (samplers, sstart) = visible(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, 4);
        // Point, and trilinear anisotropic (the game's).
        dev.CreateSampler(&D3D12_SAMPLER_DESC { Filter: D3D12_FILTER(0), AddressU: D3D12_TEXTURE_ADDRESS_MODE(1), AddressV: D3D12_TEXTURE_ADDRESS_MODE(1), AddressW: D3D12_TEXTURE_ADDRESS_MODE(1), MaxLOD: 1000.0, ..Default::default() }, slot(sstart, 0));
        dev.CreateSampler(&D3D12_SAMPLER_DESC { Filter: D3D12_FILTER(0x55), AddressU: D3D12_TEXTURE_ADDRESS_MODE(1), AddressV: D3D12_TEXTURE_ADDRESS_MODE(1), AddressW: D3D12_TEXTURE_ADDRESS_MODE(1), MaxAnisotropy: 16, MaxLOD: 1000.0, ..Default::default() }, slot(sstart, 1));
        let mut pictures = Vec::new();
        for (i, (w, h, levels, format)) in [(256u64, 256u32, 7u16, 71), (128, 256, 6, 98), (1024, 1024, 0, 71)].into_iter().enumerate() {
            let tdesc = D3D12_RESOURCE_DESC { Layout: D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE, ..super::graphics::texture_of(w, h, 1, levels, format, D3D12_RESOURCE_FLAG_NONE) };
            let mut r: Option<ID3D12Resource> = None;
            dev.CreateReservedResource(&tdesc, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, None, &mut r).unwrap();
            let r = r.unwrap();
            dev.CreateShaderResourceView(&r, None, slot(start, i));
            pictures.push(r);
        }
        for picture in 0..3u32 {
            for sampler in 0..2u32 {
                let mut rig = Rig::new(&dev);
                let mut out: Option<ID3D12Resource> = None;
                dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &buffer_of(256, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, None, &mut out).unwrap();
                let out = out.unwrap();
                let list = &rig.list;
                let v = list.vtable();
                (v.SetDescriptorHeaps)(list.as_raw(), 2, [views.as_raw(), samplers.as_raw()].as_ptr());
                (v.SetComputeRootSignature)(list.as_raw(), root.as_raw());
                list.SetPipelineState(&pipeline);
                (v.SetComputeRoot32BitConstants)(list.as_raw(), 0, 2, [picture, sampler].as_ptr() as _, 0);
                (v.SetComputeRootUnorderedAccessView)(list.as_raw(), 1, out.GetGPUVirtualAddress());
                // 512 x 512 lanes, eight times over.
                for _ in 0..8 {
                    (v.Dispatch)(list.as_raw(), 64, 64, 1);
                }
                let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, 256);
                list.ResourceBarrier(&[transition(&out, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                list.CopyBufferRegion(&back, 0, &out, 0, 8);
                let t = std::time::Instant::now();
                rig.run();
                let took = t.elapsed();
                let what = format!("picture {picture}, sampler {sampler}");
                dev.GetDeviceRemovedReason().unwrap_or_else(|e| panic!("on {}, {what}: the card was lost ({}) after {took:?}", dev.card().name(), e.message()));
                let mut p = std::ptr::null_mut();
                back.Map(0, None, Some(&mut p)).unwrap();
                assert_eq!(std::slice::from_raw_parts(p as *const u32, 2), [0, 8 * 512 * 512], "on {}, {what}: every sample zero", dev.card().name());
                assert!(took < std::time::Duration::from_secs(1), "{what}: the card ran the program at once (no queue reset): {took:?}");
            }
        }
    }
}

/// A compute program (glslc -O, Vulkan 1.3): 64 lanes each read a root SRV's (t3) first 16,384
/// words `c.x` times over and say in a root UAV (u4) whether any read gave 2 (bit 0) or 0 (bit 1).
const SPIN_READS: &[u32] = &[0x07230203, 0x00010600, 0x000d000b, 0x00000051, 0x00000000, 0x00020011, 0x00000001, 0x0006000b, 0x00000001, 0x4c534c47, 0x6474732e, 0x3035342e, 0x00000000, 0x0003000e, 0x00000000, 0x00000001, 0x0009000f, 0x00000005, 0x00000004, 0x6e69616d, 0x00000000, 0x00000017, 0x00000023, 0x00000028, 0x00000044, 0x00060010, 0x00000004, 0x00000011, 0x00000040, 0x00000001, 0x00000001, 0x00040047, 0x00000014, 0x00000006, 0x00000010, 0x00030047, 0x00000015, 0x00000002, 0x00050048, 0x00000015, 0x00000000, 0x00000023, 0x00000000, 0x00040047, 0x00000017, 0x00000021, 0x00000000, 0x00040047, 0x00000017, 0x00000022, 0x00000000, 0x00040047, 0x00000020, 0x00000006, 0x00000004, 0x00030047, 0x00000021, 0x00000002, 0x00040048, 0x00000021, 0x00000000, 0x00000013, 0x00040048, 0x00000021, 0x00000000, 0x00000018, 0x00050048, 0x00000021, 0x00000000, 0x00000023, 0x00000000, 0x00030047, 0x00000023, 0x00000013, 0x00030047, 0x00000023, 0x00000018, 0x00040047, 0x00000023, 0x00000021, 0x00000003, 0x00040047, 0x00000023, 0x00000022, 0x00000001, 0x00040047, 0x00000028, 0x0000000b, 0x0000001d, 0x00040047, 0x00000041, 0x00000006, 0x00000004, 0x00030047, 0x00000042, 0x00000002, 0x00050048, 0x00000042, 0x00000000, 0x00000023, 0x00000000, 0x00040047, 0x00000044, 0x00000021, 0x00000004, 0x00040047, 0x00000044, 0x00000022, 0x00000001, 0x00020013, 0x00000002, 0x00030021, 0x00000003, 0x00000002, 0x00040015, 0x00000006, 0x00000020, 0x00000000, 0x0004002b, 0x00000006, 0x00000009, 0x00000000, 0x00040017, 0x00000012, 0x00000006, 0x00000004, 0x0004002b, 0x00000006, 0x00000013, 0x00000001, 0x0004001c, 0x00000014, 0x00000012, 0x00000013, 0x0003001e, 0x00000015, 0x00000014, 0x00040020, 0x00000016, 0x00000002, 0x00000015, 0x0004003b, 0x00000016, 0x00000017, 0x00000002, 0x00040015, 0x00000018, 0x00000020, 0x00000001, 0x0004002b, 0x00000018, 0x00000019, 0x00000000, 0x00040020, 0x0000001a, 0x00000002, 0x00000006, 0x00020014, 0x0000001d, 0x0003001d, 0x00000020, 0x00000006, 0x0003001e, 0x00000021, 0x00000020, 0x00040020, 0x00000022, 0x0000000c, 0x00000021, 0x0004003b, 0x00000022, 0x00000023, 0x0000000c, 0x0004002b, 0x00000006, 0x00000025, 0x00000040, 0x00040020, 0x00000027, 0x00000001, 0x00000006, 0x0004003b, 0x00000027, 0x00000028, 0x00000001, 0x0004002b, 0x00000006, 0x0000002b, 0x00004000, 0x00040020, 0x0000002d, 0x0000000c, 0x00000006, 0x0004002b, 0x00000006, 0x00000034, 0x00000002, 0x0004002b, 0x00000018, 0x0000003f, 0x00000001, 0x0003001d, 0x00000041, 0x00000006, 0x0003001e, 0x00000042, 0x00000041, 0x00040020, 0x00000043, 0x0000000c, 0x00000042, 0x0004003b, 0x00000043, 0x00000044, 0x0000000c, 0x00050036, 0x00000002, 0x00000004, 0x00000000, 0x00000003, 0x000200f8, 0x00000005, 0x000200f9, 0x0000000c, 0x000200f8, 0x0000000c, 0x000700f5, 0x00000006, 0x00000050, 0x00000009, 0x00000005, 0x00000032, 0x0000000d, 0x000700f5, 0x00000006, 0x0000004f, 0x00000009, 0x00000005, 0x0000003d, 0x0000000d, 0x000700f5, 0x00000006, 0x0000004e, 0x00000009, 0x00000005, 0x00000040, 0x0000000d, 0x00070041, 0x0000001a, 0x0000001b, 0x00000017, 0x00000019, 0x00000019, 0x00000009, 0x0004003d, 0x00000006, 0x0000001c, 0x0000001b, 0x000500b0, 0x0000001d, 0x0000001e, 0x0000004e, 0x0000001c, 0x000400f6, 0x0000000e, 0x0000000d, 0x00000000, 0x000400fa, 0x0000001e, 0x0000000d, 0x0000000e, 0x000200f8, 0x0000000d, 0x00050084, 0x00000006, 0x00000026, 0x0000004e, 0x00000025, 0x0004003d, 0x00000006, 0x00000029, 0x00000028, 0x00050080, 0x00000006, 0x0000002a, 0x00000026, 0x00000029, 0x00050089, 0x00000006, 0x0000002c, 0x0000002a, 0x0000002b, 0x00060041, 0x0000002d, 0x0000002e, 0x00000023, 0x00000019, 0x0000002c, 0x0004003d, 0x00000006, 0x0000002f, 0x0000002e, 0x00050080, 0x00000006, 0x00000032, 0x00000050, 0x0000002f, 0x000500aa, 0x0000001d, 0x00000035, 0x0000002f, 0x00000034, 0x000600a9, 0x00000006, 0x00000036, 0x00000035, 0x00000013, 0x00000009, 0x000500c5, 0x00000006, 0x00000038, 0x0000004f, 0x00000036, 0x000500aa, 0x0000001d, 0x0000003a, 0x0000002f, 0x00000009, 0x000600a9, 0x00000006, 0x0000003b, 0x0000003a, 0x00000034, 0x00000009, 0x000500c5, 0x00000006, 0x0000003d, 0x00000038, 0x0000003b, 0x00050080, 0x00000006, 0x00000040, 0x0000004e, 0x0000003f, 0x000200f9, 0x0000000c, 0x000200f8, 0x0000000e, 0x00060041, 0x0000002d, 0x00000045, 0x00000044, 0x00000019, 0x00000019, 0x000700f1, 0x00000006, 0x00000047, 0x00000045, 0x00000013, 0x00000009, 0x0000004f, 0x00060041, 0x0000002d, 0x00000048, 0x00000044, 0x00000019, 0x0000003f, 0x000500c7, 0x00000006, 0x0000004a, 0x00000050, 0x00000013, 0x000700ea, 0x00000006, 0x0000004b, 0x00000048, 0x00000013, 0x00000009, 0x0000004a, 0x000100fd, 0x00010038];

/// A tile mapping given to a queue after a list waits for the list's work to be done on the
/// card before it changes what the card reads: a long program reads a reserved buffer's tile
/// (mapped to a heap of ones) while the next UpdateTileMappings maps the tile to a heap of twos.
/// Direct3D orders the two on the queue: the program reads only ones.
#[test]
fn a_tile_mapping_after_a_list_waits_for_the_lists_reads() {
    unsafe {
        let dev = device();
        if !dev.card().sparse() {
            return println!("skipped: {} binds no sparse memory", dev.card().name());
        }
        const TILE: u64 = 0x1_0000;
        let root = root(&dev, &[constants(0, 4), root_view(D3D12_ROOT_PARAMETER_TYPE_SRV, 3), root_view(D3D12_ROOT_PARAMETER_TYPE_UAV, 4)], &[]);
        let cs: Vec<u8> = SPIN_READS.iter().flat_map(|w| w.to_le_bytes()).collect();
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: ManuallyDrop::new(Some(root.clone())), CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr() as _, BytecodeLength: cs.len() }, ..Default::default() };
        let pipeline: ID3D12PipelineState = dev.CreateComputePipelineState(&desc).unwrap();
        drop(ManuallyDrop::into_inner(desc.pRootSignature));
        let mut rig = Rig::new(&dev);
        let mut r: Option<ID3D12Resource> = None;
        dev.CreateReservedResource(&buffer_of(TILE, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COMMON, None, &mut r).unwrap();
        let reserved = r.unwrap();
        let heap = |word: u32| {
            let mut h: Option<ID3D12Heap> = None;
            dev.CreateHeap(&D3D12_HEAP_DESC { SizeInBytes: TILE, Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, Alignment: 0, Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS }, &mut h).unwrap();
            let h = h.unwrap();
            let mut placed: Option<ID3D12Resource> = None;
            dev.CreatePlacedResource(&h, 0, &buffer_of(TILE, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COMMON, None, &mut placed).unwrap();
            (h, placed.unwrap(), uploaded(&dev, &vec![word; (TILE / 4) as usize]))
        };
        let (ones, ones_buf, ones_up) = heap(1);
        let (twos, twos_buf, twos_up) = heap(2);
        rig.list.CopyBufferRegion(&ones_buf, 0, &ones_up, 0, TILE);
        rig.list.CopyBufferRegion(&twos_buf, 0, &twos_up, 0, TILE);
        rig.run();
        let (start, size, offset, count) = (D3D12_TILED_RESOURCE_COORDINATE::default(), D3D12_TILE_REGION_SIZE { NumTiles: 1, ..Default::default() }, 0u32, 1u32);
        rig.queue.UpdateTileMappings(&reserved, 1, Some(&start), Some(&size), &ones, 1, None, Some(&offset), Some(&count), D3D12_TILE_MAPPING_FLAG_NONE);
        let mut out: Option<ID3D12Resource> = None;
        dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &buffer_of(256, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, None, &mut out).unwrap();
        let out = out.unwrap();
        let list = &rig.list;
        let v = list.vtable();
        (v.SetComputeRootSignature)(list.as_raw(), root.as_raw());
        list.SetPipelineState(&pipeline);
        (v.SetComputeRoot32BitConstants)(list.as_raw(), 0, 1, [4_000_000u32].as_ptr() as _, 0);
        (v.SetComputeRootShaderResourceView)(list.as_raw(), 1, reserved.GetGPUVirtualAddress());
        (v.SetComputeRootUnorderedAccessView)(list.as_raw(), 2, out.GetGPUVirtualAddress());
        (v.Dispatch)(list.as_raw(), 1, 1, 1);
        list.Close().unwrap();
        let t = std::time::Instant::now();
        rig.queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
        rig.queue.UpdateTileMappings(&reserved, 1, Some(&start), Some(&size), &twos, 1, None, Some(&offset), Some(&count), D3D12_TILE_MAPPING_FLAG_NONE);
        rig.signalled += 1;
        rig.queue.Signal(&rig.fence, rig.signalled).unwrap();
        rig.fence.SetEventOnCompletion(rig.signalled, rig.event).unwrap();
        assert_eq!(WaitForSingleObject(rig.event, 30_000), WAIT_OBJECT_0, "the card finished the list");
        let took = t.elapsed();
        dev.GetDeviceRemovedReason().unwrap();
        rig.allocator.Reset().unwrap();
        rig.list.Reset(&rig.allocator, None).unwrap();
        let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, 256);
        rig.list.ResourceBarrier(&[transition(&out, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        rig.list.CopyBufferRegion(&back, 0, &out, 0, 8);
        rig.run();
        let mut p = std::ptr::null_mut();
        back.Map(0, None, Some(&mut p)).unwrap();
        let seen = std::slice::from_raw_parts(p as *const u32, 2);
        println!("the program and the mapping after it took {took:?}; seen {seen:?}");
        assert_eq!(seen[0], 0, "on {}: the program read only the ones it was given (bit 0: a two read, the mapping changed under it; bit 1: a zero) in {took:?}", dev.card().name());
    }
}

/// A screen's worth of samples of reserved textures whose tiles are mapped to a heap (the game's
/// streamed ones once their mapping has reached the card: one tile, all in the mip tail) reads
/// what the heap holds and the card goes on.
#[test]
fn a_screen_of_samples_of_a_mapped_reserved_texture_reads_the_heap_and_the_card_goes_on() {
    unsafe {
        let dev = device();
        if !dev.card().sparse() {
            return println!("skipped: {} binds no sparse memory", dev.card().name());
        }
        let root = root(&dev, &[constants(0, 4), root_view(D3D12_ROOT_PARAMETER_TYPE_UAV, 4)], &[]);
        let cs: Vec<u8> = FLOOD_SAMPLES.iter().flat_map(|w| w.to_le_bytes()).collect();
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: ManuallyDrop::new(Some(root.clone())), CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr() as _, BytecodeLength: cs.len() }, ..Default::default() };
        let pipeline: ID3D12PipelineState = dev.CreateComputePipelineState(&desc).unwrap();
        drop(ManuallyDrop::into_inner(desc.pRootSignature));
        let (views, start) = visible(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 16);
        let (samplers, sstart) = visible(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, 4);
        dev.CreateSampler(&D3D12_SAMPLER_DESC { Filter: D3D12_FILTER(0x55), AddressU: D3D12_TEXTURE_ADDRESS_MODE(1), AddressV: D3D12_TEXTURE_ADDRESS_MODE(1), AddressW: D3D12_TEXTURE_ADDRESS_MODE(1), MaxAnisotropy: 16, MaxLOD: 1000.0, ..Default::default() }, slot(sstart, 0));
        let mut heap: Option<ID3D12Heap> = None;
        dev.CreateHeap(&D3D12_HEAP_DESC { SizeInBytes: 16 << 16, Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, Alignment: 0, Flags: D3D12_HEAP_FLAG_DENY_BUFFERS | D3D12_HEAP_FLAG_DENY_RT_DS_TEXTURES }, &mut heap).unwrap();
        let heap = heap.unwrap();
        let rig = Rig::new(&dev);
        let mut pictures = Vec::new();
        // Made as stream makes them: castable to every format of their size class (gfx's
        // castable_formats), and filled by a copy after the mapping.
        let bc1: &[i32] = &[70, 71, 72, 79, 80, 81];
        let bc7: &[i32] = &[73, 74, 75, 76, 77, 78, 82, 83, 84, 94, 95, 96, 97, 98, 99];
        let mut rig = rig;
        for (i, (w, h, levels, format, cast)) in [(256u64, 256u32, 7u16, 71, bc1), (128, 256, 6, 98, bc7), (1024, 512, 8, 72, bc1)].into_iter().enumerate() {
            let tdesc = D3D12_RESOURCE_DESC { Layout: D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE, ..super::graphics::texture_of(w, h, 1, levels, format, D3D12_RESOURCE_FLAG_NONE) };
            let cast: Vec<DXGI_FORMAT> = cast.iter().map(|&f| DXGI_FORMAT(f)).collect();
            let mut r: Option<ID3D12Resource> = None;
            dev.cast::<ID3D12Device10>().unwrap().CreateReservedResource2(&tdesc, D3D12_BARRIER_LAYOUT_COMMON, None, None, Some(&cast), &mut r).unwrap();
            let r = r.unwrap();
            let mut tiles = 0u32;
            dev.GetResourceTiling(&r, Some(&mut tiles), None, None, None, 0, std::ptr::null_mut());
            let (at, size) = (D3D12_TILED_RESOURCE_COORDINATE::default(), D3D12_TILE_REGION_SIZE { NumTiles: tiles, ..Default::default() });
            rig.queue.UpdateTileMappings(&r, 1, Some(&at), Some(&size), &heap, 1, None, Some(&(i as u32 * 6)), Some(&tiles), D3D12_TILE_MAPPING_FLAG_NONE);
            // Every level copied in from an upload buffer of ones.
            let ones = uploaded(&dev, &vec![u32::MAX; 1 << 16]);
            for level in 0..levels as u32 {
                let (lw, lh) = ((w as u32 >> level).max(1), (h >> level).max(1));
                let (bw, bh) = (lw.div_ceil(4), lh.div_ceil(4));
                let bytes = if format == 98 { 16 } else { 8 };
                let pitch = (bw * bytes).next_multiple_of(256);
                let fp = D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: 0, Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT(format), Width: bw * 4, Height: bh * 4, Depth: 1, RowPitch: pitch } };
                if (pitch * bh) as usize <= 4 << 16 {
                    rig.list.CopyTextureRegion(&super::graphics::indexed(&r, level), 0, 0, 0, &super::graphics::placed(&ones, fp), None);
                }
            }
            rig.run();
            dev.GetDeviceRemovedReason().unwrap_or_else(|e| panic!("on {}, picture {i}: the card was lost at its copy ({})", dev.card().name(), e.message()));
            dev.CreateShaderResourceView(&r, None, slot(start, i));
            pictures.push(r);
        }
        for picture in 0..3u32 {
            let mut rig = Rig::new(&dev);
            let mut out: Option<ID3D12Resource> = None;
            dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &buffer_of(256, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, None, &mut out).unwrap();
            let out = out.unwrap();
            let list = &rig.list;
            let v = list.vtable();
            (v.SetDescriptorHeaps)(list.as_raw(), 2, [views.as_raw(), samplers.as_raw()].as_ptr());
            (v.SetComputeRootSignature)(list.as_raw(), root.as_raw());
            list.SetPipelineState(&pipeline);
            (v.SetComputeRoot32BitConstants)(list.as_raw(), 0, 2, [picture, 0].as_ptr() as _, 0);
            (v.SetComputeRootUnorderedAccessView)(list.as_raw(), 1, out.GetGPUVirtualAddress());
            for _ in 0..8 {
                (v.Dispatch)(list.as_raw(), 64, 64, 1);
            }
            let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, 256);
            list.ResourceBarrier(&[transition(&out, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            list.CopyBufferRegion(&back, 0, &out, 0, 8);
            let t = std::time::Instant::now();
            rig.run();
            let took = t.elapsed();
            dev.GetDeviceRemovedReason().unwrap_or_else(|e| panic!("on {}, picture {picture}: the card was lost ({}) after {took:?}", dev.card().name(), e.message()));
            let mut p = std::ptr::null_mut();
            back.Map(0, None, Some(&mut p)).unwrap();
            assert_eq!(std::slice::from_raw_parts(p as *const u32, 2)[1], 8 * 512 * 512, "on {}, picture {picture}: every lane sampled", dev.card().name());
            assert!(took < std::time::Duration::from_secs(1), "picture {picture}: the card ran the program at once (no queue reset): {took:?}");
        }
    }
}

/// A program's sampling of a reserved texture's unmapped tiles reads zeros, as Direct3D's read
/// of a NULL tile does, and the card goes on: level 0 of a texture none of whose tiles is mapped
/// (two by two tiles), and a texture all in its mip tail with the tail unmapped. Each sample
/// goes through a heap's view, as the game's do.
#[test]
fn a_sample_of_a_reserved_textures_unmapped_tiles_reads_zero_and_the_card_goes_on() {
    unsafe {
        let dev = device();
        if !dev.card().sparse() {
            return println!("skipped: {} binds no sparse memory", dev.card().name());
        }
        for (w, levels, format, layers, what) in [
            (256u64, 1u16, RGBA8, 1u16, "level 0 of 2x2 unmapped tiles"),
            (64, 1, RGBA8, 1, "a texture all in its unmapped mip tail"),
            (256, 0, RGBA8, 1, "every level, the tail too, none mapped"),
            (1024, 0, 71, 1, "BC1, every level"),
            (1024, 0, 98, 1, "BC7, every level"),
            (512, 0, 41, 1, "R32_FLOAT, every level"),
            (512, 1, RGBA8, 4, "an array of four slices"),
        ] {
            let desc = D3D12_RESOURCE_DESC { Layout: D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE, ..super::graphics::texture_of(w, w as u32, layers, levels, format, D3D12_RESOURCE_FLAG_NONE) };
            let mut r: Option<ID3D12Resource> = None;
            if let Err(e) = dev.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, None, &mut r) {
                println!("{what}: no such reserved texture here ({})", e.message());
                continue;
            }
            let picture = r.unwrap();
            let t = std::time::Instant::now();
            let red = sampled_red(&dev, &picture);
            let fetched = read_red(&dev, &picture, true);
            let took = t.elapsed();
            assert_eq!(fetched, 0, "on {}, {what}: an unmapped tile fetches as zero", dev.card().name());
            dev.GetDeviceRemovedReason().unwrap_or_else(|e| panic!("on {}, {what}: the card was lost ({}) after {took:?}", dev.card().name(), e.message()));
            assert_eq!(red, 0, "on {}, {what}: an unmapped tile samples as zero", dev.card().name());
            assert!(took < std::time::Duration::from_secs(1), "{what}: the card ran the program at once (no queue reset): {took:?}");
        }
        // Made castable, as stream's are, and read through a view of another format of its size.
        for (w, format, view, what) in [(256u64, RGBA8, 41, "RGBA8 read as R32_FLOAT"), (512, 71, 71, "BC1 castable, read as itself")] {
            let desc = D3D12_RESOURCE_DESC1 { Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D, Width: w, Height: w as u32, DepthOrArraySize: 1, MipLevels: 0, Format: DXGI_FORMAT(format), SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Layout: D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE, ..Default::default() };
            let cast = [DXGI_FORMAT(view), DXGI_FORMAT(format)];
            let mut r: Option<ID3D12Resource> = None;
            if let Err(e) = dev.cast::<ID3D12Device10>().unwrap().CreateReservedResource2(&D3D12_RESOURCE_DESC { Dimension: desc.Dimension, Alignment: 0, Width: desc.Width, Height: desc.Height, DepthOrArraySize: 1, MipLevels: 0, Format: desc.Format, SampleDesc: desc.SampleDesc, Layout: desc.Layout, Flags: D3D12_RESOURCE_FLAG_NONE }, D3D12_BARRIER_LAYOUT_COMMON, None, None, Some(&cast), &mut r) {
                println!("{what}: not made here ({})", e.message());
                continue;
            }
            let picture = r.unwrap();
            for fetch in [false, true] {
                let red = read_red_as(&dev, &picture, fetch, Some(view));
                dev.GetDeviceRemovedReason().unwrap_or_else(|e| panic!("on {}, {what} (fetch {fetch}): the card was lost ({})", dev.card().name(), e.message()));
                assert_eq!(red, 0, "{what}");
            }
        }
        // Tiles mapped, sampled, then unmapped again (the streaming's give-back) and sampled.
        let desc = D3D12_RESOURCE_DESC { Layout: D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE, ..super::graphics::texture_of(256, 256, 1, 0, RGBA8, D3D12_RESOURCE_FLAG_NONE) };
        let mut r: Option<ID3D12Resource> = None;
        dev.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, None, &mut r).unwrap();
        let reserved = r.unwrap();
        let mut tiles = 0u32;
        dev.GetResourceTiling(&reserved, Some(&mut tiles), None, None, None, 0, std::ptr::null_mut());
        let mut heap: Option<ID3D12Heap> = None;
        dev.CreateHeap(&D3D12_HEAP_DESC { SizeInBytes: tiles as u64 * 0x1_0000, Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, Alignment: 0, Flags: D3D12_HEAP_FLAG_DENY_BUFFERS | D3D12_HEAP_FLAG_DENY_RT_DS_TEXTURES }, &mut heap).unwrap();
        let heap = heap.unwrap();
        let rig = Rig::new(&dev);
        let (at, size) = (D3D12_TILED_RESOURCE_COORDINATE::default(), D3D12_TILE_REGION_SIZE { NumTiles: tiles, ..Default::default() });
        rig.queue.UpdateTileMappings(&reserved, 1, Some(&at), Some(&size), &heap, 1, None, Some(&0), Some(&tiles), D3D12_TILE_MAPPING_FLAG_NONE);
        let _ = sampled_red(&dev, &reserved);
        dev.GetDeviceRemovedReason().unwrap();
        let null = D3D12_TILE_RANGE_FLAG_NULL;
        rig.queue.UpdateTileMappings(&reserved, 1, None, None, None::<&ID3D12Heap>, 1, Some(&null), None, None, D3D12_TILE_MAPPING_FLAG_NONE);
        drop(heap);
        let t = std::time::Instant::now();
        let red = sampled_red(&dev, &reserved);
        dev.GetDeviceRemovedReason().unwrap_or_else(|e| panic!("on {}, tiles unmapped after use: the card was lost ({}) after {:?}", dev.card().name(), e.message(), t.elapsed()));
        assert_eq!(red, 0, "tiles unmapped after use sample as zero");
    }
}

/// A compute program (glslangValidator -V, Vulkan 1.3) of 64 threads, each sampling `n` times
/// (user data dword 2) the picture at view heap slot `t` (dword 0) with the sampler at slot `s`
/// (dword 1), over the picture, and writing what it summed plus one to a root UAV (u4):
/// `layout(local_size_x = 64) in; layout(set = 0, binding = 0) uniform C { uvec4 c[1]; } user;
/// layout(set = 1, binding = 4) restrict writeonly buffer U { uint u[]; } dst;
/// layout(set = 2, binding = 2) uniform texture2D pics[]; layout(set = 3, binding = 0) uniform
/// sampler samps[]; void main() { uint n = user.c[0].z; float acc = 0.0; for (uint i = 0u; i < n;
/// i++) { vec2 uv = vec2(float((gl_GlobalInvocationID.x * 7u + i * 13u) & 1023u),
/// float((i * 31u + gl_GlobalInvocationID.x) & 1023u)) / 1024.0; acc +=
/// textureLod(sampler2D(pics[user.c[0].x], samps[user.c[0].y]), uv, 0.0).r; }
/// dst.u[gl_GlobalInvocationID.x] = uint(acc) + 1u; }`
const SAMPLES_MANY: &[u32] = &[0x07230203, 0x00010600, 0x0008000b, 0x0000006c, 0x00000000, 0x00020011, 0x00000001, 0x00020011, 0x000014b6, 0x0006000b, 0x00000001, 0x4c534c47, 0x6474732e, 0x3035342e, 0x00000000, 0x0003000e, 0x00000000, 0x00000001, 0x000a000f, 0x00000005, 0x00000004, 0x6e69616d, 0x00000000, 0x0000000e, 0x00000029, 0x00000045, 0x0000004e, 0x00000062, 0x00060010, 0x00000004, 0x00000011, 0x00000040, 0x00000001, 0x00000001, 0x00030003, 0x00000002, 0x000001c2, 0x00080004, 0x455f4c47, 0x6e5f5458, 0x6e756e6f, 0x726f6669, 0x75715f6d, 0x66696c61, 0x00726569, 0x00040005, 0x00000004, 0x6e69616d, 0x00000000, 0x00030005, 0x00000008, 0x0000006e, 0x00030005, 0x0000000c, 0x00000043, 0x00040006, 0x0000000c, 0x00000000, 0x00000063, 0x00040005, 0x0000000e, 0x72657375, 0x00000000, 0x00030005, 0x00000017, 0x00636361, 0x00030005, 0x00000019, 0x00000069, 0x00030005, 0x00000026, 0x00007675, 0x00080005, 0x00000029, 0x475f6c67, 0x61626f6c, 0x766e496c, 0x7461636f, 0x496e6f69, 0x00000044, 0x00040005, 0x00000045, 0x73636970, 0x00000000, 0x00040005, 0x0000004e, 0x706d6173, 0x00000073, 0x00030005, 0x00000060, 0x00000055, 0x00040006, 0x00000060, 0x00000000, 0x00000075, 0x00030005, 0x00000062, 0x00747364, 0x00040047, 0x0000000b, 0x00000006, 0x00000010, 0x00030047, 0x0000000c, 0x00000002, 0x00050048, 0x0000000c, 0x00000000, 0x00000023, 0x00000000, 0x00040047, 0x0000000e, 0x00000021, 0x00000000, 0x00040047, 0x0000000e, 0x00000022, 0x00000000, 0x00040047, 0x00000029, 0x0000000b, 0x0000001c, 0x00040047, 0x00000045, 0x00000021, 0x00000002, 0x00040047, 0x00000045, 0x00000022, 0x00000002, 0x00040047, 0x0000004e, 0x00000021, 0x00000000, 0x00040047, 0x0000004e, 0x00000022, 0x00000003, 0x00040047, 0x0000005f, 0x00000006, 0x00000004, 0x00030047, 0x00000060, 0x00000002, 0x00040048, 0x00000060, 0x00000000, 0x00000013, 0x00040048, 0x00000060, 0x00000000, 0x00000019, 0x00050048, 0x00000060, 0x00000000, 0x00000023, 0x00000000, 0x00030047, 0x00000062, 0x00000013, 0x00030047, 0x00000062, 0x00000019, 0x00040047, 0x00000062, 0x00000021, 0x00000004, 0x00040047, 0x00000062, 0x00000022, 0x00000001, 0x00020013, 0x00000002, 0x00030021, 0x00000003, 0x00000002, 0x00040015, 0x00000006, 0x00000020, 0x00000000, 0x00040020, 0x00000007, 0x00000007, 0x00000006, 0x00040017, 0x00000009, 0x00000006, 0x00000004, 0x0004002b, 0x00000006, 0x0000000a, 0x00000001, 0x0004001c, 0x0000000b, 0x00000009, 0x0000000a, 0x0003001e, 0x0000000c, 0x0000000b, 0x00040020, 0x0000000d, 0x00000002, 0x0000000c, 0x0004003b, 0x0000000d, 0x0000000e, 0x00000002, 0x00040015, 0x0000000f, 0x00000020, 0x00000001, 0x0004002b, 0x0000000f, 0x00000010, 0x00000000, 0x0004002b, 0x00000006, 0x00000011, 0x00000002, 0x00040020, 0x00000012, 0x00000002, 0x00000006, 0x00030016, 0x00000015, 0x00000020, 0x00040020, 0x00000016, 0x00000007, 0x00000015, 0x0004002b, 0x00000015, 0x00000018, 0x00000000, 0x0004002b, 0x00000006, 0x0000001a, 0x00000000, 0x00020014, 0x00000022, 0x00040017, 0x00000024, 0x00000015, 0x00000002, 0x00040020, 0x00000025, 0x00000007, 0x00000024, 0x00040017, 0x00000027, 0x00000006, 0x00000003, 0x00040020, 0x00000028, 0x00000001, 0x00000027, 0x0004003b, 0x00000028, 0x00000029, 0x00000001, 0x00040020, 0x0000002a, 0x00000001, 0x00000006, 0x0004002b, 0x00000006, 0x0000002d, 0x00000007, 0x0004002b, 0x00000006, 0x00000030, 0x0000000d, 0x0004002b, 0x00000006, 0x00000033, 0x000003ff, 0x0004002b, 0x00000006, 0x00000037, 0x0000001f, 0x0004002b, 0x00000015, 0x0000003f, 0x44800000, 0x00090019, 0x00000042, 0x00000015, 0x00000001, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0x00000000, 0x0003001d, 0x00000043, 0x00000042, 0x00040020, 0x00000044, 0x00000000, 0x00000043, 0x0004003b, 0x00000044, 0x00000045, 0x00000000, 0x00040020, 0x00000048, 0x00000000, 0x00000042, 0x0002001a, 0x0000004b, 0x0003001d, 0x0000004c, 0x0000004b, 0x00040020, 0x0000004d, 0x00000000, 0x0000004c, 0x0004003b, 0x0000004d, 0x0000004e, 0x00000000, 0x00040020, 0x00000051, 0x00000000, 0x0000004b, 0x0003001b, 0x00000054, 0x00000042, 0x00040017, 0x00000057, 0x00000015, 0x00000004, 0x0004002b, 0x0000000f, 0x0000005d, 0x00000001, 0x0003001d, 0x0000005f, 0x00000006, 0x0003001e, 0x00000060, 0x0000005f, 0x00040020, 0x00000061, 0x0000000c, 0x00000060, 0x0004003b, 0x00000061, 0x00000062, 0x0000000c, 0x00040020, 0x00000068, 0x0000000c, 0x00000006, 0x0004002b, 0x00000006, 0x0000006a, 0x00000040, 0x0006002c, 0x00000027, 0x0000006b, 0x0000006a, 0x0000000a, 0x0000000a, 0x00050036, 0x00000002, 0x00000004, 0x00000000, 0x00000003, 0x000200f8, 0x00000005, 0x0004003b, 0x00000007, 0x00000008, 0x00000007, 0x0004003b, 0x00000016, 0x00000017, 0x00000007, 0x0004003b, 0x00000007, 0x00000019, 0x00000007, 0x0004003b, 0x00000025, 0x00000026, 0x00000007, 0x00070041, 0x00000012, 0x00000013, 0x0000000e, 0x00000010, 0x00000010, 0x00000011, 0x0004003d, 0x00000006, 0x00000014, 0x00000013, 0x0003003e, 0x00000008, 0x00000014, 0x0003003e, 0x00000017, 0x00000018, 0x0003003e, 0x00000019, 0x0000001a, 0x000200f9, 0x0000001b, 0x000200f8, 0x0000001b, 0x000400f6, 0x0000001d, 0x0000001e, 0x00000000, 0x000200f9, 0x0000001f, 0x000200f8, 0x0000001f, 0x0004003d, 0x00000006, 0x00000020, 0x00000019, 0x0004003d, 0x00000006, 0x00000021, 0x00000008, 0x000500b0, 0x00000022, 0x00000023, 0x00000020, 0x00000021, 0x000400fa, 0x00000023, 0x0000001c, 0x0000001d, 0x000200f8, 0x0000001c, 0x00050041, 0x0000002a, 0x0000002b, 0x00000029, 0x0000001a, 0x0004003d, 0x00000006, 0x0000002c, 0x0000002b, 0x00050084, 0x00000006, 0x0000002e, 0x0000002c, 0x0000002d, 0x0004003d, 0x00000006, 0x0000002f, 0x00000019, 0x00050084, 0x00000006, 0x00000031, 0x0000002f, 0x00000030, 0x00050080, 0x00000006, 0x00000032, 0x0000002e, 0x00000031, 0x000500c7, 0x00000006, 0x00000034, 0x00000032, 0x00000033, 0x00040070, 0x00000015, 0x00000035, 0x00000034, 0x0004003d, 0x00000006, 0x00000036, 0x00000019, 0x00050084, 0x00000006, 0x00000038, 0x00000036, 0x00000037, 0x00050041, 0x0000002a, 0x00000039, 0x00000029, 0x0000001a, 0x0004003d, 0x00000006, 0x0000003a, 0x00000039, 0x00050080, 0x00000006, 0x0000003b, 0x00000038, 0x0000003a, 0x000500c7, 0x00000006, 0x0000003c, 0x0000003b, 0x00000033, 0x00040070, 0x00000015, 0x0000003d, 0x0000003c, 0x00050050, 0x00000024, 0x0000003e, 0x00000035, 0x0000003d, 0x00050050, 0x00000024, 0x00000040, 0x0000003f, 0x0000003f, 0x00050088, 0x00000024, 0x00000041, 0x0000003e, 0x00000040, 0x0003003e, 0x00000026, 0x00000041, 0x00070041, 0x00000012, 0x00000046, 0x0000000e, 0x00000010, 0x00000010, 0x0000001a, 0x0004003d, 0x00000006, 0x00000047, 0x00000046, 0x00050041, 0x00000048, 0x00000049, 0x00000045, 0x00000047, 0x0004003d, 0x00000042, 0x0000004a, 0x00000049, 0x00070041, 0x00000012, 0x0000004f, 0x0000000e, 0x00000010, 0x00000010, 0x0000000a, 0x0004003d, 0x00000006, 0x00000050, 0x0000004f, 0x00050041, 0x00000051, 0x00000052, 0x0000004e, 0x00000050, 0x0004003d, 0x0000004b, 0x00000053, 0x00000052, 0x00050056, 0x00000054, 0x00000055, 0x0000004a, 0x00000053, 0x0004003d, 0x00000024, 0x00000056, 0x00000026, 0x00070058, 0x00000057, 0x00000058, 0x00000055, 0x00000056, 0x00000002, 0x00000018, 0x00050051, 0x00000015, 0x00000059, 0x00000058, 0x00000000, 0x0004003d, 0x00000015, 0x0000005a, 0x00000017, 0x00050081, 0x00000015, 0x0000005b, 0x0000005a, 0x00000059, 0x0003003e, 0x00000017, 0x0000005b, 0x000200f9, 0x0000001e, 0x000200f8, 0x0000001e, 0x0004003d, 0x00000006, 0x0000005c, 0x00000019, 0x00050080, 0x00000006, 0x0000005e, 0x0000005c, 0x0000005d, 0x0003003e, 0x00000019, 0x0000005e, 0x000200f9, 0x0000001b, 0x000200f8, 0x0000001d, 0x00050041, 0x0000002a, 0x00000063, 0x00000029, 0x0000001a, 0x0004003d, 0x00000006, 0x00000064, 0x00000063, 0x0004003d, 0x00000015, 0x00000065, 0x00000017, 0x0004006d, 0x00000006, 0x00000066, 0x00000065, 0x00050080, 0x00000006, 0x00000067, 0x00000066, 0x0000000a, 0x00060041, 0x00000068, 0x00000069, 0x00000062, 0x00000010, 0x00000064, 0x0003003e, 0x00000069, 0x00000067, 0x000100fd, 0x00010038];

/// A slot of a shader-visible heap given a view of a reserved texture made while a list already
/// given to the card reads that slot (the game's streaming does this: a material's slot is given
/// its new texture while the frame that samples it runs on the card, as the console allows): the
/// list reads it with no fault, and the card goes on. The texture is all mip tail, its tail
/// mapped on another queue as stream maps one. The list samples the slot for most of a second;
/// the texture is made, mapped and shown in the slot about a tenth of a second in.
#[test]
#[ignore = "can take the card down (a fault, a queue reset); alone: cargo test -p facade --offline --lib a_slot_given_a_reserved_texture_made_while_a_list_reads_it -- --ignored --test-threads=1"]
fn a_slot_given_a_reserved_texture_made_while_a_list_reads_it_faults_nothing() {
    unsafe {
        let dev = device();
        if !dev.card().sparse() {
            return println!("skipped: {} binds no sparse memory", dev.card().name());
        }
        let has_fault = |when: &str| match dev.card().fault() {
            Some((f, at)) if !at.is_empty() => Some(format!("{when}: {f}")),
            _ => None,
        };
        assert_eq!(has_fault("before the test"), None, "no fault recorded before");
        let root = root(&dev, &[constants(0, 4), root_view(D3D12_ROOT_PARAMETER_TYPE_SRV, 3), root_view(D3D12_ROOT_PARAMETER_TYPE_UAV, 4)], &[]);
        let cs: &[u8] = std::slice::from_raw_parts(SAMPLES_MANY.as_ptr() as *const u8, SAMPLES_MANY.len() * 4);
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: ManuallyDrop::new(Some(root.clone())), CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr() as _, BytecodeLength: cs.len() }, ..Default::default() };
        let pipeline: ID3D12PipelineState = dev.CreateComputePipelineState(&desc).unwrap();
        drop(ManuallyDrop::into_inner(desc.pRootSignature));
        let (views, start) = visible(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 16);
        let first = texture(&dev, &texture_of(64, 64, 1, 1, RGBA8, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
        dev.CreateShaderResourceView(&first, None, slot(start, 7));
        let (samplers, sstart) = visible(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, 4);
        dev.CreateSampler(&D3D12_SAMPLER_DESC { Filter: D3D12_FILTER(0), AddressU: D3D12_TEXTURE_ADDRESS_MODE(3), AddressV: D3D12_TEXTURE_ADDRESS_MODE(3), AddressW: D3D12_TEXTURE_ADDRESS_MODE(3), MaxLOD: 1000.0, ..Default::default() }, slot(sstart, 2));
        let mut out: Option<ID3D12Resource> = None;
        dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &buffer_of(4 << 20, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, None, &mut out).unwrap();
        let out = out.unwrap();
        const GROUPS: u32 = 1024;
        let mut rig = Rig::new(&dev);
        let record = |rig: &Rig, n: u32| {
            let list = &rig.list;
            let v = list.vtable();
            (v.SetDescriptorHeaps)(list.as_raw(), 2, [views.as_raw(), samplers.as_raw()].as_ptr());
            (v.SetComputeRootSignature)(list.as_raw(), root.as_raw());
            list.SetPipelineState(&pipeline);
            (v.SetComputeRoot32BitConstants)(list.as_raw(), 0, 4, [7u32, 2, n, 0].as_ptr() as _, 0);
            (v.SetComputeRootUnorderedAccessView)(list.as_raw(), 2, out.GetGPUVirtualAddress());
            (v.Dispatch)(list.as_raw(), GROUPS, 1, 1);
        };
        // The heap the tail is mapped from and the queue that maps it, made before.
        let mut heap: Option<ID3D12Heap> = None;
        dev.CreateHeap(&D3D12_HEAP_DESC { SizeInBytes: 4 << 16, Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, Alignment: 0, Flags: D3D12_HEAP_FLAG_DENY_BUFFERS | D3D12_HEAP_FLAG_DENY_RT_DS_TEXTURES }, &mut heap).unwrap();
        let heap = heap.unwrap();
        let other = Rig::new(&dev);
        // How long a sample loop takes here: the list is 120 dispatches of about 5 ms each, and
        // those after the texture is shown read the slot anew.
        let probe = 200_000u32;
        record(&rig, probe);
        let t = std::time::Instant::now();
        rig.run();
        let per = t.elapsed().as_secs_f64() / probe as f64;
        let n = ((0.005 / per) as u32).clamp(1000, 50_000_000);
        for _ in 0..120 {
            record(&rig, n);
            let b = D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, ..Default::default() };
            rig.list.ResourceBarrier(&[b]);
        }
        rig.list.Close().unwrap();
        let begun = std::time::Instant::now();
        rig.queue.ExecuteCommandLists(&[Some(rig.list.cast().unwrap())]);
        rig.signalled += 1;
        rig.queue.Signal(&rig.fence, rig.signalled).unwrap();
        // While it runs: a reserved texture made, its tail mapped on another queue, and shown in
        // the slot the list samples.
        std::thread::sleep(std::time::Duration::from_millis(100));
        let desc = D3D12_RESOURCE_DESC { Layout: D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE, ..texture_of(128, 256, 1, 0, 98, D3D12_RESOURCE_FLAG_NONE) };
        let mut r: Option<ID3D12Resource> = None;
        dev.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, None, &mut r).unwrap();
        let reserved = r.unwrap();
        let mut tiles = 0u32;
        dev.GetResourceTiling(&reserved, Some(&mut tiles), None, None, None, 0, std::ptr::null_mut());
        let (at, size) = (D3D12_TILED_RESOURCE_COORDINATE::default(), D3D12_TILE_REGION_SIZE { NumTiles: tiles, ..Default::default() });
        other.queue.UpdateTileMappings(&reserved, 1, Some(&at), Some(&size), &heap, 1, None, Some(&0), Some(&tiles), D3D12_TILE_MAPPING_FLAG_NONE);
        dev.CreateShaderResourceView(&reserved, None, slot(start, 7));
        let shown = begun.elapsed();
        rig.fence.SetEventOnCompletion(rig.signalled, rig.event).unwrap();
        assert_eq!(WaitForSingleObject(rig.event, 30_000), WAIT_OBJECT_0, "the card finished the list");
        let took = begun.elapsed();
        let r = std::sync::atomic::Ordering::Relaxed;
        println!("on {}: {n} samples a lane a dispatch, the list ran {took:?}, the texture shown {shown:?} in (address map settles {}, {} us)", dev.card().name(), vk::SETTLES.load(r), vk::SETTLE_US.load(r));
        dev.GetDeviceRemovedReason().unwrap_or_else(|e| panic!("on {}: the card was lost ({}) after {took:?}", dev.card().name(), e.message()));
        assert!(shown < took, "the texture was shown while the list ran ({shown:?} of {took:?})");
        assert_eq!(has_fault("after the list"), None, "the list's reads of the slot made no fault");
        assert!(took < std::time::Duration::from_millis(1900), "the list ran at once, its waves not stopped ({took:?})");
    }
}

/// The red (0 to 255) the compute program samples at the middle of `picture`'s level 0,
/// through a shader-visible heap's view and a point sampler.
unsafe fn sampled_red(dev: &ID3D12Device, picture: &ID3D12Resource) -> u32 {
    unsafe { read_red(dev, picture, false) }
}

/// `sampled_red`, or with `fetch` the red of texel (0, 0) fetched (`compute_program_reading`).
unsafe fn read_red(dev: &ID3D12Device, picture: &ID3D12Resource, fetch: bool) -> u32 {
    unsafe { read_red_as(dev, picture, fetch, None) }
}

/// `read_red` through a view in `format` (None: the picture's own, every level).
unsafe fn read_red_as(dev: &ID3D12Device, picture: &ID3D12Resource, fetch: bool, format: Option<i32>) -> u32 {
    unsafe {
        let mut rig = Rig::new(dev);
        let root = root(dev, &[constants(0, 4), root_view(D3D12_ROOT_PARAMETER_TYPE_SRV, 3), root_view(D3D12_ROOT_PARAMETER_TYPE_UAV, 4)], &[]);
        let cs = compute_program_reading(fetch);
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: ManuallyDrop::new(Some(root.clone())), CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr() as _, BytecodeLength: cs.len() }, ..Default::default() };
        let pipeline: ID3D12PipelineState = dev.CreateComputePipelineState(&desc).unwrap();
        drop(ManuallyDrop::into_inner(desc.pRootSignature));
        let data = uploaded(dev, &[9, 9, 9, 9, 1000, 9]);
        let (views, start) = visible(dev, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 16);
        let raw_view = D3D12_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT(39), ViewDimension: D3D12_SRV_DIMENSION(1), Shader4ComponentMapping: 0x1688, Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D12_BUFFER_SRV { FirstElement: 4, NumElements: 2, StructureByteStride: 0, Flags: D3D12_BUFFER_SRV_FLAGS(1) } } };
        dev.CreateShaderResourceView(&data, Some(&raw_view), slot(start, 5));
        match format {
            None => dev.CreateShaderResourceView(picture, None, slot(start, 7)),
            Some(f) => {
                let v = D3D12_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT(f), ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D, Shader4ComponentMapping: 0x1688, Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: u32::MAX, PlaneSlice: 0, ResourceMinLODClamp: 0.0 } } };
                dev.CreateShaderResourceView(picture, Some(&v), slot(start, 7))
            }
        }
        let (samplers, sstart) = visible(dev, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, 4);
        dev.CreateSampler(&D3D12_SAMPLER_DESC { Filter: D3D12_FILTER(0), AddressU: D3D12_TEXTURE_ADDRESS_MODE(3), AddressV: D3D12_TEXTURE_ADDRESS_MODE(3), AddressW: D3D12_TEXTURE_ADDRESS_MODE(3), MaxLOD: 1000.0, ..Default::default() }, slot(sstart, 2));
        let indices = uploaded(dev, &[5, 7, 2, 0]);
        let mut out: Option<ID3D12Resource> = None;
        dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &buffer_of(256, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, None, &mut out).unwrap();
        let out = out.unwrap();
        let list = &rig.list;
        let v = list.vtable();
        (v.SetDescriptorHeaps)(list.as_raw(), 2, [views.as_raw(), samplers.as_raw()].as_ptr());
        (v.SetComputeRootSignature)(list.as_raw(), root.as_raw());
        list.SetPipelineState(&pipeline);
        (v.SetComputeRoot32BitConstants)(list.as_raw(), 0, 1, [234u32].as_ptr() as _, 0);
        (v.SetComputeRootShaderResourceView)(list.as_raw(), 1, indices.GetGPUVirtualAddress());
        (v.SetComputeRootUnorderedAccessView)(list.as_raw(), 2, out.GetGPUVirtualAddress());
        (v.Dispatch)(list.as_raw(), 1, 1, 1);
        let back = committed(dev, D3D12_HEAP_TYPE_READBACK, 256);
        list.ResourceBarrier(&[transition(&out, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        list.CopyBufferRegion(&back, 0, &out, 0, 8);
        rig.run();
        let mut p = std::ptr::null_mut();
        back.Map(0, None, Some(&mut p)).unwrap();
        let words = std::slice::from_raw_parts(p as *const u32, 2);
        assert_eq!(words[0], 1234, "the program ran");
        words[1]
    }
}

/// A compute program (glslc -O, Vulkan 1.3) of 64 threads, each writing the subgroup size it
/// runs in to a root UAV (u4):
/// `layout(local_size_x = 64) in; layout(set = 1, binding = 4) restrict writeonly buffer U
/// { uint u[]; } dst; void main() { dst.u[gl_LocalInvocationIndex] = gl_SubgroupSize; }`
const WAVE_SIZE: &[u32] = &[0x07230203, 0x00010600, 0x000d000b, 0x00000014, 0x00000000, 0x00020011, 0x00000001, 0x00020011, 0x0000003d, 0x0006000b, 0x00000001, 0x4c534c47, 0x6474732e, 0x3035342e, 0x00000000, 0x0003000e, 0x00000000, 0x00000001, 0x0008000f, 0x00000005, 0x00000004, 0x6e69616d, 0x00000000, 0x0000000a, 0x0000000e, 0x00000010, 0x00060010, 0x00000004, 0x00000011, 0x00000040, 0x00000001, 0x00000001, 0x00040047, 0x00000007, 0x00000006, 0x00000004, 0x00030047, 0x00000008, 0x00000002, 0x00040048, 0x00000008, 0x00000000, 0x00000013, 0x00040048, 0x00000008, 0x00000000, 0x00000019, 0x00050048, 0x00000008, 0x00000000, 0x00000023, 0x00000000, 0x00030047, 0x0000000a, 0x00000013, 0x00030047, 0x0000000a, 0x00000019, 0x00040047, 0x0000000a, 0x00000021, 0x00000004, 0x00040047, 0x0000000a, 0x00000022, 0x00000001, 0x00040047, 0x0000000e, 0x0000000b, 0x0000001d, 0x00030047, 0x00000010, 0x00000000, 0x00040047, 0x00000010, 0x0000000b, 0x00000024, 0x00030047, 0x00000011, 0x00000000, 0x00020013, 0x00000002, 0x00030021, 0x00000003, 0x00000002, 0x00040015, 0x00000006, 0x00000020, 0x00000000, 0x0003001d, 0x00000007, 0x00000006, 0x0003001e, 0x00000008, 0x00000007, 0x00040020, 0x00000009, 0x0000000c, 0x00000008, 0x0004003b, 0x00000009, 0x0000000a, 0x0000000c, 0x00040015, 0x0000000b, 0x00000020, 0x00000001, 0x0004002b, 0x0000000b, 0x0000000c, 0x00000000, 0x00040020, 0x0000000d, 0x00000001, 0x00000006, 0x0004003b, 0x0000000d, 0x0000000e, 0x00000001, 0x0004003b, 0x0000000d, 0x00000010, 0x00000001, 0x00040020, 0x00000012, 0x0000000c, 0x00000006, 0x00050036, 0x00000002, 0x00000004, 0x00000000, 0x00000003, 0x000200f8, 0x00000005, 0x0004003d, 0x00000006, 0x0000000f, 0x0000000e, 0x0004003d, 0x00000006, 0x00000011, 0x00000010, 0x00060041, 0x00000012, 0x00000013, 0x0000000a, 0x0000000c, 0x0000000f, 0x0003003e, 0x00000013, 0x00000011, 0x000100fd, 0x00010038];

/// Programs run in waves of 32 lanes: the translator lowers the console's wave operations for a
/// host whose waves are 32 lanes (the cache's `max_wave=32`), and a program that declares its
/// wave size in DXIL (`WaveSize(32)`) has no such declaration in SPIR-V, so the wave size is the
/// pipeline's to fix (VK_EXT_subgroup_size_control, Vulkan 1.3). A card that reports 64-lane
/// subgroups (AMD) otherwise runs them 64 wide: a lane read, ballot or prefix of the console's
/// 32-lane code then spans two of its waves. Every thread of a 64-thread group reads 32.
#[test]
fn programs_run_in_waves_of_32_lanes() {
    unsafe {
        let dev = device();
        let card = dev.card();
        if !(card.facts().min_subgroup_size..=card.facts().max_subgroup_size).contains(&32) {
            return println!("skipped: {} has no 32-lane subgroups", card.name());
        }
        let mut rig = Rig::new(&dev);
        let root = root(&dev, &[root_view(D3D12_ROOT_PARAMETER_TYPE_UAV, 4)], &[]);
        let cs: Vec<u8> = WAVE_SIZE.iter().flat_map(|w| w.to_le_bytes()).collect();
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: ManuallyDrop::new(Some(root.clone())), CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr() as _, BytecodeLength: cs.len() }, ..Default::default() };
        let pipeline: ID3D12PipelineState = dev.CreateComputePipelineState(&desc).unwrap();
        drop(ManuallyDrop::into_inner(desc.pRootSignature));
        let mut out: Option<ID3D12Resource> = None;
        dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &buffer_of(256, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, None, &mut out).unwrap();
        let out = out.unwrap();
        let list = &rig.list;
        let v = list.vtable();
        (v.SetComputeRootSignature)(list.as_raw(), root.as_raw());
        list.SetPipelineState(&pipeline);
        (v.SetComputeRootUnorderedAccessView)(list.as_raw(), 0, out.GetGPUVirtualAddress());
        (v.Dispatch)(list.as_raw(), 1, 1, 1);
        let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, 256);
        list.ResourceBarrier(&[transition(&out, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        list.CopyBufferRegion(&back, 0, &out, 0, 256);
        rig.run();
        let mut p = std::ptr::null_mut();
        back.Map(0, None, Some(&mut p)).unwrap();
        assert_eq!(std::slice::from_raw_parts(p as *const u32, 64), [32u32; 64], "on {}: the subgroup size each thread ran in", card.name());
    }
}

/// A typed buffer view may start at any whole texel, as Direct3D's do (an R16 view at its
/// second element is at byte 2): with Vulkan 1.3's texel buffer alignment the card takes a
/// texel buffer at a texel's size where that is under its alignment (AMD: 4 bytes). Both an
/// R16_UINT and an R8_UINT view at their second element are made, read only and written.
#[test]
fn typed_buffer_views_start_at_any_texel() {
    unsafe {
        let dev = device();
        let card = dev.card();
        if !card.enabled().texel_buffer_alignment || !card.facts().texel_alignment.iter().all(|a| a.1) {
            return println!("skipped: {} has no single-texel alignment for typed buffers", card.name());
        }
        let data = uploaded(&dev, &[1, 2, 3, 4]);
        let mut rw: Option<ID3D12Resource> = None;
        dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &buffer_of(256, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, None, &mut rw).unwrap();
        let rw = rw.unwrap();
        let (_heap, start) = visible(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 8);
        for (i, format) in [57, 62].into_iter().enumerate() {
            let srv = D3D12_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT(format), ViewDimension: D3D12_SRV_DIMENSION(1), Shader4ComponentMapping: 0x1688, Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D12_BUFFER_SRV { FirstElement: 1, NumElements: 3, StructureByteStride: 0, Flags: D3D12_BUFFER_SRV_FLAGS(0) } } };
            dev.CreateShaderResourceView(&data, Some(&srv), slot(start, 2 * i));
            let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC { Format: DXGI_FORMAT(format), ViewDimension: D3D12_UAV_DIMENSION(1), Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 { Buffer: D3D12_BUFFER_UAV { FirstElement: 1, NumElements: 3, ..Default::default() } } };
            dev.CreateUnorderedAccessView(&rw, None, Some(&uav), slot(start, 2 * i + 1));
            for k in [2 * i, 2 * i + 1] {
                let record = crate::descriptors::read(slot(start, k)).expect("a record");
                match crate::views::descriptor(&record) {
                    Ok(Some(crate::views::Descriptor::Texel(..))) => {}
                    other => panic!("format {format}, slot {k}: {:?}", other.map(|d| d.is_some())),
                }
            }
        }
    }
}

/// A typed buffer view goes once no shader-visible slot has shown it for two sweeps (one kept
/// until its buffer went was a leak: 1.63 million views at second 450, run t-final): a slot's view
/// replaced, the view is dead after the sweeps, and a copy of a record that still keeps its
/// descriptor (a CPU-only heap's, as gfx's view cache's) makes it again; a view still shown stays.
#[test]
fn a_typed_buffer_view_shown_nowhere_goes_and_a_copy_makes_it_again() {
    use crate::views::{texel_live, texel_sweep, Descriptor};
    // Every write made, those held for the card's address map too.
    let flush_batches = || crate::views::flush_held(false);
    unsafe {
        let dev = device();
        let data = uploaded(&dev, &[1, 2, 3, 4, 5, 6, 7, 8]);
        let ty = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let (_heap, start) = visible(&dev, ty, 4);
        let cpu: ID3D12DescriptorHeap = dev.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: ty, NumDescriptors: 2, Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE, NodeMask: 0 }).unwrap();
        let staged = cpu.GetCPUDescriptorHandleForHeapStart();
        // R32_UINT views at elements 1 and 2.
        let typed = |first: u64| D3D12_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT(42), ViewDimension: D3D12_SRV_DIMENSION(1), Shader4ComponentMapping: 0x1688, Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D12_BUFFER_SRV { FirstElement: first, NumElements: 3, StructureByteStride: 0, Flags: D3D12_BUFFER_SRV_FLAGS(0) } } };
        dev.CreateShaderResourceView(&data, Some(&typed(1)), staged);
        dev.CopyDescriptorsSimple(1, slot(start, 0), staged, ty);
        dev.CreateShaderResourceView(&data, Some(&typed(2)), slot(start, 1));
        flush_batches();
        let id_at = |k: usize| match crate::descriptors::made_at(slot(start, k)) {
            Some(Descriptor::Texel(_, _, id)) => id,
            other => panic!("slot {k}: {other:?}"),
        };
        let (first, second) = (id_at(0), id_at(1));
        assert!(texel_live(first) && texel_live(second));
        // Slot 0 shows a null view now: its typed view is shown nowhere.
        dev.CreateShaderResourceView(None, Some(&typed(1)), slot(start, 0));
        flush_batches();
        for _ in 0..3 {
            texel_sweep();
        }
        assert!(!texel_live(first), "a view shown nowhere for two sweeps goes");
        assert!(texel_live(second), "a view a slot shows stays");
        // The staged record keeps the descriptor of the view that went: a copy makes it again.
        dev.CopyDescriptorsSimple(1, slot(start, 2), staged, ty);
        flush_batches();
        let again = id_at(2);
        assert!(again != first && texel_live(again), "the copy made the view again ({again:#x}, the one that went {first:#x})");
        assert!(matches!(crate::descriptors::made_at(staged), Some(Descriptor::Texel(_, _, id)) if id == again), "the staged record keeps the new one");
    }
}

/// The list of where a resource is shown is kept short (each slot's notes in turn, the slots
/// showing another resource now taken out), and a slot that showed it, then others, then it
/// again is still found: made null when the resource goes, and a slot that shows another now is
/// left as it is.
#[test]
fn a_slot_showing_a_resource_again_after_many_others_is_made_null_when_it_goes() {
    use crate::views::Descriptor;
    unsafe {
        let dev = device();
        let ty = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let (_heap, start) = visible(&dev, ty, 2);
        let raw = D3D12_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT(1), ViewDimension: D3D12_SRV_DIMENSION(1), Shader4ComponentMapping: 0x1688, Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D12_BUFFER_SRV { FirstElement: 0, NumElements: 4, StructureByteStride: 0, Flags: D3D12_BUFFER_SRV_FLAGS(1) } } };
        let (a, b) = (uploaded(&dev, &[1; 4]), uploaded(&dev, &[2; 4]));
        // Slot 0 shows a and b in turn, many times (each a note), and a at the end; slot 1 shows a, then b.
        for k in 0..200 {
            dev.CreateShaderResourceView(if k % 2 == 0 { &b } else { &a }, Some(&raw), slot(start, 0));
        }
        dev.CreateShaderResourceView(&a, Some(&raw), slot(start, 1));
        dev.CreateShaderResourceView(&b, Some(&raw), slot(start, 1));
        crate::views::flush_held(false);
        assert!(matches!(crate::descriptors::made_at(slot(start, 0)), Some(Descriptor::Buffer(..))));
        drop(a);
        crate::views::flush_held(false);
        assert!(matches!(crate::descriptors::made_at(slot(start, 0)), Some(Descriptor::Null(_))), "the slot showing a when it went: null ({:?})", crate::descriptors::made_at(slot(start, 0)));
        assert!(matches!(crate::descriptors::made_at(slot(start, 1)), Some(Descriptor::Buffer(..))), "the slot showing b: as it was");
    }
}

/// A shader-visible slot showing a view of a resource that is then let go is given the null
/// descriptor: a program that reads it afterwards reads zeros (not memory the resource's
/// address went on to), and the card goes on.
#[test]
fn a_slot_showing_a_view_of_a_resource_let_go_reads_zero() {
    unsafe {
        let dev = device();
        let mut rig = Rig::new(&dev);
        let root = root(&dev, &[constants(0, 4), root_view(D3D12_ROOT_PARAMETER_TYPE_SRV, 3), root_view(D3D12_ROOT_PARAMETER_TYPE_UAV, 4)], &[]);
        let cs = compute_program();
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: ManuallyDrop::new(Some(root.clone())), CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr() as _, BytecodeLength: cs.len() }, ..Default::default() };
        let pipeline: ID3D12PipelineState = dev.CreateComputePipelineState(&desc).unwrap();
        drop(ManuallyDrop::into_inner(desc.pRootSignature));
        let (views, start) = visible(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 16);
        let raw_view = D3D12_SHADER_RESOURCE_VIEW_DESC { Format: DXGI_FORMAT(39), ViewDimension: D3D12_SRV_DIMENSION(1), Shader4ComponentMapping: 0x1688, Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: D3D12_BUFFER_SRV { FirstElement: 4, NumElements: 2, StructureByteStride: 0, Flags: D3D12_BUFFER_SRV_FLAGS(1) } } };
        let (_cpu, cpu) = heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 4);
        {
            let data = uploaded(&dev, &[9, 9, 9, 9, 1000, 9]);
            dev.CreateShaderResourceView(&data, Some(&raw_view), slot(cpu, 1));
            dev.CopyDescriptorsSimple(1, slot(start, 5), slot(cpu, 1), D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            assert!(matches!(crate::descriptors::made_at(slot(start, 5)), Some(crate::views::Descriptor::Buffer(..))));
        }
        // The buffer is gone: the slot shows the null view of its kind.
        assert!(matches!(crate::descriptors::made_at(slot(start, 5)), Some(crate::views::Descriptor::Null(_))), "the slot shows the null view of its kind");
        let picture = texture(&dev, &texture_of(1, 1, 1, 1, RGBA8, D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
        dev.CreateShaderResourceView(&picture, None, slot(start, 7));
        let (samplers, sstart) = visible(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER, 4);
        dev.CreateSampler(&D3D12_SAMPLER_DESC { Filter: D3D12_FILTER(0), AddressU: D3D12_TEXTURE_ADDRESS_MODE(3), AddressV: D3D12_TEXTURE_ADDRESS_MODE(3), AddressW: D3D12_TEXTURE_ADDRESS_MODE(3), MaxLOD: 1000.0, ..Default::default() }, slot(sstart, 2));
        let indices = uploaded(&dev, &[5, 7, 2, 0]);
        let mut out: Option<ID3D12Resource> = None;
        dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &buffer_of(256, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_UNORDERED_ACCESS, None, &mut out).unwrap();
        let out = out.unwrap();
        let list = &rig.list;
        let v = list.vtable();
        (v.SetDescriptorHeaps)(list.as_raw(), 2, [views.as_raw(), samplers.as_raw()].as_ptr());
        (v.SetComputeRootSignature)(list.as_raw(), root.as_raw());
        list.SetPipelineState(&pipeline);
        (v.SetComputeRoot32BitConstants)(list.as_raw(), 0, 1, [234u32].as_ptr() as _, 0);
        (v.SetComputeRootShaderResourceView)(list.as_raw(), 1, indices.GetGPUVirtualAddress());
        (v.SetComputeRootUnorderedAccessView)(list.as_raw(), 2, out.GetGPUVirtualAddress());
        (v.Dispatch)(list.as_raw(), 1, 1, 1);
        let back = committed(&dev, D3D12_HEAP_TYPE_READBACK, 256);
        list.ResourceBarrier(&[transition(&out, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        list.CopyBufferRegion(&back, 0, &out, 0, 8);
        rig.run();
        let mut p = std::ptr::null_mut();
        back.Map(0, None, Some(&mut p)).unwrap();
        assert_eq!(*(p as *const u32), 234, "on {}: the slot of the view of a buffer that went reads zero (+ the constant)", dev.card().name());
    }
}

/// What a pipeline refuses: DXIL programs (E_NOTIMPL, by name), a program whose resources the
/// root signature does not give (E_NOTIMPL, with the place), no root signature (E_INVALIDARG).
#[test]
fn a_pipeline_of_dxil_or_of_programs_its_root_does_not_bind_is_refused() {
    unsafe {
        let dev = device();
        let fake = *b"DXBC0123456789abcdef............";
        let root_none = D3D12_COMPUTE_PIPELINE_STATE_DESC { CS: D3D12_SHADER_BYTECODE { pShaderBytecode: fake.as_ptr() as _, BytecodeLength: fake.len() }, ..Default::default() };
        assert_eq!(dev.CreateComputePipelineState::<ID3D12PipelineState>(&root_none).unwrap_err().code(), E_INVALIDARG);
        let r = root(&dev, &[constants(0, 4)], &[]);
        let dxil = D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: ManuallyDrop::new(Some(r.clone())), ..root_none };
        let e = dev.CreateComputePipelineState::<ID3D12PipelineState>(&dxil).unwrap_err();
        assert!(e.code() == E_NOTIMPL && e.message().contains("DXIL"), "{e}");
        drop(ManuallyDrop::into_inner(dxil.pRootSignature));
        // The compute program reads root views b/t/u 3 and 4: a root of constants only gives none.
        let cs = compute_program();
        let short = D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: ManuallyDrop::new(Some(r.clone())), CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr() as _, BytecodeLength: cs.len() }, ..Default::default() };
        let e = dev.CreateComputePipelineState::<ID3D12PipelineState>(&short).unwrap_err();
        assert!(e.code() == E_NOTIMPL && e.message().contains("(set 1, binding 3)"), "{e}");
        drop(ManuallyDrop::into_inner(short.pRootSignature));
    }
}

/// The mesh program: one group writes one triangle over the top-left half (Direct3D's clip
/// space), its vertices' `out.COLOR0` (location 3) green, opaque.
fn mesh_program() -> Vec<u8> {
    let mut a = Asm::new();
    let (main, pos, indices, col) = (a.id(), a.id(), a.id(), a.id());
    let (void, fn_t, float, uint, v4f, v3u, c0, c1, c2, c3, arr3, arr1, p_pos, p_idx, p_v4, p_v3u, f0, f1, fm1) = (a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id(), a.id());
    a.op(CAPABILITY, &[1]);
    a.op(CAPABILITY, &[5283]);
    a.op_str(10, &[], "SPV_EXT_mesh_shader", &[]);
    a.op(MEMORY_MODEL, &[0, 1]);
    a.op_str(ENTRY_POINT, &[5365, main], "main", &[pos, indices, col]);
    a.op(EXECUTION_MODE, &[main, 17, 1, 1, 1]);
    a.op(EXECUTION_MODE, &[main, 26, 3]);
    a.op(EXECUTION_MODE, &[main, 5270, 1]);
    a.op(EXECUTION_MODE, &[main, 5298]);
    a.op_str(NAME, &[col], "out.COLOR0", &[]);
    a.op(DECORATE, &[pos, BUILTIN, 0]);
    a.op(DECORATE, &[indices, BUILTIN, 5296]);
    a.op(DECORATE, &[col, LOCATION, 3]);
    a.op(TYPE_VOID, &[void]);
    a.op(TYPE_FUNCTION, &[fn_t, void]);
    a.op(TYPE_FLOAT, &[float, 32]);
    a.op(TYPE_INT, &[uint, 32, 0]);
    a.op(TYPE_VECTOR, &[v4f, float, 4]);
    a.op(TYPE_VECTOR, &[v3u, uint, 3]);
    a.op(CONSTANT, &[uint, c0, 0]);
    a.op(CONSTANT, &[uint, c1, 1]);
    a.op(CONSTANT, &[uint, c2, 2]);
    a.op(CONSTANT, &[uint, c3, 3]);
    a.op(CONSTANT, &[float, f0, 0]);
    a.op(CONSTANT, &[float, f1, 1.0f32.to_bits()]);
    a.op(CONSTANT, &[float, fm1, (-1.0f32).to_bits()]);
    a.op(TYPE_ARRAY, &[arr3, v4f, c3]);
    a.op(TYPE_ARRAY, &[arr1, v3u, c1]);
    a.op(TYPE_POINTER, &[p_pos, OUTPUT, arr3]);
    a.op(TYPE_POINTER, &[p_idx, OUTPUT, arr1]);
    a.op(TYPE_POINTER, &[p_v4, OUTPUT, v4f]);
    a.op(TYPE_POINTER, &[p_v3u, OUTPUT, v3u]);
    a.op(VARIABLE, &[p_pos, pos, OUTPUT]);
    a.op(VARIABLE, &[p_idx, indices, OUTPUT]);
    a.op(VARIABLE, &[p_pos, col, OUTPUT]);
    a.op(FUNCTION, &[void, main, 0, fn_t]);
    let l = a.id();
    a.op(LABEL, &[l]);
    a.op(5295, &[c3, c1]);
    let green = a.id();
    a.op(COMPOSITE_CONSTRUCT, &[v4f, green, f0, f1, f0, f1]);
    for (i, (ci, x, y)) in [(c0, fm1, f1), (c1, f1, f1), (c2, fm1, fm1)].into_iter().enumerate() {
        let (v, pp, cp) = (a.id(), a.id(), a.id());
        let _ = i;
        a.op(COMPOSITE_CONSTRUCT, &[v4f, v, x, y, f0, f1]);
        a.op(ACCESS_CHAIN, &[p_v4, pp, pos, ci]);
        a.op(STORE, &[pp, v]);
        a.op(ACCESS_CHAIN, &[p_v4, cp, col, ci]);
        a.op(STORE, &[cp, green]);
    }
    let (tri, ip) = (a.id(), a.id());
    a.op(COMPOSITE_CONSTRUCT, &[v3u, tri, c0, c1, c2]);
    a.op(ACCESS_CHAIN, &[p_v3u, ip, indices, c0]);
    a.op(STORE, &[ip, tri]);
    a.op(RETURN, &[]);
    a.op(FUNCTION_END, &[]);
    a.bytes()
}

/// A mesh pipeline (a mesh program and the pixel program, its input linked to the mesh
/// program's output by semantic) drawn by DispatchMesh: the triangle is where Direct3D puts it.
#[test]
fn a_mesh_pipeline_draws_a_triangle_by_dispatch_mesh() {
    unsafe {
        let dev = device();
        if !dev.card().enabled().mesh {
            panic!("{} has no mesh programs (VK_EXT_mesh_shader): this test needs a card that has them", dev.card().name());
        }
        let mut rig = Rig::new(&dev);
        let root = root(&dev, &[constants(0, 4)], &[]);
        let (ms, ps) = (mesh_program(), pixel_program());
        let mut s = Stream(Vec::new());
        s.put(0, &root.as_raw());
        s.put(25, &D3D12_SHADER_BYTECODE { pShaderBytecode: ms.as_ptr() as _, BytecodeLength: ms.len() });
        s.put(2, &D3D12_SHADER_BYTECODE { pShaderBytecode: ps.as_ptr() as _, BytecodeLength: ps.len() });
        let mut blend = D3D12_BLEND_DESC::default();
        blend.RenderTarget[0].RenderTargetWriteMask = 0xf;
        s.put(8, &blend);
        s.put(9, &u32::MAX);
        s.put(10, &D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE(3), CullMode: D3D12_CULL_MODE(1), DepthClipEnable: true.into(), ..Default::default() });
        let mut formats = D3D12_RT_FORMAT_ARRAY { NumRenderTargets: 1, ..Default::default() };
        formats.RTFormats[0] = DXGI_FORMAT(RGBA8);
        s.put(15, &formats);
        let dev2: ID3D12Device2 = dev.cast().unwrap();
        let pipeline: ID3D12PipelineState = dev2.CreatePipelineState(&D3D12_PIPELINE_STATE_STREAM_DESC { SizeInBytes: s.0.len(), pPipelineStateSubobjectStream: s.0.as_mut_ptr() as _ }).unwrap();
        let target = texture(&dev, &texture_of(8, 8, 1, 1, RGBA8, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET), D3D12_RESOURCE_STATE_RENDER_TARGET);
        let (_rtvs, rtv) = heap_of(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, 1);
        dev.CreateRenderTargetView(&target, None, rtv);
        rig.list.ClearRenderTargetView(rtv, &[0.0, 0.0, 1.0, 1.0], None);
        let list = &rig.list;
        let v = list.vtable();
        (v.SetGraphicsRootSignature)(list.as_raw(), root.as_raw());
        list.SetPipelineState(&pipeline);
        (v.SetGraphicsRoot32BitConstant)(list.as_raw(), 0, 1.0f32.to_bits(), 0);
        list.RSSetViewports(&[D3D12_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: 8.0, Height: 8.0, MinDepth: 0.0, MaxDepth: 1.0 }]);
        list.RSSetScissorRects(&[RECT { left: 0, top: 0, right: 8, bottom: 8 }]);
        (v.OMSetRenderTargets)(list.as_raw(), 1, &rtv, false.into(), std::ptr::null());
        let l6: ID3D12GraphicsCommandList6 = list.cast().unwrap();
        (l6.vtable().DispatchMesh)(l6.as_raw(), 1, 1, 1);
        let (pixels, _) = rig.read(&target, 0, D3D12_RESOURCE_STATE_RENDER_TARGET);
        let at = |x: usize, y: usize| &pixels[(y * 8 + x) * 4..][..4];
        assert_eq!((at(0, 0), at(5, 1), at(6, 6)), (&[0, 255, 0, 255][..], &[0, 255, 0, 255][..], &[0, 0, 255, 255][..]), "on {}: {pixels:?}", dev.card().name());
    }
}

/// A storage view of R32G32_UINT (Direct3D's form of a 64-bit integer view) on a picture that
/// programs may write is R64_UINT, the form the contract's 64-bit texture atomics read (set 2,
/// binding 128 + shape), where the card has 64-bit image atomics; its sampled view stays
/// R32G32_UINT; and the view is written into a shader-visible heap without a fault.
#[test]
fn a_64_bit_integer_storage_view_is_r64_where_the_card_has_64_bit_image_atomics() {
    use vk::ash::vk as raw;
    unsafe {
        let dev = device();
        let picture = texture(&dev, &texture_of(4, 4, 1, 1, 17, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS), D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
        let t = picture.texture().unwrap();
        let ask = |usage| crate::views::ViewAsk { format: DXGI_FORMAT(17), ty: raw::ImageViewType::TYPE_2D, level: 0, levels: 1, layer: 0, layers: 1, plane: 0, mapping: 0x1688, usage };
        let (_, storage) = crate::views::image_view(t, ask(raw::ImageUsageFlags::STORAGE)).unwrap();
        let (_, sampled) = crate::views::image_view(t, ask(raw::ImageUsageFlags::SAMPLED)).unwrap();
        let has = dev.card().enabled().image_int64_atomics && dev.card().format_properties(raw::Format::R64_UINT).optimal_tiling_features.contains(raw::FormatFeatureFlags::STORAGE_IMAGE_ATOMIC);
        assert_eq!((storage, sampled), (if has { raw::Format::R64_UINT } else { raw::Format::R32G32_UINT }, raw::Format::R32G32_UINT), "on {}", dev.card().name());
        let (_views, start) = visible(&dev, D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, 4);
        let before = crate::views::TALLY.not_made.load(std::sync::atomic::Ordering::Relaxed);
        dev.CreateUnorderedAccessView(&picture, None::<&ID3D12Resource>, None, slot(start, 1));
        assert_eq!(crate::views::TALLY.not_made.load(std::sync::atomic::Ordering::Relaxed), before);
    }
}
