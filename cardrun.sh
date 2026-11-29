#!/usr/bin/env bash
# One game run on the card from the merged tree, the orchestrator's standard form:
#   bash cardrun.sh <run name> [seconds, default 420] [VAR=value ...]
# Gather mode by default (unwritten calls answered and gone past, the call listener on), PresentMon
# recording every present to the screen, the run ledger compared with the run before.
# Holds CARD-RUN and pauses the standing train for its length; never starts while another holds the card.
P="/c/Claude/Victory 30FPS Playable/scratch/port"; N="${TREE:-/c/Claude/Victory 30FPS Playable/native}"  # TREE=<a lane worktree>: a diagnosis run of that tree (the orchestrator only)
L="/c/Claude/Victory 30FPS Playable/logs/native"; PM="/c/Claude/tools/presentmon/2.6.0/PresentMon-2.6.0-x64.exe"
run="$1"; secs="${2:-420}"; shift; shift
F="$P/CARD-RUN"
# The machine must be the run's own (run 44: void, launched while two lanes ran their gates; the marker
# tells lanes a run is on, this tells the launcher lanes are building). Refuses and names what it found.
busy=$(tasklist 2>/dev/null | grep -i -E "^(cargo|rustc|link|pixrecords|pixtool|WinPixEngineHost|victory-native-run|(gfx|mem|stream|host|xlate|sys|app)-[0-9a-f]{16})\.exe" | awk '{print $1}' | sort | uniq -c | tr '
' ' ')
[ -n "$busy" ] && { echo "NOT STARTED: the machine is in use: $busy"; exit 3; }
# Only a GAME holds the card: our own runner, or an old-layer or reference runtime started with "run"
# (their translate and shaders jobs do not touch the card and must not hold a run up).
game() { tasklist 2>/dev/null | grep -qi "victory-native" && return 0; powershell -NoProfile -Command "if (Get-CimInstance Win32_Process -Filter \"Name='victory.exe'\" | Where-Object { \$_.CommandLine -match ' run ' }) { exit 0 } else { exit 1 }" 2>/dev/null; }
for i in $(seq 60); do if [ ! -e "$F" ] && ! game; then break; fi; sleep 10; done
[ -e "$F" ] && { echo "card still held by: $(cat "$F")"; exit 1; }
# The game allocates 6 GB at boot and grows from there: with less than 24 GB of commit free the run is void
# (gate3g: Windows refused the allocation and the game trapped). Wait up to 10 minutes, naming the largest.
free() { powershell -NoProfile -Command "[int]((Get-CimInstance Win32_OperatingSystem).FreeVirtualMemory/1MB)" 2>/dev/null | tr -d '\r'; }
# (run 20: Windows grows the page file as the game grows, 24 GB free reached 39.5 GB; with the staging fix the game
# peaks lower, and the machine sits at 21 to 22 GB free tonight: the guard is 20.)
for i in $(seq 60); do f=$(free); [ "${f:-0}" -ge 20 ] && break; [ $((i % 6)) = 1 ] && { echo "waiting for memory: ${f} GB commit free; largest:"; powershell -NoProfile -Command "Get-Process | Sort-Object PM -Descending | Select-Object -First 3 | ForEach-Object { '  {0} pid {1} {2:N0} MB' -f \$_.ProcessName, \$_.Id, (\$_.PM/1MB) }" 2>/dev/null | tr -d '\r'; }; sleep 10; done
f=$(free); [ "${f:-0}" -ge 20 ] || { echo "not enough memory for a run: ${f} GB commit free"; exit 1; }
echo "commit free at launch: ${f} GB"
# The train first, the lock after: the train's card tests wait while CARD-RUN exists, so holding the
# lock while waiting for the train made each wait for the other (gate4c lost five minutes to it).
touch "$P/TRAIN-PAUSE"
for i in $(seq 60); do tail -n 1 "$L/autotrain.log" | grep -qE "train auto[0-9]+:" || break; sleep 10; done
# GAME_ARGS=<words> among the VAR=value arguments: words handed to the game itself (its argv).
for a in "$@"; do case "$a" in GAME_ARGS=*) GAME_ARGS="${a#GAME_ARGS=}";; esac; done
echo "orchestrator $run $(date +%H:%M:%S)" > "$F"
# The keys file starts empty: lines left by earlier runs were all pressed at boot (25 Enters at 0.9 s in run 43).
: > "/c/Claude/Victory 30FPS Playable/run/input/keys.txt"
cd "$N" || exit 1
echo "main $(git log --oneline -1 main | cut -c1-70)"
# (runs 37 and 38: orch did not compile, the build's failure was one unread line, and the run used the exe of an
# older build.) A run is made only from a build that finished.
B=$(cargo build --profile diag -p app --offline 2>&1 | tail -4); echo "$B" | tail -1
echo "$B" | grep -q "Finished" || { echo "THE BUILD FAILED: no run is made"; echo "$B"; rm -f "$F" "$P/TRAIN-PAUSE"; exit 1; }
cp -f target/diag/victory-native.exe target/diag/victory-native-run.exe
rm -f "$L/$run.presentmon.csv"
# No process filter: without elevation PresentMon cannot target a process by name; the summary filters rows.
"$PM" --output_file "$(cygpath -w "$L/$run.presentmon.csv")" --no_console_stats --timed $((secs + 30)) --terminate_after_timed --session_name "victory_$run" >/dev/null 2>&1 &
sleep 2
env VICTORY_UNWRITTEN=continue VICTORY_LISTEN=1 VICTORY_MISSING_PROGRAMS=skip VICTORY_SOUND=1 VICTORY_STILLS=300,1500,4000,8000,12000,16000,20000,30000,40000,60000 \
    VICTORY_CACHE='C:\Claude\Victory 30FPS Playable\run\native-cache-next' VICTORY_RUN="$run" "$@" \
    timeout "$secs" ./target/diag/victory-native-run.exe $GAME_ARGS >/dev/null 2>"$L/$run.stderr.txt" &
