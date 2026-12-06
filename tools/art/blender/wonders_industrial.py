"""The Industrial Age's wonders: Eiffel Tower and Statue of Liberty.

Built like the wonders in `wonders.py`: at the origin on Z = 0, 6 x 6 tiles
(`HALF` = 3), fronts toward -X and -Y, one look for every culture, with team
colour somewhere on each.
"""

import math
import random

from kit import MeshBuilder, Wall, box, cylinder, lumpy, masonry, paint, ring, sphere, tint
from models import _bench, _flag, _root, _wall_banner, dirt_patch
from wonders import HALF, _mats


def _industrial_mats():
    """The wonders' palette plus the Industrial Age's own metals."""
    m = _mats()
    m.update(
        {
            "puddled_iron": paint("ind_puddled_iron", (0.36, 0.25, 0.18), (0.22, 0.15, 0.1), scale=6, roughness=0.55, metallic=0.35),
            "verdigris": paint("ind_verdigris", (0.34, 0.6, 0.5), (0.2, 0.42, 0.36), scale=4, roughness=0.6, metallic=0.15),
            "granite": paint("ind_granite", (0.74, 0.7, 0.66), (0.56, 0.52, 0.5), scale=12),
            "gravel": paint("ind_gravel", (0.84, 0.78, 0.66), (0.7, 0.64, 0.52), scale=14),
        }
    )
    return m


def _clipped_tree(m, x, y, h=0.7, r=0.22, seed=0):
    """A trimmed park tree: a straight trunk and a round clipped crown."""
    cylinder(0.035, h * 0.6, (x, y, h * 0.3), m["bark"], verts=8)
    c = sphere(r, (x, y, h * 0.6 + r * 0.7), m["leaf"], scale=(1, 1, 0.9), subdiv=3)
    lumpy(c, strength=0.03, size=0.07, seed=seed)


def _street_lamp(m, x, y, h=0.55):
    """A cast-iron lamp post with a lit lantern."""
    cylinder(0.035, 0.06, (x, y, 0.03), m["iron"], verts=8)
    cylinder(0.016, h, (x, y, h / 2), m["iron"], verts=8)
    box((0.06, 0.06, 0.08), (x, y, h + 0.04), m["lit"], bevel=False)
    cylinder(0.05, 0.04, (x, y, h + 0.1), m["iron"], verts=8, radius_top=0.0)


# Eiffel Tower -------------------------------------------------------------

_E_H1 = 1.6  # first platform
_E_H2 = 3.15  # second platform, where the legs meet
_E_TOP = 7.3  # top platform
_E_FOOT = 0.26  # top of the stone piers


def _eiffel_w(z):
    """The tower's outer half width at height z: a curve that flares out to
    the four feet."""
    return 0.09 + 1.86 * math.exp(-z / 2.6)


def _eiffel_t(z):
    """A leg's thickness at height z, until the legs merge at the second
    platform."""
    k = min(1.0, max(0.0, z / _E_H2))
    return 0.8 + (_eiffel_w(_E_H2) - 0.8) * k


def _lerp3(a, b, t):
    return tuple(a[i] + (b[i] - a[i]) * t for i in range(3))


