# Lane I1, round 3j: round 3g part 3 onto orch, run 32's null-view split and the descriptor decode

Branch `lane3/i1-desc` (worktree `native-lanes\c-gfx`), from orch `37f3088` (still orch's tip). Nothing pushed, no game
or card runs. **Complete:** suites in, and lane W's w-r3n read (section 3: one invariant broken, the fix named).

| commit | what |
|---|---|
| `c922e13` | (3g `f02e7fd`) xlate: a structured access steps by the view's own stride. **The engine cache must be rebuilt** |
| `5f84614` | (3g `77237d7`) gfx contract: a short buffer entry names its view's form |
| `f17e18d` | (3g `1316007`) gfx contract: short entries counted by the game view's form (structured; typed apart); a structured reader of a structured view of another stride is not named |
| `c83bde2` | gfx: a null-view fill's game record decoded by the console's descriptor rules: zero / reads as null on the console / a descriptor gfx never saw made (counted, decoded in the log) |

## (1) Round 3g part 3 on orch

**How the commits came over.**
- Cherry-picked from `lane3/i1-bounds`.
- `f02e7fd`'s test sat beside the dropped `de9575d` test in `intersect_tests.rs`. Only the stride test was kept.
- `contract.rs` conflicted with lane S's newer `LAYOUT_NOT_KNOWN` text: orch's text kept, and the counters added.
  The verdict rows came over as the final pair (structured, typed); no `SHORT_STRIDED` is left.

**What the cache rebuild changes (`c922e13`, xlate):**
- **Which programs change:** every converted program with a structured buffer access through a table entry, in
  the block "a structured buffer by its used-resource entry's stride".
- **The index:** it now scales by the view's own stride, read from the slot table's stride word (t255,
  `VIEW_STRIDE_BITS`), and falls back to the program's declared stride when the word is 0.
- **Why the whole cache:** the translator's `source=` key changes, so every program is rebuilt from the store.
- **What it fixes:** run 19's form row, 16 checks over the four ped material programs (`PS_DeferredPedTextured…`).
  They read table 1 entry 2 or 3 as 4-byte elements over a 576-byte-stride view, and read the wrong element.
- **For every other structured access:** the same bytes as before (the view's stride equals the declared one), plus
  one load of the stride word per access.
- **The contract:** `f17e18d` no longer names a structured reader of a structured view of another element size, so
  that form row should drop to 0 for the ped materials.

**The new verdict rows to read**, against the short-entry row (2,071 in run 19):
- `... whose view is structured (the console checks only the index there: ...)`. If it is not 0, extend those views'
  raw twins to the end of their home (round 3g part 3).
- `... whose view is typed (the console's range check for it not traced)`.

## (2) Run 32's null-view split, and the decode

**Run 32's counts** (`logs\native\run32.log`, the final counter block):

| record kind | fills |
|---|---|
| zero (the console reads a null descriptor too) | **3,133** |
| holds bytes gfx never saw made | **2,433** |

**What those bytes are.**
- The log names the first 32 fills. 10 of them hold non-zero records, and **all 10 have only dword 0 set**:
  `0x1f40`, `0xe60c` (twice), `0xc7d0`, `0x1cff`, `0x19260`, `0x2f6`, `0x1a`, `0x10f1f`, `0x10e24`. Dwords 1 to 7
  are zero.
- In shape these are the game's descriptor free-list links (X-548: lock-free free lists of descriptor slots, a u32
  index in a freed slot).
- So the logged ones are freed or reused slots, not lost descriptors. That is shown for the 10 logged; the other
  2,423 are not logged.

**What the console reads there** (GFX10 rules, RDNA 2 ISA; inferred from the ISA, not tested on a console):
- **as a buffer descriptor:** dword 2 is NUM_RECORDS. At 0 every access is out of range and returns 0, whatever the
  base in dword 0.
- **as an image descriptor:** dword 1 carries the format (bits 20 to 28) and the width, dword 2 the size, dword 3 the
  type. With dwords 1 to 7 zero the format is 0 (invalid) and the type 0. That is a null image, and it reads 0.
- Our null view gives the same answer.

**The decode, built (`c83bde2`).** `engine::console_record(rec, buffer)` classes each fill's game record:

| class | what | counter |
|---|---|---|
| 0 | zero | `gfx: null views given at entries whose game record is zero (...)` (unchanged) |
| 1 | reads as null on the console: dwords 1 to 7 zero, or a buffer entry with record count 0 | `gfx: null views given at entries whose game record is not zero but reads as a null descriptor on the console (...)` |
| 2 | a descriptor that reads memory | `gfx: null views given at entries whose game record is a console descriptor gfx never saw made (decoded in the log: a lost view)` |

- Each counter is a verdict row; class 2 replaces the old "holds bytes" row.
- Class 2 is also logged with its fields (first 32), as `gfx: a console descriptor gfx never saw made at table T
  entry E of program P: ...`:
  - a buffer: base, stride, records, dword 3;
  - an image: base (×256), format, width, height, type.

**Not built: making a PC view from a class-2 descriptor.** That needs:
- the console's 9-bit image format mapped to DXGI;
- the texture found by its base address (the slot-70 path);
- the dimension from the type, and the mips and array range from dwords 3 to 5.

Build it once the next run shows class 2 above 0. Its log lines then give the formats and types to cover. If class 2
is 0, the 2,433 were all null on the console and nothing was lost.

**Test** (the R9 part of `the_worlds_calls_run_through_our_tables_on_warp`):
- Four holes: two zero records; a buffer entry holding a free-list link (`0x1f40`); a texture entry holding an image
  descriptor.
- The counts are (2, 1, 1).
- Unit cases of `console_record`:
  - a buffer with only dword 0 set: class 1;
  - a buffer with records `0x2403c`: class 2;
  - a buffer of 0 records with a base: class 1;
  - an image with dword 1 set: class 2.

## (3) Lane W's class 2B in pending.rs (w-r3n, `dc0f888`): read in full, checked against the code

**One invariant broken, and the fix.**
- `remake_pending` makes a replaced view again with the **old** description (`p.view`, saved at `made_over`).
- It goes through `dev_view_at` / `dev_uav_at`, and their texture arm checks only the dimension (`view_fits`), not
  the format.
- Replacement is triggered when the game describes **another format family** or more levels at the address
  (w-r3n §1: run 26: 4,748; run 29: 5,023). So the remade view can carry a format outside the new texture's
  castable list.
- On the console that is harmless: the old descriptor's format bits read the new memory. On the PC it is an
  invalid SRV or UAV: a debug-layer error, undefined on the card.
- **Fix:** in the remake path, when the view's format is not the new texture's own format and not in its castable
  list, make the view null and keep it pending (counted), as when no texture is there. Do not make it with the
  stale format.
  - The castable list is the one the texture was made with (`casts(d)` in `pc_desc1`).
- **Read in the next run:** any debug-layer "format not compatible" message on a view at an address
  (`run<N>.d3d-messages.tsv`) after the first replacement.

**Kept [verified by reading the code]:**

| invariant | how 2B keeps it |
|---|---|
| per-slot facts stay with their slot | the remake goes through the game's own entry with the game's handle, so `set_facts`, `set_remainder`, `set_address`, `set_twin`, the slot table's stride word and the owner are all set by the normal path |
| the null-view fill accounting | `fill_holes` calls `remake_pending` before its `holds_own` check. A remade slot holds a view of its own, so it is never counted as a fill. A remade-null view is counted by lane W's own counters (`MADE_NULL`, `REPLACED`), not mine |
| the release holds (3h, 3i) | `homes_changed` only moves notes. The old texture goes through stream's `release_after_recorded`, so lists that recorded the old view still hold it, and a list recorded before the change and run after it is covered (w-r3n §1 "not covered", second point) |

**Lock order: no deadlock.**
- `homes_changed` runs with stream's lock held and takes `OVER`, then `KEPT`, one after the other (leaf locks).
- `remake_pending` gets its copy from `pending::due` and releases `KEPT` before it calls `dev_view_at`, which may
  reach mem or stream. Inside that, `made_over` and `keep` take only the same leaf locks.

**A small gap, not an invariant of mine.**
- `homes_changed(va, len)` finds views by their address in `[va, va + len)`. A view whose address lies below `va`,
  over a texture that reaches into the changed range, is not moved.
- Stream changes a texture's home from its start, so this should not arise. Lane W can assert it.

**Lane W's other points**, outside my files:
- the mem suite's parallel abort, once in four;
- the four scattered records.

## Tests [verified]

At `c83bde2`, the tip, orch `37f3088` under it: `--profile diag --offline -j 2`, `VICTORY_WARP=1`, idle priority,
CARD-RUN absent.
- gfx, three runs (parallel threads), each `ok. 81 passed; 0 failed; 9 ignored`;
- host `ok. 34 passed` and `ok. 12 passed`;
- xlate `ok. 405 passed; 10 ignored` and `ok. 11 passed`;
- `a_structured_load_steps_by_the_views_own_stride` is among the 405 (run alone too: ok).
- mem is unchanged here, so it was not run.
