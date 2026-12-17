"""A polytechnic's brass refractor gives way to a radio astronomy institute."""

from math import cos, pi, sin, tau

import kit


def _observatory(p):
    """Copper shutters slide apart along rails parallel to the optical axis."""
    x, y, z = 0.842, 0.905, 2.256
    p.block(x, 1.004, 0.024, 1.032, 0.827, 1.093, "brick")
    p.block(1.021, 0.477, 0.024, 0.674, 0.247, 1.093, "brick")
    p.arch(0.487, 0.577, 0.036, 0.243, 0.889, False, "dark", "stone", 0.029)
    p.block(x, y, 1.112, 1.032, 1.012, 0.79, "brick")
    for side in (False, True):
        for u in (-0.284, 0, 0.284):
            a, b = (x - 0.527, y + u) if side else (x + u, y - 0.517)
            p.arch(a, b, 1.214, 0.178, 0.491, side, "glass" if u else "paper", "stone", 0.033)
        for i in range(5):
            a, b = (x - 0.509, y - 0.48) if side else (x - 0.478, y - 0.495)
            p.block(a, b, 1.19 + i * 0.136, 0.106, 0.114, 0.119, "chalk")
    for bottom, width, h, mat in (
        (1.104, 1.086, 0.085, "stone"),
        (1.806, 1.096, 0.087, "chalk"),
        (1.885, 1.154, 0.074, "lead"),
    ):
        p.block(x, y, bottom, width, width, h, mat)
    p.turned(x, y, 1.948, [(0, 0.508), (0.07, 0.582), (0.236, 0.582)], "bronze", 32)
    for i in range(20):
        a = i * tau / 20
        p.block(x + 0.581 * cos(a), y + 0.581 * sin(a), 2.051, 0.041, 0.085, 0.096, "ink", a)
    for h, r, mat in ((2.013, 0.59, "gilt"), (2.173, 0.625, "lead"), (2.222, 0.638, "gilt")):
        p.post(x, y, h, 0.052, r, mat)

    # Cut the dome along two parallel vertical planes. The dark inner drum
    # remains visible through the slot, behind the pivot of the telescope.
    yaw = pi - 0.233

    def at(u, v, h):
        return x + u * cos(yaw) - v * sin(yaw), y + u * sin(yaw) + v * cos(yaw), z + h

    def rib(a, sign, r):
        return [
            at(r * cos(a) * cos(t), sign * r * sin(a), r * cos(a) * sin(t)) for t in (i * pi / 24 for i in range(25))
        ]

    p.turned(x, y, z, [(0.498 * sin(i * pi / 24), 0.49 * cos(i * pi / 24)) for i in range(12)], "ink", 32)
    for sign in (-1, 1):
        p.mesh.loft([rib(0.318 + i * 0.103, sign, 0.614) for i in range(13)], p.mat["patina"], smooth=True)
        for i in range(5):
            p.mesh.tube(
                rib(0.318 + i * 0.247, sign, 0.62), 0.021 if not i else 0.012, p.mat["gilt" if not i else "bronze"]
            )

    # Segmented drawtube, dew shield, sight and a recessed glass objective.
    def axis(t, h=0):
        return at(t * 0.803, 0, 0.031 + t * 0.596 + h)

    for a, b, r, mat in (
        (0.361, 0.759, 0.134, "lead"),
        (0.699, 1.374, 0.121, "gilt"),
        (0.682, 0.755, 0.161, "copper"),
        (0.894, 0.934, 0.14, "ink"),
        (1.194, 1.233, 0.14, "ink"),
        (1.338, 1.482, 0.164, "bronze"),
        (1.468, 1.51, 0.179, "gilt"),
        (1.504, 1.518, 0.14, "ink"),
        (1.516, 1.527, 0.094, "lens"),
    ):
        p.mesh.tube([axis(a), axis(b)], r, p.mat[mat], sides=20)
    for t in (0.906, 1.205):
        p.rod(axis(t), axis(t, 0.205), 0.019, "ink")
    p.rod(axis(0.816, 0.2), axis(1.259, 0.2), 0.033, "gilt")


