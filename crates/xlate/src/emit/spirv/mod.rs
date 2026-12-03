//! SPIR-V for Vulkan from the same translation as the DXIL: the second output of the engine,
//! for the native Linux host, which has no Direct3D 12 to give DXIL to.
//!
//! Where it attaches: [`super::shader::Shader::finish`], after the module's clean-up and before
//! its bitcode is written. There the whole program is in hand in one form: the function's
//! blocks (`bitcode::Module`: LLVM-style instructions and `dx.op` calls), the signatures
//! (`Shader::inputs`, `outputs`), the resources it reads (the handles its calls make; the
//! user-data size, the root views, the immediate samplers), the thread group, the stage. That
//! is the narrowest place everything above the DXIL writer has been done (decoding, the IR,
//! structurisation, resource tracking, lowering, the clean-up) and nothing DXIL-specific yet
//! (bitcode, metadata, the container parts). [`body`] reads the module and writes SPIR-V
//! ([`words`]); [`cfg`] lays the blocks out as SPIR-V's structured control flow. The DXIL path
//! is not changed by any of this: the conversion only reads the module, and runs only when a
//! caller asks for SPIR-V ([`with_spirv`]).
//!
//! What the host binds for a SPIR-V program (the Vulkan form of the `.bind` contract, top of
//! `emit/mod.rs`; the same `.bind` file serves both):
//!
//! | DXIL (space, register)             | Vulkan                                                          |
//! |------------------------------------|-----------------------------------------------------------------|
//! | user data `b0, space 0`            | set 0 binding 0: uniform buffer, `uvec4 rows[n]`, n = `user_dwords` / 4 |
//! | static sampler `s<n>, space 0`     | set 0 binding 1 + n: sampler (immutable, from the `.bind` `sampler` line) |
//! | root CBV `b<i>, space 1`           | set 1 binding i: uniform buffer of 4096 rows (64 KiB)           |
//! | root SRV `t<i>, space 1`           | set 1 binding i: storage buffer, read-only, `uint dwords[]`     |
//! | root UAV `u<i>, space 1`           | set 1 binding i: storage buffer, `uint dwords[]`                |
//! | view heap (`ResourceDescriptorHeap`)| set 2, one binding per kind of view, each an array indexed by the title's heap index |
//! | sampler heap                       | set 3 binding 0: array of samplers, the title's index           |
//! | (texture atomics)                  | set 2 binding 112 + shape: R32_UINT storage images              |
//! | (64-bit texture atomics)           | set 2 binding 128 + shape: R64_UINT storage images              |
//!
//! `i` is the title's root parameter index, as in `.bind` (`root_cbv`, `root_srv`, `root_uav`)
//! and the special slots (243-255) the same way. The user data and root constants are a
//! uniform buffer rather than push constants because the user data reaches dword 0x110 (the
//! host words `USER_*`), past what push constants promise (128 bytes). In set 2, the binding
//! of a view is [`binding::image`] for textures and typed buffers (by whether it is written,
//! its element type and its shape), [`binding::HEAP_BUFFER`] and [`binding::HEAP_RW_BUFFER`]
//! for raw and structured buffers (read as dwords, the structure stride in the program), and
//! [`binding::HEAP_CBV`] for constant buffers. The host writes slot `k` of the title's heap
//! into element `k` of the binding whose kind the program reads it as (the DXIL contract's
//! "each view of the kind the program reads it as"), so set 2's layout is partially bound,
//! updated after bind, with variable-count arrays (VK_EXT_descriptor_indexing, Vulkan 1.2).
//!
//! The Vulkan features the programs need, as their capabilities say: shaderInt64 and
//! shaderFloat64 where used, runtimeDescriptorArray with the dynamic and non-uniform indexing of
//! each descriptor kind used (descriptor indexing), shaderDemoteToHelperInvocation (Vulkan 1.3)
//! for discards, subgroup operations for wave operations (and the required subgroup size of
//! VK_EXT_subgroup_size_control where the program needs the console's wave size: the `.bind`
//! file's DXIL names it through the container), drawParameters for SV_VertexID and
//! SV_InstanceID (D3D's exclude the draw's base vertex and instance; Vulkan's include them, so
//! the base is subtracted here), shaderStencilExport and VK_EXT_shader_stencil_export for a
//! stencil reference written. Signature elements: a user element is `Location` = its register,
//! `Component` = its first channel, in both stages; Direct3D links a vertex program's outputs
//! to a pixel program's inputs by semantic, Vulkan by location, so a host pairing two programs
//! whose registers for one semantic differ must renumber one side (each such variable is named
//! `in.<SEMANTIC><index>` or `out.<SEMANTIC><index>`). `SV_Position` in a pixel program is
//! `FragCoord` with w as 1 / FragCoord.w (Direct3D's w is the clip w).
//!
//! Stages: vertex, pixel, compute, and mesh (VK_EXT_mesh_shader: `MeshEXT`, the per-vertex
//! outputs arrays over the declared maximum, the position in a `gl_MeshVerticesEXT`-style
//! block, the triangles' indices in `PrimitiveTriangleIndicesEXT`, per-primitive outputs
//! decorated `PerPrimitiveEXT`; a pixel program reading them must be paired by the host), and
//! geometry (the rectangle stage and legacy geometry: triangles in, each input an array over the
//! three vertices at its location, the position from a `gl_in[]` block; triangle strips out,
//! the outputs as a vertex program's; `OpEmitVertex`, `OpEndPrimitive`). `SV_ClipDistance` and
//! `SV_CullDistance` are the `ClipDistance` / `CullDistance` arrays (in a mesh program, members
//! of the per-vertex block): the elements of each kind in semantic-index order, each its
//! channels, as Direct3D numbers them (shaderClipDistance, shaderCullDistance). A sample's
//! level clamp is the `MinLod` operand (shaderResourceMinLod). Not written, each failing by
//! name: mesh programs of lines, ray queries (native ray tracing). 64-bit texture atomics read
//! the view as R64_UINT at [`binding::image_atomic64`] (VK_EXT_shader_image_atomic_int64's
//! shaderImageInt64Atomics).
//! The console's own interpolation (`SV_Barycentrics`, `attributeAtVertex`) uses
//! VK_KHR_fragment_shader_barycentric (`BaryCoordKHR`, `PerVertexKHR` inputs). Texture atomics
//! read the view as R32_UINT at [`binding::image_atomic`]. Vertex programs' `SV_VertexID` is
//! VertexIndex - BaseVertex: right for indexed draws (Direct3D's id is the index buffer's
//! value) and for draws from vertex 0; for a non-indexed draw that starts at another vertex,
//! whether Direct3D's id counts from that vertex or from 0 is not settled here (unchecked: a
//! host drawing so must find out before trusting it).

