#!/usr/bin/env bash
# Install the same notices beside the game assets on every platform.
set -euo pipefail

if [ "$#" -ne 1 ] || [ -z "$1" ]; then
  echo "usage: $0 <destination directory>" >&2
  exit 1
fi

root=$(cd "$(dirname "$0")/.." && pwd)
files=("$root/LICENSE" "$root/LICENSE-ASSETS.txt" "$root/LICENSING.md" "$root/client/assets/fonts/Cinzel-OFL.txt")
for file in "${files[@]}"; do
  if [ ! -s "$file" ]; then
    echo "missing license file: $file" >&2
    exit 1
  fi
done
mkdir -p "$1"
cp "${files[@]}" "$1/"
