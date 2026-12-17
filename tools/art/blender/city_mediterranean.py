"""Mediterranean city blocks around the civic square, in ground tiles."""

from math import cos, pi, sin

import kit
import rares


def _cypress(p, x, y, h, z=0.035):
    """A broken spire of dark evergreen above a ceramic planter."""
    p.rod((x, y, z), (x, y, z + h * 0.18), h * 0.074, "tile", h * 0.127)
    p.post(x, y, z + h * 0.15, h * 0.049, h * 0.14, "rose")
    p.post(x, y, z + h * 0.17, h * 0.45, h * 0.03, "beam")
    leaves = rares.Batch("Cypress")
    rng = p.rng
    for i in range(92):
        t = i / 92
        r = 0.115 * (1 - t**1.4) ** 0.54
        a = i * 2.4
        d = r * rng.uniform(0.15, 0.85)
        pos = (x + h * d * cos(a), y + h * d * sin(a), z + h * (0.385 + 0.615 * t))
        s = rng.uniform(0.55, 1.35)
        leaves.blob(pos, h * r * 0.56, (0.039 * s, 0.127 * s, 0.048 * s), scale=(1, 1, 2.4), turn=a)
    leaves.done(rares._tinted("river_leaves"), smooth=False)


def _flower_box(p, x, y, z, length):
    """Bougainvillea spilling over the seaward balcony rail."""
    p.block(x, y, z, length, 0.128, 0.074, "tile")
    foliage = rares.Batch("Bougainvillea")
    rng = p.rng
    for i in range(round(length * 74)):
        a, b = rng.uniform(-0.46, 0.46), rng.uniform(-0.079, 0.032)
        blossom = i % 3 == 0
        color = (0.78, 0.036, 0.133) if blossom else (0.069, 0.243, 0.055)
        foliage.blob(
            (x + a * length, y + b, z + rng.uniform(0.074, 0.135) + b * 0.42),
            0.031 if blossom else 0.051,
            color,
            turn=i * 2.4,
        )
    foliage.done(rares._tinted("river_leaves"), smooth=False)


def _awning(p, x, y, z, width):
    for i in range(7):
        u = x + (i - 3) * width / 7
        fabric = "team" if i % 2 == 0 else "ivory"
        p.mesh.box((u, y - 0.107, z), (width / 7, 0.256, 0.023), p.mat[fabric], (0.37, 0, 0))
        p.block(u, y - 0.22, z - 0.103, width / 7, 0.022, 0.063, fabric)


def _pension(p, x, y, w, d, floors, color="ivory", tiled=True):
    """Narrow shuttered flats. The brass balcony runs around the corner."""
    p.terrace(x, y, 0.014, w + 0.085, d + 0.085, 0.106)
    h = 0.481
    top = 0.12 + floors * h
    p.block(x, y, 0.12, w, d, top - 0.12, color)
    for side, span in enumerate((w, d)):

        def at(t, out):
            return (x - w / 2 - out, y + t) if side else (x + t, y - d / 2 - out)

        def panel(t, out, z, width, depth, height, mat):
            p.block(*at(t, out), z, width, depth, height, mat, side * pi / 2)

        n = max(2, round(span / 0.456))
        pitch = span / n
        for i in range(floors):
            z = 0.12 + i * h
            for j in range(n):
                u = pitch * (j + 0.5 - n / 2)
                panel(u, 0.008, z + 0.056, pitch * 0.464, 0.016, 0.32, "glass" if (i + j) % 3 else "lead")
                panel(u, 0.023, z + 0.054, 0.015, 0.021, 0.33, "chalk")
                panel(u, 0.02, z + 0.363, pitch * 0.605, 0.084, 0.034, "ivory")
                for s in (-1, 1):
                    panel(u + s * pitch * 0.32, 0.02, z + 0.06, pitch * 0.154, 0.036, 0.296, "jade")
            if i == floors - 1 or i % 2 == 1:
                panel(0, 0.068, z, span + 0.136, 0.162, 0.041, "ivory")
                p.rail(
                    *at(-span / 2 - 0.066, 0.128),
                    z + 0.036,
                    0 if side else span + 0.132,
                    span + 0.132 if side else 0,
                    2 * n,
                    0.115,
                    "bronze",
                )
    if floors >= 3:
        _flower_box(p, x, y - d * 0.5 - 0.108, top - h + 0.131, w * 0.633)
    _awning(p, x, y - d / 2, 0.526, w * 0.92)
    p.stripe(x, y, top - 0.046, w + 0.055, d + 0.054, h=0.06)
    p.block(x, y, top + 0.014, w + 0.109, d + 0.11, 0.064, "ivory")
    if tiled:
        p.cover(x, y, top + 0.08, w + 0.19, d + 0.19, 0.246)
        p.block(x + w * 0.25, y + d * 0.19, top + 0.117, 0.116, 0.113, 0.259, "chalk")
        p.post(x + w * 0.25, y + d * 0.19, top + 0.376, 0.09, 0.042, "tile")
    else:
        p.block(x, y, top + 0.078, w - 0.06, d - 0.06, 0.012, "stone")
        _pergola(p, x, y + d * 0.18, top + 0.09, w * 0.81, d * 0.45)
        _cypress(p, x - w * 0.27, y - d * 0.312, 0.573, top + 0.09)


