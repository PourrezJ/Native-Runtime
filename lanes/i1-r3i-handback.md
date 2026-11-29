# Lane I1, round 3i: the list run twice, the game's release path, run 19's null-view rows

**Complete: the suites are in (Tests, at the end).** The reset fact asked for before `1d804f1` is section 1:
- the game resets a list only when it takes it from its pool or ring again, never right after the submit;
- `1d804f1` stranded releases (shown in a test), so `7bc6c76` limits the hold to lists seen to run again.

Branch `lane3/i1-rerun` (worktree `native-lanes\c-gfx`), from orch `c63d59b`, orch `5c83d79` merged in (`38bad0d`).
Nothing pushed, no game or card runs.

| commit | what |
|---|---|
| `1d804f1` | gfx: a submitted list stays a holder until its reset. **Superseded by `7bc6c76`** (too wide: it strands releases; section 1) |
| `7bc6c76` | gfx: only a list seen to run again without a reset holds on after its submission, until its reset; the test and gauges |
| `477b74a` | (round 3g part 2, `b661f30` cherry-picked) mem `buffer_home`: a buffer's part under a texture's home is never the texture; gfx: null-view fills classed by the game's own record |

## (1) The list the game runs again without a reset

### When the game resets a list after submitting it [verified, Ghidra 8089 decompile]

**Only when it next takes the list from its pool, never right after the submit.**

- **The reset:** slot 139 (`+0x458`, reset with console flags) is called from one function, `FUN_142474cc0(list,
  allocator)`, which int3s on failure (X-434).
- **Its callers:** only the two take functions.
  - `FUN_142474be0(pool, allocator)` pops a list from the lock-free free list of pool `[0x1475e7370]` (index and
    32-bit tag at pool+0x10), then resets it.
  - `FUN_142474c50(ring, ..)` takes the next list of a context's round-robin ring (index at +0x20, wrapping at
    +0x10), then resets it.
- **The take:** both are called from `FUN_142474a90` (the list take; 11 callers), which tries the pool first, then
  the ring. That is X-435, now read through.
- **The submit:** the submission thread `FUN_142481e90` (X-122):
  - works a ring of 0x60 submit records of 0x48 bytes;
  - each record's entries are 0x50 bytes; type 0 is a list: +8 the list, +0x18 an object called through its slot 0
    after the execute;
  - calls queue slot 35 (`+0x118`) at 0x1424821dd, then that slot 0 for each list.
  - It calls no list reset. Where a list goes back to its pool after a run (the free-list push) was not found in the
    time: it is not in the submit thread's execute arm.
- **So** a list sits submitted and unreset, in its pool or ring, until it is taken again. A ring list is retaken
  after a turn of its ring. A pool list may sit as long as the pool is not drawn down to it.

### The fix, limited to the lists that really run again

`1d804f1` (every submitted list held until its reset) was too wide, and the suites show it:
- on that commit gfx aborted in all three runs;
- `the_game_start_runs_through_our_tables_on_warp` failed at its frame-2 check: `refs(&retired)` 3, expected 2.
- The cause: its compute list is submitted once at frame 1 and never reset again. It held the frame-1 release
  forever: the stranding, in a test.

`7bc6c76` replaces it with the rule asked for:
- **Known at the second submit.** A list is known to run again when it is submitted a second time without a reset:
  `submitted_once` already set, the same place `gfx: lists executed again without a reset ...` counts.
- **The `reruns` flag.** That submit sets the list's `reruns`.
- **At a submission:**
  - a list without `reruns` leaves the holders, as in 3h; its holds go to the queue with the run;
  - a list with `reruns` stays a holder, or becomes one again, until its reset. Its holds go to the queue with each
    run, and what is released between runs waits for the next run.
- **Kept across resets.** `reruns` stays for the list's life. A list seen once to run its recording again is the
  kind that does it each frame (run 28: 2,085 re-runs, one at a present). It is protected from its first re-run on.
- **Still open:** the gap between a list's first and second runs, before it is known. A release made exactly then
  is not held by the list (the queue holds it only while the first run is on the card). It happens once per list's
  life, and the orchestrator chose that limit. Runs 26, 28 and 29 showed no removal and no use-after-free.

**Gauges:**
- `gfx: lists holding releases (recorded since made or reset and not submitted, or run again without a reset: ...)`;
- `gfx: lists holding releases that run again without a reset (held until their reset, their holds going with each
  run)`.
- Expect the second to read 1 or a few. If it climbs, a re-running list sits unreset.

**Test** (in `a_release_waits_only_for_lists_that_recorded`):
- **First submit:** the list holds nothing (0 holders); its holds went with the run; after the run the release and
  mark are let go.
- **Second submit without a reset:** it holds on (1 holder).
- **Third:** after that run, a release and a mark are held (count + 1, not passed) until the next submission has
  run, then let go.
- **Reset (slot 139):** a release held for the next run is let go at the reset, and the next release at once.
- **A list submitted once, then left unreset** (another list): it holds nothing; a release after its run is let go
  at once.

**Mutation checks** [verified]:
- never setting `reruns`: fails `a list run again holds on (until its reset)`, 0 where 1 is expected;
- holding every submitted list (`1d804f1`): the game-start test fails as above.

## (2) The game's release path: a ledger row (partly traced)

