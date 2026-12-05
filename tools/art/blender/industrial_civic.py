"""The Industrial era's civic buildings, one look for every culture: a
neoclassical public library, a Victorian Gothic college and a covered
market hall of cast iron and glass. See industrial.py and render_all.py,
"Eras"."""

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
    lumpy,
    masonry,
    paint,
    quoins,
    ring,
    sphere,
    tiled_gable,
    tiled_hip,
    tiled_lean_to,
    tint,
    variants,
)

# Portrait framing where the looks stand taller than the plain buildings:
# look-at target and framed size (render_all.PORTRAITS).
PORTRAIT_FRAMING = {
    "library": ((0, 0.1, 1.4), 4.3),
    "university": ((0.1, 0.1, 1.55), 4.8),
    "market": ((0.1, 0.0, 1.0), 4.3),
}


# Pieces -----------------------------------------------------------------------


def _apex(s, c):
    """How far a pointed arch of half span `s` rises, its arcs centred `c`
    either side of the middle."""
    return math.sqrt(s * s + 2.0 * s * c)


def _pointed(wall, u, zs, s_in, s_out, depth, mat, c, out=0.0, steps=6):
    """A pointed (two-centred) arch on a wall, from half span `s_in` to
    `s_out`, springing at `zs`. Each arc is centred `c` across the middle
    from its own side, so c = 0 is a round arch and a larger c a sharper
    one. With s_in near 0 it fills the head."""
    mb = MeshBuilder("pointed")
    for side in (-1, 1):

        def at(s, t, o):
            r = s + c
            a0 = 0.0 if side > 0 else math.pi
            a1 = math.acos(side * c / r)
            a = a0 + (a1 - a0) * t
            return wall.pt(u - side * c + r * math.cos(a), zs + r * math.sin(a), o)

        for k in range(steps):
            t0, t1 = k / steps, (k + 1) / steps
            loop = []
            for o in (out, out + depth):
                loop += [at(s_in, t0, o), at(s_out, t0, o), at(s_out, t1, o), at(s_in, t1, o)]
            mb.hexa(loop, mat)
    return mb.finish()


def _arch_holes(u, z0, zs, half, c):
    """Holes for brick courses round an opening: its jambs from z0 to the
    springing, then slices that follow its (pointed, or round with c = 0)
    head, so the bricks stop at the arch instead of in a square."""
    holes = [(u - half, u + half, z0, zs)]
    r = half + c
    rise = _apex(half, c)
    n = 8
    for k in range(n):
        za, zb = zs + rise * k / n, zs + rise * (k + 1) / n
        hw = math.sqrt(max(r * r - (za - zs) ** 2, 0.0)) - c
        if hw > 0.0:
            holes.append((u - hw, u + hw, za, zb))
    return holes


def _sash_holes(u, z, w, h, arch=True):
    """The holes `industrial.sash` needs in the brick round it."""
    if not arch:
        return [(u - w / 2 - 0.035, u + w / 2 + 0.035, z - h / 2 - 0.045, z + h / 2 + 0.06)]
    return _arch_holes(u, z - h / 2 - 0.045, z + h / 2, w / 2 + 0.083, 0.0)


def _door_holes(u, z0, w, h, sharp=0.6):
    """The holes `gothic_door` needs in the brick round it."""
    s = w / 2
    return _arch_holes(u, z0, z0 + h, s + 0.045, s * sharp)


def _lancet_holes(u, z0, w, h, sharp=0.7):
    s = w / 2
    return _arch_holes(u, z0 - 0.045, z0 + h, s + 0.038, s * sharp)


def lancet(m, wall, u, z0, w, h, lit=False, lights=1, sharp=0.7, hood=True):
    """A Gothic window: from its sill at `z0`, straight jambs `h` tall and
    a pointed head, glazed in leaded panes inside a stone surround; two
    `lights` are split by a stone mullion under a roundel. A hood mould
    with carved stops runs round the head."""
    pane = m["lit"] if lit else m["glass"]
    s = w / 2
    c = s * sharp
    zs = z0 + h
    f = 0.03
    rise = _apex(s, c)
    wall.box(u, z0 + h / 2, w + 0.01, h, 0.02, pane, out=-0.014, bevel=False)
    _pointed(wall, u, zs, 0.002, s + 0.005, 0.02, pane, c, out=-0.014)
    for sd in (-1, 1):
        wall.box(u + sd * (s + f / 2), z0 + h / 2, f, h, 0.035, m["dressing"])
    _pointed(wall, u, zs, s, s + f, 0.035, m["dressing"], c)
    # Lead cames across the panes.
    n = max(2, round(h / 0.07))
    for k in range(1, n):
        wall.box(u, z0 + h * k / n, w, 0.007, 0.012, m["cast_iron"], out=-0.002, bevel=False)
    if lights == 2:
        wall.box(u, z0 + h / 2, 0.022, h, 0.032, m["dressing"])
        for sd in (-1, 1):
            _pointed(wall, u + sd * s / 2, zs, s / 2 - 0.011, s / 2 + 0.002, 0.03, m["dressing"], c / 2)
        ring(s * 0.3, 0.008, wall.pt(u, zs + rise * 0.55, 0.012), m["dressing"], rot=mdl._disc_rot(wall), segments=14)
    else:
        wall.box(u, z0 + h / 2, 0.008, h, 0.012, m["cast_iron"], out=-0.002, bevel=False)
    wall.box(u, z0 - 0.018, w + 2 * f + 0.04, 0.034, 0.06, m["dressing"])  # sill
    if hood:
        _pointed(wall, u, zs, s + f + 0.004, s + f + 0.026, 0.025, m["dressing"], c, out=0.01)
        for sd in (-1, 1):
            wall.box(u + sd * (s + f + 0.015), zs - 0.025, 0.035, 0.05, 0.04, m["dressing"])


def gothic_door(m, wall, u, z0, w=0.24, h=0.3, sharp=0.6):
    """A pointed doorway: team-painted ledged doors with iron strap hinges,
    a moulded stone surround and a hood mould."""
    s = w / 2
    c = s * sharp
    zs = z0 + h
    wall.box(u, z0 + h / 2, w + 0.01, h, 0.02, m["window"], out=-0.02, bevel=False)
    for sd in (-1, 1):
        wall.box(u + sd * s / 2, z0 + h / 2, s - 0.006, h, 0.022, m["team"], out=-0.018)
    _pointed(wall, u, zs, 0.002, s, 0.022, m["team"], c, out=-0.018)
    for zz in (0.25, 0.7):
        for sd in (-1, 1):
            wall.box(u + sd * s * 0.45, z0 + h * zz, s * 0.75, 0.018, 0.01, m["cast_iron"], out=0.004, bevel=False)
    for sd in (-1, 1):
        sphere(0.011, wall.pt(u + sd * 0.02, z0 + h * 0.5, 0.008), m["cast_iron"], subdiv=1)
    f = 0.04
    for sd in (-1, 1):
        wall.box(u + sd * (s + f / 2), z0 + h / 2, f, h, 0.04, m["dressing"])
    _pointed(wall, u, zs, s, s + f, 0.04, m["dressing"], c)
    _pointed(wall, u, zs, s + f + 0.004, s + f + 0.026, 0.025, m["dressing"], c, out=0.012)
    wall.box(u, z0 - 0.02, w + 0.16, 0.04, 0.1, m["dressing"])  # step


