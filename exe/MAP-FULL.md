# MAP-FULL: the whole exe on one map (lane X)

game_scarlett_master.exe. Each whole-exe pass is a script in `exe\map\` that can be rerun, with its tables beside it; facts carry X-ids in LEDGER.md.

The graph comes from `tools\xscan\target\release\xscan.exe <exe> --graph map`, which takes about 2 s and writes:

| file | contents |
|---|---|
| funcs | functions |
| calls | calls |
| data | data operands |
| icalls | slot calls |
| fptr | code addresses loaded as data |
| stores | code addresses stored into globals |

Per-thread offsets come from `xscan <exe> --tlsoff > map/tls-access.tsv`.

To rerun, in order: pass1, pass2, pass3, pass4, pass4b, pass4c, pass4d, pass2b, pass5, pass6, pass7.

Helpers:

| script | what it does |
|---|---|
| family.py | one family's tables |
| strided.py | record tables |
| cbsinks.py | callback sinks |
| regkeys.py | registrar keys |
| tlsuse.py | what a TLS offset feeds |

## Summary
- **Functions:** 436,266 in 96.7 MB of code.
- **Platform contact:** at most 1,226 functions call the platform themselves: imports, driver and object slots, and system forwarders. That figure is the per-area counts summed, so a function in two areas counts twice. Excluding memory and threads (which everything uses), graphics has 124, files 89, audio 40, input 2, network 144, system 270 and video 30.
- **Class families:** 24,785 interface families come from 30,129 code-pointer tables. 2,624 of them have more than one table, and 205 are named.

**Unplaced, stated honestly (by bytes of code):**

| placement | functions | code | how |
|---|---|---|---|
| named family | 7,535 (1.7%) | 2.3% | the family's members carry direct evidence |
| own evidence | 613 (0.1%) | 0.3% | a subsystem string, or a call into the platform |
| unnamed family | 163,909 (37.6%) | 34.1% | structurally placed (tables, constructors, private helpers) but not named |
| no family, no evidence | 264,209 (60.6%) | 63.3% | unplaced |

So 97.4% of the code has no subsystem name, and 63.3% is not placed even structurally.

The exe is name-poor: 8,292 strings, RTTI on 90 tables, and keys are 32-bit hashes. Names will come from matching. The unnamed families (slot counts, shared slots) and the 19,535 registrar hashes (X-621) are what RDR2's class list gets matched against.

**Subsystems with direct evidence** (functions placed / families named): graphics 1,768 / 41, files and streaming 1,324 / 14, platform services 1,413 / 62, game 1,269 / 24, audio 538 / 7, camera and cutscenes 516 / 3, network 443 / 26, UI 341 / 6, animation 276 / 10. The full table is in map/subsystem-summary.tsv; each family is in map/families.tsv.

## 1. Inventory and call graph (pass1.py → functions.tsv, sccs.tsv, bands.tsv)
- **Functions:** 436,266. 298,742 have .pdata, with 515 chained unwind fragments folded into their parents. The other 137,524 are gap ranges in .text without .pdata (thunks, leaf stubs, padding).
- **Calls:** 1,118,907 direct call edges, and 87,074 slot calls (`call [reg+disp]`).
- **Callers:** 181,665 functions have no direct caller. With pointer edges (pass 2b) only 24,362 have no incoming edge of any kind; these are dead code or reached through computed jumps.
- **Leaves:** 104,019.
- **Imports:** 19,232 functions call an import directly, using 569 distinct imports.
- **Clusters:** 301 strongly connected clusters; the largest have 302, 153 and 118 functions.
- **Most-called:** FUN_144d9c130 (31,219 callers), FUN_140c884b0 (the lazy registrar), FUN_1403aa8f0.

## 2. Platform reach (pass2.py → reach.tsv; pass2b.py → reach-all.tsv)
Distance from a function to each platform area. 0 means the function calls the area itself.

The "any" columns differ by edges:
- **direct:** direct calls only.
- **all edges:** direct calls plus pointer edges. A function that loads a code address reaches it; a function that loads a table reaches the table's entries. The pointer edges over-approximate by design, so "any (all edges)" is what may run, not what does.

| area | calls it itself | ≤2 (direct) | ≤5 (direct) | any (direct) | ≤2 (all edges) | any (all edges) |
|---|---|---|---|---|---|---|
| graphics | 124 | 1,008 | 3,329 | 21,832 | 1,027 | 58,141 |
| video | 30 | 62 | 117 | 377 | 66 | 50,812 |
| memory | 63 | 6,188 | 43,180 | 217,414 | 6,208 | 248,828 |
| files | 89 | 1,018 | 7,320 | 39,110 | 1,106 | 105,582 |
| audio | 40 | 72 | 98 | 103 | 78 | 52,130 |
| input | 2 | 17 | 34 | 45 | 18 | 58,332 |
| network | 144 | 283 | 1,084 | 29,875 | 298 | 58,798 |
| system | 270 | 862 | 1,593 | 12,079 | 977 | 62,406 |
| threads/timing | 464 | 43,963 | 135,752 | 223,797 | 46,397 | 252,179 |

Reaching no platform area at all: 211,510 functions over direct calls, 183,142 over all edges.

## 3. Strings (pass3.py → strings.tsv, func-strings.tsv, platform-strings.tsv)
- **Count:** 8,292 strings (57 in UTF-16). 3,868 are referenced by code and 1,923 by data pointers; 2,624 functions reference one.
- **Naming:** names are mostly hashes, and some strings are decoded at run time (FUN_143751e70).
- **Platform strings:** 273. Among them are fiDeviceDirectStorage, platform:/ and %PLATFORM%, :xbsx, sgaWindowClass, Fake Audio Mixer, RawStreamer, the RTM Spatial Streamer, driverSettings_RpfDirectory, XboxServicesAPI/2026.04.20260826.4, and the breakpad paths.

## 4. Code-pointer tables in data: the interfaces (pass4*.py, family.py, strided.py, cbsinks.py, regkeys.py)
- **Static tables:** 30,129, with 519,156 entries (tables.tsv, table-entries.tsv). A table is a run of ≥2 function starts in .rdata/.data, split wherever code loads an address.
  - 24,222 are loaded by code at their start (constructors).
  - Only 90 have RTTI (std/exception classes). Strings name 598 (table-names.tsv).
  - The CRT arrays are taken out (X-620, init-array.tsv): the onexit table at 0x14678f658, and the initializer array [0x14678f680, 0x146791958). The initializer array has 1,115 slots, which FUN_1456a1d54 runs through _initterm 0x145f406c0. The PE TLS callbacks 0x146791a18 are also excluded.
- **Class families:** 24,785, made by joining tables that share an entry used by ≤4 tables (families.tsv). Looser joins chain unrelated classes together: at 8 shared tables, one family takes 2,204 tables.
- **Tables filled at run time:** 2,171 runs holding 32,635 slots, written by 390 initializers (rt-tables.tsv). There are also 56 registration-list heads, read and written by ≥20 functions each (rt-lists.tsv). Strided record tables: 18, with 654 records (strided.tsv).
- **Code addresses loaded as data:** 94,551 distinct functions (fptr.tsv).
- **Lazy registrar FUN_140c884b0** (X-621): 19,535 calls. Each registers a descriptor of {+0x8 member list, +0x10 32-bit name hash, +0x14 size, +0x18 flags} with a builder, into the hash map at [0x14abcd240]. The 19,535 hashes are all distinct (registrar-keys.tsv); only one matches a joaat of an exe string ("version"). They are type descriptors with sizes and member lists, most likely the parser's structures, and the RDR2 class list's names will match them through joaat. **Named (X-646):** a key is joaat of the name as written (case-sensitive), with `::` spelled `__`. 210 keys are now named in registrar-keys.tsv (the orchestrator's match, rdr2/type-names.tsv); each size is the descriptor's own +0x14, so the size column is consistent by construction, not an independent check. These registrar keys are a different space from the RTTI-like **type ids**: about 6,860 GetTypeId constants (`mov dword [rdx],imm; ret`) that also appear in an IsA (`cmp edx,imm`). For example, the mount class has registrar key 0x4CDE119B and type id 0x9C58A181. None of the 210 names, in any tested form (as written, lower case, `::`/`__`/last part, `class `/mangled, crc32, fnv1a), hashes to a type id. So the type ids are not a joaat of the registrar name, and their name space is still open (work/a/typeids.py, typeids.tsv).

Seams found:

| seam | where | notes |
|---|---|---|
| file devices | 81-slot family: local Win32 0x1462fdae0 (22 slots call the file API), DirectStorage 0x1462fc550, memory:, count:, growbuffer:, tcpip:; 130-slot family: RawStreamer 0x14631cdd0, 0x1462fd480 | X-618. The PC file seam |
| allocator | FUN_140003a10(size, align) → the per-thread current allocator at TLS+0x13a8, falling back to the master [0x14aad45b0] (written by FUN_141e1cf60, FUN_14221aae0) → FUN_144fac3c0. FUN_144f97130(size) is the 16-aligned form | 14 sites switch TLS+0x13a8 (scoped allocators) |
| audio output | 0x1465f4730 / 0x1465f4660; Fake Audio Mixer 0x1465f48b0; 0x1465f4fc0 | X-619 |
| input | GameInput is called directly only by FUN_1459258a0 and FUN_145f3fed0; table 0x146187bb0 | the rest goes through GameInput's own COM slots |
| UI renderer | Scaleform HAL 0x146568e48, 0x146590048, 0x1466315f8 | renders through grc |
| FSR | 0x146300b50 (5 slots call graphics) | |
| network | 36 tables of the HTTP and services client (HttpCall, SCS, ros-) | |
| registration | registrar map [0x14abcd240]; list heads 0x146df5b88 (1,426 functions), 0x14abce390 (an intrusive list) | X-620, X-621 |

### PC seams already present (from the seam answers: seams-switch.md, upscaler.md)
| seam | what is there | verdict |
|---|---|---|
| files | the local Win32 device 0x1462fdae0 (22 slots call the file API); the mount choice is the definition bool +0x92 (patch 0x141d4c9ef) and the "g:" prefix | switchable with a patch for loose files and mounts; pool-page streaming stays on DirectStorage slots 68/70 (X-630) |
| audio | the engine's own software mixer ("Fake Audio Mixer", always used); hardware output object 0x1465f4730 | the output object is answer-only (X-631) |
| input | GameInput ordinal #1 + COM | probably switchable today |
| upscaler | kind choice FUN_1407e93f0: Series X → the engine's TAA2U at scale 1.0; FSR only on the smaller console | no FSR on the Series X target (X-632) |
| render state | ids at ctx+0x1236c / +0x1236e / +0x12378, dirty bits 19/20/21 = the PC layout | pinned (X-634) |
| command interface | per-context tables 0x1461ecfc0 (95 slots) / 0x1461ed2c0 (91 slots), FUN_144e6b090, 69 callers | a partial seam beside the direct-call back end (X-635) |

Still open in pass 4:
- **Script natives:** there is no static table, and the registrar is not pinned. Candidates with many calls from few callers (cbsinks.tsv): FUN_14165d4b0 (1,449 calls from 43 functions), FUN_141c86590 (2,067 from 380), FUN_141ac4360 (628 from 13).
- **Job system:** not named; 27 tables call thread functions directly (seams-platform.tsv).
- **Slot-to-table matching:** matching icalls.tsv displacements to tables needs object types; that is for the RDR2 list.

## 5. Per-thread (TLS) and global state (pass5.py → tls.tsv, globals.tsv; tlsuse.py) — X-623
**TLS:**
- **Block:** 0x1480 bytes (template 0x14af3d000, index word 0x146e08b2c, callbacks 0x1455dd4f4 and 0x1455e2ebc). The exe is TLS index 0.
- **Use:** 416 offsets, used by 12,778 functions over 54,497 sites; 331 offsets are written.

| offset | meaning |
|---|---|
| +0x8 | the on-demand thread_local init flag (10,176 functions); else FUN_1455db994 |
| +0x4 | the thread-safe static init epoch (FUN_1455db8cc) |
| +0x12a8 | the graphics context (1,546 functions) |
| +0x13a8 | the current allocator (§4) |
| +0x1438 / +0x1440 | the cached thread id and its valid byte (FUN_1400063f0), for the recursive locks FUN_1402c59f0 and FUN_1400716e0 |
| +0x1448 | 3,466 reads, one setter (FUN_1450f7570, 33 callers); saved and restored around FUN_1450f7620 / FUN_1450f75c0, the CLWB write-back of X-617. A per-thread scope pointer (lead) |
| +0x8b0 .. +0x900 | the command-list allocation header (earlier ledger) |

**Globals:**
- **.data:** 0x43ec398 bytes, of which 0x622e00 are in the file.
- **Touched by code:** 223,950 globals. 158,473 are written and 65,477 only read; 181,001 are in the zero-filled part.
- **Shared mutable state:** 24,611 globals are written by ≥2 functions and 144 by ≥10.
- **Most shared:** the TLS index word (11,829 functions), 0x14abbe7c0 (7,212 functions, no direct writer), 0x14aad44e0 (6,698), 0x14abb6918 (5,546), 0x14abbef40 (5,464).

## 6. Embedded data (pass6.py → embedded.tsv, sections.tsv) — X-624

| section | size |
|---|---|
| .text | 95.2 MiB |
| .rdata | 8.6 MiB |
| .data | 67.9 MiB virtual, 6.1 MiB in the file |
| .pdata | 3.4 MiB |
| .reloc | 1.2 MiB |
| .tls | 0x1481 bytes |

Found in .rdata and .data:
- **Shaders:** 10 small DXBC/DXIL containers (about 1 KiB each, in .data, nothing pointing at their starts).
- **Certificates:** 29 PEM certificates (the network trust roots).
- **Images and text:** 1 PNG, 1 DDS, 1 font, and XML/JSON snippets.
- **Tables:** 1.99 MiB of high-entropy tables. The largest, 0x146065f50 (0x50c87 bytes), is decoded by FUN_145643ca0 into a checked 0x48000-byte buffer; three tables at 0x14641ce40.. feed the byte lookup FUN_145359150.
- **Not present:** no PE images, archives, RAGE resources or compressed frames. The game's data comes from its files.

## 7. Subsystems (pass7.py → subsystems.tsv, families.tsv, subsystem-summary.tsv)
The method and figures are in the Summary above:
- A function is placed by its own direct evidence or by its class family. Strings and calls into the platform are evidence; memory and thread calls are not, since everything makes them.
- No call-graph voting or address smoothing is used: both were tried, and they spread hub labels over most of the exe.

Next:
- Match the unnamed families and the registrar hashes against RDR2's class list.
- Read the script-native and job-system candidates.
- Split "platform services" once names arrive. It holds the system-call families (packages, users, PSM) and is the one label inferred from platform calls alone.
