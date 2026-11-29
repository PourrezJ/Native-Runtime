# Lane I1, round 3f: preparing the first run with ray tracing on

Branch `lane3/i1-rt` (worktree `native-lanes\c-gfx`), from orch 56bf13e. Nothing pushed, no game or card runs.

| commit | what |
|---|---|
| `3170c43` | merge of `lane/f-rt` (11 commits orch lacked, below; two conflicts, both "keep both") |
| `cb510a7` | gfx: an acceleration-structure view keeps the structure's title address for the view-address words (it gave 0: every trace found nothing) |
| `a72cd7a` | merge of `orch` b50e2e3 (round 3e and lane I2/W/S applied); conflicts in lib.rs, tests.rs and verdict.rs, all "keep both"; `buffer_views_in_the_programs_form`'s doc comment, which round 3d's insert had left above another test, moved back |

**Before the run, read these first:**
1. **Set `VICTORY_NATIVE_RT=1` as well as leaving `VICTORY_RT_OFF` unset.**
   - rt puts a top level in the registry only once its image is written at the game's destination (builder.rs
     `register`: "A top level with its image written goes in the registry").
   - Images are written only with `VICTORY_NATIVE_RT=1` (or `check`; builder.rs `images()`).
   - Without it the builder makes our Direct3D 12 structures, but the registry stays empty, every redirect misses,
     and the title's own walk reads unwritten memory at the destination.
2. **The view-address words were 0 for every structure view, ray tracing on or off (fixed here).**
   - The tracing programs take their top level from a table entry, an acceleration-structure view.
   - xlate hands them its address as the 0x101/0x102 words, and its redirect looks that address up in rt's registry.
   - gfx's slot 18 cleared the slot's address and set it only for buffer views. So an acceleration-structure view gave
     0, and no registry key is 0.
   - That is run 14's 120 view-address rows, all on the tracing passes.

## (1) Is the earlier ray-tracing lane's work in orch?

| row | commit | in orch 56bf13e? |
|---|---|---|
| R7 | `lane/f-r7` b4fbd2f "a tracing program bound before rt's first registry reads an empty one" | **yes** (ancestor; the branch has nothing after it) |
| R11 | `lane/f-r11` 5d0bbcc "nothing breaking Direct3D 12's rules reaches the card (gate6a's lost card)" | **yes** (ancestor; nothing after it) |
| R7's note | `lane/f-rt` 044c986 "an instance record's ParentNode (+116) is R next, not 0" (ONE-RUN-GATE R7: "fixed only on lane/f-rt 044c986") | **no**: brought in |

`git log orch..lane/f-rt` held 11 commits. All are now merged on this branch (`3170c43`):

| commit | what it does | effect on a run |
|---|---|---|
| 044c986 | instance record +116 (ParentNode) = R next, not 0 | without it, a bottom level's short stack restarting empty climbs to the header's slot: wrong hits |
| 2e6166d | `BuildRaytracingAccelerationStructureBatched2X` and `Set64BitMortonCodes` by export name (X-708): an empty batch touches nothing; the Morton option counted | an empty batch no longer reaches the builder |
| dd908e1 | rt first-use contract checks (rt contract.rs): Dest alignment, flags, postbuild type, hint records, pointer instance descs, copy modes, rehydrate without geometry, image room | new `rt: contract:` rows |
| 6662163 | images carry the kit's parent table | the HT miss lane F named |
| 3b873d6, e850aa0, dc6f26d, c225597, fa4ea33 | the "plain form" of the per-lane walks behind `VICTORY_RT_PLAIN` (xlate rtplain.rs), with census and bench rows | off unless the switch is set |

- **Conflicts:**
  - `rt/src/lib.rs`: `pub mod valid;` (R11) beside `pub mod contract;`.
  - `rt/tests/warp.rs`: R11's `the_runs_broken_geometry_never_reaches_the_card` beside f-rt's
    `batched2x_and_morton_codes_by_their_exports`.
  - Both kept.
