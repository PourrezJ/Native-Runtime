# Lane S, round 3: what Direct3D expects of texture layouts (errors 1334, 1417, 1047)

No open question.

Citations: the Microsoft pages are cited by title and section, paraphrased, not quoted, because the
rules limit quoting. The debug layer's texts are quoted from our logs and tests. Each statement is
marked **[verified]** (read or measured here) or **[inferred]**.

## Branch and commits
Branch `lane3/s-textures`, from orch 5710231. The orchestrator applied the first three commits as
orch 6be6f67. The branch was then merged with orch 79a0973; `git diff orch` is now only 41854b7.
- `e6b0286` gfx states: no close-time return for buffers a list only read; a writer after them starts its own submission (error 1047's class)
- `9d315c0` gfx slot 146: texture sides in the undefined layout keep no access and take SYNC_ALL (error 1417's class)
- `b2d3f87` gfx layouts: one layout model for textures, per PC list and resolved in submission order, with fix-up lists at submit (error 1334's class)
- `ba22086` Merge branch 'orch' into lane3/s-textures
- `41854b7` gfx layouts: the first 16 fix-ups named in the log; tests: the discard with its DISCARD flag, two read kinds in one batch (**new since 6be6f67**)
- `a8482b1` Merge branch 'orch' into lane3/s-textures (orch 79a0973. The conflicts in layouts.rs and tests.rs were only 41854b7's own lines against their 6be6f67 form; this branch's side was taken.)

## Test results (after the merge, at idle priority, -j 6)
`cargo build --profile diag -p app --offline`: Finished. The result lines, after the merge with
79a0973:
- gfx, three times: `test result: ok. 49 passed; 0 failed; 7 ignored; 0 measured; 0 filtered out`
- mem run 1: `test result: ok. 38 passed; 0 failed; 27 ignored; 0 measured; 0 filtered out`
- mem run 2: `process didn't exit successfully: ... mem-3d410f7bf3cb9370.exe (exit code: 3)`. It stopped
  in `tests::only_streamed_textures_are_marked_for_demotion_first`.
- mem run 3: `test result: ok. 38 passed; 0 failed; 27 ignored; 0 measured; 0 filtered out`

The mem failure is intermittent. On this branch it was seen 4 times in about 16 runs at idle priority
(once `FAILED. 37 passed; 1 failed`, otherwise exit code 3), and never at normal priority. This
branch has no changes to `crates/mem` or `crates/host` against its base (`git diff 5710231 --
crates/mem crates/host` is empty). It is reported as seen, not rerun to green. **Not this lane's
fault, not proven either way.**

## 1. Direct3D 12's enhanced-barrier rules for textures
The source is Microsoft's "Enhanced Barriers" spec (DirectX-Specs, D3D12EnhancedBarriers.html). The
probes are the throwaway WARP probe module from this round, run under the debug layer (removed
before the commit; the source is at `scratch\port\lanes\s-r3-probes.rs.txt`).

- **Layouts per queue type.** Spec, "Layout Transitions" and "Command Queue Layout Compatibility":
  both LayoutBefore and LayoutAfter must suit the queue type doing the barrier. For example, a
  compute queue can neither move into nor out of RENDER_TARGET. Spec, "Queue type specific
  layouts": a DIRECT_QUEUE_* or COMPUTE_QUEUE_* layout may only be used on its own queue type.
  Spec, "Copy Queues": copy queues have no layout transitions, and what they touch stays in COMMON.
  **[verified]** These are the LayoutBefore values each list type accepts, measured (probes 40-131;
  error 1334 "LayoutBefore ... is incompatible with command list type"):

  | List type | Accepted | Refused |
  |---|---|---|
  | Compute | COMMON, GENERIC_READ, UAV, SR, COPY_SOURCE, COPY_DEST, COMPUTE_QUEUE_* | RENDER_TARGET, DEPTH_STENCIL_WRITE, RESOLVE_SOURCE, every DIRECT_QUEUE_* |
  | Copy | COMMON | everything else, COMPUTE_QUEUE_COMMON included |

  The direct list's set comes from the spec's table **[inferred]**.
- **What access each layout allows.** Spec, "Layout Access Compatibility" (the table) and "Access
  Transitions": ACCESS_COMMON means any access the layout allows. **[verified]** Measured:
  - A layout other than UNDEFINED with AccessBefore NO_ACCESS needs SyncBefore NONE (1331, "LayoutBefore
    must be LAYOUT_UNDEFINED or SyncBefore must be SYNC_NONE when AccessBefore is ACCESS_NO_ACCESS";
    probes 80-131).
  - The same holds on the after side (1331, probe 29).
  - UNDEFINED with NO_ACCESS is accepted with SYNC_ALL on either side (probes 36-38).
  - `layout_access` in lib.rs gives the access gfx uses for each layout.
- **SyncAfter NONE and SyncBefore NONE.** Spec, "Synchronization":
  - SyncBefore NONE requires AccessBefore NO_ACCESS and forbids any earlier barrier or access to the
    subresource in the same ExecuteCommandLists scope.
  - SyncAfter NONE requires AccessAfter NO_ACCESS and forbids any later one in that scope.
  - Spec, "Sequential Barriers": a later barrier's SyncBefore must contain the earlier one's SyncAfter.

  **[verified]** Measured:
  - Probe 30, in one list: "has been accessed before, a barrier that specifies D3D12_BARRIER_SYNC_NONE
    as SyncBefore is invalid" (1417).
  - Probe 31, two lists in one ExecuteCommandLists: "cannot be accessed after a previous barrier
    specifies D3D12_BARRIER_SYNC_NONE as SyncAfter in the same ExecuteCommandLists scope" (1417).
  - Probe 17, the second list in its own ExecuteCommandLists: clean.
- **The layout at the start of a list and of an ExecuteCommandLists.**
  - Spec, "Layout Transitions": a subresource's layout after a sequence of barriers is the last
    LayoutAfter.
  - Spec, "Initial Resource State" and "New Resource Creation API's": a texture starts in its creation
    layout, or in the layout that matches a legacy creation state.
  - There is no decay for layouts; decay is a legacy buffer-state rule (spec, "Resource State
    Promotion and Decay").

  **[verified]** Measured:
  - A layout lasts across ExecuteCommandLists. Probe 10 gave 1334 "expected RENDER_TARGET" one
    submission later.
  - Each subresource has its own layout. Probe 21: a whole-texture barrier over mixed layouts gave
    1334 on subresource 1.
  - The layer checks each list's first barrier at ExecuteCommandLists against what the earlier lists
    left. Probe 24: 1334 at ExecuteCommandLists. Probe 25: a list between them doing the move made it
    clean.
  - A discard (LayoutBefore UNDEFINED) is accepted whatever is held (probe 22). Spec,
    "D3D12_BARRIER_LAYOUT_UNDEFINED": the old layout does not matter there.
- **What crosses queues.**
  - Layouts follow the texture from queue to queue. Probe 20: COMMON on direct, then UAV on compute,
    then SR on direct: clean. Probe 23: a texture made DIRECT_QUEUE_GENERIC_READ, then a compute list
    naming SR: 1334 "expected DIRECT_QUEUE_GENERIC_READ" (the run's form).
  - Spec, "COMMON Layout" and "Barrier-Free Access": COMMON and the queue-type common layouts can be
    used without a barrier once nothing is outstanding.
  - Spec, "Interop with legacy ResourceBarrier": a texture in a legacy state other than COMMON must
    go back to COMMON before an enhanced barrier names it. **[verified]** Probes 11-15: error 1350.
- **NVIDIA driver seen in our logs.** lanes1 and lanes2 show the layer's texts only. A wrong layout
  showed as no driver message of its own: the submission is refused by the layer **[verified, from
  the .d3d-messages.tsv]**.

## 2. What the console does with the game's barriers, and what the game sends
- **Kit header** `d3d12_xs.h` **[verified]**:
  - Barrier is `Barrier(ID3D12GraphicsCommandList7*, UINT32 NumBarrierGroups, const D3D12_BARRIER_GROUP*)`
    (line 27956).
  - `ResourceBarrierX(list, NumBarriers, const D3D12_RESOURCE_BARRIER*, SHARED_FLAGS, SUMMARY_ACTIONS*)`
    (line 27724).
  - The layout enum (line 25663 on) has UNDEFINED = 0xffffffff, then 30 VIDEO_QUEUE_COMMON,
    31 PRESENT, 32 DIRECT_QUEUE_GENERIC_READ_COMPUTE_QUEUE_ACCESSIBLE (X-637).
- **Console driver `xgs12_10.dll`** (8092, read-only):
  - `D3d12GraphicsCommandList7_Barrier` 0x1800a5810 writes a marker packet, then calls
    `EnhancedBarriers::ProcessBarriers<CGraphicsCommandListDirect>` 0x1800a85c0, then writes another
    marker packet **[verified]**.
  - `D3d12GraphicsCommandList6_ResourceBarrierX` 0x1800387f0 calls `ConvertAndCallEnhancedBarrier<...,0,
    D3d12GraphicsCommandList7_Barrier>` 0x1800a5b30. That function turns each legacy entry into an
    enhanced one (`ConvertTransitionBarrier` / `ConvertAliasingBarrier` / `ConvertUavBarrier`) and calls
    Barrier, and it zeroes the summary actions **[verified]**. So the console has one barrier path.
  - The compute form is 0x1800a5920 (ProcessBarriers<CComputeCommandList> 0x1800a74e0); the copy list's
    ResourceBarrierX is 0x180041210 **[verified, names and addresses; bodies not read]**.
  - ProcessBarriers takes each texture barrier's own LayoutBefore and LayoutAfter into `GetLayoutReqs`
    (0x1800ac1d0: resource, range, before, after, flags). That decides the work: decompression,
    metadata init, the compression restores (callees named `DecompressResource`,
    `Restore*CompressionOnBarrierTransition`, `GetPhase1MetadataInitSyncAndAccessFlags`). Where the
    barrier gives access 0, ProcessBarriers substitutes `GetCompatibleAccessBits` for the layout
    **[verified, decompiled lines 255-285]**.
  - Nothing there keeps or compares a layout per resource **[inferred: no such state among the callees
    or the lines read]**. So on the console a before-layout that is not where the texture is costs at
    most the wrong decompression, while the PC refuses the submission. Likewise the console has no
    rule tying SYNC_NONE to the ExecuteCommandLists scope: sync goes through
    `ConvertD3d12BarrierSyncToD3d12XboxBarrierSync` to the console's own flags **[inferred from the
    names]**.
- **What the game sends (exe; ledger)**:
  - Slot 146 groups (X-444, X-445) are built from game states, each mapped to layout, access and sync
    (X-454, X-455) **[verified, ledger]**.
  - State 0x1c gives UNDEFINED / NO_ACCESS / sync NONE with the DISCARD flag: the discard, the
    before-side 1417 shape.
  - State 0x16 gives layout 31 = PRESENT, NO_ACCESS, sync NONE: the hand-over to present (X-637); gfx
    sends COMMON.
  - State 0x13 gives layout 19 = DIRECT_QUEUE_GENERIC_READ: the layout lanes1's 1334 found held.
  - The game's front ends name the before state from the game's own record (X-454:
    `(s, res, u16 stateBefore, u16 stateAfter, subrange)`). That record follows the game's recording
    order, not the PC's submission order **[inferred]**.
  - Seen in lanes1's barrier log: `[40, 0, 8, 80000000, 2, 1f, ...]` (target to 31, SyncAfter NONE) and
    `[0, 40, 80000000, 8, 1f, 2]` (the take-up) **[verified, log]**. The NO_ACCESS_KEPT lines in lanes1
    are before-side UNDEFINED, which is state 0x1c **[verified, log]**.

## 3. The layout model (layouts.rs) and the fixes for 1334 and 1417
**1417 (commit 9d315c0)**
- In `list_enhanced_barriers` (slot 146), a texture side in the undefined layout keeps NO_ACCESS and
  is sent with SYNC_ALL. Before this, it kept NONE.
- The PC accepts that (probes 36-38), and it no longer bars accesses in the same ExecuteCommandLists.
- New counters `UNDEFINED_SYNCED[before, after]`, one per side, so the next run shows which side the
  game sends. `NO_ACCESS_KEPT` now counts only sides whose layout has no access of its own.
- **Test** (`world`, slot 146 and the game queue): a target parked into undefined, then discarded out
  of it, in one submission.
  - Red (the arm off): `1 errors ["1417: ID3D12CommandList::Barrier: ... subresource [0] has been
    accessed before, a barrier that specifies D3D12_BARRIER_SYNC_NONE as SyncBefore is invalid."]`.
  - Green: `0 errors []`, with one hit on each side counter **[verified]**. Since 41854b7 the discard
    carries the DISCARD flag, as the game's state 0x1c sends it; SYNC_ALL is accepted with it.
- **The runs' 1417 text** **[verified, logs]**:
  - lanes1 and lanes2 each have 1417 on one texture, on subresources 0 and 1.
  - The text form is "cannot be accessed after a previous barrier specifies D3D12_BARRIER_SYNC_NONE
    as SyncAfter in the same ExecuteCommandLists scope", reported at ExecuteCommandLists, so across
    lists.
  - Before this round the only texture sides that kept SyncAfter NONE were `NO_ACCESS_KEPT` ones
    (1377 in lanes1, 38 in lanes2). gfx's other own barriers never use SYNC_NONE (grep of gfx and
    stream). So the after side was the undefined park, game state 0x1c as an after state
    **[inferred]**.
  - Only the first 8 kept sides were logged, all before-side. The new split counters will show the
    split in the next run.

**1334 (commit b2d3f87), `layouts.rs`**
- Per PC list, per texture subresource, the model records the layout the list's first barrier
  expects and the one its last barrier leaves. `note` takes them from slot 146 after every gfx
  rewrite (31, twins, flagless layouts, sync).
- Inside a list, a barrier is sent from the layout the list itself left. Where the range covers
  subresources in different layouts, it is sent once per subresource (the probe-21 case).
- At submit, `sched::run` calls `layouts::fixup` before each PC list, in submission order across
  every queue:
  - it compares the list's expectations with the submitted layouts;
  - where they differ, it puts a closed fix-up list of the queue's type before the list (SYNC_ALL,
    each side with its layout's access);
  - then the list's last layouts become the submitted ones.
- The first 16 fix-ups are logged ("gfx layouts: fix-up before PC list ... from layout X to Y"), so a
  run can tell a right fix-up from a wrong one (41854b7).
- Fix-up lists come from a pool of their own, named "layout fix-up list N type T". They are reused
  only after the queue fence value of the submission they ran in.
- Any layout the list type cannot name (the measured table above) is not moved. It is counted in
  `CANNOT` and logged with the list, the texture, the subresource and both layouts. That case needs
  the move on another queue, which is not built.
- Records are cleared where a PC list starts recording: `sched::recording` (pooled and new lists) and
  the game's reset (`list_reset`). Textures made by slots 27, 127 and 133 register their creation
  layout (`layouts::made`), so a new texture at a reused address starts fresh.
- The record-time store of the last whole-texture layout is gone. `texture_layout` reads the
  submitted layout of subresource 0, falling back to the creation layout. That is what the present,
  the read-backs and the self-copy log read.
- The contract check (`engine/contract.rs` `layout_ok`) reads the layout at the draw's place: the
  list's own last barrier on the texture, else the submitted layout. `Ctx.list` is the game list
  (engine.rs `ListState.list`, set at lib.rs `st.list = list as usize`), so `real_of` gives its
  current PC list **[verified]**.
- `texture_layout` and `layouts::at` read subresource 0 only.
- **Test** (`world`, slot 146 and the game queue):
  1. The game's first barrier names SHADER_RESOURCE where the earlier submission left the texture in
     RENDER_TARGET (lanes1's shape).
  2. Mip 0 is moved alone, then a whole-texture barrier names one before-layout for both mips.

  Red (model off):
  `2 errors ["1334: ID3D12CommandList::Barrier: Barrier layout(D3D12_BARRIER_LAYOUT_COMMON) ...
  subresource = [0], does not match expected layout (D3D12_BARRIER_LAYOUT_COPY_DEST) ...",
  "1334: ID3D12CommandQueue1::ExecuteCommandLists: Barrier layout(D3D12_BARRIER_LAYOUT_SHADER_RESOURCE)
  ... does not match expected layout (D3D12_BARRIER_LAYOUT_RE..."]`.
  Green: `0 errors []`: one barrier split, one subresource fixed by one fix-up list **[verified]**.
  The list is reset and reused across submissions 5 and 6. A record not cleared at the reset would
  have added fixes, and the exact count of 1 would fail **[verified by construction]**.

## 4. Error 1047: buffers on two queues (commit e6b0286)
- **What D3D expects.**
  - Spec, "Simultaneous Access - But Only Across Queues": buffers may be written on one queue while
    other queues read them.
  - The legacy validation the debug layer runs bars starting an access on one queue while another
    queue still has an access to the same buffer in flight. It counts a transition barrier as an
    access of its own. The text in lanes1: "still referenced by read|transition_barrier GPU operations
    in-flight on another Command Queue ... not safe to start read|transition_barrier GPU operations
    now on this Command Queue" **[verified, log]**.
- **Ours.** At every close, `states::close` returned every buffer a list had used to COMMON with a
  legacy transition. A compute list that only read a buffer therefore ended with a transition on it,
  while the direct queue read or wrote it. That transition is lanes1's queue 4 "read|transition_barrier"
  **[inferred, matches the message's operation set]**.
- **Fix.**
  - A buffer the list only read (promoted, never moved by a barrier nor written) gets no transition
    at close. It stays in its read state until the submission ends, where it decays (measured in
    task 1).
  - A later list in the same batch that only reads it adds to that state.
  - A list that needs it in COMMON (a write, or a barrier from the model's state) starts a new
    ExecuteCommandLists. `states::joins` is called by `sched::run`; one queue's submissions run in
    order, so nothing waits. Probe 34 measured that a read submission followed by a write submission
    is clean.
- **Test** (`states_on_homes` case 4, the game queue):
  - Two lists that read the home: no return, both buffers left in the read state, one batch.
  - A reading list, then a writing one: a new ExecuteCommandLists, 0 errors.
  - An indirect-argument read (ExecuteIndirect) in one list and a copy read in the next, in one
    batch: no cut, 0 errors. Reads of different kinds add up across the lists of one submission
    (41854b7) **[verified]**.
  - Red (cut off): `1 errors ["527: ... Before state (0x400: D3D12_RESOURCE_STATE_COPY_DEST) ... does
    not match"]` **[verified]**.
- **Not provable on WARP.** 1047 never fired on WARP in any form (probes 0-5: the compute queue held at
  a gate with its list in flight, the direct queue reading, writing or transitioning the same buffer).
  **Needs a run.** Read `d3d-messages.tsv` rows with id 1047, and the counters
  `gfx states: buffers a list only read, left in their read state` and `... submissions split before a
  list that needs COMMON`. lanes1's three message shapes, sorted:
  1. queue 4 (compute) "read|transition" in flight, queue 0 starts "read|transition": removed by
     construction when both lists only read **[inferred]**.
  2. queue 4 "read|transition" in flight, queue 0 starts "write|transition": the compute side's
     transition is gone. The direct queue's write while compute reads is the game's own, and the layer
     may still report it **[inferred]**.
  3. queue 0 "read|write|transition" in flight, queue 1 starts "read|transition": the compute side's
     transition is gone. The direct queue writes and returns the buffer, so this can stay: the game
     writes a home while another queue reads it **[inferred]**.

## lib.rs changes, by function
- `list_enhanced_barriers`:
  - the undefined-side arm (`UNDEFINED_SYNCED`);
  - the record-time `layout.store` removed;
  - each texture entry sent through `layouts::note` (rewritten before and access, or split).
- `texture_layout`: reads `layouts::submitted` first.
- The creation sites for slots 27, 127 and 133 (`layout.store` beside them): `layouts::made`.
- `list_reset`: `layouts::begin(real_of(this))` before the PC Reset.
- New statics: `UNDEFINED_SYNCED`. Module line: `mod layouts;`.

## What to read in the next run
- **1334:** rows with id 1334 in `.d3d-messages.tsv`. Counters:
  - `gfx layouts: texture subresources moved by a fix-up list`
  - `... fix-up lists put before a list`
  - `... that its queue's type cannot name` (with its log lines)
  - `... sent one per subresource`
  - `... sent from the layout their list left the texture in`

  The log lines "gfx layouts: fix-up before PC list".
- **1417:** rows with id 1417. Counters `gfx: texture barrier before-sides in the undefined layout` and
  `... after-sides ...`, and `NO_ACCESS_KEPT` (should be 0).
- **1047:** as in section 4.

## Not done or not proven
- gfx's and stream's own texture barriers do not feed the model. Each was checked for whether it
  restores what it found **[verified, lines read]**:
  - present.rs: `src_barrier` from the layout to COPY_SOURCE (239), and back (266). The back
    buffer's and the surface's legacy transitions (240/267, 319/321, 433-437) end where they start.
  - stream readback.rs: from to COPY_DEST to from (201/209), and from to COPY_SOURCE to from
    (285/293).
  - twin.rs: the twin texture UA to COPY to UA (294/296, 310/312). On the depth texture, COPY to
    COPY (303).
  - textures.rs:461 is inside a test with its own device, not runtime.

  So none of them changes a layout the model holds. They read their before from `texture_layout`,
  which is the submitted layout: right for the present and for read-backs at their submit
  **[inferred]**.
- The game's slot-26 (legacy) transitions on textures are sent as given and do not feed the model. If
  a texture moved there is later named by an enhanced barrier, that is error 1350's class. The
  probes show it is refused; lanes1 and lanes2 have no 1350, so the game does not do it or not yet
  **[inferred]**.
- Legacy barriers on textures (slot 26 on a texture, present.rs's legacy transitions) are error 1350's
  class when an enhanced barrier follows on a texture not in COMMON (probes 11-15). Not changed this
  round.
- A layout a compute or copy list expects, held in a layout its type cannot name (target, depth,
  DIRECT_QUEUE_*), is counted and logged, not fixed. It would need the move on a direct queue
  ordered before the list.
- The contract check is exact for textures the list barriered. For others it reads the submitted
  layout at record time, which is inexact when lists are recorded out of order.
- The direct list's layout set is from the spec, not measured.
- Cross-queue submission order: the model follows the PC submission (processor) order. If the game
  submits a queue's lists before those of another queue they wait on, the debug layer's order and the
  card's may differ **[inferred]**.
- The probe source (cases 0-131) is at `scratch\port\lanes\s-r3-probes.rs.txt`. It is test code
  only, run with `PROBE=<n>` from a `#[cfg(test)] mod probe;` line.
