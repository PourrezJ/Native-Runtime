# Lane W, round 3: hand-back (the loading stall, and the map that waits)

Branch `lane3/w-stream` in `native-lanes\e-stream`:
- base `orch` 5710231;
- `8046e3c`: the code;
- `b17abc5`: a merge of `orch` 8ffc4a9 (clean, no conflicts).

Nothing is pushed. No game or card run was made. Cargo ran at idle priority, with `--target-dir target-e2`.

Each statement is marked **[V]** (verified) or **[I]** (inferred).

## Tests (after the merge)
- `cargo test --profile diag -p gfx --offline`, three times: `test result: ok. 49 passed; 0 failed; 7 ignored` (×3). **[V]**
- `cargo test --profile diag -p stream --offline`: `test result: ok. 70 passed; 0 failed; 2 ignored`. Before the merge it passed twice more with 69, then 70. **[V]**
- `cargo build --profile diag -p app --offline`: finished, exit code 0. **[V]**
- **New test `wire::tests::a_blocked_card_call_leaves_the_wire_lock_free`**
  - It puts a WARP card in the live wire. A test driver makes that card's every UpdateTileMappings block inside the call.
  - Then three things must get through while that call stays blocked: a DirectStorage completion that gives a window tile card memory, the stream worker's copy into that tile, and the game's thread through `on_gpu_use` for a buffer and for a texture.
  - It proves the call was still blocked when they got through. After the driver lets go, the copy queue comes idle.
  - **It breaks when broken:** with the tile call made inline again (a temporary edit, reverted), it fails with "the completion stood behind the blocked card call" after 20 s. **[V]**
