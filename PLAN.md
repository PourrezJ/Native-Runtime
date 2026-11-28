# THE PLAN: a native PC runtime for this game, built from nothing (2026-11-27)

This is the one plan. It replaces every earlier brief (BRIEF, GROUNDUP-DESIGN, CUTOVER, OLDPARTS, FULLRUN, NATIVE). A new session can start from this page alone. Where something is not yet proven it is marked **(theory)** and has a gate that proves it.

## 0. What we are building, in one paragraph
A new Windows program, ours, written from an empty folder. It loads the owner's own dump of the game's Series X executable into its own process and runs it as a PC program. The game's logic is not touched: it is already x86-64 Windows-format code and runs on this processor as it is. We write only the game's **platform layer**: the roughly 60 console-only functions it imports, the roughly 230 graphics methods it calls, a converter for its shaders, and patches at the few places where it does a console thing with no call. Memory is handled the way every shipped PC game handles it. Nothing pretends to be a console.

**Goal:** the Series X picture at 30 fps or better on this PC (RTX 3080 10 GB, Ryzen 9 5950X, 64 GB, Windows 11), in any scene.

## 1. Rules (all binding)
1. **No fork code.** The new workspace has no dependency on the old layer or on any downloaded project: not as a library, not as copied files, not as a design reference. "How the old code did it" is never an argument. The old build is used in two ways only: (a) as a measuring stick: its saved binary (git tag `hybrid-last` in `wt-int`) may produce comparison pictures and comparison outputs in tests; (b) **console file formats may be studied in it** (the owner's decision 1): a decoder for a console file format that has no public description is read to learn the format, then a new decoder is written from scratch for the PC, with the format's fixed constant tables carried over as data, and tested bit for bit against the old one. This covers the BCPack texture codec, and the console audio format if gate 2 shows the game uses it. Nothing else in the old code is read.
2. **Sources of truth:** the game's exe, its DLLs and its data files, read with the tools in `C:\Claude\tools` (Ghidra 12.2 served on 127.0.0.1:8089 for the exe and 8090 for the DLLs, x64dis, the static tools; procedures in `scratch\review\re-tools-setup.md`); Windows and Direct3D 12 as documented; and the measured facts in section 3.
3. **Private build.** The owner's own dump, for the owner to play. Never push or publish. No game files, game-derived bytes, decompiler output or byte patterns in any git tree: addresses and notes live in `scratch\port\` only. Nothing is packaged for anyone else.
4. **Memory is one of four kinds, as in any PC game** (section 5). If something seems to need a fifth kind, change the game's code at that spot.
5. **Elastic to the game:** nothing of ours refuses the game for a capacity of ours; it grows and the log counts growth. Real platform limits are named in the log. Hardware-dynamic sizing is parked: this PC only.
6. **Every patch in the game's code** is a named site checked by hash before it is applied; a mismatch stops the start.
7. **Anything not written yet stops loudly:** a counted, named stop or stub. Never a silent zero or a silent success.
8. **Proof:** a zero in a log counts only beside a counter that can fire. Speed claims come from release builds in the same camera view. One game instance at a time; only the orchestrator launches it or touches the card; lanes prove on the CPU or the software renderer and hand the orchestrator a probe command when they need the card.
9. **No `cargo fmt`. No subagents unless unavoidable. Lanes message the orchestrator only with a commit, a blocker, or a fact that changes another lane's piece.**

## 2. Has anyone done this?
Searched 2026-11-27. The general technique exists: run a console's native code and re-answer its platform libraries. For the previous Xbox generation there are compatibility layers still unreleased or in development ([XWine1](https://gamesradar.com/platforms/xbox-one/after-11-years-xbox-one-emulators-are-finally-coming-to-pc-but-theyre-not-actually-using-emulation-at-all), [list of Xbox One projects](https://emulation.gametechwiki.com/index.php/Xbox_One)); for older consoles there are static recompilation projects ([Xbox 360](https://hackaday.com/tag/static-recompilation), [original Xbox](https://korben.info/en/xboxrecomp-turn-xbox-game-into-windows-exe.html)). I found no public project that runs a Series X title this way, and none that treats one as a PC port: PC memory kinds chosen from the game's own declarations, hardware ray tracing in place of the console's builder, assets sent to the card once at arrival. That combination is ours.

## 3. Facts about the game and this card (measured or read from the exe; do not re-derive)
- 587 imports in 67 DLLs; about 510 are ordinary Windows functions. Console-only: memory 12, graphics 3 plus about 230 called methods over 14 interface tables (device about 54, command list about 68, queue about 19), DirectStorage 1 plus its objects, texture layout 2, input 1 plus objects, audio 19, system services (one DLL, 11 areas, 4 lifecycle notices), the ray-tracing builder DLL 7. Its own DLLs for video, upscaling and HTTP ship with it.
- The exe maps at 0x140000000, has two thread-local callbacks and one export (an allocation hook table). It makes its own Win32 window, then the device, one direct queue, and its lists. One function creates every engine thread and pins threads to core numbers. Seven functions touch the direct queue. Presents go through a 96-entry ring.
- Memory is asked for by class at boot; the engine checks results only for null and keeps whatever address it is given. Classes: processor-only; a write-only pool (2.3 GB, committed once, never remapped); three coherent pools (1.7 GB: the card writes, the processor reads after a fence); a 185 MB graphics heap in five parts (descriptor tables and constants; shader-written parts); a 3.4 GB write-only placeholder area whose resources are made over pages; a streaming pool of 6,236 MB of physical pages.
- The streaming pool is seen through two 24 GiB windows: a processor window and a GPU window. The resource loader maps a resource's first chunks into the processor window only (system pages) and the rest into both (graphics pages). 98.7-99.9 % of graphics-page bytes never change after arrival; under 1 MB a frame is written later by plain stores. The loader enforces a byte budget held in one word.
- Shaders: 25,746 programs, each a container of console GPU machine code plus its resource layout. Root signatures are standard Direct3D 12 descriptions the game builds itself. 116 programs reach memory by raw address, all ray tracing: 52 belong to the builder DLL, 64 are the game's walks (360 walk sites, 327 with an alpha test inside).
- Ray tracing per frame: 5 batched build calls with 63 descriptions (58 refits, 5 top-level builds), in standard Direct3D 12 description layout. The builder refuses destination addresses above 40 bits.
- The game creates five one-argument indirect signatures at start and no others. It draws 6,000-13,000 times a frame in the opening. Its processor writes under 75 MB of graphics data a frame.
- It presents a 3840x2160 surface. About 22,000 constant buffers a frame do not start on a 16-byte line.
- This card: processor-writable card memory (GPU upload heaps over resizable BAR) works up to about 2.1 GB per allocation; above about 2.2 GB one allocation silently lives in PC memory. Writes 22 GB/s, processor reads 25-45 MB/s, card copies of 256 MB under 1 ms. Windows maps it above 2^40 unless the free address space outside a window is reserved first; with that, two heaps map end to end below 2^37 (probed). The driver allows 1,000,000 descriptors in a heap and no more.
- PC memory opened in place for the card to read is slow where it is bound hot (measured as a 240 ms card wait with 425 hot buffers in place). A per-submission copy of the graphics heap's handed-out chunks to the card cost 27 ms for 30.5 MB and was correct.
- **One word is both the streaming pool's size and the loader's limit**, written once at start: 6,236 MiB on the Series X profile. The pool is allocated at exactly that size and holds system pages and graphics pages together. Eight smaller budgets sit beside it.
- **The game picks its console profile by one registry read** (the machine's OEM value) cached and tested at 71 sites; one answer selects the smaller console's profile (3,977 MiB and more). The Series X profile is the only one this project uses.
- The frame rate is a setting word (30 here); the simulation step follows it; the engine has its own 60 path and 60 and 120 Hz interval rows. One function picks the display interval and calls the device's set-interval and frame-wait methods (about 2 frame-waits a present).
- Pipelines are created while playing: about 39 a present over a run, all from one call site. One game function polls a fence's completed value 1,524 times a present. Grouped barriers: 169 a present from one list method.
- The game's presented surface was 8-bit sRGB in every present measured; no HDR output was seen. The upscaler DLL it ships is the console's machine-learning build; the game creates no frame-generation context; no ray-tracing setting names exist in the exe's strings.
- One BCPack stream is serial from its first byte to its last (about 12 MB/s a worker measured; a load carries about 7.8 GB). Stored ray-tracing structures have packs of their own (8.3 GB the largest). The rehydrate call carries standard build descriptions.
- Old-layer cost that the design removes, for scale: 433 ms a frame, of which about 300 ms was the card (220-270 ms the console-style ray walk) and the rest copying, waiting and standing still. With ray tracing off: 228 ms.

## 4. The app
One Rust workspace, new, at `C:\Claude\Victory 30FPS Playable\native\` (its own git repository, empty history). Crates:

| Crate | What it is |
|---|---|
| `host` | the program: maps the exe, binds imports, applies patches, runs the entry point; the log; the stop-and-count facility |
| `sys` | answers for the console-only system functions: system services, lifecycle, input, audio, the processor and affinity answers |
| `mem` | the 12 memory functions and the four kinds (section 5) |
| `gfx` | the graphics objects: device, lists, queues, fences, heaps, descriptors, pipelines, present |
| `shader` | the converter and its disk cache |
| `rt` | the builder's 7 functions answered with hardware ray tracing |
| `stream` | DirectStorage's objects, the streaming pool's two windows, arrival to the card, texture layout |

**How the game starts:** `host` maps the exe's sections at its preferred address, applies relocations, registers its exception tables and thread-local storage, and binds each import: a Windows function goes straight to the real Windows DLL with nothing in between; a console-only function goes to ours; the game's own video, upscaler and HTTP DLLs are loaded as they are; the builder DLL is not loaded (ours answers its names). The one registry read by which the game picks its console profile is answered by `host` as the Series X, never passed to the real registry. Then the hash-checked patches, then the entry point on a thread of ours. From there the game is an ordinary set of threads in an ordinary process.

## 5. Memory: four kinds, nothing else
| Kind | What a PC game does | The game's memory that gets it |
|---|---|---|
| 1. Static asset data | sent to the card once at arrival, never re-copied | graphics pages of the streaming pool: textures and geometry |
| 2. Per-frame data the processor writes | upload memory or processor-writable card memory; never read back | the write-only pool; resources in the 3.4 GB placeholder area; the graphics heap's constants; the under-1-MB residue in the streaming pool |
| 3. Results the card makes for the processor | read-back memory behind a fence | the three coherent pools |
| 4. Processor-only data | PC memory | everything declared processor-only; system pages; descriptor tables |

How each is answered (all at the game's own call, chosen from the class it declares):
- **Write-only pool:** two GPU upload heaps mapped end to end inside the window [4 GiB, 2^37). The pointer the game gets is card memory. No copy exists.
- **Placeholder area resources:** each resource, at its making, is given its home from its own creation flags: one the processor writes goes in processor-writable card memory (more GPU upload heaps, each under 2 GB); a render target, depth target or shader-written resource goes in an ordinary card heap. **(theory: that pages do not move under a live resource; gate 5 counts maps into these ranges, expected 0.)**
- **Coherent pools:** PC memory opened as a Direct3D 12 heap. The card writes the game's bytes; the processor reads them after the game's own fence. End-of-pipe value writes are `WriteBufferImmediate` into this memory.
- **Graphics heap (185 MB):** it stays in PC memory, because the game's processor writes descriptor tables and constants there and we read the tables. At each submission the chunks the game handed out since the last one are copied once into a ring in processor-writable card memory, and constants are read from the ring. The shader-written parts live on the card. This is the same per-frame constant ring every PC engine has.
- **Streaming pool:** the 6,236 MB of pages are one section in PC memory. The processor window is real views of that section, mapped page by page exactly when the game maps them, so the game's own reads and writes are native. For the GPU window: graphics pages arrive as raw pages with no header (a resource's system part and graphics part are separate streams on disk), into the game's own pages in PC memory. What those bytes are is known only when the game describes them: a texture view made at that address (format, levels, layout) or a buffer bound at that address. So the bytes go to the card **once, at the later of arrival and description**: a described texture is converted from console layout to PC layout into a tiled card texture, level by level as levels arrive; a bound buffer range is sent to a card buffer at its first bind after arrival. Each page carries a "sent" mark that only a new arrival event clears, so nothing is re-sent and nothing is watched, and a texture is never on the card twice. Unmapping frees the card copy. The residue (plain stores after arrival) is found by a census and each writer is patched to write upload memory.
- **Card budget:** the card's real budget is about 9.3 GB, not 10. The write-only pool takes 2.3 GB, ray-tracing structures 0.4 GB, and the placeholder area up to 3.4 GB (render targets are among its resources), so between 3.2 GB and about 5 GB is left for streamed graphics pages. The streaming pool itself is PC memory, so it is made at the game's own full size (6,236 MiB: the game's store is left as it is). What is limited is the loader's word beneath it: `stream` counts system pages and graphics pages apart at the map calls, and `mem` keeps the word at (system pages held + the graphics bytes the card can really hold), re-reading the system's card budget when it changes. The word is only ever lowered or restored, never raised above the size the pool was made with. The pool, render targets and ray-tracing structures get high residency priority so that under pressure streamed textures give way first. **(theory: gate 4 proves no load is refused wrongly and nothing is silently moved to PC memory; the word and the budget are logged side by side each minute. If texture detail falls short of the console at this budget, that is a real limit of a 10 GB card and is reported as such.)**
- **Raw addresses in shaders:** only the ray-tracing programs use them, and section 8 removes them. No table of second addresses exists for anything else.

Never present: a second copy kept in step, write watching, refresh or compare, copy-back, the processor reading card memory.

## 6. Graphics
- The game calls methods on objects we give it. **Each method is the same Direct3D 12 call, made at once**, on the thread that called (or a worker bound to that list). One real direct queue, real compute queues as the lists ask, real `ID3D12Fence`s. Nothing is recorded for later, replayed, settled or landed. **(theory: that translating at the call is cheap enough on the game's threads; gate 5 measures it, and a worker per list is the fallback inside the same design.)**
- **Two things that are not the same call, counted from the game:** (a) views the game makes at a GPU address with no resource (two device methods, about 3,700 a present): each becomes a view over the buffer or texture that is that address's home, at the offset; (b) about 22,000 constant buffers a frame that do not meet Direct3D 12's constant-buffer alignment: these are bound as plain buffer views over the home's buffer, and the converted shaders read their constants as buffer loads.
- **Descriptors:** the game copies descriptor records with inlined code at six known sites and binds tables by address. Those sites are patched to call our copy; a table address becomes a place in one Direct3D 12 descriptor heap. **A game slot is not a heap offset:** the game's view heap has 1,245,184 slots and uses indices past the driver's 1,000,000 limit (767,047 live at once, the highest index 1,245,182). So there is one remap, game slot to host slot, kept by `gfx`; live views fit under the limit. Shaders that pick a view by index read the host slot from a small remap buffer (one load, emitted by the converter). Host slots are reclaimed at the fence of the submission that used them.
- **Pipelines:** created at the game's call from the shader cache (section 7). The game's bulk pre-built pipeline call at start is served from the same cache.
- **Indirect work:** the five signatures the game makes, each a Direct3D 12 command signature.
- **Waits on memory values:** the game writes values at the end of the pipe and elsewhere waits for a memory word to reach one (about 17 such waits and 136 marker writes a frame). A Direct3D 12 queue cannot wait on a memory word, so every end-of-pipe value write also signals a real fence, and every wait on that word becomes a wait on that fence. The marker words must live where the card can write them (read-back memory); gate 1 counts marker addresses by memory kind to prove it.
- **Present:** a flip-model swap chain on the game's own window at the game's 3840x2160 surface size, scaled to the window by the system. The game presents its own surface with a rectangle that is not the whole surface, and its present call has room for two plane sets (one plane seen in every present measured so far). So a present is always one pass that copies the given rectangle of the given plane, or composes two, into the swap chain's buffer, then the flip. That pass moves about 66 MB on the card (about 0.1 ms). Gate 1 logs the planes and the rectangle's values. Pacing is the swap chain's frame-latency wait. Frame timing is otherwise the game's own.
- **Threads:** the game's own, created by the real Windows calls. Two answers only: the processor is reported as 16 single-thread cores, and a core number becomes one logical processor per physical core, so two pinned engine threads never share a core.

## 7. Shaders
- The 25,746 programs are console GPU machine code. The converter lifts each program to HLSL and compiles it with Microsoft's own compiler (DXC) into a PC shader, **once, ahead of time**, on all processor threads, into a disk cache keyed by the program's hash. Nothing is converted during a frame. **(theory, and the largest piece of the plan: the lifter must cover every instruction the 25,746 programs use. Gate 0 counts instructions used across all programs; the lifter is done when 0 programs are refused and the validator passes all.)**
- **Three conditions the lifter must meet** (from the shader lane, who has read these programs): (a) **wide waves:** some programs are written for 64-lane waves and this card runs 32. In compute shaders they are made exact as two halves joined through shared memory. In other stages they run as 32-lane waves, each answering its own masks, which is exact for uniformity tests and quad operations; any program that uses a mask as data is named, not guessed. Gate 0 counts wide-wave programs by stage and by cross-lane operation. (b) **control flow:** the console's mask-driven control flow is rebuilt into real loops and ifs; the generic state-machine fallback is allowed only in programs with no wave operations, and is counted. (c) **floating point:** compile in strict mode with the console's denormal behaviour, so multiplies and NaNs behave as on the console.
- Root signatures: the game's own descriptions, serialized by the PC's own function.
- The 64 ray walks are not lifted as walks: the converter recognises each walk and emits a hardware ray query in its place (section 8). The console's node-test instruction has no HLSL form; a walk site that is not recognised (11 of 360 today) gets a plain software box and triangle test over a buffer, and is counted.
- Check: for a sample of programs, the converted shader's output is compared on the software renderer against the measuring-stick build's output for the same inputs.

## 8. Ray tracing
- Our `rt` answers the builder's 7 names. Each batched description becomes one hardware build or refit on the card (`PERFORM_UPDATE` for refits), keyed by the game's destination address; nothing is written at that address. Prebuild sizes are the PC driver's own (the console's builder is not loaded, so nothing computes the console's sizes; nothing is written at the destination, so any size the game's allocator accepts works). Structures arriving from disk (186 rehydrate calls covering 1,851 structures and 758 copies in one measured run) are rebuilt from the geometry in the descriptions the game passes beside the stored blob **(theory: that those descriptions carry the vertex and index addresses; the fallback inside this design is to rebuild from the triangles stored in the blob itself; gates 3 and 6 count the rehydrates whose geometry was found)**.
- Each of the game's walks becomes an inline `RayQuery`: the hardware commits opaque geometry; the game's own accept code (its alpha test) runs only on non-opaque candidates; fields the game reads after a hit come from the committed hit plus two small tables of ours (per instance, per geometry) built from the descriptions.
- **Opaque hits need the walk's mask.** The hardware can commit an opaque hit only where the walk's instance mask is known. Of 368 walk sites, 284 have a literal mask, 8 keep it in a register, and 76 are not yet understood, and those 76 include all five heavy tracers. So the per-site mask analysis comes first; until a site's mask is known, every candidate at that site goes through the game's accept code (correct, slower).
- **Grading without the console's structure:** each converted program is compared with the same program run with every candidate treated as non-opaque (the game's own accept code over the same hardware structure), and with small scenes on the software renderer against a processor reference. Agreement must exceed 99.9 % per program.
- Target: ray-tracing card time from 220-270 ms to 10-15 ms **(theory; gate 6 measures it; it depends on the mask analysis above covering the five heavy tracers)**.

## 9. Assets, audio, input, system
- **DirectStorage:** our objects answer the game's factory, queue and file calls with overlapped reads on worker threads, completing into the game's pages; completion is the arrival event of section 5. The game decrypts its packs itself (no key work is done by us), but it does **not** unpack streamed data: its requests ask the platform to. Two codecs are asked for: standard zlib inflate on most requests, and the console's texture codec (BCPack, in four modes for BC1, BC3, BC6H and BC7) on texture requests. `stream` therefore contains both decoders. Inflate is a published standard, written new. BCPack has no public description and the exe holds no tables for it, so by decision 1 its format is learned from the old layer's decoder (`crates\victory-formats\src\bcpack.rs` and its constants file, in `wt-int`) and a new decoder is written here: a headerless stream of 12 or 16 interleaved entropy-coded lanes with 128 fixed models, each block coded as references to one of the last 256 blocks or to a per-format dictionary, plus residuals. Ours decodes the lanes with wide instructions and separate requests on separate threads, and is proven bit for bit against the old decoder on real entries.
- **Texture layout:** the two layout functions are answered from the console's documented tiling; conversion to PC layout happens once at arrival, on worker threads.
- **Audio:** the hardware voice and decode calls are answered by software decode feeding XAudio2. Until written: counted silent stubs (the game runs without sound).
- **Input:** the PC's GameInput. **System services:** small fixed answers for user, save storage, title and app state. Network stays blocked.

## 10. Build order: seven gates, one run each
| Gate | You see | It proves | Needs |
|---|---|---|---|
| 0 | nothing; a log | the exe maps and runs to its first unwritten import; the log lists, in order, every import and method the game touches. That list is the work sheet. Also: the count of GPU instructions used across all 25,746 programs | `host` |
| 1 | the game's window, a cleared frame | device, queue, lists, fences, flip present, memory classes at boot | `mem` (boot classes), `gfx` (core) |
| 2 | the start screen, with input | pipelines from the shader cache, descriptors, textures for the menus, the clock, input, the video DLL | `shader` (the programs the menus use), `gfx`, `sys` |
| 3 | loading completes | DirectStorage at volume, the streaming pool's two windows, arrival to the card, the budget | `stream`, `mem` (pool) |
| 4 | the opening scene, ray tracing off, you roam | the whole frame path. Measured against 228 ms. Memory line shows only the four kinds. | all but `rt` |
| 5 | the same, in release | preparing and waiting near zero; frame equals card time; residue census done and its writers patched | fixes from gate 4 |
| 6 | ray tracing on | hardware walks; hit agreement; frame against 33 ms | `rt`, walks in `shader` |

A gate is passed when its proof counters are seen in the run, the run passes the standard of section 17 for that gate, and the owner has looked at the picture. Then the next begins. Work for later gates is built in parallel from day one; only the runs are ordered.

## 11. Lanes (six, each owns its crate and its section of the work sheet)
| Lane | Owns | First deliverable |
|---|---|---|
| A. host | `host`, `sys`: mapper, import binding, patches, stop-and-count, threads, system services, input, audio stubs | gate 0 |
| B. memory | `mem`: the 12 functions, the four kinds, the address window, the graphics heap ring | boot classes for gate 1 |
| C. graphics | `gfx`: every method the work sheet lists, descriptors, pipelines, present | the methods touched before the first picture |
| D. shaders | `shader`: instruction census, lifter to HLSL, DXC, cache, checks | the census, then the menu programs |
| E. streaming | `stream`: DirectStorage, the two windows, arrival, texture conversion, budget | the pool's maps answered natively |
| F. ray tracing | `rt` and the walks in `shader` | the 7 answers on the software renderer |

The orchestrator: keeps this plan, the work sheet (`scratch\port\WORKSHEET.md`, made at gate 0) and the facts file; merges; builds; launches every run; reads each run against the gate's proof; reports to the owner.

## 12. What is not known yet (each is answered by a named gate or a named place in the exe)
- Whether Windows' own loader could map the exe if our DLLs carried the console DLL names (the import names against desktop Windows). If yes, `host` shrinks.
- The slots of the queue's submit, signal and wait methods; the present ring's consumer. (Answered: pacing is the device's set-interval and frame-wait methods, called from one function; the frame-wait is answered by the swap chain's frame-latency wait.)
- Whether the processor writes the graphics heap outside the chunks it hands out; who reads its shader-written parts (census at gate 4).
- Who writes the streaming pool's residue (census at gate 5).
- (Answered: packs are decrypted by the game; streamed data is zlib or BCPack, decoded by us. See section 9 and decision 1.)
- The audio format (the arguments at the audio calls, gate 2).
- Whether the shipped upscaler and video DLLs call only methods on the work sheet (gate 2).
- Whether translating at the call on the game's threads is cheap enough (gate 5).
- **Found while building (2026-11-27, lane D):** `shaders.rpf` holds 21,522 distinct program containers, referenced by 25,471 graphics and 2,693 compute pipeline records. The "25,746 programs" of sections 3, 7 and 16 was a count per stage and per use, not of distinct containers. The converter's work list is the 21,522; "0 refused" is judged on them. Lane X holds the pack facts (ledger X-50 to X-61).
- **Found while building (2026-11-27, lane D's census of all 21,522 programs; details `scratch\port\lane-d.md`, `shader-census.md`):** (a) wide waves are the majority, not "some": 8,209 of 9,996 pixel programs and all 7,498 vertex-and-primitive programs are 64-lane; about 13,635 programs read the execution mask as data by a first, loose count. Section 7(a)'s route for graphics stages (32-lane waves answering their own masks) therefore has to be proven per program against those reads, and the count of programs it cannot carry is the lifter's main open number. (b) Vertex programs fetch their own vertices through descriptors: `gfx` binds vertex buffers as buffers the programs read, not as an input layout. (c) Eight instruction forms are in no public guide; one of them is in exactly the 64 ray-walk programs. (d) All programs decode: 0 refused, with a refusal that fires on corrupted copies. Lifted so far: 258 (constant outputs only), compiled and validated, none checked on the software renderer yet.
- **Section 7(a) holds (2026-11-27, lane D's mask classification, `shader-census.md`):** of the 64-lane graphics programs, 0 use a lane mask as data that crosses the two halves (a zero with a classifier that does fire: 179 compute programs do, which the plan already makes exact as two halves through shared memory). Left to check per program: 510 graphics programs (492 pixel, 1 vertex, 17 vertex-and-primitive) read a single lane in the upper half, in the one disassembled a whole-wave min/max reduction; the lifter must show the value only bounds work and changes no lane's result.
- **GATE 0 PASSED (2026-11-27).** Lane X verified every exe fact on its path (ledger X-1, X-6, X-20 to X-26, X-74, X-91, X-92, X-170, X-190, X-191, X-203, X-330, X-331) and run `gate0c` matches the exe call for call: all seven boot regions have the exe's class, size and order. Gate 0 has no picture for the owner to look at.
- **Gate 0 (2026-11-27):** the run meets its proof on the real card (log `logs\native\gate0c.log`): the exe maps at its base, 587 imports bind (24 console-only unwritten), the entry runs through the profile reads, device creation and the seven boot memory regions, and stops by name at the first unwritten function, `xgameruntime.dll!InitializeApiImplEx2`. Work sheet: `scratch\port\WORKSHEET.md`. Counts as passed once lane X has verified the ledger facts on its path. Measured there: the driver takes 23 s to create the first processor-writable card heap (the second 30 ms). Lane F resolved all 397 walk sites (section 8 said 368 with 76 unknown): 333 literal masks, 36 compares, 10 shifts, 1 sign test, 17 computed in a register; 301 walks stop at the first accepted hit, 96 want the closest (inferred, to be verified).
- **Corrections from lane X's audit (2026-11-27, ledger ids in `scratch\port\exe\LEDGER.md`):** the three coherent pools are 1,172 + 563 + 596 = 2,331 MiB on the Series X profile, not 1.7 GB (PC memory, so no card cost); the write-only pool is 2,199 MiB as stated. The system services are 19 interface pairs, not "11 areas". The exe reads its thread-local block at slot 0 at 18,742 places without its index word, so `host` gives the exe slot 0 on every thread. The console profile is read twice at boot. This PC's own Gaming Services library offers every interface the exe asks for; `sys` answers them itself all the same (section 9: small fixed answers, no sign-in, network blocked).
- **Card probes of lane B (2026-11-27, RTX 3080):** the write-only pool lands as two processor-writable card heaps end to end below 2^37 (reads 12 MB/s). The first heap created while the address space is fenced takes 16-23 s once (zeroing; `CREATE_NOT_ZEROED` brought it to 71 ms in a probe whose creation then failed, cause open). Heaps of 16 MiB or less are cut from memory the driver already holds and never land at a chosen address; 64 MiB and up do. So section 5's "each resource in the placeholder area gets its own processor-writable home" cannot hold for small resources: the area is homed in large pieces (a whole piece moves onto one card heap at the game's address when its first processor-written resource appears; resources are sub-ranges of it).
- **Card runs after gate 0 (2026-11-27):** on the real card the game passes the system services, makes its five queues and its lists, sets a 33,333 us frame interval, lays out the 185 MiB graphics heap, and stops at the first resource it makes over three of that heap's parts at once (`logs\native\gate1e.log`).
- **Ray tracing, heavy tracers (2026-11-27, lanes F and X):** the heavy tracers are five walk programs (28 walk sites between them); all are per-lane walks with known masks, and all but one site want the closest hit. So section 16A's first-hit shadow rays do not apply to them: their gain must come from the hardware walk itself. Section 8's worry (the 76 unknown masks include the five heavy tracers) is gone: every one of their masks is known, so the hardware can commit their opaque hits. First-hit still applies to the roughly 300 first-hit sites elsewhere.
- **The audio format is answered (2026-11-27, lane E; section 12's unknown):** `audio.rpf` is 103 nested packs; the 97 read so far hold 4,549 entries (9.4 GB), all Opus at 48 kHz in 20 ms packets with a 16-bit length before each, mono and stereo; six large packs (about 18 GB, likely streamed music and speech) use a header variant not read yet. The console's audio unit is an Opus decode unit. Opus is a published standard and Windows ships a decoder, so section 9's "software decode feeding XAudio2" needs no console codec and no old code. Who mixes, and the per-voice volume and pan, are with lane X.
- **First present on the real card (2026-11-27, run `gate1y`):** swap chain 3840x2160, one frame presented through the frame gate (the card's wait on a memory value, answered on a per-queue worker in submission order), enhanced barriers, real timestamps. The game's GPU timestamps feed only its debug overlay and profiler. The game's fence polling reads a memory cell a watcher thread keeps current.
- **The graphics heap is one resource (2026-11-27, lane X's X-416, lanes B and C):** the game reads its whole 174 MiB buffer (tables and constants, write-combined, cached parts) through one raw view at offsets from its start, with its per-frame arena laid out in that offset space. So section 5's ring with addresses of its own cannot be used: `mem` gives the heap a section in address order so one buffer covers it in place; the fast form for gate 5 is the same buffer on the card at the same offsets, either as one processor-writable card heap at the game's address (probe: it lands below 4 GiB) or fed per submission, chosen by the count of processor reads per frame in each part.
- **CORRECTION to the entry below (2026-11-27, lane X's X-536, evidence `scratch\port\exe\answers\F-06.md`):** there are no undocumented shared-memory instructions. Lane D's decoder read that instruction family's opcode one bit too low (a census of 63,670 such instructions in all 21,522 programs shows it). Read correctly, the walk programs' "undocumented" operations are the guide's ordinary write, two-slot write, exchange and read operations, which is also what lane F had inferred from their use. The question put to the owner about using the old translator as a witness is withdrawn.
- **Three undocumented shared-memory instructions in the walk programs (2026-11-27, lane F; evidence test `shader::walks::lds`, notes `scratch\port\lane-f-lds-opcodes.md`):** the guides call two of them semaphores of another memory and omit the third; all 2,639 uses contradict that. Inferred by testing every candidate meaning against every use in all 64 programs: one is a store (the walk's stack push, 1,279 uses), one a store to two slots (963), one a pop that returns the slot and leaves a marker (397, one per walk loop). Rival meanings that survive differ only where a slot would be re-read before being re-pushed, which no program does on any path read so far. No second witness exists (the builder DLL has none of these instructions). With the stack set-up taken into the replaced region, 16 uses in 8 programs remain outside every region and stay refused by name; none of the five heavy tracers is among them. Status: inferred; its final proof is hit agreement at gate 6. The owner has been asked whether to allow the old translator as a witness for these three.
- **The 7,498 vertex-and-primitive programs are the game's own mesh shaders (2026-11-27, lane B's census, lane X's X-499 to X-501):** every one joins to a mesh-shader container and the game marks mesh pipelines itself at creation. So their PC form is a mesh shader, which is what the game authored and this card has. By what they do with primitives: 4,511 emit every primitive, 1,537 cull in place (a null mark in the primitive word, inferred), 1,450 cull and compact (counts from votes across the group), 0 amplify. The guide does not give the primitive word's layout or the stage's launch registers: both are inferred and marked.
- **Found while building (2026-11-27, card probes of lane F):** asking a build for the same postbuild type twice is refused by the debug layer and yields 0 on the RTX 3080 (the software renderer ignores it); with one request per type, a postbuild write into a processor-visible custom heap (write-back, L0: the form of the coherent pools, kind 3) arrives on the card (value read: 896). So section 5's coherent-pool home is supported by a card write on this card.

## 13. Start here (a new session, any account)
1. Read this page. Read `scratch\review\re-tools-setup.md`. Check the tools answer (`curl.exe -s http://127.0.0.1:8089/check_connection`; if not, start them as that file says).
2. Read the think-tank pages for depth, as facts about the game only: `scratch\port\native-orchestrator.md`, `native-launcher.md`, `native-memory.md`, `native-rt-pool.md`, `native-translator.md`, and `native-logging.md`, `native-tiles.md` if present; `PROBES.md` and `PAIR-ONE-HOME.md` for the card and the pool.
3. Create the workspace and the six lanes of section 11, each with this page and its section. Lane A builds gate 0 first; the others build toward their first deliverable at once.
4. Run gate 0. Write the work sheet from its log. Assign it. Then gate by gate.
5. Keep one handoff note current in the memory folder (`handoff-latest.md`) so the next session resumes from it.

## 14. Agreement of the lanes (each read the plan; corrections are folded into the sections above)
- **Process, threads, submission, present (launcher lane): agrees on threads and the loader; two corrections folded into section 6:** waits on memory values need a real fence signalled with every end-of-pipe write; a present is a compose pass of the game's two plane sets, then the flip.
- **Ray tracing and the streaming pool (pool lane): agrees; two fixes folded into section 8:** prebuild sizes come from the PC driver; rebuilding stored structures from the game's descriptions is marked theory with its fallback and its count.
- **Memory (memory lane): agrees with section 5, including both choices made against its own page; two fixes folded in:** the card budget is computed after boot from the system's figure (render targets are inside the placeholder area; the real budget is about 9.3 GB); placeholder resources are homed from their creation flags (processor-written in processor-writable card memory, targets and shader-written in ordinary card heaps).
- **Shaders (translator lane): agrees that HLSL plus DXC can carry the 25,746 programs, with three conditions folded into section 7** (wide waves, structured control flow, strict floating point) **and one correction to section 8:** grading cannot use the console's structure, which is never built; and the 76 walk sites with unknown masks, which include the five heavy tracers, must be analysed before the hardware can commit their opaque hits.
- **Graphics interfaces (logging lane): agrees with the rest of section 6; three corrections folded in:** a game slot is remapped to a host slot (the game's heap is larger than the driver's limit); views made at an address and unaligned constant buffers become buffer views over the home; a present is always one copy or compose pass, then the flip (one plane measured so far, rectangle not the whole surface).
- **Asset files (tiles lane): two corrections folded into sections 5 and 9, and one open decision:** graphics pages arrive unlabelled, so the card copy is made at the later of arrival and description; the game asks the platform to decode zlib and BCPack, so `stream` must decode both; BCPack has no public description.

## 15. Decisions the owner has made
**Decision 1 (2026-11-27): console file-format decoders are studied in the old code and rebuilt new.** The owner: "take the decoder and break it down and then rebuild it to fit our needs ... We're using it to study it and how it works because it was working ... And then we're building a new one from scratch for the purpose of a PC." Applied in rule 1(b) and section 9. No decision is open. The plan is final.

**Decision 2 (2026-11-27, evening): the old layer's sound code may be read as a reference, and sound is built new.** The owner: "only reference the old code ... see why sound was working before and had no issues. Because our main issues were mainly frame timing, GPU processing, and CPU processing ... create a new structure and basically reference that code to build something new that fits our PC port goal." So for sound only, rule 1 is widened from file formats to behaviour: the old layer's sound path may be studied to learn what the game expects of the console's audio units and how sound reached the speakers (which commands, which buffers, which results, the second codec's decode), and a new implementation is written from scratch in `sys\audio\` for the PC, with any fixed codec tables carried over as data outside the repository. The files this covers, in `wt-int`: `crates\victory-hle\src\modules\apu.rs`, `audio.rs`, `dsp.rs`, and `crates\victory-formats\src\xma.rs` with `xma\tables.rs`. Nothing is copied, nothing else in the old code is opened, and no other piece of the port gains this exception.

**Decision 3 (2026-11-27, late evening): the old forks may be read to get around the five blockers; nothing of them is re-implemented.** The owner: "if these are our 5 blockers, these should be the biggest priority for all the lanes to focus on ... I'm giving you permission to reference the old code from the forks and everything else, which I explicitly told you not to check and see how this is being solved. We are a native app, so this is just to help you figure out maybe how to get around these problems, not for you to take these ideas and re-implement them." So rule 1 is widened for the blockers in `scratch\port\BLOCKERS.md`: `wt-int`, `wt-native-rt` and `wt-bb-translator` may be read to learn which fact a problem's solution rested on. Nothing is copied (code, structure, names, design); a fact taken from them is checked by lane X against the exe before code rests on it; no addresses, offsets or tables from them enter git; nothing is downloaded (the orchestrator's reading of "everything else": what is on disk).

**Decision 4 (2026-11-27, late evening): the standing rule. A ground-up PC port.** The owner: "You are a game studio, game lead, tasked with porting this game to PC. Your lanes are game studios, senior devs, tasked with porting this game to PC. I should not see any old Xbox code, thought process, and thinking coming over. This is a ground-up PC port. And I've made this clear multiple times. Make this a standing rule." And: "why are we going with the slow memory? ... The whole reason we're building everything from the ground up is so we don't have to rely on the slow memory." And: "you're using a human yardstick again. Don't do that." Applied: every piece takes the form a PC game ships (what the card reads lives in card memory; Direct3D 12 objects made once and cached; the PC's services); the fast PC form is the default and a slower stand-in is only a named fallback switch; work is not sized by human effort; everything built so far is audited against this rule (`scratch\port\audit\`). First applied to the graphics heap: its card-memory home is now the default (`VICTORY_MEM_GRAPHICS_HEAP_ON_CARD=0` is the fallback).

**Decision 5 (2026-11-27, late evening): the port is made at the level a porting studio works at, and the source-code point is closed.** The owner: "You need to check and see so far what we have as a whole program ... is what a PC porting studio would do to bring a game like this from Xbox to PC ... I should never hear again that you don't have the source code and that's stopping you from doing any of this. You're porting this game to PC. Period." Applied: the exe is the whole program and every function in it can be read, patched or replaced by a native function of ours at a named, hash-checked site; where the game's code assumes the console, that code is changed, and machinery of ours that preserves a console assumption needs a written reason. The orchestrator's own whole-program audit is `scratch\port\AUDIT-PORT.md`; its sections 2 and 5 replace the conflicting parts of sections 5 and 6 above (the graphics heap in PC memory with a per-submission copy; constant buffers as per-frame buffer views with remainder tables; waits as a worker's spin; cached-pipeline calls answered failed; the word "host slot").

**Decision 6 (2026-11-27, about 19:50): how shipped PC games on the same engine handle a problem is a reference.** The owner: "I would just take a look at RDR2 or GTA 5 and how they handle some of the situations you're coming across. Because ... the game engine's a game engine. It's not specifically console based." Applied: public technical information on the engine's Windows builds (pipeline caches, memory budgets, streaming, presentation, ray tracing, saves) is gathered in `scratch\port\pc-rage-reference.md` and consulted when a piece is designed; this joins the standing question "how does a shipped PC game do it". Public sources only; nothing is downloaded or copied; neither game is installed on this PC (checked), so nothing is observed from them directly unless the owner installs one and says so.

**Decision 6, widened (the owner, 2026-11-27 night).** "Let's unpack it... Use references. You're allowed to do whatever you need." The PC game's shader archive is unpacked with that game's own decompressor library loaded into our own script (`scratch\port\rdr2\unpack.py`): 11,464 PC programs disassembled, with the tables around them. Still binding: the game itself is not run by us, nothing is injected into it, nothing of it enters `native`, and a PC twin never replaces our reference check. Findings: `scratch\port\rdr2\TWINS.md`.

**Decision 7 (the owner, 2026-11-27 night): the upscaler pass.** The console's final picture is made by FSR 4.1.1 (29 programs in console code inside the upscaler library, outside the scene set). On PC that one pass is DLSS by default, with the console's FSR 4 as the backup: "it's an improvement, so the goal for this one pass can be improved upon." This is the one named exception to "exactly what a Series X player sees"; no other pass changes. The swap sits at the game's four upscaler calls behind a switch. SDKs stay outside the repository (`C:\Claude\tools\dlss`, `C:\Claude\tools\fidelityfx`). Notes: `scratch\port\UPSCALER.md`.

**Decision 8 (the owner, 2026-11-27 night): the console development kit.** The owner obtained the kit through their own developer account and directed that it be used in full, its libraries read in the analysis tool included: "this is debugging... we're just trying to get a dictionary on file, which gives us 100% confidence as to our conversions being good and allow us to make them faster." The target is every shader the game has (about 26,500), not only the scene set, because the game must run dynamically. The kit stays under `C:\Claude\tools\gdkx`, nothing of it or its decompiled text enters git, and our code is written new. Notes: `scratch\port\GDK-KIT.md`.

## 16. Making it better than the console: the ideas, after two rounds with every lane
Round 1: each lane checked the orchestrator's ideas in its area against the game and added its own. Round 2: every lane reviewed everyone else's from its own area. Sources: `scratch\port\IDEAS.md`, `ideas-*.md`, `review-*.md`. What survived is below, in the order it is built. **The rankings in the lanes' reviews leaned on the old layer's timings (the 220-270 ms ray walk above all). Those timings do not predict the new app:** the old ray walk was slow because the console's node-test instruction was being imitated in software, and the old card times included the old layer's own copying. So nothing here is built as an optimisation on the strength of an old number. Gate 4 and gate 6 give the new app's own frame split, and this section is re-ranked from those measurements before anything in B or C is started. None of it changes sections 0-15 except where a section already says so.

**A. Part of the build itself (they reach the goal faster or make it safer)**
| Idea | What it is | When | Conditions the lanes set |
|---|---|---|---|
| Real debuggers | PIX and RenderDoc capture frames, since the app issues plain Direct3D 12 calls in the game's order | gate 1 | label each draw with its pipeline and root signature (the game seems to have no markers); the converter emits debug info that marks each lifted block with its console code offset; if captures fail on the read-back pools, a capture-only switch puts them in an ordinary heap |
| Validation | Direct3D 12's debug layer in diag builds; GPU-based validation only in menus and short scenes | gates 1-3 | off for any timing or pacing measurement |
| Enhanced barriers | the game's grouped barriers answered with Direct3D 12 enhanced barriers | gate 1 | (theory: that the groups map one to one; older states are the fallback). Also gives ray-tracing builds their ordering |
| Real memory figures | the game's five memory questions answered with this PC's figures, each caller's decision logged | gate 1 | log only at first; the console profile itself is answered separately as Series X |
| Pipeline library, filled ahead | every pipeline description the game asks for is recorded through gates 2-4, then all are built ahead of time into a library on disk | gates 2-4 | key: the program containers' hashes plus the description, including anything we change in it. Nothing is converted or compiled in a frame |
| Fence poll from memory | the game's 1,524 fence polls a present are answered from a value our fence thread keeps current | gate 4 | rests on every end-of-pipe write signalling a real fence (section 6) |
| Live card budget | the loader's word follows the card's real free memory (section 5) | gate 4 | only lowered or restored; system and graphics pages counted apart |
| Lower input lag | frame-latency depth 1 at the game's own frame-wait, input sampled just before the frame | gate 4 | measured as input-to-present time, with validation off |
| First-hit shadow rays | a ray walk whose result is only hit or miss ends at the first accepted hit | gate 6 | only where the console walk itself stops at its first accepted hit and reads neither the distance nor the after-hit fields; graded on the walk's output. **Every lane ranked this first or second: it attacks the largest cost between here and 33 ms** |
| Ray-tracing build choices | refitted structures built once for updating and fast tracing; the five rebuilt each frame tried both ways; everything never refitted is compacted | gate 6 | compaction's saved card memory reaches textures through the live budget |

**B. After the world runs in release (gate 5), each measured before it is kept**
- **One asset store, three kinds of entry,** keyed by (pack hash, offset, length), which every request already carries: decoded texture and data streams on disk, bounded in size; the same in PC memory for recent requests, sized from what is free at the time; hardware-built ray-tracing structures, valid while the driver is unchanged. Loading shortens with every play and turning back costs no read and no decode.
- **Threads by role, and more cores.** The engine's pinned threads go on one 8-core half of the processor by role; its unpinned job workers keep the whole processor, so reporting more cores can reach them. Texture decode uses every core during loading screens and its own half while playing. Measured away from loading.
- **Large pages** for the game's whole processor-side commits only (never the streaming pool, which maps in 64 KiB pages). Needs a system right that is the owner's to grant.
- **Patched wrappers** behind the hottest graphics methods, only if translating at the call shows in gate 5's measurement.
- **Stage linking at conversion** (unused vertex outputs dropped), only as variants built ahead of time, and only if a count shows enough to gain.
- **Sharper texture filtering:** anisotropy raised on samplers that already ask for it, in both places they live (the game's 54 heap samplers and the 106 static samplers in its root signatures), through one rewrite point. A setting, off by default.

**C. After ray tracing is on hardware (gate 6)**
- **60 fps through the game's own rate setting.** Preferred over any generated frames. It needs: ray-tracing card time measured (builds and refits double at 60), the graphics heap ring's cost per submission measured in release, and a variable-refresh or 120 Hz output, or frames just over 16.7 ms fall back to 30 shown.
- **A PC upscaler behind the game's four upscaler calls:** one shim that translates the game's request, with DLSS as the first answer on this card and FSR 3.1 as the fallback. Opt-in; it takes card memory from the same share as textures, so the budget is logged with it on.
- **Generated frames** only as a last resort if the card cannot reach 16.7 ms: they add a frame of lag and take over the swap chain, against the lower-lag and real-60 items above.

**D. Dropped, with the reason**
| Idea | Why |
|---|---|
| More PC memory keeps data loaded longer | the game's pool is a fixed size and one word limits system and graphics pages together; the asset store in B is the real use of 64 GB |
| Decoding the texture codec on the card | one stream is serial; the parallelism is across requests, which the processor already has |
| Loading the PC upscaler library in place of the shipped one | the shipped one is the console's machine-learning build and this card does not run its PC counterpart; the shim in C replaces it |
| The game's second memory profile | it is the smaller console's whole profile, read at 71 places, not a budget table; this project is Series X only |
| Higher ray-tracing settings than the console | no setting was found; ray counts are constants inside the walk programs. Reopened only if gate 6 finds a knob |
| HDR | the game's output was 8-bit sRGB in every present measured; re-encoding that is not HDR |
| Ultrawide | the source of the game's projection is not found |

## 17. The performance standard, and how a run is judged
No number from the old layer is a standard. The standard is **what a Series X player sees**, and the app measures itself against it with instruments built into `host` from gate 1.

**17.1 The standard**
| What | Pass | Why this number |
|---|---|---|
| Frame time | median 33.3 ms or less | the game's own rate setting is 30 |
| Smoothness | 99 of 100 frames at 40 ms or less; no frame over 50 ms outside loading | a locked 30 with no visible hitch |
| Pacing | the time between frames shown is 33.3 ms, within 2 ms, in 95 of 100 presents | steady delivery matters as much as the average |
| Completeness | 0 draws left out, 0 unwritten functions or methods hit, 0 null views, in the frame | everything the console draws is drawn |
| Picture | no worse against the owner's Series X reference stills than the measuring-stick build, per scene; then the owner's eye | the goal is the console's picture |
| Card memory | under the system's budget; 0 MB silently moved to PC memory | the cause of unexplained stalls |
| Our own cost | time inside our platform layer on the frame's critical thread: 3 ms or less a frame | the layer must be thin; the game and the card should be the only real costs |
| Input lag | measured and reported from gate 4 (press to shown frame); no pass line until the console's figure is known | reported, not yet judged |
| Loading | time from launch to the world, reported each run | must not grow between runs without a reason |
| Headroom | reported: 1 minus (the longer of game processor time and card time, over 33.3 ms) | the "room above" in the goal |

**17.2 What the app measures, every frame, from real sources**
- **What the player sees:** the interval between presents, from the swap chain's own frame statistics.
- **Card time:** Direct3D 12 timestamp queries around each submission on each queue: how long the card really worked, not how long anyone waited for it. Ray-tracing submissions are totalled apart.
- **Game processor time:** the busy time of the game's frame threads between two presents, and the wall time of its frame loop.
- **Our layer's time:** time spent inside our own functions, by crate (`gfx`, `mem`, `stream`, `rt`), on the critical thread and in all threads.
- **Who is waiting on whom:** each frame is labelled *card-bound* (the game finished first and waited), *processor-bound* (the card went idle), or *ours* (a wait we created: this must never be the label).
- **Counts:** draws, dispatches, what was left out and why, stops and stubs hit, growth events, card and PC memory in use beside the budget.
- One line a second to the log, and at exit a scorecard file (`logs\<run>.score.json` and `.md`) holding medians, the 99th percentile, the worst frame, the labels' shares and every count. The overlay window reads the same line.

**17.3 The scenes (the same ones every time, so runs can be compared)**
| Scene | What it is | Used for |
|---|---|---|
| Start screen | the menu, idle, 60 seconds | pacing and our layer's cost with almost no card work |
| Standing view | the owner's Chapter 1 save, camera untouched (the bedroom), 60 steady seconds | the headline numbers; recognised by its draw count so views are never mixed |
| Opening sequence | the intro from its first frame for a fixed 120 seconds, nothing skipped | load-in behaviour and streaming under pressure |
| Scripted walk | a fixed recorded input script from the save: out of the room and through the house and outside (the boathouse), 120 seconds | proof that it holds while moving; hitches are counted here |
| Roam | the owner plays freely, downtown included, with the overlay on | generality: the final word on any gate |

A scene's numbers count only if it settled: its first and second halves agree within 5 %. Stills are taken at fixed frames in each scene for the picture check.

**17.4 How the agent decides a run is good**
1. **It ran:** the scene was reached, with no crash, device loss or loud stop.
2. **It is complete:** the completeness row reads zero, beside counters that show draws happening.
3. **The picture holds:** stills compared; anything worse is a failure whatever the frame time.
4. **Then, and only in a release build, speed:** the rows of 17.1 against the scorecard.
5. **Then the label:** if frames are *ours*, the run fails even at 33 ms: something of the old kind has crept in. If *processor-bound*, the game's own threads or our layer's time decide what to look at. If *card-bound*, the per-submission card times do.
6. **Against last time:** each scene is compared with the last passing run of the same scene and build type. Any headline number worse by more than 5 % is explained before the change is merged.
A diag build is judged on steps 1-3 and 5 only. Speed is never claimed from it.

**17.5 What each gate must show**
| Gate | Judged on |
|---|---|
| 1-3 | steps 1 and 2 for what exists so far; start-screen pacing from gate 2 |
| 4 | steps 1-3 in the standing view, the opening sequence and the scripted walk; the frame split printed; no speed verdict |
| 5 | all of 17.1 except the frame-time rows, in release: our layer at 3 ms or less, no frame labelled *ours*, card memory honest. The frame time is reported and its label says what limits it |
| 6 | all of 17.1 in the standing view and the scripted walk for five minutes each, then the owner's roam |
After gate 6 the standard moves up: the same rows at 16.7 ms for the 60 fps setting.

## Decision 9: the old translator is the conversion engine (the owner, 2026-11-28, just after midnight)

Measured 2026-11-27 23:53: the old layer's translator (`wt-int\crates\victory-shader`) translates the whole
archive in 238 s on 16 threads: 26,084 of 26,084 programs; DXIL emitted and validated for 14,247 of 14,247
vertex and pixel, 2,682 of 2,682 compute, 8,694 of 8,765 mesh (`logs\native\old-translate-all.txt`). The new
lifter had 2,359 of 21,521 in its cache. The owner: "Old translator as the engine for pixel, vertex, mesh,
and okay ... For the ray tracing, wave-width, and bindings, let's build those."

So the no-old-code rule is lifted for this one crate, and only for it:
1. The translator comes into `native` as its own crate, marked by source (the fork's history, GPL-3 upstream:
   private build only, nothing packaged). It translates the CONTAINER's code with the container's own root
   layout and used-resource tables, found by the hash the game asks with.
2. Bindings: gfx supplies the arrangement its output expects (top of its `emit\mod.rs`): user data dwords at
   b0 space 0, descriptor heaps indexed directly at the game's own index, static samplers, root views in
   their own space, vertex fetch from root buffers.
3. Ray tracing: its plain output keeps the console's traversal loop (no RT cores). The 397 traversal sites in
   64 programs get lane F's whole-loop replacement by a hardware ray query instead. The old optional
   hybrid mode (`VICTORY_NATIVE_RT`) is not the route.
   **Revised (orchestrator, 2026-11-28, lane F's evidence):** the route is the title's own walk with its own accept code
   over a console-form image at each destination, its node tests answered by an inline hardware ray query (`VICTORY_NATIVE_RT=1`).
   Why: in 348 sites the compiler merged the alpha-test accept code with the kit's commit code, so no whole-loop replacement can keep it
   untouched; this form keeps all 397 as written (64 of 64 programs translate and validate, `logs\native\lane-f-nrt.txt`), proven
   on the card by the kit's own walks over images (8f3767e), host half 72ed54f / a559060. It stands on its measured cost (owner's rule).
4. Wave width: programs that need the console's 64-wide grouping get lane H's group-wide form; 32-wide ones
   declare 32.
5. Proof: nothing of its output was ever checked against the console. The reference executor (lane E) runs
   over all of it; "validated by the driver" is not "equal".
6. The new lifter stays as what it is good at: readable HLSL of a program (for the shaders we want to
   change or upgrade for PC) and the reference harness. It leaves the critical path.
Remainder after the engine: 71 mesh programs over the PC output limit, 195 geometry programs with an
untraced address, the 64 traversal programs, the wave-dependent programs, the hashes with no container.
Acceptance bar for Decision 9 (the owner, 2026-11-28 00:04): "it converts all the shaders, not just a few ...
we can't have any misses in any of the shaders. We need them all running." So the cache is done only at
every program of the archive converted, validated and loadable: the count is against the whole archive
(26,084 programs in 26,503 containers), a miss list of zero, and the loading bar (`shaderbar.ps1`) counts it.

Reference repository (the owner, 2026-11-28 01:15): the ban is lifted for one public repository,
ZSlayerHQ/VIctory-ALFRED (GPL-3, a descendant of the same upstream as our translator), "not to use any code
from it", as a reference for the shader problem. Read-only copy: `C:\Claude\tools\refs\VIctory-ALFRED`.
Measured on our archive at host wave 32 (`logs\native\alfred-translate-all.txt`, 193 s): validated 14,220 of
14,247 vertex and pixel, 2,655 of 2,682 compute, 8,673 of 8,765 mesh; the same 195 geometry and 71 mesh misses
as ours, plus 22 compute "no wave32 lowering for this wave64 program", 5 "a descriptor read only as data" and
about 43 interpolation-mode validator refusals. So it is not at 100% and is behind our own cache on this
archive; no cache was made from it. Its refusal lists are a cross-check for ours (lanes D, G, H).
The owner's bar the same night: all shaders, 100%, "not even one missing", ray tracing included; the list is
`scratch\port\SHADERS-NOT-DONE.md`.

## Decision 10: the shader goal comes first (the owner, 2026-11-28 01:35)

"Any shader the game calls, it needs to be fully working. That's the new goal set. No runs allowed until all
of them are done. Or if you need runs to get them done, go ahead ... use everything to get this done. This is
the single biggest issue right after the hang."
1. Done means, for every program of the archive: converted (miss list zero), in its PC form (hardware ray
   queries for the traversal sites, an exact form for every wave-dependent program), loadable by the game
   (gfx's binding side), and checked against the console reference. Counted from files by
   `shaders_not_done.py` into `scratch\port\SHADERS-NOT-DONE.md`.
2. Game runs: none for picture or timing until then. Allowed: runs that serve this goal (which programs the
   game asks for, a card-only check of a wave or ray-tracing form, the loader's first draws from the engine
   cache), each named as such when launched.
3. The kit is used as the proof generator: a shader written by us, compiled by the kit compiler to console
   code, translated by `xlate`, must agree on the software renderer with the same shader compiled for PC.
   That proves the translator on any construct we can write, including the ones with no proof today (mesh
   output forms, the legacy geometry stage, wave operations).
4. A "session" in estimates = one lane's work between usage resets (about five hours of wall clock), not a
   game run; nine lanes work in parallel.
