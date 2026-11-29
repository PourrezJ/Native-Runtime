# Lane I1, round 3l: the output at 2560x1440 with the render kept (D1, your answer (b))

Branch `lane3/i1-output` (from orch; orch `21c960d` merged as `bd6bd3d`). No game runs, no pushes.
Also on this branch:
- the r3k update (`c8ec53c`; read the UPDATE section at the top of i1-r3k-handback.md);
- the dedup fix `3734834`.

## Read first

1. **(b) is built:** `VICTORY_OUTPUT=1440`. The output is 2560x1440 and the render is kept at 2560x1440.
   `VICTORY_OUTPUT_RENDER=game` gives the game's own (a), the render at 1706x960, for comparison. With neither, the
   game is as it is.
2. **A correction to "1.0 as the Series S path already uses".** [verified] The Series S does not set this word to
   1.0.
   - It uses another upscaler kind: 7 instead of 6 (`FUN_1407e93f0`), a different object.
   - Kind 6's scale word (object +0x90) is 1.0 from its constructor (`FUN_1456d9d80`: `+0x90 = 0x3f800000`). Its
     set-up method (vtable +0x48, `FUN_1428f1e70`) stores 2/3 there before every render-size computation.
   - So 1.0 is a value of the game's own object, and the code that reads it (`min(1.0, +0x90)`) is the shipped
     path. But no shipped configuration of kind 6 runs at 1.0.
3. **The mode list cannot do it** [verified]: slot 21's rows are read for their refresh only (X-726 below).
4. **Who writes 3840x2160 into the option block: still open** (section 1). The switch does not depend on it: it acts
   where the game reads the block and where it writes the output size.

## (1) The game: where it decides its output size [verified by decompile on 8089 unless marked]

**The display table.**
- Built by the game's own code, one per output: `FUN_145a38910` (display object `FUN_145a38870`, kept in
  `0x1475ddbf8[output]`).
- Rows are 0x2c bytes: {w, h, refresh numerator, denominator, format byte}.
- Five sizes: 1280x720, 1664x936, 1920x1080, 2560x1440 and 3840x2160, all 60/1 (constants `0x14615c0c0..10f`).
- One format (0x1c), or three (0x1c, 0x18, 0x0a) when `FUN_1455dcdfc(0) == 1`.
- It never asks the television.

**The display option.**
- It lives in the option block at platform `+0xc98`: `FUN_145812a20`, slot 0 of the four 0x6f8-byte profile slots
  (`FUN_145812900`).
- Its display node is at block `+0x1d8` (`FUN_145812b70`):
  - +0x1fc: the refresh (default {60,1}, `FUN_145812bd0`);
  - **+0x204/+0x208: the size (default 0x0, `FUN_1407cc710`)**;
  - +0x1e8 and +0x20c: bytes;
  - +0x210: the frame cap.
- The size is not in the saves: `SettingsProfileSettings` is JSON with hashed keys and holds no 3840 or 2160; nor do
  the other three containers.

**At start.**
1. `FUN_142240da0` → `FUN_1443a4770` → `FUN_1443a47c0`. The settings defaults are `FUN_145eb1c60`: 1920x1080 @ 60 at
   +0x114.
2. Then the callback `FUN_142241f10` → platform vtable `0x146194cc0` +0x98 = `0x145c20270` (`add rcx,0xc98; jmp`) →
   **`FUN_141e0fb30(block, settings)`**.
3. That copies settings +0x114..+0x123 from block +0x204, +0x208, +0x1fc, +0x200 (`vpermilps 0x4e`), then **snaps
   to the table** (`FUN_145c46e90`/`FUN_145c46eb0`). The order: an exact {w, h, format, refresh} match; else the
   same w, h; else the nearest by aspect and \|dw\|+\|dh\|.
4. `FUN_1419f4df0` (from `FUN_145804360`, `FUN_1443a4900`) does `memcpy(0x14a9437b8, settings, 0x1e8)`. Settings
   +0x114 lands on **`0x14a9438cc/d0`, the output size**. Then the device and the window (`FUN_142478440`,
   `CreateWindowExA` from it).
- The outer callback `FUN_145955790` is empty.

**At each settings apply.**
- `FUN_1422434a0(block)` (from `FUN_141d70c40`, `FUN_1422429d0`) reads the block's +0x204/+0x208 raw, not snapped.
- If they differ from `0x14a9438cc`, it calls `FUN_142478130(w, h)`, and `FUN_140d8c3a0(1)` (the size-change notice)
  if the height changed.

