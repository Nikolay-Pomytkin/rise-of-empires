#!/usr/bin/env bash
# Build the website into client/dist:
#   /       landing page (site/), with links to the desktop downloads
#   /play/  the web game (Trunk + Bevy WASM)
#   /wiki/  the wiki, generated from the game's data (tools/src/wiki)
#
# Used by CI, which deploys main, and by Cloudflare Pages for previews
# (scripts/cloudflare-pages-build.sh).
# Needs cargo, wasm32-unknown-unknown, trunk, Node.js 20+ and Python 3 with Pillow.
# `trunk serve` does not run this packaging step.
set -euo pipefail

cd "$(dirname "$0")/.."

if ! command -v node >/dev/null 2>&1; then
  echo "Node.js 20+ is required to package the web game (scripts/package-wasm.mjs)." >&2
  exit 1
fi
node -e 'const major = Number(process.versions.node.split(".")[0]); if (!(major >= 20)) { console.error("Node.js 20+ is required, found " + process.versions.node); process.exit(1); }'

# Only the production web copy uses palettes. Hash those exact bytes in
# the client and ship them under the same logical names as the RGBA sheets.
mkdir -p target
ROE_WEB_UNITS="$(mktemp -d "$PWD/target/web-units.XXXXXXXX")"
export ROE_WEB_UNITS
trap 'rm -rf "$ROE_WEB_UNITS"' EXIT
python3 scripts/pack-web-units.py client/assets/sprites/units "$ROE_WEB_UNITS"

rm -rf client/dist
(
  cd client
  # Trunk treats NO_COLOR=1 as an invalid color setting.
  env -u NO_COLOR trunk build --release --public-url /play/ --dist dist/play
)
cp "$ROE_WEB_UNITS"/*.png client/dist/play/assets/sprites/units/
cp -R site/. client/dist/
cargo run --quiet -p tools --bin wiki -- client/dist/wiki

# Keep a single linked game, including when it exceeds Pages' per-file cap.
# Parts are byte ranges. The script logs wasm, play assets, and the whole
# site as separate totals.
node scripts/package-wasm.mjs client/dist

# The pages around the game run only the site's own script files: the
# headers they are sent with (site/_headers) stop a script written into a
# page, so one that crept in would silently not run.
if grep -rnE '<script[^>]*>' client/dist --include='*.html' --exclude-dir=play | grep -v ' src='; then
  echo "A page outside /play/ has a script written into it; put it in a file (see site/_headers)." >&2
  exit 1
fi

echo "Site built: client/dist (landing at /, game at /play/, wiki at /wiki/)"
