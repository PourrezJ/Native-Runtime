CARD RUN WANTED f01aed5: the default run (any run of this tree answers (1), (2) and (4)). Read:
- the new lines "gfx: list slot 75 (force Z order) with 0x1 on list ..., pipeline ... (game key ...)" (counter FORCED_Z);
- "gfx: a draw with screen-door mask ... drawn solid: pipeline ... (game key ...), it has no fade form / its fade form was refused" (16 lines);
- in the contract traces: the new "texture barrier on ...: layout a -> b" entries before each "a texture entry in a layout the program's access does not allow" line;
- and, for the picture, whether depth-tested passes changed (3,004 pixel programs are now [earlydepthstencil], as on the console).
- The engine cache must be made again for the xlate change. Its index's `source=` hash (VICTORY_SHADER_SOURCE_HASH) changes with the translator's source, so the old cache is refused ("made by another translator").

# Lane S, round 3d: run 14's Direct3D state rows

No open question. **Branch `lane3/s-picture`** from orch 605448b, one commit `f01aed5`. orch has not
moved. Each statement is marked **[verified]** or **[inferred]**.

## (1) "a pixel program forcing its Z order (list slot 75 = 1)", 29 in run 14
**The kit's name and meaning** **[verified, `d3d12_xs.h`]**:
- Slot 75 is `SetPixelShaderDepthForceZOrderX(ID3D12GraphicsCommandList*, BOOL ForceOrder)`.
- Next to it, the header defines a pixel program's Z order: DEFAULT, LATE_Z, EARLY_Z_THEN_LATE_Z,
  RE_Z, EARLY_Z_THEN_RE_Z (`D3D12XBOX_PIXEL_SHADER_OPTION_ZORDER`).
- It also defines the program options DEPTH_BEFORE_SHADER (on, off) and CONSERVATIVE_Z_EXPORT (any,
  less than, greater than).

**What the console driver does** **[verified: the kit driver's function, decompiled in
`scratch\port\exe\work\drv\forcezorder.c`]**:
- It writes one packet: header 0xC0016900, which sets one context register, at register offset 3,
  with value `0x40` if ForceOrder else 0. It does nothing else.
- On GFX10, context register 3 is DB_RENDER_OVERRIDE, and bit 6 is FORCE_SHADER_Z_ORDER **[inferred:
  AMD's public GFX10 register headers]**.
- So the depth unit then takes the bound pixel program's own Z order
  (DB_SHADER_CONTROL.Z_ORDER, bits 4-5) instead of choosing one itself. Nothing else changes.

**The game's call site** **[verified, ledger X-528]**:
- There is one site. The argument is bit 46 of the bound pixel program record's flags word (+0x50),
  and it is sent when it changes. So it is a property of the pixel program, not of a pass.
- Which passes is not in run 14's log (its line had no pipeline). `f01aed5` logs the first 32
  calls with 1, with their list, pipeline and game key.

**The programs' Z orders** **[verified, the kit compiler's listings,
`exe\work\cc\lstfields.tsv`]**:
- Z_ORDER over 12,046 pixel programs: 1 (EARLY_Z_THEN_LATE_Z) 10,914; 0 (LATE_Z) 624; 3
  (EARLY_Z_THEN_RE_Z) 498; 2 (RE_Z) 10.
- The 624 late ones are the EXEC_ON_HIER_FAIL programs (DB_SHADER_CONTROL 0x200, 466 of them with
  nothing else set).
- So forcing the order matters only for an early program the depth unit would otherwise run late:
  one with side effects, such as views written or pixels killed **[inferred]**.

**What Direct3D 12 offers** (Microsoft docs, "Pipeline state" and "Early depth stencil",
paraphrased):
- **There is no per-draw Z order.**
- The pipeline's depth state.
- **The pixel program's `[earlydepthstencil]`:** test and write before the program. In DXIL this is
  ShaderFlags bit 3.
- **Conservative depth output:** `SV_DepthGreaterEqual` or `SV_DepthLessEqual`.
- The PC driver picks early or late by itself for everything else.

**The fix by class** (`f01aed5`, xlate) **[verified: test, red and green]**:
- The console's exact early form is **DEPTH_BEFORE_SHADER** (DB_SHADER_CONTROL bit 12): depth and
  stencil are tested and written before the program. That is HLSL's `[earlydepthstencil]`.
- The translator emitted it for **none** of the 3,004 pixel programs that have it. The listings
  show 0x1050 ×1,706 and 0x1450 ×698 among them, and xlate's flags table had no bit 3.
- `lower::early_depth` now reads the program's DB_SHADER_CONTROL (already parsed from the container,
  `native.rs`). Bit 12 sets `flags::EARLY_DEPTH_STENCIL` (1 << 3).
- On the PC, without it, such a program is tested after it runs. Its view writes and kills then
  happen for pixels the console rejected first.
