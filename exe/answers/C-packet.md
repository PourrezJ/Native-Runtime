# The store record's packet: which words set which state (lane C, lane B; ledger X-713; follows X-685, X-709)

Data: `run\native-cache\shader\entry0.bin`, 25,471 graphics records. Scripts:
- `work/packets.py` (per-word profile);
- `work/packkeys.py`, `work/packkeys6.py` (which words each record key fixes);
- `work/packvals.py` (the values);
- all forms: `work/packet-forms.txt`.

Register names are AMD's public GFX10 register layouts, matched on the bit fields of the values seen.

## The record's state keys (correction to X-709)
Grouping records by a key and checking which packet words stay fixed inside every group shows what each key covers:

| key | covers | groups (VS family, 99 words) |
|---|---|---|
| K1 rec+0x18 | the whole packet (unique per record) | 6,816 |
| **K2 rec+0x20** | **depth-stencil** | 11 |
| **K3 rec+0x28** | **rasterizer** | 5 |
| **K4 rec+0x30** | **blend** (8 targets) | 25 |

So X-709's "K2 depth-stencil, K3 blend" was half wrong: **K3 is rasterizer and K4 is blend.**

## The two families and their fixed offsets
Word +0x04 = 4: the VS family (VS+PS, 13,409 records). Word +0x04 = 6: the NGG family (GS+PS, 12,062 records). Inside a family the state words sit at the same offsets for every size. Only words after them (shader registers) vary in number.

| state | register (GFX10) | VS family | NGG family | values seen |
|---|---|---|---|---|
| depth-stencil | DB_DEPTH_CONTROL | +0xb8 | +0x10c | 0x007007f0 depth off; 0x007007e2 Z on, GEQUAL (reverse Z), no write; 0x007007e7 Z on + write + stencil; 0x002002f1 stencil EQUAL front and back |
| | DB_STENCIL_CONTROL | +0xbc | +0x110 | 0, 0x00080080, 0x00030030 |
| | DB_STENCILREFMASK front / back | +0xc0 / +0xc4 | +0x114 / +0x118 | 0x0100ff00 (mask ff, write 0, op 1); 0x01ffff00 (write ff) |
| rasterizer | PA_CL_CLIP_CNTL | +0x9c | +0xf0 | 0x00080000 (DX clip space); 0x0c080000 (+ near/far Z clip disabled = depth clip off) |
| | PA_SU_SC_MODE_CNTL | +0xa0 | +0xf4 | 0x00201a40 no cull; 0x00201a42 cull back; poly offset front+back enabled |
| | depth bias scale / offset (float) | +0xac / +0xb0 | +0x100 / +0x104 | 0 / 0; 0x3b449ba6 (0.003) / 0x41e80000 (29.0) |
| blend | CB_BLEND0..7_CONTROL | +0xd0..+0xec | +0x124..+0x140 | 0x80000000 off; 0xe5010504 SRC_ALPHA / INV_SRC_ALPHA, alpha ONE / INV_SRC_ALPHA, separate alpha; 0xe5010508, 0xe1000104, 0xf1010f01 … |
| | SX_MRT0..7_BLEND_OPT | +0x100..+0x11c | +0x150..+0x16c | 0x06000600 (blend off); 0x01510154 … (one per target, follows CB_BLEND) |
| colour | CB_COLOR_CONTROL | +0x7c | (in the family-6 tail) | 0x00cc0010 (ROP3 copy, normal) |
| | CB_TARGET_MASK (likely) | +0x78 | | 0x0000000f, 0xff, 0x1f |

- **Header:** words +0x00..+0x0c are a header that names the family: +0x00 = 0x4005d800/08/10 and +0x04 = 4 or 6. Its section descriptors are not decoded.
- **Not found in the packet:** render-target DXGI formats and sample count. Likely they come from the metadata blob (rec+0xc). That blob starts with a hash, then counts, then the input semantics ("POSITION", "COLOR", …), so it is the input layout at least. Its layout is not decoded.
- **Not decoded:** topology. Shader registers and program ids are in the variable tail.

## A shorter road than decoding: the game's own state tables
At first use, `FUN_142479f40` compares a cached pipeline's keys with the draw's state objects:
- K2 against `[0x1475a58d0 + 8·idx] + 8`;
- K3 against `[0x1475a5080 + 8·idx] + 8`;
- the blend records at 0x1475a96fd.. (8 per-target entries).

When they differ, it builds slot 55's override records from those same objects, in Direct3D 12 form. So the **game keeps every depth-stencil, rasterizer and blend state as an object whose +8 is that key**, next to its Direct3D 12 description:
- gfx can resolve K2/K3/K4 to Direct3D 12 state by finding the game object with that key, with no packet decode;
- the slot-86 stream builder `FUN_14086f090` (X-160) fills its blend (+0x88), rasterizer (+0x1e0), depth-stencil (+0x210), formats (+0x280) and topology (+0x278) from the same objects.

