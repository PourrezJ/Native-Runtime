#!/usr/bin/env bash
# follow.sh <run> [enter-after-first-present-secs=20] [max-follow-secs=1700]
# Waits for the run's real first present, presses Enter that many seconds later, follows the run
# to its end (stop, crash, device removal or exit), then prints the outcome lines.
cd "/c/Claude/Victory 30FPS Playable"; run="$1"; L="logs/native/$run.log"; after="${2:-20}"; max="${3:-1700}"
for i in $(seq 200); do [ -e "$L" ] && grep -aqE "first present returned|^STOP|^CRASH|panicked at" "$L" && break; sleep 2; done
if ! grep -aqE "^STOP|^CRASH|panicked at" "$L"; then
  # (owner, 2026-11-29: "you were not pressing the key to get the intro started, I did") One Enter 20 s after the
  # first present came before the start screen when the machine was cold. Enter is now pressed again every 6 s for a
  # minute (ten presses; the load that follows the start screen ignores it, and the world comes later than that).
  sleep "$after"; for k in $(seq 10); do bash scratch/port/look.sh "$run" Enter >/dev/null 2>&1; sleep 3; done
  for i in $(seq $((max / 4))); do grep -aqE "^STOP|^CRASH|RemoveDevice|panicked at" "$L" && break; tasklist | grep -qi victory-native-run || break; sleep 4; done
fi
date +%H:%M:%S; grep -a "first present returned" "$L" | head -1 | cut -c1-80; grep -a "^keys:" "$L" | head -1 | cut -c1-60
grep -aE "^sec " "$L" | tail -n 1 | grep -o "^sec [0-9]*: [0-9]* frames, frame ms median [0-9.]*\|card ms median [0-9.]*\|loader total MB [0-9]*\|card in use MB [0-9]*\|card budget MB [0-9]*" | tr '\n' ' '; echo
grep -aE "^STOP|^CRASH|RemoveDevice|panicked at|all ones" "$L" | cut -c1-300 | head -6
grep -a "^WENT ON\|^GAP" "$L" | cut -c1-200 | sort | uniq -c | head -24
awk -F'\t' '$1=="ERROR" && $2!=232 {print $2" x"$3": "substr($6,1,260)}' "logs/native/$run.d3d-messages.tsv" 2>/dev/null | head -5
WAIT=0 bash scratch/port/look.sh "$run" 2>/dev/null | head -1
