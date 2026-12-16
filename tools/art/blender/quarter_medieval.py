"""Street courts and working yards, in tile units. South and west face the camera.

Call build with a plain medieval look after reset_scene. The caller owns the
camera, lighting, dock rotation, portrait water and occupied university seats.
"""

from math import cos, pi, sin, tau

import kit
import medieval_asian as river
import models


class Yard(river.Lot):
    """Shared stonework, joinery and finishing from the river district."""

    def __init__(self, culture, seed, half):
        super().__init__(seed, half)
        self.culture = culture
        self.south = culture == "mediterranean"
        self.east = culture == "asian"
        self.north = culture == "european"
        m = self.mat
        for name, rgb in (
            ("rose", (0.63, 0.415, 0.312)),
            ("ivory", (0.97, 0.892, 0.713)),
            ("tile", (0.67, 0.151, 0.052)),
            ("brick", (0.423, 0.092, 0.053)),
            ("aqua", (0.022, 0.414, 0.391)),
            ("lead", (0.038, 0.067, 0.105)),
            ("slate", (0.116, 0.184, 0.284)),
            ("glass", (0.058, 0.285, 0.462)),
            ("copper", (0.705, 0.264, 0.082)),
            ("wheat", (0.93, 0.568, 0.128)),
            ("bark", (0.192, 0.086, 0.038)),
            ("sap", (0.72, 0.45, 0.218)),
        ):
            metal = name in ("lead", "copper")
            mat = kit.paint(
                "quarter_" + name,
                rgb,
                tuple(c * 0.29 for c in rgb),
                scale=8,
                roughness=0.41 if metal or name in ("glass", "aqua") else 0.76,
                metallic=0.48 if metal else 0,
            )
            mat.node_tree.nodes["Bump"].inputs["Distance"].default_value = 0.008
            m[name] = mat
        m["wall"] = m["ivory" if self.south else "chalk"]
        m["dress"] = m["rose" if self.north else "stone"]
        m["line"] = m["aqua" if self.south else "red" if self.east else "beam"]
        m["frame"] = m["red" if self.east else "brick" if self.south else "pine"]
        m["cap"] = m["tile" if self.south else "roof" if self.east else "slate"]

    def finish(self, kind=None, *, era="medieval"):
        self.foundation(kind, era, self.culture)
        kit.bevel_edges(self.mesh.finish(), 0.005)

    def turned(self, x, y, z, profile, mat, n=16, smooth=True):
        self.mesh.loft(
            [[(x + r * cos(tau * i / n), y + r * sin(tau * i / n), z + h) for i in range(n)] for h, r in profile],
            self.colour(mat),
            smooth=smooth,
        )

    def jar(self, x, y, z, r, mat="tile", full=False):
        self.turned(
            x,
            y,
            z,
            [
                (r * h, r * w)
                for h, w in (
                    (0, 0.55),
                    (0.2, 0.73),
                    (1.05, 1),
                    (1.42, 0.9),
                    (1.72, 0.54),
                    (1.97, 0.45),
                    (2.02, 0.57),
                    (2.14, 0.55),
                    (2.16, 0.4),
                )
            ],
            mat,
        )
        self.post(x, y, z + 2.16 * r, 0.006, r * 0.39, "wheat" if full else "dark")
        self.post(x, y, z + 1.3 * r, 0.15 * r, r * 0.961, "canvas")

    def stripe(self, x, y, z, w, d, h=0.09, mat="team"):
        self.block(x, y, z, w, d, h, mat)
        for a in (z - 0.014, z + h):
            self.block(x, y, a, w + 0.016, d + 0.016, 0.016, "gilt")

    def cover(self, x, y, z, w, d, rise, hip=False, tile=None):
        """Overall eave dimensions. Keep the beam ends visible below the roof."""
        turn = d > w
        span, depth = (d, w) if turn else (w, d)
        if self.east:
            self.roof(x, y, z, span, depth, rise, tile or "roof", turn=turn, trim="team")
            return
        top = self.mat[tile or "cap"]
        args = dict(
            style="barrel" if self.south else "slate",
            overhang=0.09,
            thickness=0.034,
            trim=self.mat["frame"],
            seed=self.seed,
        )
        if hip or self.south:
            kit.tiled_hip(w - 0.18, d - 0.18, rise, (x, y, z), top, ridge=max(0.09, span - depth + 0.14), **args)
            return
        gable = kit.tiled_gable(span - 0.18, depth - 0.18, rise, (x, y, z), top, end_mat=self.mat["wall"], **args)
        gable.rotation_euler.z = turn * pi / 2
        for sign in (-1, 1):

            def end(u, v):
                a = sign * (span / 2 - 0.083)
                return (x + u, y + a, z + v) if turn else (x + a, y + u, z + v)

            for k in range(-2, 3):
                u = k * depth * 0.126
                self.rod(end(u, -0.026), end(u, rise * (0.92 - 0.246 * abs(k))), 0.023, "beam")
            for s in (-1, 1):
                self.rod(end(0, 0.018), end(s * depth * 0.23, rise * 0.44), 0.021, "pine")
            self.rod(end(-depth * 0.43, 0), end(depth * 0.43, 0), 0.042, "beam")

    def arch(self, x, y, z, w, h, side=False, fill=None, stone="dress", band=0.055):
        """A segmented archivolt. Leave the soffit and opening clear on walks."""

        def at(u, v, t):
            return (x - v, y + u, z + t) if side else (x + u, y - v, z + t)

        r = w / 2
        rise = min(r * (1.37 if self.north else 1), h * 0.53)
        spring = h - rise

        def arc(i, dr=0):
            a = i * pi / 12
            return (cos(a) * (r + dr), spring + (rise + dr) * sin(a))

        if fill:
            pts = [(-r, 0), (r, 0)] + [arc(i) for i in range(13)]
            pane = self.colour(fill)
            if fill == "aqua":
                # Same finish as the glazed tiles and jars, but only window
                # glass should emit light in the separate evening bake.
                if "window" not in self.mat:
                    self.mat["window"] = pane.copy()
                    self.mat["window"].name = "quarter_window"
                pane = self.mat["window"]
            self.mesh.loft([[at(u, v, t) for u, t in pts] for v in (-0.021, 0.014)], pane)
        for i in range(12):
            b = band * (1.24 if i in (5, 6) else 1)
            pts = (arc(i), arc(i + 1), arc(i + 1, b), arc(i, b))
            col = "brick" if self.south and i % 3 == 1 else stone
            self.mesh.hexa([at(u, v, t) for v in (-0.052, 0.052) for u, t in pts], self.mat[col])
        for s in (-1, 1):
            a, b, _ = at(s * (r + band * 0.5), 0, 0)
            self.block(a, b, z, band, 0.093, spring, stone, side * pi / 2)
            self.block(a, b, z + spring - 0.026, band + 0.056, 0.13, 0.045, "wall", side * pi / 2)
        if fill in ("glass", "paper", "aqua"):
            for u in (-0.32, 0.32):
                self.rod(at(u * r, 0.026, 0), at(u * r, 0.026, h - rise * 0.05), 0.011, "lead")
            for t in (0.39, 0.69):
                self.rod(at(-r, 0.026, t * h), at(r, 0.026, t * h), 0.011, "lead")
            self.rod(at(-r - band, 0.045, 0), at(r + band, 0.045, 0), 0.031, stone)
        if fill == "dark":
            for s in (-1, 1):
                for j in range(3):
                    self.block(*at(s * (j + 0.5) * r * 0.31, 0.023, 0), r * 0.28, 0.023, spring, "wood", side * pi / 2)
                for t in (0.19, 0.77):
                    self.rod(at(s * 0.07 * r, 0.044, t * spring), at(s * 0.91 * r, 0.044, t * spring), 0.019, "lead")
                self.rod(at(s * 0.24 * r, 0.043, 0.5 * spring), at(s * 0.24 * r, 0.075, 0.5 * spring), 0.024, "gilt")

    def house(self, x, y, z, w, d, h, bays=3, door=True, wall="wall"):
        if self.east:
            self.hall(x, y, z, w, d, h, bays, max(1, round(d / 0.46)), door=door)
            return
        self.block(x, y, z, w, d, h, wall)
        self.block(x, y, z, w + 0.074, d + 0.074, 0.093, "dress")
        for side, length, n in ((False, w, bays), (True, d, max(1, round(d / 0.52)))):
            pitch = length / n

            def face(u, v=0):
                return (x - w / 2 - v, y + u) if side else (x + u, y - d / 2 - v)

            for j in range(n):
                a, b = face((j + 0.5 - n / 2) * pitch, 0.012)
                entry = door and not side and j == n // 2
                self.arch(
                    a,
                    b,
                    z + (0.01 if entry else h * 0.215),
                    pitch * (0.67 if entry else 0.47),
                    h * (0.79 if entry else 0.54),
                    side,
                    "dark" if entry else "aqua" if self.south else "glass" if j % 2 else "paper",
                    "dress" if self.south else "beam",
                    0.034,
                )
            for j in range(n + 1):
                a, b = face((j - n / 2) * pitch, 0.014)
                if self.north:
                    self.block(a, b, z, 0.054, 0.064, h, "beam")
                    for k in (-1, 1):
                        if 0 <= j + k <= n:
                            self.rod(
                                (a, b, z + 0.61 * h),
                                (*face((j - n / 2 + k * 0.32) * pitch, 0.03), z + 0.882 * h),
                                0.024,
                                "pine",
                            )
                elif j in (0, n):
                    for k in range(5):
                        self.block(
                            a,
                            b,
                            z + k * h * 0.178,
                            0.107,
                            0.085,
                            h * 0.168,
                            "dress" if k % 2 else "wall",
                            side * pi / 2,
                        )
                else:
                    self.block(a, b, z + 0.68 * h, 0.059, 0.054, 0.101, "aqua")
        self.stripe(x, y, z + h - 0.108, w + 0.092, d + 0.092, 0.077)
        self.block(x, y, z + h - 0.023, w + 0.121, d + 0.121, 0.056, "line")

    def walk(self, x, y, z, w, d, h, n, side=False, stone=True):
        """Two rows of free columns, arches to the street, open at the back."""
        span, depth = (d, w) if side else (w, d)
        pitch = (span - 0.116) / n

        def at(u, v):
            return (x + v, y + u) if side else (x + u, y + v)

        for k in range(n + 1):
            u = (k - n / 2) * pitch
            for s in (-1, 1):
                a, b = at(u, s * (depth / 2 - 0.056))
                self.post(a, b, z, h, 0.05, "wall" if stone else "frame")
                self.block(a, b, z, 0.142, 0.142, 0.106, "dress")
                self.block(a, b, z + h - 0.142, 0.131, 0.131, 0.088, "line")
                self.block(a, b, z + h - 0.077, 0.171, 0.171, 0.072, "dress" if stone else "wood")
                if not stone:
                    for i in (-1, 1):
                        if 0 <= k + i <= n:
                            self.rod(
                                (a, b, z + h - 0.31),
                                (*at(u + i * 0.208, s * (depth / 2 - 0.056)), z + h - 0.059),
                                0.03,
                                "wood",
                            )
            if k < n and stone:
                self.arch(
                    *at(u + pitch / 2, -depth / 2 + 0.056),
                    z + 0.045,
                    pitch - 0.103,
                    h - 0.145,
                    side,
                    stone="wall",
                    band=0.054,
                )
        self.block(x, y, z + h - 0.059, w + 0.059, d + 0.059, 0.087, "line")
        self.stripe(x, y, z + h + 0.009, w + 0.07, d + 0.07, 0.068)

    def dome(self, x, y, z, r, h, mat="aqua"):
        self.post(x, y, z - 0.036, 0.064, r * 1.04, "gilt")
        profile = [(h * sin(i * pi / 20), r * cos(i * pi / 20)) for i in range(10)]
        self.turned(x, y, z, profile, mat, 32)
        for j in range(12):
            a = tau * j / 12
            self.mesh.tube(
                [(x + w * cos(a), y + w * sin(a), z + t) for t, w in profile], 0.014, self.mat["gilt"], sides=5
            )
        self.post(x, y, z + h - 0.022, 0.087, r * 0.172, "gilt")
        self.rod((x, y, z + h + 0.054), (x, y, z + h + 0.237), 0.034, "gilt", 0.003)

    def spire(self, x, y, z, r, h):
        for i in range(7):
            t = i / 7
            a = r * (1 - t) ** 1.28
            b = r * (1 - t - 1 / 7) ** 1.28 if i < 6 else 0.015
            self.turned(x, y, z + t * h, [(0, a + 0.024), (0.026, a + 0.023), (h / 7 + 0.021, b)], "slate", 8, False)
        self.post(x, y, z + h, 0.146, 0.019, "gilt")
        self.turned(x, y, z + h + 0.063, [(0, 0.017), (0.044, 0.055), (0.098, 0.009)], "gilt", 8)

    def bell(self, x, y, z, w):
        self.walk(x, y, z, w, w, 0.65, 1)
        self.post(x, y, z + 0.325, 0.315, 0.026, "pine")
        self.turned(
            x, y, z + 0.128, [(0, 0.178), (0.048, 0.172), (0.103, 0.128), (0.256, 0.089), (0.281, 0.01)], "gilt"
        )
        self.post(x, y, z + 0.075, 0.063, 0.036, "bronze")
        if self.south:
            self.dome(x, y, z + 0.74, w * 0.538, 0.344)
        else:
            self.spire(x, y, z + 0.745, w * 0.725, 0.987)


