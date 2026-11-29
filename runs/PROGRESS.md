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
| run 8 | COUNTED (run 2) | 7c0bd22 | present 4,261, the door; the card reaches mark 155 of 203 of the first world frame's list (run 4: mark 6 of 140) and stops in a ray-tracing resolve job with a garbage count | 0 | 72 (1047 x62, 1334 x8, 1417 x2) | 24 of 75 | runsun8-failures.md |

## Checks
- (none yet: the first check is due after counted run 3)
