# Lane I1, round 3k: a truth instrument for "the host slot holds another view than the game's slot names at the call"

Branch `lane3/i1-truth` (worktree `native-lanes\c-gfx`), from orch `5824efb`. Nothing pushed, no game or card runs.

**Complete:** the commits, tests and run line are at the end.

## What the game's slot "names": a fact first

**gfx writes nothing into the game's 32-byte records** [verified, code].
- Every view-making entry writes only the host mirror: `dest` → `Views::host_cpu`, then `publish` copies it to the
  shader-visible heap.
- The game's record keeps whatever was there: zeros, an earlier lap's bytes, or the game's own writes (the
  free-list links of X-548, raw CBVs of X-569 when the device byte is clear).
- So a record alone cannot say which view the game meant.
- On the console the driver writes the descriptor into that record. The game's inlined copies (X-241) and its
  API copies then move it.

**Consequence for r3j's null-view split** (a correction; it changes that row's reading):
- r3j's classes 0 and 1 ("zero" / "reads as null on the console") judged the record bytes.
- At a slot where the game **made a view through the API**, our record is zero by construction. The console's
  holds that view's descriptor, an earlier lap's or a freed slot's, so the console reads real memory there.
- `views::written` is per **host** slot (the host slot's written bit), not per game slot. The per-game-slot
  history is `OWNERS` (diag builds): set at every create at that handle, carried by every copy.
- Now `fill_holes` counts those fills apart, first: `gfx: null views given at entries where the game made a view
  through the API (its host slot another's since, or a retaken ring chunk: the console reads that view there, a
  lost view)`.
- Only the rest go to the zero / null-on-console / descriptor classes.
- In run 32's 32 logged fills, 16 were "its host slot taken by another game slot". Those are this kind, not
  console nulls.

## The instrument: `VICTORY_SLOT_TRUTH=<key>[,<key>...]` or `=all` (diag and test builds)

**The tag.**
- With the switch on, every view the game makes through the API leaves a tag in its record, as the console's
  driver leaves a descriptor. Its eight dwords:
  - dwords 0 and 1: the title address;
  - dword 2: the bytes;
  - dwords 3 to 5: the form words (facts 0, 6, 1: kind and access, raw/structured flags, element size);
  - dword 6: a serial;
  - dword 7: `MAGIC` (0x5643_4931).
- Copies move it as the console's copies move the descriptor:
  - an API copy (slots 24 and 25, and between CPU-only heaps) copies the 32 bytes;
  - an inlined site (`copy_record`) has already copied them, and `copy_descriptor` copies again, idempotent;
  - a handle in one of the game's CPU-only heaps keeps its tag beside it (`SIDE`).
- gfx's own null fills write nothing.

**This switch changes game memory.** Records of views made through the API hold tags instead of what was there.
If the game reads a record back and acts on it, it sees a tag. Read the run for any new behaviour; X-241 says "the
game reads its records back" at the inlined copies, which copy it whole.

**Per host slot gfx keeps** (`views/truth.rs`):
- the serial it was last published with (0: none, or gfx's own null fill);
- what viewcache last put in it: the real resource, first byte and bytes (null: 0). It is carried by descriptor
  copies, which do not pass viewcache;
- a write generation.

**At each draw or dispatch of a checked program,** for every table entry its bind file names, on the processor
at the call (no card copies, no barriers):

| leg | compares | counter (`gfx: slot truth: ...`) |
|---|---|---|
| 1 serial | the record's tag now, against the serial the host slot was published with | `entries whose game record does not hold the view their host slot was published with (...)` |
| 2 home | the memory the tag names, resolved through mem now (`buffer_home`; `home_for` for a texture at an address), against the host view's resource and byte range. For a raw reader of a slot with a twin, against the twin's | `entries whose host view is not over the memory the game's record names now (...)` |
| 3 slot table | the engine slot table's own and twin entries for the game slot (what the program indexes), against the host slot and its twin, and the host slot's owner (`by`) against the game slot | `entries the engine slot table sends to another host slot than the game slot's, or whose host slot another game slot owns` |
| 4 later | each checked entry's host-slot generation at the call, against the same at the list's submission (`queue_execute`) | `watched entries whose host slot was written again between the call and the list's submission` |

- **Not judged:** an entry with no tag and no published serial (`... no tag and whose host slot none ...`).
- **The lines:** the first 64 mismatches are logged with the present, program key, table and entry, game and host
  slot, the record's words and both sides.
- **Verdict rows:** the four mismatch counters and the made-here null count.

**What it cannot see:**
- a host slot written after the list's submission and before the card runs it (the card reads descriptors at
  execution);
- texture views made over a game object: their tag has title address 0, so leg 2 skips them; legs 1 and 3 still
  apply.

## Every way a host slot can hold another view than its game slot names at the call (from the code)

| # | way | where | covered by leg |
|---|---|---|---|
| 1 | **A folded ring's host chunk given to another game chunk** while a list that bound the first is still to run (lane I2's tokens, `gfx_chunk_retired`: given back once its token's fence passed; wrong if the game re-reads a retired chunk or a token is read wrong). With `VICTORY_RING_FOLD=1`, two game chunks share one host chunk (`RING_REUSED_SOON`) | views/ring.rs, `in_ring`, `host_chunk` | 1, 3 (owner), 4 |
| 2 | **The host slot taken by another game slot** (`by` says another): `holds_own` false, then gfx's null fill | views.rs `publish`, `fill_null` | 1 (serial 0), 3 |
| 3 | **gfx's own null fill** at an entry the game made a view at (the r3j correction above) | engine.rs `fill_holes` | 1, 2 (null) |
| 4 | **A pending view not yet remade:** a texture view made null before its texture was there. It is remade at the first draw that reads the slot, once a present per slot (`checked`), so a list recorded earlier in that present reads null where the console reads the texture. With lane W's 2B (in orch since `adac9d3`, merged here): a replaced view not yet remade names the released texture until remade. A remake goes through the game's own entry, so with the switch on it writes a new tag into the record (gfx, not the game, rewrote it: the serial leg then agrees) | pending.rs `due`, `remake_pending` | 2 (null against the record's address) |
| 5 | **A copy of descriptors made before a remake:** a copy carries the host descriptor bytes as they are. pending.rs `carry` marks copies of a pending slot so they are remade too, but only copies made through the API or the six sites | pending.rs `carry`; views.rs `copy_descriptor` | 1 (an unseen copy), 2 |
| 6 | **A record the game rewrote by its own code that gfx did not see** | — | 1, 2 |
| 6a | the six inlined 32-byte copies (X-241) are patched | gfx.patches.txt | — |
| 6b | **others [verified, Ghidra 8089, time-boxed]** | see below | — |
| 6c | X-254: the device byte +0x18 gates 6 raw 16-byte CBV writes and 5 raw 32-byte copies against slots 17 and 24. gfx sets the byte, so they take the API. If the byte is ever clear, they write records gfx does not see (`UNWRITTEN_SOURCES` counts copies from such slots) | X-254, X-316, X-569 | 1, 2 |
| 6d | the game's free-list links written into freed slots (X-548): a program that reads a freed slot reads a link where we hold the old view | — | 1 |
| 7 | **The twin run's index:** a raw twin is given at the slot's first non-raw buffer view, kept with the slot, and given back when its view needs none. It is taken again only 3 presents later (`SPARE_AFTER`). A twin taken again while a list that read it is in flight, or a slot table twin entry not updated with the slot (`slot_mapped`), sends a raw reader elsewhere | views.rs `twin`, `take_slot`, `give_back`; engine.rs `slot_mapped` | 2 (the twin's range), 3 (the twin entry) |
| 8 | **A buffer's home replaced after its view was made** (no 2B for buffers): the host view stays on the old resource | mem homes; dev_view_at | 2 |
| 9 | **A view cut to its home** (`CUT_UAVS`, `cut_note`): the host view covers fewer bytes than the record names | lib.rs dev_view_at / dev_uav_at | 2 |
| 10 | **The persistent spill slot:** at the host heap's cap every further game slot shares one host slot (a named stop) | views.rs `host_slot` | 3 (owner) |
| 11 | **Card time against call time:** anything in rows 1, 4, 7 and 10 that happens after the call | — | 4 up to the submission; after it, not seen |

**6b, the search for other inlined copies** [verified]:
- Every `VMOVUPS ymmword ptr [reg + reg*1], YMM0` in the exe: 1,118 stores, in 653 functions.
- Of those, the functions that also reference the view heap's globals (`0x1475e7000` to `0x1475e7800`; lane X's
  `data.tsv`) are 5:
  - the two patched functions, `FUN_144d9efd0` (3 stores) and `FUN_144eec8e0` (3);
  - `FUN_140075480`, `FUN_140fe4e50` and `FUN_142490110`. Their stores write 64-byte (`<< 6`) and 80-byte
    (`* 5 << 4`) records, not 32-byte slots.
- So no seventh 32-byte copy into the table in that shape.
- **Not searched:** `rep movs`, xmm pairs, `memcpy` calls, and stores through a pointer in functions that do not
  touch those globals. Leg 1 is the run-time answer: an unseen copy shows as a serial mismatch.

## Commits, tests and the run

| commit | what |
|---|---|
| `706e02b` | gfx (diag): `VICTORY_SLOT_TRUTH` (views/truth.rs; hooks in `Shown`/`Copied`, `publish`, `fill_null`, `copy_descriptor`, viewcache's srv/uav/cbv, the contract's per-call path, `queue_execute`, `list_reset`); `NULLS_MADE_HERE` in `fill_holes`; verdict rows |
| `309cf11` | orch `adac9d3` merged (lane W's 2B, the cast-class fix) |

**Tests [verified, WARP]:**
- **`the_slot_truth_finds_a_game_slot_rewritten_behind_gfx`:**
  - With the switch off, the game's record is untouched.
  - Three views at an address over two homes, and an API copy: 4 checked, 0 mismatches.
  - A plain 32-byte copy of record 3 over record 2 (no patched site), and a free-list link over record 1: both found
    by the serial leg. The copied record's other memory is found by the home leg: (checked, serial, home, table) =
    (2, 2, 1, 0).
  - A home replaced after entry 4's view: found by the home leg, (2, 0, 1, 0).
  - A host slot written again before the list's submission: found by the later leg.
- **The R9 part of `the_worlds_calls_run_through_our_tables_on_warp`:** the four holes now count (zero, null on
  the console, descriptor, made here) = (1, 1, 1, 1). Hole 1 is marked as a slot the game made a view at.

**Mutation checks** [verified], each failing:

| mutant | result |
|---|---|
| copies carry no record | the copy's record is zeros |
| serial leg off | (2, 0, 1, 0) where (2, 2, 1, 0) is expected |
| home leg off | (2, 2, 0, 0) |
| made-here off | (2, 1, 1, 0) where (1, 1, 1, 1) is expected |

**Suites at `706e02b`** (`--profile diag --offline -j 2`, idle priority, CARD-RUN absent):
- gfx ×3 `ok. 82 passed; 9 ignored`;
- host `ok. 34 passed` and `ok. 12 passed`;
- xlate `ok. 405 passed; 10 ignored` and `ok. 11 passed`.
- After the orch merge: GFXMERGED.

**The run (the cascade family):**

    VICTORY_SLOT_TRUTH=d697dc71ca013349190230ca8553a6bf

- That is CopyShadowTileCounts, the writer of the cascade records through table 0 entry 61. To also see who
  reads the block, add the reader's key (ShadowRenderTiledMisc, from that run's pipelines.tsv), comma-separated.
  `=all` checks every program's every entry at every call: slow, but complete.
- Leave `VICTORY_WATCH_PROGRAM` and `VICTORY_WATCH_RANGE` as you choose. This adds no card copies and no barriers.

**How to read it:**
- **The counters:** the four `gfx: slot truth: ...` rows and `... checked`. Zeros mean every checked entry's host
  slot held the view the game's record names, at the call and up to the submission.
- **A line for 89's table 0 entry 61:**
  - a **serial** line: the record was rewritten or copied behind gfx's back, or the host slot holds another chunk's
    or gfx's null. The record's words say which: a tag of another view, a link, zeros, or the game's own bytes;
  - a **home** line: the host view is over other memory than the record names. That means 89's stores went
    somewhere else, which settles F25/F28's "89's store never landed there";
  - a **table** line: the program indexes another host slot;
  - a **later** line: the host slot changed after the call.
- **The made-here row,** in every run: fills of slots the game made a view at, lost views. Its first lines (with
  the fill lines) name the programs.

**Cost:** off, one `OnceLock` read per view call and per checked call. On, per checked entry: two map lookups, one
mem home lookup, and a vector push per call.