- **Test** `a_depth_before_shader_program_is_early_depth_stencil`:
  - 0x1050 is early and 0x50 is not;
  - the early module differs from the late one;
  - dxil.dll (10.0.26100) validates both.
  - **Red** with the flag not set: "the early form differs from the late one" fails.
- **What it does not cover:** a program whose Z order is forced but that is not DEPTH_BEFORE_SHADER.
  - EARLY_Z_THEN_LATE_Z means test early, write late. The PC has no such form.
  - `[earlydepthstencil]` equals it only for a program that neither kills nor exports depth, or
    when depth writes are off.
  - So for those, the fix needs the 29 calls' programs (the new log lines, matched against their
    listings' kill and Z-export fields). A program of that kind would then take the early form as a
    pipeline variant, like the fade form. I did not build that without the names.

## (2) "engine draws with a screen-door mask drawn solid", 109 in run 14
**Half 1, the game's side** **[verified, code]**:
- Slot 142 sets the list's per-quad sample mask (all ones = none). This is the game's screen-door
  fade; X-530 gives the AMD sample-mask layout.
- On the PC it reaches only the pixel program's fade form (`<key>.qm`, lane D), which writes
  SV_Coverage from the pixel's (x & 1, y & 1).

**Half 2, why there is no fade form** **[verified, the engine cache's `quadmask.tsv`]**:
- In `run\native-cache-x20\shader\quadmask.tsv`, 11,290 pixel programs are "ok". **779 are refused**:
  "GFX10 code at 0x0: the quad mask in a pixel program without SV_Position is not supported"
  (`lower.rs` `quad_mask_prologue`).
- A pixel program that never reads its position has no SV_Position in its signature, so the fade
  form has no (x, y) to pick the mask's bits.
- The other causes in gfx (engine.rs): a mesh pair's own pixel program (none by design), or a fade
  pipeline Direct3D 12 refused (`FADE_REFUSED`). Which of these the 109 are is not in run 14's log.
  `f01aed5` logs 16 of them with their pipeline and the reason.

**What is needed: a translator form** **[inferred]**:
- In the quad-mask form only, a program without SV_Position must declare it as an input and read x
  and y.
- The host links stages by register. The input has to sit where the previous stage (vertex or mesh)
  writes SV_Position, or pipeline creation fails at linkage.
- That needs the translator to know the paired stage's position row. It is lane D's quad-mask code
  and I have not changed it. 779 programs; the next run's 16 lines say how many of the 109 draws
  are these.

## (3) The 1334 class with the model on
Waiting for your two runs.

## (4) The contract row "a texture entry in a layout the program's access does not allow", 10,468
**From run 14's lines, none can be shown real** **[verified, run14.log]**:
- The log has the first of each kind in full: 34 lines. Of them:
  - 29 "expected a readable layout, found layout 3" (UNORDERED_ACCESS);
  - 1 "found layout 2" (RENDER_TARGET);
  - 4 "expected the unordered-access layout, found layout 6", pipeline 929, entries 0-3.
  - By program: 29 compute, 3 pixel, 2 mesh.
- **With the model off, the check reads `texture_layout`.** That is the whole-texture after-layout
  of the last barrier recorded on the texture, on any list, in recording order. It is not the
  layer's layout at this draw, and not per subresource. Lists are recorded in another order than
  the card runs them, so a write layout recorded by a later list makes an earlier list's read look
  wrong.
- **The traces cannot settle it**: the per-list trace had no barrier entries. Over the 44 traces
  printed with these lines, no call shows that the draw's own list moved the texture.
- `f01aed5` adds texture barriers to the trace ("texture barrier on ...: layout a -> b"). The next
  run's traces will show, for each line, whether its list moved the texture before the draw
  (real) or the layout came from another list (not evidence).
- With `VICTORY_LAYOUTS=1`, `layout_ok` reads the list's own last barrier first (`layouts::at`). That
  is exact where the list moved the texture itself.

## Suite results at f01aed5
Run one after another at idle priority, alone on the machine **[verified]**:
- `cargo build --profile diag -p app`: builds.
- gfx 62 passed ×3; stream 75 passed ×3; mem's lib 39 passed ×3.
- **mem's `tests/boot.rs` FAILED in run 3** (it passed in runs 1 and 2):
  `the_boot_sequence_is_answered_without_a_stop`, boot.rs:95, at
  `scratch\port\sites\mem.boot.txt:43: sp = pages 0x380 6236M`, with left 0 and right 1.
  - That step asks for 6,236 MB of pages.
  - The file has not changed since 12:49, and this branch changes nothing in mem.
  - So it is **[inferred]** an allocation that failed under the machine's memory at that moment,
    not this change. Not rerun to green.
- xlate's lib: 400 passed, once.
