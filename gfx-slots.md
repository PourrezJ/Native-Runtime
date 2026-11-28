# gfx: the console interface slots the game's start uses (lane C, 2026-11-27)

Read with GhidraMCP (8089, read-only GETs) at the game's own call sites. Slot = vtable offset / 8. Addresses are Ghidra addresses (0x140000000 + RVA). Nothing here goes into a git tree; `crates\gfx` names only slot numbers and argument layouts.

## Where read
- Device setup: `0x142478440` (window, `D3D12XboxCreateDevice`, queues, allocators, lists, increment sizes, heaps, the five indirect signatures, the builder object).
- Submission and present thread (consumer of the 96-entry present ring): `0x142481e90`.
- Frame interval: `0x14247ab10`. Frame statistics: `0x1424826a0`. Timestamp frequency: `0x142484180`.
- List state flush (many list slots in one place): `0x140032520`.
- `D3D12ConfigureVirtualMemoryX` caller: `0x141e1cf60` (a 32-byte description, before the first XMem allocation).
- Imports: `d3d12_xs.dll` holds `D3D12XboxCreateDevice`, `D3D12ConfigureVirtualMemoryX`, `D3D12SerializeVersionedRootSignature` (gfx answers all three).

## Facts other lanes need
- **The game reads and writes our objects' own fields in place.** A device's byte at +0x18: when 0 the game writes its own defaults instead of calling device slot 17 (`0x142479255`). A command list's packet write pointer at +0x18 and its end at +0x30: the game writes console GPU packets straight into the list while pointer < end, and calls the list method otherwise (`0x140032982`, `0x140032942`); gfx keeps both 0, so every list call reaches a method. The game also **stores 32 bytes into a list at +0x544..+0x564** unconditionally (`0x14003278b`, `0x140032799`), and bytes at +0x140/+0x141 on the packet path. gfx gives every object a zeroed tail (0x2000 bytes for devices, queues and lists, 0x100 for the rest) until a census sizes them.
- **The game's big view table is its own memory, not a Direct3D 12 heap.** `0x145c5ff00` sizes it as count � our type-0 increment and allocates it through `0x141e86440` (the XMem path); slot 14 is never called for it. So view handles into it are game addresses: gfx stops on any view or copy whose handle is outside a heap made through slot 14, until the game-slot remap exists. Slot 14 is called at setup for the sampler/RTV/DSV heaps and one non-shader-visible view heap {0, 3128, 0, 1} (`0x141c744f0`).
- **Interface IDs:** the device is made as ID3D12Device11, and queue, allocator and command signature with Direct3D 12's own IIDs; the list's IID (`0x1461e0668`) is a console one (close to, not equal to, ID3D12GraphicsCommandList6). gfx's QueryInterface answers an object's Direct3D 12 family plus the IID the game made it with, and stops on anything else.
- **Deeper setup calls** (two levels under the device setup): device 18 SRV (`0x140164ee0`), 19 UAV (`0x1416475f0`), 24 CopyDescriptorsSimple (`0x144ecc830`), 39 CreateQueryHeap {type 2 or 0, count, node 1} and 27 committed with state 0x400 (`0x142481aa0`), heap 10 GPU start (`0x141cf3392`). Slot 50 (OMSetRenderTargets) at `0x140033311` is on the same list field as the flush function's R14.
- **Device slot 26 (GetCustomHeapProperties) takes the return buffer first and the device second**: RCX = out, RDX = device, R8 = node mask, R9 = heap type (`0x14247870d`).
- **Heap slot 9 (CPU start) returns the handle in RAX**, no return buffer (`0x142478f5a`).
- **Present** is queue slot 32: (queue, plane count, planes, parameters). A plane is 0x48 bytes: token u64 @0, resource count u32 @8 (1), resources ** @0x10, source rects @0x18 (one RECT: 0, 0, w, h), destination placement @0x20, color space u32 @0x28 (`0x1424824c1`). Zero planes is presented at a reset path (`0x14248d810`).
- **Execute** is queue slot 35: (queue, count, lists, frame token, flags 3 or 0). **Signal** is queue slot 16: (queue, fence, value). Timestamp frequency is queue slot 18.
- **Frame wait** is device slot 80: (device, type, timeout ms, output, flags, token*). The submission thread calls (0, 0, null, 2, &token) for a token only, then (2, INFINITE, null, 0, &x) before each present. Slot 78: (output, length µs, period, flags) — seen (0, table value, 3 by default, 0). Slot 79: (type, offset µs, output, flags) — (2,0,0,0) at start, (0, offset, 0, 0) after each interval change. Slot 81 frame statistics: (device, token, 0x11100, &count (in 6), records of 0x38 bytes; kinds 0x10000 and 0x1000 with a time at +0x18).
- **Queues:** slot 8 makes the direct queue (desc {0,0,0,1}); slot 48 makes four compute queues with desc {2, 0, k, n} for k = 1,2,3,0 (n = 1 for the last).
- **Lists:** device slot 73 makes a list: (desc {type, 2, 1, 0}, allocator, pipeline 0, riid, out). Right after, list slots 132 (0x700000 or 0x100000, 0, 0, 0xffffffffff00) and 131 (0xc3c0/0xc380, 0x80020000/0x20000, 0, 0xffffffffff00), then Close (9). gfx answers 131/132 with nothing, counted.
- **List slots:** 0-26 are Direct3D 12's order. From 27 the console has four slots of its own: Direct3D 12 slot n is console n + 4 through at least 50 (OMSetRenderTargets, args read at `0x140033311`; 34 root signature, 47 index buffer, 48 vertex buffers read in `0x140032520`; 35-46 from the call counts). ExecuteIndirect is 61, so two Direct3D 12 slots between 47 and 58 are missing on the console: **ClearDepthStencilView/ClearRenderTargetView (51/52 if +4) are not confirmed** and stay unwritten until gate 1 names them.
- **Indirect signatures** (device slot 41, five at start): DRAW stride 16, DRAW_INDEXED stride 20, console type 0x69 stride 12, DISPATCH stride 12, DISPATCH_MESH (10) stride 12. 0x69 is answered as DISPATCH (guess).
- **Descriptor heaps at start** (`FUN_145a54700`): sampler 128 shader-visible, sampler 128, RTV 4096, DSV 2048. Increment sizes are asked for types 0-4; only type 0's is kept.