- **Tests on the merge** (`VICTORY_WARP=1`, idle priority) [verified]:
  - rt: all suites pass (warp.rs 5 of 5, contract and valid units);
  - xlate: `ok. 402 passed; 10 ignored` and `ok. 11 passed`;
  - gfx lib: `ok. 64 passed`.
- **xlate changed**, so the shader cache's `source=` key changes (index.tsv line 1). The next cache is rebuilt from the
  store. That is a prebuild before the run, not a run.

## (2a) The view-address words are the top level's address [verified in code]

- **The title:**
  - The structure reaches a tracing program as a 4-dword buffer descriptor in a table entry. Its base is
    `(dw0 & ~0xff) | (dw1 & 0xff) << 32` (scratch\nativedxr\FINDINGS.md §3; CONTRACT.md "Descriptors").
  - PSV0 of 46 of the 59 tracing programs declares RTAccelerationStructure SRVs (t353 to t357, t383).
- **xlate:**
  - `Lower::view_address` (emit/lower.rs) turns a scalar load from the start of a table entry into the host words
    `Other(0x101)` (low dword) and `Other(0x102)` (bits from 32 up).
  - `victory_rt_redirect` (emit/rayquery.rs) masks them as the title does and calls `rt_entry(lo, hi)`: the registry
    lookup by title address. Its comment: "The descriptor load the redirect follows is the structure view's table entry,
    whose dwords the host gives as the view's title address itself."
- **gfx's half of the contract** (`engine.rs` user data `ViewAddress`) is `views::address(slot)`.
  - The kit has `D3D12_SRV_DIMENSION_RAYTRACING_ACCELERATION_STRUCTURE = 11`, the same number as the PC.
  - Before this round slot 18 left 0 for it. So the redirect looked up key 0 for every ray.
- **Per-program check** [verified on the program's own code]:
  - 28830a01… is `indirect_light_probes:CS_Primary_GatherVBuffer_WithFar_cc76bb5a`: run 11's and run 13's stopped pass,
    pipeline 255. Its console disassembly is scratch
ativedxr92426e3e9142d8.txt; sites59.txt lists it with 8
    `image_bvh64` sites.
  - It loads table 1's entries 2 and 4 (`s_load_dwordx4 s[24:27], s[8:9], 0x40`; `s[56:59], s[8:9], 0x80`, with s8 =
    user dword 5, table parameter 1).
  - It forms `(dw0 & 0xffffff00) | (dw1 & 0xff) << 32`, adds 48 (the header's root pointer), reads the root through
    memory, and walks with `image_bvh64_intersect_ray v[..], [...], s[0:3]`. Here s[0:3] is a constant descriptor,
    base 0, so the node pointers are absolute.
  - Its `.bind` has `user 13/15/20 1 Other(257) 16/32/48`: entries 2, 4 and 6 of table 1, the same entries.
  - So in this program the view-address words **are** the top levels' title addresses.
  - It is also the pass whose indirect dispatch had the garbage count in runs 11 and 13. That count is written by an
    earlier pass, so this finding does not explain it.
  - xlate's census `use` lines name only `mem global memory` for these reads (the BVH descriptor is not a table
    descriptor to the census), so the disassembly is the proof.

## (2b) Who sets +8 (texture placed)? [verified by decompile, Ghidra 8089]

- **Who writes the address and the bytes:**
  - `FUN_1443c4bf0` (caller `FUN_140121f20`) is the texture streamer's arrival callback. It writes the texture
    object's +0x18 (the address: the new mip chain's) and +8 (the resident bytes, `mips << 2` or a size >> 10).
  - `FUN_1443c4d90` (caller `FUN_140122ce0`) releases levels.
  - `FUN_140121c70` (caller `FUN_144fd22d0`) lowers the level and maps the pages through `FUN_1428cb9b0(5, addr,
    size)`.
