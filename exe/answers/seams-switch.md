# Can the engine pick a device that already works on PC? (lane X, for the orchestrator and lane E)

Facts: LEDGER X-618, X-619, X-629, X-630, X-631. Decompiles are in `exe\work\a\` and `exe\work\seams\`.

Verdicts: **switchable today**, **switchable with a patch**, or **answer-only**.

## 1. Files: switchable with a patch for loose files and mounts; packs streamed into pool pages stay with DirectStorage until one caller is read

**Validation of the orchestrator's reading (REBUILD-EVIDENCE.md):**

| point | verdict |
|---|---|
| 1. Selector FUN_140968490 | confirmed as written; its only thunk is FUN_140968480 |
| 2. Mount lookup FUN_1428c8ec0 | not re-read here |
| 3. FUN_142932600 (0 → local, else DirectStorage) and its one caller FUN_141d4c980 | confirmed |
| 4. FUN_142236e00 | listed among the getter callers; its body was not re-read here |
| 5. Tables | confirmed, with a correction: the local device's slots 68, 70 and 74 are FUN_140004810 (`xor eax,eax; ret`), and the mount class 0x1462fcaa0 has the same 66-74 as the local device. On the DirectStorage device, slots 71-73 are FUN_1451d2460, FUN_1400e88f0 (the pool mapper's job callback, X-617) and FUN_1400e8960 |
| 6. FUN_142a8b060 | confirmed: slots 66 and 67 on the getter's device |

**What selects the device:**
- **Path prefix** (FUN_140968490):
  - "g:" → DirectStorage.
  - "t:", "R:", "globalroot" → local.
  - "tcpip:" → TCP device; the three hashed prefixes → memory, count and growbuffer.
  - Anything else → the mount table.
- **Mount definitions**, parsed from each content pack's `setup2.xml` under `extra:/` (FUN_142757ec0 → FUN_142759710). Three definition types:
  - **0x9C58A181** (class 0x4CDE119B, 0x98 bytes, descriptor 0x146948fa0): the device is chosen by the bool at **+0x92** (field hash 0x8DFE4F33; name unknown, no joaat match). 0 means local, and that is the constructor's default (FUN_1429288f0 writes 0). The other fields are +0x70 string 0xDC79CE51 (the mount name, passed to FUN_141fb2210), +0x80 string 0x5B183DDC (the device path), +0x90 bool 0xB5B0B370 (passed to FUN_1428cb210), and +0x91 bool 0xAA3DCA34 (if 1, FUN_142932660 registers the mount).
  - **0x04C59842:** always the DirectStorage device (FUN_141d4c7e0).
  - **0x177CE477:** a pack object of 0x230 bytes (FUN_1429324d0, FUN_142932510(path), opened by FUN_142932560).
  - Two more types, 0x04A8A809 and 0xC87B3FFD, take their base device from a path through the selector.
- **Where the value is:** the +0x92 values sit in the packs' `setup2.xml` files. These are inside the encrypted archives (`pack\*`, `common.rpf`), so the exe can't show them; lane E's reader can.

**Can pack reads go through the local device?**
- **Not as the game streams them now.**
  - On DirectStorage, slot 68 (FUN_1428c9680) queues a read straight into a streaming-pool page with a decode flag, and slot 70 (FUN_1428c97c0) does it over a page list.
  - The local device returns 0 for both.
- **Raw reads only:** the local batch path (slots 66/67/69/72/73, worker FUN_1428c70a0) reads raw bytes with slot 12 (handle, offset, destination, size) and **inflates nothing**. On the console, DirectStorage does the decoding.
- **Still open:** what a caller does when slot 68 or 70 returns 0. No code that fetches a device itself calls them, so the callers come in through mount objects and can't be found statically. A run can catch it: break on the local device's FUN_140004810 entries in table 0x1462fdae0, or log the callers of slot 68/70 on the DirectStorage device.

**Smallest change:**
- **Loose files and the mounts behind 0x9C58A181:** force local at the one decision point. Make FUN_141d4c980 pass 0 to FUN_142932600: patch `mov cl,[rdi+92h]` at 0x141d4c9ef (6 bytes) to `xor ecx,ecx` plus padding. Then the "g:" prefix in FUN_140968490 is the only other path to DirectStorage; patch it to the local device as well.
- **Packs read into pool pages:** answer-only until the slot 68/70 caller is read. If it falls back to slot 66/67 when it gets 0, the switch also needs a processor-side inflate, because the local path decodes nothing. So lane E's answering layer is **not yet optional**.

## 2. Audio: answer-only for the hardware output; the mixer itself is the engine's own software

- **The mixer:** the "Fake Audio Mixer" (table 0x1465f48b0, a 0x3dd90-byte object) is **the** mixer. It is kept at [0x14a924088], which about 150 functions use, and FUN_141e73fb0 creates it whenever [0x14aa31c54] == 1. FUN_1425a4c00 sets that flag to 1 unconditionally, so it is always this mixer: a software mixer, not a null device.
- **The output:** the console hardware output tables, 0x1465f4730 and its sibling 0x1465f4660, call the audio libraries in slots 1, 2 and 17. 0x1465f4fc0 calls them in slots 4 and 5.
- **What selects the output object:** not traced here. The construction sites FUN_144ee9810, FUN_144f20630 and FUN_145e136d0 are listed in X-619; FUN_144f20630 is teardown.
- **Verdict:** answer the output slots, or replace the output object (one class, under 30 slots) with a PC endpoint. The engine has no PC output to choose.

## 3. Input: probably switchable today; the GameInput version is the risk

- **What the exe uses:** GameInput.dll ordinal #1 only (GameInputCreate), called by FUN_1459258a0 through the thunk FUN_145f3fed0. Everything else goes through the returned object's COM slots, so nothing else is console-only.
- **The condition:** the PC GameInput runtime must expose the same interface version the console build was compiled against (GDK April 2026 Update 5, X-611). A matching PC `GameInput.dll`, or a shim returning a same-layout object, should work unchanged.
- **Not done:** the COM slots the game calls were not enumerated.

## 4. Graphics: no driver table to switch

- **The one table:** seams-platform.tsv's single graphics table is **0x146300b50, the FSR class** (FSRCreateMasks). Slots 2, 3, 8, 12 and 13 are the five FidelityFX call sites: FUN_1428ef1d0, FUN_1428ef470, FUN_1428ef560, FUN_1428ef700 and FUN_1428f0610.
- **No back-end table:** no table's slots call the driver otherwise. This confirms X-607: the back end is direct-call into the D3D12 device and list objects.
- **Verdict:** answer-only for the driver.
- **The upscaler:** its class is a seam, but it calls the FidelityFX imports, which are PC-available, so it is switchable through its own imports. See upscaler.md, which comes next.
