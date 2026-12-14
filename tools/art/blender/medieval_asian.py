"""Medieval river city. Dimensions are in ground tiles, front faces -Y.

The street sees the west and south elevations. Keep the high parts to the
north of the lot and leave the south court open to people and daylight.
"""

import random
from math import cos, pi, sin

import bpy
import kit
from kit import cylinder, ring, sphere
from mathutils import Vector


def palette():
    def paint(name, rgb, scale=8, gloss=0.76, metal=0):
        mat = kit.paint(
            "river_" + name, rgb, tuple(c * 0.26 for c in rgb), scale=scale, roughness=gloss, metallic=metal
        )

        nodes = mat.node_tree.nodes
        ramp = nodes["Color Ramp"].color_ramp
        ramp.elements[0].position, ramp.elements[1].position = 0.32, 0.66
        nodes["Bump"].inputs["Distance"].default_value = 0.008
        return mat

    return dict(
        grass=paint("grass", (0.156, 0.219, 0.037)),
        pine=paint("pine", (0.155, 0.066, 0.032)),
        beam=paint("beam", (0.075, 0.029, 0.017)),
        wood=paint("wood", (0.34, 0.162, 0.058)),
        red=paint("lacquer", (0.50, 0.052, 0.021), 9, 0.42),
        cinnabar=paint("cinnabar", (0.80, 0.122, 0.036), 11, 0.47),
        gilt=paint("brass", (0.92, 0.512, 0.115), 10, 0.35, 0.48),
        roof=paint("slate", (0.115, 0.161, 0.195), 7, 0.55),
        ink=paint("ink", (0.031, 0.050, 0.072), 12, 0.5),
        jade=paint("celadon", (0.048, 0.237, 0.196), 9, 0.37),
        ochre=paint("honey", (0.72, 0.319, 0.061), 9, 0.38),
        stone=paint("ashlar", (0.53, 0.457, 0.347), 6),
        chalk=paint("lime", (0.88, 0.807, 0.60), 7),
        cobble=paint("paving", (0.33, 0.286, 0.213), 5),
        earth=paint("yard", (0.345, 0.221, 0.105), 3),
        canvas=paint("hemp", (0.87, 0.664, 0.36), 12),
        straw=paint("rice", (0.56, 0.336, 0.086), 25),
        dark=paint("interior", (0.021, 0.012, 0.011)),
        bronze=paint("bronze", (0.094, 0.225, 0.18), 7, 0.42, 0.4),
        paper=paint("paper", (1.0, 0.58, 0.20)),
        lamp=paint("silk", (1.0, 0.195, 0.022)),
        team=kit.paint("river_dyed_silk", (1, 1, 1), team=True),
    )


