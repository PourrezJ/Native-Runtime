# Console command-list slots, one table (lane X, 2026-11-27)

For lanes C, B and E. Read slots here instead of probing.
- **Source:** every call through a vtable offset in the 67 functions that load or open a command list:
  - [ctx+0x127c8] = the direct list, [ctx+0x12348] = the compute list;
  - FUN_140188430 / FUN_142474a90 open them.
  - Scripts: `work\ls-scan.py`, `work\ls-ctx.py`. Contexts: `work\ls-ctx.txt`, `work\ls-ctx3.txt`.
- **Columns:** "D3D12" is the ID3D12GraphicsCommandList method index the shape matches. R1 = the call-site address read.
- **Ledger:** X-462..X-466 for the new rows; older rows cite their own ids.

## Numbering rule (X-462)
- **Slots 9..25 are the D3D12 index exactly:** Close 9, Draw 12/13, CopyBufferRegion 15, topology..SetPipelineState 20..25.
- **The root-signature block 33..46 and IA/OM 47..52 are D3D12 + 4.**
- **ExecuteIndirect is D3D12 + 2 (61).**
- **The query methods are moved to 29/30.**
- **Copies and resolves have console forms at 85/86.**
- A slot not in this table: do not guess from the rule; send me the return address.

## The fast path (X-230, X-462)
- **The game writes many commands straight into the list's own buffer.** The vtable call is only the buffer-full path:
  - write pointer list+0x18, end list+0x30 (draws compare against list+0x28);
  - packets like 0xC000B600 (topology) and 0xC000B800 (stencil ref);
  - per-root register words at list+0x144 and list+0x344.
- **To get every command as a call, keep list+0x18 >= list+0x30 and list+0x28** (C-03, C-13).

## Direct list (ctx+0x127c8) and compute list (ctx+0x12348)

