# Lane I1, round 3: table entries nobody wrote, views at addresses with no texture

Branch `lane3/i1-entries` (worktree `native-lanes\c-gfx`), from orch 5710231, orch 79a0973 merged in.
No questions are open. Nothing was pushed. No game or card runs were made.

**Headline: every compute pipeline made through slot 67 (all of the game's compute pipelines in lanes1, 2,689 calls)
ran the next program in the store, not its own.**
- The game's slot-67 description names its program's code at +0x28 (address) and +0x30 (bytes); that is what the
  console's driver builds from. gfx built from the store record id at +0x58.
- In lanes1, in **6 of 6** logged descriptions the code's size is that of the store program **one row before** the
  record id's own, never its own.
- The two tables in lanes1's trace dumps hold **exactly** the layouts of those earlier programs:
  - pipeline 130 (`5e4fceab…` Blend8), table [tex2d SRV, tex3d UAV, CBV, CBV] = `0543986b…`
    BakeColorGradingAdjustment, the row before;
  - pipeline 302 (`0543986b…`), table [raw SRV, tex1d UAV, 16-byte CBV] = `343a7798…` BakeLUT_2DBezier_2Segment,
    the row before that.
- **Fixed in `b94fdad`**: the program is found by its code bytes. This is the cause of Task 1's short tables, and
  likely of compute "other kind/access/dimension/short" counts generally.
- It may bear on lane I2's runaway compute passes (776, 777, 794): a program run on another program's table.
- Slot 57 (graphics cached pipelines, record ids at +0x138) has the same shape and was **not** checked: a follow-up.

| commit | what |
|---|---|
| `fc9d9b7` | gfx: texture views made at an address before their texture are made again once it is there (pending.rs); the unwritten-entry line names the table's written extent and laps |
| `0edee45` | merge of `orch` 8ffc4a9 (passes.rs), no conflicts |
| `b94fdad` | gfx: slot 67 builds the compute pipeline from the program whose code its description names, not the record id's; tests for slot 71 through the draw's walk and for slot 67's code lookup; pending.rs locks only at marked slots |
| `b079d21` | merge of `orch` 79a0973 (lanes W, S, I2 round 3, and my `fc9d9b7` applied as 8cda035): pending.rs and tests.rs conflicts taken from this branch, orch's side of each being the earlier copy |

Tests at `b079d21` (`--profile diag --offline -j 6`, idle priority): gfx, three runs, each
`test result: ok. 50 passed; 0 failed; 7 ignored`. `cargo build --profile diag -p app` finished. [verified]

Mutation checks [verified]:
- With the keep in `dev_view_at` removed, `the_game_start_runs_through_our_tables_on_warp` fails at "no texture
  there: a null view, kept".
- With the `remake_pending` call in `fill_holes` removed, `the_worlds_calls_run_through_our_tables_on_warp` fails at
  "the draw's walk made it again over the texture now there".

Not covered by a test: `dev_cached_compute` choosing the code's program over the record's. The test covers the
lookup `desc_layout`, not the choice in the slot.

---

## Task 1: who writes descriptors into the view table, and whether gfx sees each

### Every writer, from the exe

The six inline copies (X-241) do not test the device byte. Every other writer found tests device byte +0x18
(`cmp byte ptr [reg+18h],0` right after loading the device pointer `[0x148759d00]`). With the byte clear the game
writes a console record itself. With the byte set it calls slot 17 (CBV) or slot 24 (CopyDescriptorsSimple).
gfx sets the byte at device creation (`lib.rs`, `*(o + 0x18) = 1`, X-112/X-253).

How the list was built:
- xscan `--refs 0x148759d00:8`: 86 references in 48 functions.
- Of those, the sites whose next 8 instructions test byte +0x18: **11 sites**, the count ledger X-254 gives
  ("6 choose raw 16-byte CBV vs slot 17, 5 choose a raw 32-byte copy vs slot 24").
- xscan `--refs` on the descriptor size `[0x1475e7000]` and the per-kind default records `0x1475e7540..0x1475e75a0`.
  Every function that steps descriptor slots by that size, or copies a default record, is accounted for below.

| path | function (exe) | how it writes | gfx sees it? |
|---|---|---|---|
| ring table fill, graphics | `FUN_144d9efd0` (from `FUN_140032130`, `FUN_14248c2a0`; X-585) | 3 inline 32-byte copies, ungated | yes: patched sites `gfx_copy_a1..a3` → `copy_record` (game memory copy + host copy + publish) |
| ring table fill, compute | `FUN_144eec8e0` (from `FUN_14248c6b0`) | 3 inline copies, ungated | yes: patched `gfx_copy_b1..b3` |
| shared-block fill (X-683) | `FUN_144fd29e0` → `FUN_144fd2b50` (views), `FUN_144fd2c60` (UAVs), `FUN_144fd2bf0` (samplers) | 32-byte copy at block + `((code>>16)&0x3ff)*[0x1475e7000]`, **gated** | yes: slot 24 |
| constant-buffer views | `FUN_144d9f510`, `FUN_144da8e70` (X-569, X-576) and the other gated readers that choose slot 17 (which of the 11 are CBV and which copy was not split here) | raw `{VA \| 1<<52, …}` record, **gated** | yes: slot 17 |
| view-at-address into a scratch record, then into the table | `FUN_144e31bb0` (slot 70 into `[0x1475e75a0 + i]`, then the copy) | gated copy | yes: slot 70, then slot 24 |
| default record into a view object | `FUN_14555eb70` | gated copy | yes: slot 24 |
| per-object slot copy with heap type 1 | `FUN_144ecc830` (flag 1: device +0xc0 with dst `[0x1475e7010]+src`; flag 0: `clwb` cache-line write-back only, no store) | device call only | yes: slot 24 |
| other gated readers | 0x14006dc20, 0x142478440, `FUN_144eeccb0` | gated | yes: slot 17 or 24 |
| device view makers | slots 17, 18, 19, 70, 71 straight into a table handle | API | yes |

Slot 24 drops nothing silently: `dest()` counts and logs any handle outside our heaps and the view table.
lanes1 has **0** such lines, **0** "descriptor copy outside the view table" and **0** copies from never-written
sources. [verified]

**Not proved:** a raw store into the table that neither steps by `[0x1475e7000]` nor copies a default record
(a fixed 0x20 stride, for example) would be missed by this search. Ledger X-258 already says completeness needs a
write watch over the view heap. **The run that proves it:** a write watch (guard pages or a hardware data
breakpoint) on one ring chunk and one shared block, listing every writing instruction address. Pass: only the six
patched sites, plus `copy_record`'s own store. Still unread: `FUN_144ecc510` (the other branch of
`FUN_14555eb70`).

