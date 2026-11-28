# Lane W hand-back: the console's waits and end-of-pipe writes as PC fences (2026-11-28)

Branch `lane2/w-waits` in `native-lanes\e-stream`. It started at `orch` 708f2c7 and has `orch` 447fbe9 (lanes I1 and S
applied) merged in. The merge conflicts:
- `engine.rs` (I1): both sides added a `ListState` method; both are kept.
- `lib.rs` `list_reset` (S): S's `states::reset` is kept, followed by `sched::reset`. The old stand-in and wait block
  that S's side still carried is gone.

| Commit | What |
|---|---|
| 72e6c1e | gfx: the console's waits on memory and bottom-of-pipe values as PC fences, no time limits (sched.rs) |
| 90578d7 | gfx: sched review fixes. Bytes that already pass let a wait through; cell waits are pruned at each wait; the same root signature set again keeps its place; root arguments are not kept in engine runs |
| 50183e8 | Merge orch (lane I1 applied) into lane2/w-waits |
| 6064451 | Merge orch (lane S applied). Also, a cut returns the list's buffers to COMMON as a close does (`states::close` in `sched::cut`) |

## Test result lines (judged by the result line only), at 6064451 (after the merge of orch 447fbe9)
gfx (`cargo test --profile diag -p gfx --offline -j 6`), three runs:
```
test result: ok. 41 passed; 0 failed; 7 ignored; 0 measured; 0 filtered out; finished in 0.98s
test result: ok. 41 passed; 0 failed; 7 ignored; 0 measured; 0 filtered out; finished in 1.00s
test result: ok. 41 passed; 0 failed; 7 ignored; 0 measured; 0 filtered out; finished in 0.99s
```
stream (`cargo test --profile diag -p stream --offline -j 6`), once:
```
test result: ok. 68 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 7.53s
```
After the I1 merge alone, gfx read `ok. 41 passed` three times and stream `ok. 68 passed` once.
- Before the merge, gfx read `ok. 37 passed` three times on both of my commits; 36 passed before my work.
- The new test is `tests::waits_and_writes_keep_the_consoles_order_on_warp`.
- `cargo build --profile diag -p app --offline` finished with no errors after the merge (verified).
- The host suite was not run: this change does not touch host.

## What it does (verified by the tests, on WARP with the debug layer and no debug errors)
- **One PC fence per cell.** A cell is an address that a slot 74 waits on or a slot 72 flags-0 call writes. Each
  fence is made at first sight with the cell's bytes as its value, because the console compares memory.
- **A game list is a run of PC lists, cut at each wait and each value write** (`sched::cut`).
  - At submit (`sched::run`), a wait becomes a queue `Wait` on the cell's fence before the part after it.
  - A write becomes a queue `Signal` right after the work before it.
  - The lists and parts ahead of a wait are already on the queue. Nothing waits on a processor thread.
- **The PC list after a cut gets the list's state again.** The game's state calls (list slots 20–24, 32–48, 50, 70,
  126, 127) are kept per list through thunks installed over the list table (`sched::keep_table`). At a cut they are
  replayed, in their order, through the original entries.
  - The cut also does three things: our heaps are set (`set_heaps`); the pipeline that was on the PC list becomes the
    new list's initial state; and the engine's draw-time root signature cache (`ListState::new_pc_list`), fade form
    and target-format check are reset.
- **Cells the processor writes (the frame gate) are signalled from the processor with their bytes**
  (`sched::cpu_cells`). This happens at the writer hook `gfx_gate_written` (export added; the site is yours, see
  below), and at every `queue_execute` and `queue_signal`.
- **Timestamps, values and copies out reach game memory before the game is told a fence passed.** Fence slot 8
  delivers before returning. Slot 9 sets the game's event only after delivery. The slot 12 cell thread delivers before
  it writes the cell. No signal is held.
- **A reset never waits.** If the list's PC list is still on the card, the reset records on another closed PC list
  (pooled when its last run ended, else a new one).
- **Deleted:**
  - the queue workers (`Worker`; `in_order` now runs at once and `queued_work` is false, so present.rs is unchanged);
  - the stand-ins and spare lists (`share_with_stand_in`, `stand_in_done`, `spare_list`, `SHELLS`, `SPARE_LISTS`,
    `DETACHED`);
  - `wait_gate` with "a submit's gate not open in 10 s (submitted without it)";
  - `wait_queue` with "the card not past their submission in 10 s (copied anyway)" and "(made anyway)";
  - the 2 s last-run limit.