## What gfx publishes (for `rt`, `stream`, `mem`)
`gfx::device()`, `gfx::direct_queue()`, `unsafe gfx::real_list(game_list)`, `unsafe gfx::real_resource(game_resource)`: the real Direct3D 12 objects behind the game's. `mem` gets the device by calling `gfx::device()` is not allowed (mem is below gfx), so gfx must hand it over: needs a `mem` entry point taking the device (lane B).

## Inputs for the pipeline work (from lane D's census, scratch\port\lane-d.md, main 70b3c5b)
- Vertex programs fetch their own vertices through descriptor and buffer loads, so gfx gives pipelines no input layout. List slots 47 (index buffer) and 48 (vertex buffers) become buffer views over each address's home (`mem::home`) that the converted shaders read; they are not Direct3D 12 IA binds. Draws stay indexed only where the converted vertex program does not read the index buffer itself (check per program with lane D).
- A pipeline-creation call (device slot 86, stream) names its programs by the game's record hash and layout hash. The shader cache is keyed by lane D's content hash; `run\native-cache\shader\programs\index.tsv` maps the game's hashes to it (lane D is adding the game's hashes). The pack holds 25,471 graphics and 2,693 compute pipeline records.

## Device slot 133 with mem's homes (agreed with lane B, lane/b-mem 9b4c5da; slot not written yet, waits on C-02)
- `mem::resource_made(va, len, flags) -> ResourceHome`:
  - `Card` (RT/DS/UAV): gfx makes a default-heap committed resource and calls `mem::set_home(va, len, &res, 0)`.
  - `Upload { heap, buffer, offset }`: gfx makes a placed resource in `heap` at `offset`. The heap allows textures; `buffer` covers the whole heap.
  - `InPlace`: the address is outside the placeholder area (the streaming window, say), or the card couldn't take the range. On WARP, heaps of 16 MiB or less come back InPlace.
