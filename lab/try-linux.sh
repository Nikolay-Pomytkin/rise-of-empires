#!/usr/bin/env bash
# try-linux.sh <package.tar.gz> <out folder> [part...]: behaves like a player with the Linux package. Everything runs without a network.
set -u
pkg=$(realpath "$1"); out=$(mkdir -p "$2" && realpath "$2"); shift 2; parts=${*:-facts bare menu match broken twice wayland}
here=$(cd "$(dirname "$0")" && pwd)
say() { echo "[$(date +%H:%M:%S)] $*" | tee -a "$out/report.txt"; }
now() { date +%s.%N; }
since() { python3 -c "import sys;print(f'{float(sys.argv[2])-float(sys.argv[1]):.1f}')" "$1" "$(now)"; }

home="/home/Jürgen Müller"; games="$home/Spiele für zu Hause & Büro/Neuer Ordner (2)"
sudo mkdir -p "$games"; sudo chown -R "$(id -u):$(id -g)" "$home"
t=$(now); tar -xzf "$pkg" -C "$games"; say "unpacked in $(since "$t") s: $(du -sh "$games/rise-of-empires" | cut -f1), $(find "$games" -type f | wc -l) files, archive $(du -h "$pkg" | cut -f1)"
game="$games/rise-of-empires/rise-of-empires"
[ -x "$game" ] && say "the program is executable after unpacking: $(stat -c %A "$game")" || say "NOT EXECUTABLE after unpacking"

# offline <name> <VAR=value...> -- [program]: starts the game with no network, from another folder; its words go to <name>.log, its end to <name>.end.
offline() {
  local name=$1; shift; local vars=(); while [ $# -gt 0 ] && [ "$1" != -- ]; do vars+=("$1"); shift; done; shift || true
  local what=${1:-$game}
  ( cd /var/tmp && sudo unshare --net -- setpriv --reuid "$(id -u)" --regid "$(id -g)" --init-groups env -i PATH=/usr/bin:/bin HOME="$home" LANG=C.UTF-8 DISPLAY="${DISPLAY:-}" "${vars[@]}" \
      bash -c 'echo $$ > "$1"; shift; exec "$@"' _ "$out/$name.pid" "$what" > "$out/$name.log" 2>&1; echo "$? $(date +%s.%N)" > "$out/$name.end" ) &
}
pid_of() { cat "$out/$1.pid" 2>/dev/null; }
ended() { [ -e "$out/$1.end" ]; }
wait_end() { local i; for i in $(seq $(( $2 * 5 ))); do ended "$1" && return 0; sleep 0.2; done; return 1; }
settings() { mkdir -p "$home/.config/rise-rts"; echo "$1" > "$home/.config/rise-rts/settings.ron"; }
forget() { rm -rf "$home/.config" "$home/.local" "$home/.cache"; }
window() { xdotool search --onlyvisible --name '^Rise of Empires$' 2>/dev/null | tail -1; }
wait_window() { local i; for i in $(seq $(( $1 * 10 ))); do w=$(window); [ -n "$w" ] && return 0; sleep 0.1; done; return 1; }
shot() { import -window root "$out/$1.png" 2>/dev/null; }
click() { xdotool mousemove --window "$w" "$1" "$2"; sleep 0.25; xdotool click "${3:-1}"; sleep 0.25; }
memory() { awk '/^(VmRSS|VmHWM|RssAnon|Threads)/{printf "%s %s ", $1, ($2>999? int($2/1024) " MB" : $2)}' "/proc/$1/status" 2>/dev/null; }
quit_clean() { # closes the window as its cross does
  local t; t=$(now); wmctrl -i -c "$w"
  if wait_end "$1" 20; then say "$1: closed by the window's cross in $(since "$t") s, code $(cut -d' ' -f1 "$out/$1.end")"; else say "$1: STILL RUNNING 20 s after the cross; killed"; kill -9 "$(pid_of "$1")"; wait_end "$1" 5; fi
}
problems() { grep -aE 'WARN|ERROR|panick|error|rror:' "$out/$1.log" | sed 's/\x1b\[[0-9;]*m//g' | cut -c1-260 | sort | uniq -c | sort -rn | head -12 | sed 's/^/      /' | tee -a "$out/report.txt"; }

for part in $parts; do say "=== $part"; case $part in
facts)
  readelf -d "$game" | grep -E 'NEEDED|RPATH|RUNPATH' | tee -a "$out/report.txt"
  ldd "$game" | tee "$out/ldd.txt" | grep -i 'not found' | tee -a "$out/report.txt"
  say "newest C library symbol asked for: $(objdump -T "$game" | grep -oE 'GLIBC_[0-9.]+' | sort -uV | tail -1)"
  strings -a "$game" | grep -oE 'lib[A-Za-z0-9_+-]+\.so(\.[0-9]+)*' | sort -u | tr '\n' ' ' | tee -a "$out/report.txt"; echo | tee -a "$out/report.txt"
  file -b "$game" | cut -c1-200 | tee -a "$out/report.txt"
  say "what the desktop takes it for: $(gio info -a standard::content-type "$game" 2>/dev/null | grep -o 'content-type.*')"
  ;;
