"""Shared steam and steel districts. Built in the lot's frame, before dock rotation.

The stage-aware farm builders, working machinery, vehicles and shop interiors
stay in their era modules. Both colleges need the full south-west corner for
the reading court, so they use their own massing and the shared seat layout.
"""

import random
from math import cos, pi, sin, tau

import fields
import industrial
import industrial_civic
import kit
import medieval_asian
import modern
import models
from kit import Wall

TOPS = {
    "library_industrial": 3.34,
    "market_industrial": 2.79,
    "barracks_industrial": 2.68,
    "siege_factory_industrial": 2.57,
    "castle_industrial": 2.92,
    "stable_industrial": 2.12,
    "mine_industrial": 1.92,
    "mine_modern": 1.87,
    "granary_industrial": 1.72,
    "lumber_mill_industrial": 1.51,
    "lumber_camp_modern": 1.34,
}


# Keep the corners of the near court and both reading benches inside
# the portrait. The map camera uses the separate world bounds above.
PORTRAIT_FRAMING = {
    "university_industrial": ((0, 0, 1.19), 4.82),
    "university_modern": ((0, 0, 1.09), 4.65),
    "library_industrial": ((0, 0.05, 1.32), 4.83),
    "library_modern": ((0, 0.05, 0.94), 4.49),
    "market_industrial": ((0, 0, 1.06), 4.53),
    "market_modern": ((0, 0, 0.71), 4.34),
    "market_mediterranean_industrial": ((0, 0, 0.86), 4.58),
    "market_mediterranean_modern": ((0, 0, 0.76), 4.58),
    "market_asian_industrial": ((0, 0, 0.81), 4.57),
    "market_asian_modern": ((0, 0, 1.04), 4.57),
    "barracks_modern": ((0, 0, 0.68), 4.44),
    "stable_industrial": ((0, 0.04, 0.72), 4.59),
    "stable_modern": ((0, 0.04, 0.51), 4.73),
    "siege_factory_modern": ((0, 0, 0.74), 4.48),
    "farm_industrial": ((0, 0, 0.2), 4.39),
    "farm_modern": ((0, 0, 0.2), 4.39),
    "lumber_camp_industrial": ((0, 0, 0.45), 2.93),
    "lumber_camp_modern": ((0, 0, 0.46), 2.89),
    "lumber_mill_industrial": ((0, 0, 0.48), 2.93),
    "lumber_mill_modern": ((0, 0, 0.43), 3.044),
    "smelter_modern": ((0, 0, 0.85), 3.127),
    "granary_industrial": ((0, 0.05, 0.64), 2.86),
    "mine_modern": ((0, 0, 0.69), 2.9),
    "dockyard_industrial": ((0.25, -0.25, 0.64), 5.25),
    "dockyard_modern": ((0.28, -0.28, 0.45), 5.36),
}


class Lot(medieval_asian.Lot):
    """Reuse the court's ground-based blocks, paths and garden trees.

    The renderer owns the pad on existing lots, lights and colour management.
    """

    def __init__(self, steel):
        self.steel = steel
        self.half = None  # The era models already supply the ground under each lot.
        self.rng = random.Random(420)
        self.mesh = kit.MeshBuilder("District")
        self.mat = m = modern.mats() if steel else industrial.mats()

        def paint(key, colour, rough=0.7, metal=0):
            m[key] = kit.paint("district_" + key, colour, roughness=rough, metallic=metal)

        paint("ink", (0.026, 0.048, 0.061), 0.4, 0.32)
        paint("zinc", (0.43, 0.54, 0.59), 0.31, 0.52)
        paint("chalk", (0.93, 0.87, 0.71) if not steel else (0.9, 0.92, 0.91))
        paint("copper", (0.64, 0.228, 0.077), 0.36, 0.52)
        paint("patina", (0.042, 0.297, 0.227), 0.4, 0.26)
        paint("brass", (0.94, 0.54, 0.103), 0.32, 0.55)
        paint("beam", (0.102, 0.045, 0.021))
        paint("pine", (0.39, 0.156, 0.044))
        paint("cobble", (0.416, 0.373, 0.309) if not steel else (0.49, 0.51, 0.5))
        paint("red", (0.71, 0.079, 0.026), 0.46)
        paint("ochre", (0.99, 0.458, 0.025), 0.49, 0.13)
        paint("sky", (0.098, 0.392, 0.484), 0.15, 0.33)
        paint("deep", (0.028, 0.127, 0.185), 0.18, 0.35)
        paint("leaf", (0.10, 0.231, 0.042))
        paint("lime", (0.241, 0.405, 0.062))
        m["ember"] = kit.solid_emission("district_amber", (2.8, 0.68, 0.076))

        # Set the stock colours before the era builders mix their tile and
        # brick variants. Kit caches materials by name for one scene.
        if steel:
            colours = {
                "curtain": (0.074, 0.258, 0.34),
                "modern_brick": (0.42, 0.16, 0.089),
                "gravel_roof": (0.244, 0.292, 0.314),
                "asphalt": (0.106, 0.12, 0.142),
            }
        else:
            colours = {
                "brick": (0.478, 0.114, 0.053),
                "slate": (0.095, 0.143, 0.19),
                "verdigris": (0.063, 0.353, 0.266),
                "cast_iron": (0.044, 0.061, 0.063),
                "glass": (0.056, 0.101, 0.133),
                "frame": (0.71, 0.57, 0.395),
            }
        for key, rgb in colours.items():
            ramp = m[key].node_tree.nodes["Color Ramp"].color_ramp
            for stop, k in zip(ramp.elements, (0.56, 1.0)):
                stop.color = (*[c * k for c in rgb], 1)

    def finish(self):
        kit.bevel_edges(self.mesh.finish(), 0.004)

    def drum(self, x, y, z, r, h, mat, tip=None, sides=24):
        self.mesh.tube([(x, y, z), (x, y, z + h)], r, self.mat[mat], sides=sides, radius_end=tip, smooth=False)

    def bed(self, x, y, z, w, d, h=0.105):
        """Raised border, loose sprays of leaves and a few flower heads."""
        self.block(x, y, z, w, d, h, "chalk" if self.steel else "stone")
        self.block(x, y, z + h, w - 0.026, d - 0.026, 0.014, "beam")
        rng = self.rng
        for i in range(round(380 * w * d)):
            a = x + (w - 0.073) * rng.uniform(-0.5, 0.5)
            b = y + (d - 0.073) * rng.uniform(-0.5, 0.5)
            top = z + h + rng.uniform(0.046, 0.125)
            self.rod((a, b, z + h), (a + rng.uniform(-0.04, 0.04), b, top), 0.047, "leaf" if i % 3 else "lime", 0.023)
            if i % 7 == 0:
                self.post(a, b, top, 0.023, 0.021, "ochre" if i % 2 else "red")

    def glass(self, x, y, z, w, d, h, cols, rows=1, edge="chalk"):
        """Continuous insulated glass, with alternating reflected sky and deep reveals."""
        self.block(x, y, z, w, d, h, "ink")
        for wall, a, span in (
            (Wall("-x", x - w / 2), y, d),
            (Wall("-y", y - d / 2), x, w),
            (Wall("+x", x + w / 2), y, d),
            (Wall("+y", y + d / 2), x, w),
        ):
            n = max(2, round(cols * span / max(w, d)))
            for i in range(n):
                u = a + span * ((i + 0.5) / n - 0.5)
                for j in range(rows):
                    pane = ("deep", "curtain", "sky", "curtain", "deep")[(i - j) % 5]
                    wall.mbox(
                        self.mesh,
                        u,
                        z + h * (j + 0.5) / rows,
                        span / n - 0.013,
                        h / rows - 0.024,
                        0.012,
                        self.mat[pane],
                    )
                wall.mbox(self.mesh, u - span / (2 * n), z + h / 2, 0.015, h, 0.03, self.mat["zinc"])
        for i in range(rows + 1):
            self.block(x, y, z + i * h / rows - 0.022, w + 0.095, d + 0.095, 0.044, edge)

    def shade(self, x, y, z, w, d, rise, mat, ribs=6, trim="team"):
        """Single pitch with projecting seams and a rolled front fascia."""
        for i in range(ribs):
            a = x + w * (i / ribs - 0.5)
            b = a + w / ribs
            self.mesh.hexa(
                [
                    (u, y + (v - 0.5) * d, z + rise * v + t)
                    for t in (0, 0.022)
                    for u, v in ((a, 0), (b, 0), (b, 1), (a, 1))
                ],
                self.mat[mat if isinstance(mat, str) else mat[i % len(mat)]],
            )
            self.rod((a, y - d / 2, z + 0.026), (a, y + d / 2, z + rise + 0.026), 0.009, "zinc")
        self.block(x, y - d / 2, z - 0.042, w + 0.024, 0.039, 0.068, trim)

    def ribs(self, x, y, z, w, d, n, mat):
        """A brise-soleil with open strips of light between the blades."""
        for s in (-1, 1):
            self.block(x + s * (w / 2 - 0.07), y, z, 0.046, d, 0.052, "ink")
        for k in range(n):
            self.mesh.box(
                (x, y + (k / (n - 1) - 0.5) * d, z + 0.06), (w, 0.62 * d / n, 0.052), self.mat[mat], rot=(0.35, 0, 0)
            )

    def lantern(self, x, y, z, radius):
        """Glazed octagonal lantern under a flared copper cap."""
        r = radius
        for f, size, h, colour, end in (
            (0, 0.96, 0.24, "ink", 0.96),
            (0.23, 1.1, 0.12, "brass", 1.1),
            (0.35, 0.88, 0.95, "lit", 0.88),
            (1.3, 1.1, 0.15, "ink", 1.1),
            (1.45, 1.31, 0.36, "patina", 0.66),
            (1.81, 0.66, 0.72, "patina", 0.1),
            (2.53, 0.14, 0.36, "brass", 0.01),
        ):
            self.drum(x, y, z + r * f, r * size, h * r, colour, end * r, 8)
        for i in range(8):
            a = i * pi / 4
            self.post(x + 0.89 * r * cos(a), y + 0.89 * r * sin(a), z + 0.3 * r, r, 0.084 * r, "ink")

    def book(self, x, y, z, width):
        """Open folio. The binding and the fanned leaves have separate edges."""
        for s in (-1, 1):
            for level, size, mat in ((0, 1, "team"), (0.042, 0.94, "chalk")):
                self.mesh.box(
                    (x + s * size * width * 0.24, y, z + (0.065 + level) * width),
                    (size * width / 2, size * width * 0.56, 0.052 * width),
                    self.mat[mat],
                    rot=(0, -s * 0.26, 0),
                )
            for i in range(4):
                self.mesh.box(
                    (x + s * 0.226 * width, y + (i - 1.5) * width * 0.083, z + width * 0.137),
                    (0.29 * width, 0.012 * width, 0.006 * width),
                    self.mat["beam"],
                    rot=(0, -s * 0.26, 0),
                )


