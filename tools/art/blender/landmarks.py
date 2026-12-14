"""Landscaping, ornamental metalwork and colour at the scale of the 6-tile lots."""

from math import cos, pi, sin
import random

import bpy

import kit
import rares


# Deepen old pastel surfaces before AgX. Preserve the white stone in sunlight.
PATINA = {
    "pine": (0.22, 0.37, 0.24),
    "enl_topiary": (0.32, 0.39, 0.19),
    "leaf": (0.26, 0.45, 0.18),
    "grass": (0.4, 0.57, 0.34),
    "hedge": (0.19, 0.37, 0.22),
    "mudbrick": (0.91, 0.63, 0.38),
    "terracotta": (0.95, 0.56, 0.34),
    "roof_tile": (0.86, 0.46, 0.34),
    "slate": (0.36, 0.45, 0.54),
    "lead": (0.44, 0.55, 0.60),
    "bronze": (0.69, 0.46, 0.29),
    "gold": (1.1, 0.83, 0.45),
    "water": (0.15, 0.63, 0.76),
    "stone": (0.77, 0.73, 0.7),
    "limestone": (0.87, 0.76, 0.56),
    "plaster": (0.94, 0.84, 0.72),
    "window": (0.37, 0.52, 0.62),
    "concrete": (0.62, 0.65, 0.72),
    "ochre": (0.96, 0.68, 0.46),
    "sand": (0.87, 0.73, 0.53),
    "earth": (0.76, 0.55, 0.37),
}


class Grounds:
    def __init__(self):
        self.rng = random.Random(294)
        self.stone = kit.paint("pale basalt", (0.34, 0.29, 0.22))
        self.ink = kit.paint("mosaic lapis", (0.017, 0.082, 0.13))
        self.gilt = kit.paint("fire gilding", (0.9, 0.5, 0.088), metallic=0.49, roughness=0.29)
        self.trunk = kit.paint("cedar bark", (0.12, 0.066, 0.026))
        self.iron = kit.paint("lamp iron", (0.042, 0.052, 0.05), metallic=0.42)
        self.light = kit.solid_emission("warm glass", (3.1, 1.6, 0.43))
        self.works = kit.MeshBuilder("Foundry and paving")
        self.leaf = rares.Batch("Twigs and flowers")

    def plant(self, x, y, z, h, r, colour=(0.077, 0.176, 0.024), flowers=False):
        # A dense centre and an irregular sprayed edge, with lighter tips.
        rng = self.rng
        bottom = 0.25 if h > 2 * r else 0
        if bottom:
            self.works.tube([(x, y, z), (x, y, z + 0.75 * h)], 0.042 * h, self.trunk, 6, 0.01 * h)
        for i in range(78):
            t = rng.random()
            a = rng.uniform(0, 2 * pi)
            d = r * rng.random() ** 0.44 * (0.3 + 0.65 * sin(t * pi) ** 0.7) * (1.0 - t * 0.42)
            if i == 0:
                t, d = 0.46, 0
            p = (x + d * cos(a), y + d * sin(a), z + h * (bottom + t * (1 - bottom)))
            k = rng.uniform(0.63, 1.32) * (0.61 + 0.72 * t)
            c = tuple(v * k for v in colour)
            size = r * rng.uniform(0.16, 0.39)
            if i == 0:
                self.leaf.blob(p, 0.65 * r, c, (1, 1, 0.5 * h / r), subdiv=2, jitter=0.13, rng=rng)
            elif flowers and t > 0.65 and i % 4 == 0:
                self.leaf.blob(p, 0.14 * r, rng.choice(((0.86, 0.14, 0.035), (0.95, 0.57, 0.08), (0.85, 0.66, 0.4))))
            else:
                self.leaf.blob(p, size, c, (1, 1, 0.61), jitter=0.34, rng=rng, turn=a)

    def foliage(self):
        """Break up the silhouettes of the old clipped trees and cypresses."""
        bpy.context.view_layer.update()
        rng = random.Random(513)
        for obj in bpy.context.scene.objects:
            if obj.type != "MESH" or len(obj.data.materials) != 1 or not obj.active_material:
                continue
            kind = obj.active_material.name.partition(".")[0]
            if kind not in ("leaf", "pine", "enl_topiary", "hedge") or not 12 <= len(obj.data.vertices) <= 200:
                continue
            # Work in world space so palms on raised terraces do not drop to ground level.
            size = min(obj.dimensions)
            if size < 0.125:
                continue
            colour = (0.049, 0.143, 0.054) if kind == "pine" else (0.118, 0.206, 0.034)
            for point in obj.data.vertices:
                xyz = obj.matrix_world @ point.co
                k = rng.uniform(0.56, 1.31)
                self.leaf.blob(
                    xyz,
                    rng.uniform(0.062, 0.147) * size,
                    tuple(v * k for v in colour),
                    (1, 1, 0.68),
                    jitter=0.32,
                    rng=rng,
                    turn=rng.random() * pi,
                )

    def lamp(self, x, y, z, h=0.61):
        for low, high, radius, mat in (
            (0, 0.17, 0.13, self.iron),
            (0.17, 0.7, 0.042, self.iron),
            (0.66, 0.74, 0.1, self.gilt),
            (0.74, 0.93, 0.088, self.light),
            (0.93, 0.98, 0.13, self.iron),
            (0.98, 1.08, 0.04, self.gilt),
        ):
            self.works.tube([(x, y, z + low * h), (x, y, z + high * h)], radius * h, mat, 8)

    def compass(self, x, y, z, radius):
        for i in range(32):
            a = i * pi / 16
            self.works.box(
                (x + radius * cos(a), y + radius * sin(a), z),
                (0.083 * radius, 0.18 * radius, 0.023),
                self.gilt if i % 4 == 0 else self.ink,
                (0, 0, a),
            )
            if i % 4 == 0:
                length = radius * (0.72 if i % 8 == 0 else 0.46)
                self.works.box(
                    (x + 0.5 * length * cos(a), y + 0.5 * length * sin(a), z),
                    (length, 0.066, 0.018),
                    self.gilt,
                    (0, 0, a),
                )

    def finish(self):
        if self.works.mats:
            self.works.finish()
        if self.leaf.bm.verts:
            self.leaf.done(rares._tinted("garden sprays"), smooth=False)