bare) waits=() # fresh systems with nothing added: what do they say?
  for image in ubuntu:22.04 ubuntu:24.04 debian:12 fedora:latest archlinux:latest; do
    ( docker run --rm --network none -e HOME=/tmp -v "$games/rise-of-empires":/game:ro "$image" sh -c 'mkdir -p /tmp/.config/rise-rts; echo "(share_usage: false)" > /tmp/.config/rise-rts/settings.ron; timeout 20 /game/rise-of-empires; echo "code $?"' > "$out/bare-${image%%:*}-${image##*:}.log" 2>&1 ) &
    waits+=($!); done; wait "${waits[@]}"
  for f in "$out"/bare-*.log; do say "$(basename "$f" .log): $(sed 's/\x1b\[[0-9;]*m//g' "$f" | grep -vE '^(Unable|Digest|Status|[0-9a-f]+: |latest: |[0-9.]+: )' | tail -4 | cut -c1-300 | tr '\n' '|')"; done
  ;;
menu) # the first start there ever is, but for the usage reports
  forget; settings '(share_usage: false)'
  ffmpeg -loglevel error -f x11grab -framerate 4 -i "$DISPLAY" -vf scale=960:-1 -q:v 4 "$out/start-%03d.jpg" & rec=$!
  until [ -e "$out/start-001.jpg" ]; do sleep 0.05; done; t0=$(now)
  offline menu; if wait_window 60; then say "a window after $(since "$t0") s ($(xdotool getwindowgeometry "$w" | tr '\n' ' '))"; else say "NO WINDOW in 60 s"; fi
  sleep 14; kill $rec; python3 -I "$here/when.py" "$out" start 4 | tee -a "$out/report.txt"
  shot menu; say "menu: $(memory "$(pid_of menu)")"
  quit_clean menu; problems menu
  say "left behind: $(cd "$home" && find . -path './Spiele*' -prune -o -type f -printf '%p (%s) ' )"; cp "$home/.config/rise-rts/settings.ron" "$out/settings-after-first-start.ron" 2>/dev/null
  ;;
match) # a match of five minutes, with sound going into a file
  forget; settings '(share_usage: false, tutorial_offered: true)'
  printf 'pcm.!default { type file slave.pcm "null" file "%s" format raw }\nctl.!default { type null }\npcm.null { type null }\n' "$out/heard.raw" > "$home/.asoundrc"
  offline match; wait_window 60 || say "NO WINDOW"; sleep 9; shot match-menu
  t0=$(now); click 170 380; for i in $(seq 40); do sleep 1; [ $i = 2 ] || [ $i = 5 ] || [ $i = 10 ] || [ $i = 15 ] && shot "match-load-$i"; [ $i = 16 ] && break; done
  p=$(pid_of match); say "in the match after 16 s: $(memory "$p")"
  xdotool key Escape; sleep 0.7; shot match-esc; xdotool key Escape; sleep 0.5
  for m in $(seq "${MINUTES:-5}"); do for s in 1 2 3; do
      # what hands do: look round, zoom, draw a box, send people off
      xdotool keydown Right; sleep 0.8; xdotool keyup Right; xdotool keydown Left; sleep 0.8; xdotool keyup Left
      xdotool mousemove --window "$w" 420 180 mousedown 1; sleep 0.2; xdotool mousemove --window "$w" 860 480; sleep 0.2; xdotool mouseup 1; sleep 0.3
      click $((500 + 60 * s)) $((250 + 40 * s)) 3; click 640 330 4; click 640 330 5; sleep 14
    done; ended match && { say "IT ENDED in minute $m: code $(cat "$out/match.end")"; break; }
    shot "match-min-$m"; say "minute $m: $(memory "$p") cpu $(ps -o %cpu= -p "$p")%"
  done
  xdotool key Escape; sleep 1; shot match-pause; click 640 314; sleep 2; shot match-saved
  say "saves: $(find "$home" -name '*.save*' -printf '%p (%s) ')"
  click 640 561; sleep 4; shot match-back-in-menu; t=$(now); click 170 603
  if wait_end match 15; then say "match: Exit in the main menu ends it in $(since "$t") s, code $(cut -d' ' -f1 "$out/match.end")"; else shot match-not-gone; quit_clean match; fi; problems match
  python3 -I "$here/heard.py" "$out/heard.raw" | tee -a "$out/report.txt"; rm -f "$out/heard.raw" "$home/.asoundrc"
  say "left behind: $(cd "$home" && find . -path './Spiele*' -prune -o -type f -printf '%p (%s) ' )"; cp "$home/.config/rise-rts/settings.ron" "$out/settings-after-match.ron" 2>/dev/null
  ;;