def _court(p):
    p.path(-0.37, -0.53, 2.14, 1.85, 9, 8)
    for x, y in medieval_asian.BENCHES:
        for u in (-0.738, 0, 0.738):
            p.block(x + u, y, 0.024, 0.1, 0.205, 0.17, "chalk" if p.steel else "ink")
            p.block(x + u, y, 0.029, 0.14, 0.229, 0.04, "stone")
        p.block(x, y, 0.18, 1.78, 0.243, 0.062, "ink" if p.steel else "beam")
        for j in range(3):
            p.block(x, y + (j - 1) * 0.082, 0.24, 1.81, 0.077, 0.024, "pine")
        for u in (-0.598, 0, 0.598):
            p.block(x + u, y, 0.263, 0.41, 0.211, 0.026, "team")
            p.block(x + u, y - 0.103, 0.252, 0.393, 0.017, 0.02, "zinc" if p.steel else "brass")
    p.block(-0.47, 0.33, 0.028, 0.56, 0.28, 0.07, "stone")
    p.block(-0.47, 0.33, 0.091, 0.32, 0.18, 0.38, "deep" if p.steel else "beam")
    p.block(-0.47, 0.33, 0.46, 0.58, 0.27, 0.046, "pine")
    p.book(-0.47, 0.33, 0.505, 0.42)
    p.bed(1.07, -1.22, 0.01, 0.71, 0.32)
    p.tree(1.09, -1.22, 0.79, not p.steel, base=0.13)


def _college(p):
    """Brick science college, glazed astronomical lantern above the cloister."""
    m = p.mat
    for turn in (False, True):
        x, y = (1.035, -0.193) if turn else (-0.423, 0.96)
        length, depth = (1.565, 0.684) if turn else (1.85, 0.776)
        w, d = (depth, length) if turn else (length, depth)
        p.block(x, y, 0, w, d, 0.116, "stone")
        p.block(x, y, 0.112, w, d, 1.024, "brick")
        wall = Wall("-x" if turn else "-y", (x if turn else y) - depth / 2 - 0.012)
        end = Wall("-y" if turn else "-x", (y if turn else x) - length / 2 - 0.014)
        mid, face = (y, x) if turn else (x, y)
        a, b = mid - length / 2, mid + length / 2
        holes = []
        for i in range(4):
            u = a + length * (i + 0.5) / 4
            holes.extend(industrial_civic._lancet_holes(u, 0.23, 0.224, 0.52))
            industrial_civic.lancet(m, wall, u, 0.23, 0.224, 0.52, lit=i % 3 != 0, lights=2)
        industrial.brickwork(m, wall, a, b, 0.118, 1.13, holes=holes)
        industrial_civic.lancet(m, end, face, 0.222, 0.354, 0.505, lit=True, lights=2)
        industrial.brickwork(
            m,
            end,
            face - depth / 2,
            face + depth / 2,
            0.118,
            1.13,
            holes=industrial_civic._lancet_holes(face, 0.222, 0.354, 0.505),
        )
        p.block(x, y, 1.066, w + 0.065, d + 0.065, 0.082, "chalk")
        root = models._root(x, y, 1.14, pi / 2 if turn else 0)
        kit.tiled_gable(
            length,
            depth,
            0.53,
            (0, 0, 0),
            m["slate"],
            style="slate",
            overhang=0.074,
            trim=m["patina"],
            end_mat=m["brick"],
            ridge_mat=m["copper"],
            parent=root,
        )
        industrial_civic._arcade(
            m, Wall("-x" if turn else "-y", wall.plane - 0.164), a, b, 4, 0.437, 0.785, 0.068, pier=0.082
        )
        wall.mbox(p.mesh, mid, 0.786, length + 0.04, 0.058, 0.25, m["team"])
        wall.mbox(p.mesh, mid, 0.836, length + 0.09, 0.044, 0.274, m["patina"])
        industrial.clock_face(m, end, face, 1.297, 0.097)
    x, y = 0.877, 0.914
    p.block(x, y, 0, 0.94, 0.93, 1.8, "brick")
    for z, w, h, mat in ((1.62, 1, 0.075, "chalk"), (1.7, 0.98, 0.136, "team"), (1.84, 1.09, 0.08, "stone")):
        p.block(x, y, z, w, w, h, mat)
    for wall in (Wall("-x", x - 0.472), Wall("-y", y - 0.467)):
        industrial.brickwork(m, wall, 0.43, 1.32, 0.02, 1.62)
        industrial_civic.gothic_door(m, Wall("-" + wall.axis, wall.plane - 0.03), 0.76, 0.04, w=0.30, h=0.54)
    for dx in (-0.436, 0.436):
        for dy in (-0.436, 0.436):
            p.block(x + dx, y + dy, 0.078, 0.121, 0.121, 1.78, "stone")
            industrial_civic._pinnacle(m, x + dx, y + dy, 1.92, h=0.494, r=0.061)
    p.drum(x, y, 1.912, 0.467, 0.293, "glass")
    for i in range(16):
        a = i * pi / 8
        p.post(x + 0.47 * cos(a), y + 0.47 * sin(a), 1.91, 0.31, 0.024, "copper")
    p.drum(x, y, 2.192, 0.505, 0.059, "brass")
    kit.sphere(0.484, (x, y, 2.24), m["patina"], subdiv=3)
    for i in range(12):
        a = tau * i / 12
        p.mesh.tube(
            [
                (x + 0.487 * cos(a) * cos(t), y + 0.487 * sin(a) * cos(t), 2.24 + 0.487 * sin(t))
                for t in (j * pi / 16 for j in range(9))
            ],
            0.013,
            m["copper"],
        )
    # Brass refractor aimed out over the reading court.
    for a, b, r, mat in (
        (0.30, 0.87, 0.09, "brass"),
        (0.47, 0.57, 0.125, "ink"),
        (0.82, 0.935, 0.134, "copper"),
        (0.93, 0.945, 0.108, "sky"),
    ):
        p.rod((x - a * 0.75, y - a * 0.23, 2.24 + a * 0.62), (x - b * 0.75, y - b * 0.23, 2.24 + b * 0.62), r, mat)


