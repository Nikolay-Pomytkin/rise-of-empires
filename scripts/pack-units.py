"""Pack the unit sheets for players without changing a single atlas rectangle.

The website and the desktop packages ship these; a checkout draws from the
originals, which stay RGBA. The game keeps a packed sheet as it is, 8 bits a
texel beside its palette, and looks the colours up as it draws
(client/src/render/sheets.rs). It takes any other PNG for full colour, at
four times the memory, so every sheet here must stay an 8-bit indexed one.

Palettes are worked out in whole numbers, so that every machine gives a sheet
the same ones: the website's address of a file is made from its contents, and
players fetch it anew when they change.
"""
import os
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

# The sheets are shared out among processes, so each needs only one thread.
os.environ.setdefault("OPENBLAS_NUM_THREADS", "1")
import numpy as np
from PIL import Image, ImageChops


def seen(colours):
    """What colours add to a picture, in quarter steps: as much of each as
    covers, and how much covers."""
    colours = colours.astype(np.int64)
    alpha = colours[:, 3:]
    return np.hstack([(4 * alpha * colours[:, :3] + 127) // 255, 4 * alpha])


def nearest(points, middles):
    """Which of `middles` is closest to each point."""
    # Whole numbers this small are exact in these floats, and faster in them.
    points, middles = points.astype(np.float32), middles.astype(np.float32)
    lengths = (middles**2).sum(axis=1)
    parts = np.array_split(points, len(points) // 32768 + 1)
    return np.concatenate([(lengths - 2 * part @ middles.T).argmin(axis=1) for part in parts])


def middles_of(points, weights, group, groups):
    """The middle of each group of points, by weight."""
    total = np.bincount(group, weights, groups).astype(np.int64).clip(1)
    sums = [np.bincount(group, weights * axis, groups).astype(np.int64) for axis in points.T]
    return np.stack([(axis + total // 2) // total for axis in sums], axis=1)


def choose_palette(colours, counts, size):
    """At most `size` colours to stand for `colours`, and which stands for
    each (k-means)."""
    points = seen(colours)
    # A small buckle matters more than its few texels say: counts ** 0.75.
    weights = np.sqrt(counts * np.sqrt(counts)).round().astype(np.int64)
    # Colours too alike to tell apart are taken together at first.
    _, alike = np.unique(points // 24 @ np.array([1 << 18, 1 << 12, 1 << 6, 1]), return_inverse=True)
    alike = alike.ravel()
    some = middles_of(points, weights, alike, alike.max() + 1)
    share = np.bincount(alike, weights).astype(np.int64)
    # Begin with the commonest, and add whichever is served worst so far: a
    # red lamp of a few texels gets a place too.
    middles = some[[share.argmax()]]
    off = ((some - middles[0]) ** 2).sum(axis=1)
    while len(middles) < size and off.any():
        new = some[(off * np.sqrt(share)).argmax()]
        middles = np.vstack([middles, new])
        off = np.minimum(off, ((some - new) ** 2).sum(axis=1))
    for _ in range(4):
        group = nearest(some, middles)
        moved = middles_of(some, share, group, len(middles))
        used = np.bincount(group, minlength=len(middles)) > 0
        middles = np.where(used[:, None], moved, middles)
    alpha = (middles[:, 3:] + 2) // 4
    rgb = (255 * middles[:, :3] + 2 * alpha) // (4 * alpha).clip(1)
    palette = np.hstack([rgb.clip(0, 255), alpha])
    return palette, nearest(points, seen(palette))


def places(texels, which, size):
    """The palette for the texels at `which`, and the place of each in it."""
    codes, place, counts = np.unique(
        texels[which].view("<u4").ravel(), return_inverse=True, return_counts=True)
    if not len(codes):
        return np.zeros((0, 4), np.int64), place
    palette, stands = choose_palette(codes.view(np.uint8).reshape(-1, 4), counts, size)
    return palette, stands[place.ravel()]


def indexed(indices, palette):
    # Pillow writes fewer than 8 bits a texel when a palette is short.
    full = np.zeros((256, 4), np.uint8)
    full[:len(palette)] = palette
    sheet = Image.frombytes("P", indices.shape[::-1], indices.astype(np.uint8).tobytes())
    sheet.putpalette(full.tobytes(), "RGBA")
    return sheet


def body_sheet(image):
    # One palette per clip prevents colour changes from frame to frame.
    # Reserve 32 stops for the cool shadow in post.cast_shadow. Without
    # these its penumbra collapses to a few bands.
    texels = np.asarray(image)
    r, g, b, alpha = np.moveaxis(texels, 2, 0)
    shadow = (8 <= r) & (r <= 12) & (13 <= g) & (g <= 17) & (23 <= b) & (b <= 28)
    # Include empty texels so transparent margins cannot acquire a haze.
    shadow |= alpha == 0
    palette = np.zeros((256, 4), np.int64)
    palette[224:] = [(10, 15, 26, (255 * stop + 15) // 31) for stop in range(32)]
    indices = 224 + (31 * alpha.astype(np.int64) + 127) // 255
    own, indices[~shadow] = places(texels, ~shadow, 224)
    palette[:len(own)] = own
    return indexed(indices, palette)


def team_sheet(image):
    # The shader reads brightness and coverage. Place 0 is empty.
    texels = np.asarray(image).copy()
    texels[..., 1] = texels[..., 2] = texels[..., 0]
    there = texels[..., 3] > 0
    indices = np.zeros(there.shape, np.int64)
    own, place = places(texels, there, 255)
    indices[there] = 1 + place
    return indexed(indices, np.vstack([[(255, 255, 255, 0)], own]))


def silhouette_sheet(image):
    # Brightness and coverage again, but nobody sees a silhouette's shades:
    # 16 steps of each keep the file small.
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


SHEETS = {"base": body_sheet, "team": team_sheet, "silhouette": silhouette_sheet}


def encode(job):
    path, dest = job
    with Image.open(path) as original:
        image = original.convert("RGBA")
    packed = SHEETS[path.stem.rpartition("_")[2]](image)
    packed.save(dest, format="PNG", optimize=True)
    return path.stat().st_size, dest.stat().st_size


def main(source, dest):
    if source.resolve() == dest.resolve():
        raise ValueError("Write packed sheets to a separate staging folder")
    paths = sorted(source.glob("*.png"))
    if not paths:
        raise ValueError(f"No unit sheets in {source}")
    dest.mkdir(parents=True, exist_ok=True)
    with ProcessPoolExecutor(max_workers=min(4, os.cpu_count() or 1)) as pool:
        sizes = list(pool.map(encode, [(p, dest / p.name) for p in paths]))
    before, after = map(sum, zip(*sizes))
    print(f"Packed unit sheets ({len(paths)})  {before:,} → {after:,} bytes")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
