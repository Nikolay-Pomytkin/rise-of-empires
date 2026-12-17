"""Street edges for teaching courts and sanctuaries, in ground tiles."""

from math import cos, pi, sin
from random import Random

import kit


def _course(p, west, a, b, reach, depth, bottom, top, stones):
    """A row of slabs along the south or west face, with narrow open joints."""
    pitch = (b - a) / len(stones)
    for i, mat in enumerate(stones):
        u = a + pitch * (i + 0.5)
        x, y = (-reach, u) if west else (u, -reach)
        p.block(x, y, bottom, pitch - 0.007, depth, top - bottom, mat, pi / 2 if west else 0)


def _shrub(p, x, y, base, radius, height, rng):
    """A clipped evergreen with a dark skirt, sunlit crown and broken contour."""
    shade = kit.paint("court_boxwood", (0.066, 0.154, 0.033), (0.025, 0.062, 0.022), scale=19)
    light = kit.paint("court_new_leaves", (0.246, 0.397, 0.058), (0.062, 0.149, 0.037), scale=24)
    p.mesh.loft(
        [
            [
                (
                    x + radius * r * cos(i * pi / 4),
                    y + radius * r * sin(i * pi / 4),
                    base + h * height,
                )
                for i in range(8)
            ]
            for h, r in ((0, 0.61), (0.24, 0.94), (0.65, 0.83), (0.93, 0.29))
        ],
        shade,
    )
    for i in range(15):
        a = i * 2.4
        t = (i + 1) / 16
        r = radius * (0.77 - 0.55 * t**3)
        p.rod(
            (x + r * cos(a), y + r * sin(a), base + height * max(0, t - 0.16)),
            (
                x + r * cos(a),
                y + r * sin(a),
                base + height * (t + rng.uniform(0.02, 0.11)),
            ),
            radius * 0.34,
            light if rng.random() < t else shade,
            radius * 0.19,
        )


def _rose(p, cap, accent, metal):
    """The observatory's compass rose set into a low octagonal corner stone."""
    c = -1.307
    p.block(c, c, 0.007, 0.416, 0.416, 0.068, "cobble")
    p.post(c, c, 0.073, 0.041, 0.221, cap)
    p.post(c, c, 0.114, 0.012, 0.181, accent)
    for i in range(8):
        a = i * pi / 4
        reach = 0.16 if i % 2 == 0 else 0.108
        ends = ((0, 0), (0.052, -0.02), (reach, 0), (0.052, 0.02))
        p.mesh.loft(
            [[(c + u * cos(a) - v * sin(a), c + v * cos(a) + u * sin(a), h) for u, v in ends] for h in (0.125, 0.135)],
            p.colour(metal if i % 2 else cap),
        )
    p.post(c, c, 0.134, 0.014, 0.043, metal)


def _lecture_court(p, modern, cap, accent):
    """Keep the floor, benches and lectern in register with both reader layers."""
    from medieval_asian import BENCHES
    from quarter_medieval import book

    # The two colonnades meet the edges of the same paved courtyard. A fine
    # inlay around the teaching space lines up with the breaks in the curb.
    rng = Random(174)
    shades = kit.variants(p.mat[cap], 0.095 if modern else 0.16)
    n = 8 if modern else 11
    span = 2.72 / n
    for row in range(n):
        for col in range(n):
            x, y = (-1.36 + (i + 0.5) * span for i in (col, row))
            p.block(x, y, 0.004, span - 0.007, span - 0.007, 0.023, rng.choice(shades))
    p.block(-0.39, -1.315, 0.027, 1.797, 0.031, 0.005, accent)
    p.block(0.494, -0.438, 0.027, 0.031, 1.76, 0.005, accent)

    frame = "lead" if modern else "beam"
    trim = "ivory" if modern else "gilt"
    for x, y in BENCHES:
        for offset in (-0.739, 0, 0.739):
            p.block(x + offset, y, 0.026, 0.14, 0.226, 0.038, cap)
            p.block(x + offset, y, 0.063, 0.086, 0.173, 0.135, frame)
        p.block(x, y, 0.186, 1.78, 0.238, 0.054, frame)
        for i in (-1, 0, 1):
            p.block(x, y + i * 0.083, 0.24, 1.81, 0.078, 0.023, "wood")
        for seat in (-1, 0, 1):
            u = x + seat * 0.598
            p.block(u, y, 0.263, 0.412, 0.215, 0.026, "team")
            p.block(u, y - 0.107, 0.254, 0.394, 0.014, 0.019, trim)

    x, y = -0.46, 0.30
    p.block(x, y, 0.027, 0.641, 0.348, 0.068, cap)
    p.block(x, y, 0.095, 0.43, 0.207, 0.389, frame)
    p.block(x, y - 0.106, 0.157, 0.315, 0.024, 0.266, accent)
    p.block(x, y, 0.456, 0.571, 0.313, 0.029, trim)
    p.block(x, y, 0.485, 0.622, 0.337, 0.038, "wood")
    book(p, x, y, 0.543, 0.412)


