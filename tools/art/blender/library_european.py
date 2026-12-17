"""A copper-domed lending library and a garden above open stacks."""

from math import cos, pi, sin, tau

import kit
from quarter_medieval import book, stacks


def _reading_table(p, modern):
    # The illuminated folio stays at street level as the stacks grow around it.
    for x in (-0.883, 0.098):
        p.block(x, -0.387, 0.30, 0.129, 0.526, 0.313, "stone" if modern else "pine")
        p.block(x, -0.387, 0.30, 0.183, 0.572, 0.057, "ink")
    p.block(-0.392, -0.387, 0.601, 1.247, 0.636, 0.076, "wood")
    p.block(-0.392, -0.703, 0.622, 1.229, 0.013, 0.023, "gilt")
    book(p, -0.471, -0.391, 0.699, 0.831)
    # A banker's shade and its pool of light.
    x, y = 0.084, -0.198
    p.post(x, y, 0.677, 0.036, 0.106, "ink")
    p.post(x, y, 0.713, 0.287, 0.021, "gilt")
    p.rod((x, y, 0.991), (x, y - 0.101, 0.991), 0.019, "gilt")
    p.block(x, y - 0.107, 0.917, 0.178, 0.086, 0.042, "lit")
    p.block(x, y - 0.107, 0.953, 0.231, 0.13, 0.073, "lead" if modern else "jade")
    p.block(x, y - 0.107, 1.024, 0.189, 0.083, 0.021, "gilt")


def _shelves(p, modern):
    # The end of each bookcase is a low wall, leaving the stacks fully visible.
    for side in (False, True):

        def at(u, v):
            return (v, u) if side else (u, v)

        stacks(p, *at(-0.39, 0.827), 18, side)
        rot = side * pi / 2
        p.block(*at(-0.39, 1.116), 0.3, 1.538, 0.287, 0.866, "beam", rot)
        # A framed book return on the end wall, just below the daylight slot.
        trim = "patina" if modern else "pine"
        for u, z, depth, length, height, mat in (
            (-1.146, 0.301, 0.080, 0.594, 0.81, "stone" if modern else "brick"),
            (-1.192, 0.351, 0.036, 0.483, 0.668, trim),
            (-1.213, 0.392, 0.017, 0.408, 0.343, "lead" if modern else "wood"),
            (-1.227, 0.608, 0.018, 0.313, 0.058, "dark"),
            (-1.249, 0.671, 0.078, 0.343, 0.026, "gilt"),
            (-1.211, 0.780, 0.013, 0.394, 0.184, "glass" if modern else "paper"),
        ):
            p.block(*at(u, 0.966), z, depth, length, height, mat, rot)
        for v in (0.892, 1.04):
            p.block(*at(-1.224, v), 0.764, 0.018, 0.019, 0.217, trim, rot)
        for i in range(4):
            u = -1.097 + 0.477 * i
            x, y = at(u, 0.433)
            p.post(x, y, 0.302, 0.86, 0.031 if modern else 0.037, "lead" if modern else "bronze")
            p.block(x, y, 0.296, 0.111, 0.111, 0.17, "stone")
            p.post(x, y, 0.45, 0.044, 0.066, "gilt")
            if not modern:
                p.post(x, y, 1.045, 0.067, 0.066, "gilt")
                for s in (-1, 1):
                    if 0 <= i + s < 4:
                        p.rod((x, y, 0.936), (*at(u + s * 0.175, 0.433), 1.111), 0.018, "bronze")
        p.block(*at(-0.39, 0.84), 1.105, 1.704, 0.963, 0.104, "chalk", rot)
        p.block(*at(-0.39, 0.84), 1.133, 1.722, 0.983, 0.051, "team", rot)
        p.post(*at(0.108, 0.551), 1.025, 0.089, 0.042, "lit")
    # A brass rail and a rolling library ladder at the far end of the side case.
    p.rod((0.642, -1.102, 1.013), (0.642, 0.341, 1.013), 0.012, "gilt")
    for y in (-1.002, -0.809):
        p.rod((0.398, y, 0.307), (0.646, y, 1.037), 0.017, "wood")
    for i in range(5):
        x = 0.435 + 0.049 * i
        p.rod((x, -1.002, 0.409 + 0.144 * i), (x, -0.809, 0.409 + 0.144 * i), 0.014, "gilt")


