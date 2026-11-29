# Lane W, round 3b: hand-back (the read lock, the write-lock fillers, the debug layer, readable())

## ANSWER TO OPTION 2 (read from the exe after your reply): case (b), the brief's case
The source is a **render target**, and the mode-1 lock is of **the render target itself**. There is no staging copy. **[V by decompiles, 8089]**

**The source's flags:**
- `FUN_141ec4860` makes it: `FUN_14501f4a0(desc, 0x3d, 0x100, 0x100, ..)` then `FUN_140cc24a0(0, 0, old, desc, .., 0, 2, 1, 0x100)`.
- `FUN_140cc24a0` passes engine flags `(desc[0xd] & 0x10) << 3 | 0x100 | 0x28` = **0x128**, and its argument 7 (= 2) on as the memory kind.
- The engine's flags become Direct3D's in `FUN_144ecc940`: `D3D12 flags = engine >> 5 & 7`. So 0x20 → ALLOW_RENDER_TARGET, 0x40 → ALLOW_DEPTH_STENCIL, 0x80 → ALLOW_UNORDERED_ACCESS. 0x128 gives **ALLOW_RENDER_TARGET**.
- Also `FUN_140164db0` keeps a clear value only when `flags & 0x60`; that holds here, which agrees.

**Object +0x10** (`FUN_140320090`):
- It holds `(kind & 3) << 3 | (param & 3) | (0x13 & 0x3f) << 7`, keeping bits 0x8040. 0x13 << 7 = 0x980 is the texture kind, as X-704 reads it.
- The kind here is 2 (`FUN_140cc24a0`'s argument 7), so `+0x10 & 0x18 = 0x10`.
- `FUN_145bca600(pair, source)` makes the staging (`FUN_141dc93f0`) only when `+0x10 & 0x18 == 0`. So pair[1] stays null.
- `FUN_1413a0840` then takes the "no staging" branch and **locks the source with mode 1**.
- Its `FUN_1452dd400` copy does not run (it needs pair[1] non-null), so that copy is not the reader either.

**The other caller, `FUN_143a07f30`:**
- Its +0x3c8 / +0x3d0 / +0x3e0 are the same {source, staging, .., flag at +0x18} structure as the ring's b8 / c0 / .. / d0 (`FUN_145bca600` and `FUN_145bca290` handle both). **[V for the layout; I that the source there is made the same way: its maker, a `FUN_145bca600` caller (`FUN_145780c90`, `FUN_145bca590`, `FUN_145cd5220`), was not read]**
- **Who re-arms +0x3e0:** `FUN_143a08b00`, its only caller being `FUN_143a07f30`.
  - It first records rendering into the source on the context's list (state words at +0x12520 and beyond).
  - Then it sets `+0x3e0 = 1` (0x143a08f29), copies to the staging if there is one, and clears it (0x143a09035).
  - `FUN_143a07f30` calls it when +0x3b9 is set, right before its own copy-and-lock. So this lock follows a render recorded in the same frame and not yet submitted. **[V]**
- **Who re-arms the ring's flag:** only the initialiser `FUN_143550490` writes `DAT_1495890d0` and `DAT_1495890f0` by name (`xscan --grep 1495890d0h`: one store each). An indexed write cannot be ruled out statically. It does not matter here: with no staging, the flag only gates the copy. **[V for the direct stores]**

**What the game expects of the bytes:**
- The lock comes in the same frame as a render recorded and not submitted, with no fence on the path, so the game reads what the card finished earlier.
- The console's Map waits on nothing (`D3d12Resource_Map`).
- So the bytes promised are those of rendering the card has completed, bounded by the game's own frame pacing (X-705: the frame end waits on the older of two frame tokens). **[I: the pacing is the only order there is]**

**Why no run has shown it:** across 31 logs no mode-1 card-written map was logged. These two readers have not run in the scenes reached, which stop at the door. **[V for the logs; I for the reason]**

## The form I would build, with lane S's `layouts::submitted`
The read lock of a card-written texture is copied on **a direct queue of stream's own**:
1. **On our queue, Wait for the last submission that touched the texture** (its queue's fence and value), not for the whole direct queue.
   - gfx does not record this per texture yet. `layouts::fixup` has `done = (fence, value)` per list in submission order, which is the place to keep it.
   - A pub fn is needed, e.g. `gfx::texture_last_use(res) -> Option<(ID3D12Fence, u64, layout)>`: the fence and value, and the layout `layouts::submitted` gives after it.
2. **Barriers:** from that layout to COPY_SOURCE, the copy, and back to the same layout.
   - Our queue is of the direct type, so every direct-queue layout can be named (lane S: `legal`).
   - The layout is the one at that point in submission order, which is what the debug layer checks (lane S's measured rule).
3. **Signal our fence; the processor waits for it with no time limit.**
   - The wait is bounded by design by the writer's own submission and our copy, not by work submitted after.
   - Until the copy is done, the game's next lists that use the texture must wait for our fence: `gfx::wait_before_next_submits(fence, value)`, as stream's copies do. A texture in use on two queues needs the second use ordered after the first.
4. **The over-wait left:** if the writer's own submission never finishes (lanes1's 9251), the read waits with it, where the console would read half-written memory. A legal Direct3D read of a texture cannot overlap its writer, so this is the least the PC allows. **[I]**
- **Citations:** the Direct3D sentences for this form (layouts across queues, a fence ordering between queues) are not yet fetched; I fetch them when I build it. **[not done]**
- **What I need from you:** the gfx pub fn in step 1, or your leave to add it in gfx, which is not my lane.

## Run 6's error 921: can stream release a resource a recorded present list names?
**No, as far as stream's own releases go.** **[I, reasons below]**

**What stream releases:**
- `drop_texture` → `let_go`, which goes through `gfx::release_after_recorded` and the card's `dropped` list until the copy queue passes. That is only streamed textures stream made.
- The read-back and write-back kits replace only their own readback and upload buffers. A read-back waits for its copy first, and a write kit is reused only past its fence.
- None of these is a game surface. A present names the game's surface (a render target) and the swap chain's back buffer.

**One gap in gfx, by reading:**
- `present.rs` `show` runs the present copy list with a bare `q.ExecuteCommandLists` on the game's queue, and signals only the presenter's own fence (`pr.fence`).
- `release_later` holds objects for open lists and for queues whose gfx fence (`p.signalled`) has not passed. A present list is neither, so anything released after it is submitted is not held for it.
- So if the surface (or any object it names) is released by the game after a present and before the copy runs, the release is not held back. That matches "a resource deleted before the list ran". The fix is in gfx: hold releases for the presenter's fence too, or signal the queue's own fence after the present copy. **[I: not tested]**

## Merge
`orch` 21510a6 is merged at `8a0dd65`. gfx 50 passed ×3, stream 71 passed, app builds. **[V]**

`orch` is now at 470110a (lane S round 3b: "gfx's and stream's own texture moves through the layout model"). It is not merged here, and it may touch `readback.rs`'s barriers. I merge it when you say, or you apply over it.

## THE EARLIER QUESTION (answered with option 2; kept for the record)
**No run has had a read lock (mode 1) of a card-written texture, and the brief's form is not built.**
- The two mode-1 callers can lock a card texture directly. Whether that texture is card-written (its flags) is not read.
- The Direct3D half has an obstacle I cannot get past from stream (below).

What the exe and the logs show:
- **The logs.**
  - 31 run logs in `logs
ative` hold 42 lines of "the processor maps the texture at ...". gfx logs every map of a texture with a target, depth or unordered flag, up to 16 a run.
  - With a record printed, all 39 are the light grid's mode-2 lock (X-722); the other 3 lines predate the record and have the grid's callers.
  - lanes1: 5,955 texture maps in all, 2 of them card-written.
  - The runs only cover scenes up to the door. **[V]**
- **The two mode-1 callers (X-723) read a staging copy, or the source itself.**
  - `FUN_1413a0840` works on the ring `DAT_1495890b8` (stride 0x20); `FUN_143a07f30` on object fields +0x3c8 (source) and +0x3d0 (staging).
  - When the "needs copy" flag is set (`DAT_1495890d0` / +0x3e0), each first calls `FUN_144dbce00(.., 0x118)` on the source. It then records a card copy, source → staging, with `FUN_1452dd400`, which only jumps to `FUN_1404f4210`, the engine's copy (list slots 0x78, 0x2b0, 0x2a8). Then it clears the flag.
  - Then it locks with mode 1 and reads at once, in the same frame, with no fence: the staging when there is one, **else the source itself**. **[V]**
  - **Who makes them** (`FUN_141ec4860`, the ring's maker):
    - The source is a 256x256 format-0x3d texture from `FUN_140cc24a0(.., 2, 1, 0x100)`.
    - `FUN_145bca600(ring, source)` makes the staging (`FUN_141dc93f0`) only when the source's flags +0x10 & 0x18 are 0. Otherwise the staging is null, and the mode-1 lock is of the source.
    - Whether the source has a target or unordered flag is not read. If it does, this is the brief's case. **[V for the branch; open for the flags]**
  - **Who re-arms the flag:**
    - The static initialiser `FUN_143550490` sets `_DAT_1495890d0 = 1` and `_DAT_1495890f0 = 1`.
    - `xscan --refs` finds no other direct writer, but it did not list `FUN_1413a0840`'s own indexed clear either, so an indexed or pointer write cannot be ruled out.
    - +0x3e0's setter was not searched.
    - So how often it is copied again is open. **[open]**
- **Two possible faults, depending on the source's flags:**
  - **(a) Source without card flags, with a staging copy:** the staging is a copy destination with no target or unordered flag, so gfx's `textures::map` answers its lock from game memory. The card's copy lands only in gfx's real texture, so the game reads bytes the copy never wrote. **[I: from gfx's `Flags & 7` test]**
  - **(b) Source with card flags, staging null:** the mode-1 read-back path is reached, the brief's case.
- **The Direct3D half (not written with citations; the obstacle):**
  - A copy on a queue of our own needs the texture's layout at the card's completed point, and no work in flight on the game's queue that touches it.
  - gfx's `texture_layout` is the layout last *recorded* on any list, not the one at the completed point (lane S's finding). So stream cannot name the right barrier's LayoutBefore.
  - It needs gfx's layout-at-submission model (lane S's task 3), or the read on the game's direct queue as now. **[V that the obstacle is real; the citations are not fetched]**
