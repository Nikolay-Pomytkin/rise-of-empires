"""A vaulted palm house and a marine institute overlooking the teaching court."""

from math import cos, pi, sin

import kit


def _palm(p, x, y, z, size):
    """Broad folded leaves arch over the iron sill of the winter garden."""
    p.rod((x, y, z), (x, y, z + 0.16), 0.087, "tile", 0.122)
    p.post(x, y, z + 0.146, 0.039, 0.132, "rose")
    p.post(x, y, z + 0.18, size * 0.338, 0.034, "bark")
    for i in range(12):
        a = 2.4 * i
        reach = size * (0.58 - i * 0.02)
        rise = size * (0.44 + i * 0.056)
        rings = []
        for t in (0, 0.28, 0.55, 0.84, 1):
            u = t * reach
            h = z + 0.18 + size * 0.315 + rise * (1.97 * t - 1.46 * t**2)
            w = size * (0.125 * sin(t * pi) + 0.006)
            rings.append(
                [
                    (x + u * cos(a) - v * sin(a), y + u * sin(a) + v * cos(a), h + dz)
                    for v, dz in ((-w, 0), (0, w * 0.52), (w, 0), (0, w * 0.21))
                ]
            )
        p.mesh.loft(rings, p.mat["pinna" if i % 3 else "leaf"])


def _palm_house(p):
    """The arcades carry a ventilated iron and glass barrel vault."""
    p.walk(-0.348, 1, 0.025, 1.873, 0.858, 1.214, 3)
    p.walk(1.005, -0.376, 0.025, 0.749, 1.746, 1.214, 3, side=True)
    p.cover(1.01, -0.379, 1.344, 0.84, 1.926, 0.325)
    p.flag(1.265, -1.13, 1.39, 0.917, 0.415, -1.08)

    # The stone stair tower encloses the east end of the vault.
    p.block(0.985, 0.996, 0.021, 0.781, 0.889, 1.352, "wall")
    p.arch(0.977, 0.538, 0.052, 0.483, 1.084, fill="dark")
    p.house(0.984, 0.995, 1.335, 0.812, 0.846, 1.105, 2, False)
    p.block(0.984, 0.995, 2.469, 0.963, 0.948, 0.079, "ivory")
    p.cover(0.984, 0.995, 2.548, 1.019, 1.021, 0.412)
    p.turned(0.984, 0.995, 2.951, [(0, 0.087), (0.068, 0.065), (0.2, 0.007)], "gilt")

    # Open shutters to the street. The far glazing stays in place behind the palms.
    left, right = -1.288, 0.595
    p.block(-0.346, 1, 1.318, 1.952, 0.949, 0.117, "wall")
    p.block(-0.346, 1, 1.432, 1.901, 0.926, 0.074, "jade")
    p.block(-0.347, 1.398, 1.5, 1.882, 0.051, 0.569, "sea")
    for i in range(6):
        _palm(p, left + 0.157 + 0.314 * i, 0.742, 1.503, 0.314 if i % 2 else 0.373)
    _palm(p, 0.349, 0.901, 0.026, 0.702)
    _palm(p, 1.039, -1.179, 0.026, 0.529)

    def shell(x, a):
        return (x, 1 - 0.437 * cos(a), 2.045 + 0.481 * sin(a))

    angles = [i * pi / 20 for i in range(21)]
    p.mesh.loft([[shell(x, a) for a in angles] for x in (left, right)], p.mat["skylight"])
    for i in range(7):
        x = left + (right - left) * i / 6
        p.mesh.tube([shell(x, a) for a in angles], 0.031 if i % 2 == 0 else 0.016, p.mat["bronze"])
        for a in (0, pi):
            p.post(x, shell(x, a)[1], 1.471, 0.581, 0.029, "bronze")
        if i % 2 == 0:
            p.post(x, 0.562, 1.474, 0.11, 0.051, "gilt")
            p.post(x, 0.562, 1.975, 0.064, 0.046, "gilt")
    for a in angles[::4]:
        p.rod(shell(left, a), shell(right, a), 0.016, "jade")
    p.rod(shell(left, pi / 2), shell(right, pi / 2), 0.032, "gilt")

    # Radial fanlight, crossbar and a brass weather spike at the exposed gable.
    for a in angles[2:-1:2]:
        p.rod((left - 0.021, 1, 2.047), shell(left - 0.021, a), 0.014, "gilt")
    p.rod((left - 0.021, 0.547, 2.041), (left - 0.021, 1.453, 2.041), 0.038, "bronze")
    p.post(left, 1, 2.508, 0.17, 0.016, "gilt")
    kit.sphere(0.049, (left, 1, 2.655), p.mat["gilt"])
    for i in range(4):
        p.block(left, 0.674 + 0.218 * i, 1.513, 0.022, 0.195, 0.506, "glass" if i % 2 else "sea")
    for x, y in ((-0.974, 0.697), (0.737, -0.953)):
        p.post(x, y, 0.882, 0.293, 0.017, "bronze")
        p.post(x, y, 0.895, 0.14, 0.061, "lamp_globe")
        p.rod((x, y, 1.031), (x, y, 1.102), 0.092, "bronze", 0.021)