broken) # what does it say when something is missing?
  settings '(share_usage: false, tutorial_offered: true)'
  one() { # <name> <what it is> <VAR...> [-- program]
    local name=$1 about=$2; shift 2; offline "$name" "$@"; local t; t=$(now); sleep 6; shot "$name"
    if ended "$name"; then say "$name ($about): gone, code $(cut -d' ' -f1 "$out/$name.end"). It said: $(sed 's/\x1b\[[0-9;]*m//g' "$out/$name.log" | grep -aE 'panick|rror|Unable|WARN|cannot|graphics' -A2 | cut -c1-330 | head -5 | tr '\n' '|')"
    else say "$name ($about): still there after 6 s"; problems "$name"; w=$(window); [ -n "$w" ] && quit_clean "$name" || { kill "$(pid_of "$name")"; wait_end "$name" 5; }; fi; }
  one no-graphics "no Vulkan driver" VK_DRIVER_FILES=/nonexistent.json VK_ICD_FILENAMES=/nonexistent.json
  one no-screen "neither X11 nor Wayland" DISPLAY=
  one weak-graphics "only the limits of WebGL2" WGPU_SETTINGS_PRIO=webgl2
  mkdir -p "$home/Nur das Programm"; cp "$game" "$home/Nur das Programm/"
  one no-assets "the program without its assets folder" -- "$home/Nur das Programm/rise-of-empires"
  chmod a-w "$home/.config" "$home/.config/rise-rts"; chmod a-w "$home/.config/rise-rts/settings.ron"
  one read-only "settings that can't be written"; chmod -R u+w "$home/.config"
  ;;
twice)
  settings '(share_usage: false, tutorial_offered: true)'
  offline first; wait_window 30; sleep 6; offline second; sleep 9; shot twice
  say "first $(ended first && echo gone || echo runs), second $(ended second && echo gone || echo runs), windows: $(xdotool search --onlyvisible --name '^Rise of Empires$' | wc -l)"
  kill "$(pid_of first)"; wait_end first 10; say "first after SIGTERM: code $(cut -d' ' -f1 "$out/first.end")"; w=$(window); quit_clean second; problems second
  ;;
smoke) # the check meant for release.yml
  forget; t=$(now); (cd "$out" && CI=1 python3 "$here/try-package.py" "$pkg" smoke) 2>&1 | tee -a "$out/report.txt"; say "smoke took $(since "$t") s"
  ;;
wayland)
  settings '(share_usage: false, tutorial_offered: true)'
  export XDG_RUNTIME_DIR=$(mktemp -d); chmod 700 "$XDG_RUNTIME_DIR"
  weston --backend=x11-backend.so --width=1600 --height=900 --socket=wl-try --idle-time=0 > "$out/weston.log" 2>&1 & wp=$!; sleep 3
  offline wayland DISPLAY= XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" WAYLAND_DISPLAY=wl-try; sleep 10; shot wayland
  if ended wayland; then say "wayland: gone, code $(cut -d' ' -f1 "$out/wayland.end")"; else say "wayland: runs, $(memory "$(pid_of wayland)")"; kill "$(pid_of wayland)"; wait_end wayland 5; fi; problems wayland; kill $wp
  ;;
esac; done
