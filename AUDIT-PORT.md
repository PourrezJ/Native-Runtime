# Whole-program audit: is this what a PC porting studio would build?

2026-11-27, by the orchestrator in person (the owner's order: "you have to do this, not a sub-agent"). Read for it: PLAN sections 0-9 again; the design notes at the head of every source file in all eight crates (39,000 lines in the tree); the code paths named below; the card runs gate1ag..gate1ai; the first line-level report in `scratch\port\audit\`. The line-level reports from reviewers are supporting detail; the verdicts here are mine.

## 0. The source-code point, settled
The game's exe is the whole program: unencrypted, mapped by lane X function by function, and every function in it can be read, changed or replaced by a native function of ours at a named, hash-checked site. Whatever a studio would change in source, we change there. Nothing in this project is limited by not having source, and that sentence is not to appear again in any report, brief or comment.

The evidence that we have not been working that way: **we change the game's code in 8 places** (6 in graphics, 2 in memory). Everything else is answered at the console's call surface, with the game's console-shaped behaviour left as it is and machinery of ours built around it. That is the root deviation. A porting engineer changes the engine where it assumes the console; we mostly accommodated the assumption.

## 1. Verdict by system

| System | What a PC porting studio does | What we built | Verdict |
|---|---|---|---|
| Game code | runs natively as a Windows process | the exe mapped and run natively; Windows imports go straight to Windows | **Right.** Keep. |
| Shaders | PC shaders compiled ahead of time | console GPU programs lifted to HLSL, DXC ahead of time, disk cache; control flow rebuilt per thread; checked against a reference | **Right approach, wrong pace and two wrong forms** (see 2.1, 2.4). 1,255 of 21,522. |
| Ray tracing | hardware structures and ray queries | builds and refits on the card; walks become `RayQuery` | **Right approach.** Open: tracers not converted; builds read some geometry from PC memory (2.2). |
| Per-draw constants | a per-frame upload ring; constants bound by address, no descriptor made per draw | about 22,000 buffer views created every frame, one per constant buffer, each with an address lookup and two table writes of ours | **Wrong form.** This is the measured 80% of our frame cost. Redo (2.1). |
| Memory the card reads | lives in card memory; an address resolves to a resource by arithmetic | card heaps placed at the game's addresses for the pool and (since tonight) the graphics heap; everything else falls back to PC memory opened for the card, silently | **Half right.** The placed-card-heap form is a true PC form. The PC-memory fallback as a silent default is the old habit. Finish (2.2). |
| Card results the processor reads | read-back buffers, only for what is read | three pools, 2.3 GB, PC memory opened for the card (the plan's own choice) | **Unproven.** Count what the card reads from them, then split (2.2). |
| Streamed assets | cooked for PC ahead of time; at run time read straight into the card | decoded and re-laid-out on arrival, on workers, once per arrival; one lock held while converting, which game threads wait on | **Acceptable at arrival, wrong where it blocks a frame.** Fix the lock now; an ahead-of-time asset cache is the PC form and follows (2.3). |
| Descriptors | each distinct view made once in a CPU-only heap, then copied into the frame's table | a full second copy of the 1,000,000-slot heap kept in step; every view the game writes is made again by the driver each frame and copied twice; five slot lookups, four global locks per view | **Wrong form** (corrected after the line-level report: I first called this right). The slot remap is forced by the card's limit and stays; the kept-in-step copy and the per-frame creation go (2.1). |
| Graphics calls | the renderer's Direct3D 12 backend | each interface method is the same Direct3D 12 call made at once; but every address the game passes is looked up again at every bind under a global lock, and up to 16 lookups are made per draw | **Right shape, wrong hot path** (2.6a). Open: unwritten methods on the path. |
| Waits and fences | fences | the game's waits on a memory word are a processor spin on a worker that holds submits, maps and presents behind it; one watcher thread per fence | **Wrong form.** The game's writer of the word signals a real fence (2.6b). |
| Pipelines | built at load, kept in a pipeline library on disk | the game's pre-warm calls are answered "failed"; about 39 pipelines a present would compile during play | **Wrong today** (2.6c). |
| Present, pacing | flip-model swap chain, frame-latency wait | the same; one copy of the game's surface into the back buffer | **Right.** |
| System services | the platform's PC services or local equivalents | local answers (one user, saves as files); task queue and user/save interfaces unfinished; one OS thread per callback | **Right direction, unfinished.** Thread pool form needed. |
| Input | GameInput | Windows' own GameInput | **Right.** |
| Sound | decode, mix, WASAPI/XAudio2 output | Windows' Opus decoder behind a switch; a pass-through in place of the console's effect unit; **no output to speakers exists** | **Wrong today.** Find the final mix and play it (2.5). |
| Diagnostics | profilers, counters | counters and a meter (fine); page-fault watching tools | Instruments only; delete once used. |

## 2. What changes

### 2.1 Constants and per-frame views: change the game's side, stop translating per draw (lanes C, D, X)
Today (`gfx\src\lib.rs`, the constant-buffer view method): for each of about 22,000 constant buffers a frame we look the address up in memory's tables, create a raw buffer view, and write a remainder and an 8-word fact record; converted shaders then add the remainder to every constant read. A PC renderer creates nothing per draw: constants sit in a per-frame upload ring and are bound by address.
- Step 1 (C, card probe): which root-level bind takes the game's constant addresses as they are (root constant buffer view or root buffer view), and at what alignment. Read Microsoft's documentation first; then one probe on the card.
- Step 2 (X): where the game's constant allocator sets its alignment, and where it writes each constant-buffer record. If the alignment is one constant in the game's code, it becomes a patch site at Direct3D 12's line.
- Step 3 (D): from the 21,522 root signatures, how many constant buffers each uses and whether they fit as root-level binds.
- Then: the game's "make a constant buffer view" becomes a plain record of (address, size); a table bind sets the root-level binds from the record. No view creation, no remainder table, no fact record for constants, and converted shaders read real constant buffers.
- The same question for the about 3,700 views a present made at a bare GPU address: cached by (resource, offset, description), made once.

### 2.2 Memory: no PC-memory home for anything the card reads (lane B, with E and F)
Done tonight: the graphics heap's one buffer is in card memory by default (proven on the card). Left, all from the line-level audit: the heap's first two parts; two commit classes; resources that fall back; a counter per bind named "slow form" so a run proves zero; vertex, index and ray-tracing geometry binds that streaming never hears of (they are read from PC memory every frame); the ray-tracing hit table in an upload heap. Coherent pools: count what the card reads from them, then decide.

### 2.3 Streaming: never block a frame; then cook ahead (lane E)
Now: the global lock held while workers convert textures, and the wait every upload puts on every game queue. Next: an ahead-of-time asset cache (decoded, PC layout) beside the shader cache, so run-time streaming is a read into the card. The second waits on the first and on a measured streaming cost in the bedroom.

### 2.4 Shaders: everything, natively formed (all converting lanes; lane D leads)
The approach stands. The pace was mine and is fixed: every lane is on it, classes split by owner. Forms to drop as 2.1 lands: the remainder add on constant reads; hand-kept descriptor facts where HLSL has the native query. A converted program that the reference check has not passed does not count; lane X refuted one layout assumption tonight (X-542), so the 1,255 are re-checked after lane D's fix before they are counted again.

### 2.5 Sound (lane E after 2.3's first step; lane X for the fact)
Find where the game's own mixer hands off its final mix; replace that hand-off with a WASAPI stream. No stand-in for the console's audio units remains on the path.

### 2.6 System services (lane A)
Task-queue submit, user, saves, title: written before the run asks. Callbacks on the Windows thread pool.

### 2.7 The working rule from here
At every stop and every design choice, the first question is "what would the engine's PC backend do here, and where in the game's code is the console assumption made?" If the answer is a function in the exe, lane X finds it and we replace or patch it. Machinery of ours that preserves a console assumption needs a written reason why changing the game at that spot is worse.

## 3. What is kept, what is redone
Kept as built: the loader and import binding, the exe ledger, the shader decoder, structurer, lifter and reference check, the texture and inflate decoders, hardware ray-tracing builds, the graphics call table, the present, GameInput, the placed card heaps.
Redone: per-draw constants and per-frame view creation (2.1); every PC-memory home the card reads (2.2); the streaming lock (2.3); sound output (2.5).
Finished rather than redone: the converter, system services, the tracers.

## 4. Correction to what I told the owner earlier
I said the deviation was in my running of the build and not in the plan. That was not accurate. The plan's own section 5 kept the graphics heap in PC memory with a per-submission copy and put the coherent pools in PC memory, and section 6 chose "22,000 constant buffers a frame bound as plain buffer views". Those choices were written into the plan and then built faithfully. They are amended by decision 4 (the standing rule) and decision 5 below.

## 5. What the line-level reports add (read in full: `audit\gfx.md`, `audit\stream-rt-app.md`, `audit\mem-host-sys.md`; `audit\shader.md` still being written)
Counts: graphics A 17, B 8, C 6; streaming, ray tracing and app A 22, B 7, C 7; memory, host and system A 10, B 7, C 10. Together they show one picture, in five recurring forms:

1. **Translate again at every use.** The game hands us an address; we search for its home under a global lock, ask the driver for the resource's description and address, and take a reference, at every bind, view, vertex slot and build (gfx A5, A6, A13; rt A2). Up to about 200,000 lookups a frame from vertex slots alone. A port resolves once: at creation, or at the call that changes the binding.
2. **Make again every frame.** Views (gfx A1), draw-constant pages (A7), timestamp heaps (A8), card buffers per view of a range (stream A4), one heap per texture level (A21). A port makes each once and reuses it.
3. **PC memory as the silent fallback.** Any address nobody registered is read by the card from PC memory, with no counter that says so (mem A-1, A-2, A-5, A-6; gfx A2, A3, A4; stream A1, A16; rt A2, A3). Geometry bound by address and ray-tracing geometry fall in it today.
4. **Console driver internals rebuilt with threads and round trips.** The memory-wait worker and its spin (gfx A9), a watcher thread per fence (A10), linear rows tiled into the console layout and converted straight back (stream A9), video frames compared whole and converted again each frame (A8), remainder and fact tables standing in for a console descriptor (gfx A17).
5. **Frame blocked by background work.** One lock over the whole streaming pool held during conversion (stream A5); every game queue waits on every upload (A7); 32 workers plus 32 more per large level against the game's pinned threads (A20).

Two findings bear on what I changed tonight:
- **The graphics heap move covers the game's view-table ring.** The game's view table sits across the first three parts of the graphics heap, and the part I moved to card memory holds descriptor records the processor writes and reads back (mem A-3, C-9). So the move as made puts processor reads on card memory. Direction right, cut wrong: descriptor records belong in PC memory (the card never reads them), constants in card memory. Lane B and lane X settle the cut from the game's own layout; until then the measured read-back per frame decides whether the fallback switch is used for runs.
- **The 1,255 converted programs are not all correct** until re-checked after lane X's X-542 correction.

### 2.6 Added to "what changes" from the reports
- (a) **Resolve once** (lanes C, B): a home carries its card address and resource with no driver calls on lookup; the table is read-mostly; the vertex-slot table is built when the game sets vertex buffers, not per draw; every bind in the streaming window tells streaming.
- (b) **Real fences** (lanes C, X): the game's writer of each waited word also signals a fence; the list's wait becomes a queue wait; the worker, the spin, the deferrals and the per-fence threads are deleted.
- (c) **Pipelines at load** (lanes C, D): the pre-warm calls build the real pipelines; a pipeline library on disk.
- (d) **Streaming window as one card buffer** (lane E): one tiled buffer over the whole window, a card tile per page, filled once at arrival; no per-view copies, no PC-memory fallback for geometry; ray-tracing builds read it.
- (e) **Correctness holes** that would show as a wrong or missing picture: screen-door fade not done (gfx A15), stored structures with no geometry found not built (rt A13), unread texture layouts shown empty (stream A17), option bits 5-7 stop the game (stream B1), list slot 62 unwritten (gfx B1).

## 6. The shader report (`audit\shader.md`, read in full): A 14, B 22, C 12
What it changes in the picture:
- **"Converted" has meant "compiles", not "correct".** The 1,255 in `lift.tsv` are programs whose HLSL the compiler accepted. The converter's own count of programs compared against the original is 0; lane F's separate check agreed on 530 on its own branch. From here a program counts only when the reference check has passed it, and the hourly figure uses that number.
- **The count is first-refusal only**, so each class's size is the most a fix can unlock; and the structurer's real reason is thrown away for 1,604 programs, so the table names the wrong blocker for them (fix: keep the second reason).
- **Two finished pieces are not wired in**: the mesh-shader skeleton (7,498 programs wait on a refusal that says "not in slice 1") and the ray-walk emitter (the 64 walk programs). This is a wiring failure across lanes, which is mine.
- **Speed and picture defects already in the converted output**: every fused multiply-add computed in double precision (1/64 rate on this card; the hottest arithmetic path); every cross-lane read through two group barriers; buffer formats decoded in software with about 40 branches per load; images always read as float4 (integer formats read wrong); wave votes taken at the wrong place; a structurer check that accepts a program none of whose test runs was compared; three silent zeros.
- **The text of the converted shaders transcribes the console's register file** (v0.., s0.., exec, `amd_*` helpers). The compiler erases it, so it costs nothing at run time, but it is exactly the console thinking the owner asked not to see; values get named from the game's own signatures.
- **The work list is 17 groups with a stated independence map** (11 groups that different developers can take at once; the launch-register groups share one function and go to one developer or the function is split per stage first).