def _rotunda(p):
    """A colonnaded drum carrying a sixteen-rib copper reading-room roof."""
    x, y = 0.829, 0.841
    p.block(x, y, 0.30, 1.017, 1.016, 1.706, "brick")
    for side in (False, True):
        a, b = (x - 0.521, y) if side else (x, y - 0.521)
        p.arch(a, b, 0.311, 0.398, 0.805, side, "dark", "stone", 0.069)
        for sign in (-1, 1):
            u = sign * 0.232
            dx, dy = (0, u) if side else (u, 0)
            p.arch(a + dx, b + dy, 1.291, 0.249, 0.586, side, "glass", "chalk", 0.047)
    p.stripe(x, y, 1.981, 1.09, 1.091, 0.079)
    p.block(x, y, 2.071, 1.141, 1.142, 0.069, "chalk")
    p.post(x, y, 2.14, 0.282, 0.512, "lead")
    for j in range(16):
        a = tau * j / 16
        p.post(x + 0.499 * cos(a), y + 0.499 * sin(a), 2.143, 0.257, 0.042, "ivory")
        u = a + pi / 16
        p.block(
            x + 0.511 * cos(u),
            y + 0.511 * sin(u),
            2.166,
            0.102,
            0.023,
            0.179,
            "paper" if j % 3 else "glass",
            u + pi / 2,
        )
    p.post(x, y, 2.372, 0.075, 0.604, "bronze")
    p.post(x, y, 2.411, 0.021, 0.616, "gilt")
    profile = [(0.473 * sin(i * pi / 24), 0.58 * cos(i * pi / 24)) for i in range(12)]
    p.turned(x, y, 2.441, profile, "patina", 48)
    for j in range(16):
        a = tau * j / 16
        p.mesh.tube(
            [(x + r * cos(a), y + r * sin(a), 2.442 + h) for h, r in profile],
            0.015,
            p.mat["gilt" if j % 4 == 0 else "bronze"],
        )
    p.post(x, y, 2.895, 0.064, 0.124, "bronze")
    p.post(x, y, 2.955, 0.116, 0.088, "lit")
    p.turned(x, y, 3.061, [(0, 0.136), (0.034, 0.124), (0.107, 0.02)], "patina")
    p.post(x, y, 3.154, 0.078, 0.021, "gilt")


def _victorian(p):
    _rotunda(p)
    # Rusticated corners and tall cast-iron fanlights in the brick range.
    p.block(-0.416, 0.863, 1.206, 1.49, 0.921, 0.847, "brick")
    for side, count in ((False, 3), (True, 2)):
        for i in range(count):
            u = (i - (count - 1) * 0.5) * 0.429
            x, y = (-1.173, 0.863 + u) if side else (-0.416 + u, 0.39)
            p.arch(x, y, 1.283, 0.279, 0.605, side, "glass" if i % 2 == 0 else "paper", "ivory", 0.042)
    for y in (0.399, 1.316):
        for i in range(6):
            p.block(-1.161, y, 1.228 + i * 0.13, 0.125, 0.112, 0.074, "chalk")
    p.block(-0.416, 0.863, 1.975, 1.548, 0.976, 0.098, "chalk")
    for i in range(10):
        p.block(-1.118 + i * 0.152, 0.377, 1.918, 0.061, 0.094, 0.074, "stone")
    p.cover(-0.416, 0.863, 2.085, 1.669, 1.065, 0.322, True)
    p.flag(-1.031, 0.873, 2.113, 1.003, 0.401, pi - 0.18)
    # A curved glass lantern lights the lower circulating gallery.
    p.block(0.832, -0.373, 1.205, 0.961, 1.566, 0.076, "bronze")
    for i in range(7):
        y = -1.134 + i * 0.231
        points = [(0.841 - 0.422 * cos(j * pi / 14), y, 1.281 + 0.239 * sin(j * pi / 14)) for j in range(15)]
        p.mesh.tube(points, 0.021, p.mat["gilt" if i == 0 else "bronze"])
        if i == 0:
            p.mesh.loft([[(x, u, z) for x, _, z in points] for u in (y, 0.314)], p.mat["slate"])
    p.tree(-1.051, 0.116, 0.776, True, base=0.304)