def _pergola(p, x, y, z, w, d):
    for sign in (-1, 1):
        for end in (-1, 1):
            p.block(x + sign * w * 0.456, y + end * d * 0.449, z, 0.041, 0.041, 0.327, "wood")
        p.block(x, y + sign * d * 0.449, z + 0.312, w, 0.047, 0.054, "wood")
    for j in range(7):
        p.block(x + (j - 3) * w * 0.15, y, z + 0.364, w * 0.092, d + 0.081, 0.03, "canvas")


def _tower(p, *, clock):
    """Clock chamber, open bell stage and a glazed octagonal lantern."""
    # The upper clock chamber is added at Major City size.
    drop = 0 if clock else 0.723
    x, y = -0.61, 0.51
    p.terrace(x, y, 0.019, 1.078, 1.089, 0.145)
    p.block(x, y, 0.164, 0.934, 0.934, 2.177 - drop, "chalk")
    for s in (-1, 1):
        for t in (-1, 1):
            p.block(x + s * 0.432, y + t * 0.432, 0.164, 0.125, 0.125, 2.178 - drop, "ivory")
    for side in range(2):

        def face(u, depth, z):
            return (x - depth, y + u, z) if side else (x + u, y - depth, z)

        p.arch(*face(0, 0.484, 0.164), 0.483, 0.706, side, "dark", "ivory")
        for s in (-1, 1):
            p.arch(*face(0.165 * s, 0.48, 1.101), 0.197, 0.423, side, "aqua", "ivory", 0.035)
        if not clock:
            continue
        axis = (0, pi / 2, 0) if side else (pi / 2, 0, 0)
        for depth, r, mat in ((0.49, 0.316, "stone"), (0.51, 0.27, "bronze"), (0.53, 0.219, "paper")):
            kit.cylinder(r, 0.039, face(0, depth, 1.98), p.mat[mat], verts=24, rot=axis)
        for index in range(12):
            a = index * pi / 6

            def tick(r):
                return face(sin(a) * r, 0.556, 1.98 + cos(a) * r)

            p.rod(tick(0.16), tick(0.206), 0.011, "wood")
            if index in (2, 10):
                p.rod(tick(0), tick(0.16 if index == 2 else 0.111), 0.021, "ink")
    for z in (0.92, 1.584, 2.307) if clock else (0.92, 1.584):
        p.block(x, y, z, 1.036, 1.036, 0.067, "ivory")
    p.stripe(x, y, 2.374 - drop, 1.079, 1.079, h=0.097)
    p.block(x, y, 2.471 - drop, 1.152, 1.152, 0.069, "ivory")
    for s in (-1, 1):
        for t in (-1, 1):
            p.block(x + s * 0.388, y + t * 0.388, 2.54 - drop, 0.128, 0.128, 0.635, "ivory")
            p.block(x + s * 0.388, y + t * 0.388, 2.816 - drop, 0.177, 0.177, 0.063, "stone")
    for side in (0, 1):
        p.arch(x - side * 0.389, y - (1 - side) * 0.389, 2.54 - drop, 0.653, 0.604, side, stone="ivory")
    p.post(x, y, 2.7 - drop, 0.47, 0.038, "lead")
    p.turned(x, y, 2.626 - drop, [(0, 0.21), (0.07, 0.174), (0.268, 0.101), (0.295, 0.018)], "gilt")
    p.block(x, y, 3.147 - drop, 1.019, 1.019, 0.082, "ivory")
    p.turned(x, y, 3.229 - drop, [(0, 0.517), (0.086, 0.458), (0.297, 0.212), (0.33, 0.132)], "jade", 8, False)
    for i in range(8):
        a = i * pi / 4
        p.rod(
            (x + 0.51 * cos(a), y + 0.51 * sin(a), 3.25 - drop),
            (x + 0.14 * cos(a), y + 0.14 * sin(a), 3.555 - drop),
            0.017,
            "gilt",
        )
    p.post(x, y, 3.555 - drop, 0.083, 0.083, "gilt")
    p.post(x, y, 3.636 - drop, 0.194, 0.017, "bronze")