def _bands(m, wall, a, b, zs, holes=(), h=0.04, d=0.018, mat=None):
    """Courses of pale stone through the brick at heights `zs`, broken
    where `holes` (u0, u1, z0, z1) are."""
    mat = mat or m["dressing"]
    for z in zs:
        pieces = [(a, b)]
        for hu0, hu1, hz0, hz1 in holes:
            if z + h / 2 <= hz0 or z - h / 2 >= hz1:
                continue
            nxt = []
            for pa, pb in pieces:
                if pb <= hu0 or pa >= hu1:
                    nxt.append((pa, pb))
                    continue
                if hu0 - pa > 0.02:
                    nxt.append((pa, hu0))
                if pb - hu1 > 0.02:
                    nxt.append((hu1, pb))
            pieces = nxt
        for pa, pb in pieces:
            wall.box((pa + pb) / 2, z, pb - pa, h, d, mat)


def _gable_bricks(m, wall, uc, half, z0, rise, holes=(), seed=0):
    """Courses of brick filling a gable's triangle (half width `half` at
    `z0`, its apex `rise` above), skipping `holes`."""
    rows = max(1, round(rise / 0.055))
    bh = rise / rows
    for r in range(rows - 1):
        za = z0 + r * bh
        hw = half * (1.0 - (r + 1) / rows) - 0.01
        if hw > 0.05:
            masonry(wall, uc - hw, uc + hw, za, za + bh, m["brick"], block=(0.13, 0.055), proud=0.008, gap=0.011, holes=holes, seed=seed + r, shade=0.12, rough=0.08)


def _dentils(m, wall, u0, u1, z, size=0.026, gap=0.02, out=0.0):
    """A row of small square blocks under a cornice."""
    mb = MeshBuilder("dentils")
    n = max(1, int((u1 - u0) / (size + gap)))
    for k in range(n):
        wall.mbox(mb, u0 + (k + 0.5) * (u1 - u0) / n, z, size, size * 1.3, 0.035, m["dressing"], out=out)
    mb.finish()


def _balustrade(m, a, b, z, h=0.16, step=0.062):
    """A stone balustrade from a to b standing on z: a plinth, turned
    balusters and a coping rail."""
    ax, ay = a
    bx, by = b
    ln = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    mid = ((ax + bx) / 2, (ay + by) / 2)
    st = m["dressing"]
    box((ln, 0.08, 0.035), (mid[0], mid[1], z + 0.0175), st, rot=(0, 0, ang))
    box((ln + 0.02, 0.1, 0.035), (mid[0], mid[1], z + h - 0.0175), st, rot=(0, 0, ang))
    mb = MeshBuilder("balusters")
    n = max(2, int(ln / step))
    z0, z1 = z + 0.035, z + h - 0.035
    zm = z0 + (z1 - z0) * 0.38
    for k in range(n):
        t = (k + 0.5) / n
        x, y = ax + (bx - ax) * t, ay + (by - ay) * t
        mb.tube([(x, y, z0), (x, y, zm)], 0.011, st, sides=6, radius_end=0.021)
        mb.tube([(x, y, zm), (x, y, z1)], 0.021, st, sides=6, radius_end=0.01)
    mb.finish()


def _urn(m, x, y, z=0.0, s=1.0, plant=True, seed=0):
    """A stone urn on a square pedestal, planted with a clipped shrub."""
    st = m["dressing"]
    box((0.11 * s, 0.11 * s, 0.03 * s), (x, y, z + 0.015 * s), st)
    cylinder(0.03 * s, 0.05 * s, (x, y, z + 0.055 * s), st, verts=10, radius_top=0.02 * s)
    sphere(0.06 * s, (x, y, z + 0.11 * s), st, scale=(1, 1, 0.7), subdiv=2)
    ring(0.058 * s, 0.01 * s, (x, y, z + 0.14 * s), st, segments=14)
    if plant:
        bush = sphere(0.065 * s, (x, y, z + 0.19 * s), m["hedge"], subdiv=2)
        lumpy(bush, strength=0.015 * s, size=0.04, seed=seed)


def _railing_on(m, a, b, z, h=0.14):
    """Iron railings from a to b standing on a wall top at z."""
    ax, ay = a
    bx, by = b
    ln = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    n = max(4, int(ln / 0.055))
    mb = MeshBuilder("railing")
    for k in range(n + 1):
        t = k / n
        x, y = ax + (bx - ax) * t, ay + (by - ay) * t
        mb.tube([(x, y, z), (x, y, z + h)], 0.0055, m["cast_iron"], sides=5)
        mb.tube([(x, y, z + h), (x, y, z + h + 0.03)], 0.011, m["cast_iron"], sides=5, radius_end=0.001)
    mb.finish()
    for zz in (z + h * 0.2, z + h * 0.88):
        box((ln, 0.012, 0.012), ((ax + bx) / 2, (ay + by) / 2, zz), m["cast_iron"], rot=(0, 0, ang), bevel=False)


def _cresting(m, a, b, z, h=0.06):
    """Cast-iron cresting along a ridge: a rail with fleur spikes."""
    ax, ay = a
    bx, by = b
    ln = math.hypot(bx - ax, by - ay)
    n = max(2, int(ln / 0.075))
    mb = MeshBuilder("cresting")
    mb.tube([(ax, ay, z + h * 0.45), (bx, by, z + h * 0.45)], 0.006, m["cast_iron"], sides=5)
    for k in range(n + 1):
        t = k / n
        x, y = ax + (bx - ax) * t, ay + (by - ay) * t
        tall = h * (1.0 if k % 2 == 0 else 0.7)
        mb.tube([(x, y, z), (x, y, z + tall)], 0.005, m["cast_iron"], sides=5)
        mb.tube([(x, y, z + tall), (x, y, z + tall + 0.025)], 0.012, m["cast_iron"], sides=5, radius_end=0.001)
    mb.finish()


def _bicycle(m, x, y, rot=0.0, lean=0.2):
    """A safety bicycle propped on its stand: two spoked wheels, a diamond
    frame, a leather saddle and swept handlebars."""
    root = mdl._root(x, y, 0.0, rot)
    root.rotation_euler = (lean, 0.0, rot)
    r = 0.075
    iron = m["cast_iron"]
    for dx in (-0.13, 0.13):
        ring(r, 0.008, (dx, 0, r), iron, rot=(math.pi / 2, 0, 0), parent=root, segments=20)
        cylinder(0.012, 0.03, (dx, 0, r), m["metal"], verts=8, rot=(math.pi / 2, 0, 0), parent=root)
        for k in range(4):
            box((0.004, 0.004, 2 * r - 0.01), (dx, 0, r), m["metal"], rot=(0, math.pi * k / 4, 0), parent=root, bevel=False)
    b, s, hd, hb = (0.0, 0, 0.065), (-0.03, 0, 0.165), (0.1, 0, 0.165), (0.108, 0, 0.14)
    front, rear = (0.13, 0, r), (-0.13, 0, r)
    mb = MeshBuilder("bicycle")
    for p, q in ((s, b), (b, hb), (s, hd), (b, rear), (s, rear), (hb, front), (hd, hb), (hd, (0.09, 0, 0.2))):
        mb.tube([p, q], 0.006, iron, sides=5)
    mb.tube([(0.07, -0.055, 0.205), (0.09, 0, 0.2), (0.07, 0.055, 0.205)], 0.005, iron, sides=5)
    mb.finish(parent=root)
    box((0.05, 0.03, 0.015), (-0.035, 0, 0.18), m["leather"], parent=root)
    cylinder(0.02, 0.012, (0.0, 0.012, 0.065), iron, verts=10, rot=(math.pi / 2, 0, 0), parent=root)  # chainring
    return root


