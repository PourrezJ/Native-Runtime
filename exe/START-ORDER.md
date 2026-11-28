# START-ORDER: what the exe does from its entry to the device (lane X, 2026-11-27)

From the code, not from a run. Tool: `tools\xscan --tree` (calls in instruction order, descending into direct callees, each function once; imports by name). Full listings: `work\so-entry.txt` (entry), `work\so-all8.txt` (TLS callbacks, both initializer tables, WinMain; depth 8). **Static order:** within a function, calls are listed in address order, and code after a branch is listed whether or not it runs. Where only a run can say which way a branch goes, it says so. Facts used: X-24..X-26, X-74..X-77, X-90..X-96.

## 0. Before the entry: the loader
- TLS callback 0 = 0x1455dd4f4 and callback 1 = 0x1455e2ebc, called with DLL_PROCESS_ATTACH before the entry point (and on every new thread).
  - Each calls a function pointer through the control-flow-guard stub `call [0x14678f658]`. Callback 0 walks the TLS-dynamic initializer table [0x146791968, 0x1467919e0).
  - Callback 1 also calls `free`.
- The exe's imports must therefore be bound before the TLS callbacks run, and so must the TLS index at 0x146e08b2c.

## 1. Entry 0x1456a1ec8 (CRT start-up)
1. FUN_1456a1edc sets up the security cookie: GetSystemTimeAsFileTime, GetCurrentThreadId, GetCurrentProcessId, QueryPerformanceCounter.
2. FUN_1456a1d54 (`__scrt_common_main_seh`) runs a few internal checks (no imports).
3. `_initterm_e(0x1467919e8, 0x146791a08)`: three C initializers, in order.
   - **0x1456a1c70:** _set_app_type, _set_fmode, __p__commode, then _initialize_onexit_table ×2. Its fail-fast path uses IsProcessorFeaturePresent / RtlCaptureContext / RtlLookupFunctionEntry / RtlVirtualUnwind / IsDebuggerPresent / SetUnhandledExceptionFilter / UnhandledExceptionFilter, but only on failure. Then _crt_atexit / _register_onexit_function, _configure_narrow_argv, InitializeSListHead, __setusermatherr, _configthreadlocale, _initialize_narrow_environment.
   - **0x1456a1d28:** internal (no imports at depth 3).
   - **0x1455dd354:** InitializeCriticalSectionAndSpinCount; GetModuleHandleW(L"api-ms-win-core-synch-l1-2-0.dll") and GetModuleHandleW(L"kernel32.dll"); GetProcAddress "SleepConditionVariableCS" and "WakeAllConditionVariable"; CreateEventW.
4. `_initterm(0x14678f680, 0x146791958)`: the C++ initializers, 1,114 slots in table order. Slot 0 is null. **Slot 1 (0x14678f688) is the boot (section 2). Slot 2 (0x145ba6bf0) is the 20 MiB commit (section 3).** Slots 3.. are listed in `work\so-all8.txt`.
5. Then _register_thread_local_exe_atexit_callback, GetStartupInfoW, _get_narrow_winmain_command_line, **WinMain 0x145a91bd0** (section 4).

## 2. The boot: initializer slot 1 = 0x145c1b680 -> FUN_141e0a320 (once; guard byte 0x1471273c0)
**a. FUN_141e1ced0** (via 0x145c356d0 -> 0x145c356e0):
- FUN_140075140 does the **first registry read of the profile** and caches the result (X-25): RegOpenKeyW(HKLM, L"Software\\Microsoft\\Windows NT\\CurrentVersion\\OEM"), RegQueryValueExW(L"ConsoleMode"), RegCloseKey.
- It then copies the 9-entry pool size table for the profile from .rdata (0x146186258 + 0x50 × (not small)) into 0x1471bf9b0.
- Series X row, in MiB: e0 1,172; e1 0; e2 2,199; e3 0; e4 563; e5 596; e6 1,147; e7 7,218; e8 417.
- On the small profile only, the command-line option "+disableSharedPools" adjusts e7 and e5/e6.

