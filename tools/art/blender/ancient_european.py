"""Antiquity's European buildings (era key `ancient`, the Ancient and
Classical Ages): the British, French and Russian empires' look before the Middle
Ages, a generic northern European Iron Age. Roundhouses of wattle and daub
under steep conical thatch, timber longhalls with carved, crossed gable
ends, palisades on earth banks, log stores, standing stones, a smithy
round a clay shaft furnace and a hill-fort gate for the barracks. Team
colour goes on banners, painted shields, cloth awnings and door hangings.

The builders keep the plain (medieval) buildings' footprints and their
layout's main parts where they were, so a building reads as the same one
in every era. `render_all` registers them under their plain names with the
era's key (`town_center_ancient`); see `render_all.py`, "Eras". Materials
are named `anc_eu_*`, because `kit.paint` keeps one material per name.
"""

import math
import random

import fields
import models as mdl
from kit import (
    MeshBuilder,
    Wall,
    box,
    cylinder,
    lumpy,
    paint,
    ring,
    sphere,
    tiled_gable,
    tint,
)
from mathutils import Vector

# Heights of the looks that stand taller than the plain ones (`render_all`).
TOPS = {}
# Portrait framing where the look differs: look-at target and framed size.
PORTRAIT_FRAMING = {}


def mats():
    """The buildings' palette plus the era's own materials."""
    m = mdl.BM()
    m.update(
        {
            "thatch": paint("anc_eu_thatch", (0.46, 0.33, 0.14), (0.27, 0.18, 0.07), scale=22),
            "thatch_old": paint("anc_eu_thatch_old", (0.38, 0.3, 0.17), (0.22, 0.17, 0.09), scale=22),
            "daub": paint("anc_eu_daub", (0.78, 0.6, 0.4), (0.6, 0.44, 0.27), scale=4),
            "daub_dark": paint("anc_eu_daub_dark", (0.42, 0.31, 0.2), (0.28, 0.2, 0.12), scale=5),
            "wattle": paint("anc_eu_wattle", (0.54, 0.41, 0.26), (0.36, 0.26, 0.15), scale=14),
            "oak": paint("anc_eu_oak", (0.34, 0.24, 0.15), (0.21, 0.15, 0.09), scale=10),
            "pole": paint("anc_eu_pole", (0.44, 0.32, 0.2), (0.28, 0.2, 0.12), scale=12),
            "earth": paint("anc_eu_earth", (0.42, 0.33, 0.22), (0.28, 0.21, 0.13), scale=6),
            "turf": paint("anc_eu_turf", (0.14, 0.22, 0.06), (0.08, 0.14, 0.035), scale=5),
            "granite": paint("anc_eu_granite", (0.58, 0.57, 0.53), (0.4, 0.4, 0.38), scale=5),
            "bronze": paint("anc_eu_bronze", (0.74, 0.52, 0.25), (0.5, 0.33, 0.14), roughness=0.4, metallic=0.6),
            "hide": paint("anc_eu_hide", (0.6, 0.46, 0.31), (0.42, 0.3, 0.19), scale=8),
            "clay": paint("anc_eu_clay", (0.62, 0.38, 0.23), (0.42, 0.25, 0.15), scale=6),
            "ochre": paint("anc_eu_ochre", (0.72, 0.42, 0.17), (0.52, 0.28, 0.1), scale=6),
            "chalk": paint("anc_eu_chalk", (0.88, 0.86, 0.8), (0.72, 0.7, 0.64), scale=6),
            "wool": paint("anc_eu_wool", (0.86, 0.82, 0.72), (0.7, 0.66, 0.56), scale=14),
            "soot": paint("anc_eu_soot", (0.2, 0.18, 0.16), (0.1, 0.09, 0.08), scale=6),
        }
    )
    return m


# Pieces -------------------------------------------------------------------------


def _ring_pts(cx, cy, r, z, n, jitter=None, phase=0.0, drop=None):
    pts = []
    for i in range(n):
        a = 2 * math.pi * i / n + phase
        rr = r + (jitter[i] if jitter else 0.0)
        pts.append((cx + rr * math.cos(a), cy + rr * math.sin(a), z + (drop[i] if drop else 0.0)))
    return pts


