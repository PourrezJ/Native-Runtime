# Run lanes1: every failure (orchestrator; generated from the run's own files, then owned by hand)

State: OPEN until fixed with a test or explained in writing. The next counted run starts when no row is OPEN.

## A. The stop
| # | Failure | Owner | State |
|---|---|---|---|
| A1 | Direct-queue submission of the first world frame never finishes on the card (run 1: 9251) | lane I1 (cause), lane I2 (location) | FIXED: the card sat in a compute dispatch whose pipeline gfx had built from the wrong program. Slot 67 built every compute pipeline from the record id at +0x58, which names the next store program (2,669 of 2,689 in run 6); now built from the code the description names (orch 21510a6, exe X-724). Run 6: that dispatch is gone and indirect arguments read sane. NEW stop (run 6, row A3) |
| A3 | Run 6: compute queue, pipeline 1628 GpuParticleUpdate:CS_DrawBatch, an indirect 0x69 dispatch with arguments [0x02000001, 1, 1] (33.5 million groups); DXGI_ERROR_DEVICE_HUNG, then the game's trap at +0x2474606 | lane I2 | OPEN |
| A2 | The render thread waits in gfx::textures::map -> stream::readback::texture_read on the card | lane W | FIXED for write locks (orch, lane W round 3; test a_write_lock_reads_nothing_back_and_waits_for_nothing; exe X-722). OPEN: read locks still read back with a 10 s limit; five write-lock fillers untraced (X-723) |

## B. Direct3D errors
| # | Id x count | Text | Owner | State |
|---|---|---|---|---|
| B1 | 1047 x3 | ID3D12CommandQueue1::ExecuteCommandLists: Simultaneous-access or Buffer Resource (0x000002A6071EFB70:'Unnamed Object') is still referenced by read|transition_barrier GPU operations in-flight on another Command Queue (0x000002A5E2B35760:'queue 4 type 2'). It is | lane S | OPEN AGAIN: the layout model was REVERTED on orch (4622301) after runs 5 to 7 showed 1334 at 96, 352 and 5,880 on the card; back to run 1 behaviour until a card run of lane S\'s tree proves it |
| B2 | 1047 x3 | ID3D12CommandQueue1::ExecuteCommandLists: Simultaneous-access or Buffer Resource (0x000002A6071EFB70:'Unnamed Object') is still referenced by read|transition_barrier GPU operations in-flight on another Command Queue (0x000002A5E2B35760:'queue 4 type 2'). It is | lane S | OPEN AGAIN: the layout model was REVERTED on orch (4622301) after runs 5 to 7 showed 1334 at 96, 352 and 5,880 on the card; back to run 1 behaviour until a card run of lane S\'s tree proves it |
| B3 | 1334 x2 | ID3D12CommandQueue1::ExecuteCommandLists: Barrier layout(D3D12_BARRIER_LAYOUT_SHADER_RESOURCE), pResource = 0x000002A635B83350:'Unnamed ID3D12Resource Object', subresource = [0], does not match expected layout (D3D12_BARRIER_LAYOUT_DIRECT_QUEUE_GENERIC_READ) u | lane S | OPEN AGAIN: the layout model was REVERTED on orch (4622301) after runs 5 to 7 showed 1334 at 96, 352 and 5,880 on the card; back to run 1 behaviour until a card run of lane S\'s tree proves it |
| B4 | 1047 x2 | ID3D12CommandQueue1::ExecuteCommandLists: Simultaneous-access or Buffer Resource (0x000002A6071EFB70:'Unnamed Object') is still referenced by read|write|transition_barrier GPU operations in-flight on another Command Queue (0x000002A69FBCBBA0:'queue 0 type 0'). | lane S | OPEN AGAIN: the layout model was REVERTED on orch (4622301) after runs 5 to 7 showed 1334 at 96, 352 and 5,880 on the card; back to run 1 behaviour until a card run of lane S\'s tree proves it |
| B5 | 1417 x2 | ID3D12CommandQueue1::ExecuteCommandLists: Resource 0x000002AC298D0A90:'Unnamed ID3D12Resource Object', subresource [0] cannot be accessed after a previous barrier specifies D3D12_BARRIER_SYNC_NONE as SyncAfter in the same ExecuteCommandLists scope. | lane S | OPEN AGAIN: the layout model was REVERTED on orch (4622301) after runs 5 to 7 showed 1334 at 96, 352 and 5,880 on the card; back to run 1 behaviour until a card run of lane S\'s tree proves it |