def _eiffel_legs(mb, iron, chord=0.05, brace=0.028):
    """Four lattice legs from the piers to the second platform, each four
    curved chords tied by a few chunky X braces per face."""
    levels = [_E_FOOT, 0.72, 1.18, _E_H1, 2.1, 2.62, _E_H2]

    def corner(sx, sy, a, b, z):
        w, t = _eiffel_w(z), _eiffel_t(z)
        return (sx * (w - a * t), sy * (w - b * t), z)

    corners = ((0, 0), (1, 0), (1, 1), (0, 1))
    faces = ((0, 1), (1, 2), (2, 3), (3, 0))
    for sx in (-1, 1):
        for sy in (-1, 1):
            for a, b in corners:
                if (a, b) == (0, 0):
                    continue  # the outer chord runs on up the shaft
                zs = [_E_FOOT + (_E_H2 - _E_FOOT) * k / 10 for k in range(11)]
                mb.tube([corner(sx, sy, a, b, z) for z in zs], chord * 0.85, iron, sides=6)
            for z0, z1 in zip(levels, levels[1:]):
                for i, j in faces:
                    p0, q0 = corner(sx, sy, *corners[i], z0), corner(sx, sy, *corners[j], z0)
                    p1, q1 = corner(sx, sy, *corners[i], z1), corner(sx, sy, *corners[j], z1)
                    mb.tube([p0, q1], brace, iron, sides=5)
                    mb.tube([q0, p1], brace, iron, sides=5)
            for z in levels[:-1]:
                pts = [corner(sx, sy, *c, z) for c in corners]
                for i, j in faces:
                    mb.tube([pts[i], pts[j]], brace * 1.1, iron, sides=5)


def _eiffel_shaft(mb, iron, chord=0.05, brace=0.026):
    """The four outer chords from the feet to the top, and the merged shaft
    above the second platform, its panels shortening as it tapers."""
    for sx in (-1, 1):
        for sy in (-1, 1):
            zs = [_E_FOOT + (_E_TOP - _E_FOOT) * (k / 24) for k in range(25)]
            mb.tube([(sx * _eiffel_w(z), sy * _eiffel_w(z), z) for z in zs], chord, iron, sides=6, radius_end=chord * 0.6)
    levels = [_E_H2, 3.75, 4.35, 4.95, 5.5, 6.0, 6.45, 6.9, _E_TOP]
    sq = ((-1, -1), (1, -1), (1, 1), (-1, 1))
    for z0, z1 in zip(levels, levels[1:]):
        w0, w1 = _eiffel_w(z0), _eiffel_w(z1)
        for i in range(4):
            (ax, ay), (bx, by) = sq[i], sq[(i + 1) % 4]
            mb.tube([(ax * w0, ay * w0, z0), (bx * w1, by * w1, z1)], brace, iron, sides=5)
            mb.tube([(bx * w0, by * w0, z0), (ax * w1, ay * w1, z1)], brace, iron, sides=5)
            mb.tube([(ax * w1, ay * w1, z1), (bx * w1, by * w1, z1)], brace, iron, sides=5)


def _eiffel_arches(mb, iron):
    """The great ornamental arch on each face between the legs, under the
    first platform, with a lighter arch above it tied by short struts."""
    spring, crown = 0.3, _E_H1 - 0.5
    for axis in ("x", "y"):
        for s in (-1, 1):
            main, upper = [], []
            for k in range(17):
                th = math.pi * k / 16
                z = spring + (crown - spring) * math.sin(th)
                half = _eiffel_w(spring) - _eiffel_t(spring) + 0.1
                u = -half * math.cos(th)
                plane = s * (_eiffel_w(z) + 0.02)
                main.append((u, plane, z) if axis == "x" else (plane, u, z))
                z2 = min(z + 0.14 + 0.08 * (1 - math.sin(th)), crown + 0.14)
                plane2 = s * (_eiffel_w(z2) + 0.02)
                upper.append((u * 1.02, plane2, z2) if axis == "x" else (plane2, u * 1.02, z2))
            mb.tube(main, 0.065, iron, sides=8)
            mb.tube(upper[2:-2], 0.028, iron, sides=5)
            for k in range(3, 14, 2):
                mb.tube([main[k], upper[k]], 0.022, iron, sides=4)


def _railing(m, half, z, mat, post_every=0.18, h=0.1):
    """A square railing of `half` round a deck at z."""
    for s in (-1, 1):
        box((2 * half, 0.025, 0.025), (0, s * half, z + h), m[mat], bevel=False)
        box((0.025, 2 * half, 0.025), (s * half, 0, z + h), m[mat], bevel=False)
    n = max(2, int(2 * half / post_every))
    for k in range(n + 1):
        u = -half + 2 * half * k / n
        for s in (-1, 1):
            box((0.018, 0.018, h), (u, s * half, z + h / 2), m[mat], bevel=False)
            box((0.018, 0.018, h), (s * half, u, z + h / 2), m[mat], bevel=False)


