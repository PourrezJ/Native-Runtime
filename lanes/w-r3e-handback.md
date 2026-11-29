# Lane W, round 3e: hand-back (the life of a view-heap ring chunk, and a retirement hook for lane I2)

- No code is changed, nothing is pushed, and the game was not run.
- The exe was read through GhidraMCP on 8089 (force_decompile, get_xrefs_to, disassemble_bytes).
- Each statement is marked **[V]** (verified) or **[I]** (inferred). Game addresses stay here; ledger ids X-239, X-248..X-251, X-256, X-715.

## 1. A chunk's life, as gfx can observe it

**The record.** Each chunk has a 0x58-byte record from the pool `FUN_14247ac20`:

| Offset | Holds |
|---|---|
| +0x00 / +0x08 | free-list links |
| +0x10 | the chunk's address (a run of the game's view heap) |
| +0x18 | the token: −1 free, −2 skipped by the pop, else (queue byte << 56 \| 56-bit fence value) |
| +0x20 | users |
| +0x24 | count of takes: +1 at every pop |
| +0x28 | a per-queue tag |
| +0x30 / +0x38 | the context's links |
| +0x40 | the context |
| +0x50 | the frame number at retirement |
| +0x54 bit 0 | "used by a submission" |

- The free list's sentinel is `0x1475df1d8`, its head `[0x1475df1e0]`, and its lock `0x1475df198`.
- The chunk's length is `[0x1475df1cc]`, its last 0x18 bytes a trailer (X-250).
- **[V: `FUN_14005c280`, `FUN_141f75eb0`, `FUN_1424749d0`, `FUN_144da9f80`]**

### Taken: the pool pop `FUN_14005c280(ctx)`
- It is called from two sites, which are mem's call-hooks `mem_chunk_pop_a` (+0x4e9b49c, in `FUN_144e9b480`) and `mem_chunk_pop_b` (+0x50b898c, in `FUN_1450b8970`). There is no other caller. **[V: xrefs]**
- **How it chooses**, under the lock, walking the free list from the oldest:
  - It skips a record whose token is −2.
  - It skips one whose token is a value not yet completed (`FUN_144dad000` false).
  - The first record that is −1 or completed is the candidate. It is taken only once the walk is at the third record or later, counting skipped ones.
  - Taken, it is unlinked, its ctx set (+0x40), +0x24 incremented, its links and +0x50 zeroed. +0x18 is left as it was.
- Nothing taken returns 0. The refill then sleeps 1 ms and tries again under the game's 10 s watchdog (`FUN_1400049b0`, X-715).
- **[V]**

### Released by its context: `FUN_144da9f80(ctx, record)`
- At 0 users it puts the record on the context's "retire" list (ctx+0x12200 tail, the link at record+0x38) and counts it.
- **[V]**

