# ALFRED against our native runtime, and whether to continue (orchestrator, 2026-11-28 evening)

Asked by the owner: study github.com/ZSlayerHQ/VIctory-ALFRED, compare it honestly with our native build, say
whether to continue. Pictures: `scratch\port\diagrams\native-runtime-now.png`, `native-vs-alfred.png`.

## 1. What I read, and how
- **In full, first line to last:** the owner's prompt; `HANDOFF-2026-11-28.md` (641 lines); `ONE-RUN-GATE.md`;
  `DOOR.md`; `CONTRACTS.md`; `contracts\x-bytes.md`; `PLAN.md` (353 lines); memory `handoff-latest.md` (420 lines),
  `re-tools-every-run.md`, `the-plan.md`, `contracts-for-the-whole-game.md`; ALFRED's `README.md`,
  `KNOWN-FAULTS.md`, `TASKS.md`, `issues\STATUS.md`, `THIRD-PARTY.md`, `victory\README.md`,
  `victory\docs\architecture.md`, `replay.md`, `windows-memory.md`, `native-graphics-proposal.md`.
- **At module level (file headers and the tree, not every line):** ALFRED's source: `victory-gpu\src\lib.rs`,
  `shadow.rs`, `watch.rs`, `list.rs`, `list\thin.rs`, `port.rs`, `titlewrite.rs`, `victory-hle\src\modules\d3d12x.rs`,
  `victory-loader\src\frame_rate.rs`, `write_sites.rs`, `console_insn.rs`, `apps\victory\src\upscaler_patch.rs`,
  `native_1440p.rs` (the last seven at GitHub head 68cf2d7; the copy on disk is 2cae806, three commits behind).
  Its crates are 264 files, 9.6 MB; I did not read them line by line.
- **Ours:** `gfx\src\lib.rs` lines 1-230, `host\src\meter.rs` 1-75, the two patch-site files, crate sizes, the
  git log, `contracts\c.md` lines 1-40 and its slot 72/74 rows, the last run's log (`gate6w2.log`: its `sec`
  lines, counters, errors, summary), the stills of five door runs.
