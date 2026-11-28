# Byte map of game_scarlett_master.exe and its 16 DLLs (orchestrator, 2026-11-28)

Made by `exe\work\bytemap.py` (about 10 seconds; rerun any time). Every byte on disk is put in
exactly one class from the file's own tables: headers, the exception table's function ranges
(code), unwind records, import and relocation tables, every pointer the loader rewrites (split
by whether it points at code), code a call, jump or code pointer lands on that has no unwind
record, jump tables, embedded shader containers, text, padding and fill.

**Total: 124,998,448 bytes in 17 images. Classified by kind 117,756,220 (94.21%). Remainder
7,242,228 (5.79%).**

What the remainder is, in the exe (6,618,600 bytes):
- `.text` 967,014 bytes (0.97% of the section): instructions that have no unwind record and that
  no direct call, jump or code pointer lands on at their first byte (start-up initialisers,
  split-off pieces). They sit in the code section between functions; not yet tied to a function.
- `.rdata` 3,819,109 bytes: numeric constants and tables with no pointer in them. 921,324 of it
  is 9 blocks over 64 KiB: one table of 32-bit relative offsets (154,824 bytes) and blocks that
  look random (compressed or key material: 115,381, 104,856, 84,628 bytes and others).
- `.data` 1,830,405 bytes: start values of the game's globals (numbers, no pointers, not text).

What "classified" means and does not mean: the KIND of every byte is known. What each function
DOES is not: lane X's coverage file counts 361,367 functions in its Ghidra database (299,257 of
them have exception-table entries; the rest are the leaf code above) and about 5.5% of the
361,367 have been read or classified by what they call. The call contracts
(x-expectations.tsv, 857 rows) cover every place the game's code leaves the exe; the code
inside is the game's own and runs unchanged.

Next steps for the remainder, in order of worth: (1) a rip-relative reference sweep over all code
so every data byte gets "read by function N" or "never referenced"; (2) the random-looking
`.rdata` blocks tied to their readers (keys, compressed tables); (3) the `.text` pieces joined to
their parent functions through jump targets.

## game_scarlett_master.exe: 120,181,760 bytes on disk, image 184,995,840, 10 sections
299,257 functions in the exception table; 587 imports; 598,282 relocated pointers (529,045 into code); 10 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 99,875,328 | code | 967,014 | 0.97 |
| .rdata | 9,047,552 | read-only data | 3,819,109 | 42.21 |
| .data | 6,434,304 | writable data | 1,830,405 | 28.45 |
| .pdata | 3,591,168 | read-only data | 0 | 0.00 |
| .retplne | 512 | read-only data | 113 | 22.07 |
| .tls | 5,632 | writable data | 128 | 2.27 |
| .voltbl | 2,048 | read-only data | 1,797 | 87.74 |
| .xbld | 2,048 | writable data | 17 | 0.83 |
| .reloc | 1,221,632 | read-only data | 0 | 0.00 |
| .xbld | 512 | writable data | 17 | 3.32 |

| Class | Bytes | % of file |
|---|---:|---:|
| code in functions | 92,353,193 | 76.84 |
| unclassified | 6,618,600 | 5.51 |
| zero fill | 4,569,347 | 3.80 |
| pointers to code (vtables, callbacks) | 4,232,360 | 3.52 |
| directory: exception | 3,591,084 | 2.99 |
| code outside the exception table (leaf functions, thunks) | 3,374,031 | 2.81 |
| code padding (int3) | 3,180,833 | 2.65 |
| directory: reloc | 1,221,456 | 1.02 |
| pointers to data | 553,808 | 0.46 |
| unwind records | 281,932 | 0.23 |
| text (8-bit strings) | 161,190 | 0.13 |
| import names | 17,388 | 0.01 |
| embedded shader containers | 9,548 | 0.01 |
| import thunks | 5,240 | 0.00 |
| directory: iat | 5,240 | 0.00 |
| text (16-bit strings) | 3,406 | 0.00 |
| directory: import | 1,380 | 0.00 |
| headers | 1,024 | 0.00 |
| directory: loadconfig | 312 | 0.00 |
| code padding (nop) | 221 | 0.00 |
| directory: export | 99 | 0.00 |
| directory: tls | 40 | 0.00 |
| directory: debug | 28 | 0.00 |

