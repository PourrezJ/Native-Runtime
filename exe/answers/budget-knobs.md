# Budget knobs: what the game's pools and budgets come from, and which we could serve changed (owner's question; ledger X-714)

All read-only. Extracts are in `exe\work\fxc\dump\` (scratch), never the game folder. Pack names are MurmurHash3 x64-128 (seed 0, h1) of the lower-cased path after the mount prefix (`FUN_144f66de0`, table 0x1465b23b0; script `tools/namehash.py`). Check: "data/visualsettings.dat" → 0xbcad8d976daf9071, its name in common.rpf.

## 1. The two files
| file | where | form | what it sets |
|---|---|---|---|
| `platform:/data/gameconfig` + "zmt" (`FUN_145b61000`, loader `FUN_141621a70`; strings 0x146781365) | **data.rpf entry 402**, name 0x2a226ee66a346dc0 = hash of "data/gameconfig" (a typed extension is dropped before hashing, `FUN_145305880`) | binary PSO, 96,088 bytes: PSIN 49,520 / LSCH 5,144 / LENM 720 / LSNS 40,588 / LGID / LRSC / CHKS | **not decoded yet.** Member names are hashes (no plain names in it), so the schema (LSCH) has to be walked. This is where pool counts and engine limits would be. Next step: the PSO reader |
| `commoncrc:/data/visualsettings` + ".dat" (`FUN_14577c7b0`) | **common.rpf entry 117** | text, 3,198 lines, "name value" | visual tunables only: LOD distances (`ped.lod.distance.high 10`, `car.lod.distance.high 80`, `lod.container.caploddist 750`), effects (rain 16,384 particles), lights, water, shadows. **No pool, memory or streaming value.** All of it changes the picture, so none is a knob under the quality rule |
| `…visualsettings` + ".xbs" + ".dat" (same function, loaded only after the first one succeeds) | not in common, data, script, textures or shaders.rpf (name 0x86b576cddfb062e9 absent) | — | the "platform tunings" its header names. The larger packs are not searched yet |

## 2. Budgets the game enforces at run time
| budget | value on Series X | source | read |
|---|---|---|---|
| Loader limit / streaming pool, word 0x149c3e060 | **6,236 MiB** (0x185c00000); smaller console 3,977 | **console kind** (`FUN_142479690`, its only writer, X-30) | written once at boot. The pool is made from it (`FUN_141e6c110(4 × limit, limit)`, X-289). Read live at 7 sites: the loader refuses when limit < total + 0x1498d26d8 (X-143, X-245) |
| 9 boot pools (0x1471bf9b0) | MiB: 1,172 / 0 / 2,199 / 0 / 563 / 596 / 1,147 / **7,218** / 417 | **console kind**: .rdata row at 0x146186258 + 0x50 × kind (`FUN_141e1ced0`, X-170) | before main, once |
| GPU address space | 24 GB (16 on the smaller console) | **console kind** (`FUN_141e1cf60`; W1 in load-waits.md) | boot, once |
| Title memory headroom | moves up to 16 MiB when free < 16 MiB | **our answer**: XMemGetWorkingSetStatistics(0x2000000a), two snapshots, then XMemTransferMemory (`FUN_142215fd0`, X-422) | live, at that call |
| Crash-dump headroom | 100 MiB test | **our answer**: XMemGetWorkingSetStatistics(0x20000001) (`FUN_142474500`, X-423) | only on device removal |
| DirectStorage staging | 32 MiB (0x2000000) | the game's constant (SetStagingBufferSize, 2 sites) | once per factory |
| DirectStorage queue depth | n + 0x3f per batch queue | the game's batch size n (`FUN_1428c9460`, X-707) | at queue creation |
| Texture / geometry budgets | — | not found as separate words. Streaming draws on the one pool above; the other limits are likely in gameconfig (part 1) | — |

## 3. What could be served changed without changing what a Series X player sees
| knob | how | effect | picture | verdict |
|---|---|---|---|---|
| Loader limit 0x149c3e060 **upward** (for example toward the PC card's budget) | written before `FUN_1419f4df0` sizes the pool (X-323); must never go below the running total (X-308) | fewer refused loads, so assets stay resident longer and less is re-streamed | same LODs and textures; only residency changes | **allowed** (no cut). Cost: the pool reserves 4 × limit of address space |
| Boot pool e7 (7,218 MiB) upward | patch the .rdata row before `FUN_141e1ced0` | more room in that pool | same | **allowed**; which pool e7 is still needs naming |
| DirectStorage requests in flight / queue depth | ours: our queue may run more requests at once than n + 0x3f; workers sized from the machine | faster loads | same | **allowed** (already ours) |
| Staging 32 MiB | ours: we decide what staging means on the PC | — | same | **no effect needed**; our reads do not use the console's staging |
| Memory statistics answers | answer the real headroom, so the 16 MiB transfer is never needed | avoids a trap on 0 | same | **keep truthful** |
| visualsettings values, LOD distances, the smaller console's rows | — | — | **changes the picture** | **banned** |
| gameconfig pool counts | after the PSO decode: raise entity, streaming and request pools only | fewer "pool full" drops | same if only capacities change | **pending decode** |