| slot | +off | D3D12 | arguments after `this` (as the game passes them) | R1 site(s) | state |
|---|---|---|---|---|---|
| 9 | +0x48 | Close | none | (C-01) | verified |
| 12 | +0x60 | DrawInstanced | (vtxCount, instCount, startVtx, startInst) | 0x1400bff03 | verified |
| 13 | +0x68 | DrawIndexedInstanced | (idxCount, instCount, startIdx, baseVtx, startInst) | 0x1400bfe71, 0x1402748d8, 0x14248cf8c | verified |
| 15 | +0x78 | CopyBufferRegion | (dst res, u64 dstOff, src res, u64 srcOff, u64 bytes); offsets include buf+0x14 when buf+0x10 & 0x2040; arena source = [0x1475df108] + (addr − [0x1475df1b8]) | 0x1404f45fd, 0x1404f46b5, 0x1404f4ab9, 0x140fe547f, 0x14249073f | verified |
| 20 | +0xa0 | IASetPrimitiveTopology | (topology byte from table 0x1461ecf30) | 0x1400325ba | verified |
| 21 | +0xa8 | RSSetViewports | (1, ctx+0x12338) | 0x140033431 | verified |
| 22 | +0xb0 | RSSetScissorRects | (1, &int rect) | 0x140033403 | verified |
| 23 | +0xb8 | OMSetBlendFactor | (ctx+0x12310 float[4]) | 0x140032a06 | verified |
| 24 | +0xc0 | OMSetStencilRef | (u32 ref) | 0x14003299b | verified |
| 25 | +0xc8 | SetPipelineState | (pipeline) on both lists | 0x1400327b6, 0x14248c33b, 0x14248c72e | verified |
| 26 | +0xd0 | ResourceBarrier (legacy) | (1, barrier*), e.g. the UAV barrier with a null resource (X-86) | 14 sites | verified (shape) |
| 29 | +0xe8 | EndQuery shape | (heap q+0x58, u32 type q+0x68, u32 index) (X-439) | 0x142482b99 | verified (shape) |
| 30 | +0xf0 | ResolveQueryData | (heap, type, u32 start, u32 count, dst res, u64 dst offset) | 0x1424843b0, 0x142484434 | verified (shape) |
| 32 | +0x100 | SetDescriptorHeaps | (n, heaps) | (C-01) | verified |
| 33 | +0x108 | SetComputeRootSignature | (rootsig = pipeline+0x118) | 0x14248c373, 0x14248c74a | verified |
| 34 | +0x110 | SetGraphicsRootSignature | (rootsig) | 0x1400327c5 | verified |
| 35 | +0x118 | SetComputeRootDescriptorTable | (idx, GPU handle) | 0x14248c465, 0x14248c825 | verified |
| 36 | +0x120 | SetGraphicsRootDescriptorTable | (idx, GPU handle) | 0x1400321ff, 0x14003223a | verified |
| 39 | +0x138 | SetComputeRoot32BitConstants | (idx, count, src, 0) | 0x14248c600, 0x14248c9b7 | verified |
| 40 | +0x140 | SetGraphicsRoot32BitConstants | (idx, count, src, 0) | 0x14003246c | verified |
| 41 / 42 | +0x148 / +0x150 | Set{Compute,Graphics}RootConstantBufferView | (idx, GPU address) | not seen | by the rule |
| 43 | +0x158 | SetComputeRootShaderResourceView | (idx, u64 GPU address) | 0x14248c528, 0x14248c8e5 | verified (shape), name by order |
| 44 | +0x160 | SetGraphicsRootShaderResourceView | (idx, GPU address from ctx+0xda40[]) | 0x140032321 | verified (shape) |
| 45 | +0x168 | SetComputeRootUnorderedAccessView | (idx, GPU address) | 0x14248c5a6, 0x14248c960 | verified (shape) |
| 46 | +0x170 | SetGraphicsRootUnorderedAccessView | (idx, GPU address from ctx+0xda80[]) | 0x1400323e0 | verified (shape) |
| 47 | +0x178 | IASetIndexBuffer | (view* or NULL) | 0x1400328b8 | verified |
| 48 | +0x180 | IASetVertexBuffers | (0, n, views) (X-418) | 0x140032960 | verified |
| 50 | +0x190 | OMSetRenderTargets | (n, RTV handles*, FALSE, DSV handle* or NULL) | 0x140033311 | verified |
| 51 | +0x198 | ClearDepthStencilView | (DSV, flags, float depth, u8 stencil, 0, NULL) (X-397) | 0x1450a64ad | verified |
| 52 | +0x1a0 | ClearRenderTargetView | (RTV, float[4]*, 0, NULL) (X-398) | 0x1450a62d8 | verified |
| 61 | +0x1e8 | ExecuteIndirect | (sig, 1, res, u64 off, NULL, 0) on both lists (X-446..X-453, B-06) | ten wrappers | verified |
| 62 | +0x1f0 | console: **GPU → CPU byte copy** (X-527) | (void* CPU dst = obj+0x50, u64 src GPU address of texture obj+0x30, u32 bytes obj+0x24, u32 0); only when obj+0x50 != 0, i.e. a heap buffer the game allocates when the CPU and GPU pool windows differ (FUN_1409799e0); the game then waits on a fence (FUN_1409796d0). Texture readback helper FUN_140979750, 5 callers | 0x140979699 | inferred (shape and use) |
| 70 | +0x230 | OMSetDepthBounds shape | (float min, float max) | 0x140033390 | verified (shape) |
| 71 | +0x238 | console | u32 write to a GPU address (breadcrumb) (X-438) | 0x144ed46a3 | verified |
| 72 | +0x240 | console | 64-bit timestamp write to a GPU address (X-439) | 0x142482b31 | verified |
| 74 | +0x250 | console | GPU wait until *addr >= value (X-441) | 0x142484b0c | verified |
| 75 | +0x258 | console (X-528) | (u8 flag = bit 46 of the flags word +0x50 of the object at [[ctx+0x12328]+0x10]), sent when it changes (cached at ctx+0x47a88, reset to 0xff at list open). If [ctx+0x12328] is the program record of X-500, +0x10 is the second stage (likely the pixel shader) | 0x14003281a | open (meaning of the bit) |
| 85 | +0x2a8 | **CopyTextureRegion + 1** | (dst LOCATION*, u32 x, y, z, src LOCATION*, BOX* or NULL, u32 0); standard D3D12_TEXTURE_COPY_LOCATION (Type 0 = subresource, Type 1 = placed footprint from FUN_14555e9e0) | 0x1404f4574, 0x1404f4819, 0x1404f49b7 | verified (shape) |
| 86 | +0x2b0 | **CopyResource + 1** | (dst res, src res, u32 0) | 0x1404f4b4c | verified (shape) |
| 101 | +0x328 | console: **clear-batch bracket** (X-529) | (u32 2, u32 1) before and (u32 2, u32 0) after a batch of clears, only when popcount(colour mask) + depth + stencil >= 3; between them, slot 52 ClearRenderTargetView per target | 0x1450a6651, 0x1450a666a | inferred; PC: no-op |
| 126 | +0x3f0 | **RSSetShadingRate** (X-521) | (u32 rate = state byte 0, &{u32 combiner0 = byte 1, u32 combiner1 = byte 2}) from ctx+0x12380 | 0x140032638 | inferred: rates seen 0/5/10 (1X1/2X2/4X4) and 1/4 (1X2/2X1) = D3D12_SHADING_RATE values |
| 127 | +0x3f8 | **RSSetShadingRateImage** (X-521) | (resource = [image ctx+0x47a28]+0x20, or NULL); set by FUN_14248c140, re-sent at list open (FUN_1400575f0) | 0x140057629, 0x14248c1a0 | inferred |
| 128 | +0x400 | console, VRS group (X-522) | (&{u32 1, u32 packed: bytes 1 and 2 of the pass value swapped}); FUN_14248c1b0, cached at ctx+0x47a30; set from the same per-pass table as 126/127 | 0x14248c215 | open (console VRS extension; no D3D12 match) |
| 131 / 132 | +0x418 / +0x420 | console | cache control, e.g. (0xc280, 0x20000, 0, 0xffffffffff00) | 0x141560994 | verified (shape) |
| 139 | +0x458 | Reset | (allocator, NULL) (X-434) | 0x142474cce | verified |
| 142 | +0x470 | console: **2x2-quad sample mask (screen-door fade)** (X-530) | (u64 mask = ctx+0x12360; -1 = all on). Set by FUN_144e57ff0 from table 0x146500dc0 [4 variants x 32 levels] indexed by (alpha >> 3), optionally inverted; levels hold 0/16/32/48/64 set bits in whole 16-bit groups = the AMD PA_SC_AA_MASK layout (4 pixels x 16 samples) | 0x1400329e3 | inferred; PC: no D3D12 equivalent (PSO SampleMask is per draw, not per pixel); emulate with a pixel-shader discard on (x&1, y&1), or draw opaque as a named gap |
| 146 | +0x490 | Barrier (enhanced) | (n groups, groups) (X-444, C-17, C-18) | 0x14003210d | verified |