- **The one processor wait left:** a PC list submitted again before its last run ended (Direct3D's rule; measured once
  a frame, one list, gate6q).
  - `sched::ran_before` waits with no limit.
  - After 1 s, and every 5 s after that, it logs the list and every pending cell wait with both ends.
  - The stall report (`add_report`) prints the same cell lines.

### The six owed tests, all in the one new test (verified)
| | Shape | Checked |
|---|---|---|
| (a) | compute list L waits on a cell written by the direct list D. L is reset (another allocator) while its run waits on the card, recorded again and submitted, then D is recorded and submitted | the reset took another PC list (`SWAPS`+1); no processor wait (`RAN_BEFORE` unchanged); both recordings' outputs correct |
| (b) | a closed compute list with a processor-written gate, executed twice without a reset | the second execute waits in `ran_before`; a helper thread opens the gate only after it sees that wait; the atomic count reads 2 |
| (c) | [L1 (work, value write), L2 (gate, work)] in one submission on the direct queue | L1's cell fence reaches 1 and its output is read back while the game fence is still 0; L2 runs after the gate opens |
| (d) | one list: work A, constants for B, wait, then dispatch with no binds after the wait | A's output is there while the gate is shut, B's is still 0, and the fence is not reached; after the gate opens, B's values are correct (constants, root UAV, pipeline and root signature replayed) |
| (e) | compute list waits for a value that a later direct submission writes | an earlier compute submission finishes and the gated one does not; both finish after the direct submission |
| (f) | the direct list also writes a flags-1 timestamp to plain memory | when the direct fence's slot-12 cell reads 3, the value cell holds 5 and the timestamp is non-zero |

The existing world test's gate (flags 1, at a list's start) now opens through `gate_written`, as the patch would. The
existing game-start test checks `STAMPS_DELIVERED` where it used to check `HELD_FOR_STAMPS`, and its slot-table check
allows our thunks over slots 28, 37 and 38.

## Per call: the four checks
Addresses are va (image base 0x140000000).

### List slot 74, Wait64BitValueX
1. **Kit:** `d3d12_xs.h` line 18992, `Wait64BitValueX(Address, D3D12_COMPARISON_FUNC, UINT64 ReferenceValue,
   D3D12XBOX_WAIT_FLAGS)`. The flags enum is at 17366: NONE 0, SELECT_ENGINE_PFP 1, SELECT_ENGINE_CE 2. Slot 74 = 0x250
   (`kit-slots.tsv` line 215). Verified.
2. **Driver (8092):**
   - `D3d12GraphicsCommandList_Wait64BitValueX` (0x18003a080) emits PM4 `0xc0079300` (WAIT_REG_MEM64) into the list's
     own stream. It carries the compare, mask all ones, and a poll interval = flags >> 16 (8 when 0). Flag bit 0 sets
     the engine select (0x110 instead of 0x10). Flag bit 1 adds a second wait `0xc0053c00` with 0x610 (the CE).
   - The compute form, `D3d12XboxComputeCommandList_Wait64BitValueX` (0x1800218a0), emits the same packet and ignores
     the flags.
   - So the wait stops only the queue that runs that list, at that point. Verified (decompiled).
3. **Exe:**
   - **0x142484b0c** in `FUN_142484ad0(ctx, addr, value)` passes (list ctx+0x48, addr, 7, value, flags 1), on
     ctx+0x12780 (the direct context). It has two callers:
     - `FUN_14031a6f0`: the frame gate, cell [0x1475e75d0] >= counter [0x146891a00], skipped when the cell is 0.
     - `FUN_140035d60` ← `FUN_144e39e60` ← `FUN_142491cf0` / `FUN_144e39d60`: cell obj+0x50 >= frame number
       [0x14a9437ac].
   - **0x14248ff7c** (return +0x248ff82) in `FUN_14248ff40` passes (list, addr, 7, value, **flags 0**).
     - It is reached from `FUN_14034f940` ← `FUN_145207f10(ctx+0x12300, obj+0x50)` (the compute context) ←
       `FUN_145207e20` (10 callers).
     - In `FUN_145207e20` the wait is recorded after the pass callback, so it sits in the middle of the compute list.
   - Counts in gate6w2's call file: 4,582 at the first site, 24 at the second.
   - Verified (decompiled on 8089). That the compute context's list runs on a compute queue is inferred from X-449.
