#!/bin/zsh
# turns.sh <results file> <rounds> "<scenes>" <config>...: runs of the harness taking turns, for table2.py. A config is "name|program|NAME=value NAME=value...".
# Run it through gently.sh --alone in pieces of two minutes or so. SLOW=1: only on the slow cores, like a weak laptop.
D=${0:A:h:h}; out=$1; rounds=$2; scenes=(${=3}); shift 3
for round in $(seq $rounds); do for scene in $scenes; do
  order=($@); [ $((round % 2)) = 0 ] && order=(${(Oa)order})
  for c in $order; do
    parts=("${(@s:|:)c}"); name=$parts[1]; program=$parts[2]
    echo "## $name $scene round ${FROM:-0}+$round load $(uptime | sed 's/.*averages: //' | cut -d' ' -f1) $(date +%T)" >> $out
    WARN=-1 LIMIT=${LIMIT:-100} ${SLOW:+taskpolicy} ${SLOW:+-b} $D/hooks/run.sh $program $scene ${=parts[3]} >> $out
  done
done; done