def _galleria(p):
    """Vaulted iron and glass fruit exchange, with a fanlight on the piazza."""
    x, y, span, d = 1.724, -0.064, 1.082, 2.112
    p.terrace(x, y, 0.017, span + 0.116, d + 0.125, 0.12)
    p.walk(x, y, 0.137, span, d, 0.873, 4, side=True)
    p.block(x + 0.049, y, 0.137, 0.786, d - 0.281, 0.862, "glass")
    for k in range(9):
        p.block(x - 0.36, y + (k - 4) * 0.219, 0.137, 0.044, 0.025, 0.862, "lead")
    p.arch(x, y - d / 2, 0.145, 0.693, 0.762, False, "aqua", "ivory", 0.062)

    def vault(a, b):
        return (x - 0.527 * cos(a), y + b, 1.097 + 0.397 * sin(a))

    for i in range(10):
        a = i * pi / 10
        pts = [vault(a + j * pi / 10, b) for b in (-d / 2, d / 2) for j in (0, 1)]
        pts[2], pts[3] = pts[3], pts[2]
        p.mesh.hexa(pts + [(u, v, w - 0.036) for u, v, w in pts], p.mat["sea" if i % 3 else "glass"])
        p.rod(pts[0], pts[-1], 0.014, "bronze")
    for i in range(7):
        b = (i / 6 - 0.5) * d
        p.mesh.tube([vault(j * pi / 10, b) for j in range(11)], 0.025, p.mat["ivory" if i in (0, 6) else "bronze"])
    for j in range(1, 10):
        p.rod((x, y - d / 2, 1.097), vault(j * pi / 10, -d / 2), 0.017, "bronze")


def _industrial(p, level):
    if level:
        _tower(p, clock=level == 2)
    else:
        # A vine terrace before the town can afford its campanile.
        p.terrace(-0.61, 0.51, 0.019, 1.078, 1.089, 0.145)
        _pergola(p, -0.61, 0.67, 0.164, 0.988, 0.664)
        _flower_box(p, -0.61, 0.364, 0.554, 0.894)
        _cypress(p, -1.016, 0.142, 1.27, 0.164)
        p.jar(-0.184, 0.189, 0.164, 0.113)
    _pension(p, -1.791, 0.873, 0.918, 1.622, 3 if level else 2, "rose")
    if level == 2:
        _pension(p, 0.429, 1.725, 2.899, 1.019, 4)
    else:
        p.tree(-0.421, 1.682, 1.375)
        _cypress(p, 0.28, 1.887, 1.739)
        _cypress(p, 0.711, 1.739, 1.223)
    if level:
        _galleria(p)

    p.terrace(0.49, 0.461, 0.021, 1.044, 1.09, 0.151)
    p.steps(0.49, -0.086, 0.172, 0.777, 2)
    p.walk(0.49, 0.455, 0.172, 0.951, 0.971, 0.765, 2)
    p.house(0.49, 0.455, 1.018, 0.954, 0.954, 0.793, 2, False)
    p.cover(0.49, 0.455, 1.842, 1.129, 1.171, 0.263)
    # The shorter standards need room to fly below the eaves.
    _pension(p, 1.73 if level == 2 else 1.861, -1.806, 0.947, 0.723, 2 if level else 1, "rose")
    if level == 2:
        _pension(p, -1.674, -1.498, 1.12, 0.841, 1)
    else:
        _pension(p, -1.854, -1.399, 0.917, 0.841, 1)
    _cypress(p, -2.28, -2.152, 1.082)
    _cypress(p, -1.37, -2.277, 0.689)
    _cypress(p, 2.192, 1.7, 1.442)
    p.tree(1.01, -1.181, 0.629)


