# Lane W, round 3m: hand-back (stale addresses in the placeholder area; what a game list can still read once releases happen; the cut views' kinds; form (a) built)

**Result:**
- **Branch `lane3/w-r3m`** (from orch `c63d59b`), commits `16abbdc` (the diag lines (§1, §3) and form (a), §4), `d71a606` (the planner fix, §6) and `a25a195` (the remap counter scoped to the area). **Apply them together with §6's site line in `sites\mem.patches.txt`:** without the site, `16abbdc` alone turns form (a) on for every scattered card-written buffer. Tests at idle priority: mem `ok. 43 passed; 0 failed; 27 ignored`, stream `ok. 85 passed; 0 failed; 2 ignored`, gfx `ok. 77 passed; 0 failed; 9 ignored`. `cargo build --profile diag -p app` Finished with both commits. The fix for the area's scattered pages (your later ask) follows as its own commit and section.
- **(1) Stale after a remap: possible by code, at three places;** none sees a map event.
  - mem's lookup is fresh: each lookup resolves the page mapped at the address at that moment.
  - The three callers keep its answer: a view at an address (at its making), a buffer resource's parts (at its making), and a bind (until the list runs).
  - In runs 22 to 26 and run 28 (the counter's line absent from each log; listed as gone in `run28.verdict.md`), in the PC-memory form, no page was mapped or unmapped under a live area resource. In run 27 (the area on the card) that happened 800 times.
  - Views at bare addresses were not counted until now. This round adds that count (§1).
- **(2) Releases a game list can still read: two classes, named by code (§2).**
  - **(A)** A list the game executes again without a reset (run 26: 1,403 times) stops holding releases at its first submission. Its later executions can read anything released after that, including the resources its own recording uses. **[V by code]**
  - **(B)** A game descriptor written before a texture or copy was let go still names it after the release. Nothing remakes it. **[V by code; I that the game binds one]**
  - Both ran for the first time in run 26, because card marks passed for the first time. Run 26 released 34,340 resources, 4,748 textures dropped for one made anew at their address, 24,112 card copies, 15,004 texture tiles, 9,856 window tiles and 25 tile heaps.
  - Run 28 ended in a device reset: 0x887A0007 at about 100 s, submissions taking 1.5 s, the card 1.6 GB over its budget. The game then hit its own trap. **[V: `run28.follow.txt`; I that run 26's vanish is the same]**
- **(3) The cut line** now gives the kind of view, the flags, whether the card writes it, and the live resource it lies in. Run 22's 24 cuts cannot be classed from its log: the same 12 views, twice each, at the same section offsets in runs 22, 26 and 28 (§3).
- **(4) Form (a) is built where it is consistent: at the buffer's making, not at the view (§4).** Form (b) is out per run 27.
- **(5) The cut-UAV lead:** the logs cannot place an indirect record inside a cut view's lost tail (§5). Run 28 showed no huge record, but run 29's sixth family (Console69, values 0xFFFF0021…) and lane I2's F24 (run 22's ptfx record holds a sort's (float key, index) pairs: the right pages, never written by the card) support it.
- **(6) The fix that makes a view over the area whole: (i), in the game's own page planner (§6).** The area is a transient-memory aliasing planner. Each record (a transient resource) has an address range of its own; the planner hands it pool pages one at a time from a turning cursor, which scatters them.
  - A patch site makes each record take one run of the pool's pages.
  - The effect: contiguous address is contiguous section, no view is cut, a buffer is one part, and nothing can go stale. The memory used is the console's, aliasing included, and no bytes are copied.
  - Commit `d71a606` (mem `ok. 44 passed; 0 failed; 27 ignored`; `cargo build --profile diag -p app`: Finished), plus one line for `sites\mem.patches.txt` (§6). I took it over (ii) and (iii); why is in §6.
- No game run, nothing pushed; cargo ran only with no `scratch\port\CARD-RUN`, at idle priority.

Each statement is marked **[V]** (verified) or **[I]** (inferred).

## 1. Every place an address in the area becomes (buffer, offset), and when
**How mem resolves a home in the PC-memory form (`VICTORY_MEM_POOL_IN_PC=1`).** A placeholder address's home is `homes::region_home`:
- `pages.view_at(va)` gives the section, offset and contiguous length of **the page mapped at `va` now**.
- The section's opened heap and its one buffer give the home.
- It is worked out at each lookup; nothing of it is cached by address. **[V: mem `homes.rs` `find` → `region_home`]**

| Caller | When it turns the address | Kept until | Sees a map event after it? |
|---|---|---|---|
| A view at an address: SRV (gfx slot 70 `dev_view_at`), UAV (slot 71 `dev_uav_at`), through `home_at` → `home_covering` / `home_for` | At the view's making | The game writes that descriptor slot again. `viewcache` keys by real resource and offset, not by address, so it adds nothing stale of its own | **No.** The descriptor names the old section page **[V]** |
| A buffer resource at an address (slot 133 `dev_create_at`): `home`, else `home_covering`, else `home_parts` (one part per contiguous run) | At the resource's making. Its parts (`pre(o).parts`, a OnceLock) never change | The resource's life | **No [V].** mem counts maps and unmaps under a live area resource (`resources::count`, on every map event). In the PC-memory form that is 0 in runs 22–26 and 28; in run 27 (the area on the card) it is 800 **[V: `run28.verdict.md` lists it as gone against run 27]** |
| ExecuteIndirect's arguments (`indirect.rs`): `part_at(args, off)` on the game object | At the call's recording, from the object's parts | As above | As above **[V]** |
| Binds by address: root views, vertex and index buffers (`gpu_at`) | At the bind, while recording | The list runs | **No.** A remap between recording and running is missed; on the console the card reads the mapping when it runs **[V]** |
| Pending texture views (`pending.rs`) | Made again once a texture's home starts at the address | — | Textures only, not this area's buffers **[V]** |

**The new counter** (mem `viewed.rs`): every buffer view at an address in the write-only placeholder area notes its pages. The streaming windows are left out, since they remap by design. Its cost is a global lock and a region lookup per view made at an address, until a run shows 0. A later map or unmap of a noted page counts once and logs its address (the first 16). The counter: "pages of a placeholder region unmapped or remapped after a view was made at their address (an upper bound: a view still live there reads the old page)".
- A page stays noted after the game writes the view's slot again, because views are not followed to their end.
- So a count means "a page once viewed was remapped". That is an upper bound on stale views; 0 proves there are none. **[V by code]**

**If it fires, the fix by class:** remake such views at the map event. gfx keeps, per page, the game handles of the views made over it and remakes them from their kept description: `pending.rs`'s pattern, widened from null views.

**Test `mem::tests::a_page_remapped_under_a_view_is_counted_and_a_lookup_names_the_new_page`:**
- Page A is mapped in the write-only placeholder area and a view is noted over it.
- A is unmapped, and B is mapped at the same address.
- The remap counts once, and a lookup at the address names B's section offset.
- So a use that resolves at the use sees the new page; a view made before does not. That is "map A, view, remap, use" at mem's level.

## 2. What a game list can still read once releases happen
Releases first happened in run 26, so every "given back once the mark passes" path ran for the first time there. Run 26's counts: "resources released at a fence" 34,340; "card marks passed" 21,589. **[V: `run26.log`]**

### (A) A list executed again without a reset stops holding at its first submission [V by code]
- **What happens:**
  - gfx `submit` removes each game list from `OPEN_LISTS` and moves its holds to the queue at that submission's value. That includes `hold_with_list`, the resources its own recording uses.
  - `queue_execute` counts lists "executed again without a reset since their last execute": 1,403 in run 26, once a frame (gate6q).
  - So between a list's first and later executions:
    - a card mark made then passes once the queues pass the first submission;
    - a resource let go then is released;
    - the resources its own recording uses are released after the first submission completes.
  - The second execution reads the same recording: released resources (a fault), or tiles given to another texture (a wrong picture).
- **Which of stream's paths depend on it:** all of them, as run 26 counts them:
  - `drop_texture`: 4,748 "textures made anew at an address whose texture was of another format family or fewer levels";
  - `free_copy`: "card copies freed" 24,112;
  - `free_levels` tile take-backs: 15,004;
  - `window_out`: 9,856;
  - tile heaps released: 25, and 1,207,959,552 bytes over the budget;
  - small heaps.
- **Fix by class (gfx's list holds; lane I1's area):** Direct3D 12 needs what a closed list references to stay valid for as long as the list may be executed, which is until its reset or release.
  - So a list should hold from its first recorded call until its **reset or release**, not until its submission. Its holds go to the queue at each submission's value, and are kept for the next one.
  - Lane I1's fix stays: a reset ends holding, so an idle reset list holds nothing.
  - Run 26's "executed again without a reset" lines name one list address each time (0x29e5e24c8b0), so this is one list a frame; what it records decides whether (A) matters.
  - Its cost: a list submitted and not yet reset holds what is released meanwhile.
  - The gauge that proves it: the age of the oldest list submitted and not reset.
  - Not built here: it is gfx's submission path.

### (B) A descriptor written before a release still names what was released [V by code; I that the game binds one]
- **What happens:**
  - `drop_texture` and `free_copy` clear the home and let the resource go after the lists recorded so far (`let_go` → `release_after_recorded`).
  - A descriptor the game wrote before that into its own heap still names the resource. A list recorded later that binds it reads a released resource.
  - The view cache keeps a reference only until its 64-present sweep finds itself the last holder.
  - Nothing remakes such descriptors: `pending.rs` remakes null views only, and `on_homes_changed` feeds only memdir's page names.
- **When it matters:** on the console a descriptor names an address, and a texture made anew there is what it reads. Run 26 made 4,748 anew where the old one was dropped.
- **Fix by class:** when a texture's home at an address is replaced, gfx remakes the game descriptors made over the old one at that address, from their kept descriptions. This is `pending.rs` widened from "no texture yet" to "another texture now". Not built here.

### Paths that are safe [V by code]
- **Staging chunks:** only the copy queue reads them. Runs come back at its fence, and a chunk goes only when wholly free.
- **Texture tile runs and window tiles:**
  - Unmapped first (`Op::Tiles` with no heap), on the copy queue in order. The run comes back after the copy fence and the card mark; a heap goes only when wholly free.
  - A later read through a live texture reads null tiles, which is defined at tiled-resources tier 3.
  - The exception is (A): a re-executed list reads a run given to another texture as the old one's. That gives a wrong picture, not a fault.
- **Small-texture heaps:** a heap goes when wholly free, after the texture is let go and the mark passes.
  - The view cache may still hold the placed texture then. That is safe only if a placed resource keeps its heap alive. **[I: not checked this round]**

### Run 28's exit
- The device was reset: "device removal reason … 0x887A0007 … The GPU will not respond to more commands", at about 100 s.
- Before it, the card ran 1,522 ms a frame (median) with card in use 10,765 MB against a budget of 9,187 MB. Then came the game's trap at +0x2474606.
- Run 26's last lines show the same: compute submissions of 1.5–1.7 s just before it vanished at 123 s. **[V: the logs; I that run 26 is the same reset]**
- (A) and (B) are each a way to such a reset; so are an indirect call's huge size and the card over its budget. The next run tells them apart with the release gauge above.

## 3. The cut line (2)
- **Each cut view at an address now logs:** "gfx: the cut view at A (N bytes) is an unordered-access view / a shader-resource view; what lies there is described as W bytes, flags F: the card writes it / only reads it; inside the live resource at B (L bytes[, homed on the card]) / under no live resource (a view at a bare address)".
  - "Writes it" means a UAV, or a resource the game describes with ALLOW_UNORDERED_ACCESS.
  - Two new counters, one for UAVs ("the card's writes past the cut are lost") and one for SRVs. The first 32 are logged.
- **Run 22's 24 cuts carry neither kind nor flags, so they are not classed.**
  - They are the same 12 views, twice each, at the same section offsets in runs 22, 26 and 28. The game makes them the same way every run.
  - Their sizes (8,294,400 = 1920×1080×4; 3,932,160 = 1280×768×4) read like screen-sized buffers. **[V: the three logs; I for what they are]**
  - The next run's lines name each one, and say whether a slot-133 object lies under it, which is what form (a) needs.

## 4. Form (a), built at the buffer's making
**Why not at the view:**
- A home registered when a UAV view is made serves only the lookups after it.
- The buffer object, its parts and the indirect call's reads were fixed at its making (a OnceLock), and so were earlier views. They would keep naming the PC pages while the card wrote the card buffer. **[V by code]**

**What is built (mem `resources.rs` `made`, `wants_card_home`):** a buffer the game makes in the write-only placeholder area kept in PC memory gets a card home of its whole length when all of these hold:
- it has ALLOW_UNORDERED_ACCESS;
- its pages are **not one contiguous run in the section** (`pages.view_at(va)`'s run is shorter than its length);
- no registered home lies in its range.

**What follows:**
- mem answers `ResourceHome::Card`, and gfx's existing card arm makes the committed buffer and registers it (`set_home`).
- Every later view (`home_covering`), the object's one part, the indirect call and binds then resolve to that one memory, so its views are not cut.
- It goes at the release: `resource_released` clears the home, as for card targets.

**What stays as before:**
- A buffer in one page run stays a window of the area, so the small buffers the game views past their length (X-703) are untouched.
- The area on the card (`in_pc` off) is untouched.

**First-use checks, so the cost of a wrong case shows:**
- "card-homed buffers over scattered pages with bytes in PC memory at their making (not carried: the card home starts empty)": one sample per 64 KiB page at the making.
- "card-homed buffers over scattered pages whose PC bytes changed while they lived": the samples read again at the release. It fires if the processor, or the card through a view made before, wrote where the buffer's readers no longer look. The first 16 of each are logged.
- The ceiling (a `ponytail:` note): a buffer that lives to the end is not checked again.
- The count of buffers given such a home: "buffers the card writes over scattered pages … given a card home of their whole length".

**Test `mem::tests::a_card_written_buffer_over_scattered_pages_gets_a_card_home`:**
- Two pages that are not neighbours in their section, mapped at adjacent addresses: a card home.
- Not card-written, the area on the card, inside one page run, or two pages in section order: none.
- It tests mem's rule. gfx's card arm for buffers is the existing one used for the card-only regions; no gfx test this round. **[V for what it covers]**

**Not covered:** a cut view with **no** slot-133 object under it (a view at a bare address). The live-resource field in §3 shows whether there are any. If there are, the view-time form is the next step: a card home over the view's span, registered before any object is made over it.

## 5. The cut-UAV lead, checked against the logs
- **What cannot be checked:** the indirect census gives each family's offset in its buffer, which is the section (for example "+0x4e33f98 … custom heap (CPU pages 3)"). The cut views' lost tails are game-address ranges over scattered pages, so a record cannot be placed inside a lost tail from the logs. **[V: `run28.indirect.tsv`, the cut lines]**
- **What changed in run 28:**
  - In all 10 families (11,063 calls in the largest), "huge" is 0; the largest records are [6573,1,1] and [1024,1,1].
  - The garbage families the census showed earlier are not among them.
  - So in run 28 the stop was not garbage sizes. **[V]**
- **Since then:** run 29's Console69 family at +0x35f8f80 reads [4294901793, 4294901797, 4294901798], and lane I2's F24 reads run 22's record bytes as a sort's pairs on pages the card never wrote. Both fit the lead.
- **Status:** the lead stays [I] until a run with §6 in. With form (a) in, a card-written buffer over scattered pages is no longer cut. The next run's indirect census and cut lines show whether garbage sizes come back.

## 6. The fix for the area's scattered pages: (i), in the game's own planner
**What the game does [V: xscan of the exe; B-01.14, X-71, X-72].** The function that reserves the write-only placeholder area (B-01.14's call at +0x2473ee9) is the area's planner. It has one call site (+0x24738fe) **[V]**; that it runs once a game is **[I]** (its caller has two callers of its own, +0x2473601 and +0x3239282).
- **Setup:**
  - It reserves the area: one address range per record, each record a transient resource of a 0x18-byte entry with its size at +8.
  - It zeroes a byte table of `total` = the planner's peak pages (1 = in use).
- **Per lifetime group, for each record of the group:**
  - It takes `size >> 16` pages, **one at a time**: the first free byte after a turning cursor, wrapping, and index 0 when none is free.
  - It maps each page at the record's next 64 KiB with the one-page `XMemMapPhysicalPages` (+0x2474660). That function's `int3` at +0x2474680 is **run 27's trap**: a map our layer refused, in form (b).
  - It makes the record's object (+0x24740d0).
- **At the group's end,** it frees the pages of the records that end there, for the next group.
- **Where the pages come from:** a fixed array filled by `XMemAllocatePhysicalPages(0x280, n)` (X-71; the allocator has one call site, +0x1d488bf). One allocation is one section in mem, with page k at section offset k × 64 KiB **[V: mem `pages.rs` `alloc`, `lookup`]**. That the whole pool is one allocation is **[I]**: every cut line names section 0. If it is not, a run across the seam of two sections is still cut, and the cut line shows it.
- **So:** records whose lifetimes do not overlap share pages (aliasing), and a record's pages come out in whatever order the cursor finds them. That is row G's "the game maps the area's pages in an order of its own", and the cut views' cause. In the PC-memory form nothing is remapped after setup (MAPS_UNDER = 0). **[V]**

**Why (i) in this form, and not (i) as worded, (ii) or (iii):**
- **(i) as worded** gives each address its own section page at (address − base). The area is 3,622,400 KiB, and the planner maps every record's range, so that section would be committed whole: about 3.5 GB of new commit on top of the pool's own section. Run 29 had 4.5 GB free.
  - It would also undo the aliasing: records the console overlays would get their own memory.
  - The page-identity question (is a page read before it is written?) does not arise in the planner's form: no page moves.
- **(ii)** maps pages into pieces by copying their bytes in, and run 27's trap is a refused map there (above). The boot wait is not explained by this round's reading.
- **(iii)**, form (a) (`16abbdc`), stays as the fallback for a record that cannot get a run.
- **This form:** the picker loop (+0x2473fff, 91 bytes; nothing outside it jumps in, every branch target in it checked with `--refs`) becomes an inline call to mem's `area_pages_picked(out = r13, table = r14, count = rsi, total = rbx)`.
  - The record takes the **shortest free run that holds it** (best fit, to keep long runs for long records) and marks it.
  - With no such run, it takes the game's own result: free pages in order, index 0 when none is free (unmarked).
  - The cursor (r12) is left as it was; it only speeds the game's search.
  - The pages and their aliasing are the planner's own, so the memory used is the console's.

**The site line (for `sites\mem.patches.txt`; game-derived, so not in the tree):**
```
mem_area_pages 0x2473fff 91 8691eb34e1648d0c inline-call mem_area_pages r13 r14 rsi rbx  # B-01.14, X-71: the placeholder area planner's page pick (lane W r3m)
```
- Hash: FNV-1a 64 of the file's 91 bytes at that RVA (`4139fc73…75a5`), the same function host checks.
- Registers at the loop head: rcx = 0 (+0x2473ff6), esi = pages (+0x2473ff8), r13 = the record's out array (+0x2473ffb), r14 = the table, rbx = total (+0x2473f9b).
- After +0x247405a: rcx, rdx and r8 are written before they are read, and r12 is only the cursor. **[V: the listing]**

**What a run should show:**
- "placeholder-area records given one contiguous run of the pool's pages" counts up.
- "… given scattered pages (no free run long enough)" stays at 0, or the first 8 are logged.
- No "a buffer view of N bytes … over a home that holds M" cut lines in the area.
- No "host: site mem_area_pages … does not match" line. If the hash fails, host goes on unpatched and form (a) is what runs.
- "buffers the card writes over scattered pages … given a card home" at 0: with every record in one run, form (a) never fires.
- The indirect census without huge records.

**Test `mem::tests::an_area_record_takes_one_run_of_pool_pages_and_is_one_home`:**
- Best fit: 3 pages go into the free run of 4 rather than the run of 2, and the run of exactly 2 is then taken.
- No run: free pages in order, then index 0.
- One pool allocation's pages mapped page by page at a record's addresses, as the game does: a run is one home over the whole record, and the game's out-of-order pick (pages 3, 0, 1) ends the home at the first page.

**Not done:** the two card-level tests you named.
- "A view across two pages mapped out of order writes and reads all its bytes": not written. The mem test shows the pages' contiguity, not a Direct3D view writing and reading every byte. `mem::tests::pool_in_pc_takes_unordered_access_and_waits_for_nothing` is the template.
- "An indirect call reads what a compute pass wrote past the old cut": needs a WARP test through gfx slots 71, 133 and indirect together. Not written this round. **[V for what the test covers]**
