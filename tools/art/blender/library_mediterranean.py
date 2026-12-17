"""A maritime chart house and a limestone reading room beneath a tilted sundial."""

from math import cos, pi, sin, tau

import kit
from quarter_medieval import stacks


def _atlas(p, modern):
    """Angle the lectern across the corner so both leaves face the street."""
    x, y = -0.391, -0.39
    angle = -pi / 4

    def at(u, v, z):
        return x + (u + v) / 2**0.5, y + (v - u) / 2**0.5, z

    leg = "lead" if modern else "pine"
    for s in (-1, 1):
        for bottom, w, d, h, mat in (
            (0.296, 0.15, 0.465, 0.047, leg),
            (0.337, 0.094, 0.337, 0.226, leg),
            (0.515, 0.12, 0.389, 0.04, "gilt"),
        ):
            p.block(*at(s * 0.389, 0, bottom), w, d, h, mat, angle)
    p.block(x, y, 0.548, 1.184, 0.576, 0.084, "wood", angle)
    p.block(x, y, 0.56, 1.201, 0.592, 0.022, "gilt", angle)

    # Raised page edges, gilt tooling and a pair of coloured charts.
    for s in (-1, 1):

        def page(u, v, h):
            return at(s * u, v, 0.647 + u * 0.17 + v * 0.135 + h)

        for lo, hi, depth, h, dz, mat in (
            (0, 0.482, 0.269, -0.011, 0.037, "brick"),
            (0.012, 0.46, 0.25, 0.026, 0.041, "canvas"),
            (0.011, 0.463, 0.25, 0.067, 0.012, "ivory"),
            (0.067, 0.406, 0.178, 0.079, 0.006, "aqua"),
        ):
            p.mesh.hexa(
                [page(u, v, t) for t in (h, h + dz) for u, v in ((lo, -depth), (hi, -depth), (hi, depth), (lo, depth))],
                p.mat[mat],
            )
        for j, (u, v, radius) in enumerate(((0.213, 0.065, 0.081), (0.284, -0.035, 0.06), (0.294, -0.117, 0.027))):
            p.mesh.loft(
                [
                    [
                        page(u + radius * cos(a) * (1 + 0.29 * cos(5 * a)), v * s + radius * sin(a), h)
                        for a in (i * tau / 15 + j for i in range(15))
                    ]
                    for h in (0.085, 0.092)
                ],
                p.mat["wheat"],
            )
        p.rod(page(0.064, 0.206, 0.084), page(0.396, 0.206, 0.084), 0.009, "brick")
        for t in (-1, 1):
            p.rod(page(0.069, t * 0.089, 0.095), page(0.397, t * 0.089, 0.095), 0.004, "chalk")
            p.rod(page(0.24 + t * 0.092, -0.178, 0.095), page(0.24 + t * 0.092, 0.178, 0.095), 0.004, "chalk")
    p.rod(at(0, -0.343, 0.675), at(0, 0.263, 0.749), 0.015, "gilt")
    a, b, _ = at(-0.526, 0.204, 0)
    p.post(a, b, 0.631, 0.039, 0.069, "bronze")
    p.post(a, b, 0.67, 0.246, 0.018, "gilt")
    p.post(a, b, 0.916, 0.089, 0.076, "desk_light")
    p.rod((a, b, 1.005), (a, b, 1.074), 0.105, "jade", 0.032)


def _globe(p, x, y, z):
    """An armillary above the navigation stacks, its meridian tilted to the pole."""
    p.post(x, y, z, 0.099, 0.174, "aqua")
    p.post(x, y, z + 0.086, 0.102, 0.07, "gilt")
    center = (x, y, z + 0.466)

    def point(u, v, h):
        return center[0] + u * 0.866 - h * 0.5, center[1] + v, center[2] + 0.5 * u + 0.866 * h

    kit.sphere(0.158, center, p.mat["aqua"])
    p.rod(point(0, 0, -0.382), point(0, 0, 0.41), 0.016, "gilt")
    kit.sphere(0.049, point(0, 0, 0.411), p.mat["gilt"])
    for r, axis in ((0.342, 0), (0.312, 1), (0.323, 2)):
        points = []
        for i in range(41):
            a = i * tau / 40
            coords = [r * cos(a), r * sin(a)]
            coords.insert(axis, 0)
            points.append(point(*coords))
        p.mesh.tube(points, 0.021 if axis == 2 else 0.016, p.mat["gilt"])


