# PC legality of the game's calls (lane C, 2026-11-28, lane/c-gfx 81940d8)

The owner's rule says a fix must hold for the whole game. So each rule below sits at the one place every call of its kind passes, and covers the whole class, not one site.

Columns:
- **where**: the rule's place in the code.
- **test**: the WARP debug-layer test, taken from a run's real arguments where one exists.
- **state**: DONE or OPEN. OPEN rows are the queue, ordered by what the world reaches first.

## Views (every view passes viewcache::srv/uav/cbv; buffer views go first through lib.rs dev_create_srv/uav/cbv)
| rule (debug layer id) | where | test | state |
|---|---|---|---|
| buffer view past its buffer (31, 345) | viewcache fit_buffer: cut to the buffer; null if it starts past the end | world: slots 18/19, gate5g shapes | DONE 679ca5e |
| buffer view of 0 elements (345) | viewcache: null view (EMPTY) | world (wholly past) | DONE |
| raw view not on the 16-byte line (31) | raw_span: the line below, remainder to the table; viewcache OFF_LINE guard as a net | world: gate5n words | DONE fd9bd35. Engine programs must add the remainder: t244, 11fff0e, lane G **OPEN** |
| format and stride together (28, 342) | title_buffer_form; null_srv/null_uav forms | unit (title_buffer_form) | DONE |
| view dimension vs resource dimension | viewcache fits: null (MISFITS, logged per shape) | none | DONE, untested |
| format outside the texture's family | format_fits: null; textures made with their cast class | every_class_is_castable_on_warp | DONE |
| second plane on a one-plane texture (344) | one_plane: PlaneSlice 0 | planar tests | DONE |
| CBV off 256 / over 64 KiB | viewcache::cbv: null; port 5: raw views | none | DONE |
| UAV on a texture whose flag was dropped | uav_on_dropped: twin or null | game start (UAV_ON_DROPPED) | DONE |
| more live views than the heap holds | views.rs: the game ring folded onto whole host chunks (54 of 108 on the 3080); RING_REUSED_SOON | ring_size unit | DONE 81940d8. The folded path is untested end to end (WARP holds 2^21): **OPEN** test |

## Barriers (every barrier passes list_enhanced_barriers or list_barrier)
| rule | where | test | state |
|---|---|---|---|
| sync NONE on a side with an access, then used in the same submission (1417) | SYNC_ALL on that side | world: buffer pair | DONE |
| texture side with NO_ACCESS needs sync NONE unless layout UNDEFINED (1331), and is then unusable in the submission (1417) | COMMON layout: ACCESS_COMMON + SYNC_ALL (PARKED_COMMON); other layouts keep NONE (NO_ACCESS_KEPT) | world: the logs' PRESENT park and take-up | DONE 152e2f8 for COMMON. **OPEN 1**: gate5n's pair on subresources 0 and 1 in another layout; gate5o's NO_ACCESS_KEPT lines name it. Rule: the layout's own access + SYNC_ALL |
| legacy barrier on a texture not in COMMON (1350) | none: the present's and the twin's legacy barriers assume COMMON | none | **OPEN 4**: present and read-back on enhanced barriers from the recorded layout |
| layout invalid for the list type (1334) | console_layout: 31 → COMMON, 32 → GENERIC_READ | layout_31_pair_on_this_runtime | DONE |
| target/unordered layout on a texture without the flag | FLAGLESS_LAYOUTS (common), DEPTH_WRITTEN | game start | DONE |
| legacy StateBefore mismatch | legacy_state tracked for card buffers only | world (indirect) | OPEN, low: not seen on textures |

## Copies (slots 15, 62, 85, 86 and textures.rs)
| rule | where | test | state |
|---|---|---|---|
| texture copy of unlike formats (874) | copy_unlike: stand-ins, and 2-byte footprints of a 32-bit depth plane (DEPTH_PLANE_UNLIKE) | world: X-710 shape | DONE 509fc3b |
| copy onto itself | list_copy_resource_86: left out (SELF_COPIES) | world: X-710 call | DONE c644b41 |
| footprint off the 512/256 lines | real_location: left out, named | unaligned_footprints_copy_both_ways_on_warp | DONE |
| buffer copy across homes or past its end | list_copy_memory: named, skipped | none | DONE |
| copy out of a texture's home | c4: read back in list order before the game's signal | world: pattern read-back | DONE bc3b037 |

