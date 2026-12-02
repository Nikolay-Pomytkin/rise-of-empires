"""Procedural placeholder models: citizen, buildings, resource nodes.

Every model is built at the origin, standing on Z = 0, facing +X. These are
original low-poly stand-ins with painterly materials; AI-generated or
hand-made models can replace them later through the same render script.
"""

import math
import random

from kit import (
    box,
    crag,
    cylinder,
    empty,
    lumpy,
    paint,
    ring,
    roof_gable,
    roof_hip,
    roof_pagoda,
    solid_emission,
    sphere,
)

# Shared palette ---------------------------------------------------------------


def M():
    return {
        "skin": paint("skin", (0.86, 0.64, 0.5), (0.7, 0.45, 0.35), scale=3),
        "hair": paint("hair", (0.36, 0.22, 0.13), (0.22, 0.13, 0.08)),
        "straw": paint("straw", (0.86, 0.72, 0.42), (0.66, 0.5, 0.26), scale=14),
        "leather": paint("leather", (0.4, 0.26, 0.15), (0.26, 0.16, 0.09)),
        "trousers": paint("trousers", (0.46, 0.38, 0.28), (0.32, 0.26, 0.18)),
        "team": paint("team_cloth", (0, 0, 0), team=True),
        "wood": paint("wood", (0.5, 0.33, 0.2), (0.33, 0.2, 0.11), scale=10),
        "timber": paint("timber", (0.3, 0.19, 0.11), (0.2, 0.12, 0.07), scale=10),
        "plaster": paint("plaster", (0.9, 0.82, 0.66), (0.74, 0.63, 0.47), scale=5),
        "stone": paint("stone", (0.66, 0.62, 0.55), (0.5, 0.47, 0.42), scale=5),
        "dark_stone": paint("dark_stone", (0.5, 0.48, 0.45), (0.38, 0.37, 0.36), scale=5),
        "roof_tile": paint("roof_tile", (0.66, 0.3, 0.19), (0.5, 0.21, 0.13), scale=5),
        "slate": paint("slate", (0.33, 0.36, 0.42), (0.25, 0.27, 0.33), scale=5),
        "metal": paint("metal", (0.7, 0.72, 0.75), (0.45, 0.47, 0.5), roughness=0.4, metallic=0.6),
        "door": paint("door", (0.22, 0.14, 0.08), (0.14, 0.09, 0.05)),
        "window": paint("window", (0.1, 0.08, 0.07), (0.05, 0.04, 0.04)),
        "dirt": paint("dirt", (0.55, 0.44, 0.3), (0.42, 0.33, 0.22), scale=7),
        "leaf": paint("leaf", (0.36, 0.56, 0.2), (0.16, 0.33, 0.12), scale=5),
        "pine": paint("pine", (0.2, 0.42, 0.24), (0.09, 0.24, 0.13), scale=6),
        "bark": paint("bark", (0.38, 0.26, 0.16), (0.24, 0.16, 0.1), scale=12),
        "berry": paint("berry", (0.82, 0.14, 0.2), (0.55, 0.06, 0.12), roughness=0.4),
        "rock": paint("rock", (0.52, 0.47, 0.4), (0.34, 0.3, 0.26), scale=6),
        "gold": paint("gold", (1.0, 0.8, 0.28), (0.78, 0.55, 0.12), roughness=0.3, metallic=0.7),
        "cut_stone": paint("cut_stone", (0.74, 0.73, 0.7), (0.55, 0.54, 0.52), scale=8),
        "sack": paint("sack", (0.76, 0.66, 0.46), (0.58, 0.48, 0.3), scale=12),
        "grass": paint("grass", (0.4, 0.58, 0.24), (0.22, 0.38, 0.15), scale=2.5),
        "soil": paint("soil", (0.42, 0.3, 0.19), (0.28, 0.19, 0.12), scale=9),
        "wheat": paint("wheat", (0.9, 0.76, 0.38), (0.66, 0.5, 0.2), scale=16),
        "copper": paint("copper", (0.4, 0.66, 0.56), (0.24, 0.44, 0.38), scale=6, roughness=0.5),
        "indigo": paint("indigo", (0.22, 0.25, 0.4), (0.13, 0.15, 0.26)),
        "marble": paint("marble", (0.93, 0.91, 0.86), (0.76, 0.74, 0.7), scale=5),
        "lacquer": paint("lacquer", (0.66, 0.15, 0.1), (0.44, 0.08, 0.06), scale=5, roughness=0.45),
        "tile_dark": paint("tile_dark", (0.3, 0.33, 0.38), (0.19, 0.21, 0.25), scale=6),
        "bamboo": paint("bamboo", (0.72, 0.66, 0.38), (0.52, 0.46, 0.24), scale=14),
        "paper": paint("paper", (0.94, 0.91, 0.82), (0.8, 0.76, 0.66), scale=8),
        "olive": paint("olive", (0.48, 0.56, 0.36), (0.3, 0.38, 0.22), scale=5),
        "water": paint("water", (0.36, 0.56, 0.58), (0.22, 0.38, 0.42), scale=4, roughness=0.2),
        "rice": paint("rice", (0.5, 0.72, 0.3), (0.3, 0.5, 0.18), scale=10),
        "thatch": paint("thatch", (0.72, 0.6, 0.34), (0.5, 0.4, 0.2), scale=16),
    }


def dirt_patch(half_x, half_y, seed=0, mat=None):
    """Low square of trodden ground under a building, exactly its footprint
    (half sides in tiles), so it sits square on the map's grid. `seed` is
    kept so callers stay unchanged; the patch is flat and plain."""
    m = mat or M()["dirt"]
    return box((2.0 * half_x, 2.0 * half_y, 0.012), (0, 0, 0.006), m)


def portrait_ground():
    """Wide grass disc for portraits, just under the dirt patches."""
    return cylinder(40.0, 0.01, (0, 0, -0.006), M()["grass"], verts=48, smooth=False)


# Citizen ----------------------------------------------------------------------


