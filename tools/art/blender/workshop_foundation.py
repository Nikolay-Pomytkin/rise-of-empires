"""Ground at the working edge of a field or a two-tile resource yard.

The original pad still fades into the road. The low relief here follows the
actual loading point, the stack or the runout rather than enclosing the lot.
"""

from math import cos, sin, tau
from random import Random

import kit


def _paint(name, rgb):
    return kit.paint("works_" + name, rgb, tuple(c * 0.32 for c in rgb), scale=16)


class _Ground:
    def __init__(self, kind, era, culture):
        # The crop builder consumes a different amount of randomness at each
        # stage. Keep the whole margin independent of both it and the lot seed.
        rng = Random(f"{kind}:{era}:{culture}")
        self.pick, self.vary = rng.choice, rng.uniform
        self.mesh = kit.MeshBuilder(kind + " margin")
        dry = culture == "mediterranean"
        self.leaf = (
            _paint("olive", (0.165, 0.193, 0.042)),
            _paint("reed", (0.098, 0.249, 0.082))
            if culture == "asian"
            else _paint("meadow", (0.198, 0.298, 0.039)),
            _paint("dry", (0.541, 0.423, 0.106)) if dry else _paint("shoot", (0.343, 0.409, 0.083)),
        )
        self.rock = (
            _paint("shale", (0.172, 0.162, 0.151)),
            _paint("limestone", (0.573, 0.471, 0.302)) if dry else _paint("granite", (0.364, 0.359, 0.312)),
        )

    def wear(self, x, y, rx, ry, mat, z=0.009):
        patch = kit.fading_pad(
            rx,
            ry,
            mat,
            fade=min(rx, ry) * 0.59,
            opacity=0.86,
            round_=True,
            z=z,
            name="wear",
        )
        patch.location.x, patch.location.y = x, y

    def clod(self, x, y, w, d, h, mat):
        # Broad faces survive the map camera. Sink the skirt into the ground
        # even where the underlying earth has already faded out.
        rim = []
        for j in range(7):
            a = (j + self.vary(-0.17, 0.17)) * tau / 7
            r = self.vary(0.74, 1)
            rim.append((w * r * cos(a), d * r * sin(a)))
        self.mesh.loft(
            [[(x + dx * s, y + dy * s, z) for dx, dy in rim] for s, z in ((1, 0.003), (0.84, h * 0.68), (0.53, h))],
            mat,
        )

    def scatter(self, x, y, w, d, mats, r=0.082):
        for i in range(12):
            a, t = i * 2.4, (i / 12) ** 0.6
            u, v = x + w * t * cos(a), y + d * t * sin(a)
            size = r * self.vary(0.71, 1) * (1 - 0.72 * t)
            self.clod(u, v, size, size * 0.84, 0.013 + size * 0.64, self.pick(mats))

    def bank(self, x, y, length, *, west=False, field=False):
        # Leave gaps between runs. Along the race the grass roots sit outside
        # the masonry, and at the field they rise up the exposed cut of soil.
        def at(u, v):
            return (x + v, y + u) if west else (x + u, y + v)

        count = max(3, round(length / 0.12))
        step = length / count
        for i in range(count):
            t = (i + 0.5) / count
            u, v = (t - 0.5) * length, self.vary(-0.013, 0.013)
            scale = 0.56 + 0.54 * sin(t * tau / 2)
            radius = 0.074 * scale
            w, d = (radius, step) if west else (step, radius)
            h = self.vary(0.038, 0.066) * scale + (0.049 if field else 0)
            self.clod(*at(u, v), w, d, h, self.leaf[0])
            if i % 3 == 0:
                self.clod(
                    *at(u - 0.03, v - 0.026),
                    0.056,
                    0.045,
                    h * 1.22,
                    self.pick(self.rock),
                )
            for j in range(9):
                a = j * 2.4
                reach = self.vary(0.028, 0.077) * scale
                cx, cy = at(u + self.vary(-0.043, 0.043), v)
                end = (
                    cx + reach * cos(a),
                    cy + reach * sin(a),
                    h + self.vary(0.035, 0.14) * scale,
                )
                self.mesh.tube(
                    [(cx, cy, h * 0.58), end],
                    0.018,
                    self.pick(self.leaf),
                    sides=4,
                    radius_end=0.002,
                )

    def chips(self, x, y, rx, ry, mats, z=0.018):
        for i in range(22):
            a = i * 2.4
            r = self.vary(0.1, 1)
            pos = (x + rx * r * cos(a), y + ry * r * sin(a), z + self.vary(0, 0.004))
            self.mesh.box(
                pos,
                (self.vary(0.037, 0.114), 0.021, 0.012),
                self.pick(mats),
                (0, 0, self.vary(-2, 2)),
            )


