#!/usr/bin/env bash
# Tests for `scripts/release.sh plan`: what the release workflow decides to do
# for each way it can be started. Run by CI; needs only git.
#
#   scripts/test-release.sh
#
# Each case runs the real script in a throwaway repository with a throwaway
# remote, with the variables GitHub Actions would set.
set -euo pipefail

script=$(cd "$(dirname "$0")" && pwd)/release.sh
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# git, whatever the machine's own settings are.
git_as_tester() {
  git -c user.name=Tester -c user.email=tester@example.invalid -c commit.gpgsign=false \
    -c tag.gpgsign=false -c push.negotiate=false "$@"
}

# A repository at version 0.1.0 with a remote, like the game's.
cd "$tmp"
git init --quiet --bare -b main origin.git
git init --quiet -b main work
cd work
mkdir scripts
cp "$script" scripts/release.sh
printf '[workspace.package]\nversion = "0.1.0"\nedition = "2021"\n' > Cargo.toml
git add .
git_as_tester commit --quiet -m "Version 0.1.0"
git remote add origin "$tmp/origin.git"
git_as_tester push --quiet origin main
first=$(git rev-parse HEAD)

failures=0
out=""
status=0

# Run the plan with the given variables set, and none of the caller's.
plan() {
  status=0
  out=$(env -u GITHUB_OUTPUT -u GITHUB_EVENT_NAME -u GITHUB_REF_TYPE -u GITHUB_REF_NAME \
    -u RELEASE_BEFORE -u RELEASE_PUBLISH -u RELEASE_REMOTE "$@" bash scripts/release.sh plan 2>&1) || status=$?
}

# The last plan succeeded and printed each of these lines.
expect() {
  local name=$1 line
  shift
  if [ "$status" -ne 0 ]; then
    echo "FAILED: $name: exited with $status"
    echo "$out" | sed 's/^/    /'
    failures=$((failures + 1))
    return
  fi
  for line in "$@"; do
    if ! grep -qxF -- "$line" <<< "$out"; then
      echo "FAILED: $name: no line \"$line\""
      echo "$out" | sed 's/^/    /'
      failures=$((failures + 1))
      return
    fi
  done
  echo "ok: $name"
}

# The last plan refused, saying why.
expect_refusal() {
  local name=$1 why=$2
  if [ "$status" -eq 0 ] || ! grep -qF -- "$why" <<< "$out"; then
    echo "FAILED: $name: expected a refusal mentioning \"$why\", got status $status"
    echo "$out" | sed 's/^/    /'
    failures=$((failures + 1))
    return
  fi
  echo "ok: $name"
}

manual=(GITHUB_EVENT_NAME=workflow_dispatch GITHUB_REF_TYPE=branch)
pushed=(GITHUB_EVENT_NAME=push GITHUB_REF_TYPE=branch GITHUB_REF_NAME=main)

# --- Manual runs -------------------------------------------------------------

plan "${manual[@]}" GITHUB_REF_NAME=main
expect "a manual run only builds" "version=0.1.0" "tag=v0.1.0" "build=true" "publish=false"

plan "${manual[@]}" GITHUB_REF_NAME=some-branch RELEASE_PUBLISH=false
expect "a manual run on a branch only builds" "build=true" "publish=false"

plan "${manual[@]}" GITHUB_REF_NAME=main RELEASE_PUBLISH=true
expect "a manual run can publish from main" "tag=v0.1.0" "build=true" "publish=true"

plan "${manual[@]}" GITHUB_REF_NAME=some-branch RELEASE_PUBLISH=true
expect_refusal "a manual run can't publish from a branch" "published from main"

# --- Pushes to main ----------------------------------------------------------

# Cargo.toml changes, the version doesn't (a new dependency, say).
printf 'resolver = "2"\n' >> Cargo.toml
git_as_tester commit --quiet -am "Something else in Cargo.toml"
git_as_tester push --quiet origin main
second=$(git rev-parse HEAD)
plan "${pushed[@]}" RELEASE_BEFORE="$first"
expect "a push that leaves the version alone releases nothing" "version=0.1.0" "build=false" "publish=false"

# A bump.
sed -i 's/^version = "0.1.0"/version = "0.2.0"/' Cargo.toml
git_as_tester commit --quiet -am "Version 0.2.0"
git_as_tester push --quiet origin main
plan "${pushed[@]}" RELEASE_BEFORE="$second"
expect "a bump is released" "version=0.2.0" "tag=v0.2.0" "build=true" "publish=true"

# The same from several commits back: one push can carry more than one.
plan "${pushed[@]}" RELEASE_BEFORE="$first"
expect "a bump among other commits is released" "tag=v0.2.0" "build=true" "publish=true"