class Citizen:
    """Rigid-part rig: pose() sets limb rotations per animation frame."""

    HIP_Z = 0.5
    SHOULDER_Z = 0.93

    def __init__(self, culture="european"):
        m = M()
        self.culture = culture
        self.root = empty("citizen")
        self.body = empty("body", parent=self.root)
        b = self.body

        # Torso and clothing
        cylinder(0.215, 0.2, (0, 0, 0.52), m["team"], radius_top=0.17, parent=b)  # skirt flare
        cylinder(0.18, 0.46, (0, 0, 0.74), m["team"], radius_top=0.15, parent=b)  # tunic
        cylinder(0.182, 0.05, (0, 0, 0.62), m["leather"], parent=b)  # belt
        sphere(0.16, (0, 0, 0.94), m["team"], scale=(0.95, 1.25, 0.55), parent=b)  # shoulders
        box((0.05, 0.05, 0.04), (0.18, 0.0, 0.62), m["metal"], parent=b)  # buckle
        cylinder(0.05, 0.07, (0, 0, 1.02), m["skin"], parent=b)  # neck

        # Head
        sphere(0.115, (0.0, 0, 1.13), m["skin"], scale=(1.0, 0.95, 1.05), parent=b)
        sphere(0.12, (-0.02, 0, 1.165), m["hair"], scale=(1.0, 1.02, 0.72), parent=b)
        sphere(0.025, (0.115, 0, 1.12), m["skin"], parent=b)  # nose
        if culture == "mediterranean":
            # Bare head with a team headband, a longer tunic and a short cloak.
            ring(0.118, 0.014, (0, 0, 1.18), m["team"], parent=b)
            cylinder(0.24, 0.16, (0, 0, 0.43), m["team"], radius_top=0.2, parent=b)
            sphere(0.17, (-0.08, 0, 0.88), m["sack"], scale=(0.55, 1.25, 0.9), parent=b)
            sphere(0.025, (0.1, 0.13, 0.98), m["gold"], parent=b)  # brooch
        elif culture == "asian":
            # Wide conical straw hat with a team band, an easy silhouette.
            cylinder(0.27, 0.13, (0, 0, 1.27), m["straw"], verts=20, radius_top=0.02, parent=b)
            cylinder(0.2, 0.02, (0, 0, 1.245), m["team"], verts=20, radius_top=0.19, parent=b)
        else:
            # Straw hat: wide brim plus crown, an easy-to-read silhouette.
            cylinder(0.2, 0.025, (0, 0, 1.215), m["straw"], verts=16, parent=b)
            cylinder(0.11, 0.09, (0, 0, 1.27), m["straw"], verts=16, radius_top=0.07, parent=b)
            cylinder(0.112, 0.025, (0, 0, 1.24), m["team"], verts=16, parent=b)  # hat band

        # Legs (pivot at the hip)
        self.legs = []
        for side in (-1, 1):
            pivot = empty(f"hip{side}", (0, 0.085 * side, self.HIP_Z), parent=self.root)
            trousers = m["indigo"] if culture == "asian" else m["trousers"]
            cylinder(0.06, 0.44, (0, 0, -0.22), trousers, parent=pivot)
            box((0.17, 0.085, 0.075), (0.03, 0, -0.45), m["leather"], parent=pivot)
            self.legs.append(pivot)

        # Arms (pivot at the shoulder)
        self.arms = []
        for side in (-1, 1):
            pivot = empty(f"shoulder{side}", (0, 0.205 * side, self.SHOULDER_Z), parent=b)
            cylinder(0.05, 0.22, (0, 0, -0.1), m["team"], parent=pivot)  # sleeve
            cylinder(0.04, 0.2, (0, 0, -0.29), m["skin"], parent=pivot)  # forearm
            sphere(0.045, (0, 0, -0.41), m["skin"], parent=pivot)  # hand
            self.arms.append(pivot)

        # Axe in the right hand, shown only while gathering.
        hand = self.arms[0]
        self.tool = [
            cylinder(0.018, 0.55, (0.0, 0.0, -0.6), m["wood"], verts=8, parent=hand),
            box((0.14, 0.025, 0.11), (0.07, 0.0, -0.84), m["metal"], parent=hand),
        ]

    def face(self, direction):
        """Direction index 0..7, counter-clockwise from +X in 45 degree steps."""
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def _limbs(self, legs, arms, bob=0.0, lean=0.0):
        self.legs[0].rotation_euler = (0, legs[0], 0)
        self.legs[1].rotation_euler = (0, legs[1], 0)
        self.arms[0].rotation_euler = (arms[0][1], arms[0][0], 0)
        self.arms[1].rotation_euler = (arms[1][1], arms[1][0], 0)
        self.body.location = (0, 0, bob)
        self.body.rotation_euler = (0, lean, 0)

    def pose(self, anim, t):
        """t in [0, 1): phase within the looping animation."""
        s = math.sin(2 * math.pi * t)
        for part in self.tool:
            part.hide_render = anim != "gather"
        if anim == "idle":
            sway = 0.04 * s
            self._limbs((0.0, 0.0), ((sway, -0.08), (-sway, 0.08)), bob=0.006 * s)
        elif anim == "walk":
            swing = math.radians(30) * s
            self._limbs(
                (swing, -swing),
                ((-swing * 0.8, -0.06), (swing * 0.8, 0.06)),
                bob=0.03 * abs(math.cos(2 * math.pi * t)),
                lean=math.radians(4),
            )
        elif anim == "gather":
            # Two-handed chop: slow wind-up, fast strike, short recovery.
            if t < 0.55:
                k = t / 0.55
                angle = -0.5 - 2.2 * (0.5 - 0.5 * math.cos(math.pi * k))
            elif t < 0.7:
                k = (t - 0.55) / 0.15
                angle = -2.7 + 2.4 * k
            else:
                k = (t - 0.7) / 0.3
                angle = -0.3 - 0.2 * k
            lean = math.radians(-6) if t < 0.55 else math.radians(10)
            self._limbs(
                (math.radians(-12), math.radians(12)),
                ((angle, 0.12), (angle + 0.1, -0.1)),
                lean=lean,
            )


# Buildings -------------------------------------------------------------------


def _timber_face(m, axis, offset, length, z0, z1, posts=4):
    """Dark timber posts and a top beam along one wall face."""
    for i in range(posts):
        u = -length / 2 + length * i / (posts - 1)
        loc = (offset, u, (z0 + z1) / 2) if axis == "x" else (u, offset, (z0 + z1) / 2)
        box((0.08, 0.08, z1 - z0), loc, m["timber"])
    beam = (0.09, length + 0.08, 0.09) if axis == "x" else (length + 0.08, 0.09, 0.09)
    for z in (z0 + 0.04, z1 - 0.04):
        loc = (offset, 0, z) if axis == "x" else (0, offset, z)
        box(beam, loc, m["timber"])


def town_center():
    m = M()
    dirt_patch(2.0, 2.0, seed=1)
    box((2.7, 2.7, 0.24), (0, 0, 0.12), m["stone"])  # foundation
    box((0.9, 0.34, 0.12), (0, -1.5, 0.06), m["stone"])  # front step

    # Ground floor: plaster with timber framing
    box((2.2, 2.2, 0.92), (0, 0, 0.7), m["plaster"])
    for axis, off in (("x", -1.105), ("y", -1.105), ("x", 1.105), ("y", 1.105)):
        _timber_face(m, axis, off, 2.2, 0.24, 1.16)
    box((0.52, 0.07, 0.7), (0, -1.12, 0.6), m["door"])
    box((0.62, 0.09, 0.09), (0, -1.13, 0.98), m["timber"])
    for x in (-0.68, 0.68):
        box((0.26, 0.06, 0.3), (x, -1.12, 0.74), m["window"])
        box((0.08, 0.07, 0.32), (x - 0.18, -1.13, 0.74), m["team"])
        box((0.08, 0.07, 0.32), (x + 0.18, -1.13, 0.74), m["team"])
    for y in (-0.55, 0.55):
        box((0.06, 0.26, 0.3), (-1.12, y, 0.74), m["window"])
        box((0.07, 0.08, 0.32), (-1.13, y - 0.18, 0.74), m["team"])
        box((0.07, 0.08, 0.32), (-1.13, y + 0.18, 0.74), m["team"])

    # Jettied upper floor
    box((2.4, 2.4, 0.62), (0, 0, 1.47), m["plaster"])
    for axis, off in (("x", -1.205), ("y", -1.205), ("x", 1.205), ("y", 1.205)):
        _timber_face(m, axis, off, 2.4, 1.16, 1.78, posts=5)
    for x in (-0.5, 0.5):
        box((0.22, 0.06, 0.24), (x, -1.22, 1.48), m["window"])
    for y in (-0.5, 0.5):
        box((0.06, 0.22, 0.24), (-1.22, y, 1.48), m["window"])

    roof_hip(2.4, 2.4, 1.15, (0, 0, 1.78), m["roof_tile"], overhang=0.22, ridge=0.5)
    box((0.2, 0.2, 0.6), (0.55, 0.62, 2.45), m["stone"])  # chimney

    # Bell tower with the team flag
    box((0.46, 0.46, 0.42), (0, 0, 3.05), m["plaster"])
    box((0.22, 0.06, 0.22), (0, -0.24, 3.07), m["window"])
    box((0.06, 0.22, 0.22), (-0.24, 0, 3.07), m["window"])
    roof_hip(0.46, 0.46, 0.38, (0, 0, 3.26), m["roof_tile"], overhang=0.08, ridge=0.02)
    cylinder(0.02, 0.75, (0, 0, 3.95), m["wood"], verts=8)
    box((0.04, 0.42, 0.26), (0, 0.22, 4.18), m["team"])

    # Hanging banners on the two visible walls
    box((0.04, 0.26, 0.6), (-1.24, 0.0, 1.3), m["team"])
    box((0.26, 0.04, 0.6), (0.0, -1.24, 1.3), m["team"])


