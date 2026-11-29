CARD RUN WANTED b620ec7: the default run, diag build (the trace ring is on). Read the two new counters over the world frames:
- `gfx: slot-146 calls whose only barriers are global ones ... (a sync point the calls did not make before round 3g)`;
- `gfx: global barriers with the same sync and access as their list's last one and no draw, dispatch or indirect call between ... (an upper bound)`.
- Beside them, run 35's `... sent as global barriers ...` and `gfx: enhanced barriers (list slot 146)`.
- No cache rebuild is needed (no translator change).

# Lane S, round 3i: the cost of the global barriers, the hung stream tests, the twins; the gate's flaky tests

**Branch `lane3/s-cost`** from orch 871ba54. Merged with orch 21c960d as `746d1f4`; tip `b620ec7`. Its commits:

| commit | what |
|---|---|
| `ca5fac6` | diag counters for the global barriers (1); the blocked-card test's guard (2, first part) |
| `09680e4` | merge orch 5b04abb |
| `746d1f4` | merge orch 21c960d |
| `b25b4b4` | gfx: the contract keys its per-shape samples by a layout id, not its address (a gate flake, below) |
| `70bb88e` | stream (tests): a failing check with a queue waiting on a card fence fails instead of hanging (2, the hang found) |
| `20013ef` | gfx (tests): a panic in a test is written past the harness's capture (the aborted suites now name their test) |
| `b620ec7` | gfx (tests): the state cases' fence values must rise; case 7 reused 26 (a gate flake, below) |

**The gate passes at b620ec7** (orch 21c960d merged; results at the end). Getting there took three fixes to flaky tests, each red then green: the contract's address key (b25b4b4), the stream hang (70bb88e), and states case 7's reused fence value (b620ec7).

Each statement is marked **[verified]** or **[inferred]**.

**A rule I broke (round 3i):**
- At about 00:3x I ran one gfx test build and test (idle priority, about two minutes) while `scratch\port\CARD-RUN` existed.
- I had checked the file in the same command and read the result too late.
- I ran no cargo after that until the file was gone.

## (1) The cost of the global barriers
**How many** **[verified, run35.log totals lines]**:
- The game's buffer barriers on homes in PC memory, sent as global barriers, were 18,790 at present 2699 and 72,968 at present 2730.
- That is **54,178 over the 31 world presents, about 1,750 a world frame.**
- These are the game's barriers, counted one each. gfx sends identical pairs within one slot-146 call as one global entry, so the entries sent are no more than that.
- The run had 45,897 slot-146 calls and 131,702 enhanced barrier entries in all.

**What each costs** **[inferred]**:
- A sync point on the PC is per Barrier call, not per entry: one call's groups are one wait for the earlier work their SyncBefore names, then the cache actions.
- A game call that also carries texture barriers was a sync point before round 3g as well.
- A call whose only barriers were buffer barriers on homes in PC memory sent nothing before round 3g. It is now a new sync point. `ca5fac6` counts those (GLOBAL_ONLY).
- The console makes a sync at every one of those calls too (below). So the count of sync points is the console's.
- What could still differ is each sync's reach. A global barrier waits for every access of the kinds it names, where the console waits for the stages it names (below). On the PC the driver turns both into a wait for the named stages.

