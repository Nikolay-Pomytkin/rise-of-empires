"""Industrial European covered market hall of cast iron and glass."""

import math
import random

from mathutils import Vector

import industrial as ind
import models as mdl
from kit import (
    MeshBuilder,
    Wall,
    box,
    cylinder,
    paint,
    ring,
    sphere,
    tiled_gable,
    tint,
    variants,
)

# Portrait framing where the looks stand taller than the plain buildings:
# look-at target and framed size (render_all.PORTRAITS).
PORTRAIT_FRAMING = {
    "market": ((0.1, 0.0, 1.0), 4.3),
}


# Pieces -----------------------------------------------------------------------


def _lettering(m, wall, u, z, width, h=0.035, out=0.0, seed=0):
    """Gilt letters across a frieze: a row of small blocks in words."""
    rng = random.Random(seed)
    mb = MeshBuilder("letters")
    p = u - width / 2
    while p < u + width / 2 - 0.02:
        if rng.random() < 0.16:
            p += 0.03  # a space between words
            continue
        lw = rng.uniform(0.014, 0.024)
        wall.mbox(mb, p + lw / 2, z, lw, h, 0.008, m["gold"], out=out)
        p += lw + 0.011
    mb.finish()


# Market -----------------------------------------------------------------------


def _bar(mb, a, b, up, w, h, mat):
    """A flat iron bar from a to b, `w` wide, standing `h` toward `up`."""
    a, b, up = Vector(a), Vector(b), Vector(up)
    side = (b - a).cross(up).normalized() * (w / 2)
    pts = [a - side, a + side, b + side, b - side]
    mb.hexa(pts + [p + up * h for p in pts], mat)


def _glass_slope(m, e0, e1, r0, r1, bar=0.105, purlins=(0.34, 0.67)):
    """One slope of a glazed roof, from its eave e0 -> e1 up to its ridge
    r0 -> r1: panes on glazing bars, purlins across them, a gutter along
    the eave. The panes cast no shadow, so the sun comes through them and
    only the ironwork stripes the floor."""
    e0, e1, r0, r1 = (Vector(p) for p in (e0, e1, r0, r1))
    up = (e1 - e0).cross(r0 - e0).normalized()
    if up.z < 0:
        up = -up
    t = 0.012
    n = max(2, round((e1 - e0).length / bar))
    # Pane by pane, each catching the sky a little differently.
    rng = random.Random(round(e0.x * 100) + round(e0.y * 10))
    panes = variants(m["roof_glass"], 0.05)
    rows = (0.0, *purlins, 1.0)
    mb = MeshBuilder("glass")
    for k in range(n):
        a0, a1 = e0 + (e1 - e0) * (k / n), e0 + (e1 - e0) * ((k + 1) / n)
        b0, b1 = r0 + (r1 - r0) * (k / n), r0 + (r1 - r0) * ((k + 1) / n)
        for v0, v1 in zip(rows, rows[1:]):
            pts = [a0 + (b0 - a0) * v0, a1 + (b1 - a1) * v0, a1 + (b1 - a1) * v1, a0 + (b0 - a0) * v1]
            mb.hexa(pts + [p + up * t for p in pts], rng.choice(panes))
    glass = mb.finish()
    glass.visible_shadow = False
    iron = MeshBuilder("glazing")
    for k in range(n + 1):
        s = k / n
        _bar(iron, e0 + (e1 - e0) * s + up * t, r0 + (r1 - r0) * s + up * t, up, 0.009 if 0 < k < n else 0.02, 0.012, m["cast_iron"])
    for v in purlins:
        _bar(iron, e0 + (r0 - e0) * v + up * t, e1 + (r1 - e1) * v + up * t, up, 0.012, 0.016, m["cast_iron"])
    _bar(iron, e0 + up * t, e1 + up * t, up, 0.03, 0.012, m["cast_iron"])
    out = Vector((e0.x - r0.x, e0.y - r0.y, 0.0)).normalized()
    iron.tube([e0 + out * 0.015 - up * 0.01, e1 + out * 0.015 - up * 0.01], 0.022, m["cast_iron"], sides=8)
    iron.finish()
    return glass


def _iron_column(m, x, y, h):
    """A cast-iron column on a stone block: a moulded base, a slender shaft
    with a collar, and a flared capital under a square abacus."""
    iron = m["cast_iron"]
    box((0.1, 0.1, 0.07), (x, y, 0.035), m["dressing"])
    cylinder(0.042, 0.05, (x, y, 0.095), iron, verts=12, radius_top=0.032)
    ring(0.034, 0.008, (x, y, 0.125), iron, segments=12)
    cylinder(0.024, h - 0.2, (x, y, 0.12 + (h - 0.2) / 2), iron, verts=10, radius_top=0.021)
    ring(0.026, 0.007, (x, y, 0.42), iron, segments=12)
    cylinder(0.022, 0.06, (x, y, h - 0.06), iron, verts=12, radius_top=0.045)
    box((0.1, 0.1, 0.025), (x, y, h - 0.0125), iron)


