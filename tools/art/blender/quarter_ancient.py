"""Antiquity quarters, in tiles. The camera sees the west and south faces.

The larger compounds keep their original masonry, roof carpentry, boats
and field geometry. Where the ground plan changes, build the whole lot.
The caller owns the scene, portrait water and the four dock rotations.
"""

from math import cos, pi, sin

import ancient_asian as han
import ancient_european as north
import ancient_mediterranean as med
import fields
import kit
import medieval_asian as river
import models
from mathutils import Vector

# Heights include the raised crowns and the tips of the roof furniture.
CULTURES = {"": north, "_mediterranean": med, "_asian": han}
TOPS = {
    kind + suffix + "_ancient": height
    for suffix in CULTURES
    for kind, height in {
        "university": 2.75,
        "library": 2.85,
        "temple": 3.6,
        "mine": 1.7,
        "lumber_mill": 1.55,
        "smelter": 1.8,
        "granary": 1.65,
        "lumber_camp": 1.45,
        "siege_factory": 2.4,
        "market": 2.53,
    }.items()
}


class Court(river.Lot):
    """Use the district's mesh tools without applying its scene lighting."""

    def __init__(self, culture, seed, half):
        super().__init__(seed, half=None)
        self.half = half
        self.culture = culture
        self.native = culture.mats()
        self.mat.update(
            team=self.native["team"],
            ivory=kit.paint("quarter_ivory", (0.96, 0.848, 0.592), (0.67, 0.49, 0.252)),
            terra=kit.paint("quarter_fired", (0.647, 0.168, 0.063), (0.246, 0.038, 0.018), scale=12),
            glaze=kit.paint("quarter_glaze", (0.033, 0.243, 0.28), (0.016, 0.066, 0.092), roughness=0.34),
            reed=kit.paint("quarter_reed", (0.59, 0.346, 0.124), (0.195, 0.073, 0.021), scale=26),
            sail=kit.paint("quarter_flax", (0.954, 0.80, 0.514), (0.536, 0.349, 0.142), scale=15),
        )
        # Regional materials for the same structural roles.
        frame, wall, accent, cover = {
            north: ("pine", "canvas", "glaze", "reed"),
            med: ("ivory", "chalk", "terra", "terra"),
            han: ("red", "chalk", "jade", "roof"),
        }[culture]
        self.mat.update(frame=self.mat[frame], wall=self.mat[wall], accent=self.mat[accent], cover=self.mat[cover])
        if culture is med:
            self.native["terra"] = self.mat["terra"]
        self.mesh.name = "Antiquity court"

    def finish(self, kind=None):
        culture = {north: "european", med: "mediterranean", han: "asian"}[self.culture]
        self.foundation(kind, "ancient", culture)
        kit.bevel_edges(self.mesh.finish(), 0.004)

    def pad(self):
        kit.fading_pad(self.half, self.half, self.mat["earth"], fade=0.44, opacity=0.91)

    def drum(self, x, y, z, r, h, mat, top=None, sides=20):
        """Round plinths, drums and tapering pots. z at foot."""
        self.mesh.loft(
            [
                [
                    (x + radius * cos(i * 2 * pi / sides), y + radius * sin(i * 2 * pi / sides), level)
                    for i in range(sides)
                ]
                for radius, level in ((r, z), (top if top is not None else r, z + h))
            ],
            self.colour(mat),
        )

    def column(self, x, y, z, h, r=0.055):
        self.drum(x, y, z, 1.4 * r, 0.085, "stone", 1.27 * r, 10)
        self.drum(x, y, z + 0.08, r, h - 0.17, "frame", 0.84 * r, 12)
        if self.culture is med:
            self.drum(x, y, z + h - 0.128, r, 0.085, "ivory", 1.47 * r)
            self.drum(x, y, z + 0.067, 1.24 * r, 0.045, "ivory")
        else:
            for dz in (0.11, h - 0.208):
                self.post(x, y, z + dz, 0.055, r + 0.008, "team")
            self.block(x, y, z + h - 0.145, 2.2 * r, 2.2 * r, 0.075, "accent")
        self.block(x, y, z + h - 0.08, 3.1 * r, 3.1 * r, 0.08, "frame")
        self.block(x, y, z + h - 0.052, 3.38 * r, 3.38 * r, 0.018, "gilt")

    def canopy(self, x, y, z, w, d, rise, *, turn=False, grand=False):
        """Width along the ridge. Cornice, painted fascia and regional eaves."""

        def at(u, v, dz):
            return (x + v, y + u, z + dz) if turn else (x + u, y + v, z + dz)

        angle = pi / 2 if turn else 0
        for dz, dw, h, mat in (
            (-0.135, -0.31, 0.086, "frame"),
            (-0.116, -0.298, 0.062, "team"),
            (-0.057, -0.22, 0.051, "ivory" if self.culture is med else "beam"),
        ):
            self.block(x, y, z + dz, w + dw, d + dw, h, mat, angle)
        if self.culture is med:
            aw, ad = (d, w) if turn else (w, d)
            med.pediment_roof(
                self.native,
                x,
                y,
                aw - 0.18,
                ad - 0.18,
                z,
                pitch=rise / (d - 0.18),
                facing="y" if turn else "x",
                seed=self.seed,
                acroteria=grand,
                antefixes=False,
            )
            for i in range(round(w / 0.145)):
                u = w * ((i + 0.5) / round(w / 0.145) - 0.5)
                self.block(*at(u, -d / 2, -0.039), 0.056, 0.041, 0.078, "ivory", angle)
        elif self.culture is han:
            ridge = max(0.18, w - d + 0.18)
            aw, ad = (d, w) if turn else (w, d)
            kit.tiled_hip(
                aw,
                ad,
                rise,
                (x, y, z),
                self.mat["cover"],
                style="barrel",
                overhang=0,
                ridge=ridge,
                trim=self.mat["red"],
                ridge_mat=self.mat["ink"],
                seed=self.seed,
            )
            for s in (-1, 1):
                self.rod(at(s * ridge / 2, 0, rise), at(s * (ridge / 2 + 0.077), 0, rise + 0.145), 0.05, "ink", 0.031)
                for t in (-1, 1):
                    self.rod(
                        at(s * w / 2, t * d / 2, 0.03),
                        at(s * ridge / 2, 0, rise + 0.04),
                        0.025,
                        "gilt" if grand else "ink",
                    )
            self.rod(at(-ridge / 2, 0, rise + 0.045), at(ridge / 2, 0, rise + 0.045), 0.035, "accent")
        else:
            roof = kit.tiled_gable(
                w,
                d,
                rise,
                (x, y, z),
                self.mat["reed"],
                style="thatch",
                overhang=0,
                thickness=0.072,
                trim=self.mat["pine"],
                seed=self.seed,
            )
            roof.rotation_euler.z = angle
            for s in (-1, 1):
                self.mesh.loft(
                    [
                        [at(u, -d / 2 + 0.052, -0.04), at(u, d / 2 - 0.052, -0.04), at(u, 0, rise - 0.04)]
                        for u in (s * (w / 2 - 0.058), s * (w / 2 - 0.016))
                    ],
                    self.mat["wood"],
                )
                for t in (-1, 1):
                    start = Vector(at(s * (w / 2 + 0.018), t * d / 2, -0.042))
                    end = Vector(at(s * (w / 2 + 0.018), -t * 0.092, rise + 0.106))
                    self.rod(start, end, 0.034, "beam")
                    north._carved_finial(self.mesh, end, (end - start).normalized(), self.mat["gilt"], 0.102)
            self.rod(at(-w / 2, 0, rise + 0.053), at(w / 2, 0, rise + 0.053), 0.055, "accent")

    def gallery(self, x, y, z, w, d, height, bays, turn=False):
        """Two ranks of pillars, no opaque box between them."""
        a, b = (d, w) if turn else (w, d)
        self.terrace(x, y, 0.012, a - 0.16, b - 0.16, z - 0.012)
        for sign in (-1, 1):
            for j in range(bays + 1):
                u = (w - 0.442) * (j / bays - 0.5)
                v = sign * (d / 2 - 0.22)
                dx, dy = (v, u) if turn else (u, v)
                self.column(x + dx, y + dy, z, height - z - 0.12)
        self.canopy(x, y, height, w, d, (0.48 if self.culture is north else 0.32) * d, turn=turn, grand=True)

    def text(self, x, y, z, w):
        """A half-unrolled manuscript and its weighted rollers."""
        self.block(x, y, z, w, 0.267, 0.014, "ivory")
        for k in range(11):
            self.block(x + w * (k - 5) / 13, y, z + 0.014, 0.014, 0.147 + 0.04 * sin(k * 4), 0.006, "ink")
        for sign in (-1, 1):
            a = x + sign * w / 2
            self.rod((a, y - 0.168, z + 0.03), (a, y + 0.168, z + 0.03), 0.041, "sail")
            self.rod((a, y - 0.18, z + 0.03), (a, y + 0.18, z + 0.03), 0.018, "gilt")

    def stacks(self, x, y, z, width, rows, turn=False):
        """Deep, open cubbies with visible scroll ends and dyed bindings."""

        def pos(u, v, dz):
            return (x + v, y + u, z + dz) if turn else (x + u, y + v, z + dz)

        def board(u, v, dz, w, d, h, col):
            self.block(*pos(u, v, dz), w, d, h, col, pi / 2 if turn else 0)

        board(0, 0, 0, width, 0.153, rows * 0.195, "dark")
        for i in (-1, 0, 1):
            board(i * width / 2, -0.052, 0, 0.047, 0.254, rows * 0.195, "pine")
        for row in range(rows + 1):
            board(0, -0.061, row * 0.195, width + 0.063, 0.276, 0.032, "wood")
            if row == rows:
                break
            count = int(width / 0.128)
            for i in range(count):
                u = (width - 0.1) * ((i + 0.5) / count - 0.5)
                if abs(u) < 0.059:
                    continue
                dz = row * 0.195 + 0.098
                v = -self.rng.uniform(0.18, 0.232)
                col = self.rng.choice(("ivory", "reed", "sail", "ivory", "terra"))
                self.rod(pos(u, 0, dz), pos(u, v, dz), 0.058, col)
                self.rod(pos(u, v - 0.011, dz), pos(u, v + 0.01, dz), 0.021, "beam")


