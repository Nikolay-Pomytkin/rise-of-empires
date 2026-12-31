#!/usr/bin/env python3
"""Exercise vpk with two small releases, without launching a game.

    python3 scripts/pack-velopack-test.py linux-x64

Run on the target OS with vpk 1.3.39-g8d2844f, zstd on Unix, squashfs-tools and GNU
tar on Linux. --binary optionally supplies a small native fixture executable.
"""
import argparse
import json
import os
from pathlib import Path
import plistlib
import runpy
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory
from unittest.mock import patch
from zipfile import ZipFile

from update_feed import (
    CHANNELS, PACKAGE_ID, ROOT, check, feed_name, inspect_package, package_name, require,
)

tools = runpy.run_path(str(ROOT / "scripts/pack-velopack.py"))
pack = tools["pack"]
previous_version = tools["previous_version"]


def test_previous():
    def release(tag, draft=False, prerelease=False, legacy=False):
        name = "legacy.zip" if legacy else feed_name("win-x64")
        return dict(tag_name=tag, draft=draft, prerelease=prerelease, assets=[{"name": name}])

    history = [release("v0.1.0", legacy=True)]
    assert previous_version(history, "0.2.0") is None
    history.extend([release("v0.9.1"), release("v0.10.0"), release("v0.11.0", draft=True),
                    release("v0.12.0", prerelease=True), release("v0.13.0-rc.1"),
                    release("v0.14.0"), release("v0.15.0")])
    assert previous_version(history, "0.14.0") == "0.10.0"


def test_mac_apply(root, one, two, digest):
    # Use the updater shipped in the first ZIP. Confine its caches, package
    # exchange and logs to this disposable directory. No UI, elevation or start.
    channel = "osx-universal"
    root = root.resolve()
    require(".app/" not in str(root), "Run the fixture outside any existing .app")
    app = root / "test" / "Rise of Empires.app"
    subprocess.run(["ditto", "-x", "-k", one / "RiseOfEmpires-macos-universal.zip",
                    app.parent], check=True)
    packages = root / "packages"
    packages.mkdir()
    patched = packages / "patched.nupkg"
    updater = app / "Contents/MacOS/UpdateMac"
    log = root / "update.log"
    env = dict(os.environ, HOME=str(root), CFFIXED_USER_HOME=str(root), TMPDIR=str(root))
    subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
    subprocess.run([updater, "--silent", "--log", log, "patch",
                    "--old", one / package_name(channel, "0.1.0", "Full"),
                    "--delta", two / package_name(channel, "0.2.0", "Delta"), "--output", patched],
                   env=env, check=True, timeout=90)
    require(inspect_package(patched, channel, "0.2.0", True) == digest, "Bad UpdateMac patch")
    # Preserve the Rust SDK's exact argv order for a silent, no-wait test.
    subprocess.run([updater, "apply", "--package", patched, "--silent", "--norestart",
                    "--root", app, "--packageDir", packages, "--log", log],
                   env=env, check=True, timeout=90)
    assert (app / "Contents/Resources/assets/marker").read_bytes() == b"second"
    assert "<version>0.2.0</version>" in (app / "Contents/MacOS/sq.version").read_text()
    assert os.access(app / "Contents/MacOS/rise-of-empires", os.X_OK)
    # Apply replaces the entire bundle. Sealing just the download ZIP
    # would leave the installed helper unable to handle the next update.
    subprocess.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
    subprocess.run([updater, "--version"], env=env, check=True, timeout=15)


def test_packages(channel, binary, root):
    assets = root / "assets"
    assets.mkdir()
    one, two = root / "one", root / "two"
    (assets / "marker").write_bytes(b"first")
    # Exercise the release packer with an empty first-release plan and a
    # fixture public key. This step never publishes or needs a private key.
    key = (ROOT / "scripts/fixtures/velopack/public-key.hex").read_text().strip()
    with patch.dict(os.environ, ROE_UPDATE_PUBLIC_KEY=key, ROE_PREVIOUS="{}"):
        pack(channel, "0.1.0", binary, assets, one, publish=True)
    first, packages = check(one, channel, "0.1.0")
    assert "DeltaFrom" not in first and len(packages) == 1
    (assets / "marker").write_bytes(b"second")
    pack(channel, "0.2.0", binary, assets, two, test_base=("0.1.0", one))
    second, packages = check(two, channel, "0.2.0")
    assert second["DeltaFrom"] == "0.1.0" and len(packages) == 2
    assert not (two / package_name(channel, "0.1.0", "Full")).exists()

    with ZipFile(two / package_name(channel, "0.2.0", "Full")) as full:
        if channel.startswith("linux-"):
            image = two / f"{PACKAGE_ID}-{channel}.AppImage"
            raw = image.read_bytes()
            assert full.read(f"lib/app/{PACKAGE_ID}.AppImage") == raw
            assert raw[18:20] == (b"\x3e\0" if channel == "linux-x64" else b"\xb7\0")
            if sys.platform == "linux":
                subprocess.run([image, "--appimage-extract"], cwd=root, check=True,
                               stdout=subprocess.DEVNULL)
                app = root / "squashfs-root"
                assert (app / f"{PACKAGE_ID}.png").read_bytes() == tools["ICON"].read_bytes()
                game = app / "usr/bin"
                assert (game / "assets/marker").read_bytes() == b"second"
                assert (game / "licenses/LICENSE").is_file()
                for name in ("rise-of-empires", "UpdateNix"):
                    assert os.access(game / name, os.X_OK)
                    assert (game / name).read_bytes()[18:20] == raw[18:20]
            with tarfile.open(two / f"{PACKAGE_ID}-{channel}.tar.gz") as archive:
                assert archive.extractfile("rise-of-empires/assets/marker").read() == b"second"
                assert archive.getmember("rise-of-empires/rise-of-empires").mode & 0o111
                assert "rise-of-empires/UpdateNix" not in archive.getnames()
        elif channel == "osx-universal":
            info = plistlib.loads(full.read("lib/app/Contents/Info.plist"))
            assert info["CFBundleIdentifier"] == "com.riseofempires.game"
            assert info["CFBundleVersion"] == "0.2.0"
            assert full.read("lib/app/Contents/Resources/assets/marker") == b"second"
            test_mac_apply(root, one, two, second["ContentSHA256"])
        else:
            assert full.read("lib/app/assets/marker") == b"second"

    # A mismatched downloaded base must be rejected before it reaches vpk.
    previous = {"version": "0.1.0", "packages": {channel: [5, "0" * 64]}}
    (root / package_name(channel, "0.1.0", "Full")).write_bytes(b"wrong")
    with patch.dict(os.environ, ROE_PREVIOUS=json.dumps(previous), GITHUB_REPOSITORY="test/repo"), \
            patch("subprocess.run"):
        try:
            tools["download_base"](root, channel, "0.2.0")
        except ValueError as error:
            require("signed index" in str(error), "Unexpected failure")
        else:
            raise AssertionError("Accepted corrupt base")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("channel", choices=CHANNELS)
    parser.add_argument("--binary", type=Path, default=sys.executable)
    args = parser.parse_args()
    test_previous()
    with TemporaryDirectory() as tmp, patch.dict(os.environ, ROE_PREVIOUS=""):
        test_packages(args.channel, args.binary.resolve(), Path(tmp))
    print(f"Passed {args.channel} bootstrap, delta reconstruction and package checks.")
