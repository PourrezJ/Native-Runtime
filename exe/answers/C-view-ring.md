# The game's view-heap ring: chunks, reuse and how far ahead it writes (lane C; ledger X-715)

## Size
- **The view heap has three parts** (X-566, `FUN_145c5ff00`):
  - p0: persistent;
  - p1: configured;
  - **p2: the ring = chunk count [0x14a943914] × chunk size [0x14a943910]**.
- **Where the count and size come from:** both are copied in whole from the game's init block, so no single instruction writes them. Defaults when 0: count 0x20, size 0x40000 (256 KiB).
- **How big the ring is in practice:** our runs saw p2 = 27 MiB = 884,736 slots of 32 bytes. With 256 KiB chunks that is **108 chunks of 8,192 slots**. The two words are worth one live read to confirm.
- **The pool** (`FUN_14247ac20`): base [0x1475df1b8], count [0x1475df1c8], size [0x1475df1cc].
  - 0x58-byte records start at [0x1475df1c0].
  - Each record holds: +0x10 address, +0x18 fence token, +0x20 user count, +0x28 −1, +0x50 frame number, +0x54 bit 0 "submitted".
  - The free list is doubly linked: head [0x1475df1e0], tail 0x1475df1d8. It is guarded by lock 0x1475df198.

## A context's life with a chunk
1. **Take** (`FUN_1400049b0` → `FUN_144e9b480` → `FUN_14005c280`):
   - The pop walks the free list from the oldest. A chunk is usable when its token is −1 (never submitted) or its fence has passed (`FUN_144dad000`). A token of −2 means taken.
   - **It takes the first usable chunk only once it has seen a third list node** (index > 1) that is also not taken. So the game keeps about two chunks' slack and never empties the list.
   - When nothing is usable, it loops **Sleep(1)** under the 10 s watchdog (`FUN_14010a0c0`), flushing pending submissions (`FUN_141a85220`) while bit 25 of the context word is set.
   - The taken chunk gets +0x18 = −2 and +0x20 = 1, and goes on the context's in-use list (ctx +0x121f8).
2. **Trailer:** the last 0x18 bytes of each chunk are a trailer: {0, owner, `FUN_144e9b520`(owner)}. **Usable = size − 0x18.**
3. **Allocate tables** (`FUN_144d9f450` → `FUN_144d9d9a0`):
   - Tables are cut **downward** from the chunk's end (ctx +0x90 cursor, +0x98 bytes left), aligned to the table's alignment.
   - n × [0x1475e7000] bytes (the view increment, 32). Graphics tables come from `FUN_142484aa0`, compute from `FUN_14248ca60`.
   - When the chunk is full, the context takes a new one and releases the old one (`FUN_144da9f80`: user count −1; at 0 the chunk moves to the context's retire list ctx +0x12200).
4. **Submit** (`FUN_1401f6130` → `FUN_141f75eb0`):
   - Retired chunks are appended to the free list's tail with **+0x18 = the submission's fence token** (timeline byte << 56 | value, X-712), +0x28 from the queue's slot table 0x1475df1e8, and +0x50 = frame number 0x14a9437ac.
   - Chunks never submitted keep −1, and are reusable at once.

## How far ahead of the oldest in-flight table the game writes
- **At most the whole ring minus about two chunks:** every chunk whose fence has not passed stays unusable. The game writes into new chunks until only the slack remains, then waits on the oldest fence (Sleep loop, watchdog).
- **In steady state** it holds the chunks of the frames not yet retired by the card: the frame-end token ring keeps 2 frames (X-705), plus the chunk being filled.
- **For a smaller host ring (1,000,000 slots on the 3080):**
  - The game's whole view heap is p0 + p1 + p2, 1,245,184 slots (X-234/X-566), above the 1,000,000 cap. The ring part alone, 884,736, fits.
  - Because chunks are 8,192-slot units reused only after their fence, a host ring can map game chunks to host chunks on take (`FUN_14005c280`'s result) and release them when their fence passes. It only needs room for the chunks in flight, not all 108.
  - The cost of a host ring too small: the game's own Sleep wait, not corruption, provided host chunks are freed only after the same fence.