def university(p):
    """Open lecture court. The elbow anchors a different skyline in each city."""
    p.pad()
    p.path(-0.39, -0.47, 2.01, 1.88, 8, 8)
    for s in (-1, 1):
        p.block(-0.39, -0.47 + s * 0.917, 0.031, 1.99, 0.033, 0.012, "ivory")
        p.block(-0.39 + s * 0.966, -0.47, 0.03, 0.035, 1.846, 0.012, "ivory")
    x, y = 0.899, 0.887
    if p.culture is north:
        p.gallery(-0.496, 0.91, 0.158, 1.914, 1.09, 1.082, 3)
        p.gallery(1.014, -0.372, 0.157, 1.77, 0.911, 0.921, 3, turn=True)
        # Oak rotunda, conical thatch and a pierced sun wheel.
        for i in range(10):
            a = i * pi / 5
            p.column(x + 0.457 * cos(a), y + 0.457 * sin(a), 0, 1.342, 0.066)
        p.drum(x, y, 1.29, 0.536, 0.155, "glaze", 0.581)
        north.cone_thatch(p.native, x, y, 1.44, 0.615, 2.128, mat=p.mat["reed"], seed=80)
        p.post(x, y, 2.09, 0.38, 0.036, "gilt")
        kit.ring(0.197, 0.031, (x, y, 2.399), p.mat["gilt"], rot=(pi / 2, 0, -pi / 4), segments=24)
        for a in (0, pi / 3, -pi / 3):
            v = Vector((0.134 * cos(a), -0.134 * cos(a), 0.196 * sin(a)))
            c = Vector((x, y, 2.399))
            p.rod(c - v, c + v, 0.017, "gilt")
        north.lore_stone(p.native, 1.14, -1.27, 0.75, seed=28)
    elif p.culture is med:
        # Stepped stoa and a bronze philosopher above the rear corner.
        p.gallery(0, 0.918, 0.212, 2.938, 1.091, 1.338, 6)
        p.steps(-0.49, 0.458, 0.21, 1.33, 2)
        p.gallery(1.058, -0.489, 0.174, 1.855, 0.799, 1.053, 3, turn=True)
        p.drum(x, y, 0.185, 0.362, 1.32, "ivory", 0.284, 12)
        p.drum(x, y, 1.504, 0.305, 0.134, "team", 0.354, 12)
        p.drum(x, y, 1.638, 0.364, 0.074, "ivory", sides=12)
        med.statue(p.native, x, y, 1.71, s=0.904, mat="bronze", rot=-0.5, spear=False)
        p.tree(1.205, -1.234, 0.755, base=0.167)
    else:
        p.gallery(-0.505, 0.9, 0.17, 1.94, 1.102, 1.148, 4)
        p.gallery(1.063, -0.46, 0.17, 1.796, 0.874, 1.074, 3, turn=True)
        han.watchtower(p.native, x, y, storeys=3, base=0.919, seed=41)
        p.tree(1.189, -1.26, 0.773, True, base=0.17)
        p.lantern(-1.23, 0.516, 1.045)
        p.lantern(0.751, -1.089, 0.934)

    # Match the occupied layer exactly, including the 0.289 seat height.
    for bx, by in river.BENCHES:
        for offset in (-0.738, 0, 0.738):
            p.block(bx + offset, by, 0.037, 0.108, 0.213, 0.168, "frame")
            p.block(bx + offset, by, 0.038, 0.132, 0.244, 0.048, "stone")
        p.block(bx, by, 0.185, 1.774, 0.243, 0.06, "beam")
        p.block(bx, by, 0.239, 1.806, 0.249, 0.025, "wood" if p.culture is not med else "ivory")
        for offset in (-0.598, 0, 0.598):
            p.block(bx + offset, by, 0.263, 0.409, 0.211, 0.026, "team")
            p.block(bx + offset, by - 0.103, 0.255, 0.385, 0.017, 0.022, "gilt")
    p.block(-0.485, 0.49, 0.162, 0.379, 0.22, 0.328, "frame")
    p.block(-0.485, 0.49, 0.488, 0.713, 0.369, 0.058, "accent")
    p.text(-0.485, 0.49, 0.547, 0.527)


def library(p):
    """A raised archive on two sides of a sunlit, stepped reading court."""
    p.pad()
    for i in range(3):
        reach = 1.393 - i * 0.134
        center = (1.37 - reach) / 2
        p.terrace(center, center, 0.013 + i * 0.096, reach + 1.37, reach + 1.37, 0.096)
    p.path(-0.271, -0.327, 1.668, 1.525, 7, 6, 0.302)
    for u in (-1.06, 0.397):
        p.block(u, -0.333, 0.326, 0.029, 1.488, 0.014, "accent")
        p.block(-0.333, u, 0.326, 1.488, 0.029, 0.014, "accent")

    # A deep, shaded lower storey, open at the near end of each wing.
    p.block(0.076, 1.055, 0.297, 2.478, 0.562, 0.852, "wall")
    p.block(1.185, -0.363, 0.297, 0.316, 1.656, 0.84, "wall")
    p.stacks(-1.038, 0.853, 0.304, 0.771, 4, turn=True)
    p.stacks(-0.171, 0.717, 0.304, 1.432, 4)
    p.stacks(0.953, -0.345, 0.304, 1.494, 4, turn=True)
    for x in (-1.112, -0.383, 0.368, 1.217):
        p.column(x, 0.43, 0.302, 0.87, 0.064)
    for y in (-1.113, -0.371):
        for x in (0.535, 1.232):
            p.column(x, y, 0.301, 0.862)
    p.block(0.063, 0.882, 1.133, 2.612, 1.031, 0.117, "frame")
    p.block(0.063, 0.882, 1.186, 2.644, 1.066, 0.047, "team")
    p.canopy(0.906, -0.382, 1.272, 1.984, 1.062, 0.433, turn=True)
    if p.culture is han:
        p.hall(0.393, 0.898, 1.241, 1.664, 0.826, 0.798, 4, 2, frame="red", door=False)
        p.canopy(0.394, 0.885, 2.112, 2.096, 1.244, 0.514, grand=True)
        p.canopy(-0.838, 0.873, 1.344, 1.189, 1.18, 0.42)
        p.rail(-0.536, 0.358, 1.222, 1.776, 0, 9, h=0.153)
        for x in (-1.094, 0.408):
            p.lantern(x, 0.351, 1.122)
    elif p.culture is med:
        p.block(0.048, 0.946, 1.241, 2.338, 0.764, 0.84, "ivory")
        for i, x in enumerate((-0.734, 0.047, 0.828)):
            p.block(x, 0.552, 1.271, 0.443, 0.04, 0.531, "dark")
            for sign in (-1, 1):
                p.column(x + 0.26 * sign, 0.409, 1.241, 0.574, 0.049)
            med.aedicula_top(p.native, x, 0.297, 1.812, 0.63, "triangle" if i == 1 else "segment")
            med.statue(p.native, x, 0.436, 1.282, 0.65, mat="marble", rot=-0.38, spear=False)
        p.canopy(0.06, 0.833, 2.161, 2.756, 1.276, 0.33, grand=True)
    else:
        # Cross-gabled hall of lore and a round annexe on the east.
        p.hall(-0.384, 0.859, 1.237, 1.496, 0.839, 0.598, 3, 2, "pine", "canvas", "dark", False)
        p.canopy(-0.394, 0.879, 1.91, 1.978, 1.186, 0.669)
        p.drum(0.844, 0.849, 1.226, 0.469, 0.553, "canvas")
        for i in range(12):
            a = i * pi / 6
            p.post(0.844 + 0.47 * cos(a), 0.849 + 0.47 * sin(a), 1.25, 0.539, 0.038, "pine")
        north.cone_thatch(p.native, 0.844, 0.849, 1.744, 0.601, 2.62, seed=68, mat=p.mat["reed"])
        north.lore_stone(p.native, -1.29, -0.616, 0.755, seed=35, rot=-0.65)

    # Reading table with a projecting front edge, one low bench and a tree.
    for x in (-0.697, 0.062):
        p.block(x, -0.31, 0.334, 0.092, 0.387, 0.263, "frame")
    p.block(-0.317, -0.31, 0.585, 1.007, 0.45, 0.074, "accent")
    p.text(-0.317, -0.31, 0.66, 0.749)
    for x in (-0.584, -0.059):
        p.block(x, -0.815, 0.325, 0.073, 0.132, 0.131, "beam")
    p.block(-0.322, -0.815, 0.453, 0.761, 0.155, 0.049, "wood")
    p.tree(-1.067, 0.046, 0.895, p.culture is han, base=0.303)
    if p.culture is north:
        p.rail(-1.089, -1.051, 0.304, 0, 0.794, 3, 0.149, "frame")
    else:
        p.rail(-1.089, -1.051, 0.304, 0, 0.132, 1, 0.149, "frame")
        p.rail(-1.089, -0.417, 0.304, 0, 0.16, 1, 0.149, "frame")
    p.flag(1.251, -1.099, 0.295, 1.302, 0.315, -1.114)


