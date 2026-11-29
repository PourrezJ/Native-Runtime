# Lane I1, round 3g: row C2, loads across a buffer view's end

Branch `lane3/i1-bounds` (worktree `native-lanes\c-gfx`), from orch cac859b, with orch merged in (`c41af34`). Nothing
pushed, no game or card runs.

| commit | what |
|---|---|
| `333d616` | gfx tests: `bounds_probe`, run on WARP (`loads_across_a_views_end_on_warp`) and, ignored, on the card (`card_loads_across_a_views_end`, `VICTORY_CARD=1`) |
| `de9575d` | xlate: a raw load of several dwords lowered as one-dword loads. **Dropped** on the card's answer (per dword): reverted on this branch in `fe4af31`, no cache rebuild for it |

**Answer in short.**
- The console checks a **raw** view's range **per dword**: inside the end, the memory; past it, 0.
- On the PC, what a load across a view's end returns is up to the device. WARP returns the bytes past the end.
- A load wholly past the end reads 0 on every device. So one-dword loads give the console's answer on any card.
- The card test says whether the 3080 already answers per dword. If it does, drop `de9575d`; if not, keep it and
  rebuild.

## (1) The console driver (Ghidra 8092, xgs12_10.dll) [verified by decompile]

**The chain.** Slot 18 is `D3d12Device_CreateShaderResourceView` → `D3dDevice_CreateShaderResourceView` →
`CResourceView::ComposeResourceView` (0x18006e220) → `MakeBufferView` (0x1800ca290) for every buffer view.

**What `MakeBufferView` writes in the 4-dword buffer descriptor:**