4. **Tests:** flags 1 in (c), (d) and the world test; flags 0 in (a), (b) and (e). Compare 7 only (others are a named
   stop, as before). Flags bits 2–15 are a named stop. Flags 2 (CE) and a non-zero interval are not tested (no site
   passes them).

### List slot 72, Write64BitValueBottomOfPipeX, flags 0
1. **Kit:** line 18977, `(Destination, UINT64 Value, D3D12XBOX_FLUSH Flush, D3D12XBOX_WRITE_VALUE_BOP_FLAGS)`. BOP
   flags are at 17357: NONE 0, GPU_TIMESTAMP 1, SYSTEM_TIMESTAMP 2. `D3D12XBOX_FLUSH_BOP_TEXTURE_L2_WRITEBACK` =
   0x800. Verified.
2. **Driver:** `D3d12GraphicsCommandList_Write64BitValueBottomOfPipeX` (0x18003a4a0) emits RELEASE_MEM `0xc0064900`.
   The flush maps to sync flags, and the data select is 2 (the value), 3 (GPU timestamp) or 4 (system timestamp). The
   compute form (0x180021b80) is the same. Verified.
3. **Exe:**
   - Flags 0:
     - **0x1406c6672** (return +0x6c6678) in `FUN_1406c6630` writes (list, obj+0x50, frame number [0x14a9437ac], 0x800,
       0) on ctx+0x12780 (direct), after the barrier flush `thunk_FUN_144e34020`. It is reached from `FUN_145378bf0` ←
       `FUN_145378ae0` (18 callers) / `FUN_142491c90`.
     - **0x1407d2192** (return +0x7d2198) in `FUN_1407d2150` writes the same on ctx+0x12300 (compute), from
       `FUN_1453d5ea0` ← `FUN_1453d5db0` (11 callers).
     - These are 22 and 24 calls in gate6w2, all from present 4558 (the door).
   - Flags 1: 0x142482b31 (X-439).
   - So the pairs are async-compute fork and join across the two queues: a direct pass writes its cell and the compute
     queue waits on it, and the other way round. That is exactly the case a whole-list hold deadlocks.
   - Verified (decompiled). That each cell is waited by the matching other side is inferred from the shapes; the
     gate6w2 rows show address 0x2b0b196ff68 written by the direct site and waited by the compute site.
4. **Tests:** (a), (c), (e) and (f). On the PC the flush is the queue Signal (a fence makes the work before it visible
   to the queue that waits); inferred from Direct3D's fence rules.

### The cells behind the pass objects (obj+0x50): who makes and writes them (verified, decompiled on 8089)
- Pass sync objects are made by `FUN_1415ddf70` → `FUN_1415ddfa0`. That allocates 0x58 bytes with
  `FUN_144f97130`, sets +0x48/+0x49, and calls `FUN_1415de070`.
- `FUN_1415de070` takes a slot from a free list (head `[0x1475e7290]`, next links `[0x1475e7090]`; int3 past 0x7f, so
  at most 128 slots). It writes **0** into `[0x1475e6ef8] + slot × 8` and stores that address at obj+0x50.
- Example: the object at `[0x148769d30]` is made once at start (`FUN_140cbd110`) and used by `FUN_1406c6580`, which
  calls both the writer wrapper `FUN_145378ae0` and the waiter wrapper `FUN_145207e20`.
- So the cells are a fixed table of 128 u64 slots: their addresses are stable, and `CELLS` is bounded by 128 plus the
  frame gate.
- The processor's one write is the zero when a slot is taken.
  - A slot taken again keeps its fence at the last frame number written.
  - Every wait asks for the current frame number `[0x14a9437ac]`, which is higher, so no wait passes early.
  - It is inferred that the frame number only rises (X-442's counter is a different word).
- 15 callers make such objects. I read the one above, not all 15, so it is not proven that every object is made at
  start rather than each frame. If they are made each frame, slots are reused, but the table stays at 128.

### List slot 72, flags 1 (timestamps)
The form is unchanged (X-439). Delivery moved from "the signal held until the card is past" to delivery when the fence
is observed (slots 8, 9, 12). The only readers of the timestamp are on the processor (X-468, verified static).
Tests: (f) and the game-start test.

### List slot 71, Write32BitValueBottomOfPipeX
Kit line 18970 (slot 71 = 0x238). The game's breadcrumbs: exe 0x144ed46a3, X-438. No reader in the exe (X-438, X-440:
inferred). Unchanged: counted, not written.

