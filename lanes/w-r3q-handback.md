# STATE AT RESTART (lane W, 2026-11-29, written before the owner's Windows restart)

**Branches.** Everything is committed and the worktrees are clean.
- **`lane3/w-replay`**, tip **`ae54972`**, worktree `native-lanes\e-replay`.
  - It is orch `2d28f68` (merged at `6209fa7`) plus two tools-only commits: `9f9b78c` (dump `--window`, PIX's log, the Developer Mode hint, compare's length rule) and `ae54972` (watch writes an index).
  - `git diff --stat orch ae54972`: only `tools/pix/compare.py` and `tools/pix/pixrecords.cpp`.
  - The Rust is orch's own, which your gate passed. `pixrecords.exe` is built in that folder.
- **`lane3/w-r3o`**, tip **`f8f8689`** (orch `2d28f68` merged), worktree `native-lanes\e-stream`.
  - Its commits are `937576b`, `6092005` and `fa46d36`.
  - **Gate at `f8f8689`, partial** (stopped for the restart): mem 44 passed, gfx 88 passed, stream 85 passed, all `ok`.
  - **Not yet run at `f8f8689`:** the app build, the mem ×20 and gfx ×10 parallel loops, and the two run-alone mem tests.
  - At the previous merged tip (`fa46d36` with orch `21c960d`): app build OK, mem in parallel 0 aborts in 20, gfx in parallel 4 failures in 10. orch itself was 2 in 15 then; `60b9afb` since fixes a gfx race.
