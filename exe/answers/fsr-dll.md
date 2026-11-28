**Stopped by the owner, 2026-11-28.**

# The FidelityFX upscaler DLL and device slot 76 (gate6s crash; ledger X-719)

**Status:** the owner dropped Series S work on 2026-11-28 (ONE-RUN-GATE R14). This note holds what was found before the drop. Item 3 was not finished.

Scripts: `work/fsr.py` (imports, exports, function bounds) and `work/fsrcalls.py` (vtable calls grouped by receiver).
Disassembly: `work/fsr-text.txt`, `work/fsr-2e30.txt`. Calls by receiver: `work/fsr-calls.tsv`.

## 1. Device slot 76 = CreateCommittedResourceX
- **Arguments:** device, heap properties, heap flags, an Xbox resource desc, initial state, optional clear value, riid, and the out pointer.
- **The desc** is the Direct3D 12 resource desc (0x34 bytes) plus one u32 at +0x34: the DCC options.
- **What it returns:** an HRESULT, and it fills the out pointer with the resource.
- **Our gfx answers 0 and writes nothing.**

## 2. The DLL at +0x33ea
- **Function:** +0x2e30..+0x3b40 is the backend's create-resource function. It is reached directly from +0xd207, or through a callback the app can supply. The device is `[backend + 8]`, held in r14.
- **How it creates the resource, in order:**
  1. If the desc's byte +4 is set, device slot 29 (CreatePlacedResource) on a heap the app supplies.
  2. Otherwise, if the DLL-global callback at +0xbeb50 is set, that callback.
  3. Otherwise, device **slot 76** (+0x33cc).
- **The slot-76 call's inputs:**
  - heap properties at rbp+0x20;
  - the desc at rbp+0x50, with DccOptions = 3;
  - clear value null;
  - riid at DLL +0x48310;
  - out pointer = rsp+0x50.
- **The result is not acted on.** +0x1c60 only formats a log message when the HRESULT is negative, then returns.
- **The fault:** the DLL then loads `[rsp+0x50]` and calls through its vtable (+0x33ea). Our answer left that slot unwritten, so the load faults.
- **The DLL then calls the resource as follows:**
  - slot 6, SetName (+0x33f9);
  - slot 10, GetDesc, console form with the out struct in rdx (+0x3432, +0x352f). It tests the format word (GetDesc +0x20): format − 1 < 0x5c;
  - for views: descriptor heap slot 9 (GetCPUDescriptorHandleForHeapStart);
  - device slot 15 (GetDescriptorHandleIncrementSize);
  - device slot 18 (CreateShaderResourceView) or slot 19 (CreateUnorderedAccessView), with the new resource.
- **So the only answer that does not fault:** S_OK, with a real resource written to the out pointer. That resource must carry the console resource table, because slots 6 and 10 are called. A failing HRESULT does not save it, since the DLL never checks.

## 3. Console slots the DLL uses (unfinished)
- **Imports:**
  - d3d12_xs: `D3D12CreateRootSignatureDeserializer`;
  - xmem: `XMemAlloc`, `XMemFree`, `XMemGetWorkingSetStatistics`;
  - the rest are CRT, MSVCP and core Windows.
  - Exports: `ffxCreateContext`, `ffxDestroyContext`, `ffxConfigure`, `ffxQuery`, `ffxDispatch`.
- **Typed so far:**
  - device 15, 18, 19, 29, 76;
  - resource 6, 10;
  - descriptor heap 9.
- **Not typed yet:** the other vtable displacements used, as slot numbers: 2–19, 24–29, 32, 33, 35, 38, 41, 53–55, 59, 61, 62, 67, 85, 141, 254 (137 call sites). Their receivers are not yet resolved to device, list or queue.

## 4. Does the game need FSR? Only on Series S
- **The selector** is `FUN_1407e93f0`. Upscaler kind 6 is the default, the game's own upscaler (`FUN_1407e9490`).
- **Kind 7 = FSR** is chosen only when both hold:
  - the console type (`FUN_1455deb88`) is 6, i.e. Lockhart (Series S);
  - capability bit 0x40 of `[0x147b9846c]` is set.
- **Where the bit comes from:** `FUN_1456dcf00` asks each upscaler object's slot 1 to OR its bits in (`FUN_140876110`). The FSR object is at vtable 0x146300b50, slot 1 = 0x145ebe2d0, built once by `FUN_1456d9bc0`.
- **On Series X the FSR context is never created.**
- **The game ignores ffxCreateContext's result** (`FUN_1428ef1d0`, site 0x1428ef2cc).
- **To keep a Series S run off FSR,** answer type 6 differently, or clear bit 0x40. Clearing the bit means FSR's slot 1 reports nothing, so the selector returns 6.