**b. FUN_141e1cf60** (tail jump):
1. FUN_1455deb88 again: a **second ConsoleMode read**, not through the cache. The kind must be in {1, 6, 7, 8}, else int3.
2. FUN_140075140 (cached, no import).
3. FUN_144da2350 (internal).
4. **`D3D12ConfigureVirtualMemoryX(&{u32 0, u32 FUN_144da2350(2) + 2 = 4, u64 0, u64 0, u64 0})`**. This matches gate 0's logged words [0, 4, 0, 0]. A negative HRESULT leads to int3.
5. **Directly after it:**
   1. `XMemVirtualAlloc(0, 24 GiB, 0x20402000, 0x21, 0x4)`: the processor half, kept at 0x1471bf970. A null return leads to int3.
   2. `XMemVirtualAlloc(0, 24 GiB, 0x20402000, 0x3, 0x801)`: the GPU half, kept at 0x1471bf978. A null return leads to int3.
   3. A static-init guard (0x1471c1438) sets up a pool directory: no import, plus one atexit registration via _crt_atexit/_register_onexit_function.
   4. The loop over e0..e8, in order:
      - **e0:** `XMemVirtualAlloc(0, 1,172 MiB, 0x20003000, 0x183, 0x22004)`, then FUN_14221a4f0 (internal).
      - **e2:** `XMemVirtualAlloc(0, 2,199 MiB, 0x20003000, 0x283, 0x2404)`, then FUN_145b1a7d0 (internal).
      - **e4:** `XMemVirtualAlloc(0, 563 MiB, 0x20003000, 0x183, 0x22004)`, then FUN_141d14170 -> FUN_141f67770.
      - **e5:** `XMemVirtualAlloc(0, 596 MiB, 0x20003000, 0x183, 0x22004)`, then FUN_141d14170.
      - FUN_141cff250 follows e0, e4 and e5: two calls through a vtable +0xe0 on the new pool objects (game code, not platform).
      - A null return from any of these leads to int3.
   5. In the decompiled loop, every listed size is non-zero, so all four allocations happen. e1, e3 and e6..e8 allocate nothing here.

**c. Back in FUN_141e0a320:**
1. `GetModuleHandleA(NULL)`, then a walk of the exe's own section headers for a section with characteristics 0x40000040 (it reads the mapped image's headers in memory).
2. FUN_141f67680: `GetLogicalProcessorInformation(NULL, &len)`, `GetLastError`, then `GetLogicalProcessorInformation(buf, &len)`; it then reads the cached profile flag.
3. Calls on a game allocator object (vtable +0x30, +0xe0, +0xf8): game code.

## 3. Initializer slot 2 = 0x145ba6bf0
- `XMemVirtualAlloc(0, 20 MiB, 0x20403000, 0x181, 0x4)` (FUN_145ba6c10).

## 4. Console-only imports reached from the remaining initializers (statically, in table order)
- Only XMemMapPhysicalPages (0x142216a1d) and XMemMapPhysicalPagesScatter (0x140b18dde), deep inside conditional paths. No graphics, DirectStorage, input or audio import is reached from an initializer.
- The many Windows imports are in `work\so-all8.txt`.

## 5. WinMain 0x145a91bd0
1. **XGameRuntime initialization**, through the forwarder 0x1455dcf74 -> FUN_1455e2a70 (X-91, X-92):
   1. AcquireSRWLockExclusive.
   2. GetModuleFileNameW + GetFileAttributesW (an `xgameruntime.dll` beside the exe?). On this install the answer is no, so the LoadLibraryExA("advapi32"/"kernel32") + RegGetValueW / GetPackagesByPackageFamily path is skipped (X-93).
   3. `LoadLibraryExW(L"xgameruntime.dll", NULL, 0x800)`.
   4. GetProcAddress ×6: QueryApiImpl, InitializeApiImpl, InitializeApiImplEx, InitializeApiImplEx2, XErrorReport, UninitializeApiImpl.
   5. `InitializeApiImplEx2(0x633600002712, 0x65f400001edd, flags | 2, arg)`.
   6. ReleaseSRWLockExclusive.
2. FUN_145a91c30 -> FUN_141d109e0 -> FUN_1455dd794(1, 1, &queue): the first forwarder calls. It runs FUN_1455ddff0 (QueryApiImpl 073b7dcb, slot 0xe8, Release), then QueryApiImpl 073b7dcb, slot 0x60 = XTaskQueueCreate(ThreadPool, ThreadPool, &queue), then Release (X-207). FUN_142212c90 is only the failure/teardown path (corrected 2026-11-27; the earlier line named it as the first call).
3. Then `RegisterAppStateChangeNotification` and `RegisterAppConstrainedChangeNotification`.
4. __p___argv, __p___argc.
5. FUN_141d109b0 -> FUN_14221edc0: engine initialization.
6. **The window and the device:** D3D12XboxCreateDevice is in FUN_142478440 (X-110). It is reached through FUN_1419f4df0 <- FUN_145804360 <- FUN_1443a4900 <- FUN_1422406f0.
   - FUN_1422406f0 is not called directly: its address is taken at 0x1423ceeda (a registered callback). So where it falls in time after WinMain starts **needs a run**.
   - Settling log line: the first-call log of RegisterClassExA / CreateWindowExA / D3D12XboxCreateDevice with the thread id and a backtrace offset.