## For lane E (copies, resolves, views) (X-463..X-465)
- **Texture copies use slot 85, not D3D12 16.** It is CopyTextureRegion with one extra trailing u32, always 0.
  - FUN_1404f4210 is the game's copy routine. It picks between:
    - slot 15 (buffer → buffer, or the arena);
    - slot 86 (whole resource, both resources not 0x100-layout);
    - slot 85 (per subresource, looping over mips × slices × planes).
  - For texture ↔ buffer copies, the footprints come from the XG layout (E-03 item 4).
- **Whole-resource copies use slot 86** = CopyResource + a trailing u32 0.
- **D3D12 slots 16 (CopyTextureRegion), 17 (CopyResource) and 19 (ResolveSubresource): no call seen in the 67 list functions.**
  - No resolve call was found at all. The game likely resolves with shaders.
  - If you hit 16/17/19 at run time, send the return address.
- **Device view slots are D3D12-numbered:**
  - 17 CBV (X-255), 18 SRV and 19 UAV (X-399);
  - **20 CreateRenderTargetView(resource, desc*, dest)** at 0x140cc29e4 (desc +4 ViewDimension 4 = TEXTURE2D, +8 mip);
  - **21 CreateDepthStencilView(resource, desc*, dest)** at 0x1414a69e2 (desc +4 = 4 = TEXTURE2DARRAY, +0xc mip/first/size);
  - 24 CopyDescriptorsSimple;
  - 70/71 SRV/UAV at a GPU address (X-334..X-336);
  - 133 resource at a GPU address (X-210).
  - In 20/21, r9 = dest was set before the window read; standard.

## For lane B (indirect path) (X-446..X-453)
- See B-06: one slot (61), ten wrappers, MaxCommandCount always 1, no count buffer.
- Type 0x69 is used on the compute list only.
- Records sit 0x10/0x14/0x20 apart.

## For lane C: what the state flushes issue (X-466)
- **FUN_140032520 (graphics state flush, before each draw) issues only what changed.** By call address, in code order:
  - 20 topology, 126, 25 SetPipelineState, 34 SetGraphicsRootSignature, 75;
  - 47 index buffer, 48 vertex buffers, 24 stencil ref, 142, 23 blend factor;
  - 50 render targets, 70 depth bounds, 22 scissor, 21 viewport.
- **FUN_140032130 issues the graphics root binds:** 36, 40, 44, 46.
- **Then the draw:** 12, 13 or 61.
- **The compute flushes issue 25, 33, 35, 39, 43 and 45:** FUN_14248c2a0 on the direct list, FUN_14248c6b0 on the compute list.
- Code order is not proven to be execution order (branches can jump), and that every frame takes each branch is not shown.