def book(p, x, y, z, w):
    """Raised vellum leaves with separate linework and illuminated capitals."""
    for s in (-1, 1):
        for dz, mat, extra in ((0, "brick", 0.032), (0.037, "ivory", 0)):
            p.mesh.box(
                (x + s * w * 0.247, y, z + dz + w * 0.037),
                (w * 0.5 + extra, w * 0.62 + extra, 0.04),
                p.mat[mat],
                (0, -s * 0.15, 0),
            )
        for i in range(6):
            p.mesh.box(
                (x + s * w * 0.238, y + w * (i - 2.5) * 0.081, z + 0.062 + w * 0.037),
                (w * (0.21 if i == 0 else 0.34), 0.012, 0.008),
                p.mat["brick" if i == 0 else "ink"],
                (0, -s * 0.15, 0),
            )
    p.rod((x, y - w * 0.38, z + 0.059), (x, y + w * 0.31, z + 0.059), 0.014, "gilt")


def stacks(p, x, y, n, side=False):
    def at(u, v, z):
        return (x - v, y + u, z) if side else (x + u, y - v, z)

    w = n * 0.077
    for i in range(5):
        z = 0.307 + i * 0.191
        p.block(*at(0, 0, z), w + 0.07, 0.253, 0.029, "wood", side * pi / 2)
        if i == 4:
            break
        for j in range(n):
            u = (j + 0.5 - n / 2) * 0.077
            v = p.rng.uniform(0.012, 0.041)
            h = p.rng.uniform(0.104, 0.16)
            p.block(
                *at(u, v, z + 0.028),
                0.067,
                0.196,
                h,
                p.rng.choice(("brick", "jade", "ink", "pine", "straw")),
                side * pi / 2,
            )
            p.block(*at(u, v + 0.101, z + h * 0.78), 0.059, 0.007, 0.016, "gilt", side * pi / 2)
    for s in (-1, 1):
        p.block(*at(s * (w / 2 + 0.022), 0, 0.29), 0.04, 0.25, 0.811, "beam", side * pi / 2)


def library(p):
    """A tall book house above a pair of sheltered, open-fronted stacks."""
    for i in range(3):
        p.terrace(i * 0.061, i * 0.061, 0.012 + i * 0.088, 2.788 - i * 0.122, 2.788 - i * 0.122, 0.088)
    p.path(-0.377, -0.376, 1.478, 1.477, 6, 6, 0.273)
    p.walk(-0.357, 0.871, 0.277, 1.898, 0.866, 0.8, 3)
    stacks(p, -0.363, 0.866, 22)
    p.house(-0.358, 0.863, 1.171, 1.891, 0.898, 0.893, 4, False)
    p.cover(-0.358, 0.863, 2.078, 2.142, 1.123, 0.434 if p.south else 0.692)
    p.walk(0.924, -0.387, 0.277, 0.796, 1.83, 0.797, 3, True)
    stacks(p, 0.93, -0.383, 21, True)
    p.cover(0.924, -0.39, 1.188, 1.006, 2.086, 0.32 if p.south else 0.487)
    # The corner stair turret rises beyond the long wing.
    p.house(0.914, 0.902, 0.285, 0.824, 0.858, 1.173, 1)
    p.house(0.914, 0.902, 1.481, 0.871, 0.884, 0.898, 2, False)
    if p.south:
        p.dome(0.914, 0.902, 2.409, 0.515, 0.476)
    else:
        p.cover(0.914, 0.902, 2.413, 1.061, 1.084, 0.658, True)
    for x in (-0.819, 0.105):
        for y in (-0.585, -0.243):
            p.block(x, y, 0.294, 0.078, 0.073, 0.297, "pine")
    p.block(-0.358, -0.412, 0.578, 1.124, 0.493, 0.079, "line")
    book(p, -0.364, -0.414, 0.683, 0.681)
    p.jar(0.058, -0.567, 0.657, 0.057, "ink")
    p.rail(-1.114, -1.061, 0.283, 0, 0.139, 1, 0.213, "pine")
    p.rail(-1.114, -0.422, 0.283, 0, 0.264, 2, 0.213, "pine")
    p.rail(-0.077, -1.115, 0.283, 0.507, 0, 3, 0.213, "pine")
    p.tree(-1.089, 0.153, 0.857, p.north, base=0.28)


def university(p):
    """Low teaching cloister and an exposed armillary above the corner walk."""
    p.path(-0.37, -0.415, 2.063, 1.951, 9, 9)
    for x, y, w, d, n, turn in ((-0.016, 0.936, 2.634, 0.723, 5, False), (0.977, -0.436, 0.694, 1.78, 3, True)):
        p.terrace(x, y, 0.013, w + 0.058, d + 0.047, 0.144)
        p.walk(x, y, 0.157, w, d, 0.796, n, turn)
        p.cover(x, y, 1.052, w + 0.176, d + 0.174, 0.304 if p.south else 0.452)
    p.terrace(-0.46, 0.406, 0.022, 0.78, 0.357, 0.135)
    p.steps(-0.46, 0.221, 0.157, 0.582, 2)
    p.block(-0.459, 0.398, 0.157, 0.528, 0.324, 0.071, "dress")
    p.block(-0.459, 0.398, 0.217, 0.316, 0.208, 0.29, "line")
    p.block(-0.459, 0.398, 0.48, 0.591, 0.355, 0.064, "wood")
    book(p, -0.459, 0.394, 0.564, 0.471)
    for x, y in river.BENCHES:
        for t in (-0.742, 0, 0.742):
            p.block(x + t, y, 0.032, 0.097, 0.202, 0.174, "beam")
            p.block(x + t, y, 0.024, 0.139, 0.234, 0.053, "dress")
        p.block(x, y, 0.188, 1.788, 0.24, 0.073, "wood")
        for t in (-0.598, 0, 0.598):
            p.block(x + t, y, 0.261, 0.421, 0.225, 0.028, "team")
            p.block(x + t, y - 0.108, 0.252, 0.404, 0.02, 0.022, "gilt")
    # A pierced celestial sphere, visible through from both street elevations.
    x, y = 0.964, 0.911
    p.post(x, y, 1.16, 0.352, 0.217, "dress")
    p.post(x, y, 1.49, 0.075, 0.284, "line")
    p.post(x, y, 1.564, 0.318, 0.059, "gilt")
    for r, a, b, mat in (
        (0.454, pi / 2, -pi / 4, "gilt"),
        (0.398, 0.77, 0.831, "bronze"),
        (0.376, -0.72, 0.68, "gilt"),
        (0.424, 0, 0, "bronze"),
    ):
        kit.ring(r, 0.029, (x, y, 1.946), p.mat[mat], rot=(a, 0, b), segments=36)
    kit.sphere(0.118, (x, y, 1.946), p.mat["gilt"])
    p.rod((x - 0.199, y, 1.526), (x + 0.214, y, 2.417), 0.021, "gilt")


def rosette(p, x, y, z, r, clock=False):
    """Stone tracery and glass petals on the south elevation."""

    def face(a, b, radius, mat, depth=0.036, offset=0):
        p.rod((x + a, y - offset, z + b), (x + a, y - depth - offset, z + b), radius, mat)

    face(0, 0, r * 1.12, "dress")
    face(0, 0, r, "ivory" if clock else "lead", 0.025, 0.027)
    kit.ring(r, 0.024, (x, y - 0.048, z), p.mat["gilt" if clock else "wall"], (pi / 2, 0, 0))
    for i in range(12):
        a = tau * i / 12
        c, s = cos(a), sin(a)
        if clock:
            p.rod(
                (x + 0.711 * r * c, y - 0.063, z + 0.711 * r * s),
                (x + 0.932 * r * c, y - 0.063, z + 0.932 * r * s),
                0.011,
                "lead",
            )
        else:
            face(0.713 * r * c, 0.713 * r * s, r * 0.178, ("glass", "red", "paper")[i % 3], 0.014, 0.055)
            p.rod((x, y - 0.076, z), (x + c * r * 0.497, y - 0.076, z + s * r * 0.497), 0.012, "gilt")
    if clock:
        for a, h in ((0.71, 0.79), (2.77, 0.55)):
            p.rod((x, y - 0.081, z), (x + cos(a) * r * h, y - 0.081, z + sin(a) * r * h), 0.018, "ink")
    face(0, 0, r * (0.128 if clock else 0.29), "gilt", 0.019, 0.076)


