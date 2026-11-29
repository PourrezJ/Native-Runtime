# Lane W, round 3n: hand-back (2B: views over a texture replaced at their address are made again; the card-level test; run 32's four scattered records)

**Result:**
- **Branch `lane3/w-r3n`** (from orch `0151ea9`), commit `dc0f888`. Tests at idle priority: gfx `ok. 80 passed; 0 failed; 9 ignored`; stream `ok. 85 passed; 0 failed; 2 ignored`; mem `ok. 45 passed` serially, but its parallel run **aborted with exit 3 once in four** (no failing test named, nothing on standard error). This branch does not touch mem, so the abort is orch's state, and it may be one of the mem tests I added in w-r3m. Worth a look: `mem-*.exe --test-threads=8` run a few times. `cargo build --profile diag -p app`: Finished.
- **2B is built (gfx `pending.rs`, `lib.rs`).**
  - Every texture view made over the texture at its address (slots 70, 71) is noted by address.
  - When mem's homes change there (stream drops a texture or makes one anew at the address, `on_homes_changed`), each such view and every copy of it is kept as **replaced**.
  - The next draw or dispatch that reads the slot (`fill_holes` → `remake_pending`, compute included) makes it again: over the texture there now, or null until one is there.
  - So it is never left naming the released texture. **[V by code and test]**
- **The card-level test (case 5 of the WARP states test):**
  - A compute pass writes a dispatch record at byte 0x10010 of a two-page home, through its address, past where a home cut at the page ended.
  - An ExecuteIndirect reads it through the game object made over both pages. That object is one part.
  - The dispatch runs from the record, with no debug-layer error. **[V: test]**
- **Run 32's four scattered records (§3):**
  - They are records of 128, 181, 64 and 181 pages, in the planner's table of 11,033 pages. At their turn no free run was long enough.
  - All four got form (a)'s card home ("given a card home" = 4), so their views are whole on the card. Neither PC-bytes check fired.
  - A second pass cannot move them, because their pages are mapped and their objects made at the pick. Placement that knows each record's lifetime can make a miss rarer, but cannot rule one out.