def barracks():
    m = M()
    dirt_patch(1.5, 1.5, seed=2)
    box((2.5, 1.7, 0.2), (0, 0, 0.1), m["stone"])
    box((2.3, 1.5, 0.62), (0, 0, 0.51), m["dark_stone"])
    box((2.3, 1.5, 0.5), (0, 0, 1.07), m["wood"])
    for x in (-1.15, 0, 1.15):
        box((0.09, 1.56, 0.09), (x, 0, 1.32), m["timber"])
    roof_gable(2.3, 1.5, 0.8, (0, 0, 1.32), m["slate"], overhang=0.16)
    box((0.12, 0.12, 0.4), (-0.7, 0.3, 2.0), m["stone"])  # chimney

    box((0.6, 0.07, 0.74), (0, -0.76, 0.57), m["door"])
    box((0.7, 0.09, 0.1), (0, -0.77, 0.96), m["timber"])
    for x in (-0.75, 0.75):
        box((0.22, 0.06, 0.2), (x, -0.76, 1.08), m["window"])
    box((0.06, 0.22, 0.2), (-1.16, 0, 1.08), m["window"])

    # Weapon rack on the left wall
    for y in (-0.45, 0.45):
        box((0.06, 0.06, 0.55), (-1.4, y, 0.48), m["timber"])
    box((0.06, 1.0, 0.06), (-1.4, 0, 0.7), m["timber"])
    for i in range(5):
        y = -0.36 + i * 0.18
        cylinder(0.015, 0.9, (-1.43, y, 0.62), m["wood"], verts=6, rot=(0.0, math.radians(8), 0))
        cylinder(0.03, 0.09, (-1.37, y, 1.08), m["metal"], verts=6, radius_top=0.0)

    # Training dummy out front
    cylinder(0.03, 0.8, (0.95, -1.2, 0.4), m["wood"], verts=8)
    box((0.06, 0.45, 0.05), (0.95, -1.2, 0.62), m["wood"])
    sphere(0.14, (0.95, -1.2, 0.62), m["sack"], scale=(1, 1, 1.4))
    sphere(0.08, (0.95, -1.2, 0.88), m["sack"])

    # Team banners at the front corners
    for x in (-1.2, 1.2):
        cylinder(0.022, 1.4, (x, -0.95, 0.7), m["wood"], verts=8)
        box((0.32, 0.03, 0.42), (x + (0.16 if x < 0 else -0.16), -0.95, 1.18), m["team"])


# Resource nodes --------------------------------------------------------------


def tree(seed):
    m = M()
    rng = random.Random(seed)
    if seed % 3 == 2:
        # Pine: stacked lumpy cones
        cylinder(0.08, 0.6, (0, 0, 0.3), m["bark"], verts=8, radius_top=0.05)
        for i, (r, z) in enumerate([(0.6, 0.75), (0.48, 1.25), (0.34, 1.7), (0.2, 2.05)]):
            cone = cylinder(r, 0.7, (0, 0, z), m["pine"], verts=10, radius_top=0.02)
            lumpy(cone, strength=0.06, size=0.25, seed=seed * 10 + i)
        return
    cylinder(0.12, 0.95, (0, 0, 0.47), m["bark"], verts=8, radius_top=0.07)
    cylinder(0.035, 0.45, (0.12, 0.05, 0.9), m["bark"], verts=6, rot=(0.3, 0.6, 0))
    blobs = [(0, 0, 1.45, 0.62)] + [
        (rng.uniform(-0.35, 0.35), rng.uniform(-0.35, 0.35), rng.uniform(1.1, 1.9), rng.uniform(0.38, 0.5))
        for _ in range(5)
    ]
    for i, (x, y, z, r) in enumerate(blobs):
        blob = sphere(r, (x, y, z), m["leaf"], subdiv=3)
        lumpy(blob, strength=0.14, size=0.3, seed=seed * 10 + i)


def stone_quarry():
    m = M()
    rng = random.Random(13)
    dirt_patch(1.0, 0.9, seed=4)
    for i, (x, y, r) in enumerate([(0.05, 0.1, 0.48), (-0.38, 0.25, 0.3), (0.38, 0.3, 0.3)]):
        rock = sphere(r, (x, y, r * 0.55), m["dark_stone"], scale=(1, 1, 0.85), subdiv=2)
        lumpy(rock, strength=0.15, size=0.4, seed=80 + i)
    for _ in range(6):
        box(
            (rng.uniform(0.18, 0.28), rng.uniform(0.14, 0.22), rng.uniform(0.12, 0.18)),
            (rng.uniform(-0.5, 0.5), rng.uniform(-0.6, -0.2), 0.08),
            m["cut_stone"],
            rot=(0, 0, rng.uniform(0, math.pi)),
        )


# One mountain peak per variant: (x, y, base radius, height, profile, lean,
# snow line) per crag. Each peak fills a 2x2-tile diamond (|x|, |y| <= 1) with
# no ground patch, so neighbouring peaks overlap into one range. The camera
# looks from -X/-Y: screen left is (-x, +y), screen right (+x, -y).
_MOUNTAIN_CORNERS = [
    # Low rocky feet that fill the diamond's corners.
    (-0.52, -0.52, 0.55, 0.42, 0.55, (0.0, 0.0), 1.0),
    (-0.64, 0.62, 0.48, 0.8, 0.7, (0.0, 0.0), 1.0),
    (0.62, -0.64, 0.48, 0.75, 0.7, (0.0, 0.0), 1.0),
    (0.58, 0.58, 0.5, 1.2, 0.8, (0.0, 0.0), 1.0),
]
_MOUNTAINS = {
    # Tall: one steep spire with a snow cap.
    0: [
        (0.05, 0.05, 0.95, 3.7, 1.15, (-0.1, 0.04), 0.62),
        (-0.42, 0.5, 0.58, 1.8, 1.0, (-0.05, 0.05), 1.0),
        (0.5, -0.42, 0.55, 1.55, 1.0, (0.05, -0.05), 1.0),
    ],
    # Broad: a heavy rounded massif with high shoulders and a pale top.
    1: [
        (0.0, 0.0, 1.1, 3.1, 0.75, (0.03, 0.03), 0.74),
        (-0.45, 0.45, 0.72, 2.2, 0.8, (-0.08, 0.08), 0.92),
        (0.45, -0.45, 0.72, 2.0, 0.8, (0.08, -0.08), 1.0),
    ],
    # Double-topped: two summits side by side with a saddle between.
    2: [
        (-0.3, 0.3, 0.82, 3.4, 1.05, (-0.14, 0.14), 0.66),
        (0.35, -0.3, 0.78, 2.95, 1.05, (0.16, -0.12), 0.7),
        (0.05, 0.05, 0.75, 2.1, 0.9, (0.0, 0.0), 1.0),
    ],
}


def mountain(variant):
    mats = (
        paint("peak_stone", (0.4, 0.41, 0.43), (0.26, 0.27, 0.3), scale=5),
        paint("peak_slate", (0.32, 0.36, 0.44), (0.2, 0.23, 0.3), scale=5),
        paint("peak_crevice", (0.11, 0.11, 0.14), (0.06, 0.06, 0.08), scale=5),
        paint("peak_snow", (0.95, 0.96, 0.98), (0.78, 0.83, 0.92), scale=4),
    )
    crags = _MOUNTAINS[variant] + _MOUNTAIN_CORNERS
    for i, (x, y, r, h, profile, lean, snow) in enumerate(crags):
        big = h > 1.5
        crag(
            r,
            h,
            (x, y, 0),
            mats,
            seed=200 + variant * 20 + i,
            sides=11 if big else 7,
            rings=7 if big else 3,
            profile=profile,
            lean=lean,
            snow=snow,
            gullies=4 if big else 1,
        )


# Worker buildings ------------------------------------------------------------
#
# The camera looks from the -X/-Y side, so fronts and details face -Y and -X.


def _pennant(m, x, y, height=1.1):
    """A pole with a team-coloured pennant, so ownership reads at a glance."""
    cylinder(0.02, height, (x, y, height / 2), m["wood"], verts=8)
    box((0.03, 0.3, 0.2), (x, y + 0.15, height - 0.12), m["team"])


def farm():
    """A small square field: wheat rows in tilled soil inside a rail fence."""
    m = M()
    dirt_patch(1.0, 1.0, seed=11)
    box((1.9, 1.9, 0.04), (0, 0, 0.02), m["soil"])
    # Wheat rows along X, with furrows between.
    for i in range(6):
        y = -0.72 + i * 0.29
        row = box((1.55, 0.15, 0.16), (0.05, y, 0.11), m["wheat"])
        lumpy(row, strength=0.04, size=0.12, seed=i)
    # Rail fence on three sides, open at the front (-Y).
    for x in (-0.95, 0.95):
        for k in range(5):
            y = -0.9 + k * 0.45
            box((0.05, 0.05, 0.34), (x, y, 0.17), m["timber"])
        box((0.03, 1.85, 0.04), (x, 0, 0.26), m["wood"])
        box((0.03, 1.85, 0.04), (x, 0, 0.14), m["wood"])
    for k in range(5):
        box((0.05, 0.05, 0.34), (-0.9 + k * 0.45, 0.95, 0.17), m["timber"])
    box((1.85, 0.03, 0.04), (0, 0.95, 0.26), m["wood"])
    box((1.85, 0.03, 0.04), (0, 0.95, 0.14), m["wood"])
    # Haystack in the back corner, scarecrow in the field.
    sphere(0.26, (0.62, 0.62, 0.16), m["straw"], scale=(1, 1, 0.9), subdiv=3)
    cylinder(0.02, 0.62, (-0.2, 0.05, 0.31), m["wood"], verts=8)
    box((0.03, 0.4, 0.03), (-0.2, 0.05, 0.48), m["wood"])
    box((0.09, 0.16, 0.16), (-0.2, 0.05, 0.47), m["team"])  # shirt
    sphere(0.07, (-0.2, 0.05, 0.62), m["sack"])
    cylinder(0.09, 0.03, (-0.2, 0.05, 0.68), m["straw"], verts=12)
    _pennant(m, -0.92, -0.92, 0.9)


