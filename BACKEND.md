# The PC back end at the engine's own graphics layer (hard spots)

2026-11-27, orchestrator. Decision basis: `exe\answers\sga-layer.md` (lane X's verdict: a partial seam, usable; X-605..X-610), my counts (`exe\answers\sga-counts.tsv`), lane C's run-time callers (`exe\requests\C-sga-callers.md`), the public reference (`pc-rage-reference.md`). Contracts per function: `exe\answers\sga-contracts.md` (lane X). Addresses live only here and in `sites\`, never in git.

## What this is
The engine's graphics back end is about 138 functions behind one per-thread context. We replace the functions at the hard spots with PC-native ones (hash-checked patch sites: a jump at the function's entry to ours), and keep the driver-level answers where the engine's call is already the same Direct3D 12 call (render state, draws, barriers). One author (the orchestrator) writes the replacements in one module, `gfx::backend`; lanes C and F test and review; lane X verifies each contract.

Every replacement keeps the engine's side of the contract exactly: the same arguments, the same return value, every field the engine later reads. What changes is what happens underneath.

## The rule (the owner agreed, 2026-11-27 21:10): patches first
At each hard spot, make the smallest change that reaches the PC form: change a constant or a flag in the game's code at a hash-checked site where that does it; replace a whole function only where a call-level answer cannot reach the PC form. The table below is the map, not a mandate to rewrite every row. Expected: more patches than replaced functions.

First patch, coordinated between lanes X, C and D because it changes what every converted shader reads:
1. Lane X: the sites where the ring allocator is called for constants with alignment 0x10 (FUN_144d9f510, FUN_144d9f200, the main-constants path FUN_144e3d460 and any other caller of FUN_144d9f3e0), and whether the ring's size tolerates 256-byte alignment for a frame's constants (about 22,000 a frame at the plan's count).
2. Lane C: when a constant buffer's address is on the 256-byte line, a real constant-buffer view (or a root-level bind) instead of a raw buffer view; a counter for any that is not.
3. Lane D: converted programs read a real constant buffer when the fact word says so; the remainder add goes for those; the conversion is re-run and re-checked.
4. Nothing merges until all three are ready: the patch, the bind and the re-converted shaders go on one train.

## Replacement list, in build order

| # | Hard spot | Game functions (lane X) | Today, at the driver level | PC form at this level |
|---|---|---|---|---|
| 1 | Per-frame constants | FUN_144d9f510 (and FUN_144d9f3e0, the ring allocation it calls with alignment 0x10) | a raw buffer view created per constant buffer per frame; an address lookup; remainder and fact tables read by every converted shader | allocate from our own per-frame upload ring on Direct3D 12's 256-byte line; write the engine's slot record as it expects; put (card address, size) in the 32-byte record; bind as a root constant-buffer view at draw. No view is created; converted shaders read real constant buffers; the remainder table goes |
| 2 | Buffer data | FUN_144d9f200 | the same ring; a view made through device slot 70 | the same upload ring; the view made once per ring block and reused with an offset, or bound at root level |
| 3 | Immediate vertices | FUN_14517a290 (81 sites) | written into the ring; bound by address with a lookup | the same upload ring; the vertex-buffer view from ring block and offset, no lookup |
| 4 | Descriptor-table fill | FUN_144d9efd0 (thunk FUN_144d9efb0, 4 sites), ring tables FUN_142484aa0, and the six inlined record copies (X-241) | records copied by the game; each translated to a view through a second heap copy at bind | the 32-byte record is ours to define (the game only copies it): it holds an index into our view cache or a constant's (address, size). The fill writes straight into the shader-visible heap for views and a list of root binds for constants. The second heap copy goes |
| 5 | Views | about 13 wrappers over device slots 17-21, 70, 71 | a driver view per call, per frame | a cache keyed by (resource, description); the wrapper returns a record holding the cache index |
| 6 | Creation | FUN_14193de10, FUN_141e86440, FUN_1456f7fc0 (slot 133 at game addresses), FUN_142481aa0 (committed) | resources placed over the game's memory; homes looked up by address later | the real resource made here once; the object the engine gets carries it; the game address is recorded for the memory model (lane B) only where the engine really reads or writes that memory |
| 7 | Pipelines and their cache | FUN_142479760, FUN_14247fd30, FUN_1424774c0, FUN_142480050; the cache load FUN_14248e070 | cached-pipeline requests answered "failed" (10,283 in the last run) | pipelines built from our converted programs at load; the engine's own cache header answered valid from an `ID3D12PipelineLibrary` kept on disk beside the shader cache |
| 8 | Present | about 6 functions | the game's surface copied into the swap chain | unchanged in form; moved here so frame pacing has one owner |
| 9 | Fence, heaps | FUN_141d0b2b0; FUN_141c744f0, FUN_141cf3280, FUN_141f75f60 | a watcher thread per fence value cell | the value cell written when we signal; no thread |

Not replaced (the engine's call is already the Direct3D 12 call, answered at the driver level as today): render state through the flush callbacks, draws and dispatches, barriers, clears, copies.

Not behind any function (stays with lane B's memory model): the card reading data by game address (X-570), the frame-gate cell written by the processor (X-551), per-object release, the game's own waits.

## What I read myself in FUN_144d9f510 (to be confirmed by lane X's contract)
- Arguments: (context + 0x12780, slot index, source bytes, size).
- It asks the ring for `size` bytes with alignment 0x10, copies the bytes, calls FUN_140006b10(context, slot, destination, 0), and fills a 0x40-byte per-slot record in the context (size in 16-byte units, a flags word, the offset of the bytes from the ring's base, a pointer to the 32-byte descriptor record).
- Then one of two paths, chosen by a byte in the device object we hand the game (device object + 0x18): either it writes the record itself (card address + a tag in the first quad, size and a tag in the second), with no call at all; or it calls device slot 17 with (address, size).
- So the alignment is one argument at the call, and the "no call" path is selected by a field of our own object: both are ours to choose.

**Verified by lane X (sga-layer.md §6, X-613, X-616), with two corrections.** (1) The record this function writes is 16 bytes (two quads), not 32; the 32-byte records belong to the slot-24 copy path. (2) The card address is the ring's card base plus the copy's offset from the ring base. Settled as well: the byte at +0x18 is written by gfx as 1 and by no game code, it switches 11 functions (6 constant-buffer view sites on slot 17, 5 single descriptor copies on slot 24), and with our 1 all 11 call, so every constant upload reaches gfx as a call today: there is no hole, and the constants train does not wait on this question any more.

**Both-ends evidence for this layer:** `REBUILD-EVIDENCE.md` (2026-11-27 night). The engine's own PC builds have the same layer with a driver object of about 100 slots under it; row 7's pipeline library has a shipped precedent (an adapter-keyed cache file plus a warm-up list built at load).

## Proof before any run
Each replacement gets a processor-only test against a recorded contract (arguments in, fields out), and the software renderer's tests. The gathering run then checks all of it at once with the listener, the writers census and the object-access census.
