CARD RUN WANTED 5608e34: one run with `VICTORY_LAYOUTS=1` and lane I2's watch OFF. It answers both rows of this hand-back. Read:
- **The buffer barriers:**
  - whether a garbage-size stop comes, and after how many world frames;
  - `gfx: the game's enhanced buffer barriers sent on a home in PC memory ...` (dropped before this branch) and `... left out on an upload or read-back part ...`;
  - the 32 lines `gfx: the game's buffer barrier on <address> (list ...): sync ... access ...; parts [...]`;
  - any new debug-layer error class against run 25's (no error row).
- **The layout contract row:** `gfx: contract: a texture entry in a layout the program's access does not allow` should now be near run 24's 267, with the model on.
- No cache rebuild is needed (no translator change).

# Lane S, round 3g: the sync row narrowed; runs 24 and 25; the model on by default

No open question. **Branch `lane3/s-sync`** from orch c0d7214, three commits:
- `4afde20`, then `b8d1b12`: the game's buffer barriers reach homes in PC memory;
- `5608e34`: the layout contract judges only a list's own moves;
- merged with orch c63d59b (`c6346c9`), which has not moved since.

Each statement is marked **[verified]** or **[inferred]**.

## The default-on decision, from runs 24 and 25: turn it on
**Recommendation:** make `VICTORY_LAYOUTS` on by default, and keep `VICTORY_LAYOUTS=0` as the fallback. One more run with the model on (the one asked for above) confirms it on this branch.

**The two runs** **[verified, their `.d3d-messages.tsv` and logs]**:
- **Run 24** (default, model off): one error row, **1334 ×20**. This is the game's own class: SHADER_RESOURCE sent while the layer holds DIRECT_QUEUE_GENERIC_READ, on the depth texture with stencil, subresources 0 and 1, on 'cut list 54' and 'game list 70'.
- **Run 25** (model on, same build): **no error row**, 11 warning rows (all 1380), no `d3d12 ERROR` line in the log.
- **Runs 26, 29 and 30** (model on, your note): no error either.
- So the one-queue rule and the per-subresource split remove the depth class: (H) and round 3f's (1).
  - 52 fix-ups were sent behind a queue wait on one-queue subresources, and 58 subresources were moved by fix-ups.
  - None was refused.

**My risk list (3), counted in run 25:**

| case | counter in run 25 | refused |
|---|---|---|
| 1. a one-queue fix-up met out of order | ONE_QUEUE 52 | none (no 1334) |
| 2. an own move from a layout the model cannot tell | OWN_UNSURE 146 (8 lines) | none |
| 3. moves on gfx's direct queue for another queue | CANNOT, ACROSS, UNMOVED: no counter line, and 0 of their log lines | none |
| 4. a read-back raced by a submission | RACED: no counter line | none |
| 5. legacy transitions on a simultaneous-access texture | no counter line | none |
| 6. a texture no creation path told the model of | NOT_MADE: no counter line | none |
| 7. withheld, not refused | UNSURE 6,396 (16 lines), HELD 3,991 | (withheld) |

- **The zeros of 3-6 are not proven able to fire:** no test makes those counters fire. The evidence is the run's 0 errors, not the counters.
- **Fix-up lists** put before a list: 29. Own copies moved and returned: 2,185.
- **One run is one run** **[inferred]**: case 1 can happen once per subresource when a second queue first touches it. A longer run is the check; a 1334 on a list named "fix-up" would be it.

## The contract row with the model on: 7,517 was the wrong rule, now fixed
**What it judged by** **[verified, contract.rs and layouts.rs at c0d7214]**:
- With the model on, `layout_ok` took `layouts::at`. For an entry the draw's own list never moved, that fell back to `submitted()`.
- `submitted()` is the layout after the lists submitted at the time this list is **recorded**. Lists submitted between then and this list's submission move the texture too.
- So it is not the layout at the draw. With the model off the same entries were "not known" (run 24: 267 judged, 46,160 not known; run 25: 7,517 judged, 10,927 not known).

