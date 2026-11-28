# BOUNDARY: every import, every site (lane X)

Machine-readable: `BOUNDARY.tsv` (one row per site), `BOUNDARY-summary.tsv` (one row per import: code sites, data refs), `pe\imports.tsv` (587 imports with slot VA), `BOUNDARY-imports.tsv.thunks` (378 thunks: thunk VA, slot, dll, name). Regenerate: `tools\xscan` (R1), `tools\ghidra_xrefs.py` (R2), `tools\merge_boundary.py`.

## BOUNDARY.tsv columns
`dll, name, iat_va, site_va, func_va` (start of the .pdata range or decoded gap holding the site), `in_pdata` (1 = inside a .pdata range, 0 = gap code), `kind`, `insn`, `rcx rdx r8 r9` (last instruction writing each argument register since the previous call in the same range, as `addr: text`), `stack` (stores to [rsp+0x20..0x5f] in that window = arguments 5+), `window_has_branch` (1 = a branch lies between a register write and the call: the value may come from another path; read the site), `seen_by` (both / xscan / ghidra), `ghidra_function`.
Kinds: `call`/`jmp` [slot]; `mov` reg,[slot]; `call-reg` (call through a register loaded from a slot; the args are at this row); `call-thunk`/`jmp-thunk`/`jcc-thunk` (direct branch to a `jmp [slot]` thunk); `call-guard-rax` (CFG dispatch `call [ptr -> jmp rax]` with rax = a thunk address); `mov-ptr-thunk` (load of a data word holding a thunk address); `lea-thunk`; `raw-only-call` (bytes FF15/FF25 [slot] at an address the linear sweep did not decode; now 0 — an earlier 15 were an artifact of my own REX-prefix rule and are gone); `data-ptr-in-rdata/data` (8-aligned data word = a thunk address: vtables, mostly `_purecall`); `ghidra-data` (Ghidra-only DATA refs: 32-bit RVAs of exception handlers in unwind data); `ghidra-*` other Ghidra-only refs.
The argument columns are a window, not a data-flow proof: where `window_has_branch` is 1 or a column is empty, read the site before relying on it.

