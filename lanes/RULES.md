# Lane rules (orchestrator, 2026-11-28 evening; the owner's standing rules, binding)

You are one lane of a private port. The orchestrator reviews every line you hand back against the game's exe,
the console kit and the game's behaviour, and applies it himself. There is no merge train.

## Read first, in full, top to bottom
1. `C:\Claude\Victory 30FPS Playable\scratch\port\PLAN-NEXT.md` (the approved plan).
2. Your brief in this folder.
3. `C:\Claude\Victory 30FPS Playable\native\LANES.md` (workspace rules).
4. The sections of `scratch\port\HANDOFF-2026-11-28.md` and the ledger ids your brief names.

## Never
- Never start the game, the reference build, a card test or anything that opens the real graphics card. Tests
  run on the software renderer (the gfx suite does that by itself). If you need a card result, write the exact
  command in your hand-back and the orchestrator runs it.
- Never touch branch `orch`, another lane's worktree or branch, or anything outside your worktree except files
  under `scratch\port\lanes\`. Never push. No `cargo fmt`. No new dependencies. No subagents.
- No game bytes, game addresses or decompiler output in the git tree. Addresses and decompiled text go only in
  files under `scratch\port\` (your hand-back file).
- No stopgaps: no time limits to get past a fault, no "went on" answers, no skipping. Fix the class at the one
  place all such calls pass. If the proper fix is out of reach, say so in the hand-back and stop there.

## Validated means four things, for every console call you answer or change
1. The kit header's declaration and comments:
   `C:\Claude\tools\gdkx\2026.10\gxdk\Microsoft GDK\261000\GXDK\gameKit\Include\Scarlett\d3d12_xs.h`
   (method names by slot: `scratch\port\exe\work\kit\kit-slots.tsv`; game-side notes: `scratch\port\exe\LIST-SLOTS.md`).
2. What the console's own driver does with the call: `xgs12_10.dll` with symbols, served read-only by Ghidra at
   `http://127.0.0.1:8092` (how to ask: `scratch\review\re-tools-setup.md`; functions are named like
   `D3d12GraphicsCommandList_<Method>`).
3. Every argument form the game passes: the exe on `http://127.0.0.1:8089`, or
   `scratch\port\exe\tools\xscan\target\release\xscan.exe "<exe>" --dis <va> <len>` / `--refs <va>` with
   `<exe>` = `C:\Claude\Victory 30FPS Playable\My Xbox Build (Extracted)\game_scarlett_master.exe`
   (image base 0x140000000). Search `scratch\port\exe\LEDGER.md` first: 719 facts are already there.
4. A test of ours for each form, on the software renderer with the debug layer.

## Build and test
- Your worktree and branch are named in your brief. First: `git status` must be clean there; then
  `git checkout -b <your branch> orch`. If the worktree is dirty, stop and say so.
- Build: `cargo build --profile diag -p app --offline` in your worktree.
- Tests: `cargo test --profile diag -p gfx --offline 2>&1 | grep "^test result"` must print `ok.` with every
  test passed (36 passed before your work; yours add to it). Judge by that result line only, never by a
  command chained after a pipe. Run the suite three times before hand-back (it had flaky tests before).
- Put new logic in a new module file; keep edits to `crates\gfx\src\lib.rs` to the call sites you need, so the
  orchestrator can apply several lanes one after another.
- Before hand-back: `git merge orch` (it may have moved), re-run the suites.

## Hand-back
Write `scratch\port\lanes\<lane>-handback.md`: your branch and each commit (hash, one line); the test result
lines; per call validated, the four things above (with addresses, which are allowed in that file); what you
changed in `lib.rs` by function name; and plainly what is not done or not proven. Mark each statement verified
or inferred. Your final message is that file's path and at most five lines.

## The gate (owner, 2026-11-29)
"Make sure we are not creating more coding bugs than we're squashing ... if new bugs are appearing that we fixed
already, or the build is failing to build, that means that's a regression."
- A hand-back is not ready until, at its tip merged with orch: `cargo build --profile diag -p app` FINISHES (the
  game's own build, not only the test build: code under `cfg(test)` that a non-test path calls breaks it) and the
  suites pass by their result lines. Write both lines in the hand-back.
- A diag instrument is held to the same rule as a fix: it must not change what the game does with the switch off,
  and with the switch on it is tried on the software renderer under the debug layer on every list type it touches.
- The orchestrator runs `scratch\port\gate.sh` before every push of orch and every run; a failure stops the line.

## Claims: a fault outside your brief (owner's plan watch, 2026-11-29)
Two fixes were each made twice in one night (the contract's sample key; the state cases' reused fence value): a fault
in shared code that every lane's gate run meets was fixed or diagnosed by each lane on its own.
- `scratch\port\lanes\CLAIMS.md` has one line per fault outside a lane's brief: what, who, when, branch.
- Meeting a gate flake or a fault of orch's own: look there first. If it is claimed, wait for that fix or work around
  it and say so in one line of your hand-back; do not fix or diagnose it again. If it is not claimed, add your line
  BEFORE you start.
- The side session "Open-world game PC architecture" keeps the file tidy; the orchestrator closes a line when the
  fix is in orch.

## Briefs are files (the watcher, 2026-11-29)
Every brief the orchestrator sends is also written to `briefs\<lane>-<round>.md` (the same text, amendments added to
the same file), so it survives a restart and can be read against the plan and the other lanes' work. A lane works from
the file; if a message and the file differ, it asks.
