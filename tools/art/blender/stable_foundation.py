"""Broken banks outside paddocks, giving way to dressed depot aprons."""

from math import cos, sin, tau
from random import Random

import kit


def build(p, era, culture):
    rng = Random(f"stable:{era}:{culture}")
    pick, vary = rng.choice, rng.uniform
    mesh = kit.MeshBuilder("Stable verge")

    def paint(name, rgb):
        return kit.paint("stable_" + name, rgb, tuple(c * 0.33 for c in rgb), scale=16)

    dry = culture == "mediterranean"
    east = culture == "asian"
    grass = (
        paint("moss", (0.198, 0.162, 0.048) if dry else (0.122, 0.159, 0.036)),
        paint("leaf", (0.089, 0.177, 0.067) if east else (0.135, 0.221, 0.038)),
        paint("tip", (0.466, 0.374, 0.097) if dry else (0.278, 0.366, 0.080)),
    )
    stones = (
        paint("flint", (0.175, 0.163, 0.151)),
        paint("granite", (0.255, 0.274, 0.275) if east else (0.318, 0.301, 0.245)),
        paint("limestone", (0.55, 0.45, 0.30) if dry else (0.430, 0.396, 0.312)),
    )

    def hump(x, y, w, d, height, mat):
        # A rough, low dome. The same silhouette makes a clod or a stone.
        outline = []
        for j in range(7):
            a = (j + vary(-0.14, 0.14)) * tau / 7
            r = vary(0.76, 1.05)
            outline.append((w * cos(a) * r, d * sin(a) * r))
        mesh.loft(
            [
                [(x + dx * scale, y + dy * scale, 0.007 + height * rise) for dx, dy in outline]
                for scale, rise in ((1, 0), (0.84, 0.65), (0.415, 1))
            ],
            mat,
        )

    def tuft(x, y, size):
        # Broad folded leaves arch over the clumps. A few fine shoots stand upright.
        for j in range(8):
            a = j * 2.4 + vary(-0.28, 0.28)
            dx, dy = cos(a), sin(a)
            blade = j % 3 == 0
            height = size * vary(0.55, 1.16)
            reach = size * vary(0.25, 0.67)
            width = size * (0.062 if blade else 0.135)
            rings = []
            for t, lift, span in ((0, 0, 0.28), (0.45, 0.72, 1), (1, 1.12 if blade else 0.51, 0.038)):
                cx, cy = x + dx * reach * t, y + dy * reach * t
                z, r = 0.021 + height * lift, width * span
                rings.append([(cx - r * dy, cy + r * dx, z), (cx, cy, z - r * 0.4), (cx + r * dy, cy - r * dx, z)])
            mesh.loft(rings, pick(grass[1:] if blade else grass))

    def bank(side, start, end, height, offset=1.405):
        def at(t, outward):
            if side == "south":
                return t, -outward
            return (-outward if side == "west" else outward), t

        # Offset the turf and fieldstones independently so gaps remain along the rail.
        step = (end - start) / 5
        for i in range(5):
            t = start + (i + 0.5) * step
            s = 1 - abs(i - 2) * 0.21
            edge = offset + vary(-0.041, 0.012)
            w, d = step * 0.88, 0.129 * s
            if side != "south":
                w, d = d, w
            hump(*at(t, edge), w, d, 0.055 * s, grass[0])
            for _ in range(3):
                x, y = at(t + vary(-0.3, 0.3) * step, edge + vary(-0.045, 0.018))
                tuft(x, y, height * s * vary(0.47, 1.0))
            for j in range(3):
                x, y = at(t + vary(-0.47, 0.47) * step, edge + vary(0.024, 0.072))
                r = vary(0.058, 0.09) if j == 0 and i % 2 == 0 else vary(0.016, 0.04)
                hump(x, y, r, r * 0.82, r * (0.42 if east else 0.73), pick(stones))

    if era == "modern":
        # Drain at the apron edge, concrete returns under the drums and
        # against the shed. Keep both the inspection ramp and side door clear.
        for x in (-1.289, -0.876, -0.463):
            p.block(x, -1.441, 0.007, 0.407, 0.113, 0.067, "concrete")
        p.block(-1.443, 1.04, 0.005, 0.116, 0.62, 0.071, "concrete")
        p.block(0.577, -1.428, 0.014, 1.42, 0.105, 0.009, "ink")
        for k in range(33):
            p.block(-0.118 + k * 0.043, -1.428, 0.022, 0.025, 0.109, 0.01, "zinc")
        bank("west", -1.398, -0.748, 0.102, 1.421)
        bank("east", 0.524, 1.31, 0.119)
    elif era == "industrial":
        # Short lengths of granite at the ends of the hitching rail and cart bay.
        # Leave a break for the mounting block and the west carriage entrance.
        for x in (-1.258, -0.862, 0.782, 1.178):
            p.block(x, -1.426, 0.006, 0.388, 0.116, 0.068, "paving")
        bank("south", 0.73, 1.37, 0.126, 1.387)
        bank("west", -1.369, -0.966, 0.136, 1.422)
        bank("west", -0.414, 0.28, 0.155, 1.402)
        bank("east", 0.035, 0.957, 0.18, 1.386)
    else:
        # The rail ends differ slightly between the three paddock models.
        gate = 0.41 if era == "ancient" else (0.368 if east else 0.40)
        soil = paint("trampled", (0.55, 0.357, 0.155) if dry else (0.483, 0.292, 0.134))
        path = kit.fading_pad(0.349, 0.676, soil, fade=0.167, opacity=0.88, round_=True, z=0.011, name="gate wear")
        path.location.x, path.location.y = gate, -0.892
        for _ in range(42):
            x, y = gate + vary(-0.271, 0.271), vary(-1.474, -0.39)
            if rng.random() < 0.6:
                mesh.box((x, y, 0.02), (vary(0.041, 0.106), 0.011, 0.005), p.mat["straw"], (0, 0, vary(-2, 2)))
            else:
                hump(x, y, 0.026, 0.018, 0.018, pick(stones))
        height = 0.168 if dry else 0.239
        bank("south", -1.32, -0.38, height)
        bank("south", -0.248, gate - 0.414, height * 0.64)
        bank("south", gate + 0.395, 1.351, height * 0.86)
        bank("west", -1.302, -0.53, height)
        bank("west", -0.076, 1.213, height * 1.16, 1.35)
        bank("east", -0.006, 1.047, height, 1.344)
    mesh.finish()
