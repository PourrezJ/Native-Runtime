# The game's DirectStorage batch: status and flush order (lane A; ledger X-707; load-waits.md row 9)

The game's device "fiDeviceDirectStorage". Its batch object, magic "sdsm" (0x6d736473), is made by `FUN_1428c9460`. Its methods are in the table at 0x1462fc760.

## One batch = one queue + one status array of one entry
`FUN_1428c9460(owner, n, track_ids, priority_kind, source_kind)` sets up the batch.
- +0x30: `CreateStatusArray(1, "fiDeviceDirectStorage", IID 0x1462fc7e8)`. **Capacity 1: only index 0 is ever used.**
- +0x18: `CreateQueue1(desc, IID 0x1462fc7f8)`. The desc it passes:
  - SourceType = (source_kind != 0), so 0 is file and 1 is memory.
  - Capacity = n + 0x3f.
  - Priority = 2 when priority_kind == 2 or source_kind == 1, otherwise (priority_kind == 1).
  - Name "fiDeviceDirectStorage", last field 1.
  - **If the queue's HRESULT is < 0, the game traps (int3 at 0x1428c95ce).**
- +100: the number of requests enqueued since the last submit. +0x78: the "submitted" byte. +0x20..+0x28: ids to finish when the batch settles. +0x6c/+0x70: ids whose reference counts are held while the batch is in flight.

## Enqueue
- `FUN_1428c9680` enqueues one request (`FUN_1428c9960`, queue slot 3 EnqueueRequest) and adds 1 to +100.
- `FUN_1428c9730` enqueues a run (`FUN_144ffd520`) and adds the number it enqueued to +100.
- Both also push the request's target id onto +0x20 when it has one.
- Request options are (memory source ? 0x400000 : 0) | (codec kind 3 ? 1 : 0).

## Submit (`FUN_1400e88f0`, table slot 6)
1. `FUN_140f2c460(batch+0x38)`: **the pending page mappings of the destinations are committed first.** This was corrected after a full read; it is not a request flush.
   - `XMemMapPhysicalPagesScatter` over the pages queued at +0x38 (through `FUN_1428c9910` / `FUN_1450143f0` / `FUN_144f8ec10`). It **traps** (int3) if that returns 0.
   - Then slot 31 on the object at [0x1471bfce8] with (count, ranges, flags). On a command queue, slot 31 is CopyPageMappingsBatchX: the GPU side of the same mappings. That the object is a command queue is inferred.
   - It enqueues no request and does not change +100.
2. **Only if +100 != 0:**
   - each id in +0x70 gets +1 (`FUN_144f65910(id, 1)`);
   - **EnqueueStatus(status, 0)** (queue slot 4);
   - +100 is incremented again;
   - **Submit()** (queue slot 6).
3. +0x78 = 1 (submitted), **also when nothing was enqueued**.

## Settle: two readers of the same status entry
- **Poll `FUN_144f65820`** (slot 10; also through `FUN_144f657a0`):
  - Returns 0 unless +0x78 == 1.
  - If +100 != 0 and **IsComplete(0)** (status slot 3) is false, it returns 0.
  - Otherwise it releases the held ids (`FUN_144f65910(id, 0)`), runs `FUN_144f658c0(id)` on each +0x20 entry (the id's finish, under lock 0x1471bfad8), clears the lists, sets +100 = 0 and returns 1. **It leaves +0x78 at 1.**
- **Wait `FUN_1400e8960`** (slot 7):
  - `loop { if +0x78 == 1 && (+100 == 0 || IsComplete(0)) { settle as above; +0x78 = 0; return } Sleep(1) }`.
  - **It has no limit.** If the batch is never submitted, or IsComplete(0) never turns true, the thread sleeps forever: a hang, not a trap.

## What our queue must do (stream::dstorage)
1. **IsComplete(0) goes false at EnqueueStatus, not at Submit.** It goes true only when every request enqueued on **that queue** before the EnqueueStatus has finished, including requests from earlier batches.
0. **Before that, the destinations' pages are mapped** (step 1 of Submit): xmem's XMemMapPhysicalPagesScatter (lane B) must succeed or the game traps, and the queue's CopyPageMappingsBatchX must make the same pages visible to the card.
2. **The same index 0 is re-enqueued every batch.** A completion left over from the previous batch must not satisfy the new one. The new EnqueueStatus replaces the old state.
3. **A failed request must still complete.** The game never calls GetHResult on this array (no status slot 4 call in either reader). A request that fails silently, or is dropped, leaves IsComplete(0) false forever: the poll keeps returning 0, the wait hangs, and the streaming entries stay in state 5, which is rows 4, 6 and 7 of load-waits.md.
4. **The queue must be created.** A failing CreateQueue1 traps at 0x1428c95ce.
5. **The status must be written in queue order.** A later batch's status can complete only after an earlier one (one queue, FIFO), as the console's queue writes them.
