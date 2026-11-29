//! Command signatures: what one command of an ExecuteIndirect reads from its argument buffer.
//! A signature is a description and nothing on the card: Vulkan's indirect draws and
//! dispatches take their layout at the call, so the signature is kept as given, checked as
//! Direct3D checks it, for ExecuteIndirect to read once draws and dispatches are written over
//! Vulkan (ExecuteIndirect itself is NOT YET WRITTEN: it needs pipelines).

use crate::core::{Error, Result};
use crate::Win32::Foundation::E_INVALIDARG;
use crate::Win32::Graphics::Direct3D12::*;

/// A command signature: the bytes from one command to the next, its arguments in order, and
/// the root signature its root arguments are for (None when it changes no root argument and
/// none was given). Read by this crate's tests until ExecuteIndirect is written.
#[derive(Clone)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) struct Signature {
    pub stride: u32,
    pub arguments: Vec<D3D12_INDIRECT_ARGUMENT_DESC>,
    pub root: Option<ID3D12RootSignature>,
}

/// The bytes one argument of type `ty` takes in a command (Direct3D's argument structures:
/// D3D12_DRAW_ARGUMENTS 16, D3D12_DRAW_INDEXED_ARGUMENTS 20, D3D12_DISPATCH_ARGUMENTS 12, a
/// vertex or index buffer view 16, each 32-bit constant 4, a root view's address 8,
/// D3D12_DISPATCH_RAYS_DESC 104, D3D12_DISPATCH_MESH_ARGUMENTS 12, an incrementing constant 4);
/// None for a type Direct3D has not.
fn size_of_argument(a: &D3D12_INDIRECT_ARGUMENT_DESC) -> Option<u32> {
    Some(match a.Type.0 {
        0 => 16,
        1 => 20,
        2 => 12,
        3 | 4 => 16,
        5 => 4 * unsafe { a.Anonymous.Constant.Num32BitValuesToSet },
        6..=8 => 8,
        9 => 104,
        10 => 12,
        11 => 4,
        _ => return None,
    })
}

/// The root parameter an argument sets, for the types that set one (constants, root views,
/// an incrementing constant).
fn root_parameter(a: &D3D12_INDIRECT_ARGUMENT_DESC) -> Option<u32> {
    unsafe {
        match a.Type.0 {
            5 => Some(a.Anonymous.Constant.RootParameterIndex),
            6 => Some(a.Anonymous.ConstantBufferView.RootParameterIndex),
            7 => Some(a.Anonymous.ShaderResourceView.RootParameterIndex),
            8 => Some(a.Anonymous.UnorderedAccessView.RootParameterIndex),
            11 => Some(a.Anonymous.IncrementingConstant.RootParameterIndex),
            _ => None,
        }
    }
}

/// CreateCommandSignature's checks, as Direct3D makes them (E_INVALIDARG with the reason): a
/// description with arguments, each of a type Direct3D has; at most one draw, dispatch,
/// ray dispatch or mesh dispatch, and that one last; a vertex buffer slot under 32; a stride
/// on 4 bytes and at least as long as the arguments; a root signature where an argument sets
/// a root argument, with that parameter in it; one node.
///
/// # Safety
/// `desc`'s argument array must be as long as its count says.
pub(crate) unsafe fn described(desc: Option<&D3D12_COMMAND_SIGNATURE_DESC>, root: Option<ID3D12RootSignature>) -> Result<Signature> {
    let bad = |why: String| Error::new(E_INVALIDARG, format!("CreateCommandSignature: {why}"));
    let Some(d) = desc else { return Err(bad("no description".into())) };
    if d.NumArgumentDescs == 0 || d.pArgumentDescs.is_null() {
        return Err(bad("no arguments".into()));
    }
    if d.NodeMask > 1 {
        return Err(bad(format!("node mask {:#x} names a node this one card has not", d.NodeMask)));
    }
    let arguments = unsafe { std::slice::from_raw_parts(d.pArgumentDescs, d.NumArgumentDescs as usize) }.to_vec();
    let mut bytes = 0u32;
    for (i, a) in arguments.iter().enumerate() {
        let size = size_of_argument(a).ok_or_else(|| bad(format!("argument {i} has type {}, none Direct3D has", a.Type.0)))?;
        bytes += size;
        let call = matches!(a.Type.0, 0 | 1 | 2 | 9 | 10);
        if call && i + 1 != arguments.len() {
            return Err(bad(format!("argument {i} (type {}) draws or dispatches and is not the last", a.Type.0)));
        }
        if a.Type.0 == 3 && unsafe { a.Anonymous.VertexBuffer.Slot } >= 32 {
            return Err(bad(format!("argument {i} names vertex buffer slot {}", unsafe { a.Anonymous.VertexBuffer.Slot })));
        }
        if let Some(p) = root_parameter(a) {
            let Some(r) = &root else { return Err(bad(format!("argument {i} sets root parameter {p} and no root signature is given"))) };
            let n = r.signature().parameters.len() as u32;
            if p >= n {
                return Err(bad(format!("argument {i} sets root parameter {p} of a root signature of {n}")));
            }
        }
    }
    if d.ByteStride % 4 != 0 || d.ByteStride < bytes {
        return Err(bad(format!("a stride of {} bytes for arguments of {bytes}", d.ByteStride)));
    }
    Ok(Signature { stride: d.ByteStride, arguments, root })
}