pub(crate) mod body;
pub(crate) mod cfg;
pub mod words;

#[cfg(test)]
mod tests;
#[cfg(all(test, not(windows)))]
mod card_tests;
#[cfg(all(test, not(windows)))]
mod replay_tests;

use super::shader::Shader;

/// The descriptor sets (see the module notes).
pub mod set {
    /// User data and immediate samplers.
    pub const FIXED: u32 = 0;
    /// Root views, by root parameter index.
    pub const ROOT: u32 = 1;
    /// The view heap.
    pub const VIEWS: u32 = 2;
    /// The sampler heap.
    pub const SAMPLERS: u32 = 3;
}

/// Bindings in the sets (see the module notes).
pub mod binding {
    /// Set 0: the user-data uniform buffer.
    pub const USER_DATA: u32 = 0;
    /// Set 0: immediate sampler `s<n>` at this plus n.
    pub const STATIC_SAMPLER: u32 = 1;
    /// Set 2: shapes of a texture or typed buffer view (the last part of [`image`]).
    pub const SHAPE_1D: u32 = 0;
    pub const SHAPE_1D_ARRAY: u32 = 1;
    pub const SHAPE_2D: u32 = 2;
    pub const SHAPE_2D_ARRAY: u32 = 3;
    pub const SHAPE_2D_MS: u32 = 4;
    pub const SHAPE_2D_MS_ARRAY: u32 = 5;
    pub const SHAPE_3D: u32 = 6;
    pub const SHAPE_CUBE: u32 = 7;
    pub const SHAPE_CUBE_ARRAY: u32 = 8;
    pub const SHAPE_BUFFER: u32 = 9;
    /// Set 2: a texture or typed buffer view: `uav` (a storage image or storage texel buffer;
    /// else sampled or uniform texel), element type 0 float, 1 unsigned, 2 signed, and shape.
    pub const fn image(uav: bool, element: u32, shape: u32) -> u32 {
        ((uav as u32) * 3 + element) * 16 + shape
    }
    /// Set 2: storage textures read as one 32-bit unsigned channel (R32_UINT) for atomics, by
    /// shape.
    pub const fn image_atomic(shape: u32) -> u32 {
        112 + shape
    }
    /// Set 2: storage textures read as one 64-bit unsigned channel (R64_UINT) for 64-bit
    /// atomics (VK_EXT_shader_image_atomic_int64), by shape.
    pub const fn image_atomic64(shape: u32) -> u32 {
        128 + shape
    }
    /// Set 2: raw and structured buffers read only, and written.
    pub const HEAP_BUFFER: u32 = 96;
    pub const HEAP_RW_BUFFER: u32 = 97;
    /// Set 2: constant buffers in the heap (64 KiB each).
    pub const HEAP_CBV: u32 = 98;
}

