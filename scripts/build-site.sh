#!/usr/bin/env bash
# Build the website into client/dist:
#   /          landing page (site/), with links to the desktop downloads
#   /play/     the web game (Trunk + Bevy WASM)
#   /wiki/     the wiki, generated from the game's data (tools/src/wiki)
#   /licenses/ LICENSE, LICENSE-ASSETS.txt, LICENSING.md, Cinzel-OFL.txt
#
# CI checks the site on pull requests and deploys it only from main.
# Needs cargo, wasm32-unknown-unknown, trunk, Node.js 20+ and Python 3 with Pillow
# and NumPy.
# `trunk serve` does not run this packaging step.
set -euo pipefail

cd "$(dirname "$0")/.."

if ! command -v node >/dev/null 2>&1; then
  echo "Node.js 20+ is required to package the web game (scripts/package-wasm.mjs)." >&2
  exit 1
fi
node -e 'const major = Number(process.versions.node.split(".")[0]); if (!(major >= 20)) { console.error("Node.js 20+ is required, found " + process.versions.node); process.exit(1); }'

# Stage the exact textures the browser will fetch before hashing them in
# client/build.rs. Native and plain Trunk builds use the original PNGs.
mkdir -p target
ROE_WEB_SPRITES="$(mktemp -d "$PWD/target/web-sprites.XXXXXXXX")"
export ROE_WEB_SPRITES
trap 'rm -rf "$ROE_WEB_SPRITES"' EXIT
python3 scripts/pack-units.py client/assets/sprites/units "$ROE_WEB_SPRITES/units"
python3 scripts/pack-world.py client/assets/sprites "$ROE_WEB_SPRITES"

# wasm-bindgen leaves the scripts of earlier builds where they are (CI keeps
# target between runs), and Trunk has the page fetch every one it finds there.
rm -rf client/dist target/wasm-bindgen
(
  cd client
  # Trunk treats NO_COLOR=1 as an invalid color setting.
  env -u NO_COLOR trunk build --release --public-url /play/ --dist dist/play
)
for group in terrain resources buildings units; do
  dest="client/dist/play/assets/sprites/$group"
  rm -f "$dest"/*.png
  cp "$ROE_WEB_SPRITES/$group/"* "$dest/"
done
# Trunk's copy-dir publishes every file under client/assets. Native packages
# keep the 1440 and 2160 menu paintings. The browser hash table names only
# the 1080p files (client/build.rs), so drop the larger copies before the
# site is measured and published. `trunk serve` does not run this step.
menu_dist="client/dist/play/assets/menu"
if [[ -d "$menu_dist" ]]; then
  find "$menu_dist" -maxdepth 1 -type f \( -name '*-1440.webp' -o -name '*-2160.webp' \) -delete
fi
cp -R site/. client/dist/
cargo run --quiet -p tools --bin wiki -- client/dist/wiki

# The terms page links these four paths. Same files as the desktop packages.
# Done before the wasm packager walks the tree, so the size check sees them.
bash scripts/stage-licenses.sh client/dist/licenses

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

echo "Site built: client/dist (landing at /, game at /play/, wiki at /wiki/, licenses at /licenses/)"