class Lot:
    def __init__(self, seed, half=1.5):
        self.rng = random.Random(seed)
        self.half = half
        self.mat = palette()
        self.mesh = kit.MeshBuilder("Carpentry")
        self.seed = seed
        for key, strength in (("lamp", 0.64), ("paper", 0.25)):
            bsdf = self.mat[key].node_tree.nodes["Principled BSDF"]
            bsdf.inputs["Emission Color"].default_value = (1, 0.31, 0.039, 1)
            bsdf.inputs["Emission Strength"].default_value = strength
        kit.fading_pad(half, half, self.mat["earth"], fade=0.48, opacity=0.90)

    def finish(self):
        # Broken patches of weeds and gravel soften the transition into the road.
        rng = self.rng
        verge = self.half - 0.08
        for side in range(4):
            for _ in range(6):
                u, v = rng.uniform(-verge + 0.07, verge - 0.07), verge - rng.uniform(0.018, 0.14)
                if side == 0 and abs(u) < 0.72:
                    continue
                x, y = ((u, -v), (-v, u), (v, u), (u, v))[side]
                for _ in range(7):
                    a, b = x + rng.uniform(-0.062, 0.062), y + rng.uniform(-0.063, 0.063)
                    tip = (a + rng.uniform(-0.036, 0.036), b + rng.uniform(-0.036, 0.036), rng.uniform(0.042, 0.106))
                    self.rod((a, b, 0.011), tip, 0.009, "grass", 0.001)
                self.block(x, y, 0.007, 0.054, 0.048, rng.uniform(0.021, 0.044), "cobble", rng.random() * pi)
        obj = self.mesh.finish()
        kit.bevel_edges(obj, 0.004)
        scene = bpy.context.scene
        scene.view_settings.look = "AgX - High Contrast"
        scene.world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.38
        sun = bpy.data.lights["key"]
        sun.energy, sun.color, sun.angle = 4.9, (1.0, 0.884, 0.728), 0.10
        bpy.data.lights["bounce"].energy = 0.22

    def colour(self, name):
        return self.mat[name] if isinstance(name, str) else name

    def block(self, x, y, z, w, d, h, mat, angle=0):
        """x, y at centre, z at the foot."""
        self.mesh.box((x, y, z + h / 2), (w, d, h), self.colour(mat), (0, 0, angle))

    def rod(self, a, b, radius, mat, tip=None):
        self.mesh.tube([a, b], radius, self.colour(mat), radius_end=tip)

    def post(self, x, y, z, h, radius, mat):
        self.rod((x, y, z), (x, y, z + h), radius, mat)

    def flag(self, x, y, z, h, w=0.26, angle=0):
        self.post(x, y, z, h, 0.017, "beam")
        self.post(x, y, z + h - 0.13, 0.16, 0.024, "gilt")
        self.rod((x, y, z + h), (x, y, z + h + 0.14), 0.046, "gilt", 0.002)

        def at(u, v):
            ripple = 0.04 * sin(7 * u + 2 * v)
            return (
                x + u * w * cos(angle) - ripple * sin(angle),
                y + u * w * sin(angle) + ripple * cos(angle),
                z + h - 0.09 - 0.59 * v - 0.052 * u + 0.066 * u**3 * sin(pi * v),
            )

        for i in range(10):
            for bottom, top in ((0, 0.07), (0.07, 0.82), (0.82, 0.87), (0.87, 1)):
                col = "gilt" if bottom in (0, 0.82) else "team"
                self.mesh.hexa(
                    [
                        Vector(at(u, v)) + Vector((0, a, 0))
                        for a in (-0.003, 0.003)
                        for u, v in ((i / 10, bottom), ((i + 1) / 10, bottom), ((i + 1) / 10, top), (i / 10, top))
                    ],
                    self.mat[col],
                )

    def terrace(self, x, y, z, w, d, h):
        self.block(x, y, z, w - 0.04, d - 0.04, h - 0.02, "cobble")
        shades = kit.variants(self.mat["stone"], 0.24)
        for side, length in enumerate((w, d)):
            n = max(2, round(length / 0.31))
            for i in range(n):
                s = length * ((i + 0.5) / n - 0.5)
                dx, dy = (s, -d / 2) if not side else (-w / 2, s)
                self.block(
                    x + dx,
                    y + dy,
                    z + 0.01,
                    length / n - 0.008,
                    0.048,
                    h - 0.046,
                    self.rng.choice(shades),
                    side * pi / 2,
                )
        self.block(x, y, z + h - 0.048, w + 0.054, d + 0.054, 0.048, "stone")

    def steps(self, x, y, z, w, n, tread=0.094):
        for i in range(n):
            self.block(x, y - (i + 0.5) * tread, 0.01, w, tread + 0.006, (z - 0.01) * (n - i) / n, "stone")
        for sign in (-1, 1):
            self.rod((x + sign * w / 2, y, z + 0.045), (x + sign * w / 2, y - n * tread, 0.057), 0.051, "chalk")

    def path(self, x, y, width, depth, cols, rows, z=0.011):
        shades = kit.variants(self.mat["cobble"], 0.25)
        for i in range(cols):
            for j in range(rows):
                self.block(
                    x + width * ((i + 0.5) / cols - 0.5),
                    y + depth * ((j + 0.5) / rows - 0.5),
                    z,
                    width / cols - 0.008,
                    depth / rows - 0.007,
                    self.rng.uniform(0.014, 0.022),
                    self.rng.choice(shades),
                )

    def rail(self, x, y, z, dx, dy, n, h=0.225, mat="red"):
        for i in range(n + 1):
            a, b = x + dx * i / n, y + dy * i / n
            self.block(a, b, z, 0.043, 0.043, h + 0.037, mat)
            self.block(a, b, z + h + 0.025, 0.062, 0.062, 0.028, "gilt" if mat == "red" else "stone")
        for k in (0.32, 0.94):
            self.rod((x, y, z + h * k), (x + dx, y + dy, z + h * k), 0.018, mat)

    def lantern(self, x, y, z, scale=1):
        self.post(x, y, z - 0.34 * scale, 0.34 * scale, 0.009 * scale, "gilt")
        for dz in (0.08, 0.248):
            self.post(x, y, z - dz * scale, 0.027 * scale, 0.062 * scale, "beam")
        sphere(0.083 * scale, (x, y, z - 0.15 * scale), self.mat["lamp"], scale=(1, 1, 1.22))

    def roof(self, x, y, z, w, d, h, tile="roof", turn=False, trim="red"):
        """Overall span includes eaves. Fine ridge line and lifted corners."""
        cap = self.mat["ink" if tile == "roof" else "gilt"]
        obj = kit.tiled_pagoda(
            w,
            d,
            h,
            (x, y, z),
            self.mat[tile],
            overhang=0,
            ridge=max(0.06, (w - d) * 0.48 + 0.115),
            flare=min(0.175, h * 0.4),
            sag=0.146,
            thickness=0.035,
            trim=self.mat[trim],
            ridge_mat=cap,
            ornaments=w > 1.35,
            seed=self.seed,
        )
        if turn:
            obj.rotation_euler.z = pi / 2

    def hall(self, x, y, z, w, d, h, bays=3, side_bays=2, frame="red", wall="chalk", windows="paper", door=True):
        """Recessed lattices, plinths, corbel arms and painted lintels."""
        self.block(x, y, z, w - 0.054, d - 0.054, h, "dark")
        for side, length, count in ((0, w, bays), (1, d, side_bays)):

            def face(u, v, a, width, depth, height, mat):
                dx, dy = (u, -d / 2 - v) if not side else (-w / 2 - v, u)
                self.block(x + dx, y + dy, z + a, width, depth, height, mat, side * pi / 2)

            step = length / count
            for i in range(count):
                c = (i + 0.5) * step - length / 2
                entry = door and i == count // 2 and not side
                if entry:
                    face(c, -0.015, 0.015, step - 0.036, 0.028, h * 0.84, "beam")
                    for sign in (-1, 1):
                        face(c + sign * step * 0.24, 0.008, 0.03, step * 0.425, 0.032, h * 0.72, frame)
                        for k in (0.26, 0.51, 0.66):
                            face(c + sign * step * 0.072, 0.028, h * k, 0.021, 0.014, 0.022, "gilt")
                else:
                    face(c, -0.014, 0.01, step - 0.025, 0.036, h * 0.83, wall)
                    face(c, 0.008, h * 0.31, step * 0.78, 0.022, h * 0.39, windows)
                    for j in range(6):
                        face(c + step * 0.78 * (j / 5 - 0.5), 0.024, h * 0.29, 0.012, 0.018, h * 0.43, "beam")
                    for j in (0.29, 0.53, 0.685):
                        face(c, 0.025, h * j, step * 0.85, 0.025, 0.018, "beam")
                    face(c, 0.034, h * 0.265, step * 0.86, 0.054, 0.026, frame)
                face(c, 0.026, h * 0.785, step - 0.04, 0.03, h * 0.12, "team")
                face(c, 0.048, h * 0.772, step - 0.03, 0.022, 0.017, "gilt")
            for i in range(count + 1):
                u = i * step - length / 2
                face(u, 0.018, 0, 0.079, 0.079, h, frame)
                face(u, 0.023, 0.006, 0.095, 0.103, 0.066, "stone")
                for j in range(3):
                    face(
                        u,
                        0.027 + j * 0.032,
                        h - 0.17 + j * 0.054,
                        0.105 + j * 0.055,
                        0.136 + j * 0.052,
                        0.05,
                        [frame, "gilt", "jade"][j],
                    )
            face(0, 0.052, h - 0.044, length + 0.24, 0.196, 0.07, frame)
            face(0, 0.142, h - 0.019, length + 0.25, 0.04, 0.019, "gilt")
        self.block(x, y, z + h - 0.02, w + 0.26, d + 0.26, 0.05, "beam")

    def tree(self, x, y, size, autumn=False, base=0.025):
        """Wind-pruned clusters of foliage, scattered leaf sprays at their edges."""
        import rares

        rng = self.rng
        leaves = rares.Batch("Garden")

        def at(a, b, c):
            return (x + size * a, y + size * b, base + size * c)

        fork = at(-0.058, 0.012, 0.36)
        self.rod(at(0, 0, 0), fork, 0.058 * size, "beam", 0.037 * size)
        for u, v, h, r in (
            (0.09, 0.04, 0.85, 0.235),
            (-0.15, 0.04, 0.67, 0.21),
            (0.15, -0.14, 0.53, 0.174),
            (-0.18, -0.12, 0.45, 0.158),
        ):
            p = at(u, v, h)
            self.rod(fork, p, 0.029 * size, "pine", 0.009 * size)
            for j in range(245):
                a = rng.random() * pi * 2
                rad = r * rng.random() ** 0.56
                dz = 0.53 * (r - rad) + rng.uniform(-0.045, 0.043)
                pos = at(u + rad * cos(a), v + rad * sin(a), h + dz)
                colour = (0.74, 0.21, 0.019) if autumn else (0.086, 0.197, 0.042)
                shade = rng.uniform(0.55, 1.18) * (1 + dz * 4)
                leaves.blob(
                    pos,
                    size * rng.uniform(0.015, 0.053),
                    tuple(c * shade for c in colour),
                    scale=(1, 0.86, 0.55),
                    subdiv=1,
                    jitter=0.26,
                    rng=rng,
                    turn=a,
                )
        leaves.done(rares._tinted("river_leaves"), smooth=False)


