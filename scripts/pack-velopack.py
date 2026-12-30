#!/usr/bin/env python3
"""Stage the same game, notices and assets for every Velopack channel.

    pack-velopack.py previous VERSION
    pack-velopack.py pack CHANNEL VERSION BINARY ASSETS OUTPUT [--publish | --test-base VERSION DIRECTORY]

'previous' runs on Ubuntu. Only signed, channel-specific full package hashes
cross the job boundary in ROE_PREVIOUS. The packaging jobs never get the feed
signing key. Run pack-velopack-test.py to exercise two tiny releases locally.
"""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
from zipfile import ZipFile

from update_feed import (
    CHANNELS, PACKAGE_ID, ROOT, check, feed_name, fingerprint, inspect_package,
    package_name, read_index, require, valid_hash, verified_index, version_tuple,
)

TITLE = "Rise of Empires"
ICON = ROOT / "client/assets/sprites/build_icons/castle.png"
VPK = ["vpk", "--skip-updates", "--legacyConsole"]


def run(*args):
    # vpk reserves its temporary names within one process. Give simultaneous
    # packs (or a local test alongside a build) independent working folders.
    with TemporaryDirectory() as temp:
        subprocess.run(args, check=True, cwd=ROOT, env=dict(os.environ, VELOPACK_TEMP=temp))


def previous_version(releases, version):
    """Use the highest earlier stable tag with Velopack assets. Ignore drafts,
    pre-releases, this tag (including retries) and pre-updater releases."""
    target = version_tuple(version)
    candidates = {}
    for release in releases:
        tag = release["tag_name"]
        if release["draft"] or release["prerelease"] or not tag.startswith("v"):
            continue
        try:
            number = version_tuple(tag[1:])
        except ValueError:
            continue
        if number < target and any(
            a["name"].startswith("releases.") or a["name"].endswith(".nupkg")
            for a in release["assets"]
        ):
            candidates[number] = tag[1:]
    return candidates[max(candidates)] if candidates else None


def previous(version):
    """Let a missing/invalid signature or incomplete update release fail the run."""
    repo = os.environ["GITHUB_REPOSITORY"]
    pages = json.loads(subprocess.check_output([
        "gh", "api", "--paginate", "--slurp", f"repos/{repo}/releases?per_page=100",
    ]))
    base = previous_version((r for page in pages for r in page), version)
    if not base:
        return {}
    hashes = {}
    with TemporaryDirectory() as tmp:
        subprocess.run([
            "gh", "release", "download", f"v{base}", "--repo", repo, "--dir", tmp,
            "--pattern", "releases.*.json", "--pattern", "releases.*.json.sig",
        ], stdout=sys.stderr, check=True)  # stdout is reserved for GITHUB_OUTPUT.
        for channel in CHANNELS:
            _, packages = verified_index(Path(tmp), channel, base)
            hashes[channel] = packages[package_name(channel, base, "Full")]
    return {"version": base, "packages": hashes}


def download_base(directory, channel, version):
    base = json.loads(os.environ.get("ROE_PREVIOUS") or "{}")
    if not base:
        return None
    old = base["version"]
    require(version_tuple(old) < version_tuple(version), "Invalid previous release")
    name = package_name(channel, old, "Full")
    run("gh", "release", "download", f"v{old}", "--repo", os.environ["GITHUB_REPOSITORY"],
        "--dir", directory, "--pattern", name)
    require(list(fingerprint(directory / name)) == base["packages"][channel],
            f"Previous package {name} does not match its signed index")
    return old


def stage(directory, channel, version, binary, assets, output):
    """The macOS .app is already laid out. Windows and Linux use siblings."""
    if channel == "osx-universal":
        app = directory / f"{TITLE}.app"
        run("bash", "scripts/package-macos.sh", binary, version, app, assets)
        return app, ["--mainExe", "rise-of-empires", "--noInst"]

    game = directory / "game"
    game.mkdir()
    exe = f"{TITLE}.exe" if channel == "win-x64" else "rise-of-empires"
    shutil.copyfile(binary, game / exe)
    (game / exe).chmod(0o755)  # GitHub artifacts lose Unix permissions.
    shutil.copytree(assets, game / "assets")
    # Resolve bash via the runner's Git Bash PATH, before the WSL launcher.
    run(shutil.which("bash") or "bash", "scripts/stage-licenses.sh", (game / "licenses").as_posix())
    options = ["--mainExe", exe, "--runtime", channel]
    if channel == "win-x64":
        return game, options + ["--noInst"]
    run("bash", "scripts/package-linux.sh", binary, output / f"{PACKAGE_ID}-{channel}.tar.gz", assets)
    return game, options + ["--icon", ICON, "--categories", "Game;StrategyGame"]


