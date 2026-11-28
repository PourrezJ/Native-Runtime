# What every program's registers hold at entry, from the kit compiler's own listings (lane X, GDK-KIT job)

Ledger: X-644 (entry state and the refusal join), X-645 (vertex format 50).

## Read this first: the listings describe the container's compile, which is not the code the game runs
- **The runtime code differs from the listed code.** The archive's program code is what records run and what lane D lifts: E.code(ci), keyed by FNV of its bytes. It is a **different compile** from the main program in the container that the kit dumps.
  - A random sample of 400 index.tsv keys (PS 180, PRS 140, CS 51, VS 29; work/kit/samecode.py): **all 400 differ** after the first 24 bytes, which are the hash nops.
  - For example, code 46 runs `s_mov_b32 s10, s9` where the listing has `s_mov_b64 s[14:15], exec`.
- **ENA does not follow the listing's ADDR.** Over the 790 distinct (pixel code, ENA) pairs in the 0x4005d808 records (work/kit/addrena.py):
  - 505 records have ENA equal to the listing's ADDR;
  - 284 have ENA bits that the listing's ADDR lacks. Example: code 46 has ENA 0x8002 (persp_center + pos_fixed_pt), while its container lists ADDR 0x302 (persp_center + pos_x/y float).
  - That is the D-11 finding that v3 is read as two u16 halves. The archive compile uses fixed-point position where the container compile uses float.
- **What carries over to the archive code:**
  - the conventions, which are hardware and compiler rules: user SGPRs from the root rows, s0..s7 reserved, prim_mask after the user registers, VGPRs ordered by the input-address bits, VS v0/v3;
  - very likely the root-row mapping per program, since the root signature is the same and both read s9 for table 1 in the examples.
- **What does not carry over:** per-program ADDR, the registers read first, and every instruction offset. For the archive code these must come from the record or packet and from the archive code itself.
  - The record's +0x5c is not ADDR: it equals +0x58 in only 1,271 of 9,280 records.
- **Consequences for the classes below:**
  - "written before read" and "past the ADDR layout" are judged on the container compile, so they are **not valid for lane D's code**. Their cause is open.
  - The pixel-input class names use the container's ADDR, so they are only as good as ADDR ≈ ENA for that program. That holds in 505 of 789 pairs.

## Inputs and outputs
- **Dumps.** All **25,331** distinct containers (the 26,503 archive entries), dumped by `dxc.exe -dumpbin` at idle priority. 0 failures, 1,224 s, 5.4 GB.
  - Location: `C:\Claude\tools\gdkx\2026.10\dumps\<container hash>.lst`. They are game-derived, so they stay out of git.
  - Script: `work\kit\dumpall.py`.
- **Parse.** `work\kit\kitparse.py` writes `work\kit\kit.pkl`: 25,526 stage records. Each record holds:
  - every scalar field and every hardware register block with its named bit fields;
  - rootsig_layout, used_resource, input/output semantics and entries;
  - bound and dynamic descriptor loads with instruction offsets;
  - the scalar registers read before written in the main program.
- **Tables.** `work\kit\kitentry.py` writes:
  - `answers\all-entry.tsv`: 21,511 of the 21,522 index.tsv keys. The other 11 have no listing.
  - `answers\scene-entry.tsv`: 3,794 of the 3,795 scene keys.
  - `answers\entry-refusals.tsv`: the join with lane D's refusals.
- **Columns, one row per key and hardware stage:**
  - program, container, lane D stage, hw/dx stage, VGPR/SGPR counts, wave32;
  - **user SGPR count and base**;
  - **user registers `sN=root type/slot`** and **heap pointers**;
  - bound descriptor loads (`offset:class:index:space:kind`), dynamic load count, used resources;
  - for pixel programs: **SPI_PS_INPUT_ADDR** and the **VGPR layout it implies** (`vN=input`) and the input semantics;
  - the SGPRs read before written (`sN@offset:op`) and the instruction count.

## Entry conventions: from the listings, and proven by compiling probes with the kit compiler (work\kit\probe\)
- **Global self-check** over all 25,526 listed stages: every register read before it is written is either a root row, the pixel state word or prim_mask, a merged-stage system register, or a compute/VS system register after the user registers. The exceptions:
  - **VS:** 1,576 reads of s0..s7, all reserved system user data. One is the fetch-shader address used by `s_swappc_b64`: VS also reserves s0..s7.
  - **ES/GS (legacy, not NGG):** 706 reads in the user range that match no row. **The +8 base is unverified for ES/GS.**
  - **PS/PRS/CS/VS:** 775 reads past the system registers, deep in the code (for example at +0x1e20). These are misses of my scan's destination parsing, not inputs.
  - Result: the convention is checked for PS, CS, PRS and VS. ES and GS stay open.
