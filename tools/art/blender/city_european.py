"""Clock Square. An iron railway hall and a terraced stone high-rise
occupy the same city block a century apart. The lower shops survive both.
"""

from math import cos, pi, sin, tau

import kit


def _facades(x, y, w, d):
    yield kit.Wall("-x", x - w / 2), y, d
    yield kit.Wall("-y", y - d / 2), x, w


def _shops(p, x, y, w, d, floors, wall, *, stacks=(-1, 1)):
    """Brick and stone shop fronts, cut slate mansards and projecting dormers."""
    p.terrace(x, y, 0.026, w + 0.09, d + 0.09, 0.092)
    top = 0.65 + (floors - 1) * 0.425
    p.block(x, y, 0.118, w, d, top - 0.118, wall)
    p.stripe(x, y, 0.572, w + 0.071, d + 0.071, 0.075)
    for face, mid, width in _facades(x, y, w, d):
        bays = max(2, round(width / 0.37))
        step = width / bays
        for i in range(bays):
            u = mid - width / 2 + step * (i + 0.5)
            for j in range(floors):
                z = 0.331 + j * 0.425 + (0.094 if j else 0)
                sw, sh = (step * 0.54, 0.246) if j else (step * 0.75, 0.41)
                pane = ("glass", "lead", "deep", "glass", "deep")[(i + 2 * j) % 5]
                face.mbox(p.mesh, u, z, sw, sh, 0.018, p.mat[pane])
                face.mbox(p.mesh, u, z + sh * 0.18, sw, 0.018, 0.028, p.mat["stone"])
                if j:
                    for top_edge in (-1, 1):
                        face.mbox(p.mesh, u, z + sh * 0.55 * top_edge, sw + 0.067, 0.04, 0.061, p.mat["chalk"])
                else:
                    face.mbox(p.mesh, u, z, 0.021, sh, 0.031, p.mat["gilt"])
            if floors > 1 and i % 2 == 0:
                # Dormer glazing sits forward of the roof.
                face.mbox(p.mesh, u, top + 0.177, 0.189, 0.221, 0.191, p.mat["ivory"], -0.19)
                face.mbox(p.mesh, u, top + 0.177, 0.119, 0.16, 0.02, p.mat["lead"])
                face.mbox(p.mesh, u, top + 0.3, 0.224, 0.034, 0.265, p.mat["roof"], -0.22)
    p.block(x, y, top, w + 0.1, d + 0.1, 0.054, "chalk")
    if floors == 1:
        p.block(x, y, top + 0.054, w - 0.05, d - 0.05, 0.036, "patina")
        return
    p.mesh.loft(
        [
            [(x + s * (w / 2 + r), y + t * (d / 2 + r), top + z) for s, t in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
            for r, z in ((0.044, 0.054), (-0.114, 0.383), (-0.22, 0.42))
        ],
        p.mat["roof"],
    )
    for side in stacks:
        a = x + side * (w / 2 - 0.154)
        p.block(a, y + d * 0.19, top + 0.181, 0.13, 0.214, 0.37, "brick")
        p.block(a, y + d * 0.19, top + 0.54, 0.16, 0.241, 0.042, "stone")
        for b in (0.135, 0.245):
            p.post(a, y + d * b, top + 0.582, 0.089, 0.037, "brick")


def _clock(p, x, y, level=2):
    """Two enamel faces and a seamed copper fleche with a louvred lantern."""
    # The two dials are backlit. Keep the surrounding stone trim dark.
    p.mat["dial"] = kit.paint("ind_clock", (0.97, 0.892, 0.713))
    # An extra storey of high windows raises the entire clock and lantern at Major.
    drop = (1.153, 0.821, 0)[level]
    p.block(x, y, 0.03, 1.034, 1.034, 2.95 - drop, "brick")
    for face, mid, _ in _facades(x, y, 1.034, 1.034):
        if level == 2:
            for i in (-1, 0, 1):
                u = mid + i * 0.251
                a, b, _ = face.pt(u, 0, 0.018)
                p.arch(a, b, 0.93, 0.162, 0.94, side=face.axis == "x", fill="glass", stone="chalk", band=0.022)
                face.mbox(p.mesh, u, 2.02, 0.18, 0.088, 0.045, p.mat["patina"])
        elif level == 1:
            for i in (-1, 0, 1):
                face.mbox(p.mesh, mid + i * 0.23, 0.996, 0.164, 0.102, 0.043, p.mat["patina"])
        a, b, _ = face.pt(mid, 0, 0.019)
        p.arch(a, b, 0.105, 0.56, 0.711, side=face.axis == "x", fill="dark", stone="chalk")
        # Clock dials. Draw the hands proud of both the markers and the enamel.
        height = 2.577 - drop
        for r, out, colour in ((0.352, 0.035, "lead"), (0.323, 0.057, "gilt"), (0.295, 0.072, "dial")):
            p.mesh.tube([face.pt(mid, height, out - 0.034), face.pt(mid, height, out)], r, p.mat[colour], sides=32)
        for k in range(12):
            a = tau * k / 12
            p.rod(
                face.pt(mid + 0.218 * cos(a), height + 0.218 * sin(a), 0.08),
                face.pt(mid + 0.272 * cos(a), height + 0.272 * sin(a), 0.08),
                0.014,
                "ink",
            )
        for length, a in ((0.238, 0.524), (0.181, 2.531)):
            if face.axis == "x":
                a = pi - a
            p.rod(
                face.pt(mid, height, 0.093),
                face.pt(mid + length * cos(a), height + length * sin(a), 0.093),
                0.023,
                "ink",
            )
    for z, h, span, mat in (
        (0.04, 0.08, 1.16, "stone"),
        (0.844, 0.062, 1.117, "chalk"),
        (1.9 - drop if level else 0.104, 0.061, 1.098, "stone"),
        (2.086 - drop, 0.098, 1.124, "team"),
        (2.184 - drop, 0.055, 1.168, "chalk"),
        (2.929 - drop, 0.069, 1.165, "chalk"),
        (2.998 - drop, 0.067, 1.209, "gilt"),
    ):
        p.block(x, y, z, span, span, h, mat)
    if level == 0:
        # The original town hall has a low pyramidal roof and a brass ball.
        profile = ((1.912, 0.638), (2.017, 0.404), (2.234, 0.046))
    else:
        profile = [(z - drop, r) for z, r in ((3.065, 0.638), (3.152, 0.51), (3.457, 0.287), (3.512, 0.229))]
    corners = ((-1, -1), (1, -1), (1, 1), (-1, 1))
    p.mesh.loft([[(x + s * r, y + t * r, z) for s, t in corners] for z, r in profile], p.mat["patina"])
    for s, t in corners:
        p.block(x + s * 0.491, y + t * 0.491, 0.09, 0.126, 0.126, 2.85 - drop, "chalk")
        p.mesh.tube([(x + s * r, y + t * r, z) for z, r in profile], 0.022, p.mat["bronze"])
        if level:
            p.post(x + s * 0.133, y + t * 0.133, 3.508 - drop, 0.223, 0.03, "gilt")
    if not level:
        kit.sphere(0.063, (x, y, 2.269), p.mat["gilt"])
        return
    p.turned(x, y, 3.49 - drop, [(0, 0.23), (0.05, 0.229), (0.05, 0.166), (0.209, 0.166)], "lead", n=8)
    p.turned(x, y, 3.699 - drop, [(0, 0.267), (0.07, 0.16), (0.149, 0.131), (0.235, 0.023)], "patina")
    p.post(x, y, 3.917 - drop, 0.13, 0.021, "gilt")


def _station(p):
    """Daylight comes in through the fanlight of a cast-iron train shed."""
    x, y, w, d = -1.236, 1.513, 1.983, 1.453
    p.block(x, y, 0.04, w, d, 1.36, "brick")
    front = x - w / 2
    p.block(x, y, 0.2, w + 0.087, d + 0.087, 0.119, "stone")
    p.stripe(x, y, 1.319, w + 0.126, d + 0.126)
    for sign in (-1, 1):
        p.block(front, y + sign * 0.648, 0.122, 0.156, 0.139, 1.413, "brick")
        p.block(front, y + sign * 0.648, 1.534, 0.203, 0.181, 0.065, "chalk")
    for i in (-1, 0, 1):
        p.arch(front - 0.025, y + 0.385 * i, 0.119, 0.28, 1.087, side=True, fill="glass", stone="chalk", band=0.039)
    p.block(front - 0.111, y, 0.822, 0.294, 1.205, 0.066, "patina")
    _fanlight(p, front, y, 1.41, w, 0.716, 0.579)


def _fanlight(p, front, y, z, length, radius, rise):
    """The station's old glass vault becomes the winter garden on the west roof."""

    def hoop(a):
        return [(a, y + radius * cos(i * pi / 20), z + rise * sin(i * pi / 20)) for i in range(21)]

    # Tint the large vault more heavily than the shop windows.
    vault = kit.paint("ind_glass", (0.112, 0.344, 0.399), roughness=0.23)
    p.mesh.loft([hoop(a) for a in (front, front + length)], vault)
    for j in range(8):
        p.mesh.tube(hoop(front + length * j / 7), 0.048 if j == 0 else 0.019, p.mat["patina"] if j else p.mat["chalk"])
    for _, b, c in hoop(front)[1::2]:
        p.rod((front, b, c), (front + length, b, c), 0.012, "lead")
        p.rod((front - 0.02, y, z + 0.014), (front - 0.02, b, c), 0.016, "ink")
    p.block(front + length / 2, y, z + rise - 0.017, length + 0.077, radius * 0.341, 0.061, "patina")


def _deco(p, x, y, level=2):
    """A tiered stone tower. Paired ribs run above the parapets at each setback."""
    # The large city's three setbacks have five fewer storeys in total.
    tiers = ((0.06, 1.627, 6, 7), (2.01, 1.213, 3, 5), (2.985, 0.844, 2, 3))
    if level == 1:
        tiers = ((0.06, 1.627, 3, 7), (1.035, 1.213, 2, 5), (1.685, 0.844, 1, 3))
    for z, w, rows, cols in tiers:
        height = rows * 0.325
        top = z + height
        p.block(x, y, z, w, w, height, "deep")
        for face, mid, span in _facades(x, y, w, w):
            step = span / cols
            for i in range(cols + 1):
                u = mid - span / 2 + i * step
                wide = i in (0, cols, cols // 2, cols // 2 + 1)
                rise = 0.098 if wide else 0.024
                face.mbox(
                    p.mesh,
                    u,
                    z + (height + rise) / 2,
                    0.094 if wide else 0.062,
                    height + rise,
                    0.088 if wide else 0.046,
                    p.mat["chalk" if wide else "limestone"],
                )
                if wide:
                    face.mbox(p.mesh, u, top - 0.031, 0.036, 0.226, 0.015, p.mat["gilt"], 0.088)
                if i < cols:
                    for j in range(rows):
                        pane = ("glass", "lead", "deep", "sky", "lead")[(i * 2 + j) % 5]
                        face.mbox(p.mesh, u + step / 2, z + 0.185 + j * 0.325, step - 0.058, 0.239, 0.018, p.mat[pane])
            face.mbox(p.mesh, mid, top - 0.064, w + 0.03, 0.09, 0.03, p.mat["team"])
        p.block(x, y, top, w + 0.073, w + 0.073, 0.047, "limestone")
    drop = 1.625 if level == 1 else 0
    # The pair of sunburst screens face the avenue and the side street.
    p.turned(
        x, y, 3.681 - drop, [(0, 0.397), (0.191, 0.331), (0.568, 0.105), (0.648, 0.04)], "patina", n=8, smooth=False
    )
    for face, mid, _ in _facades(x, y, 0.608, 0.608):
        for i in range(-3, 4):
            x0 = mid + i * 0.093
            h = 0.499 - 0.114 * abs(i)
            face.mbox(p.mesh, x0, 3.681 - drop + h / 2, 0.093, h, 0.113, p.mat["bronze"], -0.093)
            face.mbox(p.mesh, x0, 3.704 - drop + h / 2, 0.034, h + 0.033, 0.021, p.mat["gilt"], 0.02)
            p.rod(face.pt(mid, 3.693 - drop, 0.055), face.pt(x0, 3.667 - drop + h, 0.055), 0.014, "gilt")
    p.rod((x, y, 4.266 - drop), (x, y, 4.537 - drop), 0.037, "gilt", 0.013)
    kit.sphere(0.036, (x, y, 4.54 - drop), p.mat["gilt"])
    for face, mid, _ in _facades(x, y, 1.627, 1.627):
        face.mbox(p.mesh, mid, 0.39, 0.697, 0.732, 0.12, p.mat["lead"])
        for i in (-1, 0, 1):
            face.mbox(p.mesh, mid + i * 0.19, 0.379, 0.144, 0.534, 0.034, p.mat["glass"], 0.12)
        face.mbox(p.mesh, mid, 0.707, 0.889, 0.083, 0.31, p.mat["patina"])
        face.mbox(p.mesh, mid, 0.703, 0.914, 0.059, 0.033, p.mat["gilt"], 0.31)


def _office(p, x, y, w, d, n, *, garden=False, steel=False):
    """Steel ribbon windows alternate with buff bricks and travertine fins."""
    h = 0.349 * n
    p.block(x, y, 0.044, w, d, h, "ink")
    for face, mid, span in _facades(x, y, w, d):
        bays = max(3, round(span / 0.212))
        for i in range(bays):
            u = mid + ((i + 0.5) / bays - 0.5) * span
            for j in range(n):
                col = ("sky", "deep", "glass", "deep")[(i + j) % 4]
                face.mbox(p.mesh, u, 0.204 + 0.349 * j, span / bays - 0.015, 0.268, 0.013, p.mat[col])
        for i in range(bays + 1):
            face.mbox(
                p.mesh,
                mid + span * (i / bays - 0.5),
                h / 2 + 0.044,
                0.023,
                h,
                0.041,
                p.mat["ink" if steel else "stone"],
            )
    for j in range(n + 1):
        p.block(
            x, y, 0.027 + j * 0.349, w + 0.095, d + 0.095, 0.077, "team" if j == n else "roof" if steel else "limestone"
        )
    p.block(x, y, h + 0.104, w + 0.118, d + 0.118, 0.045, "chalk")
    p.block(x, y, h + 0.146, w - 0.018, d - 0.018, 0.019, "roof")
    z = h + 0.165
    if garden and w > 1.5:
        p.block(x, y, z, 1.349, 1.017, 0.115, "lead")
        _fanlight(p, x - 0.667, y, z + 0.115, 1.335, 0.483, 0.328)
    elif garden:
        p.block(x, y, z, w - 0.093, d - 0.085, 0.047, "wood")
        for i in range(6):
            a = x - w * 0.36 + 0.15 * w * i
            p.block(a, y + d * 0.223, z + 0.431, 0.096, d * 0.616, 0.051, "chalk")
        for v in (-0.05, 0.427):
            p.block(x, y + v * d, z + 0.387, 0.841 * w, 0.055, 0.046, "ink")
            for u in (-0.36, 0.39):
                p.post(x + w * u, y + v * d, z, 0.445, 0.03, "ink")
        for u in (-0.324, 0, 0.324):
            p.block(x + u * w, y - 0.317 * d, z, 0.232, 0.211, 0.135, "stone")
            p.tree(x + u * w, y - 0.317 * d, 0.351 + u * 0.14, base=z + 0.122)
    else:
        p.block(x + w * 0.135, y, z, w * 0.57, d * 0.43, 0.158, "stone")
        for i in (-1, 1):
            p.post(x - w * 0.322, y + i * 0.133, z, 0.114, 0.072, "ink")
        for i in range(4):
            p.block(x + w * (0.32 - 0.12 * i), y, z + 0.158, 0.058, d * 0.33, 0.021, "lead")


def _kiosks(p, level=2):
    """A small glazed newsstand and a copper-roofed flower shop toward the square."""
    _shops(p, -1.733, -1.401, 0.947, 0.738, 1, "limestone")
    p.block(-1.733, -1.401, 0.739, 0.73, 0.542, 0.042, "lead")
    for i in range(5):
        p.block(-2.009 + 0.138 * i, -1.401, 0.78, 0.115, 0.472, 0.04, "patina" if i % 2 else "deep")
    # Canvas bands turn down into a striped valance along the long side.
    for i in range(9):
        x = -2.134 + i * 0.1
        mat = "team" if i % 2 == 0 else "ivory"
        p.mesh.box((x, -1.884, 0.523), (0.101, 0.26, 0.021), p.mat[mat], rot=(0.4, 0, 0))
        p.block(x, -2.001, 0.395, 0.1, 0.029, 0.083, mat)
    if level:
        x, y = 1.753, -1.94
        _shops(p, x, y, 0.989, 0.621, 1, "brick")
        p.turned(x, y, 0.735, [(0, 0.329), (0.13, 0.246), (0.193, 0.063)], "patina", n=12, smooth=False)
        p.post(x, y, 0.927, 0.09, 0.043, "gilt")
        for i in range(6):
            a = x + (i - 2.5) * 0.144
            p.jar(a, -2.322, 0.026, 0.062, "tile")
            for j in range(6):
                b = tau * j / 6
                p.rod((a, -2.322, 0.154), (a + 0.053 * cos(b), -2.322 + 0.053 * sin(b), 0.223), 0.012, "grass", 0.028)
            kit.sphere(0.046, (a, -2.322, 0.238), p.mat["ochre" if i % 2 else "red"], subdiv=1)
    p.tree(-2.063, -2.188, 0.738)
    p.tree(-1.054, -1.164, 0.57)


def _green(p):
    """Benches under the limes, on the plot later occupied by the flower shop."""
    p.terrace(1.76, -1.862, 0.025, 1.166, 0.81, 0.074)
    for x in (1.425, 2.075):
        p.post(x, -1.78, 0.099, 0.091, 0.196, "cobble")
        p.post(x, -1.78, 0.19, 0.018, 0.174, "dark")
        p.tree(x, -1.78, 0.847 if x > 2 else 0.639, base=0.207)
    for x in (1.51, 2.0):
        p.block(x, -2.13, 0.209, 0.414, 0.133, 0.031, "wood")
        p.block(x, -2.067, 0.254, 0.414, 0.026, 0.092, "wood")
        for sign in (-1, 1):
            p.block(x + sign * 0.144, -2.13, 0.099, 0.033, 0.131, 0.11, "lead")
            p.post(x + sign * 0.144, -2.051, 0.207, 0.145, 0.012, "lead")


def _town(p, modern):
    """The ward office keeps the old clock when the meeting hall is rebuilt."""
    _clock(p, 0.306, 0.58, 0)
    if modern:
        _office(p, 0.222, 1.768, 2.316, 1.027, 3, steel=True)
        _office(p, 1.721, -0.381, 1.092, 1.299, 3, garden=True)
    else:
        x, y = 0.222, 1.768
        p.terrace(x, y, 0.03, 2.42, 1.112, 0.114)
        p.block(x, y, 0.144, 2.316, 1.027, 0.892, "brick")
        for face, mid, span in _facades(x, y, 2.316, 1.027):
            bays = 5 if span > 2 else 2
            for i in range(bays):
                u = mid + span * ((i + 0.5) / bays - 0.5)
                a, b, _ = face.pt(u, 0, 0.019)
                p.arch(a, b, 0.254, 0.292, 0.652, side=face.axis == "x", fill="glass", stone="chalk", band=0.043)
        p.stripe(x, y, 1.036, 2.374, 1.092)
        p.cover(x, y, 1.142, 2.556, 1.263, 0.412, hip=True, tile="roof")
        _shops(p, 1.721, -0.495, 1.092, 0.982, 2, "rose")
    _green(p)
    p.terrace(-1.679, 1.65, 0.018, 1.266, 1.267, 0.071)
    p.post(-1.679, 1.65, 0.09, 0.053, 0.341, "cobble")
    p.tree(-1.679, 1.65, 1.527, autumn=True, base=0.142)
    p.tree(1.926, 1.693, 0.897)
    p.tree(1.806, 0.662, 0.971)
    p.rail(-2.263, 0.953, 0.026, 1.134, 0, 5, 0.201, "lead")


def _district(p, modern):
    """The station occupies the west grove. Room remains for a courtyard to the east."""
    if modern:
        _deco(p, 0.407, 0.789, 1)
        _office(p, -1.407, 1.539, 1.562, 1.217, 4, garden=True)
        _office(p, 1.879, 0.885, 0.835, 1.414, 3, steel=True)
        _office(p, 1.713, -0.692, 1.126, 1.014, 3, garden=True)
    else:
        _clock(p, 0.306, 0.58, 1)
        _station(p)
        _shops(p, 1.04, 1.82, 2.311, 0.939, 2, "limestone", stacks=(-1,))
        _shops(p, 1.721, -0.964, 1.092, 0.858, 2, "rose")
        p.tree(1.708, 0.655, 1.402)
        p.tree(1.921, -0.052, 0.926, autumn=True)
        p.rail(1.155, -0.268, 0.026, 1.098, 0, 5, 0.201, "lead")


def build(p, modern: bool, level=2):
    p.mat.update(
        patina=kit.paint("square_patina", (0.048, 0.36, 0.246), roughness=0.49, metallic=0.31),
        deep=kit.paint("square_deep", (0.025, 0.088, 0.123), roughness=0.26),
        sky=kit.paint("district_sky", (0.112, 0.344, 0.399), roughness=0.23),
        limestone=kit.paint("square_sandstone", (0.73, 0.578, 0.402)),
    )
    if level == 0:
        _town(p, modern)
    elif level == 1:
        _district(p, modern)
    elif modern:
        _deco(p, 0.407, 0.789)
        _office(p, 1.879, 0.885, 0.835, 1.414, 9, steel=True)
        _office(p, -1.407, 1.539, 1.562, 1.217, 6, garden=True)
        _office(p, 0.859, 2.081, 1.57, 0.575, 8, steel=True)
        _office(p, 1.713, -0.692, 1.126, 1.014, 4, garden=True)
    else:
        _clock(p, 0.306, 0.58)
        _station(p)
        _shops(p, 1.591, 0.411, 1.144, 1.423, 4, "brick")
        _shops(p, 1.04, 1.82, 2.311, 0.939, 4, "limestone", stacks=(-1,))
        _shops(p, 1.721, -0.964, 1.092, 0.858, 2, "rose")
    # Leave the second chimney off until the clock dials clear it.
    floors, stacks = (3, (-1, 1)) if level == 2 else (2, (-1,))
    _shops(p, -1.394, 0.25, 1.398, 0.779, floors, "brick", stacks=stacks)
    _kiosks(p, level)
