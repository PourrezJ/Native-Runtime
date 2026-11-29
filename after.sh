#!/usr/bin/env bash
# Follow a card run started with cardrun.sh: press Enter (follow.sh), take stills from the door on, then print the
# run's short summary (world frames, last frame lines, the stop, stills, Direct3D errors, the verdict's first line).
#   bash scratch/port/after.sh <run> [secs]
cd "/c/Claude/Victory 30FPS Playable" || exit 1
R=$1; S=${2:-900}; L=logs/native/$R.log
(sleep 108; for i in $(seq 10); do tasklist 2>/dev/null | grep -qi victory-native-run || break; touch logs/native/still-now; [ $i -le 4 ] && sleep 12 || sleep 60; done) >/dev/null 2>&1 &
bash scratch/port/follow.sh $R 20 $S > logs/native/$R.follow.txt 2>&1
grep -aE "^sec " $L | awk '{for(i=1;i<=NF;i++) if($i=="draws") d=$(i+1); f=$3; if (d+0>100*f && f>0) {n+=f; if(!s) s=$2; e=$2}} END{print "frames of over 100 draws:", n+0, "from sec", s, "to", e}'
grep -aE "^sec " $L | tail -12 | grep -oE "^sec [0-9]+: [0-9]+ frames, frame ms median [0-9.]+ worst [0-9.]+, card ms median [0-9.]+|gfx: draws [0-9]+|card in use MB [0-9]+" | paste -sd' ' | sed 's/sec /\nsec /g'; echo
grep -a "^STALL no present\|^CRASH\|RemoveDevice\|^STOP" $L | cut -c1-150 | tail -3
n=$(grep -an "^STALL no present" $L | tail -1 | cut -d: -f1)
[ -n "$n" ] && awk -v n=$n 'NR>=n' $L | grep -a "THE CARD IS HERE\|last indirect call.*HUGE" | sed 's/STALL gfx:   //' | cut -c1-240 | head -3
grep -a "host: still at present" $L | tail -4 | grep -o "present [0-9]*.*max pixel [0-9]*" | sed 's/C:.*stills.//'
awk -F'\t' '$1=="ERROR" {print $2" x"$3}' logs/native/$R.d3d-messages.tsv | sort | uniq -c | head -6
head -3 logs/native/$R.verdict.md | tail -1
G='^sec [0-9]+|system commit free MB [0-9]+|process commit MB [0-9]+|card in use MB [0-9]+|card shared segment in use MB [0-9]+|staging: held MB [0-9]+'
grep -aE "^sec " $L | awk 'NR%25==5' | grep -oE "$G" | paste -sd' ' | sed 's/sec /
sec /g' | tail -30; echo
grep -aE "^sec " $L | tail -1 | grep -oE "$G" | paste -sd' '
grep -a "commit free\|exit" logs/native/$R.cardrun.txt | head -5
