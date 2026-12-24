#!/usr/bin/env bash
# Package a tiny fixture with the real project notices, without building Bevy.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

repo="$tmp/repo"
mkdir -p "$repo/scripts" "$repo/client/assets/fonts"
cp scripts/{stage-licenses,package-linux,package-macos}.sh "$repo/scripts/"
cp LICENSE LICENSE-ASSETS.txt LICENSING.md "$repo/"
cp client/assets/fonts/Cinzel-OFL.txt "$repo/client/assets/fonts/"

verify_package() {
  local dir=$1
  for file in LICENSE LICENSE-ASSETS.txt LICENSING.md; do
    cmp "$file" "$dir/licenses/$file"
  done
  cmp client/assets/fonts/Cinzel-OFL.txt "$dir/licenses/Cinzel-OFL.txt"
  cmp client/assets/fonts/Cinzel-OFL.txt "$dir/assets/fonts/Cinzel-OFL.txt"
}

printf 'test executable\n' > "$tmp/game"
bash "$repo/scripts/package-linux.sh" "$tmp/game" "$tmp/linux.tar.gz" "$repo/client/assets"
tar -xzf "$tmp/linux.tar.gz" -C "$tmp"
verify_package "$tmp/rise-of-empires"

if command -v codesign >/dev/null && command -v ditto >/dev/null && command -v clang >/dev/null; then
  echo 'int main(void) { return 0; }' | clang -x c - -o "$tmp/game"
  bash "$repo/scripts/package-macos.sh" "$tmp/game" "0.0.0-test" "$tmp/mac.zip" "$repo/client/assets"
  ditto -x -k "$tmp/mac.zip" "$tmp/mac"
  app="$tmp/mac/Rise of Empires.app"
  verify_package "$app/Contents/Resources"
  codesign --verify --deep --strict "$app"
fi

rm "$repo/LICENSING.md"
if bash "$repo/scripts/stage-licenses.sh" "$tmp/partial" 2>"$tmp/error"; then
  echo "packaging succeeded with a missing licensing guide" >&2
  exit 1
fi
grep -q LICENSING.md "$tmp/error"
test ! -d "$tmp/partial"
echo "License packaging checks passed."