def _college(p):
    # The casting hall is one tall volume, lit through three iron fanlights.
    x, y = -0.491, 1.025
    p.block(x, y, 0.021, 1.642, 0.781, 1.429, "brick")
    p.block(x, y, 0.018, 1.698, 0.833, 0.178, "stone")
    p.block(x, y, 0.188, 1.705, 0.853, 0.051, "chalk")
    for i in range(3):
        u = x + (i - 1) * 0.519
        p.arch(u, 0.62, 0.331, 0.354, 0.882, False, "glass" if i == 1 else "paper", "stone", 0.036)
        p.block(u, 0.556, 1.181, 0.067, 0.054, 0.121, "chalk")
    for i in range(4):
        u = x + (i - 1.5) * 0.519
        p.block(u, 0.61, 0.241, 0.087, 0.129, 1.102, "brick")
        p.block(u, 0.598, 0.249, 0.121, 0.155, 0.114, "stone")
        p.block(u, 0.598, 1.243, 0.129, 0.155, 0.079, "chalk")
    p.arch(-1.331, y, 0.309, 0.462, 0.876, True, "glass", "chalk", 0.067)
    for s in (-1, 1):
        p.block(-1.344, y + 0.341 * s, 0.216, 0.108, 0.087, 1.123, "brick")
        p.post(-1.415, y + 0.341 * s, 0.897, 0.134, 0.044, "lit")
    p.stripe(x, y, 1.319, 1.726, 0.874, 0.076)
    p.block(x, y, 1.412, 1.778, 0.915, 0.066, "chalk")
    p.cover(x, y, 1.493, 1.831, 1.004, 0.378, hip=True)
    p.block(-1.054, 1.311, 1.447, 0.19, 0.182, 0.572, "brick")
    p.block(-1.054, 1.311, 2.006, 0.233, 0.217, 0.061, "chalk")
    for u in (-1.108, -1):
        p.post(u, 1.311, 2.064, 0.096, 0.041, "tile")

    # A shorter colonnade carries the instrument terrace.
    p.terrace(1.042, -0.429, 0.012, 0.749, 1.713, 0.118)
    p.walk(1.042, -0.429, 0.129, 0.735, 1.683, 0.94, 3, side=True)
    p.block(1.042, -0.429, 1.15, 0.844, 1.772, 0.072, "stone")
    for u in (-0.936, 0.106):
        p.post(0.786, u, 0.848, 0.138, 0.058, "lit")
        p.post(0.786, u, 0.978, 0.052, 0.079, "lead")
    p.rail(0.697, -1.242, 1.218, 0, 1.624, 8, 0.181, "lead")
    p.rail(0.697, -1.242, 1.218, 0.684, 0, 4, 0.181, "lead")
    p.rail(1.381, -1.242, 1.218, 0, 1.624, 8, 0.181, "lead")
    p.flag(1.197, -1.084, 1.218, 1.145, 0.439, -1.065)
    _observatory(p)


def _dish(p):
    """A white reflector on a fork mount with the receiver at the focus."""
    x, y, z = 0.805, 0.95, 2.527
    p.post(x, y, 1.892, 0.092, 0.363, "lead")
    p.rod((x, y, 1.979), (x, y, 2.401), 0.242, "ivory", 0.144)
    p.post(x, y, 2.32, 0.137, 0.184, "lead")
    for s in (-1, 1):
        p.rod((x, y, 2.215), (x + s * 0.342, y + s * 0.084, 2.565), 0.062, "ink")

    def at(u, v, h):
        return x + 0.97 * u - 0.146 * v + 0.194 * h, y + 0.243 * u + 0.582 * v - 0.776 * h, z + 0.8 * v + 0.6 * h

    def point(a, r, dz=0):
        return at(r * cos(a), r * sin(a), r * r / 2.56 + dz)

    # Radial ribs wrap around the underside. Thin inlaid seams separate
    # panels on the inside without casting heavy shadows on the bowl.
    for i in range(16):
        a = tau * i / 16
        p.mesh.tube([point(a, 0.116 * j, -0.061) for j in range(1, 7)], 0.024, p.mat["slate"])
        p.mesh.tube([point(a, 0.116 * j, 0.001) for j in range(1, 7)], 0.006, p.mat["stone"])
    p.mesh.loft(
        [
            [point(tau * i / 48, r, h) for i in range(48)]
            for h in (0, -0.052)
            for r in ((0.052, 0.201, 0.363, 0.531, 0.703) if h == 0 else (0.703, 0.531, 0.363, 0.201, 0.052))
        ],
        p.mat["porcelain"],
        smooth=True,
    )
    p.mesh.tube([point(tau * i / 48, 0.703) for i in range(49)], 0.024, p.mat["chalk"])
    p.rod(at(0, 0, -0.137), at(0, 0, 0.028), 0.128, "lead")
    for i in range(3):
        p.rod(point(tau * i / 3 + 0.227, 0.649), at(0, 0, 0.611), 0.02, "lead")
    p.rod(at(0, 0, 0.558), at(0, 0, 0.705), 0.08, "copper")
    p.rod(at(0, 0, 0.681), at(0, 0, 0.746), 0.095, "ochre")


