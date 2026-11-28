# The game's upscaler and its PC twin

> **CORRECTION, 2026-11-27 late night (lane X, X-632, `exe\answers\upscaler.md`).** On the Series X profile the game does NOT use the FidelityFX library. Its selector (FUN_1407e93f0) picks the engine's own TAA upscaler (kind 6) unless the console mode is the smaller console, and only then the FidelityFX path (kind 7). With our Series X answer `ffxCreateContext` is never called (the gathering run agrees: no `ffx*` call in 230 presents), and the TAA pass renders at output size times a scale that defaults to 1.0. So: the FSR 4.1.1 library and its 29 console-code programs are NOT part of what a Series X player sees, and nothing needs converting there. The owner's decision stands as given (DLSS the default for the upscaling pass, the console's own pass the backup): DLSS plugs in at the four FidelityFX entries, which means one patched selector so the Series X profile takes kind 7, with the engine's own TAA pass (the true Series X picture) as the fallback. What else differs between the two kinds is being read by lane X before anything is built.

2026-11-27 night, orchestrator. The owner approved the download.

## What the game ships (read from its two libraries, not run)

- `amd_fidelityfx_loader_xbox.dll` (13 KB, loader 1.0.2.0) and `amd_fidelityfx_upscaler_xbox.dll` (786 KB,
  library 3.1.5.0, **FSR 4.1.1**, the 8-bit model: `ffxProvider_FSR4_Int8`, `FSR4-i8`). The game imports
  four entry points from the loader: `ffxCreateContext`, `ffxDestroyContext`, `ffxDispatch`, `ffxQuery`
  (6 call sites).
- It is a fixed shipping configuration (its own name inside: `fsr4_full_720p1080p_input_sanitize_scarlett`):
  fixed-resolution Quality mode, linear colour, inverted depth, auto exposure, HDR, low-resolution
  non-jittered motion vectors. So the console renders below output size and this pass makes the final
  picture: it is part of "what a Series X player sees".
- Its 29 shader programs are console code only: every container is `SFI0 ISG1 OSG1 PSV0 RTS0 HASH ACCC`,
  with no PC program part. It creates them with the console's pipeline deserializer and its messages say
  that on failure it falls back to a second path, which needs program parts this file does not carry.
- **These 29 programs are outside the scene set** (they are in the library, not in the shader archive), so
  nobody counted or converted them. Today we load this library as it is and answer its console graphics
  calls; whether its context is created at all is unknown until a run logs it.

## The PC twin (downloaded, not run)

- Source: AMD's own public release, `FidelityFX-Samples-v2.3.0-prebuilt.zip` (127,451,548 bytes, SHA-256
  f90890b9323bb2f4...), the release whose notes say "AMD FSR Upscaling 4.1.1". Kept in
  `C:\Claude\tools\fidelityfx\v2.3.0\` (zip, `lib\`, `include\`).
- `lib\amd_fidelityfx_loader_dx12.dll` (26 KB) and `lib\amd_fidelityfx_upscaler_dx12.dll` (28.8 MB): both
  carry a valid signature of Advanced Micro Devices. Same five entry points (the four the game imports plus
  `ffxConfigure`), same library version 3.1.5, same FSR 4.1.1, the same provider classes
  (`ffxProvider_FSR4_Common`, `ffxProvider_FSR4_Int8`, `Fsr4Int8UpscalerModel`), and its programs in the
  PC form (1,028 containers with PC program parts). It also holds FSR 3.1 and FSR 2 providers.
- `include\`: the public interface headers of the same release (`ffx_api.h`, `ffx_api_types.h`,
  `ffx_upscale.h`, `dx12\ffx_api_dx12.h`; MIT notice at the top of each).

## The owner's decision (2026-11-27 night): DLSS is the default for this pass

"DLSS would look better, so I would substitute that in... make the DLSS the default for this pass, and keep the console's FSR4 as a backup." PLAN section 15, Decision 7. Order of choice at run time: DLSS; then the console's own FSR 4 (the vendor's PC library if it runs FSR 4 on this card, or the console library's 29 programs once converted); the switch names which one ran.

**The DLSS SDK (downloaded, not run).** NVIDIA's own public release v310.9.16 (`DLSS-v310.9.16.zip`, 718,535,894 bytes, SHA-256 418d6c685b062855...), kept in `C:\Claude\tools\dlss\v310.9.16\` (zip and `sdk\`: `include`, `lib\Windows_x86_64` with the `rel` and `dev` libraries and the link libraries, `doc` with the programming guide, `LICENSE.txt`). `nvngx_dlss.dll` carries a valid NVIDIA signature, version 310.9.16. Its licence forbids redistribution and anything that would put it under an open-source licence: it never enters the git tree.

**What DLSS needs at the game's calls** (the same translation as the FSR swap, plus):
1. Start-up once on the real device (`NVSDK_NGX_D3D12_Init_with_ProjectID`, a project id of our own, custom engine type), capability query, and the optimal-settings query for Quality at the game's output size, to confirm it wants the game's render size.
2. One feature created with the game's configuration: render and output size, HDR input, inverted depth, low-resolution motion vectors, auto exposure, no jitter in the motion vectors.
3. Each frame: colour, depth, motion vectors, exposure if given, the bias mask from the game's reactive mask, output; jitter in pixels; motion-vector scale to pixels; the reset flag; then the list's cached state marked dirty.
4. The three conventions to verify against lane X's reading before the first frame is judged: jitter sign and units, motion-vector direction and scale, exposure value. Wrong ones show as ghosting or shimmer, not as an error.
5. Bindings from the SDK's headers, generated, with a layout test (LANES.md, languages and vendor interfaces). The helper header's inline functions are parameter-setting sequences; reproduce them through the C parameter calls.

## What is not known

- **Whether FSR 4 runs on the RTX 3080 from this library.** The release notes list Radeon cards for FSR 4
  and the library refers to the vendor's driver library. On another vendor's card it may pick FSR 3.1
  instead, which is a different picture from the console's. Only a test tells.
- The exact descriptors the game passes (which backend descriptor type the console build uses, the
  version descriptor, the flags and sizes). Lane X reads the 6 call sites.

## What the swap needs (lane C)

The four imports bound to the PC loader instead of the console image, with a thin translation at each
entry, because the game passes its console-shaped objects:
1. `ffxCreateContext`: walk the descriptor chain by type; put the real PC device into the backend
   descriptor (`ffxCreateBackendDX12Desc.device`); pass sizes and flags through; log them.
2. `ffxDispatch`: replace the command list and each `FfxApiResource`'s resource pointer (colour, depth,
   motion vectors, exposure, reactive, transparency, output) with the real PC objects behind ours, and give
   each its real state; the pass records into a PC command list, so the list's cached state must be marked
   dirty afterwards.
3. `ffxQuery`, `ffxDestroyContext`: pass through, with the context handle ours.
4. A switch (`VICTORY_UPSCALER=pc|console`) with the console image as the fallback, and a log line saying
   which provider the PC library chose (`ffxQuery` with the provider-version descriptor).
Proof before any game run: a software-renderer test that creates a context of the game's configuration and
dispatches once on dummy surfaces.

If the PC library will not run FSR 4 on this card, the other route is converting the console library's 29
programs with the compute converter (lanes H and E), which keeps the console's exact pass.
