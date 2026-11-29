COUNT FAMILY DIAG READY 476e22b (F23 FIRST): the card-side read-back of 88's count rows and 89's records is built (F21's 02fb1c9, widened in 476e22b to every buffer home: run21b's records live in a custom heap of PC memory, where the processor's words at the title address are not the card's). SWITCH: VICTORY_WATCH_PROGRAM with the seven keys in F23 (x23 keys; no other change). On paper: no translator word lies inside any program's allocation (the bound is lds_size x 512 = 3,584; the words start at dword 896). The chain's other two LDS users (ClearRaster 48 bytes, WriteRasterClassificationResults 3,300) are bounded the same way. Each exchange syncs twice with a groupshared fence. So F19 closed that path. Run21b's x values are u32(ceil(a float sum near 2^30)), multiples of 128 (0x393CA880, 0x7AB23400, 0x3C827580, 0x7C311080). So the rows held words of about 1e8-1e9, float bits read as counts as in runs 16-18: other data in the rows (stale memory, or another pass's writes there). No fix: not shown. Branch lane3/i2-frame (= lane3/i2-passes at 476e22b), orch d24e8d0 merged; gfx suite ok three times on d1ea3aa (one commit before; watch tests ok on 476e22b; no cargo since: CARD-RUN up). ROW D DIAG READY 944f065 (F21 FIRST, then F22; F20 is the frame-time hand-back you already applied). Row D's records are made in the same frame by the game's shader-binning chain, which runs with ray tracing off: ClearShaderBins, the tracers, then GenerateShaderBinOffsets writes x = umax(ceil(count / s7)) and y += 1 per bin (F12, listings). y = 22 / 1 / 19 says the records were filled this frame or were never cleared. Both point at a word the offsets pass reads, which the watch could not see. NO FIX YET (no class shown). Diag built: the watch's card-side read-back (no new switch: VICTORY_WATCH_PROGRAM now copies card-memory entries on the card). One run, keys in F21. F22: run19's 17,628 MB shared segment = stream's staging 11,968 MiB (187 chunks, never given back: ours, and 12 GB of the machine's commit at the out-of-memory end) + mem's opened game pools ~5,500 (the game's) + ~170. Branch lane3/i2-frame (= lane3/i2-passes at 944f065), orch 85d8f4e merged; gfx suite ok three times on 944f065 at idle priority: 73 passed, 9 ignored. F20 READY fffaa8d (F20 FIRST): "card ms" is not card time. Run18's "card ms 1,390-1,600" adds every queue's submission brackets. The compute queues stand at the game's cell waits in parallel with the direct queue, and those gates are 5,584 of the 10,001 ms. So the waits are not the bulk of the frame. A world frame is 372-795 ms of issuing, the card done 209-356 ms past the present call, then 0.1-1.8 s with nothing issued, while the world was still streaming in. OURS IN MEMORY: stream keeps every 64 MiB staging upload chunk it ever made (173 = 11,072 MiB of PC memory, all of the shared segment's growth), and up to ~2 GB of tile-heap slack. Demotion is not shown either way. Diag built: <run>.worldpasses.tsv, shared-segment gauges each second, the card's own memory logged. One measuring run asked (keys in F20). PRIORITY: my builds ran at NORMAL priority (my idle wrapper did nothing). The last one, ~22:03-22:04, overlapped run 20 (CARD-RUN 22:02:41); its timing there is suspect. The final suite ran at idle (checked). Orch's note that three compilers died of out-of-memory as run 19 ended may be my builds: mine ran from ~21:40 at normal priority with -j 6. Branch lane3/i2-frame (= lane3/i2-passes at fffaa8d). Orch 17c4fab already holds the first F20 commit (a4525c5); the follow-up is 14100f7, five files over orch 9946c32: idle rows name the game's own queue waits and their signalling queue, the file is made anew per process, and mem logs the card's own memory. Orch 9946c32 merged; gfx suite ok three times on fffaa8d at idle priority: 71 passed, 8 ignored; mem's new test ok. A104 READY f1aa121 (F19 FIRST): a console program's LDS accesses are now bounded by its own allocation, never the translator's words after it. CS_CalcRasterClassificationListCounts (wave64, 3,300 bytes, rounded to 3,584) clears 4,096 bytes, and on our 32-lane host the last 512 landed in xlate's own wave64 exchange. XLATE CHANGE: the engine cache must be rebuilt (the source hash changes; x22 with lane I1's merge). Branch lane3/i2-passes, orch cac859b merged; gfx suite ok three times on f1aa121: 70 passed, 8 ignored; xlate lib on WARP: 404 passed, 10 ignored. A104: WRITER FOUND + DIAG READY a5bd351, NO FIX YET (F18 FIRST). The record writer is cascadeshadows_classify:CS_CopyShadowTileCounts (run16 pipeline 89): x = ceil(sum of a per-class count column x a factor), and 104's factor is 1.0. So 0x48AF2000 means the counts it summed held the float 358,656.0. Which input holds it is not in run16's log: one watch run, keys in F18 (watch lines now give a direct dispatch's group counts). Branch lane3/i2-passes, orch b50e2e3 merged; gfx suite ok three times on a5bd351: 67 passed, 8 ignored. RING SIZE READY bfefa2a (F17 FIRST): the host ring has no fixed size. Host chunks grow down from the top of the heap while the persistent slots, twins and gfx's own (from the bottom) leave room, up to the game's 108, and free top chunks go back. Includes 00d8711 (strays) and 8f94f0b (watch test). WARNING: orch 8d96957 "wip lane3/i2-passes" has the new ring.rs with the OLD views.rs (GameTokens has no room()): it does not build alone; take bfefa2a. Branch lane3/i2-passes, orch 8d96957 merged; gfx suite ok three times on bfefa2a: 67 passed, 8 ignored. RETIRE READY 8f94f0b (F16 FIRST): host ring chunks come back by the game's own rule. Site gfx_chunk_retired reads each retired record's chunk, token and takes; the host chunk is given back once that token has completed on its queue's fence (-1: at once), and kept if the game takes the record again. No list holds, no 10 s wait, no time limit. NEEDS two things from you: W's three patch lines, and ONE sites line, fence_table, in a new gfx.sites.txt (F16) (branch lane3/i2-passes, orch 605448b merged; gfx suite ok three times on 8f94f0b: 65 passed, 8 ignored). WORD VIEWS READY 7706c29 (F15 FIRST): runs 11/13 [0xFC000000, 1, 1] = the light probes' counter read through an R8G8B8A8_UNORM view we made for a title structured view of 4-byte elements: a 0xFF byte became 1.0 = 0x3F800000, times N*N/32 = 8 (N = 16). Such views are now typed R32_UINT (VICTORY_WORD_VIEWS_UNORM=1 = old). Includes RING READY 2f0816b (F14) and the watch at 512 words (branch lane3/i2-passes, orch a4821c3 merged; gfx suite ok three times on 7706c29: 61 passed, 8 ignored). RING READY 2f0816b (F14 FIRST): the host view ring no longer folds two live game chunks onto one host chunk. A host chunk is given per game chunk at its first use and taken back only once no list that bound it is left recording or on the card. VICTORY_RING_FOLD=1 = the old fold (branch lane3/i2-passes, orch a4821c3 merged; gfx suite ok three times on 2f0816b: 61 passed, 8 ignored). Not proven to be run10's cause: the stopped chain's own chunk had no live partner in the traces; see F14. RUN9: HYPOTHESIS KILLED + TEST f74d0b8, WATCH WORKS (F13 FIRST). A typed title view and its raw twin cover the same bytes (code and a WARP test). The watch printed 96 lines in run9 (the log is binary: grep -a). Next run: watch the light-probe chain, keys in F13 (branch lane3/i2-passes, orch 15df64d merged; gfx suite ok three times on f74d0b8: 52 passed, 8 ignored). A1: WRITER FOUND + DIAG READY 8478556, NO FIX YET (F12 FIRST). The record writer and its formula are read, but which input is wrong is not proven from the log; the diag VICTORY_WATCH_PROGRAM prints the inputs at the stall (branch lane3/i2-passes, orch 2c248e5 merged; gfx suite ok three times on 8478556: 52 passed, 8 ignored). Run line in F12.

# Lane I2 round 3 hand-back (findings first, newest at the top)

Branch `lane3/i2-passes` from `orch` 5710231. Nothing committed yet. Statements are marked verified (read
here, with where) or inferred.

## F23. The count family is back (run21b): the card-side read-back, the LDS audit, what the values say (committed 476e22b)
- **The stop (verified, run21b.log 58766-58772):**
  - Signal 4465, game list 62.
  - Records 32 bytes apart from +0x4c4dfc30 (class 0): 107 [2057386, 1, 1] at +0x...fc30; 100
    ShadowRenderTiledMisc [960276608, 1, 1] at +0x...fc50 (class 1, the stop). The RT distant-shadow
    traces: 463 [2058499072, 1, 1], 464 [1015182720, 1, 1], 461 [2083590272, 1, 1].
  - In hex: 960276608 = 0x393CA880, 2058499072 = 0x7AB23400, 1015182720 = 0x3C827580, 2083590272 =
    0x7C311080. All four are multiples of 128 (the low 7 bits zero).
  - 89 makes x = u32(ceil(float(sum of the rows) x factor)) (F18). A float near 2^30-2^31 holds only
    multiples of 64-128, so these are float sums of about 1e9-2e9 (verified arithmetic). Fifteen rows of
    tile counts (at most 14,400 in all) cannot sum to that.
  - So the summed words were themselves about 1e8-1e9: other data read as counts, such as fp32 bits
    (0x39xxxxxx is the bits of ~1.8e-4) as in runs 16-18 (inferred).
  - 2057386 (class 0) = 0x1F64AA, far above 14,400 too.
- **LDS, checked on paper (verified, code and listings):**
  - **Rounding:** a program's bound is its console allocation, `lds_bytes()` = rsrc2 lds_size x 512
    (native.rs). 88's listing has lds_size 7, so 3,584 bytes, 896 dwords. The 284 bytes from 3,300 to
    3,584 are the program's on the console too: the hardware allocates and bounds LDS by those granules.
    The translator's words start at dword 896 (`exchange` at s.lds_dwords, then `halves`), so none lies
    inside a program's allocation.
  - **The chain's LDS users (listings, `lds_byte_size`):**
    - CS_ShadowUnifiedClearRaster: 48 bytes (lds_size 1), 16 threads, wave64. A group of 32 or fewer,
      so no exchange; the lanes are in one host wave.
    - CalcRasterClassificationListCounts (88): 3,300, 1,024 threads, wave64.
    - WriteRasterClassificationResults: 3,300, 1,024 threads, wave64, and the same 400 `ds_write2_b32`
      clear as 88.
    - TileClassify, BalanceRTCost, CopyShadowTileCounts and ShadowRenderTiledMisc have no LDS.
    - Every program LDS access goes through the one address check (lower.rs `dword`, bound
      `program_lds_dwords`), so F19's bound covers all three.
    - The translator's own accesses (`wave_base`, `exchange_halves`, the lane read) use their own
      constant places past the bound.
  - **The exchange itself:** `exchange_halves` and the cross-half lane read store, meet, load, and meet
    again before the dwords can be written again. The meeting is `barrier` mode 9 (group sync plus
    groupshared fence; `meeting_mode`), so no write-after-read or stale read between the halves is
    left.
  - Not found on paper: another path into the translator's words. "F19 removed one cause" is the
    reading that fits.
- **What the values point to (inferred):** the rows (88's output at table 1 entry +0x40, one row of 25
  counts per group) held other data when 89 summed them. Either:
  1. 88 did not write those words this frame: rows past its groups, or 88 not finished;
  2. or another pass wrote there after 88: memory the game shares between passes, written by another
     pass on another queue or later in the list, with our order between them not the console's.
  - The read-back tells which. Note that its copy adds a transition to copy source right before the
    watched call (states.rs), which is also a full sync there. If the family disappears with the watch
    on, a missing sync before 89 is the cause.
- **The diag (no new switch): `VICTORY_WATCH_PROGRAM`, now with the card's bytes.**
  - At every use of a watched program, each table entry with a buffer home, in card memory or PC
    memory, is copied by the card into a read-back (at most 64 KiB) right before the call.
  - The stall line: "home in card memory | in PC memory +0x... of <resource>; CARD BYTES before this
    use: [first 512 words]; non-zero words past 512: [index=value ...]". "not copied yet" means the card
    had not reached that use.
  - One kept use per instance. A copy from a read-back heap is skipped, and so is an entry with no
    buffer home (processor words, as before).
  - Commits: 02fb1c9 (F21: card memory) and 476e22b (every buffer home).
  - Test: `watch::tests::the_card_copies_a_card_buffers_bytes_at_the_use_on_warp` (debug layer, no
    error).
