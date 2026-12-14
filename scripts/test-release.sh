#!/usr/bin/env bash
# Tests for `scripts/release.sh plan` and `publish`: what the release workflow
# decides to do for each way it can be started, and what it does to GitHub's
# releases. Run by CI; needs only git.
#
#   scripts/test-release.sh
#
# Each case runs the real script in a throwaway repository with a throwaway
# remote, with the variables GitHub Actions would set, and a stand-in for the
# GitHub CLI that keeps its releases in a folder.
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

# A stand-in for the GitHub CLI. A release is a folder under $FAKE_GH/releases
# named for its tag, and the files attached to it are the files in it. Every
# call is noted in $FAKE_GH/calls. While $FAKE_GH/down exists, GitHub can't
# be reached.
mkdir -p "$tmp/bin" "$tmp/gh/releases"
cat > "$tmp/bin/gh" << 'GH'
#!/usr/bin/env bash
set -euo pipefail
echo "gh $*" >> "$FAKE_GH/calls"
if [ -e "$FAKE_GH/down" ]; then
  echo "gh: Bad credentials (HTTP 401)" >&2
  exit 1
fi
case "$1 $2" in
  "api repos/"*)
    tag=${2##*/releases/tags/}
    if [ -d "$FAKE_GH/releases/$tag" ]; then
      ls "$FAKE_GH/releases/$tag"
    else
      echo '{"message":"Not Found","status":"404"}'
      echo "gh: Not Found (HTTP 404)" >&2
      exit 1
    fi
    ;;
  "release create")
    tag=$3
    shift 3
    mkdir "$FAKE_GH/releases/$tag"
    # The files come before the options.
    for arg in "$@"; do
      case "$arg" in --*) break ;; esac
      touch "$FAKE_GH/releases/$tag/$(basename "$arg")"
    done
    ;;
  "release upload")
    [ -d "$FAKE_GH/releases/$3" ] || { echo "release not found" >&2; exit 1; }
    touch "$FAKE_GH/releases/$3/$(basename "$4")"
    ;;
  *)
    echo "the stand-in gh was not expecting: $*" >&2
    exit 2
    ;;
esac
GH
chmod +x "$tmp/bin/gh"

# The packages a release holds, as empty files.
packages=(RiseOfEmpires-windows-x64.zip RiseOfEmpires-macos-universal.zip
  RiseOfEmpires-linux-x64.tar.gz RiseOfEmpires-linux-arm64.tar.gz)
mkdir "$tmp/dist"
dist=()
for package in "${packages[@]}"; do
  touch "$tmp/dist/$package"
  dist+=("$tmp/dist/$package")
done

# Start again with no releases, or with one for tag $1 holding the files
# named after it.
no_releases() {
  rm -rf "$tmp/gh"
  mkdir -p "$tmp/gh/releases"
}
a_release() {
  local tag=$1 file
  shift
  no_releases
  mkdir "$tmp/gh/releases/$tag"
  for file in "$@"; do
    touch "$tmp/gh/releases/$tag/$file"
  done
}

# What is attached to the release for tag $1, and how often gh was asked to
# do $1 (say "release upload").
attached_to() {
  ls "$tmp/gh/releases/$1" | sort | tr '\n' ' '
}
calls() {
  if [ -e "$tmp/gh/calls" ]; then
    grep -c -- "^gh $1" "$tmp/gh/calls" || true
  else
    echo 0
  fi
}

failures=0
out=""
status=0

# Run the script with the variables before `--` set, and none of the
# caller's, and what follows `--` as its arguments.
script_with() {
  local -a vars=()
  while [ "$1" != -- ]; do
    vars+=("$1")
    shift
  done
  shift
  status=0
  out=$(env -u GITHUB_OUTPUT -u GITHUB_EVENT_NAME -u GITHUB_REF_TYPE -u GITHUB_REF_NAME \
    -u RELEASE_BEFORE -u RELEASE_PUBLISH -u RELEASE_REMOTE -u GH_TOKEN \
    PATH="$tmp/bin:$PATH" FAKE_GH="$tmp/gh" GITHUB_REPOSITORY=someone/game GITHUB_SHA=0123abc \
    ${vars[@]+"${vars[@]}"} bash scripts/release.sh "$@" 2>&1) || status=$?
}

# Run the plan with the given variables set.
plan() {
  script_with "$@" -- plan
}

# Publish the packages as the release for tag $1.
publish() {
  script_with -- publish "$@"
}

