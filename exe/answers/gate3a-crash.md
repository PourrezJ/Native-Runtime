# gate3a crash: int3 at game+0x23d8f03 (lane X, X-660)

## Summary
The trap is the **Archive streaming module's "place" assert**. A streamed RPF9 archive's table of contents (TOC) finished loading, and the game tried to open it from memory. The open returned null, which the game treats as impossible, so it hit `int3`.

## The trap
**Where:** `FUN_1423d8e70`, slot 3 (+0x18) of vtable `0x1461cf360`. That is the module class built by `FUN_145b55850`, which names itself **"Archive"**. Its single instance is `[0x148fdce30]`.

**What it does:**
```
entry = [module+0x70] + (id & 0x3fffff) * [module+0x88]     // the slot's 0x30-byte record
h     = entry+8                                              // the RPF9 file handle for this archive
h->vtbl[1](h, &out, 2 /*from memory*/, ctx->map->VirtualBase, 0, 1, 1)
if (out == 0) int3                                           // +0x23d8f03
swap out into entry+0x20; release the old one
```

**The assert:** the archive object made from the loaded bytes must exist.

## Who called it, and with what
- **Call site:** `0x142593e8e` in `FUN_142593560`, the streaming request state machine on the streaming thread (`FUN_142592c50`).
- **State:** 0xc, the last state of a request, "place the loaded resource". It is not case 0.
  - It copies the request's resource map: 0x70 bytes at request+8.
  - `FUN_145441bc0` packs `{map*, slot index, ""}`, then calls `module->vtbl[3]`.
- **Resource map layout** (request+8, RAGE datResourceMap style):

  | offset | content |
  |---|---|
  | +0 | virtual and physical chunk counts |
  | +8 | **VirtualBase** |
  | +0x10 | chunks of {src, dest, size}, 0x18 bytes each |

  - The game sets chunk 0's src to 0x50000000 (virtual) or 0x60000000 (physical) in `FUN_144efc720`.
  - Chunk 0's size, for an archive, is the slot's TOC size (entry+0x18).
- **So the 4th argument is `VirtualBase`:** the CPU buffer the archive's TOC was read into.
- **How the buffer gets there:**
  - **Allocated** in the streaming thread's batch step: `FUN_142593450` → `FUN_145181e90` → `FUN_1402b7ec0`, the streaming allocator queue at `[0x147bc7f80]`. The memory kind comes from module slot 24, which for Archive is `0x14503f490` and returns 0, i.e. ordinary virtual memory.
  - **Filled** by the file job in states 5–6 (`FUN_1425944f0`/`FUN_1428cfe60` open, `FUN_141615ed0` read).
  - **Optionally decompressed** in states 7–9 (`FUN_142a8ca50`).
- **Answer to "streaming, a texture or buffer upload, the pool?":** **streaming**. It is the placement of a streamed archive's TOC, which sits in CPU (virtual) memory. No graphics resource is on this path.

## What sits behind *(entry+8), and what slot 1 makes
- **entry+8:** an **RPF9 file handle**.
  - 0x60 bytes, vtable `0x1462fd890`, built by `FUN_140fc2240`.
  - Created by `FUN_140fc21c0`, which requires the magic 0x52504639 'RPF9'.
  - Stored into entry+8 by the Archive mount `FUN_141dee6c0`. It is the only writer I found, and its call to slot 1 has the same 7-argument shape.
- **Slot 1:** `FUN_140fc2490`. It allocates a 0x80-byte **archive object** (vtable `0x1462fd480`) and constructs it with `FUN_140fc2540`. If that object's validity slot (+0x3a0, `FUN_140fc2530`, which tests `[obj+0x30] != 0`) is false, it destroys the object and **returns null**.

## What makes it return null
In `FUN_140fc2540`, the call is `FUN_141fb2600(.., mode 2, data = VirtualBase, device = handle+0x10, offset = handle+0x18, ..)`.

1. **data non-null (this call):**
   - Only the first dword is tested: it must be **0x52504639** (bytes `39 46 50 52`, "9FPR" in memory).
   - If it is anything else, the call returns 0 and the object stays invalid.
   - **This is the memory answer:** the bytes at VirtualBase are not the TOC the file job read.
2. **Magic passes, but `FUN_1408ec200` → `FUN_1408ec210` fails.**
   - `FUN_140a348a0` reads header byte +0x2e. When that byte marks the TOC as encrypted or signed, `FUN_140a348a0` decrypts or verifies it, then `FUN_1406bd050`/`FUN_1408ec360` run their own checks.
   - Not traced to the end. It fails on wrong or partial TOC bytes, so this is still a memory or file answer.