**The one writer of the output size after start.**
- `FUN_142478130`: 13 bytes and 3 INT3 (`mov [0x14a9438cc],ecx; mov [0x14a9438d0],edx; ret`).
- Its only WRITE xref; 47 readers: the window, the render size, the UI, the upscaler's output.

**The render size.**
1. `FUN_141de4030(&0x14a9437b8)`: display = +0x114 (= `0x14a9438cc`).
2. `FUN_1407e92f0` → upscaler kind 6 (object `0x147b99040`, vtable `0x146300bf0`): +0x48 `FUN_1428f1e70` stores
   +0x90 = 2/3, and +0x94 = max(`FUN_141fb4300`(), +0x90).
3. +0x50 `0x1407e9440`: render = display × min(1.0, +0x90), floored at 0.2.
4. +0x58 `0x1407e9380`: a second size = display × +0x94.
5. The result goes to `0x1499fecf8/cfc` and the FidelityFX context (`FUN_1428f0710`).

**The upscaler at scale 1.0** [verified for the set-up; the per-frame side inferred]:
- `FUN_1428f0710` passes the render size (`0x1499fecf8`) and the display size (`0x148fdc560`) to the context with no
  equality test.
- So at 1:1 the context is made with input = output = 2560x1440, and its passes run at 2560x1440 in and out: FSR's
  native-AA ratio. They are not skipped; whether the game's per-frame upscale dispatch tests equal sizes is not
  traced.
- Its targets are output-sized, 2560x1440. Its cost is about today's upscale pass at 4/9 of the output pixels, plus
  the 1:1 pass's own work at 2560x1440.
- Jitter: X-642's phase count is trunc(8·(w₂/w₁)²) = 8 at equal sizes.

**"Has a 4K row" checks.**
- `FUN_14231eb10` (`FUN_14501ad20() == 2`) and `FUN_14314e740` (not Series S) look for a {3840, 2160, refresh,
  0x1c/0x15} row in the table.
- They read the table, not the chosen size, so this switch does not change them.

**What stays 3840x2160.**
- `FUN_145b13290` (callers `FUN_144042a90`, `FUN_145b12bb0`) makes two things sized {3840, 2160} by constant
  (`FUN_14538cf10(obj, {3840,2160}, 2)`), whatever the output.
- What they are is **not read**. Every other size found here follows `0x14a9438cc`.

**Open: who writes 3840x2160 into block +0x204.** [time-boxed]
- The default is 0x0, and a 0x0 query would snap to 1280x720. Run 40 logs 3840x2160 (first present and swap chain,
  format 28).
- **Ruled out:**
  - the saves;
  - the outer callback;
  - `FUN_141d70750` (a whole-slot copy);
  - every immediate 0xf00 store;
  - every 3840x2160 byte pattern (only the table, the two checks and `FUN_145b13290`);
  - every function storing both +0x1fc and +0x204.
