# Lane I1, round 3h: gfx never released anything (run 21b)

Branch `lane3/i1-release` (worktree `native-lanes\c-gfx`), from orch `1fed9d6`, orch `f8d099c` merged in
(`18a9d80`). Nothing pushed, no game or card runs.

| commit | what |
|---|---|
| `ef4791d` | gfx: a list holds releases and card marks from its first recorded call, not from its creation or reset. A list released while holding leaves the holders. host: the thunk emitter is public |
| `9875a85` | gfx: the six slots that record nothing (cache controls 131 and 132, 71, 75, 101, 128) make no list a holder; the test's idle lists are made as the setup makes them |

**Answer in short.**
- A list becomes a holder at its **first recorded call** since its creation or reset, through one funnel: the list
  table.
- Every list-table slot from 11 up, except six that record nothing, goes through a thunk that checks one byte,
  the list's own holder flag.
- A reset or a submission takes the list out of the holders again.
- So the ~600 lists the game keeps made and idle hold nothing, and `release_later` costs one push per list that
  has recorded (and per busy queue), not one per open list.

## Both halves

**Console.**
- The game's resources are placed in its own memory (slot 133 `CreatePlacedResourceX1`, X-651).
- The game reuses its own memory at its own fences: its chunk pool records a fence per chunk
  (`(queue byte << 56) | counter`, X-239, X-256) and retires a chunk when that fence has passed.
- **Asked for and not traced:** the path by which the game Releases a texture or target and when it reuses that memory. No
  ledger row covers it. Whether the game waits for its own fence before slot 2 (Release) needs an exe read (the
  release path's callers of slot 2 on resources). Nothing here depends on it: gfx's hold is the PC's rule, below.

**PC.**
- Direct3D 12 needs a resource alive until every list that **references** it has run.
- A list references only what it recorded since its creation or reset, plus the pipeline a creation or a reset was
  given.
- gfx's own calls at creation and reset reference nothing that is ever released through `release_later`
  [verified by reading each]:
  - `set_heaps`: the view and sampler heaps, made once, never released;
  - `sched::reset`: swaps PC lists, records nothing;
  - `layouts::begin`: bookkeeping only;
  - `passes::opened` (diag only): a timestamp into its own query pages, which are never released that way.

## The funnel and its completeness

**The table.**
- `build` (gfx lib.rs) makes the list's method table once.
- After `sched::keep_table`, `record_table` puts a thunk on every slot from `RECORDING_FROM` = 11 to 255. That is
  every slot but IUnknown (0 to 2), the object slots (3 to 6), GetDevice (7), GetType (8), Close (9) and Reset (10).
- **Six slots are exempt by name** (`NOT_RECORDING`). Each entry was read: it puts nothing on the PC list and takes
  no resource.
  - 131 and 132, the console's cache controls. **The game calls them on every list it makes** (setup: slot 73, then
    132, 131, Close), then leaves the list idle. Thunked, they would have made every idle list a holder again.
  - 71, the marker.
  - 75, the Z-order flag (a log).
  - 101, the clear bracket.
  - 128, the shading-rate group record.
