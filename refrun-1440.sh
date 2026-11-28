#!/usr/bin/env bash
# (refrun-1440.sh: refrun2.sh with VICTORY_NATIVE_1440P=1, its own launcher's default output)
# A reference run of VIctory-NVIDIA (github.com/trustno1-coder/VIctory-NVIDIA, built from its own source in
# C:\Claude\tools\refs\VIctory-NVIDIA; nothing of it enters our tree; ideas only), as its own: its release
# binary with its own launcher's settings (Play-VIctory.cmd's defaults), on this card with the owner's dump.
#   bash refrun2.sh <tag> [seconds, default 300]
# - NO desktop screenshots of any kind. What it shows is measured by PresentMon and its own log only.
# - An isolated home: VICTORY_HOME, its cache and its data (the title's saves) under
#   C:\Claude\tools\refs\nvidia-home; never %LOCALAPPDATA%, never the owner's saves.
# - The same locks as cardrun.sh: waits for CARD-RUN and for any running game, checks commit, holds CARD-RUN
#   and TRAIN-PAUSE for its length.
# - The console model is Series X (the owner's rule; its own launcher says series-s).
# - Its log at the most detailed level its release build has (INFO: TRACE exists only in its diagnostics
#   build, which is not "as its own").
# - Keys: append lines to C:\Claude\tools\refs\nvidia-home\keys.txt while it runs (VICTORY_KEYS_FILE; e.g.
#   `echo Enter >> .../keys.txt` at its start screen), as in our runs.
# - The first time, its preload (`preload`: every shader translated, then the pipelines earlier runs used)
#   runs before the title, timed; later runs skip it (nvidia-home\preload-done).
P="/c/Claude/Victory 30FPS Playable/scratch/port"; L="/c/Claude/Victory 30FPS Playable/logs/native"
R=/c/Claude/tools/refs/VIctory-NVIDIA; E="$R/target/release/victory.exe"
# REF_TRACE=1 (refrun2-trace.sh): its diagnostics build, the deepest log it has (see there).
[ "$REF_TRACE" = 1 ] && E="$R/target-diag/release/victory.exe"
G='C:\Claude\Victory 30FPS Playable\My Xbox Build (Extracted)'; H='C:\Claude\tools\refs\nvidia-home'; HU=/c/Claude/tools/refs/nvidia-home
PM="/c/Claude/tools/presentmon/2.6.0/PresentMon-2.6.0-x64.exe"
tag="$1"; secs="${2:-300}"; F="$P/CARD-RUN"
[ -x "$E" ] || { echo "no reference binary at $E"; exit 1; }
game() { tasklist 2>/dev/null | grep -qi "victory-native" && return 0; powershell -NoProfile -Command "if (Get-CimInstance Win32_Process -Filter \"Name='victory.exe'\" | Where-Object { \$_.CommandLine -match ' run ' }) { exit 0 } else { exit 1 }" 2>/dev/null; }
for i in $(seq 60); do if [ ! -e "$F" ] && ! game; then break; fi; sleep 10; done
[ -e "$F" ] && { echo "card still held by: $(cat "$F")"; exit 1; }
stop_ref() { powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \"Name='victory.exe'\" | Where-Object { \$_.CommandLine -match ' run ' } | ForEach-Object { Stop-Process -Id \$_.ProcessId -Force }" >/dev/null 2>&1; }
free() { powershell -NoProfile -Command "[int]((Get-CimInstance Win32_OperatingSystem).FreeVirtualMemory/1MB)" 2>/dev/null | tr -d '\r'; }
for i in $(seq 60); do f=$(free); [ "${f:-0}" -ge 24 ] && break; [ $((i % 6)) = 1 ] && echo "waiting for memory: ${f} GB commit free"; sleep 10; done
f=$(free); [ "${f:-0}" -ge 24 ] || { echo "not enough memory for a run: ${f} GB commit free"; exit 1; }
echo "commit free at launch: ${f} GB"
touch "$P/TRAIN-PAUSE"
for i in $(seq 60); do tail -n 1 "$L/autotrain.log" 2>/dev/null | grep -qE "train auto[0-9]+:" || break; sleep 10; done
echo "orchestrator reference run $tag (VIctory-NVIDIA) $(date +%H:%M:%S)" > "$F"
mkdir -p "$HU/cache" "$HU/data"; : > "$HU/keys.txt"
echo "reference $(git -C "$R" log --oneline -1 | cut -c1-70)"
# Nothing of ours or of an earlier shell carries over: every VICTORY_ variable cleared first (no
# VICTORY_SAVE_DATA, SAVE_SHARE, MENU_FILE or WARMUP_* from elsewhere; those are its `play` launcher's).
for v in $(compgen -e | grep "^VICTORY_"); do unset "$v"; done
# Its own launcher's settings (Play-VIctory.cmd), the paths moved into the isolated home.
export VICTORY_HOME="$H" VICTORY_GAME_DIR="$G" VICTORY_CACHE_DIR="$H\\cache" VICTORY_DATA_DIR="$H\\data" \
  VICTORY_KEYS_FILE="$H\\keys.txt" VICTORY_LOG=info VICTORY_NATIVE_1440P=1 \
  VICTORY_AMBIENT_AIR=1.5 VICTORY_TEXTURE_NO_WAIT=1 VICTORY_RELAY=2 VICTORY_WIDE_BACK=1 VICTORY_CARD_REHASH_RUNS=1 \
  VICTORY_JOIN_COPIES=1 VICTORY_INDIRECT_WINDOW=1 VICTORY_RELAY_COPY=1 VICTORY_CARD_STEPS=2 VICTORY_INDIRECT_BATCH=2 \
  VICTORY_MAP_THREADS=1 VICTORY_CARD_AWAKE=1 VICTORY_SHOW_AFTER=1 VICTORY_AMBIENT=0.8 VICTORY_THIN=1 VICTORY_JOIN_PARTS=8 \
  VICTORY_UPLOAD_AHEAD=1 VICTORY_LEVELS_ON_DEMAND=1 VICTORY_CARD_BUFFERS_MIN_KB=64
