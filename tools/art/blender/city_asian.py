"""A trading quarter, from the clock exchange to the garden tower.

The municipal square, flag sockets and side street belong to cities.py.
The tea shops survive on the near corners when the warehouses grow up.
"""

from math import pi

import kit


def _shops(p, x, y, w, d, floors):
    """Post-and-beam stores. Split door curtains and glowing paper lanterns."""
    p.terrace(x, y, 0.018, w + 0.09, d + 0.06, 0.097)
    z = 0.115
    for i in range(floors):
        p.hall(x, y, z, w, d, 0.525, 3, 2, "pine" if i else "red", "ivory", door=i == 0)
        z += 0.55
        if i:
            p.block(x, y, z - 0.576, w + 0.29, d + 0.28, 0.047, "team")
            p.rail(x - w / 2 - 0.12, y - d / 2 - 0.113, z - 0.53, w + 0.24, 0, 6, 0.133, "red")
    p.roof(x, y, z, w + 0.36, d + 0.35, 0.267, trim="team")
    front = y - d / 2
    for i in (-1, 0, 1):
        a = x + i * w * 0.113
        p.block(a, front - 0.048, 0.365, w * 0.105, 0.02, 0.154, "team")
        p.block(a, front - 0.065, 0.412, 0.043, 0.013, 0.043, "ivory")
    for s in (-1, 1):
        p.lantern(x + s * w * 0.393, front - 0.144, 0.596, 0.857)
    p.lantern(x - w / 2 - 0.145, y, 0.596, 0.82)


def _warehouse(p, x, y, w, d, levels, wall):
    """Fireproof port buildings with cut stone plinths and iron lintels."""
    p.terrace(x, y, 0.025, w + 0.089, d + 0.089, 0.145)
    z = 0.17
    for floor in range(levels):
        p.block(x, y, z, w, d, 0.489, wall)
        for side, length in ((False, w), (True, d)):
            bays = round(length / 0.395)
            pitch = length / bays
            for i in range(bays):
                u = (i + 0.5 - bays / 2) * pitch
                a, b = (x - w / 2 - 0.01, y + u) if side else (x + u, y - d / 2 - 0.01)
                door = not side and not floor and i == bays // 2
                p.arch(
                    a,
                    b,
                    z + (0.008 if door else 0.084),
                    pitch * 0.61,
                    0.417 if door else 0.337,
                    side,
                    "dark" if door else "glass",
                    "stone",
                    0.024,
                )
        z += 0.489
        p.block(x, y, z, w + 0.087, d + 0.087, 0.051, "ivory")
        z += 0.051
    p.stripe(x, y, z, w + 0.047, d + 0.047, 0.084)
    return z + 0.104


def _exchange(p, level):
    """A square clock lantern above an arched masonry trading floor."""
    x, y = 0.015, 1.005
    z = _warehouse(p, x, y, 1.736, 1.533, 3 if level == 2 else 2, "brick")
    p.steps(x, y - 0.829, 0.171, 0.84, 4)
    for s in (-1, 1):
        p.block(x + s * 0.83, y - 0.755, 0.14, 0.125, 0.125, z - 0.14, "ivory")
        p.block(x - 0.855, y + s * 0.702, 0.14, 0.125, 0.125, z - 0.14, "ivory")
        # Enamel signboards on the two piers of the portico.
        p.post(x + s * 0.476, 0.014, 0.066, 1.095, 0.072, "red")
        p.block(x + s * 0.476, -0.058, 0.38, 0.098, 0.037, 0.66, "team")
        for k in range(4):
            p.block(x + s * 0.476, -0.083, 0.442 + k * 0.142, 0.064, 0.018, 0.06, "gilt")
        p.lantern(x + s * 0.325, -0.03, 1.102)
    p.block(x, 0.062, 1.099, 1.18, 0.34, 0.084, "beam")
    p.roof(x, 0.078, 1.178, 1.367, 0.697, 0.25, "jade", trim="team")
    if level == 2:
        p.hall(x, y, z, 1.714, 1.526, 0.548, 5, 4, "red", "ivory", "glass", False)
        z += 0.556
    p.roof(x, y, z, 2.324, 2.065, 0.562, "jade", trim="team")

    if level == 0:
        return

    # The clock lantern emerges through the copper roof's central ridge.
    z += 0.274
    p.block(x, y, z, 0.724, 0.724, 0.596, "ivory")
    for s in (-1, 1):
        for t in (-1, 1):
            p.block(x + s * 0.351, y + t * 0.351, z, 0.09, 0.09, 0.59, "red")
    for dx, dy in ((-1, 0), (0, -1)):

        def face(distance, u, h):
            return (x + dx * distance + dy * u, y + dy * distance + dx * u, z + 0.271 + h)

        p.rod(face(0.356, 0, 0), face(0.396, 0, 0), 0.22, "ink")
        p.rod(face(0.394, 0, 0), face(0.41, 0, 0), 0.184, "paper")
        for u, h in ((-0.102, 0.082), (0.118, 0.038)):
            p.rod(face(0.421, 0, 0), face(0.421, u, h), 0.022, "ink")
    p.block(x, y, z + 0.577, 0.917, 0.917, 0.09, "team")
    p.roof(x, y, z + 0.657, 1.081, 1.081, 0.283, "jade")
    p.post(x, y, z + 0.98, 0.172, 0.023, "gilt")
    kit.sphere(0.077, (x, y, z + 1.098), p.mat["gilt"])