def _institute(p):
    """Stepped teaching wings, a planted roof and a kinetic orbital sculpture."""
    p.glass(-0.454, 0.97, 0.129, 1.8, 0.751, 1.117, 7, 2)
    p.glass(1.034, -0.2, 0.129, 0.638, 1.51, 0.752, 6)
    p.block(-0.448, 0.916, 0, 1.91, 0.979, 0.135, "stone")
    p.block(1.033, -0.2, 0, 0.82, 1.62, 0.135, "stone")
    p.steps(-1.02, 0.43, 0.134, 0.544, 2, 0.074)
    for i in range(8):
        p.block(-1.343 + i * 0.254, 0.505, 0.145, 0.039, 0.184, 1.095, "pine", 0.33)
    for z in (0.674, 1.216):
        p.block(-0.478, 0.845, z, 1.895, 1.115, 0.055, "chalk")
        p.block(-0.478, 0.286, z, 1.89, 0.019, 0.046, "team")
    p.bed(-0.542, 0.499, 1.27, 1.614, 0.247)
    p.bed(1.06, -0.23, 0.91, 0.49, 1.36)
    p.glass(0.878, 0.87, 0.024, 0.941, 0.975, 1.711, 4, 3, "zinc")
    for z, r, h, mat in (
        (1.724, 0.57, 0.106, "chalk"),
        (1.83, 0.532, 0.086, "team"),
        (1.916, 0.494, 0.034, "ink"),
        (1.946, 0.123, 0.149, "zinc"),
    ):
        p.drum(0.878, 0.87, z, r, h, mat, sides=36)
    centre = (0.878, 0.87, 2.363)
    for i in range(3):
        a = i * pi / 3 - 0.78
        ring = kit.ring(0.518, 0.031, centre, p.mat[("zinc", "sky", "brass")[i]], rot=(pi / 2, 0, a), segments=48)
        ring.scale.y = 0.624
        kit.sphere(
            0.065, (centre[0] + 0.518 * cos(a), centre[1] + 0.518 * sin(a), centre[2]), p.mat["brass"], subdiv=2
        )
    kit.sphere(0.135, centre, p.mat["red"], subdiv=3)
    p.post(centre[0], centre[1], 2.07, 0.254, 0.022, "zinc")


def _university(p):
    models.dirt_patch(1.5, 1.5, mat=p.mat["cobble"])
    _court(p)
    if p.steel:
        _institute(p)
    else:
        _college(p)


def _town_center(p):
    if p.steel:
        # The council chamber steps back above a roof garden. The old mast
        # rises through its service core, which also shades the east glass.
        p.glass(0.065, 0.747, 2.697, 1.714, 0.922, 0.725, 7)
        p.block(0.858, 0.978, 2.673, 0.312, 0.566, 1.026, "chalk")
        p.block(0.765, 0.679, 2.722, 0.122, 0.061, 0.921, "team")
        p.block(0.086, 0.685, 3.433, 1.992, 1.191, 0.068, "zinc")
        p.ribs(-0.085, 0.062, 3.434, 1.71, 0.384, 5, "chalk")
        p.bed(-0.12, -0.018, 2.71, 1.819, 0.242)
        p.bed(-1.582, 0.545, 1.088, 0.178, 1.129)
        # Break up the four-storey west face with deep vertical sun fins.
        for i in range(6):
            p.block(-1.176, -0.19 + 0.298 * i, 1.181, 0.175, 0.041, 1.48, "chalk", -0.22)
        for z in (1.35, 1.956, 2.56):
            p.block(0.095, -0.297, z, 2.514, 0.178, 0.052, "chalk")
            p.block(0.095, -0.39, z, 2.514, 0.021, 0.025, "ink")
        p.ribs(0.104, -0.51, 0.882, 1.32, 0.62, 8, "pine")
        p.path(0.068, -1.49, 0.588, 0.849, 3, 4)
        p.bed(-1.447, -0.468, 0.012, 0.463, 0.425)
        p.tree(-1.434, -0.449, 1.066, base=0.136)
        p.tree(1.285, -0.924, 0.795, True)
        return

    # Flared clock spire with rolled copper arrises over the slate core.
    profile = (
        (3.092, 0.535),
        (3.209, 0.459),
        (3.582, 0.343),
        (3.801, 0.297),
        (3.906, 0.298),
        (4.04, 0.18),
        (4.176, 0.038),
    )
    p.mesh.loft(
        [[(s * r, -0.72 + t * r, z) for s, t in ((-1, -1), (1, -1), (1, 1), (-1, 1))] for z, r in profile],
        p.mat["patina"],
    )
    for s in (-1, 1):
        for t in (-1, 1):
            p.mesh.tube([(s * r, -0.72 + t * r, z) for z, r in profile], 0.019, p.mat["brass"])
            p.block(s * 0.333, -0.72 + t * 0.333, 2.53, 0.073, 0.073, 0.553, "copper")
            p.lantern(0.437 * s, -0.72 + 0.437 * t, 3.077, 0.093)
    for z, w, h, mat in (
        (2.455, 0.843, 0.069, "patina"),
        (2.519, 0.827, 0.042, "brass"),
        (3.027, 0.901, 0.078, "team"),
        (3.887, 0.625, 0.043, "brass"),
    ):
        p.block(0, -0.72, z, w, w, h, mat)
    for side, plane, u in (("-y", -1.06, 0), ("-x", -0.34, -0.72)):
        wall = Wall(side, plane)
        kit.ring(0.203, 0.019, wall.pt(u, 2.8, 0.044), p.mat["brass"], rot=models._disc_rot(wall))
    for s in (-1, 1):
        x = 0.824 * s
        # Small projecting gables and paired pennants above the square.
        p.block(x, -0.403, 1.84, 0.36, 0.443, 0.335, "brick")
        root = models._root(x, -0.402, 2.168, pi / 2)
        kit.tiled_gable(
            0.437,
            0.372,
            0.208,
            (0, 0, 0),
            p.mat["patina"],
            style="slate",
            trim=p.mat["chalk"],
            end_mat=p.mat["brick"],
            overhang=0.041,
            parent=root,
        )
        industrial.sash(p.mat, Wall("-y", -0.629), x, 2.029, w=0.134, h=0.174, arch=True, lit=True)
        p.block(s * 0.42, -1.114, 1.288, 0.19, 0.03, 0.791, "team")
        p.block(s * 0.42, -1.114, 1.334, 0.2, 0.043, 0.034, "brass")
        p.block(s * 0.42, -1.114, 2.068, 0.255, 0.048, 0.037, "copper")
        p.rod((s * 0.334, -0.985, 2.065), (s * 0.446, -1.115, 2.065), 0.024, "ink")
        p.bed(1.34 * s, -0.922, 0.014, 0.78, 0.274)
        p.tree(1.528 * s, -0.935, 1.035 if s < 0 else 1.26, s > 0, base=0.13)
    p.shade(0, -1.297, 1.008, 0.791, 0.485, 0.139, "patina", trim="brass")
    for x in (-0.355, 0.355):
        p.post(x, -1.482, 0.023, 0.968, 0.032, "ink")
        p.post(x, -1.482, 0.891, 0.106, 0.05, "brass")
    p.path(0, -1.658, 1.331, 0.564, 6, 3)
    p.path(-1.589, -0.085, 0.405, 1.218, 2, 6)


