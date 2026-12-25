#!/bin/zsh
# resize.sh <results file> <folder in bin>...: the real game in a real window, with pictures of the screen: as it opens, after its window was made smaller,
# larger, and after it was hidden and shown. Only on a machine nobody sits at (GitHub's).
[ -n "$GITHUB_ACTIONS" ] || { echo "not here: this opens windows"; exit 1; }
D=${0:A:h:h}; out=$1; shift; mkdir -p $D/shots/window
mac=; [ $(uname) = Darwin ] && mac=1
snap() { if [ $mac ]; then /usr/bin/perl -e 'alarm shift; exec @ARGV' 10 screencapture -x $D/shots/window/$1.png; else import -window root $D/shots/window/$1.png; fi; echo "== picture $1 $?" >> $out; }
size() { if [ $mac ]; then /usr/bin/perl -e 'alarm shift; exec @ARGV' 10 osascript -e "tell application \"System Events\" to set size of window 1 of (first process whose name is \"client\") to {$1, $2}" >> $out 2>&1; else xdotool search --name "Rise of Empires" windowsize $1 $2 >> $out 2>&1; fi; echo "== size $1 $2: $?" >> $out; }
for what in $@; do
  echo "## $what in a window that changes size $(date +%T)" >> $out
  touch $D/logs/.mark; WARN=8 LIMIT=170 $D/hooks/run.sh $what ${SCENE:-battle} DESK_SIZE=1200x700 DESK_WINDOW=${LONG:-30} ${=MORE} >> $out & game=$!
  told() { local log; log=$(find $D/logs -name "$what-${SCENE:-battle}-*.log" -newer $D/logs/.mark | head -1); [ -n "$log" ] && grep -q "DESK second $1:" $log; }
  until_told() { for i in {1..300}; do told $1 && return 0; kill -0 $game 2>/dev/null || return 1; sleep 0.5; done; return 1; }
  if until_told 5; then snap $what-1; size 900 600; until_told 9; snap $what-2; size 1300 760; until_told 13; snap $what-3; fi
  wait $game
done
