# Lane I1 hand-back: the truth instruments

Branch `lane2/i1-trace` in `C:\Claude\Victory 30FPS Playable\native-lanes\c-gfx`, on top of `orch` 708f2c7
(`git merge orch`: already in, orch had not moved).

| Commit | What |
|---|---|
| `dedb2f2` | gfx, host: a per-list call trace, root arguments kept across a root-signature change as the console keeps them, a truthful contract check, the verdict table |
| `22406ed` | gfx, host: carried root arguments are part of a draw's checked shape; the verdict is also written at every stop, crash and stall |

Each statement is marked **[verified]** (read by me in the source named: code, exe, driver, test output) or
**[inferred]** (one reading, or a conclusion not checked against a run).

## Test result lines (judged by the result line only)

`cargo build --profile diag -p app --offline -j 6`: Finished, no new warnings in the changed files. [verified]

`cargo test --profile diag -p gfx --offline -j 6`, three runs at `22406ed` (orch still 708f2c7):
```
test result: ok. 40 passed; 0 failed; 7 ignored; 0 measured; 0 filtered out; finished in 0.91s
test result: ok. 40 passed; 0 failed; 7 ignored; 0 measured; 0 filtered out; finished in 0.92s
test result: ok. 40 passed; 0 failed; 7 ignored; 0 measured; 0 filtered out; finished in 0.88s
```
(the second line of each run is the doc-test target, `ok. 0 passed`). 36 before; the 4 new: `trace::a_ring_keeps_the_last_calls_and_a_reset_clears_it`,
`engine::list_state_tests::a_root_signature_change_keeps_every_root_argument_and_marks_them`,
`engine::list_state_tests::binds_before_the_first_signature_are_carried_and_a_reset_clears_all`,
`engine::contract::every_contract_kind_is_a_verdict_row`. The WARP test `the_worlds_calls_run_through_our_tables_on_warp` gained
the off-ring and carried cases (below) and passed. [verified]

`cargo test --profile diag -p host --offline -j 6`: `ok. 34 passed` (was 33; new: `verdict::a_hit_row_shows_its_count_and_an_unhit_one_zero_beside_its_path`), and the other
targets ok. [verified]

No game run, no card. Nothing here was tried in the game.

## Task A: the per-list call trace

New `crates\gfx\src\trace.rs`. `note(list, what, a, b, c)`, `dump(list, why)`; a ring of 256 per game list in the list's
`Pre` (field `trace`), a `Mutex<VecDeque>` per list (no lock shared between lists). Every function returns at once
when `!cfg!(debug_assertions)`: nothing is recorded or allocated in release. [verified: code]