### The tables in lanes1's trace dumps

`gfx: trace:` lines name the list, the pipeline and who bound each table. Every contract line with an entry number
(there are three such tables; the log keeps 64 lines a kind) was grouped by (pipeline, table):

| pipeline (program) | table, handle | entries with a view of their own (another kind/access/dimension) | entries never written | the game's words at the unwritten ones |
|---|---|---|---|---|
| 130 `5e4fceab…` `postfx_lut:CS_LUT3DBlend8WithBaseLayer` | p1 = 0x3258f340 (ring slot 749,466) | 0, 1, 2, 3 | 4–17 | floats (6500, 2500, 40000, 0.25/0.4/0.6/0.75), then host heap, stack and image pointers |
| 302 `0543986b…` | p1 | 0, 1, 2 | 3 | -1.0, 1.0, 0, 0, 0, 1/6, 1/3, 0.5 |
| 117 `0d91418a…` | p0 | 8 | 101, 103, 105, 107 | zeros |

In every case **the written entries are a prefix and the unwritten ones the tail**.

Pipeline 130, the game half:
- The kit dxc dump of container 24741 gives `rootsig_layout` slot 1 as 18 entries at `table_offset_dwords` 0..136.
- The program reads s[10:11] = (user dword 5, 0), the compute place of parameter 1 (Task E), at byte offsets
  0x0, 0x20, 0x40, 0x60, 0x80, 0xe0, 0x140, 0x180, 0x1a0 (9 Texture3D SRVs), 0x200 (the Texture3D UAV) and 0x220
  (the CBV, loaded first).
