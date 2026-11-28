# The console development kit: what it gives the port

2026-11-27 night, orchestrator. The owner obtained the kit through their own developer account
(`2026.10-GDKX-10.0.26100.9661.ZIP`, in their Downloads) and asked for it to be mined. It is the
platform's kit, not the game's source: it says exactly what the console side means and gives tools to test
against. The game was built with almost the same kit (its upscaler library names kit build 10.0.26100.9605).

## Rules
- Unpacked under `C:\Claude\tools\gdkx\2026.10\` (`gxdk\` = the console extensions; `work\` = my probes).
  Nothing of it enters the git tree: no headers, no library, no tool output that quotes it at length.
- Its tools are used for what they are for (compiling and dumping shaders, computing layouts), and its headers, documents and shipped symbol files are read.
- **The kit's own libraries may be read in the analysis tool** (the owner, 2026-11-27 night, asked twice: "we are debugging to build it back... we're just trying to get a dictionary on file, which gives us 100% confidence as to our conversions... I would use the kit because we're debugging all of this"). I had held this back over the kit's notice file; the owner accepted that as their call. Purpose: a dictionary of what each console call and each compiler output means. Imported with their shipped symbol files into `C:\Claude\tools\ghidra-projects-kit` (script `C:\Claude\tools\scripts\kit-analyze.cmd`): the console graphics driver `xgs12_10.dll` (internal name umd12) and its debug build, the ray-tracing runtime `xdxr.dll`, `xmem.dll`, `xg_xs.dll`, `d3d12_xs.dll`, `xgameruntime.dll`, `GameInput.dll`, then the compiler back ends `xbsc_xs.dll` and `newbe_xs.dll`.
- Still binding: nothing of the kit, and no decompiled text of it, enters the git tree; facts taken from it get a lane X ledger id; our code is written new.
- Listings of the game's shaders are game-derived: they live under `scratch\port\` or `C:\Claude\tools\`,
  never in git.
- Bindings to any kit header follow LANES.md (generated at build time, never typed by hand).

## 1. The console shader compiler runs on this PC (the largest gain)
`...\GXDK\bin\Scarlett\dxc.exe` (Microsoft-signed, version 2610.2608.12522.14643).

**a. It dumps the game's own shaders.** `dxc.exe -dumpbin <container.bin> -Fc out.lst` on a container taken
from the game's archive prints "Dumping Xbox Precompiled Shaders": compile options (asic GFX10, compiler NB,
pipeline, mesh pipeline flag), then per stage the official disassembly with comments, and every table by
field name:
- common: stage, vector and scalar register counts, wave32 flag, LDS size, scratch, `top_root_signature_dword_used`;
- `rootsig_layout[n]`: root_type (immediate sampler, descriptor table range, ...), table_offset_dwords,
  num_user_regs, resource_base_register, allocated_offset, orig_rootsig_slot_id;
- `bound_descriptor_loads[n]`: the instruction offset of each descriptor load with its resource class,
  index, space and kind;
- `used_resource[n]`: type, descriptor register count, lower bound, stride, dynamically indexed;
- pixel: `input_semantic[n]` (usage, channel mask, flat, linear, 16-bit modes, param slot), and the hardware
  registers bit by bit: `reg_spi_shader_pgm_rsrc2_ps` (with `user_sgpr`), `reg_spi_ps_in_control`,
  `reg_spi_ps_input_addr` (which barycentrics, position, front face, ancillary, coverage are loaded),
  `reg_db_shader_control` (kill enable, depth export, early-Z order), `reg_cb_shader_mask`, the export patches.
Seen on `PS_LinearDepthOpaque`: `user_sgpr: 17`, the code's first lines move s9 (a user register, a table
address) and `s_mov_b32 m0, s17`: s17, the register right after the 17 user registers, is the interpolation
mask the hardware loads. That explains the refusal "reads input register s17" (113 scene rows) outright, and
the dump's comment names s0 as the pixel state word.

**b. It compiles new shaders to console code.** `dxc.exe -T ps_6_6 -E main x.hlsl -Fo x.bin -Fc x.lst` (a root
signature is required for precompilation) produces the same container family with the same listing. So any
construct can be written in HLSL and its exact console form read off: discard, derivatives, loops, wave
operations, mesh outputs, ray queries. My probe (`work\t2.hlsl`, `t2.lst`) shows the discard idiom and the
quad mode for derivatives directly.

What this changes:
- Starting conditions for every program come from the official dump, not from inference.
- Every refusal class can be reproduced on purpose from known source, so the converter's rule for it can be
  written against ground truth and tested on unlimited source/console pairs.
- A second proof method: write the HLSL for a family, compile it with this compiler, and compare the listing
  with the game's. A matching listing is a proof of the source, and real source compiles to ordinary PC
  shaders instead of lifted register code.

## 2. Headers (`...\GXDK\gameKit\Include\Scarlett\`)
- `d3d12_xs.h` (2 MB): every console graphics interface and method in order, every console-only structure,
  flag and enum. First fact from it: barrier layout 31 is `D3D12_BARRIER_LAYOUT_PRESENT` (32 is the
  direct-queue-read / compute-accessible layout); on PC, present is the common layout, so gfx's substitution
  was right by accident and the name in our notes was off by one.
- `xg_xs.h` (texture layout), `dstorage_xs.h` (storage), `dxcapi_xs.h` and `xdxcapi.h` (compiler interface),
  `d3d12shader_xs.h`, `aco_xbox.h` and `aco_compute_pso.h` (the precompiled compute form the upscaler library
  uses), `XBTC.h` (texture compression), `..\xmem.h`, `xapu.h`, `acphal.h`, `xaudio2xbox.h`.
- **`XDXRStandaloneTraverse*.hlsli` + `XDXRStandaloneTraverseReadMe.md`: Microsoft's HLSL source for the
  console's ray-tracing traversal** (short stack, long stack, hash table, CPU variants). The game's "walk"
  code is very likely compiled from these.

## 3. Tools and libraries that run on PC (`...\GXDK\bin\Scarlett\`)
`xg_xs.dll` and `xgs12_pc_xs.dll` (the texture-layout library for PC tools), `BCPack.dll` and `XBTC.exe`
(the console's texture compression), `xdxrofflinebvh.dll` (the offline builder of ray-tracing structures:
the source of the prebuilt structures the game rehydrates), `PhSO_xs.exe` (pipeline precompile). All
Microsoft-signed. Uses: oracles for our own decoders' tests; not shipped, not linked into the runtime.

## 4. Symbol files shipped with the kit (`gameKit\symbols`, `toolKit\symbols`)
For the compiler back ends, the console graphics runtime, the ray-tracing runtime and the game runtime
library. Names of functions and structures are readable from them as shipped.

## 5. Not unpacked yet
The documentation (`GDK.chm`, in the Gaming Tools installer), the game-runtime headers (users, saves, store,
packages) and the PC development part. The copied installer files are under `pkg\` (5 GB) and go once those
are pulled.

## What the kit is not
It is not the game's source and it contains no PC graphics back end for this game. The game's shaders still
have to be converted and its graphics calls answered; the kit removes the guessing about what they mean.

## The console graphics driver runs on this PC in null-GPU mode (2026-11-27 night, proven)

The kit's `bin\Scarlett\d3d12_xs.dll` (116 exports: D3D12CreateDevice, D3D12XboxCreateDevice,
D3D12XboxSetProcessDebugFlags, DXGIXPresentArray, ...) loads `xgs12_pc_xs.dll`, a PC build of the console
driver (exports UMDCreateDevice12, UMDSetNullGpuMode, UMDPresentArray, UMDInternalDriverCallX; imports
xbsc_xs.dll and xg_xs.dll). Both Microsoft-signed. It is what the kit's offline pipeline tool
(`PhSO_xs.exe`, `PhSO_pc_xs.dll`: SerializeGraphics/Compute/MeshPipelineState) stands on.

Probe `scratch\port\exe\tools\kit_nullgpu_probe.py`: `D3D12XboxCreateDevice(NULL, params, IID_ID3D12Device)`
with `Version = D3D12_SDK_VERSION` (0x20004; any other value is E_INVALIDARG) and
`ProcessDebugFlags = D3D12XBOX_PROCESS_DEBUG_FLAG_NULL_GPU (0x00400000) | VALIDATED (1)` returns S_OK and a
device. Not yet tried: queues, lists, resource creation, execution, the debug messages' route.

What it is for: ground truth of what each console graphics call means (the real driver, with its validation
layer, taking the game's own arguments), a reference to diff gfx's answers against, and possibly a way to run
the game's render thread against the real driver with no picture to separate graphics faults from host,
memory and streaming faults. It cannot draw: there is no console GPU here. Lane H builds the oracle program.
The game was built with kit 10.0.26100.9605; this kit is 9661.
