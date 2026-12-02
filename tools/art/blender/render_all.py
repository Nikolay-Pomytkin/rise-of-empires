"""Render every asset to raw supersampled PNGs plus team masks.

Usage (from the repo root):
    blender -b --factory-startup -P tools/art/blender/render_all.py -- <out_dir> [name ...]

Writes <out_dir>/<name>.png (+ _mask.png for team-coloured assets), citizen
animation frames under <out_dir>/citizen/, HUD portraits under
<out_dir>/portrait/, and <out_dir>/meta.json. Pass `portraits` as a name to
render only the portraits, `leaders` for only the leader portraits, or
`portrait:<name>` for one portrait (e.g. `portrait:granary_asian`). Then run
tools/art/post.py to filter, tint, and pack them into client/assets.
"""

import json
import math
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import kit  # noqa: E402
import leaders  # noqa: E402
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
    "stone_quarry": (models.stone_quarry, (-1.15, -1.1, 0), (1.15, 1.1, 1.0), False),
    # Mountain peaks: 2x2-tile resource nodes, clustered into ranges.
    "mountain_0": (lambda: models.mountain(0), (-1.25, -1.25, 0), (1.25, 1.25, 3.85), False),
    "mountain_1": (lambda: models.mountain(1), (-1.25, -1.25, 0), (1.25, 1.25, 3.85), False),
    "mountain_2": (lambda: models.mountain(2), (-1.25, -1.25, 0), (1.25, 1.25, 3.85), False),
    "farm": (models.farm, (-1.1, -1.1, 0), (1.1, 1.1, 0.95), True),
    "lumber_camp": (models.lumber_camp, (-1.1, -1.1, 0), (1.1, 1.1, 1.2), True),
    "mine": (models.mine, (-1.1, -1.1, 0), (1.1, 1.1, 1.25), True),
    "library": (models.library, (-1.6, -1.6, 0), (1.6, 1.6, 2.5), True),
    "granary": (models.granary, (-1.1, -1.1, 0), (1.1, 1.1, 1.45), True),
    "lumber_mill": (models.lumber_mill, (-1.1, -1.1, 0), (1.1, 1.1, 1.3), True),
    "smelter": (models.smelter, (-1.1, -1.1, 0), (1.1, 1.1, 1.55), True),
    "scaffold_2": (lambda: models.scaffold(2), (-1.25, -1.25, 0), (1.1, 1.1, 1.35), False),
    "scaffold_3": (lambda: models.scaffold(3), (-1.75, -1.75, 0), (1.6, 1.6, 1.95), False),
    "scaffold_4": (lambda: models.scaffold(4), (-2.25, -2.25, 0), (2.1, 2.1, 2.55), False),
}

# Cultures. European art uses the plain names above; the others add a suffix:
# town_center_mediterranean, citizen_asian, ...
CULTURES = ("mediterranean", "asian")
CULTURE_BUILDINGS = (
    "town_center",
    "barracks",
    "farm",
    "lumber_camp",
    "mine",
    "library",
    "granary",
    "lumber_mill",
    "smelter",
)
for _culture in CULTURES:
    for _building, _top in (
        ("town_center", 3.6),
        ("barracks", 2.2),
        ("farm", 1.1),
        ("lumber_camp", 1.2),
        ("mine", 1.6),
        ("library", 2.9),
        ("granary", 1.45),
        ("lumber_mill", 1.3),
        ("smelter", 1.6),
    ):
        _, _lo, _hi, _team = STATIC[_building]
        STATIC[f"{_building}_{_culture}"] = (
            getattr(models, f"{_building}_{_culture}"),
            _lo,
            (_hi[0], _hi[1], _top),
            _team,
        )

# Citizen animations: name -> frame count
CITIZEN_ANIMS = {"idle": 6, "walk": 8, "gather": 8}
CITIZEN_BOUNDS = ((-1.0, -1.0, 0.0), (1.0, 1.0, 1.85))
# Map citizens are drawn at this size relative to the model (portraits use the
# full-size model). post.py shrinks their selection ring and shadow to match.
CITIZEN_SCALE = 0.85

# HUD portraits: square close-ups at PORTRAIT_PX final pixels.
PORTRAIT_PX = 128
PORTRAIT_AZIMUTH = 225.0  # the game camera's side, so lighting matches the map


def _citizen_bust(culture="european"):
    """The map citizen, with a face added. At sprite size the hair cap reads
    fine, but up close it hides the face, so the bust pulls it back and adds
    eyes, brows and a mouth."""
    m = models.M()
    rig = models.Citizen(culture)
    for obj in rig.body.children:
        if obj.active_material is m["hair"]:
            obj.location.x -= 0.045
            obj.location.z += 0.01
    for side in (-1, 1):
        kit.sphere(0.014, (0.1, 0.042 * side, 1.145), m["window"], parent=rig.body)  # eye
        kit.box((0.012, 0.04, 0.012), (0.105, 0.044 * side, 1.172), m["hair"], parent=rig.body)  # brow
    kit.box((0.01, 0.045, 0.01), (0.108, 0.0, 1.085), m["leather"], parent=rig.body)  # mouth
    rig.root.rotation_euler = (0, 0, math.radians(200))  # three-quarter view, facing the camera
    rig.pose("idle", 0.0)


