# Lane W, round 3i: hand-back (row B first: card memory of ours; then the wire lock)

## Row B: tile heaps and staging that hold no asset (run 19)

**Result:**
- **The largest memory of ours in run 19 is not the tile heaps. It is staging:** 188 upload chunks of 64 MiB, **about 12 GB of upload memory** by second 203, growing all run.
  - The counts: 1 at 7.8 s, 33 at 35 s, 93 at 63 s, 135 at 108 s, 160 at 123 s, 183 at 153 s, 187 at 183 s, 188 at the end.
  - Upload heaps are system memory the card can reach: that is the card's shared segment (17,628 MB at second 202) and the machine's commit, and the process vanished when commit ran out.
  - **[V: `run19.log`'s "upload buffers made for staging" in the totals lines; I that these chunks are most of the shared segment: the segment's other users are not split out]**
  - **Run 20 shows the same:** 183 staging chunks (11.4 GB) by 151.5 s, "system commit free" 7 MB, shared segment 16,329 MB, tile heaps 6,336 MB. **[V: `run20.log`]**
- **The class:**
  - Staging runs and tile runs came back through **one queue** (`retire`). Each entry was gated on the copy queue's fence **and** a gfx card mark, and the queue was popped front first.
  - A card mark passes only when every list of the game's that was made or reset before it has been submitted and completed.
  - **Only stream's copy lists read staging.** So staging waited for game lists it is never in, and stood behind every tile run waiting on a mark. **[V by code]**
- **The fix (`1ec890e`, branch `lane3/w-heaps` from `orch` 7a2bcaf):** staging runs wait for the copy queue's value alone, in a queue of their own (`retire_uploads`). Tile, window and small-texture runs still wait for their mark, because the game's lists read those tiles. **[V]**
- **Test `card::tests::staging_comes_back_at_the_copy_fence_while_tiles_wait_for_their_card_mark`:**
  - A tile run ahead of the staging waits on a mark that has not passed (`gfx::card_mark_until`, a test mark).
  - The staging comes back at the copy fence. The tile comes back when the mark passes.
  - With staging put back in the tiles' queue, the test fails: "the staging is back at the copy fence" (both runs made). **[V]**
- **Suites:** stream `ok. 77 passed; 0 failed; 2 ignored`; gfx `ok. 70 passed; 0 failed; 8 ignored`. `cargo build --profile diag -p app`: Finished.
- **Cost on the frame's path:**
  - The fix itself: none. It is less work at reclaim; the staging runs are reused sooner.
  - The heap gauges: once a second on wire's flusher, with the lock tried and never waited for.
  - gfx's open-list gauge: one meter store per ExecuteCommandLists on the game's submit thread, inside the open-list lock it already takes. **[V]**

**The tile heaps (6,592 MB held against 3,690 MB "static assets card copies"):**
- **The two figures count different things.**
  - 6,592 MB = 96 tile and window heaps of 64 MiB + 7 small-texture heaps of 64 MiB. That is 97 made (44 inline, 53 ahead), less 1 released over the budget. **[V: the counters; the arithmetic]**
  - "Card copies" is stream's `on_card`: window tiles at 64 KiB, plus texture ranges at their **console** byte lengths, plus buffer copies and processor-written textures. **[V: `card.rs`]**
- **What is mapped, from the counters:**
  - Texture tiles: given 62,422, taken back 19,644, so at most 42,778 (2,674 MB). `drop_texture`'s retirements are not counted as taken back, so this figure is an upper bound.
  - Window tiles: given 35,114, back 10,524, so 24,590 (1,537 MB).
  - That leaves at least 1.9 GB of tile memory held and mapped to nothing, plus the small heaps' unknown part. **[V for the counts; I for "at most"]**
- **The memory is not free in the allocator.**
  - Between the counts at second 167 and second 185, two more 64 MiB heaps were made inline. A heap is made only when the allocator's free tiles are fewer than the request (`tile_run` → `take_pieces`, which takes from any heap).
  - So those 1.9 GB were not in the free lists. They were waiting in the retire queues, which a pending mark (or the staging in front) held.
  - **Fragmentation cannot make a new heap here:** a texture's tiles may come from any heaps.
  - "Card tile heaps released once wholly free" never fired in run 19. **[V by code and counters; I for "in the retire queues": run 19 had no gauge of them. The new gauges are that measurement]**
