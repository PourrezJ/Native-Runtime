# Per-row check of COUNTERPARTS.tsv: the game's calls against our sys answers (lane X, X-671)

`work/cpcheck.py` produces `work/cpcheck.tsv`, one row per method, 161 rows in all. Each row compares:
- the game's argument count from the A-05 forwarders;
- how each caller passes each argument (address of storage, a loaded pointer, a constant, or null), from the caller decompiles `work/sv/*.c`;
- whether a failure reaches a no-return error path (`FUN_1457d1ec0`);
- our function's parameter count, the parameters it writes, and whether it can return a failure.

Flagged rows were then read by hand (`work/cpshow.py` prints a caller). Decompiled arguments can be wrong: Ghidra showed the size passed to bf2346b2 slot 10 as 0, while the disassembly passes the size returned by slot 9. So every flag was settled from the code itself.

## Result
- **All 161 are written**, and the parameter counts match the game's on every row.
- **One answer is wrong: 1b339674 slot 3, XLaunchUri.** Ours (`net::launch_uri`) now returns E_NOT_SUPPORTED. The game's only caller, `FUN_143daed40`, goes to the no-return `FUN_1457d1ec0` on any failure (X-669). **It must return S_OK** and leave the URI alone.
- **The rest of the flags were false alarms:**
  - 1861cf2e slots 3–5 (console id, sandbox id, app device id): (size, buffer, used), as the game passes them.
  - XGameSave create_container and create_update: the provider handle is read, not written.
  - bf2346b2 slot 10: the game passes the size from slot 9, a resized buffer, &used and &info, and stops on failure. Ours succeeds when slot 9's size is SECURITY_INFO and the async has completed.
  - d722b373 slot 16: the buffer is the game's own pointer.
  - The gamertag "fatal" flag: a later, unrelated check.
- **Rows where a failure stops the game.** Ours must never fail on any of these:
  - 01acd177 slots 3 and 20 (user duplicate, check privilege);
  - 073b7dcb slots 9 and 12 (schedule, queue create; ours fails only on a null block or a mode above 2, and the game passes modes 1,1);
  - 0b9d556e slots 6 and 7;
  - 1b339674 slot 3;
  - b09d803c slot 3 (store context);
  - bf2346b2 slots 3, 5, 9 and 10 (UDP port and its result, security size and result).

  Our answers succeed on all of them except 1b339674 slot 3.
- **Not checked by this pass:** whether the values we return are what the game expects (strings, sizes, enum values). Those were done row by row earlier: ANSWERS.tsv, X-666 and X-669.