def _deck(m, half, z, thick, fascia, team_band=True):
    """A platform: a deck on a deep iron fascia with a team band and arched
    openings along its two seen faces."""
    iron = m["puddled_iron"]
    box((2 * half, 2 * half, thick), (0, 0, z - thick / 2), iron)
    box((2 * half - 0.02, 2 * half - 0.02, 0.02), (0, 0, z + 0.005), tint(m["timber"], 0.9), bevel=False)
    box((2 * half + 0.04, 2 * half + 0.04, 0.04), (0, 0, z - thick - 0.02), tint(iron, 0.85))
    for side in ("-x", "-y"):
        wall = Wall(side, -half)
        if team_band:
            wall.box(0.0, z - thick * 0.72, 2 * half, thick * 0.28, 0.02, m["team"], out=0.004, bevel=False)
        bays = max(3, int(2 * half / 0.32))
        span = 2 * half / bays
        for k in range(bays):
            u = -half + span * (k + 0.5)
            wall.box(u, z - thick * 0.28, span * 0.55, thick * 0.32, 0.02, tint(iron, 0.6), out=0.002, bevel=False)
    _railing(m, half - 0.02, z, "iron")


def eiffel_tower():
    """A wrought-iron lattice tower: four legs flaring out to stone piers,
    great arches between them, two platforms, and a slim shaft rising to a
    lantern and the owner's flag."""
    m = _industrial_mats()
    iron = m["puddled_iron"]
    rng = random.Random(201)
    dirt_patch(HALF, HALF, seed=201)
    # The plaza: a gravel square with a stone kerb, and lawns before it.
    box((5.4, 5.4, 0.08), (0, 0, 0.04), m["gravel"])
    for side in ("-x", "-y"):
        masonry(Wall(side, -2.7), -2.7, 2.7, 0.0, 0.08, m["stone"], block=(0.34, 0.08), seed=201)
    for (cx, cy, w, d) in ((0.0, -2.42, 2.2, 0.36), (-2.42, 0.0, 0.36, 2.2), (0.0, 2.42, 2.2, 0.36), (2.42, 0.0, 0.36, 2.2)):
        box((w, d, 0.04), (cx, cy, 0.1), m["grass"])
    # The stone piers under each foot.
    for sx in (-1, 1):
        for sy in (-1, 1):
            c = _eiffel_w(_E_FOOT) - _eiffel_t(_E_FOOT) / 2
            box((0.98, 0.98, _E_FOOT - 0.06), (sx * c, sy * c, 0.08 + (_E_FOOT - 0.08) / 2), m["granite"])
            box((1.04, 1.04, 0.05), (sx * c, sy * c, _E_FOOT - 0.02), m["cut_stone"])
            for side, plane, a in (("-y", sy * c - 0.49, sx * c), ("-x", sx * c - 0.49, sy * c)):
                masonry(Wall(side, plane), a - 0.49, a + 0.49, 0.08, _E_FOOT - 0.05, m["granite"], block=(0.22, 0.09), seed=202 + sx + 2 * sy)
    # The ironwork, as one mesh.
    mb = MeshBuilder("eiffel_iron")
    _eiffel_legs(mb, iron)
    _eiffel_shaft(mb, iron)
    _eiffel_arches(mb, iron)
    mb.finish()
    # The first platform, with glazed pavilions along its edges.
    p1 = _eiffel_w(_E_H1) + 0.14
    _deck(m, p1, _E_H1, 0.26, True)
    for sx, sy, rot in ((0, -1, 0), (-1, 0, 90), (0, 1, 0), (1, 0, 90)):
        x, y = sx * (p1 - 0.2), sy * (p1 - 0.2)
        w, d = (0.7, 0.24) if rot == 0 else (0.24, 0.7)
        box((w, d, 0.22), (x, y, _E_H1 + 0.11), m["glass"])
        box((w + 0.06, d + 0.06, 0.05), (x, y, _E_H1 + 0.245), iron)
        box((w * 0.7 if rot == 0 else d * 0.5, d * 0.5 if rot == 0 else d * 0.7, 0.06), (x, y, _E_H1 + 0.3), m["slate"])
    # The second platform.
    p2 = _eiffel_w(_E_H2) + 0.1
    _deck(m, p2, _E_H2, 0.18, True)
    box((0.5, 0.5, 0.2), (0, 0, _E_H2 + 0.1), m["glass"])
    box((0.56, 0.56, 0.04), (0, 0, _E_H2 + 0.22), iron)
    # A gallery ring part way up the shaft.
    zg = 5.0
    wg = _eiffel_w(zg) + 0.06
    box((2 * wg, 2 * wg, 0.06), (0, 0, zg), iron)
    _railing(m, wg - 0.01, zg + 0.03, "iron", post_every=0.12, h=0.06)
    # The top: a glazed cabin, the lantern, and the owner's flag.
    wt = _eiffel_w(_E_TOP) + 0.05
    box((2 * wt, 2 * wt, 0.07), (0, 0, _E_TOP), iron)
    box((2 * wt - 0.08, 2 * wt - 0.08, 0.2), (0, 0, _E_TOP + 0.13), m["glass"])
    for sx in (-1, 1):
        for sy in (-1, 1):
            box((0.03, 0.03, 0.2), (sx * (wt - 0.04), sy * (wt - 0.04), _E_TOP + 0.13), iron, bevel=False)
    box((2 * wt + 0.04, 2 * wt + 0.04, 0.05), (0, 0, _E_TOP + 0.255), iron)
    cylinder(0.1, 0.22, (0, 0, _E_TOP + 0.39), iron, verts=12, radius_top=0.07)
    cylinder(0.075, 0.1, (0, 0, _E_TOP + 0.55), m["lit"], verts=12)
    sphere(0.08, (0, 0, _E_TOP + 0.62), m["gold"], scale=(1, 1, 0.8), subdiv=2)
    _flag(m, 0, 0, _E_TOP + 0.66, pole=0.7, w=0.5, h=0.3)
    # The park: trimmed trees, lamps and benches round the plaza.
    for k, (x, y) in enumerate(((-0.8, -2.45), (0.8, -2.45), (-2.45, -0.8), (-2.45, 0.8), (2.45, 0.8), (0.8, 2.45))):
        _clipped_tree(m, x, y, h=0.6, r=0.2 + rng.uniform(0, 0.04), seed=201 + k)
    for x, y in ((0.0, -2.3), (-2.3, 0.0)):
        _street_lamp(m, x, y)
    for x, y in ((-1.55, -1.3), (1.3, -1.55)):
        _street_lamp(m, x, y, h=0.45)
    _bench(m, -0.35, -2.25)
    _bench(m, -2.25, 0.35, rot=math.radians(90))
    # Team pennants on poles at the two front feet.
    _flag(m, -2.6, -1.0, 0.08, pole=0.8)
    _flag(m, -1.0, -2.6, 0.08, pole=0.8)