thread_local! {
    /// SPIR-V is made at each module's end on this thread ([`with_spirv`]).
    static WANTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// What each module made here gave: (its DXIL part, SPIR-V or why not).
    static MADE: std::cell::RefCell<Vec<(Vec<u8>, Result<Vec<u32>, String>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Whether [`Shader::finish`] should make SPIR-V too.
pub(crate) fn wanted() -> bool {
    WANTED.get() || census_dir().is_some()
}

/// The SPIR-V of a finished module, or why there is none. A panic in the conversion is an
/// error here (the DXIL translation it runs inside goes on).
pub(crate) fn convert(s: &Shader) -> Result<Vec<u32>, String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| body::convert(s))) {
        Ok(r) => r,
        Err(e) => Err(format!(
            "the SPIR-V conversion panicked: {}",
            e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()
        )),
    }
}

/// Notes what a finished module gave, by its container.
pub(crate) fn record(container: &[u8], r: Result<Vec<u32>, String>) {
    let key = dxil_part(container).unwrap_or_default();
    #[cfg(test)]
    if let Some(dir) = census_dir() {
        census_write(&dir, &key, &r);
    }
    if WANTED.get() {
        MADE.with(|m| m.borrow_mut().push((key, r)));
    }
}

fn dxil_part(container: &[u8]) -> Option<Vec<u8>> {
    let c = crate::dxbc::Container::parse(container).ok()?;
    Some(c.part(crate::dxbc::FourCC::DXIL)?.data.to_vec())
}

/// Runs `f` (translations) with SPIR-V made for every module it finishes; what `f` gave and,
/// per module, (its DXIL part, SPIR-V or why not).
pub fn with_spirv<T>(f: impl FnOnce() -> T) -> (T, Vec<(Vec<u8>, Result<Vec<u32>, String>)>) {
    let was = WANTED.replace(true);
    let before = MADE.with(|m| m.borrow().len());
    let out = f();
    let made = MADE.with(|m| m.borrow_mut().split_off(before));
    WANTED.set(was);
    (out, made)
}

/// The SPIR-V made in `made` (from [`with_spirv`]) for the DXIL container `dxil` (validated or
/// not: the program's own part is what is compared).
pub fn spirv_of(made: &[(Vec<u8>, Result<Vec<u32>, String>)], dxil: &[u8]) -> Result<Vec<u32>, String> {
    let key = dxil_part(dxil).ok_or("not a DXIL container")?;
    match made.iter().rev().find(|(k, _)| *k == key) {
        Some((_, r)) => r.clone(),
        None => Err("no SPIR-V was made for this program's module".into()),
    }
}

/// Translates `container` as [`super::translate`] does, and the same program as SPIR-V: the
/// host shader (its DXIL, unchanged) and the SPIR-V words or why there are none.
pub fn translate_spirv(container: &[u8]) -> Result<(super::HostShader, Result<Vec<u32>, String>), crate::ShaderError> {
    let (h, made) = with_spirv(|| super::translate(container));
    let h = h?;
    let spirv = spirv_of(&made, &h.dxil);
    Ok((h, spirv))
}

/// `spirv-val` (SPIRV-Tools), when it is on the path: what it says of `words` for Vulkan 1.3.
/// None when there is no such program.
pub fn external_validate(words: &[u32]) -> Option<Result<(), String>> {
    use std::io::Write;
    let mut child = std::process::Command::new("spirv-val")
        .args(["--target-env", "vulkan1.3", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    let bytes = words::bytes(words);
    let wrote = child.stdin.take().map(|mut i| i.write_all(&bytes));
    let out = child.wait_with_output().ok()?;
    if let Some(Err(e)) = wrote {
        return Some(Err(format!("spirv-val: {e}")));
    }
    Some(if out.status.success() {
        Ok(())
    } else {
        Err(format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)).trim().to_string())
    })
}

/// Tests: `XLATE_SPIRV_CENSUS=<folder>` makes SPIR-V of every module finished in the test run
/// and writes each there (`<n>.spv`) or why not (`failed.tsv`), for counting what upstream's own
/// fixture programs need (never on in a build).
fn census_dir() -> Option<std::path::PathBuf> {
    #[cfg(test)]
    {
        std::env::var_os("XLATE_SPIRV_CENSUS").map(std::path::PathBuf::from)
    }
    #[cfg(not(test))]
    {
        None
    }
}

#[cfg(test)]
fn census_write(dir: &std::path::Path, key: &[u8], r: &Result<Vec<u32>, String>) {
    use std::io::Write;
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let _ = std::fs::create_dir_all(dir);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let thread = std::thread::current().name().unwrap_or("?").replace(['\t', '\n'], " ");
    let tag = format!("{}-{n}", std::process::id());
    match r {
        Ok(w) => {
            let _ = std::fs::write(dir.join(format!("{tag}.spv")), words::bytes(w));
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("made.tsv")) {
                let _ = writeln!(f, "{tag}\t{thread}\t{}", key.len());
            }
        }
        Err(e) => {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("failed.tsv")) {
                let _ = writeln!(f, "{tag}\t{thread}\t{}", e.replace(['\t', '\n'], " "));
            }
        }
    }
}
