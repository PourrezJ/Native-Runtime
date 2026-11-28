#!/usr/bin/env bash
# A guided run's eyes and fingers: look.sh <run> [key[:ms] ...] presses the keys (0.9 s apart) through
# run\input\keys.txt, waits [WAIT, default 2] s, asks the game for a still and writes it small to logs\native\<run>-look.png.
L="/c/Claude/Victory 30FPS Playable/logs/native"; K="/c/Claude/Victory 30FPS Playable/run/input/keys.txt"; run="$1"; shift
for k in "$@"; do echo "$k" >> "$K"; sleep 0.9; done
sleep "${WAIT:-2}"; touch "$L/still-now"
for i in $(seq 40); do [ -e "$L/still-now" ] || break; sleep 0.25; done; sleep 1.5
f=$(ls -t "$L/$run-stills"/*.bmp | head -1)
python -I -c "
import sys
from PIL import Image
im=Image.open(sys.argv[1]); im.thumbnail((1280,720)); im.save(sys.argv[2])" "$f" "$L/$run-look.png" && echo "$(basename "$f") -> $run-look.png"
grep -anE "^STOP|^CRASH|RemoveDevice" "$L/$run.log" | cut -c1-200 | head -3