# name -> (builder, look-at target, framed size in tiles, camera elevation in degrees, team colour)
PORTRAITS = {
    "citizen": (_citizen_bust, (0, 0, 1.0), 0.72, 6, True),
    "town_center": (models.town_center, (0, 0, 1.75), 5.6, 20, True),
    "barracks": (models.barracks, (0, 0, 0.95), 4.4, 20, True),
    "tree": (lambda: models.tree(0), (0, 0, 1.3), 2.9, 12, False),
    "farm": (models.farm, (0, 0, 0.25), 2.5, 32, True),
    "lumber_camp": (models.lumber_camp, (0, 0, 0.45), 2.4, 22, True),
    "mine": (models.mine, (0, 0, 0.45), 2.4, 22, True),
    "library": (models.library, (0, 0, 1.05), 3.6, 20, True),
    "granary": (models.granary, (0, 0, 0.55), 2.4, 22, True),
    "lumber_mill": (models.lumber_mill, (0, 0, 0.5), 2.4, 22, True),
    "smelter": (models.smelter, (0, 0, 0.6), 2.4, 22, True),
    "stone_quarry": (models.stone_quarry, (0, 0, 0.42), 2.4, 22, False),
    "mountain": (lambda: models.mountain(0), (0, 0, 1.9), 4.9, 12, False),
}
# Culture variants of the building and citizen portraits.
for _culture in CULTURES:
    PORTRAITS[f"citizen_{_culture}"] = (
        lambda c=_culture: _citizen_bust(c),
        *PORTRAITS["citizen"][1:],
    )
    for _building in CULTURE_BUILDINGS:
        _, _target, _size, _elevation, _team = PORTRAITS[_building]
        _builder = getattr(models, f"{_building}_{_culture}")
        # Asian roofs stand taller: frame a little more.
        _grow = 1.15 if _culture == "asian" and _building in ("town_center", "library") else 1.0
        PORTRAITS[f"{_building}_{_culture}"] = (
            _builder,
            (_target[0], _target[1], _target[2] * _grow),
            _size * _grow,
            _elevation,
            _team,
        )

# One bust per leader in assets/data/empires/*.roe (see leaders.py).
for _leader in leaders.LEADERS:
    _z, _size = leaders.framing(_leader)
    PORTRAITS[f"leader_{_leader}"] = (lambda lid=_leader: leaders.bust(lid), (0, 0, _z), _size, 6, False)


def render_static(out, name, meta):
    builder, lo, hi, team = STATIC[name]
    scene = kit.reset_scene()
    builder()
    anchor, size = kit.frame_bounds(scene, lo, hi, SUPERSAMPLE, DENSITY)
    kit.render_to(os.path.join(out, f"{name}.png"))
    if team:
        kit.render_mask_to(os.path.join(out, f"{name}_mask.png"))
    meta[name] = {"anchor": anchor, "size": size, "team": team}


def render_citizen(out, meta, culture="european"):
    key = "citizen" if culture == "european" else f"citizen_{culture}"
    scene = kit.reset_scene()
    rig = models.Citizen(culture)
    rig.root.scale = (CITIZEN_SCALE,) * 3
    anchor, size = kit.frame_bounds(scene, *CITIZEN_BOUNDS, SUPERSAMPLE, DENSITY)
    scene.eevee.taa_render_samples = 16
    frames_dir = os.path.join(out, key)
    os.makedirs(frames_dir, exist_ok=True)
    for anim, count in CITIZEN_ANIMS.items():
        for direction in range(8):
            rig.face(direction)
            for frame in range(count):
                rig.pose(anim, frame / count)
                stem = os.path.join(frames_dir, f"{anim}_{direction}_{frame}")
                kit.render_to(stem + ".png")
                kit.render_mask_to(stem + "_mask.png")
    meta[key] = {
        "anchor": anchor,
        "size": size,
        "team": True,
        "directions": 8,
        "animations": CITIZEN_ANIMS,
        "scale": CITIZEN_SCALE,
    }


def render_portraits(out, meta, names=None):
    folder = os.path.join(out, "portrait")
    os.makedirs(folder, exist_ok=True)
    # Merge with portraits rendered earlier, so a partial run keeps the rest.
    # Drop portraits whose subject no longer exists (removed leaders).
    info = {k: v for k, v in meta.get("portraits", {}).get("subjects", {}).items() if k in PORTRAITS}
    for name, (builder, target, size, elevation, team) in PORTRAITS.items():
        if names is not None and name not in names:
            continue
        scene = kit.reset_scene()
        builder()
        models.portrait_ground()
        kit.frame_portrait(scene, target, size, PORTRAIT_AZIMUTH, elevation, PORTRAIT_PX * SUPERSAMPLE)
        stem = os.path.join(folder, name)
        kit.render_to(stem + ".png")
        if team:
            kit.render_mask_to(stem + "_mask.png")
        info[name] = {"team": team}
    meta["portraits"] = {"size": PORTRAIT_PX, "subjects": info}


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
    for culture in ("european", *CULTURES):
        key = "citizen" if culture == "european" else f"citizen_{culture}"
        if not only or key in only or "citizens" in only:
            started = time.time()
            render_citizen(out, meta, culture)
            print(f"[art] {key}: {time.time() - started:.1f}s", flush=True)
    # `portrait:<name>` renders one portrait; `leaders` all leader portraits.
    wanted = {n.split(":", 1)[1] for n in only if n.startswith("portrait:")}
    unknown = wanted - PORTRAITS.keys()
    if unknown:
        sys.exit(f"unknown portraits: {sorted(unknown)}")
    if "leaders" in only:
        wanted |= {n for n in PORTRAITS if n.startswith("leader_")}
    if not only or "portraits" in only or wanted:
        started = time.time()
        names = None if not only or "portraits" in only else wanted
        render_portraits(out, meta, names)
        print(f"[art] portraits: {time.time() - started:.1f}s", flush=True)

    with open(meta_path, "w") as f:
        json.dump(meta, f, indent=2, sort_keys=True)


main()