- **`lane3/w-r3p`: not created yet.**
  - `scratch\port\MEMORY-PLAN.md` is written; its GATE lines are owed.
  - The pipeline-library mapping (open mapped read-only, save serialized into a mapped tmp file, a mapped file renamed aside to `.bin.prev`) is **written but not applied**: `scratch\port\lanes\w-r3p-wip\pipelib.rs` and `tests.rs` (whole files, made from orch `21c960d`'s), and `edit.py` / `edit_tests.py` (the same edits as scripts).
  - `gate.ps1` (my gate script) is there too. Its `$s` is the old scratchpad, so set `$s` to a new folder after the restart.

**Finished:**
- w-r3q: the switch is in orch.
- The reader works on WARP on the test captures: `list`, `dump`, `watch` and `compare.py` are verified.
- The w-r3q and w-r3o hand-backs are written. Their GATE lines are below and in the w-r3o hand-back, the latter still missing the app, loop and run-alone results at `f8f8689`.

**The replay on `E:\pix\world.wpix`, in order** (PowerShell; details in §2b):
```powershell
$env:PATH = "C:\Program Files\Microsoft PIX\2611.19;$env:PATH"
$x = 'C:\Claude\Victory 30FPS Playable\native-lanes\e-replay\tools\pix\pixrecords.exe'
$c = 'C:\Claude\Victory 30FPS Playable\native-lanes\e-replay\tools\pix\compare.py'
& $x E:\pix\world.wpix list > E:\pix\list.txt                    # 1. the file only, no replay
& $x E:\pix\world.wpix dump "Basic Render" E:\pix\warp           # 2. WARP replay (slow; background)
& $x E:\pix\world.wpix dump "RTX" E:\pix\card                    # 3. CARD JOB: the orchestrator's, or mine on his word
python $c E:\pix\card E:\pix\warp --limit-check 65535            # 4. first call whose words differ
# 5. for step 4's call (queue Q, event E, buffer B; P = the previous indirect call on Q in E:\pix\card\index.tsv):
& $x E:\pix\world.wpix watch "Basic Render" B Q P E E:\pix\watch-warp
& $x E:\pix\world.wpix watch "RTX" B Q P E E:\pix\watch-card     # card job
python $c E:\pix\watch-card E:\pix\watch-warp
```
If pixrecords.exe is gone: `tools\pix\build.cmd` in `e-replay` (it needs the VS 2022 build tools and PIX 2611.19).

**My next step after the restart:**
1. Finish w-r3o's gate at `f8f8689`: the app build, the loops, and the run-alone mem tests, run from `crates\mem` with the binary's full path. Nothing else may build at the same time: both worktrees share `target-e2`, and their test binaries have the same names.
2. Write the GATE lines of both hand-backs.
3. Run steps 1 and 2 of the replay when you hand me the capture. Step 3 only on your word.
4. Then w-r3p: branch from orch, apply `w-r3p-wip`, test, gate, hand back.

---

# Lane W, round 3q: hand-back (capture and replay of one world frame, with PIX)

**Result:**
- **Branch `lane3/w-replay`** (from orch `21c960d`, worktree `native-lanes\e-replay`), commit COMMIT. GATE
- **(1) PIX can capture us, and the switch is built:** `VICTORY_PIX_CAPTURE=<present>,<frames>[,<file>]`, diag builds only, off by default (§1).
  - The capturer is loaded before our first Direct3D 12 call. Proven on WARP in this process, with no PIX UI attached:
    - a programmatic capture of a compute pass that writes a dispatch record and an ExecuteIndirect that reads it: a 262 KB `.wpix`;
    - the same with the record in a heap opened over PC memory (`OpenExistingHeapFromAddress`, our PC-memory form): captured, the placed buffer in the file;
    - the live path's `CaptureNextFrame` across a swap chain's presents, asked after the third of eight presents for two frames: a 328 KB `.wpix`, with PIX not attached (`GetIsAttachedToPix` false) **[V]**.
- **(2) The replay reader is built:** `tools\pix\pixrecords.exe` (PIX's own C++ API) and `tools\pix\compare.py` (§2).
  - It lists every ExecuteIndirect call with its argument buffer.
  - It dumps each call's argument buffer as the replay computed it, on the adapter named (WARP or the card).
  - It watches one buffer after each event of a range.
  - compare.py names the first call whose words differ between two dumps.
- **PIX's analysis (the replay) needs Windows Developer Mode.** It was off (`StartAnalysis` returned 0x8abc0001; PIX's samples say starting an analysis requires Developer Mode). The owner turned it on.
  - With it on, the reader ran on WARP on the test capture [V]:
    - `dump`: the record held 3, 1, 1, what the compute pass wrote, with the replay's arguments and with the capture-time ones;
    - `watch`: the record appears after the `Dispatch` that writes it;
    - `compare.py`: 0 differences between two dumps, and between two watches.
- **(3) Not needed:** PIX takes every piece of ours tried (§3).
- No game run, no card use (the reader was run on WARP only), nothing pushed; cargo only with no `scratch\port\CARD-RUN`, at idle priority.

Each statement is marked **[V]** (verified) or **[I]** (inferred).

## 1. The switch (gfx `pix.rs`)
- `VICTORY_PIX_CAPTURE=<present>,<frames>[,<file>]`. Anything else, or a build without debug assertions, means no capture. A malformed value is logged once.
- **First in `make_device`,** before `debug_first` (the first Direct3D 12 call):
  - if `WinPixGpuCapturer.dll` is already in the process (`pixtool launch`), it is used;
  - otherwise the newest `%ProgramFiles%\Microsoft PIX\<version>\WinPixGpuCapturer.dll` is loaded (what pix3.h's `PIXLoadLatestWinPixGpuCapturerLibrary` does).
- **At gfx's present number `<present>`** (`gfx: presents`, counted at the game's present call): `CaptureNextFrame(file, frames)`. That is pix3.h's `PIXGpuCaptureNextFrames`: a present-to-present capture of the next `<frames>` frames, from the swap chain's next `Present`.
  - A present behind a held submit is shown later on the queue worker, so the captured frames begin at the next real `Present` after that count, not at the game's call **[V by code: present.rs]**.
  - Logged: `gfx: PIX capture: CaptureNextFrame(<file>, <n>) at present <p>: <HRESULT> (attached to PIX: ..)`.
- **The exports and signatures are Microsoft's** (pix3_win.h in github.com/microsoft/PixEvents), and the DLL exports them **[V: read from the DLL's export table]**:
  - `CaptureNextFrame(PCWSTR, UINT32) -> HRESULT`;
  - `BeginProgrammaticGpuCapture(const PIXCaptureParameters*)`, whose first union member is the file name;
  - `EndProgrammaticGpuCapture()`;
  - `GetIsAttachedToPix() -> bool`.
- **Tests:**
  - `the_switch_reads_present_frames_and_file`: parsing and bad values.
  - `the_switch_off_loads_and_calls_nothing`: with the switch unset, the device step and 300 presents look up nothing, and no capturer is in the process **[V]**.
  - Three run-alone tests (`--ignored --test-threads=1`, with PIX installed): `pix_captures_an_indirect_dispatch_on_warp`, `pix_captures_a_record_in_a_heap_opened_over_pc_memory_on_warp` and `pix_captures_the_next_frames_of_a_swap_chain_on_warp`. Results in the summary.

