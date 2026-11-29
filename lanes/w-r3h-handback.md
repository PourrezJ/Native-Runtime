# Lane W, round 3h: hand-back (the world's 10–12 s frames: who waits for whom)

**Result:**
- **Run 16's frames wait on the game's render thread, and that thread is in our code:** the chunk-retirement hook `gfx::views::chunk_retired`, inside a Windows VirtualQuery, in **all six** stall reports.
- **The card waits for the processor, not the other way round.** At every stall the direct queue has finished all it was given (signalled = done). The compute queues sit at cell waits for the next frame, whose writer is the direct queue's next work, not yet recorded.
- **No game time-out expires each frame.** The frames are 12.47, 12.03, 11.27 and 10.17 s apart (seconds 139, 151, 162, 172), not a fixed period. The 2 s and 1 s timers are idle workers and background loops, the same while loading.
- **The fix by class:**
  - The hook's reads of the game's records and fence table checked readability with a VirtualQuery **every time**. Now each 4 KiB page is checked once.
  - A sweep's token test went through the game's slot 8 entry, which also runs `deliver_all` per pending record. Now it reads the real fence's value.
  - The hook is now metered as ours and its calls counted, so run 17 gives the number.
- **Branch `lane3/w-frames`** (from `orch` b50e2e3):
  - `12c871c`: the fix and its test;
  - `9aaee6d`: the meter and counter.
  - gfx `ok. 68 passed; 0 failed; 8 ignored` (×3). `cargo build --profile diag -p app`: Finished.
- No game run, nothing pushed, cargo at idle priority.

Each statement is marked **[V]** (verified) or **[I]** (inferred).