def barracks(p):
    """Two canvas pitches separated from the officers' quarters by a bare drill lane."""
    p.pad()
    p.path(-0.057, -0.018, 0.515, 2.681, 2, 11)
    river.tent(p, -0.877, 0.666, 0.984, 1.225, 1.091)
    river.tent(p, -0.947, -0.696, 0.846, 1.122, 0.903)
    if p.culture is north:
        # A sentry platform above the gateway, open to the parade ground.
        for x in (0.348, 1.186):
            for y in (0.382, 1.114):
                p.post(x, y, 0.012, 1.495, 0.069, "pine")
                p.post(x, y, 0.051, 0.144, 0.091, "stone")
                p.post(x, y, 0.739, 0.094, 0.083, "glaze")
        for k in range(10):
            p.block(0.765, 0.286 + k * 0.102, 0.851, 1.111, 0.098, 0.072, "wood")
        for side in (0, 1):
            for k in range(11):
                u = 0.241 + k * 0.102
                x, y = (0.255, u) if side else (u, 0.255)
                p.rod((x, y, 0.92), (x, y, 1.176 + 0.021 * sin(k * 7)), 0.052, "pine")
                p.post(x, y, 1.098, 0.044, 0.053, "team")
        p.canopy(0.759, 0.758, 1.571, 1.295, 1.19, 0.479)
        north.banner_pole(p.native, 0.211, 0.213, h=1.938, w=0.351, bh=0.531, finial="horns")
        north.palisade(p.native, [(1.334, 0.251), (1.334, -1.212)], h=0.427, seed=93)
    elif p.culture is med:
        # Whitewashed gatehouse with a crenellated parapet.
        for x in (0.396, 1.146):
            p.block(x, 0.741, 0, 0.288, 0.895, 1.29, "ivory")
            p.block(x, 0.741, 0.094, 0.306, 0.914, 0.229, "terra")
            p.block(x, 0.284, 0.642, 0.068, 0.024, 0.313, "dark")
        p.block(0.772, 0.741, 0.886, 1.09, 0.922, 0.351, "ivory")
        p.block(0.772, 0.741, 1.039, 1.111, 0.947, 0.122, "team")
        p.block(0.772, 0.741, 1.159, 1.191, 1.031, 0.104, "ivory")
        p.block(0.772, 0.741, 1.261, 1.12, 0.943, 0.051, "stone")
        for i in range(5):
            for s in (-1, 1):
                p.block(0.24 + 0.266 * i, 0.74 + s * 0.445, 1.27, 0.156, 0.122, 0.215, "ivory")
                if 0 < i < 4:
                    p.block(0.768 + s * 0.524, 0.294 + i * 0.223, 1.27, 0.131, 0.129, 0.215, "ivory")
        p.flag(0.997, 0.859, 1.286, 0.749, 0.431, 2.581)
        med.standard(p.native, 0.186, 0.211, 1.651, w=0.296, h=0.395)
        p.rail(1.368, -1.225, 0.019, 0, 1.488, 5, 0.338, "frame")
    else:
        p.terrace(0.798, 0.712, 0.014, 1.045, 0.969, 0.306)
        p.steps(0.789, 0.219, 0.323, 0.517, 3)
        p.hall(0.798, 0.742, 0.32, 0.899, 0.773, 0.85, 3, 2, "red", "canvas", "dark")
        p.canopy(0.784, 0.744, 1.272, 1.373, 1.201, 0.543)
        han.wall_run(p.native, (1.38, 0.243), (1.38, -1.208), h=0.407, seed=31)
        p.flag(0.128, 0.997, 0, 1.98, 0.383, 2.798)
        p.lantern(0.475, 0.227, 1.139)
    # Circular muster drum on a crossed trestle, broadside to the camera.
    x, y, z = 0.287, -0.781, 0.457
    for sign in (-1, 1):
        for s in (-1, 1):
            p.rod((x + sign * 0.298, y + s * 0.2, 0.011), (x - sign * 0.154, y + s * 0.2, z), 0.031, "pine")
    center = Vector((x, y, z))
    axis = Vector((-0.674, -0.739, 0))
    for radius, depth, mat in ((0.261, 0.18, "accent"), (0.242, 0.194, "gilt"), (0.21, 0.206, "sail")):
        p.mesh.tube([center - depth * axis, center + depth * axis], radius, p.mat[mat], sides=24)
    p.flag(1.199, -0.254, 0.014, 1.443, 0.316, -1.207)
    models._crate(p.native, 0.924, -1.028, 0.347, rot=0.142)
    models._crate(p.native, 0.859, -0.671, 0.267, rot=-0.154)
    models._barrel(p.native, 1.117, -0.574, r=0.127, h=0.339)