- **When a batch completes:**
  - `FUN_144fd22d0` and `FUN_140121f20` walk the streamer's batches.
  - A batch completes when a counter reaches the value stored in it: `thunk_FUN_1400065c0() >= batch[0xb]`; and
    `DAT_14a9437ac >= batch+0x88` unless forced.
  - `FUN_1400065c0` polls an object's method at vtable +0x260 and returns `DAT_149c3e0a0`.
  - `FUN_1428cb9b0` calls the same object's +0x250.
- **Is it an answer of ours?** Not shown.
  - Run 14's calls.tsv has no call from those sites into any table of ours.
  - So the object is the game's own, not a device, list or queue of ours.
  - Whether its counter in turn waits on an I/O completion of ours (sys) is not traced.
- **The loader's budget word:** mem keeps the game's own value ("loader budget word: the game's value N MiB (kept,
  as the console does)"), so not that.
- Round 3e's reading stands: with 29 world frames the streamer had little chance to place.

## (3) What the RT-on run must be read for

**Switches:** `VICTORY_RT_OFF` unset, `VICTORY_NATIVE_RT=1`, at this branch (or orch once applied).

| read | expected | means |
|---|---|---|
| `rt: builder used before it was made` (run 14: 1,604, every build answered with no builder) | **0** | the builder was made; above 0: its programs or buffers were refused (the stops below) |
| `rt: builds`, `rt: refits`, `rt: refit made a full build` | builds per frame = the game's | per present: divide by the world's presents |
| `rt: images written at a destination`, `rt: image vertex passes` | about one image per top-level and bottom-level build | 0 with builds above 0: `VICTORY_NATIVE_RT` not set |
| `rt: images not written: the destination has no card buffer with unordered access…`, `rt: rehydrate images not written…` | 0 | the structure reads empty |
| `rt: native ray-tracing registry versions` | above 0 | 0: nothing registered, every ray misses |
| `rt: top levels left out of the registry: gfx made no view of our structure` | 0 | |
| **`gfx: acceleration-structure views (the structure's title address kept…)`** (new) | above 0 | 0: the game made no structure view through slots 18 or 70 (then the words come from somewhere else; read the contract line) |
| `gfx: contract: a view-address word with no buffer view's address behind it` (run 14: 120) | **0** on the tracing passes | above 0: the line now names what gfx wrote at the slot (round 3d detail) |
| `gfx: engine draws that trace with no ray-tracing registry yet` | small (frames before the first build) | |
| R11's rows: `rt: ranges a build reads whose home is a texture`, `rt: geometries left out: a console index or vertex format with no PC form`, `…against Direct3D 12's rules after translation`, `rt: builds not recorded…`, `rt: copies not recorded…` | 0 or small, never a fault | the geometry missing from ray tracing; why vertex data lies in a texture's home is mem's question |
| `rt: contract:` rows (dd908e1) | 0 | each names a build input the console allows and Direct3D 12 does not |
| `rt: geometry address has no home`, `rt: instance descriptions have no home`, `rt: instances naming a structure we never built`, `rt: postbuild destination has no home` | 0 | |
| the debug layer: 1158, 1162 (gate6a's), and any error inside BuildRaytracingAccelerationStructure | 0 | gate6a's lost card |
| the stops: `rt: the builder's device is not gfx's`, `…root signature was refused`, `a program of the builder's was refused`, `a shader of the builder's did not compile`, `the device refused a buffer`, `a buffer of ours could not be mapped`, `a list that is not one of gfx's`, `prebuild sizes asked for with nowhere to put them` | none | |

**The picture.** Shaded surfaces lit by the screen-probe GI and the irradiance cache (`indirect_diffuse_lighting`,
`indirect_light_probes`), and RT shadows on (`rtdirectionalshadows`, `sr_tracing`). The old layer's note (go.ps1):
"against nothing every ray misses, so lights come out unshadowed and probes see sky".

