# Lane I2 hand-back: per-pass card time and the indirect-argument census (2026-11-28)

Worktree `native-lanes\a-host`, branch `lane2/i2-card`, tip 4ae49ad, with `orch` 78db6e8 (lane I1 applied) merged in
cleanly (no conflict; my work started on 708f2c7).

| commit | what |
|---|---|
| 2997f3d | gfx (diag): per-pass card time (`VICTORY_PASS_TIMES=1`) and the indirect-argument census (`VICTORY_INDIRECT_LOG=1`) |
| 9373d33 | gfx (diag): both switches false at compile time in release builds (every hook gone there) |
| a21c8f8 | gfx (diag): the stall report shows an unfinished submission's census samples as the card left them; custom heaps by CPU page property; try-locks at the run's end |
| 91d593f | gfx (diag): the census module's notes on the console's driver go to the hand-back, not the tree |
| d63c0d6, 4ae49ad | merges of `orch` (AGENTS.md; lane I1) |

Diff against `orch`: 2 new modules (`passes.rs` 555 lines, `argcensus.rs` 540), `lib.rs` +13, `indirect.rs` +3/-1,
`tests.rs` 1 word. No new dependency, no `cargo fmt`, no game run, no card test.

## Test result lines (verified)
Baseline before any edit: `test result: ok. 36 passed; 0 failed; 7 ignored; ...`.
After 91d593f alone (on 708f2c7 + AGENTS.md): `ok. 38 passed` three times. After merging `orch` 78db6e8 (I1's four
tests added), tip 4ae49ad, `cargo test --profile diag -p gfx --offline -j 6`, three times:
```
test result: ok. 42 passed; 0 failed; 7 ignored; 0 measured; 0 filtered out; finished in 0.99s
test result: ok. 42 passed; 0 failed; 7 ignored; 0 measured; 0 filtered out; finished in 1.02s
test result: ok. 42 passed; 0 failed; 7 ignored; 0 measured; 0 filtered out; finished in 1.01s
```
(each followed by the doc-test line `test result: ok. 0 passed; ...`). `cargo build --profile diag -p app --offline`:
Finished. No warning from the new files.

The two new tests (WARP, debug layer on: verified by a printed `debug_layer_on() = true` in a trial run):
- `passes::tests::three_pipelines_give_three_intervals_and_off_no_record_on_warp`: on a direct and on a compute list, three compute
  pipelines (numbers 101, 102, 103) with 1, 2 and 3 dispatches (the last three marked indirect): 4 timestamps,
  3 intervals with exactly those pipelines and counts, read after the fence; the submission leaves the pending
  list and the per-pipeline totals hold all three. Switch off: `opened`/`call`/`closing` on a second list make
  no record, so no query of ours is written into it. No new Direct3D error.