**The first lines of each kind (run 25, 36 first lines, one per kind and pipeline):**
- 17 compute: "expected the unordered-access layout, found layout 6";
- 15 compute: "expected a readable layout, found layout 3";
- 2 pixel and 1 mesh: "expected a readable layout, found layout 3";
- 1 compute: "found layout 7".
- These are the same kinds as run 14's and run 16's. I did not resolve each line's entry to its texture, so how many of the 7,517 are entries moved by their own list is not counted. Run 24's 267 judged that way is the bound I can give.

**So the ~7,250 above run 24's 267 are the rule, not wrong layouts at draws** **[inferred from the rule]**.
- **Fix** (`5608e34`): `layouts::own_at` is the list's own record only. `layout_ok` judges by it, or by gfx's `own_layout`, and counts anything else as not known, with the model on or off.
- **Test:** the contract case in `the_worlds_calls_run_through_our_tables_on_warp`, with the model on (the gfx tests' default). An entry no list here moved is not judged.
  - **Red** with the old rule: "not judged from another list's layout", left 1.
- **What stays in the row:** a program reading a texture in a layout its own list just set. On the console that read is allowed; on the PC with the model on it is a draw the model does not move. None of those is shown real yet.

## Run 24 as my default run
- **The RT/SR pair is gone** **[verified]**: run 24's only error row is the depth class above, and its readable lines are all SR → DQ_READ. There is no row of an RT/SR mismatch and no 1334 on a read-back list.
- **Slot 75:**
  - run 24: 935 calls or binds "writing no views: nothing to do", run 25: 2,436;
  - the other counter (writes views or not known) has no line in either run;
  - all 32 logged lines of run 25 read "its pixel program writes no views".
  - So run 24's and run 25's slot-75 cases are all the no-result kind.
- **Twins:**
  - **all 315** twinned textures got an unordered-access view, and **all 315** got a depth-stencil view (each counted once per texture, both runs);
  - copies: 22 into and 1,073 out of the twins in run 24; 58 and 1,127 in run 25.
  - So no twin can be dropped by a view rule: each is both shader-written and depth-tested by its views. Only views *bound* at a draw could tell more, and run 19's 322 MB stays until then.

## The sync row, narrowed to (2) and the test
**(2) What states.rs knows** **[verified, states.rs and every caller]**:
- **Nothing tells it about writes through table (or root) unordered views.** `states::write` is called only for copies and argcensus.
- **That is by design:** states.rs follows only what the debug layer checks: copies, resolves, ExecuteIndirect's argument and count buffers, and the game's legacy transitions. The layer does not check descriptor accesses.
- **ExecuteIndirect calls `states::read(..., INDIRECT_ARGUMENT)`** on its argument and count buffers for every shape, the 0x69 one included (indirect.rs, before the call).
- **Slot 69 is not that path.** List slot 69 is the kit's `FlushPipelineX` (function-table index 60, + 9 as for every list slot: ExecuteIndirect 52 → 61, ResourceBarrier 17 → 26, SetPixelShaderDepthForceZOrderX 66 → 75). gfx installs nothing there, and run 22's call table has no call to it.
- "Console69" is argument type 0x69, through slot 61.

**What the state code does not cover, found on the way: the game's own buffer barriers were dropped** **[verified, code]**:
- Slot 146 sent a game buffer barrier only to a split buffer's `card` parts.
- Every buffer at a game address over a home in PC memory has a `card: false` part (slot 133: a window of a home, `home_covering`, `home_parts`, a mem piece, `make_parts`' in-place parts). Those barriers never reached the card, and nothing counted it.
- Every argument buffer the census sampled in runs 19, 21b and 22 is such memory ("custom heap (CPU pages 3)", `<run>.indirect.tsv`).
- **Two facts from the console:**
  - **The console's ExecuteIndirect adds no wait or flush of its own** (the kit driver's `D3d12GraphicsCommandList_ExecuteIndirect`, decompiled): the order is the game's barrier.
  - **The game's buffer barriers carry Direct3D 12's values** (its state 5 → 6 is ALL_SHADING/UNORDERED_ACCESS → EXECUTE_INDIRECT/INDIRECT_ARGUMENT; the exe's two state maps). It sends no global barriers.
- **Fix** (`4afde20`, `b8d1b12`):
  - every part the card can write takes the barrier: card parts, and homes not on an upload or read-back heap (`states::tracked`);
  - one entry per real resource;
  - counted (BUFFER_BARRIERS_PC, BUFFER_BARRIERS_LEFT), and the first 32 logged with their parts.
- **Tests, through the game's slots under the debug layer:**
  - `a_buffer_barrier_on_a_home_in_pc_memory_reaches_the_card_on_warp`:
    - a window of a home in game memory opened as a heap, with mem's `buffer_over` flags;
    - the game's 5 → 6 barrier reaches the home, and there is no error.
    - **Red** with the card-only filter: left 0, right 1.
  - `states_on_homes` case 5:
    - two of the game's barriers in one group, on two windows of one home, with different state pairs, beside gfx's legacy moves for a copy and an ExecuteIndirect;
    - the dispatch reads the copied records, and there are no errors.
  - No write-then-ExecuteIndirect race test: WARP runs a list in order, so a race cannot fail there.
- **Cost:** the game's own barriers, which the console runs too. One entry per real resource, plus one GetHeapProperties per non-card part, on the processor.

**Does the game send a barrier between the writer and the indirect read in the cascade chain (89 CopyShadowTileCounts, then 100/106 ShadowRenderTiledMisc)? No log can say yet** **[verified, trace.rs]**:
- The per-list trace records texture barriers only (`What::TextureBarrier`), not buffer barriers or slot-146/26 calls.
- No run's log names a game buffer barrier: run 22's first 32 barrier lines are all textures.
- 89 and the readers are in different lists of one submission (F18: game list 94, then list 135). On the console only the game's barrier orders them, since its ExecuteIndirect adds none.
- `b8d1b12` logs the game's first 32 buffer barriers with their parts, and counts them. The run asked for above shows whether they name the records' buffer.

**Why I did not build the per-draw fix now** **[inferred]**:
- Run 24 had a copy with a sync right before each watched call (89, 100/106 and the others) and still stopped in that family. A per-draw write record in states.rs would give the reader's indirect fetch the same sync, before the same call. So by run 24 it would not remove the cascade family.
- It would also add syncs the console does not make.
- **What sends me to it:** the next run shows the game sends no buffer barrier on the records between 89 and the readers (no logged line naming that buffer, the counter at 0 for it), and the family remains.
- I cannot build or test anything now anyway: CARD-RUN is up.

**What run 24 says about it** **[inferred]**:
- Run 24 (watch on the cascade chain, so a sync before each watched call) still stopped in the cascade family ([1047535552, 1, 1] at +0x4c4dfc50, pipeline 106). So a missing sync right before the reader is not that family's whole cause, as you say.
- The dropped barriers are a real hole either way: the game's own order between writers and readers in PC memory never reached the card. Whether closing it removes any family, the run asked for above says, with the watch off.
- Not built: barriers of our own at each draw. The console has only the game's.

## Suite results at 5608e34
Run one after another at idle priority, alone in this worktree, at 5608e34 **[verified]**:
- `cargo build --profile diag -p app`: builds.
- gfx's lib: 78 passed (9 ignored) ×2.
- stream: 85 passed ×1.
- mem: lib 41 passed, test binaries passed, ×1.
- **The rest is not run yet:** gfx ×1, stream ×2, mem ×2, gfx with `VICTORY_LAYOUTS=0` ×1. The script waits while `scratch\port\CARD-RUN` exists and goes on after it. I will add those results to this file when they finish.
- **The targeted tests, run green and red before** **[verified]**:
  - the buffer-barrier test;
  - states case 5;
  - the contract case, on 5608e34's code with the model on.
