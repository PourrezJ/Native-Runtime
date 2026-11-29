# The plan from here: from a correct frame to a real PC port (orchestrator, 2026-11-28 evening)

For the owner's approval. Nothing below is started. It continues `PLAN.md`: that file's facts and rules stand
except the four changes listed in section 8. Evidence for every statement about today is in
`COMPARISON-ALFRED-2026-11-28.md` and in the exe ledger (`exe\LEDGER.md`, ids `X-n`), which is now read in full.

## 1. The goal, as the owner set it today
The game runs on any PC stronger than a Series X, with the PC's power actually used:
4K, ultrawide, frame rates above 30, quality raised past the console (textures, level of detail, shadows, ray
tracing, better shaders). First station on that road, unchanged: the Series X picture at 30 fps on this PC.

"1,000 horsepower and the tires slip": measured, this is what a layer does when one processor thread copies and
prepares while the card waits. The plan is built to remove that, not to hide it.

## 2. Three questions answered

**Can we build what you were told: a layer that talks to the engine directly?** Yes, and it is bounded.
- The engine's own graphics back end is in the exe and mapped: 138 functions, 121 KB (it calls itself
  "sga_xbsx"; X-605 to X-610). 503 engine functions call into it at 943 places. About 35 to 40 of the 138 are
  the hard spots (creating resources at game addresses, table fill, constants, pipelines, present, the page
  pool, fences).
- "Talking to the engine directly" means: at load, the first bytes of a back-end function are replaced in
  memory by a jump to a function of ours with the same arguments (a named, hash-checked site, like the 8 we
  have). The file on disk is never changed. It is 138 functions out of 361,367, not "all the functions".
- What it gives: we receive what the engine *means* (these bytes are constants for this draw; make this texture;
  wait for that pass) instead of the console's mechanics for it, so the console-only machinery we rebuild today
  (waits inside a list, console pipeline packets, page mappings) is not needed for what the seam covers.
- What it does not give: the shaders stay console GPU code and still go through the translator, and the view
  numbering the shaders use stays the game's. The shipped video and upscaler DLLs also call the console API,
  so the API layer never disappears entirely.
- When: after the API-level layer shows a correct frame (phase 4 below), one function at a time, each behind a
  switch with today's answer as the fallback. Doing it first would mean writing 138 functions blind.

**Is a merger with ALFRED the better program?** A merger, yes; with ALFRED as the chassis, no.
- ALFRED's speed limit is its core: copies of game memory kept in step, and one thread that prepares each
  submission ("the limit is one processor thread, not the card", their README). That is the slipping tire.
  The same shape was tried here on 2026-11-27 with an older line of the same family (the hybrid: that line's
  core with our parts bolted on) and came out no faster.
- The merger worth making keeps our chassis and takes ALFRED's parts that do not depend on its core:
  1. **Its three engine patches**, which are written for exactly your build (ALFRED's `RETAIL_BUILD` hash equals
     the hash its own log printed for your exe): frame rate, the upscaler path for DLSS and frame generation,
     and the output size. Who wrote them: the upscaler and output-size patches are DexNom's fork's, credited
     in ALFRED's files; the frame-rate patch sits in the base's loader. Each keeps its source named.
  2. **Its translator, only program by program where it does better.** An earlier copy, measured on our
     archive, was behind our own cache (PLAN.md decision 9); its new base is unmeasured. So: one offline
     translate of its head over our archive, and a program is taken only where it converts one ours refuses.
  3. **Itself as the answer key.** It reaches the world on this PC in 62 s. What can be compared with ours is
     what both name alike: which pipelines (by program hash) a frame runs and how often, the targets' sizes and
     formats, the textures a draw binds, the indirect argument values. Its recorder writes down its own host
     calls and copies, so a draw-by-draw match is a hope, not a given. The only reference built here is
     VIctory-NVIDIA 63b902f; fetching and building ALFRED's head needs your yes.
  4. Later: its DLSS and frame-generation glue and its settings menu, as references.
