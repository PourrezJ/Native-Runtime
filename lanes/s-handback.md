# Lane S hand-back: one resource-state model (buffers done; textures and across-queues not done)

Branch `lane2/s-states` in `C:\Claude\Victory 30FPS Playable\native-lanes\b-mem`, on top of `orch`
708f2c7 (`git merge orch`: already contained, nothing to merge at hand-back time).

| commit | what |
|---|---|
| b7f5065 | gfx: one state model for buffers (states.rs): every barrier names the state the debug layer holds |

## Test result lines (diag profile, `-j 6`, three runs each, after the commit's last edit; verified)
```
gfx run 1: test result: ok. 36 passed; 0 failed; 7 ignored; 0 measured; 0 filtered out; finished in 0.88s
mem run 1: test result: ok. 38 passed; 0 failed; 27 ignored; 0 measured; 0 filtered out; finished in 0.08s
gfx run 2: test result: ok. 36 passed; 0 failed; 7 ignored; 0 measured; 0 filtered out; finished in 0.89s
mem run 2: test result: ok. 38 passed; 0 failed; 27 ignored; 0 measured; 0 filtered out; finished in 0.05s
gfx run 3: test result: ok. 36 passed; 0 failed; 7 ignored; 0 measured; 0 filtered out; finished in 0.88s
mem run 3: test result: ok. 38 passed; 0 failed; 27 ignored; 0 measured; 0 filtered out; finished in 0.05s
```
`cargo build --profile diag -p app --offline` finished clean. The test count stays 36: the new
cases are a function (`states_on_homes`) called at the end of the existing WARP `world` test
(`the_worlds_calls_run_through_our_tables_on_warp`), because they need its device, pipelines,
signatures and lists. They are not separate tests.

## 1. The brief's buffer design cannot be built as written (verified, probes on WARP + debug layer)
I wrote a throwaway probe test (removed before the commit). Each case ran in its own process
because a refused barrier removes the device. Lists went through plain Direct3D 12:
- **A buffer's creation state is ignored: every buffer starts COMMON.** A default-heap buffer made
  in GENERIC_READ takes a copy into it with no barrier and no error. A read list then a write list
  on it in one ExecuteCommandLists gives `538 ... COPY_DEST (promoted from COMMON state)`.
- **Every buffer is COMMON again at the end of each ExecuteCommandLists**, explicit states
  included. So no resting state can be "set once when the home is made" (design point 1).
- **A compute list refuses any barrier naming GENERIC_READ**: `537: D3D12_RESOURCE_STATES has
  invalid flags (0x82) for compute command list` (PIXEL_SHADER_RESOURCE and INDEX_BUFFER), and the
  device is removed. A copy list refuses GENERIC_READ (0x2c3) and NON_PIXEL_SHADER_RESOURCE (0x40).
  So a GENERIC_READ to write-state bracket is illegal on compute and copy lists.
- **Reads promote from COMMON and add up** within one ExecuteCommandLists. After a copy-source use
  and a predication use, the layer reports the state as INDIRECT_ARGUMENT|COPY_SOURCE (0xA00), and
  a barrier naming only COPY_SOURCE is 527. This sequence gives no error on direct and on compute
  lists: a barrier naming the exact sum, the write, a barrier back to COMMON, then a second list in
  the same ExecuteCommandLists that writes again. The model is built on that.
- **Enhanced buffer barriers (slot 146, type 2) do not change what the legacy check sees.** Test
  sequence: a COMMON buffer is read, an enhanced COPY_SOURCE -> COPY_DEST barrier follows, then a
  copy into it. It is still 538, on direct, compute and copy lists. So the game's enhanced buffer
  barriers are passed through unchanged, and they are not part of the model.
- A placed buffer in GENERIC_READ over a heap opened from PC memory (`OpenExistingHeapFromAddress`,
  cross-adapter flag) is accepted. This doesn't matter, given the first point.