- **Update (lane I1's r3j §3), commit `5443e2d`:** a view made again over a texture whose cast class does not hold the view's format is made null and kept pending, counted. It is never made with the stale format (§4). gfx `ok. 80 passed; 0 failed; 9 ignored`; `cargo build --profile diag -p app`: Finished.
- **mem's parallel abort, named (§5):**
  - The test is `tests::the_card_reads_game_addresses_at_their_homes`. It hits mem's stop "a placeholder-area range lost its address" in `resources::to_upload`.
  - The cause: the move onto the card frees the range, then makes the heap; if the heap is refused or lands elsewhere, it takes the placeholder back. Anything else allocating in the process between those steps can take the freed range.
  - The same stop fired in **run 27** (form (b)): "the placeholder at 0x5505b0000 could not be taken back … 0x8007000E". That is the likely cause of run 27's trap at +0x2474680, the int3 after a refused page map. **[V: the stop's name and thread, from a probe; I for run 27's trap]**
- No game run, nothing pushed; cargo ran only with no `scratch\port\CARD-RUN`, at idle priority.

Each statement is marked **[V]** (verified) or **[I]** (inferred).

## 1. 2B: a view over a texture replaced at its address
**The fault (w-r3m §2B):**
- A game descriptor made over a texture names that resource.
- When stream drops the texture, it is released once the lists recorded so far have run: when the game describes another format family or more levels at the address (run 26: 4,748; run 29: 5,023), or when its range goes.
- A list recorded later that binds the slot then reads a released resource.
- On the console the descriptor names the address, and the new texture there is what it reads. **[V by code]**

**The fix, `pending.rs`'s pattern widened:**
- **Noted:** `made_over(game, res, view, uav)` is called from the texture arms of `dev_view_at` and `dev_uav_at`, after the view is made.
  - It notes the handle by address (`OVER`: address → handles, handle → what the game asked) and sets the handle's bit in the existing mark table.
  - The first call registers `homes_changed` with mem.
- **Moved:** `homes_changed(va, len)` takes every handle noted at an address in the range out of `OVER`, and keeps it in `KEPT` with `replaced` set.
  - It is called by mem on any thread, some holding stream's lock. It takes only the two leaf locks of `pending.rs`.
- **Remade:** `remake_pending` makes a **replaced** view again whatever lies there.
  - A texture there gives a view over it, noted again.
  - None there gives a null view, kept as an ordinary pending one, which is made over the texture once one comes.
  - It runs at the first draw or dispatch that reads the slot (`engine::before_draw` → `fill_holes`, for graphics and compute lists alike), once a present per slot.
- **Followed:**
  - A descriptor copy carries the note (`carry`), so the view table's entries copied from a noted slot are remade too.
  - A fresh view at the slot drops it (`forget`, through `set_twin`).
- **Cost:** about 500 slot-70 views a frame (run 29: 1,158,915 over its run). A note costs one leaf lock and one map insert per texture view. A copy takes a lock only where a mark bit is set, as before.
- **Not covered:**
  - **Sub-chains:** a texture whose resident chain changes in place (`subchain`) keeps its views. That is not a home change.
  - **The gap before a list's first draw:** a list recorded before the change and executed after it still holds the old descriptor. That case is covered by the deferred release: the old texture goes only after the lists recorded before the change have run. **[V by code]**
- **Counter:** "texture views made over a texture whose home at their address changed since, kept to be made again before a draw reads them".

**Test, the pending case of `the_worlds_calls_run_through_our_tables_on_warp` (gfx `tests.rs`):**
- A view made over a texture at its address is noted, and a copy of it is noted too.
- The home cleared: both are kept as replaced (counter +2).
- At the next check: made again null and kept, since no texture is there.
- A new texture there: both are made over it, not null, and noted again.

## 2. The card-level test (case 5 of `states_on_homes`)
- **Setup:** two 64 KiB pages of game memory, opened as one heap with one buffer: what the planner's run gives in PC memory.
  - Slot 133 makes the game's object over both pages: one real resource, **one part**.
- **The compute pass:** the kit's program, its root UAV bound at the home's address plus 0x10010, past the first page, writes the record (1, 2, 3).
- **The indirect call:** ExecuteIndirect with the dispatch signature reads the arguments through the object at byte 0x10010.
- **Checked:** the four values the indirect dispatch wrote (3000..3003), and no debug-layer error. **[V: test]**
- **What it does not test:** a descriptor-table UAV view (slot 71) over both pages. The root UAV goes through `gpu_at`, the same home lookup. **[I that slot 71 resolves alike: it goes through `home_at` → `home_covering` over the same home]**

## 3. Run 32's four scattered records
**What the log shows:** "a placeholder-area record of N pages found no free run in 11033" for 128, 181, 64 and 181 pages.
- The 4 card homes match them one for one ("given a card home" = 4).
- No "has bytes in PC memory at its making" line, and no "PC bytes changed" line. **[V: `run32.log`]**
- So they are whole, on the card. What they lose is the console's aliasing for them: four records' bytes in card memory (about 35 MiB), and no sharing with later groups.

**Can they get a run:**
- **A second pass: no.** The planner maps a record's pages and makes its object at the pick, inside the group's loop (+0x2474074, +0x24740d0), so a later pass cannot move them. **[V: the listing in w-r3m §6]**
- **A larger first run kept for them: not safely.** The table is `total` bytes, allocated by the game at the planner's peak. At each group's end the game writes `table[index] = 0` for every page of the ending records (+0x2474134). An index past `total` would write past the game's block. **[V: the listing]**
- **Placement that knows lifetimes makes misses rarer.** The record's lifetime is in its description: its start group at +0x10 and end group at +0x14, which the planner compares at +0x2473fba and +0x2474109.
  - The site could pass rbp instead of one register and read the record through the frame: `[rbp-0x48]` is the record, and `[[rbp+0x10] + rdx*8]` is its out array.
  - Records ending at the same group can then be placed beside each other, so a group's end frees one run rather than holes.
  - It cannot rule a miss out: the planner sizes the table at the peak of pages, not of runs.
- I have not built it: with form (a) under the four, nothing is cut or stale today. Say if the 35 MiB or the aliasing matters and I build it. **[I for the share it would close]**

## 4. Update for lane I1's r3j §3: a view made again outside its format's cast class (`5443e2d`)
**The invariant lane I1 named:**
- `remake_pending` makes a replaced view again with the game's old description.
- A replacement happens when the game describes another format family at the address.
- So the old format can lie outside the new texture's castable list, which is an invalid view on the PC.

**Already in place, and what was missing:**
- The SRV path already made such a view null: viewcache's `format_fits` (gate4y: a BC1 view of a BC7 texture).
- The UAV path does not check the format at all.
- Neither kept the view pending, so a texture it fits later would never get it.

**The fix (gfx `lib.rs`, `viewcache.rs`):**
- During a remake (a thread flag set by `remake_pending`), `outside_class_at_remake` answers a texture whose class does not hold the view's format as **no texture**.
- The existing no-texture path then makes the null view and keeps it pending (`MADE_NULL`).
- Counter: "views made again over a texture whose format family is not the view's (made null and kept: the PC refuses the view)", first 16 logged.
- The check is `format_fits` on the format as the view paths take it (`pcrange::format`, `packed_view`, `texture_view_format`), asked through a new `viewcache::in_class`.
- A first making keeps today's path.

**What "family" means here:**
- gfx makes every texture castable to its format's whole **size class** (textures.rs: R8G8B8A8, R10G10B10A2, R16G16, R32 and the rest of the 32-bit formats are one class).
- So "another family" in stream's sense is outside the class only when the size changes. An R8G8B8A8 view over an R32_FLOAT texture is a legal cast here. **[V: `CLASSES`]**

**Test (the pending case, under the debug layer):**
- The view (R8G8B8A8_UNORM_SRGB, 32 bits) over a texture replaced by an R16_FLOAT one (16 bits).
- The check holds for the same family and fails for the other.
- The remake is null and kept, not noted, with no debug-layer error.

**Not fixed, outside 2B:** the UAV path's first making of a view does not check the format (viewcache `uav`, the null rule at its `let null`), unlike the SRV path. **[V by code]**

## 5. mem's tests: the abort once in four, named
**The test and the stop:**
- The test is `tests::the_card_reads_game_addresses_at_their_homes`.
- The stop is mem's `gap!("mem: a placeholder-area range lost its address")` in `resources::to_upload`. In a crate's unit tests a stop ends the process with exit 3 (`host::stop_now` → `TerminateProcess`). Its line goes to standard error through the harness's capture, which is lost when the process ends: "exited 3 with its output lost".
- **How I named it:** a temporary probe in `host::stop_now`, not committed, wrote the stop's name and thread to a file. 2 aborts in 6 parallel runs, both this test's thread. **[V]**
- **When it shows:** only with the output captured and tests in parallel. Uncaptured, 52 runs and none; serially, none.

**Why it fails, from the code:** to_upload moves a placeholder range onto a GPU upload heap at the same address:
- unmap the game's pages;
- `free_range` (the address becomes free);
- `fence` (reserve every other hole of that size);
- make the heap;
- if the heap is refused or lands elsewhere, take the placeholder back with `VirtualAlloc2(.., va, ..)`.
- Between the free and the heap's mapping, or the take-back, **any other allocation in the process can take the range**: another test's thread, the harness's capture buffers, WARP's threads. The fence covers only the holes that exist when it runs.
- If the take-back fails, the stop fires. **[V by code; I that a concurrent allocation took it in the tests]**

**The same fault in a run:**
- `run27.log` (form (b)): "the placeholder at 0x5505b0000 could not be taken back: Not enough memory resources … (0x8007000E)", then "WENT ON mem: a placeholder-area range lost its address", and the 64 MiB piece "stays in PC memory".
- That range has no placeholder after it, so a later map of a page there fails. The game traps on a failed one-page map at +0x2474680, run 27's trap. **[V: the log lines; I for the link]**
- In the PC-memory form (the default now), to_upload returns at once, so runs since 28 do not reach it.

**Fix by class (not built here; for form (b), (ii), with its boot wait):**
- The move must not leave a game range without its placeholder. One way: fence before the free, and keep the range reserved by mem itself until the heap is made, through a mapping the driver can replace. Direct3D 12 heaps take no address, which is why the fence exists.
- Or move the area's pieces before the game's threads run (at its reservation).
- For the test: run the move test alone (as the `probe` tests are run), or give it the PC-memory form.
