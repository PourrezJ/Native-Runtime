# What the game does with the package answers (lane X, X-687, for lane A)

Kit names below are from the GDK's public XPackage.h, slot order as in sys/runtime.rs.
Function names are the exe's (Ghidra 8091). Decompiles are in `work/dc_pkg_*.c`.

## 1. The identifier (slot 3)
Two readers, and both only pass it back to the runtime:
- `FUN_142237720` copies it into the global at 0x147453dc0 (33 bytes). Its one reader, `FUN_1422377e0`, passes it as the package id to FindChunkAvailability.
- `FUN_141ce6e20` copies it into its object at +0x50 and passes it as the id to CreateInstallationMonitor.

The game never parses, compares or shows it. Any string that fits in 33 bytes works; ours (the title id as 8 hex digits) is fine.

## 2. The installation monitors (slots 5, 6, 7, 9)
There are three users. In every one, the progress-changed callback is the only thing that sees "completed".

| Who | Callback | What the callback does | Wait on it |
|---|---|---|---|
| `FUN_141ce6e20`, slot 1 of the game's install-progress object (vtable 0x1463013b0). Runs only when IsPackaged is true. | 0x14293c2c0: sets byte +0x79 to 1 | The object's slot 3 (`0x1407dd4b0`) swaps +0x79 back to 0 and calls the observer at +0x10. | None. It only gives the observer a "something changed" ping. |
| `FUN_142936a10`, one monitor per entry of a package-name list (from `FUN_142936810` after an async op, and from `FUN_1429371d0`) | `FUN_142936b00` | Reads progress (slot 7). With `completed`: closes the monitor, sets the entry to 1.0 and reports the average. Then it decrements a pending count and calls SetEvent(ctx+0x70) on the last one. Without `completed`: reports installed/total. | Event ctx+0x70 is set **only** by this callback, or by a failure of create or register. |
| `FUN_14293bd10`, after InstallChunksAsync (slots 16 and 17) | `FUN_14293bd70` | Reads progress. With `completed`: closes the monitor, reports 1.0, calls SetEvent(ctx+0x50). | Event ctx+0x50 is set **only** by this callback, or by a failure of register. |

The old run made one monitor and one registration, both from `FUN_141ce6e20`. It never called slot 7 or slots 16 and 17, so the second and third rows were not reached.

**Consequence of "registered, never called back":**
- Row 1 is harmless. The observer never gets its one ping.
- Rows 2 and 3 would wait forever if they are ever reached: a DLC or extra-package list, or a chunk install.

**Fix:** after registering, make one call to the callback with the completed progress. Queue it on the task queue given at monitor creation; do not call it inside register.
- Every callback handles `completed`: it closes the monitor, reports 1.0 and sets its event.
- The call must be deferred for row 3. `FUN_14293bd10` writes the register's HRESULT into the context *after* register returns, so a synchronous call would set the event before that write.
- Row 2's callback frees its own 16-byte context, and `FUN_142936a10` does not touch that context after register succeeds. Deferring the call is safe there too.

## 3. The chunk walk (slot 12) and the region/language flags
`FUN_142236e00` runs after the packcache mounts. It reads `packcache:/config.dat`; the name is obfuscated in the exe and decodes to that path. `FUN_142237480` parses the file into a list of 24-byte entries:

| Field | Meaning |
|---|---|
| u32 flags | Region bits and a mode bit |
| u32 mode | Language/geo mode 1–7 |
| u32 kind | The selector kind |
| u32 | Written to 0x1474539c4, read by nobody that matters |
| char* condition | `a|b|!c` |

**How an entry is chosen.** The walk takes the first entry whose condition is empty, or has a token X with test(X) true, or a token !X with test(X) false.

**The test, `FUN_142237750`.** By the entry's kind:

| Kind | Selector built |
|---|---|
| 1 | Feature (type 3) with the string |
| 2 | Chunk (type 2), id = strtoul(X) |
| 3 | Language (type 0) |
| 4 | Tag (type 1) |
| 5 | Not the runtime: whether the file X exists (GetFileAttributesA) |

The selector goes to `FUN_1422377e0`, which calls FindChunkAvailability with one selector. **It returns true when the HRESULT succeeds, whatever the availability value.** The other three slot-12 sites also test only the sign, or take a state of 8 or 2 from the sign:
- `FUN_14293ae50` gives 8 on success and 2 on failure;
- `FUN_14293af10` ignores the result;
- `FUN_14293b470` checks for Ready, then calls slot 19.

So the Ready value we return does not steer anything. Only S_OK versus failure does.

**Where ours differs from the console.** Ours returns S_OK for every selector, so every positive token is true and every "!" token is false.
- The console fails a selector that matches nothing in the package.
- The package has chunks 1000–1014 and 3000–3009 (layout_….xml), and languages from MicrosoftGame.Config's Resource list.
- The extracted layout lists no tags and no features.
- So an entry that is meant for a chunk, language, tag or feature this package does not have can win on ours and lose on the console.

**What the chosen entry sets.** The flags go into `FUN_142213030`, which writes them to 0x147453dbc (ORed with 0x1000) and chooses the region string:
- bit 1: "US";
- bit 0 or bit 5: "EU";
- bit 2: "JP";
- bit 3: "SA";
- bit 4: "AU";
- otherwise "**".

If no entry is chosen, the default comes from `FUN_142212f80`: flags 1 ("EU"), and the geo name from GetUserDefaultGeoName. When an entry has flag 0x20, its mode picks the low six bits:
- mode 1 decides from the user's geo name (HK, ID and others);
- modes 2, 4, 5, 6 and 7 map to 1, 4, 8, 0x10 and 0x20.

**config.dat's entries are game data inside the packcache archive. I have not read them**, so I can't say statically whether any entry depends on a selector the package lacks.
- Cheapest evidence: have `chunk_availability` log each selector it is asked about (type and string or id) on one run. Any token that names something outside the lists above is a place where ours and the console disagree.
- Exact fix: answer S_OK only for chunk ids in the layout and languages in the Resource list, and a failing HRESULT for the rest. The game tests only the sign, so any failure code works. Tags and features need the real layout's tag list.

## 4. Slots 14 and 19
`FUN_14293b470` checks FindChunkAvailability, then calls slot 19 only when the result is Ready (0); otherwise it returns its own code 0xb7c98628. Slot 14 (ChangeChunkInstallOrder) is called once, by `FUN_14293af10`, whose result is ignored. Our no-ops are right for a complete install.