def lumber_camp():
    """An open timber shed, a log pile, a chopping block and a sawhorse."""
    m = M()
    dirt_patch(1.0, 1.0, seed=12)
    # Shed at the back.
    for x in (-0.25, 0.75):
        for y in (0.05, 0.75):
            box((0.08, 0.08, 0.7), (x, y, 0.35), m["timber"])
    roof_gable(1.1, 0.8, 0.32, (0.25, 0.4, 0.7), m["wood"], overhang=0.1)
    for i in range(3):  # logs stored under the shed
        cylinder(0.08, 0.8, (0.25, 0.25 + i * 0.17, 0.08), m["bark"], verts=10, rot=(0, math.radians(90), 0))
    # Log pile at the front left: 3, 2, 1.
    for level, count in enumerate((3, 2, 1)):
        for k in range(count):
            y = -0.45 + (k - (count - 1) / 2) * 0.19
            cylinder(0.095, 0.75, (-0.45, y, 0.1 + level * 0.16), m["bark"], verts=10, rot=(math.radians(90), 0, 0), smooth=True)
    # Chopping block with an axe in it.
    cylinder(0.15, 0.22, (0.4, -0.55, 0.11), m["wood"], verts=12)
    cylinder(0.018, 0.42, (0.36, -0.52, 0.36), m["wood"], verts=6, rot=(0.0, math.radians(-25), 0))
    box((0.12, 0.025, 0.1), (0.42, -0.55, 0.26), m["metal"])
    # Sawhorse with a log.
    for x in (-0.75, -0.35):
        box((0.04, 0.04, 0.4), (x, 0.55, 0.18), m["timber"], rot=(math.radians(18), 0, 0))
        box((0.04, 0.04, 0.4), (x, 0.55, 0.18), m["timber"], rot=(math.radians(-18), 0, 0))
    cylinder(0.07, 0.6, (-0.55, 0.55, 0.36), m["bark"], verts=10, rot=(0, math.radians(90), 0))
    _pennant(m, 0.85, -0.85)


def mine():
    """A timber-framed entrance into a rocky mound, rails and a stone cart."""
    m = M()
    dirt_patch(1.0, 1.0, seed=13)
    mound = sphere(0.75, (0.25, 0.35, 0.0), m["rock"], scale=(1.0, 0.85, 0.75), subdiv=3)
    lumpy(mound, strength=0.12, size=0.35, seed=5)
    # Portal facing the front (-Y).
    for x in (-0.28, 0.28):
        box((0.1, 0.1, 0.72), (x, -0.25, 0.36), m["timber"])
    box((0.78, 0.12, 0.12), (0, -0.25, 0.74), m["timber"])
    box((0.46, 0.1, 0.62), (0, -0.2, 0.31), m["window"])  # the dark shaft
    # Rails out of the shaft, with sleepers.
    for x in (-0.12, 0.12):
        box((0.025, 0.78, 0.025), (x, -0.62, 0.03), m["metal"])
    for k in range(4):
        box((0.36, 0.06, 0.02), (0, -0.3 - k * 0.2, 0.01), m["timber"])
    # Cart of cut stone.
    box((0.34, 0.42, 0.2), (0, -0.68, 0.2), m["wood"])
    for x in (-0.18, 0.18):
        for y in (-0.82, -0.54):
            cylinder(0.06, 0.03, (x, y, 0.08), m["metal"], verts=10, rot=(0, math.radians(90), 0))
    for (x, y, z) in ((-0.07, -0.74, 0.34), (0.08, -0.62, 0.34), (0.0, -0.68, 0.43)):
        box((0.13, 0.12, 0.1), (x, y, z), m["cut_stone"])
    # Lantern post.
    cylinder(0.02, 0.7, (-0.62, -0.5, 0.35), m["wood"], verts=8)
    box((0.08, 0.08, 0.1), (-0.62, -0.5, 0.72), m["metal"])
    sphere(0.04, (-0.62, -0.5, 0.72), m["gold"])
    _pennant(m, 0.55, 0.55, 1.2)


def library():
    """A pale stone hall with a columned portico and a cupola."""
    m = M()
    dirt_patch(1.5, 1.5, seed=14)
    box((2.6, 2.3, 0.2), (0, 0, 0.1), m["stone"])
    box((1.5, 0.5, 0.1), (0, -1.15, 0.05), m["stone"])  # steps
    box((2.1, 1.6, 1.1), (0, 0.15, 0.75), m["cut_stone"])
    roof_hip(2.1, 1.6, 0.55, (0, 0.15, 1.3), m["slate"], overhang=0.12, ridge=0.6)
    # Portico: four columns under a pediment.
    for x in (-0.6, -0.2, 0.2, 0.6):
        cylinder(0.075, 0.95, (x, -0.95, 0.67), m["plaster"], verts=12)
        box((0.18, 0.18, 0.06), (x, -0.95, 1.16), m["stone"])
    box((1.55, 0.55, 0.1), (0, -0.85, 1.22), m["stone"])
    roof_gable(1.5, 0.5, 0.3, (0, -0.85, 1.27), m["cut_stone"], overhang=0.04)
    box((0.42, 0.06, 0.7), (0, -0.66, 0.55), m["door"])
    # Team banners on the facade, between the columns.
    for x in (-0.4, 0.4):
        box((0.2, 0.04, 0.55), (x, -0.67, 0.78), m["team"])
    # Tall windows on the side wall.
    for y in (-0.2, 0.45):
        box((0.06, 0.2, 0.5), (-1.06, y, 0.78), m["window"])
        box((0.07, 0.24, 0.06), (-1.07, y, 1.06), m["stone"])
    # Cupola.
    cylinder(0.3, 0.26, (0, 0.15, 1.98), m["cut_stone"], verts=16)
    sphere(0.3, (0, 0.15, 2.1), m["copper"], scale=(1, 1, 0.8), subdiv=3)
    sphere(0.05, (0, 0.15, 2.38), m["gold"])


def scaffold(footprint):
    """An open wooden scaffold for a building site of `footprint` tiles."""
    m = M()
    dirt_patch(footprint / 2, footprint / 2, seed=20 + footprint)
    h = footprint / 2 - 0.12
    height = 0.6 * footprint
    posts = [(x, y) for x in (-h, 0, h) for y in (-h, 0, h) if (x, y) != (0, 0)]
    for x, y in posts:
        cylinder(0.035, height, (x, y, height / 2), m["wood"], verts=6)
    for level in (0.45, 0.9):
        z = height * level
        for y in (-h, h):
            box((2 * h + 0.1, 0.05, 0.05), (0, y, z), m["timber"])
            box((2 * h + 0.1, 0.18, 0.03), (0, y - 0.08 if y < 0 else y + 0.08, z + 0.03), m["wood"])
        for x in (-h, h):
            box((0.05, 2 * h + 0.1, 0.05), (x, 0, z), m["timber"])
    # Ladder and building materials out front.
    for dy in (-0.09, 0.09):
        box((0.03, 0.03, height * 0.8), (-h - 0.14, -0.35 + dy, height * 0.38), m["wood"], rot=(0, math.radians(-12), 0))
    for k in range(5):
        box((0.03, 0.2, 0.025), (-h - 0.14 + k * 0.016, -0.35, 0.1 + k * height * 0.15), m["wood"])
    for k in range(3):
        box((0.7, 0.12, 0.05), (h - 0.3, -h - 0.25, 0.03 + k * 0.05), m["wood"])
    for (dx, dy) in ((0.0, 0.0), (0.16, 0.05), (0.07, -0.13)):
        box((0.14, 0.12, 0.11), (-h + 0.25 + dx, -h - 0.25 + dy, 0.06), m["cut_stone"])


# Cultures --------------------------------------------------------------------
#
# Each building comes in three looks. The functions above are European
# (timber framing, tiled roofs). Mediterranean is pale stone, columns and low
# terracotta roofs; Asian is lacquered timber on stone platforms under curved
# roofs with upturned eaves.