7. Inside FUN_142478440, in order:
   1. RegisterClassExA, CreateWindowExA("sgaWindowClass"), ShowWindow.
   2. D3D12XboxCreateDevice(0, params, IID_ID3D12Device11, &0x1475df048).
   3. device +0x188 (0x11f, 1) (conditional).
   4. device +0xd0 ×3 (rcx = return buffer).
   5. device +0x40: direct queue.
   6. device +0x180 ×4: compute queues.
   7. Allocators +0x48, lists +0x248, list +0x420 / +0x418 / +0x48.
   8. device +0x278 (2, 0, 0, 0).
   9. device +0x78 ×5.
   10. FUN_141e86440: the graphics heap: XMemVirtualAlloc placeholder, VirtualFree ×4, XMemVirtualAlloc ×5, XMemAllocatePhysicalPages, XMemMapPhysicalPages ×5.
   11. Descriptor heaps.
   12. The byte at device+0x18 and device +0x88.
   13. The XboxBvhBuilder ctor.
   14. device +0x148 ×5.
   - Details are in answers\C-01.md, B-01.md and F-01.md.

## What this predicts for gate 0
- After D3D12ConfigureVirtualMemoryX the next stops are the two 24 GiB XMemVirtualAlloc calls.
- Then the four pool commits, in this order:
  - 1,172 MiB, (0x20003000, 0x183, 0x22004);
  - 2,199 MiB, (0x20003000, 0x283, 0x2404);
  - 563 MiB, (0x20003000, 0x183, 0x22004);
  - 596 MiB, (0x20003000, 0x183, 0x22004).
- Then GetModuleHandleA(NULL) and GetLogicalProcessorInformation, then the 20 MiB commit.
- No graphics object is touched before WinMain. **Nothing in the exe asks for a device before D3D12XboxCreateDevice.** So if our process dies "inside our own device creation" right after D3D12ConfigureVirtualMemoryX, that device is ours, not one the game asked for.
- The game's own first graphics call is D3D12XboxCreateDevice, after XGameRuntime start-up and window creation.

## 6. Gate 1's path: from gate1j's stop (after the descriptor heaps) onwards (lane X, 2026-11-27 late)
Static order, R1 (`xscan --tree` and `--dis` over FUN_142478440 0x142478f30..0x142479682 and FUN_1419f4df0; files `work\g1-setup.txt`, `work\g1-tree.txt`). Lane C's WARP run c-warp17 is the check: it passed every step up to item 6.2.9 and stops at XGSuggestSwizzleMode.

### 6.1 The rest of FUN_142478440 (after the four descriptor heaps, X-353)
1. FUN_14555e340, then FUN_141f76f20 / FUN_141f76fb0 / FUN_141f77040: the slot allocators over the heaps (game code: FUN_14156c220 takes slot runs).
2. heap [0x1475e7390] vtbl +0x48 (GetCPUDescriptorHandleForHeapStart) → [0x14a943aa0] and [0x14a943aa8]; FUN_14156c220 takes 0x80 visible sampler slots; heap [0x1475e7420] +0x48 → [0x1475e7010] (X-353).
3. **Null descriptors.** Five persistent slots are popped (FUN_14006de60 → FUN_1455ac240) into 0x1475e7540..60. Then:
   - **five null SRVs**: device **slot 18 (+0x90)**(NULL resource, desc {Format 0x2a, dims vary, mapping 0x1688}, dest), each followed by slot 24 (+0xc0) CopyDescriptorsSimple. Their indices are stored at 0x1475de4a0..ac.
   - Five more slots (0x1475e7570..90) and **five null UAVs**: **slot 19 (+0x98)**(NULL, NULL counter, desc, dest) + slot 24.
   - One more slot (0x1475e7598) and **one null CBV**: if device byte +0x18 != 0, **slot 17 (+0x88)**(desc {0, 0}, dest); else it writes the 16 raw bytes {0x10000000000000, 0x2403C00000000} itself (X-254).
   - Six more slot pops follow (0x14247928b..2e5).
