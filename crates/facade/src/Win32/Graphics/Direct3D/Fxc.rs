//! `windows::Win32::Graphics::Direct3D::Fxc`: the old HLSL compiler (d3dcompiler_47.dll), by
//! name. It is a file of Windows code, and none of it is written for Linux.

use super::{ID3DBlob, ID3DInclude, D3D_SHADER_MACRO};
use crate::core::{Error, Param, Result, PCSTR};
use std::ffi::c_void;

/// Not yet written for Linux: nothing is compiled, `ppcode` and `pperrormsgs` are left as
/// they were and the answer is E_NOTIMPL. (Only the graphics crate's own tests compile HLSL
/// this way; the runtime's programs come from its shader crates.)
pub unsafe fn D3DCompile<P2, P4, P5, P6>(_psrcdata: *const c_void, _srcdatasize: usize, _psourcename: P2, _pdefines: Option<*const D3D_SHADER_MACRO>, _pinclude: P4, _pentrypoint: P5, _ptarget: P6, _flags1: u32, _flags2: u32, _ppcode: *mut Option<ID3DBlob>, _pperrormsgs: Option<*mut Option<ID3DBlob>>) -> Result<()>
where
    P2: Param<PCSTR>,
    P4: Param<ID3DInclude>,
    P5: Param<PCSTR>,
    P6: Param<PCSTR>,
{
    Err(Error::not_for_linux("D3DCompile"))
}
