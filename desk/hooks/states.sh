#!/bin/zsh
# states.sh <results file> <folder in bin>...: the real game in a real window that goes to full screen and back, then into the Dock and back: a picture after
# each step, and a second one a moment later to see whether it still moves. Only on a machine nobody sits at (GitHub's).
[ -n "$GITHUB_ACTIONS" ] || { echo "not here: this opens windows"; exit 1; }
D=${0:A:h:h}; out=$1; shift; mkdir -p $D/shots/window
snap() { /usr/bin/perl -e 'alarm shift; exec @ARGV' 10 screencapture -x $D/shots/window/$1.png; echo "== picture $1 $?" >> $out; }
turn() { /usr/bin/perl -e 'alarm shift; exec @ARGV' 10 osascript -e "tell application \"System Events\" to set value of attribute \"$1\" of window 1 of (first process whose name is \"client\") to $2" >> $out 2>&1; echo "== $1 $2: $?" >> $out; }
for what in $@; do
  echo "## $what in full screen and in the Dock $(date +%T)" >> $out
  touch $D/logs/.mark; WARN=8 LIMIT=170 $D/hooks/run.sh $what ${SCENE:-battle} DESK_SIZE=1200x700 DESK_WINDOW=60 >> $out & game=$!
  told() { local log; log=$(find $D/logs -name "$what-${SCENE:-battle}-*.log" -newer $D/logs/.mark | head -1); [ -n "$log" ] && grep -q "DESK second $1:" $log; }
  until_told() { for i in {1..300}; do told $1 && return 0; kill -0 $game 2>/dev/null || return 1; sleep 0.5; done; return 1; }
  if until_told 5; then
    snap $what-full-0; turn AXFullScreen true; sleep 6; snap $what-full-1; sleep 1; snap $what-full-2; turn AXFullScreen false; sleep 6; snap $what-full-3
    turn AXMinimized true; sleep 4; snap $what-dock-1; turn AXMinimized false; sleep 4; snap $what-dock-2; sleep 1; snap $what-dock-3
  fi
  wait $game
done
