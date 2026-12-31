#!/usr/bin/env bash
# Tests for `scripts/release.sh plan` and `publish`: what the release workflow
# decides to do for each way it can be started, and what it does to GitHub's
# releases. Run by CI; needs git, Python 3.9+ and OpenSSL 3+.
#
#   scripts/test-release.sh
#
# Each case runs the real script in a throwaway repository with a throwaway
# remote, with the variables GitHub Actions would set, and a stand-in for the
# GitHub CLI that keeps its releases in a folder.
set -euo pipefail

scripts=$(cd "$(dirname "$0")" && pwd)
unset ROE_UPDATE_SIGNING_KEY ROE_UPDATE_PUBLIC_KEY
if [ -z "${OPENSSL:-}" ] && [ -x /opt/homebrew/bin/openssl ]; then
  OPENSSL=/opt/homebrew/bin/openssl
fi
export OPENSSL=${OPENSSL:-openssl}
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
mkdir -p scripts protocol/src
cp "$scripts"/{release.sh,publish-release.py,update_feed.py} scripts/
echo 'pub const PROTOCOL_VERSION: u16 = 59;' > protocol/src/lib.rs
printf '[workspace.package]\nversion = "0.1.0"\nedition = "2021"\n' > Cargo.toml
git add .
git_as_tester commit --quiet -m "Version 0.1.0"
git remote add origin "$tmp/origin.git"
git_as_tester push --quiet origin main
first=$(git rev-parse HEAD)

# An offline stand-in for GitHub, including real sha256 digests and draft state.
mkdir -p "$tmp/bin" "$tmp/gh"
cat > "$tmp/bin/gh" << 'GH'
#!/usr/bin/env python3
import hashlib
import json
import os
from pathlib import Path
import shutil
import sys

args = sys.argv[1:]
root = Path(os.environ["FAKE_GH"])
release = root / "release"
draft = root / "draft"
endpoint = "repos/someone/game/releases"
assert "ROE_UPDATE_SIGNING_KEY" not in os.environ
with (root / "calls").open("a") as log:
    print(*args, file=log)
if (root / "down").exists():
    sys.exit("gh: Bad credentials (HTTP 401)")


def metadata():
    files = []
    for i, path in enumerate(sorted(release.iterdir())):
        sha = hashlib.sha256(path.read_bytes()).hexdigest()
        files.append(dict(id=i, name=path.name, size=path.stat().st_size,
                          digest="sha256:" + sha, state="uploaded"))
    return dict(id=1, tag_name="v0.2.0", target_commitish="0123abc", draft=draft.exists(),
                prerelease=False, assets=files)


if args[:2] == ["api", endpoint + "?per_page=100"]:
    assert "--paginate" in args and "--slurp" in args
    print(json.dumps([[], [metadata()] if release.exists() else []]))
elif args[:2] == ["api", endpoint]:
    assert all(option in args for option in ("POST", "target_commitish=0123abc",
                                              "tag_name=v0.2.0", "draft=true"))
    release.mkdir()
    draft.touch()
    print(json.dumps(metadata()))
elif args[:3] == ["release", "upload", "v0.2.0"]:
    assert draft.exists()
    for path in args[args.index("--clobber") + 1:]:
        shutil.copyfile(path, release / Path(path).name)
        if (root / "interrupted").exists():
            sys.exit("Upload interrupted")
        if (root / "corrupt").exists():
            (release / Path(path).name).write_bytes(b"bad upload")
elif args[:2] == ["api", endpoint + "/1"]:
    if "PATCH" in args:
        assert "draft=false" in args and len(metadata()["assets"]) == 19
        draft.unlink()
    print(json.dumps(metadata()))
elif args[0] == "api" and args[1].startswith(endpoint + "/assets/"):
    item = int(args[1].split("/")[-1])
    sys.stdout.buffer.write(sorted(release.iterdir())[item].read_bytes())
else:
    sys.exit(f"Unexpected GitHub command {args}")
GH
chmod +x "$tmp/bin/gh"

