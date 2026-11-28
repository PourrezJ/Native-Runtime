# Contracts: the leading priority for every lane (owner's order, 2026-11-28)

The owner, after about twenty runs that each died at the world's door on a different fault:
"A contract check at every draw ... is the leading priority for all lanes ... don't apply this to
just the shaders. You need to look at literally everything ... What if I load into the game and I
interact with an object and the game suddenly breaks? What if I interact with the save ... a menu
... the map ... Your playground is the full game."

## What a contract is
For every point where the game meets our code, two things written down and compared:
1. **What the game expects**, taken from the game itself: the exe (what it passes, what it reads
   back, which results it checks and what it does on each), the shaders and their bind files, the
   asset files' own headers and tables, and the reference run's log.
2. **What we give**: the answer our crate returns, the state it leaves, the bytes it writes.

A mismatch is a defect found on paper or in a unit test, before a game run meets it.

## Scope: the whole game, not the fault of the day
Every row of lane X's static census (`scratch\port\exe\answers\static-calls.tsv`: 856 callables,
636 imports and 220 interface slots) gets a contract, and so does every data format we read or
write for the game. By area:
- **Graphics (C):** every device, list, queue, resource, fence, heap and swap-chain slot: argument
  shapes the game uses, Direct3D 12 rules that apply (PC-LEGALITY-OURS.md), state before and after.
  Every draw, dispatch and mesh dispatch: the program's bind file against what is bound.
- **Shaders (D, G, H, F):** every program: each resource it touches, its kind, size, the largest
  offset, data-computed offsets and their bounds, heap index ranges, loop bounds, outputs, wave
  width; ray-tracing structures and walks.
- **Streaming and assets (E):** every DirectStorage call and status, every archive entry kind,
  every texture layout and format, every mesh, animation, audio and video container the game
  opens: what the header promises against what we decode; read-backs and write-backs.
- **Memory (B):** every allocation class, protection, mapping and address the game asks for; what
  it assumes about addresses, alignment, zero fill, what survives a free; budgets it reads.
- **Runtime and system (A):** every runtime interface slot (save, user, store, package, input,
  display, network, threads, time, task queues, async blocks, app lifecycle): arguments, results,
  callbacks and their order, what the game does on each result. Menus, the map, the save and
  load flows, pause and resume, controller connect and disconnect are flows of these calls.
- **Audio (A, E):** every audio call and stream format.
- **The exe (X, and the orchestrator):** supplies expectation (1) for every row, from the code.

## How it is checked
- **On paper first:** one table per lane, `scratch\port\contracts\<lane>.md` (or .tsv): one row per
  call or format: what the game expects, what we give, the evidence for each (exe address under
  scratch only, file, test name), and a status: MATCH / MISMATCH / UNKNOWN. Unknown rows are the
  queue. Count the rows: the totals go at the top of the file.
- **In code, diagnostic builds only:** a check at the call that compares the live arguments, the
  answer and the bound state with the contract. It runs the first time each distinct site and
  shape is seen and is cached after (the owner: "do it for the first few times", never every
  call); one log line per mismatch naming the site, what was expected and what was found; a
  counter per kind; never a stop. It is compiled out or switched off in release: no frame cost.
- **In unit tests:** each contract has a test that breaks it on purpose and requires the mismatch
  to be named.

## Order of work
1. The door and the first minutes of play (DOOR.md's list), because that is where runs die now.
2. Then by reach: what a player touches in the first hour (movement, camera, menus, the map,
   saving and loading, entering vehicles and interiors, cutscenes, audio), then everything else
   in the census.
3. A row found MISMATCH is fixed by class at the one place all such calls pass, with its test.

No game runs are needed for any of this, and none will be started until the owner says so.
Report to the orchestrator: your table's path and its totals (rows, match, mismatch, unknown),
then each batch of fixes ready to merge.