# As Actions checks it out: only the newest commit, so the one before the
# push has to be fetched.
git clone --quiet --depth=1 --branch main "file://$tmp/origin.git" "$tmp/shallow"
(
  cd "$tmp/shallow"
  if git cat-file -e "$second^{commit}" 2>/dev/null; then
    echo "FAILED: the shallow clone already has the earlier commit, so this case tests nothing"
    exit 1
  fi
) || failures=$((failures + 1))
cd "$tmp/shallow"
plan "${pushed[@]}" RELEASE_BEFORE="$second"
expect "a bump is found from a shallow checkout" "tag=v0.2.0" "build=true" "publish=true"
cd "$tmp/work"

# The output file Actions reads.
plan "${pushed[@]}" RELEASE_BEFORE="$second" GITHUB_OUTPUT="$tmp/output"
expect "a bump is released (with an output file)" "publish=true"
if [ "$(cat "$tmp/output")" = "$(printf 'version=0.2.0\ntag=v0.2.0\nbuild=true\npublish=true')" ]; then
  echo "ok: the plan is written to \$GITHUB_OUTPUT"
else
  echo "FAILED: \$GITHUB_OUTPUT holds:"
  sed 's/^/    /' "$tmp/output"
  failures=$((failures + 1))
fi

# Nothing to compare with.
plan "${pushed[@]}" RELEASE_BEFORE=0000000000000000000000000000000000000000
expect "a push with no commit before it releases nothing" "build=false" "publish=false"

plan "${pushed[@]}" RELEASE_BEFORE=1234567890123456789012345678901234567890
expect "a push whose earlier commit is gone releases nothing" "build=false" "publish=false"

plan "${pushed[@]}"
expect "a push that names no earlier commit releases nothing" "build=false" "publish=false"

# Not knowing whether the tag exists must stop the release, not allow it.
plan "${pushed[@]}" RELEASE_BEFORE="$second" RELEASE_REMOTE="$tmp/no-such-remote"
expect_refusal "a bump is not released if the remote can't be asked" "Could not ask"

# A bump taken back: 0.1.0 has no tag either, but going back to it is no
# reason to release it.
git_as_tester revert --no-edit HEAD > /dev/null
plan "${pushed[@]}" RELEASE_BEFORE="$(git rev-parse HEAD~1)"
expect "a version that goes back is not released" "version=0.1.0" "build=false" "publish=false"
git_as_tester reset --quiet --hard HEAD~1

# Numbers, not text: 0.10.0 comes after 0.9.0.
sed -i 's/^version = "0.2.0"/version = "0.9.0"/' Cargo.toml
git_as_tester commit --quiet -am "Version 0.9.0"
nine=$(git rev-parse HEAD)
sed -i 's/^version = "0.9.0"/version = "0.10.0"/' Cargo.toml
git_as_tester commit --quiet -am "Version 0.10.0"
plan "${pushed[@]}" RELEASE_BEFORE="$nine"
expect "0.10.0 is later than 0.9.0" "version=0.10.0" "build=true" "publish=true"
git_as_tester reset --quiet --hard HEAD~2

# --- Once the version has its tag --------------------------------------------

git_as_tester tag -a v0.2.0 -m "Rise of Empires v0.2.0"
git_as_tester push --quiet origin v0.2.0

plan "${pushed[@]}" RELEASE_BEFORE="$second"
expect "a bump whose tag exists is not released again" "version=0.2.0" "build=false" "publish=false"

plan "${manual[@]}" GITHUB_REF_NAME=main RELEASE_PUBLISH=true
expect_refusal "a manual run can't publish a version that has its tag" "exists already"

plan "${manual[@]}" GITHUB_REF_NAME=main
expect "a manual run still builds a version that has its tag" "build=true" "publish=false"

# --- Pushed tags -------------------------------------------------------------

plan GITHUB_EVENT_NAME=push GITHUB_REF_TYPE=tag GITHUB_REF_NAME=v0.2.0
expect "a pushed tag is released" "tag=v0.2.0" "build=true" "publish=true"

plan GITHUB_EVENT_NAME=push GITHUB_REF_TYPE=tag GITHUB_REF_NAME=v9.9.9
expect_refusal "a pushed tag must match the version" "does not match"

# Started by hand on a tag: a trial like any other manual run.
plan GITHUB_EVENT_NAME=workflow_dispatch GITHUB_REF_TYPE=tag GITHUB_REF_NAME=v0.2.0
expect "a manual run on a tag only builds" "build=true" "publish=false"

if [ "$failures" -ne 0 ]; then
  echo "$failures failed"
  exit 1
fi
echo "All release plan cases passed."
