# Lane I1, round 3d: addresses the game hands us with no home of the right shape

Branch `lane3/i1-addresses` (worktree `native-lanes\c-gfx`), from orch a4821c3 (`git merge orch`: already up to
date). One commit, `45fe051`. No questions are open. Nothing was pushed. No game or card runs were made.

Tests at `45fe051` (`--profile diag --offline -j 6`, idle priority) [verified]:
- gfx, three runs, each `test result: ok. 58 passed; 0 failed; 8 ignored`;
- host (verdict rows) `ok. 34 passed`;
- `cargo build -p app` not run this round (gfx and host only changed; the app links them unchanged).

**What is owed:** the game half of "whose allocation" from the exe, the X ledger and the console driver (Ghidra 8092).
- No ledger, exe or driver read was made this round.
- The X numbers below come from gfx's code comments.
- The allocations are named from run 11's log and our own lookups only.
- The console's answer to C5 (a CBV's slot gives its address to 0x101) and to C2 (OOB_SELECT for raw views) is
  **unvalidated**.

The six rows are four classes. Two of them (C5 and C23) have a fault on our side, and both are fixed at the one place
every copy and every constant-buffer view passes. One (C2) is not an address class. One (C21) is a buffer over scatter-mapped pages, classed from the
log; its fix is mem's. The two root-view rows (C10, C1) are 0 in run 11.

| row (run 8 / run 11) | class | what was wrong | done |
|---|---|---|---|
| C23 "a buffer view off the 16-byte line outside the view table (no remainder slot)" 1,451 / **5,252** | a view staged in a CPU-only heap | the stop was wrong (the remainder has a home: SIDE). The real gap: a copy **between two CPU-only heaps** carried only the twin; the remainder, facts, title address and owner were lost, so a later copy into the table carried zeros | fixed: every copy carries all of them; the stop is now a counter |
| C5 "a view-address word with no buffer view's address behind it" 120 / **120** | slots whose address was never set | slot 17 (constant-buffer view) **never set the slot's title address** (nor cleared a stale one). Also the heap-to-heap copy above lost addresses | fixed: slot 17 sets it; copies carry it. The contract line now names what gfx wrote at the slot. **Pipeline 255, the pass the card is stuck in, is one of them**: it reads memory by these addresses |
| C2 "a buffer entry with fewer bytes than the program reads" 1,937 / **2,030** | not an address class | the program's static reach (its widest instruction, from the view's start) is 4 bytes past the game's **own** described size (one case: 12) | both halves below; no fix (the open part is the out-of-bounds answer per dword) |
| C21 "a buffer view across homes (cut to its home)" 24 / **24** | one buffer over several homes | buffers of 3.9 to 25 MB whose home at their start holds 0.4 to 7.9 MB, and no enclosing home covers them | classed: every cut length is a whole number of 64 KiB pages, a scatter mapping's end. Fix (a reserved buffer over the range) belongs to mem; the addresses are logged for the next run |
| C10 "a root view at an address with no home (bound to the sink buffer)" 2,363 / **0** | a root view inside a texture's home | - | 0 in run 11 (below) |
| C1 "a root view with no home or under 16 bytes behind it" 186 / **0** | the same | - | 0 in run 11 (below) |

## C23 and C5's copy part: a view staged through the game's CPU-only heaps

**What the game does.**
- The game makes views in its own CPU-only descriptor heaps and copies them into the view table: slot 24, and the six
  inlined copies (X-241).
- Run 11 made eleven CBV/SRV/UAV heaps of 3,128 slots with flags 0 (not shader-visible). The only shader-visible
  CBV/SRV/UAV heap is the view table (1,245,184 slots at 0x2d890000 in run 11, X-231).
- The game keeps its own free list in those heaps (X-548, X-549), so their handles are memory of ours that stands for
  the driver's.
- Nothing is read by a shader in a CPU-only heap. Whatever a view carries has to reach the table through copies.

**What Direct3D 12 needs.**
- A raw buffer view must start on a 16-byte line (error 31, then the device removed). gfx makes it from the line
  below and keeps the 4, 8 or 12 bytes in a remainder table, indexed by host slot. Converted programs add that number
  to their offsets.
- A CPU-only heap has no host slot in that table. gfx keeps the remainder, facts and title address of such a handle
  in `views::SIDE` and `SIDE_ADDRESSES`. A copy into the table took them from there.

**What was wrong.**
1. `set_view_remainder` (slots 18, 19 and 70 through `raw_span`) and slot 17 stopped with "no remainder slot" for every
   view off the line in a CPU-only heap. That was 5,252 in run 11: 4,122 of them 8 bytes off, 1,130 of them 4 bytes off.
   The stop was false, because SIDE held the remainder.
2. `dev_copy_descriptors_simple`'s branch for two CPU-only heaps called only `views::carry_twin`.
3. `views::copy_remainder` set the remainder, facts and owner only for a destination in the table.

So a view copied heap → heap → table reached the table with remainder 0, facts 0 and address 0. A program then read
its bytes 4, 8 or 12 bytes early, with no facts and no view address: a read of garbage from a record.

