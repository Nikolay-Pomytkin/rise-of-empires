#!/usr/bin/env bash
# From the repository root. Requires Node, curl, C++17, libpng, libwebp and cwebp.
set -euo pipefail
out=client/assets/conquest
mkdir -p "$out" target/paint/tiles
node -e '
  for (const {pieces} of require("./client/src/conquest/atlas/world.json"))
    for (const {border} of pieces)
      console.log(border.length, ...border.flat());
' >target/paint/geo.dat
(
  cd target/paint
  for x in {0..31}; do
    for y in {0..31}; do
      if [[ ! -s tiles/${x}_${y}.png ]]; then echo "$x $y"; fi
    done
  done | xargs -P 8 -n 2 sh -c '
    test "$#" = 2 || exit 0
    file="tiles/${1}_${2}.png"
    curl -fsS --retry 3 -o "$file.tmp" "https://s3.amazonaws.com/elevation-tiles-prod/terrarium/5/$1/$2.png" &&
      mv "$file.tmp" "$file"
  ' map
  for tool in terrain pieces; do
    "${CXX:-c++}" -O3 -std=c++17 "../../tools/art/conquest/$tool.cpp" $(pkg-config --cflags --libs libpng libwebp) -o "$tool"
    "./$tool"
  done
)
cp target/paint/{relief,pieces}.webp "$out/"
cwebp -quiet -resize 1152 0 -q 86 "$out/relief.webp" -o "$out/overview.webp"
