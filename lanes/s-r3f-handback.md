CARD RUN WANTED 6b6d2e0: one run with `VICTORY_LAYOUTS=1` (the run you held: it answers (1) and (3)), then one default. Read:
- **With the model on:**
  - the 1334 rows (the first three log lines of each class) and the kind of list each one is on: fix-up, present copy, `stream read-back or write-back list`, or game;
  - the counters `gfx layouts: ...` ONE_QUEUE, FIXED, FIXUPS, UNSURE, HELD, OWN_UNSURE, CANNOT, ACROSS, UNMOVED;
  - the new counters NOT_MADE (`... textures first met at a submission that no creation path told the model of ...`), `... legacy transitions sent as enhanced on a simultaneous-access texture ...`, and `stream: read-backs whose texture a submission wrote or moved between gfx's read of its layout and the copy's order lock ...`.
- **In both runs:**
  - slot 75's two counters, `... the pixel program writing no views ...` and `... writing views or not known ...`, and up to 32 lines of each;
  - the twin rows `gfx: depth textures with a twin given an unordered-access view (each counted once ...)` and `... given a depth-stencil view (each counted once ...)`, beside MADE.
- **Default run:** the RT/SR pair should be gone. A 1334 left on a read-back is now named `stream read-back or write-back list`.
- No cache rebuild is needed (no translator change).

# Lane S, round 3f: the model on by default, the read-back with it off, slot 75, the depth twins

No open question. **Branch `lane3/s-default`** from orch 7a2bcaf, two commits:
- `92658c3`, then `9ca5d2e`, which reworks part of it after a review (below);
- merged with orch d24e8d0 as `6b6d2e0`, with no conflicts.

**Nothing of mine was ahead of orch** **[verified, `git cherry` and the files]**:
- the null-list guard in `own_layout` and the empty-container test are in 59426e1;
- cc23b4f is in 579048f.

Each statement is marked **[verified]** or **[inferred]**.

## (2) The read-back's before with the model off: fixed
**The class** **[verified, code]**:
- With the model off, `texture_layout` read `pre(o).layout`. That is the after-layout of the last whole-texture barrier *recorded* on the texture, on any list.
- The game locks a texture right after a render it recorded and has **not submitted** (X-723).
- So the read-back took that list's after-layout, which the layer does not hold yet:
  - run 19's unnamed list named RT while the layer held SR;
  - the read-back's move back then left RT, so 'cut list 5' met RT while naming SR.
- Write-backs, the present and the out-of-31 check read the same value.

**Fix** (lib.rs, layouts.rs, readback.rs):
- With the model off, each game list keeps the after-layout of its own last whole-texture barrier per **real** texture (`whole_layouts`, cleared at reset). These are keyed by the real resource because the wrapper is freed at the game's release, which may come before the list is submitted, while the real resource outlives the list.
- At the list's **submission**, in submission order, those layouts go into `layouts::OFF` (`off_submitted`), under the model's order lock around `sched::run`. A texture's creation layout goes there too (`made`).
- `texture_layout` reads that map with the model off. With the model on, nothing changed.
- Stream's read-back and write-back take the same lock with the model off, from their barrier to their ExecuteCommandLists. So:
  - no list moving the texture is submitted between their barrier and their ExecuteCommandLists;
  - the read-back's queue waits for the last submission that moved the texture (writers.rs), so the layer checks the copy after the submission whose layout it used.
- The out-of-31 check now reads the list's own last move of the texture first (`own_layout`), then the submitted one. Without that, a list moving a texture into 31 and out again would count falsely.

**Test** `a_textures_layout_is_the_submitted_lists_with_the_model_off` (`VICTORY_LAYOUTS=0`), through the game's slots:
- a texture made COMMON;
- a direct list's barrier COMMON → RENDER_TARGET, recorded and closed;
- the texture's layout is still COMMON;
- after the submission it is RENDER_TARGET;
- no debug-layer errors.
- **Red** with the layout stored at record time (both the old store and the new map): "recorded and closed, not submitted: the layer still holds the common layout", left Some(2), right Some(0).

**What it does not cover** **[inferred]**:
- **Gap 1, the window before the lock.** gfx reads the layout in its Map hook, and stream reads `last_write`, both *before* stream takes the lock. A list moving that texture submitted on another thread in that window is not seen. It is now counted, as `stream: read-backs whose texture a submission wrote or moved ...` (RACED), and a `ponytail:` note says the fix (read it under the lock by real resource).
- **Gap 2, one-subresource moves.** These are still not followed with the model off: only whole-texture barriers are, as before.
- **Gap 3, legacy transitions.** Slot 26's legacy transitions do not update the off path's layout, as before.

