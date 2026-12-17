"""An engineering school whose tower clock survives in a new timber frame."""

from math import cos, pi, sin

import kit


def _clock(p, x, y, z, r, angle):
    """Turn the old dial towards the lecture court when it leaves the tower."""

    def at(u, v, height):
        return (
            x + u * cos(angle) + v * sin(angle),
            y + u * sin(angle) - v * cos(angle),
            z + height,
        )

    for radius, back, front, mat in (
        (1.19, -0.098, 0, "ink"),
        (1.12, -0.012, 0.027, "gilt"),
        (1.043, 0.026, 0.044, "beam"),
        (1.0, 0.043, 0.051, "dial"),
    ):
        p.mesh.tube([at(0, back, 0), at(0, front, 0)], radius * r, p.mat[mat], sides=40)
    for i in range(12):
        a = i * pi / 6
        start = 0.73 if i % 3 == 0 else 0.83
        p.rod(
            at(r * start * sin(a), 0.055, r * start * cos(a)),
            at(r * 0.94 * sin(a), 0.055, r * 0.94 * cos(a)),
            0.013,
            "ink",
        )
    for angle_h, length in ((-0.965, 0.554), (pi / 3, 0.772)):
        u, h = sin(angle_h) * r, cos(angle_h) * r
        p.rod(
            at(-0.14 * u, 0.061, -0.14 * h),
            at(length * u, 0.061, length * h),
            0.026,
            "ink",
            0.014,
        )
    kit.sphere(0.029, at(0, 0.071, 0), p.mat["cinnabar"])


def _bell_tower(p):
    x = y = 0.946
    p.block(x, y, 0.024, 0.933, 0.933, 0.131, "stone")
    p.block(x, y, 0.147, 0.857, 0.857, 1.922, "brick")
    for side in (False, True):
        a, b = (x - 0.434, y) if side else (x, y - 0.434)
        p.arch(a, b, 0.14, 0.47, 0.851, side, "dark", "stone", 0.05)
        for i in range(5):
            u = (i - 2) * 0.117
            p.block(
                a if side else a + u,
                b + u if side else b,
                1.206,
                0.086,
                0.044,
                0.606,
                "glass" if i % 2 else "paper",
                side * pi / 2,
            )
    for i in (-1, 1):
        for j in (-1, 1):
            a, b = x + i * 0.407, y + j * 0.407
            p.block(a, b, 0.129, 0.092, 0.092, 1.928, "beam")
            p.block(a, b, 1.174, 0.108, 0.108, 0.731, "red")
            p.block(a, b, 1.864, 0.143, 0.143, 0.109, "wood")
    p.stripe(x, y, 1.005, 0.966, 0.966, 0.109)
    p.block(x, y, 1.912, 1.046, 1.046, 0.096, "beam")
    p.block(x, y, 2.003, 0.974, 0.974, 0.803, "red")
    p.block(x, y, 2.037, 0.996, 0.996, 0.734, "wood")
    for i in (-1, 1):
        for j in (-1, 1):
            a, b = x + i * 0.456, y + j * 0.456
            p.block(a, b, 2.003, 0.128, 0.128, 0.816, "beam")
            for z in (2.063, 2.691):
                p.block(a, b, z, 0.141, 0.141, 0.051, "gilt")
    _clock(p, x, y - 0.533, 2.398, 0.302, 0)
    _clock(p, x - 0.533, y, 2.398, 0.302, -pi / 2)
    p.block(x, y, 2.794, 1.088, 1.088, 0.061, "beam")
    # Fold the standing seams of the copper cap over a flared soffit.
    profile = ((0.598, 2.838), (0.598, 2.895), (0.41, 2.978), (0.116, 3.298))
    corners = ((-1, -1), (1, -1), (1, 1), (-1, 1))
    p.mesh.loft(
        [[(x + i * r, y + j * r, z) for i, j in corners] for r, z in profile],
        p.mat["jade"],
    )
    for i, j in corners:
        for t in range(5):
            step = 1 - 0.4 * t
            a, b = (i * step, j) if i == j else (i, j * step)
            p.mesh.tube(
                [(x + a * r, y + b * r, z + 0.008) for r, z in profile],
                0.019 if not t else 0.009,
                p.mat["bronze"],
            )
    p.block(x, y, 3.29, 0.249, 0.249, 0.047, "gilt")
    p.turned(x, y, 3.337, [(0, 0.096), (0.075, 0.06), (0.218, 0.01)], "gilt")


