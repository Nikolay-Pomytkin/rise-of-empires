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
    """Rigid-part rig: pose() sets limb rotations per animation frame.

    Parts hang off three kinds of parent so they move with the animation: the
    body (torso, head, hat, belt), the hip pivots (legs and feet) and the
    shoulder pivots (sleeves, hands and the tool). Cloth that takes the
    player's colour uses the `team` material; trims stay a fixed colour so
    they read against any team colour.
    """

    HIP_Z = 0.5
    SHOULDER_Z = 0.93

    def __init__(self, culture="european"):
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
        self.hair = paint("cit_hair_black", (0.14, 0.12, 0.12), (0.07, 0.06, 0.06)) if asian else m["hair"]
        self._torso(m)
        self._head(m)
        self._legs(m)
        self._arms(m)
        self._tool(m)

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
            p = empty(f"shoulder{side}", (0, 0.205 * side, self.SHOULDER_Z), parent=self.body)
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


def _wheat_row(m, x, y, length, seed, width=0.15, height=0.17):
    """A row of standing wheat: a lumpy body with paler ears on top."""
    row = sphere(0.5, (x, y, 0.04), m["wheat"], scale=(length, width, height * 2.2), subdiv=4)
    lumpy(row, strength=0.035, size=0.04, seed=seed)
    rng = random.Random(seed)
    ears = tint(m["wheat"], 1.14, warm=0.05)
    n = int(length / 0.09)
    for k in range(n):
        ex = x - length / 2 + 0.06 + (length - 0.12) * k / (n - 1)
        sphere(0.028, (ex, y + rng.uniform(-0.03, 0.03), 0.04 + height + rng.uniform(-0.02, 0.01)), ears, scale=(0.8, 0.8, 1.6), subdiv=1)


def _stook(m, x, y, seed=0):
    """Sheaves of cut wheat stood together to dry."""
    body = cylinder(0.09, 0.26, (x, y, 0.13), m["wheat"], verts=9, radius_top=0.035)
    lumpy(body, strength=0.02, size=0.05, seed=seed)
    ring(0.055, 0.012, (x, y, 0.17), m["rope"], segments=10)
    tuft = sphere(0.06, (x, y, 0.28), tint(m["wheat"], 1.12), scale=(1, 1, 0.8), subdiv=1)
    lumpy(tuft, strength=0.02, size=0.04, seed=seed + 1)


def _scarecrow(m, x, y, rot=0.0):
    root = _root(x, y, 0.0, rot)
    cylinder(0.02, 0.7, (0, 0, 0.35), m["wood"], verts=8, parent=root)
    box((0.03, 0.46, 0.03), (0, 0, 0.5), m["wood"], parent=root)
    box((0.11, 0.2, 0.2), (0, 0, 0.45), m["team"], parent=root)  # shirt
    for s in (-1, 1):
        box((0.07, 0.1, 0.06), (0, s * 0.15, 0.5), m["team"], parent=root)  # sleeves
        sphere(0.035, (0, s * 0.24, 0.5), m["straw"], parent=root)
    box((0.12, 0.21, 0.04), (0, 0, 0.34), m["rope"], parent=root)
    sphere(0.07, (0, 0, 0.62), m["sack"], parent=root)
    cylinder(0.12, 0.015, (0, 0, 0.67), m["straw"], verts=14, parent=root)
    cylinder(0.06, 0.08, (0, 0, 0.71), m["straw"], verts=10, radius_top=0.02, parent=root)