def university(p, era, culture):
    """Graduated stone borders and a garden at the closed end of the west gallery."""
    late = era in ("industrial", "modern")
    cap, accent = {
        "european": ("stone", "bronze" if era == "ancient" else "slate"),
        "mediterranean": ("ivory", "terra" if era == "ancient" else "aqua"),
        "asian": ("stone", "jade"),
    }[culture]
    if late:
        _lecture_court(p, era == "modern", cap, accent)
    metal = "lead" if era == "modern" else "gilt"
    rng = Random(67)
    slabs = kit.variants(p.mat[cap], 0.09 if late else 0.17)
    _rose(p, cap, accent, metal)

    # Two entries between the benches and the tutor. Keep them flush and
    # keep all the higher planting beyond the outermost reader in projection.
    for west in (False, True):
        _course(p, west, -1.105, 0.558, 1.435, 0.169, 0.004, 0.042, rng.choices(slabs, k=7))
        stretches = [(-1.105, -0.968), (-0.484, -0.146)] if west else [(-1.105, 0.558)]
        for a, b in stretches:
            top = 0.109 if west else 0.164
            n = max(1, round((b - a) / 0.312))
            _course(p, west, a, b, 1.426, 0.157, 0.039, top - 0.032, [accent] * n)
            _course(p, west, a, b, 1.426, 0.183, top - 0.032, top, rng.choices(slabs, k=n))
        _course(p, west, 0.552, 1.412, 1.443, 0.147, 0.004, 0.104, rng.choices(slabs, k=4))
    # Small divisions in the long south coping pick up the metal on the globe.
    for i in range(15):
        p.block(
            -1.05 + i * 0.11,
            -1.464,
            0.162,
            0.022,
            0.109 if i % 3 == 0 else 0.05,
            0.01,
            metal,
        )
    p.block(-1.404, 0.984, 0.092, 0.203, 0.836, 0.088, accent)
    p.block(-1.404, 0.984, 0.178, 0.232, 0.878, 0.046, cap)
    p.block(-1.404, 0.984, 0.223, 0.177, 0.812, 0.017, "beam")
    heights = (0.432, 0.136, 0.148, 0.345) if culture == "mediterranean" else (0.228, 0.131, 0.178, 0.149)
    for i, height in enumerate(heights):
        _shrub(p, -1.414, 0.683 + i * 0.20, 0.239, 0.109, height, rng)


def _grove(p, rng):
    """The oak sanctuary's low turf bank is still visible between rough stones."""
    rock = kit.variants(p.mat["cobble"], 0.28)
    for i in range(4):
        p.block(
            -0.286,
            -1.443 + i * 0.143,
            0.003,
            0.529 - i * 0.027,
            0.136,
            0.044,
            rng.choice(rock),
            rng.uniform(-0.04, 0.04),
        )
    for west, a, b in (
        (True, -1.23, 1.14),
        (False, -1.45, -0.625),
        (False, 0.035, 1.168),
    ):
        n = round((b - a) / 0.217)
        for i in range(n):
            u = a + (b - a) * (i + 0.5) / n
            x, y = (-1.391, u) if west else (u, -1.391)
            height = rng.uniform(0.108, 0.185)
            p.block(
                x,
                y,
                0.003,
                0.19,
                0.194,
                height,
                rng.choice(rock),
                rng.uniform(-0.137, 0.137),
            )
            if i % 4 == 0:
                _shrub(p, x, y, height, 0.11, rng.uniform(0.13, 0.229), rng)


def _tholos(p, rng):
    """Annular paving follows the open rotunda without squaring off its drum."""
    paving = kit.variants(p.mat["stone"], 0.18)
    for i in range(13):
        # Leave the steps, votive altars and the two trees outside the arc.
        a = 2.68 + i * 0.091
        for inside, outside, mat in (
            (1.21, 1.432, rng.choice(paving)),
            (1.432, 1.478, "glaze"),
        ):
            p.mesh.hexa(
                [
                    (0.07 + r * cos(t), 0.24 + r * sin(t), z)
                    for z in (0.005, 0.049)
                    for r, t in (
                        (inside, a),
                        (outside, a),
                        (outside, a + 0.086),
                        (inside, a + 0.086),
                    )
                ],
                p.colour(mat),
            )
    _course(p, False, -0.492, 0.632, 1.444, 0.164, 0.004, 0.034, ["ivory"] * 4)
    for x in (-0.771, 0.911):
        p.block(x, -1.05, 0.004, 0.492, 0.511, 0.023, "stone")
        p.block(x, -1.352, 0.004, 0.489, 0.092, 0.035, "terra")
    for x, y in ((-1.219, -1.239), (1.29, -1.18)):
        p.post(x, y, 0.003, 0.069, 0.208, "stone")
        p.rod((x, y, 0.065), (x, y, 0.201), 0.119, "terra", 0.164)
        p.post(x, y, 0.198, 0.037, 0.178, "ivory")
        _shrub(p, x, y, 0.232, 0.155, 0.379, rng)


