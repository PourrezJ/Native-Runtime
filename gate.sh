#!/usr/bin/env bash
# The gate before every push of orch and every run (owner, 2026-11-29: "make sure we are not creating more coding
# bugs than we're squashing ... if the build is failing to build, that's a regression"). It passes only when the
# game's own build finishes AND every suite's result line is ok. A failure stops the line: nothing is pushed or run.
# A failing suite's whole output is kept (gate-<crate>-failed-<time>.txt) so an intermittent failure is named.
#   bash scratch/port/gate.sh            (all suites)      bash scratch/port/gate.sh gfx stream   (those only)
# Never while a card run is up (scratch/port/CARD-RUN).
P="/c/Claude/Victory 30FPS Playable/scratch/port"; cd "/c/Claude/Victory 30FPS Playable/native" || exit 1
[ -e "$P/CARD-RUN" ] && { echo "GATE: a card run is up; not now"; exit 2; }
fail=0
b=$(cargo build --profile diag -p app --offline -j 12 2>&1 | tail -3)
echo "$b" | grep -q "Finished" && echo "build: ok" || { echo "build: FAILED"; echo "$b"; fail=1; }
for c in ${@:-gfx stream mem host xlate}; do
  flags=""; [ "$c" = xlate ] && flags="--lib"
  o="$P/gate-$c.txt"; cargo test --profile diag -p $c $flags --offline -j 12 > "$o" 2>&1
  r=$(grep -a "^test result:\|^error\|FAILED\|panicked" "$o" | grep -v "ok. 0 passed" | tr '\n' ' ' | cut -c1-200)
  case "$r" in *FAILED*|*error*|*panicked*|"") echo "$c: FAILED $r"; cp "$o" "$P/gate-$c-failed-$(date +%H%M%S).txt"; fail=1;; *) echo "$c: $r";; esac
done
# mem's two run-alone tests (w-r3o: a harness thread's stack can take the freed range during CreateHeap in a parallel suite).
case " ${@:-mem} " in *" mem "*)
  for t in an_allocation_while_the_fence_walks_does_not_take_the_piece the_card_reads_game_addresses_at_their_homes; do
    cargo test --profile diag -p mem --offline -j 12 $t -- --ignored --test-threads=1 2>&1 | grep -aq "test result: ok. 1 passed" && echo "mem alone: $t ok" || { echo "mem alone: $t FAILED"; fail=1; }
  done;;
esac
[ $fail = 0 ] && echo "GATE: pass at $(git log --oneline -1 | cut -c1-8)" || echo "GATE: FAIL (a regression: fix it before any push or run)"
exit $fail