def town_center():
    """Golden hall above a split approach, watch pavilions at the two corners."""
    p = Lot(41, 2)
    p.path(0, -1.20, 1.21, 1.56, 5, 6)
    p.terrace(0, 0.64, 0.016, 3.44, 2.09, 0.305)
    p.steps(0, -0.44, 0.321, 1.08, 5)
    p.hall(0, 0.68, 0.32, 2.87, 1.37, 0.92, 5, 3)
    p.roof(0, 0.68, 1.28, 3.63, 2.11, 0.66, "ochre", trim="team")
    p.hall(0, 0.68, 1.72, 1.98, 0.92, 0.64, 5, 2, door=False)
    p.roof(0, 0.68, 2.39, 2.76, 1.60, 0.66, "ochre", trim="team")
    for sign in (-1, 1):
        x = sign * 1.38
        p.terrace(x, -0.94, 0.018, 0.89, 1.03, 0.245)
        p.hall(x, -0.94, 0.26, 0.72, 0.74, 0.73, 1, 1, door=False)
        p.roof(x, -0.94, 1.0, 1.14, 1.19, 0.48, "jade")
        p.post(x, -0.94, 1.50, 0.12, 0.042, "gilt")
        p.rail(sign * 0.63, -0.41, 0.32, sign * 0.96, 0, 4, mat="chalk")
        p.rail(sign * 0.69, -1.49, 0.04, sign * 1.12, 0, 4, mat="chalk")
        p.rail(sign * 1.82, -1.49, 0.04, 0, 1.05, 4, mat="chalk")
        p.flag(sign * 0.78, -1.59, 0.02, 1.48, 0.275, pi if sign < 0 else 0)
        p.lantern(sign * 0.54, -0.19, 1.19, 1.18)
        p.lantern(sign * 1.36, -0.19, 1.19, 1.18)
        p.tree(sign * 1.61, -1.61, 0.79)
        for j in range(4):
            p.block(sign * 0.49, -1.095 - 0.22 * j, 0.038, 0.057, 0.206, 0.013, "gilt")
    p.block(0, -1.47, 0.04, 0.89, 0.99, 0.013, "team")
    # A stepped woven border and a brass sun disc break up the dyed runner.
    for sign in (-1, 1):
        p.block(sign * 0.375, -1.47, 0.053, 0.021, 0.93, 0.007, "canvas")
        p.block(0, -1.47 + sign * 0.421, 0.053, 0.768, 0.024, 0.007, "canvas")
        for i in range(8):
            p.block(sign * 0.319, -1.82 + i * 0.1, 0.054, 0.043, 0.043, 0.008, "gilt", pi / 4)
    for radius in (0.219, 0.153):
        ring(radius, 0.012, (0, -1.47, 0.065), p.mat["gilt"])
    for i in range(8):
        a = pi * i / 4
        p.block(0.081 * cos(a), -1.47 + 0.081 * sin(a), 0.055, 0.099, 0.031, 0.008, "canvas", a)
    p.block(0, -0.16, 1.01, 0.53, 0.058, 0.204, "gilt")
    p.block(0, -0.195, 1.028, 0.488, 0.024, 0.167, "ink")
    for x in (-0.13, 0, 0.13):
        p.block(x, -0.211, 1.067, 0.066, 0.02, 0.066, "gilt", pi / 4)
    p.finish()