## Bink2Scarlett.dll: 255,488 bytes on disk, image 278,528, 6 sections
527 functions in the exception table; 60 imports; 59 relocated pointers (48 into code); 0 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 173,568 | code | 1,069 | 0.62 |
| .rdata | 33,792 | read-only data | 16,088 | 47.61 |
| .data | 39,424 | writable data | 38,718 | 98.21 |
| .pdata | 6,656 | read-only data | 0 | 0.00 |
| .xbld | 512 | writable data | 11 | 2.15 |
| .reloc | 512 | read-only data | 0 | 0.00 |

| Class | Bytes | % of file |
|---|---:|---:|
| code in functions | 164,801 | 64.50 |
| unclassified | 55,886 | 21.87 |
| unwind records | 8,820 | 3.45 |
| directory: exception | 6,324 | 2.48 |
| code outside the exception table (leaf functions, thunks) | 4,076 | 1.60 |
| code padding (int3) | 3,384 | 1.32 |
| zero fill | 2,730 | 1.07 |
| directory: export | 2,136 | 0.84 |
| import names | 1,887 | 0.74 |
| text (8-bit strings) | 1,569 | 0.61 |
| headers | 1,024 | 0.40 |
| import thunks | 640 | 0.25 |
| directory: iat | 640 | 0.25 |
| directory: import | 420 | 0.16 |
| pointers to code (vtables, callbacks) | 384 | 0.15 |
| directory: loadconfig | 312 | 0.12 |
| text (16-bit strings) | 181 | 0.07 |
| directory: reloc | 160 | 0.06 |
| directory: debug | 84 | 0.03 |
| pointers to data | 24 | 0.01 |
| code padding (nop) | 6 | 0.00 |

## XCurl.dll: 199,152 bytes on disk, image 188,416, 7 sections
446 functions in the exception table; 140 imports; 98 relocated pointers (31 into code); 0 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 122,880 | code | 1,976 | 1.61 |
| .rdata | 36,864 | read-only data | 7,435 | 20.17 |
| .data | 4,096 | writable data | 83 | 2.03 |
| .pdata | 8,192 | read-only data | 0 | 0.00 |
| .xbld | 4,096 | writable data | 20 | 0.49 |
| .rsrc | 4,096 | read-only data | 0 | 0.00 |
| .reloc | 4,096 | read-only data | 0 | 0.00 |

| Class | Bytes | % of file |
|---|---:|---:|
| code in functions | 117,780 | 59.14 |
| zero fill | 20,860 | 10.47 |
| directory: security | 10,736 | 5.39 |
| text (8-bit strings) | 10,638 | 5.34 |
| unclassified | 9,514 | 4.78 |
| directory: exception | 5,352 | 2.69 |
| headers | 4,096 | 2.06 |
| unwind records | 3,968 | 1.99 |
| import names | 3,866 | 1.94 |
| text (16-bit strings) | 1,902 | 0.96 |
| directory: export | 1,720 | 0.86 |
| code outside the exception table (leaf functions, thunks) | 1,553 | 0.78 |
| code padding (int3) | 1,406 | 0.71 |
| directory: iat | 1,384 | 0.69 |
| import thunks | 1,384 | 0.69 |
| directory: resource | 976 | 0.49 |
| directory: import | 680 | 0.34 |
| pointers to data | 464 | 0.23 |
| directory: loadconfig | 328 | 0.16 |
| pointers to code (vtables, callbacks) | 248 | 0.12 |
| directory: reloc | 212 | 0.11 |
| directory: debug | 84 | 0.04 |
| code padding (nop) | 1 | 0.00 |

## XboxBvhBuilder.dll: 884,224 bytes on disk, image 909,312, 7 sections
449 functions in the exception table; 57 imports; 364 relocated pointers (229 into code); 52 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 143,360 | code | 2,750 | 1.92 |
| .rdata | 719,360 | read-only data | 9,145 | 1.27 |
| .data | 12,800 | writable data | 252 | 1.97 |
| .pdata | 5,632 | read-only data | 0 | 0.00 |
| .xbld | 512 | writable data | 15 | 2.93 |
| .rsrc | 512 | read-only data | 0 | 0.00 |
| .reloc | 1,024 | read-only data | 0 | 0.00 |