def farm():
    """A fenced plot: wheat at the back, cabbages and pumpkins at the front,
    stooks drying, a scarecrow, a haystack with a fork in it, a full basket."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=11)
    box((1.9, 1.9, 0.04), (0, 0, 0.02), m["soil"])
    furrow = tint(m["soil"], 0.75)
    for k in range(8):
        box((1.6, 0.05, 0.025), (0.05, -0.8 + k * 0.23 + 0.115, 0.045), furrow, bevel=False)
    for i in range(4):
        _wheat_row(m, 0.05, 0.05 + i * 0.23, 1.55, seed=i)
    # Vegetable rows at the front.
    rng = random.Random(11)
    for k in range(7):
        x = -0.62 + k * 0.2
        s = sphere(0.06, (x, -0.32, 0.09), m["cabbage"], scale=(1, 1, 0.8), subdiv=2)
        lumpy(s, strength=0.015, size=0.03, seed=k)
        for a in (0.4, 2.5, 4.4):
            sphere(0.04, (x + 0.05 * math.cos(a), -0.32 + 0.05 * math.sin(a), 0.06), tint(m["cabbage"], 0.8), scale=(1.3, 1.3, 0.4), subdiv=1)
    for k in range(4):
        x = -0.55 + k * 0.34 + rng.uniform(-0.04, 0.04)
        sphere(0.075, (x, -0.58, 0.1), m["pumpkin"], scale=(1.1, 1.1, 0.8), subdiv=2)
        cylinder(0.012, 0.04, (x, -0.58, 0.17), m["leaf"], verts=5)
        sphere(0.06, (x + 0.09, -0.56, 0.06), m["leaf"], scale=(1.2, 1.0, 0.35), subdiv=1)
    for (x, y) in ((0.55, -0.78), (0.78, -0.62)):
        _stook(m, x, y, seed=int(x * 10))
    # Rail fence round the plot, with an open gate at the front.
    _fence(m, (-0.95, -0.95), (-0.95, 0.95), posts=5)
    _fence(m, (-0.95, 0.95), (0.95, 0.95), posts=5)
    _fence(m, (0.95, 0.95), (0.95, -0.95), posts=5)
    _fence(m, (-0.95, -0.95), (-0.22, -0.95), posts=3)
    _fence(m, (0.22, -0.95), (0.95, -0.95), posts=3)
    gate = _root(-0.22, -0.95, 0.0, math.radians(-60))
    for z in (0.12, 0.25):
        box((0.42, 0.025, 0.035), (0.21, 0, z), m["wood"], parent=gate)
    box((0.48, 0.025, 0.035), (0.21, 0, 0.18), m["wood"], rot=(0, -0.3, 0), parent=gate)
    # Haystack with a pitchfork, a scarecrow, a basket of the harvest.
    stack = sphere(0.28, (0.62, 0.62, 0.15), m["straw"], scale=(1, 1, 0.95), subdiv=3)
    lumpy(stack, strength=0.05, size=0.12, seed=4)
    root = _root(0.5, 0.5, 0.25, 0.0)
    root.rotation_euler = (0.5, -0.35, 0.0)
    cylinder(0.012, 0.6, (0, 0, 0.2), m["wood"], verts=6, parent=root)
    for dx in (-0.03, 0.0, 0.03):
        box((0.01, 0.01, 0.1), (dx, 0, 0.53), m["metal"], parent=root)
    _scarecrow(m, -0.3, 0.3, rot=math.radians(-35))
    cylinder(0.11, 0.12, (0.1, -0.78, 0.06), m["straw"], verts=12, radius_top=0.13)
    ring(0.125, 0.012, (0.1, -0.78, 0.12), m["wood"], segments=14)
    for (dx, dy, mat) in ((-0.04, 0.0, "pumpkin"), (0.05, 0.03, "cabbage"), (0.0, -0.05, "pumpkin")):
        sphere(0.05, (0.1 + dx, -0.78 + dy, 0.15), m[mat], subdiv=1)
    _pennant(m, -0.92, -0.92, 0.9)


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


def _vine_row(m, x0, x1, y, seed=0):
    """A row of grapevines trained along a wire between posts."""
    rng = random.Random(seed)
    for x in (x0, (x0 + x1) / 2, x1):
        box((0.035, 0.035, 0.36), (x, y, 0.18), m["timber"])
    box((x1 - x0, 0.008, 0.008), ((x0 + x1) / 2, y, 0.32), m["iron"], bevel=False)
    n = int((x1 - x0) / 0.12)
    for k in range(n):
        x = x0 + 0.06 + (x1 - x0 - 0.12) * k / max(n - 1, 1)
        leaf = sphere(0.08, (x, y, 0.27), m["leaf"], scale=(1.1, 0.8, 0.9), subdiv=2)
        lumpy(leaf, strength=0.03, size=0.04, seed=seed + k)
        if rng.random() < 0.6:
            sphere(0.03, (x + 0.02, y - 0.06, 0.2), m["indigo"], scale=(1, 1, 1.4), subdiv=1)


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


def farm_mediterranean():
    """A walled plot: vines at the back, wheat at the front, an olive tree,
    amphorae and a basket of grapes."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=35)
    box((1.9, 1.9, 0.04), (0, 0, 0.02), m["soil"])
    for k, y in enumerate((0.25, 0.5)):
        _vine_row(m, -0.75, 0.3, y, seed=40 + k * 10)
    for i in range(3):
        _wheat_row(m, 0.0, -0.75 + i * 0.25, 1.5, seed=40 + i)
    furrow = tint(m["soil"], 0.75)
    for k in range(4):
        box((1.6, 0.04, 0.02), (0.0, -0.875 + k * 0.25, 0.045), furrow, bevel=False)
    # Low dry-stone walls on three sides, open at the front.
    _dry_stone_wall(m, (-0.95, -0.95), (-0.95, 0.95), seed=7)
    _dry_stone_wall(m, (-0.95, 0.95), (0.95, 0.95), seed=8)
    _dry_stone_wall(m, (0.95, 0.95), (0.95, -0.95), seed=9)
    _olive_tree(m, 0.65, 0.6, seed=3)
    _amphora(m, -0.72, 0.72)
    _amphora(m, -0.55, 0.78, h=0.24)
    cylinder(0.1, 0.1, (0.55, -0.15, 0.05), m["straw"], verts=12, radius_top=0.12)
    for k in range(4):
        sphere(0.035, (0.52 + 0.04 * (k % 2), -0.15 + 0.03 * (k // 2), 0.11), m["indigo"], subdiv=1)
    _pennant(m, -0.92, -0.92, 0.9)


def farm_asian():
    """Flooded rice paddies between earth bunds, a thatched field shelter,
    a scarecrow in a straw cape and hat, and rice bales."""
    m = BM()
    dirt_patch(1.0, 1.0, seed=36)
    box((1.9, 1.9, 0.06), (0, 0, 0.03), m["soil"])
    rng = random.Random(36)
    # Four paddies split by raised bunds.
    for (cx, cy) in ((-0.42, -0.42), (0.42, -0.42), (-0.42, 0.42), (0.42, 0.42)):
        if (cx, cy) == (0.42, 0.42):  # the dry plot with the shelter
            continue
        box((0.74, 0.74, 0.02), (cx, cy, 0.065), m["water"], bevel=False)
        for i in range(4):
            for j in range(4):
                x, y = cx - 0.27 + i * 0.18, cy - 0.27 + j * 0.18
                h = rng.uniform(1.4, 1.9)
                tuft = sphere(0.05, (x, y, 0.11), m["rice"], scale=(1, 1, h), subdiv=1)
                lumpy(tuft, strength=0.01, size=0.02, seed=i * 4 + j)
    for s in (-1, 1):
        bund = box((1.9, 0.1, 0.07), (0, 0, 0.07), tint(m["soil"], 1.1))
        bund.rotation_euler = (0, 0, 0 if s < 0 else math.pi / 2)
    # A thatched shelter in the back corner, on the dry plot.
    for x in (0.25, 0.65):
        for y in (0.25, 0.65):
            cylinder(0.022, 0.42, (x, y, 0.27), m["bamboo"], verts=6)
    box((0.42, 0.42, 0.03), (0.45, 0.45, 0.16), m["bamboo"])
    tiled_pagoda(0.4, 0.4, 0.2, (0.45, 0.45, 0.48), m["thatch"], style="thatch", overhang=0.1, flare=0.05, ridge=0.1, sag=0.05, thickness=0.04, ornaments=False, seed=36)
    for k in range(2):
        cylinder(0.08, 0.2, (0.4 + k * 0.12, 0.42, 0.28), m["straw"], verts=10, rot=(math.radians(90), 0, 0))
    # Scarecrow in a straw cape and a conical hat.
    x, y = -0.42, 0.42
    cylinder(0.02, 0.62, (x, y, 0.36), m["bamboo"], verts=6)
    box((0.03, 0.42, 0.03), (x, y, 0.55), m["bamboo"])
    cape = cylinder(0.12, 0.26, (x, y, 0.44), m["straw"], verts=10, radius_top=0.05)
    lumpy(cape, strength=0.015, size=0.03, seed=5)
    box((0.1, 0.18, 0.1), (x - 0.03, y, 0.52), m["team"])
    sphere(0.06, (x, y, 0.64), m["canvas"], subdiv=1)
    cylinder(0.14, 0.08, (x, y, 0.7), m["straw"], verts=14, radius_top=0.01)
    _bamboo_fence(m, (-0.95, -0.95), (-0.95, 0.95), h=0.22)
    _bamboo_fence(m, (-0.95, 0.95), (0.95, 0.95), h=0.22)
    _nobori(m, -0.92, -0.92, 1.0)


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