def stable(p):
    """A low four-bay range, with unbroken sightlines into a fenced paddock."""
    p.pad()
    m = p.native
    p.block(0, 0.791, 0.011, 2.505, 0.879, 0.069, "wood")
    p.block(0, 1.187, 0.075, 2.482, 0.086, 0.821, "wall")
    for j in range(5):
        x = -1.23 + j * 0.615
        p.column(x, 0.322, 0.019, 0.886, 0.058)
        p.block(x, 0.839, 0.072, 0.056, 0.748, 0.662, "pine")
        p.post(x, 1.187, 0.072, 0.899, 0.047, "frame")
        if j == 4:
            continue
        p.block(x + 0.308, 0.783, 0.083, 0.554, 0.637, 0.054, "straw")
        if j % 2:
            for k in range(6):
                p.block(x + 0.084 + k * 0.089, 0.348, 0.078, 0.085, 0.054, 0.386, "wood")
            p.rod((x + 0.047, 0.296, 0.092), (x + 0.57, 0.296, 0.455), 0.025, "beam")
            p.block(x + 0.309, 0.297, 0.451, 0.562, 0.059, 0.043, "team")
        elif p.culture is han:
            p.lantern(x + 0.31, 0.259, 0.953, 0.855)
    for k in range(8):
        p.block(-1.259, 0.406 + k * 0.11, 0.077, 0.062, 0.105, 0.803, "wall" if p.culture is med else "wood")
    for z in (0.119, 0.828):
        p.block(-1.293, 0.79, z, 0.061, 0.91, 0.07, "frame")
    p.rod((-1.317, 0.368, 0.131), (-1.317, 1.218, 0.884), 0.041, "frame")
    p.canopy(0, 0.755, 1.015, 2.899, 1.351, 0.551 if p.culture is north else 0.434)
    p.flag(-1.313, 0.168, 0.018, 1.381, 0.294, -0.487)
    for x, y, dx, dy, n in (
        (-1.377, 0.319, 0, -1.705, 5),
        (1.377, 0.319, 0, -1.705, 5),
        (-1.377, -1.386, 1.444, 0, 4),
        (0.753, -1.386, 0.624, 0, 2),
    ):
        if p.culture is north:
            north.hurdle(m, (x, y), (x + dx, y + dy), h=0.234, seed=n)
        else:
            p.rail(x, y, 0.012, dx, dy, n, 0.283, "frame")
    for x in (0.067, 0.753):
        p.post(x, -1.386, 0, 0.391, 0.044, "pine")
        p.post(x, -1.386, 0.382, 0.068, 0.054, "team")
    for x, y, z in ((-1.07, -0.081, 0), (-1.097, -0.341, 0), (-0.814, -0.11, 0), (-1.057, -0.201, 0.143)):
        models._hay_bale(m, x, y, z, 0.191)
    models._trough(m, -1.165, -0.976, rot=1.509, length=0.512)
    models._hay_pile(m, 0.973, -0.972, 0.208, seed=57)
    for _ in range(165):
        p.block(
            p.rng.uniform(-1.322, 1.322),
            p.rng.uniform(-1.313, 0.235),
            0.012,
            0.076,
            0.011,
            0.009,
            "straw",
            p.rng.random() * pi,
        )
    models._paddock_horse(-0.483, -0.825, rot=2.792, coat="bay", s=0.658)
    models._paddock_horse(0.577, -0.224, rot=-1.26, coat="grey", t=0.69, graze=True, s=0.579)


def sheaves(p, x, y, z, s=1):
    """Sheaves fan out at the foot and above their twisted straw tie."""
    for j in range(23):
        a = j * 2.4
        r = (0.058 + 0.056 * p.rng.random()) * s
        dx, dy = r * cos(a), r * sin(a)
        h = (0.334 + p.rng.random() * 0.086) * s
        col = p.rng.choice(("reed", "straw", "ochre", "canvas"))
        p.mesh.tube(
            [(x + dx, y + dy, z), (x + dx * 0.38, y + dy * 0.38, z + h * 0.58), (x + dx * 0.71, y + dy * 0.71, z + h)],
            0.016 * s,
            p.mat[col],
            sides=5,
        )
    p.drum(x, y, z + 0.198 * s, 0.067 * s, 0.048 * s, "pine", 0.059 * s, 12)


def granary(p):
    """Splayed bins raised on staddles, and a loading gallery on the court."""
    p.pad()
    m = p.native
    if p.culture is med:
        # Whitewashed horreum with a line of dark vent slots above the red dado.
        p.terrace(0.116, 0.444, 0.012, 1.461, 0.805, 0.235)
        p.block(0.116, 0.444, 0.246, 1.347, 0.682, 0.604, "ivory")
        p.block(0.116, 0.444, 0.248, 1.364, 0.704, 0.151, "terra")
        for x in (-0.457, -0.271, -0.085, 0.503, 0.677):
            p.block(x, 0.094, 0.441, 0.069, 0.034, 0.266, "dark")
            p.block(x, 0.078, 0.712, 0.109, 0.051, 0.029, "stone")
        p.block(0.223, 0.079, 0.247, 0.338, 0.063, 0.46, "team")
        p.steps(0.223, 0.032, 0.247, 0.428, 3)
        p.canopy(0.116, 0.444, 0.966, 1.673, 0.968, 0.269, grand=True)
        for x, y, h in ((-0.677, -0.253, 0.53), (-0.362, -0.384, 0.436), (-0.668, -0.628, 0.402)):
            med.pithos(m, x, y, h=h, sunk=0.062)
    else:
        # A ladder reaches the hatch from the central gap between the stores.
        for x, y, r, h in ((0.409, 0.412, 0.377, 0.688), (-0.478, 0.204, 0.307, 0.506)):
            for i in range(6):
                a = i * pi / 3
                u, v = x + r * 0.81 * cos(a), y + r * 0.81 * sin(a)
                p.post(u, v, 0.012, 0.284, 0.043, "frame")
                p.drum(u, v, 0.181, 0.078, 0.065, "stone", 0.061, 8)
            p.drum(x, y, 0.255, r + 0.035, 0.073, "pine")
            p.drum(x, y, 0.327, r * 0.92, h, "wall", r)
            for k in range(4):
                rr = (0.948 + 0.02 * k) * r
                p.drum(x, y, 0.365 + h * k * 0.271, rr, 0.034, "team" if k == 2 else "frame")
            for i in range(10):
                a = i * pi / 5
                p.rod(
                    (x + 0.92 * r * cos(a), y + 0.92 * r * sin(a), 0.323),
                    (x + r * cos(a), y + r * sin(a), 0.327 + h),
                    0.016,
                    "frame",
                )
            p.block(x, y - r, 0.324, 0.231, 0.039, 0.321, "beam")
            p.block(x, y - r - 0.029, 0.336, 0.176, 0.024, 0.256, "team")
            if p.culture is han and x > 0:
                p.canopy(x, y, 0.433 + h, 1.036, 0.975, 0.345)
            else:
                north.cone_thatch(
                    m, x, y, 0.331 + h, r * 1.265, 0.342 + h + r * 1.207, seed=28, mat=p.mat["reed"], thick=0.06
                )
        for dx in (-0.098, 0.098):
            p.rod((0.409 + dx, -0.368, 0.019), (0.409 + dx, 0.009, 0.369), 0.019, "wood")
        for i in range(5):
            p.block(0.409, -0.312 + i * 0.067, 0.069 + i * 0.061, 0.235, 0.052, 0.031, "wood")
        models._grain_sacks(m, -0.69, -0.472)
    p.flag(0.867, -0.265, 0, 1.155, 0.229, -1.245)
    for x, y, s in ((0.694, -0.579, 1.13), (0.461, -0.719, 1.252), (0.736, -0.816, 0.91)):
        sheaves(p, x, y, 0.011, s)
    p.drum(-0.091, -0.698, 0.01, 0.139, 0.143, "wood", 0.17)
    p.drum(-0.091, -0.698, 0.15, 0.152, 0.047, "ochre", 0.069)
    for _ in range(66):
        p.block(
            p.rng.uniform(-0.83, 0.79),
            p.rng.uniform(-0.868, -0.306),
            0.012,
            0.054,
            0.013,
            0.009,
            "straw",
            p.rng.random() * pi,
        )


def lumber_mill(p):
    """An exposed undershot wheel beside a saw shed and a stack of sawn boards."""
    p.pad()
    m = p.native
    x, y, z = -0.662, 0.081, 0.521
    p.block(x, 0, 0.011, 0.416, 1.916, 0.028, "glaze")
    for side in (-1, 1):
        for k in range(10):
            p.block(x + side * 0.223, -0.857 + k * 0.19, 0.015, 0.084, 0.185, p.rng.uniform(0.071, 0.102), "stone")
        u = x + side * 0.088
        for radius, thick, mat in ((0.448, 0.036, "pine"), (0.337, 0.018, "wood")):
            kit.ring(radius, thick, (u, y, z), p.mat[mat], rot=(0, pi / 2, 0), segments=32)
        start = len(p.mesh.bm.verts)
        for i in range(10):
            a = i * pi / 5
            p.rod((u, y, z), (u, y + 0.446 * cos(a), z + 0.446 * sin(a)), 0.023, "wood")
        p.mesh.mark_part("mill_rotor", start)
    start = len(p.mesh.bm.verts)
    for i in range(16):
        a = i * pi / 8
        p.mesh.box(
            (x, y + 0.441 * cos(a), z + 0.441 * sin(a)),
            (0.273, 0.114, 0.039),
            p.mat["reed" if p.culture is han else "wood"],
            (a, 0, 0),
        )
    p.mesh.mark_part("mill_rotor", start)
    p.rod((-0.849, y, z), (0.04, y, z), 0.071, "beam")
    p.rod((-0.856, y, z), (-0.799, y, z), 0.098, "gilt")
    for k in range(25):
        p.block(
            x + p.rng.uniform(-0.164, 0.164),
            p.rng.uniform(-0.886, -0.101),
            0.044,
            0.011,
            p.rng.uniform(0.041, 0.117),
            0.007,
            "chalk",
        )
    p.block(0.233, 0.74, 0.02, 1.185, 0.104, 0.771, "wall")
    p.block(-0.307, 0.395, 0.015, 0.092, 0.764, 0.773, "wall")
    for u in (-0.299, 0.795):
        for v in (0.052, 0.733):
            p.column(u, v, 0.019, 0.722, 0.051)
    p.canopy(0.248, 0.391, 0.853, 1.442, 1.125, 0.459 if p.culture is north else 0.343)
    models._frame_saw(m, -0.121, -0.312, length=1.068)
    models._planks(m, 0.569, -0.543, levels=6, length=0.652)
    models._sawdust(m, 0.213, -0.845, seed=43)
    p.flag(0.861, 0.761, 0, 1.341, 0.257, -1.385)
    for k in range(6):
        u = 0.251 + k * 0.087
        p.rod((u, 0.019, 0.058), (u, 0.697, 0.058), 0.049, "pine")
        p.rod((u, 0.011, 0.058), (u, 0.03, 0.058), 0.044, "canvas")


