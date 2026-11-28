# The world's door: what the reference run did there, and where ours stands (orchestrator, 2026-11-28)

Source: the reference run ref3 (VIctory-NVIDIA, same save, Series X profile), its log's new line
kinds in the 22.9 s between the first loading art (39.1 s) and the first world frame (62.0 s),
from ENGINE-ASKS.md; ours from gate5i, gate5m, gate5n, gate5o.

By its first world frame the reference had: 79 files opened, 9,013 textures uploaded (3,578 MB),
263 pipelines made (58 graphics, 122 compute, 83 mesh), 1,906 programs run, 6,733 MB of card.
Draws a frame through the loading sequence: median 14 (the loading screen), max 2,009 (the world).

| What the game did at the door (reference) | Count there | Ours | Owner |
|---|---|---|---|
| Mesh pipelines first bound and made | 783 first binds, 203 made | x16 holds all 8,765 mesh programs; DispatchMesh (list slot 129) tested on WARP, never yet seen in a run; a pending pipeline is now waited for | C, G |
| Unordered-access views of depth textures | 512 views, 69 textures | Depth twins (315 made in gate5f) | C, H |
| Texture read-backs landing in game memory | 127 | Stream's read-back at a processor map: ran once in gate5m and panicked (fixed, orch); not yet seen completing | E |
| Texture-to-buffer copies (read back through a copy) | 16 | List slot 62 copy-out: hook only, the copy path is NOT built; today the copy is left out and the game reads stale bytes | C (c4) |
| Indirect executions | every frame from the door | ExecuteIndirect ran in gate5i; argument-buffer state fixed (933046b) | C |
| Buffer views of the heap picked by index (bindless) | made ready twice | Views exist; raw views off the 16-byte line start at the line below (orch), 4 to 12 bytes early until lane C's remainder reaches them | C, G |
| Textures picked by index uploaded at a draw | "decoration bake" draws | Not identified in ours yet | E, C |
| Memory shaders read by address | reserved once, 21 uploads | Title memory by address (the directory), pages now named ahead (h3) | C, H |
| Budget change by Windows, prefetch limited | once each | Ours: 7,577 to 20,160 budget changes a run: card memory to a budget is item 1 of the top 10 | E, B |

Things the reference itself got wrong at the door and the game went on regardless: 5 indirect
executions dropped (a signature it did not know), 1 texture copy back it could not tile, 1 dispatch
with no pipeline dropped, 1 constant buffer off its alignment. So a missing answer there does not
stop the game; an illegal Direct3D call does (it removes our device). Every run of ours that reached
the door ended on one of those: a zero-element view (gate5i), a barrier (gate5j), our own slice
overrun (gate5m), an unaligned raw view (gate5n).

The loader itself, from the exe (scratch\port\sites\load.watch.txt): three lists of required
objects asked to stream in each frame, at most 30 new objects a frame on the third; six rounds
that raise a class threshold to 6.0 when a frame asks nothing new; a watchdog only when all six
are used and nothing moves. No validation beyond that.

## Why our load takes 240 s (orchestrator, 2026-11-28, from gate5v's totals lines)

The load is bound by the game's frames, not by disk or decode. Requests equal arrivals at every
5 s sample (no backlog): 97,425 requests, 6.06 GB, over 4,955 presents = about 20 requests a
frame. Presents: 30/s to 40 s, 22/s to 120 s, 17/s to 240 s. The game's loader asks a quota of
new objects each frame, and gfx holds the game's frame events to the console's 33,333 us interval
(present.rs paced_wait; VICTORY_FRAME_PACE=0 turns it off; gate4c unpaced ran about 300 presents
a second). The reference reached the world in 62 s: the same requests at about 78 frames a second,
so it did not hold frames while loading.

Two levers, neither used yet: (1) do not hold frame events while the loader is active (the load
loop's flag is in sites\load.watch.txt) and hold them in the world; (2) the late-load frames
themselves take 45 to 58 ms with a dozen draws: whatever of ours runs per frame there.
Not changed before the one run: the pacing as it is has reached the door every time.
