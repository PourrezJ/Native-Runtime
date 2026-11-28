# Lane D: shader contracts (every program's expectations of what is bound)

Rows: 25985 programs. MATCH means the expectation is stated in the bind file as static `view`/`table` lines that gfx (lane C) checks at first use against what is bound; UNKNOWN means part of it cannot be stated statically (listed, with reasons, in `d-dynamic.tsv`; bounded at run time by lane G's checks). MISMATCH would be a program whose bind lines contradict its code; none can arise by construction, since both come from the same trace.

| rows | stated statically (MATCH on paper) | UNKNOWN (not static) | not traced | MISMATCH |
|---|---|---|---|---|
| 25985 | 4939 | 21046 | 0 | 0 |

## Why not static (programs; one program can have several)

| reason | programs |
|---|---|
| buffer reach computed | 21003 |
| heap pick by data | 17671 |
| memory-directory read | 94 |

## Evidence

- Expectations: `crates/xlate/src/census.rs` (`contract`, `uses`), from `resource::track`, the trace translation uses.
- The bind lines: `cache::make` appends `census::contract` to every `.bind` (`.dxil`, `.qm`, `.tc`); test `a_forced_miss_made_in_process_draws_as_the_pc_compile` reads them back.
- What we give: gfx's check of each `view`/`table` line against the bound view (lane C, its contracts\c.md).
- Totals by stage and access form: `scratch/port/SHADER-EXPECTATIONS.md`.
- The mesh pair and packed forms (`meshpairs/`, `dxil/<mesh key>` from meshfit) carry the same lines, the pixel half its own program's.
- Per-site lines for every program (`use` and `bind` rows, the census itself): `contracts/d-census.tsv.gz`; `xlate census <rpf> <out.tsv>` remakes it.
- Programs with no name in the census (96) have none in the cache index either.