| Class | Bytes | % of file |
|---|---:|---:|
| embedded shader containers | 674,404 | 76.27 |
| code in functions | 133,926 | 15.15 |
| text (8-bit strings) | 19,467 | 2.20 |
| unclassified | 12,162 | 1.38 |
| unwind records | 7,380 | 0.83 |
| zero fill | 7,180 | 0.81 |
| text (16-bit strings) | 7,086 | 0.80 |
| directory: exception | 5,388 | 0.61 |
| code outside the exception table (leaf functions, thunks) | 3,346 | 0.38 |
| code padding (int3) | 3,231 | 0.37 |
| import names | 1,874 | 0.21 |
| pointers to code (vtables, callbacks) | 1,832 | 0.21 |
| directory: export | 1,800 | 0.20 |
| headers | 1,024 | 0.12 |
| pointers to data | 976 | 0.11 |
| directory: reloc | 796 | 0.09 |
| directory: iat | 624 | 0.07 |
| import thunks | 624 | 0.07 |
| directory: import | 440 | 0.05 |
| directory: loadconfig | 320 | 0.04 |
| directory: resource | 248 | 0.03 |
| directory: debug | 56 | 0.01 |
| directory: tls | 40 | 0.00 |

## amd_fidelityfx_loader_xbox.dll: 13,312 bytes on disk, image 32,768, 6 sections
46 functions in the exception table; 22 imports; 17 relocated pointers (6 into code); 0 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 5,120 | code | 125 | 2.44 |
| .rdata | 4,096 | read-only data | 683 | 16.67 |
| .data | 512 | writable data | 47 | 9.18 |
| .pdata | 1,024 | read-only data | 0 | 0.00 |
| .rsrc | 1,024 | read-only data | 0 | 0.00 |
| .reloc | 512 | read-only data | 0 | 0.00 |

| Class | Bytes | % of file |
|---|---:|---:|
| code in functions | 4,155 | 31.21 |
| zero fill | 2,273 | 17.07 |
| headers | 1,024 | 7.69 |
| unclassified | 855 | 6.42 |
| directory: resource | 824 | 6.19 |
| import names | 752 | 5.65 |
| directory: exception | 552 | 4.15 |
| text (8-bit strings) | 517 | 3.88 |
| unwind records | 428 | 3.22 |
| code padding (int3) | 400 | 3.00 |
| directory: loadconfig | 320 | 2.40 |
| import thunks | 248 | 1.86 |
| directory: iat | 248 | 1.86 |
| directory: import | 200 | 1.50 |
| directory: export | 192 | 1.44 |
| directory: debug | 112 | 0.84 |
| code outside the exception table (leaf functions, thunks) | 96 | 0.72 |
| directory: reloc | 52 | 0.39 |
| pointers to code (vtables, callbacks) | 48 | 0.36 |
| pointers to data | 16 | 0.12 |

## amd_fidelityfx_upscaler_xbox.dll: 786,432 bytes on disk, image 802,816, 7 sections
477 functions in the exception table; 86 imports; 566 relocated pointers (50 into code); 29 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 158,720 | code | 882 | 0.56 |
| .rdata | 606,208 | read-only data | 264,753 | 43.67 |
| .data | 11,264 | writable data | 997 | 8.85 |
| .pdata | 6,144 | read-only data | 0 | 0.00 |
| .xbld | 512 | writable data | 17 | 3.32 |
| .rsrc | 1,024 | read-only data | 0 | 0.00 |
| .reloc | 1,536 | read-only data | 0 | 0.00 |

