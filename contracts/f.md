# Contracts, lane F: ray tracing (2026-11-28)

**Totals: 446 rows. MATCH 30, MISMATCH 320, UNKNOWN 96.**

| part | rows | MATCH | MISMATCH | UNKNOWN |
|---|---|---|---|---|
| A. The builder's 7 exports and what each call carries | 24 | 14 | 0 | 10 |
| B. Prebuilt structures (`*_bvh4` packs) | 3 | 0 | 0 | 3 |
| C. Structure layout in memory: what walks read against our images | 22 | 16 | 1 | 5 |
| D. Walk sites (397 in 64 programs), one row each in `f-sites.tsv` | 397 | 0 | 319 | 78 |

- One MISMATCH was found on paper and fixed: C11, the instance record's +116, in lane/f-rt 044c986. It is counted as fixed (MATCH) above; the open C mismatch is C19.
- D's 319 MISMATCHes are one defect class: the HT walk over images. Its fix is job 2 (the plain form for shape B), or the HT miss itself.
- D's 78 UNKNOWNs are one class too: the plain form, built and validated, waiting for its card proof.
- The UNKNOWN queue is A6, A7, A10-A13, A15, A17, A22, A23, B1-B3, C3, C15, C16, C20, C21 and D's 78.

Sources:
- the game: lane X's `exe\answers\F-01.md` (X-80..X-88), F-04/F-05 (X-436, X-471..X-475), F-02 (X-220..X-224);
- the kit's own headers (`XDXRStandaloneTraverse*.hlsli`, layout constants; read here, not copied);
- the walk programs' code (`contract_rows` in `crates/xlate/tests/lane_f_sites.rs`, the `fields` and `ors` columns of f-sites.tsv);
- ours: `crates/rt` (lib.rs, builder.rs, patch.hlsl) and `crates/xlate` (nativert.rs, rtplain.rs, emit/rayquery.rs).

Addresses stay in exe\answers; this file names functions only.

## A. The builder's exports (7 names, X-80: 1 + 1 + 10 + 3 + 2 + 4 + 8 code sites)

| # | contract | the game expects | we give | evidence | status |
|---|---|---|---|---|---|
| A1 | ctor: the object | 0x18 bytes of the game's own; the DLL writes +0, +8, +0x10, and the game never reads them (X-81) | one pointer at +0, +8 and +0x10 zeroed | warp.rs `Game::new` asserts it | MATCH |
| A2 | ctor: the device | the game's device | gfx's real device; with none, the object is zeroed and every call is answered as for no builder (named, the run goes on) | lib.rs `ctor`, `at::make` | MATCH |
| A3 | dtor | frees the object | frees the builder, clears the object | warp.rs `Drop for Game` | MATCH |
| A4 | Batched2X: entry stride | 0x50 per entry (X-82) | `BatchedDesc2` is 0x50 | rt `the_console_layout_is_0x50_bytes` | MATCH |
| A5 | Batched2X: +0x30 count, +0x38 records of 16 bytes {u64 dest, u32 type} | X-82 | `num_postbuild` at +0x30, `postbuild` at +0x38, the D3D12 postbuild desc (16 bytes) | repr(C) layout; size test | MATCH |
| A6 | Batched2X: +0x40/+0x48 tuning records | X-82: not read | ignored, counted ("build-quality hint records ... ignored") | builder.rs `STREAMS` | UNKNOWN |
| A7 | Batched2X: build flags | the game's (console bits above 0x3f possible) | Direct3D 12's kept, others dropped and counted | builder.rs `FLAGS_DROPPED` | UNKNOWN |
| A8 | Batched2X: refits (PERFORM_UPDATE) | an update of the same structure | a D3D12 update; a full build when the source is missing or not updatable (counted) | warp.rs `build_refit_compact_rehydrate_and_query_agree_with_the_processor` | MATCH |
| A9 | Batched2X: postbuild COMPACTED_SIZE, CURRENT_SIZE, SERIALIZATION | the sizes, at the given dest | emitted (COMPACTED through our own slot, then copied) | warp.rs, same test (compaction) | MATCH |
| A10 | Batched2X: other postbuild types (0x10?) | X-82: the branch not confirmed | not answered, counted | builder.rs `POST_TYPE_IGNORED` | UNKNOWN |
| A11 | Batched2X: Dest 256-byte aligned | the DLL throws otherwise | keyed by Dest, not checked | none: the first-use check below | UNKNOWN |
| A12 | Batched2X: instance descs as an array (not pointers) | the game's layout is not read | the array answered; pointers counted, not answered | builder.rs `INST_LAYOUT` | UNKNOWN |
| A13 | Batched2X: instances naming a structure never built | not read | counted, left out | builder.rs `INST_NOT_FOUND` | UNKNOWN |
| A14 | Batched2X: geometry bytes | at their game addresses | mem's home, told to stream first (a bind); a short home leaves that geometry empty, named | lib.rs `mem_home` | MATCH |
| A15 | Prebuild: a null out | the DLL throws E_INVALIDARG (X-84) | stop! (named, the run goes on) | lib.rs `prebuild` | UNKNOWN (whether the game ever passes null is not read) |
| A16 | Prebuild: sizes | sizes that fit what is built there | the PC driver's, raised to the image's size with images on | builder.rs `prebuild`; PLAN section 8 | MATCH |
| A17 | Prebuild: the 16-byte stream desc | X-84: copied by the DLL | ignored | lib.rs `prebuild` | UNKNOWN |
| A18 | Copy: mode | COMPACT (1) only, a literal at both sites (X-83) | COMPACT, and clone | warp.rs (compaction) | MATCH |
| A19 | Copy: other modes | never passed (X-83) | counted, not answered | builder.rs `COPY_MODE` | MATCH |
| A20 | Rehydrate: result | the game goes on only on S_OK | S_OK; E_INVALIDARG only for a null blob or Dest | lib.rs `rehydrate`, builder.rs | MATCH |
| A21 | Rehydrate: null blob or Dest | the game skips such entries itself (X-86) | E_INVALIDARG for the call | X-86 | MATCH |
| A22 | Rehydrate: the geometry | the descs' `pGeometryDescs` hold the source geometry (X-87: needs a run) | rebuilt from the descs; counted found / not found, with geometry pointer, vertex and index addresses | builder.rs `REHYD_*` | UNKNOWN |
| A23 | Rehydrate: room at Dest | Dest holds the stored blob's size | the image only if it fits the blob's room, else the structure reads empty (counted) | builder.rs `IMAGE_NO_ROOM` | UNKNOWN |
| A24 | Set64BitMortonCodes | the game ignores the result (X-696) | counted, no effect | warp.rs `batched2x_and_morton_codes_by_their_exports` | MATCH |

