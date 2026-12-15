"""Make full-resolution browser textures. Never change the source art."""

from concurrent.futures import ProcessPoolExecutor
import os
from pathlib import Path
import sys

from PIL import Image


def pack(path, dest):
    with Image.open(path) as source:
        image = source.convert("RGBA")
    # The team masks, waves and winter ground carry independent data channels.
    # A lossy WebP would smear channels together during colour conversion.
    data = path.stem.endswith("_team") or (
        path.parent.name == "terrain"
        and (path.stem.partition("_")[0] == "water" or path.stem == "grass_winter")
    )
    image.save(dest, format="WEBP", quality=94, lossless=data, exact=True)
    # Cutouts and contact shadows also determine which unit is occluded.
    with Image.open(dest) as compressed:
        decoded = compressed.convert("RGBA")
        if (decoded.size != image.size or
                decoded.getchannel("A").tobytes() != image.getchannel("A").tobytes()):
            raise ValueError(f"Changed dimensions or coverage of {path}")
        if data and decoded.tobytes() != image.tobytes():
            raise ValueError(f"Changed texture data in {path}")
    return path.stat().st_size, dest.stat().st_size


def main(source, dest):
    if source.resolve() == dest.resolve():
        raise ValueError("Pack web art into a separate staging folder")
    with ProcessPoolExecutor(max_workers=min(4, os.cpu_count() or 1)) as pool:
        for group in ("terrain", "resources", "buildings"):
            out = dest / group
            out.mkdir(parents=True, exist_ok=True)
            paths = sorted((source / group).glob("*.png"))
            if not paths:
                raise ValueError(f"Missing {group} textures")
            sizes = pool.map(pack, paths, [out / p.with_suffix(".webp").name for p in paths])
            before, after = map(sum, zip(*sizes))
            print(f"Browser {group} ({len(paths)})  {before:,} → {after:,} bytes", flush=True)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