def _columns(m, xs, y, height, z0=0.2, radius=0.07, mat="marble"):
    for x in xs:
        cylinder(radius, height, (x, y, z0 + height / 2), m[mat], verts=12)
        box((radius * 2.6, radius * 2.6, 0.06), (x, y, z0 + height + 0.03), m["stone"])


def _nobori(m, x, y, height=1.4):
    """A tall, narrow vertical banner on a pole."""
    cylinder(0.02, height, (x, y, height / 2), m["bamboo"], verts=8)
    box((0.03, 0.16, height * 0.55), (x, y + 0.09, height * 0.62), m["team"])
    box((0.02, 0.2, 0.02), (x, y + 0.09, height * 0.9), m["bamboo"])


def town_center_mediterranean():
    m = M()
    dirt_patch(2.0, 2.0, seed=31)
    box((3.0, 3.0, 0.24), (0, 0, 0.12), m["stone"])
    box((1.2, 0.36, 0.12), (0, -1.6, 0.06), m["stone"])
    box((2.5, 2.0, 1.1), (0, 0.25, 0.79), m["marble"])
    roof_hip(2.5, 2.0, 0.38, (0, 0.25, 1.34), m["roof_tile"], overhang=0.16, ridge=0.6)
    box((1.5, 1.2, 0.55), (0.1, 0.4, 1.7), m["marble"])
    roof_hip(1.5, 1.2, 0.3, (0.1, 0.4, 1.98), m["roof_tile"], overhang=0.12, ridge=0.4)
    # Colonnade along the front.
    _columns(m, [-1.05, -0.63, -0.21, 0.21, 0.63, 1.05], -1.0, 1.0)
    box((2.5, 0.34, 0.14), (0, -0.95, 1.31), m["marble"])
    box((2.6, 0.5, 0.08), (0, -0.88, 1.42), m["roof_tile"])
    box((0.5, 0.06, 0.75), (0, -0.76, 0.6), m["door"])
    for x in (-0.6, 0.6):
        box((0.22, 0.04, 0.6), (x, -0.77, 0.78), m["team"])
    for y in (-0.2, 0.6):
        box((0.06, 0.22, 0.42), (-1.26, y, 0.86), m["window"])
    cylinder(0.02, 0.8, (0.1, 0.4, 2.55), m["wood"], verts=8)
    box((0.04, 0.42, 0.26), (0.1, 0.62, 2.8), m["team"])


def town_center_asian():
    m = M()
    dirt_patch(2.0, 2.0, seed=32)
    box((3.1, 3.1, 0.3), (0, 0, 0.15), m["stone"])
    box((1.0, 0.4, 0.15), (0, -1.7, 0.08), m["stone"])
    box((2.2, 1.8, 0.9), (0, 0.1, 0.75), m["paper"])
    for x in (-1.1, -0.37, 0.37, 1.1):
        for y in (-0.8, 1.0):
            cylinder(0.065, 0.95, (x, y, 0.77), m["lacquer"], verts=10)
    for y in (-0.35, 0.4):
        cylinder(0.065, 0.95, (-1.1, y, 0.77), m["lacquer"], verts=10)
    box((0.6, 0.05, 0.7), (0, -0.82, 0.65), m["door"])
    roof_pagoda(2.4, 2.0, 0.55, (0, 0.1, 1.2), m["tile_dark"], overhang=0.35, flare=0.24, ridge=0.5)
    box((1.4, 1.1, 0.55), (0, 0.1, 1.75), m["wood"])
    for x in (-0.7, 0.7):
        cylinder(0.05, 0.6, (x, -0.45, 1.75), m["lacquer"], verts=8)
    roof_pagoda(1.5, 1.2, 0.5, (0, 0.1, 2.02), m["tile_dark"], overhang=0.3, flare=0.2, ridge=0.35)
    for x in (-0.35, 0.35):
        sphere(0.05, (x, 0.1, 2.52), m["gold"])
    _nobori(m, -1.4, -1.4, 1.7)
    _nobori(m, 1.4, -1.4, 1.7)


def barracks_mediterranean():
    m = M()
    dirt_patch(1.5, 1.5, seed=33)
    box((2.6, 1.9, 0.18), (0, 0, 0.09), m["stone"])
    box((2.3, 1.5, 0.95), (0, 0.05, 0.65), m["dark_stone"])
    roof_gable(2.3, 1.5, 0.42, (0, 0.05, 1.12), m["roof_tile"], overhang=0.14)
    box((0.55, 0.07, 0.75), (0, -0.72, 0.55), m["door"])
    box((0.75, 0.1, 0.14), (0, -0.74, 0.96), m["marble"])
    # A row of team-coloured shields on the front wall.
    for x in (-0.85, -0.55, 0.55, 0.85):
        box((0.2, 0.05, 0.3), (x, -0.73, 0.72), m["team"])
        sphere(0.035, (x, -0.77, 0.72), m["gold"])
    # The standard.
    cylinder(0.025, 1.6, (1.25, -1.0, 0.8), m["wood"], verts=8)
    box((0.04, 0.34, 0.3), (1.25, -1.0, 1.3), m["team"])
    sphere(0.06, (1.25, -1.0, 1.65), m["gold"])
    for k in range(4):
        cylinder(0.014, 1.0, (-1.3, -0.5 + k * 0.15, 0.55), m["wood"], verts=6)
        cylinder(0.03, 0.09, (-1.3, -0.5 + k * 0.15, 1.08), m["metal"], verts=6, radius_top=0.0)


def barracks_asian():
    m = M()
    dirt_patch(1.5, 1.5, seed=34)
    box((2.6, 1.9, 0.24), (0, 0, 0.12), m["stone"])
    box((2.2, 1.4, 0.7), (0, 0.05, 0.59), m["wood"])
    for x in (-1.1, -0.37, 0.37, 1.1):
        cylinder(0.055, 0.74, (x, -0.66, 0.6), m["lacquer"], verts=10)
    box((0.7, 0.05, 0.55), (0, -0.67, 0.52), m["paper"])
    roof_pagoda(2.2, 1.4, 0.45, (0, 0.05, 0.95), m["tile_dark"], overhang=0.3, flare=0.2, ridge=0.6)
    for k in range(4):
        cylinder(0.014, 1.1, (-1.32, -0.45 + k * 0.15, 0.55), m["bamboo"], verts=6)
        box((0.02, 0.03, 0.14), (-1.32, -0.45 + k * 0.15, 1.13), m["metal"])
    _nobori(m, 1.25, -1.0)
    _nobori(m, -0.9, -1.05)


def farm_mediterranean():
    m = M()
    dirt_patch(1.0, 1.0, seed=35)
    box((1.9, 1.9, 0.04), (0, 0, 0.02), m["soil"])
    for i in range(6):
        row = box((1.5, 0.15, 0.16), (0.05, -0.72 + i * 0.29, 0.11), m["wheat"])
        lumpy(row, strength=0.04, size=0.12, seed=40 + i)
    # Low dry-stone walls on three sides.
    for x in (-0.95, 0.95):
        wall = box((0.12, 1.9, 0.22), (x, 0, 0.11), m["rock"])
        lumpy(wall, strength=0.03, size=0.1, seed=7)
    wall = box((1.9, 0.12, 0.22), (0, 0.95, 0.11), m["rock"])
    lumpy(wall, strength=0.03, size=0.1, seed=8)
    # An olive tree and an amphora.
    cylinder(0.05, 0.5, (0.65, 0.65, 0.25), m["bark"], verts=8)
    canopy = sphere(0.3, (0.65, 0.65, 0.62), m["olive"], scale=(1.1, 1.1, 0.7), subdiv=3)
    lumpy(canopy, strength=0.08, size=0.2, seed=3)
    cylinder(0.08, 0.26, (-0.7, 0.7, 0.13), m["roof_tile"], verts=12, radius_top=0.04)
    _pennant(m, -0.92, -0.92, 0.9)


def farm_asian():
    m = M()
    dirt_patch(1.0, 1.0, seed=36)
    box((1.9, 1.9, 0.06), (0, 0, 0.03), m["soil"])
    box((1.6, 1.6, 0.02), (0, 0, 0.07), m["water"])
    # Rice in tidy rows, standing in the flooded paddy.
    for i in range(6):
        for j in range(6):
            sphere(0.06, (-0.62 + i * 0.25, -0.62 + j * 0.25, 0.12), m["rice"], scale=(1, 1, 1.6))
    # A small thatched shelter in the back corner.
    for x in (0.55, 0.9):
        for y in (0.55, 0.9):
            cylinder(0.02, 0.4, (x, y, 0.2), m["bamboo"], verts=6)
    roof_pagoda(0.4, 0.4, 0.18, (0.72, 0.72, 0.4), m["thatch"], overhang=0.08, flare=0.04, ridge=0.1)
    _nobori(m, -0.92, -0.92, 1.0)