Kinds: root signature (compute/graphics, the object and gfx's `root_key` of it), table (parameter, game handle), root
constants (parameter, offset, count, first four words), root view (parameter, CBV/SRV/UAV, address), pipeline set (gfx's
number, object), draw / indexed draw (counts), dispatch (groups; a DispatchX with flags adds a line with its thread counts
and flags before the dispatch's own line), mesh dispatch, ExecuteIndirect (shape, max), reset (clears the ring first).

Dumps: one line per call, oldest first, lines `gfx: trace:   <i>: ...` under a header naming the list and why.
- Contract: `Ctx::fail` dumps the list's ring the first time each kind fails for a pipeline (key: layout, kind), at most
  60 dumps a run. The list reaches the check as `ListState::list`, set in `engine_apply`. [verified: code]
- Stalls: the stall report's "not finished by the card" lines now dump every game list of that submission (stamps.rs
  slots keep the submission's game lists). `try_lock` only, as the stall reporter requires. [verified: code]
  Assumption [inferred]: the game list objects kept in a stamp slot are still alive at the stall (the game does not
  release a list it has in flight); a released one would be read after free.
  Limit [inferred]: only timed submissions are named there (`stamps` slots); an untimed one ("submissions not
  timed") names no list, so no trace. And a list reset since (a spare PC list taken at reset) shows its new recording.

## Task B: what a root-signature change does to what is bound

1. **Kit header** `d3d12_xs.h` lines 18749-18755 and 20074-20084: `SetComputeRootSignature(pCommandList, pRootSignature)`,
   `SetGraphicsRootSignature(...)`, plain forwards to the function table, no comment on root arguments. [verified]
2. **Console driver** (xgs12_10.dll on 8092): [verified: decompiles]
   - `D3d12GraphicsCommandList_SetComputeRootSignature` 0x180039c60: list+0x630 = signature; `memcpy(list+0x344,
     sig[+0x18], [sig+0x20])` (the signature's per-parameter place words); a field in list+0x6ac; then
     `SetDynamicResourcesToShaderInputs` 0x18003a920, which writes only the two heap bases at the signature's places.
   - `..._SetGraphicsRootSignature` 0x180039de0: the same with list+0x628, `memcpy(list+0x144, sig[+0x10], ...)`.
   - The binds: `..._SetComputeRootDescriptorTable` 0x180045240, `...Root32BitConstants` 0x180045110,
     `...RootConstantBufferView` 0x1800451c0 each write a packet whose header is `list+0x344[parameter]` (the place
     the signature current at the bind gives it) followed by the value. No root-argument store keyed by parameter.
   - The compute-only list: `D3d12XboxComputeCommandList_SetComputeRootSignature` 0x1800213b0 and
     `CComputeCommandList::WriteComputeDataToRootSignatureVirtualizedSpace` 0x18001f8a0: places under 16 are
     SET_SH_REG packets (header 0xc0007602, register 0x240 + place: COMPUTE_USER_DATA), the rest a spill table in the
     list object. Hardware registers and the spill keep their value until written again.
   - **The console's rule:** a root-signature set clears no root argument. Values live at places, not parameters; the
     new signature's parameter p reads whatever was last written at its place, whichever parameter wrote it.
   - Where the places come from [verified: decompiles]: `D3d12Device_CreateRootSignatureInner` 0x180074d60 takes the
     serialized description (+4 parameter count, +8 parameters of 12 bytes, +0xc static samplers of 0x34) and calls
     `CRootSignature::Initialize` 0x180074f80. That copies the parameters, sets the 128 graphics place bytes at sig+0x24
     and the 128 compute place bytes at sig+0xa4 to 0xff, and calls `CompileSCRootSignature` 0x180074b90 twice (graphics,
     then compute), which calls the imports `XBSC_CompileRootSignature` and `XBSC_GetCompiledRootSignature` and copies the
     compiler's 128 bytes into sig+0x24 (or +0xa4). Then per parameter i it builds the header words: graphics sig+0x10[i]
     from byte sig+0x24[i] (under 0x20: `(b | 0x10003740 or 0x10003840) * 4`, else `b*4 + 0x380`; +0x10000 for root
     CBV/SRV/UAV, types 2-4), compute sig+0x18[i] from sig+0xa4[i] (under 0x10: `(b | 0x10003940) * 4`, else a spill
     offset 0x700 or 0x1c0 + b*4; other forms for a visibility other than all). So each parameter's place is the shader
     compiler's choice, made in `xbsc_xs.dll`, which is not served on 8092.
   - **Not read: the compiler's rule.** So whether two of the game's signatures put a parameter at the same place is
     unknown, and `ListState` cannot be keyed by place yet. The compiler is on disk with symbols:
     `C:\Claude\tools\gdkx\2026.10\re\compiler\xbsc_xs.dll` and `.pdb` (also under `GXDK\bin\Scarlett`). Reading its
     `XBSC_CompileRootSignature`, or calling it offline over each of the game's serialized signatures if it loads on the
     PC, would give the exact place maps.
3. **The game's binders** (exe on 8089): [verified: decompiles; ledger X-230, X-466, X-683 agree]
   - Graphics flush `FUN_140032520`: when the pipeline changes (ctx+0x12330 against ctx+0x123b0) it calls
     SetPipelineState (vtable +200, slot 25) and **always** SetGraphicsRootSignature (+0x110, slot 34) with the
     pipeline record's signature (+0x80), no comparison with the last one, then ORs 0x7000010000 (or 0x7000210000)
     into the mask passed to `FUN_140032130`.
   - `FUN_140032130(ctx, mask)`: for each of the record's 4 table slots (parameter byte, 0xff none): if its dirty bits
     (`mask >> i & 0x1011`) are clear and a table is cached, it is re-sent only when bit 16 is set (which the flush sets at
     every pipeline change); otherwise the preset (X-683) or a new ring table, filled by `FUN_144d9efc0` **before** the
     bind. Bits 36/37/38 re-send every root view of both groups (+0x58/0x59, +0x5a/0x5b) and the root constants
     (+0x56/0x57). A table slot whose layout has 0 entries is never bound. **So after every graphics signature set the
     game binds every parameter its record names.**
   - Compute flush `FUN_14248c2a0` (direct list): SetPipelineState when the pipeline changes (and it then clears the
     graphics cache ctx+0x123b0 and sets the graphics mask ctx+0x12520 = 0x3fffffdffff); SetComputeRootSignature
     (+0x108, slot 33) **only when the signature differs** from the cached ctx+0x32150, then ORs 0x70 into byte
     ctx+0x1252c (bits 36-38: root views and constants re-sent). Tables are re-sent only when dirty, uncached, or with bit
     17 of the compute mask, which comes from the pending mask ctx+0x20 through the 16-byte constant at 0x14615c3a0
     (graphics half 0x3fffffdffff, compute half 0x372_0002_f0ff). **So a compute signature change does not by itself re-send
     the cached tables.** Who sets bit 17 in ctx+0x20 is not read.
   - `FUN_14248c6b0` (the other context, mask at ctx+0x20): its signature change (ctx+0x31cd0 against record+0x118)
     ORs 0x70 into byte ctx+0x24, bits 36-38 of that mask: root views and constants re-sent; tables as in
     `FUN_14248c2a0` (dirty, uncached or bit 17). [verified: the whole decompile read]
   - The dispatch `FUN_140056a20` and its two siblings `FUN_14248ca90`, `FUN_14248cbe0` call the compute flush and then
     mark the graphics mask 0x700000f0ff dirty: the game treats a compute bind on a direct list as disturbing the
     graphics side (gfx keeps the two apart, as Direct3D 12 does; harmless). [verified: code; meaning inferred]
4. **Superseded by Task E (below):** gfx now keeps root arguments by place, and the "carried" marking below is gone.
   **What gfx did after Task B** (engine.rs `ListState`): nothing is dropped at a signature change (the console's rule; the
   PC's rule, every argument stale, would be wrong here). `signature(s)` records the title signature per side; when it
   changes, every argument bound before is marked carried (`since` bits, per parameter); a bind marks its parameter.
   The same signature set again marks nothing (same places). [verified: tests]
   Counters split: "never on this list" (the old kinds, unchanged texts) against "bound only before the signature last
   changed" (new): `gfx: contract:` ROOT_CARRIED, TABLE_CARRIED, CONSTANTS_CARRIED, and per draw
   `gfx: engine draws reading a root argument bound on the list only before its root signature last changed`, with
   `gfx: engine title root signatures changed on a list` as its path. A carried value is exactly the console's only where
   the new signature's place for that parameter is the old one's: not decidable without the place map (above).
   [verified: code; consequence inferred]
5. Tests, one per case: change keeps values and marks them; rebind under the new one is fresh; the same signature again
   keeps fresh; binds before the first signature are carried; reset clears values and marks; a never-bound parameter is
   not carried. And on WARP: a draw with everything bound under its signature names nothing; after a signature change the
   same draw names each carried kind exactly once.

Likely relevance to gate6w2 [inferred]: nearly all contract lines are compute programs (314 of 362 logged lines `(Cs)`,
42 `(Ms)`, 6 `(Ps)`), and compute is exactly the side where the game leaves tables cached across a signature change.
Pipeline 165's "table 1" whose words are host pointers (0x7ff7_xxxx_xxxx, our own image's range, and 0x2a4_xxxx_xxxx
heap pointers) is the shape a carried or stale handle would give. The trace will show which call bound it.

## Task C: the contract check, kind by kind

Removed: **TABLE_OFF_RING** (5,870 in gate6w2). In the engine path a table reaches the program as its byte offset in
the game's view table (`table_value`) and each entry through the slot table, so a table anywhere in the view table
(the X-683 persistent blocks included) is read right; the ring rule belongs to the other path, whose own stop in
`views.rs` `host_table` is kept as it was. [verified: code; X-683]

Per kind (gate6w2 count): what a hit proves; what else can make it fire.
- ROOT_UNBOUND (8): the program's `.bind` names root view p and the list holds no address for p since its reset (or
  0). Else: the `.bind` numbering of root parameters differs from the game's record (a bind-file error); the game passing
  0 on purpose. Samples: pipelines 696, 608 compute, root SRV 3.
- ROOT_CARRIED, TABLE_CARRIED, CONSTANTS_CARRIED: **Superseded by Task E (below):** removed; replaced by OTHER_KIND, and the unbound and unset kinds
  now mean "a place nothing on the list wrote".
- ROOT_CARRIED (as handed back after Task B): p was bound only before the signature last changed. Else: nothing; it is wrong only where the new
  signature's place differs.
- ROOT_NO_BYTES (197): `root_view` found no home for the address in `mem`, or under 16 bytes. Else: an address that is
  a stale or carried one; memory the game owns that `mem` does not register (WENT ON "root view ... no home": 1,295).
  Samples are mesh programs at 0x2b0ab642c80-like addresses.
- ROOT_SHORT (0): the static reach of the program exceeds the bytes to the end of the address's home. Else: a home
  registered shorter than the game's buffer; a `.bind` reach counted from a dynamic index.
- ROOT_TEXTURE (0): a `.bind` error by definition (a root view is a buffer).
- ROOT_CBV_OFF256 (0): a root CBV at a card address off 256 bytes; `engine_apply` then binds the sink, so a hit is a
  wrong answer of ours by construction.
- LIMIT_NO_VIEW (0): `.bind` inconsistency (a limit word for a parameter with no root view), or a root view routed to
  one of our own registers (slots, rt, memory).
- TABLE_UNBOUND (43): no table at p on the list since its reset. Else: the game binds it at another parameter than the
  `.bind` says; a bind written into the list's packet buffer in place (the cursor check counts that: none). Samples:
  pipelines 147, 261, 471 compute, parameter 1.
- TABLE_CARRIED (new): as ROOT_CARRIED, for tables. The game's compute flush is the one that leaves tables cached
  across a signature change (Task B 3).
- CONSTANTS_UNSET (160): fewer constants at p than the program reads. Else: constants set at another parameter; the
  compute flush sends root constants only for a count its record names (+0x10f), so a program reading constants its record
  does not name points at the `.bind` or the record. Samples: pipelines 117, 147 compute, parameter 2.
- CONSTANTS_CARRIED (new): as ROOT_CARRIED, for constants.
- VIEW_ADDRESS_ZERO (24): the slot at byte `in_param x 4` of the table has no buffer view's address known to gfx.
  Else: the entry is a texture or null view there (legal if the program does not read it on that path); a stale table; an
  entry written by a copy path gfx does not see.
- ENTRY_OUTSIDE (0): the entry's game address is outside the view table. Else: a stale or carried handle; a sampler
  table checked as a view table.
- ENTRY_UNWRITTEN (3,679): gfx never made a view in the host slot behind the entry, or the slot is another game slot's
  since (the folded ring). Else: a descriptor written by a game path gfx does not patch; a stale or carried table
  handle (pipeline 165: the words there are pointers, not descriptor records). Not a fill-after-bind of the game's: both
  binders fill a ring table before binding it (Task B 3).
- ENTRY_ACCESS (2,324), ENTRY_KIND (2,054), ENTRY_DIMENSION (306), ENTRY_SHORT (1,613): the host slot's facts (the view
  gfx made last there) disagree with the `.bind`'s expectation. Else, for all four: a stale or carried table (another
  table's views); the folded ring (guarded by `holds_own`, which returns before these); a `.bind` inference error. Most
  samples share pipeline 165 / 303 / 304, the suspect tables above.
- ENTRY_FORM (24,316, the largest): of the 40 logged lines, 23 are "raw expected, structured found", 4 "structured
  expected, raw found", the rest typed/structured mixes or element sizes (one: 92 against 1,580 bytes). **Real by the
  translator's own contract** (`crates\xlate\src\emit\mod.rs` header: a heap buffer view is declared by how the
  program reads it, and the host's view at that index must be of that kind whatever kind the title's view description
  says), while gfx makes engine-run buffer views in the title's form (test
  `engine_buffer_views_keep_the_titles_form_on_their_line`). So the check is right and the fault is the view's form; a
  slot one program reads raw and another structured cannot be met by one view. The class fix is at view making (a view
  of the program's kind per slot, as port 5's twins do for constant buffers), not in this lane. Else: a stale table
  (another table's views). [verified: both sources read; which programs read which slots: inferred]
- ENTRY_LAYOUT (7,783): the texture's layout as gfx last recorded a barrier for it (`texture_layout`, one value per
  texture across all lists) is not one the access allows (logged: 23 UNORDERED_ACCESS for a read, 9 SHADER_RESOURCE for a
  write, 1 DEPTH_STENCIL_WRITE). **The check is not exact by construction**: it reads the last layout recorded on any
  list, not the layout at this list's place in submission order, so lists recorded in parallel or out of order make it
  fire falsely, or miss. The exact form needs per-list layout state resolved at submission: not done here (out of this
  lane's reach in the time), and the kind is not silenced. Whether Direct3D 12's enhanced barriers allow SRV reads in the
  UNORDERED_ACCESS layout: not checked against the specification here [inferred: no].
- SLOTS_UNSET, REMAINDERS_UNSET, RT_UNSET, MEMORY_UNMADE (0 each): one of our own tables not made yet at the draw
  (the program reads zeros). No other cause.

## Task D: the verdict table

New `crates\host\src\verdict.rs`: `ROWS` (counter, the counter of its path) with a comment per group of rows, not
per row as the brief asked (each row's name says what it counts; say if you want one per row), `FAMILIES`
(`WENT ON `, `gfx: contract: `: any fired counter with that prefix and no row gets one). Rows: every contract kind,
null fills, sink binds, unset tables and views and carried arguments (**Superseded by Task E (below):** the carried row is now "a place another kind
wrote", plus rows for signatures with no place map and binds past a signature's parameters; the gate time-out rows are
now the fence rows of lane W's `sched.rs`, its 10 s limits having been deleted), zero-bound root tables, skipped and cut draws,
gate time-outs, Direct3D errors (total and distinct, path: the new `gfx: devices whose debug-layer messages reach the
log`), stream read-backs failed and sends dropped, ray tracing before the builder. Written by `stop_counts()` (every
stop, crash, stall report, quit-now, dry run) and by `exit()` (the game's entry returning; gate6w2 ended this way, its
last line "host: scorecard written") as `VERDICT` lines and `logs\native\<run>.verdict.md`; the same table twice in a
row is written once, so a run killed after a stall keeps the stall's table. A forced kill and `XLaunchNewGame`'s
`process::exit` (sys runtime.rs) write none. [verified: code, tests]
- Every row name was checked to exist in the workspace's source (a script over the crates). [verified]
- gfx's test keeps the contract kinds and the rows in step.
- [inferred] Some paths are approximate: `gfx: views made into the view cache (first of their kind)` stands for "views
  were made" and `gfx: draws` is fed by `tallies_to_meter` (at presents), so a run that dies before its first present
  shows 0 draws beside its rows.

## What changed in `crates\gfx\src\lib.rs`, by function

- module list: `mod trace;`. `Pre`: field `trace: trace::Ring`.
- `queues_report`: dumps the traces of the lists of each unfinished timed submission.
- the submit (the `st.submitted(...)` call): hands the submission's game lists to its stamp slot.
- `list_reset`: `trace::note(.., Reset)` after the engine states' reset (slot 139 calls `list_reset`: covered).
- `engine_apply`: `st.list = list`.
- `list_draw`, `list_draw_indexed`, `list_dispatch`, `list_dispatch_x` (flags only), `list_dispatch_mesh`,
  `list_compute_constant(s)`, `list_graphics_constant(s)`, `list_set_pipeline`, `list_compute_table`,
  `list_graphics_table`, the six root-view functions: one `trace::note` each.
- `list_compute_root_signature`, `list_graphics_root_signature`: a note, and in engine runs `ListState::signature`.
- new `root_key_of` (the signature's key for the trace).
- the device's debug-message routing: `DEBUG_ROUTED.hit()` (new counter) when routed.
Elsewhere: `indirect.rs` `execute` (a note), `stamps.rs` (slot lists), `engine.rs` (`ListState`, `before_draw`'s
carried counter, tests), `engine\contract.rs`, `tests.rs` (the WARP case), host `lib.rs` (`pub mod verdict`,
`verdict::write()` in `exit` and `stop_counts`). `contract.rs` `shape()` hashes the carried parameters, so a carried
draw of a pipeline is checked even after four fresh ones.

## Not done or not proven

- **Superseded by Task E (below):** the place map is read and modelled there. (As handed back after Task B:) The console's place map (made by
  `xbsc_xs.dll`'s `XBSC_CompileRootSignature`, outside xgs12_10.dll; Task B 2) is not read. So `ListState` follows the console's clearing rule exactly (nothing cleared) but not its storage rule (by place):
  it cannot say whether a carried value is right, only that it is carried. Keying it by place needs the compiler's rule.
- Who sets bit 17 of the compute mask (ctx+0x20), i.e. when the game does re-send cached compute tables: not read.
- ENTRY_LAYOUT is inexact by construction (above); not fixed.
- Nothing proven in the game. The run that would: any engine run of the door (gate6w2's setup) with this diag build;
  read `grep -a "^gfx: trace:" <log>` for pipeline 165 and 147 and the `VERDICT` block / `<run>.verdict.md`; compare
  the new `..._CARRIED` counts with ENTRY_* counts.

# Task E: the console's place map

Branch `lane2/i1-trace`, on `orch` 447fbe9 (merged after the commit, re-tested):

| Commit | What |
|---|---|
| `d316f6d` | gfx: root arguments kept by place, as the console keeps them |
| `3459ae8` | merge of `orch` 447fbe9 (lane S), no conflicts |
| `5f163c5` | gfx: the heap bases a root signature set writes at its own places |
| `8ec5332` | merge of `orch` d0d9f15 (lane S task 2, lane W's sched.rs), no conflicts |
| `17a6709` | host: the verdict's wait rows follow the waits made real fences (sched.rs) |

Test result lines at `17a6709` (`--profile diag --offline -j 6`): gfx, three runs, each
`test result: ok. 49 passed; 0 failed; 7 ignored`; host `test result: ok. 34 passed`. Every verdict row name was checked
again against the source (86 rows, 0 missing: the merge had removed three wait counters, now replaced). [verified]

## 1. Reading the compiler [verified]

No server held `xbsc_xs.dll`. The kit project `C:\Claude\tools\ghidra-projects-kit` (analysed 2026-11-27, `kit-analyze.cmd`)
has it with its symbols. I read it with Ghidra 12.2 headless, `-readOnly -noanalysis`, through a small post-script that
decompiles or disassembles by name or address (`scratch\port\lanes\i1-tools\DecompByName.java`). The chain:
- `XBSC_CompileRootSignature` 0x180009c80 (makes an IMalloc from the caller's `XBSC_Allocators`) → `XBSC_CompileRootSignatureImpl`
  0x18000aa30 → `xbox::ConvertRootSignatureForNewbeGfx10` 0x18002ef60 (fills the caller's 128-byte place array with 0xff) →
  `xbox::ConvertRootSignatureToGfx10` 0x180033430 → `SC_ConvertRootSignatureToSCInputs_Specialized<gfx10::traits, DxilRootSignatureDesc1>`
  0x1800339e8, or its `DxilRootSignatureDesc` (1.0) twin at 0x180034048 for a version-1 description. **The console takes the
  1.0 path** (xgs12_10.dll `CompileSCRootSignature` hands the compiler version 1). I read the 1.1 body first, then diffed
  the two decompiles: they are the same function apart from the range record (20 bytes, no flags field, against 24); the
  place code is identical.
- `ConvertRootSignatureToGfx10` (disassembly 0x180033444..0x18003347b) makes a {cursor, cap} pair. Graphics (the compute
  flag false): cursor 8, cap 32. Compute: cursor 4, cap 16. When the "extra inputs" flag is set the cursor starts at the
  cap. `CompileSCRootSignature` in xgs12_10.dll (0x180074b90) passes extra inputs only when the signature's flags have
  0x1000000.
- `SC_Convert...` walks the parameters in order. A table takes 1 dword, 32-bit constants their `Num32BitValues`, a root
  CBV, SRV or UAV 2. For each: `place = cap if cursor < cap < cursor + n, else cursor`; `cursor = place + n`; the place
  byte goes to the next byte of the array. Visibility changes a flag in the compiler's resource record, never the cursor.
  The heap-indexing flags 0x400 and 0x800 each add one place after the parameters (the heap bases), not in the array.
- `XBSC_GetCompiledRootSignature` 0x180009d40 returns {table desc, `pParameterMapping`, `parameterMappingCount`}. Those are
  the 128 bytes xgs12_10.dll copies to sig+0x24 (graphics) and sig+0xa4 (compute) (Task B 2).

## 2. The rule, and its check [verified]

**Rule:** on each side, a title root parameter's place is the sum of the dword sizes of the parameters before it (table 1,
constants their count, root view 2), counted from 8 (graphics) or 4 (compute). A parameter that would cross the register
end (32 graphics, 16 compute) starts at the end. With flag 0x1000000 every parameter starts there. Places under the end
are user-data registers; those at or past it are the spill table (xgs12_10.dll `CRootSignature::Initialize` builds the
register or spill header from the byte: Task B 2).

**Check, by the console's own compiler rather than by hand:** the kit's `bin\Scarlett\xbsc_xs.dll` is a PC x64 DLL.
`scratch\port\lanes\i1-tools\places_oracle.py` loads it with ctypes (no game, no card) and calls `XBSC_CompileRootSignature`
over each title root signature of gate6w2, for both graphics and compute, **with version-1 descriptions (the console's
path) and again with version 1.1**. The input is `logs\native\gate6w2.roots.tsv`,
taking the game's own parameters (every one not in our space 900). It compares the compiler's place bytes with the rule:
- **87 of 87 game signatures, 174 of 174 passes equal, in both versions** (27 distinct shapes; the commonest are
  [table, table], [table, table, constants x1] and [table]).
- 303 more signatures: three hand-made past the register end, and 300 random ones with 1-40 parameters of every kind and
  size and visibilities all/vs/ps/ms. **606 of 606 equal, in both versions**, including straddles (a root view at compute 15 moved to 16;
  constants x40 moved to 32 and 16).
- Flag 0x1000000 (extra inputs): [table, SRV, constants x3, table] gives graphics 32, 33, 35, 38 and compute 16, 17,
  19, 22, equal to the rule (run with version 1.1).
- An independent reading agrees: ledger X-541 (lane D, verified) counts a pixel program's user data as "8 + root params
  (table 1, constants n, root SRV/UAV 2) + heap flags".
- A first run of the oracle had the parameter union one field off (constants read as 0 dwords). The random cases showed
  it; it was fixed, and all of the above was run again.
- The game sets no root-signature flag above 0xfff in gate6w2 (pcrange's drop line never logged), so its places always
  start at 8 and 4. [verified: log]

Six of the game's real signatures, of six different shapes, places by the rule (graphics; compute), each equal to the
compiler's:
- `e84f58767c1b80b2` [SRV]: 8; 4.
- `fd4cb32bf832b74c` [SRV, constants x2]: 8, 10; 4, 6. Its parameter 1 is at 10/6.
- `e4effe333dcfb811` [table, constants x2]: 8, 9; 4, 5. Here parameter 1, also constants x2, is at 9/5: the same parameter
  index at another place.
- `998da1b037223822` [table, table]: 8, 9; 4, 5.
- `63133649e5c76a9b` [table, table, SRV, constants x1]: 8, 9, 10, 12; 4, 5, 6, 8.
- `6b67283e315b9f99` [table, table, table, SRV, constants x3]: 8, 9, 10, 11, 13; 4, 5, 6, 7, 9.

Across gate6w2's signatures, one parameter index lands at different places (compute: parameter 1 at 5 or 6, parameter 3
at 7 or 8), and different kinds share a place (compute place 5 holds parameter 1, a table in one shape and constants in
another). So the console really does read one argument through another parameter's place: the table bound at parameter 1
of [table, table] is what parameter 1 of [table, constants x2] reads as its first constant. [verified: the rule over the tsv]

## 3. ListState follows the console's storage rule [verified: code and tests]

It follows the rule as read, with two points inferred, not read (the graphics spill kept like registers; binds before a list's first signature): see "Not done" below.


- `crates\gfx\src\places.rs` (new): the rule (`of`). `roots::serialize` makes the places of each title description from
  the game's own parameters and flags, before ours are added. They are kept by the serialized blob's hash and handed to
  the root-signature object at `dev_create_root_signature` (`Pre::places`). A blob gfx did not serialize has none: that is
  counted, and its arguments are kept by parameter as before. In gate6w2 every signature went through `serialize`: all
  87 rows of its tsv show our space 900.
- `ListState` (engine.rs) keeps the user data by place for each side: 320 dwords, each with its value, the kind that wrote
  it, and a table handle's high half. The store is allocated at the first bind and kept across resets.
  - A bind writes its dwords at its parameter's place under the signature set then.
  - `signature(s, places)` reads every parameter of the new signature out of the places. A table read from dwords another
    kind wrote takes the heap's high half for its handle.
  - The same signature set again changes nothing.
  - Binds made before the list's first signature with places are placed by that signature (counted).
  - A signature with no place map keeps the arguments by parameter.
- Counters:
  - `gfx: engine draws reading a root argument through a place written under an earlier root signature (right by the
    console's place map)`: no fault, so not a verdict row.
  - `gfx: engine draws reading a root argument at a place another kind of argument wrote (the console reads those dwords
    as it)`: a verdict row. The matching contract kind `a root argument the program reads at a place another kind of
    argument wrote` also writes a trace dump.
  - A place nothing on the list wrote: the unbound and unset contract kinds and draw counters now say exactly that (their
    texts are changed).
  - `title root signatures with no place map`, and `title root arguments bound at a parameter the root signature set
    does not have`.
- Removed: the three "carried" contract kinds and the per-draw carried counter. A carried value is now judged by place.
- **The heap bases** (`5f163c5`): with flags 0x400 and 0x800 (the heaps indexed directly) the compiler gives the view and
  sampler heap bases one place each after the parameters (`SC_Convert...`, after its parameter loop), and the driver writes
  them there at every signature set (`SetDynamicResourcesToShaderInputs`, Task B 2). The game's descriptions carry these
  flags: ledger X-327 (verified) finds 0x400 in 22,520 of the 26,503 root signatures in the game's containers. So
  `places::of` takes the flags and places the heap bases after the parameters, and every signature set marks those places
  as written by a heap base: a later signature's parameter there is counted as "a place another kind wrote", as the
  console would read a heap base. Test: `a_heap_base_the_signature_set_wrote_is_another_kind_to_a_later_parameter`. The
  heap places themselves are read from the decompile, not checked by the oracle (the compiler's output array holds
  parameters only). [verified: decompile, X-327; their values: not modelled, only that they are written]
- Tests:
  - `places::places_as_the_console_compiler_gives_them` (the compiler's outputs above).
  - `places::the_title_description_serialized_gives_its_creation_the_places`.
  - Four `engine::list_state_tests`:
    - the same places are read across a change;
    - with other places each parameter is read at its own place, another kind's dwords are named, and going back to the
      first signature restores its values;
    - compute places past the registers;
    - binds before a signature are placed by it, a signature with no map keeps them by parameter, and a reset clears them.
  - The WARP test: with the same places nothing is named. With a shifted layout, table 13 and the constants are named at
    places nothing wrote, and the root view at a place two other arguments wrote.

`lib.rs` changes: `mod places`; `Pre::places`; `dev_create_root_signature` (recall); `places_of` (new);
`list_compute_root_signature` and `list_graphics_root_signature` (they hand the side's places to `ListState::signature`).
Elsewhere: `roots.rs` `serialize` (remember), `engine.rs`, `engine\contract.rs`, `tests.rs`, host `verdict.rs` (rows).

## Not done, not proven, and a question

- [inferred] The graphics spill: the compute list keeps its spill in the list object until it is written again
  (`WriteComputeDataToRootSignatureVirtualizedSpace`, Task B 2). For the graphics list I read only the place headers, not
  where its spill dwords are kept between draws. gfx models them as kept, like registers.
- [inferred] Binds before any signature: the console writes them at whatever map the list held, which I did not read
  after a reset. gfx places them by the first signature and counts it.
- **The list-side wiring is exercised by no test**: `places_of` → `ListState::signature` runs only in engine runs, which
  the suite never turns on (the tests call `ListState::signature` directly, and the serialize → create hand-over is
  tested alone). A run must show `gfx: title root signatures with no place map` at 0 (or absent) and `gfx: engine title
  root signatures changed on a list` above 0.
- Nothing was tried in the game. The run that would show it: any engine run of the door with this diag build. Read the
  new counters and the contract kinds' trace dumps (pipelines 147 and 165), and check whether ENTRY_UNWRITTEN and the
  other ENTRY_* kinds go down now that tables come from the right place.
- **For the orchestrator:** the rule is written out in `places.rs` (its header comment, and the numbers 8/32, 4/16,
  0x1000000 in its code). It is the console's interface behaviour as read from the kit's compiler, and AGENTS.md says
  nothing from the console kit enters the repository. It is your call whether that comment stays as it is or points to a
  ledger id only; the facts want a lane X id either way.