no_releases() {
  rm -rf "$tmp/gh"
  mkdir "$tmp/gh"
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

# Never stage new files onto a public release, even a source-only one.
mkdir "$tmp/gh/release"
plan "${a_page[@]}" GITHUB_REF_NAME=v0.2.0
expect_refusal "source-only release needs a version bump" "Bump the version"

# A release under any other name would stay without the game, silently: the
# workflow's own tags start with a v.
plan "${a_page[@]}" GITHUB_REF_NAME=0.2.0
expect_refusal "a release tagged without the v is refused, saying how to mend it" "with a v in front: v0.2.0"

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

# --- Publishing --------------------------------------------------------------

# One delta channel, three full-only channels. All packages are tiny but have
# the actual vpk layout and GitHub asset names.
dist="$tmp/dist"
mkdir "$dist"
for name in windows-x64.zip macos-universal.zip linux-{x64,arm64}.{tar.gz,AppImage}; do
  printf '%s' "$name" > "$dist/RiseOfEmpires-$name"
done
python3 - "$dist" <<'PY'
import hashlib
import json
from pathlib import Path
import sys
from zipfile import ZipFile

directory = Path(sys.argv[1])
for channel in ("win-x64", "osx-universal", "linux-x64", "linux-arm64"):
    feed = {"Assets": []}
    if channel == "win-x64":
        feed["DeltaFrom"] = "0.1.0"
    for kind in (["Full", "Delta"] if "DeltaFrom" in feed else ["Full"]):
        path = directory / f"RiseOfEmpires-0.2.0-{channel}-{kind.lower()}.nupkg"
        with ZipFile(path, "w") as package:
            package.writestr("lib/app/", b"")
            package.writestr("lib/app/game", kind)
            package.writestr("RiseOfEmpires.nuspec", f"""<package xmlns="urn:test">
<metadata><id>RiseOfEmpires</id><version>0.2.0</version><channel>{channel}</channel>
</metadata></package>""")
        feed["Assets"].append(dict(PackageId="RiseOfEmpires", Version="0.2.0", Type=kind,
                                   FileName=path.name, Size=path.stat().st_size,
                                   SHA256=hashlib.sha256(path.read_bytes()).hexdigest().upper()))
    (directory / f"releases.{channel}.json").write_text(json.dumps(feed))
PY
export ROE_UPDATE_SIGNING_KEY ROE_UPDATE_PUBLIC_KEY
ROE_UPDATE_SIGNING_KEY=$("$OPENSSL" genpkey -algorithm ED25519)
ROE_UPDATE_PUBLIC_KEY=$(printf '%s\n' "$ROE_UPDATE_SIGNING_KEY" |
  "$OPENSSL" pkey -pubout -outform DER | python3 -c 'import sys; print(sys.stdin.buffer.read()[-32:].hex())')

# The Rust client tests use the same detached signature and fake package bytes.
mkdir "$tmp/fixture"
cp "$scripts"/fixtures/velopack/* "$tmp/fixture/"
printf full > "$tmp/fixture/RiseOfEmpires-1.1.0-win-x64-full.nupkg"
printf delta > "$tmp/fixture/RiseOfEmpires-1.1.0-win-x64-delta.nupkg"
ROE_UPDATE_PUBLIC_KEY="$(cat "$tmp/fixture/public-key.hex")" \
  python3 scripts/update_feed.py verify "$tmp/fixture" win-x64 1.1.0

no_releases
publish v0.2.0
expect_refusal "publishing nothing is refused" "usage:"
publish v0.2.1 "$dist"
expect_refusal "wrong release tag is refused" "usage:"
script_with ROE_UPDATE_SIGNING_KEY= -- publish v0.2.0 "$dist"
expect_refusal "signing key is required" "ROE_UPDATE_SIGNING_KEY"
script_with ROE_UPDATE_PUBLIC_KEY= -- publish v0.2.0 "$dist"
expect_refusal "pinned key is required" "ROE_UPDATE_PUBLIC_KEY"
script_with ROE_UPDATE_PUBLIC_KEY="$(cat "$scripts/fixtures/velopack/public-key.hex")" -- publish v0.2.0 "$dist"
expect_refusal "mismatched signing key is refused" "Ed25519 -verify failed"

for name in RiseOfEmpires-linux-arm64.AppImage releases.osx-universal.json RiseOfEmpires-0.2.0-win-x64-delta.nupkg; do
  mv "$dist/$name" "$tmp/held"
  publish v0.2.0 "$dist"
  expect_refusal "missing $name" "$name"
  mv "$tmp/held" "$dist/$name"
done
full=RiseOfEmpires-0.2.0-win-x64-full.nupkg
cp "$dist/$full" "$tmp/original"
printf x >> "$dist/$full"
publish v0.2.0 "$dist"
expect_refusal "package contents must match the signed data" "SHA256 mismatch"
mv "$tmp/original" "$dist/$full"

index=releases.win-x64.json
cp "$dist/$index" "$tmp/original"
for change in 's/win-x64/..\/other/g' 's/0\.2\.0/0.2.1/g' 's/0\.1\.0/0.3.0/g' 's/Full/Delta/' 's/PackageId/X/'; do
  sed "$change" "$tmp/original" > "$dist/$index"
  publish v0.2.0 "$dist"
  check "bad index rejected ($change)" [ "$status" != 0 ]
done
mv "$tmp/original" "$dist/$index"
check "all input validation precedes GitHub calls" test ! -e "$tmp/gh/calls"

touch "$tmp/gh/down"
publish v0.2.0 "$dist"
expect_refusal "network errors stop publication" "Could not ask GitHub"
no_releases
touch "$tmp/gh/interrupted"
publish v0.2.0 "$dist"
expect_refusal "interrupted upload fails" "Upload interrupted"
check "partial release is a draft" test -f "$tmp/gh/draft"
rm "$tmp/gh/interrupted"
script_with GITHUB_SHA=other -- publish v0.2.0 "$dist"
expect_refusal "draft belongs to its original commit" "Expected draft"
touch "$tmp/gh/corrupt"
publish v0.2.0 "$dist"
expect_refusal "bad GitHub upload digest prevents publication" "GitHub digest"
check "corrupt release remains a draft" test -f "$tmp/gh/draft"
rm "$tmp/gh/corrupt"
plan "${a_tag[@]}" GITHUB_REF_NAME=v0.2.0
expect "tag retry resumes the draft" "build=true" "publish=true"
publish v0.2.0 "$dist"
expect "repaired release publishes together" "Published v0.2.0."
check "published once" test ! -e "$tmp/gh/draft"

release="$tmp/gh/release"
python3 scripts/update_feed.py verify "$release" win-x64 0.2.0
python3 - "$release" <<'PY'
from hashlib import sha256
import json
from pathlib import Path
import sys
from zipfile import ZipFile

directory = Path(sys.argv[1])
index = json.loads((directory / "releases.win-x64.json").read_bytes())
assert index["Protocol"] == 59 and index["DeltaFrom"] == "0.1.0"
with ZipFile(directory / "RiseOfEmpires-0.2.0-win-x64-full.nupkg") as package:
    records = b"".join(n.encode() + b"\0" + sha256(package.read(n)).digest()
                       for n in ("RiseOfEmpires.nuspec", "lib/app/game"))
assert index["ContentSHA256"] == sha256(records).hexdigest()
PY
plan "${a_page[@]}" GITHUB_REF_NAME=v0.2.0
expect "a complete signed release is left alone" "build=false" "publish=false"
plan "${a_tag[@]}" GITHUB_REF_NAME=v0.2.0
expect "and so is its tag" "build=false" "publish=false"
publish v0.2.0 "$dist"
expect "publication retry verifies existing signed release" "complete"

cp "$release/$index" "$tmp/original"
printf '\n' >> "$release/$index"
plan "${a_tag[@]}" GITHUB_REF_NAME=v0.2.0
expect_refusal "a changed feed fails signature verification" "Ed25519 -verify failed"
mv "$tmp/original" "$release/$index"
archive=RiseOfEmpires-linux-arm64.AppImage
cp "$release/$archive" "$tmp/original"
printf x >> "$release/$archive"
plan "${a_tag[@]}" GITHUB_REF_NAME=v0.2.0
expect_refusal "a replaced public download is detected" "Download digests"
mv "$tmp/original" "$release/$archive"
printf x >> "$release/$full"
publish v0.2.0 "$dist"
expect_refusal "a replaced public package is detected" "GitHub digest"
rm "$release/$full"
plan "${a_tag[@]}" GITHUB_REF_NAME=v0.2.0
expect_refusal "missing public package is detected" "Incomplete"
check "no public assets replaced" test "$(grep -c 'release upload' "$tmp/gh/calls")" = 3

if [ "$failures" -ne 0 ]; then
  echo "$failures failed"
  exit 1
fi
echo "All release cases passed."