- **The debug layer on WARP checks neither root views nor index buffers.** This holds with and
  without GPU-based validation (`VICTORY_D3D_GBV=1`). A root UAV write into a home by a dispatch,
  then an index-buffer read of the same bytes by a draw, gives no state error either way. GBV only
  named the test's own out-of-range table writes, which I fixed. So root views and vertex and index
  buffers are not fed to the model. A read and a write of one home in one draw cannot be seen by
  either validator here, so it gets no counter (the brief asked for one).
- Textures, for the part not done: 1334's "expected layout" is the layout the layer holds at that
  point of the submission. Made RENDER_TARGET with a barrier naming SHADER_RESOURCE gives "does
  not match expected layout (RENDER_TARGET)", on direct and compute lists. A compute list accepts
  the layouts COMMON, UNORDERED_ACCESS, SHADER_RESOURCE and GENERIC_READ. It refuses
  DIRECT_QUEUE_GENERIC_READ (the device is removed).

## 2. What was built (verified by the tests below)
`crates\gfx\src\states.rs`: per game list, the state the debug layer holds for each buffer the list
used (`Pre::bufs`, a short vector, emptied at reset and close):
- `read(list, real, bits)`: from COMMON or a promoted read, it adds `bits` with no barrier.
  After a write, or from an explicit state that lacks `bits`, it sends one barrier from the held
  state.
- `write(list, real, state)`: from COMMON it promotes with no barrier. From anything else it
  sends one barrier from the held state.
- `game_transition(list, real, game_before, after)` (slot 26): the game's transition is sent from
  the held state, or left out when the buffer is already there. All windows of a home are one real
  resource, so they share one state. A game buffer's own idea of its state is never used.
- `close(list)`: every buffer the list moved goes back to COMMON in one barrier call, so the next
  list in the same submission starts it there.
- Upload and read-back buffers keep their state for life: they are not held. Textures are not
  held either (`tracked()` tests the dimension and the heap type once per list per resource).
- Fed by: CopyBufferRegion (slot 15, part by part), CopyTextureRegion (79, 85), CopyResource (80,
  86), ResolveQueryData (30, and gfx's own timestamp resolves at close), and ExecuteIndirect (61)
  for both its argument and count buffers.
- Removed: `copying_into`, `copied_back`, `copied_into`, `COPY_DEST_MOVED`, `COPY_DEST_BACK`,
  `indirect::ARGUMENT_STATES`, `indirect::ARGUMENTS_BACK`, `indirect::promotes`, the `legacy`
  field of `Pre` and `legacy_state`.
- A split buffer's slot-26 transition now goes to every part the model holds (each part is a
  buffer with one state), plus card parts as before. Parts on upload heaps are still left out.

Cost (inferred, not measured): one mutex lock and a short linear search per copy, resolve,
ExecuteIndirect and buffer transition. Two driver calls (`GetDesc`, `GetHeapProperties`) the
first time a list uses a resource. One barrier call per close for the buffers the list moved. It
is marked `ponytail:` in `close` with the upgrade path: a pass over the submission at submit time
could leave out returns that no later list needs.

### `lib.rs` changes, by function
- `Pre`: the `legacy` field becomes `bufs: Mutex<states::Bufs>`.
- `on_debug_message`: under `cfg(test)` only, the error texts are also kept in `states::ERROR_TEXTS`.
- `legacy_state`: deleted. `legacy_transition` is kept (states uses it).
- `dev_create_committed`: no longer stores a legacy state.
- `resolve_stamps`: `states::write` before each resolve into a game buffer (in place of `copied_into`).
- `list_close`: `states::close(this)` after `resolve_stamps`, before Close.
- `list_reset`: `states::reset(this)` first.
- `list_resolve_query_data` (slot 30): `states::write` in place of `copying_into`/`copied_back`.
- `copying_into`, `copied_back`, `copied_into` and their two counters: deleted.
- `list_copy_buffer_region`, `list_copy_texture_region`, `list_copy_resource`: `states::read`
  for the source and `states::write` for the destination, in place of the old pair.
- `list_barrier` (slot 26): the game-buffer transition is sent from `states::game_transition`, the
  split-part loop as described above, and the `legacy` store is removed.
- Other files: `mod states;` added. `textures.rs` slots 85 and 86 get the same read/write in place
  of the old helpers. `indirect.rs` `execute_indirect` ends with two `states::read`, then the call.
