CARD RUN WANTED 5bf6c6b: one run of this worktree with `VICTORY_LAYOUTS=1`, and one with it unset. Read rows 725 and 726 (expect 0 in both runs) and the counter `mem: buffers asked at an address inside a texture's home` (TEXTURE_UNDER_BUFFER; it now counts the draw path's binds there too). Then read rows 1334, whose list names are in the first three `d3d12 ERROR 1334` log lines of each class, and the game's crash at `game_scarlett_master.exe+0x23cf683`, if it comes again.

# Lane S, round 3b: own texture moves, moves across queues, legacy texture barriers, buffer entry forms

No open question.

## 000. LATEST: the card run of 05238fb with the model on (s-on)
**Branch `lane3/s-layouts2` at `5bf6c6b`** (merged with orch 2c248e5):
- `20dfd8b`: mem, the 725/726 fix and its test.
- Then the merge with orch.

### 725 and 726: the cause, in mem's draw-path lookup **[verified: code and test]**
- **IA binds go through one function.** Slot 47 (IASetIndexBuffer) and slot 48 (IASetVertexBuffers)
  translate each address in `card_address` (lib.rs), which asks `mem::gpu_at`.
- **Where the zero comes from.** `gpu_at` answers a registered home's `gpu`. For a texture that is
  0: a texture has no card address, as `Entry::new` records it. So a game buffer view placed
  inside a texture's home came back as card address 0, with the game's size, and that is error
  725 (726 for a vertex view).
- **Nothing else gives a zero.** An address with no home goes to the sink buffer, and logs
  "a buffer bound at ... has no home". s-on has no such line, so the zero did not come that way.
  The other way is a game view whose own address is 0, which `card_address` passes on as 0.
- **mem already had the class rule, but only in `home_covering`.** gate4g: "a texture's home is no
  buffer's: a buffer the game places in the rest of a texture's allocation is the memory under
  it." `gpu_at`, the fast path for binds, did not follow it.
- **Not lane W's `Keep` replay** **[verified, sched.rs]**:
  - `k47` and `k48` store the game's own view by value;
  - `replay` sends it through the table's entry under them, which is slot 47's and 48's own hook;
  - so it takes the same `card_address` lookup again. It cannot turn a nonzero game address into
    0 except by that same lookup.
  - The model's splits cut no list. They only divide ExecuteCommandLists.
- **Not the model alone** **[verified, logs]**: 725 is in gate6i, gate6k, gate6n, gate6r,
  gate6t2 and gate6v2. Those are 11:43-13:34 on 2026-11-28, before round 3 (6be6f67, 17:40). It is
  absent from runs 1 and 8.
- **Why it varies from run to run is not proven** **[inferred]**. It depends on which game
  addresses hold a texture's home when the game binds there. That changes with streaming and
  timing, and the model changes the timing.
- **The fix, in `mem::gpu_at`:**
  - a texture's entry (INNER or OUTER) is passed over, and the lookup answers the memory under it
    (the region's, via `region_home`), counted as `TEXTURE_UNDER_BUFFER`, as `covering` does;
  - a home with no card address is never answered;
  - where there is no memory under it, the answer is None, so gfx binds the sink buffer and logs
    the no-home line.
  - Root views (lib.rs, the other caller) already dropped a 0 answer. They now get the memory under
    the texture too, instead of the sink.
- **Test** (`card_reads_of_pc_memory_are_counted_by_class`, mem): a 256×256 texture's home is set
  inside a region, and `gpu_at` is asked inside it.
  - **Red on the present code:** `a buffer bound inside a texture's home gets a card address:
    Some((0, 261888))`. That is card address 0 with a size, 725's shape.
  - **Green:** a nonzero card address, contiguous to the region's end.
- **With lane I1's 2c248e5** (TEXTURE_BASES): only `find` consults it. `gpu_at`'s texture case uses
  `region_home`; its other case uses `home_for`, whose texture answers are now filtered out. So no
  zero comes back either way.

### The 16 × 1334: the game's own barriers, the same class as runs 1 and 8 **[verified: log lines]**
- **All 16 are one class on one texture**, 0x1D7A36549B0: 2560×1440, format 19 (R32G8X24, depth
  with stencil, two planes), flags 0x2 (depth). This is from `7a5f97c`'s fix-up lines.
- **The barrier is the game's own.** It is sent from SHADER_RESOURCE while the layer holds
  DIRECT_QUEUE_GENERIC_READ (layout 19). The three readable lines name 'game list 54 type 0' twice
  and 'game list 12 type 0': game lists, not fix-up lists. The model sent nothing wrong here.
- **The same class without the model:**
  - run 8 (off): 6 on a texture with the same shape (sent SR, held DIRECT_QUEUE_GENERIC_READ, on
    'cut list 63' and 'game list 69');
  - lanes1 (run 1): 2.
  - By rate it is not doubled: s-on has 16 over the 12 world presents 3806-3818 (1.3 a present),
    run 8 has 6 of this class over 4 (4257-4261, 1.5 a present).
- **Where it comes from** **[inferred]**: the game moves the depth texture into layout 19 (the
  console passes 0-30 through: `console_layout`), and a later list names SR as its before. The
  console checks neither.
- **What the model did with it:**
  - where the order was known, it fixed this class: fix-ups 19→6 before 'game list 80', 'game list
    74' and 'cut list 28', both planes, with no error on those fix-up lists;
  - the 16 are on lists it held back because their place in the layer's order was not known (2,660
    withheld, 5,622 lists behind a queue wait).
  - That is the rule part 0 set: a fix-up that may be wrong is not sent.
- **Not fixed here.** A fix that does not depend on the order would make the game's two read
  layouts on this texture one layout. That needs the exe's reason for 19 on a depth texture, a
  ledger fact I do not have. I propose it as the next step, not as part of this hand-back.

### The run's end
- s-on ended in the **game's crash**, not a card stop: "CRASH access violation (0xc0000005) at
  game_scarlett_master.exe+0x23cf683 ... (nobody handled it)", exit 139.
- Before it, one read-back "did not finish the copy in 10 s". Run 8 had the same read-back line.
- Whether a buffer the card read at address 0 led to it is **not proven**. A bind at card address
  0 makes the card read from address 0, and the fix removes that.

### Suite results at `5bf6c6b`
Run one after another at idle priority, alone on the machine **[verified]**:
- `cargo build --profile diag -p app`: builds.
- **Default environment, three times:**
  - gfx 52 passed ×3;
  - stream 70 passed ×3;
  - mem 39 passed in runs 2 and 3. **Run 1 exited with code 3** ("test exited abnormally"), with
    `a_released_home_does_not_stall_a_lookup_from_the_release_hooks_lock_holder` running and no
    test failed. That is mem's intermittent exit 3, reported in earlier rounds. That test does not
    call `gpu_at`, and the fix takes no new lock.
- **`VICTORY_LAYOUTS=0`:** gfx 52 passed.
- **`VICTORY_LAYOUTS=1`:** stream 70 passed.

---

## 00. LATEST: your four questions on the revert (runs 6 and 7)
**Branch `lane3/s-layouts2` at `05238fb`** (merged with orch 7c0bd22):
- `7a5f97c`: the switch, test (f), and size and format in the fix-up log lines.
- `05238fb`: the merge with orch.
- Before them: part 0's `7d980a9`, `26962cc` and `2df25b5` (the fix for the cause).

### (1) What the two big rows are
- **The rows are classes, not textures** **[verified, lib.rs `d3d_ledger::normalise`]**. A tsv row's
  key masks every number and every quoted name, so it masks the resource pointer, the subresource,
  the list pointer and the list's name. The pointer and name in a row are its first instance's.
  "4,818 on 0x2A9F9EBD320" is the count of the class "a DIRECT list's barrier from UNORDERED_ACCESS
  where the layer held SHADER_RESOURCE". The other rows are classes in the same way:
  - 1,033: COMPUTE, sent SR, held UAV.
  - 22: DIRECT, sent SR, held UAV.
  - 7: COMPUTE, sent UAV, held SR.
- **The 12 full lines in run 7's log** (the first three of each class) and the 12 in run 6's are all
  on 'layout fix-up list 1 type 0' (direct) or 'layout fix-up list 0 type 2' (compute)
  **[verified]**.
  - They name 12 different textures in run 7.
  - Texture 0x2A88FE2B600 fails both ways: once on the direct fix-up list (sent SR, held UAV) and once
    on the compute one (sent UAV, held SR). It is handed between the two queues each time, and the
    model is one hand-over behind the layer.
- **Which list sent them:** fix-up lists, in the 24 lines that can be read **[verified]**. For the
  other 5,856 the name is masked. That they are fix-up lists too is **[inferred]**:
  - every class's first three are;
  - nothing else in the model sends a barrier from a model layout on a game queue (own moves go on
    the presenter's and stream's lists).
- **Per frame or per list:** per fix-up list, every frame, over many textures. It is not one texture
  looping **[inferred from the counts]**.
  - Run 7: 5,880 errors over the 55 world presents 4163-4218 (109 a present).
  - Against them: 12,270 subresources fixed in 984 fix-up lists, which is about 18 lists and 223
    subresources a present.
  - So about half of all fix-ups were wrong, and every one of them was a UAV↔SR crossing between
    the direct and compute queues.
- **What the layer held:** the layout the other queue's list left there in the card's order. The
  model had the processor order's layout instead.
- **The textures cannot be named from run 7** **[verified]**. The log has only real pointers, and
  textures.tsv is keyed by game address. `7a5f97c` adds each texture's size, mips, format and flags
  to the fix-up and no-fix-up log lines, so the next run's can be matched to textures.tsv.
- **The order lock against lane W's sched.rs** **[verified, sched.rs]**:
  - `sched::run` takes the lock for a whole game submission: every part, its cell waits, fix-ups and
    ExecuteCommandLists. The present and stream's read-backs take it from their own move to their
    ExecuteCommandLists. gfx's move queue runs inside `run`, under it.
  - So the processor order the model sees is the order of ExecuteCommandLists calls across all
    threads. The lock is right, but it is not enough: that order is not the layer's.
  - A part behind a queue Wait not yet met is checked when the wait is met (probes 150-152), after
    other queues' later calls. That is the cause in part 0. Threads were never the problem.
  - Stream's copy queue uploads take no texture barrier of the model's (a copy list can name only
    COMMON) **[inferred]**. The buffer states (states.rs) are per list and unaffected.

### (2) Error 725 is not the model's **[verified]**
- It was already there before the model:
  - gate6i (11:43) 4, gate6k 2, gate6n 2, gate6r (13:00) 4, gate6t2 4, gate6v2 (13:34) 4.
  - Round 3 was applied as 6be6f67 at 17:40, so all of these come before it.
  - Each of those runs had it in its first one or two world presents, about two a present.
- Run 7's 110 over 55 world presents is the same rate. It is high only because run 7 stayed in the
  world longer.
- The call is IASetIndexBuffer (slot 47, `list_index_buffer`), which is checked when it is recorded.
  Its address comes from `card_address(game address, size)`. A zero there is a game index view with
  no home behind it **[inferred: the function's only source of the address]**.
- Not from slot 27's CreateCommittedResource3: that path is taken only for
  `Dimension != BUFFER`, so buffers are made as before and keep their addresses
  **[verified, lib.rs `dev_create_committed`]**.
- Not from slot 26's texture transitions: they reorder no recorded call and touch no buffer.

### (3) The fix, and a test that fails on the code you ran for the card's reason
- The fix is part 0's (`7d980a9`, `26962cc`, `2df25b5`). A fix-up is sent only where its place in
  the layer's order is known. A queue behind a wait not yet reached, a subresource another queue
  touched behind such a wait, or a subresource not sure: none of these gets a fix-up, and the
  game's own barrier stands.
- **Test (f)**, new, in `texture_layouts_across_queues_and_own_moves_on_warp`, is run 7's largest
  row:
  - a compute list is cut at a cell wait the processor opens, and moves a texture SR→UAV behind it;
  - a direct list submitted after it, with no processor wait between, reads the texture from SR
    (SR→RT→SR), which is right in the card's order;
  - after both, a direct list in order moves it UAV→COMMON.
- **Green** **[verified]**:
  - 0 errors;
  - no fix-up sent (FIXED unchanged), 2 or more counted as not sent;
  - the texture is not sure after the pair, then sure in COMMON.
- **Red on the model you ran** (470110a's rules: no held, out-of-order or not-sure checks; (d) and
  (e) skipped so that (f) runs) **[verified]**:
  - `2 errors`;
  - one is `"... Barrier layout(D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS) ... does not match expected
    layout (D3D12_BARRIER_LAYOUT_SHADER_RESOURCE) using D3D12_COMMAND_LIST_TYPE_DIRECT command list
    ...:'layout fix-up list 0 type 0')"`, the card's 4,818 row;
  - the other is `"... Barrier layout(D3D12_BARRIER_LAYOUT_SHADER_RESOURCE) ... does not match
    expected layout (D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS) using D3D12_COMMAND_LIST_TYPE_DIRECT
    command list ...:'layout fix-up list 0 type 0')"`, the card's 22 row.
- (d) and (e) (part 0) are the same cause with other layouts and with two held queues. Their red is
  in part 0.

### (4) One switch, `VICTORY_LAYOUTS=1`, off by default
- `layouts::on()` reads the variable once per process.
  - Off unless it is `1`.
  - gfx's own tests: on unless it is `0`.
  - stream's tests see gfx as a library, so for them it is off unless it is `1`.
- **Off, gfx and stream send what orch 4622301 (run 1's behaviour) sends** **[verified by reading
  `git diff orch` hunk by hunk; WARP results below]**:
  - **slot 146:**
    - no `note` rewrites or splits;
    - the whole texture's after-layout is stored at record time again (`pre(o).layout`);
    - a side in the undefined layout keeps sync NONE (the 1417 arm is on only with the model);
  - **slot 26:** texture transitions stay legacy;
  - **slot 27:** every resource is made with CreateCommittedResource in its legacy state;
  - **`layout_of_state`:** the old mapping (a combined read state is COMMON);
  - **`texture_layout` and the contract's `layout_ok`:** read `pre(o).layout`, as before;
  - **sched `run`:**
    - no order lock, no `GetDesc`, no fix-ups or moves;
    - no batch cuts for buffers left in a read state (`joins`);
  - **states.rs `close`:** every buffer used goes back to COMMON, as before (no "only read" carry);
  - **the present:** the old barriers, enhanced from `layout` with COPY sync and access, or the
    legacy pair when `layout` is 0, with no order lock;
  - **stream's read-backs:** the old whole-texture barrier from `at_layout` and back, with no order
    lock;
  - **`made`, `begin`, `waited`, `executed`, `at`, `submitted`, `fixup`:** return at once.
- **What stays on with it off:**
  - the contract's ENTRY_FORM fail line keeps the round-3b detail (view address, twin source,
    twin): log text only;
  - views.rs `twin_src` (diag);
  - comments.
- The tests' model cases (`world`'s 1417 and layout cases, `states_on_homes` case 4, and the whole
  layouts test) run only when on. Off, `world` checks orch's own count again (PARKED_COMMON + 5).