def _notice_board(m, x, y, rot=0.0, seed=0):
    """A notice board on two posts under a little roof, pinned with bills."""
    root = mdl._root(x, y, 0.0, rot)
    rng = random.Random(seed)
    for dx in (-0.14, 0.14):
        box((0.025, 0.025, 0.5), (dx, 0, 0.25), m["cast_iron"], parent=root)
    box((0.3, 0.025, 0.22), (0, 0, 0.36), m["wood"], parent=root)
    box((0.34, 0.06, 0.02), (0, -0.005, 0.485), m["cast_iron"], parent=root)
    bills = [m["paper"], tint(m["paper"], 0.9, warm=0.08), m["canvas"]]
    for k in range(5):
        w, h = rng.uniform(0.06, 0.09), rng.uniform(0.07, 0.1)
        bx, bz = -0.1 + 0.05 * k + rng.uniform(-0.01, 0.01), 0.36 + rng.uniform(-0.05, 0.05)
        box((w, 0.006, h), (bx, -0.014, bz), rng.choice(bills), rot=(0, rng.uniform(-0.12, 0.12), 0), parent=root, bevel=False)
    return root


# Library ----------------------------------------------------------------------


def _ionic(m, x, y, z0, z1, r=0.05):
    """A stone column: a square plinth and moulded base, a gently tapering
    shaft, and an Ionic capital with its scrolls to the front and back."""
    st = m["dressing"]
    box((2.7 * r, 2.7 * r, 0.035), (x, y, z0 + 0.0175), st)
    cylinder(r * 1.25, 0.03, (x, y, z0 + 0.05), st, verts=16, radius_top=r * 1.05)
    ring(r * 1.02, 0.01, (x, y, z0 + 0.068), st, segments=16)
    cylinder(r, z1 - z0 - 0.14, (x, y, (z0 + z1) / 2 - 0.0), st, verts=16, radius_top=r * 0.86)
    ring(r * 0.88, 0.009, (x, y, z1 - 0.072), st, segments=16)
    cylinder(r * 1.0, 0.03, (x, y, z1 - 0.05), st, verts=16, radius_top=r * 1.15)
    for s in (-1, 1):
        cylinder(0.022, 2.3 * r, (x + s * r * 1.08, y, z1 - 0.042), st, verts=12, rot=(math.pi / 2, 0, 0))
    box((2.5 * r, 2.5 * r, 0.025), (x, y, z1 - 0.0125), st)


def _grand_door(m, wall, u, z0, w=0.3, h=0.5):
    """Panelled double doors in the team colour under a fanlight, in a
    stone architrave with a cornice on consoles."""
    leaf = w / 2
    wall.box(u, z0 + h / 2, w + 0.01, h, 0.02, m["window"], out=-0.02, bevel=False)
    for s in (-1, 1):
        lu = u + s * leaf / 2
        wall.box(lu, z0 + h / 2, leaf - 0.008, h, 0.025, m["team"], out=-0.018)
        for zz, hh in ((0.27, 0.36), (0.72, 0.4)):
            wall.box(lu, z0 + h * zz, leaf * 0.6, h * hh * 0.8, 0.012, m["team"], out=0.004)
        sphere(0.011, wall.pt(u + s * 0.022, z0 + h * 0.5, 0.012), m["gold"], subdiv=1)
    top = z0 + h + 0.025
    wall.box(u, z0 + h + 0.0125, w + 0.02, 0.025, 0.03, m["frame"])  # transom
    mdl._arch(wall, u, top, 0.003, w / 2, 0.02, m["lit"], out=-0.016)
    for k in range(1, 6):
        a = math.pi * k / 6
        wall.box(u + w / 4 * math.cos(a), top + w / 4 * math.sin(a), w / 2, 0.009, 0.012, m["frame"], tilt=a, bevel=False)
    for s in (-1, 1):
        wall.box(u + s * (w / 2 + 0.03), z0 + (h + 0.025) / 2, 0.05, h + 0.025, 0.04, m["dressing"])
        wall.box(u + s * (w / 2 + 0.05), top + w / 2 + 0.04, 0.035, 0.09, 0.07, m["dressing"])  # consoles
    mdl._arch(wall, u, top, w / 2, w / 2 + 0.05, 0.04, m["dressing"])
    wall.box(u, top + w / 2 + 0.1, w + 0.22, 0.04, 0.09, m["dressing"])  # cornice hood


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


def _cellar_window(m, wall, u, z, w=0.14, h=0.1):
    """A low window into the basement, barred."""
    wall.box(u, z, w, h, 0.02, m["glass"], out=-0.012, bevel=False)
    for k in range(4):
        wall.box(u - w / 2 + w * (k + 0.5) / 4, z, 0.009, h, 0.012, m["cast_iron"], out=0.0, bevel=False)
    wall.box(u, z - h / 2 - 0.012, w + 0.04, 0.025, 0.035, m["dressing"])


