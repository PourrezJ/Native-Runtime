# Depth-texture UAVs: format and plane (lane H; ledger X-702)

## The re-creation path lane H saw
- exe+0x3239287 is in `FUN_143239250`. It brackets `FUN_142473850` between two calls on [0x1475de450] (+0xb0 / +0xb8).
- `FUN_142473850` walks three per-type lists of views (0x1475eae98, 0x1475eaea0, 0x1475eaea8; 0x48-byte heads).
- For each view it re-makes the view from the description kept with it:
  - the description sits at entry +0x18 ..+0x34;
  - the texture is [view+8].
- The UAV list (0x1475eaea8) goes through `FUN_141647460` (view, texture, desc). Its return address is 0x142473be9.
- So the four views keep the description their first creator gave them. The re-creation changes nothing in it.

## The rule `FUN_141647460` applies (verified, decompile)
The description bytes:
- **+0x1a:** format. 0 means "the texture's own format" (texture +0x3f).
- **+0x18:** plane wanted. 1 = depth, 2 = stencil.

| texture / asked format | plane byte | view format (DXGI number) | PlaneSlice |
|---|---|---|---|
| 0x14 D32_FLOAT_S8X24 | 1 (depth) | 0x29 R32_FLOAT | 0 |
| 0x14 D32_FLOAT_S8X24 | 2 (stencil) | 0x3e R8_UINT | 1 |
| 0x76 console D16S8 | 1 (depth) | 0x38 R16_UNORM | 0 |
| 0x76 console D16S8 | 2 (stencil) | 0x3e R8_UINT | 1 |
| 0x28 D32_FLOAT | 1 | 0x29 R32_FLOAT | 0 |
| 0x37 D16_UNORM | 1 | 0x38 R16_UNORM | 0 |

- PlaneSlice is written as (plane byte == 2), for both Texture2D (view kind 4) and Texture2DArray (kind 5).
- The view's FirstArraySlice / MipSlice come from desc +4 (and +0xc for arrays).

## Which plane the depth UAVs ask for
- **The game's default UAV maker, `FUN_1416471a0`** (116 call sites), builds desc {2, 0xf, 0xfff, …}. It sets plane byte +0x18 = 1 exactly when the texture format is 0x14, 0x28, 0x37 or 0x76 (mask 0x80010000100000, or 0x76). Format byte +0x1a stays 0.
- So a default UAV of a depth texture is always the **depth plane, PlaneSlice 0**:
  - R32_FLOAT on the D32S8 texture;
  - **R16_UNORM on the D16S8 one**.
- **No stencil-plane request found.** No caller of the general maker `FUN_141647200` / `FUN_141647220` (55 functions decompiled, work/cc/huav) builds plane byte 2.
- **Not proven:** which of the 55 creators made these exact four. If any of the four came with an explicit format byte, the table above still gives its view.
- **So:** on the D16S8 texture the game's view is **R16_UNORM**, a 16-bit unorm typed view. It is not R16_UINT and not R32.

## How the shaders write them: the static limit
- The view formats settle part of it. A typed R16_UNORM view cannot take an atomic: the hardware's image atomics need a 32-bit format.
- On the R32_FLOAT view, an InterlockedMin/Max would have to be the console's bit-pattern atomic (image_atomic_umin/umax). Those run in about 530 programs (shader-census.md), on views not yet tied to these textures.
- Which programs bind these four views needs the dispatch that binds them. Gate5f made none before the door, so no run so far ties a program to them.
- Two ways to settle it:
  1. a run with the listener logging, for each draw/dispatch, the program and its UAV views on these four (any scene past the door);
  2. the programs' own resource lists. Lane D's census has each program's UAV declarations; the store records give the root layout. A program whose UAV slot declares a float/unorm return type does typed stores. One that declares uint and uses image_atomic_* does the bit trick.
