"""An illustrated scroll court below a brick repository, then a cedar reading room."""

from math import cos, pi, sin

import kit
from quarter_medieval import stacks


def _scroll(p, modern):
    # A lacquered table with a mountain landscape unrolled between two dowels.
    x, y = -0.357, -0.415
    for side in (-1, 1):
        a = x + side * 0.446
        for b in (y - 0.178, y + 0.178):
            p.block(a, b, 0.294, 0.076, 0.068, 0.315, "ink")
            p.block(a, b, 0.317, 0.081, 0.073, 0.042, "gilt")
        p.block(a, y, 0.351, 0.055, 0.352, 0.043, "red")
    p.block(x, y, 0.557, 1.081, 0.447, 0.079, "red")
    p.block(x, y, 0.626, 1.185, 0.531, 0.031, "gilt")
    p.block(x, y, 0.651, 1.193, 0.542, 0.039, "red")
    p.block(x, y, 0.69, 0.884, 0.406, 0.022, "ivory")
    for side in (-1, 1):
        a = x + side * 0.432
        p.rod((a, y - 0.246, 0.74), (a, y + 0.246, 0.74), 0.031, "gilt")
        p.rod((a, y - 0.206, 0.74), (a, y + 0.206, 0.74), 0.057, "canvas")
        p.block(a - side * 0.075, y, 0.712, 0.031, 0.399, 0.005, "jade")
    p.post(x + 0.167, y + 0.091, 0.712, 0.009, 0.072, "cinnabar")
    for u, v, size, color in (
        (-0.153, -0.058, 0.163, "slate"),
        (0.018, -0.091, 0.139, "jade"),
        (0.197, -0.113, 0.09, "ink"),
    ):
        p.mesh.loft(
            [
                [(x + u + a * size, y + v + b * size, z) for a, b in ((-1, 0), (1, 0), (0.12, 1))]
                for z in (0.712, 0.719)
            ],
            p.mat[color],
        )
    p.block(x - 0.282, y - 0.129, 0.712, 0.055, 0.054, 0.007, "cinnabar")
    # A paper task light on a bronze foot, or a cantilevered reading lamp.
    a, b = x + 0.517, y + 0.181
    p.post(a, b, 0.69, 0.037, 0.066, "ink")
    if modern:
        p.rod((a, b, 0.721), (a + 0.022, b, 0.947), 0.016, "ink")
        p.rod((a + 0.022, b, 0.947), (a - 0.167, b, 0.95), 0.016, "ink")
        a -= 0.168
    else:
        p.post(a, b, 0.726, 0.051, 0.036, "bronze")
    p.post(a, b, 0.88 if modern else 0.758, 0.051 if modern else 0.17, 0.064, "task")
    p.turned(a, b, 0.924, [(0, 0.097), (0.051, 0.062), (0.067, 0.027)], "jade")


def _endcases(p):
    # Shallow shelves facing both streets, backed by the tall stacks.
    for side in (False, True):

        def at(u, v):
            return (-1.068 - v, 0.82 + u) if side else (0.85 + u, -1.074 - v)

        for i in range(5):
            z = 0.309 + i * 0.183
            p.block(*at(0, -0.029), z, 0.435, 0.122, 0.028, "wood", side * pi / 2)
            if i < 4:
                for j in range(5):
                    mat = ("brick", "wheat", "jade", "ivory", "red")[(i + j) % 5]
                    p.block(*at((j - 2) * 0.073, -0.029), z + 0.028, 0.063, 0.101, 0.139, mat, side * pi / 2)
        for sign in (-1, 1):
            p.block(*at(sign * 0.209, -0.031), 0.298, 0.032, 0.13, 0.772, "beam", side * pi / 2)