def _chart_house(p):
    # A book-lined loggia turns below a raised navigation hall and globe tower.
    p.walk(-0.36, 0.89, 0.298, 1.637, 0.842, 0.931, 3)
    p.walk(0.91, -0.321, 0.298, 0.82, 1.629, 0.931, 3, True)
    p.house(-0.362, 0.893, 1.312, 1.566, 0.755, 0.834, 3, False)
    p.cover(-0.385, 0.89, 2.188, 1.822, 1.076, 0.42)
    p.block(0.882, 0.886, 0.294, 0.862, 0.856, 1.023, "wall")
    p.arch(0.885, 0.438, 0.306, 0.534, 0.886, fill="dark", stone="aqua")
    p.house(0.892, 0.898, 1.266, 0.863, 0.858, 1.023, 2, False)
    p.block(0.89, 0.894, 2.296, 1.012, 1.015, 0.07, "ivory")
    p.block(0.89, 0.894, 2.366, 0.912, 0.914, 0.029, "aqua")
    for s in (-1, 1):
        for t in (-1, 1):
            p.post(0.89 + 0.43 * s, 0.894 + 0.43 * t, 2.374, 0.143, 0.056, "wall")
    _globe(p, 0.89, 0.894, 2.393)
    # A low glazed skylight over the sea-chart gallery.
    p.block(0.91, -0.329, 1.308, 0.881, 1.7, 0.068, "ivory")
    p.block(0.91, -0.329, 1.376, 0.772, 1.593, 0.057, "jade")
    for s in (-1, 1):
        p.mesh.hexa(
            [
                (0.91 + s * u, y, 1.63 - u * 0.58 + d)
                for d in (-0.045, 0)
                for u, y in ((0, -1.082), (0.313, -1.082), (0.313, 0.408), (0, 0.408))
            ],
            p.mat["aqua"],
        )
        for j in range(8):
            y = -1.082 + 1.49 * j / 7
            p.rod((0.91, y, 1.637), (0.91 + s * 0.344, y, 1.438), 0.017, "bronze")
    p.rod((0.91, -1.111, 1.644), (0.91, 0.431, 1.644), 0.028, "gilt")
    for sign in (-1, 1):
        p.block(0.91 + sign * 0.349, -1.092, 1.398, 0.05, 0.055, 0.111, "gilt")
    p.flag(1.236, -1.064, 1.393, 0.814, 0.41, -1.07)