## 1. The card: which cells the long waits are on
At each "STALL no present" report (lines 33400, 38252, 42325, 46712, 50764 and 64409):
- **The direct queue is finished:** queue 0 type 0 signalled 3940/3940, 3952/3952, 3964/3964, 3977/3977 done.
- **The compute queues have one submission each at a pass cell:**
  - 38252: "queue 2 waits for 1967; written by queue 0 with 1966";
  - 42325: "queue 3 waits for 1968; written by queue 0 with 1967".
  - The writer of the waited value is the direct queue's work of the next frame, not yet submitted.
  - Once (33400) a compute queue waited on the frame gate (reads 0, waits for 1966: the processor's flush job writes it).
- So the passes.tsv interval "(at a memory wait or value write)" and the compute submissions' 4.8 and 5.2 s are compute lists submitted ahead, waiting for the processor's next frame. They are not slow card work.
- "card ms" 25–32 s a frame (labels card 1) counts that waiting.
- **[V: the stall lines; I that passes.tsv's 100,706 ms are these waits: the file was not opened this round]**

## 2. The processor: what the game's threads do in those 12 s
**Report 42325, all threads grouped by their top frames:**
- Every game thread is in a wait except one:
  - the job workers' events made at +0x1ad0e0f and +0x43c3945 (15, 11 and 8 threads);
  - semaphores made at +0x166245a, 4 of them with 2,000 ms time-outs that expire every 2 s and start again;
  - the sleepers.
- **The one exception is thread 38660:** `gfx::views::chunk_retired`, then `ring::Chunks::retired`, then `sweep`, then `takes` or `fence_of`, then `crate::readable`, then KERNELBASE VirtualQuery, then the NtQueryVirtualMemory stub (ntdll+0x166844).
- **[V]**

**Thread 38660 in all six reports, the same chain each time:**
- Ours: `chunk_retired` → `hooks_after` → `victory_hook_common`.
- The game's: +0x2a447d → +0x43c3d6e → +0x23cf4f2 → +0x23cf2d3 → +0x23cf104 → +0x2215eca (once also through +0x607a3 → +0x2474ff4 → +0x2a438e).
- The leaf is always VirtualQuery, from `takes`, `fence_of`, or `chunk_retired`'s walk. **[V]**

**What that thread is, from the exe:**
- +0x43c3d6e is in `FUN_1443c38a0`, **the game's render thread loop**. It starts the "Subrender:%02u" jobs, then takes render packets from a 128-entry ring at `param_1+0x50`.
- The packet's function `FUN_1402a42d0`, for each context in its list (`param_1[0xb]`):
  - flushes queue 0's wrapper when needed (`FUN_1450bb280(0x1475e0e98)`);
  - takes a slot of the count at `[0x1475e5ed8]` (when none is free it flushes and waits in `FUN_140006180` for the submit thread);
  - then retires the context's chunks: `FUN_1424749d0` at +0x2a4478, **our hook**.
- So the hook runs on the render thread **once per context of every packet**, on the frame's critical path.
- **[V: decompiled `FUN_1443c38a0`, `FUN_1402a42d0`; I that the workers' waits are on this thread: who signals the events made at +0x1ad0e0f and +0x5b55745 is not read]**

**Why the hook was slow:** each call made one VirtualQuery per word read (`views::read` called `crate::readable`):
- 3 or 4 per record walked;
- 1 per pending record's take count;
- 2 more per pending token, for the fence table entry and its fence.
- Then each token test was the game's slot 8 entry (`fence_completed`), which runs `deliver_all` (every queue's values and copies out).
- VirtualQuery takes the process's address-space lock. mem's maps and unmaps (68,000-odd pages), stream's readability checks (134 ms of them in second 162) and the driver's compiler threads allocating all take it too. So each query waits its turn.
- **[V for the calls in the code; I for the contention: the time per query is not measured]**
- Run 16's ring counts are small (1,296 retirements; 2,594 records walked; no take that waited). So the cost is per call, times the calls: one per context per packet. There was no count of calls, so the number of calls is **not known**. That is what `9aaee6d` adds.

**The other loads seen:**
- NVIDIA's compiler threads (nvgpucomp64, under D3D12Core's thread pool) are busy in 2 of the 6 reports (33400, 38252): pipelines being compiled.
- Stream's wire lock was waited for 5.5, 2.4 and 1.7 s of thread time per frame (seconds 151, 162, 172), against 0.55, 0.32 and 0.26 s held.
- Both are spread over threads and are not on the render thread in these samples. **[V: the counts and stacks]**

**Time-outs and sleeps:**
- +0x3da3da9 (61 calls, about 16 ms each), +0x25a595c (66), +0x43ae2ad (188) and +0x2215b0b (1 s) sleep the same while loading. They are background loops.
- +0x3da3da9 is neither of the chunk pool pop's callers (+0x4e9b49c, +0x50b898c), so it is not X-715's refill sleep.
- The 2 s semaphore time-outs are workers polling.
- **No 10 s period:** the frames are not 10 s apart, and no wait line shows a 10 s time-out.
- **[V: the sleeps and wait lines; I for "background"]**

## 3. The fix (`12c871c`, `9aaee6d`, gfx `views.rs`)
- **`read`:** the records (one fixed pool, X-715) and the fence table with its wrappers (made at device setup) live as long as the device.
  - Each 4 KiB page is asked of Windows once and remembered; an unreadable page is not remembered.
  - Counted: `gfx: pages of the game's chunk records and fence table checked readable (once a page)`.
  - Known pages are never dropped (a `ponytail:` comment: drop them at device release if one comes before exit).
- **`GameTokens::done`:** the real fence's `GetCompletedValue`, not the game's slot 8 entry.
- **`chunk_retired`:** `ours_at(118, "chunk_retired")`, so its time counts as ours (gfx). Counted: `gfx: retirement hook calls (gfx_chunk_retired, on the game's render thread)`.
- **Test `views::retire_tests::a_records_page_is_remembered_readable_after_its_first_check`:** a page is remembered after its first check and read from then on; an address below 64 KiB is refused and not remembered.
  - It does not prove the second read skips the query: the check is not injected.
  - The new `done` path is not run by any test. **[V for what they test]**

## 4. For run 17 (what to read)
- The frame lines in the world: "issuing" against "ours". The hook's time now lands in "ours".
- With `VICTORY_CALL_COSTS=1`: `chunk_retired`'s calls and microseconds a call.
- `gfx: retirement hook calls` per frame.
- The STALL report's thread stacks, if frames are still over 8 s: is 38660 still in `chunk_retired`?
- If frames stay long and the render thread now sits in `FUN_140006180` at +0x2a440b..+0x2a4451 (its slot count `[0x1475e5ed8]`), it waits for the game's submit thread, which runs our ExecuteCommandLists (`sched::run`, `ran_before`). That would be the next lead.
- **Queue byte 0:** run 16 logged once that byte 0's fence is "no fence the game signals through a queue". The counter for such tokens is 4 for the whole run, so a few, not all, were left unread.
