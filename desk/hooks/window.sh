#!/bin/zsh
# window.sh <results file> <folder in bin>...: the real game in a real window; after 8 s another window covers it for 10 s, later it is hidden for 8 s.
# Only on a machine nobody sits at (GitHub's).
[ -n "$GITHUB_ACTIONS" ] || { echo "not here: this opens windows"; exit 1; }
D=${0:A:h:h}; out=$1; shift
[ -x $D/cover ] || swiftc -O $D/hooks/cover.swift -o $D/cover || exit 1
for what in $@; do
  echo "## $what in a window $(date +%T)" >> $out
  touch $D/logs/.mark; WARN=6 LIMIT=170 $D/hooks/run.sh $what ${SCENE:-battle} DESK_SIZE=1440x900 DESK_WINDOW=45 >> $out & game=$!
  told() { local log; log=$(find $D/logs -name "$what-${SCENE:-battle}-*.log" -newer $D/logs/.mark | head -1); [ -n "$log" ] && grep -q "DESK second $1:" $log; }
  until_told() { for i in {1..240}; do told $1 && return 0; kill -0 $game 2>/dev/null || return 1; sleep 0.5; done; return 1; }
  if until_told 8; then
    $D/cover 0 10 | while read word; do echo "== $word" >> $out; done
    until_told 26 && { /usr/bin/perl -e 'alarm shift; exec @ARGV' 10 osascript -e 'tell application "System Events" to set visible of (first process whose name is "client") to false' >> $out 2>&1 && echo "== hidden" >> $out; }
    until_told 34 && { /usr/bin/perl -e 'alarm shift; exec @ARGV' 10 osascript -e 'tell application "System Events" to set visible of (first process whose name is "client") to true' >> $out 2>&1 && echo "== shown" >> $out; }
  fi
  wait $game
done