# A check of what a command left behind: $1 names it, the rest must hold.
check() {
  local name=$1
  shift
  if "$@"; then
    echo "ok: $name"
  else
    echo "FAILED: $name"
    echo "$out" | sed 's/^/    /'
    failures=$((failures + 1))
  fi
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
perl -pi -e 's/^version = "0.1.0"/version = "0.2.0"/' Cargo.toml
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
perl -pi -e 's/^version = "0.2.0"/version = "0.9.0"/' Cargo.toml
git_as_tester commit --quiet -am "Version 0.9.0"
nine=$(git rev-parse HEAD)
perl -pi -e 's/^version = "0.9.0"/version = "0.10.0"/' Cargo.toml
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

# --- Pushed tags, and releases made on GitHub's Releases page ------------------

a_tag=(GITHUB_EVENT_NAME=push GITHUB_REF_TYPE=tag)
a_page=(GITHUB_EVENT_NAME=release GITHUB_REF_TYPE=tag)

no_releases
plan "${a_tag[@]}" GITHUB_REF_NAME=v0.2.0
expect "a pushed tag is released" "tag=v0.2.0" "build=true" "publish=true"

plan "${a_tag[@]}" GITHUB_REF_NAME=v9.9.9
expect_refusal "a pushed tag must match the version" "does not match"

# GitHub's page makes the release with nothing but the source attached, and
# its tag with it: two runs, either of which may come first.
a_release v0.2.0
plan "${a_page[@]}" GITHUB_REF_NAME=v0.2.0
expect "a release made on GitHub gets its packages" "tag=v0.2.0" "build=true" "publish=true"
plan "${a_tag[@]}" GITHUB_REF_NAME=v0.2.0
expect "so does the tag made with it, if its run is first" "build=true" "publish=true"

a_release v0.2.0 "${packages[@]}"
plan "${a_page[@]}" GITHUB_REF_NAME=v0.2.0
expect "a release with every package is left alone" "build=false" "publish=false"
plan "${a_tag[@]}" GITHUB_REF_NAME=v0.2.0
expect "and so is its tag" "build=false" "publish=false"

a_release v0.2.0 "${packages[0]}" "${packages[1]}"
plan "${a_tag[@]}" GITHUB_REF_NAME=v0.2.0
expect "a release missing packages is built again" "build=true" "publish=true"

# A release under any other name would stay without the game, silently: the
# workflow's own tags start with a v.
a_release 0.2.0
plan "${a_page[@]}" GITHUB_REF_NAME=0.2.0
expect_refusal "a release tagged without the v is refused, saying how to mend it" "with a v in front: v0.2.0"

a_release v0.3.0
plan "${a_page[@]}" GITHUB_REF_NAME=v0.3.0
expect_refusal "a release for a version Cargo.toml doesn't have is refused" "with a v in front: v0.2.0"

# Not knowing what a release holds must stop the run, not pass for "nothing".
no_releases
touch "$tmp/gh/down"
plan "${a_tag[@]}" GITHUB_REF_NAME=v0.2.0
expect_refusal "a tag is not released if GitHub can't be asked" "Could not ask GitHub"

# Started by hand on a tag: a trial like any other manual run.
no_releases
plan GITHUB_EVENT_NAME=workflow_dispatch GITHUB_REF_TYPE=tag GITHUB_REF_NAME=v0.2.0
expect "a manual run on a tag only builds" "build=true" "publish=false"

# --- Publishing ----------------------------------------------------------------

all="$(printf '%s\n' "${packages[@]}" | sort | tr '\n' ' ')"
has_all() { [ "$(attached_to "$1")" = "$all" ]; }
made() { [ "$(calls "release create")" = "$1" ]; }
attached() { [ "$(calls "release upload")" = "$1" ]; }

no_releases
publish v0.2.0 "${dist[@]}"
check "publishing makes the release, with every package" [ "$status" = 0 ]
check "  ... all four attached" has_all v0.2.0
check "  ... made once, on the commit that was built" grep -q -- "^gh release create v0.2.0 .* --target 0123abc " "$tmp/gh/calls"

a_release v0.2.0
publish v0.2.0 "${dist[@]}"
check "a release that is there already is given its packages" has_all v0.2.0
check "  ... attached one by one, without making it again" eval 'attached 4 && made 0'

a_release v0.2.0 "${packages[0]}" "${packages[1]}"
publish v0.2.0 "${dist[@]}"
check "a release with some packages is given the rest" has_all v0.2.0
check "  ... and only the rest" eval 'attached 2 && made 0'
check "  ... saying which it had" grep -q "${packages[0]} is attached to v0.2.0 already" <<< "$out"

a_release v0.2.0 "${packages[@]}"
publish v0.2.0 "${dist[@]}"
check "a release with every package is left as it is" eval '[ "$status" = 0 ] && attached 0 && made 0'

no_releases
touch "$tmp/gh/down"
publish v0.2.0 "${dist[@]}"
check "nothing is published if GitHub can't be asked" eval '[ "$status" != 0 ] && made 0 && attached 0'

no_releases
publish v0.2.0
check "publishing nothing is refused" eval '[ "$status" != 0 ] && made 0'

if [ "$failures" -ne 0 ]; then
  echo "$failures failed"
  exit 1
fi
echo "All release cases passed."