### Slots 73, 90–92, 137, 138
These are `Wait32BitValueX`, `Write32/64BitValueTopOfPipeX`, `Write32BitValueBottomOfShaderX` and
`Write32/64BitValueBottomOfPipe2X`. None is in gate6w2's call file (one run). **Not checked statically:** each is
still the generated named stop.

### Fence slots 8, 9, 12 and queue slots 16, 35
Unchanged shapes (X-458, X-459, X-122, X-125). Slot 8 and slot 12's thread now deliver before the game sees a value.
Slot 9 is answered by our own event and a thread, then the game's event; the game does not call slot 9 (gate6w2), but
tests do. Queue 16 is never held. Queue 35 is shown above.

## The frame gate: how gfx learns of the processor's write (the site is yours to add; not added)
- `FUN_142678250` (the flush job) ends with `call 0x14044b6a0` at **0x14267829d**. That is a thunk to
  `FUN_14044b6b0`, which does `if (gate) *gate = counter`. Then the job returns 1 to the job system.
- Nothing of gfx's runs after the store, so the clean hook is a `call-hook` on that call: our export runs right after
  the game's store, with no game address in git.
- The line I propose, for `scratch\port\sites\gfx.patches.txt`. The 5 bytes `e8fe33ddfd` were read from the exe file;
  the hash is FNV-1a 64, the same as `host::pe::fnv`:
  ```
  gfx_gate_written 0x267829d 5 ced7ae669f42c656 call-hook  # X-442: the flush job's call that writes the frame gate (lane W)
  ```
- The export `gfx_gate_written` (dll "site") is on the branch, with signature `(ret, a, b, c, d)` as `hooks_after`
  calls it. Verified by reading bind.rs; never run with the site.
- **Without the site:** a frame gate that is shut at submit opens at the game's next `queue_execute` or `queue_signal`
  on any queue. That is event-driven, not polling, and has no limit. If the game makes no such call while the card
  waits, the frame stands until it does; the stall report names the cell.
  - gate6w2: 4,606 frame-gate waits, 23 of them shut at submit.
  - **Add the site before the next run** (inferred risk: a stall at the gate without it).

## Places left for the other lanes (named in code)
- **Lane S (states before ExecuteCommandLists):** `sched::execute(q, queue, lists)`. Every real ExecuteCommandLists of
  a game submission passes there: one call per run of PC lists between two waits or writes, so there can be several
  per game submission. For once per game submission, use `lib.rs` `submit` just before `sched::run`; `parts` holds
  every PC list in order.
- **Lane I2 (card instruments):**
  - At submit: the same two places.
  - At done: in `submit`, after the queue's own `Signal(value)`, beside `frames::submitted(fence, value)` /
    `sched::ran(&parts, fence, value)`.
  - Note: lane A's bracket (`stamps.rs`) puts its begin list in the first batch and its end list in the last, so time
    the card spends waiting at a gate counts as card time in its per-submission timing.

## What changed in lib.rs, by function or item
| Item | Change |
|---|---|
| `mod sched;` | added |
| `EXPORTS` | `gfx_gate_written` added |
| `Pre` | removed `worker`, `queued`, `stand_ins`, `last_run`, `memory_waits`; added `sched: Mutex<sched::ListSched>` |
| `build` | `sched::keep_table(&mut t)` for lists, before `host::listen_table` |
| `dev_create_list_console` | `sched::reset(*out, alloc)` |
| `list_wait_memory` | rewritten: flags checked and logged per form, then `sched::wait` |
| worker and gate items | `Worker`, `worker`, `SUBMITTED`, `RESETS_WAITED`, `QUEUED_WORK`, `MEMORY_WAITS_BLOCKED`, `wait_gate` deleted; `queued_work` returns false; `in_order` runs `f` at once |
| `list_timestamp_to` | the flags-0 branch calls `sched::write`; doc updated |
| delivery | `deliver_stamps` also takes the queue's completed copies out and returns them; `copy_out` makes them; `deliver_all` and `drain` make them outside the queue-list lock; `HELD_FOR_STAMPS`, `wait_queue`, `has_cpu_stamps`, `copy_outs_then` deleted |
| `queue_execute`, `submit` | rewritten. Stand-in items deleted (`SHELLS`, `SPARE_LISTS`, `DETACHED`, `SHARED`, `DETACHED_AT_RESET`, `share_with_stand_in`, `stand_in_done`, `spare_list`, `BEFORE_GATE`, `RUN_AGAIN_WAITS`) |
| `queue_signal` | no hold; `cpu_cells` first |
| `fence_completed`, `fence_set_event`, `fence_value_cell` thread | deliver before the game sees the value |
| `list_reset` | the stand-in block and both reset waits replaced by `sched::reset`; the `memory_waits` clear removed |

