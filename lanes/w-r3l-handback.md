# Lane W, round 3l: hand-back (row G's region; window heaps made ahead; what the arrivals wait behind)

**Result:**
- **Branch `lane3/w-r3l`** (from orch `c0d7214`), commit `e90a7f5`. Window tile heaps are made ahead of an arrival or map that needs them, without the wire lock. then orch `f8d099c` merged (`f258f72`) and the race test (`86d7a01`). stream `ok. 85 passed; 0 failed; 2 ignored`; `cargo build --profile diag -p app`: Finished.
- **Row G: the region is the write-only placeholder area.** It is kept in PC memory by `VICTORY_MEM_POOL_IN_PC=1`.
  - Placement cannot close the class in that form: the game maps the area's pages in an order of its own.
  - The class closes with a card home for the area (its pieces at the game's address), or, for card-written buffers only, a card buffer over the view's whole span.
  - Both are in §1, with a lead on the picture: the cut views are screen-sized buffers cut to a few per cent of their bytes.
- **The arrivals' waits:** in run 22 they waited mostly behind the game's own texture descriptions (12.7 s held). In run 23 (partial, 70 s; `58c6e2d` in) they wait about half as long a take, behind what is left (§3).
- No game run, nothing pushed; cargo ran only with no `scratch\port\CARD-RUN`, at idle priority.

Each statement is marked **[V]** (verified) or **[I]** (inferred).

## 1. Row G (C21): run 22's 24 cut lines
**All 24 (12 distinct, each twice) are in one region:** "write-only placeholder area at 0x248b7060000 (3622400 KiB, Placeholder); section 0 offset X". **[V: `run22.log`]**

| View (bytes) | Home holds from its start | Section 0 offset |
|---|---|---|
| 8,294,400 (= 1920×1080×4) | 393,216 | 0xfdb0000 |
| 7,372,800 (×2 addresses) | 1,703,936; 4,587,520 | 0x3c90000; 0x277b0000 |
| 4,194,304 | 786,432 | 0x8800000 |
| 3,932,160 (= 1280×768×4) | 1,900,544 | 0x20160000 |
| 25,165,824 | 983,040 | 0xe340000 |
| 11,896,236 (×2) | 393,216; 3,866,624 | 0x202d0000; 0x258e0000 |
| 11,862,740 | 983,040 | 0x99f0000 |
| 11,829,970 (×3) | 5,046,272; 7,864,320; 5,636,096 | 0x1fc30000; 0x17b00000; 0x1e8c0000 |

**What the home is:**
- Run 22 ran with `VICTORY_MEM_POOL_IN_PC=1` ("placeholder-area resources kept in PC memory opened for the card" = 128; "PC memory opened as a Direct3D 12 heap" = 4).
- A view's home there is a buffer over mem's own contiguous view of the game's page section. The home's byte offset equals the section offset in every line.
- "Contiguous" ends where the next page **in the game's address order** is not the next page **in the section**. Every M is a multiple of 64 KiB, and the view offsets in the area (for example 0x77dd0000) are not the section offsets (0xfdb0000).
- So the game maps section 0's pages into the area in an order of its own: its physical pages come back from its free list and are reused scattered, as on the console, where the card reads by address and the physical pages need not be in order. **[V: the lines; mem `homes.rs`, `resources.rs`, `card::in_pc`]**

**Why placement does not close it in the PC-memory form:**
- **Laying the pages out by address (mem's `lay_out`, used for the graphics heap)** needs a section never mapped before and exactly the reservation's size. Section 0 is reused page by page, and the area is 3.45 GiB against section offsets up to about 640 MiB. **[V by code; I for section 0's size: not logged]**
- **One resource over scattered pages** is a reserved buffer with tiles mapped from heaps over the PC section. Direct3D refuses UpdateTileMappings into cross-adapter heaps (round 3f, `tiles_refused_in_heaps_opened_over_pc_sections`). **[V]**
- **Opening the game's own address range as a heap** is not possible: the area is section views mapped into placeholders, not a VirtualAlloc range. That is why mem opens its own view of the section. **[I from mem's design comment; not probed this round]**

**What closes the class: a whole card home, by kind.**
- **(a) Buffers the card writes** (unordered-access flag): a card buffer over the view's whole span, registered as mem's home for that range, so every view at those addresses finds it.
  - The processor does not write them, so nothing needs copying.
  - Today `made()` keeps every buffer as a window of the area, card-written ones included, because the game views small buffers past their own length (X-703). A card home over the **view's** span, not the buffer's length, keeps that.
- **(b) Buffers the processor writes:** the area on the card. That is mem's other form: pieces moved onto GPU upload heaps at the game's own address, where contiguous address is contiguous memory.
  - `VICTORY_MEM_POOL_IN_PC=1` was set to avoid the driver's wait at the first fenced heap at boot (15–30 s, past the game's 18 s watchdog, gate5e). Turning it off for this one area is your decision: the boot wait against 24 cut views.
- **To choose between (a) and (b), the cut line needs the view's resource flags.** The sizes suggest render-target-sized buffers (8,294,400 is exactly 1920×1080×4; 3,932,160 is 1280×768×4), so (a) is likely. **[I]**
- I have not built either: (a) touches mem's homes and gfx's view path together, and (b) is a launcher switch with a boot cost. Say which and I build it.

**The picture lead:**
- A view cut to its home reads only its first M bytes. For the 1920×1080 buffer that is 393,216 bytes, under 5%, and past it reads give nothing.
- A screen-sized buffer read through a cut view is one way to get "the world in a rectangle, the rest black" (run 18's and run 19's pictures).
- **[I: not checked against the draw that reads it]**

## 2. Window tile heaps made ahead (`e90a7f5`)
- **The fault:** window tiles get card memory under the wire lock, at a DirectStorage arrival (`arrived_at`, `arrived_pages`) or a map into the GPU view (`on_pool`). `page_run` made a 64 MiB heap there when none was free.
  - Run 19: 44 heaps made inline, textures' and window's together.
  - Run 23 (partial): 1 inline.
- **The fix:** each of those takes asks the card first (`window_heap_wanted(n)`, n the most tiles it may give):
  - `arrived_at`: its bytes in tiles plus 2;
  - `arrived_pages`: its pages;
  - a map into the GPU view: its pages.
- When fewer are free, `window_tiles_ahead` lets the lock go while the heap is made and takes it again to add it (counter "window tile heaps made ahead of an arrival or map, without the wire lock").
- Only when short; otherwise the take is unchanged, so there is no extra lock take on the common path.
- The retake is counted under `window_tiles_ahead`'s own site in the "wire lock at" lines. **[V by code]**
- **Test `card::tests::a_window_heap_is_asked_for_ahead_of_a_take_that_needs_it`:**
  - With no window, no heap is asked for.
  - With a window and no free tiles, a heap is asked for; once added, none.
  - A larger take asks only for the shortfall.
  - It tests the card's answer; the wire helper's drop and retake is exercised by the stream suite's arrival tests, not checked by its own test. **[V for what it covers]**

## 3. What the arrivals wait behind
**Run 22** (orch 1fed9d6; `arrived_at` :801 waited 9.4 s over 47,930 takes = 195 µs a take; `arrived_pages` :822 11.6 s over 41,124 = 282 µs):
- The holders by held time: the game's texture describes 12,680 ms; convert finish 2,942 ms; convert_page finish 716 ms; the arrivals themselves 879 ms; map events 414 ms; convert plan 422 ms; buffer describes 282 ms.
- So the arrivals waited mostly behind the game's texture describes (about two thirds of all held time). **[V: the figures; I: the share, since a wait is not split by whom it waited for]**

**Run 23** (orch c0d7214 with `58c6e2d`; its log at 70 s, the run still going when read):
- `arrived_at` :822 waited 3,663 ms over 33,982 takes (108 µs); `arrived_pages` :843 2,464 ms over 17,958 (137 µs).
- The holders:
  - the describe's first take :479, 2,778 ms over 62,258 (45 µs);
  - its second take :488, 1,410 ms over 9,683;
  - convert finish :586, 1,057 ms;
  - convert_page finish :606, 332 ms;
  - the arrivals 396 ms; map events 202 ms; buffer describes 170 ms.
- **The new counters:**
  - card textures of descriptions made without the lock: 9,683, none unused;
  - tile heaps made by a send's worker: 5; made ahead: 38; made inline: 1.
- **[V: `run23.log` as it stood]**

**What is left under the describe's first take:** everything `texture_premake` sends "Here".
- **Small textures** placed at 4 KiB in shared heaps (CreatePlacedResource2, and a small heap made inline when the small heaps run out). Run 19 placed 27,866.
- **Targets** (`give_way`).
- The not-read fallback.
- The rest of its 62,258 takes are "Nothing" checks.

**The next class:** small textures premade the same way. Take the run under the lock, create the placed resource outside it, install it or give the run back. Their small heaps go ahead like the window's. **[I for the share: the first take's time is not split by path]**

