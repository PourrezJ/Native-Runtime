# Is there a graphics layer above the driver calls? (lane X, LEDGER X-605..X-610)

Asked by the orchestrator for the owner: is there an `sga`-style back end in the exe whose functions a PC back end could replace whole? This is a read-only survey.

Scripts are in `work\sga\`:
- `body.py`: the functions that call the driver.
- `ctxscan.py`: every instruction that uses the context's fields.
- `boundary.py`: who calls the back end.
- `spots.py`: where the hard spots sit.
- `overlap.py`: the inlined state writes.

Their outputs sit beside them (`*.tsv`, `*summary.txt`).

## Verdict: (b), a partial seam, and a usable one
The exe has a back end that names itself (`sga_xbsx`). It sits behind one per-thread graphics context, and it is not inlined through the engine. The seam has two halves.

- **Calls (replaceable whole).** All driver work happens in **138 functions (121 KB)**, and the engine enters them at **943 call sites from 503 functions**. Four draw entry points take 671 of those sites. Resource and view creation, pipelines, present, fences, heaps, the descriptor-table fill and the constant uploads each sit in one to a few of these functions. They are reached by direct calls, not tables (3 data references in all), so each is replaced at its entry with a hash-checked patch site, as we already do.
- **State (a data layout, not calls).** The engine sets render state inline, in **447 functions outside the back end**. Each writes a state field of the context and sets or clears a bit in its dirty mask (ctx+0x12520/0x12528), against a committed copy 0x80 bytes further on. Nothing is called until a draw: the draw flushes the dirty state through the callback at ctx+0x122c0, then writes PM4 straight into the list buffer.

So a PC back end at this level would:
1. Replace the ~138 back-end functions: about 20 draw/dispatch entries, 2 state-flush callbacks, list open/close/submit, and the creation, present and fence functions.
2. Keep the context struct's state fields and dirty bits as its input, read at flush time.

That surface is far smaller than the driver's slot tables plus PM4 packets plus the fast-path buffer writes we answer now. The cost is that the context's state layout must be mapped field by field (one struct, TLS+0x12a8), because the engine writes it directly.

Not behind the seam:
- The memory model: game GPU addresses inside the start-up pools, the card reading p2 data by address (X-570), and CPU-written frame-gate cells (X-551).
- Those stay with lane B's memory work at any level.

## 1. The pipeline cache (X-605)
- **The name.** `sga_xbsx` (0x146778a37) is used only by FUN_141992e80, which puts it into a path buffer. FUN_141992e20 then appends "final", and FUN_143751e70 builds the shader/pipeline file names with it, next to a version string "0x65F41EDD". It sits in a platform-name table with "_xboxseriesx", ":xbsx" and "Xbsx".
- **The paths.** `.d3d12PipelineCache` (0x14678331a) is appended by FUN_14554cc50. Its only caller, FUN_145a161e0, sets two path globals once: 0x1475e7a10 and 0x1475e7b10. FUN_145a161e0 is reached from the jump table in FUN_140938790.
- **Load.** FUN_14248f400 opens 0x1475e7a10 (FUN_141972d70) and reads a 0x80-byte header.
  - It keeps the file only if all four match the back-end object: u32 version at +0, a string at +4 (against obj+0x10), a string at +0x24 (against obj+0x30), and a u64 at +0x48 (against obj+8).
  - On a mismatch it zeroes the header and sets +4 = 0x3f.
  - FUN_14248dc30 is the header-only check. FUN_14248e070 is the full load (42 KB): it reads 0x70-byte records into the vector at obj+0x1a0, with the count against obj+0x5a0.
- **Save.** No code reads 0x1475e7b10 again, and nothing else references 0x1475e7a10. No save path is reached through these globals (open).
- **Reading.** The two strings are probably the build and driver ids and the u64 a hash; that is inferred.

## 2. The back end's body (X-606)
- **138 functions, 121,187 bytes in all.** Each one calls a device, list, queue, allocator, fence, heap or other driver-object slot directly (98 functions, 196 driver call sites), or reads the context's list pointers (65 functions: ctx+0x127c8 direct list, ctx+0x12348 compute list; 150 instructions).
- **Size.** The median driver-caller is 329 bytes; the largest is 6,199 (FUN_142478440, device setup, 4,674 by pdata).
- **Location.** 37 of the 98 driver-callers sit in 0x142400000-0x1424fffff, which is the device setup, pipelines, present and pipeline-cache block. The rest spread over about 15 other regions, in ones to nines.
- **Command recording.** It is inside these functions. Each draw/dispatch entry loads the list from ctx+0x127c8 (or opens it with FUN_140188430 / FUN_142474a90), merges the dirty mask, calls the flush callback, and then writes packets into the list buffer, calling a list slot only when the buffer is full (X-230, X-462).

## 3. The boundary (X-607, X-608)
- **Entry points.** 125 of the 138 functions are reached from outside the set; 13 are internal only. There are 943 outside call sites, from 503 distinct engine functions. Only 3 functions are reached through data.
- **The busiest entry points** (sites / distinct callers). All take (ctx, small ints):

| function | sites | callers | what it is |
|---|---|---|---|
| FUN_140056a20 | 351 | 198 | draw on the direct list: (ctx, int, int, int) |
| FUN_145003f30 | 140 | 88 | set the thread's current context (TLS+0x12b8), sync it with ctx+0x12348 |
| FUN_14248ca90 | 111 | 65 | draw (ctx, p, int) |
| FUN_1451d1b40 | 69 | 52 | viewport and scissor state into ctx+0x718..0x728 |
| FUN_14248d000 | 29 | 13 | draw variant (ctx, p, int) |
| FUN_140274750 | 18 | 13 | draw (ctx, 3 ints) |
| FUN_14248ce00 | 17 | 14 | indexed draw (ctx, 4 ints) |
| FUN_14013e340 | 12 | 11 | dispatch on the compute list (ctx, x, y, z) |
| FUN_14517a290 | 81 | 70 | immediate vertices (X-569) |

- **State flush.** 20 functions read ctx+0x122c0: the draw and dispatch family, FUN_14248cbe0..d500, FUN_14555e640/e800 and others. The callback is set to FUN_144e30830 or FUN_144fb9b00 (writers at 0x1455c11dc and 0x1455c11fc). Both are 171-172 bytes.
- **The context.** It is per thread, at TLS+0x12a8 (FUN_1401399d0, FUN_14006fa80, FUN_1455bf0c0). Some engine objects hold it at their own +0x9bb0 (FUN_14538aef0: param_1[0x1376]).
- **The inlined part (X-608).** 490 functions touch the dirty mask ctx+0x12520 (4,252 instructions); 447 of them are outside the back end (841 KB). The pattern is the same everywhere: compare a state byte at ctx+0x1236c.. with the committed copy at ctx+0x123ec.., set the byte, then set or clear its bit in ctx+0x12520 (for example bit 19 for 0x1236c, bit 18 for 0x1237d). FUN_141f78060 sets the mask bits 0x700000f0ff wholesale (marks all dirty).
  - These are inlined state setters, not driver calls. A PC back end does not have to touch them if it reads the same fields at flush.
  - ctx+0x12198 (an atomic counter, ±0x4000000 around the flush) is touched by 483 functions, 452 outside the back end.

## 4. The hard spots (X-609)

| spot | where | reached by | replace whole? |
|---|---|---|---|
| Texture/buffer creation at game addresses (device slot 133) | FUN_14193de10 (1,481 B), FUN_141e86440 (1,200 B), FUN_1456f7fc0 (139 B) | 3 + 1 + 1 (a tail jump) | yes: 3 functions |
| Committed resources (27, 127) | FUN_142481aa0 | 1 | yes |
| Views (17-21) and views at addresses (70, 71) | 6 + 7 small wrappers (48-574 B): FUN_140164ee0 (12 sites), FUN_1416475f0 (9), FUN_144ecc800 (6), ... | 1-12 each | yes: about 13 functions |
| Descriptor-table fill (X-241) | FUN_144d9efd0 (544 B), reached only through the thunk FUN_144d9efb0 | 4 sites, 6 callers | yes. But X-241's six inlined copies of the 32-byte record copy are outside it; those stay as data writes |
| Descriptor tables from the ring (X-569) | FUN_142484aa0 (45 B) | 2 | yes |
| Per-frame constants (X-569) | FUN_144d9f510 (284 B) through the thunk FUN_144d9f500 (ctx+0x12780) | 2 | yes |
| Buffer data (X-569) | FUN_144d9f200 (434 B) through FUN_144d9f1f0 | 2 | yes |
| Immediate vertices (X-569) | FUN_14517a290 (432 B) | 81 sites, 70 callers | yes: one function |
| Pipelines (62, 86) / cached pipelines (57, 67) | FUN_142479760, FUN_14247fd30 / FUN_1424774c0, FUN_142480050 | 1-2 each | yes: 4 functions |
| Present (78-81) | FUN_14247ab10, FUN_142481e90, FUN_1424826a0, FUN_1424845b0, FUN_142490080, inside FUN_142478440 | 1-4 each | yes: about 6 functions |
| Fence (36) / heaps (14) | FUN_141d0b2b0 / FUN_141c744f0, FUN_141cf3280, FUN_141f75f60 | 1-2 each | yes |
| Page pool and frame gate (74) | FUN_141e6c110 (951 B) | 1 | the call: yes. The gate cell itself is written by the processor inline (X-551): no |
| Memory waits | the game waits on its own events with WaitForSingleObject (lane C's dump; work\callat.py) | engine-wide | not a graphics-layer item |
| p2 data read by GPU address (X-570) | engine-side layout (FUN_140399be0) | engine | no: a memory-model item |
| Release of resources and memory | through the objects' own slot 2; the device global's release only in FUN_142478440 | per object | per object, through the gfx tables (no single function) |

## 4b. Added from lane C (requests\C-sga-callers.md) and X-576
- **Per-frame constants.** The main upload is FUN_144e3d460, with 271 call sites from 199 functions. It goes to FUN_1400378c0, which takes ring space with FUN_144d9f3e0, does the memcpy, and builds the CBV with FUN_144da8e70 (X-576). This is one function, so it can be replaced whole at its entry. FUN_144d9f510 in §4 is the smaller ring user.
- **Fence value cells.** The game polls them as memory: 5 fences, about 1,524 polls a present. Like the X-551 gate cell, this is below any seam; the PC back end must keep those cells current.
- **Pipeline creation.** All of it goes through device slot 86 at +0x2479a8d: 52,462 pipelines in a 26-present run. Each is first asked of the cache (device 57 graphics, 67 compute), which answers "failed" today. These are the 4 pipeline functions of §4, so a back end at this level owns pipeline creation and caching outright.
- **Lane C's three questions, still open:**
  - whether 0x1400320e0..0x140032520 and 0x1400bfa70 are one class's methods, and its method table;
  - whether the 0x142474500..0x142490a20 band is one object built in the device set-up, and its entries;
  - whether slot 70's six view writers share one caller.

## 5. Limits
- **What is measured.** The census is driver slots reached through the device globals, the list call census, the object globals, and the context's list fields. A driver object held in a register or a structure that no census covers can still be missed. The run's listener (calls.tsv) is the check on that.
- **Packet writes.** Packets written into list buffers by code that receives the list pointer as an argument, rather than loading it from the context, are not excluded. The 65 list-field readers include the X-230 root-bind writer FUN_140032130.
- **Names.** "draw", "viewport" and "set context" come from the argument shapes and the fields touched, not from symbols. No class names are in the exe.

## 6. The device byte at +0x18 and the per-frame constants record (asked by the orchestrator; X-613, X-616)
**What DAT_148759d00 points at.**
- It is the device object the game got from D3D12XboxCreateDevice: on PC, gfx's own object.
- It is written only at 0x142478621 in FUN_142478440 (X-76).
- The test is `mov rcx,[0x148759d00]` then `cmp byte ptr [rcx+18h],0` (0x144d9f5dc and the 10 others). So the byte is +0x18 inside that object, not a field next to the global.

**Who writes the byte.**
- gfx writes 1 at device creation: crates/gfx/src/lib.rs, in the device-creation function (`*(o as *mut u8).add(0x18) = 1`, since 2da7491; the X-112 note sits beside it).
- No game code writes it. A search of the device-global loads finds only reads (work\dev18.py).
- On the console the byte belongs to the driver's device object. Which value retail uses cannot be read here, because d3d12_xs is not in the dump.
- The record path is the console's fast path. It is written in the console GPU's own descriptor format.

**What it switches: 11 functions, 2 kinds.**
- **CBVs, device slot 17:** FUN_14006dc20, FUN_142478440, FUN_144d9f510 (ring constants), FUN_144da8e70 (the CBV builder of the main constants: FUN_144e3d460 → FUN_1400378c0 → here), FUN_144e6d0a0 (its twin), FUN_144eeccb0.
- **Single descriptor copies, device slot 24:** CopyDescriptorsSimple(1, dst, src, 0), in FUN_144e31bb0, FUN_144fd2b50, FUN_144fd2bf0, FUN_144fd2c60, FUN_14555eb70.
- **Byte 0:** the game writes the record itself. For a CBV that is 16 bytes, {VA | 1<<52, (size+15)/16 | 0x2403c00000000}. For a copy it is the 32-byte record.
- **Byte non-zero:** the call.
- It is not the switch for every descriptor write. The six inlined 32-byte copies of X-241 and the view wrappers (slots 18-21, 70, 71) do not test it.

**Which path runs today.** With gfx's 1, all 11 sites call. The main constants (271 sites) reach gfx as slot-17 calls; there is no hole. Lane C's 51 slot-17 calls in a menu run fit this, since few constant uploads happen in the menu. Lane C has confirmed the byte is 1.

**Checking BACKEND.md, "What I read myself in FUN_144d9f510".** Verified, with two corrections.
- **Arguments:** (ctx+0x12780, slot, src, size). The thunk FUN_144d9f500 adds 0x12780. Verified.
- **Ring take:** FUN_144d9f3e0(ctx, size, 0x10) takes the ring space, then memcpy. Verified.
- **FUN_140006b10(ctx, slot, dst, 0):** verified.
- **The 0x40-byte slot record** at ctx+0x7440 + slot×0x40 (ctx+0x12780 − 0xb340):
  - +0x08 u32 = size >> 4. This truncates; only the CBV's own size word rounds up, (size+15) >> 4.
  - +0x0c u16 = (old & 0xf000) | 0x10.
  - +0x14 u32 = the copy's offset from the ring base [0x1475df1b8].
  - +0x20 u64 = 0.
  - +0x38 = pointer to the CBV record.
  - The function returns the record's address.
- **Correction 1:** the descriptor record this function writes is **16 bytes** (two qwords), not 32. The 32-byte records belong to the slot-24 copy path.
- **Correction 2:** the GPU address is [0x1475df138] + (dst − [0x1475df1b8]), the ring's card base plus the offset.
- **The slot-17 call:** rdx = &{VA, size rounded up to 16}, with the record pointer still in r8 as the destination. The view is made into the 16-byte record itself.

**FUN_140006b10(ctx, slot, ptr, flag).**
- It stores ptr at ctx+0xdb40 + slot×8, the slot's current constants pointer.
- Before storing, if the slot already held a pointer, `(FUN_144da9f50(ctx) & flag) == 1`, the lock word [ctx+0x12198] has no 0xc000000 bits and FUN_144e88f60(ctx) is true, it waits until the lock word's state reads 0x2000000 and flushes (FUN_140056cb0).
- FUN_144d9f510 passes flag 0, so for the ring constants it only records the pointer.
- ctx+0xdb40.. is read and written only by FUN_140006b10 and its twin FUN_14004c8a0. That is from a displacement scan; an access through a moved base pointer would not show.
