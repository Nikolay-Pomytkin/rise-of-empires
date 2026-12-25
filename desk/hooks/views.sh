#!/bin/zsh
# views.sh <save> <frames> <shots> [NAME=value...]: the same moment in both builds, at twice the pixels of 1600x900.
D=${0:A:h:h}; save=$1; still=$2; shots=$3; shift 3; mkdir -p $D/shots
for what in ${=BUILDS:-before after}; do WARN=${WARN:-0} $D/hooks/run.sh $what $save DESK_STILL=$still DESK_SIZE=${SIZE:-1600x900} DESK_SCALE=${SCALE:-2} DESK_SHOTS="$shots" DESK_OUT=$D/shots/$what-$save "$@"; done