4. FUN_145bdb830 (game init), **FUN_14247ac20, the chunk pool** (X-239), FUN_145886610, FUN_14161cef0 ×2, four allocations.
5. **FUN_14247ad10, the frame resources under the 64 MiB hook budget** (C-07, X-339..X-341). It reaches **slot 25 (+0xc8)** GetResourceAllocationInfo, slot 133 through FUN_140cc2780 (not read), and views through FUN_141647220. c-warp17 shows two 3840×2160 format-28 allocations here.
6. **`XboxBvhBuilder::XboxBvhBuilder(ID3D12Device11*, bool)`** (import 0x146793f78). In c-warp17 it is followed by a 3,128-slot non-visible view heap and two slot-70 views (6,144 and 768 bytes): the builder DLL's own.
7. **FUN_14247af60.** Eight FUN_1419f48e0 calls each reach FUN_142481aa0, i.e. **slot 39 (+0x138)** CreateQueryHeap and **slot 27 (+0xd8)** CreateCommittedResource with state 0x400 (X-399). Then the sync and job setup (FUN_145cabc40 → FUN_141662430 ×5, CreateSemaphoreExW), FUN_141d65750, and a block of name registrations.
8. FUN_141f770d0.
9. **Five command signatures, device slot 41 (+0x148)**: `(desc, root signature NULL, IID 0x1461e0678, out)`. A negative HRESULT goes to the failure path 0x1424787a7. Each desc = {ByteStride, 1 argument, argument type, NodeMask 0}:

   | stride | argument type | out |
   |---|---|---|
   | 16 | 0 DRAW | 0x1475e75d8 |
   | 20 | 1 DRAW_INDEXED | 0x1475e75e0 |
   | 12 | **0x69, a console type** | 0x1475e75e8 |
   | 12 | 2 DISPATCH | 0x1475e75f0 |
   | 12 | 0xa DISPATCH_MESH | 0x1475e75f8 |

   The 0x69 type has the same size as a dispatch; its meaning is inferred (lane C answers it as a dispatch).
10. **FUN_145904dc0: the first effect loads.** FUN_141adcc20 → FUN_14247b530 opens `<name>.fxc` (X-271, D-03 §1), then FUN_145904ee0 ×11.
11. FUN_145cabb50 → FUN_145886610, then FUN_145cabbb0, then the epilogue.

### 6.2 Back in FUN_1419f4df0, after FUN_142478440
1. FUN_145eb2480: the arena copies of p3/p4 (X-366).
2. FUN_141d65750 ×11 (game objects).
3. FUN_141818dc0.
4. **FUN_142479690**: the loader limit and pool size (X-30, X-289).
5. FUN_14140f340.
6. FUN_140b5a5d0 ×6.
7. **FUN_145c4ceb0 → FUN_141e6c110, the streaming pool** (C-09):
   - XMemAllocatePhysicalPages(0x380, n);
   - XMemVirtualAlloc(view);
   - XMemMapPhysicalPages;
   - **slot 74 (+0x250)** registers the page pool;
   - **device +0x40** makes the COPY queue [0x1471bfce8].
8. Samplers come through the cache: **slot 61 (+0x1e8)** + slot 24, once per new state (C-08). c-warp17 shows filter 0x15 here, then 0x0 after the pool.
9. **The first texture.** GetResourceAllocationInfo (slot 25, FUN_140343e80) for a 256×128 format-61 texture. Then FUN_140c4b030 / FUN_144ecc940 → **XGSuggestSwizzleMode** (E-03) → XGCreateTextureComputer → computer +0x10 / +0x40 / +0x48 (E-03 §3) → **slot 133** with layout 6 (X-376) → slot 70 views of it (C-06).
   - **c-warp17 stops here.**

### 6.3 From the first texture to the first present
**What is fixed:**
- The frame loop and the loader run as registered callbacks (FUN_1422406f0 is itself one, §5.6). So the static order between "the first texture" and "the first frame" is not one call chain. Its order needs the run, and lane C's next stops are the check.
- **The slots a frame needs are all known, in submission order** (X-122..X-125, X-230, X-321, X-329, X-397/398):
  1. Per context: allocator **Reset**, list **Reset**. List setup is console list slots 0-26 (Direct3D 12 order) and 27+ with the +4 offset.
  2. Most binds are **written into the list's own buffer**, not called (X-230). The real vtable calls happen only when the buffer is full (+0x120/+0x140/+0x160/+0x170).
  3. Calls that are made: **Clear** 51 (DSV) / 52 (RTV), OMSetRenderTargets 50, IASetIndexBuffer 47 / IASetVertexBuffers 48 and **ExecuteIndirect 61** with the five signatures above (lane C's C-01 readings), and cache-control 131/132 (answered with nothing). Draws and dispatches are packets in the buffer.
  4. **Close** (list slot 9).
  5. **Queue execute: +0x118 (slot 35)**; **Signal: +0x80 (slot 16)** on the game's fences (device slot 36 CreateFence at setup, inferred).
  6. **Present.** FUN_140cd7320 or FUN_1424844d0 hands the queue to FUN_1401f6330. That writes a 0x48-byte entry into the 96-entry ring at 0x1475df2b0 (X-329). The present thread takes it and calls **queue +0x100 (slot 32)**, the present (X-124).
- **The copy queue's first use** is the streamer's page mapping: XMemMapPhysicalPagesScatter, then **copy queue +0xf8 (slot 31)** (X-374, X-375). Expect it at the first streamed load, before or around the first frame.
- **Not yet read statically:** the creation slot inside FUN_140cc2780 (C-07) and FUN_14193de10's texture path (the other slot 133 caller, with layoutOn). They are the likeliest next unwritten slots after the first texture.
