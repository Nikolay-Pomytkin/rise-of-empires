"""A fruit exchange with a glazed lantern, then a waterfront market and café."""

from math import cos, pi, sin, tau

import kit


def _produce(p, x, y, count, modern=False):
    """Open wooden trays with a second row of fruit tipped up towards the street."""
    w = count * 0.238
    p.block(x, y, 0.031, w, 0.266, 0.216, "jade" if modern else "pine")
    p.block(x, y, 0.245, w + 0.036, 0.295, 0.041, "chalk" if modern else "wood")
    for i in range(count):
        u = x + (i - (count - 1) / 2) * 0.238
        mat = ("citrus", "lime", "cinnabar", "wheat")[i % 4]
        p.block(u, y, 0.286, 0.227, 0.261, 0.073, "sap")
        p.block(u, y, 0.358, 0.199, 0.241, 0.011, "pine")
        for j in range(3):
            for k in range(3):
                a = u + (k - 1) * 0.071
                b = y + (j - 1) * 0.077
                z = 0.345 + 0.021 * j + p.rng.uniform(0, 0.018)
                p.turned(a, b, z, [(0, 0.028), (0.044, 0.044), (0.079, 0.019)], mat, 7)


def _awning(p, x, y, z, w, striped, side=False):
    def point(u, t, down=0):
        v = t * 0.392
        h = z - 0.226 * t - 0.027 * sin(pi * t) - down
        return (x - v, y + u, h) if side else (x + u, y - v, h)

    for s in (-1, 1):
        u = s * w * 0.465
        p.rod(point(u, 0, 0.485), point(u, 1), 0.014, "bronze")
    for k in range(7):
        a, b = w * (k / 7 - 0.5), w * ((k + 1) / 7 - 0.5)
        fabric = p.mat["ivory" if k % 2 else striped]
        for i in range(4):
            p.mesh.hexa(
                [
                    point(u, t, d)
                    for d in (0, 0.021)
                    for t, u in ((i / 4, a), (i / 4, b), ((i + 1) / 4, b), ((i + 1) / 4, a))
                ],
                fabric,
            )
        p.mesh.hexa([point(u, t, d) for t in (0.97, 1) for d, u in ((0, a), (0, b), (0.085, b), (0.085, a))], fabric)


def _exchange(p):
    # A high, shaded arcade and a second, smaller roof held off the tiles by
    # cast-iron window frames. The two street fronts meet at an open pier.
    x, y = 0.15, 0.432
    for side, span, depth, bays in ((False, 2.25, 1.65, 3), (True, 1.65, 2.25, 2)):

        def at(u, v=0):
            offset = depth / 2 + v
            return (x - offset, y + u) if side else (x + u, y - offset)

        pitch = span / bays
        for i in range(bays):
            u = (i + 0.5) * pitch - span / 2
            p.arch(*at(u), 0.042, pitch - 0.137, 0.968, side, stone="ivory", band=0.076)
            p.post(*at(u, -0.123), 0.773, 0.159, 0.061, "paper")
            p.post(*at(u, -0.123), 0.925, 0.151, 0.024, "bronze")
            a, b = at(u, -0.487)
            p.block(*at(u, -0.55), 0.049, pitch, 0.103, 1.06, "wood", side * pi / 2)
            p.arch(a, b, 0.09, pitch - 0.205, 0.774, side, "aqua", "pine", 0.033)
        for i in range(bays + 1):
            if side and i == 0:
                continue
            a, b = at(i * pitch - span / 2)
            p.block(a, b, 0.028, 0.151, 0.151, 1.077, "ivory")
            p.block(a, b, 0.027, 0.194, 0.194, 0.188, "dress")
            p.block(a, b, 0.631, 0.184, 0.184, 0.066, "tile")
            p.block(a, b, 0.694, 0.204, 0.204, 0.036, "ivory")
    p.block(0.474, 0.737, 0.026, 1.708, 1.125, 1.063, "wall")
    p.block(x, y, 1.033, 2.445, 1.84, 0.091, "ivory")
    p.stripe(x, y, 1.097, 2.466, 1.872, 0.067)
    p.cover(x, y, 1.225, 2.696, 2.054, 0.414)
    p.block(x, y, 1.407, 1.74, 0.845, 0.239, "jade")
    p.block(x, y, 1.582, 1.765, 0.866, 0.078, "bronze")
    p.block(x, y, 1.659, 1.674, 0.794, 0.319, "glass")
    for side, count, span, offset in ((False, 6, 1.676, 0.408), (True, 3, 0.814, 0.845)):
        for i in range(count + 1):
            t = span * (i / count - 0.5)
            a, b = (x - offset, y + t) if side else (x + t, y - offset)
            p.post(a, b, 1.643, 0.346, 0.023, "jade")
            if 0 < i < count:
                p.post(a, b, 1.637, 0.086, 0.037, "gilt")
    p.block(x, y, 1.962, 1.816, 0.89, 0.061, "jade")
    p.cover(x, y, 2.054, 1.972, 1.042, 0.28)
    for u in (-0.516, 0.516):
        p.post(x + u, y, 2.333, 0.139, 0.031, "bronze")
        p.post(x + u, y, 2.451, 0.052, 0.046, "gilt")
    p.flag(-1.062, 1.135, 1.284, 1.064, 0.391, pi)
    for a, stripe in ((x - 0.75, "aqua"), (x + 0.75, "cinnabar")):
        _awning(p, a, -0.425, 0.908, 0.726, stripe)
        _produce(p, a, -0.586, 3)
    _awning(p, -0.988, y, 0.92, 1.356, "team", True)
    for i in range(5):
        p.jar(-1.201, -0.136 + i * 0.276, 0.033, 0.123, ("tile", "aqua", "ochre")[i % 3], True)
    for i in range(3):
        p.jar(0.652 + i * 0.262, -0.957, 0.032, 0.121, ("ochre", "tile", "jade")[i], True)
    p.tree(-1.156, -0.953, 0.664, base=0.141)
    p.rod((-1.156, -0.953, 0.03), (-1.156, -0.953, 0.237), 0.113, "tile", 0.168)
    p.post(-1.156, -0.953, 0.215, 0.046, 0.176, "ivory")