| Class | Bytes | % of file |
|---|---:|---:|
| embedded shader containers | 289,656 | 36.83 |
| unclassified | 266,649 | 33.91 |
| code in functions | 151,790 | 19.30 |
| zero fill | 31,302 | 3.98 |
| text (16-bit strings) | 10,190 | 1.30 |
| unwind records | 7,232 | 0.92 |
| directory: exception | 5,724 | 0.73 |
| text (8-bit strings) | 4,893 | 0.62 |
| pointers to data | 4,024 | 0.51 |
| code outside the exception table (leaf functions, thunks) | 3,509 | 0.45 |
| import names | 2,701 | 0.34 |
| code padding (int3) | 2,390 | 0.30 |
| directory: reloc | 1,204 | 0.15 |
| headers | 1,024 | 0.13 |
| import thunks | 880 | 0.11 |
| directory: iat | 880 | 0.11 |
| directory: resource | 824 | 0.10 |
| directory: import | 500 | 0.06 |
| pointers to code (vtables, callbacks) | 400 | 0.05 |
| directory: loadconfig | 320 | 0.04 |
| directory: export | 244 | 0.03 |
| directory: debug | 56 | 0.01 |
| directory: tls | 40 | 0.01 |

## concrt140.dll: 298,992 bytes on disk, image 303,104, 6 sections
1,121 functions in the exception table; 103 imports; 1,290 relocated pointers (980 into code); 0 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 171,520 | code | 3,365 | 1.96 |
| .rdata | 83,968 | read-only data | 27,513 | 32.77 |
| .data | 14,336 | writable data | 479 | 3.34 |
| .pdata | 13,824 | read-only data | 0 | 0.00 |
| .rsrc | 1,024 | read-only data | 0 | 0.00 |
| .reloc | 3,072 | read-only data | 0 | 0.00 |

| Class | Bytes | % of file |
|---|---:|---:|
| code in functions | 155,297 | 51.94 |
| unclassified | 31,357 | 10.49 |
| directory: export | 19,724 | 6.60 |
| zero fill | 15,858 | 5.30 |
| directory: exception | 13,452 | 4.50 |
| text (8-bit strings) | 12,724 | 4.26 |
| directory: security | 10,224 | 3.42 |
| pointers to code (vtables, callbacks) | 7,840 | 2.62 |
| unwind records | 6,972 | 2.33 |
| code padding (int3) | 6,331 | 2.12 |
| code outside the exception table (leaf functions, thunks) | 6,155 | 2.06 |
| import names | 3,028 | 1.01 |
| directory: reloc | 2,660 | 0.89 |
| pointers to data | 2,400 | 0.80 |
| headers | 1,024 | 0.34 |
| directory: resource | 1,016 | 0.34 |
| directory: iat | 1,008 | 0.34 |
| import thunks | 1,008 | 0.34 |
| directory: import | 480 | 0.16 |
| directory: loadconfig | 312 | 0.10 |
| directory: debug | 84 | 0.03 |
| text (16-bit strings) | 38 | 0.01 |

## libHttpClient.GDK.dll: 975,856 bytes on disk, image 999,424, 12 sections
2,452 functions in the exception table; 198 imports; 255 relocated pointers (124 into code); 0 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 689,152 | code | 39,876 | 5.79 |
| .rdata | 210,944 | read-only data | 88,512 | 41.96 |
| .data | 6,144 | writable data | 61 | 0.99 |
| .pdata | 32,768 | read-only data | 0 | 0.00 |
| .idata | 12,800 | read-only data | 114 | 0.89 |
| .gfids | 2,560 | read-only data | 1,593 | 62.23 |
| .00cfg | 512 | read-only data | 0 | 0.00 |
| minATL | 1,024 | read-only data | 0 | 0.00 |
| .tls | 1,024 | writable data | 1 | 0.10 |
| .xbld | 1,024 | writable data | 11 | 1.07 |
| .rsrc | 2,048 | read-only data | 0 | 0.00 |
| .reloc | 3,584 | read-only data | 0 | 0.00 |