- **So the fix for the heaps follows from the marks:**
  - If, with staging out of the way, marks pass within a frame or two, the tile runs come back and heaps empty as before. Nothing more is needed.
  - **If a mark never passes:** a list made or reset and never submitted holds every mark and every deferred release made while it is open. That would also keep the game's own released resources (4,318 MB "the game's resources") from ever going.
  - **Then the fix is in gfx:** `release_later` holds only lists that have recorded something since their reset. That is exact by the mark's contract ("everything recorded before it"): a list that has recorded nothing holds nothing.
  - Not done, because the per-list "recorded anything" flag needs the one place every recording call passes, and I have not proven that place. **[I]**

**The console's half:**
- The game's streaming pool is physical pages it allocates (X-76) and maps only where an asset lives: the scatter map into the GPU window and the unmap at free (X-73, `FUN_140f2c470` / `FUN_140b18dc0`).
- At the game's unmap, the page is the game's to reuse at once: it does its own fencing.
- So the console holds no memory between a free and a reuse beyond the game's own fence. **[V for the calls; I for the reuse timing: the pool's allocator was not read this round]**

**What Direct3D allows (the options named), and the choice:**

| Option | Status |
|---|---|
| Heaps freed when their last tile goes | Already there: `reclaim`'s `release_empty` keeps one spare; `give_spares` over the budget. It only works once runs come back, which is the fault above. |
| Tiles packed so part-used heaps empty out | Already there: lowest heaps first. |
| Smaller heaps | Not needed while the free lists are short (no fragmentation was seen). The gauge will show it if it is. |
| Moving a heap's tiles (UpdateTileMappings + copy) | A proposal only. It remaps tiles under the game's readers, and window tiles can be shader-written. |

**Gauges for the next run** (`stream: card heaps for {textures, window, small textures, staging}: {held, in use, free, coming back, coming back, past the copy fence, waiting for a card mark} MB`, once a second):
- **Staging held:** should stay at a few hundred MB, not grow to 12 GB.
- **Tiles "waiting for a card mark":** if this grows, read beside it:
  - `gfx: lists open (made or reset, not yet submitted…)`: a figure that never falls to 0;
  - `gfx: card marks made` against `gfx: card marks passed`;
  - `gfx: resources released at a fence` against `gfx: resources held for release at a fence`.
  - Marks passed far below made, with lists open never 0, is the never-submitted list. Then the gfx fix above is next.
- **Merge note:** `lane3/w-lock` changed `reclaim`'s staging lines (`staging.uploads.give`). Merging the two branches conflicts in `reclaim`'s retire loop: keep `w-lock`'s `staging` lock and this branch's `retire_uploads` loop, giving to `staging.uploads`.

## Row G: C21, a buffer view across homes (run 18)
- **Run 18 has no line "a buffer of N bytes at A with no home over all of it".**
  - `grep -a` finds 0 in `run18.log`, `run19.log` and `run20.log`. That line is gfx's for resources made at a game address (lib.rs, since 605448b), and it never fired.
  - The 21 lines that match "with no home" are counter, totals and verdict lines ("mem: GPU addresses with no home" 41,366; the root-view and index-buffer sink verdicts). **[V]**
- **The C21 cuts are the 24 lines "gfx: a buffer view of N bytes over a home that holds M".** One logs before each "cut to its home".
  - Views: 3.9 to 25 MB.
  - Homes left from the view's start: 0.39 to 7.9 MB.
  - **Every M is a multiple of 65,536:** 393,216 = 6 tiles; 983,040 = 15; 1,703,936 = 26; 1,900,544 = 29; 3,866,624 = 59; 4,587,520 = 70; 5,046,272 = 77; 5,636,096 = 86; 7,864,320 = 120. **[V]**
  - So each home ends at a 64 KiB page boundary, inside the view. That is a home made per run of pages, which ends where the next page is not contiguous in our memory.
  - **Not the streaming window:** the window is one buffer per 4 GiB part, with parts overlapping by 512 MiB, so a 25 MB view lies whole in one part. **[I]**
