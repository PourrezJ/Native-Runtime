# Evidence for the PC back end: our build against the engine's own PC builds

2026-11-27 night. The owner's question: is there enough evidence for the rebuild at the engine's graphics
layer, checked on both ends. Sources are graded: **OURS** = read from our exe or archive (lane X ledger
number), **PC-FILE** = read from files the PC builds ship or wrote on this machine, **PC-RE** = public
community reverse engineering of the PC build (ideas only, licence all rights reserved, nothing copied),
**UNKNOWN** = not established. Shader detail is in `rdr2\TWINS.md`.

## What could not be done

The PC game's exe is encrypted as stored (code section entropy 8.00; 2 ordinary function openings per MB
against 1,477 in ours; zero code references to its own strings). Its code cannot be read from the file, and
getting it decrypted means defeating its protection, which stays off the table. The analysis job was
stopped and its project deleted. Everything below comes from plain data: both exes' data sections, shader
archives, files the PC builds wrote into Documents, and public research.

## Verdict

1. **The seam is right, and it is now double-sourced.** Our exe has the engine's graphics layer `sga` with a
   console back end of 138 functions under it (X-605..X-610). The engine's own PC builds have the same layer
   with a driver object under it: one global driver pointer, a method table of about 100 slots, two back
   ends (Direct3D 12 and Vulkan) chosen by `-sgadriver=`, render state kept in a per-thread context with
   dirty bits and flushed at the draw. That is the same shape as ours, where the single console back end is
   compiled in as direct calls. A PC back end under `sga` is what the engine's authors built for PC.
2. **Not enough yet to replace all 138 functions blind.** No frame has completed on the card, the device loss
   is unexplained and 19 run errors are unjudged. What decides between "patch" and "replace" per function is
   where the next run's errors land: on the hard-spot functions (replace them) or on the items that are not
   behind any function (X-551 gate cell, X-570 reads by address, X-241 inlined copies), where a rewrite of
   the functions would not help. The gate is 1 answer from that run.
3. **So:** patches first, replacements prepared for the hard spots, decided per function by the run. The
   comparison changed three rows: row 3 (the pipeline library was already planned in `BACKEND.md` row 7 and
   now has a shipped precedent, plus a warm-up list at load that was not planned), row 5 (mesh as wrapper
   x body, with lane G) and row 6 (a library mode for ray-tracing programs, with lanes F and D).

## Gap table

