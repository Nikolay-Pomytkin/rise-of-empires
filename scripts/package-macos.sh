#!/usr/bin/env bash
# Package the macOS app bundle and zip it.
#
#   scripts/package-macos.sh <client binary> <version> <output .zip>
#
# Used by .github/workflows/release.yml with a universal (arm64 + x86_64)
# binary; works the same locally with a single-architecture one. The bundle is
# ad-hoc signed only: it is not notarized, so Gatekeeper asks the player to
# allow it on first launch (see the download page).
set -euo pipefail

if [ $# -ne 3 ]; then
  echo "usage: $0 <client binary> <version> <output .zip>" >&2
  exit 1
fi
binary=$1
version=$2
out=$3

cd "$(dirname "$0")/.."

app_name="Rise of Empires"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
app="$stage/$app_name.app"

mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/rise-of-empires"
chmod +x "$app/Contents/MacOS/rise-of-empires"
# The game looks for Contents/Resources/assets (see native_asset_path in
# client/src/main.rs). Notices sit beside that folder, and must be in place
# before the signature below so the signed bundle includes them.
cp -R client/assets "$app/Contents/Resources/assets"
bash scripts/stage-licenses.sh "$app/Contents/Resources/licenses"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>$app_name</string>
    <key>CFBundleDisplayName</key>
    <string>$app_name</string>
    <key>CFBundleIdentifier</key>
    <string>com.riseofempires.game</string>
    <key>CFBundleExecutable</key>
    <string>rise-of-empires</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$version</string>
    <key>CFBundleVersion</key>
    <string>$version</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.strategy-games</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST

# Apple silicon refuses to run unsigned code; an ad-hoc signature is enough
# to launch once the player allows the app.
codesign --force --deep --sign - "$app"

mkdir -p "$(dirname "$out")"
rm -f "$out"
ditto -c -k --keepParent "$app" "$out"
echo "Packaged $out ($(du -h "$out" | cut -f1))"
