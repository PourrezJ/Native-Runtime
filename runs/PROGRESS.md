# Progress across counted runs (the owner's order, 2026-11-28: check every 2 runs that we go forward, never back)

A counted run is one made after the last run's failure list was closed. Diagnosis runs are listed but not counted.
**The check, after every second counted run:** compare it with the counted run two before it, row by row
(`python scratch\port\runledger.py <run> <earlier run>` gives FIXED, STILL and NEW; the failure lists give the rest).
- Forward means: the run gets further (presents, world frames shown), and rows of the earlier list are gone.
- **A row that was closed and is back is a regression: it is fixed before any other work, and the next run is not made
  until it is.** A stall earlier than before is a regression too.
- The result of each check is written below and told to the owner.

| Run | Kind | orch | Got to | World frames shown | Direct3D errors | Verdict rows above zero | Failure list |
|---|---|---|---|---|---|---|---|
| gate6w2 | before this round | 38929e6+ | present 4,560, the door | 0 | 25 | (no table) | - |
| run 1 (lanes1) | counted | d0d9f15 | present 4,618, the door; the card never ends one submission | 0 | 12 in 5 lines | 37 of 75 | runs\lanes1-failures.md (open) |
| run 2 (lanes2) | diagnosis | 5710231 | present 5,313, stalled in the load | 0 | 2 | - | regression by the orchestrator's instrument; fixed 8ffc4a9 |
| run 3 (lanes3) | diagnosis | 5710231 | present 3,841, stalled in the load | 0 | - | - | same |
| run 4 (lanes4) | diagnosis | 8ffc4a9 | present 5,424, the door; stuck pass located (pipeline 191, an indirect dispatch) | 0 | - | - | row A1 of run 1's list |
| run 5 | diagnosis | 79a0973 | present 4,509, the door; the stuck job's arguments read (not a record its writer wrote) | 0 | 428 (regressions: 1334 x96 from the layout fix-up lists, 1047 x335 from the orchestrator's instrument) | - | fixes of lanes W, I1, S in |
| run 6 | diagnosis | 21510a6 | present 3,993, the door; the old stuck job is GONE (compute pipelines were built from the wrong program); new stop: a particle dispatch of 33.5 million groups, device hung | 0 | 1334 x352 (lane S's regression, not yet fixed), 921 x1 | - | row A3 |
| run 7 | diagnosis | 470110a | present 4,218, the door; stop in another compute dispatch with a garbage count (pipeline 104, [0x39550540, 1, 1]): the same class as run 6 (views read wrong) | 0 | 1334 x5,880, 725 x110: REGRESSION from lane S's layout model, REVERTED (4622301) | - | - |
| run 8 | COUNTED (run 2) | 7c0bd22 | present 4,261, the door; the card reaches mark 155 of 203 of the first world frame's list (run 4: mark 6 of 140) and stops in a ray-tracing resolve job with a garbage count | 0 | 72 (1047 x62, 1334 x8, 1417 x2) | 24 of 75 | runs
un8-failures.md |
| runs 9 to 13 | diagnosis | 15df64d to a4821c3 | the door; a job with a garbage size each time; the load twice as fast from run 11 (door at 110 s) | 0 | run 11: 1047 x288, 1334 x30, 1417 x2 | run 11: 21 | causes: the folded view ring; word views read as fractions |
| run 14 | COUNTED (run 3) | 32701df | **the first picture of the 3D world** (present 2,248); no job hangs the card; frames come in bursts 22 s apart (the ring's host chunks are held too long), then the watchdog | 29 frames of world-sized draw counts, at least one shown | 1047 x321, 1334 x58, 1417 x2 | 24 of 77 | to write |
| run 15 | diagnosis | 56bf13e | four world frames; the ring's retirement rule works; STOP: more live game ring chunks than the 54 host chunks | 4 | 1334 x10 | 21 | - |
| run 16 | diagnosis, cache x21 | b50e2e3 | four world frames of 10 to 12 s (the card sits at the game's waits; 'issuing' 12 s); the ring grows to 65, no ring stop; stop: cascade-shadow job with a float as its size (pipeline 104, the same record as run 7) | 4 | 1334 x10 | 24 of 77 | rows to lanes I2, W |

## Checks
- **Check after counted run 3 (run 14 against run 1), 2026-11-28 night: FORWARD.** Run 1 froze the card at step 6 of the first world frame and showed nothing of the world; run 14 shows a world picture and no job freezes the card. Closed since run 1: the stuck compute job (wrong programs), entries of the wrong kind or access (2,342 and 2,045 to 0), entries nobody wrote (3,907 to 0), null fills (65,588 to 0), skipped draws (26 to 0), the render thread's wait in a texture map. Back or worse: none of run 1's closed rows; 1047 is higher in count (8 to 321) because many more world frames run, its fix goes in with this commit. Regressions met on the way and removed before they stayed: the instrument buffers (runs 2, 3, 5), the layout model (reverted, now behind a switch).
- (none yet: the first check is due after counted run 3)
