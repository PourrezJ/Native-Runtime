# Lane W, round 3f: hand-back (C21, a buffer view across homes)

**Result:** the asked form, a reserved buffer with its tiles in each page's section heap, is refused by Direct3D 12. **Nothing changed in `covering` or `view_at`.**

**The refusal:**
- Test `mem::scatter::tests::tiles_refused_in_heaps_opened_over_pc_sections` (ignored: it removes its device, so it runs in its own process with `cargo test -p mem tiles_refused -- --ignored`).
- The runtime says, verbatim: "UpdateTileMappings does not work with cross-adapter shared heaps."
- The device is removed with it.
- A heap opened over a PC section (`OpenExistingHeapFromFileMapping`, mem's slow form) is a cross-adapter heap: flags 1057, with SHARED_CROSS_ADAPTER set. So scattered PC pages cannot be one buffer by tiles. **[V on WARP with the debug layer; I for the 3080: the message is the runtime's, not WARP's]**

**Branch `lane3/w-scatter`** (from `orch` 32701df): commit `900c16e`, which adds `crates/mem/src/scatter.rs` (the test and a module note) and the `mod scatter;` line.
- `cargo test -p mem`: `ok. 39 passed; 0 failed; 28 ignored`, plus the doc and other targets ok.
- The ignored test passes alone.
- No game run, nothing pushed, cargo at idle priority.

## 1. The game's half

**XMemMapPhysicalPagesScatter is the texture streamer's tile mapper, not the placeholder area's.**
- X-73: its one caller `FUN_140f2c470` (site +0xf2cc3e) maps each {slot, tile} at `va = [0x149e1dac0] + (tile << 16)`, the streaming window base of X-76. `FUN_140b18dc0` unmaps the same list.
- So run 11's 301–380 scatter calls are stream's window, which already has its own home: stream's reserved buffer, `set_outer_homes_filled`.
- **I1's "scatter" attribution for C21 does not hold.** **[V: X-73 verified, every instruction of the loop]**
- Whether the game maps one physical page at two addresses, and whether the processor reads or writes these buffers, is **not read** this round. These two facts decide which card form can work.

## 2. Our half: three candidates for the short home, each with its own PC form

Run 11 has `placeholder-area resources kept in PC memory = 1` of 642 made, and 657 homed in card heaps of their own. Run 14 is the same: 642, 657, `VICTORY_MEM_POOL_IN_PC=1`. Also `buffers asked inside a texture's home` = 6,162 (run 11) and 6,609 (run 14). The 24–60 lines carry no address, so the class is **open** among:

| | The short home is | Why it fits | The PC form |
|---|---|---|---|
| A | a **texture's card home**: the buffer view aliases a render target's memory, e.g. 1920 × 1080 × 4 | `covering` passes a texture's home over and falls to `region_home`, i.e. PC memory. But the bytes are in the texture's card heap, so the PC memory is stale whatever its length. | The buffer and the texture placed in **one card heap** over the allocation (heap tier 2 allows buffers and textures in one heap), the buffer over the whole of it. The texture's bytes are the PC's layout there, not GFX10's. |
| B | a `view_at` run in the **write-only placeholder area** (pages from several sections) | Lengths are whole 64 KiB pages. | Not by tiles on PC sections (refused). Only with the pages' bytes in card heaps: the default-mode pieces, GPU upload heaps at the game's own address (`to_upload`, off when `VICTORY_MEM_POOL_IN_PC=1`, as in runs 11 and 14), where a view inside one piece is one buffer and one across pieces is still cut. Or card tile pages per physical page, with the processor's writes carried. |
| C | a resource's home inside a **graphics read-write commit** (Plain, card-only, 30 and 32 MiB) | It is I1's own failure path: inner too short, no enclosing home, `region_home` none for card-only. Lengths are page multiples because mem rounds each resource there to 64 KiB (`resources::made`). | **One card heap for the whole commit**, every resource the game makes there placed at its offset in it, and one buffer placed over all of it, set as the commit's enclosing home (`set_outer_home`). Then any view in the commit is one resource. This is the standard PC form for one console allocation holding several resources. |

**[I for which one; V for each path in the code: `covering`, `region_home`, `resources::made`, `card_only`]**

**What I1's run 14 line decides** (`gfx: a buffer of N bytes at A with no home over all of it`, with the home's kind and `mem::describe`):
- "texture" → A;
- the region named "write-only placeholder area" → B;
- "graphics read-write commit" → C.

Run 14 as it stands does not carry the line: it has 60 cut lines with sizes only, the same twelve shapes as run 11.

## 3. Decision for you once run 14's lines arrive
- **If C (or A):** I build the one-heap form for card-only commits in mem.
  - A card heap the size of the commit, made at its first resource. gfx's card resources for that commit are placed in it (gfx asks mem for the heap and offset), and one buffer over the heap is the commit's enclosing home.
  - Tests on WARP with the debug layer: a buffer view across two resources reads both, and a texture placed in the same heap aliases with no message.
  - It touches gfx's making of card-only resources, so it is a gfx and mem change.
- **If B:** the form needs your call on the placeholder area's mode. `VICTORY_MEM_POOL_IN_PC=1`, which runs 11 and 14 use, cannot give one buffer over pages of several sections. The default pieces mode can, within one 32 MiB piece.