## 4. Run 23's panic in `stage` (orch's fix `f8d099c`; the missing test)
- **Merged orch `f8d099c` into `lane3/w-r3l` (`f258f72`).**
  - The cause was mine (`de1a593`). After adding a new chunk, `stage` asserted that the run came from it. But `take` gives the first run that fits, and a run given back into a lower chunk while the chunk was being made (outside the staging lock) comes first.
  - The panic aborted the job, and the run it had taken was never handed back.
  - Orch's fix takes whichever chunk the run came from. **[V]**
- **Test `card::tests::a_run_given_back_while_a_chunk_is_made_is_taken_and_none_is_lost`:**
  - Chunk 0 is wholly taken. A test hook (`WHILE_MAKING`, tied to the test's own thread so parallel tests cannot fire it) gives chunk 0's run back while the next taker makes chunk 1.
  - The taker gets a run, and it is chunk 0's.
  - Chunk 1 is made and left free.
  - A write through the taker's mapping succeeds.
  - Given back, both chunks are wholly free: no run lost.
  - Passes (`86d7a01`). With the old filter on the new chunk it fails with run 23's panic, "a new chunk holds the run" (both runs made). **[V]**
- **`stage`'s other paths, and the same assumption elsewhere:**
  - **`stage`'s first take:** any chunk, then that chunk's buffer and mapping. Correct.
  - **`stage` after a new chunk:** now any chunk. The take cannot fail: the new chunk is wholly free, at least `n` units (`chunk_for`), and starts at 0, aligned. Its `expect` holds. **[V]**
  - **`tile_run`:** after adding a heap, `take_pieces(n).expect(..)`. The look, the add and the take are in one wire-lock hold, and nothing gives tiles back without the wire lock, so nothing can come in between. **[V]**
  - **`page_run`:** `take(1,1).filter(|r| r.0 == c).expect(..)`. It is reached only after a failed take in the same wire-lock hold (no window tile free), and tile gives happen only under the wire lock (reclaim, `give_spares`). So the one free tile is the new heap's. **[V]**
  - **`window_tiles_ahead` (this round):** lets the lock go and adds its heap after taking it again. `page_run`'s own take runs later, under the new hold, and finds the added heap. Its filter is only reached when that take fails again. **[V]**
  - **`small()`:** after adding a heap, `take(units, 1)?`, with no filter, in one wire-lock hold. **[V]**
  - **`Plan::make`'s heap** is added at the finish, before the levels' take, in one hold. **[V]**
