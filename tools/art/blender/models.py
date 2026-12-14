"""Procedural placeholder models: citizen, buildings, resource nodes.

Every model is built at the origin, standing on Z = 0, facing +X. These are
original low-poly stand-ins with painterly materials; AI-generated or
hand-made models can replace them later through the same render script.
"""

import math
import random

import fields
import flora
from mathutils import Euler, Matrix, Vector
from kit import (
    box,
    crag,
    cylinder,
    empty,
    fading_pad,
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
        "dirt": paint("dirt", (0.3, 0.24, 0.16), (0.2, 0.15, 0.1), scale=7),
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
    """Trodden ground under a building: its footprint (half sides in tiles)
    and no further, softened just inside its edge. The game runs a ring of
    road right up to the walls, so the ground beyond is the road's. `seed`
    is kept so callers stay unchanged."""
    m = mat or M()["dirt"]
    return fading_pad(half_x, half_y, m, fade=0.12, opacity=0.85)


def portrait_ground():
    """Wide grass disc for portraits, just under the dirt patches."""
    return cylinder(40.0, 0.01, (0, 0, -0.006), M()["grass"], verts=48, smooth=False)


# Citizen ----------------------------------------------------------------------


def _clamp(v, lo=-1.0, hi=1.0):
    return max(lo, min(hi, v))


def _smooth(k):
    k = _clamp(k, 0.0, 1.0)
    return k * k * (3 - 2 * k)


def _lerp(a, b, k):
    return a + (b - a) * k


def _loop(keys, t):
    """A smooth closed path through `keys` [(t, value)] (t rising in [0, 1)):
    Catmull-Rom through the values, the last joining the first."""
    n = len(keys)
    t %= 1.0
    if t < keys[0][0]:
        t += 1.0
    i = max(j for j in range(n) if keys[j][0] <= t)
    t0, t1 = keys[i][0], keys[(i + 1) % n][0] + (1.0 if i + 1 == n else 0.0)
    u = (t - t0) / (t1 - t0)
    p0, p1, p2, p3 = (keys[(i + k) % n][1] for k in (-1, 0, 1, 2))
    return 0.5 * (2 * p1 + (p2 - p0) * u + (2 * p0 - 5 * p1 + 4 * p2 - p3) * u * u + (3 * p1 - p0 - 3 * p2 + p3) * u * u * u)


def show(obj, shown):
    """Show or hide an object and everything parented to it."""
    for o in (obj, *obj.children_recursive):
        o.hide_render = not shown


class ToyCitizen:
    """Rigid-part rig: pose() sets limb rotations per animation frame.

    Built at stocky, storybook proportions; the map's citizens use
    `Citizen`, the same rig at a real adult's proportions. The scholar's
    portrait still uses this one.

    Parts hang off three kinds of parent so they move with the animation: the
    body (torso, head, hat, belt), the hip pivots (legs and feet) and the
    shoulder pivots (sleeves, hands and the tool). Cloth that takes the
    player's colour uses the `team` material; trims stay a fixed colour so
    they read against any team colour.
    """

    HIP_Z = 0.5
    SHOULDER_Z = 0.93
    # Each shoulder's distance from the middle, and where the hand is on
    # the arm (from the shoulder).
    SHOULDER_Y = 0.205
    HAND = (0.004, 0.0, -0.412)

    def __init__(self, culture="european", boat=True):
        m = M()
        self.culture = culture
        self.root = empty("citizen")
        self.body = empty("body", parent=self.root)
        asian = culture == "asian"
        # Non-team accents: hems, cuffs, collars and sashes.
        self.trim = {
            "european": paint("cit_trim", (0.46, 0.33, 0.2), (0.3, 0.2, 0.12), scale=8),
            "mediterranean": paint("cit_trim_ochre", (0.86, 0.64, 0.28), (0.64, 0.44, 0.16), scale=8),
            "asian": paint("cit_trim_ink", (0.2, 0.21, 0.28), (0.12, 0.12, 0.17), scale=8),
        }[culture]
        self.hair = self._hair(m)
        # Knee and elbow pivots, for rigs whose legs and arms bend
        # (`Citizen`); the toy's limbs are rigid.
        self.knees, self.elbows = [], []
        self._torso(m)
        self._head(m)
        self._legs(m)
        self._arms(m)
        self._tool(m)
        # Props for building work, by animation name, shown only in it.
        self.kits = {}
        self._kits(m)
        self.boat, self.oars = [], []
        if boat:
            self._boat(m)

    def _kits(self, m):
        pass

    def _hair(self, m):
        if self.culture == "asian":
            return paint("cit_hair_black", (0.14, 0.12, 0.12), (0.07, 0.06, 0.06))
        return m["hair"]

    def _torso(self, m):
        b, culture, trim = self.body, self.culture, self.trim
        cylinder(0.215, 0.2, (0, 0, 0.52), m["team"], radius_top=0.17, parent=b)  # skirt flare
        cylinder(0.18, 0.46, (0, 0, 0.74), m["team"], radius_top=0.15, parent=b)  # tunic
        sphere(0.16, (0, 0, 0.94), m["team"], scale=(0.95, 1.25, 0.55), parent=b)  # shoulders
        cylinder(0.05, 0.07, (0, 0, 1.02), m["skin"], parent=b)  # neck
        ring(0.066, 0.022, (0, 0, 1.012), trim, parent=b)  # collar
        hem_z, hem_r = 0.43, 0.212
        if culture == "mediterranean":
            # Longer tunic, so the hem drops lower and wider.
            cylinder(0.24, 0.16, (0, 0, 0.43), m["team"], radius_top=0.2, parent=b)
            hem_z, hem_r = 0.36, 0.236
        # Pleats: soft folds around the skirt, leaning in with its flare.
        for i in range(8):
            a = (i + 0.5) * 2.0 * math.pi / 8
            r = hem_r - 0.016
            cylinder(
                0.02,
                0.17,
                (r * math.cos(a), r * math.sin(a), hem_z + 0.08),
                m["team"],
                verts=8,
                radius_top=0.004,
                rot=(0, -0.24, a),
                parent=b,
            )
        ring(hem_r, 0.016, (0, 0, hem_z + 0.008), trim, parent=b)  # hem band

        if culture == "asian":
            # Crossed lapel and a wide cloth sash knotted at the side, with a
            # gourd flask hanging from it.
            box((0.016, 0.05, 0.32), (0.148, 0.01, 0.845), trim, rot=(-0.4, 0, 0), parent=b)  # lapel
            cylinder(0.186, 0.085, (0, 0, 0.62), trim, parent=b)
            sphere(0.032, (0.07, 0.17, 0.63), trim, scale=(1.0, 0.7, 0.8), parent=b)
            box((0.03, 0.018, 0.12), (0.07, 0.185, 0.56), trim, rot=(0.15, 0, 0), parent=b)
            gourd = paint("cit_gourd", (0.78, 0.6, 0.3), (0.56, 0.4, 0.18), scale=6)
            sphere(0.042, (-0.06, -0.19, 0.5), gourd, parent=b)
            sphere(0.03, (-0.06, -0.19, 0.565), gourd, parent=b)
            cylinder(0.01, 0.03, (-0.06, -0.19, 0.605), m["wood"], verts=6, parent=b)
        else:
            cylinder(0.183, 0.05, (0, 0, 0.62), m["leather"], parent=b)  # belt
            # Brass buckle: a frame with the strap showing through.
            box((0.016, 0.07, 0.06), (0.183, 0.0, 0.62), m["gold"], parent=b)
            box((0.018, 0.034, 0.03), (0.186, 0.0, 0.62), m["leather"], parent=b)
            # Pouch on the right hip, with a flap and a button.
            box((0.08, 0.05, 0.09), (0.05, -0.19, 0.565), m["leather"], parent=b)
            box((0.084, 0.056, 0.036), (0.05, -0.192, 0.6), m["door"], parent=b)
            sphere(0.01, (0.05, -0.222, 0.588), m["gold"], parent=b)
        if culture == "european":
            # Laced V neck and a knife on the left hip.
            # Linen undershirt showing in the V, edged in trim and laced.
            cylinder(0.062, 0.02, (0.138, 0.0, 0.982), m["sack"], verts=3, rot=(0, math.pi / 2, 0), parent=b)
            for side in (-1, 1):
                box((0.02, 0.018, 0.1), (0.142, 0.027 * side, 0.968), trim, rot=(-0.5 * side, 0, 0), parent=b)
            box((0.01, 0.034, 0.008), (0.15, 0.0, 0.968), m["leather"], parent=b)  # lace
            box((0.035, 0.025, 0.15), (0.03, 0.19, 0.52), m["door"], rot=(-0.12, 0, 0), parent=b)
            cylinder(0.014, 0.06, (0.03, 0.188, 0.63), m["wood"], verts=6, parent=b)
        elif culture == "mediterranean":
            # Short cloak over the back, pinned with a brooch, and its folds.
            cloak = m["sack"]
            sphere(0.17, (-0.08, 0, 0.88), cloak, scale=(0.55, 1.25, 0.9), parent=b)
            sphere(0.15, (-0.11, 0, 0.74), cloak, scale=(0.4, 1.12, 1.0), parent=b)  # lower drape
            sphere(0.028, (0.1, 0.13, 0.98), m["gold"], parent=b)  # brooch

    def _head(self, m):
        b, culture, hair = self.body, self.culture, self.hair
        skin = m["skin"]
        eye = paint("cit_eye", (0.09, 0.07, 0.06), (0.04, 0.03, 0.03), roughness=0.4)
        lip = paint("cit_lip", (0.66, 0.38, 0.32), (0.52, 0.28, 0.23), scale=3)
        brow = paint("cit_brow", (0.12, 0.1, 0.1), (0.06, 0.05, 0.05)) if culture == "asian" else paint(
            "cit_brow", (0.26, 0.16, 0.1), (0.17, 0.1, 0.06)
        )
        sphere(0.115, (0.0, 0, 1.13), skin, scale=(1.0, 0.95, 1.05), parent=b)
        sphere(0.022, (0.118, 0, 1.118), skin, scale=(1.1, 0.85, 1.3), parent=b)  # nose
        for side in (-1, 1):
            sphere(0.026, (-0.005, 0.107 * side, 1.125), skin, scale=(0.6, 0.5, 1.0), parent=b)  # ear
            sphere(0.017, (0.1, 0.042 * side, 1.142), eye, scale=(0.7, 1.0, 1.2), parent=b)
            brow_obj = sphere(0.024, (0.1, 0.045 * side, 1.172), brow, scale=(0.35, 1.0, 0.32), parent=b)
            brow_obj.rotation_euler = (-0.2 * side, 0, 0)
        box((0.014, 0.042, 0.012), (0.104, 0.0, 1.078), lip, parent=b)  # mouth

        # Hair: a cap tipped back so the forehead shows, and fuller at the nape.
        cap = sphere(0.122, (-0.018, 0, 1.17), hair, scale=(1.0, 1.0, 0.78), parent=b)
        cap.rotation_euler = (0, -0.42, 0)
        sphere(0.088, (-0.06, 0, 1.1), hair, scale=(0.85, 1.18, 1.0), parent=b)  # nape
        self._hat(m)

    def _hat(self, m):
        b, culture, hair = self.body, self.culture, self.hair
        straw = m["straw"]
        if culture == "mediterranean":
            # Bare head of short curls above a team headband.
            ring(0.118, 0.014, (0, 0, 1.18), m["team"], parent=b)
            for i in range(9):
                a = math.pi * (0.2 + 1.6 * i / 8)
                sphere(0.032, (-0.02 + 0.1 * math.cos(a), 0.1 * math.sin(a), 1.205), hair, subdiv=1, parent=b)
            for i in range(5):
                a = math.pi * (0.7 + 0.6 * i / 4)
                sphere(0.03, (-0.02 + 0.1 * math.cos(a), 0.1 * math.sin(a), 1.12), hair, subdiv=1, parent=b)
            sphere(0.07, (-0.02, 0, 1.24), hair, scale=(1.1, 1.1, 0.55), subdiv=2, parent=b)
        elif culture == "asian":
            # Conical straw hat with woven ribs, a rim, a knob and a team band.
            dark_straw = paint("cit_straw_dark", (0.62, 0.48, 0.24), (0.44, 0.32, 0.14), scale=14)
            cylinder(0.27, 0.13, (0, 0, 1.27), straw, verts=20, radius_top=0.02, parent=b)
            cylinder(0.2, 0.02, (0, 0, 1.245), m["team"], verts=20, radius_top=0.19, parent=b)
            ring(0.268, 0.009, (0, 0, 1.207), dark_straw, segments=32, parent=b)
            for i in range(10):
                a = i * 2.0 * math.pi / 10
                cylinder(
                    0.006,
                    0.27,
                    (0.148 * math.cos(a), 0.148 * math.sin(a), 1.273),
                    dark_straw,
                    verts=5,
                    rot=(0, -math.radians(62.5), a),
                    parent=b,
                )
            sphere(0.024, (0, 0, 1.335), dark_straw, parent=b)
            # Chin cords.
            for side in (-1, 1):
                cylinder(0.006, 0.12, (0.04, 0.09 * side, 1.12), dark_straw, verts=5, rot=(0.35 * side, 0.3, 0), parent=b)
        else:
            # Straw hat: wide brim with a rolled edge, crown and a band.
            cylinder(0.2, 0.025, (0, 0, 1.215), straw, verts=20, parent=b)
            ring(0.198, 0.012, (0, 0, 1.222), straw, segments=32, parent=b)
            cylinder(0.11, 0.09, (0, 0, 1.27), straw, verts=16, radius_top=0.07, parent=b)
            sphere(0.074, (0, 0, 1.31), straw, scale=(1.0, 1.0, 0.35), parent=b)  # domed top
            cylinder(0.112, 0.025, (0, 0, 1.24), m["team"], verts=16, parent=b)  # hat band
            # A feather tucked in the band.
            feather = paint("cit_feather", (0.7, 0.36, 0.2), (0.48, 0.22, 0.12), scale=10)
            plume = sphere(0.064, (-0.05, 0.1, 1.29), feather, scale=(0.12, 0.22, 1.0), parent=b)
            plume.rotation_euler = (0.5, -0.5, 0)

    def _legs(self, m):
        culture, trim = self.culture, self.trim
        self.legs = []
        for side in (-1, 1):
            p = empty(f"hip{side}", (0, 0.085 * side, self.HIP_Z), parent=self.root)
            if culture == "mediterranean":
                # Bare calves and laced sandals.
                cylinder(0.055, 0.44, (0, 0, -0.22), m["skin"], radius_top=0.062, parent=p)
                box((0.18, 0.09, 0.024), (0.035, 0, -0.478), m["leather"], parent=p)  # sole
                box((0.13, 0.07, 0.05), (0.03, 0, -0.445), m["skin"], parent=p)  # foot
                sphere(0.036, (0.095, 0, -0.448), m["skin"], scale=(1.0, 1.0, 0.65), parent=p)  # toes
                box((0.02, 0.078, 0.03), (0.075, 0, -0.44), m["leather"], parent=p)  # toe strap
                for z in (-0.41, -0.35, -0.29):
                    ring(0.057 + 0.007 * (z + 0.44) / 0.44, 0.01, (0, 0, z), m["leather"], parent=p)
            elif culture == "asian":
                # Indigo trousers, pale shin wraps, dark socks and straw sandals.
                cylinder(0.06, 0.44, (0, 0, -0.22), m["indigo"], parent=p)
                wrap = m["paper"]
                cylinder(0.067, 0.2, (0, 0, -0.34), wrap, radius_top=0.064, parent=p)
                for z in (-0.27, -0.4):
                    ring(0.066, 0.009, (0, 0, z), trim, parent=p)
                box((0.14, 0.075, 0.055), (0.03, 0, -0.445), trim, parent=p)  # sock
                sphere(0.038, (0.09, 0, -0.45), trim, scale=(1.0, 1.0, 0.7), parent=p)
                box((0.185, 0.09, 0.024), (0.035, 0, -0.481), m["straw"], parent=p)  # sandal
                box((0.02, 0.08, 0.022), (0.07, 0, -0.435), m["straw"], parent=p)  # thong
            else:
                # Trousers tucked into turned-down boots.
                cylinder(0.06, 0.44, (0, 0, -0.22), m["trousers"], parent=p)
                boot = m["leather"]
                cylinder(0.066, 0.16, (0, 0, -0.37), boot, radius_top=0.07, parent=p)
                ring(0.07, 0.016, (0, 0, -0.29), m["door"], parent=p)  # cuff
                box((0.15, 0.085, 0.07), (0.035, 0, -0.452), boot, parent=p)
                sphere(0.043, (0.1, 0, -0.455), boot, scale=(1.1, 1.0, 0.75), parent=p)  # toe
                box((0.18, 0.092, 0.02), (0.04, 0, -0.485), m["door"], parent=p)  # sole
            self.legs.append(p)

    def _arms(self, m):
        trim, skin = self.trim, m["skin"]
        short = self.culture == "mediterranean"
        self.arms = []
        for side in (-1, 1):
            p = empty(f"shoulder{side}", (0, self.SHOULDER_Y * side, self.SHOULDER_Z), parent=self.body)
            if short:
                # Short sleeves over a bare upper arm.
                cylinder(0.052, 0.13, (0, 0, -0.055), m["team"], parent=p)
                ring(0.05, 0.013, (0, 0, -0.118), trim, parent=p)
                cylinder(0.042, 0.1, (0, 0, -0.165), skin, parent=p)
            else:
                cylinder(0.05, 0.22, (0, 0, -0.1), m["team"], parent=p)  # sleeve
                ring(0.048, 0.015, (0, 0, -0.203), trim, parent=p)  # cuff
            cylinder(0.04, 0.2, (0, 0, -0.29), skin, radius_top=0.042, parent=p)  # forearm
            # Hand: palm and fingers in one mitten, with the thumb forward.
            sphere(0.045, (0.004, 0, -0.412), skin, scale=(0.85, 0.72, 1.18), parent=p)
            sphere(0.019, (0.034, -0.014 * side, -0.392), skin, scale=(1.0, 1.0, 1.3), parent=p)
            self.arms.append(p)

    def _tool(self, m):
        # Axe in the right hand, shown only while gathering.
        hand = self.arms[0]
        steel = paint("cit_steel", (0.62, 0.64, 0.68), (0.4, 0.42, 0.46), roughness=0.4, metallic=0.6)
        edge = paint("cit_edge", (0.92, 0.94, 0.96), (0.74, 0.77, 0.8), roughness=0.3, metallic=0.5)
        self.tool = [
            cylinder(0.018, 0.56, (0.0, 0.0, -0.6), m["wood"], verts=8, parent=hand),  # haft
            cylinder(0.022, 0.06, (0.0, 0.0, -0.48), m["leather"], verts=8, parent=hand),  # grip wrap
            sphere(0.025, (0.0, 0.0, -0.318), m["wood"], subdiv=1, parent=hand),  # butt knob
            box((0.06, 0.042, 0.08), (0.0, 0.0, -0.82), steel, parent=hand),  # eye
            box((0.034, 0.034, 0.05), (-0.044, 0.0, -0.82), steel, parent=hand),  # poll
            box((0.08, 0.02, 0.1), (0.068, 0.0, -0.82), steel, parent=hand),  # cheek
            box((0.016, 0.016, 0.16), (0.11, 0.0, -0.82), edge, parent=hand),  # bit
        ]

    # Rowing: the hips rest on the thwart at this height, in a boat about 1.1
    # tiles long on the map (the rig is drawn at 0.85 scale).
    ROW_SEAT = 0.15

    def _boat(self, m):
        """A small rowboat with two oars, shown only in the `row` animation.
        The citizen sits amidships facing the bow (+X) and pushes the oars."""
        m = BM()
        bm = boat_mats(m)
        root = self.root
        hull = Hull(1.36, 0.6, 0.18, rise=(0.05, 0.08), transom=0.42, rake=(0.86, 0.8), deck=(0.1, 0.16), x0=0.06)
        self.hull = hull
        body, foam = hull.build(m, bm, parent=root, rail=m["team"], ribs=(-0.32, -0.16, 0.16, 0.34, 0.5))
        self.boat = [body, foam]
        # Thwarts: the rower's seat amidships and one at the stern.
        for x, z in ((0.0, self.ROW_SEAT - 0.035), (-0.42, 0.13)):
            w = hull.inner_half(x, z) * 2 + 0.01
            self.boat.append(box((0.1, w, 0.025), (x, 0, z), bm["deck"], parent=root))
            for sgn in (-1, 1):  # knees bracing the thwart to the side
                self.boat.append(box((0.06, 0.03, 0.06), (x, sgn * (w / 2 - 0.02), z - 0.04), m["timber"], parent=root))
        # Cargo in the stern: a tied sack and a small keg.
        self.boat.append(sphere(0.075, (-0.48, 0.07, 0.17), m["sack"], scale=(1.0, 0.8, 0.75), parent=root))
        self.boat.append(ring(0.03, 0.009, (-0.48, 0.07, 0.22), m["rope"], parent=root, segments=10))
        keg = cylinder(0.05, 0.1, (-0.47, -0.09, 0.15), m["wood"], verts=10, rot=(0, math.radians(90), 0), parent=root)
        self.boat.append(keg)
        for dx in (-0.035, 0.035):
            self.boat.append(ring(0.051, 0.006, (-0.47 + dx, -0.09, 0.15), m["iron"], rot=(0, math.radians(90), 0), parent=root, segments=10))
        # A coil of rope on the bow deck.
        self.boat.append(ring(0.04, 0.012, (0.6, 0.0, hull.top(0.6) + 0.004), m["rope"], parent=root, segments=12))
        self.boat.append(ring(0.026, 0.011, (0.6, 0.0, hull.top(0.6) + 0.016), m["rope"], parent=root, segments=10))
        # Rowlocks: thole pins on the gunwale, and the oars.
        self.oars = []
        x_lock = 0.24
        for side in (1, -1):
            y = side * (hull.half(x_lock) + 0.004)
            z = hull.top(x_lock) + 0.03
            for dx in (-0.035, 0.035):
                self.boat.append(cylinder(0.01, 0.06, (x_lock + dx, y, z - 0.01), m["timber"], verts=6, parent=root))
            self.oars.append(Oar(m, (x_lock, y, z), side, 0.86, 0.21, blade=(0.19, 0.08), parent=root))
        # Bow wave, wake and the splash where each blade bites.
        self.boat.append(wake(hull, bm["foam"], parent=root, bow=0.42, stern=0.36, spread=0.13))
        self.splashes = [sphere(0.07, (0, 0, 0), bm["foam"], scale=(1.0, 1.0, 0.18), subdiv=2, parent=root) for _ in self.oars]
        self.boat += self.splashes
        self.boat.append(water_cut(parent=root))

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

    def _sit(self, seat, lean, twist=0.0):
        """Sit with the hips at height `seat`, leaning `lean` (radians,
        forward positive) about the hips, and the body turned `twist` about
        the vertical (left positive)."""
        hip = Vector((0, 0, self.HIP_Z))
        turn = Euler((0, lean, twist)).to_matrix()
        self.body.location = hip + Vector((0, 0, seat - self.HIP_Z)) - turn @ hip
        self.body.rotation_euler = (0, lean, twist)
        for leg in self.legs:
            leg.location.z = seat

    def _reach(self, side, target):
        """Swing the arm on `side` (-1 right, 1 left) to point its hand at
        `target`, in the root's coordinates."""
        arm = self.arms[0 if side < 0 else 1]
        local = Matrix.Rotation(-self.body.rotation_euler[1], 3, "Y") @ (Vector(target) - Vector(self.body.location))
        v = (local - Vector((0, self.SHOULDER_Y * side, self.SHOULDER_Z))).normalized()
        arm.rotation_euler = (math.asin(max(-1.0, min(1.0, v.y))), math.atan2(-v.x, -v.z), 0)

    def _row(self, t):
        """Push-rowing facing the bow: the blades bite and sweep aft while
        the rower leans into the stroke, then lift, feather and swing forward."""
        if t < 0.55:
            e = 0.5 - 0.5 * math.cos(math.pi * t / 0.55)
            sweep, lean = -0.54 + 1.09 * e, -0.04 + 0.3 * e
        else:
            e = 0.5 - 0.5 * math.cos(math.pi * (t - 0.55) / 0.45)
            sweep, lean = 0.55 - 1.09 * e, 0.26 - 0.3 * e
        depth = max(0.0, min(1.0, (t + 0.06) / 0.12, (0.6 - t) / 0.1))
        dip = 0.06 + 0.26 * depth
        for oar in self.oars:
            oar.pose(sweep, dip, 0.0 if depth > 0.2 else 1.0)
        self._sit(self.ROW_SEAT, lean)
        for leg in self.legs:
            leg.rotation_euler = (0, -1.42, 0)
        for oar in self.oars:
            self._reach(oar.side, oar.handle())
        for oar, splash in zip(self.oars, self.splashes):
            tip = oar.blade_tip()
            splash.location = (tip.x, tip.y, 0.0)
            splash.scale = (0.6 + 0.6 * depth,) * 2 + (1.0,)
            splash.hide_render = depth < 0.4

    def pose(self, anim, t):
        """t in [0, 1): phase within the looping animation."""
        s = math.sin(2 * math.pi * t)
        for part in self.tool:
            part.hide_render = anim != "gather"
        # Hiding an object doesn't hide its children (the wake's foam), so
        # hide each part's whole tree.
        for part in self.boat:
            for obj in (part, *part.children_recursive):
                obj.hide_render = anim != "row"
        for oar in self.oars:
            oar.hide(anim != "row")
        for leg in self.legs:
            leg.location.z = self.HIP_Z
        if anim == "row":
            self._row(t)
        elif anim == "idle":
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



class Citizen(ToyCitizen):
    """A citizen at a real adult's proportions: about seven and a half heads
    tall, legs half the height, narrow shoulders and slim limbs. The same
    rig, parts and clothing as `ToyCitizen`, so every animation carries
    over, with knees and elbows that bend: each shin and foot hangs off a
    knee pivot under its hip, each forearm and hand off an elbow pivot under
    its shoulder.

    Builders saw or hammer (`saw`, `hammer`), each with props that only show
    in that animation; the walk is a jog."""

    HIP_Z = 0.66
    SHOULDER_Z = 1.08
    SHOULDER_Y = 0.16
    HAND = (0.003, 0.0, -0.51)
    # Hip to knee and knee to the sole; shoulder to elbow and elbow to the
    # middle of the hand.
    KNEE, SHIN = 0.31, 0.35
    ELBOW, FOREARM = 0.255, 0.255
    # Whether it builds, so it needs the saw and the hammer.
    BUILDS = True
    HEAD = 1.25
    # The toy's head was at 1.13 with radius 0.115: hats scale to fit.
    _HAT = 0.088 / 0.115

    def _hz(self, z):
        """A height on the toy's head and hat, on this head."""
        return self.HEAD + (z - 1.13) * self._HAT

    def _torso(self, m):
        b, culture, trim = self.body, self.culture, self.trim
        team = m["team"]
        cylinder(0.142, 0.16, (0, 0, 0.67), team, verts=20, radius_top=0.12, parent=b)  # skirt below the belt
        cylinder(0.122, 0.34, (0, 0, 0.91), team, verts=20, radius_top=0.112, parent=b)  # tunic
        sphere(0.118, (0, 0, 1.055), team, scale=(0.82, 1.42, 0.42), parent=b)  # shoulders
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        ring(0.046, 0.014, (0, 0, 1.115), trim, parent=b)  # collar
        hem_z, hem_r = 0.595, 0.142
        if culture == "mediterranean":
            cylinder(0.158, 0.13, (0, 0, 0.555), team, verts=20, radius_top=0.14, parent=b)
            hem_z, hem_r = 0.495, 0.158
        for i in range(10):
            a = (i + 0.5) * 2.0 * math.pi / 10
            r = hem_r - 0.01
            cylinder(0.012, 0.14, (r * math.cos(a), r * math.sin(a), hem_z + 0.07), team, verts=8, radius_top=0.003, rot=(0, -0.2, a), parent=b)
        ring(hem_r, 0.011, (0, 0, hem_z + 0.006), trim, parent=b)
        if culture == "asian":
            box((0.012, 0.036, 0.24), (0.108, 0.008, 0.97), trim, rot=(-0.4, 0, 0), parent=b)  # lapel
            cylinder(0.126, 0.065, (0, 0, 0.8), trim, verts=20, parent=b)  # sash
            sphere(0.024, (0.05, 0.12, 0.8), trim, scale=(1.0, 0.7, 0.8), parent=b)
            box((0.022, 0.014, 0.09), (0.05, 0.13, 0.75), trim, rot=(0.15, 0, 0), parent=b)
            gourd = paint("cit_gourd", (0.78, 0.6, 0.3), (0.56, 0.4, 0.18), scale=6)
            sphere(0.03, (-0.045, -0.135, 0.72), gourd, parent=b)
            sphere(0.022, (-0.045, -0.135, 0.765), gourd, parent=b)
        else:
            cylinder(0.126, 0.04, (0, 0, 0.8), m["leather"], verts=20, parent=b)  # belt
            box((0.012, 0.05, 0.044), (0.126, 0.0, 0.8), m["gold"], parent=b)  # buckle
            box((0.014, 0.024, 0.022), (0.128, 0.0, 0.8), m["leather"], parent=b)
            box((0.058, 0.036, 0.066), (0.035, -0.135, 0.755), m["leather"], parent=b)  # pouch
            box((0.062, 0.04, 0.026), (0.035, -0.137, 0.782), m["door"], parent=b)
        if culture == "european":
            cylinder(0.045, 0.016, (0.1, 0.0, 1.09), m["sack"], verts=3, rot=(0, math.pi / 2, 0), parent=b)  # undershirt
            for side in (-1, 1):
                box((0.014, 0.013, 0.08), (0.104, 0.02 * side, 1.075), trim, rot=(-0.5 * side, 0, 0), parent=b)
            box((0.026, 0.018, 0.11), (0.02, 0.135, 0.73), m["door"], rot=(-0.12, 0, 0), parent=b)  # knife
            cylinder(0.01, 0.045, (0.02, 0.134, 0.81), m["wood"], verts=6, parent=b)
        elif culture == "mediterranean":
            cloak = m["sack"]
            sphere(0.12, (-0.058, 0, 1.0), cloak, scale=(0.5, 1.3, 0.95), parent=b)
            sphere(0.105, (-0.08, 0, 0.86), cloak, scale=(0.38, 1.15, 1.05), parent=b)
            sphere(0.02, (0.075, 0.095, 1.075), m["gold"], parent=b)  # brooch

    def _head(self, m):
        b, culture, hair = self.body, self.culture, self.hair
        skin = m["skin"]
        h = self.HEAD
        eye = paint("cit_eye", (0.09, 0.07, 0.06), (0.04, 0.03, 0.03), roughness=0.4)
        lip = paint("cit_lip", (0.6, 0.36, 0.3), (0.5, 0.28, 0.23), scale=3)
        brow = paint("cit_brow", (0.12, 0.1, 0.1), (0.06, 0.05, 0.05)) if culture == "asian" else paint(
            "cit_brow", (0.26, 0.16, 0.1), (0.17, 0.1, 0.06)
        )
        sphere(0.088, (0.0, 0, h), skin, scale=(0.96, 0.86, 1.12), parent=b)  # skull and face
        sphere(0.05, (0.03, 0, h - 0.06), skin, scale=(1.0, 1.2, 0.8), parent=b)  # jaw
        sphere(0.016, (0.086, 0, h - 0.008), skin, scale=(1.1, 0.8, 1.4), parent=b)  # nose
        for side in (-1, 1):
            sphere(0.018, (-0.004, 0.077 * side, h - 0.004), skin, scale=(0.6, 0.5, 1.0), parent=b)  # ear
            sphere(0.0115, (0.074, 0.03 * side, h + 0.012), eye, scale=(0.7, 1.0, 1.0), parent=b)
            brow_obj = sphere(0.016, (0.077, 0.032 * side, h + 0.034), brow, scale=(0.35, 1.0, 0.32), parent=b)
            brow_obj.rotation_euler = (-0.2 * side, 0, 0)
        box((0.01, 0.03, 0.008), (0.078, 0.0, h - 0.045), lip, parent=b)  # mouth
        cap = sphere(0.092, (-0.014, 0, h + 0.03), hair, scale=(1.0, 0.92, 0.74), parent=b)
        cap.rotation_euler = (0, -0.42, 0)
        sphere(0.064, (-0.045, 0, h - 0.025), hair, scale=(0.85, 1.12, 1.0), parent=b)  # nape
        self._hat(m)

    def _hat(self, m):
        b, culture, hair = self.body, self.culture, self.hair
        straw = m["straw"]
        H, R = self._hz, (lambda r: r * self._HAT)
        if culture == "mediterranean":
            ring(R(0.118), R(0.014), (0, 0, H(1.18)), m["team"], parent=b)
            for i in range(9):
                a = math.pi * (0.2 + 1.6 * i / 8)
                sphere(R(0.032), (R(-0.02 + 0.1 * math.cos(a)), R(0.1 * math.sin(a)), H(1.205)), hair, subdiv=1, parent=b)
            for i in range(5):
                a = math.pi * (0.7 + 0.6 * i / 4)
                sphere(R(0.03), (R(-0.02 + 0.1 * math.cos(a)), R(0.1 * math.sin(a)), H(1.12)), hair, subdiv=1, parent=b)
            sphere(R(0.07), (R(-0.02), 0, H(1.24)), hair, scale=(1.1, 1.1, 0.55), subdiv=2, parent=b)
        elif culture == "asian":
            dark_straw = paint("cit_straw_dark", (0.62, 0.48, 0.24), (0.44, 0.32, 0.14), scale=14)
            cylinder(R(0.27), R(0.13), (0, 0, H(1.27)), straw, verts=24, radius_top=R(0.02), parent=b)
            cylinder(R(0.2), R(0.02), (0, 0, H(1.245)), m["team"], verts=24, radius_top=R(0.19), parent=b)
            ring(R(0.268), R(0.009), (0, 0, H(1.207)), dark_straw, segments=32, parent=b)
            for i in range(12):
                a = i * 2.0 * math.pi / 12
                cylinder(R(0.006), R(0.27), (R(0.148 * math.cos(a)), R(0.148 * math.sin(a)), H(1.273)), dark_straw, verts=5, rot=(0, -math.radians(62.5), a), parent=b)
            sphere(R(0.024), (0, 0, H(1.335)), dark_straw, parent=b)
        else:
            cylinder(R(0.2), R(0.025), (0, 0, H(1.215)), straw, verts=24, parent=b)  # brim
            ring(R(0.198), R(0.012), (0, 0, H(1.222)), straw, segments=32, parent=b)
            cylinder(R(0.11), R(0.09), (0, 0, H(1.27)), straw, verts=20, radius_top=R(0.07), parent=b)
            sphere(R(0.074), (0, 0, H(1.31)), straw, scale=(1.0, 1.0, 0.35), parent=b)
            cylinder(R(0.112), R(0.025), (0, 0, H(1.24)), m["team"], verts=20, parent=b)  # band
            feather = paint("cit_feather", (0.7, 0.36, 0.2), (0.48, 0.22, 0.12), scale=10)
            plume = sphere(R(0.064), (R(-0.05), R(0.1), H(1.29)), feather, scale=(0.12, 0.22, 1.0), parent=b)
            plume.rotation_euler = (0.5, -0.5, 0)

    def _legs(self, m):
        culture, trim = self.culture, self.trim
        self.legs, self.knees = [], []
        skin = m["skin"]
        for side in (-1, 1):
            p = empty(f"hip{side}", (0, 0.062 * side, self.HIP_Z), parent=self.root)
            k = empty(f"knee{side}", (0, 0, -self.KNEE), parent=p)
            # Heights below the knee, as the straight leg had them under the hip.
            K = lambda z: z + self.KNEE  # noqa: E731
            if culture == "mediterranean":
                cylinder(0.044, 0.31, (0, 0, -0.155), skin, verts=12, radius_top=0.054, parent=p)  # thigh
                sphere(0.042, (0, 0, 0), skin, parent=k)  # knee
                cylinder(0.032, 0.3, (0, 0, K(-0.46)), skin, verts=12, radius_top=0.042, parent=k)  # calf
                box((0.15, 0.064, 0.018), (0.03, 0, K(-0.651)), m["leather"], parent=k)  # sole
                box((0.1, 0.05, 0.036), (0.025, 0, K(-0.626)), skin, parent=k)  # foot
                sphere(0.026, (0.078, 0, K(-0.628)), skin, scale=(1.0, 1.0, 0.65), parent=k)
                box((0.016, 0.056, 0.022), (0.06, 0, K(-0.622)), m["leather"], parent=k)
                for z in (-0.59, -0.54, -0.49):
                    ring(0.035 + 0.006 * (z + 0.62) / 0.13, 0.008, (0, 0, K(z)), m["leather"], parent=k)
            elif culture == "asian":
                cylinder(0.048, 0.31, (0, 0, -0.155), m["indigo"], verts=12, radius_top=0.056, parent=p)
                sphere(0.047, (0, 0, 0), m["indigo"], parent=k)  # knee
                cylinder(0.038, 0.3, (0, 0, K(-0.46)), m["indigo"], verts=12, radius_top=0.046, parent=k)
                cylinder(0.044, 0.17, (0, 0, K(-0.52)), m["paper"], verts=12, radius_top=0.046, parent=k)  # shin wrap
                for z in (-0.46, -0.58):
                    ring(0.045, 0.007, (0, 0, K(z)), trim, parent=k)
                box((0.11, 0.054, 0.04), (0.025, 0, K(-0.625)), trim, parent=k)  # sock
                sphere(0.028, (0.075, 0, K(-0.63)), trim, scale=(1.0, 1.0, 0.7), parent=k)
                box((0.15, 0.064, 0.018), (0.03, 0, K(-0.651)), m["straw"], parent=k)  # sandal
            else:
                cylinder(0.048, 0.31, (0, 0, -0.155), m["trousers"], verts=12, radius_top=0.056, parent=p)
                sphere(0.047, (0, 0, 0), m["trousers"], parent=k)  # knee
                cylinder(0.037, 0.2, (0, 0, K(-0.4)), m["trousers"], verts=12, radius_top=0.046, parent=k)
                boot = m["leather"]
                cylinder(0.042, 0.17, (0, 0, K(-0.55)), boot, verts=12, radius_top=0.046, parent=k)
                ring(0.046, 0.012, (0, 0, K(-0.47)), m["door"], parent=k)  # cuff
                box((0.12, 0.058, 0.05), (0.03, 0, K(-0.625)), boot, parent=k)
                sphere(0.031, (0.082, 0, K(-0.628)), boot, scale=(1.1, 1.0, 0.75), parent=k)  # toe
                box((0.148, 0.064, 0.016), (0.035, 0, K(-0.652)), m["door"], parent=k)  # sole
            self.legs.append(p)
            self.knees.append(k)

    def _arms(self, m):
        trim, skin = self.trim, m["skin"]
        short = self.culture == "mediterranean"
        self.arms, self.elbows = [], []
        for side in (-1, 1):
            p = empty(f"shoulder{side}", (0, self.SHOULDER_Y * side, self.SHOULDER_Z), parent=self.body)
            e = empty(f"elbow{side}", (0, 0, -self.ELBOW), parent=p)
            E = lambda z: z + self.ELBOW  # noqa: E731
            if short:
                cylinder(0.04, 0.12, (0, 0, -0.05), m["team"], verts=12, parent=p)
                ring(0.039, 0.01, (0, 0, -0.108), trim, parent=p)
                cylinder(0.031, 0.15, (0, 0, -0.18), skin, verts=12, radius_top=0.034, parent=p)
            else:
                cylinder(0.034, 0.26, (0, 0, -0.125), m["team"], verts=12, radius_top=0.04, parent=p)  # sleeve
                ring(0.035, 0.011, (0, 0, -0.248), trim, parent=p)  # cuff
            sphere(0.031, (0, 0, 0), skin, parent=e)  # elbow
            cylinder(0.026, 0.23, (0, 0, E(-0.365)), skin, verts=12, radius_top=0.031, parent=e)  # forearm
            sphere(0.032, (0.003, 0, E(-0.505)), skin, scale=(0.75, 0.55, 1.3), parent=e)  # hand
            sphere(0.013, (0.024, -0.01 * side, E(-0.488)), skin, scale=(1.0, 1.0, 1.3), parent=e)  # thumb
            self.arms.append(p)
            self.elbows.append(e)

    def _tool(self, m):
        # Tools are held in both hands and move on their own (`_kits`).
        self.tool = []

    # Building ---------------------------------------------------------------
    #
    # Two ways to build, as two animations: kneeling and sawing a plank laid
    # across two blocks, sawdust falling from the cut; or standing at a
    # trestle and hammering a nail into the plank on it. Each set of props is
    # in the citizen's own frame (facing +X), so it turns with them, and is
    # hidden in every other animation (and on the fisherman, who never poses).

    # Sawing: where the teeth cross the plank (a little below its top, so the
    # blade is in the cut), the blade's slope below level, where the hand
    # grips the handle and where the left hand presses the plank, all in the
    # root's coordinates except the grip (the saw's).
    SAW_HIP = 0.37
    SAW_KERF = (0.46, -0.21, 0.21)
    SAW_TOP = 0.24
    SAW_ANGLE = 0.55
    SAW_GRIP = (-0.03, 0.0, 0.08)
    SAW_HOLD = (0.4, 0.1, 0.28)
    # Hammering: hip height, where the hand is as the hammer lands and at
    # the top of the swing, and where the face of the head is on the hammer.
    HAMMER_HIP = 0.64
    HAMMER_HIT = (0.31, -0.17, 0.77)
    HAMMER_UP = (0.27, -0.22, 1.34)
    HAMMER_FACE = (0.2, 0.0, -0.085)

    def _kits(self, m):
        if not self.BUILDS:
            return
        root = self.root
        steel = paint("cit_saw_steel", (0.72, 0.74, 0.78), (0.48, 0.5, 0.54), roughness=0.35, metallic=0.6)
        board = paint("cit_plank", (0.8, 0.62, 0.4), (0.62, 0.45, 0.27), scale=14)
        dust = paint("cit_sawdust", (0.99, 0.9, 0.66), (0.88, 0.74, 0.48), scale=20, roughness=0.95)
        heap = paint("cit_sawdust_heap", (0.84, 0.7, 0.46), (0.68, 0.54, 0.32), scale=24, roughness=1.0)
        iron = paint("cit_hammer_iron", (0.36, 0.36, 0.38), (0.2, 0.2, 0.22), roughness=0.45, metallic=0.5)

        # The saw kit: two blocks, the plank across them with the cut started,
        # a heap of sawdust under it, the saw and the falling dust.
        kx, ky, _ = self.SAW_KERF
        top = self.SAW_TOP
        saw = []
        for y in (-0.06, 0.2):
            saw.append(box((0.17, 0.1, top - 0.05), (kx, y, (top - 0.05) / 2), m["timber"], parent=root))
        saw.append(box((0.14, 0.72, 0.05), (kx, -0.05, top - 0.025), board, parent=root))
        saw.append(box((0.146, 0.01, 0.024), (kx, ky, top - 0.011), m["door"], parent=root, bevel=False))  # the cut
        saw.append(sphere(0.05, (kx + 0.02, ky, 0.0), heap, scale=(1.4, 1.0, 0.22), parent=root))
        saw.append(sphere(0.028, (kx - 0.05, ky + 0.04, 0.0), heap, scale=(1.2, 1.0, 0.3), parent=root))
        saw.append(sphere(0.022, (kx + 0.02, ky + 0.02, top), heap, scale=(1.6, 1.0, 0.35), parent=root))  # on the plank
        self.saw = empty("saw", parent=root)
        box((0.42, 0.006, 0.07), (0.27, 0, 0.035), steel, parent=self.saw, bevel=False)  # blade, teeth along z = 0
        box((0.15, 0.006, 0.1), (0.125, 0, 0.05), steel, parent=self.saw, bevel=False)  # deeper at the heel
        box((0.11, 0.03, 0.12), (-0.01, 0, 0.075), m["wood"], parent=self.saw)  # handle
        box((0.05, 0.034, 0.05), (-0.005, 0, 0.08), m["door"], parent=self.saw, bevel=False)  # its hand hole
        saw.append(self.saw)
        rng = random.Random(11)
        self.dust = []
        for i in range(10):
            # Falling from under the cut, born through the push stroke.
            start = Vector((kx + rng.uniform(-0.05, 0.06), ky + rng.uniform(-0.02, 0.02), top - 0.06))
            drift = Vector((rng.uniform(-0.12, 0.12), rng.uniform(-0.1, 0.1), 0.0))
            speck = sphere(rng.uniform(0.018, 0.026), (0, 0, 0), dust, subdiv=1, parent=root)
            self.dust.append((speck, start, drift, 0.04 + 0.5 * i / 10, 0.3))
            saw.append(speck)
        for i in range(4):
            # Thrown up out of the cut on the push.
            start = Vector((kx + 0.05, ky, top))
            drift = Vector((rng.uniform(0.25, 0.45), rng.uniform(-0.25, 0.25), rng.uniform(0.35, 0.6)))
            speck = sphere(rng.uniform(0.014, 0.02), (0, 0, 0), dust, subdiv=1, parent=root)
            self.dust.append((speck, start, drift, 0.1 + 0.08 * i, -0.18))
            saw.append(speck)
        self.kits["saw"] = saw

        # The hammer, in the right hand: a handle along the hand's +X and a
        # head across its end, the face toward -Z.
        self.hammer = empty("hammer", (0, 0, -self.FOREARM), parent=self.elbows[0])
        cylinder(0.014, 0.26, (0.085, 0, 0), m["wood"], verts=8, rot=(0, math.pi / 2, 0), parent=self.hammer)
        box((0.046, 0.04, 0.135), (0.2, 0, -0.0175), iron, parent=self.hammer)
        cylinder(0.024, 0.02, (0.2, 0, -0.08), iron, verts=10, parent=self.hammer)  # the round face
        hammer = [self.hammer]
        # Find where the head lands, with the hand at HAMMER_HIT and the
        # handle level, and put the trestle and its plank there.
        self._hammer_stance(0.32)
        self._arm_to(-1, self.HAMMER_HIT)
        frame = self._forearm_frame(0)
        wrist = math.atan2(frame[2][0], frame[2][2])
        if (frame @ Euler((0, wrist, 0)).to_matrix() @ Vector((1, 0, 0))).x < 0:
            wrist += math.pi
        self.hammer_wrist = wrist + 0.1  # the head a touch low, so it hits square
        face = Vector(self.HAMMER_HIT) + frame @ Euler((0, self.hammer_wrist, 0)).to_matrix() @ Vector(self.HAMMER_FACE)
        self.hammer_spot = face
        fx, fy, fz = face
        by = fy + 0.13
        hammer.append(box((0.14, 0.62, 0.045), (fx, by, fz - 0.0225), board, parent=root))
        hammer.append(box((0.07, 0.44, 0.06), (fx, by, fz - 0.075), m["timber"], parent=root))
        legs = MeshBuilder("trestle")
        for sy in (-1, 1):
            for sx in (-1, 1):
                legs.tube([(fx + 0.02 * sx, by + 0.18 * sy, fz - 0.09), (fx + 0.13 * sx, by + 0.23 * sy, 0.0)], 0.017, m["timber"], sides=6)
        hammer.append(legs.finish(parent=root))
        for dx, dy in ((0.03, 0.16), (-0.02, 0.3)):
            hammer.append(cylinder(0.012, 0.008, (fx + dx, fy + dy, fz + 0.004), iron, verts=8, parent=root))
        hammer.append(cylinder(0.011, 0.03, (fx, fy, fz + 0.012), iron, verts=8, parent=root))  # the nail going in
        self.chips = []
        for i in range(5):
            a = 2 * math.pi * i / 5 + rng.uniform(-0.3, 0.3)
            drift = Vector((0.22 * math.cos(a), 0.22 * math.sin(a), rng.uniform(0.25, 0.45)))
            speck = sphere(rng.uniform(0.012, 0.017), (0, 0, 0), dust, subdiv=1, parent=root)
            self.chips.append((speck, drift))
            hammer.append(speck)
        self.hammer_hold = Vector((fx - 0.04, fy + 0.25, fz + 0.03))
        self.kits["hammer"] = hammer
        self._work_kits(m, dust)
        for parts in self.kits.values():
            for part in parts:
                show(part, False)
        # Back to standing straight, for anything that poses the joints itself.
        for joint in self.legs + self.knees + self.arms + self.elbows:
            joint.rotation_euler = (0, 0, 0)
        for leg in self.legs:
            leg.location.z = self.HIP_Z
        self.body.location = (0, 0, 0)
        self.body.rotation_euler = (0, 0, 0)

    def _forearm_frame(self, i):
        """The rotation from forearm `i`'s frame to the root's, from the
        joints' angles (no scene update needed)."""
        body = self.body.rotation_euler.to_matrix()
        arm = Euler(self.arms[i].rotation_euler).to_matrix()
        elbow = Euler(self.elbows[i].rotation_euler).to_matrix()
        return body @ arm @ elbow

    def _leg_to(self, x, z):
        """Thigh and knee angles that put a sole at (x, z) from its hip,
        x forward: the knee bends back, as knees do."""
        a, b = self.KNEE, self.SHIN
        d = _clamp(math.hypot(x, z), 1e-3, a + b - 1e-4)
        gamma = math.acos(_clamp((a * a + b * b - d * d) / (2 * a * b)))
        alpha = math.acos(_clamp((a * a + d * d - b * b) / (2 * a * d)))
        return math.atan2(-x, -z) - alpha, math.pi - gamma

    def _arm_to(self, side, target):
        """Turn the shoulder and bend the elbow on `side` (-1 right, 1 left)
        so the hand is at `target`, in the root's coordinates. The elbow
        bends toward the front of the arm, so it points back and out; out of
        reach, the arm points straight at the target."""
        i = 0 if side < 0 else 1
        body = self.body.rotation_euler.to_matrix()
        local = body.transposed() @ (Vector(target) - Vector(self.body.location))
        v = local - Vector((0, self.SHOULDER_Y * side, self.SHOULDER_Z))
        a, b = self.ELBOW, self.FOREARM
        reach = _clamp(v.length, abs(a - b) + 0.02, a + b - 1e-4)
        bend = math.pi - math.acos(_clamp((a * a + b * b - reach * reach) / (2 * a * b)))
        hx, hz = b * math.sin(bend), -a - b * math.cos(bend)
        v = v.normalized() * reach
        rx = math.asin(_clamp(-v.y / hz))
        ry = math.atan2(v.x, v.z) - math.atan2(hx, hz * math.cos(rx))
        self.arms[i].rotation_euler = (rx, ry, 0)
        self.elbows[i].rotation_euler = (0, -bend, 0)

    def _reach(self, side, target):
        # A straight arm, as the toy's.
        self.elbows[0 if side < 0 else 1].rotation_euler = (0, 0, 0)
        super()._reach(side, target)

    # The jog. The client plays the walk at WALK_CYCLE_SPEED (2 tiles a
    # second) for its 8 frames at 12 fps, and the map draws citizens at 0.85
    # of the model: so a cycle covers this much ground, in model units.
    JOG_GROUND = 2.0 * (8 / 12.0) / 0.85
    JOG_STANCE = 0.34  # of the cycle, each foot on the ground
    JOG_LAND = 0.2  # how far ahead of the hip a foot comes down

    def _jog_hip(self, t):
        """Hip height: lowest with a foot under the body, highest in the
        air between steps (two of each a cycle)."""
        under = self.JOG_LAND / self.JOG_GROUND
        return 0.612 - 0.014 * math.cos(4 * math.pi * (t - under))

    def _stride(self, q):
        """Thigh and knee of a leg `q` of the way through its stride, from
        the moment it lands: planted and pushing back at the ground's speed,
        then kicked up behind and swung through, knee high, to land again."""
        q %= 1.0
        stance = self.JOG_STANCE

        def planted(s):
            return self._leg_to(self.JOG_LAND - self.JOG_GROUND * s, -self._jog_hip(s))

        if q <= stance:
            return planted(q)
        w = (q - stance) / (1 - stance)
        th0, k0 = planted(stance)
        th1, k1 = planted(0.0)
        forward = 1 - (1 - w) ** 2.2
        thigh = _lerp(th0, th1, forward) - 0.3 * math.sin(math.pi * w) ** 1.5
        knee = _lerp(k0, k1, w) + 1.55 * math.sin(math.pi * w**0.6)
        return thigh, knee

    def _jog(self, t):
        self._sit(self._jog_hip(t), math.radians(9) + 0.03 * math.cos(4 * math.pi * t))
        for i, q in ((0, t), (1, t + 0.5)):
            thigh, knee = self._stride(q)
            self.legs[i].rotation_euler = (0, thigh, 0)
            self.knees[i].rotation_euler = (0, knee, 0)
        # Arms bent near a right angle, pumping against the legs: each
        # furthest forward as the other side's knee is highest.
        for i, side, ahead in ((0, -1, 0.3), (1, 1, 0.8)):
            c = math.cos(2 * math.pi * (t - ahead))
            self.arms[i].rotation_euler = (0.1 * side, -0.1 - 0.55 * c, 0)
            self.elbows[i].rotation_euler = (0, -(1.45 + 0.3 * c), 0)

    def _saw(self, t):
        """Kneeling on the right knee, left foot forward, sawing the end off
        the plank: a push stroke and a pull each cycle, the body leaning into
        the push, the left hand pressing the plank down."""
        push = 0.5 - 0.5 * math.cos(2 * math.pi * t)
        self._sit(self.SAW_HIP, 0.45 + 0.08 * push)
        self.legs[0].rotation_euler = (0, 0.2, 0)
        self.knees[0].rotation_euler = (0, 1.47, 0)  # shin back along the ground, toes down
        thigh, knee = self._leg_to(0.3, -self.SAW_HIP)
        self.legs[1].rotation_euler = (0, thigh, 0)
        self.knees[1].rotation_euler = (0, knee, 0)
        slope = Vector((math.cos(self.SAW_ANGLE), 0, -math.sin(self.SAW_ANGLE)))
        self.saw.location = Vector(self.SAW_KERF) - slope * (0.34 - 0.22 * push)
        self.saw.rotation_euler = (0, self.SAW_ANGLE, 0)
        self._arm_to(-1, self.saw.matrix_basis @ Vector(self.SAW_GRIP))
        self._arm_to(1, self.SAW_HOLD)
        for speck, start, drift, born, life in self.dust:
            age = (t - born) % 1.0
            if life > 0:
                # Falling: from under the plank to the ground in `life`.
                k = age / life
                speck.location = start + drift * age + Vector((0, 0, -start.z * k * k))
            else:
                # Thrown: up and out of the cut, then down.
                k = age / -life
                speck.location = start + Vector((drift.x * age, drift.y * age, drift.z * age - 3.0 * age * age))
            speck.hide_render = k >= 1.0

    def _stand(self, hip, lean, twist=0.0, feet=(-0.1, 0.12)):
        """Stand with the hips at `hip`, the body leaning and turned, the
        right foot at `feet[0]` and the left at `feet[1]` (ahead of the
        hips, on the ground)."""
        self._sit(hip, lean, twist)
        for i, x in enumerate(feet):
            thigh, knee = self._leg_to(x, -hip)
            self.legs[i].rotation_euler = (0, thigh, 0)
            self.knees[i].rotation_euler = (0, knee, 0)

    def _hammer_stance(self, lean):
        self._stand(self.HAMMER_HIP, lean)

    def _hammer(self, t):
        """Standing at the trestle, the left hand on the plank: the hammer
        comes down on the nail, bounces, is raised slowly by the head with
        the wrist cocked back, and comes down fast, the wrist snapping
        through at the end."""
        hit, up = Vector(self.HAMMER_HIT), Vector(self.HAMMER_UP)
        bounce = hit + Vector((-0.02, 0.0, 0.06))
        wrist = self.hammer_wrist
        top = wrist - 1.15
        if t < 0.1:
            k = _smooth(t / 0.1)
            hand, cock, lean = hit.lerp(bounce, k), _lerp(wrist, wrist - 0.35, k), 0.32
        elif t < 0.5:
            k = _smooth((t - 0.1) / 0.4)
            hand, cock, lean = bounce.lerp(up, k), _lerp(wrist - 0.35, top, k), _lerp(0.32, 0.2, k)
        elif t < 0.58:
            hand, cock, lean = up, top, 0.2
        else:
            k = ((t - 0.58) / 0.42) ** 1.4
            arc = Vector((0.08, 0.0, 0.04)) * math.sin(math.pi * k)
            hand, cock, lean = up.lerp(hit, k) + arc, _lerp(top, wrist, k**1.3), _lerp(0.2, 0.32, k)
        self._hammer_stance(lean)
        self._arm_to(-1, hand)
        self.hammer.rotation_euler = (0, cock, 0)
        self._arm_to(1, self.hammer_hold)
        for speck, drift in self.chips:
            k = t / 0.22
            speck.location = self.hammer_spot + Vector((drift.x * t, drift.y * t, drift.z * t - 2.5 * t * t))
            speck.hide_render = k >= 1.0

    # Working ----------------------------------------------------------------
    #
    # At a lumber camp's trees, a mine's rock and a farm's field: the axe
    # swung flat into a trunk from the right (`chop`), the pickaxe brought
    # down overhead with chips of rock flying (`mine`), seed thrown from a bag
    # in wide sweeps while a field grows (`sow`), and a scythe mowing it once
    # it is ripe (`reap`). Each tool is held in both hands: it moves on its
    # own path and the hands follow it (`_arm_to`).

    # Woodcutting: where the left hand holds the axe (the right is further
    # up the haft), the haft's heading and how far it points up, the lean and
    # the turn of the body; as the axe bites and at the top of the swing.
    CHOP_HIT = ((0.2, -0.05, 0.86), 0.3, 0.0, 0.12, 0.3)
    CHOP_BOUNCE = ((0.18, -0.08, 0.88), 0.12, 0.12, 0.1, 0.22)
    CHOP_UP = ((-0.06, -0.3, 1.0), -2.1, 0.35, -0.02, -0.7)
    CHOP_HANDS = (0.05, 0.2)
    # Mining: the left hand's grip, the haft's tilt below level, the lean
    # and the hip height; as the point strikes and raised overhead.
    MINE_HIT = ((0.27, -0.03, 0.73), 0.62, 0.45, 0.6)
    MINE_BOUNCE = ((0.29, -0.03, 0.76), 0.42, 0.38, 0.61)
    MINE_UP = ((0.06, -0.03, 1.34), -2.25, -0.08, 0.65)
    MINE_TIP = (0.6, 0.0, -0.19)
    MINE_HANDS = (0.05, 0.21)
    # Sowing: the right hand's path in the body's frame, from the bag on the
    # left hip out across the front to the right, where the seed leaves it.
    SOW_HAND = [
        (0.0, Vector((0.13, 0.12, 0.8))),
        (0.18, Vector((0.24, 0.02, 0.95))),
        (0.36, Vector((0.38, -0.12, 1.02))),
        (0.52, Vector((0.3, -0.36, 1.0))),
        (0.68, Vector((0.12, -0.36, 0.86))),
        (0.85, Vector((0.08, -0.08, 0.78))),
    ]
    SOW_HOLD = (0.1, 0.14, 0.86)
    # Reaping: the scythe in its own frame, turned about the mower's
    # vertical: the heel of the blade, the top of the snath (left hand) and
    # the grip on its nib (right hand).
    REAP_HEEL = (0.56, -0.05, 0.05)
    REAP_TOP = (0.22, 0.08, 0.86)
    REAP_NIB = 0.32

    def _body_frame(self, seat, lean, twist=0.0):
        """Where `_sit` would put the body, and its rotation."""
        hip = Vector((0, 0, self.HIP_Z))
        turn = Euler((0, lean, twist)).to_matrix()
        return hip + Vector((0, 0, seat - self.HIP_Z)) - turn @ hip, turn

    def _swing(self, t, hit, bounce, up, hold=0.55, strike=0.62, power=1.5):
        """A blow: from `hit`, a bounce, raised slowly to `up`, held, then
        brought down faster and faster to `hit`. Returns the blend of two
        keys and how far from the first to the second."""
        if t < 0.1:
            return hit, bounce, _smooth(t / 0.1)
        if t < hold:
            return bounce, up, _smooth((t - 0.1) / (hold - 0.1))
        if t < strike:
            return up, up, 0.0
        return up, hit, ((t - strike) / (1 - strike)) ** power

    @staticmethod
    def _arc(a, b, k, centre):
        """`k` of the way from `a` to `b` swinging round `centre`, the
        distance from it changing evenly, rather than straight across."""
        a, b, c = Vector(a), Vector(b), Vector(centre)
        da, db = a - c, b - c
        ra, rb = da.length, db.length
        axis = da.cross(db)
        if axis.length < 1e-6:
            return a.lerp(b, k)
        angle = da.angle(db)
        turn = Matrix.Rotation(angle * k, 3, axis.normalized())
        return c + (turn @ da).normalized() * _lerp(ra, rb, k)

    def _chop_at(self, t):
        a, b, k = self._swing(t, self.CHOP_HIT, self.CHOP_BOUNCE, self.CHOP_UP)
        grip = self._arc(a[0], b[0], k, (0.0, 0.0, a[0][2] * (1 - k) + b[0][2] * k))
        yaw, pitch, lean, twist = (_lerp(x, y, k) for x, y in zip(a[1:], b[1:]))
        return grip, Euler((0, -pitch, yaw)).to_matrix(), lean, twist

    def _mine_at(self, t):
        a, b, k = self._swing(t, self.MINE_HIT, self.MINE_BOUNCE, self.MINE_UP, power=1.7)
        grip = self._arc(a[0], b[0], k, (0.05, -0.03, 1.0))
        pitch, lean, hip = (_lerp(x, y, k) for x, y in zip(a[1:], b[1:]))
        return grip, Euler((0, pitch, 0)).to_matrix(), lean, hip

    def _sow_at(self, t):
        """The body (hip, lean, twist) and the right hand, in the root's
        frame, `t` through a throw."""
        hip = 0.645 + 0.006 * math.cos(4 * math.pi * t)
        twist = -0.05 + 0.23 * math.cos(2 * math.pi * t)
        loc, turn = self._body_frame(hip, 0.1, twist)
        return (hip, 0.1, twist), loc + turn @ _loop(self.SOW_HAND, t)

    def _reap_at(self, t):
        """The scythe's turn and lift `t` through a stroke: a cut from right
        to left through the crop, then carried back, just off the ground."""
        right, left = -0.85, 0.8
        if t < 0.08:
            return right, 0.0
        if t < 0.55:
            return _lerp(right, left, _smooth((t - 0.08) / 0.47)), 0.0
        k = (t - 0.55) / 0.45
        return _lerp(left, right, _smooth(k)), 0.07 * math.sin(math.pi * k)

    @staticmethod
    def _specks(t, specks):
        """Thrown bits: each from its start at its birth, flying and falling
        until it lands or its life is over."""
        for speck, start, velocity, born, life, gravity in specks:
            age = (t - born) % 1.0
            at = start + velocity * age + Vector((0, 0, -0.5 * gravity * age * age))
            speck.location = at
            speck.hide_render = age > life or at.z < -0.005

    def _work_kits(self, m, dust):
        root = self.root
        rng = random.Random(23)
        steel = paint("cit_steel", (0.62, 0.64, 0.68), (0.4, 0.42, 0.46), roughness=0.4, metallic=0.6)
        edge = paint("cit_edge", (0.92, 0.94, 0.96), (0.74, 0.77, 0.8), roughness=0.3, metallic=0.5)
        iron = paint("cit_pick_iron", (0.42, 0.42, 0.45), (0.24, 0.24, 0.27), roughness=0.45, metallic=0.5)
        chips = paint("cit_rock_chip", (0.66, 0.62, 0.56), (0.46, 0.43, 0.39), scale=10)
        seed = paint("cit_seed", (0.9, 0.78, 0.45), (0.72, 0.58, 0.28), scale=12)

        # The axe: a haft along +X, the head at its end, the edge toward +Y
        # (leading, as the axe swings round to the left).
        self.axe = empty("axe", parent=root)
        cylinder(0.015, 0.64, (0.32, 0, 0), m["wood"], verts=8, rot=(0, math.pi / 2, 0), parent=self.axe)
        cylinder(0.019, 0.08, (0.06, 0, 0), m["leather"], verts=8, rot=(0, math.pi / 2, 0), parent=self.axe)
        sphere(0.022, (0.0, 0, 0), m["wood"], subdiv=1, parent=self.axe)
        box((0.06, 0.05, 0.042), (0.6, 0, 0), steel, parent=self.axe)  # eye
        box((0.04, 0.034, 0.034), (0.6, -0.04, 0), steel, parent=self.axe)  # poll
        box((0.08, 0.08, 0.02), (0.6, 0.06, 0), steel, parent=self.axe)  # cheek
        box((0.13, 0.016, 0.016), (0.6, 0.105, 0), edge, parent=self.axe)  # bit
        chop = [self.axe]
        self.chop_specks = []
        grip, turn, _, _ = self._chop_at(0.0)
        bite = grip + turn @ Vector((0.6, 0.11, 0.0))
        for i in range(5):
            velocity = turn @ Vector((rng.uniform(-0.3, 0.3), rng.uniform(0.3, 0.7), 0.0)) + Vector((0, 0, rng.uniform(0.6, 1.0)))
            speck = sphere(rng.uniform(0.014, 0.02), (0, 0, 0), dust, subdiv=1, parent=root)
            chop.append(speck)
            self.chop_specks.append((speck, bite, velocity, 0.0, 0.24, 7.0))
        self.kits["chop"] = chop

        # The pickaxe: a haft along +X, the head across its end, the point
        # toward -Z (leading, as it comes down), curving back a little.
        self.pick = empty("pickaxe", parent=root)
        cylinder(0.016, 0.66, (0.33, 0, 0), m["wood"], verts=8, rot=(0, math.pi / 2, 0), parent=self.pick)
        cylinder(0.02, 0.08, (0.06, 0, 0), m["leather"], verts=8, rot=(0, math.pi / 2, 0), parent=self.pick)
        box((0.05, 0.046, 0.07), (0.63, 0, 0), iron, parent=self.pick)  # eye
        cylinder(0.004, 0.19, (0.615, 0, -0.1), iron, verts=8, radius_top=0.022, rot=(0, 0.22, 0), parent=self.pick)
        cylinder(0.02, 0.15, (0.615, 0, 0.085), iron, verts=8, radius_top=0.006, rot=(0, 0.22, 0), parent=self.pick)
        mine = [self.pick]
        grip, turn, _, _ = self._mine_at(0.0)
        tip = grip + turn @ Vector(self.MINE_TIP)
        self.mine_specks = []
        for i in range(8):
            velocity = Vector((rng.uniform(-0.6, 0.4), rng.uniform(-0.6, 0.6), rng.uniform(0.7, 1.4)))
            speck = sphere(rng.uniform(0.016, 0.028), (0, 0, 0), chips, subdiv=1, parent=root)
            speck.scale = (1.0, 0.8, 0.7)
            mine.append(speck)
            self.mine_specks.append((speck, tip, velocity, rng.uniform(0.0, 0.02), 0.32, 8.0))
        self.kits["mine"] = mine

        # The seed bag on the left hip, its strap over the right shoulder,
        # and the seed thrown from the hand through the sweep.
        b = self.body
        sow = [sphere(0.07, (0.05, 0.165, 0.76), m["sack"], scale=(0.9, 0.75, 1.1), parent=b)]
        sow.append(ring(0.04, 0.012, (0.06, 0.16, 0.835), m["leather"], parent=b))
        strap = MeshBuilder("strap")
        strap.tube([(0.1, -0.12, 1.07), (0.13, -0.02, 0.97), (0.13, 0.08, 0.88), (0.07, 0.16, 0.82)], 0.011, m["leather"], sides=6)
        sow.append(strap.finish(parent=b))
        self.sow_specks = []
        for i in range(9):
            born = 0.38 + 0.2 * i / 9
            _, here = self._sow_at(born)
            _, ahead = self._sow_at(born + 0.03)
            fling = (ahead - here) / 0.03
            velocity = fling * 0.35 + Vector((rng.uniform(-0.15, 0.15), rng.uniform(-0.15, 0.15), rng.uniform(0.2, 0.45)))
            speck = sphere(rng.uniform(0.012, 0.016), (0, 0, 0), seed, subdiv=1, parent=root)
            sow.append(speck)
            self.sow_specks.append((speck, here, velocity, born, 0.6, 6.0))
        self.kits["sow"] = sow

        # The scythe: a bowed snath from the blade's heel up to the left
        # hand, a nib for the right, and the long blade curving left from
        # the heel, just off the ground.
        self.scythe = empty("scythe", parent=root)
        heel, top = Vector(self.REAP_HEEL), Vector(self.REAP_TOP)
        snath = MeshBuilder("snath")
        snath.tube([heel, heel.lerp(top, 0.5) + Vector((0.03, -0.03, 0.0)), top], 0.015, m["wood"], sides=8)
        nib = top.lerp(heel, self.REAP_NIB)
        self.reap_grip = nib + Vector((0.0, -0.075, 0.02))
        snath.tube([nib, self.reap_grip], 0.012, m["wood"], sides=6)
        snath.tube([heel + Vector((0.02, 0.0, 0.0)), heel + Vector((0.11, 0.2, -0.01)), heel + Vector((0.12, 0.4, -0.015)), heel + Vector((0.07, 0.54, -0.015))], 0.02, steel, sides=6, radius_end=0.004)
        snath.finish(parent=self.scythe)
        reap = [self.scythe]
        straw = m["wheat"]
        self.reap_specks = []
        for i in range(7):
            born = 0.2 + 0.3 * i / 7
            turn_at, _ = self._reap_at(born)
            spin = Matrix.Rotation(turn_at, 3, "Z")
            start = spin @ (heel + Vector((0.11, rng.uniform(0.15, 0.45), 0.04)))
            sweep = spin @ Vector((-0.4, 0.6, 0.0))
            velocity = sweep * rng.uniform(0.3, 0.6) + Vector((0, 0, rng.uniform(0.6, 1.0)))
            speck = box((0.05, 0.008, 0.008), (0, 0, 0), straw, rot=(0, 0, rng.uniform(0, math.pi)), parent=root, bevel=False)
            reap.append(speck)
            self.reap_specks.append((speck, start, velocity, born, 0.3, 6.0))
        self.kits["reap"] = reap

    def _chop(self, t):
        grip, turn, lean, twist = self._chop_at(t)
        self._stand(0.63, lean, twist, feet=(-0.08, 0.14))
        self.axe.location = grip
        self.axe.rotation_euler = turn.to_euler()
        for side, along in zip((1, -1), self.CHOP_HANDS):
            self._arm_to(side, grip + turn @ Vector((along, 0, 0)))
        self._specks(t, self.chop_specks)

    def _mine(self, t):
        grip, turn, lean, hip = self._mine_at(t)
        self._stand(hip, lean, feet=(-0.12, 0.14))
        self.pick.location = grip
        self.pick.rotation_euler = turn.to_euler()
        for side, along in zip((1, -1), self.MINE_HANDS):
            self._arm_to(side, grip + turn @ Vector((along, 0, 0)))
        self._specks(t, self.mine_specks)

    def _sow(self, t):
        (hip, lean, twist), hand = self._sow_at(t)
        self._stand(hip, lean, twist, feet=(-0.06, 0.12))
        self._arm_to(-1, hand)
        loc, turn = self._body_frame(hip, lean, twist)
        self._arm_to(1, loc + turn @ Vector(self.SOW_HOLD))
        self._specks(t, self.sow_specks)

    def _reap(self, t):
        turn, lift = self._reap_at(t)
        self._stand(0.6, 0.22, 0.65 * turn, feet=(-0.1, 0.16))
        self.scythe.location = (0, 0, lift)
        self.scythe.rotation_euler = (0, 0, turn)
        frame = self.scythe.matrix_basis
        self._arm_to(1, frame @ Vector(self.REAP_TOP))
        self._arm_to(-1, frame @ self.reap_grip)
        self._specks(t, self.reap_specks)

    def pose(self, anim, t):
        for joint in self.knees + self.elbows:
            joint.rotation_euler = (0, 0, 0)
        for name, parts in self.kits.items():
            for part in parts:
                show(part, anim == name)
        poses = {
            "walk": self._jog,
            "saw": self._saw,
            "hammer": self._hammer,
            "chop": self._chop,
            "mine": self._mine,
            "sow": self._sow,
            "reap": self._reap,
        }
        if anim in poses:
            super().pose("idle", t)
            poses[anim](t)
        else:
            super().pose(anim, t)

class Scholar(ToyCitizen):
    """A scholar in a long robe, on the citizen's rig: grey or black beard,
    culture headwear, and a book (European) or a scroll (Mediterranean,
    Asian) that they read when idle and carry when walking. The team colour
    is on the stole and tassel, the mantle, or the sash and cuffs."""

    def __init__(self, culture="european"):
        self.robe = {
            "european": paint("gown_black", (0.17, 0.16, 0.19), (0.09, 0.09, 0.11), scale=6),
            "mediterranean": paint("chiton", (0.93, 0.9, 0.82), (0.76, 0.72, 0.62), scale=6),
            "asian": paint("robe_jade", (0.38, 0.48, 0.45), (0.22, 0.3, 0.28), scale=6),
        }[culture]
        self.beard = paint("beard_grey", (0.74, 0.72, 0.7), (0.52, 0.5, 0.49), scale=12)
        if culture == "asian":
            self.beard = paint("beard_black", (0.16, 0.14, 0.14), (0.08, 0.07, 0.07), scale=12)
        super().__init__(culture, boat=False)

    def _hair(self, m):
        if self.culture == "mediterranean":
            return m["skin"]  # bald
        return self.beard

    def _torso(self, m):
        b, culture, trim, robe = self.body, self.culture, self.trim, self.robe
        team = m["team"]
        cylinder(0.232, 0.56, (0, 0, 0.36), robe, verts=20, radius_top=0.182, parent=b)  # skirt to the ankles
        cylinder(0.182, 0.36, (0, 0, 0.8), robe, radius_top=0.152, parent=b)  # chest
        sphere(0.16, (0, 0, 0.94), robe, scale=(0.95, 1.25, 0.55), parent=b)  # shoulders
        cylinder(0.05, 0.07, (0, 0, 1.02), m["skin"], parent=b)  # neck
        for i in range(10):  # long folds down the skirt
            a = (i + 0.5) * 2.0 * math.pi / 10
            cylinder(0.022, 0.46, (0.2 * math.cos(a), 0.2 * math.sin(a), 0.33), robe, verts=6, radius_top=0.006, rot=(0, -0.1, a), parent=b)
        hem = team if culture == "asian" else trim
        ring(0.23, 0.016, (0, 0, 0.09), hem, parent=b)
        if culture == "european":
            # An open academic gown: a team stole down the front, a hood
            # behind the shoulders and white bands at the throat.
            for side in (-1, 1):
                mb = MeshBuilder("stole")
                pts = []
                for k in range(9):
                    z = 0.98 - k * 0.11
                    z = max(z, 0.1)
                    r = 0.152 + (0.182 - 0.152) * min(1.0, (0.98 - z) / 0.36) if z > 0.62 else 0.182 + (0.232 - 0.182) * (0.62 - z) / 0.54
                    a = side * 0.32
                    pts.append((r + 0.008, a, z))
                rings = []
                for r, a, z in pts:
                    a0, a1 = a - side * 0.13, a + side * 0.13
                    rings.append([(r * math.cos(a0), r * math.sin(a0), z), (r * math.cos(a1), r * math.sin(a1), z), ((r + 0.014) * math.cos(a1), (r + 0.014) * math.sin(a1), z), ((r + 0.014) * math.cos(a0), (r + 0.014) * math.sin(a0), z)])
                mb.loft(rings, team)
                mb.finish(parent=b)
            sphere(0.13, (-0.13, 0, 0.88), team, scale=(0.55, 1.1, 0.85), parent=b)  # hood
            sphere(0.07, (-0.16, 0, 0.76), team, scale=(0.6, 0.9, 1.0), parent=b)
            for side in (-1, 1):
                box((0.012, 0.022, 0.06), (0.16, 0.014 * side, 0.975), m["paper"], parent=b)
        elif culture == "mediterranean":
            # A himation: the mantle wraps the hips and climbs over the left
            # shoulder, its end hanging down the back.
            wrap = empty("himation", (0, 0, 0.5), parent=b)
            wrap.rotation_euler = (0.2, 0, 0)
            cylinder(0.238, 0.26, (0, 0, 0), team, verts=20, radius_top=0.198, parent=wrap)
            ring(0.236, 0.016, (0, 0, -0.125), trim, parent=wrap, segments=28)
            sash = ring(0.2, 0.05, (0.0, 0.03, 0.8), team, parent=b, segments=28)
            sash.rotation_euler = (math.radians(-38), 0, 0)
            sash.scale = (1.0, 1.0, 0.75)
            sphere(0.07, (-0.13, 0.13, 0.72), team, scale=(0.5, 0.8, 1.6), parent=b)  # hanging end
            sphere(0.024, (0.07, 0.16, 0.97), m["gold"], parent=b)  # brooch
        else:
            # Crossed collar, a wide team sash knotted at the front.
            box((0.016, 0.06, 0.36), (0.152, 0.016, 0.83), team, rot=(-0.42, 0, 0), parent=b)
            box((0.016, 0.05, 0.2), (0.148, -0.03, 0.9), team, rot=(0.42, 0, 0), parent=b)
            cylinder(0.19, 0.1, (0, 0, 0.62), team, parent=b)
            sphere(0.034, (0.19, 0.03, 0.62), team, scale=(0.8, 1.2, 0.9), parent=b)
            for dy in (-0.01, 0.07):
                box((0.02, 0.03, 0.18), (0.19, dy, 0.5), team, rot=(0.12 * (1 if dy > 0 else -1), 0, 0), parent=b)
            sphere(0.03, (0.2, -0.06, 0.53), m["gold"], scale=(0.8, 0.8, 1.2), parent=b)  # jade pendant

    def _hat(self, m):
        b, culture = self.body, self.culture
        beard = self.beard
        if culture == "asian":
            # A tall black scholar's cap with ribbons down the back.
            black = paint("cap_black", (0.1, 0.1, 0.11), (0.05, 0.05, 0.06), scale=10)
            box((0.2, 0.22, 0.1), (-0.01, 0, 1.24), black, parent=b)
            box((0.15, 0.2, 0.1), (-0.035, 0, 1.32), black, rot=(0, 0.18, 0), parent=b)
            for side in (-1, 1):
                box((0.012, 0.03, 0.22), (-0.12, 0.05 * side, 1.12), black, rot=(0, -0.25, 0), parent=b)
            return
        if culture == "mediterranean":
            # Bald crown, a grey fringe and a laurel wreath.
            for i in range(9):
                a = math.pi * (0.45 + 1.1 * i / 8)
                sphere(0.034, (-0.01 + 0.1 * math.cos(a), 0.1 * math.sin(a), 1.13), beard, subdiv=1, parent=b)
            for i in range(14):
                a = math.pi * (0.25 + 1.5 * i / 13)
                leaf = sphere(0.024, (-0.015 + 0.112 * math.cos(a), 0.112 * math.sin(a), 1.19), m["olive"], scale=(1.4, 0.6, 0.5), subdiv=1, parent=b)
                leaf.rotation_euler = (0, 0.4, a + math.pi / 2)
            return
        # An academic square cap with a team tassel.
        black = paint("cap_black", (0.1, 0.1, 0.11), (0.05, 0.05, 0.06), scale=10)
        sphere(0.122, (-0.012, 0, 1.18), black, scale=(1.0, 1.0, 0.62), parent=b)
        box((0.27, 0.27, 0.018), (-0.01, 0, 1.25), black, rot=(0, 0.08, 0), parent=b)
        sphere(0.018, (-0.01, 0, 1.262), m["team"], parent=b)
        cylinder(0.008, 0.1, (-0.01, 0.12, 1.21), m["team"], verts=5, parent=b)
        sphere(0.02, (-0.01, 0.12, 1.15), m["team"], scale=(1, 1, 1.4), parent=b)

    def _legs(self, m):
        """Only the shoes show under the robe."""
        self.legs = []
        for side in (-1, 1):
            p = empty(f"hip{side}", (0, 0.085 * side, self.HIP_Z), parent=self.root)
            cylinder(0.055, 0.3, (0, 0, -0.3), self.robe, parent=p)  # hidden inside the robe
            if self.culture == "mediterranean":
                box((0.17, 0.085, 0.022), (0.035, 0, -0.478), m["leather"], parent=p)
                box((0.12, 0.068, 0.045), (0.03, 0, -0.448), m["skin"], parent=p)
                sphere(0.034, (0.09, 0, -0.45), m["skin"], scale=(1.0, 1.0, 0.65), parent=p)
                box((0.02, 0.074, 0.028), (0.07, 0, -0.44), m["leather"], parent=p)
            else:
                shoe = paint("shoe_black", (0.14, 0.12, 0.12), (0.07, 0.06, 0.06), roughness=0.5)
                box((0.16, 0.08, 0.06), (0.04, 0, -0.455), shoe, parent=p)
                sphere(0.04, (0.1, 0, -0.458), shoe, scale=(1.1, 1.0, 0.7), parent=p)
                sole = m["paper"] if self.culture == "asian" else m["door"]
                box((0.18, 0.088, 0.02), (0.045, 0, -0.485), sole, parent=p)
            self.legs.append(p)

    def _arms(self, m):
        culture, skin = self.culture, m["skin"]
        self.arms = []
        for side in (-1, 1):
            p = empty(f"shoulder{side}", (0, 0.205 * side, self.SHOULDER_Z), parent=self.body)
            if culture == "mediterranean":
                cylinder(0.054, 0.13, (0, 0, -0.055), self.robe, parent=p)
                cylinder(0.042, 0.12, (0, 0, -0.17), skin, parent=p)
                cylinder(0.04, 0.2, (0, 0, -0.29), skin, radius_top=0.042, parent=p)
            else:
                # Wide sleeves, bell-mouthed; team cuffs on the Asian robe.
                wide = 0.12 if culture == "asian" else 0.095
                cylinder(0.055, 0.3, (0, 0, -0.15), self.robe, radius_top=wide, rot=(math.pi, 0, 0), parent=p)
                if culture == "asian":
                    ring(wide - 0.004, 0.016, (0, 0, -0.3), m["team"], parent=p)
                cylinder(0.038, 0.1, (0, 0, -0.34), skin, parent=p)
            sphere(0.045, (0.004, 0, -0.412), skin, scale=(0.85, 0.72, 1.18), parent=p)
            sphere(0.019, (0.034, -0.014 * side, -0.392), skin, scale=(1.0, 1.0, 1.3), parent=p)
            self.arms.append(p)

    def _tool(self, m):
        """The text, open for reading (idle) and closed for carrying (walk)."""
        m = BM()
        b = self.body
        self.tool = []
        paper = m["paper"]
        if self.culture == "european":
            cover = paint("book_red", (0.5, 0.14, 0.11), (0.32, 0.08, 0.07), scale=10)
            # Open book in front of the chest, tilted toward the face.
            self.reading = empty("book", (0.27, 0, 0.67), parent=b)
            self.reading.rotation_euler = (0, math.radians(-55), 0)
            self.reading.scale = (1.35, 1.35, 1.35)
            for side in (-1, 1):
                half = empty("leaf", (0, 0, 0), parent=self.reading)
                half.rotation_euler = (side * 0.16, 0, 0)
                box((0.15, 0.1, 0.012), (0, side * 0.05, 0), cover, parent=half)
                box((0.13, 0.088, 0.024), (0, side * 0.046, 0.016), paper, parent=half)
                for dx in (-0.065, 0.065):
                    box((0.02, 0.02, 0.014), (dx, side * 0.092, 0.001), m["gold"], parent=half)
            box((0.15, 0.022, 0.02), (0, 0, -0.004), cover, parent=self.reading)  # spine
            self.page = empty("page", (0, 0, 0.03), parent=self.reading)
            box((0.12, 0.085, 0.004), (0, -0.045, 0), paper, parent=self.page)
            # Closed book carried under the left arm.
            self.carried = empty("tome", (0.0, 0.25, 0.74), parent=b)
            self.carried.scale = (1.15, 1.15, 1.15)
            box((0.17, 0.045, 0.21), (0, 0, 0), cover, parent=self.carried)
            box((0.155, 0.05, 0.19), (0.008, 0, 0), paper, parent=self.carried)
            box((0.03, 0.05, 0.21), (-0.085, 0, 0), cover, parent=self.carried)  # spine
            for dz in (-0.07, 0.07):
                box((0.034, 0.054, 0.014), (-0.085, 0, dz), m["gold"], parent=self.carried)
        else:
            knob = m["lacquer"] if self.culture == "asian" else m["wood"]
            ink = paint("ink_lines", (0.3, 0.25, 0.2), (0.2, 0.16, 0.12), scale=40)
            # An open scroll held between both hands.
            self.reading = empty("scroll", (0.27, 0, 0.66), parent=b)
            self.reading.rotation_euler = (0, math.radians(-50), 0)
            self.reading.scale = (1.3, 1.3, 1.3)
            box((0.14, 0.2, 0.006), (0, 0, 0), paper, parent=self.reading)
            for k in range(4):
                box((0.1, 0.008, 0.004), (0, -0.06 + k * 0.04, 0.004), ink, parent=self.reading)
            for side in (-1, 1):
                cylinder(0.022, 0.15, (0, side * 0.105, 0.006), paper, verts=10, rot=(0, math.radians(90), 0), parent=self.reading)
                cylinder(0.009, 0.2, (0, side * 0.105, 0.006), knob, verts=6, rot=(0, math.radians(90), 0), parent=self.reading)
                for dx in (-0.1, 0.1):
                    sphere(0.014, (dx, side * 0.105, 0.006), knob, subdiv=1, parent=self.reading)
            self.page = None
            # The scroll rolled up, carried in the right hand.
            self.carried = empty("rolled", (0.02, 0.0, -0.43), parent=self.arms[0])
            self.carried.scale = (1.25, 1.25, 1.25)
            cylinder(0.035, 0.24, (0.06, 0, 0), paper, verts=10, rot=(0, math.radians(90), 0), parent=self.carried)
            ring(0.036, 0.008, (0.06, 0, 0), m["team"] if self.culture == "asian" else m["rope"], rot=(0, math.radians(90), 0), parent=self.carried, segments=10)
            for dx in (-0.07, 0.19):
                sphere(0.016, (dx, 0, 0), knob, subdiv=1, parent=self.carried)

    def _show(self, obj, shown):
        for o in [obj] + list(obj.children_recursive):
            o.hide_render = not shown

    def _body_point(self, p):
        return Vector(self.body.location) + Matrix.Rotation(self.body.rotation_euler[1], 3, "Y") @ Vector(p)

    def pose(self, anim, t):
        s = math.sin(2 * math.pi * t)
        self._show(self.reading, anim != "walk")
        self._show(self.carried, anim == "walk")
        for leg in self.legs:
            leg.location.z = self.HIP_Z
        if anim == "walk":
            swing = math.radians(25) * s
            self.legs[0].rotation_euler = (0, swing, 0)
            self.legs[1].rotation_euler = (0, -swing, 0)
            self.body.location = (0, 0, 0.018 * abs(math.cos(2 * math.pi * t)))
            self.body.rotation_euler = (0, math.radians(5), 0)
            if self.culture == "european":
                self.arms[0].rotation_euler = (-0.06, -swing * 1.1, 0)
                self.arms[1].rotation_euler = (0.2, 0.05, 0)  # pinning the book
            else:
                self.arms[0].rotation_euler = (-0.08, -swing * 0.9 - 0.15, 0)
                self.arms[1].rotation_euler = (0.06, swing * 1.1, 0)
            return
        # Reading: a slow sway, and (in a book) a page turning.
        for leg in self.legs:
            leg.rotation_euler = (0, 0, 0)
        self.body.location = (0, 0, 0.004 * s)
        self.body.rotation_euler = (0.02 * s, math.radians(4), 0)
        if self.page is not None:
            k = max(0.0, min(1.0, (t - 0.2) / 0.5))
            self.page.rotation_euler = (math.pi * (0.5 - 0.5 * math.cos(math.pi * k)), 0, 0)
        w = 0.095 if self.culture == "european" else 0.1
        for side in (-1, 1):
            grip = self.reading.matrix_basis @ Vector((-0.03, side * w, 0.0))
            self._reach(side, self._body_point(grip))


class Scout(Citizen):
    """A scout, on the citizen's rig, dressed for the road: a hooded cape in
    the team colour over a green jerkin, a bedroll across the back and a
    spyglass at the belt. Citizens wear hats and team-coloured tunics; the
    hood, the cape and the plain jerkin tell a scout from them at a glance.
    It rows like a citizen and carries no tool."""

    BUILDS = False

    def __init__(self, culture="european"):
        self.jerkin = paint("scout_jerkin", (0.34, 0.42, 0.25), (0.2, 0.27, 0.14), scale=8)
        super().__init__(culture)

    def _torso(self, m):
        b, trim, jerkin, team = self.body, self.trim, self.jerkin, m["team"]
        cylinder(0.14, 0.15, (0, 0, 0.675), jerkin, verts=20, radius_top=0.12, parent=b)  # skirt of the jerkin
        cylinder(0.122, 0.34, (0, 0, 0.91), jerkin, verts=20, radius_top=0.112, parent=b)  # jerkin
        sphere(0.118, (0, 0, 1.055), jerkin, scale=(0.82, 1.42, 0.42), parent=b)  # shoulders
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        ring(0.14, 0.011, (0, 0, 0.606), trim, parent=b)  # hem band
        cylinder(0.126, 0.04, (0, 0, 0.8), m["leather"], verts=20, parent=b)  # belt
        box((0.012, 0.05, 0.044), (0.126, 0.0, 0.8), m["gold"], parent=b)  # buckle
        box((0.014, 0.024, 0.022), (0.128, 0.0, 0.8), m["leather"], parent=b)
        # Lacing down the front of the jerkin.
        for z in (0.87, 0.92, 0.97, 1.02):
            box((0.01, 0.036, 0.009), (0.122 - (z - 0.74) * 0.03, 0.0, z), m["leather"], parent=b)
        # A brass spyglass through the belt on the left hip.
        glass = empty("spyglass", (0.04, 0.138, 0.79), parent=b)
        glass.rotation_euler = (0, math.radians(62), 0)
        cylinder(0.016, 0.11, (0, 0, 0), m["gold"], verts=10, radius_top=0.012, parent=glass)
        cylinder(0.018, 0.015, (0, 0, -0.058), m["leather"], verts=10, parent=glass)
        cylinder(0.014, 0.015, (0, 0, 0.058), m["leather"], verts=10, parent=glass)
        # The cape: a mantle over the shoulders, pinned at the throat, and a
        # length of it down the back to the hips.
        sphere(0.128, (-0.012, 0, 1.068), team, scale=(0.9, 1.5, 0.45), parent=b)
        sphere(0.14, (-0.086, 0, 0.9), team, scale=(0.36, 1.05, 1.3), parent=b)
        sphere(0.1, (-0.102, 0, 0.735), team, scale=(0.3, 1.14, 0.7), parent=b)  # its hem, flaring a little
        sphere(0.019, (0.097, 0.0, 1.088), m["gold"], parent=b)  # clasp
        # A bedroll across the back, over the cape, on two straps.
        cylinder(0.04, 0.25, (-0.152, 0, 0.985), m["sack"], verts=12, rot=(math.pi / 2, 0, 0), parent=b)
        for y in (-0.075, 0.075):
            ring(0.042, 0.006, (-0.152, y, 0.985), m["leather"], rot=(math.pi / 2, 0, 0), parent=b, segments=12)

    def _hat(self, m):
        # The hood, up, and running to a point behind. It sits well back,
        # like a cowl, so the face and the fringe show from the game's high
        # camera.
        b, team = self.body, m["team"]
        H, R = self._hz, (lambda r: r * self._HAT)
        sphere(0.106, (-0.066, 0, self.HEAD + 0.018), team, scale=(1.0, 1.04, 1.06), parent=b)
        # Its rim, behind the ears and under the chin.
        ring(0.102, 0.011, (-0.012, 0, self.HEAD - 0.006), team, rot=(0, math.pi / 2, 0), parent=b)
        cylinder(R(0.075), R(0.2), (R(-0.17), 0, H(1.11)), team, verts=10, radius_top=R(0.012), rot=(0, math.radians(-112), 0), parent=b)
        sphere(0.07, (-0.04, 0, 1.122), team, scale=(1.0, 1.25, 0.5), parent=b)  # where it meets the mantle

    def _arms(self, m):
        # Sleeves of the jerkin, not the team colour.
        super()._arms({**m, "team": self.jerkin})

    def _tool(self, m):
        self.tool = []


# Buildings -------------------------------------------------------------------
#
# Building detail helpers. The camera looks from the -X/-Y side, so wall
# detail goes on the -X and -Y faces (screen left and right) and props on
# that half of the ground patch.

from kit import (  # noqa: E402
    MeshBuilder,
    Wall,
    masonry,
    quoins,
    tiled_gable,
    tiled_hip,
    tiled_lean_to,
    tiled_pagoda,
    tint,
    variants,
)


def BM():
    """The shared palette plus materials only the buildings use."""
    m = M()
    m.update(
        {
            "brick": paint("brick", (0.66, 0.34, 0.24), (0.48, 0.24, 0.16), scale=9),
            "iron": paint("iron", (0.24, 0.23, 0.24), (0.14, 0.14, 0.15), roughness=0.5, metallic=0.4),
            "lit": solid_emission("window_lit", (1.0, 0.74, 0.36)),
            "glass": paint("glass", (0.2, 0.23, 0.28), (0.11, 0.12, 0.16), roughness=0.3),
            "canvas": paint("canvas", (0.88, 0.84, 0.74), (0.7, 0.65, 0.54), scale=10),
            "rope": paint("rope", (0.72, 0.6, 0.4), (0.52, 0.42, 0.26), scale=20),
            "red_flower": paint("red_flower", (0.9, 0.22, 0.2), (0.62, 0.1, 0.12), scale=12),
            "yellow_flower": paint("yellow_flower", (1.0, 0.86, 0.32), (0.82, 0.62, 0.16), scale=12),
            "ore": paint("ore", (0.52, 0.36, 0.27), (0.33, 0.21, 0.15), scale=8),
            "coal": paint("coal", (0.17, 0.16, 0.16), (0.08, 0.08, 0.08), scale=8),
            "pumpkin": paint("pumpkin", (0.92, 0.52, 0.16), (0.72, 0.33, 0.08), scale=6),
            "cabbage": paint("cabbage", (0.52, 0.72, 0.34), (0.3, 0.48, 0.2), scale=8),
            "hedge": paint("hedge", (0.3, 0.48, 0.2), (0.16, 0.3, 0.12), scale=6),
        }
    )
    return m


def _root(x, y, z=0.0, rot=0.0):
    """An empty to build a prop in local coordinates, turned by `rot` about Z."""
    e = empty("prop", (x, y, z))
    e.rotation_euler = (0.0, 0.0, rot)
    return e


def _disc_rot(wall):
    """Rotation that turns a cylinder's axis to face out of `wall`."""
    return (math.radians(90), 0, 0) if wall.axis == "y" else (0, math.radians(90), 0)


def _arch(wall, u, zc, r_in, r_out, depth, mat, out=0.0, steps=8):
    """A half ring (or with r_in ~ 0 a half disc) standing on a wall: arch
    heads over doors and windows."""
    mb = MeshBuilder("arch")
    for k in range(steps):
        a0, a1 = math.pi * k / steps, math.pi * (k + 1) / steps
        loop = []
        for o in (out, out + depth):
            pts = [
                wall.pt(u + r_in * math.cos(a0), zc + r_in * math.sin(a0), o),
                wall.pt(u + r_out * math.cos(a0), zc + r_out * math.sin(a0), o),
                wall.pt(u + r_out * math.cos(a1), zc + r_out * math.sin(a1), o),
                wall.pt(u + r_in * math.cos(a1), zc + r_in * math.sin(a1), o),
            ]
            loop += pts
        mb.hexa(loop, mat)
    return mb.finish()


def _window(m, wall, u, z, w=0.22, h=0.28, frame="timber", shutters=True, lit=False, sill="stone", mullion=True, arch=False, box_flowers=False):
    """A framed window centred at (u, z): panes (dark, or lit from inside)
    behind a frame and mullion cross, a sill, and open team shutters."""
    pane = m["lit"] if lit else m["glass"]
    fm = m[frame]
    f = 0.035
    wall.box(u, z, w + 0.01, h, 0.02, pane, out=-0.012, bevel=False)
    wall.box(u - w / 2 - f / 2, z, f, h + f, 0.04, fm)
    wall.box(u + w / 2 + f / 2, z, f, h + f, 0.04, fm)
    if arch:
        _arch(wall, u, z + h / 2, 0.003, w / 2 + 0.002, 0.02, pane, out=-0.012)
        _arch(wall, u, z + h / 2, w / 2, w / 2 + f, 0.04, fm)
    else:
        wall.box(u, z + h / 2 + f / 2, w + 2 * f + 0.02, f, 0.045, fm)
    if mullion:
        wall.box(u, z, 0.02, h, 0.028, fm)
        wall.box(u, z + h * 0.1, w, 0.02, 0.028, fm)
    if sill:
        wall.box(u, z - h / 2 - 0.02, w + 2 * f + 0.05, 0.04, 0.07, m[sill])
    if shutters:
        sw = w * 0.52
        for s in (-1, 1):
            su = u + s * (w / 2 + f + sw / 2 + 0.005)
            wall.box(su, z, sw, h + 0.02, 0.025, m["team"], out=0.004)
            for dz in (-h * 0.3, h * 0.3):  # battens
                wall.box(su, z + dz, sw - 0.01, 0.022, 0.012, m["timber"], out=0.028, bevel=False)
    if box_flowers:
        _flower_box(m, wall, u, z - h / 2 - 0.07, w + 0.1)


def _flower_box(m, wall, u, z, w):
    """A planter under a window, spilling red and yellow flowers."""
    wall.box(u, z, w, 0.08, 0.08, m["wood"], out=0.0)
    rng = random.Random(int(u * 100) + int(z * 37))
    n = max(3, int(w / 0.05))
    for k in range(n):
        uu = u - w / 2 + 0.03 + (w - 0.06) * k / (n - 1)
        mat = m["leaf"] if k % 3 == 1 else (m["red_flower"] if rng.random() < 0.6 else m["yellow_flower"])
        sphere(0.03, wall.pt(uu, z + 0.05, 0.04 + rng.uniform(-0.01, 0.01)), mat, subdiv=1)


def _door(m, wall, u, w=0.4, h=0.62, z0=0.0, frame="timber", planks=4, arch=False, step="stone", lit=False):
    """A plank door with iron strap hinges and a ring handle in a frame,
    with a step in front. `arch` gives it a round head."""
    wood = variants(m["door"], 0.12)
    rect_h = h - (w / 2 if arch else 0.0)
    wall.box(u, z0 + rect_h / 2, w + 0.01, rect_h, 0.02, m["window"], out=-0.012, bevel=False)
    pw = w / planks
    for k in range(planks):
        wall.box(u - w / 2 + pw * (k + 0.5), z0 + rect_h / 2, pw - 0.012, rect_h, 0.03, wood[k % len(wood)], out=-0.01)
    if arch:
        _arch(wall, u, z0 + rect_h, 0.003, w / 2, 0.03, wood[1], out=-0.01)
    for zz in (0.22, 0.72):
        wall.box(u - w * 0.08, z0 + rect_h * zz, w * 0.78, 0.03, 0.014, m["iron"], out=0.018, bevel=False)
    sphere(0.022, wall.pt(u + w * 0.3, z0 + rect_h * 0.48, 0.03), m["iron"], subdiv=1)
    fm = m[frame]
    f = 0.05
    wall.box(u - w / 2 - f / 2, z0 + rect_h / 2, f, rect_h, 0.05, fm)
    wall.box(u + w / 2 + f / 2, z0 + rect_h / 2, f, rect_h, 0.05, fm)
    if arch:
        _arch(wall, u, z0 + rect_h, w / 2, w / 2 + f, 0.05, fm)
        wall.box(u, z0 + h + f * 0.6, 0.07, 0.09, 0.07, fm)  # keystone
    else:
        wall.box(u, z0 + h + f / 2, w + 2 * f + 0.06, f + 0.01, 0.06, fm)
    if step:
        wall.box(u, z0 - 0.03, w + 0.2, 0.06, 0.16, m[step])


def _half_timber(m, wall, u0, u1, z0, z1, bays=4, braces=(0, -1), rail=0.45, skip=(), mat="timber", t=0.07):
    """Timber framing on a wall: posts, sill and head beams, a mid rail and
    diagonal braces in the listed bays (skipping bays with openings)."""
    tm = m[mat]
    h = z1 - z0
    bw = (u1 - u0) / bays
    for k in range(bays + 1):
        wall.box(u0 + bw * k, (z0 + z1) / 2, t, h, 0.035, tm)
    for z in (z0 + t / 2, z1 - t / 2):
        wall.box((u0 + u1) / 2, z, u1 - u0 + t, t, 0.038, tm)
    for k in range(bays):
        if k in skip or (k - bays) in skip:
            continue
        ua, ub = u0 + bw * k, u0 + bw * (k + 1)
        if rail:
            wall.box((ua + ub) / 2, z0 + h * rail, bw, t * 0.8, 0.03, tm)
        if k in braces or (k - bays) in braces:
            za, zb = z0 + t, z0 + h * rail if rail else z1 - t
            rising = k < bays / 2
            ln = math.hypot(bw, zb - za)
            ang = math.atan2(zb - za, bw) * (1 if rising else -1)
            wall.box((ua + ub) / 2, (za + zb) / 2, ln, t * 0.75, 0.03, tm, tilt=ang)


def _jetty_joists(m, wall, u0, u1, z, n, d=0.12):
    """Beam ends poking out under an overhanging upper floor."""
    for k in range(n):
        u = u0 + (u1 - u0) * (k + 0.5) / n
        wall.box(u, z, 0.06, 0.06, d, m["timber"], out=-0.02)


def _chimney(m, x, y, z0, z1, w=0.24, mat="stone", cap="dark_stone", pots=2, seed=0):
    """A masonry chimney stack with a projecting cap and clay pots."""
    box((w, w, z1 - z0), (x, y, (z0 + z1) / 2), tint(m[mat], 0.7))
    for side, plane, a, b in (("-y", y - w / 2, x - w / 2, x + w / 2), ("-x", x - w / 2, y - w / 2, y + w / 2)):
        masonry(Wall(side, plane), a, b, z0, z1 - 0.06, m[mat], block=(0.11, 0.065), proud=0.01, gap=0.012, seed=seed)
    box((w + 0.07, w + 0.07, 0.05), (x, y, z1 - 0.02), m[cap])
    box((w + 0.03, w + 0.03, 0.03), (x, y, z1 + 0.02), m[cap])
    for k in range(pots):
        px = x + (k - (pots - 1) / 2) * w * 0.45
        cylinder(0.038, 0.1, (px, y, z1 + 0.08), m["roof_tile"], verts=10, radius_top=0.03)
        cylinder(0.026, 0.01, (px, y, z1 + 0.13), m["window"], verts=10)


def _barrel(m, x, y, z=0.0, r=0.085, h=0.22, rot=0.0, lying=False):
    root = _root(x, y, z, rot)
    if lying:
        root.rotation_euler = (0.0, math.radians(90), rot)
        root.location.z = z + r
    zb = -h / 2 if lying else 0.0
    wood = m["wood"]
    cylinder(r * 0.86, h / 2, (0, 0, zb + h / 4), wood, verts=14, radius_top=r, parent=root)
    cylinder(r, h / 2, (0, 0, zb + 3 * h / 4), wood, verts=14, radius_top=r * 0.86, parent=root)
    for zz in (0.16, 0.5, 0.84):
        rr = r * (0.9 if zz != 0.5 else 1.0) + 0.004
        ring(rr, 0.008, (0, 0, zb + h * zz), m["iron"], parent=root, segments=16)
    cylinder(r * 0.8, 0.01, (0, 0, zb + h - 0.004), tint(wood, 1.2), verts=14, parent=root)
    return root


def _crate(m, x, y, s=0.18, rot=0.0, z=0.0):
    root = _root(x, y, z, rot)
    box((s, s, s), (0, 0, s / 2), m["wood"], parent=root)
    t = 0.022
    for zz in (t / 2 + 0.002, s - t / 2 - 0.002):
        box((s + 0.012, s + 0.012, t), (0, 0, zz), m["timber"], parent=root)
    for dx in (-1, 1):
        for dy in (-1, 1):
            box((t, t, s), (dx * (s / 2 - t / 2 + 0.006), dy * (s / 2 - t / 2 + 0.006), s / 2), m["timber"], parent=root)
    return root


def _sack(m, x, y, z=0.0, rot=0.0, r=0.1, mat="sack"):
    root = _root(x, y, z, rot)
    sphere(r, (0, 0, r * 0.8), m[mat], scale=(1.0, 0.78, 0.9), parent=root)
    sphere(r * 0.42, (0, 0, r * 1.55), m[mat], scale=(0.8, 0.8, 0.9), parent=root)
    ring(r * 0.3, 0.012, (0, 0, r * 1.45), m["rope"], parent=root, segments=12)
    return root


def _woodpile(m, x, y, length=0.6, rows=3, rot=0.0, seed=0):
    """Split logs stacked crosswise against something, end grain to the front."""
    rng = random.Random(seed)
    root = _root(x, y, 0.0, rot)
    r = 0.055
    ends = tint(m["wood"], 1.35, warm=0.05)
    for level in range(rows):
        n = int(length / (2 * r)) - (level % 2)
        for k in range(n):
            u = -length / 2 + r + k * 2 * r + (r if level % 2 else 0.0)
            z = r + level * r * 1.7
            ln = 0.34 + rng.uniform(-0.03, 0.03)
            cylinder(r, ln, (u, 0, z), m["bark"], verts=7, rot=(math.radians(90), 0, 0), parent=root, smooth=False)
            cylinder(r * 0.82, 0.012, (u, -ln / 2 - 0.002, z), ends, verts=7, rot=(math.radians(90), 0, 0), parent=root, smooth=False)
    return root


def _log_stack(m, x, y, rows=(3, 2, 1), length=0.75, r=0.095, rot=0.0):
    """Round logs stacked in a pyramid, cut ends facing -X."""
    root = _root(x, y, 0.0, rot)
    ends = tint(m["wood"], 1.4, warm=0.06)
    for level, count in enumerate(rows):
        for k in range(count):
            yy = (k - (count - 1) / 2) * (2 * r + 0.005)
            z = r + level * r * 1.72
            cylinder(r, length, (0, yy, z), m["bark"], verts=10, rot=(0, math.radians(90), 0), parent=root)
            cylinder(r * 0.86, 0.012, (-length / 2 - 0.003, yy, z), ends, verts=10, rot=(0, math.radians(90), 0), parent=root)
            ring(r * 0.45, 0.006, (-length / 2 - 0.009, yy, z), tint(m["wood"], 0.9), rot=(0, math.radians(90), 0), parent=root, segments=10)
    return root


def _lean_tool(m, wall, u, kind="axe", out=0.0, h=0.5):
    """A long-handled tool leaning on a wall."""
    lean = math.radians(14)
    base = wall.pt(u, 0.0, out + 0.12)
    rot = (-lean * wall.sign, 0, 0) if wall.axis == "y" else (0, lean * wall.sign * -1, 0)
    root = empty("tool", base)
    root.rotation_euler = rot
    cylinder(0.014, h, (0, 0, h / 2), m["wood"], verts=6, parent=root)
    if kind == "axe":
        box((0.09, 0.016, 0.07), (0.04, 0, h - 0.04), m["metal"], parent=root)
    elif kind == "shovel":
        box((0.1, 0.016, 0.13), (0, 0, 0.07), m["metal"], parent=root)
        cylinder(0.014, h * 0.5, (0, 0, h * 0.25), m["wood"], verts=6, parent=root)
    elif kind == "fork":
        box((0.1, 0.014, 0.016), (0, 0, h), m["metal"], parent=root)
        for dx in (-0.04, 0.0, 0.04):
            box((0.012, 0.012, 0.11), (dx, 0, h + 0.055), m["metal"], parent=root)
    elif kind == "pick":
        box((0.2, 0.018, 0.026), (0, 0, h - 0.02), m["metal"], rot=(0, math.radians(8), 0), parent=root)
    return root


def _bench(m, x, y, length=0.42, rot=0.0):
    root = _root(x, y, 0.0, rot)
    box((length, 0.12, 0.035), (0, 0, 0.13), m["wood"], parent=root)
    for dx in (-length * 0.38, length * 0.38):
        box((0.05, 0.1, 0.12), (dx, 0, 0.06), m["timber"], parent=root)
    return root


def _lantern(m, x, y, z=0.0, post=0.62, mat="iron"):
    """A post lantern with a warm light inside."""
    cylinder(0.022, post, (x, y, z + post / 2), m["timber"], verts=8)
    box((0.15, 0.03, 0.03), (x + 0.04, y, z + post - 0.02), m["timber"])
    lz = z + post - 0.12
    box((0.06, 0.06, 0.08), (x + 0.09, y, lz), m["lit"], bevel=False)
    for dx in (-0.032, 0.032):
        for dy in (-0.032, 0.032):
            box((0.012, 0.012, 0.09), (x + 0.09 + dx, y + dy, lz), m[mat], bevel=False)
    cylinder(0.055, 0.04, (x + 0.09, y, lz + 0.06), m[mat], verts=8, radius_top=0.01)


def _wall_lantern(m, wall, u, z):
    """A lantern on an iron bracket beside a door."""
    wall.box(u, z + 0.08, 0.02, 0.02, 0.12, m["iron"])
    p = wall.pt(u, z, 0.1)
    box((0.055, 0.055, 0.075), p, m["lit"], bevel=False)
    cylinder(0.05, 0.035, (p[0], p[1], p[2] + 0.052), m["iron"], verts=8, radius_top=0.01)
    box((0.065, 0.065, 0.012), (p[0], p[1], p[2] - 0.042), m["iron"], bevel=False)


def _path(m, pts, seed=0, r=0.075, mat="stone", spacing=0.2):
    """Stepping stones along a polyline of (x, y) points."""
    rng = random.Random(seed)
    shades = variants(m[mat], 0.1)
    for (ax, ay), (bx, by) in zip(pts, pts[1:]):
        n = max(1, int(math.hypot(bx - ax, by - ay) / spacing))
        for k in range(n):
            t = (k + 0.5) / n
            x = ax + (bx - ax) * t + rng.uniform(-0.03, 0.03)
            y = ay + (by - ay) * t + rng.uniform(-0.03, 0.03)
            rr = r * rng.uniform(0.8, 1.15)
            cylinder(rr, 0.024, (x, y, 0.012), rng.choice(shades), verts=7, smooth=False).rotation_euler = (0, 0, rng.uniform(0, 3))


def _fence(m, a, b, posts=4, h=0.3, mat="timber", rail="wood"):
    """A low post-and-rail fence from a to b."""
    ax, ay = a
    bx, by = b
    ln = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    for k in range(posts):
        t = k / (posts - 1)
        box((0.05, 0.05, h), (ax + (bx - ax) * t, ay + (by - ay) * t, h / 2), m[mat])
        cylinder(0.026, 0.02, (ax + (bx - ax) * t, ay + (by - ay) * t, h + 0.008), m[mat], verts=6, radius_top=0.005)
    for z in (h * 0.42, h * 0.82):
        box((ln, 0.026, 0.035), ((ax + bx) / 2, (ay + by) / 2, z), m[rail], rot=(0, 0, ang))


def _cart(m, x, y, rot=0.0, load="sacks", seed=0):
    """A two-wheeled hand cart with shafts, loaded."""
    root = _root(x, y, 0.0, rot)
    box((0.42, 0.28, 0.04), (0, 0, 0.17), m["wood"], parent=root)
    for dy in (-0.15, 0.15):
        box((0.44, 0.025, 0.1), (0, dy, 0.23), m["wood"], parent=root)
    for dx in (-0.22, 0.22):
        box((0.025, 0.3, 0.1), (dx, 0, 0.23), m["timber"], parent=root)
    for dy in (-0.11, 0.11):  # shafts
        box((0.42, 0.03, 0.03), (0.38, dy, 0.15), m["timber"], rot=(0, math.radians(14), 0), parent=root)
    for dy in (-0.185, 0.185):
        ring(0.125, 0.016, (0.0, dy, 0.13), m["timber"], rot=(math.radians(90), 0, 0), parent=root, segments=16)
        for k in range(4):
            box((0.012, 0.012, 0.24), (0.0, dy, 0.13), m["wood"], rot=(0, math.pi * k / 4, 0), parent=root)
        cylinder(0.03, 0.05, (0, dy, 0.13), m["iron"], verts=8, rot=(math.radians(90), 0, 0), parent=root)
    if load == "sacks":
        for (dx, dy, dz) in ((-0.1, -0.05, 0.2), (0.1, 0.05, 0.2), (0.0, 0.0, 0.32)):
            sphere(0.1, (dx, dy, dz), m["sack"], scale=(1.0, 0.8, 0.75), parent=root)
    elif load == "hay":
        hay = sphere(0.2, (0, 0, 0.26), m["straw"], scale=(1.15, 0.8, 0.6), subdiv=3, parent=root)
        lumpy(hay, strength=0.04, size=0.08, seed=seed)
    elif load == "logs":
        for k, (dy, dz) in enumerate(((-0.07, 0.24), (0.07, 0.24), (0.0, 0.35))):
            cylinder(0.065, 0.55, (0, dy, dz), m["bark"], verts=9, rot=(0, math.radians(90), 0), parent=root)
    elif load in ("ore", "stone", "coal"):
        mat = m["ore"] if load == "ore" else m["coal"] if load == "coal" else m["cut_stone"]
        for k, (dx, dy) in enumerate(((-0.1, -0.06), (0.08, 0.06), (0.0, -0.02), (-0.06, 0.08), (0.12, -0.07))):
            chunk = sphere(0.07, (dx, dy, 0.25 + 0.03 * (k % 2)), mat, subdiv=1, smooth=False, parent=root)
            lumpy(chunk, strength=0.02, size=0.05, seed=seed + k)
    return root


def _wall_banner(m, wall, u, z_top, w=0.24, h=0.55, out=0.02):
    """A team banner hanging from a rod with gilded finials and a
    swallowtail hem."""
    wall.box(u, z_top, w + 0.1, 0.025, 0.025, m["timber"], out=out + 0.02)
    for s in (-1, 1):
        sphere(0.022, wall.pt(u + s * (w / 2 + 0.06), z_top, out + 0.032), m["gold"], subdiv=1)
    wall.box(u, z_top - h / 2 + 0.03, w, h - 0.06, 0.018, m["team"], out=out + 0.012)
    for s in (-1, 1):  # two tails
        wall.box(u + s * w / 4, z_top - h + 0.03, w / 2 - 0.01, 0.08, 0.018, m["team"], out=out + 0.012, tilt=s * 0.35)
    wall.box(u, z_top - 0.07, w, 0.025, 0.01, m["gold"], out=out + 0.03, bevel=False)
    wall.box(u, z_top - h + 0.1, w, 0.02, 0.01, m["gold"], out=out + 0.03, bevel=False)


def _flag(m, x, y, z, pole=0.75, w=0.42, h=0.26):
    """A pole with a swallowtail team flag flying toward +Y and a gilt knob."""
    cylinder(0.02, pole, (x, y, z + pole / 2), m["wood"], verts=8)
    sphere(0.035, (x, y, z + pole + 0.02), m["gold"], subdiv=1)
    fz = z + pole - h / 2 - 0.04
    box((0.03, w * 0.7, h), (x, y + 0.02 + w * 0.35, fz), m["team"])
    for s in (-1, 1):
        box((0.03, w * 0.32, h * 0.42), (x, y + w * 0.78, fz + s * h * 0.27), m["team"], rot=(s * 0.25, 0, 0))


def _well(m, x, y, roof="roof_tile", style="tile"):
    """A round stone well with a winch, a bucket and a little roof."""
    cylinder(0.17, 0.24, (x, y, 0.12), m["stone"], verts=14)
    ring(0.17, 0.03, (x, y, 0.24), m["cut_stone"], segments=16)
    cylinder(0.13, 0.01, (x, y, 0.22), m["water"], verts=14)
    for dy in (-0.15, 0.15):
        box((0.04, 0.04, 0.5), (x, y + dy, 0.45), m["timber"])
    cylinder(0.025, 0.34, (x, y, 0.56), m["wood"], verts=8, rot=(math.radians(90), 0, 0))
    cylinder(0.005, 0.18, (x, y, 0.46), m["rope"], verts=4)
    cylinder(0.04, 0.06, (x - 0.02, y - 0.24, 0.27), m["wood"], verts=10, radius_top=0.05)
    root = _root(x, y, 0.7, math.radians(90))
    tiled_gable(0.38, 0.28, 0.16, (0, 0, 0), m[roof], style=style, overhang=0.04, thickness=0.025, seed=3, parent=root)


def _hay_bale(m, x, y, z=0.0, rot=0.0):
    root = _root(x, y, z, rot)
    box((0.26, 0.16, 0.14), (0, 0, 0.07), m["straw"], parent=root)
    for dx in (-0.07, 0.07):
        box((0.018, 0.168, 0.148), (dx, 0, 0.07), m["rope"], parent=root, bevel=False)
    return root


def _amphora(m, x, y, z=0.0, h=0.28, mat="roof_tile"):
    """A clay amphora: bulging body, neck, rim and two handles."""
    sphere(h * 0.3, (x, y, z + h * 0.4), m[mat], scale=(1, 1, 1.35), subdiv=2)
    cylinder(h * 0.08, h * 0.25, (x, y, z + h * 0.82), m[mat], verts=10)
    ring(h * 0.09, 0.012, (x, y, z + h * 0.95), m[mat], segments=12)
    for s in (-1, 1):
        ring(h * 0.08, 0.01, (x + s * h * 0.12, y, z + h * 0.76), m[mat], rot=(math.radians(90), 0, 0), segments=10)


def _potted_shrub(m, x, y, r=0.1, tall=False, seed=0):
    cylinder(r * 0.8, r * 0.9, (x, y, r * 0.45), m["roof_tile"], verts=12, radius_top=r)
    ring(r, 0.015, (x, y, r * 0.9), m["roof_tile"], segments=14)
    if tall:  # a little cypress
        bush = cylinder(r * 0.9, r * 4.5, (x, y, r * 3.0), m["hedge"], verts=10, radius_top=r * 0.1)
    else:
        bush = sphere(r * 1.15, (x, y, r * 1.7), m["hedge"], subdiv=2)
    lumpy(bush, strength=0.03, size=0.06, seed=seed)


def _stone_lantern(m, x, y, s=1.0):
    """An East Asian stone lantern: base, shaft, lit fire box, curved cap."""
    box((0.18 * s, 0.18 * s, 0.05 * s), (x, y, 0.025 * s), m["stone"])
    cylinder(0.04 * s, 0.26 * s, (x, y, 0.18 * s), m["stone"], verts=8)
    box((0.16 * s, 0.16 * s, 0.04 * s), (x, y, 0.32 * s), m["stone"])
    box((0.11 * s, 0.11 * s, 0.1 * s), (x, y, 0.39 * s), m["lit"], bevel=False)
    for dx in (-1, 1):
        for dy in (-1, 1):
            box((0.025 * s, 0.025 * s, 0.1 * s), (x + dx * 0.055 * s, y + dy * 0.055 * s, 0.39 * s), m["stone"], bevel=False)
    tiled_pagoda(0.14 * s, 0.14 * s, 0.09 * s, (x, y, 0.44 * s), m["stone"], style="slate", overhang=0.05 * s, flare=0.035 * s, ridge=0.01, sag=0.0, thickness=0.02, ornaments=False)
    sphere(0.025 * s, (x, y, 0.55 * s), m["stone"], subdiv=1)


def _paper_lantern(m, x, y, z, r=0.06):
    """A hanging red paper lantern with a warm glow."""
    sphere(r, (x, y, z), m["lacquer"], scale=(1, 1, 1.25), subdiv=2)
    sphere(r * 0.7, (x, y, z), m["lit"], subdiv=1)
    for dz in (-r * 1.2, r * 1.2):
        cylinder(r * 0.45, 0.02, (x, y, z + dz), m["timber"], verts=8)


def _shoji(m, wall, u0, u1, z0, z1, cols=3, rows=4, mat="timber", lit=False):
    """Paper screen panels in a lattice between posts."""
    wall.box((u0 + u1) / 2, (z0 + z1) / 2, u1 - u0, z1 - z0, 0.012, m["lit"] if lit else m["paper"], out=-0.004, bevel=False)
    for k in range(cols + 1):
        wall.box(u0 + (u1 - u0) * k / cols, (z0 + z1) / 2, 0.022, z1 - z0, 0.02, m[mat], bevel=False)
    for k in range(rows + 1):
        wall.box((u0 + u1) / 2, z0 + (z1 - z0) * k / rows, u1 - u0, 0.022, 0.02, m[mat], bevel=False)


def _bamboo_fence(m, a, b, h=0.3, n=None):
    ax, ay = a
    bx, by = b
    ln = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    n = n or max(2, int(ln / 0.05))
    for k in range(n):
        t = (k + 0.5) / n
        cylinder(0.018, h * (0.92 + 0.08 * (k % 2)), (ax + (bx - ax) * t, ay + (by - ay) * t, h * 0.46), m["bamboo"], verts=6)
    for z in (h * 0.3, h * 0.75):
        box((ln, 0.03, 0.025), ((ax + bx) / 2, (ay + by) / 2, z), m["timber"], rot=(0, 0, ang))


def _rice_bales(m, x, y, rot=0.0):
    """Straw rice bales tied with rope, stacked two and one."""
    root = _root(x, y, 0.0, rot)
    for (dx, dz) in ((-0.12, 0.1), (0.12, 0.1), (0.0, 0.27)):
        cylinder(0.1, 0.26, (dx, 0, dz), m["straw"], verts=12, rot=(math.radians(90), 0, 0), parent=root)
        for dy in (-0.08, 0.08):
            ring(0.1, 0.01, (dx, dy, dz), m["rope"], rot=(math.radians(90), 0, 0), parent=root, segments=12)
        cylinder(0.075, 0.27, (dx, 0, dz), tint(m["straw"], 0.8), verts=12, rot=(math.radians(90), 0, 0), parent=root)
    return root


def _dormer(m, x, y, z0, facing, width=0.34, length=0.6, lit=False, roof="roof_tile", style="tile", wall_mat="plaster"):
    """A gabled dormer window standing out of a roof slope, its gable end
    facing -X or -Y (`facing`); (x, y) is the centre of that gable end."""
    h = 0.36
    if facing == "-y":
        box((width, length, h), (x, y + length / 2, z0 + h / 2), m[wall_mat])
        root = _root(x, y + length / 2, z0 + h, math.radians(90))
        wall = Wall("-y", y)
    else:
        box((length, width, h), (x + length / 2, y, z0 + h / 2), m[wall_mat])
        root = _root(x + length / 2, y, z0 + h, 0.0)
        wall = Wall("-x", x)
    tiled_gable(length, width, 0.17, (0, 0, 0), m[roof], style=style, overhang=0.05, thickness=0.03, end_mat=m[wall_mat], trim=m["timber"], seed=7, parent=root)
    u = x if facing == "-y" else y
    _window(m, wall, u, z0 + h * 0.55, w=0.14, h=0.17, shutters=False, lit=lit, sill="timber")


def town_center():
    """A two-storey half-timbered hall with a jettied upper floor, a tiled
    hip roof with dormers and chimneys, an open belfry, and a busy yard."""
    m = BM()
    dirt_patch(2.0, 2.0, seed=1)
    # Stone foundation and steps.
    box((2.7, 2.7, 0.24), (0, 0, 0.12), tint(m["stone"], 0.72))
    for side in ("-x", "-y"):
        masonry(Wall(side, -1.35), -1.35, 1.35, 0.0, 0.24, m["stone"], block=(0.28, 0.12), seed=1)
    quoins(-1.35, -1.35, 0.0, 0.24, m["cut_stone"], course=0.12, proud=0.016)
    box((1.0, 0.3, 0.12), (0, -1.5, 0.06), m["cut_stone"])
    box((0.8, 0.16, 0.2), (0, -1.42, 0.1), m["cut_stone"])
    _path(m, [(0.0, -1.72), (0.15, -1.98)], seed=2, r=0.09)

    # Ground floor: stone plinth, then plaster in a timber frame.
    box((2.2, 2.2, 0.92), (0, 0, 0.7), m["plaster"])
    front, left = Wall("-y", -1.1), Wall("-x", -1.1)
    for wall in (front, left):
        masonry(wall, -1.1, 1.1, 0.24, 0.42, m["stone"], block=(0.24, 0.09), seed=3, holes=((-0.24, 0.24, 0.2, 1.2),) if wall is front else ())
        wall.box(0.0, 0.43, 2.24, 0.03, 0.045, m["cut_stone"])
    _half_timber(m, front, -1.1, 1.1, 0.42, 1.16, bays=5, braces=(0, 4), skip=(2,))
    _half_timber(m, left, -1.1, 1.1, 0.42, 1.16, bays=5, braces=(0, 2, 4))
    _door(m, front, 0.0, w=0.36, h=0.64, z0=0.24, step=None)
    _wall_lantern(m, front, 0.33, 0.78)
    for u, lit in ((-0.44, True), (0.44, False)):
        _window(m, front, u, 0.8, w=0.18, h=0.26, lit=lit, box_flowers=True)
    for u in (-0.44, 0.44):
        _window(m, left, u, 0.8, w=0.18, h=0.26, box_flowers=u < 0)

    # Jettied upper floor, carried on joists.
    box((2.4, 2.4, 0.62), (0, 0, 1.47), m["plaster"])
    for wall in (front, left):
        _jetty_joists(m, wall, -1.1, 1.1, 1.13, 9)
    front_up, left_up = Wall("-y", -1.2), Wall("-x", -1.2)
    for wall in (front_up, left_up):
        _half_timber(m, wall, -1.2, 1.2, 1.16, 1.78, bays=6, braces=(0, 5), rail=0.0)
        for u, lit in ((-0.6, wall is left_up), (0.6, wall is front_up)):
            _window(m, wall, u, 1.47, w=0.18, h=0.22, lit=lit, sill="timber")
        _wall_banner(m, wall, 0.0, 1.72, w=0.26, h=0.52)

    # Tiled hip roof with a team-coloured fascia, dormers and chimneys.
    tiled_hip(2.4, 2.4, 1.15, (0, 0, 1.78), m["roof_tile"], style="tile", overhang=0.22, ridge=0.5, trim=m["team"], seed=1)
    _dormer(m, -0.55, -1.18, 1.9, "-y")
    _dormer(m, -1.18, 0.5, 1.9, "-x", lit=True)
    _chimney(m, 0.8, 0.25, 2.1, 2.8, seed=4)
    _chimney(m, -0.7, 0.85, 1.9, 2.62, w=0.2, pots=1, seed=5)

    # Open belfry with a bell, under its own little roof, flying the flag.
    box((0.54, 0.54, 0.24), (0, 0, 2.86), m["plaster"])
    for side in ("-x", "-y"):
        Wall(side, -0.27).box(0.0, 2.96, 0.58, 0.05, 0.03, m["timber"])
    for dx in (-0.23, 0.23):
        for dy in (-0.23, 0.23):
            box((0.07, 0.07, 0.34), (dx, dy, 3.15), m["timber"])
    box((0.56, 0.56, 0.05), (0, 0, 3.33), m["timber"])
    cylinder(0.11, 0.17, (0, 0, 3.14), m["gold"], verts=14, radius_top=0.05)
    ring(0.11, 0.015, (0, 0, 3.06), m["gold"], segments=16)
    tiled_hip(0.54, 0.54, 0.36, (0, 0, 3.35), m["roof_tile"], style="tile", overhang=0.1, ridge=0.02, thickness=0.03, seed=2)
    _flag(m, 0, 0, 3.66, pole=0.6)

    # The yard: barrels and crates by the door, a cart, a well, a bench,
    # a woodpile and a lamp post.
    _barrel(m, 0.6, -1.55)
    _barrel(m, 0.78, -1.48, r=0.075, h=0.2)
    _barrel(m, 0.7, -1.72, lying=True, rot=0.3)
    _crate(m, -0.62, -1.55, rot=0.15)
    _crate(m, -0.8, -1.6, s=0.15, rot=-0.2)
    _crate(m, -0.66, -1.54, s=0.13, rot=0.5, z=0.18)
    _sack(m, -0.45, -1.62, rot=0.4)
    _cart(m, -1.62, -0.95, rot=math.radians(100), load="sacks", seed=3)
    _well(m, 1.55, -1.5)
    _bench(m, -1.55, 0.25, rot=math.radians(90))
    _woodpile(m, -1.55, 0.95, length=0.55, rows=3, rot=-math.pi / 2, seed=1)
    _lantern(m, 0.42, -1.88)
    _lean_tool(m, left, -0.85, "shovel", out=0.25)


def _round_shield(m, wall, u, z, r=0.1, out=0.0, boss="metal"):
    """A round team shield with a metal rim and boss, hung on a wall."""
    rot = _disc_rot(wall)
    cylinder(r, 0.025, wall.pt(u, z, out + 0.0125), m["team"], verts=16, rot=rot)
    ring(r, 0.012, wall.pt(u, z, out + 0.025), m[boss], rot=rot, segments=16)
    sphere(r * 0.28, wall.pt(u, z, out + 0.03), m[boss], scale=(1, 1, 1), subdiv=1)


def _weapon_rack(m, x, y, length=0.9, rot=0.0, spear="metal", pole="wood", shields=2):
    """A free-standing rack of spears with shields leaning on it."""
    root = _root(x, y, 0.0, rot)
    for dx in (-length / 2, length / 2):
        box((0.05, 0.05, 0.62), (dx, 0, 0.31), m["timber"], parent=root)
    box((length + 0.08, 0.05, 0.05), (0, 0, 0.6), m["timber"], parent=root)
    box((length + 0.08, 0.06, 0.04), (0, 0.04, 0.16), m["timber"], parent=root)
    n = max(3, int(length / 0.12))
    for k in range(n):
        dx = -length / 2 + 0.08 + (length - 0.16) * k / (n - 1)
        cylinder(0.012, 0.95, (dx, 0.03, 0.5), m[pole], verts=6, rot=(math.radians(-8), 0, 0), parent=root)
        cylinder(0.026, 0.1, (dx, -0.035, 1.0), m[spear], verts=6, radius_top=0.0, parent=root)
    for k in range(shields):
        dx = -length * 0.25 + k * length * 0.5
        sh = cylinder(0.13, 0.025, (dx, -0.08, 0.2), m["team"], verts=16, rot=(math.radians(75), 0, 0), parent=root)
        ring(0.13, 0.012, (dx, -0.095, 0.2), m["metal"], rot=(math.radians(75), 0, 0), parent=root, segments=16)
        sphere(0.035, (dx, -0.1, 0.2), m["metal"], subdiv=1, parent=root)
    return root


def _training_dummy(m, x, y, rot=0.0, body="sack"):
    """A straw-stuffed practice dummy on a post with outstretched arms."""
    root = _root(x, y, 0.0, rot)
    cylinder(0.03, 0.85, (0, 0, 0.42), m["timber"], verts=8, parent=root)
    for a in (0, 2.1, 4.2):  # feet
        box((0.2, 0.04, 0.03), (0.07 * math.cos(a), 0.07 * math.sin(a), 0.015), m["timber"], rot=(0, 0, a), parent=root)
    box((0.05, 0.5, 0.05), (0, 0, 0.64), m["wood"], parent=root)
    sphere(0.13, (0, 0, 0.58), m[body], scale=(0.9, 1.05, 1.4), parent=root)
    ring(0.12, 0.012, (0, 0, 0.5), m["rope"], parent=root, segments=14)
    sphere(0.075, (0, 0, 0.84), m[body], parent=root)
    for dy in (-0.25, 0.25):
        sphere(0.04, (0, dy, 0.64), m["straw"], parent=root)
    return root


def _archery_target(m, x, y, rot=0.0):
    root = _root(x, y, 0.0, rot)
    for a in (-0.35, 0.35):
        box((0.04, 0.04, 0.6), (0.06, a * 0.4, 0.28), m["timber"], rot=(a, -0.25, 0), parent=root)
    face_rot = (0, math.radians(90 - 14), 0)
    cylinder(0.2, 0.08, (0, 0, 0.36), m["straw"], verts=18, rot=face_rot, parent=root)
    for r, mat in ((0.15, m["team"]), (0.1, m["canvas"]), (0.05, m["team"])):
        cylinder(r, 0.084 + (0.2 - r) * 0.02, (0, 0, 0.36), mat, verts=18, rot=face_rot, parent=root)
    for k in range(2):
        cylinder(0.006, 0.22, (-0.08, 0.03 - k * 0.07, 0.38 + k * 0.05), m["wood"], verts=4, rot=(0, math.radians(76), 0), parent=root)
    return root


def _standard(m, x, y, height=1.4, w=0.3, h=0.46, pole="wood", finial="gold"):
    """A tall pole with a crossbar and a hanging team banner, facing -Y."""
    cylinder(0.024, height, (x, y, height / 2), m[pole], verts=8)
    sphere(0.04, (x, y, height + 0.02), m[finial], subdiv=1)
    box((w + 0.08, 0.025, 0.025), (x, y - 0.02, height - 0.08), m[pole])
    wall = Wall("-y", y - 0.035)
    wall.box(x, height - 0.08 - h / 2, w, h - 0.06, 0.016, m["team"])
    for s in (-1, 1):
        wall.box(x + s * w / 4, height - 0.08 - h + 0.03, w / 2 - 0.01, 0.08, 0.016, m["team"], tilt=s * 0.35)
    wall.box(x, height - 0.16, w, 0.025, 0.01, m["gold"], out=0.016, bevel=False)


def _grindstone(m, x, y, rot=0.0):
    root = _root(x, y, 0.0, rot)
    for dy in (-0.07, 0.07):
        box((0.3, 0.04, 0.04), (0, dy, 0.16), m["timber"], parent=root)
        for dx in (-0.12, 0.12):
            box((0.04, 0.04, 0.18), (dx, dy, 0.08), m["timber"], parent=root)
    cylinder(0.13, 0.06, (0, 0, 0.27), m["cut_stone"], verts=18, rot=(math.radians(90), 0, 0), parent=root)
    cylinder(0.015, 0.22, (0, 0, 0.27), m["iron"], verts=6, rot=(math.radians(90), 0, 0), parent=root)
    box((0.015, 0.015, 0.08), (0, -0.11, 0.24), m["iron"], parent=root)
    return root


def barracks():
    """A stone-and-timber barracks under a slate roof: shields on the walls,
    a spear rack, a practice dummy, an archery butt and the colours."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=2)
    box((2.5, 1.7, 0.2), (0, 0, 0.1), tint(m["stone"], 0.72))
    for wall, a, b in ((Wall("-y", -0.85), -1.25, 1.25), (Wall("-x", -1.25), -0.85, 0.85)):
        masonry(wall, a, b, 0.0, 0.2, m["stone"], block=(0.26, 0.1), seed=5)
    box((0.8, 0.22, 0.1), (0, -0.96, 0.05), m["cut_stone"])
    _path(m, [(0.0, -1.15), (-0.05, -1.48)], seed=4, r=0.08)

    # Ground storey of rough stone with dressed corners.
    box((2.3, 1.5, 0.62), (0, 0, 0.51), tint(m["dark_stone"], 0.7))
    front, left = Wall("-y", -0.75), Wall("-x", -1.15)
    door = (-0.32, 0.32, 0.0, 0.9)
    masonry(front, -1.15, 1.15, 0.2, 0.82, m["dark_stone"], block=(0.25, 0.11), seed=6, holes=(door,))
    masonry(left, -0.75, 0.75, 0.2, 0.82, m["dark_stone"], block=(0.25, 0.11), seed=7)
    quoins(-1.15, -0.75, 0.2, 0.82, m["cut_stone"], course=0.124)
    quoins(1.15, -0.75, 0.2, 0.82, m["cut_stone"], dx=-1, course=0.124)
    quoins(-1.15, 0.75, 0.2, 0.82, m["cut_stone"], dy=-1, course=0.124)
    _door(m, front, 0.0, w=0.5, h=0.6, z0=0.2, frame="cut_stone", planks=6, arch=True, step=None)
    for u in (-0.72, 0.72):
        _round_shield(m, front, u, 0.55, r=0.12)
    _round_shield(m, left, 0.0, 0.55, r=0.12)

    # Board-and-batten upper storey with shuttered windows.
    box((2.3, 1.5, 0.5), (0, 0, 1.07), m["wood"])
    for wall, a, b in ((front, -1.15, 1.15), (left, -0.75, 0.75)):
        n = int((b - a) / 0.14)
        for k in range(n + 1):
            wall.box(a + (b - a) * k / n, 1.07, 0.03, 0.48, 0.015, m["timber"], bevel=False)
        wall.box((a + b) / 2, 0.85, b - a + 0.06, 0.07, 0.05, m["timber"])
    for u, lit in ((-0.72, False), (0.0, True), (0.72, False)):
        _window(m, front, u, 1.1, w=0.18, h=0.2, lit=lit, sill="timber")
    _window(m, left, 0.0, 1.1, w=0.18, h=0.2, sill="timber")

    # Slate roof with timber barge boards; a shield on the gable.
    tiled_gable(2.3, 1.5, 0.8, (0, 0, 1.32), m["slate"], style="slate", overhang=0.16, end_mat=m["wood"], trim=m["timber"], seed=2)
    gable = Wall("-x", -1.15)
    for k in range(5):
        gable.box(-0.3 + k * 0.15, 1.55, 0.03, 0.4 - abs(k - 2) * 0.12, 0.015, m["timber"], bevel=False)
    _round_shield(m, gable, 0.0, 1.62, r=0.13, out=0.02)
    for s in (-1, 1):  # crossed swords behind the shield
        gable.box(0.0, 1.62, 0.5, 0.025, 0.015, m["metal"], out=0.012, tilt=s * 0.75)
    _chimney(m, 0.65, 0.35, 1.6, 2.12, w=0.2, pots=0, mat="dark_stone", seed=8)

    # The yard.
    _weapon_rack(m, -1.45, 0.05, length=0.95, rot=-math.pi / 2)
    _training_dummy(m, 0.75, -1.2)
    _archery_target(m, 1.5, -0.75, rot=math.radians(-55))
    _grindstone(m, -1.4, -1.15, rot=0.4)
    _barrel(m, 1.45, -0.1)
    _barrel(m, 1.6, 0.08, r=0.075, h=0.2)
    _crate(m, -0.72, -1.12, rot=0.2)
    _standard(m, -1.05, -1.3, height=1.35)
    _standard(m, -1.5, 0.8, height=1.35)


# Resource nodes --------------------------------------------------------------


def _tree_mats(m):
    return {
        "bark": m["bark"],
        "bark_dark": paint("bark_dark", (0.25, 0.17, 0.11), (0.14, 0.09, 0.06), scale=12),
        "leaf": m["leaf"],
        "leaf_dark": paint("leaf_dark", (0.24, 0.42, 0.16), (0.1, 0.23, 0.09), scale=5),
        "leaf_lit": paint("leaf_lit", (0.47, 0.64, 0.24), (0.27, 0.44, 0.15), scale=5),
        "birch": paint("birch_bark", (0.93, 0.91, 0.85), (0.74, 0.72, 0.66), scale=8),
        "birch_mark": paint("birch_mark", (0.17, 0.15, 0.14), (0.08, 0.07, 0.07)),
        "birch_leaf": paint("birch_leaf", (0.55, 0.68, 0.26), (0.33, 0.48, 0.16), scale=5),
        "birch_leaf_dark": paint("birch_leaf_dark", (0.36, 0.52, 0.19), (0.18, 0.33, 0.11), scale=5),
        "pine": m["pine"],
        "pine_dark": paint("pine_dark", (0.13, 0.31, 0.19), (0.05, 0.16, 0.1), scale=6),
        "pine_lit": paint("pine_lit", (0.3, 0.5, 0.27), (0.15, 0.31, 0.16), scale=6),
    }


def _roots(mat, count, trunk_r, rng, length=0.3):
    """Root flares spreading from the foot of a trunk, thick end inside it."""
    phase = rng.uniform(0.0, 2.0 * math.pi)
    for i in range(count):
        a = phase + 2.0 * math.pi * i / count + rng.uniform(-0.3, 0.3)
        ln = length * rng.uniform(0.75, 1.15)
        d = trunk_r * 0.5 + ln * 0.42
        cylinder(
            trunk_r * 0.62,
            ln,
            (d * math.cos(a), d * math.sin(a), 0.05),
            mat,
            verts=6,
            radius_top=trunk_r * 0.2,
            rot=(0, math.radians(106), a),
        )


def _bark_ridges(mat, r0, r1, height, count, rng):
    """Raised vertical ridges up a tapered trunk, so the bark reads."""
    tilt = math.atan2(r0 - r1, height)
    for i in range(count):
        a = 2.0 * math.pi * i / count + rng.uniform(-0.25, 0.25)
        h = height * rng.uniform(0.45, 0.85)
        z0 = rng.uniform(0.0, height - h)
        r = r0 + (r1 - r0) * (z0 + h / 2) / height
        cylinder(0.024, h, (r * math.cos(a), r * math.sin(a), z0 + h / 2), mat, verts=5, radius_top=0.012, rot=(0, -tilt, a))


def _limb(mat, start, angle, tilt, length, r0, r1=0.015):
    """A branch from `start`, leaning `tilt` from vertical toward `angle`."""
    d = (math.sin(tilt) * math.cos(angle), math.sin(tilt) * math.sin(angle), math.cos(tilt))
    mid = tuple(s + c * length / 2 for s, c in zip(start, d))
    cylinder(r0, length, mid, mat, verts=6, radius_top=r1, rot=(0, tilt, angle))


def _leaf_cluster(x, y, z, r, mat, seed, squash=0.85):
    """A clump of foliage: a sphere broken up into leafy lumps."""
    blob = sphere(r, (x, y, z), mat, scale=(1, 1, squash), subdiv=3)
    lumpy(blob, strength=0.5 * r, size=0.16, seed=seed)
    return blob


def _jagged_rim(cone, depth, points, out=0.16, droop=0.07):
    """Pull alternate rim vertices of a cone out and down into drooping
    bough tips, so a fir tier gets a ragged edge."""
    rim = [v for v in cone.data.vertices if v.co.z < -depth / 2 + 1e-4]
    rim.sort(key=lambda v: math.atan2(v.co.y, v.co.x))
    for i, v in enumerate(rim):
        if i % 2 == 0:
            v.co.x *= 1.0 + out
            v.co.y *= 1.0 + out
            v.co.z -= droop
        else:
            v.co.x *= 1.0 - out * 0.6
            v.co.y *= 1.0 - out * 0.6


def _oak(mats, rng):
    """Broad oak: a stout ridged trunk on spreading roots, limbs out to a wide
    crown of leaf clusters, lit on top and darker underneath."""
    cylinder(0.14, 1.05, (0, 0, 0.52), mats["bark"], verts=10, radius_top=0.085)
    _bark_ridges(mats["bark_dark"], 0.14, 0.085, 1.0, 7, rng)
    _roots(mats["bark"], 5, 0.14, rng, length=0.27)
    for i, a in enumerate((0.4, 2.0, 3.4, 4.9)):
        _limb(mats["bark"], (0, 0, 0.85), a, rng.uniform(0.55, 0.8), 0.55, 0.05)
    # A dark core shows through the gaps between clusters, giving depth.
    sphere(0.5, (0, 0, 1.5), mats["leaf_dark"], scale=(1, 1, 0.8), subdiv=2)
    seed = 300
    _leaf_cluster(0.02, 0.0, 1.9, 0.44, mats["leaf_lit"], seed)
    for k in range(7):
        a = k * 2.0 * math.pi / 7 + rng.uniform(-0.2, 0.2)
        rr = rng.uniform(0.36, 0.44)
        z = rng.uniform(1.42, 1.66)
        mat = mats["leaf"] if k % 3 else mats["leaf_lit"]
        _leaf_cluster(rr * math.cos(a), rr * math.sin(a), z, rng.uniform(0.32, 0.4), mat, seed + 1 + k)
    for k in range(4):
        a = (k + 0.5) * 2.0 * math.pi / 4 + rng.uniform(-0.3, 0.3)
        _leaf_cluster(0.36 * math.cos(a), 0.36 * math.sin(a), 1.2, 0.3, mats["leaf_dark"], seed + 10 + k, squash=0.7)
    # Small tufts on the rim break up the silhouette.
    for k in range(9):
        a = k * 2.0 * math.pi / 9 + rng.uniform(-0.2, 0.2)
        rr = rng.uniform(0.5, 0.56)
        z = rng.uniform(1.3, 1.8)
        _leaf_cluster(rr * math.cos(a), rr * math.sin(a), z, rng.uniform(0.17, 0.21), mats["leaf"], seed + 20 + k)


def _birch(mats, rng):
    """Twin-stemmed birch: slender white trunks with dark bark marks and a
    tall, airy crown of small yellow-green clusters."""
    cylinder(0.095, 0.2, (0, 0, 0.1), mats["bark_dark"], verts=10, radius_top=0.085)  # rough foot
    _roots(mats["bark_dark"], 4, 0.09, rng, length=0.22)
    stems = [((0.0, 0.0, 0.0), 0.0, 0.0, 1.95, 0.085), ((0.03, -0.03, 0.0), -0.75, 0.2, 1.45, 0.06)]
    for (sx, sy, sz), angle, tilt, length, r in stems:
        _limb(mats["birch"], (sx, sy, sz), angle, tilt, length, r, r * 0.45)
        dx, dy = math.sin(tilt) * math.cos(angle), math.sin(tilt) * math.sin(angle)
        for _ in range(int(length * 7)):
            t = rng.uniform(0.12, 0.85)
            z = length * t * math.cos(tilt)
            a = rng.uniform(0, 2.0 * math.pi)
            rr = r * (1.0 - 0.55 * t) + 0.004
            box(
                (0.012, rng.uniform(0.03, 0.06), rng.uniform(0.012, 0.022)),
                (sx + dx * length * t + rr * math.cos(a), sy + dy * length * t + rr * math.sin(a), z),
                mats["birch_mark"],
                rot=(0, 0, a),
                bevel=False,
            )
    _limb(mats["birch"], (0, 0, 1.1), 2.4, 0.7, 0.4, 0.03)
    _limb(mats["birch"], (0, 0, 1.35), 0.6, 0.6, 0.35, 0.025)
    seed = 330
    clusters = [(0.0, 0.0, 2.2, 0.3, "birch_leaf")]
    for k in range(14):
        a = k * 2.4 + rng.uniform(-0.3, 0.3)
        z = 1.2 + 1.0 * k / 13 + rng.uniform(-0.05, 0.05)
        rr = 0.36 * (1.0 - 0.55 * (k / 13) ** 2) + rng.uniform(-0.04, 0.04)
        mat = "birch_leaf_dark" if z < 1.5 or k % 3 == 1 else "birch_leaf"
        clusters.append((rr * math.cos(a), rr * math.sin(a), z, rng.uniform(0.17, 0.23), mat))
    sphere(0.32, (0, 0, 1.75), mats["birch_leaf_dark"], scale=(1, 1, 1.6), subdiv=2)  # core
    for i, (x, y, z, r, mat) in enumerate(clusters):
        _leaf_cluster(x, y, z, r, mats[mat], seed + i, squash=1.15)


def _fir_tree(mats, rng):
    """Fir: a short trunk on roots under tiers of drooping boughs, each tier
    darker underneath and ragged at the rim with branch tips."""
    cylinder(0.09, 0.9, (0, 0, 0.45), mats["bark"], verts=8, radius_top=0.04)
    _bark_ridges(mats["bark_dark"], 0.09, 0.05, 0.5, 5, rng)
    _roots(mats["bark"], 4, 0.09, rng, length=0.24)
    tiers = [(0.66, 0.42, 0.5), (0.58, 0.72, 0.48), (0.5, 1.0, 0.46), (0.42, 1.28, 0.44), (0.34, 1.54, 0.42), (0.25, 1.78, 0.38), (0.16, 2.0, 0.34)]
    seed = 360
    for i, (r, z, h) in enumerate(tiers):
        mat = mats["pine_lit"] if i % 2 else mats["pine"]
        # Shadowed underside, then the bough cone.
        cylinder(r * 0.92, 0.1, (0, 0, z + 0.03), mats["pine_dark"], verts=12, radius_top=r * 0.6)
        points = 7 + int(r * 10)
        cone = cylinder(r, h, (0, 0, z + h / 2), mat, verts=2 * points, radius_top=0.02, smooth=False)
        cone.rotation_euler = (0, 0, rng.uniform(0, math.pi))
        _jagged_rim(cone, h, points)
        lumpy(cone, strength=0.05, size=0.2, seed=seed + i)
    cylinder(0.035, 0.22, (0, 0, 2.43), mats["pine_lit"], verts=6, radius_top=0.0)  # leader shoot


def tree(seed):
    """Three species by variant: broad oak, twin birch, fir."""
    rng = random.Random(seed)
    mats = _tree_mats(M())
    (_oak, _birch, _fir_tree)[seed % 3](mats, rng)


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


# Lower spurs around each peak, so the slopes break into several crags.
_MOUNTAIN_SPURS = {
    0: [
        (0.32, 0.36, 0.5, 2.3, 1.1, (0.05, 0.05), 0.84),
        (-0.22, -0.36, 0.42, 1.3, 1.1, (-0.04, -0.06), 1.0),
        (-0.58, 0.05, 0.36, 1.05, 1.0, (-0.04, 0.0), 1.0),
    ],
    1: [
        (0.36, 0.3, 0.6, 2.5, 0.8, (0.04, 0.04), 0.88),
        (-0.3, -0.42, 0.45, 1.2, 0.8, (-0.04, -0.06), 1.0),
        (0.12, -0.66, 0.34, 0.9, 0.9, (0.0, -0.04), 1.0),
    ],
    2: [
        (-0.46, -0.22, 0.42, 1.25, 1.0, (-0.05, -0.03), 1.0),
        (0.6, 0.14, 0.44, 1.7, 1.0, (0.05, 0.02), 1.0),
        (-0.1, 0.62, 0.4, 1.5, 1.0, (0.0, 0.05), 1.0),
    ],
}
# The camera sees slopes facing -X/-Y; details go on that side (angles in radians).
_FACING = (math.radians(120.0), math.radians(330.0))


def _strata_paint(name, base, shade, band=0.72, period=0.24):
    """paint() with horizontal rock strata: thin darker bands along the
    height, wobbled by noise so they read as bedding rather than stripes.
    Crags stand on Z = 0, so object space height is world height and the
    bands line up from crag to crag."""
    mat = paint(name, base, shade, scale=5)
    if mat.get("strata"):
        return mat
    nodes, links = mat.node_tree.nodes, mat.node_tree.links
    bsdf = nodes["Principled BSDF"]
    colour = bsdf.inputs["Base Color"].links[0].from_socket
    coord = next(n for n in nodes if n.bl_idname == "ShaderNodeTexCoord")
    wave = nodes.new("ShaderNodeTexWave")
    wave.wave_type = "BANDS"
    wave.bands_direction = "Z"
    wave.inputs["Scale"].default_value = 2.0 * math.pi / (20.0 * period)
    wave.inputs["Distortion"].default_value = 3.0
    wave.inputs["Detail"].default_value = 2.0
    links.new(coord.outputs["Object"], wave.inputs["Vector"])
    ramp = nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].position = 0.05
    ramp.color_ramp.elements[0].color = (band, band, band * 1.04, 1.0)
    ramp.color_ramp.elements[1].position = 0.32
    ramp.color_ramp.elements[1].color = (1.0, 1.0, 1.0, 1.0)
    links.new(wave.outputs["Fac"], ramp.inputs["Fac"])
    mix = nodes.new("ShaderNodeMix")
    mix.data_type = "RGBA"
    mix.blend_type = "MULTIPLY"
    mix.inputs[0].default_value = 1.0
    links.new(colour, mix.inputs[6])
    links.new(ramp.outputs["Color"], mix.inputs[7])
    links.new(mix.outputs[2], bsdf.inputs["Base Color"])
    mat["strata"] = 1
    return mat


def _rock(radius, loc, mat, rng, scale=(1, 1, 0.6), rot_z=0.0):
    """Faceted boulder: a coarse icosphere with jittered vertices."""
    obj = sphere(radius, loc, mat, scale=scale, subdiv=1, smooth=False)
    for v in obj.data.vertices:
        v.co *= rng.uniform(0.8, 1.15)
    obj.rotation_euler = (0, 0, rot_z)
    return obj


def _crag_surface(spec, t, a):
    """Approximate point on a crag's slope at height fraction t, angle a,
    and the slope's angle from vertical."""
    x, y, r, h, profile, lean, _ = spec
    rr = r * (1.0 - t) ** profile
    cx, cy = x + lean[0] * t**1.5, y + lean[1] * t**1.5
    slope = math.atan(r * profile * max(1.0 - t, 0.05) ** (profile - 1.0) / h)
    return (cx + rr * math.cos(a), cy + rr * math.sin(a), h * t), slope


def _ledges(spec, rock_mats, snow_mat, rng, count):
    """Jutting shelves of rock on the visible slopes, snow-topped up high."""
    snow = spec[6]
    for _ in range(count):
        t = rng.uniform(0.1, 0.62)
        a = rng.uniform(*_FACING)
        (px, py, pz), _ = _crag_surface(spec, t, a)
        # Sink the shelf into the slope; smaller higher up where the crag thins.
        px, py = px - 0.04 * math.cos(a), py - 0.04 * math.sin(a)
        size = rng.uniform(0.07, 0.11) * (0.6 + spec[2]) * (1.0 - t) ** 0.6
        _rock(size, (px, py, pz), rng.choice(rock_mats), rng, scale=(1.5, 1.1, 0.32), rot_z=a)
        if t >= snow - 0.16:
            _rock(size * 0.9, (px, py, pz + size * 0.2), snow_mat, rng, scale=(1.5, 1.1, 0.14), rot_z=a)


def _snow_streaks(spec, snow_mat, rng, count):
    """Snow runs trickling down the slope below the cap."""
    snow = spec[6]
    for _ in range(count):
        length = rng.uniform(0.07, 0.3) * spec[3] / 3.0
        # Start at the cap and run down, so each streak hangs from the snow.
        t = snow - 0.02 - length / spec[3]
        a = rng.uniform(*_FACING)
        (px, py, pz), slope = _crag_surface(spec, t, a)
        px, py = px - 0.025 * math.cos(a), py - 0.025 * math.sin(a)
        streak = _rock(1.0, (px, py, pz), snow_mat, rng, scale=(0.035, rng.uniform(0.035, 0.06), length))
        streak.rotation_euler = (0, -slope, a)


def _scree(rock_mats, rng, count):
    """Loose stones and a few boulders around the foot of the peak, inside
    its 2x2-tile diamond."""
    placed = 0
    while placed < count:
        x, y = rng.uniform(-0.98, 0.98), rng.uniform(-0.98, 0.98)
        if max(abs(x), abs(y)) < 0.6:
            continue
        size = rng.uniform(0.045, 0.09) if placed % 6 else rng.uniform(0.11, 0.16)
        _rock(size, (x, y, size * 0.25), rng.choice(rock_mats), rng, scale=(1.2, 1.0, 0.7), rot_z=rng.uniform(0, math.pi))
        placed += 1


def mountain(variant):
    """A 2x2 peak of faceted crags with rock strata, jutting ledges, snow
    runs below the cap and scree around the foot."""
    mats = (
        _strata_paint("peak_stone", (0.4, 0.41, 0.43), (0.26, 0.27, 0.3)),
        _strata_paint("peak_slate", (0.32, 0.36, 0.44), (0.2, 0.23, 0.3)),
        paint("peak_crevice", (0.11, 0.11, 0.14), (0.06, 0.06, 0.08), scale=5),
        paint("peak_snow", (0.95, 0.96, 0.98), (0.78, 0.83, 0.92), scale=4),
    )
    rock_mats = (
        mats[0],
        mats[1],
        paint("peak_scree", (0.52, 0.5, 0.47), (0.36, 0.34, 0.32), scale=6),
    )
    rng = random.Random(500 + variant)
    crags = _MOUNTAINS[variant] + _MOUNTAIN_SPURS[variant] + _MOUNTAIN_CORNERS
    for i, spec in enumerate(crags):
        x, y, r, h, profile, lean, snow = spec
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
        _ledges(spec, rock_mats, mats[3], rng, 7 if h > 2.5 else (4 if big else 2))
        if snow < 1.0:
            _snow_streaks(spec, mats[3], rng, 6 if h > 2.5 else 3)
    _scree(rock_mats, rng, 42)


# Worker buildings ------------------------------------------------------------
#
# The camera looks from the -X/-Y side, so fronts and details face -Y and -X.


def _pennant(m, x, y, height=1.1):
    """A pole with a team-coloured pennant, so ownership reads at a glance."""
    cylinder(0.02, height, (x, y, height / 2), m["wood"], verts=8)
    sphere(0.03, (x, y, height + 0.01), m["gold"], subdiv=1)
    box((0.03, 0.3, 0.2), (x, y + 0.15, height - 0.12), m["team"])
    box((0.03, 0.13, 0.13), (x, y + 0.3, height - 0.12), m["team"], rot=(math.radians(45), 0, 0))


def _stook(m, x, y, seed=0):
    """Sheaves of cut wheat stood together to dry."""
    body = cylinder(0.09, 0.26, (x, y, 0.13), m["wheat"], verts=9, radius_top=0.035)
    lumpy(body, strength=0.02, size=0.05, seed=seed)
    ring(0.055, 0.012, (x, y, 0.17), m["rope"], segments=10)
    tuft = sphere(0.06, (x, y, 0.28), tint(m["wheat"], 1.12), scale=(1, 1, 0.8), subdiv=1)
    lumpy(tuft, strength=0.02, size=0.04, seed=seed + 1)


# A farm's half side in tiles (its footprint is 3).
FARM_HALF = 1.5


def farm(stage="ripe"):
    """A fenced wheat field at one stage of its season (`fields.STAGES`):
    turned furrows, then the crop in rows, and at harvest stooks drying in
    the stubble. The game draws a field flat under its workers, so nothing
    here stands taller than the fence but the team pennant."""
    m = BM()
    h = FARM_HALF
    dirt_patch(h, h, seed=11)
    box((2 * h - 0.1, 2 * h - 0.1, 0.04), (0, 0, 0.02), m["soil"])
    soil = fields.soil_material("field_soil", (0.25, 0.18, 0.11), (0.13, 0.09, 0.055))
    # Stooks clear of where the two workers stand (sim work_spot: about
    # (-1.0, 0.65) and (0.55, -1.0)).
    stooks = ((-0.85, -0.7), (0.05, 0.05), (0.95, 0.8), (-0.2, 1.05), (1.05, -0.3), (-1.05, 0.0), (0.4, -0.55), (0.6, 0.35))
    if stage == fields.PIGS:
        fields.pig_pen(-h + 0.12, h - 0.12, -h + 0.16, h - 0.14, seed=11)
    else:
        fields.wheat_field(stage, -h + 0.12, h - 0.12, -h + 0.16, h - 0.14, seed=11, soil=soil, stooks=stooks)
    # Rail fence round the plot, with an open gate at the front.
    e = h - 0.05
    _fence(m, (-e, -e), (-e, e), posts=7)
    _fence(m, (-e, e), (e, e), posts=7)
    _fence(m, (e, e), (e, -e), posts=7)
    _fence(m, (-e, -e), (-0.22, -e), posts=4)
    _fence(m, (0.22, -e), (e, -e), posts=4)
    gate = _root(-0.22, -e, 0.0, math.radians(-60))
    for z in (0.12, 0.25):
        box((0.42, 0.025, 0.035), (0.21, 0, z), m["wood"], parent=gate)
    box((0.48, 0.025, 0.035), (0.21, 0, 0.18), m["wood"], rot=(0, -0.3, 0), parent=gate)
    _pennant(m, -e + 0.03, -e + 0.03, 0.62)


def lumber_camp():
    """An open timber shed, a log pile, a chopping block and a sawhorse."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=12)
    _shed(m, 0.25, 0.4, 1.0, 0.7, 0.7, roof=m["wood"], style="shingle", post=m["timber"])
    _log_stack(m, 0.3, 0.4, rows=(3, 2), length=0.85, r=0.085)  # stored under the shed
    _log_stack(m, -0.4, -0.45, rows=(3, 2, 1), length=0.72)
    _chopping_block(m, 0.42, -0.55)
    _sawhorse(m, -0.55, 0.55)
    _woodpile(m, 0.35, -0.08, length=0.55, rows=3, seed=2)
    _wood_chips(m, 0.42, -0.5, seed=3)
    cylinder(0.12, 0.1, (0.0, -0.78, 0.05), m["wood"], verts=12)  # a stump
    ring(0.07, 0.006, (0.0, -0.78, 0.1), tint(m["wood"], 0.85), segments=12)
    _lean_tool(m, Wall("-x", -0.29), 0.06, "axe", h=0.45)
    _pennant(m, 0.85, -0.85)


def _shed(m, x, y, w, d, h, roof, style="shingle", post=None, braces=True, pagoda=False):
    """An open-sided shed: four posts with knee braces under a roof."""
    post = post or m["timber"]
    for px in (x - w / 2, x + w / 2):
        for py in (y - d / 2, y + d / 2):
            box((0.08, 0.08, h), (px, py, h / 2), post)
    if braces:
        for py in (y - d / 2, y + d / 2):
            for s in (-1, 1):
                px = x + s * (w / 2 - 0.1)
                box((0.2, 0.05, 0.05), (px, py, h - 0.1), post, rot=(0, s * math.radians(45), 0))
        for px in (x - w / 2,):
            for s in (-1, 1):
                box((0.05, 0.2, 0.05), (px, y + s * (d / 2 - 0.1), h - 0.1), post, rot=(-s * math.radians(45), 0, 0))
    for py in (y - d / 2, y + d / 2):
        box((w + 0.1, 0.08, 0.08), (x, py, h - 0.02), post)
    if pagoda:
        tiled_pagoda(w, d, h * 0.4, (x, y, h + 0.02), roof, overhang=0.16, flare=0.1, ridge=w * 0.25, sag=0.1, thickness=0.04, seed=5)
    else:
        tiled_gable(w + 0.1, d + 0.1, h * 0.46, (x, y, h + 0.02), roof, style=style, overhang=0.1, thickness=0.04, trim=m["timber"], seed=5)


def _chopping_block(m, x, y):
    """A broad stump with an axe sunk in it and split wood about."""
    cylinder(0.15, 0.22, (x, y, 0.11), m["bark"], verts=12)
    cylinder(0.14, 0.012, (x, y, 0.224), tint(m["wood"], 1.3, warm=0.05), verts=12)
    ring(0.08, 0.006, (x, y, 0.232), m["wood"], segments=12)
    cylinder(0.018, 0.42, (x - 0.04, y + 0.03, 0.4), m["wood"], verts=6, rot=(0.0, math.radians(-25), 0))
    box((0.12, 0.025, 0.1), (x + 0.02, y, 0.27), m["metal"])
    for k, (dx, dy, a) in enumerate(((0.2, 0.05, 0.3), (-0.18, -0.08, 1.9), (0.05, -0.2, 1.1))):
        box((0.16, 0.05, 0.05), (x + dx, y + dy, 0.025), tint(m["wood"], 1.2), rot=(0, 0, a))


def _sawhorse(m, x, y, log=True):
    for dx in (-0.2, 0.2):
        for s in (-1, 1):
            box((0.04, 0.04, 0.4), (x + dx, y, 0.18), m["timber"], rot=(s * math.radians(18), 0, 0))
    box((0.46, 0.05, 0.05), (x, y, 0.34), m["timber"])
    if log:
        cylinder(0.07, 0.7, (x, y, 0.42), m["bark"], verts=10, rot=(0, math.radians(90), 0))
        cylinder(0.062, 0.012, (x - 0.35, y, 0.42), tint(m["wood"], 1.35), verts=10, rot=(0, math.radians(90), 0))
        # A bow saw resting in the cut.
        root = _root(x + 0.1, y - 0.02, 0.46, 0.0)
        box((0.012, 0.012, 0.16), (0, 0, 0.05), m["metal"], parent=root)
        for dy in (-0.11, 0.11):
            box((0.02, 0.02, 0.2), (0, dy, 0.06), m["wood"], parent=root)
        box((0.02, 0.24, 0.02), (0, 0, 0.16), m["wood"], parent=root)
        box((0.008, 0.22, 0.008), (0, 0, -0.03), m["metal"], parent=root)


def _wood_chips(m, x, y, seed=0, n=8, r=0.3):
    rng = random.Random(seed)
    chip = tint(m["wood"], 1.3, warm=0.05)
    for _ in range(n):
        a, d = rng.uniform(0, 2 * math.pi), rng.uniform(0.12, r)
        box((0.05, 0.025, 0.008), (x + d * math.cos(a), y + d * math.sin(a), 0.016), chip, rot=(0, 0, rng.uniform(0, 3)), bevel=False)


def mine():
    """A timber-framed entrance into a rocky mound, rails and a stone cart."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=13)
    _mine_mound(m, seed=5)
    _mine_portal(m)
    _rails(m, 0.0, -0.25, -0.98)
    _ore_cart(m, 0.0, -0.66, load="stone", seed=13)
    _boulders(m, seed=14)
    _ore_heap(m, 0.62, -0.5, seed=15, radius=0.2)
    _lean_tool(m, Wall("-y", -0.36), 0.42, "pick", h=0.46)
    _lean_tool(m, Wall("-y", -0.36), 0.52, "shovel", h=0.46)
    _crate(m, -0.62, -0.12, rot=0.3)
    _barrel(m, -0.72, 0.1, r=0.075, h=0.2)
    _lantern(m, -0.6, -0.55, post=0.66)
    _pennant(m, 0.55, 0.55, 1.2)


def _mine_mound(m, seed, mat="rock", x=0.25, y=0.35):
    mound = sphere(0.75, (x, y, 0.0), m[mat], scale=(1.0, 0.85, 0.75), subdiv=3)
    lumpy(mound, strength=0.12, size=0.35, seed=seed)
    for k, (dx, dy, r) in enumerate(((-0.45, -0.25, 0.2), (0.55, -0.35, 0.18), (-0.3, 0.45, 0.22))):
        rock = sphere(r, (x + dx, y + dy, r * 0.3), m["dark_stone"], scale=(1.1, 1, 0.8), subdiv=2)
        lumpy(rock, strength=0.06, size=0.15, seed=seed + 10 + k)


def _mine_portal(m, frame="timber", y=-0.25, lantern=True):
    """A timbered adit: posts with braced corners and a lintel, more sets
    of props receding into the dark shaft, and a hanging lantern."""
    box((0.5, 0.3, 0.62), (0, y + 0.1, 0.31), m["window"], bevel=False)  # the dark shaft
    for k, dy in enumerate((0.16, 0.06)):  # props inside, fading into the dark
        mat = tint(m[frame], 0.55 + 0.2 * k)
        for x in (-0.23, 0.23):
            box((0.07, 0.07, 0.6), (x, y + dy, 0.3), mat)
        box((0.52, 0.08, 0.08), (0, y + dy, 0.6), mat)
    for x in (-0.28, 0.28):
        box((0.1, 0.1, 0.72), (x, y, 0.36), m[frame])
        box((0.07, 0.07, 0.2), (x * 0.68, y - 0.02, 0.62), m[frame], rot=(0, math.copysign(math.radians(45), x), 0))
    box((0.8, 0.12, 0.12), (0, y, 0.74), m[frame])
    box((0.3, 0.03, 0.12), (0, y - 0.07, 0.87), m["wood"])  # sign board
    for s in (-1, 1):
        box((0.2, 0.015, 0.02), (0, y - 0.09, 0.87), m["metal"], rot=(0, s * 0.6, 0))
    if lantern:
        cylinder(0.004, 0.1, (0.18, y - 0.1, 0.63), m["iron"], verts=4)
        box((0.05, 0.05, 0.07), (0.18, y - 0.1, 0.55), m["lit"], bevel=False)
        cylinder(0.045, 0.03, (0.18, y - 0.1, 0.6), m["iron"], verts=8, radius_top=0.01)


def _rails(m, x, y0, y1, gauge=0.24, sleeper="timber"):
    """A pair of rails on sleepers from y0 to y1 along Y."""
    n = max(2, int(abs(y1 - y0) / 0.14))
    for k in range(n + 1):
        y = y0 + (y1 - y0) * k / n
        box((gauge + 0.14, 0.06, 0.022), (x, y, 0.012), m[sleeper], rot=(0, 0, 0.04 * ((k % 3) - 1)))
    for dx in (-gauge / 2, gauge / 2):
        box((0.026, abs(y1 - y0), 0.026), (x + dx, (y0 + y1) / 2, 0.035), m["iron"], bevel=False)


def _ore_cart(m, x, y, load="ore", seed=0, rot=0.0):
    """A mine tub on four wheels: flared plank body, iron bands, heaped load."""
    root = _root(x, y, 0.0, rot)
    body = cylinder(0.26, 0.2, (0, 0, 0.22), m["wood"], verts=4, radius_top=0.3, rot=(0, 0, math.pi / 4), parent=root, smooth=False)
    for z in (0.15, 0.29):
        cylinder(0.262 + (z - 0.12) * 0.2, 0.025, (0, 0, z), m["iron"], verts=4, rot=(0, 0, math.pi / 4), parent=root, smooth=False)
    for dx in (-0.13, 0.13):
        for dy in (-0.13, 0.13):
            cylinder(0.065, 0.03, (dx * 1.25, dy, 0.07), m["iron"], verts=12, rot=(0, math.radians(90), 0), parent=root)
    mats = {"ore": [m["ore"], m["ore"], m["gold"]], "stone": [m["cut_stone"], m["stone"]], "coal": [m["coal"]]}[load]
    for k, (dx, dy) in enumerate(((-0.08, -0.06), (0.08, 0.07), (0.0, 0.0), (-0.07, 0.08), (0.09, -0.08))):
        if load == "stone":
            box((0.12, 0.11, 0.09), (dx, dy, 0.33 + 0.04 * (k == 2)), mats[k % 2], rot=(0, 0, k * 0.4), parent=root)
        else:
            chunk = sphere(0.07, (dx, dy, 0.33 + 0.03 * (k % 2)), mats[k % len(mats)], subdiv=1, smooth=False, parent=root)
            lumpy(chunk, strength=0.02, size=0.05, seed=seed + k)
    return root


def _boulders(m, seed, spots=((-0.75, -0.75, 0.08), (0.78, -0.12, 0.1), (-0.35, -0.88, 0.06))):
    for k, (x, y, r) in enumerate(spots):
        rock = sphere(r, (x, y, r * 0.4), m["rock"], subdiv=1, smooth=False)
        lumpy(rock, strength=0.03, size=0.05, seed=seed + k)


def library():
    """A pale stone hall with a columned portico and a cupola."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=14)
    box((2.6, 2.3, 0.2), (0, 0, 0.1), tint(m["stone"], 0.72))
    for wall, a, b in ((Wall("-y", -1.15), -1.3, 1.3), (Wall("-x", -1.3), -1.15, 1.15)):
        masonry(wall, a, b, 0.0, 0.2, m["stone"], block=(0.3, 0.1), seed=14)
    for k in range(3):  # steps
        box((1.6 - k * 0.1, 0.5 - k * 0.12, 0.07), (0, -1.15 + k * 0.06, 0.035 + k * 0.065), m["cut_stone"])
    _path(m, [(0.0, -1.45), (0.1, -1.5)], seed=3, r=0.1)

    # The hall: ashlar walls with a plinth, a cornice and tall arched windows.
    box((2.1, 1.6, 1.1), (0, 0.15, 0.75), tint(m["cut_stone"], 0.75))
    left, front = Wall("-x", -1.05), Wall("-y", -0.65)
    wins = [(y - 0.13, y + 0.13, 0.4, 1.05) for y in (-0.2, 0.5)]
    masonry(left, -0.65, 0.95, 0.3, 1.2, m["cut_stone"], block=(0.3, 0.1), proud=0.01, holes=wins, seed=15, shade=0.06)
    masonry(front, -1.05, 1.05, 0.3, 1.2, m["cut_stone"], block=(0.3, 0.1), proud=0.01, holes=((-0.28, 0.28, 0.2, 1.0),), seed=16, shade=0.06)
    for wall, a, b in ((left, -0.65, 0.95), (front, -1.05, 1.05)):
        wall.box((a + b) / 2, 0.25, b - a + 0.06, 0.1, 0.05, m["stone"])
        wall.box((a + b) / 2, 1.24, b - a + 0.08, 0.06, 0.05, m["stone"])
        wall.box((a + b) / 2, 1.29, b - a + 0.12, 0.04, 0.08, m["cut_stone"])
    quoins(-1.05, -0.65, 0.3, 1.2, m["stone"], course=0.15, proud=0.02)
    for y in (-0.2, 0.5):
        _window(m, left, y, 0.66, w=0.18, h=0.42, frame="stone", shutters=False, lit=True, arch=True, sill="stone")
        left.box(y, 0.66, 0.02, 0.42, 0.03, m["iron"], bevel=False)
    tiled_hip(2.1, 1.6, 0.55, (0, 0.15, 1.3), m["slate"], style="slate", overhang=0.12, ridge=0.6, trim=m["team"], seed=14)

    # Portico: four columns with bases and capitals under a pediment.
    for x in (-0.6, -0.2, 0.2, 0.6):
        box((0.2, 0.2, 0.05), (x, -0.95, 0.225), m["stone"])
        cylinder(0.085, 0.06, (x, -0.95, 0.28), m["plaster"], verts=14)
        cylinder(0.07, 0.86, (x, -0.95, 0.72), m["plaster"], verts=14)
        ring(0.08, 0.018, (x, -0.95, 1.12), m["plaster"], segments=14)
        box((0.2, 0.2, 0.05), (x, -0.95, 1.165), m["stone"])
    box((1.55, 0.6, 0.1), (0, -0.85, 1.24), m["stone"])
    Wall("-y", -1.15).box(0.0, 1.24, 1.57, 0.03, 0.02, m["team"], bevel=False)  # frieze band
    pediment = _root(0, -0.75, 1.29, math.radians(90))
    tiled_gable(0.8, 1.55, 0.32, (0, 0, 0), m["slate"], style="slate", overhang=0.05, thickness=0.04, end_mat=m["cut_stone"], trim=m["stone"], seed=15, parent=pediment)
    _round_shield(m, Wall("-y", -1.2), 0.0, 1.4, r=0.075, boss="gold")
    _door(m, front, 0.0, w=0.4, h=0.66, z0=0.2, frame="stone", planks=4, arch=True, step=None)
    for x in (-0.4, 0.4):  # team banners between the columns
        _wall_banner(m, front, x, 1.05, w=0.18, h=0.55)

    # Cupola: a drum with windows, a ribbed copper dome and a gilt finial.
    cylinder(0.32, 0.06, (0, 0.15, 1.83), m["stone"], verts=20)
    cylinder(0.28, 0.26, (0, 0.15, 1.98), m["cut_stone"], verts=20)
    for k in range(8):
        a = 2 * math.pi * (k + 0.5) / 8
        box((0.06, 0.06, 0.26), (0.28 * math.cos(a), 0.15 + 0.28 * math.sin(a), 1.98), m["stone"], rot=(0, 0, a))
        if 2 <= k <= 5:
            b = 2 * math.pi * k / 8
            box((0.04, 0.09, 0.15), (0.27 * math.cos(b), 0.15 + 0.27 * math.sin(b), 1.98), m["lit"], rot=(0, 0, b), bevel=False)
    cylinder(0.31, 0.04, (0, 0.15, 2.12), m["stone"], verts=20)
    sphere(0.28, (0, 0.15, 2.13), m["copper"], scale=(1, 1, 0.82), subdiv=3)
    for k in range(8):
        ring(0.28, 0.012, (0, 0.15, 2.13), tint(m["copper"], 0.8), rot=(math.radians(90), 0, math.pi * k / 8), segments=24).scale = (1, 0.82, 1)
    cylinder(0.05, 0.1, (0, 0.15, 2.42), m["gold"], verts=10)
    sphere(0.05, (0, 0.15, 2.5), m["gold"], subdiv=2)

    # Lamps by the steps, a scroll rack, benches and potted shrubs.
    _lantern(m, -0.95, -1.25, post=0.6)
    _lantern(m, 0.95, -1.25, post=0.6)
    _scroll_rack(m, left, 0.15, z0=0.2)
    _bench(m, -1.35, -0.55, length=0.4, rot=math.radians(90))
    _potted_shrub(m, -1.3, -1.25, seed=1)
    _potted_shrub(m, 1.3, -1.25, seed=2)
    _crate(m, -1.32, 0.75, rot=0.3)
    _crate(m, -1.3, 0.95, s=0.14, rot=-0.2)


def _scroll_rack(m, wall, u, out=0.0, w=0.36, h=0.5, z0=0.0):
    """A set of shelves stacked with scrolls, against a wall."""
    d = 0.16
    for s in (-1, 1):
        wall.box(u + s * w / 2, z0 + h / 2, 0.035, h, d, m["timber"], out=out)
    for k in range(4):
        z = z0 + 0.05 + k * (h - 0.06) / 3
        wall.box(u, z, w, 0.025, d, m["wood"], out=out)
        if k < 3:
            for j in range(5):
                p = wall.pt(u - w / 2 + 0.05 + j * (w - 0.1) / 4, z + 0.05, out + d / 2)
                rot = (0, math.radians(90), 0) if wall.axis == "x" else (math.radians(90), 0, 0)
                cylinder(0.035, d * 0.9, p, m["paper"], verts=8, rot=rot)
                q = wall.pt(u - w / 2 + 0.05 + j * (w - 0.1) / 4, z + 0.05, out + d * 0.95)
                cylinder(0.02, 0.02, q, m["lacquer"] if j % 2 else m["wood"], verts=8, rot=rot)
    wall.box(u, z0 + h + 0.02, w + 0.08, 0.03, d + 0.03, m["timber"], out=out)


def scaffold(footprint):
    """An open wooden scaffold for a building site of `footprint` tiles."""
    m = BM()
    rng = random.Random(footprint)
    dirt_patch(footprint / 2, footprint / 2, seed=20 + footprint)
    h = footprint / 2 - 0.12
    height = 0.6 * footprint
    # The first course of the walls going up inside the scaffold.
    f = h - 0.14
    t = 0.22
    for s in (-1, 1):
        box((2 * f, t, 0.2), (0, s * (f - t / 2), 0.1), tint(m["stone"], 0.7))
        box((t, 2 * f, 0.2), (s * (f - t / 2), 0, 0.1), tint(m["stone"], 0.7))
    sand = sphere(0.25 * footprint / 2, (f * 0.3, f * 0.25, 0.0), m["sack"], scale=(1.2, 1, 0.45), subdiv=2)
    lumpy(sand, strength=0.03, size=0.1, seed=footprint)
    _stone_blocks(m, -f * 0.25, f * 0.1)
    for side in ("-x", "-y"):
        masonry(Wall(side, -f), -f, f, 0.0, 0.2, m["stone"], block=(0.24, 0.1), seed=footprint)
    for k in range(int(footprint * 2)):  # a ragged second course
        u = -f + 0.12 + k * 0.25
        if u > f - 0.1 or rng.random() < 0.3:
            continue
        box((0.22, 0.14, 0.1), (u, -f + 0.07, 0.25), m["stone"], rot=(0, 0, rng.uniform(-0.03, 0.03)))
        box((0.14, 0.22, 0.1), (-f + 0.07, u, 0.25), m["stone"], rot=(0, 0, rng.uniform(-0.03, 0.03)))
    # Poles, ledgers, braces and plank decks on two levels.
    posts = [(x, y) for x in (-h, 0, h) for y in (-h, 0, h) if (x, y) != (0, 0)]
    for x, y in posts:
        cylinder(0.035, height, (x, y, height / 2), m["wood"], verts=6)
        cylinder(0.042, 0.05, (x, y, height * 0.45 + 0.04), m["rope"], verts=8)
    planks = variants(m["wood"], 0.12)
    for level in (0.45, 0.9):
        z = height * level
        for y in (-h, h):
            box((2 * h + 0.1, 0.05, 0.05), (0, y, z), m["timber"])
        for x in (-h, h):
            box((0.05, 2 * h + 0.1, 0.05), (x, 0, z), m["timber"])
        # Decks on the two sides the camera sees, plank by plank.
        for k in range(3):
            box((2 * h + 0.16 + rng.uniform(-0.05, 0.05), 0.065, 0.025), (rng.uniform(-0.03, 0.03), -h - 0.02 - k * 0.07, z + 0.035), rng.choice(planks))
            box((0.065, 2 * h + 0.16 + rng.uniform(-0.05, 0.05), 0.025), (-h - 0.02 - k * 0.07, rng.uniform(-0.03, 0.03), z + 0.035), rng.choice(planks))
        box((2 * h + 0.1, 0.03, 0.03), (0, -h - 0.17, z + 0.22), m["wood"])  # guard rail
        box((0.03, 2 * h + 0.1, 0.03), (-h - 0.17, 0, z + 0.22), m["wood"])
    for side in ("-x", "-y"):  # cross braces in the lower bays
        wall = Wall(side, -h + 0.03)
        for k, u0 in enumerate((-h, 0.0)):
            ang = math.atan2(height * 0.45, h) * (1 if k == 0 else -1)
            wall.box(u0 + h / 2, height * 0.225, math.hypot(h, height * 0.45), 0.035, 0.03, m["timber"], tilt=ang)
    # Ladder up to the first deck.
    lad = _root(-h - 0.2, -0.35, 0.0, 0.0)
    lad.rotation_euler = (0, math.radians(12), 0)
    ln = height * 0.55
    for dy in (-0.09, 0.09):
        box((0.03, 0.03, ln), (0, dy, ln / 2), m["wood"], parent=lad)
    for k in range(int(ln / 0.12)):
        box((0.025, 0.2, 0.02), (0, 0, 0.1 + k * 0.12), m["wood"], parent=lad)
    # A hoist at the back corner, lifting a block.
    cylinder(0.035, height + 0.08, (h, h, (height + 0.08) / 2), m["timber"], verts=8)
    box((0.04, 0.5, 0.04), (h, h - 0.2, height + 0.02), m["timber"], rot=(math.radians(8), 0, 0))
    cylinder(0.005, height * 0.4, (h, h - 0.42, height * 0.78), m["rope"], verts=4)
    box((0.14, 0.12, 0.1), (h, h - 0.42, height * 0.56), m["cut_stone"])
    # Materials out front: planks, dressed stone, a mortar tub and tools.
    _planks(m, h - 0.32, -h - 0.28, levels=3, length=0.6)
    for (dx, dy) in ((0.0, 0.0), (0.16, 0.05), (0.07, -0.13)):
        box((0.14, 0.12, 0.11), (-h + 0.25 + dx, -h - 0.25 + dy, 0.06), m["cut_stone"], rot=(0, 0, dx * 2))
    box((0.13, 0.12, 0.1), (-h + 0.31, -h - 0.22, 0.165), m["cut_stone"], rot=(0, 0, 0.3))
    tub = (-h - 0.22, h - 0.3)
    cylinder(0.12, 0.1, (tub[0], tub[1], 0.05), m["wood"], verts=12, radius_top=0.13)
    cylinder(0.115, 0.01, (tub[0], tub[1], 0.095), m["plaster"], verts=12)
    _lean_tool(m, Wall("-x", -h - 0.04), h - 0.55, "shovel", h=0.45)


# Cultures --------------------------------------------------------------------
#
# Each building comes in three looks. The functions above are European
# (timber framing, tiled roofs). Mediterranean is pale stone, columns and low
# terracotta roofs; Asian is lacquered timber on stone platforms under curved
# roofs with upturned eaves.


def _columns(m, xs, y, height, z0=0.2, radius=0.07, mat="marble"):
    """Columns with a square plinth, a moulded base, a tapering shaft and a
    capital under a square abacus."""
    for x in xs:
        box((radius * 2.7, radius * 2.7, 0.04), (x, y, z0 + 0.02), m["stone"])
        cylinder(radius * 1.2, 0.04, (x, y, z0 + 0.06), m[mat], verts=14, radius_top=radius)
        cylinder(radius, height - 0.14, (x, y, z0 + 0.08 + (height - 0.14) / 2), m[mat], verts=14, radius_top=radius * 0.86)
        ring(radius * 0.95, 0.016, (x, y, z0 + height - 0.07), m[mat], segments=14)
        cylinder(radius * 0.9, 0.05, (x, y, z0 + height - 0.04), m[mat], verts=14, radius_top=radius * 1.25)
        box((radius * 2.6, radius * 2.6, 0.04), (x, y, z0 + height + 0.01), m["stone"])


def _nobori(m, x, y, height=1.4):
    """A tall, narrow vertical banner on a pole, tied on with loops, with a
    pale crest near the top."""
    cylinder(0.02, height, (x, y, height / 2), m["bamboo"], verts=8)
    sphere(0.028, (x, y, height + 0.01), m["gold"], subdiv=1)
    box((0.03, 0.18, height * 0.56), (x, y + 0.1, height * 0.62), m["team"])
    box((0.02, 0.22, 0.02), (x, y + 0.1, height * 0.9 + 0.01), m["bamboo"])
    for k in range(4):
        ring(0.026, 0.006, (x, y, height * (0.38 + 0.15 * k)), m["rope"], segments=8)
    cylinder(0.045, 0.034, (x - 0.002, y + 0.1, height * 0.78), m["canvas"], verts=12, rot=(0, math.radians(90), 0))


# Mediterranean details.


def _med_walls(m, x, y, w, d, z0, z1, mat="marble", seed=0, holes_front=(), holes_left=(), courses=True):
    """A rendered block with a stone plinth, faint ashlar courses and a
    moulded cornice on the two faces the camera sees."""
    box((w, d, z1 - z0), (x, y, (z0 + z1) / 2), tint(m[mat], 0.9))
    front, left = Wall("-y", y - d / 2), Wall("-x", x - w / 2)
    for wall, a, b, holes in ((front, x - w / 2, x + w / 2, holes_front), (left, y - d / 2, y + d / 2, holes_left)):
        if courses:
            masonry(wall, a, b, z0 + 0.12, z1 - 0.06, m[mat], block=(0.34, 0.12), proud=0.008, gap=0.01, holes=holes, seed=seed, shade=0.04)
        wall.box((a + b) / 2, z0 + 0.06, b - a + 0.04, 0.12, 0.04, m["stone"])
        wall.box((a + b) / 2, z1 - 0.03, b - a + 0.06, 0.06, 0.05, m["stone"])
        wall.box((a + b) / 2, z1 + 0.01, b - a + 0.1, 0.03, 0.08, m[mat])
    return front, left


def _olive_tree(m, x, y, s=1.0, seed=0):
    """A gnarled olive: a leaning, twisting trunk and clumps of grey-green leaves."""
    cylinder(0.06 * s, 0.3 * s, (x, y, 0.15 * s), m["bark"], verts=8, radius_top=0.045 * s, rot=(0.15, -0.1, 0))
    cylinder(0.04 * s, 0.3 * s, (x + 0.03 * s, y - 0.02 * s, 0.38 * s), m["bark"], verts=8, radius_top=0.03 * s, rot=(-0.2, 0.25, 0))
    for k, (dx, dy, dz, r) in enumerate(((0, 0, 0.6, 0.25), (0.15, 0.05, 0.52, 0.17), (-0.13, -0.06, 0.55, 0.17), (0.02, 0.12, 0.66, 0.15))):
        c = sphere(r * s, (x + dx * s, y + dy * s, dz * s), m["olive"], scale=(1.1, 1.1, 0.72), subdiv=3)
        lumpy(c, strength=0.06 * s, size=0.1 * s, seed=seed + k)


def _cypress(m, x, y, h=0.9, seed=0):
    cylinder(0.025, 0.12, (x, y, 0.06), m["bark"], verts=6)
    c = sphere(0.5, (x, y, 0.08 + h / 2), m["pine"], scale=(0.26, 0.26, h), subdiv=3)
    lumpy(c, strength=0.025, size=0.05, seed=seed)


def _fountain(m, x, y, r=0.3):
    """A round basin of water with a fluted bowl on a pillar in the middle."""
    cylinder(r, 0.16, (x, y, 0.08), m["marble"], verts=20)
    ring(r, 0.03, (x, y, 0.16), m["marble"], segments=24)
    cylinder(r * 0.88, 0.01, (x, y, 0.145), m["water"], verts=20)
    cylinder(0.04, 0.3, (x, y, 0.3), m["marble"], verts=10)
    cylinder(r * 0.35, 0.06, (x, y, 0.44), m["marble"], verts=14, radius_top=r * 0.45)
    cylinder(r * 0.38, 0.01, (x, y, 0.47), m["water"], verts=14)
    sphere(0.04, (x, y, 0.51), m["marble"], subdiv=1)


def _stall(m, x, y, rot=0.0, goods="amphorae"):
    """A market stall: a counter under a striped team-coloured awning."""
    root = _root(x, y, 0.0, rot)
    box((0.5, 0.24, 0.2), (0, 0, 0.1), m["wood"], parent=root)
    for dx in (-0.24, 0.24):
        for dy in (-0.1, 0.12):
            box((0.03, 0.03, 0.46 + (0.06 if dy > 0 else 0)), (dx, dy, 0.23 + (0.03 if dy > 0 else 0)), m["timber"], parent=root)
    for k in range(4):
        mat = m["team"] if k % 2 == 0 else m["canvas"]
        box((0.14, 0.34, 0.015), (-0.21 + k * 0.14, 0.0, 0.5), mat, rot=(math.radians(-12), 0, 0), parent=root)
    if goods == "amphorae":
        for k in range(3):
            cylinder(0.04, 0.12, (-0.14 + k * 0.14, 0.0, 0.26), m["roof_tile"], verts=10, radius_top=0.02, parent=root)
    else:
        for k in range(4):
            sphere(0.04, (-0.16 + k * 0.1, 0.0, 0.24), m["pumpkin"] if k % 2 else m["cabbage"], subdiv=1, parent=root)
    return root


def _brazier(m, x, y, h=0.4):
    """A bronze tripod brazier with glowing coals."""
    bronze = tint(m["gold"], 0.6, warm=0.1)
    for a in (0, 2.1, 4.2):
        box((0.02, 0.02, h), (x + 0.05 * math.cos(a), y + 0.05 * math.sin(a), h / 2), bronze, rot=(0.15 * math.sin(a), -0.15 * math.cos(a), 0))
    cylinder(0.06, 0.07, (x, y, h), bronze, verts=12, radius_top=0.1)
    sphere(0.07, (x, y, h + 0.03), _glow()[0], scale=(1, 1, 0.4), subdiv=1)


def _dry_stone_wall(m, a, b, h=0.22, seed=0):
    """A wall of rough stones laid in two courses with a cap."""
    rng = random.Random(seed)
    ax, ay = a
    bx, by = b
    ln = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    shades = variants(m["rock"], 0.12)
    for row in range(2):
        t = 0.0 if row == 0 else -0.06
        while t < ln:
            s = rng.uniform(0.1, 0.16)
            c = min(t + s / 2, ln - 0.04)
            px, py = ax + (bx - ax) * c / ln, ay + (by - ay) * c / ln
            box((s, 0.12, h / 2), (px, py, h / 4 + row * h / 2), rng.choice(shades), rot=(rng.uniform(-0.05, 0.05), 0, ang + rng.uniform(-0.1, 0.1)))
            t += s


# East Asian details.


def _platform(m, x, y, w, d, h, mat="stone", seed=0):
    """A raised stone platform with coursed sides."""
    box((w, d, h), (x, y, h / 2), tint(m[mat], 0.7))
    for wall, a, b in ((Wall("-y", y - d / 2), x - w / 2, x + w / 2), (Wall("-x", x - w / 2), y - d / 2, y + d / 2)):
        masonry(wall, a, b, 0.0, h, m[mat], block=(0.3, max(0.08, h / 2)), seed=seed)
    box((w + 0.04, d + 0.04, 0.03), (x, y, h - 0.015), m["cut_stone"])


def _asian_walls(m, x, y, w, d, z0, z1, bays_front=3, bays_left=3, door_bay=None, lit=(), post="lacquer"):
    """A timber hall: lacquered posts with bracket blocks at the top, a tie
    beam and a sill, and paper lattice screens between them on the faces the
    camera sees. `door_bay` on the front gets panelled doors with gilt studs."""
    box((w, d, z1 - z0), (x, y, (z0 + z1) / 2), m["paper"])
    front, left = Wall("-y", y - d / 2), Wall("-x", x - w / 2)
    for wall, a, b, bays, is_front in ((front, x - w / 2, x + w / 2, bays_front, True), (left, y - d / 2, y + d / 2, bays_left, False)):
        bw = (b - a) / bays
        for k in range(bays):
            ua, ub = a + bw * k + 0.04, a + bw * (k + 1) - 0.04
            if is_front and k == door_bay:
                for s in (-1, 1):
                    u = (ua + ub) / 2 + s * (ub - ua) / 4
                    zt = z0 + (z1 - z0) * 0.85
                    wall.box(u, (z0 + zt) / 2 + 0.02, (ub - ua) / 2 - 0.01, zt - z0 - 0.06, 0.025, m["lacquer"], out=-0.005)
                    for zz in (0.3, 0.6):
                        for du in (-0.04, 0.04):
                            sphere(0.012, wall.pt(u + du, z0 + (z1 - z0) * zz, 0.025), m["gold"], subdiv=1)
            else:
                key = (is_front, k)
                _shoji(m, wall, ua, ub, z0 + 0.12, z0 + (z1 - z0) * 0.86, cols=3, rows=4, lit=key in lit)
                wall.box((ua + ub) / 2, z0 + 0.07, ub - ua, 0.1, 0.02, m["wood"], bevel=False)
        for k in range(bays + 1):
            u = a + bw * k
            p = wall.pt(u, 0.0, 0.03)
            cylinder(0.05, z1 - z0, (p[0], p[1], (z0 + z1) / 2), m[post], verts=10)
            box((0.1, 0.1, 0.05), (p[0], p[1], z1 - 0.025), m["wood"])
            box((0.16, 0.06, 0.035) if wall.axis == "y" else (0.06, 0.16, 0.035), (p[0], p[1], z1 + 0.01), m["wood"])
        wall.box((a + b) / 2, z0 + (z1 - z0) * 0.9, b - a + 0.1, 0.06, 0.05, m[post], out=0.01)
        wall.box((a + b) / 2, z0 + 0.03, b - a + 0.06, 0.06, 0.06, m["wood"], out=0.0)
    return front, left


def _railing(m, a, b, z=0.0, h=0.18, mat="lacquer", posts=None):
    ax, ay = a
    bx, by = b
    ln = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    n = posts or max(2, int(ln / 0.25) + 1)
    for k in range(n):
        t = k / (n - 1)
        box((0.035, 0.035, h), (ax + (bx - ax) * t, ay + (by - ay) * t, z + h / 2), m[mat])
    box((ln, 0.03, 0.025), ((ax + bx) / 2, (ay + by) / 2, z + h), m[mat], rot=(0, 0, ang))
    box((ln, 0.015, 0.015), ((ax + bx) / 2, (ay + by) / 2, z + h * 0.45), m[mat], rot=(0, 0, ang))


def _torii(m, x, y, w=0.7, h=0.8, mat="lacquer"):
    """A gate of two posts, a tie beam and a top beam with upswept ends."""
    for s in (-1, 1):
        cylinder(0.04, h, (x + s * w / 2, y, h / 2), m[mat], verts=10, radius_top=0.035)
        cylinder(0.05, 0.06, (x + s * w / 2, y, 0.03), m["timber"], verts=10)
    box((w + 0.16, 0.06, 0.06), (x, y, h * 0.8), m[mat])
    mb = MeshBuilder("kasagi")
    half = w / 2 + 0.2
    pts = [(x + half * t / 4.0, y, h + 0.02 + 0.06 * (t / 4.0) ** 2) for t in range(-4, 5)]
    mb.tube(pts, 0.035, m["timber"], sides=6)
    mb.finish()
    box((w + 0.25, 0.07, 0.05), (x, y, h - 0.02), m[mat])
    box((0.05, 0.04, h * 0.2), (x, y - 0.005, h * 0.9), m[mat])


def _shimenawa(m, x0, x1, y, z):
    """A twisted straw rope with paper streamers hanging from it."""
    mb = MeshBuilder("rope")
    n = 8
    pts = [(x0 + (x1 - x0) * k / n, y, z - 0.06 * (1 - (2 * k / n - 1) ** 2)) for k in range(n + 1)]
    mb.tube(pts, 0.028, m["straw"], sides=6)
    mb.finish()
    for k in (2, 4, 6):
        p = pts[k]
        box((0.04, 0.01, 0.1), (p[0], p[1] - 0.03, p[2] - 0.08), m["paper"], bevel=False)


def _taiko(m, x, y, rot=0.0):
    """A big barrel drum on a lacquered stand."""
    root = _root(x, y, 0.0, rot)
    for dx in (-0.14, 0.14):
        box((0.04, 0.24, 0.04), (dx, 0, 0.02), m["lacquer"], parent=root)
        box((0.035, 0.035, 0.36), (dx, 0, 0.18), m["lacquer"], parent=root)
    cylinder(0.15, 0.2, (0, 0, 0.36), m["lacquer"], verts=16, rot=(0, math.radians(90), 0), parent=root)
    for s in (-1, 1):
        cylinder(0.14, 0.01, (s * 0.1, 0, 0.36), m["canvas"], verts=16, rot=(0, math.radians(90), 0), parent=root)
        ring(0.145, 0.01, (s * 0.1, 0, 0.36), m["gold"], rot=(0, math.radians(90), 0), parent=root, segments=16)
    return root


def _baskets(m, x, y, fill="ore", n=2):
    for k in range(n):
        bx, by = x + k * 0.22, y + (k % 2) * 0.06
        cylinder(0.1, 0.14, (bx, by, 0.07), m["bamboo"], verts=12, radius_top=0.12)
        ring(0.12, 0.012, (bx, by, 0.14), m["bamboo"], segments=14)
        heap = sphere(0.1, (bx, by, 0.14), m[fill], scale=(1, 1, 0.5), subdiv=2)
        lumpy(heap, strength=0.025, size=0.05, seed=k + n)


def town_center_mediterranean():
    """A marble hall behind a colonnade, with an upper storey, barrel-tiled
    roofs, a fountain, a market stall, amphorae and cypresses."""
    m = BM()
    dirt_patch(2.0, 2.0, seed=31)
    box((3.0, 3.0, 0.24), (0, 0, 0.12), tint(m["stone"], 0.72))
    for side in ("-x", "-y"):
        masonry(Wall(side, -1.5), -1.5, 1.5, 0.0, 0.24, m["stone"], block=(0.32, 0.12), seed=31)
    box((1.3, 0.3, 0.12), (0, -1.62, 0.06), m["cut_stone"])
    box((1.1, 0.2, 0.2), (0, -1.55, 0.1), m["cut_stone"])
    _path(m, [(0.0, -1.78), (-0.1, -1.98)], seed=31, r=0.1)

    # Main hall.
    door = (-0.3, 0.3, 0.2, 1.1)
    wins_left = [(y - 0.14, y + 0.14, 0.6, 1.15) for y in (-0.2, 0.6)]
    front, left = _med_walls(m, 0, 0.25, 2.5, 2.0, 0.24, 1.34, seed=31, holes_front=(door,), holes_left=wins_left)
    _door(m, front, 0.0, w=0.44, h=0.76, z0=0.24, frame="stone", planks=4, arch=True, step=None)
    for y in (-0.2, 0.6):
        _window(m, left, y, 0.85, w=0.2, h=0.34, frame="stone", lit=y > 0, arch=True, box_flowers=y < 0)
    for x in (-0.6, 0.6):
        _wall_banner(m, front, x, 1.15, w=0.22, h=0.62)
    tiled_hip(2.5, 2.0, 0.38, (0, 0.25, 1.36), m["roof_tile"], style="barrel", overhang=0.16, ridge=0.6, seed=31)

    # Upper storey with a loggia of small arches.
    front2, left2 = _med_walls(m, 0.1, 0.4, 1.5, 1.2, 1.4, 1.98, seed=32, courses=False)
    for x in (-0.35, 0.1, 0.55):
        _window(m, front2, x, 1.68, w=0.16, h=0.26, frame="stone", lit=x == 0.1, arch=True)
    for y in (0.2, 0.6):
        _window(m, left2, y, 1.68, w=0.16, h=0.26, frame="stone", arch=True)
    tiled_hip(1.5, 1.2, 0.3, (0.1, 0.4, 2.0), m["roof_tile"], style="barrel", overhang=0.12, ridge=0.4, trim=m["team"], seed=32)

    # Colonnade along the front under a lean-to of barrel tiles.
    _columns(m, [-1.05, -0.63, -0.21, 0.21, 0.63, 1.05], -1.0, 1.0, z0=0.24)
    box((2.5, 0.34, 0.12), (0, -0.95, 1.31), m["marble"])
    Wall("-y", -1.12).box(0.0, 1.31, 2.5, 0.04, 0.02, m["team"], bevel=False)  # frieze band
    tiled_lean_to(2.5, 0.36, 0.07, (0, -0.82, 1.44), m["roof_tile"], style="barrel", trim=m["marble"], seed=33)

    _flag(m, 0.1, 0.4, 2.3, pole=0.68)

    # The square: a fountain, a market stall, amphorae, cypresses, a bench.
    _fountain(m, 1.45, -1.45)
    _stall(m, -1.55, -0.85, rot=math.radians(-90))
    for k, (x, y) in enumerate(((-1.6, 0.25), (-1.45, 0.35), (-1.62, 0.45), (-1.48, 0.15))):
        _amphora(m, x, y, h=0.28 - 0.03 * (k % 2))
    _cypress(m, -1.7, 1.55, h=1.0, seed=1)
    _cypress(m, 1.7, -0.3, h=0.9, seed=2)
    _potted_shrub(m, -0.75, -1.6, seed=3)
    _potted_shrub(m, 0.75, -1.6, seed=4)
    box((0.14, 0.5, 0.05), (-1.6, 1.0, 0.17), m["marble"])  # stone bench
    for dy in (-0.18, 0.18):
        box((0.1, 0.12, 0.15), (-1.6, 1.0 + dy, 0.075), m["marble"])
    _cart(m, 1.6, -0.95, rot=math.radians(200), load="sacks", seed=31)


def town_center_asian():
    """A two-storey lacquered hall on a railed stone platform under curved
    tile roofs, with lanterns, a drum, banners and a pine."""
    m = BM()
    dirt_patch(2.0, 2.0, seed=32)
    _platform(m, 0, 0, 3.1, 3.1, 0.3, seed=32)
    for k in range(3):
        box((1.1 - k * 0.1, 0.36 - k * 0.12, 0.1), (0, -1.68 + k * 0.06, 0.05 + k * 0.1), m["cut_stone"])
    _path(m, [(0.0, -1.85), (0.0, -1.98)], seed=32, r=0.1)
    _railing(m, (-1.5, -1.5), (-0.6, -1.5), z=0.3)
    _railing(m, (0.6, -1.5), (1.5, -1.5), z=0.3)
    _railing(m, (-1.5, -1.5), (-1.5, 1.5), z=0.3)

    _asian_walls(m, 0, 0.1, 2.2, 1.8, 0.3, 1.2, bays_front=3, bays_left=3, door_bay=1, lit=((True, 0), (False, 1)))
    tiled_pagoda(2.4, 2.0, 0.55, (0, 0.1, 1.2), m["tile_dark"], overhang=0.35, flare=0.24, ridge=0.5, trim=m["team"], seed=32)
    _asian_walls(m, 0, 0.1, 1.4, 1.1, 1.45, 2.02, bays_front=3, bays_left=2, lit=((True, 1),))
    tiled_pagoda(1.5, 1.2, 0.5, (0, 0.1, 2.02), m["tile_dark"], overhang=0.3, flare=0.2, ridge=0.35, trim=m["lacquer"], seed=33)
    for x in (-0.37, 0.37):
        sphere(0.05, (x, 0.1, 2.62), m["gold"], subdiv=2)
    for (x, y) in ((-1.2, -0.95), (1.2, -0.95), (-1.35, 0.6)):
        cylinder(0.004, 0.14, (x, y, 1.12), m["iron"], verts=4)
        _paper_lantern(m, x, y, 0.98)

    # The forecourt.
    _stone_lantern(m, -0.75, -1.78)
    _stone_lantern(m, 0.75, -1.78)
    _taiko(m, 1.75, -0.6, rot=math.radians(90))
    _pine(m, -1.72, -1.05, seed=32)
    _rice_bales(m, -1.75, 0.5, rot=math.radians(90))
    _bamboo_fence(m, (1.85, -0.1), (1.85, 1.3))
    _bamboo_fence(m, (-1.85, 1.0), (-1.85, 1.85))
    _nobori(m, -1.78, -1.78, 1.7)
    _nobori(m, 1.78, -1.78, 1.7)


def _pine(m, x, y, s=1.0, seed=0):
    """A windswept pine: a leaning trunk and flat cloud-like pads."""
    cylinder(0.045 * s, 0.5 * s, (x, y, 0.24 * s), m["bark"], verts=8, radius_top=0.03 * s, rot=(0.2, 0.15, 0))
    for k, (dx, dy, dz, r) in enumerate(((0.06, -0.08, 0.5, 0.2), (-0.12, 0.04, 0.36, 0.16), (0.1, 0.06, 0.66, 0.13))):
        pad = sphere(r * s, (x + dx * s, y + dy * s, dz * s), m["pine"], scale=(1.3, 1.1, 0.45), subdiv=2)
        lumpy(pad, strength=0.03 * s, size=0.06 * s, seed=seed + k)


def barracks_mediterranean():
    """A stone barracks under barrel tiles: shields on the wall, an arched
    gate, a sword post, a spear rack, braziers and the standard."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=33)
    box((2.6, 1.9, 0.18), (0, 0, 0.09), tint(m["stone"], 0.72))
    for wall, a, b in ((Wall("-y", -0.95), -1.3, 1.3), (Wall("-x", -1.3), -0.95, 0.95)):
        masonry(wall, a, b, 0.0, 0.18, m["stone"], block=(0.3, 0.09), seed=33)
    box((2.3, 1.5, 0.95), (0, 0.05, 0.65), tint(m["dark_stone"], 0.7))
    front, left = Wall("-y", -0.7), Wall("-x", -1.15)
    masonry(front, -1.15, 1.15, 0.18, 1.12, m["dark_stone"], block=(0.28, 0.12), seed=34, holes=((-0.36, 0.36, 0.0, 1.2),))
    masonry(left, -0.7, 0.8, 0.18, 1.12, m["dark_stone"], block=(0.28, 0.12), seed=35)
    quoins(-1.15, -0.7, 0.18, 1.12, m["marble"], course=0.155)
    quoins(1.15, -0.7, 0.18, 1.12, m["marble"], dx=-1, course=0.155)
    for wall, a, b in ((front, -1.15, 1.15), (left, -0.7, 0.8)):
        wall.box((a + b) / 2, 1.1, b - a + 0.06, 0.06, 0.05, m["marble"])
    _door(m, front, 0.0, w=0.5, h=0.74, z0=0.18, frame="marble", planks=6, arch=True, step=None)
    for x in (-0.85, -0.55, 0.55, 0.85):  # a row of team shields
        front.box(x, 0.72, 0.2, 0.3, 0.03, m["team"], out=0.0)
        front.box(x, 0.72, 0.22, 0.32, 0.02, m["gold"], out=-0.005, bevel=False)
        sphere(0.035, front.pt(x, 0.72, 0.04), m["gold"], subdiv=1)
    for y in (-0.3, 0.4):  # slit windows
        _window(m, left, y, 0.85, w=0.08, h=0.26, frame="marble", shutters=False, mullion=False, sill="marble")
    tiled_gable(2.3, 1.5, 0.42, (0, 0.05, 1.12), m["roof_tile"], style="barrel", overhang=0.14, end_mat=m["dark_stone"], trim=m["team"], seed=33)
    _round_shield(m, Wall("-x", -1.15), 0.05, 1.25, r=0.1, boss="gold")
    # The standard: a gilt disc over a team cloth.
    cylinder(0.025, 1.6, (1.25, -1.05, 0.8), m["wood"], verts=8)
    box((0.36, 0.03, 0.03), (1.25, -1.07, 1.42), m["wood"])
    Wall("-y", -1.08).box(1.25, 1.24, 0.32, 0.34, 0.016, m["team"])
    for s in (-1, 1):
        Wall("-y", -1.08).box(1.25 + s * 0.12, 1.04, 0.06, 0.1, 0.012, m["gold"], bevel=False)
    cylinder(0.08, 0.02, (1.25, -1.05, 1.56), m["gold"], verts=16, rot=(math.radians(90), 0, 0))
    sphere(0.05, (1.25, -1.05, 1.66), m["gold"], subdiv=2)
    # The yard.
    _weapon_rack(m, -1.45, -0.1, length=0.8, rot=-math.pi / 2)
    for (x, y) in ((0.6, -1.25), (-0.55, -1.2)):  # sword posts
        cylinder(0.05, 0.6, (x, y, 0.3), m["timber"], verts=8)
        cylinder(0.055, 0.03, (x, y, 0.6), m["timber"], verts=8)
    _brazier(m, -0.38, -0.95)
    _brazier(m, 0.38, -0.95)
    _amphora(m, 1.5, -0.4)
    _amphora(m, 1.62, -0.22, h=0.24)
    _crate(m, 1.45, 0.1, rot=0.3)


def barracks_asian():
    """A timber hall on a stone base under a curved roof: a lattice front,
    a rack of spears, a straw practice post, a drum and banners."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=34)
    _platform(m, 0, 0, 2.6, 1.9, 0.24, seed=34)
    for k in range(2):
        box((0.8 - k * 0.1, 0.24 - k * 0.1, 0.12), (0, -1.05 + k * 0.05, 0.06 + k * 0.12), m["cut_stone"])
    _asian_walls(m, 0, 0.05, 2.2, 1.4, 0.24, 0.95, bays_front=3, bays_left=2, door_bay=1, lit=((True, 0),))
    tiled_pagoda(2.2, 1.4, 0.45, (0, 0.05, 0.95), m["tile_dark"], overhang=0.3, flare=0.2, ridge=0.6, trim=m["team"], seed=34)
    _paper_lantern(m, -1.2, -0.75, 0.78)
    cylinder(0.004, 0.12, (-1.2, -0.75, 0.9), m["iron"], verts=4)
    # Rack of spears and halberds on the left.
    root = _root(-1.42, -0.05, 0.0, -math.pi / 2)
    for dx in (-0.4, 0.4):
        box((0.05, 0.05, 0.6), (dx, 0, 0.3), m["lacquer"], parent=root)
    box((0.9, 0.05, 0.05), (0, 0, 0.58), m["lacquer"], parent=root)
    box((0.9, 0.06, 0.04), (0, 0.04, 0.15), m["lacquer"], parent=root)
    for k in range(6):
        dx = -0.34 + k * 0.136
        cylinder(0.012, 1.1, (dx, 0.03, 0.56), m["bamboo"], verts=6, rot=(math.radians(-6), 0, 0), parent=root)
        box((0.02, 0.03, 0.14), (dx, -0.03, 1.13), m["metal"], parent=root)
    # Straw practice post and an archery butt.
    cylinder(0.035, 0.7, (0.75, -1.15, 0.35), m["timber"], verts=8)
    straw = cylinder(0.07, 0.36, (0.75, -1.15, 0.5), m["straw"], verts=10)
    lumpy(straw, strength=0.01, size=0.03, seed=3)
    for z in (0.38, 0.62):
        ring(0.072, 0.01, (0.75, -1.15, z), m["rope"], segments=10)
    _archery_target(m, 1.5, -0.7, rot=math.radians(-55))
    _taiko(m, -0.75, -1.2, rot=0.2)
    _rice_bales(m, 1.5, 0.35, rot=math.radians(90))
    _nobori(m, 1.25, -1.05)
    _nobori(m, -1.4, 0.9)
    _stone_lantern(m, -0.4, -1.3, s=0.8)


# Stables ---------------------------------------------------------------------
#
# A long, low row of stalls along the back of the plot, facing the yard
# (-Y), with a fenced paddock in front: horses looking out over their half
# doors, one in the paddock, a water trough, hay and tack. The stalls' lower
# leaves are painted in the team colour. The horses are `army.Horse`, the
# mounted units' horse, shrunk to the buildings' scale.

STABLE_HORSE = 0.5  # a horse's size by the stable, relative to the mounted units' horse


def _stall_door(m, wall, u, w=0.34, h=0.56, z0=0.0, open_top=True, frame="timber", arch=False, leaf="team"):
    """A stall's stable door in `wall` at u: the lower leaf shut, painted
    `leaf` and braced with a timber X; the upper leaf swung open at right
    angles (dark inside, for a horse to look out) or shut."""
    lower = h * 0.56
    rect = h - (w / 2 if arch else 0.0)
    wall.box(u, z0 + rect / 2, w + 0.01, rect, 0.02, m["window"], out=-0.014, bevel=False)
    if arch:
        _arch(wall, u, z0 + rect, 0.003, w / 2 + 0.005, 0.02, m["window"], out=-0.014)
    wall.box(u, z0 + lower / 2, w - 0.01, lower, 0.03, m[leaf], out=-0.006)
    bw, bh = w - 0.07, lower - 0.08
    for s in (-1, 1):
        wall.box(u, z0 + lower / 2, math.hypot(bw, bh), 0.026, 0.012, m["timber"], out=0.022, tilt=s * math.atan2(bh, bw))
    for zz in (0.035, lower - 0.035):
        wall.box(u, z0 + zz, w - 0.02, 0.034, 0.014, m["timber"], out=0.022, bevel=False)
    top_h = rect - lower - 0.015
    if open_top:
        wall.box(u - w / 2 - 0.035, z0 + lower + top_h / 2, 0.022, top_h, w * 0.8, m["wood"], out=0.0)
    else:
        wall.box(u, z0 + lower + top_h / 2 + 0.008, w - 0.01, top_h, 0.03, m["wood"], out=-0.006)
        wall.box(u, z0 + lower + top_h / 2 + 0.008, 0.02, top_h, 0.012, m["timber"], out=0.022, bevel=False)
    fm = m[frame]
    for s in (-1, 1):
        wall.box(u + s * (w / 2 + 0.022), z0 + rect / 2, 0.045, rect, 0.05, fm)
    if arch:
        _arch(wall, u, z0 + rect, w / 2, w / 2 + 0.045, 0.05, fm)
    else:
        wall.box(u, z0 + h + 0.025, w + 0.1, 0.05, 0.055, fm)


def _horse_peek(wall, u, z, coat="bay", s=STABLE_HORSE, turn=0.0):
    """A horse looking out of a stall over its half door: its neck runs
    back into the stall, its head (poll at height z) out of the doorway."""
    import army

    k = army.kit_mats()
    hide = k[f"coat_{coat}"]
    root = empty("peek", wall.pt(u, z, 0.0))
    root.rotation_euler = (0, 0, (-math.pi / 2 if wall.axis == "y" else math.pi) + turn)
    root.scale = (s, s, s)
    army._seg((-0.5, 0, -0.42), (0.02, 0, 0.0), 0.15, 0.08, hide, parent=root, verts=14, flat=0.72)
    for j in range(5):  # mane
        box((0.08, 0.035, 0.07), (-0.36 + 0.08 * j, 0, -0.22 + 0.07 * j), k["mane"], rot=(0, -0.65, 0), parent=root)
    head = empty("head", (0.02, 0, 0.0), parent=root)
    head.rotation_euler = (0, 0.3, 0)
    army.horse_head(head, hide, k)
    return root


def _paddock_horse(x, y, rot=0.0, coat="bay", t=0.3, graze=False, s=STABLE_HORSE):
    """A horse standing loose, turned `rot`; grazing with its head down."""
    import army

    root = _root(x, y, 0.0, rot)
    root.scale = (s, s, s)
    horse = army.Horse(parent=root, coat=coat, saddle=False)
    horse.pose("idle", t)
    if graze:
        horse.neck.rotation_euler = (0, 1.25, 0)
        horse.head.rotation_euler = (0, 0.5, 0)
    return root


def _trough(m, x, y, rot=0.0, length=0.5, mat="wood"):
    """A water trough of boards (or stone) on the ground, full."""
    root = _root(x, y, 0.0, rot)
    for s in (-1, 1):
        box((length, 0.026, 0.14), (0, s * 0.072, 0.07), m[mat], parent=root)
        box((0.026, 0.17, 0.14), (s * (length / 2 - 0.013), 0, 0.07), m[mat], parent=root)
    box((length, 0.16, 0.03), (0, 0, 0.015), m[mat], parent=root)
    box((length - 0.05, 0.12, 0.01), (0, 0, 0.115), m["water"], parent=root, bevel=False)
    if mat == "wood":
        for s in (-1, 1):
            box((0.03, 0.2, 0.025), (s * (length / 2 - 0.08), 0, 0.13), m["iron"], parent=root, bevel=False)
    return root


def _hay_pile(m, x, y, r=0.18, seed=0):
    """Loose hay heaped on the ground."""
    pile = sphere(r, (x, y, r * 0.2), m["straw"], scale=(1.15, 1.0, 0.55), subdiv=3)
    lumpy(pile, strength=r * 0.25, size=r * 0.6, seed=seed)
    rng = random.Random(seed)
    for _ in range(7):
        a = rng.uniform(0, 2 * math.pi)
        d = r * rng.uniform(1.0, 1.4)
        box((0.09, 0.008, 0.006), (x + d * math.cos(a), y + d * math.sin(a), 0.01), m["straw"], rot=(0, 0, rng.uniform(0, 3)), bevel=False)


def _saddle_rack(m, x, y, rot=0.0):
    """A trestle with a saddle and its team saddle cloth over it."""
    import army

    k = army.kit_mats()
    root = _root(x, y, 0.0, rot)
    for dx in (-0.14, 0.14):
        for s in (-1, 1):
            box((0.035, 0.035, 0.36), (dx, s * 0.05, 0.17), m["timber"], rot=(s * 0.28, 0, 0), parent=root)
    box((0.38, 0.05, 0.05), (0, 0, 0.33), m["timber"], parent=root)
    for s in (-1, 1):
        box((0.3, 0.014, 0.17), (0, s * 0.07, 0.29), m["team"], rot=(s * 0.45, 0, 0), parent=root)
    sphere(0.11, (0, 0, 0.38), k["saddle"], scale=(1.3, 0.85, 0.42), parent=root)
    sphere(0.04, (0.11, 0, 0.41), k["saddle"], parent=root)
    sphere(0.05, (-0.12, 0, 0.42), k["saddle"], scale=(0.6, 1.4, 1.0), parent=root)
    for s in (-1, 1):  # stirrups
        cylinder(0.006, 0.16, (0.0, s * 0.1, 0.29), k["strap"], verts=4, parent=root)
        ring(0.025, 0.006, (0.0, s * 0.1, 0.2), m["iron"], rot=(math.pi / 2, 0, 0), parent=root, segments=10)
    return root


def _bucket(m, x, y, rot=0.0):
    cylinder(0.05, 0.1, (x, y, 0.05), m["wood"], verts=12, radius_top=0.06)
    ring(0.058, 0.006, (x, y, 0.085), m["iron"], segments=12)
    cylinder(0.05, 0.005, (x, y, 0.095), m["water"], verts=12)
    ring(0.055, 0.004, (x, y, 0.1), m["iron"], rot=(math.pi / 2, 0, rot), segments=12)


def stable():
    """A long, low timber stable under thatch: a row of stalls with half
    doors (the lower leaves in the team colour) and horses looking out, a
    hay loft in the gable, a fenced paddock with a horse and a trough, a
    hay cart, a saddle on its rack and a team flag on the ridge."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=41)
    x0, x1, y0, y1 = -1.3, 1.3, -0.05, 1.1
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    H = 0.76
    box((x1 - x0 + 0.06, y1 - y0 + 0.06, 0.14), (cx, cy, 0.07), tint(m["stone"], 0.72))
    front, left = Wall("-y", y0), Wall("-x", x0)
    for wall, a, b in ((Wall("-y", y0 - 0.03), x0 - 0.03, x1 + 0.03), (Wall("-x", x0 - 0.03), y0 - 0.03, y1 + 0.03)):
        masonry(wall, a, b, 0.0, 0.14, m["stone"], block=(0.22, 0.07), seed=41)
    box((x1 - x0, y1 - y0, H - 0.14), (cx, cy, (0.14 + H) / 2), m["wood"])
    for wall, a, b in ((front, x0, x1), (left, y0, y1)):
        n = int((b - a) / 0.09)
        for k in range(n + 1):
            wall.box(a + (b - a) * k / n, (0.14 + H) / 2, 0.02, H - 0.14, 0.01, m["timber"], bevel=False)
        wall.box((a + b) / 2, H - 0.03, b - a + 0.05, 0.06, 0.04, m["timber"])  # wall plate
        wall.box((a + b) / 2, 0.165, b - a + 0.05, 0.05, 0.04, m["timber"])  # sill
    for u in (x0, x1, -0.64, 0.0, 0.64):
        front.box(u, (0.14 + H) / 2, 0.07, H - 0.14, 0.05, m["timber"])
    for u in (y0, y1):
        left.box(u, (0.14 + H) / 2, 0.07, H - 0.14, 0.05, m["timber"])
    stalls = (-0.97, -0.32, 0.32, 0.97)
    for i, u in enumerate(stalls):
        _stall_door(m, front, u, z0=0.14, h=0.54, open_top=i != 3)
    _horse_peek(front, stalls[0], 0.58, "bay", turn=-0.25)
    _horse_peek(front, stalls[2], 0.58, "grey", turn=0.3)
    _wall_lantern(m, front, 0.0, 0.58)
    tiled_gable(x1 - x0, y1 - y0, 0.55, (cx, cy, H), m["thatch"], style="thatch", overhang=0.16, end_mat=m["wood"], trim=m["timber"], seed=41)
    # The hay loft in the gable end: an open door with hay spilling out, a
    # hoist beam above it, and the colours below.
    gable = Wall("-x", x0)
    gable.box(cy, H + 0.17, 0.26, 0.24, 0.02, m["window"], out=-0.012, bevel=False)
    for s in (-1, 1):
        gable.box(cy + s * 0.15, H + 0.17, 0.04, 0.28, 0.04, m["timber"])
    gable.box(cy, H + 0.05, 0.34, 0.04, 0.05, m["timber"])
    hay = sphere(0.12, gable.pt(cy, H + 0.1, 0.02), m["straw"], scale=(0.7, 1.2, 0.7), subdiv=3)
    lumpy(hay, strength=0.03, size=0.06, seed=41)
    gable.box(cy, H + 0.42, 0.06, 0.06, 0.32, m["timber"])  # hoist beam
    cylinder(0.006, 0.22, gable.pt(cy, H + 0.29, 0.3), m["rope"], verts=4)
    _wall_banner(m, left, 0.16, 0.66, w=0.22, h=0.42)
    _window(m, left, 0.82, 0.46, w=0.16, h=0.16, sill="timber")
    _flag(m, x0 + 0.12, cy, H + 0.5, pole=0.5)
    # The paddock: a rail fence round the front left, open toward the
    # stalls, a gate swung open on the right.
    px0, px1, py0, py1 = -1.45, 0.36, -1.45, -0.32
    _fence(m, (px0, py0), (px1, py0), posts=7)
    _fence(m, (px0, py0), (px0, py1), posts=5)
    _fence(m, (px0, py1), (-0.7, py1), posts=4)
    _fence(m, (px1, py1), (px1, -0.82), posts=3)
    gate = _root(px1, -0.84, 0.0, math.radians(-40))
    box((0.05, 0.05, 0.3), (0, 0, 0.15), m["timber"], parent=gate)
    for z in (0.12, 0.25):
        box((0.52, 0.025, 0.035), (0.27, 0, z), m["wood"], parent=gate)
    box((0.58, 0.025, 0.035), (0.27, 0, 0.185), m["wood"], rot=(0, -0.24, 0), parent=gate)
    _paddock_horse(-0.7, -0.95, math.radians(25), "bay", graze=True)
    _trough(m, -1.27, -0.68, rot=math.pi / 2)
    _hay_pile(m, 0.05, -1.18, seed=41)
    # The yard on the right: a hay cart, bales, a saddle on its rack, a
    # bucket and a pitchfork.
    _cart(m, 1.05, -1.05, rot=math.radians(205), load="hay", seed=42)
    for (x, y, z, r) in ((1.2, -0.32, 0.0, 0.2), (1.2, -0.52, 0.0, -0.1), (1.2, -0.42, 0.14, 0.05)):
        _hay_bale(m, x, y, z, rot=math.pi / 2 + r)
    _saddle_rack(m, 0.68, -0.5, rot=0.25)
    _bucket(m, -0.6, -0.22)
    _lean_tool(m, front, 0.66, "fork", out=0.02, h=0.45)
    _sack(m, 0.45, -0.25)


def stable_mediterranean():
    """A whitewashed stable under barrel tiles: arched stalls with team
    half doors, a grey looking out, a paddock walled in dry stone with a
    stone trough and a horse, an olive tree, amphorae and the standard."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=42)
    x0, x1, y0, y1 = -1.3, 1.3, -0.05, 1.1
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    H = 0.8
    stalls = (-0.97, -0.32, 0.32, 0.97)
    holes = tuple((u - 0.2, u + 0.2, 0.0, 0.66) for u in stalls)
    front, left = _med_walls(m, cx, cy, x1 - x0, y1 - y0, 0.0, H, mat="plaster", seed=42, holes_front=holes, holes_left=((0.55, 0.95, 0.3, 0.6),))
    for i, u in enumerate(stalls):
        _stall_door(m, front, u, w=0.32, h=0.6, z0=0.12, open_top=i != 1, frame="cut_stone", arch=True)
    _horse_peek(front, stalls[0], 0.55, "grey", turn=-0.2)
    _horse_peek(front, stalls[3], 0.55, "chestnut", turn=0.25)
    for u in (-0.645, 0.645):
        _wall_banner(m, front, u, 0.74, w=0.16, h=0.4)
    _window(m, left, 0.75, 0.47, w=0.08, h=0.2, frame="cut_stone", shutters=False, mullion=False, sill="cut_stone")
    _round_shield(m, left, 0.2, 0.5, r=0.1, boss="gold")
    tiled_gable(x1 - x0, y1 - y0, 0.4, (cx, cy, H + 0.03), m["roof_tile"], style="barrel", overhang=0.14, end_mat=m["plaster"], trim=m["team"], seed=42)
    # A walled paddock with a stone trough, a grey horse and a gap to the
    # stalls.
    _dry_stone_wall(m, (-1.45, -1.45), (0.36, -1.45), seed=42)
    _dry_stone_wall(m, (-1.45, -1.39), (-1.45, -0.34), seed=43)
    _dry_stone_wall(m, (0.36, -1.39), (0.36, -1.0), seed=44)
    _dry_stone_wall(m, (-1.39, -0.34), (-0.8, -0.34), seed=45)
    _paddock_horse(-0.62, -0.92, math.radians(-20), "grey", t=0.6)
    _trough(m, -1.25, -0.72, rot=math.pi / 2, mat="cut_stone", length=0.46)
    _hay_pile(m, 0.0, -1.2, r=0.15, seed=42)
    # The yard: the standard (a gilt disc over a team cloth), an olive tree,
    # amphorae, bales and a saddle.
    cylinder(0.022, 1.4, (0.62, -1.2, 0.7), m["wood"], verts=8)
    box((0.3, 0.03, 0.03), (0.62, -1.22, 1.24), m["wood"])
    Wall("-y", -1.23).box(0.62, 1.07, 0.27, 0.3, 0.016, m["team"])
    cylinder(0.07, 0.02, (0.62, -1.2, 1.36), m["gold"], verts=16, rot=(math.radians(90), 0, 0))
    sphere(0.045, (0.62, -1.2, 1.45), m["gold"], subdiv=2)
    _olive_tree(m, 1.15, -1.0, s=0.95, seed=42)
    for k, (x, y) in enumerate(((1.42, -0.3), (1.3, -0.22), (1.44, -0.14))):
        _amphora(m, x, y, h=0.26 - 0.03 * (k % 2))
    _hay_bale(m, 0.95, -0.35, rot=0.2)
    _hay_bale(m, 0.95, -0.35, z=0.14, rot=-0.1)
    _saddle_rack(m, 0.45, -0.5, rot=-0.2)
    _cypress(m, 1.45, 0.4, h=0.95, seed=42)


def stable_asian():
    """A timber stable on a stone base under a curved tile roof with team
    eaves: stalls with team half doors and a horse looking out, a paddock
    fenced in bamboo with a horse and a trough, straw bales, banners and a
    stone lantern."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=43)
    x0, x1, y0, y1 = -1.3, 1.3, -0.05, 1.1
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    z0, H = 0.16, 0.8
    _platform(m, cx, cy, x1 - x0 + 0.14, y1 - y0 + 0.14, z0, seed=43)
    box((x1 - x0, y1 - y0, H - z0), (cx, cy, (z0 + H) / 2), m["wood"])
    front, left = Wall("-y", y0), Wall("-x", x0)
    for wall, a, b in ((front, x0, x1), (left, y0, y1)):
        n = int((b - a) / 0.11)
        for k in range(n + 1):
            wall.box(a + (b - a) * k / n, (z0 + H) / 2, 0.018, H - z0, 0.01, tint(m["timber"], 1.2), bevel=False)
        wall.box((a + b) / 2, H - 0.06, b - a + 0.08, 0.06, 0.05, m["lacquer"], out=0.02)  # tie beam
        wall.box((a + b) / 2, z0 + 0.03, b - a + 0.06, 0.06, 0.05, m["wood"])
    for wall, us in ((front, (x0, -0.645, 0.0, 0.645, x1)), (left, (y0, cy, y1))):
        for u in us:
            p = wall.pt(u, 0.0, 0.035)
            cylinder(0.045, H - z0, (p[0], p[1], (z0 + H) / 2), m["lacquer"], verts=10)
            box((0.09, 0.09, 0.04), (p[0], p[1], H - 0.02), m["wood"])
    stalls = (-0.97, -0.32, 0.32, 0.97)
    for i, u in enumerate(stalls):
        _stall_door(m, front, u, w=0.32, h=0.52, z0=z0, open_top=i != 2, frame="lacquer")
    _horse_peek(front, stalls[1], z0 + 0.44, "chestnut", turn=-0.2)
    _shoji(m, left, 0.35, 0.8, z0 + 0.2, H - 0.12, cols=3, rows=3)
    tiled_pagoda(x1 - x0, y1 - y0, 0.3, (cx, cy, H), m["tile_dark"], overhang=0.2, flare=0.12, ridge=1.6, trim=m["team"], seed=43)
    for x in (-1.0, 0.0, 1.0):
        cylinder(0.004, 0.1, (x, y0 - 0.22, H - 0.06), m["iron"], verts=4)
        _paper_lantern(m, x, y0 - 0.22, H - 0.16, r=0.05)
    # A paddock fenced in bamboo, a horse and a trough.
    _bamboo_fence(m, (-1.45, -1.45), (0.36, -1.45))
    _bamboo_fence(m, (-1.45, -1.45), (-1.45, -0.32))
    _bamboo_fence(m, (0.36, -1.45), (0.36, -0.95))
    _bamboo_fence(m, (-1.45, -0.32), (-0.8, -0.32))
    _paddock_horse(-0.65, -0.9, math.radians(35), "bay", t=0.1, graze=True)
    _trough(m, -1.27, -0.7, rot=math.pi / 2, length=0.44)
    _bucket(m, -1.2, -1.2)
    # The yard: straw bales, a saddle, banners and a stone lantern.
    _rice_bales(m, 1.15, -0.45, rot=math.pi / 2)
    _hay_pile(m, 0.05, -1.15, r=0.15, seed=43)
    _saddle_rack(m, 0.7, -0.55, rot=0.15)
    _nobori(m, 0.62, -1.3, 1.5)
    _nobori(m, -1.42, 0.95, 1.5)
    _stone_lantern(m, 1.2, -1.15, s=0.85)
    _pine(m, 1.45, 0.5, seed=43)


def _siege_engine(kind, x, y, rot, s=0.85, built=True):
    """A siege engine standing in a yard, wound back and loaded; or, not
    `built`, only its frame and wheels, on the stocks."""
    import siege

    rig = {"catapult": siege.Catapult, "trebuchet": siege.Trebuchet}[kind]()
    rig.root.location = (x, y, 0.0)
    rig.root.rotation_euler = (0, 0, rot)
    rig.root.scale = (s, s, s)
    rig.pose("idle", 0.0)
    if not built:
        for part in (rig.arm, rig.stone, rig.rope, rig.pennant):
            for o in (part, *part.children_recursive):
                o.hide_render = True
        if kind == "trebuchet":
            for part in (rig.sling, rig.pouch):
                for o in (part, *part.children_recursive):
                    o.hide_render = True
    return rig


def _stone_pile(m, x, y, n=10, r=0.07, seed=0):
    """Round stones for the engines, heaped in a low pyramid."""
    rng = random.Random(seed)
    k = 0
    for level, (count, spread) in enumerate(((5, 0.16), (3, 0.09), (1, 0.0))):
        for i in range(count):
            if k >= n:
                return
            a = 2 * math.pi * i / max(count, 1) + rng.uniform(-0.3, 0.3)
            rr = r * rng.uniform(0.85, 1.1)
            sphere(rr, (x + spread * math.cos(a), y + spread * math.sin(a), rr * 0.85 + level * r * 1.35), m["rock"], subdiv=2)
            k += 1


def _crane(m, x, y, h=1.7, reach=0.6, rot=0.0, load="beam"):
    """A timber crane: a braced mast, a jib leaning out, and a rope with a
    beam (or a stone) hanging from it."""
    root = _root(x, y, 0.0, rot)
    box((0.09, 0.09, h), (0, 0, h / 2), m["timber"], parent=root)
    for a in (0.0, 2.1, 4.2):
        stretch(rod(0.025, m["timber"], parent=root), (0.32 * math.cos(a), 0.32 * math.sin(a), 0.0), (0, 0, h * 0.45))
    tip = (reach, 0.0, h + 0.12)
    stretch(rod(0.035, m["wood"], parent=root), (0, 0, h * 0.62), tip)
    stretch(rod(0.012, m["rope"], parent=root), (0, 0, h), tip)
    cylinder(0.05, 0.08, (0, 0, h * 0.62), m["wood"], verts=10, rot=(math.pi / 2, 0, 0), parent=root)  # the windlass
    hang = h * 0.45
    stretch(rod(0.008, m["rope"], parent=root), tip, (reach, 0, hang + 0.05))
    if load == "beam":
        box((0.62, 0.09, 0.09), (reach, 0, hang), m["timber"], rot=(0, 0, 0.5), parent=root)
    else:
        sphere(0.09, (reach, 0, hang - 0.05), m["rock"], subdiv=2, parent=root)
    return root


def siege_factory():
    """A siege workshop: a long timber shed open along its front under a
    tiled roof, a catapult on the stocks inside; in the yard a finished
    catapult, a heap of stones for it, logs and sawn planks, a sawhorse,
    a crane swinging a beam, and the colours."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=51)
    x0, x1, y0, y1 = -1.35, 0.7, 0.3, 1.32
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    H = 0.92
    box((x1 - x0 + 0.06, y1 - y0 + 0.06, 0.08), (cx, cy, 0.04), tint(m["stone"], 0.72))
    # Planked back and end walls; the front open between its posts.
    box((x1 - x0, 0.06, H - 0.08), (cx, y1 - 0.03, (0.08 + H) / 2), m["wood"])
    box((0.06, y1 - y0, H - 0.08), (x1 - 0.03, cy, (0.08 + H) / 2), m["wood"])
    left = Wall("-x", x0)
    box((0.06, y1 - y0, H - 0.08), (x0 + 0.03, cy, (0.08 + H) / 2), m["wood"])
    n = int((y1 - y0) / 0.09)
    for k in range(n + 1):
        left.box(y0 + (y1 - y0) * k / n, (0.08 + H) / 2, 0.02, H - 0.08, 0.01, m["timber"], bevel=False)
    front = Wall("-y", y0)
    for u in (x0 + 0.04, -0.68, 0.0, x1 - 0.04):
        front.box(u, (0.08 + H) / 2, 0.08, H - 0.08, 0.08, m["timber"])
    front.box(cx, H - 0.05, x1 - x0, 0.1, 0.08, m["timber"])  # the beam over the opening
    for u in (-0.68, 0.0):
        for s in (-1, 1):
            front.box(u + s * 0.12, H - 0.16, 0.05, 0.24, 0.05, m["timber"], tilt=s * 0.7)  # knee braces
    tiled_gable(x1 - x0, y1 - y0, 0.5, (cx, cy, H), m["roof_tile"], overhang=0.16, end_mat=m["wood"], trim=m["timber"], seed=51)
    _wall_banner(m, left, cy, 0.84, w=0.24, h=0.46)
    _flag(m, x0 + 0.15, cy, H + 0.42, pole=0.5)
    # On the stocks under the roof: a catapult's frame and wheels.
    _siege_engine("catapult", -0.45, 0.82, math.radians(180), s=0.8, built=False)
    for x in (-0.95, 0.15):
        _sawhorse(m, x, 0.62, log=False)
    # The yard: a finished catapult, its stones, timber, and the crane.
    _siege_engine("catapult", 0.3, -0.72, math.radians(215))
    _stone_pile(m, -0.95, -0.95, seed=51)
    _stone_pile(m, -0.62, -1.2, n=4, seed=52)
    _log_stack(m, 1.18, -0.3, rows=(3, 2, 1), length=0.66, rot=math.pi / 2)
    _planks(m, -1.05, -0.35, levels=3, length=0.62)
    _sawhorse(m, -0.25, -1.2, log=True)
    _crane(m, 1.12, 0.78, h=1.6, reach=0.55, rot=math.radians(200))
    _barrel(m, 1.32, -1.22)
    _crate(m, 1.05, -1.25, s=0.16, rot=0.3)


def siege_factory_mediterranean():
    """A whitewashed workshop under barrel tiles with a wide doorway, a
    catapult on the stocks before it; in the yard a finished catapult,
    heaps of stones, timber, a crane, amphorae and a cypress."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=52)
    x0, x1, y0, y1 = -1.35, 0.7, 0.3, 1.32
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    H = 0.95
    opening = ((-1.1, 0.45, 0.0, 0.78),)
    front, left = _med_walls(m, cx, cy, x1 - x0, y1 - y0, 0.0, H, mat="plaster", seed=52, holes_front=opening)
    # The opening: dark within, an arch of cut stone over it.
    front.box(-0.325, 0.4, 1.5, 0.78, 0.02, tint(m["timber"], 0.3), out=-0.01, bevel=False)
    for u in (-1.1, 0.45):
        front.box(u, 0.4, 0.09, 0.8, 0.05, m["cut_stone"])
    front.box(-0.325, 0.82, 1.66, 0.09, 0.05, m["cut_stone"])
    for u in (-1.23, 0.58):
        _wall_banner(m, front, u, 0.9, w=0.13, h=0.42)
    _window(m, left, 0.8, 0.5, w=0.1, h=0.22, frame="cut_stone", shutters=False, mullion=False, sill="cut_stone")
    _round_shield(m, left, 0.45, 0.55, r=0.1, boss="gold")
    tiled_gable(x1 - x0, y1 - y0, 0.42, (cx, cy, H + 0.03), m["roof_tile"], style="barrel", overhang=0.14, end_mat=m["plaster"], trim=m["team"], seed=52)
    # The yard: a catapult's frame on the stocks before the doorway, a
    # finished one, stones, timber, the crane, amphorae and a cypress.
    _siege_engine("catapult", -0.55, -0.12, math.radians(180), s=0.75, built=False)
    _siege_engine("catapult", 0.45, -0.78, math.radians(215))
    _stone_pile(m, -0.95, -0.98, seed=53)
    _stone_pile(m, -0.6, -1.25, n=4, seed=54)
    _log_stack(m, 1.2, -0.2, rows=(2, 1), length=0.6, rot=math.pi / 2)
    _crane(m, 1.12, 0.78, h=1.5, reach=0.5, rot=math.radians(200), load="stone")
    for k, (x, y) in enumerate(((1.4, -1.05), (1.28, -1.17), (1.42, -1.3))):
        _amphora(m, x, y, h=0.26 - 0.03 * (k % 2))
    _cypress(m, -1.4, -0.5, h=0.95, seed=52)


def siege_factory_asian():
    """A timber hall on a stone platform under a curved tile roof with team
    eaves, open along its front with an engine's frame inside; in the yard
    a finished trebuchet, stones, bamboo and timber, banners and a stone
    lantern."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=53)
    x0, x1, y0, y1 = -1.35, 0.7, 0.3, 1.32
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    z0, H = 0.14, 0.88
    _platform(m, cx, cy, x1 - x0 + 0.14, y1 - y0 + 0.14, z0, seed=53)
    box((x1 - x0, 0.06, H - z0), (cx, y1 - 0.03, (z0 + H) / 2), m["wood"])
    box((0.06, y1 - y0, H - z0), (x0 + 0.03, cy, (z0 + H) / 2), m["wood"])
    box((0.06, y1 - y0, H - z0), (x1 - 0.03, cy, (z0 + H) / 2), m["wood"])
    left = Wall("-x", x0)
    _shoji(m, left, y0 + 0.15, y1 - 0.15, z0 + 0.12, H - 0.12, cols=3, rows=3)
    front = Wall("-y", y0)
    for u in (x0 + 0.05, -0.68, 0.0, x1 - 0.05):
        p = front.pt(u, 0.0, 0.035)
        cylinder(0.045, H - z0, (p[0], p[1], (z0 + H) / 2), m["lacquer"], verts=10)
    front.box(cx, H - 0.06, x1 - x0 + 0.08, 0.06, 0.05, m["lacquer"], out=0.02)
    tiled_pagoda(x1 - x0, y1 - y0, 0.3, (cx, cy, H), m["tile_dark"], overhang=0.2, flare=0.12, ridge=1.6, trim=m["team"], seed=53)
    for x in (-1.0, 0.35):
        cylinder(0.004, 0.1, (x, y0 - 0.22, H - 0.06), m["iron"], verts=4)
        _paper_lantern(m, x, y0 - 0.22, H - 0.16, r=0.05)
    _siege_engine("catapult", -0.35, 0.78, math.radians(180), s=0.72, built=False)
    # The yard: a trebuchet ready to roll, stones, bamboo and logs.
    _siege_engine("trebuchet", 0.35, -0.75, math.radians(215), s=0.6)
    _stone_pile(m, -0.95, -0.95, seed=55)
    for k in range(7):
        cylinder(0.025, 0.85, (-1.2 + 0.05 * k, -0.3, 0.03 + (k % 2) * 0.04), m["bamboo"], verts=8, rot=(math.pi / 2, 0, 0.05 * k))
    _log_stack(m, 1.2, -0.25, rows=(2, 1), length=0.6, rot=math.pi / 2)
    _nobori(m, 1.3, -1.25, 1.4)
    _nobori(m, -1.42, 0.2, 1.4)
    _stone_lantern(m, 1.25, 0.65, s=0.8)


def farm_mediterranean(stage="ripe"):
    """A walled plot at one stage of its season: grapevines on wires at the
    back, wheat at the front, an olive tree and amphorae."""
    m = BM()
    h = FARM_HALF
    e = h - 0.05
    dirt_patch(h, h, seed=35)
    box((2 * h - 0.1, 2 * h - 0.1, 0.04), (0, 0, 0.02), m["soil"])
    soil = fields.soil_material("field_soil_dry", (0.36, 0.26, 0.16), (0.2, 0.14, 0.085))
    if stage == fields.PIGS:
        fields.pig_pen(-h + 0.14, h - 0.14, -h + 0.16, -0.12, seed=40, pigs=6)
    else:
        fields.wheat_field(stage, -h + 0.14, h - 0.14, -h + 0.16, -0.12, seed=40, soil=soil, stooks=((-0.6, -0.75), (0.95, -0.35), (0.2, -1.1)))
    stage = fields.crop_stage(stage)
    # Vines at the back, on plain earth, a worker's width apart (one
    # worker stands between the rows, about (-1.0, 0.65)).
    box((2 * h - 0.2, h - 0.1, 0.02), (0, h / 2, 0.05), soil, bevel=False)
    rng = random.Random(41)
    plants = fields.Plants(f"vines_{stage}")
    cards = flora.Cards(f"vine_leaves_{stage}", flora.leaves("vine_leaves", (0.2, 0.34, 0.07), (0.08, 0.15, 0.03), kind="broad"))
    x0, x1 = -h + 0.12, 0.55
    for y in (0.32, 1.0):
        for x in (x0 - 0.02, (x0 + x1) / 2, x1 + 0.02):
            box((0.03, 0.03, 0.36), (x, y, 0.18), m["timber"])
        box((x1 - x0 + 0.04, 0.006, 0.006), ((x0 + x1) / 2, y, 0.33), m["iron"], bevel=False)
        fields.vine_row(plants, cards, rng, x0, x1, y, 0.06, stage)
    plants.finish()
    cards.finish()
    # Low dry-stone walls on three sides, open at the front.
    _dry_stone_wall(m, (-e, -e), (-e, e), seed=7)
    _dry_stone_wall(m, (-e, e), (e, e), seed=8)
    _dry_stone_wall(m, (e, e), (e, -e), seed=9)
    fields.olive_tree(1.0, 0.85, seed=3)
    _amphora(m, 0.85, 1.3)
    _amphora(m, 0.66, 1.32, h=0.24)
    _pennant(m, -e + 0.03, -e + 0.03, 0.62)


def farm_asian(stage="ripe"):
    """Rice paddies between earth bunds at one stage of the season: freshly
    flooded, seedlings, green rice, rice bowed with grain, then drained
    stubble with the harvest hung over a drying rack. A thatched field
    shelter stands on the dry plot."""
    m = BM()
    h = FARM_HALF
    e = h - 0.05
    q = h / 2  # a paddy's centre, either way from the middle
    dirt_patch(h, h, seed=36)
    box((2 * h - 0.1, 2 * h - 0.1, 0.06), (0, 0, 0.03), m["soil"])
    rng = random.Random(36)
    pigs = stage == fields.PIGS
    stage = fields.crop_stage(stage)
    if stage == "harvested":
        floor = fields.soil_material("paddy_mud", (0.2, 0.15, 0.1), (0.1, 0.075, 0.05), roughness=0.45, scale=9.0)
    else:
        floor = fields.paddy_water()
    plants = fields.Plants(f"rice_{stage}")
    side = h - 0.16
    # Keeping pigs, the front paddies are drained into their pen.
    for (cx, cy) in ((-q, q),) if pigs else ((-q, -q), (q, -q), (-q, q)):
        box((side, side, 0.02), (cx, cy, 0.065), floor, bevel=False)
        fields.paddy(plants, rng, cx, cy, side / 2 - 0.03, 0.075, stage)
    if pigs:
        fields.pig_pen(-h + 0.1, h - 0.1, -h + 0.1, -0.08, seed=36, pigs=8, z=0.062)
    for s in (-1, 1) if not pigs else (-1,):
        bund = box((2 * h - 0.1, 0.12, 0.07), (0, 0, 0.07), tint(m["soil"], 1.1))
        bund.rotation_euler = (0, 0, 0 if s < 0 else math.pi / 2)
    if pigs:
        # Only the back half still divided, between the paddy and the shelter.
        box((0.12, h - 0.05, 0.07), (0, h / 2, 0.07), tint(m["soil"], 1.1))
    if stage == "harvested":
        # The harvest hung over a bamboo rack at the back of a paddy.
        x0, x1, y = -h + 0.15, -0.15, h - 0.22
        for x in (x0, (x0 + x1) / 2, x1):
            for lean in (-0.12, 0.12):
                cylinder(0.012, 0.36, (x, y + lean * 0.5, 0.17), m["bamboo"], verts=6, rot=(lean * 2.5, 0, 0))
        cylinder(0.012, x1 - x0 + 0.06, ((x0 + x1) / 2, y, 0.31), m["bamboo"], verts=6, rot=(0, math.pi / 2, 0))
        k = 0
        while x0 + 0.07 + k * 0.13 < x1 - 0.04:
            fields.rice_sheaf(plants, rng, x0 + 0.07 + k * 0.13, y, 0.31)
            k += 1
    plants.finish()
    # A thatched shelter in the back corner, on the dry plot.
    sx, sy = q + 0.1, q + 0.1
    for x in (sx - 0.22, sx + 0.22):
        for y in (sy - 0.22, sy + 0.22):
            cylinder(0.024, 0.46, (x, y, 0.29), m["bamboo"], verts=6)
    box((0.48, 0.48, 0.03), (sx, sy, 0.16), m["bamboo"])
    tiled_pagoda(0.46, 0.46, 0.22, (sx, sy, 0.52), m["thatch"], style="thatch", overhang=0.1, flare=0.05, ridge=0.1, sag=0.05, thickness=0.04, ornaments=False, seed=36)
    for k in range(2):
        cylinder(0.08, 0.2, (sx - 0.06 + k * 0.12, sy - 0.03, 0.28), m["straw"], verts=10, rot=(math.radians(90), 0, 0))
    _bamboo_fence(m, (-e, -e), (-e, e), h=0.22)
    _bamboo_fence(m, (-e, e), (e, e), h=0.22)
    _nobori(m, -e + 0.03, -e + 0.03, 1.0)


def lumber_camp_mediterranean():
    """A stone-pillared shed under barrel tiles, logs, a sawhorse, a
    chopping block, a log cart and amphorae."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=37)
    for x in (-0.25, 0.75):
        for y in (0.05, 0.75):
            box((0.12, 0.12, 0.62), (x, y, 0.31), m["stone"])
            box((0.16, 0.16, 0.05), (x, y, 0.645), m["marble"])
            box((0.16, 0.16, 0.05), (x, y, 0.025), m["marble"])
    for y in (0.05, 0.75):
        box((1.12, 0.1, 0.08), (0.25, y, 0.7), m["timber"])
    tiled_gable(1.1, 0.8, 0.22, (0.25, 0.4, 0.74), m["roof_tile"], style="barrel", overhang=0.1, thickness=0.04, end_mat=m["plaster"], seed=37)
    _log_stack(m, 0.3, 0.4, rows=(3, 2), length=0.85, r=0.085)
    _log_stack(m, -0.4, -0.45, rows=(3, 2, 1), length=0.72)
    _chopping_block(m, 0.42, -0.55)
    _wood_chips(m, 0.42, -0.5, seed=37)
    _sawhorse(m, -0.6, 0.55)
    _amphora(m, -0.8, 0.15)
    _amphora(m, -0.7, 0.0, h=0.24)
    _cart(m, 0.55, -0.12, rot=math.radians(10), load="logs", seed=37)
    _pennant(m, 0.85, -0.85)


def lumber_camp_asian():
    """A bamboo-posted shed under a curved roof, stacked logs, standing
    bundles of bamboo, a sawhorse and a chopping block."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=38)
    _shed(m, 0.25, 0.4, 1.0, 0.7, 0.66, roof=m["tile_dark"], post=m["bamboo"], braces=False, pagoda=True)
    _log_stack(m, 0.3, 0.4, rows=(3, 2), length=0.85, r=0.085)
    _log_stack(m, -0.4, -0.45, rows=(3, 2, 1), length=0.72)
    # Bundles of bamboo poles standing against the shed, tied with rope.
    for k, x in enumerate((0.55, 0.78)):
        for j in range(6):
            a = 2 * math.pi * j / 6
            cylinder(0.022, 0.9, (x + 0.04 * math.cos(a), -0.12 + 0.04 * math.sin(a), 0.44), m["bamboo"], verts=6, rot=(math.radians(-8), 0, 0))
        for z in (0.25, 0.6):
            ring(0.065, 0.012, (x, -0.12 + (z - 0.44) * 0.14, z), m["rope"], segments=10)
    _chopping_block(m, 0.42, -0.62)
    _sawhorse(m, -0.6, 0.55)
    _baskets(m, -0.8, -0.05, fill="wood", n=1)
    _nobori(m, 0.85, -0.85, 1.1)


def mine_mediterranean():
    """A dressed-stone arch into the hill, rails, a cart of cut stone,
    amphorae of water and a lamp."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=39)
    _mine_mound(m, seed=6)
    front = Wall("-y", -0.3)
    box((0.5, 0.3, 0.62), (0, -0.15, 0.31), m["window"], bevel=False)
    for s in (-1, 1):
        box((0.16, 0.16, 0.48), (s * 0.3, -0.25, 0.24), m["marble"])
        box((0.2, 0.2, 0.05), (s * 0.3, -0.25, 0.505), m["stone"])
    # Voussoirs round the arch, with a keystone.
    for k in range(7):
        a = math.pi * (k + 0.5) / 7
        r = 0.31
        x, z = r * math.cos(a), 0.53 + r * math.sin(a)
        box((0.11, 0.17, 0.15), (x, -0.25, z), m["marble"] if k != 3 else m["stone"], rot=(0, -(a - math.pi / 2), 0))
    _arch(front, 0.0, 0.53, 0.003, 0.24, 0.02, m["window"], out=0.0)
    box((0.13, 0.18, 0.18), (0, -0.25, 0.86), m["stone"])
    _rails(m, 0.0, -0.3, -0.98)
    _ore_cart(m, 0.0, -0.68, load="stone", seed=39)
    _boulders(m, seed=39)
    _amphora(m, -0.62, -0.35)
    _amphora(m, -0.75, -0.2, h=0.24)
    _lean_tool(m, Wall("-y", -0.36), 0.48, "pick", h=0.46)
    _lantern(m, 0.55, -0.62, post=0.6)
    _pennant(m, 0.55, 0.55, 1.2)


def mine_asian():
    """A lacquered gate with a sacred rope over the shaft, a stone lantern,
    rails, a cart and baskets of ore."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=40)
    _mine_mound(m, seed=9)
    box((0.5, 0.3, 0.62), (0, -0.15, 0.31), m["window"], bevel=False)
    for k, dy in enumerate((0.1, 0.0)):
        mat = tint(m["timber"], 0.55 + 0.2 * k)
        for x in (-0.23, 0.23):
            box((0.07, 0.07, 0.6), (x, -0.25 + dy, 0.3), mat)
        box((0.52, 0.08, 0.08), (0, -0.25 + dy, 0.6), mat)
    _torii(m, 0.0, -0.32, w=0.64, h=0.82)
    _shimenawa(m, -0.3, 0.3, -0.36, 0.62)
    _stone_lantern(m, -0.65, -0.5)
    _rails(m, 0.0, -0.32, -0.98)
    _ore_cart(m, 0.0, -0.72, load="ore", seed=40)
    _baskets(m, 0.5, -0.55, fill="ore", n=2)
    _boulders(m, seed=41, spots=((-0.75, -0.8, 0.08), (0.8, -0.15, 0.1)))
    _nobori(m, 0.6, 0.55, 1.3)


def library_mediterranean():
    """A small temple: a stepped base, columns all round, a frieze, a
    barrel-tiled roof with a carved pediment, braziers and a statue."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=41)
    box((2.6, 2.4, 0.12), (0, 0, 0.06), tint(m["stone"], 0.72))
    for wall, a, b in ((Wall("-y", -1.2), -1.3, 1.3), (Wall("-x", -1.3), -1.2, 1.2)):
        masonry(wall, a, b, 0.0, 0.12, m["stone"], block=(0.32, 0.12), seed=41)
    box((2.4, 2.2, 0.12), (0, 0, 0.18), m["marble"])
    for k in range(3):
        box((0.9 - k * 0.1, 0.2, 0.08 * (k + 1)), (0, -1.28 + k * 0.08 + 0.1, 0.04 * (k + 1)), m["marble"])
    front, left = _med_walls(m, 0, 0.1, 1.5, 1.4, 0.24, 1.24, seed=41, holes_front=((-0.28, 0.28, 0.2, 1.0),))
    _door(m, front, 0.0, w=0.4, h=0.66, z0=0.24, frame="stone", planks=4, arch=True, step=None)
    front.box(0.0, 0.5, 0.3, 0.3, 0.01, m["lit"], out=-0.03, bevel=False)
    for x in (-0.48, 0.48):
        _wall_banner(m, front, x, 1.12, w=0.2, h=0.6)
    _scroll_rack(m, left, 0.3, z0=0.24)
    _columns(m, [-0.95, -0.48, 0.0, 0.48, 0.95], -0.95, 1.05, z0=0.24)
    _columns(m, [-0.95, -0.48, 0.0, 0.48, 0.95], 0.95, 1.05, z0=0.24)
    _columns(m, [-0.95], -0.48, 1.05, z0=0.24)
    _columns(m, [-0.95], 0.0, 1.05, z0=0.24)
    _columns(m, [-0.95], 0.48, 1.05, z0=0.24)
    _columns(m, [0.95], 0.0, 1.05, z0=0.24)
    # Entablature: architrave, a team frieze, a cornice.
    box((2.2, 2.1, 0.1), (0, 0, 1.35), m["marble"])
    box((2.18, 2.08, 0.08), (0, 0, 1.44), m["team"])
    for k in range(9):  # triglyph blocks breaking up the frieze
        Wall("-y", -1.04).box(-1.0 + k * 0.25, 1.44, 0.06, 0.08, 0.012, m["marble"], bevel=False)
        Wall("-x", -1.09).box(-0.95 + k * 0.24, 1.44, 0.06, 0.08, 0.012, m["marble"], bevel=False)
    box((2.3, 2.2, 0.05), (0, 0, 1.505), m["marble"])
    tiled_gable(2.2, 2.1, 0.4, (0, 0, 1.53), m["roof_tile"], style="barrel", overhang=0.08, thickness=0.05, end_mat=m["marble"], trim=m["marble"], seed=41)
    ped = Wall("-x", -1.1)
    _round_shield(m, ped, 0.0, 1.7, r=0.1, boss="gold")
    for s in (-1, 1):  # laurel sprays either side of the shield
        for k in range(3):
            sphere(0.03, ped.pt(s * (0.15 + k * 0.08), 1.65 - k * 0.025, 0.02), m["olive"], scale=(1, 1.4, 0.8), subdiv=1)
    for (y, z) in ((0.0, 1.97), (-1.13, 1.56), (1.13, 1.56)):
        sphere(0.05, (-1.18, y, z), m["gold"], subdiv=2)
    # Braziers by the steps, a statue, cypresses.
    _brazier(m, -0.65, -1.35)
    _brazier(m, 0.65, -1.35)
    box((0.22, 0.22, 0.3), (-1.3, -1.25, 0.15), m["stone"])
    box((0.26, 0.26, 0.04), (-1.3, -1.25, 0.32), m["marble"])
    cylinder(0.06, 0.32, (-1.3, -1.25, 0.5), m["marble"], verts=10, radius_top=0.05)
    sphere(0.05, (-1.3, -1.25, 0.72), m["marble"], subdiv=2)
    box((0.04, 0.2, 0.04), (-1.3, -1.25, 0.6), m["marble"], rot=(0.4, 0, 0))
    _cypress(m, 1.35, -1.3, h=0.9, seed=4)
    _cypress(m, -1.35, 1.3, h=1.0, seed=5)
    _potted_shrub(m, -1.35, 0.2, seed=6)


def library_asian():
    """A three-tier pagoda on a railed platform: lattice walls, curved
    tile roofs, a gilt spire, lanterns, a scroll rack and a pine."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=42)
    _platform(m, 0, 0, 2.4, 2.4, 0.28, seed=42)
    for k in range(2):
        box((0.7 - k * 0.1, 0.24 - k * 0.1, 0.14), (0, -1.3 + k * 0.05, 0.07 + k * 0.14), m["cut_stone"])
    _railing(m, (-1.15, -1.15), (-0.35, -1.15), z=0.28)
    _railing(m, (0.35, -1.15), (1.15, -1.15), z=0.28)
    _railing(m, (-1.15, -1.15), (-1.15, 1.15), z=0.28)
    _asian_walls(m, 0, 0, 1.5, 1.5, 0.28, 1.0, bays_front=3, bays_left=3, door_bay=1, lit=((False, 1),))
    tiled_pagoda(1.6, 1.6, 0.4, (0, 0, 1.0), m["tile_dark"], overhang=0.32, flare=0.22, ridge=0.05, trim=m["team"], seed=42)
    _asian_walls(m, 0, 0, 1.1, 1.1, 1.12, 1.52, bays_front=2, bays_left=2, lit=((True, 0),))
    tiled_pagoda(1.2, 1.2, 0.34, (0, 0, 1.52), m["tile_dark"], overhang=0.28, flare=0.18, ridge=0.05, trim=m["lacquer"], seed=43)
    _asian_walls(m, 0, 0, 0.75, 0.75, 1.6, 1.96, bays_front=1, bays_left=1)
    tiled_pagoda(0.85, 0.85, 0.3, (0, 0, 1.96), m["tile_dark"], overhang=0.24, flare=0.15, ridge=0.04, trim=m["team"], seed=44)
    cylinder(0.035, 0.5, (0, 0, 2.45), m["gold"], verts=8)
    for k in range(5):
        cylinder(0.075 - k * 0.01, 0.025, (0, 0, 2.32 + k * 0.07), m["gold"], verts=12)
    sphere(0.045, (0, 0, 2.72), m["gold"], subdiv=2)
    for (x, y) in ((-0.95, -0.95), (0.95, -0.95), (-0.95, 0.95)):
        cylinder(0.004, 0.12, (x, y, 0.95), m["iron"], verts=4)
        _paper_lantern(m, x, y, 0.82)
    _scroll_rack(m, Wall("-x", -0.78), 0.3, z0=0.28, w=0.3, h=0.42)
    _stone_lantern(m, -0.6, -1.35)
    _stone_lantern(m, 0.6, -1.35)
    _pine(m, -1.32, -1.0, s=0.9, seed=42)
    _bamboo_fence(m, (1.4, -0.4), (1.4, 1.3))
    _nobori(m, -1.35, 0.6, 1.5)



# Granaries and lumber mills ---------------------------------------------------
#
# City buildings that boost farms and lumber camps. Two tiles square, like the
# workplaces they serve.


def _grain_sacks(m, x, y):
    """A heap of tied grain sacks, one slumped against the others."""
    for k, (dx, dy, dz, rot) in enumerate(((0, 0, 0.0, 0.2), (0.2, 0.05, 0.0, -0.3), (0.1, 0.02, 0.15, 0.6), (-0.06, -0.17, 0.0, 1.2))):
        _sack(m, x + dx, y + dy, z=dz, rot=rot, r=0.11)


def _planks(m, x, y, levels=4, length=0.8):
    """A stack of sawn planks on bearers, crosswise every other layer."""
    rng = random.Random(int(x * 100 + y * 10))
    shades = variants(m["wood"], 0.12)
    for dx in (-length * 0.35, length * 0.35):
        box((0.07, 0.42, 0.05), (x + dx, y, 0.025), m["timber"])
    for level in range(levels):
        z = 0.075 + level * 0.06
        for k in range(3):
            if level % 2 == 0:
                box((length + rng.uniform(-0.05, 0.05), 0.12, 0.045), (x + rng.uniform(-0.03, 0.03), y - 0.14 + k * 0.14, z), rng.choice(shades))
            else:
                box((0.04, 0.4, 0.03), (x - length * 0.35 + k * length * 0.35, y, z - 0.008), m["timber"])


def _water_wheel(m, x, y, z, radius=0.42, mat="wood", axis="y"):
    """A wheel turning about the Y axis (standing in the X-Z plane) or, with
    axis="x", about X: two rims joined by radial paddles, spokes, an
    iron-bound hub and an axle running in toward +X or +Y."""
    root = _root(x, y, z, 0.0 if axis == "y" else -math.pi / 2)
    rot = (math.radians(90), 0, 0)
    rim = None
    for dy in (-0.07, 0.07):
        rim = ring(radius, 0.026, (0, dy, 0), m[mat], rot=rot, parent=root)
        ring(radius * 0.72, 0.016, (0, dy, 0), m[mat], rot=rot, parent=root)
        for k in range(4):
            box((0.03, 0.03, radius * 2), (0, dy, 0), m[mat], rot=(0, math.pi * k / 4, 0), parent=root)
    cylinder(0.07, 0.22, (0, 0, 0), m["metal"], verts=10, rot=rot, parent=root)
    cylinder(0.035, 0.5, (0, 0.25, 0), m["timber"], verts=8, rot=rot, parent=root)  # axle into the mill
    for k in range(12):
        a = 2 * math.pi * k / 12
        px, pz = radius * math.sin(a), radius * math.cos(a)
        box((0.025, 0.2, 0.12), (px, 0, pz), tint(m[mat], 0.85), rot=(0, a, 0), parent=root)
    return rim


def _mill_race(m, x, y0, y1, width=0.34, edge="cut_stone", seed=0):
    """Water running along Y between low dressed-stone banks."""
    box((width, abs(y1 - y0), 0.03), (x, (y0 + y1) / 2, 0.015), m["water"], bevel=False)
    rng = random.Random(seed)
    shades = variants(m[edge], 0.08)
    for side in (-1, 1):
        y = min(y0, y1)
        while y < max(y0, y1) - 0.05:
            ln = rng.uniform(0.14, 0.22)
            ln = min(ln, max(y0, y1) - y)
            box((0.07, ln - 0.01, 0.06), (x + side * (width / 2 + 0.035), y + ln / 2, 0.03), rng.choice(shades))
            y += ln


def _flume(m, x, y0, y1, z, mat="wood"):
    """A plank trough on trestles bringing water to the top of a wheel."""
    box((0.16, abs(y1 - y0), 0.03), (x, (y0 + y1) / 2, z), m[mat])
    for s in (-1, 1):
        box((0.025, abs(y1 - y0), 0.08), (x + s * 0.08, (y0 + y1) / 2, z + 0.04), m[mat])
    box((0.13, abs(y1 - y0), 0.02), (x, (y0 + y1) / 2, z + 0.03), m["water"], bevel=False)
    for y in (y0 + 0.08 * (1 if y1 > y0 else -1), (y0 + y1) / 2 + 0.15):
        for s in (-1, 1):
            box((0.04, 0.04, z), (x + s * 0.07, y, z / 2), m["timber"])


def _frame_saw(m, x, y, z=0.0, length=0.7):
    """A sawmill bench: a carriage on rails carrying a log through an upright
    frame saw."""
    for s in (-1, 1):
        box((0.04, length, 0.06), (x + s * 0.1, y, z + 0.18), m["timber"])
        for dy in (-length * 0.4, length * 0.4):
            box((0.05, 0.05, 0.18), (x + s * 0.1, y + dy, z + 0.09), m["timber"])
    cylinder(0.075, length * 0.8, (x, y - 0.05, z + 0.29), m["bark"], verts=10, rot=(math.radians(90), 0, 0))
    cylinder(0.068, 0.012, (x, y - 0.05 - length * 0.4, z + 0.29), tint(m["wood"], 1.35), verts=10, rot=(math.radians(90), 0, 0))
    for s in (-1, 1):
        box((0.05, 0.05, 0.55), (x + s * 0.17, y + 0.05, z + 0.28), m["timber"])
    box((0.4, 0.05, 0.05), (x, y + 0.05, z + 0.55), m["timber"])
    box((0.26, 0.03, 0.03), (x, y + 0.05, z + 0.44), m["wood"])
    box((0.008, 0.02, 0.3), (x, y + 0.05, z + 0.3), m["metal"], bevel=False)


def _sawdust(m, x, y, r=0.14, seed=0):
    heap = sphere(r, (x, y, 0.0), tint(m["wood"], 1.45, warm=0.08), scale=(1.2, 1, 0.45), subdiv=2)
    lumpy(heap, strength=0.02, size=0.05, seed=seed)


def granary():
    """A timber granary raised on staddle stones against damp and rats."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=51)
    for x in (-0.45, 0.0, 0.45):
        for y in (-0.05, 0.6):
            cylinder(0.05, 0.22, (x, y, 0.11), m["stone"], verts=8, radius_top=0.035)
            cylinder(0.11, 0.05, (x, y, 0.245), m["stone"], verts=12)  # cap
            sphere(0.11, (x, y, 0.27), m["stone"], scale=(1, 1, 0.25), subdiv=2)
    box((1.15, 0.85, 0.08), (0, 0.27, 0.31), m["timber"])
    box((1.1, 0.8, 0.55), (0, 0.27, 0.62), m["plaster"])
    front, left = Wall("-y", -0.13), Wall("-x", -0.55)
    _half_timber(m, front, -0.55, 0.55, 0.35, 0.9, bays=4, braces=(0, 3), rail=0.0, skip=(1, 2))
    _half_timber(m, left, -0.13, 0.67, 0.35, 0.9, bays=3, braces=(0, 2), rail=0.0)
    _door(m, front, 0.0, w=0.24, h=0.4, z0=0.35, planks=3, step=None)
    tiled_gable(1.1, 0.8, 0.45, (0, 0.27, 0.9), m["thatch"], style="thatch", overhang=0.14, thickness=0.06, end_mat=m["plaster"], seed=51)
    # Loft door in the gable with a hoist beam, pulley and a sack on the rope.
    gable = Wall("-x", -0.55)
    gable.box(0.27, 1.06, 0.18, 0.2, 0.02, m["window"], out=-0.01, bevel=False)
    for s in (-1, 1):
        gable.box(0.27 + s * 0.15, 1.06, 0.1, 0.2, 0.025, m["team"], out=0.005)
    gable.box(0.27, 1.17, 0.26, 0.04, 0.04, m["timber"])
    box((0.32, 0.05, 0.05), (-0.68, 0.27, 1.27), m["timber"])
    cylinder(0.03, 0.03, (-0.8, 0.27, 1.24), m["iron"], verts=10, rot=(math.radians(90), 0, 0))
    cylinder(0.006, 0.4, (-0.82, 0.27, 1.02), m["rope"], verts=4)
    _sack(m, -0.82, 0.27, z=0.7, rot=0.3, r=0.08)
    # A ramp up to the door, and the harvest waiting to go in.
    ramp = _root(0.0, -0.36, 0.17, 0.0)
    ramp.rotation_euler = (math.atan2(0.35, 0.48), 0, 0)
    box((0.28, 0.6, 0.03), (0, 0, 0), m["wood"], parent=ramp)
    for k in range(5):
        box((0.28, 0.025, 0.02), (0, -0.24 + k * 0.12, 0.02), m["timber"], parent=ramp)
    _grain_sacks(m, -0.55, -0.55)
    _stook(m, 0.45, -0.62, seed=1)
    _stook(m, 0.7, -0.5, seed=2)
    _stook(m, 0.66, -0.78, seed=3)
    _barrel(m, -0.78, -0.1, r=0.075, h=0.2)
    _cart(m, 0.75, 0.05, rot=math.radians(80), load="sacks", seed=5)
    _pennant(m, 0.85, 0.85)


def granary_mediterranean():
    """A buttressed stone horreum with slit vents beside a domed silo, with
    a ladder, amphorae, sacks and a cart."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=52)
    box((1.9, 1.9, 0.08), (0, 0, 0.04), m["stone"])
    front, left = _med_walls(m, -0.3, 0.3, 1.0, 0.8, 0.08, 0.78, seed=52, holes_front=((-0.46, -0.14, 0.0, 0.6),))
    _door(m, front, -0.3, w=0.24, h=0.44, z0=0.08, frame="stone", planks=3, arch=True, step=None)
    for x in (-0.68, 0.08):
        _window(m, front, x, 0.58, w=0.06, h=0.16, frame="stone", shutters=False, mullion=False, sill=None)
    for y in (0.15, 0.45):
        _window(m, left, y, 0.58, w=0.06, h=0.16, frame="stone", shutters=False, mullion=False, sill=None)
    for x in (-0.55, -0.05):  # buttresses
        box((0.08, 0.1, 0.5), (x, -0.15, 0.33), m["stone"])
        box((0.08, 0.1, 0.12), (x, -0.13, 0.62), m["stone"], rot=(math.radians(30), 0, 0))
    tiled_gable(1.0, 0.8, 0.28, (-0.3, 0.3, 0.8), m["roof_tile"], style="barrel", overhang=0.1, thickness=0.04, end_mat=m["marble"], trim=m["team"], seed=52)
    # Round silo with banded walls, a hatch and a tiled dome.
    cylinder(0.32, 0.75, (0.5, 0.45, 0.45), m["plaster"], verts=24)
    for z in (0.12, 0.45, 0.8):
        ring(0.322, 0.018, (0.5, 0.45, z), m["stone"], segments=24)
    box((0.12, 0.04, 0.16), (0.42, 0.14, 0.62), m["door"], rot=(0, 0, 0.25))
    sphere(0.34, (0.5, 0.45, 0.83), m["roof_tile"], scale=(1, 1, 0.55), subdiv=3)
    for k in range(8):
        ring(0.34, 0.012, (0.5, 0.45, 0.83), tint(m["roof_tile"], 0.8), rot=(math.radians(90), 0, math.pi * k / 8), segments=24).scale = (1, 0.55, 1)
    sphere(0.045, (0.5, 0.45, 1.03), m["marble"], subdiv=1)
    lad = _root(0.3, 0.08, 0.0, 0.0)
    lad.rotation_euler = (math.radians(-16), 0, 0)
    for dx in (-0.07, 0.07):
        box((0.025, 0.025, 0.75), (dx, 0, 0.37), m["wood"], parent=lad)
    for k in range(6):
        box((0.15, 0.02, 0.02), (0, 0, 0.08 + k * 0.12), m["wood"], parent=lad)
    # Amphorae, sacks and a cart.
    for k in range(3):
        _amphora(m, 0.3 + k * 0.2, -0.55, h=0.28 - 0.03 * (k % 2))
    _grain_sacks(m, -0.7, -0.6)
    _cart(m, -0.78, 0.0, rot=math.radians(95), load="sacks", seed=52)
    _pennant(m, 0.85, -0.2)


def granary_asian():
    """A log storehouse with notched corners, raised on posts with rat
    guards under a thatched curved roof, with a ladder and rice bales."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=53)
    for x in (-0.45, 0.45):
        for y in (-0.05, 0.65):
            cylinder(0.05, 0.42, (x, y, 0.21), m["wood"], verts=8)
            cylinder(0.1, 0.025, (x, y, 0.4), m["wood"], verts=10)  # rat guard
    box((1.08, 0.88, 0.05), (0, 0.3, 0.445), m["timber"])
    box((0.95, 0.75, 0.5), (0, 0.3, 0.72), tint(m["timber"], 0.7))
    shades = variants(m["timber"], 0.1)
    for k in range(7):  # log courses, crossing at the notched corners
        z = 0.5 + k * 0.075
        if k % 2 == 0:
            for y in (-0.08, 0.68):
                cylinder(0.042, 1.12, (0, y, z), shades[k % len(shades)], verts=8, rot=(0, math.radians(90), 0))
        else:
            for x in (-0.48, 0.48):
                cylinder(0.042, 0.92, (x, 0.3, z), shades[k % len(shades)], verts=8, rot=(math.radians(90), 0, 0))
    front = Wall("-y", -0.12)
    _door(m, front, 0.0, w=0.24, h=0.36, z0=0.47, frame="lacquer", planks=3, step=None)
    tiled_pagoda(1.0, 0.8, 0.38, (0, 0.3, 1.0), m["thatch"], style="thatch", overhang=0.2, flare=0.1, ridge=0.3, sag=0.06, thickness=0.06, trim=m["team"], ornaments=False, seed=53)
    # Bamboo ladder up to the door.
    lad = _root(0.0, -0.42, 0.0, 0.0)
    lad.rotation_euler = (math.radians(-35), 0, 0)
    for dx in (-0.08, 0.08):
        cylinder(0.016, 0.6, (dx, 0, 0.3), m["bamboo"], verts=6, parent=lad)
    for k in range(4):
        box((0.18, 0.02, 0.02), (0, 0, 0.1 + k * 0.13), m["bamboo"], parent=lad)
    _rice_bales(m, -0.52, -0.55)
    _rice_bales(m, 0.5, -0.62, rot=0.3)
    _baskets(m, -0.82, 0.1, fill="rice", n=1)
    _nobori(m, 0.85, 0.85, 1.1)


def lumber_mill():
    """A timber sawmill driven by a water wheel, with planks stacked out front."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=54)
    # Mill race along the left-hand side, where the camera sees the wheel.
    _mill_race(m, -0.66, -0.95, 0.95, seed=54)
    box((1.05, 0.9, 0.62), (0.15, 0.35, 0.31), m["plaster"])
    front, left = Wall("-y", -0.1), Wall("-x", -0.375)
    for wall, a, b in ((front, -0.375, 0.675), (left, -0.1, 0.8)):
        masonry(wall, a, b, 0.0, 0.16, m["stone"], block=(0.2, 0.08), seed=55, holes=((0.38, 0.66, 0.0, 0.6),) if wall is front else ())
    _half_timber(m, front, -0.375, 0.675, 0.16, 0.62, bays=3, braces=(0,), rail=0.0, skip=(2,))
    _half_timber(m, left, -0.1, 0.8, 0.16, 0.62, bays=3, braces=(0, 2), rail=0.0)
    _door(m, front, 0.52, w=0.22, h=0.4, z0=0.0, planks=3, step=None)
    tiled_gable(1.05, 0.9, 0.42, (0.15, 0.35, 0.65), m["roof_tile"], style="tile", overhang=0.12, end_mat=m["plaster"], trim=m["team"], seed=54)
    _water_wheel(m, -0.56, 0.38, 0.44, axis="x")
    _flume(m, -0.66, 0.95, 0.55, 0.92)
    # A lean-to over the saw bench at the front.
    tiled_lean_to(0.6, 0.42, 0.18, (0.0, -0.1, 0.62), m["wood"], style="shingle", trim=m["timber"], seed=56)
    for x in (-0.26, 0.26):
        box((0.06, 0.06, 0.45), (x, -0.5, 0.225), m["timber"])
    _frame_saw(m, 0.0, -0.42, length=0.62)
    _planks(m, 0.58, -0.68, levels=4, length=0.6)
    _log_stack(m, -0.2, -0.82, rows=(2, 1), length=0.42, r=0.07)
    _sawdust(m, 0.18, -0.85, seed=2)
    _pennant(m, 0.85, 0.85)


def lumber_mill_mediterranean():
    """A stone mill with a barrel-tiled roof, a water wheel fed by a flume,
    a saw bench under a lean-to, planks, logs and an amphora."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=55)
    _mill_race(m, -0.66, -0.95, 0.95, edge="marble", seed=55)
    front, left = _med_walls(m, 0.15, 0.35, 1.05, 0.9, 0.0, 0.62, seed=55, holes_front=((0.38, 0.66, 0.0, 0.5),))
    _door(m, front, 0.52, w=0.22, h=0.42, z0=0.0, frame="stone", planks=3, arch=True, step=None)
    tiled_hip(1.05, 0.9, 0.3, (0.15, 0.35, 0.64), m["roof_tile"], style="barrel", overhang=0.1, ridge=0.3, trim=m["team"], seed=55)
    _water_wheel(m, -0.56, 0.38, 0.44, axis="x")
    _flume(m, -0.66, 0.95, 0.55, 0.92)
    tiled_lean_to(0.6, 0.42, 0.14, (0.0, -0.1, 0.6), m["roof_tile"], style="barrel", trim=m["marble"], seed=56)
    for x in (-0.26, 0.26):
        box((0.07, 0.07, 0.46), (x, -0.5, 0.23), m["marble"])
    _frame_saw(m, 0.0, -0.42, length=0.62)
    _planks(m, 0.58, -0.68, levels=4, length=0.6)
    _log_stack(m, -0.2, -0.82, rows=(2, 1), length=0.42, r=0.07)
    _amphora(m, 0.25, -0.85, h=0.24)
    _pennant(m, 0.85, 0.85)


def lumber_mill_asian():
    """A lattice-walled mill on a stone base under a curved roof, with a
    bamboo water wheel and flume, a saw bench, planks and bamboo."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=56)
    _mill_race(m, -0.66, -0.95, 0.95, edge="stone", seed=56)
    _platform(m, 0.15, 0.35, 1.0, 0.85, 0.14, seed=56)
    _asian_walls(m, 0.15, 0.35, 0.9, 0.75, 0.14, 0.64, bays_front=2, bays_left=2, door_bay=1, lit=((True, 0),))
    tiled_pagoda(0.95, 0.8, 0.38, (0.15, 0.35, 0.68), m["tile_dark"], overhang=0.22, flare=0.14, ridge=0.3, trim=m["team"], seed=56)
    _water_wheel(m, -0.56, 0.38, 0.44, mat="bamboo", axis="x")
    _flume(m, -0.66, 0.95, 0.55, 0.92, mat="bamboo")
    _frame_saw(m, 0.0, -0.5, length=0.6)
    _planks(m, 0.58, -0.68, levels=3, length=0.6)
    for k in range(5):
        cylinder(0.025, 0.85, (-0.3 + k * 0.055, -0.88, 0.025 + 0.02 * (k % 2)), m["bamboo"], verts=6, rot=(0, math.radians(90), 0))
    _paper_lantern(m, 0.68, -0.15, 0.55)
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
    m = BM()
    dirt_patch(1.0, 1.0, seed=57)
    box((1.2, 0.95, 0.1), (0.1, 0.3, 0.05), m["dark_stone"])
    box((1.1, 0.85, 0.55), (0.1, 0.3, 0.375), tint(m["stone"], 0.7))
    front, left = Wall("-y", -0.125), Wall("-x", -0.45)
    masonry(front, -0.45, 0.65, 0.1, 0.65, m["stone"], block=(0.2, 0.09), seed=57, holes=((-0.27, 0.17, 0.0, 0.5),))
    masonry(left, -0.125, 0.725, 0.1, 0.65, m["stone"], block=(0.2, 0.09), seed=58)
    quoins(-0.45, -0.125, 0.1, 0.65, m["cut_stone"], course=0.11, long=0.18, short=0.1)
    quoins(0.65, -0.125, 0.1, 0.65, m["cut_stone"], dx=-1, course=0.11, long=0.18, short=0.1)
    left.box(0.3, 0.68, 0.9, 0.05, 0.05, m["dark_stone"])
    front.box(0.1, 0.68, 1.2, 0.05, 0.05, m["dark_stone"])
    tiled_hip(1.1, 0.85, 0.3, (0.1, 0.3, 0.68), m["slate"], style="slate", overhang=0.1, ridge=0.4, trim=m["team"], seed=57)
    # Chimney at the back, rising through the roof, banded with iron.
    _chimney(m, 0.42, 0.5, 0.65, 1.42, w=0.3, mat="stone", pots=0, seed=59)
    for z in (1.05, 1.25):
        box((0.32, 0.32, 0.03), (0.42, 0.5, z), m["iron"], bevel=False)
    box((0.2, 0.2, 0.02), (0.42, 0.5, 1.47), m["window"], bevel=False)
    _furnace_mouth(m, -0.05, -0.125, 0.1)
    _bellows(m, -0.36, -0.3)
    _stone_blocks(m, 0.45, -0.62)
    _ingots(m, 0.05, -0.62)
    _ore_cart(m, -0.62, -0.62, load="ore", seed=61, rot=0.3)
    _ore_heap(m, -0.72, -0.22, seed=62, radius=0.16)
    _barrel(m, 0.8, -0.3, r=0.08, h=0.2)
    cylinder(0.065, 0.01, (0.8, -0.3, 0.2), m["water"], verts=12)
    # Firewood for the furnace along the left wall.
    _log_stack(m, -0.66, 0.4, rows=(3, 2), length=0.4, r=0.065, rot=math.pi / 2)
    _pennant(m, -0.85, 0.85)  # back left: the chimney hides the back right corner


def _bellows(m, x, y, rot=0.0):
    """A big leather bellows on a trestle, its nozzle aimed at the furnace."""
    root = _root(x, y, 0.0, rot)
    for dx in (-0.12, 0.12):
        box((0.04, 0.2, 0.16), (dx, 0, 0.08), m["timber"], parent=root)
    box((0.34, 0.2, 0.03), (0, 0, 0.17), m["wood"], parent=root)
    body = sphere(0.15, (0, -0.02, 0.24), m["leather"], scale=(1.15, 0.65, 0.35), subdiv=2, parent=root)
    top = box((0.36, 0.2, 0.025), (0, -0.02, 0.3), m["wood"], rot=(0, 0, 0), parent=root)
    top.rotation_euler = (0, math.radians(-10), 0)
    cylinder(0.03, 0.18, (0.22, 0.05, 0.22), m["metal"], verts=8, radius_top=0.012, rot=(0, math.radians(80), math.radians(20)), parent=root)
    box((0.3, 0.02, 0.02), (-0.24, -0.02, 0.34), m["timber"], rot=(0, math.radians(-14), 0), parent=root)  # handle
    return root


def _ingots(m, x, y, mat="metal"):
    """Cast bars stacked crosswise."""
    for level in range(3):
        for k in range(3 - level % 2):
            if level % 2 == 0:
                box((0.18, 0.05, 0.035), (x, y - 0.06 + k * 0.06, 0.02 + level * 0.038), m[mat])
            else:
                box((0.05, 0.18, 0.035), (x - 0.03 + k * 0.06, y, 0.02 + level * 0.038), m[mat])


def smelter_mediterranean():
    """A domed brick kiln with a ribbed dome, a columned porch round its
    glowing mouth, a banded clay chimney, bellows and bronze ingots."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=58)
    box((1.9, 1.9, 0.08), (0, 0, 0.04), m["stone"])
    cylinder(0.52, 0.4, (0.15, 0.35, 0.28), m["plaster"], verts=24)
    for z in (0.14, 0.3):
        ring(0.522, 0.016, (0.15, 0.35, z), m["brick"], segments=24)
    for k in range(10):  # buttress ribs
        a = 2 * math.pi * k / 10
        box((0.08, 0.06, 0.38), (0.15 + 0.53 * math.cos(a), 0.35 + 0.53 * math.sin(a), 0.27), m["brick"], rot=(0, 0, a))
    cylinder(0.56, 0.06, (0.15, 0.35, 0.49), m["marble"], verts=24)
    sphere(0.5, (0.15, 0.35, 0.52), m["roof_tile"], scale=(1, 1, 0.62), subdiv=3)
    for k in range(8):
        ring(0.5, 0.014, (0.15, 0.35, 0.52), tint(m["roof_tile"], 0.78), rot=(math.radians(90), 0, math.pi * k / 8), segments=28).scale = (1, 0.62, 1)
    cylinder(0.12, 0.62, (0.25, 0.45, 1.0), m["roof_tile"], verts=14, radius_top=0.09)
    for z in (0.85, 1.1):
        ring(0.11, 0.015, (0.25, 0.45, z), m["brick"], segments=14)
    cylinder(0.12, 0.05, (0.25, 0.45, 1.33), m["marble"], verts=14)
    # A marble porch round the mouth, proud of the curved wall.
    box((0.62, 0.24, 0.08), (0.15, -0.12, 0.08), m["marble"])
    _furnace_mouth(m, 0.15, -0.14, 0.12, frame="marble")
    for s in (-1, 1):
        _columns(m, [0.15 + s * 0.27], -0.18, 0.4, z0=0.12, radius=0.04)
    box((0.66, 0.14, 0.06), (0.15, -0.18, 0.58), m["marble"])
    _bellows(m, -0.3, -0.35, rot=0.2)
    _stone_blocks(m, 0.55, -0.65, mat="marble")
    _ingots(m, 0.05, -0.65, mat="copper")
    _ore_cart(m, -0.6, -0.68, load="ore", seed=62, rot=-0.2)
    _ore_heap(m, -0.72, 0.15, seed=63, radius=0.18)
    for k in range(2):
        _amphora(m, -0.72 + k * 0.2, 0.52, h=0.26)
    _pennant(m, 0.85, 0.85)


def smelter_asian():
    """A plastered furnace house with lacquered posts under a curved roof,
    its banded chimney rising through it, a box bellows, baskets of ore and
    charcoal, and ingots."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=59)
    _platform(m, 0.1, 0.3, 1.2, 0.95, 0.14, seed=59)
    box((1.0, 0.8, 0.5), (0.1, 0.3, 0.39), m["plaster"])
    front, left = Wall("-y", -0.1), Wall("-x", -0.4)
    for wall, a, b in ((front, -0.4, 0.6), (left, -0.1, 0.7)):
        wall.box((a + b) / 2, 0.56, b - a + 0.06, 0.05, 0.04, m["lacquer"])
        wall.box((a + b) / 2, 0.17, b - a + 0.04, 0.06, 0.04, m["wood"])
        for k in range(3):  # wainscot boards
            wall.box((a + b) / 2, 0.24 + k * 0.05, b - a, 0.04, 0.012, tint(m["wood"], 0.9 + 0.08 * k), bevel=False)
    for x in (-0.4, 0.1, 0.6):
        for y in (-0.1, 0.7):
            cylinder(0.04, 0.5, (x, y, 0.39), m["lacquer"], verts=8)
            box((0.08, 0.08, 0.04), (x, y, 0.66), m["wood"])
    for y in (0.3,):
        cylinder(0.04, 0.5, (-0.4, y, 0.39), m["lacquer"], verts=8)
    _window(m, left, 0.3, 0.42, w=0.18, h=0.12, frame="lacquer", shutters=False, lit=True, sill=None)
    tiled_pagoda(1.0, 0.8, 0.36, (0.1, 0.3, 0.68), m["tile_dark"], overhang=0.2, flare=0.12, ridge=0.3, trim=m["team"], seed=59)
    cylinder(0.13, 1.2, (0.42, 0.5, 0.8), m["dark_stone"], verts=12, radius_top=0.1)
    for z in (1.1, 1.3):
        ring(0.12, 0.014, (0.42, 0.5, z), m["iron"], segments=12)
    tiled_pagoda(0.24, 0.24, 0.1, (0.42, 0.5, 1.42), m["tile_dark"], overhang=0.06, flare=0.04, ridge=0.02, sag=0.0, thickness=0.02, ornaments=False, seed=60)
    _furnace_mouth(m, -0.05, -0.1, 0.14)
    # Box bellows: a long wooden chest with a push handle.
    box((0.34, 0.16, 0.16), (-0.35, -0.3, 0.08), m["wood"])
    for dx in (-0.15, 0.15):
        box((0.03, 0.17, 0.17), (-0.35 + dx, -0.3, 0.085), m["timber"])
    box((0.3, 0.02, 0.02), (-0.6, -0.3, 0.1), m["timber"])
    box((0.02, 0.1, 0.02), (-0.75, -0.3, 0.1), m["timber"])
    cylinder(0.02, 0.18, (-0.15, -0.22, 0.08), m["timber"], verts=6, rot=(0, math.radians(90), 0.4))
    _stone_blocks(m, 0.45, -0.62)
    _ingots(m, 0.02, -0.64)
    _ore_heap(m, -0.62, 0.45, seed=63, radius=0.2)
    _baskets(m, -0.62, -0.72, fill="ore", n=2)
    _baskets(m, -0.78, 0.0, fill="coal", n=1)
    _nobori(m, -0.85, 0.85, 1.1)


# Boats -----------------------------------------------------------------------
#
# Hulls are modelled above the water line: Z = 0 is the water surface, and the
# game draws the water. Bow toward +X. Whatever dips below the surface (oar
# blades, the foot of a hull, a sinking net) is hidden by a holdout disc at
# Z = 0 (`water_cut`), so it looks submerged.


from kit import holdout  # noqa: E402


def water_cut(parent=None, radius=4.0):
    """A holdout disc at the water line: cuts out everything below it."""
    return cylinder(radius, 0.002, (0, 0, -0.001), holdout(), verts=24, parent=parent, smooth=False)


def boat_mats(m):
    """Materials shared by the boats."""
    return {
        "hull": [
            paint("hull_plank", (0.47, 0.31, 0.19), (0.31, 0.2, 0.12), scale=12),
            paint("hull_plank_b", (0.42, 0.28, 0.17), (0.28, 0.18, 0.11), scale=12),
            paint("hull_plank_c", (0.52, 0.35, 0.21), (0.35, 0.23, 0.13), scale=12),
        ],
        "tar": paint("hull_tar", (0.17, 0.14, 0.12), (0.09, 0.08, 0.07), scale=10),
        "inner": paint("hull_inner", (0.62, 0.45, 0.28), (0.45, 0.31, 0.18), scale=12),
        "deck": paint("hull_deck", (0.68, 0.53, 0.35), (0.5, 0.37, 0.23), scale=14),
        "foam": paint("foam", (0.93, 0.96, 0.98), (0.76, 0.85, 0.9), scale=9, roughness=0.6),
        "net": paint("net", (0.36, 0.33, 0.26), (0.22, 0.2, 0.16), scale=30),
        "cork": paint("cork", (0.82, 0.63, 0.36), (0.62, 0.44, 0.22), scale=10),
        "fish": paint("fish_scales", (0.72, 0.78, 0.82), (0.42, 0.5, 0.58), scale=14, roughness=0.35, metallic=0.3),
        "bronze": paint("bronze", (0.66, 0.48, 0.24), (0.42, 0.28, 0.12), roughness=0.35, metallic=0.6),
        "sailcloth": paint("sailcloth", (0.9, 0.86, 0.74), (0.72, 0.66, 0.52), scale=10),
    }


class Hull:
    """An open wooden hull above the water line, bow toward +X: a planked
    shell (clinker strakes outside, lining planks inside), ribs and
    floorboards, short decks at the ends, a capped gunwale, a rubbing strake
    along the sheer, and a stem post. Built from stations, stern to bow.

    `sheer` is the gunwale height amidships, rising by `rise` (stern, bow)
    toward the ends; `transom` is the width of a flat stern as a share of the
    beam (0 for a pointed stern); `rake` is where the stem (stern, bow)
    leaves the water, as a share of the half length; `deck` is the share of
    the half length decked over at (stern, bow); `floor` is the height of the
    floorboards."""

    def __init__(self, length, beam, sheer, rise=(0.05, 0.08), transom=0.0, rake=(0.88, 0.8), deck=(0.12, 0.14), floor=0.035, wall=0.024, flare=0.8, x0=0.0, n=28):
        self.length, self.beam, self.wall, self.x0 = length, beam, wall, x0
        self.transom = transom
        self.stations = []
        for i in range(n + 1):
            u = -math.cos(math.pi * i / n)  # -1 stern .. +1 bow, denser at the ends
            bow = u > 0
            a = abs(u)
            t = 0.0 if bow else transom
            fine = 2.3 if bow else 1.8
            half = beam / 2 * (t + (1 - t) * math.sqrt(max(0.0, 1 - a**fine)))
            top = sheer + (rise[1] if bow else rise[0]) * a**2.2
            rk = rake[1] if bow else rake[0]
            bottom = 0.0 if a <= rk else top * (a - rk) / (1 - rk) * (1.0 if t == 0 else 0.55)
            dk = deck[1] if bow else deck[0]
            fl = max(floor, bottom + 0.02) if a < 1 - dk else top - 0.016
            self.stations.append((x0 + u * length / 2, half, half * flare, bottom, top, fl))

    def _lerp(self, x, i):
        st = self.stations
        if x <= st[0][0]:
            return st[0][i]
        for a, b in zip(st, st[1:]):
            if a[0] <= x <= b[0]:
                k = (x - a[0]) / max(b[0] - a[0], 1e-9)
                return a[i] + (b[i] - a[i]) * k
        return st[-1][i]

    def half(self, x):
        """Half beam at the gunwale at x."""
        return self._lerp(x, 1)

    def top(self, x):
        """Gunwale height at x."""
        return self._lerp(x, 4)

    def floor(self, x):
        return self._lerp(x, 5)

    @staticmethod
    def _out(st, s):
        """Outer surface (y >= 0, z) at s: 0 the gunwale .. 1 the bottom."""
        _, half, wl, bottom, top, _ = st
        return wl + (half - wl) * math.cos(math.pi * s / 2), top - (top - bottom) * s

    @staticmethod
    def _out_y(st, z):
        _, half, wl, bottom, top, _ = st
        if top - bottom < 1e-6:
            return half
        s = min(1.0, max(0.0, (top - z) / (top - bottom)))
        return wl + (half - wl) * math.cos(math.pi * s / 2)

    def _in(self, st, s):
        """Inner surface (y >= 0, z) at s: 0 the gunwale .. 1 the floor."""
        top, fl = st[4], st[5]
        z = top - (top - fl) * s
        y = self._out_y(st, z)
        return max(min(y - self.wall, y * 0.55), 0.0006), z

    def inner_half(self, x, z):
        """Inner half width at x and height z (for thwarts and cargo)."""
        st = min(self.stations, key=lambda s: abs(s[0] - x))
        return max(min(self._out_y(st, z) - self.wall, self._out_y(st, z) * 0.55), 0.0)

    def _band(self, mb, mat, edge, stations=None, sides=(1, -1)):
        """Loft a band along the hull; `edge(st)` gives the (y, z) corners of
        its cross-section on the port side (y >= 0) at a station."""
        stations = stations or self.stations
        for sgn in sides:
            mb.loft([[(st[0], sgn * y, z) for y, z in edge(st)] for st in stations], mat)

    def build(self, m, bm, parent=None, strakes=4, rail=None, cap=None, ribs=(), tar=True, foam=True, stem=True, name="hull"):
        """Build the hull under `parent`. `rail` is the rubbing strake's
        material (e.g. team colour), `cap` the gunwale capping's. Returns
        (hull object, foam object or None)."""
        mb = MeshBuilder(name)
        planks = bm["hull"]
        n = 5
        rings = []
        for st in self.stations:
            outer = [self._out(st, k / n) for k in range(n + 1)]
            inner = [self._in(st, k / n) for k in range(n + 1)]
            loop = outer + [(-y, z) for y, z in reversed(outer)] + [(-y, z) for y, z in inner] + list(reversed(inner))
            rings.append([(st[0], y, z) for y, z in loop])
        mb.loft(rings, tint(planks[0], 0.5))  # the shell: dark seams between planks

        # Clinker strakes outside, each lapping over the one below.
        for j in range(strakes):
            s0 = j / strakes + (0.0 if j == 0 else 0.015)
            s1 = 1.0 if j == strakes - 1 else (j + 1) / strakes - 0.015
            mat = bm["tar"] if tar and j == strakes - 1 else planks[j % len(planks)]

            def edge(st, s0=s0, s1=s1):
                yt, zt = self._out(st, s0)
                yb, zb = self._out(st, s1)
                return [(yt + 0.004, zt), (yb + 0.009, zb), (yb - 0.002, zb), (yt - 0.002, zt)]

            self._band(mb, mat, edge)

        # Lining planks inside, and floorboards between the end decks.
        lining = variants(bm["inner"], 0.08)
        for j in range(3):
            s0, s1 = j / 3 + 0.03, (j + 1) / 3 - 0.03

            def edge(st, s0=s0, s1=s1):
                yt, zt = self._in(st, s0)
                yb, zb = self._in(st, s1)
                return [(yt + 0.002, zt), (yb + 0.002, zb), (yb - 0.005, zb), (yt - 0.005, zt)]

            self._band(mb, lining[j], edge)
        open_st = [st for st in self.stations if st[5] < st[4] - 0.03]
        decked = [[st for st in self.stations if st[5] >= st[4] - 0.03 and st[0] < self.x0], [st for st in self.stations if st[5] >= st[4] - 0.03 and st[0] > self.x0]]
        boards = variants(bm["deck"], 0.1)
        for k in range(3):
            def edge(st, k=k):
                w = self._in(st, 1.0)[0] * 0.92
                y0, y1 = -w + 2 * w * k / 3 + 0.004, -w + 2 * w * (k + 1) / 3 - 0.004
                z = st[5] + 0.002
                return [(y0, z), (y1, z), (y1, z + 0.01), (y0, z + 0.01)]

            if len(open_st) > 1:
                self._band(mb, boards[k], edge, open_st, sides=(1,))
            for group in decked:
                if len(group) > 1:
                    self._band(mb, boards[(k + 2) % len(boards)], edge, group, sides=(1,))

        # Ribs up the inside.
        for x in ribs:
            st = min(open_st or self.stations, key=lambda s: abs(s[0] - x))
            for sgn in (1, -1):
                pts = []
                for k in range(5):
                    y, z = self._in(st, k / 4)
                    pts.append((x, sgn * (y - 0.006), z + (0.012 if k == 4 else 0.0)))
                mb.tube(pts, 0.009, m["timber"], sides=5)

        # Gunwale capping and the rubbing strake below it.
        def cap_edge(st):
            yo, z = self._out(st, 0.0)
            yi, _ = self._in(st, 0.0)
            return [(yi - 0.006, z), (yo + 0.012, z), (yo + 0.012, z + 0.014), (yi - 0.006, z + 0.014)]

        self._band(mb, cap or tint(bm["inner"], 0.85), cap_edge)
        if rail is not None:
            for sgn in (1, -1):
                pts = [(st[0], sgn * (self._out(st, 0.16)[0] + 0.012), self._out(st, 0.16)[1]) for st in self.stations[1:-1]]
                mb.tube(pts, 0.014, rail, sides=6)

        if stem:
            bow = [st for st in self.stations if st[0] > self.x0 and st[3] > 0.0]
            if bow:
                pts = [(st[0] + 0.004, 0.0, st[3]) for st in bow] + [(bow[-1][0] + 0.02, 0.0, bow[-1][4] + 0.05)]
                mb.tube(pts, 0.018, planks[1], sides=6)
            stern = [st for st in self.stations if st[0] < self.x0 and st[3] > 0.0]
            if stern and self.transom == 0.0:
                pts = [(st[0] - 0.004, 0.0, st[3]) for st in reversed(stern)]
                pts.append((stern[0][0] - 0.02, 0.0, stern[0][4] + 0.04))
                mb.tube(pts, 0.018, planks[1], sides=6)
            elif self.transom > 0.0:
                st = self.stations[0]
                prof = [self._out(st, k / 5) for k in range(6)]
                face = prof + [(-y, z) for y, z in reversed(prof)]
                mb.loft([[(st[0] + 0.01, y, z) for y, z in face], [(st[0] - 0.012, y * 1.02, z) for y, z in face]], planks[2])
        hull = mb.finish(parent=parent)

        froth = None
        if foam:
            fb = MeshBuilder(name + "_foam")
            wet = [st for st in self.stations if st[3] < 0.004]

            def foam_edge(st):
                u = (st[0] - self.x0) / (self.length / 2)
                w = 0.022 + 0.035 * max(0.0, u) ** 2
                return [(st[2] - 0.01, 0.0), (st[2] + w, 0.0), (st[2] + w, 0.006), (st[2] - 0.01, 0.008)]

            if len(wet) > 1:
                self._band(fb, bm["foam"], foam_edge, wet)
            tip = wet[-1][0] if wet else self.x0 + self.length / 2
            froth = fb.finish(parent=parent)
            # The bow wave hangs off the foam, so hiding the foam hides it.
            sphere(0.05, (tip + 0.02, 0.0, 0.0), bm["foam"], scale=(1.4, 1.0, 0.18), subdiv=2, parent=froth)
        return hull, froth


def wake(hull, mat, parent=None, bow=0.4, stern=0.35, spread=0.12, width=0.045):
    """Foam of a boat under way: a bow wave peeling back along both sides
    and two wake streaks closing in behind the stern, as flat bands on the
    water."""
    mb = MeshBuilder("wake")
    wet = [st for st in hull.stations if st[3] < 0.004]
    x_bow, x_stern = wet[-1][0], wet[0][0]
    half_stern = wet[0][2]

    def band(points, w0, w1):
        rings = []
        n = len(points)
        for k, (x, y) in enumerate(points):
            w = w0 + (w1 - w0) * k / (n - 1)
            rings.append([(x, y - w / 2, 0.0), (x, y + w / 2, 0.0), (x, y + w / 2, 0.006), (x, y - w / 2, 0.006)])
        mb.loft(rings, mat)

    for sgn in (1, -1):
        pts = []
        for k in range(9):
            s = k / 8
            x = x_bow + 0.03 - s * bow
            pts.append((x, sgn * (hull.half(x) * 0.8 + 0.03 + s * spread)))
        band(pts, width * 1.2, width * 0.25)
        pts = []
        for k in range(7):
            s = k / 6
            pts.append((x_stern + 0.02 - s * stern, sgn * (half_stern + 0.01 + s * spread * 0.4)))
        band(pts, width, width * 0.2)
    return mb.finish(parent=parent)


class Oar:
    """An oar pivoting at a rowlock `lock` on the port (side 1) or starboard
    (side -1) gunwale. Its shaft points outboard; `pose` sets the sweep
    (radians, positive moves the blade aft), the dip (radians, positive
    lowers the blade) and the feather (0 blade upright .. 1 flat)."""

    def __init__(self, m, lock, side, length, inboard, blade=(0.2, 0.075), r=0.017, parent=None, wood=None, blade_mat=None):
        self.side, self.lock, self.inboard = side, Vector(lock), inboard
        self.out = length - inboard
        self.blade_len = blade[0]
        self.frame = empty("oar_side", lock, parent=parent)
        self.frame.rotation_euler = (0, 0, 0 if side > 0 else math.pi)
        self.pivot = empty("oar", parent=self.frame)
        wood = wood or m["wood"]
        along = (math.radians(90), 0, 0)
        self.parts = [
            cylinder(r, length - blade[0] * 0.6, (0, (self.out - blade[0] * 0.6 - inboard) / 2, 0), wood, verts=8, rot=along, parent=self.pivot),
            cylinder(r * 1.2, 0.1, (0, -inboard + 0.055, 0), m["leather"], verts=8, rot=along, parent=self.pivot),
            cylinder(r * 1.35, 0.035, (0, 0.0, 0), m["leather"], verts=8, rot=along, parent=self.pivot),  # leather at the lock
        ]
        self.blade = empty("blade", (0, self.out - blade[0] / 2, 0), parent=self.pivot)
        self.parts.append(box((0.014, blade[0], blade[1]), (0, 0, 0), blade_mat or wood, parent=self.blade))
        self.parts.append(cylinder(r * 0.9, blade[0] * 0.8, (0, -0.01, 0), wood, verts=6, rot=along, parent=self.blade))
        self.sweep = self.dip = 0.0

    def pose(self, sweep, dip, feather=0.0):
        self.sweep, self.dip = sweep, dip
        self.pivot.rotation_euler = (-dip, 0, sweep * self.side)
        self.blade.rotation_euler = (0, feather * math.pi / 2, 0)

    def _point(self, y):
        """A point `y` along the shaft (outboard positive), in the parent's
        coordinates."""
        frame = Matrix.Translation(self.lock) @ Matrix.Rotation(0 if self.side > 0 else math.pi, 4, "Z")
        pivot = Matrix.Rotation(self.sweep * self.side, 4, "Z") @ Matrix.Rotation(-self.dip, 4, "X")
        return frame @ pivot @ Vector((0, y, 0))

    def handle(self):
        return self._point(-self.inboard + 0.05)

    def blade_tip(self):
        return self._point(self.out - self.blade_len * 0.45)

    def hide(self, hidden):
        for p in self.parts:
            p.hide_render = hidden


import bpy  # noqa: E402


def stretch(obj, a, b):
    """Place a unit-length rod `obj` (made along +Z from its origin) from
    point a to point b."""
    a, b = Vector(a), Vector(b)
    d = b - a
    obj.location = a
    obj.rotation_mode = "QUATERNION"
    obj.rotation_quaternion = d.normalized().to_track_quat("Z", "Y") if d.length > 1e-6 else (1, 0, 0, 0)
    obj.scale = (1.0, 1.0, max(d.length, 1e-4))


def rod(radius, mat, parent=None, verts=6):
    """A unit-length rope or rod along +Z from its origin, for `stretch`."""
    mb = MeshBuilder("rod")
    mb.tube([(0, 0, 0), (0, 0, 1.0)], radius, mat, sides=verts)
    return mb.finish(parent=parent)


def sail_cloth(width, height, depth, mat, seams=None, parent=None, loc=(0, 0, 0), nu=10, nv=8, name="sail"):
    """A square sail hanging from a yard along Y (its top edge at the
    origin) down to -height, bellied toward +X by `depth`: scale the
    object's X to fill or slacken it. `seams` (a material) adds bands
    across the cloth and seams down it."""
    mb = MeshBuilder(name)
    t = 0.012

    def surface(u, v):
        bu = math.sin(math.pi * u) ** 0.7
        bv = math.sin(math.pi * min(v * 0.85, 0.999)) ** 0.8
        # The luff stays taut. Pleats open toward the loose foot of the sail.
        tuck = .047 * math.sin(math.tau * (5*u + .23*v)) * v
        return depth * bu * (bv + tuck), width*(u - .5), -height*v*(1 - .07*bu)

    rows = []
    for j in range(nv + 1):
        v = j / nv
        front = [surface(i / nu, v) for i in range(nu + 1)]
        rows.append([(x + t / 2, y, z) for x, y, z in front] + [(x - t / 2, y, z) for x, y, z in reversed(front)])
    mb.loft(rows, mat)
    if seams is not None:
        for v in (0.33, 0.66):
            mb.tube([(surface(i / nu, v)[0] + 0.01, surface(i / nu, v)[1], surface(i / nu, v)[2]) for i in range(nu + 1)], 0.007, seams, sides=4)
        for u in (0.25, 0.5, 0.75):
            mb.tube([(surface(u, j / nv)[0] + 0.009, surface(u, j / nv)[1], surface(u, j / nv)[2]) for j in range(nv + 1)], 0.005, seams, sides=4)
        mb.tube([(surface(i / nu, 1.0)[0], surface(i / nu, 1.0)[1], surface(i / nu, 1.0)[2]) for i in range(nu + 1)], 0.011, seams, sides=5)
    if mat.get("team") and width > .5:
        # An ivory compass rose stitched to both faces. Follow the belly of
        # the sail so the emblem folds with the cloth when the yard turns.
        ivory = paint("sail applique", (.98, .83, .54), (.7, .47, .24))
        def stitch(u, v, side):
            x, y, z = surface(u, v)
            return x + side*.017, y, z
        for side in (-1, 1):
            for k in range(8):
                a = math.pi*k/4
                reach = .32 if k % 2 == 0 else .175
                def star(theta, r):
                    return stitch(.5 + math.cos(theta)*r*height/width, .51 + math.sin(theta)*r, side)
                kite = [star(a, .043), star(a-.41, .096), star(a, reach), star(a+.41, .096)]
                mb.hexa(kite + [(x+side*.003, y, z) for x, y, z in kite], ivory)
            for v in (.075, .905):
                mb.tube([stitch(i/nu, v, side) for i in range(nu+1)], .012, ivory, sides=4)
    return mb.finish(loc=loc, parent=parent)


class Streamer:
    """A team pennant flying aft (-X) from a masthead: tapering segments
    hinged in a chain, waved by `pose`."""

    def __init__(self, mat, parent, loc, length=0.36, height=0.11, segments=4):
        self.hinges = []
        seg = length / segments
        p = parent
        at = loc
        for k in range(segments):
            h = empty("pennant", at, parent=p)
            hh = height * (1.0 - 0.55 * k / segments)
            if k < segments - 1:
                box((seg + 0.004, 0.012, hh), (-seg / 2, 0, -hh / 2), mat, parent=h)
            else:
                for s in (-1, 1):  # swallowtail
                    box((seg, 0.012, hh * 0.42), (-seg / 2, 0, -hh / 2 + s * hh * 0.27), mat, rot=(0, s * 0.18, 0), parent=h)
            self.hinges.append(h)
            p, at = h, (-seg, 0, -0.004)

    def pose(self, t, amp=0.35, droop=0.0):
        for k, h in enumerate(self.hinges):
            h.rotation_euler = (0, droop * (k == 0), amp * math.sin(2 * math.pi * t - 1.3 * k) * (0.5 + 0.25 * k))


def _fish(bm, loc, rot=0.0, size=0.1, parent=None, tilt=0.0):
    """A small silver fish: body, tail and a darker back."""
    root = empty("fish", loc, parent=parent)
    root.rotation_euler = (tilt, 0, rot)
    sphere(size * 0.5, (0, 0, 0), bm["fish"], scale=(1.0, 0.38, 0.45), subdiv=2, parent=root)
    sphere(size * 0.42, (0.0, 0, size * 0.06), tint(bm["fish"], 0.55), scale=(1.0, 0.25, 0.25), subdiv=2, parent=root)
    cylinder(size * 0.2, size * 0.25, (-size * 0.55, 0, 0), bm["fish"], verts=4, radius_top=0.001, rot=(0, math.radians(-90), 0), parent=root).scale = (1.0, 0.25, 1.0)
    return root


def _net_disc(bm, m, radius, rise, parent=None, loc=(0, 0, 0), weights=True, name="net"):
    """A spread cast net: spokes and rings of cord in a shallow bell
    (centre `rise` above the rim), lead weights round the rim."""
    mb = MeshBuilder(name)
    spokes, rings = 14, 4
    lead = paint("lead", (0.32, 0.32, 0.34), (0.2, 0.2, 0.22), roughness=0.5, metallic=0.4)

    def pt(r, a):
        return (r * math.cos(a), r * math.sin(a), rise * (1 - (r / radius) ** 1.5))

    for k in range(spokes):
        a = 2 * math.pi * k / spokes
        mb.tube([pt(radius * j / 6, a) for j in range(7)], 0.007, bm["net"], sides=4)
    for j in range(1, rings + 1):
        r = radius * j / rings
        mb.tube([pt(r, 2 * math.pi * k / 28) for k in range(29)], 0.007 if j < rings else 0.011, bm["net"], sides=4)
    if weights:
        for k in range(spokes * 2):
            mb.box(pt(radius, 2 * math.pi * (k + 0.5) / (spokes * 2)), (0.026, 0.026, 0.02), lead)
    return mb.finish(loc=loc, parent=parent)


def _net_bunch(bm, m, loc, r=0.1, parent=None, fish=0, seed=0):
    """A wet bundle of net, perhaps with fish caught in it."""
    root = empty("net_bunch", loc, parent=parent)
    blob = sphere(r, (0, 0, 0), bm["net"], scale=(1.0, 1.0, 0.8), subdiv=2, parent=root)
    lumpy(blob, strength=r * 0.35, size=r * 0.6, seed=seed)
    for k in range(5):
        a = 2 * math.pi * k / 5 + seed
        sphere(0.016, (r * 0.9 * math.cos(a), r * 0.9 * math.sin(a), -r * 0.45), paint("lead", (0.32, 0.32, 0.34), (0.2, 0.2, 0.22), roughness=0.5, metallic=0.4), subdiv=1, parent=root)
    for k in range(fish):
        a = 2 * math.pi * k / max(fish, 1) + 0.6
        _fish(bm, (r * 0.55 * math.cos(a), r * 0.55 * math.sin(a), r * 0.45), rot=a + 1.2, size=0.1, parent=root, tilt=0.3)
    return root


def _fish_basket(m, bm, x, y, z, parent=None, r=0.075, n=4, seed=0):
    """A round wicker basket heaped with fish."""
    cylinder(r * 0.85, r * 1.1, (x, y, z + r * 0.55), m["bamboo"], verts=12, radius_top=r, parent=parent)
    ring(r, 0.01, (x, y, z + r * 1.1), tint(m["bamboo"], 0.8), segments=14, parent=parent)
    for k in range(3):
        ring(r * (0.88 + 0.04 * k), 0.006, (x, y, z + r * (0.25 + 0.3 * k)), tint(m["bamboo"], 0.75), segments=14, parent=parent)
    rng = random.Random(seed)
    for k in range(n):
        a = 2 * math.pi * k / n + rng.uniform(-0.3, 0.3)
        _fish(bm, (x + r * 0.4 * math.cos(a), y + r * 0.4 * math.sin(a), z + r * 1.15), rot=a + 1.4, size=0.085, parent=parent, tilt=0.25)


class FishingBoat:
    """A small open fishing boat, about 1.4 tiles long: a fisherman, a short
    mast with a team-coloured square sail (furled unless sailing) and a team
    pennant, a team rubbing strake, nets with cork floats and baskets of
    fish. Bow toward +X. Animations: idle (bobbing), sail (under sail,
    sail filling) and fish (casting a net over the port side and hauling it
    back)."""

    def __init__(self):
        m = BM()
        bm = boat_mats(m)
        self.m, self.bm = m, bm
        self.root = empty("fishing_boat")
        f = self.float = empty("float", parent=self.root)
        hull = self.hull = Hull(1.42, 0.6, 0.2, rise=(0.07, 0.11), rake=(0.8, 0.78), deck=(0.18, 0.2), floor=0.045, x0=0.0)
        body, foam = hull.build(m, bm, parent=f, rail=m["team"], ribs=(-0.36, -0.2, 0.0, 0.16, 0.36))
        foam.parent = self.root
        water_cut(parent=self.root)
        self.wake = wake(hull, bm["foam"], parent=self.root, bow=0.5, stern=0.42, spread=0.15, width=0.05)

        # Thwarts: the mast partner forward, a seat amidships and at the stern.
        for x, z in ((0.26, 0.16), (-0.08, 0.15), (-0.42, 0.17)):
            w = hull.inner_half(x, z) * 2 + 0.012
            box((0.1, w, 0.026), (x, 0, z), bm["deck"], parent=f)
        # Rudder on the sternpost and a tiller.
        xs = hull.stations[0][0]
        box((0.16, 0.02, 0.28), (xs - 0.02, 0, 0.1), m["timber"], rot=(0, -0.25, 0), parent=f)
        for z in (0.12, 0.22):
            box((0.03, 0.03, 0.016), (xs + 0.03, 0, z), m["iron"], parent=f)
        box((0.36, 0.024, 0.024), (xs + 0.18, 0, 0.29), m["wood"], rot=(0, 0.12, 0), parent=f)

        # Mast, yard and stays; the sail set or furled; the pennant.
        mx = 0.26
        top = 1.08
        cylinder(0.024, top - 0.04, (mx, 0, 0.04 + (top - 0.04) / 2), m["wood"], verts=10, radius_top=0.017, parent=f)
        sphere(0.03, (mx, 0, top + 0.01), m["timber"], subdiv=1, parent=f)
        yard_z = top - 0.08
        for p in ((hull.stations[-1][0] - 0.02, 0, hull.top(0.68) + 0.02), (xs + 0.04, 0, hull.top(-0.68) + 0.02)):
            stay = rod(0.005, m["rope"], parent=f)
            stretch(stay, (mx, 0, top - 0.02), p)
        # The yard is braced round so the sail shows from the side too.
        brace = math.radians(35)
        self.yard = empty("yard", (mx, 0, 0), parent=f)
        self.yard.rotation_euler = (0, 0, brace)
        cylinder(0.014, 0.7, (0.03, 0, yard_z), m["wood"], verts=8, rot=(math.radians(90), 0, 0), parent=self.yard)
        self.sail = sail_cloth(0.66, 0.56, 0.16, m["team"], seams=m["rope"], parent=self.yard, loc=(0.04, 0, yard_z - 0.01), name="fish_sail")
        self.furled = [cylinder(0.04, 0.6, (0.04, 0, yard_z - 0.04), m["team"], verts=10, rot=(math.radians(90), 0, 0), parent=self.yard)]
        for dy in (-0.2, 0.0, 0.2):
            self.furled.append(ring(0.043, 0.007, (0.04, dy, yard_z - 0.04), m["rope"], rot=(math.radians(90), 0, 0), segments=10, parent=self.yard))
        self.sheets = []
        for s_ in (-1, 1):
            clew = Matrix.Rotation(brace, 3, "Z") @ Vector((0.04, s_ * 0.33, 0)) + Vector((mx, 0, yard_z - 0.57))
            x_to = -0.12 if s_ < 0 else 0.5
            sheet = rod(0.004, m["rope"], parent=f)
            stretch(sheet, clew, (x_to, s_ * (hull.half(x_to) - 0.01), hull.top(x_to)))
            self.sheets.append(sheet)
        # While fishing, the yard and furled sail are struck and laid along
        # the thwarts.
        self.stowed = empty("stowed", (0.05, -0.17, 0.2), parent=f)
        self.stowed.rotation_euler = (0, -0.06, math.radians(90))
        cylinder(0.014, 0.7, (0, 0, 0), m["wood"], verts=8, rot=(math.radians(90), 0, 0), parent=self.stowed)
        cylinder(0.04, 0.58, (0.0, 0, 0.04), m["team"], verts=10, rot=(math.radians(90), 0, 0), parent=self.stowed)
        for dy in (-0.2, 0.0, 0.2):
            ring(0.043, 0.007, (0.0, dy, 0.04), m["rope"], rot=(math.radians(90), 0, 0), segments=10, parent=self.stowed)
        self.pennant = Streamer(m["team"], f, (mx, 0, top + 0.03), length=0.3, height=0.09)

        # Gear: a heap of net with cork floats forward, baskets of fish,
        # a coil of rope and a bailer.
        heap = sphere(0.13, (0.5, 0.02, 0.1), bm["net"], scale=(1.1, 1.0, 0.55), subdiv=2, parent=f)
        lumpy(heap, strength=0.04, size=0.06, seed=3)
        for k in range(7):
            a = 2 * math.pi * k / 7
            sphere(0.022, (0.5 + 0.11 * math.cos(a), 0.02 + 0.1 * math.sin(a), 0.12 + 0.02 * (k % 2)), bm["cork"], scale=(1.2, 1.0, 0.8), subdiv=1, parent=f)
        _fish_basket(m, bm, 0.05, -0.14, 0.05, parent=f, seed=1)
        _fish_basket(m, bm, -0.13, 0.18, 0.05, parent=f, r=0.065, n=3, seed=2)
        ring(0.05, 0.013, (0.08, 0.13, 0.06), m["rope"], segments=12, parent=f)
        ring(0.034, 0.012, (0.08, 0.13, 0.075), m["rope"], segments=10, parent=f)
        for k in range(4):  # cork floats on the gunwale
            x = -0.5 + k * 0.28
            sphere(0.022, (x, hull.half(x) + 0.03, hull.top(x) - 0.02), bm["cork"], subdiv=1, parent=f)

        # The fisherman (a citizen, at the map's citizen size).
        self.man = Citizen("european", boat=False)
        self.man.root.parent = f
        self.man.root.scale = (0.85 / FISHING_BOAT_SCALE,) * 3
        for part in self.man.tool:
            part.hide_render = True

        # The cast net in each stage of a throw.
        self.nets = {
            "bunch": _net_bunch(bm, m, (0, 0, 0), r=0.08, parent=self.man.root, seed=1),
            "air": _net_disc(bm, m, 0.25, 0.11, parent=self.root, name="net_air"),
            "water": _net_disc(bm, m, 0.27, 0.015, parent=self.root, name="net_water"),
            "sunk": _net_disc(bm, m, 0.27, -0.04, parent=self.root, weights=False, name="net_sunk"),
            "haul": _net_bunch(bm, m, (0, 0, 0), r=0.1, parent=self.root, fish=2, seed=2),
            "lift": _net_bunch(bm, m, (0, 0, 0), r=0.1, parent=self.root, fish=3, seed=3),
            "aboard": _net_bunch(bm, m, (0, 0, 0), r=0.11, parent=f, fish=3, seed=4),
        }
        self.line = rod(0.005, m["rope"], parent=self.root)
        self.ripples = [ring(0.3, 0.012, (0, 0, 0.0), bm["foam"], segments=32, parent=self.root) for _ in range(2)]
        for r in self.ripples:
            r.scale = (1, 1, 0.3)
        self.splash = [sphere(0.05, (0, 0, 0), bm["foam"], scale=(1.0, 1.0, 0.5), subdiv=1, parent=self.root) for _ in range(5)]

    def face(self, direction):
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def _show(self, obj, shown):
        for o in [obj] + list(obj.children_recursive):
            o.hide_render = not shown

    def _hand(self, side):
        """World-to-boat position of a hand of the fisherman."""
        bpy.context.view_layer.update()
        arm = self.man.arms[0 if side < 0 else 1]
        world = arm.matrix_world @ Vector(self.man.HAND)
        return self.root.matrix_world.inverted() @ world

    def _seated(self, t, sheet=True):
        man = self.man
        man.root.location = (-0.4, 0.0, 0.0)
        man.root.rotation_euler = (0, 0, 0)
        man._sit(0.2 / (0.85 / FISHING_BOAT_SCALE), 0.06 + 0.03 * math.sin(2 * math.pi * t))
        for leg in man.legs:
            leg.rotation_euler = (0, -1.25, 0)
        k = 1 / man.root.scale[0]
        # Right hand on the tiller, left hand on a sheet.
        tiller = Vector((-0.42 - (-0.4), -0.0, 0.31)) * k
        man._reach(-1, tiller + Vector((0, -0.05, 0)) * k)
        man._reach(1, Vector((0.2, 0.2, 0.32)) * k)

    def pose(self, anim, t):
        s = math.sin(2 * math.pi * t)
        f = self.float
        sailing = anim == "sail"
        self._show(self.yard, anim != "fish")
        self._show(self.stowed, anim == "fish")
        self._show(self.sail, sailing)
        for o in self.furled:
            o.hide_render = sailing or anim == "fish"
        for o in self.sheets:
            o.hide_render = not sailing
        self._show(self.wake, sailing)
        for net in self.nets.values():
            self._show(net, False)
        self.line.hide_render = True
        for o in self.ripples + self.splash:
            o.hide_render = True
        if anim == "idle":
            f.location = (0, 0, 0.008 * s)
            f.rotation_euler = (0.025 * math.sin(2 * math.pi * t + 1.0), 0.012 * s, 0)
            self.pennant.pose(t, amp=0.25, droop=0.35)
            self._seated(t)
            self._show(self.nets["aboard"], False)
        elif sailing:
            f.location = (0, 0, 0.012 * s)
            f.rotation_euler = (0.05 + 0.015 * s, -0.025 * math.cos(2 * math.pi * t), 0)
            self.sail.scale = (0.82 + 0.18 * (0.5 + 0.5 * math.sin(2 * math.pi * t)), 1, 1)
            self.pennant.pose(t, amp=0.18)
            self._seated(t)
        else:
            self._cast(t)

    def _cast(self, t):
        """Throw a cast net over the port side (+Y), let it sink, haul it in."""
        man, f, nets = self.man, self.float, self.nets
        frame = int(round(t * 8)) % 8
        k = 1 / man.root.scale[0]
        f.location = (0, 0, 0.006 * math.sin(2 * math.pi * t))
        f.rotation_euler = ((0.04, 0.05, 0.02, 0.0, -0.02, -0.04, -0.05, -0.01)[frame], 0, 0)
        self.pennant.pose(t, amp=0.25, droop=0.35)
        man.root.location = (-0.2, -0.08, 0.045)
        man.root.rotation_euler = (0, 0, math.pi / 2)  # facing the port side
        for leg in man.legs:
            leg.location.z = man.HIP_Z
        stance = ((0.1, -0.15), (-0.15, 0.2), (-0.1, 0.1), (0.0, 0.05), (0.05, -0.05), (0.15, -0.1), (0.1, -0.15), (-0.1, 0.25))[frame]
        man.legs[0].rotation_euler = (0, stance[0], 0)
        man.legs[1].rotation_euler = (0, stance[1], 0)
        # Lean, then each hand's target in the fisherman's frame (x forward).
        lean, right, left = (
            (-0.18, (-0.12, -0.34, 0.6), (-0.02, -0.26, 0.66)),  # wind-up, the net bunched at the hip
            (0.28, (0.36, -0.06, 0.92), (0.36, 0.06, 0.94)),  # the throw
            (0.18, (0.38, -0.04, 0.78), (0.36, 0.1, 0.7)),  # net spreading in the air
            (0.1, (0.36, -0.04, 0.62), (0.3, 0.1, 0.66)),  # it lands
            (-0.08, (0.3, -0.06, 0.6), (0.22, 0.08, 0.7)),  # it sinks
            (-0.2, (0.16, -0.12, 0.66), (0.2, 0.1, 0.72)),  # hauling
            (-0.12, (0.3, -0.1, 0.66), (0.32, 0.1, 0.66)),  # over the gunwale
            (0.5, (0.32, -0.1, 0.18), (0.34, 0.1, 0.18)),  # gathering it aboard
        )[frame]
        man.body.location = (0, 0, 0)
        man.body.rotation_euler = (0, lean, 0)
        for side, target in ((-1, right), (1, left)):
            man._reach(side, Vector(target) * k)
        port = -0.2  # the net lands abeam of the fisherman
        if frame == 0:
            self._show(nets["bunch"], True)
            nets["bunch"].location = Vector((-0.08, -0.3, 0.62)) * k
        elif frame == 1:
            self._show(nets["bunch"], True)
            nets["bunch"].location = Vector((0.52, 0.0, 1.0)) * k
        elif frame == 2:
            self._show(nets["air"], True)
            nets["air"].location = (port, 0.56, 0.38)
            nets["air"].rotation_euler = (0.25, 0, 0)
            self._line(nets["air"].location + Vector((0, -0.02, 0.1)))
        elif frame == 3:
            self._show(nets["water"], True)
            nets["water"].location = (port, 0.6, 0.0)
            self._ring(0, (port, 0.6), 1.0)
            self._splashes((port, 0.6), 0.27, 5)
            self._line((port, 0.6, 0.03))
        elif frame == 4:
            self._show(nets["sunk"], True)
            nets["sunk"].location = (port, 0.6, 0.012)
            self._ring(0, (port, 0.6), 1.1)
            self._ring(1, (port, 0.6), 0.65)
            self._line((port, 0.6, 0.0))
        elif frame == 5:
            self._show(nets["haul"], True)
            nets["haul"].location = (port, 0.5, 0.03)
            self._ring(0, (port, 0.52), 0.55)
            self._splashes((port, 0.5), 0.13, 4)
            self._line((port, 0.5, 0.08))
        elif frame == 6:
            self._show(nets["lift"], True)
            nets["lift"].location = (port + 0.02, 0.4, 0.3)
            self._ring(0, (port, 0.42), 0.4)
            self._splashes((port, 0.4), 0.08, 3, z=(0.18, 0.1, 0.04))
        else:
            self._show(nets["aboard"], True)
            nets["aboard"].location = (port + 0.02, 0.12, 0.1)

    def _line(self, to):
        """The hand line from the fisherman's right hand to the net."""
        self.line.hide_render = False
        stretch(self.line, self._hand(-1), to)

    def _ring(self, i, xy, scale):
        r = self.ripples[i]
        r.hide_render = False
        r.location = (xy[0], xy[1], 0.0)
        r.scale = (scale, scale, 0.3)

    def _splashes(self, xy, spread, n, z=None):
        for k in range(n):
            a = 2 * math.pi * k / n + 0.4
            o = self.splash[k]
            o.hide_render = False
            o.location = (xy[0] + spread * math.cos(a), xy[1] + spread * math.sin(a), z[k % len(z)] if z else 0.01)
            o.scale = (1.0, 1.0, 0.5) if z is None else (0.4, 0.4, 0.8)


# The fishing boat is drawn at full size on the map (no shrink like citizens).
FISHING_BOAT_SCALE = 1.0


class Warship:
    """A war galley about 2.4 tiles long: a dark hull with a team wale, a
    bronze ram and painted eyes at the bow, nine oars a side, team shields
    along the rail, a mast with a big team-coloured square sail, a curling
    sternpost over a canopied steering deck, and two steering oars. Bow
    toward +X. Animations: idle (oars held level, sail slack) and sail (oars
    sweeping, sail full)."""

    def __init__(self):
        m = BM()
        bm = dict(boat_mats(m))
        bm["hull"] = [
            paint("galley_plank", (0.3, 0.21, 0.15), (0.19, 0.13, 0.09), scale=12),
            paint("galley_plank_b", (0.26, 0.19, 0.14), (0.16, 0.11, 0.08), scale=12),
            paint("galley_plank_c", (0.34, 0.24, 0.17), (0.22, 0.15, 0.1), scale=12),
        ]
        self.root = empty("warship")
        f = self.float = empty("float", parent=self.root)
        hull = self.hull = Hull(2.3, 0.62, 0.27, rise=(0.16, 0.1), rake=(0.84, 0.9), deck=(0.12, 0.09), floor=0.2, wall=0.03, x0=-0.03, n=40)
        body, foam = hull.build(m, bm, parent=f, strakes=5, rail=m["team"], ribs=(), name="galley")
        foam.parent = self.root
        water_cut(parent=self.root)
        self.wake = wake(hull, bm["foam"], parent=self.root, bow=0.7, stern=0.6, spread=0.22, width=0.07)
        bronze, gold = bm["bronze"], m["gold"]
        xb, xs = hull.stations[-1][0], hull.stations[0][0]

        # Bronze ram at the water line, with fins, and the stem curling up.
        x_ram = xb - 0.12
        cylinder(0.075, 0.34, (x_ram + 0.17, 0, 0.06), bronze, verts=8, radius_top=0.012, rot=(0, math.radians(90), 0), parent=f)
        for z, w in ((0.06, 0.2), (0.13, 0.13)):
            cylinder(w / 2, 0.3, (x_ram + 0.15, 0, z), bronze, verts=4, radius_top=0.004, rot=(0, math.radians(90), 0), parent=f).scale = (1, 1.0, 0.12)
        box((0.24, 0.02, 0.14), (x_ram + 0.1, 0, 0.1), bronze, parent=f)
        mb = MeshBuilder("stem_head")
        top_b = hull.top(xb)
        mb.tube([(xb - 0.02, 0, top_b - 0.04), (xb + 0.05, 0, top_b + 0.08), (xb + 0.03, 0, top_b + 0.2), (xb - 0.04, 0, top_b + 0.24), (xb - 0.08, 0, top_b + 0.2)], 0.035, bm["hull"][1], radius_end=0.018)
        mb.finish(parent=f)
        sphere(0.025, (xb - 0.08, 0, top_b + 0.2), gold, subdiv=1, parent=f)
        # Painted eyes on the bows.
        eye_white = m["marble"]
        for side in (1, -1):
            x = xb - 0.3
            y = side * (hull.half(x) + 0.012)
            z = hull.top(x) - 0.09
            cylinder(0.05, 0.012, (x, y, z), eye_white, verts=16, rot=(math.radians(90), 0, 0), parent=f).scale = (1.35, 1, 0.85)
            cylinder(0.026, 0.016, (x + 0.01, y + side * 0.003, z), m["window"], verts=12, rot=(math.radians(90), 0, 0), parent=f)

        # Curling sternpost (fanned and gilt), the steering deck with a team
        # canopy, and two steering oars.
        top_s = hull.top(xs)
        for k, dy in enumerate((-0.05, 0.0, 0.05)):
            mb = MeshBuilder("aplustre")
            h = 0.5 + 0.06 * (k == 1)
            mb.tube([(xs + 0.04, dy * 0.3, top_s - 0.05), (xs - 0.06, dy * 0.6, top_s + 0.16), (xs - 0.05, dy, top_s + h * 0.75), (xs + 0.04, dy * 1.3, top_s + h), (xs + 0.13, dy * 1.4, top_s + h - 0.06)], 0.04 if k == 1 else 0.028, bm["hull"][1], radius_end=0.014)
            mb.finish(parent=f)
            sphere(0.02, (xs + 0.13, dy * 1.4, top_s + h - 0.06), gold, subdiv=1, parent=f)
        x0, x1 = xs + 0.16, xs + 0.5
        z_deck = hull.floor(x0 + 0.1)
        for x in (x0, x1):
            for side in (1, -1):
                y = side * (hull.inner_half(x, z_deck + 0.1) - 0.03)
                cylinder(0.014, 0.36, (x, y, z_deck + 0.18), m["timber"], verts=6, parent=f)
        canopy = _root((x0 + x1) / 2, 0, z_deck + 0.36)
        canopy.parent = f
        w = (hull.inner_half(x1, z_deck) - 0.02) * 2
        tiled_gable(x1 - x0 + 0.04, w, 0.1, (0, 0, 0), m["team"], style="thatch", overhang=0.03, thickness=0.02, seed=9, parent=canopy)
        for side in (1, -1):
            xo = xs + 0.34
            lock = (xo, side * (hull.half(xo) + 0.03), hull.top(xo) + 0.04)
            blade_end = (xo - 0.36, side * (hull.half(xo) + 0.14), -0.05)
            sh = rod(0.017, m["wood"], parent=f)
            stretch(sh, lock, blade_end)
            d = (Vector(blade_end) - Vector(lock)).normalized()
            c = Vector(blade_end) - d * 0.1
            blade = box((0.2, 0.012, 0.09), tuple(c), m["wood"], parent=f)
            blade.rotation_euler = (0, math.atan2(-d.z, -d.x) * -1, 0)
            box((0.05, 0.05, 0.05), lock, m["timber"], parent=f)

        # Deck: a gangway down the middle, rope coils, amphorae, a chest.
        z_gang = hull.floor(0.0) + 0.03
        box((1.5, 0.12, 0.03), (0.0, 0, z_gang), bm["deck"], parent=f)
        for x in (-0.55, 0.0, 0.55):
            box((0.05, 0.12, 0.04), (x, 0, z_gang - 0.025), m["timber"], parent=f)
        for x, y in ((0.62, 0.13), (-0.42, -0.14)):
            ring(0.05, 0.013, (x, y, hull.floor(x) + 0.015), m["rope"], segments=12, parent=f)
            ring(0.032, 0.012, (x, y, hull.floor(x) + 0.03), m["rope"], segments=10, parent=f)
        for k, (x, y) in enumerate(((0.32, -0.16), (0.42, -0.15), (-0.3, 0.16))):
            z = hull.floor(x)
            sphere(0.045, (x, y, z + 0.055), m["roof_tile"], scale=(1, 1, 1.3), subdiv=2, parent=f)
            cylinder(0.016, 0.04, (x, y, z + 0.12), m["roof_tile"], verts=8, parent=f)
        _crate_on = box((0.13, 0.13, 0.1), (-0.62, 0.12, hull.floor(-0.62) + 0.05), m["wood"], parent=f)
        box((0.135, 0.135, 0.02), (-0.62, 0.12, hull.floor(-0.62) + 0.09), m["iron"], parent=f)

        # Mast, braced yard, the sail (set full or hanging slack), brails,
        # stays and a long pennant.
        mx = 0.06
        z_step = hull.floor(mx)
        top = 1.9
        cylinder(0.04, top - z_step, (mx, 0, (top + z_step) / 2), m["wood"], verts=12, radius_top=0.026, parent=f)
        for z in (0.7, 1.15, 1.5):
            ring(0.034, 0.008, (mx, 0, z), m["rope"], segments=10, parent=f)
        box((0.07, 0.07, 0.08), (mx, 0, top - 0.02), m["timber"], parent=f)
        self.pennant = Streamer(m["team"], f, (mx, 0, top + 0.02), length=0.5, height=0.13, segments=5)
        cylinder(0.012, 0.16, (mx, 0, top + 0.08), m["timber"], verts=6, parent=f)
        for p in ((xb - 0.05, 0, top_b + 0.15), (xs + 0.1, 0, top_s + 0.2)):
            stretch(rod(0.006, m["rope"], parent=f), (mx, 0, top - 0.06), p)
        for side in (1, -1):
            for x in (mx - 0.1, mx + 0.1):
                stretch(rod(0.005, m["rope"], parent=f), (mx, 0, top - 0.12), (x, side * (hull.half(x) + 0.0), hull.top(x)))
        self.yard = empty("yard", (mx, 0, 0), parent=f)
        self.yard.rotation_euler = (0, 0, math.radians(22))
        yard_z = top - 0.16
        mb = MeshBuilder("yard")
        mb.tube([(0.05, -0.72, yard_z + 0.04), (0.05, 0.0, yard_z), (0.05, 0.72, yard_z + 0.04)], 0.02, m["wood"], radius_end=0.012)
        mb.finish(parent=self.yard)
        self.sail = sail_cloth(1.3, 1.0, 0.3, m["team"], seams=bm["sailcloth"], parent=self.yard, loc=(0.08, 0, yard_z - 0.01), nu=12, nv=9, name="war_sail")
        self.sheets = []
        for s_ in (-1, 1):
            sheet = rod(0.005, m["rope"], parent=f)
            self.sheets.append((sheet, s_))
        self.brace_angle = math.radians(22)
        self.yard_z = yard_z

        # Shields along the rail and the oar ports below them.
        team = m["team"]
        shield_xs = [-0.78 + k * 0.205 for k in range(9)]
        for side in (1, -1):
            for x in shield_xs:
                y = side * (hull.half(x) + 0.03)
                z = hull.top(x) + 0.005
                rot = (math.radians(90), 0, 0)
                cylinder(0.068, 0.02, (x, y, z), team, verts=16, rot=rot, parent=f)
                ring(0.068, 0.01, (x, y + side * 0.008, z), m["metal"], rot=rot, segments=16, parent=f)
                sphere(0.02, (x, y + side * 0.014, z), m["metal"], subdiv=1, parent=f)
        self.oars = []
        oar_xs = [-0.7 + k * 0.18 for k in range(9)]
        for side in (1, -1):
            for x in oar_xs:
                y = side * (hull._out_y(min(hull.stations, key=lambda st: abs(st[0] - x)), 0.15) + 0.004)
                z = 0.15
                cylinder(0.024, 0.01, (x, y, z), m["window"], verts=10, rot=(math.radians(90), 0, 0), parent=f)
                self.oars.append(Oar(m, (x, y, z), side, 0.86, 0.05, blade=(0.16, 0.065), r=0.014, parent=f))

    def face(self, direction):
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def _set_sheets(self, full):
        """Sheets from the foot of the sail down to the rail aft."""
        for sheet, s_ in self.sheets:
            clew_x = 0.08 + 0.3 * full * 0.45
            clew = Matrix.Rotation(self.brace_angle, 3, "Z") @ Vector((clew_x, s_ * 0.62, 0)) + Vector((0.06, 0, self.yard_z - 1.01))
            x_to = -0.45 if s_ < 0 else 0.6
            stretch(sheet, clew, (x_to, s_ * self.hull.half(x_to), self.hull.top(x_to)))

    def pose(self, anim, t):
        s = math.sin(2 * math.pi * t)
        f = self.float
        sailing = anim == "sail"
        for o in [self.wake] + list(self.wake.children_recursive):
            o.hide_render = not sailing
        if sailing:
            # All oars together: a stroke in the water, then lift and return.
            if t < 0.5:
                e = 0.5 - 0.5 * math.cos(math.pi * t / 0.5)
                sweep = -0.5 + 0.95 * e
            else:
                e = 0.5 - 0.5 * math.cos(math.pi * (t - 0.5) / 0.5)
                sweep = 0.45 - 0.95 * e
            depth = max(0.0, min(1.0, (t + 0.07) / 0.12, (0.55 - t) / 0.1))
            for oar in self.oars:
                oar.pose(sweep, 0.0 + 0.2 * depth, 0.0 if depth > 0.2 else 1.0)
            f.location = (0, 0, 0.01 * s)
            f.rotation_euler = (0.0, -0.012 * math.cos(2 * math.pi * t), 0)
            self.sail.scale = (0.85 + 0.15 * (0.5 + 0.5 * math.sin(2 * math.pi * t)), 1, 1)
            self.pennant.pose(t, amp=0.15)
            self._set_sheets(1.0)
        else:
            for k, oar in enumerate(self.oars):
                oar.pose(0.05, 0.1 + 0.012 * math.sin(2 * math.pi * t + k * 0.3), 1.0)
            f.location = (0, 0, 0.007 * s)
            f.rotation_euler = (0.018 * math.sin(2 * math.pi * t + 1.0), 0.006 * s, 0)
            self.sail.scale = (0.35 + 0.08 * s, 1, 1)
            self.pennant.pose(t, amp=0.3, droop=0.3)
            self._set_sheets(0.35)


# Universities ----------------------------------------------------------------
#
# A seat of learning, three tiles square. Unlike the library (one hall), it is
# a courtyard college: two ranges along the back edges (screen top) frame a
# quad that opens toward the camera, and an observatory rises in the back
# corner.


def _ashlar_block(m, x, y, w, d, z0, z1, holes_front=(), holes_left=(), mat="cut_stone", seed=0, plinth=True, cornice=True):
    """A dressed-stone block: coursed ashlar, a plinth and a cornice on the
    two faces the camera sees. Returns its (front, left) walls."""
    box((w, d, z1 - z0), (x, y, (z0 + z1) / 2), tint(m[mat], 0.75))
    front, left = Wall("-y", y - d / 2), Wall("-x", x - w / 2)
    for wall, a, b, holes in ((front, x - w / 2, x + w / 2, holes_front), (left, y - d / 2, y + d / 2, holes_left)):
        masonry(wall, a, b, z0 + (0.1 if plinth else 0.0), z1 - 0.05, m[mat], block=(0.28, 0.1), proud=0.01, holes=holes, seed=seed, shade=0.06)
        if plinth:
            wall.box((a + b) / 2, z0 + 0.05, b - a + 0.04, 0.1, 0.05, m["stone"])
        if cornice:
            wall.box((a + b) / 2, z1 - 0.025, b - a + 0.06, 0.05, 0.05, m["stone"])
            wall.box((a + b) / 2, z1 + 0.015, b - a + 0.1, 0.03, 0.08, m[mat])
    quoins(x - w / 2, y - d / 2, z0 + 0.1, z1 - 0.05, m["stone"], course=0.15, proud=0.02, seed=seed)
    return front, left


def _buttresses(m, wall, us, z0, z1, mat="stone", depth=0.12):
    """Stepped buttresses standing out from a wall, each with a sloped cap."""
    for u in us:
        wall.box(u, (z0 + z1 * 0.6 + z0 * 0.4) / 2, 0.09, z1 * 0.6 - z0 * 0.6, depth, m[mat])
        wall.box(u, z0 + (z1 - z0) * 0.6 + (z1 - z0) * 0.2, 0.08, (z1 - z0) * 0.4, depth * 0.6, m[mat])
        wall.box(u, z0 + (z1 - z0) * 0.6, 0.095, 0.05, depth + 0.01, m["cut_stone"], tilt=0.0)


def _round_tower(m, x, y, r, z0, z1, mat="stone", seed=0, block=(0.2, 0.1)):
    """A round tower of coursed stone blocks (one mesh), on a dark core."""
    cylinder(r - 0.01, z1 - z0, (x, y, (z0 + z1) / 2), tint(m[mat], 0.7), verts=24)
    rng = random.Random(seed)
    shades = variants(m[mat], 0.07)
    mb = MeshBuilder("tower_stones")
    rows = max(1, round((z1 - z0) / block[1]))
    h = (z1 - z0) / rows
    n = max(8, int(2 * math.pi * r / block[0]))
    for k in range(rows):
        off = 0.5 * (k % 2)
        for i in range(n):
            a = 2 * math.pi * (i + off + rng.uniform(-0.08, 0.08)) / n
            w = 2 * math.pi * r / n - 0.012
            mb.box((x + (r + 0.004) * math.cos(a), y + (r + 0.004) * math.sin(a), z0 + (k + 0.5) * h), (0.022, w, h - 0.012), rng.choice(shades), rot=(0, 0, a))
    mb.finish()


def _slit(m, x, y, r, a, z, w=0.07, h=0.22, lit=True, frame="cut_stone"):
    """A narrow window in a round wall, facing out at angle `a`."""
    root = _root(x + r * math.cos(a), y + r * math.sin(a), z, a)
    box((0.05, w, h), (0, 0, 0), m["lit"] if lit else m["glass"], parent=root, bevel=False)
    box((0.05, w + 0.06, 0.04), (0.01, 0, h / 2 + 0.02), m[frame], parent=root)
    box((0.06, w + 0.08, 0.035), (0.015, 0, -h / 2 - 0.015), m[frame], parent=root)
    for s in (-1, 1):
        box((0.05, 0.03, h), (0.01, s * (w / 2 + 0.015), 0), m[frame], parent=root)


def _sundial(m, x, y, mat="cut_stone"):
    """A sundial on a turned pedestal: a dial plate and a bronze gnomon."""
    cylinder(0.11, 0.05, (x, y, 0.045), m["stone"], verts=12)
    cylinder(0.05, 0.3, (x, y, 0.22), m[mat], verts=12, radius_top=0.04)
    ring(0.05, 0.014, (x, y, 0.15), m[mat], segments=12)
    cylinder(0.1, 0.03, (x, y, 0.385), m[mat], verts=16)
    cylinder(0.085, 0.006, (x, y, 0.402), m["gold"], verts=16)
    box((0.12, 0.008, 0.07), (x - 0.01, y, 0.43), m["gold"], rot=(0, math.radians(-25), 0))


def _globe(m, x, y, h=0.5):
    """A terrestrial globe in a gilt meridian ring on a wooden stand."""
    for a in (0, 2.1, 4.2):
        box((0.025, 0.025, h * 0.6), (x + 0.06 * math.cos(a), y + 0.06 * math.sin(a), h * 0.3), m["wood"], rot=(0.18 * math.sin(a), -0.18 * math.cos(a), 0))
    ring(0.1, 0.012, (x, y, h * 0.6), m["wood"], segments=16)
    sea = paint("globe_sea", (0.3, 0.46, 0.56), (0.2, 0.32, 0.4), scale=4)
    sphere(0.11, (x, y, h * 0.6 + 0.08), sea, subdiv=3)
    land = paint("globe_land", (0.74, 0.62, 0.38), (0.55, 0.44, 0.24), scale=4)
    for (dx, dy, dz, s) in ((0.07, -0.05, 0.05, 0.05), (-0.04, -0.08, -0.01, 0.045), (0.02, 0.07, 0.07, 0.04), (-0.08, 0.02, 0.04, 0.04)):
        sphere(s, (x + dx, y + dy, h * 0.6 + 0.08 + dz), land, scale=(1, 1, 0.6), subdiv=1)
    ring(0.125, 0.008, (x, y, h * 0.6 + 0.08), m["gold"], rot=(math.radians(90), 0, math.radians(30)), segments=24)


def _armillary(m, x, y, z, r=0.16, mat=None):
    """An armillary sphere: meridian, equator, ecliptic and colure rings
    round a small globe, on a stem."""
    mat = mat or m["gold"]
    ring(r, 0.012, (x, y, z), mat, rot=(math.radians(90), 0, math.radians(35)), segments=28)
    ring(r * 0.97, 0.01, (x, y, z), mat, rot=(math.radians(90), 0, math.radians(125)), segments=28)
    ring(r * 0.94, 0.01, (x, y, z), mat, rot=(math.radians(23), 0, 0), segments=28)
    ring(r * 0.94, 0.01, (x, y, z), mat, rot=(0, 0, 0), segments=28)
    sphere(r * 0.25, (x, y, z), mat, subdiv=2)
    cylinder(0.008, r * 2.3, (x, y, z), mat, verts=6, rot=(0, math.radians(35), 0))


def _book_stack(m, x, y, z=0.0, n=4, seed=0, rot=0.0):
    """Books piled up, in assorted bindings, each a little askew."""
    rng = random.Random(seed)
    covers = [paint("book_red", (0.5, 0.14, 0.11), (0.32, 0.08, 0.07), scale=10), m["leather"], m["indigo"], paint("book_green", (0.24, 0.38, 0.24), (0.14, 0.24, 0.14), scale=10)]
    for k in range(n):
        w, d, t = rng.uniform(0.11, 0.15), rng.uniform(0.08, 0.11), rng.uniform(0.025, 0.04)
        a = rot + rng.uniform(-0.3, 0.3)
        box((w, d, t), (x, y, z + t / 2), rng.choice(covers), rot=(0, 0, a))
        box((w - 0.01, d - 0.012, t * 0.7), (x + 0.004, y, z + t / 2), m["paper"], rot=(0, 0, a), bevel=False)
        z += t


def _low_wall(m, a, b, h=0.22, mat="stone", cap="cut_stone", seed=0):
    """A low coursed wall from a to b with a coping."""
    ax, ay = a
    bx, by = b
    ln = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    root = _root((ax + bx) / 2, (ay + by) / 2, 0.0, ang)
    box((ln, 0.1, h), (0, 0, h / 2), tint(m[mat], 0.75), parent=root)
    rng = random.Random(seed)
    shades = variants(m[mat], 0.08)
    rows = 2
    for r in range(rows):
        u = -ln / 2 - (0.08 if r % 2 else 0.0)
        while u < ln / 2 - 0.02:
            w = rng.uniform(0.14, 0.22)
            u0, u1 = max(u, -ln / 2) + 0.006, min(u + w, ln / 2) - 0.006
            if u1 - u0 > 0.03:
                for sy in (-1, 1):
                    box((u1 - u0, 0.012, h / rows - 0.012), ((u0 + u1) / 2, sy * 0.051, (r + 0.5) * h / rows), rng.choice(shades), parent=root, bevel=False)
            u += w
    box((ln + 0.02, 0.14, 0.04), (0, 0, h + 0.02), m[cap], parent=root)


def _gate_pier(m, x, y, h=0.42, mat="cut_stone", finial="ball"):
    box((0.16, 0.16, h), (x, y, h / 2), m[mat])
    box((0.2, 0.2, 0.04), (x, y, h + 0.02), m["stone"])
    if finial == "ball":
        sphere(0.06, (x, y, h + 0.1), m[mat], subdiv=2)
    else:
        cylinder(0.05, 0.1, (x, y, h + 0.09), m[mat], verts=8, radius_top=0.01)


def university():
    """A stone courtyard college: a two-storey hall along the back and a
    lecture range down the side, buttressed, with tall lit windows and slate
    roofs, round an open quad with a sundial and a globe, behind a low wall.
    A round observatory tower with a copper dome and a telescope rises in
    the back corner."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=71)
    # The quad: a lawn crossed by flagged paths.
    box((1.72, 1.72, 0.022), (-0.5, -0.5, 0.011), m["grass"])
    for (cx, cy, w, d) in ((-0.55, -0.55, 0.2, 1.7), (-0.5, -0.45, 1.7, 0.2)):
        box((w, d, 0.03), (cx, cy, 0.015), tint(m["stone"], 0.9))
    cylinder(0.24, 0.032, (-0.55, -0.45, 0.016), tint(m["stone"], 0.9), verts=20)
    _path(m, [(-0.55, -1.35), (-0.55, -0.7)], seed=71, r=0.075, spacing=0.17)
    _path(m, [(-1.35, -0.45), (-0.8, -0.45)], seed=72, r=0.075, spacing=0.17)

    # Hall along the back (+Y): two storeys.
    z0, z1 = 0.0, 1.32
    box((2.7, 1.05, 0.2), (0.0, 0.85, 0.1), tint(m["stone"], 0.72))
    door_a = (-0.78, -0.42, 0.0, 0.85)
    wins_a = [(u - 0.12, u + 0.12, 0.38, 0.9) for u in (-1.04, -0.12)] + [(u - 0.1, u + 0.1, 0.92, 1.22) for u in (-1.04, -0.6, -0.12)]
    wins_end = [(0.62, 0.98, 0.35, 1.25)]
    front_a, end_a = _ashlar_block(m, 0.0, 0.85, 2.6, 0.95, 0.2, z1, holes_front=(door_a,) + tuple(wins_a), holes_left=tuple(wins_end), seed=71)
    front_a.box(-0.48, 0.92, 1.66, 0.05, 0.04, m["stone"])  # string course between the storeys
    for u in (-1.04, -0.12):
        _window(m, front_a, u, 0.64, w=0.18, h=0.46, frame="stone", shutters=False, lit=True, arch=True)
    for u in (-1.04, -0.6, -0.12):
        _window(m, front_a, u, 1.06, w=0.15, h=0.24, frame="stone", shutters=False, lit=u == -0.6, arch=True, sill="stone")
    _door(m, front_a, -0.6, w=0.3, h=0.56, z0=0.2, frame="cut_stone", planks=4, arch=True, step="stone")
    _wall_lantern(m, front_a, -0.35, 0.58)
    _buttresses(m, front_a, (-1.27, -0.82, -0.37, 0.1), 0.2, z1)
    _wall_banner(m, front_a, -0.38, 1.27, w=0.16, h=0.34, out=0.13)
    _wall_banner(m, front_a, -0.83, 1.27, w=0.16, h=0.34, out=0.13)
    # The hall's gable end: a great window below a rose window.
    _window(m, end_a, 0.8, 0.8, w=0.26, h=0.72, frame="stone", shutters=False, lit=True, arch=True, sill="stone")
    end_a.box(0.8, 0.8, 0.02, 0.72, 0.03, m["iron"], bevel=False)
    end_a.box(0.8, 0.95, 0.26, 0.02, 0.03, m["iron"], bevel=False)
    tiled_gable(2.6, 0.95, 0.62, (0.0, 0.85, z1), m["slate"], style="slate", overhang=0.12, end_mat=m["cut_stone"], trim=m["team"], seed=71)
    rose = Wall("-x", -1.3)
    cylinder(0.13, 0.04, rose.pt(0.85, 1.56, 0.0), m["cut_stone"], verts=20, rot=(0, math.radians(90), 0))
    cylinder(0.1, 0.04, rose.pt(0.85, 1.56, 0.012), m["lit"], verts=20, rot=(0, math.radians(90), 0))
    for k in range(6):
        rose.box(0.85, 1.56, 0.2, 0.016, 0.02, m["cut_stone"], out=0.02, tilt=k * math.pi / 6, bevel=False)
    for x in (-0.6, -0.12):
        _dormer(m, x, 0.42, z1 + 0.05, "-y", width=0.26, length=0.42, lit=x < -0.3, roof="slate", style="slate", wall_mat="cut_stone")
    _chimney(m, -0.95, 1.05, z1 + 0.2, z1 + 0.75, w=0.18, mat="stone", pots=2, seed=73)

    # Lecture range down the side (+X): one tall storey.
    z2 = 1.05
    box((1.05, 1.9, 0.2), (0.85, -0.5, 0.1), tint(m["stone"], 0.72))
    wins_b = [(u - 0.11, u + 0.11, 0.38, 0.92) for u in (-1.0, -0.45, 0.06)]
    door_b = (0.66, 1.04, 0.0, 0.85)
    front_b, side_b = _ashlar_block(m, 0.85, -0.47, 0.95, 1.65, 0.2, z2, holes_front=(door_b,), holes_left=tuple(wins_b), seed=74)
    for u in (-1.0, -0.45, 0.06):
        _window(m, side_b, u, 0.65, w=0.17, h=0.5, frame="stone", shutters=False, lit=True, arch=True)
    _buttresses(m, side_b, (-1.22, -0.72, -0.18, 0.3), 0.2, z2)
    _door(m, front_b, 0.85, w=0.3, h=0.56, z0=0.2, frame="cut_stone", planks=4, arch=True, step="stone")
    _wall_lantern(m, front_b, 1.1, 0.58)
    roof_b = _root(0.85, -0.47, z2, math.radians(90))
    tiled_gable(1.65, 0.95, 0.5, (0, 0, 0), m["slate"], style="slate", overhang=0.12, end_mat=m["cut_stone"], trim=m["team"], seed=74, parent=roof_b)
    # A clock in the gable over the door.
    clock = Wall("-y", -1.3)
    cylinder(0.11, 0.03, clock.pt(0.85, 1.28, 0.0), m["cut_stone"], verts=20, rot=(math.radians(90), 0, 0))
    cylinder(0.085, 0.03, clock.pt(0.85, 1.28, 0.012), m["marble"], verts=20, rot=(math.radians(90), 0, 0))
    clock.box(0.85, 1.31, 0.012, 0.07, 0.012, m["iron"], out=0.028, bevel=False)
    clock.box(0.875, 1.28, 0.05, 0.012, 0.012, m["iron"], out=0.028, bevel=False)
    for k in range(12):
        a = 2 * math.pi * k / 12
        clock.box(0.85 + 0.07 * math.cos(a), 1.28 + 0.07 * math.sin(a), 0.01, 0.01, 0.01, m["iron"], out=0.028, bevel=False)
    # A bell turret on the lecture range's ridge.
    for dx in (-0.06, 0.06):
        for dy in (-0.06, 0.06):
            box((0.03, 0.03, 0.22), (0.85 + dx, -1.0 + dy, z2 + 0.6), m["timber"])
    cylinder(0.04, 0.07, (0.85, -1.0, z2 + 0.62), m["gold"], verts=10, radius_top=0.02)
    tiled_hip(0.16, 0.16, 0.14, (0.85, -1.0, z2 + 0.71), m["slate"], style="slate", overhang=0.04, ridge=0.01, thickness=0.02, seed=75)

    # Observatory tower in the back corner, rising through the roofs.
    tx, ty, tr = 0.9, 0.88, 0.36
    _round_tower(m, tx, ty, tr, 0.2, 2.32, seed=76)
    for z in (1.0, 1.74):
        ring(tr + 0.01, 0.022, (tx, ty, z), m["cut_stone"], segments=28)
    for a, z in ((math.radians(200), 1.98), (math.radians(250), 1.98), (math.radians(225), 1.5)):
        _slit(m, tx, ty, tr, a, z, lit=True)
    cylinder(tr + 0.07, 0.1, (tx, ty, 2.36), m["cut_stone"], verts=24)
    for k in range(14):  # corbels
        a = 2 * math.pi * k / 14
        box((0.08, 0.05, 0.08), (tx + (tr + 0.02) * math.cos(a), ty + (tr + 0.02) * math.sin(a), 2.28), m["stone"], rot=(0, 0, a))
    for k in range(20):  # balustrade round the gallery
        a = 2 * math.pi * k / 20
        cylinder(0.014, 0.13, (tx + (tr + 0.04) * math.cos(a), ty + (tr + 0.04) * math.sin(a), 2.47), m["cut_stone"], verts=6)
    ring(tr + 0.04, 0.018, (tx, ty, 2.54), m["cut_stone"], segments=28)
    # Copper dome with an open slot and a brass telescope.
    cylinder(tr - 0.05, 0.12, (tx, ty, 2.47), m["cut_stone"], verts=24)
    dome = sphere(tr - 0.04, (tx, ty, 2.53), m["copper"], scale=(1, 1, 0.92), subdiv=3)
    for k in range(6):
        ring(tr - 0.04, 0.01, (tx, ty, 2.53), tint(m["copper"], 0.8), rot=(math.radians(90), 0, math.pi * k / 6 + 0.26), segments=28).scale = (1, 0.92, 1)
    az = math.radians(212)
    slot = _root(tx, ty, 2.53, az)
    for k in range(4):  # the open slot, from the crown down toward the telescope
        a = math.radians(10 + 18 * k)
        box((0.07, 0.11, 0.04), ((tr - 0.03) * math.sin(a), 0, (tr - 0.04) * 0.92 * math.cos(a)), m["window"], rot=(0, a, 0), parent=slot)
    brass = tint(m["gold"], 0.9, warm=0.05)
    tube = _root(0.12, 0, 0.18, 0.0)
    tube.parent = slot
    tube.rotation_euler = (0, math.radians(52), 0)
    cylinder(0.05, 0.62, (0, 0, 0.2), brass, verts=12, radius_top=0.065, parent=tube)
    cylinder(0.072, 0.05, (0, 0, 0.5), brass, verts=12, parent=tube)
    for dz in (-0.02, 0.22):
        ring(0.058, 0.01, (0, 0, dz), m["iron"], parent=tube, segments=12)
    sphere(0.035, (tx, ty, 2.88), m["gold"], subdiv=2)
    cylinder(0.008, 0.2, (tx, ty, 2.98), m["iron"], verts=6)

    # The quad: a sundial where the paths cross, a globe, benches with
    # books, lamp posts, shrubs; a low wall with gate piers at the front.
    _sundial(m, -0.55, -0.45)
    _globe(m, -1.05, 0.05)
    _bench(m, -0.12, -0.95, length=0.4, rot=math.radians(90))
    _book_stack(m, -0.12, -0.88, z=0.15, n=3, seed=2)
    _bench(m, -0.95, -0.05, length=0.4)
    _book_stack(m, -0.85, -0.05, z=0.15, n=2, seed=3)
    _lantern(m, -0.78, -0.78, post=0.6)
    _lantern(m, -0.3, -0.2, post=0.6)
    for (x, y) in ((-1.2, 0.22), (0.18, -1.2), (0.18, 0.2)):
        _potted_shrub(m, x, y, seed=int(10 * (x + y)))
    _low_wall(m, (-1.42, -1.42), (-0.75, -1.42), seed=1)
    _low_wall(m, (-0.35, -1.42), (0.35, -1.42), seed=2)
    _low_wall(m, (-1.42, -1.42), (-1.42, -0.65), seed=3)
    _low_wall(m, (-1.42, -0.25), (-1.42, 0.35), seed=4)
    for (x, y) in ((-0.75, -1.42), (-0.35, -1.42), (-1.42, -0.65), (-1.42, -0.25), (-1.42, -1.42)):
        _gate_pier(m, x, y)
    _flag(m, 1.32, -1.32, 0.0, pole=1.25)


def _capsa(m, x, y, n=5, seed=0):
    """A round scroll box with scrolls standing in it."""
    rng = random.Random(seed)
    cylinder(0.08, 0.16, (x, y, 0.08), m["leather"], verts=12)
    ring(0.082, 0.01, (x, y, 0.15), m["gold"], segments=14)
    ring(0.082, 0.01, (x, y, 0.03), m["gold"], segments=14)
    for k in range(n):
        a = 2 * math.pi * k / n + rng.uniform(-0.2, 0.2)
        r = 0.04 if k else 0.0
        h = rng.uniform(0.2, 0.26)
        cylinder(0.022, h, (x + r * math.cos(a), y + r * math.sin(a), h / 2 + 0.02), m["paper"], verts=8, rot=(rng.uniform(-0.12, 0.12), rng.uniform(-0.12, 0.12), 0))


def _balustrade(m, a, b, h=0.26, mat="marble"):
    """A low balustrade: a plinth, turned balusters and a handrail."""
    ax, ay = a
    bx, by = b
    ln = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    root = _root((ax + bx) / 2, (ay + by) / 2, 0.0, ang)
    box((ln, 0.12, 0.06), (0, 0, 0.03), m["stone"], parent=root)
    n = max(2, int(ln / 0.075))
    for k in range(n):
        u = -ln / 2 + (k + 0.5) * ln / n
        cylinder(0.022, h - 0.1, (u, 0, 0.06 + (h - 0.1) / 2), m[mat], verts=8, radius_top=0.014, parent=root)
    box((ln + 0.02, 0.1, 0.04), (0, 0, h - 0.02), m[mat], parent=root)


def university_mediterranean():
    """An academy: colonnaded stoas along the back of a paved court, a
    temple-fronted lecture hall down the side, an octagonal tower of the
    winds with sundials and a weathervane, an armillary sphere, scroll boxes,
    an olive tree, and a gateway in a marble balustrade."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=81)
    # The paved court.
    box((1.75, 1.75, 0.03), (-0.5, -0.5, 0.015), tint(m["stone"], 1.05))
    joint = tint(m["stone"], 0.78)
    for k in range(8):
        box((1.75, 0.012, 0.034), (-0.5, -1.35 + k * 0.24, 0.017), joint, bevel=False)
        box((0.012, 1.75, 0.034), (-1.35 + k * 0.24, -0.5, 0.017), joint, bevel=False)

    # The stoa along the back: a hall behind a colonnade.
    z0, z1 = 0.0, 1.12
    box((2.72, 0.92, 0.12), (0.0, 0.9, 0.06), m["marble"])
    door = (-0.8, -0.5, 0.0, 0.8)
    front_a, end_a = _med_walls(m, 0.0, 0.92, 2.6, 0.8, 0.12, z1, seed=81, holes_front=(door,), holes_left=((0.75, 1.05, 0.4, 0.85),))
    _door(m, front_a, -0.65, w=0.26, h=0.5, z0=0.12, frame="marble", planks=4, arch=True, step=None)
    _window(m, end_a, 0.9, 0.62, w=0.16, h=0.3, frame="marble", shutters=False, lit=True, arch=True)
    for u in (-1.08, -0.22):
        _scroll_rack(m, front_a, u, z0=0.12, w=0.3, h=0.46)
    tiled_hip(2.6, 0.8, 0.34, (0.0, 0.92, z1 + 0.02), m["roof_tile"], style="barrel", overhang=0.12, ridge=0.8, trim=m["team"], seed=81)
    cols_a = [-1.25, -0.92, -0.59, -0.26, 0.07]
    _columns(m, cols_a, 0.3, 0.88, z0=0.12, radius=0.055)
    _columns(m, [0.32], 0.3, 0.88, z0=0.12, radius=0.055)
    box((1.82, 0.26, 0.09), (-0.47, 0.36, 1.06), m["marble"])
    Wall("-y", 0.23).box(-0.47, 1.06, 1.82, 0.045, 0.02, m["team"], bevel=False)
    tiled_lean_to(1.82, 0.28, 0.1, (-0.47, 0.52, 1.24), m["roof_tile"], style="barrel", trim=m["marble"], seed=82)

    # The lecture hall down the side, its temple front facing the gate.
    box((0.92, 1.9, 0.12), (0.92, -0.45, 0.06), m["marble"])
    front_b, side_b = _med_walls(m, 0.92, -0.42, 0.8, 1.75, 0.12, z1, seed=83, holes_front=((0.77, 1.07, 0.0, 0.85),), holes_left=((-0.95, -0.7, 0.35, 0.9), (-0.25, 0.0, 0.35, 0.9)))
    _door(m, front_b, 0.92, w=0.28, h=0.56, z0=0.12, frame="marble", planks=4, arch=True, step=None)
    for u in (-0.82, -0.12):
        _window(m, side_b, u, 0.62, w=0.16, h=0.36, frame="marble", shutters=False, lit=True, arch=True)
    cols_b = [-1.2, -0.88, -0.56, -0.24, 0.0]
    for y in cols_b:
        _columns(m, [0.3], y, 0.88, z0=0.12, radius=0.055)
    box((0.26, 1.62, 0.09), (0.36, -0.5, 1.06), m["marble"])
    Wall("-x", 0.23).box(-0.5, 1.06, 1.62, 0.045, 0.02, m["team"], bevel=False)
    lean = _root(0.52, -0.5, 1.24, math.radians(-90))
    tiled_lean_to(1.62, 0.28, 0.1, (0, 0, 0), m["roof_tile"], style="barrel", trim=m["marble"], seed=84, parent=lean)
    # Temple front: a pediment over the door with a team frieze.
    roof_b = _root(0.92, -0.42, z1 + 0.02, math.radians(90))
    tiled_gable(1.75, 0.8, 0.3, (0, 0, 0), m["roof_tile"], style="barrel", overhang=0.1, end_mat=m["marble"], trim=m["marble"], seed=85, parent=roof_b)
    ped = Wall("-y", -1.3)
    ped.box(0.92, z1 - 0.05, 0.84, 0.07, 0.03, m["team"], out=0.0)
    _round_shield(m, ped, 0.92, z1 + 0.15, r=0.06, boss="gold")
    for s in (-1, 1):
        for k in range(3):
            sphere(0.022, ped.pt(0.92 + s * (0.1 + k * 0.055), z1 + 0.12 - k * 0.02, 0.02), m["olive"], scale=(1, 1.4, 0.8), subdiv=1)

    # Tower of the winds in the back corner: octagonal marble, a carved
    # frieze, sundial lines, a conical roof and a bronze triton vane.
    tx, ty = 0.9, 0.9
    box((0.82, 0.82, 0.12), (tx, ty, 0.06), m["stone"])
    cylinder(0.36, 2.35, (tx, ty, 0.12 + 1.175), m["marble"], verts=8, rot=(0, 0, math.pi / 8), smooth=False)
    for z in (0.8, 1.62):
        cylinder(0.375, 0.04, (tx, ty, z), m["stone"], verts=8, rot=(0, 0, math.pi / 8), smooth=False)
    cylinder(0.372, 0.16, (tx, ty, 2.26), m["team"], verts=8, rot=(0, 0, math.pi / 8), smooth=False)
    cylinder(0.4, 0.06, (tx, ty, 2.37), m["marble"], verts=8, rot=(0, 0, math.pi / 8), smooth=False)
    for k in range(8):  # a figure of a wind on each face, and sundial lines
        a = 2 * math.pi * k / 8 + math.pi / 8 + math.pi / 8
        fx, fy = tx + 0.36 * math.cos(a), ty + 0.36 * math.sin(a)
        f = _root(fx, fy, 2.26, a)
        box((0.02, 0.1, 0.11), (0.01, 0, 0), m["marble"], parent=f)
        sphere(0.025, (0.015, 0.04, 0.03), m["marble"], subdiv=1, parent=f)
        if k in (4, 5):
            s = _root(tx + 0.355 * math.cos(a), ty + 0.355 * math.sin(a), 1.98, a)
            for j in range(5):
                box((0.008, 0.008, 0.2), (0.006, 0, 0), m["iron"], rot=(math.radians(-40 + 20 * j), 0, 0), parent=s)
            box((0.06, 0.012, 0.012), (0.03, 0, 0.0), m["iron"], parent=s)
    _window(m, Wall("-x", tx - 0.33), ty, 1.4, w=0.1, h=0.24, frame="marble", shutters=False, lit=True, arch=True, sill=None, mullion=False)
    cylinder(0.42, 0.42, (tx, ty, 2.61), m["roof_tile"], verts=8, radius_top=0.03, rot=(0, 0, math.pi / 8), smooth=False)
    mb = MeshBuilder("hips")
    for k in range(8):  # hip ridges
        a = 2 * math.pi * k / 8 + math.pi / 8
        mb.tube([(tx + 0.42 * math.cos(a), ty + 0.42 * math.sin(a), 2.4), (tx, ty, 2.83)], 0.02, tint(m["roof_tile"], 0.8), sides=6)
    mb.finish()
    sphere(0.04, (tx, ty, 2.85), m["marble"], subdiv=1)
    bronze = tint(m["gold"], 0.65, warm=0.1)
    cylinder(0.008, 0.18, (tx, ty, 2.95), bronze, verts=6)
    sphere(0.04, (tx, ty, 3.06), bronze, scale=(1.5, 0.6, 0.8), subdiv=1)
    box((0.22, 0.012, 0.012), (tx + 0.02, ty, 3.1), bronze, rot=(0, math.radians(-25), 0))

    # The court: an armillary sphere on a column, a bowl sundial, scroll
    # boxes, benches, an olive and cypresses.
    cylinder(0.12, 0.06, (-0.55, -0.5, 0.06), m["stone"], verts=12)
    _columns(m, [-0.55], -0.5, 0.42, z0=0.06, radius=0.045)
    _armillary(m, -0.55, -0.5, 0.68, r=0.15, mat=bronze)
    box((0.2, 0.18, 0.22), (-1.05, -0.1, 0.11), m["marble"])
    sphere(0.085, (-1.05, -0.12, 0.22), tint(m["marble"], 0.7), scale=(1, 1, 0.6), subdiv=2)
    box((0.004, 0.09, 0.004), (-1.05, -0.12, 0.24), bronze, bevel=False)
    _capsa(m, -0.95, 0.12, seed=1)
    _capsa(m, -0.75, 0.15, n=4, seed=2)
    _capsa(m, 0.12, -0.95, seed=3)
    for (x, y, rot) in ((-0.15, -0.95, 90), (-0.95, -0.55, 0)):
        root = _root(x, y, 0.0, math.radians(rot))
        box((0.42, 0.13, 0.04), (0, 0, 0.16), m["marble"], parent=root)
        for dx in (-0.15, 0.15):
            box((0.08, 0.11, 0.14), (dx, 0, 0.07), m["marble"], parent=root)
    _olive_tree(m, -1.15, -1.12, s=0.9, seed=81)
    _amphora(m, 0.2, -1.2)
    _amphora(m, 0.34, -1.28, h=0.24)
    _cypress(m, 1.36, -1.38, h=0.95, seed=82)
    _cypress(m, -1.38, 1.36, h=1.05, seed=83)
    _potted_shrub(m, 0.15, 0.12, seed=84)
    # Balustrade and a propylon gate at the front.
    _balustrade(m, (-1.42, -1.42), (-0.78, -1.42))
    _balustrade(m, (-0.32, -1.42), (0.4, -1.42))
    _balustrade(m, (-1.42, -1.42), (-1.42, 0.38))
    _columns(m, [-0.74, -0.36], -1.42, 0.62, z0=0.0, radius=0.045)
    box((0.58, 0.16, 0.07), (-0.55, -1.42, 0.67), m["marble"])
    Wall("-y", -1.5).box(-0.55, 0.67, 0.58, 0.03, 0.01, m["team"], bevel=False)
    gate = _root(-0.55, -1.42, 0.71, math.radians(90))
    tiled_gable(0.16, 0.56, 0.12, (0, 0, 0), m["roof_tile"], style="barrel", overhang=0.04, thickness=0.03, end_mat=m["marble"], trim=m["marble"], seed=86, parent=gate)
    _brazier(m, -0.95, -1.25, h=0.34)
    _brazier(m, -0.15, -1.25, h=0.34)


def _bamboo_clump(m, x, y, n=9, h=0.9, seed=0):
    """A clump of bamboo: slender jointed canes with leafy tops."""
    rng = random.Random(seed)
    leaf = tint(m["leaf"], 0.9, warm=-0.05)
    for k in range(n):
        a, r = rng.uniform(0, 2 * math.pi), rng.uniform(0.0, 0.12)
        hh = h * rng.uniform(0.75, 1.1)
        px, py = x + r * math.cos(a), y + r * math.sin(a)
        lean = (rng.uniform(-0.12, 0.12), rng.uniform(-0.12, 0.12), 0)
        cylinder(0.016, hh, (px, py, hh / 2), m["bamboo"], verts=6, rot=lean)
        for j in range(1, 4):
            z = hh * j / 4
            ring(0.017, 0.004, (px + lean[1] * z, py - lean[0] * z, z), tint(m["bamboo"], 0.8), segments=8)
        top = sphere(0.08, (px + lean[1] * hh, py - lean[0] * hh, hh * 0.92), leaf, scale=(1.3, 1.0, 0.6), subdiv=2)
        lumpy(top, strength=0.025, size=0.04, seed=seed + k)


def _ding(m, x, y, s=1.0):
    """A bronze tripod censer on a stone base, smoke-blackened at the lip."""
    bronze = m["copper"]
    box((0.26 * s, 0.26 * s, 0.06 * s), (x, y, 0.03 * s), m["stone"])
    for a in (0.3, 2.4, 4.5):
        cylinder(0.018 * s, 0.14 * s, (x + 0.07 * s * math.cos(a), y + 0.07 * s * math.sin(a), 0.13 * s), bronze, verts=6, radius_top=0.024 * s)
    sphere(0.11 * s, (x, y, 0.25 * s), bronze, scale=(1, 1, 0.75), subdiv=2)
    ring(0.085 * s, 0.014 * s, (x, y, 0.32 * s), tint(bronze, 0.75), segments=16)
    cylinder(0.08 * s, 0.01 * s, (x, y, 0.315 * s), m["coal"], verts=14)
    for sd in (-1, 1):
        ring(0.03 * s, 0.009 * s, (x, y + sd * 0.07 * s, 0.37 * s), bronze, rot=(math.radians(90), 0, 0), segments=10)


def _plaque(m, wall, u, z, w=0.36, h=0.12, out=0.04):
    """A lacquered name board with gilt characters in a team frame."""
    wall.box(u, z, w + 0.04, h + 0.04, 0.02, m["team"], out=out)
    wall.box(u, z, w, h, 0.025, m["indigo"], out=out + 0.005)
    for k in range(3):
        uu = u - w / 3 + k * w / 3
        wall.box(uu, z, 0.05, 0.016, 0.01, m["gold"], out=out + 0.028, bevel=False)
        wall.box(uu, z, 0.014, 0.07, 0.01, m["gold"], out=out + 0.028, bevel=False)


def _paifang(m, x, y, w=0.62, h=0.78, rot=0.0):
    """A memorial gateway: two lacquered posts on stone drums, two cross
    beams with a name board between them and a small curved tiled roof."""
    root = _root(x, y, 0.0, rot)
    for s in (-1, 1):
        cylinder(0.065, 0.1, (s * w / 2, 0, 0.05), m["stone"], verts=10, parent=root)
        cylinder(0.04, h, (s * w / 2, 0, h / 2), m["lacquer"], verts=10, parent=root)
        for d in (-1, 1):  # stone braces
            box((0.03, 0.12, 0.18), (s * w / 2, d * 0.06, 0.1), m["stone"], rot=(d * 0.5, 0, 0), parent=root)
    box((w + 0.2, 0.07, 0.06), (0, 0, h * 0.68), m["lacquer"], parent=root)
    box((w + 0.12, 0.07, 0.06), (0, 0, h * 0.92), m["lacquer"], parent=root)
    box((w * 0.5, 0.05, h * 0.18), (0, 0, h * 0.8), m["team"], parent=root)
    box((w * 0.4, 0.055, h * 0.12), (0, 0, h * 0.8), m["indigo"], parent=root)
    for k in range(2):
        box((0.035, 0.06, 0.012), (-0.06 + k * 0.12, 0, h * 0.8), m["gold"], parent=root, bevel=False)
    tiled_pagoda(w + 0.1, 0.12, 0.12, (0, 0, h + 0.0), m["tile_dark"], overhang=0.1, flare=0.06, ridge=w * 0.4, sag=0.05, thickness=0.025, ornaments=True, seed=91, parent=root)
    return root


def university_asian():
    """An academy: a lecture hall and a library hall on stone platforms
    under curved roofs, round a gravel court with a lotus pond, a bronze
    censer, bamboo and a pine, entered through a memorial gateway. A brick
    observatory terrace in the back corner carries bronze instruments."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=91)
    gravel = paint("gravel", (0.78, 0.74, 0.64), (0.62, 0.58, 0.48), scale=30)
    box((1.75, 1.75, 0.025), (-0.5, -0.5, 0.012), gravel)
    for k in range(9):  # raked lines
        box((1.6, 0.01, 0.028), (-0.5, -1.3 + k * 0.1, 0.014), tint(gravel, 0.85), bevel=False)
    box((0.24, 1.7, 0.04), (-0.48, -0.5, 0.02), m["cut_stone"])  # the walk to the hall

    # Lecture hall along the back.
    _platform(m, -0.45, 0.9, 1.8, 0.95, 0.24, seed=91)
    for k in range(2):
        box((0.5 - k * 0.08, 0.2 - k * 0.08, 0.12), (-0.48, 0.36 + k * 0.06, 0.06 + k * 0.12), m["cut_stone"])
    front_a, left_a = _asian_walls(m, -0.45, 0.92, 1.56, 0.74, 0.24, 1.0, bays_front=3, bays_left=2, door_bay=1, lit=((True, 0), (True, 2), (False, 0)))
    tiled_pagoda(1.62, 0.8, 0.46, (-0.45, 0.92, 1.0), m["tile_dark"], overhang=0.3, flare=0.22, ridge=0.7, trim=m["team"], seed=91)
    _plaque(m, front_a, -0.48, 0.92, w=0.34, out=0.05)
    for x in (-1.15, 0.22):
        cylinder(0.004, 0.1, (x, 0.5, 0.95), m["iron"], verts=4)
        _paper_lantern(m, x, 0.5, 0.83)

    # Library hall down the side, its gable end on the court.
    _platform(m, 0.9, -0.45, 0.95, 1.8, 0.24, seed=92)
    front_b, left_b = _asian_walls(m, 0.92, -0.45, 0.74, 1.56, 0.24, 1.0, bays_front=1, bays_left=3, door_bay=0, lit=((False, 0), (False, 2)))
    roof_b = _root(0.92, -0.45, 1.0, math.radians(90))
    tiled_pagoda(1.62, 0.8, 0.46, (0, 0, 0), m["tile_dark"], overhang=0.3, flare=0.22, ridge=0.7, trim=m["team"], seed=92, parent=roof_b)
    _plaque(m, front_b, 0.92, 0.9, w=0.26, out=0.05)
    for k in range(2):
        box((0.36 - k * 0.06, 0.18 - k * 0.06, 0.12), (0.92, -1.42 + k * 0.05, 0.06 + k * 0.12), m["cut_stone"])

    # Observatory terrace of grey brick, crenellated, with an armillary
    # sphere on a dragon stand and a celestial globe in a cradle.
    tx, ty, half = 0.95, 0.95, 0.42
    brick = paint("grey_brick", (0.58, 0.56, 0.54), (0.42, 0.41, 0.4), scale=9)
    box((2 * half, 2 * half, 1.62), (tx, ty, 0.81), tint(brick, 0.7))
    for side in ("-x", "-y"):
        masonry(Wall(side, (tx if side == "-x" else ty) - half), (ty if side == "-x" else tx) - half, (ty if side == "-x" else tx) + half, 0.9, 1.56, brick, block=(0.16, 0.07), proud=0.008, gap=0.01, seed=93, shade=0.07)
    box((2 * half + 0.06, 2 * half + 0.06, 0.06), (tx, ty, 1.6), m["stone"])
    for k in range(6):
        for side in (-1, 1):
            u = -half + 0.07 + k * (2 * half - 0.14) / 5
            box((0.09, 0.06, 0.1), (tx + u, ty + side * half, 1.68), brick)
            box((0.06, 0.09, 0.1), (tx + side * half, ty + u, 1.68), brick)
    bronze = m["copper"]
    ax, ay = tx - 0.12, ty - 0.1
    for k in range(4):  # the stand's curving legs
        a = math.pi / 4 + k * math.pi / 2
        mb = MeshBuilder("dragon_leg")
        mb.tube([(ax + 0.16 * math.cos(a), ay + 0.16 * math.sin(a), 1.63), (ax + 0.12 * math.cos(a), ay + 0.12 * math.sin(a), 1.8), (ax + 0.05 * math.cos(a), ay + 0.05 * math.sin(a), 1.88)], 0.018, bronze, radius_end=0.012)
        mb.finish()
    ring(0.12, 0.014, (ax, ay, 1.7), bronze, segments=16)
    _armillary(m, ax, ay, 2.06, r=0.19, mat=bronze)
    gx, gy = tx + 0.2, ty + 0.18
    box((0.14, 0.04, 0.12), (gx, gy, 1.69), bronze)
    ring(0.11, 0.012, (gx, gy, 1.84), bronze, rot=(math.radians(90), 0, math.radians(30)), segments=20)
    sphere(0.1, (gx, gy, 1.84), paint("star_globe", (0.18, 0.22, 0.36), (0.1, 0.12, 0.22), scale=5), subdiv=3)
    for k in range(6):
        a = k * 1.1
        sphere(0.012, (gx + 0.095 * math.cos(a), gy + 0.095 * math.sin(a) * 0.5, 1.84 + 0.05 * math.sin(a * 2)), m["gold"], subdiv=1)

    # The court: a lotus pond, the censer, a reading table, a pine and
    # bamboo, stone lanterns.
    px, py = -0.95, -0.75
    cylinder(0.3, 0.05, (px, py, 0.025), m["cut_stone"], verts=24).scale = (1.0, 0.75, 1.0)
    cylinder(0.26, 0.052, (px, py, 0.027), m["water"], verts=24).scale = (1.0, 0.72, 1.0)
    for k, (dx, dy) in enumerate(((-0.1, 0.05), (0.08, -0.06), (0.12, 0.08), (-0.05, -0.1))):
        cylinder(0.045, 0.006, (px + dx, py + dy, 0.056), m["leaf"], verts=10)
        if k % 2 == 0:
            sphere(0.022, (px + dx, py + dy, 0.075), paint("lotus", (0.96, 0.7, 0.78), (0.8, 0.48, 0.58), scale=8), scale=(1, 1, 0.8), subdiv=1)
    _ding(m, -0.48, -0.3, s=1.1)
    box((0.32, 0.22, 0.04), (-1.0, -0.05, 0.26), m["stone"])
    box((0.08, 0.08, 0.24), (-1.0, -0.05, 0.12), m["stone"])
    for dx in (-0.22, 0.22):
        cylinder(0.06, 0.16, (-1.0 + dx, -0.05, 0.08), m["stone"], verts=10)
    box((0.07, 0.05, 0.02), (-1.08, -0.08, 0.29), m["coal"])
    cylinder(0.02, 0.18, (-0.95, -0.02, 0.3), m["paper"], verts=8, rot=(0, math.radians(90), 0.3))
    _book_stack(m, -0.92, -0.1, z=0.28, n=2, seed=9)
    _pine(m, -1.15, 0.2, s=1.1, seed=91)
    _bamboo_clump(m, 0.15, -1.15, seed=92)
    _stone_lantern(m, -0.75, -1.15, s=0.9)
    _stone_lantern(m, -0.2, -1.15, s=0.9)
    # Low white walls with dark tile caps, and the gateway.
    for a, b in (((-1.42, -1.42), (-0.82, -1.42)), ((-0.14, -1.42), (0.42, -1.42)), ((-1.42, -1.42), (-1.42, 0.42))):
        ln = math.hypot(b[0] - a[0], b[1] - a[1])
        ang = math.atan2(b[1] - a[1], b[0] - a[0])
        root = _root((a[0] + b[0]) / 2, (a[1] + b[1]) / 2, 0.0, ang)
        box((ln, 0.1, 0.26), (0, 0, 0.13), m["plaster"], parent=root)
        box((ln + 0.02, 0.12, 0.04), (0, 0, 0.03), m["stone"], parent=root)
        tiled_gable(ln, 0.1, 0.05, (0, 0, 0.26), m["tile_dark"], style="pagoda", overhang=0.04, thickness=0.02, seed=94, parent=root)
    _paifang(m, -0.48, -1.42, w=0.6, h=0.82)
    _nobori(m, -0.9, -1.3, 1.2)
    _nobori(m, -0.06, -1.3, 1.2)


# Dockyards -------------------------------------------------------------------
#
# A shipyard on a coast, three tiles square on land with the water toward +X.
# A boat shed, timber and rope fill the land; a slipway with a hull being
# built and a jetty run out over the water to about x = 3.2, standing on piles
# that go down to the water line (the game draws the water). The game shows
# it in four turns (see `rotated`), so every side carries detail.


def rotated(builder, degrees):
    """Build a model, then turn all of it about Z by `degrees`."""
    builder()
    turn = empty("turn")
    for obj in list(bpy.context.scene.objects):
        if obj is turn or obj.parent is not None or obj.type in ("CAMERA", "LIGHT"):
            continue
        obj.parent = turn
    turn.rotation_euler = (0, 0, math.radians(degrees))


def portrait_water(x0=None):
    """Water for portraits: everywhere, or beyond x = x0 (over the grass)."""
    mat = paint("portrait_water", (0.26, 0.47, 0.58), (0.15, 0.32, 0.44), scale=3, roughness=0.2)
    if x0 is None:
        return cylinder(40.0, 0.01, (0, 0, -0.006), mat, verts=48, smooth=False)
    return box((40.0, 80.0, 0.004), (x0 + 20.0, 0, -0.002), mat, bevel=False)


def _hull_frame(m, bm, hull, parent, planked=0.42, frames_every=0.17, ribbands=(0.15, 0.45), half_strake=True):
    """A hull on the stocks: keel, stem and sternpost, frames standing bare
    above the lower planking, and ribbands tying the frames together. Built
    on the `hull`'s station shapes (its Z = 0 is the keel)."""
    mb = MeshBuilder("hull_frame")
    wood, fresh = m["timber"], tint(m["wood"], 1.25, warm=0.05)
    planks = [fresh, tint(fresh, 0.92), tint(fresh, 1.06)]
    x_a, x_b = hull.stations[0][0], hull.stations[-1][0]
    mb.box(((x_a + x_b) / 2, 0, 0.03), (x_b - x_a - 0.1, 0.07, 0.07), wood)  # keel
    for st_group, sgn in ((hull.stations[-6:], 1), (list(reversed(hull.stations[:6])), -1)):
        pts = [(st[0], 0.0, max(st[3], 0.02)) for st in st_group]
        pts.append((st_group[-1][0] + sgn * 0.03, 0.0, st_group[-1][4] + 0.08))
        mb.tube(pts, 0.03, wood, sides=6)
    x = x_a + 0.2
    while x < x_b - 0.2:
        st = min(hull.stations, key=lambda s: abs(s[0] - x))
        for sgn in (1, -1):
            pts = [(x, sgn * hull._out(st, k / 6)[0], hull._out(st, k / 6)[1]) for k in range(7)]
            pts.append((x, 0.0, 0.02))
            mb.tube(pts, 0.016, wood, sides=5)
        x += frames_every
    strakes = 5
    for j in range(strakes):
        s0, s1 = j / strakes + 0.01, (j + 1) / strakes - 0.01
        if s1 < 1.0 - planked and not (half_strake and s1 >= 1.0 - planked - 1.0 / strakes):
            continue
        partial = s1 < 1.0 - planked

        def edge(st, s0=s0, s1=s1):
            yt, zt = hull._out(st, s0)
            yb, zb = hull._out(st, s1)
            return [(yt + 0.012, zt), (yb + 0.016, zb), (yb + 0.004, zb), (yt + 0.004, zt)]

        sts = [st for st in hull.stations if not partial or st[0] < (x_a + x_b) / 2]
        hull._band(mb, planks[j % 3], edge, sts)
    for s in ribbands:
        def edge(st, s=s):
            y, z = hull._out(st, s)
            return [(y + 0.012, z + 0.018), (y + 0.012, z - 0.018), (y + 0.034, z - 0.018), (y + 0.034, z + 0.018)]

        hull._band(mb, m["wood"], edge, hull.stations[2:-2])
    return mb.finish(parent=parent)


def _pile(m, x, y, top, r=0.045, mat="timber"):
    """A timber pile from the water line up to `top`, with a cap."""
    cylinder(r, top, (x, y, top / 2), m[mat], verts=8)
    cylinder(r * 1.05, 0.03, (x, y, 0.04), tint(m[mat], 0.6), verts=8)  # wet foot


def _jetty(m, x0, x1, y, w=0.42, z=0.22, seed=0, post="timber"):
    """A plank jetty on piles from x0 to x1 along X, centred on y."""
    rng = random.Random(seed)
    boards = variants(m["wood"], 0.1)
    n = int((x1 - x0) / 0.085)
    for k in range(n):
        x = x0 + (k + 0.5) * (x1 - x0) / n
        box((0.075, w + rng.uniform(-0.02, 0.02), 0.024), (x, y + rng.uniform(-0.01, 0.01), z), rng.choice(boards), rot=(0, 0, rng.uniform(-0.03, 0.03)))
    for dy in (-w / 2 + 0.04, w / 2 - 0.04):
        box((x1 - x0, 0.05, 0.06), ((x0 + x1) / 2, y + dy, z - 0.04), m[post])
    k = 0
    x = x0 + 0.12
    while x <= x1:
        for dy in (-w / 2 + 0.02, w / 2 - 0.02):
            _pile(m, x, y + dy, z - 0.01, mat=post)
        if k % 2 == 0:
            box((0.04, w, 0.04), (x, y, z * 0.45), m[post], rot=(0.5 * (1 if k % 4 else -1), 0, 0))
        x += 0.42
        k += 1
    return x1


def _bollard(m, x, y, z=0.0):
    cylinder(0.04, 0.12, (x, y, z + 0.06), m["timber"], verts=10)
    cylinder(0.05, 0.02, (x, y, z + 0.12), m["timber"], verts=10)
    ring(0.042, 0.012, (x, y, z + 0.08), m["rope"], segments=10)


def _rope_coil(m, x, y, z=0.0, r=0.07):
    for k in range(3):
        ring(r * (1 - 0.2 * k), 0.014, (x, y, z + 0.012 + k * 0.018), m["rope"], segments=14)


def _anchor(m, x, y, rot=0.0):
    """An iron anchor leaning on its stock."""
    root = _root(x, y, 0.0, rot)
    root.rotation_euler = (0.35, 0, rot)
    box((0.03, 0.03, 0.5), (0, 0, 0.27), m["iron"], parent=root)
    ring(0.04, 0.01, (0, 0, 0.54), m["iron"], rot=(math.radians(90), 0, 0), parent=root, segments=10)
    box((0.03, 0.3, 0.03), (0, 0, 0.45), m["wood"], parent=root)
    mb = MeshBuilder("flukes")
    mb.tube([(0, -0.16, 0.12), (0, -0.12, 0.04), (0, 0, 0.02), (0, 0.12, 0.04), (0, 0.16, 0.12)], 0.016, m["iron"], sides=5)
    mb.finish(parent=root)


def _tar_pot(m, x, y):
    """A tar cauldron on a tripod over a small fire."""
    glow, hot = _glow()
    for a in (0.3, 2.4, 4.5):
        box((0.02, 0.02, 0.42), (x + 0.09 * math.cos(a), y + 0.09 * math.sin(a), 0.2), m["iron"], rot=(0.25 * math.sin(a), -0.25 * math.cos(a), 0))
    cylinder(0.003, 0.1, (x, y, 0.33), m["iron"], verts=4)
    sphere(0.09, (x, y, 0.22), m["iron"], scale=(1, 1, 0.8), subdiv=2)
    cylinder(0.075, 0.01, (x, y, 0.27), m["coal"], verts=12)
    for k in range(4):
        a = k * 1.6
        box((0.12, 0.03, 0.03), (x + 0.04 * math.cos(a), y + 0.04 * math.sin(a), 0.02), m["bark"], rot=(0, 0, a))
    sphere(0.05, (x, y, 0.05), glow, scale=(1.2, 1.2, 0.7), subdiv=1)
    sphere(0.025, (x, y, 0.08), hot, subdiv=1)


def _jib_crane(m, x, y, rot=0.0, h=1.2, post="timber"):
    """A timber jib crane on the quay: a braced post, a jib, a rope and a
    hook with a timber hanging from it, and a winch drum."""
    root = _root(x, y, 0.0, rot)
    box((0.3, 0.3, 0.06), (0, 0, 0.03), m["stone"], parent=root)
    cylinder(0.05, h, (0, 0, h / 2), m[post], verts=10, parent=root)
    for a in (0, math.pi / 2, math.pi, 3 * math.pi / 2):
        box((0.035, 0.035, 0.32), (0.08 * math.cos(a), 0.08 * math.sin(a), 0.14), m[post], rot=(0.5 * math.sin(a), -0.5 * math.cos(a), 0), parent=root)
    jib = MeshBuilder("jib")
    jib.tube([(0, 0, h - 0.05), (0.6, 0, h + 0.12)], 0.035, m[post], sides=6)
    jib.tube([(0, 0, h * 0.65), (0.5, 0, h + 0.08)], 0.025, m[post], sides=6)
    jib.finish(parent=root)
    cylinder(0.006, h * 0.6, (0.6, 0, h + 0.12 - h * 0.3), m["rope"], verts=4, parent=root)
    box((0.02, 0.02, 0.06), (0.6, 0, h * 0.5 + 0.08), m["iron"], parent=root)
    cylinder(0.04, 0.42, (0.6, 0, h * 0.5), m["bark"], verts=8, rot=(math.radians(90), 0, 0), parent=root)
    ring(0.042, 0.008, (0.6, 0, h * 0.5), m["rope"], rot=(math.radians(90), 0, 0), parent=root, segments=10)
    cylinder(0.06, 0.2, (-0.12, 0, 0.3), m["wood"], verts=10, rot=(math.radians(90), 0, 0), parent=root)
    for s in (-1, 1):
        box((0.12, 0.02, 0.02), (-0.18, s * 0.11, 0.3), m[post], parent=root)
    return root


def _shed_walls(x, y, w, d):
    """The four wall faces of a boat shed, and the span of each, for
    detailing all round (the dockyard is shown turned four ways)."""
    walls = {"-x": Wall("-x", x - w / 2), "+x": Wall("+x", x + w / 2), "-y": Wall("-y", y - d / 2), "+y": Wall("+y", y + d / 2)}
    spans = {"-x": (y - d / 2, y + d / 2), "+x": (y - d / 2, y + d / 2), "-y": (x - w / 2, x + w / 2), "+y": (x - w / 2, x + w / 2)}
    return walls, spans


def _dockyard_common(m, culture, shed):
    """The parts every culture shares: the quay, the slipway with its hull,
    the jetty with a moored boat, the timber yard and the crane. `shed`
    builds the culture's boat shed."""
    bm = boat_mats(m)
    seed = {"european": 101, "mediterranean": 111, "asian": 121}[culture]
    post = "timber"
    dirt_patch(1.5, 1.5, seed=seed)
    # Quay: a bulkhead of piles along the shore with a capping beam.
    for k in range(30):
        y = -1.48 + k * 0.102
        cylinder(0.05, 0.12, (1.47, y, 0.06), tint(m["timber"], 0.9 + 0.08 * (k % 3)), verts=8)
    box((0.1, 3.0, 0.05), (1.45, 0.0, 0.12), m["timber"])
    if culture == "mediterranean":
        box((0.14, 3.0, 0.08), (1.43, 0.0, 0.17), m["cut_stone"])
    for y in (-0.75, 0.0, 1.25):
        _bollard(m, 1.33, y, 0.0)

    # Slipway: ways on sleepers from the shed down into the water, then on
    # piles; the hull on the stocks, shored up on both sides.
    sy = 0.5
    x0, x1 = -0.35, 3.12
    for k in range(int((x1 - x0) / 0.22) + 1):
        x = x0 + k * 0.22
        z = 0.06 - 0.035 * (x - x0) / (x1 - x0)
        box((0.07, 0.62, 0.04), (x, sy, z), tint(m["timber"], 0.85), rot=(0, 0, 0.03 * ((k % 3) - 1)))
        if x > 1.5:
            for dy in (-0.25, 0.25):
                _pile(m, x, sy + dy, z - 0.02, r=0.035)
    for dy in (-0.17, 0.17):
        box((x1 - x0, 0.06, 0.05), ((x0 + x1) / 2, sy + dy, 0.075), m["wood"], rot=(0, math.atan2(0.035, x1 - x0), 0))
    hull = Hull(2.25, 0.66, 0.42, rise=(0.12, 0.16), rake=(0.72, 0.68), transom=0.0, x0=0.0, n=24)
    stocks = _root(1.55, sy, 0.14, 0.0)
    stocks.rotation_euler = (0, math.atan2(0.035, x1 - x0), 0)
    _hull_frame(m, bm, hull, stocks)
    for x in (-0.8, -0.35, 0.1, 0.55, 0.95):
        box((0.12, 0.2, 0.1), (x, 0, -0.05), m["timber"], parent=stocks)
    for x in (-0.55, 0.35):
        for sgn in (1, -1):
            shore = rod(0.018, m["wood"], parent=stocks)
            st = min(hull.stations, key=lambda s: abs(s[0] - x))
            yb, zb = hull._out(st, 0.55)
            stretch(shore, (x, sgn * (yb + 0.28), -0.12), (x, sgn * (yb + 0.01), zb))
    # Planks waiting by the hull, an adze left on them.
    _planks(m, 1.0, -0.12, levels=3, length=0.75)

    # The jetty, a ladder, a lamp at its head, and a moored boat.
    jy = -1.2
    _jetty(m, 1.36, 3.2, jy, seed=seed, post=post)
    for x in (1.9, 2.7, 3.12):
        _bollard(m, x, jy + 0.14, 0.21)
    lad = _root(3.05, jy - 0.22, 0.0, 0.0)
    for dx in (-0.07, 0.07):
        box((0.025, 0.025, 0.24), (dx, 0, 0.12), m["timber"], parent=lad)
    for k in range(3):
        box((0.16, 0.02, 0.02), (0, 0, 0.05 + k * 0.07), m["timber"], parent=lad)
    _lantern(m, 3.12, jy - 0.14, z=0.22, post=0.55)
    cylinder(0.02, 0.9, (3.12, jy + 0.16, 0.22 + 0.45), m["wood"], verts=8)  # a team pennant at the jetty head
    sphere(0.03, (3.12, jy + 0.16, 1.13), m["gold"], subdiv=1)
    box((0.03, 0.28, 0.17), (3.12, jy + 0.3, 1.0), m["team"])
    box((0.03, 0.12, 0.12), (3.12, jy + 0.44, 1.0), m["team"], rot=(math.radians(45), 0, 0))
    _rope_coil(m, 2.3, jy - 0.08, z=0.235)
    _crate(m, 1.75, jy - 0.05, s=0.16, rot=0.2, z=0.235)
    boat = _root(2.4, -0.58, 0.0, math.radians(180))
    small = Hull(1.15, 0.46, 0.17, rise=(0.05, 0.07), transom=0.4, rake=(0.86, 0.8), deck=(0.1, 0.14))
    small.build(m, bm, parent=boat, rail=m["team"], ribs=(-0.2, 0.0, 0.2), foam=False)
    for x in (-0.15, 0.2):
        w = small.inner_half(x, 0.12) * 2 + 0.01
        box((0.08, w, 0.02), (x, 0, 0.12), bm["deck"], parent=boat)
    for s in (-1, 1):
        cylinder(0.012, 0.75, (0.0, s * 0.06, 0.15), m["wood"], verts=6, rot=(0, math.radians(90), s * 0.05), parent=boat)
    stretch(rod(0.006, m["rope"]), (2.9, -0.6, 0.18), (2.7, jy + 0.14, 0.3))  # mooring line

    # The timber yard on the land side away from the shed.
    _log_stack(m, -0.3, -1.05, rows=(3, 2, 1), length=0.8, r=0.09, rot=math.pi / 2)
    _log_stack(m, 0.35, -1.05, rows=(2, 1), length=0.7, r=0.08, rot=math.pi / 2)
    _planks(m, -1.05, -1.1, levels=4, length=0.7)
    _sawhorse(m, 0.75, -0.55)
    _wood_chips(m, 0.75, -0.55, seed=seed)
    _tar_pot(m, -1.05, -0.45)
    _rope_coil(m, 1.18, -1.32)
    _rope_coil(m, 1.18, -1.1, r=0.06)
    _anchor(m, -1.3, -1.25, rot=math.radians(45))
    _jib_crane(m, 1.2, 0.0, rot=math.radians(0), post=post)
    shed(m, seed)
    return bm


def dockyard():
    """A European shipyard: a timber boat shed with a tall shingled gable
    and big doors open on the slipway, a hull on the stocks, a jetty with a
    moored boat, a timber yard, a tar pot and a crane."""
    m = BM()

    def shed(m, seed):
        x, y, w, d, z1 = -0.8, 0.55, 1.2, 1.25, 0.95
        box((w + 0.08, d + 0.08, 0.12), (x, y, 0.06), tint(m["stone"], 0.72))
        box((w, d, z1), (x, y, z1 / 2 + 0.1), m["wood"])
        walls, spans = _shed_walls(x, y, w, d)
        for side, wall in walls.items():
            a, b = spans[side]
            n = int((b - a) / 0.12)
            for k in range(n + 1):  # board and batten
                wall.box(a + (b - a) * k / n, 0.1 + z1 / 2, 0.028, z1, 0.014, m["timber"], bevel=False)
            wall.box((a + b) / 2, 0.14, b - a + 0.04, 0.06, 0.04, m["timber"])
            wall.box((a + b) / 2, z1 + 0.07, b - a + 0.06, 0.06, 0.045, m["timber"])
        for side in ("-y", "+y"):
            for u in (x - 0.3, x + 0.3):
                _window(m, walls[side], u, 0.6, w=0.16, h=0.2, sill="timber", lit=(side == "-y" and u < x))
        # Big doors standing open on the slipway gable (+X), a loft door
        # with a hoist beam on the far gable (-X).
        dw = walls["+x"]
        dw.box(y, 0.5, 0.62, 0.8, 0.02, m["window"], out=-0.004, bevel=False)
        for s in (-1, 1):
            leaf = _root(x + w / 2 + 0.16, y + s * 0.47, 0.1, 0.0)
            leaf.rotation_euler = (0, 0, s * math.radians(70))
            box((0.32, 0.03, 0.78), (0, 0, 0.39), m["door"], parent=leaf)
            for zz in (0.15, 0.62):
                box((0.3, 0.035, 0.03), (0, 0, zz), m["iron"], parent=leaf)
        _wall_banner(m, walls["-x"], y, 1.0, w=0.22, h=0.46)
        _door(m, walls["-x"], y + 0.35, w=0.24, h=0.45, z0=0.1, planks=3, step=None)
        _wall_lantern(m, walls["-y"], x + 0.0, 0.6)
        roof = _root(x, y, z1 + 0.1, 0.0)
        tiled_gable(w, d, 0.62, (0, 0, 0), m["wood"], style="shingle", overhang=0.13, end_mat=m["wood"], trim=m["team"], seed=seed, parent=roof)
        for gx, side in ((x - w / 2, "-x"), (x + w / 2, "+x")):
            gw = Wall(side, gx)
            for k in range(5):
                gw.box(y - 0.32 + k * 0.16, z1 + 0.3, 0.028, 0.42 - abs(k - 2) * 0.13, 0.014, m["timber"], bevel=False)
        lw = walls["-x"]
        lw.box(y - 0.25, z1 + 0.28, 0.18, 0.2, 0.02, m["window"], out=-0.005, bevel=False)
        lw.box(y - 0.25, z1 + 0.42, 0.3, 0.04, 0.04, m["timber"])
        box((0.3, 0.05, 0.05), (x - w / 2 - 0.14, y - 0.25, z1 + 0.55), m["timber"])
        cylinder(0.005, 0.42, (x - w / 2 - 0.27, y - 0.25, z1 + 0.34), m["rope"], verts=4)
        _flag(m, x + w / 2 + 0.05, y - d / 2 - 0.05, 0.0, pole=1.6)
        _barrel(m, x + 0.75, y + 0.55)
        _barrel(m, x + 0.9, y + 0.62, r=0.075, h=0.2)
        _barrel(m, x - 0.45, y - d / 2 - 0.15, lying=True, rot=0.2)
        _crate(m, x - 0.68, y + 0.1, rot=0.3)
        _woodpile(m, x - 0.1, y + d / 2 + 0.17, length=0.6, rows=3, seed=seed)

    _dockyard_common(m, "european", shed)


def dockyard_mediterranean():
    """A Mediterranean shipyard: a ship shed of marble columns under a
    long barrel-tiled roof with a team frieze, open toward the slipway,
    amphorae and a brazier beside the shared quay, hull and jetty."""
    m = BM()

    def shed(m, seed):
        x, y, w, d = -0.8, 0.55, 1.2, 1.25
        z0, h = 0.12, 0.82
        box((w + 0.12, d + 0.12, z0), (x, y, z0 / 2), m["marble"])
        for wall, a, b in ((Wall("-y", y - d / 2 - 0.06), x - w / 2 - 0.06, x + w / 2 + 0.06), (Wall("+y", y + d / 2 + 0.06), x - w / 2 - 0.06, x + w / 2 + 0.06), (Wall("-x", x - w / 2 - 0.06), y - d / 2 - 0.06, y + d / 2 + 0.06)):
            masonry(wall, a, b, 0.0, z0, m["stone"], block=(0.3, 0.06), seed=seed)
        # Back wall in coursed marble with a door and a team banner.
        back, _ = _med_walls(m, x - w / 2 + 0.08, y, 0.16, d - 0.1, z0, z0 + h + 0.05, seed=seed, courses=False)
        bw = Wall("-x", x - w / 2)
        masonry(bw, y - d / 2 + 0.05, y + d / 2 - 0.05, z0 + 0.12, z0 + h, m["marble"], block=(0.3, 0.12), proud=0.008, gap=0.01, holes=((y + 0.1, y + 0.4, 0.0, 0.7),), seed=seed, shade=0.04)
        _door(m, bw, y + 0.25, w=0.24, h=0.5, z0=z0, frame="marble", planks=3, arch=True, step=None)
        _wall_banner(m, bw, y - 0.28, z0 + h - 0.05, w=0.2, h=0.46)
        # Colonnades down both sides, an entablature with a team frieze.
        xs = [x - w / 2 + 0.26 + k * (w - 0.3) / 3 for k in range(4)]
        for sy in (-1, 1):
            _columns(m, xs, y + sy * (d / 2 - 0.06), h, z0=z0, radius=0.055)
        top = z0 + h + 0.01
        box((w + 0.04, d + 0.04, 0.1), (x, y, top + 0.05), m["marble"])
        for side, plane in (("-y", y - d / 2 - 0.021), ("+y", y + d / 2 + 0.021)):
            Wall(side, plane).box(x, top + 0.05, w, 0.07, 0.014, m["team"], bevel=False)
        for side, plane in (("-x", x - w / 2 - 0.021), ("+x", x + w / 2 + 0.021)):
            Wall(side, plane).box(y, top + 0.05, d, 0.07, 0.014, m["team"], bevel=False)
        tiled_gable(w + 0.04, d + 0.04, 0.4, (x, y, top + 0.1), m["roof_tile"], style="barrel", overhang=0.1, end_mat=m["marble"], trim=m["team"], seed=seed)
        _round_shield(m, Wall("+x", x + w / 2 + 0.02), y, top + 0.28, r=0.08, boss="gold")
        # Oars and a spare mast stored inside, amphorae, a brazier.
        for k in range(4):
            cylinder(0.014, 0.95, (x - 0.05, y - 0.35 + k * 0.05, z0 + 0.03 + 0.03 * (k % 2)), m["wood"], verts=6, rot=(0, math.radians(90), 0))
        cylinder(0.035, 1.0, (x, y + 0.4, z0 + 0.04), m["wood"], verts=8, rot=(0, math.radians(90), 0))
        for k, (ax, ay) in enumerate(((x + 0.75, y + 0.5), (x + 0.9, y + 0.6), (x + 0.82, y + 0.72), (x - 0.4, y - d / 2 - 0.2))):
            _amphora(m, ax, ay, h=0.28 - 0.03 * (k % 2))
        _brazier(m, x + 0.45, y - d / 2 - 0.2, h=0.36)
        _crate(m, x - 0.7, y - 0.1, rot=0.3)
        _cypress(m, x - 0.62, y + d / 2 + 0.2, h=0.95, seed=seed)

    _dockyard_common(m, "mediterranean", shed)


def dockyard_asian():
    """An East Asian shipyard: a lacquered timber shed on a stone base
    under a curved tiled roof, lattice screens, lanterns at the eaves, rice
    bales and bamboo beside the shared quay, hull and jetty."""
    m = BM()

    def shed(m, seed):
        x, y, w, d = -0.8, 0.55, 1.2, 1.25
        _platform(m, x, y, w + 0.12, d + 0.12, 0.14, seed=seed)
        z0, z1 = 0.14, 0.92
        # Lattice screens on the back end and one side, posts all round.
        for side, plane, a, b in (("-x", x - w / 2 + 0.02, y - d / 2, y + d / 2), ("+y", y + d / 2 - 0.02, x - w / 2, x + w / 2)):
            wall = Wall(side, plane)
            box((0.04, d, z1 - z0) if side == "-x" else (w, 0.04, z1 - z0), (plane, y, (z0 + z1) / 2) if side == "-x" else (x, plane, (z0 + z1) / 2), m["paper"])
            bays = 3
            for k in range(bays):
                ua, ub = a + (b - a) * k / bays + 0.04, a + (b - a) * (k + 1) / bays - 0.04
                _shoji(m, wall, ua, ub, z0 + 0.1, z1 - 0.12, cols=3, rows=4, lit=(k == 1 and side == "-x"))
                wall.box((ua + ub) / 2, z0 + 0.05, ub - ua, 0.09, 0.02, m["wood"], bevel=False)
        for px in (x - w / 2, x - w / 6, x + w / 6, x + w / 2):
            for py in (y - d / 2, y + d / 2):
                cylinder(0.045, z1 - z0, (px, py, (z0 + z1) / 2), m["lacquer"], verts=10)
                box((0.1, 0.1, 0.05), (px, py, z1 - 0.02), m["wood"])
        cylinder(0.045, z1 - z0, (x - w / 2, y, (z0 + z1) / 2), m["lacquer"], verts=10)
        for py in (y - d / 2, y + d / 2):
            box((w + 0.1, 0.06, 0.06), (x, py, z1), m["lacquer"])
        for px in (x - w / 2, x + w / 2):
            box((0.06, d + 0.1, 0.06), (px, y, z1), m["lacquer"])
        _railing(m, (x - w / 2, y - d / 2), (x + w / 2 - 0.3, y - d / 2), z=z0)
        tiled_pagoda(w + 0.05, d + 0.05, 0.5, (x, y, z1 + 0.03), m["tile_dark"], overhang=0.28, flare=0.2, ridge=0.55, trim=m["team"], seed=seed)
        for (lx, ly) in ((x + w / 2 + 0.05, y - d / 2 - 0.05), (x - w / 2 - 0.05, y - d / 2 - 0.05), (x + w / 2 + 0.05, y + d / 2 + 0.05)):
            cylinder(0.004, 0.12, (lx, ly, z1 - 0.02), m["iron"], verts=4)
            _paper_lantern(m, lx, ly, z1 - 0.14)
        # Bamboo poles stored inside, rice bales, baskets, a banner.
        for k in range(5):
            cylinder(0.018, 1.0, (x - 0.05, y - 0.3 + k * 0.045, z0 + 0.02 + 0.02 * (k % 2)), m["bamboo"], verts=6, rot=(0, math.radians(90), 0))
        _rice_bales(m, x + 0.82, y + 0.6, rot=0.3)
        _baskets(m, x - 0.45, y - d / 2 - 0.25, fill="wood", n=2)
        _stone_lantern(m, x + 0.5, y - d / 2 - 0.22, s=0.8)
        _nobori(m, x + w / 2 + 0.12, y - d / 2 - 0.15, 1.4)
        _bamboo_fence(m, (x - w / 2 - 0.12, y - 0.4), (x - w / 2 - 0.12, y + d / 2 + 0.05), h=0.26)

    _dockyard_common(m, "asian", shed)



# Oil -------------------------------------------------------------------------


def _oil_mats(m):
    """Crude, wet and glossy; the black stain it leaves; tarred timber;
    riveted plate."""
    return {
        "crude": paint("crude", (0.035, 0.035, 0.04), (0.01, 0.012, 0.016), scale=4, roughness=0.08, metallic=0.1),
        "stain": paint("oil_stain", (0.12, 0.11, 0.1), (0.05, 0.05, 0.05), scale=5, roughness=0.5),
        "tarred": paint("tarred", (0.22, 0.17, 0.12), (0.12, 0.09, 0.07), scale=10),
        "plate": paint("plate", (0.38, 0.36, 0.34), (0.24, 0.23, 0.22), scale=6, roughness=0.45, metallic=0.45),
        "rust": paint("rust", (0.52, 0.28, 0.16), (0.34, 0.16, 0.09), scale=7, roughness=0.7),
    }


def _crude_pool(o, x, y, r, seed=0, squash=0.7, z=0.0, halo=True):
    """A puddle of crude: a flat glossy lens with a lumpy rim, a few bubbles
    and a dull ring where it has soaked into the ground (or the planks, at
    height `z`). Without `halo`, no ring: for pools on ground that is
    already soaked."""
    if halo:
        stain = cylinder(r * 1.35, 0.008, (x, y, z + 0.003), o["stain"], verts=28, smooth=False)
        stain.scale = (1.0, squash * 1.05, 1.0)
        lumpy(stain, strength=0.04, size=0.2, seed=seed)
    pool = sphere(r, (x, y, z + 0.004), o["crude"], scale=(1.0, squash, 0.05), subdiv=3)
    lumpy(pool, strength=0.015, size=0.12, seed=seed + 1)
    rng = random.Random(seed)
    for _ in range(4):
        a, d = rng.uniform(0, 2 * math.pi), rng.uniform(0.1, 0.6) * r
        b = rng.uniform(0.012, 0.03)
        sphere(b, (x + d * math.cos(a), y + d * math.sin(a) * squash, z + 0.012), o["crude"], scale=(1, 1, 0.6), subdiv=2)


# A seep is a square patch of crude three tiles across, and the oil well is
# a square yard built right over it, covering it (`OnDeposit` placement).
SEEP_HALF = 1.35


def oil_seep():
    """A square patch of crude three tiles across: blackened, oil-soaked
    earth with a clear square edge, pools of glossy crude gathered in its
    hollows, bubbles where it wells up, and a few dark stones."""
    m = M()
    o = _oil_mats(m)
    rng = random.Random(61)
    soot = paint("seep_soot", (0.06, 0.052, 0.046), (0.025, 0.022, 0.02), scale=6, roughness=0.45)
    # The soaked square, with only a narrow ragged fade so it stays square,
    # and a fainter stain creeping a little beyond it.
    fading_pad(SEEP_HALF + 0.12, SEEP_HALF + 0.12, o["stain"], fade=0.3, opacity=0.55, name="seep_halo")
    fading_pad(SEEP_HALF, SEEP_HALF, soot, fade=0.16, opacity=0.95, z=0.008, name="seep")
    # Pools of crude on a jittered grid, so the dark reads as a square made
    # of puddles rather than one round pond.
    k = 0
    for gx in (-0.9, -0.3, 0.3, 0.9):
        for gy in (-0.9, -0.3, 0.3, 0.9):
            x, y = gx + rng.uniform(-0.14, 0.14), gy + rng.uniform(-0.14, 0.14)
            r = rng.uniform(0.26, 0.36)
            _crude_pool(o, x, y, r, seed=100 + k, squash=rng.uniform(0.8, 1.0), z=0.01, halo=False)
            k += 1
    # The source: a wider pool off the middle, still bubbling.
    _crude_pool(o, 0.1, 0.05, 0.5, seed=62, squash=0.92, z=0.012, halo=False)
    for b in range(7):
        a, d = rng.uniform(0, 2 * math.pi), rng.uniform(0.0, 0.25)
        sphere(rng.uniform(0.02, 0.04), (0.1 + d * math.cos(a), 0.05 + d * math.sin(a), 0.03), o["crude"], scale=(1, 1, 0.7), subdiv=2)
    # Cracks in the drying crust between the pools.
    crack = tint(o["stain"], 0.45)
    for _ in range(16):
        x, y = rng.uniform(-1.2, 1.2), rng.uniform(-1.2, 1.2)
        box((rng.uniform(0.1, 0.24), 0.012, 0.004), (x, y, 0.016), crack, rot=(0, 0, rng.uniform(0, math.pi)), bevel=False)
    # Stones along the edge, dark with the oil that has crept up them.
    for n in range(10):
        side = rng.choice((-1, 1))
        along = rng.uniform(-1.25, 1.25)
        x, y = (side * rng.uniform(1.15, 1.32), along) if n % 2 else (along, side * rng.uniform(1.15, 1.32))
        r = rng.uniform(0.03, 0.06)
        st = sphere(r, (x, y, r * 0.3), tint(m["dark_stone"], 0.35) if n % 3 else tint(m["rock"], 0.3), scale=(1.2, 1.0, 0.6), subdiv=2)
        lumpy(st, strength=0.015, size=0.04, seed=70 + n)


def _derrick(m, o, x, y, h=2.1, base=0.62):
    """A timber derrick: four tapering legs braced in panels, a platform
    at its foot, a crown block and pulley at the top and the drill line
    hanging into the bore, with a team pennant on the crown."""
    top = base * 0.28
    legs = []
    for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
        a = (x + sx * base / 2, y + sy * base / 2, 0.08)
        b = (x + sx * top / 2, y + sy * top / 2, h)
        stretch(rod(0.026, o["tarred"], verts=4), a, b)
        legs.append((a, b))

    def at(leg, t):
        (ax, ay, az), (bx, by, bz) = leg
        return (ax + (bx - ax) * t, ay + (by - ay) * t, az + (bz - az) * t)

    panels = 5
    for k in range(panels):
        t0, t1 = k / panels, (k + 1) / panels
        for i in range(4):
            l0, l1 = legs[i], legs[(i + 1) % 4]
            stretch(rod(0.012, m["timber"], verts=4), at(l0, t1), at(l1, t1))  # girt
            stretch(rod(0.008, m["timber"], verts=4), at(l0, t0), at(l1, t1))  # brace
    # Platform, crown, pulley, line.
    box((base + 0.12, base + 0.12, 0.08), (x, y, 0.04), m["wood"])
    box((top + 0.12, top + 0.12, 0.06), (x, y, h + 0.03), m["timber"])
    cylinder(0.07, 0.03, (x, y - 0.0, h + 0.1), m["iron"], verts=12, rot=(math.radians(90), 0, 0))
    cylinder(0.005, h - 0.12, (x, y, h / 2 + 0.06), m["rope"], verts=4)
    cylinder(0.05, 0.12, (x, y, 0.14), m["iron"], verts=10)  # the casing head
    _pennant(m, x + top / 2, y + top / 2, h + 0.45)


def _pumpjack(m, o, x, y, rot=0.0, z=0.0):
    """A walking-beam pump: an A-frame samson post, a beam with a
    horse's-head end over the well and a crank and counterweight at the
    other, on a timber sill."""
    root = _root(x, y, z, rot)
    box((0.9, 0.18, 0.06), (0, 0, 0.03), m["timber"], parent=root)
    for s in (-1, 1):
        stretch(rod(0.022, o["tarred"], parent=root, verts=4), (-0.12, s * 0.07, 0.06), (0.0, s * 0.025, 0.52))
        stretch(rod(0.022, o["tarred"], parent=root, verts=4), (0.12, s * 0.07, 0.06), (0.0, s * 0.025, 0.52))
    beam = _root(0.0, 0.0, 0.54, 0.0)
    beam.parent = root
    beam.rotation_euler = (0.0, math.radians(-8), 0.0)
    box((0.86, 0.05, 0.06), (0.0, 0, 0.0), o["plate"], parent=beam)
    # The horse's head, curved over the well.
    head = cylinder(0.12, 0.05, (0.43, 0, -0.04), o["plate"], verts=12, rot=(math.radians(90), 0, 0), parent=beam)
    head.scale = (0.7, 1.0, 1.0)
    cylinder(0.004, 0.46, (0.5, 0, -0.27), m["iron"], verts=4, parent=beam)  # the polished rod
    # Crank and counterweight.
    cylinder(0.1, 0.04, (-0.36, 0.06, 0.2), o["rust"], verts=14, rot=(math.radians(90), 0, 0), parent=root)
    box((0.14, 0.05, 0.08), (-0.36, 0.1, 0.12), o["plate"], parent=root)
    stretch(rod(0.012, m["iron"], parent=root, verts=4), (-0.36, 0.03, 0.22), (-0.4, 0.0, 0.52))
    cylinder(0.04, 0.12, (0.5, 0, 0.06), m["iron"], verts=10, parent=root)  # the wellhead


def _yard_fence(m, half, gap=0.0):
    """A low post-and-rail fence round a square yard, `half` tiles from its
    middle, open for `gap` on the front corner (toward -x, -y) to walk in."""
    rail = m["timber"]
    for side in ("x", "-x", "y", "-y"):
        sign = -1 if side.startswith("-") else 1
        posts = 7
        for k in range(posts):
            t = -half + 2 * half * k / (posts - 1)
            front = sign < 0 and t < -half + gap
            if front and k != 0:
                continue
            x, y = (sign * half, t) if side.endswith("x") else (t, sign * half)
            box((0.05, 0.05, 0.24), (x, y, 0.12), rail)
        lo = -half + (gap if sign < 0 else 0.0)
        length = half - lo
        mid = (lo + half) / 2
        for z in (0.1, 0.2):
            if side.endswith("x"):
                box((0.03, length, 0.03), (sign * half, mid, z), rail, bevel=False)
            else:
                box((length, 0.03, 0.03), (mid, sign * half, z), rail, bevel=False)


def oil_well():
    """An oil well yard, a square three tiles across built right over its
    seep: a plank deck on the soaked ground with crude oozing out round its
    edge, a timber derrick over the bore in the middle, two walking-beam
    pumps at work, a riveted tank with a team band, a boiler shed with a
    smoking stack, piping, barrels, and a low fence round it all."""
    m = BM()
    o = _oil_mats(m)
    rng = random.Random(71)
    half = 1.5
    # The seep beneath, showing round the deck's edge.
    soot = paint("seep_soot", (0.06, 0.052, 0.046), (0.025, 0.022, 0.02), scale=6, roughness=0.45)
    fading_pad(half, half, soot, fade=0.14, opacity=0.95, name="seep")
    for k in range(10):
        side, along = rng.choice((-1, 1)), rng.uniform(-1.2, 1.2)
        x, y = (side * 1.38, along) if k % 2 else (along, side * 1.38)
        _crude_pool(o, x, y, rng.uniform(0.07, 0.12), seed=90 + k, squash=0.85, z=0.008)
    # The deck: planks on sleepers, a little in from the edge.
    deck = 1.28
    top = 0.07
    for y in (-1.0, -0.33, 0.33, 1.0):
        box((2 * deck, 0.1, 0.04), (0, y, 0.02), m["timber"], bevel=False)
    planks = 14
    width = 2 * deck / planks
    # Weathered, and darkened by years of spilt crude.
    shades = [
        paint(f"well_deck_{k}", (0.2 * f, 0.135 * f, 0.085 * f), (0.12 * f, 0.08 * f, 0.05 * f), scale=10)
        for k, f in enumerate((1.0, 0.85, 1.12, 0.75))
    ]
    for k in range(planks):
        x = -deck + width * (k + 0.5)
        box((width - 0.012, 2 * deck, 0.03), (x, 0, top - 0.015), shades[rng.randrange(len(shades))], bevel=False)
    # Spills on the planks.
    for k in range(6):
        x, y = rng.uniform(-1.0, 1.0), rng.uniform(-1.0, 1.0)
        _crude_pool(o, x, y, rng.uniform(0.05, 0.1), seed=80 + k, squash=0.85, z=top)
    _yard_fence(m, 1.42, gap=0.9)
    # The derrick over the bore, in the middle toward the back.
    _derrick(m, o, 0.2, 0.2, h=2.45, base=0.72)
    # Two pumps at work on the front half.
    _pumpjack(m, o, -0.7, -0.15, rot=math.radians(90), z=top)
    _pumpjack(m, o, 0.15, -0.8, rot=math.radians(0), z=top)
    # The tank, on the right: riveted plate on a timber ring, a team band
    # and a ladder.
    tx, ty = 0.8, -0.05
    cylinder(0.36, 0.05, (tx, ty, top + 0.025), m["timber"], verts=20)
    cylinder(0.32, 0.55, (tx + 0.0, ty, top + 0.33), o["plate"], verts=20)
    cylinder(0.33, 0.09, (tx, ty, top + 0.42), m["team"], verts=20)
    cylinder(0.34, 0.05, (tx, ty, top + 0.62), o["rust"], verts=20, radius_top=0.09)
    for z in (0.14, 0.26, 0.54):
        ring(0.322, 0.006, (tx, ty, top + z), m["iron"], segments=20)
    for z in (0.12, 0.24, 0.36, 0.48):
        box((0.1, 0.012, 0.012), (tx - 0.3, ty - 0.12, top + z), m["iron"], bevel=False, rot=(0, 0, math.radians(-30)))
    # A smaller tank behind it.
    cylinder(0.2, 0.36, (0.95, 0.75, top + 0.18), o["plate"], verts=16)
    cylinder(0.21, 0.06, (0.95, 0.75, top + 0.3), m["team"], verts=16)
    cylinder(0.21, 0.04, (0.95, 0.75, top + 0.38), o["rust"], verts=16, radius_top=0.06)
    # Pipes from the pumps to the tank, on trestles.
    for a, b in (((-0.2, -0.15), (tx - 0.3, ty)), ((0.65, -0.8), (tx, ty - 0.3))):
        stretch(rod(0.018, o["rust"], verts=8), (a[0], a[1], top + 0.1), (b[0], b[1], top + 0.1))
    for (px, py) in ((0.15, -0.1), (0.75, -0.55)):
        box((0.03, 0.08, 0.1), (px, py, top + 0.05), m["timber"])
    # The boiler shed, back left: planked under a tin roof, its stack
    # smoking.
    sx, sy = -0.75, 0.8
    box((0.6, 0.5, 0.44), (sx, sy, top + 0.22), m["wood"])
    roof = box((0.68, 0.58, 0.03), (sx, sy, top + 0.47), o["plate"])
    roof.rotation_euler = (math.radians(8), 0, 0)
    door = Wall("-y", sy - 0.25)
    door.box(sx + 0.1, top + 0.15, 0.16, 0.28, 0.01, m["door"])
    cylinder(0.05, 0.8, (sx - 0.15, sy + 0.08, top + 0.8), o["rust"], verts=10)
    for k in range(3):
        sphere(0.055 + k * 0.025, (sx - 0.15 - k * 0.04, sy + 0.08 + k * 0.03, top + 1.25 + k * 0.1), tint(m["stone"], 0.7 + 0.1 * k), scale=(1.0, 1.0, 0.8), subdiv=2)
    # Barrels of crude by the gate, one on its side spilling, and a crate.
    for (bx, by) in ((-1.05, -0.55), (-0.9, -0.68), (-1.1, -0.35), (-0.95, -0.42)):
        _barrel(m, bx, by, z=top, r=0.07, h=0.18)
    _barrel(m, -0.45, -1.05, z=top, r=0.07, h=0.18, lying=True, rot=0.4)
    _crude_pool(o, -0.32, -1.1, 0.08, seed=79, z=top)
    _crate(m, -1.05, 0.2, s=0.15, rot=0.2, z=top)


# The oil well is an industrial site, the same in every culture.
oil_well_mediterranean = oil_well
oil_well_asian = oil_well

# Refinery --------------------------------------------------------------------
#
# Three tiles square, from the Industrial Age: where crude is boiled and
# split. One look for every culture, like the oil well.


def _column(m, o, x, y, r, h, rings, band_at):
    """A distillation column: a tall riveted cylinder on a plinth, ringed by
    railed platforms with a ladder up one side, a domed cap with a vent, and
    a team band."""
    cylinder(r + 0.06, 0.1, (x, y, 0.05), m["stone"], verts=16)
    cylinder(r, h, (x, y, 0.1 + h / 2), o["plate"], verts=18)
    sphere(r, (x, y, 0.1 + h), o["plate"], scale=(1, 1, 0.45), subdiv=2)
    cylinder(0.025, 0.18, (x, y, 0.1 + h + 0.15), o["rust"], verts=8)
    cylinder(r + 0.012, 0.09, (x, y, 0.1 + band_at), m["team"], verts=18)
    for k in range(1, rings + 1):
        z = 0.1 + h * k / (rings + 1)
        ring(r + 0.004, 0.006, (x, y, z - 0.05), m["iron"], segments=18)
        # The platform and its rail.
        cylinder(r + 0.1, 0.02, (x, y, z), m["iron"], verts=18)
        ring(r + 0.1, 0.006, (x, y, z + 0.09), m["iron"], segments=18)
    # The ladder, on the side facing the camera.
    lx, ly = x - r * 0.72, y - r * 0.72
    for s in (-1, 1):
        cylinder(0.006, h, (lx + s * 0.035, ly - s * 0.035, 0.1 + h / 2), m["iron"], verts=4)
    for k in range(int(h / 0.09)):
        box((0.08, 0.008, 0.008), (lx, ly, 0.16 + k * 0.09), m["iron"], rot=(0, 0, math.radians(-45)), bevel=False)


def refinery():
    """A refinery: two distillation columns ringed with platforms, a brick
    still house with a tall smoking chimney, round storage tanks banded in
    the team colour, a gas flare burning on a thin stack, and pipe racks
    tying it all together, on trodden, oil-stained ground."""
    m = BM()
    o = _oil_mats(m)
    rng = random.Random(91)
    dirt_patch(1.5, 1.5, seed=91)
    for k in range(5):
        x, y = rng.uniform(-1.1, 1.1), rng.uniform(-1.1, 1.1)
        _crude_pool(o, x, y, rng.uniform(0.06, 0.11), seed=92 + k, squash=0.85)
    # The columns, at the back.
    _column(m, o, 0.75, 0.6, 0.24, 2.3, 4, band_at=1.75)
    _column(m, o, 0.1, 1.0, 0.17, 1.6, 3, band_at=1.2)
    # The still house, back left: brick under a slate roof, its chimney
    # smoking.
    hx, hy = -0.7, 0.55
    brick = paint("refinery_brick", (0.4, 0.17, 0.11), (0.26, 0.1, 0.06), scale=9)
    box((0.95, 0.7, 0.6), (hx, hy, 0.3), brick)
    roof_gable(0.95, 0.7, 0.28, (hx, hy, 0.6), m["slate"])
    door = Wall("-y", hy - 0.35)
    door.box(hx + 0.22, 0.17, 0.18, 0.32, 0.012, m["door"])
    for u in (-0.15, -0.38):
        door.box(hx + u, 0.38, 0.12, 0.16, 0.012, m["window"])
    side = Wall("-x", hx - 0.475)
    for u in (hy - 0.15, hy + 0.15):
        side.box(u, 0.38, 0.12, 0.16, 0.012, m["window"])
    cx, cy = hx - 0.28, hy + 0.2
    cylinder(0.11, 1.75, (cx, cy, 0.875), brick, verts=12, radius_top=0.085)
    cylinder(0.1, 0.08, (cx, cy, 1.77), tint(m["coal"], 1.2), verts=12)
    for k in range(4):
        sphere(0.07 + k * 0.03, (cx - k * 0.05, cy + k * 0.03, 1.92 + k * 0.13), tint(m["stone"], 0.55 + 0.1 * k), scale=(1.0, 1.0, 0.8), subdiv=2)
    # Storage tanks, front right, banded in the team colour.
    for (tx, ty, r, h) in ((0.8, -0.45, 0.36, 0.55), (0.05, -0.95, 0.27, 0.42)):
        cylinder(r + 0.04, 0.05, (tx, ty, 0.025), m["stone"], verts=20)
        cylinder(r, h, (tx, ty, 0.05 + h / 2), o["plate"], verts=20)
        cylinder(r + 0.01, 0.08, (tx, ty, 0.05 + h * 0.62), m["team"], verts=20)
        cylinder(r + 0.015, 0.04, (tx, ty, 0.07 + h), o["rust"], verts=20, radius_top=r * 0.3)
        for z in (0.2, 0.45):
            ring(r + 0.003, 0.006, (tx, ty, 0.05 + h * z), m["iron"], segments=20)
    # Pipe racks: trestles carrying pipes from the columns to the tanks
    # and the still house.
    for (px, py) in ((0.45, 0.05), (0.15, -0.35), (-0.25, 0.05)):
        for s in (-1, 1):
            box((0.03, 0.03, 0.32), (px + s * 0.08, py - s * 0.08, 0.16), m["timber"])
        box((0.24, 0.04, 0.03), (px, py, 0.32), m["timber"], rot=(0, 0, math.radians(-45)))
    for a, b, z in (
        ((0.75, 0.6), (0.8, -0.45), 0.34),
        ((0.75, 0.6), (-0.25, 0.05), 0.38),
        ((0.1, 1.0), (0.05, -0.95), 0.3),
        ((-0.25, 0.05), (hx + 0.3, hy - 0.2), 0.38),
    ):
        stretch(rod(0.022, o["rust"], verts=8), (a[0], a[1], z), (b[0], b[1], z))
    for (x, y) in ((0.75, 0.6), (0.1, 1.0)):
        stretch(rod(0.022, o["rust"], verts=8), (x - 0.2, y - 0.2, 0.1), (x - 0.2, y - 0.2, 0.36))
    # The gas flare, on a thin stack at the right corner.
    fx, fy = 1.2, -1.15
    cylinder(0.12, 0.06, (fx, fy, 0.03), m["stone"], verts=10)
    cylinder(0.03, 1.7, (fx, fy, 0.88), o["rust"], verts=8)
    for k in range(3):
        ang = math.radians(120 * k)
        stretch(rod(0.006, m["iron"], verts=4), (fx + 0.22 * math.cos(ang), fy + 0.22 * math.sin(ang), 0.02), (fx, fy, 1.0))
    flame = solid_emission("flare_flame", (0.95, 0.28, 0.02))
    core = solid_emission("flare_core", (1.0, 0.62, 0.1))
    sphere(0.075, (fx, fy, 1.82), flame, scale=(0.8, 0.8, 1.7), subdiv=2)
    sphere(0.045, (fx + 0.01, fy, 1.93), flame, scale=(0.7, 0.7, 1.6), subdiv=2)
    sphere(0.04, (fx, fy, 1.78), core, scale=(0.8, 0.8, 1.3), subdiv=2)
    # Barrels and a crate by the still house.
    for (bx, by) in ((-1.05, -0.2), (-0.92, -0.32), (-1.1, -0.42)):
        _barrel(m, bx, by, r=0.07, h=0.18)
    _barrel(m, -0.6, -0.55, r=0.07, h=0.18, lying=True, rot=0.6)
    _crate(m, -0.35, -0.3, s=0.15, rot=0.3)


refinery_mediterranean = refinery
refinery_asian = refinery


# Markets ---------------------------------------------------------------------
#
# Three tiles square, like the library: stalls heaped with goods round an
# open square, and a hall, a colonnade or a merchant's house behind them.
# Awnings, cloths and banners take the team colour; the goods keep their own.


def _market_mats():
    """What the stalls sell."""
    return {
        "apple": paint("apple", (0.8, 0.17, 0.11), (0.55, 0.08, 0.06), scale=10, roughness=0.5),
        "pear": paint("pear", (0.74, 0.72, 0.28), (0.52, 0.52, 0.16), scale=10, roughness=0.55),
        "onion": paint("onion", (0.84, 0.6, 0.32), (0.62, 0.4, 0.2), scale=8),
        "cheese": paint("cheese", (0.96, 0.8, 0.42), (0.82, 0.62, 0.26), scale=5),
        "rind": paint("rind", (0.86, 0.56, 0.2), (0.66, 0.38, 0.12), scale=5),
        "bread": paint("bread", (0.78, 0.52, 0.26), (0.56, 0.34, 0.14), scale=8),
        "grape": paint("grape", (0.36, 0.16, 0.34), (0.2, 0.08, 0.2), scale=12, roughness=0.4),
        "lemon": paint("lemon", (0.96, 0.84, 0.26), (0.8, 0.64, 0.12), scale=8, roughness=0.5),
        "fig": paint("fig", (0.42, 0.3, 0.36), (0.26, 0.18, 0.22), scale=8, roughness=0.5),
        "persimmon": paint("persimmon", (0.96, 0.5, 0.12), (0.78, 0.32, 0.06), scale=8, roughness=0.45),
        "radish": paint("radish", (0.95, 0.94, 0.9), (0.8, 0.8, 0.76), scale=6),
        "glaze": paint("glaze", (0.22, 0.2, 0.18), (0.1, 0.09, 0.08), roughness=0.3),
        "celadon": paint("celadon", (0.62, 0.74, 0.64), (0.44, 0.56, 0.48), roughness=0.3),
        "wool": paint("wool", (0.9, 0.87, 0.8), (0.74, 0.7, 0.62), scale=14),
        "grain": paint("grain", (0.95, 0.93, 0.85), (0.8, 0.77, 0.66), scale=14),
        "fish": paint("fish_silver", (0.74, 0.78, 0.82), (0.46, 0.5, 0.56), scale=10, roughness=0.3, metallic=0.3),
    }


def _heap(m, x, y, z, fill, r=0.09, parent=None, seed=0, tray="wood", n=4):
    """A shallow tray (or a basket) heaped with fruit or vegetables."""
    rng = random.Random(seed)
    if tray == "basket":
        cylinder(r * 0.85, 0.07, (x, y, z + 0.035), m["straw"], verts=12, radius_top=r, parent=parent)
        ring(r, 0.01, (x, y, z + 0.07), m["straw"], parent=parent, segments=14)
        top = z + 0.06
    elif tray == "bamboo":
        cylinder(r * 0.85, 0.07, (x, y, z + 0.035), m["bamboo"], verts=12, radius_top=r, parent=parent)
        ring(r, 0.01, (x, y, z + 0.07), m["bamboo"], parent=parent, segments=14)
        top = z + 0.06
    else:
        box((2 * r, 1.6 * r, 0.04), (x, y, z + 0.02), m["wood"], parent=parent)
        top = z + 0.035
    pile = sphere(r * 0.8, (x, y, top), fill, scale=(1.0, 0.85, 0.55), subdiv=2, parent=parent)
    lumpy(pile, strength=0.012, size=0.03, seed=seed)
    for k in range(n):
        a = 2 * math.pi * k / n + rng.uniform(-0.3, 0.3)
        d = r * rng.uniform(0.2, 0.5)
        sphere(r * 0.28, (x + d * math.cos(a), y + d * math.sin(a) * 0.8, top + r * 0.32), fill, subdiv=1, parent=parent)


def _sheet(corners, mats, sag=0.0, nu=6, nv=3, thickness=0.012, valance=0.0, parent=None, name="awning"):
    """A cloth stretched between four corners (front left, front right, back
    left, back right), sagging `sag` in the middle, in stripes of `mats`
    across it (one material for a plain cloth); `valance` hangs a strip
    that deep from its front edge."""
    p00, p10, p01, p11 = (Vector(p) for p in corners)

    def at(u, v):
        p = p00 * (1 - u) * (1 - v) + p10 * u * (1 - v) + p01 * (1 - u) * v + p11 * u * v
        p.z -= sag * 0.5 * (math.sin(math.pi * u) + math.sin(math.pi * v))
        return p

    up = Vector((0.0, 0.0, thickness))
    mb = MeshBuilder(name)
    for i in range(nu):
        mat = mats[i % len(mats)]
        u0, u1 = i / nu, (i + 1) / nu
        for j in range(nv):
            v0, v1 = j / nv, (j + 1) / nv
            lo = [at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)]
            mb.hexa(lo + [p + up for p in lo], mat)
        if valance:
            a, b = at(u0, 0.0), at(u1, 0.0)
            # Each strip ends in a point, like a pennant edge.
            drop = Vector((0.0, 0.0, -valance))
            mid = (a + b) / 2 + drop * 1.35
            out = (a - at(u0, 0.08)).normalized() * 0.006
            lo = [a, b, b + drop, mid]
            mb.hexa(lo + [p + out for p in lo], mat)
    return mb.finish(parent=parent)


def _scales(m, x, y, z, parent=None):
    """A merchant's balance hanging from a hook: a beam with two pans on cords."""
    root = empty("scales", (x, y, z), parent=parent)
    cylinder(0.005, 0.12, (0, 0, -0.06), m["rope"], verts=4, parent=root)
    box((0.3, 0.018, 0.018), (0, 0, -0.12), m["gold"], parent=root)
    box((0.016, 0.016, 0.05), (0, 0, -0.1), m["gold"], parent=root)
    for s in (-1, 1):
        for dy in (-0.03, 0.03):
            stretch(rod(0.003, m["rope"], parent=root, verts=4), (s * 0.15, 0, -0.12), (s * 0.15 + dy * 0.6, dy, -0.26))
        cylinder(0.055, 0.014, (s * 0.15, 0, -0.265), m["gold"], verts=14, radius_top=0.035, parent=root)
    return root


def _awning_stall(m, g, x, y, rot=0.0, w=0.66, d=0.34, goods=("apple", "cabbage", "onion"), stock="crates", seed=0):
    """A market stall facing -Y before it is turned by `rot`: a trestle
    counter with a cloth skirt, heaped trays on it, stock behind, and a
    striped awning in the team colour and canvas sloping down over the
    front on four posts, with a pointed valance."""
    root = _root(x, y, 0.0, rot)
    fy, by = -d / 2, d / 2
    hf, hb = 0.56, 0.7
    for px in (-w / 2, w / 2):
        box((0.034, 0.034, hf), (px, fy, hf / 2), m["timber"], parent=root)
        box((0.034, 0.034, hb), (px, by, hb / 2), m["timber"], parent=root)
        box((0.03, d + 0.02, 0.03), (px, 0.0, hb - 0.08), m["timber"], parent=root)
    # The counter: a board on trestles with a canvas skirt.
    box((w - 0.05, 0.2, 0.03), (0, fy + 0.11, 0.23), m["wood"], parent=root)
    box((w - 0.06, 0.012, 0.18), (0, fy + 0.012, 0.13), m["canvas"], parent=root)
    for px in (-w / 2 + 0.06, w / 2 - 0.06):
        box((0.03, 0.16, 0.2), (px, fy + 0.11, 0.11), m["timber"], parent=root)
    n = len(goods)
    for k, kind in enumerate(goods):
        fill = g.get(kind) or m[kind]
        _heap(m, -w / 2 + w * (k + 0.5) / n, fy + 0.11, 0.245, fill, r=min(0.085, w / n * 0.42), parent=root, seed=seed + k)
    # Stock behind the counter.
    if stock == "crates":
        _crate(m, -w / 4, by - 0.09, s=0.15, rot=0.1).parent = root
        _crate(m, w / 4, by - 0.08, s=0.13, rot=-0.2).parent = root
        _sack(m, 0.0, by - 0.1, r=0.07).parent = root
    elif stock == "barrels":
        _barrel(m, -w / 4, by - 0.1, r=0.07, h=0.18).parent = root
        _sack(m, w / 5, by - 0.1, r=0.075).parent = root
    # The awning, sloping from the back posts out over the counter.
    over = 0.12
    _sheet(
        ((-w / 2 - 0.03, fy - over, hf - 0.02), (w / 2 + 0.03, fy - over, hf - 0.02), (-w / 2 - 0.03, by + 0.02, hb + 0.01), (w / 2 + 0.03, by + 0.02, hb + 0.01)),
        (m["team"], m["canvas"]),
        sag=0.012,
        nu=max(4, round(w / 0.11)),
        nv=2,
        valance=0.05,
        parent=root,
    )
    return root


def market():
    """A market square: a timber-framed market hall at the back, its
    jettied, half-timbered upper floor on an open ground floor of posts and
    braces, a tiled roof with a louvred cupola and the colours; under it
    sacks, barrels and a balance; in front, stalls under striped team
    awnings heaped with produce, a well, crates, barrels and a handcart."""
    m = BM()
    g = _market_mats()
    dirt_patch(1.5, 1.5, seed=81)
    _path(m, [(-1.35, -0.2), (-0.7, -0.35), (-0.3, -0.7), (-0.2, -1.35)], seed=81, r=0.09, spacing=0.22)

    # The hall.
    hx, hy, hw, hd = 0.5, 0.66, 1.46, 0.96
    x0, x1, y0, y1 = hx - hw / 2, hx + hw / 2, hy - hd / 2, hy + hd / 2
    box((hw + 0.12, hd + 0.12, 0.07), (hx, hy, 0.035), tint(m["stone"], 0.75))
    for wall, a, b in ((Wall("-y", y0 - 0.06), x0 - 0.06, x1 + 0.06), (Wall("-x", x0 - 0.06), y0 - 0.06, y1 + 0.06)):
        masonry(wall, a, b, 0.0, 0.07, m["stone"], block=(0.22, 0.07), seed=81)
    H1, H2 = 0.8, 1.32  # top of the posts, top of the upper floor
    xs = [x0 + hw * k / 4 for k in range(5)]
    ys = [y0 + hd * k / 2 for k in range(3)]
    posts = sorted({(px, py) for px in xs for py in (y0, y1)} | {(px, py) for px in (x0, x1) for py in ys})
    for px, py in posts:
        box((0.13, 0.13, 0.05), (px, py, 0.095), m["cut_stone"])
        box((0.08, 0.08, H1 - 0.12), (px, py, 0.12 + (H1 - 0.12) / 2), m["timber"])
    for py in (y0, y1):
        box((hw + 0.1, 0.1, 0.1), (hx, py, H1 - 0.05), m["timber"])
    for px in (x0, x1):
        box((0.1, hd + 0.1, 0.1), (px, hy, H1 - 0.05), m["timber"])
    front, left = Wall("-y", y0 - 0.04), Wall("-x", x0 - 0.04)
    for wall, us, lo, hi in ((front, xs, x0, x1), (left, ys, y0, y1)):
        for u in us:
            for s in (-1, 1):
                if lo - 0.01 <= u + s * 0.19 <= hi + 0.01:
                    wall.box(u + s * 0.1, H1 - 0.18, 0.24, 0.045, 0.045, m["timber"], tilt=s * 0.75)
    # Under the hall: sacks, barrels, a table of cheeses and the balance.
    _grain_sacks(m, x1 - 0.3, y1 - 0.3)
    _barrel(m, x0 + 0.25, y1 - 0.22, r=0.075, h=0.2)
    _barrel(m, x0 + 0.42, y1 - 0.18, r=0.07, h=0.19)
    box((0.5, 0.22, 0.03), (hx - 0.05, hy, 0.26), m["wood"])
    for dx in (-0.2, 0.2):
        box((0.03, 0.18, 0.2), (hx - 0.05 + dx, hy, 0.15), m["timber"])
    for k in range(3):
        cylinder(0.06, 0.05, (hx - 0.22 + k * 0.13, hy, 0.3), g["rind"], verts=14)
        cylinder(0.055, 0.008, (hx - 0.22 + k * 0.13, hy, 0.326), g["cheese"], verts=14)
    _scales(m, (xs[2] + xs[3]) / 2, y0, H1 - 0.1)

    # The upper floor, jettied out over the posts, half-timbered.
    j = 0.09
    box((hw + 2 * j + 0.04, hd + 2 * j + 0.04, 0.07), (hx, hy, H1 + 0.035), m["timber"])
    box((hw + 2 * j, hd + 2 * j, H2 - H1 - 0.07), (hx, hy, (H1 + 0.07 + H2) / 2), m["plaster"])
    front2, left2 = Wall("-y", y0 - j), Wall("-x", x0 - j)
    _jetty_joists(m, front, x0, x1, H1 - 0.02, 8)
    _jetty_joists(m, left, y0, y1, H1 - 0.02, 5)
    _half_timber(m, front2, x0 - j, x1 + j, H1 + 0.07, H2, bays=5, braces=(0, -1), rail=0.0, skip=(1, 3))
    _half_timber(m, left2, y0 - j, y1 + j, H1 + 0.07, H2, bays=3, braces=(0, -1), rail=0.0, skip=(1,))
    for k in (1, 3):
        u = x0 - j + (hw + 2 * j) * (k + 0.5) / 5
        _window(m, front2, u, (H1 + H2) / 2 + 0.03, w=0.2, h=0.2, lit=k == 3, sill="timber")
    _window(m, left2, hy, (H1 + H2) / 2 + 0.03, w=0.2, h=0.2, sill="timber")
    tiled_gable(hw + 2 * j, hd + 2 * j, 0.5, (hx, hy, H2), m["roof_tile"], style="tile", overhang=0.12, end_mat=m["plaster"], trim=m["timber"], seed=81)
    # Timbers in the gable end.
    gable = Wall("-x", x0 - j - 0.005)
    gable.box(hy, H2 + 0.2, 0.06, 0.36, 0.03, m["timber"])
    for s in (-1, 1):
        gable.box(hy + s * 0.22, H2 + 0.1, 0.05, 0.2, 0.03, m["timber"])
    # A louvred cupola on the ridge, with the colours.
    cz = H2 + 0.5
    box((0.24, 0.24, 0.24), (hx, hy, cz + 0.08), m["plaster"])
    for wall, u in ((Wall("-y", hy - 0.12), hx), (Wall("-x", hx - 0.12), hy)):
        wall.box(u, cz + 0.1, 0.16, 0.14, 0.01, m["window"], out=-0.004, bevel=False)
        for k in range(4):
            wall.box(u, cz + 0.05 + k * 0.035, 0.17, 0.012, 0.03, m["timber"], tilt=0.0, bevel=False)
        for s in (-1, 1):
            wall.box(u + s * 0.11, cz + 0.08, 0.03, 0.24, 0.02, m["timber"])
    tiled_hip(0.24, 0.24, 0.2, (hx, hy, cz + 0.2), m["slate"], style="slate", overhang=0.05, ridge=0.0, thickness=0.03, seed=82)
    _flag(m, hx, hy, cz + 0.38, pole=0.38, w=0.36, h=0.22)

    # The square: stalls, a well, a handcart, crates and barrels.
    _awning_stall(m, g, -1.02, 0.62, rot=math.radians(-90), w=0.72, goods=("apple", "cabbage", "pumpkin"), seed=81)
    _awning_stall(m, g, 0.5, -0.66, rot=0.0, w=0.72, goods=("bread", "pear", "onion"), stock="barrels", seed=84)
    _awning_stall(m, g, -1.04, -0.62, rot=math.radians(-90), w=0.58, goods=("grape", "apple"), seed=87)
    _well(m, -0.32, -0.42)
    _cart(m, 1.08, -1.15, rot=math.radians(160), load="sacks", seed=81)
    _sack(m, 1.32, -0.8, r=0.08, rot=0.6)
    _sack(m, 1.38, -0.62, r=0.07, rot=1.4)
    _heap(m, 0.15, -1.3, 0.0, g["apple"], r=0.09, tray="basket", seed=88)
    _heap(m, 0.38, -1.36, 0.0, m["cabbage"], r=0.08, tray="basket", seed=89)
    _crate(m, -0.55, -1.22, s=0.16, rot=0.3)
    _crate(m, -0.42, -1.3, s=0.13, rot=-0.2)
    _crate(m, -0.5, -1.26, s=0.12, rot=0.5, z=0.16)
    _barrel(m, -0.12, -1.25, r=0.075, h=0.2)
    _sack(m, -0.22, -1.08, r=0.08)


def market_mediterranean():
    """An agora: a two-storey stoa along the back, a Doric colonnade below
    and a lighter one above a balustrade, shops in the back wall, a team
    frieze and banners under a barrel-tiled roof with a pediment; in the
    square, stalls under sagging team awnings with amphorae, baskets of
    olives, grapes, figs and lemons, a fountain, a fishmonger's slab, an
    olive tree and a cypress."""
    m = BM()
    g = _market_mats()
    dirt_patch(1.5, 1.5, seed=82)
    sx0, sx1, sy0, sy1 = -1.36, 1.36, 0.48, 1.36
    cx, cy = (sx0 + sx1) / 2, (sy0 + sy1) / 2
    # The stepped base.
    box((sx1 - sx0 + 0.08, sy1 - sy0 + 0.08, 0.08), (cx, cy, 0.04), m["stone"])
    box((sx1 - sx0, sy1 - sy0, 0.08), (cx, cy, 0.12), m["marble"])
    for wall, a, b in ((Wall("-y", sy0 - 0.04), sx0 - 0.04, sx1 + 0.04), (Wall("-x", sx0 - 0.04), sy0 - 0.04, sy1 + 0.04)):
        masonry(wall, a, b, 0.0, 0.08, m["stone"], block=(0.3, 0.08), seed=82)
    Z0, H1, F1, H2 = 0.16, 0.86, 1.06, 1.62  # floor, column tops, upper floor, upper column tops
    # Back wall with the shops' doors, and the end wall.
    by = sy1 - 0.1
    box((sx1 - sx0 - 0.1, 0.14, H2 + 0.1 - Z0), (cx, by, (Z0 + H2 + 0.1) / 2), tint(m["marble"], 0.92))
    box((0.14, sy1 - sy0 - 0.34, H2 + 0.1 - Z0), (sx0 + 0.12, cy + 0.155, (Z0 + H2 + 0.1) / 2), tint(m["marble"], 0.92))
    _wall_banner(m, Wall("-x", sx0 + 0.05), cy + 0.15, H1 - 0.05, w=0.22, h=0.5)
    shops = Wall("-y", by - 0.07)
    for k, u in enumerate((-0.75, 0.0, 0.75)):
        shops.box(u, Z0 + 0.25, 0.3, 0.5, 0.02, m["lit"] if k != 1 else m["window"], out=-0.012, bevel=False)
        for s in (-1, 1):
            shops.box(u + s * 0.17, Z0 + 0.27, 0.05, 0.54, 0.04, m["cut_stone"])
        shops.box(u, Z0 + 0.55, 0.42, 0.06, 0.05, m["cut_stone"])
        for a in range(2):
            _amphora(m, u - 0.22 + a * 0.44, by - 0.22, z=Z0, h=0.24)
    # The lower colonnade, and the floor and frieze it carries.
    cols = [sx0 + 0.13 + (sx1 - sx0 - 0.26) * k / 7 for k in range(8)]
    _columns(m, cols, sy0 + 0.12, H1 - Z0, z0=Z0, radius=0.075)
    box((sx1 - sx0 - 0.02, sy1 - sy0 - 0.02, 0.08), (cx, cy, H1 + 0.06), m["marble"])
    box((sx1 - sx0, sy1 - sy0, 0.07), (cx, cy, H1 + 0.135), m["team"])
    front, left = Wall("-y", sy0), Wall("-x", sx0)
    for k in range(12):
        front.box(sx0 + 0.12 + k * (sx1 - sx0 - 0.24) / 11, H1 + 0.135, 0.06, 0.07, 0.012, m["marble"], bevel=False)
    for k in range(4):
        left.box(sy0 + 0.12 + k * (sy1 - sy0 - 0.24) / 3, H1 + 0.135, 0.06, 0.07, 0.012, m["marble"], bevel=False)
    box((sx1 - sx0 + 0.06, sy1 - sy0 + 0.06, 0.04), (cx, cy, F1 - 0.03), m["marble"])
    # The upper colonnade behind a balustrade.
    _columns(m, cols, sy0 + 0.12, H2 - F1, z0=F1 - 0.01, radius=0.055)
    for a, b in zip(cols, cols[1:]):
        n = 4
        for k in range(n):
            u = a + 0.07 + (b - a - 0.14) * (k + 0.5) / n
            cylinder(0.02, 0.14, (u, sy0 + 0.12, F1 + 0.08), m["marble"], verts=8, radius_top=0.013)
        box((b - a - 0.1, 0.07, 0.035), ((a + b) / 2, sy0 + 0.12, F1 + 0.17), m["marble"])
    for u in (-0.75, 0.0, 0.75):
        _wall_banner(m, Wall("-y", by - 0.07), u, H2 - 0.05, w=0.2, h=0.42)
    box((sx1 - sx0 + 0.02, sy1 - sy0 + 0.02, 0.07), (cx, cy, H2 + 0.05), m["marble"])
    box((sx1 - sx0 + 0.1, sy1 - sy0 + 0.1, 0.04), (cx, cy, H2 + 0.1), m["marble"])
    tiled_gable(sx1 - sx0, sy1 - sy0, 0.34, (cx, cy, H2 + 0.12), m["roof_tile"], style="barrel", overhang=0.08, thickness=0.05, end_mat=m["marble"], trim=m["marble"], seed=82)
    ped = Wall("-x", sx0 - 0.08)
    _round_shield(m, ped, cy, H2 + 0.24, r=0.08, boss="gold")
    for y in (sy0 - 0.06, cy, sy1 + 0.06):
        sphere(0.04, (sx0 - 0.1, y, H2 + 0.17 + (0.33 if y == cy else 0.0)), m["gold"], subdiv=2)

    # The square.
    for k, (sx, sy, rot, goods) in enumerate(
        (
            (-0.95, -0.25, math.radians(-90), ("olive", "grape", "fig")),
            (0.55, -1.0, 0.0, ("lemon", "grape", "olive")),
        )
    ):
        root = _root(sx, sy, 0.0, rot)
        w, d, h = 0.72, 0.42, 0.62
        for px in (-w / 2, w / 2):
            for py in (-d / 2, d / 2):
                box((0.03, 0.03, h + (0.06 if py > 0 else 0.0)), (px, py, (h + (0.06 if py > 0 else 0.0)) / 2), m["wood"], parent=root)
        _sheet(
            ((-w / 2 - 0.02, -d / 2 - 0.02, h), (w / 2 + 0.02, -d / 2 - 0.02, h), (-w / 2 - 0.02, d / 2 + 0.02, h + 0.06), (w / 2 + 0.02, d / 2 + 0.02, h + 0.06)),
            (m["team"],),
            sag=0.07,
            nu=6,
            nv=4,
            parent=root,
        )
        box((w - 0.06, 0.2, 0.2), (0, -d / 2 + 0.12, 0.1), m["marble"], parent=root)
        for j, kind in enumerate(goods):
            fill = g.get(kind) or m[kind]
            _heap(m, -w / 3 + j * w / 3, -d / 2 + 0.12, 0.2, fill, r=0.085, parent=root, tray="basket", seed=90 + 3 * k + j)
    # Amphorae stacked by the stalls, a fountain, a fishmonger's slab, trees.
    for k, (x, y) in enumerate(((-1.3, 0.25), (-1.18, 0.34), (-1.32, 0.42), (-1.2, 0.14), (0.05, -1.3), (0.15, -1.2), (-0.05, -1.2))):
        _amphora(m, x, y, h=0.28 - 0.03 * (k % 2))
    _fountain(m, -0.2, -0.45, r=0.26)
    table = _root(-0.72, -1.05, 0.0, math.radians(-20))
    box((0.5, 0.22, 0.04), (0, 0, 0.24), m["marble"], parent=table)
    for px in (-0.2, 0.2):
        box((0.05, 0.16, 0.22), (px, 0, 0.11), m["marble"], parent=table)
    for k in range(3):
        fish = sphere(0.05, (-0.14 + k * 0.14, 0.0, 0.275), g["fish"], scale=(2.2, 0.7, 0.5), subdiv=2, parent=table)
        fish.rotation_euler = (0, 0, 0.2 * (k - 1))
    _amphora(m, -1.12, -1.18, h=0.26)
    _amphora(m, -1.24, -1.04, h=0.23)
    _cypress(m, 1.32, -1.3, h=1.0, seed=82)
    _olive_tree(m, 1.2, 0.18, s=0.8, seed=84)
    _heap(m, -0.32, -1.3, 0.0, g["lemon"], r=0.09, tray="basket", seed=95)
    _heap(m, -0.1, -1.36, 0.0, g["fig"], r=0.08, tray="basket", seed=96)


def _roofed_stall(m, g, x, y, rot=0.0, w=0.7, goods=("persimmon", "radish", "cabbage"), seed=0):
    """A stall facing -Y before it is turned by `rot`: a small curved tile
    roof with team eaves on four bamboo posts over a jar and a basket, a
    red lantern hanging at its corner, and out in front, clear of the
    eaves, a low counter of heaped bamboo trays."""
    root = _root(x, y, 0.0, rot)
    h, d = 0.6, 0.26
    for px in (-w / 2, w / 2):
        for py in (-d / 2, d / 2):
            cylinder(0.02, h, (px, py, h / 2), m["bamboo"], verts=8, parent=root)
    for py in (-d / 2, d / 2):
        box((w + 0.04, 0.03, 0.03), (0, py, h - 0.03), m["timber"], parent=root)
    tiled_pagoda(w, d, 0.15, (0, 0, h), m["tile_dark"], overhang=0.07, flare=0.05, ridge=w * 0.45, sag=0.05, thickness=0.025, trim=m["team"], ornaments=False, seed=seed, parent=root)
    cy = -d / 2 - 0.17
    box((w - 0.02, 0.2, 0.025), (0, cy, 0.2), m["bamboo"], parent=root)
    for px in (-w / 2 + 0.06, w / 2 - 0.06):
        box((0.03, 0.16, 0.19), (px, cy, 0.095), m["timber"], parent=root)
    n = len(goods)
    for k, kind in enumerate(goods):
        _heap(m, -w / 2 + w * (k + 0.5) / n, cy, 0.212, g.get(kind) or m[kind], r=min(0.08, w / n * 0.42), parent=root, tray="bamboo", seed=seed + k)
    cylinder(0.065, 0.18, (-w / 4, 0.03, 0.09), g["glaze"], verts=12, radius_top=0.045, parent=root)
    cylinder(0.04, 0.025, (-w / 4, 0.03, 0.19), m["wood"], verts=10, parent=root)
    _heap(m, w / 4, 0.03, 0.0, g["grain"], r=0.08, parent=root, tray="basket", seed=seed + 7)
    lx, ly, lz = -w / 2, -d / 2 - 0.03, h - 0.13
    cylinder(0.003, 0.08, (lx, ly, h - 0.05), m["iron"], verts=4, parent=root)
    sphere(0.042, (lx, ly, lz), m["lacquer"], scale=(1, 1, 1.25), subdiv=2, parent=root)
    sphere(0.03, (lx, ly, lz), m["lit"], subdiv=1, parent=root)
    for dz in (-0.05, 0.05):
        cylinder(0.019, 0.014, (lx, ly, lz + dz), m["timber"], verts=8, parent=root)
    return root


def market_asian():
    """A market street: a merchant's house at the back, its shop front open
    on lacquered posts under team noren and a tiled pent roof, its upper
    floor latticed under a curved tile roof, with a gilt signboard; in
    front, stalls under small curved roofs with team eaves, counters heaped
    with rice, radishes, cabbages and persimmons, jars and rice bales,
    strings of paper lanterns between them and team nobori banners."""
    m = BM()
    g = _market_mats()
    dirt_patch(1.5, 1.5, seed=83)
    # The merchant's house.
    hx, hy, hw, hd = 0.44, 0.72, 1.5, 0.92
    x0, x1, y0, y1 = hx - hw / 2, hx + hw / 2, hy - hd / 2, hy + hd / 2
    _platform(m, hx, hy, hw + 0.12, hd + 0.12, 0.1, seed=83)
    Z0, H1, H2 = 0.1, 0.82, 1.5
    box((hw, 0.08, H1 - Z0), (hx, y1 - 0.04, (Z0 + H1) / 2), m["wood"])
    box((0.08, hd, H1 - Z0), (x1 - 0.04, hy, (Z0 + H1) / 2), m["wood"])
    left = Wall("-x", x0)
    box((0.06, hd, H1 - Z0), (x0 + 0.03, hy, (Z0 + H1) / 2), m["paper"])
    _shoji(m, left, y0 + 0.06, y1 - 0.06, Z0 + 0.1, H1 - 0.08, cols=5, rows=4, lit=True)
    left.box(hy, Z0 + 0.06, hd, 0.1, 0.03, m["wood"])
    front = Wall("-y", y0)
    for k in range(5):
        p = front.pt(x0 + hw * k / 4, 0.0, 0.03)
        cylinder(0.04, H1 - Z0, (p[0], p[1], (Z0 + H1) / 2), m["lacquer"], verts=10)
    front.box(hx, H1 - 0.04, hw + 0.06, 0.08, 0.06, m["lacquer"])
    # Noren, split team curtains, hanging in the open shop front.
    for k in range(4):
        u0 = x0 + hw * k / 4
        for s in range(3):
            front.box(u0 + hw / 4 * (s + 0.5) / 3, H1 - 0.22, hw / 12 - 0.016, 0.28, 0.012, m["team"], out=0.035)
    # Inside, jars on a shelf and a counter of goods.
    box((hw - 0.1, 0.16, 0.03), (hx, y1 - 0.16, Z0 + 0.25), m["wood"])
    for k in range(6):
        cylinder(0.05, 0.14, (x0 + 0.16 + k * 0.24, y1 - 0.16, Z0 + 0.335), g["glaze"] if k % 2 else g["celadon"], verts=12, radius_top=0.035)
    box((hw - 0.24, 0.18, 0.2), (hx, y0 + 0.2, Z0 + 0.1), m["wood"])
    for k, kind in enumerate(("radish", "persimmon", "grain", "cabbage")):
        _heap(m, x0 + 0.3 + k * 0.3, y0 + 0.2, Z0 + 0.2, g.get(kind) or m[kind], r=0.075, tray="bamboo", seed=83 + k)
    # The upper floor, latticed, under a curved roof; a pent roof over the shop.
    _asian_walls(m, hx, hy + 0.02, hw, hd - 0.04, H1, H2, bays_front=4, bays_left=3, lit=((True, 1), (False, 1)), post="timber")
    tiled_lean_to(hw + 0.08, 0.24, 0.12, (hx, y0 + 0.02, H1 + 0.24), m["tile_dark"], style="pagoda", overhang=0.05, thickness=0.03, trim=m["team"], seed=85)
    tiled_pagoda(hw, hd, 0.36, (hx, hy, H2), m["tile_dark"], overhang=0.2, flare=0.1, ridge=hw * 0.5, sag=0.08, thickness=0.04, trim=m["lacquer"], seed=84)
    sign = Wall("-y", y0 - 0.005)
    sign.box(hx, H1 + 0.42, 0.56, 0.15, 0.03, m["lacquer"])
    sign.box(hx, H1 + 0.42, 0.5, 0.1, 0.01, m["gold"], out=0.03, bevel=False)
    # Goods set out before the shop.
    _rice_bales(m, x1 - 0.2, y0 - 0.32)
    for k, (x, y) in enumerate(((x0 + 0.2, y0 - 0.22), (x0 + 0.36, y0 - 0.3))):
        box((0.15, 0.15, 0.13), (x, y, 0.065 + 0.0), m["wood"])
        box((0.152, 0.06, 0.06), (x, y - 0.046, 0.08), m["paper"], bevel=False)

    # Stalls along the left and the front, and lanterns strung between.
    _roofed_stall(m, g, -1.08, 0.52, rot=math.radians(-90), w=0.7, goods=("persimmon", "radish", "cabbage"), seed=85)
    _roofed_stall(m, g, -1.08, -0.52, rot=math.radians(-90), w=0.62, goods=("grain", "persimmon"), seed=88)
    _roofed_stall(m, g, 0.52, -1.08, rot=0.0, w=0.7, goods=("cabbage", "radish", "grain"), seed=91)
    for a, b, n in (((-0.95, 0.17), (x0, y0 - 0.02), 2), ((-0.95, -0.83), (0.17, -0.95), 3), ((0.87, -0.95), (x1, y0 - 0.02), 2)):
        a3, b3 = Vector((a[0], a[1], 0.6)), Vector((b[0], b[1], 0.66))
        mb = MeshBuilder("lantern_string")
        pts = [a3.lerp(b3, k / 8) - Vector((0, 0, 0.07 * math.sin(math.pi * k / 8))) for k in range(9)]
        mb.tube(pts, 0.005, m["rope"], sides=4)
        mb.finish()
        for k in range(n):
            p = pts[round(8 * (k + 1) / (n + 1))]
            _paper_lantern(m, p.x, p.y, p.z - 0.07, r=0.042)
    # Bales, jars, baskets, and the banners.
    _rice_bales(m, -0.3, -1.25)
    for k, (x, y) in enumerate(((1.25, -1.12), (1.1, -1.25), (1.3, -0.92))):
        cylinder(0.08, 0.2, (x, y, 0.1), g["glaze"] if k != 1 else g["celadon"], verts=14, radius_top=0.055)
        cylinder(0.05, 0.03, (x, y, 0.215), m["wood"], verts=12)
    _baskets({**m, "grain": g["grain"]}, -0.4, -0.4, fill="grain", n=2)
    _nobori(m, -1.4, -1.05, 1.4)
    _nobori(m, -0.05, -1.42, 1.4)
    _stone_lantern(m, -1.3, 1.22, s=0.8)
    _bamboo_fence(m, (1.42, -0.55), (1.42, 0.1))


# Temples ---------------------------------------------------------------------
#
# A city's civic temple: three tiles square, like the library and the market,
# and taller than either, so it reads as the city's landmark. No symbols of
# any real faith: a weathervane, an altar fire, a gilt finial.


def _weathervane(m, x, y, z, h=0.34):
    """An iron rod with a gilt ball, a pointer arrow and a tail vane."""
    cylinder(0.012, h, (x, y, z + h / 2), m["iron"], verts=6)
    sphere(0.035, (x, y, z + h * 0.45), m["gold"], subdiv=2)
    vz = z + h * 0.78
    box((0.3, 0.012, 0.012), (x, y, vz), m["iron"], rot=(0, 0, math.radians(35)), bevel=False)
    d = (math.cos(math.radians(35)), math.sin(math.radians(35)))
    box((0.07, 0.012, 0.07), (x + d[0] * 0.15, y + d[1] * 0.15, vz), m["gold"], rot=(0, math.radians(45), math.radians(35)), bevel=False)
    box((0.1, 0.01, 0.08), (x - d[0] * 0.13, y - d[1] * 0.13, vz + 0.02), m["gold"], rot=(0, 0, math.radians(35)), bevel=False)
    for k in (0, 1):  # the compass arms
        box((0.16, 0.01, 0.01), (x, y, z + h * 0.62), m["iron"], rot=(0, 0, k * math.pi / 2), bevel=False)


def _round_window(m, wall, u, z, r=0.14, lit=True, frame="cut_stone"):
    """A round window with a stone ring and eight spokes."""
    p = wall.pt(u, z, -0.005)
    cylinder(r, 0.02, p, m["lit"] if lit else m["glass"], verts=20, rot=_disc_rot(wall), smooth=False)
    q = wall.pt(u, z, 0.02)
    ring(r, 0.03, q, m[frame], rot=_disc_rot(wall), segments=20)
    for k in range(4):
        wall.box(u, z, 2 * r, 0.018, 0.02, m[frame], out=0.005, tilt=k * math.pi / 4, bevel=False)
    cylinder(0.035, 0.03, wall.pt(u, z, 0.012), m[frame], verts=10, rot=_disc_rot(wall))


def _bell(m, x, y, z, r=0.11):
    """A bronze bell hung from a beam, mouth down."""
    bronze = tint(m["gold"], 0.62, warm=0.1)
    cylinder(r, r * 1.3, (x, y, z), bronze, verts=16, radius_top=r * 0.55)
    sphere(r * 0.55, (x, y, z + r * 0.65), bronze, scale=(1, 1, 0.6), subdiv=2)
    ring(r * 0.98, 0.012, (x, y, z - r * 0.6), bronze, segments=16)


def temple():
    """A stone hall with a steep slate roof, buttresses and tall arched
    windows, a round window over its arched door, and a square bell tower
    beside the front with open belfry arches, a bell, a slate spire and a
    weathervane; team banners, roof trim and flag."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=91)
    _path(m, [(-0.3, -1.45), (-0.3, -1.05)], seed=91, r=0.1)

    # The hall, its ridge running back from the front gable.
    nx, ny, nw, nd = -0.32, 0.22, 1.16, 2.0
    x0, y0 = nx - nw / 2, ny - nd / 2
    box((nw + 0.16, nd + 0.16, 0.12), (nx, ny, 0.06), tint(m["stone"], 0.72))
    for wall, a, b in ((Wall("-y", y0 - 0.08), x0 - 0.08, nx + nw / 2 + 0.08), (Wall("-x", x0 - 0.08), y0 - 0.08, ny + nd / 2 + 0.08)):
        masonry(wall, a, b, 0.0, 0.12, m["stone"], block=(0.3, 0.12), seed=91)
    Z0, H = 0.12, 1.28
    wins = [(y - 0.11, y + 0.11, 0.42, 1.08) for y in (-0.38, 0.22, 0.82)]
    front, left = _ashlar_block(m, nx, ny, nw, nd, Z0, H, holes_front=((nx - 0.25, nx + 0.25, Z0, Z0 + 0.78),), holes_left=wins, mat="stone", seed=92, cornice=False)
    for y in (-0.38, 0.22, 0.82):
        _window(m, left, y, 0.73, w=0.16, h=0.56, frame="cut_stone", shutters=False, lit=y == 0.22, arch=True, sill="cut_stone")
        left.box(y, 0.73, 0.016, 0.56, 0.03, m["iron"], bevel=False)
    _buttresses(m, left, (-0.68, -0.08, 0.52, 1.1), Z0, H - 0.1, mat="cut_stone", depth=0.16)
    for wall, a, b in ((left, y0, ny + nd / 2),):
        wall.box((a + b) / 2, H - 0.03, b - a + 0.04, 0.06, 0.06, m["cut_stone"])
    roof = _root(nx, ny, H, math.radians(90))
    tiled_gable(nd, nw, 0.78, (0, 0, 0), m["slate"], style="slate", overhang=0.1, end_mat=m["stone"], trim=m["team"], seed=91, parent=roof)
    # The front: an arched door under a round window, banners either side.
    _door(m, front, nx, w=0.4, h=0.72, z0=Z0, frame="cut_stone", planks=4, arch=True, step="cut_stone")
    _round_window(m, front, nx, 1.42, r=0.15)
    for s in (-1, 1):
        _wall_banner(m, front, nx + s * 0.4, 1.1, w=0.17, h=0.5)
    quoins(x0, y0, Z0, H, m["cut_stone"], course=0.15, proud=0.02, seed=93)
    sphere(0.05, (nx, y0 - 0.06, H + 0.86), m["gold"], subdiv=2)  # gable finial
    cylinder(0.025, 0.1, (nx, y0 - 0.06, H + 0.79), m["cut_stone"], verts=8)

    # The bell tower beside the front.
    tx, ty, tw = 0.66, -0.52, 0.66
    TH = 2.08
    tfront, tleft = _ashlar_block(m, tx, ty, tw, tw, 0.0, TH, holes_front=((tx - 0.13, tx + 0.13, 1.5, 1.95),), holes_left=((ty - 0.13, ty + 0.13, 1.5, 1.95),), mat="stone", seed=94)
    for wall, u in ((tfront, tx), (tleft, ty)):
        # Open belfry arches, dark inside, with a louvre sill.
        wall.box(u, 1.66, 0.24, 0.32, 0.02, m["window"], out=-0.012, bevel=False)
        _arch(wall, u, 1.82, 0.003, 0.12, 0.02, m["window"], out=-0.012)
        _arch(wall, u, 1.82, 0.12, 0.16, 0.04, m["cut_stone"])
        for s in (-1, 1):
            wall.box(u + s * 0.14, 1.66, 0.04, 0.32, 0.04, m["cut_stone"])
        wall.box(u, 1.49, 0.32, 0.04, 0.07, m["cut_stone"])
        _window(m, wall, u, 0.95, w=0.08, h=0.22, frame="cut_stone", shutters=False, lit=False, sill="cut_stone", mullion=False, arch=True)
    _bell(m, tx, ty, 1.7, r=0.1)
    box((0.03, tw - 0.1, 0.03), (tx, ty, 1.84), m["timber"])
    _buttresses(m, tfront, (tx - tw / 2 + 0.05,), 0.0, 1.2, mat="cut_stone", depth=0.12)
    _buttresses(m, tleft, (ty - tw / 2 + 0.05,), 0.0, 1.2, mat="cut_stone", depth=0.12)
    # Spire with corner pinnacles, a gilt ball and the weathervane.
    tiled_hip(tw, tw, 0.82, (tx, ty, TH + 0.05), m["slate"], style="slate", overhang=0.04, ridge=0.0, thickness=0.04, trim=m["team"], seed=95)
    for dx in (-1, 1):
        for dy in (-1, 1):
            px, py = tx + dx * (tw / 2 + 0.01), ty + dy * (tw / 2 + 0.01)
            box((0.09, 0.09, 0.1), (px, py, TH + 0.1), m["cut_stone"])
            cylinder(0.05, 0.18, (px, py, TH + 0.24), m["cut_stone"], verts=4, radius_top=0.004, rot=(0, 0, math.pi / 4))
    _weathervane(m, tx, ty, TH + 0.84, h=0.36)

    # The grounds: lamps by the door, a bench, shrubs, a low wall at the back.
    _lantern(m, -0.85, -1.18, post=0.6)
    _lantern(m, 0.2, -1.22, post=0.6)
    _bench(m, 0.75, 0.25, length=0.42, rot=math.radians(90))
    _potted_shrub(m, -1.3, -1.25, seed=91)
    _potted_shrub(m, 1.25, -1.25, seed=92)
    _potted_shrub(m, 0.6, -1.15, r=0.08, seed=93)
    _low_wall(m, (0.45, 1.35), (1.35, 1.35), seed=91)
    _low_wall(m, (1.35, -0.05), (1.35, 1.35), seed=92)
    _gate_pier(m, 1.35, -0.12, h=0.36)
    _cypress(m, 1.0, 0.95, h=0.85, seed=91)


def temple_mediterranean():
    """A columned temple on a three-stepped podium: six columns across the
    front and a colonnade down the side round a walled cella with a bronze
    door and team banners, a team frieze, a barrel-tiled roof with a carved
    pediment and gilt finials; in front, an altar with a fire in a brazier."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=95)
    cx, cy = 0.05, 0.22
    # The podium, three steps all round.
    for k, (w, d) in enumerate(((2.7, 2.5), (2.52, 2.32), (2.34, 2.14))):
        z0, z1 = k * 0.11, (k + 1) * 0.11
        box((w, d, 0.11), (cx, cy, (z0 + z1) / 2), m["marble"] if k else tint(m["stone"], 0.85))
        for wall, a, b in ((Wall("-y", cy - d / 2), cx - w / 2, cx + w / 2), (Wall("-x", cx - w / 2), cy - d / 2, cy + d / 2)):
            masonry(wall, a, b, z0, z1, m["marble"] if k else m["stone"], block=(0.34, 0.11), proud=0.008, gap=0.01, seed=95 + k, shade=0.05)
    Z = 0.33
    W, D = 2.14, 1.94
    # The cella inside the colonnade.
    front, left = _med_walls(m, cx + 0.05, cy + 0.12, 1.3, 1.34, Z, Z + 1.36, seed=96, holes_front=((cx - 0.22, cx + 0.32, Z, Z + 0.9),))
    door = Wall("-y", cy + 0.12 - 0.67)
    _door(m, door, cx + 0.05, w=0.42, h=0.86, z0=Z, frame="marble", planks=2, step=None)
    for k in range(2):
        for zz in (0.3, 0.6):
            sphere(0.016, door.pt(cx + 0.05 + (k - 0.5) * 0.2, Z + 0.86 * zz, 0.03), m["gold"], subdiv=1)
    for s in (-1, 1):
        _wall_banner(m, door, cx + 0.05 + s * 0.42, Z + 1.25, w=0.2, h=0.7)
    # Columns: six across the front, a row down the left, and the back corners.
    CH = 1.46
    xs = [cx - W / 2 + 0.12 + k * (W - 0.24) / 5 for k in range(6)]
    fy, by = cy - D / 2 + 0.1, cy + D / 2 - 0.1
    _columns(m, xs, fy, CH, z0=Z, radius=0.08)
    _columns(m, xs[:1] + xs[-1:], by, CH, z0=Z, radius=0.08)
    for k in range(1, 4):
        _columns(m, [xs[0]], fy + k * (by - fy) / 4, CH, z0=Z, radius=0.08)
    # Entablature: architrave, a team frieze with triglyphs, a cornice.
    ez = Z + CH + 0.02
    box((W, D, 0.12), (cx, cy, ez + 0.06), m["marble"])
    box((W - 0.02, D - 0.02, 0.14), (cx, cy, ez + 0.19), m["team"])
    for k in range(11):
        Wall("-y", cy - D / 2 + 0.01).box(cx - W / 2 + 0.06 + k * (W - 0.12) / 10, ez + 0.19, 0.05, 0.14, 0.012, m["marble"], bevel=False)
    for k in range(9):
        Wall("-x", cx - W / 2 + 0.01).box(cy - D / 2 + 0.06 + k * (D - 0.12) / 8, ez + 0.19, 0.05, 0.14, 0.012, m["marble"], bevel=False)
    box((W + 0.1, D + 0.1, 0.05), (cx, cy, ez + 0.285), m["marble"])
    rz = ez + 0.31
    # Team hangings between the outer columns of the front.
    for k in (0, 4):
        _wall_banner(m, Wall("-y", fy), (xs[k] + xs[k + 1]) / 2, ez - 0.04, w=0.18, h=0.62, out=-0.02)
    roof = _root(cx, cy, rz, math.radians(90))
    tiled_gable(D + 0.04, W + 0.04, 0.5, (0, 0, 0), m["roof_tile"], style="barrel", overhang=0.08, thickness=0.05, end_mat=m["marble"], trim=m["marble"], seed=95, parent=roof)
    # The pediment: a raking cornice, a gilt roundel with laurel sprays.
    ped = Wall("-y", cy - D / 2 - 0.02)
    _round_shield(m, ped, cx, rz + 0.17, r=0.09, boss="gold")
    for s in (-1, 1):
        for k in range(4):
            sphere(0.03, ped.pt(cx + s * (0.14 + k * 0.08), rz + 0.15 - k * 0.025, 0.02), m["olive"], scale=(1.4, 1, 0.8), subdiv=1)
    fy_edge = cy - D / 2 - 0.09
    for (x, z, r) in ((cx, rz + 0.58, 0.07), (cx - W / 2 - 0.04, rz + 0.05, 0.05), (cx + W / 2 + 0.04, rz + 0.05, 0.05)):
        cylinder(0.03, 0.08, (x, fy_edge, z - 0.04), m["marble"], verts=8)
        sphere(r, (x, fy_edge, z + 0.02), m["gold"], subdiv=2)
    # Before the steps: an altar with a fire in a bronze brazier.
    ax, ay = cx - 0.05, -1.28
    box((0.5, 0.3, 0.06), (ax, ay, 0.03), m["stone"])
    box((0.42, 0.24, 0.26), (ax, ay, 0.19), m["marble"])
    alt = Wall("-y", ay - 0.12)
    alt.box(ax, 0.2, 0.32, 0.12, 0.012, m["team"], bevel=False)
    alt.box(ax, 0.2, 0.26, 0.06, 0.012, m["gold"], out=0.012, bevel=False)
    box((0.48, 0.3, 0.04), (ax, ay, 0.34), m["marble"])
    bronze = tint(m["gold"], 0.6, warm=0.1)
    cylinder(0.05, 0.05, (ax, ay, 0.385), bronze, verts=12, radius_top=0.03)
    cylinder(0.07, 0.06, (ax, ay, 0.44), bronze, verts=14, radius_top=0.11)
    sphere(0.085, (ax, ay, 0.48), _glow()[0], scale=(1, 1, 0.45), subdiv=1)
    sphere(0.05, (ax, ay, 0.52), _glow()[1], scale=(1, 1, 0.9), subdiv=1)
    # Tall bronze tripods, cypresses and a statue on a plinth.
    for x in (-0.9, 0.95):
        _brazier(m, x, -1.25, h=0.5)
    _cypress(m, -1.36, -1.3, h=1.0, seed=95)
    _cypress(m, 1.38, 1.3, h=1.05, seed=96)
    _cypress(m, -1.4, 1.25, h=0.9, seed=97)
    _olive_tree(m, 1.3, -1.25, s=0.75, seed=95)


def temple_asian():
    """A temple hall on a high stone platform: lacquered posts and paper
    screens under a double roof of curved tiles, its eaves trimmed in team
    colour, a gilt finial on the ridge and lanterns hung from the eaves;
    stairs up the front, a bronze censer, stone lanterns and a roofed gate."""
    m = BM()
    dirt_patch(1.5, 1.5, seed=97)
    hx, hy = 0.12, 0.32
    PH = 0.36
    _platform(m, hx, hy, 2.3, 1.95, PH, seed=97)
    # Stairs up the front.
    sy = hy - 1.95 / 2
    for k in range(3):
        box((0.62, 0.36 - k * 0.12, PH / 3 * (k + 1)), (hx, sy - 0.18 + k * 0.06, PH / 6 * (k + 1)), m["cut_stone"])
    for s in (-1, 1):
        box((0.06, 0.38, PH + 0.08), (hx + s * 0.34, sy - 0.17, (PH + 0.08) / 2), m["stone"], rot=(0.0, 0, 0))
    _railing(m, (hx - 1.1, sy + 0.08), (hx - 0.4, sy + 0.08), z=PH)
    _railing(m, (hx + 0.4, sy + 0.08), (hx + 1.1, sy + 0.08), z=PH)
    _railing(m, (hx - 1.1, sy + 0.08), (hx - 1.1, hy + 0.9), z=PH)
    # The hall, five bays across, its middle one the doors.
    W, D = 1.66, 1.2
    Z1 = PH + 0.84
    _asian_walls(m, hx, hy + 0.08, W, D, PH, Z1, bays_front=5, bays_left=3, door_bay=2, lit=((True, 1), (True, 3), (False, 1)))
    _plaque(m, Wall("-y", hy + 0.08 - D / 2), hx, Z1 - 0.18, w=0.3, h=0.1, out=0.03)
    # The lower roof all round, and an upper storey under the main roof.
    tiled_pagoda(W, D, 0.34, (hx, hy + 0.08, Z1), m["tile_dark"], overhang=0.34, flare=0.2, ridge=W * 0.3, sag=0.1, trim=m["team"], seed=97)
    U0, U1 = Z1 + 0.22, Z1 + 0.6
    _asian_walls(m, hx, hy + 0.1, 1.16, 0.74, U0 - 0.06, U1, bays_front=3, bays_left=2, lit=((True, 1),))
    tiled_pagoda(1.16, 0.74, 0.5, (hx, hy + 0.1, U1), m["tile_dark"], overhang=0.36, flare=0.24, ridge=0.6, sag=0.12, trim=m["team"], seed=98)
    # A gilt finial on the middle of the ridge.
    fz = U1 + 0.5 + 0.06
    cylinder(0.06, 0.06, (hx, hy + 0.1, fz), m["gold"], verts=12)
    for k in range(4):
        cylinder(0.055 - k * 0.01, 0.022, (hx, hy + 0.1, fz + 0.06 + k * 0.05), m["gold"], verts=12)
    sphere(0.045, (hx, hy + 0.1, fz + 0.28), m["gold"], subdiv=2)
    cylinder(0.012, 0.12, (hx, hy + 0.1, fz + 0.37), m["gold"], verts=6)
    # Lanterns hung from the lower eave's corners.
    for (x, y) in ((hx - W / 2 - 0.2, hy + 0.08 - D / 2 - 0.2), (hx + W / 2 + 0.2, hy + 0.08 - D / 2 - 0.2), (hx - W / 2 - 0.2, hy + 0.08 + D / 2 + 0.2)):
        cylinder(0.004, 0.14, (x, y, Z1 - 0.05), m["iron"], verts=4)
        _paper_lantern(m, x, y, Z1 - 0.18, r=0.055)
    # The courtyard: a bronze censer, stone lanterns and a roofed gate.
    _ding(m, hx, -1.0, s=0.75)
    _stone_lantern(m, hx - 0.62, -1.18, s=0.9)
    _stone_lantern(m, hx + 0.62, -1.18, s=0.9)
    _path(m, [(hx, -1.48), (hx, -1.2)], seed=97, r=0.1)
    _paifang(m, hx, -1.38, w=0.56, h=0.64)
    _pine(m, -1.25, -1.2, s=0.85, seed=97)
    _pine(m, 1.3, 1.2, s=0.8, seed=98)
    _nobori(m, -1.38, 0.2, 1.4)
    _nobori(m, -1.38, -0.5, 1.4)
    _bamboo_fence(m, (1.42, -0.9), (1.42, 0.6))


# Fish ------------------------------------------------------------------------


def fish():
    """A fishing ground about a tile across, on open water: a shoal showing
    as dark shapes just under the surface inside spreading ripples, one fish
    leaping clear with a splash, and a little foam. No ground: the game
    draws the water."""
    m = BM()
    bm = boat_mats(m)
    water_cut()
    shade = paint("fish_shadow", (0.13, 0.25, 0.32), (0.08, 0.17, 0.24), scale=6, roughness=0.3)
    ripple = paint("ripple", (0.82, 0.92, 0.96), (0.62, 0.78, 0.86), scale=8, roughness=0.3)
    # Ripple rings: broken arcs of pale water.
    rng = random.Random(7)
    mb = MeshBuilder("ripples")
    for (cx, cy, r, w, gaps) in ((0.0, 0.0, 0.42, 0.022, 3), (0.02, -0.02, 0.3, 0.02, 2), (0.08, -0.05, 0.16, 0.018, 1), (-0.18, 0.16, 0.14, 0.014, 2)):
        n = 48
        cut = {int(rng.uniform(0, n)) for _ in range(gaps)}
        k = 0
        while k < n:
            if any((k + j) % n in cut for j in range(4)):
                k += 4
                continue
            a0, a1 = 2 * math.pi * k / n, 2 * math.pi * (k + 1) / n
            ring_pts = []
            for a in (a0, a1):
                for rr in (r - w / 2, r + w / 2):
                    ring_pts.append((cx + rr * math.cos(a), cy + rr * math.sin(a) * 0.98))
            p00, p01, p10, p11 = ring_pts
            lo, hi = 0.0, 0.006
            mb.hexa([(p00[0], p00[1], lo), (p01[0], p01[1], lo), (p11[0], p11[1], lo), (p10[0], p10[1], lo), (p00[0], p00[1], hi), (p01[0], p01[1], hi), (p11[0], p11[1], hi), (p10[0], p10[1], hi)], ripple)
            k += 1
    mb.finish()
    # The shoal under the surface: flat dark fish shapes.
    for (x, y, a, s) in ((-0.2, -0.12, 0.6, 1.0), (0.18, 0.16, 2.6, 0.9), (-0.05, 0.24, 1.9, 0.8), (0.24, -0.2, -0.4, 0.85), (-0.27, 0.06, 1.2, 0.7)):
        root = _root(x, y, 0.006, a)
        sphere(0.085 * s, (0, 0, 0), shade, scale=(1.0, 0.36, 0.06), subdiv=2, parent=root)
        cylinder(0.042 * s, 0.008, (-0.1 * s, 0, 0), shade, verts=3, rot=(0, 0, math.pi), parent=root).scale = (1.0, 0.8, 1.0)
    # A dorsal fin cutting the surface, with a little wake.
    cylinder(0.03, 0.05, (-0.22, -0.02, 0.02), tint(bm["fish"], 0.6), verts=3, radius_top=0.002, rot=(0, 0, 0.4)).scale = (1.4, 0.3, 1.0)
    for k in range(3):
        sphere(0.02 - k * 0.004, (-0.18 - k * 0.04, -0.035 - k * 0.012, 0.0), bm["foam"], scale=(1.6, 0.8, 0.3), subdiv=1)
    # A fish leaping in an arc, spray where it broke the surface.
    back = paint("fish_back", (0.22, 0.38, 0.4), (0.12, 0.24, 0.28), scale=10, roughness=0.35, metallic=0.2)
    fin = paint("fish_fin", (0.86, 0.5, 0.32), (0.64, 0.32, 0.18), scale=8)
    leap = _root(0.04, -0.02, 0.2, math.radians(-30))
    leap.rotation_euler = (0, math.radians(-26), math.radians(-30))
    sphere(0.12, (0, 0, 0), bm["fish"], scale=(1.0, 0.33, 0.38), subdiv=3, parent=leap)
    sphere(0.108, (-0.004, 0, 0.016), back, scale=(1.0, 0.27, 0.24), subdiv=3, parent=leap)  # dark back
    sphere(0.1, (0.006, 0, -0.018), tint(bm["fish"], 1.2), scale=(0.92, 0.25, 0.2), subdiv=2, parent=leap)  # pale belly
    tail = cylinder(0.07, 0.07, (-0.15, 0, 0.0), fin, verts=4, radius_top=0.001, rot=(0, math.radians(-90), 0), parent=leap)
    tail.scale = (1.0, 0.2, 1.0)
    cylinder(0.035, 0.05, (-0.01, 0, 0.048), fin, verts=3, radius_top=0.002, parent=leap).scale = (1.4, 0.3, 1.0)
    for side in (-1, 1):
        sphere(0.014, (0.085, side * 0.03, 0.01), m["window"], subdiv=1, parent=leap)
        box((0.04, 0.012, 0.02), (0.02, side * 0.035, -0.025), fin, rot=(side * 0.5, 0.3, 0), parent=leap)
    for k in range(7):
        a = 2 * math.pi * k / 7
        sphere(0.018, (0.19 + 0.08 * math.cos(a), -0.08 + 0.06 * math.sin(a), 0.03 + 0.035 * (k % 3)), bm["foam"], subdiv=1)
    for k in range(5):
        sphere(0.012, (-0.03 - 0.03 * k, 0.03 + 0.01 * k, 0.07 + 0.04 * math.sin(k)), bm["foam"], subdiv=1)  # drops from the tail
    crown = sphere(0.075, (0.19, -0.08, 0.0), bm["foam"], scale=(1.4, 1.1, 0.35), subdiv=2)
    lumpy(crown, strength=0.015, size=0.03, seed=3)
    # Patches of foam.
    for k, (x, y, r) in enumerate(((0.32, 0.05, 0.035), (-0.08, -0.33, 0.03), (-0.34, -0.2, 0.025))):
        f = sphere(r, (x, y, 0.0), bm["foam"], scale=(1.6, 1.0, 0.3), subdiv=2)
        lumpy(f, strength=0.008, size=0.02, seed=k)
    # Built a little small; grow it to fill about a tile.
    grow = empty("grow")
    for obj in list(bpy.context.scene.objects):
        if obj is not grow and obj.parent is None and obj.type not in ("CAMERA", "LIGHT"):
            obj.parent = grow
    grow.scale = (FISH_SCALE,) * 3


FISH_SCALE = 1.35


# Castles ----------------------------------------------------------------------
#
# 4 x 4 tiles, like a town center. The camera looks from the -X/-Y corner, so
# the gate is on the -Y wall and the keep stands back toward +X/+Y.


def _merlons(m, a, b, z, mat, depth=0.1, size=0.13, gap=0.09, h=0.13, skip=()):
    """Merlons along the straight run from `a` to `b` (x, y) at height `z`:
    blocks `size` long with `gap`s between, none within the (u0, u1) spans
    of `skip`, measured along the run from `a`."""
    (ax, ay), (bx, by) = a, b
    length = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    n = max(1, int((length + gap) / (size + gap)))
    pitch = length / n
    mb = MeshBuilder("merlons")
    shades = variants(mat, 0.05)
    for k in range(n):
        u = pitch * (k + 0.5)
        if any(u0 <= u <= u1 for u0, u1 in skip):
            continue
        t = u / length
        mb.box((ax + (bx - ax) * t, ay + (by - ay) * t, z + h / 2), (min(size, pitch - 0.03), depth, h), shades[k % len(shades)], rot=(0, 0, ang))
    return mb.finish()


def _merlon_ring(m, x, y, r, z, mat, n=10, h=0.13, depth=0.08):
    """Merlons round the top of a round tower."""
    mb = MeshBuilder("merlon_ring")
    w = 2 * math.pi * r / n * 0.55
    for k in range(n):
        a = 2 * math.pi * (k + 0.5) / n
        mb.box((x + (r - depth / 2) * math.cos(a), y + (r - depth / 2) * math.sin(a), z + h / 2), (depth, w, h), mat, rot=(0, 0, a))
    return mb.finish()


def _tower_top(m, x, y, r, z, mat="stone", roof=None, roof_h=0.6, n=10):
    """A round tower's crown: a corbelled parapet with merlons and, if
    `roof` is given, a cone of that material inside it with a gilt knob."""
    cylinder(r + 0.05, 0.1, (x, y, z + 0.05), tint(m[mat], 0.85), verts=20)
    for k in range(n):
        a = 2 * math.pi * k / n
        box((0.05, 0.05, 0.08), (x + (r + 0.01) * math.cos(a), y + (r + 0.01) * math.sin(a), z - 0.04), m["dark_stone"], rot=(0, 0, a))
    _merlon_ring(m, x, y, r + 0.05, z + 0.1, m[mat], n=n)
    if roof is not None:
        cylinder(r + 0.02, roof_h, (x, y, z + 0.1 + roof_h / 2), m[roof], verts=18, radius_top=0.015)
        sphere(0.03, (x, y, z + 0.12 + roof_h), m["gold"], subdiv=1)


def _battlements(m, x, y, w, z, mat, size=0.12, gap=0.08, h=0.13, skip_front=()):
    """Merlons round the top of a square block `w` across centred on (x, y)."""
    e = w / 2 - 0.05
    _merlons(m, (x - w / 2, y - e), (x + w / 2, y - e), z, mat, size=size, gap=gap, h=h, skip=skip_front)
    _merlons(m, (x - e, y - w / 2), (x - e, y + w / 2), z, mat, size=size, gap=gap, h=h)
    _merlons(m, (x - w / 2, y + e), (x + w / 2, y + e), z, mat, size=size, gap=gap, h=h)
    _merlons(m, (x + e, y - w / 2), (x + e, y + w / 2), z, mat, size=size, gap=gap, h=h)


def _portcullis(m, wall, u, z0, w, h):
    """A dark gate passage under a round head, with an iron portcullis half
    raised in it."""
    wall.box(u, z0 + h / 2, w, h, 0.02, m["window"], out=-0.012, bevel=False)
    _arch(wall, u, z0 + h, 0.003, w / 2, 0.02, m["window"], out=-0.012)
    for k in range(5):
        wall.box(u - w / 2 + w * (k + 0.5) / 5, z0 + h * 0.62, 0.018, h * 0.76, 0.015, m["iron"], out=-0.004, bevel=False)
    for zz in (0.45, 0.75, 0.98):
        wall.box(u, z0 + h * zz, w, 0.018, 0.015, m["iron"], out=-0.002, bevel=False)


def castle():
    """A stone castle: a crenellated curtain wall with round towers under
    slate cones at its corners, a gatehouse between two drum towers with a
    portcullis and a team banner, and behind it a tall square keep with
    corner turrets, banners and its flag."""
    m = BM()
    dirt_patch(2.0, 2.0, seed=61)
    S, T, H = 1.6, 0.22, 0.92
    stone = m["stone"]
    core = tint(stone, 0.78)
    # The curtain wall, with a wall walk behind its merlons.
    for cx, cy, w, d in ((0, -S + T / 2, 2 * S, T), (0, S - T / 2, 2 * S, T), (-S + T / 2, 0, T, 2 * S), (S - T / 2, 0, T, 2 * S)):
        box((w, d, H), (cx, cy, H / 2), core)
    gx, gate_w = -0.1, 0.42
    front, left = Wall("-y", -S), Wall("-x", -S)
    masonry(front, -S, S, 0.0, H, stone, block=(0.26, 0.11), seed=61, holes=((gx - 0.62, gx + 0.62, 0.0, H + 0.3),))
    masonry(left, -S, S, 0.0, H, stone, block=(0.26, 0.11), seed=62)
    edge = S - 0.05
    _merlons(m, (-S, -edge), (S, -edge), H, stone, skip=((S + gx - 0.7, S + gx + 0.7),))
    _merlons(m, (-edge, -S), (-edge, S), H, stone)
    _merlons(m, (-S, edge), (S, edge), H, stone)
    _merlons(m, (edge, -S), (edge, S), H, stone)
    # Arrow slits along the walls the camera sees.
    for u in (-1.05, 0.95):
        front.box(u, H * 0.55, 0.045, 0.2, 0.02, m["window"], out=-0.006, bevel=False)
    for u in (-0.6, 0.55):
        left.box(u, H * 0.55, 0.045, 0.2, 0.02, m["window"], out=-0.006, bevel=False)
    # Round towers at the corners.
    for k, (x, y) in enumerate(((-S, -S), (S, -S), (-S, S), (S, S))):
        top = 1.32
        _round_tower(m, x, y, 0.38, 0.0, top, mat="stone", seed=63 + k, block=(0.22, 0.11))
        _tower_top(m, x, y, 0.38, top, roof="slate", roof_h=0.62 if k else 0.5)
        for a in (math.radians(200), math.radians(250)):
            _slit(m, x, y, 0.38, a, top * 0.62, w=0.05, h=0.18, lit=False)

    # The gatehouse: a block over the gate between two drum towers.
    box((0.86, 0.5, 1.2), (gx, -S + 0.17, 0.6), core)
    gate = Wall("-y", -S - 0.08)
    masonry(gate, gx - 0.43, gx + 0.43, 0.0, 1.2, stone, block=(0.24, 0.11), seed=67, holes=((gx - gate_w / 2 - 0.03, gx + gate_w / 2 + 0.03, 0.0, 0.42 + gate_w / 2 + 0.1),))
    _portcullis(m, gate, gx, 0.0, gate_w, 0.42)
    _arch(gate, gx, 0.42, gate_w / 2, gate_w / 2 + 0.09, 0.05, m["cut_stone"])
    for s in (-1, 1):
        gate.box(gx + s * (gate_w / 2 + 0.045), 0.21, 0.09, 0.42, 0.05, m["cut_stone"])
    _merlons(m, (gx - 0.43, -S - 0.03), (gx + 0.43, -S - 0.03), 1.2, stone, size=0.12, gap=0.08)
    _wall_banner(m, gate, gx, 1.1, w=0.22, h=0.36, out=0.0)
    for s in (-1, 1):
        x = gx + s * 0.58
        _round_tower(m, x, -S - 0.02, 0.27, 0.0, 1.3, mat="stone", seed=68 + s, block=(0.2, 0.11))
        _tower_top(m, x, -S - 0.02, 0.27, 1.3, n=8)
        _slit(m, x, -S - 0.02, 0.27, math.radians(270), 0.75, w=0.05, h=0.18, lit=True)
    _path(m, [(gx, -S - 0.2), (gx + 0.05, -1.98)], seed=61, r=0.09)

    # The keep, back and to the right, standing over everything.
    kx, ky, kw, kh = 0.35, 0.4, 1.3, 2.35
    box((kw, kw, kh), (kx, ky, kh / 2), core)
    kfront, kleft = Wall("-y", ky - kw / 2), Wall("-x", kx - kw / 2)
    for wall, a, b, seed in ((kfront, kx - kw / 2, kx + kw / 2, 71), (kleft, ky - kw / 2, ky + kw / 2, 72)):
        masonry(wall, a, b, 0.0, kh, stone, block=(0.26, 0.12), seed=seed)
        wall.box((a + b) / 2, kh - 0.06, b - a + 0.08, 0.06, 0.06, m["dark_stone"])  # string course
        for u in (a + 0.3, b - 0.3):
            _window(m, wall, u, 1.55, w=0.11, h=0.24, frame="cut_stone", shutters=False, mullion=False, lit=wall is kleft, arch=True, sill="cut_stone")
        _wall_banner(m, wall, (a + b) / 2, 2.12, w=0.26, h=0.62, out=0.0)
    quoins(kx - kw / 2, ky - kw / 2, 0.0, kh, m["cut_stone"], course=0.15, proud=0.02, seed=73)
    # Battlements round its roof, turrets at its corners.
    _battlements(m, kx, ky, kw, kh, stone)
    box((kw - 0.2, kw - 0.2, 0.04), (kx, ky, kh + 0.02), m["dark_stone"])
    for dx in (-1, 1):
        for dy in (-1, 1):
            tx, ty = kx + dx * (kw / 2 - 0.02), ky + dy * (kw / 2 - 0.02)
            _round_tower(m, tx, ty, 0.17, kh - 0.4, kh + 0.3, mat="stone", seed=74 + dx + 2 * dy, block=(0.16, 0.1))
            cylinder(0.2, 0.42, (tx, ty, kh + 0.3 + 0.21), m["slate"], verts=14, radius_top=0.012)
    _flag(m, kx, ky, kh + 0.02, pole=0.85, w=0.48, h=0.3)

    # Before the walls: a few barrels and a crate by the gate.
    _barrel(m, gx + 0.45, -1.86, r=0.07, h=0.18)
    _barrel(m, gx + 0.6, -1.9, r=0.065, h=0.17)
    _crate(m, gx - 0.5, -1.88, s=0.14, rot=0.3)


def castle_mediterranean():
    """A fortress of dressed sandstone: a crenellated curtain wall with
    square towers at three corners and a great round tower at the fourth,
    a gate under a marble arch with team banners either side, and in the
    courtyard a barrel-tiled hall behind a colonnade; cypresses and
    amphorae outside."""
    m = BM()
    dirt_patch(2.0, 2.0, seed=81)
    m["sand"] = paint("castle_sandstone", (0.88, 0.76, 0.56), (0.7, 0.57, 0.39), scale=6)
    sand = m["sand"]
    S, T, H = 1.6, 0.24, 1.0
    core = tint(sand, 0.8)
    for cx, cy, w, d in ((0, -S + T / 2, 2 * S, T), (0, S - T / 2, 2 * S, T), (-S + T / 2, 0, T, 2 * S), (S - T / 2, 0, T, 2 * S)):
        box((w, d, H), (cx, cy, H / 2), core)
    gx, gate_w = 0.1, 0.46
    front, left = Wall("-y", -S), Wall("-x", -S)
    masonry(front, -S, S, 0.08, H - 0.04, sand, block=(0.32, 0.12), proud=0.01, seed=81, holes=((gx - 0.42, gx + 0.42, 0.0, H + 0.3),), shade=0.05)
    masonry(left, -S, S, 0.08, H - 0.04, sand, block=(0.32, 0.12), proud=0.01, seed=82, shade=0.05)
    for wall in (front, left):
        wall.box(0.0, 0.05, 2 * S + 0.04, 0.1, 0.06, m["stone"])
        wall.box(0.0, H - 0.02, 2 * S + 0.06, 0.05, 0.05, m["stone"])
    edge = S - 0.05
    big = dict(size=0.16, gap=0.1, h=0.15)
    _merlons(m, (-S, -edge), (S, -edge), H + 0.02, sand, skip=((S + gx - 0.5, S + gx + 0.5),), **big)
    _merlons(m, (-edge, -S), (-edge, S), H + 0.02, sand, **big)
    _merlons(m, (-S, edge), (S, edge), H + 0.02, sand, **big)
    _merlons(m, (edge, -S), (edge, S), H + 0.02, sand, **big)
    # The gate: a deep round arch, its doors of studded timber.
    box((0.84, 0.3, H + 0.3), (gx, -S + 0.11, (H + 0.3) / 2), core)
    gate = Wall("-y", -S - 0.04)
    masonry(gate, gx - 0.42, gx + 0.42, 0.0, H + 0.3, sand, block=(0.3, 0.12), seed=83, holes=((gx - gate_w / 2 - 0.02, gx + gate_w / 2 + 0.02, 0.0, 0.5 + gate_w / 2 + 0.1),), shade=0.05)
    gate.box(gx, 0.25, gate_w, 0.5, 0.02, m["door"], out=-0.01)
    _arch(gate, gx, 0.5, 0.003, gate_w / 2, 0.02, m["door"], out=-0.01)
    gate.box(gx, 0.25, 0.012, 0.5, 0.01, m["iron"], out=0.012, bevel=False)
    for zz in (0.12, 0.38):
        gate.box(gx, zz, gate_w, 0.02, 0.012, m["iron"], out=0.012, bevel=False)
    _arch(gate, gx, 0.5, gate_w / 2, gate_w / 2 + 0.1, 0.05, m["marble"])
    for s in (-1, 1):
        gate.box(gx + s * (gate_w / 2 + 0.05), 0.25, 0.1, 0.5, 0.05, m["marble"])
    _merlons(m, (gx - 0.42, -S - 0.02), (gx + 0.42, -S - 0.02), H + 0.3, sand, size=0.14, gap=0.08, h=0.14)
    gate.box(gx, H + 0.2, 0.86, 0.05, 0.03, m["team"], bevel=False)  # a painted band
    for s in (-1, 1):
        _wall_banner(m, front, gx + s * 0.66, H - 0.1, w=0.18, h=0.55, out=0.0)
    _path(m, [(gx, -S - 0.2), (gx - 0.05, -1.98)], seed=81, r=0.1)

    # Square towers at three corners, a great round tower at the back.
    for k, (x, y) in enumerate(((-S, -S), (S, -S), (-S, S))):
        w, top = 0.64, 1.42
        tf, tl = _ashlar_block(m, x, y, w, w, 0.0, top, mat="sand", seed=84 + k, cornice=False)
        for wall, a, b in ((tf, x - w / 2, x + w / 2), (tl, y - w / 2, y + w / 2)):
            wall.box((a + b) / 2, top * 0.65, 0.05, 0.2, 0.02, m["window"], out=-0.006, bevel=False)
            wall.box((a + b) / 2, top - 0.03, b - a + 0.06, 0.06, 0.05, m["stone"])
        _battlements(m, x, y, w, top, sand, size=0.12, gap=0.08, h=0.14)
    rx, ry, rr, rtop = S - 0.08, S - 0.08, 0.62, 2.45
    _round_tower(m, rx, ry, rr, 0.0, rtop, mat="sand", seed=88, block=(0.26, 0.12))
    for a in (math.radians(190), math.radians(225), math.radians(260)):
        _slit(m, rx, ry, rr, a, 1.1, w=0.06, h=0.22, lit=a == math.radians(225))
        _slit(m, rx, ry, rr, a, 1.85, w=0.06, h=0.22, lit=False)
    ring(rr + 0.01, 0.025, (rx, ry, 1.45), m["stone"], segments=28)
    _tower_top(m, rx, ry, rr, rtop, mat="sand", n=14)
    _flag(m, rx, ry, rtop + 0.1, pole=0.8, w=0.46, h=0.28)

    # The hall in the courtyard, under barrel tiles, its colonnade facing
    # the gate.
    hx, hy, hw, hd = -0.3, 0.45, 1.6, 0.9
    hfront, hleft = _med_walls(m, hx, hy, hw, hd, 0.0, 1.45, mat="plaster", seed=89, courses=False)
    for u in (hx - 0.45, hx, hx + 0.45):
        _window(m, hfront, u, 1.2, w=0.12, h=0.2, frame="stone", shutters=False, mullion=False, arch=True, lit=u == hx)
    tiled_hip(hw, hd, 0.34, (hx, hy, 1.46), m["roof_tile"], style="barrel", overhang=0.12, ridge=0.6, trim=m["team"], seed=89)
    _columns(m, [hx - 0.6, hx - 0.2, hx + 0.2, hx + 0.6], hy - hd / 2 - 0.22, 0.95, z0=0.0, radius=0.05)
    box((hw, 0.3, 0.08), (hx, hy - hd / 2 - 0.15, 0.99), m["marble"])
    _cypress(m, -1.86, 0.25, h=1.05, seed=81)
    _cypress(m, 0.95, -1.86, h=0.9, seed=82)
    for k, (x, y) in enumerate(((-0.62, -1.82), (-0.5, -1.9), (-0.72, -1.92))):
        _amphora(m, x, y, h=0.24 - 0.03 * (k % 2))


def castle_asian():
    """A castle on a battered stone base: a white keep of three storeys
    under curved, flaring tile roofs with team eaves and gilt ridge ends, a
    lower wing beside it, and a white wall with a tiled coping round the
    courtyard, its roofed gate flanked by stone lanterns and banners."""
    m = BM()
    dirt_patch(2.0, 2.0, seed=91)
    white = tint(m["paper"], 1.02)
    S, WH, WT = 1.7, 0.48, 0.14
    gx = -0.1

    # The courtyard wall: low and white on a stone footing, under a coping
    # of dark tiles; the front split round the gate.
    runs = (
        ((-S, -S + WT / 2), (gx - 0.36, -S + WT / 2)),
        ((gx + 0.36, -S + WT / 2), (S, -S + WT / 2)),
        ((-S, S - WT / 2), (S, S - WT / 2)),
        ((-S + WT / 2, -S), (-S + WT / 2, S)),
        ((S - WT / 2, -S), (S - WT / 2, S)),
    )
    for k, ((ax, ay), (bx, by)) in enumerate(runs):
        length = math.hypot(bx - ax, by - ay)
        ang = math.atan2(by - ay, bx - ax)
        cx, cy = (ax + bx) / 2, (ay + by) / 2
        box((length, WT, WH), (cx, cy, WH / 2), white, rot=(0, 0, ang))
        box((length + 0.01, WT + 0.02, 0.12), (cx, cy, 0.06), m["stone"], rot=(0, 0, ang))
        root = _root(cx, cy, WH, ang)
        tiled_gable(length, WT, 0.08, (0, 0, 0), m["tile_dark"], overhang=0.06, thickness=0.025, seed=91 + k, parent=root)
    front = Wall("-y", -S)
    for u in (-1.2, 0.8):
        front.box(u, WH * 0.6, 0.12, 0.1, 0.02, m["window"], out=-0.004, bevel=False)  # gun ports
    # The gate: posts and a little curved roof over a pair of doors.
    for s in (-1, 1):
        cylinder(0.05, 0.68, (gx + s * 0.34, -S + WT / 2, 0.34), m["timber"], verts=10)
    box((0.66, 0.1, 0.06), (gx, -S + WT / 2, 0.62), m["timber"])
    for s in (-1, 1):
        box((0.32, 0.04, 0.56), (gx + s * 0.16, -S + WT / 2 + 0.03, 0.3), m["timber"])
        for zz in (0.18, 0.42):
            sphere(0.012, (gx + s * 0.16, -S + WT / 2, zz), m["gold"], subdiv=1)
    tiled_pagoda(0.8, 0.36, 0.2, (gx, -S + WT / 2, 0.68), m["tile_dark"], overhang=0.12, flare=0.08, ridge=0.5, sag=0.05, trim=m["team"], seed=94)

    # The keep's base: battered stone, in courses stepping in as it rises.
    kx, ky = 0.35, 0.4
    courses = 5
    bh = 0.6
    for k in range(courses):
        w = 1.86 - 0.07 * k
        z0, z1 = bh * k / courses, bh * (k + 1) / courses
        box((w, w, z1 - z0), (kx, ky, (z0 + z1) / 2), tint(m["stone"], 0.8))
        for wall, a, b in ((Wall("-y", ky - w / 2), kx - w / 2, kx + w / 2), (Wall("-x", kx - w / 2), ky - w / 2, ky + w / 2)):
            masonry(wall, a, b, z0, z1, m["stone"], block=(0.3, z1 - z0), seed=95 + k, rough=0.35)

    # Three storeys of white walls, each under its own flaring roof.
    storeys = ((1.38, 0.66, 0.44), (1.04, 0.58, 0.38), (0.72, 0.5, 0.34))
    z = bh
    for k, (w, h, roof_h) in enumerate(storeys):
        box((w, w, h), (kx, ky, z + h / 2), white)
        sf, sl = Wall("-y", ky - w / 2), Wall("-x", kx - w / 2)
        for wall, a, b in ((sf, kx - w / 2, kx + w / 2), (sl, ky - w / 2, ky + w / 2)):
            wall.box((a + b) / 2, z + 0.05, b - a + 0.02, 0.1, 0.02, m["tile_dark"], bevel=False)  # dark skirting
            n = 3 if k < 2 else 2
            for i in range(n):
                u = a + (b - a) * (i + 0.5) / n
                lit = (k + i) % 3 == 1
                wall.box(u, z + h * 0.58, 0.15, 0.16, 0.02, m["lit"] if lit else m["window"], out=-0.004, bevel=False)
                for j in range(4):
                    wall.box(u - 0.06 + 0.04 * j, z + h * 0.58, 0.012, 0.16, 0.014, m["timber"], out=0.0, bevel=False)
        z += h
        tiled_pagoda(w, w, roof_h, (kx, ky, z), m["tile_dark"], overhang=0.26 - 0.03 * k, flare=0.2 - 0.03 * k, ridge=0.3 if k == 2 else 0.2, trim=m["team"], seed=96 + k)
        if k < 2:
            # A gable over the roof's front slope, as on the great keeps.
            tiled_gable(w * 0.42, 0.3, 0.2, (kx, ky - w / 2 + 0.05, z + 0.05), m["tile_dark"], overhang=0.05, end_mat=white, trim=m["team"], seed=99 + k)
        z += roof_h * 0.4
    top = z + storeys[-1][2] * 0.6
    for s in (-1, 1):
        # Golden fish on the ridge ends.
        sphere(0.05, (kx + s * 0.17, ky, top + 0.06), m["gold"], scale=(0.6, 0.6, 1.4), subdiv=2)

    # A lower wing to the left, on its own stone base.
    wx, wy, ww, wd = -0.95, 0.7, 0.72, 1.15
    _platform(m, wx, wy, ww + 0.1, wd + 0.1, 0.3, seed=97)
    box((ww, wd, 0.48), (wx, wy, 0.54), white)
    wf, wl = Wall("-y", wy - wd / 2), Wall("-x", wx - ww / 2)
    for u in (wy - 0.28, wy + 0.28):
        wl.box(u, 0.58, 0.14, 0.14, 0.02, m["window"], out=-0.004, bevel=False)
    wf.box(wx, 0.58, 0.14, 0.14, 0.02, m["lit"], out=-0.004, bevel=False)
    root = _root(wx, wy, 0.78, math.radians(90))
    tiled_pagoda(wd, ww, 0.3, (0, 0, 0), m["tile_dark"], overhang=0.12, flare=0.1, ridge=0.5, trim=m["team"], seed=98, parent=root)

    # The courtyard: banners, stone lanterns and a pine.
    _nobori(m, -1.45, -1.45, 1.5)
    _nobori(m, 1.4, -1.45, 1.5)
    _stone_lantern(m, gx - 0.58, -1.88, s=0.7)
    _stone_lantern(m, gx + 0.58, -1.88, s=0.7)
    _pine(m, -1.3, -0.55, s=0.9, seed=91)