| Class | Bytes | % of file |
|---|---:|---:|
| code in functions | 395,014 | 40.48 |
| code padding (int3) | 220,355 | 22.58 |
| unclassified | 130,168 | 13.34 |
| zero fill | 72,343 | 7.41 |
| unwind records | 39,004 | 4.00 |
| code outside the exception table (leaf functions, thunks) | 33,501 | 3.43 |
| directory: exception | 29,424 | 3.02 |
| text (8-bit strings) | 17,402 | 1.78 |
| directory: security | 10,736 | 1.10 |
| directory: export | 6,385 | 0.65 |
| import names | 5,363 | 0.55 |
| text (16-bit strings) | 4,490 | 0.46 |
| directory: iat | 3,080 | 0.32 |
| directory: resource | 2,019 | 0.21 |
| import thunks | 1,696 | 0.17 |
| headers | 1,536 | 0.16 |
| pointers to code (vtables, callbacks) | 992 | 0.10 |
| pointers to data | 944 | 0.10 |
| directory: reloc | 660 | 0.07 |
| directory: loadconfig | 320 | 0.03 |
| directory: import | 300 | 0.03 |
| directory: debug | 84 | 0.01 |
| directory: tls | 40 | 0.00 |

## msvcp140.dll: 565,232 bytes on disk, image 577,536, 6 sections
1,228 functions in the exception table; 187 imports; 1,018 relocated pointers (677 into code); 0 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 342,016 | code | 5,676 | 1.66 |
| .rdata | 185,856 | read-only data | 26,536 | 14.28 |
| .data | 7,680 | writable data | 557 | 7.25 |
| .pdata | 14,848 | read-only data | 0 | 0.00 |
| .rsrc | 1,024 | read-only data | 0 | 0.00 |
| .reloc | 2,560 | read-only data | 0 | 0.00 |

| Class | Bytes | % of file |
|---|---:|---:|
| code in functions | 321,557 | 56.89 |
| directory: export | 120,636 | 21.34 |
| unclassified | 32,769 | 5.80 |
| directory: exception | 14,736 | 2.61 |
| zero fill | 12,692 | 2.25 |
| directory: security | 10,224 | 1.81 |
| code padding (int3) | 9,776 | 1.73 |
| text (8-bit strings) | 8,826 | 1.56 |
| unwind records | 7,200 | 1.27 |
| pointers to code (vtables, callbacks) | 5,416 | 0.96 |
| code outside the exception table (leaf functions, thunks) | 4,971 | 0.88 |
| import names | 4,305 | 0.76 |
| pointers to data | 2,648 | 0.47 |
| directory: reloc | 2,108 | 0.37 |
| import thunks | 1,768 | 0.31 |
| directory: iat | 1,768 | 0.31 |
| headers | 1,024 | 0.18 |
| directory: resource | 1,000 | 0.18 |
| text (16-bit strings) | 712 | 0.13 |
| directory: import | 700 | 0.12 |
| directory: loadconfig | 312 | 0.06 |
| directory: debug | 84 | 0.01 |

## msvcp140_1.dll: 26,104 bytes on disk, image 36,864, 6 sections
45 functions in the exception table; 33 imports; 53 relocated pointers (24 into code); 0 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 4,608 | code | 151 | 3.28 |
| .rdata | 6,656 | read-only data | 1,352 | 20.31 |
| .data | 1,024 | writable data | 60 | 5.86 |
| .pdata | 1,024 | read-only data | 0 | 0.00 |
| .rsrc | 1,024 | read-only data | 0 | 0.00 |
| .reloc | 512 | read-only data | 0 | 0.00 |

| Class | Bytes | % of file |
|---|---:|---:|
| directory: security | 10,232 | 39.20 |
| code in functions | 3,484 | 13.35 |
| zero fill | 3,264 | 12.50 |
| unclassified | 1,563 | 5.99 |
| import names | 1,138 | 4.36 |
| headers | 1,024 | 3.92 |
| directory: resource | 1,008 | 3.86 |
| text (8-bit strings) | 790 | 3.03 |
| directory: exception | 540 | 2.07 |
| code outside the exception table (leaf functions, thunks) | 382 | 1.46 |
| import thunks | 368 | 1.41 |
| directory: iat | 368 | 1.41 |
| directory: export | 332 | 1.27 |
| directory: loadconfig | 312 | 1.20 |
| directory: import | 280 | 1.07 |
| code padding (int3) | 247 | 0.95 |
| unwind records | 220 | 0.84 |
| pointers to code (vtables, callbacks) | 192 | 0.74 |
| pointers to data | 152 | 0.58 |
| directory: reloc | 124 | 0.48 |
| directory: debug | 84 | 0.32 |

