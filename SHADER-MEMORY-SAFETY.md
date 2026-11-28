# Shader memory safety: every access form xlate emits (lane G, 2026-11-28)

The goal: no emitted program, in any stage, can make the card read or write outside memory it
owns, whatever its inputs are. Each access form xlate emits is listed below: bounded by Direct3D
itself (a descriptor view of a resource, where out-of-range loads read 0 and stores drop),
bounded by us, or open.

The program counts are over native-cache-x17's 39,988 bind files. lane/g-mesh commits:
- 31e7f74: remainder
- 06a09e0: step budget
- 766c7a2: root views
- this commit: LDS and root CBVs

| # | Form | Programs | Bounded how | Cost | Test |
|---|---|---|---|---|---|
| 1 | **Title views picked from the heap** at a computed index (tables and `ResourceHeap`) | 38,840 read a table | **Us, with gfx.**<br>The index is clamped (UMin) to the slot table's entries (2^21; twins 2^22), then remapped through gfx's table to a host slot. An index past the table reads the table's last (null) entry. Without remap (not used: `slot_remap=1` in every cache), UMin to the null slot. The view itself is a D3D view: out-of-range loads read 0, stores drop. | UMin, shl, add, one raw load per handle (merged by REUSE) | `a_raw_twin_is_read_at_the_slot_the_remap_tables_second_run_gives`, `a_pick_of_an_unmade_view_is_counted_once` |
| 1a | **Samplers picked from the sampler heap** | 16,325 have samplers | **Us, with gfx.** UMin to 2047. | 1 | none (constant clamp) |
| 2 | **Raw views of title descriptors**, which start up to 12 bytes before the title's address | 37,903 carry t244 | **Us.** The remainder from t244 is added to every byte offset, and taken off the size query. Then a D3D view bounds it. | load and add per handle, add per access | `a_raw_views_reads_add_its_remainder` |
| 3 | **Title root views**: root SRV, root UAV, and root CBV read as root SRV (port 5) | 9,780 (8,611 mesh, 1,021 vertex, 148 compute; no root UAV) | **Us, with gfx.** gfx gives the bytes behind the bound address (`Other(272)`).<br>A load past the limit reads at byte 0 and gives 0. A store, atomic or sub-dword store past it is dropped. | about 5–6 per one-dword load (+1 per further dword); about 5 per store or atomic | `a_root_views_accesses_stay_within_the_bytes_behind_it_on_warp` (limits 256, 192, 0) |
| 3a | **Title root CBVs as real CBVs** (port 5 off) | none in x17 (port_cbv=1) | **Us, with gfx.** The same limit per 16-byte row; a row past it reads 0. | about 6 per row | `a_root_constant_buffer_is_read_within_the_bytes_behind_it_on_warp` (both ports) |
| 4 | **Title memory by address** (memory directory, t254 / u253) | 232 | **Us, with gfx.**<br>The page is clamped to the directory (UMin to MEMORY_PAGES − 1, last entry never filled). The copy number is clamped to the copies made for this bind; past that it is page 0, the null view. A page with no copy reads through the null view (0) and drops writes, and its number goes in the fault buffer at a place inside it.<br>The copy is a heap view of the copy (D3D bounds); the byte is the page start plus < 64 KiB. | directory load, compares, selects per access | lane H's memory tests (`memdir`), the BVH page-cache tests |
| 5 | **LDS (groupshared)**: `ds_read*`, `ds_write*`, atomics, byte and 16-bit forms | not counted (the bind files do not say) | **Us**, as the console does. A dword past the program's LDS: its place is clamped to dword 0, a read gives 0, a write or atomic is dropped (the lane keeps its register).<br>Other LDS places are constants or lane-derived inside the allocation: wave exchange slots, tickets, GS rows, lane H's group form. | cmp and select per access; select per read; branch per write | `an_lds_access_past_the_programs_lds_reads_0_and_writes_nothing` (also checks the DXIL form: WARP drops such accesses itself) |
| 6 | **Thread-private arrays**: BVH page cache, GS rows | ray and GS programs | **By construction.** The index is the thread's own id × 4 + 0..3, or a constant. | none | the BVH page-cache tests |
| 7 | **Mesh outputs** | 8,611 mesh | **Us.**<br>The counts are the declared maxima, set at entry. Vertex and primitive stores are guarded by lane < max. A primitive naming a vertex ≥ the vertices written is culled to (0, 0, 0). | compares per corner | `a_primitive_naming_a_vertex_past_the_outputs_is_culled`, `a_mesh_programs_compute_twin_stores_its_outputs` |
| 8 | **Texture sample, load, gather; typed buffer loads and stores; image stores and atomics** | most | **D3D.** Views of resources: out-of-range loads read 0, stores drop. Coordinates need nothing. | none | none (D3D's rule) |
| 9 | **Loops** (console and emitted) | all with a back edge | **Us.**<br>Per-loop caps: 128 pixel, 256 vertex and mesh, 4,096 compute. A per-thread step budget over all loops: 2^16 for non-compute stages, 2^20 for compute; `VICTORY_STEP_BUDGET` sets it. | 4 per back edge, 1 at entry | `a_thread_stops_at_its_step_budget_however_its_loops_nest` |
| 10 | **Our own tables read at computed places**: slot table and view addresses (t255), remainders (t244), rt table (t249) | 38,960 / 37,903 / ray programs | **Us, with gfx.**<br>Slot and address indices: UMin to 2^21 − 1.<br>Remainders: at a host slot gfx's remap gives.<br>rt table: a binary search under gfx's entry count; its loop is under the step budget. | as shown | the remap tests |
| 11 | **Our own sinks**: faults u253, census u251, unmade u252, step budget u243 | 232 / diag | **Us.** Constant dwords, or a place inside the buffer (page mod size). | none | memory tests |
| 12 | **Diagnostic sinks**: page marks u250, read marks u246, ray log u248, mesh twin u245 | 0 (off by default) | **Diag only.** Off unless their switch is set; the mesh twin is a test form. Not in any run's cache. | none | their own tests |

## Not ours to bound (gfx's half: lane C, asked 2026-11-28)

1. **Every heap slot holds a valid or null descriptor from the heap's creation**, ring slots included. An uninitialized descriptor is undefined on NVIDIA. Also every host slot the remap table names lies inside the heap, and the remap table's unmapped entries name the null slot (engine.rs fills it so).
2. **Sampler heap:** all 2,048 entries valid or a default sampler.
3. **`Other(272)`** (USER_ROOT_LIMIT), one per title root view:
   - bind line `user <dword> <slot> Other(272) 0`, where `<slot>` is the title root parameter of the view;
   - the value is the bytes from the bound GPU address to the end of mem's home of that address, contiguous and saturated to u32::MAX;
   - with no home it is 0, and the view is bound at 16 zero bytes of gfx's. The same applies when the value is under 16.
   - Unfilled, it reads 0, and every root-view read then gives 0. It must merge with or before 766c7a2.
4. **Tables the programs read at computed places must have the sizes the programs assume:**
   - t244 holds one dword per host slot;
   - the faults buffer holds `3 × MEMORY_FAULTS` dwords (its bind line says so);
   - the memory directory holds MEMORY_PAGES entries;
   - the rt table's count is its true entry count.
5. **Indirect arguments** (DispatchMesh / Dispatch / Draw counts read from GPU memory) are gfx's to clamp. They are not a program's access.