def _institute(p):
    # A suspended, raked lecture theatre rises towards the west entrance.
    p.block(-0.314, 1.255, 0.027, 1.712, 0.293, 1.408, "wood")
    p.block(-0.314, 1.045, 0.021, 1.918, 0.781, 0.103, "stone")
    for i in range(5):
        x = -1.166 + i * 0.427
        p.block(x, 1.086, 0.126, 0.399, 0.065, 0.844, "lens" if i % 2 else "glass")
        p.block(x, 0.671, 0.112, 0.08, 0.092, 0.991 - i * 0.089, "lead")
        p.rod((x, 0.671, 0.531), (x - 0.158, 0.671, 1.069 - i * 0.089), 0.034, "lead")
    for lower, upper, mat in (
        (0, 0.131, "porcelain"),
        (0.13, 0.202, "team"),
        (0.201, 0.864, "lead"),
        (0.86, 1.041, "porcelain"),
    ):
        y0, y1 = (0.594, 1.4) if mat == "lead" else (0.496, 1.468)
        p.mesh.hexa(
            [
                (x, y, 0.793 - 0.18 * x + h)
                for h in (lower, upper)
                for x, y in ((-1.409, y0), (0.559, y0), (0.559, y1), (-1.409, y1))
            ],
            p.mat[mat],
        )
    for i in range(8):
        x = -1.278 + i * 0.242
        p.mesh.box(
            (x, 0.581, 1.323 - 0.18 * x),
            (0.214, 0.047, 0.697),
            p.mat["glass" if i in (2, 5) else "lens"],
            rot=(0, 0.178, 0),
        )
        p.block(x - 0.109, 0.534, 0.968 - 0.18 * x, 0.048, 0.106, 0.737, "wood", 0.146)
    for i in range(7):
        y = 0.611 + 0.126 * i
        p.block(-1.42, y, 1.243, 0.045, 0.121, 0.671, "glass" if i in (2, 3) else "lens")
        p.block(-1.471, y, 1.232, 0.15, 0.034, 0.694, "sap", 0.271)
    # A dark strip of solar panels is flush with the rising white roof.
    for i in range(6):
        x = -1.14 + 0.243 * i
        p.mesh.box((x, 0.953, 1.854 - 0.18 * x), (0.228, 0.664, 0.036), p.mat["lens"], rot=(0, 0.178, 0))
        for y in (0.851, 1.062):
            p.rod((x - 0.112, y, 1.894 - 0.18 * x), (x + 0.112, y, 1.854 - 0.18 * x), 0.006, "slate")

    p.block(0.887, 0.994, 0.02, 1.037, 0.836, 1.794, "lead")
    for i in range(5):
        x = 0.466 + i * 0.199
        for z in (0.108, 0.963):
            p.block(x, 0.562, z, 0.178, 0.041, 0.739, "glass" if i == 1 else "lens")
    p.block(0.875, 0.991, 0.878, 1.126, 0.943, 0.08, "chalk")
    p.block(0.875, 0.975, 1.75, 1.129, 1.003, 0.155, "porcelain")
    p.rail(0.358, 0.503, 1.9, 0.978, 0, 6, 0.154, "ink")
    _dish(p)

    # A short lab with a shaded, glazed end facing the street.
    p.block(1.043, -0.36, 0.016, 0.718, 1.88, 0.871, "lead")
    for i in range(6):
        y = -1.147 + i * 0.27
        p.block(0.677, y, 0.109, 0.052, 0.245, 0.761, "glass" if i == 2 else "lens")
        p.block(0.625, y - 0.12, 0.042, 0.08, 0.039, 0.862, "wood")
    for i in range(3):
        p.block(0.807 + i * 0.235, -1.311, 0.092, 0.21, 0.067, 0.761, "glass" if i == 1 else "lens")
    p.block(1.043, -0.362, 0.873, 0.825, 2.033, 0.081, "team")
    p.block(1.043, -0.363, 0.953, 0.892, 2.104, 0.123, "porcelain")
    for i in range(4):
        p.block(1.043, -1.373, 0.565 + 0.088 * i, 0.741, 0.117, 0.037, "sap")
    p.block(1.042, -0.461, 1.074, 0.587, 1.508, 0.109, "stone")
    p.tree(1.033, -0.275, 0.752, base=1.177)
    for i in range(55):
        x, y = p.rng.uniform(0.812, 1.261), p.rng.uniform(-1.131, 0.209)
        h = 1.22 + p.rng.uniform(0, 0.148)
        p.rod(
            (x, y, 1.178),
            (x + 0.06 * cos(i * 2.4), y + 0.052 * sin(i * 2.4), h),
            0.066,
            "jade" if i % 4 == 1 else "grass",
            0.023,
        )
        if i % 3 == 1:
            p.post(x, y, h - 0.024, 0.058, 0.031, "wheat" if i % 2 else "tile")
    p.flag(1.198, -1.074, 1.149, 1.254, 0.431, -1.021)


def build(p, modern: bool):
    p.mat["lit"] = kit.solid_emission("arc lamp", (2.67, 1.83, 0.69))
    p.mat["patina"] = kit.paint("tarnished copper", (0.047, 0.332, 0.307), metallic=0.39, roughness=0.48)
    p.mat["lens"] = kit.paint("observatory glass", (0.031, 0.133, 0.197), metallic=0.36, roughness=0.34)
    p.mat["porcelain"] = kit.paint("lab porcelain", (0.854, 0.909, 0.94), roughness=0.63)
    if modern:
        _institute(p)
    else:
        _college(p)