- **Why the class is not closed from these lines:** they carry no address, so the region (graphics heap, a placeholder area, scatter-mapped pages outside the window) cannot be named.
  - Round 3f found the D3D form for a run of scattered pages, a reserved buffer with tiles mapped from heaps over the PC section, and Direct3D refuses it for cross-adapter heaps (`tiles_refused_in_heaps_opened_over_pc_sections`).
  - So the fix depends on the region:
    - a card home made whole for that region (as the window is);
    - or contiguous placement of those pages in our section (mem lays the graphics heap's pages out by address already: "pages laid out in their section by the address they are mapped at" 2,960).
- **Done (`1b25f57`, gfx):** the cut line now reads "a buffer view of N bytes at A over a home that holds M (byte X of it); <mem::describe(A)>". The next run names each cut's region and which of the two fixes applies. gfx `ok. 70 passed; 0 failed; 8 ignored`. **[V]**

## Row L: can a dropped send leave a texture range without its bytes? (run 18: 7,801 dropped)
- **No: a dropped send is never the last write of a range the game can read.** From round 3g's reading of the code, unchanged since: a send is dropped at its finish only when its range's ticket moved, and only three things move it:
  1. **A later send of the same range.** Its job holds the current ticket and fills from the pool's later bytes.
  2. **A free.** The range's tile left the GPU view or got another page. The console's card cannot read those bytes either. When the tile comes back with its bytes, `Pool::map` sends the range (3g's fix, `ed2d824`, in `cac859b` and so in run 18's build). Its counter, "ranges sent when their tiles came into the GPU view with their bytes already there", printed nothing in run 18: no such return happened.
  3. **The texture replaced.** The new texture's ranges are sent on their own.
  - **[V by code, `card.rs` `begin`/`finish`/`send`/`free`/`drop_texture`, `pool.rs` `map`]**
- **Other ways a send could be lost, and run 18's counts:**
  - "card copies refused by Direct3D 12": none printed.
  - "a pool page with no view of mem's (send dropped)": 0 lines.
  - Both counters are reachable code paths, so their zeros are absence of hits, not a dead counter. **[V for the counts; I that the absence means zero: these counters print only once hit]**
- **The ledger:** live textures in run 18 are 23,139 filled, 13,473 partial, 5,028 evicted, 45 empty, 13 copied and never viewed, 5 card-written. "Partial" is ordinary streaming (small levels resident, large ones not asked for). The ledger has no per-range "arrived, never on the card" to separate it further. **[V: `run18.textures.tsv`]**
- **The picture (`run18-look.png`) is not a texture fault:** the world is drawn inside one sharp-edged, screen-aligned rectangle (right half, about rows 378–580), blurred, with the rest black.
  - A level with no bytes would be black or zero on the surfaces that sample it, wherever they fall on screen. It cannot cut a screen rectangle.
  - A screen rectangle points at a render target's or viewport's extent, or a post pass reading part of its input.
  - **[I, from the picture]**

## The wire lock: run 18 and run 19's figures (orchestrator's), against this round
- **Run 18 (cac859b numbering):** the conversion sites still lead: :543 (convert_page finish) waited 33.7 s; :759/:780 (DirectStorage arrivals) 17.2 and 15.8 s; :279 (flush step) 14.6 s; :398 (map events) 6.3 s.
- **Run 19:** :523 (convert finish) 95.3 s, :533 (convert_page begin) 59.5 s.
- `lane3/w-lock` (`730463b`, `b297cb5`) moves the begin's staging out (:533's hold) and gates the four task sites, so arrivals and maps stand beside one task, not eight.
- **With row B's fix the staging pool stops growing.** In run 19 a new 64 MiB chunk was made under the lock 188 times: each a create and map at the begin site.
- **The merge with `lane3/w-heaps`:** conflicts in `reclaim` and the staging fields, resolved as row B's merge note says. **[V for the figures as sent; I for the effect]**

## The wire lock (round 3i, before row B)

**Result:**
- **Run 17's 12 stall reports show no frame of ours at the wire lock.**
  - No `on_gpu_use`, `arrived` or `convert` frame in any stack. The only `stream::wire` threads are the flusher and the watcher, both asleep.
  - The render thread (30320) is in `chunk_retired` → `takes` / `fence_of` → VirtualQuery in **all 12** reports.
  - **Run 17 was built without round 3h's fix:** both of its counters ("checked readable (once a page)", "retirement hook calls") are absent from `run17.log`.
  - So at run 17's stalls the render thread waited in the hook.
  - **The zero is not proven:** `lock_contended` is not in run 16's stacks either. Run 16 waited about 1.6 s per 12 s interval, and that should have shown in some of the samples. So either the stack writer does not name a lock wait, or the waits come in bursts.
  - **[V: the 12 reports; I: for the time between samples]**
