"""Procedural placeholder models: citizen, buildings, resource nodes.

Every model is built at the origin, standing on Z = 0, facing +X. These are
original low-poly stand-ins with painterly materials; AI-generated or
hand-made models can replace them later through the same render script.
"""

import math
import random

from kit import (
    box,
    cylinder,
    empty,
    lumpy,
    paint,
    roof_gable,
    roof_hip,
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
    }


def dirt_patch(radius_x, radius_y, seed=0, mat=None):
    """Low organic ground patch so buildings and nodes sit into the terrain."""
    m = mat or M()["dirt"]
    patch = cylinder(1.0, 0.012, (0, 0, 0.006), m, verts=32, smooth=False)
    patch.scale = (radius_x, radius_y, 1.0)
    lumpy(patch, strength=0.05, size=0.5, seed=seed)
    return patch


def portrait_ground():
    """Wide grass disc for portraits, just under the dirt patches."""
    return cylinder(40.0, 0.01, (0, 0, -0.006), M()["grass"], verts=48, smooth=False)


# Citizen ----------------------------------------------------------------------


class Citizen:
    """Rigid-part rig: pose() sets limb rotations per animation frame."""

    HIP_Z = 0.5
    SHOULDER_Z = 0.93

    def __init__(self):
        m = M()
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
        # Straw hat: wide brim plus crown, an easy-to-read silhouette.
        cylinder(0.2, 0.025, (0, 0, 1.215), m["straw"], verts=16, parent=b)
        cylinder(0.11, 0.09, (0, 0, 1.27), m["straw"], verts=16, radius_top=0.07, parent=b)
        cylinder(0.112, 0.025, (0, 0, 1.24), m["team"], verts=16, parent=b)  # hat band

        # Legs (pivot at the hip)
        self.legs = []
        for side in (-1, 1):
            pivot = empty(f"hip{side}", (0, 0.085 * side, self.HIP_Z), parent=self.root)
            cylinder(0.06, 0.44, (0, 0, -0.22), m["trousers"], parent=pivot)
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
    dirt_patch(1.75, 1.3, seed=2)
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


def berry_bush():
    m = M()
    rng = random.Random(7)
    for i, (x, y, r) in enumerate([(0, 0, 0.36), (0.22, 0.15, 0.26), (-0.2, 0.18, 0.24), (0.1, -0.22, 0.24)]):
        bush = sphere(r, (x, y, r * 0.75), m["leaf"], scale=(1, 1, 0.8), subdiv=3)
        lumpy(bush, strength=0.08, size=0.2, seed=40 + i)
    for _ in range(22):
        a = rng.uniform(0, 2 * math.pi)
        z = rng.uniform(0.1, 0.55)
        r = 0.36 * math.sqrt(max(0.0, 1 - ((z - 0.3) / 0.36) ** 2)) + 0.05
        sphere(0.04, (math.cos(a) * r, math.sin(a) * r, z), m["berry"], subdiv=1)
    for x, y in ((0.45, -0.25), (-0.4, -0.3)):
        cylinder(0.12, 0.12, (x, y, 0.06), m["sack"], verts=10, radius_top=0.1)  # baskets
        for k in range(5):
            sphere(0.035, (x + rng.uniform(-0.06, 0.06), y + rng.uniform(-0.06, 0.06), 0.13), m["berry"], subdiv=1)


def gold_mine():
    m = M()
    rng = random.Random(11)
    dirt_patch(1.0, 0.9, seed=3)
    for i, (x, y, r) in enumerate([(0, 0, 0.5), (0.4, 0.3, 0.34), (-0.35, 0.3, 0.32), (0.3, -0.38, 0.28)]):
        rock = sphere(r, (x, y, r * 0.55), m["rock"], scale=(1, 1, 0.8), subdiv=2)
        lumpy(rock, strength=0.16, size=0.35, seed=60 + i)
    # Gold veins on the camera-facing side (the camera looks from -X, -Y).
    for _ in range(16):
        a = rng.uniform(math.pi * 0.95, math.pi * 1.55)
        d = rng.uniform(0.3, 0.6)
        z = rng.uniform(0.08, 0.45)
        sphere(rng.uniform(0.07, 0.13), (math.cos(a) * d, math.sin(a) * d, z), m["gold"], subdiv=1, smooth=False)
    # Mine-cart rails and a timber frame to read as a working mine
    box((0.08, 0.6, 0.06), (-0.55, -0.45, 0.05), m["timber"])
    for y in (-0.7, -0.45, -0.2):
        box((0.3, 0.05, 0.03), (-0.55, y, 0.08), m["wood"])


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