ERR="$L/$tag.err.txt"; CAP_GB="${REF_LOG_CAP_GB:-20}"
if [ "$REF_TRACE" = 1 ]; then
  # Debug and trace where the title's asks are logged: every title path (files), runtime
  # services (each call site once), memory, DirectStorage submits and requests, XG texture
  # computers, audio, saves, resources and their allocation sizes (description: size, format,
  # flags), texture uploads, queues and lists, pipelines with their shaders, the first 64 draws.
  # Not the per-frame bookkeeping of its host layer (host, watch, descriptor, shadow stay at info).
  export VICTORY_LOG="info,victory_hle=debug,victory_hle::modules::dstorage=trace,victory_loader=debug,victory_gpu::resource=debug,victory_gpu::texture=debug,victory_gpu::list=debug,victory_gpu::queue=debug,victory_gpu::device=debug,victory_gpu::pipeline=trace,victory_gpu::draw=debug" \
    VICTORY_LOG_FILE="$(cygpath -w "$ERR")" VICTORY_DSTORAGE_LOG="$(cygpath -w "$L/$tag.dstorage.tsv")"
  # Its streaming log, a line per request (R: queue, number, file, offset, source bytes,
  # destination bytes, options, enqueued, submitted, started, done, result), per status (S, P),
  # per file opened (F), and the title's mapping costs each second (M).
  rm -f "$ERR" "$L/$tag.dstorage.tsv"; ERR=/dev/null
  free_gb=$(df -BG --output=avail /c | tail -1 | tr -dc 0-9)
  if [ "${free_gb:-0}" -lt $((CAP_GB + 10)) ]; then
    echo "only ${free_gb} GB free on C: for a log capped at ${CAP_GB} GB"; rm -f "$F" "$P/TRAIN-PAUSE"; exit 1
  fi
fi
if [ ! -e "$HU/preload-done" ]; then
  s=$(date +%s); "$E" preload "$G" < /dev/null > "$L/$tag.preload.txt" 2>&1; rc=$?
  echo "preload exit $rc in $(( $(date +%s) - s )) s"; tail -n 4 "$L/$tag.preload.txt" | cut -c1-200
  [ $rc = 0 ] && touch "$HU/preload-done"
fi
rm -f "$L/$tag.presentmon.csv"
"$PM" --output_file "$(cygpath -w "$L/$tag.presentmon.csv")" --no_console_stats --timed $((secs + 30)) --terminate_after_timed --session_name "victory_$tag" >/dev/null 2>&1 &
sleep 2
date +%s.%N > "$L/$tag.launch.txt"
# Each key line added while it runs, with its time from launch (sidebyside.py's Enter boundary).
( n=0; : > "$L/$tag.keys.tsv"; l0=$(cat "$L/$tag.launch.txt")
  while [ -e "$F" ]; do c=$(wc -l < "$HU/keys.txt"); if [ "$c" -gt "$n" ]; then
    t=$(awk -v a="$(date +%s.%N)" -v b="$l0" 'BEGIN{printf "%.2f", a-b}')
    tail -n $((c - n)) "$HU/keys.txt" | sed "s/^/$t	/" >> "$L/$tag.keys.tsv"; n=$c; fi; sleep 0.25; done ) &
# The logs' size every 30 s (<tag>.logsize.tsv: seconds, log MB, streaming log MB); past the
# cap (REF_LOG_CAP_GB, default 20) the run is stopped.
( : > "$L/$tag.logsize.tsv"; t=0
  while [ -e "$F" ]; do sleep 30; t=$((t + 30))
    a=$(( $(stat -c %s "$L/$tag.err.txt" 2>/dev/null || echo 0) / 1048576 )); b=$(( $(stat -c %s "$L/$tag.dstorage.tsv" 2>/dev/null || echo 0) / 1048576 ))
    echo "$t	$a	$b" >> "$L/$tag.logsize.tsv"
    if [ $((a + b)) -gt $((CAP_GB * 1024)) ]; then
      echo "log past ${CAP_GB} GB at ${t} s: run stopped" >> "$L/$tag.logsize.tsv"; stop_ref; fi
  done ) &
timeout "$secs" "$E" run "$G\\game_scarlett_master.exe" --console series-x --execute < /dev/null > "$L/$tag.out.txt" 2> "$ERR"; echo "reference run $tag exit $?"
sleep 2; "$PM" --terminate_existing_session --session_name "victory_$tag" >/dev/null 2>&1; sleep 3
stop_ref
rm -f "$F" "$P/TRAIN-PAUSE"
echo "log lines: out $(wc -l < "$L/$tag.out.txt") err $(wc -l < "$L/$tag.err.txt")"
grep -aiE "error|panic|refus|device removed|hung|out of memory" "$L/$tag.err.txt" | sed 's/^[0-9T:.Z-]* *//' | cut -c1-170 | sort | uniq -c | sort -rn | head -8
tail -n 3 "$L/$tag.err.txt" | cut -c1-220
python -I "$P/presentmon_summary.py" "$L/$tag.presentmon.csv" victory.exe
grep -a "^title\|^console" "$L/$tag.out.txt"   # its save folder: must be under nvidia-home
