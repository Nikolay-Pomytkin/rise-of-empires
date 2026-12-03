#!/usr/bin/env python3
"""Compose a small test scene from the generated assets, without the game.

Usage (from the repo root, after post.py):
    python3 tools/art/preview.py [out.png]

Reads client/assets/data/art.roe, lays terrain tiles and sprites on the 2:1
grid the client uses, and writes target/art/preview_scene.png by default.
"""

import os
import re
import sys

import numpy as np
from PIL import Image

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
ASSETS = os.path.join(REPO, "client", "assets")


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(REPO, "target", "art", "preview_scene.png")
    with open(os.path.join(ASSETS, "data", "art.roe")) as f:
        manifest = f.read()
    density = float(re.search(r"density: ([\d.]+)", manifest).group(1))

    # Team colours, as the game tints the `team` layer (shading over 1.3).
    teams = {"blue": (92, 146, 240), "red": (232, 88, 70)}

    def compose(path, team):
        """Load `path`; for layered art, the base with the team layer
        tinted in `team`'s colour over it, as the game draws it."""
        if "{layer}" not in path:
            return Image.open(os.path.join(ASSETS, path)).convert("RGBA")
        base = Image.open(os.path.join(ASSETS, path.replace("{layer}", "base"))).convert("RGBA")
        layer = np.asarray(Image.open(os.path.join(ASSETS, path.replace("{layer}", "team"))).convert("RGBA")).astype(float)
        tint = np.array(teams[team]) / 255.0 * 1.3
        layer[..., :3] = np.clip(layer[..., :3] * tint, 0, 255)
        base.alpha_composite(Image.fromarray(layer.astype(np.uint8)))
        return base

    def sprite(name, team="blue"):
        m = re.search(r'"%s": \(path: "([^"]+)", size: \(\d+, \d+\), anchor: \(([\d.]+), ([\d.]+)\)' % name, manifest)
        return compose(m.group(1), team), float(m.group(2)), float(m.group(3))

    cm = re.search(r"frame: \((\d+), (\d+)\),\s*anchor: \(([\d.]+), ([\d.]+)\)", manifest)  # citizen sheet
    fw, fh, cax, cay = int(cm.group(1)), int(cm.group(2)), float(cm.group(3)), float(cm.group(4))
    tiles = int(re.search(r"tiles: (\d+)", manifest).group(1))
    grass = np.asarray(Image.open(os.path.join(ASSETS, "sprites", "terrain", "grass.png")).convert("RGBA"))

    width, height = 1800, 1250
    scene = Image.new("RGBA", (width, height), (12, 20, 28, 255))
    cx, cy = width // 2, height // 2 + 135

    def to_screen(x, z):
        return cx + (x - z) * 32 * density, cy - (x + z) * 16 * density

    # The grass texture repeats every `tiles` tiles in grid space; map each
    # scene pixel back to the grid and sample it, as the game's mesh does.
    ys, xs = np.mgrid[0:height, 0:width]
    a = (xs + 0.5 - cx) / (32 * density)
    b = (cy - ys - 0.5) / (16 * density)
    gx, gz = (a + b) / 2, (b - a) / 2
    n = grass.shape[0]
    u = ((gx / tiles) * n).astype(int) % n
    v = ((gz / tiles) * n).astype(int) % n
    inside = (np.abs(gx) <= 9.5) & (np.abs(gz) <= 9.5)
    ground = np.where(inside[..., None], grass[v, u], np.array(scene)).astype(np.uint8)
    scene = Image.fromarray(ground)

    items = [
        ("town_center", "blue", 0, 0),
        ("barracks", "red", -1, 4.5),
        ("tree_0", None, 4, -1),
        ("tree_1", None, 4.6, -0.2),
        ("tree_2", None, 5.2, -1.2),
        ("tree_0", None, 3.8, 0.8),
        ("farm", "blue", -3, -2),
        ("mine", "blue", 1, -4.5),
        ("mountain_0", None, -4.5, 1),
        ("mountain_1", None, -5.5, 2.5),
    ]
    citizens = [
        ("walk", "blue", 0, 2, 1.8, -1.8),
        ("walk", "blue", 1, 4, 2.2, -1.2),
        ("walk", "blue", 2, 6, 2.6, -0.6),
        ("walk", "blue", 4, 1, -1.8, -1.6),
        ("idle", "blue", 6, 0, -2.4, -1.0),
        ("gather", "red", 5, 5, 0.6, -2.4),
        ("gather", "red", 7, 3, 3.2, 0.2),
        ("walk", "red", 3, 6, -0.5, -2.8),
    ]
    def unit_frame(name, anim, team, d, f):
        """One frame of another unit's sheet (`units` in the manifest),
        scaled to the scene's density, and its anchor."""
        block = re.search(r'"%s": \(\s*sheet: "([^"]+)".*?frame: \((\d+), (\d+)\),(?:\s*density: Some\(([\d.]+)\),)?\s*anchor: \(([\d.]+), ([\d.]+)\)' % name, manifest, re.S)
        if block is None:
            return None
        path, w, h = block.group(1), int(block.group(2)), int(block.group(3))
        k = density / float(block.group(4)) if block.group(4) else 1.0
        img = compose(path.replace("{anim}", anim), team).crop((f * w, d * h, (f + 1) * w, (d + 1) * h))
        if k != 1.0:
            img = img.resize((round(w * k), round(h * k)), Image.LANCZOS)
        return img, float(block.group(5)) * k, float(block.group(6)) * k

    # Soldiers in front of the barracks, and the stable beside it.
    if '"stable":' in manifest:
        items.append(("stable", "red", 2.6, 6.4))
    units = [
        ("infantry", "attack", "red", 7, 4, -0.2, 2.6),
        ("infantry", "idle", "red", 6, 0, 0.6, 2.9),
        ("archer", "attack", "red", 6, 4, -1.2, 2.4),
        ("archer", "walk", "blue", 2, 3, 2.4, 1.8),
        ("cavalry", "walk", "blue", 1, 2, 2.8, 3.4),
        ("cavalry", "attack", "red", 5, 4, -2.4, 2.0),
        ("mounted_archer", "idle", "red", 6, 0, -3.2, 3.0),
        ("mounted_archer", "attack", "blue", 3, 4, 2.8, -2.2),
    ]
    drawables = [(x + z, "sprite", item) for item in items for x, z in [item[2:]]]
    drawables += [(c[4] + c[5], "citizen", c) for c in citizens]
    drawables += [(u[5] + u[6], "unit", u) for u in units if f'"{u[0]}": (' in manifest]
    for _, kind, item in sorted(drawables, key=lambda d: -d[0]):
        if kind == "sprite":
            name, team, x, z = item
            img, ax, ay = sprite(name, team or "blue")
        elif kind == "unit":
            name, anim, team, d, f, x, z = item
            img, ax, ay = unit_frame(name, anim, team, d, f)
        else:
            anim, team, d, f, x, z = item
            sheet = compose(f"sprites/units/citizen_{anim}_{{layer}}.png", team)
            img = sheet.crop((f * fw, d * fh, (f + 1) * fw, (d + 1) * fh))
            ax, ay = cax, cay
        sx, sy = to_screen(x, z)
        scene.alpha_composite(img, (int(sx - ax), int(sy - (img.height - ay))))

    os.makedirs(os.path.dirname(out), exist_ok=True)
    scene.crop((150, 80, width - 150, height - 60)).save(out)
    print(f"[preview] wrote {os.path.relpath(out, REPO)}")


if __name__ == "__main__":
    main()
