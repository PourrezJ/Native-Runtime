# Contracts, lane G: mesh, vertex and geometry programs (2026-11-28)

**Programs** (native-cache-x19, 39,988 translated programs):
- 8,715 mesh
- 2,193 vertex
- 195 geometry

The compute (5,526) and pixel (23,359) programs share these bounds: compute is lane H's table, pixel is D's.

**Rows:** 22 total. 21 MATCH, 0 MISMATCH, 1 UNKNOWN.

Each MATCH row is fixed by class in xlate's lowering, the one place every program passes, and has a test.

**Commits** (lane/g-mesh; tip 418e8d3, orch merged):
- 31e7f74: remainder
- 06a09e0: step budget
- 766c7a2: root views
- 733b7cc: LDS and root CBVs
- 9254187: f16 rounding by default

**Before the one cache build.** Two of these change every cached program, so the build must come from a tip that has them:
- 9254187 (f16): x19 was built without it, with `switches=` empty;
- 733b7cc (LDS bounds).

Full form-by-form notes: `scratch\port\SHADER-MEMORY-SAFETY.md`.

## A. Memory: no program reaches memory it does not own, whatever its inputs

"Mesh / vertex / geometry" in the table is the number of programs of each stage that use the form.

| # | Form | Mesh / vertex / geometry | What the game expects | What we give | Evidence | Status |
|---|---|---|---|---|---|---|
| A1 | View picked from the heap at a computed index | 8,715 / 1,994 / 195 read a table | A valid descriptor at that index (the console reads its V#) | Index clamped to the slot table's entries, then remapped to a host slot gfx owns; past the table, the null view | `a_raw_twin_is_read_at_the_slot_the_remap_tables_second_run_gives`, `a_pick_of_an_unmade_view_is_counted_once`; gfx's heap holds valid or null descriptors (lane C) | MATCH |
| A2 | Sampler picked from the sampler heap | (in A1's programs) | A valid sampler | Clamped to 2,047 | (constant clamp) | MATCH |
| A3 | Raw view of a title descriptor | 37,903 carry t244 (all stages) | Bytes at the title's address | gfx's 16-byte-aligned view plus the remainder from t244 | `a_raw_views_reads_add_its_remainder` | MATCH |
| A4 | Title root view (root SRV; root CBV read as root SRV) | 8,611 / 1,021 / 0 | The bytes at the bound address and offset | Accesses past Other(272) (gfx d71f6fd) read 0 or are dropped | `a_root_views_accesses_stay_within_the_bytes_behind_it_on_warp` | MATCH |
| A5 | Title root CBV as a real CBV (port 5 off) | 0 (all caches port_cbv=1) | As A4 | Bounded per 16-byte row by the same limit | `a_root_constant_buffer_is_read_within_the_bytes_behind_it_on_warp` | MATCH |
| A6 | Title memory by address (memory directory) | 0 / 0 / 0 (232 compute) | Bytes at a 40-bit address | Page clamped to the directory, copy number clamped to the bind's copies; a missing page reads through the null view | lane H's memory tests | MATCH |
| A7 | LDS ds_* at an address from data | mesh programs with LDS (not counted: the bind file does not say) | Console: out of range reads 0, writes dropped | The same (733b7cc) | `an_lds_access_past_the_programs_lds_reads_0_and_writes_nothing` (behaviour and DXIL form) | MATCH |
| A8 | LDS at our own places: wave exchange, tickets, GS rows | — | Inside the allocation | Constants or lane-derived | (by construction) | MATCH |
| A9 | Mesh output counts | 8,715 mesh | The declared maxima | Constants at entry | `a_mesh_programs_compute_twin_stores_its_outputs` | MATCH |
| A10 | Mesh vertex and primitive stores | 8,715 | Lane < max | Guarded | (as A9) | MATCH |
| A11 | Mesh index buffer entries | 8,715 | Indices < the vertices written | An index at or past them culls the primitive to (0, 0, 0) | `a_primitive_naming_a_vertex_past_the_outputs_is_culled` | MATCH |
| A12 | Texture sample, load, gather; typed buffer loads and stores | most | Bounded reads | D3D views: out of range reads 0, writes dropped | Direct3D's rule | MATCH |
| A13 | Loops, console and emitted | all with a back edge | They end | Per-loop caps (128 / 256 / 4,096); a per-thread step budget (2^16; compute 2^20; `VICTORY_STEP_BUDGET`) | `a_thread_stops_at_its_step_budget_however_its_loops_nest` | MATCH |
| A14 | Our tables read at computed places (t255, t244, t249) | all | Inside the tables | Clamped (UMin) or at gfx-given slots | the remap tests | MATCH |
| A15 | Our sinks (u253, u251, u252, u243) and diag sinks (u250, u246, u248, u245) | — | Inside the buffers | Constant or inside by construction; diag sinks off by default | memory tests | MATCH |

## B. Exactness: what the console computes

| # | Contract | Programs | What the game expects | What we give | Evidence | Status |
|---|---|---|---|---|---|---|
| B1 | f16 conversions and 16-bit float results | every program with 16-bit math or outputs | Round to nearest even, as the console does | The same by default (9254187); NVIDIA's own rounds toward zero | lane E's compare: 10 of 10 gate4v mesh programs bit-exact with it (every 16-bit row 1 half-ulp off without) | MATCH |
| B2 | v_mul_legacy_f32 (0 × anything = +0) | 303,274 sites in the gate4v mesh set | +0 where a factor is ±0, else the IEEE product (−0 on underflow) | Exact forms only (00342d6) | WARP test with an underflow case; lane E's compare | MATCH |
| B3 | v_readfirstlane in mesh programs | 8,715 | The console wave's first lane | Own-value forms (waterfalls, loads alike); a lane-varying read is refused by name | 0 lane-varying sites in the corpus; `readfirstlane_of_a_lane_varying_value_in_a_mesh_program_is_refused` | MATCH |
| B4 | Barriers in wave-index arms (mesh) | the programs with them | Every wave waits | GROUP_SYNC 2 (the default): a full group wait | card tests at 2, 1 and 0 pass; the delayed test cannot fail on the 3080, so 0 stays unproven and is not the default | MATCH (at 2) |
| B5 | Console wave64 on 32-lane host waves | mesh, compute | The console wave's lanes | Two host waves per console wave (halves, tpl, exchange); first-lane forms | the wave64 tests | MATCH |
| B6 | Mesh outputs over D3D's 32 KiB | 216 mesh programs over 32 KiB (8 of them used in gate4v) | The title's outputs | Trimmed (mesh, pixel) pairs for the 71 containers; the rest are emitted with lower maxima, which the driver may refuse | meshfit pairs proven on WARP for 85 pairs; no per-program driver check | UNKNOWN |

## The bind file's expectation lines (agreed with D and C)

In the bind files (D emits them; gfx parses them since lane/c-gfx d50e8b4):
- `view <param> <entry|root|any> <srv|uav|cbv> <shape> <elem> <reach>`
- `table <param> <count>`

How the fields map:
- **A root view** is `view <slot> root ...`. Its reach is the static hi, or 0 when any access computes its offset. gfx checks reach ≤ Other(272); computed offsets are bounded in the program by that same word.
- **A table entry** is `entry = byte / 32`.
- **A dynamic heap pick** is entry `any` with `table <slot> 0`. There is no static largest index: the pick is clamped at run time to the slot table, then remapped by gfx.

Per-site `use` lines stay in D's census file.

## Unknown queue

- **B6:** check each of the 216 over-limit mesh programs against the driver's limit offline (pipeline creation on WARP with the real output size), and give the ones left a trimmed pair.
