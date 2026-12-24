#!/bin/zsh
# pairs.sh <build> <build> [hours]: the same moments in two builds, at noon and at night, without the interface, compared pixel by pixel (the first against
# the second). Run it through gently.sh, about a minute and a half for each hour. SCENES="city fleet..." for fewer.
D=${0:A:h:h}; a=$1; b=$2; hours=${3:-"12 0"}; mkdir -p $D/shots/pairs
typeset -A at; at=(city "asis:0,0,0;camp:-2502,-2922,0.5;far:-2540,-3287,2" fleet "asis:0,0,0;ships:-1189,-3209,0.5;far:-1783,-2947,2" battle "asis:0,0,0;fight:-2535,-3637,0.5;far:-2556,-3832,2" \
  forest "asis:0,0,0;far:-2600,-3100,2.5" mixed-ages "asis:0,0,0;whole:0,-3000,4;coast:-1200,-2600,1.5" frontier "asis:0,0,0;far:-2400,-3300,3")
for scene in ${=SCENES:-city fleet battle mixed-ages frontier}; do for hour in ${=hours}; do
  for what in $a $b; do WARN=0 LIMIT=150 $D/hooks/run.sh $what $scene DESK_STILL=${STILL:-60} DESK_SIZE=${SIZE:-1600x900} DESK_SCALE=${SCALE:-2} DESK_HOUR=$hour DESK_NO_UI=1 DESK_SHOTS="$at[$scene]" DESK_OUT=$D/shots/pairs/$what-$scene-$hour ${=MORE} | grep -v "shot\|render schedules\|menu after\|opened after\|all art in"; done
  for shot in ${(s:;:)at[$scene]}; do n=${shot%%:*}; python3 $D/work/compare.py $D/shots/pairs/$a-$scene-$hour-$n.png $D/shots/pairs/$b-$scene-$hour-$n.png; done
done; done