- **User SGPR base:**
  - Pixel, compute and VS: allocated_offset is the physical SGPR. Rows start at s8; s0..s7 are reserved, and **s0 = the pixel state word** (the listing's own comment).
  - Merged stages (PRS mesh/NGG, ES, GS): user data start after 8 system SGPRs, so the physical register is allocated_offset + 8. s3 is merged_wave_info.
  - Check: a mesh program's code reads s17/s19/s20/s23/s24 for slot 1, the root descriptor, and the resource and sampler heap pointers, at allocated offsets 9/11/12/15/16.
- **Heap base addresses** are their own root rows: `DX12_RESOURCE_HEAP_PTR` and `DX12_SAMPLER_HEAP_PTR`, one user SGPR each. In 1,500 listings they appear 1,272 and 1,257 times. This is the old translator's "two heap bases" lead, now with exact registers per program.
- **Pixel, the SGPR after the user registers** is prim_mask, the m0 source. The probe ps_in.hlsl shows `s_mov_b32 m0, s12` with user_sgpr 12.
- **Pixel VGPRs are laid out by SPI_PS_INPUT_ADDR, not ENA.**
  - In the probe, ADDR 0x1c22 = persp_center, linear_center, pos_z, pos_w and front_face. persp_center is not used, yet it still occupies v0/v1. linear i/j are in v2/v3, pos_z in v4, pos_w in v5 and **front_face in v6**, read as a whole VGPR (`v_cmp_ne_u32 vcc, 0, v6`).
  - Each game listing carries its own ADDR, and the layout column is computed from it.
  - This matters for D-11: a layout built from ENA alone is off whenever ADDR ≠ ENA.
- **VS (hardware VS):** v0 = SV_VertexID and **v3 = SV_InstanceID**, with vgpr_comp_cnt 3. Probe vs_inst.hlsl: `v_cvt_f32_u32 v0, v0` and `v_cvt_f32_u32 v1, v3`.
- **Root constants:** they arrive as user SGPRs (`DX12_ROOT_CONSTANT` rows). RegisterSpace is 0 (X-636).

## Lane D's "reads input register sN / vN" refusals, named (5,351 of 5,354 joined; 722 scene)

| count (scene) | stage | what the register is |
|---|---|---|
| 1,227 (182) | PS | **prim_mask**: the SGPR right after the user registers, which the program copies into m0 for interpolation |
| 1,186 (141) | PS | **a root constant** (user SGPR, DX12_ROOT_CONSTANT row) |
| 1,038 (52) | PS | **pos_z** (SV_Position.z), at its ADDR-layout VGPR |
| 461 (81) / 113 (7) | PS | **persp_center j / i** (barycentrics) |
| 343 (28) / 68 (0) / 32 (6) | PS | **pos_y / pos_x / pos_w** |
| 387 (106) | PS | **written earlier in address order in the container compile** (mostly s1..s7). The cause is open: lane D's code is the archive compile, see the top section |
| 185 (15) | PS | VGPRs past the container's ADDR layout (v67..v72, v132). Not an input by the container's layout; the cause is open for the archive code |
| 302 (102) | VS | **v3 = SV_InstanceID** |
| 9 (2) | CS | thread id y/z, v4, v16, one root constant, one written before read |

Every row, with its program key and details, is in `answers\entry-refusals.tsv`. The class column lists the root slot and dword for user registers, and the ADDR value for pixel inputs.

## For the lifter (lanes D, G, H)
- Take the user-register map and the pixel layout from `scene-entry.tsv` / `all-entry.tsv` rather than inferring them:
  - user register `sN` comes from `root type/slot` (base 8 for merged stages);
  - the pixel VGPRs come from the ADDR layout;
  - prim_mask is at s(user count) for pixel programs.
- Root constants (X-636) are lifter work. The "written before read" and past-the-layout classes are open (see the top section).
- Other refusals that name registers, about 330 rows ("s_buffer_load … through sN (HeapDesc…/Root(3,0)), not a known buffer descriptor" and "lane mask sN used as data"), are not joined yet.
  - Every listing names each descriptor load by instruction offset (bound_descriptor_loads, dynamic_descriptor_loads), but those offsets are the container compile's.
