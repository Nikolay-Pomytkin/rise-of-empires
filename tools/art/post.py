#!/usr/bin/env python3
"""Turn raw Blender renders into game-ready painterly sprites.

Usage (from the repo root, after render_all.py):
    python3 tools/art/post.py target/art/raw

Steps per asset: team tint (from the mask pass), Kuwahara paint filter,
colour grade, downsample, soft ground shadow, painted outline, crop. Citizen
frames are packed into one sheet per animation and team. Terrain tiles are
generated here from tileable noise and projected to 2:1 diamonds.

Outputs go to client/assets/sprites/** and client/assets/data/art.roe.
Requires numpy and Pillow.
"""

import json
import math
import os
import sys

import numpy as np
from PIL import Image

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
ASSETS = os.path.join(REPO, "client", "assets")

TILE_W, TILE_H = 64, 32
PX_PER_UNIT = (TILE_W / 2) / math.cos(math.radians(45))

# Player colours; index matches PlayerId order in the client.
TEAMS = {
    "blue": (0.3, 0.46, 0.78),
    "red": (0.78, 0.3, 0.24),
}

# Per-asset settings: output folder, Kuwahara radius (render pixels), ground
# shadow radius in tiles (0 = none), and ground radius in tiles. The ground
# radius covers anything baked onto the ground (dirt patches), so selection
# rings drawn under the sprite stay visible around it.
ASSETS_CFG = {
    "town_center": ("buildings", 6, 0.0, 2.0),
    "barracks": ("buildings", 6, 0.0, 1.75),
    "tree_0": ("resources", 6, 0.55, 0.45),
    "tree_1": ("resources", 6, 0.55, 0.45),
    "tree_2": ("resources", 5, 0.45, 0.42),
    "berry_bush": ("resources", 4, 0.45, 0.55),
    "gold_mine": ("resources", 4, 0.0, 1.05),
    "stone_quarry": ("resources", 4, 0.0, 1.05),
}
CITIZEN_KUWAHARA = 3
CITIZEN_SHADOW = 0.26
CITIZEN_GROUND = 0.32

# The selection ring's brightest line sits at 86% of its half-width; this
# margin puts it just outside the ground radius.
RING_MARGIN = 1.25

# Playback speed per citizen animation. One chop takes 0.5 s, the same as a
# gather trip's harvesting time at 20 ticks per second.
ANIM_FPS = {"idle": 6.0, "walk": 12.0, "gather": 16.0}

OUTLINE = np.array([0.16, 0.11, 0.08])


# -----------------------------------------------------------------------------
# Image helpers (float arrays, premultiplied RGBA in [0, 1])
# -----------------------------------------------------------------------------


def load(path, premultiply=True):
    a = np.asarray(Image.open(path).convert("RGBA"), dtype=np.float64) / 255.0
    if premultiply:
        a[..., :3] *= a[..., 3:4]
    return a


def shift(arr, dy, dx):
    """Shift an array by (dy, dx), filling with zeros instead of wrapping."""
    out = np.zeros_like(arr)
    h, w = arr.shape[:2]
    ys, yd = (slice(0, h - dy), slice(dy, h)) if dy >= 0 else (slice(-dy, h), slice(0, h + dy))
    xs, xd = (slice(0, w - dx), slice(dx, w)) if dx >= 0 else (slice(-dx, w), slice(0, w + dx))
    out[yd, xd] = arr[ys, xs]
    return out


def bleed(rgb, alpha, iterations=6):
    """Spread colour into fully transparent pixels (alpha stays 0).

    GPUs filter straight-alpha textures by blending RGB with neighbours; if
    transparent pixels are black, every sprite edge gets a dark fringe.
    """
    rgb = rgb.copy()
    known = alpha > 1e-4
    for _ in range(iterations):
        acc = np.zeros_like(rgb)
        count = np.zeros(alpha.shape)
        for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1)):
            shifted_known = shift(known, dy, dx)
            acc += shift(rgb, dy, dx) * shifted_known[..., None]
            count += shifted_known
        grow = ~known & (count > 0)
        rgb[grow] = acc[grow] / count[grow][..., None]
        known = known | grow
    return rgb


