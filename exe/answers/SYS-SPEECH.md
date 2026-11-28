# System-services stop: 3e241977 / d722b373 slot 9 = XSpeechSynthesizerCreate (lane X, 2026-11-27)

Ledger X-485..X-487.
- R1 = `--refs` of the pair's 10 forwarders, plus rd.py of vtable 0x146558a00.
- R2 = Ghidra decompile of the forwarders and of FUN_145a75f80, FUN_145a76030, FUN_143e41c00, FUN_143e40c60, FUN_143e40e80 and FUN_143e41a30..b40 (`work\sv-*.c`).
- +0x55dced0 = 0x1455dced0: the method call inside forwarder FUN_1455dce7c (pair 3e241977-6237-41e9-8559-102c2d9983f1 / d722b373-8c4d-4692-9e51-d6ad9b37aa7d, slot 9 = +0x48).

## The pair is the GDK text-to-speech API, XSpeechSynthesizer (X-485)
- **The names are inferred, but the evidence is strong:** ten methods whose use matches the public XSpeechSynthesizer.h one-for-one, including the SSML branch.
- **The game's object:** a vtable 0x146558a00 object.
  - slot 9 of that vtable = FUN_145a75f80 creates the synthesizer;
  - FUN_143e40e80 speaks a text;
  - FUN_143e40c60 closes it.

| slot (+off) | forwarder | GDK function (inferred) | arguments after `this`, as the game passes them | what the game does with the result |
|---|---|---|---|---|
| 8 (+0x40) | 0x1455dcef0 | XSpeechSynthesizerEnumerateInstalledVoices | (void* context = obj+0x90, callback FUN_143e41c00) | it first clears its voice list (count obj+0x94, 0x290-byte entries at obj+0x98). The callback (voiceInfo*, context) appends a copy of each 0x290-byte voice record and returns true. HRESULT < 0 → false |
| **9 (+0x48)** | 0x1455dce7c | **XSpeechSynthesizerCreate** | **(XSpeechSynthesizerHandle* out = obj+0xa0)** | **called only when obj+0xa0 == 0. hr < 0 → the game returns quietly, with no retry and no error.** hr ≥ 0 → it resets a 0x28-byte stream buffer (obj+0xb8), enumerates the voices (slot 8), then marks itself ready (FUN_145a75fd0(obj, 1)) |
| 10 (+0x50) | 0x1455ded5c | XSpeechSynthesizerCloseHandle | (handle) | at teardown, if obj+0xa0 != 0; then obj+0xa0 = 0 |
| 11 (+0x58) | 0x1455dedd0 | XSpeechSynthesizerSetDefaultVoice | (handle) | bool hr ≥ 0 |
| 12 (+0x60) | 0x1455dee44 | XSpeechSynthesizerSetCustomVoice | (handle, voiceId = voice record +0x18c) | on failure it falls back to slot 11 |
| 13 (+0x68) | 0x1455deec8 | XSpeechSynthesizerCreateStreamFromText | (handle, const char* text, StreamHandle* out) | used when the text does not start with '<' |
| 21 (+0xa8) | 0x1455def5c | XSpeechSynthesizerCreateStreamFromSsml | (handle, const char* ssml, StreamHandle* out) | used when the text starts with '<' |
| 14 (+0x70) | 0x1455deff0 | XSpeechSynthesizerCloseStreamHandle | (stream) | after the read |
| 15 (+0x78) | 0x1455df064 | XSpeechSynthesizerGetStreamDataSize | (stream, size_t* size) | then resizes its buffer |
| 16 (+0x80) | 0x1455df0e8 | XSpeechSynthesizerGetStreamData | (stream, size_t size, void* buffer, size_t* used) | true → it plays the buffer (FUN_143e41b90) |

## For the software run (X-486)
- **Simplest correct reply to slot 9: return a failure HRESULT** (E_NOTIMPL 0x80004001) and leave *out alone.
  - FUN_145a75f80 then returns at once: no voices, no narration.
  - The handle stays 0, so speak requests (FUN_143e40e80) pass handle 0 into slots 11/12/13. Fail those too (they are bool-checked and lead to "no speech").
- **The faithful alternative** is to back it with Windows' SAPI or WinRT SpeechSynthesizer: same shape, text/SSML in, an audio stream out.
  - It is only needed if the game's narration (an accessibility option) must work.
- No caller treats a failure as fatal. Verified for slot 9 (FUN_145a75f80) and the speak path (FUN_143e40e80: every result is bool-tested).

## The full 19-pair table
- That table is coming next as `SYSTEM-SLOTS.md`, the same shape as LIST-SLOTS.md, built from all 261 caller functions (`work\sv\`).
