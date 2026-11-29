# Lane W, round 3g: hand-back ("sends dropped at their finish", and texture levels left unfilled)

**Result:**
- **A dropped send never leaves a level unfilled by itself.**
- I found one class that did leave levels unsent, and it is the only way a drop could be "the last write". Fixed.
  - **The fault:** a texture range whose tile comes into the GPU view with its bytes already there was not sent until new bytes arrived. Two ways in: the bytes arrived while the tile was the processor's only, or the page left the GPU view (its range freed) and came back.
  - **The fix:** `Pool::map` now sends those ranges, and counts them.
- **Branch `lane3/w-sends`** (from `orch` 56bf13e): commit `ed2d824`.
  - Files: `crates/stream/src/pool.rs` (the fix, counter, test), plus `map`'s new argument at its callers in `wire.rs` and in card.rs tests.
  - Tests: stream `ok. 76 passed; 0 failed; 2 ignored`. `cargo build --profile diag -p app`: Finished.
- No game run, nothing pushed, cargo at idle priority.

Each statement is marked **[V]** (verified) or **[I]** (inferred).

## 1. Why a send is dropped, and what follows it (our half, from the code)

**Where the counter is hit.** `STALE_JOBS` has six sites in `card.rs`, all one counter:

| Sites | Job | Dropped when |
|---|---|---|
| `begin`, `finish` | a streamed range | `tickets[range] != job.ticket` |
| `finish_whole` | a mapped plane | the texture's resource was replaced |
| `finish_rows` | XG rows | the texture's resource was replaced |
| `begin_page`, `finish_page` | window tiles | the tile's generation moved |

**What moves a range's ticket.** Only three things:
- **A send** (`send`: a new ticket). The later send's job is queued with the current ticket. It reads the pool's bytes later than the dropped one, and it is the one that fills the card. A chain of sends ends at the last one, which holds the current ticket.
- **A free** (`free`: ticket removed). The pool frees a range only when its tile leaves the GPU view or gets another page (`Pool::unmap` and `map`, through `drop_ranges`). The console's card cannot read those bytes then either.
- **A texture replaced** (`drop_texture`: tickets removed, ranges forgotten). The new texture at the address gets ranges of its own, sent from the pool's bytes.

**[V by the code]**

**The other drop sites:**
- **Window tiles:** the generation moves only at `window_out` (the tile left the GPU view). When it comes back with bytes, `map` already gave the window those bytes again (`window_span`).
- **Planes and rows:** a replaced resource is a new texture. A plane is converted again at the next decode or unmap.

**[V]**

**So the one way a drop could be the last write:** a range freed because its tile left the GPU view, whose page then came back with the same bytes. Before `ed2d824`, `map` re-sent nothing for it, and nor did it for bytes that arrived while the tile was the processor's only.
- `try_send` needs every tile of the range in the GPU view (`complete`).
- A range was tried again only on a new arrival into it, or on a new description.
- So such a level stayed evicted or never sent: black, or whatever the reserved tiles read, which is zeros. **[V by the code and the new test]**

**The fix by class:**
- `Pool::map` collects the tiles entering the GPU view with bytes, on the condition the window buffer already used, and tries each of their ranges.
- `try_send` skips ranges already sent and ranges not complete.
- Counted: `stream: ranges sent when their tiles came into the GPU view with their bytes already there`. **[V]**

**Test `pool::tests::a_range_goes_when_its_tile_comes_into_the_gpu_view_with_its_bytes`:**
- Bytes arrive while the tile is processor-only: nothing goes. At the GPU map, the range is sent.
- Mapped again where it already was: nothing new.
- Out of the GPU view: freed. The same page back: sent again.
- Another page: nothing until its bytes arrive.
- With the new sends turned off it fails ("sent at the GPU map"), and with them on it passes. **[V: both runs made]**

## 2. The game's half
- **The game's pool has a processor view and a GPU window** (X-76, the boot pair: a CPU half and a GPU half). Tiles are mapped into the GPU window by the scatter mapper `FUN_140f2c470` and unmapped by `FUN_140b18dc0` (X-73).
- DirectStorage completions write the pool's pages. Our order of events is mem's map events and the completions as they come (`wire::on_pool`, `arrived`).
- **[V for the sites; I for the order]** Whether the game loads a page through the processor view before mapping it into the GPU window, and whether it unmaps a page from the GPU window and maps it back without reloading, is **not read** in the exe this round.
- Both orders are allowed by the console: its card reads the page from the GPU map on. The fix covers both. Run 14 does not show which happens: no counter existed. The new counter will.
- **Between a send's start and finish the game can:**
  - **write the range again:** a later DirectStorage completion into its blocks, which clears `sent` and sends again;
  - **take its tile out of the GPU view:** a free;
  - **give its tile another page:** a free; the new page's bytes arrive later;
  - **describe the texture anew:** replaced.
  - **[V by our code paths; I that these are the game's only acts]**

## 3. Run 14's files
- **The ledger cannot name a texture left unfilled by a drop.**
  - `bytes_arrived` counts bytes converted onto the card, and a dropped job adds nothing.
  - There is no per-range "arrived in the pool, never on the card".
  - So `partial (some ranges on the card)` (14,274 rows) and `evicted (bytes came, then left)` (5,376) mix levels the game never made resident, levels it evicted, and levels the class above left unsent.
  - **[V: `ledger.rs` state rules]**
- **Run 14's own numbers:**
  - sends dropped 10,226; card copies freed 21,418;
  - "range sent after a remap without a new description" 77,654;
  - card tiles taken back from unmapped texture levels 15,058.
  - **[V: from `run14.log`]**
- **For the next run:** the new counter's count is the number of sends that run 14 never made. If it is non-zero, "partial" and "evicted" should fall by about as many textures. **[I]**

## 4. The summary line's two counts, for the picture
- **"empty"** (38 in run 14's last SUMMARY; 51 `empty (no bytes arrived)` rows in `run14.textures.tsv`, which was written at another moment):
  - These are textures the game described, with no byte of theirs ever converted onto the card.
  - Where the game samples one, it draws what the card memory holds: zeros (black) for reserved tiles never mapped, or a fresh committed texture's contents.
  - **These are missing textures in the picture** unless the game never samples them. **[V for the meaning (`state`: `arrived == 0`); I for what is drawn]**
- **"XG-copied addresses never viewed"** (14):
  - Addresses where the game's XG copy wrote rows (processor-written texture data) but no texture view of ours ever named that address all run. Their rows show `made 0`, `xg_copies_before_texture 1`.
  - Nothing is drawn from them. They are harmless unless gfx made that texture at another address, in which case the copy missed it and the texture shows as unfilled there.
  - 14 such addresses; checking them would need each one's later view address (not in the file).
  - **[V for the meaning (`state`); I for the harmlessness]**