**Fix by class (`views::copy_remainder`, the copy every path but `copy_descriptor` takes):**
- It now carries the twin, title address, remainder, facts and owner for any destination: in the table to the host
  slot, outside it to SIDE.
- The branch for two CPU-only heaps calls it for each descriptor.
- Both stops are now one counter: `gfx: buffer views off the 16-byte line in a CPU-only heap (the remainder kept by
  handle; a copy into the view table carries it)`. It is a verdict row.
- `copy_descriptor` (the six inlined copies) already carried everything.

## C5: a view-address word reading a slot with no address

**What the game expects.**
- Engine user data 0x101 and 0x102 (`UserKind::ViewAddress`) is the title address of the buffer descriptor at byte
  `in_param × 4` of the table.
- On the console a constant-buffer view is a buffer descriptor at its address like any other (the game addresses its
  constants in its one graphics heap by view offset, X-416). So a word read at a CBV's slot is the CBV's address.

**What we did.**
- `views::address` is set by slots 18, 19 and 70 for buffer views, and cleared for texture views.
- Slot 17 (`dev_create_cbv`) never touched it. A CBV's slot gave 0, or a stale address from the view written there
  before.

**Run 11.**
- 120 lines over 40 pipelines. Each names a ring slot of the view table (for example 0x2f5ca6a0 = game slot 957,749,
  in the ring [360448, 1245184)), read through table parameter 1.
- **Pipeline 255 (program 28830a01…, Cs) is on the list.** It is the pipeline the card is stuck in at run 11's stop
  ("THE CARD IS HERE … in or after pipeline 255"; call 8 of 12, [0xFC000000, 1, 1]; runs 11 and 13 the same).
  - Its view-address words, user dwords 13, 15 and 20 (`in_param` 16, 32, 48: entries **2, 4, 6** of table 1),
    were all 0.
  - Its `.bind` (run\native-cache-x20) has no `view 1 2|4|6` line. The program never reads those entries as
    views: it takes **only their addresses** and reads memory there by address (its `memory 254 …` line).
  - With 0 it addresses title memory from 0.
  - Pipeline 858 (c9ba3fca…, entries 1, 4, 7; call 7 of 12, just before) and pipeline 233 (cedd4718…, entries 1, 3,
    6) have the same form.
  - So this row is a direct way for the stopped pass to read and write the wrong memory. It stands beside lane
    I2's ring-fold finding (F14).
  - The address column is kept per **game** slot (`engine::addresses`), so the fold does not touch it.
- **The cause is not shown from the run.** The bind gives no access for entries read only by address, and run 11
  did not log the writer. The causes in our code that give 0 are the CBV path and the heap-to-heap copy above, and
  both are fixed. Run 11 has no game-written records ("from a slot gfx never wrote": no lines).
- If lines remain in the next run, the new detail names the writer: whether gfx wrote the slot, what it was made
  over, and its dimension (0 for a CBV).

**Fix.**
- Slot 17 sets the slot's address to the CBV's address (0 for a null one).
- Copies carry it (above).
- Diag: the contract line now says whether gfx wrote a view there, what it was made over and its view dimension
  (`views::written`, `owner`, `dim`). If any lines remain in the next run, they name their writer.

## C2: a buffer entry with fewer bytes than the program reads (not an address class)

**Run 11's 39 distinct lines.** The program's reach is always the game's size + 4:

| program reach | game's size | count | kind |
|---|---|---|---|
| 16 | 12 | 11 | Ps |
| 24 | 20 | 6 | Cs |
| 252 | 248 | 3 | Ms |
| 36 | 32 | 1 | Cs |
| 24 | 20 | 1 | Cs |
| 16 | 4 | 2 | Cs (pipelines 188, 346, 612; entry 1) |

**What the game means.**
- The "found" size is the game's own description: elements × element size from the view it made (`srv_facts`,
  `uav_facts`; raw = 4 bytes an element).
- "Expected" is xlate's static reach (`census::shape_reach`): the high end of the instruction's constant byte range,
  measured **from the view's start**, so with no remainder in it.
- So the program's widest load runs 4 bytes (one case: 12) past the end the game gave the view. This is the GFX10
  compiler's habit of loading a float3 as dwordx4, or a single dword as part of a dwordx4.
- No home is involved. The game sized these views itself.