3. **data null:** the TOC would be re-read through the handle's device slot 0x60 (16 bytes, then the rest), and a short read fails. That cannot happen in this call, because VirtualBase is the argument and it was non-null.

**Not candidates:**
- graphics resources: there are none on this path;
- a failed 0x80-byte allocation: it would fault on `[rax+0x3a0]` before the int3 could be reached.

**Of our four answers:**
- **memory or streaming pool:** yes;
- **file:** yes, if the read delivered wrong or short bytes, or a wrong offset or size;
- **graphics resource:** no.

## The log line before it: inferred, not proven
The log line was `mem: shared pool window: tile 278528 shows page 0x62590, the Cpu view maps 0x62bf0`.

- In the one-window mode (`native/crates/mem/src/streaming.rs:214-220`), a Cpu-view map over a tile that the GPU view holds remaps the window. The view that mapped first then sees another page.
- If the TOC buffer, or the page the file job wrote into, is in that tile, the magic check fails exactly as above.
- This is **inferred from log order only**: no address in the log ties VirtualBase to tile 278528.

**One check settles it (one run):** at the place call (or a hook on `FUN_141fb2600` with mode 2), log:
- VirtualBase and 0x30 bytes at it;
- the tile that VirtualBase falls in;
- `FUN_141fb2600`'s return;
- `FUN_1408ec200`'s return.

## The crash registers are not arguments
The int3 comes after the call returned. So rcx, rdx, r8 and r9 at the trap (rcx 0x1c01aba2b48, rdx 0x1c02f489f80, r8 0x4000001f80, r9 0x3b0004000001f80) are what the failed constructor's destructor and free left behind. They do not show what was passed.

## Follow-up: the archive key (X-661)

### 1. Where the key comes from: inside the exe; the host is never asked for it
- **Decrypt chain:** `FUN_1408ec210` → `FUN_140a348a0` → `FUN_140a349a0` → `FUN_1406bd160` (decrypts in place, block list by block list) → `FUN_140536a70` → `FUN_140613880` → `FUN_140193f90`/`FUN_140575a70`/`FUN_140575b40`.
- **Header byte +0x2e:** 0 means open (no decrypt). Otherwise `b>>1` picks the descriptor and `(b&1)+1` the layout.
- **Descriptor:** `FUN_140a349a0` returns {u32 key id, u16 algorithm, 16-byte IV}. The IV is an exe constant.

  | descriptor value (`b>>1`) | key id | algorithm word | IV at |
  |---|---|---|---|
  | 1 | 1 | 3 | `0x1462fd460` |
  | 4 | 0x10000001 | 0x10 | `0x1462fd470` |

  The algorithm word goes through the table `0x1462fe860`, giving algorithm 0x10 for both.
- **Key lookup:** `FUN_140575b40` looks up a hash map at `[0x14aad3d68]` by `(id<<32) | flags<<24`, with flags 0x02 for decrypt with algorithms 0x10..0x15.
  - The map is filled once, as a lazy static (`FUN_140575ac0`), from a **24-entry table in the exe's data at `0x1466e5900`**. Each entry is {key, pointer, length}. 22 of them are 4,340-byte white-box tables, plus a 32-byte entry and others.
  - The archive keys are entry 0 (0x0000000102000000) and entry 10 (0x1000000102000000). Both are present and non-zero in the file.
- **Cipher:** algorithm 0x10 = `FUN_1419056f0` (vtable `0x1466fdb10`) over a white-box core (`FUN_140613850` → `FUN_1455dbcf0`, success code 0x24a187b9). This looks like a white-box AES; the name is inferred.
- **Outside calls:** a static call tree of the whole path (`work/a/keyroots.txt`, `keytree.txt`) reaches only:
  - CRT memcpy, memset, malloc and free;
  - critical sections and events used by thread-safe static initialisation;
  - the /GS failure handler.

  There is **no system, package, licence, title-id, XVD or console crypto call**.
- **Other keys:** the two other key-map inserts (`FUN_145df2d20` id 0xfffffff0 from the exe constant `0x1465b5758`; `FUN_141d54b30` id 0xfffffff1 from its caller `FUN_145b1d480`) are other key ids, not the archive ones.

**So the owner's lead does not hold for this build.** It holds for the older games, where keys were supplied from outside. Here the archive key cannot be "not provided" by our host, and a wrong key cannot produce a blank archive.