- These are entries 0, 1, 2, 3, 4, 7, 10, 12, 13, 16 and 17: **exactly lane D's `.bind`**, so the numbering is right.
- All the loads come before any branch except the thread-range test, so the console program reads every one of them.

Root signature 72f5f24fe09d0991:
- It is the root signature of **209 compute pipelines** (lanes1.pipelines.tsv). Its p1 (10 ranges, t243/t240/t236,
  u23–u28, t23 space 1001) describes none of them in particular.
- The console reads by the program's compiled offsets and ignores the declared ranges. A table is a 32-bit address
  in one user dword.

Reading: the game laid out each table for another program than the one gfx built, with the pass's constants cut
right behind it.
- Entries 0–3 of pipeline 130 hold [2D-texture SRV, UAV in layout 3, buffer, buffer] = `0543986b…`'s table 1.
- Pipeline 302's entries 0–2 hold [buffer, 1D texture, 16-byte buffer] = `343a7798…`'s table 1 (raw SRV, tex1d UAV,
  CBV reach 16).
- Both are the store program one row before the record id's (index.tsv rows 1726/1727 and 1725/1726). See the
  headline.
- Two instruments limit this reading:
  - "The game's words there": only `copy_record` writes game memory. Gated writers go through slots 17/24, which do
    not, so non-descriptor bytes there do not by themselves prove that nothing wrote the slot.
  - `was_written`: it is per host slot and never cleared, so entries 0–3 may be left over from an earlier lap of the
    same game chunk (`holds_own` does show that the host slot was last written by this game slot).

What does prove "nothing gfx sees wrote entries 4–17": a gated write marks the host slot written (slot 24 →
`Shown` → `publish` → `mark`), and these host slots have never been marked.

**Settled on paper: the program gfx built for these pipelines is not the one the game laid the table out for**
(slot 67, headline; fixed in `b94fdad`).

The run that proves it:
- `gfx: slot 67 answered from the program whose code the description names` should be about 2,689;
- `gfx: slot 67 descriptions whose record id (+0x58) names another program than their code` should be about the
  same;
- `WENT ON gfx: slot 67 descriptions whose code matches no store program` should be 0. It counts both a code the
  game patched after loading and a code address the processor cannot read.
- The compute ENTRY_UNWRITTEN and other-kind lines should fall.

`fc9d9b7` also gives each "never put a view in" line the table's written extent and laps:
- The "never put a view in" line now ends with
  `entries with a view of their own (entry@present written): [...], present now N`. It covers the table's first
  `n` entries, n being the program's table size, at most 32.
- If the listed entries were written this present and then stop, the game laid out a short table. The next check is
  then how pipeline 130's game object maps to digest `5e4fceab…` (the program bytes at slot 86/88).
- If they were written at older presents, nothing filled the table this lap.

Read in the run: the remaining `gfx: contract: a table entry the program reads that gfx never put a view in` lines.
The list also shows gfx's own null fills (R9's `fill_null` writes through `publish`), stamped at the draw's present.

---

## Task 2: texture views at an address with no texture there (slots 70, 71)

### The three kinds in lanes1 (39,513 lines, each logged with its home)

| kind | count | home at the address |
|---|---|---|
| at address 0 | 20,749 | none |
| inside a buffer home (the streaming window or a pool buffer; offset ~3.6 GB) | 14,551 | a buffer, at an offset |
| inside another texture's home | 4,213 | a 2D texture, at offset 4 KiB..135 KiB |

Of the 18,764 not at address 0: 9,844 addresses come once, and 3,300 addresses come again (the game makes the view
again at the same address).

### What the game expects

- Kit header `d3d12_xs.h`, `D3D12Device_Function_Table`: slot 70 is `CreatePlacedRawShaderResourceViewX(pDevice,
  const D3D12_RESOURCE_DESC* pResourceDesc, const D3D12XBOX_SHADER_RESOURCE_VIEW_DESC* pDesc,
  D3D12_CPU_DESCRIPTOR_HANDLE DestDescriptor)`. Slot 71 is `CreatePlacedRawUnorderedAccessViewX`, of the same form.
  The view names a GPU address (+0x28 of the description, X-335) and a description of what lies there. No resource
  object is involved.