def _library(p):
    if p.steel:
        # Garden reading room. The high book stack takes a row of irregular
        # ceramic fins, like the spines on the open shelves below.
        for i, mat in enumerate(("patina", "red", "ochre", "deep", "team", "pine", "patina")):
            y = -0.119 + i * 0.232
            p.block(0.396, y, 1.391, 0.135, 0.079, 0.713 + 0.047 * (i % 3), mat)
            p.block(0.394, y, 1.567, 0.138, 0.083, 0.026, "chalk")
        p.block(0.929, 0.61, 2.112, 1.046, 1.704, 0.044, "ink")
        p.bed(-1.165, 0.09, 1.399, 0.182, 2.079)
        p.bed(-0.333, -0.914, 1.39, 1.316, 0.188)
        p.block(-0.344, 0.924, 1.406, 1.38, 0.598, 0.044, "pine")
        for x in (-0.917, 0.285):
            for y in (0.682, 1.146):
                p.post(x, y, 1.43, 0.492, 0.019, "ink")
        p.ribs(-0.305, 0.918, 1.909, 1.445, 0.676, 8, "chalk")
        for x in (-0.678, -0.175):
            p.block(x, 0.983, 1.447, 0.324, 0.102, 0.126, "zinc")
            p.block(x, 0.983, 1.568, 0.364, 0.13, 0.04, "team")
        # Sculpted leaves of a giant open book above the entrance.
        p.block(-0.28, -0.522, 1.409, 0.694, 0.376, 0.073, "zinc")
        p.book(-0.28, -0.522, 1.487, 0.963)
        p.block(0.951, -0.696, 0.102, 0.09, 0.118, 0.197, "ink")
        p.block(0.951, -0.696, 0.292, 0.588, 0.154, 0.038, "pine")
        p.book(0.912, -0.696, 0.329, 0.222)
        return

    # A bigger, ribbed reading-room dome. Leave the original lantern,
    # drum windows and flag intact.
    z = 2.27
    profile = ((0, 0.451), (0.055, 0.439), (0.145, 0.382), (0.247, 0.255), (0.3, 0.108))

    def rib(a):
        return [(r * cos(a), 0.45 + r * sin(a), z + h) for h, r in profile]

    p.mesh.loft(list(zip(*(rib(tau * i / 32) for i in range(32)))), p.mat["patina"], smooth=True)
    for j in range(16):
        p.mesh.tube(rib(tau * j / 16), 0.014, p.mat["brass" if j % 4 == 0 else "copper"])
    p.drum(0, 0.45, z - 0.081, 0.382, 0.078, "team", 0.449)
    p.drum(0, 0.45, z - 0.022, 0.468, 0.034, "brass")
    for x in (-0.95, 0.95):
        p.block(x, -0.623, 0.016, 0.466, 0.132, 0.178, "beam")
        p.block(x, -0.623, 0.191, 0.501, 0.149, 0.031, "pine")
        p.block(x, -0.564, 0.211, 0.48, 0.034, 0.162, "beam")
        p.block(x, -0.872, 0.011, 0.19, 0.14, 0.272, "ink")
        p.block(x, -0.872, 0.28, 0.53, 0.231, 0.036, "pine")
        p.book(x, -0.88, 0.319, 0.372)
        p.shade(x, -0.679, 0.947, 0.612, 0.528, 0.196, ("patina", "chalk"), trim="patina")
        for dx in (-0.279, 0.279):
            p.rod((x + dx, -0.439, 0.668), (x + dx, -0.922, 0.961), 0.016, "ink")
    p.tree(-1.306, -0.117, 0.759, True)
    p.bed(1.302, 0.335, 0.008, 0.243, 1.408)
    p.path(0, -1.349, 1.292, 0.232, 6, 1)


def _produce(p, x, y, z, w, mat):
    """Slatted shop trays, piled higher in the middle."""
    p.block(x, y, z, w, 0.139, 0.076, "beam")
    for f in (-1, 1):
        for dz in (0.011, 0.055):
            p.block(x, y + 0.067 * f, z + dz, w + 0.014, 0.015, 0.034, "pine")
    for i in range(3):
        for j in range(4 - i):
            for k in range(3 - i):
                p.drum(
                    x + (j - (3 - i) / 2) * w / 4,
                    y + (k - (2 - i) / 2) * 0.049,
                    z + 0.062 + 0.034 * i,
                    0.029,
                    0.048,
                    mat,
                    0.019,
                    7,
                )


def _market(p):
    if p.steel:
        # A tall market sign directly above the corner café. The handle
        # and three cut-outs form a basket, legible even from the street.
        x, y = -0.515, -0.344
        p.block(x, y, 0.651, 0.305, 0.287, 1.018, "red")
        p.block(x, y, 1.652, 0.397, 0.353, 0.071, "chalk")
        p.block(x, y, 1.723, 0.319, 0.294, 0.158, "team")
        for face, u in ((Wall("-x", x - 0.154), y), (Wall("-y", y - 0.144), x)):
            models._arch(face, u, 1.478, 0.069, 0.089, 0.027, p.mat["chalk"])
            face.mbox(p.mesh, u, 1.406, 0.241, 0.144, 0.025, p.mat["chalk"])
            for k in (-1, 0, 1):
                face.mbox(p.mesh, u + k * 0.054, 1.407, 0.022, 0.088, 0.017, p.mat["red"], out=0.023)
        p.bed(-0.094, 1.192, 1.164, 0.712, 0.235)
        for i, x in enumerate((-0.365, 0.145, 0.655, 1.165)):
            colour = ("ochre", "team", "red", "patina")[i]
            p.shade(x, -0.558, 0.52, 0.483, 0.315, 0.096, (colour, "chalk"), trim=colour)
            if i in (0, 2):
                for dx, mat in ((-0.107, "lime"), (0.107, "ochre" if i == 0 else "red")):
                    _produce(p, x + dx, -0.514, 0.054, 0.179, mat)
        return

    # Strong copper roof hoops break the glass into bays. A suspended
    # festival garland crosses the open arcade, clear of the shop awnings.
    for y in (-0.957, -0.518, -0.078, 0.364, 0.806, 1.259):
        for s in (-1, 1):
            p.rod((0.25 + s * 0.957, y, 1.022), (0.25 + s * 0.112, y, 1.55), 0.023, "patina")
    for s in (-1, 1):
        x = 0.25 + s * 0.884
        p.block(x, 0.19, 1.006, 0.104, 2.431, 0.083, "patina")
        p.lantern(x, -0.92, 1.127, 0.101)
        p.lantern(x, 1.3, 1.127, 0.101)
    p.shade(0.253, -1.125, 0.789, 1.327, 0.398, 0.156, ("red", "chalk"), ribs=10, trim="team")
    for x in (-0.345, 0.839):
        p.rod((x, -0.958, 0.55), (x, -1.302, 0.789), 0.019, "ink")
    for x, mat in ((-1.358, "red"), (-1.146, "lime"), (-0.925, "ochre")):
        _produce(p, x, -0.516, 0.014, 0.185, mat)
    for i in range(13):
        a = i / 13
        b = (i + 1) / 13

        def point(t, z=0):
            return (-1.379, -1.258 + 2.597 * t, 1.171 - 0.283 * sin(pi * t) + z)

        p.rod(point(a), point(b), 0.009, "ink")
        p.mesh.loft(
            [
                [(x + dx, y, z) for x, y, z in (point(a + 0.009), point(b - 0.009), point((a + b) / 2, -0.155))]
                for dx in (-0.004, 0.004)
            ],
            p.mat[("red", "team", "ochre")[i % 3]],
        )
    for y in (-1.258, 1.339):
        p.post(-1.379, y, 0.01, 1.18, 0.016, "ink")
        p.post(-1.379, y, 1.173, 0.053, 0.029, "brass")


