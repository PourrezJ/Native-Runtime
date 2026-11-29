# Lane W, round 3c: hand-back (the read lock built; round 3b's tasks rebased; the window test; sub-chain views)

Branch `lane3/w-reads` in `native-lanes\e-stream`, from `orch` 7c0bd22:
- `ac47003`, `4884e22`, `25c6b3f`: round 3b's tasks 2 to 4 (the debug layer in stream's tests, readable() off the wire lock), carried over clean;
- `579a62d`: the read lock;
- `041b9d6`: the window test's fault;
- `554564c`: sub-chain views;
- `202626d`: a merge of `orch` 2c248e5. One conflict: the module list in gfx's lib.rs (`mod watch` beside mine), both kept.
- `b340296`: a WARP test of the shifted view under the debug layer. After it, gfx reads `ok. 55 passed; 0 failed; 8 ignored` (×2). **[V]**

Nothing is pushed. No game or card run was made. Cargo ran at idle priority, with `--target-dir target-e2`.

**Tests, after the merge:**
- gfx: `test result: ok. 54 passed; 0 failed; 8 ignored` (×3).
- stream: `test result: ok. 75 passed; 0 failed; 2 ignored`. Before the merge it also passed on one thread (`--test-threads=1`, 75 passed) and twice more in parallel.
- `cargo build --profile diag -p app --offline`: exit code 0.
- **[V]**

Each statement is marked **[V]** (verified) or **[I]** (inferred).

