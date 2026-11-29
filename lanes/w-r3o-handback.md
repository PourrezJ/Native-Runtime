# Lane W, round 3o: hand-back (the placeholder move's window; the UAV format check; runs 35 and 36's door)

**Result:**
- **Branch `lane3/w-r3o`** (from orch `adac9d3`): `937576b` (the work), `6092005` (orch `21c960d` merged), `fa46d36` (the two follow-ups below). GATE
- **Your decision first:** I marked two mem tests **run-alone** (`#[ignore]`, each with its run line), and one of them, `the_card_reads_game_addresses_at_their_homes`, is orch's own test, not mine.
  - At orch's tip with w-r3o, mem's parallel suite still aborted: **5 runs in 30** (13 in 40 before the narrowing).
  - The window left is `CreateHeap` itself (below). In a parallel suite a harness thread's stack can take the freed range there.
  - Alone, both pass (GATE). If you would rather keep orch's test in the suite and accept the rate, revert that one line.
- **gfx's suite fails in parallel on orch itself, 2 runs in 15** (orch `21c960d` plus the inert PIX switch, w-r3q's worktree). So the gfx stops at the w-r3o tip (3 in 8) are not w-r3o's **[V]**.
  - With `--nocapture` they were `tests.rs:702` (a retired list's references), `:3023` and `:3307` (`the_worlds_calls_run_through_our_tables_on_warp`).
  - One more kind is fixed in `fa46d36`: memdir's two tests made a WARP device without `debug_first`, so the debug layer turned on by another test reset it (`DXGI_ERROR_DEVICE_RESET` in five tests at once, 1 suite in 8).
- **(1) The placeholder move's window is narrowed, not closed: the class cannot be closed inside `to_upload` (§1).**
  - **What took the range, now named [V: a probe at the miss]:** the taker is a **new thread's stack**. The range held a 2 MiB private reservation with its top 32 KiB committed.
  - **Why it got there:** the fence reserved every other hole of the piece's size while the piece itself was free, so the freed piece was the lowest hole any smaller allocation fitted.
  - **The fix:** the fence now goes up while the piece is still mem's own placeholder, the piece is freed only for `CreateHeap`, and it is taken back before the fences come down.
  - **The test** (`an_allocation_while_the_fence_walks_does_not_take_the_piece`): an allocation made while the fence walks lands outside the piece. It is deterministic, through a thread-tied hook, and run alone.
  - **What the narrowing does not do:** it does not end the suite's abort. The rate fell from 13 in 40 to 5 in 30, not a clear difference at these counts (33% and 17%) **[V: counts]**.
  - **The ceiling:** an allocation made during `CreateHeap` itself can still take the piece. On the card the first fenced heap waits 15–25 s inside it.
  - **The class fix** is placement before the game holds the range. For the placeholder area that means its whole span on the card, which does not alias (§1). That is your decision; I have not built it.
- **Form (b)'s boot wait in run 27 (52.2 s to the first present against 6.6 s in run 28), and where the time goes (§2):**
  - **25.3 s** before main: the driver's one-time wait at the first fenced heap (the write-only pool's placement).
  - **About 18 s** in the load: stream's zlib decode ran 292 s of worker time for 275 MB, against 1.5 s in run 28. The cause is likely that it decodes into write-combined card memory, and its back-references read that memory uncached.
  - **About 2 s** more of device setup.
- **(2) The UAV path's first making now checks the format,** like the SRV path (`format_fits` in the null rule). Test `an_unordered_view_outside_its_textures_class_is_null`, under the debug layer (§3).
- **(3) Runs 35 and 36's slower door is the game's own pipeline asks, gated by the warm-up, not stream (§4).**
  - Stream's arrivals equal the requests enqueued at every sample.
  - The game enqueues its next batch only after its pipeline asks advance. Run 36's requests sat at 9,767 from 20 s to 60 s, and again from 70 s to 90 s, while its asks went from 672 to 2,068 and the warm-up rebuilt 1,982 → 5,788.
  - Run 35 burned 1,449 processor-seconds in the load (61 seconds above 10 cores). Run 36 burned 476, the same as run 32, yet had the slowest door.
- No game run, nothing pushed; cargo ran only with no `scratch\port\CARD-RUN`, at idle priority.

Each statement is marked **[V]** (verified) or **[I]** (inferred).

## 1. The placeholder move (`resources::to_upload`)
**Correction to w-r3n §5:**
- Run 27's "0x8007000E" is the heap's failure (`why`), not the take-back's. The take-back's own error was never logged.
- It is logged now, with what holds the range's start (state, type, size, allocation base).