def _oval(x, y, w, d, r, z):
    """Sweep a rounded rectangle from the south face around the corners."""
    for i, (a, b) in enumerate(((1, -1), (1, 1), (-1, 1), (-1, -1))):
        cx, cy = x + a * (w / 2 - r), y + b * (d / 2 - r)
        for j in range(7):
            theta = (i - 1 + j / 6) * pi / 2
            yield (cx + r * cos(theta), cy + r * sin(theta), z)


def _slab(p, x, y, z, w, d, r, h, color):
    p.mesh.loft([list(_oval(x, y, w, d, r, t)) for t in (z, z + h)], p.mat[color])


def _hotel(p, level):
    """Cantilevered crescent balconies step back from the square to roof gardens."""
    x, y, w, d = 0.151, 1.012, 2.362, 2.115
    if level == 0:
        # Retain the street entrance as the rear and seaward wings extend.
        w, d, y = 1.892, 1.605, 0.757
    _slab(p, x, y, 0.014, w, d, 0.485, 0.113, "stone")
    _slab(p, x + 0.082, y + 0.112, 0.127, w - 0.57, d - 0.58, 0.321, 0.608, "glass")
    for i, (a, b, z) in enumerate(_oval(x, y, w - 0.201, d - 0.189, 0.4, 0.127)):
        if i % 7 not in (0, 3, 6):
            continue
        p.post(a, b, z, 0.576, 0.059, "white")
        p.post(a, b, z + 0.493, 0.088, 0.086, "bronze")
    p.block(-0.034, -0.097, 0.544, 1.216, 0.369, 0.096, "team")
    p.block(-0.034, -0.097, 0.64, 1.256, 0.403, 0.045, "white")
    p.steps(-0.031, -0.055, 0.124, 0.906, 2)
    z = 0.707
    for i in range((2, 4, 7)[level]):
        if i in (3, 5):
            # Shift toward the rear to free a broad terrace at the front.
            w -= 0.392
            d -= 0.303
            x += 0.193
            y += 0.147
        _slab(p, x, y, z, w, d, 0.478, 0.414, "sea")
        # Individual apartment panes sit behind the parapet. The sea-facing
        # side receives a stronger reflection than the shaded return.
        outline = list(_oval(x, y, w + 0.013, d + 0.013, 0.478, z + 0.082))
        for j, (a, b, _) in enumerate(outline):
            x1, y1, _ = outline[(j + 1) % len(outline)]
            dx, dy = x1 - a, y1 - b
            n = max(1, round((dx * dx + dy * dy) ** 0.5 / 0.246))
            for k in range(n):
                u, v = a + dx * k / n, b + dy * k / n
                if k == 0 and j % 7 in (1, 3, 5):
                    continue
                p.post(u, v, z + 0.068, 0.354, 0.017, "white" if j % 7 == 0 else "lead")
                if (j + k + i) % 4 == 1 and n > 1:
                    p.mesh.hexa(
                        [
                            (u + dx * q / n + offset * dy, v + dy * q / n - offset * dx, t)
                            for offset in (0, 0.008)
                            for q, t in ((0, z + 0.079), (1, z + 0.079), (1, z + 0.408), (0, z + 0.408))
                        ],
                        p.mat["glass"],
                    )
        _slab(p, x, y, z - 0.025, w + 0.292, d + 0.292, 0.593, 0.094, "white")
        # Low ribbon balustrade edged with a polished tubular handrail.
        rail = list(_oval(x, y, w + 0.229, d + 0.229, 0.558, z + 0.163))
        p.mesh.tube(rail + [rail[0]], 0.022, p.mat["team" if i in (1, 3, 6) else "ivory"])
        for j, (a, b, c) in enumerate(rail):
            if j % 7 in (0, 3, 6):
                p.post(a, b, z + 0.063, 0.098, 0.01, "bronze")
        z += 0.414
        if i in (2, 4):
            _slab(p, x, y, z - 0.035, w + 0.276, d + 0.276, 0.56, 0.09, "white")
            for j in range(3):
                _cypress(p, x - w / 2 + 0.094, y - 0.265 + j * 0.259, 0.463 - 0.076 * j, z + 0.052)
            _flower_box(p, x + 0.08, y - d / 2 - 0.018, z + 0.055, 0.804)
    _slab(p, x, y, z - 0.019, w + 0.357, d + 0.36, 0.587, 0.089, "white")
    _slab(p, x, y, z + 0.071, w + 0.124, d + 0.124, 0.46, 0.033, "stone")
    if level == 0:
        _pergola(p, x + 0.177, y + 0.275, z + 0.104, 1.146, 0.663)
        _cypress(p, x - 0.677, y + 0.024, 0.538, z + 0.104)
        _slab(p, x + 0.08, y - 0.33, z + 0.104, 0.945, 0.307, 0.138, 0.045, "aqua")
        _flower_box(p, x - 0.067, y - 0.663, z + 0.104, 0.863)
        return
    _slab(p, x + 0.203, y + 0.14, z + 0.1, w - 0.456, d - 0.382, 0.291, 0.31, "glass")
    _slab(p, x + 0.203, y + 0.14, z + 0.382, w - 0.244, d - 0.193, 0.35, 0.044, "team")
    _slab(p, x + 0.203, y + 0.14, z + 0.426, w - 0.178, d - 0.119, 0.369, 0.064, "white")
    # A shallow blue steel skylight on the penthouse, like the old galleria.
    _slab(p, x + 0.203, y + 0.14, z + 0.489, 0.988, 0.737, 0.188, 0.033, "bronze")
    for i in range(5):
        p.block(x + 0.203 + 0.171 * (i - 2), y + 0.14, z + 0.522, 0.148, 0.586, 0.053, "sea" if i % 2 else "glass")
    _cypress(p, x - w * 0.374, y + 0.074, 0.479, z + 0.104)
    _slab(p, x - 0.121, y - d * 0.345, z + 0.101, 0.789, 0.224, 0.109, 0.029, "aqua")


