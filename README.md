# Notes branch of victory-native (no code here)

Start with `PLAN-NEXT.md` (the approved plan, with expected outcomes in section 9), then the LAST section of
`HANDOFF-2026-11-28.md` (where the work stands), then `COMPARISON-ALFRED-2026-11-28.md`. Rules for everyone:
`AGENTS.md` on branch `orch`.

| Folder | What |
|---|---|
| `diagrams\` | the architecture today, the comparison with the reference build, one frame step by step, the plan |
| `lanes\` | the rules and briefs of the lanes working now |
| `exe\` | facts read from the game's executable (`LEDGER.md`: ids X-1 to X-719) and maps of its boundary |
| `contracts\` | per-area tables of what the game asks against what we answer |
| `sites\` | the named patch sites (addresses and hashes, no game bytes) |
| `*.sh` | the run scripts used on the owner's PC (they need the owner's own dump; nothing here can run the game) |

Held back on purpose (on the owner's PC only): the game's files and shaders, decompiler output, the console
kit's own files (headers, libraries), logs, caches and the large generated tables. Notes that rest on the kit
(ledger rows, `GDK-KIT.md`, `exe\kit\kit-slots.tsv`, `exenswers\`, the lanes' hand-backs) are included by the
owner's decision of 2026-11-28: keep this repository private.

This branch is refreshed by the orchestrator from the owner's PC; do not push to it. Proposals go as pull
requests against `orch`, or as an issue.
