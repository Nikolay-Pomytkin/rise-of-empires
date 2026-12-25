#!/bin/zsh
# run.sh <folder in bin> <save> [NAME=value...]: the harness once, without a window, a sound or a network, with settings of its own.
D=${0:A:h:h}; what=$1; save=$2; shift 2
cd $D/bin/$what || exit 1
log=$D/logs/$what-$save-$(date +%H%M%S).log; mkdir -p $D/logs
limit=(/usr/bin/perl -e 'alarm shift; exec @ARGV' ${LIMIT:-240}); clean=(env -i PATH=/usr/bin:/bin HOME=$D/home TMPDIR=${TMPDIR:-/tmp} RISE_SAVES_DIR=$D/saves DESK_SAVE=$save ${DISPLAY:+DISPLAY=$DISPLAY} "$@")
if [ $(uname) = Linux ]; then [ -f $D/steady.so ] && clean+=(LD_PRELOAD=$D/steady.so)
  sudo -n unshare -n -- setpriv --reuid $(id -u) --regid $(id -g) --clear-groups $clean WGPU_BACKEND=vulkan $limit ./client > $log 2>&1
else $clean $limit /usr/bin/sandbox-exec -f $D/hooks/quiet.sb ./client > $log 2>&1; fi
code=$?
grep -h DESK $log | sed "s/^.*DESK/$what $save:/"; grep -hE 'ERROR|panicked|WARN' $log | grep -v DESK | sort | uniq -c | awk -v n=${WARN:-4} "NR<=n"; [ $code = 0 ] || echo "$what $save ended with $code"