def smelter(p):
    """A pair of fired-clay shafts with soot-black necks and bright tapping arches."""
    p.pad()
    m = p.native
    glow, hot = models._glow()
    for x, y, s in ((-0.399, 0.333, 1), (0.372, 0.558, 0.743)):
        body = "reed" if p.culture is north else "terra"
        p.drum(x, y, 0.011, 0.411 * s, 0.172 * s, "stone", 0.382 * s, 12)
        for z, r, h, rr, col in (
            (0.177, 0.367, 0.435, 0.342, body),
            (0.608, 0.344, 0.413, 0.204, body),
            (1.013, 0.208, 0.325, 0.174, "terra"),
            (1.334, 0.179, 0.127, 0.189, "beam"),
            (1.449, 0.211, 0.058, 0.211, "dark"),
            (1.503, 0.154, 0.013, 0.144, glow),
        ):
            p.drum(x, y, z * s, r * s, h * s, col, rr * s, 16)
        for h, r in ((0.511, 0.359), (0.684, 0.339), (1.039, 0.218), (1.248, 0.196)):
            p.drum(x, y, h * s, r * s, 0.042 * s, "bronze" if p.culture is han else "beam", sides=16)
        models._furnace_mouth(m, x, y - 0.356 * s, 0.045, 0.245 * s, 0.21 * s)
        for i in range(6):
            a = pi * i / 3
            p.rod(
                (x + 0.094 * s * cos(a), y + 0.094 * s * sin(a), 1.506 * s),
                (x + 0.078 * s * cos(a) + 0.037, y + 0.078 * s * sin(a), (1.56 + 0.104 * p.rng.random()) * s),
                0.041 * s,
                glow if i % 2 else hot,
                0.004,
            )
    if p.culture is han:
        han.bells(m, 0.443, -0.319)
        han.ding(m, 0.688, -0.725, s=0.88)
        han.bag_bellows(m, -0.813, -0.187, rot=1.123)
    elif p.culture is med:
        med.statue(m, 0.448, -0.326, 0.035, s=0.935, rot=-0.477, spear=False)
        p.drum(0.448, -0.325, 0.024, 0.212, 0.236, "reed", 0.141)
        med.amphorae(m, 0.811, 0.145, n=3, rot=pi / 2)
        models._bellows(m, -0.798, -0.309, rot=1.175)
    else:
        models._trough(m, 0.765, -0.26, rot=pi / 2, length=0.621)
        models._bellows(m, 0.131, -0.308, rot=2.677)
        models._ore_heap(m, -0.799, -0.292, seed=51, radius=0.169)
    p.flag(0.771, 0.784, 0.02, 1.327, 0.305, -1.194)
    models._ingots(m, 0.254, -0.768, mat="bronze")
    models._ingots(m, 0.506, -0.769)
    models._ore_heap(m, -0.554, -0.696, seed=55, radius=0.218)
    p.drum(-0.095, -0.608, 0.01, 0.117, 0.159, "beam", 0.153)
    p.drum(-0.095, -0.608, 0.167, 0.121, 0.008, hot)


def farm(p, stage, original):
    """Farms share a single frame for all seasons. Keep workers' positions open."""
    m = p.native
    if p.culture is med:
        import flora

        # The threshing circle, clay hives and team villa sit beside the vines.
        original()
        phase = fields.crop_stage(stage)
        plants = fields.Plants("Arbour")
        cards = flora.Cards("Vines", flora.leaves("vine_leaves", (0.198, 0.333, 0.061), (0.05, 0.106, 0.024)))
        if stage != fields.PIGS:
            for y in (1.257, 0.991):
                for x in (-0.455, 0.341, 1.265):
                    p.post(x, y, 0.048, 0.427, 0.021, "pine")
                p.rod((-0.456, y, 0.438), (1.268, y, 0.438), 0.014, "wood")
                fields.vine_row(plants, cards, p.rng, -0.439, 1.299, y, 0.065, phase, height=0.382)
        fields.vine_row(plants, cards, p.rng, -1.308, -0.593, -0.36, 0.06, phase, height=0.363)
        plants.finish()
        cards.finish()
        p.rail(-0.347, -1.399, 0.04, 0.567, 0, 2, h=0.153, mat="frame")
        p.rail(0.855, -1.399, 0.04, 0.494, 0, 2, h=0.153, mat="frame")
        p.block(-1.108, -1.382, 0.395, 0.601, 0.046, 0.052, "team")
    elif p.culture is han:
        original()
        # Lined channels alongside the raised mud bund and a short plank bridge.
        for x in (-0.71, 0.71):
            p.block(x, 0.068, 0.102, 1.277, 0.101, 0.014, "glaze")
            for s in (-1, 1):
                p.rod((x - 0.64, 0.068 + s * 0.056, 0.123), (x + 0.64, 0.068 + s * 0.056, 0.123), 0.018, "reed")
        p.block(0, 0.74, 0.105, 0.092, 1.32, 0.013, "glaze")
        for j in range(5):
            p.block(-0.569 + 0.082 * j, 0.071, 0.133, 0.074, 0.356, 0.038, "wood")
        p.rail(0.233, -1.396, 0.053, 1.189, 0, 5, h=0.173, mat="wood")
        p.block(-1.038, -1.088, 0.361, 0.633, 0.045, 0.06, "team")
    else:
        # Recess the open gate into the lot. The same woven hurdle wraps the whole field.
        p.pad()
        p.block(0, 0, 0, 2.9, 2.9, 0.04, m["soil"])
        soil = fields.soil_material("field_soil", (0.25, 0.18, 0.11), (0.13, 0.09, 0.055))
        if stage == fields.PIGS:
            fields.pig_pen(-1.38, 1.38, -1.34, 1.36, seed=11, clear=(north._STEADING_PLOT,))
        else:
            north._field(stage, 1.5, soil, (north._STEADING_PLOT,))
        for k, (a, b) in enumerate(
            (
                ((-1.442, -0.586), (-1.442, 1.44)),
                ((-1.442, 1.44), (1.44, 1.44)),
                ((1.44, 1.44), (1.44, -1.44)),
                ((1.44, -1.44), (0.236, -1.44)),
                ((-0.665, -1.44), (-0.279, -1.44)),
                ((-0.279, -1.44), (-0.168, -1.065)),
            )
        ):
            north.hurdle(m, a, b, h=0.197, seed=k)
        north.roundhouse(
            m,
            -1.015,
            -1.013,
            0.316,
            0.363,
            0.492,
            door_a=-2.33,
            seed=18,
            porch=False,
            overhang=0.129,
            mat=p.mat["reed"],
            door_w=0.221,
        )
        p.drum(-1.015, -1.013, 0.236, 0.334, 0.047, "team")
        p.post(0.236, -1.435, 0.031, 0.731, 0.028, "pine")
        p.block(0.236, -1.253, 0.503, 0.032, 0.336, 0.229, "team")
        north.basket(m, -0.496, -1.194, 0.111, 0.124, m["wheat"], z=0.047)
        north.quern(m, -1.235, -0.51)
    # Distinct grain silhouette after cutting. Keep the field centre knee-high.
    if stage == "harvested":
        for x, y, s in ((0.934, -1.132, 1), (1.158, -1.163, 1.12), (1.193, -0.928, 1.05)):
            sheaves(p, x, y, 0.074, s)
    elif stage != fields.PIGS:
        # A tied straw field guardian at the corner, its sleeves in the owner's colours.
        x, y = 1.205, 1.194
        p.post(x, y, 0.022, 0.675, 0.019, "wood")
        p.rod((x - 0.224, y + 0.127, 0.489), (x + 0.213, y - 0.125, 0.536), 0.034, "team")
        p.drum(x, y, 0.291, 0.125, 0.247, "team", 0.083, 9)
        p.drum(x, y, 0.531, 0.074, 0.107, "straw", 0.081, 9)
        p.drum(x, y, 0.636, 0.149, 0.123, "reed", 0.021, 12)