def library():
    """A public library in the classical manner: a brick hall with stone
    dressings on a rusticated plinth, tall arched sash windows, a dentilled
    cornice under a balustrade, and an Ionic portico up a flight of steps,
    its pediment bearing the team's arms over gilt lettering. A copper
    dome on a windowed drum, with a lantern and the flag, rises from the
    slate roof. Gas lamps, railings, urns and a bicycle in the forecourt."""
    m = ind.mats()
    mdl.dirt_patch(1.5, 1.5, seed=31, mat=m["paving"])
    x0, x1, y0, y1 = -1.15, 1.15, -0.42, 1.22
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    plinth, frieze, cornice = 0.3, 1.42, 1.5

    # The block: rusticated stone plinth, brick walls, a stone frieze.
    box((x1 - x0, y1 - y0, plinth), (cx, cy, plinth / 2), tint(m["dressing"], 0.85))
    box((x1 - x0 - 0.06, y1 - y0 - 0.06, frieze - plinth), (cx, cy, (plinth + frieze) / 2), tint(m["brick"], 0.75))
    box((x1 - x0 - 0.02, y1 - y0 - 0.02, cornice - frieze), (cx, cy, (frieze + cornice) / 2), m["dressing"])
    front, left = Wall("-y", y0 + 0.03), Wall("-x", x0 + 0.03)
    pfront, pleft = Wall("-y", y0), Wall("-x", x0)
    front_wins = (-0.82, 0.82)
    left_wins = (0.0, 0.4, 0.8)
    wz, ww, wh = 0.86, 0.2, 0.52
    for wall, pwall, (a, b), wins, seed in ((front, pfront, (x0, x1), front_wins, 1), (left, pleft, (y0, y1), left_wins, 2)):
        cellars = [(u - 0.09, u + 0.09, 0.08, 0.22) for u in wins]
        masonry(pwall, a, b, 0.0, plinth - 0.02, m["dressing"], block=(0.3, 0.1), proud=0.02, holes=cellars, seed=seed)
        pwall.box((a + b) / 2, plinth - 0.01, b - a + 0.03, 0.04, 0.05, m["dressing"])  # plinth cap
        holes = [hh for u in wins for hh in _sash_holes(u, wz, ww, wh)]
        if wall is front:
            holes.append((-0.56, 0.56, plinth, frieze))
            # Ashlar behind the portico, round the door.
            masonry(wall, -0.56, 0.56, plinth, frieze, m["dressing"], block=(0.26, 0.09), proud=0.01, holes=((-0.24, 0.24, plinth, 1.08),), seed=6, shade=0.06)
        ind.brickwork(m, wall, a + 0.03, b - 0.03, plinth, frieze, holes=holes, seed=seed + 3)
        for k, u in enumerate(wins):
            ind.sash(m, wall, u, wz, w=ww, h=wh, arch=True, lit=(k + seed) % 2 == 0)
            _cellar_window(m, pwall, u, 0.15)
            # A stone apron under the window.
            wall.box(u, wz - wh / 2 - 0.09, ww + 0.06, 0.1, 0.012, m["dressing"])
        # Frieze and cornice: dentils under a projecting slab.
        _dentils(m, Wall("-y", y0 + 0.01) if wall is front else Wall("-x", x0 + 0.01), a, b, cornice - 0.03)
    box((x1 - x0 + 0.12, y1 - y0 + 0.12, 0.055), (cx, cy, cornice + 0.0275), m["dressing"])
    for x, y, dx, dy in ((x0 + 0.03, y0 + 0.03, 1, 1), (x1 - 0.03, y0 + 0.03, -1, 1), (x0 + 0.03, y1 - 0.03, 1, -1)):
        quoins(x, y, plinth, frieze, m["dressing"], dx=dx, dy=dy, long=0.14, short=0.08, course=0.11, seed=3)

    # Balustrade along the roof, round the pediment; urns on the corners.
    top = cornice + 0.055
    for a, b in (((x0 + 0.02, y0 + 0.03), (-0.64, y0 + 0.03)), ((0.64, y0 + 0.03), (x1 - 0.02, y0 + 0.03)), ((x0 + 0.03, y0 + 0.02), (x0 + 0.03, y1 - 0.02)), ((x1 - 0.03, y0 + 0.02), (x1 - 0.03, y1 - 0.02)), ((x0 + 0.02, y1 - 0.03), (x1 - 0.02, y1 - 0.03))):
        _balustrade(m, a, b, top)
    for x, y in ((x0 + 0.03, y0 + 0.03), (x1 - 0.03, y0 + 0.03), (x0 + 0.03, y1 - 0.03), (x1 - 0.03, y1 - 0.03), (-0.64, y0 + 0.03), (0.64, y0 + 0.03), (x0 + 0.03, cy)):
        box((0.09, 0.09, 0.17), (x, y, top + 0.085), m["dressing"])
        box((0.11, 0.11, 0.025), (x, y, top + 0.18), m["dressing"])
    for x, y in ((x0 + 0.03, y0 + 0.03), (x1 - 0.03, y0 + 0.03), (x0 + 0.03, y1 - 0.03)):
        _urn(m, x, y, top + 0.19, s=0.8, plant=False)

    # The slate roof behind it, chimney stacks, and the dome.
    tiled_hip(x1 - x0 - 0.12, y1 - y0 - 0.12, 0.3, (cx, cy, top), m["slate"], style="slate", overhang=0.0, ridge=0.6, thickness=0.04, seed=33)
    ind.stack(m, -0.8, 1.0, top, 2.08, w=0.2, seed=34)
    ind.stack(m, 0.8, 1.0, top, 2.08, w=0.2, seed=35)
    dx_, dy_ = 0.0, 0.45
    # A square brick attic under the drum, then the drum itself.
    box((0.8, 0.8, 0.24), (dx_, dy_, top + 0.2), tint(m["brick"], 0.75))
    for wall, (a, b) in ((Wall("-y", dy_ - 0.4), (dx_ - 0.4, dx_ + 0.4)), (Wall("-x", dx_ - 0.4), (dy_ - 0.4, dy_ + 0.4))):
        ind.brickwork(m, wall, a, b, top + 0.12, top + 0.3, seed=37)
        wall.box((a + b) / 2, top + 0.3, b - a + 0.03, 0.04, 0.03, m["dressing"])
    quoins(dx_ - 0.4, dy_ - 0.4, top + 0.12, top + 0.3, m["dressing"], long=0.1, short=0.06, course=0.06, seed=38)
    box((0.88, 0.88, 0.035), (dx_, dy_, top + 0.33), m["dressing"])
    z_drum = top + 0.345
    cylinder(0.33, 0.32, (dx_, dy_, z_drum + 0.16), tint(m["brick"], 0.9), verts=28)
    for k in range(8):
        a = 2 * math.pi * k / 8
        box((0.05, 0.06, 0.32), (dx_ + 0.335 * math.cos(a), dy_ + 0.335 * math.sin(a), z_drum + 0.16), m["dressing"], rot=(0, 0, a))
        b = a + math.pi / 8
        box((0.04, 0.09, 0.17), (dx_ + 0.325 * math.cos(b), dy_ + 0.325 * math.sin(b), z_drum + 0.15), m["lit"] if k % 2 else m["glass"], rot=(0, 0, b), bevel=False)
        box((0.05, 0.13, 0.03), (dx_ + 0.335 * math.cos(b), dy_ + 0.335 * math.sin(b), z_drum + 0.25), m["dressing"], rot=(0, 0, b))
    cylinder(0.37, 0.05, (dx_, dy_, z_drum + 0.345), m["dressing"], verts=28)
    z_dome = z_drum + 0.37
    sphere(0.32, (dx_, dy_, z_dome), m["verdigris"], scale=(1, 1, 0.92), subdiv=3)
    for k in range(8):
        ring(0.32, 0.011, (dx_, dy_, z_dome), tint(m["verdigris"], 0.8), rot=(math.radians(90), 0, math.pi * k / 8), segments=28).scale = (1, 0.92, 1)
    z_lant = z_dome + 0.29
    cylinder(0.07, 0.15, (dx_, dy_, z_lant + 0.075), m["lit"], verts=12)
    for k in range(6):
        a = 2 * math.pi * k / 6
        cylinder(0.011, 0.15, (dx_ + 0.08 * math.cos(a), dy_ + 0.08 * math.sin(a), z_lant + 0.075), m["dressing"], verts=6)
    cylinder(0.1, 0.03, (dx_, dy_, z_lant + 0.165), m["dressing"], verts=14)
    sphere(0.075, (dx_, dy_, z_lant + 0.18), m["verdigris"], scale=(1, 1, 0.85), subdiv=2)
    sphere(0.025, (dx_, dy_, z_lant + 0.265), m["gold"], subdiv=2)
    mdl._flag(m, dx_, dy_, z_lant + 0.28, pole=0.4, w=0.34, h=0.2)

    # The portico: a podium and steps, four Ionic columns, an entablature
    # with gilt lettering, and the pediment.
    px, py0 = 0.56, -0.98
    box((2 * px, y0 - py0 + 0.02, plinth), (0, (py0 + y0) / 2, plinth / 2), tint(m["dressing"], 0.85))
    masonry(Wall("-x", -px), py0, y0, 0.0, plinth, m["dressing"], block=(0.22, 0.1), proud=0.02, seed=5)
    for k in range(3):
        d = 0.1 * (3 - k)
        box((2 * px - 0.14, d, 0.1), (0, py0 - d / 2, 0.05 + 0.1 * k), m["dressing"])
    for s in (-1, 1):  # cheek blocks with urns
        box((0.09, 0.3, plinth + 0.04), (s * (px - 0.045), py0 - 0.15, (plinth + 0.04) / 2), m["dressing"])
        _urn(m, s * (px - 0.045), py0 - 0.22, plinth + 0.04, s=1.0, seed=7 + s)
    cols = (-0.42, -0.14, 0.14, 0.42)
    cz1 = frieze - 0.06
    for x in cols:
        _ionic(m, x, py0 + 0.1, plinth, cz1)
    # Responds on the wall behind, and the door between them.
    for u in (-0.42, 0.42):
        front.box(u, (plinth + cz1) / 2, 0.08, cz1 - plinth, 0.03, m["dressing"])
    _grand_door(m, front, 0.0, plinth, w=0.28, h=0.5)
    for u in (-0.28, 0.28):
        mdl._wall_banner(m, front, u, cz1 - 0.06, w=0.14, h=0.48, out=0.03)
    box((2 * px, y0 - py0 + 0.02, 0.06), (0, (py0 + y0) / 2, cz1 + 0.03), m["dressing"])
    box((2 * px - 0.02, y0 - py0, frieze - cz1 + (cornice - frieze) - 0.06), (0, (py0 + y0) / 2 + 0.01, (cz1 + 0.06 + cornice) / 2), m["dressing"])
    # The name on the frieze: gilt letters on a board in the team colour.
    pf = Wall("-y", py0 + 0.01)
    zf = (frieze + cornice) / 2
    pf.box(0.0, zf, 0.8, 0.062, 0.012, m["team"])
    for dz in (-0.034, 0.034):
        pf.box(0.0, zf + dz, 0.8, 0.008, 0.016, m["gold"], bevel=False)
    _lettering(m, pf, 0.0, zf, 0.66, h=0.03, out=0.012, seed=31)
    _dentils(m, Wall("-y", py0 - 0.005), -px, px, cornice - 0.025)
    _dentils(m, Wall("-x", -px - 0.005), py0, y0, cornice - 0.025)
    box((2 * px + 0.1, y0 - py0 + 0.08, 0.055), (0, (py0 + y0) / 2 - 0.03, cornice + 0.0275), m["dressing"])
    pz = cornice + 0.055
    ped_w = y0 - py0 + 0.32
    root = mdl._root(0, py0 - 0.06 + ped_w / 2, pz, math.radians(90))
    tiled_gable(ped_w, 2 * px + 0.1, 0.36, (0, 0, 0), m["slate"], style="slate", overhang=0.03, thickness=0.035, end_mat=tint(m["dressing"], 0.92), trim=m["dressing"], seed=36, parent=root)
    tym = Wall("-y", py0 - 0.06)
    mdl._round_shield(m, tym, 0.0, pz + 0.13, r=0.075, boss="gold")
    ring(0.088, 0.012, tym.pt(0.0, pz + 0.13, 0.02), m["gold"], rot=mdl._disc_rot(tym), segments=20)
    for s in (-1, 1):  # sprays of laurel either side of the arms
        tym.box(s * 0.16, pz + 0.1, 0.16, 0.025, 0.02, tint(m["dressing"], 0.85), tilt=-s * 0.35)
    box((0.06, 0.06, 0.05), (0, py0 - 0.06, pz + 0.39), m["dressing"])
    sphere(0.035, (0, py0 - 0.06, pz + 0.44), m["dressing"], subdiv=2)
    for s in (-1, 1):
        box((0.07, 0.07, 0.06), (s * (px + 0.03), py0 - 0.06, pz + 0.03), m["dressing"])

    # The forecourt: gas lamps by the steps, railings, a notice board, a
    # bench with books, a bicycle and a few crates of new books.
    for x in (-0.74, 0.74):
        ind.gas_lamp(m, x, -1.24)
    ind.railing(m, (-1.44, -1.44), (-0.86, -1.44))
    ind.railing(m, (0.86, -1.44), (1.44, -1.44))
    ind.railing(m, (-1.44, -1.44), (-1.44, 1.3))
    _notice_board(m, 1.16, -1.18, seed=3)
    mdl._bench(m, -1.3, 0.4, length=0.42, rot=math.radians(90))
    mdl._book_stack(m, -1.3, 0.5, z=0.15, n=3, seed=5)
    _bicycle(m, -1.06, -1.34, rot=0.0, lean=0.25)
    _urn(m, -1.3, -0.62, 0.0, s=1.3, seed=4)
    _urn(m, 1.32, -0.62, 0.0, s=1.3, seed=5)
    mdl._crate(m, -1.3, 1.0, s=0.16, rot=0.2)
    mdl._crate(m, -1.28, 1.18, s=0.13, rot=-0.3)
    mdl._book_stack(m, -1.3, 1.0, z=0.16, n=2, seed=8)


