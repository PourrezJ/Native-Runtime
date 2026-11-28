# SURPRISE: unread functions that touch memory our layer gives a new meaning to (lane X, 2026-11-27 night)

Ledger X-506..X-508. Script: `work\surprise.py` → `work\surprise.tsv`.

**Method:**
- 16 global ranges our layer re-means: the pool windows, the graphics heap object and its chunk pool, the list/allocator pools, the loader budget and total words, the view table and descriptor heaps, the sampler offset, the command signatures and frame gate, the frame counter, the fence tables, the page pool / tile tables / copy queue, the per-frame arena tables, and the APU state.
- Every code reference to them is found by `xscan --refs`.
- References are grouped by function.
- A function counts as "looked at" if it is named in any port .md file or I decompiled it.
- Each touching instruction is marked W (writes the global), A (takes its address) or R (reads it).

**Result:** 241 functions touch these globals. **120 have not been looked at by any lane.** By global:

| global | unread / all |
|---|---|
| pool windows (CPU base, size, GPU base) | 29 / 49 |
| page pool, tile tables, copy queue | 27 / 44 |
| per-frame arena tables | 18 / 30 |
| graphics heap object | 15 / 33 |
| APU state | 10 / 26 |
| graphics heap chunk pool | 9 / 23 |
| view table and descriptor heaps | 9 / 31 |
| fence tables | 4 / 9 |
| second fence group | 3 / 9 |
| list / allocator pools | 3 / 7 |
| loader budget word / running total | 1 / 8 each |
| command signatures + frame gate, frame counter, arena copies, sampler offset | 0 |

## The ones to read first: unread functions that WRITE a re-meant global (25)
- **Five unread functions allocate from a lock-free ring at 0x1475e7510 (base) / 0x1475e7518 (size) / 0x1475e7520 (head, `lock cmpxchg`), inside the view-table block:**
  - 0x14047c960, 0x142474350, 0x1424743c0, 0x144fb0580, 0x1456c2f20.
  - This is a second descriptor or transient allocator that no lane has named. If our view table moves or resizes, these five are where it breaks.
- **0x142481c30 rewrites the whole graphics heap object:**
  - [0x1475df108] resource, [0x1475df120], and zeroes 0x1475df128..0x1475df198;
  - a reset or teardown path. If it runs mid-game, our heap mapping is gone.
- **0x14555b0f0 initialises the tile tables** ([0x1471bfb08], [0x1471bfb10], count [0x1471bfb18], 0x15 at [0x1471bfb1c]).
- **0x14221b780 / 0x14221b7d0 / 0x144f8f0a0 / 0x144f8f330 / 0x145238830 / 0x145238960 update page-pool counters:**
  - [0x1471bfaf8] −, [0x1471bfb00] +, [0x1471bfb20] −;
  - this is the page pool's own accounting.
- **The per-frame arena is written** by 0x142675540, 0x1426782b0, 0x142678480, 0x1426786c0 (xchg), 0x145cbfc90 and 0x145eb8430.
- **The APU state is written** by 0x1443a5330, 0x1443ae920, 0x144eaa9b0 and 0x144f20a60. 0x145a87480 is the static initialiser (144 stores).
- **0x1424709c0** is the static initialiser of the heap and list globals (X-216 area).

| function | refs | globals | instructions (W write, A address, R read) |
|---|---|---|---|
| 0x14047c960 | 4 | view table and descriptor heaps | R:mov,R:sub,W:lock |
| 0x14221b780 | 4 | page pool and tile tables, copy queue | R:mov,W:mov |
| 0x14221b7d0 | 8 | page pool and tile tables, copy queue | R:cmp,R:mov,W:sub |
| 0x1424709c0 | 9 | command list / allocator pools | graphics heap object (resource, GPU base, parts, sizes) | W:mov,W:vmovups |
| 0x142474350 | 4 | view table and descriptor heaps | R:mov,W:lock |
| 0x1424743c0 | 4 | view table and descriptor heaps | R:mov,W:lock |
| 0x142481c30 | 6 | graphics heap object (resource, GPU base, parts, sizes) | W:mov,W:vmovups |
| 0x142675540 | 6 | per-frame arena tables | W:mov |
| 0x1426782b0 | 7 | per-frame arena tables | R:mov,R:movzx,W:mov |
| 0x142678480 | 1 | per-frame arena tables | W:mov |
| 0x1426786c0 | 1 | per-frame arena tables | W:xchg |
| 0x1443a5330 | 8 | APU base / handle / AcpHal object / shape contexts | R:mov,W:mov |
| 0x1443ae920 | 2 | APU base / handle / AcpHal object / shape contexts | R:mov,W:mov |
| 0x144eaa9b0 | 10 | APU base / handle / AcpHal object / shape contexts | R:add,R:mov,W:add |
| 0x144f20a60 | 5 | APU base / handle / AcpHal object / shape contexts | A:lea,R:mov,R:movzx,W:mov |
| 0x144f8f0a0 | 5 | page pool and tile tables, copy queue | A:lea,R:mov,W:add |
| 0x144f8f330 | 8 | page pool and tile tables, copy queue | pool windows: CPU base / size / GPU base | A:lea,R:add,R:mov,R:sub,W:add,W:sub |
| 0x144fb0580 | 4 | view table and descriptor heaps | R:mov,R:sub,W:lock |
| 0x145238830 | 8 | page pool and tile tables, copy queue | A:lea,R:cmp,R:mov,W:add,W:sub |
| 0x145238960 | 10 | page pool and tile tables, copy queue | A:lea,R:cmp,R:mov,W:mov |
| 0x14555b0f0 | 15 | page pool and tile tables, copy queue | A:lea,R:mov,W:mov,W:vmovups |
| 0x1456c2f20 | 4 | view table and descriptor heaps | R:mov,R:sub,W:lock |
| 0x145a87480 | 144 | APU base / handle / AcpHal object / shape contexts | W:mov,W:vmovups |
| 0x145cbfc90 | 3 | per-frame arena tables | R:mov,W:mov |
| 0x145eb8430 | 1 | per-frame arena tables | W:mov |