Outside lib.rs: `engine.rs` `ListState::new_pc_list` (3 lines), plus the tests.

## Not done or not proven
0. **Ordering and coverage:**
   - Tests (a)–(c) were written after the stand-ins were replaced, so they never ran against the old code. The brief
     asked for them first.
   - The ledger needs two corrections:
     - X-439 names only the flags-1 site of slot 72; the two flags-0 sites above should be added.
     - X-440's "no game code waits on either" is wrong for flags 0: the compute and direct slot-74 sites wait on those
       cells.
   - Lane S: a game list is now several ExecuteCommandLists, so the debug layer's buffer states also go back to
     COMMON at every cut.
     - `sched::cut` therefore calls `states::close(l)` before it closes the PC list, as the game's close does. The next
       part then starts with an empty state table.
     - Covered by the suite (lane S's tests and mine pass together). There is no test of a cut in the middle of a
       buffer's use with S's barriers on both sides.
   - Non-engine runs: at a root-signature change the kept arguments are dropped, which mirrors the PC list before the
     cut. I1 has since recorded that the console keeps them; engine runs keep them in `Pre`.
   - The keep thunks take a mutex and a linear `retain` on every kept state call (20–24, 32, 47, 48, 50, 70, 126,
     127; 33–46 only outside engine runs), whether or not the list is ever cut. The cost is not measured.
1. **The frame-gate site is not added** (see above). No run has been made.
2. **Engine mode is not covered by a test** (tests run without `VICTORY_SHADERS=engine`). A cut's invalidation of the
   engine root signature cache, the fade form and the variant is inferred from reading `engine.rs` `before_draw`
   (user data and root views every draw, root signature only on change) and lib.rs's draw path.
3. **The replay goes through our own entries.**
   - Those slots' counters and census lines count replays too; `REPLAYED` says how many.
   - Render-target handles are read again at replay: if the game rewrote that RTV descriptor between its bind and the
     wait, the new list binds the new contents. Inferred unlikely; not checked.
4. **Every wait and value write cuts,** even right after another cut (an empty PC list between). The cost per cut (a
   Close, a Reset, the replay) is not measured; the gate6w2 counts above give the number of cuts.
5. **Edge cases that are named stops, never seen:** a cut inside an open occlusion or statistics query; a cut on a
   list whose allocator gfx was not told. A value write lower than its cell's last is counted (`LOWER`), not stopped.
6. **Copies out (slot 62 out of a texture's home)** are now made when a fence is observed, not before the game's next
   signal. GPU work later on the same queue that read the destination would see old bytes. gfx's own comment says the
   reader is the processor after a fence wait (I did not re-read that in the exe). `COPIES_OUT` was 0 in gate6w2.
7. **Classification of a cell:** one first seen at a wait, before any list wrote it, counts as processor-written until
   a list writes it. Until then it is only signalled when its bytes pass, and the bytes change only through our
   delivery after the writer finished, so it is not released early. Only the first log line may name the wrong
   writer. Inferred.
8. **`ran_before` runs on the game's submitting thread.** If the game ran a closed list again while its last run
   waited on a gate that the same thread opens later, the run would hang and the hang is named in the log. Which list
   gate6q's "once a frame" list is, and whether it holds a wait, is not known.
9. **Cross-queue resource states** are lane S's. They are untouched here.
10. **Siblings (slots 73, 90–92, 137, 138):** no static census.

## For the orchestrator's run (when you run it)
- Add the site line above.
- Read:
  - the counters `cells the card waits on or writes`, `lists cut at a wait or a value write`,
    `queue waits on a cell's fence`, `memory waits already true at submit`, `cell fences signalled by a queue`,
    `cell fences signalled by the processor`, `frame-gate writer hooks`, `state calls set again`,
    `lists submitted again before their last run ended`, `list resets while their last run is on the card`,
    `value writes lower`;
  - the log lines `gfx: memory waits with flags`, `gfx: queue ... waits for cell`, `gfx: PC list ... runs again`;
  - the `gfx: cells:` line of each stall report.
- Expected: no `still reads`, `submitted without it` or `copied anyway` lines (those strings are gone).