## msvcp140_2.dll: 187,888 bytes on disk, image 192,512, 6 sections
469 functions in the exception table; 96 imports; 214 relocated pointers (121 into code); 0 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 126,976 | code | 518 | 0.41 |
| .rdata | 39,936 | read-only data | 21,142 | 52.94 |
| .data | 2,560 | writable data | 123 | 4.80 |
| .pdata | 5,632 | read-only data | 4 | 0.07 |
| .rsrc | 1,024 | read-only data | 0 | 0.00 |
| .reloc | 512 | read-only data | 0 | 0.00 |

| Class | Bytes | % of file |
|---|---:|---:|
| code in functions | 120,915 | 64.35 |
| unclassified | 21,787 | 11.60 |
| directory: security | 10,224 | 5.44 |
| directory: exception | 5,628 | 3.00 |
| zero fill | 4,968 | 2.64 |
| unwind records | 4,348 | 2.31 |
| code outside the exception table (leaf functions, thunks) | 3,992 | 2.12 |
| text (8-bit strings) | 3,613 | 1.92 |
| import names | 2,755 | 1.47 |
| code padding (int3) | 1,482 | 0.79 |
| directory: export | 1,448 | 0.77 |
| headers | 1,024 | 0.55 |
| directory: resource | 1,008 | 0.54 |
| pointers to code (vtables, callbacks) | 968 | 0.52 |
| import thunks | 912 | 0.49 |
| directory: iat | 912 | 0.49 |
| pointers to data | 664 | 0.35 |
| directory: reloc | 464 | 0.25 |
| directory: import | 380 | 0.20 |
| directory: loadconfig | 312 | 0.17 |
| directory: debug | 84 | 0.04 |

## msvcp140_atomic_wait.dll: 57,312 bytes on disk, image 81,920, 6 sections
86 functions in the exception table; 64 imports; 547 relocated pointers (15 into code); 0 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 14,336 | code | 327 | 2.28 |
| .rdata | 10,240 | read-only data | 2,013 | 19.66 |
| .data | 16,896 | writable data | 73 | 0.43 |
| .pdata | 1,536 | read-only data | 0 | 0.00 |
| .rsrc | 1,536 | read-only data | 0 | 0.00 |
| .reloc | 1,536 | read-only data | 0 | 0.00 |

| Class | Bytes | % of file |
|---|---:|---:|
| zero fill | 15,064 | 26.28 |
| code in functions | 13,066 | 22.80 |
| directory: security | 10,208 | 17.81 |
| pointers to data | 4,176 | 7.29 |
| unclassified | 2,413 | 4.21 |
| import names | 2,042 | 3.56 |
| directory: export | 1,348 | 2.35 |
| directory: reloc | 1,144 | 2.00 |
| directory: resource | 1,072 | 1.87 |
| directory: exception | 1,032 | 1.80 |
| headers | 1,024 | 1.79 |
| text (8-bit strings) | 862 | 1.50 |
| import thunks | 672 | 1.17 |
| directory: iat | 672 | 1.17 |
| unwind records | 668 | 1.17 |
| code padding (int3) | 507 | 0.88 |
| directory: import | 420 | 0.73 |
| directory: loadconfig | 312 | 0.54 |
| code outside the exception table (leaf functions, thunks) | 256 | 0.45 |
| text (16-bit strings) | 150 | 0.26 |
| pointers to code (vtables, callbacks) | 120 | 0.21 |
| directory: debug | 84 | 0.15 |

## msvcp140_codecvt_ids.dll: 22,008 bytes on disk, image 28,672, 6 sections
32 functions in the exception table; 24 imports; 15 relocated pointers (5 into code); 0 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 3,584 | code | 86 | 2.40 |
| .rdata | 4,096 | read-only data | 660 | 16.11 |
| .data | 512 | writable data | 49 | 9.57 |
| .pdata | 512 | read-only data | 0 | 0.00 |
| .rsrc | 1,536 | read-only data | 0 | 0.00 |
| .reloc | 512 | read-only data | 0 | 0.00 |