def mine(p):
    """Headframe above the original black adit and the culture's ore washing yard."""
    x, y = -0.026, 0.108
    for s in (-1, 1):
        u = x + s * 0.316
        for t in (-1, 1):
            p.rod((u, y + t * 0.354, 0.031), (u, y + t * 0.044, 1.257), 0.053, "pine")
        p.block(u, y, 1.184, 0.141, 0.241, 0.104, "team")
        p.rod((u, y, 1.204), (u, y - 0.406, 1.041), 0.029, "wood")
    p.block(x, y, 1.259, 0.928, 0.185, 0.1, "pine")
    p.block(x, y - 0.26, 1.295, 0.116, 1.085, 0.123, "wood")
    p.rod((x - 0.43, y - 0.036, 1.445), (x + 0.438, y - 0.036, 1.445), 0.064, "beam")
    for k in range(7):
        u = x - 0.148 + 0.043 * k
        p.rod((u, y - 0.036, 1.445), (u + 0.038, y - 0.036, 1.445), 0.088, "canvas")
    p.rod((x, y - 0.051, 1.525), (x, y - 0.724, 1.431), 0.016, "reed")
    p.rod((x, y - 0.724, 1.431), (x, y - 0.724, 0.689), 0.016, "reed")
    for s in (-1, 1):
        p.rod((x, y - 0.724, 0.689), (x + s * 0.136, y - 0.724, 0.519), 0.013, "pine")
    p.drum(x, y - 0.724, 0.327, 0.108, 0.195, "wood", 0.148, 12)
    p.drum(x, y - 0.724, 0.477, 0.149, 0.04, "beam", sides=12)
    for k in range(11):
        a = k * 2.4
        p.block(
            x + 0.085 * cos(a),
            y - 0.724 + 0.078 * sin(a),
            0.516,
            0.06,
            0.046,
            p.rng.uniform(0.017, 0.074),
            "bronze" if p.culture is han else "stone",
            a,
        )
    p.block(x, y - 0.104, 1.182, 0.457, 0.035, 0.149, "team")
    p.block(x, y - 0.128, 1.182, 0.457, 0.022, 0.029, "gilt")
    for i in range(9):
        v = y + 0.34
        p.rod((x - 0.397, v, 0.415 + i * 0.087), (x - 0.199, v, 0.415 + i * 0.087), 0.014, "wood")
    for u in (x - 0.396, x - 0.197):
        p.post(u, y + 0.34, 0.278, 0.919, 0.019, "pine")
    p.rod((x - 0.35, y + 0.34, 1.183), (x - 0.35, y, 1.232), 0.035, "pine")


def aureole(p, x, y, z, r):
    """Openwork gilt sun facing the street, narrow enough to read against sky."""
    c = Vector((x, y, z))
    side = Vector((0.7071, -0.7071, 0))
    normal = Vector((0.7071, 0.7071, 0))
    for radius, mat in ((r, "gilt"), (r * 0.708, "bronze")):
        kit.ring(radius, 0.026, c, p.mat[mat], rot=(pi / 2, 0, -pi / 4), segments=32)
    p.mesh.tube([c - normal * 0.042, c + normal * 0.042], r * 0.346, p.mat["gilt"], sides=18)
    for k in range(16):
        a = k * pi / 8
        ray = (side * cos(a) + Vector((0, 0, sin(a)))) * r
        p.rod(c + ray * 0.718, c + ray * (1.339 if k % 2 else 1.179), 0.025, "gilt", 0.004)
        if not k % 4:
            p.rod(c, c + ray, 0.018, "gilt")


def sanctuary(p):
    """Open tholos. The bronze roof stops at a gilded oculus over the votive fire."""
    p.pad()
    x, y = 0.07, 0.24
    n = 16

    def radial(a, r, h):
        return (x + cos(a) * r, y + sin(a) * r, h)

    def course(z, r0, r1, h, mat, outer=None, inner=None):
        # Wedges have real thickness on the inside of the roof opening.
        for i in range(2 * n):
            p.mesh.loft(
                [
                    [
                        radial(a, r0, z),
                        radial(a, r1, z),
                        radial(a, r1 if outer is None else outer, z + h),
                        radial(a, r0 if inner is None else inner, z + h),
                    ]
                    for a in (i * pi / n, (i + 1) * pi / n)
                ],
                p.colour(mat),
            )

    for k, radius in enumerate((1.232, 1.164, 1.089)):
        p.drum(x, y, k * 0.087, radius, 0.092, "stone" if k == 0 else "ivory", sides=48)
    p.drum(x, y, 0.259, 0.882, 0.028, "glaze", sides=48)
    p.drum(x, y, 0.285, 0.769, 0.018, "cobble", sides=48)
    for k in range(n):
        a = (2 * k + 1) * pi / n
        xx, yy, _ = radial(a, 0.965, 0)
        p.column(xx, yy, 0.26, 1.244, 0.067)
        p.drum(xx, yy, 1.397, 0.075, 0.03, "gilt")
        p.drum(xx, yy, 1.466, 0.124, 0.058, "stone", sides=8)
        p.drum(xx, yy, 0.421, 0.072, 0.041, "terra")
        # A dark soffit between the columns gives the roof a readable underside.
        p.mesh.box(radial(a, 1.083, 1.789), (0.071, 0.123, 0.098), p.mat["ivory"], (0, 0, a))
        p.mesh.box(radial(a, 1.094, 1.657), (0.033, 0.049, 0.095), p.mat["gilt"], (0, 0, a))
        p.rod(radial(a, 1.146, 1.855), radial(a, 0.544, 2.216), 0.023, "gilt")
        p.mesh.box(radial(a, 0.644, 0.304), (0.172, 0.043, 0.019), p.mat["gilt"], (0, 0, a))
    course(1.52, 0.821, 1.101, 0.096, "stone")
    course(1.612, 0.844, 1.082, 0.111, "team")
    course(1.724, 0.81, 1.125, 0.068, "ivory")
    course(1.79, 0.822, 1.178, 0.07, "gilt")
    course(1.85, 1.031, 1.176, 0.351, "jade", outer=0.589, inner=0.496)
    course(2.201, 0.478, 0.616, 0.086, "bronze")
    course(2.287, 0.47, 0.645, 0.038, "gilt")
    for i in range(8):
        a = i * pi / 4
        xx, yy, _ = radial(a, 0.557, 0)
        p.drum(xx, yy, 2.32, 0.041, 0.141, "gilt", 0.009)
    # Stacked bronze bowl with a bright centre under the shaft of daylight.
    p.drum(x, y, 0.307, 0.345, 0.114, "ivory")
    p.drum(x, y, 0.415, 0.206, 0.351, "terra", 0.149)
    p.drum(x, y, 0.758, 0.224, 0.167, "gilt", 0.411)
    p.drum(x, y, 0.906, 0.435, 0.059, "bronze")
    fire = kit.solid_emission("honey flame", (4.8, 1.67, 0.23))
    for i in range(7):
        a = i * 2 * pi / 7
        p.mesh.tube(
            [radial(a, 0.196, 0.952), radial(a, 0.157, 1.085), radial(a + 0.41, 0.117, 1.143 + 0.072 * (i % 3))],
            0.077,
            fire,
            7,
            radius_end=0.001,
        )
    med.steps(p.native, x, -1.39, 0.969, 0.271, n=4, tread=0.119)
    for s in (-1, 1):
        p.tree(x + s * 1.101, 1.094, 1.042, s == 1)
        med.altar(p.native, x + s * 0.841, -1.014, w=0.313, d=0.34, h=0.38)