## (K) Slot 75 ×48: what is left
**The 32 named calls of run 19 are all one program** **[verified, run19.log]**: PS `49c147a905942907b57fcf26146c59fb`, an octahedral impostor.
- Round 3e showed from its listing that it stores to no view.
- Its engine `.bind` (x22 and x23 caches) has no `view` line with `uav` access and no root UAV.

**The class: the forced order changes nothing for a program that writes no view** **[inferred]**:
- FORCE_SHADER_Z_ORDER makes the depth unit use the program's own Z order.
- Each Z order is one the console compiler chose as right for that program's kills and depth export: late, early-then-late, or re-Z. So depth, stencil and targets come out the same in any of them. What differs is when side effects run against the depth test.
- This rests on the order modes' meaning, not on a test of the card. The "nothing to do" count is the count of calls whose program writes no view.

**Fix** (`92658c3`, `9ca5d2e`):
- Slot 75's flag is kept per list (`forced_z`, cleared at reset). It is judged at the call, **and at each pipeline bound while it holds**: the game sends the flag only when the bound pixel program's changes (X-528), so a view-writing program bound later is still judged.
- A pipeline whose pixel program writes no view is counted as "nothing to do" (ZORDER_NO_RESULT, no WENT ON). Any other, or one whose program is not known yet, is counted under FORCED_Z and WENT ON as before.
- The first 32 of each are logged with the pipeline, the programs and the reason.
- `Bind::writes_views` is true for:
  - a `view` line with `uav` access;
  - a title root UAV (register below 244) written, or one whose line does not say;
  - no `view` lines at all (a cache before them).
- **Not `table_uav_write`** **[verified, xlate shader.rs]**:
  - xlate names there every table entry whose handle goes to anything but a load, sampled textures included;
  - the impostor's two such lines are `255 any` and `1 64`. Entry 64 of table 1 is its `view 1 8 srv tex2d`, a sampled texture.
- **Test** in `a_bind_parses`:
  - the impostor's shape writes none;
  - each of the following does write: a uav view, a written root UAV, a root UAV whose line does not say, and a bind with no `view` lines.
  - The translator's own marks (register 250) do not count as a write.
  - **Red** with every bind taken as writing: "a program that only reads its views".
- **What is left: programs that write views.** Over x23's 12,069 pixel programs **[verified, the `.bind` files]**:
  - 10,072 read only;
  - 1,551 have a uav view or a written root UAV;
  - 446 have no `view` lines (not known).
  - Calls with those last two kinds stay under FORCED_Z with their lines. For them the PC form is the early-form pipeline variant of round 3d, built once one is named.

## Depth twins (322 MB): what they are, the console, first use
**What they are for** **[verified, twin.rs]**:
- A console depth texture made with the unordered flag is written by shaders. A PC depth texture takes no unordered view (error 599).
- So gfx gives it a colour texture with the same bytes, one per plane. Shaders write the twin.
- At the game's barriers the bytes go across: depth → twin into the unordered or target layout, twin → depth out of them.

**The console holds nothing like them** **[inferred: twin.rs's premise; the kit's headers name no copy]**: its depth texture takes the shader writes itself.

**Made at first use: it saves little, so I took it back out** **[verified, run19.log]**:
- 312 of the 315 twinned textures are made in the game's **unordered layout** (3 in undefined).
- gfx made 316 unordered views on twins.
- Run 19's twin barrier lines are almost all Leave 3 → 6, slice by slice.
- So a twin made at the first unordered view or the first barrier into those layouts is made for nearly all 315 anyway.
- `92658c3` built that. `9ca5d2e` takes it out: it changed what the card gets on a barrier out of the unordered layout for a saving run 19 does not show, and I had tested that path only on its words, not through slot 146 on the layer.

**What would make fewer** **[inferred]**:
- **Fewer twins:** made at the first *bound* unordered view (at a dispatch or draw), not at the view's creation.
- **No depth form:** a twinned texture that never gets a depth-stencil view needs no depth texture at all; the colour one alone would do. Run 19 had 1,045 depth-stencil views on twinned textures, not per texture.
- **Next run, per texture:** `9ca5d2e` counts each twinned texture once at its first unordered view and once at its first depth-stencil view (`Twin::seen`). They say how many of the 315 could go and which way. The bound-view rule needs descriptor-table entries resolved at the draw, so I did not build it on a guess.

## (H) and (1): the depth class, 94 on one texture
**What run 19 shows** **[verified, its DIRECT_QUEUE_GENERIC_READ lines]**:
- Every barrier into or out of layout 19 on 0x1A4460F9630 (2560×1440, format 19) is on a **direct (type 0) list**: game lists and cut lists.
- **It mixes two kinds of barrier:**
  - one-subresource barriers (word 0x100000000): 4 → 19 on 'cut list 42' and 'game list 85'; 19 → 6 on 'cut list 46' and 'game list 69';
  - whole-texture barriers: 6 → 19, 19 → 6, 19 → 4 and 4 → 19 (lists 46, 50, 71, 55, 52, 39, 1, 67, 87, 92, 93, 96).