## 1. The read lock (mode 1) of a card-written texture
**What the game expects (round 3b's reading, X-723):**
- `FUN_1413a0840` and `FUN_143a07f30` lock a render target itself (engine flags 0x128 → ALLOW_RENDER_TARGET, no staging copy) with mode 1, right after a render into it is recorded and not yet submitted, with no fence.
- The console's Map waits on nothing. So the game reads what the card has finished, bounded by its frame pacing (X-705). **[V for the path; I for the pacing]**

**What Direct3D 12 needs, and what is built:**
- **gfx, new module `writers.rs`.** Per texture, it keeps the queue fence value of the last submission whose lists wrote or moved it.
  - Seen at: slot 26 barriers; slot 146 texture and buffer barriers; copies and resolves into it (CopyTextureRegion, CopyResource, ResolveSubresource); target and depth views bound (slot 50) or cleared (slots 51 and 52), by the real handle → resource map kept at RTV and DSV creation.
  - Each PC list notes the textures; `sched::ran` (after a submission's own signal) gives each one that submission's (fence, value); a list reset drops its notes.
  - The pub fn is `gfx::last_write(&ID3D12Resource) -> Option<(ID3D12Fence, u64)>`.
  - lib.rs edits are one line at each call site, plus `mod writers;`. **[V]**
- **stream, `readback.rs`.** The copy goes on a direct queue of stream's own ("stream read-back queue", one per device).
  - That queue first `Wait`s for `last_write`'s value, and for nothing the game submitted after it.
  - The processor waits for the copy with `INFINITE`: **the 10 s limit is gone**. The wait is bounded by design by the writer's own submission and the copy.
  - A texture no submission was seen to write is copied as the card has it, with no wait, and counted (`stream: read-backs of textures no submission gfx saw wrote or moved`).
  - A direct queue names every layout the game's direct queue does.
  - The game's next lists do not need to wait for our fence: the processor has already seen the copy finish when the map returns. **[V]**
- **Tests:**
  - `readback::tests::a_read_lock_waits_for_its_writer_not_for_later_work`:
    - A texture is written by a copy on a "game" direct queue (value 1).
    - Later work is queued behind a wait no one has signalled (value 2).
    - The read lock returns the writer's exact console bytes **while value 2 is still unfinished**, under the debug layer with no message.
    - On the old form (the copy on the game's queue) it would sit behind the unsignalled wait until the 10 s limit, then fail. **[V for the new form; I for the old, not run]**
  - gfx `writers::tests::the_last_writing_submission_is_kept_per_texture`, and the `world` test's new checks: after submission 5 (barriers and clears of `rt`), `last_write(rt)` is the queue's own fence at that submission's value; submission 6, which does not touch `rt`, leaves it. **[V]**
- **Still inexact:**
  1. **The layout:** taken as `readback.rs` did on 7c0bd22, gfx's `texture_layout`: the layout last *recorded* on any list, not the one after the writer's submission. A list recorded after the writer but not yet submitted that moves the texture makes our barrier's LayoutBefore wrong (error 1334 under the layer; on the card, a wrong move). **[I]**
  2. **Work in flight after the writer:** if it uses the texture (reads it, or moves it), it runs alongside our copy, which moves the texture to COPY_SOURCE and back. Direct3D does not allow that overlap. The game's own lock reads in the same frame as an unsubmitted render, so by its own order the texture's next use comes after the lock. But a submitted, unfinished list that reads it is not excluded. **[I]**
  3. **Writes not seen:** unordered-access writes through descriptor tables or root views; a dispatch names no resource. The barrier the game makes after such a write is seen. A lock with no barrier between the writing dispatch and it waits for nothing. **[V that they are not seen]**
  4. **Stale entries:** `writers`' entries stay after a resource is released. One made later at the same address waits at most for a value its queue passes (ponytail comment).
     - The tables hold raw resource addresses, not references, so nothing is kept alive. `LAST` holds one fence reference per entry, and the queues' fences are few.
     - A null target or depth view clears its handle's entry.
     - **[V]**
  4b. **Copied target views:** a target or depth handle the game copies to another slot (CopyDescriptors) is not in `VIEWS`. Writes through the copy are unseen, except by the barriers around them. **[I: not checked whether the game copies RTV or DSV descriptors]**
  4c. **A writer that cannot finish:** the copy now waits without limit. If the writer's own submission sits behind a game queue wait that only the locking thread would signal later, the lock hangs silently; before, it failed at 10 s. Our queue waits only for the writer, and the game's lock reads within a frame of the render, so no such wait is known. A hang would show as a stuck processor thread with no message. **[I]**
  5. **Citations:** the Direct3D sentences for this form (a texture used on two queues, ordered by a fence) are not fetched this round. **[not done]**

## 2. Round 3b's tasks 2 to 4, on 7c0bd22
Cherry-picked without conflict as `ac47003`, `4884e22` and `25c6b3f`: the same changes as `5baf1ca`, `d74434e` and `54a596a` (w-r3b-handback.md). **[V]**

## 3. `card::tests::the_window_is_one_card_buffer_filled_at_arrival`: the real fault, named and fixed
- **Not wall clock: a shared map.** `FILLED` held the **newest** window's bits, and `set_filled` wrote into it whichever card called.
  - The wire test `a_blocked_card_call_leaves_the_wire_lock_free` (round 3, on `orch` since 4622301) makes a window of its own, outside `WINDOW_TESTS`.
  - When it runs beside the window test, one card's tiles land in the other's window bits and `window_filled` reads the wrong window. Machine load (lanes compiling) only changes how often the two overlap.
  - **[V by the code; I that this is the failure seen, since that run's message is not in hand]**
- **Fix:** each window keeps its own bits (`Filled`, leaked, in a lock-free list newest first). Each card sets its own window's bits, and `window_filled(va)` reads the window holding `va`. The product makes one window, so its lookup is one node, as before. **[V]**
- **Test `card::tests::each_window_keeps_its_own_filled_tiles`:** two cards' windows. A tile given card memory in the older window shows there, and not in the newer one or in the older's other tiles. With the one map, the older card's bit went into the newer window's map. **[V for new; I for old]**
- **Also:** `STALE_JOBS` was read as a change by three card tests while other tests added to it. This failed `a_range_lands_on_the_card_and_becomes_its_home` once here. Each card now has its own `stale_jobs` count beside the process counter, and the tests read the card's. **[V]**

## 4. Lane I1's follow-up: a view of the sub-chain at the same base
**What the game expects (lane I1 from the exe):**
- The view maker `FUN_144ecc510` describes a partially resident 2D texture from its most-detailed resident level m: width >> m, height >> m, levels − m, at the same base.
- GFX10 lays a texture out from its base (the tail, then the smallest levels, level 0 last), so the resident small levels are at the base.

**Checked with stream's own GFX10 model (`layout.rs`):**
- The chain from a level m **outside the mip tail** has every level at the very bytes (start, length, tail place) of the full chain's levels m and on.
- A chain **from a level inside the tail can differ**. 1024² BC1 4KB_S from level 5 (32²): the full chain packs that level at tail place (8, 8); the chain from it packs it at (16, 0).
- The chain from level 4, the tail's first level, still coincides.
- So "laid out as a texture of its own" holds, except when the chain starts deep in the tail.
- Test `a_sub_chain_at_the_same_base_is_the_full_chains_levels_above_the_tail`: 5 shapes (BC1 1024 and 512, BC7 2048, RGBA8 256x128, BC1 64KB_S), every m. **[V by the model; the model itself is the one verified on the game's textures, memory note]**

**What stream did (`orch`):**
- `same_texture` required the same game size, so a sub-chain view was "of another format family or fewer levels".
- `texture()` then dropped the full texture (forgot its ranges, released its card resource) and made the smaller one anew from the pool's bytes.
- The next full-chain view made it again. That is the churn behind lanes1's 3,022 `REMADE`. **[V by the code; I that most of the 3,022 are sub-chains (the log does not name them)]**

**What Direct3D 12 expects:** one texture viewed from level m is an SRV with MostDetailedMip = m on the same resource.
- `MostDetailedMip` is between 0 and the original texture's levels − 1.
- `ResourceMinLODClamp` counts in the resource's own levels: 3.0 gives levels 3 to MipCount − 1. So it moves by m too.
- **[V: learn.microsoft.com, D3D12_TEX2D_SRV]**
- Microsoft's page recommends against setting both fields at once. The shift sets both only when the game set a clamp. The WARP test makes that view with no message. **[V]**

**The fix by class:**
- **stream, `card::sub_chain`:** the description is the 2D chain from some m (same slices, `>> m` sizes, levels + m within the texture's, a format of its family).
  - When its levels, laid out by `layout.rs`, are the texture's levels m and on byte for byte, the texture made is kept and nothing is described again (`stream: descriptions of the chain from a most-detailed resident level, answered by the texture already made`).
  - A chain laid out otherwise is made anew as before, and counted (`... from a level in the mip tail (laid out otherwise: made anew)`).
- **gfx, new module `subchain.rs`:** in `dev_view_at`, when the game's description is the chain from m of the texture at the home, the view is made over the whole texture with MostDetailedMip + m (and its clamp + m, when set). 2D and 2D-array SRVs only. Counted (`gfx: views of the chain from a most-detailed resident level, made over the whole texture m levels in`). **[V]**
- **Tests:**
  - `card::tests::a_view_of_the_chain_from_a_resident_level_keeps_the_texture`: 1024² BC1 described again from levels 2 (9 levels and "all"), and 1, keeps its card resource; from level 5, in the tail, it is made anew.
  - gfx `subchain::tests::a_view_of_the_chain_from_m_starts_m_levels_in`.
  - gfx `subchain::tests::the_shifted_view_is_valid_over_the_whole_texture`:
    - Makes the shifted view over a 1024×512 11-level texture on WARP under the debug layer: all levels from 2, and 9 levels with a clamp. No message about creating the view.
    - The test process's tests share one WARP device (one per adapter). A deliberately bad view, made to prove the layer reports, aborted the `world` test running beside it. So the proof the layer is on is that its info queue is present, and only messages that name ShaderResourceView count. **[V; I that a bad view's message names it]**
  - The existing `real_textures_reach_the_card_level_by_level` described exactly a sub-chain (w/2, h/2, levels − 1) to test a replacement. It now describes another shape (w/2 × h) for that purpose.
  - **[V]**
- **Not covered:**
  - UAVs at an address over a sub-chain: stream does not make card-written textures, so there are none from stream.
  - A gfx-made texture with mips viewed by a smaller description at its base would also be shifted by gfx's rule. **[I: no such case known]**
  - **Levels 0..m−1 while the texture is kept:**
    - Before, a sub-chain description remade the texture from the pool's bytes. Now the full texture and all its level ranges stay.
    - When those levels are streamed in again, the pool's writes to their ranges reach the card through the same per-range fill as the first stream-in (`give_memory` plus `copy_levels`). A later full-chain description passes `same_texture` and keeps them.
    - No test checks a level's bytes after m drops. **[I]**
  - **Another texture inside the kept range:** if the game reuses the memory of levels 0..m−1 for a texture at another base, both textures' ranges now cover it. Before, the sub-chain description dropped the full texture's ranges first. Where the pool's fills of that memory then go is not checked. **[I: not checked]**
  - **The grow direction:** a texture first made from a sub-chain (small) and later described as the full chain still fails `sub_chain` and is remade. If lanes1's 3,022 are mostly stream-in growth (small first) rather than full-then-small, they will not move to the new counter. **[I]**

## lib.rs changes, by function (gfx)
- Module list: `mod writers; mod subchain; pub use writers::last_write;`.
- `list_reset`: `writers::reset(parts)`.
- `submit`: `writers::ran(parts, fence, value)` after `sched::ran`.
- `dev_create_rtv` and `dev_create_dsv`: `writers::view(handle, real)`.
- `list_render_targets`: `writers::through(list, handles)`.
- `list_clear_target` and `list_clear_depth`: `writers::through`.
- `list_copy_texture_region`, `list_copy_resource`, `list_resolve`: `writers::touch(list, dst)`.
- `list_barrier`, `list_enhanced_barriers`: `writers::touch(list, resource)`.
- `dev_view_at`: the sub-chain shift.
- tests.rs (`world`): two checks of `last_write`.
- **[V]**

## For the next run (what to read)
- `stream: read-backs of textures the card writes`, its card microseconds, and `... no submission gfx saw wrote or moved`.
- Any "the read-back ... failed": a wait failure only; there is no time limit any more.
- `stream: descriptions of the chain from a most-detailed resident level, answered by the texture already made` against `stream: textures made anew ... (the old one dropped)`: the 3,022 move to the first only where the full chain was described first. A remade count that stays high means growth (small first): grow-in-place is the next form.
- `gfx: views of the chain from a most-detailed resident level ...`.
- The debug layer's 1334 on "stream read-back queue": inexact point 1.