# Statue of Liberty --------------------------------------------------------


def _star(points, r_out, r_in, z0, z1, mat, name="star"):
    """A star-shaped prism (the fort's walls) about the origin."""
    mb = MeshBuilder(name)
    ring_ = []
    for k in range(points * 2):
        a = math.tau * k / (points * 2) + math.pi / 4
        r = r_out if k % 2 == 0 else r_in
        ring_.append((r * math.cos(a), r * math.sin(a)))
    mb.loft([[(x, y, z0) for x, y in ring_], [(x, y, z1) for x, y in ring_]], mat)
    mb.finish()


def _liberty_figure(m, x, y, z, scale=1.0, turn=-45.0):
    """A robed woman crowned with rays, her right arm raising a torch with a
    gilded flame, her left holding a tablet against her side, facing the
    camera. Built facing -Y; her right hand is toward -X."""
    root = _root(x, y, z, math.radians(turn))
    root.scale = (scale,) * 3
    s = m["verdigris"]
    deep = tint(s, 0.82)

    def ellipse(zz, rx, ry, dy=0.0, folds=0.0, n=24, phase=0.0):
        pts = []
        for k in range(n):
            a = math.tau * k / n
            f = 1.0 + folds * math.cos(7 * a + phase)
            pts.append((rx * f * math.cos(a), dy + ry * f * math.sin(a), zz))
        return pts

    # The robe, falling in folds from the shoulders to a wide hem.
    body = MeshBuilder("liberty_robe")
    body.loft(
        [
            ellipse(0.0, 0.56, 0.48, 0.02, 0.12),
            ellipse(0.25, 0.52, 0.44, 0.02, 0.11, phase=0.3),
            ellipse(0.9, 0.44, 0.36, 0.0, 0.1, phase=0.6),
            ellipse(1.6, 0.36, 0.3, 0.0, 0.07, phase=0.9),
            ellipse(2.05, 0.35, 0.29, 0.0, 0.03),
            ellipse(2.45, 0.4, 0.29, -0.01, 0.02),
            ellipse(2.72, 0.44, 0.26, 0.0, 0.0),
            ellipse(2.86, 0.3, 0.2, 0.0),
            ellipse(2.95, 0.1, 0.1, 0.0),
        ],
        s,
        smooth=True,
    )
    # The stola: a mantle drawn across from her left shoulder to the hip.
    body.loft(
        [
            [(0.42, -0.05, 2.78), (0.3, -0.24, 2.7), (0.1, -0.3, 2.5), (-0.15, -0.36, 2.15), (-0.36, -0.36, 1.8)],
            [(0.46, 0.08, 2.6), (0.38, -0.3, 2.45), (0.15, -0.38, 2.2), (-0.12, -0.42, 1.9), (-0.36, -0.42, 1.55)],
        ],
        deep,
        smooth=True,
        cap=False,
    )
    # Her right arm raised high, the left bent to hold the tablet.
    body.tube([(-0.38, 0.0, 2.72), (-0.5, 0.02, 3.3), (-0.56, 0.04, 3.95)], 0.12, s, sides=10, radius_end=0.085)
    body.tube([(0.4, 0.0, 2.72), (0.48, 0.0, 2.25), (0.4, -0.3, 2.38)], 0.11, s, sides=10, radius_end=0.08)
    body.tube([(0, 0, 2.86), (0, -0.01, 3.08)], 0.09, s, sides=10)
    # A loose sleeve falling from the raised arm to the shoulder.
    body.tube([(-0.53, 0.03, 3.55), (-0.47, 0.02, 3.1), (-0.42, 0.0, 2.8)], 0.11, s, sides=10, radius_end=0.19)
    body.finish(parent=root)
    sphere(0.13, (-0.4, 0, 2.72), s, subdiv=2, parent=root)
    sphere(0.12, (0.4, 0, 2.7), s, scale=(1, 1, 0.85), subdiv=2, parent=root)
    sphere(0.085, (-0.56, 0.04, 3.98), s, subdiv=2, parent=root)  # the raised hand
    # Head, hair knot and the crown with seven rays.
    sphere(0.2, (0, -0.01, 3.22), s, scale=(0.86, 0.95, 1.1), subdiv=3, parent=root)
    sphere(0.19, (0, 0.04, 3.27), deep, scale=(0.9, 0.95, 0.95), subdiv=2, parent=root)
    box((0.045, 0.06, 0.09), (0, -0.2, 3.2), s, parent=root)  # nose
    ring(0.19, 0.035, (0, 0.0, 3.34), s, segments=20, parent=root)
    for k in range(7):
        a = math.pi * (0.12 + 0.76 * k / 6)
        dx, dz = math.cos(a), math.sin(a)
        cylinder(
            0.035, 0.34, (0.3 * dx, -0.05, 3.36 + 0.2 * dz), s, verts=6, radius_top=0.004, rot=(0, math.atan2(dx, dz), 0), parent=root
        )
    # The tablet, held against her left side.
    box((0.1, 0.4, 0.58), (0.5, -0.28, 2.16), tint(s, 0.92), rot=(math.radians(14), math.radians(-6), 0), parent=root)
    sphere(0.075, (0.42, -0.32, 2.4), s, subdiv=2, parent=root)  # the left hand
    # The torch: a handle, a railed cup and a gilded flame.
    cylinder(0.055, 0.42, (-0.56, 0.04, 4.2), s, verts=10, radius_top=0.075, parent=root)
    cylinder(0.12, 0.08, (-0.56, 0.04, 4.43), s, verts=14, radius_top=0.17, parent=root)
    ring(0.17, 0.02, (-0.56, 0.04, 4.49), s, segments=16, parent=root)
    flame = MeshBuilder("liberty_flame")
    flame.loft(
        [ellipse(4.48, 0.13, 0.13, 0.0, n=12), ellipse(4.6, 0.17, 0.17, 0.0, 0.15, n=12), ellipse(4.74, 0.14, 0.14, 0.0, 0.2, n=12, phase=0.5), ellipse(4.86, 0.07, 0.07, 0.0, 0.2, n=12), ellipse(4.95, 0.01, 0.01, 0.0, n=12)],
        m["gold"],
        smooth=True,
    )
    flame.finish(loc=(-0.56, 0.04, 0.0), parent=root)
    return root


