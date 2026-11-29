## STATE AT RESTART (lane S, 2026-11-29)
- **Branches:** `lane3/s-cost` tip `b620ec7`, clean, nothing uncommitted (orch 21c960d merged as 746d1f4). `lane3/s-engine` = orch `21c960d`, notes only, no commit of its own.
- **Finished and gated: s-r3i** on `lane3/s-cost` at b620ec7: `cargo build --profile diag -p app` Finished; gfx 84, stream 85 and mem 45 passed, three times each; gfx with VICTORY_LAYOUTS=0 passed 84. For the orchestrator to apply **without `b25b4b4`** (the contract key fix; lane I1's 3734834 already put it in orch), keeping `b620ec7` (the guard that the state cases' fence values rise; case 7 now 28), `70bb88e` (the queue test's order and the readback guard), `20013ef` (the test panic line) and `ca5fac6` (the barrier counters).
- **Finished (files, no code):** s-r3j / ENGINE-MAP.md; PORT-CATALOG.md (489 rows, pc-r1's processor and GameInput rows in as inferred, the "fed from the machine" answer in section 3); the proposed ledger row below; the confirming hook line `mem_settings_copy 0x19f4e10 5 84ea26cd57a46469 call-hook` (export not written).
- **Half done:** none in code. Catalog: pc-r1's part C settings rows (sections 3 to 6) are not on disk yet.
- **Next step:** move pc-r1's part C rows in when they land (inferred until checked), rebuild with `lanes\s-engine\build_md.py` and the assembly, and take the next brief. Rebuild sources: `lanes\s-engine\cat-*.tsv`, `cat-head.md`, `tail.md`.

# Lane S, round 3j: the engine map of the rendering side, (a) to (c)

**The map:** `scratch\port\ENGINE-MAP.md`.
- Its working files are in `scratch\port\lanes\s-engine\`.
- The one row per function for all 912 functions is in `map-a.tsv`, `map-b.tsv` and `map-c.tsv`.

**Branch `lane3/s-engine`** = orch `21c960d`. It holds notes only: no code, no commit of its own, and no addresses in the tree.
- So its gate lines are orch's own at 21c960d.
- This lane's code and its gate are in s-r3i, on `lane3/s-cost` at `b620ec7`.

No card run is wanted for the map.

Each statement is marked **[verified]** or **[inferred]**. The map marks every row.

## Totals (counted from the files, ENGINE-MAP.md's first table)

| subsystem | functions | of which core | callers of its primitives | rows read (hand or ledger) | script only |
|---|---|---|---|---|---|
| (a) descriptor system | 167 | 88 (2 false seeds) | 79 | 78 | 87 |
| (b) frame transient memory | 672 | 324 | 348 | 58 | 614 |
| (c) sizes and budgets | 119 | 117 | 2 | 28 | 91 |
| **unique** | **912** | | | **164 rows** | |

- **Against MAP.md's graphics (4,643):** 346 of the 912 unique functions are among them. The other 4,297 were not swept: they reach none of these seeds. This is a map of three subsystems, not of the whole boundary. Of the 912, the other 566 are in other MAP.md subsystems (134), unassigned (310), or gap pieces without .pdata (122).
- **Every one of the 912 is decompiled** through Ghidra 8089 (`exe\work\seams`) [verified].
- **The static seeds were checked against the run-time call tables** of runs 30 to 40: every run-time caller of (a)'s slots was already in the static set [verified].

## What a PC port changes, in one list (details and evidence in the map)
1. **(a) Replace:** the RTV, DSV and CPU-sampler free lists write their links into driver descriptor memory (X-548, X-549). Give those heaps a game-memory CPU range mapped to host slots, as the view table has [verified the writes; the remedy inferred].
2. **(a)+(c) Feed:** the view table is 1,245,184 slots against the card's 1,000,000 (run 40).
   - The ring is 884,736 of them, as 216 chunks of 128 KiB (not 108 of 256 KiB, as gfx and X-715 take them), sized by the settings object's words (item 4), whose values are immediates in `0x1443a47c0`.
   - The persistent slot pop is never checked for empty.
   - Feed the cfg words through the settings path instead of folding the ring [verified the sizes; inferred the remedy].
3. **(b) Keep:** the arena's six streams are retired by frame count, not by fence [verified, read].
   - The present waits for the flip of frame N − K before presenting N. Slot 80 is WaitFrameEventX (DISPLAY_FLIP, INFINITE, per the kit header), and K = [0x14a94390c], the back-buffer count [verified].
   - That bounds frames in flight. It covers the 3-copy streams, but **not the 2- and 1-copy ones**. The frame gate (list slot 74) makes the card wait for the CPU, not the reverse.
   - So what guards those streams is open [inferred]. gfx's slot-80 answer and the slot-12 fence cells must stay honest either way.
4. **(c) Feed:** `0x1422434a0` applies the graphics settings object to the engine: frames in flight, refresh and aspect [verified, read].
   - The heap-sizing words are **one settings object copied whole at start**: `0x1419f4df0` memcpy's 0x1e8 bytes to 0x14a9437b8, so [0x14a94390c..48] = settings +0x154..+0x18c [verified, read]. That object at the copy is the knob.
   - The values are immediates in `0x1443a47c0`, stored over the defaults before the copy; they equal run 40's sizes [verified]. No run is needed. If a confirming run is wanted (plan ask 2), the line is `mem_settings_copy 0x19f4e10 5 84ea26cd57a46469 call-hook mem_settings_copied` (the memcpy in `0x1419f4df0` to 0x14a9437b8; bytes, hash and target checked; the export is not written); it shows whether 0x1443a47c0's callback, between the stores and its copy, changes them.
   - **The ring's chunk is 128 KiB (216 chunks), not the 256 KiB gfx takes** (views::CHUNK, X-715). Run 40 left 1,791 retirements alone, all at odd 128 KiB chunks [verified].
5. **(c) Replace:** the working-set split (XMemGetWorkingSetStatistics / XMemTransferMemory) and the streaming page pool's physical pages. mem and stream already answer the pool [verified X-422, X-362].
6. **(b) A processor rule:** the fence wait uses MONITORX/MWAITX (AMD). On a processor without them that wait must be replaced [inferred].

## Proposed ledger row (for the orchestrator to enter; id unassigned)
| id | fact | evidence | state |
|---|---|---|---|
| X-? | **The settings builder `FUN_1443a47c0`** (one caller `FUN_1443a4770`, call at 0x1443a47a3) makes the graphics settings from the defaults (`FUN_145eb1c60`: +0x154 = 2, ring words 0, persistent slots 0x10000 + 0x10000) and stores over them: +0x154 = 2 frames (0x1443a4868); +0x158 = 0xD8_00020000, i.e. chunk size 0x20000 (128 KiB) and count 0xD8 (216), 27 MiB (`mov rcx` at 0x1443a485e, stored at 0x1443a488a); +0x160 = 0x2F00000, p3 47 MiB (0x1443a4891); +0x168 = 0x6400000, p4 100 MiB (0x1443a489c); +0x184 / +0x188 = 0x20000 / 0x30000 persistent view slots (`mov rdx` at 0x1443a4846, stored at 0x1443a4879); +0x18c = 0x8000 p1 view slots (0x1443a4880); +0x17c capped at 0x1000 (0x1443a4841..0x1443a4858, meaning not read). Then it calls a callback (`call rax` at 0x1443a48bf / 0x1443a48c8) and copies the 0x1e8 bytes to [rsi+0x30] (memcpy at 0x1443a48d9). `FUN_1419f4df0` (one caller `FUN_145804360`) copies settings 0x1e8 bytes to 0x14a9437b8 (memcpy at 0x1419f4e10), so [0x14a94390c..0x14a943948] = settings +0x154..+0x18c. Corrects X-715's "108 x 256 KiB" chunks | R1 xscan --dis of 0x1443a47c0 and 0x1419f4df0; map\calls.tsv for the callers; R2 decompiles of those and of 0x145eb1c60 in exe\work\seams. Run 40's sizes equal the immediates (p0 10, p1 1, p2 27, p3 47, p4 100 MiB). False if the callback rewrites the words: the confirming hook is `mem_settings_copy 0x19f4e10 5 84ea26cd57a46469 call-hook` | verified (lane S, R1; immediates checked by the orchestrator) |

## Lane W's and lane I1's work
- **Lane W's memory plan:** not in `scratch\port\lanes` yet. The newest is w-r3o, which is not the plan. So (c) names the numbers and their writers and leaves the PC values to that plan.
- **Lane I1:** its 1440p output owns the window size [0x14a9438cc] / [0x14a9438d0]. It is not done here.

## Not done, or not proven
- **Script only:** 792 rows (87 in (a), 614 in (b), 91 in (c)).
  - These carry no verdict.
  - In (b), 94 rows rest on a context-field offset alone, and some will be other structures.
- **Not read:**
  - the ten profile budgets' meanings (X-31);
  - whether the one-copy arena streams (1 and 5) are ever rewritten in flight;
  - stream 5 and two arena regions (X-370).
- **Blind spots of the method:** virtual calls, memcpy-style copies into records, and stores through handed-in pointers.
- **Gate for this round's code:** see s-r3i. It is green at `lane3/s-cost` b620ec7, after three flaky-test fixes.
