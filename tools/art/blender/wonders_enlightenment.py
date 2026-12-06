"""The Enlightenment Age's wonders: Royal Observatory and Versailles.

Built like the wonders in `wonders.py`: at the origin on Z = 0, 6 x 6 tiles
(`HALF` = 3), fronts toward -X and -Y, one look for every culture, with team
colour somewhere on each.
"""

import math
import random

from kit import MeshBuilder, RoofFace, Wall, box, cylinder, lumpy, masonry, paint, quoins, ridge_line, ring, roof_cover, sphere, tint
from models import _arch, _columns, _door, _flag, _path, _wall_banner, _window, dirt_patch
from wonders import HALF, _lifted, _mats


def _emats():
    """The wonders' palette plus this age's own stones, slates and greens."""
    m = _mats()
    m.update(
        {
            "palace_stone": paint("enl_palace_stone", (0.96, 0.9, 0.76), (0.82, 0.74, 0.58), scale=6),
            "palace_slate": paint("enl_palace_slate", (0.3, 0.33, 0.42), (0.2, 0.22, 0.3), scale=5),
            "gravel": paint("enl_gravel", (0.86, 0.8, 0.66), (0.72, 0.66, 0.52), scale=9),
            "parterre": paint("enl_parterre", (0.42, 0.6, 0.28), (0.28, 0.44, 0.18), scale=4),
            "topiary": paint("enl_topiary", (0.22, 0.4, 0.18), (0.12, 0.26, 0.1), scale=6),
            "obs_brick": paint("enl_obs_brick", (0.7, 0.33, 0.24), (0.5, 0.22, 0.16), scale=9),
            "obs_dome": paint("enl_obs_dome", (0.42, 0.62, 0.56), (0.28, 0.44, 0.4), scale=5, roughness=0.5, metallic=0.25),
            "obs_dark": paint("enl_obs_dark", (0.08, 0.08, 0.1), (0.04, 0.04, 0.05)),
            "obs_ball": paint("enl_obs_ball", (0.86, 0.2, 0.16), (0.62, 0.1, 0.08), scale=5, roughness=0.4),
            "obs_brass": paint("enl_obs_brass", (0.92, 0.72, 0.36), (0.66, 0.46, 0.18), roughness=0.3, metallic=0.75),
            "obs_white": paint("enl_obs_white", (0.92, 0.92, 0.9), (0.74, 0.74, 0.72), roughness=0.5),
        }
    )
    return m


def _cone(m, x, y, h=0.5, r=0.12, z=0.0, seed=0):
    """A clipped cone of yew in a garden."""
    cylinder(r * 0.55, 0.06, (x, y, z + 0.03), m["cut_stone"], verts=10)
    c = cylinder(r, h, (x, y, z + 0.06 + h / 2), m["topiary"], verts=12, radius_top=0.01)
    lumpy(c, strength=0.008, size=0.04, seed=seed)


def _ball_tree(m, x, y, h=0.55, r=0.17, seed=0):
    """A clipped lollipop tree: a trunk and a round head."""
    cylinder(0.025, h, (x, y, h / 2), m["bark"], verts=6)
    s = sphere(r, (x, y, h + r * 0.7), m["topiary"], subdiv=2)
    lumpy(s, strength=0.015, size=0.06, seed=seed)


def _mansard(m, cx, cy, w, d, z, h=0.52, inset=0.27, seed=0):
    """A mansard roof: steep slate faces broken near the top into a low lead
    deck, with a gilded cresting along the break."""
    hw, hd = w / 2 + 0.05, d / 2 + 0.05
    i = inset
    faces = [
        RoofFace((-hw, -hd, 0), (hw, -hd, 0), (-hw + i, -hd + i, h), (hw - i, -hd + i, h)),
        RoofFace((hw, -hd, 0), (hw, hd, 0), (hw - i, -hd + i, h), (hw - i, hd - i, h)),
        RoofFace((hw, hd, 0), (-hw, hd, 0), (hw - i, hd - i, h), (-hw + i, hd - i, h)),
        RoofFace((-hw, hd, 0), (-hw, -hd, 0), (-hw + i, hd - i, h), (-hw + i, -hd + i, h)),
    ]
    mb = MeshBuilder("mansard")
    roof_cover(mb, faces, "slate", m["palace_slate"], seed=seed, thickness=0.04)
    lead = tint(m["lead"], 0.62)
    for sx in (-1, 1):
        for sy in (-1, 1):
            ridge_line(mb, (sx * hw, sy * hd, 0.0), (sx * (hw - i), sy * (hd - i), h), 0.022, lead)
    tw, td = 2 * (hw - i), 2 * (hd - i)
    mb.box((0, 0, h + 0.04), (tw, td, 0.08), lead)
    for y in (-td / 2, td / 2):
        mb.box((0, y, h + 0.1), (tw, 0.025, 0.05), m["gold"])
    for x in (-tw / 2, tw / 2):
        mb.box((x, 0, h + 0.1), (0.025, td, 0.05), m["gold"])
    n = max(2, int(tw / 0.3))
    for k in range(n + 1):
        mb.box((-tw / 2 + tw * k / n, -td / 2, h + 0.15), (0.025, 0.025, 0.07), m["gold"])
    mb.finish((cx, cy, z))
    return hw, hd, i


def _dormers(m, cx, cy, hw, hd, inset, z, h, side, us):
    """Dormer windows with little triangular pediments on the mansard's -Y
    or -X face."""
    zc = z + h * 0.4
    off = inset * 0.4
    for u in us:
        wall = Wall(side, (cy - hd + off) if side == "-y" else (cx - hw + off))
        uu = cx + u if side == "-y" else cy + u
        wall.box(uu, zc, 0.15, 0.2, 0.18, m["palace_stone"], out=-0.12)
        wall.box(uu, zc - 0.01, 0.08, 0.12, 0.02, m["glass"], out=0.055, bevel=False)
        wall.box(uu, zc - 0.075, 0.13, 0.02, 0.03, m["palace_stone"], out=0.055)
        _pediment(m, Wall(side, wall.plane + 0.11), uu, zc + 0.1, 0.19, 0.08, depth=0.18, mat="palace_stone")
        sphere(0.018, wall.pt(uu, zc + 0.2, 0.02), m["gold"], subdiv=1)


