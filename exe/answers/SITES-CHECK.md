# Check of `scratch\port\sites\` against the exe (lane X, 2026-11-27)

## sites\mem.boot.txt
| block | line(s) | exe | state |
|---|---|---|---|
| X-74 pair | `cpu = va 0 24G 0x20402000 0x21 0x4`, `gpu = va 0 24G 0x20402000 0x3 0x801` | match (FUN_141e1cf60, BOUNDARY rows 0x141e1d00a, 0x141e1d039) | right |
| X-74 pools | `coh0 576M`, `wo 2200M`, `coh4 576M`, `coh5 576M` | **wrong sizes.** The Series X row is e0 **1,172M**, e2 **2,199M**, e4 **563M**, e5 **596M** (X-170, from .rdata 0x146186258 + 0x50). The order (e0, e2, e4, e5) and the classes (0x20003000, 0x183, 0x22004) / (0x20003000, 0x283, 0x2404) are right. | **wrong** (sizes) |
| X-75 heap | placeholder (0x42000, 0x7, 0x1), 4 × free 0x8002, five parts (0x20406000, 0x27, 0x1004/0x1404/0x8404/0x2404/0x2004) in address order, one pages(0x280), maps in the order 4th, 5th, 1st, 2nd, 3rd | match (X-75; BOUNDARY rows 0x141e8649a..0x141e8666c) | right (classes and order) |
| X-75 sizes | `4M / 7M / 128M / 32M / 14M` | The parts are, in order: descriptor slots (cfg393c+cfg3940) × increment; cfg3944 × increment; **the chunk ring = chunk count × chunk size (default 0x20 × 256 KiB = 8 MiB; the 0x8404 part)**; then two more (C-03 X-233). The descriptor heap spans the first three: from lane C's 1,245,184 slots × 32 B = 38 MiB, so with 11 MiB measured for the first two, the 0x8404 part is 27 MiB, not 128M. | sizes 3-5: unverified guesses; part 3 contradicts lane C's measured slot count |
| X-76 stream | pages 0x380, linear view (0x20402000, 0x23, 0x2004) mapped once | match (X-76, branch taken when the device global 0x148759d00 is set) | right; the two `scatter` lines: lane B's, not checked |
| B-01.13..15 | opw, ph0..3, c50, c64, cpa, cpb classes | match all BOUNDARY rows (0x1422163ad, 0x145eb1fbd, 0x14193e220, 0x1424786b9, 0x141d6e64f/67a, 0x145ba6c30) | right (classes); sizes are lane B's |
| B-01.6-8 | stats 0x2000000a, 0x20000001, tools, transfer 1, alloc 0xf0814000 | selectors and transfer dir 1 match (R1); alloc attrs: lane B's | right (shapes) |

## sites\shader.pack.txt
- Every value cites X-50..X-61 (verified, D-01).
- Spot-checked: magic 0x52504639, key table 0x1466e5900 × 24, cipher tables 0x146036f30 / 0x146037f30, and the three column hashes. All agree with the ledger.

## sites\stream.bcpack.bin
- A binary file; nothing in it cites a ledger line. Not checked.