def _college(p):
    p.terrace(-0.393, 0.982, 0.015, 1.782, 0.806, 0.105)
    p.walk(-0.393, 0.982, 0.12, 1.775, 0.802, 1.005, 3, False, False)
    p.block(-0.389, 1.314, 0.115, 1.758, 0.093, 0.996, "brick")
    for i in range(3):
        x = -0.946 + i * 0.552
        p.arch(x, 1.259, 0.267, 0.363, 0.702, False, "glass", "stone", 0.036)
        p.block(x, 1.228, 0.267, 0.034, 0.047, 0.682, "wood")
        p.lantern(x, 0.639, 1.114, 0.851)
    p.stripe(-0.392, 0.983, 1.133, 1.868, 0.871, 0.066)
    p.roof(-0.397, 0.982, 1.188, 2.022, 1.012, 0.352, "roof", trim="beam")

    # Workshop on the return. The north lights are set between deep timber bents.
    x, y = 1.027, -0.367
    p.terrace(x, y, 0.015, 0.759, 1.723, 0.132)
    p.block(x, y, 0.137, 0.683, 1.701, 1.189, "brick")
    for i in range(4):
        v = y + 0.42 * (i - 1.5)
        p.block(0.678, v, 0.364, 0.033, 0.323, 0.831, "glass" if i in (0, 3) else "ink")
        for z in (0.326, 0.929, 1.208):
            p.block(0.657, v, z, 0.062, 0.389, 0.044, "stone")
        p.block(0.646, v, 0.36, 0.044, 0.031, 0.836, "wood")
    p.arch(x, -1.226, 0.141, 0.381, 0.881, False, "dark", "ivory", 0.063)
    p.block(x, -1.242, 1.154, 0.561, 0.045, 0.093, "team")
    p.block(x, y, 1.28, 0.774, 1.775, 0.074, "beam")
    for i in range(3):
        v = -1.236 + i * 0.579
        p.mesh.loft(
            [[(a, v, 1.35), (a, v + 0.524, 1.35), (a, v + 0.404, 1.657)] for a in (0.644, 1.403)],
            p.mat["bronze"],
        )
        for j in range(3):
            a = 0.673 + 0.245 * j
            p.mesh.box(
                (a + 0.104, v + 0.194, 1.512),
                (0.202, 0.463, 0.023),
                p.mat["pane"],
                (0.647, 0, 0),
            )
        p.block(1.024, v + 0.401, 1.647, 0.772, 0.067, 0.036, "jade")
    _bell_tower(p)
    p.flag(1.327, -1.145, 1.391, 0.989, 0.397, -1.043)


def _portal(p):
    # The new clock is hung between two cedar portals set diagonally across
    # the corner. Daylight passes right through the void below the lintel.
    def at(u, v):
        return 0.885 + (u + v) / 2**0.5, 0.885 + (v - u) / 2**0.5

    angle = -pi / 4
    for v in (-0.174, 0.174):
        for s in (-1, 1):
            p.block(*at(s * 0.581, v), 1.782, 0.124, 0.16, 1.418, "wood", angle)
            p.block(*at(s * 0.581, v), 1.849, 0.131, 0.172, 0.124, "ink", angle)
        p.block(*at(0, v), 3.15, 1.379, 0.169, 0.139, "sap", angle)
        p.block(*at(0, v), 3.281, 1.419, 0.188, 0.042, "ink", angle)
    for u in (-0.581, 0, 0.581):
        p.block(*at(u, 0), 3.087, 0.098, 0.638, 0.102, "beam", angle)
    for v in (-0.28, 0.28):
        p.block(*at(0, v), 3.058, 1.213, 0.048, 0.065, "team", angle)
        for i in (-1, 1):
            p.block(*at(0.581 * i, v), 2.984, 0.178, 0.074, 0.126, "wood", angle)
            p.block(*at(0.581 * i, v * 1.13), 3.013, 0.068, 0.022, 0.068, "gilt", angle)
    for u in (-0.131, 0.131):
        p.block(*at(u, -0.059), 2.801, 0.033, 0.074, 0.406, "ink", angle)
    _clock(p, *at(0, -0.059), 2.546, 0.342, angle)


