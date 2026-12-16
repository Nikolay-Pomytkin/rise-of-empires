"""Ground outside the drill courts, workshops and keeps. The street starts at the lot line."""

from math import atan2, cos, hypot, pi, sin, tau
from random import Random

import kit


class _Yard:
    def __init__(self, p, kind, era, culture):
        self.p = p
        self.rng = Random(f"{kind}:{era}:{culture}")
        self.stone = kit.variants(p.mat["cobble"], 0.16)
        self.dry = culture == "mediterranean"
        leaf = (0.26, 0.25, 0.062) if self.dry else (0.132, 0.225, 0.048)
        tip = (0.55, 0.411, 0.117) if self.dry else (0.32, 0.42, 0.079)
        self.grass = [
            kit.paint("yard_root", tuple(c * 0.54 for c in leaf)),
            kit.paint("yard_leaf", leaf),
            kit.paint("yard_tip", tip),
        ]

    def course(self, a, b, count, width, height, materials=None):
        """A row between two endpoints. Rotate the joints with the face of the wall."""
        x, y = a
        dx, dy = (b[0] - x) / count, (b[1] - y) / count
        length, angle = hypot(dx, dy) - 0.008, atan2(dy, dx)
        for i in range(count):
            u = i + 0.5
            mat = self.rng.choice(materials or self.stone)
            self.p.block(x + u * dx, y + u * dy, 0.004, length, width, height, mat, angle)

    def verge(self, a, b, height=0.155):
        """Broken clumps of folded grass with stones exposed between the roots."""
        mesh = kit.MeshBuilder("Roadside")
        rand, pick = self.rng.uniform, self.rng.choice
        dx, dy = b[0] - a[0], b[1] - a[1]
        count = max(2, round(hypot(dx, dy) / 0.127))
        for i in range(count):
            u = (i + rand(0.09, 0.91)) / count
            x, y = a[0] + u * dx + rand(-0.016, 0.016), a[1] + u * dy + rand(-0.016, 0.016)
            size = rand(0.52, 1) * (0.72 + 0.28 * sin(pi * u))
            for j in range(3):
                cx, cy = x + rand(-0.034, 0.034), y + rand(-0.032, 0.032)
                r = size * (0.082 if j == 0 else rand(0.027, 0.062))
                pts = [(r * cos(k * tau / 6), r * sin(k * tau / 6) * rand(0.63, 0.93)) for k in range(6)]
                mesh.loft(
                    [
                        [(cx + s * lx, cy + s * ly, 0.008 + h * r) for lx, ly in pts]
                        for s, h in ((1, 0), (0.89, 0.38), (0.44, 0.64))
                    ],
                    self.grass[0] if j == 0 else pick(self.stone),
                )
            for j in range(11):
                angle = j * 2.4 + rand(-0.21, 0.21)
                vx, vy = cos(angle), sin(angle)
                h = height * size * rand(0.57, 1.12)
                reach = size * rand(0.039, 0.091)
                rings = []
                for t, rise, width in ((0.06, 0, 0.009), (0.5, 0.74, 0.017), (1, 1 if j % 3 else 0.52, 0.001)):
                    bx, by, z = x + vx * reach * t, y + vy * reach * t, 0.024 + h * rise
                    rings.append(
                        [
                            (bx - vy * width, by + vx * width, z),
                            (bx, by, z - width * 0.42),
                            (bx + vy * width, by - vx * width, z),
                        ]
                    )
                mesh.loft(rings, pick(self.grass if j % 4 == 0 else self.grass[:2]))
        mesh.finish()

    def wear(self, x, y, rx, ry, rut=False):
        if rut:
            mat = kit.paint("cart_rut", (0.156, 0.087, 0.039), (0.088, 0.051, 0.026), scale=21)
        else:
            tone = (0.59, 0.397, 0.196) if self.dry else (0.501, 0.319, 0.146)
            mat = kit.paint("packed_lane", tone, tuple(c * 0.61 for c in tone), scale=11)
        pad = kit.fading_pad(
            rx, ry, mat, fade=rx * 0.69, opacity=0.76, round_=True, z=0.015 if rut else 0.011, name="wear"
        )
        pad.location.x, pad.location.y = x, y


