"""Render every asset to raw supersampled PNGs plus team masks.

Usage (from the repo root):
    blender -b --factory-startup -P tools/art/blender/render_all.py -- <out_dir> [name ...]

Writes <out_dir>/<name>.png (+ _mask.png for team-coloured assets), citizen
animation frames under <out_dir>/citizen/, and <out_dir>/meta.json. Then run
tools/art/post.py to filter, tint, and pack them into client/assets.
"""

import json
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import kit  # noqa: E402
import models  # noqa: E402

SUPERSAMPLE = 2  # rendered at 2x the final size; post.py filters and downsamples
DENSITY = 2  # final texture pixels per world pixel (sprites stay sharp when zoomed in)

# name -> (builder, world bounds lo, hi, has team colour)
STATIC = {
    "town_center": (models.town_center, (-2.1, -2.1, 0), (2.1, 2.1, 4.45), True),
    "barracks": (models.barracks, (-1.9, -1.45, 0), (1.9, 1.45, 2.3), True),
    "tree_0": (lambda: models.tree(0), (-0.8, -0.8, 0), (0.8, 0.8, 2.6), False),
    "tree_1": (lambda: models.tree(1), (-0.8, -0.8, 0), (0.8, 0.8, 2.6), False),
    "tree_2": (lambda: models.tree(2), (-0.8, -0.8, 0), (0.8, 0.8, 2.6), False),
    "berry_bush": (models.berry_bush, (-0.7, -0.7, 0), (0.7, 0.7, 0.8), False),
    "gold_mine": (models.gold_mine, (-1.15, -1.1, 0), (1.15, 1.1, 1.0), False),
    "stone_quarry": (models.stone_quarry, (-1.15, -1.1, 0), (1.15, 1.1, 1.0), False),
}

# Citizen animations: name -> frame count
CITIZEN_ANIMS = {"idle": 6, "walk": 8, "gather": 8}
CITIZEN_BOUNDS = ((-1.0, -1.0, 0.0), (1.0, 1.0, 1.85))


def render_static(out, name, meta):
    builder, lo, hi, team = STATIC[name]
    scene = kit.reset_scene()
    builder()
    anchor, size = kit.frame_bounds(scene, lo, hi, SUPERSAMPLE, DENSITY)
    kit.render_to(os.path.join(out, f"{name}.png"))
    if team:
        kit.render_mask_to(os.path.join(out, f"{name}_mask.png"))
    meta[name] = {"anchor": anchor, "size": size, "team": team}


def render_citizen(out, meta):
    scene = kit.reset_scene()
    rig = models.Citizen()
    anchor, size = kit.frame_bounds(scene, *CITIZEN_BOUNDS, SUPERSAMPLE, DENSITY)
    scene.eevee.taa_render_samples = 16
    frames_dir = os.path.join(out, "citizen")
    os.makedirs(frames_dir, exist_ok=True)
    for anim, count in CITIZEN_ANIMS.items():
        for direction in range(8):
            rig.face(direction)
            for frame in range(count):
                rig.pose(anim, frame / count)
                stem = os.path.join(frames_dir, f"{anim}_{direction}_{frame}")
                kit.render_to(stem + ".png")
                kit.render_mask_to(stem + "_mask.png")
    meta["citizen"] = {
        "anchor": anchor,
        "size": size,
        "team": True,
        "directions": 8,
        "animations": CITIZEN_ANIMS,
    }


def main():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    if not argv:
        sys.exit("usage: blender -b -P render_all.py -- <out_dir> [name ...]")
    out, only = os.path.abspath(argv[0]), set(argv[1:])
    os.makedirs(out, exist_ok=True)
    meta_path = os.path.join(out, "meta.json")
    meta = {}
    if os.path.exists(meta_path):
        with open(meta_path) as f:
            meta = json.load(f)
    meta["_config"] = {"supersample": SUPERSAMPLE, "density": DENSITY}

    for name in STATIC:
        if not only or name in only:
            started = time.time()
            render_static(out, name, meta)
            print(f"[art] {name}: {time.time() - started:.1f}s", flush=True)
    if not only or "citizen" in only:
        started = time.time()
        render_citizen(out, meta)
        print(f"[art] citizen: {time.time() - started:.1f}s", flush=True)

    with open(meta_path, "w") as f:
        json.dump(meta, f, indent=2, sort_keys=True)


main()