- So one subresource is in 19 when a whole-texture barrier from 6 (SR) arrives. That is the 1334 on 'cut list 71' and 'game list 66'.

**With the model on** **[inferred, code; not yet run with the one-queue rule]**:
- **Inside one list**, `note()` sends a whole-texture barrier one subresource at a time, each from the layout that list left it in (SPLIT, LIST_BEFORE). That is exact, because a list runs in its recorded order.
- **At a list's first touch**, the fix-up at submit moves the subresource from the submitted layout to the one the list expects (FIXED).
  - Lists behind a queue wait ('cut list') get it only by the one-queue rule (ONE_QUEUE), when no other queue has touched the subresource.
  - All of the 19 moves are on direct lists. Whether a compute list touches the texture in another layout is not in run 19's lines; if one does, the rule does not apply (UNSURE).
- **So I expect the class to go**, counted under ONE_QUEUE and FIXED. No run has had the model on since the rule (696839a); runs 14, 16 and 19 were default. The `VICTORY_LAYOUTS=1` run decides it: that is the CARD RUN WANTED above.

## (3) What could still go wrong with the model on by default
Each case where the model **sends** a barrier the layer may refuse, with what counts it **[inferred, code]**. Fix-ups the model withholds are not here: those leave the game's barrier as it is, the error the off path has too (UNSURE, HELD).

1. **A one-queue fix-up met out of order** (ONE_QUEUE).
   - A second queue touches the subresource for the first time while the first queue's list with the fix-up waits behind its fence. The layer may check the second queue's list first.
   - Once per subresource; it is MANY after.
   - Shows as a 1334 on a list gfx names "fix-up".
2. **An own move from a layout the model cannot tell** (OWN_UNSURE): the present's copy, or a read-back or write-back, on a texture with a pending out-of-order touch or one marked not sure. It moves from the last layout the model knows. Shows as a 1334 on the present-copy list or on `stream read-back or write-back list`.
3. **Moves on gfx's direct queue before a compute or copy list** (CANNOT, ACROSS). The other queue waits for the move. A wrong move here is one whose submitted layout was wrong for the reasons in 1 and 2.
4. **A read-back raced by a submission** (RACED, new). A list moving the texture is submitted between gfx's read and stream's lock. With the model on, the before comes from the model under the lock, so only `after` is stale: the copy may wait for an older submission than the last one.
5. **Legacy transitions sent as enhanced on a simultaneous-access texture** (`... legacy transitions sent as enhanced on a simultaneous-access texture ...`, new).
   - Under legacy transitions such a texture decays to COMMON at a submission's end; as enhanced it does not.
   - Depth textures have the flag removed already (`pc_desc1`), and promotion and decay apply to nothing else that is a texture.
6. **A texture the model was never told was made** (NOT_MADE, new): taken as made in COMMON. The creation paths I know call `layouts::made`: slots 27 and 133, the committed path and the twins. Stream's own textures (`by_stream`) do not, and their barriers are dropped.
7. **Not refused, but withheld** (UNSURE, HELD): fewer fixed than possible, no new error. In s-on: 2,660 withheld, 5,622 lists behind a wait.

**How to read the `VICTORY_LAYOUTS=1` run against this list:**
- If the only 1334s left are on game lists, with UNSURE beside them, and none of ONE_QUEUE's fix-up lists or OWN_UNSURE's copies carry a 1334, then cases 1-3 did not refuse anything in that run.
- Cases 4-6 are counted directly. No test makes those three counters fire, so a 0 in them is not yet evidence: it shows only that the line was not reached.

## Suite results at 6b6d2e0
Run one after another at idle priority, alone in this worktree, at 6b6d2e0 **[verified]**:
- `cargo build --profile diag -p app`: builds.
- **Default environment, three times:**
  - gfx's lib: 73 passed (9 ignored) ×3. In gfx's own tests the model is on by default (`cfg!(test)`).
  - stream: 77 passed ×3. Here gfx's model is off, so this is the read-back's off path.
  - mem: lib 41 passed ×3; its test binaries passed ×3.
- **gfx's lib with `VICTORY_LAYOUTS=0`, three times:** 73 passed ×3. This includes the new model-off layout test.
- **stream with `VICTORY_LAYOUTS=1`:** 77 passed.
- **Earlier, at `2e0452a` (before the rework):** mem's lib exited 3 once with its output lost. It is the same intermittent as rounds 3b-3e. This round's mem runs used `--nocapture` and did not repeat it.
