# Lane I1, round 3e: why run 14's first world picture is dark, and what is missing in it

Branch `lane3/i1-dark` (worktree `native-lanes\c-gfx`), from orch 605448b. Nothing pushed, no game or card runs.
One commit, `922aedf` (`git merge orch`: already up to date).

Tests (`--profile diag --offline -j 6`, idle priority) [verified]:
- gfx, three runs, each `ok. 63 passed; 0 failed; 8 ignored`;
- host `ok. 34 passed`.

**Short answer.**
- Run 14 cannot show the console's lighting. It ran with `VICTORY_RT_OFF=1` ("rt: DIAGNOSTIC VICTORY_RT_OFF=1: no
  builder, no structure is built"), and the game's whole indirect-light and ray-shadow chain traces rays. Every
  surface the sun does not reach directly gets that light. In frame 02248 the lit pixels are the sky, sunlit grass and
  a wall patch; everything in shade is near black.
- It also ran before round 3d (orch 32701df), so the view-address words those tracing passes read were still 0.
- The address-0 texture views (21,855) and the 2,649 reads of them are the game's own unplaced streaming textures.
  The console driver composes a real descriptor at base 0 for them. They are not a gfx fault, and there is nothing in
  gfx to make real.
- The world ran at **one present per 5 to 20 s** (presents 2225 to 2253 over 125 s). So every temporal pass ran 29
  times: exposure adaptation, GI probe accumulation, TAA. And the three saved frames show three different scenes
  (green ground at 02243, the house at 02248, near black at 02253).

Ranking (how much of the picture each explains):

| # | what | evidence in run 14 | what it does to the picture | whose |
|---|---|---|---|---|
| 1 | **ray-traced lighting off**: `indirect_diffuse_lighting` (screen probes: `CS_ScreenProbes_TraceRays_RayBinning_BVH…` 233, `CS_FinalGather` 214/216), `indirect_light_probes` (irradiance cache: `CS_Primary_GatherVBuffer` 253, `CS_IrradianceCache_GatherVBuffer` 285, `…ShadowTrace` 298, `CS_GatherAlphaVBuffer` 305), `sr_tracing` (`CS_RaytraceVBuffer…` 863, `CS_RaytraceShadows` 865), `rtdirectionalshadows` (`CS_RTDistantShadowTrace*` 461 to 464), `deferred_tiled` `CS_LaserLightShadowRaytracing` 158 | `VICTORY_RT_OFF=1`; each of these programs' view-address words was 0 (the 120 verdict rows) | the GI (diffuse indirect) and the irradiance cache give no light: shaded surfaces black. RT shadows missing would brighten, not darken; that part is not shown | the switch (orchestrator); the view-address fix is in (round 3d) |
| 2 | **29 world frames, 5 to 20 s each** | presents 2225 to 2253 from 106 s to 235 s; frames 02243/02248/02253 differ | the game's temporal passes have barely run: `avgLuminanceCompute` (histogram exposure, 52 to 65), screen-probe `TemporalResolve` 240, probe shading change signals 259 to 266, bloom TAA history 75 | frame time (the run, not a class) |
| 3 | **unplaced streaming textures read at address 0** | 21,855 slot-70 texture views at 0; ENTRY_AT_ZERO 2,649 on the material passes (`PS_TexturedDeferred` table 1 entries 6, 9, 10; `PS_DeferredTexturedStdNC` table 0 entries 191, 193; `PS_LinearDepthOpaque`; terrain `PS_TexturedDeferred_11edf958`) and `ptfx_CS_FetchWaterTintData` (table 0 entries 251, 252, 256) | those materials sample 0 on the PC (black, alpha 0). On the console they sample a descriptor at base 0; whatever page 0 gives is not known | the game's streamer (below) |
| 4 | **texture layout row** (10,468) | `LightMixOutputCS_Scene_Emitters` 144 (3 entries), `ambient_map` `CS_LightMap*` 46/50, `CS_AmbientMap` 49, `CS_LightMapPropagate` 45, sky `CS_SkyRadianceCache` 553, `CS_CloudMultiScatteringCache` 543, density shadows, rain map, depth pyramid, meshlet culling: read in UAV layout (3) by SRV reads (29 lines), 4 UAV writes on SRV layout (6), 1 on render-target layout (2) | if the card honours the layout, these lighting inputs read wrong. The debug layer gave 1334 x58 and 1047 x321 in the world. "found" is gfx's last recorded layout with the layout model off | lane S |
| 5 | short buffer entries (2,055) | `GpuParticleEmit` `CS_Emit_AppendClearCountBuffer` 187 (16 against 4), `meshlet_culling` `CS_InitTotalCulledMeshlets` 348 (16 against 4), terrain `PS_DeferredTexturedStdNC` 1756 (252 against 248) | a wide load running past the game's own size; the in-bounds dwords survive only if the card checks per dword (round 3d) | the lift (round 3d's note) |
| 6 | screen-door drawn solid (109), Z order forced (29), table entries given a null view (125; 27 draws) | not named in run 14's log | small: edges, dithered fades | named in the next run (below) |

## 1. Ray-traced lighting

- The game's lighting chain, per present, is in pipeline order (run 14's pipeline-uses with the x20 index):
  - the tiled deferred passes (`deferred_tiled` 145 to 158);
  - direct light (`deferred_lighting` `LightMixOutputCS_Scene_Lights` 142, `…_Emitters` 144);
  - the ambient map (`ambient_map` 40 to 50);
  - the cascaded shadows (`cascadeshadows_*` 87 to 119, raster, no tracing);
  - the screen-probe GI (`indirect_diffuse_lighting` 214 to 242);
  - the irradiance cache (`indirect_light_probes` 245 to 305);
  - RT shadows (`sr_tracing`, `rtdirectionalshadows`);
  - then exposure (`avgLuminanceCompute`), bloom, DOF, motion blur, and the `postfx_lut` / `postfx_aces` grading
    bakes.
