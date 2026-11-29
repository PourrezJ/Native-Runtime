CARD RUN WANTED 696839a: one run of this worktree with `VICTORY_LAYOUTS` unset, and one with `VICTORY_LAYOUTS=1`.
- Off: 1047 and 1417 should be 0, as in run 13, and 1334 at run 11's rate (the game's own, about 2 a world present).
- On: read the 1334 rows; the counter `gfx layouts: fix-ups sent before a list behind a queue wait on a texture subresource only its own queue ever touched` (ONE_QUEUE); and the 24 lines "gfx: a texture barrier with DIRECT_QUEUE_GENERIC_READ on ...", which give both halves of the game's own class with their lists.
- Each tsv row is a class: its list's name is readable only in that class's first three `d3d12 ERROR 1334` log lines.

# Lane S, round 3c: the switch split; the 1334 class of the game's own

No open question. **Branch `lane3/s-split`** from orch a4821c3. One commit, `696839a`; orch has not moved
since. Each statement is marked **[verified]** or **[inferred]**.

## Your question first: run 13's 52 against run 11's 30
**The same class, on game lists, not fix-up lists** **[verified, the logs' full lines]**:
- **run 13 (model on):** one row, 1334 ×52. Its three readable lines: "sent SHADER_RESOURCE, held
  DIRECT_QUEUE_GENERIC_READ" on 'game list 75 type 0' twice and 'cut list 24 type 0'.
  - 1 fix-up list was sent in the whole run (2 subresources). 6,228 were withheld.
  - There is no 1334 on a fix-up list.
- **run 11 (model off):** 28 of that class ('cut list 64' twice, 'game list 66'), plus one pair
  RT/SR ×1 + ×1 on another texture.
- **By rate it is the same:**
  - run 13: 52 over world presents 2215-2240, 2.0 a present;
  - run 11: 28 over 2144-2158, 1.9 a present.
  - Run 13 stayed in the world longer, so its count is higher.
- **So the model does not add to this class. It does not remove it either**, because each of these
  lists is behind a queue wait, and the model sends no fix-up there. Part (2) is the fix.
- **The crash** at `game_scarlett_master.exe+0x23cf683` ends run 11 (model off), run 13 and s-on
  alike, so it is not the model's **[verified, the three logs]**.

## (1) The switch split: which code each switch covers
Each switch is read once per process. "Off" restores orch before round 3 for that part
**[verified by reading; WARP below]**.

**`VICTORY_UNDEFINED_SYNC=0`** turns off error 1417's fix, which is **on by default**.
- `gfx::undefined_synced()` (lib.rs), used in one place: `list_enhanced_barriers`, the arm for a
  side with no access in the undefined layout.
- On: that side keeps no access and takes SYNC_ALL (counted `UNDEFINED_SYNCED`).
- Off: it keeps sync NONE (counted `NO_ACCESS_KEPT`), as before.

**`VICTORY_READ_CARRY=0`** turns off error 1047's fix, which is **on by default**.
- `states::read_carry()` (states.rs), used in two places:
  - **`states::close`:** a buffer a list only read (not moved, not written, in a read state) is
    not returned to COMMON at the close, and the list's read and needs-COMMON sets are recorded
    (`CARRY`). Off: every buffer used goes back to COMMON, as before.
  - **`sched::run`:** `states::joins` starts a new ExecuteCommandLists before a list that needs
    COMMON on a buffer an earlier list in the batch left read. Off: no split.
- The two halves are one switch on purpose. Without the split, a buffer left read meets the next
  list's write in the same ExecuteCommandLists: error 538 (`states_on_homes` case 4).

**`VICTORY_LAYOUTS=1`** turns on the texture layout model (1334), which stays **off by default**.
Everything else from rounds 3 and 3b is under it, as in 5bf6c6b:
- `layouts::made`, `begin`, `note`, `at`, `submitted`, `waited`, `fixup`, `executed`;
- the order lock in `sched::run`, the present and the read-backs;
- `own_move` (the present, stream's read-backs);
- slot 26's legacy texture transitions sent as enhanced;
- slot 27 textures made with CreateCommittedResource3 in their layout;
- the new `layout_of_state` arms;
- slot 146's `note` rewrites and splits, with the record-time `pre(o).layout` store when off;
- `texture_layout` and the contract's `layout_ok` reading the model.
- `VICTORY_LAYOUT_FIXUPS=0` stays a sub-switch with the model on: no fix-ups or moves.

## (2) The 1334 class of the game's own: SHADER_RESOURCE sent, DIRECT_QUEUE_GENERIC_READ held
**The texture** **[verified, s-on's fix-up lines]**: 2560×1440, format 19 (R32G8X24_TYPELESS:
depth with stencil, two planes), flags 0x2 (depth).

**Its two halves:**
- **Half 1** (verified in that the layer holds 19): a barrier of the game's moves the texture into
  layout 19, DIRECT_QUEUE_GENERIC_READ. gfx passes the console's layouts 0-30 through unchanged
  (`console_layout`), so the 19 is the game's own **[verified, code]**. Which list sends it is not
  in any log.
- **Half 2** **[verified, logs]**: a later list of the direct queue names SHADER_RESOURCE as its
  before:
  - 'game list 75' and 'cut list 24' (run 13);
  - 'cut list 64' and 'game list 66' (run 11);
  - 'game list 54' and 'game list 12' (s-on).
- The console checks neither half, so it accepts both.
- **The diag added in 696839a names both halves on the next run:** the first 24 of the game's
  barriers into or out of DIRECT_QUEUE_GENERIC_READ, each with its texture (size, format, flags),
  the game's and the sent layouts, the subresources and the list (counter `DQ_READ`).

**Why the model sent no fix-up for them:**
- In s-on, before 'game list 80', 'game list 74' and 'cut list 28', it did send fix-ups 19→6 on
  both planes, with no error **[verified]**.
- Run 13's and s-on's 1334 lists are behind a queue wait: 'cut list' is a part after a cell wait,
  and 6,228 fix-ups were withheld. Since part 0, a queue behind a wait gets no fix-up, because
  another queue's later list may be checked first.

**The fix, with no guess across queues** (layouts.rs, under `VICTORY_LAYOUTS=1`):
- `QUEUES` records, per subresource, the one queue that has touched it since the texture was made,
  or `MANY` once a second queue has.
- A list behind a wait still gets its fix-up for a subresource when all of these hold:
  - its own queue touched that subresource before, and no other queue ever has;
  - no other queue's touch of it is pending, and it is not "not sure";
  - the move is one the list's own type can make (never on gfx's move queue, which would be a
    second queue).
- The layer checks one queue's lists in that queue's order, whatever the queue waits for. So the
  layout that queue's earlier list left is the one the layer holds before this list.
- **A first touch never takes the rule.** Test (d) showed why. On a direct list's first touch, a
  compute list submitted after it was checked first. In the first build the rule took that case,
  and (d) failed with "Barrier layout(COMMON) ... expected SHADER_RESOURCE".
- Counted: `ONE_QUEUE`.
- **What it cannot see** (a ponytail note in the code) **[inferred]**: a texture that a second queue
  touches for the first time while the first queue's list with such a fix-up is still behind its
  wait. That can happen once per subresource; after it the subresource is `MANY`.
- Whether the card's depth texture is touched by one queue only, the next run's DQ_READ lines and
  ONE_QUEUE count will say **[not proven]**. If compute also reads it, this rule does not apply
  there.

**Test (g)** in `texture_layouts_across_queues_and_own_moves_on_warp`, through the game's slots:
- a direct list moves a texture COMMON → DIRECT_QUEUE_GENERIC_READ;
- then a direct list behind a cell wait the processor opens moves it from SHADER_RESOURCE to
  COMMON, the game's mismatch.
- **Green** **[verified]**: 0 errors; one fix-up sent, counted as ONE_QUEUE; the texture ends in
  COMMON.
- **Red on the present rule** (the same-queue clause off) **[verified]**: `1 errors ["1334:
  ID3D12CommandQueue1::ExecuteCommandLists: Barrier layout(D3D12_BARRIER_LAYOUT_SHADER_RESOURCE),
  ... does not match expected layout (D3D12_BARRIER_LAYOUT_DIRECT_QUEUE_GENERIC_R..."]`, the card's
  row.
- Cases (a)-(f) stay green with the rule.

## Tests
`world`'s 1417 case now runs under `undefined_synced()`; its layout-model line stays under
`VICTORY_LAYOUTS`. `states_on_homes` case 4 runs under `read_carry()`.

## Suite results at 696839a
Run one after another at idle priority, alone on the machine **[verified]**:
- `cargo build --profile diag -p app`: builds.
- **Default environment, three times:** gfx 57 passed ×3, stream 75 passed ×3, mem 39 passed ×3.
- **Each switch off once:**
  - gfx with `VICTORY_READ_CARRY=0`: 57 passed;
  - gfx with `VICTORY_UNDEFINED_SYNC=0`: 57 passed;
  - gfx with `VICTORY_LAYOUTS=0`: 57 passed.
- **`VICTORY_LAYOUTS=1`:** stream 75 passed.