## Indirect and dispatch
| rule | where | test | state |
|---|---|---|---|
| argument buffer not in INDIRECT_ARGUMENT (538) | indirect::execute moves it for the call (ARGUMENT_STATES) | world: copy-state records | DONE |
| count buffer not in INDIRECT_ARGUMENT | indirect::execute moves it with the argument buffer | world: copy-state count buffer | DONE 963c821 |
| console argument 0x69 (the kit's DISPATCH_SINGLE: three counts plus the signature's dispatch flags) | answered as DISPATCH; flags and first 8 executes logged (81940d8) | world | **OPEN 3**: with flag 0x20 the counts are threads. Needs the counts converted to groups, as slot 80 does |
| MaxCommandCount over 65,535 | named (BIG_COUNTS) | none | DONE (named) |
| Dispatch over 65,535 a side | clamped; engine runs split x | none | DONE |
| DispatchMesh over 65,535 a side or 2^22 in all | left out, named (MESH_OVER) | world: slot 129 | DONE 81940d8 |
| draw or dispatch with no pipeline | ready / lacking: skipped, counted | game start | DONE |

## Queues and lists
| rule | where | test | state |
|---|---|---|---|
| list type | pcrange::list_type | game start | DONE |
| list executed again before its last run ended | submit waits (RUN_AGAIN_WAITS) | none | DONE |
| reset of a list still queued | list_reset waits | world (gate) | DONE |
| query type the PC lacks | pcrange::query_type: left out | none | DONE |

## Surviving a device removal (the last line of defence)
Surviving one means making a new device and swapping a new real object in behind every object the game holds.

**Why it's feasible.** gfx already sits behind every object the game holds: the game only ever has our Obj, and Obj.real is the PC object.

**What gfx already records:**
- each resource's game description (game_desc) and its address (at);
- each pipeline's description key (and bound.tsv), though the description bytes themselves live only until made;
- root signature blobs (re-made on the new device);
- every view: the mirror heap, plus viewcache's description words.

**What is missing:**
- each pipeline's Owned stream, kept past its make;
- a per-host-slot record of the view written there, because the mirror is a CPU heap of the old device and cannot be copied to a new one;
- fences re-made at their last completed value;
- the game's fence cells kept counting.

**What survives:**
- game memory homes (processor memory, opened as heaps again);
- streamed textures, which stream re-uploads from game memory.

**What is lost:**
- everything only on the card: targets, GPU-written buffers, acceleration structures, and the frame in flight. Targets come back the next frame. Data the game builds once on the card (lookup tables made at load) would stay wrong until the game rebuilds it. That is the real risk.

**Cost.** Not hopeless, and not a quick fix. The limiter is proof, not code: a WARP test that removes the device mid-world (ID3D12Device5::RemoveDevice) and carries on drawing correct pixels, per object kind.

**Conclusion:** keeping the stream legal (this table) stays the first defence. Recovery can be built kind by kind behind a switch once OPEN 1–4 are closed.

---

# PC legality: the old layer's rules against ours (lane C, 2026-11-28)

This file checks every row of OLD-LAYER-PC-LEGALITY.md against gfx on lane/c-gfx at f2209ad (two batches: e9c2968, f2209ad).

Each row is marked one of four ways:
- **DONE**: done in ours (where).
- **N/A**: not applicable to our direct design (why).
- **NAMED STOP**: a stop by name, the same as a refusal. It is not silent, but the game ends.
- **TO DO**: still open.

Our design, in short:
- We create everything eagerly at the game's own call.
- Buffers are views of mem's homes.
- Views are made at the game's view call. A misfit view gets a null view of the same kind.
- An unhooked method slot is a named stop that names the slot (`stops!`).

## Rows