- **Not traced:** `FUN_14051aab0` (mode 1, reads one qword; its only caller is a thunk); `FUN_144dbce00`'s four callees, checked for a wait; the seven callers that pass the mode in. **[open]**

**The question.** Which next step do you want?
1. **Gfx marks copy destinations.** A pub fn in gfx marks a texture as written by a copy (from CopyResource and CopyTextureRegion), and stream reads those back at a read lock. This answers case (a). It needs the hook.
2. **I read the source's flags first.** `FUN_140cc24a0`'s argument 2 and the flags at +0x10, from the exe. That settles whether (a) or (b) happens, before anything is built.
3. **Leave mode 1 as it is.** The 10 s limit stays in `read_into`, reached only by a read lock of a target, depth or unordered texture; none in any run so far.

---

## Branch, commits, tests
Branch `lane3/w-locks` in `native-lanes\e-stream`, from `orch` cbc3478:
- `5baf1ca`: the debug layer in stream's tests (task 3);
- `d74434e`: readable() moved out of the wire lock (task 4);
- `ddaf5a1`: a merge of `orch` 79a0973 (clean);
- `54a596a`: the unreadable case stubbed, and dropped only at an unmap (as before); the tests count info-queue messages lost at its limit.

Nothing is pushed. No game or card run was made. Cargo ran at idle priority, with `--target-dir target-e2`.