**What each side answers.**
- **Console:** a raw buffer's range check on GFX10 is made per dword against the descriptor's record count. The
  dwords inside the view read the memory and the dwords past it read 0. The console driver's own value of
  OOB_SELECT for D3D raw and structured views is not read yet (Ghidra 8092, the driver's view writers).
- **PC:** the lift turns a raw `buffer_load_dwordxN` into **one** wide `ByteAddressBuffer.Load{N}(addr + rem)`
  (shader lift/memory.rs, raw path). Scalar loads are lifted one dword at a time. So the PC's rule for a load partly
  out of bounds decides whether the 12 in-bounds bytes survive: either per dword, or the whole load 0. That is
  not measured on the 3080, and WARP is not the 3080. The Direct3D citation is not read.

**Fix by class, if needed: in the lift, not gfx.** Lift a raw multi-dword load as N one-dword `Load`s. Each dword is
then checked alone, which is the console's per-dword answer on any card. Consequences:
- it changes every converted program, so the whole cache is rebuilt;
- it is the shader lane's crate.

Before choosing:
- read the console driver's OOB_SELECT for raw and structured views;
- or a card test (an orchestrator run) of a Load4 across a 12-byte raw view.

Nothing changed now.

## C21: a buffer view across homes

**Run 11's 24 lines** carry only sizes: views of 3,932,160 to 25,165,824 bytes over homes that hold 393,216 to
7,864,320 bytes. Among them is 8,294,400 = 1920 × 1080 × 4, a screen-sized buffer.

**Where it fails.** `home_at` (slot 70) asks `mem::home_covering(addr, width)` first:
- the innermost home (too short);
- then an enclosing home over the whole range (none);
- then the region's own heap (none: these are card-only commits, whose home is only the card resource made over
  them).

It then falls back to `home_for` (the short home) and `raw_span` cuts the view to that home.

**Console half.** One allocation, with resources placed inside it; a buffer over it reads all of its bytes.

**PC half.** A buffer view is one resource. Several placed resources' bytes can be one view only through a resource
placed over the same heap.

**The class, from run 11 without a run.**
- All 24 cut lengths are **whole multiples of 64 KiB**: 6, 12, 15, 26, 29, 59, 70, 77, 86 and 120 pages of
  65,536 bytes (12 distinct lines, each twice).
- A resource's end would not fall on that line every time. A page mapping's end does.
- mem's `pages::view_at` (the region branch for placeholder and part memory) extends a home only over the next
  mapped view **of the same section at the next offset**.
- Run 11 made 301 `XMemMapPhysicalPagesScatter` calls: pages mapped one by one into one virtual range.

So the class is **one buffer over pages mapped from several places**. One mapping on the console; several sections
(or non-adjacent offsets of one) on the PC, each opened as its own heap.

**PC half.** A buffer view is one resource. The standard PC form for one virtual range over scattered 64 KiB pages
is a **reserved buffer** whose tiles are mapped (UpdateTileMappings) to each page's section heap. stream already
does this for its window (stream card.rs, submit.rs).

**The fix by class** is in mem's lookup:
- `covering`, when a placeholder or part range runs past `view_at`'s extent, answers with a reserved buffer over the
  range;
- the tiles follow the game's maps and unmaps.

That is mem's machinery (lane S or the mem owner), not done here.

**Next run.** A new diag line (first 32) gives:
- each one's address;
- the size of the home at its start, and its offset;
- whether that home is a buffer or a texture;
- `mem::describe(addr)`.

It reads `gfx: a buffer of N bytes at A with no home over all of it`, and confirms the region kind before mem's
change.

## C10 and C1: root views at addresses with no home

**Run 8 (7c0bd22).**
- 2,363 root views bound to the sink: one address logged, 0x21df70dc870, because the line is logged once.
- 186 contract lines.

**Run 11.** Both are 0 (verdict: 0 of 24,361 draws, 0 of 6,943 checks). The counters are live: the same code fired
186 times and 2,363 times in run 8.

**What changed.**
- Run 11 was orch a4821c3 (runs\NIGHT-2026-11-28.md, 19:47).
- a4821c3 holds lane S's change to `mem::gpu_at`, the root-view lookup: an address inside a texture's home is
  answered with the memory under it instead of none.
- Run 11 counted 6,162 such asks (run 8: 4,917).
- That is the only change between 7c0bd22 and a4821c3 to the lookup these rows pass, so it is the likely fix.

**Not shown:** that run 8's address, 0x21df70dc870, was inside a texture's home.
- It is in the game's GPU range: run 8's texture views sit at 0x21d0a…
- The line is logged once, with no home or region beside it.

## For the next run

Read:
- the new counter `gfx: buffer views off the 16-byte line in a CPU-only heap …`: about 5,000 expected, and no WENT ON
  line;
- `gfx: contract: a view-address word …`: expected to fall from 120; any line left now names its writer;
- whether pipeline 255 still stops the frame ([0xFC000000, 1, 1]), with lane I2's ring-fold fix apart;
- `gfx: a buffer of N bytes at A with no home over all of it` (C21's allocations);
- C2's row: unchanged; it waits on the out-of-bounds answer.

## Tests

- New test `a_view_staged_through_cpu_only_heaps_keeps_its_remainder_and_address` (WARP):
  - an unordered structured view 12 bytes off the line is made in a CPU-only heap (counted, not a stop);
  - it is copied to a second CPU-only heap and then into the ring, and keeps remainder 12, its facts and its title
    address at every step;
  - a CBV's slot gives its address, a copy carries it, and a null CBV gives 0.
- Mutation check [verified]: with the twin-only heap copy put back, the test fails at "a copy between CPU-only heaps
  carries them" (left `(0, [0; 8], 0)`, right `(12, [257, 28, 16, 448, 0, 5768, 2, 0], …)`).