- Kept thunked because they can record, or are about to be used: 74 (memory wait: `sched::wait`), 142 (root
  constants), 148 (an upload allocation; released at the list's reset).
- It covers the 57 entries of ours, sched's kept-state entries over them, and the named stops.
- The game reaches a list only through this table, so no recording call can miss the thunk.

**The thunk.**
- A thunk (host's `emit_thunk`: `mov r11, entry; jmp victory_list_record`) leads to
  `cmp byte ptr [rcx - k], 0` (the list's `Pre::holder`), then `jmp [r11]` to the entry.
- That fast path has no frame: rsp is never moved, so it unwinds as a leaf.
- On a list's first call, it goes to `victory_list_first` instead:
  - a framed function with unwind info, built like host's listener (the caller's 16 stack arguments copied);
  - it calls `list_first`, which adds the list to `OPEN_LISTS` under its lock and sets the flag;
  - then it calls the entry and returns.

**Out of the holders.**
- `list_reset`: `not_holding`, then `holding` again if the reset has a pipeline.
- Creation (slot 73): `holding` only with a pipeline.
- Submission (`queue_execute`): the flag is cleared where `OPEN_LISTS` already dropped the list, and its holds go
  to the queue at its signal value as before.
- Slot 139 (the console's reset with flags) passes the thunk, so the list is briefly a holder, then `list_reset`
  takes it out. The test checks this.

**A second fault found and fixed, the same class.**
- A list destroyed (slot 2 to zero) while holding stayed in `OPEN_LISTS`. The next release then wrote into the
  freed list's state.
- Now `release` calls `not_holding` for a list before its state goes.
- The mutation check shows it was real: without the fix, the test process dies with `STATUS_HEAP_CORRUPTION` at the
  next release.

## Tests [verified, WARP]

**`every_recording_slot_of_the_list_table_makes_its_list_a_holder`** walks the list table's 256 slots:
- slots 0 to 10 and the six exempt slots are not thunks (exactly that set);
- every slot from 11 is a thunk to `victory_list_record`, whose entry is the slot's own (`under_record`, non-zero).

**`a_release_waits_only_for_lists_that_recorded`:**
- **Idle lists:** 600 lists made (slot 73, each with its own allocator) and left idle, in three kinds of 200:
  - as the game's setup makes them (132, 131, Close);
  - the same, then reset (slot 10) and left idle open;
  - left open from creation.
  - None is a holder.
  - A release is let go at once (the resource's count is back), and a card mark passes at once.
  - Nothing is pushed into any idle list.
- **One list records a use** (a UAV barrier on a game buffer, slot 26):
  - It is the one holder.
  - A release is held (count + 1) and a mark does not pass.
  - The 599 others still hold nothing.
- **After it runs:**
  - Closed and submitted (slot 35), it holds nothing.
  - Once the queue's fence passes and `drain` runs, the release is let go and the mark has passed.
- **Reset:**
  - Reset through slot 139, it holds nothing.
  - Its next call (slot 20) makes it a holder.
  - All 600 released: none is left in the holders.

**Changed for the thunks:**
- `every_unwritten_slot_is_a_distinct_named_stop` compares the entries under the thunks.
- The game-start test reads the entry under slot k for its slot checks.

**Mutation checks** [verified], each failing:

| mutant | result |
|---|---|
| lists hold from creation, as before | `600` holders where `0` is expected |
| no thunks on the table | `0` holders after a recorded call where `1` is expected; the table walk fails |
| list release keeps it in the holders | `STATUS_HEAP_CORRUPTION` |

**Suites** at `18a9d80` (`--profile diag --offline -j 2`, `VICTORY_WARP=1`, idle priority, CARD-RUN absent)
[verified]:
- gfx, three runs (parallel threads), each `ok. 77 passed; 0 failed; 9 ignored`;
- host `ok. 34 passed` and `ok. 12 passed`;
- mem `ok. 41 passed; 27 ignored`;
- stream `ok. 83 passed; 2 ignored`;
- rt all ok (7, 1, 1, 1, 5).
- xlate is unchanged here, so it was not run.

## Cost on the frame's path

| where | before | now |
|---|---|---|
| `release_later` (every release and card mark) | a lock and an `Arc` push into **each open list**, about 600 | the same, into **each list that has recorded** and not been submitted, plus each queue with work pending |
| submission | `retain` over about 600 per list submitted | `retain` over the holders |
| every list call from slot 11 | direct | two extra jumps and one byte compare (thunk, then fast path) |
| a list's first call after creation or reset | none | a lock, one push, a framed call (once per recording) |
| memory | none | 245 thunks of 24 bytes and 245 words, once |

- The extra cost on each list call was not measured. Estimate: about a nanosecond or two a call, so tens of
  microseconds a frame at tens of thousands of list calls.
- Each held `Arc` per idle list is gone: run 21b's 32,500 × 600.

## What to read in the next run

- **`gfx: resources released at a fence`:** present, and close to `gfx: resources held for release at a fence`,
  lagging by what is in flight.
- **`gfx: card marks passed`:** present, close to `gfx: card marks made`.
- **The gauge, renamed:** `gfx: lists holding releases (recorded since made or reset, not yet submitted: ...)`.
  Expect the lists recording at once (tens), not about 600.
- **stream:** its tile runs come back (the bytes waiting on a mark fall), and `oldest_unpassed_mark_secs` stays
  under a few frames.
- **If a list call stops:** a stop naming a slot from 11 up means the thunk reached an entry's stop, as before.
- **Device removal:** watch for a removal, or a debug-layer "resource deleted while still in use". See the next
  section for the one known exposure.

## Known exposure: the list the game runs twice (not fixed)

- `queue_execute` counts `gfx: lists executed again without a reset since their last execute` (gate6q: the game
  runs one closed list again once a frame without a reset).
- A submission takes a list out of the holders, as before this change. Between its two runs it holds nothing.
- **Before:** harmless, since nothing was ever released.
- **Now:** releases happen. A resource that list recorded, released by gfx between its runs (a dropped streamed
  texture, a replaced home), would be gone at the second run.
- On the console the game fences its own releases, so the game's own resources should not be at risk. gfx's own
  releases (stream, mem, rt) are not fenced by the game.
- **Not fixed blind.** Keeping a submitted list a holder until its reset would strand every release behind a list
  the game submits once and then leaves idle, the same fault again.
- **Read in the next run:** that counter (which list, from its log line), and any removal or use-after-free naming a
  resource after its first run. If it shows, the class fix is to keep that list's holds per run: a re-submitted
  list's releases go to the queue at each run.
