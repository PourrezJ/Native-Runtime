# The vertex/primitive stage at pipeline creation (lane X, 2026-11-27; for lane B)

Ledger X-499..X-501.
- R2 = Ghidra decompile of FUN_14086f090 (`work\vp-a.c`), the builder of the 0x2b0-byte stream that device slot 86 receives (D-04, X-403).
- Subobject type numbers are D3D12_PIPELINE_STATE_SUBOBJECT_TYPE from d3d12.h.

## The stream the game builds (X-499)

| stream offset | subobject type | filled from (pipeline record `r`, program set `s = r+8`) |
|---|---|---|
| +0x00 / +0x08 | 0 ROOT_SIGNATURE | s+0x80 |
| +0x10 / +0x18 | **1 VS, or 24 MS** (see below) | shader object s+0x08 |
| +0x28 / +0x30 | 2 PS | s+0x10 |
| +0x40 / +0x48 | 3 DS | s+0x20 |
| +0x58 / +0x60 | **4 HS, or 23 AS** | s+0x28 |
| +0x70 / +0x78 | 5 GS | s+0x18 |
| +0x88 | 8 BLEND | 0x148 bytes from table 0x1475a7ee0[u16 r+0x18] |
| +0x1d8 | 9 SAMPLE_MASK | 0xffffffff |
| +0x1e0 | 10 RASTERIZER | table 0x1475a5080[u8 r+0x1c] |
| +0x210 | 21 DEPTH_STENCIL1 | table 0x1475a58d0[u16 r+0x1a] |
| +0x250 | 17 SAMPLE_DESC | count = 1 << table 0x1461edb14[(r+0x1d & 0x7f) − 1], quality from 0x1461eda68 |
| +0x260 | 12 INPUT_LAYOUT | FUN_14086fa70(r+0x10, s): the per-element table of the shader object |
| +0x278 | 14 PRIMITIVE_TOPOLOGY (type) | table 0x1461edaac[u8 r+0x1e] (default 4) |
| +0x280 | 15 RENDER_TARGET_FORMATS | 8 bytes r+0x1f..+0x26 (zero-extended); the count is computed in the stream |
| +0x2a8 | 16 DEPTH_STENCIL_FORMAT | u8 r+0x27 |

- The stream has **no** STREAM_OUTPUT, VIEW_INSTANCING, CACHED_PSO, FLAGS or NODE_MASK entry. Nothing console-specific is in it; the console runtime must choose the program form by itself.

## What marks the vertex/primitive stage (X-500)
- **One flag decides vertex vs mesh pipeline:** if `(shaderObject(s+0x08)+0x50) & 0x0300000000000000 == 0x0300000000000000` (bits 56 and 57 both set), then:
  - the stage-1 entry's type becomes **24 = MS (mesh shader)**;
  - and if s+0x28 is non-null, the stage-4 entry's type becomes **23 = AS (amplification shader)**.
  - Otherwise the entries stay 1 = VS and 4 = HS.
- So **a program in the first stage slot is a mesh shader exactly when its shader object's +0x50 has bits 56-57 set, and a vertex shader otherwise.** The same s+0x28 slot holds the HS of a tessellated pipeline or the AS of a mesh pipeline.
- **For the vertex form,** what the hardware stage is (legacy VS, or NGG/primitive "VS+GS merged") is not passed. As in D-04, it follows from which of DS/HS/GS are present (inferred).
- **What the game says about primitive export:** nothing beyond this. No subobject or argument carries an export or culling setting.
- Where the +0x50 word comes from: it is the shader object's flags word, filled when programs are loaded from the pack. Its other bits were not read.

## For lane B (X-501)
- To split your 7,498 programs by stage, test each program's shader-object +0x50 bits 56-57, or equivalently its pack record's matching flag:
  - **set** = mesh shader (MS), with the record in s+0x28 being its AS;
  - **clear** = vertex shader, with a DS/HS/GS present or not.
- When building the PC pipeline, put MS/AS programs in a mesh pipeline (D3D12 MS/AS subobjects, a PSO stream with no input layout or topology) and the rest in a graphics pipeline.
- The game still fills INPUT_LAYOUT and TOPOLOGY for mesh pipelines; ignore them there.