- At the game's final Release: release our placed resource **first**, then call `mem::resource_released(va)`.
- mem counts and logs overlapping resources (aliasing), so a run answers it.

## Instruments (lane A, lane/a-host 67fb28c; wire once on main)
- `host::meter::present()` right after each flip in `present::show`.
- `host::meter::card(ms, rt)` when a submission's timestamp-query card time resolves. This needs gfx to bracket each execute with timestamp queries per queue and resolve them at a fence; not written yet.
- `let _t = host::meter::ours(host::meter::Layer::Gfx);` at the top of each method answered on the game's threads.
- `host::meter::wait_ours(ms)` for any wait we create: the present ring's fence wait in `show`. The frame-latency wait is the console's own, so it doesn't count.

## The view table and the game-slot remap (design from lane X's C-03, X-230..X-241)
**What the game does:**
- It makes one shader-visible CBV/SRV/UAV heap through device slot 14, with {0, N = bytes/increment, SHADER_VISIBLE}. Its memory is the game's own: one XMemVirtualAlloc at [0x1475df188], split into p1 | p2 | p3 (p3 = the chunk ring, 32 × 256 KiB by default = 262,144 slots at 32 B). The game steers the console runtime's allocation to that address through a callback it pushes beside `__XMemAllocationHooks__`, and int3s unless heap slot 9 (CPU start) == base. GPU handle = CPU handle + (slot 10 − slot 9).
- It writes console 32-byte descriptor records into that memory itself:
  - inlined copies (FUN_144d9efd0/f1f0/f500 and FUN_144eec8e0..b15), source = view object +0x18 or default slots, destination = a ring table slot;
  - raw CBV records when device byte +0x18 == 0 (X-112). With the byte non-zero the game calls device slot 17 instead.
- Persistent slots: p1 is a free list that is never pushed back (X-237); p2 is a bump sub-allocator (X-238). Ring chunks: handed out by FUN_1400049b0 (the same refill lane B patches for constants) and retired by FUN_144da9f80 at a fence. Bound tables are always ring slots (X-240).

**gfx's answer:**
1. Type-0 increment = 32 (the console record size). It is game-side bookkeeping only; RTV/DSV/sampler heaps are ordinary heaps with real increments (X-235).
2. Slot 14 for the placed view heap: CPU start = the address the game's own allocation hook gives (gfx asks for it as the console runtime would); GPU start = CPU start, so a bound handle is a game CPU address. A real shader-visible heap of up to 1,000,000 host slots sits beside it.
3. Remap, game slot → host slot:
   - persistent slots (p1, p2) get a host slot on first write, kept for good (they are never freed);
   - ring chunks map whole: at hand-out a game chunk gets a free host chunk (8192 contiguous host slots), returned at retire once the fence passes. A ring table's GPU handle = host chunk base + offset, contiguous, so root tables bind directly.
   - A GPU remap buffer (u32 per game slot) is kept current for shaders that index by slot (lane D).
4. Writes into game slots reach the host heap: views (slots 18/19), CBVs (slot 17, with device byte +0x18 = 1), CopyDescriptorsSimple, and the six inlined copies patched to call gfx's copy (lane A's sites).
5. Root table binds (list slots 35/36, vtable path since list +0x18 >= +0x30): game handle → host GPU handle.

**Needs:** lane X C-05 (the hook mechanism, device byte +0x18 = 1 side effects, the cfg counts); lane A (patches at the six copy sites, the chunk hand-out FUN_1400049b0 and the retire FUN_144da9f80, shared with lane B's feed); lane B (the call that runs the game's allocation hook for the heap's memory).
