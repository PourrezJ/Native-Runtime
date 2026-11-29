# Lane W, round 3d: hand-back (the fences and values the game recycles memory and orders passes on)

**Result:**
- **In ours (sched.rs, the queue signal, fence slots 8, 9 and 12, the ring) there is no case of a reader passing early.** No code is changed.
- Branch `lane3/w-fences` (from `orch` a4821c3) has no commits; there is nothing to apply. No suites were run, since nothing changed.
- Each fence and value below is checked from both halves: what the exe does, and what ours does.
- An independent check on runs 8, 9 and 10 rules out the cell form: every slot-72 value of those runs is in their logs (§2).
- **Still open on the game's side (not settled this round):**
  1. **The submit thread's body.** The consumer of the game's submit ring (`DAT_1475df2a8`) is not found by xrefs: it reaches the ring through a pointer. Ours does not depend on it: the game's lists and its Signal go to the real queue in the order the game calls them, inside those calls, as the console's in-order queue takes them (§2 row 1).
  2. **The allocator of the bad record's buffer.** The dispatch site +0x248cbc1 is in `FUN_14248ca90`, the engine context's indirect dispatch. It reads its arguments from a game buffer object the caller passes (`param_2`: resource at +0x20, offset at +0x14 when flags +0x10 & 0x2040), not from a processor ring. Which allocator owns that buffer, and what it waits for before reuse, depends on the pass that calls it (583/587 in run 10). Not traced this round.
- **The record shape (§3) has two readings.** In every run only x is wrong; y and z are 1, 1 (8, 41 and 6 in run 8). Lane I2's census reads this site's records at record time as [0, 1, 1]: a record left from an earlier frame has that shape too. So the record is either written by its producer from a bad input, or its word 0 alone was written over in reused memory. Open item 2 is what tells them apart.

No game run, nothing pushed. The exe was read through GhidraMCP on 8089 (force_decompile, get_xrefs_to).

Each statement is marked **[V]** (verified) or **[I]** (inferred).

## 1. The game's half: what it waits for before reusing memory

### 1a. The view heap's chunk ring (X-248, X-249, X-251, X-256, X-715)
- **The test:** a chunk is taken again only when its token is −1 or has completed.
  - `FUN_144dad000(token)`: queue byte = token >> 56.
  - Bytes 5 to 10 go to `FUN_142474880`. That is a ring of 64 chained tokens (a token over other tokens); it completes when every token chained before it has completed, in order.
  - Any other byte goes to `FUN_144dad040(entry = [0x1468929d0][byte])`. It keeps a cached completed value at entry+0x18. When the token is past that, it refreshes it through `FUN_144dad090(entry+0x10)`.
  - `FUN_144dad090` is the vtable call +0x40 on that object: **fence slot 8, GetCompletedValue** (−1 traps as device removed).
  - "Done" is `(completed − token) & bit 55 == 0`: the 56-bit counter has wrapped compare.
  - **[V: decompiled]**