def _modern(p):
    # The return is an upright row of ceramic book spines. Glazed strips
    # alternate with narrow blades, each with the same pair of title bands.
    p.block(0.811, 0.832, 0.296, 1.048, 1.042, 2.253, "lead")
    p.block(0.81, 0.833, 0.299, 1.134, 1.105, 0.123, "stone")
    for side in (False, True):
        for i in range(6):
            u = 0.396 + i * 0.166
            x, y = (0.279, u) if side else (u, 0.301)
            rot = side * pi / 2
            mat = ("red", "team", "patina", "ochre", "brick", "aqua")[i]
            z = 1.298 if side else 0.581
            top = 2.607 + 0.066 * ((i * 3 + int(side)) % 4)
            p.block(x, y, z, 0.109, 0.203, top - z, mat, rot)
            for dz in (0.138, 0.194):
                p.block(x, y, top - dz, 0.111, 0.21, 0.017, "ivory", rot)
            p.block(x, y, top - 0.501, 0.048, 0.211, 0.228, "chalk", rot)
    p.block(0.817, 0.827, 2.539, 1.096, 1.077, 0.071, "chalk")
    p.block(0.864, 0.871, 2.607, 0.782, 0.718, 0.037, "ink")
    for i in range(6):
        p.block(0.864, 0.578 + 0.117 * i, 2.648, 0.736, 0.051, 0.021, "slate")
    # An asymmetric white frame cantilevers over the west entrance.
    p.block(-0.483, 0.856, 1.206, 1.688, 0.948, 0.758, "lead")
    for side, count in ((False, 6), (True, 3)):
        for i in range(count):
            u = (i - (count - 1) * 0.5) * 0.286
            x, y = (-1.336, 0.856 + u) if side else (-0.483 + u, 0.37)
            rot = side * pi / 2
            p.block(x, y, 1.285, 0.253, 0.044, 0.61, "glass" if (i + side) % 3 == 1 else "blue", rot)
            p.block(x, y, 1.715, 0.269, 0.05, 0.027, "ink", rot)
            p.block(x, y, 1.865, 0.271, 0.053, 0.035, "team", rot)
    p.block(-0.554, 0.829, 1.195, 1.802, 1.151, 0.102, "ivory")
    p.block(-0.554, 0.829, 1.929, 1.802, 1.151, 0.11, "ivory")
    p.block(-1.403, 1.33, 1.221, 0.104, 0.148, 0.771, "ivory")
    # North-facing sawtooth glazing under a white frame.
    p.block(-0.554, 0.829, 2.037, 1.666, 1.035, 0.088, "lead")
    for j in range(6):
        x = -1.315 + j * 0.255
        p.mesh.loft(
            [[(x, y, 2.107), (x + 0.241, y, 2.107), (x + 0.241, y, 2.237)] for y in (0.321, 1.337)], p.mat["blue"]
        )
        p.block(x + 0.246, 0.829, 2.108, 0.026, 1.031, 0.133, "ivory")
        for y in (0.321, 0.664, 1.007, 1.337):
            p.rod((x, y, 2.109), (x + 0.246, y, 2.24), 0.011, "ivory")
    p.flag(-1.08, 1.023, 2.026, 1.051, 0.392, pi - 0.17)
    # Pocket garden above the return, with a roof of thin ash slats.
    p.block(0.842, -0.383, 1.208, 0.939, 1.653, 0.078, "wood")
    p.rail(0.372, -1.191, 1.282, 0, 1.496, 8, 0.237, "lead")
    p.rail(0.372, -1.191, 1.282, 0.928, 0, 5, 0.237, "lead")
    for x in (0.497, 1.226):
        for y in (-0.941, -0.232):
            p.post(x, y, 1.267, 0.731, 0.024, "ink")
        p.block(x, -0.589, 1.932, 0.063, 0.965, 0.066, "pine")
    for j in range(8):
        p.block(0.86, -0.986 + 0.114 * j, 2, 0.979, 0.056, 0.039, "sap")
    p.block(0.875, -0.592, 1.282, 0.452, 0.794, 0.152, "stone")
    for i in range(5):
        p.block(0.875, -0.924 + i * 0.158, 1.434, 0.447, 0.138, 0.035, "wood")
    p.block(0.824, 0.033, 1.282, 0.721, 0.244, 0.171, "stone")
    p.tree(0.851, 0.035, 0.803, base=1.449)
    p.block(0.829, -1.11, 1.283, 0.794, 0.154, 0.164, "stone")
    for i in range(18):
        x = 0.47 + 0.042 * i
        p.rod(
            (x, -1.11, 1.429),
            (x + 0.047 * cos(i * 2.4), -1.11 + 0.069 * sin(i * 2.4), 1.643 - 0.036 * (i % 3)),
            0.056,
            ("jade", "grass", "leaf")[i % 3],
            0.031,
        )
    p.tree(-1.021, 0.134, 0.652, base=0.3)


def build(p, modern: bool):
    p.mat["patina"] = kit.paint("verdigris", (0.044, 0.36, 0.315), metallic=0.39, roughness=0.44)
    p.mat["leaf"] = kit.paint("leaf", (0.297, 0.45, 0.077))
    p.mat["blue"] = kit.paint("north light", (0.031, 0.13, 0.201), metallic=0.25, roughness=0.31)
    p.mat["lit"] = kit.solid_emission("reading lamp", (3.26, 1.79, 0.665))
    _shelves(p, modern)
    _reading_table(p, modern)
    if modern:
        _modern(p)
    else:
        _victorian(p)