def _cafe(p, x, y):
    p.post(x, y, 0.027, 0.249, 0.038, "ink")
    p.post(x, y, 0.257, 0.039, 0.17, "wood")
    p.post(x, y, 0.294, 0.765, 0.018, "wood")
    for s in (-1, 1):
        p.post(x, y + s * 0.254, 0.031, 0.194, 0.056, "ink")
        p.post(x, y + s * 0.254, 0.203, 0.036, 0.089, "jade")
        p.post(x + s * 0.109, y, 0.295, 0.057, 0.028, "chalk")
    for j in range(10):

        def point(i, r, h):
            a = i * tau / 10
            return (x + r * cos(a), y + r * sin(a), h)

        p.mesh.hexa(
            [
                point(i, r, z + dz)
                for dz in (0, 0.022)
                for i, r, z in ((j, 0.326, 0.784), (j + 1, 0.326, 0.784), (j + 1, 0.011, 0.983), (j, 0.011, 0.983))
            ],
            p.mat["citrus" if j % 2 else "ivory"],
        )


def _pavilion(p):
    # A thin concrete shell with upturned wings. Roof, skylight, edge bands
    # and window tops all share the same saddle surface.
    def shell(u, v, dz=0):
        z = 1.381 + 0.463 * u**2 - 0.377 * u * v
        return (0.225 + u * 1.237, 0.377 + v * 1.045, z + dz)

    def strip(a, b, lo, hi, mat):
        p.mesh.loft(
            [
                [shell(u, v, h) for v, h in ((a, lo), (b, lo), (b, hi), (a, hi))]
                for u in (i / 16 for i in range(-16, 17))
            ],
            p.mat[mat],
        )

    strip(-1, 1, -0.081, 0, "porcelain")
    strip(-1.013, 1.013, -0.117, -0.073, "aqua")
    strip(-0.126, 0.216, -0.008, 0.024, "glass")
    for edge in (-0.129, 0.216):
        strip(edge - 0.014, edge + 0.014, 0.011, 0.044, "ink")
    for i in range(-7, 8):
        u = i / 8
        p.rod(shell(u, -0.129, 0.034), shell(u, 0.216, 0.034), 0.013, "porcelain")
    for s in (-1, 1):
        for side, n in ((False, 10), (True, 7)):

            def at(u, out=0):
                return shell(s * (0.746 + out), u * 0.746) if side else shell(u * 0.746, s * (0.746 + out))

            for i in range(n):
                a, b = i * 2 / n - 1, (i + 1) * 2 / n - 1
                p.mesh.hexa(
                    [
                        (x, y, z - 0.103 if high else 0.041)
                        for high in (False, True)
                        for x, y, z in (at(a), at(b), at(b, 0.02), at(a, 0.02))
                    ],
                    p.mat["glass" if i % 4 else "jade"],
                )
            for i in range(n + 1):
                x, y, z = at(i * 2 / n - 1, 0.029)
                p.post(x, y, 0.028, z - 0.123, 0.028, "porcelain")
                if s == -1 and i % 2:
                    p.post(x, y, 0.837, 0.087, 0.044, "paper")
    p.block(0.225, 0.377, 0.033, 1.914, 1.637, 0.12, "stone")
    p.block(0.225, 0.377, 0.738, 1.969, 1.712, 0.086, "team")
    p.block(0.225, 0.377, 0.821, 1.981, 1.722, 0.043, "porcelain")
    _produce(p, 0.446, -0.598, 6, True)
    _awning(p, 0.446, -0.479, 0.868, 1.503, "aqua")
    p.flag(1.296, -1.052, 0.029, 1.545, 0.375, -pi / 2)
    _cafe(p, -1.159, -0.64)
    _cafe(p, -1.11, 0.657)
    # A sliced orange above the juice counter, facing the corner.
    p.rod((-0.7, -0.414, 1.146), (-0.87, -0.59, 1.146), 0.078, "ink")
    for offset, r, mat in ((0, 0.25, "jade"), (0.04, 0.217, "ivory"), (0.056, 0.188, "citrus")):
        x, y = -0.833 - offset, -0.555 - offset
        p.mesh.tube([(x, y, 1.146), (x - 0.044, y - 0.044, 1.146)], r, p.mat[mat], sides=24)
    for i in range(8):
        a = i * tau / 8
        p.rod(
            (-0.936, -0.658, 1.146),
            (-0.936 + 0.138 * cos(a), -0.658 - 0.138 * cos(a), 1.146 + 0.191 * sin(a)),
            0.011,
            "ivory",
        )


def build(p, modern):
    p.mat["citrus"] = kit.paint("citrus", (1, 0.344, 0.019))
    p.mat["lime"] = kit.paint("lime peel", (0.326, 0.549, 0.043))
    p.path(0, 0, 2.791, 2.793, 10, 10)
    if modern:
        p.mat["porcelain"] = kit.paint("porcelain", (0.953, 0.949, 0.898))
        p.mat["glass"] = kit.paint("market_pavilion_glass", (0.021, 0.39, 0.435), roughness=0.21, metallic=0.25)
        _pavilion(p)
    else:
        _exchange(p)
