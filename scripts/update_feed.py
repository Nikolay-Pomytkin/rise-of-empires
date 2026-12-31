#!/usr/bin/env python3
"""Validate a Velopack channel, sign its index, or verify a previous release.

    python3 scripts/update_feed.py check|sign|verify DIRECTORY CHANNEL VERSION

The version is major.minor.patch without the tag's 'v'. Only publication
needs ROE_UPDATE_SIGNING_KEY. Verify needs ROE_UPDATE_PUBLIC_KEY and the
signed index plus its full package, but needn't download a previous delta.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
from xml.etree import ElementTree
from zipfile import BadZipFile, ZipFile

ROOT = Path(__file__).resolve().parents[1]
CHANNELS = ("win-x64", "osx-universal", "linux-x64", "linux-arm64")
PACKAGE_ID = "RiseOfEmpires"
MAX_FEED = 128 * 1024
MAX_ASSET = (1 << 31) - 1  # GitHub Release assets must be below 2 GiB.


def package_name(channel, version, kind):
    return f"{PACKAGE_ID}-{version}-{channel}-{kind.lower()}.nupkg"


def feed_name(channel):
    return f"releases.{channel}.json"


def require(condition, problem):
    if not condition:
        raise ValueError(problem)


def version_tuple(value):
    number = r"(?:0|[1-9][0-9]*)"
    require(isinstance(value, str) and re.fullmatch(rf"{number}\.{number}\.{number}", value),
            "Expected a major.minor.patch version")
    parts = tuple(map(int, value.split(".")))
    require(max(parts) < 2**32, "Version component outside the client range")
    return parts


def protocol():
    source = (ROOT / "protocol/src/lib.rs").read_text(encoding="utf-8")
    matches = re.findall(r"^pub const PROTOCOL_VERSION: u16 = ([0-9]+);", source, re.M)
    require(len(matches) == 1 and 0 < int(matches[0]) <= 65535, "Invalid PROTOCOL_VERSION")
    return int(matches[0])


def digest(stream):
    sha = hashlib.sha256()
    for block in iter(lambda: stream.read(1024 * 1024), b""):
        sha.update(block)
    return sha.digest()


def fingerprint(path):
    require(path.is_file() and not path.is_symlink(), f"Missing or invalid file {path.name}")
    size = path.stat().st_size
    require(0 < size <= MAX_ASSET, f"Invalid file size for {path.name}")
    with path.open("rb") as stream:
        return size, digest(stream).hex()


def inspect_package(path, channel, version, hash_contents):
    """A delta may reproduce all the files with different ZIP compression."""
    with ZipFile(path) as package:
        files = [entry for entry in package.infolist() if not entry.is_dir()]
        names = {entry.filename for entry in files}
        require(len(names) == len(files), f"Duplicate file in {path.name}")
        spec = f"{PACKAGE_ID}.nuspec"
        require(spec in names and package.getinfo(spec).file_size < 1024 * 1024,
                f"Missing or invalid {spec} in {path.name}")
        root = ElementTree.fromstring(package.read(spec))
        for field, expected in (("id", PACKAGE_ID), ("version", version), ("channel", channel)):
            values = root.findall(f"{{*}}metadata/{{*}}{field}")
            require(len(values) == 1 and values[0].text == expected,
                    f"Wrong {field} in {path.name}")
        if hash_contents:
            require(sum(entry.file_size for entry in files) <= 4 * 1024**3,
                    f"Expanded package exceeds the client limit for {path.name}")
            for entry in files:
                require(entry.filename == entry.orig_filename
                        and (entry.filename.isascii() or entry.flag_bits & 0x800),
                        f"Expected UTF-8 package paths in {path.name}")
            # Match the native verifier. Include the manifest and all other
            # non-directory entries, independent of order or ZIP timestamps.
            sha = hashlib.sha256()
            for name in sorted(names):
                sha.update(name.encode("utf-8") + b"\0")
                with package.open(name) as stream:
                    sha.update(digest(stream))
            return sha.hexdigest()


def read_index(path):
    def unique(pairs):
        require(len({key.lower() for key, _ in pairs}) == len(pairs), "Duplicate index field")
        return dict(pairs)

    require(not path.is_symlink() and 0 < path.stat().st_size <= MAX_FEED,
            f"Invalid index {path.name}")
    feed = json.loads(path.read_bytes().decode("utf-8"), object_pairs_hook=unique)
    require(isinstance(feed, dict) and isinstance(feed.get("Assets"), list), "Missing Assets")
    return feed


def valid_hash(value):
    return isinstance(value, str) and bool(re.fullmatch(r"[a-fA-F0-9]{64}", value))


def validate(feed, channel, version):
    """Give the exact package names, lengths and SHA-256 digests this index binds."""
    target = version_tuple(version)
    require(channel in CHANNELS, "Unknown channel")
    require(feed.get("Channel") == channel and feed.get("Version") == version,
            "Wrong channel or version in index")
    wire = feed.get("Protocol")
    require(type(wire) is int and 0 < wire <= 65535, "Invalid Protocol")
    packages = {}
    for asset in feed["Assets"]:
        require(isinstance(asset, dict) and asset.get("Type") in ("Full", "Delta"),
                "Unexpected package type")
        name = package_name(channel, version, asset["Type"])
        require(name not in packages and asset.get("FileName") == name
                and asset.get("PackageId") == PACKAGE_ID and asset.get("Version") == version,
                f"Invalid or duplicate entry for {name}")
        size = asset.get("Size")
        require(type(size) is int and 0 < size <= MAX_ASSET and valid_hash(asset.get("SHA256")),
                f"Invalid Size or SHA256 for {name}")
        packages[name] = size, asset["SHA256"].lower()

    require(package_name(channel, version, "Full") in packages, "Missing full package")
    if len(packages) == 2:
        require(version_tuple(feed.get("DeltaFrom")) < target, "Invalid DeltaFrom")
        if "ContentSHA256" in feed:
            require(valid_hash(feed["ContentSHA256"]), "Invalid ContentSHA256")
    else:
        require("DeltaFrom" not in feed and "ContentSHA256" not in feed,
                "Delta metadata without a delta")
    return packages


def check(directory, channel, version):
    """Check a reduced vpk index and the files before signing anything."""
    feed = read_index(directory / feed_name(channel))
    require("Downloads" not in feed, "Download hashes are assigned at publication")
    for key, expected in (("Channel", channel), ("Version", version), ("Protocol", protocol())):
        require(feed.setdefault(key, expected) == expected, f"Wrong {key} in index")
    packages = validate(feed, channel, version)
    for name, expected in packages.items():
        path = directory / name
        require(fingerprint(path) == expected, f"Size or SHA256 mismatch for {name}")
        content = inspect_package(path, channel, version,
                                  len(packages) == 2 and name.endswith("-full.nupkg"))
        if content:
            require(feed.setdefault("ContentSHA256", content) == content,
                    f"ContentSHA256 mismatch for {name}")
    return feed, packages


def pkeyutl(path, key, *options):
    # The key travels over a pipe, never via argv, a file or a GitHub command.
    command = [os.environ.get("OPENSSL", "openssl"), "pkeyutl", "-rawin",
               "-inkey", "/dev/stdin", "-in", path, *options]
    result = subprocess.run(command, input=key, capture_output=True)
    require(result.returncode == 0, f"Ed25519 {options[0]} failed for {path.name}. "
            "Check the signature, ROE_UPDATE keys and OpenSSL 3 or newer.")
    return result.stdout


def verified_index(directory, channel, version):
    key = os.environ.get("ROE_UPDATE_PUBLIC_KEY", "")
    require(valid_hash(key), "ROE_UPDATE_PUBLIC_KEY must be 32 bytes of hex")
    # Ed25519 SubjectPublicKeyInfo (RFC 8410) around the raw client key.
    public = bytes.fromhex("302a300506032b6570032100" + key)
    path = directory / feed_name(channel)
    sig = path.with_suffix(".json.sig")
    require(path.stat().st_size <= MAX_FEED and sig.stat().st_size == 64,
            "Invalid index or signature length")
    pkeyutl(path, public, "-verify", "-pubin", "-keyform", "DER", "-sigfile", sig)
    feed = read_index(path)
    return feed, validate(feed, channel, version)


def verify(directory, channel, version):
    feed, packages = verified_index(directory, channel, version)
    for name, expected in packages.items():
        path = directory / name
        if name.endswith("-delta.nupkg") and not path.exists():
            continue
        require(fingerprint(path) == expected, f"Size or SHA256 mismatch for {name}")
    return feed


def sign(directory, channel, version, output, private, downloads=None):
    require(private, "Missing ROE_UPDATE_SIGNING_KEY")
    feed, packages = check(directory, channel, version)
    if downloads:
        feed["Downloads"] = downloads
    path = output / feed_name(channel)
    path.write_bytes((json.dumps(feed, indent=2, sort_keys=True, allow_nan=False) + "\n").encode())
    sig = path.with_suffix(".json.sig")
    sig.write_bytes(pkeyutl(path, private.encode(), "-sign", "-passin", "pass:"))
    # Check the signature with the pinned public key before publishing.
    verified_index(output, channel, version)
    return packages


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("operation", choices=("check", "sign", "verify"))
    parser.add_argument("directory", type=Path)
    parser.add_argument("channel", choices=CHANNELS)
    parser.add_argument("version")
    args = parser.parse_args()
    secret = os.environ.pop("ROE_UPDATE_SIGNING_KEY", "")
    try:
        if args.operation == "sign":
            sign(args.directory, args.channel, args.version, args.directory, secret)
        elif args.operation == "verify":
            verify(args.directory, args.channel, args.version)
        else:
            check(args.directory, args.channel, args.version)
    except (OSError, ValueError, BadZipFile, ElementTree.ParseError) as error:
        parser.error(str(error))
