# Lane S: one resource-state model (Direct3D errors 527, 538, 1047, 1334, 1417)

Worktree `C:\Claude\Victory 30FPS Playable\native-lanes\b-mem`, branch `lane2/s-states`. Rules: `RULES.md` here.

## Why
Every run prints the same Direct3D 12 debug-layer errors at the world's door (25 in the last run, five kinds).
They are refusals by Direct3D itself, so they are real: a refused copy leaves stale bytes, a refused barrier
leaves a texture in the wrong layout. The last run's full texts: `logs\native\gate6w2.d3d-messages.tsv`.

- **538 / 527 (buffers):** a buffer read first (indirect arguments, vertices) and then written (a copy) in one
  list, or our own barrier naming the wrong before-state. The console has no states. Here the game's whole
  memory window is ONE buffer resource (a "home") and many game buffers are windows of it, so one resource is
  asked to be in two states.
- **1334 / 1417 (textures):** a texture's recorded layout is not its real one when a barrier or a use arrives,
  across queues or after compute passes; a barrier with SyncAfter NONE followed by an access in the same
  ExecuteCommandLists.
- **1047:** one buffer written on one queue while another queue uses it.

## The design to build (the previous orchestrator's notes; read the handoff's "DESIGN NOTES for item 3" in full)
1. **Buffers.** Every home buffer rests in GENERIC_READ, set once when the home is made
   (`crates\mem\src\homes.rs`, `resources.rs`; COMMON today). No read then needs a hook. Every WRITE use (copy
   and resolve destinations, a root unordered-access view) goes through one helper that emits
   GENERIC_READ -> the write state before the call and back after it. Game buffer objects with a tracked
   legacy state that are windows of a home map onto that one state. Remove `copied_into`, `copying_into` /
   `copied_back`, `ARGUMENTS_BACK` and the "promotes" guesses once this is in. A write and a read of the same
   home in one draw has no legal state: count it and name it; do not paper over it.
2. **Textures.** One record per subresource of its layout, changed only when a barrier EXECUTES: a per-list
   pending list applied at submit in submission order across queues, never at record time. The first barrier
   of each texture in a list is emitted by us at submit (the usual "pending barriers" technique).
3. **Across queues.** At submit, if a list's resources are in flight on another queue with a conflicting
   access, the submit waits for that queue's fence.
What was tried and does not work is listed in the same handoff section: do not repeat it.

## Facts from the exe and the kit that bound the design
- The game issues enhanced barriers through list slot 146 (`Barrier`, groups of global, texture and buffer
  barriers) and legacy ones through slot 26; its layout, access and sync values are PC-numbered (ledger X-444,
  X-445, X-454, X-455).
- Barrier layout 31 is PRESENT on the console (X-637), not the PC's value 31: the game's state 0x16 is the
  hand-over to present; on PC it maps to COMMON.
- The console's placed-resource creation allocates nothing and initialises nothing (X-651).
- The game's copies: slots 15, 85, 86 (X-463, X-710). ExecuteIndirect: X-446, X-447.
- Check in the console driver (8092) what `Barrier`, `ResourceBarrier`, `CopyBufferRegion` and
  `ExecuteIndirect` do there, and say so in the hand-back.

## Tests owed (software renderer, debug layer on; add GPU-based validation where the suite has it)
- copy, ExecuteIndirect, copy, ExecuteIndirect in one list on a home, both for a tracked game buffer and for
  an untracked one;
- a root UAV write then a vertex read of the same home;
- the game's legacy barrier on a window of a home;
- a texture used by a direct list and a compute list submitted in the other order than recorded;
- the layout-31 hand-over followed by a present and the next frame's first use.
Each test must fail on today's tree with the error it is for (show the red line in the hand-back), then pass.

## Where to start in the code
`legacy_state`, `legacy_transition`, `copied_into`, `copying_into`, `copied_back`, `texture_layout` and the
barrier loops of list slots 146 and 26 in `crates\gfx\src\lib.rs`; `indirect.rs` (ARGUMENTS_BACK);
`crates\mem\src\homes.rs`, `resources.rs`. New module: `crates\gfx\src\states.rs`. Lane W is reworking how
submissions are held and released: your only hook in the submit path is one call (for example
`states::before_execute(&lists)`) right before ExecuteCommandLists; say in the hand-back exactly where it sits.
