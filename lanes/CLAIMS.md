# Claims: faults outside a lane's brief (see RULES.md, "Claims")

| what | who | when | branch | state |
|---|---|---|---|---|
| the contract check's once-per-shape key was a layout's address (reused after a free) | lane I1 (3734834), lane S (b25b4b4) | 2026-11-29 | in orch (lane I1's) | closed: take none again |
| state case 7 reused fence value 26 (the gfx suite aborting) | orchestrator (60b9afb); lane S (b620ec7, with a guard) | 2026-11-29 | in orch; lane S's guard comes with s-r3i | closed |
| xlate's `emit::mesh_risk_tests::lds_handed_across_barriers_in_wave_index_arms` fails 1 suite run in 10 on orch (mesh_risk_tests.rs:233: the Zeros hand-off lit 64 texels, want 0: "WARP clears LDS" does not always hold) | unclaimed (the orchestrator met it in the gate, 2026-11-29 04:00) | 2026-11-29 | - | open: a test's assumption, not a build fault; whoever takes it writes their name here first |