**What took the range in mem's test [V]:** a temporary probe, not committed, logged the miss. In 2 misses out of 3 parallel runs, the take-back failed with error 487 (ERROR_INVALID_ADDRESS). The range's first 2 MiB was:
- `MEM_PRIVATE`, reserved 0x1f8000 bytes, with 0x6000 + 0x2000 committed at its top;
- that is a thread's stack: 2 MiB reserved, committed from the top, with a guard page.
- The test harness makes a thread for every test, and the driver and WARP make their own threads.

**Why the range was the one taken [V by code]:**
- `fence(len, ..)` reserves every other free range of at least `len`, so the heap can land only in the piece.
- But it did so after the piece was freed. For the whole walk the piece was the lowest free hole of its size, and any smaller bottom-up allocation (a stack, an allocator's growth) fitted there first.

**The narrowing (`to_upload`):**
- **Order now:** unmap the game's pages and carry their bytes; fence (the piece still our placeholder); free the piece; `CreateHeap`; then either release the fences (the heap is at the piece), or take the placeholder back and then release the fences.
- **The window:** it no longer includes the fence's walk of the whole address space. It is the time from the free to the end of `CreateHeap`.
- **Test `mem::tests::an_allocation_while_the_fence_walks_does_not_take_the_piece`:**
  - A thread-tied hook (`WHILE_FENCED`) reserves 2 MiB, bottom-up, while the fence is up.
  - It must land outside the piece, and the area keeps its address. **[V: passes]**
  - The parallel suite: 5 aborts in 30 with this order, so the window that matters is `CreateHeap`, not the walk.

**The ceiling, and why the class is not closed here:**
- Direct3D 12 chooses a heap's address itself, so the piece must be free while `CreateHeap` runs. On the card the first fenced heap waits inside it: 25.3 s in run 27 (`mem: the driver's one-time wait under a fenced address space: 25310 ms`).
- Any thread made in that time can take the piece.
- A take-back after the fact cannot evict a taker: retrying only waits, and suspending other threads can deadlock the driver, which needs its own.

**The class fix:** place the piece before the game holds its address.
- For the write-only pool and the uncached commits mem already does this (`commit_on_card`, the pool's `place`). They are placed before the address is handed out, so a miss costs nothing.
- For the placeholder area that means its whole span as GPU upload heaps when the game reserves it.
  - The area is 3,622,400 KiB (3.45 GiB).
  - On the card its pieces do not alias: a piece holds its own bytes, while the planner aliases the pool's 11,033 pages (690 MiB) across lifetime groups.
  - So form (b) costs up to 3.45 GiB of card memory for this area, against the card's 9.2 GB budget, which runs 28 to 36 already exceed at 10 to 12.6 GB.
  - Not affordable as things stand. The PC-memory form (the default) never reaches `to_upload`.
- The second caller, the graphics heap's move at its first map, is the same class. It is also off in the PC-memory form. **[V by code]**

## 2. Form (b)'s boot wait (run 27 against run 28) [V: the logs]
| milestone | run 27 (form b) | run 28 (PC memory) |
|---|---|---|
| the game's entry | 0.16 s | 0.16 s |
| first `GetLogicalProcessorInformation` (after the boot pools) | 26.03 s | 0.47 s |
| first `d3d12_device[26]` | 28.85 s | 2.57 s |
| first slot 133 | 32.66 s | 4.34 s |
| first `XMemMapPhysicalPagesScatter` | 32.86 s | 4.91 s |
| first slot 67 | 51.33 s | 5.36 s |
| first present | 52.20 s | 6.64 s |

- **0.4 → 26.0 s: the write-only pool's placement before main.**
  - "heaps (create, place, map) ms: 25310/0/89, 45/0/76": the first fenced `CreateHeap` waits 25.3 s.
  - It is the driver's one-time wait under a fenced address space (mem `card.rs`, measured by the probes as not size and not zeroing). The second heap takes 45 ms.
- **32.9 → 51.3 s: the load, with stream decoding into card memory.**
  - zlib output by time: 81 MB at 36.5 s; 147 MB at 41.6 s; 213 MB at 46.6 s; 275 MB at 51.6 s.
  - Worker time spent decoding: 56.7 s, 136.5 s, 216.5 s and 292.5 s at those points.
  - Run 28 decoded the same 275 MB in 1.5 s of worker time, about 200 times faster.
  - In form (b) the pool's pages are GPU upload heaps, write-combined card memory reached over the bus. zlib reads its own output window for every back-reference, and those reads are uncached (watch.rs measured 12–51 MB/s for processor reads of card memory). **[I for the cause; the rates are V]**
  - **The fix by class (stream, mine, if form (b) comes back):** decode into PC scratch memory and copy out to card memory with writes only.
- **The rest, about 2 s:** the device's start and the graphics heap's move (26.0 → 32.7 s against 0.5 → 4.3 s).

## 3. The UAV path's format check (gfx `viewcache.rs`)
- `viewcache::uav`'s null rule now includes `!format_fits(res, d.Format)`, on the format as the path takes it (`pcrange::format`, `packed_view`, `texture_view_format`), as `viewcache::srv` already did.
- A UAV in a format outside its texture's cast class is made null and counted under `OTHER_FAMILY` (first 4 logged).
- **Test `gfx::tests::an_unordered_view_outside_its_textures_class_is_null`, under the debug layer:**
  - An R32_TYPELESS texture with unordered access.
  - An R32_UINT view (in class) is made.
  - An R16_FLOAT view (another class) is null.
  - No debug-layer error. **[V: passes]**
- The depth-twin and stand-in cases stay with the suite. GATE has its result line.

## 4. Runs 35 and 36: the door, the wire lock, my counters
**The door [V: totals lines every 5 s, to the door]:**

| run | door | processor-seconds in the load | seconds above 10 cores | warm-up rebuilt | when the asks reached about 2,070 |
|---|---|---|---|---|---|
| 32 | 97 s | 479 | 5 | 4,562 | before 60 s |
| 33 | 88 s | 230 | 4 | 4,562 | 60 s |
| 35 | 124 s | 1,449 | 61 | 5,186 | not by 121 s (1,798) |
| 36 | 132 s | 476 | 5 | 5,788 | 90 s |

- **Stream keeps up throughout.** At every sample "requests arrived" equals "DirectStorage requests enqueued", give or take a few in flight.
- **The game gates its requests on its pipelines.**
  - Run 36: the requests stay at 9,767 from 20 s to 60 s while the asks go 672 → 1,525 and the warm-up rebuilds 1,982 → 5,521. They stay at 19,028 from 70 s to 80 s, with the asks flat at 1,525.
  - The world's requests (28,815 → 96,730) come only after the asks reach 2,068 to 2,073.
  - Run 33 is the same shape, 30 s earlier.
- **So the slower door is the pipelines, not stream [V].**
  - Run 35 is processor-bound: the warm-up and the game's pipelines together ran 20 cores from 59 s.
  - Run 36 is not: 476 processor-seconds, yet its asks are still slow. The asks wait behind the warm-up's rebuilds, not on the processor. **[I: the pipeline workers' queue order is lane P's to confirm]**
- **Stream's own time up to the door** (per-second meters summed): checking the game's bytes 20.7 s in run 36, 19.6 s in run 33 and **44.1 s in run 35** (the processor saturated). UpdateTileMappings 24.3 s, 14.5 s and 18.9 s. Copy batches open 9.9 s, 10.5 s and 12.4 s. None of these is on the game's path to the door, which waits on its pipelines.

**The wire-lock sites (whole runs; run 35 / run 36):**
- `convert` plan take (`wire.rs:575`): others waited 47.3 s / 41.2 s over 136,343 / 135,524 takes.
- `convert` finish (`:591`): 44.6 s / 35.9 s; held 4.9 s / 3.1 s.
- `convert_page` finish (`:611`): 12.4 s / 10.7 s.
- `arrived_pages` (`:867`): 12.0 s / 11.8 s.
- The texture describe's two takes (`:484`, `:493`): held 6.6 s + 7.7 s / 5.7 s + 6.8 s, waited 2.5 s + 0.8 s / 1.5 s + 0.3 s.
- The waits are the 16 stream workers' and add up across threads. They are not on the door's path above.

**My counters, run 35 / run 36 [V]:**
- Placeholder-area records given a run: 638 / 638. Given scattered pages: 4 / 4 (128, 181, 64, 181 pages). Given a card home: 4 / 4.
- Cut views at an address (UAV, SRV): 0 / 0. Remaps after a view: 0 / 0 (the counter fires in its test).
- Card textures made without the wire lock: 19,412 / 18,916.
- Tile heaps made ahead: 90 / 95. Window heaps made ahead: 17 / 19.
- Staging chunks given back: 17 / 20.
- Card marks passed: 23,467 / 21,038.
- 2B's counters (views noted, replaced, made again outside the class) read 0 in both. Neither run was built from orch with 2B (`adac9d3`), so they do not count against it. **[I from the run commits; check `runNN.cardrun.txt`]**