def _pedestal(m, z0, w, h):
    """The granite pedestal: a stepped base, a body with a loggia and team
    banners on each seen face, a cornice, and a parapet round the top."""
    g = m["granite"]
    box((w + 0.5, w + 0.5, 0.22), (0, 0, z0 + 0.11), g)
    box((w + 0.25, w + 0.25, 0.25), (0, 0, z0 + 0.345), g)
    for k, (ww, a, b) in enumerate(((w + 0.5, 0.0, 0.22), (w + 0.25, 0.22, 0.47))):
        for side in ("-x", "-y"):
            masonry(Wall(side, -ww / 2), -ww / 2, ww / 2, z0 + a, z0 + b, g, block=(0.36, 0.12), seed=211 + k, shade=0.05)
    zb = z0 + 0.47
    body_h = h - 0.47 - 0.4
    box((w, w, body_h), (0, 0, zb + body_h / 2), g)
    for side in ("-x", "-y"):
        wall = Wall(side, -w / 2)
        masonry(wall, -w / 2, w / 2, zb, zb + body_h, g, block=(0.3, 0.14), seed=213, shade=0.05, holes=((-0.28, 0.28, zb + body_h * 0.45, zb + body_h * 0.82), (-0.14, 0.14, zb, zb + 0.46)))
        # Corner piers standing proud.
        for u in (-w / 2 + 0.12, w / 2 - 0.12):
            wall.box(u, zb + body_h / 2, 0.24, body_h, 0.06, tint(g, 1.05))
        # The loggia: a dark opening with two columns.
        wall.box(0.0, zb + body_h * 0.635, 0.54, body_h * 0.37, 0.02, m["window"], out=-0.01, bevel=False)
        for u in (-0.12, 0.12):
            wall.box(u, zb + body_h * 0.635, 0.06, body_h * 0.37, 0.06, tint(g, 1.08))
        wall.box(0.0, zb + body_h * 0.84, 0.66, 0.06, 0.07, m["cut_stone"])
        wall.box(0.0, zb + body_h * 0.44, 0.66, 0.05, 0.07, m["cut_stone"])
        # A door below, and team banners either side.
        wall.box(0.0, zb + 0.22, 0.24, 0.44, 0.02, m["door"], out=-0.005, bevel=False)
        for u in (-w / 2 + 0.12, w / 2 - 0.12):
            _wall_banner(m, wall, u, zb + body_h * 0.86, w=0.18, h=0.66, out=0.07)
        # A frieze of discs under the cornice.
        for k in range(5):
            u = -0.6 + 0.3 * k
            cylinder(0.05, 0.02, Wall(side, -w / 2 - 0.01).pt(u, zb + body_h + 0.1, 0.0), m["cut_stone"], verts=12, rot=((math.radians(90), 0, 0) if side == "-y" else (0, math.radians(90), 0)))
    zc = zb + body_h
    box((w + 0.04, w + 0.04, 0.2), (0, 0, zc + 0.1), g)
    box((w + 0.18, w + 0.18, 0.08), (0, 0, zc + 0.24), m["cut_stone"])
    box((w - 0.06, w - 0.06, 0.12), (0, 0, zc + 0.34), g)
    # The parapet round the statue's plinth.
    for s in (-1, 1):
        box((w, 0.06, 0.1), (0, s * (w / 2 - 0.03), zc + 0.45), m["cut_stone"])
        box((0.06, w, 0.1), (s * (w / 2 - 0.03), 0, zc + 0.45), m["cut_stone"])
    box((w * 0.62, w * 0.62, 0.14), (0, 0, zc + 0.47), g)
    return zc + 0.54