def library():
    """Two-storey book repository. Dark shutters, open scriptorium, drying paper."""
    p = Lot(27)
    p.terrace(0.18, 0.5, 0.018, 2.3, 1.54, 0.174)
    p.steps(0.18, -0.29, 0.192, 0.61, 3)
    for i in range(2):
        z = 0.19 + i * 0.87
        p.hall(0.18, 0.53, z, 1.85, 1.04, 0.8, 3, 2, "pine", "wood", "paper", door=i == 0)
        if not i:
            p.block(0.18, 0.51, 0.975, 2.28, 1.49, 0.088, "beam")
            p.block(0.18, 0.51, 1.025, 2.32, 1.52, 0.029, "wood")
    p.rail(-0.952, -0.218, 1.055, 2.26, 0, 9, 0.19, "pine")
    p.rail(-0.952, -0.218, 1.055, 0, 1.41, 6, 0.19, "pine")
    p.roof(0.18, 0.53, 1.9, 2.53, 1.78, 0.61, "roof", trim="team")
    # Sliding stacks of scrolls under a short tiled awning facing the west lane.
    p.block(-1.056, 0.50, 0.055, 0.255, 1.88, 1.03, "beam")
    for shelf in range(4):
        p.block(-1.17, 0.49, 0.19 + shelf * 0.203, 0.24, 1.82, 0.03, "wood")
        for j in range(17):
            y = -0.32 + j * 0.101
            m = p.rng.choice(("chalk", "canvas", "canvas", "straw", "red"))
            p.rod((-1.1, y, 0.27 + shelf * 0.203), (-1.30 + p.rng.random() * 0.055, y, 0.27 + shelf * 0.203), 0.047, m)
    p.roof(-1.083, 0.5, 1.12, 1.98, 0.60, 0.225, turn=True, trim="team")
    p.path(0.06, -0.98, 1.32, 0.79, 5, 3)
    for x in (-0.54, 0.44):
        for y in (-1.19, -0.89):
            p.block(x, y, 0.026, 0.053, 0.052, 0.25, "pine")
    p.block(-0.05, -1.04, 0.267, 1.20, 0.418, 0.057, "wood")
    p.block(-0.16, -1.04, 0.33, 0.49, 0.25, 0.013, "chalk", 0.09)
    for x in (-0.39, 0.08):
        p.rod((x, -1.196, 0.36), (x, -0.883, 0.36), 0.026, "canvas")
    for i, m in enumerate(("ink", "team", "red")):
        p.block(0.35, -1.045, 0.33 + i * 0.04, 0.221, 0.166, 0.039, m, 0.16 * i)
    p.tree(-1.037, -0.916, 1.18, True)
    p.tree(1.10, -0.96, 0.69)
    p.flag(0.962, -0.418, 0, 1.44, 0.34)
    p.lantern(-0.72, -0.18, 1.85)
    p.lantern(1.08, -0.18, 1.85)
    p.finish()