def _palace_face(m, wall, a, b, z0, z1, bays, seed=0, skip=()):
    """A palace front between u = a and b: a rusticated ground floor of
    arched windows, a storey band, tall windows above between pilasters,
    and a cornice with a balustrade."""
    rng = random.Random(seed)
    zm = z0 + (z1 - z0) * 0.46
    holes = []
    span = (b - a) / bays
    for k in range(bays):
        u = a + span * (k + 0.5)
        holes.append((u - 0.09, u + 0.09, z0 + 0.06, z0 + 0.34))
    masonry(wall, a, b, z0, zm, m["palace_stone"], block=(0.3, 0.09), proud=0.01, gap=0.014, holes=holes, seed=seed, shade=0.03)
    wall.box((a + b) / 2, zm, b - a + 0.02, 0.04, 0.04, m["palace_stone"])
    wall.box((a + b) / 2, z1 - 0.03, b - a + 0.04, 0.06, 0.05, m["palace_stone"])
    wall.box((a + b) / 2, z1 - 0.065, b - a + 0.02, 0.012, 0.055, m["gold"], bevel=False)
    for k in range(bays + 1):  # pilasters
        wall.box(a + span * k, (zm + z1) / 2, 0.05, z1 - zm - 0.04, 0.025, tint(m["palace_stone"], 1.04))
    for k in range(bays):
        u = a + span * (k + 0.5)
        if k in skip:
            continue
        _window(m, wall, u, z0 + 0.2, w=0.13, h=0.24, frame="palace_stone", shutters=False, lit=rng.random() < 0.25, sill=None, arch=True)
        _window(m, wall, u, zm + 0.2, w=0.13, h=0.26, frame="palace_stone", shutters=False, lit=rng.random() < 0.3, sill="palace_stone")
        wall.box(u, zm + 0.36, 0.2, 0.025, 0.04, m["gold"], bevel=False)  # gilded lintel


def _balustrade(m, wall, a, b, z, urns=4):
    """A stone balustrade along a roof edge, with gilded urns."""
    wall.box((a + b) / 2, z + 0.015, b - a, 0.03, 0.09, m["palace_stone"])
    wall.box((a + b) / 2, z + 0.12, b - a, 0.025, 0.09, m["palace_stone"])
    n = max(2, int((b - a) / 0.06))
    for k in range(n):
        wall.box(a + (b - a) * (k + 0.5) / n, z + 0.07, 0.022, 0.08, 0.03, m["palace_stone"], out=0.03, bevel=False)
    for k in range(urns):
        u = a + (b - a) * (k + 0.5) / urns
        p = wall.pt(u, z + 0.18, 0.045)
        cylinder(0.03, 0.08, p, m["gold"], verts=10, radius_top=0.04)
        sphere(0.018, (p[0], p[1], p[2] + 0.06), m["gold"], subdiv=1)


