# How the game copies depth textures: list slots 85/86 as meeting points (lane H, lane C; ledger X-710; TOP10 item 6)

## The copy routine, and one more site
`FUN_1404f4210` (a command handler; X-463) makes the engine's texture and buffer copies through list slot 85 (CopyTextureRegionX) and slot 86 (CopyResourceX). One more typed site exists, below (`FUN_14248c230`); the sweep also has about 50 untyped calls at the same table offsets on other objects, mostly game classes, not read one by one. For a texture source (object +0x10 & 0x1f80 == 0x980) it picks one of three forms:

1. **Whole-resource copy, slot 86.** Used when:
   - both sides have the same format byte (+0x3f);
   - neither side is a footprint object (see 3);
   - and either the two are whole resources (subresource −1 on one side) or they are different objects.
   - It covers **every subresource, both planes** of a depth+stencil texture.
2. **Per-subresource copies, slot 85, SUBRESOURCE_INDEX.** Used when the formats differ, or a single subresource is asked.
   - `FUN_144da9b70` gives the range: mip nibble, **plane bit (bit 4)**, slice count << 5. The loop runs over plane × slice × mip.
   - **Two planes only for formats 0x14 (D32S8) and 0x76 (D16S8).** D16 (0x37) and D32 (0x28) have one plane.
   - `FUN_14555e9e0` builds each location with index = mip + mips × (slice + array size × plane), the PC rule. **Plane 1 (stencil) is always a separate call.**
3. **Footprint copies, slot 85, PLACED_FOOTPRINT, on the side whose object is a footprint object.**
   - A footprint object has +0x0e == 0x100 or bit 9, and tile class ((+0x10 >> 3) & 3) in 1..2. It is a buffer that holds texture data: staging for uploads or read-backs.
   - The footprint format is chosen per plane:

     | texture format | plane 0 (depth) | plane 1 (stencil) |
     |---|---|---|
     | 0x14 D32S8 | 0x27 R32_TYPELESS | 0x3c R8_TYPELESS |
     | 0x76 D16S8 | **0x35 R16_TYPELESS** | 0x3c R8_TYPELESS |
     | others | the texture's own format | — |

   - The offset and row pitch come from the layout computer (`FUN_145121980`, per mip).

## The in-place depth re-summarize (second site)
- `FUN_14248c230(ctx, depth)` calls **CopyResourceX(direct list, D, D, 0x10)**: the same resource as destination and source, with flag 0x10, which the kit names D3D12XBOX_COPY_FLAG_RESUMMARIZE_HTILE.
- Its caller `FUN_143597cb0` (from `FUN_1425ee930`) is a renderer pass. It draws a full-screen pass (`FUN_144ff4760`), then calls this on the depth texture from `FUN_141d18690`.
- **For the twin:** this is the game saying that the depth texture's contents changed outside the depth pipeline and its compression must be rebuilt. On the PC it is the point where the twin's bytes must go back to the depth plane.
- **For gfx (lane C):** `list_copy_resource_86` passes it on as CopyResource(r, r). Direct3D 12 refuses a copy whose source is its destination. The PC has nothing to re-summarize, so the answer is a no-op, plus the twin sync above. No run's Direct3D messages show it yet, so it has not been reached.

## What this means for the twin (h2)
- **Slot 86 on a twinned depth texture is a meeting point for the depth plane and the stencil plane at once:**
  - as the source, the depth plane must be current from the twin first, if compute wrote the twin since the last sync;
  - as the destination, the twin must be refreshed from it before the next shader read.
  - The stencil plane stays on the real texture (X-702: no UAV ever names plane 2).
- **Slot 85, SUBRESOURCE_INDEX:** plane = index / (mips × array size).
  - Plane 0 is a meeting point.
  - **Plane 1 is not: it touches only the real texture.**
- **Slot 85, footprint:** a depth texture copied to or from a staging buffer. This is the processor's read of depth (lane E's read-back path) or an upload of depth. The depth plane is a meeting point, as above.

## A gap found in passing (gfx, lane C)
- gfx makes the console's D16S8 (0x76/118) a PC **D32_FLOAT_S8X24** (pcrange.rs `118..=120 => 20`, with an R32 twin; lib.rs `size_desc` only sizes it as D24S8).
- The game's footprint for D16S8 plane 0 is **R16_TYPELESS**, two bytes a texel. The PC texture's plane 0 footprint is R32_TYPELESS, four bytes. So a slot-85 footprint copy of a D16S8 depth plane cannot be passed to Direct3D 12 as it is:
  - `copy_unlike` drops it;
  - or, if it passes, the pitch is wrong.
- It needs an R16 ↔ R32 conversion pass on the depth plane (unorm16 ↔ float). The stencil plane (R8) passes as it is.
- Whether the game ever makes such a copy (a D16S8 texture against a footprint object) needs one run's count: `FOOTPRINTS` together with the texture format.