def farm(p, era, culture):
    g = _Ground("farm", era, culture)
    # A short threshold in the headland. The antique vineyard gate is
    # offset, and the medieval rice bund reaches the gate above water.
    gate = 0.53 if era == "ancient" and culture == "mediterranean" else 0
    paddy = era == "medieval" and culture == "asian"
    if paddy:
        for j in range(3):
            p.block(0, -1.456 + j * 0.094, 0.064, 0.304, 0.085, 0.046, "wood")
    else:
        soil = p.mat["cobble"] if era in ("industrial", "modern") else _paint("chaff", (0.568, 0.365, 0.152))
        g.wear(gate, -1.372, 0.226, 0.147, soil, 0.048)
        g.chips(gate, -1.408, 0.143, 0.064, (p.mat["canvas"], p.mat["straw"]), z=0.054)
    g.bank(0.991, -1.441, 0.436 if era == "modern" else 0.602, field=True)
    if era in ("industrial", "modern"):
        # The shed and flowers already occupy the entire west fence.
        g.bank(-0.688, -1.44, 0.517, field=True)
    else:
        g.bank(-1.438, -0.182, 0.733, west=True, field=True)
        g.bank(-1.436, 1.044, 0.456, west=True, field=True)
        if era != "ancient":
            g.bank(-0.718, -1.439, 0.627, field=True)
    g.mesh.finish()


def granary(p, era, culture):
    g = _Ground("granary", era, culture)
    grain = _paint("grain", (0.913, 0.562, 0.094))
    if era == "modern":
        # Apron from the weighbridge to the lane between the bollards.
        for i in range(2):
            p.block(0.395 + i * 0.361, -0.855, 0.003, 0.353, 0.257, 0.019, "concrete")
        for x in (0.356, 0.805):
            p.block(x, -0.841, 0.022, 0.033, 0.203, 0.005, "ochre")
        spill = (-0.84, -0.71)
    elif era == "industrial":
        for i in range(3):
            p.block(-0.146 + i * 0.233, -0.728, 0.003, 0.225, 0.503, 0.018, "paving")
        spill = (-0.454, -0.856)
    else:
        ancient = era == "ancient"
        x, y = (0.199, -0.489) if ancient else (0.378, -0.791)
        g.wear(
            x,
            y,
            0.414,
            0.506 if ancient else 0.223,
            _paint("dust", (0.552, 0.367, 0.189)),
        )
        for i in range(4):
            p.block(
                x,
                y + (i - 1.5) * 0.083,
                0.004,
                0.366 if ancient else 0.458,
                0.076,
                0.023,
                "stone" if culture == "mediterranean" else ("wood" if i % 2 else "pine"),
            )
        spill = (-0.151, -0.824)
        g.bank(-0.637, -0.925, 0.47)
    g.scatter(*spill, 0.135, 0.093, (grain, p.mat["straw"]), r=0.064)
    g.chips(*spill, 0.183, 0.092, (grain, p.mat["canvas"]), z=0.019)
    g.bank(-0.919, 0.234, 0.689, west=True)
    g.bank(0.91, 0.533, 0.466, west=True)
    g.mesh.finish()


def _skids(p, x, y, width, length, steel=False):
    # Cross pieces beneath the timber, with bright worn upper edges.
    for side in (-1, 1):
        u = x + side * width / 2
        p.block(u, y, 0.003, 0.084, length, 0.027, "ink" if steel else "beam")
        p.block(u, y, 0.03, 0.044, length - 0.014, 0.006, "zinc" if steel else "wood")


