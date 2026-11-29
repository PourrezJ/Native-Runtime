# Lane I1, round 3c: no draw skipped for a pipeline not made in time

Branch `lane3/i1-pipelines` (worktree `native-lanes\c-gfx`), from orch 7c0bd22, orch 2c248e5 (round 3b applied)
merged in. No questions are open. Nothing was pushed. No game or card runs were made.

| commit | what |
|---|---|
| `e0d93c6` | gfx: a draw waits for its pipeline however long it takes to make, never skipped; the wait counted, its total and longest kept, the first 64 logged |
| `ea4a8ef` | merge of `orch` 2c248e5, no conflicts |

Tests at `ea4a8ef` (`--profile diag --offline -j 6`, idle priority) [verified]:
- gfx, three runs, each `test result: ok. 52 passed; 0 failed; 8 ignored`;
- host (verdict rows) `ok. 34 passed`;
- `cargo build --profile diag -p app` finished (at `e0d93c6`).

Mutation check [verified]: putting a 2 ms limit back into the wait makes
`a_draw_waits_for_its_pipeline_however_long_and_is_never_skipped` fail at "the draw goes once its pipeline is made".

## What the game expects (exe)

- **Graphics** pipelines are made at one call site, device +0x2b0 (slot 86) at 0x142479a87 in `FUN_142479760` (X-160,
  X-294). In run 7 that was 81,504 calls.
- **Compute** pipelines: `FUN_14247fd30` asks slot 67 with its cached description (one site, 0x1424800d5; 2,689
  calls), else slot 62 (X-411, X-413). The result is stored at the object's +0x120.
- **Slot 57's pre-warm** (25,450 calls) fails on gfx, which only skips the pre-warm. The pipeline is then made at first
  use through slot 86 (X-420, X-421). The graphics cache `FUN_142479f40` takes a hit with the same root signature, or
  makes it (X-414).
- So on the console each pipeline is made **when the game first needs it**, and the call returns a usable pipeline.
  The game's first bind follows directly (its list's SetPipelineState). Nothing in these paths waits or checks for
  readiness, because on the console there is nothing to wait for.

## What Direct3D 12 costs us

A graphics or compute pipeline is compiled by the driver on creation (milliseconds to seconds), unless it is loaded
from the pipeline library (`ID3D12PipelineLibrary1`, our `pipelib`).

gfx answers the game's call at once with its object and makes the real pipeline on a worker (`later.rs`):
- ahead, if an earlier run bound its description (`bound.tsv`);
- else at its first bind (moved to the workers' front).

Run 7's totals:
- 2,123 pipelines asked of the library: 1,061 loaded, **220 compiled in the run**;
- 1,906 made ahead, 135 made at their first bind;
- 3,822 warm-up rows rebuilt in 41.6 s;
- 16 workers.

## Why pipelines were cold at their draws in run 7

**What happened:** `ready()` (lib.rs) waited **2 ms** for a pipeline still being made. Then it skipped the draw and
put the pipeline on a "stuck" list, whose every later draw was skipped at once until it was made. Run 7:
- 136 "cold pipeline" lines over **128 distinct pipelines**;
- 394 later draws and dispatches skipped at once (the same pipelines, still pending);
- of the 136 lines: **64 "still queued"** (the urged job waiting behind 16 busy workers) and **72 "taken by a
  worker … not finished"** (being compiled, which takes longer than 2 ms).

**None was lost.** Every one was queued or being made; the queue did not drop them.

**Whether the prebuild or the library knew them:**
- All 128 game keys are now in `run\native-cache-next\pipelines\bound.tsv`, which run 7 wrote at its exit (18:24).
  The next run makes them ahead.
- Whether they were in it before run 7 cannot be read now: the file was overwritten, and run 7 has no
  `pipelines.tsv`.
- They are among the 220 pipelines the library did not hold.

**Compute or graphics:** only 8 of the 128 appear in trace dumps, and their lists show both kinds (compute 36, graphics
42 trace mentions). So the class is "not in the library", not one kind.

**Slot 67's by-code change:** it changes which program a compute pipeline gets, and so its library key, for every
compute pipeline whose record was shifted. Their first run after `b94fdad` compiles them in the run, unless the
prebuild had built that container with the engine root signature. The prebuild builds every compute container in
the cache once (`pipelib::prebuild`, the store's 2,693 compute records). Whether it was run on the cache run 7 used
after the change is not in the log.

**Graphics pipelines the prebuild does not hold:** the prebuild's graphics rows come only from recorded slot-86
descriptions (`pipelib::prebuild` reads the lists). It uses the store's 25,471 graphics records only for its coverage
count. Whether those records' two blobs carry the fixed-function state a full description needs was not read. So
today a graphics description no earlier run recorded is compiled at its first use.

## The fix by class (`ready()`, the one place every draw, dispatch, mesh dispatch and indirect execute passes)

- The 2 ms limit and the "stuck" list are deleted. A draw whose pipeline is still being made urges it to the workers'
  front (as before; it is not made on the game's thread, per gate6f's lesson) and **waits for it with no limit**.
  Then it goes.
- This is the console's contract (usable when the call returns) and what a PC game does at first use.
- The wait's size is reported, all in the verdict, replacing the three skip rows:

  | name | what it holds |
  |---|---|
  | `gfx: draws and dispatches that waited for their pipeline (made at first use: neither the prebuild nor the library held it)` | waits |
  | `gfx: milliseconds draws and dispatches waited for their pipeline, in all` | total, exact under concurrent waits |
  | `gfx: the longest one draw or dispatch waited for its pipeline (ms)` | longest |

- The first 64 waits are logged: `gfx: a draw waited N ms for pipeline … (game key …; no worker had started it | a
  worker was making it)`. Each such key is one the prebuild and the library missed.
- Test `a_draw_waits_for_its_pipeline_however_long_and_is_never_skipped`: a parked pipeline that a worker finishes in
  40 ms (twenty times the old limit). The draw goes once it is made, the wait is counted (at least 30 ms in the total
  and the longest), and a second draw does not wait.
- Risk, named: a frame now takes as long as its cold pipelines take to compile. gate6d saw the game's watchdog end a
  frame of 30 s. The wait lines and the longest-wait row show how close a run comes. The remedy is a fuller prebuild,
  never a skip.

## For the next run

Read:
- the three wait rows;
- the `gfx: a draw waited` lines (their keys are the prebuild's misses);
- `gfx: pipelines made and stored in the pipeline library` (compiled in the run).

With run 7's keys now in `bound.tsv`, run 8 or 9 should show far fewer waits.

The prebuild's coverage of graphics pipelines is the open part:
- every description a run records goes into the next prebuild's lists;
- a description never recorded is not prebuilt unless the store's graphics records can stand in for it (their blobs
  not read).