def _repository(p):
    # Raised iron gallery. Scroll cases face into the court on the low return.
    p.walk(-0.307, 0.876, 0.288, 1.632, 0.859, 0.841, 3)
    p.walk(0.915, -0.345, 0.288, 0.808, 1.524, 0.842, 3, True, False)
    stacks(p, -0.277, 0.808, 18)
    for row in range(4):
        z = 0.324 + row * 0.181
        p.block(0.924, -0.348, z, 0.315, 1.409, 0.032, "beam")
        for i in range(12):
            y = -0.982 + 0.115 * i
            mat = p.rng.choice(("canvas", "straw", "ivory", "jade"))
            p.rod((0.751, y, z + 0.104), (1.054, y, z + 0.104), 0.051, mat)
            p.rod((0.732, y, z + 0.104), (0.755, y, z + 0.104), 0.022, "wood")
    for y in (-1.046, 0.351):
        p.block(0.904, y, 0.30, 0.292, 0.032, 0.76, "beam")
    p.cover(0.919, -0.278, 1.244, 1.107, 1.963, 0.382)
    p.lantern(0.534, -1.046, 1.178, 0.921)
    # Red brick piers, cut-stone bands and arched bronze-framed windows.
    for x, y, w, d, bottom, top, n in (
        (-0.311, 0.881, 1.59, 0.82, 1.204, 2.007, 3),
        (0.894, 0.889, 0.827, 0.88, 0.295, 2.418, 2),
    ):
        p.block(x, y, bottom, w, d, top - bottom, "brick")
        for dz in (0.228, 0.542):
            p.block(x, y, top - dz, w + 0.024, d + 0.024, 0.033, "chalk")
        for side, count, span in ((False, n, w), (True, 2, d)):
            for i in range(count):
                u = (i + 0.5 - count / 2) * span / count
                a, b = (x - w / 2 - 0.023, y + u) if side else (x + u, y - d / 2 - 0.023)
                p.arch(a, b, top - 0.651, span / count * 0.57, 0.538, side, "glass" if i else "paper", "ivory", 0.034)
        for dx in (-w / 2, w / 2):
            for dy in (-d / 2, d / 2):
                p.block(x + dx, y + dy, bottom, 0.062, 0.062, top - bottom, "stone")
                for i in range(4):
                    p.block(x + dx, y + dy, top - 0.191 * (i + 1), 0.109, 0.111, 0.084, "ivory")
        p.block(x, y, top - 0.039, w + 0.12, d + 0.12, 0.089, "ivory")
        p.stripe(x, y, top + 0.049, w + 0.15, d + 0.15, 0.056)
    # A square ventilation lantern rises clear of the tiled hip.
    p.cover(-0.341, 0.883, 2.154, 1.968, 1.089, 0.393)
    x, y = 0.894, 0.889
    p.cover(x, y, 2.579, 1.134, 1.132, 0.342)
    p.block(x, y, 2.769, 0.339, 0.345, 0.277, "bronze")
    for i in range(3):
        p.block(x, y, 2.897 + i * 0.05, 0.375, 0.387, 0.021, "jade")
    p.turned(x, y, 3.046, [(0, 0.321), (0.124, 0.089), (0.164, 0.042)], "bronze", 8)
    p.post(x, y, 3.192, 0.068, 0.035, "gilt")
    p.block(-0.33, 0.385, 1.184, 1.624, 0.251, 0.059, "stone")
    p.rail(-1.086, 0.271, 1.243, 1.541, 0, 10, 0.198, "ink")
    for i in range(10):
        p.block(-1.011 + i * 0.154, 0.261, 1.316, 0.065, 0.025, 0.067, "gilt", pi / 4)
    p.tree(-1.04, 0.076, 0.849, autumn=True, base=0.308)


def _folio(p, x, y, z, length, width, curl, side=False):
    """Layered folded plates with a timber soffit and raised tips at the outer edge."""

    def at(u, v, h):
        c = curl * max(0, 1 - u * 2.21) ** 2
        a = length * (u - 0.5)
        b = width * v
        return (x + b, y + a, z + c + h) if side else (x + a, y + b, z + c + h)

    for base, depth, mat in ((0, 0.062, "wood"), (0.061, 0.036, "lead"), (0.097, 0.071, "ivory")):
        p.mesh.loft(
            [
                [at(i / 18, v, base + h) for v, h in ((-0.5, 0), (0.5, 0), (0.5, depth), (-0.5, depth))]
                for i in range(19)
            ],
            p.mat[mat],
        )
    for i in range(12):
        u = i / 11
        p.rod(at(u, -0.48, -0.008), at(u, 0.48, -0.008), 0.019, "sap")
    for i in (-1, 1):
        p.mesh.tube([at(j / 18, 0.498 * i, 0.082) for j in range(19)], 0.019, p.mat["team"])
        p.rod(at(0.107, 0.30 * i, -curl * 0.91), at(0.018, 0.30 * i, 0), 0.036, "wood")
        p.rod(at(0.107, 0.30 * i, -curl * 0.91), at(0.226, 0.30 * i, 0), 0.036, "wood")


