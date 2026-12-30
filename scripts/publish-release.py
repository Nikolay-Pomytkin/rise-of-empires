#!/usr/bin/env python3
"""Stage one complete desktop release and publish it in one GitHub operation."""

import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

import update_feed as updates
from update_feed import require

DOWNLOADS = (
    "RiseOfEmpires-windows-x64.zip",
    "RiseOfEmpires-macos-universal.zip",
    "RiseOfEmpires-linux-x64.tar.gz",
    "RiseOfEmpires-linux-arm64.tar.gz",
    "RiseOfEmpires-linux-x64.AppImage",
    "RiseOfEmpires-linux-arm64.AppImage",
)
REPO = os.environ["GITHUB_REPOSITORY"]
RELEASES = f"repos/{REPO}/releases"
COMMIT = os.environ["GITHUB_SHA"]


def api(path, *options):
    response = subprocess.check_output(["gh", "api", path, *options])
    return json.loads(response)


def find_release(tag):
    # GET /releases/tags/... misses drafts. An interrupted upload must find
    # its own draft even before its tag exists.
    pages = api(f"{RELEASES}?per_page=100", "--paginate", "--slurp")
    matches = [r for page in pages for r in page if r["tag_name"] == tag]
    require(len(matches) <= 1, f"Multiple releases for {tag}")
    return matches[0] if matches else None


def assets(release):
    by_name = {a["name"]: a for a in release["assets"]}
    require(len(by_name) == len(release["assets"]), "Duplicate release asset")
    return by_name


def uploaded(asset):
    if asset and asset["state"] == "uploaded":
        algorithm, _, digest = (asset.get("digest") or "").partition(":")
        if (algorithm == "sha256" and updates.valid_hash(digest)
                and 0 < asset["size"] <= updates.MAX_ASSET):
            return asset["size"], digest.lower()
    return None


def require_uploads(release, expected):
    remote = assets(release)
    require(remote.keys() == expected.keys(), "Incomplete or unexpected release assets")
    for name, fingerprint in expected.items():
        require(uploaded(remote[name]) == fingerprint, f"GitHub digest or size mismatch for {name}")


def check_published(release, version, stage):
    # On a later run, trust the signed indexes for package sizes and hashes.
    # Only the small indexes and signatures need downloading again.
    remote = assets(release)
    expected = {}
    for name in DOWNLOADS:
        expected[name] = uploaded(remote.get(name))
        require(expected[name], f"Published release missing a valid {name}. Bump the version.")
    for channel in updates.CHANNELS:
        index = updates.feed_name(channel)
        for name in (index, index + ".sig"):
            asset = remote.get(name)
            require(uploaded(asset) and asset["size"] <= updates.MAX_FEED,
                    f"Published release missing a valid {name}. Bump the version.")
            path = stage / name
            with path.open("wb") as dest:
                subprocess.run(["gh", "api", f"{RELEASES}/assets/{asset['id']}",
                                "-H", "Accept: application/octet-stream"], stdout=dest, check=True)
            expected[name] = updates.fingerprint(path)
        feed, packages = updates.verified_index(stage, channel, version)
        require(feed["Protocol"] == updates.protocol(), f"Wrong protocol in {index}")
        require(feed.get("Downloads") == {name: expected[name][1] for name in DOWNLOADS},
                f"Download digests disagree with {index}")
        expected.update(packages)
    require_uploads(release, expected)


def prepare(directory, stage, version, private):
    # Re-sign each reduced index into a clean directory. Do not upload any
    # unlisted files or a signature supplied by a build job.
    files = {name: directory / name for name in DOWNLOADS}
    expected = {name: updates.fingerprint(path) for name, path in files.items()}
    downloads = {name: digest for name, (_, digest) in expected.items()}
    for channel in updates.CHANNELS:
        packages = updates.sign(directory, channel, version, stage, private, downloads)
        expected.update(packages)
        files.update({name: directory / name for name in packages})
        index = updates.feed_name(channel)
        for name in (index, index + ".sig"):
            files[name] = stage / name
            expected[name] = updates.fingerprint(files[name])
    require({p.name for p in directory.iterdir()} == {n for n in files if not n.endswith(".sig")},
            "Unexpected release inputs")
    return files, expected


def require_draft(release, tag):
    require(release["draft"] and release["tag_name"] == tag and not release["prerelease"]
            and release["target_commitish"] == COMMIT, f"Expected draft {tag} for {COMMIT}")


def publish(release, tag, files, expected):
    if release is None:
        release = api(RELEASES, "--method", "POST", "-f", f"tag_name={tag}",
                      "-f", f"target_commitish={COMMIT}", "-f", f"name=Rise of Empires {tag}",
                      "-F", "draft=true", "-F", "generate_release_notes=true")
    require_draft(release, tag)
    remote = assets(release)
    require(remote.keys() <= expected.keys(), f"Unexpected assets on draft {tag}")
    # A retry may have rebuilt packages with different timestamps. Match by
    # digest, never just by name. Only this commit's draft may be repaired.
    pending = [files[n] for n in expected if uploaded(remote.get(n)) != expected[n]]
    if pending:
        subprocess.run(["gh", "release", "upload", tag, "--repo", REPO, "--clobber", *pending],
                       check=True)
    endpoint = f"{RELEASES}/{release['id']}"
    staged = api(endpoint)
    require_draft(staged, tag)
    require_uploads(staged, expected)
    result = api(endpoint, "--method", "PATCH", "-F", "draft=false")
    require(result["tag_name"] == tag and not result["draft"], f"Could not publish {tag}")
    require_uploads(result, expected)
    print(f"Published {tag}.")


def main(stage):
    private = os.environ.pop("ROE_UPDATE_SIGNING_KEY", "")
    operation, tag = sys.argv[1:3]
    require(operation in ("status", "publish"), "Unknown release operation")
    version = tag.removeprefix("v")
    updates.version_tuple(version)
    require(tag == f"v{version}", "Expected v<version>")
    if operation == "publish":
        require(private, "Missing ROE_UPDATE_SIGNING_KEY")
        files, expected = prepare(Path(sys.argv[3]), stage, version, private)
    release = find_release(tag)
    if release and not release["draft"]:
        check_published(release, version, stage)
        print("complete")
        return
    if release:
        require_draft(release, tag)
    if operation == "publish":
        publish(release, tag, files, expected)
    else:
        print("pending")


if __name__ == "__main__":
    try:
        with TemporaryDirectory() as temp:
            main(Path(temp))
    except subprocess.CalledProcessError:
        sys.exit("Could not ask GitHub about this release or publish all assets.")
    except (OSError, ValueError, updates.BadZipFile, updates.ElementTree.ParseError) as error:
        sys.exit(str(error))