# University -------------------------------------------------------------------


def _arcade(m, wall, u0, u1, bays, zs, top, depth, pier=0.07, sharp=0.6, mat=None):
    """A wall of pointed arches on piers (a cloister's front), `depth`
    thick out from `wall`, its spandrels filled up to `top`."""
    mat = mat or m["dressing"]
    mb = MeshBuilder("arcade")
    bay = (u1 - u0) / bays
    s = bay / 2 - pier / 2
    c = s * sharp
    r = s + c

    def quad(p, q, t0, t1):
        loop = []
        for o in (0.0, depth):
            loop += [wall.pt(p[0], p[1], o), wall.pt(q[0], q[1], o), wall.pt(q[0], t1, o), wall.pt(p[0], t0, o)]
        mb.hexa(loop, mat)

    for k in range(bays + 1):
        u = u0 + k * bay
        a, b = max(u - pier / 2, u0), min(u + pier / 2, u1)
        quad((a, 0.0), (b, 0.0), top, top)
    for k in range(bays):
        u = u0 + (k + 0.5) * bay
        for side in (-1, 1):
            a0 = 0.0 if side > 0 else math.pi
            a1 = math.acos(side * c / r)
            pts = [(u - side * c + r * math.cos(a0 + (a1 - a0) * i / 6), zs + r * math.sin(a0 + (a1 - a0) * i / 6)) for i in range(7)]
            for p, q in zip(pts, pts[1:]):
                quad(p, q, top, top)
    mb.finish()
    front = Wall(("-" if wall.sign < 0 else "+") + wall.axis, wall.plane + wall.sign * depth)
    for k in range(bays):
        u = u0 + (k + 0.5) * bay
        _pointed(front, u, zs, s, s + 0.03, 0.014, tint(mat, 0.9), c)
    for k in range(bays + 1):
        u = u0 + k * bay
        front.box(min(max(u, u0 + pier / 2), u1 - pier / 2), zs - 0.015, pier + 0.03, 0.03, 0.02, tint(mat, 0.9))
    return front