| # | Subsystem | The engine's PC builds | Ours | Gap | Owner | Closed when |
|---|---|---|---|---|---|---|
| 1 | Graphics seam | Global driver object, ~100-slot method table (create view slot 32, destroy view 54, destroy texture 55, draw brackets 99/101), D3D12 and Vulkan drivers, `-sgadriver=` (PC-RE; strings `sga_win32_60`, `sga_vulkan`, `sgadriver=` PC-FILE) | `sga_xbsx`: 138 functions, 121 KB, entered by direct calls at 943 sites from 503 functions; 98 call driver slots (OURS X-606, X-607) | Same layer, no table to swap: replace at function entries | orchestrator + lane C | the run's errors map to named back-end functions |
| 2 | Render state | Rasterizer, blend, depth state as small ids in the context; setters write the field and a dirty bit; applied at draw (PC-RE) | Identical pattern: 447 functions write ctx fields and bits in ctx+0x12520, flushed by the callback at ctx+0x122c0 (OURS X-608) | The context's state fields must be mapped once | lane X (map), lane C (use) | every state field the flush reads has a name and a test |
| 3 | Pipelines | A pipeline cache file keyed to the graphics adapter (header holds vendor 0x10de, device 0x2206, revision; 28 MB) plus a warm-up list file (0.65 MB), a flusher thread, an `ignorepipelinecache` switch (PC-FILE: the Enhanced build's files in Documents; strings) | Loads `sga_xbsx_final.d3d12PipelineCache` (0x80 header, 0x70 records); cached-pipeline slots 57/67 answer "failed"; 52,462 pipelines made in 26 presents (OURS X-605; lane C) | No PC pipeline library yet (planned, `BACKEND.md` row 7, not built) and no warm-up at load (not planned until now) | lane C | new pipelines per present reach 0 after load |
| 4 | Shaders | Shader model 5.1 from source, fixed registers, one space, no bindless; plain parameter tables (PC-FILE, 11,464 programs) | Console machine code; bindless tables; parameter names hashed, 879 decoded (OURS; `TWINS.md`) | The converter. No shortcut | lanes A, D, E, G, H; lane X for the parameter records | scene set passes the reference check |
| 5 | Geometry | Plain vertex programs with input layouts, tessellation (65 hull/domain programs), no meshlets (PC-FILE) | Meshlet draws: `meshlet_culling`, `preskinnedmeshlets`, `skinnedtessellatedrigidmeshlets`; 941 scene mesh programs = 4 wrappers x 65 bodies by name (OURS strings; `TWINS.md`) | No PC precedent for meshlets in this reference; ours stay mesh programs (DX12 Ultimate). Wrapper/body split unproven in code | lane G | lane G's report on the split; mesh programs checked |
| 6 | Ray tracing | The older PC reference has none. The Enhanced PC build exposes static, dynamic, tree and grass structures with radii (PC-FILE: its settings file) | Console builder library `XboxBvhBuilder.dll`: batched build, **rehydrate** of prebuilt structures, 64-bit Morton codes (OURS X-80..X-87); a DXR pipeline (device 101) and 397 in-program walk sites (lane F) | The builder library and prebuilt structures do not exist on PC: structures are built from geometry with the standard call; library programs need a library mode in the converter | lane F (+ lane D for library mode) | a structure built on the card and one tracer checked |
| 7 | Texture memory | Texture object holds a resource, a heap and a heap offset: placed in engine heaps (PC-RE) | Game GPU addresses inside start-up pools; card reads by address (OURS X-570); lane B's four kinds | Already lane B's model; the PC precedent supports placed resources in our heaps | lane B | the run's memory rows |
| 8 | Device set-up | Loads D3D12 and DXGI at run time, picks the adapter, factory 5/6 queries (PC-FILE strings) | `D3D12XboxCreateDevice`, `D3D12ConfigureVirtualMemoryX`, `d3d12_xs.dll` (OURS) | Answered by gfx today | lane C | already running |
| 9 | Present and submission | Named submitter threads (`CommandListSequenceSubmitter %u`), back buffer and an HDR back buffer, frame-time strings (PC-FILE strings) | Present slots 78-81 in about 6 functions; fences polled as memory, about 1,524 polls a present (OURS X-609; lane C) | Fence cells must stay current below any seam | lane C | a presented frame; no stall |
| 10 | Storage | Oodle on the processor, plain archives (PC-FILE imports) | `fiDeviceDirectStorage` (OURS strings); lane E's reader | Lane E's work; not a graphics item | lane E | streaming rows of the run |
| 11 | Platform services | Windows libraries: sound, media, input, thread pool (PC-FILE imports) | Console runtime: users, saves, store, packages; answered by lanes A and B (ANSWERS.tsv: 1 open of 708) | 1 answer open | lanes A, B, X | gate section 1 at 0 |
| 12 | Upscaling and frame generation | DLSS, FSR, frame generation (PC-FILE strings, settings) | None wanted: the target is the console picture | None | - | - |

## Unknown, stated as unknown

- The PC driver's full method list and argument shapes (the public research names 6 slots of about 100).
- Whether the Enhanced build's pipeline cache records resemble our 0x70 records: its header differs from
  ours and its body is packed; only the naming scheme (`sga_<platform>_final.d3d12PipelineCache`) matches.
- Whether any PC build of the engine uses meshlets (the Enhanced build is not installed here).
- Anything inside the PC exe's code.

## How much is replaced, altered or left (counted 2026-11-27 night, `exe\tools\fate.py`)

A forecast until the gate run: the 21 "review" functions can move either way once the run's errors are in.

**The game's graphics back end (138 functions, 121 KB; lane X).** Counted from the 98 that call the driver
directly (`sga-functions.tsv`), plus the hard-spot functions outside that table (11 named by lane X and
about 10 more view wrappers):

| fate | functions | what |
|---|---|---|
| left alone | about 72 | command recording (draws, state, barriers, clears, copies): 40; object calls (release, queries): 13; the packet writers and helpers that call no driver slot: about 19 |
| left, reviewed after the run | 21 | other device calls that gfx answers today |
| altered (a patched constant or flag, or the answer we already give) | about 15 | present 5; fence, heaps, page pool 5; the constants path 5 (alignment at the ring call) |
| replaced whole | about 30 | views about 13; pipelines and their cache 7; creation 4; descriptor tables 2; buffer data and immediate vertices 2; the ray-tracing state object 1 |

So about two thirds of the back end stays as the game wrote it, about a tenth is altered in place and about
a fifth is replaced. Outside the back end nothing is touched: the 447 functions that set render state
inline, and the rest of the game.

**Our own code (`native`, about 50,200 lines of source).** Nothing is thrown away wholesale.

| part | lines | fate |
|---|---|---|
| host, mem, stream, sys | 20,350 | kept |
| shader | 20,850 | kept and extended (mesh wrappers, ray-tracing library mode, the parameter records); the bulk of the remaining work, and it is conversion, not rebuilding |
| rt | 1,170 | kept and extended |
| gfx | 7,850 | most kept (device, lists, draws, state, textures, programs, present); views, the view cache and root binds (about 790 lines) altered to the cache-index form; the second heap copy, the remainder tables, the address lookups at bind and the fence watcher threads removed (a few hundred lines, an estimate); new: the replacement functions (about 30, most small), the pipeline library and warm-up |

## Seams the engine already has (read by the orchestrator from the exe, 2026-11-27 night; lane X to validate)

Tools: `exe\tools\gh.py` (decompiles into `exe\work\seams\`), `exe\tools\devusers.py`, lane X's map tables.

**Is there a hidden PC port? No.** No PC platform name, no PC graphics device path and no PC-only strings
are in the exe; the platform table holds console names only and the build path is the console project. But
the console build is a Windows-family program built on the engine's device interfaces, so several layers
are either already the PC call or have a second, plainer device compiled in.

| Layer | What is in the exe | Tap-in | Status |
|---|---|---|---|
| Files | One 81-slot device interface with two full implementations: a local device (static object 0x1478f5eb0, table 0x1462fdae0) that calls the Windows file functions and has its own batch-read worker thread, and the DirectStorage device (0x1478f5e80, table 0x1462fc550). 29 slots are shared code | The engine picks between them itself, three ways: (1) the path selector FUN_140968490 sends `g:` to DirectStorage and `t:`, `R:`, `globalroot` to the local device, everything else to the mount table; (2) the mount builder FUN_141d4c980 takes the base device from a byte in the mount definition (+0x92) through FUN_142932600(flag): 0 = local, non-zero = DirectStorage; (3) FUN_142236e00 mounts both on one path and the lookup FUN_1428c8ec0 walks the stack newest first, asking each device (slot 45) whether it has the file | Switchable with one patched function (FUN_142932600) or the mount data, plus the `g:` rule. NOT proven for packs: the local device's three decompress-and-scatter batch methods (slots 68, 70, 74) are stubs returning 0, and one streamer (FUN_142a8b060) takes the DirectStorage device directly. Lane E's DirectStorage answers already work, so the gain is fewer invented parts, not a missing capability |
| Audio | The engine mixes in software: a mixer object of about 250 KB ("Fake Audio Mixer", made by FUN_141e73fb0 when a flag is 1) and output tables 0x1465f4730 / 0x1465f4660; only 40 functions touch the console's audio libraries (AcpHal 9 names, xapu 5, chad 5) | Answer only the thin output end; everything above it is the game's own | Answer-only at the output; what the flag is and whether the mixer can feed a plain PC output is unread |
| Upscaler | The game calls the public FidelityFX interface: `ffxCreateContext`, `ffxDestroyContext`, `ffxDispatch`, `ffxQuery` (6 sites). Today we load the game's own console upscaler library as an image and answer the console graphics calls it makes | The vendor publishes a PC library with the same four entry points (FidelityFX SDK, MIT licence). It could replace running the console library | A lead, not tested: needs the same interface version, and saving the library from the internet needs the owner's yes |
| Input | `GameInput.dll` by ordinal, 2 direct callers | GameInput is a Windows interface too | Should be the PC call as is; unread whether any console-only device kind is required |
| Window and messages | `RegisterClassExA`, `CreateWindowExA`, `PeekMessageA`, `DispatchMessageA` (the `sgaWindowClass` window) | Already the PC calls | As is |
| Network | WinHTTP, Winsock, bcrypt, plus the console's HTTP client library (110 sites) and the services client | The Windows parts as is; the services client stays offline | As is / answered |
| Video | Media Foundation (15) and the console Bink library (52) | Media Foundation as is; Bink is lane E's decoder | Answered |
| Graphics | No device interface to switch: one table in the exe has slots that call graphics (the upscaler's, 0x146300b50); the back end is direct calls (X-607) | None | The 30 replaced functions |
| Ray-tracing structures | Console builder library only | None | Built the standard PC way |

**Validated by lane X (X-630, X-631, `exe\answers\seams-switch.md`).** The file-device reading holds, with
corrections: the mount class shares the local device's batch slots; the mount definition is a parser class
(five members: mount name, device path, three booleans; the device flag defaults to local) parsed from each
content pack's set-up file. Verdicts: loose files and mounts are switchable with one patched instruction plus
the `g:` rule; **packs streamed into pool pages are not**, because the local batch worker reads raw bytes and
inflates nothing, so lane E's DirectStorage layer stays. Audio: the "Fake Audio Mixer" is the engine's one
software mixer, always created; only the hardware output object is answered. Input: probably switchable
today, given the matching interface version. Graphics: no driver table (the one table is the upscaler class).

Platform-touching code is small against the whole: of 436,266 functions, 124 call graphics directly, 89
files, 40 audio, 2 input, 270 system services (lane X, MAP-FULL §2).

## Full sweep: what in the exe already maps to PC (orchestrator, 2026-11-27 night)

Tools: `exe\tools\pcmap.py` (every import site, every answered console call), `exe\tools\families.py`
(every interface with a platform member and siblings), `exe\tools\thin.py` (how thick each graphics answer
is). Counted, not estimated.

**1. Everything the exe calls outside itself, by import site (41,801 sites)**

| kind | sites | share | functions |
|---|---|---|---|
| C/C++ runtime | 39,977 | 95.6% | 299 |
| ordinary Windows (handles, timing, sync, threads, files, sockets, HTTP, window) | 1,487 | 3.6% | 178 |
| console-only libraries | 335 | 0.8% | 109 |
| exists on Windows too (GameInput) | 2 | 0.0% | 1 |

**2. The console-only libraries, each against its PC twin**

| library | functions / sites | PC twin | state here |
|---|---|---|---|
| HTTP client (console build) | 38 / 110 | the same library is public and builds for Windows (MIT) | answered offline; not wanted online |
| memory (`xmem`) | 12 / 69 | Windows virtual memory calls, one for one for most | lane B, built |
| Bink video | 23 / 52 | a PC build of the same library exists, not ours to copy | lane E's decoder |
| ray-tracing builder | 7 / 29 | 5 of 7 are the standard Direct3D 12 calls taking the same standard input structure (build, prebuild info, copy); `Rehydrate` and the Morton switch have none | lane F |
| audio processor (`AcpHal`, `xapu`, `chad`) | 19 / 48 | none: the console decodes in hardware | decoded on the processor (sys), built |
| upscaler loader | 4 / 10 | the vendor's public PC library, same four entry points (MIT) | today the console library is loaded as is; PC library untested |
| texture layout (`xg`) | 2 / 8 | the public layout library (MIT) | built (stream) |
| graphics device creation | 3 / 7 | `D3D12SerializeVersionedRootSignature` exact; device creation is the PC call with other arguments; the memory configuration call has none | lane C, built |
| DirectStorage factory | 1 / 2 | Windows has DirectStorage with a different request shape; or the engine's own local file device (above) | lane E, built |

**3. The 708 console calls made through objects (ANSWERS.tsv)**

- Task queue, async and threads: 136 rows. Public source exists for exactly this interface (MIT); ours is built on the Windows thread pool.
- Store, user, package, save, networking, speech, system, launch, display and the rest of the console runtime: 224 rows. The same runtime exists for Windows but talks to the live service, which is excluded; answered locally (saves and storage as folders, speech by the Windows synthesizer).
- Graphics device, command list and objects: 210 rows, answered by 90 distinct functions of ours. **54 of the 90 are thin** (a single Direct3D 12 call or a constant: the console call already is the PC call), 31 are medium, 5 are thick (creation at an address, constant-buffer views, enhanced barriers, release).

**4. Interfaces with more than one device compiled in (every table in the exe checked)**

Six interfaces have a platform-calling implementation and siblings. Only one is a device seam: the 81-slot
file device, with seven implementations (local Windows files, DirectStorage, network, memory, count, grow
buffer, one more). The other five are service and task classes (store requests, UI requests, state
machines, error categories), not devices. Audio output has three tables but no sibling of the same shape.
So the engine's swappable-device design reaches files, and nothing else at this level.

**5. Data and structures that are already the PC form**

- Shader containers are the standard PC container with standard signature and validation parts; only the
  program itself is console code (lane D reads bindings from those standard parts).
- Root signatures, pipeline descriptions and the ray-tracing pipeline's subobjects are the standard
  Direct3D 12 structures; the game hands them over in PC form.
- Acceleration-structure build inputs are the standard structure.
- Texture formats are standard block-compressed formats; only the tiling is the console's.
- The feature set the game uses (mesh programs, ray tracing, sampler feedback class of features) is the
  DirectX 12 Ultimate set, which the target card has.

**Reading.** There is no second, hidden port to switch on. What exists is narrower and already mostly
used: the game is a Windows-family program whose outside surface is 99.2% ordinary calls; of the console
remainder most has a direct PC twin and is answered thinly. The work that has no twin is where the lanes
are: shader programs, the 36 medium-or-thick graphics answers (the 30 replaced functions cover them), the
prebuilt ray-tracing structures, hardware audio decode. Untapped leads: the local file device, the PC
upscaler library.

## What was read

`rdr2\exe_look.py` (code readability, both exes), `rdr2\strings_cmp.py` + `rdr2\cmp\strings-*.txt` (data
strings by subject, both ends: 12,491 ours, 26,659 PC, 1,983 shared), `rdr2\cache_look.py` (the Enhanced
build's two cache files in Documents), `rdr2\TWINS.md` (shaders), `pc-rage-reference.md` and the public
headers of the community's PC research for this layer, `exe\answers\sga-layer.md` (lane X).

## Is the portable shader code anywhere? (scan, 2026-11-27 night)

Tool `scratch\port\exe\tools\dxil_scan.py` (counts shader containers and whether the DXIL part holds real
bitcode) and the kit's own dumps:
- `shaders.rpf`: 25,331 containers, DXIL stripped in all of them (the kit's dump prints it per file).
- `game_scarlett_master.exe`: 10 embedded containers, DXIL stripped in all 10; no bitcode anywhere in the exe.
- `amd_fidelityfx_upscaler_xbox.dll`: 29 containers with no DXIL part (the source is public, AMD's SDK).
- `XboxBvhBuilder.dll`: 52 containers WITH real DXIL: Microsoft's acceleration-structure build programs.
  Not needed on PC (DXR builds its own structures) but they document the console structure format.
- No other bundled library holds a container.
The kit's device flag `NO_RUNTIME_COMPILATION` ("no runtime shader recompilation ... if DXIL is ...")
explains it: a title that strips DXIL ships pipeline-precompiled console code only. So the game's own
programs exist only as console GPU code; the converter is the only route for them. Public source exists for
the upscaler set and for the ray-traversal routines (kit HLSL), which are replaced whole.
