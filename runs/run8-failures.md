# Run 8: every failure (counted run 2; orch 7c0bd22; generated from the run's files, owned by hand)

State: OPEN until fixed with a test or explained in writing.

## A. The stop
| # | Failure | Owner | State |
|---|---|---|---|
| A1 | The first world frame's direct submission (8558) does not finish: the card is in game list 50, mark 155 of 203, pipeline 412 prop_batch:CS_RaytracingResolve (CS aba0a595b2117a325c29c5c09dc1c078), an indirect dispatch from game site +0x248cbc1 with arguments [0x07FFF800, 50, 1]; two earlier calls of the same list also carry garbage counts ([33510720, 1, 1] pipeline 714; [103324498, 5, 1] pipeline 1013) but ended; the game's watchdog traps at +0x23cf683 | lane I2 | OPEN |

## B. Direct3D errors
| # | Id x count | Text | Owner | State |
|---|---|---|---|---|
| B1 | 1047 x42 | ID3D12CommandQueue1::ExecuteCommandLists: Simultaneous-access or Buffer Resource (0x0000021F0CD48C00:'Unnamed Object') is still referenced by read|transition_barrier GPU operations in-flight on another Command Queue (0x0000021EDB4 | lane S | OPEN |
| B2 | 1047 x13 | ID3D12CommandQueue1::ExecuteCommandLists: Simultaneous-access or Buffer Resource (0x0000021F0CD65CD0:'Unnamed Object') is still referenced by read|write|transition_barrier GPU operations in-flight on another Command Queue (0x00000 | lane S | OPEN |
| B3 | 1047 x7 | ID3D12CommandQueue1::ExecuteCommandLists: Simultaneous-access or Buffer Resource (0x0000021F0CD65CD0:'Unnamed Object') is still referenced by read|transition_barrier GPU operations in-flight on another Command Queue (0x0000021EDEF | lane S | OPEN |
| B4 | 1334 x6 | ID3D12CommandQueue1::ExecuteCommandLists: Barrier layout(D3D12_BARRIER_LAYOUT_SHADER_RESOURCE), pResource = 0x000002213AE37A10:'Unnamed ID3D12Resource Object', subresource = [0], does not match expected layout (D3D12_BARRIER_LAYOU | lane S | OPEN |
| B5 | 1417 x2 | ID3D12CommandQueue1::ExecuteCommandLists: Resource 0x000002119C9C5F10:'Unnamed ID3D12Resource Object', subresource [0] cannot be accessed after a previous barrier specifies D3D12_BARRIER_SYNC_NONE as SyncAfter in the same ExecuteC | lane S | OPEN |
| B6 | 1334 x1 | ID3D12CommandQueue1::ExecuteCommandLists: Barrier layout(D3D12_BARRIER_LAYOUT_SHADER_RESOURCE), pResource = 0x0000022385176040:'Unnamed ID3D12Resource Object', subresource = [0], does not match expected layout (D3D12_BARRIER_LAYOU | lane S | OPEN |
| B7 | 1334 x1 | ID3D12CommandQueue1::ExecuteCommandLists: Barrier layout(D3D12_BARRIER_LAYOUT_RENDER_TARGET), pResource = 0x0000022385176040:'Unnamed ID3D12Resource Object', subresource = [0], does not match expected layout (D3D12_BARRIER_LAYOUT_ | lane S | OPEN |

## C. Verdict rows above zero
| # | Count | Row | Path count | Owner | State |
|---|---:|---|---:|---|---|
| C1 | 186 | gfx: contract: a root view with no home or under 16 bytes behind it (limit 0: reads give 0) | 6649 | lane I2 | OPEN |
| C2 | 120 | gfx: contract: a view-address word with no buffer view's address behind it (0 given) | 6649 | lane I2 | OPEN |
| C3 | 16 | gfx: contract: a buffer entry of another form than the program's (raw, typed, structured, element size) | 6649 | lane I2 | OPEN |
| C4 | 16 | gfx: contract: a texture entry of another dimension than the program's | 6649 | lane I2 | OPEN |
| C5 | 1937 | gfx: contract: a buffer entry with fewer bytes than the program reads | 6649 | lane I2 | OPEN |
| C6 | 10227 | gfx: contract: a texture entry in a layout the program's access does not allow | 6649 | lane S | OPEN |
| C7 | 41550 | gfx: texture views at an address with no texture there (null views: skip mode) | 366755 | lane I1 (applied after this run: overlapping textures keep their base; recount) / lane W (stream makes the texture) | OPEN |
| C8 | 72 | gfx: views whose dimension does not fit the resource handed to the driver (made null) | 366755 | lane I2 | OPEN |
| C9 | 2 | gfx: buffer views of 0 elements (null views: the PC refuses them) | 366755 | lane I2 | OPEN |
| C10 | 2363 | WENT ON gfx: a root view at an address with no home (bound to the sink buffer) | 46784 | lane I2 | OPEN |
| C11 | 8 | gfx: draws and dispatches skipped at once: their pipeline was not made in time before and is still not made | 46784 | lane I1 | OPEN |
| C12 | 3 | gfx: draws and dispatches skipped waiting for a pipeline being made (theory: 0; only a pipeline not made in 10 s) | 46784 | lane I1 | OPEN |
| C13 | 3 | WENT ON gfx: a cold pipeline (its draws skipped until it is made) | 46784 | lane I1 | OPEN |
| C14 | 103 | gfx: engine draws with a screen-door mask drawn solid (their pixel program has no fade form, or the pipeline none) | 46784 | lane I1 | OPEN |
| C15 | 72 | gfx: debug layer errors | 1 | lane S | OPEN |
| C16 | 7 | gfx: distinct Direct3D errors (<run>.d3d-messages.tsv) | 1 | lane S | OPEN |
| C17 | 1 | stream: read-backs that failed (the game reads its memory's old bytes) | 1 | lane W | OPEN |
| C18 | 1 | WENT ON gfx: the processor maps a texture the GPU writes and its read-back failed (the game reads its memory's old bytes) | 1 | lane W | OPEN |
| C19 | 9137 | stream: sends dropped at their finish (the range was freed or sent again meanwhile) | 118387 | lane W | OPEN |
| C20 | 1147 | WENT ON rt: builder used before it was made | 0 | unassigned (ray tracing is off in this run) | OPEN |
| C21 | 24 | WENT ON gfx: a buffer view across homes (its buffer must be one real resource: X-416; cut to its home) |  | lane I2 | OPEN |
| C22 | 41550 | WENT ON gfx: a texture view at a GPU address whose home is not that texture (a null view) |  | lane I1 (applied after this run: overlapping textures keep their base; recount) / lane W (stream makes the texture) | OPEN |
| C23 | 1451 | WENT ON gfx: a buffer view off the 16-byte line outside the view table (no remainder slot) |  | lane I2 | OPEN |
| C24 | 4 | WENT ON gfx: a pixel program forcing its Z order (list slot 75 = 1; the default order kept) |  | lane I2 | OPEN |