def _pinnacle(m, x, y, z, h=0.42, r=0.045):
    """A Gothic pinnacle: an octagonal shaft under little gables, a
    crocketed spirelet and a finial."""
    st = m["dressing"]
    cylinder(r, h * 0.42, (x, y, z + h * 0.21), st, verts=8)
    cylinder(r * 1.25, 0.025, (x, y, z + h * 0.43), st, verts=8)
    cylinder(r * 1.1, h * 0.55, (x, y, z + h * 0.42 + h * 0.275), st, verts=8, radius_top=0.004)
    for k in range(3):
        zz = z + h * (0.52 + 0.13 * k)
        rr = r * 1.1 * (1.0 - (zz - z - h * 0.42) / (h * 0.55)) + 0.008
        for a in range(4):
            ang = math.pi / 4 + a * math.pi / 2
            sphere(0.011, (x + rr * math.cos(ang), y + rr * math.sin(ang), zz), st, subdiv=1)
    sphere(0.016, (x, y, z + h * 0.99), st, subdiv=1)


def _memorial(m, x, y, s=0.8):
    """A stone memorial cross in the Gothic manner: octagonal steps, a
    pedestal, a shaft with angle shafts, a niched head and a spirelet."""
    st = m["dressing"]
    for k, (r, hh) in enumerate(((0.2, 0.04), (0.15, 0.04), (0.1, 0.04))):
        cylinder(r * s, hh * s, (x, y, (0.02 + 0.04 * k) * s), tint(st, 0.92 + 0.04 * k), verts=8)
    z = 0.12 * s
    box((0.13 * s, 0.13 * s, 0.16 * s), (x, y, z + 0.08 * s), st)
    box((0.16 * s, 0.16 * s, 0.025 * s), (x, y, z + 0.17 * s), st)
    z += 0.18 * s
    box((0.07 * s, 0.07 * s, 0.34 * s), (x, y, z + 0.17 * s), st)
    for dx in (-1, 1):
        for dy in (-1, 1):
            cylinder(0.012 * s, 0.34 * s, (x + dx * 0.045 * s, y + dy * 0.045 * s, z + 0.17 * s), st, verts=6)
    z += 0.34 * s
    box((0.13 * s, 0.13 * s, 0.12 * s), (x, y, z + 0.06 * s), st)
    for wall in (Wall("-x", x - 0.065 * s), Wall("-y", y - 0.065 * s)):
        u = y if wall.axis == "x" else x
        wall.box(u, z + 0.05 * s, 0.05 * s, 0.07 * s, 0.01, m["window"], out=-0.005, bevel=False)
    z += 0.12 * s
    cylinder(0.1 * s, 0.3 * s, (x, y, z + 0.15 * s), st, verts=4, radius_top=0.004, rot=(0, 0, math.pi / 4))
    for dx in (-1, 1):
        for dy in (-1, 1):
            cylinder(0.014 * s, 0.1 * s, (x + dx * 0.06 * s, y + dy * 0.06 * s, z + 0.05 * s), st, verts=6, radius_top=0.002)
    z += 0.3 * s
    box((0.014 * s, 0.014 * s, 0.09 * s), (x, y, z + 0.04 * s), st)
    box((0.05 * s, 0.014 * s, 0.014 * s), (x, y, z + 0.055 * s), st)


def _yew(m, x, y, h=0.36, r=0.1, seed=0):
    """A clipped yew cone on the lawn."""
    bush = cylinder(r, h, (x, y, h / 2), m["pine"], verts=14, radius_top=0.012)
    lumpy(bush, strength=0.012, size=0.05, seed=seed)


def _gable_finial(m, x, y, z, cross=True):
    st = m["dressing"]
    box((0.05, 0.05, 0.05), (x, y, z + 0.025), st)
    if cross:
        box((0.018, 0.018, 0.12), (x, y, z + 0.11), st)
        box((0.07, 0.018, 0.018), (x, y, z + 0.13), st)
        box((0.018, 0.07, 0.018), (x, y, z + 0.13), st)
    else:
        cylinder(0.02, 0.12, (x, y, z + 0.11), st, verts=8, radius_top=0.002)