def town_center(p):
    """Guildhall and covered council stair above a broad processional apron."""
    p.path(-0.047, -0.943, 1.504, 1.957, 7, 9)
    p.path(-0.047, -0.716, 3.57, 0.602, 16, 3)
    p.terrace(-0.158, 0.767, 0.018, 3.304, 1.948, 0.268)
    p.steps(-0.067, -0.206, 0.286, 1.241, 3, 0.131)
    p.walk(-0.405, 0.792, 0.286, 2.554, 1.543, 0.814, 4)
    p.house(-0.405, 0.987, 0.286, 2.269, 0.867, 0.809, 3)
    p.house(-0.422, 0.774, 1.192, 2.638, 1.595, 1.019, 5, False)
    p.cover(-0.417, 0.778, 2.242, 2.913, 1.887, 0.545 if p.south else 0.962)
    # A projecting musicians' gallery hangs from the upper storey.
    p.block(-0.14, -0.197, 1.164, 1.608, 0.493, 0.07, "dress")
    p.rail(-0.908, -0.407, 1.234, 1.545, 0, 9, 0.237, "wall" if p.south else "pine")
    for x in (-0.906, 0.635):
        p.rail(x, -0.411, 1.234, 0, 0.354, 2, 0.234, "wall" if p.south else "pine")
        p.rod((x, 0.055, 0.858), (x, -0.391, 1.185), 0.051, "frame")
    p.block(-0.121, -0.438, 1.115, 0.688, 0.033, 0.358, "team")
    p.block(-0.121, -0.46, 1.11, 0.688, 0.014, 0.049, "gilt")
    rosette(p, -0.121, -0.478, 1.302, 0.109)
    x, y = 1.178, 0.492
    p.terrace(x, y, 0.014, 1.206, 1.423, 0.15)
    p.house(x, y, 0.164, 1.023, 1.199, 1.314, 1)
    p.block(x, y, 1.509, 1.076, 1.254, 1.03, "wall")
    for s in (-1, 1):
        p.block(x + s * 0.519, y - 0.615, 1.507, 0.137, 0.153, 1.079, "dress")
    p.arch(x - 0.55, y, 1.705, 0.384, 0.702, True, "aqua" if p.south else "glass")
    p.stripe(x, y, 2.495, 1.172, 1.327)
    rosette(p, x, y - 0.648, 2.051, 0.35, True)
    if p.south:
        p.walk(x, y, 2.602, 1.031, 1.117, 0.603, 2)
        p.dome(x, y, 3.303, 0.654, 0.587)
    else:
        p.cover(x, y, 2.623, 1.357, 1.469, 0.628, True)
        p.walk(x, y, 3.048, 0.559, 0.576, 0.378, 1)
        p.spire(x, y, 3.512, 0.476, 0.613)
    # A low guild annex with an open side faces the traffic on the square.
    p.terrace(-1.326, -0.88, 0.012, 0.936, 1.229, 0.142)
    p.house(-1.325, -0.87, 0.155, 0.793, 1.078, 0.837, 1)
    p.cover(-1.328, -0.876, 1.019, 1.064, 1.42, 0.378 if p.south else 0.568)
    for s in (-1, 1):
        p.flag(s * 0.835, -1.526, 0.012, 1.449, 0.407, pi if s < 0 else 0)
        p.jar(s * 0.834, -1.221, 0.031, 0.123, "aqua" if p.south else "brick")
    p.tree(1.506, -1.251, 1.299, p.north)
    p.tree(1.606, 1.538, 0.976)
    p.block(-0.047, -1.208, 0.036, 1.023, 1.224, 0.009, "team")
    for s in (-1, 1):
        p.block(-0.047 + s * 0.438, -1.207, 0.046, 0.033, 1.217, 0.01, "gilt")
    for r, m in ((0.281, "gilt"), (0.202, "team"), (0.107, "gilt")):
        p.block(-0.047, -1.165, 0.052 - 0.042 * r, r * 1.8, r * 1.8, 0.011, m, pi / 4)


def temple(p):
    p.terrace(0, 0.186, 0.012, 2.639, 2.399, 0.156)
    p.terrace(0, 0.193, 0.168, 2.48, 2.262, 0.148)
    p.steps(-0.151, -0.95, 0.316, 1.107, 4, 0.118)
    if p.south:
        # A domed sanctuary, four lower half domes and a freestanding campanile.
        x, y = -0.158, 0.376
        p.block(x, y, 0.316, 1.554, 1.455, 1.348, "wall")
        p.stripe(x, y, 1.497, 1.672, 1.538, 0.118)
        for side in (False, True):
            a, b = (x - 0.752, y) if side else (x, y - 0.72)
            p.post(a, b, 0.321, 0.889, 0.478, "dress")
            p.post(a, b, 0.357, 0.843, 0.495, "wall")
            p.post(a, b, 1.169, 0.093, 0.517, "team")
            p.dome(a, b, 1.271, 0.519, 0.353, "tile")
            p.arch(a - 0.485 * side, b - 0.485 * (not side), 0.337, 0.501, 0.777, side, "aqua" if side else "dark")
        p.post(x, y, 1.583, 0.651, 0.783, "wall")
        for i in range(16):
            a = tau * i / 16
            u, v = cos(a), sin(a)
            p.block(x + 0.775 * u, y + 0.775 * v, 1.701, 0.062, 0.156, 0.326, "aqua", a)
            p.post(x + 0.804 * u, y + 0.804 * v, 1.813, 0.214, 0.017, "gilt")
            p.block(
                x + 0.783 * cos(a + 0.196),
                y + 0.783 * sin(a + 0.196),
                1.685,
                0.084,
                0.066,
                0.411,
                "brick",
                a + 0.196,
            )
        p.post(x, y, 2.101, 0.086, 0.828, "team")
        p.dome(x, y, 2.213, 0.867, 0.834)
        x, y = 0.973, 0.151
        p.block(x, y, 0.32, 0.603, 0.611, 2.158, "ivory")
        for i in range(9):
            p.block(x, y, 0.375 + i * 0.233, 0.63, 0.635, 0.049, "brick")
        for a in (False, True):
            p.arch(x - 0.323 * a, y - 0.323 * (not a), 1.65, 0.258, 0.553, a, "aqua", "wall")
        p.stripe(x, y, 2.344, 0.733, 0.744)
        p.bell(x, y, 2.456, 0.639)
        p.tree(0.883, 1.17, 1.025, base=0.323)
    else:
        # A high cross-gabled nave, a rose window, deep shadow between spires.
        x = -0.185
        p.block(x, 0.293, 0.316, 1.221, 2.167, 1.658, "wall")
        p.stripe(x, 0.293, 1.91, 1.352, 2.291, 0.074)
        p.cover(x, 0.293, 2.018, 1.527, 2.328, 1.013)
        p.arch(x, -0.807, 0.317, 0.61, 0.943, fill="dark", band=0.097)
        rosette(p, x, -0.837, 1.615, 0.303)
        for s in (-1, 1):
            a = x + s * 0.576
            p.block(a, -0.811, 0.32, 0.158, 0.244, 1.828, "dress")
            p.spire(a, -0.811, 2.138, 0.149, 0.518)
            for k in range(6):
                p.block(a, -0.819, 0.49 + k * 0.278, 0.194, 0.283, 0.066, "wall")
        for i in range(4):
            y = -0.673 + i * 0.648
            p.block(-0.927, y, 0.32, 0.284, 0.149, 1.612, "dress")
            p.block(-0.976, y, 0.32, 0.319, 0.191, 0.338, "stone")
            p.rod((-1.079, y, 0.875), (-0.817, y, 1.846), 0.095, "wall", 0.065)
            p.block(-0.927, y, 1.861, 0.36, 0.214, 0.087, "wall")
            if i < 3:
                p.arch(-0.811, y + 0.323, 0.622, 0.326, 1.107, True, "glass" if i % 2 else "paper")
        p.block(0.856, 0.484, 0.319, 0.806, 0.847, 2.289, "dress")
        p.block(0.856, 0.484, 1.563, 0.85, 0.882, 0.99, "wall")
        p.arch(0.856, 0.026, 1.698, 0.348, 0.628, fill="glass")
        p.arch(0.856, 0.044, 0.614, 0.306, 0.728, fill="paper")
        p.stripe(0.856, 0.484, 2.483, 0.99, 1.026)
        p.bell(0.856, 0.484, 2.598, 0.837)
        p.tree(0.999, -0.559, 0.941, base=0.322)
    for x in (-0.896, 0.579):
        p.post(x, -1.124, 0.017, 0.421, 0.074, "dress")
        p.turned(x, -1.124, 0.432, [(0, 0.079), (0.115, 0.167), (0.143, 0.165)], "bronze")
        for a in range(5):
            p.rod(
                (x + 0.064 * cos(a * 1.26), -1.124 + 0.063 * sin(a * 1.26), 0.549),
                (x + 0.086 * cos(a * 1.26), -1.124 + 0.089 * sin(a * 1.26), 0.712 + 0.041 * (a % 2)),
                0.047,
                "lamp",
                0.003,
            )


def pavilion(p, x, y, r, z):
    """Scalloped, radially seamed command tent. Two gores fold away at the door."""

    def at(i, d, h):
        a = tau * i / 16
        return x + r * d * cos(a), y + r * d * sin(a), h

    for i in range(16):
        mat = "team" if i % 4 == 1 else "ivory" if p.south else "canvas"
        if i not in (11, 12):
            p.mesh.hexa(
                [at(j, d, h) for h in (0.033, z) for j, d in ((i, 0.92), (i + 1, 0.92), (i + 1, 0.97), (i, 0.97))],
                p.mat[mat],
            )
        p.rod(at(i, 0.954, 0.028), at(i, 0.954, z + 0.028), 0.012, "beam")
        for k in range(5):

            def pitch(j, t, dz):
                return at(j, 1.079 - t, z + dz + 0.664 * t - 0.129 * sin(pi * t))

            p.mesh.hexa(
                [
                    pitch(j, t, dz)
                    for dz in (-0.021, 0)
                    for j, t in ((i, k / 5), (i + 1, k / 5), (i + 1, (k + 1) / 5), (i, (k + 1) / 5))
                ],
                p.mat[mat],
            )
        p.rod(at(i, 1.08, z - 0.043), at(i + 1, 1.08, z - 0.043), 0.046, "team" if i % 2 else "gilt")
    p.post(x, y, 0.025, z + 0.791, 0.026, "wood")
    p.post(x, y, z + 0.662, 0.135, 0.054, "gilt")
    p.flag(x, y, z + 0.677, 0.678, 0.419, pi)


