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

# The pages around the game run only the site's own script files: the
# headers they are sent with (site/_headers) stop a script written into a
# page, so one that crept in would silently not run.
if grep -rnE '<script[^>]*>' client/dist --include='*.html' --exclude-dir=play | grep -v ' src='; then
  echo "A page outside /play/ has a script written into it; put it in a file (see site/_headers)." >&2
  exit 1
fi

echo "Site built: client/dist (landing at /, game at /play/, wiki at /wiki/)"