## Unread functions that take a re-meant global's address (16)

| function | refs | globals | instructions (W write, A address, R read) |
|---|---|---|---|
| 0x1403ab6e0 | 2 | page pool and tile tables, copy queue | A:lea,R:mov |
| 0x14221b910 | 5 | page pool and tile tables, copy queue | A:lea,R:mov |
| 0x144dace90 | 1 | fence tables | A:lea |
| 0x144e64420 | 1 | APU base / handle / AcpHal object / shape contexts | A:lea |
| 0x144e64480 | 1 | APU base / handle / AcpHal object / shape contexts | A:lea |
| 0x144e64860 | 9 | APU base / handle / AcpHal object / shape contexts | A:lea,R:cmp,R:mov |
| 0x144e9b530 | 1 | command list / allocator pools | A:lea |
| 0x144f20950 | 4 | APU base / handle / AcpHal object / shape contexts | A:lea,R:cmp,R:mov |
| 0x144f21b40 | 2 | page pool and tile tables, copy queue | A:lea |
| 0x144f658c0 | 2 | page pool and tile tables, copy queue | A:lea |
| 0x144f8ec40 | 4 | page pool and tile tables, copy queue | A:lea,R:cmp,R:mov |
| 0x144f8f2a0 | 1 | page pool and tile tables, copy queue | A:lea |
| 0x1450bb250 | 1 | fence tables | A:lea |
| 0x145238590 | 6 | page pool and tile tables, copy queue | A:lea,R:mov |
| 0x145335cc0 | 1 | fence tables | A:lea |
| 0x145cacab0 | 1 | fence tables | A:lea |

## Unread functions that only read (79)
- Most of these are the CPU↔GPU window translation (add/sub of the window bases). That is safe as long as our layer keeps [0x149e1dac0], [0x149e1dac8] and [0x149e1dad0] consistent.