def _incense(p, ancient, rng):
    """Stone shoes for the gate. Later, the west fence gives way to a pine garden."""
    shades = kit.variants(p.mat["stone"], 0.176)
    a, b = (-0.215, 0.521) if ancient else (-0.34, 0.9)
    _course(p, False, a, b, 1.43, 0.159, 0.003, 0.038, rng.choices(shades, k=4))
    for x in (a, b):
        p.block(x, -1.411 if ancient else -1.18, 0.005, 0.183, 0.186, 0.103, "cobble")
        p.block(x, -1.411 if ancient else -1.18, 0.104, 0.208, 0.21, 0.039, "stone")
    for west, start, end in (
        (True, -1.341, 1.438),
        (False, -1.505, a - 0.088),
        (False, b + 0.088, 1.483),
    ):
        n = round((end - start) / 0.26)
        _course(p, west, start, end, 1.42, 0.17, 0.004, 0.091, rng.choices(shades, k=n))
        _course(p, west, start, end, 1.42, 0.184, 0.089, 0.116, ["roof"] * n)
    if not ancient:
        p.post(-0.95, -1.02, 0.005, 0.043, 0.305, "stone")
        p.post(-0.95, -1.02, 0.047, 0.024, 0.262, "jade")
    for x, y, r in (
        (-1.179, -1.193, 0.127),
        (-1.006, -1.233, 0.086),
        (-1.218, -0.969, 0.108),
        (-1.224, 0.287, 0.108),
    ):
        _shrub(p, x, y, 0.017, r, r * 1.97, rng)


def temple(p, era, culture):
    rng = Random(731)
    if era == "ancient":
        if culture == "european":
            _grove(p, rng)
        elif culture == "mediterranean":
            _tholos(p, rng)
        else:
            _incense(p, True, rng)
        return
    if era == "medieval" and culture == "asian":
        _incense(p, False, rng)
        return

    # Keep the existing raised terraces, flames and lamps. Stone cheeks flank
    # the stair, and a planted return stops before each light's circular foot.
    medieval = era == "medieval"
    modern = era == "modern"
    cap, trim = {
        "european": (
            "stone",
            "lead" if modern else "brick" if not medieval else "rose",
        ),
        "mediterranean": ("ivory", "aqua"),
        "asian": ("stone", "red" if modern else "jade"),
    }[culture]
    shades = kit.variants(p.mat[cap], 0.065 if modern else 0.177)
    centre, half, front = (-0.151, 0.554, 1.422) if medieval else (0, 0.521, 1.476)
    _course(
        p,
        False,
        centre - half - 0.06,
        centre + half + 0.06,
        1.471,
        0.115,
        0.003,
        0.041,
        rng.choices(shades, k=4),
    )
    for s in (-1, 1):
        x = centre + s * (half + 0.093)
        for i in range(3):
            p.block(
                x,
                -front + 0.059 + 0.118 * i,
                0.005,
                0.116,
                0.119,
                0.093 + 0.06 * i,
                trim,
            )
            p.block(x, -front + 0.059 + 0.118 * i, 0.096 + 0.06 * i, 0.147, 0.12, 0.043, cap)
        if medieval:
            p.post(-0.896 if s < 0 else 0.579, -1.124, 0.006, 0.127, 0.125, "stone")

    # The European exterior follows the nave bays. Keep a break for the
    # Mediterranean west door and a quiet strip of garden beneath the eaves.
    runs = ((-1.181, 1.368),)
    if medieval and culture == "mediterranean":
        runs = ((-1.181, 0.049), (0.693, 1.368))
        for i in range(2):
            _course(p, True, 0.048, 0.694, 1.381 + 0.089 * i, 0.096, 0.004, 0.116 - i * 0.058, [cap] * 3)
    for a, b in runs:
        n = round((b - a) / (0.53 if modern else 0.29))
        _course(p, True, a, b, 1.421, 0.167, 0.005, 0.101, rng.choices(shades, k=n))
        _course(p, True, a, b, 1.421, 0.172, 0.099, 0.142, [trim] * n)
        _course(p, True, a, b, 1.421, 0.195, 0.141, 0.179, rng.choices(shades, k=n))
    for s in (-1, 1):
        x = 1.281 * s
        p.block(x, -1.295, 0.004, 0.438, 0.412, 0.11, trim)
        p.block(x, -1.295, 0.113, 0.462, 0.442, 0.055, cap)
        p.block(x, -1.295, 0.166, 0.389, 0.357, 0.017, "beam")
        height = {"european": 0.273, "mediterranean": 0.508, "asian": 0.171}[culture]
        _shrub(p, x, -1.295, 0.181, 0.176, height * (0.76 if modern else 1.0), rng)
    if culture == "european":
        for i in range(4):
            u = -0.673 + i * 0.648 if medieval else -0.737 + i * 0.622
            p.block(-1.413, u, 0.117, 0.201, 0.153, 0.139, cap)
            p.block(-1.413, u, 0.253, 0.227, 0.18, 0.043, trim)
    else:
        for u in (-0.921, -0.728, -0.535, 0.813, 1.01):
            _shrub(p, -1.422, u, 0.177, 0.098, rng.uniform(0.117, 0.214), rng)
