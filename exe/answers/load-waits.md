# What the load waits on, from the start screen's Enter to the first world frame (lane X, X-696)

**Sources.**
- The exe (Ghidra 8091, x64dis).
- The gate4t call record (`logs\native\gate4t.calls.tsv`) and the gate4s trap (X-695).
- The old layer's run, which reached the world (`scratch\port\old-run-calls.tsv`).

**Rows are in the order the load reaches them.** "Native run" is what gate4s/gate4t show.

**Last column: anything not yet seen flipping in a native run is still ahead.**

| # | Where (exe) | What the game waits on, or traps on | What flips it | Ours | Native run (gate4s/t) | Old run | Unproven in a native run |
|---|---|---|---|---|---|---|---|
| 1 | Save read after Enter: XGameSave 1bfff3af slots 4/5 (InitializeAsync/Result), 13, 14, 16, 19, 20, 21 | The save provider and container, and the blobs' bytes. Polled through the XAsync block of each call (row 2). | The async completing with S_OK and the result calls returning the data | sys::gamesave, sys::asyncs | Proven: gate4t frames 211–1553, all S_OK | Same calls | — |
| 2 | XAsync / XTaskQueue: 073b7dcb (slot 3 GetStatus, 4 GetResultSize, 6 Run, 12–17 queue create/port/close, 25 process queue, 29 ensure) | Every runtime async: save, user, package, store. The game's callbacks run from task-queue dispatch. | sys::asyncs finishing the block and dispatching its callback | sys | Proven for the asyncs called so far | Same | Any async the world load starts later. **Rows 6–7 of X-687 depend on one queued callback.** |
| 3 | Load loop `FUN_14110c770`, every frame: watchdog `FUN_142279a30`, then (unless 0x14ab731e0 = 1) `FUN_142279db0`, `FUN_14227a320` over the lists (+0x4cc), `FUN_142279e00`, step `FUN_142279e50` | Nothing itself; it drives rows 4–8 | — | — | Proven (110 s) | Reached the world | — |
| 4 | Step `FUN_142279e50`: lists +0x4e0, +0x4f0, +0x500 of required objects; each is asked to stream in (vtable +0x200) | Each object's streaming entry flags (`FUN_14503f550`) & 0x71 (`FUN_14503f530`). An object is done when its files are resident. | Stream completion (rows 8–9) setting the entry's resident flags | stream | **Partly.** Most flip; the last ones never did in gate4s. | Did | **The last required objects of the first area** |
| 5 | Escalation `FUN_14227a6b0`: six rounds in which nothing new is requested | Not a wait. Each round sets one object class's threshold (0x149f36104[class]) to 6.0, in class order 5, 1, 2, 3, 4, 6, and records it in +0xe00. When all six are used, it returns false. | The game itself | — | Proven: all six used in gate4s | — | — |
| 6 | No-progress counter +0xdf0 (its only increment is at 0x14227a2b3, after row 5 returns false); limit **> 2** → watchdog `FUN_142279a30` | Collects up to 0x400 streaming entries in state 5 that are not resident (`FUN_14227b0e0`, test row 7), and re-issues each (`FUN_1400e9520(id, 0)`). **If none moves → int3**, but only while blocker flag 0x147446278 ≥ 2 (a type-2 blocker, the loading screen; kept by `FUN_1422264d0`) or 0x14ab731e0 & 1 (row 10). | Any required object becoming resident resets the counter | stream (indirectly) | **Trapped in gate4s.** Frame dump: count [Rsp+0x8c], ids [Rsp+0x90+4i], found [Rsp+0x2c]. | Never trapped | That no load reaches it |
| 7 | Resident test `FUN_14503f4a0` (the collector's test) | True when the entry has no work in flight (`FUN_14503f4f0` = 0, a state-5 lookup `FUN_14503f5a0` = 0) and its flags lack 0xf1 | Stream completion | stream | Implied by row 4 | — | Every state-5 entry leaving state 5 |
| 8 | DirectStorage requests: EnqueueRequest at `FUN_1428c9960` (19,318) and `FUN_144ffd520` (12,266) | Not a wait | — | stream::dstorage | Submitted | 133,458 requests | — |
| 9 | DirectStorage batch: submit `FUN_1400e88f0` = `FUN_144f65910(id, 1)` for each id, EnqueueStatus(array, **index 0**), Submit. Poll `FUN_144f65820` = IsComplete(0); when true, `FUN_144f65910(id, 0)` and `FUN_144f658c0` for each id, then the batch clears. | **IsComplete(0) of each queue's one status entry.** Statuses settle in queue order, so one request that never finishes holds back every later id on that queue. | stream::dstorage `settle` once every earlier request has finished, including a failed one, whose HRESULT is reported | stream | **Flips (1,265 batches; gate4t 482,847,226 polls), but gate4s ends spinning on 0** | 2,191 batches, 146M polls | **Every request completing, including the 2,014 "not made" textures and the 740 dropped sends** |
| 10 | Blocking streaming flush `FUN_141c82b20`: sets 0x14ab731e0 = 1, then pump + Sleep while `FUN_141f8ae00(group)` ≠ 0 (the sum of four pending counters of that group) | All of one group's requests finishing. **It has no limit**, and the watchdog also traps while it runs. | Stream completion | stream | Not known to have run | ? | **Yes** |
| 11 | Fence value cells: fence slot 12 GetGpuAddressX at `FUN_144fb0ad0` | The game reads the cell itself to retire frame resources and pace frames | gfx writing the fence's value into the cell when the PC fence completes | gfx | Proven (4,482 calls; frames advance) | 7,775 | — |
| 12 | Fence GetCompletedValue (slot 8) at `FUN_144dad090` | **Traps or stops when it reads ~0 (UINT64_MAX)**: `FUN_142474500`, the device-removed path | gfx returning the real value, never ~0 | gfx | Proven: 24 calls, 0x1aa | — | — |
| 13 | Pipelines: slot 57 / 67 (the game's cached descriptions) answered failed → slot 86 CreatePipelineState (81,496 calls) | Not the game's wait. Ours: draws are skipped while a pipeline is being made (1,072 at load). | gfx making the pipeline | gfx | Proven | — | That none is still pending when the first world frame draws |
| 14 | Audio: XApu result pump `FUN_144eaa840` (X-686) | Not a wait | — | sys (audio) | Proven | — | Sound streaming with VICTORY_SOUND off returns empty results; whether a world sound waits on decoded data is not read |
| 15 | Ray tracing: `FUN_1456ac100` → Set64BitMortonCodes(true), GetRaytracingAccelerationStructurePrebuildInfo, Set64BitMortonCodes(false); also `FUN_140075480` | Not a wait. **Set64BitMortonCodes' return is ignored.** Prebuild sizes go to allocation. | — | rt | Called (present 2901 / 3209) | — | The builds themselves and their completion fences (row 11) |
| 16 | Networking connectivity hint: bf2346b2 slot 15, every frame (20,713) | Not a wait | — | sys | Proven | — | — |
| 17 | Package: content-ready flag 0x14684841e (`FUN_142236c90` / `FUN_142237ba0`, package manager state 8); install monitors (X-687) | Ready → no install splash. Monitor rows 2–3 of X-687 wait for one progress callback. | sys package answers. Lane A has fixed the callback. | sys | Ready path proven (no splash). Slot 12 FindChunkAvailability not called in gate4t. | — | **The monitor waits (X-687 rows 2–3)**, if the world load reaches them |
| 18 | Bink movies `FUN_141946480` (name, then .bk2, then .bik) | A movie's frames: BinkDoFrame, frame buffers | The bink2scarlett DLL (the game's own) plus our planes | stream (Bink planes) | Not reached (no BinkOpen) | Not reached | **Yes, if a cutscene plays before the first world frame** |
| 19 | Frame present / pacing: queue slot 35 (PresentX), frame events | Each frame's interval event | gfx | gfx | Proven | — | — |

## What is still ahead, by risk
1. **Row 9 (with 4, 6, 7):** a DirectStorage request that never completes. This is the gate4s stall. The trap-frame ids plus lane E's queue dump will name it.
2. **Row 10:** a blocking flush with no limit, which hangs instead of trapping if a request is lost.
3. **X-687 rows 2–3 (row 17):** the package monitors' completion callback.
4. **Row 18:** Bink, if a movie plays on the way in.
5. **Row 13:** a pipeline still being made when the first world frame draws. That is a dropped draw, not a hang.

**Not covered.** Scripted game logic waiting on game state (missions, cutscene scripts) is not runtime-backed, so it is not listed. Waits inside the game's own job system, between its own threads, are also left out, because none of our answers feeds them.

# Part 2: words and answers that set the picture's quality and the world's budgets (X-698)

**What this part covers.** The loader word (X-695, fixed in 7a9764d) showed that one of our answers can quietly put the game in a degraded mode. These rows are every place found so far where a number we answer, or a word our crates write, decides the game's render size, quality, budget or pacing. Each row gives the console's value next to ours.

**Columns.** "Where" is the exe function or global. "Console" is what a Series X gives. "Ours" is what our crates answer today.

| # | Where | What it decides | Console (Series X) | Ours | Verdict |
|---|---|---|---|---|---|
| W1 | Device type: `FUN_1455deb88` reads HKLM\Software\Microsoft\Windows NT\CurrentVersion\OEM\ConsoleMode. 0x60 → 6 (Series S), 0x64 → 7 (Series X), 0x68 → 8 (devkit). | (a) Render scale: `FUN_141fb4300` gives 1.0 on Series S, 2/3 otherwise. (b) Upscaler kind: `FUN_1407e93f0` gives 6, or 7 on a Series S. (c) GPU address space: `FUN_141e1cf60` uses 24 GB, 16 GB on S; it traps on any type outside {1, 6, 7, 8}. (d) Telemetry "xbox.device_type". | 7 | 7 (host bind.rs: ConsoleMode 0x64) | **Same** |
| W2 | Render size: `FUN_141de4030` computes render = display × ratio. Display = settings +0x204/+0x208 → 0x148fdc560 / 0x1491ac9fc. Ratio index 0x1485642b4 (set by `FUN_1422434a0` from settings +0x144) into the table at 0x14655bc78 / 0x14655bcb4 (1/2, 2/3, 3/4 … 5/2). Then upscaler kind 6 (vtable 0x146300bf0, slots +0x48/+0x50/+0x58) **pins 2/3**. The result goes to 0x1499fecf8 / 0x1499fecfc, and from there to the FidelityFX context (`FUN_1428f0710`, then `ffxCreateContext`). | Internal render size | **2560×1440, upscaled by FidelityFX to 3840×2160** | The same (log: 2560×1440 targets, 3840×2160 swap chain) | **Same.** Only W1 could change it. |
| W3 | Display size: settings +0x204/+0x208 → `FUN_142478130` (0x14a9438cc / 0x14a9438d0) | Output and swap-chain size | 3840×2160 on a 4K TV | 3840×2160 | Same. Where the setting's default comes from is not traced (a static 3840/2160 block sits in `FUN_145dc0f80`). |
| W4 | Loader budget word 0x149C3E060 (X-30, X-143); loader total 0x1498D26D8 | Which loads fit | 6,236 MiB, the game's own | Kept (7a9764d) | **Fixed** |
| W5 | HDR: XDisplayTryEnableHdrMode (35f07670 slot 4) | 1 = HDR output path (the game copies the 12-byte info and turns HDR on); 2 = SDR | 1 on an HDR TV, 2 on SDR | **2, always** (sys `hdr_mode`) | **Differs from a Series X on an HDR TV.** The picture's tone mapping and output are the SDR path. |
| W6 | Refresh rates: DXGI output slot 21 (GetDisplayModeList1) | The rates the game may choose | The TV's (60, or 120 on a 120 Hz TV) | None, so the game keeps 60 Hz | No effect at 30 fps. Matters only if a 120 Hz or VRR mode is wanted. |
| W7 | Frame interval: SetFrameIntervalX (device 78) | Frame pacing | The game asks 33,333 µs, period 3 | Paced to that | Same (the game's own choice) |
| W8 | Frame statistics: GetFrameStatisticsX (device 81, `FUN_1424826a0`) | GPU timestamps (kinds 9/10) into the frame-timing ring at 0x1475de4b0 (16 × 0x90) | Filled | count 0 | **Harmless.** The pacing code (`FUN_142484540/5b0/660`, `FUN_1424827c0/8b0`) reads only the CPU kinds 5/6; slots 9/10 (0x1475de520/528) have no readers. |
| W9 | Cached pipeline descriptions: slots 57/67 | The prebuilt pipelines | Deserialized | Answered failed, so the game creates them through slot 86 | The same pipelines, more load-time work. Not a downgrade. |
| W10 | Resource sizes: GetResourceAllocationInfo (device 25, 108) | The sizes of the game's memory ranges and pools | Console sizes (GFX10 addrlib) | Streamed textures: the console's size. Everything else: the PC's size (gfx `dev_allocation_info`). | Pools of render targets and buffers fill by PC sizes. A PC size larger than the console's leaves fewer resources per pool. **Unproven either way.** The 8 formats made R8G8B8A8 grow. |
| W11 | Processor topology: GetLogicalProcessorInformation (real Windows) | Worker thread counts | 7 cores / 14 threads available to games | The host PC's | Different scheduling, not a quality cut. How the count is used is not read. |
| W12 | App state and constrained mode (RegisterAppStateChange / AppConstrainedChange) | Pause or lower work when constrained | Not constrained in play | Registered, never signalled | Same |
| W13 | Loader/stream (ours, not a game switch): 316 UAVs made null on the 2560×1440 targets (formats 19, 45) | Those shaders' writes are lost | Written | **Lost** | **A cut in our gfx** (the flag is dropped on this card). It needs the format-capability fix, not a game word. |
| W14 | Memory layout words from mem.boot.txt: the 6,236 MiB streaming pool, the 24 GB CPU/GPU VA, the 185 MiB graphics heap | The game's own reservations | The game's values | Kept (mem replays them) | Same |

**Not yet read, and possibly ahead:**
- the world's streaming radius and LOD budgets (the class thresholds at 0x149f36104 that the load phases raise; their normal-play values come from the game's data);
- any GPU-time-driven quality control (none found: frame statistics feed nothing that reads GPU time);
- ray-tracing build results beyond the prebuild sizes.
