# The game's device-lost path (lanes C and orchestrator; ledger X-705)

## The handler and its three doors
`FUN_142474500` is the game's fatal-GPU handler. When flag 0x14a943999 is set, it sets a debug callback through device slot 50, calls device slot 132 with 3, and frees a dump buffer. Then it always reaches the int3 at +0x2474606.

Three things call it.

| door | function | condition | sites |
|---|---|---|---|
| A. HRESULT check | `FUN_144e9b660(hr)`, called after device / queue / list / XG calls | **only** hr = 0x887A0005 DXGI_ERROR_DEVICE_REMOVED, 0x887A0006 DEVICE_HUNG, 0x887A0007 DEVICE_RESET, 0x887A0020 DRIVER_INTERNAL_ERROR (`hr + 0x7785fffb` < 0x1c, mask 0x8000007). Every other failure (E_INVALIDARG, E_OUTOFMEMORY, E_NOTIMPL, E_FAIL, …) returns without effect | 54 (list below) |
| B. fence value read as all ones | `FUN_144fb0ad0`, the game's fence wait (thunk 0x142474870) | the u64 behind **fence slot 12** (the value cell) reads 0xFFFFFFFFFFFFFFFF. It is checked on the first read, after `monitorx` and after `mwaitx` (7 call sites: 0x144fb0c31 / c64 / ca9 / db3 / df4 / e24 / e54) | 7 |
| B'. completed value all ones | `FUN_144dad090` | **fence slot 8** GetCompletedValue returns 0xFFFFFFFFFFFFFFFF | 1 |
| C. wait watchdog | `FUN_14010a0c0`, called every round of the wait loop | armed only when 0x14a943998 == 1 (`FUN_14010a2a0` sets the limit to 10.0 s). It fires when a wait has run more than 10 rounds and over 10 s while none of the 5 queue timelines (`FUN_144dace90` 0..4) has moved | 1 |

## gate5j (+0x2474606 <- +0x4fb0c69 <- …)
- **The chain:**
  - +0xc9e603 is `FUN_140c9e5e0`, the frame loop. It calls `FUN_1424846d0` (+0x24848c5), the frame end.
  - The frame end calls `FUN_142474740` (+0x24747af). That function keeps a two-entry ring of frame fence tokens (0x1475ddb60) and waits on the older one through `FUN_144fb0a50` → `FUN_144fb0a90` → `FUN_144fb0ad0`.
  - A token's top byte picks a queue timeline in the table at 0x1468929d0; its fence is entry +0x10. The low 56 bits are the value to wait for.
- **The trapping read:** the return address 0x144fb0c69 belongs to the call at 0x144fb0c64. That is door B, the read right after `mwaitx`. **The fence's value cell held all ones.** It was not an HRESULT, and not the 10 s watchdog (that would show +0x10a261 on the stack).
- **What makes the cell read all ones:** our cell is written only by the watcher thread with `GetCompletedValue()` (gfx `fence_value_cell`). So the PC fence answered UINT64_MAX. On PC that means the device was removed, unless something signalled all ones.
- **The likely cause, in gate5j's own log:** gate5j.d3d-messages.tsv has **ERROR 1417 at present 3692, the last frame**: "ExecuteCommandLists: Resource … subresource [0] cannot be accessed after a previous barrier specifies D3D12_BARRIER_SYNC_NONE as SyncAfter in the same ExecuteCommandLists scope".
  - A command list submission that fails validation like this removes the device under the debug layer.
  - That fits "no removal line": the removal itself is never printed. Lane C's 99140ad now logs the removal reason when the cell reads all ones.
- **So the fix is not an HRESULT** but that enhanced barrier: an access in the same ExecuteCommandLists after a barrier with SyncAfter NONE.

## Door A: every HRESULT the game treats as device lost (work/devlost-sites.tsv)
A failing answer from any of these is harmless **unless it is one of the four codes**. Our answers must therefore never pass a PC DXGI_ERROR_DEVICE_REMOVED / HUNG / RESET / DRIVER_INTERNAL_ERROR through to the game, except for a real removal.

| checked call | interface slot (kit method) | check sites |
|---|---|---|
| device | 41 CreateCommandSignature | 5 |
| device | 48 CreateCommandQueueX | 4 |
| device | 133 CreatePlacedResourceX1 | 3 (+2 at 0x14193e002 / 0x14193e2df in the placed-buffer maker) |
| device | 14 CreateDescriptorHeap | 2 |
| device | 8, 27, 36, 39, 57, 67, 80, 101, 0 (CreateCommandQueue, CreateCommittedResource, CreateFence, CreateQueryHeap, DeserializeGraphicsPipelineStateX, DeserializeComputePipelineStateX, WaitFrameEventX, CreateStateObject, QueryInterface) | 1 each |
| device | 55 CreateDerivedGraphicsPipelineStateX (0x14247a5ca) | 1 |
| device (param) | 139 (0x142474cd8) | 1 |
| queue | 32 PresentX | 2 (one at 0x1424824c9, a queue picked by index) |
| queue | 18 GetTimestampFrequency; 16 (0x142482610) | 1 each |
| resource | 8 Map (0x145121772 buffer path, 0x145121898 texture path: the engine lock) | 2 |
| fence/queue at deref | 8 (0x144e9b580) | 1 |
| allocator-like at field +0x48 | 9 (0x1400072b1, 0x14010e0f1) | 2 |
| field +0x60 object | 8 (0x140ba37b8) | 1 |
| field +0x120 object | 0 QueryInterface (0x14248143c) | 1 |
| an object made just before | 7 GetDevice (0x142481d17, 0x142481d4f) | 2 |
| device | 14 / ? (0x141cf330b, 0x14193e1be) | 2 |
| imports | D3D12XboxCreateDevice, D3D12SerializeVersionedRootSignature, XGCreateTextureComputer ×2, XGSuggestSwizzleMode ×2 | 6 |
| root signature build | `FUN_140fa09f0` result (0x14247fcb9) | 1 |

The full rows (caller function, check site, checked call site, receiver) are in work/devlost-sites.tsv. Two checks have receivers the sweep left unnamed; their sites are in that file.
