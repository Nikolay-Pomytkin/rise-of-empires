"""Pack Blender building insets and shared smelter effects for the map.

python3 tools/art/pack_activity.py target/activity
"""

import argparse
import json
import runpy
from math import ceil, sqrt, tau
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

import post

OUTPUT = Path(__file__).resolve().parents[2] / "client/assets/activity"
GUTTER = 2
# Pixels of a sheet for each of the world's. A gun that aims is most of what
# there is to see of its building, and as sharp as the rest of it.
DENSITY = 2
AIMED_DENSITY = 3
# And of a render (`bake` in blender/activity.py).
RENDERED = 4
ALPHA_BOOST = 1.16


def activity_palette(atlas):
    """Share a palette across the clip. Quantize the soft edge separately
    so opaque parts keep covering the static pose painted on the lot."""
    pack = runpy.run_path(str(Path(post.REPO) / "scripts/pack-units.py"))
    rgba = np.asarray(atlas)
    alpha = rgba[:, :, 3]
    indices = np.zeros(alpha.shape, np.uint8)
    palette = np.zeros((256, 4), np.uint8)
    for mask, start, count in ((alpha == 255, 1, 192), ((alpha > 0) & (alpha < 255), 193, 63)):
        colours, ids = pack["places"](rgba, mask, count)
        palette[start : start + len(colours)] = colours
        indices[mask] = ids + start
    return pack["indexed"](indices, palette)