- The console driver `xgs12_10.dll` `D3d12Device_CreatePlacedRawShaderResourceViewX` (0x180073b10) copies the
  description, remaps the deprecated D24 formats (0x2c..0x2f → 0x13..0x16), and builds the record with
  `D3dDevice_CreateFastBufferView` or the texture path, from the address and the description alone.
- So the console's descriptor is the address. The GPU reads whatever the pages there hold when the program runs.
  A view made before stream's pages arrive reads the texture once they do. Address 0 reads nothing on the console
  either (agreed with lane E).

### What Direct3D 12 expects

- *ID3D12Device::CreateShaderResourceView*: "A null pResource is used to initialize a null descriptor, which
  guarantees D3D11-like null binding behavior (reading 0s, writes are discarded), but must have a valid pDesc in order
  to determine the descriptor type."
- A descriptor names a resource when it is made. Nothing makes a null descriptor real later: only a new view or
  copy at the slot does.
- *Root Signature Version 1.1*: with DESCRIPTORS_VOLATILE, the descriptors a table points at may change until the
  list is submitted, but not while it is in flight. roots.rs sets DESCRIPTORS_VOLATILE on the game's ranges (seen in
  two lines; the conditions around them were not read). On the engine path the programs index the heap through the
  slot table, not a descriptor table.

### The mismatch, and the fix (`fc9d9b7`)

Before: `dev_view_at` / `dev_uav_at` made a null view, and it stayed null for ever, unless the game made the view
again (3,300 addresses do). Stream making the texture later did not reach the view.

Fix, by class, at the one place every draw's table entries pass:
- **`pending.rs`** keeps each texture view made null at a non-zero address with no texture there: the resource
  description, the 48 view bytes and SRV or UAV.
  - Every view maker starts in `views::set_twin(game, None)`; that forgets what was kept at the slot.
  - Every descriptor copy passes `views::carry_twin`; that carries it.
- **engine.rs `fill_holes`** (before every engine draw, over every entry the program reads) calls
  `remake_pending(game, now)`.
  - Once a present per entry, it checks whether a texture's home now starts at the address (offset 0, same
    dimension). If so, it calls slot 70/71 again over it.
  - A bit per game slot (2^22 bits, set where a view was ever kept, never cleared) keeps the walk, the view makers
    and the copies off the lock where nothing was kept. A false hit (aliasing, or a slot kept once and written since)
    costs one locked lookup. This was not measured.
- Counters:
  - "gfx: texture views made null at an address with no texture yet, kept to be made again (slots 70, 71)"
  - "gfx: texture views made again over the texture now at their address (null until it was there)"
- Test (in `the_game_start_runs_through_our_tables_on_warp`):
  1. slot 70 with no home: a null view, kept;
  2. a slot-24 copy into the ring carries it;
  3. no texture: left null;
  4. a texture home set at the address: not checked again in the same present, made over the texture at the next
     present;
  5. a slot-18 view at the source slot forgets it.

Limits, named:
- The 14,551 inside the streaming window become real only when stream makes a texture at that address. Stream is
  told at the view (`tell_gpu_use` → lane W's `on_gpu_use`). Whether and when it makes the texture is lane W's.
- The 4,213 inside another texture's home stay null unless a texture of their own appears there. They are textures
  placed inside a bigger texture's memory (console aliasing), a separate class not fixed here.
- A remade view in a persistent slot (outside the ring) that a submitted list still reads changes under it: null or
  real, both legal reads. The game's own writes to its slots do the same.
- The remake runs only on the engine path (`fill_holes`).

The run: the two new counters (made again above 0 in the world) against
`gfx: texture views at an address with no texture there (null views: skip mode)`, and the stills for textures that
were black or missing at the door.

---

## Task 3: device slots 9–19, 70, 71 — game expectation against Direct3D 12

The slot numbers are the kit's `D3D12Device_Function_Table` order plus the 7 IUnknown/private-data slots.
Call counts are from lanes1.calls.tsv (call sites, calls).

What was read:
- **15 and 70**: the console driver (8092), the exe and the header.
- **9, 14, 16, 17, 18, 19, 71**: the header, the game's call counts and gfx's code only. The console driver's
  bodies for these were not read, so "none seen" there is not validated.
- **Handles**: the heap's GetCPUDescriptorHandleForHeapStart and GetGPUDescriptorHandleForHeapStart (heap slots 9 and
  10) answer the view table's own address. Checked by the start test: "the game int3s unless the heap starts at its
  address".