**The console's barrier** **[verified: function names in the kit driver's `ProcessBarriers<CGraphicsCommandListDirect>`, decompiled; the bits: inferred]**:
- It gathers each barrier's sync requirements (`CollectSyncReqs`).
- It turns them into the kit's own sync flags (`ConvertReqsToD3d12XboxSyncFlagsForImmediateBarrier`, `ConvertD3d12BarrierSyncToD3d12XboxBarrierSync`).
- It emits **`Graphics_SyncBottomOfPipe`** (a wait for the named stages to finish: the kit header's `D3D12XBOX_FLUSH_BOP_*`, such as CS_PARTIAL, and cache write-backs) and **`Graphics_SyncTopOfPipe`** (cache invalidates before the next work, PFP_SYNC_ME among them).
- So on the console each game barrier is a pipeline wait for the stages it names plus cache actions. The same in kind as the PC's.
- I have not mapped each state pair to its flush bits.

**Joining identical consecutive pairs across calls** **[inferred]**:
- Joining two globals keeps the game's order only if **no work comes between them on the list**: no draw, dispatch, indirect call or copy. With nothing between, the second waits for nothing new.
- With work between, the second is a real sync of that work and must stay.
- How many could go is not in run 35's log. `ca5fac6` counts them from the trace ring (GLOBAL_JOINABLE): the same words as the list's last global, with no draw, dispatch, mesh or indirect call between.
- Copies are not traced, so that count is an upper bound. A joining fix would have to see copies too.
- I did not build the join: whether it saves anything is that counter's to say.
- **Test** (in `a_buffer_barrier_on_a_home_in_pc_memory_reaches_the_card_on_warp`): the same barrier twice with nothing between counts as joinable once and as a global-only call once.


## (2) The hung stream test binaries: the one that hangs, found and fixed
**It hung again in this round's gate run** **[verified]**:
- `stream-b83b2fba3095e179.exe` (this worktree's) ran from 01:41 for over 8 minutes.
- Its captured list named the one test that never finished: `card::tests::a_queue_waiting_on_an_open_batch_runs_once_it_is_submitted`.
- I ended it (path checked).

**The mechanism** **[verified: code, and a mutation run]**:
- **The test's order.** The game's queue `game` waits for the card's batch value v. Then the test checks:
  - that the queue is held while the batch is open;
  - that `BATCH_OPEN` is set ("the flusher is told").
  - Only after those does it call `card.flush()`.
- **What a failed check did.** On a failed check the test unwound. `game` was made after `card`, so it was released first, with its wait for v unsignalled.
  - The release waits for that queue's work. Only the card's drop, which came after it, would have submitted v.
  - So the binary hung for good instead of failing.
- **Why the check failed at random.** `BATCH_OPEN` is one flag for the process: the game has one card.
  - In the test binary, the shared wire's flusher thread is started by any wire test that ran before, and it lives on.
  - That thread takes the flag (`wire.rs:292`, `swap(false)`) at any time.
- **Mutation check** (`mut.sh`: an injected failure right after the queue's wait):
  - the old order hung (ended at 90 s);
  - the new order failed in 0.04 s with the injected message.

**Fix** (`70bb88e`, test code only, lane W's files):
- The queue and its fence are made before the card, so the card's drop submits the batch before the queue is released.
- The flag is not checked there (a comment says why). The test's `open_batch()` checks stay.
- **The same shape** in `readback::tests::a_read_lock_waits_for_its_writer_not_for_later_work`: a guard now signals the held fence before its queue is released.
- **After the fix:** the suites' stream ×3 at b620ec7 passed (85 passed, 2 ignored). Of the eight output-shown hunt rounds, only 7 and 8 were built with the card.rs change, and none with the readback guard, so they are not evidence for it.

**Round 3i's guard fix** (`ca5fac6`, the blocked-card test) was a real hazard of the same kind (a guard that waits for a lock held by the call it is meant to let go). It was not the one that hung: the hung test was the card one above [verified: the hung list].

## The gate's other failure this round: a contract sample keyed by an address (fixed)
**The abort** **[verified]**:
- The gfx suite aborted (exit 3, no text) in 2 of 3 runs at 746d1f4 and 1 of 3 at b25b4b4. Those aborts were never named; some may have been case 7 (below).
- With output shown, one of four runs named `tests::buffer_views_in_the_programs_form`: its typed short entry was not counted, `[0, 0, 0]` where `[1, 0, 1]` was expected.

**Cause** **[verified, code]**:
- The contract checks the first 4 draws of each shape, keyed by a hash that included the `Layout`'s **address**.
- The test's short checks each make a layout and drop it. A new layout can land where a dropped one was, and then it took over the spent samples.
- In the game it is the same class: a pipeline's layout made after another was dropped is not checked.

**Fix** (`b25b4b4`): each layout gets a number at creation that is never reused (`Layout::id`). The contract keys its samples and its log-once sets by it.

**Lane I1's `3734834` (on lane3/i1-output) fixes the same key the same way.** Take one of the two, not both.

**Test, red then green:** a layout made in the place of one whose shape is spent (the same stack slot, so the same address) must be checked.
- Red at the address key: 0 where 1 is expected.
- Green: passes.

**Why the aborts were silent:** gfx's panic hook stops the process at once (exit 3), before the harness prints the captured panic. `20013ef` writes the panic past the capture in test builds only, so the next abort named its test (below).

## (3) The depth twins and the bound-view rule
- Runs 24, 25 and 35: **all 315** twinned textures get both an unordered-access view and a depth-stencil view, so only a rule on views *bound* at a draw can tell [verified, earlier rounds].
- **What the rule needs:** at each draw or dispatch, the resource behind every unordered-access table entry the bound programs write (the bind file's `view ... uav` lines). A twinned texture is "written by shaders" only when such an entry's host slot holds a view on it at a draw.
- **i1-r3k (orch 043f114, build fix 21c960d) gives exactly that point** [verified, i1-r3k hand-back]:
  - `VICTORY_SLOT_TRUTH=<key>,...` or `=all`: at each checked call, for every entry the bind file names, it holds the host slot and "what viewcache last put in it: the real resource, first byte and bytes", carried by descriptor copies.
  - So the per-entry resource is already resolved at the call.
- **What is left to build (not built):** at that per-entry point, for an unordered-access entry whose host-slot resource is a twinned texture or its twin, mark that texture "written through a bound view" once (a set of resources, counted at the end).
  - One run with `=all` then says how many of the 315 are ever written by a bound unordered view; the rest are depth-only and their twin can go (run 19's 322 MB is the upper bound of the saving).
  - **Caveat:** `=all` is slow by i1-r3k's note, and leg 2 skips texture views made over a game object (title address 0). The twin mark needs only the host slot's resource, which i1-r3k keeps for those too [inferred from its table].
- I left it unbuilt because the engine map is now this lane's work. It is about 30 lines in `views/truth.rs` and one counter, with a WARP test (a twin bound as UAV at a dispatch, one not); say if you want it next.

## Suite results at b620ec7 (orch 21c960d merged)
Run one after another at idle priority, alone in this worktree, with no CARD-RUN up **[verified]**:
- `cargo build --profile diag -p app`: **Finished** (43.06 s).
- **Default (model on), three times:**
  - gfx's lib: `ok. 84 passed; 0 failed; 9 ignored` ×3;
  - stream: `ok. 85 passed; 0 failed; 2 ignored` ×3;
  - mem: lib `ok. 45 passed; 27 ignored` and its test binaries `ok`, ×3.
- **`VICTORY_LAYOUTS=0`, once:** gfx's lib `ok. 84 passed; 0 failed; 9 ignored`.
- **Not run:** host and xlate (gate.sh runs them; this branch changes neither).

**What failed on the way, and what became of it:**
- **States case 7** (`the_worlds_calls_run_through_our_tables_on_warp`; lane W's w-r3n commit dc0f888, in orch adac9d3) failed at random: `[800, 0, 0, 0]` where `[3000, 3001, 3002, 3003]` was expected.
  - **Cause [verified]:** it signalled fence value 26 after case 6's 27, so `wait(26)` returned at once and it read the previous case's read-back.
  - It showed more often the more processor work slot 146 did: orch's own code passed 12 of 12 with the test run alone (lane I1 saw it fail there in the full suite), this branch with round 3i's trace call failed 2 of 6, and with one more barrier call 4 of 6.
  - So the round 3i diag did not cause the fault; it only changed the timing that exposed it.
  - **Fix (`b620ec7`):** `run` refuses a value not above the last (red: "fence value 26 after 27"), and case 7 takes 28. Then 6 of 6 green alone, and green in all three suite runs.
  - **Lane I1 saw the same abort on orch `21c960d` alone** (i1-r3l's last section: 4 of 6 in the full suite, panic at tests.rs:3281). `b620ec7` is that fault's fix, not only this branch's.
- **mem's boot test, once at 20013ef:** `XMemAllocatePhysicalPages: a section of 6236 MiB refused by Windows ... (0x800705AA)` (`tests/boot.rs` `the_boot_sequence_is_answered_without_a_stop`).
  - It did not recur in 3 runs at b620ec7.
  - I take it as the machine's memory at that moment [inferred]: other lanes' builds and WARP suites run at the same time.
  - It is still a test that asks for the game's full 6,236 MiB section: lane W's to judge.