- All of it is GPL-3: fine for a private build; if the result were ever given to others the whole would be GPL-3.

**Where do the quality settings come from?** The game has them already.
- Its own settings file (`storage\settings\settings.xml`, read at start) names them in plain text: `lodScale`,
  `grassLod`, eleven `texLodScale_*` values, `anisotropicFiltering`, `maxTexUpgradesPerFrame`,
  `waterReflectionResX/Y`, `ssroSampleCount`, `treeTessellationEnabled`, `rtDynamicShadows`,
  `rtLODLightShadows`, shadow options, `desiredFPS`, `frameRateLimit`, and a video `width`/`height`.
  (Read from the copy in the old layer's data folder. Which fields the console build honours, and in what
  range, is not read yet: phase 5's first job.)
- Its tunables file (`visualsettings.dat`, 3,198 lines; X-714) and its memory budgets (one word sets the
  streaming pool, 6,236 MiB on Series X, with nine smaller budgets; X-30, X-31) are the other levers.
- The scene is drawn at 2560x1440 and scaled to 3840x2160 by the game's own pass, by one factor of 2/3
  (X-641). Native 4K is that factor at 1.0.
- So "cranking it up" is mostly the engine's own knobs plus headroom, not new rendering code. What cannot be
  promised: textures sharper than the files that ship, and ultrawide before the game's projection code is found
  (PLAN 16D: not found yet).

## 3. The method (what changes from today)
- **A run confirms; it does not find.** Each run today found about one fault per five minutes.
- **Validated means four things, per call:** the kit header's declaration; what the console's own driver does
  with it (its library with symbols, served on port 8092); every argument form the game passes (exe, Ghidra on
  8089, xscan); and a test of ours for each form. `MATCH` in a contract table means exactly that.
- **One verdict table per run:** every wrong-answer counter printed together at the end; a good run reads zero.
- **Proper fixes only:** by class, at the one place all such calls pass, with a test; no time limits, no
  went-ons kept.
- **Lanes, no train:** Opus 5.5 high lanes hand back code; the orchestrator reviews it against the exe, the
  kit and the game, and applies it. Lanes never start the game.

## 4. Phases, each with its proof
Work for later phases may be prepared early; only the proofs are ordered.

### Phase 0: instruments
| What | Why |
|---|---|
| The reference as answer key: what its door frame runs (pipelines by program hash, targets, bound textures, indirect arguments) beside ours; one run at its own 1440p default for the missing number | finds whole classes of wrong answers on paper |
| Capture and replay of our own frames (no game): software renderer with validation, then the card | a fix is proven in seconds, the same way every time |
| The verdict table and contract rows that mean what section 3 says | a run is judged by the table, not by where it died |

### Phase 1: a correct world frame, ray tracing off
Each row is a class counted in the last run (gate6w2), with what the exe says about it.
| Class (count in the last run) | Fix, by class |
|---|---|
| "A descriptor table outside the view ring (not bound)" (5,870) | **CORRECTED after approval, 2026-11-28: this is a false alarm of our own check, not a binding fault.** In the engine path (the one every run uses) a table reaches the shader as its byte offset in the game's table and each entry is looked up through the slot table (`engine.rs` `table_value`), so a table in the persistent region works; the check tested a rule of the other path (`contract.rs` line 126). The check is fixed, and every other counter is re-judged the same way before it is treated as a fault |
| The view ring is folded 108 game chunks onto 54 host chunks, so entries can collide (61 host chunks retaken within two presents) | Proposed, not verified: the game's ring sized to the card through its own count word, so nothing is folded; first read the fourth place that uses the word, when it is set, and how many chunks a frame takes against the game's 10 s starvation watchdog (X-715) |
| Texture views at an address with no texture there (38,415) | Cause to be established from the code and X-335, X-651 (on the console a view at any address just works) |
| Buffers bound in another form, too short, wrong kind (about 30,000) | Re-judged after the first row (many may be collisions); the rest fixed against each program's bind file |
| Direct3D errors: buffer states (527, 538, 1047), texture layouts across queues (1334, 1417) | One state model (design notes in the handoff); the game's own barriers are already PC-form (X-444, X-455); layout 31 is "present" (X-637) |
| GPU waits that time out (10) and end-of-pipe writes | The game's waits and writes become real fences in the game's order; the limits are deleted (X-441 to X-443, X-470) |
| Pipelines compiled at first use; 25,450 "answered failed" | All 28,164 built before the game starts; the game's pre-warm call answered from its own store (X-684, X-685, X-709) |
| Root views with no home (1,295), constants and tables never bound | Each kind traced to its cause, not sunk |

**Proof P1 (the frame is right):** steady world frames, ray tracing off, the verdict table at zero. The frame
split is printed (card time, our layer's time on the critical thread, the game's own time) but is not judged
here: today's runs keep the 2.2 GB pool in PC memory, a form already measured slow where buffers are bound hot
(PLAN.md section 3: a 240 ms card wait), so a slow card at P1 would say nothing new.

### Phase 2: 30 fps, ray tracing off, release build
The pool in card memory (the design's form), our layer at 3 ms or less a frame on the critical thread, loading
no longer tied to frames (target: the world by 115 s), card memory inside its budget.
**Proof P2 (the frame is fast; the gate for the chassis):** median 33.3 ms in the standing view and the
scripted walk, with the pool on the card and card memory inside the budget. **If the card or our layer is far
over budget there for a structural reason, stop and take the other road:** ALFRED's chassis with our parts.

**Decision D1, the owner's, needed before P2 and not today: 10 GB.** The last runs end about 1.1 GB over the
card's budget with the pool using none of the card; the pool on the card adds 2.2 GB. Something has to give on
this card, and under the quality rule each choice may count as a cut, so it is yours: (a) a 2560x1440 output
on this card (the scene is 2560x1440 on the console too; only the final scaled picture shrinks); (b) a smaller
streaming budget (less texture detail held); (c) only the hot buffers on the card, the rest of the pool in PC
memory; or freeing what is ours first (about 1.7 GB of empty tiles in part-used heaps, the depth twins), which
is no cut and is tried before any of the three.

### Phase 3: ray tracing on the card's hardware
The Series X picture complete. **Proof P3:** the same rows with ray tracing on, and the owner's look.
Named risk: the old layer's attempt gave 16 to 30 s frames; if hardware tracing cannot carry the game's walks,
ray tracing as compute costs too much on a 3080 and this phase needs a second design.

### Phase 4: the engine seam (what you were told you had)
Back-end functions replaced by PC-native ones, hard spots first, each a switch. Order by what it removes:
waits and fences, pipelines, present, constants and table fill, resource creation, the page pool.
**Proof P4:** per function, the same picture and the same or better frame split with the switch on.

### Phase 5: the PC port's features
| Feature | Road |
|---|---|
| Settings a player can change | a settings file and an overlay menu over the game's own settings fields |
| Native 4K, DLSS, FSR | the 2/3 factor; ALFRED's upscaler-path patch for this build |
| 60 fps and above | the game's own rate setting (ALFRED's two sites) |
| Ultrawide | output size (ALFRED's four sites, widened) plus the projection and the HUD: research first |
| Quality past the console | `settings.xml` fields, `visualsettings.dat`, the streaming budget word |
| Loose-file overrides (mods) | the engine's own local file device (X-618) |
| Any card above a Series X | AMD and Intel paths (64-lane waves, larger view heaps), memory scaled from 8 to 24 GB and up |

### Phase 6: beyond the console
A larger streaming budget and draw distance, more rays, and improved shaders written from the readable lifter.

## 5. What is in hand for phase 1 already
- The ring count word is used at four places (`0x14247b470`, `0x1443c3a23`, `0x145c5ff62`, written
  `0x14247b48e`); `0x1443c3a23` is not read yet. (The "tables never bound" fault first named here was a false
  alarm of our check: see the corrected row in section 4.)
- The game's quality settings file is on disk and named field by field (what the console build honours: unread).
- ALFRED's patch sites are for this exact build.
- Both analysis servers needed (the game on 8089, the console driver on 8092) are running again.

## 6. Order of work once approved
1. Phase 0's answer-key run and the 1440p-default run of the reference (two runs, the reference only; with
   VIctory-NVIDIA 63b902f as built here, or ALFRED's head if you say yes to fetching and building it).
2. Phase 1's first row (view slots), applied and tested, then the rest by lanes in parallel, each handed back
   for review.
3. Replay of a captured door frame until the verdict table reads zero on the software renderer and the card.
4. Only then the confirming run for P1.

## 7. What would change this plan
- P2 failing structurally (section 4).
- 10 GB: if the Series X profile cannot be held inside this card's memory with the pool on the card and none of
  D1's choices is acceptable, the first station moves to a card with more memory.
- The reference at its 1440p default already holding 30 fps here with real lighting: then its chassis is
  better than this document assumes, and the merger tilts toward it.
- Hardware ray tracing failing in phase 3.

## 8. Changes to PLAN.md that need the owner's word
1. **Rule 1 ("no fork code") is lifted for named ALFRED parts:** its three engine patches (sources named),
   single translated programs where its translator converts what ours refuses, and later its DLSS glue. Its
   memory and submission core stays out.
2. **The goal is widened** to section 1; the Series X picture at 30 fps stays the first station.
3. **The engine seam becomes phase 4** (PLAN.md had it on hold as "patches first").
4. **The two proofs and the fallback are binding:** P1 says the frame is right, P2 says the chassis is fast.
5. **Decision D1 (10 GB) is the owner's**, taken before P2.

## 9. Expected outcomes (added 2026-11-28 at the owner's request)
"Expected" is what the evidence supports; "not promised" is what nothing measured supports yet.

### 9.1 The four lanes running now
| Lane | Outcome it must deliver | What I check | Expected | Not promised |
|---|---|---|---|---|
| I1 truth instruments | After one run, every wrong-answer counter is labelled real fault, false alarm or stale state, with the game's own call sequence beside it; one verdict table per run | Each label against the game's binder code and the console driver | A large part of the roughly 30,000 form, kind and access mismatches are not real (one kind of 5,870 already was not; pipeline 165's are checked at an address holding floats) | The split. Real faults will remain and each becomes a fix |
| I2 card instruments | The run names the pass (pipeline, program) the card spends its seconds in, and the values of the indirect arguments it ran with | That the intervals add up to the submission's card time | One named cause for the 100 % busy card: a garbage count, or a program at its loop cap | That naming it also cures it |
| S state model | Direct3D errors per run: 25 to 0, with a test that was red before for each kind | The whole diff against the game's barrier calls and the console driver | Refused copies now land, so argument buffers hold the game's values | That this alone ends the stall |
| W waits | Gate time-outs per run: 10 to 0; both 10 s limits deleted; six tests | The design against the kit's wait and write calls and the game's five call sites | The door no longer costs 10 s per gate | A cycle-free order in every scene until roaming proves it |

### 9.2 The first native run after they are applied (instrumented, ray tracing off)
What I read, in this order: the verdict table; Direct3D errors; gate time-outs; the pass times of any slow
submission; indirect arguments marked HUGE; the call-trace dumps; the per-second frame lines; stills by time.
- **Expected:** Direct3D errors 0; gate time-outs 0; the busy pass named; every counter labelled.
- **Possible, not promised:** steady world frames already, if the stall came from the refused copies or the
  time-outs.
- **Not expected yet:** 30 fps, a clean picture, ray tracing.
- **A bad sign:** the card still runs away with correct arguments and no errors: then the fault is inside a
  translated program and the shader side takes the lead.

### 9.3 Each proof: what the owner is shown
| Proof | You are shown | Passes when | Expected | Open risk |
|---|---|---|---|---|
| P1 a right frame | Stills of the world beside the reference's; the verdict table; the frame split | Frames are steady, the table reads zero, the picture is no worse than the reference's | Reached: every method exists and the faults are of known kinds | The picture: no still of a native world frame exists yet, so its faults are unknown |
| P2 30 fps, no ray tracing | PresentMon median and 95th percentile, standing and walking; card memory beside its budget | Median 33.3 ms with the pool on the card and memory inside the budget | The card has the room: the console draws this scene at 2560x1440 on a weaker card, and our layer adds no passes | Unproven: our layer's cost in the world, and 10 GB (decision D1) |
| P3 ray tracing | The same numbers with ray tracing on; stills of interiors | The same rows | Unknown | The largest risk in the plan |
| P4 engine seam | Per replaced function: same picture, the frame split before and after | No worse, and the console machinery it replaces is deleted | Shorter loading and less of our own code | Each function is new work |
| P5 features | Each feature on and off: native 4K, DLSS, 60 fps, quality settings | It works and holds its frame time | The game's own settings and three known patches carry most of it | Ultrawide needs the projection code found first |

### 9.4 What the end looks like, in order of confidence
1. The Series X picture without ray tracing at 30 fps on this PC: the most likely outcome of this plan.
2. The same with ray tracing: depends on hardware tracing working, which nothing has shown.
3. 60 fps, native 4K and raised quality: follow from headroom; on a 3080 not all at once.
4. Ultrawide: research, not a promise.

## Addendum: PC features (approved by the owner, 2026-11-29; agreed between the orchestrator and the side session "Open-world game PC architecture")
The owner chose the game's own engine (this plan unchanged) over a rebuilt exe, and told the orchestrator (2026-11-29):
"Prioritize what open world game PC architecture is sending you ... make sure it's applied accurately. And use that
as a go forward." The agreed text, as that session sent it:

**NOW, files only, from the side session:**
- (E) a census of processor-specific instructions in the exe, by extension with counts, guarded and unguarded sites
  apart;
- (C) a census of which of the game's own settings this build honours, as rows for PORT-CATALOG.md sections 3 to 6.
  Until the catalog is on disk the rows go in `scratch\port\lanes\pc-r1-handback.md` and lane S takes them from there.
- Its exe readings stay "inferred" until the orchestrator checks them. Its scripts run at idle priority, never while
  `scratch\port\CARD-RUN` exists. No worktree or branch yet.

**AFTER P1, code hand-backs under RULES.md (the gate included):**
- the input layer in sys (the keys file and input.rs record/play kept working);
- then streaming (read what lane W already meters before adding any timer);
- presets through the game's settings object only, and only as the orchestrator assigns it;
- the fence wait replaced whole for Intel processors.

**AFTER P2:** frame rate above 30 (the game's rate setting, the tearing flag at swap-chain creation, the
frames-in-flight bound kept).

**Two asks carried with it, and their state:**
1. Before the input layer is written: what the game passes at every GameInput call site (reading kinds, the out
   shape, the result codes it tests), one contract row per slot; it also settles whether the game asks for keyboard
   readings. ACCEPTED: the side session reads it from files and hands it back as inferred (pc-r1-handback.md); lane I1
   checks the rows when the input layer is scheduled.
2. One run with a write watch on the heap-size words (who writes them, and when relative to device setup); until then
   presets cannot be promised to size the view table or the arena. ACCEPTED, then AMENDED the same hour: lane S
   corrected its opinion (marked verified by it): the heap-size words are part of the same settings object (a copy of
   0x1e8 bytes at start puts them at settings +0x154 to +0x18c), so there is one route, not two, and no write-watch run
   is needed. What must be read first is what fills that object between its defaults and the copy; a call-hook at
   that copy logging those offsets shows the values. Lane S owes the orchestrator the exact line; the orchestrator
   verifies the site and makes the run.

On `VICTORY_INPUT=pc`: no run until the side session has read how sys switches on it (the keys file lives in the old
input object).
