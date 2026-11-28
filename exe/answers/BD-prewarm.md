# The game's own pre-warm list: format and how to join it to our pipelines (lanes B, D, C; ledger X-709; TOP10 item 4)

## The list
The list is the store file platform:/shaders/v2.d3d12PipelineCache, which is our `run\native-cache\shader\entry0.bin` (X-684). Its counts:
- **25,471 graphics records** (0x70 bytes);
- **2,693 compute records** (0x18 bytes);
- the blobs and code pieces those records name (X-685).

Lane D's `crates/shader/src/store.rs` already parses every field below.

Graphics record (store.rs `Graphics`):

| offset | field | use |
|---|---|---|
| +0x00 | u64 K0 (`hash`) | the game's pipeline-cache key (below) |
| +0x08 | u32 packet blob | → desc pPacket / PacketSize |
| +0x0c | u32 metadata blob | → desc pMetaData / MetaDataSize (input semantics such as "POSITION", "COLOR") |
| +0x10 | u64 P (`hashes[0]`) | the program key: the shader object whose load pre-warms this record |
| +0x18, +0x20, +0x28, +0x30 | u64 K1..K4 (`hashes[1..4]`) | the state keys the cache compares (below) |
| +0x38 + 8k, k = 0..6 | (u32 code piece, u32 layout blob) | stage k, in the **kit order PS, VS, GS, ES, HS, LS, FS**; 0xffffffff = none |

**Stage fill over the 25,471 records:**
- 13,383 PS+VS;
- 10,726 PS+GS (GS here is the NGG primitive stage, i.e. the game's vertex shader compiled for NGG);
- 1,336 GS only;
- 24 VS only;
- 2 PS+VS+FS (FS = the fetch subroutine, X-700).

## What the game hands slot 57, and when
- **When:** a shader object with program key P loads (`FUN_142476e20` → `FUN_1424771a0(mgr, P)` → `FUN_1424772f0`). The game then queues every record with that P. Job `FUN_1424774c0` calls device slot 57 once per record. **So the order of slot-57 calls is the game's own pre-warm order, in load order.**
- **Desc** (`D3D12XBOX_DESERIALIZE_GRAPHICS_PIPELINE_STATE`, 0x108 bytes, built by `FUN_14248f680`):
  - +0x00 root signature (the same object slot 86 later gets);
  - +0x08/+0x10 the packet;
  - +0x18/+0x20 the metadata;
  - then 7 × 0x20 stage entries in the order PS, VS, GS, ES, HS, LS, FS. Each entry is code pointer and size into the game's 256-aligned copy of the code area (mgr+0x50), plus the stage's layout blob.
- **Where the record's keys sit:** the desc is node+0x40 of a 0x148-byte node. So **K0 = the u64 at desc − 0x28** (node[3]), **P = desc − 0x30** (node[2]), and K1..K4 = desc − 0x20 .. − 0x08. K0 is unique over all 25,471 records, so it names the record. The packet pointer does not: only 5,680 distinct packets, one shared by up to 171 records.
- **On success**, the game inserts {K0, 0, K1, K2, K3, K4, pipeline} into its graphics pipeline cache. That is the map `FUN_142479f40` reads: list end mgr+0x68, buckets +0x78, mask +0x90. It is not the code block, which is the separate copy at mgr+0x50.
- **At first use**, `FUN_142479760` calls `FUN_142479f40(mgr, K1', K0', state)` before slot 86:
  - **K1 equal:** the cached pipeline is reused (AddRef), and slot 86 is never called.
  - **K1 differs:** only the differing state parts go to **slot 55**. K2 (depth-stencil) is compared against the game's state table 0x1475a58d0 and K3 (rasterizer) against 0x1475a5080; K4 is blend (X-713) (CreateDerivedGraphicsPipelineStateX) as override records, with the cached pipeline as base.
- **On failure** (ours today, gfx `dev_cached_graphics` → E_FAIL), the node is skipped and the pipeline is made at first use through slot 86 (X-421).

## The packet is not a fixed struct
- Its size varies: 380–520 bytes in 14 sizes; 388 and 396 are the most common. There are only **5,680 distinct packets** for 25,471 records, so a decode has 5,680 state blocks to cover.
- It comes in two families, told by word +0x04 = 4 (13,409 records, VS forms) or 6 (12,062, NGG forms).
- Values are GFX10 register words. For example, +0x7c = 0x00cc0010 in the VS family is CB_COLOR_CONTROL (ROP3 copy, normal mode). Per-word profile: work/packets.txt (script work/packets.py).
- **Answering slot 57 with a real pipeline therefore needs the packet decoded into D3D12 state:** blend, depth-stencil, rasterizer, target formats and sample state. The kit has no layout for it: it is the console driver's own serialization. That decode is a separate lane X job (field diff over 25,471 records plus AMD's public register layouts), not done yet.

## What can be built now, with no packet decode
Join the game's list to our recorded slot-86 descriptions (lane C's library, c3) by shader identity. Then each slot-57 call becomes the trigger to build those pipelines at load.
1. **Record → containers.** For each stage, the record's layout blob → `store::layout_hash` → the shaders.rpf container with that layout hash (X-328; lane D: 18,665 of 18,676 distinct layout hashes match).
2. **Library key side.** Our slot-86 descriptions carry the same containers (VS/PS bytecode from the shader objects) and the root signature. Their layout hashes give the same join.
3. **Format of the pre-warm list we build:** one row per graphics record: {record index, K0, P, root-signature key, layout hash per filled stage (PS, VS, GS, FS)}. Compute: {record index, hash, CS layout hash}.
   - At a slot-57 call, gfx reads K0 at desc − 0x28, which gives the record (K0 is unique). It still answers E_FAIL, and queues every library pipeline whose (root, stage layout hashes) match.
   - The draw's later slot-86 call then finds it made.
4. **What this leaves:** a record whose shader pair was never recorded by any run has no state to build from. Those wait for the packet decode, or are made at first use as today. The share is measurable at once: records joined vs library entries.

## Ownership
- D: the record ↔ container join (store.rs + layout hashes), and the row file above from entry0.bin.
- C/B: the slot-57 trigger in gfx and the library's lookup by (root, layout hashes).
- X: the packet decode, if the owner wants slot 57 answered with the game's own state rather than our recorded one.
