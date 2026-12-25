cd ${0:A:h}; system_profiler SPDisplaysDataType | head -30
hooks/resize.sh results/window3.txt threads
hooks/window.sh results/window3.txt threads
hooks/states.sh results/window3.txt threads
cat results/window3.txt; for log in logs/*.log; do echo "--- $log"; grep -v 'DESK second' $log | tail -25; done