- **Every tracing pass is on the view-address list.** In each, the words read only as an address (no `view` line for
  those entries in their `.bind`) are read through title memory. xlate's `image_bvh_intersect_ray` walks the title's
  own nodes in title memory by address (xlate emit/intersect.rs).
  - That the 0x101 words are the BVH roots is the likely reading. It is **not checked** against the programs' `use`
    lines this round.
- With `VICTORY_RT_OFF=1` no structure is built at all, so these passes cannot be judged from run 14.
- **Next run:** RT on, at 605448b or later (the CBV address and heap-copy fixes are in). Read:
  - the view-address verdict row;
  - the new contract detail (what gfx wrote at the slot);
  - the frame.

## 2. Frame time

- The world's 29 presents took 125 s.
- Presents 2238 to 2253 came 5 to 25 s apart (the `totals:` lines), and the game keeps its own per-frame budgets
  (streaming requests, probe updates).
- At console speed this is about one second of play after the door. Exposure, GI accumulation and texture streaming
  are all still converging. That a picture this young is dark is consistent with that, but not proof.

## 3. The views at address 0: what they are, on both sides

**Run 14.**
- Of 21,856 "texture views at an address with no texture there", **21,855 are at address 0**. The one other was a
  texture not there yet, and pending.rs keeps it and makes it again ("kept to be made again" = 1).
- They are 256 to 1024 square BC1 and BC7 material textures (formats 71, 72, 98, 99; 9, 8, 7 levels).
- They are made through the world frames: up to log line 174,617 of 233,722; 5 to 1,141 in each 5 s window after the
  door.

**Exe** [verified by decompile, Ghidra 8089]:
- `FUN_14555eb70` (the view object's update):
  - when its +8 word is 0, it copies the per-kind default record `[0x1475e7540 + kind]` with slot 24;
  - otherwise it calls `FUN_144ecc510`, which makes the view at `FUN_144ecc8f0(texture)`.
- `FUN_144ecc8f0`: the object's +0x18 when +0x20 is null, else `(+0x20)->vtable[+0x58]()`, then the remap window
  `[0x149e1dac0..]`.
  - vtable +0x58 is **resource slot 11** (GetGPUVirtualAddress). Run 14's calls: site 0x144ecc936, 7,509 calls.
  - Every game texture is made at a game address (slot 133: 7,849 calls), so slot 11 answers its address, not the
    PC's 0. So address 0 comes from the +0x18 branch: a texture object with no resource placed yet.
  - Which object is passed in (and so what +0x18 is) was **not confirmed** this round. Nor was who sets +8 (the
    callers `FUN_140121c70`, `FUN_1443c4bf0`, `FUN_1443c4d90` were not read).
  - If +8 follows an answer of ours (an I/O completion or a residency reply), that is a fix site.

**Console driver** [verified by decompile, Ghidra 8092]:
- Slot 70 is `D3d12Device_CreatePlacedShaderResourceViewX` → `D3dDevice_CreateShaderResourceView`.
- It writes an all-zero descriptor only when both the resource and its description are null.
- The address at view +0x28 is taken unless it is **-1** (`!= -1` sets the address bit).
- So the console composes a full texture descriptor at base 0, and the program samples GPU page 0.
- We give a null view (zeros). The two agree only if page 0 reads as zeros on the console, and that is not known.

**So nothing in gfx is wrong to make real here.** The texture has no placement in the game's own state. The game's
default-record branch is for +8 = 0, so substituting it would be a stopgap; not done.

Whether they would be placed by the time they are read on the console is a question of the streamer's progress per
frame (section 2). The new counter measures it:
`gfx: view slots holding a texture view at address 0 made again with an address`. The first 16 lines say how many
presents it took.

## 4. Layout row

- 34 distinct lines, on the lighting inputs listed in the table: emitters, ambient map, sky and cloud caches,
  density shadows.
- Most are a texture last recorded in the UAV layout and read through an SRV: a compute writer, then a reader,
  with no barrier gfx saw between them.
- With the layout model off, gfx's record may not be the card's. The debug layer's 1334 x58 (world presents 2225 to
  2252) is the card-side count.
- Lane S's model (`VICTORY_LAYOUTS=1`, run 13) is the place to settle it.

## 5. Rows not named in run 14's log, now named for the next run

- `gfx: a screen-door draw drawn solid: pipeline P (programs): its pixel program has no fade form | its fade form has
  no pipeline` (first 16).
- `gfx: a null view given at table T entry E (never written | its host slot taken by another game slot) of program K`
  (first 32). The "taken by another game slot" lines are the ring fold (lane I2's F14).
- Z order (29): `list slot 75 (force Z order) with 0x1`, logged once. The program is not named. On the console the
  pixel program's order is forced; gfx keeps the default.

## What changed (commit below)

- lib.rs `zero_watch`:
  - slot 70's texture views at address 0 are remembered by slot;
  - when the same slot is made again with an address, it is counted (`AT_ZERO_PLACED`, verdict row) and the first 16
    are logged with the presents between.
- lib.rs: the screen-door-solid draws are logged with their programs (first 16).
- engine.rs: the null-view fills are logged with table, entry, cause and program key (first 32).
- Test `a_view_slot_at_address_0_made_again_with_an_address_is_counted`.

## Owed

- The `use` lines of one tracing program, to confirm the 0x101 words feed the BVH walk.
- The callers of `FUN_14555eb70`, for who sets +8.
- Whether GPU page 0 is mapped for the title on the console.