def statue_of_liberty():
    """A copper-green robed figure raising a gilded torch, crowned with
    rays and holding a tablet, on a tall granite pedestal inside a
    star-shaped fort, on an island ringed by a quay and harbour water."""
    m = _industrial_mats()
    dirt_patch(HALF, HALF, seed=210)
    # The quay round the island, and the harbour water inside it.
    box((5.7, 5.7, 0.08), (0, 0, 0.04), tint(m["stone"], 0.78))
    for side in ("-x", "-y"):
        masonry(Wall(side, -2.85), -2.85, 2.85, 0.0, 0.08, m["stone"], block=(0.34, 0.08), seed=210)
    box((5.4, 5.4, 0.02), (0, 0, 0.085), m["water"], bevel=False)
    # The island: a grassy disc with a stone rim.
    cylinder(2.6, 0.14, (0, 0, 0.11), m["stone"], verts=48)
    cylinder(2.5, 0.03, (0, 0, 0.19), m["grass"], verts=48)
    # The star fort: eleven points of granite wall, a lawn inside.
    _star(11, 2.35, 1.75, 0.18, 0.55, m["granite"], name="fort")
    _star(11, 2.4, 1.8, 0.55, 0.6, m["cut_stone"], name="fort_coping")
    cylinder(1.72, 0.04, (0, 0, 0.61), m["grass"], verts=40)
    # The pedestal and the statue on it.
    top = _pedestal(m, 0.6, 1.3, 2.45)
    _liberty_figure(m, 0.0, 0.0, top, scale=0.98)
    # Paths, lamps and trees on the island, flags at the fort's front.
    for k, (x, y) in enumerate(((-2.35, 1.4), (1.4, -2.35), (2.05, 1.6))):
        _clipped_tree(m, x, y, h=0.55, r=0.18, seed=210 + k)
    for x, y in ((-1.95, -1.95), (-2.55, -0.2), (-0.2, -2.55)):
        _street_lamp(m, x, y, h=0.4)
    _flag(m, -1.35, -1.35, 0.61, pole=0.75)
    _flag(m, 1.45, 1.45, 0.61, pole=0.75)
    # Mooring posts along the quay's front.
    for x in (-2.0, -0.7, 0.7, 2.0):
        cylinder(0.05, 0.16, (x, -2.78, 0.16), m["dark_stone"], verts=10)
    for y in (-2.0, -0.7, 0.7, 2.0):
        cylinder(0.05, 0.16, (-2.78, y, 0.16), m["dark_stone"], verts=10)


# name -> (builder, height of its top in tiles, (portrait look-at height,
# portrait size)). render_all.py registers these.
WONDERS = {
    "eiffel_tower": (eiffel_tower, 8.8, (4.5, 11.0)),
    "statue_of_liberty": (statue_of_liberty, 8.2, (3.7, 9.8)),
}
