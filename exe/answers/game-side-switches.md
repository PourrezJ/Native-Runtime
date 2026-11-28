# Game-side switches: places where the game itself picks a path (lane X, X-668)

Taken from the exe and the ledger. "PC-closest" is the setting nearest an ordinary PC arrangement that keeps the Series X picture.

## Memory
| switch | what selects it | what changes | PC-closest |
|---|---|---|---|
| **Console profile** (X-21..X-30, X-107, X-170) | Registry `HKLM\...\OEM\ConsoleMode`, read at boot (`FUN_1455deb88`) and cached. kind 7 = Series X (0x64), kind 6 = the smaller console (0x60). Tested at 71 sites. | Budgets (6,236 vs 3,977 MiB), the 9 boot pool sizes, shared pools' default, the upscaler choice, the audio stream limit (30 vs 24, X-512). | **kind 7, Series X.** The only allowed profile; nothing PC-like sits behind kind 6. |
| **Shared pools** (`FUN_142240da0`, `FUN_141e1ced0`) | Command-line words found anywhere in `GetCommandLineA` (`FUN_1422107b0`): `+enableSharedPools`, `+disableSharedPools`. | On by default only on kind 6. On Series X only `+enableSharedPools` turns it on (`FUN_142216bf0` → `FUN_1422163d0`). `+disableSharedPools` also moves 0xdc00000 between two boot pool sizes, but only on kind 6. What the shared pools are: not traced. | **Leave off** (the Series X default). |
| **Pool windows equal** (X-617, X-622, X-428) | `[0x149e1dac0] == [0x149e1dad0]`, the CPU and GPU window bases. Tested in only two functions. | `FUN_1409799e0`: equal bases mean no separate readback buffer, so list slot 62 (GPU→CPU copy) is never reached. `FUN_1450f75c0`: chunk lists are cache-flushed (clwb) only when equal. | **Not a full unified-memory mode.** The mapper still maps pages per window (types 1 and 2 map one window only, X-140), so equal bases make the windows clash (gate3a, X-660). The arrangement the game expects throughout is **two windows**; equal bases only make two functions take their shortcut. |
| `+randomDebugMemoryFilling` (`FUN_14220fca0`) | Command line. | Nothing: the result is discarded. | n/a |

## Files and streaming
| switch | what selects it | what changes | PC-closest |
|---|---|---|---|
| **Device per path** (X-629, X-630) | The path prefix in the device selector `FUN_140968490`: `g:` → DirectStorage device (`fiDeviceDirectStorage`); `t:`, `R:`, `globalroot` → local Win32 device. A PC path → mount-table lookup. | The local device reads raw with ReadFile (slot 12) and inflates nothing. The DirectStorage device records pool pages and queues reads with a decode flag (slots 68 and 70). | **The local device for loose files.** Packs still go through the game's own reader. |
| **Mount definitions** (X-630) | Data: `setup2.xml` per content pack. Class 0x4CDE119B has bool +0x92 (0 = local device, the constructor default); type 0x04C59842 always mounts on DirectStorage. | Which device a mount uses. | Data-driven, so change only through the pack files. Type 0x04C59842 has no local option. |
| **Packaged process** (X-247; log) | Our answer to XPackageIsPackagedProcess: "no". | Content comes from the folder, not a package. | **"no"** (current). |
| `-forcepack`, `-skipToIIS` | Command line (`FUN_1445c9d90`; argv[1] in `FUN_142216220`). | Not traced. By the names: force pack files over loose files; skip to the first interactive screen. | Not needed. |

## Graphics
| switch | what selects it | what changes | PC-closest |
|---|---|---|---|
| **Upscaler kind** (X-632, X-641) | `FUN_1407e93f0`: kind 6 (TAA2U) unless profile kind 6 and support bit 0x40, which gives kind 7 (FSR). | On Series X: always TAA2U at 2/3 render scale (slot 9). | **TAA2U** (current). It is the engine's own shaders, with no vendor library. FSR is reachable only on kind 6. |
| **Pipeline cache** (X-657, X-664) | `[0x1475ddb90]` hit or miss for the pipeline or program key. | Hit: the stored record pipeline (slots 57, 55, 67). Miss: built from containers (slots 86 and 62), with no extra state for compute. | **Miss, i.e. an empty cache**, which gives the container path. This is what we do. |
| **HDR** (X-247) | Our XDisplayTryEnableHdrMode answer (sys: disabled). | The game's output path (SDR or HDR) and the upscaler's HDR flag (X-632). | Either works. SDR is simplest; HDR matches the console when the display has it. |
| **Shading-rate image / VRS** (X-522, X-650) | Not a game switch. The game always issues them; the console driver drains the GPU and rewrites the depth target's HTILE. | n/a | Handled on our side. No game-side alternate path found. |

## Textures
- **No game-side alternate layout found.** Texture descriptors take their layout from asset header byte +8. XG is used for 0xff, and mode 0x10a for header +0xc & 0x10 (X-390..X-396).
- The game always asks for the console layout (4KB_S swizzles). There is no linear-only path.
- **PC-closest:** convert on our side, as now.

## System
| switch | what selects it | what changes | PC-closest |
|---|---|---|---|
| Network connectivity (log) | Our answer: set up, no connectivity. | Offline paths. | Offline (current). |
| User and gamertag (X-640, X-666) | Our XUser answers. | One offline user; the name is stored, and a failure is tolerated. | One local user, "Player". |
| Audio mixer (X-631) | `[0x14aa31c54]`, set to 1 unconditionally by `FUN_1425a4c00`. | Always the engine's "Fake Audio Mixer", with hardware output in family 0x1465f4730. | No switch. |
| psm-appnotify (X-181) | Resolves on PC as well. | Lifecycle notices. | The PC's own functions. |

## Not found
- No game switch for ray tracing, mesh shaders vs legacy geometry (chosen per program), or DirectStorage on/off as a whole.
- The command line holds only the four words above: `+enableSharedPools`, `+disableSharedPools`, `+randomDebugMemoryFilling`, `-forcepack`. `-skipToIIS` is read from argv[1]. The scanner `FUN_1422107b0` has 4 call sites.