def university():
    """A Victorian Gothic college: red brick banded in pale stone, steep
    slate roofs with iron cresting, pointed windows under hood moulds and
    buttresses. A hall along the back with a cloister walk in front of it
    and a great window in its gable, a chapel-like range down the side with
    a clock in its gable over a gabled porch, and between them, at the
    corner of the quad, a tower with pinnacles and a slated cap flying the
    flag. A lawn with a memorial cross, behind a railed wall and gate."""
    m = ind.mats()
    mdl.dirt_patch(1.5, 1.5, seed=72, mat=m["paving"])
    pl = 0.18

    def block(x0, x1, y0, y1, z1):
        box((x1 - x0, y1 - y0, pl), ((x0 + x1) / 2, (y0 + y1) / 2, pl / 2), tint(m["dressing"], 0.85))
        box((x1 - x0 - 0.04, y1 - y0 - 0.04, z1 - pl), ((x0 + x1) / 2, (y0 + y1) / 2, (pl + z1) / 2), tint(m["brick"], 0.75))
        return Wall("-y", y0 + 0.02), Wall("-x", x0 + 0.02), Wall("-y", y0), Wall("-x", x0)

    # The hall along the back (+Y).
    bx0, bx1, by0, by1, be = -1.32, 1.32, 0.42, 1.3, 1.3
    b_front, b_end, _, b_pe = block(bx0, bx1, by0, by1, be)
    bmid = (by0 + by1) / 2
    # Its gable end, toward the camera's left: a great window and a rose.
    gw = (bmid, 0.4, 0.32, 0.55)  # u, sill, width, jamb height
    holes = _lancet_holes(*gw)
    masonry(b_pe, by0, by1, 0.0, pl, m["dressing"], block=(0.24, 0.09), proud=0.016, seed=72)
    ind.brickwork(m, b_end, by0 + 0.02, by1 - 0.02, pl, be, holes=holes, seed=73)
    _bands(m, b_end, by0 + 0.02, by1 - 0.02, (pl + 0.25, 0.84), holes=holes)
    lancet(m, b_end, *gw, lit=True, lights=2, sharp=0.75)
    b_rise = 0.78
    rose_z = be + 0.3
    rose = [(bmid - 0.13, bmid + 0.13, rose_z - 0.13, rose_z + 0.13)]
    _gable_bricks(m, b_end, bmid, (by1 - by0) / 2 - 0.02, be, b_rise, holes=rose, seed=74)
    rot = mdl._disc_rot(b_end)
    cylinder(0.12, 0.04, b_end.pt(bmid, rose_z, 0.0), m["dressing"], verts=24, rot=rot)
    cylinder(0.09, 0.04, b_end.pt(bmid, rose_z, 0.012), m["lit"], verts=24, rot=rot)
    for k in range(4):
        b_end.box(bmid, rose_z, 0.18, 0.014, 0.02, m["dressing"], out=0.02, tilt=k * math.pi / 4, bevel=False)
    ring(0.04, 0.012, b_end.pt(bmid, rose_z, 0.03), m["dressing"], rot=rot, segments=12)
    b_end.box(bmid, be - 0.03, by1 - by0 + 0.02, 0.05, 0.03, m["dressing"])
    for (x, y, dx, dy) in ((bx0, by0, 1, 1), (bx0, by1, 1, -1)):
        quoins(x + 0.02, y + 0.02 * dy, pl, be, m["dressing"], dx=dx, dy=dy, long=0.12, short=0.07, course=0.1, seed=75)
    tiled_gable(bx1 - bx0, by1 - by0, b_rise, (0, bmid, be), m["slate"], style="slate", overhang=0.07, thickness=0.04, end_mat=tint(m["brick"], 0.75), trim=m["team"], seed=76)
    _gable_finial(m, bx0 - 0.05, bmid, be + b_rise + 0.01)
    _cresting(m, (bx0 + 0.05, bmid), (bx1 - 0.05, bmid), be + b_rise + 0.03)
    ind.stack(m, -0.55, bmid + 0.12, be + 0.4, be + b_rise + 0.38, w=0.2, seed=77)
    # Its quad side above the cloister roof: small lancets in the upper
    # floor, and a pair of gabled dormers.
    for k, u in enumerate((-1.12, -0.82, -0.52)):
        lancet(m, b_front, u, 0.97, 0.12, 0.13, lit=k == 1, sharp=0.7)
    ind.brickwork(m, b_front, bx0 + 0.02, -0.14, 0.9, be, holes=[hh for u in (-1.12, -0.82, -0.52) for hh in _lancet_holes(u, 0.97, 0.12, 0.13)], seed=78)
    b_front.box((bx0 - 0.14) / 2, be - 0.03, -0.14 - bx0 + 0.02, 0.05, 0.03, m["dressing"])

    # The cloister walk in front of the hall: an arcade under a lean-to.
    cy0, cy1, cx1 = 0.12, by0, -0.14
    box((cx1 - bx0, cy1 - cy0, 0.03), ((bx0 + cx1) / 2, (cy0 + cy1) / 2, 0.015), tint(m["paving"], 0.8))
    _arcade(m, Wall("-y", cy0 + 0.07), bx0, cx1, 4, 0.36, 0.66, 0.07, pier=0.075, sharp=0.65)
    box((cx1 - bx0 + 0.02, 0.1, 0.04), ((bx0 + cx1) / 2, cy0 + 0.035, 0.68), m["dressing"])
    _arcade(m, Wall("-x", bx0 + 0.07), cy0, cy1, 1, 0.36, 0.66, 0.07, pier=0.075, sharp=0.65)
    tiled_lean_to(cx1 - bx0, cy1 - cy0, 0.2, ((bx0 + cx1) / 2, cy1, 0.92), m["slate"], style="slate", overhang=0.06, thickness=0.03, trim=m["team"], seed=79)
    ind.brickwork(m, Wall("-y", by0 + 0.02), bx0 + 0.04, cx1, pl, 0.7, holes=[(u - 0.1, u + 0.1, pl, 0.62) for u in (-0.92, -0.45)], seed=80)
    for u in (-0.92, -0.45):
        gothic_door(m, Wall("-y", by0 + 0.02), u, pl, w=0.16, h=0.24)
    mdl._bench(m, -1.15, 0.3, length=0.36)

    # The side range (+X): a tall single storey with long lancets.
    sx0, sx1, sy0, sy1, se = 0.42, 1.32, -1.32, by0, 1.16
    s_front, s_side, s_pf, s_pe = block(sx0, sx1, sy0, sy1 + 0.1, se)
    s_rise = 0.72
    smid = (sx0 + sx1) / 2
    wins = (-1.08, -0.68, -0.28)
    holes = [hh for u in wins for hh in _lancet_holes(u, 0.34, 0.16, 0.46)]
    masonry(s_pe, sy0, -0.14, 0.0, pl, m["dressing"], block=(0.24, 0.09), proud=0.016, seed=81)
    ind.brickwork(m, s_side, sy0 + 0.02, -0.14, pl, se, holes=holes, seed=82)
    _bands(m, s_side, sy0 + 0.02, -0.14, (pl + 0.1, 0.62, se - 0.03), holes=holes)
    for k, u in enumerate(wins):
        lancet(m, s_side, u, 0.34, 0.16, 0.46, lit=k != 1, lights=1, sharp=0.75)
    mdl._buttresses(m, s_side, (-0.88, -0.48), pl, se - 0.05, mat="dressing", depth=0.11)
    # Its gable end, toward the camera's right: a porch, a window, a clock.
    porch_u = smid
    gw2 = (smid, 0.74, 0.28, 0.3)
    holes = _lancet_holes(*gw2) + [(smid - 0.26, smid + 0.26, pl, 0.66)]
    masonry(s_pf, sx0, sx1, 0.0, pl, m["dressing"], block=(0.24, 0.09), proud=0.016, seed=83)
    ind.brickwork(m, s_front, sx0 + 0.02, sx1 - 0.02, pl, se, holes=holes, seed=84)
    _bands(m, s_front, sx0 + 0.02, sx1 - 0.02, (pl + 0.1, 0.68, se - 0.03), holes=holes)
    lancet(m, s_front, *gw2, lit=True, lights=2, sharp=0.75)
    clock_z = se + 0.3
    _gable_bricks(m, s_front, smid, (sx1 - sx0) / 2 - 0.02, se, s_rise, holes=[(smid - 0.14, smid + 0.14, clock_z - 0.14, clock_z + 0.14)], seed=85)
    ind.clock_face(m, s_front, smid, clock_z, r=0.1)
    for (x, y, dx, dy) in ((sx0, sy0, 1, 1), (sx1, sy0, -1, 1)):
        quoins(x + 0.02 * dx, y + 0.02, pl, se, m["dressing"], dx=dx, dy=dy, long=0.12, short=0.07, course=0.1, seed=86)
    s_root = mdl._root(smid, (sy0 + sy1) / 2, se, math.radians(90))
    tiled_gable(sy1 - sy0, sx1 - sx0, s_rise, (0, 0, 0), m["slate"], style="slate", overhang=0.07, thickness=0.04, end_mat=tint(m["brick"], 0.75), trim=m["team"], seed=87, parent=s_root)
    _gable_finial(m, smid, sy0 - 0.05, se + s_rise + 0.01)
    _cresting(m, (smid, sy0 + 0.05), (smid, sy1 - 0.1), se + s_rise + 0.03)
    ind.stack(m, sx1 - 0.2, -0.5, se + 0.2, se + s_rise + 0.25, w=0.18, seed=88)
    # The porch: a little gabled stone front with the doorway.
    p0, p1 = sy0 - 0.13, sy0
    box((0.5, p1 - p0 + 0.02, 0.62), (porch_u, (p0 + p1) / 2, 0.31), tint(m["dressing"], 0.9))
    porch = Wall("-y", p0)
    masonry(porch, porch_u - 0.25, porch_u + 0.25, 0.0, 0.6, m["dressing"], block=(0.16, 0.08), proud=0.012, holes=_door_holes(porch_u, 0.02, 0.22, 0.36, 0.55), seed=89)
    gothic_door(m, porch, porch_u, 0.02, w=0.22, h=0.36, sharp=0.55)
    p_root = mdl._root(porch_u, (p0 + p1) / 2 - 0.02, 0.62, math.radians(90))
    tiled_gable(p1 - p0 + 0.06, 0.5, 0.3, (0, 0, 0), m["slate"], style="slate", overhang=0.04, thickness=0.03, end_mat=m["dressing"], trim=m["dressing"], seed=90, parent=p_root)
    _gable_finial(m, porch_u, p0 - 0.04, 0.93)
    for u in (porch_u - 0.36, porch_u + 0.36):
        mdl._wall_banner(m, s_front, u, 0.98, w=0.12, h=0.4, out=0.02)

    # The tower at the corner of the quad.
    tx0, tx1, ty0, ty1, tt = -0.14, 0.42, -0.14, 0.42, 2.36
    tx, ty = (tx0 + tx1) / 2, (ty0 + ty1) / 2
    box((tx1 - tx0, ty1 - ty0, pl), (tx, ty, pl / 2), tint(m["dressing"], 0.85))
    box((tx1 - tx0 - 0.04, ty1 - ty0 - 0.04, tt - pl), (tx, ty, (tt + pl) / 2), tint(m["brick"], 0.75))
    t_front, t_side = Wall("-y", ty0 + 0.02), Wall("-x", tx0 + 0.02)
    stages = (0.95, 1.62)
    for wall, pwall, (a, b), seed in ((t_front, Wall("-y", ty0), (tx0, tx1), 91), (t_side, Wall("-x", tx0), (ty0, ty1), 92)):
        mid = (a + b) / 2
        masonry(pwall, a, b, 0.0, pl, m["dressing"], block=(0.2, 0.09), proud=0.016, seed=seed)
        holes = _lancet_holes(mid, 1.1, 0.13, 0.26) + _lancet_holes(mid, 1.76, 0.26, 0.26)
        if wall is t_front:
            holes += _door_holes(mid, pl, 0.22, 0.32)
        else:
            holes += _lancet_holes(mid, 0.45, 0.1, 0.2)
        ind.brickwork(m, wall, a + 0.02, b - 0.02, pl, tt, holes=holes, seed=seed + 5)
        _bands(m, wall, a + 0.02, b - 0.02, (pl + 0.1, 0.72, 1.3), holes=holes)
        for z in stages:
            wall.box(mid, z, b - a + 0.04, 0.05, 0.04, m["dressing"])
        lancet(m, wall, mid, 1.1, 0.13, 0.26, lit=wall is t_side)
        # The belfry: a pair of louvred lights.
        lancet(m, wall, mid, 1.76, 0.26, 0.26, lights=2, sharp=0.75)
        for k in range(5):
            wall.box(mid, 1.79 + k * 0.05, 0.25, 0.012, 0.03, m["timber"], out=-0.004, bevel=False)
        # Corbel table and parapet.
        for k in range(7):
            wall.box(a + 0.04 + (b - a - 0.08) * k / 6, tt - 0.04, 0.04, 0.06, 0.05, m["dressing"])
        wall.box(mid, tt + 0.01, b - a + 0.08, 0.04, 0.07, m["dressing"])
    gothic_door(m, t_front, tx, pl, w=0.22, h=0.32)
    lancet(m, t_side, ty, 0.45, 0.1, 0.2, lit=False)
    mdl._buttresses(m, t_front, (tx0 + 0.06,), pl, 1.6, mat="dressing", depth=0.1)
    mdl._buttresses(m, t_side, (ty0 + 0.06,), pl, 1.6, mat="dressing", depth=0.1)
    # Parapet with merlons, pinnacles at the corners, a slated cap.
    pz = tt + 0.03
    box((tx1 - tx0 + 0.06, ty1 - ty0 + 0.06, 0.1), (tx, ty, pz + 0.05), m["dressing"])
    for wall, (a, b) in ((Wall("-y", ty0 - 0.03), (tx0, tx1)), (Wall("-x", tx0 - 0.03), (ty0, ty1))):
        for k in range(4):
            wall.box(a + 0.09 + (b - a - 0.18) * k / 3, pz + 0.13, 0.07, 0.07, 0.06, m["dressing"], out=-0.06)
    for x, y in ((tx0 - 0.01, ty0 - 0.01), (tx1 + 0.01, ty0 - 0.01), (tx0 - 0.01, ty1 + 0.01), (tx1 + 0.01, ty1 + 0.01)):
        _pinnacle(m, x, y, pz + 0.1, h=0.44, r=0.045)
    tiled_hip(tx1 - tx0 - 0.12, ty1 - ty0 - 0.12, 0.52, (tx, ty, pz + 0.1), m["slate"], style="slate", overhang=0.02, ridge=0.0, thickness=0.03, trim=m["team"], seed=93)
    cylinder(0.018, 0.1, (tx, ty, pz + 0.66), m["cast_iron"], verts=8)
    mdl._flag(m, tx, ty, pz + 0.68, pole=0.42, w=0.36, h=0.21)

    # The quad: lawns either side of a flagged path, a memorial cross, a
    # clipped yew, benches and gas lamps.
    curb = tint(m["dressing"], 0.9)
    for (a0, a1, b0, b1) in ((-1.3, -0.58, -1.3, -0.04), (-0.42, 0.36, -1.3, -0.3)):
        box((a1 - a0, b1 - b0, 0.03), ((a0 + a1) / 2, (b0 + b1) / 2, 0.015), curb)
        box((a1 - a0 - 0.04, b1 - b0 - 0.04, 0.034), ((a0 + a1) / 2, (b0 + b1) / 2, 0.017), m["grass"])
    _memorial(m, -0.94, -0.67, s=0.85)
    _yew(m, -0.04, -0.78, seed=3)
    _yew(m, -1.12, -0.2, h=0.3, r=0.085, seed=4)
    mdl._bench(m, 0.25, -0.62, length=0.36, rot=math.radians(90))
    mdl._book_stack(m, 0.25, -0.56, z=0.15, n=3, seed=6)
    ind.gas_lamp(m, -0.4, -1.2, h=0.7)
    ind.gas_lamp(m, -0.62, -0.18, h=0.7)
    _bicycle(m, 0.32, -1.18, rot=math.radians(90), lean=-0.25)

    # The boundary: a low brick wall with railings, and gate piers.
    for a, b in (((-1.43, -1.43), (-0.6, -1.43)), ((-0.4, -1.43), (0.4, -1.43)), ((-1.43, -1.43), (-1.43, 0.06))):
        mdl._low_wall(m, a, b, h=0.14, mat="brick", cap="dressing", seed=int(10 * (a[0] + b[1])))
        _railing_on(m, a, b, 0.18)
    for x, y in ((-0.6, -1.43), (-0.4, -1.43), (-1.43, -1.43)):
        mdl._gate_pier(m, x, y, h=0.36, mat="dressing", finial="cone")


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