| function | refs | globals | instructions (W write, A address, R read) |
|---|---|---|---|
| 0x140003ab0 | 4 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x1400378c0 | 2 | graphics heap chunk pool (base, records, count, size) | graphics heap object (resource, GPU base, parts, sizes) | R:mov |
| 0x14004c100 | 2 | graphics heap chunk pool (base, records, count, size) | graphics heap object (resource, GPU base, parts, sizes) | R:mov |
| 0x140075480 | 6 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x1400931e0 | 1 | page pool and tile tables, copy queue | R:mov |
| 0x140094460 | 1 | second fence group | R:mov |
| 0x1400bc0e0 | 3 | pool windows: CPU base / size / GPU base | R:mov |
| 0x1400e8890 | 1 | page pool and tile tables, copy queue | R:mov |
| 0x1400f7c90 | 3 | page pool and tile tables, copy queue | R:mov |
| 0x140121c70 | 2 | pool windows: CPU base / size / GPU base | R:mov,R:sub |
| 0x140308f00 | 3 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x14034bc70 | 4 | pool windows: CPU base / size / GPU base | R:add,R:mov,R:sub |
| 0x1403716a0 | 4 | pool windows: CPU base / size / GPU base | R:mov,R:sub |
| 0x1403d6690 | 1 | per-frame arena tables | R:cmp |
| 0x14041dbe0 | 2 | pool windows: CPU base / size / GPU base | R:add,R:sub |
| 0x1404684b0 | 3 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x140472b20 | 1 | per-frame arena tables | R:movzx |
| 0x1404b21d0 | 3 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x1404f9dd0 | 3 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x14055dce0 | 4 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x14067e520 | 1 | loader running total | R:mov |
| 0x1409799e0 | 4 | pool windows: CPU base / size / GPU base | R:mov |
| 0x140acfb80 | 5 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x141acd7a0 | 1 | loader budget word | R:cmp |
| 0x141b4d9f0 | 2 | graphics heap object (resource, GPU base, parts, sizes) | R:mov |
| 0x141f75f60 | 1 | graphics heap object (resource, GPU base, parts, sizes) | R:mov |
| 0x141f95ff0 | 4 | per-frame arena tables | R:mov,R:movzx |
| 0x1422103d0 | 1 | page pool and tile tables, copy queue | R:mov |
| 0x1422103f0 | 1 | page pool and tile tables, copy queue | R:mov |
| 0x14221b760 | 1 | page pool and tile tables, copy queue | R:mov |
| 0x142472480 | 3 | command list / allocator pools | R:mov |
| 0x142472e80 | 3 | graphics heap chunk pool (base, records, count, size) | R:mov,R:sub |
| 0x142473070 | 1 | graphics heap chunk pool (base, records, count, size) | R:mov |
| 0x142475030 | 1 | graphics heap object (resource, GPU base, parts, sizes) | R:vpbroadcastq |
| 0x1424753f0 | 1 | graphics heap object (resource, GPU base, parts, sizes) | R:vpbroadcastq |
| 0x14248d6d0 | 2 | graphics heap chunk pool (base, records, count, size) | graphics heap object (resource, GPU base, parts, sizes) | R:mov |
| 0x14248d780 | 2 | graphics heap chunk pool (base, records, count, size) | graphics heap object (resource, GPU base, parts, sizes) | R:mov |
| 0x14248ff90 | 3 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x1426767e0 | 2 | per-frame arena tables | R:cmp,R:mov |
| 0x142676800 | 2 | per-frame arena tables | R:cmp,R:mov |
| 0x1426785e0 | 3 | per-frame arena tables | R:mov,R:movzx |
| 0x14269db10 | 4 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x1443c4850 | 2 | pool windows: CPU base / size / GPU base | R:mov,R:sub |
| 0x1443c4fc0 | 2 | pool windows: CPU base / size / GPU base | R:mov,R:sub |
| 0x144d9f200 | 3 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x144da8e40 | 1 | graphics heap object (resource, GPU base, parts, sizes) | R:mov |
| 0x144e32500 | 3 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x144e35510 | 1 | per-frame arena tables | R:mov |
| 0x144e3cc00 | 1 | graphics heap chunk pool (base, records, count, size) | R:mov |
| 0x144e4ca80 | 2 | view table and descriptor heaps | R:mov |
| 0x144e6cdf0 | 1 | graphics heap object (resource, GPU base, parts, sizes) | R:mov |
| 0x144e89d80 | 2 | view table and descriptor heaps | R:mov |
| 0x144eecb40 | 3 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x144f20900 | 1 | APU base / handle / AcpHal object / shape contexts | R:mov |
| 0x144f65910 | 1 | page pool and tile tables, copy queue | R:mov |
| 0x144f7c3c0 | 4 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x144f80240 | 3 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x144f8ef40 | 1 | page pool and tile tables, copy queue | R:mov |
| 0x144f8ef60 | 1 | page pool and tile tables, copy queue | R:mov |
| 0x144f8f040 | 1 | page pool and tile tables, copy queue | R:mov |
| 0x144fa8620 | 1 | view table and descriptor heaps | R:mov |
| 0x144fa9380 | 1 | view table and descriptor heaps | R:mov |
| 0x144fb3ad0 | 2 | second fence group | R:mov |
| 0x144fd2620 | 2 | pool windows: CPU base / size / GPU base | R:add,R:sub |
| 0x144fd2870 | 4 | page pool and tile tables, copy queue | pool windows: CPU base / size / GPU base | R:mov |
| 0x144fd2910 | 1 | page pool and tile tables, copy queue | R:mov |
| 0x144fd2940 | 3 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x144fd2980 | 3 | pool windows: CPU base / size / GPU base | R:add,R:mov |
| 0x144ffd900 | 2 | page pool and tile tables, copy queue | R:add,R:mov |
| 0x1450931c0 | 1 | per-frame arena tables | R:cmp |
| 0x1450cc5b0 | 2 | graphics heap object (resource, GPU base, parts, sizes) | R:mov |
| 0x1450cedd0 | 1 | per-frame arena tables | R:movzx |
| 0x1450cee40 | 1 | per-frame arena tables | R:mov |
| 0x14517a290 | 3 | graphics heap chunk pool (base, records, count, size) | graphics heap object (resource, GPU base, parts, sizes) | R:add,R:mov |
| 0x145237c10 | 2 | per-frame arena tables | R:cmp |
| 0x145378bf0 | 1 | second fence group | R:mov |
| 0x14555e570 | 2 | graphics heap chunk pool (base, records, count, size) | graphics heap object (resource, GPU base, parts, sizes) | R:add,R:mov |
| 0x1455b0c00 | 1 | per-frame arena tables | R:mov |
| 0x1456ac000 | 3 | pool windows: CPU base / size / GPU base | R:add,R:mov |