def _port(p, level):
    _exchange(p, level)
    # The silk works, with a banded chimney and a glazed monitor for daylight.
    x, y = -1.76, 1.557
    z = _warehouse(p, x, y, 0.926, 1.374, 1 + level, "brick")
    p.roof(x, y, z, 1.639, 1.169, 0.317, turn=True)
    drop = (1.231, 0.622, 0)[level]
    p.rod((x, y + 0.323, z + 0.08), (x, y + 0.323, 3.065 - drop), 0.195, "brick", 0.131)
    for k in (2.514, 2.893, 3.012):
        p.post(x, y + 0.323, k - drop, 0.056, 0.171, "ivory")
    p.post(x, y + 0.323, 3.062 - drop, 0.01, 0.097, "ink")
    p.block(x, y - 0.253, z + 0.195, 0.405, 0.544, 0.271, "glass")
    p.block(x, y - 0.253, z + 0.466, 0.488, 0.628, 0.055, "roof")
    for i in (-1, 0, 1):
        p.block(x - 0.213, y - 0.253 + i * 0.197, z + 0.218, 0.04, 0.033, 0.251, "lead")
        p.block(x + i * 0.181, y - 0.534, z + 0.218, 0.037, 0.036, 0.25, "lead")
    if level == 0:
        return
    if level == 2:
        _engine_house(p)
    z = _warehouse(p, 1.785, 0.341, 0.954, 1.167, 2, "brick")
    p.roof(1.785, 0.341, z, 1.472, 1.22, 0.307, turn=True)
    _shops(p, -1.765, 0.241, 0.931, 0.695, level)


def _engine_house(p):
    z = _warehouse(p, 1.79, 1.773, 1.005, 1.013, 3, "ivory")
    # Engine-house glazing, brick chimneys and coping across the roof.
    p.block(1.79, 1.773, z, 1.134, 1.128, 0.075, "stone")
    p.block(1.79, 1.773, z + 0.073, 1.03, 1.025, 0.024, "roof")
    kit.tiled_gable(
        0.79,
        0.351,
        0.18,
        (1.789, 1.528, z + 0.125),
        p.mat["glass"],
        overhang=0.03,
        trim=p.mat["lead"],
        end_mat=p.mat["lead"],
    )
    for x in (1.618, 2.036):
        p.post(x, 2.012, z + 0.09, 0.606, 0.106, "brick")
        p.post(x, 2.012, z + 0.632, 0.073, 0.135, "ivory")
        p.post(x, 2.012, z + 0.705, 0.012, 0.069, "ink")


def _garden(p, x, y, z, width):
    """Planters of bamboo along the exposed cut edges of the upper floors."""
    p.block(x, y, z, width, 0.122, 0.093, "bronze")
    for i in range(22):
        a = x + width * ((i + 0.5) / 22 - 0.5)
        h = p.rng.uniform(0.161, 0.285)
        p.rod(
            (a, y, z + 0.089),
            (a, y + p.rng.uniform(-0.09, 0.069), z + h),
            0.058,
            "grass" if i % 3 else "leaf",
            0.021,
        )