- **The run (x23 keys, the run 21b build plus this):**

      VICTORY_WATCH_PROGRAM=81935bbfe65300d1395a73fce03df9a4,05eebfcf064a379005c782334ea2a5e7,0d48bea1b0fd4482aa732c95451c964b,72adc02dfd7d784e2fc8e58d789b3dd3,d697dc71ca013349190230ca8553a6bf,4cd054fb6dd4c0171b9b10f1e5126d0e,66c26c6cbf8787eef15c5926f0bd6f91

  (ClearRaster, TileClassify, BalanceRTCost, 88, 89, WriteRasterClassificationResults, TiledMisc.) At
  the HUGE stall, read the "watched program" lines:
  1. **88:** `groups [x, 1, 1]`, and its row entry (table 1 entry 2) CARD BYTES before it: the memory
     before 88 wrote.
  2. **89:** `table 1 entry 3` word 1 = n, so rows = ceil(n / 1024). Then `table 1 entry 1` CARD BYTES
     before 89: the rows as 89 reads them.
     - Rows of 25 counts: is a word far above 14,400 (fp32 bits, 0x3xxxxxxx), and which row and
       class?
     - If those words are the same as in 88's "before" copy at that row, 88 did not write them (cause
       1: compare the row with 88's x).
     - If they differ from 88's before-copy and are not counts, someone wrote there after 88 (cause 2).
       The homes printed then name the memory, so I can find the other writer by address.
  3. **89's table 0 entry 61** (records) before 89, and 100's records in the census HUGE line: x =
     ceil(the sum).
  - If the run reaches 30 world frames with no HUGE stop, say so: then the watch's sync itself mattered
    (cause 2's order).
- **No fix built:** the cause is not shown, and a guess would be the stopgap the rules forbid.

## F21. Row D (run19): the resolve records' writer, ray tracing off, and the card-side read-back (committed 02fb1c9, merge 944f065)
- **What the card hung on (verified, run19.log 76373-76379 and 53891-53938):**
  - Signal 5229, cut list 238: per-material `CS_RaytracingResolve` dispatches, each indirect, from
    records 32 bytes apart in one buffer: +0x5987f470 ... +0x5987f9b0.
  - Most records are [0, 0, 1]: an empty bin's record as ClearShaderBins writes it. Three are garbage:
    422 prop_batch_dirt_cutout [103638133, 19, 1], 707 standard_cutout_hbb [31345319, 1, 1], and 651
    standard [101163853, 22, 1] (the card stops in 651).
  - Signal 5045: ptfx draws (pipelines 1546/1548, ptfx_VS/PS) DrawIndexed at +0x7a2fcb3c:
    [3249382023, 126, 0, 0, 0]. 3249382023 = 0xC1AD9287 is the bits of the float -21.70. The record
    0x78 bytes later (+0x7a2fcbb4) is [0, 0, 0, 0, 0].
- **Who writes the resolve records (the chain verified from the console listings in F12; its programs in
  run19 matched by key):**
  - 589 shader_binning_utils:CS_ClearShaderBins (576d10e9...): record i = (0, 0, 1) for i < s2; bin
    counts zeroed for i < s8.
  - The tracers add each wave's ray count into its bin: 861 sr_tracing:RaytraceVBuffer_RayBinning
    (c9ba3fca...), 229 ScreenProbes_TraceRays_RayBinning_BVH (cedd4718...), 230
    EvaluateRayRequests_RayBinning (97a2f12b...).
  - 591 CS_GenerateShaderBinOffsets (919fa8da...): for each bin with count c, record r = (dword 0 of its
    116-byte element) >> 22. Then x = umax(x, ceil(c / s7)) and y += 1. No clamp.
  - 590 ClearShaderBinCoordCounts, then a GenerateShaderBins (227 ScreenProbes, 594 Tiled, 296 Alpha,
    289 IrradianceCache, 257 Primary), then the resolves.
- **Does the writer run with ray tracing off? Yes, in the same submission (verified, signal 5229's lists
  in order):**
  - Cut list 184 has 589 ClearShaderBins (three times), the ray-bin clears and offsets, and the
    tracers 852/861.
  - Cut list 223 has 589 again and the shadow traces.
  - Cut list 156 has 591/590/289 and 591/590/257, then resolves.
  - Cut list 238 has 591/590/227, 591/590/594, 591/590/296, then the resolves that hung.
  - VICTORY_RT_OFF=1 removes only our builder (rt/src/lib.rs `at::make`: no structure is built). The
    game's programs all run; the BVH walks find a null root.
- **What the values say (inferred):**
  - y = 22 / 1 / 19 is the number of bins the offsets pass gave those records.
  - Either the record was cleared to (0, 0, 1) this frame and x is the largest ceil(c / s7) of a bin
    whose count word c is not a ray count (stale bytes, or bytes read through a view that does not meet
    the tracer's), as in run8;
  - or the record lies past what 589 cleared (r >= s2: an index from dword 0 >> 22 that is not this
    frame's). Then x and y carry earlier frames' values and old memory: "a record nobody wrote this
    frame".
  - Ray tracing off can feed the second. The 116-byte per-bin elements and the bins the tracers pick
    are made from the structures' instance data, and with no structure the walks hit nothing real.
  - Not shown which. It decides the fix: clear range (s2 against the indices used), or two views of one
    array that do not meet.
- **The ptfx draw (inferred):** a float's bits in an index count. The census reads its buffer as a custom
  heap with CPU pages, so it is PC memory the card reads. Candidate writers are GpuParticleUpdate:CS_DrawBatch
  (2430276f...) and ptx_prerender:ptfx_CS_PreRenderBegin (279b577b...); otherwise the processor writes
  them. Not shown.
- **The diag, built (no new switch): `VICTORY_WATCH_PROGRAM` now reads card memory too.**
  - Every watched entry homed in card memory (mem's `registered_covering`: a buffer, `pc == 0`) is
    copied by the card into a read-back (at most 64 KiB an entry), in the list right before the watched
    call. The copy is moved to a copy source through states.rs as the census does.
  - The stall line prints "home +0x... of <resource>; CARD BYTES before this use:" with the first 512
    words, then every non-zero word past them as index=value (up to 1,024).
  - A region still holding the sentinel 0x5EE05EE0 is "not copied yet: the card had not reached this
    use".
  - Entries in PC memory print the processor's words as before.
  - "home +off" is the offset the census names records by ("at +0x5987f9b0 of its buffer"). So the
    record block is found among the offsets pass's entries.
  - One kept use per instance (program and set of addresses): the binning passes run five times a
    frame on different buffers, and each set is kept.
  - Test (WARP, debug layer, no error): `watch::tests::the_card_copies_a_card_buffers_bytes_at_the_use_on_warp`.
    A card buffer filled by the card is copied at two offsets. The words are the card's, the non-zero
    words past 512 are listed, and an uncopied region reads "not copied yet". The mem lookup is not in
    the test (it needs the game's homes).
  - Cost: none unless a program is watched.
- **The run (x23 keys, same build otherwise):**

      VICTORY_WATCH_PROGRAM=576d10e9c26f868a9ffad6308577f4fc,919fa8da66a6eee03bbca04385f0fc36,2b53e37ab87aec0b30edbfb638810c61,c9ba3fca4be44945f4e11152311c0059,cedd4718c72e757ef9c18237d4fc6dad,0391255f07f197a6ab4983aa2709ee21,2430276f80e661cee9d17d75c3e54faa,279b577bd18a654b5c7851962fca9209

  (589 clear, 591 offsets, 590, 861 and 229 tracers, 651 resolve, ptfx DrawBatch and PreRenderBegin).
  At the next HUGE stall, read the "watched program" lines:
  1. 589's root constants: s2 (records cleared) and s8 (bins cleared). Then 591's: s6, s7 (the divisor)
     and s9 (bins).
  2. 591's entry whose home range holds the HUGE record's "+0x... of its buffer". Its CARD BYTES there
     are the records as the card had them before 591 ran: (0, 0, 1) means cleared.
  3. 591's 116-byte elements (table 0 entry 36): dword 0 >> 22 per bin. A bin naming the HUGE record:
     - if its index >= 589's s2, the record was never cleared (stale);
     - else 591's count word for that bin (its typed +0x20 entry, CARD BYTES) is the huge c = about
       x * s7.
  4. That count against the tracers' entries (861 table 1 entries 11, 15): the same home and offset? If
     not, the views do not meet.
- **No fix built:** none of the two classes is shown, and a guess would be the stopgap the rules forbid.

## F22. Run19's memory: the shared segment's 17.6 GB, and what of it the console does not hold
- **The split (verified: minute lines 2609, 22087 and 59213, with the staging counter on the totals line
  just before each):**

  | at | shared in use | stream's staging chunks (x 64 MiB) | rest | local / budget |
  |---|---|---|---|---|
  | 62.6 s | 11,475 MB | 93 = 5,952 MiB | 5,523 MB | 5,560 / 9,283 |
  | 122.9 s | 15,822 MB | 160 = 10,240 MiB | 5,582 MB | 10,360 / 9,168 |
  | 183.3 s | 17,628 MB | 187 = 11,968 MiB | 5,660 MB | 12,157 / 9,125 |

  - The rest stays at 5.5-5.7 GB while local goes 3 GB over budget. All the growth is stream's staging,
    as in run18 (F20).
- **What the rest is (inferred by the sums; the new gauge settles it):**
  - It is mem's PC pools the card reads: "2 per-frame PC" 3,094 + "3 card results PC" 2,393 = 5,487 MB,
    opened for the card. The remaining ~170 MB is the runtime's and our small read-backs.
  - "4 processor-only PC" (6,269 MB) is not in it (5,487 + 6,269 would be 11.8 GB, twice the rest).
  - Run 20 and later print "mem: card shared segment: PC memory opened for the card MB" each second
    (orch 17c4fab), which names the opened part directly.
- **What of it the console does not hold:**
  - **stream's staging, 11,968 MiB: ours.** The console's card reads the game's bytes where they are,
    and stages nothing.
    - stream makes a 64 MiB upload chunk whenever none has room and never gives one back. That is still
      so at orch 85d8f4e: lane W's round 3i moved staging under its own lock, and no chunk is released
      (`upload_buffer_now`; `reclaim`/`give_spares` free tiles and heaps only).
    - Upload heaps are committed system memory. So at run19's end these are 12 GB of the machine's
      commit, and the process vanished with three compilers dying of out-of-memory in the same second.
      The fix is lane W's file (row B's owner): staging sized by what is in flight, free chunks given
      back, and a run held only by its own uses (the `retire` queue holds every run behind its oldest).
      I can take it if you move it to me.
  - **mem's opened pools, ~5.5 GB: the game's own memory** (its per-frame and card-result pools). The
    console holds the same bytes once; on the PC they are the same pages, opened. They are not ours to
    cut.
- **The card side (frame line, sec 202, as you list it):** stream's tile heaps 6,592 MB against 3,690
  MB of streamed assets is ~2.9 GB with no asset (lane W's row B), and the depth twins are 322 MB (ours).
- **Card ms 1,400-4,200 a frame, gaps of 6.7-14.8 s with 73,000-78,000 card ms:** "card ms" adds all
  queues' brackets, waits included (F20). The world-frame file of a VICTORY_PASS_TIMES run separates
  passes, gates and idle per queue.
  - With local 3 GB over the card's budget and above its 10,240 MB, paging is the first suspect for the
    long gaps (inferred).
  - The per-second "beyond the PC memory opened" gauge rising with them would show memory going to
    system memory; it stays flat if the paging is within the local figure.

## F20. Where a world frame's card time goes (run18), the waits, and what of ours holds memory
### (1) The diag: `<run>.worldpasses.tsv` (committed with fffaa8d; VICTORY_PASS_TIMES=1, diag builds only)
- **What it writes:** for every present whose submissions ran over 100 draws and dispatches, one row per
  interval of each of its lists, on one timeline. Each queue's timestamps are put on the processor's
  counter by that queue's own `GetClockCalibration` at its submit.
  - Columns: present, queue, list, mark, kind, pipeline, programs, start_ms (from the frame's first
    moment), ms, draws, dispatches, groups, cells.
  - kind `pass`: a game pipeline, from its first call to the next pipeline's.
  - kind `gate`: from a cut (slot 74 wait, slot 72 write) to the next call. Its `cells` names each wait
    or write with who writes the cell, e.g. `wait 0x... >= v (written by queue queue 0 type 0 with v')`
    or `(written by the processor)`.
  - kind `idle`: a queue with nothing of the game's on it, between two of its lists in the frame, or
    since its last list of the frame before.
    - Its `cells` name **the game's own queue waits** issued before the list after it (its slot Wait,
      passed at the submit, lib.rs) and the queue that signals each fence: `the game's wait: fence F >= v
      (signalled by queue Q)`.
    - So a gap is either our submit not there yet (no wait named) or the queue waiting for another queue.
  - Per present and queue: `sum:pass`, `sum:gate`, `sum:idle` and `sum:span`; the first three add to
    the fourth. `frame:span` covers all queues, and its `draws` column is the frame's calls.
- **How it is written:**
  - A frame goes to the file once 16 presents have passed it, and the rest at the process's end (host's
    write hooks run only at the exit and at a stop: listen.rs, lib.rs). Nothing is held for the whole run.
  - The process's first write makes the file anew, so an old file of the same run name is not appended to.
  - Frames of 100 calls or fewer write no rows. Their lists' ends are still kept, so the next frame's
    idle is right.
- **Where:**
  - New module crates/gfx/src/worldpasses.rs.
  - passes.rs: Sub carries its present, clock and the game's waits; Rec carries the gates' cells;
    report() hands each done submission over.
  - lib.rs, call sites only: the submit's wait loop names each wait; queue_signal notes the fence's
    signalling queue (only with VICTORY_PASS_TIMES; otherwise one switch read).
  - sched.rs (lane W's): one call in `wait` and one in `write` name the gate's cell. These are call-site
    lines; the cut is unchanged, and `write` now uses cut's result.
  - `sched::writer(at)` answers who writes a cell (try-lock).
- **Test (WARP, gfx suite):** `a_world_frame_is_accounted_to_passes_gates_and_idle_on_warp`.
  - Two submissions on one queue. The first is cut at a wait on cell 0x1000; the second comes after a
    game queue wait.
  - The rows are pass 201, gate (`wait 0x1000 >= 5 (written by no cell)`), pass 202, idle (naming the
    game's wait), pass 203.
  - pass + gate + idle = span within 0.01 ms, and frame:span = the queue's span.
- **Cost:** none with the switch off. With it on: one calibration call a submission, and rows for 16
  frames held.

### (2) Run18: the waits are not the bulk; which fence they wait for
- **The gates are the compute queues' (verified, run18.log "pass time:" lines from 36275):**
  - Every slow compute submission (queues 1-4, type 2: one list each, 7-64 passes) has 79-100% of its
    span in gates. These are sums of its 8 longest intervals, so they are a floor. Examples: 317 ms
    with 286 ms of gates; 335/325; 194/194; 316/315; 343/342; 299/298; the lowest 105/83, 124/105,
    153/133.
  - Every slow direct submission (queue 0, 26-31 lists, 942-1,693 passes) has 0-12 ms of gates.
  - passes.tsv: gates 5,584.1 ms of 10,001.1 in 2,467 intervals (longest 342 ms). So passes are
    4,417 ms over the whole run, loading included. Frames 2242-2246 alone take ~5.6 s of wall time
    (verified bound: the card's passes cannot fill the world frames).
- **What they wait for (verified, code and run18's first-32 wait lines):**
  - They wait for the game's cells: the pass objects' u64 slots (X-439, X-441, X-470) that another
    queue's slot 72 writes, with first sight sometimes before any list wrote them (the frame gate, X-442).
    Logged waits: compute queues 1-4 wait for cells 0x...fe00 to 0x...ffc8 and 0x...1110078; the
    direct queue waits for 0x...fe18.
  - **Never stream's copy queue on the card:** gfx's queue Waits are sched.rs's cells, layouts.rs's
    moves, and the game's own queue Waits on its own fences, passed at the submit (lib.rs, the vtable
    form). Searched both `.Wait(` and `Wait)(`. Stream's own Waits are in its read-back and its tests.
  - **Stream on the processor, not settled:** the per-second line shows game-side waits on stream's
    wire lock. In world seconds: sec 114 held 628 ms, waited 3,614 ms; sec 115 held 794 ms, waited
    7,291 ms (microseconds summed over threads). It is as high in loading seconds of 33 ms frames
    (sec 100-103: waited 5.3-8.2 s). The line does not say whose threads wait, so whether it is in the
    issuing time is open. The call-costs run below lists it if game entries wait there.
- **Both halves:**
  - The console: an async-compute list stops at WAIT_REG_MEM64 until the graphics list's RELEASE_MEM
    writes the frame number. The compute pipe stands idle while graphics runs, and this costs the frame
    nothing.
  - Ours: the same pair as a queue Wait / queue Signal on the cell's fence. The compute queue stands on
    the card with no processor involved (sched.rs).
  - meter::card adds those standing brackets to the direct queue's, so "card ms" counts the wait beside
    the work it waits for. That number is not card busy time.
- **The one gate that can be ours:** a cell the processor writes (the frame gate) opens only when gfx
  sees the write: at the writer hook or the game's next submit or signal (`cpu_cells`). If the hook is
  late, the card waits for our processor side. The new file names such gates "(written by the
  processor)"; their ms in the run will say whether this costs anything.
- **Where the frame goes (verified, run18.frames.tsv, world frames 2242-2246):**

  | frame | issuing (first call to present call) | card done after the present call | to the next frame's first call |
  |---|---|---|---|
  | 2242 | 795 ms (30 submits) | 209 ms | (2243 began before it) |
  | 2243 | 418 ms (20) | 341 ms | (2244 began before it) |
  | 2244 | 375 ms (21) | 356 ms | **1,805 ms** |
  | 2245 | 372 ms (22) | 326 ms | 115 ms |
  | 2246 | 393 ms (22) | 312 ms | **854 ms** |

  - The direct queue ran two slow submissions a frame: 102-237 ms each, 327-422 ms a pair. The log
    shows only those over 100 ms.
  - So in these frames the game's processor issues for ~370-800 ms, the card finishes ~210-360 ms
    after, and then 0.1-1.8 s pass with nothing issued.
  - **The gaps are not shown to be ours:** these frames ran while the world was still streaming in
    (stream's tile heaps grew 2.2 to 5.5 GB over them, "1 static assets card copies" 1.3 to 3.6 GB).
    So the gaps may be the game's own load.
  - In the gap after 2244 (wait lines at 112.7-113.7 s, read whole), the long waits are the game's:
    - 14 worker threads on events made at one site (INFINITE);
    - semaphores of its job system (2 s time-outs);
    - single threads on events made at three other game sites (+0x5b6036b, +0x5b55745 and +0x43c3945,
      one 1.0-1.2 s each).
    - No wait of ours is named there.
  - Our processor time: "ours ms/frame [gfx 1769.11]" at sec 117 (summed over the game's recording
    threads; 1,353-3,296 in secs 111-115). Which entries take it is what `VICTORY_CALL_COSTS=1` lists
    (run18 had it off).
- **The run I ask for (a measuring run of the same build and segment, no speed work):**
  `VICTORY_PASS_TIMES=1 VICTORY_CALL_COSTS=1`, the rest as run 19. **Let it run until "card held by
  stream: tile heaps" is flat for 30 s** (the world loaded) and through at least 10 frames after that.
  - `<run>.worldpasses.tsv`, per world frame: the `frame:span` row, and per queue the four `sum:` rows.
    The direct queue's `sum:pass` is the card's work; its `sum:idle` is the card with nothing to run;
    the idle rows' `cells` say when that was a wait for another queue.
  - Then the `gate` rows "written by the processor", and their ms.
  - In the log: the call-costs lines (15 entries by time) for the seconds of world frames, and "stream:
    wire lock waited".
  - The memory lines, each second: "mem: card shared segment in use MB", "...: PC memory opened for the
    card MB", "... beyond the PC memory opened MB"; and, once at the start, "mem: the card has N MB of
    its own memory".

### (3) Memory: demotion, and what of ours holds memory the console does not
- **Demotion: not shown either way in run18; the shared segment's growth is all stream's staging.**
  - Run18's figures (verified: totals lines at 60.3 s and 121.3 s, and the minute lines 2673 and 38579):

    | at | shared in use | stream's staging chunks (x 64 MiB) | shared minus staging | local in use / budget |
    |---|---|---|---|---|
    | 60 s | 11,589 MB | 94 = 6,016 MiB | 5,573 MB | 5,702 / 9,283 (under) |
    | 121 s | 16,734 MB | 173 = 11,072 MiB | 5,662 MB | 11,294 / 9,166 (2.1 GB over) |

    From 60 to 121 s the shared segment grew 5,145 MB, and the staging grew 5,056 MiB. The rest moved
    89 MB while local went 2.1 GB over its budget.
  - The zero is not proven able to fire: WDDM may keep an evicted allocation in the local figure, and
    then the shared segment cannot show it.
  - The pressure is real: "mem: card budget changes from Windows" went from 41 at 80.6 s to 1,436 at
    121.3 s.
  - Local in use (11,294 MB) is above the card's own memory (10,240 MB for a 3080, from its
    specification; the log now names it: "mem: the card has N MB of its own memory"). If so, at least
    ~1 GB counted local cannot be on the card at once, and Windows pages it per submission (inferred).
  - **Prove or kill, with the new gauges:**
    - "card shared segment beyond the PC memory opened" rising with local over budget, and falling
      under it, is demotion into system memory.
    - Local in use above the logged card memory is paging whatever the shared figure says.
    - Getting under the budget removes both.
  - mem/src/budget.rs: NON_LOCAL is now read each second, not each minute; homes.rs `opened_bytes()`
    sums the opened heaps' buffers. Test `the_shared_segment_splits_into_opened_and_the_rest`.
  - **These gauges run in every build** (one QueryVideoMemoryInfo and a short sum a second, on mem's
    budget thread), not only diag.
- **What of ours holds memory the console does not (sizes at sec 117, the 1,466 ms frame, run18.log
  line 38531, unless named):**
  1. **stream's staging upload chunks: 11,072 MiB of PC memory, never given back (verified, code and
     counter).**
     - `upload_buffer_now` (stream/src/card.rs) makes a 64 MiB UPLOAD buffer, mapped, whenever no chunk
       has room. Nothing removes one from `upload_chunks`: `reclaim` and `give_spares` give back texture
       tiles, window and small-texture heaps, never upload chunks.
     - Runs go back only through `retire`, popped from the front while `r.0 <= done && r.1.passed()`.
       One staging run whose game lists have not passed holds every later run, of tiles and uploads
       alike. That would make the chunks grow (inferred from the code, not measured).
     - A shipped PC game stages through a ring a few frames deep and gives back what it no longer needs.
     - The console holds none of it: the game's bytes are already where its card reads them.
     - These are upload heaps, so they count in the shared segment, not the card's local budget. But they
       are 11 GB of the machine's memory.
     - The class: staging is sized by what is in flight. Free chunks go back, and a run waits only for its
       own uses. Still so at orch 9946c32 (lane W's round 3i moved staging under its own lock; no chunk is
       given back). That is lane stream's file, so I have not touched it; I can take it if you give it to me.
  2. **stream's tile heaps: 5,760 MB, of which up to ~1,990 MB hold no live byte (upper bound,
     inferred).**
     - "1 static assets card copies" is 3,769 MB: stream's `on_card`, the byte lengths of texture levels
       and window tiles on the card. Byte lengths, not tiles, so 64 KiB rounding is inside the 1,990.
     - The window's part (verified counters, totals at 121.3 s): 33,223 window tiles given card memory,
       8,069 back. That is 25,154 live = 1,572 MiB, inside both figures.
     - Texture tile heaps made: 33 (64 MiB each, more for a large request). Small textures placed at
       4 KiB: 27,229.
     - The rest is free tiles inside heaps not wholly free, and the spare kept. Heaps go back only when
       wholly free (`release_empty` keeps one), all spares only over budget (`give_spares`).
     - To measure rather than bound it: a gauge of each `Runs`' `total() - free_now()` (texture tiles,
       window, small) beside the heap sizes. That is in stream's wire.rs, where it reports
       `set_streamed`; it is not done (stream's file).
  3. **gfx: depth twins: 322 MB (verified, ledger).** The console reads its depth directly; this is
     ours (twin.rs).
  4. **Raw view twins (F13): no memory.** They are views over the same bytes (verified then).
  5. **the driver's and runtime's own: 373 MB** ("card in no owner's figure": the pipelines and
     runtime). This is the PC's cost of any game, not a scheme of ours.
  6. **gfx: the view table's heap: 30 MB** (1,000,000 slots at the card's 32 bytes). This is the size of
     the PC's limit, and small.
  7. **Read-back buffers:**
     - Ours in gfx (pass-time pages, progress words, stamps, present's read-back) are PC memory of a few
       MB, diag or per frame.
     - Stream's read-back (readback.rs) makes a buffer per read, sized by the request (Width: total). It
       is not in the log, so its sizes are not known from run18.
- **The game's own (not ours, D1):**
  - the game's resources 4,317 MB: its targets at 3840x2160 (R32G8X24 63 MB x3, many 31 MB 4K targets)
    and 2560x1440 (60 MB x2);
  - stream: textures 351 MB; the game's textures made in place 140 MB; the write-only pool's card
    ranges 279 MB.
  - Their sizes follow the output the game was told. If that is meant to be 4K, they are Series X
    content.
- **What would bring us under the budget, ours only:** the tile-heap slack (up to ~2 GB, measured by
  the gauge above) and the twins (322 MB). At most that takes 11,294 MB to ~9,000, under 9,166. That is
  an upper bound until the slack is measured.

## F19. A104 settled: the classification counts' program wrote into the translator's LDS words; fixed in xlate (committed with f1aa121)
- **F18's questions, from run17's watch lines (verified, run17.log lines 36821-36899):**
  - **Rows against groups: they agree.** 88 (run17 pipeline 90) ran `groups [15, 1, 1]`. Its constant
    buffer (table 1 entry 3, shared with 89 as its table 1 entry 2) has word 1 = 0x3840 = 14,400 tiles
    (160 x 90 in words 2 and 3), and ceil(14,400 / 1,024) = 15 rows.
  - **Addresses: they agree.** 88's table 1 entry 2 and 89's table 1 entry 1 are both "Uav Structured
    of 100" at **0x1fc91df540**, 1,500 bytes (15 rows of 25 words). 89's records (table 0 entry 61, Uav
    Raw) are at 0x1fc2cdfc30, which is +0x4c4dfc30 of the argument buffer.
    - So class c's record is at +0x4c4dfc30 + 32c: 103 reads class 0, 104 class 1, 111 class 7, and the
      RT traces classes 18 to 21. F18's guessed base of +0x4c4dfc10 was off by one class.
  - **Which row holds the float: the watch cannot say.** The words it printed for these card-written
    buffers (counts, records) are all zero, even the records the card read as [x, 1, 1].
    - These buffers are homed in card heaps ("write-only pool resources the card writes, homed in a
      card heap"), so their title addresses hold the game's processor copy, not the card's bytes. The
      watch shows card bytes only for buffers in PC memory.
    - Lesson for the diag: a zero dump of a card-written buffer is not evidence.
- **The cause (verified in code and listing; that it gave these floats: inferred):**
  - 88 is a **wave64** program of 1,024 threads with `lds_byte_size: 3300`. xlate gives it the console
    allocation in 512-byte granules: 7 x 512 = 3,584 bytes, 896 dwords.
  - Because 88 reads lanes across halves (`v_mbcnt_lo/hi`, `s_bcnt1_i32_b64`, `s_ff1_i32_b64`) and the
    host's waves are 32 lanes, **xlate appends words of its own after those 896**: `halves`, the cross-half
    exchange (`2 x group / 64`), tickets and the group form (lower.rs: `s.lds_dwords += ...`).
  - **88's thread 0 clears LDS dwords 0 to 1,023** (4 bases x 256). On the console the writes past
    the 3,584-byte allocation are dropped. On ours they were inside the array, because xlate bounded LDS
    accesses by the array's whole size (`l.s.lds_dwords`, which includes its own words), so **the clear
    zeroed xlate's wave64 exchange**.
  - Each wave's class count goes through that exchange (64-lane ballot and popcount made from two
    32-lane waves), so counts come out as whatever the exchange then holds.
  - That fits every fact: a different class each time, x as other data (floats), many good frames
    first (timing between waves), and the same family in runs 7, 16 and 17.
- **The fix (xlate, the class: every console program's LDS access):**
  - `Shader::program_lds_dwords`, the program's own allocation, is set where a compute program's LDS
    is sized (both compute branches), before the translator appends anything.
  - The LDS address check (`dword` in lower.rs, used by every `ds_read*`/`ds_write*`/atomic/byte and
    half form) compares against it. Places past it: a read gives 0, a write or an atomic is dropped,
    as on the console.
  - The translator's own words are now reached only by its own code. Mesh and legacy-geometry LDS are
    unchanged: their arrays hold no translator words.
  - Cost: none. The compare was already there; only its constant changes.
- **Test (xlate, WARP and disassembly):** `a_wave64_programs_lds_accesses_never_reach_the_translators_words`:
  - A wave64 program of 128 threads with `v_mbcnt` (so the translator keeps words: the array is 133
    dwords) and 512 bytes of LDS, writing and reading inside and past its 128 dwords.
  - Every LDS place of the program's accesses is a constant below 128, or a pick bounded by `icmp ult
    ..., 128`.
  - Mutation check: with the old bound, the test fails with "not the array's 133". Lane G's
    `an_lds_access_past_the_programs_lds_reads_0_and_writes_nothing` still passes.
- **Cache:** a translator change. The source hash in the marker changes, so the engine cache must be
  rebuilt; lane I1's merge already needs x22.
- **What the next run should show:** no garbage-size stop on 103/104/111 or the RT distant-shadow
  traces (461-464 also read garbage x in run16, and ran on). If it comes back in this family, the
  watch dumps will not show the card's bytes. Then I add a card-side read-back of the count rows to
  the diag.

## F18. Run16 (game list 135, pipeline 104 cascadeshadows_rendering:CS_ShadowRenderTiledMisc, [0x48AF2000, 1, 1]): the writer and its formula
- **The chain (verified, run16.log line 59631 and the x21 index):**
  - In signal 3979, game list 94 runs the raster classification, earlier in the same submission than
    list 135: 92 CS_ShadowUnifiedClearRaster, 93 CS_ShadowTileClassify, 87 CS_ShadowTileBalanceRTCost,
    **88 CS_CalcRasterClassificationListCounts**, **89 CS_CopyShadowTileCounts**, then 91
    CS_WriteRasterClassificationResults.
  - The RT variants (CalcRTClassificationListCounts, WriteRTClassificationResults) do not run: RT is off.
  - Game list 135 then reads the records with 103 Tiled Cascades (+0x4c4dfc30, [0, 1, 1]) and 104
    Tiled Misc (+0x4c4dfc50, the stop). Earlier it also reads them with the RT distant-shadow tiled
    traces 461-464 (+0x4c4dfe70 to +0x4c4dfed0). Three of those were HUGE too and ran to their end:
    [45839096], [1553955200] and [1263150208].
  - Records are 32 bytes apart from a base at +0x4c4dfc10, one per class: 103 is class 1, 104 class 2,
    and the RT traces classes 19 to 22.
- **89 CopyShadowTileCounts (console listing 86479bd26f32e0b7427ba8b07fa6404c, read in full;
  verified):** each thread is one class c.
  - rows = (word 1 of its table-1 entry +0x40 constant buffer + 1023) >> 10.
  - count = the sum over rows r of the raw word at row r, byte 4c of table-1 entry +0x20: an untyped
    idxen+offen load, through the twin. As it adds, it writes the running prefix back in place.
  - factor: 1.0, or a constant-buffer float for classes 18 to 24, chosen by bit 6 of word 0.
  - **x = u32(ceil(float(count) x factor))**, stored at byte 32c of the persistent table's entry
    +0x7a0. y and z are 1 from elsewhere. For class 2 the factor is 1.0, so **x is the integer count**.
  - **0x48AF2000 as a count is 1,219,441,280, exactly the bits of 358,656.0f.** Run 7's 0x39550540 at
    the same record is the bits of 0.000203f. So a count word held a float's bits.
- **88 CalcRasterClassificationListCounts (console listing b433fb160fcd27faaf6410392df7bbc1; verified
  as far as read):**
  - It is wave64, 1,024 threads, with 3,300 bytes of LDS.
  - Thread 0 zeroes LDS: 4 x 256 dwords, so 4,096 bytes against the 3,300 declared.
  - For each of 25 classes, each wave takes a 64-lane ballot (`v_cmp_ne` into s[0:1]), counts it with
    `s_bcnt1_i32_b64`, and its first lane (`s_ff1_i32_b64` against `v_mbcnt`) writes the count to LDS
    dword class x 32 + wave.
  - Thread 0 then sums the 16 waves per class, and each group stores one row of 25 counts as raw words
    at table-1 entry +0x40, index = group.
  - So 89's count rows are 88's rows. A float in a row means either a row 88 did not write (rows
    beyond its groups, or bytes another view covers), or a wrong 88 result.
- **Not shown by run16 (checked):**
  - No contract or WENT ON line names 87-93 or 103-105.
  - The traces do not reach these calls: each list keeps its last 256, and game list 94 is longer.
  - These programs were not watched.
- **The diag (committed with this):** watch lines now carry a direct dispatch's group counts. Run with
  (x21 keys; the program keys are unchanged):

      VICTORY_WATCH_PROGRAM=72adc02dfd7d784e2fc8e58d789b3dd3,d697dc71ca013349190230ca8553a6bf,05eebfcf064a379005c782334ea2a5e7,0d48bea1b0fd4482aa732c95451c964b,66c26c6cbf8787eef15c5926f0bd6f91

  (88, 89, 93, 87, 104). What to read in the stall's "watched program" lines:
  1. **89** "table 1 entry 2": word 1 (n). Rows = ceil(n / 1024).
  2. **88** "groups [x, ...]": the rows 88 writes. **If x < rows, 89 sums rows 88 never wrote: stale
     bytes, the floats.** Then the class is "a dispatch of fewer groups than the console's", and I look
     at how that dispatch's size is made.
  3. **89** "table 1 entry 1" against **88** "table 1 entry 2": the same address? Then 89's words:
     rows of 25 (or the view's stride) counts. A float-looking word, and its row and class, says which.
     If the addresses differ, the views do not meet (the class of F12).
  4. **89** "table 0 entry 61" (+0x7a0): the records. Class 2's x is word 8 x 2 = word 16.
  - If rows <= x and the addresses agree but a row holds floats, 88's own result is wrong (its wave64
    ballot and LDS on our wave32 host). Then I take 88 through xlate's group-lanes check.
- **No fix built:** none of the classes is shown yet. A guess at a fix here would be the "stopgap" the
  rules forbid.

## F17. Run15's stop (54 of 54 host chunks live): the ring sized by the heap's room (committed 34b9a60, merge bfefa2a)
- **(1) What run 15 shows (verified, run15.log totals lines; live = given at first use - given back):**

  | When | Given | Given back | Live |
  |---|---|---|---|
  | present 1922, before the world | 984 | 983 | 1 |
  | present 1977, the first world frame (120.9 s) | 1,074 | 1,022 | **52** |
  | present 1980, the stop (161 s) | 1,249 | 1,215 | ~34 |

  - Chunks are retired in the world: about 30 a 5 s, with 1,224 retirements and 1,195 given back by
    161 s. The live count still reaches 54 within each world frame.
  - The stop line said "54 of 54 live, 0 retired not complete (0 coming)". So 54 were truly live: no
    token was pending.
  - Peak lines 1 to 54: the climb from about 3 to 54 runs between log lines 21872 and 32552, the first
    world frame.
- **Slots written per chunk (inferred; the slot map does not count per chunk yet):**
  - "inlined descriptor copies (the game's six sites)" grows about 150,000-180,000 a world frame
    (43,560 at present 1922 to 604,617 at 1980). These copies write ring slots, and they are not all
    of the writes.
  - That is about 20 full chunks a frame. With 2 to 3 frames between a chunk's take and its token, that
    comes to about 50 live. So **live chunks are mostly full**: the context fills a chunk in order
    before it takes the next (X-249).
  - So (3), mapping by slot, would save little and is not built. If the next run's peak shows chunks
    far from full, say so and I build it.
- **(2) The size (the fix):**
  - Host ring chunk h sits at host slots [top - (h + 1) x 8,192, top - h x 8,192), from the top of the
    1,000,000 down.
  - Everything below (persistent slots, twins, gfx's own, null slots) still takes from `next` and checks
    it against `ring_base()`. That is now top - (chunks in the ring) x 8,192.
  - A chunk is added only when every chunk in the ring is live and `next` is below the new boundary
    (`GameTokens::room`). The new count is published first, then `next` is read. The bottom's takes are
    SeqCst `fetch_add` followed by the boundary check, so the two never cross: a Dekker pair.
  - A free chunk at the top goes back (shrink) when it comes free, so the bottom can grow into it.
  - At most 108 (the game's own count, X-715). The game takes at most 106 at once (X-249).
  - What it gives now: 1,000,000 less the bottom's high-water mark. At run 15's stop that was about
    122,600 persistent, plus the twins taken past the spares, plus gfx's own: about 200,000 (inferred:
    `next` is not logged). That leaves about 97 chunks, against the 54 to 60 a world frame needs.
  - If even that is not enough, the stop line says so with the counts. "the host ring cannot grow to N
    chunks: ... reach host slot S" names where the bottom stands.
  - There is still no shared slot and no time limit.
- **(4) Twins of word views (answered; not changed):**
  - A typed R32_UINT word view is read two ways. Typed readers (`buffer_load_format_x` becomes kind-10
    `bufferLoad` on the slot's own view) need a typed view. Raw readers (every untyped access, scalar
    loads, atomics) read the raw twin.
  - One slot for both needs the translator to lower typed loads and stores of 32-bit one-channel formats
    to raw byte accesses at run time, by the facts. That is an xlate change plus a cache bump. D3D12 does
    not define a typed access through a raw view.
  - Live twins at run 15's stop were about 52,000 (80,179 taken, 28,363 back): about 6 chunks' worth. A
    help, not the limit, so not done. Say if you want it as the next step.
- **The oddity, "card ms median" 26,000-28,000 in 10-16 s frames (verified, host/meter.rs and
  stamps.rs):**
  - `meter::card` **adds up** every completed submission's bracket (our timestamp before and after the
    game's lists) across all queues in that frame. A bracket includes time the queue sits at a wait
    inside it.
  - In the world frames the four compute queues each hold one cut list that waits 4 to 8 s for the
    direct queue (the "a submission took" lines). At sec 140: 4,621 + 8,285 + 8,259 + 4,130 = 25,295 ms,
    plus the direct queue's, about 26,700.
  - So it is queue-bracket time summed over parallel queues, not busy card time. The per-frame card
    figure would need the busiest queue's bracket, or the direct queue's alone, to mean frame time.
    That is lane A's meter; not changed here.
- **What to read in the next run:**
  - "host ring grown by a chunk" and "shrunk".
  - The peak lines: now "a new peak of N (C in the ring, at most 108)".
  - No STOP "more live game ring chunks", and no "host ring cannot grow" lines (if there are, they give
    the bottom's slot).
- **Tests (WARP):** `the_ring_grows_by_room_and_shrinks_from_the_top`:
  - grown one at a time;
  - no fourth over the bottom's room, so the take waits for a coming token and gets that chunk;
  - a free top chunk goes back;
  - a free chunk below a live one stays;
  - the lowest free chunk is taken first.

  The other ring and retire tests are unchanged.

## F16. Run14's ring waits: host chunks come back at the game's retirement token (committed 87bb9ba, ddcba0e, 00d8711, 8f94f0b)
- **Why run 14 waited (inferred from its counters; the last count lines of run14.log):** 30,241 holds
  taken against 30,166 let go, and 119 takes that waited.
  - A hold is let go only through a list's submission completing or the list being reset. Lists that
    are executed again without a reset, or never reset, kept theirs, and 29 takes found every host chunk
    held.
  - That rule was ours, not the game's. It is gone.
- **The rule now (lane W's w-r3e section 1, read in full; X-249, X-251, X-256, X-715):**
  - A game ring chunk gets a host chunk at its first write or bind, as before. Its 8,192 slot-table
    entries are written then.
  - **`gfx_chunk_retired`** (new export, dll "site", `fn(returned, rcx, rdx, r8, r9)` as `hooks_after`
    calls it) walks r8's records by +0x38. For each it reads +0x10 (the chunk's address in the game's
    view table), +0x18 (the record's own token, not r9) and +0x24 (its count of takes).
  - **Token -1:** the host chunk is given back at once.
  - **Any other token:** the chunk is kept pending until the token has completed on its queue's fence,
    the same 56-bit wrapped compare the pop makes (`(completed - value) & 2^55 == 0`). Then it is
    given back.
  - **If the record's take count changed** (the game took it again), it is live again and keeps its
    host chunk. The count is checked twice: before and after the slot map is cleared.
  - Retired chunks are swept at each retirement and at any take that finds no host chunk free.
  - **The fence:** `[[fence_table + 8 x queue byte] + 0x10]`, read only if it is a fence the game has
    signalled through one of our queues. `queue_signal` now notes each fence's largest signalled value.
    Then gfx's own `GetCompletedValue` gives its completed value.
  - **No time limit.** A take with no host chunk free waits (0.5 ms steps) only while some retired
    chunk's token is "coming", that is, its value has been handed to a queue, so the card will complete
    it. A token for a flush not yet made is never waited on, so a thread cannot wait on its own flush.
  - **With nothing coming and every host chunk live: a real stop** (no "went on", AGENTS.md). Before it,
    one log line: "no host ring chunk for game chunk g: L of 54 host chunks live, R retired not
    complete (C coming)".
  - **Strays:** a look-up can give a host chunk to a game chunk the game has not taken again since its
    chunk came back (the record's take count unchanged). Such a give is counted ("given to a game chunk
    the game has not taken again") and given back at the next sweep, so dead chunks cannot fill the 54.
    The stop's line names the stray count.
  - A new log line at each new peak: "host ring chunks live: a new peak of N of 54". The next run thus
    gives the real live count.
- **Does the whole ring fit instead? No (verified, run14.log counters):**
  - Persistent game slots given a host slot: 122,968. Twins given 249,706, given back 180,449: about
    69,000 live. gfx's own reserve: 65,536.
  - That is about 257,000, against the 115,264 a whole 884,736-slot ring leaves of 1,000,000 (refused
    above that; your probe). So 54 host chunks are shared by token.
  - The game takes at most 106 at once (W, X-249). At the stops, 19 to 23 were seen live (F14, a lower
    bound). If more than 54 are ever truly live, the stop says so with the counts.
- **Two things you add (outside the tree, which I may not write):**
  1. W's three lines in `sites\gfx.patches.txt`, as written in w-r3e-handback.md section 2. Their target
     is `gfx_chunk_retired`, the export this commit adds.
  2. A new file `sites\gfx.sites.txt`, read by `views::site` (the same form as mem.sites.txt):

         # gfx.sites.txt: game addresses gfx reads at run time (game-derived; outside the tree).
         # One per line: <name> <address> # <ledger id>: <what>
         fence_table 0x1468929d0 # X-256 (lane W r3e): per queue byte, an entry whose +0x10 is that queue's game fence (the pop's completion test reads it)

     Without it the log says "no fence_table in sites gfx.sites.txt". Then only -1 retirements come
     back, and the stop with its counts follows.
- **What to read in the next run:**
  - "game ring chunk retirements seen (gfx_chunk_retired)": must be above 0, or the patch lines did not
    take.
  - "given back at their game chunk's retirement token" and "given back at once (-1)": the chunks
    returning.
  - "retired ... taken again ... (they keep their host chunk)".
  - "takes that waited for a retired chunk's token": a few are fine.
  - The "new peak" lines.
  - The counter "retirement tokens whose queue's fence is not one the game signals": a few early on are
    fine (a next-flush token can come before that queue's first Signal). Growing means the fence table
    entry is not the queue's signalled fence: tell me which queue byte (its log lines name it).
  - "Retired records whose chunk is no ring chunk's start" with 0 retirements seen means r8 is a list
    head, not the first record (lane W's text does not pin which). Tell me, and the walk starts at
    [r8 + 0x38].
  - No STOP "more live game ring chunks than host ring chunks".
  - The frames should come steadily, not in bursts 22 s apart.
- **Known limits (inferred):**
  - The game may pop the head record on another thread after its retire call returns and before the
    hook reads the take count. The hook then notes the new count, and can give back a chunk that is
    live again. Closing that needs a pop notice from mem's pop hooks.
  - Follow-up, not this change: twin spares still come back on a present count (`SPARE_AFTER` = 3),
    the class just removed for chunks.
  - The watch test read 512 words past a 100-word vector (my 7706c29) and failed once. Fixed with a
    long enough buffer.
- **Lines changed:** views/ring.rs (rewritten: `Tokens`, `retired`, `sweep`, `give_back`, `reached`; holds,
  LRU and the 10 s wait removed). views.rs (`bound` without holds, `site`, `signalled`, `fence_of`,
  `GameTokens`, `chunk_retired`, `walk`). lib.rs (the export, `views::signalled` in `queue_signal`, the
  `list_reset` hook removed). `VICTORY_RING_FOLD=1` still brings back the fixed fold.
- **Tests (WARP):** `views::ring::tests`:
  - `live_game_chunks_never_share_a_host_chunk`
  - `a_host_chunk_comes_back_at_its_retirement_token` (-1 at once; a token not complete kept, then
    given to the next taker at completion; lost until written)
  - `a_chunk_taken_again_keeps_its_host_chunk`
  - `a_take_waits_for_a_coming_token`
  - `tokens_compare_in_56_bits`
  - `a_stray_give_goes_back_at_the_next_sweep`

  And `views::retire_tests::the_retired_list_is_read_from_the_records`: fake records in the game's
  layout, the +0x38 walk, a non-ring chunk left out, a loop ended at the limit.
  - Not run on WARP: the folded wiring and the game's fence table. The harness's ring fits whole, and
    the stop path ends a test.

## F15. Runs 11/13 (pipeline 255 light probes' GatherVBuffer, [0xFC000000, 1, 1]): a structured view of words made RGBA8_UNORM; fixed (committed 3758a71, watch 7706c29)
- **(1) The programs (verified, x20 shader\index.tsv; run11.log line 58512, run13.log likewise):**
  - Pipeline 255 = 28830a0114adcf5aeaf0133efc45bd9f, indirect_light_probes:CS_Primary_GatherVBuffer_WithFar.
  - Its record's writer is **CS_Primary_GenerateArgs** (0abc99875cae058372e4ef51ce818e71: run11
    pipeline 252, run13 248). Cut list 213 runs 248 GenerateSchedulerDispatchArgs, 251 Schedule (2
    indirect calls, both [0, 1, 1]), 252 GenerateArgs, then 255.
  - GenerateArgs (console listing ee2bb6234a5e660d014d0c88ecd0b34a.lst, 1 thread, read in full) has
    K = (N x N) >> 5. N is `s_buffer_load_dword` byte **0x588** of the first table's entry +0x280 (entry
    20, a constant buffer). It reads typed elements 4, 5, 7 and 10 (`buffer_load_format_x`) of the second
    table's entry 0 (the counters). It writes its record block at the second table's entry 1:

    | Offset | Value | Read by |
    |---|---|---|
    | 0 | K x e5 | **GatherVBuffer, +0x4b43fd00** |
    | 224 | K x e4 | GatherCopy, +0x4b43fde0 (run9's stop) |
    | 256 | K x e7 | |
    | 96 | e5 | |
    | 384 | (e7 + 31) >> 5 | |
    | 288 | (e5 + 31) >> 5 | |
    | 320 | (e10 + 31) >> 5 | |

    y and z are always 1. So the record block's base is +0x4b43fd00, and run 5's and run 9's stops were
    the same writer.
- **(2) The constant buffer and the "no remainder slot" row (verified, logs):**
  - Run10's watch (GenerateArgs watched) names entry 20 as title address 0x2633bf00, 2,044 bytes, so
    byte 0x588 lies inside it. That entry is in the persistent table (a game view-table slot), so it has
    a remainder slot.
  - The counters are entry 0 of the ring table: 88 bytes, 22 typed elements, and in run10 elements 4, 5,
    7 and 10 were 0.
  - runs 11 and 13 have **no** contract or WENT ON line on GenerateArgs, Schedule or
    GenerateSchedulerDispatchArgs. On 255 there are only the three BVH-root words (RT off, as F12).
  - So **lane I1's "no remainder slot" row is not this one** (inferred from the slot being inside the
    table, and no such line names these programs).
- **The arithmetic (inferred, exact):** search every N < 65,536 and every counter as a u32, a whole
  float, or an 8-bit normalised value. The only small, natural answer to K x c = 0xFC000000 is **N =
  16 (K = 8) with c = 0x3F800000 = 1.0**, which is unorm8(0xFF). N = 32768 with 126 needs a garbage N
  (script scratch r3\nk.py).
- **Where a 1.0 comes from (verified in code and on WARP):**
  - Every engine buffer-view maker (slots 18/19, 70/71) took `title_buffer_form(pc_format(Format),
    stride)`. `pc_format(UNKNOWN)` is the null view's R8G8B8A8_UNORM stand-in, and its 4 bytes equal a
    stride of 4. So **a title structured view of 4-byte elements was made typed RGBA8_UNORM**.
  - Raw readers (through the twin) were right. A typed reader (`buffer_load_format_x` becomes kind-10
    `bufferLoad` on the slot's own view) got each element's low byte normalised as a float.
  - On WARP, the old form reads word 7 as **0x3CE0E0E1 = 7/255**. A counter whose low byte is 0xFF reads
    1.0, and 8 x 1.0's bits = 0xFC000000.
  - The console reads a structured element whole: a structured descriptor's element is a 32-bit word
    (inferred from the GFX10 buffer descriptor). Counts with a low byte of 0 read 0.0 = 0, so for many
    frames the probes silently gathered nothing.
  - Not proven that this counter's view is UNKNOWN/stride 4: the log does not name the title's view
    format. The fix's counter and the next run's stop tell.
- **(4) Fix (lib.rs, `buffer_format` at the 8 calls of the four makers):** a title buffer view with format
  UNKNOWN and stride 4 is typed **R32_UINT**: the word whole, and a raw twin as every typed view has.
  - Other strides stay structured (F11: raw in their own slot). Formats the title names stay its own.
  - Counter: "title structured buffer views of 4-byte elements made typed R32_UINT".
  - `VICTORY_WORD_VIEWS_UNORM=1` brings the old stand-in back. No xlate change, no cache bump.
- **Test (WARP):** slot 12 of `buffer_views_in_the_programs_form` is a structured view of 4-byte
  elements from byte 8, read with a typed load. Element 5 = word 7 = **7**. With
  `VICTORY_WORD_VIEWS_UNORM=1` the same test fails with 0x3CE0E0E1 (proof that it can fail).
- **(3) Watch for the next run (widened to 512 words an entry, 7706c29):**

      VICTORY_WATCH_PROGRAM=0abc99875cae058372e4ef51ce818e71,bf2fb1b07e277c4044effbf401eec1b7,58436eebb10ae53d744b6ed2c3f5703a,28830a0114adcf5aeaf0133efc45bd9f

  Read GenerateArgs' "table 0 entry 20" word **354** (N; expect 16 = 0x10) and "table 1 entry 0" words 4,
  5, 7 and 10 (the counters). If the stop is gone, the word-view counter above 0 says the fix hit.
- **The ring (orchestrator's second message):** done in F14 as RING READY 2f0816b, which is included
  here.
  - The design is per chunk, not per slot. A game chunk gets a host chunk at its first write or bind,
    and a host chunk is taken back only once no list that bound it is recording or on the card. That
    hold is our own completion, not the game's token.
  - `engine.rs table_value` still hands the shader the game's byte offset, and the slot table remaps
    per slot. `host_table`/`table_start` need contiguity only within one table, and tables stay inside
    one chunk.
  - Live chunks at the stops: at least 19 to 23 of 54. Past 54 live, a take waits for the card up to
    10 s, then a named stop takes the fold's chunk. It never hangs; counters are in F14.
  - The chunk logic is tested on WARP (`views::ring::tests`). The folded wiring runs first on the card.

## F14. Run10 (game list 80, pipeline 587 shadowmask:CS_TraceShadowRays_Checkerboard, [0xBE9A1A9A, 1, 1]): the host view ring aliased live chunks; fixed (committed 2f0816b)
- **(2) The writer runs right before the reader, in the same recording (verified: run10.log line
  58815, "signal 8658: list game list 80 ran pipelines 579, 581, 583, 587 (1 indirect), 583, 584 (1
  indirect), 923"; console listing 26e6ddb25c6d348678f236cecd7a6212.lst):**
  - Game list 80 runs 579 GenerateShadowMasks_HairOnly (320x180), 581
    GenerateShadowMasks_Checkerboard_NoHair (320x180), **583 SetShadowMaskIndirectArgs (1x1x1)**, then
    587 TraceShadowRays (ExecuteIndirect). Then 583 again, 584 DenoiseShadowMaskLDSPacked
    (ExecuteIndirect) and 923.
  - 583 writes only x: **x = (typed element 4 of its table entry 0) / d**. d is 1 or 2 from a cbuffer
    flag (dword 0x88 of the persistent table's entry at +0x1640). y and z are not written. With s6 != 0
    it also copies element 5 to its entry 1.
  - So a float-looking x means **583's input read other data**: the counter's bytes overwritten, or
    the counter's view pointing elsewhere. The record is not stale: 583 rewrites x in the same
    recording.
  - The table handles come from the call trace of list object 0x22764dc1090 (line 48633). A trace is
    the list's latest recording, printed the same under every signal that names the list (8658,
    8661, 8667, 8671). So its handles are the pass's tables but not pinned to 8658's recording.
  - The call trace does not record barriers or console flushes (only binds, draws, dispatches and
    indirects), so the log cannot show a barrier between 581/583/587. Lane W's side.
- **(1) Where the bytes live (verified as far as the log goes):**
  - The record (+0x1a889fd0 of the argument buffer) is in the custom heap with processor pages
    (run10.indirect.tsv, site +0x248cbc1: the pool in PC memory).
  - 583's tables are in the **game's view ring**: parameter 1 at game slots 894,633-894,710, game
    ring chunk 65. Parameter 0 is persistent (slot 328,264).
  - The table entry naming the counter lives in host ring chunk 11 (65 mod 54 under the fold). The
    counter's own address is not in the log: 583 was not watched. Watch key for the next run:
    7334bda151abb113e80b8be963675504 (583); 579 ee48bcb1aac85b7a51a61c237a4e104b, 581
    b690dcdb564a9e2589e317b5f33c6962.
- **The class found: our host view ring put two live game chunks in one host chunk (verified).**
  - views.rs `set_view_ring`: the game ring is 108 chunks of 8,192 slots and the host ring 54 (the
    3080's 1,000,000). Game chunk k was host chunk k mod 54, on the assumption that the game takes
    its chunks in ring order.
  - **The game does not** (X-249, verified in the ledger): it pops its chunks from a free list,
    taking one marked free or whose fence has completed. Any two chunks can be live at once.
  - **At every stop, a pair 54 apart was bound by lists the card had not finished** (stall traces'
    table handles, the first stall report of each run, script in scratch r3\pairs.py):
    - run10: (18, 72) and (50, 104). Chunk 50 is bound in the stopped signal 8658 (a graphics list,
      pipelines 1951-2003); 104 in 8661 onwards.
    - run9: (6, 60).
    - run8: (23, 77).
    - Live game chunks at a stop: at least 19 to 23, well under 54. This is a lower bound: traces keep
      a list's last 256 calls and leave out lists still recording. The wait counter below is the
      real check of the capacity.
  - The fold's own counter, "host ring chunks taken by another game chunk within two presents": run8
    158, run9 12,923, run10 7,157 (105 at present 4259, 1,012 at 4262, 4,530 at 4266, 7,157 at 4267;
    the first at present 4256, the first in-world present).
  - What it does: a list in flight reads the other chunk's views (and its twins' remainders and
    facts). So a table entry can name another buffer, a different pass each run, after a few good
    frames. That is the run 8-10 shape.
  - **Not proven for run10's own stop:** chunk 65's partner (11) is bound by no list in the traces,
    and in run8 the stopped chain's chunks 25-27 have no partner either. Two things the traces cannot
    show: lists still recording (not in the stall report), and calls past each list's last 256. So
    this is a real fault at every stop, and the likely cause, not a proven one.
- **The fix (views/ring.rs new; views.rs; lib.rs call sites):**
  - In a folded ring, a game ring chunk gets a host chunk at its first use (write or bind) and keeps
    it. Its 8,192 slot-table entries are written then, under the take lock.
  - Every table bind (`list_compute_table`, `list_graphics_table`: `views::bound`) holds its host
    chunk on the game list. The hold is a `Held` in the list's held vector, so it goes when the
    list's submission completes, or when the list is reset without one. A reset (`views::list_reset`)
    makes the next recording hold anew.
  - A host chunk goes to another game chunk only when no hold is left (least recently used first).
    The game chunk that lost it is marked. A later bind of it before a write is counted and logged:
    "tables bound in a game ring chunk whose host chunk was taken since its views were written".
  - With every host chunk held, a take waits for the card (drain, 0.5 ms steps, up to 10 s). Then
    comes a named stop, and it takes the old fold's chunk. It never hangs.
  - `VICTORY_RING_FOLD=1` brings the fixed fold back for a bisect.
  - A bind re-checks after its hold that the chunk is still its game chunk's. If another thread took
    it in between, the hold goes and the chunk the game chunk has now is held.
  - A lost chunk stays lost until written. A bind's lookup gives it a chunk but does not clear the
    mark, so the lost-bind count can fire (test).
  - Cost: two atomic loads a slot lookup. A bind takes a hold the first time a recording binds a
    host chunk.
- **This wiring first runs on the card.** The WARP harness's ring fits its heap whole, so the slot-table
  fill at a take, the holds and the reset hook run only in a folded ring. Proof that they ran: in the
  next run, "host ring chunk holds taken by lists" is above 0 and about equal to "holds let go" (less
  what is still in flight), and the log line "view ring host chunks given per game chunk at its first
  use" appears.
- **What the next run should show:**
  - Counters "host ring chunks given to a game ring chunk at its first use" (about the number of
    live chunks, then more as the game cycles its 108), "taken from a game chunk no list in flight
    bound", and "takes that waited for the card" (expected 0).
  - The old "taken by another game chunk within two presents" now counts only takes of a chunk used
    within two presents. Those are free by the holds, so they are no longer a fault.
  - No "whose host chunk was taken since its views were written" lines. That counter can fire: its
    test shows a bind of a lost chunk leaves it lost.
  - If the stop is gone, this was it. If it stays at 587, watch 583/579/581 (keys above) and read the
    counter's words.
- **Known limits (inferred):**
  - A list executed again without a reset (2,309 a run, one a present) holds only through its first
    execution's completion. The second execution is ordered after it on the same queue.
  - A table address the card reads from memory and not from a bind (none known in the engine path)
    takes no hold.
- **(3) Fences from my side:**
  - The 8,343 "list resets while their last run is on the card" are legal in D3D12: a list can be
    reset right after its submission with another allocator. Only allocators are fenced. So they are
    no sign of an early fence.
  - The game's ring chunks are retired on queue tokens read through fence slot 8 (lane W's 1a). With
    the fix, our host chunks no longer depend on those tokens: they wait for our own completion of
    every list that bound them.
  - Whether slot 8's value can reach a token early is sched.rs's question (lane W).
- **Tests (WARP):** `views::ring::tests`:
  - `live_game_chunks_never_share_a_host_chunk`
  - `a_host_chunk_is_taken_only_once_no_list_holds_it`
  - `a_reset_list_holds_again`
  - `a_take_waits_for_the_card_when_every_chunk_is_held`

  The WARP harness's ring fits its heap whole (no fold), so the gfx tests run the identity path
  unchanged.

## F13. Run9: the typed view and its twin cover the same bytes; the watch works; the next keys
- **(1) "No watched program line" (verified, run9.log):** the lines are there: **96** "watched program"
  lines, printed once a present. run9.log holds binary bytes, so plain `grep` answers only "binary file
  matches". Use `grep -a "watched program" run9.log`. No diag fix needed.
- **What run9's watch shows for the A1 chain (verified, run9.log):**
  - 584's s8 (bins cleared) = **16386** = 585's s9 (bins read); s7 = 32. So the clear covers every bin
    585 reads.
  - The count arrays are the same addresses in all three programs: 584 table 0 entries 2/4, 585 table 1
    entries 0/1, and 855 table 1 entries 11/15 are at **0x1fd0440450** and **0x1fd004d6c0**. Their first
    64 words are all zero. The records (0x1fd007d6f0, 0x1fd0470480) agree too and hold [0, 0, 1].
  - 585's table 0 entry 36 (116-byte elements): word 0 is 0xffc01000 or 0xffc00800, so >> 22 = 1023, a
    record index far past the 363 records (inferred: a "no record" marker).
  - So the binning chain's views and constants agree. Nothing there explains the run8 size. The stop
    has moved on to the light probes.
- **(2) The hypothesis "the own typed view and its raw twin cover different bytes": killed (verified,
  lib.rs).**
  - A typed title view is made only when `title_first(off, left, elem, n, false)` holds:
    off % elem == 0. Its FirstElement = off / elem, so it **starts at byte off**.
  - Its twin (`raw_twin`): rem = off % 16, first = (off - rem) / 4, n = (rem + bytes).div_ceil(4), and
    t244 = rem. Every raw access is twin byte (rem + x), that is title byte **off + x**. Same start, same
    bytes, for any off that is a multiple of 4.
  - Console formats whose PC element size differs: elem is the title format's own size
    (`buffer_elem`, `format_bytes`), and the typed view's FirstElement is in those elements. The twin
    counts bytes. They meet at byte off whatever the size.
  - The two exceptions, both counted and neither on the light-probe chain in run8's contract:
    - **Typed views off their element line** (off % elem != 0, **25 in run8**) are made raw:
      remainder set, raw view. A typed `bufferStore` through a raw view is not defined in D3D12. If one
      of the 25 is cleared by `buffer_store_format_*`, the clear may not land. Not proven to touch any
      pass.
    - **A twin is not made when off % 4 != 0** (TWINS_OFF_LINE). Raw readers of that slot then read
      the slot's own view.
  - **The test (committed f74d0b8, `buffer_views_in_the_programs_form`, WARP):** slot 11 is an R32_UINT
    typed UAV from byte 20 (FirstElement 5, 4 bytes past a 16-byte line). Its twin is from byte 16 with
    remainder 4. A typed clear (`RWBuffer<uint>` c[0..4] = 0) runs through the own view. Then
    `InterlockedAdd(rem + 4i, i + 1)` runs through the twin, with a UAV barrier between them. Both views
    read back **[1, 2, 3, 4]**, and the neighbour words 4 and 9 keep their bytes. Mutation check: with
    the adds 4 bytes off, the test fails ([0, 1, 2, 3, 0, 10]).
- **Latent bug noted (inferred, not hit):** `pc_format(0)` gives R8G8B8A8_UNORM. So a title view with
  format UNKNOWN and stride 4 has format size = stride, and `title_buffer_form` makes it typed RGBA8 UNORM
  instead of structured. Its raw readers are fine (through the twin), but a typed reader would get
  normalised bytes. Run8's contract has no typed reader of such a view. It is worth a one-line guard
  (UNKNOWN is never typed) when someone is in lib.rs.
- **(3) Next run: watch the light-probe chain (keys verified in x20 shader\index.tsv):**

      VICTORY_WATCH_PROGRAM=0abc99875cae058372e4ef51ce818e71,bf2fb1b07e277c4044effbf401eec1b7,58436eebb10ae53d744b6ed2c3f5703a,fddf2431db64cb7230295f4a2929b16d

  These are indirect_light_probes: CS_Primary_GenerateArgs (writes the record: x = counter x N^2/32),
  CS_Primary_Schedule (adds to the counter), CS_Primary_GenerateSchedulerDispatchArgs, and
  CS_Primary_GatherCopy (pipeline 257, the stop). What to read in the stall's "watched program" lines:
  1. GenerateArgs: the counter words. They are typed elements 4, 5, 7 and 10 of its table 0 entry at
     +0x0, inside the first 64 words printed. N is cbuffer dword 0x588 of its table 0 entry at +0x280.
     A counter near 0x3400B330 x 32 / N^2 is the bad one.
  2. Schedule's and GenerateSchedulerDispatchArgs' entries at the same address: do they all name the
     same counter bytes, and does anything clear them each frame? If the counter's view is one of the 25
     typed views made raw, the typed clear is the cause, and the fix is to clear it through the raw
     form.
  3. The cbuffer dword 0x588 is past 64 words. If N is needed I widen the dump for that entry. Say so.
- **Lines changed:** tests.rs (slot 11 and modes 2-4 of the test program), views.rs (`twin_remainder`,
  test only). No gfx logic change, no cache bump.

## F12. A1 (run8: game list 50, pipeline 412 prop_batch:CS_RaytracingResolve, [0x07FFF800, 50, 1])
- **The chain in game list 50** (run8.pipeline-uses.tsv + x20 index.tsv, verified; names right since
  X-724):
  584 shader_binning_utils:CS_ClearShaderBins -> 855 sr_tracing:CS_RaytraceVBuffer_RayBinning_ShaderBinning_Mixed_WithFar
  -> 585 shader_binning_utils:CS_GenerateShaderBinOffsets -> 587 CS_ClearShaderBinCoordCounts -> 586
  CS_GenerateShaderBins_Tiled -> one indirect RaytracingResolve per material (835 signs, 714
  standard_dirt_cutout, 1013 weapon_standard, 653, 832, 816, 785, 412 prop_batch, ...). All read
  records 32 bytes apart in one buffer (+0x59c71a40 ...).
- **How the records are made (console listings read in full, verified):**
  - **584 ClearShaderBins** (wave64, 64 threads): for i < s2, record i = **(0, 0, 1)** (raw, 32 i, at its
    table +0x20 and +0x60), so every [0, 0, 1] in the ring is an empty bin's record, as the console
    has it. For i < s8 the typed count arrays (+0x40, +0x80) are zeroed (`buffer_store_format_xyzw`).
    Elements 0 and 1 of +0x0 are zeroed too.
  - **855** (wave32) traces with `image_bvh64_intersect_ray` (the console's own BVH walk) and adds
    `s_bcnt1(exec)` (at most 32 a wave) into bin v5 of its table 1 entries 11 and 15 (bind: uav
    structured 4: bytes 4 i through the twin). **A bin's count is at most the number of rays** (about
    2 million at 1080p), whatever the hits are.
  - **585 GenerateShaderBinOffsets** (wave64, 64 threads; s6..s9 its root constants 0..3): for bin
    i < s9 with count c = typed +0x20[i] (`buffer_load_format_x`, the slot's own typed view) not 0, the
    record index is r = (dword 0 of element i of table 0 entry 36, structured of **116** bytes) >> 22, or
    s6-1 / s6-2 for the last two bins. Then `buffer_atomic_umax` record r's x with **ceil(c / s7)** and
    `buffer_atomic_add` 1 to its y. So **y = the number of bins on that record (50 here) and x = the
    largest ceil(count / s7) among them**. No clamp. The prefix sums are wave64 scans (permlanex16,
    readlane 31/63, exec_hi), but they feed only the offsets, not x or y.
- **What that says about [0x07FFF800, 50, 1] (inferred, by arithmetic):** some bin on record 24 had a
  count of about 0x07FFF800 x s7 (s7 = 32: about 0xFFFF0000), far above any ray count. 855's increments
  cannot make that. So the count word was **not zero before 855 added** (old bytes: a bin 584 did not
  clear, i >= s8, or a clear through a view that did not land), **or 585 read it from other bytes**
  (its typed view at table 1 entry 1). 714's [33510720, 1, 1] and 1013's [103324498, 5, 1] are the same
  shape on other records. The [0, 0, 1] records between them were cleared and had no counted bin.
- **The run8 lead classes, checked against this chain (verified, run8.log):** the only contract lines
  on 584/585/586/587/855 are three "a view-address word with no buffer view's address behind it (0
  given)" on **855**, user dwords 13, 15, 20 (Other 257 = a view's address, low half). Those are the
  BVH roots its `image_bvh64_intersect_ray` walks. With VICTORY_RT_OFF=1 there is no structure, so the
  root is 0 and the walk reads title memory at 0 (zeros). It ends: 855 finished. No "off the 16-byte
  line", "fewer bytes", "root view with no home" or "across homes" line names these pipelines. Typed
  views made raw (the remaining off-line form after F11): **25** in all of run8. So none of the counted
  classes is shown to touch this chain; the wrong input is not proven.
- **RT off and the resolve's size (the question asked):** the resolve's x is a bin's ray count / s7,
  and each ray adds at most one per wave lane into one bin, so **with no structures the size is still
  bounded by the rays**: at most ceil(rays / s7) groups, e.g. about 65,000 for 2 million rays and s7 =
  32. That is slow but finite. Misses or hits on zero nodes change which bin, not how many. **The
  console** always has its structures built. Its counts are bounded the same way, and 584 zeroes them
  first. So a sane size needs only zeroed counts at the start and the right bytes read; RT off cannot
  produce 0x07FFF800.
- **The diag that proves which input (committed 84d5fd4, watch.rs):** `VICTORY_WATCH_PROGRAM=<key>,...`
  keeps, at every use of a watched program, the title address and byte count of every table entry its
  bind file reads, plus its root constants. The stall report prints them once a present, with the
  first 64 words at each address read by the processor: the pool is in PC memory, so these are the
  bytes as the card left them. For A1 run with

      VICTORY_WATCH_PROGRAM=576d10e9c26f868a9ffad6308577f4fc,919fa8da66a6eee03bbca04385f0fc36,c9ba3fca4be44945f4e11152311c0059

  (584, 585, 855), and read in the stall report's "watched program" lines:
  1. 585's root constants: s9 (bins) against 584's s8 (bins cleared) and s2 (records cleared). If s9 >
     s8, bins past the clear keep old bytes: the cause.
  2. 585 table 1 entry 1 (the counts it reads) and 584 table 0 entries 2 and 4 (the counts it zeroes),
     plus 855 table 1 entries 11 and 15 (what it adds to). The same address? If yes, the words of the
     bins whose record is 24 (585 table 0 entry 36, dword 0 of each 116-byte element, >> 22). A huge
     one there is the bad count. If the addresses differ, the views do not meet: the cause.
  Words past the first 64 are not printed; if the bins on record 24 lie further in, say so and I widen it.
- **Fix:** none built, because I could not show the class from run8. When the watch lines show it,
  either a clear-range or root-constant fault (the constants' places, X-720) or two views of one
  array that do not meet, the fix goes there.
- **Lines changed in gfx:** watch.rs (new), lib.rs (`mod watch`), engine/contract.rs (`watch()` at the
  top of `check`, run at every use whatever the contract switch), passes.rs (`stall` prints the watch
  once a present). Test: `watch::tests::a_watched_use_reports_its_entries_words`.

## F11. The host view heap: structured views need no twin slot; twins are given back (committed 9b0cc94)
- **Why it ran out (verified, run7.log counters, largest values):** "host slots given to raw twins" 432,722
  plus "game view slots given a host slot" 124,907 = 557,629, against the 557,632 host slots below the
  ring (ring = host slots [557,632, 1,000,000), 442,368 = 54 chunks of 8,192). A twin was given per host
  slot at the first non-raw buffer view there and kept for life. So over a run nearly every ring host
  slot got one, and the twins and persistent slots shared one counter that never gave anything back.
  Then "no host slot left for a raw twin" (68,509) and "the last slot shared" (38,451).
- **(1) Proof from xlate that nothing reads a structured view in structured form (verified, read in
  crates/xlate/src/emit/lower.rs):**
  - `buffer()`: an untyped idxen access with a used-resource stride of 4 or more (a multiple of 4)
    becomes a raw byte access before any handle is made. The heap-picked ones (`slot_stride`) do too.
    So loads (`rawBufferLoad`), stores (`rawBufferStore`) and atomics (`atomicBinOp` /
    `atomicCompareExchange` on a RWByteAddressBuffer, byte offset in coordinate 0) all take
    `handle(.., (11 | u, 0))`. `raw_twin` gives raw handles the twin's index (index | 2^21 through the
    slot table's twin run), and `Shader::op` adds the remainder (t244) for opcodes 139/140/78/79.
  - The three `(12 | u, stride)` StructuredBuffer handles (load, store, atomic) are reached only when
    that conversion did not happen. With a used entry it always happens; without one, stride = 0 and
    the path returns "a structured buffer of unknown stride". So they are dead. The fourth (a size
    query nothing reads) is dropped.
  - **What reads a buffer slot's own view: typed accesses only** (kind 10 `bufferLoad`/`bufferStore`:
    `buffer_load/store_format_*` and `tbuffer_load_format_*` by index, and the typed size query).
    Image instructions use texture kinds 1-7 only. Byte and 16-bit accesses go raw. Scalar loads go
    raw through the twin. Constant buffers read per lane go raw through the twin (port 5).
  - "expected Structured of 4, found typed of 4" readers: an untyped idxen reader with stride 4 on a
    typed title view. It reads bytes i x 4 through the twin, the typed view's raw twin, so it reads the
    typed elements' bytes. Correct for 32-bit formats; the contract now accepts it.
- **The fix (gfx, lib.rs, four view makers: slots 18 and 19, the at-address slots 70 and 71):**
  `structured_on_host_raw(format, stride, raw)` is true for a title view that `title_buffer_form` makes
  structured (a stride that is not its format's size; typed where they agree, so typed views are not
  touched). Such a view goes down the raw path the off-line views already took: its own host view is
  the raw view of its bytes, its remainder is set, and it has no twin (the twin run points at its own
  slot). It costs no extra slot. Counter: "engine-run structured buffer views made raw in their own
  host slot". `VICTORY_STRUCTURED_TWINS=1` brings the old form back for a bisect.
- **(2) Typed title views** keep their typed view (typed readers) and a raw twin (raw readers). gfx
  cannot tell at view time whether any program will read a slot raw, so every typed buffer view gets a
  twin. How many in run7: **not in the log**. Twins were not counted by kind, and the facts table is not
  written out. The next run tells it directly: with this change "host slots given to raw twins" counts
  typed views' twins only, and "raw twin host slots given back" counts the returns. Whether they fit:
  live twins are now at most the slots holding a typed buffer view at once, not every slot that ever
  held one. With give-back and the 124,907 persistent slots, the 432,722 slots below the ring are left
  for them. Inferred to fit unless typed buffer views fill more than about 430k slots at one time.
- **(3) No more "last slot shared", by giving back what is dead (views.rs):** a host slot's twin is
  given back when the slot gets a view that needs none (raw, structured, texture, null). The spare
  list stamps each with the present it was freed at, and `take_slot` hands one out again only
  `SPARE_AFTER` = 3 presents later: the X-715 rule, a ring chunk is reused once its last submission's
  fence passed, about two frames. Both new twins and new persistent game slots take spares before the
  counter. What counts as live: a game slot outside the ring (persistent: the game may read it any
  time; never given back), a ring host slot (fixed, folded), and a twin while its slot's view is a
  typed buffer view. Not given back yet: persistent game slots whose view the game overwrote with a
  null or texture view (they stay live: the game may read them). The stop remains as a named stop
  should live slots really exceed the cap.
- **(4) The card's view heap above 1,000,000:** the 3080 itself answers OPTIONS19
  MaxViewDescriptorHeapSize = **1,000,000** (run7.log: "the card allows a view heap of 1000000 slots
  (OPTIONS19 answered)"). gfx honours what the card says. The probe of what the driver really makes is
  an ignored card test:

      cargo test --profile diag -p gfx --offline --lib -- card_view_heap_sizes --ignored --nocapture

  with `VICTORY_CARD=1` set in the environment. It prints OPTIONS19's answer and "made"/"refused" for
  1,000,000; 1,048,576; 1,310,720; 1,500,000 and 2,097,152 slots on adapter 0. If the driver makes more
  than it says, `host_slots_on` would have to trust a probe over OPTIONS19 (today: OPTIONS19 when
  answered).
- **Tests (WARP, gfx suite):** `buffer_views_in_the_programs_form`, rewritten for the new form:
  - structured slots 0, 3, 4 and 5 have twin = own slot and no twin facts; the typed slot 1 keeps its
    twin;
  - a 28-byte structured UAV at byte 28 (remainder 12, the run6 bounds form) is read by element (word
    22 at element 2 + 4 bytes, word 7 at element 0) and written and read back (0xABCD at element 3),
    through its own slot as bytes, the way the translated programs address it;
  - a typed view's twin is given back when a structured view replaces it, not taken within 3 presents,
    and taken (the same host slot) 3 presents later;
  - the contract checks: [0, 0, 1].
  - `card_view_heap_sizes` (ignored, card).
- **Lines changed in gfx:** lib.rs (`structured_on_host_raw` plus the four makers' `if engine::on()`
  lines), views.rs (`spare`, `take_slot`, `give_back`, the twin's give-back in `twin()`,
  `host_slot`'s take), engine/contract.rs (`form_ok` for Raw and Structured), tests.rs (the test above
  and the card probe). No xlate change, so no cache bump: the translated programs are the same.
- Not done: option (2)'s writer-input diag from F10 (not cheap: it needs the writers' table views at a
  HUGE call). Run 8's counters will say whether the particle stop survives the heap fix.

## F10. A held: the translator already reads structured views through the raw twin, and run6 shows no stride mismatch
- **F9's mechanism was wrong for structured reads (corrected, verified):** xlate's `buffer()` lowering
  (emit/lower.rs, "A structured buffer by its used-resource entry's stride: raw bytes too") already turns
  every untyped idxen access (loads, stores, and buffer_atomic_* -> `atomicBinOp`/`atomicCompareExchange`
  on a RWByteAddressBuffer, byte offset in coordinate 0) into a raw access at i x stride + offset. It goes
  through the slot's **raw twin** (`raw_twin`: index | 2^21, through the slot table's remap), and the
  twin's **remainder** (t244) is added in `Shader::op` for opcodes 139/140/78/79. 1627's translated DXIL
  shows it: `createHandleFromHeap` of the twin as ByteAddressBuffer, address `mul i32 %i, 8` + 4 +
  remainder. So "engine-run buffer views made raw (... the program reads them wrong)" (27,373) concerns the
  TITLE's own view, which only typed readers (format_*) read. The structured readers of the particle chain
  never read the title view. F9's link from that counter to run6 does not hold.
- **What A would still change: the stride source** (census constant `u.stride` -> the slot table's
  per-slot stride at run time, which gfx already writes for every buffer view: engine.rs `slot_facts`,
  STRIDES run, bits 0-29, game-slot indexed; xlate already reads it for heap-picked views, `slot_stride`).
  That matters only where a title view's stride differs from the program's.
- **run6 says no such case** (verified, run6.log, the contract check, 5,850 pipeline binding sets
  checked): all 83 "a buffer entry of another form than the program's" lines are "expected Raw, found
  structured of N" (a raw reader on a structured view: the twin serves it) or "expected Structured of 4,
  found typed of 4" (same bytes). **Not one is "structured of X, found structured of Y"**, and none names
  pipelines 1623-1628 or 116/119. So in run6 the census stride equals the title stride wherever checked,
  and A's stride change reads the same bytes in the particle chain. A typed R32 view on the twin also
  reads the same 4 bytes a title R32 view does (its line is 4 bytes, `title_first`). **A would not
  remove the 0x02000001 record.** (A remains the console's semantics and harmless; it is not this stop.)
- What is left (inferred): the bad count comes from data, not addressing. Writers whose count could be
  0x80000001..0x80000040 (giving x = 0x02000001): (a) Visibility's min(end - start, cap) with end, start
  and cap per system: end (structured 4, +0x20) and start (typed +0x140) are written by the update and
  emit passes, and cap (typed +0xc0) is written by InitFrame only when a flag bit is set (else left
  alone); (b) 1627's append count (structured 8, byte 4). A system slot whose words were never written
  this frame holds whatever is there: InitFrame's 0x80000001 bounds sentinel lies in the same family's
  buffers.
  The decisive data is Visibility's and 1627's per-system inputs for the stuck system, which neither the
  ring nor the census holds: their own dispatches are direct, and GBV checks descriptors, not data.
- **The decision back to you:** (1) build A anyway as the console's semantics (2-3 hours; it will not
  fix run6), or (2) I build a diag that, at the first DrawBatch indirect call whose words are HUGE, copies
  64 bytes around each of the writers' per-system inputs (Visibility's +0x20/+0x140/+0xc0, 1627's +0x0,
  by the views the pass's tables hold), or (3) you read the exe for how the game seeds the per-system
  count words (the console's GpuParticle init code: a processor write, or a pass we skip). I recommend (2)
  plus (3) in parallel.

- **921 (run6, x1, "present copy 2" referenced a deleted resource), one paragraph (present.rs read in
  full, inferred cause):** it fires once, at present 3994, the hang. `show()` records the copy from the
  game's surface with `typed::<ID3D12Resource>(surface)`, a borrowed pointer with no reference held, then
  executes in the same call. "Deleted prior to executing" therefore means the surface (or a still's
  read-back buffer handed to `stills::give`) was freed by another thread between Reset and
  ExecuteCommandLists. That fits the device hang: the game's own trap at +0x2474606 and the teardown
  release the game's surfaces while the present thread is inside `show`. The deferred path
  (`in_order`, which carries the surface as a bare usize across threads, the same hole wider) did not run
  in run6 (0 deferred presents). The fix is one line: hold a reference for the duration (`let res =
  typed::<ID3D12Resource>(surface).clone()` in `present_now`, and the same before `in_order`). It is
  harmless when nothing races. Not built: it is after the hang, so not a cause.

## F9. run6's stop: DrawBatch's record [0x02000001, 1, 1] = a bounds sentinel read as a particle count
- The chain (run6 game list 520, compute queue, run6.pipeline-uses.tsv + x20 index.tsv, verified):
  1623 InitFrameCompute, 1624 EmitCounts_AddCountsFromAppend, 1625 UpdateParticles (15 indirect), 1626
  Visibility, 1627 Emit_AppendGenerateIndirectDispatchArgs, 119 UpdateTotalParticleCount, 116
  Emit_Static_Sphere (7 indirect), **1628 DrawBatch (15 indirect; the card is in call 24 of 55)**.
- How the record writers make x. Read in full from the kit listings, verified:
  - 1627 (55 instructions): for EVERY thread i (no bound), x = (count[i] + 63) >> 6, y = z = 1, stored
    raw at table +0x20 + 32 i. count[i] = dword at byte 4 of element i of table +0x0 (bind: structured,
    stride 8).
  - 1623 InitFrame: per system i < N, records x = (cnt[i] + 63) >> 6 at +0x40 + 32 i, cnt from typed
    +0xc0. It also **seeds each system's bounds record (stride 28, at +0x80) with 0x7FFFFFFF x 3 (min)
    and 0x80000001 x 3 (max)**, which UpdateParticles' buffer_atomic_smin/smax then narrow.
  - 1626 Visibility: per system, count = min(end > start ? end - start : 0, cap) (end: +0x20 structured 4,
    start: +0x140 typed, cap: +0xc0 typed), LDS-budgeted, x = (count + 63) >> 6 at +0xe0 + 32 i.
- **0x02000001 = (0x80000001 + 63) >> 6 exactly**: the count read was InitFrame's bounds "max" sentinel
  (a system with no particles keeps it). A count of -1 would give x = 0, so this is not an underflow.
  No writer computes such a count from its own inputs. So a count read landed on a bounds word (stride
  28 struct, offsets 12-20): a view pointing at the wrong bytes. Inferred, by arithmetic.
- **The class (verified, run6.log counter; code lib.rs ~2100 and `title_first` ~4304):**
  "gfx: engine-run buffer views made raw (their start off their element's line in the real buffer: the
  program reads them wrong)" = **27,373 in run6**. A title structured (or typed) view whose byte offset in
  its real buffer is not a multiple of its stride cannot be a D3D12 structured view (FirstElement counts
  whole elements). gfx then binds a RAW view at that slot (with a remainder), but the translated program
  still reads the slot as a StructuredBuffer (index i, offset) and lands on other bytes. The particle
  buffers have strides 28, 12, 8, 96, 164 and 1420. In the 2,200 MiB pool (PC memory, one buffer) their
  offsets are rarely multiples of 28 or 12, so this chain is squarely in the class. It fits a sentinel
  word being read as a count. Inferred link; the counter and the code path are verified.
- Fix forms, by class (both cover all 27,373, not the particle chain only):
  - **A, in the translator (xlate)**: read every structured view through its raw twin. Address =
    remainder + i x stride + offset, with the stride the title's view carries (the console's code takes
    it from the descriptor too), passed per slot as gfx passes the remainder now. Typed views of R32
    formats the same way; other typed formats stay on the title view, whose line is the format's size
    (`title_first`: offset % element size), almost always met.
    Cost: a few ALU per load. It matches the console's own addressing exactly.
  - **B, in gfx**: make the structured view legal by giving it its own resource. A placed buffer in
    the pool's opened heap at a 64 KiB-aligned base A where (offset - A) % stride == 0. One exists within
    m x 64 KiB before the offset, for stride = 2^a x m with m odd (65,536 is invertible mod odd m), e.g.
    448 KiB for 28. Cached per (stride, residue). Costs: aliasing placed resources (barriers on the
    pool's resource do not cover them; it needs null UAV barriers), and it holds only with the pool in
    PC memory as an opened heap.
- Test (to write with the chosen form): on WARP, a stride-28 structured UAV at byte offset 28 x k + 12
  of a buffer, a program writing then reading element i through it. It must read the element and not
  the raw view's bytes; today's path reads the wrong bytes.
- **Decision needed:** A is the translator's lowering of structured loads (another lane's code; I can do it
  if you assign it), B is gfx (mine, but with the aliasing cost). I recommend A: it is the console's own
  addressing, has no new resources, and removes the 27,373 wrong reads in every pass.

## F8. F1, F4 and T1 under X-724 (slot 67 built each compute pipeline from the NEXT store program)
Method: the program the game meant at pipeline N = the stage-7 (cs) row of `run\native-cache-x20\shader\index.tsv`
one before the row of the program the card ran (pipeline-uses.tsv's key), as lane I1 logged (6 of 6).
Mechanical lookup; verified against index.tsv, the meaning inferred from X-724.

| pipeline | the card ran (key, name) | the game meant (row before) |
|---|---|---|
| 184 | bc21ae7f UpdateVirtualTable | 11e810ae Primary_GenerateAllocatorDispatchArgs |
| 186 | 58436eeb GenerateSchedulerDispatchArgs | bc21ae7f Primary_UpdateVirtualTable |
| 185 | bf2fb1b0 Schedule | 58436eeb Primary_GenerateSchedulerDispatchArgs |
| 183 | 0abc9987 GenerateArgs | bf2fb1b0 Primary_Schedule |
| 187 | ea308bdb GenerateShadeArgs | 0abc9987 Primary_GenerateArgs |
| 189 | 2adf6bae GenerateShaderBins | 37152867 Primary_InsideGeometryCheck |
| 215 | d8040751 IrradianceCache_GatherVBuffer_WithFar | dc44fc05 IrradianceCache_GatherVBuffer |
| **191** | fddf2431 Primary_GatherCopy | **2adf6bae Primary_GenerateShaderBins** |
| 190 | 28830a01 Primary_GatherVBuffer_WithFar | d4780c65 Primary_GatherVBuffer |
| 776 | d83d89bf MinMax_Float_DualPlane | f0cd828b MinMax_Float_SinglePlane_Parallel |
| 777 | 9001604c IndirectDrawInfo_Reset | 208fb9a3 MinMax_Float_DualPlane_Parallel |
| 794 | 77e8be73 ApplyAeroWakesToWindField | 858163db ResetWindField |

What this changes (inferred unless marked):
- **The game's list 103 reads as a sane chain**: allocator dispatch args, virtual table, scheduler dispatch
  args, Schedule, GenerateArgs, inside-geometry check. On ours each pass ran the NEXT program's code with
  this pass's tables and arguments. So "183 writes 191's record" (F4) is wrong as a statement about the
  game: GenerateArgs's code (what ran at 183) wrote its seven records into **Schedule's** table +0x20
  buffer, Schedule's code (at 185) added its atomics into the scheduler-args pass's buffers, and so on.
  Every record and counter of the chain was written into the wrong buffer by the wrong code. That alone
  explains a dispatch reading a record nobody wrote (run5: [0xF8000000, 0xFFFE03FF, 0x0FFFC000], neither
  y nor z is 1).
- F1's reading of fddf2431 (GatherCopy: no loop, fixed work a thread) stays true of that program, but at
  pipeline 191 the game meant **GenerateShaderBins**, issued indirectly with ITS arguments. The card ran
  GatherCopy's code over a group count meant for the binning pass, with the binning pass's bindings.
- F4's ISA reading of GenerateArgs (x = c x N*N/32, y = z = 1, no clamp) stays true. In the game it is
  pipeline 187, run after Schedule (183) in the same list: the order F4 needed.
- F7's "no clear is ever called" stands (it is about list slots, not pipelines). Its inference that a
  missing clear seeds the counters is weakened: the wrong-program writes explain run5 without it.
  Re-read after run 6.
- T1 (lanes1's slow passes) re-reads cleanly:
  - **777's 223 ms**: IndirectDrawInfo_Reset's 1x1x1-thread code run over the group count of
    MinMax_DualPlane_Parallel (a screen-sized grid).
  - **794**: ApplyAeroWakes's code read ResetWindField's tables. lanes1's contract lines for 794 (table 1
    entry 0 expected 200 bytes, found 96; entry 1 expected a buffer, found a texture) are this mismatch:
    the lines' content verified, their cause inferred.
  - **776**: DualPlane's code ran with SinglePlane's constants.
- T2 (the 386-program WARP run) is unaffected: it ran each program by key, alone, with hostile data.
- For run 6: read the ring lines of list 103 and of the list holding 191 again. With the right programs,
  191 (GenerateShaderBins) should read a record its real writer wrote. GenerateArgs (now 187) writes
  (x, 1, 1) records.
- The console clamp: none. The driver's DISPATCH_INDIRECT reads the three words as written (F3).
- run5's ring (verified, run5.log last stall report, submission 9033): run5 numbers pipelines differently
  (183 UpdateVirtualTable code, 185 GenerateArgs, 186 GenerateSchedulerDispatchArgs, 190 GenerateShaderBins,
  191 GatherCopy). In "cut list 102" (done by the card), call 8, pipeline 190, read **the same record**,
  +0x4b43fd00 from +0x248cbc1, as [0, 0, 0]. In game list 70 of the same submission, 191's call read that
  record as [0xF8000000, 0xFFFE03FF, 0x0FFFC000]. So something the card ran between the two calls **wrote
  over the record**. Under X-724 that is expected: a program's code ran over another pass's UAVs. The
  other ring entries of list 102 (pipelines 660, 664, 668, 172, 206, 212) all read [0, 0, 0].
  List 102 made 12 indirect calls and the ring keeps the last 8 (calls 5-12), so calls 1-4 (where the
  chain's argument passes would be) are not shown. 186's record for 185 is not in run5; run 6 needs a
  bigger ring or a ring per mark to show it (a one-constant change, Slots::RING).

## F7 (answers to the orchestrator's F4 facts: the counters' FIRST value; read after F5)
- (c) The list methods the game uses on lanes4, by the kit's table (`d3d12_xs.h`,
  `D3D12GraphicsCommandList_Function_Table`; our slot = its index + 9: Close 9, Dispatch 14,
  CopyBufferRegion 15, ResourceBarrier 26, ExecuteIndirect 61; verified on those five): **no buffer clear or
  fill of any kind is called in lanes4.** ClearUnorderedAccessViewUint 53 and Float 54, FillMemoryWith32/64/
  128BitValueX 63-65, WriteGDSX 78, Write32/64BitValueTopOfPipeX 90/91, Write32BitValueBottomOfShaderX 92:
  0 calls each; CopyMemoryToMemoryX 62: 1 call; Write32BitValueBottomOfPipeX 71: 16,211 (the breadcrumb
  markers; X-438). Verified (lanes4.calls.tsv, all d3d12_list rows).
- The slots the old run used and ours never sees are, by the same table: 37 SetComputeRoot32BitConstant,
  45 SetComputeRootUnorderedAccessView, 80 DispatchX, 148 AllocateFromCommandAllocatorX (old-run-calls.tsv:
  169,529, 428,494, 40,979 and 24,700 calls in the old run; lanes4: 0 each; gfx installs all four, lib.rs
  table: (37 list_compute_constant), (45 list_compute_root_uav), (80 list_dispatch_x), (148
  list_allocate)). Verified. Together they are exactly the shape of a compute buffer clear or a
  small-pass utility: upload memory from the allocator, a root constant (the value), a root UAV (the
  buffer), DispatchX (thread count). **Inferred lead: the game subsystem that issues those (which the old run
  ran ~41k times) does not run on ours, and if it is the one that zeroes or seeds the light-probe counters
  and 183's own record, the chain's first frame works on fresh (zero) memory and its second on frame one's
  leftovers**, which matches 191's first use finishing and its second never ending. Why the game skips that
  path on ours (an interface or feature answer that chooses another path, a table it reads these four
  through that we answer differently) needs the exe: the four calls' sites in the old run
  (old-run-calls.tsv's title_callers column is 0 for them, so the sites are not in that file).
- (b) Where the bytes live on ours (verified, mem/src/resources.rs `made`): with VICTORY_MEM_POOL_IN_PC=1 a
  BUFFER made at a game address in the write-only pool is a window of the pool's opened PC memory (custom
  heap, write-back pages: the census's "custom heap (CPU pages 3)"), the same bytes the processor writes;
  only textures the card writes move to card heaps of their own (POOL_TO_CARD, `!buffer`). So a processor
  reset of a buffer would reach the card's bytes on ours. A processor memset is not ruled out as the
  console's reset; a lost one is ruled out for buffers.
- (a) The exe site that initialises the counters: OPEN (exe work: Ghidra/xscan on the light-probe code
  around the dispatch of 185/183; I have not traced it).
- What the stall report will print to prove the counter (F5b, committed): list 103's ring shows 186's and
  183's own records (y = z = 1 and x = 0 means 183 ran no group); game list 62's ring shows 215's and 191's
  records. 183 writes the raw counter c5 at +96 and the (c+31)/32 records at +288/+320/+384 of the same
  buffer, so any later call reading those offsets prints a counter directly; with 191's x = c x N*N/32 the
  two give N. If the counter is huge or old, the next step is the zeroing path above.
- (3) Skipped pipelines: the three "not made yet" pipelines are logged at lanes4.log lines ~670 and ~897
  (the load, long before submission 10865); their 128-bit game keys are not in lanes4.pipelines.tsv (64-bit
  keys), so not tied by key. In the stall's lists every light-probe pass shows its dispatches recorded (a
  skipped call is not counted there): none of 184-191 was skipped in submission 10865. Verified for that
  submission; the 15 skips' pipelines: OPEN.

## FINDINGS ON THE STUCK PASS (lanes4: pipeline 191, submission 10865)

### F4 (NEW, read first). 191's arguments are written by pipeline 183, `CS_Primary_GenerateArgs`, earlier in the same submission: x = a counter x N*N/32, y = z = 1, no clamp
- 183 = `indirect_light_probes:CS_Primary_GenerateArgs_dd7b4baa_Wrapped`, key 0abc99875cae058372e4ef51ce818e71,
  container ee2bb6234a5e660d014d0c88ecd0b34a (lanes4.pipeline-uses.tsv, x20 index.tsv). Verified.
- It was recorded in lanes4's submission 10865, list "cut list 103", which the card **passed** before game
  list 62 (stall report lines 92735-92744: list 103 runs 184 UpdateVirtualTable, 186
  GenerateSchedulerDispatchArgs (indirect), 185 Schedule, 183 GenerateArgs **(2 dispatches, both
  indirect)**, 187 GenerateShadeArgs, 189 GenerateShaderBins (indirect); then list 62 runs ...215, ..., 191,
  190). Verified. But "passed" does not mean 183 wrote: 183 is itself dispatched indirectly, so if its own
  record held 0 groups it ran no thread, and 191 then read whatever the bytes held before. That case is
  LIVE (it fits garbage like 0xFFFF00xx better than a grown counter). Who writes 183's and 186's own
  records: OPEN (not 186: its two records, +32 and +64 of its buffer, are ((c3+31)/32, 1, 1) and
  ((c6+31)/32, 1, 1) for 32-thread passes; verified from its listing).
- **This was the light-probe chain's first run.** None of 183, 185, 186, 191 (keys 0abc9987, bf2fb1b0,
  58436eeb, fddf2431) appears in `lanes4.passes.tsv`, which sums the passes of finished submissions: the
  chain never finished once before the stall. Verified (grep of lanes4.passes.tsv).
- Its console code (kit listing, 1x1x1 thread, 109 lines, read in full): N = the same constant-buffer dword
  0x588 (table 0 entry +0x280) that 191 divides by; four counters c4, c5, c7, c10 = elements 4, 5, 7, 10 of
  the typed buffer at table 0 +0x0 (`buffer_load_format_x`, idxen); then seven `buffer_store_dwordx3` into
  the buffer at table 0 +0x20 (no index, immediate offsets):
  - +0: (c5 x N*N/32, 1, 1)   +224: (c4 x N*N/32, 1, 1)   +256: (c7 x N*N/32, 1, 1)
  - +96: (c5, 1, 1)   +288: ((c5+31)/32, 1, 1)   +320: ((c10+31)/32, 1, 1)   +384: ((c7+31)/32, 1, 1)
  191 divides its group x by N*N/32 (F1), so its record is one of +0, +224, +256: **x = (a probe count) x
  N*N/32**, y = z = 1. Nothing clamps the count. Verified (ISA read by hand).
- The counters: 185 `CS_Primary_Schedule` (32x1x1) does `buffer_atomic_add` into the typed buffer at its
  table +0xe0 (four atomics); 186 reads elements 3 and 6 for (c+31)/32 records. **None of 184, 185, 186, 183
  resets a counter** (read: no store of 0 to those buffers). So the counters are reset by something the
  game records outside these programs (a UAV clear, a copy from zeros, or a value write), every frame.
  Verified for the four programs; who resets them is OPEN (needs the run's resource identities).
- Consequences (inferred from the above):
  1. A record of [0, 0, 0] (or any y, z other than 1) is **never 183's output**: 183 always writes y = z = 1.
     So [0,0,0] / [0xFFFF0076, 0xFFFF0077, 0xFFFF0078] read at +0x248cdf5 are not records 183 wrote (F2: they
     were processor reads before any writer ran; and the 0x69 form is a compute-list call, not 191's).
  2. 191 on the card is stuck in a dispatch of x = c x N*N/32 groups (if 183 wrote the record) or of
     whatever the record's bytes held (if 183 ran no group). Since it is the chain's first run, a counter
     "grown over frames" is ruled out; the live cases are: (a) 183 ran 0 groups (its own record zero or
     unwritten), 191 reads stale bytes; (b) the counters' first contents are not zero (never cleared before
     the first use: the memory's old bytes, where the console's would be zero or cleared at creation);
     (c) N (cbuffer dword 0x588) unwritten or wrong, giving a huge N*N/32. A counter read through a null
     view reads 0 and gives x = 0, not a hang.
  3. The class to look for: what makes the counters and 183's own record valid before the chain's first
     run on the console (a clear at creation, a CPU write of zeros through the mapping, or a pass earlier
     in the frame), and whether that reaches the same bytes on ours.

### F5. The stall report now prints the arguments of the last indirect call the card began (committed 9f56f89)
- `passes.rs`: orch's run-wide progress buffer (8ffc4a9) widened from one word a record to 8: word 0
  the progress word as before; words 1-5 the last indirect call's arguments; word 7 its number from 1.
  `Rec::last_call`: with `VICTORY_PASS_TIMES=1` and `VICTORY_INDIRECT_LOG=1` both on, right before every
  ExecuteIndirect the card copies its 12-20 bytes of arguments and its number into the record's slot (two
  CopyBufferRegion, no new buffer: 8ffc4a9's per-recording cost is not brought back). Each call overwrites
  the last, so a stall reads the call the card is in (or the last indirect one before it).
- The stall report adds, after "card progress", one line a list: `last indirect call begun by the card:
  signal S: list L: call n of N (in mark m of M, pipeline P), kind K: [words] HUGE?` (or "none begun").
  For lanes4's stall that line names 191's call (mark 6) and its [x, y, z].
- `argcensus.rs` `by_processor`: custom heaps (write-back pages too) are copied by the card right before the
  call (F2's fix); only true read-back heaps are read by the processor. The census test expects that now
  and runs with pass times on (so it drives `last_call` through the census too); the passes test checks the
  slot reads call 3's [9, 1, 1] in mark 3 after the card ran a direct and a compute list. WARP, ok.
- The line also names the game's place the call came from (the wrapper's caller: X-446's object form or
  X-447's arena form) and the arguments' offset in the buffer, so 191's offset can be checked against
  183's record places (+0, +224, +256).
- What to read in the next run, 191's line, and 183's (list 103 is passed, so its slot holds its last
  call): 191 [x, 1, 1] with x huge: 183 wrote it, a counter or N is huge (F4.3). 191 with y or z not 1, or
  stale-looking words: 183 did not write it (read 183's own line: [0, ...] means it ran no group). 191
  [0, 0, 0]: 183's store did not reach where 191 reads (its view at table +0x20, or the offset).
- Also read `<run>.d3d-messages.tsv` for resource-state errors (538, 527) at CopyBufferRegion next to an
  ExecuteIndirect: the census's copies now run on the game's argument buffers (card-written ones too);
  WARP shows none, the card is unproven.
- Test: the census test has a card-written record left a UAV through the game's slot-26 route
  (`states::game_transition`), so the call's reads move it to indirect argument and copy source: no
  debug-layer error on WARP (direct and compute lists). (A barrier sent around the state model gives
  errors 538/527 on ExecuteIndirect's own read too, not only on the copy.)

### F3 update: the 0x69 signatures in lanes4 carry dispatch flags 0x0 (CLOSED)
- lanes4's slot-41 line: "console indirect argument type 0x69 (stride 12, dispatch flags 0x0)". So no
  thread-dimension bit: the three words are group counts, as ours reads them. Verified (lanes4.log).

### F1. Pipeline 191 has no loop, on the console or ours: the card can stay in it only through its group count
- Program: `indirect_light_probes:CS_Primary_GatherCopy_c93dd334_Wrapped`, key fddf2431db64cb7230295f4a2929b16d,
  container 6c989e22010797e2d29d784398d474c4 (x20 index.tsv; kit listing
  `C:\Claude\tools\gdkx\2026.10\dumps\6c989e22010797e2d29d784398d474c4.lst`). Verified.
- Group 8x4x1 (32 threads, wave32), 291 instructions, **no backward branch** (loop finder
  `lanes\i2-r3-loops.py`: none; read by hand: straight-line code with exec-masked border stores). Verified.
- Translated form (`run\native-cache-x20\shader\dxil\fddf2431….dxil`, disassembled with the SDK's dxc
  -dumpbin): 572 lines, **no loop, no step counter** (no `@steps`, no back edge; NumThreads (8,4,1)). Verified.
- What it does (console code, verified by reading): N = dword 0x588 of the constant buffer at table 0 entry
  +0x280 (s62); group id x divided by (N*N/32) gives a probe index p and a 32-thread tile in the probe; it
  reads p's packed (x, y) from the typed buffer at table 0 +0x0, copies 6 values per thread from the typed
  buffer at +0x60 into the one at +0x100, one thread per group also copies 3 per-probe values (+0x20, +0x40,
  +0x80 into +0xe0, +0x120, +0x140), then it reads one texel of the 2D texture at +0xa0 and writes it (with
  the probe's one-texel border, by exec masks on the edge threads) into the 2D UAV at +0x180. Fixed work per
  thread; the group count is the only thing that scales its time.
- A division by zero when N = 0 (constant buffer unwritten): GFX10 v_rcp of 0 then cvt gives 0xFFFFFFFF, a
  wrong probe index, not a loop (inferred from the ISA; the translated form uses udiv: DXIL defines udiv by 0
  as 0xFFFFFFFF). Not a hang either way.
- **So "the card is in pipeline 191" means its ONE indirect dispatch has a group count far past what the
  frame needs.** Direct list (type 0), so the signature is DISPATCH, not 0x69 (X-450: 0x69 only on compute
  lists). The PC's limit is 65,535 groups a dimension (`D3D12_CS_DISPATCH_MAX_THREAD_GROUPS_PER_DIMENSION`,
  d3d12.h, 10.0.26100.0; verified); an indirect count is not checked by the runtime and past the limit the
  behaviour is undefined (inferred: Direct3D 12 documents the limit for Dispatch; ExecuteIndirect's
  arguments are read by the card). A count like 0xFFFF0076 groups x 32 threads is ~1.4e11 threads: the card
  busy for minutes to hours, no fault, no device removal (consistent with lanes4: three stall reports agree,
  no removal).

### F2. The census's reads of these buffers do NOT show what the card read (a fault of my instrument)
- Every argument buffer in lanes4.indirect.tsv is `custom heap (CPU pages 3)` = write-back custom heap (the
  game's slot-26 heap properties, kept as CUSTOM by slot 24; verified in round 2). My round-2 rule reads
  those **by the processor** at submit and when done, not by a card copy before the call.
- For an argument buffer the card itself writes earlier in the same submission (culling output, X-452),
  "at submit" is BEFORE the writer ran, and "as the card left it" in a stall is whatever the memory held
  before the writer, if the writer has not run. So [0xFFFF0076, 0xFFFF0077, 0xFFFF0078] at site +0x248cdf5 on
  "game list 518" (not begun by the card) is the buffer's **old** content, not proof of what the 0x69
  dispatch will read. And [0,0,0] "read at submit and when done" in finished submissions is likewise
  inconclusive for card-written records. Verified from the code path (argcensus.rs `how`: Custom(3) ->
  Processor) and from lanes4 line 93653 (list 518 "not begun by the card").
- The pattern itself is a lead: 0xFFFF0000 | 118, 119, 120 are three consecutive small indices with a
  0xFFFF high half, not three group counts (a dispatch's x, y, z are not consecutive integers). Inferred:
  the bytes at that offset are some other record (an index list with a marker half), so either the game's
  writer has not written the record yet, or the offset points at the wrong place (see F3, open).
- Fix (below, being made): a custom heap with write-back pages is copied **by the card** right before the
  call like every other kind (no barrier: an untracked buffer, common or generic read; the copy promotes to
  copy source beside the call's indirect-argument promotion, both read states). Then every sample is what
  the card read, and a stall report can show the arguments of the dispatch the card is in.

### F3. The meaning of the 0x69 words on the console (from the driver; verified on 8092, round 2)
- `D3d12XboxComputeCommandList_ExecuteIndirect` 0x180020cb0: one PM4 DISPATCH_INDIRECT packet (type-3
  opcode 0x16) with the argument address = **offset + the resource's GPU address** (`param_5 +
  [[param_4 + 0x20]]`) and a dispatch initiator; MaxCommandCount and the count buffer are not used. The
  initiator ORs in the signature's dispatch flags (signature +0x10) when signature +0x6d bit 0 is set.
- So the three words are read by the command processor as DISPATCH_INDIRECT's x, y, z: **group counts**,
  unless the initiator's USE_THREAD_DIMENSIONS bit is set from the signature's flags, when they are thread
  counts (X-699 for the flag's meaning). No count, offset or clamp is applied by the driver beyond the
  address sum. Which signatures carry the flag: gfx logs each 0x69 signature's dispatch flags at slot 41
  ("console indirect argument type 0x69 (stride …, dispatch flags …)"); read that line in lanes4. OPEN.
- Ours answers 0x69 as a plain D3D12 DISPATCH signature (lib.rs `dev_create_command_signature`): if a 0x69
  signature has the thread-dimension flag, our card reads thread counts as group counts (x group size more
  work) — a candidate cause, to be checked against the slot-41 line.

### F6 (task 4). What a `VICTORY_D3D_GBV=1` run should be read for
- How it is on (verified, lib.rs device step ~line 486): only with the debug layer on (not
  `VICTORY_D3D_DEBUG=0`); the log says "GPU-based validation on (VICTORY_D3D_GBV=1)". Its messages go
  through the debug-layer ledger: each distinct one in full in the log its first three times
  (`d3d12 <sev> <id>: ...`), all of them in `<run>.d3d-messages.tsv` (count, first and last present, first
  full text). Our lists carry names ("game list N type T", "cut list N type T"), so a GBV message names
  the list, and the draw or dispatch by its index in it.
- Read it for, in this order:
  1. Any message naming the lists of the light-probe chain: "cut list 103" (184, 186, 185, 183) and
     "game list 62" (215, 191), or whichever lists hold pipelines 183/185/191 in that run (the stall
     report names them). Kinds that matter: a descriptor uninitialised / of the wrong kind / past the
     heap at table 0 +0x0 (the counters 183 reads, typed) or +0x20 (the records 183 writes, raw), or at
     185's table +0xe0 (the counters it adds to): a null or wrong view there is F4's "x = 0" or "record
     never written" case.
  2. A resource-state message at an ExecuteIndirect (the argument buffer not in INDIRECT_ARGUMENT, or
     still a UAV): 183's write and 191's read are in different lists of one submission; a missing
     transition shows here.
  3. Messages at the counters' reset, once it is found (F4.3).
  4. Everything else by count in the tsv, new ids first against a run without GBV.
- What it does NOT catch: an indirect count past 65,535 groups (nothing checks indirect arguments), a
  long or endless loop, a counter that is wrong but in bounds, raw-buffer reads past a view's end (GBV
  checks descriptors and states, not buffer bounds). So a clean GBV run does not clear F4.
- Expect the card many times slower with GBV (every shader instrumented): the stall, if it comes, may
  come at another submission; read the stall report's last-call line (F5) the same way.

### OPEN for the orchestrator's items 1 and 3
- Item 1, 191's call site: the census frames are offset by one (frame 1 is our listener), so "from" is
  the wrapper's return: +0x248cbc1 object form (X-446), +0x248cd0f arena form (X-447), +0x248cdf5 the 0x69
  arena form. Which of them issued 191's call, its buffer and offset: the next run's last-call line (F5).
  The game's own caller (frame 3) is not captured; the wrapper names the form, which is what X-447 needs.
- Item 3, the arena form's offset (X-447: offset = record GPU address - [0x1475df140]): ours takes the
  (resource, offset) the wrapper passes and maps it by `part_at` (indirect.rs `execute`). It is right if
  the base the game holds at [0x1475df140] is the GPU address we answered for that arena resource. Not
  checked here (needs the exe); the last-call line's offset against 183's places settles it for 191.

### Still to do (in order)
1. (Done: T2 result at the end.)
2. Who resets the light-probe counters each frame (F4.3): needs the run's resource identities; the next
   run's last-call line (F5) says first whether that is the case at all.
3. lanes1's three slow passes (776, 777, 794): written below in the round-3 notes; the per-pass group
   counts orch now logs will give their sizes.

## ROUND-3 TASKS 1-2 (lanes1: pipelines 776, 777, 794; submission 9251)

### T1. The three slow compute passes of lanes1, both halves
Console program: kit listing by container (`gdkx\2026.10\dumps\<container>.lst`), loops by
`lanes\i2-r3-loops.py` and by hand. Ours: `run\native-cache-x20\shader\dxil\<key>.dxil`, dxc -dumpbin.
- **777** `water_tessellation:CS_IndirectDrawInfo_Reset` (key 9001604c19935e3d70b1f20fb108734e). Console:
  group 1x1x1; two loops with constant bounds (16 and 5), 320 zero stores a group. Ours: the same bounds,
  plus the translator's caps (4,096 a loop, 2^20 steps in all). It cannot run away. Verified.
  Its 223 ms for 2 dispatches can only come from the group count; it ran on async compute queue 4, cut
  list 17. No dispatch over 65,535 groups a side in lanes1 (the dispatch-in-parts counter never fired;
  verified in lanes1.log). The group counts per pass were not logged in lanes1; orch now logs them.
- **776** `water_compressed_simulation_rendertarget:CS_MinMax_Float_DualPlane` (key d83d89bf6c050d538da65517276a6967).
  Console: group 16x16; loops N x N, N x N and N^2 with N = constant-buffer dword 2 (s34, through a table
  entry); N = 0 skips them. Ours: same loops, capped. Cost scales with N^2 per thread: a data trip count.
  The WARP hostile run (below) shows it slow on random bytes only (4,019-4,089 ms a group), as the
  console's code would be on those words: named, not a translation fault. Verified (listing + WARP run).
- **794** `WindNew:CS_ApplyAeroWakesToWindField` (key 77e8be7372d9290dc5d8d955217b43c9). Console: group
  4x4x4; outer loop up to a root constant (s6), each pass reading a 0x31c-byte record from a table-entry
  constant buffer; inner loop counted down from a record word (signed: zero or negative skips it). Ours:
  same, capped. lanes1's contract lines for its bindings: table 1 entry 0 expected 200 bytes, found 96;
  entry 1 expected a buffer, found a texture. So its records may be read past a 96-byte view (zeros on
  the PC: the loops skip) or from the wrong resource (a texture where a buffer is: words of the wrong
  thing feed the counts). Inferred: the binding contract fault is the lead for 794, not the loop.
- Fix by class (done in the test tree): `compute_reference.rs` `compute_programs_survive_hostile_data_on_warp`
  runs each compute program one group under random bytes, root limit 0, a 16-byte root view, no table
  views, all ones, all zeros; a group past 2 s on missing data (zeros, null views, short views) fails, a
  group slow on random or all-ones words alone is named as a data trip count. On the three: ran, 776 named
  (random bytes), no failure.

### T2. Submission 9251 (lanes1)
- Its only wait is on fe08, whose fence is at 4,620: satisfied. Its value write of fef8 is at its end.
  The waits on fe98 and ff00 are in 9252. So the card was inside 9251's own work, not blocked at a wait.
  Verified (lanes1 stall report, cells line).
- Its compute programs: 386 keys (`lanes\i2-r3-keys.txt`, made by `lanes\i2-r3-keys.py` from lanes1's last
  stall report; 946 passes, marks at 77, 730, 945; 647 compute rows). Each run under the hostile cases on
  WARP (T1's test with `VICTORY_HOSTILE_KEYS`): result below when it ends.

### T2 result: the WARP hostile run over 9251's 386 compute programs (verified; log `lanes\i2-r3-hostile-9251.txt`)
- 2,327 s, one seed. **Ran 100, failed 17, not run 266** (the harness cannot bind them: 146 a TextureCube
  heap view, 71 "the parameter is incorrect", 35 wave64 programs WARP cannot make (its lane count), 14 a
  root view without its console buffer). So this covers about a quarter of the submission.
- No program was slow on some cases and fast on zeros/null views (the "loop the missing data does not end"
  shape). The slow ones are slow on **every** case alike, zeros and no-views included (2-18 s a group):
  dba59a0d / ebeb3c5e ScreenProbes_ActivateProbes(Target) (88,917 / 88,485 instructions: size),
  dd607f04 ClusterLightsWorldSpace (2,345, 14 loops), 72620bc8 GenerateShadowMasks (5,650, 6 loops), three
  RaytracingResolve variants 7a917a50 / bbbeae40 / 88e59aeb (about 5,300, 39 loops), 5983aac1 FinalGather_0
  (2,172, 7 loops, 15-19 s), cfbf6573 SSSDilateFull_MipMaps (831, 8 loops). Uniform time means no trip
  count from the words; size explains the first two; for the rest, a loop that runs to the translator's
  2^20-step cap under any data is not ruled out (inferred; the listing per program says which).
- 8 lost WARP's process: exit 2173 (the debug layer's exit) for a1cc15ea weapon / 9971d766 / 90044b1b
  RaytracingResolve, 0fd3e17b Prop_BatchCull_ImposterOnly, 6f6e175b FinalGather_1, 4760171541 TemporalResolve2
  _Water; access violation in WARP (0xc0000005) for eb1c062c IrradianceCache_IntegrateIrradianceSH and
  0f42d8e0 ScreenProbes_Inject. Not read further (WARP faults, not shown to be ours).
- None of these is in the light-probe chain of F4 except eb1c062c (IntegrateIrradianceSH, lost on WARP).
- The test's rule (committed): a slow group fails only on "every word zero" or "no table views"; slowness
  where random or all-ones words remain is named as the data's trip count. On the three slow passes it
  passes (776 named).
- The mesh hostile test on WARP (lane G's) loses the same two programs (001776f8, 0019e77b; exit 2173) on
  orch's test file and on mine: pre-existing, not from these edits (verified by running both).