def _palace_block(m, x0, x1, y0, y1, z0, z1, roof_h=0.42, seed=0, bays_y=None, bays_x=None, front=True, left=True, skip_y=(), skip_x=()):
    """One block of the palace: walls with their fronts, and a mansard."""
    box((x1 - x0, y1 - y0, z1 - z0), ((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2), tint(m["palace_stone"], 0.92))
    if front:
        _palace_face(m, Wall("-y", y0), x0, x1, z0, z1, bays_y or max(1, round((x1 - x0) / 0.3)), seed=seed, skip=skip_y)
    if left:
        _palace_face(m, Wall("-x", x0), y0, y1, z0, z1, bays_x or max(1, round((y1 - y0) / 0.3)), seed=seed + 1, skip=skip_x)
    hw, hd, i = _mansard(m, (x0 + x1) / 2, (y0 + y1) / 2, x1 - x0, y1 - y0, z1, h=roof_h, seed=seed)
    return hw, hd, i


def _chimney(m, x, y, z):
    box((0.1, 0.22, 0.24), (x, y, z + 0.12), m["palace_stone"])
    box((0.13, 0.25, 0.03), (x, y, z + 0.25), m["palace_stone"])


def _pediment(m, wall, u, z, w, h, depth=0.08, mat="palace_stone", disc=None):
    """A triangular pediment standing on a wall at height z, optionally with
    a disc (a clock, a sun) in its tympanum."""
    mb = MeshBuilder("pediment")
    lo = [wall.pt(u - w / 2, z, 0.0), wall.pt(u + w / 2, z, 0.0), wall.pt(u, z + h, 0.0), wall.pt(u, z + h, 0.0)]
    hi = [wall.pt(u - w / 2, z, depth), wall.pt(u + w / 2, z, depth), wall.pt(u, z + h, depth), wall.pt(u, z + h, depth)]
    mb.hexa(lo + hi, m[mat])
    mb.finish()
    for s in (-1, 1):  # raking cornices
        ln = math.hypot(w / 2, h)
        wall.box(u + s * w / 4, z + h / 2 + 0.01, ln + 0.04, 0.03, depth + 0.02, m[mat], tilt=-s * math.atan2(h, w / 2))
    wall.box(u, z - 0.01, w + 0.04, 0.03, depth + 0.02, m[mat])
    if disc is not None:
        p = wall.pt(u, z + h * 0.38, depth + 0.005)
        rot = (math.radians(90), 0, 0) if wall.axis == "y" else (0, math.radians(90), 0)
        cylinder(h * 0.24, 0.015, p, m[disc], verts=20, rot=rot)


def _rider(m, x, y, z, s=1.0, turn=-45.0, mat="gold"):
    """A king on a rearing horse, on the spot (x, y, z), facing `turn`."""
    from models import _root

    root = _root(x, y, z, math.radians(turn))
    g = m[mat]
    sphere(0.17 * s, (0, 0, 0.36 * s), g, scale=(1.0, 0.45, 0.48), parent=root)  # body (along local x)
    cylinder(0.05 * s, 0.22 * s, (0.15 * s, 0, 0.48 * s), g, verts=8, rot=(0, math.radians(35), 0), parent=root)
    box((0.13 * s, 0.06 * s, 0.07 * s), (0.24 * s, 0, 0.57 * s), g, rot=(0, math.radians(-20), 0), parent=root)
    for dx, lift in ((0.1, 0.12), (-0.11, 0.0)):
        for dy in (-0.045, 0.045):
            cylinder(0.022 * s, 0.26 * s, ((dx + (0.03 if lift else 0)) * s, dy * s, (0.15 + lift) * s), g, verts=6, rot=(0, math.radians(-30 if lift else 0), 0), parent=root)
    cylinder(0.02 * s, 0.18 * s, (-0.19 * s, 0, 0.3 * s), g, verts=6, rot=(0, math.radians(-25), 0), parent=root)
    cylinder(0.05 * s, 0.2 * s, (0.0, 0, 0.55 * s), g, verts=8, parent=root)  # rider
    sphere(0.04 * s, (0.01 * s, 0, 0.7 * s), g, subdiv=1, parent=root)
    cylinder(0.06 * s, 0.025 * s, (0.01 * s, 0, 0.74 * s), g, verts=10, parent=root)
    cylinder(0.012 * s, 0.16 * s, (0.08 * s, 0.04 * s, 0.62 * s), g, verts=5, rot=(0, math.radians(60), 0), parent=root)


def versailles():
    """The baroque royal palace: a long cream-stone centre block and two
    wings around a court of marble chequers, under slate mansards with
    gilded cresting, gilded royal gates, a king on horseback in the
    forecourt, and formal parterres with a fountain on the garden side."""
    m = _emats()
    dirt_patch(HALF, HALF, seed=31)
    rng = random.Random(31)

    # The palace terrace.
    px0, px1, py0, py1 = -1.0, 2.9, -1.3, 2.9
    box((px1 - px0, py1 - py0, 0.16), ((px0 + px1) / 2, (py0 + py1) / 2, 0.08), m["cut_stone"])
    for side, plane, a, b in (("-y", py0, px0, px1), ("-x", px0, py0, py1)):
        masonry(Wall(side, plane), a, b, 0.0, 0.16, m["cut_stone"], block=(0.34, 0.08), seed=31)
    z0 = 0.16
    z1 = z0 + 0.95

    # The centre block (corps de logis) across the back.
    cy0, cy1 = 1.45, 2.75
    hw, hd, i = _palace_block(m, -0.9, 2.8, cy0, cy1, z0, z1, seed=31, bays_y=12, bays_x=4, skip_y=(5, 6))
    _dormers(m, 0.95, (cy0 + cy1) / 2, hw, hd, i, z1, 0.52, "-y", [-1.55, -1.15, -0.75, 0.75, 1.15, 1.55])
    for x in (-0.6, 2.5):
        _chimney(m, x, (cy0 + cy1) / 2, z1 + 0.48)

    # The centre pavilion: taller, a portico of paired columns, a balcony,
    # and a pediment with a gilded clock.
    ax0, ax1, ay0 = 0.4, 1.5, 1.2
    za = z1 + 0.25
    box((ax1 - ax0, cy1 - ay0 - 0.3, za - z0), ((ax0 + ax1) / 2, (ay0 + cy1 - 0.3) / 2, (z0 + za) / 2), tint(m["palace_stone"], 0.95))
    front = Wall("-y", ay0)
    _palace_face(m, front, ax0, ax1, z0, za, 3, seed=33, skip=(1,))
    _door(m, front, 0.95, w=0.24, h=0.4, z0=z0, frame="palace_stone", planks=3, arch=True, step=None)
    _window(m, front, 0.95, z0 + 0.66, w=0.16, h=0.34, frame="gold", shutters=False, lit=True, sill=None, arch=True)
    _columns(m, [0.55, 0.65, 1.25, 1.35], ay0 - 0.12, za - z0 - 0.08, z0=z0, radius=0.035, mat="palace_stone")
    box((ax1 - ax0 + 0.08, 0.24, 0.05), ((ax0 + ax1) / 2, ay0 - 0.06, za - 0.05), m["palace_stone"])
    box((0.5, 0.2, 0.05), (0.95, ay0 - 0.08, z0 + 0.52), m["palace_stone"])  # balcony
    for k in range(9):
        cylinder(0.008, 0.08, (0.72 + 0.0575 * k, ay0 - 0.17, z0 + 0.58), m["gold"], verts=4)
    box((0.5, 0.012, 0.012), (0.95, ay0 - 0.17, z0 + 0.62), m["gold"], bevel=False)
    _pediment(m, Wall("-y", ay0 - 0.2), 0.95, za - 0.02, ax1 - ax0 + 0.05, 0.3, depth=0.1, disc="gold")
    hw2, hd2, i2 = _mansard(m, (ax0 + ax1) / 2, (ay0 + cy1 - 0.3) / 2, ax1 - ax0, cy1 - ay0 - 0.3, za, h=0.6, inset=0.3, seed=34)
    _flag(m, 0.95, (ay0 + cy1 - 0.3) / 2, za + 0.7, pole=0.55, w=0.36, h=0.22)
    for x in (ax0 - 0.02, ax1 + 0.02):  # gilded figures on the pavilion's corners
        sphere(0.04, (x, ay0 - 0.02, za + 0.04), m["gold"], subdiv=1)
        cylinder(0.025, 0.12, (x, ay0 - 0.02, za + 0.12), m["gold"], verts=8)

    # The two wings reaching forward round the court.
    wy0, wy1 = -1.1, cy0
    for wx0, wx1, sd in ((-0.9, 0.15, 41), (1.75, 2.8, 43)):
        hw3, hd3, i3 = _palace_block(m, wx0, wx1, wy0, wy1, z0, z1, seed=sd, bays_y=3, bays_x=8, skip_y=(1,))
        cx = (wx0 + wx1) / 2
        _dormers(m, cx, (wy0 + wy1) / 2, hw3, hd3, i3, z1, 0.52, "-x", [-1.0, -0.5, 0.0, 0.5, 1.0])
        _dormers(m, cx, (wy0 + wy1) / 2, hw3, hd3, i3, z1, 0.52, "-y", [0.0])
        _chimney(m, cx, 0.2, z1 + 0.48)
        end = Wall("-y", wy0)
        _wall_banner(m, end, cx, z1 - 0.1, w=0.2, h=0.5)
        _pediment(m, end, cx, z1 - 0.01, 0.6, 0.16, depth=0.06)
    # The court-side face of the east wing.
    _palace_face(m, Wall("-x", 1.75), wy0, wy1, z0, z1, 8, seed=45)

    # The marble court: black and white chequers before the centre block,
    # cobbles to the gates.
    box((1.6, 2.55, 0.02), (0.95, (wy0 + cy0) / 2 - 0.05, z0 + 0.01), tint(m["cut_stone"], 0.95))
    mb = MeshBuilder("chequers")
    for gx in range(8):
        for gy in range(4):
            mat = m["marble"] if (gx + gy) % 2 == 0 else tint(m["dark_stone"], 0.7)
            mb.box((0.25 + 0.175 * gx, 0.5 + 0.175 * gy, z0 + 0.025), (0.17, 0.17, 0.01), mat)
    mb.finish()
    _path(m, [(0.95, -1.05), (0.95, 0.4)], seed=32, r=0.07, mat="marble", spacing=0.16)

    # The royal gate between the wings: stone piers, gilded railings with
    # spear tips, and a crowned double gate bearing the owner's arms.
    gy = -1.22
    for x in (0.25, 0.7, 1.2, 1.65):
        box((0.12, 0.12, 0.5), (x, gy, z0 + 0.25), m["palace_stone"])
        sphere(0.05, (x, gy, z0 + 0.55), m["gold"], subdiv=1)
    rail = MeshBuilder("railings")
    for a, b in ((0.31, 0.64), (0.76, 1.14), (1.26, 1.59)):
        n = int((b - a) / 0.045)
        tall = 0.6 if a == 0.76 else 0.38
        for k in range(n + 1):
            x = a + (b - a) * k / n
            hgt = tall + (0.08 * math.sin(math.pi * k / n) if a == 0.76 else 0.0)
            rail.box((x, gy, z0 + hgt / 2), (0.014, 0.014, hgt), m["gold"])
            rail.box((x, gy, z0 + hgt + 0.02), (0.025, 0.012, 0.04), m["gold"], rot=(0, math.radians(45), 0))
        for zz in (0.06, tall - 0.05):
            rail.box(((a + b) / 2, gy, z0 + zz), (b - a, 0.016, 0.02), m["gold"])
    rail.finish()
    cylinder(0.08, 0.02, (0.95, gy - 0.02, z0 + 0.56), m["team"], verts=16, rot=(math.radians(90), 0, 0))
    ring(0.085, 0.012, (0.95, gy - 0.03, z0 + 0.56), m["gold"], rot=(math.radians(90), 0, 0), segments=16)
    for k in range(5):  # the crown
        cylinder(0.012, 0.07, (0.89 + 0.03 * k, gy, z0 + 0.71), m["gold"], verts=5, radius_top=0.004)
    box((0.16, 0.03, 0.03), (0.95, gy, z0 + 0.68), m["gold"])

    # The forecourt: cobbles, a king on horseback, clipped trees.
    box((3.9, 1.6, 0.02), (0.95, -2.15, 0.01), m["gravel"])
    box((0.44, 0.44, 0.32), (0.95, -2.15, 0.17), m["marble"])
    box((0.5, 0.5, 0.04), (0.95, -2.15, 0.33), m["cut_stone"])
    _rider(m, 0.95, -2.15, 0.35, s=1.3)
    _path(m, [(0.95, -2.95), (0.95, -2.5)], seed=35, r=0.08, mat="cut_stone")
    for k, x in enumerate((-0.6, 0.0, 1.9, 2.5)):
        _ball_tree(m, x, -2.7, seed=50 + k)
    for k, x in enumerate((-0.2, 2.1)):
        _cone(m, x, -1.6, h=0.42, r=0.1, seed=60 + k)

    # The garden side: parterres of clipped box round a fountain with a
    # gilded figure, cones of yew, and a long basin beyond.
    gx0, gx1 = -2.95, -1.12
    box((gx1 - gx0, 5.9, 0.02), ((gx0 + gx1) / 2, 0.0, 0.01), m["gravel"])
    fy = 0.15
    hedge = MeshBuilder("parterre")
    beds = [(-2.8, -2.12, -2.7, -0.55), (-1.95, -1.27, -2.7, -0.55), (-2.8, -2.12, 0.85, 1.9), (-1.95, -1.27, 0.85, 1.9)]
    for bx0, bx1, by0, by1 in beds:
        hedge.box(((bx0 + bx1) / 2, (by0 + by1) / 2, 0.03), (bx1 - bx0, by1 - by0, 0.02), m["parterre"])
        for (ax, ay), (cx, cy) in (((bx0, by0), (bx1, by0)), ((bx0, by1), (bx1, by1)), ((bx0, by0), (bx0, by1)), ((bx1, by0), (bx1, by1))):
            hedge.box(((ax + cx) / 2, (ay + cy) / 2, 0.06), (abs(cx - ax) + 0.05, abs(cy - ay) + 0.05, 0.08), m["topiary"])
        # Embroidery: a scroll of box in each bed.
        mx, my = (bx0 + bx1) / 2, (by0 + by1) / 2
        rx, ry = (bx1 - bx0) * 0.3, (by1 - by0) * 0.36
        pts = [(mx + rx * math.sin(t * 2), my + ry * math.cos(t), 0.05) for t in [k * math.tau / 32 for k in range(33)]]
        hedge.tube(pts, 0.022, m["topiary"], sides=6)
    hedge.finish()
    rngf = random.Random(37)
    for bx0, bx1, by0, by1 in beds:
        for k in range(10):
            sphere(0.03, (rngf.uniform(bx0 + 0.08, bx1 - 0.08), rngf.uniform(by0 + 0.1, by1 - 0.1), 0.05), rngf.choice((m["red_flower"], m["yellow_flower"])), subdiv=1)
        for x, y in ((bx0, by0), (bx1, by0), (bx0, by1), (bx1, by1)):
            _cone(m, x, y, h=0.36, r=0.08, z=0.02, seed=int(x * 10 + y * 7))
    # The fountain: tiered basins and a gilded figure.
    cylinder(0.5, 0.1, (-2.04, fy, 0.05), m["marble"], verts=32)
    ring(0.5, 0.03, (-2.04, fy, 0.1), m["marble"], segments=32)
    cylinder(0.46, 0.01, (-2.04, fy, 0.095), m["water"], verts=32)
    cylinder(0.22, 0.16, (-2.04, fy, 0.18), m["marble"], verts=20, radius_top=0.16)
    cylinder(0.2, 0.01, (-2.04, fy, 0.265), m["water"], verts=20)
    cylinder(0.05, 0.14, (-2.04, fy, 0.32), m["marble"], verts=10)
    sphere(0.07, (-2.04, fy, 0.42), m["gold"], scale=(1, 1, 1.3), subdiv=2)
    sphere(0.04, (-2.04, fy, 0.53), m["gold"], subdiv=1)
    for k in range(6):  # jets
        a = math.tau * k / 6
        cylinder(0.012, 0.2, (-2.04 + 0.33 * math.cos(a), fy + 0.33 * math.sin(a), 0.2), m["water"], verts=5, radius_top=0.004)
    # The basin at the far end.
    box((1.6, 0.6, 0.06), (-2.04, 2.45, 0.03), m["marble"])
    box((1.5, 0.5, 0.01), (-2.04, 2.45, 0.06), m["water"])
    for k, y in enumerate((-2.85, 2.85)):
        _ball_tree(m, -2.85, y if y < 0 else 2.0, seed=70 + k)
    for k in range(5):
        _cone(m, -1.08, -2.6 + 1.25 * k + (0.4 if k == 2 else 0), h=0.4, r=0.09, seed=80 + k)
    _flag(m, -1.15, -2.85, 0.0, pole=1.0)


def _brick_block(m, x0, x1, y0, y1, z0, z1, seed=0):
    """A red-brick block with stone quoins at its seen corners, a stone
    plinth and a cornice on the -Y and -X faces."""
    box((x1 - x0, y1 - y0, z1 - z0), ((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2), m["obs_brick"])
    for x, y, dx, dy in ((x0, y0, 1, 1), (x1, y0, -1, 1), (x0, y1, 1, -1)):
        quoins(x, y, z0, z1, m["cut_stone"], dx=dx, dy=dy, long=0.2, short=0.11, course=0.12, seed=seed)
    front, left = Wall("-y", y0), Wall("-x", x0)
    for wall, a, b in ((front, x0, x1), (left, y0, y1)):
        wall.box((a + b) / 2, z0 + 0.05, b - a + 0.03, 0.1, 0.03, m["cut_stone"])
        wall.box((a + b) / 2, z1 - 0.03, b - a + 0.06, 0.07, 0.05, m["cut_stone"])
    return front, left


def _onion_dome(m, cx, cy, z, r, slit=None, ribs=16, mat="obs_dome"):
    """A ribbed, slightly bulbous dome; `slit` (azimuth in radians) leaves
    an open shutter slot from the eaves to past the crown, dark inside."""
    mb = MeshBuilder("dome")
    nu, nv = 48, 12
    half = math.radians(9)

    def pt(i, j):
        a = math.tau * i / nu
        t = (math.pi / 2) * j / nv
        rr = r * math.cos(t) * (1.0 + 0.1 * math.sin(t * 2))
        return (cx + rr * math.cos(a), cy + rr * math.sin(a), z + r * 1.08 * math.sin(t))

    def open_at(i):
        if slit is None:
            return False
        a = math.tau * (i + 0.5) / nu
        return abs((a - slit + math.pi) % math.tau - math.pi) < half

    idx = mb._slot(m[mat])
    verts = [[mb.bm.verts.new(pt(i, j)) for j in range(nv + 1)] for i in range(nu)]
    for i in range(nu):
        for j in range(nv):
            if open_at(i) and j >= 0:
                continue
            ii = (i + 1) % nu
            f = mb.bm.faces.new([verts[i][j], verts[ii][j], verts[ii][j + 1], verts[i][j + 1]])
            f.material_index = idx
            f.smooth = True
    mb.finish()
    for k in range(ribs):
        a = math.tau * k / ribs
        if slit is not None and abs((a - slit + math.pi) % math.tau - math.pi) < half + 0.05:
            continue
        pts = []
        for j in range(nv):
            t = (math.pi / 2) * j / nv
            rr = (r + 0.012) * math.cos(t) * (1.0 + 0.1 * math.sin(t * 2))
            pts.append((cx + rr * math.cos(a), cy + rr * math.sin(a), z + (r * 1.08 + 0.012) * math.sin(t)))
        rib = MeshBuilder("rib")
        rib.tube(pts, 0.018, tint(m[mat], 0.8), sides=6)
        rib.finish()
    if slit is not None:
        sphere(r * 0.94, (cx, cy, z), m["obs_dark"], scale=(1, 1, 1.05), subdiv=3)
        for s in (-1, 1):  # the shutter frames along the slot
            a = slit + s * half
            pts = []
            for j in range(nv + 1):
                t = (math.pi / 2) * j / nv
                rr = (r + 0.02) * math.cos(t) * (1.0 + 0.1 * math.sin(t * 2))
                pts.append((cx + rr * math.cos(a), cy + rr * math.sin(a), z + (r * 1.08 + 0.02) * math.sin(t)))
            fr = MeshBuilder("shutter")
            fr.tube(pts, 0.03, m["obs_white"], sides=6)
            fr.finish()
    ring(r, 0.03, (cx, cy, z), m["cut_stone"], segments=40)


def _small_dome(m, x, y, z, r, mat="obs_dome"):
    """A little lead dome with a ball finial."""
    sphere(r, (x, y, z), m[mat], scale=(1, 1, 0.85), subdiv=3)
    ring(r, 0.02, (x, y, z), m["cut_stone"], segments=24)
    cylinder(0.015, 0.14, (x, y, z + r * 0.85 + 0.05), m["gold"], verts=6)
    sphere(0.03, (x, y, z + r * 0.85 + 0.13), m["gold"], subdiv=1)


def _oak(m, x, y, s=1.0, seed=0):
    """A broad, round English oak."""
    cylinder(0.06 * s, 0.5 * s, (x, y, 0.25 * s), m["bark"], verts=8, radius_top=0.045 * s)
    rng = random.Random(seed)
    for k in range(4):
        c = sphere(0.3 * s * rng.uniform(0.8, 1.1), (x + rng.uniform(-0.18, 0.18) * s, y + rng.uniform(-0.18, 0.18) * s, (0.72 + rng.uniform(-0.05, 0.12)) * s), m["leaf"], scale=(1, 1, 0.8), subdiv=2)
        lumpy(c, strength=0.04 * s, size=0.1 * s, seed=seed + k)


def _armillary(m, x, y, z, r=0.16):
    """An armillary sphere of brass rings on a stone pillar."""
    cylinder(0.06, z, (x, y, z / 2), m["cut_stone"], verts=10)
    box((0.18, 0.18, 0.04), (x, y, 0.02), m["cut_stone"])
    c = (x, y, z + r)
    for rot in ((0, 0, 0), (math.radians(90), 0, 0), (math.radians(90), 0, math.radians(90)), (math.radians(66), 0, math.radians(45))):
        ring(r, 0.012, c, m["obs_brass"], rot=rot, segments=24)
    cylinder(0.008, r * 2.4, c, m["obs_brass"], verts=4, rot=(math.radians(38), 0, math.radians(45)))
    sphere(0.03, c, m["obs_brass"], subdiv=1)


def royal_observatory():
    """A brick observatory on its hill: a quoined hall with an octagon room
    between two cupola turrets, one carrying the red time ball; a great
    ribbed telescope dome with its shutter open and a long refractor
    poking out; a small domed pavilion; the meridian building, its brass
    line running out across the courtyard; an armillary sphere, a gate
    clock and oaks."""
    m = _emats()
    dirt_patch(HALF, HALF, seed=57)

    # The hilltop terrace: brick retaining walls, lawn, a gravel court.
    zt = 0.3
    box((5.5, 5.5, zt), (0.05, 0.05, zt / 2), m["obs_brick"])
    for side in ("-x", "-y"):
        masonry(Wall(side, -2.7), -2.7, 2.8, 0.0, zt, m["obs_brick"], block=(0.24, 0.075), proud=0.008, seed=57, shade=0.08)
        Wall(side, -2.7).box(0.05, zt - 0.02, 5.56, 0.05, 0.05, m["cut_stone"])
    box((5.4, 5.4, 0.02), (0.05, 0.05, zt + 0.01), m["grass"])
    box((3.4, 2.1, 0.02), (0.15, -1.45, zt + 0.02), m["gravel"])
    # Steps up the front.
    for k in range(3):
        box((0.9, 0.15 * (3 - k), 0.1), (1.0, -2.7 - 0.075 * (3 - k) + 0.075 * 0 + 0.0, 0.05 + 0.1 * k), m["cut_stone"])

    # Flamsteed House: the brick hall across the back left.
    hx0, hx1, hy0, hy1 = -2.4, 0.2, 0.75, 2.3
    z0, z1 = zt, zt + 1.15
    front, left = _brick_block(m, hx0, hx1, hy0, hy1, z0, z1, seed=58)
    for u in (-2.0, -1.55, -0.65, -0.2):
        _window(m, front, u, z0 + 0.35, w=0.16, h=0.3, frame="cut_stone", shutters=False, lit=u < -1.0, arch=False)
        _window(m, front, u, z0 + 0.82, w=0.16, h=0.34, frame="cut_stone", shutters=False, lit=u > -1.0, arch=True)
    for u in (1.1, 1.55, 2.0):
        _window(m, left, u, z0 + 0.35, w=0.16, h=0.3, frame="cut_stone", shutters=False, arch=False)
        _window(m, left, u, z0 + 0.82, w=0.16, h=0.34, frame="cut_stone", shutters=False, lit=u > 1.4, arch=True)
    _door(m, front, -1.1, w=0.3, h=0.55, z0=z0, frame="cut_stone", planks=3, arch=True, step=None)
    _pediment(m, front, -1.1, z0 + 0.6, 0.48, 0.14, depth=0.06, mat="cut_stone")
    _window(m, front, -1.1, z0 + 0.88, w=0.16, h=0.3, frame="cut_stone", shutters=False, lit=True, arch=True)
    for u in (-1.78, -0.42):
        _wall_banner(m, front, u, z1 - 0.1, w=0.18, h=0.5)
    # A low parapet round the roof.
    box((hx1 - hx0, hy1 - hy0, 0.1), ((hx0 + hx1) / 2, (hy0 + hy1) / 2, z1 + 0.05), tint(m["lead"], 0.7))
    for wall, a, b in ((Wall("-y", hy0), hx0, hx1), (Wall("-x", hx0), hy0, hy1)):
        wall.box((a + b) / 2, z1 + 0.09, b - a, 0.18, 0.06, m["obs_brick"])
        wall.box((a + b) / 2, z1 + 0.19, b - a + 0.03, 0.03, 0.08, m["cut_stone"])
    # The octagon room on top, with tall windows and a lead roof.
    ox, oy, orad = -1.1, 1.6, 0.55
    zo = z1 + 0.1
    cylinder(orad, 0.62, (ox, oy, zo + 0.31), m["obs_brick"], verts=8, smooth=False, rot=(0, 0, math.pi / 8))
    for k in range(8):
        a = math.tau * k / 8
        if math.cos(a) > 0.4 and math.sin(a) > 0.4:
            continue
        rr = orad * math.cos(math.pi / 8)
        box((0.03, 0.17, 0.36), (ox + rr * math.cos(a), oy + rr * math.sin(a), zo + 0.3), m["glass"], rot=(0, 0, a), bevel=False)
        box((0.04, 0.22, 0.03), (ox + (rr + 0.01) * math.cos(a), oy + (rr + 0.01) * math.sin(a), zo + 0.5), m["cut_stone"], rot=(0, 0, a))
        cr = orad / math.cos(math.pi / 8)
        b = a + math.pi / 8
        cylinder(0.025, 0.62, (ox + cr * math.cos(b), oy + cr * math.sin(b), zo + 0.31), m["cut_stone"], verts=6)
    cylinder(orad + 0.06, 0.06, (ox, oy, zo + 0.65), m["cut_stone"], verts=8, rot=(0, 0, math.pi / 8))
    cylinder(orad + 0.02, 0.28, (ox, oy, zo + 0.82), m["lead"], verts=8, radius_top=0.12, rot=(0, 0, math.pi / 8))
    _flag(m, ox, oy, zo + 0.94, pole=0.6, w=0.38, h=0.24)
    # Two square turrets with cupolas; the right one carries the time ball.
    for tx, ball in ((-2.05, False), (-0.15, True)):
        ty = 1.1
        box((0.42, 0.42, 0.55), (tx, ty, z1 + 0.27), m["obs_brick"])
        for wall, u in ((Wall("-y", ty - 0.21), tx), (Wall("-x", tx - 0.21), ty)):
            _window(m, wall, u, z1 + 0.3, w=0.1, h=0.2, frame="cut_stone", shutters=False, arch=True, sill=None, mullion=False)
        box((0.48, 0.48, 0.05), (tx, ty, z1 + 0.57), m["cut_stone"])
        _small_dome(m, tx, ty, z1 + 0.6, 0.2, mat="lead")
        if ball:
            cylinder(0.022, 1.0, (tx, ty, z1 + 1.2), m["obs_white"], verts=8)
            box((0.32, 0.02, 0.02), (tx, ty, z1 + 1.55), m["obs_white"], rot=(0, 0, math.radians(45)))
            sphere(0.13, (tx, ty, z1 + 1.38), m["obs_ball"], subdiv=3)
            ring(0.13, 0.01, (tx, ty, z1 + 1.38), tint(m["obs_ball"], 0.7), segments=20)
            sphere(0.035, (tx, ty, z1 + 1.72), m["gold"], subdiv=1)

    # The great equatorial dome: a brick drum, the ribbed dome, its
    # shutter open toward the viewer, the refractor reaching out.
    dx, dy, dr = 1.45, 1.35, 1.0
    zd = zt + 1.6
    cylinder(dr + 0.05, zd - zt, (dx, dy, (zt + zd) / 2), m["obs_brick"], verts=40)
    for zz in (zt + 0.05, zd - 0.05):
        cylinder(dr + 0.09, 0.1, (dx, dy, zz), m["cut_stone"], verts=40)
    for k in range(12):
        a = math.tau * k / 12 + 0.12
        if math.cos(a) > 0.3 and math.sin(a) > 0.3:
            continue
        p = (dx + (dr + 0.06) * math.cos(a), dy + (dr + 0.06) * math.sin(a))
        box((0.04, 0.15, 0.34), (p[0], p[1], zt + 1.0), m["glass"], rot=(0, 0, a), bevel=False)
        box((0.05, 0.22, 0.04), (p[0], p[1], zt + 1.19), m["cut_stone"], rot=(0, 0, a))
        box((0.05, 0.12, 0.2), (p[0], p[1], zt + 0.45), m["glass"], rot=(0, 0, a), bevel=False)
        q = (dx + (dr + 0.07) * math.cos(a + math.pi / 12), dy + (dr + 0.07) * math.sin(a + math.pi / 12))
        box((0.06, 0.1, zd - zt - 0.2), (q[0], q[1], (zt + zd) / 2), m["cut_stone"], rot=(0, 0, a))
    slit = math.radians(272)
    _onion_dome(m, dx, dy, zd, dr, slit=slit)
    cylinder(0.03, 0.2, (dx, dy, zd + dr * 1.08 + 0.08), m["gold"], verts=6)
    sphere(0.05, (dx, dy, zd + dr * 1.08 + 0.2), m["gold"], subdiv=1)
    el = math.radians(28)
    d = (math.cos(slit) * math.cos(el), math.sin(slit) * math.cos(el), math.sin(el))
    c0 = (dx - d[0] * 0.5, dy - d[1] * 0.5, zd + 0.15 - d[2] * 0.5)
    length = 2.25
    mid = tuple(c0[k] + d[k] * length / 2 for k in range(3))
    rot = (0, math.pi / 2 - el, slit)
    cylinder(0.1, length, mid, m["obs_white"], verts=16, radius_top=0.075, rot=rot)
    for t in (0.55, 0.8, 0.98):
        p = tuple(c0[k] + d[k] * length * t for k in range(3))
        cylinder(0.108 - 0.028 * t, 0.06, p, m["obs_brass"], verts=16, rot=rot)
    p = tuple(c0[k] + d[k] * length for k in range(3))
    cylinder(0.07, 0.02, p, m["glass"], verts=16, rot=rot)

    # The meridian building: a long low brick range in front of the dome,
    # with a slate roof split by the open transit slot.
    mx0, mx1, my0, my1 = 0.45, 2.75, -0.55, 0.2
    mz1 = zt + 0.72
    mfront, mleft = _brick_block(m, mx0, mx1, my0, my1, zt, mz1, seed=59)
    for u in (0.75, 1.3, 2.05, 2.5):
        _window(m, mfront, u, zt + 0.38, w=0.16, h=0.32, frame="cut_stone", shutters=False, arch=True, lit=u > 2.0)
    _door(m, mfront, 1.68, w=0.26, h=0.48, z0=zt, frame="cut_stone", planks=3, arch=True, step=None)
    _window(m, mleft, (my0 + my1) / 2, zt + 0.38, w=0.16, h=0.32, frame="cut_stone", shutters=False, arch=True)
    from kit import tiled_gable

    for a, b in ((mx0, 1.6), (1.76, mx1)):
        tiled_gable(b - a, my1 - my0, 0.32, ((a + b) / 2, (my0 + my1) / 2, mz1), m["slate"], style="slate", overhang=0.06, end_mat=m["obs_brick"], trim=m["cut_stone"], seed=60)
    box((0.16, my1 - my0 + 0.12, 0.02), (1.68, (my0 + my1) / 2, mz1 + 0.01), m["obs_dark"])
    _small_dome(m, 0.85, (my0 + my1) / 2, mz1 + 0.34, 0.16)

    # The meridian line: a brass strip from the slot across the court and
    # down to the front edge, with stone markers.
    box((0.05, 2.15, 0.012), (1.68, my0 - 1.08, zt + 0.032), m["obs_brass"], bevel=False)
    box((0.2, 2.15, 0.008), (1.68, my0 - 1.08, zt + 0.028), m["marble"], bevel=False)
    for k in range(5):
        box((0.12, 0.05, 0.03), (1.68, my0 - 0.2 - 0.45 * k, zt + 0.04), m["obs_brass"])
    cylinder(0.05, 0.3, (1.68, -2.62, zt + 0.15), m["cut_stone"], verts=8)

    # The small domed pavilion at the front left.
    px, py = -1.8, -1.05
    cylinder(0.45, 0.6, (px, py, zt + 0.3), m["obs_brick"], verts=8, smooth=False, rot=(0, 0, math.pi / 8))
    cylinder(0.5, 0.06, (px, py, zt + 0.62), m["cut_stone"], verts=8, rot=(0, 0, math.pi / 8))
    for k in (4, 5, 6):
        a = math.tau * k / 8
        rr = 0.45 * math.cos(math.pi / 8)
        box((0.03, 0.14, 0.26), (px + rr * math.cos(a), py + rr * math.sin(a), zt + 0.32), m["glass"], rot=(0, 0, a), bevel=False)
    _onion_dome(m, px, py, zt + 0.65, 0.42, slit=math.radians(250), ribs=12)
    sphere(0.035, (px, py, zt + 0.65 + 0.42 * 1.08 + 0.04), m["gold"], subdiv=1)

    # The court: an armillary sphere, a gate clock, a path, oaks.
    _armillary(m, 0.0, -1.55, zt + 0.42)
    for x0, x1, y in ((-1.4, 0.3, -2.62), (-1.4, 0.3, -0.42)):
        box((x1 - x0, 0.14, 0.14), ((x0 + x1) / 2, y, zt + 0.08), m["hedge"])
    for k, x in enumerate((-1.2, -0.75, -0.3, 0.15)):
        sphere(0.035, (x, -2.62, zt + 0.17), m["red_flower"] if k % 2 else m["yellow_flower"], subdiv=1)
    for x in (-0.6, 0.6):  # benches
        box((0.34, 0.1, 0.03), (x, -2.4, zt + 0.13), m["wood"])
        for dx in (-0.13, 0.13):
            box((0.03, 0.08, 0.12), (x + dx, -2.4, zt + 0.06), m["iron"])
    box((0.3, 0.16, 0.7), (2.45, -2.45, zt + 0.35), m["obs_brick"])
    box((0.34, 0.2, 0.04), (2.45, -2.45, zt + 0.72), m["cut_stone"])
    cylinder(0.12, 0.03, (2.45, -2.54, zt + 0.5), m["obs_white"], verts=20, rot=(math.radians(90), 0, 0))
    ring(0.12, 0.015, (2.45, -2.55, zt + 0.5), m["obs_brass"], rot=(math.radians(90), 0, 0), segments=20)
    box((0.012, 0.01, 0.09), (2.45, -2.565, zt + 0.53), m["iron"], bevel=False)
    box((0.07, 0.01, 0.012), (2.48, -2.565, zt + 0.5), m["iron"], bevel=False)
    _path(m, [(1.0, -2.55), (1.2, -2.0), (-0.6, -0.8), (-1.1, 0.5)], seed=61, r=0.08, mat="cut_stone")
    for obj_xy, sd in (((-2.45, -2.35), 62), ((-2.45, 0.2), 63), ((2.5, -1.15), 64)):
        _lifted(zt, lambda xy=obj_xy, sd=sd: _oak(m, xy[0], xy[1], s=0.85, seed=sd))


# name -> (builder, height of its top in tiles, (portrait look-at height,
# portrait size)). render_all.py registers these.
WONDERS = {
    "royal_observatory": (royal_observatory, 3.3, (1.3, 7.8)),
    "versailles": (versailles, 2.7, (0.7, 7.8)),
}