- **The submit path is untouched.** No `states::before_execute` exists: the buffer model needs no
  submit hook, because each list returns its buffers to COMMON at close. Lane W's submit work
  does not meet this change.

## 3. Tests: the owed list (red then green, verified)
Before the fix, the cases ran on today's tree (the production edits not yet made, the new test
in place). The home is game memory opened as a heap, with one cross-adapter buffer over it made as
mem's `buffer_over` makes it, and three game windows made inside it through slot 133. On today's
tree, `promotes()` says no for this custom heap, so `ARGUMENTS_BACK` never fires.
- **Copy, ExecuteIndirect, copy, ExecuteIndirect in one list, on a window of the home and on a
  tracked buffer (slot 27, made in COPY_DEST); a second list in the same submission copies into
  both again.** RED on today's tree, the run's own texts:
  `d3d12 ERROR 538: ID3D12CommandList::CopyBufferRegion: ... Resource state (0x200: D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT) (promoted from COMMON state) of resource ...`
  `d3d12 ERROR 527: ID3D12CommandList::ResourceBarrier: Before state (0x400: D3D12_RESOURCE_STATE_COPY_DEST) of resource ... does not match with the current resource state (0x200: D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT) (promoted from ...`
  `d3d12 ERROR 527: ID3D12CommandQueue1::ExecuteCommandLists: Using ResourceBarrier on Command List (...'game list 1 type 0'): Before state (0x400: D3D12_RESOURCE_STATE_COPY_DEST) ...`
  The assertion read `left: (3, 0, 4)`, the errors per case. GREEN after: 0 errors, the dispatch
  results read back, and the model's counters proven to move (reads moved +4, writes moved +2,
  closes +4).
- **A root UAV write then a read of the same home** (an index read: vertex buffers are not read by
  the test pipelines). GREEN on today's tree too: 0 errors with and without GBV. That is the finding
  in section 1, not a fix of mine. The drawn values from the dispatch's indices are checked.
- **The game's legacy barrier on a window of a home**, after another window was used. RED on
  today's tree (527 and 538, 4 errors in that case). GREEN after, and the game's two transitions
  are proven sent from the home's state (counter +2).
- In the existing ExecuteIndirect section of `world`: the assertions on `COPY_DEST_BACK`,
  `ARGUMENTS_BACK` and `ARGUMENT_STATES` became assertions on the model's counters. The read-back
  checks are kept.
- **Not written:** "a texture used by a direct list and a compute list submitted in the other
  order than recorded", and "the layout-31 hand-over followed by a present and the next frame's
  first use". They belong to the texture part, which is not built (section 5).

## 4. Validated, per call changed (four things)
Kit header: `...\GXDK\gameKit\Include\Scarlett\d3d12_xs.h`. Console driver: `xgs12_10.dll` on 8092.
- **Slot 15 CopyBufferRegion.** Kit line 18643: (list, dst buffer, dst offset, src buffer, src
  offset, bytes) (verified). Driver `D3d12GraphicsCommandList_CopyBufferRegion` 0x18002e450 calls
  `CopyMemoryRaw` on the two resources' addresses (`*(res+0x20)` + offsets), then
  `LinkDSVandSRI::ClearDSVKey`. No state is read or checked (verified, decompiled). Game forms:
  X-463 (beside slots 85 and 86 in FUN_1404f4210). The pool copy plus ExecuteIndirect forms come
  from gate5i to gate6w2's logs (inferred: I added no new exe reading). Test: case 1 and the
  existing `world` section.
- **Slot 26 ResourceBarrier.** Kit line 18708: (list, count, D3D12_RESOURCE_BARRIER*), which
  returns D3D12XBOX_RESOURCE_BARRIER_ACTIONS (verified). Driver
  `D3d12GraphicsCommandList_ResourceBarrier` 0x180039ba0 only calls `ConvertAndCallEnhancedBarrier
  <..., &D3d12GraphicsCommandList7_Barrier, D3D12_RESOURCE_BARRIER>`. A legacy barrier is turned
  into an enhanced one, with no state tracking on the console (verified, decompiled). Game forms:
  X-113, the same return form (named in lib.rs). The window form is not checked in the exe
  (inferred). Test: case 3.