- `argcensus::tests::arguments_a_compute_shader_writes_are_read_back_on_warp`: through gfx's own
  `indirect::execute` (called through a pointer from one `#[inline(never)]` wrapper, as the game calls it from
  its ten wrappers), `list_close` and `submit`, twice: on a direct list with a Dispatch signature and on a
  compute list and queue with the console's 0x69 signature (X-450). Forms: (1) dispatch arguments `[2,1,1]` a
  compute shader writes into an untracked default-heap buffer, (2) `[3,1,1]` copied by CopyBufferRegion into a
  buffer tracked as COPY_DEST (moved for the call by indirect.rs), (3) `[1,2,1]` in an upload heap, called 9
  times, (4) `[1,1,2]` in a custom heap with write-combine pages (what slot 26 gives the game for an upload heap
  on a discrete card; WARP's custom pages are all write-back, so the test names the properties), (5) `[4,1,1]`
  in a custom heap with write-back pages (the read-back form), created common. Rows, one key each: (1 call,
  1 sampled, read `[2,1,1]`), (1, 1, `[3,1,1]`), (9 calls, 8 sampled, 8 read, `[1,2,1]`), (1, 1, `[1,1,2]`),
  (1, 1, `[4,1,1]`); the counter shader counts 2+3+18+2+4 = 29 groups on each list (every dispatch ran on its
  arguments). The stall path: the same list also handed to a never-signalled fence: `passes::stall` reports all
  12 samples, the 11 card copies reading zero (the card has not run them; fresh pages) and the processor's
  `[4,1,1]`, and consumes nothing (the real read after it still gets every value). `huge()` checked on both
  sides of each limit; no new Direct3D error.
- **The zero is proven** (verified): with the census's explicit COMMON → COPY_SOURCE → COMMON pair removed for
  the untracked case, the same test fails with `d3d12 ERROR 527: ... Before state (0x200 INDIRECT_ARGUMENT) ...
  does not match ... (0xA00: INDIRECT_ARGUMENT|COPY_SOURCE) (promoted from COMMON state)`. Restored after.

## What it does (verified by the tests unless marked)

### Task A: `VICTORY_PASS_TIMES=1` (passes.rs)
- A record per recording of a PC list, kept in passes.rs by the PC list pointer (`real_of(list)`), not by the
  game list and not in `Pre`: a held submission's stand-ins share the PC list, and a list reset while held takes
  a spare PC list, so neither moves a record, and lane W's stand-in code is untouched.
- Timestamps: at the list's creation (slot 73) and at each successful reset, at the first draw or dispatch whose
  game pipeline number differs from the last stamped one (the start stamp opens the first pipeline's interval, so
  N pipelines give N intervals), and at the close. Pages of 512 timestamps, pooled and grown on demand (counter
  "pass-time query pages made"); a record whose page cannot be made goes untimed (counted), never a stop.
- Resolved at the list's close, before the PC `Close` (a closed list takes no commands, so the brief's "resolve
  at submit" is "at close"; the existing slot-72 pages do the same).
- Copy lists: no record (no pipelines to time). The copy-queue timestamp support check is therefore not needed;
  no query is ever written on a copy list.
- At each submit: the submission takes its lists' closed records with the queue's timestamp frequency; every
  pending submission whose fence value has passed (any queue) is read first. Read submissions: per-pipeline
  totals for `<run>.passes.tsv` (columns pipeline, programs, total_ms, calls, longest_ms, intervals); if the span
  from the first list's start to the last list's end is over 100 ms, one header line
  `gfx: pass time: a submission of <ms> ms on the card: queue <name>, signal <v>, <n> lists, <k> passes; its longest:`
  and its eight longest `gfx: pass time: list <name> pipeline <n> [<programs>] <ms> ms, <d> draws, <x> dispatches, <i> indirect`.
  Mesh dispatches count as draws; indirect calls count in draws or dispatches and also in "indirect".
  `pipeline (no draw)`: a list's start-to-end with no draw or dispatch (barriers, copies only).
- Stall report (try-locks only): for each queue, each submission the card has not finished:
  `STALL gfx:   not finished by the card: signal <v>: list <name> ran pipelines <n> (<d> draws, <x> dispatches, <i> indirect), ...`
  in order (pipeline numbers; `<run>.pipeline-uses.tsv` names their stages; `(not timed)` with the pass switch
  off), then each census sample of that list as the card left it (below). The line is printed by the census
  test's stall step; its pass list in a real stall is inferred (the same marks the intervals test checks).
  `host::log!` has no line cap (verified: `write_log` formats the whole line), so a world list's line can be long.

### Task B: `VICTORY_INDIRECT_LOG=1` (argcensus.rs)
- Key per ExecuteIndirect the card runs (after indirect.rs's skips): (frame 1 = the game's return address, frame
  2 = that wrapper's caller, signature kind, buffer state). The two frames are taken by
  `RtlCaptureStackBackTrace(1, 2)` in `before`, which is `#[inline(always)]` into `indirect::execute`, so frame 1
  is inside one of the ten wrappers of X-448 and frame 2 tells the 160 sites apart. Logged as `+0x…` from
  `host::exe_base()`. Frame 2 needs the exe's unwind data: host registers the exe's exception directory with
  `RtlAddFunctionTable` at load (verified: host `pe.rs` `register_unwind`), so it is the wrapper's real caller
  (inferred until a run shows it; `?` if a frame is missing).
- Buffer state: `tracked <s>` (gfx's legacy state, holding indirect arguments or common), `moved from <s>` (indirect.rs
  moves it for the call), `untracked common` (default or GPU-upload heap or reserved), `upload heap`,
  `read-back heap`, `custom heap (CPU pages <n>)`.
- Samples: the first 8 calls of each key, and 8 more from the door. The door is the first present in which the
  card-run draws plus mesh dispatches (direct and indirect) pass 1,000, counted per `present::PRESENTS`; one line
  `gfx: indirect args: the door: present <p> passed 1,000 draws ...` when it fires (inferred: not tested).
- The copy: on the same list right before the PC ExecuteIndirect, CopyBufferRegion of 16/20/12 bytes into a 4 KiB
  read-back page of the list's record (32-byte slots, pooled). The buffer goes to COPY_SOURCE and back exactly:
  no barrier when its state already includes COPY_SOURCE (upload heap, GENERIC_READ); an explicit pair from and
  to its state otherwise (INDIRECT_ARGUMENT when moved, the tracked state, COMMON for untracked common, the last
  so the call promotes afresh and indirect.rs's INDIRECT_ARGUMENT → COMMON still matches).
- Custom heaps: the game's buffers made with slot 26's custom heap properties stay CUSTOM on the PC (verified:
  `dev_create_committed` passes the game's properties to CreateCommittedResource as they are, and tracks a
  legacy state only for DEFAULT-heap buffers). By CPU page property: write-back pages (the read-back form) are
  read by the processor, at submit (the processor's writes are done by then) and again when the submission is
  done, both shown when they differ; any other (write-combine: the upload form, generic read; not available:
  GPU-only, common and promoted) is copied by the card with no barrier. Read-back heaps: read by the processor
  the same way.
- Census pages are made fresh (zeroed), never pooled: a slot the card has not reached reads zero.
- A submission the card never finishes is never "done": the stall report logs its samples as they stand,
  `STALL gfx:   indirect args: site ... : [<words>] (its submission not finished: as the card left it)`. The
  copy sits right before its ExecuteIndirect, so the call the card is stuck in has had its arguments copied.
- Logged when the submission is done:
  `gfx: indirect args: site +0x… (from +0x…) kind <K> state <S>: [<words>]` plus ` HUGE`, ` (after the door)`.
  HUGE: Draw/DrawIndexed count word over 2^24; Dispatch, 0x69 and Mesh any group count over 65,535 or the
  product over 2^22. A recording run twice is logged once. **"0 HUGE" means none among the at most 16 samples
  of a key, not none among all its calls.**
- `<run>.indirect.tsv` at the run's end: site, from, kind, state, calls, sampled, read, huge, largest_words.

### Cost
Off: one `OnceLock` read when a list opens and one relaxed atomic load per draw/close/submit; release builds:
`cfg!(debug_assertions)` makes both switches and the "any record" check false at compile time (9373d33).

## What changed in lib.rs, by function (verified: `git diff orch -- crates/gfx/src/lib.rs`)
- module list: `mod passes; mod argcensus;`
- `dev_create_command_list` (slot 73): `passes::opened(*out)` after `set_heaps(*out)`.
- `list_reset`: `passes::opened(this)` inside `if hr.is_ok()` after `set_heaps(this)` (after the spare swap and the PC reset).
- `list_close`: `passes::closing(this)` before `resolve_stamps(this)` and the PC `Close`.
- `list_draw`, `list_draw_indexed`, `list_dispatch`, `list_dispatch_mesh`: `passes::call(this, uses::Use::…, false)`
  right after the `first_draws` return (after every skip). `list_dispatch_x` reaches it through `list_dispatch`.
- `submit`: one call, `passes::submitted(real_of(this), fence, q.signalled.load(Relaxed) + 1, game)`, right before
  `if EXECUTED.fetch_add(1, Relaxed) < upto {` (before the PC ExecuteCommandLists, so a list run again by this
  submission cannot write over its last results before they are read).
- `queues_report`: `let _ = passes::stall(prefix, p.fence.get())` after the existing "not finished by the card" loop.

indirect.rs: `Shape` derives `Hash`; in `execute`, `crate::passes::call(this, …, true)` after the `first_draws`
return, and `crate::argcensus::before(this, shape, args, a, a_off, moved)` right before the PC ExecuteIndirect.
tests.rs: `DEBUG_COUNT` made `pub(crate)` (the new tests hold it).

**For lane W (submission rework):** the submit path holds exactly one hook. Its contract: called once per real
ExecuteCommandLists, before it, with the real queue, the queue's own fence and the value that fence is signalled
to after these lists, and the game list objects (stand-ins are fine: the record is found by the PC list). Where
W's code makes that execute, that one line moves with it.

## Validation of the call instrumented (ExecuteIndirect, list slot 61; no answer to the game is changed)
1. **Kit header** (verified): `d3d12_xs.h` line 18910 (function table) and 20218 (inline wrapper):
   `ExecuteIndirect(list, ID3D12CommandSignature*, UINT MaxCommandCount, ID3D12Resource* args, UINT64 offset,
   ID3D12Resource* count (opt), UINT64 count offset)`. Lines 17220–17226: argument type 0x69 = 105 =
   `D3D12XBOX_INDIRECT_ARGUMENT_TYPE_DISPATCH_L2` = `DISPATCH_SINGLE`. `DispatchX(list, x, y, z,
   D3D12XBOX_DISPATCH_FLAGS)` line 19035; the DispatchSingle/DispatchL2 argument descriptions carry dispatch flags
   (lines 17278, 17283).
2. **The console driver** (verified, xgs12_10.dll on 8092):
   - `D3d12GraphicsCommandList_ExecuteIndirect` 0x180042b30: MaxCommandCount == 1, no count buffer, signature
     +0x14 nonzero and list flag +0x6ac bit 30 clear: a short packet {signature's header dword +0x14, the
     arguments' GPU address}; otherwise the long form with the count written into the packet. **No check or
     clamp of any count, on the processor or in the packet: the card reads the record as it stands.**
   - `D3d12XboxComputeCommandList_ExecuteIndirect` 0x180020cb0 (the 0x69 calls, compute list, X-450): PM4
     type-3 opcode 0x16 (DISPATCH_INDIRECT) with the arguments' address and a dispatch initiator (+flags at
     signature +0x10 when signature +0x6d bit 0); **MaxCommandCount and the count buffer are not used at all**;
     a misaligned address (& 3) breaks into a debugger only. No count check.
   - `ExecuteIndirectBuffer` 0x1800361f0: INDIRECT_BUFFER packets (command-buffer chaining), not argument records.
   - So on the console a group count past 65,535 is legal hardware input; on the PC it is past the API's limit
     (undefined). That is what HUGE marks.
3. **Every argument form the game passes** (ledger, verified there): X-446 (MaxCommandCount 1, NULL count
   buffer, ten wrappers), X-447 (object and arena forms of the buffer and offset), X-448 (wrapper addresses and
   site counts), X-449/X-450 (0x69 on the compute list only), X-451 (records stepped by the callers), X-452
   (arena records in the UAV buffer, GPU-written: inferred there), X-453 (calls per present: needs a run).
   The census forms tested, on a direct and a compute list: an untracked GPU-written buffer, a tracked buffer
   moved from COPY_DEST, an upload heap, a write-combine and a write-back custom heap. Not tested: a read-back
   heap (inferred: the PC keeps a read-back heap's buffer a copy destination for life, so as an argument buffer it
   is a Direct3D error; its read is the same as the
   write-back custom heap's), and the Draw/DrawIndexed/Mesh kinds through the copy (the same code, only the byte
   count differs).
4. **Tests of ours**: the two above, on WARP with the debug layer.

## Not done or not proven
- Not run on the game (lanes never run it). The slow submission's own pass lines appear only if the card
  finishes it; if it never does (as in gate6u2), the stall report's lines are the result of both instruments. The run the orchestrator planned: the usual command plus
  `VICTORY_PASS_TIMES=1 VICTORY_INDIRECT_LOG=1`; read `gfx: pass time:` lines of the slow submission,
  `STALL gfx:   not finished by the card: ... ran pipelines`, `gfx: indirect args: ... HUGE`, the door line, and
  `<run>.passes.tsv`, `<run>.indirect.tsv` (both need `VICTORY_RUN` set, as `<run>.pipeline-uses.tsv` does).
- The door line is not exercised by a test (inferred from the code).
- `from` is taken through the game's registered unwind data; a run is the proof.
- The run's-end writer (`host::on_write`) takes try-locks only; a report from it skips the totals or names if
  their lock is held.
- Untracked common buffers are assumed common at the call, the same assumption indirect.rs's return to common
  makes (its `ponytail:` note); a buffer already promoted to another read state earlier in the same list would
  make the census's explicit COMMON → COPY_SOURCE an ERROR 527 (inferred; such a 527 would name the census).
- A 0x69 signature made with dispatch flag 0x20 (USE_THREAD_DIMENSIONS, X-699) holds thread counts, not group
  counts; HUGE on such a key may be a false alarm (slot 41 logs each 0x69 signature's flags).
- Draw HUGE checks the vertex/index count word only, not the instance count.
- Calls skipped by indirect.rs (cold pipeline, lacking programs, `VICTORY_DRAWS_FROM`) are not counted: the census
  is of what the card runs.
- A recording run again without a reset shares its pages with its first run; the first run is read before the
  second executes only when the PC's wait for the last run (`RUN_AGAIN_WAITS`, at most 2 s) finished.
- With `VICTORY_SUBMITS_UPTO`, records of lists left out read zeros (their intervals show 0 ms).
