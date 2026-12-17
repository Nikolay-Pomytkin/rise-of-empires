"""A lantern-lined shopping lane and its vertical food arcade."""

from math import cos, pi, sin

import kit


def _counter(p, x, y, width, colour, *, west=False, silk=False):
    """Fabric bolts or fruit on a stepped display beneath split canvas."""

    def point(u, v, z):
        return (x - v, y + u, z) if west else (x + u, y - v, z)

    def board(u, v, z, w, d, h, mat):
        p.block(*point(u, v, z), w, d, h, mat, west * pi / 2)

    board(0, 0.16, 0.038, width - 0.046, 0.296, 0.167, "pine")
    board(0, 0.16, 0.205, width, 0.336, 0.038, "wood")
    for row in range(2):
        v, z = 0.247 - row * 0.162, 0.24 + row * 0.084
        board(0, v, 0.235, width - 0.014, 0.15, z - 0.188, "sap")
        board(0, v, z + 0.05, width - 0.032, 0.124, 0.007, "beam")
        for i in range(3):
            u = width * (i - 1) * 0.307
            if silk:
                for layer, mat in enumerate(("canvas", ("jade", "cinnabar", "wheat")[i])):
                    start = point(u - width * 0.143, v, z + 0.092 + layer * 0.07)
                    end = point(u + width * 0.143, v, z + 0.092 + layer * 0.07)
                    p.rod(start, end, 0.041, mat)
            else:
                for j in range(3):
                    a, b, c = point(u + (j - 1) * width * 0.09, v + (j % 2) * 0.052, z + 0.054)
                    mat = ("cinnabar", "wheat", "leaf")[(i + row) % 3]
                    p.turned(a, b, c, [(0, 0.032), (0.052, 0.06), (0.097, 0.025)], mat, 8)
    # Cane braces and broad stripes. The short curtains carry the shop colour.
    for s in (-1, 1):
        u = width * 0.465 * s
        p.rod(point(u, 0, 0.434), point(u, 0.329, 0.631), 0.014, "pine")
    for i in range(7):
        a, b = (i - 3.5) * width / 7, (i - 2.5) * width / 7
        p.mesh.hexa(
            [
                point(u, v, z + dz)
                for dz in (-0.026, 0)
                for u, v, z in ((a, 0, 0.792), (b, 0, 0.792), (b, 0.348, 0.646), (a, 0.348, 0.646))
            ],
            p.mat[colour if i % 2 == 0 else "ivory"],
        )
        board((a + b) / 2, 0.34, 0.546, b - a - 0.008, 0.021, 0.089, colour)
        board((a + b) / 2, 0.343, 0.562, b - a - 0.008, 0.023, 0.013, "ivory")


def _lane(p):
    # Tiled merchants' houses on either side of a short, open-ended walk.
    for x, y, w, d, height, brick in (
        (-0.494, 0.726, 1.415, 0.988, 0.492, False),
        (0.912, 0.138, 0.804, 2.202, 0.741, True),
    ):
        p.block(x, y, 0.031, w, d, 0.796, "dark")
        for a in (-1, 1):
            for b in (-1, 1):
                cx, cy = x + a * w / 2, y + b * d / 2
                p.block(cx, cy, 0.03, 0.088, 0.088, 0.812, "red")
                p.block(cx, cy, 0.03, 0.104, 0.104, 0.14, "stone")
        p.stripe(x, y, 0.8, w + 0.202, d + 0.202, 0.092)
        p.hall(
            x,
            y,
            0.912,
            w,
            d,
            height,
            2 if brick else 3,
            5 if brick else 2,
            "pine",
            "brick" if brick else "ivory",
            "paper",
            False,
        )
        p.cover(x, y, 0.951 + height, w + 0.345, d + 0.36, 0.343)
    # Slatted sidelight in the brick wall at the lane end.
    p.block(-1.211, 0.726, 0.045, 0.047, 0.958, 0.753, "brick")
    p.block(-1.253, 0.726, 0.211, 0.069, 0.749, 0.495, "pine")
    p.block(-1.296, 0.726, 0.239, 0.025, 0.682, 0.422, "paper")
    for i in range(7):
        p.block(-1.317, 0.411 + i * 0.105, 0.23, 0.032, 0.023, 0.448, "beam")
    for i in range(3):
        p.block(-1.321, 0.726, 0.239 + i * 0.206, 0.036, 0.744, 0.028, "beam")
    p.block(-1.305, 0.726, 0.186, 0.134, 0.842, 0.052, "stone")
    p.rail(-1.268, 0.098, 0.914, 1.573, 0, 8, 0.146)
    for x in (-0.862, -0.127):
        _counter(p, x, 0.202, 0.727, "cinnabar")
    _counter(p, 0.92, -0.99, 0.901, "team", silk=True)
    for y in (-0.324, 0.731):
        _counter(p, 0.475, y, 1.018, "jade", west=True)
    # Tall lacquered merchant board above the silk shop with a gold knot.
    p.block(0.92, -1.067, 0.95, 0.298, 0.066, 0.789, "gilt")
    p.block(0.92, -1.106, 0.978, 0.256, 0.021, 0.733, "red")
    for z in (1.186, 1.33, 1.474):
        p.mesh.box((0.92, -1.128, z), (0.139, 0.023, 0.139), p.mat["gilt"], (0, pi / 4, 0))
        p.rod((0.92, -1.141, z), (0.92, -1.152, z), 0.036, "red")
    for s in (-1, 1):
        p.lantern(0.92 + s * 0.308, -1.13, 1.457, 1.24)

    # The cord spans the open court, clear of the market's trading aisle.
    def cord(i):
        return -1.31 + 1.736 * i / 8, -0.653, 1.426 - 0.22 * sin(pi * i / 8)

    p.post(*cord(0)[:2], 0.032, 1.422, 0.026, "pine")
    for i in range(8):
        p.rod(cord(i), cord(i + 1), 0.011, "beam")
        if i % 2 == 1:
            p.lantern(*cord(i), 1.173)
    p.flag(-1.31, -0.653, 1.399, 0.862, 0.406, -0.43)
    for i in range(2):
        p.jar(-1.205, -0.406 + i * 0.255, 0.034, 0.114, ("jade", "tile")[i], True)


