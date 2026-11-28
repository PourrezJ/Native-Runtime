# Lane I1: the truth instruments (call trace, a truthful contract check, the verdict table)

Worktree `C:\Claude\Victory 30FPS Playable\native-lanes\c-gfx`, branch `lane2/i1-trace`. Rules: `RULES.md` here.

## Why
The last run (logs\native\gate6w2.log) counted tens of thousands of "contract" mismatches at the world's door.
One kind has already been shown to be a false alarm of our own check: "a descriptor table outside the view ring
(not bound)" (5,870). In the engine path a table reaches the shader as its byte offset in the game's view table
(`engine.rs` `table_value`) and each entry is looked up through the slot table, so a table in the persistent
region works; `engine\contract.rs` (the `TABLE_OFF_RING` arm in `users`) tested a rule of the other path.
Other kinds look like stale state: e.g. pipeline 165 (program 5e4fceab…, compute) "table 1" is checked at an
address whose words are floats and host pointers, not view records.

Nobody can say today which kinds are real faults. Your job is to make that knowable without guessing.

## Task A: a per-list call trace (diag builds)
- A ring of the last 256 binding and draw calls per game list: root signature set (compute or graphics; the
  game object, and its number if gfx has one), table bound (parameter, game handle), root constants (parameter,
  offset, count, first four words), root view (parameter, CBV/SRV/UAV, address), pipeline set (gfx's pipeline
  number), draw / dispatch / mesh dispatch / ExecuteIndirect (kind and counts), list reset.
- New module `crates\gfx\src\trace.rs`: `note(list, what, a, b, c)` and `dump(list, why)`. Wire `note` into the
  list functions that make those calls (`list_compute_root_signature`, `list_graphics_root_signature`,
  `list_compute_table`, `list_graphics_table`, the root-constant and root-view slots, set-pipeline, the draw and
  dispatch slots, `list_reset`). Cleared at list reset. Costs nothing in release (`cfg!(debug_assertions)`).
- `dump` writes the ring oldest first to the log, one line per call. It is called the first time each contract
  kind fails for a pipeline (in `contract.rs` `Ctx::fail`, where it already logs once), at most 60 dumps a run,
  and for every game list named in a stall report (find where gfx writes its `STALL gfx:` lines).

## Task B: what a root-signature change does to what is bound
In the engine path `list_compute_root_signature` and `list_graphics_root_signature` only store the pointer;
`ListState` (`engine.rs`) keeps `tables`, `views` and `consts` until the list is reset. On PC Direct3D 12 a
changed root signature makes every root argument stale. Establish the console's rule and the game's habit:
- the kit header's text for `SetComputeRootSignature` / `SetGraphicsRootSignature`;
- the console driver's two functions on 8092 (what happens to its root-argument state);
- the game's own binders on 8089: the compute flushes `FUN_14248c2a0` and `FUN_14248c6b0`, the graphics root
  binder `FUN_140032130` (ledger X-230, X-466, X-683): after it sets a root signature, does it bind every
  parameter again, or only what it thinks changed?
Then make `ListState` follow the console's rule exactly, with a test per case, and split the counters so a
verdict can tell "the game never bound this since the signature was set" from "never on this list".

## Task C: make the contract check truthful
- Remove the `TABLE_OFF_RING` false alarm (keep the non-engine path's own stop in `views.rs` as it is).
- For every other kind in `contract.rs`, read what it compares and write, in your hand-back, one line each:
  what a hit proves, and what else can make it fire (a stale handle, a folded ring slot, a bind-file error).
  Where the check itself is wrong, fix it. Do not silence a kind you cannot explain.
- Samples per kind from the last run: `grep -a "^gfx: contract: " logs\native\gate6w2.log`.

## Task D: the verdict table
One block at the end of every run and a file `<run>.verdict.md`: every counter that means "we gave the game a
wrong or missing answer": names starting `WENT ON`, `gfx: contract:`, null fills, sink binds, unset tables and
views, zero-bound root tables, skipped draws, gate time-outs, Direct3D errors (distinct and total), stream
read-backs failed and sends dropped, ray-tracing calls before the builder. Each row: the count, and the count
of the check or path that could have fired it (a zero is only evidence beside a path that ran). The list of
rows lives in one place in `host` with a comment per row. A unit test: a hit counter shows its count, an unhit
one shows 0 beside its path count.

## Read
`crates\gfx\src\engine.rs` (ListState, before_draw, fill_holes), `engine\contract.rs`, `views.rs`, the list
binding functions near the end of `lib.rs`, `crates\host\src` (counters, the exit lines), ledger X-230, X-466,
X-569, X-576, X-683, X-715.
