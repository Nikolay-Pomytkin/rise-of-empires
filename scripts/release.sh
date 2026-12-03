#!/usr/bin/env bash
# Versioning and releases.
#
#   scripts/release.sh bump 0.2.0   Set the workspace version (and Cargo.lock).
#                                   Commit it on a branch and merge it as usual.
#                                   When the new version reaches main,
#                                   .github/workflows/release.yml builds the
#                                   Windows, macOS and Linux apps, tags the
#                                   commit (v0.2.0) and publishes the GitHub
#                                   Release the website links to.
#   scripts/release.sh tag          Release by hand instead: on an up-to-date
#                                   main, tag the current version. Pushing the
#                                   tag runs the same workflow. For a version
#                                   that reached main without a bump (the
#                                   first one), or after a failed release.
#   scripts/release.sh plan         What the workflow should do for the push,
#                                   release or manual run it was started by
#                                   (see `plan` below). The workflow calls
#                                   this.
#   scripts/release.sh publish v0.2.0 <packages>
#                                   Make the GitHub Release with these
#                                   packages, or attach them to it if it is
#                                   there already (see `publish` below). The
#                                   workflow calls this too.
#
# Versions follow semver: bump the minor version for new features, the patch
# version for fixes.
set -euo pipefail

cd "$(dirname "$0")/.."

# The workspace version in a Cargo.toml read from standard input: its first
# `version = "..."` line, which is [workspace.package]'s.
version_in() {
  sed -n 's/^version = "\(.*\)"/\1/p' | head -n 1
}

current_version() {
  version_in < Cargo.toml
}