def _iron_arch(m, wall, u, half, z_beam, drop=0.17, rise=0.11):
    """A segmental cast-iron arch between two columns under the eaves
    beam, with rings in its spandrels."""
    zs = z_beam - drop
    r = (half * half + rise * rise) / (2 * rise)
    zc = zs + rise - r
    a0 = math.atan2(zs - zc, half)
    pts = []
    for k in range(13):
        a = a0 + (math.pi - 2 * a0) * k / 12
        pts.append(wall.pt(u + r * math.cos(a), zc + r * math.sin(a), 0.0))
    mb = MeshBuilder("iron_arch")
    mb.tube(pts, 0.011, m["cast_iron"], sides=6)
    for s in (-1, 1):
        mb.tube([wall.pt(u + s * half, zs, 0.0), wall.pt(u + s * half, z_beam, 0.0)], 0.011, m["cast_iron"], sides=6)
    mb.finish()
    rot = mdl._disc_rot(wall)
    for s in (-1, 1):
        ring(0.028, 0.006, wall.pt(u + s * (half - 0.045), z_beam - 0.05, 0.0), m["cast_iron"], rot=rot, segments=12)
    if half > 0.3:
        ring(0.022, 0.005, wall.pt(u, z_beam - 0.035, 0.0), m["cast_iron"], rot=rot, segments=12)


def _valance(m, a, b, z, depth=0.05, drop=0.032, step=0.055):
    """A fretted board along an eave in the team colour, its lower edge
    cut into points."""
    a, b = Vector(a), Vector(b)
    along = b - a
    ln = along.length
    d = along.normalized()
    n = Vector((-d.y, d.x, 0.0)) * 0.012
    mb = MeshBuilder("valance")
    top = [a + Vector((0, 0, z)), b + Vector((0, 0, z))]
    lo = [p - Vector((0, 0, depth)) for p in top]
    pts = [top[0], top[1], lo[1], lo[0]]
    mb.hexa(pts + [p + n for p in pts], m["team"])
    k = max(1, int(ln / step))
    for i in range(k):
        p0 = a + along * (i / k) + Vector((0, 0, z - depth))
        p1 = a + along * ((i + 1) / k) + Vector((0, 0, z - depth))
        tip = (p0 + p1) / 2 - Vector((0, 0, drop))
        tri = [p0, p1, tip, tip + d * 0.001]
        mb.hexa(tri + [p + n for p in tri], m["team"])
    mb.finish()


def _clock_turret(m, x, y, z0, z1):
    """A clock turret astride the ridge: a louvred stage, a stone clock
    stage with faces on every side, a cornice, a copper ogee dome and the
    flag."""
    iron = m["cast_iron"]
    w = 0.3
    box((w, w, z1 - z0), (x, y, (z0 + z1) / 2), m["window"])
    for wall, u in ((Wall("-y", y - w / 2), x), (Wall("-x", x - w / 2), y), (Wall("+y", y + w / 2), x), (Wall("+x", x + w / 2), y)):
        for s in (-1, 1):
            wall.box(u + s * (w / 2 - 0.015), (z0 + z1) / 2, 0.03, z1 - z0, 0.03, iron)
        for k in range(4):
            wall.box(u, z1 - 0.06 - k * 0.045, w - 0.04, 0.012, 0.035, m["frame"], tilt=0.0, bevel=False)
    box((w + 0.05, w + 0.05, 0.03), (x, y, z1 + 0.015), iron)
    zc = z1 + 0.03
    hc = 0.28
    box((w - 0.02, w - 0.02, hc), (x, y, zc + hc / 2), m["dressing"])
    for wall, u in ((Wall("-y", y - w / 2 + 0.01), x), (Wall("-x", x - w / 2 + 0.01), y), (Wall("+y", y + w / 2 - 0.01), x), (Wall("+x", x + w / 2 - 0.01), y)):
        ind.clock_face(m, wall, u, zc + hc / 2, r=0.1)
    for dx in (-1, 1):
        for dy in (-1, 1):
            cylinder(0.016, hc, (x + dx * (w / 2 - 0.01), y + dy * (w / 2 - 0.01), zc + hc / 2), iron, verts=8)
    box((w + 0.06, w + 0.06, 0.035), (x, y, zc + hc + 0.0175), iron)
    zd = zc + hc + 0.035
    cylinder(0.15, 0.04, (x, y, zd + 0.02), m["verdigris"], verts=16)
    sphere(0.135, (x, y, zd + 0.04), m["verdigris"], scale=(1, 1, 1.15), subdiv=3)
    cylinder(0.045, 0.11, (x, y, zd + 0.2), m["verdigris"], verts=12, radius_top=0.012)
    sphere(0.022, (x, y, zd + 0.265), m["gold"], subdiv=2)
    mdl._flag(m, x, y, zd + 0.275, pole=0.34, w=0.32, h=0.19)