def _noodles(p, x, y, z):
    """Rooftop noodle shop sign, facing the junction between the two streets."""
    p.turned(x, y, z, [(0, 0.176), (0.066, 0.17), (0.175, 0.346), (0.361, 0.447)], "cinnabar", 32)
    p.post(x, y, z + 0.298, 0.033, 0.43, "ivory")
    p.post(x, y, z + 0.36, 0.038, 0.46, "light")
    p.post(x, y, z + 0.397, 0.008, 0.416, "ochre")
    for i in range(5):
        p.rod(
            (x - 0.11 + i * 0.054, y + 0.06 - i * 0.054, z + 0.406),
            (x + 0.07 + i * 0.044, y - 0.085 - i * 0.044, z + 0.792 - i * 0.023),
            0.025,
            "wheat",
        )
    for s in (-1, 1):
        p.rod(
            (x + 0.061, y - 0.129 + 0.042 * s, z + 0.768),
            (x + 0.541 + 0.058 * s, y - 0.523, z + 0.531 + s * 0.064),
            0.017,
            "ink",
            0.031,
        )
    for dx, dy, mat in ((-0.236, 0.088, "leaf"), (-0.17, -0.136, "leaf"), (0.143, 0.148, "ivory")):
        p.post(x + dx, y + dy, z + 0.401, 0.057, 0.106, mat)
        if mat == "ivory":
            p.post(x + dx, y + dy, z + 0.457, 0.023, 0.056, "wheat")


def _planter(p, x, y, z):
    p.turned(x, y, z, [(0, 0.073), (0.126, 0.112), (0.142, 0.115)], "tile", 12)
    p.post(x, y, z + 0.139, 0.016, 0.118, "ivory")
    p.post(x, y, z + 0.155, 0.116, 0.026, "pine")
    for i in range(15):
        angle = i * 2.4
        a, b = cos(angle), sin(angle)
        reach = 0.12 - 0.006 * i
        tip = (x + reach * a, y + reach * b, z + 0.272 + i * 0.012)
        p.rod((x, y, z + 0.193), tip, 0.048, ("jade", "leaf", "grass")[i % 3], 0.029)