def temple(p):
    if p.culture is north:
        # Lashings and copper sheet on the steep pyramidal sanctuary.
        x, y = -0.25, 0.2
        for s in (-1, 1):
            for t in (-1, 1):
                p.rod((x + s * 0.954, y + t * 0.954, 0.787), (x, y, 2.505), 0.038, "glaze")
        for z, r, col in ((0.771, 0.937, "pine"), (1.023, 0.812, "glaze"), (1.986, 0.287, "gilt")):
            for s in (-1, 1):
                p.block(x, y + s * r, z, r * 2, 0.046, 0.048, col)
                p.block(x + s * r, y, z, 0.046, r * 2, 0.048, col)
        p.post(x, y, 2.568, 0.561, 0.041, "bronze")
        aureole(p, x, y, 3.049, 0.302)
        for i in range(5):
            u = x - 0.627 + i * 0.314
            p.block(u, -0.548, 0.409, 0.151, 0.026, 0.325, "team")
            p.block(u, -0.565, 0.447, 0.15, 0.018, 0.032, "gilt")
    elif p.culture is med:
        sanctuary(p)
    else:
        # Ridge sun and gilded crossed ends above the timber sanctuary.
        p.post(0.22, 0.7, 2.181, 0.676, 0.043, "beam")
        aureole(p, 0.22, 0.7, 2.836, 0.318)
        for s in (-1, 1):
            a = 0.22 + s * 1.031
            for t in (-1, 1):
                p.rod((a, 0.7 + t * 0.722, 1.061), (a, 0.7 - t * 0.261, 2.454), 0.042, "red")
                p.rod((a, 0.7 - t * 0.189, 2.349), (a, 0.7 - t * 0.296, 2.499), 0.052, "gilt")
        p.block(0.22, -0.038, 1.016, 2.088, 0.068, 0.096, "red")
        for u in (-0.561, -0.286, 0.726, 1.001):
            p.lantern(u, -0.053, 1.039, 0.901)
        p.tree(-1.065, 0.734, 1.315, True)
        p.path(0.182, -0.911, 0.469, 0.903, 2, 4)


def town_center(p):
    m = p.native
    if p.culture is north:
        # The great cone is crowned by an open smoke louvre, a layered reed cap
        # and the clan standard. A paint band runs round the eave.
        x, y = 0.15, 0.25
        for i in range(10):
            a = i * pi / 5
            p.post(x + 0.282 * cos(a), y + 0.282 * sin(a), 2.096, 0.526, 0.034, "pine")
        p.drum(x, y, 2.241, 0.317, 0.11, "glaze", 0.351)
        p.drum(x, y, 2.545, 0.344, 0.099, "team", 0.414)
        north.cone_thatch(m, x, y, 2.646, 0.483, 3.187, mat=p.mat["reed"], seed=22)
        p.flag(x, y, 3.149, 0.827, 0.496, -0.492)
        for i in range(20):
            a, b = i * pi / 10, (i + 1) * pi / 10
            p.rod(
                (x + 1.359 * cos(a), y + 1.359 * sin(a), 0.581),
                (x + 1.359 * cos(b), y + 1.359 * sin(b), 0.581),
                0.033,
                "pine",
            )
            p.rod(
                (x + 1.315 * cos(a), y + 1.315 * sin(a), 0.658),
                (x + 0.306 * cos(a), y + 0.306 * sin(a), 2.213),
                0.014,
                "canvas",
            )
        p.path(0, -1.546, 0.707, 0.833, 3, 4)
        p.tree(-1.48, -0.061, 1.173)
    elif p.culture is med:
        # Burnished tile ridges and a contrasting clerestory. The original
        # basilica uses separate tinted copies for its individual roof tiles.
        import bpy

        for material in bpy.data.materials:
            if material.name.startswith("anc_med_terracotta"):
                for stop in material.node_tree.nodes["Color Ramp"].color_ramp.elements:
                    r, g, b, _ = stop.color
                    stop.color = (r * 0.89, g * 0.48, b * 0.31, 1)
        for u in (-1.85, 1.85):
            p.drum(u, 0.35 if u < 0 else -0.3, 0.015, 0.171, 0.144, "terra", 0.153)
        for v in (-0.283, 0.269):
            p.block(-1.612, 0.982 + v, 1.429, 0.039, 0.143, 0.641, "team")
            p.block(-1.628, 0.982 + v, 1.506, 0.032, 0.152, 0.046, "gilt")
        # The clerestory catches the light between the two roof levels.
        p.block(-0.2, 0.587, 2.135, 2.626, 0.048, 0.085, "team")
        for i in range(8):
            x = -1.487 + i * 0.368
            p.block(x, 0.582, 1.788, 0.046, 0.071, 0.351, "ivory")
            p.block(x, 0.554, 2.132, 0.069, 0.028, 0.087, "gilt")
        for s in (-1, 1):
            x = -0.1 + 0.835 * s
            p.block(x, -0.234, 0.644, 0.214, 0.019, 0.499, "team")
            p.block(x, -0.249, 0.673, 0.213, 0.022, 0.046, "gilt")
        for s in (-1, 1):
            for j in range(6):
                p.block(-0.103 + s * 0.477, -1.11 - 0.149 * j, 0.031, 0.067, 0.126, 0.012, "terra")
        p.tree(-1.421, -0.787, 1.134)
        p.flag(-0.085, 0.991, 2.414, 0.881, 0.484, -0.659)
    else:
        # A lantern storey runs above the straight hipped magistrate's hall.
        p.hall(0.22, 0.902, 1.592, 1.563, 0.672, 0.752, 5, 2, "red", "canvas", "paper", False)
        p.canopy(0.22, 0.899, 2.431, 2.098, 1.158, 0.467, grand=True)
        for u in (-0.822, -0.349, 0.794, 1.267):
            p.lantern(u, 0.051, 1.241, 1.172)
        p.path(0, -1.086, 0.643, 1.267, 3, 6)
        p.tree(-0.719, 0.003, 1.096, True)
        for s in (-1, 1):
            p.block(s * 1.362, -1.948, 0.358, 0.911, 0.033, 0.086, "red")


def dockyard(p):
    """An unfurled sail above the moored tender, clear of the hull on the stocks."""
    med_port = p.culture is med
    x, y = (2.351, -0.598) if med_port else (2.399, -0.58)
    p.rod((x, y, 0.057), (x, y, 1.626), 0.036, "pine", 0.019)
    p.post(x, y, 1.548, 0.106, 0.03, "gilt")
    for sign in (-1, 1):
        p.rod((x, y, 1.462), (x + sign * 0.443, y, 0.194), 0.009, "reed")

    def cloth(u, v):
        # Tapered flax, a canted lateen yard or a stepped battened sail.
        if med_port:
            a = -0.427 + u * (0.934 - 0.826 * v)
            z = 0.347 + v * (1.016 - 0.047 * u) + u * 0.085
        elif p.culture is han:
            a = -0.216 + u * (0.713 - 0.119 * v) - v * 0.05
            z = 0.346 + v * 0.881 + (0.039 + 0.173 * v) * u
        else:
            a = (u - 0.5) * (0.773 + 0.189 * v)
            z = 0.478 + v * 0.845 - 0.136 * sin(pi * u) * (1 - v)
        billow = 0.162 * sin(pi * u) * sin(pi * v) + 0.058 * sin(pi * v)
        return Vector((x + a, y - 0.036 - billow + 0.123 * a, z))

    for i in range(10):
        for j in range(8):
            col = "team" if i in (1, 8) or j == 0 else "reed" if p.culture is han else "sail"
            face = [cloth((i + u) / 10, (j + v) / 8) for u, v in ((0, 0), (1, 0), (1, 1), (0, 1))]
            p.mesh.hexa([a + Vector((0, t, 0)) for t in (0, 0.012) for a in face], p.mat[col])
    for i in (0, 2, 4, 6, 8) if p.culture is han else (0, 8):
        p.mesh.tube([cloth(j / 10, i / 8) for j in range(11)], 0.016, p.mat["pine"])
    for u in (0, 1):
        p.rod(cloth(u, 1), (x, y, 1.509), 0.011, "reed")
        p.rod(cloth(u, 0), (x + (u - 0.5) * 0.755, y, 0.165), 0.009, "wood")
    if p.culture is north:
        models._jib_crane(p.native, 1.218, -0.128, h=1.453, post="oak")
        p.block(-0.797, -0.125, 0.532, 1.106, 0.048, 0.123, "team")
    elif med_port:
        p.block(0.021, -0.433, 0.827, 2.769, 0.031, 0.051, "gilt")
        for i in range(6):
            u = -1.004 + 0.429 * i
            p.block(u, -0.422, 0.619, 0.175, 0.018, 0.21, "team")
            p.block(u, -0.437, 0.641, 0.175, 0.023, 0.024, "gilt")
    else:
        for u in (-1.213, -0.786, -0.359):
            p.lantern(u, -0.133, 0.912, 1.068)
        p.block(-0.795, -0.111, 0.817, 1.145, 0.056, 0.087, "team")