## C. Verdict rows above zero
| # | Count | Row | Path count | Owner | State |
|---|---:|---|---:|---|---|
| C1 | 8 | gfx: contract: a root view the program reads that the title never bound (the sink buffer: reads give 0) | 5081 | lane I1 (place map applied: recount next run) | OPEN |
| C2 | 49 | gfx: contract: a root view with no home or under 16 bytes behind it (limit 0: reads give 0) | 5081 | lane I1 (place map applied: recount next run) | OPEN |
| C3 | 45 | gfx: contract: a descriptor table the program reads that the title never bound (0 given) | 5081 | lane I1 (place map applied: recount next run) | OPEN |
| C4 | 28 | gfx: contract: a descriptor table the program reads bound on the list only before its root signature last changed (right only where the new signature's place is the old one's) | 5081 | lane I1 (place map applied: recount next run) | OPEN |
| C5 | 178 | gfx: contract: a constant the program reads that the title never set (0 given) | 5081 | lane I1 (place map applied: recount next run) | OPEN |
| C6 | 116 | gfx: contract: a constant the program reads set on the list only before its root signature last changed (right only where the new signature's place is the old one's) | 5081 | lane I1 (place map applied: recount next run) | OPEN |
| C7 | 24 | gfx: contract: a view-address word with no buffer view's address behind it (0 given) | 5081 | lane I1 (place map applied: recount next run) | OPEN |
| C8 | 3907 | gfx: contract: a table entry the program reads that gfx never put a view in (a stale or never-made descriptor) | 5081 | lane I1 | PART (orch, lane I1 round 3: views made before their texture are made again; the unwritten-entry line now says whether the game laid out a short table): recount next run |
| C9 | 2342 | gfx: contract: a table entry of another access than the program's (SRV, UAV, constant buffer) | 5081 | lane I1 | PART (orch, lane I1 round 3: views made before their texture are made again; the unwritten-entry line now says whether the game laid out a short table): recount next run |
| C10 | 2045 | gfx: contract: a table entry of another kind than the program's (buffer or texture) | 5081 | lane I1 | PART (orch, lane I1 round 3: views made before their texture are made again; the unwritten-entry line now says whether the game laid out a short table): recount next run |
| C11 | 15966 | gfx: contract: a buffer entry of another form than the program's (raw, typed, structured, element size) | 5081 | lane S (form), translator for the 15-of-40 class | OPEN |
| C12 | 305 | gfx: contract: a texture entry of another dimension than the program's | 5081 | orchestrator | OPEN |
| C13 | 1619 | gfx: contract: a buffer entry with fewer bytes than the program reads | 5081 | lane S (form), translator for the 15-of-40 class | OPEN |
| C14 | 7801 | gfx: contract: a texture entry in a layout the program's access does not allow | 5081 | lane S | OPEN |
| C15 | 5045 | gfx: engine draws whose programs read a table entry with no view of its own (given a null view) | 55379 | lane I1 | PART (orch, lane I1 round 3: views made before their texture are made again; the unwritten-entry line now says whether the game laid out a short table): recount next run |
| C16 | 65588 | gfx: table entries a program reads given a null view (never written, or their host slot another slot's) | 55379 | lane I1 | PART (orch, lane I1 round 3: views made before their texture are made again; the unwritten-entry line now says whether the game laid out a short table): recount next run |
| C17 | 39513 | gfx: texture views at an address with no texture there (null views: skip mode) | 338871 | lane I1 | PART (orch, lane I1 round 3: views made before their texture are made again; the unwritten-entry line now says whether the game laid out a short table): recount next run |
| C18 | 3 | gfx: views whose dimension does not fit the resource handed to the driver (made null) | 338871 | orchestrator | OPEN |
| C19 | 4 | gfx: buffer views of 0 elements (null views: the PC refuses them) | 338871 | lane I1 | PART (orch, lane I1 round 3: views made before their texture are made again; the unwritten-entry line now says whether the game laid out a short table): recount next run |
| C20 | 14 | gfx: engine draws with a root view the title had not bound (the sink buffer, limit 0: the program reads 0 there) | 55379 | lane I1 (place map applied: recount next run) | OPEN |
| C21 | 713 | WENT ON gfx: a root view at an address with no home (bound to the sink buffer) | 55379 | lane I1 (place map applied: recount next run) | OPEN |
| C22 | 272 | gfx: engine draws with a user-data table the title had not bound (0 given) | 55379 | orchestrator | OPEN |
| C23 | 131 | gfx: engine draws reading a root argument bound on the list only before its root signature last changed (the console reads the new signature's place: right only where it is the old one's) | 14536 | lane I1 (place map applied: recount next run) | OPEN |
| C24 | 26 | gfx: draws and dispatches skipped at once: their pipeline was not made in time before and is still not made | 55379 | orchestrator | OPEN |
| C25 | 3 | gfx: draws and dispatches skipped waiting for a pipeline being made (theory: 0; only a pipeline not made in 10 s) | 55379 | orchestrator | OPEN |
| C26 | 3 | WENT ON gfx: a cold pipeline (its draws skipped until it is made) | 55379 | orchestrator | OPEN |
| C27 | 107 | gfx: engine draws with a screen-door mask drawn solid (their pixel program has no fade form, or the pipeline none) | 55379 | orchestrator | OPEN |
| C28 | 12 | gfx: debug layer errors | 1 | orchestrator | OPEN |
| C29 | 5 | gfx: distinct Direct3D errors (<run>.d3d-messages.tsv) | 1 | lane S | OPEN |
| C30 | 1 | stream: read-backs that failed (the game reads its memory's old bytes) | 1 | lane W | OPEN |
| C31 | 1 | WENT ON gfx: the processor maps a texture the GPU writes and its read-back failed (the game reads its memory's old bytes) | 1 | lane W | OPEN |
| C32 | 6115 | stream: sends dropped at their finish (the range was freed or sent again meanwhile) | 109902 | lane W | OPEN |
| C33 | 975 | WENT ON rt: builder used before it was made | 0 | orchestrator | OPEN |
| C34 | 24 | WENT ON gfx: a buffer view across homes (its buffer must be one real resource: X-416; cut to its home) |  | orchestrator | OPEN |
| C35 | 39513 | WENT ON gfx: a texture view at a GPU address whose home is not that texture (a null view) |  | lane I1 | PART (orch, lane I1 round 3: views made before their texture are made again; the unwritten-entry line now says whether the game laid out a short table): recount next run |
| C36 | 545 | WENT ON gfx: a buffer view off the 16-byte line outside the view table (no remainder slot) |  | orchestrator | OPEN |
| C37 | 2 | WENT ON gfx: a pixel program forcing its Z order (list slot 75 = 1; the default order kept) |  | orchestrator | OPEN |

## D. Went-on answers and gaps (each line once, with its count)
| # | Count | Line | Owner | State |
|---|---:|---|---|---|
| D1 | 1 | WENT ON gfx: a cold pipeline (its draws skipped until it is made) | orchestrator to assign | OPEN |
| D2 | 1 | WENT ON rt: builder used before it was made | orchestrator to assign | OPEN |
| D3 | 1 | WENT ON gfx: a buffer view across homes (its buffer must be one real resource: X-416; cut to its home) | orchestrator to assign | OPEN |
| D4 | 1 | WENT ON gfx: a texture view at a GPU address whose home is not that texture (a null view) | orchestrator to assign | OPEN |
| D5 | 1 | WENT ON gfx: a buffer view off the 16-byte line outside the view table (no remainder slot) | orchestrator to assign | OPEN |
| D6 | 1 | WENT ON gfx: a root view at an address with no home (bound to the sink buffer) | orchestrator to assign | OPEN |
| D7 | 1 | WENT ON gfx: a pixel program forcing its Z order (list slot 75 = 1; the default order kept) | orchestrator to assign | OPEN |
| D8 | 1 | WENT ON gfx: the processor maps a texture the GPU writes and its read-back failed (the game reads its memory's old bytes) | orchestrator to assign | OPEN |

## E. Answers the game refused
| # | Line | Owner | State |
|---|---|---|---|
| E1 | SUMMARY REJECTED 8 x chad.dll!XDspActivate:0_XDspActivate@ret=game_scarlett_master.exe+0x11d4762 | orchestrator | OPEN |