- **New test `readback::tests::a_write_lock_reads_nothing_back_and_waits_for_nothing`**
  - A mode-2 lock of a card-written 32x32x36 R32_UINT volume (the light grid's shape) answers true at once.
  - The game's memory is left as it was. Nothing is read back and nothing fails. The texture is marked to go back to the card at the unmap.
  - **It breaks on `orch`'s code:** there, the same call asks for a queue, finds none in the test, and returns false. **[V]**
- **Existing test changed: `mem_events_page_list_completion_and_a_bind_reach_the_card_step`**
  - Its pool set-up moved into `pool_up()` (once a process), because the new test uses the same pool.
  - It now checks page counts as changes from its start, not absolute values.
  - Both tests take `SERIAL`. **[V]**

## Task 1: block or crawl? It is a crawl.
Lines from `logs\native\lanes2.log`:
- **Line 43880 (the 8 s stall report):**
  - The holder is thread 15012, in `stream::card::window_bytes` → UpdateTileMappings → D3D12SDKLayers → D3D12Core → nvwgf2umx → win32u.
  - 16 DirectStorage workers wait in `arrived_at`. The game's thread 12180 waits in `on_gpu_use` (via `dev_view_at`, then `home_at`).
  - The copy fence is at 22488 of 22541. **[V]**
- **Line 45115 (the 20 s stall report):**
  - The holder is a different thread, 39756, again in `window_bytes` → UpdateTileMappings. The game's thread 39572 waits in `on_gpu_use` via `tell_gpu_use`.
  - The copy fence is at 22565 of 22594.
  - The game's own queues are done up to what they signalled; presents are done to 5313. **[V]**
- **Why a crawl:**
  - The fence moved 77 values in 12 s, and the lock's holder changed between the two samples.
  - The watcher's "the wire lock held X s" line never fired (count 0), so no single hold passed 2 s.
  - So every call finishes, slowly, and the lock is handed on. Nothing stops for good. **[V]**
- **Per-second counters, seconds 300 to 350:**

  | Second | Lock held (ms/s) | Others waited (s/s) | Giving tiles (ms) | readable() checks (ms) | Card in use / budget (MB) |
  |---|---|---|---|---|---|
  | 300 | 990 | 10.2 | 157 | 721 | 9,079 / 9,157 |
  | 330 | 1,005 | 11.4 | 227 | 616 | 9,737 / 9,044 |
  | 347 | 795 | 6.2 | 734 | — | 10,125 / 9,027 |
  | 350 | 1,027 | 7.9 | 1,026 | — | 10,125 / 9,029 |

  - "Giving tiles" is `give_memory`: heaps plus the UpdateTileMappings of texture tiles. At the stall it is 92 % of the hold at second 347 and 100 % at second 350.
  - The `readable()` VirtualQuery checks were the main cost earlier (seconds 300 to 330) and are gone from the counters at seconds 347 and 350. **[V]**
- The log has no `sec 348` or `sec 349` lines.
- **Not readable from the log:** how 'giving tiles' splits between inline `CreateHeap` and UpdateTileMappings. No per-second count of inline heaps exists (the run total is 20 inline, 59 made ahead). Note also that the stall stacks show `window_bytes`, while 'giving tiles' measures the texture path (`give_memory`), so both paths were slow at once. **[V]**
- **Not readable from the log:** microseconds per UpdateTileMappings. The log counts tiles given (28,210 window tiles) but not calls per second.
  - The new submitter meters time per kind: "stream: microseconds in UpdateTileMappings (the card submitter; no lock held)". Read that line in the next run. **[V that it is not in lanes2]**
- **Each call maps one tile region, per part.** The API takes arrays of regions and ranges ("In a single call to UpdateTileMappings, you can map one or more ranges of resource tiles to one or more ranges of heap tiles", from the UpdateTileMappings page).
  - Batching calls is speed work, so it was not done this round. **[V]**
- **`orch` 8ffc4a9 (merged)** names a cause beside this one: one read-back buffer made per recording slowed every card memory call. That fits the driver calls crawling. This fix is the other half: a slow driver call no longer holds the wire lock. **[I]**

## Task 2: the two halves for the streaming window
**What the game expects:**
- The streaming pool is physical pages seen through two windows: one for the processor, one for the GPU (X-130, X-74, X-76). Its size is the loader's limit, 6,236 MiB on the full profile (X-30, X-289). **[V by the ledger rows]**
- A page enters or leaves the GPU view by `XMemMapPhysicalPages`, and the console's memory is shared. So the bytes the game or DirectStorage write are the bytes the card reads, at once, with no copy and no wait (X-72, X-76). **[V by the ledger rows]**
- The game holds at most the pool's 6,236 MiB of pages behind the window. **[I: the ledger gives the size; whether every page is in the GPU view at once is not read]**

**What the console's driver does (xgs12_10.dll on 8092):**
- `D3d12Resource_Map`: for subresource 0 it writes the resource's base address (`**(res+0x20)`) to `ppData` and returns 0. The range is ignored. There is no wait, no flush and no copy. **[V]**
- The kit header (`d3d12_xs.h`, the `ID3D12Resource::Map` inline) forwards to the function table's `Map`, and its comments say nothing more. **[V]**
- The console's `UpdateTileMappings` is a queue method too (`D3d12GraphicsCommandQueue_UpdateTileMappings` and `D3d12DmaCommandQueue_UpdateTileMappings` → `CTiledResourcePageManager::UpdateTileMappings`). But the game maps its pool with `XMemMapPhysicalPages` (X-72, X-76), not with this call, so the console never pays a queue call where we pay one. **[V for the names; I for the second half]**

**What Direct3D 12 expects of the call we make (cited):**
- **"ID3D12CommandQueue::UpdateTileMappings":**
  - "Use UpdateTileMappings to map the virtual pages of a reserved resource to the physical pages of a heap."
  - "Mappings start off all NULL when a resource is initially created."
  - It is a method of the command queue. I found no sentence stating its order against ExecuteCommandLists on that queue.
  - Ours keeps the order the calls were made in, which is the order the lock gave before. **[V for the quotes; I for the order rule]**
- **"D3D12_TILED_RESOURCES_TIER", Tier 2:** "Reading from NULL-mapped tiles treat that sampled value as zero. Writes to NULL-mapped tiles are discarded." This is our "a tile with no card memory reads zeros". **[V]**
- **"ID3D12Device::CreateReservedResource":** "It creates a resource with virtual memory only, no backing store." **[V]**
- **"Residency" (Direct3D 12):**
  - "If an application doesn't stay within its budget, the process will be intermittently frozen to allow other applications to run and/or the creation APIs will return failure."
  - "Heap creation can be slow; but it is optimized for background thread processing. It's recommended to create heaps on background threads."
  - **[V]**
- **What NVIDIA was seen to do:** with the card in use at 10,125 MB against a budget of 9,029 MB, each UpdateTileMappings went into the kernel (win32u) and took long enough that the tile giving filled the second (table above). **[V by the log; I that the over-budget state is the cause]**

**The mismatch:**
1. The console's page map is free and instant; ours is a driver call that can sit in the kernel. Made under the wire lock, it held up everything that needs the lock. The class fix is below (task 3). **[V]**
2. We hold more card memory than the console's pool: 10,125 MB against its 6,236 MiB.
   - The Residency page says over budget the process is frozen at intervals.
   - Our extras (copies per range, texture tiles beside window tiles for the same bytes, upload chunks) are the suspects.
   - Not fixed this round: it is memory accounting, so a later task.
   - **[I]**

## Task 3: every driver call made while the wire lock is held, and the fix
**Queue calls, now made by the card submitter outside the lock** (`submit.rs`, one thread per card):

| Function | Call |
|---|---|
| `D3dCard::flush` (from wire's flusher, `pass`, `drop_texture`, `map_tiles`, `window_out` and batch fill) | `ExecuteCommandLists` and `Signal` |
| `window_bytes` (via `arrived_at`, `arrived_pages`, `on_pool`, `refill`) | `UpdateTileMappings` |
| `window_out` (`on_pool` unmap) | `UpdateTileMappings` to NULL |
| `map_tiles` (`give_memory`, texture levels) | `UpdateTileMappings`, to heap or to NULL |
| `drop_texture` | `UpdateTileMappings`, whole resource to NULL |
| wire `pass` (the converter's gate) | `Signal(gate)`: queued after the flush, still under the lock; before, it was called right after the lock |

**[V by grep]**
- No copy-queue call is left in stream outside `submit.rs`, and `card.rs` no longer has a queue field.
- The queue calls left in stream are `readback.rs`'s, on the game's direct queue. They come from gfx's map and unmap hooks, which do not hold the wire lock. The rest are processor-side fence `Signal`s, in tests and in wire's fallbacks.

**Order and lifetimes:**
- Calls are queued in the order they were made under the lock, and the submitter makes them in that order. **[V by the code]**
- Each queued call holds its own references (resource, heap, list, fence), so a heap given up or a texture dropped meanwhile outlives the call that names it. **[V]**
- Every retire value (`retire`, `retire_pages`, `retire_small`, `retire_run`) is `self.value + 1`: the next batch, whose Run is queued after the mapping it guards. So "the fence passed the value" still means "the mapping was made". **[V by reading the five push sites]**
- `new_slot` and `reclaim` read the fence only. **[V]**
- The copy fence's last value signalled (`COPY_SIGNALLED`) is set by the submitter.
- The stall report now adds "N calls queued for the card submitter, it is in <kind>". **[V by build; I that it reads well in a stall]**

**Driver calls still under the lock, and why:**
- **Device creations:**
  - `new_slot`: `CreateCommandAllocator` and `CreateCommandList`, made when no slot is free. Also the allocator and list `Reset`, and `Close`, which are CPU-side calls on objects we own.
  - `upload_buffer_now`: `CreateCommittedResource` (UPLOAD, 64 MiB) and `Map`; lanes2 made 158 of them.
  - `heap_of`: `CreateHeap`, the inline fallback; lanes2 made 20 inline against 59 made ahead.
  - `D3dCard::texture`: `CreateCommittedResource3`, `CreateReservedResource2`, `CreatePlacedResource2` and `GetResourceAllocationInfo`.
  - `make_window`: `CreateReservedResource`, once a run.
- **This is a partial class fix, not a justified exception.**
  - None of these calls waits on a queue. But neither did UpdateTileMappings, and it sat in the same kernel path over budget.
  - So these calls can hold the lock in the same way.
  - **Not done:** making uploads and texture resources ahead of time or outside the lock. The heaps are already made ahead, except the inline fallback. **[V that it is not done]**
- **Queries and recording:** `GetCopyableFootprints`, `CheckFeatureSupport`, `fence.GetCompletedValue` (it reads a value and waits on nothing), and `CopyBufferRegion` / `CopyTextureRegion`, which record into our own lists in CPU memory. **[V]**
- **Not a driver call, but under the lock:** `readable()` VirtualQuery, inside `mapped_frame_now` and the "beginning unmap conversions" step.
  - This is the `:665` site that held the lock 178 s in total, at up to 721 ms per second (seconds 300 to 330).
  - It does not block; it is costly. Moving it out is the first item not done. **[V]**

**How long a wait under the lock can last, by design:** the lock is now held only for stream's own bookkeeping, recording, and the device creations above. Nothing under it waits for the card or for the queue. **[V by code reading and the test]**

**What stays slow:** the copies' fence still moves only as fast as the driver makes the queued mappings, and the game's queues wait on that fence (`wait_before_next_submits`). The submitter removes the lock contention, not the driver's cost. **[I]**

## Task 4: the two halves for the processor map of a texture the card writes
**What the game expects (exe, from 8089 decompiles and xscan; rows to add to the ledger below):**
- **lanes1's map:** it is the light grid's job.
  - The chain: `FUN_140978420` → `FUN_140a05900` → `FUN_140a05bc0(&DAT_14ab56020)` → `FUN_140a05ce0`.
  - `FUN_140a05ce0` locks two resources with mode 2 (the lock record's byte +0x3c = 2), at the job's +0x38 (the texture) and +0x28.
  - It then calls the filler `vtbl+0x18` (`FUN_14544ad90`, read from vtable `0x1464705b0` with Ghidra's `read_memory`) and unlocks both. **[V]**
- **No fence on that path:** the four functions above wait on no fence before the lock, and the lock waits on none itself (X-704). The job is picked from a two-entry ring by the frame side (TLS +0x12d8 & 6), so its safety is the game's frame pipelining. **[V: no wait in the chain; I: what keeps the card off the other entry]**
- **The filler overwrites every byte it locked:**
  - `FUN_14544ad90` first runs `memset(texture pointer, 0, +0x74 × +0x70 × +0x6c × 4)`.
  - For the grid made by `FUN_14557b5f0(obj, 32, 32, 36)` (from `FUN_1415e2480`), the fields are +0x6c = 64 (32 is padded to 64), +0x70 = 32, +0x74 = 36. That gives 64 × 32 × 36 × 4 = 294,912 bytes, exactly the range the map asks for (lanes1 lines 44195 and 48667).
  - It then writes grid cells from its own CPU lists, and writes the second resource (+0x28) by index. It reads nothing from either. **[V]**
- **Modes seen across the 17 lock callers** (work/cc/emap): 1 (read) and 2 (write). The Bink planes (X-480) are mode 2 and wholly written. The other mode-2 sites (`FUN_14329a300`, `FUN_14329a8b0`, `FUN_1433a6160`, `FUN_1404f4210`, `FUN_1413363b0`) were not traced to their fillers. **[V for the modes; open for those fillers]**

**What our read-back waited for (`orch`):**
- For every lock of a card-written texture, `texture_read` copied the card bytes back on the game's direct queue, then waited for its own fence. That queue runs in order, so the wait covered all direct-queue work submitted before the map.
- lanes1: the first map took "168399 us on the card" (line 44200). The second (line 48667) waited 10 s behind submission 9251, which never finished, and then failed (lines 53998-53999). The game's render thread stood in that wait at the stall report (line 49682). **[V]**
- **The mismatch:** the game asks for nothing back (it writes every byte) and waits for no fence. We waited for the whole queue. **[V]**

**The fix:**
- **Its risk:** it is applied to every mode-2 caller, but proven for the grid's filler and Bink only. An untraced write lock that fills part of a card-written texture would upload stale bytes over the card's own at the unmap.
- **The tell in a run:** gfx's 'the processor maps the texture at ...' line (the first 16) prints the callers. A chain other than the grid's (`+0x5121894 <- +0xa05d34 <- +0xa0591a`) is unproven. **[I]**
- A mode-2 lock now answers at once: no read-back, no queue touched. Its bytes still go to the card at the unmap through the existing write-back, which does not wait.
- This sits at the one place every map of a card-written texture passes: `readback::texture_read`, gfx's hook from `textures::map`.
- Test: as listed above. **[V]**

**In lanes1 the map is a victim, not the cause:**
- Submission 9251 never finished on the card (lane I2's task). With this fix the render thread passes the map, but the game will next wait on its frame fence behind 9251.
- Removing only the read-back's 10 s limit would have turned the door into a permanent hang in the map. **[I]**

**Not done:**
- Mode 1 (read) locks still read back on the game's direct queue with the 10 s limit: a time limit against RULES. No mode-1 lock of a card-written texture appeared in lanes1 (2 maps, both mode 2). Lanes2 never reached the door, so its 0 is no evidence.
- The right form waits only for what the game's own fence covers: a copy on a queue of our own that waits on nothing, since the game maps after it has seen its fence.
- That needs the Direct3D half proven first, on WARP under the debug layer, so it was not built this round: a texture in a DIRECT_QUEUE layout, used on the game's queue, then copied on a second direct queue once the first queue's fence has passed.
- **[V that it is not done]**

## The debug layer: not on in the new tests
- The two new WARP tests do not turn the debug layer on. stream's tests never have, and `gfx::debug_first` is `pub(crate)`, so they cannot call it.
- That is RULES' fourth point, not met for these two calls. **[V]**
- The exe comment in `readback.rs` names "lane W round 3, row W3-1". Replace it with the ledger id once one is given.

## lib.rs changes, by function
- `crates\stream\src\lib.rs`: `mod submit;` added. Nothing else. **[V]**
- `gfx` is not touched by this lane; the merge brought `orch`'s `passes.rs`. **[V]**

## Proposed ledger rows (the orchestrator assigns the ids)
- **W3-1:** the light grid's write lock.
  - `FUN_140978420` → `FUN_140a05900` → `FUN_140a05bc0(&DAT_14ab56020)` → `FUN_140a05ce0` locks job +0x38 (the 32x32x36 R32_UINT grid texture) and +0x28 with mode 2 (record +0x3c).
  - It calls the filler at producer vtable `0x1464705b0` +0x18 = `FUN_14544ad90`, which runs memset(0) over 64 × 32 × 36 × 4 = 294,912 bytes, then writes cells and indices, then unlocks. No fence on the path.
  - Producers: `FUN_14557b5f0(obj, 32, 32, 36)` × 2. Jobs: `FUN_1435ddb10(&DAT_14ab56020, 0x20, 0x20, 0x24, producers)` in `FUN_1415e2480` (case 2).
  - Verified by 8089 decompiles, Ghidra's read_memory of the vtable, and `xscan --refs 0x14ab56020`.
- **W3-2:** the lock modes at the 17 callers.
  - Mode 1: `FUN_14051aab0`, `FUN_1413a0840`, `FUN_143a07f30`, and `FUN_1404f4210` (one of its three).
  - Mode 2: `FUN_140a05ce0`, `FUN_14329a300`, `FUN_14329a8b0`, `FUN_1433a6160`, `FUN_14442f760` (Bink), `FUN_1404f4210` (two), `FUN_1413363b0`.
  - Passed in by the caller: `FUN_1407063a0`, `FUN_140b96f50`, `FUN_143a01190`, `FUN_1443a4ba0`, `FUN_145121550`, `FUN_14524dab0`, `FUN_1453e6370`.
  - Verified from the decompiles in work/cc/emap.

## For the next run (what to read)
- `stream: microseconds in UpdateTileMappings (the card submitter; no lock held)` and the line `ExecuteCommandLists and Signal` beside it, per second.
- `stream: wire lock waited` and `held`.
  - These should drop by the UpdateTileMappings share.
  - They will not fall to bookkeeping size, because `readable()` (616 to 721 ms/s at seconds 300 to 330) and the device creations are still under the lock.
- The stall report's copy-queue line, now with "N calls queued for the card submitter, it is in ...".
- `stream: write locks of textures the card writes (mode 2): nothing read back, no wait on the card`: it should be about 2 by the door.
- `stream: read-backs of textures the card writes`: expected 0 so far.
- `stream: copy-queue signals the driver refused`: expected 0.

## Addendum: the orchestrator's correction (lanes2's crawl came from resource churn in passes.rs)
Does the log agree? Mostly yes. This is the per-second "giving tiles" meter (texture tile mapping under the wire lock), compared over the two runs:

| | lanes1 (no per-recording buffers) | lanes2 (one read-back buffer per recording) |
|---|---|---|
| Seconds logged | 209 | 294 |
| Texture tiles given | 44,629 | 42,702 |
| Time giving them | 5.54 s | 8.64 s |
| Per tile | **124 µs** | **202 µs** (1.6×) |
| Seconds at 100 ms or more | 13 | 23 |
| Worst second | 309 ms | 1,025 ms (the stall) |
| Wire lock held, in total | 160 s | 248 s |

- **The cost per call rose with the churn.** The same driver call cost 1.6 times as much in lanes2, and its worst seconds were 3 times worse. This agrees with every card memory call being slowed by the buffers being made. **[V for the numbers; I for the cause: the log has no count of passes' buffers]**
- **Over budget alone is not the cause.** lanes1 was over budget too (card in use 10,296 to 10,660 MB against a budget of about 9,100, from second 217 on) and still reached the door. So my task-2 note that the over-budget state slowed UpdateTileMappings is weaker than written. The churn is the better explanation, and the budget is a second, smaller factor. **[V for lanes1's numbers; I for the weighting]**
- **Tasks 2 to 4 stand.** A slow driver call under the wire lock stalled every thread waiting on it. With 8046e3c the call is still slow, but it no longer holds the lock.
- **The render thread's wait in `textures::map` at lanes1's door is not explained by the churn, and was not caused by it.** It was our read-back waiting behind the direct queue, where submission 9251 never finished. Fixed for write locks (task 4).
