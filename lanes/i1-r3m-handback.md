# Lane I1, round 3m: run 41's boot trap at a 2560x1440 output (the presented surfaces' block)

## STATE AT RESTART (2026-11-29)

- **Worktree** `native-lanes\c-gfx`: clean, nothing uncommitted, no build running. Checked out: `lane3/i1-r3m`.
- **Branches:**
  - `lane3/i1-r3m` at `9069c28`: r3m, **finished and gated** (gfx ×5 `ok. 88 passed`, host `ok. 34` and `ok. 12`);
    on orch `2d28f68`.
  - `lane3/i1-output` at `d819b0a`: r3l plus the r3k update. Applied by you (r3l) or handed back (r3k update:
    `c8ec53c`, `d819b0a`; check that orch has `d819b0a`, the tag seal).
  - `lane3/i1-truth` at `a5a717a`: r3k. Applied; superseded.
- **Half done:** nothing.
- **Next step:** await your r3m apply and run 42's lines (section "What run 42 should show").
- **Open, outside any brief** (not touched, not claimed): who first writes 3840x2160 into the option block (X-727);
  the second surface set in X-730.


Branch `lane3/i1-r3m` from orch `2d28f68`, commit `9069c28`. No game runs, no pushes.

## What traps, and why 2560x1440 does and 3840x2160 does not [verified by decompile on 8089]