def _garden_tower(p, level):
    """An asymmetrical shard with chamfered corners and a split lantern crown."""
    x, y = 0.15, 1.182
    p.terrace(x, y, 0.031, 1.873, 1.828, 0.17)
    p.steps(x, 0.249, 0.2, 1.055, 5)
    # Consecutive drums taper, split at the gardens, and end on an oblique cut.
    shape = [
        (-0.34, -0.5),
        (0.34, -0.5),
        (0.5, -0.34),
        (0.5, 0.34),
        (0.34, 0.5),
        (-0.34, 0.5),
        (-0.5, 0.34),
        (-0.5, -0.34),
    ]

    tiers = (
        (0.195, 1.33, 1.707, 1.755, 3, 0),
        (1.659, 2.745, 1.589, 1.467, 3, 0),
        (3.041, 4.029, 1.399, 1.118, 3, 0.417),
    )
    for tier, (lower, upper, w0, w1, floors, tilt) in enumerate(tiers):

        def point(a, b, t, extra=0):
            size = w0 + t * (w1 - w0) + extra
            # Carry the cut through the crown, even on the outlying lip.
            h = lower + t * (upper - lower) + (a - b) * tilt * t * size / w1
            return (x + a * size, y + b * size, h)

        def slab(start, end, overhang, mat):
            p.mesh.loft([[point(a, b, t, overhang) for a, b in shape] for t in (start, end)], p.mat[mat])

        slab(0, 1, -0.021, "ink")
        for i in range(floors):
            slab((i + 0.072) / floors, (i + 0.925) / floors, 0, "glass" if i % 2 else "sea")
            slab((i + 0.896) / floors, (i + 1) / floors, 0.064, "zinc")
        for (a, b), (c, d) in zip(shape, shape[1:] + shape[:1]):
            p.rod(point(a, b, 0), point(a, b, 1), 0.038, "ivory")
            for t in (0.25, 0.5, 0.75):
                if abs(a - c) + abs(b - d) < 0.5:
                    continue
                u, v = a + t * (c - a), b + t * (d - b)
                p.rod(point(u, v, 0), point(u, v, 1), 0.013, "zinc")
        slab(0.938, 1.003, 0.128, "team")
        slab(1.003, 1.056, 0.2, "ivory")
        if tilt:
            slab(1.055, 1.085, -0.01, "sea")
            for a in (-0.22, 0, 0.22):
                p.rod(point(a, -0.48, 1.089), point(a, 0.48, 1.089), 0.016, "zinc")
            continue
        if tier == level:
            # The tea garden moves up to the next setback as the tower grows.
            z = point(0, 0, 1.056)[2]
            _garden(p, x, y - w1 * 0.48, z, w1 * 0.712)
            p.tree(x - w1 * 0.307, y + 0.103, 0.425 if level else 0.697, True, z)
            p.block(x + 0.16, y + 0.15, z, 0.734, 0.54, 0.302, "glass")
            for i in range(4):
                p.block(x - 0.188 + i * 0.232, y - 0.122, z, 0.042, 0.059, 0.302, "red")
            p.block(x + 0.16, y + 0.15, z + 0.302, 0.917, 0.744, 0.061, "zinc")
            if not level:
                p.roof(x + 0.16, y + 0.15, z + 0.363, 1.016, 0.89, 0.205, "jade", trim="team")
            break
        p.block(x, y, upper, w1 * 0.59, w1 * 0.59, 0.38, "beam")
        _garden(p, x, y - w1 * 0.48, upper + 0.058, w1 * 0.712)
        for j in range(3):
            p.tree(x - w1 * 0.413, y + 0.3 * (j - 1), 0.304, j == 0, upper + 0.058)
        for a, b in shape:
            p.rod(point(a, b, 1), (x + a * (w1 - 0.14), y + b * (w1 - 0.14), upper + 0.354), 0.043, "cinnabar")
    p.block(x, 0.231, 0.661, 1.241, 0.511, 0.094, "team")
    for i in (-1, 1):
        p.post(x + i * 0.514, 0.068, 0.016, 0.681, 0.046, "red")
        p.lantern(x + i * 0.377, 0.049, 0.672, 0.806)
    p.block(x, 0.231, 0.755, 1.32, 0.527, 0.057, "ivory")


