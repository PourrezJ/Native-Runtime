# Run 18 failure list (counted run 4; orch cac859b, cache x22, ray tracing off, 2026-11-28 21:35)

Got to: present 2,248, 7 world frames (seconds 111 to 117), then the game's watchdog (+0x23cf683) after a stall.
Forward against run 16/17: world frames took 0.64 to 2.5 s each (run 16: 10 to 12 s). Lane W's hook fix is confirmed
(10,009 hook calls, 11 page checks).

| Row | What | Evidence | Class and owner | State |
|---|---|---|---|---|
| A | STOP: a compute dispatch with a garbage size, [7,346,960, 1, 1], pipeline 116 (CS 77510107...), record at +0x4c4dfdd0 = class 13 of the cascade-shadow count records | stall report, "last indirect call begun by the card ... HUGE" | the same family as runs 7, 16, 17: the classification-count program (wave64, 3,300 bytes of LDS) cleared 4,096 bytes and wrote into the translator's own LDS words. Lane I2 F19 | FIXED in orch 1f5f11e (xlate; cache x23); run 19 confirms |
| B | World frames take 0.64 to 2.5 s; the card reports about 1,500 ms a frame | frame lines sec 111-117; passes: 5,584 ms "at a memory wait or value write" over the run, compute 229 = 78 ms a call, 234 = 48 ms a call | where a world frame's card time goes is not broken down per frame yet. Suspect: card memory 11,589 MB in use against a 9,173 MB budget (shared-memory paging). Lane I2 | open, sent |
| C | The picture: the world shows only in a rectangle right of centre, blurred; the rest black | run18-look.png (present 2,244) | not known. Could follow from row A (tile classification decides which tiles are lit). Judge again in run 19 | open |
| D | The stream wire lock: others waited 33.7 s at wire.rs:543, 17.2 s at :759, 15.8 s at :780, 14.6 s at :279 | "wire lock at" lines | lane W, branch lane3/w-lock | in work |
| E | Direct3D error 1334 x14: 12 SHADER_RESOURCE against DIRECT_QUEUE_GENERIC_READ, 2 the RENDER_TARGET/SHADER_RESOURCE pair | d3d-messages.tsv | lane S, branch lane3/s-default (layout model on by default) | in work |
| F | Buffer entries with fewer bytes than the program reads: 1,961 | verdict | lane I1 C2, branch lane3/i1-bounds | in work |
| G | A buffer view across homes, cut to its home: 24 (41 diag lines "with no home over all of it") | WENT ON, log | C21, lane W: the diag lines exist now | to send |
| H | Texture views at an address with no texture there: 20,683; 2,556 read at address 0 | verdict | the game's unplaced streaming textures (ours remade 20,182 when placed). Not ours unless the picture shows missing textures | watch |
| I | A pixel program forcing its Z order (list slot 75 = 1; default kept): 7 | WENT ON | the fade/bounded form not built for these (lane S r3e covers first-ask forms; 7 left) | lane S |
| J | Texture entries of another dimension 16; buffer entries of another form 5; views whose dimension does not fit 95; 0-element buffer views 4; entries never given a view 3 | verdict | lane I1 after C2 | open |
| K | Texture layout at the draw not known: 44,977 not judged; 267 in a layout the access does not allow | verdict | lane S (model off by default) | in work |
| L | stream: sends dropped at their finish 7,801 | verdict | lane W: say whether a dropped send can leave a texture without bytes | to send |
| M | Card memory: 11,589 MB in use at peak against a budget of 9,173 MB | frame lines | decision D1 is the owner's. What of ours is waste (not a quality cut) is a fix: part of row B | held / B |
| N | rt: builder used before it was made 1,204 | WENT ON | ray tracing off in this run; the ray-tracing run (VICTORY_NATIVE_RT=1) follows run 19 | next |
