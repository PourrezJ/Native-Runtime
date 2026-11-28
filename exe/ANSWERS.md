# ANSWERS: what the game asks, what it checks, what we answer (lane X)

`ANSWERS.tsv` has one row per call site of a console-only function or console interface method. Each row says how the game judges the answer, and (pass 2) what native answers today. `..\sites\host.accept.txt.after-merge` turns the judged rows into run-time watch sites for lane B's listener (`VICTORY_LISTEN=1`).

## Rows
| group | where the sites come from |
|---|---|
| console import | Every import of xmem, AcpHal, xapu, chad, d3d12_xs, xg_xs, XboxBvhBuilder, XCRDAPI and amd_fidelityfx_loader_xbox. The sites are the callers of each import's one-instruction jump thunk, plus direct calls and calls through a register loaded from the IAT. |
| xgameruntime | Every game forwarder listed in SYSTEM-SLOTS.md, by (interface pair, slot). The sites are the callers of the forwarder. |
| device | Loads of the device pointer [0x148759d00] and its 11 copies (0x1475deff8..0x1475df040), each followed by its first vtable call. |
| list | The direct and compute list call sites of LIST-SLOTS.md (work\ls-calls*.tsv). |
| object | Method calls on console objects the game keeps in globals (work\answers1b.py): an out argument that is a .data address, passed to a maker (DStorageGetFactory, XGCreateTextureComputer, AcpHalCreate, or a device create slot); each load of that global followed by a vtable call. Interface `<maker> @ <global>`. |
| shipped DLL | Imports of console DLLs by the game's own DLLs in the build folder (Bink2Scarlett, XboxBvhBuilder, amd_fidelityfx_upscaler_xbox; work\complete\dllimports.py). The sites are inside those DLLs, so there is no fail site. |

**Not in the table (the run's census covers them):** methods on objects not held in a global: resources, heaps, fences, allocators, pipelines, root signatures and command signatures made per load or per frame; the DirectStorage file, queue and status array; the XG texture computer (its global 0x1475e7798 is never loaded into a vtable call directly). The listener's `calls.tsv` names every table it hands out, so join it on `caller` = `ret`: any (table, slot, caller) it shows that is not a row here is a missing row.

## Columns
- **phase / order:**
  - `start-up` means the site is on the start-up call tree (work\so-all8.txt, START-ORDER.md), and `order` is its line in that tree.
  - `frame` is used for list slots.
  - Everything else is `load or frame`. The listener's `first_frame` will split those.
- **checks on return:** read from the instructions right after the call.
  - `HRESULT sign`: `test eax,eax` followed by js/jns/jl/jge.
  - `null`: `test rax,rax` followed by je/jne.
  - `bool`: `test al,al`.
  - `zero/non-zero`: `test eax,eax` followed by je/jne. The failure side is unknown, because zero may mean success.
  - `value N`: `cmp eax, N`.
  - `stored`, `kept in reg`: the result is used, with no test right away.
  - `ignored`: eax is overwritten before any read.
  - `returned to its caller`, `passed on (jmp)`: the check, if any, is one level up.
- **when the check fails:** the first thing on the failure side.
  - `trap (int3)`: the game's own int3. The crash reporter catches it already; the label names the answer.
  - `returns`, `jumps to X`, `continues`, `other path`.
- **out fields read after:** stack out-arguments (lea'd into rcx/rdx/r8/r9 before the call) that are read within 15 instructions after it.
- **fail site / ok site:** the first address on the failure side and on the success side, for checks whose failure side is known (HRESULT sign, null, bool).
- **ret:** the return address as `game_scarlett_master.exe+0xOFF`. It is the join key with the listener's `caller`.
- **we answer:** the native function that answers, and what it returns when that can be read as a constant: `S_OK / 0`, `E_NOTIMPL`, `false`, `stops (unwritten)`. Otherwise `computed (...)`.
- **verdict:**
  - `accepted`: a constant answer that passes the check, or the result is not checked.
  - `rejected`: a constant answer that takes the failure side. These are the rows to look at first.
  - `unwritten`: nothing answers, so the run stops at the call.
  - `unknown`: a computed answer; the listener's run decides.
  - `... (X: note)`: lane X's judgment from `work\judged.tsv` (native function, check, verdict, note, body hash). The hash is of the answering function's source when judged. If the source changes, the row drops back to `unknown (re-judge ...)`.
  - `unknown (run-judged at its watch site ...)`: the answer depends on the run (a creation, a mapping, an async call's own status). Its fail site is in host.accept where pass 1 found one. Otherwise the listener's `returned` value at its `ret` judges it.

## host.accept.txt
- Line format: `name rva len fnv1a64 watch fail|ok label  # ledger; phase; note`.
  - rva is from the exe base. The hash is FNV-1a 64 over the first instruction's bytes, the same as the other patch files.
  - label: `<table>:<slot>_<method>@ret=game_scarlett_master.exe+0xOFF`, using the listener's table and caller strings.
- A `fail` hit means the game took the branch it takes only when our answer failed its check. Report it as REJECTED, with the call that led there.
- Start-up and load rows only, for now.
- Rename the file to host.accept.txt when the listener (lane/b-mem 15f4de6) is on main.

## Limits
- The checks are read from code, in straight-line program order, without following branches. A check made later (after a store, or in the caller of a forwarder) shows as `stored` or `returned`.
- Device sites are found from loads of the device globals. A device pointer carried in another register or object is missed.
- Verdicts read native as it stands in this checkout (the commit is printed by work\answers2.py). Answers waiting on lane branches show as unwritten until they are merged.

Scripts, in order:
1. `work\answers.py` (pass 1)
2. `work\answers1b.py` (object and shipped-DLL rows)
3. `work\answers2.py` (pass 2; applies `work\judged.tsv`)
4. `work\answers3.py` (the ret column and the sites file)
5. then `python scratch\port\defects.py`