def _barrow(m, g, x, y, rot=0.0, seed=0):
    """A costermonger's barrow heaped with fruit and vegetables."""
    root = mdl._cart(m, x, y, rot=rot, load=None, seed=seed)
    for k, (dx, dy, fill) in enumerate(((-0.1, -0.06, g["apple"]), (0.1, -0.06, m["cabbage"]), (-0.1, 0.07, g["onion"]), (0.1, 0.07, g["pear"]))):
        mdl._heap(m, dx, dy, 0.19, fill, r=0.085, parent=root, seed=seed + k, tray="basket", n=3)
    return root


def market():
    """A covered market hall of cast iron and glass: a pitched glass roof
    on slender iron columns and segmental arches, brick piers at the
    corners, a louvred vent along the ridge and a clock turret over the
    front gable, which is glazed above a wide entrance and two glazed
    screens. Team valances fringe the eaves. Stalls under team awnings
    stand inside and out, heaped with produce, fish, cheese and bread;
    sacks, crates, barrels and a costermonger's barrow round the doors."""
    m = ind.mats()
    m["roof_glass"] = paint("indciv_roof_glass", (0.58, 0.68, 0.71), (0.42, 0.52, 0.56), scale=4, roughness=0.14)
    g = mdl._market_mats()
    mdl.dirt_patch(1.5, 1.5, seed=83, mat=m["paving"])
    x0, x1, y0, y1 = -0.62, 1.12, -0.92, 1.3
    hx = (x0 + x1) / 2
    eh, er = 0.98, 1.05  # top of the columns, foot of the roof at the walls
    k = 0.62
    rz = er + (hx - x0) * k  # the ridge
    ov, ovy = 0.1, 0.08

    # The floor, the corner piers and the columns.
    box((x1 - x0 + 0.06, y1 - y0 + 0.06, 0.03), (hx, (y0 + y1) / 2, 0.015), tint(m["paving"], 0.82))
    for px, py in ((x0, y0), (x1, y0), (x0, y1), (x1, y1)):
        pw = 0.16
        box((pw, pw, 1.12), (px, py, 0.56), tint(m["brick"], 0.75))
        for wall, a in ((Wall("-y", py - pw / 2), px), (Wall("-x", px - pw / 2), py)):
            ind.brickwork(m, wall, a - pw / 2, a + pw / 2, 0.1, 1.08, seed=int(10 * (px + py)) + 90)
            for z in (0.4, 0.75):
                wall.box(a, z, pw + 0.02, 0.04, 0.02, m["dressing"])
        box((pw + 0.04, pw + 0.04, 0.1), (px, py, 0.05), m["dressing"])
        box((pw + 0.05, pw + 0.05, 0.05), (px, py, 1.12), m["dressing"])
        box((0.08, 0.08, 0.06), (px, py, 1.175), m["dressing"])
        sphere(0.05, (px, py, 1.25), m["dressing"], subdiv=2)
    bays = 5
    ys = [y0 + (y1 - y0) * i / bays for i in range(bays + 1)]
    for py in ys[1:-1]:
        for px in (x0, x1):
            _iron_column(m, px, py, eh)
    fx = (hx - 0.38, hx + 0.38)
    for px in fx:
        for py in (y0, y1):
            _iron_column(m, px, py, eh)
    # Eaves beams round the top, and iron arches in every bay.
    zb = eh + 0.035
    for py in (y0, y1):
        box((x1 - x0, 0.05, 0.07), (hx, py, zb), m["cast_iron"])
    for px in (x0, x1):
        box((0.05, y1 - y0, 0.07), (px, (y0 + y1) / 2, zb), m["cast_iron"])
    for px in (x0, x1):
        wall = Wall("-x", px)
        for a, b in zip(ys, ys[1:]):
            a, b = a + (0.08 if a == y0 else 0.0), b - (0.08 if b == y1 else 0.0)
            _iron_arch(m, wall, (a + b) / 2, (b - a) / 2 - 0.02, eh)
    edges = [x0 + 0.08, fx[0], fx[1], x1 - 0.08]
    for py in (y0, y1):
        wall = Wall("-y", py)
        for a, b in zip(edges, edges[1:]):
            _iron_arch(m, wall, (a + b) / 2, (b - a) / 2 - 0.02, eh, rise=0.14 if b - a > 0.6 else 0.1)
    # Tie rods across the hall at every column, and two hanging lamps.
    for py in ys[1:-1]:
        cylinder(0.008, x1 - x0, (hx, py, eh + 0.02), m["cast_iron"], verts=6, rot=(0, math.pi / 2, 0))
        cylinder(0.006, rz - eh - 0.05, (hx, py, (eh + rz) / 2), m["cast_iron"], verts=6)
    for py in (ys[1], ys[3]):
        cylinder(0.004, 0.3, (hx, py, eh - 0.13), m["cast_iron"], verts=4)
        box((0.07, 0.07, 0.09), (hx, py, eh - 0.32), m["lit"], bevel=False)
        cylinder(0.06, 0.04, (hx, py, eh - 0.26), m["cast_iron"], verts=8, radius_top=0.01)

    # The front: glazed screens either side of the entrance, a name board.
    front = Wall("-y", y0)
    for a, b in ((edges[0], edges[1]), (edges[2], edges[3])):
        u, w = (a + b) / 2, b - a - 0.04
        front.box(u, 0.18, w, 0.3, 0.03, m["frame"], out=-0.015)
        front.box(u, 0.35, w + 0.02, 0.03, 0.05, m["cast_iron"], out=-0.02)
        front.box(u, 0.58, w, 0.44, 0.015, m["glass"], out=-0.008, bevel=False)
        for kk in range(1, 4):
            front.box(a + 0.02 + w * kk / 4, 0.58, 0.012, 0.44, 0.02, m["cast_iron"], out=-0.01, bevel=False)
        front.box(u, 0.58, w, 0.012, 0.02, m["cast_iron"], out=-0.01, bevel=False)

    # The roof: two glazed slopes, the gables glazed with radiating bars
    # under team bargeboards, valances along the eaves.
    ya, yb = y0 - ovy, y1 + ovy
    ez = er - ov * k
    for s in (-1, 1):
        xe = hx + s * (hx - x0 + ov)
        _glass_slope(m, (xe, ya, ez), (xe, yb, ez), (hx, ya, rz), (hx, yb, rz))
        _valance(m, (xe + s * 0.008, ya, 0.0), (xe + s * 0.008, yb, 0.0), ez + 0.005)
    for py, sgn in ((y0, -1), (y1, 1)):
        mb = MeshBuilder("gable_glass")
        tri = [(x0 + 0.08, py, er), (x1 - 0.08, py, er), (hx + 0.002, py, rz - 0.01), (hx - 0.002, py, rz - 0.01)]
        mb.hexa(tri + [(p[0], p[1] + 0.012, p[2]) for p in tri], m["roof_glass"])
        mb.finish().visible_shadow = False
        gw = Wall("-y" if sgn < 0 else "+y", py)
        bars = MeshBuilder("gable_bars")
        hub = Vector((hx, py + (0.012 if sgn > 0 else 0.0), er))
        for kk in range(1, 10):
            a = math.pi * kk / 10
            dx, dz = math.cos(a), math.sin(a)
            # Where the ray from the hub meets the gable's sloping edge.
            t = (rz - er) / (dz + k * abs(dx)) - 0.01
            _bar(bars, hub, hub + Vector((dx * t, 0, dz * t)), (0, sgn * 1.0, 0), 0.01, 0.012, m["cast_iron"])
        for sl in (-1, 1):
            _bar(bars, (hx + sl * (hx - x0), py, er), (hx, py, rz), (0, sgn * 1.0, 0), 0.03, 0.02, m["cast_iron"])
        bars.finish()
        mdl._arch(gw, hx, er + 0.02, 0.3, 0.33, 0.03, m["cast_iron"], out=0.004)
        mdl._arch(gw, hx, er + 0.02, 0.12, 0.14, 0.03, m["cast_iron"], out=0.004)
        # Team bargeboards under the roof's edge.
        for sl in (-1, 1):
            xe = hx + sl * (hx - x0 + ov)
            p0, p1 = Vector((xe, py + sgn * (ovy - 0.004), ez - 0.002)), Vector((hx, py + sgn * (ovy - 0.004), rz - 0.002))
            down = Vector((0, 0, -0.06))
            pts = [p0, p1, p1 + down, p0 + down]
            bb = MeshBuilder("bargeboard")
            bb.hexa(pts + [p + Vector((0, -sgn * 0.016, 0)) for p in pts], m["team"])
            bb.finish()
        sphere(0.025, (hx, py + sgn * ovy, rz + 0.03), m["gold"], subdiv=2)
    nb = Wall("-y", y0 - 0.025)
    nb.box(hx, zb, 0.6, 0.1, 0.02, m["team"])
    nb.box(hx, zb, 0.64, 0.12, 0.012, m["cast_iron"], out=-0.004)
    _lettering(m, nb, hx, zb, 0.46, h=0.05, out=0.02, seed=83)

    # The ridge: a louvred vent under a slate cap, and the clock turret.
    vy0, vy1 = y0 + 0.52, y1 - 0.15
    vz0, vz1 = rz - 0.15 * k, rz + 0.1
    for s in (-1, 1):
        box((0.02, vy1 - vy0, vz1 - vz0 + 0.04), (hx + s * 0.14, (vy0 + vy1) / 2, (vz0 + vz1) / 2), m["window"])
        for kk in range(3):
            box((0.05, vy1 - vy0, 0.012), (hx + s * 0.155, (vy0 + vy1) / 2, vz0 + 0.04 + kk * 0.05), m["frame"], rot=(0, s * 0.5, 0), bevel=False)
        for vy in [vy0 + (vy1 - vy0) * i / 5 for i in range(6)]:
            box((0.03, 0.025, vz1 - vz0 + 0.04), (hx + s * 0.155, vy, (vz0 + vz1) / 2), m["cast_iron"])
    v_root = mdl._root(hx, (vy0 + vy1) / 2, vz1 + 0.02, math.radians(90))
    tiled_gable(vy1 - vy0, 0.3, 0.1, (0, 0, 0), m["slate"], style="slate", overhang=0.04, thickness=0.025, end_mat=m["cast_iron"], seed=84, parent=v_root)
    _clock_turret(m, hx, y0 + 0.28, rz - 0.12, rz + 0.13)

    # Stalls under the roof, and outside along the side and the front.
    inside = (
        (-0.3, -0.5, ("fish", "lemon", "fish"), "barrels"),
        (-0.3, 0.2, ("cheese", "bread"), "crates"),
        (-0.3, 0.9, ("apple", "pear", "grape"), "crates"),
        (0.86, -0.5, ("cabbage", "onion", "pumpkin"), "crates"),
        (0.86, 0.2, ("persimmon", "apple"), "barrels"),
        (0.86, 0.9, ("bread", "cheese"), "crates"),
    )
    for k_, (sx, sy, goods, stock) in enumerate(inside):
        mdl._awning_stall(m, g, sx, sy, rot=math.radians(-90), w=0.56, goods=goods, stock=stock, seed=85 + 3 * k_)
    mdl._awning_stall(m, g, -1.07, 0.88, rot=math.radians(-90), w=0.7, goods=("cabbage", "pumpkin", "onion"), seed=110)
    mdl._awning_stall(m, g, -1.07, 0.08, rot=math.radians(-90), w=0.7, goods=("apple", "pear", "lemon"), stock="barrels", seed=113)

    # Round the doors: a barrow, sacks, crates, barrels, baskets, a lamp.
    _barrow(m, g, -1.0, -0.86, rot=math.radians(35), seed=120)
    mdl._grain_sacks(m, -0.28, -1.26)
    mdl._crate(m, 0.86, -1.3, s=0.15, rot=0.1)
    mdl._crate(m, 1.04, -1.27, s=0.13, rot=-0.3)
    mdl._sack(m, 0.7, -1.34, r=0.075, rot=0.4)
    mdl._crate(m, 1.33, -0.62, s=0.16, rot=0.2)
    mdl._crate(m, 1.32, -0.42, s=0.14, rot=-0.15)
    mdl._crate(m, 1.33, -0.6, s=0.13, rot=0.5, z=0.16)
    mdl._barrel(m, 1.32, -0.15, r=0.075, h=0.2)
    mdl._barrel(m, 1.34, 0.05, r=0.07, h=0.19)
    mdl._heap(m, -0.7, -1.33, 0.0, g["apple"], r=0.09, tray="basket", seed=121)
    mdl._heap(m, -0.5, -1.38, 0.0, m["cabbage"], r=0.08, tray="basket", seed=122)
    mdl._heap(m, -1.32, -0.38, 0.0, g["onion"], r=0.08, tray="basket", seed=123)
    ind.gas_lamp(m, -1.3, -1.3)
    ind.gas_lamp(m, 1.3, -1.32)