def _barracks(p):
    if p.steel:
        # Stair core extended into an observation gallery facing the
        # marked drill square. Keep the drive and parade ground open.
        p.glass(-0.451, 0.324, 1.111, 0.58, 0.48, 0.62, 3, edge="ink")
        p.block(-0.448, 0.315, 1.729, 0.817, 0.714, 0.056, "chalk")
        p.block(-0.45, 0.129, 1.222, 0.763, 0.318, 0.095, "team")
        for x in (-0.693, -0.223):
            p.block(x, 0.036, 1.295, 0.047, 0.184, 0.444, "zinc")
        for x in (-0.915, 0.39):
            w = 0.505 if x < 0 else 1.147
            p.shade(x, 0.021, 0.948, w, 0.228, 0.064, "deep", trim="zinc")
        p.shade(-0.959, -1.067, 0.561, 0.763, 0.41, 0.062, "ink", trim="team")
        for x in (-1.301, -0.627):
            p.post(x, -1.18, 0.011, 0.562, 0.025, "zinc")
            p.post(x, -1.18, 0.021, 0.185, 0.042, "ochre")
        return

    # Bell house on the parade axis, a pair of marching drums and
    # regimental colours on either side of the front pediment.
    p.block(0, 0.685, 1.681, 0.473, 0.462, 0.255, "brick")
    p.block(0, 0.685, 1.916, 0.563, 0.55, 0.068, "stone")
    p.lantern(0, 0.685, 1.959, 0.238)
    p.path(0, -0.948, 0.43, 1.023, 2, 6)
    for x in (-0.381, 0.381):
        p.block(x, -0.241, 0.444, 0.167, 0.048, 0.817, "team")
        p.block(x, -0.246, 0.492, 0.174, 0.052, 0.039, "brass")
        p.block(x, -0.247, 1.243, 0.229, 0.068, 0.046, "brass")
    for x in (-1.172, -0.899):
        y = -1.123
        p.drum(x, y, 0.024, 0.129, 0.227, "red")
        for z in (0.021, 0.222):
            p.drum(x, y, z, 0.144, 0.042, "brass")
        p.drum(x, y, 0.263, 0.127, 0.012, "canvas")
        for i in range(12):
            a, b = i * pi / 6, (i + 1) * pi / 6
            p.rod(
                (x + 0.138 * cos(a), y + 0.138 * sin(a), 0.042 if i % 2 else 0.249),
                (x + 0.138 * cos(b), y + 0.138 * sin(b), 0.249 if i % 2 else 0.042),
                0.009,
                "chalk",
            )
    for x in (-0.25, 0.25):
        p.lantern(x, -1.42, 0.48, 0.074)


def _stable(p):
    if p.steel:
        # Motor pool. A long clerestory lights all three service bays,
        # each with a cantilevered visor and its own bay number in bars.
        p.glass(-0.049, 0.83, 0.876, 2.18, 0.35, 0.33, 11, edge="ink")
        p.shade(-0.049, 0.83, 1.212, 2.376, 0.563, 0.097, "zinc", ribs=13)
        for i, x in enumerate((-0.86, -0.04, 0.78)):
            p.shade(x, 0.053, 0.627, 0.756, 0.433, 0.117, "deep", ribs=5, trim="ochre")
            p.block(x, -0.171, 0.567, 0.266, 0.027, 0.091, "ink")
            for k in range(i + 1):
                p.block(x + (k - i / 2) * 0.049, -0.187, 0.577, 0.024, 0.015, 0.069, "chalk")
            for s in (-1, 1):
                p.rod((x + s * 0.33, 0.259, 0.384), (x + s * 0.33, -0.148, 0.61), 0.019, "zinc")
        # Jack stands either side of the inspection ramp.
        for y in (-0.721, -0.225):
            for x in (-1.113, -0.784):
                p.block(x, y, 0.012, 0.124, 0.114, 0.024, "ink")
                p.drum(x, y, 0.036, 0.061, 0.135, "red", 0.021, 4)
                p.block(x, y, 0.17, 0.084, 0.034, 0.027, "zinc")
        return

    # Hayloft over the loose boxes. A bale hangs just inside the double
    # doors, leaving the horses and the hitching rail visible.
    x = -0.697
    p.block(x, 0.349, 0.887, 0.595, 0.583, 0.51, "beam")
    p.block(x, 0.029, 0.899, 0.653, 0.129, 0.065, "pine")
    for u in (-0.225, 0.225):
        p.block(x + u, 0.042, 0.95, 0.143, 0.057, 0.438, "team")
        for z in (1.005, 1.311):
            p.block(x + u, 0.009, z, 0.165, 0.028, 0.032, "ink")
    root = models._root(x, 0.331, 1.389, pi / 2)
    kit.tiled_gable(
        0.635,
        0.632,
        0.296,
        (0, 0, 0),
        p.mat["patina"],
        style="slate",
        trim=p.mat["beam"],
        end_mat=p.mat["pine"],
        overhang=0.054,
        parent=root,
    )
    p.block(x, -0.049, 1.453, 0.053, 0.388, 0.058, "beam")
    p.post(x, -0.213, 1.134, 0.314, 0.013, "rope")
    p.block(x, -0.213, 1.053, 0.253, 0.157, 0.148, "straw")
    for dx in (-0.071, 0.071):
        p.block(x + dx, -0.213, 1.048, 0.019, 0.167, 0.164, "beam")
        p.rod((x + dx, -0.213, 1.208), (x, -0.213, 1.284), 0.011, "rope")
    p.shade(1.049, -0.211, 0.775, 0.73, 0.752, 0.151, ("patina", "canvas"), trim="pine")
    for a in (0.724, 1.375):
        p.post(a, -0.548, 0.018, 0.771, 0.029, "beam")
    for y in (-1.38, -0.313):
        p.block(-1.286, y, 0.02, 0.08, 0.079, 0.398, "beam")
        p.block(-1.286, y, 0.356, 0.094, 0.089, 0.047, "brass")


def _truss(p, a, b, z, h, count, colour):
    x, y = a
    w, d = b[0] - x, b[1] - y
    for zz in (z, z + h):
        p.rod((x, y, zz), (*b, zz), 0.026, colour)
    for i in range(count):
        p.rod(
            (x + w * i / count, y + d * i / count, z + h * (i % 2)),
            (x + w * (i + 1) / count, y + d * (i + 1) / count, z + h * ((i + 1) % 2)),
            0.016,
            colour,
        )