| slot | console method (kit header) | game's use | gfx answer | Direct3D 12 rule | mismatch |
|---|---|---|---|---|---|
| 9 | CreateCommandAllocator(type, riid, out) | 5 sites, 450 calls | `dev_create_allocator` | standard | none seen |
| 10 | CreateGraphicsPipelineState | **never called** | not answered | — | none (the game uses slot 86 streams) |
| 11 | CreateComputePipelineState | never called | not answered | — | none |
| 12 | CreateCommandList | never called (the game uses slot 73 CreateCommandListX) | not answered | — | none |
| 13 | CheckFeatureSupport | never called | not answered | — | none |
| 14 | CreateDescriptorHeap(desc, riid, out); console `CDescriptorHeap::CreateDescriptorHeap` | 3 sites, 16 calls | `dev_create_heap`; the big view table is the game's own memory placed as a heap (X-231) | CPU/GPU handle starts from the heap | none seen; handles map by `in_heaps` / the ring |
| 15 | GetDescriptorHandleIncrementSize(type) | 10 sites, 23 calls | 0x20, 0x20, 0x20, 0x8, 0x20 for types 0–4 | "Returns the size of the handle increment for the given type of descriptor heap, including any necessary padding." | The console driver (0x180099c70) answers **0x20, 0x10, 0x70, 0x80, 0x10**. Type 0 equals the console's and is the only one the game keeps (stored at `[0x1475e7000]`, 0x142478e4c). Types 1–3 are asked once at 0x142478e5f..e83 and their results overwritten by the next call (not stored) [verified: disassembly]; type 4's result (0x142478e9a) is past where xscan decodes (`(bad)` at 0x142478e9d), not read. |
| 16 | CreateRootSignature(node, blob, size, riid, out) | 1 site, 89 calls | `dev_create_root_signature`; place map by blob (Task E) | standard | the place map was the mismatch, fixed in Task E |
| 17 | CreateConstantBufferView(desc, dest) | 6 sites, 100,932 calls (and every gated raw-CBV writer) | raw buffer view over the home, remainder table (lane D) | CBV sizes are 256-aligned on the PC; the console's are 16 | handled by the raw view and remainder (agreed earlier); no new mismatch |
| 18 | CreateShaderResourceView(res, desc, dest) | 1 site, 7,582 calls | `dev_create_srv` | null pResource: a null descriptor reading 0s | none seen |
| 19 | CreateUnorderedAccessView(res, counter, desc, dest) | 1 site, 1,988 calls | `dev_create_uav` | standard | none seen |
| 70 | CreatePlacedRawShaderResourceViewX(resDesc, xdesc + address, dest) | 6 sites, 254,233 calls | `dev_view_at` | no Direct3D 12 counterpart; made as a view over the address's home | **a null view never made real later: fixed (Task 2)** |
| 71 | CreatePlacedRawUnorderedAccessViewX | 2 sites, 64 calls | `dev_uav_at` | as 70 | as 70, fixed |

Also on the list path: slot 24 CopyDescriptorsSimple. *ID3D12Device::CopyDescriptorsSimple*: "The
SrcDescriptorRangeStart parameter must be in a non shader-visible descriptor heap." gfx copies from the mirror
(`D3D12_DESCRIPTOR_HEAP_FLAG_NONE`) into the shader-visible heap in `publish`, so this rule holds.

*Descriptors Overview* (Tier 3, the 3080): "there's no restriction on this, provided that uninitialized descriptors
are never accessed". `fill_holes` gives every entry a program reads a null view of its own, so no uninitialized
descriptor is read.

---

## For the orchestrator's next run (nothing here was run)

Read:
1. the unwritten-entry lines for pipelines 130 and 302 with the new `entry@present` list (Task 1's open question);
2. the two pending counters against the 39,513;
3. `gfx: a descriptor handle outside our heaps` (expected 0).

Follow-ups:
- slot 57 (graphics cached pipelines): the same check of its record ids at +0x138 against the code its description
  names;
- the 4,213 views inside another texture's home (aliasing);
- the write-watch run that closes Task 1's proof.
