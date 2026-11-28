# Compiler dictionary: what the console compiler back end emits, from its own code (lane X)

Source: the kit's compiler back end (`newbe_xs.dll`), served read-only on 8094.
- Function names are the compiler's own symbols. Decompiles are kept in `exe\work\cc\` (kit-derived text: never in git); this page holds facts and our own words only.
- Hardware terms are RDNA2's (Series X, subtarget id 0x13); "Xb1" paths are the older console's.

## 1. Wave operations (X-672) → lane H

**Where they are lowered.**
- Front end: the DXIL wave ops become Xbox intrinsics (`ConvertWave*`, `ConvertWaveActiveAllEqual`, …).
- Back end: they become machine code in the cross-lane lowering (`LowerWave*`, `Codegen*`).
- The wave size is the subtarget's wavefront size, decided per program by the compile option `enable_wave32` and recorded with `SetIsWave32` in `runOnModule` at 0x180b07fcc. The listing's wave mode says which a program got.

**Common frame for reductions and prefixes** (`LowerCrossLaneOp`, `EnableAllLanes`, `InitializeDeadLanes`):
1. The current exec is saved, and all lanes are turned on (`s_or_saveexec -1`).
2. Every lane that was inactive gets the operation's identity value (`m_InactiveLaneValue`, per operation from a table): `v_cndmask(identity, x, saved exec)`.
3. In pixel programs with whole-quad mode, the "active" mask is ANDed with the mask of lanes live at program entry (`GetWqmEntryActiveMask`, flag 0x10). **Helper lanes never contribute.**
4. The tree runs, and exec is restored.
5. **The result is read from one lane into a scalar register, so it is uniform across the wave.**