def _siege_factory(p):
    if p.steel:
        # Twin rotary roof extractors over the north-light factory.
        for x in (-0.837, -0.097):
            y = 0.997
            p.drum(x, y, 0.805, 0.231, 0.492, "red")
            for z in (1.01, 1.084, 1.155, 1.244):
                p.drum(x, y, z, 0.252, 0.031, "ink")
            p.drum(x, y, 1.279, 0.251, 0.052, "zinc", 0.217)
            p.drum(x, y, 1.331, 0.185, 0.014, "ink")
            for i in range(5):
                a = i * tau / 5
                p.block(x + 0.083 * cos(a), y + 0.083 * sin(a), 1.344, 0.164, 0.049, 0.017, "zinc", a + 0.31)
            p.drum(x, y, 1.35, 0.046, 0.033, "ochre")
        p.shade(0.375, -0.121, 0.633, 0.827, 0.278, 0.075, "ink", trim="red")
        _truss(p, (0.617, -0.624), (1.521, -0.624), 1.086, 0.168, 8, "ochre")
        for x in (-1.27, -0.943, -0.616, -0.289):
            p.block(x, -0.021, 0.054, 0.094, 0.079, 0.668, "ink")
        return

    # Stepped skyline of a Victorian casting shop. The second boiler
    # flue is round and banded, contrasting the main square chimney.
    x, y = 1.239, 1.069
    p.drum(x, y, 0, 0.18, 1.914, "brick", 0.116)
    for i in range(20):
        p.drum(x, y, 0.19 + i * 0.086, 0.18 - i * 0.0029, 0.009, "copper")
    for z, r in ((0.429, 0.18), (1.02, 0.155), (1.63, 0.141), (1.879, 0.15)):
        p.drum(x, y, z, r, 0.064, "ink")
    p.drum(x, y, 1.94, 0.142, 0.036, "soot")
    p.drum(x, y, 1.975, 0.107, 0.009, "ink")
    p.rod((0.897, y, 0.745), (1.223, y, 0.745), 0.097, "copper")
    p.shade(-0.49, 0.124, 0.819, 0.71, 0.352, 0.112, "patina", trim="copper")
    for x in (-0.787, -0.189):
        p.rod((x, 0.293, 0.621), (x, -0.03, 0.821), 0.017, "ink")
    for y in (0.551, 1.104):
        p.block(-1.458, y, 0.76, 0.12, 0.09, 0.045, "ink")
        p.lantern(-1.461, y, 0.805, 0.076)
    _truss(p, (0.57, -0.13), (1.458, -0.13), 0.697, 0.162, 8, "copper")
    p.path(-0.485, -0.112, 0.733, 0.811, 4, 5)


def _castle(p):
    if p.steel:
        # Faceted upper storey under the white dome, with a deeply
        # cantilevered brow. Leave the yard and landing pad clear.
        p.glass(0.43, 0.365, 1.162, 1.176, 0.482, 0.457, 6, edge="ink")
        p.block(0.433, 0.356, 1.614, 1.42, 0.76, 0.103, "zinc")
        p.block(0.431, -0.024, 1.552, 1.382, 0.047, 0.076, "team")
        for x in (-0.138, 0.131, 0.4, 0.669, 0.938):
            p.rod((x, 0.119, 1.163), (x, -0.031, 1.618), 0.026, "chalk")
        for z in (1.713, 1.845, 2.19):
            p.drum(0.86, 0.98, z, 0.17, 0.063, "red" if z == 1.845 else "ink")
        for x in (-0.493, 0.296):
            p.block(x, -1.735, 0.206, 0.065, 0.062, 0.593, "ochre")
        return

    # Octagonal guard turrets bracket the old keep. Keep the outline
    # of the low turf ramparts clear in front.
    for x, y, h in ((-0.472, 0.737, 2.173), (0.754, 0.02, 1.89)):
        p.drum(x, y, 0.481, 0.217, h - 0.48, "brick", sides=8)
        for i in range(9):
            p.drum(x, y, 0.581 + i * 0.125, 0.221, 0.012, "copper", sides=8)
        for z in (0.612, 1.37, h - 0.062):
            p.drum(x, y, z, 0.237, 0.061, "stone", sides=8)
        p.lantern(x, y, h, 0.228)
    for x in (-0.272, 0.272):
        p.block(x, -1.276, 0.409, 0.135, 0.072, 0.484, "team")
        p.lantern(x, -1.215, 0.888, 0.084)
    p.path(0, -1.664, 0.534, 0.606, 3, 3)


def _dockyard(p):
    if p.steel:
        p.glass(-1.069, 0.207, 0.781, 0.596, 0.563, 0.431, 4, edge="ink")
        p.block(-1.068, 0.206, 1.209, 0.825, 0.784, 0.076, "chalk")
        p.block(-1.069, 0.204, 1.257, 0.832, 0.789, 0.043, "team")
        p.post(-1.118, 0.379, 1.278, 0.478, 0.019, "ink")
        p.post(-1.118, 0.379, 1.744, 0.056, 0.034, "ember")
        _truss(p, (0.504, -0.337), (0.504, 1.036), 1.664, 0.181, 12, "ochre")
        for x in (-1.116, -0.422):
            p.block(x, -1.281, 0.527 if x < -1 else 0.271, 0.565, 0.212, 0.012, "deep")
        for y in (-0.257, 0.964):
            p.block(0.554, y, 1.86, 0.107, 0.104, 0.055, "red")
        return

    # Small harbour light inland of the slipway. Stripes and lantern
    # are radial so the turn with the office at the back still reads.
    x, y = -1.235, -0.104
    p.drum(x, y, 0.01, 0.237, 0.14, "stone")
    for i in range(5):
        p.drum(x, y, 0.142 + i * 0.224, 0.217 - 0.015 * i, 0.225, "chalk" if i % 2 == 0 else "red", 0.202 - 0.015 * i)
    p.drum(x, y, 1.249, 0.169, 0.091, "ink", 0.259)
    p.lantern(x, y, 1.332, 0.178)
    for i in range(12):
        a, b = i * pi / 6, (i + 1) * pi / 6
        start = (x + 0.244 * cos(a), y + 0.244 * sin(a), 1.462)
        p.rod(start, (x + 0.244 * cos(b), y + 0.244 * sin(b), 1.462), 0.012, "brass")
        p.post(*start[:2], 1.323, 0.139, 0.009, "ink")
    # Shipwright's shelter above the stored plates, alongside the keel.
    p.shade(0.038, 1.233, 0.756, 1.601, 0.461, 0.174, "patina", ribs=11, trim="copper")
    for x in (-0.71, 0.78):
        for y in (1.05, 1.412):
            p.post(x, y, 0.011, 0.739 if y < 1.1 else 0.901, 0.029, "beam")
    _truss(p, (-0.729, 1.014), (0.793, 1.014), 0.568, 0.163, 12, "beam")