def _arcade(p):
    # The large blue panes stay dim between the lit shops and the sign bands.
    p.mat["glass"].name = "market_arcade_glass"
    p.mat["paper"].name = "market_arcade_shop"
    p.mat["light"] = kit.solid_emission("market_arcade_sign", (2.75, 1.61, 0.69))
    # Two floors of shops wrap around an elevated corner restaurant.
    for i, (x, y, w, d, colour) in enumerate(
        (
            (0.144, 0.415, 2.342, 1.822, "team"),
            (0.161, 0.468, 2.242, 1.731, "cinnabar"),
            (0.456, 0.751, 1.65, 1.085, "team"),
        )
    ):
        base = (0.032, 0.839, 1.442)[i]
        cap = base + (0.68 if not i else 0.476)
        p.block(x, y, base, w, d, cap - base, "ink")
        for side, length in enumerate((w, d)):
            count = round(length / 0.323)
            pitch = length / count
            for j in range(count):
                u = (j + 0.5) * pitch - length / 2
                a, b = (x - w / 2 - 0.013, y + u) if side else (x + u, y - d / 2 - 0.013)

                def pane(offset, out, level, width, depth, height, tint):
                    ax, by = (a - out, b + offset) if side else (a + offset, b - out)
                    p.block(ax, by, base + level, width, depth, height, tint, side * pi / 2)

                entry = not i and side and j in (1, 2)
                pane(
                    0,
                    0,
                    0.018 if entry else 0.051,
                    pitch - 0.021,
                    0.024,
                    cap - base - 0.083,
                    "glass" if j % 4 or entry else "paper",
                )
                pane(-pitch / 2, 0.022, 0.005, 0.029, 0.045, cap - base - 0.032, "lead")
                pane(0, 0.023, cap - base - 0.157, pitch, 0.027, 0.024, "ink")
                if entry:
                    pane((1.5 - j) * 0.478, 0.042, 0.163, 0.02, 0.032, 0.177, "gilt")
                else:
                    pane(0, 0.017, 0.057, 0.011, 0.013, cap - base - 0.094, "lead")
                    pane(0, 0.022, 0.02, pitch, 0.056, 0.052, "stone")
        p.block(x, y, cap, w + 0.195, d + 0.193, 0.103, colour)
        p.block(x, y, cap + 0.103, w + 0.205, d + 0.203, 0.024, "ivory")
        p.block(x, y, cap - 0.028, w + 0.188, d + 0.186, 0.028, "light")
    _counter(p, -0.427, -0.524, 1.133, "jade")
    _counter(p, 0.739, -0.524, 1.083, "cinnabar")
    _counter(p, -1.067, 0.891, 0.846, "team", west=True, silk=True)
    # Recessed shop doors beneath a short marquee on the cross street.
    p.block(-1.23, 0.105, 0.598, 0.363, 0.689, 0.056, "lead")
    p.block(-1.411, 0.105, 0.594, 0.023, 0.684, 0.023, "light")
    for offset in (-0.254, 0.254):
        p.rod((-1.055, 0.105 + offset, 0.726), (-1.382, 0.105 + offset, 0.65), 0.013, "lead")
    for i in range(4):
        p.block(-1.331, -0.125 + i * 0.154, 0.456, 0.018, 0.145, 0.148, "cinnabar")
        p.block(-1.345, -0.125 + i * 0.154, 0.493, 0.016, 0.062, 0.068, "ivory")
    p.block(-1.192, 0.103, 0.03, 0.33, 0.647, 0.029, "stone")
    # Roof terrace with a row of glazed plant tubs.
    p.rail(-0.027, -0.457, 1.442, 1.37, 0, 6, 0.153, "lead")
    p.rail(-0.997, 0.45, 1.442, 0, 0.865, 4, 0.153, "lead")
    for i in range(3):
        _planter(p, 0.113 + i * 0.518, -0.244, 1.442)
    _planter(p, -0.745, 0.92, 1.442)
    p.block(-0.537, -0.061, 1.434, 0.942, 0.967, 0.14, "ink")
    _noodles(p, -0.55, -0.094, 1.573)
    p.flag(0.778, 0.788, 1.991, 0.646, 0.455, -0.483)
    # A projecting enamel tea sign and its backlit cup and saucer.
    for level in (0.938, 1.272):
        p.block(-0.985, -0.336, level, 0.186, 0.088, 0.058, "lead")
    p.block(-1.174, -0.419, 0.886, 0.396, 0.132, 0.733, "ink")
    p.block(-1.174, -0.497, 0.919, 0.355, 0.042, 0.667, "aqua")
    p.block(-1.174, -0.525, 1.043, 0.236, 0.022, 0.028, "light")
    p.block(-1.174, -0.525, 1.105, 0.175, 0.022, 0.148, "light")
    for i in (-1, 1):
        p.rod((-1.174 + i * 0.039, -0.525, 1.308), (-1.21 + i * 0.039, -0.525, 1.429), 0.014, "light")
    # Cooling plant, ducts and flashing behind the last shop floor.
    for y in (0.135, 1.367):
        p.block(0.456, y, 2.045, 1.824, 0.057, 0.072, "lead")
        p.block(0.456, y, 2.117, 1.834, 0.068, 0.016, "stone")
    for x in (-0.426, 1.338):
        p.block(x, 0.751, 2.045, 0.058, 1.189, 0.067, "lead")
        p.block(x, 0.751, 2.112, 0.066, 1.189, 0.018, "stone")
    for y in (0.49, 1.024):
        p.block(0.082, y, 2.042, 0.423, 0.437, 0.174, "stone")
        for i in range(4):
            p.block(-0.132, y, 2.066 + 0.037 * i, 0.019, 0.365, 0.018, "ink")
        p.block(0.393, y, 2.046, 0.234, 0.146, 0.105, "lead")
        p.post(0.082, y, 2.214, 0.023, 0.165, "ink")
        for j in range(3):
            p.block(0.082, y, 2.237, 0.299, 0.022, 0.014, "stone", j * pi / 3)


def build(p, modern: bool):
    p.mat["leaf"] = kit.paint("market jade fruit", (0.294, 0.514, 0.067))
    p.path(0, 0, 2.863, 2.871, 10, 10, z=0.012)
    if modern:
        _arcade(p)
    else:
        _lane(p)