- **Read in full after the verdict was first given:** `exe\LEDGER.md` (958 lines; section 8).
- **Not read:** ALFRED's `AGENTS.md`, `CONTRIBUTING.md`, `docs\DIAGNOSTICS.md`, `victory\docs\dlss.md`,
  `linux-proton.md`, `asset-policy.md`, `references\`, the 46 issue pages, the harness; the other contract
  tables (`a.md`, `b.md`, `d.md` to `h.md`) beyond their totals in ONE-RUN-GATE.md.

## 2. The premise that was wrong
The owner was told the native build "intercepts the game engine directly instead of the Xbox layer on top of
the engine". The code says otherwise (verified):
- `native\crates\gfx\src\lib.rs` lines 3-12: "The game calls methods on objects we give it ... Each object is a
  table of function pointers in the console interface's slot order." Lines 60-71: it answers
  `d3d12_xs.dll!D3D12XboxCreateDevice` and the rest. That is the console's Direct3D 12 API.
- ALFRED's `victory-hle\src\modules\d3d12x.rs` answers the same `d3d12_xs.dll` exports, and its
  `victory-gpu\src\lib.rs` uses the same trick (list limits at zero so every command arrives as a call).
- The game's own code is changed at 8 places by us (log: "8 patch sites applied"; `sites\gfx.patches.txt`: six
  inlined descriptor copies; `sites\mem.patches.txt`: two chunk-pool calls). ALFRED changes the game's code in
  more places: the frame-rate setting (2 sites), the upscaler path for DLSS and frame generation, the output
  size (4 sites), and write sites it finds while running.
- The engine's own graphics back end (138 functions, "sga") was mapped on 2026-11-27 and a targeted replacement
  was recommended, then put on hold as "patches first" (memory `handoff-latest.md`). It is not built.
- `xlate` (69,052 lines of the workspace's 154,000) is the old fork's shader translator (PLAN decision 9): the
  same translator family ALFRED uses.

So both programs are a replacement platform layer under the same console API. Ours is "more native" in three
design choices only: calls passed to Direct3D 12 at once, game memory used in place instead of copied, and ray
tracing meant for the card's ray-tracing hardware.

**"We might as well have the source code" (the owner, this session).** True for the boundary we work at: every
console call's site can be read, and the 138-function graphics back end is mapped. Not true for the whole game:
about 5.5 % of its 361,367 functions have been read or classified (`contracts\x-bytes.md`). And for ultrawide
the source of the game's projection has not been found yet (PLAN 16D); ALFRED's 1440p patch shows the four
output-size sites.

## 3. ALFRED in one page
- A line of VIctory (Marvisak), through foxhound, on VIctory-NVIDIA as its base since 2026-11-28. GPL-3.
- The game's code runs natively. `victory-loader` maps and binds; `victory-hle` answers the console (memory,
  DirectStorage, saves, input, audio); `victory-gpu` answers D3D12.X; `victory-shader` turns console GPU code
  into DXIL when the game makes a pipeline (with a preload).
- Memory: host copies of the game's buffers ("shadow"), kept in step by write watching (64 KiB pages),
  refreshed before each submission and copied back after it. An in-place form exists (`port.rs`, "Renderer
  port #1"), off by default.
- Submission: with `VICTORY_THIN=1` each list call only writes its arguments down; ALFRED's threads translate
  the stream (their note: 45,000 to 60,000 list calls a frame, 3.5 us each when translated inside the call).
- Ray tracing: the game's own walks as ordinary compute, off by default with a stand-in light.
- Their own figures (RTX 5090 32 GB, Series X profile, 4K, 2026-11-28): 40 to 45 ms a frame (22 to 25 fps);
  54 to 56 ms with the game's ray-traced light on; "the limit is one processor thread that prepares the
  title's work for the card, not the card"; about 222 of 25,800 programs do not translate; video memory on
  smaller cards "not yet measured", "the goal is to fit 12 GB cards"; cards other than the 5090 untested.
- It has what we do not: it reaches the world and stays, DLSS, DLSS and FSR 3 frame generation, 1440p output,
  a settings menu, a frame record and replay tool (`victory replay`), PS4/PS5 pads.
- Its task list names as open work: buffers written straight into card memory, "the native memory model",
  spreading the submitting thread across cores, ray-tracing structures on hardware, memory that follows the
  card's budget.

## 4. ALFRED's base measured on this PC (the run already on disk: ref3)
`logs\native\ref3.*`: VIctory-NVIDIA 63b902f, its release build with its own launcher's settings, Series X
profile, this card, the owner's save, 2026-11-28 05:13. One run. PresentMon:

| Phase (s from launch) | Presents | Between presents, median |
|---|---|---|
| start screen 2.2 to 35.5 | 868 | 33.3 ms |
| loading 39.1 to 62 | 495 | 33.3 ms |
| world 62 to 122 | 191 | 302 ms |
| world 122 to 200 | 495 | 108 ms |
| world 200 to 297 | 281 | 225 ms |
| world, all 235 s | 967 | 149 ms (p95 635, worst 4,644) |

Its own log in the world: about 10,500 draws a frame, 330 to 350 "dropped without a host pipeline", copies
100 to 120 MB a frame, "9,231 MB against a line of 8,463 MB" of card memory. Its launcher's defaults use the
ambient stand-in, so the game's ray-traced light was off. Caveats, all of which make this ALFRED's worst case
rather than ALFRED as it ships: one run; the base, not ALFRED's head (which added a memory-stack port); started
with `victory run` at a 3840x2160 output, where ALFRED's own `play` default is a 2560x1440 output with DLSS
(no 4K targets); frames of 1.2 to 1.7 s in its log are stalls, not steady cost; I did not check whether lanes
were compiling at 05:13, so it may be a shared-processor run. Other people's reports for this family on an RTX
3080 (memory `handoff-latest.md`): 15 to 27 fps at 1080p output with ray tracing off, 8 to 11 with it on, 79 to
85 ms for one fork. ALFRED's head at its default has not been measured on this PC.

### 4b. The same reference at its own 1440p output (run ref1440a, 2026-11-28 14:40, added after the plan)
`scratch\port\refrun-1440.sh` (refrun2.sh plus `VICTORY_NATIVE_1440P=1`), a quiet machine, one run, its first
at that output; the game's own upscaling (NVIDIA's DLSS files are not placed).
- PresentMon: start screen 33.2 ms; the world from 81 s: **median 188.9 ms between presents** (p95 335.5), about
  4.7 frames a second; 3,071 presents in the run.
- Its own frame split in the world (median of 36 lines after a 20 s settle): frame 206.8 ms = preparing 33.6
  (copies 15.2 ms, 78 MB) + on the card 146.1 + copying back 23.7 (23 MB); 5,140 draws a frame, 314 dropped.
- So the 1440p output does not lift it on this PC: the card is the larger part of its frame here, and the
  "would change the plan" condition (30 fps at its default with real lighting) is not met.
Picture: `diagrams\frame-life.png` (what happens to one frame in each).

## 5. Ours, measured (branch orch 708f2c7, run gate6w2 and the runs before it)
- Boot to first present 4.9 s. Start screen 30 frames a second at 33.3 ms, with gfx's working time 0.9 to
  2.6 ms a frame there (all threads, waits excluded: `host\src\meter.rs`). That is the only measurement that
  touches the thin-layer claim.
- Load: 185 to 265 s to the world's door (the reference: 62 s). In the late load gfx's working time is 45 to
  180 ms a frame over all threads.
- World: a few frames presented (2.6 s each in gate6j and gate6k, 43.9 s in gate6i), then a stall with the
  card at 100 %. No steady frame rate has ever been measured. Ray tracing off in all of these runs. The last
  stills of gate6k, gate6r, gate6t2, gate6v2 and gate6w2 all show the loading art: no picture of a native world
  frame was found.
- The pool is in PC memory in these runs (`VICTORY_MEM_POOL_IN_PC=1`): the design's card-memory form is off.
- Wrong answers counted in gate6w2 (210 s, 4,558 presents): 65,357 table entries a program reads given a null
  view; 38,415 texture views at an address with no texture there; 24,316 buffer entries of another form than
  the program's; 7,783 texture entries in a layout the access does not allow; 5,870 descriptor tables outside
  the view ring; 3,679 entries gfx never put a view in; 2,324 access and 2,054 kind mismatches; 1,613 buffers
  with fewer bytes than the program reads; 1,295 root views with no home; 953 uses of the ray-tracing builder
  before it was made; 25,450 cached-pipeline calls answered "failed"; 25 Direct3D errors of five kinds; 10 GPU
  waits not opened in 10 s and sent on.
- Validation: "SUMMARY methods called 227, unwritten 0, rejected 8, unjudged 50,244,599"; 47 answers were
  accepted by a check of the game's. `contracts\c.md` says of itself that MATCH "does not yet mean every
  argument shape the game uses is in a test"; its row for list slot 72 reads MATCH while the form the game
  uses at the door (flags 0) was skipped and cost five runs (R13).
- Size and age: about 54,000 lines of new platform code (gfx 18,692; stream 11,524; host 7,166; sys 7,051;
  mem 6,744; rt 3,184), 1,559 commits since 2026-11-27, written by nine lanes and merged by a train.

## 6. Verdict
- **Right now ALFRED is the better program.** It plays; ours does not show one steady world frame.
- **For this goal on this PC, ALFRED's line has no evidence of getting there.** Its best is 40 to 45 ms on a
  32 GB RTX 5090 with the real lighting switched off, limited by one preparing thread; on this PC its base gave
  a median of 149 ms in the world in one run at 4K output, and others report 8 to 27 fps on an RTX 3080 at
  reduced output; its head at its 1440p default is unmeasured here; nothing anywhere shows 30 fps with the real
  lighting on a 10 GB card, which is below even its stated goal (12 GB). To reach the Series X picture at 30 fps here it needs the three changes our design
  starts from, made inside a codebase built around the copies.
- **Ours has the right shape and has proven nothing in the world.** The speed claim rests on one measurement
  at the start screen. Hardware ray tracing has never run in the world (the old layer's attempt gave 16 to
  30 s frames). 10 GB of card memory is tight at a 3840x2160 output even with ray tracing off (about 1.1 GB
  over the budget at the door).
- **Recommendation: continue the native path, on one condition and with a changed method.** The condition is
  a named proof point, and the work is judged against it: *steady world frames with ray tracing off, the
  wrong-answer table at zero, and the frame split printed (card time, our layer's time on the critical thread,
  the game's own time).* If at that point the card time or our layer is far from the budget for a structural
  reason, stop and reassess with that number in hand. Until then no result of ours argues for or against the
  design's speed.
- The changed method is the owner's own diagnosis: validation before runs. A run confirms; it does not find.

## 7. If the owner continues: the order I would work in
1. **Use the reference as an oracle.** ALFRED's base reaches the world here in 62 s, so for every call the
   game makes at the door it holds a working answer. Its frame recorder (`VICTORY_RECORD`, diagnostics build)
   and our call listener give the same frame from both sides; each of our mismatch kinds is compared with what
   the reference bound there. A replay of its captured frame on this card also gives the card's cost of the
   game's frame on a 3080 before we invest further.
2. **Contracts that mean something:** for each console call, the kit header's declaration, the exe's call sites
   (Ghidra, xscan) with every argument form, the ledger; MATCH only when every form the game uses has a test.
3. **Close the wrong-answer table by class,** largest first: the view and descriptor model (the folded ring's
   collisions), texture views whose address has no texture, buffer forms, then the resource-state model and the
   queue and wait model of the handoff's design notes.
4. **Frame capture and replay for our own gfx,** so a fix is proven in seconds, on the software renderer with
   validation and on the card.
5. **Every pipeline built before the game starts** (28,164 records).
6. Then the proof point of section 6; then ray tracing on hardware; then the PC features (1440p output and
   DLSS exist in ALFRED as GPL-3 patches at known sites).

## 8. The exe ledger: read in full after the verdict (2026-11-28 evening)
`exe\LEDGER.md` is read, lines 1 to 958 (X-1 to X-719), the ten over-long lines included. It changes nothing in
sections 2 to 7 and adds to them:
- X-605 to X-610 are the source of the back-end figures (138 functions, 943 call sites, a "partial seam").
- X-683: descriptor tables are also bound in the persistent part of the view table (62 layout ids, 2 blocks
  each). CORRECTION: I first wrote that those 5,870 binds reached nothing. That was wrong: in the engine path a
  table is passed as its offset and each entry is looked up through the slot table, so they work; the counter
  was a false alarm of our own check (fixed). It shows that the wrong-answer counters of section 5 must each be
  re-judged before being called faults.
- X-637: barrier layout 31 is "present" on the console, not the PC's value 31.
- X-649 to X-656: the console's own driver (with symbols) is the reference for what each call does.
- X-641, X-698: the scene is drawn at 2560x1440 and scaled to 3840x2160.
The plan that follows from all of it is `PLAN-NEXT.md`.