- `VICTORY_LAYOUT_FIXUPS=0` stays as a sub-switch with the model on: the model follows the layouts
  but sends no fix-up or move.

### Suite results at `05238fb` (merged with orch 7c0bd22)
Run one after another at idle priority, with nothing else on the machine (`cargo test --profile
diag -p <crate> --offline -j 6`) **[verified]**:
- **Default environment** (gfx's tests: model on; stream's: off; mem):
  - gfx 51 passed ×3;
  - stream 70 passed ×3;
  - mem 38 passed in runs 1 and 3. **Run 2 exited with code 3** ("test exited abnormally") with no
    test failed, which is mem's intermittent exit 3 reported before. This branch does not touch mem.
- **`VICTORY_LAYOUTS=0`** (gfx, model off: orch's own assertions, PARKED_COMMON + 5): gfx 51 passed
  ×3.
- **`VICTORY_LAYOUTS=1`** (stream with the model on: the read-backs through `own_move`):
  - stream 70 passed in runs 1 and 3;
  - **run 2 FAILED**: `card::tests::a_range_lands_on_the_card_and_becomes_its_home` at card.rs:2943,
    "a job begun before a newer send is dropped at its finish", left 2.
- **Stream, six more runs each, alone on the machine** **[verified]**:
  - model off (default): 5 of 6 passed. Run 1 FAILED in
    `wire::tests::handed_conversions_pass_the_gate_in_order` at wire.rs:1030, the wall-clock limit
    ("218 ms" against 160);
  - model on (`VICTORY_LAYOUTS=1`): 5 of 6 passed. Run 6 FAILED in
    `card::tests::the_window_is_one_card_buffer_filled_at_arrival` at card.rs:2857
    (`window_filled(base) && !window_filled(base + 3 * TILE)`).
  - Totals over the clean runs: off 1 of 9 failed, on 2 of 9.
- **Not the model's** **[inferred]**:
  - stream fails with the model off as well;
  - the three tests that failed are in card.rs and wire.rs, which this branch does not change;
  - none of them reaches the read-backs, `own_move` or `layout_order` (card.rs's only uses of gfx
    are `castable_formats`, `card_mark` and `release_after_recorded`);
  - they depend on process-wide counters (`STALE_JOBS`) or wall-clock limits under parallel tests at
    idle priority.
  - At `0b0e34c` stream failed 2 of 3: the card.rs counter assert, and wire.rs:1030 ("2751 ms").
- **The off suite was off** **[verified]**: `VICTORY_LAYOUTS=0 cargo test -p gfx texture_layouts
  --nocapture` passes and prints none of its "layouts ..." lines, so the test returned at its
  switch check.
- `host`'s verdict table does not name the counter whose text changed (`NO_ACCESS_KEPT`)
  **[verified, grep]**.
- The app builds (`cargo build --profile diag -p app`).

---

## 0. FIRST: the regression (error 1334 on fix-up lists: runs 5, 6, 7), cause and fix
**Branch `lane3/s-layouts2`, commits for this part:**
- `7d980a9` no fix-up whose place in the layer's order is not known.
- `26962cc` "not sure" kept apart from the layout; every pending out-of-order touch kept; a list
  behind a wait for moves counts as held; tests (d) and (e).
- `2df25b5`:
  - the model drops what it holds when the device changes;
  - a switch, `VICTORY_LAYOUT_FIXUPS=0`;
  - test cells kept for the run (the suite crash, below).
- `0b0e34c` merge of orch 79a0973..4622301 with `-s ours`.
  - orch has nothing past 470110a but the revert 4622301, and 470110a's tree is f5c2ec7's.
  - A normal merge would have applied the revert's hunks wherever this branch had not touched them
    since, including the 1047 and 1417 fixes. So this branch is orch before the revert, plus this
    part.
  - `git diff orch` is therefore the whole model again: rounds 3 and 3b, plus this fix. It is
    for you to re-apply or not after a card run.

**Cause** **[verified: probes 150-152 under the debug layer, and runs 5-7's logs]**: the debug layer
checks a submission in the card's order, not the processor's.
- An ExecuteCommandLists behind a queue Wait not yet met is checked only when the wait is met. That
  is after lists other queues submitted later on the processor.
- Probe 150: a direct queue is held at a gate and its list moves COMMON→RT. A compute list submitted
  after it moves COMMON→UAV, and is accepted, so the layer checked it first. When the gate opens,
  the held list fails: "Barrier layout(COMMON) ... does not match expected layout(UNORDERED_ACCESS)".
- Probes 151 and 152: a second direct queue submitting after the held one sees the layout from before
  the held list (RT→SR refused with "expected COMMON"; COMMON→SR accepted).
- The model applied each PC list's layouts when `sched::run` handed it to the queue, in processor
  order. lane W's `sched` cuts a game list at every cell wait (slot 74) and puts a queue Wait before
  the next part, so parts after a wait are checked when the cell is written, often by another
  queue's later work. Fix-ups were computed from layouts the layer had not reached yet, or had
  passed.

**The logs agree:**
- **run5.log:** just before the first 1334 (line 44754), compute queues 2, 3 and 4 were put behind
  cell waits not yet true (lines 44330, 44359, 44385: "waits for cell ... reads 0; the processor
  writes it"). The cell queue 2 waits for (..ff98) is written just before the errors ("value 4511
  written to 0x2523176ff98").
- **run6 and run7** (470110a, which logs fix-ups and has the order lock):
  - every 1334 that can be read in full (the first three of each class, 12 a run) is on a fix-up
    list. Run 6 has 263 + 55 + 22 + 12 and run 7 has 4818 + 1033 + 22 + 7, in the same form as
    run 5's. Those counts are classes, not textures (part 00);
  - run 7's first logged fix-ups are all before "cut list 16 type 2", a part after a cut, with
    4 cell waits put before them.
- So the order lock (f5c2ec7) did not help. The order was never a matter of threads.

**Fix: a fix-up is sent only where its place in the layer's order is known** (layouts.rs):
- `waited` records every queue Wait gfx puts on a queue: sched's cell waits, the game's queue waits
  (lib.rs `submit`), and the waits for moves on gfx's direct queue.
- A queue is **held** while one of those fences has not reached its value on the card.
  `GetCompletedValue` lags the layer, so this errs toward "held".
- A held queue's lists get **no fix-up and no move**: the game's own barrier stands. Their touches
  are recorded per subresource as out of order (`DEFERRED`: every pending touch with its queue and
  the batch's stamp) until the card passes the batch.
- A list behind a wait for moves counts as held too.
- A touch of a subresource while another queue's out-of-order touch is pending marks it **not
  sure** (`NOT_SURE`, apart from the layout value).
  - A not-sure subresource gets no fix-up.
  - A list in order (queue not held, no other queue's touch pending) makes it sure again.
  - The layout value stays in processor order: it is what `texture_layout`, the present and the
    read-backs use, and own moves on a not-sure texture are counted (`OWN_UNSURE`). Nothing turns a
    guess into a known layout.
- Counters: `UNSURE` (fix-ups not sent; the first 16 logged with list, texture, subresource, both
  layouts and the reason), `HELD`, `OWN_UNSURE`.
- Switch `VICTORY_LAYOUT_FIXUPS=0`: no fix-ups or moves at all, the game's barriers alone. Its
  reason line then reads as a held queue.

**Tests** (`texture_layouts_across_queues_and_own_moves_on_warp`, the game's slots, two queues, cut
lists):
- **(d)** A direct list is cut at a cell wait; its second part goes SR→RT→COMMON, right in the card's
  order. A compute list submitted after it goes COMMON→UAV→SR and writes the cell. Both are
  submitted with no processor wait between them. Then an in-order direct list goes COMMON→RT.
  - Green: 0 errors.
  - The held part's fix-up is not sent ("its queue waits for a fence not yet reached").
  - The texture is not sure after both. The in-order list, right in the layer's order and wrong in
    the model's (COMMON against SR), gets no fix-up ("its layout is not sure").
  - It ends sure, in RT, checked through `layouts::submitted` and `layouts::unsure`.
- **(e)** Two queues held behind processor cells, both on one texture, the cells opened in the other
  order than submitted (the layer takes the compute list first); then an in-order list.
  - Green: 0 errors, no fix-up, not sure until the in-order list, then sure in COMMON.
- **Red, run 5's model** (the held and out-of-order rules off):
  - `2 errors ["1334: ID3D12CommandQueue1::ExecuteCommandLists: Barrier
    layout(D3D12_BARRIER_LAYOUT_COMMON) ... does not match expected layout
    (D3D12_BARRIER_LAYOUT_SHADER_RESOURCE) ...", "1334: ... Barrier
    layout(D3D12_BARRIER_LAYOUT_SHADER_RESOURCE) ... does not match expected layout
    (D3D12_BARRIER_LAYOUT_COMMON) ..."]`.
  - These are on the fix-up lists, the runs' form.
- **Red, "not sure" off:** `1 errors ["1334: ... Barrier layout(D3D12_BARRIER_LAYOUT_SHADER_RESOURCE)
  ... does not match expected layout (D3D12_BARRIER_LAYOUT_COMMON) ..."]`, the in-order list's
  fix-up in (d). (e) did not run in that build because (d) failed first. **[verified]**
- **A suite crash this part caused, and its fix:** the first build crashed the gfx suite with an
  access violation in parallel mode (`world` after this test). (e)'s cells were on the test
  thread's stack, and sched keeps every cell's address for the run (`cpu_cells` reads processor
  cells at every submit). Once that thread ended, the next test read freed memory. The cells now
  live for the process, as the game's stay put. Afterwards, 3 of 3 parallel runs passed
  **[verified]**.

**Not proven:**
- Whether the card run's 1334s on fix-up lists go to 0 needs a card run. Read rows 1334 naming
  'layout fix-up list', the `UNSURE` count with its 16 lines, and `HELD`.
- Expect UNSURE in the hundreds a frame with six queues busy. For each subresource it counts, the
  game's own barrier stands as before the model: lanes1 had 2 such 1334s.
- The layer's view of fences runs ahead of `GetCompletedValue`, so some fix-ups that would be right
  are withheld too. That costs nothing but the fix.

**Error 725** (IASetIndexBuffer with a zero BufferLocation, presents 4507-4508): not reachable from
the layout split.
- The row's call is `ID3D12CommandList::IASetIndexBuffer`, checked when it is recorded, not at
  ExecuteCommandLists **[verified, run5.d3d-messages.tsv]**.
- The split only divides ExecuteCommandLists between PC lists already closed. It never cuts a list
  or moves a recorded call **[verified, sched.rs `run`]**.

**Suite results for this part:** at `0b0e34c`: gfx 51 passed ×3, mem 38 passed ×3; stream 70 passed
once and FAILED twice (card.rs:2950, wire.rs:1030; see part 00). The later results are in part 00.

## Branch and commits (the earlier part of round 3b, applied as orch 470110a and reverted by 4622301)
Branch `lane3/s-layouts2`, from orch 79a0973, merged with orch 21510a6; part 0's commits and the
merge with 4622301 are listed in part 0.
- `9e21df8`: cherry-pick of round 3's 41854b7, which was not in 79a0973. It logs the first 16
  fix-ups and adds two test cases: the discard with its DISCARD flag, and two read kinds in one
  batch.
- `33c8d35` gfx layouts: gfx's and stream's own texture moves per subresource from the model; moves
  a compute or copy list cannot name made on gfx's direct queue, ordered by fences; legacy texture
  transitions and legacy-state texture creation as enhanced (error 1350's class)
- `ff50b02` Merge branch 'orch' into lane3/s-layouts2. The only conflict was at the end of tests.rs,
  where both sides had appended a test; both were kept.
- `ad1aeb3` tests: the closing brace the merge with orch dropped.
- `f5c2ec7`:
  - one order lock for the model and the layer;
  - combined read states mapped to their layouts, and slot 26's texture states put through
    `legal_for`;
  - own moves keep no entry for a texture the model never saw;
  - test: the queues' ping-pong with no processor waits;
  - contract: the form line names the view's start and its twin.

## Test results for the earlier part (at f5c2ec7; part 0's are in part 0)
`cargo build --profile diag -p app --offline`: Finished. The result lines at f5c2ec7, while the
orchestrator's run 5 was on the machine:
- gfx, three times: `test result: ok. 51 passed; 0 failed; 7 ignored; 0 measured; 0 filtered out`
- stream runs 1 and 2: `test result: ok. 70 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out`
- stream run 3: `test result: FAILED. 69 passed; 1 failed`. The failure is
  `wire::tests::handed_conversions_pass_the_gate_in_order` at wire.rs:1030, `assert!(took < 160)`,
  which measured `2751 ms`. It is a wall-clock assertion on converter threads, and that test does not
  reach the read-back path changed here. **Under load; not proven either way.**
- mem run 1: `test result: ok. 38 passed; 0 failed; 27 ignored; 0 measured; 0 filtered out`
- mem runs 2 and 3: `process didn't exit successfully: ... (exit code: 3)`. Run 3 stopped in
  `tests::a_card_written_placeholder_buffer_is_a_window_of_the_area`. This is the same intermittent
  failure as last round (then in `only_streamed_textures_are_marked_for_demotion_first`). mem has no
  changes on this branch. Reported as seen, not rerun to green.

## 1. gfx's and stream's own texture barriers feed the layout model
Each site was read line by line **[verified]**.
- **present.rs `show`.**
  - Before: one whole-texture barrier from `texture_layout` (subresource 0's submitted layout) to
    COPY_SOURCE, and back. When the layout was 0, it used legacy COMMON transitions instead.
  - The copy reads subresource 0 only. Where the other subresources were in other layouts, the
    whole-texture barrier named the wrong before for them (1334). The legacy form was error 1350's
    class.
  - Now: `layouts::own_move(list, src, Some(0), COPY_SOURCE, made)` moves only subresource 0, from
    its submitted layout. `.back()` returns it.
  - The old `src_barrier` is deleted. The back buffer keeps its legacy transitions: swap-chain
    buffers never take an enhanced barrier.
- **stream readback.rs, write-back and read-back.**
  - Before: one whole-texture barrier from `at_layout` to COPY_DEST or COPY_SOURCE, and back. The
    copies cover every subresource, so the same fault applied.
  - Now: `gfx::own_move(list, res, None, COPY_*, at_layout)` moves every subresource from its own
    submitted layout, and `.back()` returns it. `at_layout` is only the fallback for a texture the
    model has not seen.
  - stream's own `barrier` fn is deleted (no other callers).
- **`own_move`** (layouts.rs):
  - It is SYNC_ALL, with each side's access set from its layout.
  - A subresource already in the target layout is left alone.
  - A subresource in UNDEFINED comes back in COMMON, and that is recorded as its submitted layout:
    the only touch these sites leave.
  - Counter: `OWN`.
- **twin.rs.**
  - `enter` and `leave` move the twin UA→COPY→UA (lines 294/296 and 310/312); `inside` moves it
    UA→UA. All of them return what they move.
  - On the depth texture, `leave` moves COPY→COPY (303), the layout the rewritten game barrier
    left it in.
  - The twin is made in UNORDERED_ACCESS, and is now registered with `layouts::made`. Before, the
    model would have taken it as COMMON at its first noted barrier: the non-planar inside case
    rewrites the game barrier onto the twin.
- **textures.rs.** Its only texture barrier (line 461) is inside a test with its own device. The
  runtime read-back calls pass `texture_layout` to stream as the fallback.
- **Test** `texture_layouts_across_queues_and_own_moves_on_warp` (b): mip 0 in RENDER_TARGET, mip 1
  in COMMON, then `own_move(None, COPY_SOURCE)` and back on a PC list.
  - Green: 0 errors, both subresources moved, the texture back in COMMON.
  - Red (all moves from subresource 0's layout, the old way): `1 errors ["1334:
    ID3D12CommandQueue1::ExecuteCommandLists: Barrier layout(D3D12_BARRIER_LAYOUT_RENDER_TARGET) ...
    subresource = [1], does not match expected layout (D3D12_BARRIER_LAYOUT_COMMON) ..."]`
    **[verified]**.

## 2. A layout a compute or copy list expects that its queue type cannot name
- **What D3D expects.**
  - Spec, "Layout Transitions" and "Command Queue Layout Compatibility": both layouts of a barrier
    must suit the queue doing it. Our measured table is in `s-r3-handback.md`: a compute list cannot
    name target, depth, resolve or any DIRECT_QUEUE_* layout; a copy list only COMMON.
  - Spec, "Fence Barriers" and "Cross Queue Synchronization": work on different queues is ordered
    only by fences (queue Signal and Wait).
  - Layouts belong to the texture whatever queue moved it (probes 20 and 23). So the move must be
    made by a direct queue, ordered after the work that left the texture there and before the list.
- **Measured** **[verified]**:
  - Probe 142: direct queue A puts the texture in RENDER_TARGET and signals. Direct queue B waits,
    moves it RENDER_TARGET→SR, and signals. The compute queue waits, then its list moves it SR→UAV.
    Clean.
  - Probe 144: the same with queue A held at a gate while all of it is submitted. Clean: the layer
    takes the fence order.
  - Probe 143: without B. 1334 "expected RENDER_TARGET ... using D3D12_COMMAND_LIST_TYPE_COMPUTE".
- **The fix** (layouts.rs `across`, `executed`; sched.rs `run`, `execute`):
  - Every ExecuteCommandLists that `sched::run` sends is followed by a signal of a per-queue fence
    the layouts own. The fence value is stamped on each texture that batch's lists touched
    (`Fix::joins`, then `executed`).
  - When a list's first barrier expects a layout its type cannot name, but a direct list can name
    both:
    - gfx's own direct queue ("layout moves queue (direct)") waits for the stamps of those textures,
      records the moves on a pooled fix-up list, executes them and signals its fence;
    - `sched::run` executes the batch so far, then makes the list's queue Wait for that value, then
      goes on.
  - A layout no queue type can move to is counted (`UNMOVED`) and logged, not moved.
  - Since part 0, a move is made only where a fix-up would be: the list's queue not held, no other
    queue's out-of-order touch pending, and the layout sure.
  - Waiting on the last toucher's batch, not the toucher's whole submission, keeps a waiting list
    later in that submission out of the order.
- **The order lock** (`layouts::layout_order`).
  - The model applies layouts at `fixup`, and the layer checks them at ExecuteCommandLists. These
    two orders agree only if no other thread's fix-ups or own moves fall between them.
  - The lock is held across `sched::run`. Nothing in `run` waits on the processor: cell waits are
    queue Waits and signals are queue Signals.
  - It is also held from `own_move` to its ExecuteCommandLists: in present.rs up to the copy's
    ExecuteCommandLists, before the Present call; in stream around each read-back submit, before
    its fence wait.
  - Whether the game submits from two threads at once was not checked in the exe. The lock makes the
    order hold either way **[inferred]**.
- **Test** (a), shaped like the game's queues handing work across (X-721):
  - a direct game list leaves both mips in RENDER_TARGET, then waits (slot 74) for a cell;
  - a compute game list's first barrier says SHADER_RESOURCE→UNORDERED_ACCESS, then it writes that
    cell (slot 72);
  - both are submitted back to back with no processor wait between them, then one wait for both;
  - a direct list then returns the mips to COMMON.

  If the move waited for the direct submission's end, the queues would deadlock and the 10 s wait
  would fail. They came out **[verified]**.
  - Green: 0 errors. `CANNOT` +2, one move list on gfx's direct queue.
  - Red (`across` off): `2 errors ["1334: ID3D12CommandQueue1::ExecuteCommandLists: Barrier
    layout(D3D12_BARRIER_LAYOUT_SHADER_RESOURCE) ... subresource = [0], does not match expected
    layout (D3D12_BARRIER_LAYOUT_RENDER_TARGET) ..." (and subresource [1])]` **[verified]**.
  - The layer warns 1356 that the move list has only barriers. That is a hint, not an error.

## 3. Legacy barriers on textures, then an enhanced barrier (error 1350's class)
- **What D3D expects.** Spec, "Interop with legacy ResourceBarrier": a texture given a legacy state
  other than COMMON (by a barrier, or at creation) must go back to COMMON before an enhanced barrier
  names it. One in an enhanced layout must be in COMMON before a legacy one names it.
  **[verified]** Measured:
  - error 1350 (probes 11-15), and 1351 "Resources assigned legacy states by barriers or at create
    time must be transitioned to common state before switching to enhanced barriers";
  - legacy UAV barriers are accepted on a texture in an enhanced layout, with a resource or null
    (probes 140, 141).
- **What the console does.** `ResourceBarrierX` turns every legacy entry into an enhanced barrier
  (`ConvertAndCallEnhancedBarrier` → `ConvertTransitionBarrier` → Barrier; s-r3-handback §2). So on
  the console there is only one kind **[verified, read on 8092]**.
- **The fix, by class, at the two places all such cases pass:**
  - **Slot 26 (`list_barrier`).** A transition on a game texture is sent as the enhanced texture
    barrier the console makes of it:
    - layouts from the states (`layout_of_state`), access from the layouts, SYNC_ALL, its
      subresource index;
    - it goes through slot 146's path, so the 31, twin and flagless rewrites and the layout model
      apply;
    - a split barrier's BEGIN_ONLY half is left out (counted), and its END_ONLY half makes the move;
    - UAV and aliasing barriers stay legacy;
    - counters `LEGACY_TEXTURE`, `LEGACY_TEXTURE_BEGINS`.
  - **Slot 27 (`dev_create_committed`).** A texture is made with `CreateCommittedResource3` in the
    layout of its legacy state (spec, "Initial Resource State"), not with `CreateCommittedResource`
    in the state. Buffers are unchanged.
    - Slots 127 and 133 already made textures in layouts.
    - The world test's depth texture, made by slot 27 in DEPTH_WRITE, showed it: "state
      D3D12_RESOURCE_STATE_DEPTH_WRITE does not support barrier interrop" as soon as slot 26 became
      enhanced. Before that the game's own slot-146 barrier on any such texture would have been 1350.
- **Test** (c): a texture made by slot 27 in PIXEL_SHADER_RESOURCE, moved to RENDER_TARGET by
  slot 26, then to COMMON by slot 146.
  - Green: 0 errors, layout COMMON in the model.
  - Red, creation fix off: `1 errors ["1350: ... state D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE does
    not support barrier interrop ..."]`.
  - Red, slot-26 conversion off: `2 errors ["1351: ID3D12CommandList::Barrier: Resources assigned
    legacy states by barriers or at create time must be transitioned to common state before
    switching to enhanced barriers.", "1350: ..."]` **[verified]**.
- **States to layouts.**
  - `layout_of_state` used to send any combined state to COMMON without a word. Now combined read
    states go to DEPTH_STENCIL_READ when the depth read is among them, else to GENERIC_READ (spec,
    "Equivalent D3D12_BARRIER_LAYOUT for each D3D12_RESOURCE_STATES bit").
  - A state with a write among other bits is counted (`STATES_UNMAPPED`) and logged, then sent as
    COMMON.
  - Slot 26's texture states go through `pcrange::legal_for` with the real texture's flags first, as
    the legacy path did. `legal_for` drops the target state without its flag, turns unordered into
    depth-write for depth textures without the unordered flag, drops the depth states without the
    depth flag, and drops vertex/constant, index and indirect states on textures.
  - Which states the game passes to slots 26 and 27 on textures was not counted from the exe
    **[not done]**. The run's `STATES_UNMAPPED` and its log lines will name any that fall through.
- **Every creation site, regrepped** without the paren and without a line limit (all crates):
  - The game-facing texture makers are slot 27 (fixed), slot 127, slot 133 and its pd path
    (lib.rs ~3015). The last three already make textures in a layout.
  - stream's textures (card.rs 987, 1384, 1396) are made in COMMON layouts. Its reserved buffers
    (827) are legacy COMMON, and its other committed resources (585) are buffers.
  - mem's are buffers (card.rs 244, homes.rs 586 and 606).
  - gfx's other legacy-state creations are its own buffers, upload or read-back resources, or test
    textures (`shader` rectgs, `rt` builder).

  **[verified, read]**

## 4. "A buffer entry of another form than the program's" (15,966 in lanes1)
**What the log has** **[verified, lanes1.log]**:
- 36 lines beginning `gfx: contract: a buffer entry of another form`, which are the first per
  (pipeline layout, kind, binding). 62 lines name the counter: those 36 plus 26 trace headers.
- 19 shapes across 15 programs: 14 compute, 1 mesh. The brief's "15 of 40" is most likely these
  15 programs over about 40 lines.
- The counter's 15,966 is not split by shape anywhere in the log or its .tsv files. The counts below
  are logged lines (bindings), not hits.
- **The translator's rule, read** **[verified]**: `crates\xlate\src\emit\lower.rs` `raw_twin`
  (line ~9931) sends a read to the twin only for DXIL resource kinds 11 (raw) and 13 (constant),
  from the heap or a table. Every other kind, structured (12) and typed included, reads the slot's
  own descriptor index.
- **Why the 19 raw rows have no twin: narrowed, not settled.** gfx makes the twin at `publish`
  wherever `TWIN_SRC` holds the slot. Every buffer view maker on the engine path calls `raw_twin`
  (lib.rs 2105, 2191, 3282, 3333), and every copy carries it (`carry_twin`: the simple copy, the six
  inlined copies, `copy_remainder`). What was ruled out and what is left:
  - Host slots running out is ruled out: the log has no "no host slot left for a raw twin".
  - The remaining candidates are views off the 4-byte line in their home (`TWINS_OFF_LINE` = 31 in
    lanes1, enough to cover 19 slots), the folded ring, or the port-5 note in `title_first`.
  - Since f5c2ec7 the form line prints the view's address, whether the slot has a twin source, and
    whether it has a twin. The next run's lines settle this, and the four offset and format rows
    below.

**The rule that decides:**
- The translator (frozen) already sends **raw** reads to the slot's raw twin (xlate `raw_twin`, the
  TWIN run), so a raw expectation is met in gfx by a twin at that slot.
- **Structured and typed** reads use the slot's own descriptor. They can only be met in gfx by a
  view in the program's form at that slot. Where readers of one slot disagree, as at table 0
  entries 0 and 1, one per reader: a per-draw copy of the table with that entry re-made.
- Direct3D can make the program's view over the same bytes only if the byte start lies on the new
  element (Direct3D 12 view rules: `FirstElement` counts elements). A typed view's element is its
  format's size.

| Logged | Shape (program expects, slot holds) | Where it can be met | Why |
|---|---|---|---|
| 19 | Raw, from structured 48 (4), 20 (3), 76 (2), 44 (2), 304 (2), 912, 72, 456, 416, 248, 136 (1 each) | **gfx** (twin), unless the view's home start is off the 4-byte line | A raw twin of the same bytes, which the translator already reads. These slots have none (see above). A view off the 4-byte line in its home has no raw form, so it needs the translator **[inferred]** |
| 6 | Structured 4, from typed 4 | **gfx** (per reader) | The typed view's start is a multiple of 4, so a structured stride-4 view fits |
| 3 | Structured 4, from raw | **gfx** (per reader) | A raw start is 4-aligned (`raw_span`) |
| 1 + 1 | Structured 4, from structured 416 / 136 | **gfx** (per reader) | The start is FirstElement×416 (or ×136): a multiple of 4. The same slots are read Raw by 220b2422, so they are per reader |
| 1 | Structured 64, from raw (0d91418a table 1 entry 4) | **gfx only if the start is a multiple of 64**, else **translator** | The start is not in the log. Off the line, the program needs a start remainder in elements, which only the translator can add |
| 1 | Structured 92, from structured 1580 (0d91418a table 0 entry 8) | **gfx only if FirstElement is a multiple of 23**, else **translator** | 1580 = 4×395 and 92 = 4×23, so FirstElement×1580 is a multiple of 92 only when 23 divides FirstElement |
| 2 | Typed (element unknown), from structured 304 (0d91418a table 1 entries 3, 13) | **translator** | The game's descriptor has a format and a stride of 304 (`title_buffer_form` makes it structured because the stride is not the format's size). No PC typed view steps 304 bytes per element: the program must load raw at i×304 and convert the format itself |
| 2 | Typed (element unknown), from raw (0d91418a table 1 entries 6, 12) | **gfx if the game's format is a real format with a 4-byte-aligned start**, else **translator** | A typed view needs the console format, which the facts do not show here **[inferred]** |

In bindings: 30 of 36 can be met in gfx (19 of them only if the view's start is on the 4-byte line),
2 need the translator, and 4 depend on the view's offset or format. Those 4 are all in program 0d91418a, and the next run can settle them by logging the
view's byte start and format in the ENTRY_FORM line. **Not built this round**: the brief asked for
the split only. The gfx part needs two things:
1. a twin at every raw-read slot, a gfx class;
2. per-reader table copies for structured reads.

## lib.rs changes, by function
- `list_barrier` (slot 26): game texture transitions are collected as enhanced entries and sent
  through `list_enhanced_barriers` after the legacy ones.
- `dev_create_committed` (slot 27): textures are made with `CreateCommittedResource3` in their
  state's layout.
- New statics `LEGACY_TEXTURE` and `LEGACY_TEXTURE_BEGINS`.
- `pub use layouts::{layout_order, own_move, OwnMove}`.
- `layout_of_state`: combined read states and the `STATES_UNMAPPED` count.

## Not done or not proven
- The NVIDIA driver's behaviour is not seen: there is no card run. Read in the next run:
  - rows 1334, 1350 and 1351 in `.d3d-messages.tsv`;
  - the counters `gfx layouts: moves made on gfx's own direct queue`, `... no queue could move them
    to`, `... gfx or stream moved for its own copy`, and `gfx: the game's legacy texture transitions
    (slot 26) sent as enhanced`;
  - the log lines "moved on gfx's direct queue first".
- The model's entries for textures the game releases are kept until a new texture is made at the
  same address (`made` replaces them). They are not freed at release.
- Moves across queues follow the processor's submission order of the batches. If the game submits a
  compute list before the direct work it waits on (both behind cells), the stamp seen is the older
  one, and the move can come before that work on the card **[inferred]**.
- Fix-up and move lists use SYNC_ALL. The layer's warning 1356 suggests NONE for barrier-only
  submissions, which would be legal on gfx's own queue. Not taken (no speed work).
- `texture_layout` and `layouts::at` read subresource 0 only (unchanged).