def _institute(p):
    # Two sloping trusses clasp a glass laboratory. The cedar blades
    # overlap in two planes outside the window mullions.
    p.block(-0.134, 0.998, 0.018, 1.339, 0.664, 1.051, "lead")
    for i in range(7):
        p.block(
            -0.696 + i * 0.189,
            0.668,
            0.047,
            0.168,
            0.04,
            0.914,
            "glass" if i in (1, 4) else "pane",
        )
    for y in (0.628, 1.312):
        for x in (-1.289, -0.697):
            p.rod((-0.966, y, 0.027), (x, y, 1.033), 0.061, "stone")
    p.block(-0.445, 0.982, 0.965, 2.046, 0.919, 0.102, "chalk")
    p.stripe(-0.445, 0.982, 1.063, 2.051, 0.923, 0.058)
    p.block(-0.445, 0.982, 1.121, 1.888, 0.738, 0.788, "ink")
    for side, n, span in ((False, 8, 1.866), (True, 4, 0.729)):

        def at(u, v):
            return (-1.389 - v, 0.982 + u) if side else (-0.445 + u, 0.613 - v)

        for i in range(n):
            u = span * ((i + 0.5) / n - 0.5)
            p.block(
                *at(u, 0.006),
                1.135,
                span / n - 0.017,
                0.025,
                0.758,
                "glass" if i % 3 == 1 else "pane",
                side * pi / 2,
            )
        for sign in (-1, 1):
            offset = 0.082 + sign * 0.022
            for i in range(1, n, 2):
                a, b = span * ((i - 1) / n - 0.5), span * ((i + 1) / n - 0.5)
                low, high = (1.107, 1.947) if sign == 1 else (1.947, 1.107)
                p.rod(
                    (*at(a, offset), low),
                    (*at(b, offset), high),
                    0.043,
                    "sap" if sign == 1 else "wood",
                )
        for i in range(n // 2):
            u = span * ((2 * i + 1) / n - 0.5)
            p.block(*at(u, 0.138), 1.485, 0.071, 0.023, 0.071, "gilt", side * pi / 2)
    p.block(-0.436, 0.985, 1.896, 2.088, 0.984, 0.109, "wood")
    p.block(-0.436, 0.985, 2.001, 2.138, 1.022, 0.052, "ink")
    # Slender mullions divide the sawtooth windows of the old workshop
    # into a pair of long roof lights on the new one.
    for x in (-0.951, 0.003):
        p.block(x, 0.989, 2.051, 0.86, 0.692, 0.044, "stone")
        p.block(x, 0.989, 2.086, 0.797, 0.634, 0.023, "pane")
        for i in (-1, 0, 1):
            p.block(x + i * 0.201, 0.989, 2.106, 0.019, 0.634, 0.012, "bronze")
        p.block(x, 0.989, 2.106, 0.797, 0.019, 0.012, "bronze")

    p.block(0.965, 0.982, 0.017, 0.913, 0.866, 1.887, "stone")
    for i in range(12):
        p.block(
            0.558 + i * 0.075,
            0.535,
            0.102,
            0.046,
            0.116,
            1.786,
            "wood" if i % 3 else "beam",
        )
    p.block(0.937, 0.949, 1.839, 1.078, 1.046, 0.086, "ink")
    _portal(p)

    # Shaded gallery faces the benches. Its open roof garden steps down
    # toward the paving, with an evergreen rising above a cut stone planter.
    p.block(1.023, -0.338, 0.01, 0.742, 1.722, 0.063, "stone")
    p.block(1.314, -0.338, 0.072, 0.117, 1.694, 1.13, "lead")
    for i in range(12):
        p.block(
            1.249,
            -1.114 + i * 0.142,
            0.086,
            0.049,
            0.114,
            1.029,
            "glass" if i % 3 == 1 else "pane",
        )
    for i in range(4):
        y = -1.156 + 0.537 * i
        p.block(0.707, y, 0.066, 0.071, 0.083, 1.138, "ink")
        for t in (-1, 1):
            p.rod((0.704, y, 0.729), (0.704, y + t * 0.227, 1.166), 0.026, "wood")
    p.stripe(1.041, -0.337, 1.122, 0.842, 1.846, 0.058)
    p.block(1.041, -0.337, 1.193, 0.881, 1.887, 0.09, "chalk")
    p.rail(0.684, -1.217, 1.281, 0, 1.661, 7, 0.179, "lead")
    p.rail(0.684, -1.217, 1.281, 0.702, 0, 3, 0.179, "lead")
    p.block(1.097, -0.123, 1.28, 0.439, 1.052, 0.154, "ink")
    p.block(1.097, -0.123, 1.425, 0.458, 1.074, 0.04, "stone")
    for i in range(14):
        x = 0.978 + i % 2 * 0.229
        y = -0.556 + (i // 2) * 0.143
        p.rod((x, y, 1.46), (x, y, p.rng.uniform(1.523, 1.648)), 0.105, "grass", 0.052)
    p.tree(1.099, -0.359, 0.645, base=1.454)
    p.flag(1.301, -1.116, 1.276, 0.96, 0.403, -1.051)


def build(p, modern: bool):
    p.mat["dial"] = kit.solid_emission("campus_dial", (1.85, 1.52, 1.02))
    p.mat["pane"] = kit.paint("campus_teal", (0.026, 0.144, 0.198), roughness=0.23, metallic=0.31)
    if modern:
        _institute(p)
    else:
        _college(p)