- **Where the token comes from:** `FUN_1450bb280` (the queue wrapper's flush).
  - The token is (queue byte at wrapper+8) << 56 | wrapper[4].
  - wrapper[4] is set to wrapper[6] (the next value) at that flush, and wrapper[6] then moves on by 1.
  - The flush hands the lists and that value (`param_10`) to `FUN_1401f6330`. That puts a job on the game's own 0x60-entry submit ring (`DAT_1475df2a8`, 0x48 bytes an entry) for its submit thread.
  - So the token is the value the submit thread signals on that queue, after executing those lists.
  - `FUN_1401f6130` retires the chunks with that queue's token (`FUN_144dacec0(byte, wrapper+0x28)`, then `FUN_141f75eb0`).
  - **[V for the shapes; I that the submit thread's job is ExecuteCommandLists then slot 16 Signal(wrapper[2], value): that thread's body is not decompiled this round]**
- **What the game needs of us:** the queue fence that slot 8 reads must not reach the token before the card has finished every list of that flush.
- **The queue table** `[0x1468929d0]`, by queue byte, is read by `FUN_144dad000`, `FUN_144dace90` and `FUN_144fb0a50`.
  - A null entry means "done at once" or token −1.
  - Entries 1 to 4 are written once in device setup `FUN_142478440` (+0x2478918 … +0x24789b1): one queue wrapper each, made from the queues at [0x1475e7038..0x1475e7050], each step int3-checked. Entry 0 is a static wrapper. `FUN_14248b570` clears them at shutdown.
  - So no queue's entry is null after a setup that passed. **[V: disassembly and xrefs]**
- **ExecuteCommandLists2X** (queue slot 35): the kit's arguments 4 and 5, which ours drops, are `D3D12XBOX_FRAME_PIPELINE_TOKEN Token` and `D3D12XBOX_EXECUTE_COMMAND_LIST_FLAGS Flags` (NONE, NO_SWITCH_BUFFER 1, CHAIN_SEGMENTS 2).
  - None of them signals or waits. **[V: d3d12_xs.h, 21515 and 21673]**
  - The kit's Signal2X (bottom- and top-of-pipe sync parameters) is a queue slot ours does not answer. **[I that the game never calls it: no stop for it is known; not checked this round]**

### 1b. The pass cells (X-721, the flags-0 slot 72 and slot 74)
- **Take:** `FUN_1415de070`, called from `FUN_1415ddfa0`, which makes the object.
  - It pops the 128-slot free list (head `DAT_1475e7290`, next words `DAT_1475e7090`). More than 127 traps.
  - It zeroes the slot (`DAT_1475e6ef8 + 8·slot`) and puts its address at obj+0x50.
- **Release:** `FUN_1424892d0`, called from `FUN_1424892b0` and `FUN_1424957a0`, which many destructors call. It pushes the slot back at the head: last in, first out.
- **The values:** the writers put the frame number (X-721). The waiters wait for obj+0x50 >= [0x14a9437ac], the frame number when they record.
- So a slot taken again in a later frame waits for a larger value.
- **[V: decompiled; when the destructors run relative to the card is not read: I]**

### 1c. The frame gate (X-442, X-551)
- The processor writes the counter after its arena flush job. The card waits for it at slot 74 (flags 1). No list writes it.
- **[V, earlier rounds]**

### 1d. The processor's waits (X-458..X-461, X-470)
- The processor waits only through fence slot 12's cell (read, MWAITX) and slot 8.
- The game has no queue Wait slot: slot 74 is the only card-side wait.
- **[V, X-470]**

### 1e. Command allocators
- They are reset by the game when that allocator's submission token has completed (the same tokens as 1a).
- **[I: the allocator reset site is not read this round]**

## 2. Our half: can each value read as reached before the card has finished what the console would have?

| Value | Ours | Early? |
|---|---|---|
| A queue's game fence (slot 16), read by slot 8 and slot 12 (the chunk ring's and allocators' test) | `queue_signal` goes to the real queue at once. Every PC list of a game submission, cut parts included, went to that queue in `sched::run`, inside the game's ExecuteCommandLists, before the game's Signal call returns to it. A part behind a cell wait is behind a queue Wait on the same queue, so the Signal waits for it too. Slot 8 is the real GetCompletedValue; slot 12's cell is written by our thread from the real GetCompletedValue. | No **[V by the code]** |
| A list cut into several PC lists | The game's queue signal is after the last part on one queue (above). `mem::ring_flush(fence, signalled + 1)` is gfx's own queue fence after the whole submission, and the ring is off unless `VICTORY_MEM_RING=1`. | No **[V]** |
| A pass cell's fence (slot 72 → slot 74) | `signal_cell` signals it on the writer's queue after the ExecuteCommandLists of the parts before the write. The waiter's queue Waits before the part after the wait. Waits issued earlier on the old fence are unaffected. | No **[V]** |
| "Already true at submit" from bytes (`bytes(at) >= value`) | The bytes are the game's slot: zeroed at take; written by `deliver_stamps` only once gfx's own queue fence has passed the writing submission (late, never early); or written by the processor itself (the frame gate). A stale byte from an older use is an older frame number, below every new wait. | No **[V by the code; see the check below]** |
| `cpu_cells` (processor signals of cells no list writes yet) | It signals only cells no writer was submitted for, from their bytes, under the same rules as the row above. | No **[V]** |
| A list submitted again without a reset | Its parts are kept, so the writes signal again. `ran_before` waits for its last run (Direct3D runs a list once at a time). Its slot 72 values reach memory at its first run only; the fence carries the later ones. | No **[V]** |
| The swap at reset | A PC list still on the card is swapped for a closed one that has finished. The pool hands out only lists whose last run is done. The game list's allocator is the game's, and the game resets it on its own token (1e). | No **[V]** |
| A compute list that waits on a cell and reads a buffer the direct queue's later part writes | No order between them on the console either: the cell orders only the work before the write. | The same as the console **[V by the kit's meaning of slot 72/74]** |

**The one form in which ours would differ from the console (not seen):**
- Suppose a slot is released and taken again **within one frame**, after the card has written the first use's value.
- The console's take zeroes it, so the second waiter waits for its own writer.
- Our cell fence already holds that frame number, so the second waiter would pass before its writer.

**Checked against runs 8, 9 and 10:**
- gfx logs every slot 72 flags-0 value (`gfx: value V to AT recorded on list`, first 600).
- Those runs have 98, 502 and 308, all of them, over frames 4261–4264, 4564–4583 and 4260–4271.
- No (frame, cell) pair appears twice, and no cell was written lower (`written V after`).
- About 25 cells a frame, each its own slot.
- So this form did not occur in any of the three stalls. **[V: counts from the logs]**

