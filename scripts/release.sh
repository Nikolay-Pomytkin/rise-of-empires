#!/usr/bin/env bash
# Versioning and releases.
#
#   scripts/release.sh bump 0.2.0   Set the workspace version (and Cargo.lock).
#                                   Commit it on a branch and merge it as usual.
#   scripts/release.sh tag          On an up-to-date main, tag the current
#                                   version (v0.2.0). Pushing the tag runs
#                                   .github/workflows/release.yml, which builds
#                                   the Windows, macOS and Linux apps and
#                                   publishes the GitHub Release the website
#                                   links to.
#
# Versions follow semver: bump the minor version for new features, the patch
# version for fixes.
set -euo pipefail

cd "$(dirname "$0")/.."

current_version() {
  sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1
}

case "${1:-}" in
  bump)
    new=${2:-}
    if ! [[ $new =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
      echo "usage: $0 bump <major.minor.patch>" >&2
      exit 1
    fi
    old=$(current_version)
    # Only the first match: the [workspace.package] version.
    perl -0pi -e "s/^version = \"\Q$old\E\"/version = \"$new\"/m" Cargo.toml
    cargo update --workspace --quiet
    echo "Version $old -> $new. Commit Cargo.toml and Cargo.lock, merge, then run: $0 tag"
    ;;
  tag)
    version=$(current_version)
    tag="v$version"
    if [ "$(git branch --show-current)" != "main" ]; then
      echo "Tag releases from main." >&2
      exit 1
    fi
    if ! git diff --quiet || ! git diff --cached --quiet; then
      echo "Commit or stash your changes first." >&2
      exit 1
    fi
    git fetch --quiet origin main
    if [ "$(git rev-parse HEAD)" != "$(git rev-parse origin/main)" ]; then
      echo "Local main differs from origin/main; pull or push first." >&2
      exit 1
    fi
    if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
      echo "$tag already exists. Bump the version first: $0 bump <next version>" >&2
      exit 1
    fi
    git tag -a "$tag" -m "Rise of Empires $tag"
    echo "Tagged $tag. Publish it with: git push origin $tag"
    ;;
  *)
    sed -n '2,14p' "$0" >&2
    exit 1
    ;;
esac