def barracks(p, era, culture):
    yard = _Yard(p, "barracks", era, culture)
    if era == "modern":
        # The marked square and drive already meet the street. Curb only the strip
        # under the fence, with a walk from the drive to the barrack doors.
        yard.course((-0.13, -1.434), (1.39, -1.434), 5, 0.088, 0.052, ["concrete"])
        yard.course((-1.244, -0.14), (-0.199, -0.14), 4, 0.21, 0.019)
        yard.course((-1.265, 0.041), (-1.265, 1.324), 4, 0.089, 0.047, ["concrete"])
        yard.verge((-1.357, 0.08), (-1.357, 1.32), 0.136)
        yard.verge((1.13, 1.263), (1.328, 1.263), 0.113)
    elif era == "industrial":
        # The gate lamps flank the central path. Keep its stone edging flush
        # with the drill ground and break the side course for the western stair.
        for s in (-1, 1):
            yard.course((s * 0.235, -1.34), (s * 0.235, -0.52), 4, 0.044, 0.025, ["stone"])
            yard.course((s * 1.44, -0.143), (s * 1.44, 0.464), 3, 0.11, 0.087)
            yard.course((s * 1.44, 0.848), (s * 1.44, 1.201), 2, 0.11, 0.087)
            yard.verge((s * 1.253, -0.085), (s * 0.676, -0.085), 0.127)
        yard.verge((-1.308, -0.943), (-1.308, -0.493), 0.103)
    else:
        # The muster drum leaves an aisle beside the tents. The other medieval
        # camps have a much wider drill square, already paved in small stones.
        aisle = era == "ancient" or culture == "asian"
        gate = -0.112 if aisle else 0.313
        yard.wear(gate, -0.624, 0.424 if aisle else 0.686, 0.872)
        yard.verge((-1.341, -1.36), (-0.549, -1.36), 0.194)
        yard.verge((-1.358, -1.153), (-1.358, -0.304))
        yard.verge((-1.358, 0.129), (-1.358, 1.229), 0.207)
        yard.verge((0.56 if aisle else 0.946, -1.359), (1.312, -1.359), 0.134)
        yard.verge((1.28, 0.332), (1.28, 1.168))
        # A few carried-out chips in the strip beyond the last paving course.
        for _ in range(22):
            x = gate + yard.rng.uniform(-0.376, 0.376)
            p.block(
                x,
                yard.rng.uniform(-1.433, -1.362),
                0.016,
                yard.rng.uniform(0.025, 0.069),
                0.026,
                0.012,
                yard.rng.choice(yard.stone),
                yard.rng.random() * pi,
            )


def siege_factory(p, era, culture):
    yard = _Yard(p, "siege_factory", era, culture)
    if era == "modern":
        # Expansion joints and faded yellow margins lead to the shutter at x=0.38.
        for i in range(5):
            yard.course((-0.007, -0.169 - i * 0.293), (0.767, -0.169 - i * 0.293), 2, 0.286, 0.015)
        for x in (0.027, 0.733):
            p.block(x, -0.76, 0.02, 0.031, 1.402, 0.004, "ochre")
        yard.course((-1.44, -1.44), (-1.44, -0.12), 4, 0.104, 0.066, ["concrete"])
        yard.verge((-1.33, -0.886), (-1.33, -0.478), 0.083)
    elif era == "industrial":
        # Continue the existing bay paving through the cinder yard.
        for i in range(6):
            yard.course((-0.848, -0.60 - i * 0.162), (-0.122, -0.60 - i * 0.162), 3 + i % 2, 0.155, 0.021)
        yard.course((-1.44, -1.406), (-1.44, 0.225), 6, 0.104, 0.085)
        yard.course((0.104, -1.425), (1.417, -1.425), 5, 0.115, 0.055)
        yard.verge((-1.276, -0.879), (-1.276, -0.41), 0.117)
        yard.verge((0.463, -1.312), (1.06, -1.312), 0.085)
    else:
        # Skids across the soft road lip. The ancient workshops leave their
        # loading gap on the right, the medieval timber yard on the left.
        x = -0.376 if era == "medieval" else {"asian": 0.365, "mediterranean": 0.165, "european": 0.367}[culture]
        yard.wear(x, -0.727, 0.464, 0.769)
        for s in (-1, 1):
            yard.wear(x + s * 0.204, -0.65, 0.076, 0.656, True)
        timber = kit.variants(p.mat["wood"], 0.24)
        for i in range(3):
            y = -1.426 + i * 0.098
            p.block(
                x, y, 0.012, yard.rng.uniform(0.77, 0.865), 0.088, 0.031, yard.rng.choice(timber), 0.008 * (-1) ** i
            )
            for s in (-1, 1):
                p.post(x + s * 0.32, y, 0.042, 0.009, 0.017, "ink")
            for s in (-1, 1):
                for _ in range(7):
                    u = x + s * yard.rng.uniform(0.426, 0.65)
                    p.block(
                        u,
                        y + yard.rng.uniform(-0.017, 0.18),
                        0.018,
                        yard.rng.uniform(0.05, 0.111),
                        0.023,
                        0.016,
                        yard.rng.choice(("wood", "straw")),
                        yard.rng.uniform(-1.21, 1.21),
                    )
        yard.verge((-1.33, -1.351), (x - 0.515, -1.351), 0.129)
        yard.verge((x + 0.517, -1.351), (1.307, -1.351), 0.107)
        yard.verge((-1.354, -1.217), (-1.354, -0.415), 0.15)
        yard.verge((1.347, -0.816), (1.347, 0.121), 0.142)


