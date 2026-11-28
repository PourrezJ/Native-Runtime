# End-of-pipe value writes: where they land and who reads them (lane X, 2026-11-27)

For the orchestrator's item 4. Ledger X-467..X-470.
- R1 = `--refs` of 0x142482ae0, 0x14a943a18..50, 0x14760aee0 and 0x142497fd0; rd.py of vtable 0x1461ece20.
- R2 = Ghidra decompile of FUN_142482ae0, FUN_144f3db60, FUN_140a1c290, FUN_140c9e350, FUN_140ce03d0, FUN_14247af60, FUN_142481aa0, FUN_1419f48e0, FUN_1455acc60 and FUN_140cabe40 (`work\t72-*.c`).

## Where slot 72's 64-bit writes go (X-467)
- **The target is plain game heap memory.** Timestamp query sets are kind-2 query objects, made by FUN_1419f48e0(2, n) in FUN_14247af60.
  - There are four sets, at [0x14a943a18..30]. Four kind-1 sets sit at [0x14a943a38..50].
  - For kind 2, FUN_142481aa0 sets **query+0x50 = query+0x58 = FUN_144f97130(n × 8)**, the game allocator (not a device resource), and query+0x60 = 0 (no resource), type +0x68 = 2.
  - Slot 72 writes the stamp to `query+0x58 + index × 8` (X-439).
  - So on the console the GPU writes a timestamp straight into CPU-heap memory. No ResolveQueryData is used for kind 2.
- **Bookkeeping:** each write also records the index on a list at [ctx+0x121f0]+0x60 (FUN_141f77e50 → FUN_144f3db60, a 0x14-byte node {u32 index, next}).
  - Each write sets a "written" byte at set+0x48[index] and set+0x38.
- **The sets rotate:** [0x14a943a0c] is the set being written, [0x14a943a10] is the set being read (an older frame). It starts at −7, so the first frames are skipped.

## Who reads them (X-468)
- **One reader method: query vtable +0x10 = FUN_1455acc60(set, index, out, size).**
  - It returns false when set+0x48[index] == 0. Otherwise it copies `size` bytes from set+0x50 + index × stride, returns true, and does not wait.
- **Two consumers:**
  1. **FUN_140c9e350, the GPU frame time:**
     - it reads the start and end stamps of the read set;
     - `gpuMs = [0x14a943a08] × (end − start)`, but only if both are non-zero, else 0;
     - stored at [0x14760aee0]+0x38 / +0x3c.
     - **The only reader of those two floats is FUN_140cabe40, the debug FPS overlay** (it prints "%5.1f" GPU fps; 0 → "0.0").
  2. **FUN_140a1c290, the profiler marks 7/8:**
     - it stores the stamps into the per-frame record at 0x1475de4b0 + 0x90 × (frame & 15), at +0x60 / +0x68;
     - those fields are only zeroed per frame (FUN_141df4dc0);
     - no other reader was found.
- **Static result: no gameplay, pacing or dynamic-resolution code reads a slot-72 value.** Inferred, since the record fields could be read through a computed pointer I did not see.

## What a 0 (not written) does (X-469)
- **The GPU time computes as 0, the overlay shows 0.0, and nothing else changes.**
- **One caveat:** the buffer comes from the game allocator, which does not zero it (FUN_144f97130 → FUN_140003a10). If slot 72 never writes, the reads return whatever was in that memory. Garbage differences give a wrong overlay number, which is harmless.
- **Slot 71's u32 breadcrumbs have no exe reader (X-438/X-440).**

## Who waits on end-of-pipe values (X-470)
- **Only slot 74, the GPU wait** (X-441):
  - the frame gate [0x1475e75d0] ≥ counter [0x146891a00] (C-16);
  - FUN_140035d60's obj+0x50 ≥ [0x14a9437ac] (the frame number that FUN_140a1c290 stores at mark 7).
- **The CPU waits only on fences, through the fence-value cell** (fence slot 12, C-19).
- **For gfx:** slot 72 can stay "not written" without breaking anything but the overlay.
  - For a correct overlay, write the stamp with a query heap + ResolveQueryData into a readback buffer, then copy it to the CPU address after the frame's fence.
  - Zeroing the target at issue is the cheap fix for the garbage case.
