# Is control flow uniform at the wave ops of lane H's 54 group-form programs? (lane X, X-678)

**Source.** The programs' own console listings (`C:\Claude\tools\gdkx\2026.10\dumps\<container hash>.lst`), listed in lane H's `grp-list.tsv`. All 54 are wave64 compute programs.

**How it was done.** `work/wavflow.py` writes `work/wavflow.tsv` (one row per site) and `work/wavflow-summary.tsv` (one row per program). It follows the exec mask in program order:
- **Narrowing:** `s_and_saveexec`, `v_cmpx`, `s_and` / `s_andn2` on exec.
- **Else side:** `s_xor` / `s_andn2 exec, saved, exec`.
- **Restore:** `s_mov exec, saved`, `s_or exec, exec, saved`.
- **Not counted as divergence:** the compiler's whole-wave frames (`s_or_saveexec …, -1`).

At each cross-lane instruction, every enclosing narrowing is classed:
- **open if:** a later restore brings those lanes back;
- **exit:** no restore ever does, so the lanes have returned for good;
- **loop:** the site is inside a loop whose exit masks exec.

**Sites set aside as compiler-made:**
- `v_readfirstlane` that feeds a resource load or a waterfall loop;
- the per-wave atomic combiner (mbcnt / bcnt / DPP followed by one atomic).

Both are valid under any wave split, and the PC does its own.

**Wave ops** are DPP, permlane, `ds_swizzle` / `ds_bpermute`, `v_readlane` with a register lane, mbcnt, and exec bit counts.

**`v_readfirstlane` is counted on its own.** It is either the compiler moving a value it proved uniform (most of them: they feed scalar arithmetic) or an HLSL `WaveReadLaneFirst`. The listing cannot tell the two apart.

## Result
| Verdict | Programs |
|---|---|
| No wave ops | 3: b5229f3137c3be78, 7d659ddf06e9a81f, c0f06e5ae9e787d2 |
| No wave ops; only `readfirstlane`, some inside ifs | 11: dfced3ba02bdc444, 6cea187e27d6228a, 47f178abce6f7456, 3ffaa462f0c332ff, 7f6c5cb9eacec888, 6cd70803a6e57721, e45ff797ef5c5da8, a5025360dc00e665, 92ec2a8f77a63f6f, 530d16f0ecbaa4e7, 11927cec0fb9618a |
| **Every wave op in uniform flow** (early exits only) | 9: ddc1419c4a49744f, 395a8582c3f91aef, 69dae1b509f57a45, 5e9604fd081c7b43, f9cd7928b98da020, 6818e423add5e94c, 9f41a95930afc823, d499116801126c8d, 85932892ed689654 (the last two also have `readfirstlane` inside ifs) |
| **Some wave ops inside an if** | 31: the rest, including all three approximate ones |

No wave op sits in a divergent loop.

- **The three approximate programs:**
  - **b34fec11ecc2a6ad (Sprite)** and **5db160cbd6a1758e (lightAtlas Trail):** all 24 DPP / permlane / swizzle sites are inside data-dependent ifs.
  - **ed58093d16aa7114 (ProjDecalResolve_Scalarized):** 13 of its 31 swizzle sites are uniform and 18 are inside ifs.
- **Mostly uniform:**
  - f8b9ac6333aa97fe, d4b53479c52b81f7, 9d1b6783e781b4fd: 46 of 52 uniform.
  - 157ffa78f7b31ef9, f5406c354bd70ed8: 14 of 17.
  - 20599579287fef13: 17 of 23.
  - 15a79f62d17142d2: 31 of 37.
  - 401ab2e37c51c0bc: 160 of 540.
  - d1b9ac48aa4fe82f: 60 of 314.
- **Every site inside an if:** 47d519f0dbf3371e (314 sites), and the 961580fa4952b299 / eec57c8c9d1a96ef / 18b40054d21c02ef family.

**What "inside an if" means here.** The compiler used an exec-masked branch, so it could not prove the condition uniform. Spot check, 961580fa4952b299: its reductions sit under `v_cmpx_lt_f32` of two per-thread values, inside an early-out on texel ≠ −1, so they really are divergent. A condition the game always makes uniform would still be listed here. A run-time ballot is the only way to tell those apart.

**What this means for the group form:**
- **The 9 uniform programs are exact.** The early exits are made exact by widening: keep the exited threads alive as inactive lanes holding the operation's identity, the same thing the console does with `InitializeDeadLanes` (dictionary §1).
- **The 31 with sites inside ifs need the widening to run the if-region as well.** Every thread takes part in the reduction, and the lanes whose condition is false contribute the identity. That is still exactly the console's result: the console also reduces only over the lanes that are active.
- **The real limit is a barrier.** One may not sit inside an if whose condition differs between the two 32-lane halves. The engine's widening, which turns the branch into predication over the whole group, is what removes that limit.
- Unresolved exec restores: 0 in every program except 7d375fe8b0d949d6 (8). Its per-site table should be read by hand before relying on it.