def castle(p, era, culture):
    yard = _Yard(p, "castle", era, culture)
    if era == "modern":
        # Chamfered concrete plinth. Leave space for the booth and drive,
        # whose centreline is offset one tenth of a tile west.
        for s in (-1, 1):
            yard.course((s * 1.786, -1.204), (s * 1.786, 1.208), 7, 0.148, 0.117)
            yard.course((s * 1.778, -1.223), (s * 1.223, -1.778), 3, 0.154, 0.117)
            yard.course((s * 1.215, -1.782), (s * 1.046, -1.782), 1, 0.145, 0.117)
            yard.verge((s * 1.856, -0.783), (s * 1.856, 0.148), 0.101)
            yard.verge((s * 1.783, -1.412), (s * 1.496, -1.711), 0.15)
    elif era == "industrial":
        # The star fort's four outward points leave deep triangular grass
        # pockets in front of the brickwork. Stop at the gate path.
        for s in (-1, 1):
            yard.course((s * 0.518, -1.607), (s * 1.803, -1.945), 6, 0.103, 0.095)
            yard.course((-1.607, s * 0.518), (-1.945, s * 1.803), 6, 0.103, 0.095)
            yard.verge((s * 0.917, -1.841), (s * 1.276, -1.862))
            yard.verge((-1.829, s * 0.854), (-1.858, s * 1.205))
        yard.verge((-1.53, -0.397), (-1.53, 0.357), 0.199)
    else:
        # Dress the feet of the towers to match their actual plans. The
        # European keep has round towers, both other keeps square ones.
        for s in (-1, 1):
            yard.course((s * 0.405, -1.728), (s * 0.986, -1.728), 3, 0.159, 0.142)
            yard.course((s * 1.675, -0.953), (s * 1.675, 0.951), 7, 0.156, 0.149)
            yard.verge((s * 1.839, -0.816), (s * 1.839, 0.049), 0.19)
            yard.verge((s * 1.839, 0.381), (s * 1.839, 0.832))
            yard.verge((s * 0.611, -1.861), (s * 1.051, -1.861), 0.132)
            for t in (-1, 1):
                x, y = s * 1.355, t * 1.351
                if culture == "european":
                    for i in range(16):
                        a = i * tau / 16
                        p.block(
                            x + 0.491 * cos(a),
                            y + 0.491 * sin(a),
                            0.008,
                            0.126,
                            0.167,
                            0.138,
                            yard.rng.choice(yard.stone),
                            a,
                        )
                else:
                    yard.course((s * 0.91, t * 1.801), (s * 1.878, t * 1.801), 4, 0.155, 0.138)
                    yard.course((s * 1.807, t * 0.909), (s * 1.807, t * 1.719), 4, 0.143, 0.138)
        yard.verge((-1.8, -1.805), (-1.634, -1.859), 0.18)