def finalize(img):
    """Premultiplied RGBA -> straight RGBA with colour bled into transparency.

    Run per frame or per tile, before packing, so colour never bleeds from
    one frame into its neighbour in the sheet.
    """
    out = img.copy()
    alpha = out[..., 3:4]
    out[..., :3] = np.where(alpha > 1e-4, out[..., :3] / np.maximum(alpha, 1e-4), 0.0)
    out[..., :3] = bleed(out[..., :3], out[..., 3])
    return out


def write_png(straight, path):
    """Write a straight-alpha RGBA array (already finalized) to a PNG."""
    img = Image.fromarray((np.clip(straight, 0, 1) * 255 + 0.5).astype(np.uint8))
    os.makedirs(os.path.dirname(path), exist_ok=True)
    img.save(path, optimize=True)


def save(img, path):
    write_png(finalize(img), path)


def luminance(rgb):
    return rgb[..., 0] * 0.299 + rgb[..., 1] * 0.587 + rgb[..., 2] * 0.114


def kuwahara(img, r):
    """Classic 4-quadrant Kuwahara filter: flat painted patches, sharp edges."""
    if r <= 0:
        return img
    h, w, c = img.shape
    lum = luminance(img[..., :3])
    data = np.concatenate([img, lum[..., None], (lum**2)[..., None]], axis=2)
    pad = np.pad(data, ((r, r), (r, r), (0, 0)), mode="edge")
    integral = np.zeros((pad.shape[0] + 1, pad.shape[1] + 1, pad.shape[2]))
    integral[1:, 1:] = pad.cumsum(0).cumsum(1)
    n = (r + 1) ** 2
    best_var = np.full((h, w), np.inf)
    out = np.zeros_like(img)
    for dy in (0, r):
        for dx in (0, r):
            y0, x0 = dy, dx
            y1, x1 = y0 + r + 1, x0 + r + 1
            s = (
                integral[y1 : y1 + h, x1 : x1 + w]
                - integral[y0 : y0 + h, x1 : x1 + w]
                - integral[y1 : y1 + h, x0 : x0 + w]
                + integral[y0 : y0 + h, x0 : x0 + w]
            ) / n
            var = s[..., c + 1] - s[..., c] ** 2
            better = var < best_var
            best_var = np.where(better, var, best_var)
            out = np.where(better[..., None], s[..., :c], out)
    return out


def grade(img, saturation=1.15, warmth=0.03):
    """Lift saturation and push highlights warm, shadows cool."""
    rgb = img[..., :3]
    alpha = img[..., 3:4]
    straight = np.where(alpha > 1e-4, rgb / np.maximum(alpha, 1e-4), 0)
    lum = luminance(straight)[..., None]
    straight = lum + (straight - lum) * saturation
    straight[..., 0] += warmth * lum[..., 0]
    straight[..., 2] -= warmth * lum[..., 0] * 0.5
    straight[..., 2] += warmth * (1 - lum[..., 0]) * 0.6
    out = img.copy()
    out[..., :3] = np.clip(straight, 0, 1) * alpha
    return out


def tint(img, mask, color):
    """Recolour team parts: keep their painted shading, swap the hue."""
    m = mask[..., None]
    alpha = img[..., 3:4]
    straight = np.where(alpha > 1e-4, img[..., :3] / np.maximum(alpha, 1e-4), 0)
    lum = luminance(straight)[..., None]
    # Spread the neutral grey's shading (about 0.45..0.85) around the team
    # colour so folds and shadows survive the recolour.
    shade = np.clip((lum - 0.62) * 1.6 + 1.0, 0.35, 1.3)
    tinted = np.clip(np.array(color) * shade, 0, 1)
    out = img.copy()
    out[..., :3] = (straight * (1 - m) + tinted * m) * alpha
    return out