# Whether version $1 is later than $2. Versions that aren't plain
# major.minor.patch are later whenever they differ.
later() {
  local plain='^[0-9]+\.[0-9]+\.[0-9]+$'
  if ! [[ $1 =~ $plain && $2 =~ $plain ]]; then
    [ "$1" != "$2" ]
    return
  fi
  local -a a b
  IFS=. read -r -a a <<< "$1"
  IFS=. read -r -a b <<< "$2"
  local i
  for i in 0 1 2; do
    if ((10#${a[i]} > 10#${b[i]})); then return 0; fi
    if ((10#${a[i]} < 10#${b[i]})); then return 1; fi
  done
  return 1
}

# The files a release holds: what the workflow builds, under the names the
# website's download buttons look for.
PACKAGES=(
  RiseOfEmpires-windows-x64.zip
  RiseOfEmpires-macos-universal.zip
  RiseOfEmpires-linux-x64.tar.gz
  RiseOfEmpires-linux-arm64.tar.gz
)

# Look up the GitHub release for tag $1: true if there is one, leaving the
# names of the files attached to it in $attached, one to a line; false if
# there is none. Asks with `gh`, so it needs GH_TOKEN and GITHUB_REPOSITORY as
# Actions gives them. Failing to find out is an error, not a "no".
attached=""
released() {
  local answer
  attached=""
  if answer=$(gh api "repos/$GITHUB_REPOSITORY/releases/tags/$1" --jq '.assets[].name' 2>&1); then
    attached=$answer
    return 0
  fi
  if grep -q "HTTP 404" <<< "$answer"; then
    return 1
  fi
  echo "::error::Could not ask GitHub about release $1: $answer"
  exit 1
}

# Whether the release for tag $1 is there with every package attached.
complete() {
  released "$1" || return 1
  local name
  for name in "${PACKAGES[@]}"; do
    grep -qxF -- "$name" <<< "$attached" || return 1
  done
}

# Decide what a run of the release workflow does, from what started it:
#
#   a push to main    build and publish if the push raised the version and
#                     that version has no tag yet; otherwise nothing
#   a pushed tag, or  build and publish, unless the tag's release has every
#   a release made    package already. The tag must be the version's (v0.2.0
#   on GitHub's       for 0.2.0). GitHub's Releases page attaches only a copy
#   Releases page     of the source: the game is attached here. A release
#                     made there starts two runs, one for its tag and one
#                     for itself; they take turns (the workflow sees to
#                     that), and the second finds the work done
#   a manual run      build only, to try the packages; with "publish" ticked,
#                     publish too, from main and only a version that has no
#                     tag yet
#
# Reads GITHUB_EVENT_NAME, GITHUB_REF_TYPE and GITHUB_REF_NAME, as Actions sets
# them, RELEASE_BEFORE (the commit main was at before a push) and
# RELEASE_PUBLISH (the manual run's "publish": true or false). Prints
# version, tag, build and publish as `name=value` lines, and appends them to
# $GITHUB_OUTPUT when that is set. The remote is `origin` unless
# RELEASE_REMOTE names another.
plan() {
  local event=${GITHUB_EVENT_NAME:-} ref_type=${GITHUB_REF_TYPE:-} ref=${GITHUB_REF_NAME:-}
  local remote=${RELEASE_REMOTE:-origin}
  local version tag build=false publish=false
  version=$(current_version)
  tag="v$version"
  if [ -z "$version" ]; then
    echo "::error::No version found in Cargo.toml."
    exit 1
  fi

  # Whether the version's tag is on the remote. Failing to find out is an
  # error, not a "no": a "no" publishes.
  tagged() {
    local found
    if ! found=$(git ls-remote --tags "$remote" "refs/tags/$tag"); then
      echo "::error::Could not ask $remote whether $tag exists."
      exit 1
    fi
    [ -n "$found" ]
  }

  if [ "$event" = release ] || { [ "$event" = push ] && [ "$ref_type" = tag ]; }; then
    if [ "$ref" != "$tag" ]; then
      if [ "$event" = release ]; then
        echo "::error::This release is tagged $ref. A release's tag is the version in Cargo.toml with a v in front: $tag. GitHub's Releases page attaches only a copy of the source; the game is attached by this workflow, for a tag of that name. Delete this release and its tag, then run this workflow by hand on main with \"publish\" ticked, or make the release again tagged $tag."
      else
        echo "::error::Tag $ref does not match the Cargo.toml version ($version). Run scripts/release.sh bump first."
      fi
      exit 1
    fi
    if complete "$tag"; then
      echo "::notice::Release $tag has every package already: nothing to do."
    else
      build=true
      publish=true
      echo "Building the packages for $tag and publishing them."
    fi
  elif [ "$event" = push ]; then
    local before=${RELEASE_BEFORE:-} old=""
    # The version before the push. A new branch has no "before" (all zeros),
    # and a commit that was force-pushed away can't be fetched: neither
    # counts as a bump.
    if [[ $before =~ ^[0-9a-f]{40}$ && ! $before =~ ^0+$ ]]; then
      git cat-file -e "$before^{commit}" 2>/dev/null \
        || git fetch --quiet --depth=1 "$remote" "$before" 2>/dev/null \
        || true
      old=$(git show "$before:Cargo.toml" 2>/dev/null | version_in || true)
    fi
    if [ -z "$old" ]; then
      echo "::notice::Could not read the version before this push; not releasing."
    elif [ "$old" = "$version" ]; then
      echo "Cargo.toml changed but the version is still $version: nothing to release."
    elif ! later "$version" "$old"; then
      # A bump taken back, say: the earlier version is not released for it.
      echo "::notice::The version went back from $old to $version; not releasing."
    elif tagged; then
      echo "::notice::The version changed from $old to $version, but $tag exists already; not releasing."
    else
      build=true
      publish=true
      echo "The version changed from $old to $version: building and publishing $tag."
    fi
  elif [ "${RELEASE_PUBLISH:-false}" = true ]; then
    if [ "$ref_type" != branch ] || [ "$ref" != main ]; then
      echo "::error::Releases are published from main, not from $ref."
      exit 1
    fi
    if tagged; then
      echo "::error::$tag exists already. If its release failed, run that run again; for a new release, bump the version (scripts/release.sh bump)."
      exit 1
    fi
    build=true
    publish=true
    echo "Asked to publish: building and publishing $tag."
  else
    build=true
    echo "A trial run: building the packages for $version without publishing."
  fi

  local line
  for line in "version=$version" "tag=$tag" "build=$build" "publish=$publish"; do
    echo "$line"
    if [ -n "${GITHUB_OUTPUT:-}" ]; then
      echo "$line" >> "$GITHUB_OUTPUT"
    fi
  done
}

# Publish packages as the GitHub Release for tag $1; the rest are the files.
#
# With no release for the tag yet, make one. That also makes the tag, on the
# commit being built (GITHUB_SHA), unless the tag was pushed and is there.
# With a release there already (made on GitHub's Releases page, or by another
# run for the same version), attach the packages it lacks and leave the ones
# it has.
publish() {
  local tag=${1:-}
  if [ -z "$tag" ] || [ $# -lt 2 ]; then
    echo "usage: $0 publish <tag> <package>..." >&2
    exit 1
  fi
  shift
  if released "$tag"; then
    local file name
    for file in "$@"; do
      name=$(basename "$file")
      if grep -qxF -- "$name" <<< "$attached"; then
        echo "$name is attached to $tag already."
      else
        gh release upload "$tag" "$file" --repo "$GITHUB_REPOSITORY"
        echo "Attached $name to $tag."
      fi
    done
  else
    gh release create "$tag" "$@" \
      --repo "$GITHUB_REPOSITORY" \
      --target "$GITHUB_SHA" \
      --title "Rise of Empires $tag" \
      --generate-notes
    echo "Published $tag."
  fi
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
    echo "Version $old -> $new. Commit Cargo.toml and Cargo.lock and merge: reaching main releases v$new."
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
  plan)
    plan
    ;;
  publish)
    shift
    publish "$@"
    ;;
  *)
    # The comment at the top of this file.
    awk 'NR > 1 && /^#/ { print; next } NR > 1 { exit }' "$0" >&2
    exit 1
    ;;
esac