**The line for the capture run (yours to make):**
- Your usual run line plus `VICTORY_PIX_CAPTURE=<present>,1,E:\pix\world-<present>.wpix` and `VICTORY_D3D_DEBUG=0` (the debug layer off, so the capture is of the frame as it runs).
- `<present>` is a present number in the world at the city save. Read the log's `gfx: presents` near the frame you want, for example the present of the first still.
- E: has 182 GB free and C: 49 GB.
- Read back: the `gfx: PIX capture:` lines (the HRESULT must be `S_OK`) and the file's size.
- If `CaptureNextFrame` fails without PIX attached, the fallback launches through pixtool, with the switch still set so the capture is taken at the present:
  `pixtool launch <exe> --command-line="<args>" --working-directory=<dir> --setenv="VICTORY_PIX_CAPTURE=<present>,1,E:\pix\world.wpix" programmatic-capture`
  The capturer's own strings include "PIX programmatic capture is not supported until the PIX UI has attached to this process" **[V: the DLL's strings]**; it does not apply to `CaptureNextFrame`, which captured with PIX not attached (the swap-chain test).

**The size, before a full capture [I]:**
- A GPU capture holds the contents of what the captured frames use, up to every live resource and heap.
- For us the upper bound is the card in use (9.5–10.7 GB in runs 29 to 38), plus PC memory opened for the card (4.3 GB), plus upload memory (1.6 GB): **up to about 16 GB for one frame**.
- Capture one frame first, read its size, then decide on more.

## 2. The replay reader (`tools\pix`)
- **`build.cmd`** builds `pixrecords.exe` with the VS 2022 build tools and the installed PIX's `include\` and `lib\PixApi.lib`.
  - It generates `pixlite.h` from the installed `PixApi.h`, without its dump-file interfaces, whose types need a newer Agility SDK `d3d12.h` than the Windows SDK's.
  - No Microsoft header text is kept in the repository.
  - At run time: `set PATH=C:\Program Files\Microsoft PIX\2611.19;%PATH%`.
- **`pixrecords <file> list`:** queues, resources (id, kind, name), every ExecuteIndirect call, and the analysis adapters.
  - On the test capture: `<pArgumentBuffer>obj#5</pArgumentBuffer><ArgumentBufferOffset>0</ArgumentBufferOffset>`, MaxCommandCount and the count buffer, and the adapters "NVIDIA GeForce RTX 3080" and "Microsoft Basic Render Driver" **[V]**.
- **`pixrecords <file> dump <adapter> <dir>`:** replays on the named adapter (`"Basic Render"` is WARP, `"RTX"` the card), with the capture's GPU addresses kept (`--no-gpuva` turns that off).
  - For every ExecuteIndirect it writes the argument buffer's bytes just before the call (`q<queue>-e<index>.bin`, listed in `index.tsv`).
  - ExecuteIndirect consumes the replay's own argument buffers by default. `--capture-time-args` makes it consume the ones PIX snapped from the card at capture time.
- **`pixrecords <file> watch <adapter> <resource> <queue> <from> <to> <dir>`:** one buffer's bytes after each event of a range, to find where a word first goes wrong between two calls.
- **`compare.py <dump A> <dump B>`:**
  - the first call whose words differ, with the words;
  - how many calls differ;
  - with `--limit-check 65535`, the first record whose first three words pass a dispatch's bound.
  - The writers' own formulas (lane I2's F24 to F30) are the next check to add once a real record is in hand.
- **Order of use on the capture:**
  1. `dump "RTX"` and `dump "Basic Render"`, then `compare.py`: the first call where the card's records differ from the software renderer's.
  2. `watch` on that buffer from the previous indirect call to it: the event that wrote the word.
- **Run on WARP on the test capture** (above) **[V]**. Not yet run on a game frame, and not on the card (a card job).

## 2b. The commands on `E:\pix\world.wpix`, in order (PowerShell)
The reader built at `ae54972` lives in `native-lanes\e-replay\tools\pix\pixrecords.exe`. It is built; it needs Developer Mode, which is on now. orch's copy (`b3d80b7`) lacks `--window` and watch's index: apply `9f9b78c` and `ae54972`, or use this one.

```powershell
$env:PATH = "C:\Program Files\Microsoft PIX\2611.19;$env:PATH"
$x = 'C:\Claude\Victory 30FPS Playable\native-lanes\e-replay\tools\pix\pixrecords.exe'
$c = 'C:\Claude\Victory 30FPS Playable\native-lanes\e-replay\tools\pix\compare.py'
```
1. **The listing.** No replay; reads the file only:
   `& $x E:\pix\world.wpix list > E:\pix\list.txt`
   Count its `indirect` rows, and look for any `argument buffer (not found)`: a call whose text the reader did not parse.
