"""Pack the browser's unit sheets without changing a single atlas rectangle.

The originals remain RGBA for native builds. The browser keeps a packed sheet
as it is, 8 bits a texel beside its palette, and looks the colours up as it
draws (client/src/render/sheets.rs). It takes any other PNG for full colour,
at four times the memory, so every sheet here must stay an 8-bit indexed one.
"""
import os
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from PIL import Image, ImageChops


def mask_sheet(image):
    # Both the team and silhouette shaders read brightness and coverage.
    # Encode those independently to keep a pale edge over a dark background.
    tone = image.getchannel("R").point([round(i / 17) for i in range(256)])
    coverage = image.getchannel("A").point([16 * round(i / 17) for i in range(256)])
    # Transparent texels have no effect except at filtered edges.
    tone.paste(15, mask=coverage.point(lambda i: 0 if i else 255))
    indices = ImageChops.add(tone, coverage)
    # Retain the silhouette's flat fill (45%) and solid rim.
    alpha = [i * 17 for i in range(16)]
    alpha[7] = 115
    indices.putpalette(bytes(v for a in alpha for g in range(0, 256, 17) for v in (g, g, g, a)), "RGBA")
    return indices


def colour_sheet(image):
    # One palette per clip prevents colour changes from frame to frame.
    # Reserve 32 stops for the cool shadow in post.cast_shadow. Without
    # these a colour quantizer collapses the penumbra to two or three bands.
    indexed = image.quantize(colors=224, method=Image.Quantize.FASTOCTREE)
    palette = indexed.getpalette("RGBA")[:224 * 4]
    palette.extend(v for i in range(32) for v in (10, 15, 26, round(i * 255 / 31)))
    r, g, b, a = image.split()
    shadow = ImageChops.darker(
        ImageChops.darker(r.point(lambda i: 255 if 8 <= i <= 12 else 0),
                          g.point(lambda i: 255 if 13 <= i <= 17 else 0)),
        b.point(lambda i: 255 if 23 <= i <= 28 else 0))
    # Include empty pixels so transparent margins cannot acquire a haze.
    shadow = ImageChops.lighter(shadow, a.point(lambda i: 0 if i else 255))
    stops = a.point(lambda i: 224 + round(i * 31 / 255))
    indexed.paste(stops.convert("P"), mask=shadow)
    indexed.putpalette(palette, "RGBA")
    return indexed


def encode(job):
    path, dest = job
    with Image.open(path) as original:
        image = original.convert("RGBA")
    packed = colour_sheet(image) if path.stem.endswith("_base") else mask_sheet(image)
    packed.save(dest, format="PNG")
    return path.stat().st_size, dest.stat().st_size


def main(source, dest):
    if source.resolve() == dest.resolve():
        raise ValueError("Write browser sheets to a separate staging folder")
    paths = sorted(source.glob("*.png"))
    if not paths:
        raise ValueError(f"No unit sheets in {source}")
    dest.mkdir(parents=True, exist_ok=True)
    with ProcessPoolExecutor(max_workers=min(4, os.cpu_count() or 1)) as pool:
        sizes = list(pool.map(encode, [(p, dest / p.name) for p in paths]))
    before, after = map(sum, zip(*sizes))
    print(f"Browser unit sheets ({len(paths)})  {before:,} → {after:,} bytes")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