**Also from run 10's counters:**
- 275 queue waits on cells against 308 cell signals by queues: the pass-cell waits became queue waits.
- 4,301 waits already true at submit against 4,267 presents: about one a present, which is the frame gate's wait.
- **[V: counts; I that the 4,301 are the gate's]**

If it is wanted anyway, the console's form is a hook after `FUN_1415de070` in `FUN_1415ddfa0` (obj+0x50 is the cell): a new fence for that cell at 0. I did not build it; it is not needed by these runs.

## 3. The stall reports, read

**Run 10:**
- Direct queue: signalled 8673, done 8657. The card is stuck in signal 8658, `game list 80`.
- Its last 36 calls:
  - pipeline 579, dispatch 320×180;
  - pipeline 581, dispatch 320×180;
  - pipeline 583, dispatch 1×1×1, constants [1, 0, 0, 0];
  - pipeline 587, ExecuteIndirect Dispatch (at most 1) at +0x1a889fd0: **[3197737370, 1, 1]**, HUGE (x = 0xBE99999A, the float −0.3);
  - then 583 again, 584 indirect, 923 dispatch 40×23.
- The card is "past mark 4 of 7, in or after pipeline 587, 1 dispatch of 0 groups".
- Every cell wait in the cells line is for 4271 with its writer named and not yet run. Those are behind the stuck list, not ahead of it.

**Run 9:**
- Pipeline 257, call 72 of 142, at +0x4b43fde0: **[872429664, 1, 1]**, then [872460080, 1, 1] in the later reports.
- The cells line has waits for 4581–4583 with writers named, again behind the stuck list.

**Run 8:**
- Pipeline 384, call 110 of 190, at +0x59c70e80: **[134215680, 8, 1]**, plus calls 109 and 104 with x 134215680 (0x07FFF000) and y 41 and 6.

**Read, two ways:**
- **(a) The producer computes x from a bad input.** 583 in run 10 is a 1×1×1 dispatch right before the read. Run 8's 0x07FFF000 is 0xFFFE0000 >> 5, a negative count divided into groups.
- **(b) Only word 0 was written over.** Run 10's x is a float, which fits other data landing on the record's first word, and y, z = 1, 1 would be left from an earlier frame (the census reads [0, 1, 1] at record time).
- Which one it is needs the record buffer's owner (open item 2) or the watch in §4. **[I]**

## 4. Where this points (not my lane's code)
Reading (b) points at the owner of the record's buffer and what it waits for before reuse (open item 2). Reading (a) points here:
- The producer reads a count or a value that the 320×180 passes before it (579, 581 in run 10) write or should have cleared.
- Those are in **the same list**, on one queue. No fence or cell orders them: barriers do.
- The stall trace does not log barriers: `trace::What` has no barrier kind, and of 17,000 traced calls none is a slot 26 or 146. **[V]**
- So whether the game's barriers between 581 → 583 → 587 reached the PC list is not in these logs.
  - gfx passes enhanced buffer barriers through as given (ty 2, `list_enhanced_barriers`).
  - The kit has SYNC_EXECUTE_INDIRECT/ACCESS_INDIRECT_ARGUMENT for the last step.
  - `states.rs` does not see UAV writes through tables.
- **[I]**

**For the next run (what to read):**
- The stall trace with barriers in it (slots 26 and 146, with sync, access and resource) for the stuck list. Lane I2's trace: add `What::Barrier` at the two barrier entries.
- `VICTORY_WATCH_PROGRAM` on the producer (583, 257, 384: one per run) to print its table entries' addresses. Then which of the list's earlier passes wrote the address it reads, and with what barrier between.

## Files read
- ours: `gfx/src/sched.rs` (all), `gfx/src/lib.rs` (submit, queue_signal, fence slots 8, 9 and 12, slot 72 and slot 74, enhanced barriers), `mem/src/ring.rs`, `gfx/src/indirect.rs`, `gfx/src/states.rs` (head).
- kit: d3d12_xs.h (ExecuteCommandLists2X, Signal2X, the execute flags).
- exe: `FUN_14248ca90` (the dispatch site), `FUN_142478440` (+0x24788b6…+0x24789e9), `FUN_145eb1e50`, `FUN_144fb0a50`, `FUN_145eb2a00`, `FUN_1450bb250`, `FUN_145335cc0`, `FUN_144dad000`, `FUN_142474880`, `FUN_144dad040`, `FUN_144dad090`, `FUN_144dacec0`, `FUN_144dace90`, `FUN_1401f6130`, `FUN_1450bb280`, `FUN_1401f6330`, `FUN_1415de070`, `FUN_1415ddfa0`, `FUN_1424892d0`, `FUN_1424892b0`, `FUN_1424957a0`.
- logs: `run10.log` (stall at lines 41557–60291), `run9.log`, `run8.log`, `run9.indirect.tsv`.
