# What a frame costs the processor on a Mac with three cores, by how the work is spread; what the menu, a pause and a covered window
# cost; whether leaving covered ground out changes a pixel; and what the passes cost the chip.
cd desk; export WARN=2; T=hooks/turns.sh; say() { echo "== $* $(date +%T)"; }
say try; LIMIT=200 hooks/run.sh main battle DESK_SIZE=1440x900 DESK_FRAMES=120 | tee results/try.txt
one=DESK_SINGLE=main,extract,render,graph; S="DESK_SIZE=1440x900 DESK_FRAMES=400"
say threads
for round in 1 2 3; do FROM=$((round-1)) $T results/threads.txt 1 "battle city" "main|main|$S" "threads|threads|$S" "one|main|$S $one" "pool1|main|$S DESK_POOL=1,1,1" "one-pool1-nopipe|main|$S $one DESK_POOL=1,1,1 DESK_PIPE=0"; done
say threads-fast; for round in 1 2; do FROM=$((round-1)) $T results/threads-fast.txt 1 "battle city" "main|main|$S DESK_FPS=0" "threads|threads|$S DESK_FPS=0"; done
say threads-eight; $T results/threads.txt 2 "mixed-ages" "main|main|$S" "threads|threads|$S"
say states; for round in 1 2; do FROM=$((round-1)) $T results/states.txt 1 battle "hidden-before|main|$S DESK_STATE=hidden DESK_FPS=60" \
  "hidden-after|unseen|$S DESK_STATE=hidden DESK_FPS=25 DESK_FRAMES=200" "paused|main|$S DESK_STATE=paused DESK_FPS=30 DESK_FRAMES=200" "menu|main|$S DESK_STATE=menu DESK_FPS=30 DESK_FRAMES=200" "menu-behind|main|$S DESK_STATE=menu DESK_FPS=4 DESK_FRAMES=40"; done
say pictures; export BUILDS="main ground"
for hour in 12 0; do
  hooks/views.sh city 60 "asis-$hour:0,0,0;camp-$hour:-2502,-2922,0.5;far-$hour:-2540,-3287,2" DESK_HOUR=$hour DESK_NO_UI=1
  hooks/views.sh fleet 60 "asis-$hour:0,0,0;ships-$hour:-1189,-3209,0.5;far-$hour:-1783,-2947,2" DESK_HOUR=$hour DESK_NO_UI=1
  hooks/views.sh mixed-ages 60 "asis-$hour:0,0,0;far-$hour:0,-3000,3" DESK_HOUR=$hour DESK_NO_UI=1
done > results/pictures.txt 2>&1
say chip; for size in 1440x900 2880x1800; do for round in 1 2; do FROM=$((round-1)) LIMIT=200 $T results/chip.txt 1 "city battle" "main-$size|main|DESK_SIZE=$size DESK_STILL=60 DESK_GPU=1" "ground-$size|ground|DESK_SIZE=$size DESK_STILL=60 DESK_GPU=1"; done; done
say window; hooks/window.sh results/window.txt main unseen
say done; ls -la results shots | tail -40
