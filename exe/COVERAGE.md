# COVERAGE: what of the exe lane X has accounted for (true state, 2026-11-27)

"Read" = I followed the function's instructions or decompiled code and can state what it does, checked where the ledger says. "Classified" = assigned to a subsystem from names, strings, callers or callees, not read. "Listed" = known to exist (address, size). Nothing below is called read that was only listed.

## Whole-exe call-graph map: see MAP.md (X-520): 23,484 of 298,742 functions placed (7.9 %), boundary within 3 calls for 71 %.

## Honest totals by subsystem (lane X, 2026-11-27 night; ledger X-505)
Counts are of the 361,367 Ghidra functions. Scripts: `work\cov-read.py` and `work\cov-class.py`.
- **"Read"** = I decompiled the function and stated what it does in an answer (work\*.c).
- **"Decompiled, scanned"** = decompiled in a batch and classified by a script (call shape and result use), but not read line by line.
- **"Classified"** = assigned to a subsystem only because it calls that subsystem's imports (BOUNDARY.tsv) or a runtime forwarder.
- **"Untouched"** = everything else.

| subsystem | read | decompiled, scanned | classified (calls its imports) | notes |
|---|---|---|---|---|
| graphics device, command lists, barriers, queries, fences | ~104 | — | 34 by import; plus 67 list users and 55 device users found by vtable scans | LIST-SLOTS.md has about 45 list slots; device slots in the ledger |
| system services (XGameRuntime) | ~15 by hand, plus 161 forwarders by shape | 261 callers | 261 | SYSTEM-SLOTS.md: all 161 methods, names from the PC runtime |
| pack / decrypt / early boot | ~56 | — | — | the PRIV decoder, the pack open path |
| memory, heaps, arena, start-up order | ~29 | — | 44 | B-01..B-05, START-ORDER.md |
| audio | ~26 | — | 38 | A-06, E-05; the mixer graph is only partly read |
| streaming, textures, maps | ~22 | — | (files 235) | E-02..E-05 |
| shaders and pipelines | ~10 | — | — | D-04, ORCH-VP |
| ray tracing (exe side) | ~2 | — | — | the builder DLL's 52 kernels are disassembled (F-05), which is not counted here |
| threads / sync | few | — | 248 | |
| network (WinHTTP, sockets, libHttpClient) | 1 | — | 145 | |
| files | few | — | 235 | |
| video (Bink) | 3 | — | 19 | |
| C/C++ runtime | 29 | — | 18,590 | |
| **total** | **~260 read (0.07 %) + 161 forwarders by shape** | **261** | **19,630 (5.4 %)** | **untouched: about 341,500 functions (94.5 %)** |

- **What this means:**
  - Every import and every console API boundary is mapped: BOUNDARY.tsv, LIST-SLOTS.md, SYSTEM-SLOTS.md.
  - The paths the lanes have stopped on are read.
  - **The game's own logic is essentially unread:** gameplay, AI, world streaming policy, UI and scripts. Nothing in it is needed until a lane stops there.
- The older sections below are kept as history. Their per-request counts are folded into this table.

## File byte ranges (file 0x729D400 bytes, no overlay; `pe\sections.tsv`)
| range (file offset) | what | accounted | how |
|---|---|---|---|
| 0x0..0x400 | DOS + PE headers, section table | full | `tools\pe.py` parses every field used; X-1, X-2 |
| 0x400..0x5F3FE00 .text (code 0x5F3F966 + 0x9A pad) | code | structure: full; meaning: see Code | .pdata covers 0x58132A9 bytes; gaps 0x4247ED bytes of decoded code (no unwind entry: leaf functions, thunks) and 0x307ED0 bytes of int3/nop/zero padding; every byte is in one of the three (`tools\xscan` stderr) |
| 0x5F3FE00..0x67E0C00 .rdata (0x8A0C0C) | read-only data | partial | known inside it: IAT (0x6793490, 0x1478), import directory/names, export directory, TLS callbacks array, load config (0x6158D20), debug dir, exception handler RVAs, vtables (2,598 `_purecall` slots), cipher tables (0x6036F30.., X-56), key table and blobs (0x66E5900.., X-54), strings. Not yet: a full string/vtable/RTTI census |
| 0x67E0C00..0x6E03A00 .data file part (0x622E00) | initialised data | not mapped | |
| (no file bytes) .data 0x622E00..0x43EC398 | zero-fill globals (~61 MiB) | the globals named in the ledger only | X-3 |
| 0x6E03A00..0x7170600 .pdata | 299,257 unwind entries | full (parsed) | X-7 |
| 0x7170600 .retplne (0xE4) | retpoline marker section | listed | |
| 0x7170800 .tls (0x1481) | TLS template | header parsed | X-6 |
| 0x7171E00 .voltbl (0x724) | volatile metadata | listed | |
| 0x7172600 .xbld (0x6B9), 0x729D200 .xbld (0xDC) | console build sections (two) | listed | |
| 0x7172E00..0x729D200 .reloc | 2,763 blocks, 598,282 DIR64 | full (parsed, counted) | X-8 |