`FUN_14247ad10` (callers `FUN_142478440`, the device's set-up, and `FUN_14248d810`) makes the game's presented
surfaces.
1. **Opening a scope:** it opens a scope with an allocation hook (`FUN_145c8f990(heap, FUN_1456a2a60, &scope)`)
   whose block size is set at its start: `scope+8 = 0x4000000` (64 MiB), or `0x5200000` on Series S
   (`test al; mov eax,0x5200000; mov ecx,0x4000000; cmovnz rcx,rax; mov [rdi+8],rcx`).
2. **The hook** `FUN_1456a2a60` is a bump allocator for allocations of kind `(flags & 0xc000) == 0x8000`.
   - On the first one it reserves one block of the scope's size from the heap below. The block's base is kept in
     `0x1475e6ff0`, and the scope's word 0 becomes the cursor.
   - Each allocation is then carved at the cursor, its size rounded up to 64 KiB.
   - It traps (int3) if a carve passes the block's end.
3. **The surfaces:** `0x14a94390c` of them (the settings' +0x154 = option byte +0x20c | 2: 2 here), at the output
   size and format (`FUN_145eb24f0`: `0x1475e6fe0/4/8` from `0x14a9438cc/d0/dc`), made by `FUN_140cc2780`. Each asks
   slot 25 for its size and allocates that.
   - A second set (`FUN_145eb2590`, only when `0x14a9438f4` is set) uses another size, `0x14a9438ec`, from the
     settings' +0x134/+0x138. That size is not the output's. Run 41 did not make it.
4. **The check that trapped:** at the end, `(scope+8 − cursor) + base`, the block's unused bytes, must be under
   2 MiB, or int3 at `+0x247af2d`.
   - The block is **planned for two 3840x2160 surfaces** and checked to be used up.

Run 41's numbers, from our slot 25 answers (the log):

| output | one surface (slot 25) | two, carved | block | unused | check |
|---|---|---|---|---|---|
| 3840x2160 | 33,423,360 | 66,846,720 | 67,108,864 | 262,144 | passes |
| 2560x1440 | 15,728,640 | 31,457,280 | 67,108,864 | **35,651,584 = 0x2200000** (run 41's rax) | **traps** |

- **Not slot 25's answer:** the console's 2560x1440 surface is about the same size [inferred: 2560·1440·4 = 14.7 MB],
  and the check would trap there too.
- **Not the order of our option site:** the option was fitted before this set-up, which is why the surfaces were
  2560x1440.
- **The game's own block constant is the cause.** On Series X the game makes this block for 4K surfaces only. So a
  2560x1440 display option is not a path the shipped game takes on Series X; it would trap there too. That adds to
  X-727's "(ii)".

## The fix (by class, every size): the block sized for the surfaces at the output, the game's slack kept

**Site `gfx_output_block`**, an inline call at the choice and store:
- It makes the same choice (Series S's size when ZF is clear, Series X's otherwise).
- On Series X it then sizes the block as **the game's block less what the planned surfaces take beyond the output's**:
  `block − count × (A(3840x2160) − A(output))`.
- A(w, h) is slot 25's own answer for a 2D surface of the output's format (render target, unordered access, as run
  40's and 41's slot-25 lines show for these surfaces), rounded to 64 KiB as the hook rounds it.
- So the unused bytes are the game's own 4K remainder at every size: 262,144 on the 3080, below the 2 MiB check.
  Every carve fits.
- At 3840x2160 the block is the game's own. Series S's block is left as it is (that profile is not run).
- The reservation itself shrinks with the output: 30.25 MiB at 1440 instead of 64 MiB.

**Slot 25's computation is now one function** (`allocation_answer`), so the site's answer is the game's answer. The
slot keeps its counter and its first-16 log lines.

**Without `output_buffers` or `output_format`:** the block stays the game's, and the log says why.

**For the sites folder (yours to verify and add):**

```
gfx.patches.txt:
gfx_output_block 0x247ad59 8 8b139ddd9f0363ed inline-call gfx_output_block rdi rcx rax flags  # X-730: FUN_14247ad10's cmovnz rcx,rax; mov [rdi+8],rcx (rcx dead after: the next instruction sets it)

gfx.sites.txt:
output_buffers 0x14a94390c # X-730: the presented surfaces' count (a word; the settings' +0x154 at start)
output_format 0x14a9438dc # X-730: their format (a byte; the settings' +0x124)
```

The bytes are `480f45c848894f08`, from Ghidra's disassembly on 8089 (please check them against the file as you did
for r3l).

**Proposed ledger row:**

| id | claim | evidence | status |
|---|---|---|---|
| X-730 | The presented surfaces (`FUN_14247ad10`, from the device's set-up `FUN_142478440` and `FUN_14248d810`) are carved by a scoped bump allocator (`FUN_1456a2a60`) from one block: 64 MiB on Series X, 0x5200000 on Series S, planned for two 3840x2160 surfaces. Each carve is rounded to 64 KiB and must fit, and the block must be used within 2 MiB, else int3 at +0x247af2d. Count `0x14a94390c`, size and format `0x1475e6fe0/4/8` (from `0x14a9438cc/d0/dc`). A 2560x1440 output traps there on the shipped code. | decompile, 8089; run 41 (rax 0x2200000 = 64 MiB − 2 × 15,728,640) | verified |

## Tests [verified, WARP]

- **`the_presented_surfaces_block_holds_the_output_at_each_size_of_the_games_table`**, through the device's slot
  25 and the site's export, at every row of the game's table (3840x2160, 2560x1440, 1920x1080, 1664x936,
  1280x720). At each size:
  - the site sets the block (ZF set: Series X's);
  - each of two surfaces is carved as slot 25 answers it, rounded to 64 KiB, and each must fit;
  - the unused bytes are under 2 MiB, and equal at every size (the game's own 4K remainder);
  - 4K keeps the game's own block;
  - Series S's choice is unchanged.
- Without the addresses, the block is the game's.
- **Mutation:** a site that stores the game's block unchanged fails at 2560x1440 with "37617664 bytes of the block
  unused: the game's check traps" (WARP's sizes; the 3080's left 35,651,584).

**Gate lines** (at `9069c28`, `--profile diag --offline -j 2`, idle priority, CARD-RUN absent):
- gfx ×5: `test result: ok. 88 passed; 0 failed; 12 ignored` in all five;
- host: `test result: ok. 34 passed` and `test result: ok. 12 passed`.

## What run 42 should show (`VICTORY_OUTPUT=1440`, with the site and the two addresses added)

- `gfx: output: the presented surfaces' block 67108864 bytes sized 31719424 for 2560x1440` (on the 3080: 64 MiB −
  2 × (33,423,360 − 15,728,640)).
- No `host: site gfx_output_block … does not match`.
- No int3 at `+0x247af2d`.
- Then r3l's rows: `gfx: first present: … surface 2560x1440`, swap chain 2560x1440, render targets 2560x1440, the
  stills 2560x1440, and "card held by the game's resources" against run 40's 4,351 MB.
- Unset `VICTORY_OUTPUT`: no block line (4K is the game's own) and today's numbers.

## Not done here

- The second set of surfaces (`FUN_145eb2590`, when `0x14a9438f4` is set) runs inside the same scope at a size that
  is not the output's.
  - At 4K the game's own 64 MiB block leaves 256 KiB, so if that set were on and carved here, the shipped game would
    trap at 4K too. So it is off on Series X, or not carved from this block [inferred].
  - Whether it is ever on (HDR or a second plane) is **not read**.

## Commit

`9069c28` (on orch `2d28f68`): `output.rs` (`gfx_output_block`, `block_for`, `surface_bytes`), slot 25 as
`allocation_answer` (lib.rs), the test (tests.rs).
