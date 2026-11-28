# B-12: the 30 MiB graphics read-write commit (read by lane B, to be validated by lane X)

The run gate1ap logged the commit as: 30 MiB, type 0x20003000, flags 0x283, protect 0x2004, from 0x14193e225.

## What makes it
The commit is made by FUN_14193de10, the game's resource maker.
- Branch condition: the commit is made only when the resource's kind word (+0xe) has bit 0x40 and bit 4 of +0x45 is set.
- The 0x40 kind carries a depth clear value: a format byte from +0x3f, a 4-byte depth and a 1-byte stencil, read from the table at DAT_14a943ac0. So this is a depth-stencil target.
- Allocation: XMemVirtualAlloc(0, allocation size of this one resource, 0x20003000, 0x283, 0x2004). Each commit holds exactly one resource.
- After the allocation succeeds, the code jumps straight to the device's slot 133 (+0x428), CreatePlacedResourceX at that address. This skips the `thunk_FUN_1416f7100` initial-data copy that the other branch makes.
- The processor address is not kept on the object:
  - +0x18 stays as set from param_2[2], which is 0 on this path.
  - +0x20 receives the resource.
- Corrected by lane X: on this path the free on failure does not run. FUN_1401086b0 runs only when obj+0x10 bit 4 is set, and that is only set on the FUN_142474690 path, so a failed create leaks the commit. Before the create, the address is translated when it lies in the DAT_149e1dac0 window. Lane X validated the rest, and the card-only home stands.

## Users of the address
- At creation: gfx's dev_create_at asks mem::home(va) twice: once for the streamed probe and once for the in-place texture probe.
  - The first ask opened the PC commit as a heap. This is the 1 "opened as a heap" count.
  - The two asks are the 2 "card bound PC memory" binds in gate1ap.
  - gfx then made a card texture and registered it as the address's home. After that, every bind resolves to that texture.

## Decision
The home is a card default-heap resource, made at creation. This is lane B's mem change.
- mem::resource_made answers Card for a resource inside a commit of this class.
- mem::home answers none, without the slow form, before that resource exists. This is counted as "card-only commit looked up before its card resource was made".

The two slow-form rows in section 2 should read 0 on the next run. Prove it from the counter lines: "PC memory opened as a Direct3D 12 heap" and "card bound PC memory (slow form)" should be absent or 0, and the new before-card counter should be at least 1.

## Question for lane X
Does any other path, for example a depth readback, read the commit through the processor? The decompile above shows none.