### Retired with a token: three call sites, two functions
- **`FUN_141f75eb0(queue byte, held list, retired list, token)`**, called once, at +0x1f61d8 in `FUN_1401f6130` (from `FUN_1450bb250`, just before that queue's flush `FUN_1450bb280`).
  - For each record of the retired list (linked by +0x38), under the lock, it appends the record to the free list.
  - It sets **+0x18 = −1 if +0x54 bit 0 is clear**: no submission used it, so it can be taken again at once.
  - **Else +0x18 = token**, with +0x28 the queue's tag. +0x50 is the frame number.
  - Then each record of the held list (linked by +0x30) that is not on the free list gets +0x54 |= 1. A chunk a context still holds but a submission has used takes a later token when it is retired.
  - **The token here** is `(wrapper byte +8) << 56 | wrapper+0x28`. Wrapper+0x28 is the value **the game's submit thread last signalled** on that queue. That thread's job (`FUN_142481e90`) does three things in order: ExecuteCommandLists2X (queue +0x118, slot 35); then Signal(job fence = wrapper[2], value) (queue +0x80, slot 16); then it writes that value to wrapper+0x28.
  - **[V: decompiled and disassembled]**
- **`FUN_1424749d0(queue byte, held list, retired list, token)`**, called twice.
  - At +0x607680 in `FUN_140607530`, from `FUN_145335cc0`, just before that queue's flush. The token is `byte << 56 | wrapper+0x30`: the **next** flush's value, the one that flush signals after the lists that used the chunk.
  - At +0x2a4478 in `FUN_1402a42d0`, with queue byte 0. The token is `[0x1475e0ec8]`, which is queue 0's wrapper (0x1475e0e98) + 0x30: the same rule.
  - Every record of the retired list gets +0x18 = token (no −1 path), +0x28 the tag, and +0x50 the frame.
  - The held list gets +0x54 |= 1.
  - **[V]**
- **No composite tokens** (queue bytes 5 to 10) come from these three sites. Their queue bytes are a wrapper's own byte or 0. **[V]**

### Taken again
Only through the pop above, so only when the token is −1 or has completed:
- `FUN_144dad040` (cached at table entry +0x18) then `FUN_144dad090`, which is fence slot 8 GetCompletedValue on table entry +0x10, the wrapper's fence.
- "Completed" is a 56-bit wrapped compare: `(completed − token) & bit 55 == 0`.
- **[V, round 3d]**

### How many can be taken at once
- The pool has [0x14a943914] chunks of [0x14a943910] bytes, from the game's init block. The defaults are 0x20 × 0x40000. Runs show **108 × 256 KiB = 8,192 slots each, 884,736 slots in all** (X-715).
- The pop takes nothing unless the walk reaches a third record. So at most **count − 2 = 106** are taken at once.
- There is no other cap: 0 users is the only release, and the only waits are the pop's sleep and watchdog.
- **[V for the rule; the live count is lane C's]**

### Can a retired chunk still be read by lists in flight?
**Yes**, from retirement until its queue's game fence reaches the token. For each site:

| Site | Token | Read until |
|---|---|---|
| +0x607680 and +0x2a4478 | the next flush's value | the card finishes the flush that holds the lists which used the chunk. That flush has not been handed to the submit thread yet when the chunk is retired. |
| +0x1f61d8 | the value the submit thread last signalled | that submission finishes |

- The game relies on the second row covering every list that used those chunks. That is game logic, the same on the console. **[I that it holds; V for what it is]**
- A record whose token is −1 (used by no submission) is never read by the card. **[V]**
- On ours, the game's queue fence reaches a value only after the card has finished every PC list of that submission (round 3d, §2 row 1). So "token completed" means the same on ours as on the console. **[V]**

## 2. A hook so gfx learns retirement and the value that frees the chunk

Three call-hook lines for `scratch\port\sites\gfx.patches.txt`, in its form (rva from base 0x140000000; FNV-1a 64 of the 5 original bytes). I checked my hashing against `gfx_gate_written` (bytes e8 fe 33 dd fd → ced7ae669f42c656, as listed).

```
# The view-heap ring's chunk retirements (lane W r3e): after each, gfx reads the retired records' chunks and tokens.
gfx_chunk_retire_a 0x1f61d8 5 bb339634756bbb2c call-hook gfx_chunk_retired  # X-715, X-251: FUN_1401f6130's call of FUN_141f75eb0 (bytes e8 d3 fc d7 01)
gfx_chunk_retire_b 0x2a4478 5 3f648c075f455aa0 call-hook gfx_chunk_retired  # X-715, X-251: FUN_1402a42d0's call of FUN_1424749d0 (bytes e8 53 05 1d 02)
gfx_chunk_retire_c 0x607680 5 bc74b1ce0804b408 call-hook gfx_chunk_retired  # X-715, X-251: FUN_140607530's call of FUN_1424749d0 (bytes e8 4b d3 e6 01)
```

- **The calls:** each is a 5-byte `call rel32`. Both targets take four register arguments and no stack arguments, so the call-hook form applies: `fn(returned, rcx = queue byte, rdx = held list, r8 = retired list, r9 = token)`. **[V: disassembly; the four arguments from the decompiles and the caller's register setup]**
- **What the hook does:**
  - Walk r8's records by +0x38 (records are never freed: the pool is fixed). For each, note (chunk = [rec+0x10], token = [rec+0x18], take count = [rec+0x24] as u32).
  - **Read +0x18, not r9:** `FUN_141f75eb0` gives −1 to records no submission used.
  - A token of −1 frees the chunk's host slots at once. Any other frees them when its queue's fence reaches it:
    - fence = the game object at `[[0x1468929d0 + 8·byte] + 0x10]`, gfx's own (its real GetCompletedValue);
    - done when `(completed − (token & 2^56−1)) & 2^55 == 0`;
    - bytes 0 to 4 only, which is all these sites give.
  - Free only if the record's take count is still the one noted. A record taken again since is the pop's: mem's existing pop hooks see it, and that is where it gets new host slots.
- **The race and its fallback:**
  - The hook runs after the game released the pool lock. A pop on another thread can unlink a just-retired record and zero its +0x38, so the walk may end early.
  - A record missed that way keeps its host slots until mem's pop hook sees it taken again. That is never too early, only later.
  - **[I: the race is from the code; whether it happens in a run is not known]**
- **What it gives lane I2:** host slots are freed at the value the console's own pop tests, not at a guess in presents. The pop hooks stay as the backstop.
- The orchestrator must check these lines' bytes, targets and callers on its own reading before they go in, as for `gfx_gate_written`.

## 3. For lane I2 (passed on by the orchestrator)
- **Map host slots at the pop** (mem's hooks, records give +0x10). **Free them at the retirement hook's token**, or at the next pop of the same record if the hook missed it.
- **Never free on a present count.** A retired chunk is read by the card until its token's value, which can be the next flush's.
- **At most 106 chunks are taken at once** (count − 2). Retired, not yet completed chunks add to that: in the worst case all 108 × 8,192 = 884,736 slots are live, which fits the 3080's 1,000,000 with 115,264 to spare for gfx's own. If gfx's own need more than that, holding is the limit, not a fold.
- **Tokens are per queue (byte 0 to 4).** Compare in 56 bits.