def _roof_garden(p):
    # Glazed ridge lights sit on bronze kerbs. Match the short end of the
    # folded plate where it has flattened out above the archive.
    p.block(0.765, 0.937, 2.655, 0.994, 0.582, 0.061, "bronze")
    for s in (-1, 1):
        p.mesh.box((0.765, 0.937 + s * 0.134, 2.747), (0.939, 0.278, 0.031), p.mat["teal"], (s * -0.317, 0, 0))
        for i in range(6):
            x = 0.298 + i * 0.186
            p.rod((x, 0.937 + s * 0.27, 2.718), (x, 0.937, 2.806), 0.018, "jade")
    p.rod((0.269, 0.937, 2.813), (1.26, 0.937, 2.813), 0.02, "gilt")
    p.block(0.968, -0.118, 1.317, 0.794, 0.503, 0.079, "lead")
    p.block(0.968, -0.118, 1.386, 0.815, 0.527, 0.026, "ivory")
    p.block(0.968, -0.118, 1.413, 0.739, 0.461, 0.019, "earth")
    for i in range(9):
        for j in range(5):
            x = 0.645 + i * 0.08 + p.rng.uniform(-0.025, 0.025)
            y = -0.295 + j * 0.085 + p.rng.uniform(-0.025, 0.025)
            z = 1.425 + p.rng.uniform(0.07, 0.164)
            p.rod((x, y, 1.423), (x, y, z), 0.074, "grass", 0.026)
            for a in (i, i + 2, i + 4):
                tip = (x + 0.047 * cos(a), y + 0.053 * sin(a), z + p.rng.uniform(-0.032, 0.067))
                p.rod((x, y, z - 0.069), tip, 0.041, p.rng.choice(("jade", "grass", "moss")), 0.012)
            if (i + 3 * j) % 7 == 3:
                p.post(x, y, z, 0.039, 0.026, "ivory")


def _reading_room(p):
    # The glass screens slide back behind cedar fins. The wide ground-floor
    # openings are deep enough to keep the shelves in shade.
    stacks(p, -0.239, 0.762, 19)
    stacks(p, 0.893, -0.285, 19, True)
    for side, cx, cy, span in ((False, -0.246, 0.818, 1.701), (True, 0.875, -0.291, 1.529)):
        for i in range(4):
            u = (i / 3 - 0.5) * span
            a, b = (cx - 0.397, cy + u) if side else (cx + u, cy - 0.397)
            for s in (0, 1):
                x, y = (a + 0.792 * s, b) if side else (a, b + 0.792 * s)
                p.block(x, y, 0.299, 0.063, 0.063, 0.912, "lead")
                p.block(x, y, 0.347, 0.073, 0.074, 0.588, "wood")
                p.block(x, y, 0.964, 0.081, 0.081, 0.067, "gilt")
        p.block(cx, cy, 1.074, 0.881 if side else span, span if side else 0.868, 0.086, "lead")
    _folio(p, 0.882, -0.297, 1.151, 1.929, 1.154, 0.31, True)
    p.block(0.869, 0.879, 0.296, 0.735, 0.782, 0.893, "ink")
    for i in range(7):
        p.block(0.499, 0.607 + 0.089 * i, 0.316, 0.046, 0.043, 0.766, "sap")
    # Stagger the upper floor toward the spine, exposing a reading balcony.
    for x, y, z, span, depth, height, count in (
        (0.09, 0.838, 1.162, 2.258, 0.864, 0.742, 13),
        (0.417, 0.935, 2.034, 1.55, 0.625, 0.476, 9),
    ):
        p.block(x, y, z, span, depth, height, "ink")
        p.stripe(x, y, z, span + 0.115, depth + 0.119, 0.063)
        for side, length, n in ((False, span, count), (True, depth, 5)):
            for i in range(n):
                t = length * ((i + 0.5) / n - 0.5)
                a, b = (x - span / 2, y + t) if side else (x + t, y - depth / 2)
                angle = side * pi / 2
                p.block(a, b, z + 0.093, length / n - 0.016, 0.019, height - 0.104, "glass" if i % 4 else "teal", angle)
                if i % 4 != 1:
                    a, b = (a - 0.059, b) if side else (a, b - 0.059)
                    p.block(a, b, z + 0.104, 0.042, 0.118, height - 0.111, "sap" if i % 2 else "wood", angle - 0.33)
        _folio(p, x, y, z + height - 0.018, span + 0.428, depth + 0.382, 0.252)
    p.block(-0.998, 0.047, 0.3, 0.267, 0.543, 0.142, "lead")
    p.block(-0.998, 0.047, 0.44, 0.275, 0.552, 0.044, "ivory")
    p.tree(-0.986, 0.048, 0.619, base=0.48)
    for i in range(4):
        p.turned(-0.985, -0.152 + 0.083 * i, 0.48, [(0, 0.076), (0.06, 0.062), (0.109, 0.024)], "stone", 7)
    _roof_garden(p)


def build(p, modern: bool):
    p.mat["task"] = kit.solid_emission("reading_lamp", (2.58, 1.472, 0.35))
    if modern:
        p.mat["teal"] = kit.paint("archive_teal", (0.035, 0.203, 0.253), metallic=0.32, roughness=0.19)
        p.mat["moss"] = kit.paint("library_moss", (0.325, 0.437, 0.091))
        _reading_room(p)
    else:
        _repository(p)
    _endcases(p)
    _scroll(p, modern)
    p.flag(1.076, -1.117, 0.298, 1.571, 0.404, -0.97)