def cone_thatch(m, cx, cy, z_eave, r_eave, z_apex, courses=6, seg=32, seed=0, mat=None, knot=True, thick=0.07, phase=None):
    """A conical thatched roof: overlapping courses of straw from a ragged
    eave up to a bound top knot, the courses alternating a little in tone.
    With few `seg`ments it is a pyramid (4: square, set by `phase`)."""
    rng = random.Random(seed)
    straw = mat or m["thatch"]
    shades = [straw, tint(straw, 0.9), tint(straw, 1.06, warm=0.03), tint(straw, 0.95, warm=-0.02)]
    mb = MeshBuilder("cone_thatch")
    h = z_apex - z_eave
    ragged = 1.0 if seg > 8 else 0.0
    if phase is None:
        phase = math.pi / 4 if seg == 4 else 0.0
    # A pyramid's corners sit further out than its faces.
    reach = 1.0 / math.cos(math.pi / seg) if seg <= 8 else 1.0

    def at(t):
        return r_eave * reach * (1.0 - t), z_eave + h * t

    # The eave: a thick, ragged course of straw ends.
    t_eave = min(0.5, 0.2 / max(h, 0.2))
    r0, z0 = at(0.0)
    r1, z1 = at(t_eave)
    jit = [rng.uniform(-0.025, 0.025) * ragged for _ in range(seg)]
    drop = [rng.uniform(-0.02, 0.02) * ragged for _ in range(seg)]
    lower_out = _ring_pts(cx, cy, r0 + thick * 0.5, z0, seg, jit, phase, drop)
    upper_out = _ring_pts(cx, cy, r1 + thick * 0.15, z1, seg, None, phase)
    upper_in = _ring_pts(cx, cy, max(r1 - thick, 0.01), z1 - thick * 0.6, seg, None, phase)
    lower_in = _ring_pts(cx, cy, max(r0 - thick * 0.6, 0.01), z0 - thick * 0.5, seg, None, phase)
    mb.loft([lower_in, lower_out, upper_out, upper_in, lower_in], shades[0], smooth=ragged > 0, cap=False)
    # The body: one smooth cone, in bands of slightly different tone, and a
    # couple of courses standing a little proud where the thatcher worked.
    bands = max(2, courses // 2)
    for k in range(bands):
        ta = t_eave * 0.7 + (0.97 - t_eave * 0.7) * k / bands
        tb = t_eave * 0.7 + (0.97 - t_eave * 0.7) * (k + 1) / bands
        ra, za = at(ta)
        rb, zb = at(tb)
        mb.loft([_ring_pts(cx, cy, ra + thick * 0.1, za, seg, None, phase), _ring_pts(cx, cy, rb + thick * 0.1, zb, seg, None, phase)], shades[(k + 1) % len(shades)], smooth=ragged > 0, cap=False)
        if 0 < k and ragged:
            mb.loft([_ring_pts(cx, cy, ra + thick * 0.1, za - 0.012, seg, None, phase), _ring_pts(cx, cy, ra + thick * 0.32, za - 0.005, seg, None, phase), _ring_pts(cx, cy, ra + thick * 0.05, za + 0.04, seg, None, phase)], shades[k % len(shades)], smooth=True, cap=False)
    rt, zt = at(0.97)
    mb.loft([_ring_pts(cx, cy, rt + thick * 0.1, zt, seg, None, phase), _ring_pts(cx, cy, 0.01, z_apex + 0.02, seg, None, phase)], shades[1], smooth=ragged > 0)
    obj = mb.finish()
    if knot:
        kr = max(0.05, r_eave * 0.07)
        cylinder(kr, kr * 2.2, (cx, cy, z_apex + kr * 0.6), tint(straw, 0.8), verts=10, radius_top=kr * 0.55)
        for dz in (0.0, kr * 0.8):
            ring(kr * 0.95 - dz * 0.25, 0.01, (cx, cy, z_apex + kr * 0.1 + dz), m["rope"], segments=12)
    return obj


def round_wall(m, cx, cy, r, h, door=None, posts=0):
    """A roundhouse's wattle-and-daub wall: daub over the weave, a darker
    band where rain splashes up, and (`posts`) the wall posts showing.
    `door` is the angle the doorway faces."""
    cylinder(r, h, (cx, cy, h / 2), m["daub"], verts=40)
    cylinder(r + 0.012, 0.12, (cx, cy, 0.06), m["daub_dark"], verts=40)
    if posts:
        for i in range(posts):
            a = 2 * math.pi * (i + 0.5) / posts + (door or 0.0)
            cylinder(0.035, h, (cx + (r + 0.005) * math.cos(a), cy + (r + 0.005) * math.sin(a), h / 2), m["oak"], verts=6)


def _frame(x, y, a, z=0.0):
    """An empty at (x, y) turned to face `a` (local +X points that way)."""
    return mdl._root(x, y, z, a)


def door_hanging(m, parent, w, h, x=0.0, z0=0.0, fringe=True):
    """A team cloth hung over a doorway in local coordinates (facing +X):
    a dark opening, the cloth hooked aside a little, and a fringe."""
    box((0.02, w + 0.02, h), (x - 0.01, 0, z0 + h / 2), m["window"], parent=parent, bevel=False)
    box((0.016, w * 0.78, h * 0.92), (x + 0.01, -w * 0.1, z0 + h * 0.54), m["team"], parent=parent)
    box((0.016, w * 0.22, h * 0.5), (x + 0.012, w * 0.38, z0 + h * 0.72), m["team"], parent=parent, rot=(0.25, 0, 0))
    if fringe:
        box((0.02, w * 0.8, 0.04), (x + 0.02, -w * 0.1, z0 + h * 0.08), tint(m["wool"], 0.8), parent=parent)
    box((0.03, w + 0.08, 0.035), (x + 0.015, 0, z0 + h + 0.01), m["oak"], parent=parent)


def roundhouse(m, cx, cy, r, wall_h, rise, door_a=math.radians(-90), porch=True, seed=0, overhang=0.24, posts=0, mat=None, door_w=None):
    """A roundhouse: a low daub wall under a steep conical thatch reaching
    far down over it, a porch over a doorway hung with team cloth."""
    round_wall(m, cx, cy, r, wall_h, door=door_a, posts=posts)
    re = r + overhang
    ze = wall_h - overhang * 0.55
    cone_thatch(m, cx, cy, ze, re, ze + rise, seed=seed, mat=mat, courses=max(5, round(rise / 0.16)))
    root = _frame(cx + r * math.cos(door_a), cy + r * math.sin(door_a), door_a)
    dw = door_w or min(0.32, r * 0.42)
    dh = min(wall_h - 0.04, 0.5)
    door_hanging(m, root, dw, dh, x=0.0)
    if porch:
        depth = overhang + 0.12
        for s in (-1, 1):
            cylinder(0.035, ze + 0.02, (depth - 0.04, s * (dw / 2 + 0.07), (ze + 0.02) / 2), m["oak"], verts=7, parent=root)
        box((0.06, dw + 0.24, 0.06), (depth - 0.04, 0, ze + 0.02), m["oak"], parent=root)
        porch_root = mdl.empty("porch")
        porch_root.parent = root
        porch_root.location = (depth / 2 + 0.02, 0, ze + 0.04)
        tiled_gable(depth + 0.1, dw + 0.22, 0.26, (0, 0, 0), mat or m["thatch"], style="thatch", overhang=0.06, thickness=0.05, seed=seed + 3, parent=porch_root)
    return root


def _carved_finial(mb, base, dirv, mat, size=0.12):
    """A barge board's end carved into a hook curling out and down, like a
    beast's head, above a gable."""
    up = Vector((0, 0, 1))
    hz = Vector((dirv.x, dirv.y, 0.0))
    hz = hz.normalized() if hz.length > 1e-6 else Vector((0, 1, 0))
    pts = [base, base + dirv * size * 0.5, base + hz * size * 0.95 + up * size * 0.75, base + hz * size * 1.2 + up * size * 0.45, base + hz * size * 1.02 + up * size * 0.28]
    mb.tube(pts, size * 0.2, mat, sides=6, radius_end=size * 0.11)


def longhall(m, cx, cy, w, d, wall_h, rise, seed=0, along="x", ends=True, mat=None, wall="daub", over=0.2, post_every=0.36):
    """A timber longhall: wattle-and-daub walls between earth-fast oak
    posts under a steep thatched gable roof, its gable ends boarded and
    their barge boards crossed above the ridge into carved finials. The
    ridge runs along X (`along` "x", w along X) or Y (w along Y). Returns
    (long front wall, gable wall)."""
    W, D = (w, d) if along == "x" else (d, w)
    box((W, D, wall_h), (cx, cy, wall_h / 2), m[wall])
    box((W + 0.02, D + 0.02, 0.1), (cx, cy, 0.05), m["daub_dark"])
    nx, ny = max(1, round(W / post_every)), max(1, round(D / post_every))
    for k in range(nx + 1):
        for y in (cy - D / 2, cy + D / 2):
            box((0.07, 0.07, wall_h), (cx - W / 2 + W * k / nx, y, wall_h / 2), m["oak"])
    for k in range(ny + 1):
        for x in (cx - W / 2, cx + W / 2):
            box((0.07, 0.07, wall_h), (x, cy - D / 2 + D * k / ny, wall_h / 2), m["oak"])
    for side, plane, a, b in (("-y", cy - D / 2, cx - W / 2, cx + W / 2), ("-x", cx - W / 2, cy - D / 2, cy + D / 2), ("+y", cy + D / 2, cx - W / 2, cx + W / 2), ("+x", cx + W / 2, cy - D / 2, cy + D / 2)):
        Wall(side, plane).box((a + b) / 2, wall_h - 0.03, b - a + 0.08, 0.06, 0.045, m["oak"])  # wall plate
    roof = mdl._root(cx, cy, wall_h, 0.0 if along == "x" else math.pi / 2)
    straw = mat or m["thatch"]
    tiled_gable(w, d, rise, (0, 0, 0), straw, style="thatch", overhang=over, thickness=0.08, end_mat=m["oak"], seed=seed, parent=roof)
    if ends:
        mb = MeshBuilder("barge")
        hd = d / 2 + over
        for sx in (-1, 1):
            x = sx * (w / 2 + over + 0.035)
            for sy in (-1, 1):
                e = Vector((x, sy * hd, -0.06))
                top = Vector((x, 0.0, rise + 0.06))
                dirv = (top - e).normalized()
                end = top + dirv * 0.12
                mb.tube([e, end], 0.03, m["oak"], sides=5)
                _carved_finial(mb, end, dirv, m["oak"], size=0.14)
        mb.finish(parent=roof)
    if along == "x":
        return Wall("-y", cy - D / 2), Wall("-x", cx - W / 2)
    return Wall("-x", cx - W / 2), Wall("-y", cy - D / 2)


def palisade(m, pts, h=0.5, r=0.04, seed=0, rail=True, mat=None, z0=0.0):
    """Pointed stakes along a polyline of (x, y), each a little different,
    tied by rails behind."""
    rng = random.Random(seed)
    wood = mat or m["pole"]
    shades = [wood, tint(wood, 0.86), tint(wood, 1.1)]
    mb = MeshBuilder("palisade")
    for (ax, ay), (bx, by) in zip(pts, pts[1:]):
        ln = math.hypot(bx - ax, by - ay)
        n = max(1, round(ln / (2 * r * 1.05)))
        nx, ny = (by - ay) / ln, -(bx - ax) / ln
        for k in range(n):
            t = (k + 0.5) / n
            x, y = ax + (bx - ax) * t, ay + (by - ay) * t
            hh = h * rng.uniform(0.9, 1.08)
            rr = r * rng.uniform(0.85, 1.1)
            mat = rng.choice(shades)
            mb.tube([(x, y, z0 - 0.05), (x, y, z0 + hh)], rr, mat, sides=6)
            mb.tube([(x, y, z0 + hh), (x, y, z0 + hh + rr * 2.6)], rr, mat, sides=6, radius_end=0.004, smooth=False)
        if rail:
            for z in (z0 + h * 0.3, z0 + h * 0.75):
                mb.tube([(ax - nx * r * 1.6, ay - ny * r * 1.6, z), (bx - nx * r * 1.6, by - ny * r * 1.6, z)], 0.018, m["oak"], sides=5)
    return mb.finish()


def hurdle(m, a, b, h=0.3, stake=0.13, seed=0, mat=None):
    """A woven hurdle fence from a to b: hazel stakes with rods woven in and
    out between them."""
    rng = random.Random(seed)
    ax, ay = a
    bx, by = b
    ln = math.hypot(bx - ax, by - ay)
    n = max(2, round(ln / stake))
    ux, uy = (bx - ax) / ln, (by - ay) / ln
    nx, ny = -uy, ux
    weave = mat or m["wattle"]
    shades = [weave, tint(weave, 0.88), tint(weave, 1.08)]
    mb = MeshBuilder("hurdle")
    for k in range(n + 1):
        x, y = ax + ux * ln * k / n, ay + uy * ln * k / n
        mb.tube([(x, y, 0.0), (x, y, h + 0.04)], 0.013, m["pole"], sides=5)
    rows = max(3, round(h / 0.05))
    for j in range(rows):
        z = 0.03 + (h - 0.03) * (j + 0.5) / rows
        pts = []
        for k in range(n * 2 + 1):
            t = k / (2 * n)
            off = (0.014 if (k // 2 + j) % 2 else -0.014) if k % 2 == 0 else 0.0
            pts.append((ax + ux * ln * t + nx * off, ay + uy * ln * t + ny * off, z + rng.uniform(-0.004, 0.004)))
        mb.tube(pts, 0.016, rng.choice(shades), sides=5)
    return mb.finish()


def earth_bank(m, a, b, w=0.4, h=0.3, seed=0):
    """A rampart of earth along a to b, grassed over."""
    ax, ay = a
    bx, by = b
    ln = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    bank = sphere(1.0, ((ax + bx) / 2, (ay + by) / 2, -h * 0.2), m["turf"], scale=(ln / 2 + w * 0.25, w / 2, h * 1.2), subdiv=3)
    bank.rotation_euler = (0, 0, ang)
    lumpy(bank, strength=0.035, size=0.25, seed=seed)
    return bank


def standing_stone(m, x, y, h=0.6, w=0.14, seed=0, rot=0.0, mat=None, lean=0.0):
    """A rough standing stone, broader than it is thick."""
    stone = sphere(1.0, (x, y, h * 0.42), mat or m["granite"], scale=(w, w * 0.65, h * 0.55), subdiv=3)
    stone.rotation_euler = (lean, 0, rot)
    lumpy(stone, strength=w * 0.22, size=w * 1.2, seed=seed)
    return stone


def shield(m, x, y, z, a, r=0.11, tilt=0.0, oval=True):
    """A painted team shield, oval with a wooden spine and a bronze boss,
    its face turned toward angle `a`, leaned back by `tilt`."""
    root = mdl._root(x, y, z, a)
    face = mdl.empty("shield_face")
    face.parent = root
    face.rotation_euler = (0, -tilt, 0)
    sy, sz = (r, r * 1.45) if oval else (r, r)
    # Discs turned to face +X: their local X is world -Z, local Y world Y.
    disc = cylinder(1.0, 0.022, (0, 0, 0), m["team"], verts=24, rot=(0, math.radians(90), 0), parent=face)
    disc.scale = (sz, sy, 1.0)
    rim = ring(1.0, 0.07, (0.004, 0, 0), m["hide"], rot=(0, math.radians(90), 0), parent=face, segments=24)
    rim.scale = (sz, sy, 0.12)
    if oval:
        box((0.02, 0.022, sz * 1.7), (0.016, 0, 0), m["oak"], parent=face)
    sphere(r * 0.3, (0.018, 0, 0), m["bronze"], scale=(0.6, 1.0, 1.3 if oval else 1.0), subdiv=1, parent=face)
    return root


def banner_pole(m, x, y, h=1.6, w=0.26, bh=0.42, finial="disc", facing=-math.pi / 2):
    """A tall pole with a crossbar and a hanging team banner (facing
    `facing`), crowned with a bronze finial."""
    cylinder(0.026, h, (x, y, h / 2), m["pole"], verts=8)
    root = _frame(x, y, facing)
    box((0.025, w + 0.1, 0.025), (0.03, 0, h - 0.1), m["oak"], parent=root)
    box((0.016, w, bh - 0.06), (0.045, 0, h - 0.1 - bh / 2), m["team"], parent=root)
    for s in (-1, 1):  # two tails
        box((0.016, w / 2 - 0.01, 0.1), (0.045, s * w / 4, h - 0.1 - bh + 0.01), m["team"], rot=(-s * 0.35, 0, 0), parent=root)
    box((0.02, w, 0.025), (0.055, 0, h - 0.16), m["bronze"], parent=root, bevel=False)
    if finial == "disc":
        cylinder(0.08, 0.016, (0, 0, h + 0.08), m["bronze"], verts=16, rot=(0, math.radians(90), 0), parent=root)
        ring(0.055, 0.008, (0.01, 0, h + 0.08), tint(m["bronze"], 0.75), rot=(0, math.radians(90), 0), parent=root, segments=14)
    elif finial == "horns":
        mb = MeshBuilder("horns")
        for s in (-1, 1):
            mb.tube([(0, 0, h - 0.02), (0, s * 0.07, h + 0.05), (0, s * 0.1, h + 0.16)], 0.016, m["bronze"], sides=6, radius_end=0.004)
        mb.finish(parent=root)
    else:
        sphere(0.035, (0, 0, h + 0.03), m["bronze"], subdiv=1, parent=root)
    return root


def pennant_pole(m, x, y, h=1.1):
    """A plain pole with a team streamer: ownership at a glance."""
    cylinder(0.02, h, (x, y, h / 2), m["pole"], verts=8)
    sphere(0.028, (x, y, h + 0.01), m["bronze"], subdiv=1)
    box((0.025, 0.28, 0.17), (x, y + 0.14, h - 0.11), m["team"])
    box((0.025, 0.16, 0.1), (x, y + 0.34, h - 0.13), m["team"], rot=(0.25, 0, 0))


def carved_post(m, x, y, h=0.9, r=0.06, head=True):
    """A carved wooden post: bands cut round it with ochre in the grooves,
    and a rough-hewn head with chalk eyes looking toward -Y."""
    cylinder(r, h, (x, y, h / 2), m["oak"], verts=10)
    for k in range(3):
        ring(r + 0.002, 0.011, (x, y, h * (0.35 + 0.17 * k)), m["ochre"], segments=12)
    if head:
        sphere(r * 1.25, (x, y, h + r * 0.6), m["oak"], scale=(1, 0.9, 1.2), subdiv=2)
        for s in (-1, 1):
            sphere(r * 0.24, (x + s * r * 0.45, y - r * 1.02, h + r * 0.8), m["chalk"], subdiv=1)


def tripod_cauldron(m, x, y, fire=True):
    """A bronze cauldron on a chain from a pole tripod, over a fire."""
    glow, hot = mdl._glow()
    for a in (0.4, 2.5, 4.6):
        mdl.stretch(mdl.rod(0.016, m["pole"]), (x + 0.2 * math.cos(a), y + 0.2 * math.sin(a), 0.0), (x, y, 0.62))
    cylinder(0.004, 0.24, (x, y, 0.5), m["iron"], verts=4)
    sphere(0.11, (x, y, 0.3), m["bronze"], scale=(1, 1, 0.75), subdiv=2)
    ring(0.1, 0.012, (x, y, 0.36), tint(m["bronze"], 0.8), segments=14)
    cylinder(0.088, 0.01, (x, y, 0.365), m["soot"], verts=12)
    if fire:
        for k in range(5):
            a = k * 1.3
            box((0.16, 0.03, 0.03), (x + 0.05 * math.cos(a), y + 0.05 * math.sin(a), 0.02), m["bark"], rot=(0, 0, a))
        sphere(0.07, (x, y, 0.05), glow, scale=(1.2, 1.2, 0.7), subdiv=1)
        sphere(0.035, (x, y, 0.09), hot, subdiv=1)
    hearth_ring(m, x, y, 0.16)


def hearth_ring(m, x, y, r, n=7):
    for k in range(n):
        a = 2 * math.pi * k / n
        stone = sphere(0.04, (x + r * math.cos(a), y + r * math.sin(a), 0.015), m["granite"], subdiv=1, smooth=False)
        stone.scale = (1, 1, 0.6)


def basket(m, x, y, r=0.09, h=0.14, fill=None, z=0.0):
    """A round wicker basket, heaped with `fill`."""
    cylinder(r * 0.85, h, (x, y, z + h / 2), m["wattle"], verts=12, radius_top=r)
    for k in range(3):
        ring(r * (0.88 + 0.12 * (k + 0.5) / 3), 0.007, (x, y, z + h * (k + 0.5) / 3), tint(m["wattle"], 0.8), segments=12)
    if fill is not None:
        pile = sphere(r * 0.9, (x, y, z + h - 0.01), fill, scale=(1, 1, 0.45), subdiv=2)
        lumpy(pile, strength=0.01, size=0.03, seed=int(abs(x) * 100 + abs(y) * 31))


def quern(m, x, y):
    """A beehive quern: two round stones, a wooden handle in the top one."""
    cylinder(0.1, 0.07, (x, y, 0.035), m["granite"], verts=14)
    sphere(0.09, (x, y, 0.08), m["granite"], scale=(1, 1, 0.75), subdiv=2)
    cylinder(0.012, 0.12, (x + 0.06, y, 0.16), m["oak"], verts=5, rot=(0, 0.6, 0))


def storage_pit(m, x, y, r=0.13):
    """A grain pit sealed under a low dome of clay."""
    s = sphere(r, (x, y, 0.0), m["clay"], scale=(1, 1, 0.45), subdiv=2)
    lumpy(s, strength=0.01, size=0.05, seed=int(abs(x) * 50))
    ring(r * 0.98, 0.012, (x, y, 0.005), m["earth"], segments=14)


def log(m, a, b, r=0.07):
    """A round log from a to b, its cut ends pale."""
    a, b = Vector(a), Vector(b)
    d = (b - a).normalized()
    mdl.stretch(mdl.rod(r, m["bark"], verts=9), a, b)
    ends = tint(m["wood"], 1.35, warm=0.06)
    mdl.stretch(mdl.rod(r * 0.88, ends, verts=9), b - d * 0.004, b + d * 0.008)
    mdl.stretch(mdl.rod(r * 0.88, ends, verts=9), a + d * 0.004, a - d * 0.008)


def log_pile(m, x, y, length=0.7, rows=(3, 2, 1), r=0.08, rot=0.0):
    """Round logs stacked in a pyramid along X (turned by `rot`)."""
    ca, sa = math.cos(rot), math.sin(rot)
    for level, count in enumerate(rows):
        for k in range(count):
            off = (k - (count - 1) / 2) * (2 * r + 0.006)
            z = r + level * r * 1.72
            px, py = x - sa * off, y + ca * off
            jit = 0.02 * ((k + level) % 3 - 1)
            log(m, (px - ca * (length / 2 + jit), py - sa * (length / 2 + jit), z), (px + ca * (length / 2 - jit), py + sa * (length / 2 - jit), z), r)


def ground(m, half_x, half_y=None):
    """Trodden earth under the building, its footprint and no further."""
    return mdl.dirt_patch(half_x, half_y if half_y is not None else half_x, mat=m["dirt"])


def sheep(m, x, y, rot=0.0, s=1.0):
    """A small dark-faced sheep."""
    root = mdl._root(x, y, 0.0, rot)
    root.scale = (s, s, s)
    body = sphere(0.1, (0, 0, 0.13), m["wool"], scale=(1.35, 0.9, 0.85), subdiv=2, parent=root)
    lumpy(body, strength=0.012, size=0.03, seed=int(abs(x) * 77 + abs(y) * 13))
    sphere(0.045, (0.14, 0, 0.17), m["soot"], scale=(1.3, 0.8, 0.85), subdiv=1, parent=root)
    for dx in (-0.07, 0.07):
        for dy in (-0.04, 0.04):
            cylinder(0.012, 0.09, (dx, dy, 0.045), m["soot"], verts=5, parent=root)
    return root


def raised_store(m, x, y, w, h_floor, seed=0, roof_rise=0.55, door=True):
    """A four-post store raised off the ground: a wattle box on a plank
    floor, a thatched pyramid roof, a notched log ladder to its door."""
    for dx in (-1, 1):
        for dy in (-1, 1):
            cylinder(0.04, h_floor, (x + dx * w * 0.4, y + dy * w * 0.4, h_floor / 2), m["oak"], verts=7)
    box((w + 0.06, w + 0.06, 0.05), (x, y, h_floor + 0.025), m["oak"])
    bh = w * 0.62
    box((w, w, bh), (x, y, h_floor + 0.05 + bh / 2), m["wattle"])
    for k in range(6):  # the weave showing in bands
        z = h_floor + 0.08 + bh * k / 6
        for side, plane, u in (("-y", y - w / 2, x), ("-x", x - w / 2, y)):
            Wall(side, plane).box(u, z, w, 0.022, 0.012, tint(m["wattle"], 0.8), bevel=False)
    top = h_floor + 0.05 + bh
    cone_thatch(m, x, y, top - 0.06, w * 0.5 + 0.14, top + roof_rise, seg=4, courses=3, seed=seed, knot=False)
    if door:
        front = Wall("-y", y - w / 2)
        front.box(x, h_floor + 0.05 + bh * 0.45, w * 0.36, bh * 0.7, 0.02, m["team"])
        lad = mdl._root(x, y - w / 2 - h_floor * 0.3, 0.0, 0.0)
        lad.rotation_euler = (-math.atan2(h_floor * 0.3, h_floor), 0, 0)
        box((0.08, 0.06, h_floor * 1.1), (0, 0, h_floor * 0.55), m["pole"], parent=lad)
        for k in range(3):
            box((0.09, 0.03, 0.02), (0, -0.03, 0.1 + k * h_floor * 0.3), tint(m["pole"], 0.7), parent=lad, bevel=False)


def loom(m, x, y, rot=0.0):
    """A warp-weighted loom leaning on its frame, team cloth half woven,
    clay weights hanging in a row. Faces local -X before `rot`."""
    root = mdl._root(x, y, 0.0, rot)
    for s in (-1, 1):
        box((0.04, 0.04, 0.85), (0.0, s * 0.24, 0.42), m["pole"], parent=root, rot=(0, -0.2, 0))
    box((0.04, 0.6, 0.04), (-0.08, 0, 0.82), m["pole"], parent=root)
    box((0.012, 0.44, 0.34), (-0.06, 0, 0.62), m["team"], parent=root, rot=(0, -0.2, 0))
    for k in range(9):
        dy = -0.2 + 0.05 * k
        sphere(0.022, (0.03, dy, 0.17), m["clay"], subdiv=1, parent=root)


# Buildings ----------------------------------------------------------------------


def town_center():
    """A chieftain's steading: a great roundhouse under a steep cone of
    thatch, its porch hung with the team cloth, inside a palisade with a
    gate whose lintel bears a painted shield. In the yard a smaller house,
    a granary on posts, a loom with team cloth on it, a cauldron over the
    hearth, a quern, grain pits, a log pile and the chief's standard."""
    m = mats()
    ground(m, 2.0)
    roundhouse(m, 0.15, 0.25, 1.02, 0.72, 2.05, door_a=math.radians(-100), seed=1, overhang=0.3, posts=14, door_w=0.36)
    banner_pole(m, -0.55, -0.85, h=2.6, w=0.34, bh=0.62, finial="horns")
    roundhouse(m, -1.28, 1.2, 0.42, 0.46, 0.95, door_a=math.radians(-60), seed=2, overhang=0.16, porch=False)
    raised_store(m, 1.3, 1.25, 0.56, 0.5, seed=3)
    e = 1.9
    palisade(m, [(-0.42, -e), (-e, -e), (-e, e), (e, e), (e, -e), (0.42, -e)], h=0.46, seed=4)
    for s in (-1, 1):
        carved_post(m, s * 0.42, -e, h=0.95, r=0.06, head=False)
    box((1.0, 0.1, 0.1), (0, -e, 0.93), m["oak"])
    shield(m, 0.0, -e - 0.06, 0.78, -math.pi / 2, r=0.1)
    tripod_cauldron(m, 0.95, -0.95)
    loom(m, -1.35, -0.55, rot=math.radians(90))
    quern(m, -1.0, -1.35)
    basket(m, -0.78, -1.45, fill=m["wheat"])
    log_pile(m, 1.55, 0.05, length=0.6, rows=(3, 2), r=0.07, rot=math.pi / 2)
    mdl._cart(m, 1.25, -1.45, rot=math.radians(160), load="hay", seed=3)
    storage_pit(m, 0.6, -1.2, r=0.11)
    storage_pit(m, 0.35, -1.45, r=0.1)


# Farm -----------------------------------------------------------------------------

# Where the farmstead stands, in the field's front corner: no crop there.
_STEADING_PLOT = (-1.42, -0.6, -1.42, -0.6)
# Stooks at harvest, clear of the workers' spots (about (-1.0, 0.65) and
# (0.55, -1.0)) and of the farmstead.
_STOOKS = ((0.05, 0.05), (0.95, 0.8), (-0.2, 1.05), (1.05, -0.3), (-1.05, 0.0), (0.4, -0.45), (0.6, 0.35), (-0.4, -0.2))


class _Unsown:
    """Takes a plant's parts and keeps none: a plant on a bare plot still
    draws its random numbers, so every other plant grows as on the plain
    farm."""

    def tube(self, *args, **kwargs):
        pass

    blade = spindle = bead = tube


def _field(stage, h, soil, bare):
    grow = fields.wheat
    unsown = _Unsown()

    def wheat(plants, rng, base, st):
        skip = any(x0 <= base.x <= x1 and y0 <= base.y <= y1 for x0, x1, y0, y1 in bare)
        grow(unsown if skip else plants, rng, base, st)

    fields.wheat = wheat
    try:
        fields.wheat_field(stage, -h + 0.12, h - 0.12, -h + 0.16, h - 0.14, seed=11, soil=soil, stooks=_STOOKS)
    finally:
        fields.wheat = grow


def farm(stage="ripe"):
    """The plain farm's wheat field at one stage of its season, inside
    woven hurdles, with a little farmstead in its front corner: a
    roundhouse hung with the team cloth, a grain pit, a quern and a basket;
    the season's tools lie by it."""
    m = mats()
    h = mdl.FARM_HALF
    ground(m, h)
    box((2 * h - 0.1, 2 * h - 0.1, 0.04), (0, 0, 0.02), m["soil"])
    soil = fields.soil_material("field_soil", (0.25, 0.18, 0.11), (0.13, 0.09, 0.055))
    if stage == fields.PIGS:
        fields.pig_pen(-h + 0.12, h - 0.12, -h + 0.16, h - 0.14, seed=11, clear=(_STEADING_PLOT,))
    else:
        _field(stage, h, soil, (_STEADING_PLOT,))
    e = h - 0.06
    hurdle(m, (-e, -0.6), (-e, e), h=0.24, seed=1)
    hurdle(m, (-e, e), (e, e), h=0.24, seed=2)
    hurdle(m, (e, e), (e, -e), h=0.24, seed=3)
    hurdle(m, (0.25, -e), (e, -e), h=0.24, seed=4)
    hurdle(m, (-0.6, -e), (-0.25, -e), h=0.24, seed=5)
    # A hurdle propped open as the gate.
    gate = mdl._root(-0.25, -e, 0.0, math.radians(-55))
    for k in range(4):
        box((0.48, 0.022, 0.022), (0.24, 0, 0.05 + k * 0.055), m["wattle"], parent=gate)
    for dx in (0.02, 0.24, 0.46):
        box((0.025, 0.025, 0.26), (dx, 0, 0.13), m["pole"], parent=gate)
    # The farmstead.
    roundhouse(m, -1.02, -1.02, 0.3, 0.3, 0.52, door_a=math.radians(-135), porch=False, seed=11, overhang=0.12)
    storage_pit(m, -0.6, -1.26, r=0.1)
    quern(m, -1.3, -0.56)
    if stage in ("tilled", "sprouting"):
        basket(m, -0.7, -0.82, r=0.08, h=0.12, fill=m["wheat"])
        _ard(m, -0.62, -1.02, rot=math.radians(30))
    else:
        basket(m, -0.7, -0.82, r=0.08, h=0.12, fill=m["straw"])
        cylinder(0.01, 0.5, (-0.66, -1.08, 0.05), m["pole"], verts=5, rot=(0, math.radians(84), 0.5))  # a sickle's
        box((0.1, 0.012, 0.02), (-0.43, -0.95, 0.07), m["iron"], rot=(0, 0, 0.9))
    cylinder(0.02, 0.62, (0.25, -e, 0.31), m["pole"], verts=7)
    box((0.02, 0.24, 0.15), (0.25, -e + 0.13, 0.52), m["team"])
    box((0.02, 0.12, 0.1), (0.25, -e + 0.3, 0.5), m["team"], rot=(0.3, 0, 0))


def _ard(m, x, y, rot=0.0):
    """A wooden ard: a crooked beam and stilt with a pointed share."""
    root = mdl._root(x, y, 0.0, rot)
    mb = MeshBuilder("ard")
    mb.tube([(-0.32, 0, 0.03), (-0.05, 0, 0.1), (0.25, 0, 0.18)], 0.018, m["pole"], sides=5)
    mb.tube([(-0.12, 0, 0.0), (-0.06, 0, 0.12), (-0.02, 0, 0.3)], 0.016, m["oak"], sides=5)
    mb.tube([(-0.12, 0, 0.0), (-0.3, 0, 0.015)], 0.016, tint(m["oak"], 0.8), sides=5, radius_end=0.004)
    mb.finish(parent=root)


# Lumber camp ----------------------------------------------------------------------


def lumber_camp():
    """A log store under a lean-to of thatch on forked posts, a felled
    trunk on rollers, a chopping stump with an axe in it, split billets,
    wedges and a team streamer."""
    m = mats()
    ground(m, 1.0)
    # The log store: a thatched roof on forked posts, open all round.
    x, y, w, d = 0.2, 0.45, 1.05, 0.66
    hh = 0.5
    for px in (x - w / 2, x, x + w / 2):
        for py in (y - d / 2, y + d / 2):
            cylinder(0.04, hh, (px, py, hh / 2), m["oak"], verts=7)
            for s in (-1, 1):  # the fork
                cylinder(0.016, 0.09, (px, py + s * 0.022, hh + 0.02), m["oak"], verts=5, rot=(-s * 0.4, 0, 0))
    for py in (y - d / 2, y + d / 2):
        box((w + 0.16, 0.06, 0.06), (x, py, hh), m["pole"])
    roof = mdl._root(x, y, hh + 0.02, 0.0)
    tiled_gable(w + 0.04, d, 0.4, (0, 0, 0), m["thatch_old"], style="thatch", overhang=0.13, thickness=0.07, seed=21, parent=roof)
    log_pile(m, x, y + 0.02, length=0.95, rows=(3, 2), r=0.085)
    # The yard.
    log(m, (-0.85, -0.2, 0.12), (0.05, -0.55, 0.12), r=0.1)
    for t in (0.2, 0.75):
        log(m, (-0.85 + 0.9 * t - 0.05, -0.2 - 0.35 * t - 0.12, 0.03), (-0.85 + 0.9 * t + 0.05, -0.2 - 0.35 * t + 0.12, 0.03), r=0.03)
    mdl._chopping_block(m, 0.5, -0.55)
    mdl._woodpile(m, -0.55, 0.45, length=0.45, rows=3, rot=math.pi / 2, seed=4)
    mdl._wood_chips(m, 0.5, -0.5, seed=3)
    for k, (dx, dy) in enumerate(((0.12, 0.0), (0.2, 0.08))):
        box((0.05, 0.03, 0.11), (-0.35 + dx, -0.42 + dy, 0.17), m["oak"], rot=(0.3, 0.2 * k, 0))  # wedges in the trunk
    cylinder(0.12, 0.1, (-0.25, -0.85, 0.05), m["bark"], verts=12)  # a stump
    cylinder(0.11, 0.01, (-0.25, -0.85, 0.1), tint(m["wood"], 1.3, warm=0.05), verts=12)
    pennant_pole(m, 0.85, -0.85)


# Mine -------------------------------------------------------------------------------


def mine():
    """A shaft into a rocky mound framed with rough round logs, wicker
    baskets of stone, a wooden sledge loaded with blocks, antler picks and
    a torch, and a team streamer."""
    m = mats()
    ground(m, 1.0)
    mdl._mine_mound(m, seed=5)
    y = -0.25
    box((0.46, 0.3, 0.56), (0, y + 0.1, 0.28), m["window"], bevel=False)  # the dark mouth
    for k, dy in enumerate((0.14, 0.05)):
        mat = tint(m["oak"], 0.5 + 0.2 * k)
        for x in (-0.2, 0.2):
            cylinder(0.035, 0.55, (x, y + dy, 0.27), mat, verts=6)
        cylinder(0.035, 0.5, (0, y + dy, 0.55), mat, verts=6, rot=(0, math.radians(90), 0))
    mb = MeshBuilder("adit")
    for s in (-1, 1):  # crooked posts, leaning in
        mb.tube([(s * 0.27, y, 0.0), (s * 0.255, y - 0.01, 0.35), (s * 0.24, y, 0.66)], 0.05, m["oak"], sides=7)
    mb.tube([(-0.42, y - 0.01, 0.68), (0.0, y - 0.03, 0.7), (0.42, y - 0.01, 0.66)], 0.055, m["oak"], sides=7)
    mb.finish()
    shield(m, 0.0, y - 0.07, 0.72, -math.pi / 2, r=0.07, oval=False)
    # A torch in a bracket beside the mouth.
    glow, hot = mdl._glow()
    cylinder(0.015, 0.22, (0.34, y - 0.08, 0.5), m["pole"], verts=5, rot=(0.3, 0, 0))
    sphere(0.035, (0.34, y - 0.12, 0.62), glow, scale=(1, 1, 1.4), subdiv=1)
    sphere(0.02, (0.34, y - 0.12, 0.6), hot, subdiv=1)
    # The sledge, its runners turned up at the front, loaded with blocks.
    sl = mdl._root(-0.02, -0.68, 0.0, math.radians(90))
    mb = MeshBuilder("sledge")
    for dy in (-0.11, 0.11):
        mb.tube([(-0.22, dy, 0.02), (0.18, dy, 0.02), (0.26, dy, 0.08)], 0.018, m["oak"], sides=5)
    mb.finish(parent=sl)
    box((0.4, 0.28, 0.025), (0, 0, 0.05), m["pole"], parent=sl)
    for k, (dx, dy) in enumerate(((-0.1, -0.05), (0.08, 0.06), (0.0, 0.0))):
        box((0.12, 0.11, 0.09), (dx, dy, 0.11 + 0.06 * (k == 2)), m["cut_stone"], rot=(0, 0, k * 0.4), parent=sl)
    basket(m, -0.6, -0.15, r=0.1, h=0.15, fill=m["rock"])
    basket(m, -0.75, 0.08, r=0.09, h=0.14, fill=m["cut_stone"])
    basket(m, 0.55, -0.62, r=0.09, h=0.13)
    mdl._ore_heap(m, 0.62, -0.42, seed=15, radius=0.17)
    mdl._boulders(m, seed=14, spots=((-0.75, -0.75, 0.08), (0.8, -0.1, 0.09)))
    for k, a in enumerate((0.4, 1.1)):  # antler picks on the ground
        mb = MeshBuilder("antler")
        bx, by = -0.4 + 0.1 * k, -0.82 + 0.05 * k
        mb.tube([(bx, by, 0.02), (bx + 0.2 * math.cos(a), by + 0.2 * math.sin(a), 0.03)], 0.016, m["chalk"], sides=5)
        mb.tube([(bx + 0.03 * math.cos(a), by + 0.03 * math.sin(a), 0.025), (bx + 0.03 * math.cos(a) - 0.08 * math.sin(a), by + 0.03 * math.sin(a) + 0.08 * math.cos(a), 0.03)], 0.012, m["chalk"], sides=5, radius_end=0.004)
        mb.finish()
    pennant_pole(m, 0.55, 0.55, 1.2)


# Granary --------------------------------------------------------------------------


def granary():
    """A wattle granary raised on four oak posts against damp and rats,
    under a thatched pyramid, its door hung with team cloth and reached by
    a notched log ladder; grain pits sealed with clay, baskets and stooks
    before it."""
    m = mats()
    ground(m, 1.0)
    raised_store(m, 0.08, 0.28, 0.86, 0.34, seed=51, roof_rise=0.5)
    storage_pit(m, -0.55, -0.45, r=0.13)
    storage_pit(m, -0.25, -0.7, r=0.11)
    storage_pit(m, -0.7, -0.05, r=0.1)
    basket(m, 0.45, -0.55, fill=m["wheat"])
    basket(m, 0.62, -0.4, r=0.08, h=0.12, fill=m["wheat"])
    mdl._stook(m, 0.72, -0.75, seed=1)
    mdl._stook(m, 0.5, -0.8, seed=2)
    quern(m, -0.75, 0.45)
    pennant_pole(m, 0.85, 0.85)


# Lumber mill ----------------------------------------------------------------------


def lumber_mill():
    """A carpenter's yard: a small timber hall with carved gable ends, a
    saw pit with a log over it and the long saw in the cut, a pole lathe
    on its sapling spring, sawn planks and split billets."""
    m = mats()
    ground(m, 1.0)
    front, gable = longhall(m, 0.18, 0.45, 1.08, 0.78, 0.42, 0.5, seed=54, over=0.14, post_every=0.3)
    door = _frame(0.38, 0.45 - 0.39, -math.pi / 2)
    door_hanging(m, door, 0.22, 0.34)
    # The saw pit: a dark trench, bearers across it, a squared log on them.
    px, py = -0.05, -0.5
    box((0.95, 0.26, 0.02), (px, py, 0.005), m["window"], bevel=False)
    for s in (-1, 1):
        box((0.97, 0.05, 0.06), (px, py + s * 0.15, 0.03), m["earth"])
    for dx in (-0.3, 0.3):
        box((0.06, 0.44, 0.06), (px + dx, py, 0.06), m["oak"])
    box((0.9, 0.13, 0.12), (px - 0.05, py, 0.15), tint(m["wood"], 1.1))
    box((0.02, 0.025, 0.55), (px + 0.12, py, 0.25), m["iron"], bevel=False)  # the pit saw
    box((0.03, 0.22, 0.03), (px + 0.12, py, 0.5), m["pole"])
    # The pole lathe: a bed on legs, a sapling bent over it as the spring.
    lx, ly = -0.68, 0.1
    for dy in (-0.15, 0.15):
        box((0.04, 0.04, 0.3), (lx, ly + dy, 0.15), m["pole"])
    box((0.05, 0.4, 0.04), (lx, ly, 0.3), m["oak"])
    mb = MeshBuilder("spring")
    mb.tube([(lx + 0.05, ly + 0.45, 0.0), (lx + 0.02, ly + 0.3, 0.55), (lx, ly + 0.0, 0.72), (lx, ly - 0.12, 0.7)], 0.02, m["pole"], sides=5, radius_end=0.008)
    mb.finish()
    cylinder(0.003, 0.4, (lx, ly - 0.05, 0.5), m["rope"], verts=4)
    cylinder(0.025, 0.16, (lx, ly - 0.05, 0.33), tint(m["wood"], 1.3), verts=8, rot=(math.radians(90), 0, 0))
    mdl._planks(m, 0.62, -0.62, levels=3, length=0.55)
    mdl._woodpile(m, -0.55, -0.82, length=0.4, rows=2, seed=7)
    mdl._sawdust(m, 0.18, -0.82, seed=2)
    pennant_pole(m, 0.85, 0.85)


# Smelter --------------------------------------------------------------------------


def shaft_furnace(m, x, y, h=0.85, r=0.2):
    """A clay shaft furnace: a tapering chimney of clay, sooted at its top,
    an arched tapping hole glowing at its foot toward -Y, slag run out."""
    glow, hot = mdl._glow()
    body = cylinder(r, h, (x, y, h / 2), m["clay"], verts=16, radius_top=r * 0.6)
    lumpy(body, strength=0.012, size=0.06, seed=5)
    cylinder(r * 0.62, 0.12, (x, y, h - 0.05), m["soot"], verts=16, radius_top=r * 0.6)
    cylinder(r * 0.45, 0.02, (x, y, h + 0.005), hot, verts=12)
    for k in range(3):  # binding hoops of withy
        ring(r * (1 - 0.4 * (0.25 + 0.25 * k)) + 0.006, 0.01, (x, y, h * (0.25 + 0.25 * k)), m["wattle"], segments=16)
    box((0.12, 0.05, 0.1), (x, y - r + 0.02, 0.07), glow)
    cylinder(0.06, 0.05, (x, y - r + 0.02, 0.12), glow, verts=12, rot=(math.radians(90), 0, 0))
    sphere(0.08, (x - 0.02, y - r - 0.12, 0.0), m["soot"], scale=(1.4, 1.0, 0.35), subdiv=2)
    sphere(0.045, (x, y - r - 0.06, 0.01), glow, scale=(1.3, 1.0, 0.4), subdiv=1)


def smelter():
    """A smithy: a clay shaft furnace glowing at its foot, skin bellows at
    its side, an open smithy shed under thatch with an anvil stone and a
    quench trough, a charcoal clamp smouldering under turf, ore heaped up
    and iron blooms."""
    m = mats()
    ground(m, 1.0)
    shaft_furnace(m, -0.12, -0.25, h=0.88, r=0.21)
    for k, dx in enumerate((-0.42, -0.3)):  # skin bellows, nozzles to the furnace
        sphere(0.07, (dx, -0.5 + 0.08 * k, 0.07), m["hide"], scale=(1.0, 0.8, 0.55), subdiv=2)
        cylinder(0.014, 0.2, (dx + 0.12, -0.42 + 0.08 * k, 0.07), m["clay"], verts=6, rot=(0, math.radians(90), 0.6))
    # The shed.
    sx, sy, w, d, hh = 0.38, 0.45, 0.9, 0.7, 0.58
    for px in (sx - w / 2, sx + w / 2):
        for py in (sy - d / 2, sy + d / 2):
            cylinder(0.035, hh, (px, py, hh / 2), m["oak"], verts=7)
    for py in (sy - d / 2, sy + d / 2):
        box((w + 0.1, 0.06, 0.06), (sx, py, hh - 0.02), m["oak"])
    roof = mdl._root(sx, sy, hh, 0.0)
    tiled_gable(w + 0.04, d + 0.04, 0.42, (0, 0, 0), m["thatch_old"], style="thatch", overhang=0.12, thickness=0.07, seed=57, parent=roof)
    box((w - 0.05, 0.05, hh * 0.7), (sx, sy + d / 2 - 0.03, hh * 0.35), m["wattle"])
    anvil = sphere(0.1, (sx - 0.1, sy - 0.1, 0.08), m["granite"], scale=(1.2, 0.9, 0.8), subdiv=2)
    lumpy(anvil, strength=0.02, size=0.06, seed=3)
    box((0.12, 0.06, 0.03), (sx - 0.1, sy - 0.1, 0.165), m["iron"])
    mdl._trough(m, sx + 0.25, sy - 0.05, rot=math.pi / 2, length=0.36)
    box((0.04, 0.5, 0.04), (sx + 0.3, sy + 0.3, 0.42), m["oak"])  # tool rack
    for k in range(4):
        box((0.015, 0.015, 0.22), (sx + 0.3, sy + 0.14 + 0.1 * k, 0.32), m["iron"], bevel=False)
    door = _frame(sx - w / 2 + 0.02, sy + 0.12, math.pi)
    box((0.016, 0.24, 0.34), (0.0, 0, 0.3), m["team"], parent=door)  # a hanging in the side
    # The charcoal clamp at the back left, turf over it, a vent smoking dark.
    clamp = sphere(0.3, (-0.6, 0.48, 0.0), m["turf"], scale=(1.0, 0.95, 0.7), subdiv=3)
    lumpy(clamp, strength=0.03, size=0.12, seed=58)
    cylinder(0.05, 0.03, (-0.6, 0.48, 0.21), m["soot"], verts=10)
    mdl._ore_heap(m, -0.72, -0.62, seed=62, radius=0.15)
    for k, (dx, dy) in enumerate(((0.3, -0.62), (0.42, -0.7), (0.36, -0.52))):
        bloom = sphere(0.055, (dx, dy, 0.04), m["iron"], scale=(1.2, 1.0, 0.7), subdiv=1, smooth=False)
        lumpy(bloom, strength=0.012, size=0.03, seed=k)
    basket(m, 0.65, -0.3, r=0.08, h=0.12, fill=m["coal"])
    pennant_pole(m, 0.85, -0.85)


# Barracks -------------------------------------------------------------------------


def barracks():
    """A hill-fort gate: a timber gate tower with a fighting platform and a
    thatched roof over the open gates, earth ramparts either side topped
    with a palisade hung with painted team shields, and the war band's
    longhall behind; before it a spear rack, a practice post and the war
    banner."""
    m = mats()
    ground(m, 1.5)
    # The longhall behind the rampart.
    longhall(m, 0.0, 0.8, 2.3, 0.8, 0.45, 0.62, seed=31, over=0.16)
    # The ramparts and their palisade, the gate between them.
    gy = -0.28
    for s in (-1, 1):
        earth_bank(m, (s * 0.42, gy), (s * 1.45, gy), w=0.52, h=0.3, seed=31 + s)
        palisade(m, [(s * 0.4, gy), (s * 1.45, gy)], h=0.5, z0=0.27, seed=32 + s, r=0.04)
        for k in range(3):
            u = s * (0.68 + 0.3 * k)
            shield(m, u, gy - 0.08, 0.55, -math.pi / 2, r=0.09, tilt=0.12)
    # The gate tower: four great posts, the platform with its breastwork,
    # a thatched roof over it, the gates swung open beneath.
    tw, td, plat, top = 0.8, 0.58, 1.12, 1.72
    for dx in (-1, 1):
        for dy in (-1, 1):
            cylinder(0.065, top, (dx * tw / 2, gy + dy * td / 2, top / 2), m["oak"], verts=8)
    box((tw + 0.2, td + 0.2, 0.06), (0, gy, plat), m["oak"])
    for dy in (-1, 1):
        box((tw + 0.12, 0.08, 0.08), (0, gy + dy * td / 2, plat - 0.07), m["oak"])
    palisade(m, [(-tw / 2 - 0.08, gy - td / 2 - 0.08), (tw / 2 + 0.08, gy - td / 2 - 0.08)], h=0.3, z0=plat, r=0.032, seed=35, rail=False)
    palisade(m, [(-tw / 2 - 0.08, gy + td / 2 + 0.08), (-tw / 2 - 0.08, gy - td / 2 - 0.08)], h=0.3, z0=plat, r=0.032, seed=36, rail=False)
    roof = mdl._root(0, gy, top, 0.0)
    tiled_gable(tw + 0.1, td + 0.1, 0.42, (0, 0, 0), m["thatch"], style="thatch", overhang=0.14, thickness=0.07, end_mat=m["oak"], seed=37, parent=roof)
    for dx in (-1, 1):
        box((0.06, td + 0.12, 0.06), (dx * tw / 2, gy, top - 0.02), m["oak"])
    for s in (-1, 1):  # the gates, swung in
        leaf = mdl._root(s * tw / 2, gy - td / 2 + 0.04, 0.0, math.radians(90 - s * 20) if s < 0 else math.radians(90 + 20))
        for k in range(5):
            box((0.075, 0.035, 0.8), (0.04 + 0.075 * k, 0, 0.4), tint(m["pole"], 0.9 + 0.05 * (k % 2)), parent=leaf)
        for z in (0.14, 0.64):
            box((0.38, 0.04, 0.05), (0.19, 0.02, z), m["oak"], parent=leaf)
    shield(m, 0.0, gy - td / 2 - 0.13, plat + 0.17, -math.pi / 2, r=0.1, tilt=0.1)
    banner_pole(m, tw / 2 + 0.06, gy - td / 2 - 0.04, h=2.05, w=0.28, bh=0.5, finial="horns")
    # The yard before the gate.
    mdl._weapon_rack(m, -1.05, -0.95, length=0.7, rot=0.0, shields=2)
    mdl._training_dummy(m, 0.85, -1.0, body="sack")
    carved_post(m, 0.45, -1.25, h=0.6, r=0.05)
    tripod_cauldron(m, -0.3, -1.15)
    log_pile(m, 1.2, -0.75, length=0.5, rows=(2, 1), r=0.065, rot=math.pi / 2)


# Stable ----------------------------------------------------------------------------


def stable():
    """A long wattle byre under thatch with carved gable ends: stalls with
    hurdle half-gates and horses looking out, team cloths hung over the
    others; a paddock of woven hurdles with a grazing horse, a haystack
    under its thatch cap, a trough and the colours."""
    m = mats()
    ground(m, 1.5)
    x0, x1, y0, y1 = -1.3, 1.3, -0.05, 1.1
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    H = 0.62
    front, gable = longhall(m, cx, cy, x1 - x0, y1 - y0, H, 0.62, seed=41, wall="wattle", over=0.16, post_every=0.32)
    for k in range(6):  # the weave in bands on the long wall and the gable
        z = 0.12 + (H - 0.16) * k / 6
        front.box(cx, z, x1 - x0 - 0.04, 0.025, 0.012, tint(m["wattle"], 0.8), bevel=False)
        gable.box(cy, z, y1 - y0 - 0.04, 0.025, 0.012, tint(m["wattle"], 0.8), bevel=False)
    stalls = (-0.97, -0.32, 0.32, 0.97)
    for i, u in enumerate(stalls):
        front.box(u, 0.26, 0.34, 0.5, 0.02, m["window"], out=-0.012, bevel=False)
        for s in (-1, 1):
            front.box(u + s * 0.19, 0.26, 0.05, 0.52, 0.05, m["oak"])
        front.box(u, 0.53, 0.44, 0.05, 0.05, m["oak"])
        if i in (0, 2):
            hurdle(m, (u - 0.16, y0 - 0.03), (u + 0.16, y0 - 0.03), h=0.22, stake=0.08, seed=41 + i)
        else:
            front.box(u, 0.3, 0.3, 0.44, 0.016, m["team"], out=0.004)
            front.box(u, 0.09, 0.3, 0.03, 0.02, tint(m["wool"], 0.8), out=0.01)
    mdl._horse_peek(front, stalls[0], 0.5, "bay", turn=-0.25)
    mdl._horse_peek(front, stalls[2], 0.5, "grey", turn=0.3)
    banner_pole(m, x0 - 0.18, cy - 0.2, h=1.5, w=0.24, bh=0.4, facing=math.pi)
    # The paddock.
    px0, px1, py0, py1 = -1.45, 0.36, -1.45, -0.32
    hurdle(m, (px0, py0), (px1, py0), seed=44)
    hurdle(m, (px0, py0), (px0, py1), seed=45)
    hurdle(m, (px0, py1), (-0.7, py1), seed=46)
    hurdle(m, (px1, py1), (px1, -0.82), seed=47)
    mdl._paddock_horse(-0.7, -0.95, math.radians(25), "bay", graze=True)
    mdl._paddock_horse(-1.12, -0.6, math.radians(-70), "chestnut", t=0.6)
    mdl._trough(m, -1.27, -1.2, rot=0.0, length=0.4)
    mdl._hay_pile(m, 0.05, -1.18, seed=41)
    # The haystack and the yard.
    hx, hy = 1.05, -0.95
    stack = cylinder(0.3, 0.4, (hx, hy, 0.2), m["straw"], verts=18, radius_top=0.34)
    lumpy(stack, strength=0.02, size=0.08, seed=4)
    cone_thatch(m, hx, hy, 0.38, 0.38, 0.85, seg=18, courses=3, seed=42, knot=True, thick=0.05)
    mdl._bucket(m, 0.6, -0.25)
    mdl._sack(m, 0.85, -0.3)
    mdl._lean_tool(m, front, 0.66, "fork", out=0.02, h=0.45)


# Siege workshop -------------------------------------------------------------------


def siege_factory():
    """A siege workshop: a long shed open along its front under thatch, its
    back and ends of wattle, an engine's frame on the stocks inside; in the
    yard a finished engine, stones heaped for it, logs, planks, a sawhorse,
    shear legs hoisting a beam, and the war banner."""
    m = mats()
    ground(m, 1.5)
    x0, x1, y0, y1 = -1.35, 0.7, 0.3, 1.32
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    H = 0.88
    box((x1 - x0, 0.06, H), (cx, y1 - 0.03, H / 2), m["wattle"])
    box((0.06, y1 - y0, H), (x1 - 0.03, cy, H / 2), m["wattle"])
    box((0.06, y1 - y0, H), (x0 + 0.03, cy, H / 2), m["wattle"])
    left = Wall("-x", x0)
    for k in range(9):
        left.box(cy, 0.06 + (H - 0.1) * k / 8, y1 - y0 - 0.04, 0.025, 0.012, tint(m["wattle"], 0.8), bevel=False)
    front = Wall("-y", y0)
    for u in (x0 + 0.04, -0.68, 0.0, x1 - 0.04):
        cylinder(0.05, H, (u, y0, H / 2), m["oak"], verts=8)
    front.box(cx, H - 0.04, x1 - x0 + 0.1, 0.09, 0.08, m["oak"])
    roof = mdl._root(cx, cy, H, 0.0)
    tiled_gable(x1 - x0, y1 - y0, 0.55, (0, 0, 0), m["thatch_old"], style="thatch", overhang=0.18, thickness=0.08, end_mat=m["oak"], seed=51, parent=roof)
    left.box(cy, 0.62, 0.24, 0.4, 0.016, m["team"], out=0.01)
    left.box(cy, 0.84, 0.32, 0.03, 0.03, m["oak"], out=0.02)
    mdl._siege_engine("catapult", -0.45, 0.82, math.radians(180), s=0.8, built=False)
    for x in (-0.95, 0.15):
        mdl._sawhorse(m, x, 0.62, log=False)
    # The yard.
    mdl._siege_engine("catapult", 0.3, -0.72, math.radians(215))
    mdl._stone_pile(m, -0.95, -0.95, seed=51)
    mdl._stone_pile(m, -0.62, -1.2, n=4, seed=52)
    log_pile(m, 1.18, -0.3, length=0.66, rows=(3, 2, 1), r=0.075, rot=math.pi / 2)
    mdl._planks(m, -1.05, -0.35, levels=3, length=0.62)
    mdl._sawhorse(m, -0.25, -1.2, log=True)
    # Shear legs: two poles lashed at the top, a rope hoisting a beam.
    sx, sy = 1.15, 0.8
    top = (sx, sy, 1.5)
    for a, b in (((sx - 0.32, sy - 0.12, 0.0), top), ((sx + 0.2, sy + 0.3, 0.0), top), ((sx + 0.35, sy - 0.35, 0.0), top)):
        mdl.stretch(mdl.rod(0.03, m["pole"]), a, b)
    ring(0.04, 0.012, top, m["rope"], segments=10)
    mdl.stretch(mdl.rod(0.007, m["rope"]), top, (sx - 0.05, sy - 0.05, 0.72))
    box((0.6, 0.09, 0.09), (sx - 0.05, sy - 0.05, 0.68), m["oak"], rot=(0, 0, 0.5))
    banner_pole(m, -1.2, -0.05, h=1.7, w=0.26, bh=0.44)
    mdl._barrel(m, 1.32, -1.22)
    basket(m, 1.05, -1.25, fill=m["rock"])


# Library ---------------------------------------------------------------------------


def lore_stone(m, x, y, h, seed=0, rot=0.0):
    """A standing stone cut with notches up its edge and rings of ochre
    and chalk on its face."""
    standing_stone(m, x, y, h=h, w=0.13, seed=seed, rot=rot)
    ca, sa = math.cos(rot), math.sin(rot)
    for k in range(5):
        z = h * (0.25 + 0.12 * k)
        box((0.05, 0.03, 0.018), (x + ca * 0.1, y + sa * 0.1 - 0.01, z), m["chalk"], rot=(0, 0, rot), bevel=False)
    ring(0.04, 0.008, (x - sa * 0.0, y - 0.085, h * 0.62), m["ochre"], rot=(math.radians(90), 0, rot), segments=12)


def library():
    """A hall of lore: a long timber hall with carved gable ends under deep
    thatch, its door between painted posts and hung with team cloth;
    before it standing stones cut with notches and rings, a circle of log
    seats round the teaching fire, and the colours."""
    m = mats()
    ground(m, 1.5)
    front, gable = longhall(m, 0.08, 0.32, 2.3, 1.25, 0.6, 0.95, seed=61, over=0.2)
    door = _frame(0.08, 0.32 - 0.625, -math.pi / 2)
    door_hanging(m, door, 0.32, 0.5)
    for s in (-1, 1):
        carved_post(m, 0.08 + s * 0.3, -0.38, h=0.72, r=0.05)
    for u, lit in ((-0.6, True), (0.72, False)):  # small shuttered openings
        front.box(u, 0.38, 0.14, 0.12, 0.02, m["lit"] if lit else m["window"], out=-0.01, bevel=False)
        front.box(u, 0.46, 0.2, 0.03, 0.03, m["oak"])
    gable.box(0.32, 0.42, 0.24, 0.34, 0.016, m["team"], out=0.01)
    # The stones in an arc before the hall.
    for k, (x, y, h) in enumerate(((-1.2, -0.42, 0.62), (-1.08, -0.95, 0.75), (-0.62, -1.25, 0.58))):
        lore_stone(m, x, y, h, seed=61 + k, rot=0.3 * (k - 1))
    # The teaching circle.
    fx, fy = 0.6, -0.85
    for k in range(4):
        a = 2 * math.pi * k / 4 + 0.4
        ca, sa = math.cos(a), math.sin(a)
        log(m, (fx + 0.42 * ca - 0.17 * sa, fy + 0.42 * sa + 0.17 * ca, 0.06), (fx + 0.42 * ca + 0.17 * sa, fy + 0.42 * sa - 0.17 * ca, 0.06), r=0.06)
    glow, hot = mdl._glow()
    sphere(0.06, (fx, fy, 0.04), glow, scale=(1.2, 1.2, 0.6), subdiv=1)
    hearth_ring(m, fx, fy, 0.13)
    banner_pole(m, 1.25, -1.2, h=1.6, w=0.26, bh=0.44, finial="disc")
    basket(m, -0.62, -0.55, r=0.08, h=0.12)


# University -----------------------------------------------------------------------


def university():
    """A gathering place of the learned: a ring of standing stones round a
    flat altar stone in the open, a great roundhouse at the back, a smaller
    one before it, and a timber tower to watch the sky from, crowned with a
    bronze sun disc and flying the team banner."""
    m = mats()
    ground(m, 1.5)
    # The stone circle.
    sx, sy, r = -0.45, -0.45, 0.72
    for k in range(9):
        a = 2 * math.pi * k / 9 + 0.2
        h = 0.42 + 0.12 * math.sin(k * 2.3)
        standing_stone(m, sx + r * math.cos(a), sy + r * math.sin(a), h=h, w=0.11, seed=71 + k, rot=a + math.pi / 2)
    slab = box((0.36, 0.22, 0.09), (sx, sy, 0.045), m["granite"])
    lumpy(slab, strength=0.012, size=0.06, seed=7)
    box((0.3, 0.16, 0.012), (sx, sy, 0.095), m["team"], bevel=False)  # a cloth laid on it
    # The houses.
    roundhouse(m, 0.72, 0.72, 0.62, 0.55, 1.35, door_a=math.radians(-120), seed=72, overhang=0.22, posts=10)
    roundhouse(m, 0.95, -0.85, 0.34, 0.4, 0.72, door_a=math.radians(-160), seed=73, overhang=0.14, porch=False)
    # The sky tower.
    tx, ty, tw, plat = -0.95, 0.9, 0.42, 1.65
    for dx in (-1, 1):
        for dy in (-1, 1):
            mdl.stretch(mdl.rod(0.04, m["oak"]), (tx + dx * (tw / 2 + 0.06), ty + dy * (tw / 2 + 0.06), 0.0), (tx + dx * tw / 2, ty + dy * tw / 2, plat + 0.35))
    for z in (0.6, 1.2):
        for side, plane, u in (("-y", ty - tw / 2 - 0.04, tx), ("-x", tx - tw / 2 - 0.04, ty)):
            Wall(side, plane).box(u, z, tw + 0.1, 0.04, 0.04, m["pole"], tilt=0.6)
            Wall(side, plane).box(u, z, tw + 0.1, 0.04, 0.04, m["pole"], tilt=-0.6)
    box((tw + 0.14, tw + 0.14, 0.05), (tx, ty, plat), m["oak"])
    palisade(m, [(tx - tw / 2 - 0.05, ty - tw / 2 - 0.05), (tx + tw / 2 + 0.05, ty - tw / 2 - 0.05)], h=0.2, z0=plat, r=0.025, rail=False, seed=74)
    palisade(m, [(tx - tw / 2 - 0.05, ty + tw / 2 + 0.05), (tx - tw / 2 - 0.05, ty - tw / 2 - 0.05)], h=0.2, z0=plat, r=0.025, rail=False, seed=75)
    cone_thatch(m, tx, ty, plat + 0.33, tw * 0.5 + 0.16, plat + 0.72, seg=4, courses=2, seed=76, knot=False)
    lad = mdl._root(tx + 0.05, ty - tw / 2 - 0.45, 0.0, 0.0)
    lad.rotation_euler = (-math.atan2(0.45, plat), 0, 0)
    for dx in (-0.08, 0.08):
        box((0.03, 0.03, plat * 1.1), (dx, 0, plat * 0.55), m["pole"], parent=lad)
    for k in range(7):
        box((0.18, 0.02, 0.02), (0, 0, 0.15 + k * plat * 0.14), m["pole"], parent=lad, bevel=False)
    banner_pole(m, tx + 0.1, ty - 0.1, h=2.85, w=0.26, bh=0.5, finial="disc")
    tripod_cauldron(m, 0.25, -1.25, fire=True)


# Temple ------------------------------------------------------------------------------


def _sacred_tree(m, x, y, h=1.9, seed=0):
    """An old oak, its lower boughs tied with strips of team cloth."""
    rng = random.Random(seed)
    mb = MeshBuilder("oak_limbs")
    mb.tube([(x, y, 0.0), (x + 0.02, y, h * 0.45), (x - 0.03, y + 0.02, h * 0.6)], 0.11, m["bark"], sides=9, radius_end=0.06)
    limbs = []
    for k in range(5):
        a = 2 * math.pi * k / 5 + rng.uniform(-0.3, 0.3)
        z0 = h * rng.uniform(0.42, 0.58)
        end = (x + 0.55 * math.cos(a), y + 0.55 * math.sin(a), h * rng.uniform(0.62, 0.8))
        mb.tube([(x, y, z0), ((x + end[0]) / 2, (y + end[1]) / 2, z0 + 0.12), end], 0.045, m["bark"], sides=6, radius_end=0.015)
        limbs.append((a, z0))
    mb.finish()
    leaf = paint("anc_eu_oak_leaf", (0.12, 0.22, 0.05), (0.05, 0.12, 0.025), scale=6)
    for k in range(7):
        a = 2 * math.pi * k / 7 + rng.uniform(-0.2, 0.2)
        d = rng.uniform(0.25, 0.5)
        c = sphere(rng.uniform(0.3, 0.42), (x + d * math.cos(a), y + d * math.sin(a), h * rng.uniform(0.75, 0.92)), tint(leaf, rng.uniform(0.85, 1.15)), scale=(1, 1, 0.75), subdiv=3)
        lumpy(c, strength=0.12, size=0.18, seed=seed + k)
    c = sphere(0.42, (x, y, h * 0.98), leaf, scale=(1, 1, 0.75), subdiv=3)
    lumpy(c, strength=0.12, size=0.18, seed=seed + 9)
    for a, z0 in limbs[:4]:  # cloths tied on the lower boughs
        px, py = x + 0.3 * math.cos(a), y + 0.3 * math.sin(a)
        box((0.04, 0.06, 0.2), (px, py, z0 + 0.0), m["team"], rot=(0, 0, a))


def temple():
    """A sacred enclosure: inside a low bank, a square shrine of daub
    within a ring of oak posts under a tall pyramid of thatch, a carved
    god-post and a pair of standing stones at its door, an offering
    cauldron, an old oak hung with team cloths, and banners at the door."""
    m = mats()
    ground(m, 1.5)
    e = 1.38
    for a, b in (((-e, -e), (-0.55, -e)), ((-0.05, -e), (e, -e)), ((e, -e), (e, e)), ((e, e), (-e, e)), ((-e, e), (-e, -e))):
        earth_bank(m, a, b, w=0.2, h=0.1, seed=int(a[0] * 10 + b[1] * 7))
    # The shrine.
    nx, ny, n, H = -0.25, 0.2, 0.92, 0.72
    box((n, n, H), (nx, ny, H / 2), m["daub"])
    box((n + 0.02, n + 0.02, 0.1), (nx, ny, 0.05), m["daub_dark"])
    amb = n + 0.5
    for k in range(5):
        u = -amb / 2 + amb * k / 4
        for px, py in ((nx + u, ny - amb / 2), (nx + u, ny + amb / 2), (nx - amb / 2, ny + u), (nx + amb / 2, ny + u)):
            cylinder(0.04, H + 0.1, (px, py, (H + 0.1) / 2), m["oak"], verts=8)
    for side, plane, u in (("-y", ny - amb / 2, nx), ("-x", nx - amb / 2, ny), ("+y", ny + amb / 2, nx), ("+x", nx + amb / 2, ny)):
        Wall(side, plane).box(u, H + 0.08, amb + 0.1, 0.07, 0.06, m["oak"])
    cone_thatch(m, nx, ny, H + 0.06, amb / 2 + 0.2, H + 1.72, seg=4, courses=6, seed=91, knot=False, thick=0.08)
    carved_post(m, nx, ny, h=H + 1.95, r=0.04, head=False)
    cylinder(0.1, 0.016, (nx, ny, H + 2.05), m["bronze"], verts=18, rot=(math.radians(90), 0, math.radians(45)))
    ring(0.07, 0.01, (nx, ny, H + 2.05), tint(m["bronze"], 0.75), rot=(math.radians(90), 0, math.radians(45)), segments=16)
    door = _frame(nx, ny - n / 2, -math.pi / 2)
    door_hanging(m, door, 0.3, 0.52)
    for s in (-1, 1):
        banner_pole(m, nx + s * 0.46, ny - amb / 2 - 0.12, h=1.35, w=0.2, bh=0.4)
    # Before the door: the god-post, two stones, the offering cauldron.
    carved_post(m, nx, -1.0, h=1.05, r=0.075)
    for s in (-1, 1):
        standing_stone(m, nx + s * 0.42, -1.18, h=0.6, w=0.13, seed=92 + s)
    tripod_cauldron(m, 0.6, -0.85)
    _sacred_tree(m, 0.85, 0.85, h=2.0, seed=93)
    basket(m, -1.0, -0.7, r=0.08, h=0.12, fill=m["wheat"])


# Market ----------------------------------------------------------------------------


def stall(m, g, x, y, rot=0.0, w=0.66, d=0.36, goods=("apple", "cabbage"), seed=0):
    """A trader's pitch facing -Y before it is turned: a cloth in team and
    undyed stripes stretched on four poles over a low trestle of baskets,
    a bale and a hide behind."""
    root = mdl._root(x, y, 0.0, rot)
    fy, by = -d / 2, d / 2
    hf, hb = 0.52, 0.64
    for px in (-w / 2, w / 2):
        cylinder(0.02, hf, (px, fy, hf / 2), m["pole"], verts=6, parent=root)
        cylinder(0.02, hb, (px, by, hb / 2), m["pole"], verts=6, parent=root)
    box((w - 0.06, 0.2, 0.03), (0, fy + 0.12, 0.2), m["pole"], parent=root)
    for px in (-w / 2 + 0.08, w / 2 - 0.08):
        box((0.03, 0.16, 0.18), (px, fy + 0.12, 0.1), m["oak"], parent=root)
    n = len(goods)
    for k, kind in enumerate(goods):
        fill = g.get(kind) or m[kind]
        mdl._heap(m, -w / 2 + w * (k + 0.5) / n, fy + 0.12, 0.215, fill, r=min(0.08, w / n * 0.4), parent=root, seed=seed + k, tray="basket")
    mdl._sheet(
        ((-w / 2 - 0.03, fy - 0.1, hf - 0.02), (w / 2 + 0.03, fy - 0.1, hf - 0.02), (-w / 2 - 0.03, by + 0.02, hb + 0.01), (w / 2 + 0.03, by + 0.02, hb + 0.01)),
        (m["team"], m["wool"]),
        sag=0.02,
        nu=max(3, round(w / 0.16)),
        nv=2,
        valance=0.04,
        parent=root,
    )
    bale = sphere(0.09, (-w / 4, by - 0.08, 0.09), m["wool"], scale=(1.2, 0.9, 0.9), subdiv=2, parent=root)
    lumpy(bale, strength=0.01, size=0.03, seed=seed)
    mdl._sack(m, w / 4, by - 0.1, r=0.07).parent = root
    return root


def market():
    """A trading ground: an open hall of oak posts under thatch with carved
    gable ends at the back, wool bales, hides, sacks and southern wine
    jars under it and a balance hung from its beam; before it pitches
    under cloths striped in the team colour, heaped baskets, a pen of
    sheep in hurdles and a laden cart."""
    m = mats()
    g = mdl._market_mats()
    ground(m, 1.5)
    hx, hy, hw, hd = 0.5, 0.66, 1.46, 0.96
    x0, x1, y0, y1 = hx - hw / 2, hx + hw / 2, hy - hd / 2, hy + hd / 2
    H = 0.72
    for k in range(5):
        for py in (y0, y1):
            cylinder(0.045, H, (x0 + hw * k / 4, py, H / 2), m["oak"], verts=8)
    for py in (y0, y1):
        box((hw + 0.12, 0.08, 0.08), (hx, py, H - 0.03), m["oak"])
    for px in (x0, x1):
        box((0.08, hd + 0.12, 0.08), (px, hy, H - 0.03), m["oak"])
    roof = mdl._root(hx, hy, H, 0.0)
    tiled_gable(hw, hd, 0.75, (0, 0, 0), m["thatch"], style="thatch", overhang=0.2, thickness=0.08, end_mat=m["oak"], seed=81, parent=roof)
    mb = MeshBuilder("barge")
    for sx in (-1, 1):
        x = sx * (hw / 2 + 0.235)
        for sy in (-1, 1):
            e = Vector((x, sy * (hd / 2 + 0.2), -0.06))
            top = Vector((x, 0.0, 0.81))
            dirv = (top - e).normalized()
            mb.tube([e, top + dirv * 0.12], 0.03, m["oak"], sides=5)
            _carved_finial(mb, top + dirv * 0.12, dirv, m["oak"], size=0.14)
    mb.finish(parent=roof)
    mdl._grain_sacks(m, x1 - 0.3, y1 - 0.3)
    for k in range(3):
        mdl._amphora(m, x0 + 0.22 + 0.13 * k, y1 - 0.2, h=0.3, mat="clay")
    for k in range(2):
        bale = sphere(0.12, (hx - 0.05 + 0.22 * k, hy, 0.11), m["wool"], scale=(1.2, 0.9, 0.9), subdiv=2)
        lumpy(bale, strength=0.012, size=0.04, seed=k)
    for k in range(2):  # hides hung over the back beam
        box((0.3, 0.012, 0.36), (x0 + 0.5 + 0.38 * k, y1, H - 0.22), m["hide"])
    mdl._scales(m, hx + 0.2, y0, H - 0.07)
    # Pitches before the hall.
    stall(m, g, -1.02, 0.62, rot=math.radians(-90), w=0.72, goods=("apple", "cabbage", "onion"), seed=81)
    stall(m, g, 0.45, -0.6, rot=0.0, w=0.72, goods=("bread", "cheese", "pear"), seed=84)
    stall(m, g, -1.04, -0.62, rot=math.radians(-90), w=0.58, goods=("fish", "apple"), seed=87)
    # The sheep pen at the front.
    ex0, ex1, ey0, ey1 = 0.62, 1.4, -1.42, -1.0
    hurdle(m, (ex0, ey0), (ex1, ey0), h=0.24, seed=82)
    hurdle(m, (ex0, ey0), (ex0, ey1), h=0.24, seed=83)
    hurdle(m, (ex1, ey0), (ex1, ey1), h=0.24, seed=84)
    hurdle(m, (ex0, ey1), (ex1, ey1), h=0.24, seed=85)
    sheep(m, 0.85, -1.22, rot=0.4)
    sheep(m, 1.15, -1.15, rot=2.6, s=0.95)
    sheep(m, 1.05, -1.3, rot=-0.3, s=0.9)
    mdl._cart(m, 1.25, -0.35, rot=math.radians(100), load="sacks", seed=81)
    basket(m, -0.25, -1.3, fill=g["apple"])
    basket(m, -0.05, -1.36, r=0.08, h=0.12, fill=m["cabbage"])
    mdl._sack(m, -0.45, -1.25, r=0.08)
    banner_pole(m, -0.2, -0.1, h=1.7, w=0.26, bh=0.44)


# Dockyard ------------------------------------------------------------------------------


def dockyard():
    """A boatyard on the shore, water toward +X: a long thatched boat shed
    with carved gable ends, its doors open on a slipway where a hull
    stands on the stocks; a log jetty with a moored boat and the team
    pennant at its head, a quay of piles, a tar pot over a fire, logs and
    split planks, a stone anchor and coils of rope."""
    m = mats()
    bm = mdl.boat_mats(m)
    ground(m, 1.5)
    # The quay: a bulkhead of piles along the shore with a capping log.
    for k in range(30):
        y = -1.48 + k * 0.102
        cylinder(0.05, 0.12, (1.47, y, 0.06), tint(m["oak"], 0.9 + 0.08 * (k % 3)), verts=8)
    log(m, (1.45, -1.5, 0.13), (1.45, 1.5, 0.13), r=0.05)
    for y in (-0.75, 0.0, 1.25):
        cylinder(0.04, 0.16, (1.33, y, 0.08), m["oak"], verts=8)
    # The slipway and the hull on the stocks.
    sy = 0.5
    sx0, sx1 = -0.35, 3.12
    for k in range(int((sx1 - sx0) / 0.22) + 1):
        x = sx0 + k * 0.22
        z = 0.06 - 0.035 * (x - sx0) / (sx1 - sx0)
        log(m, (x, sy - 0.31, z), (x, sy + 0.31, z), r=0.028)
        if x > 1.5:
            for dy in (-0.25, 0.25):
                mdl._pile(m, x, sy + dy, z - 0.02, r=0.035, mat="oak")
    for dy in (-0.17, 0.17):
        box((sx1 - sx0, 0.06, 0.05), ((sx0 + sx1) / 2, sy + dy, 0.075), m["pole"], rot=(0, math.atan2(0.035, sx1 - sx0), 0))
    hull = mdl.Hull(2.25, 0.62, 0.4, rise=(0.2, 0.24), rake=(0.66, 0.62), transom=0.0, x0=0.0, n=24)
    stocks = mdl._root(1.55, sy, 0.14, 0.0)
    stocks.rotation_euler = (0, math.atan2(0.035, sx1 - sx0), 0)
    mdl._hull_frame(m, bm, hull, stocks)
    for x in (-0.8, -0.35, 0.1, 0.55, 0.95):
        box((0.12, 0.2, 0.1), (x, 0, -0.05), m["oak"], parent=stocks)
    for x in (-0.55, 0.35):
        for sgn in (1, -1):
            st = min(hull.stations, key=lambda s: abs(s[0] - x))
            yb, zb = hull._out(st, 0.55)
            mdl.stretch(mdl.rod(0.018, m["pole"], parent=stocks), (x, sgn * (yb + 0.28), -0.12), (x, sgn * (yb + 0.01), zb))
    mdl._planks(m, 1.0, -0.12, levels=3, length=0.75)
    # The jetty, of logs on piles, the team pennant at its head.
    jy = -1.2
    mdl._jetty(m, 1.36, 3.2, jy, seed=101, post="oak")
    for x in (1.9, 2.7):
        cylinder(0.035, 0.14, (x, jy + 0.14, 0.28), m["oak"], verts=8)
    cylinder(0.022, 1.0, (3.12, jy + 0.16, 0.22 + 0.5), m["pole"], verts=8)
    sphere(0.03, (3.12, jy + 0.16, 1.23), m["bronze"], subdiv=1)
    box((0.03, 0.3, 0.18), (3.12, jy + 0.31, 1.1), m["team"])
    box((0.03, 0.13, 0.12), (3.12, jy + 0.46, 1.1), m["team"], rot=(math.radians(25), 0, 0))
    glow, hot = mdl._glow()
    cylinder(0.015, 0.3, (3.0, jy - 0.16, 0.37), m["pole"], verts=5)  # a torch
    sphere(0.035, (3.0, jy - 0.16, 0.54), glow, scale=(1, 1, 1.4), subdiv=1)
    mdl._rope_coil(m, 2.3, jy - 0.08, z=0.235)
    basket(m, 1.75, jy - 0.05, r=0.08, h=0.12, z=0.235, fill=m["fish"] if "fish" in m else None)
    boat = mdl._root(2.4, -0.58, 0.0, math.radians(180))
    small = mdl.Hull(1.15, 0.42, 0.16, rise=(0.09, 0.12), transom=0.0, rake=(0.8, 0.76), deck=(0.08, 0.1))
    small.build(m, bm, parent=boat, rail=m["team"], ribs=(-0.2, 0.0, 0.2), foam=False)
    for s in (-1, 1):
        cylinder(0.012, 0.75, (0.0, s * 0.06, 0.15), m["pole"], verts=6, rot=(0, math.radians(90), s * 0.05), parent=boat)
    mdl.stretch(mdl.rod(0.006, m["rope"]), (2.9, -0.6, 0.18), (2.7, jy + 0.14, 0.3))
    # The yard on the land side.
    log_pile(m, -0.3, -1.05, length=0.8, rows=(3, 2, 1), r=0.09, rot=math.pi / 2)
    log_pile(m, 0.35, -1.05, length=0.7, rows=(2, 1), r=0.08, rot=math.pi / 2)
    mdl._planks(m, -1.05, -1.1, levels=4, length=0.7)
    mdl._sawhorse(m, 0.75, -0.55)
    mdl._wood_chips(m, 0.75, -0.55, seed=101)
    mdl._tar_pot(m, -1.05, -0.45)
    mdl._rope_coil(m, 1.18, -1.32)
    mdl._rope_coil(m, 1.18, -1.1, r=0.06)
    anchor = sphere(0.1, (-1.3, -1.25, 0.06), m["granite"], scale=(1.1, 0.9, 0.7), subdiv=2)  # a holed stone anchor
    lumpy(anchor, strength=0.015, size=0.05, seed=3)
    ring(0.03, 0.01, (-1.3, -1.25, 0.13), m["rope"], segments=10)
    # The boat shed: its gable doors open on the slipway (+X).
    x, y, w, d, H = -0.8, 0.55, 1.2, 1.25, 0.78
    longhall(m, x, y, w, d, H, 0.72, seed=102, over=0.16, post_every=0.3)
    gw = Wall("+x", x + w / 2)
    gw.box(y, 0.36, 0.62, 0.72, 0.02, m["window"], out=0.0, bevel=False)
    for s in (-1, 1):
        leaf = mdl._root(x + w / 2 + 0.16, y + s * 0.47, 0.0, s * math.radians(70))
        for k in range(4):
            box((0.075, 0.03, 0.7), (-0.11 + 0.075 * k, 0, 0.35), tint(m["pole"], 0.92 + 0.06 * (k % 2)), parent=leaf)
        for zz in (0.15, 0.55):
            box((0.3, 0.035, 0.04), (0, 0.02, zz), m["oak"], parent=leaf)
    lw = Wall("-x", x - w / 2)
    lw.box(y + 0.3, 0.3, 0.26, 0.5, 0.016, m["team"], out=0.01)  # a team hanging over the far door
    lw.box(y + 0.3, 0.57, 0.34, 0.035, 0.035, m["oak"], out=0.02)
    banner_pole(m, x + w / 2 + 0.08, y - d / 2 - 0.1, h=1.55, w=0.24, bh=0.4)
    log_pile(m, x + 0.15, y + d / 2 + 0.2, length=0.8, rows=(2, 1), r=0.06)