def temple():
    """Five diminishing eaves, nine bronze rings, incense court among pines."""
    p = Lot(8)
    p.terrace(0.29, 0.32, 0.015, 1.84, 1.84, 0.19)
    p.steps(0.29, -0.617, 0.205, 0.62, 3)
    for i in range(5):
        w = 1.24 - 0.152 * i
        z = 0.205 if not i else 1.03 + (i - 1) * 0.61
        h = 0.79 if not i else 0.575
        p.hall(0.29, 0.32, z, w, w, h, 3, 3, "red", "cinnabar", "dark", door=i == 0)
        p.roof(
            0.29,
            0.32,
            z + h + 0.04,
            w + 0.77,
            w + 0.77,
            0.44 if i == 4 else 0.325,
            "jade",
            trim="team" if i in (0, 2, 4) else "red",
        )
        for a in (-1, 1):
            for b in (-1, 1):
                x, y = 0.29 + a * (w / 2 + 0.32), 0.32 + b * (w / 2 + 0.32)
                p.post(x, y, z + h - 0.03, 0.135, 0.009, "gilt")
                p.post(x, y, z + h - 0.06, 0.05, 0.024, "gilt")
    p.post(0.29, 0.32, 3.90, 0.63, 0.032, "gilt")
    for i in range(9):
        cylinder(0.143 - 0.01 * i, 0.022, (0.29, 0.32, 4.02 + 0.048 * i), p.mat["gilt"], verts=18)
    sphere(0.068, (0.29, 0.32, 4.49), p.mat["gilt"])
    p.rod((0.29, 0.32, 4.48), (0.29, 0.32, 4.70), 0.037, "gilt", 0.001)
    p.path(0, -1.11, 1.69, 0.581, 6, 2)
    for x in (-0.34, 0.9):
        p.post(x, -1.182, 0, 0.869, 0.054, "red")
        p.post(x, -1.182, 0, 0.162, 0.079, "stone")
        p.lantern(x, -1.308, 0.822, 0.82)
    p.block(0.28, -1.18, 0.74, 1.58, 0.103, 0.092, "team")
    p.roof(0.28, -1.18, 0.865, 1.83, 0.50, 0.221, trim="team")
    for x in (-0.56, 1.015):
        p.flag(x, -1.312, 0.025, 1.18, 0.23, pi if x < 0 else 0)
    p.tree(-1.091, 0.77, 1.74)
    p.tree(-1.19, -0.18, 1.08)
    p.tree(1.242, -0.96, 0.721)
    # Incense cauldron with two handles on a tripod.
    for a in range(3):
        p.post(-0.95 + 0.107 * cos(a * 2 * pi / 3), -1.02 + 0.107 * sin(a * 2 * pi / 3), 0, 0.181, 0.024, "bronze")
    cylinder(0.137, 0.151, (-0.95, -1.02, 0.224), p.mat["bronze"], radius_top=0.204, verts=24)
    ring(0.199, 0.019, (-0.95, -1.02, 0.303), p.mat["gilt"])
    for s in (-1, 1):
        ring(0.053, 0.014, (-0.95 + s * 0.198, -1.02, 0.325), p.mat["bronze"], rot=(pi / 2, 0, 0))
    for j in range(7):
        p.post(-1.03 + 0.025 * j, -1.02, 0.30, p.rng.uniform(0.12, 0.23), 0.006, "cinnabar")
    p.finish()