## Code
- Functions: Ghidra 361,367; .pdata 299,257 ranges (chained entries split one function into several ranges).
- **Boundary (every import, every code site): complete for direct, thunk, register and CFG forms**, both readings, `BOUNDARY.tsv` (X-11). Interface-table (vtable) calls: not started.
- **Read: 38 functions**, all on two paths: the console profile (FUN_1455deb88, FUN_140075140, FUN_141e1cf60 head, FUN_142479690, third caller site) and the pack open/decrypt path (FUN_141fb2600, FUN_140fc21c0, FUN_140fc2240, FUN_140fc2540, FUN_14087aec0/af70/aff0/b0b0/b0f0, FUN_1408ec200/210/360, FUN_140a348a0/349a0/34970/34980, FUN_1406bd050/090/100/110/150/160, FUN_141fb2300/2310/2780, FUN_144e6f740, FUN_140536a70/6ac0, FUN_140613880, FUN_144c11250 (switch), FUN_1419056f0, FUN_140193f90, FUN_140575a70/5a90/5ac0, FUN_141b952e0, FUN_144c115e0, FUN_1455dc660, FUN_1455dbcf0, FUN_145642c50 (every instruction), FUN_145643140 (head), FUN_140038300, FUN_144db65b0/6600, FUN_1455b2600, FUN_1400c6950, FUN_141330ad0, FUN_141331670, FUN_145520ac0, FUN_145305ee0, FUN_1428cd3b0 (head), FUN_1428cf820, FUN_14550db40, FUN_140968490). Decompiled text kept in `work\*.c`.
- **Read since (requests A-01, A-02, B-01, C-01, F-01): 27 more exe functions**: FUN_141e1cf60 (whole), FUN_141e86440, FUN_141e6c110, FUN_145eb2780, FUN_142474660, FUN_140f2c470 (the scatter loop), FUN_140b18dc0, FUN_142478440 (whole, 625 decompiled lines), FUN_142481e90 (whole), FUN_142490a20 and FUN_140ea6c60 (instruction diff), FUN_142490110 (the desc fill), FUN_141e0a320 (head), FUN_1456a1d54 (the _initterm part), FUN_1455e2910, FUN_1455e28d8, FUN_1455e2a70, FUN_1455e29dc, FUN_1455e2800, FUN_1455e286c, FUN_1455e2768, FUN_1455e27b4 (by its strings), FUN_1455e8858 and FUN_1455dd354 (at their sites), FUN_1455dcf80 (FreeLibrary sites), FUN_142479690 (profile budgets), FUN_1428cdfc0 (caller only). DLLs: XboxBvhBuilder ctor/Build/Copy/Prebuild/Rehydrate exports (top level), FidelityFX loader FUN_180001000. **Total read: ~65 exe functions + 6 DLL functions.**
- **Read since (requests A-04..A-06, B-02, B-03, C-02..C-05, D-03, F-02, F-03; 2026-11-27 afternoon): about 90 more exe functions.** They cover:
  - TLS: every gs:[58h] read, by sweep (X-190).
  - XGameRuntime: the init/forwarder path FUN_1455e2a70, FUN_1455de048, and all 161 forwarders by shape (X-200..X-209).
  - Resources: device slot 133/127 creation FUN_14006dc20 and FUN_14193de10 (X-210..X-217).
  - The view table and chunk ring: FUN_141cf3280, FUN_145c5ff00, FUN_14555e340, FUN_1455ac240, FUN_140032130, FUN_144d9efd0, FUN_14247ac20, FUN_14005c280, FUN_1400049b0, FUN_144e9b480, FUN_1450b8970, FUN_144da9f80, FUN_141f75eb0, FUN_1424749d0 (X-230..X-251).
  - The XMem hook dispatcher 0x144deb430 and callback 0x145eb2730 (X-252, X-253); the 11 readers of device byte +0x18 (X-254).
  - The loader budget readers (X-245, X-246).
  - Audio start-up and commands: FUN_1443ad8b0, FUN_1443aec40, FUN_144eaa840 and others (X-260..X-266).
  - The DXGI chain FUN_142481ca0 (X-275..X-277).
  - The PRIV decoder FUN_1455ac630 in full (X-284..X-286).
  - The effect lookup FUN_141adcc20, FUN_144f28cd0, FUN_14247b530 (head) (X-270..X-274).
- **Data formats now read in full and checked against all items:** the PRIV root signature (26,503 chunks, `tools\priv.py`); codec 13 = raw deflate (26,503 containers); the compute-name records of shaders.rpf entry 2 (2,689, X-288). The walk-program instruction totals were counted with my own RDNA2 decoder (`tools
dna.py`, X-220..X-224).
- C++ initializer tables located: _initterm_e [0x1467919e8, 0x146791a08), _initterm [0x14678f680, 0x146791958) (1,114 slots), TLS-dynamic initializers [0x146791968, 0x1467919e0) walked by TLS callback 0. Not yet enumerated entry by entry.
- (Superseded by the totals table above: classified 19,630 by imports; untouched ~341,500.)
- Located but not read: an AES-NI / table-AES library (0x14215e000..0x142163000 and leaf code 0x145647000..0x14564b000), SHA-256/SHA-1/MD5 constants (X- pending), 11 sites of the TEA constant.

## Next, in order
1. Lanes' requests: all answered as of 2026-11-27 evening. Still open inside them: C-01#17 (console list slot numbering, the Clear* slots), C-01#14 (slots 18/19/27/39/36/2), the remaining 6,908 containers without a layout_hash match (D-03), the graphics stages' names (F-03), and A-02 for libHttpClient/XCurl/Bink. The 161 XGameRuntime forwarders and their QueryApiImpl GUIDs (system services) go into BOUNDARY.
2. Interface-table calls into BOUNDARY: the device, command list and queue vtables (from D3D12XboxCreateDevice's out-pointer onwards), DirectStorage factory/queue/file objects, GameInput, audio objects; slot, call sites, argument shapes.
3. Plan section 3 audit (ledger X-100..) and the native-*.md / PROBES.md / PAIR-ONE-HOME.md claims.
4. Platform layer just inside the boundary: memory classes (the 23 XMemVirtualAlloc sites), streamer/loader, render device layer, pack/file system (begun), settings, threads/jobs, frame loop.
