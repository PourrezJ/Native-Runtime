# Lane W, round 3k: hand-back (the wire lock's game half; rows G and L)

**Result:**
- **Branch `lane3/w-describe`** (from orch `1fed9d6`), commit `58c6e2d`. Files: `crates/stream/src/card.rs`, `crates/stream/src/wire.rs`.
  - stream `ok. 83 passed; 0 failed; 2 ignored`. `cargo build --profile diag -p app`: Finished. gfx is unchanged.
- **A game thread's texture description no longer makes the card texture under the wire lock.**
  - Under the lock it asks what is needed (`texture_premake`).
  - It makes the reserved or committed texture outside (`PreMake::make`).
  - It takes the lock again to install it (`texture_with`).
  - A description with nothing to do (the texture is already there) takes the lock once, as before.
- **A send's worker makes the tile heap its levels need** (in `Plan::make`, without the lock), and the finish adds it before the levels get memory. So no heap is made inline under the lock on that path.
- **Both new tests fail with the old order** (both runs made). **[V]**
- No game run, nothing pushed; cargo ran only with no `scratch\port\CARD-RUN`, at idle priority.

Each statement is marked **[V]** (verified) or **[I]** (inferred).

## 1. The texture description (run 17's old :436: held 13.8 s over 109,761 takes)
- **Under the lock, `texture_premake(va, desc)`:**
  - **Nothing:** the same texture or a sub-chain of it is already at the address. The lock is let go and nothing more happens.
  - **Here:** all of it under the lock, as before. This covers:
    - a target, depth or shader-written description (`give_way`, from round 3j);
    - a small texture, placed at 4 KiB in a shared heap (it takes a run of that heap's; a placed resource makes no memory);
    - before the device, address 0, or outside the window.
  - **Make:** otherwise, the card description (`card_desc`, shared with `texture`) and its kind. Reserved means one slice, 2D, not small; otherwise committed.
- **Outside the lock:** `PreMake::make` runs CreateReservedResource2 or CreateCommittedResource3.
  - Metered: "stream: microseconds making card textures of descriptions (outside the wire lock)".
- **Under the lock again:** `texture_with` runs every check of `texture` once more.
  - It uses the premade texture only if it is the one wanted now: the same card description, not small, and the same kind.
  - Otherwise the premade texture is let go, unused (never on a list) and counted: "card textures made without the wire lock and not used". The texture is then made there, as before.
  - Counted when used: "card textures of a texture description made without the wire lock".
  - A committed premade enters mem's ledger only when used. **[V by code]**
- **What two threads describing the same address at once do:** both may make a texture. The first to retake the lock installs its texture; the second finds "the same texture" and returns, and its premade goes unused. Correct, at the cost of one extra creation. **[V by code]**
- **Test `wire::tests::a_texture_description_makes_its_card_texture_without_the_wire_lock`:**
  - A description on a thread named "held premake" is held inside `PreMake::make` (a test hook standing in for the driver).
  - Another thread takes the wire lock and gets it.
  - Let go, the 1024×1024 RGBA8 texture is the address's home.
  - With the creation moved back under the lock, it fails: "the wire lock was held through the texture's creation".

## 2. Tile heaps made inline (run 17: 40; run 19: 44)
- **`plan()` counts the tiles the send's levels still need (`tiles_needed`):** each standard level without memory, plus the packed levels once if they have none (the same rule as `give_memory_now`).
  - When that is more than the free tiles, `Plan::make` makes a heap of `chunk_for(need - free)` tiles on the worker, without the lock (`What::Levels.heap`; counter "tile heaps made by a send's worker without the wire lock").
  - `finish` adds it (`add_heap`) before `finish_levels`.
- **Concurrent plans may both make one:** the allocator grows, and the spare is used by later sends. **[V by code]**
- **Test `card::tests::a_sends_worker_makes_the_tile_heap_its_levels_need`:**
  - A reserved 1024×1024 texture with no tile heap yet.
  - `begin` (plan plus make) returns a job carrying the heap, and no heap is made under the lock.
  - After `finish`, exactly one heap: the worker's.
  - With `heap_tiles` forced off, it fails: "the worker made the heap".
- **Not covered:**
  - Window tiles (`page_run`, at a DirectStorage arrival or map event): still inline when the window's heaps run out between the flusher's makes ahead. Each is one tile, so made ahead below half a heap.
  - Small-texture heaps.
  - **The next step:** the same plan-time count for window copies. **[I: the count of inline window heaps is not split out]**

## 3. Rows G and L
- **G (C21):** answered in w-r3i.
  - The 24 cuts' homes all end on 64 KiB boundaries, and the cut line had no address. `1b25f57` added the address and mem's description of it, and that change is in orch since w-r3j.
  - **Run 22's lines "gfx: a buffer view of N bytes at A over a home that holds M (byte X of it); …" name the region:** then the fix is either a whole card home for that region or contiguous placement of its pages. Send me those lines.
  - Confirmed this round: window buffers are served by the window copy (`send` returns at "BUFFER_BY_WINDOW" for a non-texture range in the window). **[V: card.rs `send`]**
- **L (dropped sends):** answered in w-r3i, unchanged. A send is dropped only when a later send of the range, a free (the tile left the GPU view; `Pool::map` sends again when it returns with its bytes) or a texture replacement moved its ticket. So a dropped send is never the last write of a range the game can read. **[V by code]**

## 4. For the next run (with `58c6e2d`), read
- "wire lock at" the texture-description site: its held ms against run 17's 13.8 s.
- "card textures of a texture description made without the wire lock" against "… not used".
- "tile heaps made by a send's worker" against "tile heaps made inline, under the wire lock".
- The micro-second meter of descriptions' textures made outside the lock.

## 5. Your question: can the game's processor see a slot-72 value, a fence or a ring token as passed before the card has run the lists before it?
**No path of ours delivers early. One console form would, but it does not occur in run 22.**

**The memory cell (the u64 the processor reads) is not written when sched signals the cell's fence.**
- It is written later, by `deliver_stamps`.
- The value is kept on the list's stamp page (`list_timestamp_to`, flags 0). At the submit, the page moves to the queue keyed by **that submission's own signal value**.
- It is written to the game's address only when that queue's fence has completed that value, so after the whole submission, not just the work before the slot-72 point.
- `deliver_stamps` runs at each submit and before the game is told a fence passed (slots 8, 9, 12, `deliver_all`).
- **So the memory cell is late, never early. [V: gfx lib.rs `list_timestamp_to`, the submit's `stamp_pages` move, `deliver_stamps`]**

**The cell's PC fence** (what another queue's slot 74 waits on) is signalled by the writer's queue right after the ExecuteCommandLists of the parts before the write (`sched::run` → `signal_cell`). **[V]**

**A wait passes at submit with no queue wait only when one of these already reads past the waited value:**
- the fence (signalled after the writer's work);
- the bytes, which only `deliver_stamps` writes (after completion), or the processor for the frame gate. **[V: `wait_cell`]**

**The game's fences (slot 16):**
- `queue_signal` goes to the real queue at once.
- Every PC list of a game submission, cut parts included, was given to that queue inside the game's ExecuteCommandLists, before the game's Signal. A part behind a cell wait is behind a queue Wait on the same queue.
- Slot 8 is the real GetCompletedValue. **[V, as in w-r3d §2]**

**Ring tokens:** the retirement hook reads the real fence's GetCompletedValue (`GameTokens::done`, round 3h). The game's token is the value its submit thread signals. **[V]**

**The one form that would deliver early: a pass slot (X-721) freed and taken again within one frame.**
- The console's take zeroes the slot, so the second waiter waits for its own writer.
- Our cell fence already holds that frame's number and cannot go down, so the second waiter's queue Wait passes before its writer runs. That would read data the second writer had not yet made, which would be your garbage indirect sizes.
- **Checked in run 22:** all 441 slot-72 values of the run are logged (frames 2054–2070; the counter is also 441, so none is missing).
  - No (frame, cell) pair appears twice.
  - No cell was written lower ("written V after": 0 lines).
- So this form did not happen in run 22. **[V: counts from `run22.log`]**
- If a later run shows a pair twice, the fix is a hook after the take (`FUN_1415de070` in `FUN_1415ddfa0`; obj+0x50 is the cell) giving that cell a new fence at 0.

**Run 22's cell counters agree:**
- 441 values recorded, 441 cell fences signalled by queues, 406 delivered to memory by the end (the last frames' still pending).
- 384 queue waits on cells.
- 2,124 waits already true at submit, about one a present: the frame gate.
- 2,066 recordings run again without a reset. Their slot-72 values reach memory at the first run only, which is the value the console's memory already holds.

**So, for the four families of garbage sizes:** a reuse of per-frame record buffers under the card would need the game to judge "done" by one of the values above, and none reads done early. Look instead at what the indirect records are **read from**: a home or copy taken at the wrong moment, or a re-executed recording reading memory the console reads fresh. Lane I2's rows. **[I]**

## 6. The wire lock in run 22 (orch 1fed9d6, w-lock in; e7b9bb8 line numbers)

| Site | Takes | Held | Others waited |
|---|---|---|---|
| :476 texture describe (game) | 109,513 | 12,680 ms | 1,799 ms |
| :549 convert plan (task) | 129,628 | 422 ms | 38,438 ms |
| :565 convert finish (task) | 120,472 | 2,942 ms | 36,189 ms |
| :575 convert_page plan (task) | 65,836 | 76 ms | 11,342 ms |
| :585 convert_page finish (task) | 64,827 | 716 ms | 10,129 ms |
| :801 arrived_at (DirectStorage) | 47,930 | 371 ms | 9,356 ms |
| :822 arrived_pages (DirectStorage) | 41,124 | 508 ms | 11,595 ms |
| :438 map events (game) | 139,458 | 414 ms | 821 ms |
| :462 buffer describe (game) | 90,751 | 282 ms | 858 ms |
| :313 flush step | 10,914 | 237 ms | 4,463 ms |

**Read against run 17 (the same sites before w-lock):**
- Convert plan held 14,797 → 422 ms.
- convert_page plan held 7,137 → 76 ms.
- **The game's sites now wait little:** texture describe 24.9 s → 1.8 s; map events 5.2 s → 0.8 s.
- The arrivals still wait 9–12 s.
- The tasks' "waited" is mostly at their own gate, which is where it is meant to be.
- **The biggest holder is now the game's own texture describe** (12.7 s held). That is what `58c6e2d` takes out.
- **[V: `run22.log`'s "wire lock at" lines; I that the waits at the task sites are gate waits: the line does not split them]**
