# Work sheet (made from gate 0, 2026-11-27; train `main` 3104568)

Sources: `logs\native\gate0c.log` (real card, census on), `gate0c-dry.log` (bind only), lane X's `scratch\port\exe\BOUNDARY.tsv` (every import and interface call site in the exe: the full surface, of which a run shows only what it reaches).

## Gate 0 result
- The exe maps at its own base; 587 imports bind: ours 25, host 14, game 65, windows 459 (6 data), unwritten 24, missing on windows 0.
- The entry runs on the real card through: C runtime start, both console-profile reads (answered Series X), device creation at the virtual-memory call, the boot memory classes (7 regions; the write-only pool on 2 processor-writable card heaps end to end below 2^37), processor count, the system-services load.
- First stop: `unwritten import xgameruntime.dll!InitializeApiImplEx2` at census line 87. Owner: lane A (`sys`).
- Shader half of gate 0: 21,522 programs decode, 0 refused (`scratch\port\shader-census.md`).
- Open before gate 0 counts as passed: lane X verifies the ledger facts on its path.

## Console-only imports not written yet (the exe's own; from the dry run)
| Import | Owner |
|---|---|
| `acphal.dll!AcpHalAllocateShapeContexts` | A (sys): audio, counted silent stubs first |
| `acphal.dll!AcpHalCreate` | A (sys): audio, counted silent stubs first |
| `acphal.dll!AcpHalReleaseShapeContexts` | A (sys): audio, counted silent stubs first |
| `acphal.dll!ApuAlloc` | A (sys): audio, counted silent stubs first |
| `acphal.dll!ApuCreateHeap` | A (sys): audio, counted silent stubs first |
| `acphal.dll!ApuFree` | A (sys): audio, counted silent stubs first |
| `acphal.dll!ApuIsVirtualAddressValid` | A (sys): audio, counted silent stubs first |
| `acphal.dll!ApuMapApuAddress` | A (sys): audio, counted silent stubs first |
| `acphal.dll!ApuMapVirtualAddress` | A (sys): audio, counted silent stubs first |
| `api-ms-win-core-psm-appnotify-l1-1-0.dll!RegisterAppStateChangeNotification` | A (sys) |
| `api-ms-win-core-psm-appnotify-l1-1-0.dll!UnregisterAppStateChangeNotification` | A (sys) |
| `api-ms-win-core-psm-appnotify-l1-1-1.dll!RegisterAppConstrainedChangeNotification` | A (sys) |
| `api-ms-win-core-psm-appnotify-l1-1-1.dll!UnregisterAppConstrainedChangeNotification` | A (sys) |
| `chad.dll!XDspActivate` | A (sys) |
| `chad.dll!XDspConnectWithMaximumStreamLimit` | A (sys) |
| `chad.dll!XDspDeactivate` | A (sys) |
| `chad.dll!XDspDisconnect` | A (sys) |
| `chad.dll!XDspSubmitCommand` | A (sys) |
| `gameinput.dll!#1` | A (sys) |
| `xapu.dll!XApuConnect` | A (sys): audio, counted silent stubs first |
| `xapu.dll!XApuDequeueResult` | A (sys): audio, counted silent stubs first |
| `xapu.dll!XApuDisconnect` | A (sys): audio, counted silent stubs first |
| `xapu.dll!XApuEnqueueCommand` | A (sys): audio, counted silent stubs first |
| `xapu.dll!XApuGetResultCount` | A (sys): audio, counted silent stubs first |

Reached at run time through `GetProcAddress` (not in the import table): `xgameruntime.dll` QueryApiImpl, InitializeApiImpl, InitializeApiImplEx, InitializeApiImplEx2, XErrorReport, UninitializeApiImpl. Owner: A (sys).

## Order of first touch in the run (console-only and ours only; Windows' own omitted)
- census    50 d3d12_xs.dll!D3D12ConfigureVirtualMemoryX
- census    51 xmem.dll!XMemVirtualAlloc
- census    87 xgameruntime.dll!InitializeApiImplEx2

## Interface methods
None reached yet: the stop comes before the game makes its window and device object. Lane C works from lane X's BOUNDARY.tsv (slots and call sites) and from the start sequence; the next run past the system services extends this section.