**Proposed row (the orchestrator's to enter):**

| id | finding | how | state |
|---|---|---|---|
| X-? | **Streamed resource memory is freed under a lock, with no fence read on the free path.** | R2 (Ghidra 8089 decompile of each function named) | free path verified; the fence gate before it not traced |

The path, top to bottom:
- **The stream state machine** `FUN_142590e60` walks its entries by state byte (+0xa0: 2, 3, 4, 5 and 6, 7,
  0xb and 0xc).
- **The lock.** At the end it takes `FUN_140054df0(&guard, n + 1, 0, 0, 0)`: a try-lock on `0x1478f6940`
  (`FUN_1454f50f0`, then `FUN_144f2a440(n, ..)`, `Sleep(1)` between tries). This is a lock, not a GPU fence. Only
  when the guard is held does it free each listed entry.
- **The free.** `FUN_144f8ea40` → `FUN_144f8eba0` (a budget check `[0x149c3e0b8]` ≤ `[0x149c3e0b4]` + count →
  `FUN_140194110(0)`) → the allocator's vtable +0x270 (`FUN_144f8ec10`) → `FUN_144f8ed40` → `FUN_144f8f330`, the
  range release of X-559.

**On the texture object (E-02, X-376):**
- +0x18 holds the allocation's processor address and +0x20 the Direct3D resource, made at slot 133 by
  `FUN_1456f7fc0`, which `FUN_1456f7f50` calls once (flag 0x100 at +0xe).
- The site where the game calls the resource's slot 2 (Release) was not found:
  - no Release call in the functions beside `FUN_1456f7fc0` (lane X's `icalls.tsv`, displacement 0x10);
  - the creation functions read (`FUN_1450cd090`, `FUN_1425e4b00`) are dictionary lookups.

**Open, and where to read next.**
- Which state of `FUN_142590e60` puts an entry on the free list (+0x60 list, count +0x5c), and whether that state
  is entered only after a GPU fence or frame count has passed (the 5/6 and 0xb/0xc arms).
- That needs the full function (10 KB) and the writers of the state byte.

**What this means for gfx:**
- gfx does not depend on the answer. The PC rule (keep a resource until every list that referenced it has run) is
  met by gfx's own holds, whether the game fences or not.
- If the game frees memory without a fence, gfx's per-list holds are the only guard against the card still reading
  it. mem's homes are released through `release_after_recorded` (`set_release_later`), so they are covered.

## (3) Run 19's null-view rows

This is round 3g part 2 (`i1-r3g-handback.md`, "Round 3g, part 2"), carried here as `477b74a`:

| row (run 19) | what | whose | done |
|---|---|---|---|
| views whose dimension does not fit the resource handed to the driver, **1,120** | the game's raw buffer views of buffers placed where a texture's home starts. `home_parts` took each part with `mem::home`, which answers the texture | ours | fixed: `mem::buffer_home` answers the memory under a texture, never the texture (test `a_buffers_home_under_a_texture_is_never_the_texture`) |
| table entries given a null view, **7,534** (draws reading an entry with no view, **1,085**) | all 32 logged fills "never written": `PS_TiledWeathering…WET_UNDERWATER` (table 1 entries 0 to 16) and its VS, `VS_TiledLighting`, `PS_SSSResolve`, `MS_VS_TransformD` | not shown yet | classed: each fill reads the game's own 32-byte record at the slot. Two counters (zero record: the console reads a null descriptor too; non-zero: a descriptor gfx never saw made, lost), each a verdict row; the logged line gives the game slot and the record |

**The fix by class follows the split in the next run:**
- zero records need nothing;
- game-written records need gfx to decode the console descriptor at use (as slot 70 makes a view at an address).

**Not carried here** (round 3g part 3, on `lane3/i1-bounds`, not in orch):
- the structured-stride fix in xlate (`f02e7fd`; cache rebuild);
- the short-entry form counters (`77237d7`, `1316007`).
- Their suites passed there except xlate, which waits on a run without CARD-RUN.

## Tests [verified]

`--profile diag --offline -j 2`, `VICTORY_WARP=1`, idle priority, CARD-RUN absent.

**At `7bc6c76`:**
- gfx, three runs (parallel threads), each `ok. 77 passed; 0 failed; 9 ignored`;
- host `ok. 34 passed`;
- mem `ok. 42 passed; 27 ignored`, 1, 1;
- stream `ok. 85 passed; 2 ignored`;
- rt all ok (7, 1, 1, 1, 5).

**One host failure, not from this branch:**
- What failed: host's `map` test `presents_give_a_line_a_second_and_a_scorecard_at_exit` (`map.rs:192`: no `call_to_screen_ms` in the
  scorecard) failed once in the loaded suite run.
- It passed twice when run alone (`ok. 12 passed`).
- This branch changes host only in `verdict.rs` (two rows). It is a timing test of the test exe's pacing: a flake
  under load.

**After merging orch `5c83d79`:** gfx `ok. 78 passed; 0 failed; 9 ignored`.

**On `1d804f1` (for the record):** gfx aborted in all three runs, as section 1 explains.

**Round 3g's branch** (`lane3/i1-bounds`, `992708e`): gfx 75 ×3, host 34 + 12 and mem 42 pass; xlate not run yet
(CARD-RUN). That branch is not part of this hand-back.