1. Device feature level: N/A. Our device is the PC's. The game's feature questions are not answered by an answer table; the game has never called device slot 13 in our runs, and calling it would be a named stop.
2. Feature support answers: N/A, same reason as row 1. The title asks through console slots we hook (config knob 49 and the others) and gets real answers.
3. Descriptor sizes: DONE (`dev_increment_size`: the game is told 32, the views heap maps real slots).
4. View heap size: DONE. views.rs holds 1,000,000 host slots, plus the engine slot table's 2^21-entry remap. Game slots past the cap go through the remap.
5. Sampler heap 2048: DONE (`dev_create_heap`: the shader-visible sampler heap is made at the PC's size, with lane D's static-sampler table at the top).
6. Unwritten slots: DONE for engine programs: the slot table maps unmapped game slots to null views (`views::null_slot`).
7. Dynamic slots: N/A. We rebuild no tables per draw.
8. No heaps set at a draw: TO DO (low). Never seen; the game sets its heaps (slot 32) before every draw we have logged. Ours would bind the slot table only.
9. Queues and lists: DONE, differently. The game's queues and lists keep their own types (DMA becomes copy, `pcrange::list_type`).
10. Root signature flags: DONE (`pcrange::root_flags`).
11. Root signature bind: DONE. Engine pipelines bring their own root signature (engine.rs). The game's own signature is used for the rest.
12. Memory heaps from the game's description: N/A. mem owns memory. Device CreateHeap is unhooked (a named stop) and has never been called.
- 12a. Unmapped device methods: NAMED STOP per slot. CreateReservedResource included.
- 12b. Descriptor heaps: DONE (`dev_create_heap`; the placed view heap goes in the game's hooked memory).
- 12c. Descriptor copies: DONE (`dev_copy_descriptors_simple`, views.rs).
13. Placed resources: N/A. The game places through slot 133 at game addresses (`dev_create_at`). PC CreatePlacedResource is a named stop.
14. Allocation sizes: DONE (`dev_allocation_info`/`1`: console sizes, lane B).
15. Buffer creation: DONE, differently. Buffers are mem's homes; views and root arguments are made on them.
16. Lazy creation: N/A. We create eagerly, so every creation rule fires at boot. That is why both batches went in.
17. Texture heap: DONE. Target and written textures go on card DEFAULT heaps. Processor-fed ones go in mem's pieces or through stream.
18. Texture layout field: DONE (`pc_layout`: the driver's choice, logged).
19. Texture alignment: DONE in f2209ad (`pc_desc1`: Alignment 0).
20. Resource flags: DONE (`pcrange::resource_flags`: the PC's 0x7f, the console's 0x80 becomes 0x100, the rest dropped and logged).
21. Depth with the unordered flag: DONE (`pc_desc1` drops the flag; twin.rs).
22. D16S8 formats: DONE (`pcrange::format_number`: 118..120 become 45..47 everywhere a format passes).
23. Formats 86, 115, 67 (and 85) as target or written: DONE. The 85/86/115 stand-in was already in; 67 to R16G16B16A16_FLOAT came in e9c2968 (`stand_in`, `packed_form`).
24. Format 85: DONE (in the same stand-in table, to R8G8B8A8).
25. Console-only formats 116, 117, 189..191: NAMED STOP (`pcrange::format` names the format). DECIDED: keep the stop. A stand-in for these needs stream to convert the texels (lane E), and none has been seen in any run.
26. Typed depth read by shaders: DONE. Every texture is made with its cast class (`casts`), so the PC takes R32_FLOAT and R16_UNORM reads of D32 and D16.
27. sRGB with the unordered flag: DONE. The flag is kept through the cast class (`caps::allows`). Views as in row 48.
28. Clear value format: DONE in e9c2968 (`pc_clear`: the PC's number; the stand-in's where the texture is made in one).
29. Clear value use: DONE. Passed on committed and placed creation alike.
30. Clear value mismatch: DONE in e9c2968. Kept only on target and depth textures, in the texture's family, and in a format the card can target. Counted.
31. Initial state console bits: DONE (`pcrange::state`).
32. Texture states with buffer bits: DONE for legacy creation and legacy transitions (`pcrange::legal_for`, e9c2968 and f2209ad). Enhanced barriers carry no such bits.
33. States against flags: DONE.
   - Legacy creation and transitions: `legal_for`.
   - Enhanced barriers: target or unordered layouts on a texture whose flag the card refused take the common layout. Depth textures take depth-write, or their twin.
34. Write states combined: DONE in e9c2968 (`pcrange::state`: the write state alone).
35. Initial layout: DONE. Layouts are forwarded (`console_layout`: 31 and 32 mapped). A depth texture created in the unordered or target layout starts common (twin) or depth-write.
36. Resource at an address: DONE (`dev_create_at`).
37. Sample desc: DONE in e9c2968 (Count at least 1, Quality 0).
38. Depth+UAV twin:
   - DONE for one-plane R16 and R32 (twin.rs, 5b455b3, 376c74c).
   - DONE for the stencil families (lane C, after 750a01e): D32S8 a twin per plane (R32, R8), D24S8 a stencil twin (R8). The PC copies each plane straight to its colour twin (WARP test), so no footprint staging is needed.
   - Still null and counted: a UAV on the depth plane of D24S8 (the console's 16-bit D16S8 made 24-bit). Its form would be a conversion pass.
39. Pooled textures: N/A. We do no pooling.
40. Aliasing barrier on our own textures: N/A. We record none of our own.
41. Texture contents (detiling): N/A for C. That is stream (lane E).
42. Deferred views: N/A. Views are made at the game's call; misfits are null.
43. View format words 118..120: DONE (`pcrange::format` in viewcache).
44. SRV of a texture that denies them: DONE in f2209ad (null, counted). A UAV without the flag: null, or the twin (`uav_on_dropped`).
45. Typed depth SRV: DONE. Cast class (row 26) plus row 49a.
46. View format of another family: counted and named in f2209ad (`texture_view_format`). TO DO: make such a view null once a run names one. The cast-class table may lack a legal format, so a null now could break good views.
47. Typed resource, other member: DONE (cast class).
48. sRGB UAV: DONE in f2209ad (29 to 28, 91 to 87, 93 to 88).
49. No view format: DONE in f2209ad (the texture's own format).
- 49a. Depth-format SRV on a typeless copy: DONE in f2209ad (40 to 41, 55 to 56, 20 to 21, 45 to 46).
50. Stand-in targets' views: DONE (`packed_view`, now for 67 too).
51. Stencil-plane UAV: DONE (the stencil twin, R8_UINT, plane slice 0).
52. Depth-plane UAV: DONE (twin; R16_UNORM or R32_FLOAT; no desc gives a 2D array over all slices).
53. MSAA depth UAV: DONE (no twin; null; counted).
54. SRV mips on partial copies: N/A. We keep no partial copies.
55. Placed texture UAV: DONE (`dev_uav_at`: views at game addresses).
56. Empty buffer view: N/A (raw spans over homes).
57. Buffer view base: DONE (`title_first`, `raw_span`, `part_at`).
58. Structured to raw: DONE for engine runs (`title_buffer_form`). The title's own form is used where its start lies on its element's line; otherwise raw, counted (ENGINE_RAW_VIEWS).
59. Buffer view checks: DONE (`title_buffer_form`; orch's stopgap drops the stride on a misfit). Lane D asked whether such views can use the raw twin instead.
60. Buffer SRV mapping: DONE. Forwarded, and the PC accepts it.
61. Buffer UAV counter: NAMED STOP (`dev_create_uav`: "a buffer view with a counter"). Never seen.
62. Raw twins: DONE (the port-5 twin run in the slot table).
63. Buffer view on a texture: DONE in e9c2968 (null, counted).
64. CBV alignment: DONE (port 5: constants are raw views on 16-byte lines; real CBVs are refused by name off 16).
65. CBV size: DONE. Port 5 has no limit; with real CBVs, over 64 KiB is a named stop.
66. Null views by kind: DONE (`null_srv`, `null_uav`, `raw_*`: the title's dimension is kept).
67. RTV/DSV desc formats: DONE (`pcrange::format` + `packed_view`). TO DO (low): an RTV with no desc on a typeless texture (never seen).
68. Null RTV slots: DONE (null view with a format; slot kept).
69. DSV read-only flags: DONE (forwarded; the PC accepts them).
70. Console sampler: DONE (`console_sampler`). NaN LODs fixed in e9c2968.
71. PC-layout sampler: NAMED STOP (PC slot unhooked; the game uses console slot 61).
72. Static samplers: DONE (lane D, engine).
73. PSO stream numbering: DONE (`pcrange::stream`: console AS/MS moved to the PC's; places checked).
74. PSO subobjects: DONE (`pcrange::stream` checks each fixed place).
75. Plain PSO desc: NAMED STOP (unhooked; the game uses streams).
76. Console PSO calls: DONE. Slots 57/67 are answered "failed" so the game falls back; slot 55 variant.
77. HS/DS/GS stages: DONE for GS (lane G, legacy_gs). HS/DS: the stream place check refuses them by name.
78. Host root signature: N/A (engine.rs's own per pipeline).
79. PSO RT formats: DONE in e9c2968 (stand-ins where the card cannot render the title's format).
80. PSO DSV format: DONE (118 becomes 45).
81. Input layout formats: DONE (`pcrange::stream` refuses console-only formats by name; APPEND_ALIGNED is the PC's own).
82. Integer RT blend: DONE in e9c2968. Blending is turned off on integer targets; when one blend serves all targets, target 0's blend is spread first. Unit test included.
83. RT format mismatch: DONE in 750a01e (`check_targets`: the pipeline's variant in the bound formats, made at the first such draw from the pipeline's kept stream). TO DO (low): indirect draws are not checked; a fade-form draw takes the pipeline's own formats.
84. Depth bounds in PSO: DONE (the 3080 supports it; the stream is forwarded).
85. PSO topology type: DONE (rect becomes triangle with the rect geometry program; quads are a named stop).
86. Mesh PSOs: DONE (lane G).
87. Mesh outputs: DONE (lane G: trim and packed forms).
88. Rasterizer, sample mask, strip cut: DONE for the ranges `pcrange::stream` checks (fill, cull, conservative). The rest is forwarded.
89. Transition barriers: DONE (`list_barrier`: states the PC's; split parts).
90. Same-state transitions: DONE in f2209ad. Left out where both sides agree after `legal_for`.
91. Buffer barriers: DONE (forwarded; the PC accepts them).
92. Game aliasing barriers: DONE in f2209ad (made for every resource).
93. UAV barrier on a depth texture: DONE.
   - Enhanced barriers: twin.rs rewrite.
   - Legacy barriers: the twin, or every resource (f2209ad).
94. Enhanced barriers: DONE (forwarded with layout maps, twin rewrites and flag rules).
95. Pipeline syncs: DONE (`list_cache_control`: no PC action).
96. CopyResource between a stand-in and a title-format texture: DONE in e9c2968 (not copied; counted and named).
97. CopyTextureRegion from a buffer footprint: DONE (`real_location`: part offsets; unrestricted pitch).
98. CopyTextureRegion between textures with a stand-in mismatch: DONE in e9c2968 (as row 96, including footprints in the title format).
99. Read-back copies: DONE (footprints into homes). A memory copy out of a texture's home is orch's counter.
100. Buffer copies: DONE (`list_copy_buffer_region`, `list_copy_memory`).
101. ResolveSubresource: DONE (list slot 19, X-699): the given format; the dst's own where it stands in or the PC cannot resolve it. The old run never called it.
102. Clear RTV with more than 16 rects: DONE in e9c2968 (split into calls of at most 16).
103. Clear DSV: DONE in e9c2968 (flags & 3; rects as row 102).
104. IA topology: DONE (17 becomes a triangle list with the rect program; 6/18/19/20 are named stops).
105. Rect draws: DONE (the rect pipelines' geometry program).
106. Vertex buffers: DONE (draw.rs on homes).
107. Index buffer: DONE (forwarded on homes; format R16/R32 only, as the console's).
108. Render targets bind: DONE.
109. Root CBV: DONE (port 5: root CBVs bound as root SRVs).
110. Root SRV/UAV: DONE (root descriptors on homes).
111. Depth twin uses: DONE (copies at the layout changes, twin.rs).
112. Table CBVs: DONE (port 5 raw views).
113. Dispatch over 65,535: DONE.
   - Engine runs split x with a group base.
   - Since e9c2968: y and z, and x outside engine runs, are cut there and counted.
114. DispatchX thread dimensions: DONE (X-699: flag 0x20, counts are threads): groups = ceil(n / the program's group size). TO DO (lane D): a bound so the last group's threads past n do not run.
115. Mesh dispatch: DONE (lane G; `list_dispatch_mesh`).
116. ExecuteIndirect: DONE for the console's 0x69 as dispatch and for engine arguments (indirect.rs). TO DO (low): GPU-side clamps of the argument records (65,535 groups).
117. Depth bounds: DONE (List1, clamped and ordered).
118. Viewports, scissors, blend factor, stencil ref: DONE (forwarded; the PC accepts the console's values).
119. Queries: DONE (real queries; timestamp begins dropped).
120. Memory writes and waits: DONE (`list_wait_memory`, slots 71/72).
121. Ignored list methods: DONE (shading rate, hints, breadcrumbs: counted).
122. Unmapped list methods: NAMED STOP per slot. Lane X (X-699): the old layer's run into the world called 50 list and 35 device slots, all hooked by gfx. The slots it never called stay named stops (ClearUAV, DiscardResource, SetPredication, markers, atomics, sample positions, WriteBufferImmediate).
123. Present: DONE (present.rs: the surface copied into the swap chain).

## Checked, no rule found (the old layer's list): decisions

- **RT and DS on one texture.** The PC allows both flags. Decided: nothing to do.
- **Format 85; formats 116, 117, 189..191.** 85 is in the stand-in table. The others are a named stop (row 25).
- **Clear value outside the family, or with no target.** Done (row 30).
- **SampleDesc.Count 0 or a console Quality.** Done (row 37).
- **Write states combined.** Done (row 34).
- **BUFFER view of a texture.** Done (row 63).
- **Index format; strip cut against the index format.** Forwarded.
  - Decided: the PC refuses a strip-cut value that does not fit the bound index format only in the debug layer.
  - TO DO (low): a counter at the draw if a run shows debug error 1124.
- **Rasterizer, sample mask.** Ranges checked (row 88). Forced sample count and the depth-bias clamp are forwarded, as the PC takes any value.
- **Viewport and scissor counts.** The console's limit is the PC's (16). Forwarded.
- **LogicOp with blend.** `pcrange::stream` already refuses a logic op outside 0..15 by name. The PC refuses LogicOp together with blending. Decided: TO DO (low). Turn blending off on that target if a pipeline is refused for it; the pipeline failure names it.
- **View instancing (subobject 22).** Forwarded.
- **SetPredication, ClearUnorderedAccessView*, DiscardResource.** Unhooked, so a named stop per slot (row 122).
- **The game's aliasing barriers on committed resources.** Done (row 92).
- **SRV PlaneSlice.** DONE for one-plane textures (`viewcache`: plane 0). A stencil SRV of D24S8 must name plane 1 with format 47; the game's own view does.
- **SRV in a depth format on a typeless copy.** Done (row 49a).
- **The game's CreateReservedResource.** Named stop.
- **PC-layout samplers, texture SRV component mappings.** Forwarded; the PC takes them.

## Depth textures the shaders write

- One-plane: done (twin.rs). Copies at the barriers both ways, per subresource. A texture created in an unordered layout starts with the twin live.
- Stencil families: TO DO (row 38). No UAV on them seen.

## Packed and other unsupported render formats

- 85, 86 and 115 become 28; 67 becomes 10.
- The stand-in follows into the resource, its views, its clear value and the pipelines' target formats.
- Copies between a stand-in and its title format are counted and left out.
- `fp16_targets` (the engine's FP16 export) reads the title formats, so it is unaffected.

## Open, by size

1. Variant pipelines (row 83): done in 750a01e.
2. Stencil-family twins (rows 38, 51): done; only D24S8's depth plane remains null.
3. Lane X slot list for unhooked methods (rows 101, 114, 122).
4. Null views of formats outside the cast class (row 46). Counting is in.
5. Error 553 (a list run again before its last run finished): DONE in 22542cb (submit waits for the last run, at most 2 s, counted).