def _apartments(p, x, y, w, d, floors):
    """Recessed wrap-around balconies step back from the last two storeys."""
    p.terrace(x, y, 0.021, w + 0.135, d + 0.135, 0.114)
    z = 0.135
    for i in range(floors):
        if i == floors - 2:
            w -= 0.215
            d -= 0.215
        p.block(x, y, z, w, d, 0.34, "ink")
        for side in (0, 1):
            for j in range(4):
                off = (j - 1.5) * (w if not side else d) / 4
                a, b = (x - w / 2, y + off) if side else (x + off, y - d / 2)
                p.block(
                    a,
                    b,
                    z + 0.016,
                    (d if side else w) * 0.22,
                    0.031,
                    0.27,
                    "glass" if (i + j) % 3 else "sea",
                    side * pi / 2,
                )
        rim = "zinc" if x > 0 and not (i % 2) else "ivory"
        p.block(x, y, z + 0.279, w + 0.211, d + 0.211, 0.065, rim)
        if i == floors - 3:
            _garden(p, x, y - d / 2 - 0.046, z + 0.344, w)
        if x < 0:
            # External galleries and a timber sun screen over the stairwell.
            p.rail(x - w / 2 - 0.086, y - d / 2 - 0.095, z, 0, d + 0.19, 5, 0.095, "zinc")
            for j in range(3):
                p.block(x - w / 2 + j * 0.094, y - d / 2 - 0.113, z, 0.053, 0.108, 0.344, "copper")
        z += 0.344
    if x > 0:
        p.block(x - w / 2, y - d / 2, 0.13, 0.14, 0.14, z, "copper")
    p.block(x, y, z, w + 0.18, d + 0.18, 0.104, "team")
    p.block(x, y, z + 0.104, w + 0.208, d + 0.208, 0.054, "ivory")
    p.block(x, y, z + 0.158, w + 0.093, d + 0.093, 0.019, "roof")
    p.block(x + 0.055, y + d * 0.228, z + 0.177, w * 0.693, d * 0.41, 0.181, "zinc")
    p.block(x + 0.055, y + d * 0.228, z + 0.357, w * 0.715, d * 0.42, 0.04, "ivory")
    if x < 0:
        p.tree(x - 0.219, y - 0.207, 0.426, False, z + 0.176)
        _garden(p, x, y - d * 0.444, z + 0.177, w)
    else:
        for i in (-1, 1):
            a = x + w * 0.228 * i
            p.block(a, y - 0.151, z + 0.177, 0.227, 0.201, 0.111, "zinc")
            p.post(a, y - 0.151, z + 0.288, 0.019, 0.081, "ink")


def _courtyard(p, level):
    """A walled maple garden and a tea terrace on the future east block."""
    p.block(1.789, 2.266, 0.025, 1.112, 0.124, 0.352, "chalk")
    p.block(1.789, 2.266, 0.377, 1.166, 0.159, 0.073, "roof")
    p.rail(2.339, 2.255, 0.038, 0, -1.122, 5)
    p.tree(1.766, 1.712, 1.313, autumn=True)
    p.tree(2.054, 1.152, 0.881)
    if not level:
        p.path(1.755, 0.382, 1.176, 1.28, 5, 6)
        p.rail(2.339, 1.134, 0.038, 0, -1.288, 5)
        # A low table flanked by benches beneath the maple.
        p.block(1.736, 0.48, 0.031, 0.279, 0.192, 0.206, "beam")
        p.block(1.736, 0.48, 0.237, 0.636, 0.326, 0.046, "wood")
        for y in (0.162, 0.799):
            p.block(1.736, y, 0.031, 0.536, 0.122, 0.105, "red")
            p.block(1.736, y, 0.136, 0.616, 0.156, 0.036, "wood")
        p.path(-1.755, 0.214, 1.204, 1.018, 5, 4)
        p.tree(-2.054, 0.245, 0.969)


def build(p, modern: bool, level=2):
    """Fill a five-tile civic lot while keeping the public square open."""
    if modern:
        p.mat["sea"] = kit.paint("bay_mirror", (0.025, 0.154, 0.224), roughness=0.2, metallic=0.28)
        p.mat["zinc"] = kit.paint("bay_zinc", (0.53, 0.675, 0.706), metallic=0.45)
        p.mat["leaf"] = kit.paint("bay_bamboo", (0.252, 0.427, 0.071))
        _garden_tower(p, level)
        _apartments(p, -1.648, 1.455, 1.028, 1.423, 3 + 2 * level)
        if level == 2:
            _apartments(p, 1.834, 1.588, 0.87, 1.281, 8)
        if level:
            _apartments(p, 1.81, 0.164, 0.864, 0.974, 1 + 2 * level)
            _shops(p, -1.625, 0.151, 1.156, 0.505, level)
    else:
        _port(p, level)
    if level < 2:
        _courtyard(p, level)
    # Keep the roof tip clear of the shorter west standard at street level.
    west = (-1.835, -1.593) if level else (-1.876, -1.418)
    _shops(p, *west, 0.714, 0.773, 1)
    _shops(p, 1.699, -1.211, 1.046, 0.783, 2 if level else 1)
    p.tree(-1.093, -1.249, 0.661, autumn=True)
    p.tree(1.815, -2.108, 0.728)
    p.tree(-1.035, 0.017, 0.666)
    p.tree(1.091, -0.395, 0.862, autumn=True)