- **Left:** the slot-copy sources (`FUN_1422437a0`, `FUN_142244bf0`: `+0xf40`/`+0x1638` into `+0x848`), or a write
  through the serialization framework (the node's vtable `0x14655b9d0` holds type getters only).

**How a console ends at a 1440p output:**
- (i) A 1440p television: **not one of them.** The table is fixed, and the mode list is read for refresh only. A
  Series X on a 1440p television still makes a 3840x2160 output and the system shrinks it [inferred from the code].
- (ii) The display option holding 2560x1440: the game's own path, the one the switch takes.
- (iii) A menu option: not traced; it would be (ii).

## (2) Ours: the switch, its words and its sites

`crates/gfx/src/output.rs`. Nothing of ours scales a picture.
- The game makes its targets, presented surface and window at the size it holds.
- Our swap chain is already sized from the presented surface (`present.rs` `make_presenter`), and the stills read
  its rectangle.
- No game address in the tree: the code cites X-726..X-728; the address and the sites are below, for the sites
  folder.

| site, for `scratch\port\sites\gfx.patches.txt` | words written |
|---|---|
| `gfx_output_option 0x1e0fb69 12 ba1dc1752f8da660 inline-call gfx_output_option rdi rsi  # X-727: FUN_141e0fb30's mov al,[rdi+0x1e8]; mov [rsi+0x13c],al (al dead until the next call)` | the replaced byte copy (settings +0x13c = block +0x1e8), then **block +0x204/+0x208** (the option's display size) fitted to the lines **before** the function's `vpermilps` reads it. The snap then finds the 2560x1440 row, so the settings, the start's `memcpy` and the output size hold it. The block holds it too, so a later apply finds them equal: no size-change notice |
| `gfx_output_size 0x2478130 16 1e7e7ab8964ea650 jmp  # X-727: FUN_142478130, the output size's one writer after start` | **`0x14a9438cc/d0`** as the function writes them, fitted. It covers an apply whose block was refilled by a profile-slot copy |
| `gfx_output_scale 0x28f1e78 10 3333fac98df70893 inline-call gfx_output_scale rcx  # X-728: FUN_1428f1e70's mov dword ptr [rcx+0x90],0x3f2aaaab` | **upscaler +0x90**: the game's 2/3 (off, or `VICTORY_OUTPUT_RENDER=game`), else (2/3 × the game's chosen height) / the output height now, at most 1.0. That is **1.0 at 1440**, so render = output = 2560x1440. +0x94 then follows (max with it) |

| for `scratch\port\sites\gfx.sites.txt` |
|---|
| `output_size 0x14a9438cc # X-727: the output size, width then height (gfx_output_size writes it; gfx_output_scale reads the height)` |

- Bytes and hashes are from Ghidra's view of the exe on 8089. The host checks each hash at start and leaves a site
  out on a mismatch.
- With `VICTORY_OUTPUT` unset the three exports do exactly what the replaced code did (a test checks it). The sites
  can stay in.
- **`gfx_output_size` and the `output_size` line go in together.** Without the address, the jump's export stops by
  name and writes nothing, even with the switch off: the game's output size would not be set, and
  `gfx_output_scale` reads the height there.

**Fit rule:**
- An output over N lines becomes N lines with its shape kept (3840x2160 → 2560x1440).
- A smaller choice is kept, with the game's own scale.
- An unset option (0x0) becomes the 16:9 row of N lines, rendered at the output.

**Counters:**
- `gfx: output sizes the game chose fitted …` (its first four lines logged);
- `gfx: render scale words set to keep the render …` (the first logged);
- the arming line `gfx: output: at most N lines; render kept at the game's own output's size`.

### Proposed ledger rows

| id | claim | evidence | status |
|---|---|---|---|
| X-726 | The output's mode list (DXGI output slot 21, X-275/276) is read for each row's refresh only (u32 +8 == 120); width, height and format are never read. The output size does not come from it. | `FUN_142481ca0` decompiled, 8089 | verified |
| X-727 | Output size = the option block's display size (platform +0xc98, block +0x204/+0x208; default 0x0). At start `FUN_141e0fb30` copies it into the settings (+0x114) and snaps it to the game's own table (`FUN_145a38910`: 720p, 936p, 1080p, 1440p, 2160p at 60 Hz, independent of the television). `FUN_1419f4df0`'s memcpy puts it at `0x14a9438cc/d0`. At each apply `FUN_1422434a0` pushes the raw block size through `FUN_142478130`, the one writer after start. Readers: the window, the presented surface, the upscaler output, the UI, the render size. Who first writes 3840x2160 into the block: open. | decompile, 8089; run 40's log (3840x2160) | verified (path); open (the first writer) |
| X-728 | Render size = output × upscaler kind 6's scale word (object +0x90, read as min(1.0, +0x90)). The constructor `FUN_1456d9d80` sets 1.0; the set-up method +0x48 (`FUN_1428f1e70`) stores 2/3 before every render-size computation. Series S uses upscaler kind 7, not this word. At a 1440p output the game's own render is 1706x960. | decompile, 8089 | verified |
| X-729 | `FUN_145b13290` makes two objects of a constant 3840x2160 (`FUN_14538cf10(obj, {3840,2160}, 2)`) whatever the output. | decompile, 8089 | verified (size); open (what they are) |

## Tests [verified]

- **`output::tests::the_output_is_fitted_to_its_lines_and_the_render_kept_through_the_sites`:**
  - the fit and scale rules: (b) 1.0, a between output, at most 1.0, (a), off, an unset option, a smaller own
    choice;
  - the three exports found by their site names in the crate's exports;
  - `gfx_output_option` on a block and settings as the start's read sees them: off, the byte copy only; on, 3840x2160
    → 2560x1440;
  - `gfx_output_size` called as the jump reaches it: [2560, 1440];
  - `gfx_output_scale` at that output: 1.0; with `game`: 2/3;
  - off: both as the game's own code.
- **Mutation checks**, each failing:
  - the option site leaving the block: (90, 3840, 2160) where (90, 2560, 1440) is expected;
  - the scale never kept: 0.6666667 where 1.0 is expected.
- **The present path** is size-generic and already tested through queue slot 32
  (`the_game_start_runs_through_our_tables_on_warp`): the swap chain and its shown size are the surface's, and a
  still reads back at the shown size. There is no second presenter test: the presenter is one per process.

**Suites** (`--profile diag --offline -j 2`, idle priority, CARD-RUN absent):
- at `6a50999`, gfx ×5: `ok. 85 passed; 9 ignored` in all five;
- at `d819b0a`, gfx ×5: `ok. 85 passed` in four. One ended in orch's world-test abort: the same three tests never
  reported (section at the end), the fault orch `21c960d` shows by itself;
- host: `ok. 34 passed` and `ok. 12 passed` at both.
- xlate is not rerun: nothing under crates/xlate or crates/shader changed.

## What a run should show (`VICTORY_OUTPUT=1440`, the three sites and the address added)

| row | today | (b), default | (a), `VICTORY_OUTPUT_RENDER=game` |
|---|---|---|---|
| `host: site gfx_output_… does not match` | (none) | **must be absent** for all three | same |
| `gfx: output: display option 3840x2160 fitted to 2560x1440 (VICTORY_OUTPUT)` | (none) | once, at start | once |
| `gfx: output: render scale 1 (the game's 0.6666667)` | (none) | once | absent |
| `gfx: first present: … surface` and `gfx: swap chain` | 3840x2160 | **2560x1440** | 2560x1440 |
| the render targets (the 2560x1440 ones, formats 19 and 45 among them) | 2560x1440 | **2560x1440** | 1706x960 |
| the stills | 3840x2160 | 2560x1440 | 2560x1440 |
| "card held by the game's resources" | 4,317 MB | falls by 5/9 of every output-sized resource | also 5/9 of every render-sized one |
| card in use against budget | over | read it | read it |

- **Card memory:** the split of the 4,317 MB between output-, render- and fixed-sized resources is not counted
  here, so no MB figure is given.
  - run40.textures.tsv is the streamed-texture census. Its only 3840x2160 rows are three processor-mapped format-61
    (R8) planes, the Bink video planes (stream layout.rs: one 3840x2160 R8 plane and two 1920x1080), which stay that
    size.
  - The game's targets are not in it: they are "the game's resources", 4,351 MB at run 40's last totals line, and
    `gfx: allocation of dim 3 3840x2160 … format 28 … 33423360 bytes` lines name some of them.
  - So the run's own drop in that row is the measure.
- The R32G8X24 3840x2160 ×3 and the 31 MB 4K targets, if output-sized, become 2560x1440 (31 MB → about 14 MB each).
  Any that stay 3840x2160 are X-729's or not yet traced: name them from that run's textures.tsv.
- **Read also:**
  - the window size;
  - the HUD's size and place (the UI reads the output size);
  - the upscaler's pass times at 1:1 (passes.tsv) against today's;
  - unset `VICTORY_OUTPUT` giving today's numbers exactly.

## A fault in orch, not this round's: the gfx suite aborts 4 runs in 6 on orch `21c960d` itself

- Built and run in a scratch worktree of orch alone. The same three tests never report in every failing run:
  `the_worlds_calls_run_through_our_tables_on_warp`, `waits_and_writes_keep_the_consoles_order_on_warp` and
  `watch::tests::the_card_copies_a_card_buffers_bytes_at_the_use_on_warp`.
- The world test's states case 7 panics at tests.rs:3281 ("dispatched from the record the compute pass wrote past
  the first page", [800, 0, 0, 0] against [3000..3003]), and the panic hook stops the process (exit 3).
- Each passes alone.
- 309cf11 passed 7 of 8 (its one failure was the shorts flake that `3734834` fixes), so this came with a later orch
  commit; F30 `431501e` (the indirect records' copies) is the likely one. **Not bisected.**
- On this branch it struck 3 of 5 at `4cced46`, 0 of 5 at `6a50999` and 1 of 5 at `d819b0a`. Nothing in this branch touches that
  case: read the varying counts as its timing.

## Commits (`lane3/i1-output`, on orch `21c960d`)

| commit | what |
|---|---|
| `3734834` | contract dedup keyed by a per-layout number (the shorts flake) |
| `4cced46` | slot_entries in every build (superseded by orch `21c960d`; the merge keeps yours) |
| `bd6bd3d` | orch `21c960d` merged |
| `c8ec53c` | slot truth: bounded stores, arming line, the at-the-card leg in the stall report, three verdict rows (r3k update) |
| `6a50999` | `VICTORY_OUTPUT` / `VICTORY_OUTPUT_RENDER` (`output.rs`), three site exports, `views::site` made crate-visible |
| `d819b0a` | slot truth: the tag sealed (a freed slot's link no longer leaves a live-looking tag; r3k update) |