**Tests, after the merge:**
- gfx: `test result: ok. 49 passed; 0 failed; 7 ignored` (×3). **[V]**
- stream: `test result: ok. 71 passed; 0 failed; 2 ignored`. Also on one thread (`--test-threads=1`): 71 passed, at 54a596a. **[V]**
- `cargo build --profile diag -p app --offline`: finished, exit code 0. **[V]**

Each statement is marked **[V]** (verified) or **[I]** (inferred).

## Task 2: the write-lock callers not traced
Does each filler write every byte it locks? And can what it locks be a card-written texture at all (gfx sends only those through the read-back)?

| Caller | What it locks | Writes every byte? | Can it be card-written? |
|---|---|---|---|
| `FUN_1404f4210`, both write locks (the engine's copy) | A fresh upload resource made for that copy (`FUN_140ad0ad0` buffer, or `thunk_FUN_14034beb0` texture with layout 0x100), freed after | Yes: memcpy of the whole size, or of every row | No: a fresh upload source. Its `local_9c = 1` is dead, overwritten with 2 before the lock |
| `FUN_14329a300` | One of a double-buffered pair at `DAT_148527c08` | No: only count × 0x24 bytes (count = byte +0x39b8) | No: structured **buffers**, made by `FUN_1456ff580` → `FUN_1456ff660(hash, count, 0x24, 0x23)` → `FUN_1456ff700` → `FUN_140ad0ad0`. Buffers never reach `textures::map` |
| `FUN_14329a8b0` | The same kind of pair at `DAT_148527c10` | No: count × 8 bytes | No: buffers (`FUN_1456ff660(.., 8, 0x200)`), as above |
| `FUN_1433a6160` | Textures at `DAT_148759e80` / `DAT_148759e88`, re-made with initial data when their size changes | Yes: every row, `uVar7` rows × (`DAT_148759e38` rounded to 16) bytes per row; the row padding is left alone | Not known: their flags are in `thunk_FUN_14034beb0`'s arguments (3, 2, .., 8, 1), not read. Never seen in a run's card-written map lines |
| `FUN_1413363b0` (X-484's glyph atlas) | The 2048x2048 A8 atlas | No: written glyph by glyph | No: X-484 and lane C's runs put it on gfx's game-memory path (the "no Bink plane" class, 33 in lanes1) |

**Verdict.** No traced write lock that can reach the card-written path writes less than it locks. So **none has to read back first**.
- **[V]** for `FUN_1404f4210`, `FUN_14329a300` and `FUN_14329a8b0`.
- **[I]** for `FUN_1433a6160`'s flags.
- **[V by X-484]** for `FUN_1413363b0`.

**Still untraced:** the seven callers that take the mode from their own caller (`FUN_1407063a0`, `FUN_140b96f50`, `FUN_143a01190`, `FUN_1443a4ba0`, `FUN_145121550`, `FUN_14524dab0`, `FUN_1453e6370`). The class is not closed for them.

**The tell in a run:** gfx's "the processor maps the texture at ..." lines with callers. In all 31 logs so far they show only the grid's chain. **[V]**

## Task 3: the debug layer in stream's WARP tests
- **gfx's tests already run with it.** `[profile.diag]` sets `debug-assertions = true`, so `gfx::debug_first` enables the layer. **[V]**
- **No gfx hook was needed.** The new `crates\stream\src\testdev.rs` (test only):
  - `warp()` turns the layer on once, before the process makes any device (`VICTORY_DEBUG_LAYER=0` leaves it off).
  - `errors(dev)` reads the info queue's errors and corruptions, then clears it. It also reports any message lost at the queue's limit (`GetNumMessagesDiscardedByMessageCountLimit`), which read 0.
  - `layer_on(dev)` says whether the layer is answering.
  - All six device makers in stream's tests now use `warp()`. **[V]**
- **What is checked:**
  - Every `D3dCard` asserts at its drop that the layer reported no error (in tests only; not while a test is already failing).
  - The read-back tests check after each texture.
  - `read_back_gives_the_console_bytes` asserts the layer is on. **[V]**
- **The checks can fire.** Before the fixes the layer reported three classes, seven tests failed, and the messages were read. **[V]**
  1. **921**, "stream copy queue ... final-released while still in use by the GPU", and **552**, "a command allocator ... reset before previous executions ... have completed", at a card's drop.
     - Fixed in `D3dCard`'s Drop (product code, not only tests): it flushes, signals one more value after every queued call, and waits for that value with no time limit. The wait covers only this card's own copies.
     - In a run the live card is never dropped. **[V]**
  2. **552** from `read_back_gives_the_console_bytes`: its upload list's allocator was released while in flight. Fixed in the test: it is kept until the read-back has waited past it. **[V]**
  3. **538**, "CopyBufferRegion ... COPY_DEST ... invalid for use as a source buffer", from the tests' window read helpers.
     - They recorded a copy *from* a window part into the open batch, where that part was already a copy's destination. A buffer stays in that state to the list's end.
     - Fixed: the helpers flush first, so the read gets its own list.
     - Product copies only read from upload buffers (GENERIC_READ), so they are not affected. **[V]**
- **One thing to know:** D3D12 gives every test in the process the same WARP device, so the layer's messages are shared. The check is therefore "the whole suite says nothing", not "each test says nothing". **[V by the cross-test attribution seen]**
- **One flaky test fixed:** `pool::tests::bytes_go_once_at_the_later_of_arrival_and_description` read the process-wide `STALE_SENDS` as an absolute number and failed on one thread. It now checks the change. **[V]**

## Task 4: readable() under the wire lock (the `:665` site)
**What it cost:** in lanes2, "checking the game's bytes are readable" took 616 to 721 ms a second (seconds 300 to 330), nearly all of "beginning unmap conversions (under the wire lock)". Each unmap checked the same bytes twice, in `mapped_frame` and again in `begin_wrote`. **[V by the log and the code]**

**Why moving it is safe:** the game's memory is not guarded by the wire lock (the game can free or protect it at any moment), so a check under the lock gave no more safety than one outside it. **[V by reasoning over the code]**

**The fix:**
- `mapped_frame`, `begin_wrote` and `begin_planes` no longer ask under the lock.
- `wire::fill_and_finish` asks just before it reads the bytes, outside the lock.
- If the bytes are not readable, the job is dropped (its staging goes back through `orphans`) and counted (`stream: processor-written textures whose bytes were not all readable when converted`). The card is told through `not_readable(at)`, under the lock at the finish, only for an unmap's jobs, so that mapped texture is converted no more there. At a first map or a Bink decode it is kept, as before. A `host::stub!` is kept. `begin_wrote` now gives a reserved texture's tiles, and counts the write, before the check (an unreadable one keeps those tiles until the texture goes). **[V]**

**Test `card::tests::an_unreadable_mapped_texture_is_found_where_its_bytes_are_read`:**
- A mapped texture's memory is made unreadable (VirtualProtect NOACCESS). Its unmap still begins a conversion, so nothing was asked under the lock.
- The check where the bytes are read finds it, and the texture is dropped.
- On `orch`'s code `mapped_frame` returns no job, so the test fails there. **[V by reading; the old code was not run against it]**

**Not moved:** `texture_written` (`card.rs` about :1655) and `convert_source` (about :1865) still check, *and read the bytes*, under the lock. Moving them means moving their conversions out as well. **[V that it is not done]**

## lib.rs changes, by function
- `crates\stream\src\lib.rs`: `#[cfg(test)] mod testdev;`. **[V]**
- gfx: not touched. **[V]**

## Proposed ledger rows (ids yours)
- **W3b-1:** the mode-1 staging readers (task 1 above).
  - `FUN_1413a0840` (ring `DAT_1495890b8`, stride 0x20, index `DAT_14958910c`) and `FUN_143a07f30` (+0x3c8 source, +0x3d0 staging).
  - When the flag (`DAT_1495890d0` / +0x3e0) is 1: `FUN_144dbce00(.., 0x118)` on the source, then a card copy via `FUN_1452dd400` → `FUN_1404f4210`, then the flag is cleared. Then a mode-1 lock of the staging, read at once.
  - `DAT_1495890d0` and `DAT_1495890f0` are written to 1 only by `FUN_143550490`.
  - Verified by 8089 decompiles and `xscan --refs`.
- **W3b-2:** `FUN_1404f4210` is the engine's copy.
  - Card paths: list slot 0x78 (CopyBufferRegion), 0x2b0 (CopyResource), 0x2a8 (CopyTextureRegion).
  - From processor memory (`*param_3 == 1`), small copies go through the graphics heap's chunk ring. Large ones go through a fresh upload resource, locked with mode 2 and filled whole.
- **W3b-3:** `DAT_148527c08` and `DAT_148527c10` are double-buffered structured buffers (`FUN_1456ff660`: stride 0x24 × count `DAT_148527be0`, and stride 8 × count `DAT_148527be8`), made by `FUN_140ad0ad0`.

## For the next run (what to read)
- `stream: processor-written textures whose bytes were not all readable when converted`: expected 0.
- `stream: microseconds checking the game's bytes are readable`: the same work as before, now outside the wire lock, so `wire lock held` falls by that much.
- Any "the processor maps the texture at ..." line whose callers are not the grid's (`+0x5121894 <- +0xa05d34 <- +0xa0591a`): a lock this hand-back has not traced.
