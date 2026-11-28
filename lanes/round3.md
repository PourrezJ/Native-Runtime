# Round 3 briefs (orchestrator, 2026-11-28 late): why no world frame

The owner's order for this round, in his words: "We're not even translating properly at this moment in time.
Let's figure all of that out first. Why we're crashing, why we're not getting at least 1, 2, or 3 FPS. ... We need
to decipher the calls as much as possible ... understand what the game engine is expecting from us in its result
form, and ... what the D3D engine is expecting from us on the NVIDIA side and the GPU and the CPU."

So no speed work. Every task below ends in two written halves for each call it touches, then the fix:
1. **What the game expects**: from the exe, the kit header and the console driver (RULES.md, "Validated").
2. **What Direct3D 12 on the PC expects of the call we make for it**: Microsoft's documentation and the debug
   layer's rule, cited (page title and the sentence), and what the NVIDIA driver was seen to do in our logs.
3. The mismatch between the two, fixed by class at the one place all such calls pass, with a test that breaks it.

`RULES.md` in this folder is binding, as before. Base: `orch` 5710231. Branch from it as named below; your worktree
must be clean first. Run cargo at idle priority (`start /low /b /wait cargo ...` or PowerShell
`$p=Start-Process cargo ... -PassThru; $p.PriorityClass='Idle'`): the orchestrator makes card runs beside you.
Hand-back file: `scratch\port\lanes\<lane>-r3-handback.md`. Read first: the two last sections of
`scratch\port\HANDOFF-2026-11-28.md` (runs lanes1 and lanes2), in full.

The two runs' logs (read, never rerun): `logs\native\lanes1.log` (stall at the door, present 4,618) and
`logs\native\lanes2.log` (stall in the loading sequence, present 5,313), with their `.verdict.md`,
`.d3d-messages.tsv`, `.passes.tsv`, `.pipeline-uses.tsv`, `.calls.tsv` beside them.