### 2. Which archives are encrypted
- **All 22 RPF9 files in the game folder have byte +0x2e = 9:** descriptor 4 (key id 0x10000001), layout 2. None are open.
- **gate3a mounted and read them for 170 s** (8,696 stream requests, 549 MB), so this decryption works in our host.
- **The trapped archive** is a nested archive placed from memory (Archive module state 0xc). The log names no file, and there is no count of earlier successful placements, so "first encrypted one" cannot be checked from this log.
- **What to log:** in lane B's run, add the slot id and its name hash, plus a count of Archive place calls before the trap.
- **How the dumped bytes read:** the magic check runs before decryption; the header's first 0x30 bytes are plain.
  - Bytes `39 46 50 52` at +0 and +0x2e = 9 mean the header is right. A null result then comes from the decrypt step (descriptor 4 → entry 10, always present) or the inner block-list step.
  - Anything else at +0 means wrong bytes (wrong page or a wrong read). Zeros mean nothing was written.

### 3. What the old layer supplied
- **Key:** nothing. `wt-int/crates/victory-hle` has no key, decrypt or RPF code (only path mapping in files.rs and DirectStorage queues in dstorage.rs). The game decrypted for itself there as well.
- **The relevant difference is memory.** The old layer's `XMemMapPhysicalPages` (xmem.rs:403–420, 1316) makes every mapping a view of the page's own section slice, at the address the title asks for. So the CPU view and the GPU view of the pool are separate addresses, each showing the page the title mapped there.
- **Ours:** the native one-window mode (`VICTORY_MEM_ONE_POOL_WINDOW`, default on; `native/crates/mem/src/streaming.rs:214-220`) gives the CPU and GPU views one address range. When the views map different pages at one tile, the tile can show only one of them. The log line before the trap is exactly that event.
- **Test:** run gate3a with `VICTORY_MEM_ONE_POOL_WINDOW=0` (two views, as the old layer has). If the trap goes away, the one-window clash is confirmed as the cause.

### 4. What "verify" checks
- **No hash or signature on this path.**
- `FUN_1408ec210` does three things:
  - decrypts the table of contents with the header's descriptor (`FUN_140a348a0`);
  - only when the handle's flag bit 0 is clear, runs `FUN_1428ce530`, which traps on layout >1. So for these placements that flag must be set;
  - finds an entry in the table (`FUN_141fb2300` → `FUN_144e6f740`) and decrypts the regions it names with the per-entry descriptor (`FUN_1406bd050`, `FUN_1408ec360`).
- **What can fail is cipher set-up:** a key id missing from the 24-entry map, or a zero-length region. A wrong-bytes table can name a garbage descriptor id, which fails that lookup.

## Follow-up 2: how the game holds the key (X-662)

**(c) The key is inside the exe, and the game holds it itself.**
- The game loads its key map **once per process**: the lazy static `FUN_140575ac0` fills `[0x14aad3d68]` from the exe table at `0x1466e5900` on first use.
- It keeps that map in a global for the life of the process. Nothing is fetched afterwards, and nothing is derived from outside data.
- **Nothing is to be supplied by the host.** The trap's fault lies elsewhere (X-660: the bytes at VirtualBase).

**(a) How often each use runs.** Every use is a hash probe of that in-memory map under its reader lock: `FUN_140575b40` via `FUN_140193f90`. This happens each time a cipher is set up (`FUN_140613880`). The per-thread cipher context at TLS+0x830 (`FUN_141fb2310`) is re-made only when the algorithm changes.

| when | path | frequency |
|---|---|---|
| Archive open, table of contents (TOC) | `FUN_140fc2540` (open from file, or place from memory) and `FUN_140fa87e0` → `FUN_1408ec200` → `FUN_1408ec210` → `FUN_140a348a0` (TOC) + `FUN_1406bd050`, `FUN_1408ec360` (inner regions) | once per archive open |
| Every streamed read of an encrypted file entry | state 5 `FUN_1428cfe60` → `FUN_141641ef0` (asks the archive, slot 0x3f8, for the entry's encryption record, hash 0x286030a358a789fb) → `FUN_1428cebc0` → `FUN_140536a70` | once per read job; the read then decrypts as it goes |
| Other users | `FUN_140613690` (decrypt) and `FUN_1458dd390` (encrypt), both reached only through function tables (`0x14abfd6b0`, `0x14aecbacc`) | not traced; same in-memory lookup |

**(b) No outside call:** there is no answer shape to give, because nothing is asked of the host.

**(d) Earlier PC builds on this engine.** From public modding-tool knowledge, not verified here:
- GTA V PC and RDR2 PC also carry their archive keys inside the game executable. These are an AES key plus large white-box ("NG") tables, which tools such as CodeWalker and OpenIV read out of the exe.
- The game loads them into its own memory and uses them on every archive and entry read, without asking the system.
- This build does the same: a 24-entry table of white-box tables, keyed by id.
- **Host contract (lane A): none.** Do not intercept or replace this path. Our sys answers (package, licence, and so on) cannot affect it.
