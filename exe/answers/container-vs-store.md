# How a pipeline stage reaches a container, and container versus stored record (lane X; X-657..X-659)

## 1. The chain, from what the game passes (X-657)
- **A stage's program is a shader object.**
  - Its bytecode is "part 0": the bytes at the object's file offset +0x40, size +0x20 (FUN_14086f8e0, X-161), unwrapped from 0xDCE7 when compressed (FUN_1451189f0, X-162). That is exactly one shaders.rpf container: our `containers\<hash>.dxbc`, whose BLAKE3 first 8 bytes are the old layer's 16-hex id (X-588).
  - The program object also carries a 64-bit key at +0x18, used for cache lookups (FUN_142476e20 → FUN_140f9fe30).
- **Root signature:** from the program set's first non-null stage. The cache FUN_140f9fe30(cache [0x1475ddb90], stage +0x18) is tried first, else the container's PRIV via FUN_140fa09f0 (X-163).
- **Graphics (FUN_142479760):**
  - It hashes the program set (param+0x28) with the 16-byte state word (render-target formats, flags; X-405) into a pipeline key (+0x30), then looks it up in the pipeline cache [0x1475ddb90] (FUN_142479f40).
    - **Hit, same root signature:** the pipeline pre-made by **slot 57** (DeserializeGraphicsPipelineStateX), which the load job FUN_1424774c0 creates from cache nodes (X-420). The record is D3D12XBOX_DESERIALIZE_GRAPHICS_PIPELINE_STATE: packet, metadata and per-stage {ISA, metadata} (X-648), i.e. the **store's** code.
    - **Hit with state overrides:** **slot 55** CreateDerivedGraphicsPipelineStateX from that base pipeline plus override records (X-414).
    - **Miss:** **slot 86** CreatePipelineState with a 0x2b0-byte stream whose stage bytecodes are the **containers** (FUN_14086f090, X-160, X-403).