2. **The software renderer's replay.** WARP, no card; slow on a frame of this size, so run it in the background. The argument buffers before each indirect call, 4 KiB from each call's offset:
   `& $x E:\pix\world.wpix dump "Basic Render" E:\pix\warp`
3. **The card's replay.** A card job (yours, or mine on your word for this one command):
   `& $x E:\pix\world.wpix dump "RTX" E:\pix\card`
4. **The comparison.** The first indirect call whose words differ between the card and the software renderer, and the first record whose first three words pass a dispatch's 65,535:
   `python $c E:\pix\card E:\pix\warp --limit-check 65535`
   `python $c E:\pix\warp E:\pix\card --limit-check 65535`
   The second line is the limit check on WARP's side.
5. **Where the word first goes wrong.** For the call step 4 names (queue Q, event E, buffer B), take P, the event of the previous indirect call on queue Q in `E:\pix\card\index.tsv`. Then the buffer after each event in between, on both, compared:
   `& $x E:\pix\world.wpix watch "Basic Render" B Q P E E:\pix\watch-warp`
   `& $x E:\pix\world.wpix watch "RTX" B Q P E E:\pix\watch-card` (card job)
   `python $c E:\pix\watch-card E:\pix\watch-warp`
   Its first differing "call" is the event after which the card's word first differs.
   - Writes from another queue land between events of Q, so step 4's queue/event order is per queue.
   - A word that differs from WARP's but matches no writer of Q comes from another queue's work: watch that queue's range too.
- **Options:**
  - `--window=0` keeps the whole buffer; mind the disk.
  - `--capture-time-args` makes ExecuteIndirect consume the arguments PIX snapped from the card at capture time, so the rest of the frame replays from the card's own records. The bytes the dump reads are still what the replay's writers computed.
  - `--no-gpuva` stops the replay recreating resources at the capture's GPU addresses.
- **What the replay does not give directly:** the snapped capture-time copies themselves. The card's replay stands in for them, and a difference between the card's replay and its live run would be a replay limit to name.

## 3. What PIX takes of ours
| ours | evidence | verdict |
|---|---|---|
| Heaps opened over PC memory (`OpenExistingHeapFromAddress`) | WARP test: such a heap's flags are 0x421 (SHARED, SHARED_CROSS_ADAPTER, ALLOW_SHADER_ATOMICS), and a cross-adapter buffer placed in it is captured as a placed resource ("the dispatch record, in PC memory", kind 2). The capturer's strings say "Capturing applications that use shared ID3D12Heaps is currently unsupported", yet the capture was written. | **Captured [V]**. Replay not yet tried (Developer Mode) **[I]** |
| Reserved buffers and textures with tile mappings | The capturer tracks `UpdateTileMappings` and the tile mappings of reserved resources (its strings: "UpdateTileMappings called with untracked resource", "Tile mapping references a subresource outside the resource's tiling", "EmitReservedResourceRecreationEvent") | Supported **[I: strings only]** |
| Enhanced barriers | The capturer checks `EnhancedBarriersSupported` | Supported **[I: strings only]** |
| Mesh shaders | `DISPATCHMESH` among the capturer's breadcrumb operations | Supported **[I: strings only]** |
| Five queues | Captures are per queue, and the analysis has a "use a single command queue" option (`PIX_ANALYSIS_FLAG_USE_SINGLE_COMMAND_QUEUE`), so several queues are the default | Supported **[I: the API's flags]** |
| Indirect calls with argument buffers in GPU memory | Captured with their buffer named [V]. The analysis can use "capture-time" (snapped) or "replay-time" argument buffers (`PIX_ANALYSIS_USE_REPLAY_ARGUMENT_BUFFERS`) | Exactly the comparison asked for |
| A frame using about 10 GB of card memory | Unmeasured | One frame first (§1) |

## 4. Two things found on the way (they also hold for orch)
- **gfx's suite fails in parallel on orch itself: 2 runs in 15**, at e-replay, which is orch `21c960d` plus the inert switch.
  - The stops have no text in a plain run (exit 3).
  - With `--nocapture` (the w-r3o tip) they were `tests.rs:702` (`the_game_start_runs_through_our_tables_on_warp`, a retired list's references), `:3023` and `:3307` (`the_worlds_calls_run_through_our_tables_on_warp`, the record a compute pass wrote past the first page).
  - And once, `DXGI_ERROR_DEVICE_RESET` in five tests at once. That was memdir's two tests making a WARP device without `debug_first` (fixed on w-r3o).
- **mem's parallel suite aborts 5 runs in 30 at orch's tip with w-r3o.** See the w-r3o hand-back.