def _farm(p, pigs=False):
    # Keep the seasonal swap pixel-stable. Only the two bare corners
    # carry equipment. All other new shapes follow the low fence line.
    if p.steel:
        # A solar pump shades the existing cylindrical water tank.
        for x in (0.927, 1.353):
            for y in (0.915, 1.343):
                p.post(x, y, 0.034, 0.406 if y < 1 else 0.54, 0.017, "zinc")
        p.shade(1.138, 1.117, 0.431, 0.561, 0.542, 0.151, "deep", ribs=5, trim="zinc")
        for j in range(1, 4):
            p.block(1.138, 0.846 + j * 0.1355, 0.453 + j * 0.03775, 0.561, 0.011, 0.009, "sky")
        for x in (-0.212, 0.212):
            p.drum(x, -1.45, 0.011, 0.041, 0.373, "ink")
            p.drum(x, -1.45, 0.342, 0.048, 0.06, "ochre")
    else:
        # Wind pump above the existing drinking trough.
        for s in (-1, 1):
            for t in (-1, 1):
                p.rod(
                    (1.216 + s * 0.168, 1.202 + t * 0.161, 0.051),
                    (1.216 + s * 0.031, 1.202 + t * 0.031, 0.657),
                    0.018,
                    "beam",
                )
        p.rod((1.216, 1.056, 0.664), (1.216, 1.384, 0.664), 0.022, "ink")
        for i in range(10):
            a = i * pi / 5
            p.mesh.box(
                (1.216 + 0.144 * cos(a), 1.093, 0.664 + 0.144 * sin(a)),
                (0.147, 0.018, 0.073),
                p.mat["chalk" if i % 2 else "copper"],
                rot=(0.36, -a, 0),
            )
        kit.ring(0.106, 0.011, (1.216, 1.084, 0.664), p.mat["ink"], rot=(pi / 2, 0, 0))
        p.rod((1.216, 1.024, 0.664), (1.216, 1.126, 0.664), 0.071, "team")
        for x in (-0.28, 0.28):
            p.lantern(x, -1.45, 0.267, 0.052)
    # Flowering verge outside the gate and a cap on the road-facing sign.
    for i in range(26):
        y = -1.02 + 0.085 * i
        for j in range(3):
            x = -1.442 + p.rng.uniform(-0.026, 0.041)
            h = p.rng.uniform(0.083, 0.224)
            p.rod((x, y, 0.012), (x - 0.022, y + 0.016, h), 0.038, "leaf" if j else "lime", 0.018)
            if i % 3 == 1:
                p.post(x - 0.021, y + 0.016, h, 0.03, 0.024, "ochre" if i % 2 else "red")
    p.block(
        -1.356,
        -1.356,
        0.629 if p.steel else 0.591,
        0.358,
        0.091,
        0.037,
        "red" if pigs else ("zinc" if p.steel else "patina"),
        -pi / 4,
    )
    if pigs:
        # Low feed bin under the tank or the wind pump.
        p.block(1.127, 0.951, 0.045, 0.362, 0.132, 0.109, "pine")
        p.block(1.127, 0.951, 0.154, 0.33, 0.102, 0.012, "wheat")


def _lumber_camp(p):
    if p.steel:
        # Sliding log hoist over the log deck, on a single cantilever.
        p.block(-0.206, 0.63, 0.012, 0.14, 0.145, 1.129, "ochre")
        p.block(-0.206, 0.63, 0.027, 0.197, 0.188, 0.151, "ink")
        p.block(-0.396, 0.63, 1.016, 1.113, 0.096, 0.103, "ochre")
        p.rod((-0.881, 0.63, 1.117), (-0.207, 0.63, 1.26), 0.017, "ink")
        p.rod((0.122, 0.63, 1.117), (-0.207, 0.63, 1.26), 0.017, "ink")
        p.post(-0.207, 0.63, 1.122, 0.178, 0.043, "ochre")
        p.block(-0.63, 0.63, 0.944, 0.16, 0.135, 0.093, "team")
        p.post(-0.63, 0.63, 0.611, 0.334, 0.009, "ink")
        for s in (-1, 1):
            p.rod((-0.63, 0.63, 0.622), (-0.63 + s * 0.132, 0.63, 0.442), 0.015, "ink")
        p.block(0.41, -0.004, 0.64, 1.117, 0.037, 0.061, "ochre")
    else:
        # Exposed gable braces above the open drying racks, a patched
        # copper awning shading the front edge of the saw bench.
        p.shade(-0.324, 0.078, 0.524, 1.222, 0.312, 0.107, ("patina", "patina", "copper"), trim="beam")
        for x in (-0.885, 0.209):
            p.rod((x, 0.258, 0.261), (x, -0.072, 0.512), 0.032, "beam")
            for s in (-1, 1):
                p.rod((x - 0.031, 0.556 + 0.348 * s, 0.593), (x - 0.031, 0.556, 0.842), 0.024, "pine")
        p.drum(0.87, -0.14, 0.912, 0.042, 0.147, "copper", 0.093)
        p.drum(0.87, -0.14, 1.055, 0.092, 0.071, "ink", 0.058)
        p.drum(0.87, -0.14, 1.123, 0.069, 0.039, "brass")
        p.drum(0.87, -0.14, 1.162, 0.047, 0.005, "soot")
        p.tree(0.332, 0.788, 0.861)
    # Fresh cuts and growth rings on two stumps beside the offcuts.
    for x, y, r, h in (
        ((-0.846, -0.776, 0.104, 0.162), (-0.568, -0.859, 0.078, 0.106))
        if p.steel
        else ((0.54, -0.786, 0.124, 0.186), (0.314, -0.865, 0.084, 0.118))
    ):
        p.drum(x, y, 0.014, r * 1.16, h, "beam", r, 9)
        p.drum(x, y, h + 0.013, r * 0.868, 0.009, "straw", sides=10)
        p.drum(x, y, h + 0.021, r * 0.442, 0.004, "pine", sides=10)


def _mine(p):
    # Frame the moving sheaves without hiding them. Low, broad winding
    # houses anchor the open lattice on the opposite side of the site.
    x, y = (-0.36, 0.06) if p.steel else (-0.34, -0.12)
    z = 1.38 if p.steel else 1.3
    for dx in (-0.186, 0.186):
        for dy in (-0.176, 0.176):
            p.post(x + dx, y + dy, z, 1.693 - z, 0.017, "ochre" if p.steel else "ink")
    if p.steel:
        p.shade(x, y, 1.679, 0.574, 0.53, 0.092, "red", trim="ochre")
        p.glass(0.658, 0.241, 0.519, 0.45, 0.355, 0.318, 3, edge="ink")
        p.block(0.659, 0.239, 0.832, 0.58, 0.497, 0.062, "ochre")
        p.block(0.617, -0.577, 0.546, 0.325, 0.281, 0.063, "team")
    else:
        kit.tiled_gable(
            0.424,
            0.392,
            0.146,
            (x, y, 1.675),
            p.mat["patina"],
            style="slate",
            overhang=0.058,
            thickness=0.024,
            trim=p.mat["copper"],
            end_mat=p.mat["team"],
        )
        p.shade(0.636, -0.602, 0.49, 0.526, 0.225, 0.084, "patina", trim="beam")
        p.block(0.816, 0.12, 1.487, 0.234, 0.234, 0.049, "ink")
    for s in (-1, 1):
        p.rod(
            (x + s * 0.235, y - 0.228, 0.087), (x + s * 0.155, y - 0.189, z), 0.024, "ochre" if p.steel else "copper"
        )
    p.block(x, y - 0.201, z - 0.151, 0.438, 0.049, 0.134, "team")
    for i in range(5):
        p.block(x + (i - 2) * 0.083, y - 0.232, z - 0.127, 0.039, 0.022, 0.076, "chalk", 0.08)