def _modern(p, level):
    _hotel(p, level)
    _pension(p, -1.839, 1.11, 0.818, 1.888, 2 + level, tiled=level == 0)
    if level == 2:
        _pension(p, 1.926, 1.118, 0.789, 1.972, 5, tiled=False)
    elif level == 1:
        _cypress(p, 1.807, 1.259, 1.736)
        _cypress(p, 2.154, 1.769, 1.228)
    if level:
        _pension(p, 1.802, -0.584, 0.996, 0.868, 3, "rose", False)
    east, width = (1.734, 1.031) if level == 2 else (1.861, 0.947)
    _pension(p, east, -1.778, width, 0.716, 1)
    # The cafe terrace extends toward the piazza once the standards rise above it.
    x, y = (-1.751, -1.549) if level == 2 else (-1.879, -1.426)
    p.terrace(x, y, 0.014, 1.152, 1.054, 0.113)
    p.walk(x, y, 0.127, 1.099, 0.917, 0.584, 2)
    p.block(x, y + 0.084, 0.127, 0.785, 0.479, 0.518, "jade")
    p.block(x, y, 0.793, 1.187, 1.035, 0.068, "white")
    p.rail(x - 0.542, y - 0.466, 0.861, 1.084, 0, 5, 0.116, "bronze")
    p.rail(x - 0.542, y - 0.466, 0.861, 0, 0.932, 4, 0.116, "bronze")
    _pergola(p, x, y + 0.154, 0.861, 0.947, 0.537)
    _cypress(p, x - 0.35, y - 0.259, 0.502, 0.861)
    _flower_box(p, x + 0.14, y - 0.457, 0.992, 0.66)
    _cypress(p, 1.025, -0.758, 1.034)
    _cypress(p, 1.009, -1.134, 0.788)
    p.tree(-1.348, -0.034, 0.786)
    p.tree(-1.796, -2.222, 0.633)


def build(p, modern: bool, level=2):
    """Fill the blocks around the common city fountain and approach."""
    for name, color in (("sea", (0.013, 0.16, 0.226)), ("white", (0.991, 0.965, 0.864))):
        mat = kit.paint("riviera_" + name, color, scale=8, roughness=0.33 if name == "sea" else 0.72)
        mat.node_tree.nodes["Bump"].inputs["Distance"].default_value = 0.003
        p.mat[name] = mat
    if modern:
        _modern(p, level)
    else:
        _industrial(p, level)
    if level == 0:
        # The east garden later makes way for the market or apartments.
        p.terrace(1.738, 0.786, 0.021, 1.085, 1.699, 0.103)
        p.tree(1.754, 1.127, 1.408, base=0.124)
        _cypress(p, 2.067, 0.223, 1.115, 0.124)
        _flower_box(p, 1.583, 0.036, 0.124, 0.671)
        p.rail(1.259, 0.139, 0.124, 0, 1.355, 5, 0.172, "ivory")
