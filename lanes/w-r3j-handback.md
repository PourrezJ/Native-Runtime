# Lane W, round 3j: hand-back (run 21's crash first; staging chunks given back; do card marks pass)

## Re-land: branch `lane3/w-lock2` from orch `d24e8d0`, commit `45ff458` (apply this one)
- **What it carries:**
  - `crates/stream` is `lane3/w-heaps` `e7b9bb8`'s: round 3i's wire lock (`730463b`, `b297cb5`), row B's staging queue (`1ec890e`, as in orch), staging chunks given back, and run 21's `give_way`.
  - gfx on top of orch's current gfx, by hand: `adopts` (with its test), the oldest-unpassed-mark gauge, and the C21 address line.
  - stream `ok. 81 passed`; gfx `ok. 73 passed`; app Finished.
  - `lane3/w-heaps` is superseded by it.
- **The bisect, read against the code:**
  - Run 21 (with w-lock) crashed and run 21b (without it) reached the door: one run each.
  - w-lock sets no home and does not touch `texture()` or gfx's slot 133. What it changes is how fast conversions finish, so the order of the game's loading work.
  - The fault needs one order: a streamed texture of the target's shape at the address **before** the game's target is made there.
  - Run 20 (no w-lock) had the same texture, with a fill, and no fault: the other order.
  - So w-lock exposed the class; it is not the class. **[V by code; I for the order in each run: no run logs the two creations' order]**
- **With `45ff458`, either order is safe:**
  - **Target after a streamed texture:** stream drops its own (`give_way`), and gfx makes the target with its flags. `adopts` would refuse a flags-0 texture even if stream had not dropped it.
  - **Target before a streamed texture:** a later flags-0 description makes stream's texture and moves the address's home to it, while the game's target object keeps its own real resource. Views by object are unaffected. A view made **by address** would read our texture there, not what the target rendered. That is a separate risk, unchanged by this round.
  - orch's `d24e8d0` already skips a clear of a null render-target view.
- **For the next run, read:**
  - "stream: textures of ours dropped where the game made a target, depth or shader-written texture";
  - no "render-target view … made null" line;
  - gfx's other-shape counter.

## Run 21's crash: a render target took a streamed texture of its shape (not w-lock)
- **The class (gfx `dev_create_at`, slot 133):**
  - When the game makes a resource at an address, gfx adopts the address's home if it is stream's texture with the same dimension, width, height, slices and format.
  - It **did not check flags**, and stream makes its textures with none.
  - So a render target the game places where a streamed texture of its shape still lives (the game reused the memory) got stream's flags-0 texture as its real resource.
  - `target_fits` then made its view null ("render-target view of dimension 4 on a resource of dimension 3 … flags 0x0"), and ClearRenderTargetView on the null view raised Direct3D 646 and ended the run.
  - **[V by code: gfx lib.rs `dev_create_at`, viewcache.rs `target_fits`, `dev_create_rtv`'s `real_of(res)`]**
- **Why stream's texture was there:** the address 0x1099ff70000 had a flags-0 description first.
  - That made stream's texture: 2 streamed fills in run 21's ledger.
  - Stream's `texture()` answers a flagged description with "card-written" and returns, but it **left its own texture and home** at the address. **[V by code; I for the order of the descriptions in run 21: the log does not show them]**
- **Not w-lock:** `plan`, `make` and `finish` set no home. The homes stream sets come from `texture()`, its not-read fallback, `texture_written` and `settle_now` (buffer copies). None of these changed in `730463b` or `b297cb5`.
  - The adoption needs only the order "a streamed texture of that shape at the address, then the target". Run 20 had the same texture with one fill and no fault: an order that run 21's timing changed.
  - So the bisect may move the crash without the class going. **[V by code; I for the timing]**
- **The fix, both halves (`e7b9bb8`, on `lane3/w-heaps` after `de1a593`):**
  - gfx: `adopts(t, d)` takes stream's texture only if it has every target, depth or unordered flag the game's description asks for. Otherwise gfx makes the game's resource with its flags, as for any other address.
  - stream: `texture()` and `texture_written()` drop a texture of ours at an address where the game makes a flagged texture (`give_way`; counter "stream: textures of ours dropped where the game made a target, depth or shader-written texture"). Its home and ranges go with it.
- **Tests:**
  - gfx `a_target_does_not_take_a_streamed_texture_of_its_shape`.
  - stream `a_game_target_made_over_a_streamed_texture_takes_its_address`: a streamed 1024×1024 format 28 texture, then a render-target description at its address. Ours goes, the home is no longer ours, its ranges are forgotten.
  - stream `ok. 81 passed; 0 failed; 2 ignored`; gfx `ok. 73 passed; 0 failed; 9 ignored`; `cargo build --profile diag -p app`: Finished.
  - The stream test fails with `give_way` off: "ours went". **[V: both runs made]**


**Result:**
- **Branch `lane3/w-heaps`:** orch `006a381` merged in, in merge commit `de1a593` (the resolution and this round's change together). Suites: stream `ok. 80 passed; 0 failed; 2 ignored`, gfx `ok. 72 passed; 0 failed; 9 ignored`; `cargo build --profile diag -p app`: Finished.
  - The merge keeps round 3i's staging lock.
  - Staging runs keep their own queue (`retire_uploads`, from `1ec890e`), given back at their copy's fence alone, under the staging lock.
  - Your reverted `d405653` is not redone.
- **New (2): staging chunks go back.**
  - In `reclaim`, after the runs come back, every wholly free staging chunk but one is released (`Runs::release_empties(1)`; the chunk's entry becomes `None`).
  - So what is held follows what is in flight, and shrinks when a burst is over.
  - Counter: "stream: staging chunks given back once wholly free (one spare kept)".
- **Gauges** (once a second, wire's flusher, the lock tried):
  - "stream: staging chunks held";
  - "stream: staging chunks in flight (a run in them not back)";
  - per heap kind (textures, window, small textures, staging): held, in use, free, coming back, and coming back past the copy fence but waiting for a card mark (MB).
- **New (1), the card-mark question, as counters for the next run** (not provable from run 20, whose build lacked them):
  - "gfx: card marks made", "gfx: card marks passed";
  - "gfx: oldest card mark not passed, seconds";
  - "gfx: lists open (made or reset, not yet submitted…)";
  - "gfx: resources released at a fence" beside "gfx: resources held for release at a fence".
- **Test `card::tests::staging_chunks_held_follow_those_in_flight_and_go_back_after_a_burst`:**
  - 1,000 sends of 8 MiB, with the copy queue passing every 16: chunks held never exceed those in flight plus one, and at most 3.
  - Then a burst of 64 sends: at least 8 chunks while in flight, back to **1** once the queue has passed. **Passes. Without the release (`release_empties(usize::MAX)`) it fails: 9 chunks, not 1. [V: both runs made]**
- No game run, nothing pushed. Cargo ran only with no `scratch\port\CARD-RUN`, at idle priority.

Each statement is marked **[V]** (verified) or **[I]** (inferred).

## 1. Both halves
- **The console:**
  - DirectStorage staging is one buffer of a fixed size: the factory's staging size, 32 MiB by the game's call (ledger, files-dstorage D1, as lane I2 cites).
  - Our streaming staging is ours alone: the console converts nothing, because its card reads the console layout. So ours has no console size to match. The class rule is "bounded by what is in flight". **[I]**
- **Direct3D:** an upload buffer may be reused or released once the copy that read it has finished on its queue (the copy fence). The staging runs now wait for exactly that, and a chunk whose every run has come back is released.
  - A job still holding its `Upload` keeps the chunk alive through its own COM reference until it drops, so nothing is freed under a recording. **[V by code]**

## 2. Why the chunks were never given back
- **`upload_buffer` (now `stage`) made a 64 MiB chunk whenever none had room, and nothing ever removed one.**
  - Before `1ec890e`, the runs came back only through `retire`, popped from the front while `value <= done && mark passed`. So one staging run behind an unpassed mark held every later run, and the chunks grew. **[V by code; I that marks were what held them: see §3]**
- **Now:**
  - Runs come back at their fence: the `retire_uploads` queue.
  - Chunks wholly free go back but one: `release_empties(1)` in `reclaim`.
  - `stage` takes the run from a new chunk in the same staging-lock hold that adds it, so a `reclaim` between the two cannot give the new chunk back.
  - One chunk is made at a time (`MAKING`, from round 3i). **[V]**
- **Cost on the frame's path:** none added. `reclaim` already runs at each new copy slot; releasing a chunk is a COM Release. A burst that empties and refills one chunk will make it again (a create and map off the game's threads, on the worker's `stage`, under no lock of ours but the maker's). Read "staging chunks given back" against "upload buffers made" (a `ponytail:` comment). **[V]**

## 3. Do card marks pass in the game? (tile runs and `dropped`)
- A mark passes when every list that was open when it was made (made or reset, not yet submitted: gfx `OPEN_LISTS`) has been submitted and completed, and every queue has finished what it was given before it (gfx `release_later`, `drain`). **[V: gfx lib.rs]**
- **A list the game makes or resets and never submits stays in `OPEN_LISTS`.** Every mark and every deferred release made while it is open never passes. A reset clears only that list's own holds. **[V by code]**
- **Whether the game has such a list is not proven.**
  - Run 20's build had none of the new counters.
  - Run 19's "lists executed again without a reset" (2,353) shows lists the game runs more than once. Those are removed from `OPEN_LISTS` at their first submit, so they do not hold marks. **[V]**
- **What to read in the next run:**
  - If "oldest card mark not passed, seconds" grows with the run's time and "lists open" never falls to 0, then marks never pass.
  - Then the tile runs and `dropped` never come back: the tile-heap slack, and "resources released" far below "held".
  - **The fix then (gfx):** a list holds a release or a mark only if it has recorded something since its reset or creation. That is exact by the mark's contract ("everything recorded before it"). **[I]**
  - If the age stays under a second or two, marks pass, and the tile-heap slack is the window's and textures' real use: read the per-kind gauges.

## 4. Order for the rest
(3) the tile-heap slack once (1) is read; then the wire lock's game half; then rows G and L (both answered in w-r3i: G needs the next run's cut lines with addresses, from `1b25f57`).