| Class | Bytes | % of file |
|---|---:|---:|
| directory: security | 10,232 | 46.49 |
| code in functions | 2,902 | 13.19 |
| zero fill | 2,322 | 10.55 |
| directory: resource | 1,072 | 4.87 |
| headers | 1,024 | 4.65 |
| import names | 936 | 4.25 |
| unclassified | 795 | 3.61 |
| directory: exception | 384 | 1.74 |
| text (8-bit strings) | 377 | 1.71 |
| directory: loadconfig | 312 | 1.42 |
| directory: export | 304 | 1.38 |
| directory: iat | 280 | 1.27 |
| import thunks | 280 | 1.27 |
| directory: import | 240 | 1.09 |
| unwind records | 212 | 0.96 |
| code outside the exception table (leaf functions, thunks) | 86 | 0.39 |
| code padding (int3) | 86 | 0.39 |
| directory: debug | 84 | 0.38 |
| pointers to code (vtables, callbacks) | 40 | 0.18 |
| directory: reloc | 40 | 0.18 |

## vccorlib140.dll: 336,888 bytes on disk, image 344,064, 6 sections
697 functions in the exception table; 114 imports; 3,364 relocated pointers (2,682 into code); 0 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 164,352 | code | 1,946 | 1.18 |
| .rdata | 102,400 | read-only data | 43,591 | 42.57 |
| .data | 41,984 | writable data | 818 | 1.95 |
| .pdata | 8,704 | read-only data | 0 | 0.00 |
| .rsrc | 1,024 | read-only data | 0 | 0.00 |
| .reloc | 7,168 | read-only data | 0 | 0.00 |

| Class | Bytes | % of file |
|---|---:|---:|
| code in functions | 142,433 | 42.28 |
| unclassified | 46,355 | 13.76 |
| zero fill | 29,227 | 8.68 |
| pointers to code (vtables, callbacks) | 21,456 | 6.37 |
| directory: export | 16,004 | 4.75 |
| text (8-bit strings) | 12,770 | 3.79 |
| directory: security | 10,232 | 3.04 |
| code padding (int3) | 10,038 | 2.98 |
| code outside the exception table (leaf functions, thunks) | 9,797 | 2.91 |
| directory: exception | 8,364 | 2.48 |
| directory: reloc | 6,860 | 2.04 |
| text (16-bit strings) | 6,012 | 1.78 |
| pointers to data | 5,376 | 1.60 |
| unwind records | 3,372 | 1.00 |
| import names | 3,332 | 0.99 |
| directory: iat | 1,128 | 0.33 |
| import thunks | 1,128 | 0.33 |
| headers | 1,024 | 0.30 |
| directory: resource | 1,024 | 0.30 |
| directory: import | 560 | 0.17 |
| directory: loadconfig | 312 | 0.09 |
| directory: debug | 84 | 0.02 |

## vcomp140.dll: 72,176 bytes on disk, image 86,016, 6 sections
195 functions in the exception table; 78 imports; 123 relocated pointers (111 into code); 0 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 37,376 | code | 170 | 0.45 |
| .rdata | 15,360 | read-only data | 2,873 | 18.70 |
| .data | 512 | writable data | 33 | 6.45 |
| .pdata | 2,560 | read-only data | 0 | 0.00 |
| .rsrc | 4,608 | read-only data | 0 | 0.00 |
| .reloc | 512 | read-only data | 0 | 0.00 |

| Class | Bytes | % of file |
|---|---:|---:|
| code in functions | 31,704 | 43.93 |
| directory: security | 10,224 | 14.17 |
| directory: resource | 4,336 | 6.01 |
| code outside the exception table (leaf functions, thunks) | 3,921 | 5.43 |
| directory: export | 3,496 | 4.84 |
| unclassified | 3,076 | 4.26 |
| import names | 2,538 | 3.52 |
| directory: exception | 2,340 | 3.24 |
| zero fill | 1,926 | 2.67 |
| code padding (int3) | 1,370 | 1.90 |
| unwind records | 1,036 | 1.44 |
| headers | 1,024 | 1.42 |
| text (16-bit strings) | 974 | 1.35 |
| pointers to code (vtables, callbacks) | 888 | 1.23 |
| import thunks | 856 | 1.19 |
| directory: iat | 856 | 1.19 |
| directory: import | 600 | 0.83 |
| text (8-bit strings) | 335 | 0.46 |
| directory: loadconfig | 312 | 0.43 |
| directory: reloc | 264 | 0.37 |
| directory: debug | 84 | 0.12 |
| pointers to data | 16 | 0.02 |