- **The fix covers the workers' half of the class; the game's own half is not done.**
  - Run 17's game-side sites waited 63 s over the run. A DirectStorage arrival standing behind our lock is a late completion the game waits for.
  - **Work moved out:** a send's footprints, its staging run (with a new 64 MiB upload chunk's create and map, now one maker at a time), and a buffer's card copy are now made on the worker without the wire lock. Staging has a lock of its own.
  - **Contention narrowed:** conversion tasks take the wire lock through a gate, one task at a time beside the game's takes.
  - **Not moved:** the game's texture describes create the card texture under the lock. Run 17: 13.8 s held at old :436, against 14.8 s at the workers' `begin` (old :509), which this round moved. Also not moved: tile heaps made inline under the lock (40 in run 17). Both are in §5.
- **Branch `lane3/w-lock`** (from `orch` cac859b), commits `730463b` (the split, gate and tests) and `b297cb5` (one chunk maker at a time). Files: `crates/stream/src/card.rs`, `crates/stream/src/wire.rs`.
  - stream `ok. 78 passed; 0 failed; 2 ignored` (×3 at `b297cb5` and before it).
  - `cargo build --profile diag -p app`: Finished. The first try ended in rustc STATUS_STACK_BUFFER_OVERRUN in sys, shader and mem, crates this change does not touch. It passed with `-j 4`.
  - The new test **fails** with convert_page's staging put back under the lock: "the game's thread stood behind the workers' staging: Timeout". It passes as committed.
- No game run, nothing pushed, cargo at idle priority.

Each statement is marked **[V]** (verified) or **[I]** (inferred).

## 1. The console's half: who calls in where we take this lock