def tent(p, x, y, w, d, height):
    """Pitched canvas with a dipped ridge, tension seams, open laced entrance."""
    for s in (-1, 1):

        def cloth(u, v):
            # u across the pitch, v along the ridge.
            dip = 4 * v * (1 - v)
            return Vector(
                (
                    x + s * (w * 0.5 * u + 0.013 * sin(12 * pi * v) * u),
                    y + (v - 0.5) * d,
                    height * (1 - 0.95 * u - 0.125 * sin(pi * u) - 0.067 * dip * (1 - u)) + 0.012 * cos(12 * pi * v),
                )
            )

        for j in range(24):
            v0, v1 = j / 24, (j + 1) / 24
            for k in range(10):
                u0, u1 = k / 10, (k + 1) / 10
                mat = "team" if k == 8 or j in (0, 23) else "canvas"
                corners = (cloth(u0, v0), cloth(u1, v0), cloth(u1, v1), cloth(u0, v1))
                p.mesh.hexa([q + Vector((0, 0, b)) for b in (-0.016, 0) for q in corners], p.mat[mat])
        for v in (0, 0.25, 0.5, 0.75, 1):
            p.mesh.tube([cloth(t / 10, v) for t in range(11)], 0.009, p.mat["pine"], sides=5)
            q = cloth(1, v)
            stake = q + Vector((0.087 * s, 0, -0.057))
            p.rod(q, stake, 0.009, "wood")
            p.post(stake.x, stake.y, 0.005, 0.12, 0.013, "pine")
        # Rolled-back door flaps and bound poles.
        q = cloth(0, 0)
        p.rod(q, cloth(1, 0), 0.019, "beam")
        p.rod(q, cloth(0.86, 0) + Vector((-0.1 * s, 0, -0.157)), 0.042, "straw", 0.069)
        p.rod(q + Vector((0, 0, -0.039)), cloth(0.72, 0) + Vector((-0.115 * s, 0, -0.257)), 0.024, "canvas", 0.053)
    p.rod((x, y - d * 0.58, height + 0.02), (x, y + d * 0.57, height + 0.02), 0.019, "wood")
    p.block(x, y, 0.017, w * 0.66, d * 0.96, 0.031, "pine")
    for side in (-1, 1):
        p.post(x, y + side * d * 0.50, 0, height + 0.115, 0.019, "wood")
        p.post(x, y + side * d * 0.50, height + 0.089, 0.063, 0.029, "gilt")


def barracks():
    import models

    m = models.BM()
    p = Lot(36)
    # A camp with the canvas pitched in two files below the command platform.
    tent(p, -0.835, 0.66, 1.026, 1.338, 1.106)
    tent(p, -0.917, -0.766, 0.877, 1.075, 0.926)
    p.terrace(0.748, 0.81, 0.015, 1.13, 0.915, 0.149)
    p.steps(0.748, 0.34, 0.164, 0.502, 2)
    p.hall(0.748, 0.81, 0.166, 0.967, 0.708, 0.808, 3, 1, "red", "wood", "dark")
    p.roof(0.748, 0.81, 1.005, 1.459, 1.205, 0.471)
    p.flag(0.02, 1.17, 0, 2.072, 0.454, 2.79)
    p.flag(1.25, -0.229, 0, 1.401, 0.276, pi)
    p.lantern(0.295, 0.286, 0.992)
    # Lacquered muster drum, hide heads, brass studs and trestle.
    x, y, z = 0.19, -0.871, 0.452
    angle = -pi * 0.24

    def axis(v, side=0):
        return (x + v * sin(angle) + side * cos(angle), y - v * cos(angle) + side * sin(angle))

    p.rod((*axis(-0.16), z), (*axis(0.16), z), 0.264, "cinnabar")
    for sign in (-1, 1):
        a, b = axis(sign * 0.163)
        p.rod((a, b, z), (*axis(sign * 0.179), z), 0.235, "canvas")
        ring(0.24, 0.026, (a, b, z), p.mat["red"], rot=(pi / 2, 0, angle))
        for j in range(16):
            u, v = axis(sign * 0.187, 0.218 * cos(j * pi / 8))
            p.rod(
                (u, v, z + 0.218 * sin(j * pi / 8)),
                (*axis(sign * 0.20, 0.218 * cos(j * pi / 8)), z + 0.218 * sin(j * pi / 8)),
                0.013,
                "gilt",
            )
        for t in (-1, 1):
            p.rod((*axis(0.232 * t, 0.255 * sign), 0.026), (*axis(0, 0.255 * sign), 0.534), 0.031, "beam")
    models._crate(m, 1.002, -1.069, 0.332, 0.12)
    models._crate(m, 0.726, -0.691, 0.255, -0.18)
    models._barrel(m, 1.166, -0.715, r=0.129, h=0.334)
    models._barrel(m, -0.096, -0.255, r=0.096, h=0.271)
    for i in range(3):
        p.block(-0.044, -0.059 + i * 0.143, 0.016, 0.614, 0.116, 0.039, "wood", 0.045 * (-1) ** i)
    p.finish()