## vcruntime140.dll: 97,776 bytes on disk, image 110,592, 7 sections
236 functions in the exception table; 41 imports; 192 relocated pointers (38 into code); 0 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 62,976 | code | 1,054 | 1.67 |
| .rdata | 17,408 | read-only data | 4,457 | 25.60 |
| .data | 1,024 | writable data | 89 | 8.69 |
| .pdata | 3,072 | read-only data | 0 | 0.00 |
| _RDATA | 512 | read-only data | 242 | 47.27 |
| .rsrc | 1,024 | read-only data | 0 | 0.00 |
| .reloc | 512 | read-only data | 0 | 0.00 |

| Class | Bytes | % of file |
|---|---:|---:|
| code in functions | 58,277 | 59.60 |
| directory: security | 10,224 | 10.46 |
| unclassified | 5,842 | 5.97 |
| zero fill | 3,263 | 3.34 |
| text (8-bit strings) | 2,844 | 2.91 |
| directory: exception | 2,832 | 2.90 |
| code outside the exception table (leaf functions, thunks) | 2,374 | 2.43 |
| directory: export | 2,100 | 2.15 |
| unwind records | 1,940 | 1.98 |
| import names | 1,327 | 1.36 |
| code padding (int3) | 1,208 | 1.24 |
| pointers to data | 1,144 | 1.17 |
| headers | 1,024 | 1.05 |
| directory: resource | 1,016 | 1.04 |
| import thunks | 456 | 0.47 |
| directory: iat | 456 | 0.47 |
| directory: reloc | 408 | 0.42 |
| directory: import | 340 | 0.35 |
| directory: loadconfig | 312 | 0.32 |
| pointers to code (vtables, callbacks) | 304 | 0.31 |
| directory: debug | 84 | 0.09 |
| code padding (nop) | 1 | 0.00 |

## vcruntime140_1.dll: 37,848 bytes on disk, image 49,152, 6 sections
79 functions in the exception table; 34 imports; 141 relocated pointers (11 into code); 0 embedded shader containers

| Section | Bytes on disk | Kind | Unclassified | % of section |
|---|---:|---|---:|---:|
| .text | 14,336 | code | 93 | 0.65 |
| .rdata | 9,216 | read-only data | 2,288 | 24.83 |
| .data | 512 | writable data | 56 | 10.94 |
| .pdata | 1,024 | read-only data | 0 | 0.00 |
| .rsrc | 1,024 | read-only data | 0 | 0.00 |
| .reloc | 512 | read-only data | 0 | 0.00 |

| Class | Bytes | % of file |
|---|---:|---:|
| code in functions | 12,068 | 31.89 |
| directory: security | 10,200 | 26.95 |
| unclassified | 2,437 | 6.44 |
| zero fill | 1,959 | 5.18 |
| text (8-bit strings) | 1,694 | 4.48 |
| code outside the exception table (leaf functions, thunks) | 1,504 | 3.97 |
| import names | 1,062 | 2.81 |
| headers | 1,024 | 2.71 |
| directory: resource | 1,024 | 2.71 |
| pointers to data | 960 | 2.54 |
| directory: exception | 948 | 2.50 |
| unwind records | 696 | 1.84 |
| directory: iat | 376 | 0.99 |
| import thunks | 376 | 0.99 |
| directory: loadconfig | 312 | 0.82 |
| directory: reloc | 308 | 0.81 |
| code padding (int3) | 307 | 0.81 |
| directory: import | 280 | 0.74 |
| directory: export | 140 | 0.37 |
| pointers to code (vtables, callbacks) | 88 | 0.23 |
| directory: debug | 84 | 0.22 |
| code padding (nop) | 1 | 0.00 |

## All images: 124,998,448 bytes, 117,756,220 classified (94.21%), 7,242,228 unclassified (5.79%)