**DirectStorage completions:**
- On the console, the DirectStorage runtime completes requests itself (its decompression hardware and its own threads). The game only waits on its statuses and fences (rounds 3a–3d).
- In ours, a completion is delivered on a stream worker, which then takes the wire lock to record the arrival and queue sends: `arrived_at` (new :795, old :759) and `arrived_pages` (new :816, old :780).
- Nothing on the console couples a completion to view creation or to page maps.
- **[V for our code; I for the console runtime's threads: they are not in the exe]**

**Page maps (X-73):**
- **Mapper `FUN_140f2c470`:**
  - Its code path: a jump from `FUN_140f2c460`, which is called by `FUN_1400e88f0`.
  - The DATA references (`14ac45f98`; `14abd4ea4` for `FUN_1400e88f0`) look like exception-unwind table entries: entries 12 bytes apart that rise with the functions' addresses. **[I]**
  - `FUN_1400e88f0`'s other reference, `1462fc790`, is a table slot that no code references directly. So it is called through a table, and its caller (and thread) is **not read**.
  - **[V: xrefs on 8089]**
- **Unmapper `FUN_140b18dc0`:**
  - Direct callers: `FUN_140b18ce0`, `FUN_142216b20` and `FUN_142216b60`. `FUN_142216b60` is called by `FUN_14591efb0`, `FUN_1421b9400` and `FUN_142a52320`.
  - `FUN_140b18ce0` is called by `FUN_14004c030` and `FUN_1423cf6a0`.
  - `FUN_1423cf6a0` is a wait-for-idle step. It times itself with QueryPerformanceCounter, spins `Sleep(1)` until `FUN_1423cb280` says done, and unmaps at the end when its argument is set.
  - Its callers are `FUN_140812620` and `FUN_1421b7530`.
  - It is not the render loop (`FUN_1443c38a0`) of round 3h. **[V: decompile]**
- On the console these are kernel page-table calls, independent of DirectStorage and of views.
- In ours they are mem's answers, which call `wire::on_pool` (new :432, old :398) under the wire lock. **[V]**

**Texture and buffer descriptions** (new :470 / :456, old :436 / :422):
- These are gfx's view creations on the game's recording threads.
- gfx asks stream synchronously, because it reads the home right after.
- On the console a view is a descriptor write, with no lock. **[V for our code (round 3h's read of gfx); I for the threads: run 17's stacks show none of them at a stall]**

**So, of the console's work, three independent things meet at our one lock:** completions, page maps, and view creation. Stream's own conversions take it twice a job.

## 2. Our half: what the one lock keeps consistent
1. **A range's ticket.**
   - A send, a free or a texture's replacement moves it.
   - `plan` and `finish` check it against the pool's state in the same hold: the tile's GPU view, the arrival marks, the sent flags.
   - A send decided on stale pool state would fill the card from bytes the game has since freed or rewritten. **[V]**
2. **The pool** (tile→page, views, arrivals, sent) agrees with the send decisions and with the window copies' generations. **[V]**
3. **The texture table, `tex_ranges`, the id table and mem's homes go together.** A description replaces a texture, forgets its old ranges and describes the new ones in one hold. **[V]**
4. **The window's `gens` and `runs`** are ordered with the tile-mapping operations pushed to the submitter. A copy into a tile is recorded after that tile's mapping is pushed, and `window_out` moves the generation. **[V]**
5. **Copy recording:** the one open slot (CopyTextureRegion / CopyBufferRegion), the batch count and the fence value.
   - Recorded after the tile mappings are pushed.
   - Signalled with the value the game's queues are told to wait for. **[V]**
6. **Retirement:** the retire queues, the tile heaps and the dropped resources, given back after the fence. **[V]**
7. **The staging allocator:** now under its own lock (§3).

Items 1–6 still need the one lock: each is a check made together with the state it checks. A split by texture or by tile would need items 1, 2 and 4 checked across two locks. **What I did instead** is move out the work that needs none of them: device calls on objects of its own, and an allocator with no tie to the pool. **[I: the argument against a per-texture split]**

## 3. The fix (`730463b`)

**Staging (card.rs):**
- `Staging` holds the upload chunks and their runs, behind `Arc<Mutex<…>>`.
- Lock order: wire, then staging (reclaim, and the uploads made under the wire lock). Staging alone (a worker). **Never staging, then wire.**
- A new chunk is made without the staging lock, one at a time (`MAKING`, `b297cb5`). A taker that finds no free run waits its turn as maker, looks again (the chunk just made may hold its run), and only then makes one.
  - A caller under the wire lock that needs a chunk waits for the one being made. That is as long as it took before this round, when the chunk was made under the wire lock.
  - Upload chunks are never given back, as before (a `ponytail:` comment).
- `reclaim` gives orphaned and retired runs back under the staging lock. **[V]**

**Plan and make (card.rs):**
- `begin` and `begin_page` are now `plan(…)?.make()`.
- `plan` and `plan_page` run under the wire lock: the ticket or tile generation is checked, and the texture's description, subresources, resource, pattern and levels are cloned.
- `Plan::make` runs on the worker without the lock: footprints (`footprints_of`), staging (`stage`), and a buffer's DEFAULT card copy.
- `finish` and `finish_page` check the ticket and generation again, as they did for the fill. So anything that goes stale between the plan and the finish is dropped as before, and its staging goes back through the orphans.
- Metered: `stream: microseconds making sends' staging (workers, outside the wire lock)`. The old meter `making uploads (under the wire lock)` now counts only the callers still under the lock: planes, rows, whole textures, `convert_into`.
- **[V by code and tests; I that nothing else in the plan goes stale: what is cloned lives as long as the texture, and the finish re-checks the texture through its ticket]**

**The gate (wire.rs):**
- `wire_lock!(task)` at convert's and convert_page's four takes (new :543, :559, :569, :579; old :509, :523, :533, :543).
- The takes go through `TASK_GATE`, so one conversion task at a time waits at the wire lock itself.
- It no longer keys on thread priority. Stream's workers run at normal priority (`dstorage.rs`, the workers' comment), so a priority test would have caught game threads below normal instead. Run 17 counted 241,124 below-normal holds, and whose they are is not read.
- Gate waiters count in `WAITING`, so the 2 s watcher sees them.
- **Neither lock is fair, so the gate narrows a game thread's wait but bounds nothing in time. [I]**

**Release order:** the wire lock and the gate are let go first. Then the holder's priority is restored, then the meter and site-table counts are written (they take locks of their own). **[V]**

**Run 17's share of the hold** (second 234, the meter line):
- wire lock held 224 ms; "making uploads (under the wire lock)" 83 ms (37%); "submitting copies" 0.05 ms; waited 1,586 ms.
- Footprints and buffer creation are not metered on their own.
- **[V: `run17.log`]**

## 4. Tests
- **`wire::tests::a_texture_described_while_workers_make_their_staging_does_not_wait_for_them`** (WARP card in the live wire):
  - A window tile's bytes arrive, and its copy's stream task is held inside `stage` (a test hook standing in for a driver that blocks while staging is made).
  - The game's thread then describes a texture and a buffer: they return in **123 µs** while the worker is still held.
  - Let go: the copy reaches the card and the queue comes idle.
  - **With convert_page's staging made under the wire lock again, it fails:** "the game's thread stood behind the workers' staging: Timeout" (both runs made).
  - **[V] for convert_page's path only.** A buffer send in the window did not reach staging in this test; I take it that window buffers are served by the window copy, but that is **[I]**: `send` was not read for it.
  - **convert's path** (a texture levels send, old :509, the top site) goes through the same `plan` and `make`, but no test holds it in its staging. **[V by code; I by test]**
- **`wire::tests::conversion_tasks_stand_at_the_wire_lock_one_at_a_time`:** 8 tasks × 50 takes beside a normal thread's takes; at most one task is at the lock itself. **The mechanism only. [V]**
- **Existing tests updated:** card.rs's staging assertions read through the staging lock.

## 5. Not done, and the next split
- **The game's own describes still hold the lock through the card texture's creation:** `c.texture` → CreateReservedResource2 / CreatePlacedResource2 / CreateCommittedResource3.
  - Run 17: site old :436 held 13.8 s over 109,761 takes, about 125 µs each.
  - The game's thread waits for its own describe either way (gfx reads the home after). But every arrival and map waits behind it.
  - **The next class:** create the resource outside the lock, then install it with a re-check (the address not described meanwhile). **[V for the calls; I for the gain]**
- **Tile heaps made inline under the wire lock** (`HEAPS_INLINE`: 40 in run 17), when none was made ahead. The heap is created under the lock. The next class after the describes: make ahead, or make outside the lock. **[V: the counter; I for the cost]**
- Under the lock still, and small: finish's copy recording and submit (0.05 ms a second); `map_tiles`, whose UpdateTileMappings goes to the submitter (`a_blocked_card_call_leaves_the_wire_lock_free`).

## 6. Site lines: old (run 17, cac859b) → new (`730463b`)

| Old | New | What |
|---|---|---|
| :255 | :289 | flusher's heaps |
| :279 | :313 | flush_step |
| :321 / :330 | :355 / :364 | heaps |
| :398 | :432 | on_pool (game: map events) |
| :422 | :456 | buffer describe (game) |
| :436 | :470 | texture describe (game) |
| :509 / :523 | :543 / :559 | convert plan / finish (task) |
| :533 / :543 | :569 / :579 | convert_page plan / finish (task) |
| :589 / :619 | :625 / :655 | xg_rows |
| :636 | :672 | texture_mapped_now |
| :665 | :701 | mapped_frame_now |
| :713 | :749 | fill_and_finish |
| :734 | :770 | bink |
| :759 | :795 | arrived_at (DirectStorage arrival) |
| :780 | :816 | arrived_pages (DirectStorage arrival) |

**For the next counted run with this merged, read:**
- **The game's sites** (:432, :456, :470, :795, :816): "others waited … ms" per take against run 17's.
  - Run 17: :436 24.9 s / 109,761 = 227 µs a take; :780 22.4 s / 41,735 = 537 µs; :759 10.3 s / 48,523 = 213 µs; :398 5.2 s / 139,233 = 38 µs.
- **The task sites' held ms** (:543, :569): should fall by about the staging share.
- **"making sends' staging (workers, outside the wire lock)"** against "making uploads (under the wire lock)".
- **The STALL reports:** is the render thread out of `chunk_retired` now that 3h is in (the counters "retirement hook calls" and "checked readable (once a page)" must appear), and is any thread in `lock_contended` under `WireGuard::take`?