def _sundial(p):
    """A stepped elliptical roof with a deep glazed oculus, tilted to catch the sun."""

    def polar(a, r, dz=0):
        x, y = 1.23 * r * cos(a), 0.769 * r * sin(a)
        return x - 0.096, y + 0.721, 2.123 + 0.49 * y + 0.161 * x + dz

    def ring(r, bottom, top, mat):
        p.mesh.loft([[polar(i * tau / 64, r, h) for i in range(64)] for h in (bottom, top)], p.mat[mat])

    p.mesh.loft(
        [[(*polar(i * tau / 64, r)[:2], h) for i in range(64)] for h, r in ((1.184, 0.946), (1.298, 0.979))],
        p.mat["stone"],
    )
    n = 32
    for i in range(n):
        a, b = i * tau / n, (i + 1) * tau / n
        p.mesh.hexa(
            [
                (x, y, z if upper else 1.246)
                for upper in (False, True)
                for x, y, z in (polar(a, 0.868), polar(b, 0.868), polar(b, 0.815), polar(a, 0.815))
            ],
            p.mat["glass" if i % 4 == 2 else "deep"],
        )
        # Pale fins and deep recesses keep the individual bays legible at night.
        x, y, z = polar(a, 0.91)
        p.block(x, y, 1.295, 0.134, 0.042, z - 1.316, "chalk", a)
    ring(0.971, -0.083, 0.002, "team")
    ring(1.0, 0, 0.081, "wall")
    ring(0.917, 0.078, 0.113, "stone")
    ring(0.884, 0.112, 0.172, "wall")
    ring(0.627, 0.17, 0.224, "jade")
    ring(0.596, 0.221, 0.246, "deep")
    for i in range(16):
        a = i * tau / 16
        p.rod(polar(a, 0.08, 0.253), polar(a, 0.587, 0.253), 0.014, "aqua")
        p.rod(polar(a, 0.694, 0.182), polar(a, 0.829, 0.182), 0.014, "bronze")
    ring(0.145, 0.245, 0.292, "gilt")
    hub, tip, foot = polar(0, 0, 0.281), polar(0, 0, 0.641), polar(0, 0.4, 0.265)
    p.rod(hub, tip, 0.035, "gilt", 0.02)
    p.rod(tip, foot, 0.019, "gilt")
    p.rod(foot, hub, 0.021, "gilt")
    kit.sphere(0.032, tip, p.mat["gilt"])


def _coast(p):
    # The circular hall rests on tall slender piers. A lower shaded wing
    # carries the glass stacks out to the street below a garden terrace.
    p.block(-0.09, 0.891, 1.171, 2.146, 0.846, 0.136, "chalk")
    for i in range(5):
        x = -1.062 + 0.548 * i
        p.post(x, 0.437, 0.3, 0.932, 0.047, "wall")
        p.post(x, 0.437, 1.081, 0.1, 0.077, "jade")
    p.block(0.923, 0.81, 0.295, 0.787, 0.984, 0.886, "deep")
    p.block(0.917, -0.313, 1.174, 0.861, 1.717, 0.107, "chalk")
    p.stripe(0.928, -0.321, 1.279, 0.83, 1.674, 0.058)
    p.block(0.928, -0.321, 1.358, 0.824, 1.677, 0.077, "wall")
    for i in range(4):
        y = -1.056 + 0.469 * i
        p.post(0.56, y, 0.3, 0.927, 0.046, "wall")
        p.post(0.56, y, 1.014, 0.167, 0.049, "gilt")
    for y in (-1.067, 0.148):
        p.block(0.931, y, 1.411, 0.675, 0.171, 0.135, "stone")
        for i in range(9):
            x = 0.663 + 0.064 * i
            p.rod((x, y, 1.546), (x + 0.021, y, 1.635 + p.rng.uniform(0, 0.101)), 0.042, "grass", 0.025)
    for x in (0.555, 1.302):
        p.rail(x, -0.921, 1.432, 0, 0.958, 4, 0.158, "lead")
    for i in range(8):
        p.block(0.931, -0.916 + 0.126 * i, 1.422, 0.68, 0.093, 0.067, "pine")
    _sundial(p)
    p.flag(1.238, -0.943, 1.435, 0.857, 0.394, -1.05)


def build(p, modern: bool):
    p.mat["deep"] = kit.paint("atlas cobalt", (0.015, 0.094, 0.143), roughness=0.27)
    p.mat["desk_light"] = kit.solid_emission("atlas lamp", (3.6, 1.95, 0.55))
    stacks(p, -0.341, 0.935, 19)
    stacks(p, 0.963, -0.348, 18, True)
    if modern:
        _coast(p)
    else:
        _chart_house(p)
    _atlas(p, modern)
    p.tree(-1.063, 0.109, 0.752, base=0.448)
    p.rod((-1.063, 0.109, 0.3), (-1.063, 0.109, 0.478), 0.103, "tile", 0.153)