def portable(channel, source, output, publish):
    if channel.startswith("linux-"):
        name = f"{PACKAGE_ID}-{channel}.AppImage"
        shutil.move(source / name, output / name)
        return
    archive = source / f"{PACKAGE_ID}-{channel}-Portable.zip"
    if channel == "win-x64":
        name = f"{PACKAGE_ID}-windows-x64.zip"
        required = [".portable", "Update.exe", f"{TITLE}.exe", f"current/{TITLE}.exe",
                    "current/sq.version", "current/licenses/LICENSE"]
    else:
        name = f"{PACKAGE_ID}-macos-universal.zip"
        required = [f"{TITLE}.app/Contents/{item}" for item in (
            "MacOS/rise-of-empires", "MacOS/UpdateMac", "Resources/sq.version",
            "Resources/licenses/LICENSE", "Info.plist",
        )]
    with ZipFile(archive) as bundle:
        for path in required:
            bundle.getinfo(path)
    if channel == "osx-universal" and not publish:
        # On Apple silicon the bundled UpdateMac can be rejected before main
        # without an ad hoc signature. Only the trial ZIP gets this signature.
        # Published bundles are signed and notarized inside vpk before packing.
        trial = source / "trial"
        app = trial / f"{TITLE}.app"
        run("ditto", "-x", "-k", archive, trial)
        run("codesign", "--force", "--deep", "--sign", "-", "--timestamp=none", app)
        run("codesign", "--verify", "--deep", "--strict", app)
        run("ditto", "-c", "-k", "--keepParent", app, output / name)
    else:
        shutil.move(archive, output / name)


def collect(source, output, channel, version, old, publish):
    # vpk indexes every nupkg in its output folder, including the input used
    # to build a delta. A GitHub release hosts only its own version.
    index = feed_name(channel)
    feed = read_index(source / index)
    feed["Assets"] = [a for a in feed["Assets"] if a["Version"] == version]
    if old:
        feed["DeltaFrom"] = old
    (output / index).write_text(json.dumps(feed) + "\n", encoding="utf-8")
    full = package_name(channel, version, "Full")
    shutil.move(source / full, output / full)
    if old:
        delta = package_name(channel, version, "Delta")
        shutil.move(source / delta, output / delta)
    validated, _ = check(output, channel, version)
    if old:
        # Verify the actual patch recreates the full package, even if ZIP
        # compression differs. The client uses the same content digest.
        patched = source / "patched.nupkg"
        run(*VPK, "delta", "patch", "--base", source / package_name(channel, old, "Full"),
            "--patch", output / delta, "--output", patched)
        require(inspect_package(patched, channel, version, True) == validated["ContentSHA256"],
                "Delta did not reproduce the full package")
    portable(channel, source, output, publish)


def pack(channel, version, binary, assets, output, publish=False, test_base=None):
    version_tuple(version)
    if publish:
        require(valid_hash(os.environ.get("ROE_UPDATE_PUBLIC_KEY")), "Missing public key")
        require(os.environ.get("ROE_PREVIOUS"), "Missing previous release plan")
        require(test_base is None, "Cannot publish fixtures")
    output.mkdir(parents=True)
    with TemporaryDirectory() as tmp:
        directory = Path(tmp)
        source = directory / "releases"
        source.mkdir()
        if test_base:
            old, folder = test_base
            require(version_tuple(old) < version_tuple(version), "Invalid trial base")
            name = package_name(channel, old, "Full")
            check(Path(folder), channel, old)
            shutil.copyfile(Path(folder) / name, source / name)
        else:
            old = download_base(source, channel, version)
        game, options = stage(directory, channel, version, binary, assets, output)
        cmd = [*VPK, "pack", "--packId", PACKAGE_ID, "--packTitle", TITLE,
               "--packVersion", version, "--packDir", game, "--channel", channel,
               "--outputDir", source, *options]
        if publish and channel == "osx-universal":
            run("bash", "scripts/pack-velopack-macos.sh", *cmd)
        elif publish and channel == "win-x64":
            for key in ("ROE_WINDOWS_SIGNING_METADATA", "AZURE_CLIENT_ID",
                        "AZURE_CLIENT_SECRET", "AZURE_TENANT_ID"):
                require(os.environ.get(key), f"Missing {key}")
            config = directory / "metadata.json"
            config.write_text(os.environ["ROE_WINDOWS_SIGNING_METADATA"], encoding="utf-8")
            run(*cmd, "--azureTrustedSignFile", config)
        else:
            run(*cmd)
        collect(source, output, channel, version, old, publish)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="operation", required=True)
    lookup = commands.add_parser("previous")
    lookup.add_argument("version")
    lookup.add_argument("--publish", action="store_true")
    build = commands.add_parser("pack")
    build.add_argument("channel", choices=CHANNELS)
    build.add_argument("version")
    for argument in ("binary", "assets", "output"):
        build.add_argument(argument, type=lambda s: Path(s).resolve())
    mode = build.add_mutually_exclusive_group()
    mode.add_argument("--publish", action="store_true")
    mode.add_argument("--test-base", nargs=2, metavar=("VERSION", "DIRECTORY"),
                      help="Use a local full package for an unsigned trial")
    args = parser.parse_args()
    try:
        if args.operation == "previous":
            key = os.environ.get("ROE_UPDATE_PUBLIC_KEY")
            require(valid_hash(key) or not args.publish, "ROE_UPDATE_PUBLIC_KEY must be 32 bytes of hex")
            result = previous(args.version) if key else {}
            print(f"previous={json.dumps(result, separators=(',', ':'))}")
        else:
            pack(args.channel, args.version, args.binary, args.assets, args.output, args.publish, args.test_base)
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