def lumber_camp_mediterranean():
    m = M()
    dirt_patch(1.0, 1.0, seed=37)
    for x in (-0.25, 0.75):
        for y in (0.05, 0.75):
            box((0.12, 0.12, 0.66), (x, y, 0.33), m["stone"])
    roof_gable(1.1, 0.8, 0.22, (0.25, 0.4, 0.66), m["roof_tile"], overhang=0.1)
    for i in range(3):
        cylinder(0.08, 0.8, (0.25, 0.25 + i * 0.17, 0.08), m["bark"], verts=10, rot=(0, math.radians(90), 0))
    for level, count in enumerate((3, 2, 1)):
        for k in range(count):
            y = -0.45 + (k - (count - 1) / 2) * 0.19
            cylinder(0.095, 0.75, (-0.45, y, 0.1 + level * 0.16), m["bark"], verts=10, rot=(math.radians(90), 0, 0))
    cylinder(0.15, 0.22, (0.4, -0.55, 0.11), m["wood"], verts=12)
    box((0.12, 0.025, 0.1), (0.42, -0.55, 0.26), m["metal"])
    cylinder(0.08, 0.26, (-0.75, 0.55, 0.13), m["roof_tile"], verts=12, radius_top=0.04)
    _pennant(m, 0.85, -0.85)


def lumber_camp_asian():
    m = M()
    dirt_patch(1.0, 1.0, seed=38)
    for x in (-0.25, 0.75):
        for y in (0.05, 0.75):
            cylinder(0.04, 0.66, (x, y, 0.33), m["bamboo"], verts=8)
    roof_pagoda(1.0, 0.7, 0.24, (0.25, 0.4, 0.66), m["tile_dark"], overhang=0.14, flare=0.1, ridge=0.25)
    for level, count in enumerate((3, 2, 1)):
        for k in range(count):
            y = -0.45 + (k - (count - 1) / 2) * 0.19
            cylinder(0.095, 0.75, (-0.45, y, 0.1 + level * 0.16), m["bark"], verts=10, rot=(math.radians(90), 0, 0))
    # A bundle of bamboo poles leaning on the shed.
    for k in range(5):
        cylinder(0.025, 0.9, (0.55 + k * 0.05, -0.1, 0.42), m["bamboo"], verts=6, rot=(math.radians(-15), 0, 0))
    cylinder(0.15, 0.22, (0.4, -0.6, 0.11), m["wood"], verts=12)
    _nobori(m, 0.85, -0.85, 1.1)


def mine_mediterranean():
    m = M()
    dirt_patch(1.0, 1.0, seed=39)
    mound = sphere(0.75, (0.25, 0.35, 0.0), m["rock"], scale=(1.0, 0.85, 0.75), subdiv=3)
    lumpy(mound, strength=0.12, size=0.35, seed=6)
    # A dressed-stone portal with a keystone.
    for x in (-0.3, 0.3):
        box((0.14, 0.14, 0.7), (x, -0.25, 0.35), m["marble"])
    box((0.8, 0.16, 0.14), (0, -0.25, 0.75), m["marble"])
    box((0.12, 0.17, 0.12), (0, -0.25, 0.86), m["stone"])
    box((0.46, 0.1, 0.62), (0, -0.2, 0.31), m["window"])
    for x in (-0.12, 0.12):
        box((0.025, 0.78, 0.025), (x, -0.62, 0.03), m["metal"])
    box((0.34, 0.42, 0.2), (0, -0.68, 0.2), m["wood"])
    for (x, y, z) in ((-0.07, -0.74, 0.34), (0.08, -0.62, 0.34), (0.0, -0.68, 0.43)):
        box((0.13, 0.12, 0.1), (x, y, z), m["cut_stone"])
    _pennant(m, 0.55, 0.55, 1.2)


def mine_asian():
    m = M()
    dirt_patch(1.0, 1.0, seed=40)
    mound = sphere(0.75, (0.25, 0.35, 0.0), m["rock"], scale=(1.0, 0.85, 0.75), subdiv=3)
    lumpy(mound, strength=0.12, size=0.35, seed=9)
    # A lacquered gate frame over the shaft.
    for x in (-0.32, 0.32):
        cylinder(0.05, 0.8, (x, -0.28, 0.4), m["lacquer"], verts=10)
    box((0.95, 0.1, 0.08), (0, -0.28, 0.82), m["lacquer"])
    box((0.8, 0.08, 0.06), (0, -0.28, 0.68), m["lacquer"])
    box((0.46, 0.1, 0.62), (0, -0.2, 0.31), m["window"])
    # Stone lantern.
    box((0.1, 0.1, 0.3), (-0.65, -0.5, 0.15), m["stone"])
    box((0.2, 0.2, 0.12), (-0.65, -0.5, 0.36), m["stone"])
    roof_pagoda(0.16, 0.16, 0.1, (-0.65, -0.5, 0.42), m["stone"], overhang=0.06, flare=0.03, ridge=0.02)
    box((0.34, 0.42, 0.2), (0, -0.72, 0.2), m["wood"])
    for (x, y, z) in ((-0.07, -0.78, 0.34), (0.08, -0.66, 0.34)):
        box((0.13, 0.12, 0.1), (x, y, z), m["cut_stone"])
    _nobori(m, 0.6, 0.55, 1.3)


def library_mediterranean():
    """A small temple: a stepped base, columns all round, a pedimented roof."""
    m = M()
    dirt_patch(1.5, 1.5, seed=41)
    box((2.6, 2.4, 0.12), (0, 0, 0.06), m["stone"])
    box((2.4, 2.2, 0.12), (0, 0, 0.18), m["marble"])
    box((1.5, 1.4, 1.0), (0, 0.1, 0.74), m["marble"])
    _columns(m, [-0.95, -0.48, 0.0, 0.48, 0.95], -0.95, 1.05, z0=0.24)
    _columns(m, [-0.95, -0.48, 0.0, 0.48, 0.95], 0.95, 1.05, z0=0.24)
    _columns(m, [-0.95, 0.95], 0.0, 1.05, z0=0.24)
    box((2.2, 2.1, 0.16), (0, 0, 1.4), m["marble"])
    roof_gable(2.2, 2.1, 0.4, (0, 0, 1.48), m["roof_tile"], overhang=0.08)
    box((0.42, 0.06, 0.66), (0, -0.62, 0.57), m["door"])
    for x in (-0.48, 0.48):
        box((0.2, 0.04, 0.55), (x, -0.64, 0.8), m["team"])
    sphere(0.06, (0, -1.05, 1.82), m["gold"])


def library_asian():
    """A three-tier pagoda on a stone platform."""
    m = M()
    dirt_patch(1.5, 1.5, seed=42)
    box((2.4, 2.4, 0.28), (0, 0, 0.14), m["stone"])
    box((1.5, 1.5, 0.7), (0, 0, 0.63), m["paper"])
    for x in (-0.75, 0.75):
        for y in (-0.75, 0.75):
            cylinder(0.06, 0.72, (x, y, 0.64), m["lacquer"], verts=10)
    box((0.42, 0.05, 0.55), (0, -0.77, 0.55), m["door"])
    roof_pagoda(1.6, 1.6, 0.4, (0, 0, 1.0), m["tile_dark"], overhang=0.32, flare=0.22, ridge=0.05)
    box((1.1, 1.1, 0.42), (0, 0, 1.3), m["wood"])
    roof_pagoda(1.2, 1.2, 0.34, (0, 0, 1.52), m["tile_dark"], overhang=0.28, flare=0.18, ridge=0.05)
    box((0.75, 0.75, 0.36), (0, 0, 1.78), m["wood"])
    roof_pagoda(0.85, 0.85, 0.3, (0, 0, 1.96), m["tile_dark"], overhang=0.24, flare=0.15, ridge=0.04)
    cylinder(0.035, 0.5, (0, 0, 2.45), m["gold"], verts=8)
    for k in range(3):
        cylinder(0.07 - k * 0.015, 0.03, (0, 0, 2.34 + k * 0.1), m["gold"], verts=10)
    _nobori(m, -1.0, -1.05, 1.5)