def downsample(img, factor):
    if factor == 1:
        return img
    h, w = img.shape[0] // factor, img.shape[1] // factor
    return img[: h * factor, : w * factor].reshape(h, factor, w, factor, 4).mean(axis=(1, 3))


def over(top, bottom):
    a = top[..., 3:4]
    return top + bottom * (1 - a)


def dilate(alpha, radius=1):
    out = alpha.copy()
    for dy in range(-radius, radius + 1):
        for dx in range(-radius, radius + 1):
            out = np.maximum(out, shift(alpha, dy, dx))
    return out


def outline(img, strength=0.55):
    alpha = img[..., 3]
    ring = np.clip(dilate(alpha) - alpha, 0, 1) * strength
    under = np.zeros_like(img)
    under[..., :3] = OUTLINE * ring[..., None]
    under[..., 3] = ring
    return over(img, under)


def shadow(shape, anchor, radius_tiles, density, alpha=0.32):
    """Soft iso ellipse under the anchor (anchor measured from the bottom)."""
    h, w = shape[:2]
    rx = radius_tiles * PX_PER_UNIT * density
    ry = rx * 0.5
    ys, xs = np.mgrid[0:h, 0:w]
    cx, cy = anchor[0], h - anchor[1]
    d = ((xs + 0.5 - cx) / rx) ** 2 + ((ys + 0.5 - cy) / ry) ** 2
    a = np.clip(1.15 - d, 0, 1) ** 1.6 * alpha
    out = np.zeros((h, w, 4))
    out[..., :3] = np.array([0.08, 0.07, 0.1]) * a[..., None]
    out[..., 3] = a
    return out


def alpha_bbox(alpha, threshold=0.01):
    ys, xs = np.nonzero(alpha > threshold)
    return xs.min(), ys.min(), xs.max() + 1, ys.max() + 1


# -----------------------------------------------------------------------------
# Pipeline
# -----------------------------------------------------------------------------


def process(raw_dir, stem, ss, density, radius, shadow_r, anchor, team):
    """Filter one render. Returns {team_name or None: image} at final scale."""
    color = load(os.path.join(raw_dir, stem + ".png"))
    variants = {}
    if team:
        # Straight (not premultiplied) so edge pixels keep their full team weight.
        mask = load(os.path.join(raw_dir, stem + "_mask.png"), premultiply=False)[..., 0]
        for name, rgb in TEAMS.items():
            variants[name] = tint(color, mask, rgb)
    else:
        variants[None] = color

    out = {}
    for name, img in variants.items():
        img = grade(kuwahara(img, radius))
        img = downsample(img, ss)
        if shadow_r > 0:
            img = over(img, shadow(img.shape, anchor, shadow_r, density))
        out[name] = outline(img)
    return out


def crop(images, anchor, margin=2):
    """Crop a set of same-size frames to their shared alpha bounds."""
    union = np.zeros(next(iter(images)).shape[:2])
    for img in images:
        union = np.maximum(union, img[..., 3])
    x0, y0, x1, y1 = alpha_bbox(union)
    h, w = union.shape
    x0, y0 = max(0, x0 - margin), max(0, y0 - margin)
    x1, y1 = min(w, x1 + margin), min(h, y1 + margin)
    new_anchor = (round(anchor[0] - x0, 2), round(anchor[1] - (h - y1), 2))
    return (x0, y0, x1, y1), new_anchor


