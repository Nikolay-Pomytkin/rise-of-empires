#!/usr/bin/env bash
# Build the website into client/dist:
#   /       landing page (site/), with links to the desktop downloads
#   /play/  the web game (Trunk + Bevy WASM)
#   /wiki/  the wiki, generated from the game's data (tools/src/wiki)
#
# Used by CI, which deploys main, and by Cloudflare Pages for previews
# (scripts/cloudflare-pages-build.sh).
# Needs cargo, the wasm32-unknown-unknown target, and trunk.
set -euo pipefail

cd "$(dirname "$0")/.."

rm -rf client/dist
(
  cd client
  trunk build --release --public-url /play/ --dist dist/play
)
cp -R site/. client/dist/
cargo run --quiet -p tools --bin wiki -- client/dist/wiki

echo "Site built: client/dist (landing at /, game at /play/, wiki at /wiki/)"