- **Slot 146 Barrier** (unchanged, read for the design). Kit line 27956: (list, group count,
  groups) (verified). Driver `D3d12GraphicsCommandList7_Barrier` 0x1800a5810 emits a packet
  (0xc0019a00) around `EnhancedBarriers::ProcessBarriers` when a list flag is set. Game forms:
  X-444, X-445, X-454, X-455. Not changed: per the probe, its buffer barriers do not touch the
  legacy check.
- **Slot 61 ExecuteIndirect.** Kit line 18910: (list, signature, max count, argument buffer,
  offset, count buffer or null, offset) (verified). Driver `D3d12GraphicsCommandList_ExecuteIndirect`
  0x180042b30 takes the buffers' GPU addresses through their slot 0x58 (`GetGPUVirtualAddress`),
  allocates execution memory and copies. No state check was seen in the part read; I read the first
  ~2,500 characters of the decompile (inferred for the rest). Game forms: X-446 (count 1, null count
  buffer) and X-447 (resource and offset forms). Test: case 1.
- **Slot 30 ResolveQueryData.** Kit line 18729 (verified). Driver: not read (not done). Game forms:
  not checked in the exe (not done). Test: the existing `world` resolves into read-back buffers.
  Those are untracked, so the new path is exercised only by `resolve_stamps` into game buffers,
  which `world` reaches if a timestamp page has a game buffer (not proven).
- **Slots 79, 80, 85, 86 copies** (read/write calls only). Kit: not re-read. Driver: not read.
  Game forms: X-463, X-710. Test: `world`'s slot 85 and 86 copies (into read-back buffers, which
  are untracked) still pass. A copy into a held buffer through 79, 80, 85 or 86 has no case of its
  own (not proven).
- **List slots 9 (Close) and 10 (Reset)**: the model's close and reset hooks. Every `world` case
  goes through them (verified by case 1's close counter).

## 5. Not done, and why
- **Textures (design point 2: 1334, 1417): not built.** The safe form is a fix-up barrier at
  submit, from the recorded layout to the layout the list's first barrier names as its before,
  sent in a small list ahead. It needs a hook in the submit path, plus fix-up lists per queue type.
  Compute fix-ups may name only compute-legal layouts (section 1), and Lane W is reworking that
  path. The record-time store in `list_enhanced_barriers` (`pre(o).layout`) and its readers
  (`textures.rs` 216, 274, 307; `present.rs` 218) are unchanged. gate6w2's 1334s (compute lists:
  UNORDERED_ACCESS vs expected UNDEFINED or SHADER_RESOURCE; direct: SHADER_RESOURCE vs
  DIRECT_QUEUE_GENERIC_READ) are therefore still expected.
- **Across queues (design point 3: 1047): not built.** 1047 is not in
  `gate6w2.d3d-messages.tsv`; I did not grep older logs for it, and WARP may not produce it. No test
  was written and nothing is proven.
- The read-plus-write-in-one-draw counter: not built (section 1: neither validator sees it here).
- **GPU upload heaps: not proven.** WARP has none: `make_heap`'s GPU_UPLOAD pieces and commits are
  held as COMMON-starting buffers by inference from the debug layer's rule. A card command for the
  orchestrator, if wanted (the gfx suite's card-touching tests are ignored by default):
  `cargo test --profile diag -p gfx --offline -- --ignored load_probe_card`. That test does not
  exercise the model; a card run of the game is the real check.
- **Copy lists: inferred.** The model never names a non-copy state on a copy list: its states
  come from that list's own uses, and COMMON is legal there. But no copy-list case was run after
  the build.
- A list executed again without a reset (gate6p's note) re-runs the same recorded barriers. That
  is correct under the model, because every submission starts the list's buffers in COMMON
  (inferred).
- **The texture and across-queue errors are still expected in a run.** For the buffer errors
  (527/538), the one place they came from is now covered, so a run should show them at 0. That is
  inferred until a card run.
