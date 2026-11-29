# Claims: faults outside a lane's brief (see RULES.md, "Claims")

| what | who | when | branch | state |
|---|---|---|---|---|
| the contract check's once-per-shape key was a layout's address (reused after a free) | lane I1 (3734834), lane S (b25b4b4) | 2026-11-29 | in orch (lane I1's) | closed: take none again |
| state case 7 reused fence value 26 (the gfx suite aborting) | orchestrator (60b9afb); lane S (b620ec7, with a guard) | 2026-11-29 | in orch; lane S's guard comes with s-r3i | closed |
| xlate's `emit::mesh_risk_tests::lds_handed_across_barriers_in_wave_index_arms` fails 1 suite run in 10 on orch (mesh_risk_tests.rs:233: the Zeros hand-off lit 64 texels, want 0: "WARP clears LDS" does not always hold) | lane S (given by the orchestrator 2026-11-29 04:10, the watcher's check 11) | 2026-11-29 | lane3/s-lds | in work: line 233 is the **Nothing** control (no write; LDS as found), not Zeros; fix: reported, not asserted |
| lane I1: stream heap slack (stream card heaps holding free space: 579 MB free at run 47, textures 206, window 186, staging 127, small 60); and gfx depth twins (322 MB) | lane I1 (given by the orchestrator, r3n) | 2026-11-29 | lane3/i1-r3n | open: lane I1 (stream heap code only, not pipelib) |
| stream: sends dropped at their finish (the range was freed or sent again meanwhile): 14,644 of 168,191 sends in run 46 | lane S (given by the orchestrator, r3l; the send path only, not heap slack) | 2026-11-29 | - | open: lane S (after s-r3k) |
| lane S: the card submitter and tile mappings (run 49: the release load stalls, 96% of each second in UpdateTileMappings, 6,634 calls queued) | lane S (brief s-r3m, the orchestrator 05:15; ahead of r3l) | 2026-11-29 | - | open: lane S (stream's submit.rs and card.rs tile paths; not the window pages or heap slack) |