The tables' layouts (index → object, the object's description offset) are the next read if you want this route.

## How the game makes the slot-86 stream at first use
It does not use the packet. `FUN_142479760` hashes the draw state, asks the cache (`FUN_142479f40`), and on a miss fills the stream with `FUN_14086f090` from:
- the shader object's containers (VS/PS/…);
- the state objects above;
- the input layout;
- the bound render-target formats.

So the packet is only the console runtime's input. The state objects are the reference to match.

## Everything the slot-86 stream takes, and where it comes from (X-717)
`FUN_14086f090(stream, drawkey, layout)` fills the 0x2b0-byte stream from one **draw key** (param 2) and the shader program object. All offsets below are verified in the decompile (cc/cy-14086f090).

| stream part | from |
|---|---|
| root signature (+0x08) | program object +0x80; the program object is drawkey +0x08 |
| VS (+0x18), PS (+0x30), DS (+0x48), HS (+0x60), GS (+0x78) | containers at program +0x08, +0x10, +0x20, +0x28, +0x18, unwrapped by `FUN_14086f8e0` (the 0xDCE7 inflate, X-700). **If the VS container's +0x50 has both bits 0x0300000000000000, the VS subobject becomes type 0x18 (MS) and the HS one 0x17 (AS): a mesh pipeline** |
| blend (+0x8c, 0x148 bytes = D3D12_BLEND_DESC) | `[0x1475a7ee0 + 8·(u16 drawkey+0x18)] + 0x10` |
| sample mask (+0x1dc) | 0xffffffff |
| rasterizer (+0x1e4) | `[0x1475a5080 + 8·(u8 drawkey+0x1c)] + 0x10`, 0x2c bytes |
| depth-stencil1 (+0x214) | `[0x1475a58d0 + 8·(u16 drawkey+0x1a)] + 0x10`, 0x38 bytes |
| sample desc (+0x254/+0x258) | code (u8 drawkey+0x1d & 0x7f) − 1 < 17: count = 1 << byte table 0x1461edb14[4·code], quality = u32 table 0x1461eda68[4·code]; otherwise 1 / 0 |
| input layout (+0x260) | `FUN_14086fa70(stream, layout param 3, drawkey+0x10 vertex declaration, program)` |
| topology type (+0x27c) | u32 table 0x1461edaac[u8 drawkey+0x1e] (< 21), else 4 |
| target formats (+0x284, 8 × u32) | the 8 bytes at drawkey+0x1f, one DXGI format per byte; count (+0x2a4) = last non-zero + 1 |
| depth format (+0x2ac) | u8 drawkey+0x27 |

**Draw key:** +0x08 program, +0x10 vertex declaration, +0x18 u16 blend index, +0x1a u16 depth index, +0x1c u8 raster index, +0x1d sample code, +0x1e topology, +0x1f..+0x26 target formats, +0x27 depth format. `FUN_140b5a5d0` hashes it into the pipeline key from:
- the three state objects' keys (+8 of each);
- the sample and topology codes, through table 0x1475a4870;
- a 9-byte hash of the formats;
- the vertex declaration;
- the program.

## The three state tables
| table | index | objects | key → index map | refcount | creator |
|---|---|---|---|---|---|
| rasterizer | u8 | `[0x1475a5080 + 8·i]`: +0x08 key, +0x10 D3D12 desc | open addressing at [0x1475a5078], capacity [0x1475a5070] (power of 2, grows at 75 %), count [0x1475a5074]; 16-byte slots {u64 key, u8 index}; probe = fmix64(key) folded (h>>33 ^ h) & (cap−1), then linear | u16 0x1475a52f0[i]; free list 0x1475a538c / head 0x1475a53da | `FUN_1411bca50`: key = `FUN_144db9200`(compact desc, 16 bytes); compact desc kept at 0x1475a53dc + 16·i |
| depth-stencil | u16 | `[0x1475a58d0 + 8·i]`, same object form | same scheme (`FUN_1424757b0` releases) | | `FUN_1411bc690` (by its table reference; not read) |
| blend | u16 | `[0x1475a7ee0 + 8·i]`, same object form | same scheme (`FUN_1456ff9b0` releases) | | `FUN_141819290` (by its table reference; not read) |

**To resolve a record's K2 / K3 / K4:** look K up in that table's map. A hit gives the index, then the object, then the Direct3D 12 desc at +0x10.

## Are the tables filled when slot 57 runs?
**Not necessarily.**
- States are made on demand by the game's material and effect code, refcounted, and released at 0 (`FUN_1424755a0`).
- Slot 57 runs when a **shader object** loads (X-709), which can come before the materials that make its states.
- So at slot-57 time some keys will miss. For a miss, gfx can hold the record and finish it when a state with that key is created: watch the three creators, or check the maps again at first bind.
- What the record does not give is the vertex declaration and the root signature object.
  - The root signature is in the slot-57 desc +0x00.
  - The input layout must come from the metadata blob (not decoded), or from the shader object's vertex declaration once a draw names it.
