#!/usr/bin/env bash
# Package the Linux game as a .tar.gz.
#
#   scripts/package-linux.sh <client binary> <output .tar.gz> [assets]
#
# Used by .github/workflows/release.yml, once for each architecture; works
# the same locally. `assets` is a folder made by scripts/stage-assets.sh, to
# pack the art once for several packages; without it this makes its own. The
# archive holds one folder, `rise-of-empires`, with the game, its `assets`
# beside it (where the game looks for them; see packaged_asset_dir in
# client/src/main.rs), and a `licenses` directory beside `assets`. It is a
# tarball and not a zip so that the game stays marked as a program when it is
# unpacked.
set -euo pipefail

if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <client binary> <output .tar.gz> [assets]" >&2
  exit 1
fi
# All paths as given from where it was run, before moving to the repo.
binary="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
mkdir -p "$(dirname "$2")"
out="$(cd "$(dirname "$2")" && pwd)/$(basename "$2")"
assets="${3:+$(cd "$3" && pwd)}"

cd "$(dirname "$0")/.."

name="rise-of-empires"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
dir="$stage/$name"

mkdir -p "$dir"
cp "$binary" "$dir/$name"
chmod 755 "$dir/$name"
if [ -n "$assets" ]; then
  cp -R "$assets" "$dir/assets"
else
  bash scripts/stage-assets.sh "$dir/assets"
fi
bash scripts/stage-licenses.sh "$dir/licenses"

rm -f "$out"
# Owned by root in the archive, whoever packed it.
tar -C "$stage" --owner=0 --group=0 --numeric-owner -czf "$out" "$name"
echo "Packaged $out ($(du -h "$out" | cut -f1))"
