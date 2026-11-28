# Shader parameter records in shaders.rpf (lane X, for the orchestrator and lane D)

Facts are in LEDGER X-625..X-628. Scripts are in `exe\work\sp\`: `sgd5.py` walks an SGD5 entry, `params.py` writes the tables, and `check.py` checks registers against root signatures.

Tables:
- `exe\answers\scene-params.tsv`: the scene set, 234,436 rows. It covers 3,707 of the 3,795 scene program keys; the rest have no container (they are not in containers.tsv's program keys).
- `exe\answers\all-params.tsv`: every one of the 26,503 programs (1.43 M rows), with the program keys joined by commas.

## 1. The record around each program
The exe's own loader reads it like this. FUN_142499630 compares "SGD5" at 0x14249972a; FUN_142499e50..FUN_14249a300 read the six program groups; FUN_14247f590 reads one program.

```
SGD5 file: "SGD5" | u64 | u32 n, n x {u32 len, bytes} | u32 len, shared bytes
           | 6 groups (vertex, pixel, geometry, -, -, compute): u32 count, count x program
           | u32 effect count, effects
program:   u8 name length, name ("<entry>_<8 hex>_Wrapped") | u8 version (> 0x42: second form)
           | u32 size, the 0xDCE7 container | u64 hash (the loader's dedupe key)
           | 0x90 bytes (two 0x44-byte parts + 8; stage flags, no register map)
           | u32 size, parameter block (kept at program object +0xd8)
parameter block: u16 nparams | u16 nmembers | u16 | u16 block size
           | nparams x 0x18 parameter records | nmembers x 0x18 member records | 1 byte
```

**What precedes the program name:** the previous program's parameter block. The name is the first field of the program's own record.

**Coverage:** the entry at 0x9000 holds 24,804 programs and the entry at 0x10287000 holds 1,699. Each program sits at the same offset and name as in lane D's containers.tsv (entries 2 and 1). That file supplies the program keys, joined through the HASH chunk = layout hash (X-283).

**Parameter record (0x18 bytes):**

| at | field |
|---|---|
| +0 | u8 kind. Bits 4-5 are the class: 0 SRV, 1 UAV, 2 sampler (none in our archive), 3 constant buffer; FUN_14247f590 makes the same split. Bit 7 on a constant buffer means root constants; on an SRV it means register + 256. The low bits give the resource form, as seen with names: 0x02 textures (DiffuseTex, DepthMap), 0x42 (g_BlueNoise, g_AmbientMap), 0x05 the gShaderLibData_* buffers, 0x01 (LightAtlasModeOffsets), 0x07, 0x82/0x85/0x87 |
| +1 | u8 (0x04 or 0x01) |
| +2 | u16 register (plus 256 when bit 7 is set) |
| +4 | u8 member count |
| +5 | u8: bits 6-7 register space; low bits stages (1 vertex, 2 pixel, ...) |
| +6 | u16, meaning open (it is not the member order) |
| +8 | u32 |
| +0xc | u32 size in bytes (constant buffers and root constants) |
| +0x10 | u32 name hash: joaat of the lower-case name |
| +0x14 | u32 (equal to the name hash for most kinds) |

**Member record (0x18 bytes):**

| at | field |
|---|---|
| +0 | u32 type: 0x0e float4x4, 0x0c float4, 0x0b float3, 0x0a float2, 0x09 float; 0x05, 0x01, 0x00 are 32-bit scalars |
| +4 | u32 byte offset |
| +8, +0xc | u32, u32 |
| +0x10 | u32 name hash |
| +0x14 | u32 |

Which record owns which members:
- **Owners:** every record with a member count owns members. Constant buffers and root constants come first, by register; then the other counted records (structured buffers), by register.
- **Counts:** each owner takes its count in turn.
- **Checks:** the counts sum to nmembers in all 26,503 programs, and all 1,018,042 member offsets of sized buffers fall inside their buffer.

### Validation
- **Against the root signature:** this is the same input the lifter uses (rootsig.rs), checked on 6,000 programs; every record found its declared range of the right type and space.

  | records | checked |
  |---|---|
  | kind 0x05 SRVs | 38,289 |
  | constant buffers | 12,105 |
  | UAVs | 509 |
  | bit-7 SRVs, at register + 256 | 1,622 |
  | root constants (record 244..247 = root-constant register 500..503) | 6,034 |

- **Against lane D's layout records** (lane-d-layout-samples.txt), three programs, register for register:
  - **PS_PedEntityMaskD_2c5d182d:** all ten 0x41 SRV records (registers 28, 76, 13, 7, 113, 150, 71, 134, 114, and 8 in space 1). They are our `#3b316b01`, `#598ead6b`, `gShaderLibData_PerFrame`, `#e9da8713`, `#bc851c9b`, `#db78ddc9`, `g_bufferTextureDepthGlobal`, `g_bufferTexture3Global`, `#0f0a6594` and `gShaderLibData_PerBatch`.
  - **PS_DeferredPedDecalTextured_fd06adc1:** 29, 147, 12, 13 and 33 directly; 0x108 and 0x10a are our bit-7 SRVs 8 (`#c5aebaa6`) and 10 (`g_projDecalData`) plus 256.
  - **ptfx_PS_alphathreshold_mv_uvdistort_nolocallights_aba1527f:** 159, 89, 156, 12, 13 and 23 (`g_ambientCube`).

## 2. The table (scene-params.tsv)
Columns: program key, program, stage group, parameter (name, or `#hash` where unknown), kind (srv / uav / cbuffer / root constants / variable), kind code, register (as stored: add 256 when the kind has bit 7), space, stage bits, buffer (for variables), size (bytes; for variables, from the type), offset (variables).

Scene rows by kind:

| kind | named | hash only |
|---|---|---|
| SRV | 17,775 | 52,358 |
| UAV | 1,001 | 3,204 |
| constant buffers | 3,693 | 6,788 |
| root constants | 0 | 2,395 |
| variables | 69,437 | 83,122 |

Samplers don't appear as records here: our archive keeps them in its separate sampler-name table.

## 3. Entry registers
- **Not given directly:** the table gives each parameter's register and space, which is the root-signature binding. It does not give the user SGPR or VGPR a value arrives in, and the 0x90 block holds stage flags, not a register map.
- **What it adds to lane D's records:** lane D's layout records already carry the register (field 3 of each 0x41 record), so they now join to names exactly. The table also gives each root-constant block's own declaration: register b500.. (stored as 244..), its size, and its members' types and offsets.
- **Strong lead for the sN refusals:**
  - Of the 429 scene pixel programs refused on "reads input register sN", 355 (83%) have a 16-byte root-constant record at b500; 353 of those have exactly one. Only 207 of the 755 other scene pixel programs (27%) have one.
  - So the unexplained sN reads are most likely the four root-constant dwords passed in user SGPRs.
  - The members name them. For example, the record `#88850413` (b500, 16 bytes) has members at 0 and 4 of type 0x05.
  - Lane D's 0x42 records (w5 byte 2 = parameter index, X-541) should give which SGPRs hold that parameter.
- **vN refusals:** these do not line up with root constants: 110 of 291 have them, close to the base rate. The table says nothing about pixel input VGPRs.