**Reduction tree** (`CodegenWaveReduction`). The steps are always the same, whatever the operation (op = the reduction's add, mul, min, max, and, or, xor):
1. op with DPP8 `[1,0,3,2,5,4,7,6]`: lane i combines with lane i^1.
2. op with DPP8 `[2,2,0,0,6,6,4,4]`: pairs combine.
3. op with DPP8 `[4,4,4,4,0,0,0,0]`: each 8-lane group now holds its total.
4. op with DPP16 `row_mirror`: lane i combines with lane 15−i, giving each 16-lane row its total.
5. op with `v_permlanex16` (all selects 0): each row combines with lane 0 of the other row in its 32-lane half. Every lane now holds its half's total.
6. **Wave64 only:** `v_readlane` lane 32, then op. Lanes 0–31 now hold lower-half ⊕ upper-half.
7. `v_readlane` lane 0 gives the result.

So the association order is fixed by lane position:
- 32-lane total = ((g0 ⊕ g1) ⊕ (g2 ⊕ g3)), where gN is an 8-lane group, itself ((x0⊕x1)⊕(x2⊕x3)) ⊕ ((x4⊕x5)⊕(x6⊕x7));
- wave64 total = total(0–31) ⊕ total(32–63).

IEEE add and mul are commutative, so the operand order inside each step does not matter. The association does.

**Prefix (scan)** (`CodegenWavePrefix`; the older console uses `CodegenWavePrefixXb1` with `ds_swizzle`):
1. An inclusive Hillis–Steele scan within each 16-lane row: op with `row_shr:1`, then `:2`, `:4`, `:8` (DPP controls 0x111, 0x112, 0x114, 0x118).
   - For operations without a usable identity, exec excludes the lanes that would read across a row edge: 0xfffefffe, 0xfffcfffc, 0xfff0fff0, 0xff00ff00.
2. Exec = upper row of each half (0xffff0000). op with `v_permlanex16` (selects all 15) adds lane 15's running total to lanes 16–31.
3. **Wave64 only:** `v_readlane` lane 31; with exec = upper 32 lanes, op into lanes 32–63.
4. `ConvertResultFromPostfixToPrefix`: HLSL prefixes are exclusive.
   - Every lane takes lane i−1: `v_permlane16` rotate (0x6543210f / 0xedcba987), then fixes at lanes 16, 32 and 48 via `v_permlanex16`, `v_readlane` and `v_writelane`.
   - Lane 0 gets the identity.

**Ballot** (`LowerWaveActiveBallot`): condition AND exec, narrowed to "exact" lanes in whole-quad-mode pixel code (helpers excluded), then a copy into the result. A 32-bit mask in wave32, 64-bit in wave64; the upper words of HLSL's uint4 are zero.

**AllTrue / AnyTrue** (`LowerWaveActiveVote`, ops 0x1250 / 0x1251): (cond AND exec) compared with exec (all) or with 0 (any), then a scalar select. Helpers are excluded as above.

**AllEqual** (`ConvertWaveActiveAllEqual`): x == ReadLaneFirst(x) in every lane, then AllTrue.
- Integers compare with `icmp eq`.
- **Floats compare ordered (`fcmp oeq`)**: any NaN in an active lane makes the answer false, and +0 equals −0.

**ReadLaneFirst** (`LowerWaveReadLaneFirst`): `v_readfirstlane`. In whole-quad-mode pixel code it is instead the first set bit of (exec AND entry-live mask), then `v_readlane` of that lane, so it is never a helper lane.

**ReadLaneAt** (`LowerWaveReadLaneAt`):
- Uniform index: `v_readlane`.
- Varying index, wave32 on Series: `ds_bpermute` (index×4).
- Varying index, **wave64: a waterfall loop** (take the first lane's index, read it, repeat for the lanes left). The 32-lane permute does not cross halves.

**Re-expressing a wave64 program on 32-lane hardware (the RTX 3080 runs 32-lane warps).** From the facts above:
- **Always exact:** quad operations, which are confined to 2×2 quads in either size.
- **Exact by any method:** integer and bitwise reductions, min and max. They are order-free, so (warp result) ⊕ (other warp's result) is exact.
- **Exact only when the tree is reproduced:** floating sum and product (`WaveActiveSum` / `Product` and the prefix forms on float or half).
  - The PC's own wave intrinsics leave the order to the driver, so they are not exact.
  - Exact means doing the seven-step order above yourself: lane exchanges inside each 32-lane warp, then the lower total ⊕ the upper total through groupshared memory. Prefix sums likewise: rows, then halves.
- **Possible only where both 32-lane halves reach the operation together**, i.e. where a group barrier is legal (uniform control flow in compute):
  - cross-half data (lane reads across halves, ballots of 64 bits, reductions);
  - requires the console wave to map to two consecutive warps (threads 64w..64w+63), which is the compute layout (inferred from the thread-id lowering; checkable per program).
  - Inside divergent control flow there is no exact form on 32-lane hardware. That is the honest last-resort class.
- **Pixel programs in wave64:** which pixels share a wave is the rasterizer's choice on both machines, so only quad-level results can match. The console cannot promise more either.
- **Helper lanes:** excluded on the console (above), as on PC Shader Model 6. Keep them excluded in any emulation.

## 2. Mesh programs and NGG primitive programs (X-673) → lane G
**Half-float packing of outputs and inputs** (`PackedDxilSignatureElement::CanPack` 0x180b64c70; `PackedDxilSignature::CanPack` 0x180b65c40; `ConvertDxOp_StoreVertexOutput`).

A signature element is packed only when **all** of these hold:
- packing is on for the signature, and the option `xbox_enable_sig_packing` is set;
- the semantic is arbitrary (not an SV_ value);
- it is exactly one row;
- its type is 16-bit;
- its interpolation mode is valid and **not constant** (nointerpolation is never packed);
- the signature point is VS out, HS in/out, DS in/out, GS in/out, **MS vertex out, MS primitive out**, or **PS in**.

Two elements can share a row only when their semantic kind, component type and interpolation mode are equal.

The store then puts two 16-bit components into one 32-bit channel: `<2 x half>`, bitcast to a float, with the half map keyed by (channel + 4 × export slot). So a row of packed halves holds up to 8 values in 4 channels. That is how the console fits outputs that exceed the PC's 32-row limit.

**Where mesh outputs live** (`ConvertDxOp_StoreVertexOutput` / `StorePrimitiveOutput`, `GetLDSLoweringMode`):
- Each output element is lowered either to registers ("StoreVertexOutputREG") or to LDS ("StoreVertexOutputLDS"), chosen per element (`m_MSLdsLoweringMode`).
- LDS form: a per-element array addressed by index × 4 + component, in dwords.
- The export slot is `ComputeCorrectExportParamIndex`. Primitive outputs go to the attribute slots after the vertex ones (flag true in `GetElt`).
- What decides REG versus LDS (whether a thread writes only its own vertex) is set before this point. Not yet read.

**Lane mapping:** see part 2 below (X-676). It corrects an earlier line here: the console's "vertex index" intrinsic returns a dispatch-wide id, not the index in the group.

**Built-in NGG culling (VS-fed primitive programs; `XboxPrimVsTransform::DoCulling`):** only in culling mode, and not when `NGGDisableCulling` is set. Steps:
1. Each thread writes its position to the LDS position region, clears its draw flag, and zeroes the surviving-vertex count.
2. Barrier.
3. For each primitive, the three positions are read back and a culling function linked from a built-in module (`LinkBuiltinCullingFunction`) runs. Its inputs are the back-face cull state and whether front faces are clockwise.
4. Survivors are counted and compacted. Options: `NGGDisablePostCullShading`, `NGGDisableFullyCulledSubgroupOpt` (the whole-group vote), `NGGCullNothingBuiltin`.

**The culling functions are LLVM code embedded in the compiler (X-674):**
- The module `xbox::ngg::BuiltinCullingFunctionsModule` is parsed at compile time (`LoadBuiltinCullingModule`, 0xa20 bytes; bitcode in the DLL file near offset 0x170d890).
- Its functions:
  - `__XB_INTERNAL_AutoCullTriangle(float4 p0, float4 p1, float4 p2, bool cullBackface, bool frontIsClockwise) → bool`;
  - `__XB_INTERNAL_CullNothing` (same signature; selected by `NGGCullNothingBuiltin`).
- The tests inside need an LLVM bitcode disassembler. None is installed here.
- **Primitive export:** export target 20 (the primitive export), built per lane by `ExportPrimDword0OrDword1Incremental`.

### §2 part 2: how a mesh program's outputs leave the program (X-675, X-676) → lane G

**Thread ids in a mesh program** (X-676; `gfx10::CreatePrimShaderPrologue` 0x180ba8120, `gfx10::CreateMeshShaderPrologue` 0x180b90bf0, the `Convert_msget*` getters):
- **Lane id in the group** (input +0x550) = wave id in the subgroup × wave size (32 or 64) + lane id. The wave id is bits 24–27 of the wave-info scalar input.
- **The hardware group is padded:** its size is max(numthreads, max vertices, max primitives). So every output vertex and every output primitive has a thread of its own, even when numthreads is smaller.
- **Group id** = (a running thread index the hardware supplies in a vector input, read from the first lane) ÷ that padded size.
- **Dispatch thread id** = group id × numthreads + lane id in the group. The console's own "vertex index" intrinsic returns this id (`Convert_msgetvertexindex` → +0x5e0).
- Bit fields of the same scalar inputs hold:
  - the per-wave vertex and primitive counts (+0x530, +0x538);
  - the wave index (+0x540);
  - the ordered wave id (+0x518).

**SetMeshOutputCounts** (`ConvertDxOp_SetMeshOutputCounts` → `SendNumberOfOutputs`, `CreateSafeExportRequest` 0x180b93b30). Both counts are read from the first active lane, so they are uniform. They are stored, and at the end of the program:
1. **Kill test.** Exports are suppressed for the whole group when the vertex count is 0, or the primitive count is 0, or either count exceeds the program's declared maximum. The test is uniform (first lane).
2. **Counts sent.** When the group is killed, the counts sent are 0 and 0. With the compiler's empty-output workaround on, they are 1 and 1 instead.
3. **Allocation.** Group barrier. Then the wave holding lane 0 of the group sends the allocation message (`s_sendmsg` 9, GS_ALLOC_REQ, the two counts packed by `CreatePrimShaderGsAllocReqValue`) and waits for it.
4. **Empty-output workaround** (killed group, workaround on): after a barrier, one position export (target 12) with undefined values and one primitive export (target 20) of 0x80000000, the null-primitive bit. Nothing is drawn.

**The export step** (`GetInsertPointByExportType` 0x180b95b3c, `SmarterExport`, `FindOrCreate{LDS,Alloca}ForOutputSigIdAndCreateExportAndShuffle`):
- **There is no loop.** Each thread exports at most one vertex and one primitive, both chosen by its own lane id i:
  - vertex i (position, clip/cull distances, attributes) when **i < vertex count**;
  - primitive i (connectivity, per-primitive attributes) when **i < primitive count**;
  - both only when the group was not killed.
- The guard is built once per kind, just before the program's return. Position, clip/cull and per-vertex attributes share one guarded block; primitive connectivity and per-primitive attributes share the other.
- **Where each value comes from:** an output lowered to registers is read from the thread's own registers, since that thread wrote its own vertex. An output lowered to LDS is read with a vector load from the element's LDS array at i × component count.
- **Which export each semantic takes** (`SmarterExport`):

| Semantic | Export |
|---|---|
| Arbitrary | parameter export, slot from `ComputeCorrectExportParamIndex` |
| SV_Position | position 0 (target 12) |
| Clip/cull distance | a parameter slot **and** position 2 or 3 |
| Primitive id | parameter export; per-primitive only, otherwise a compiler error |
| Render-target index, viewport index, shading rate | a parameter slot **and** a field of the primitive export |
| SV_CullPrimitive | a field of the primitive export only |
| Indices (connectivity) | the primitive export (target 20), built up field by field (`ExportPrimDword0OrDword1Incremental`) |
| anything else | compiler error |

- **Index sanitizing** (`NannySanitizeIndices` 0x180b962d0; only when the compiler's sanitize-primitives option is on):
  - the primitive dword holds three 10-bit vertex indices (bits 0–9, 10–19, 20–29);
  - if any of them is ≥ the vertex count, the primitive is replaced by 0x80000000 (null, not drawn).

**What this means for the PC form:**
- Vertex i and primitive i come from the thread with lane id i, after the program has finished. That is D3D12's own model: outputs are group-wide arrays written before the end. A PC mesh program with the same numthreads and outputs gives the same result.
- **Padding differs.** The console runs max(numthreads, vertices, primitives) threads, and threads beyond numthreads run no user code.
- **Console behaviour that the PC does not promise:**
  - a count above the declared maximum draws nothing for the group (on PC this is undefined);
  - with sanitizing on, an index past the vertex count drops only that primitive.
- Where a PC rewrite must match the console exactly, clamp both cases the console's way:
  - both counts go to 0 when either is too large;
  - a primitive becomes null when any of its indices is too large.

**NGG culling for VS-fed primitive programs: the control flow** (`CreateControlFlowForCullingPrimVs`). The regions run in this order:
1. Write the cull data (positions to LDS).
2. Cull primitives (threads below the group's primitive count).
3. Surviving primitives.
4. Cull vertices.
5. Count surviving vertices: one thread per wave adds with an LDS atomic.
6. Fully culled subgroup: one thread in the group sends a zero allocation.
7. Parameter-cache allocation: one wave per group.
8. The primitive and vertex export regions.
9. A check for empty waves.

**What the culling removes.** Its inputs are the back-face cull state and the winding, and the survivors are re-packed before export. That suggests the culling only removes primitives the rasterizer would reject anyway, but this is my reading of the region names, not of the tests.
- The tests inside `__XB_INTERNAL_AutoCullTriangle` are still unread.
- The kit's `dxc -dumpbin` rejects the embedded bitcode as a malformed block: it is a newer LLVM format than dxc's reader handles.
- An LLVM disassembler is needed, and installing one is waiting on the owner's OK.

**Until those tests are read, the safe PC form is to not cull** and let the PC rasterizer reject the same primitives.
- The picture is the same if the tests are back-face, zero-area and off-screen tests, which is what the inputs suggest.
- Pipeline statistics would differ.

## 3. Legacy geometry programs: GS, the ES half and the on-chip rings (X-677) → lane G

**Only one form exists.**
- **On-chip, stream 0 only.** With the rings off-chip, or any output on a stream other than 0, the compiler stops with an error (`Gfx10Abi::SetupHwGSInputs` 0x180bc2868). So the ESGS and GSVS rings are always in LDS.
- **Merged stage.** The GS (or HS) half and the ES (or LS) half run in one hardware wave. Each half sets EXEC from a bit field of the merged config register: the GS/HS half from bits 8–15, the ES/LS half from bits 0–7. Each field is a lane count, giving EXEC = (1 << n) − 1 (`SetupExecForMergedStage`, applied by calling convention).

**Launch registers** (`Gfx10Abi::LowerHwGSInput` 0x180bbfa28, `LowerHwESInput` 0x180bbf114; the names are the compiler's):

| Register | Meaning |
|---|---|
| s0–s1 | GS user-data pointer (64-bit) |
| s2 | GSVS offset of this wave: added to the GSVS base |
| s3 | ES/GS config: bits 0–7 = ES lane count, 8–15 = GS lane count, 16–23 = the field the GS loads for its message register, 24–27 = wave index in the group (used for the ES base below) |
| s4 | off-chip LDS base (unused on-chip) |
| s5 | shared scratch offset |
| s6–s7 | GS program pointer |
| v0 | ES/GS offsets of vertices 0 (low 16 bits) and 1 (high 16) |
| v1 | offsets of vertices 2 (low) and 3 (high) |
| v2 | primitive id |
| v3 | GS instance id |
| v4 | offsets of vertices 4 (low) and 5 (high); used only with adjacency |
| v5 and up | the ES half's own inputs: vertex id and the instance ids for a VS; u, v, relative patch id and primitive id for a DS |

- The offsets are in **dwords**. The GS multiplies each by 4 to get a byte address in LDS.
- The number of input vertices comes from the input primitive: point 1, line 2, triangle 3, line with adjacency 4, triangle with adjacency 6.

**ESGS ring (ES writes, GS reads)** (`GenerateExportBasePointer_VS_ES_GSONCHIP`, `SetupHwESInputs` 0x180bc2650, `ComputeLDSSizeInBytesPerWaveForES`):
- An ES lane writes its vertex at: wave index in the group (bits 24–27 of an ES input; that it is s3 is inferred from the register order, not read) × (item size in dwords × 4 × wave size) + lane × (output rows × 16).
- The item size is the ES signature's `es_gs_ring_item_size`.
- Inside a vertex, row r component c is at dword 4r + c.
- The GS finds vertex k at (offset_k × 4) bytes, with offset_k from the table above.
- The ESGS region starts at LDS 0.

**GSVS ring (GS writes, copy program reads)** (`GenerateExportBasePointer_GS_GSONCHIP`, `CreateGSPassthrough`):
- **Base** = (global-table dword at byte +0xb8) << 8, plus s2. The compiler calls that dword the LDS ES/GS size. It is in **256-byte units**: the size of the ESGS region, so the GSVS region starts right after it.
- **GS lane i, emit e, row r, component c** is at base + i × (max vertex count × rows × 16) + e × (rows × 16) + (4r + c) × 4 bytes.
- These strides are compile-time constants from the output signature (rows used) and `maxvertexcount`. **No register carries them.**
- For the voxelize family: 3 vertices × 5 rows gives 240 bytes per lane and 80 bytes per emit, a 20-dword item. That matches X-665a.
- **The copy program** reads vertex i at the GSVS base + 4 × v0 (X-665a).

**Where +0xb8 sits** (`Gfx10Abi::SetupShaderMemLayout`, called at 0x180bb8fbb). The global table, in dwords:

| Dwords | Byte offsets | Contents |
|---|---|---|
| 0–43 | 0x00–0xaf | 11 ring descriptors, 4 dwords each |
| 44–45 | 0xb0–0xb7 | tessellation-data constant buffer |
| 46 | **0xb8** | **LDS ES/GS size** |
| 47 | 0xbc | one more dword |
| 48–63 | 0xc0–0xff | 4 more ring descriptors |

- The four streamout descriptors follow in their own table.
- **The tables are packed in this order:** resource table, DX11 misc table, global table, then the streamout table.
- **So a PC form fills dword 46 with the ESGS size ÷ 256.** It is the one value the driver adds that changes where GS outputs go.

**Where the ES half comes from.**
- The GS containers carry only the GS half. The ES half is a separate compile of the pipeline's VS (or DS) for hardware stage ES (`LowerHwESInput`, and `GenerateExportBasePointer` choosing ES).
- **A pipeline with a GS therefore needs its VS compiled in the ES form.** The compiler does this for that pipeline. Which side runs it (the title's store or the driver at pipeline creation) is not read here.
- From the exe (X-668), a pipeline-cache miss goes down the container path. So yes: the title can build a pipeline from containers that are not in the store.

**For the PC form:**
- A gs_6_6 program reproduces this exactly when the VS's outputs are its inputs, row for row.
- The rings are an internal hand-off. Only the order and values of the emitted vertices are visible, and D3D12's GS gives the same per-primitive emit order.
- Nothing about the LDS offsets needs to reach the PC. It needs them only to translate console GS code literally, instead of from its signature.

## 4. Inline ray queries (X-679) → lane F

**The compiler back end does not lower ray queries.**
- In `newbe_xs.dll` the DXIL RayQuery op names appear only in the shared op-name table, and nothing else refers to them.
- A program that walks a BVH reaches the back end with the walk already in its code, built from the kit's HLSL traversal library (below).
- The back end lowers only two Xbox intrinsics:
  - **`ConvertBvhIntersectRay`** → `xbox_bvhintersectray` / `xbox_bvh64intersectray`, each with an `_f16` form when direction and inverse direction are half3. It is the hardware's `image_bvh_intersect_ray` (RDNA2, public ISA). Operands: descriptor, node pointer (32- or 64-bit), ray extent (current t), origin, direction, inverse direction. Result: 4 dwords.
  - **`ConvertBvhMakeDescriptor`** builds the 128-bit BVH resource descriptor:
    - low 64 bits = (base ÷ 256) & 0xFFFFFFFFFF | min(box grow, 255) << 55 | box-sort << 63;
    - high 64 bits = (ceil(size ÷ 64) − 1) & 0x3FFFFFFFFFF | triangle-return-mode << 56 | big-pages << 59 | 8 << 60 (type).

**The walk** is the kit's `XDXRStandaloneTraverse{ShortStack,LongStack,HT,ShortStackNoMultibox,ShortStackCPU}.hlsli`: Microsoft's HLSL source of the console's traversal, already noted in GDK-KIT.md. The title's inline queries are its `XboxRayQuery` type: `TraceRayInline` (plus NoAHS / NoIS forms) and `Proceed` (optionally taking a lambda that runs any-hit and intersection inline). Facts from it, in our words:
- **Intersect call.** The walk calls the intersect with base 0, size 0, grow 0, big pages and triangle-return mode on, and box sorting on. The node pointer is 64-bit and absolute: (BVH VA ÷ 64) << 3, plus the node pointer, so the pointer's offset counts from address 0.
- **Node pointers.** A node pointer = (byte offset from the BVH base ÷ 64) << 3 | type.
  - Types: 0–3 triangle (pair slot), 4 box16, 5 box32, 6 instance.
  - Size: box32 is 128 bytes; all others are 64.
  - 0xFFFFFFFF is invalid; a pointer is valid when it is positive as a signed int.
- **Triangle vertices** are packed at byte offsets 0, 12, 24, 36 and 48 of a leaf, 12 bytes each. There are geometry flags for a flipped second triangle (0x40) and a quad primitive (0x80).
- **Instance nodes.** On reaching one, the walk loads its metadata dword4:
  - x: instance id and mask, tested against the inclusion mask;
  - y: instance offset and flags;
  - z: packed BLAS root node;
  - w: BLAS VA ÷ 256.

  Then it continues in the BLAS with the ray transformed. The instance flags (cull disable, front counter-clockwise, force opaque, force non-opaque) and the ray flags are D3D12's values. One addition is Xbox's coherent-rays hint 0x1000.
- **Wave size.** The shader takes its wave size from the traversal build. In the wave form it uses the lane index in place of the group thread index, so wave size must equal group size.

**For the PC form:**
- Inline queries in the title are this library inlined. Where lane F replaces the walk with DXR `RayQuery`, the D3D12 flags carry over one-to-one; the coherent hint has no counterpart.
- The node formats above are what the in-shader walk reads. They matter only where a console-form walk or a direct node read is kept (X-80..X-85).

## 5. Pixel exports per render-target format, and the vertex fetch subroutine (X-680) → lane D

### 5a. Color exports are patched per render-target format when the pipeline is created
**Where it happens:** `ExportPatchInfoEmitter::emitPSExportPatchTable`, `xbox::ExportExpander::expand` / `expandCompressedExportFormat` 0x180bfa1e0, `buildCompressInst` 0x180bfa980.

**What the compiler emits:**
- For every exported render target, the program carries a patch entry: a dword **offset** into the code (−1 = nothing to patch) and **one code variant per export format**.
- The formats are, in this order: ZERO, 32_R, 32_GR, 32_AR, FP16_ABGR, UNORM16_ABGR, SNORM16_ABGR, UINT16_ABGR, SINT16_ABGR, 32_ABGR. These are AMD's colour export formats.
- Every variant is padded with `s_nop` to the same size (`export_patch_code_size`, in dwords).
- At pipeline creation, the variant for the bound target's format is copied over the code at the offset.
- The stored program holds one variant in place. The others exist only in the table.

**The kit listings print it all.** Under "Export patch info for exported render targets" there is `export_patch[i] { offset, code[FORMAT] = … }`, each variant disassembled. Example, 00008ebb…: offset 157 dwords, size 6, for mrt0 and mrt1.

**What each format does to the colour value:**

| Format | Code |
|---|---|
| ZERO | `exp null` (nothing written) |
| 32_R, 32_GR, 32_AR | the 32-bit export of only those channels (R; R,G; R,A) |
| 32_ABGR | all four channels, 32 bits each, unconverted |
| FP16_ABGR | `v_cvt_pkrtz_f16_f32` pairs, compressed export. **Round toward zero.** |
| UNORM16_ABGR / SNORM16_ABGR | `v_cvt_pknorm_u16_f32` / `_i16_f32` (clamp, then round) |
| UINT16_ABGR / SINT16_ABGR | `v_cvt_pk_u16_u32` / `_i16_i32` (clamp) |

**For the lifter:**
- Take the colour values from the **32_ABGR variant**. Its export operands are the pre-pack values the program computed (for example v5, v11, v4, v6). Ignore whichever variant sits in the stored code.
- On PC the render target's own format does the conversion.
- One exactness point: **FP16 targets get round-toward-zero on the console**, while a PC render target converts to the nearest value. Up to 1 ulp of half differs.
  - To match exactly, round toward zero in the program before the write: truncate the float32 mantissa to 10 bits, and handle denormals and overflow the way `pkrtz` does.
  - The 16-bit unorm/snorm/int packs match D3D's own conversion rules.

### 5b. The vertex fetch subroutine
**Where it happens:** `Gfx10Abi::CreateCallToFetchShader` 0x180bbd5d4, `GetVsInputRegFromFetchShaderCall`, `ComputeLiveRegsAcrossFetchShaderCall`.

**How the call works:**
- A vertex program (or the ES/LS half) with vertex inputs starts with `s_swappc_b64 s[a:a+1], s[a:a+1]` into a **fetch subroutine that is not in the container**. It is built from the input layout when the pipeline is created.
- The listing's abi block gives `uses_fetch_shader`, `fetch_shader_address_reg` and `fetch_shader_return_reg` (the same register pair: the address goes in, the return address comes back).
- **Arguments:**
  - the shader-memory table pointer (64-bit);
  - the start-vertex offset and the start-index offset (base vertex, start instance; 32-bit each);
  - VertexID and InstanceID.
- **Results:** a struct of the used input registers, returned in VGPRs from the first output register. **Input register r, component c is in v[first + 4r + c]**; components the program does not use are left out.
  - Example, 002892b8…: v4–v6 = input 0 (xyz), v8–v10 = input 1 (xyz), v12–v13 = input 2 (xy).
- **"Fetch shader live reg info"** lists the SGPRs and VGPRs live after the call. The VGPR bits are exactly the input components used. The SGPR bits are the return pair and what the program keeps.

**For the lifter:** replace the call by loading the program's input-signature registers into v[first + 4r + c]. On PC the input assembler does the fetch from the D3D input layout.

## §6. What the driver acts on at pipeline creation, besides the colour-export patches (X-689)

**Source.** A census of every "key: value" line in all 25,331 console listings (`work/lstfields.py` → `work/cc/lstfields.tsv`), covering 12,046 PS, 8,291 mesh (PRS), 2,314 VS-stage (1,924 VS, plus 195 GS and 195 ES), and 2,680 CS.

**Patches.**
- **The PS export patch is the only patch kind in the game's whole set.** Every PS has `export_patch_code_size: 6` and the same 10-format table (§5). No other listing section names a patch.
- **Export patch variants (lane D's question a).** Each is the bare conversion instruction, with no clamp bit and no output modifier in its VOP3 word, and nothing else around it. The semantics are the instructions' own (AMD RDNA ISA, public):
  - `v_cvt_pknorm_u16_f32`: clamp to [0, 1], × 65535, round to nearest even. NaN → 0.
  - `v_cvt_pknorm_i16_f32`: clamp to [−1, 1], × 32767, round to nearest even, so −1 gives −32767, never −32768. NaN → 0.
  - `v_cvt_pk_u16_u32`: unsigned saturate to 0xFFFF.
  - `v_cvt_pk_i16_i32`: signed saturate to [−32768, 32767].
  - `v_cvt_pkrtz_f16_f32` (FP16): **round toward zero**.
- **On PC.** A native 16-bit render target with the 32-bit value exported matches the four 16-bit integer and normalized formats (D3D's own float→UNORM/SNORM and integer-narrowing rules). **The one difference is FP16:** the PC output merger rounds to nearest even, while the console truncates. That is a 1-ulp difference on some values. It is exact only if the PS itself packs with round-toward-zero and the target takes the bits as they are.

**Everything else the driver uses at creation is register values and tables recorded in the stage data. None of it patches code.**
- **Fetch shader** (787 VS, `uses_fetch_shader`): the driver builds the vertex-fetch subroutine from the input layout. The address and return register are s[4:5] (629 VS) or s[12:13] (158 VS), and the data starts at v4 or v9 (X-680).
- **Global table** (the 195 GS/ES, `uses_global_table`): the on-chip ring table (X-677). Nothing else uses it.
- **Unused everywhere** (0 in all 25,331): streamout table, GDS ranges, LDS ES/GS size, indirect calls, scratch, precompiled shaders, NGG overrides, user GS on NGG, prim id, `ieee_mode`, POPS sample overlap, sample-rate PS, provoking-vertex load.
- **Floating-point mode, the same in all 25,331:**
  - `float_mode` 192: round to nearest; FP32 denormals flushed; FP16/FP64 denormals kept;
  - `dx10_clamp` 1;
  - `ieee_mode` 0.
  - These are SM6's defaults on PC.
- **Wave size:** `enable_wave32` is set on 2,650 programs (1,121 PS and 1,529 CS). The rest are wave64. The PC pipeline must run each at the wave size it was built for, or the lifter must remap.

**PS register fields that change behaviour:**
- `primitive_ordered_pixel_shader` (10 PS, with `load_collision_waveid`): **POPS**, the console's rasterizer-ordered pixel shading. On PC this is rasterizer-ordered views. These 10 are the only ones that need ROV.
- `conservative_z_export` (15 PS: 12 of mode 1, 3 of mode 2): the depth-export direction, SV_DepthGreaterEqual or SV_DepthLessEqual. `z_export_enable`: 1,170 PS.
- `depth_before_shader` (3,004 PS): early depth/stencil before the shader, as `[earlydepthstencil]`.
- `exec_on_hier_fail` (624 PS) and `exec_on_noop` (918 PS): the PS runs even when the hierarchical test fails, or when it has no colour output; these are the UAV-writing pixel shaders. The PC runs them for UAV side effects by itself.
- `z_order` (1: 10,914; 0: 624; 3: 498; 2: 10) and `kill_enable` (5,998): affect only when depth is tested, not results.
- `pos_float_location` (25 PS): where SV_Position is sampled. Inferred, not checked: the pixel centre versus the sample position.
- `fp16_mode` / `fp16_pack2` (3,896 programs): interpolants arrive as two FP16 values packed in one VGPR. The lifted PS must read them packed, or the PC must interpolate at 16 bits.
- `flat_shade` 482, `front_face_ena` 369, `pos_w_float_ena` 4,538: ordinary input enables.
- Input semantic → `param_slot` mapping: in every PS's semantic table.

**VS / mesh / GS:**
- Clip distances: 1,624 programs (plane 0 in all of them, planes 1–3 in up to 693). Cull distances: 2 programs (planes 0–3). `no_pc_export` (1,843): no parameter outputs.
- Mesh (8,291): group 128 threads, at most 128 vertices and 128 primitives, triangles, index format 1. No copy shader.
- **The 195 legacy GS** (dictionary §3, the answers to its sub-questions 3 and 4):
  - `max_output_vertex_count` = **3**;
  - output primitive = **2 (triangle strip)** in all four stream fields;
  - `reg_vgt_gs_instance_cnt` / `en` / `cnt` = 0, so **one instance, with no GS instancing**;
  - ES→GS ring item 8 dwords (190) or 4 (5); GS→VS ring item 60 (190) or 48 (5);
  - `so_en` = 1 on their VS-stage half, with every streamout buffer and stream enable 0, so nothing is streamed out.
  - The driver patches nothing into the GS or the copy shader. The export patch exists only in PS listings.
