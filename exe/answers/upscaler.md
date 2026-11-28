# The upscaler (lane X, for the orchestrator)

Facts: LEDGER X-632. Decompiles: `exe\work\up\`. Descriptor names are from the public headers in `C:\Claude\tools\fidelityfx\v2.3.0\include\`.

## The deciding fact: on the Series X profile the game does not use FSR

**How it chooses:**
- FUN_1407e93f0 picks the upscaler kind, and FUN_1407e93b0 maps kind → object.
  - **Kind 6** is the engine's own **TAA upscaler** ("TAA2U"/"TAA2"; table 0x146300bf0, singleton 0x147b99040).
  - **Kind 7** is **FSR** (table 0x146300b50, singleton 0x147b98e08).
- The rule:
  ```
  kind = 6
  if (FUN_140075140())                         // ConsoleMode kind == 6
      kind = (supportMask & 0x40) ? 7 : 6      // FSR's slot 1 always sets 0x40
  ```
- FUN_140075140 is `FUN_1455deb88() == 6`, the ConsoleMode read (X-21, X-22). Kind 6 is ConsoleMode 0x60, the smaller console. Our host answers 0x64 (kind 7, Series X), as the profile rule requires.

**Result:**
- **Series X:** always the TAA2U object, at render scale 2/3 (X-641). ffxCreateContext is never called.
- **Series S:** FSR 4.1.1.
- **Re-selection:** both FUN_14290b210 and FUN_14290b2a0 re-run the choice and initialise the chosen object through its slot 2 (FUN_14575a080).

**Render resolution:**

| profile | upscaler | render size | upscale size | where |
|---|---|---|---|---|
| Series X | TAA2U object ("TAA2" when the sizes match) | output × 2/3 (obj+0x90, clamped to [0.2, 1.0], truncated) | output × 2/3 (obj+0x94) | slot 9 FUN_1428f1e70, slot 10 FUN_1407e9440, slot 11 FUN_1407e9380 |
| Series S | FSR | output × 2/3 per axis | output | slot 10 FUN_1428ef680, slot 11 |

**Corrected (X-641):** the Series X render scale is **2/3**, not 1.0. The constructor FUN_1456d9d80 sets obj+0x90 = 1.0, but TAA2U slot 9 (FUN_1428f1e70) then sets +0x90 = 2/3 (0x3f2aaaab) and +0x94 = max(FUN_141fb4300(), 2/3). FUN_1407e92f0 calls slot 9 every time, before slots 10 and 11. See Addendum 1.

The output size passed in comes from FUN_1407e92f0, called by FUN_141de4030, which hands both queries the same output width and height.

## Questions 1-5, answered for the FSR path (used on the Series S profile only)

### (1) ffxCreateContext (slot 2, FUN_1428ef1d0)
The descriptor chain, in order:

| descriptor | type | contents |
|---|---|---|
| ffxCreateContextDescUpscale | 0x10000 | flags = +0x145 → HDR (bit 0), +0x147 → DEPTH_INVERTED (bit 3), +0x148 → DEPTH_INFINITE (bit 4), +0x146 → AUTO_EXPOSURE (bit 5); maxRenderSize = (+0xf8, +0xfc); maxUpscaleSize = (+0x100, +0x104); fpMessage = 0 |
| backend descriptor | 0x01000002 | the device [0x148759d00]. A console backend id: the PC header's DX12 backend is 0x00000002 |
| ffxCreateContextDescUpscaleVersion | 0x1000b | version 0x1001001 = 4.1.1 |

- **No allocation-callbacks descriptor** (0x3) is passed.
- **The size fields:** +0xf8..+0x104 have no direct writer besides the constructor's zero, so they come through the object pointer (open). They are also passed to FUN_14575a260.

### (2) ffxDispatch (slot 12, FUN_1428ef700)
Type 0x10001.

**Resources and command list:**

| field | source |
|---|---|
| commandList | the context's list, ctx+0x127c8 (created on demand by FUN_140188430) |
| color | arg[0] |
| depth | arg[1] |
| motionVectors | arg[5] |
| exposure | arg[6], only when the auto-exposure byte +0x146 is 0 |
| reactive, transparencyAndComposition | the class's own targets +0xb0 and +0xc8, made by the FSRCreateMasks effect when byte +0x98 is set |
| output | +0x88, else +0x58 |

**Sizes:**
- renderSize = the color texture's dimensions at its mip.
- upscaleSize = the output's dimensions.

**Camera and jitter:**
- jitterOffset = +0x118 / +0x120, indexed by frame. The class computes it in slot 8 (FUN_1428ef560): from query 0x10005, or from its own R2 sequence (0.7548776, 0.56984025) when byte +0x149 is set. It is passed to the projection as (2·jx, −2·jy).
- **Corrected:** the jitterOffset passed is (−jx, −jy), the negated jitter. motionVectorScale = (1.0, 1.0).
- **Corrected:** frameTimeDelta = arg[7], not cameraNear. cameraNear/cameraFar = the two floats at arg[8], swapped when +0x147 (depth inverted) is set. cameraFovAngleVertical = arg[9]. viewSpaceToMetersFactor = 0.

**Other fields:**
- enableSharpening = (+0x130 > 0); sharpness = +0x130.
- preExposure = 1.0.
- reset = byte arg+0x3d.
- flags = byte +0x144.
- After the dispatch, the jitter index advances: frame % phaseCount.

### (3) ffxQuery

| query | type | what the game does with the answer |
|---|---|---|
| GETJITTERPHASECOUNT | 0x10004 | stores it at +0x10c; overridden by +0x22c when that is not −1 |
| GETJITTEROFFSET | 0x10005 | per frame; unless +0x149 selects the class's own sequence |
| GPU_MEMORY_USAGE | 0x10008 | slot 13, FUN_1428f0610; added to the memory stat [0x147bb4908] |

### (4) When ffxCreateContext fails
The return value is **not checked**. The game goes on and dispatches on a null context.

### (5) Table 0x146300b50
Yes, this is the FSR class that owns all of it (17 slots):

| slot | function | role |
|---|---|---|
| 0 | FUN_1428ef1a0 | |
| 1 | 0x145ebe2d0 | sets support bit 0x40 |
| 2 | FUN_1428ef1d0 | create |
| 3 | FUN_1428ef470 | destroy (ffxDestroyContext) |
| 4 | FUN_1428ef530 | |
| 5 | FUN_1428ef550 | returns +0x150's resource |
| 8 | FUN_1428ef560 | jitter |
| 10 | FUN_1428ef680 | render size |
| 11 | FUN_1428ef6f0 | upscale size |
| 12 | FUN_1428ef700 | dispatch |
| 13 | FUN_1428f0610 | memory query |
| 14 | FUN_1428f0670 | reads four tunables 0xb068cea0, 0xdf76acb7, 0xd1ff91c9, 0x553f984f |
| 15 | FUN_1428f0700 | |
| 6, 7, 9, 16 | | return 0 |

Its sibling, the TAA2U table 0x146300bf0, has the same layout (slot 10 render size, slot 11 upscale size).

## What this means for the port
- **Replicate the console:** on the Series X profile the console picture is TAA at 2/3 resolution followed by a spatial upscale (X-641). So the Series X target needs no FSR at all; our host just has to serve the TAA2U path.
- **If FSR is wanted on PC:** it is an extra beyond the console, a forced gap to be named as such. The engine's own switch is the one branch in FUN_1407e93f0 (or answering ConsoleMode kind 6, which also changes the memory profile, so it is not acceptable).


## Addendum 1: exact conventions for DLSS (primary) and FSR 4 (backup) (X-642)

Our upscaler replaces what the console runs on the Series X: the TAA2U object, kind 6. The game's own FSR integration (kind 7, the Series S path) states the same buffers' conventions to an upscaler, so both are cited. Every line gives the instructions that produce it.

### Jitter
- **Producer:** TAA2U slot 8, FUN_1406e30d0. The mode is obj+0x1b0, which the constructor sets to **3** (0x1456d9df1 `mov eax,3`, stored at 0x1456d9e98). There is no other direct writer.
- **Mode 3 (R2 sequence):** j = frac(n·(0.7548776, 0.56984025) + 0.5) − 0.5, where n = obj+0x1b4[frame slot DAT_14a210d10].
- **Modes not used on the console:**
  - Mode 1: a fixed 8-entry table, in 1/16 px: (1,−3) (−1,3) (5,1) (−3,−5) (−5,5) (−7,1) (3,7) (7,−7).
  - Mode 2: Halton(2,3) − 0.5; n = 0 gives (−0.5, −0.5).
  - Any other mode: 0.
- **Units:** render-resolution pixels, in [−0.5, 0.5). The jitter is kept at obj+0x190 + slot·16.
- **Sequence length (obj+0x1c0):** 8 in mode 1. Otherwise trunc(8·(w₂/w₁)²), with w₁ = obj+0x44 and w₂ = obj+0x4c (create FUN_1413f3f60). With equal sizes, as on the Series X, it is **8**.
- **Projection:** FUN_1406e3250 receives (2·jx, −2·jy) and stores it per frame slot at +0xc. It stores the half-difference from the previous frame at +0x24, which is the jitter delta in pixels.
  - So the projection is offset by +2jx and −2jy, with y flipped. That is the usual NDC jitter form, divided by size downstream (that division is not traced).
- **DLSS:** the jitter offset is in pixels, scale 1, with the sign the game gives FSR, (−jx, −jy). This assumes DLSS uses the same sign convention as FSR. **Inferred: settle it on a run** (a static scene must not shimmer).
- **FSR:** the game passes **(−jx, −jy)** (FUN_1428ef700, the sign-xor before ffxDispatch).

### Motion vectors
- **Producer:** the velocity pass PS_VelocityFill_4f86a26b (container 6b6d4e3a…, kit listing). The camera's previous clip position is M·(p, 1), where M = CB1 +0x1a0 (4×4) and p = interpolated attr0.xyz × CB0[0x38]. That M is the previous frame's view-projection is inferred from the pass and from how it is used. v2/v3 are pos_x/pos_y, by the listing's ADDR 0x302 (the container compile; see answers/kit-entry.md, top section). Then:
  - prevUV = (x/w·0.5 + 0.5, y/w·(−0.5) + 0.5);
  - **out = prevUV·(CB0[0x44], CB0[0x48]) − SV_Position.xy**;
  - written as R16G16 float (v_cvt_pkrtz_f16_f32, exp mrt0 compr).
- **Meaning:** pixels at render resolution, pointing from the current pixel to its previous position (previous minus current, y down).
- **Scale:** the game gives FSR motionVectorScale = (1, 1), so the buffer is already in pixels. **DLSS:** mvScale = (1, 1).
- **Jitter:** the game creates FSR without MOTION_VECTORS_JITTER_CANCELLATION (bit 2) and without DISPLAY_RESOLUTION_MOTION_VECTORS (bit 1). So the game declares the vectors render-resolution and free of jitter. **DLSS:** MVJittered = false, low-res MVs.
- **Not read yet:** which matrix CB1 +0x1a0 holds (jittered or not) in the object passes' own velocity programs. The form above is the full-screen camera pass.

### Exposure
- FSR is created with AUTO_EXPOSURE: byte +0x146 = 1, set by the FSR constructor FUN_1456d9c20 (dword 0x01010100 at obj+0x144).
- So no exposure texture is passed, and preExposure is the constant **1.0** (local_124).
- **DLSS:** auto-exposure on, preExposure 1.0, no exposure texture.

### Depth
- **Inverted** (byte +0x147 = 1) and **not infinite** (+0x148 = 0): reversed Z with a finite far plane.
- cameraNear/cameraFar come from the two floats at arg[8]. **The game swaps them when depth is inverted** before they reach FSR.
- cameraFovAngleVertical = arg[9], in radians per the FSR field.
- **DLSS:** depth inverted = true.

### Colour
- HDR (+0x145 = 1) and not NON_LINEAR_COLORSPACE, so the input is linear HDR scene colour at render resolution. The dispatch flags are +0x144 = 0.
- **DLSS:** IsHDR = true, linear.

### Masks
- reactive = obj+0xb0 and transparencyAndComposition = obj+0xc8. The FSRCreateMasks effect makes them when +0x98 = 1, and only on the FSR path.
- TAA2U has its own entity mask: CS_TAA2_EntityMask, CopyEntityMask, UnpackEntityMask and PS_TAA2_UpscaleEntityMask.
- **DLSS:** no masks are needed. If they are wanted, the FSR mask pass is the source.

### Sizes, as real numbers
- **Output:** W×H = the render settings' +0x114/+0x118 (FUN_141de4030). They are passed **unscaled**, as param_5/6 of FUN_1407e92f0.
  - Corrected: the ratio table (0x14655bc78/0x14655bcb4, selected by setting 0x1485642b4, default 0) only pre-fills DAT_1499fecf8/fc. FUN_1407e92f0 overwrites both from param_5/6 on both branches, so the table does not reach the upscaler sizes.
- **Series X:** render = trunc(W·2/3) × trunc(H·2/3), and the TAA output is the same size. For a 3840×2160 output that is **2560×1440**.
  - The final step to output size is a spatial upscale (PS_TAA2_SpatialUpscale / …WithDithering), not a temporal one.
- **Series S (FSR):** render = W·2/3, upscale = W.
- **DLSS or FSR on the Series X profile:** render 2560×1440 → output 3840×2160, a 1.5× ratio, which is DLSS "Quality". The output W×H is whatever our swapchain gives +0x114/+0x118; a run should log it.

## Follow-up 2: making the Series X take kind 7, FSR (X-643)

### The smallest patch
- In FUN_1407e93f0 the choice ends with `call 0x140075140; … mov ecx,7; sbb ecx,0; test al,al; mov eax,6; cmovne eax,ecx`.
- Replace the `test al,al` at **0x1407e941f** (RVA 0x7e941f, file offset 0x7e881f, bytes `84 c0`, fnv1a64 `09d7b007b6510b09`) with **`or al,1` (`0c 01`)**.
- ZF is then always clear, so kind = (supportMask & 0x40) ? 7 : 6 = 7, because FSR's slot 1 sets 0x40.
- FUN_140075140 (the ConsoleMode-kind-6 test, 70 call sites) and the ConsoleMode answer are not touched.

### What differs between kinds 6 and 7

| | kind 6 (TAA2U object, Series X) | kind 7 (FSR) |
|---|---|---|
| render size | output × obj+0x90, which slot 9 sets to 2/3 | output × 2/3 (slot 10, FUN_1428ef680) |
| upscale size | output × obj+0x94 = 2/3, so no temporal upscale | output (slot 11) |
| who sets them | FUN_1407e92f0 calls slots 9, 10 and 11 of the chosen object, every time | the same |
| jitter | R2 (mode 3), length 8 at equal sizes | FSR's GETJITTEROFFSET query, or the same R2 (+0x149 = 1, set by its constructor). Length = query 0x10004, unless +0x22c ≠ −1 (the constructor sets −1) |
| targets | its own TAA history; the entity mask | the FSR context's own; reactive/transparency +0xb0/+0xc8 when +0x98 is set |
| depth, motion vectors | the same buffers: arg[1] and arg[5] of the dispatch | the same |
| last step to output | the spatial upscale pass | FSR output (+0x88, else +0x58) |

**Downstream readers of the kind:**
- 17 functions call the current-kind getter FUN_145400190 or read 0x147b98470. They are listed in work/up/kind-readers.tsv.
- Most hand the kind to FUN_145400180, the kind → object lookup.
- Three compare it directly:
  - **0x141002fcb:** `cmp eax,7; cmove edi,ebx`, with ebx carrying the flags 0x1b300 | 0x200004. These are extra resource or pass flags used only with FSR.
  - **0x140aa1256:** `cmp eax,7; sete cl` picks the float at [rdi+8] or [rdi+0x10] into +0xcc. This is a per-kind tunable.
  - **0x14119ad44:** `cmp eax,6`.
- These three sites are the only places where the patch changes behaviour beyond the choice itself. Their meaning (the flag word, the float pair) is still open.

### The kind-6 render scale's writers
- The static search is complete. There are two writers:
  - the constructor FUN_1456d9d80 (0x1456d9dd4, 1.0);
  - **slot 9, FUN_1428f1e70.** At 0x1428f1e78 it sets +0x90 = 2/3. At 0x1428f1e8f it sets +0x94 = max(FUN_141fb4300(), 2/3); FUN_141fb4300 returns 2/3 on the Series X and 1.0 on the Series S.
- No other code writes +0x90 or +0x94 through the singleton or the lookup. So no run watch is needed: the scale is fixed at 2/3.

### The TAA pass's programs (names from containers.tsv)
- **Compute, entry 2:**
  - TAA2:CS_TAA2_Resolve_dcad0c81 (2e154552…) and its upscaling twin TAA2U:CS_TAA2_Resolve_dcad0c81 (6299aa07…);
  - CS_TAA2_Sharpen_f954e59e;
  - CS_TAA2_PrepareFrameStats_f3fe77a8;
  - CS_TAA2_EntityMask_3afc8e4f, CS_TAA2_CopyEntityMask_c47fede6, CS_TAA2_UnpackEntityMask_e4c55487.
- **Pixel and vertex:**
  - PS_TAA2_Blit_08f754c8;
  - PS/VS_TAA2_SpatialUpscale_08f754c8 and PS_TAA2_SpatialUpscaleWithDithering_08f754c8;
  - PS/VS_TAA2_UpscaleEntityMask_563cfccb.
- **Velocity:** PS/VS_VelocityFill_4f86a26b.
- Lane D's lifter refuses the TAA2U resolve (dfecd962…) with "image_load with r128, tfe, lwe, a16 or d16".
