# Lane W: the console's waits and end-of-pipe writes as real PC synchronisation

Worktree `C:\Claude\Victory 30FPS Playable\native-lanes\e-stream`, branch `lane2/w-waits`. Rules: `RULES.md` here.

## Why
The game synchronises work on the card with three console calls that have no PC twin, and gfx answers them
with holds and time limits that time out at the first world frames (10 a run, 10 s each):
- list slot 72 `Write64BitValueBottomOfPipeX(Destination, Value, Flush, Flags)`: flags 0 = write the value when
  the work before it is done; 1 = GPU timestamp; 2 = system timestamp;
- list slot 74 `Wait64BitValueX(Address, ComparisonFunc, ReferenceValue, Flags)`: the card's front end stops at
  that point of the command stream until the memory value satisfies the comparison;
- list slot 71 (32-bit marker), and their siblings in the kit header (`Wait32BitValueX`, the top-of-pipe and
  bottom-of-shader writes): check each against the exe's use.
The game uses them for two things (ledger X-438 to X-443, X-467 to X-470, X-551, X-712): the frame gate (the
CPU writes a counter into a cell, the card waits for it), and frame-number values that one list writes and
another queue's list waits for (the last run's call file shows slot 72 with value = the frame number from two
game sites and slot 74 waiting on the same addresses).

Read the handoff file from "gate6h" to "FINAL STATE" in full: it records, run by run, what was tried
(a whole-submission hold, a narrowed hold, stand-in lists, values delivered by the processor) and what broke.

## What to build
One scheduler that reproduces the console's order with PC primitives and no time limit:
1. A wait in the middle of a list splits that list at the wait: the part before it is submitted at once, the
   part after it is released when the condition holds. Lists before it in the same submission are not held.
2. A flags-0 write is delivered at the true end of the work before it (a fence signalled after that work on
   its own queue), and every wait on that address is released by it, on the same queue or another.
3. The frame-gate cell (written by the game's CPU at `FUN_14044b6b0`, ledger X-442) releases its waiters when
   the CPU write lands: decide from the code how gfx learns of that write without polling (the cell's address
   is known at the wait; a patch site at the writer is allowed if it is the clean way: say so, do not add it).
4. Timestamps (flags 1 and 2) reach the game's memory before the game can observe the fence that follows.
5. A list executed again without a reset (measured: once a frame, one list) and a list reset while its
   submission is held keep working: the stand-in design in `share_with_stand_in` / `stand_in_done` /
   `spare_list` stays or is replaced, but its three owed tests are written first.
6. Delete the limits ("a submit's gate not open in 10 s (submitted without it)", "the card not past their
   submission in 10 s (copied anyway)") and their went-on lines. If a cycle is possible, the scheduler names it
   in the log with both ends; it never goes on without the gate.

## Validate before you design
- The kit header's declarations and comments for every call above, including the flag enums.
- The console driver (8092): `D3d12GraphicsCommandList_Wait64BitValueX`, `…Write64BitValueBottomOfPipeX` and
  siblings: which packet they emit, which engine waits (the flags say PFP or CE), whether the wait blocks only
  that list's queue.
- The exe (8089): every call site of slots 71, 72 and 74 (callers in `logs\native\gate6w2.calls.tsv`, rows
  `d3d12_list 72` and `74`: `+0x2482b37`, `+0x6c6678`, `+0x7d2198`, `+0x2484b12`, `+0x248ff82`): what value,
  which address, which list and queue, and what the game does around it (who signals, who waits).

## Tests owed (software renderer)
(a) reset while held, then record and submit the list that opens the gate: no wait, both run, in order;
(b) the same closed list executed twice with a hold between;
(c) two lists in one submission, the second gated: the first's effect lands while the gate is shut;
(d) a wait in the middle of a list: the first half's effect lands before the gate opens;
(e) a value written on queue A releases a wait on queue B;
(f) a timestamp is in the game's memory when the following fence wait returns.

## Where to start in the code
`queue_execute`, `in_order`, `wait_gate`, `deliver_stamps`, `deliver_all`, `share_with_stand_in`,
`stand_in_done`, `spare_list`, `list_timestamp_to`, `list_wait_memory`, `queue_signal`, `wait_queue` in
`crates\gfx\src\lib.rs`; `stamps.rs`. New module: `crates\gfx\src\sched.rs`. You own the submit path. Two other
lanes add one call each to it (states before ExecuteCommandLists; card instruments at submit and at done):
leave an obvious place for each and name it in your hand-back.
