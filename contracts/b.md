# Contracts, lane B (memory): every memory call and assumption the game makes of us

**Totals: 44 rows: 30 MATCH, 1 MISMATCH, 13 UNKNOWN.** (lane/b-mem 8ea383e, 82d540c)

First-use checks in code (crates\mem\src\contract.rs, diag and test builds, or VICTORY_CONTRACTS=1): rows 1.1, 1.4, 1.9, 5.3, at the first four calls per call site; a mismatch is a log line `mem: contract <row> at <site>` and a counter `mem: contract mismatch <row>`, never a stop. Test: a_map_that_breaks_its_contract_is_named.

Status rule (as lane A's): MATCH = the exe's side is read (LEDGER row, or kit header), our answer
meets it, and a unit test of mem (crates\mem\src\tests.rs, tests\boot.rs, tests\gaps.rs) exercises
it; MISMATCH = the exe's side is read and our answer does not meet it; UNKNOWN = the exe's side is
unread, or no test proves ours. Ordered by what play reaches after the door: streaming while
roaming first, then interior and vehicle loads, save and load, then boot-only rows.

| area | rows | MATCH | MISMATCH | UNKNOWN |
|---|---|---|---|---|
| 1 streaming pool while roaming | 12 | 9 | 1 | 2 |
| 2 loads (interiors, vehicles, cutscenes): allocators, frees | 9 | 6 | 0 | 3 |
| 3 budgets and statistics the game reads and acts on | 8 | 5 | 0 | 3 |
| 4 save and load | 2 | 0 | 0 | 2 |
| 5 classes, addresses, protections (boot, held all game) | 13 | 10 | 0 | 3 |

## 1 The streaming pool while roaming

The pool does not grow or shrink. It is made once: physical pages 0x380 for the pool size, a linear
view and the two windows (X-76, X-362). Roaming is the game's own buddy allocator over the window
(X-555..X-557, game memory only) and its mapper remapping 64 KiB tiles through
XMemMapPhysicalPagesScatter (X-140, X-364). So "growth and shrink" is maps and unmaps at
run time, not allocation.

| # | call or assumption | the game expects (exe) | we give | evidence (tests) | status |
|---|---|---|---|---|---|
| 1.1 | Scatter(vas, count, pages) result | 0 = failure → int3 (X-73) | 1 unless a page is not ours; a map of an unknown page returns 0 (the console's failure) | scatter_maps_and_zero_unmaps | MATCH |
| 1.2 | Scatter page 0 / pages null | unmap that entry / every entry (X-73; FUN_140b18dc0 passes null with the queued count) | page 0 or null array unmaps that entry | scatter_maps_and_zero_unmaps (page 0 and the null array) | MATCH |
| 1.3 | Scatter, the same va twice in one call | the later page wins (X-73: duplicates collapse) | entries in order, so the later one is mapped last | a_scatter_naming_one_address_twice_keeps_the_later_page | MATCH |
| 1.4 | Page values in the 21-bit field | multiples of 16, below 2^25 (X-76) | page numbers from 1, << 4 | page_numbers_fit_the_games_field | MATCH |
| 1.5 | One page seen at its CPU-window and GPU-window tiles | the two windows alias one physical page (X-74, X-140: type 0 maps both) | one section viewed at both; one window when VICTORY_MEM_ONE_POOL_WINDOW=1 | one_page_shows_at_every_address_it_is_mapped_at, a_gpu_window_does_not_share_another_threads_window | MATCH |
| 1.6 | A partial unmap keeps the rest | tile by tile (X-140) | page-granular unmap | a_partial_unmap_keeps_the_rest | MATCH |
| 1.7 | Listeners see every map and unmap (stream's homes over the window follow the tiles) | (ours: stream must see each tile change) | events fired after the state lock | listeners_hear_maps_and_unmaps, a_listener_that_locks_does_not_stall… | MATCH |
| 1.8 | A page shown on the card and in PC memory (fenced form: a map into a range on the card) | one physical page, coherent at both addresses (console unified memory) | two copies: writes to one are not seen in the other (counter "pages shown both on the card and in PC memory") | counter only | MISMATCH (fenced form only; VICTORY_MEM_POOL_IN_PC=1 has no card ranges) |
| 1.9 | Window base and size multiples of 64 KiB; page count < 2^21 | X-555 (buddy init, links 21 bits) | VirtualAlloc2 placeholders at 64 KiB granularity; 21-bit guard in pages.rs | regions_are_64_kib_aligned_and_the_graphics_heap_is_below_4_gib; first-use check 1.9 | MATCH |
| 1.10 | The pool's linear view, all pages mapped at once | XMemMapPhysicalPages(view, n, pages) ≠ 0 (X-362, int3) | one map of n pages | the_boot_sequence_is_answered_without_a_stop | MATCH |
| 1.11 | Copy queue slot 31 after a scatter (the GPU copies tiles) | (lane E's: DirectStorage-side copy) | stream | lane E's table | UNKNOWN (lane E) |
| 1.12 | A map under a live placeholder-area resource | (theory: never) | counted ("page maps and unmaps under a live placeholder-area resource") | counter; no exe reading | UNKNOWN |

## 2 Loads: interiors, vehicles, cutscenes

| # | call or assumption | the game expects (exe) | we give | evidence (tests) | status |
|---|---|---|---|---|---|
| 2.1 | XMemAlloc / XMemFree | through the title's hook table `__XMemAllocationHooks__` (X-5, X-252) | read from the export once mapped; before it, XMemAllocDefault | alloc_goes_to_default_then_through_the_hooks | MATCH |
| 2.2 | XMemAllocDefault alignment | the default node's callers (X-252): alignment not read | VirtualAlloc: 64 KiB granularity | no exe reading of alignment | UNKNOWN |
| 2.3 | XMemFreeDefault | frees what AllocDefault gave | VirtualFree(MEM_RELEASE) | alloc_goes_to_default… | MATCH |
| 2.4 | The game's VirtualFree over our regions (release 0x8000, decommit 0x4000) | Windows' own behaviour (the import is Windows'); the address may come back at once | regions and homes forgotten at once, before Windows | a_game_virtual_free_forgets_the_region_and_its_homes | MATCH |
| 2.5 | Placeholder splits and joins (VirtualFree 0x8002, 0x1) | real Windows placeholders (X-75) | our placeholders are Windows placeholders; nothing of ours changes | the_card_reads_game_addresses_at_their_homes (splits), a_game_virtual_free… | MATCH |
| 2.6 | What the game reads after a free | (exe unread: whether any reader touches memory after VirtualFree / XMemFree / an unmap) | Windows' fault on a freed page; an unmapped placeholder page faults too | none | UNKNOWN (ask lane X) |
| 2.7 | A page unmapped then mapped again at once (tile reuse) | the new page's bytes (X-140) | the new page's view; homes over it follow (stream's listener) | listeners_hear_maps_and_unmaps | UNKNOWN (no test of a home's bytes after a remap) |
| 2.8 | malloc / free / realloc / calloc (crt), memcpy etc. | Windows' CRT (imports the game binds to the PC's) | the PC CRT | windows import | MATCH (not ours) |
| 2.9 | XMemFreePhysicalPages | 1 (teardown and the graphics heap's failure path, X-550) | 1; pages not ours counted in the log | freed_physical_pages_leave_the_count_and_new_pages_are_zero | MATCH |

## 3 Budgets and statistics the game reads and acts on

| # | call or assumption | the game expects (exe) | we give | evidence (tests) | status |
|---|---|---|---|---|---|
| 3.1 | XMemGetWorkingSetStatistics(0x2000000a = tools + kernel pool) | kit struct (xmem.h): +0x10 ToolsLimit, +0x18 ToolsUsed, +0x48 KernelPoolUsed, +0x4c KernelPoolLimit. FUN_142215fd0 (X-422): two snapshots; if +0x4c is equal in both, or +0x4c − +0x48 < 16 MiB → XMemTransferMemory(ToolsToSystem, min(roundup_2MiB(+0x10 − +0x18), 16 MiB)); 0 from either call → int3 | since 8ea383e the kit's struct: title limit and use from physical memory, tools 0 of 0 (the transfer asked is 0 bytes), kernel pool limit 256 MiB with 0 used, our physical page count, the peak (before: commit figures in the tools pair, kernel pool 0) | the_memory_questions_get_this_pcs_figures (each offset) | MATCH |
| 3.2 | XMemGetWorkingSetStatistics(0x20000001 = title) | +0 GameLimit − +8 GameUsed compared with 100 MiB in the device-removed handler (B-01.7, X-423) | total physical − physical in use | the_memory_questions… | MATCH |
| 3.3 | XMemIsToolsMemAvailable | non-zero, else int3 (B-01.8) | 1 | the_boot_sequence… | MATCH |
| 3.4 | XMemTransferMemory | non-zero, else int3 (X-422) | 1, nothing moved | the_boot_sequence… | MATCH |
| 3.5 | The loader's budget word [0x149C3E060] | the game's own value (6,236 MiB on Series X), read at 7 places, also the pool's size base (X-289, X-323) | kept as the game wrote it (VICTORY_LOADER_WORD=follow: the old lowering) | the_word_follows_the_card_and_never_passes_the_games_value | MATCH |
| 3.6 | The nine budgets at 0x1498D26E0 | set by the game itself (X-31) | untouched | — | UNKNOWN (no test that nothing of ours writes there) |
| 3.7 | GlobalMemoryStatusEx (Windows import, 1 site) | what the game does with it: unread | Windows' figures for this PC | — | UNKNOWN (ask lane X) |
| 3.8 | XMemVirtualQuery (XboxBvhBuilder.dll) | XMEM_BASIC_INFORMATION: Windows' 0x30 bytes, then flags and tag (kit xmem.h) | Windows' answer, class flags of our region or 3 (graphics) for other committed memory | virtual_query_answers_the_consoles_shape | UNKNOWN (what the builder does with flags 3 is unread) |

## 4 Save and load

| # | call or assumption | the game expects (exe) | we give | evidence (tests) | status |
|---|---|---|---|---|---|
| 4.1 | Save buffers | XMemAlloc / malloc (rows 2.1, 2.8): no memory call of its own found | as 2.1 | lane A's save rows | UNKNOWN (no exe reading of the save path's allocations) |
| 4.2 | Loading a save into the world: the pool and heaps reused, no new region | (exe unread: whether a load re-runs FUN_141e6c110 or the graphics heap's setup; X-76 says the pool is made once and returns 0 if set) | a second pool gets plain PC memory (gap, counted) | gaps.rs (counter) | UNKNOWN |

## 5 Classes, addresses, protections (made at boot, held all game)

| # | call or assumption | the game expects (exe) | we give | evidence (tests) | status |
|---|---|---|---|---|---|
| 5.1 | XMemVirtualAlloc's 23 sites, 15 (type, attributes, protect) triples | exactly the table (X-70); result tested against 0 (17 sites; 6 inferred) | each triple a class with a home | the_boot_sequence…, the_memory_line_counts_by_kind | MATCH |
| 5.2 | protect is a dword (upper half of the slot undefined) | X-70 | read as u32 | the_boot_sequence… | MATCH |
| 5.3 | Flag bit 2: below 4 GiB, only for 0x7 and 0x27 (the graphics heap) | B-01.16 | MEM_ADDRESS_REQUIREMENTS below 4 GiB | regions_are_64_kib_aligned_and_the_graphics_heap_is_below_4_gib; first-use check 5.3 | MATCH |
| 5.4 | The graphics heap: placeholder of the sum, split by four VirtualFree(…, 0x8002), five parts in address order, one physical allocation (0x280), five maps in the order p3, p4, p0, p1, p2 | X-75 | placeholder, parts kept as the game's splits, one buffer over the heap (or PC memory opened, IN_PC) | the_card_reads_game_addresses_at_their_homes, pool_in_pc… (ignored, own process) | MATCH |
| 5.5 | The boot pair: CPU window (0x21, 0x4) and GPU window (0x3, 0x801), (2 \| !small) << 33 bytes each | X-74 | placeholders of that size; the GPU window shares the CPU view (one window) | a_gpu_window_does_not_share… | MATCH |
| 5.6 | The pool view without a device: both halves released, one window (0x23, 0x2004) | X-76 (the branch on 0x148759d00) | ours: the device is there first, so the device branch | the_boot_sequence… | MATCH |
| 5.7 | The coherent pools (0x183, 0x22004) for budgets 0, 4, 5 | X-74 | PC memory opened for the card (slow form) | the_card_reads… (case 0) | MATCH |
| 5.8 | The write-only pool (0x283, 0x2404) for budget 2 | X-74 | GPU upload heaps under the fence, or PC memory opened (IN_PC) | pool_in_pc… | MATCH |
| 5.9 | Write-only commit, uncached (0x20401000, 0x283, 0x42404): 64 KiB, CPU memset, the frame-gate cell, int3 on failure | X-551 | a GPU upload heap (card), or PC memory (IN_PC) | pool_in_pc… (uncached commit) | MATCH |
| 5.10 | Large or 64 KiB page attribute (0x20000000) | the console's page size: any reader of page size? unread | served on 4 KiB pages (counted) | — | UNKNOWN |
| 5.11 | Zero fill: physical pages new from XMemAllocatePhysicalPages | (exe: the game zeroes its own bookkeeping, X-363; whether it relies on zeroed pages is unread) | zero: every allocation is a new section | none | UNKNOWN (ask lane X: does any reader rely on zeroed new pages) |
| 5.12 | XMemAllocatePhysicalPages result and count | exactly 1 and count unchanged (FUN_145eb2780), else int3; ≠ 0 elsewhere (X-71) | 1, count unchanged; past the 21-bit field: 0, count 0 (unreachable: 128 GiB) | the_boot_sequence… | MATCH |
| 5.13 | XMemAllocatePhysicalPages at 0x142216493 (flags 0x180) | not read (X-71) | as 5.12 | — | UNKNOWN (ask lane X; it is beside the tools-transfer function, so it may run in play) |

### The MISMATCH rows
- 1.8: two copies of a page in the fenced form. Fix by class: IN_PC as the default (pending the
  in-world frame), or no card ranges over pool pages.
- 3.1: fixed in 8ea383e (now MATCH).

### Questions for lane X
1. 2.6: does any reader touch memory after VirtualFree, XMemFree or an unmap (and expect what)?
2. 3.7: what does the one GlobalMemoryStatusEx site do with the figures?
3. 4.2: does loading a save re-run the pool's or the graphics heap's setup?
4. 5.11: does any reader rely on new physical pages being zero?
5. 5.13: what does the 0x180 physical allocation at 0x142216493 do, and when does it run?