## Lane W (worktree `native-lanes\e-stream`, branch `lane3/w-stream`): the loading stall, and the map that waits
**Seen in lanes2:** at the 8 s and the 20 s stall reports a DirectStorage worker is inside
`stream::card::window_bytes` -> `ID3D12CommandQueue::UpdateTileMappings` -> the NVIDIA driver -> the kernel
(`win32u`), holding the wire lock (two different threads at the two samples: 15012, then 39756). 17 threads wait in
`WireGuard::take`, one of them the game's thread in `gfx::dev_view_at -> home_at -> tell_gpu_use ->
stream::wire::on_gpu_use`. Stream copy queue: fence 22488 of 22541, then 22565 of 22594 (it moves, slowly). Card in
use 10,125 MB against a budget of 9,029 MB. Wire lock totals for the run: wire.rs:761 others waited 531 s, :523
326 s, :665 held 178 s.
**Seen in lanes1:** at the door the game's render thread sits in `gfx::textures::map ->
stream::readback::texture_read`, waiting on the card, while the direct queue's submission does not finish.
**Tasks:**
1. Is the stall a block or a crawl? From the log alone: the copy queue's fence moved 77 in 12 s. Say which, with the
   lines.
2. The two halves for the streaming window: what the game expects of the memory behind it (the console maps physical
   pages; ledger X-30 and the rows on the graphics heap and the streaming pool), and what Direct3D 12 expects of
   reserved buffers and `UpdateTileMappings` (its place in the queue's order, whether the call may block, what the
   budget does to it).
3. Every driver call made while the wire lock is held (list them all, by function). Fix by class: none is made under
   the lock, or state why one must be and bound its wait by design, not by a time limit. A test where the card call
   blocks and the game's thread still gets through `on_gpu_use`.
4. The two halves for a processor map of a texture the card writes (`gfx::textures::map`): what the game expects
   when it maps (the console's memory is shared, the game reads after its own fence: which fence, from the exe), and
   what our read-back waits for. If it waits for more than the game's own fence promises, that is the fault.

## Lane I1 (worktree `native-lanes\c-gfx`, branch `lane3/i1-entries`): table entries nobody wrote
**Seen in lanes1's verdict:** 3,907 "a table entry the program reads that gfx never put a view in", 65,588 entries
given a null view, 39,513 "texture views at an address with no texture there", 2,342 other access, 2,045 other kind,
305 other dimension, 1,619 short. Your place map is applied (`orch` 5710231); lanes2 shows 14,555 signature changes,
0 without a map, 0 "another kind wrote", but lanes2 never reached the door, so the door's counts under the place map
are not known yet.
**Tasks:**
1. For the entries never written: which game code writes a descriptor into the view table (every path, from the
   exe: the six inlined copies are known, X-241; find the rest or prove there are none), and for each path whether
   gfx sees it. Use the trace dumps in lanes1.log (`gfx: trace:`) to name the tables and who bound them.
2. For "texture views at an address with no texture there" (39,513): what the game expects a view made at a GPU
   address (device slots 70, 71) to see when stream has not made the texture yet, and what Direct3D expects of a
   null view in that place. Is a view made before its texture later made real, or does it stay null for ever?
3. The two halves, written, for device slots 9 to 19, 70 and 71 (heaps, handles, view makers, copies): game
   expectation against Direct3D's rule. Fix what mismatches, by class, with tests.

## Lane S (worktree `native-lanes\b-mem`, branch `lane3/s-textures`): what Direct3D expects of texture layouts
**Seen:** lanes1: error 1334 x2 (a barrier names layout SHADER_RESOURCE, the layer holds DIRECT_QUEUE_GENERIC_READ),
1417 x2 (a texture accessed after a barrier with SyncAfter NONE in the same ExecuteCommandLists), 1047 x8 (one
buffer in flight on queue 4 while queue 0 starts read or write barriers on it); lanes2: 1417 x2. Verdict: 7,801 "a
texture entry in a layout the program's access does not allow", which lane I1 showed is inexact (it reads the last
layout recorded on any list, not the layout at the list's place in submission order).
**Tasks:**
1. Direct3D 12's enhanced-barrier rules for textures, written out with citations: layouts per queue type, what
   access each layout allows, SyncAfter NONE, what a texture's layout is at the start of a list and of an
   ExecuteCommandLists, what crosses queues.
2. What the console does with the game's barriers (`xgs12_10.dll`: the list's ResourceBarrier and the X forms), and
   which the game sends (the exe; ledger X-637 for layout 31).
3. One layout model for textures, like `states.rs` for buffers: per list, resolved at submission order, so every
   barrier gfx sends names the layout the layer holds, and the contract check reads the layout at the draw's place.
   Errors 1334 and 1417 by class, with tests on the software renderer under the debug layer.
4. Error 1047: your buffer close-time barriers (`states::close`) meet a buffer another queue still uses (the game's
   async compute, lane W's hand-back). What Direct3D expects of a buffer used on two queues, and the fix.

## Lane I2 (worktree `native-lanes\a-host`, branch `lane3/i2-passes`): the passes the card does not come out of
**Seen in lanes1:** direct-queue submission 9251 (26 lists) never finishes; its lists and pipelines are in the last
stall report (`STALL gfx:   not finished by the card: signal 9251: list ...`). In the world submissions that did
finish, small compute programs took the time: pipeline 794 (CS 77e8be7372d9290dc5d8d955217b43c9, 6,904 bytes)
311 ms for 4 dispatches; 777 (CS 9001604c19935e3d70b1f20fb108734e, 948 bytes) 223 ms for 2; 776 (CS
d83d89bf6c050d538da65517276a6967, 1,184 bytes) 76 ms for 1. `orch` now has a progress mark the card writes at each
pass (`passes.rs` `reached`, shown as `card progress:` in a stall report) and group counts per pass.
**Tasks:**
1. For 776, 777 and 794: the console program (the kit's dxc dump of the game's container), what it does, its group
   size, its loops and their bounds, every buffer it reads and writes; then the translated program in
   `run\native-cache-x20` beside it. What the game expects the pass to cost on the console (threads, iterations) and
   what ours can cost (a loop left only at the translator's limit of 2^20 is the suspect). The dispatch arguments
   come from the game: find the call sites (exe) and what sizes they pass.
2. The same for every compute pipeline in submission 9251's lists, starting with those between the wait on cell
   ..fe08 and the write of cell ..fef8 (lane W's cells; the handoff names them).
3. For each program that can run away on data the title did not write (an unwritten table entry reads zero, a null
   view): a test on the software renderer with hostile data (zeros, all ones, short buffers), as lane G did for the
   door's mesh program (ONE-RUN-GATE.md, R3). A program that does not come out is the finding: name the loop.
4. Say what a run with `VICTORY_D3D_GBV=1` (GPU-based validation) should be read for; the orchestrator runs it.