def ron_str(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    raw = os.path.abspath(sys.argv[1])
    with open(os.path.join(raw, "meta.json")) as f:
        meta = json.load(f)
    ss = meta["_config"]["supersample"]
    density = meta["_config"]["density"]
    manifest_sprites = []

    for name, (folder, radius, shadow_r, ground) in ASSETS_CFG.items():
        info = meta[name]
        images = process(raw, name, ss, density, radius, shadow_r, info["anchor"], info["team"])
        box, anchor = crop(list(images.values()), info["anchor"])
        for team, img in images.items():
            suffix = f"_{team}" if team else ""
            save(img[box[1] : box[3], box[0] : box[2]], os.path.join(ASSETS, "sprites", folder, f"{name}{suffix}.png"))
        path = f"sprites/{folder}/{name}" + ("_{team}" if info["team"] else "") + ".png"
        size = (box[2] - box[0], box[3] - box[1])
        manifest_sprites.append((name, path, size, anchor, ring_width(ground, density)))
        print(f"[post] {name}: {size[0]}x{size[1]}")

    manifest_sprites.append(selection_ring(density))
    citizen = citizen_sheets(raw, meta["citizen"], ss, density)
    terrain = terrain_atlas(density)

    write_manifest(density, manifest_sprites, citizen, terrain)


def citizen_sheets(raw, info, ss, density):
    frames = {}  # (anim, dir, frame) -> {team: img}
    for anim, count in info["animations"].items():
        for d in range(info["directions"]):
            for f in range(count):
                stem = os.path.join("citizen", f"{anim}_{d}_{f}")
                frames[(anim, d, f)] = process(raw, stem, ss, density, CITIZEN_KUWAHARA, CITIZEN_SHADOW, info["anchor"], True)
    all_imgs = [img for per_team in frames.values() for img in per_team.values()]
    box, anchor = crop(all_imgs, info["anchor"])
    fw, fh = box[2] - box[0], box[3] - box[1]
    for anim, count in info["animations"].items():
        for team in TEAMS:
            sheet = np.zeros((fh * info["directions"], fw * count, 4))
            for d in range(info["directions"]):
                for f in range(count):
                    img = frames[(anim, d, f)][team][box[1] : box[3], box[0] : box[2]]
                    sheet[d * fh : (d + 1) * fh, f * fw : (f + 1) * fw] = finalize(img)
            write_png(sheet, os.path.join(ASSETS, "sprites", "units", f"citizen_{anim}_{team}.png"))
    print(f"[post] citizen: frame {fw}x{fh}")
    return {
        "frame": (fw, fh),
        "anchor": anchor,
        "footprint": ring_width(CITIZEN_GROUND, density),
        "directions": info["directions"],
        "animations": info["animations"],
    }


def ring_width(ground_tiles, density):
    """Selection ring width in texture pixels for a ground radius in tiles."""
    return 2 * ground_tiles * PX_PER_UNIT * density * RING_MARGIN


def selection_ring(density):
    """White 2:1 ground ellipse ring with a soft painted edge; tinted in-game."""
    w, h = 64 * density, 32 * density
    ys, xs = np.mgrid[0:h, 0:w]
    d = np.sqrt(((xs + 0.5 - w / 2) / (w / 2 - 2)) ** 2 + ((ys + 0.5 - h / 2) / (h / 2 - 2)) ** 2)
    a = np.clip(1 - np.abs(d - 0.86) / 0.11, 0, 1) ** 1.3
    img = np.zeros((h, w, 4))
    img[..., :3] = a[..., None]
    img[..., 3] = a
    save(img, os.path.join(ASSETS, "sprites", "ui", "selection_ring.png"))
    return ("selection_ring", "sprites/ui/selection_ring.png", (w, h), (w / 2, h / 2), float(w))


# -----------------------------------------------------------------------------
# Terrain
# -----------------------------------------------------------------------------

TERRAIN_TILES = 12  # atlas is TERRAIN_TILES x TERRAIN_TILES; repeats every 12 tiles
TEXELS_PER_TILE = 80


def tileable_noise(n, beta, rng):
    """Periodic fractal noise via spectral synthesis (wraps seamlessly)."""
    white = rng.standard_normal((n, n))
    freq = np.fft.fftfreq(n)
    k = np.sqrt(freq[None, :] ** 2 + freq[:, None] ** 2)
    k[0, 0] = 1.0
    spectrum = np.fft.fft2(white) / k**beta
    spectrum[0, 0] = 0
    field = np.real(np.fft.ifft2(spectrum))
    field -= field.min()
    return field / field.max()


def stroke_noise(n, rng, angle, length=9):
    """Noise smeared along one direction, like short brush strokes."""
    base = tileable_noise(n, 0.9, rng)
    dx, dy = math.cos(angle), math.sin(angle)
    acc = np.zeros_like(base)
    for i in range(-length, length + 1):
        acc += np.roll(np.roll(base, int(round(i * dy)), 0), int(round(i * dx)), 1)
    acc -= acc.min()
    return acc / acc.max()


def palette_map(v, stops):
    """Map v in [0, 1] through colour stops [(pos, (r, g, b)), ...]."""
    out = np.zeros(v.shape + (3,))
    for (p0, c0), (p1, c1) in zip(stops, stops[1:]):
        t = np.clip((v - p0) / (p1 - p0), 0, 1)[..., None]
        sel = ((v >= p0) & (v <= p1))[..., None]
        out = np.where(sel, np.array(c0) * (1 - t) + np.array(c1) * t, out)
    return out


def grass_texture(rng):
    n = TERRAIN_TILES * TEXELS_PER_TILE
    big = tileable_noise(n, 2.4, rng)
    mid = tileable_noise(n, 1.6, rng)
    strokes = stroke_noise(n, rng, math.radians(-30))
    v = np.clip(0.55 * big + 0.3 * mid + 0.25 * strokes - 0.05, 0, 1)
    rgb = palette_map(
        v,
        [
            (0.0, (0.19, 0.33, 0.15)),
            (0.35, (0.27, 0.45, 0.19)),
            (0.6, (0.38, 0.56, 0.23)),
            (0.8, (0.5, 0.62, 0.28)),
            (1.0, (0.63, 0.66, 0.36)),
        ],
    )
    # Sparse wildflowers and dry patches, placed on the periodic grid.
    dry = tileable_noise(n, 2.0, rng)
    rgb = np.where((dry > 0.78)[..., None], rgb * 0.75 + np.array([0.55, 0.48, 0.3]) * 0.25, rgb)
    for color, count in (((0.95, 0.9, 0.55), 220), ((0.92, 0.92, 0.95), 140), ((0.78, 0.5, 0.75), 60)):
        ys = rng.integers(0, n, count)
        xs = rng.integers(0, n, count)
        for y, x in zip(ys, xs):
            for oy, ox in ((0, 0), (1, 0), (0, 1)):
                rgb[(y + oy) % n, (x + ox) % n] = color
    img = np.concatenate([rgb, np.ones((n, n, 1))], axis=2)
    # Paint filter, applied with wrap-around so the texture stays seamless.
    tiled = np.tile(img, (3, 3, 1))
    painted = kuwahara(tiled, 3)[n : 2 * n, n : 2 * n]
    return grade(painted, saturation=1.08)


def terrain_atlas(density):
    rng = np.random.default_rng(20261130)
    tex = grass_texture(rng)
    n = tex.shape[0]
    T = TEXELS_PER_TILE
    tw, th = TILE_W * density, TILE_H * density
    # Each diamond is drawn slightly oversized, with padding around it in the
    # atlas. Neighbouring tiles overlap by a few texels of identical texture, so
    # bilinear filtering at a tile's edge happens underneath its neighbour.
    bleed = 4
    cell_w, cell_h = tw + 2 * bleed, th + 2 * bleed
    atlas = np.zeros((cell_h * TERRAIN_TILES, cell_w * TERRAIN_TILES, 4))

    ys, xs = np.mgrid[0:cell_h, 0:cell_w]
    sx = xs + 0.5 - cell_w / 2
    sy = -(ys + 0.5 - cell_h / 2)
    half_x = TILE_W / 2 * density
    half_y = TILE_H / 2 * density
    gx = (sx / half_x + sy / half_y) / 2
    gz = (sy / half_y - sx / half_x) / 2
    overlap = 3.0 / tw  # in tiles, about 3 texels along each edge
    inside = (np.abs(gx) <= 0.5 + overlap) & (np.abs(gz) <= 0.5 + overlap)

    for i in range(TERRAIN_TILES):  # grid x
        for j in range(TERRAIN_TILES):  # grid z
            u = ((i + gx + 0.5) * T) % n
            v = ((j + gz + 0.5) * T) % n
            u0, v0 = np.floor(u).astype(int), np.floor(v).astype(int)
            fu, fv = (u - u0)[..., None], (v - v0)[..., None]
            u1, v1 = (u0 + 1) % n, (v0 + 1) % n
            sample = (
                tex[v0, u0] * (1 - fu) * (1 - fv)
                + tex[v0, u1] * fu * (1 - fv)
                + tex[v1, u0] * (1 - fu) * fv
                + tex[v1, u1] * fu * fv
            )
            # Outside the diamond only alpha drops to 0; RGB keeps the real
            # continuous texture, which is the ideal colour bleed for filtering.
            sample[..., 3] = np.where(inside, sample[..., 3], 0.0)
            # Atlas row = grid z, column = grid x.
            atlas[j * cell_h : (j + 1) * cell_h, i * cell_w : (i + 1) * cell_w] = sample
    write_png(atlas, os.path.join(ASSETS, "sprites", "terrain", "grass.png"))
    print(f"[post] terrain: {TERRAIN_TILES}x{TERRAIN_TILES} tiles, cell {cell_w}x{cell_h}")
    return {"cell": (cell_w, cell_h), "tiles": TERRAIN_TILES}


def write_manifest(density, sprites, citizen, terrain):
    lines = [
        "// Generated by tools/art/post.py. Do not edit by hand.",
        "// Sizes and anchors are in texture pixels; divide by `density` for world pixels.",
        "// Anchors are measured from the left and from the bottom of the image.",
        "(",
        f"    density: {density:.1f},",
        f"    teams: [{', '.join(ron_str(t) for t in TEAMS)}],",
        "    sprites: {",
    ]
    for name, path, size, anchor, footprint in sprites:
        lines.append(
            f"        {ron_str(name)}: (path: {ron_str(path)}, size: ({size[0]}, {size[1]}), "
            f"anchor: ({anchor[0]:.2f}, {anchor[1]:.2f}), footprint: {footprint:.1f}),"
        )
    lines += [
        "    },",
        "    citizen: (",
        '        sheet: "sprites/units/citizen_{anim}_{team}.png",',
        f"        frame: ({citizen['frame'][0]}, {citizen['frame'][1]}),",
        f"        anchor: ({citizen['anchor'][0]:.2f}, {citizen['anchor'][1]:.2f}),",
        f"        footprint: {citizen['footprint']:.1f},",
        f"        directions: {citizen['directions']},",
        "        animations: {",
    ]
    for anim, count in citizen["animations"].items():
        lines.append(f"            {ron_str(anim)}: (frames: {count}, fps: {ANIM_FPS.get(anim, 10.0):.1f}),")
    lines += [
        "        },",
        "    ),",
        "    terrain: (",
        '        path: "sprites/terrain/grass.png",',
        f"        cell: ({terrain['cell'][0]}, {terrain['cell'][1]}),",
        f"        tiles: {terrain['tiles']},",
        "    ),",
        ")",
        "",
    ]
    path = os.path.join(ASSETS, "data", "art.roe")
    with open(path, "w") as f:
        f.write("\n".join(lines))
    print(f"[post] wrote {os.path.relpath(path, REPO)}")


if __name__ == "__main__":
    main()