gp=$!; sleep 6; wpid=$(tasklist 2>/dev/null | grep -i "victory-native-run" | awk '{print $2}' | head -1)
# The owner's order (2026-11-28): the game runs at above-normal priority, never the launching shell's (a background shell is below normal).
powershell -NoProfile -Command "Get-Process victory-native-run -ErrorAction SilentlyContinue | ForEach-Object { \$_.PriorityClass = 'AboveNormal' }; (Get-Process victory-native-run -ErrorAction SilentlyContinue | Select-Object -First 1).PriorityClass" 2>/dev/null | tr -d '
' | sed 's/^/game priority: /'
# (run 26: the process vanished with no crash line and no Windows report) the process's real exit status, read
# through a handle taken while it lives, and what it wrote to its standard error.
[ -n "$wpid" ] && powershell -NoProfile -Command "\$p=Get-Process -Id $wpid -ErrorAction SilentlyContinue; if (\$p) { \$null=\$p.Handle; \$p.WaitForExit(); 'exit status 0x{0:x8}' -f \$p.ExitCode }" > "$L/$run.exitcode.txt" 2>&1 &
wait $gp; echo "run $run exit $? (process id $wpid)"; sleep 2; cat "$L/$run.exitcode.txt" 2>/dev/null; tail -c 600 "$L/$run.stderr.txt" 2>/dev/null
# (run 19: the process vanished with the machine out of commit) what the machine has free once the game is gone.
echo "commit free at exit: $(free) GB"; sleep 30; echo "commit free 30 s after exit: $(free) GB"
sleep 2; "$PM" --terminate_existing_session --session_name "victory_$run" >/dev/null 2>&1; sleep 3
rm -f "$F" "$P/TRAIN-PAUSE"
prev=$(cat "$P/last-run.txt" 2>/dev/null); echo "$run" > "$P/last-run.txt"
G="$L/$run.log"
grep -anE "^(STOP|CRASH|PANIC)" "$G" | cut -c1-220 | head -5
grep -a "host: still at present" "$G" | grep -o "present [0-9]*.*max pixel [0-9]*" | sed 's/C:.*stills.//' | cut -c1-80 | tail -3
head -3 "$L/$run.score.md" | tail -1
python -I "$P/presentmon_summary.py" "$L/$run.presentmon.csv" victory-native "$wpid"
python "$P/runledger.py" "$run" $prev 2>&1 | head -n 34 | cut -c1-200
