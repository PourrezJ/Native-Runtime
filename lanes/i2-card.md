# Lane I2: the card instruments (per-pass card time, indirect-argument census)

Worktree `C:\Claude\Victory 30FPS Playable\native-lanes\a-host`, branch `lane2/i2-card`. Rules: `RULES.md` here.

## Why
At the first world frames the card stays 100 % busy for tens of seconds (192 W measured) on about 14 lists of
one submission, with ray tracing off. Nobody knows which pass does it. Two suspects: a draw or dispatch whose
count comes from an argument buffer holding garbage, and a translated program running to a loop cap. Read the
handoff file from "gate6t2" to "FINAL STATE" before anything else.

Both instruments are diagnostics behind switches, change nothing when off, and cost nothing in release.

## Task A: per-pass card time (`VICTORY_PASS_TIMES=1`)
- On each PC list while the switch is on: a timestamp query at the list's start, at every change of the engine
  pipeline between draws or dispatches, and at its end. Resolve them at submit; when the submission is known
  done (the path that already times submissions: `stamps.rs`, `deliver_stamps`, "submissions timed on the
  card"), turn them into intervals.
- Log, for any submission that took over 100 ms on the card, its eight longest intervals:
  `gfx: pass time: list <name> pipeline <n> [<program keys>] <ms> ms, <draws> draws, <dispatches> dispatches,
  <indirects> indirect`. At exit write `<run>.passes.tsv`: per pipeline, total ms, calls, the longest single
  interval.
- The stall report must name, for each submission the card has not finished, the pipelines its lists ran in
  order with their draw and dispatch counts (the queries have no result yet, the record does).
- Timestamp queries are legal on direct and compute lists; check the queue's support before using them on a
  copy queue. One query heap per list is fine; reuse it across resets.
- Test on the software renderer: a list with three pipelines gives three intervals; with the switch off the
  list holds no query.

## Task B: the indirect-argument census (`VICTORY_INDIRECT_LOG=1`)
The game calls ExecuteIndirect with MaxCommandCount 1 through ten wrappers over five signatures (ledger X-446
to X-453): DRAW, DRAW_INDEXED, DISPATCH, a console dispatch type 0x69, DISPATCH_MESH. Some argument buffers are
written by the card itself (culling output, X-452).
- At each ExecuteIndirect (`crates\gfx\src\indirect.rs`): key = (the game's return address, signature kind,
  what gfx knows of the argument buffer: a game object with a tracked state, an untracked home, an upload or
  read-back heap). Count calls per key.
- For the first 8 calls of each key, and again for the first 8 after the door (the first frame with over 1,000
  draws): record on the same list, right before the ExecuteIndirect, a copy of that call's argument bytes
  (16, 20 or 12 by kind) into a read-back buffer, using whatever the tree's state handling requires for a copy
  out of that buffer; when the submission is done, log
  `gfx: indirect args: site +0x… kind <K> state <S>: [<words>]` and mark `HUGE` any dispatch or mesh count over
  65,535 in one dimension or over 2^22 in product, and any vertex or index count over 2^24.
- At exit `<run>.indirect.tsv`: per key, calls, the largest counts seen, how many HUGE.
- Test on the software renderer with an argument buffer a compute shader writes.

## Read
`crates\gfx\src\indirect.rs`, `stamps.rs`, `lib.rs` (the execute, signal and stall-report code: `queue_execute`,
`deliver_stamps`, the `STALL gfx:` lines; the draw and dispatch slots, `list_dispatch_x`), ledger X-446 to
X-453, X-699, X-670. The kit header for `ExecuteIndirect` and `DispatchX`; the console driver's
`D3d12GraphicsCommandList_ExecuteIndirect` on 8092 (does it clamp or check counts?). Another lane (W) is
reworking how submissions are held and released: keep your hooks in the submit path to one call each, in your
own module, and say in the hand-back exactly where they sit.