def barracks(p):
    """Two bed rows on the edge of a drill square beside the command tent."""
    p.path(0.513, -0.579, 1.475, 1.48, 6, 7)
    pavilion(p, 0.603, 0.733, 0.638, 0.797)
    if p.south:
        # A canvas shade over the officers' open loggia. A low, warm
        # silhouette between the high command tent and the bed tents.
        p.terrace(-0.766, 0.668, 0.018, 1.077, 1.191, 0.105)
        p.walk(-0.766, 0.668, 0.119, 0.976, 1.079, 0.727, 2, True)
        p.cover(-0.766, 0.668, 0.969, 1.213, 1.362, 0.356)
        p.rail(-1.219, 0.153, 0.126, 0.865, 0, 4, 0.187, "aqua")
        for a in (-1.052, -0.749, -0.447):
            p.jar(a, 0.344, 0.124, 0.132, "tile" if a == -0.749 else "aqua")
    else:
        river.tent(p, -0.756, 0.61, 1.094, 1.236, 1.024)
    river.tent(p, -0.811, -0.749, 0.993, 1.049, 0.841)
    # Pegged guy ropes and a pair of round painted practice targets.
    for x, y in ((0.968, -0.365), (0.929, -0.967)):
        for s in (-1, 1):
            p.rod((x - 0.072, y + s * 0.198, 0.023), (x, y, 0.782), 0.031, "pine")
        p.rod((x + 0.193, y, 0.022), (x, y, 0.781), 0.035, "wood")
        for i, (r, m) in enumerate(
            ((0.245, "beam"), (0.22, "straw"), (0.16, "brick"), (0.101, "ivory"), (0.05, "red"))
        ):
            p.rod((x - 0.13 - i * 0.017, y, 0.581), (x - 0.028 - i * 0.017, y, 0.581), r, m)
    p.flag(0.166, -1.207, 0.028, 1.762, 0.452, 0.218)
    m = models.BM()
    for x, y, s in ((0.278, -0.19, 0.284), (0.582, -0.191, 0.251), (0.324, -0.203, 0.185)):
        models._crate(m, x, y, s=s, rot=x - 0.291, z=0.321 if s == 0.185 else 0.031)
    models._barrel(m, 0.218, -0.557, 0.032, 0.142, 0.325)
    for j in range(116):
        x, y = p.rng.uniform(-1.35, 1.27), p.rng.uniform(-1.28, 1.26)
        if x < -0.252 or y > 0.23:
            p.block(x, y, 0.011, 0.071, 0.01, 0.007, "straw", p.rng.uniform(0, pi))


def stable(p):
    """Low open stalls under a hayloft, loose horses in a split-rail paddock."""
    m = models.BM()
    p.block(0, 0.848, 0.013, 2.584, 0.92, 0.092, "wood")
    p.block(0, 1.219, 0.094, 2.516, 0.092, 0.86, "frame")
    p.walk(0, 0.774, 0.061, 2.552, 0.953, 0.94, 4, stone=p.south)
    for i in range(5):
        x = (i - 2) * 0.609
        p.block(x, 0.849, 0.104, 0.066, 0.859, 0.597, "pine")
        if i < 4:
            p.block(x + 0.305, 0.833, 0.106, 0.521, 0.74, 0.073, "straw")
        if i in (0, 3):
            for j in range(6):
                p.block(x + 0.087 + j * 0.088, 0.356, 0.088, 0.082, 0.05, 0.383, "wood")
            p.rod((x + 0.041, 0.32, 0.122), (x + 0.546, 0.32, 0.458), 0.028, "beam")
            p.block(x + 0.304, 0.316, 0.444, 0.531, 0.073, 0.053, "line")
    for i in range(9):
        p.block(-1.253, 0.423 + i * 0.097, 0.094, 0.042, 0.092, 0.83, "wood")
    p.rod((-1.286, 0.372, 0.129), (-1.286, 1.211, 0.887), 0.044, "beam")
    p.cover(0, 0.769, 1.119, 2.871, 1.337, 0.387 if p.south else 0.613)
    if p.north:
        p.house(0.494, 0.692, 1.287, 0.648, 0.788, 0.446, 1)
        p.cover(0.494, 0.687, 1.75, 0.877, 1.029, 0.349)
    else:
        p.jar(-1.108, 0.017, 0.031, 0.153, "aqua")
        p.jar(-0.851, 0.052, 0.032, 0.101, "tile")
    models._paddock_horse(-0.507, -0.758, rot=2.812, coat="bay" if p.north else "grey", s=0.676)
    models._paddock_horse(0.567, -0.184, rot=-1.29, coat="grey" if p.north else "bay", graze=True, t=0.61, s=0.595)
    models._trough(m, -1.194, -0.955, rot=1.498, length=0.573)
    for x, y, z in ((-0.997, -0.327, 0), (-0.734, -0.309, 0), (-0.876, -0.321, 0.128)):
        models._hay_bale(m, x, y, z, 0.131)
    models._hay_pile(m, 0.992, -1.007, 0.204)
    for x, y, u, v, n in (
        (-1.37, 0.296, 0, -1.671, 5),
        (1.37, 0.296, 0, -1.671, 5),
        (-1.37, -1.375, 1.43, 0, 4),
        (0.741, -1.375, 0.629, 0, 2),
    ):
        p.rail(x, y, 0.013, u, v, n, 0.296, "pine")
    for x in (0.06, 0.741):
        p.post(x, -1.375, 0.012, 0.448, 0.046, "frame")
        p.post(x, -1.375, 0.361, 0.099, 0.05, "team")
    p.flag(-1.316, 0.232, 0.023, 1.403, 0.323, -0.755)
    for j in range(148):
        p.block(
            p.rng.uniform(-1.279, 1.26),
            p.rng.uniform(-1.31, 0.214),
            0.014,
            0.073,
            0.012,
            0.007,
            "straw",
            p.rng.random() * pi,
        )


def curtain(p, x, y, length, side=False):
    """Broken courses of ashlar, corbels, parapet and cut merlons."""

    def wall(u, z, w, d, h, mat, offset=0):
        a, b = (x - offset, y + u) if side else (x + u, y - offset)
        p.block(a, b, z, w, d, h, mat, side * pi / 2)

    wall(0, 0.019, length, 0.268, 0.863, "cobble")
    shades = kit.variants(p.mat["stone" if p.east else "wall" if p.south else "dress"], 0.164)
    for row in range(6):
        n = max(2, round(length / 0.29) + row % 2)
        for i in range(n):
            wall(
                ((i + 0.5) / n - 0.5) * length,
                0.024 + 0.14 * row,
                length / n - 0.007,
                0.289,
                0.137,
                p.rng.choice(shades),
            )
    wall(0, 0.828, length, 0.324, 0.11, "line")
    wall(0, 0.943, length, 0.372, 0.074, "dress")
    n = max(2, round(length / 0.349))
    for i in range(n):
        t = ((i + 0.5) / n - 0.5) * length
        wall(t, 0.764, 0.094, 0.125, 0.166, "dress", 0.128)
        wall(t, 1.012, 0.202, 0.236, 0.189, "wall", 0.048)
        wall(t, 1.197, 0.211, 0.243, 0.031, "dress", 0.048)


def bastion(p, x, y, h):
    if p.north:
        p.turned(x, y, 0.015, [(0, 0.476), (0.213, 0.467), (0.438, 0.389), (h, 0.387)], "dress", 16, False)
        for j in range(7):
            for i in range(12):
                a = tau * (i + 0.5 * (j % 2)) / 12
                z = 0.41 + j * (h - 0.424) / 7
                p.block(
                    x + 0.374 * cos(a),
                    y + 0.374 * sin(a),
                    z,
                    0.056,
                    0.2,
                    (h - 0.424) / 7 - 0.012,
                    "stone" if (i + 2 * j) % 4 else "dress",
                    a,
                )
        p.post(x, y, h - 0.136, 0.095, 0.429, "team")
        p.post(x, y, h - 0.041, 0.092, 0.474, "wall")
        for i in range(10):
            a = tau * i / 10
            p.block(x + 0.402 * cos(a), y + 0.402 * sin(a), h + 0.046, 0.135, 0.145, 0.167, "stone", a)
        p.spire(x, y, h + 0.183, 0.496, 0.79)
        for side in (False, True):
            p.arch(x - 0.405 * side, y - 0.405 * (not side), h - 0.724, 0.108, 0.362, side, "ink", "wall", 0.032)
    else:
        p.block(x, y, 0.023, 0.806, 0.802, h, "wall")
        for s in (-1, 1):
            for t in (-1, 1):
                for i in range(8):
                    p.block(
                        x + s * 0.362,
                        y + t * 0.362,
                        0.028 + i * h / 8,
                        0.14,
                        0.134,
                        h / 8 - 0.009,
                        "brick" if p.south and i % 2 else "dress",
                    )
        p.stripe(x, y, h - 0.117, 0.927, 0.927, 0.102)
        for side in (False, True):
            p.arch(x - 0.409 * side, y - 0.409 * (not side), h - 0.756, 0.144, 0.385, side, "ink", "frame", 0.043)
        if p.east:
            p.walk(x, y, h + 0.019, 0.789, 0.77, 0.424, 2, stone=False)
            p.cover(x, y, h + 0.555, 1.114, 1.108, 0.412, tile="roof")
        else:
            p.block(x, y, h + 0.013, 0.979, 0.979, 0.09, "brick")
            for s in (-1, 1):
                for k in (-1, 0, 1):
                    for turn in (False, True):
                        a, b = (s * 0.414, k * 0.285) if turn else (k * 0.285, s * 0.414)
                        p.block(x + a, y + b, h + 0.094, 0.156, 0.156, 0.262, "wall")
                        p.block(x + a, y + b, h + 0.349, 0.187, 0.19, 0.051, "dress")