## Counts (X-11)
- 44,789 rows: 41,801 code sites (40,456 both readings, 1,345 xscan only: code Ghidra did not disassemble, mostly gaps and code after calls it took as no-return), 1 Ghidra-only header reference (0x140000160, the PE data directory's IAT field) and 2,987 data refs.
- 555 of 587 imports have at least one code site; the 32 without are listed in the ledger (X-12).
- Unknown left: calls through a pointer computed at run time (neither reading can see them).

## Console-only imports and their code sites
Counts exclude the thunk itself. Arguments per site: BOUNDARY.tsv. Interface-table calls (device, lists, queue, DirectStorage objects, input, audio objects): not yet in this file (next).

| dll | import | sites | site VAs |
|---|---|---|---|
| xmem.dll | XMemAlloc | 3 | 0x141d6be29, 0x142474572, 0x145b52570 |
| xmem.dll | XMemAllocDefault | 1 | 0x144deb540 |
| xmem.dll | XMemAllocatePhysicalPages | 4 | 0x141e6c22d, 0x141e866e4, 0x142216493, 0x145eb27a7 |
| xmem.dll | XMemFree | 3 | 0x1424745f8, 0x1443ae9a1, 0x1443ae9f7 |
| xmem.dll | XMemFreeDefault | 1 | 0x144e38fa0 |
| xmem.dll | XMemFreePhysicalPages | 3 | 0x141e6c32d, 0x141e868e2, 0x142473133 |
| xmem.dll | XMemGetWorkingSetStatistics | 3 | 0x142216008, 0x142216042, 0x14247454e |
| xmem.dll | XMemIsToolsMemAvailable | 1 | 0x142215fd7 |
| xmem.dll | XMemMapPhysicalPages | 12 | 0x141e6c295, 0x141e86738, 0x141e86760, 0x141e86784, 0x141e867ac, 0x141e867d1, 0x142216a1d, 0x1424730e9, 0x1424730fb, 0x14247310d, 0x14247311f, 0x142474671 |
| xmem.dll | XMemMapPhysicalPagesScatter | 2 | 0x140b18dde, 0x140f2cc3e |
| xmem.dll | XMemTransferMemory | 1 | 0x14221608e |
| xmem.dll | XMemVirtualAlloc | 23 | 0x14193e220, 0x141d6e64f, 0x141d6e67a, 0x141e1d00a, 0x141e1d039, 0x141e1d181, 0x141e1d288, 0x141e1d369, 0x141e1d4d6, 0x141e6c1a6, 0x141e6c1cb, 0x141e6c273, 0x141e6c451, 0x141e8649a, 0x141e8659e, 0x141e865d0, 0x141e86600, 0x141e86630, 0x141e8666c, 0x1422163ad, 0x1424786b9, 0x145ba6c30, 0x145eb1fbd |
| api-ms-win-core-psm-appnotify-l1-1-0.dll | RegisterAppStateChangeNotification | 2 | 0x141d10a49, 0x1455f666c |
| api-ms-win-core-psm-appnotify-l1-1-0.dll | UnregisterAppStateChangeNotification | 2 | 0x1422182a0, 0x1455f679b |
| api-ms-win-core-psm-appnotify-l1-1-1.dll | RegisterAppConstrainedChangeNotification | 1 | 0x141d10a68 |
| api-ms-win-core-psm-appnotify-l1-1-1.dll | UnregisterAppConstrainedChangeNotification | 1 | 0x1422182bd |
| d3d12_xs.dll | D3D12ConfigureVirtualMemoryX | 1 | 0x141e1cfe0 |
| d3d12_xs.dll | D3D12SerializeVersionedRootSignature | 2 | 0x14247fc80, 0x1455ac80a |
| d3d12_xs.dll | D3D12XboxCreateDevice | 1 | 0x1424785b7 |
| ADVAPI32.dll | RegCloseKey | 1 | 0x1455debf9 |
| ADVAPI32.dll | RegOpenKeyW | 1 | 0x1455debac |
| ADVAPI32.dll | RegQueryValueExW | 1 | 0x1455debec |
| GameInput.dll | #1 | 1 | 0x1459258c3 |
| chad.dll | XDspActivate | 1 | 0x1411d475d |
| chad.dll | XDspConnectWithMaximumStreamLimit | 1 | 0x145b5262e |
| chad.dll | XDspDeactivate | 1 | 0x141166020 |
| chad.dll | XDspDisconnect | 1 | 0x1443aea00 |
| chad.dll | XDspSubmitCommand | 1 | 0x144e5b20d |
| xg_xs.dll | XGCreateTextureComputer | 4 | 0x140344235, 0x140979c75, 0x1416f7141, 0x145121a5e |
| xg_xs.dll | XGSuggestSwizzleMode | 2 | 0x140c4b3ce, 0x144eccca2 |
| XboxBvhBuilder.dll | ??0XboxBvhBuilder | 1 | 0x14247944f |
| XboxBvhBuilder.dll | ??1XboxBvhBuilder | 1 | 0x14248b591 |
| XboxBvhBuilder.dll | ?BuildRaytracingAccelerationStructureBatched2X@XboxBvhBuilde | 10 | 0x140fe4fec, 0x140fe51e9, 0x140fe5221, 0x140fe5352, 0x140fe5500, 0x1424902ac, 0x1424904a9, 0x1424904e1, 0x142490612, 0x1424907c0 |
| XboxBvhBuilder.dll | ?CopyRaytracingAccelerationStructure@XboxBvhBuilder | 2 | 0x140bd9709, 0x142490959 |
| XboxBvhBuilder.dll | ?GetRaytracingAccelerationStructurePrebuildInfo@XboxBvhBuild | 3 | 0x14007595c, 0x144ee2b31, 0x1456ac171 |
| XboxBvhBuilder.dll | ?RehydrateRaytracingAccelerationStructureBatched2X@XboxBvhBu | 4 | 0x140ea6d5a, 0x140ea6e7c, 0x142490b1a, 0x142490c3c |
| XboxBvhBuilder.dll | ?Set64BitMortonCodes@XboxBvhBuilder | 8 | 0x14007579c, 0x1400759eb, 0x140fe51db, 0x140fe5576, 0x14249049b, 0x142490836, 0x1456ac119, 0x1456ac18d |
| XCRDAPI.dll | DStorageGetFactory | 1 | 0x141d8e4f0 |
| xapu.dll | XApuConnect | 1 | 0x1443aee69 |
| xapu.dll | XApuDequeueResult | 1 | 0x144eaa89a |
| xapu.dll | XApuDisconnect | 1 | 0x1443ae930 |
| xapu.dll | XApuEnqueueCommand | 4 | 0x1400483d5, 0x144ee9978, 0x144f2092d, 0x144f20bb8 |
| xapu.dll | XApuGetResultCount | 1 | 0x144eaa86b |
| AcpHal.dll | AcpHalAllocateShapeContexts | 1 | 0x1443aec73 |
| AcpHal.dll | AcpHalCreate | 1 | 0x1443aed98 |
| AcpHal.dll | AcpHalReleaseShapeContexts | 1 | 0x1443ae899 |
| AcpHal.dll | ApuAlloc | 1 | 0x1443a6126 |
| AcpHal.dll | ApuCreateHeap | 1 | 0x1443ad933 |
| AcpHal.dll | ApuFree | 1 | 0x1443aea10 |
| AcpHal.dll | ApuIsVirtualAddressValid | 4 | 0x140078790, 0x1400787e3, 0x140078afd, 0x140078b41 |
| AcpHal.dll | ApuMapApuAddress | 2 | 0x1400783f6, 0x140078485 |
| AcpHal.dll | ApuMapVirtualAddress | 4 | 0x14007879c, 0x1400787ef, 0x140078b09, 0x140078b4d |