def stable():
    import models

    p = Lot(52)
    m = models.BM()
    # One long, low ridge. The alternating half-doors leave deep shadows.
    p.block(0, 1.148, 0.023, 2.48, 0.056, 0.992, "beam")
    p.block(0, 0.781, 0.019, 2.48, 0.806, 0.068, "wood")
    for j in range(5):
        x = -1.221 + j * 0.61
        p.block(x, 0.815, 0.082, 0.06, 0.755, 0.767, "pine")
        p.post(x, 0.283, 0, 1.021, 0.049, "pine")
        p.post(x, 0.283, 0, 0.147, 0.068, "stone")
        p.post(x, 0.283, 0.845, 0.103, 0.064, "team")
        if j < 4:
            p.block(x + 0.304, 0.809, 0.089, 0.52, 0.59, 0.071, "straw")
            if j % 2:
                for i in range(6):
                    p.block(x + 0.084 + i * 0.088, 0.338, 0.08, 0.082, 0.048, 0.397, "wood")
                p.rod((x + 0.043, 0.295, 0.079), (x + 0.55, 0.295, 0.469), 0.026, "pine")
                p.block(x + 0.3, 0.289, 0.466, 0.564, 0.065, 0.035, "beam")
            else:
                p.lantern(x + 0.3, 0.136, 0.988, 0.99)
    for i in range(8):
        p.block(-1.251, 0.398 + i * 0.101, 0.066, 0.036, 0.094, 0.841, "wood")
    for y in (0.34, 1.17):
        p.block(-1.295, y, 0.031, 0.081, 0.078, 0.957, "beam")
    for z in (0.12, 0.84):
        p.block(-1.284, 0.765, z, 0.053, 0.85, 0.057, "beam")
    p.rod((-1.301, 0.36, 0.16), (-1.301, 1.157, 0.84), 0.038, "pine")
    p.block(0, 0.296, 0.916, 2.654, 0.121, 0.094, "beam")
    p.block(0, 0.225, 0.944, 2.641, 0.022, 0.052, "team")
    p.roof(0, 0.74, 1.016, 2.952, 1.419, 0.454, "roof", trim="team")
    p.flag(-1.329, 0.1, 0.025, 1.428, 0.266, -0.591)
    # Tied straw, loose cuttings and the worn gate into the paddock.
    for x, y in ((-1.106, -0.108), (-1.064, -0.37), (-0.81, -0.142)):
        models._hay_bale(m, x, y, rot=0.19)
    models._hay_bale(m, -1.08, -0.20, 0.137, -0.05)
    models._hay_pile(m, 0.98, -1.013, 0.201)
    models._paddock_horse(-0.536, -0.799, rot=2.792, coat="bay", s=0.638)
    models._paddock_horse(0.587, -0.213, rot=-1.26, coat="grey", t=0.69, graze=True, s=0.557)
    models._trough(m, -1.17, -0.972, rot=1.52, length=0.54)
    for x, y, dx, dy, n in (
        (-1.376, 0.165, 0, -1.55, 4),
        (1.376, 0.186, 0, -1.57, 4),
        (-1.376, -1.385, 1.416, 0, 4),
        (0.696, -1.385, 0.681, 0, 2),
    ):
        p.rail(x, y, 0.01, dx, dy, n, 0.297, "pine")
    for x in (0.04, 0.696):
        p.post(x, -1.385, 0, 0.434, 0.045, "beam")
        p.post(x, -1.385, 0.383, 0.07, 0.048, "team")
    for _ in range(220):
        x, y = p.rng.uniform(-1.31, 1.34), p.rng.uniform(-1.327, 0.26)
        p.block(x, y, 0.012, 0.068, 0.009, 0.008, "straw", p.rng.random() * pi)
    p.finish()


