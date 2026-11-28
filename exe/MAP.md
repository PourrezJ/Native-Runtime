# Whole-exe subsystem map, by script (lane X, 2026-11-27; ledger X-520)

- **Script:** `work\map.py`. It runs in 25 s.
- **Outputs:**
  - `work\map.tsv`: one row per function, with subsystem, how it was assigned, round, boundary distance, and whether it touches a re-meant global.
  - `work\map-summary.txt`: the table below.
- **Input:** `work\rtti-all.tsv`, every RTTI vtable (`work\rtti-all.py`).

## What was counted
- **Functions:** 298,742 = the .pdata entries, with chained unwind fragments folded into their parent.
  - Ghidra counts 361,367. The extra 62,625 are leaf functions with no .pdata entry, thunks and split pieces. They are not in this map.
- **Edges:** 1,032,238 direct caller → callee pairs, from every `call` and tail `jmp` to another function's start (`work\cg\calls.txt`, `jmps.txt`).
  - **Virtual calls are not edges.** Their targets are only joined through vtable siblings (below).
- **Seeds (1,450 functions = 579 read + 728 by import or forwarder + 143 RTTI; the 261 forwarder callers are inside the 728 and the 579, not added again):**
  - 579 functions I decompiled for an answer, labelled by the request they belong to;
  - 728 that call a non-C-runtime import, labelled by the import's DLL (BOUNDARY.tsv);
  - the 261 XGameRuntime forwarder callers;
  - 143 methods of the 98 RTTI vtables. **Only 98 vtables carry RTTI.** They are the linked-in Xbox Live services library and std types; the game itself is built without RTTI. So class names give almost nothing.
- **Spreading:** at most 3 rounds.
  - **Down first:** a function takes the subsystem that ≥ 60 % of its classified callers and vtable siblings agree on. Vtable siblings are the 14,959 runs of ≥ 3 consecutive relocated .rdata pointers to function starts.
  - **Then up:** a caller takes a specific subsystem from callees that at most 30 functions use, and that are not import thunks.
  - **Generic subsystems never spread upward,** because everything calls them: threads/sync, system/other, memory and files.
  - A trial with 8 rounds flooded: "system services" grew to 62,607 functions. 3 rounds is the honest limit of this method.
- **Boundary distance:** how many direct calls it takes to reach a function that calls a non-C-runtime import or a runtime forwarder. 0 means it calls one itself.
- **Re-meant globals:** the 16 global ranges in SURPRISE.md. 223 functions here; SURPRISE.md counts 241 because fragments are not folded there.

## Result

| subsystem | functions | read | seeded by import | RTTI | round 1 | round 2 | round 3 | boundary ≤0 | ≤1 | ≤2 | ≤3 | touch re-meant globals |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| graphics | 4,643 | 103 | 16 | 0 | 372 | 1,021 | 3,131 | 28 | 1,489 | 2,782 | 3,635 | 92 |
| files | 4,043 | 0 | 225 | 0 | 588 | 1,224 | 2,006 | 225 | 894 | 1,661 | 2,334 | 5 |
| system services (XGameRuntime) | 3,539 | 359 | 0 | 0 | 379 | 783 | 2,018 | 252 | 1,247 | 2,303 | 2,893 | 8 |
| threads/sync | 3,365 | 0 | 199 | 0 | 499 | 967 | 1,700 | 199 | 851 | 1,728 | 2,351 | 15 |
| network (incl. Xbox Live library) | 2,272 | 0 | 77 | 143 | 261 | 535 | 1,256 | 77 | 708 | 1,356 | 1,861 | 0 |
| system/other imports | 1,975 | 0 | 170 | 0 | 248 | 400 | 1,157 | 170 | 402 | 863 | 1,341 | 2 |
| audio | 912 | 47 | 4 | 0 | 80 | 187 | 594 | 21 | 214 | 528 | 698 | 19 |
| streaming/textures | 738 | 26 | 0 | 0 | 54 | 146 | 512 | 10 | 197 | 380 | 502 | 10 |
| ray tracing | 495 | 2 | 0 | 0 | 25 | 120 | 348 | 0 | 152 | 332 | 435 | 0 |
| shaders/pipelines | 468 | 10 | 0 | 0 | 24 | 67 | 367 | 2 | 108 | 278 | 351 | 0 |
| boot/platform | 429 | 4 | 0 | 0 | 37 | 72 | 316 | 3 | 111 | 238 | 343 | 2 |
| video (Bink) | 373 | 0 | 15 | 0 | 15 | 63 | 280 | 15 | 93 | 212 | 283 | 0 |
| memory | 216 | 28 | 18 | 0 | 53 | 58 | 59 | 20 | 61 | 115 | 151 | 24 |
| media (MF) | 16 | 0 | 4 | 0 | 2 | 4 | 6 | 4 | 10 | 12 | 13 | 0 |
| **assigned, total** | **23,484 (7.9 %)** | 579 | 728 | 143 | 2,637 | 5,647 | 13,750 | 1,026 | | | | 177 |
| unassigned: has callers, none classified in 3 rounds, or callers disagree | 166,265 | | | | | | | 0 | 11,422 | 57,984 | 105,617 | 39 |
| unassigned: no direct caller (virtual or address-taken) | 93,133 | | | | | | | 0 | 9,952 | 27,154 | 72,898 | 3 |
| unassigned: calls only the C runtime | 15,860 | | | | | | | 0 | 14,756 | 15,211 | 15,415 | 4 |
| **all** | **298,742** | | | | | | | **1,026** | **42,667** | **113,137** | **211,121** | **223** |

## What it says
- **Only 7.9 % of the exe can be placed in a subsystem from calls alone,** and most of that only at round 3.
  - **Read the rounds as confidence:** seeds and round 1 are solid; round 3 is a guess.
  - The other 92 % is game logic: it reaches no import within 3 rounds of a classified function, or is reached only through vtables.
- **The boundary is close to everything:**
  - 1,026 functions call a console or OS import directly;
  - 42,667 (14 %) are within 1 call of one;
  - 113,137 (38 %) within 2;
  - 211,121 (71 %) within 3.
  - **So "reaches the boundary" does not separate engine code from platform code.** The import callers are thin wrappers used everywhere.
- **The re-meant globals stay inside the classified subsystems:** 177 of 223 touchers are assigned (graphics 92, memory 24, audio 19, threads 15).
  - **The 46 unassigned touchers are the ones to read next.** Among them are two users of SURPRISE.md's unnamed ring at 0x1475e7510 (0x142474350, 0x1424743c0). List them with `awk -F'\t' '$6=="yes" && $2 ~ /^unassigned/' work/map.tsv`.
- **Limits:**
  - no virtual-call edges beyond vtable siblings;
  - no strings (the game's strings are mostly hashed);
  - RTTI is absent for the game's own classes.
  - A better split of the 259,000 unassigned needs the vtable call sites resolved, which is a type-recovery job, not a call-graph one.
