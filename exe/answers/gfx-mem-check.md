# Per-row check of the graphics and memory calls: the game's sites against our answers (lane X, X-682)

**What was checked.** `work/gfxcheck.py` writes `work/gfxcheck.tsv`, one row per method: 111 methods in all, over every game call site that ANSWERS.tsv tracks:
- device;
- command list;
- the queues and command signatures the game keeps in globals;
- the xmem, d3d12_xs and xg_xs imports.

Each row compares:
- **the game's side** (ANSWERS.tsv): how many sites call it, what the game tests on return, and what happens when the test fails;
- **ours now**: the function in gfx's slot tables (`gfx/src/lib.rs` `build`) or the export, read from today's sources (its parameter count, return type, whether it can return a failure code, and whether it can stop);
- **the kit's declaration**: `d3d12_xs.h`, the function-table entry at that slot (slot names from `work/kit/kit-slots.tsv`).

## Result
- **All 111 are written.**
  - ANSWERS' old note that list 62 "stops" is out of date: it is `list_copy_memory` now.
  - The command signature's slot 2 is the shared Release.
- **Parameter counts match the kit on every row.** The three methods that return a struct (device 25, 26, 108) take the hidden result pointer after `this`, which is the x64 rule.
- **Return types match on every row.** Slot 26's barrier actions are a UINT64 in the kit, and ours returns a u64.
- **At the sites where the game traps on failure, none of ours returns a failure of its own.** That covers device 8, 9, 73, 74, 79 and 80, and the xmem imports whose failure traps.
  - The queue, allocator and list makers return an error only when the PC device itself fails to make the object. That is the true answer, and the game would trap on a console whose device failed too.
- **Two rows can stop, by design, at sites that are fatal anyway:**
  - device 74, RegisterPagePoolX: a second page-pool registration stops;
  - XMemVirtualAlloc: a class outside mem's table stops, with the caller named (accepted earlier).
- **List 101 is the kit's `DriverHintX(list, feature, value) → UINT64`.**
  - Ours is named `list_clear_bracket`. The kit's command-list hints include don't-sync-on-clear and don't-sync-on-copy, which fits the clear brackets the game sends.
  - Ours returns 0, and the two sites only pass the value on.
  - Device 49 `SetDriverHintX` is the device-wide form; ours logs it and returns 0.
- **Slot 26 (ResourceBarrier) returns the barrier actions the title is left to perform.** Ours returns 0 (none). Four game wrappers return the value to their callers. 0 is right on the PC, because the PC barrier already did the work.

## Slots outside ANSWERS (objects not held in globals)
Our tables were compared with the kit's own function tables for those objects:

| Object | Kit slots | Ours |
|---|---|---|
| Fence | 8 GetCompletedValue, 9 SetEventOnCompletion, 10 Signal, 11 GetCreationFlags, 12 GetGpuAddressX | 8, 9, 10, 12 |
| Resource | 8 Map, 9 Unmap, 10 GetDesc, 11 GetGPUVirtualAddress, 12–13 Write/ReadSubresource, 14 GetHeapProperties, 15 GetPlacementDescX | 8–11 |
| Descriptor heap | 8 GetDesc, 9 CPU start, 10 GPU start, 11 GetSamplerBorderColorTableX | 9, 10 |
| Allocator | 8 Reset, 9 SetAllocatorCallbackX | both |

- **Every slot ours writes is at the kit's index.** Fence 12 (`fence_value_cell`) is the kit's GetGpuAddressX.
- Fence 11, resource 14 and descriptor-heap 8 are named stops in ours. The old layer answers them, but none was called in the old run.

**Not covered by this pass:**
- the values our functions return or write (descriptions, sizes, flags), which were checked row by row earlier (ANSWERS.tsv and the X-ids it cites);
- calls whose sites ANSWERS does not track. The run's census covers those.
