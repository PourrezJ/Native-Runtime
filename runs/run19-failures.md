# Run 19 failure list (counted run 5; orch 59426e1, cache x23, ray tracing off, 2026-11-28 21:47)

Got to: present 2,354. **52 world frames over 76 s (seconds 127 to 202), the 3D world full screen** (runs\run19-world.png:
the stilt house, trees, sky, sun and shadows). Typical world frame 0.47 to 0.83 s (1.2 to 2 a second), with gaps of
6.7, 11 and 14.8 s. The cascade-shadow count stop of runs 7, 16, 17, 18 is gone (lane I2 F19).

| Row | What | Evidence | Class and owner | State |
|---|---|---|---|---|
| A | END: the process vanished at 203 s with no CRASH, STOP or watchdog line | log ends mid-flow; three rustc.exe died with 0xc0000409 (out of memory) in the same second (Application log 21:50:23); free commit at launch 24 GB | the machine ran out of commit. Ours at the end: card shared segment 17,628 MB + card 12,247 MB (budget 9,173) + the process. Machine: 83 GB committed with 19 GB in processes (not ours to clear: a reboot or page file is the owner's) | gauge "system commit free MB" added (orch); footprint rows B, C |
| B | Card memory 12,247 MB against a budget of 9,173 MB (the card has 10,240) | frame line sec 202: stream tile heaps 6,592 MB while streamed assets on the card are 3,690 MB; the game's resources 4,318; depth twins 322; stream textures 363 | about 2.9 GB of tile heaps hold no asset: ours, no cut (PLAN-NEXT D1 "freeing what is ours first"). Lane W | sent |
| C | Card shared segment 17,628 MB (system memory the device holds) | frame line | what of it is ours and not the console's (PC-side pools 3,094 + 2,393 + 6,269 MB are the game's; the rest: demoted card memory, upload heaps). Lane I2 F20 | sent |
| D | Compute and draw calls with garbage sizes, the card sits 8 s twice (presents 2,339 and 2,353) | "HUGE": pipeline 651 standard:CS_RaytracingResolve [101163853, 22, 1] at +0x5987f9b0; 707 [31345319, 1, 1] at +0x5987f730; 422 [103638133, 19, 1] at +0x5987f590; DrawIndexed 1546/1548 [3249382023, 126, 0, 0, 0] at +0x7a2fcb3c | the record class of run 8's A1 (ray-tracing resolve) with ray tracing off; lane I2 | sent, first |
| E | Frame time: 0.47 to 0.83 s; card ms 1,400 to 4,200 a frame (the card is behind); gaps of 6.7 to 14.8 s with card ms 73,000 to 78,000 | frame lines | the card over its memory (rows B, C) is the first suspect; per-frame pass times owed (lane I2 F20) | in work |
| F | The stream wire lock: others waited 95.3 s at wire.rs:523 and 59.5 s at :533 over the run | "wire lock at" | lane W, lane3/w-lock | in work |
| G | Picture: the last stills are one flat colour (present 2,321 dark blue, 2,354 white); a torn shape across the sky in present 2,328; shadows black (ray tracing off: no bounce light) | stills | not known; white may be exposure fed by row D's garbage. Judge in run 20 | open |
| H | Direct3D 1334 x96: 94 SHADER_RESOURCE against DIRECT_QUEUE_GENERIC_READ on one resource, 2 the RT/SR pair | d3d-messages | lane S, lane3/s-default | in work |
| I | Null views grew with the frames: entries given a null view 7,534; engine draws reading an entry with no view 1,085; views whose dimension does not fit 1,120; buffer entries of another form 16, of another dimension 16; fewer bytes than read 2,071 | verdict | lane I1 (C2 in work, then these) | sent |
| J | Texture views at an address with no texture 21,579; read at address 0: 2,616 | verdict | the game's unplaced streaming textures; trees appear and go between stills: check against row B (no room) | watch |
| K | A pixel program forcing its Z order, default kept: 48 | WENT ON | lane S | sent |
| L | stream: sends dropped at their finish 11,757 | verdict | lane W (asked in run 18's row L) | in work |
| M | A buffer view across homes cut to its home: 24 | WENT ON | lane W C21 | in work |
| N | rt: builder used before it was made 1,985 | WENT ON | ray tracing off; the ray-tracing run waits until memory fits (it adds card memory) | held |