# Granaries and lumber mills ---------------------------------------------------
#
# City buildings that boost farms and lumber camps. Two tiles square, like the
# workplaces they serve.


def _grain_sacks(m, x, y):
    for (dx, dy, dz) in ((0, 0, 0.1), (0.2, 0.05, 0.1), (0.1, 0.02, 0.27)):
        sphere(0.12, (x + dx, y + dy, dz), m["sack"], scale=(1.0, 0.8, 0.85))


def _planks(m, x, y, levels=4, length=0.8):
    """A stack of sawn planks, crosswise every other layer."""
    for level in range(levels):
        for k in range(3):
            if level % 2 == 0:
                box((length, 0.12, 0.05), (x, y - 0.14 + k * 0.14, 0.03 + level * 0.06), m["wood"])
            else:
                box((0.12, length * 0.5, 0.05), (x - 0.25 + k * 0.25, y, 0.03 + level * 0.06), m["timber"])


def _water_wheel(m, x, y, z, radius=0.42, mat="wood"):
    """A wheel standing in the X-Z plane, turning about the Y axis."""
    rim = ring(radius, 0.03, (x, y, z), m[mat], rot=(math.radians(90), 0, 0))
    cylinder(0.06, 0.12, (x, y, z), m["metal"], verts=10, rot=(math.radians(90), 0, 0))
    for k in range(8):
        a = math.pi * k / 4
        box((0.03, 0.04, radius * 2), (x, y, z), m[mat], rot=(0, a, 0))
        px, pz = x + radius * math.sin(a), z + radius * math.cos(a)
        box((0.1, 0.16, 0.04), (px, y, pz), m[mat], rot=(0, a, 0))
    return rim


def granary():
    """A timber granary raised on staddle stones against damp and rats."""
    m = M()
    dirt_patch(1.0, 1.0, seed=51)
    for x in (-0.45, 0.0, 0.45):
        for y in (-0.05, 0.6):
            cylinder(0.05, 0.22, (x, y, 0.11), m["stone"], verts=8)
            cylinder(0.11, 0.05, (x, y, 0.245), m["stone"], verts=10)  # cap
    box((1.15, 0.85, 0.08), (0, 0.27, 0.31), m["wood"])
    box((1.1, 0.8, 0.55), (0, 0.27, 0.62), m["plaster"])
    for x in (-0.55, -0.18, 0.18, 0.55):
        box((0.06, 0.82, 0.57), (x, 0.27, 0.62), m["timber"])
    roof_gable(1.1, 0.8, 0.45, (0, 0.27, 0.9), m["thatch"], overhang=0.14)
    box((0.26, 0.05, 0.38), (0.0, -0.14, 0.58), m["door"])
    # Steps up to the door, and the harvest waiting to go in.
    box((0.3, 0.2, 0.06), (0, -0.3, 0.2), m["wood"])
    _grain_sacks(m, -0.55, -0.55)
    for k in range(3):
        cylinder(0.12, 0.2, (0.35 + k * 0.22, -0.6, 0.1), m["wheat"], verts=10)
    _pennant(m, 0.85, 0.85)


def granary_mediterranean():
    """A stone horreum with a domed silo beside it."""
    m = M()
    dirt_patch(1.0, 1.0, seed=52)
    box((1.9, 1.9, 0.08), (0, 0, 0.04), m["stone"])
    box((1.0, 0.8, 0.7), (-0.3, 0.3, 0.43), m["marble"])
    roof_gable(1.0, 0.8, 0.28, (-0.3, 0.3, 0.78), m["roof_tile"], overhang=0.1)
    box((0.26, 0.05, 0.45), (-0.3, -0.11, 0.3), m["door"])
    for x in (-0.65, 0.05):
        box((0.06, 0.04, 0.16), (x, -0.11, 0.6), m["window"])
    # Round silo with a dome.
    cylinder(0.32, 0.75, (0.5, 0.45, 0.45), m["plaster"], verts=20)
    sphere(0.33, (0.5, 0.45, 0.83), m["roof_tile"], scale=(1, 1, 0.55))
    # Amphorae and sacks.
    for k in range(3):
        cylinder(0.08, 0.26, (0.3 + k * 0.2, -0.55, 0.15), m["roof_tile"], verts=12, radius_top=0.04)
    _grain_sacks(m, -0.7, -0.6)
    _pennant(m, 0.85, -0.2)


def granary_asian():
    """A raised log storehouse on posts under a curved roof, with rice bales."""
    m = M()
    dirt_patch(1.0, 1.0, seed=53)
    for x in (-0.45, 0.45):
        for y in (-0.05, 0.65):
            cylinder(0.05, 0.42, (x, y, 0.21), m["wood"], verts=8)
            cylinder(0.08, 0.03, (x, y, 0.4), m["wood"], verts=8)  # rat guard
    box((1.05, 0.85, 0.06), (0, 0.3, 0.45), m["wood"])
    for k in range(6):  # log walls
        box((1.0, 0.8, 0.08), (0, 0.3, 0.52 + k * 0.08), m["timber"])
    roof_pagoda(1.0, 0.8, 0.38, (0, 0.3, 0.98), m["thatch"], overhang=0.2, flare=0.1, ridge=0.3)
    box((0.08, 0.35, 0.06), (0, -0.25, 0.25), m["bamboo"], rot=(math.radians(45), 0, 0))  # ladder
    for (x, y, z) in ((-0.6, -0.55, 0.1), (-0.35, -0.6, 0.1), (-0.48, -0.57, 0.27), (0.45, -0.6, 0.1)):
        cylinder(0.11, 0.26, (x, y, z), m["straw"], verts=12, rot=(0, math.radians(90), 0))
    _nobori(m, 0.85, 0.85, 1.1)


def lumber_mill():
    """A timber sawmill driven by a water wheel, with planks stacked out front."""
    m = M()
    dirt_patch(1.0, 1.0, seed=54)
    # Mill race along the left-hand side, where the camera sees the wheel.
    box((0.3, 1.9, 0.04), (-0.78, 0, 0.02), m["water"])
    box((1.05, 0.9, 0.62), (0.15, 0.35, 0.31), m["plaster"])
    for x in (-0.37, 0.15, 0.67):
        box((0.06, 0.92, 0.64), (x, 0.35, 0.32), m["timber"])
    box((1.07, 0.92, 0.06), (0.15, 0.35, 0.62), m["timber"])
    roof_gable(1.05, 0.9, 0.42, (0.15, 0.35, 0.65), m["roof_tile"], overhang=0.12)
    box((0.3, 0.05, 0.42), (0.15, -0.11, 0.21), m["door"])
    _water_wheel(m, -0.6, 0.35, 0.42)
    _planks(m, 0.35, -0.6)
    cylinder(0.09, 0.8, (-0.3, -0.55, 0.09), m["bark"], verts=10, rot=(0, math.radians(90), 0))
    _pennant(m, 0.85, 0.85)


def lumber_mill_mediterranean():
    m = M()
    dirt_patch(1.0, 1.0, seed=55)
    box((0.3, 1.9, 0.04), (-0.78, 0, 0.02), m["water"])
    box((1.05, 0.9, 0.62), (0.15, 0.35, 0.31), m["marble"])
    roof_hip(1.05, 0.9, 0.3, (0.15, 0.35, 0.62), m["roof_tile"], overhang=0.1, ridge=0.3)
    box((0.3, 0.05, 0.45), (0.15, -0.11, 0.23), m["door"])
    box((0.42, 0.07, 0.07), (0.15, -0.12, 0.49), m["stone"])
    _water_wheel(m, -0.6, 0.35, 0.42)
    _planks(m, 0.35, -0.6)
    cylinder(0.08, 0.26, (-0.35, -0.6, 0.13), m["roof_tile"], verts=12, radius_top=0.04)
    _pennant(m, 0.85, 0.85)


def lumber_mill_asian():
    m = M()
    dirt_patch(1.0, 1.0, seed=56)
    box((0.3, 1.9, 0.04), (-0.78, 0, 0.02), m["water"])
    box((1.0, 0.85, 0.14), (0.15, 0.35, 0.07), m["stone"])
    box((0.9, 0.75, 0.5), (0.15, 0.35, 0.39), m["paper"])
    for x in (-0.3, 0.6):
        for y in (-0.03, 0.73):
            cylinder(0.04, 0.55, (x, y, 0.42), m["lacquer"], verts=8)
    roof_pagoda(0.95, 0.8, 0.38, (0.15, 0.35, 0.68), m["tile_dark"], overhang=0.22, flare=0.14, ridge=0.3)
    _water_wheel(m, -0.6, 0.35, 0.42, mat="bamboo")
    _planks(m, 0.35, -0.6)
    for k in range(4):
        cylinder(0.025, 0.85, (-0.45 + k * 0.06, -0.55, 0.04), m["bamboo"], verts=6, rot=(0, math.radians(90), 0))
    _nobori(m, 0.85, 0.85, 1.1)