def lumber_camp(p, era, culture):
    g = _Ground("lumber_camp", era, culture)
    modern = era == "modern"
    # Chopping block left in early clearings, then right of the bound
    # trunks. The logging truck later takes the width of the south side.
    if modern:
        _skids(p, -0.591, 0.217, 0.529, 0.887, steel=True)
        x, y = -0.714, -0.849
    elif era == "ancient":
        _skids(p, -0.066, 0.406, 0.964, 1.015)
        x, y = -0.47, -0.696
    else:
        if era == "industrial":
            _skids(p, -0.6, -0.721, 0.387, 0.514)
        else:
            _skids(p, -0.477, -0.565, 0.576, 0.798)
        x, y = 0.459, -0.729
    g.wear(
        x,
        y,
        0.316 if modern else 0.429,
        0.159 if modern else 0.283,
        _paint("sawdust", (0.613, 0.365, 0.153)),
    )
    g.chips(
        x,
        y,
        0.208 if modern else 0.315,
        0.116 if modern else 0.176,
        (p.mat["pine"], p.mat["canvas"], p.mat["beam"]),
    )
    g.bank(-0.912, -0.24 if modern else 0.146, 0.562, west=True)
    g.bank(0.926, 0.429, 0.788, west=True)
    if not modern:
        g.bank(-0.689, -0.924, 0.423)
    g.mesh.finish()


def lumber_mill(p, era, culture):
    g = _Ground("lumber_mill", era, culture)
    if era == "modern":
        _skids(p, 0.565, -0.781, 0.34, 0.391, steel=True)
        p.block(-0.667, -0.941, 0.008, 0.531, 0.063, 0.046, "concrete")
        x = 0.516
    elif era == "industrial":
        # Inside the crane tracks, well away from the incoming log trolley.
        _skids(p, 0.529, -0.617, 0.383, 0.698, steel=True)
        x = 0.553
    else:
        # Leave the full width of the moving wheel and its outlet clear.
        g.bank(-0.933, -0.579, 0.609, west=True)
        g.bank(-0.931, 0.656, 0.387, west=True)
        g.bank(0.919, -0.416, 0.782, west=True)
        x = 0.568 if era == "ancient" else 0.407
        for i in range(2):
            p.block(x, -0.938 + i * 0.1, 0.003, 0.821, 0.091, 0.018, "wood" if i else "pine")
        g.wear(0.252, -0.563, 0.586, 0.438, _paint("sawdust", (0.613, 0.365, 0.153)))
    g.chips(x, -0.885, 0.299, 0.058, (p.mat["canvas"], p.mat["pine"]), z=0.019)
    if era == "modern":
        g.bank(-0.912, -0.601, 0.348, west=True)
    else:
        g.bank(-0.829 if era == "industrial" else -0.231, -0.919, 0.289)
    g.mesh.finish()


def mine(p, era, culture):
    g = _Ground("mine", era, culture)
    dust = _paint("tailings", (0.509, 0.462, 0.36))
    if era == "modern":
        # Truck wheels run east-west below the bin.
        g.wear(-0.154, -0.665, 0.863, 0.34, dust)
        g.scatter(-0.84, -0.315, 0.126, 0.187, g.rock, 0.111)
        g.scatter(0.695, -0.873, 0.214, 0.108, g.rock)
    else:
        x = -0.47 if era == "industrial" else 0
        g.wear(x, -0.582, 0.469, 0.442, dust)
        for side in (-1, 1):
            g.scatter(x + side * 0.306, -0.859, 0.089, 0.126, g.rock, 0.071)
        g.scatter(0.715, -0.845, 0.211, 0.119, g.rock, 0.105)
    g.scatter(-0.891, 0.067, 0.082, 0.328, g.rock, 0.123)
    g.bank(-0.905, 0.596, 0.53, west=True)
    g.mesh.finish()


def smelter(p, era, culture):
    g = _Ground("smelter", era, culture)
    clinker = _paint("clinker", (0.059, 0.049, 0.047))
    rust = _paint("oxide", (0.306, 0.098, 0.038))
    # Charred apron, under the casting bed and clear of the transfer rails.
    g.wear(
        -0.452 if era == "modern" else -0.071,
        -0.431,
        0.546 if era == "modern" else 0.936,
        0.591,
        clinker,
    )
    if era in ("industrial", "modern"):
        x = -0.401 if era == "modern" else -0.118
        for i in range(4):
            p.block(x + (i - 1.5) * 0.241, -0.969, 0.003, 0.232, 0.068, 0.042, "ink")
    else:
        for i in range(5):
            p.block(
                -0.626 + 0.298 * i,
                -0.902,
                0.005,
                0.286,
                0.128,
                0.034,
                g.pick((clinker, g.rock[0], rust)),
            )
    g.scatter(-0.819, -0.743, 0.113, 0.166, (clinker, rust, g.rock[0]), 0.114)
    g.scatter(0.872, -0.567, 0.073, 0.214, (clinker, g.rock[0]))
    g.bank(-0.917, 0.623, 0.439, west=True)
    g.mesh.finish()