| dword | holds |
|---|---|
| 0, and the low 16 bits of 1 | base address |
| 1, bits 16 to 29 | the stride (`desc+0x40 & 0x3fff`) |
| 2 | the record count (`desc+0x3c`) |
| 3, bits 28 and 29 (GFX10's OOB_SELECT) | 3 (`0x30000000`) when the stride is 0; else 1 (`0x10000000`) |

**What the description holds.**
- With a description (`D3dDevice_CreateShaderResourceView`, view dimension 1), `desc+0x38/0x3c` come from
  FirstElement and **NumElements**, and `desc+0x40` from **StructureByteStride**.
- With no description, the record count is the buffer's width in bytes, stride 0. For a resource marked structured
  (flag 0x40) it is width ÷ stride.
- So a D3D raw view (`StructureByteStride` 0) gets OOB_SELECT 3, and a structured view OOB_SELECT 1.
- The typed view's stride field was not traced.

**What the range check answers** (GFX10 / RDNA 2 buffer range checking, the ISA's rule; the console cannot be tested
from here):

| view | OOB_SELECT | rule | dwords inside | dwords past |
|---|---|---|---|---|
| raw (stride 0) | 3 | out of range when the dword's byte offset ≥ the record count, each dword of a multi-dword load checked alone | the memory | 0 |
| with a stride (structured) | 1 | only the index is checked (index ≥ records); the offset inside an element is not | the memory | **the memory**: a raw or offset read past a one-element view's end, at index 0, reads the bytes after it |

- **Open:** whether the driver turns a raw view's NumElements (in 4-byte units) into bytes before `MakeBufferView`.
  The code read passes NumElements as it is; the no-description path uses bytes. If it does not convert, a raw view
  would check against a quarter of its bytes, which no shipped game would survive. So read it as bytes.

## (2) The card test, for you to run

`bounds_probe` (gfx tests.rs):
- an upload buffer of 64 dwords, word i = `0x100 + i`, read through **table** views (root views have no bounds):
  - view 0: raw, 12 bytes;
  - view 1: structured, stride 12, one element;
  - view 2: typed R32_UINT, three elements.
- One thread stores: raw `Load4(0)`, `Load4(4)`, `Load2(8)`, `Load(12)`; structured `Load(0)`, `Load(1)`; typed
  `Load(2)`, `Load(3)`.
- `bounds_answer` prints "per dword (in-bounds dwords kept, the rest 0)", "the whole load 0" or "other", then the
  words.

**WARP's answer** [verified]: words `[100, 101, 102, 103, 101, 102, 0, 104, 102, 0, 0, 100, 101, 102, 0, 0, 0, 102,
0]`.
- So **other**: `Load4(0)` returned 0x103, from past the 12-byte view; `Load4(4)` returned `[0x101, 0x102, 0, 0x104]`.
- Wholly-out loads were 0, and so were the structured and typed elements one past. The WARP test asserts only these
  and the in-bounds words.

The command (in the worktree; the card's alone):
```powershell
cd "C:\Claude\Victory 30FPS Playable\native-lanes\c-gfx"; $env:VICTORY_CARD = '1'; cargo test --profile diag --offline -p gfx --lib -- card_loads_across_a_views_end --ignored --nocapture
```
Read the lines `CARD <adapter name>: raw Load4/Load2 across the end: …` and `CARD words: […]`.

## (3) The fix by class

**If the 3080 prints "per dword":**
- The wide loads already give the console's answer on the target card.
- **Drop `de9575d`**: no cache rebuild and no extra loads. `333d616` stays (the probe and its record).

**If it prints "the whole load 0" or "other": keep `de9575d`.**
- xlate's `Lower::buffer` lowers a raw `buffer_load_dwordx2/x3/x4` as 2 to 4 one-dword `rawBufferLoad`s, each with
  mask 1, at offset + 4k. This covers no index, and a stride-1 index (a raw buffer read by byte).
- Each dword is then wholly in or wholly past the view, which every device answers as the console does.
- Structured reads (an index with a stride) keep one load: the console checks only the index there, and Direct3D
  zeroes an element past the end on both WARP and, presumably, the card (the probe prints it).
- Test `a_raw_load_across_a_views_end_keeps_the_dwords_inside_it` (xlate intersect_tests.rs, WARP):
  - a 3-dword view over 8 dwords;
  - `buffer_load_dwordx4` at 0 and `dwordx2` at 8 give `[d0, d1, d2, 0, d2, 0]`.
- Mutation check [verified]: without the split, WARP gives `[d0, d1, d2, d3, d2, 0]`, the dword past the view.
- **Cache:** xlate changed, so the engine cache's `source=` key changes and the cache is rebuilt from the store
  (x23).
- **Cost:** every raw multi-dword buffer load in every converted program becomes 2 to 4 loads (same bytes, more
  instructions). Measure it on the frame line after the rebuild.

**Not covered by either: structured views on the console read past their end.**
- The console's index-only check means a program reading a structured (or, if strided, typed) view raw past its last
  element reads the bytes after the view.
- Our PC views stop at the view's end and read 0 there.
- Which of run 14's 2,055 lines are that form is not in the log (the contract line names the program's reach and the
  game's size, not the view's form). Named here, not fixed.
- Matching it would mean extending such a view's raw twin to the end of its home.

## Tests

At `c41af34` (`--profile diag --offline -j 6`, `VICTORY_WARP=1`, idle priority) [verified]:
- gfx, three runs, each `ok. 71 passed; 0 failed; 9 ignored` (9 ignored: the new card test is one of them);
- host `ok. 34 passed`;
- xlate `ok. 405 passed; 10 ignored` and `ok. 11 passed`.

One earlier gfx attempt did not compile: rustc's "Allocation failed" (STATUS_STACK_BUFFER_OVERRUN) while the machine
was under memory pressure. It was not a code error; the same tree compiled and passed three times after it.

---

# Round 3g, part 2: run 19's view rows (orch 7a2bcaf merged: `8a9f6fb`)

| commit | what |
|---|---|
| `b661f30` | mem `buffer_home`; gfx `home_parts` uses it (a buffer's part is never a texture); the null-view fills classed by the game's own record |
| `f02e7fd` | xlate: a structured access steps by the view's own stride. **The engine cache must be rebuilt** (xlate changed) |

| row (run 19) | what it is | whose | done |
|---|---|---|---|
| views whose dimension does not fit the resource handed to the driver (made null), **1,120** | the game's raw buffer views (R32_TYPELESS, the raw flag) of buffers it placed at addresses where a texture's home starts (a 32x1 R8 1D; a 960x128 BC7 2D). gfx's `home_parts` took the address's home part by part with `mem::home`, which answers the texture, so the buffer's first part, and its real resource, was a texture | ours | fixed: `mem::buffer_home` answers the memory under a texture (an enclosing buffer home, or the region's memory up to the texture's end), never the texture; none where no buffer holds the bytes (then the existing "no home of its own" stop gives a card buffer of its own, zeros) |
| table entries given a null view **7,534** (draws 1,085) | all 32 logged fills are "never written". The programs: `PS_TiledWeathering…WET_UNDERWATER…` (17 lines, table 1 entries 0 to 16) and its VS, `VS_TiledLighting`, `PS_SSSResolve` (8), `MS_VS_TransformD`. The contract's unwritten-entry check fired for the weathering PS's entries 0, 2, 3 | not shown yet | classed for the next run (below) |
| a buffer entry of another form **16** | the ped material programs (`PS_DeferredPedTextured…`, 4 programs) read table 1 entry 2 or 3 as 4-byte structured elements; the game's view there has a **576**-byte stride | ours | fixed: xlate took the stride from the program; the console's buffer instructions take it from the descriptor. Now index x the view's stride (slot table t255) |
| a texture entry of another dimension **16** | `PSPointLight` and `PSCapsuleLight` read table 1 entry 5 as a Texture2DArray (dim 5); the slot holds a TextureCubeArray view (dim 10) | ours to make; not done | below |
| fewer bytes than the program reads **2,071** | row C2 above | raw views: none to do (the card answers per dword) | strided views: counted from the next run (part 3) |

## The null-view fills: on the console too, or lost by us?

**What "never written" means.** gfx made no view at that slot. Then either:
- the game never wrote it either, so its record is zero and the console reads a null descriptor (zeros), as our
  null view does;
- or the game wrote the 32 bytes itself without a call. The constant-buffer and table writers of X-569 can do this
  when the device byte is clear. gfx sets it, but other writers are not ruled out.

**Now each fill reads the game's record at the slot and is counted:**
- `gfx: null views given at entries whose game record is zero (the console reads a null descriptor there too)`: our
  fill is the console's answer;
- `gfx: null views given at entries whose game record holds bytes gfx never saw made (the game wrote it itself, or
  another slot's)`: a lost descriptor;
- both are verdict rows;
- the logged line (first 32) now gives the game slot and the record's four qwords, so a non-zero record can be decoded
  by hand (a buffer descriptor: base, stride, records, OOB_SELECT, as section 1).

**Test:** the R9 part of `the_worlds_calls_run_through_our_tables_on_warp`. Four holes; one has bytes written into the
game's record, and the counts are 3 zero and 1 game-written.

**The fix by class follows the next run's split:**
- zero records need nothing;
- game-written records need gfx to decode the console descriptor at use, the way slot 70 makes a view at an address.

## The cube-array entry read as a 2D array (point and capsule lights)

**Console:** a cube array is a 2D array of 6N slices, and the image descriptor's type field is all that differs. A
program declaring Texture2DArray samples the slices by face index, which works.

**PC:** a TextureCubeArray SRV read through a Texture2DArray declaration is a type mismatch (undefined).

**Fix by class (not done; it needs a host slot of its own):** a *dimension twin*, the way raw twins work.
- A slot holding a cube or cube-array view also gets a 2D-array view of the same texture (all 6N slices) in a twin
  host slot.
- Programs that declare the array form read the twin through the slot table's second run.
- The pieces exist: views.rs twins, the slot table's twin run, and xlate's `raw_twin` choice by declared kind.
- 16 checks over two programs, so this is the point and capsule lights' shadow or projection maps.

## The picture's faults (torn shape in the sky, trees present then gone)

Neither is tied to any of these rows by evidence. Two guesses, unproven:
- trees vanishing could be alpha-tested foliage reading a null view, where alpha 0 clips the whole draw;
- the torn sky shape could be views read from a wrong ring chunk (lane I2's F14).

The next run's game-record split and the logged fill lines are what can confirm or rule out the first.

---

# Round 3g, part 3: after the card's answer (orch 85d8f4e merged: `e0fdba3`)

| commit | what |
|---|---|
| `fe4af31` | revert of `de9575d` (the per-dword split): the 3080 answers per dword, as the console does |
| `77237d7` | gfx contract: a short buffer entry names its view's form; those of structured or typed views counted apart |

**Row C2 closed for raw views.** The card printed "per dword (in-bounds dwords kept, the rest 0)". `333d616` is in
orch as `ffebd98`; the merge kept one copy of the probe.

**Structured and typed views, past their end: counted, not changed.**
- The contract's short-entry line (`gfx: contract: a buffer entry with fewer bytes than the program reads`) now ends
  `found <bytes> (<form> view)`, the form being `raw`, `structured of N bytes` or `typed of N bytes` (the same words as
  the form row).
- A new counter, and verdict row: `gfx: contract: buffer entries with fewer bytes than the program reads whose view
  is structured or typed (the console checks only the index there: it reads the bytes after the view, ours 0)`.
  It counts the subset of the 2,071 kind whose view is not raw.
- **Read in the next run:** that row against the short-entry row. If it is 0, the structured case does not arise and
  nothing more is owed. If not, the logged lines (first 64 by layout) name the programs and the view's form; then a
  strided view's raw twin is extended to the end of its home, for those programs' raw reads only.
- Test: in `buffer_views_in_the_programs_form`, a structured read reaching 200 bytes of slot 0 (structured, 160
  bytes) counts 1 short and 1 strided; a raw read reaching 100 of slot 2 (raw, 64) counts 1 short and 0 strided.

**Null-view rows of run 19: done in part 2** (`b661f30`). The fills are classed by the game's own 32-byte record at
the slot (zero, or bytes gfx never saw made), with a verdict row each and the record in the logged line. The fix
by class waits on that split: zero records need nothing; game-written records need gfx to decode the console
descriptor at use.

**Cache:** only `f02e7fd` changes xlate on this branch now, so one rebuild covers it.