# Smelters ---------------------------------------------------------------------
#
# The stone counterpart of the granary and lumber mill: a masonry furnace that
# boosts nearby mines. Two tiles square. The furnace mouth faces the camera
# (-Y) so its glow reads on the map.


def _glow():
    """Flat emissive fire colours: they stay bright on the furnace's shade side."""
    return solid_emission("furnace_glow", (1.0, 0.36, 0.06)), solid_emission("furnace_hot", (1.0, 0.72, 0.24))


def _furnace_mouth(m, x, y, z, width=0.28, height=0.24, frame="dark_stone"):
    """An arched, glowing furnace mouth on a wall whose face is at `y` (facing -Y)."""
    glow, hot = _glow()
    box((width + 0.16, 0.08, height + 0.1), (x, y - 0.02, z + (height + 0.1) / 2), m[frame])
    cylinder((width + 0.16) / 2, 0.08, (x, y - 0.02, z + height + 0.1), m[frame], verts=16, rot=(math.radians(90), 0, 0))
    box((width, 0.04, height), (x, y - 0.05, z + height / 2), glow)
    cylinder(width / 2, 0.04, (x, y - 0.05, z + height), glow, verts=16, rot=(math.radians(90), 0, 0))
    box((width * 0.55, 0.02, height * 0.45), (x, y - 0.07, z + height * 0.25), hot)
    for k in (-1, 0, 1):  # iron grate bars
        box((0.02, 0.02, height + 0.06), (x + k * width * 0.3, y - 0.085, z + height / 2 + 0.03), m["metal"])
    # Embers spilled on the ground before the mouth.
    sphere(0.06, (x - 0.05, y - 0.16, 0.0), glow, scale=(1.4, 1.0, 0.35), subdiv=1)


def _stone_blocks(m, x, y, mat="cut_stone"):
    """A stack of dressed stone blocks: two rows of three, then two, then one."""
    size = (0.2, 0.17, 0.13)
    for row in (-1, 1):
        for k in range(3):
            box(size, (x + (k - 1) * 0.22, y + row * 0.1, 0.065), m[mat], rot=(0, 0, math.radians(4 * (k - 1) * row)))
    for k in range(2):
        box(size, (x + (k - 0.5) * 0.22, y, 0.195), m[mat], rot=(0, 0, math.radians(5 - 10 * k)))
    box(size, (x, y, 0.325), m[mat], rot=(0, 0, math.radians(8)))


def _ore_heap(m, x, y, seed, radius=0.26):
    """A heap of broken ore, with a few loose chunks around it."""
    heap = sphere(radius, (x, y, 0.0), m["rock"], scale=(1.15, 1.0, 0.75), subdiv=3)
    lumpy(heap, strength=0.07, size=0.15, seed=seed)
    for (dx, dy) in ((radius * 1.1, -radius * 0.6), (-radius * 0.9, -radius * 0.9), (radius * 0.3, -radius * 1.25)):
        chunk = sphere(0.055, (x + dx, y + dy, 0.035), m["dark_stone"], subdiv=1, smooth=False)
        lumpy(chunk, strength=0.02, size=0.05, seed=seed + 1)


def smelter():
    """A squat stone furnace under a slate roof, with a tall chimney, cut
    blocks stacked out front and a heap of ore waiting to be fired."""
    m = M()
    dirt_patch(1.0, 1.0, seed=57)
    box((1.2, 0.95, 0.1), (0.1, 0.3, 0.05), m["dark_stone"])
    box((1.1, 0.85, 0.55), (0.1, 0.3, 0.375), m["stone"])
    # Quoins at the front corners, so the masonry reads.
    for x in (-0.45, 0.65):
        for k in range(3):
            box((0.12 if k % 2 else 0.18, 0.12, 0.12), (x, -0.12, 0.17 + k * 0.17), m["cut_stone"])
    roof_hip(1.1, 0.85, 0.3, (0.1, 0.3, 0.65), m["slate"], overhang=0.08, ridge=0.4)
    # Chimney at the back, rising through the roof.
    box((0.3, 0.3, 0.95), (0.42, 0.5, 0.95), m["stone"])
    box((0.36, 0.36, 0.06), (0.42, 0.5, 1.45), m["dark_stone"])
    box((0.2, 0.2, 0.02), (0.42, 0.5, 1.48), m["window"])
    _furnace_mouth(m, -0.05, -0.125, 0.1)
    _stone_blocks(m, 0.45, -0.62)
    _ore_heap(m, -0.6, -0.55, seed=61)
    # Firewood for the furnace along the left wall.
    for k in range(3):
        cylinder(0.07, 0.6, (-0.68, 0.35, 0.07 + k * 0.12), m["bark"], verts=10, rot=(math.radians(90), 0, 0))
    _pennant(m, -0.85, 0.85)  # back left: the chimney hides the back right corner


def smelter_mediterranean():
    """A domed brick kiln with an arched mouth and a clay chimney."""
    m = M()
    dirt_patch(1.0, 1.0, seed=58)
    box((1.9, 1.9, 0.08), (0, 0, 0.04), m["stone"])
    cylinder(0.52, 0.4, (0.15, 0.35, 0.28), m["plaster"], verts=24)
    cylinder(0.54, 0.06, (0.15, 0.35, 0.49), m["marble"], verts=24)
    sphere(0.5, (0.15, 0.35, 0.52), m["roof_tile"], scale=(1, 1, 0.62), subdiv=3)
    cylinder(0.12, 0.62, (0.25, 0.45, 1.0), m["roof_tile"], verts=14, radius_top=0.09)
    cylinder(0.11, 0.05, (0.25, 0.45, 1.33), m["marble"], verts=14)
    # A marble porch around the mouth, proud of the curved wall.
    box((0.5, 0.2, 0.08), (0.15, -0.12, 0.08), m["marble"])
    _furnace_mouth(m, 0.15, -0.14, 0.12, frame="marble")
    _stone_blocks(m, 0.5, -0.65, mat="marble")
    _ore_heap(m, -0.55, -0.5, seed=62)
    for k in range(2):
        cylinder(0.08, 0.26, (-0.7 + k * 0.2, 0.45, 0.17), m["roof_tile"], verts=12, radius_top=0.04)
    _pennant(m, 0.85, 0.85)


def smelter_asian():
    """A clay furnace under a curved tile roof, its chimney rising through it,
    with ore carried in in baskets."""
    m = M()
    dirt_patch(1.0, 1.0, seed=59)
    box((1.2, 0.95, 0.14), (0.1, 0.3, 0.07), m["stone"])
    box((1.0, 0.8, 0.5), (0.1, 0.3, 0.39), m["plaster"])
    for x in (-0.4, 0.6):
        for y in (-0.1, 0.7):
            cylinder(0.04, 0.55, (x, y, 0.42), m["lacquer"], verts=8)
    roof_pagoda(1.0, 0.8, 0.36, (0.1, 0.3, 0.66), m["tile_dark"], overhang=0.2, flare=0.12, ridge=0.3)
    cylinder(0.13, 1.2, (0.42, 0.5, 0.8), m["dark_stone"], verts=12, radius_top=0.1)
    roof_pagoda(0.24, 0.24, 0.1, (0.42, 0.5, 1.42), m["tile_dark"], overhang=0.06, flare=0.04, ridge=0.02)
    _furnace_mouth(m, -0.05, -0.1, 0.14)
    _stone_blocks(m, 0.45, -0.62)
    # Ore heap and two baskets of ore.
    _ore_heap(m, -0.62, -0.42, seed=63, radius=0.22)
    for (x, y) in ((-0.3, -0.72), (-0.7, -0.05)):
        cylinder(0.12, 0.16, (x, y, 0.08), m["straw"], verts=12, radius_top=0.14)
        heap = sphere(0.12, (x, y, 0.16), m["rock"], scale=(1, 1, 0.5), subdiv=2)
        lumpy(heap, strength=0.03, size=0.06, seed=64)
    _nobori(m, -0.85, 0.85, 1.1)
