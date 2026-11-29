# Lane I1, round 3b: textures inside another texture's home, views at address 0, the write watch

Branch `lane3/i1-alias` (worktree `native-lanes\c-gfx`), from orch 79a0973, orch 21510a6 merged in.
No questions are open. Nothing was pushed. No game or card runs were made.

## 0. First: every path that maps a game pipeline to a store program (the orchestrator's follow-up)

**Result:** only slot 67 picked a program by the game's record id, and that is fixed (`b94fdad`, orch 21510a6).

Slot 57's record id has the **same shift** (6 of 6), but gfx builds nothing from slot 57. Every other path keys on the
program's own bytes (the container digest). No new fix was needed. `068d683` adds a note on `dev_cached_graphics`
that a pipeline made there must find its programs by code.

Two keys appear in the table:
- **Digest**: the container digest (bytes 4..20 of the DXBC container, its checksum over the container's bytes),
  `shader::overrides::digest`.
- **Layout hash**: the container's HASH chunk, which equals the store program's layout hash.

| path | what the game's description names | what gfx keys on | evidence, lanes1 |
|---|---|---|---|
| slot 67, cached compute (2,689 calls) | the code at +0x28 (address) and +0x30 (bytes); a record id at +0x58 | was: the record id → index.tsv → layout hash → container. **Now: the code's bytes → store program → its container** | the code size was the **previous** store row's in 6 of 6 logged descriptions (round 3); pipelines 130 and 302's tables match the previous programs exactly |
| **slot 57, cached graphics** (25,450 calls) | two stages' code at +0x28/+0x30 and +0x48/+0x50 (address, bytes), the second only when the first is empty; metadata pointer/size pairs between; a record id at +0x138 | nothing: answered failed (X-420/421; the game makes the pipeline through slot 86) | the code sizes are those of the **previous** graphics record in the store's record table in **6 of 6** logged descriptions, never its own: f7808a66 [448, 384] vs own [768, 320] / before [448, 384]; 724532d9 [512, 512] vs [384, 448] / [512, 512]; 00869fa3 [320] vs [256, 1408] / [320]; 34aac233 [768, 320] vs [320, 320] / [768, 320]; 50112ddf [384, 320] vs [448, 512] / [384, 320]; c19a16b1 [384] vs [33792, 320] / [384] |
| slot 86, pipeline streams (81,504 calls; every VS, PS, DS, HS, GS place, and mesh programs at 0x10, 551 streams with mesh numbers moved) | each stage's container {type, pointer, length} in the stream | the container digest: `engine::program` → `shader::overrides::digest` → `dxil/<digest>.dxil` and `.bind` | pipelines.tsv: 2,463 stage entries (one per pipeline row and stage). The container the cache holds for the stage's layout hash has the same digest for CS 782/782, PS 778/778, VS 870/903. The 33 VS that differ are two containers sharing one layout hash; gfx uses the game's own digest, not the hash, so it builds the game's container |
| slot 62, compute from a container (18 calls) | CS {pointer, length} | the container digest | as above (CS 782 of 782 agree) |
| slot 101, state objects | DXIL libraries | answered failed (not converted) | — |
| slot 55, pipeline variants (X-414) | a base pipeline object and state records | answered failed | — |
| slot 88 | — | not answered | never called in lanes1 |
| the prebuild (25,471 graphics + 2,693 compute = the store's 28,164 records) | — | compute: every compute container in the cache, once each, by its file (no record id); graphics: the recorded slot-86 descriptions, by digest | the store's record→program pairing is read only for the "covered" count (`store_cover`). That groups each record's programs, which the shift does not change, but `prebuild-store-uncovered.txt` names each group by its neighbour's id. A label only: no game id is matched there |
| `shader::cache::pipeline_keys` / `dxil_for` (the non-engine path, not the runs') | — | the layout hash; variants chosen by input-layout fit and by programs sharing a store record | sharing is within one record's own codes, so it is unaffected by the shift. Not the runs' path (engine counters in lanes1 show the engine path) |

**The shift itself**: in both cached tables, the game's description carries record k's code beside record k+1's id.
- The store parse is not the cause. The compute record {hash, blob0, blob1, code, layout} gives consecutive, sensible
  blob and code indices (code +1 per record in 2,679 of 2,692 steps).
- A hash-at-the-end reading of the table would push the blob table, every one of whose 2,684 layout blobs checks
  (tag 0x43).
- So the game's builder pairs them so. The console builds from the code, so it never notices.

The one rule: a game pipeline's program is found by the bytes the game hands over, never by a record id or index.
That now holds on every path gfx builds from.

---

| commit | what |
|---|---|
| `f7315b4` | mem homes.rs: texture homes kept by exact base; contract kind ENTRY_AT_ZERO and its verdict row (the commit message says "wip"; `e04e52a` describes it) |
| `31725cc` | cherry-pick of `b94fdad` (slot 67 by code), now on orch as 21510a6; the merge took orch's copy |
| `e04e52a` | gfx writewatch.rs (VICTORY_VIEW_WRITE_WATCH), the tests for all three |
| `27f98fa` | merge of `orch` 21510a6: one conflict in tests.rs (orch's side empty), this branch's side kept |
| `068d683` | gfx: a note on slot 57 (its record id names the next store record; a pipeline made there must find its programs by code) |

Test results at `068d683` (`--profile diag --offline -j 6`, idle priority) [verified]:
- gfx, three runs, each `test result: ok. 51 passed; 0 failed; 7 ignored`;
- mem `ok. 39 passed`;
- host `ok. 34 passed`;
- `cargo build --profile diag -p app` finished.

Mutation checks, each failing as it should, then restored [verified]:
- Without the base lookup in `mem::find`, `overlapping_textures_keep_their_own_bases` fails at "the first texture's
  base, though the later ones took its range" (left None).
- Without the contract's ENTRY_AT_ZERO fail, `the_worlds_calls_run_through_our_tables_on_warp` fails at "a view made at
  address 0 that the program reads is named".

---

## 1. The 4,213 texture views inside another texture's home

### What the game expects

Seen in lanes1, by joining the view log with `lanes1.textures.tsv`:

| base | texture | console bytes | arrived | state |
|---|---|---|---|---|
| 0x2a3af4b8000 | 256×512 BC1, 7 levels | 94,208 | 31,880 | streamed, partial |
| +32 KiB (0x2a3af4c0000) | 256×256 BC1, 7 levels | 45,056 | 15,880 | streamed, partial |
| +48 KiB (0x2a3af4c4000) | 1024×1024 BC1, 9 levels | 700,416 | 15,880 | streamed, partial |

- All three were made by stream (made = 1). Their game address ranges overlap: the first runs 92 KiB from its base,
  over the other two bases.
- Of the 4,213 views, the commonest are 1024² BC1 (717), 256² BC1 (449) and 512² BC1 (338). All have layout 0x105
  (4KB_S), with a home of dimension 3 (a 2D texture) at offset 8–135 KiB.
- **Why they can overlap on the console**: GFX10 places a texture "from the base up: the tail block, then the smallest
  outside it, level 0 last" (stream `layout.rs`, AMD's address library). A partially resident texture's bytes are its
  small levels at its base; its larger levels' address range is not resident. The game packs the next texture's
  small levels there.
- So the game expects each view at a texture's own base to read that texture's levels from its base. Nothing reads
  the overlapped larger levels until the game places the texture again.
- The game's view maker is `FUN_144ecc510` (texture object at +8; address from `FUN_144ecc8f0`, see 2). For a 2D
  texture with most-detailed level m it describes the chain from m: width >> m, height >> m, levels − m, at the same
  base. Since the smallest levels are at the base, that sub-chain is laid out as a texture of its own.

### What Direct3D 12 allows

- *ID3D12Device::CreatePlacedResource*: "Multiple placed resources may simultaneously overlap each other on the same
  heap, but only a single overlapping resource can be used at a time."
- *Memory Aliasing and Data Inheritance*: "An aliasing barrier must be issued between the usage of two resources that
  share the same physical memory…" and "Reads of invalidated resources result in undefined resource contents."
- The game reads these textures in the same frames, so console address overlap must **not** become shared card memory
  on the PC.
- Stream already gives each texture memory of its own: reserved with memory per level, a small-texture run in a
  shared heap at its own offset, or committed. No aliasing barrier is needed, and none is made.
- What overlapped was only gfx's and stream's **lookup**: `mem::set_home` "replaces the homes registered with
  `set_home` that overlap it".
  - Each texture made took its neighbours' homes.
  - A later view at a neighbour's base found the covering texture at an offset and was made null.
  - Stream's "already made" check (`card::texture`, `same_texture`) then returns early and never sets the home again.

### The fix by class (mem `homes.rs`, the one lookup all homes pass)

- Texture homes (a non-buffer resource at offset 0) are also kept in `TEXTURE_BASES`, by exact base. `find` answers an
  address that is a texture's own base with that texture, whichever home took the range.
- Nothing else changes: range lookups (`find` off a base, `gpu_at`) still use the one home INNER keeps.
- A base is removed:
  - by a release at that base (`clear_home(va, …)` removes only `va`, so stream dropping one texture leaves the bases
    its range runs over);
  - by a buffer (or an offset home) set over it;
  - by an unmap (`forget_range`).
- A replaced INNER home's resource is still released by its INNER entry. The texture stays alive while its base
  entry, and stream, hold it.
- Test `overlapping_textures_keep_their_own_bases`:
  1. three textures at +0, +32 KiB, +48 KiB, each base answering with its own texture;
  2. an address inside a range answering with INNER's home;
  3. a release of the first leaving the others;
  4. a buffer over two bases taking them;
  5. an unmap taking every base.
- gfx needs no change: `home_at` already takes a texture home with offset 0 and the view's dimension. Views made null
  before this (or before stream made the texture) are made again by round 3's `pending.rs`.

Not changed, named:
- A view of the **sub-chain at the same base** (`FUN_144ecc510` with m > 0) describes a smaller texture at that base.
  Stream compares it with `same_texture`, and lanes1 counts 3,022 "textures made anew at an address whose texture was
  of another format family or fewer levels". I did not read whether a sub-chain view drops the full texture. That is
  lane W's `same_texture`, a follow-up.
- mem is not my lane's crate. This is one file (`homes.rs`), with its own test.

The run: `gfx: texture views at an address with no texture there (null views: skip mode)` should lose most of its
4,213 dimension-3 cases. Read the log line `gfx: a texture view at … home (offset, dim, contiguous) Some((…, 3, …))`
for any that remain.

---

## 2. The 20,749 views at address 0

### Which call sites make them (exe)

Device slot 70 has six call sites (lanes1.calls.tsv):

| site | calls | maker | what it makes |
|---|---|---|---|
| 0x144ecc821 | 179,445 | `FUN_144ecc800` (wrapper: slot 70, then `FUN_144ecc830(dest, 0)`, a cache-line write-back) | **every texture view**, from `FUN_144ecc510` (textures), `FUN_144ec5a70` and `FUN_144ec5bb0` (typed and structured buffers), `FUN_1415e6c70`, `FUN_14501f530`, `FUN_145bdb950` (callers of 0x144ecc800, xscan `--refs`; the last three not read) |
| 0x144d9f369 | 33,447 | `FUN_144d9f200` | a buffer view over ring data (resource dimension 1) |
| 0x144d9de06 | 40,805 | `FUN_144d9dce0` | a buffer view, dimension 1 |
| 0x144e31ccb | 77 | `FUN_144e31bb0` | a buffer view into a scratch record, then copied (round 3) |
| 0x144e32624 | 356 | `FUN_144e32500` | a buffer view, dimension 1 |
| 0x144eecc79 | 103 | `FUN_144eecb40` | a buffer view over ring data, dimension 1 |

[verified: decompiles; dimension 1 read from each site's resource description]

So a texture view at address 0 can only come from `FUN_144ecc510` → `FUN_144ecc800`.
- Its address is `FUN_144ecc8f0(texture object)`: the object's +0x18, or, when the object has a streaming owner at
  +0x20, that owner's method at vtable +0x58. Either is translated through the game's remap window
  (`[0x149e1dac0]`, `[0x149e1dac8]`, `[0x149e1dad0]`).
- It is 0 when the texture object has no placement yet. Stream's comment says the same from the run side: "the game
  makes some before their array is placed".
- The game's own guard is in `FUN_14555eb70` (the view object's update). When the texture's word at +8 is 0, it copies
  the per-kind default record `[0x1475e7540 + kind]` instead of making a view. When +8 is set it calls `FUN_144ecc510`
  even if the address is still 0.

### Whether the game reads them

- Not provable from the exe alone: a view is read only if a pass binds the table holding it and its program samples
  that entry, which is runtime state.
- So the contract now names every such read. **ENTRY_AT_ZERO**: "a table entry the program reads holding a view made
  at address 0 (no texture placed: the console's descriptor names address 0 too)".
  - It is checked at the draw's table entries, on the first four draws of each binding shape, for slots 70/71/17 owners
    at address 0.
  - It has a verdict row.
- Read in the next run: `gfx: contract: a table entry the program reads holding a view made at address 0` and its
  logged lines (pipeline, program, table, entry).
  - **0** means the game never reads them.
  - Anything above 0 names the passes that do. On the console those read a descriptor whose base is address 0; on the
    PC they read gfx's null view (zeros). Whether the two give the same picture would then need the console's page 0.
- Test: a slot-70 texture view at address 0 in an entry the program reads, through `before_draw`, raises the count.

---

## 3. The write watch (Task 1's open proof)

The switch is built: `crates/gfx/src/writewatch.rs`, on with `VICTORY_VIEW_WRITE_WATCH=1`.

The command (the launcher takes switches by `-Set`; add the usual tag, save and scene options of the run it rides on):
```powershell
.\run\go.ps1 -Tag ww1 -Set "VICTORY_VIEW_WRITE_WATCH=1"
```

What it does:
- At the first descriptor table bound in the ring (list slots 35/36), its whole ring chunk (8,192 records, 256 KiB) is
  made read-only. At the first table bound below the ring (a shared block, X-683), the 4 KiB page holding it.
- Each write there faults. The handler records the writing instruction, opens the page, single-steps that one
  instruction (trap flag), and closes the page again.
- Reads are not trapped.
- Each second in which writes came, and so at the end too, one line per writer:
  `gfx: write watch: <ring chunk|shared block> writer <address> (<game+0x… | ours | other>) x<count>`.
  The arming lines are `gfx: write watch: ring chunk armed at …` and `… shared block armed at …`.
- Counter: `gfx: write watch: writes into the watched view-table ranges (VICTORY_VIEW_WRITE_WATCH)`.

**Pass condition:**
1. Both armed lines are present.
2. At least one `ring chunk writer … (ours)`, which is gfx's `copy_record`, the six patched copies' call. This shows
   the watch fires.
3. **No writer marked `game+…` or `other`** in either range.

A `game+offset` line is a descriptor writer gfx does not see: disassemble it there.

Expect the run to be slower: every write into the watched chunk takes two exceptions. The test
`writes_into_a_watched_range_are_recorded_by_instruction` checks that:
- a write is recorded from our image;
- the page closes after each write (a second write is recorded again);
- a read is not recorded.

Limit (marked `ponytail:` in the file): while one thread has a page open for its single step, another thread's write
to that page is not seen. The ring chunk is one context's (X-715), so this is rare. A writer that appears only in some
runs would be the sign.

---

## Follow-ups

- Stream's `same_texture` against sub-chain views at the same base (part 1, "not changed"): lane W.
- The three unread callers of `FUN_144ecc800` (`FUN_1415e6c70`, `FUN_14501f530`, `FUN_145bdb950`): what they make.