def university():
    """Two lecture galleries with a shared round observatory at the elbow."""
    p = Lot(87)
    p.path(-0.46, -0.466, 1.825, 1.82, 8, 8)
    for turn in (False, True):
        x, y = (0.866, -0.423) if turn else (-0.423, 0.866)
        w, d = (0.896, 1.868) if turn else (1.868, 0.896)
        p.terrace(x, y, 0.015, w, d, 0.154)
        for i in range(5):
            u = -1.212 + i * 0.414
            a, b = (0.502, u) if turn else (u, 0.502)
            p.post(a, b, 0.168, 0.794, 0.043, "red")
            p.post(a, b, 0.164, 0.097, 0.061, "stone")
            p.block(a, b, 0.833, 0.158, 0.158, 0.084, "jade")
            p.block(a, b, 0.89, 0.206, 0.206, 0.076, "gilt")
        p.block(x, y, 0.921, w, d, 0.092, "beam")
        p.block(
            x - 0.43 * turn, y - 0.43 * (not turn), 0.875, w if not turn else 0.036, d if turn else 0.036, 0.063, "team"
        )
        p.block(
            x + 0.30 * turn, y + 0.30 * (not turn), 0.169, w if not turn else 0.12, d if turn else 0.12, 0.76, "chalk"
        )
        for j in range(4):
            u = -1.005 + 0.414 * j
            a, b = (1.087, u) if turn else (u, 1.087)
            p.block(a, b, 0.345, 0.26, 0.042, 0.454, "jade" if j % 2 else "pine", pi / 2 * turn)
            p.block(a - 0.021 * turn, b - 0.021 * (not turn), 0.42, 0.153, 0.03, 0.297, "paper", pi / 2 * turn)
        p.roof(x, y, 1.024, 2.031, 1.134, 0.428, "jade", turn=turn, trim="team")
    x, y = 0.812, 0.812
    for r, z, h, m in (
        (0.586, 0.02, 1.518, "chalk"),
        (0.638, 1.394, 0.093, "team"),
        (0.667, 1.487, 0.097, "stone"),
        (0.568, 1.581, 0.067, "jade"),
    ):
        cylinder(r, h, (x, y, z + h / 2), p.mat[m], verts=12, smooth=False)
    for i in range(12):
        a = i * pi / 6
        p.post(x + 0.605 * cos(a), y + 0.605 * sin(a), 1.561, 0.17, 0.027, "stone")
        p.post(x + 0.562 * cos(a), y + 0.562 * sin(a), 0.124, 1.238, 0.051, "red")
    ring(0.605, 0.022, (x, y, 1.717), p.mat["gilt"], segments=12)
    # Broad equatorial hoop against the sky, oblique ecliptic and central globe.
    p.post(x, y, 1.636, 0.607, 0.083, "bronze")
    for radius, rot, m in (
        (0.471, (0, 0, 0), "bronze"),
        (0.446, (pi / 2, 0, -pi / 4), "gilt"),
        (0.406, (0.91, 0, 0.72), "bronze"),
        (0.344, (-0.71, 0, 0.73), "gilt"),
    ):
        ring(radius, 0.032, (x, y, 2.126), p.mat[m], rot=rot, segments=44)
    sphere(0.139, (x, y, 2.126), p.mat["gilt"], subdiv=3)
    p.rod((x - 0.228, y, 1.673), (x + 0.264, y, 2.639), 0.023, "gilt")
    # A pair of benches along the galleries, with silk seat covers.
    for sign in (False, True):
        x, y = (0.27, -0.58) if sign else (-0.58, 0.27)
        for t in (-0.26, 0.26):
            p.block(x + t * (not sign), y + t * sign, 0.027, 0.06, 0.06, 0.128, "beam")
        p.block(x, y, 0.149, 0.678, 0.178, 0.045, "wood", pi / 2 * sign)
        p.block(x, y, 0.194, 0.56, 0.144, 0.024, "team", pi / 2 * sign)
    p.tree(-1.133, -0.102, 1.032)
    p.tree(-0.11, -1.072, 0.702, True)
    p.rail(-1.352, -1.341, 0.019, 0.63, 0, 2, mat="chalk")
    p.rail(-1.352, -1.341, 0.019, 0, 0.63, 2, mat="chalk")
    for a in range(4):
        p.block(-0.52, -0.47, 0.036, 0.795, 0.031, 0.018, "stone", a * pi / 4)
    for r, mat in ((0.377, "chalk"), (0.284, "gilt")):
        ring(r, 0.023, (-0.52, -0.47, 0.059), p.mat[mat])
    p.post(-0.52, -0.47, 0.047, 0.32, 0.071, "bronze")
    for a, b in ((-1.07, 0.344), (0.346, -1.067)):
        p.lantern(a, b, 0.941, 1.08)
    p.finish()
