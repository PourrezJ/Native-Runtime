# Lane E contracts: streaming, archives, textures, video, read-backs

**Totals: 113 rows (a slot range counted per slot): MATCH 80, MISMATCH 4, UNKNOWN 29.** Fixed: Q6, Q8, F4-F6 (lane/e-stream, the DirectStorage slots commit). (2026-11-28, lane/e-stream at 931a5f9, orch b7af204+.)

- **Asset counts are from the files' own tables.**
  - The 57 `.ttpf` files hold 1,026,890 chunks: 61.94 GB compressed, 151.59 GB decoded.
  - The 22 `.rpf` (RPF9) archives total 161.3 GB. Their tables of contents are enciphered past byte 0x40, so entry kinds and counts inside them are UNKNOWN until lane X names the cipher (row R2).
  - The game is 208.6 GB on disk.
- **How to read a row.**
  - "Game" is what the exe or the file promises or expects.
  - "Ours" is what stream answers or writes.
  - "Evidence" is a test name, a run, or a lane X ledger id. Exe addresses stay in `scratch\port\sites\`.
  - "Reach" says where a player meets it: D door, W world streaming while roaming, I interiors, V vehicles, C cutscenes (video and audio), M the map, All everywhere.
- **The queue.** UNKNOWN rows are the queue. The MISMATCH rows are listed first under "Fix queue".

## Fix queue (MISMATCH, by reach)
| Row | What | Reach | Fix (one place) |
|---|---|---|---|
| T6 | 2D swizzle modes 28 and 31 (512 KiB blocks) with mips: no chain is read (`Shape::of` gives None), so the texture is not converted. | W | The 512 KiB chain, from the kit's level offsets. |
| T12 | 96-bit formats (DXGI 5-8) are not in `layout::element`, so they are not read. | All | 12-byte elements: linear only, the kit's answer for them. |
| T13 | YUV and planar video formats (DXGI 100+) are not in `layout::element`. | C | Plane-by-plane layout, as XG gives per plane. |
| A3 | Audio streams are not decoded (VICTORY_SOUND off); that is lane A's half. | C, All | Lane A. Stream only serves the bytes. |

## 1. DirectStorage factory (IDStorageFactoryX2, from `xcrdapi.dll` DStorageGetFactory)
| Row | Slot | Game expects | Ours | Evidence | Status | Reach |
|---|---|---|---|---|---|---|
| D0 | DStorageGetFactory | A factory for the IID; called once | `get_factory` | census, `the_games_sequence_end_to_end` | MATCH | D |
| D1 | +0x00 QueryInterface | Same object for its IIDs | `query` | test | MATCH | D |
| D2 | +0x08 AddRef | Count | `add_ref` | test | MATCH | All |
| D3 | +0x10 Release | Count; freed at 0 | `release` | test | MATCH | All |
| D4 | +0x18 | Not called (census) | stop, E_NOTIMPL | census | UNKNOWN | - |
| D5 | +0x20 OpenFile(path, iid, out) | A file for `G:\` paths in the game folder; a Win32 HRESULT on failure | `open_file`; G: mapped; not-found gives 0x8007xxxx | census (4 sites), runs (79 files) | MATCH | D, W |
| D6 | +0x28 CreateStatusArray(capacity, name, iid, out) | An array of `capacity` entries, all complete at first | `create_status_array` | census, test | MATCH | D |
| D7 | +0x30 | Not called | stop | census | UNKNOWN | - |
| D8 | +0x38 | Not called | stop | census | UNKNOWN | - |
| D9 | +0x40 SetStagingBufferSize(0x2000000) | S_OK | `set_staging_size` (noted, no limit) | census | MATCH | D |
| D10 | +0x48 | Not called | stop | census | UNKNOWN | - |
| D11 | +0x50 CreateQueue(desc, iid, out) | A queue: capacity (batch + 63 = 4159), priority 2, name | `create_queue`; priority folded into class 2 | census, files-dstorage.md | MATCH | D |
| D12-D16 | +0x58..+0x78 | Not called | stop | census | UNKNOWN (5) | - |

## 2. DirectStorage file, status array, queue
| Row | Slot | Game expects | Ours | Evidence | Status | Reach |
|---|---|---|---|---|---|---|
| F1 | file +0x00 QI | | `query` | test | MATCH | All |
| F2 | file +0x08 AddRef (also held by each request) | | `add_ref`, and requests hold one | a8ee6f4 | MATCH | All |
| F3 | file +0x10 Release | | `release` | test | MATCH | All |
| F4 | file +0x18 Close | The handle closed; requests in flight finish | counted; the handle goes with the last release (requests hold one) | `the_file_slots_answer` (slot order inferred) | MATCH | All |
| F5 | file +0x20 GetFileInformation | Size and times | attributes, times, size (volume serial, links, index 0) | `the_file_slots_answer` | MATCH | All |
| F6 | file +0x28 GetHandle | The Win32 handle | the handle | `the_file_slots_answer` | MATCH | All |
| S1 | status QI, AddRef, Release | | ours | test | MATCH | All |
| S2 | status +0x18 IsComplete(i) | True once every earlier request of its queue is finished (submit order) | `is_complete` | lane A 32bb7da (x3) | MATCH | D, W |
| S3 | status +0x20 GetHResult(i) | The first failure among them, else S_OK | `get_hresult` | lane A 32bb7da | MATCH | D, W |
| S4 | status +0x28.. | Not called | stop | | UNKNOWN | - |
| Q1 | queue QI, AddRef, Release | | ours | test | MATCH | All |
| Q2 | queue +0x18 EnqueueRequest(req) | A 0x48-byte record (R1-R12); never fails | `enqueue_request` | `the_games_sequence_end_to_end` | MATCH | D, W |
| Q3 | queue +0x20 EnqueueStatus(array, i) | Entry i set when everything enqueued before it is done | `enqueue_status` | lane A x3 | MATCH | D, W |
| Q4 | Status supersession | An entry enqueued again before it settled: the newer wins | counted, the newer one | counter | MATCH | W |
| Q5 | queue +0x30 Submit | Starts what was enqueued | `submit` | test | MATCH | D, W |
| Q6 | queue +0x28 EnqueueSignal(fence, value) | Fence signalled after every earlier request | held, signalled (slot 10) in queue order, released | `a_signal_follows_its_requests_and_a_cancel_aborts` | MATCH | W |
| Q7 | queue +0x40 Close | Pending requests submitted | `close` (counted) | counter | MATCH | All |
| Q8 | queue +0x38 CancelRequestsWithTag | Matching requests cancelled and completed | unrun, E_ABORT in their status | same test | MATCH | W |
| Q9 | queue +0x48.. GetErrorEvent, RetrieveErrorRecord, Query | Not seen | stop | | UNKNOWN (3) | - |
| Q10 | Many queues | 17 queues made in the load, all real-time | per-queue lanes | files-dstorage.md | MATCH | D |
| Q11 | A worker panics | The queue goes on | `catch_unwind`, counted | a8ee6f4, lane A h5 | MATCH | All |
| Q12 | Zero-length or past-the-pool requests | Answered: S_OK or E_INVALIDARG | lane A h5, `pool.complete` bound | lane A 32bb7da | MATCH | All |

## 3. The request record (0x48 bytes) and its options
| Row | Field or option | Game sets | Ours | Evidence | Status | Reach |
|---|---|---|---|---|---|---|
| R1 | source = file (file object, offset, size) | Archive chunk positions | read with positional I/O | runs | MATCH | All |
| R2 | source = memory (option bit 22) | A processor address and size | `FROM_MEMORY` | counter, test | MATCH | All |
| R3 | dest = memory (address, dest_size) | The whole decoded chunk | written whole | test | MATCH | All |
| R4 | dest = page list (option bit 21, dest_page_offset low 16 bits) | Pages of the pool | `to_pages` | `mem_events_page_list_completion…` | MATCH | W |
| R5 | codec none | dest_size equal to source_size; a shorter source fails | DirectStorage's rule; longer counted | test | MATCH | All |
| R6 | codec zlib (bit 0) | The chunk's decoded size exactly | `inflate::zlib`, Adler checked | 3,000 sampled chunks | MATCH | All |
| R7 | codec BCPack BC1-BC7 (bits 1-4 = BC format) | The chunk's decoded size | `bcpack::decode` | 434 sampled chunks, bit for bit with the old decoder (`cases\stream`) | MATCH | W, I, M |
| R8 | BCPack BC2 (format 2) | No chunk of kind 2 in any file | decoder present, never fed | census (0 chunks) | UNKNOWN | - |
| R9 | transform (bits 5-7) for chunk kinds 9-13 | No chunk of kinds 9-13 in any `.ttpf` (rpf unknown) | stop, E_FAIL | census (0 of 1,026,890) | UNKNOWN | - |
| R10 | zlib together with BCPack | Never built by the exe's request builder | stop | X-343 | MATCH | - |
| R11 | intermediate_size | Ignored by us | not used | | UNKNOWN | All |
| R12 | tag, name | For cancels and error records | kept, not used (Q8) | | UNKNOWN | W |

## 4. Archives in the game's files (whole 208.6 GB, from their own tables)
| Row | Kind | The file promises | Count (files' tables) | Ours | Status | Reach |
|---|---|---|---|---|---|---|
| A1 | `.ttpf` RDS5 header: tag, entry count, 40-bit data size, u64 per chunk, 16 bytes | Chunk kind, position, start, padding per entry | 57 files, 62.2 GB, header read 57 of 57 | the game reads it; our decode follows each chunk | MATCH | W, I, M |
| A2 | chunk kind 8, zlib | Exact decoded size, Adler-32 | 918,223 chunks, 49.47 GB to 134.77 GB | R6 | MATCH | W, I, M |
| A3a | kind 1, BCPack BC1 | | 102,725 chunks, 11.15 GB to 15.34 GB | R7 | MATCH | W, I, M |
| A3b | kind 7, BC7 | | 5,167 chunks, 1.15 GB to 1.28 GB | R7 | MATCH | W, I |
| A3c | kind 5, BC5 | | 333 chunks, 0.06 GB to 0.08 GB | R7 | MATCH | W |
| A3d | kind 6, BC6H | | 268 chunks, 0.07 GB to 0.08 GB | R7 | MATCH | W |
| A3e | kind 4, BC4 | | 77 chunks | R7 | MATCH | W |
| A3f | kind 3, BC3 | | 35 chunks | R7 | MATCH | W |
| A4 | kind 0, raw | | 62 chunks, 0.02 GB | R5 | MATCH | W |
| A5 | kinds 2 and 9-15 | | 0 chunks | stop if asked | MATCH | - |
| R1x | `.rpf` RPF9 header (64 bytes: tag `9FPR`, three sizes, an 8-byte key or hash, two constants 0x47a00 and 0x150) | The table of contents that follows | 22 archives, 161.3 GB: levels 76.2, audio 28.5, story000 20.0, movies 8.8, core_bvh4 8.3, navmeshes 6.7, packs 4.8, anim 4.4, core_restofworld 1.3, shared_minigame000 0.8, data 0.5, shaders 0.4, textures 0.2, the rest under 0.2 | bytes served unchanged; the game parses them | MATCH (pass-through) | All |
| R2 | RPF9 table of contents past 0x40 | Enciphered (high entropy from byte 0x40) | entries UNKNOWN | the game deciphers it | UNKNOWN: cipher and entry kinds (lane X) | All |
| R3 | RPF entries' compression | zlib streams found on 16-byte lines: 1,057 in script.rpf's first 4.4 MB, 954 in common.rpf's first 6.6 MB | partial | requests R6 | UNKNOWN: whole-archive counts need R2 | All |
| R4 | Texture dictionaries (in the rpf), mesh, skeleton and animation (anim.rpf 4.4 GB), navmesh (6.7 GB), ray-tracing structure packs (core_bvh4 8.3 GB: 2,582 requests "stored ray-tracing structure packs" in gate5h) | Parsed by the game, or by rt for packs | counts UNKNOWN (R2) | bytes unchanged; rt lane for packs | UNKNOWN (5 kinds) | W, I, V |

## 5. Texture layouts and formats (what we convert)
| Row | Contract | Game | Ours | Evidence | Status | Reach |
|---|---|---|---|---|---|---|
| T1 | Layout word 0x100 or mode, as XG makes it | Mode chosen by XGSuggestSwizzleMode or the engine (mode or 0x100; arrays 0x10a) | `suggest_swizzle_mode`, `Shape::of` | census, kit sweep | MATCH | All |
| T2 | Layout 0 (UNKNOWN) at a streamed texture | Taken as 4KB_S (the header's mode byte is not passed) | 4KB_S, counted | about 990 game textures' sizes | MATCH (inferred) | W |
| T3 | 1D (dim 2), modes 0, 24, 27 | | element offsets as the kit's | `xg::tests` sweep | MATCH | All |
| T4 | 2D (dim 3), modes 0, 1, 2, 5, 6, 9, 10, 17, 18, 21, 22, 24-27 | | as the kit's, levels and tails | sweep; 433 read-backs both ways | MATCH | All |
| T5 | 3D (dim 4), modes 0, 5, 9, 17, 21, 24, 25, 27; 26 at 4 bytes or less | | as the kit's | sweep | MATCH | W |
| T6 | 2D modes 28 and 31 (512 KiB) with mips | | None: not converted | sweep | MISMATCH | W |
| T7 | 3D mode 26 at 8 and 16 bytes | The kit answers all ones (not a mode) | refused | sweep | MATCH | - |
| T8 | Modes the kit refuses for a dimension | Not console layouts | refused, counted | sweep | MATCH | - |
| T9 | Formats of 16, 8, 4, 2 and 1 bytes; BC 8 and 16 bytes (`layout::element`) | | sizes as the kit's | sweep over formats 61, 49, 28, 10, 2, 71, 98 | MATCH | All |
| T10 | Arrays: slice XOR in the XOR modes | | `Level.slice` | sweep | MATCH | All |
| T11 | Multisampled (samples over 1) | | `Shape::of` with samples; sample read gives E_NOTIMPL | | UNKNOWN | All |
| T12 | 96-bit formats (DXGI 5-8) | | not read | | MISMATCH | All |
| T13 | YUV and planar formats (DXGI 100+), and R1 / packed 4:2:2 (66, 68, 69) | | not read | | MISMATCH | C |
| T14 | Streamed level arrival: per range, tiles given at arrival | | reserved texture, held subs | `real_textures_reach_the_card_level_by_level` | MATCH | W |
| T15 | Small textures (whole texture within 64 KiB) | | placed at 4 KiB | `small_textures_are_placed_at_4_kib` | MATCH | W |
| T16 | Evicted levels written by the processor | | left out (TexRange.evicted) | `a_processor_write_converts_levels_no_file_filled` | MATCH | W |
| T17 | Per-format counts of the game's textures | In the texture dictionaries (R4) | UNKNOWN | | UNKNOWN | All |

## 6. The texture computer (xg_xs.dll)
| Row | Slot | Game uses | Ours | Evidence | Status |
|---|---|---|---|---|---|
| X1 | XGCreateTextureComputer (4 callers) | A computer for a 1D, 2D or 3D description | ours; unread layout gives the linear-layout fallback | census, sweep | MATCH |
| X2 | XGSuggestSwizzleMode | Mode when the engine's word is 0xff | ours | census | MATCH |
| X3 | +0x08 Release | | ours | census | MATCH |
| X4 | +0x10 GetResourceLayout (0x6c8 bytes a plane, 0x70 a level: offset, size, pitch) | | ours | sweep | MATCH |
| X5 | +0x18 GetResourceSizeBytes | | ours | sweep | MATCH |
| X6 | +0x20 GetResourceBaseAlignmentBytes | | ours | sweep | MATCH |
| X7 | +0x28 GetMipLevelOffsetBytes | | ours | sweep | MATCH |
| X8 | +0x30 GetTexelElementOffsetBytes | | ours | sweep | MATCH |
| X9 | +0x38 GetTexelCoordinate | | ours (compared where the kit's own answer reads back) | sweep | MATCH |
| X10 | +0x40 CopyIntoSubresource | Every level of every slice (+0x16f7100) | `rows_to_console` | read-backs test | MATCH |
| X11 | +0x48 CopyFromSubresource | | `console_to_rows`; one sample of a multisampled texture gives E_NOTIMPL | read-backs test | MATCH |
| X12 | +0x50 GetResourceTiling | 64 KiB tiling | ours; others E_INVALIDARG | census | MATCH |
| X13 | +0x58 GetTextureViewDescriptor | | E_NOTIMPL, counted | | UNKNOWN |
| X14 | +0x60 IsTiledResource | | false | | MATCH |
| X15 | +0x68 GetSwizzlePatternInfo | | `[u32::MAX, bw, bh, bd]` | | UNKNOWN (equation index) |

## 7. Video (bink2scarlett.dll, the game's own; 23 imports, 3 wrapped)
| Row | Contract | Game | Ours | Evidence | Status | Reach |
|---|---|---|---|---|---|---|
| B1 | BinkRegisterFrameBuffers | Planes per set (X-581) | planes recorded | `the_frame_buffer_struct_reads_as_the_game_fills_it` | MATCH | C, D |
| B2 | BinkDoFrameAsyncWait / BinkDoFrame | The set just written is the one before +0x14 | converted at each decode | proof counters (403 of 450 decodes) | MATCH | C, D |
| B3 | Planes that are stream's own streamed textures | Converted at the decode | 5727a3c (gate5h green) | test | MATCH | C, D |
| B4 | The other 20 Bink imports | The game's DLL answers | not ours | census | MATCH | C |
| B5 | Video containers in movies.rpf (8.8 GB) | Bink 2 files | counts UNKNOWN (R2) | | UNKNOWN | C |
| B6 | Bink audio (BinkSetSoundSystem: 0 call sites) | | lane A | | UNKNOWN | C |

## 8. Read-backs and write-backs (textures the card writes)
| Row | Contract | Game | Ours | Evidence | Status | Reach |
|---|---|---|---|---|---|---|
| W1 | Map, read mode (1) | The card's bytes in console layout at the game's address | read back (direct queue, enhanced barriers) | `read_back_gives_the_console_bytes` (4 cases, volume included) | MATCH | D, W |
| W2 | Map, write mode (2): FUN_140a05ce0's two cluster-grid volumes | The game writes; nothing reads through the map | read back first (safeguard), written back at the unmap | same test (write-back round trip) | MATCH | D, W |
| W3 | Write-mode texture that is not card-written (the second volume) | Converted at the unmap | `begin_wrote` | `a_mapped_texture_is_converted_at_its_unmap_and_at_a_bink_decode` | MATCH | D, W |
| W4 | Slot 62 copies out of a texture's home (lane C's `on_texture_copy_out`) | Bytes in console layout | hook not registered yet | | UNKNOWN | W |
| W5 | The read-back's reader tolerates a frame's lag (reader_ring) | Last frame's copy by design (X-704) | waits on the card at the map | | UNKNOWN (lag form not built) | W |

## 9. Audio
| Row | Contract | Status |
|---|---|---|
| A1 | audio.rpf, 28.5 GB: stream formats inside | UNKNOWN (R2) |
| A2 | Audio reads go through DirectStorage like any archive read | MATCH (R1-R6) |
| A3 | Decoding and playback (lane A) | MISMATCH (VICTORY_SOUND off: no decode) |

## Row counts
Counted from the tables by a script: each row's status cell, with a slot range such as "UNKNOWN (5)" counted per slot. The fix-queue table repeats MISMATCH rows and is not counted.

## Next: first-use checks (diagnostic builds) and their tests
1. A request whose decoded length differs from dest_size (zlib or BCPack): named with file, offset and kind. The test feeds a short chunk.
2. A status entry set out of submit order. The test enqueues two and finishes the second first.
3. A texture layout or format `Shape::of` cannot read (T6, T12, T13): its description named once per shape. The test uses a 96-bit format.
4. Any DirectStorage slot that is a stop (D4, D7, D8, D10, D12-D16, F4-F6, Q6, Q8, Q9): its first call named with the caller. The test calls each through the vtable.
5. A read-back or write-back failure, with the texture and the lock record.