- **Compute (FUN_14247fd30):** cache hit → **slot 67** (DeserializeComputePipelineStateX, the store record); otherwise **slot 62** CreateComputePipelineStateX with the container (X-413).
- **So:** a container is reached by direct reference (one program object holds one container). A store record is reached by key: program keys plus pipeline state. When the cache is empty or misses (our host), every pipeline is made from containers. That is what the old layer saw, and it is why its asked ids are container hashes.
- **Where it is not one-to-one:**
  - One container's layout hash (HASH chunk = index.tsv layout_hash, X-283) can have several store programs: 384 containers carry 2 to 19 program keys (X-588), and lane D's `variants:2` groups (2,234) are this.
  - The variants are compiles of the same program for different pipeline states. The selector is the state word (render-target formats and thus export formats, input layout, stage set; X-405/X-406), chosen inside the cache key, below the API.
  - 6,908 containers have no store program (X-328): their pipelines only ever come from the container.
  - Not yet traced: the variant-choice rule for one concrete pair (lane D's boot pipeline 50509: containers 57e533df… and c7cfa593…).

## 2. The ids with no container (X-658)
- Of the 3,349 ids in `seen-programs.txt`, 91 match no shaders.rpf container (work/seen/missing.py, missing.tsv).
- **52 of them are XboxBvhBuilder.dll's own embedded containers**: all 52 of its containers, i.e. the ray-tracing structure build and refit programs.
- The other 39 match nothing in the exe (11 embedded, all already among the 25,331), amd_fidelityfx_upscaler_xbox.dll (29, none asked: FSR is not used on the Series X, X-641), or the shipped DLLs. Most likely they come from an older build's run that wrote this list, because the current old-layer runs ask 3,367 and miss 55, which is 52 plus 3.
- **The scene needs:** the 52 BVH builder programs whenever ray tracing is on. The FidelityFX 29 are not needed on the Series X profile.

## 3. Container versus stored record: what differs in meaning (X-659)

**What matches.** The hardware stage is the same in every joined pair: store stage 0 is a container PS (9,992), 1 is VS (1,341), 2 is mesh/NGG (7,498), and 7 is CS (2,680). There is no stage merging and no change of pipeline mode between the two.

**The differences in meaning:**

| | container compile | store compile | consequence |
|---|---|---|---|
| **Vertex fetch** | 787 container vertex programs (400 sampled: VS and ES) call a **fetch subroutine** (`s_swappc_b64 s[4:5], s[4:5]`). The driver builds that subroutine from the pipeline's input layout. | Only 1 of 1,342 store VS has the call. The fetch is compiled in for the record's input layout. | Translating a container needs the pipeline's **input layout** to stand in for the fetch. The old translator's "fetch step" does this (ENTRY-LEADS §2). |
| **Pixel exports** | The container carries **export patches per colour format** (ZERO, 32_R, 32_GR, 32_AR, 32_ABGR, FP16, UNORM16, SNORM16, UINT16, SINT16 _ABGR) for each render target. | The store program has the format of its pipeline compiled in. | A container translation must take the export format from the pipeline's render-target formats. |
| **Pixel position input** | Float pos_x/y. | Fixed-point position (pos_fixed_pt) in 284 of 789 record pairs (X-647). | Only an optimisation for programs that use integer pixel coordinates; no meaning change. |

**Not seen:** culling or other semantic additions in the store compiles. Registers, scheduling and offsets differ throughout (400 of 400).

**Answer.** A container's translation can stand in for the record everywhere, as long as it is fed the pipeline state that the store compile baked in:
- the input layout, for the fetch;
- the render-target formats, for the export patch;
- the rect and other topology handling at draw time (X-652).

Where those are not available at translation time, the translation must be keyed by pipeline state, as the console's own cache is.

## 4. One store key against its container, and what selects a compute variant (X-663, X-664)
**The pair (X-663).** Store key `79590f3a3d6339e1` (index.tsv line 1309) has layout hash `bef8fca6d8285cf87ee304bfdbe78210`.
- Exactly one of the 26,503 containers has that HASH: entry 2 at 0xc29ab50, `indirect_diffuse_lighting:CS_ScreenProbes_TraceRays_RayBinning_BVH_Mixed_ShaderBinning_WithFar_43a82a92_Wrapped`.
- That container carries no other key, so the join cannot have picked a wrong sibling here.

**Walk 5 in the kit listing of that container** (`dumps\bef8fca6….lst`):
- intersect at 0x3CA4, loop back to 0x39F0, last block near 0x4200–0x42A8, which matches lane F's 0x4220;
- the walk keeps a running nearest t (`v_min_f32 v53, v30, v48`, then `v_cmp_lt_f32 s0, v28, v30`) under node mask 0xff.

That is the form of a closest-hit walk, not first-hit. Lane F's "first-hit" reading of the container should be rechecked against these lines. If it holds after that, the difference lies in how the walk is decoded, not in which container is joined.

**Where the key comes from (X-663, part 2).**
- The 64-bit key at the shader object's +0x18 is not in the SGD5 pack.
- The effect loader `FUN_14247b6c0` reads each effect's shader-object records raw from the `.fxc` file into its object array (effect+0xce8, then fixes up the pointer at +0x10). So the key is stored in the effect file (inferred from the raw read).
- The effect files sit in common.rpf and its siblings. Each entry is encrypted with its own context: {u32 key id 0x10000029..0x30, kind 0x11, 16-byte IV, encrypted head 0x400}.
  - Those keys use a second white-box cipher (blob magic 0x2718ce5d, cipher class `FUN_14171fd00`).
  - Lane D's pack reader does not implement that cipher (work/fxc is my attempt; it stops there).
- **So the exact map from the game's own data needs either:**
  - (a) that cipher, implemented the way kind 0x10 is in pack.rs; or
  - (b) one run with a log at `FUN_14247fd30` (compute) and `FUN_142479760` (graphics) of {shader object +0x18, BLAKE3-16 of part 0}. This covers every program the run creates.
- The count of wrong layout-hash joins waits on one of those.

**Compute creation (X-664).**
- **Cache miss** (`FUN_14247fd30` → device slot 62): the desc is a plain {root signature, CS bytecode = the container from part 0, node mask 1, no cached blob, flags 0}.
- **Cache hit:** `FUN_142480050(cache, object +0x18)` returns the pipeline made from the record (slot 67), looked up by the program key alone.
- No pipeline state, define or flag is passed either way, so nothing at creation selects behaviour inside a compute program.
- **For compute,** the record keyed K and the container in the object with key K are two compiles of one program. Any difference in meaning between them would be in the compiles themselves, not in anything the game selects.
