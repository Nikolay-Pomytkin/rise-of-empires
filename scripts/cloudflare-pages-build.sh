#!/usr/bin/env bash
# Cloudflare Pages git build, for previews of branches other than main (CI
# deploys main; see docs/packaging.md). The dashboard build command cannot be
# set from the repo; point it at this script. Output is client/dist: the
# landing page at /, the web game at /play/ (see scripts/build-site.sh).
set -euo pipefail

cd "$(dirname "$0")/.."

if ! command -v cargo >/dev/null 2>&1; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable --profile minimal
fi
if [ -f "${HOME}/.cargo/env" ]; then
  # shellcheck disable=SC1091
  . "${HOME}/.cargo/env"
fi

rustup target add wasm32-unknown-unknown
if ! command -v trunk >/dev/null 2>&1; then
  cargo install trunk --locked
fi

python3 -m pip install Pillow
bash scripts/build-site.sh