## B. Prebuilt structures (`*_bvh4` packs)

| # | contract | the game expects | we give | status |
|---|---|---|---|---|
| B1 | `core_bvh4` (8.3 GB), `shared_minigame000_bvh4` (62 MB), `story000_bvh4` (5.6 KB): dehydrated console BVH blobs, passed to Rehydrate by GPU address | after Rehydrate, Dest holds a structure its walks can walk | rebuilt from the descs, plus an image when it fits (A22, A23); the blob's bytes are never read | UNKNOWN |
| B2 | the blob header: hdr = [+0x20] - [+0x28] (0x38 if below), then bit 24 of the u32 after it (the kit's `Flags_Dehydrated`, 0x01000000) decides whether the game rehydrates the entry (X-86) | the pack's bytes, unchanged, at the GPU window the game translates | lane E delivers the bytes; rt does not touch them | UNKNOWN (lane E's row) |
| B3 | the blob read on the processor through the game's GPU-to-CPU window (X-86) | the window covers the blob | mem lane | UNKNOWN (lane B's row) |

## C. Structure layout: what the walks read, against our images (`xlate::nativert`, patch.hlsl)

Node pointer = ((byte offset >> 6) << 3) | type; types 0-3 triangle, 4 box16, 5 box32, 6 instance (X-473). The fields read come from f-sites.tsv: shape A reads +48, +52, +56 and +116; 50 of them also +60. Shape B reads +48, +52, +56; 298 also +60; 3 also +112. Loads whose base is not an `or` are listed as `?+k`.

| # | field | the kit's meaning | ours | evidence | status |
|---|---|---|---|---|---|
| C1 | TLAS header +48 | root node | R start | kit walks over images (card, all four) | MATCH |
| C2 | header +52 / +56 | offset to the elements / to the parent table | the first instance record / a table answering NONE | 6662163, `every_climb_ends_the_walk` | MATCH |
| C3 | header +0 flags | version and flags (BottomLevel 0x80000000, Compressed_For_GPU 0x00080000, Dehydrated 0x01000000, kDOP 0x00F00000) | the image marker 0x544E5256, which sets Offline, Updateable, Compressed_For_GPU and kDOP bits | no walk was seen reading +0 through an `or`; `?+0` loads are not traced | UNKNOWN |
| C4 | header / BLAS +60 | compression params | 0 (none; the VBuffer walkers test bits 24-29) | `BLAS_HEADER_WORD_AT` | MATCH |
| C5 | instance +0..+47 | object-to-world | the game's desc | `instance_record` | MATCH |
| C6 | instance +48 | InstanceID:24, Mask:8 | desc word 12 | `instance_record`; patch.hlsl | MATCH |
| C7 | instance +52 | contribution:24, flags:8 | desc word 13 (its flags kept; the walks cull with them) | patch.hlsl | MATCH |
| C8 | instance +56 | internal flags and root node pointer | V_B (5), no internal flags | `instance_record` | MATCH |
| C9 | instance +60 | BLAS address >> 8 | our image of that BLAS | images.rs (card bytes against processor) | MATCH |
| C10 | instance +64..+111 | world-to-object, packed: the translation first | the inverse, packed so | `instance_record_inverts_its_transform` | MATCH |
| C11 | instance +116 | ParentNode: ShortStack's restart climbs to it when a BLAS's stack runs empty (all 78 shape A walks read it) | was 0, a pointer to the header's slot; **now R next** (what would have been popped) | 044c986, `a_climb_from_an_instance_goes_on_at_r_next`, images.rs | MATCH (was MISMATCH) |
| C12 | instance +112, +120 | instance index; compression params | index; 0 | `instance_record` | MATCH |
| C13 | leaf +0..+35, +48, +52, +56, +60 | vertices; geometry index and flags; base primitive; primitive 2; barycentric remap | three vertices; g << 8, flags; p; NONE (one triangle a node); TRIANGLE_ID | images.rs | MATCH |
| C14 | leaf +36..+47 | the fourth vertex (a node's second triangle) | the marker (no second triangle: +56 NONE) | nativert | MATCH |
| C15 | BLAS (V_B) +0 flags | BottomLevel bit expected | 0 | no read seen through an `or` | UNKNOWN |
| C16 | BLAS +4, +8, +16..+23 | size in 64-byte nodes, CRC, scene bounds | counts, the marker | no read seen | UNKNOWN |
| C17 | box32 +0..+111 | children, bounds | children, the widest bounds | kit walks over images | MATCH |
| C18 | box32 +112..+127 | padding | the marker, kind, parameter (the box test does not read them) | nativert | MATCH |
| C19 | HT: the climb when its per-lane BLAS stack runs empty (FindParentNode) | parents through the table | NONE everywhere: the walk ends | kit_ht over images misses 294,912 of 921,600 rays; 6662163 changed nothing | MISMATCH (cause open) |
| C20 | iteration budgets (SetMaxNumIterations from a cbuffer: 4 plans) | the walk's own budget | the image form keeps the title's; the plain form has none (a PC query has none) | values not captured | UNKNOWN |
| C21 | the walks' LDS stacks (8 entries a lane in HT) | per-lane ranges of the group's LDS | the plain form removes them; the image form keeps the title's | not checked | UNKNOWN |
| C22 | every pointer we write stays in the image; records are 128 bytes inside `tlas_image_size` | reads never run past the structure | true by construction | nativert tests | MATCH |

## D. Walk sites: `contracts\f-sites.tsv` (397 rows; game facts, outside every tree)

Columns: program (translator hash), loop, shape, wave, mask, plain-form plan, hit form, the fields read, the `or` literals, status, why.

| class | sites | status | why |
|---|---|---|---|
| shape A (per-lane), plain form built | 78 (wave32: 56, wave64: 22; first-hit: 9) | UNKNOWN | built; translates and validates; card proof owed (probes kit_ss_ahs, _m, _f) |
| shape B (HT), image form | 319 (65 with a mask the site finder cannot read) | MISMATCH | the HT walk misses on the card; plain form: job 2 |

## First-use checks (diag and test builds; `VICTORY_CONTRACT=0` off; never a stop)
At each Batched2X, copy and rehydrate (and the image plan behind prebuild's sizes), the first time each kind and shape is seen: Dest off 256 bytes (A11), build flags outside Direct3D 12 with the bits named (A7), a postbuild type not answered (A10), tuning records present (A6), instance descs as pointers (A12), a copy mode other than COMPACT (A19), a rehydrate desc without its geometry (A22), and an image that does not fit what the game's prebuild gave room for (A16, A23). Each is counted ("rt: contract: ..."), logged once, and broken on purpose in a test. Status: built, lane/f-rt dd908e1: crates/rt/src/contract.rs, hooked in lib.rs `at::build` / `at::copy` / `at::rehydrate` and builder.rs `image_plan`; tests `a_build_the_game_can_pass_breaks_nothing`, `each_broken_build_contract_is_named`, `a_rehydrate_without_its_geometry_is_named`, `a_mismatch_is_reported_once_a_shape`; the BatchedDesc2 offsets (+0x30/+0x38/+0x40/+0x48) and the 16-byte postbuild record asserted in lib.rs. Walk-side checks (D rows): not yet.