def sheet(name, frames, ticks):
    w, h = frames[0].size
    count = len(frames)
    dx, dy = w + 2 * GUTTER, h + 2 * GUTTER
    columns = round(sqrt(count * dy / dx))
    if name.startswith("stable") and max(columns * dx, ceil(count / columns) * dy) > 2048:
        # A few paddocks are two texels too wide for eleven columns.
        # Keep the full sweep and its world footprint. Pick the grid
        # that preserves the most detail, including all four gutters.
        def scale(cols):
            return min((2048 // cols - 2 * GUTTER) / w, (2048 // ceil(count / cols) - 2 * GUTTER) / h)

        columns = max(range(1, count + 1), key=scale)
        ratio = min(1.0, scale(columns))
        w, h = round(w * ratio), round(h * ratio)
        dx, dy = w + 2 * GUTTER, h + 2 * GUTTER
    rows = ceil(count / columns)
    assert max(columns * dx, rows * dy) <= 2048
    atlas = Image.new("RGBA", (dx * columns, dy * rows))
    for i, frame in enumerate(frames):
        if frame.size != (w, h):
            frame = frame.resize((w, h), Image.Resampling.LANCZOS)
        atlas.paste(frame, (i % columns * dx + GUTTER, i // columns * dy + GUTTER))
    if name.startswith(("farm_pigs", "market", "stable")):
        atlas = activity_palette(atlas)
    atlas.save(OUTPUT / (name + ".png"))
    return dict(image=name, cell=[w, h], columns=columns, frames=count, ticks=ticks)


def bake(path):
    clip = json.loads((path / "clip.json").read_text())
    density = AIMED_DENSITY if clip.get("painted") else DENSITY
    w, h = [v * density for v in clip["size"]]
    full = tuple(v * RENDERED for v in clip["size"])

    def read(stem):
        with Image.open(path / (stem + ".png")) as im:
            assert im.size == full
            return np.asarray(im.resize((w, h), Image.Resampling.LANCZOS))

    # What wears its owner's colours is packed as post.py packs a building: a
    # neutral picture, and the colours apart.
    team = []
    if clip.get("painted"):
        plain, stems = read, [f"{i:03}" for i in range(clip["frames"])]

        def split(stem):
            colour = post.load(Image.fromarray(plain(stem)))
            mask = plain(stem + "_mask")[..., 0] / 255
            return [np.rint(layer * 255).astype(np.uint8) for layer in (
                straight(post.tint(colour, mask, post.TEAM_NEUTRAL)),
                straight(post.team_layer(colour, mask)),
            )]

        layers = {stem: split(stem) for stem in ["rest", *stems]}
        team = [layers[stem][1] for stem in stems]

        def read(stem):
            return layers[stem][0]

    rest = read("rest")
    poses = np.stack([read(f"{i:03}") for i in range(clip["frames"])])
    # A single soft matte for the whole sweep, including the pose already
    # painted on the building. A per-frame matte leaves the old pose behind.
    high = np.maximum(poses.max(axis=0), rest)
    low = np.minimum(poses.min(axis=0), rest)
    if path.name in ("airfield", "airfield_modern"):
        # Transparent cloth edges cannot erase the windsock on the static lot.
        # Keep the whole sweep in front of the tower or apron.
        if np.any((rest[:, :, 3] == 255) & (low[:, :, 3] == 0)):
            raise ValueError(f"{path.name}: a second windsock would show through")
    moving = (high[:, :, :3] - low[:, :, :3]).max(axis=2) > 22
    moving &= high[:, :, 3] > 100
    mask = Image.fromarray(moving.astype(np.uint8) * 255).filter(ImageFilter.MedianFilter(3))
    wide = 2 * ceil(1.5 * density) + 1
    mask = mask.filter(ImageFilter.MaxFilter(wide)).filter(ImageFilter.GaussianBlur(density / 2))
    # Long cast shadows can reach the camera edge. Fade those back into
    # the original lot rather than cutting a hard rectangle into the dirt.
    yy, xx = np.ogrid[:h, :w]
    edge = np.minimum(np.minimum(xx, w - 1 - xx), np.minimum(yy, h - 1 - yy))
    mask = Image.fromarray((np.asarray(mask) * smooth(edge / (4 * density))).astype(np.uint8))
    pen = path.name.startswith("farm_pigs")
    if pen:
        # The pen is on solid ground. Keep antialiased pixels along the
        # rails where the alpha boost below still reaches full coverage,
        # and leave the lot's translucent silhouette on the original.
        coverage = np.where(low[:, :, 3] * ALPHA_BOOST >= 255, np.asarray(mask), 0)
        coverage[(coverage > 220) | ((coverage > 0) & moving)] = 255
        mask = Image.fromarray(coverage)
    box = mask.getbbox()
    assert box, f"no motion in {path.name}"

    def pack(name, layers, box):
        x0, y0, x1, y1 = box
        x, y = clip["center"]
        center = [round(x + (x0 + x1 - w) / (2 * density), 3), round(y - (y0 + y1 - h) / (2 * density), 3)]
        size = [round((x1 - x0) / density, 3), round((y1 - y0) / density, 3)]
        cells = [Image.fromarray(layer).crop(box) for layer in layers]
        return dict(sheet(name, cells, clip["ticks"]), center=center, size=size)

    # Suppress EEVEE sampling noise on the unmoving ground and walls.
    mean = poses.mean(axis=0).round().astype(np.uint8)
    stable = np.ptp(poses[:, :, :, :3], axis=0).max(axis=2) < 12
    if pen:
        stable |= np.asarray(mask) < 255
    poses[:, stable] = mean[stable]
    matte = np.asarray(mask).astype(np.float32) / 255
    if team:
        for layer in team:
            layer[:, :, 3] = layer[:, :, 3] * matte
            layer[layer[:, :, 3] == 0] = 0
    for frame in poses:
        frame[:, :, 3] = np.minimum(255, frame[:, :, 3] * ALPHA_BOOST) * matte
        frame[frame[:, :, 3] == 0] = 0
    entry = pack(path.name, poses, box)
    if team:
        # There is little of them, so theirs is a smaller cut.
        colours = Image.fromarray(np.max([layer[:, :, 3] for layer in team], axis=0))
        entry["team"] = pack(path.name + "_team", team, colours.getbbox())
    return entry


def straight(image):
    """Colours as a picture keeps them, not multiplied by their alpha."""
    out = image.copy()
    out[..., :3] = np.where(image[..., 3:] > 1e-4, image[..., :3] / np.maximum(image[..., 3:], 1e-4), 0)
    return out.clip(0, 1)


def smooth(x):
    x = x.clip(0, 1)
    return x * x * (3 - 2 * x)


def rgba(r, g, b, a):
    data = np.stack(np.broadcast_arrays(r, g, b, a * 255), axis=-1)
    data = np.rint(data).clip(0, 255).astype(np.uint8)
    data[data[:, :, 3] == 0] = 0
    return Image.fromarray(data)


def plume(t):
    # Advect curls up the flue into the same crosswind as the incense.
    h, x = np.mgrid[1:0:112j, -18:46:128j]
    gust = np.sin(2 * t - 12 * h)
    x = x - 29 * h * h - h * (5 * gust + 3 * np.sin(3 * t - 17 * h))
    u = x / (2.4 + 11 * h)
    v = 24 * h - 4 * t
    rolls = np.sin(v + u + 1.5 * np.cos(1.9 * u + t - 7 * h))
    noise = rolls + 0.48 * np.sin(2 * v + 4 * u + rolls) + 0.25 * np.sin(5 * v - 8 * u + 2 * rolls)
    a = np.exp(-1.1 * (u + 0.22 * noise) ** 2) * (0.58 + 0.14 * noise)
    a *= smooth(h / 0.07) * smooth((1 - h) / 0.8) * smooth((x + 17) / 7)
    shade = 115 + 61 * h + 22 * noise - 21 * u
    return rgba(shade + 10, shade + 4, shade, a)


def hearth(t):
    y, x = np.mgrid[1:-1:56j, -1:1:56j]
    pulse = 0.68 + 0.15 * np.cos(2 * t) + 0.1 * np.sin(5 * t) + 0.06 * np.sin(9 * t)
    d = (x + 0.08 * np.sin(t * 4) * y) ** 2 + (y - pulse * 0.11) ** 2
    core = np.exp(-13 * d)
    return rgba(255, 93 + 132 * core, 20 + 80 * core, np.exp(-4 * d) * pulse)


def smelters():
    def loop(name, draw, ticks):
        return sheet(name, [draw(tau * i / ticks) for i in range(ticks)], ticks)

    smoke = loop("plume", plume, 80)
    glow = loop("hearth", hearth, 32)

    def at(effect, x, y, z, scale=1):
        size, dx, dy = ([64, 56], 14, 27.5) if effect is smoke else ([28, 28], 0, 0)
        center = [(x - y) * 32 + dx * scale, (x + y) * 16 + z * sqrt(1536) + dy * scale]
        return dict(effect, center=[round(v, 2) for v in center], size=[s * scale for s in size])

    for culture in ("_asian", "", "_mediterranean"):
        yield "smelter" + culture, [at(smoke, -0.314, 0.151, 1.87), at(glow, -0.314, -0.324, 0.21)]
        layers = []
        for x, y, s in ((-0.399, 0.333, 1), (0.372, 0.558, 0.743)):
            layers.extend((at(smoke, x, y, 1.516 * s, 0.83 * s), at(glow, x, y - 0.356 * s, 0.17 * s, 0.77 * s)))
        yield "smelter" + culture + "_ancient", layers
    yield "smelter_industrial", [at(smoke, 0.28, 0.84, 1.92, 1.18), at(glow, -0.14, -0.083, 0.13, 0.81)]
    yield (
        "smelter_modern",
        [at(smoke, -0.12, 0.86, 2.08, 0.88), at(smoke, 0.26, 0.88, 1.83, 0.67), at(glow, 0.235, -0.126, 0.55, 0.88)],
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--only", nargs="+", help="replace selected Blender clips or shared smelters in the existing catalog")
    args = parser.parse_args()
    OUTPUT.mkdir(exist_ok=True)
    names = {
        kind + culture + era
        for kind in ("market", "barracks", "stable", "lumber_mill", "farm_pigs")
        for era in ("", "_ancient")
        for culture in ("", "_asian", "_mediterranean")
    }
    names.update(
        f"market{culture}_{era}"
        for era in ("industrial", "modern")
        for culture in ("", "_asian", "_mediterranean")
    )
    names.update({"barracks_industrial", "barracks_modern", "stable_industrial"})
    names.update({"farm_pigs_industrial", "farm_pigs_modern"})
    names.update({"airfield", "airfield_modern", "airfield_modern_aerial", "anti_air_gun_pit", "anti_air_gun_pit_modern"})
    catalog = OUTPUT / "clips.json"
    if args.only:
        unknown = set(args.only) - names - {"smelters"}
        if unknown:
            parser.error("Unknown clips: " + ", ".join(sorted(unknown)))
        names = set(args.only) - {"smelters"}
    missing = sorted(name for name in names if not (args.root / name / "clip.json").exists())
    if missing:
        parser.error("Missing renders for " + ", ".join(missing))
    clips = json.loads(catalog.read_text()) if args.only else {}
    if not args.only or "smelters" in args.only:
        clips.update(smelters())
    fresh = {}
    for name in sorted(names):
        look = json.loads((args.root / name / "clip.json").read_text()).get("look", name)
        fresh.setdefault(look, []).append(bake(args.root / name))
    for look, baked in fresh.items():
        # A building may have others that are not being taken again.
        retaken = {clip["image"] for clip in baked}
        clips[look] = [c for c in clips.get(look, []) if args.only and c["image"] not in retaken] + baked
    rows = [f'  "{name}": {json.dumps(clips[name])}' for name in sorted(clips)]
    catalog.write_text("{\n" + ",\n".join(rows) + "\n}\n")