**Risk.** A wrong structure is wrong light, not a hang: every walk loop is capped (LOOP_LIMIT 2^20) and a page
without a copy reads as a miss (R7's statement). A frame may get much slower, since the walks run per lane.

## (4) The console's BVH instruction, both halves (one page)

**What the game has on the console.**
- **Structures:** the console's own BVH in title memory at the destination the game gave the build (Dest), built by
  the console's builder (the `XboxBvhBuilder` DLL, 7 functions; X-708), or rehydrated from stored packs ("stream:
  requests from stored ray-tracing structure packs": 6,974 in run 14).
- **Format** (FINDINGS §3):
  - A header: base+48 the root pointer, base+52/56 the parent-pointer offset.
  - Nodes of 64 bytes; a node pointer = `(base >> 3) + index`, its low 3 bits the kind: 0..3 triangle, 4/5 box (16-
    or 32-bit), 6 instance.
  - 128-byte instance records: a 3x4 transform, ID:24 and Mask:8 at +48, the bottom level's address, ParentNode at
    +116.
- **Instructions:**
  - `image_bvh_intersect_ray` / `image_bvh64_intersect_ray` take one node pointer (32 or 64 bits), the ray (origin,
    direction, inverse direction, extent) and a descriptor whose base is the structure.
  - They return 4 child pointers sorted by distance (box) or a hit distance and barycentrics (triangle).
  - The title's own loop does the walk:
    - shape A, 14 programs: per lane, a 16-entry LDS short stack, parent-pointer restart;
    - shape B, 32 programs: the top level wave-coherent, per lane below.

**What we have on the PC.**
- **Structures:** rt builds a Direct3D 12 structure for each build (ours, keyed by the game's Dest; R11's checks
  first).
  - With `VICTORY_NATIVE_RT=1` it also writes a console-format **image** at the game's Dest in title memory
    (xlate nativert.rs, CONTRACT.md rev 2).
  - TLAS image: a header whose root is "R start"; kind-5 box nodes R start and R next; T nodes over instance indices;
    the console's 128-byte instance records.
  - BLAS image: root V_B, a prefix table, triangle nodes holding the words the title's accept code reads.
  - Host-made nodes carry a marker.
  - The prebuild size answered is at least the image's, so the game's Dest holds it.
- **The registry** (root SRV t249; R7: a 64 KiB empty one before the first build): sorted 64-byte rows of the TLAS
  title address, the game slot of our structure's view (`gfx::structure_view`), the instance count and the image
  address.
- **The instruction:** xlate lowers `image_bvh*_intersect_ray` as inline DXIL (emit/intersect.rs).
  - It does the same float operations as the hardware, and reads the node from title memory by address through the
    memory directory (one lookup per node, two for a 128-byte box). A page without a copy is a miss.
  - A marked node (an image node) is answered by an inline `RayQuery` over our Direct3D 12 structure, found by
    `victory_rt_redirect` from the view-address words (emit/rayquery.rs).
  - So the title's loop runs unchanged, and the hardware does the real traversal.
- **The joint this round fixed:** the redirect's key is the structure view's title address. It is gfx's `views::address` of the table
  entry, which slot 18 left 0.

## Tests

At `a72cd7a` (`--profile diag --offline -j 6`, `VICTORY_WARP=1`, idle priority) [verified]:
- gfx, three runs, each `ok. 68 passed; 0 failed; 8 ignored`;
- host `ok. 34 passed`;
- rt: all suites pass (warp.rs 5 of 5);
- xlate `ok. 403 passed; 10 ignored` and `ok. 11 passed`.


- New test `an_acceleration_structure_view_keeps_the_structures_title_address` (WARP):
  - slot 18 with view dimension 11 keeps `Location`;
  - slot 70 keeps the address after the description when the view names none;
  - both are counted;
  - a copy into the ring carries it.
- Mutation check [verified]: with the slot-18 branch disabled the test fails at "slot 18: the top level's title
  address" (left 0).
