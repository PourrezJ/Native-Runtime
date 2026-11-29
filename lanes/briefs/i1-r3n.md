# Lane I1, round 3n: THE CARD UNDER ITS BUDGET AT 1440p (sent 2026-11-29 04:32, 04:40; orch 2b0c9c2)
Preparation for phase 2, not P1: it asks for no run of its own and yields at once when P1 needs the lane.
From the lane's own read of run 47: 1440p is in order; card 9,749 MB of 9,230; the 519 MB over is ours.
(1) Stream's heaps hold 579 MB free (textures 206, window 186, staging 127, small 60): a free heap is given back or the pools are sized from what is live, so free space held trends to a small bounded figure (elastic: from the machine and from need). Stream is lane W's area: CLAIMS line first ("lane I1: stream heap slack"); keep out of pipelib; lane S is on the send path.
(2) The depth twins, 322 MB: DO NOT derive again: lane S's s-r3i-handback.md section 3 has the rule (a twin is "written by shaders" only when a bound unordered view holds it at a draw), the hook (views\truth.rs, the slot-truth point), the size (about 30 lines, one counter), the test and the bound. Build from it, or say where it is wrong.
Counts from files first (run 47's gauges per second), then the change with tests. Target: "card in use" at or under "card budget" through run 47's world section, nothing dropped, no quality change.
Rules: RULES.md gate, no game or card run. Hand-back: i1-r3n-handback.md.

## Amended 2026-11-29 04:55 (after the lane's counts from run 47)
The two items cannot bring the card under budget: heap slack is 66-287 MB while the card is 314-519 over; the 315 twins are all used (a UAV and a DSV each).
(a) Do the in-brief fix: a heap for a small need sized from the need while over budget (runs.rs test). (b) Twins: finding written, item closed (no pooling now).
(c) The real subject: about 920 MB of ours beyond the loader's count (loader total 3,454 MB against ours on card 4,377: window pages 1,476, texture tiles 2,354 of which about 250 is 64 KiB-per-level rounding, small 260, stream textures 288). From code and run 47's files only, no build: what each part is, why the game's count does not see it, what the console's layout holds for the same textures (stream's layout.rs), and the levers ranked by MB with their owner. Reading lane W's stream code is fine; changing it goes through CLAIMS after the orchestrator has read the ranking.
(d) The loader word following the budget is NOT touched: the game's streaming budget is the owner's choice (D1's choice b, not taken). Three lines on what it would do and what it starved before.
