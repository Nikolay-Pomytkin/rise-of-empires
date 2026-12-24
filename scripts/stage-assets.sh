#!/usr/bin/env bash
# Gather the assets the desktop packages ship, the same for all of them.
#
#   scripts/stage-assets.sh <new folder>
#
# Everything in client/assets, with the units and the scenery packed: a third
# of the size, and a fraction of the graphics memory (docs/packaging.md). The
# originals stay where they are, and a build in this checkout draws from
# them. Needs Python 3 with Pillow and NumPy.
set -euo pipefail

if [ $# -ne 1 ]; then
  echo "usage: $0 <new folder>" >&2
  exit 1
fi
# What an earlier run left there would ship too.
if [ -e "$1" ]; then
  echo "$1 is there already: name a new folder" >&2
  exit 1
fi
mkdir -p "$1"
dest="$(cd "$1" && pwd)"

cd "$(dirname "$0")/.."

packed=(./sprites/units ./sprites/terrain ./sprites/resources ./sprites/buildings)
tar -C client/assets "${packed[@]/#/--exclude=}" -cf - . | tar -C "$dest" -xf -
python3 scripts/pack-units.py client/assets/sprites/units "$dest/sprites/units"
python3 scripts/pack-world.py client/assets/sprites "$dest/sprites" --lossless
echo "Staged the assets in $dest ($(du -sh "$dest" | cut -f1))"