def _institute(p):
    """The wave crests over tall labs, then curls back down over a field station."""
    p.block(0.044, 1.239, 0.021, 2.538, 0.273, 1.18, "sea")
    p.block(1.246, -0.221, 0.021, 0.293, 2.139, 1.127, "sea")
    for turn, count in ((False, 4), (True, 3)):
        for i in range(count):
            u = -1.158 + i * 0.734
            x, y = (0.695, u) if turn else (u, 0.636)
            p.post(x, y, 0.025, 0.287, 0.112, "wall")
            p.post(x, y, 0.311, 0.067, 0.103, "aqua")
            for s in (-1, 1):
                top = (x, y + s * 0.221) if turn else (x + s * 0.221, y)
                p.rod((x, y, 0.366), (*top, 1.083), 0.087, "wall", 0.043)
            p.block(x, y, 1.016, 0.514, 0.131, 0.058, "lead", turn * pi / 2)
    p.block(0.03, 0.992, 1.07, 2.679, 0.981, 0.117, "wall")
    p.stripe(0.029, 0.993, 1.182, 2.627, 0.923, 0.068)

    # Curtain wall follows a continuous concrete shell. The larger crest lifts
    # away from the rear wall, exposing tall windows to the teaching court.
    def height(t, y):
        return 2.33 + 0.438 * cos(2.15 * pi * t + 0.31) + (t - 0.28) * (1.47 - y) * 0.598

    def point(t, y, dz=0):
        return (-1.417 + t * 2.884, y, height(t, y) + dz)

    def strip(lo, hi, front, rear, bottom, top, mat):
        p.mesh.loft(
            [
                [point(i / 48, y, h) for y, h in ((front, bottom), (rear, bottom), (rear, top), (front, top))]
                for i in range(lo, hi + 1)
            ],
            p.mat[mat],
        )

    strip(0, 48, 0.481, 1.511, -0.116, 0.018, "ivory")
    strip(1, 47, 0.511, 1.475, -0.181, -0.114, "aqua")
    strip(3, 45, 0.746, 1.251, 0.016, 0.038, "skylight")
    for i in range(3, 46, 3):
        p.rod(point(i / 48, 0.737, 0.049), point(i / 48, 1.267, 0.049), 0.018, "ivory")
    for i in range(2, 46, 4):
        # Two banks of labs stay occupied after sunset.
        p.mesh.hexa(
            [
                point(t, y, -0.16) if upper else (point(t, y)[0], y, 1.248)
                for upper in (False, True)
                for t, y in ((i / 48, 0.646), ((i + 4) / 48, 0.646), ((i + 4) / 48, 1.372), (i / 48, 1.372))
            ],
            p.mat["glass" if i in (14, 18, 30, 34) else "sea"],
        )
    for i in range(2, 47, 4):
        x, y, h = point(i / 48, 0.626)
        p.block(x, y, 1.238, 0.028, 0.084, h - 1.384, "bronze")
        if i <= 10 or i > 33:
            p.block(x, y - 0.015, 1.271, 0.046, 0.206, h - 1.422, "wall", 0.24)
    for i in range(4):
        x = -1.307
        y = 0.651 + 0.236 * i
        p.block(x, y, 1.251, 0.076, 0.042, height(0.038, y) - 1.414, "wall")
    p.block(0.03, 0.625, 1.516, 2.646, 0.06, 0.036, "lead")

    # Shorter outdoor lab with palms protected by a slatted sunshade.
    p.block(1.02, -0.409, 1.066, 0.842, 1.878, 0.136, "wall")
    p.stripe(1.023, -0.416, 1.197, 0.791, 1.842, 0.058)
    p.block(1.021, -0.389, 1.254, 0.827, 1.815, 0.058, "ivory")
    for y in (-1.028, -0.618, -0.201, 0.229):
        _palm(p, 0.889, y, 1.309, 0.428 if y < -0.12 else 0.498)
    for y in (-0.848, 0.331):
        p.post(1.31, y, 1.281, 0.934, 0.041, "lead")
        p.rod((1.31, y, 2.208), (0.981, y, 2.088), 0.037, "lead")
    for i in range(5):
        p.block(0.973 + 0.087 * i, -0.256, 2.109 + 0.032 * i, 0.054, 1.377, 0.049, "wood")
    p.rail(0.633, -1.214, 1.305, 0, 1.583, 5, 0.119, "lead")
    for x, y in ((-0.796, 0.557), (0.639, -0.783)):
        p.post(x, y, 0.892, 0.188, 0.067, "lead")
        p.post(x, y, 0.834, 0.067, 0.063, "lamp_globe")
    p.flag(1.218, -1.17, 1.301, 1.352, 0.393, -1.066)


def build(p, modern: bool):
    p.mat["sea"] = kit.paint("institute sea", (0.013, 0.162, 0.212), roughness=0.19)
    p.mat["skylight"] = kit.paint("institute skylight", (0.183, 0.527, 0.535), roughness=0.17)
    p.mat["leaf"] = kit.paint("institute fern", (0.282, 0.52, 0.064))
    p.mat["pinna"] = kit.paint("palm leaf", (0.073, 0.32, 0.048))
    # Keep the backlit leaves visible in the shade of the glass canopy.
    for key, strength in (("leaf", 0.29), ("pinna", 0.12)):
        shader = p.mat[key].node_tree.nodes["Principled BSDF"]
        shader.inputs["Emission Color"].default_value = (0.16, 0.49, 0.038, 1)
        shader.inputs["Emission Strength"].default_value = strength
    lamp = (1.7, 2.2, 2.65) if modern else (3.1, 1.55, 0.49)
    p.mat["lamp_globe"] = kit.solid_emission("institute lamp", lamp)
    if modern:
        _institute(p)
    else:
        _palm_house(p)