def dress(name):
    for mat in bpy.data.materials:
        factor = PATINA.get(mat.name.partition(".")[0].split("_tint")[0])
        if not factor or not mat.node_tree or mat.get("team"):
            continue
        ramp = mat.node_tree.nodes.get("Color Ramp")
        if ramp:
            for stop in ramp.color_ramp.elements:
                stop.color = (*(v * k for v, k in zip(stop.color, factor)), 1.0)

    g = Grounds()
    g.foliage()
    box = g.works.box
    fir, russet, juniper = (0.038, 0.115, 0.047), (0.62, 0.116, 0.018), (0.074, 0.183, 0.103)
    if name == "hanging_gardens":
        # Lapis glazed brick friezes below trailing vines on all three terraces.
        for edge, back, z in ((-2.4, 2.4, 1.09), (-1.65, 1.95, 1.99), (-0.9, 1.5, 2.79)):
            for i in range(round((back - edge) * 6)):
                a = edge + (i + 0.5) / 6
                mat = g.gilt if i % 4 == 1 else g.ink
                box((a, edge - 0.039, z), (0.156, 0.035, 0.075), mat)
                box((edge - 0.039, a, z), (0.035, 0.156, 0.075), mat)
                if i % 3 == 0:
                    g.plant(a, edge + 0.058, z + 0.135, 0.24, 0.16, flowers=True)
                    g.plant(edge + 0.071, a, z + 0.135, 0.17, 0.16, juniper)
    elif name == "great_library":
        # Painted Doric metopes. Use the side gable as a second focal point.
        for i in range(19):
            box((-2.476, -1.68 + i * 0.22, 2.345), (0.04, 0.11, 0.094), g.gilt if i % 2 else g.ink)
        for s in (-1, 1):
            g.plant(1.86 * s, -2.53, 0, 0.37, 0.26, flowers=True)
            g.lamp(0.86 * s, -2.75, 0.015, 0.46)
            for y in (-1.6, 1.76):
                g.plant(2.77 * s, y, 0, 1.14, 0.21, fir)
    elif name == "colossus":
        # A ship's compass worked into the quay, twin flights up to the monument.
        for s in (-1, 1):
            g.compass(2.18 * s, -2.16, 0.217, 0.46)
            for k in range(4):
                t = 2.76 - 0.205 * k
                box((0, -t, 0.24 + 0.067 * k), (1.23, 0.21, 0.08), g.stone)
                box((-t, 0, 0.24 + 0.067 * k), (0.21, 1.23, 0.08), g.stone)
                g.lamp(s * 2.54, 1.24 - 0.69 * k, 0.2, 0.38)
            g.plant(1.45 * s, -2.35, 0.2, 0.87, 0.21, fir)
    elif name == "great_pyramid":
        # A procession of dark blue and gold votive obelisks, with wind-scoured planting.
        for s in (-1, 1):
            for i in range(5):
                x, y = -2.65, i * 0.61 - 0.5
                if s == 1:
                    x, y = y, x
                h = 0.31 + 0.067 * i
                box((x, y, 0.055), (0.26, 0.26, 0.11), g.stone)
                g.works.tube([(x, y, 0.11), (x, y, h)], 0.119, g.ink, 4, 0.081)
                g.works.tube([(x, y, h), (x, y, h + 0.124)], 0.092, g.gilt, 4, 0.001)
            for i in range(5):
                g.plant(2.64 * s, 0.25 * i - 2.01, 0.018, 0.21, 0.108, (0.29, 0.26, 0.049))
    elif name == "terracotta_army":
        for s in (-1, 1):
            for k in range(4):
                g.lamp(s * 2.56, -2.5 + 0.93 * k, 0.31, 0.49)
            g.plant(s * 2.59, 1.89, 0.012, 1.24, 0.31, russet)
            g.plant(s * 2.24, 1.63, 0.012, 0.65, 0.25, fir)
    elif name == "great_wall":
        for s in (-1, 1):
            for k in range(7):
                x, y = s * (0.87 + 0.29 * k), -1.55 - 0.12 * (k % 3)
                g.plant(x, y, 0.01, 0.34 + 0.13 * (k % 3), 0.255, fir if k % 3 else russet)
            g.plant(s * 2.33, -2.24, 0.01, 1.37, 0.32, fir)
            g.lamp(0.52 * s, -2.29, 0.015, 0.73)
        for i in range(5):
            for j in (-1, 1):
                box((0.18 * j, -1.35 - 0.34 * i, 0.022), (0.34, 0.31, 0.04), g.stone)
    elif name == "hagia_sophia":
        for s in (-1, 1):
            for i in range(7):
                a = 0.55 + i * 0.185
                g.plant(s * a, -2.31, 0.2, 0.2, 0.139, flowers=True)
                g.plant(-2.33, s * a, 0.2, 0.236, 0.143, juniper)
            g.lamp(s * 0.49, -2.49, 0.2, 0.77)
    elif name == "taj_mahal":
        # Opposed bands of box and roses along the garden walks.
        for i in range(15):
            a = -2.23 + i * 0.316
            g.plant(-2.51, a, 0.154, 0.21, 0.151, fir, True)
            g.plant(a, -2.51, 0.154, 0.2, 0.149, flowers=True)
    elif name == "grand_bazaar":
        # Bright runners beneath the trading arcades.
        for i in range(13):
            a = -1.12 + 0.126 * i
            mat = g.ink if i % 4 else g.gilt
            box((-2.39, a, 0.139), (0.71, 0.121, 0.02), mat)
            box((a, -2.39, 0.139), (0.121, 0.71, 0.02), mat)
        for x, y in ((-2.45, -1.37), (-1.37, -2.45), (-2.48, 0.69), (0.69, -2.48)):
            g.lamp(x, y, 0.12, 0.7)
    elif name == "royal_observatory":
        g.compass(0.45, -1.55, 0.344, 0.829)
        for i in range(7):
            g.plant(-2.51, -2.42 + i * 0.33, 0.32, 0.33, 0.188, fir)
        for x in (0.39, 1.61):
            g.lamp(x, -2.55, 0.3, 0.64)
    elif name == "versailles":
        for i in range(13):
            x = -0.77 + i * 0.26
            g.plant(x, -2.73, 0.027, 0.185, 0.14, flowers=True)
        for j in range(3):
            for x in (-1.33, -2.63):
                g.lamp(x, -0.12 + 1.11 * j, 0.015, 0.63)
    elif name == "eiffel_tower":
        for s in (-1, 1):
            for k in range(8):
                a = 0.63 + k * 0.244
                g.plant(s * a, -2.45, 0.1, 0.25, 0.135, flowers=True)
                g.plant(-2.45, s * a, 0.1, 0.23, 0.14, juniper)
            for a in (-2.56, 2.56):
                g.lamp(s * 0.49, a, 0.09, 0.77)
                g.lamp(a, s * 0.49, 0.09, 0.77)
    elif name == "statue_of_liberty":
        # A landing stage reaches out into the harbour, sheltered by a grove.
        for k in range(12):
            box(((k - 5.5) * 0.133, -2.49, 0.139), (0.124, 0.47, 0.076), g.trunk)
        for x in (-0.76, 0.76):
            g.lamp(x, -2.5, 0.176, 0.45)
            g.plant(x * 1.85, -1.43, 0.17, 0.66, 0.23, juniper)
        for i in range(5):
            g.plant(-1.93, -0.83 + 0.345 * i, 0.154, 0.45, 0.193, fir)
    elif name == "hoover_dam":
        from wonders_modern import _uv

        # Turbulent tailwater, pale wind-rippled streaks high on the reservoir.
        for i in range(104):
            pool = i > 58
            x, y = _uv(
                g.rng.uniform(0.8, 2.4) if pool else g.rng.uniform(-2.94, -1.12),
                g.rng.uniform(-1.18, 1.18) if pool else g.rng.uniform(-0.35, 0.35),
            )
            g.leaf.blob(
                (x, y, 1.523 if pool else 0.042),
                g.rng.uniform(0.028, 0.105),
                (0.19, 0.48, 0.49) if pool else (0.47, 0.68, 0.69),
                (1.8, 0.34, 0.16),
                turn=(-1 if pool else 1) * pi / 4,
            )
    elif name == "kremlin":
        for s in (-1, 1):
            for k in range(8):
                a = 0.61 + k * 0.195
                g.plant(-2.67, s * a, 0.015, 0.22, 0.11, fir)
                g.plant(s * a, -2.67, 0.015, 0.21, 0.11, flowers=True)
            g.lamp(s * 0.49, -2.71, 0.012, 0.62)
    elif name == "hadron_collider":
        for i in range(8):
            g.plant(-2.63, -1.92 + i * 0.52, 0.048, 0.53 if i % 3 else 1.06, 0.225, juniper)
        for i in range(5):
            g.lamp(-1.44 + 0.74 * i, -2.62, 0.047, 0.41)
    elif name == "cosmodrome":
        # Apron markers below the launch gantry.
        for s in (-1, 1):
            for i in range(7):
                a = -1.63 + i * 0.57
                g.lamp(2.42 * s, a, 0.012, 0.39)
                box((2.18 * s, a, 0.031), (0.063, 0.33, 0.02), g.gilt)
            g.plant(s * 2.29, 2.24, 0.015, 0.68, 0.28, fir)
    g.finish()