def _granary(p):
    if p.steel:
        # Banded silo group and a high-sided weather hood for the
        # receiving pit, spreading over the rear half of the truck.
        for x in (0.15, 0.56):
            for y in (0.15, 0.56):
                for z, h, mat in ((0.859, 0.141, "team"), (1.034, 0.054, "ochre"), (1.164, 0.041, "ink")):
                    p.drum(x, y, z, 0.209, h, mat, sides=36)
        p.shade(-0.396, 0.001, 0.464, 0.682, 0.423, 0.119, "deep", trim="ochre")
        for x in (-0.668, -0.124):
            p.post(x, -0.163, 0.011, 0.467, 0.022, "zinc")
        p.block(-0.309, 0.402, 1.793, 0.554, 0.57, 0.062, "red")
        p.block(-0.309, 0.398, 1.461, 0.559, 0.574, 0.053, "ink")
    else:
        # Cupola and enclosed sack hoist. A shallow striped canopy leaves
        # the loading dock and its hand truck visible.
        p.block(-0.438, 0.24, 1.186, 0.297, 0.331, 0.203, "beam")
        p.lantern(-0.438, 0.24, 1.353, 0.114)
        p.shade(0.046, -0.387, 0.613, 0.911, 0.372, 0.15, ("copper", "canvas"), trim="patina")
        for x in (-0.361, 0.458):
            p.rod((x, -0.229, 0.386), (x, -0.561, 0.598), 0.017, "ink")
        p.block(-0.738, 0.24, 1.262, 0.438, 0.185, 0.041, "patina")
        p.rod((-0.531, 0.24, 0.954), (-0.775, 0.24, 1.232), 0.021, "beam")
    # Bins of grain on the road side with banded staves and loose ears.
    for x, y, h in (
        ((-0.802, -0.513, 0.218), (-0.749, -0.784, 0.151))
        if p.steel
        else ((-0.672, -0.815, 0.186), (-0.429, -0.833, 0.141))
    ):
        p.drum(x, y, 0.012, 0.094, h, "zinc" if p.steel else "pine", 0.117, 12)
        p.drum(x, y, h - 0.009, 0.123, 0.027, "ink")
        p.drum(x, y, h + 0.014, 0.101, 0.074, "wheat", 0.006)
        for i in range(9):
            a = i * tau / 9
            p.rod(
                (x, y, h + 0.016),
                (x + 0.081 * cos(a), y + 0.081 * sin(a), h + 0.125 + 0.03 * (i % 3)),
                0.013,
                "ochre",
                0.006,
            )


def _lumber_mill(p):
    if p.steel:
        # Paired silos and branched extraction ducts behind the saw hall.
        for x in (0.136, 0.552):
            y = 0.739
            p.drum(x, y, 0.533, 0.092, 0.243, "zinc", 0.167)
            p.drum(x, y, 0.769, 0.165, 0.269, "chalk")
            p.drum(x, y, 0.934, 0.17, 0.074, "team")
            p.drum(x, y, 1.032, 0.176, 0.074, "zinc", 0.046)
            p.drum(x, y, 1.097, 0.057, 0.061, "ink")
            p.mesh.tube(
                [(x, y - 0.124, 0.849), (x, 0.488, 0.849), (0.333, 0.395, 0.711), (0.333, 0.395, 0.596)],
                0.034,
                p.mat["ochre"],
            )
        p.shade(0.228, -0.075, 0.385, 0.611, 0.286, 0.106, "deep", trim="ochre")
        for y in (-0.211, 0.325, 0.839):
            p.block(-0.962, y, 0.132, 0.055, 0.062, 0.482, "red")
    else:
        _truss(p, (0.047, -0.42), (0.975, -0.42), 1.083, 0.143, 8, "copper")
        p.block(-0.221, 0.722, 1.184, 0.183, 0.184, 0.111, "ink")
        p.drum(-0.221, 0.722, 1.285, 0.089, 0.144, "brick", 0.067)
        p.drum(-0.221, 0.722, 1.423, 0.084, 0.043, "soot")
        p.shade(-0.498, -0.044, 0.457, 0.539, 0.22, 0.118, "patina", trim="beam")
        for x in (-0.894, -0.125):
            p.block(x, 0.016, 0.015, 0.062, 0.068, 0.534, "beam")
    # End-grain variation and painted stock bands in the open shed.
    if p.steel:
        for y in (-0.115, 0.167, 0.449, 0.731):
            for i in range(7):
                p.block(-0.927, y, 0.07 + i * 0.052, 0.023, 0.217, 0.041, "pine" if i % 3 else "straw")
    else:
        for x in (0.269, 0.617, 0.819):
            p.block(x, 0.469, 0.052, 0.022, 0.027, 0.341, "ink")


def _smelter(p):
    if p.steel:
        # Exhaust gallery linking the tall stacks and an orange furnace
        # lintel above the ladle transfer rails.
        for x, y, r, h in ((-0.12, 0.86, 0.075, 2.05), (0.26, 0.88, 0.06, 1.8)):
            for dz, mat in ((0.041, "ink"), (0.222, "red"), (0.362, "red")):
                p.drum(x, y, h - dz, r + 0.008, 0.067, mat)
            p.drum(x, y, h + 0.021, r * 0.76, 0.01, "ink")
        p.block(0.071, 0.829, 1.313, 0.717, 0.268, 0.057, "zinc")
        _truss(p, (-0.278, 0.7), (0.422, 0.7), 1.351, 0.151, 8, "ochre")
        for x in (-0.015, 0.495):
            p.block(x, -0.114, 0.019, 0.086, 0.071, 0.633, "red")
            p.block(x, -0.147, 0.085, 0.077, 0.018, 0.286, "ochre")
        p.block(0.235, -0.131, 0.592, 0.639, 0.132, 0.112, "red")
        p.block(0.235, -0.126, 0.551, 0.389, 0.099, 0.042, "ember")
    else:
        # Copper cladding, hot seams and iron hoops on the charging floor.
        for x, y, h in ((0.66, 0.66, 1.14), (0.7, 0.24, 1.06)):
            for z in (0.35, 0.565, 0.779, 0.969):
                p.drum(x, y, z, 0.147, 0.054, "copper")
            p.drum(x, y, h - 0.062, 0.15, 0.058, "ink")
            p.drum(x, y, h - 0.005, 0.153, 0.104, "patina", 0.048)
        p.block(-0.143, -0.102, 1.081, 0.676, 0.065, 0.082, "copper")
        p.block(-0.473, 0.228, 1.081, 0.063, 0.669, 0.082, "copper")
        for z in (0.523, 0.757, 0.936):
            kit.ring(0.251 - (z - 0.523) * 0.128, 0.022, (-0.14, 0.24, z), p.mat["copper"])
        for x in (-0.224, -0.074):
            p.block(x, -0.083, 0.075, 0.038, 0.028, 0.109, "ember")
    # Cooling ingots change from orange to a black scale at the ends.
    x = 0.53 if p.steel else 0.461
    for j in range(4):
        y = -0.944 + j * 0.059
        p.block(x, y, 0.01, 0.309, 0.047, 0.06, "ink")
        p.block(x, y, 0.069, 0.228, 0.045, 0.017, ("copper", "red", "ember", "ochre")[j])


_BUILDERS = {
    "town_center": _town_center,
    "university": _university,
    "library": _library,
    "market": _market,
    "barracks": _barracks,
    "stable": _stable,
    "siege_factory": _siege_factory,
    "castle": _castle,
    "dockyard": _dockyard,
    "mine": _mine,
    "lumber_camp": _lumber_camp,
    "lumber_mill": _lumber_mill,
    "granary": _granary,
    "smelter": _smelter,
}


def build(name, original):
    """Add the era-specific architecture before the caller turns the lot."""
    kind, _, era = name.rpartition("_")
    if kind.startswith("farm_") and kind[5:] in (*fields.STAGES, fields.PIGS):
        kind = "farm"
    if era not in ("industrial", "modern") or (kind != "farm" and kind not in _BUILDERS):
        return original()
    p = Lot(era == "modern")
    if kind != "university":
        original()
    if kind == "farm":
        _farm(p, pigs=name.startswith("farm_pigs_"))
    else:
        _BUILDERS[kind](p)
    p.foundation(kind, era, "shared")
    p.finish()