def castle(p):
    """Four corner towers. A gap between the gate and keep exposes the court."""
    p.path(0, -0.861, 1.174, 2.099, 5, 9)
    for s in (-1, 1):
        curtain(p, s * 1.482, 0.053, 2.826, True)
        curtain(p, s * 1.071, -1.443, 0.752)
        bastion(p, s * 1.355, -1.351, 1.347 if p.east else 1.558)
        bastion(p, s * 1.355, 1.351, 1.745 if p.east else 1.896)
    curtain(p, 0, 1.453, 2.896)
    for s in (-1, 1):
        p.block(0.562 * s, -1.373, 0.013, 0.359, 0.565, 1.305, "dress")
        for i in range(7):
            p.block(0.579 * s, -1.666, 0.036 + i * 0.172, 0.32, 0.079, 0.163, "wall" if i % 2 else "dress")
        p.block(0.574 * s, -1.723, 0.661, 0.248, 0.035, 0.532, "team")
        p.block(0.574 * s, -1.749, 0.683, 0.25, 0.022, 0.047, "gilt")
    p.arch(0, -1.607, 0.041, 0.736, 1.145, stone="wall", band=0.119)
    p.block(0, -1.353, 1.184, 1.422, 0.573, 0.223, "dress")
    p.stripe(0, -1.374, 1.344, 1.521, 0.63, 0.093)
    for x in (-0.317, -0.227, -0.136, -0.045, 0.045, 0.136, 0.227, 0.317):
        p.post(x, -1.527, 0.823, 0.39, 0.018, "lead")
    if p.south:
        for i in range(5):
            p.block((i - 2) * 0.318, -1.543, 1.436, 0.198, 0.221, 0.226, "wall")
    else:
        p.cover(0, -1.37, 1.479, 1.75, 0.879, 0.407)
    if p.east:
        p.mesh.loft(
            [
                [(a * w, b * d, z) for a, b in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
                for w, d, z in ((1.038, 1.034, 0.021), (0.861, 0.848, 0.972))
            ],
            p.mat["cobble"],
        )
        for j in range(5):
            p.block(0, 0, 0.101 + j * 0.161, 2.068 - j * 0.06, 2.068 - j * 0.06, 0.044, "stone")
        for j, (z, w, d) in enumerate(((0.982, 1.924, 1.609), (1.999, 1.394, 1.157), (2.946, 0.98, 0.862))):
            p.hall(0, 0.099, z, w, d, 0.678, 5 if j == 0 else 3, 2, "pine", "chalk", "ink", door=j == 0)
            p.roof(0, 0.099, z + 0.711, w + 0.531, d + 0.486, 0.526, "jade" if j == 2 else "roof", trim="team")
        for x in (-0.264, 0.264):
            p.rod((x, 0.099, 4.15), (1.29 * x, 0.099, 4.446), 0.051, "gilt", 0.005)
    else:
        p.terrace(0, 0.453, 0.016, 1.918, 1.698, 0.377)
        p.steps(0, -0.391, 0.393, 0.913, 4)
        p.house(0, 0.449, 0.394, 1.721, 1.509, 1.061)
        p.house(0, 0.449, 1.468, 1.825, 1.581, 1.072, 4, False)
        if p.south:
            p.walk(0, 0.465, 2.587, 1.742, 1.486, 0.521, 3)
            p.cover(0, 0.454, 3.211, 2.04, 1.762, 0.49)
            for x in (-0.833, 0.833):
                p.flag(x, 0.11, 3.342, 0.916, 0.39, pi if x < 0 else 0)
        else:
            p.cover(0, 0.428, 2.567, 2.082, 1.865, 0.879, True)
            p.house(0.2, 0.57, 3.117, 0.752, 0.716, 0.566, 2, False)
            p.spire(0.2, 0.57, 3.723, 0.639, 0.747)
            p.flag(-0.723, 0.352, 2.864, 1.349, 0.496, pi)


def wheel(p, x, y, z, r, side=False, paddles=False):
    """Spoked wheel with a forged tyre and through axle."""

    def at(a, t, v):
        u = t * cos(a)
        return (x + v, y + u, z + t * sin(a)) if side else (x + u, y + v, z + t * sin(a))

    for v in (-0.094, 0.094) if paddles else (0,):
        for t, thick, mat in ((r, 0.034, "wood"), (r + 0.019, 0.013, "lead"), (0.82 * r, 0.016, "pine")):
            p.mesh.tube([at(tau * i / 32, t, v) for i in range(33)], thick, p.mat[mat])
        for i in range(12):
            a = tau * i / 12
            p.rod(at(a, 0, v), at(a, r, v), 0.021, "wood")
            p.rod(at(a, 0.88 * r, v - 0.031), at(a, 0.88 * r, v + 0.031), 0.014, "gilt")
    if paddles:
        for i in range(16):
            a = tau * i / 16
            p.mesh.box(at(a, r, 0), (0.118, 0.264, 0.034), p.mat["wood"], (0, -a, side * pi / 2))
    p.rod(at(0, 0, -0.158), at(0, 0, 0.128), 0.067, "beam")
    p.rod(at(0, 0, -0.173), at(0, 0, -0.142), 0.079, "copper")


def timber(p, x, y, n, length, r=0.089, side=False, z=0.025):
    """End grain, sap rings and irregular bark. Triangular timber stacks."""
    for level in range(n):
        for k in range(n - level):
            u = (k - (n - level - 1) * 0.5) * r * 2.051
            a = p.rng.uniform(-0.039, 0.034)

            def cut(t):
                dx, dy = (u, t + a) if side else (t + a, u)
                return (x + dx, y + dy, z + r * (1 + level * 1.75))

            p.rod(cut(-length / 2), cut(length / 2), r, p.rng.choice(("bark", "pine", "beam")))
            for i, mat in enumerate(("sap", "straw", "sap", "wood")):
                p.rod(cut(-length / 2 - 0.007 * (i + 1)), cut(-length / 2 - 0.007 * i), r * (0.881 - 0.223 * i), mat)


def siege_factory(p):
    """Tall treadwheel hoist, suspended timber and a wheelwright's shed."""
    m = models.BM()
    p.terrace(-0.388, 0.813, 0.016, 1.894, 0.971, 0.106)
    p.walk(-0.388, 0.813, 0.122, 1.785, 0.913, 0.858, 2, stone=p.south)
    p.cover(-0.367, 0.813, 1.102, 2.023, 1.17, 0.414 if p.south else 0.565)
    for j in range(14):
        p.block(-1.212 + j * 0.125, 1.194, 0.104, 0.118, 0.046, 0.943, "pine" if j % 3 else "wood")
    timber(p, -0.418, 0.795, 4, 1.384, 0.089, z=0.122)
    for x in (-1.116, -0.656):
        wheel(p, x, 0.291, 0.241, 0.204)
    # High gantry with rigging clear of the shed roofline.
    for y in (-0.063, 0.741):
        for x in (0.674, 1.22):
            p.block(x, y, 0.017, 0.108, 0.113, 1.966, "frame")
            p.block(x, y, 0.017, 0.17, 0.175, 0.221, "stone")
        for s in (-1, 1):
            p.rod((0.947 + s * 0.266, y, 0.817), (0.947 - s * 0.266, y, 1.857), 0.036, "wood")
    p.block(0.953, 0.333, 1.926, 0.756, 1.004, 0.157, "beam")
    p.stripe(0.953, 0.333, 2.037, 0.824, 1.055)
    p.cover(0.943, 0.333, 2.164, 0.975, 1.237, 0.372)
    wheel(p, 0.951, -0.185, 1.316, 0.473)
    for x in (0.847, 1.035):
        p.rod((x, -0.094, 1.851), (x, -0.97, 2.018), 0.059, "wood")
        p.rod((x, -0.083, 1.493), (x, -0.763, 1.982), 0.039, "pine")
        p.post(x, -0.89, 0.884, 1.107, 0.014, "straw")
    p.rod((0.758, -0.893, 1.991), (1.117, -0.893, 1.991), 0.063, "lead")
    p.block(0.79, -0.882, 0.722, 1.169, 0.16, 0.16, "wood")
    for s in (-1, 1):
        p.rod((0.939, -0.891, 0.987), (0.798 + s * 0.383, -0.89, 0.746), 0.023, "straw")
    models._siege_engine("catapult", -0.43, -0.757, 2.832, s=0.805)
    models._stone_pile(m, 0.978, -1.179, seed=91)
    p.flag(-1.301, 0.412, 0.03, 1.727, 0.381, -0.49)
    if p.east:
        p.lantern(-0.368, 0.278, 1.035, 1.13)


def grain_bin(p, x, y, r, h):
    p.turned(
        x, y, 0.029, [(0, 0.96 * r), (0.114, r), (0.206, 0.97 * r), (h, 0.924 * r)], "wall" if p.south else "wood"
    )
    for i in range(16):
        a = tau * i / 16
        p.rod(
            (x + r * cos(a), y + r * sin(a), 0.114),
            (x + 0.931 * r * cos(a), y + 0.931 * r * sin(a), h),
            0.017,
            "dress" if p.south else "pine",
        )
    for z, mat in ((0.146, "lead"), (0.351, "lead"), (h - 0.137, "team"), (h - 0.049, "gilt")):
        p.post(x, y, z, 0.092 if mat == "team" else 0.033, r + (0.013 if z < 0.42 else -0.001), mat)
    if p.south:
        p.dome(x, y, h + 0.042, r * 1.094, 0.288, "tile")
    else:
        for i in range(5):
            a = (1 - i / 5) * r * 1.201
            p.turned(
                x,
                y,
                h + 0.096 * i,
                [(0, a + 0.035), (0.021, a + 0.031), (0.11, max(0.019, a - r * 0.25))],
                "straw" if p.east else "slate",
                16,
                False,
            )
        p.post(x, y, h + 0.446, 0.134, 0.034, "gilt")


def granary(p):
    """A raised grain loft, a round silo, full baskets and tied sacks."""
    m = models.BM()
    grain_bin(p, -0.48, 0.406, 0.361, 1.111 if p.north else 0.968)
    for x in (0.136, 0.743):
        for y in (-0.189, 0.713):
            p.block(x, y, 0.024, 0.116, 0.109, 0.398, "pine")
            p.post(x, y, 0.274, 0.064, 0.126, "dress")
    p.block(0.446, 0.277, 0.343, 0.856, 1.116, 0.096, "beam")
    p.house(0.446, 0.277, 0.453, 0.738, 0.986, 0.671, 1, wall="sap" if p.north else "wall")
    p.cover(0.439, 0.277, 1.152, 0.988, 1.289, 0.396 if p.south else 0.496, tile="ochre" if p.east else None)
    for x in (0.31, 0.57):
        p.rod((x, -0.63, 0.013), (x, -0.251, 0.469), 0.024, "wood")
    for i in range(5):
        p.rod(
            (0.299, -0.614 + i * 0.084, 0.051 + i * 0.097),
            (0.585, -0.614 + i * 0.084, 0.051 + i * 0.097),
            0.021,
            "pine",
        )
    models._grain_sacks(m, -0.601, -0.483)
    for x, y, r in ((-0.192, -0.321, 0.158), (-0.144, -0.71, 0.131), (0.746, -0.712, 0.117)):
        p.turned(x, y, 0.018, [(0, r * 0.726), (0.229, r), (0.247, r * 1.024)], "straw", 12, False)
        for z in (0.072, 0.15, 0.222):
            p.post(x, y, z, 0.014, r * (0.814 + z), "pine")
        p.turned(x, y, 0.269, [(0, 0.985 * r), (0.091, 0.013)], "wheat")
        for i in range(42):
            a = p.rng.random() * tau
            t = p.rng.random() * 0.932
            p.block(x + t * r * cos(a), y + t * r * sin(a), 0.268 + 0.084 * (1 - t), 0.022, 0.018, 0.019, "canvas", a)
    if p.east:
        p.lantern(0.126, -0.293, 1.114)


def lumber_camp(p):
    """Green logs, a low open drying rack and a working stump in the clearing."""
    m = models.BM()
    p.walk(0.183, 0.441, 0.034, 1.297, 0.684, 0.644, 2, stone=False)
    p.cover(0.154, 0.441, 0.79, 1.529, 0.932, 0.325 if p.south else 0.421, tile="ochre" if p.east else None)
    timber(p, 0.16, 0.431, 3, 1.102, 0.084)
    timber(p, -0.421, -0.527, 3, 0.857, 0.101)
    for x in (-0.752, -0.174):
        p.mesh.tube(
            [(x, -0.868, 0.029), (x, -0.619, 0.482), (x, -0.531, 0.556), (x, -0.429, 0.496), (x, -0.21, 0.027)],
            0.013,
            p.mat["straw"],
        )
    models._chopping_block(m, 0.53, -0.608)
    models._wood_chips(m, 0.53, -0.607, seed=26, n=19, r=0.281)
    p.flag(-0.681, 0.163, 0.024, 1.18, 0.296, -0.517)
    for i in range(4):
        p.rod((-0.868 + i * 0.056, 0.296, 0.018), (-0.763 + i * 0.062, 0.637, 0.719 + 0.043 * i), 0.039, "bark")
    if p.east:
        p.lantern(0.662, 0.046, 0.747, 0.811)


def lumber_mill(p):
    """Overshot water wheel, stone mill race and a board coming off the table."""
    m = models.BM()
    models._mill_race(m, -0.649, -0.97, 0.968, 0.398)
    start = len(p.mesh.bm.verts)
    wheel(p, -0.647, -0.028, 0.631, 0.504, True, True)
    p.mesh.mark_part("mill_rotor", start)
    p.rod((-0.669, -0.028, 0.631), (0.366, -0.028, 0.631), 0.064, "beam")
    for x in (-0.838, -0.459):
        p.block(x, 0.756, 0.055, 0.066, 0.087, 1.185, "frame")
        p.block(x, 0.539, 1.174, 0.052, 0.796, 0.151, "wood")
    # Painted fascia and a broken sheet of water over the buckets. The
    # outward strip remains visible from both the HUD and map cameras.
    p.stripe(-0.87, 0.54, 1.196, 0.021, 0.802, 0.099)
    p.stripe(0.27, -0.197, 0.824, 1.074, 0.074, 0.126)
    for i in range(7):
        u = -0.778 + 0.042 * i
        p.mesh.tube(
            [(u, 0.18, 1.245), (u, 0.105, 1.236), (u, 0.036, 1.193), (u, -0.009, 1.112 - 0.016 * (i % 3))],
            0.024,
            p.mat["aqua"] if i % 3 else m["water"],
            sides=6,
            radius_end=0.016,
        )
    p.block(-0.649, 0.549, 1.181, 0.398, 0.759, 0.054, "beam")
    p.block(-0.649, 0.547, 1.234, 0.327, 0.755, 0.018, m["water"])
    p.walk(0.273, 0.359, 0.028, 1.029, 0.933, 0.89, 2, stone=p.south)
    p.cover(0.271, 0.349, 1.014, 1.28, 1.14, 0.371 if p.south else 0.521)
    p.block(0.271, 0.741, 0.091, 0.971, 0.066, 0.839, "frame")
    for x in (-0.021, 0.59):
        for y in (-0.186, 0.47):
            p.block(x, y, 0.014, 0.068, 0.072, 0.379, "pine")
    for i in range(5):
        p.block(-0.061 + i * 0.174, 0.056, 0.384, 0.163, 1.186, 0.072, "wood")
    p.block(0.312, -0.261, 0.464, 0.215, 1.193, 0.085, "sap")
    p.block(0.316, 0.135, 0.513, 0.035, 0.169, 0.389, "lead")
    for i in range(5):
        p.block(0.327, 0.042, 0.547 + i * 0.074, 0.04, 0.049, 0.04, "lead", 0.711)
    models._planks(m, 0.402, -0.7, 5, 0.789)
    if p.east:
        p.lantern(0.679, -0.178, 0.955)


def mine(p):
    """A stone adit with a roofed winding gear and a tub on the incline."""
    m = models.BM()
    for i, (x, y, r, h) in enumerate(
        (
            (-0.403, 0.382, 0.468, 0.637),
            (0.394, 0.456, 0.469, 0.878),
            (-0.552, 0.083, 0.333, 0.381),
            (0.588, -0.036, 0.316, 0.376),
            (0.091, 0.443, 0.392, 0.574),
            (-0.198, 0.698, 0.261, 0.421),
        )
    ):
        rock = kit.sphere(
            r,
            (x, y, h * 0.231),
            m["dark_stone" if i % 3 == 0 else "rock"],
            scale=(1, 0.89, h * 0.756 / r),
            subdiv=2,
            smooth=False,
        )
        kit.lumpy(rock, strength=0.134, size=0.287, seed=181 + i)
        for vert in rock.data.vertices:
            vert.co.z = max(vert.co.z, -rock.location.z / rock.scale.z)
    p.block(0, -0.14, 0.011, 0.681, 0.312, 0.665, "dark")
    for s in (-1, 1):
        p.block(0.326 * s, -0.302, 0.012, 0.122, 0.148, 0.751, "frame")
        p.block(0.326 * s, -0.302, 0.015, 0.167, 0.18, 0.148, "stone")
        p.rod((0.328 * s, -0.324, 0.377), (0.119 * s, -0.324, 0.665), 0.036, "wood")
    if p.south:
        p.arch(0, -0.386, 0.022, 0.496, 0.605, stone="wall", band=0.086)
    p.block(0, -0.293, 0.657, 0.864, 0.211, 0.123, "wood")
    p.stripe(0, -0.297, 0.751, 0.924, 0.209, 0.096)
    for x in (-0.332, 0.332):
        for y in (-0.255, 0.391):
            p.rod((x, y, 0.701), (x * 0.632, 0.018, 1.261), 0.048, "frame")
    p.rod((-0.371, 0.013, 1.093), (0.359, 0.013, 1.093), 0.061, "beam")
    wheel(p, -0.296, 0.013, 1.093, 0.202, True)
    p.rod((-0.339, 0.016, 1.291), (-0.688, -0.447, 0.49), 0.012, "straw")
    p.cover(0, 0.041, 1.345, 0.867, 0.808, 0.309)
    p.lantern(0.308, -0.429, 0.674, 0.824)
    models._rails(m, 0, -0.348, -0.935)
    models._ore_cart(m, 0, -0.565, load="stone", seed=62)
    models._ore_heap(m, 0.629, -0.578, seed=16, radius=0.243)
    for i in range(3):
        p.block(
            -0.636 + i * 0.022,
            -0.642,
            0.018 + i * 0.117,
            0.396 - 0.046 * i,
            0.263,
            0.113,
            "dress" if i % 2 else "stone",
            0.096 * i,
        )


def kiln(p, x, y, z, r, h):
    """Tapered brick flue above the corbelled shoulders of the furnace."""
    p.turned(
        x,
        y,
        z,
        [(0, r), (0.46, r), (0.596, r * 0.86), (0.823, r * 0.52), (h - 0.113, r * 0.41), (h, r * 0.467)],
        "brick",
        12,
        False,
    )
    for a, b, c, m in (
        (0.025, 1.047, 0.087, "dress"),
        (0.432, 1.04, 0.081, "lead"),
        (0.573, 0.93, 0.066, "copper"),
        (0.762, 0.641, 0.069, "lead"),
        (h - 0.206, 0.473, 0.069, "team"),
        (h - 0.095, 0.522, 0.104, "copper"),
    ):
        p.post(x, y, z + a, c, b * r, m)
    p.post(x, y, z + h + 0.007, 0.009, r * 0.386, "dark")
    for j in range(5):
        for i in range(12):
            a = tau * (i + j * 0.5) / 12
            b = r * (0.504 - 0.021 * j)
            p.block(
                x + b * cos(a),
                y + b * sin(a),
                z + 0.841 + (h - 1.049) * j / 5,
                0.024,
                b * 0.507,
                (h - 1.049) * 0.183,
                "tile" if (i + j) % 4 == 0 else "brick",
                a,
            )


def smelter(p):
    """Hot tap, moulds, pig metal and an open lean-to behind a bottle furnace."""
    m = models.BM()
    x, y = -0.314, 0.151
    kiln(p, x, y, 0.022, 0.481, 1.847)
    models._furnace_mouth(m, x, y - 0.475, 0.075, 0.362, 0.274)
    p.walk(0.532, 0.422, 0.029, 0.561, 0.808, 0.882, 1, stone=p.south)
    p.cover(0.526, 0.409, 1.021, 0.789, 1.044, 0.357, tile="jade" if p.east else None)
    models._ore_cart(m, 0.538, 0.351, load="coal")
    p.block(-0.308, -0.625, 0.027, 0.269, 0.413, 0.051, "lead")
    glow, hot = models._glow()
    p.block(-0.308, -0.638, 0.079, 0.161, 0.433, 0.009, glow)
    p.block(-0.314, -0.671, 0.087, 0.083, 0.348, 0.006, hot)
    for i in range(3):
        for j in range(3 - i):
            p.block(
                0.147 + j * 0.226 + i * 0.112,
                -0.673,
                0.037 + i * 0.082,
                0.217,
                0.134,
                0.078,
                "copper" if p.south else "lead" if i != 2 else "copper",
                0.065,
            )
    p.turned(0.548, -0.245, 0.017, [(0, 0.116), (0.211, 0.162), (0.237, 0.179)], "lead")
    p.post(0.548, -0.245, 0.254, 0.012, 0.133, glow)
    for i in range(2):
        p.rod((0.553, -0.245, 0.249), (0.698 + i * 0.087, -0.32, 0.611 - 0.08 * i), 0.025, "ink")
    models._ore_heap(m, -0.732, -0.498, seed=115, radius=0.156)
    if p.east:
        p.lantern(0.756, -0.021, 0.896, 0.813)


def cask(p, x, y, z, r, open_top=False):
    h = 2.391 * r
    p.turned(
        x,
        y,
        z,
        [(0, 0.811 * r), (0.151 * h, 0.921 * r), (0.5 * h, r), (0.85 * h, 0.921 * r), (h, 0.811 * r)],
        "wood",
        12,
        False,
    )
    for a, b in ((0.056, 0.891), (0.242, 0.974), (0.747, 0.98), (0.938, 0.884)):
        p.post(x, y, z + h * a, h * 0.053, b * r, "lead")
    p.post(x, y, z + h, 0.012, 0.766 * r, "dark" if open_top else "sap")
    if not open_top:
        p.post(x + 0.346 * r, y, z + h + 0.012, 0.016, 0.151 * r, "bark")


def oil_well(p):
    """A trestle over an open seep, with winding drums and pitch casks."""
    m = models.BM()
    oil = models._oil_mats(m)
    kit.fading_pad(1.5, 1.5, oil["stain"], fade=0.177, opacity=0.982)
    for i, (x, y, r) in enumerate(
        ((0, 0, 0.556), (0.711, -0.843, 0.481), (-0.964, 0.951, 0.307), (-0.479, -1.103, 0.33))
    ):
        models._crude_pool(oil, x, y, r, seed=95 + i, z=0.021, halo=False)
    for i in range(17):
        x = (i - 8) * 0.153
        if abs(x) < 0.451:
            for s in (-1, 1):
                p.block(x, 0.856 * s, 0.012, 0.146, 0.891, 0.058, "pine")
        else:
            p.block(x, 0, 0.012, 0.146, 2.607, 0.058, "pine" if i % 3 else "bark")
    p.post(0, 0, 0.028, 0.108, 0.439, "lead")
    p.post(0, 0, 0.138, 0.01, 0.394, oil["crude"])

    def frame(i, k):
        r = 0.619 - 0.103 * k
        x, y = ((-r, -r), (r, -r), (r, r), (-r, r))[i % 4]
        return x, y, 0.066 + k * 0.499

    for i in range(4):
        p.rod(frame(i, 0), frame(i, 4), 0.083, "frame", 0.056)
        x, y, z = frame(i, 0)
        p.block(x, y, z, 0.218, 0.227, 0.198, "dress")
        for j in range(4):
            p.rod(frame(i, j + 1), frame(i + 1, j + 1), 0.048, "wood")
            for a in (0, 1):
                p.rod(frame(i + a, j), frame(i + 1 - a, j + 1), 0.027, "wood")
    p.post(0, 0, 0.131, 2.102, 0.046, "lead")
    p.block(0, 0, 2.073, 0.739, 0.733, 0.094, "wood")
    p.walk(0, 0, 2.161, 0.663, 0.657, 0.337, 1, stone=False)
    p.cover(0, 0, 2.623, 0.951, 0.936, 0.365, tile="jade" if p.east else None)
    wheel(p, -0.67, 0.01, 0.679, 0.398, True)
    p.rod((-0.668, 0.01, 0.677), (0.688, 0.01, 0.677), 0.097, "beam")
    p.rod((-0.285, 0.01, 0.677), (0.279, 0.01, 0.677), 0.145, "straw")
    p.rod((-0.249, 0.014, 0.766), (-0.031, 0, 2.132), 0.017, "straw")
    p.walk(0.874, 0.879, 0.071, 0.836, 0.736, 0.742, 1, stone=p.south)
    p.cover(0.881, 0.884, 0.941, 1.031, 0.961, 0.311)
    for x, y in ((-0.935, -0.836), (-0.592, -0.961), (-0.901, -1.169), (0.852, 0.844), (1.108, 0.681)):
        cask(p, x, y, 0.072, 0.168, True)
    for x, y in ((0.971, -0.854), (0.603, -1.072), (0.903, -1.214)):
        p.jar(x, y, 0.073, 0.153, "aqua" if p.south else "copper")
    p.rail(-1.311, 0.346, 0.016, 0, 1.017, 4, 0.293, "pine")
    p.rail(-1.311, 1.363, 0.016, 1.774, 0, 6, 0.293, "pine")
    p.flag(1.234, -0.457, 0.031, 1.34, 0.362, -2.398)


def refinery(p):
    """Copper alembics, an exposed condenser coil and an open firing court."""
    m = models.BM()
    p.path(0, 0, 2.683, 2.698, 11, 12)
    kiln(p, -0.769, 0.727, 0.034, 0.489, 2.322)
    models._furnace_mouth(m, -0.769, 0.233, 0.106, 0.38, 0.282)
    p.walk(0.631, 0.868, 0.036, 1.323, 0.863, 0.937, 2, stone=p.south)
    p.cover(0.631, 0.868, 1.09, 1.544, 1.094, 0.402, tile="ochre" if p.east else None)
    for x, y, r, h in ((0.462, 0.427, 0.492, 1.802), (0.921, -0.591, 0.361, 1.068), (-0.16, -0.754, 0.445, 0.797)):
        p.post(x, y, 0.039, 0.183, r * 1.029, "dress")
        p.turned(
            x,
            y,
            0.221,
            [
                (0, r * 0.833),
                (0.144, r),
                (h * 0.692, r),
                (h * 0.796, 0.931 * r),
                (h * 0.891, 0.622 * r),
                (h, 0.272 * r),
                (h + 0.135, 0.261 * r),
            ],
            "copper",
            24,
        )
        for a in (0.132, 0.393, 0.622):
            p.post(x, y, 0.221 + h * a, 0.068, r * 1.025, "team" if a == 0.393 else "lead")
        p.post(x, y, h + 0.304, 0.054, 0.306 * r, "gilt")
        for i in range(12):
            a = tau * i / 12
            p.post(x + r * cos(a), y + r * sin(a), 0.37, h * 0.591, 0.014, "lead")
    # Spiral tube stands proud of the lead cooling vat.
    p.post(-0.934, -0.687, 0.031, 0.647, 0.321, "lead")
    p.post(-0.934, -0.687, 0.677, 0.023, 0.267, "aqua")
    p.mesh.tube(
        [(-0.934 + 0.325 * cos(i * pi / 12), -0.687 + 0.325 * sin(i * pi / 12), 0.231 + i * 0.011) for i in range(81)],
        0.033,
        p.mat["copper"],
    )
    for path in (
        (
            (0.462, 0.427, 2.13),
            (0.462, 0.427, 2.472),
            (-0.122, 0.427, 2.472),
            (-0.122, -0.756, 2.472),
            (-0.122, -0.756, 1.104),
        ),
        ((-0.17, -0.756, 1.084), (-0.17, -0.756, 1.301), (-0.773, -0.756, 1.301), (-0.773, -0.756, 0.586)),
        ((0.91, -0.591, 1.412), (0.91, -0.591, 1.732), (0.51, -0.591, 1.732), (0.51, 0.171, 1.732)),
    ):
        p.mesh.tube(path, 0.043, p.mat["copper"])
        for a, b, z in path[1:-1]:
            p.post(a, b, z - 0.057, 0.111, 0.066, "gilt")
    for i in range(3):
        cask(p, 0.411 + i * 0.349, -1.146, 0.037, 0.146)


def stall(p, x, y, w, side, produce):
    """Draped striped awning, a scalloped fringe and trays of market goods."""

    def at(u, v, z):
        return (x + v, y + u, z) if side else (x + u, y + v, z)

    def plank(u, v, z, a, b, h, m):
        p.block(*at(u, v, z), a, b, h, m, side * pi / 2)

    for s in (-1, 1):
        for t in (-1, 1):
            p.post(*at(s * w * 0.468, t * 0.259, 0.035), 0.909 + 0.098 * t, 0.026, "frame")

    def cloth(u, t, dz):
        return at(u, 0.33 - 0.729 * t, 1.059 - 0.188 * t - 0.091 * sin(pi * t) + 0.081 * (2 * u / w) ** 2 + dz)

    start = len(p.mesh.bm.verts)
    n = 9
    for i in range(n):
        u, v = w * (i / n - 0.5), w * ((i + 1) / n - 0.5)
        mat = ("team" if produce else "aqua" if p.south else "red" if p.east else "brick") if i % 2 == 0 else "ivory"
        for j in range(7):
            p.mesh.hexa(
                [
                    cloth(a, b, dz)
                    for dz in (-0.023, 0)
                    for a, b in ((u, j / 7), (v, j / 7), (v, (j + 1) / 7), (u, (j + 1) / 7))
                ],
                p.mat[mat],
            )
        for j in range(4):

            def edge(k, b):
                return cloth(u + (v - u) * k / 4, 1, -b * (0.081 + 0.056 * sin(k * pi / 4)))

            p.mesh.loft(
                [
                    [
                        (a + side * offset, b + (not side) * offset, c)
                        for a, b, c in (edge(j, 0), edge(j + 1, 0), edge(j + 1, 1), edge(j, 1))
                    ]
                    for offset in (-0.016, 0.011)
                ],
                p.mat[mat],
            )
    if not produce:
        p.mesh.mark_part("linen", start)
    plank(0, -0.061, 0.039, w * 0.923, 0.395, 0.264, "pine")
    plank(0, -0.069, 0.304, w * 0.972, 0.436, 0.045, "wood")
    for i in range(3):
        u = (i - 1) * w * 0.301
        plank(u, -0.089, 0.351, w * 0.282, 0.353, 0.077, "sap")
        plank(u, -0.088, 0.421, w * 0.247, 0.311, 0.01, "beam")
        if produce:
            for j in range(3):
                for k in range(3):
                    a, b, c = at(u + (j - 1) * 0.079, -0.185 + 0.094 * k, 0.432 + p.rng.random() * 0.046)
                    p.turned(a, b, c, [(0, 0.038), (0.05, 0.057), (0.097, 0.02)], ("red", "wheat", "grass")[i], 8)
        else:
            for j in range(3):
                p.rod(
                    at(u - 0.116, j * 0.092 - 0.176, 0.488),
                    at(u + 0.116, j * 0.092 - 0.176, 0.488),
                    0.049,
                    ("jade", "straw", "cinnabar")[(i + j) % 3],
                )
            p.rod(at(u - 0.118, -0.085, 0.577), at(u + 0.118, -0.085, 0.577), 0.053, "canvas")


def market(p):
    """Three-sided exchange, raised store room and two open sales counters."""
    m = models.BM()
    p.path(0, 0, 2.749, 2.731, 11, 11)
    if p.south:
        p.walk(0.044, 0.918, 0.036, 2.411, 0.786, 0.91, 4)
        p.block(0.044, 0.918, 1.038, 2.598, 0.938, 0.103, "wall")
        p.rail(-1.169, 0.539, 1.14, 2.418, 0, 9, 0.211, "aqua")
        for j in range(6):
            p.jar(-0.949 + 0.271 * j, 0.909, 1.144, 0.125, "tile" if j % 2 else "aqua")
        p.walk(0.793, 0.917, 1.147, 0.824, 0.742, 0.53, 1)
        p.dome(0.793, 0.917, 1.767, 0.48, 0.342)
    else:
        p.walk(-0.028, 0.934, 0.037, 2.354, 0.749, 0.846, 4, stone=False)
        p.house(0.397, 0.938, 0.989, 1.507, 0.677, 0.613, 3, False)
        p.cover(0.036, 0.936, 1.625, 2.614, 0.944, 0.491, tile="ochre" if p.east else None)
        p.block(-0.821, 0.91, 0.979, 0.848, 0.732, 0.069, "wood")
        p.rail(-1.173, 0.596, 1.04, 0.817, 0, 4, 0.186, "line")
        for x in (-1.14, -0.51):
            p.post(x, 0.635, 1.023, 0.628, 0.046, "frame")
            if p.east:
                p.lantern(x, 0.491, 1.548, 0.981)
    stall(p, -0.668, -0.473, 1.264, True, True)
    stall(p, 0.664, -0.789, 1.107, False, False)
    for x, y in ((-0.935, 0.776), (-0.637, 0.733), (0.91, -0.144), (0.914, 0.161)):
        cask(p, x, y, 0.037, 0.14)
    for i in range(3):
        p.jar(0.236 * i - 0.166, 0.34, 0.039, 0.119, "tile" if i % 2 else "aqua", True)
    models._grain_sacks(m, -1.107, 0.314)
    p.flag(1.207, 0.257, 0.027, 1.629, 0.427, -1.927)


def dockyard(p):
    """Keep the original slip, framed hull, quay and skiff in local +X."""

    def loft(m, seed):
        # The sail loft is open right through to the slip. Detail every
        # elevation since either end may be the street end after rotation.
        x, y = -0.713, 0.544
        p.terrace(x, y, 0.011, 1.337, 1.408, 0.128)
        p.walk(x, y, 0.139, 1.257, 1.234, 0.881, 2, stone=p.south)
        for s in (-1, 1):
            a = x + s * 0.567
            p.rod((a, y - 0.531, 0.737), (a, y - 0.311, 1.032), 0.042, "frame")
            p.rod((a, y + 0.531, 0.737), (a, y + 0.311, 1.032), 0.042, "frame")
            p.post(a, y, 0.936, 0.108, 0.041, "gilt")
            p.lantern(a, y, 1.025, 0.967)
        p.block(x, y, 1.127, 1.37, 1.342, 0.093, "pine")
        p.stripe(x, y, 1.193, 1.391, 1.358, 0.092)
        p.cover(x, y, 1.335, 1.519, 1.465, 0.422 if p.south else 0.586, tile="jade" if p.east else None)
        # Canvas on battens, drawing bench and coils of cordage.
        for i in range(5):
            v = 0.211 + i * 0.167
            p.rod((-1.176, v, 0.254), (-0.413, v, 0.254), 0.074, "canvas" if i % 2 else "ivory")
            for t in (-1.107, -0.477):
                p.rod((t, v, 0.254), (t + 0.027, v, 0.254), 0.079, "line")
        p.rail(-1.352, 0.013, 0.143, 0, 1.083, 5, 0.269, "frame")
        p.rail(-1.262, 1.156, 0.141, 1.13, 0, 5, 0.247, "frame")
        for v in (0.085, 0.578, 1.065):
            p.post(-1.364, v, 0.124, 0.943, 0.038, "frame")
        # A mast with stays and a bellying, horizontally reefed sail.
        p.post(0.292, -0.398, 0.013, 1.888, 0.039, "pine")
        for t in (-1, 1):
            p.rod((0.293, -0.398, 1.759), (0.295 + t * 0.583, -0.534, 0.064), 0.013, "straw")
            p.rod((0.295, -0.398, 1.824), (0.204, -0.395 + t * 0.763, 0.047), 0.011, "straw")
        p.rod((-0.225, -0.395, 1.374), (0.86, -0.395, 1.552), 0.032, "wood")
        for j in range(8):

            def sail(u, v, dz):
                return (
                    -0.171 + 0.953 * u + 0.092 * v,
                    -0.397 - 0.091 * sin(pi * u) - 0.124 * sin(pi * v) + dz,
                    1.352 + 0.156 * u - 0.672 * v + 0.102 * sin(pi * u) * v,
                )

            for i in range(5):
                corners = [
                    sail(u, v, dz)
                    for dz in (-0.013, 0.005)
                    for u, v in (
                        (j / 8, i / 5),
                        ((j + 1) / 8, i / 5),
                        ((j + 1) / 8, (i + 1) / 5),
                        (j / 8, (i + 1) / 5),
                    )
                ]
                p.mesh.hexa(corners, p.mat["team" if j in (0, 7) or i == 3 else "ivory"])
        for i in range(1, 5):
            p.mesh.tube([sail(j / 12, i / 5, -0.017) for j in range(13)], 0.009, p.mat["straw"])
        p.flag(0.291, -0.398, 1.24, 0.677, 0.387, -0.346)
        models._rope_coil(m, -0.472, -0.472, r=0.106)
        for i in range(3):
            cask(p, 0.185 + 0.342 * i, 1.214, 0.025, 0.159)
        if p.south:
            for x in (-1.249, -0.944, -0.639):
                p.jar(x, 1.355, 0.018, 0.109, "aqua")
        elif p.east:
            p.lantern(-1.349, -0.113, 1.258, 1.237)
        else:
            wheel(p, -0.934, -0.136, 0.662, 0.24)

    models._dockyard_common(models.BM(), p.culture, loft)


def farm(p, stage):
    """Dress the field margins only. Keep crop meshes and worker spots intact."""
    if p.north:
        # Wattle hurdle on the west verge. A straw-capped gate at the back
        # stays put as the field changes, with the pen shelter beneath it.
        for i in range(12):
            p.post(-1.411, -1.095 + i * 0.213, 0.043, 0.299, 0.021, "pine")
        for j in range(4):
            p.mesh.tube(
                [
                    (-1.411 + 0.028 * cos(i * pi / 2 + j * pi), -1.093 + i * 0.1065, 0.108 + j * 0.057)
                    for i in range(23)
                ],
                0.015,
                p.mat["wood"],
                sides=5,
            )
        for x in (0.656, 1.296):
            for y in (0.896, 1.326):
                p.post(x, y, 0.048, 0.517, 0.032, "pine")
        p.block(0.98, 0.897, 0.491, 0.741, 0.071, 0.075, "team")
        kit.tiled_gable(
            0.674,
            0.454,
            0.236,
            (0.977, 1.106, 0.586),
            p.mat["straw"],
            style="thatch",
            overhang=0.089,
            trim=p.mat["beam"],
            end_mat=p.mat["wood"],
            seed=311,
        )
        if stage == "harvested":
            for x in (0.726, 1.064):
                for y in (0.972, 1.238):
                    p.block(x, y, 0.063, 0.316, 0.226, 0.173, "straw")
                    for s in (-1, 1):
                        p.block(x + s * 0.086, y, 0.058, 0.018, 0.234, 0.187, "beam")
    elif p.south:
        # A vine arbour with a slatted sunshade above the end of the rows.
        for a in (-0.449, 0.463):
            for b in (0.734, 1.287):
                p.post(a, b, 0.061, 0.569, 0.043, "dress")
                p.block(a, b, 0.559, 0.113, 0.122, 0.066, "aqua")
            p.block(a, 1.006, 0.627, 0.072, 0.724, 0.053, "wood")
        for i in range(10):
            p.block(-0.493 + 0.11 * i, 1.003, 0.673, 0.07, 0.72, 0.037, "wood")
        for j in range(4):
            p.block(0.017, 0.699 + j * 0.209, 0.654, 1.1, 0.068, 0.047, "pine")
        for j in range(39):
            a, b = p.rng.uniform(-0.481, 0.489), p.rng.uniform(0.684, 1.312)
            p.block(a, b, 0.713, 0.123, 0.078, 0.018, "grass" if j % 3 else "jade", p.rng.random() * pi)
            if stage == "ripe" and j % 4 == 0:
                p.rod((a, b, 0.707), (a, b, 0.491), 0.064, "ink", 0.016)
        for x in (-1.13, -0.859):
            p.jar(x, -0.054, 0.044, 0.115, "tile", stage == "harvested")
    else:
        # Irrigation lift, bamboo runnel and barred rail on the dry quarter.
        wheel(p, 0.241, 0.574, 0.381, 0.267, True, True)
        for x in (0.091, 0.387):
            p.rod((x, 0.314, 0.103), (x, 0.574, 0.39), 0.025, "pine")
            p.rod((x, 0.824, 0.103), (x, 0.574, 0.39), 0.025, "pine")
        for s in (-1, 1):
            p.rod((0.24 + s * 0.089, 0.735, 0.566), (0.24 + s * 0.089, 1.299, 0.211), 0.035, "straw")
        p.rail(0.497, 1.271, 0.069, 0.838, 0, 5, 0.236, "wood")
        p.rail(1.335, 0.225, 0.069, 0, 1.046, 6, 0.236, "wood")
        p.lantern(1.014, 0.579, 0.553, 0.794)
    if stage == "pigs":
        for x in (-0.811, 0.806):
            for s in (-1, 1):
                p.block(x + s * 0.507, -1.397, 0.037, 0.059, 0.067, 0.313, "beam")
            for z in (0.127, 0.263):
                p.block(x, -1.397, z, 1.023, 0.046, 0.048, "wood")
    elif stage in ("ripe", "harvested"):
        for i in range(3):
            p.rod((1.24 - i * 0.114, 0.104, 0.047), (1.206 - i * 0.114, 0.123, 0.336), 0.072, "wheat", 0.036)
            p.post(1.218 - i * 0.114, 0.115, 0.242, 0.033, 0.061, "pine")
            for s in (-1, 1):
                p.rod(
                    (1.206 - i * 0.114, 0.123, 0.291),
                    (1.206 - i * 0.114 + s * 0.079, 0.153, 0.417),
                    0.03,
                    "straw",
                    0.053,
                )


# Heights include the highest finials, with identical framing for every
# seasonal field. The harbour stays inside the default rotated dock bounds.
_BUILDINGS = {
    "town_center": (town_center, 2, 4.41, 1.695, 5.93),
    "library": (library, 1.5, 3.23, 1.26, 4.68),
    "university": (university, 1.5, 2.53, 0.96, 4.36),
    "temple": (temple, 1.5, 4.61, 1.89, 5.91),
    "barracks": (barracks, 1.5, 2.4, 0.875, 4.28),
    "stable": (stable, 1.5, 2.25, 0.795, 4.46),
    "siege_factory": (siege_factory, 1.5, 2.72, 1.035, 4.41),
    "castle": (castle, 2, 4.77, 1.793, 6.39),
    "lumber_camp": (lumber_camp, 1, 1.49, 0.533, 2.86),
    "mine": (mine, 1, 1.83, 0.647, 2.87),
    "granary": (granary, 1, 1.85, 0.684, 2.88),
    "lumber_mill": (lumber_mill, 1, 1.73, 0.633, 2.87),
    "smelter": (smelter, 1, 1.98, 0.697, 2.83),
    "market": (market, 1.5, 2.48, 0.904, 4.32),
    "oil_well": (oil_well, None, 3.18, 1.203, 4.41),
    "refinery": (refinery, 1.5, 2.65, 1.043, 4.36),
    "dockyard": (dockyard, None, 2.16, 0.65, 5.61),
}
KEEP = {"town_center", "library", "university", "temple", "barracks", "stable"}
_SUFFIXES = {"_mediterranean": "mediterranean", "_asian": "asian", "": "european"}
TOPS = {}
PORTRAIT_FRAMING = {}
for suffix in _SUFFIXES:
    for kind, (_, _, height, aim, width) in _BUILDINGS.items():
        if suffix == "_asian" and kind in KEEP:
            continue
        TOPS[kind + suffix] = height
        PORTRAIT_FRAMING[kind + suffix] = ((0, 0, aim), width)
    for stage in ("", "_tilled", "_sprouting", "_growing", "_harvested", "_pigs"):
        TOPS["farm" + stage + suffix] = 1.16
    PORTRAIT_FRAMING["farm" + suffix] = ((0, 0, 0.25), 4.47)
    PORTRAIT_FRAMING["dockyard" + suffix] = ((0.32, -0.32, 0.65), 5.61)
PORTRAIT_FRAMING["temple_mediterranean"] = ((0, 0, 1.50), 5.16)
PORTRAIT_FRAMING["stable_mediterranean"] = ((0, 0, 0.606), 4.43)


def build(name, original):
    """Build a medieval look. Farm callbacks already bind the correct stage."""
    suffix = next(s for s in _SUFFIXES if name.endswith(s))
    kind = name.removesuffix(suffix)
    culture = _SUFFIXES[suffix]
    if kind == "farm" or kind.startswith("farm_"):
        original()
        p = Yard(culture, 311, None)
        farm(p, kind[5:] or "ripe")
        kind = "farm"
    elif kind not in _BUILDINGS or (culture == "asian" and kind in KEEP):
        return original()
    else:
        builder, half, *_ = _BUILDINGS[kind]
        p = Yard(culture, 133 + sum(map(ord, kind)), half)
        builder(p)
    p.finish(kind)
