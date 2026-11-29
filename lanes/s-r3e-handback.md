CARD RUN WANTED cc23b4f: the default run. Read:
- the counter `gfx: engine draws with a screen-door mask drawn solid` (expect 0 unless a fade form is refused, `FADE_REFUSED`);
- the counter `gfx: list slot 75 calls with 1` and its up to 32 lines, which now name the pipeline's programs;
- the contract row `a texture entry in a layout the program's access does not allow` beside the new `... whose layout at the draw is not known ... not judged`;
- 1334 rows (first three log lines of each class).
- No cache rebuild is needed (no translator change).

# Lane S, round 3e: run 16's lines

No open question. **Branch `lane3/s-fade`** from orch b50e2e3, one commit `cc23b4f`. Each statement is
marked **[verified]** or **[inferred]**.

**What run 16 could not show:**
- it reached four world frames (presents 1962-1965) and stopped (lane I2's compute job);
- my slot-75 line fired once only (see (1));
- the screen-door line names 16 of the 139 draws;
- the contract prints its first line per kind and pipeline, 33 with traces.

## (1) Slot 75: the programs behind the calls
- **Only one of the 5 calls is named** **[verified]**. My `f01aed5` line sat behind
  `host::go_on(...)`, which is true only at its first call, so FORCED_Z counted 1 against the
  WENT ON row's 5. `cc23b4f` counts and logs every call (the first 32), with the pipeline's
  programs.
- **The one named** **[verified]**: on 'game list 36', pipeline 1750 (run16.pipelines.tsv): VS
  f9725c7d…, PS `49c147a905942907b57fcf26146c59fb`, the engine cache's
  `PS_OctaVsplit_60c60b2c_Wrapped`, an octahedral impostor.
- **Its fields** (the kit dxc's dump of container 65416329…, `reg_db_shader_control` 0x2061)
  **[verified]**:
  - Z export on (32-bit R);
  - Z_ORDER 2 (RE_Z);
  - KILL on;
  - DEPTH_BEFORE_SHADER 0;
  - CONSERVATIVE_Z_EXPORT 1 (less than Z);
  - no view stores or atomics in its code (0 `image_store`, `buffer_store` or atomics).
- **What forcing its order changes: no result** **[inferred]**:
  - RE_Z with a conservative export rejects early only pixels whose depth can only fall. The program
    has no side effects, so early or late rejection gives the same picture.
  - The PC form of that export is already there: the translated program declares
    `SV_DepthLessEqual` (x21's `.dxil` and its `.qm` form) **[verified, the files' signatures]**.
    That lets the PC driver reject early the same way.
  - `[earlydepthstencil]` would be wrong here: the program writes depth.
- **The early-form variant is exact for none of what is known**:
  - it is exact only for a forced early program (Z order 1 or 3) that writes views and neither kills
    nor exports depth;
  - of the five calls, one is known and is not such a program.
  - The next run's 32 lines give the rest. I built no variant for programs nobody has seen.

## (2) The screen-door draws drawn solid: 139 in run 16
**None of the 16 named draws are the 779 programs without SV_Position** **[verified, run16.log]**:
- every one reads "its fade form was refused". In my wording that means it *had* a fade form, and
  the form's pipeline was missing;
- lane I1's line beside it says "its fade form has no pipeline".
- `FADE_REFUSED` is 0 and 75 fade forms were made, so none was refused by Direct3D 12.

**The class: a fade form not made yet** **[verified, code]**:
- `Fade::pipeline` queued the form on the pipeline workers at the first faded draw and answered
  "not made yet" (None).
- The draw then went on with the plain program, with no screen-door: drawn solid.
- `Bounded::pipeline` had the same shape. A partial dispatch ran the plain compute form while the
  bounded one (`.tc`) was being made, and the plain form runs the threads past the count.

**Fix** (`cc23b4f`, engine.rs):
- Both forms are made in a `OnceLock`, so the first ask now calls `make()` directly: it waits if a
  worker is making it, and makes it on this thread if none has started. That is lane I1's rule for
  a draw's own pipeline.
- The form is never "not made yet" at a draw. None now means refused, and is counted.
- The queue path and its `queued` flags are deleted.
- **Test** `a_programs_second_form_is_decided_at_its_first_ask`, with workers on (the default):
  - a bounded form's first `pipeline()` returns with the form decided. Here it is refused, because
    the program is not valid DXIL.
  - **Red** with the old queued body: "the form is decided before the dispatch goes on, not queued".
- **Cost:** a fade or bounded form is made at most once, on the first draw that needs it (75 fade
  forms in run 16).

**The 779 without SV_Position** stay refused in the cache's `quadmask.tsv`. None of run 16's named
draws used them, so I did not build that translator form now. If a run shows them (a draw logged
"it has no fade form"), the form is:
- the position input declared at the row the previous stage writes SV_Position;
- a cache rebuild, because the translator's source hash changes.

## (3) The layout contract row: 5,940 in run 16
**By the traces** **[verified, run16.log with `f01aed5`'s barrier entries]**. 33 first lines have a
trace:
- **9** of those lists have **no texture barrier at all** before the draw. The "found" layout came
  from another list, in recording order: not evidence.
- **14** lists moved some texture into the found layout (UNORDERED_ACCESS) before the read. The
  trace names the barrier's texture, not the table entry's, so these are candidates: the same list
  left a texture in UAV and then read one as a shader resource.
- The rest are repeated lines without a trace.
- **Real, by the traces: at most 14 of 33, none confirmed** (the texture behind each entry is not
  in the line).

**The fix for the check** (`cc23b4f`) makes the row count only real ones:
- Each list now records the layout its own last barrier on a texture's subresource 0 left it in
  (`own_layouts`, cleared at reset). `layout_ok` judges by that, or by the layout model's when
  `VICTORY_LAYOUTS=1`.
- With the model off, an entry its own list has not moved is counted as "not known" and not
  judged (`LAYOUT_NOT_KNOWN`).
- What remains in the row is a program reading a texture in a layout its own list just set. That
  is a missing barrier of the game's: the console allows the read. On the PC it is the layout
  model's case, moving it before the draw.
- The contract test now expects "not known" for its COMMON texture with the model off, and the
  named row with it on.

## (4) The remaining 1334 ×10
**8 are the game's own class again** **[verified, the logs' full lines and the
DIRECT_QUEUE_GENERIC_READ lines]**:
- SR sent while the layer holds DIRECT_QUEUE_GENERIC_READ, on texture 0x20943c1dba0, the 2560×1440
  format-19 depth with stencil, on 'game list 85' (twice) and 'game list 92'.
- **Both halves, now visible.** The game moves that texture 6→19, 19→6, 19→4 and 4→19. Some
  barriers cover the whole texture (subresources word 0xffffffff), some one subresource (word
  0x100000000: one mip, one plane):
  - 'cut list 31': 4→19, one subresource;
  - 'game list 82': 19→6, one subresource, then 6→19 whole.
  - So its two planes are in different layouts at times, and a later whole-texture barrier from SR
    meets a plane still in 19.
- **Inside one list**, `note()`'s split (model on) sends each subresource from its own layout.
  **Across lists of the one direct queue**, the one-queue rule sends the fix-up. Both are behind
  `VICTORY_LAYOUTS=1`; run 16 was the default (off).

**2 are an RT/SR pair on texture 0x20B8576C890:**
- 'game list 81' sent SR while the layer held RT.
- An **unnamed** list sent RT while the layer held SR.
- gfx names its own lists (game, cut, fix-up, present copy), and stream's read-back lists are
  unnamed. So the unnamed one is likely a read-back moving the texture from `at_layout`, the
  record-order layout, while the card's order had it elsewhere **[inferred]**. With the model on,
  read-backs take their before from the model instead (own moves).

## Suite results at cc23b4f
SUITES