def market(p):
    """Large striped textile shades, suspended wares and dyed bolts of cloth."""
    if p.culture is north:
        x, y, w, z = 0.542, 0.173, 1.344, 0.709
        p.tree(-1.134, 1.174, 0.902)
    elif p.culture is med:
        x, y, w, z = 0.053, 1.372, 2.381, 1.713
        # Shade high over the stalls, behind the domed fountain pavilion.
        for u in (x - w / 2, x + w / 2):
            p.post(u, y, 0.023, z, 0.033, "pine")
        p.drum(-0.301, -0.15, 1.591, 0.072, 0.094, "gilt", 0.045, 12)
        p.flag(-0.301, -0.15, 1.646, 0.682, 0.321, -0.904)
    else:
        x, y, w, z = -0.915, -0.443, 0.823, 0.968
        for u in (x - w / 2, x + w / 2):
            p.post(u, y, 0.024, z, 0.034, "red")
        for u in (-0.712, -0.247, 0.295, 0.799):
            p.lantern(u, 0.718, 0.729, 0.829)
        p.block(-0.151, -1.436, 0.807, 0.879, 0.16, 0.046, "red")
    depth = 0.732 if p.culture is med else 0.538
    for u in (x - w / 2, x + w / 2):
        p.post(u, y - depth, 0.018, z - 0.095, 0.024, "pine")
        p.post(u, y - depth, z - 0.136, 0.078, 0.036, "gilt")
    models._sheet(
        ((x - w / 2, y - depth, z - 0.142), (x + w / 2, y - depth, z - 0.142), (x - w / 2, y, z), (x + w / 2, y, z)),
        [p.mat["team"], p.mat["sail"], p.mat["accent"], p.mat["sail"]],
        sag=0.077,
        nu=round(w / 0.167),
        nv=6,
        valance=0.09,
    )
    if p.culture is med:
        # Deep counters at the near corner are already dressed with fruit.
        x, y = 0.092, -1.345
    else:
        y -= depth - 0.044
    p.block(x, y, 0.021, 0.601, 0.193, 0.228, "wood")
    for i, col in enumerate(("terra", "ivory", "team", "jade", "ochre")):
        dx = x + (i - 2) * 0.111
        p.rod((dx, y - 0.167, 0.303), (dx, y + 0.122, 0.303), 0.059, col)
        p.rod((dx, y - 0.178, 0.303), (dx, y - 0.156, 0.303), 0.021, "pine")


def lumber_camp(p):
    """A high stack of unhewn trunks, bark and pale growth rings facing west."""
    m = p.native
    # Carry each culture's native roof onto a new, open rack at the edge of a clearing.
    p.pad()
    for x in (-0.288, 0.754):
        for y in (0.144, 0.729):
            p.column(x, y, 0.012, 0.617, 0.048)
    p.canopy(0.241, 0.445, 0.745, 1.407, 0.946, 0.386)
    for j in range(4):
        for i in range(5 - j):
            y, z = 0.105 + (i + 0.5 * j) * 0.165, 0.106 + j * 0.146
            x = -0.629 - p.rng.random() * 0.193
            p.rod((x, y, z), (0.803 + 0.119 * p.rng.random(), y, z + 0.013), 0.084, m["bark"], 0.076)
            for k, col in enumerate(("canvas", "wood", "reed")):
                p.rod((x + 0.003, y, z), (x - 0.008 - k * 0.003, y, z), 0.071 - 0.021 * k, col)
    for u in (-0.581, 0.364):
        for v in (-0.022, 0.91):
            p.post(u, v, 0.013, 0.54, 0.034, "pine")
    p.flag(0.808, -0.039, 0, 1.239, 0.296, -1.296)
    models._chopping_block(m, -0.481, -0.599)
    models._wood_chips(m, -0.488, -0.527, seed=46, n=22)
    p.rod((-0.862, -0.275, 0.109), (-0.071, -0.476, 0.103), 0.112, m["bark"], 0.097)
    p.rod((-0.88, -0.272, 0.109), (-0.852, -0.277, 0.109), 0.098, "canvas")
    if p.culture is han:
        for i in range(9):
            a = 0.064 * i + 0.233
            p.rod((a, -0.798, 0.031), (a + 0.135, -0.203, 0.584), 0.033, m["bamboo"])
        p.rod((0.208, -0.288, 0.472), (0.938, -0.288, 0.472), 0.032, "pine")
        for u in (0.279, 0.836):
            p.post(u, -0.288, 0, 0.489, 0.036, "wood")
    elif p.culture is med:
        med.pit_saw(m, 0.421, -0.521, rot=0.183)
    else:
        models._sawhorse(m, 0.474, -0.574)
        north.log_pile(m, -0.053, -0.808, 0.413, rows=(2, 1), r=0.068)


def siege_factory(p):
    """A tall, open timber loft and loading tackle over the assembly bay."""
    x, y = -0.358, 0.807
    if p.culture is han:
        models._crane(p.native, 1.171, 0.603, h=1.817, reach=1.179, rot=-1.716)
    # The centre of the old workshop roof passes through the open loft.
    floor = {north: 1.295, med: 1.068, han: 1.413}[p.culture]
    for u in (-0.504, 0.504):
        for v in (-0.266, 0.266):
            p.block(x + u, y + v, floor - 0.273, 0.081, 0.085, 0.634, "frame")
    p.block(x, y, floor + 0.117, 1.196, 0.678, 0.119, "beam")
    p.block(x, y, floor + 0.244, 1.159, 0.631, 0.137, "team")
    p.canopy(x, y, floor + 0.483, 1.455, 0.907, 0.269)
    for i in range(8):
        p.block(x - 0.528 + i * 0.151, y - 0.333, floor + 0.212, 0.034, 0.061, 0.192, "frame")
    p.path(0.695, -0.23, 0.432, 1.129, 3, 7)
    for i in range(43):
        p.block(
            p.rng.uniform(-1.254, 1.242),
            p.rng.uniform(-1.287, 0.172),
            0.012,
            0.074,
            0.019,
            0.014,
            "reed",
            p.rng.random() * pi,
        )


# Dispatch only exact Antiquity names. Other looks retain their own builders.
NEW_LOTS = (university, library, barracks, stable, granary, lumber_mill, smelter, lumber_camp)
HERITAGE_LOTS = (mine, temple, town_center, market, dockyard, siege_factory)
BUILDERS = {
    fn.__name__ + suffix + "_ancient": (fn, culture)
    for suffix, culture in CULTURES.items()
    for fn in (*NEW_LOTS, *HERITAGE_LOTS)
}
FARMS = {
    ("farm" if stage == "ripe" else "farm_" + stage) + suffix + "_ancient": (stage, culture)
    for suffix, culture in CULTURES.items()
    for stage in (*fields.STAGES, fields.PIGS)
}
PORTRAIT_FRAMING = {
    kind + suffix + "_ancient": ((0, 0, aim), width)
    for suffix in CULTURES
    for kind, aim, width in (
        ("library", 1.155, 4.53),
        ("market", 0.8, 4.52),
        ("temple", 1.24, 4.67),
        ("university", 0.90, 4.64),
        ("mine", 0.625, 2.593),
        ("lumber_mill", 0.573, 2.843),
        ("granary", 0.631, 2.665),
        ("smelter", 0.694, 2.764),
        ("lumber_camp", 0.554, 2.643),
        ("siege_factory", 0.947, 4.264),
        ("farm", 0.31, 4.436),
        ("stable", 0.68, 4.45),
    )
}
# Leave air around the cantilevered roofs at the west edge of the yards.
PORTRAIT_FRAMING["siege_factory_ancient"] = ((-0.044, 0.044, 0.947), 4.48)
PORTRAIT_FRAMING["siege_factory_asian_ancient"] = ((-0.078, 0.078, 0.947), 4.62)
PORTRAIT_FRAMING["temple_mediterranean_ancient"] = ((0, 0, 0.91), 4.47)
PORTRAIT_FRAMING["university_asian_ancient"] = ((0, 0, 0.76), 4.64)
PORTRAIT_FRAMING.update({"dockyard" + suffix + "_ancient": ((0.63, 0.05, 0.64), 5.8) for suffix in CULTURES})


def build(name, original):
    if name in FARMS:
        stage, culture = FARMS[name]
        p = Court(culture, 96, 1.5)
        farm(p, stage, original)
        kind = "farm"
    elif name in BUILDERS:
        fn, culture = BUILDERS[name]
        kind = fn.__name__
        if fn in HERITAGE_LOTS and not (fn is temple and culture is med):
            original()
        half = 1 if fn in (mine, granary, lumber_camp, lumber_mill, smelter) else 2 if fn is town_center else 1.5
        p = Court(culture, sum(map(ord, name)), half)
        fn(p)
    else:
        return original()
    p.finish(kind)
