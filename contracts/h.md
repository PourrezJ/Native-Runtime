# Contracts, lane H: the 2,734 compute programs (CONTRACTS.md)

**Totals: 27,320 rows (2,734 programs x 10 contract items): MATCH 9,147, MISMATCH 0, UNKNOWN 7,439, not applying 10,734.**

Every UNKNOWN row is one that needs the bound state at the dispatch: the first-use checks (below) answer them in a diagnostic run; none can be settled on paper.

Source: `xlate contract <shaders.rpf> --out contracts\h-compute.tsv` (lane H, xlate/src/bin/xlate.rs): every compute container of the archive, the exe and its libraries, translated as `xlate build` does (wave 32, slot remap, raw views; the x19 cache's marker). One row a program with what the console code expects (its wave, numthreads, LDS from COMPUTE_PGM_RSRC2, every memory access by kind from the IR) and what we give (the translation's wave form, the DXIL thread group, the `.bind` lines). 2,734 of 2,734 translate.

| Contract item | MATCH | MISMATCH | UNKNOWN | not applying | evidence |
|---|---|---|---|---|---|
| Thread group (console numthreads = DXIL group; two-per-lane: half) | 2,734 | 0 | 0 | 0 | `threads` in each .bind against the container's numthreads; the 7 two-per-lane programs at half (wave64_tests card rows, the multidimensional-groups test on the 3080) |
| Wave (console wave on 32-lane host waves, exact form) | 2,734 | 0 | 0 | 0 | forms: console wave32 1569, first form 931, without skips 81, group form 68, without early-outs 28, local waves (idiom), without early-outs 28, without skips, scalars followed 18, two lanes per host lane (last resort) 7, - 4; 0 approximate (WAVE-PROOF.md: kit round trip, 606-program sweep) |
| Group shared memory (console LDS <= Direct3D 12's 32 KiB) | 2,734 | 0 | 0 | 0 | largest console LDS in the set: 32768 bytes; the DXIL validated in the build |
| Resources: every view, sampler and root argument the program reads is bound, of the kind it reads | 0 | 0 | 2,734 | 0 | the .bind lines (root_srv, root_uav, table_uav_write, root_view, user_dwords, samplers) are the program's needs; what gfx binds is known only at the dispatch |
| Bounds: every access inside its view (computed offsets, largest immediate offset against the bound size) | 0 | 0 | 2,734 | 0 | 2,174 programs index buffers by computed offsets; the rest by immediate offsets only (largest per program in the tsv); a view's size is known only at the bind |
| Atomics on buffers and group memory (lowered to DXIL atomics on raw views / groupshared) | 765 | 0 | 0 | 1,949 | 635 programs with buffer or global atomics, 234 with group-memory atomics |
| Atomics on images (the bound view's format takes them: 32-bit integer) | 0 | 0 | 20 | 2,714 | 20 programs; the view format is the game's, seen at the bind |
| Title memory by address (every page named ahead; a read finds its bytes) | 116 | 0 | 0 | 2,618 | memdir.rs named ahead (a689131, 2862d8e) + its WARP test; xlate `loads_off_one_base_read_through_the_directory_on_warp`; the run's fault counter still to read |
| Ray walks (the console's node tests over title memory, reference-checked) | 64 | 0 | 0 | 2,670 | xlate intersect_tests (node tests against the reference); the PC ray-query form is lane F's (SHADERS-NOT-DONE.md section 2) |
| Depth twins (an image write to a twinned depth texture goes to the twin, synced at the meeting points) | 0 | 0 | 1,951 | 783 | 1,951 programs write images; which bound UAV is a twin is known only at the bind (twin.rs) |

## The first-use checks that answer the UNKNOWN rows (diagnostic builds only)
At a compute pipeline's first dispatch with a given set of bound tables (cached by pipeline and binding, never every call; one log line per mismatch, a counter per kind, never a stop):
1. **Resources:** every `.bind` item has its root parameter bound, and every table entry the program reads holds a view of the kind it reads (SRV/UAV/CBV/sampler, buffer or texture, dimension); a null where the program reads one is named.
2. **Bounds:** each bound buffer view covers the program's largest immediate offset; programs with computed offsets get the view's size logged with the pipeline, for the first-hour run to compare.
3. **Image atomics:** the bound UAV's format is R32_UINT/SINT (or R64).
4. **Depth twins:** a UAV on a twinned texture is the twin's (twin.rs), and the texture's recorded layout is the unordered one when the dispatch runs.
5. **Title memory:** the per-second fault counter (memdir) stays 0.
Each check gets a unit test that breaks it on purpose (a missing view, a short buffer, a 16-bit atomic view, a twin in the wrong layout) and requires the mismatch to be named.

The table: `scratch\port\contracts\h-compute.tsv` (2,734 rows, 35 columns).
