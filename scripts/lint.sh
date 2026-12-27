#!/usr/bin/env bash
# Check that the workspace builds without warnings, as CI does: with the Rust
# version CI is pinned to and warnings denied, natively (every target, tests
# included) and for the browser.
#
#   bash scripts/lint.sh          # check
#   bash scripts/lint.sh --fix    # first apply the compiler's own suggestions
#                                 # (`cargo fix`, e.g. `1.5` -> `1.5_f32`), then check
#
# It installs that Rust version next to yours if it is missing, and builds in
# its own target directory (target/lint), so your usual builds keep their cache.
# To try a newer Rust before bumping the pin: RUST_TOOLCHAIN=stable bash scripts/lint.sh --fix
set -euo pipefail
cd "$(dirname "$0")/.."

# Keep in step with the toolchain in .github/workflows/ci.yml, server.yml and release.yml.
toolchain="${RUST_TOOLCHAIN:-1.101.0}"
rustup toolchain install "$toolchain" --profile minimal \
  --component rustfmt --target wasm32-unknown-unknown >/dev/null
cargo=(cargo "+$toolchain")
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target/lint}"

if [[ "${1:-}" == "--fix" ]]; then
  "${cargo[@]}" fix --workspace --all-targets --allow-dirty --allow-staged
  "${cargo[@]}" fix -p client --target wasm32-unknown-unknown --allow-dirty --allow-staged
  "${cargo[@]}" fmt --all
fi

export RUSTFLAGS="-D warnings"
"${cargo[@]}" check --workspace --all-targets
"${cargo[@]}" check -p client -p protocol --target wasm32-unknown-unknown
"${cargo[@]}" check -p sim --target wasm32-unknown-unknown --features wasm_api
echo "No warnings with Rust $toolchain."
