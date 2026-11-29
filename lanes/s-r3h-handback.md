CARD RUN WANTED d20a6c7: the default run (the layout model is on by default now; watches off). Read:
- the error rows: 1351, 1417 and 901 should be gone (run 33 had 1417 ×180 + ×150 + ×14, 1351 ×90, 901 ×36);
- `gfx: the game's enhanced buffer barriers on a home in PC memory, sent as global barriers ...` (run 33: 39,099 under its old name);
- whether the garbage-size stop comes and where.
- No cache rebuild is needed (no translator change).

# Lane S, round 3h: run 33's regression fixed; the layout model on by default

No open question. **Branch `lane3/s-default-on`** from orch a0200ba, two commits:
- `b1a843f`: the layout model on by default;
- `37adf6e`: the regression fix;
- merged with orch 37f3088 as `d20a6c7`.

Each statement is marked **[verified]** or **[inferred]**.

## Run 33's new errors: round 3g's barriers on the shared home
**What 3g did** **[verified, code]**:
- It sent the game's buffer barrier for a buffer in PC memory as a buffer barrier on the buffer's **home**: the real resource many game buffers are windows of (run 33: 0x1fe7100000 and 0x1fe7b7df00 both on home 0x27576ffff50).
- **Three classes came of it, each reproduced on WARP under the debug layer** (red below):
  - **1351:** states.rs moves the same home with legacy transitions for copies and ExecuteIndirect (COPY_DEST, then INDIRECT_ARGUMENT, explicit). An enhanced barrier on a resource in an explicit legacy state is refused: "must be transitioned to common state before switching to enhanced barriers".
  - **1417:** two windows of one home carry different pairs. One window's barrier from the game's state 0x16 (sync NONE, no access) meets the home after another window used it earlier in the submission: "accessed before, a barrier that specifies D3D12_BARRIER_SYNC_NONE as SyncBefore is invalid in the same ExecuteCommandLists scope".
  - **901:** round 3g asked each part's heap (`states::tracked`) to skip upload and read-back homes. Stream's window homes are reserved buffers, and asking a reserved resource for its heap is error 901.

**Fix** (`37adf6e`, lib.rs slot 146):
- The game's buffer barrier on a buffer with a part in PC memory is now sent as a **global barrier** with the game's own sync and access.
  - A sync-NONE side takes SYNC_ALL with its access as given, as buffer sides already did.
  - Identical pairs in one call are sent once.
- **Card parts** keep the buffer barrier as given, as before 3g.
- **Why a global barrier:**
  - it names no resource, so it cannot meet the home's legacy state (1351) or another window's pair on the same resource (1417);
  - it needs no heap query (901). `states::tracked` is private again, and the upload/read-back counter is gone.
- **It keeps 3g's point:** the order the game sets between a writer and an indirect read reaches the card (the console's ExecuteIndirect adds no wait of its own).
- **Cost:** one global barrier per distinct pair in a call. A global barrier orders all memory of those accesses, not one buffer's. On the card that is the console's own reach: the console's barrier is a pipeline-wide flush, not per buffer [inferred].
- Counter renamed: `gfx: the game's enhanced buffer barriers on a home in PC memory, sent as global barriers with their sync and access ...`.

**Tests, through the game's slots under the debug layer (WARP):**
- **`states_on_homes` case 6** (in `the_worlds_calls_run_through_our_tables_on_warp`):
  - **(a)** a copy into a window, then an ExecuteIndirect from it (states.rs's legacy moves of the home), then the game's 6 → 5 barrier on that window;
  - **(b)** in a second list of the same submission, the game's barrier on another window from state 0x16 (sync NONE, no access) to 5, after the home was used.
  - The dispatch reads the copied records, and there are no errors.
  - **Red** with round 3g's form: `1351` and `1417`, the texts above.
- **`a_buffer_barrier_on_a_home_in_pc_memory_reaches_the_card_on_warp`, now also with a reserved home:**
  - a reserved buffer registered as stream registers its window parts (`set_outer_home_filled`), a game buffer as a window of it, the game's barrier on it;
  - no error.
  - **Red** with round 3g's form: `901` twice.
- Case 5 (two windows, two pairs in one group, beside legacy moves) stays green.

**Run 33's other facts** (your message): the cascade family still stopped, after 15 world frames, with every watch off. So the dropped barriers were a hole, but not that family's cause. Lane I2 is on the writer program.

## The layout model on by default (`b1a843f`)
- `layouts::on()` is on unless `VICTORY_LAYOUTS=0`, in every build. Before, it was on only with `=1` (gfx's own tests: unless `=0`).
- `VICTORY_LAYOUTS=0` is the fallback, unchanged: what gfx and stream sent before the model, with round 3f's submission-ordered off path.
- The header and the "off" comments now say `=0` (lib.rs, present.rs, sched.rs, readback.rs, layouts.rs).
- No `.ps1` under the project sets `VICTORY_LAYOUTS` **[verified, grep]**. So a plain run is now a model-on run.
- **What the suites cover:** gfx's tests were on by default already. stream's and mem's default runs now run gfx with the model on, and their `=0` runs are the fallback.

## Note on my builds (process hygiene)
- Stopping a suite job left its script running: the shell ended, but the PowerShell-started cargo and the script kept going.
- Two stream test binaries in this worktree hung from 23:24 and 23:29 (round 3g's suites), and three of my suite scripts were alive.
- I ended those, mine only, at 00:2x. Their results are not used here.
- **The two hung stream binaries** are a lead of their own, not followed: stream's tests passed in every finished run.

## Suite results at d20a6c7
Run one after another at idle priority, alone in this worktree, with no CARD-RUN up, at d20a6c7 **[verified]**:
- `cargo build --profile diag -p app`: builds.
- **Default (model on), three times:**
  - gfx's lib: 81 passed (9 ignored) ×3;
  - stream: 85 passed ×3;
  - mem: lib 45 passed and its test binaries passed, ×3.
- **`VICTORY_LAYOUTS=0` (the fallback), once each:**
  - gfx's lib: 81 passed;
  - stream: 85 passed;
  - mem: 45 passed and its test binaries passed.
