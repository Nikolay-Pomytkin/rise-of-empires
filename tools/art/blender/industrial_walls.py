"""Walls and gates in the Industrial era (about 1850-1910), one look for
every culture: red brick on a pale stone plinth under stone copings, with
cast iron on top. See walls.py for how the game puts a wall together from
these pieces and why they meet where they do, and render_all.py, "Eras".

- `wall_post`: a brick pier on a rusticated stone plinth, with stone
  quoins, a stone cornice and capstone, a cast-iron gas lamp lit on top
  and a small team pennant on an iron staff.
- `wall_span_x` / `wall_span_z`: a brick curtain wall on the same plinth,
  pierced by two rifle loopholes in stone surrounds, under a saddleback
  stone coping with a row of cast-iron spear-topped railings along it.
- `gate_x` / `gate_z`: a brick gatehouse with a round arch dressed in pale
  stone, its wrought-iron gates folded back open against two brick towers
  standing in front, which carry stone caps and gas lamps; a team banner
  hangs over the arch, under a stone pediment with a team roundel.

The pieces keep the plain ones' joining geometry: a span runs from
`walls.SPAN_FROM` to `walls.SPAN_TO` and is no thicker than
`walls.SPAN_HALF`, and up to the top of a span's railings nothing of a
post or gate reaches past `walls.POST_HALF` along the run; the cornices
that overhang start above it. Team colour is only on the post's pennant
and the gate's banner and roundel.
"""

import math
import random

import industrial as ind
import models as mdl
from kit import MeshBuilder, cylinder, masonry, paint, quoins, sphere, tint
from walls import (
    DIAG_HALF,
    DIAG_OVERLAP,
    FACADE,
    GATE_HALF,
    GATEHOUSE_RUN_HALF,
    LEAF,
    PASSAGE,
    POST_HALF,
    SPAN_FROM,
    SPAN_HALF,
    SPAN_TO,
    SPRING,
    TOWER_FRONT,
    TOWER_IN,
    TOWER_OUT,
    TUCK,
    _passage_vault,
    _Run,
    _shadow_cut,
)

PLINTH = 0.2  # the top of the stone plinth, on every piece
SPAN_FACE = 0.17  # the span's brick face, from its middle (its plinth and coping reach SPAN_HALF)
COPING = 0.98  # where the span's coping starts
RIDGE = 1.055  # the top of the coping's saddleback
SPIKES = 1.145  # the top of the railing's spear heads
PIER_TOP = 1.18  # a post's brick stops here, its cornice above (clear of the railings)
GATE_TOP = 1.18  # the gatehouse's brick stops here, its cornice above (clear of the railings)
TOWER_TOP = 1.36  # the towers' brick stops here


def _mats():
    """The era's palette plus the walls' own stones (`indwall_`)."""
    m = ind.mats()
    m.update(
        {
            "plinth": paint("indwall_plinth", (0.66, 0.61, 0.52), (0.5, 0.46, 0.38), scale=7),
            "coping": paint("indwall_coping", (0.73, 0.69, 0.6), (0.57, 0.53, 0.45), scale=8),
            "lead": paint("indwall_lead", (0.33, 0.34, 0.36), (0.24, 0.25, 0.27), scale=6, roughness=0.6),
        }
    )
    return m


def _bar(mb, run, a, b, w, h, mat):
    """A bar of section w x h from a to b, given as (u, v, z): `w` across it
    level, `h` square to that."""
    d = [b[i] - a[i] for i in range(3)]
    ln = math.sqrt(sum(c * c for c in d))
    d = [c / ln for c in d]
    side = (d[1], -d[0], 0.0)
    sl = math.hypot(side[0], side[1])
    side = (1.0, 0.0, 0.0) if sl < 1e-6 else (side[0] / sl, side[1] / sl, 0.0)
    up = (side[1] * d[2] - side[2] * d[1], side[2] * d[0] - side[0] * d[2], side[0] * d[1] - side[1] * d[0])
    pts = []
    for p in (a, b):
        for su, sv in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
            q = [p[i] + su * side[i] * w / 2 + sv * up[i] * h / 2 for i in range(3)]
            pts.append(run.p(*q))
    mb.hexa(pts, mat)


def _brick(m, face, u0, u1, z0, z1, holes=(), seed=0):
    ind.brickwork(m, face, u0, u1, z0, z1, holes=holes, seed=seed)


def _core(m, run, u, v, top, shade=0.7):
    """A piece's solid body over u = (u0, u1), v = (v0, v1): the plinth's
    stone up to PLINTH (so no brick shows between its blocks at a corner),
    brick above, both shaded as the joints between the courses."""
    run.box(u, v, (0.0, PLINTH), tint(m["plinth"], 0.75), bevel=False)
    run.box(u, v, (PLINTH, top), tint(m["brick"], shade), bevel=False)


def _plinth(m, face, u0, u1, holes=(), seed=0):
    """Rusticated stone from the ground to PLINTH, with a weathered top
    course a little proud."""
    masonry(face, u0, u1, 0.0, PLINTH - 0.035, m["plinth"], block=(0.2, 0.082), proud=0.009, holes=holes, seed=seed, shade=0.07)
    for pa, pb in _pieces(u0, u1, holes):
        face.box((pa + pb) / 2, PLINTH - 0.018, pb - pa, 0.034, 0.012, m["coping"], bevel=False)


def _pieces(u0, u1, holes):
    """u0..u1 less the holes' u ranges (for courses that run under them)."""
    out = [(u0, u1)]
    for h0, h1, *_ in holes:
        nxt = []
        for a, b in out:
            if b <= h0 or a >= h1:
                nxt.append((a, b))
                continue
            if h0 > a:
                nxt.append((a, h0))
            if b > h1:
                nxt.append((h1, b))
        out = nxt
    return out


def _capstone(m, run, u, v, half, z, rise):
    """A shallow square pyramid of stone, `half` across from its middle."""
    x, y, _ = run.p(u, v)
    cylinder(half * math.sqrt(2), rise, (x, y, z + rise / 2), m["coping"], verts=4, radius_top=half * 0.22, rot=(0, 0, math.pi / 4), smooth=False)


def _lamp(m, x, y, z, h=0.12):
    """A cast-iron gas lamp on a pier's cap: a moulded base, a short fluted
    shaft, a glazed lantern lit warm, its little hood and a finial."""
    iron = m["cast_iron"]
    cylinder(0.04, 0.035, (x, y, z + 0.0175), iron, verts=10, radius_top=0.028)
    cylinder(0.014, h, (x, y, z + 0.035 + h / 2), iron, verts=8, radius_top=0.011)
    top = z + 0.035 + h
    cylinder(0.026, 0.012, (x, y, top + 0.006), iron, verts=8)
    mb = MeshBuilder("lantern")
    mb.box((x, y, top + 0.058), (0.062, 0.062, 0.09), m["lit"])
    for dx in (-0.031, 0.031):
        for dy in (-0.031, 0.031):
            mb.box((x + dx, y + dy, top + 0.058), (0.009, 0.009, 0.098), iron)
    mb.finish()
    cylinder(0.055, 0.04, (x, y, top + 0.123), iron, verts=8, radius_top=0.01)
    sphere(0.011, (x, y, top + 0.152), iron, subdiv=1)
    return top + 0.16


def _pennant(m, x, y, z0, pole=0.4):
    """A slim iron staff from z0 with a gilt ball, flying a small team
    pennant toward +Y."""
    cylinder(0.007, pole, (x, y, z0 + pole / 2), m["cast_iron"], verts=6, radius_top=0.005)
    sphere(0.013, (x, y, z0 + pole + 0.008), m["gold"], subdiv=1)
    mb = MeshBuilder("pennant")
    top, t = z0 + pole - 0.012, 0.005
    pts = []
    for dx in (-t, t):
        pts += [(x + dx, y, top - 0.07), (x + dx, y + 0.13, top - 0.045), (x + dx, y + 0.13, top - 0.034), (x + dx, y, top)]
    mb.hexa(pts, m["team"])
    mb.finish()


# Posts -------------------------------------------------------------------------


def post(at=(0.0, 0.0), seed=0, pennant=True, slim=False):
    """A square brick pier POST_HALF either side of its middle, on a
    rusticated stone plinth, with long-and-short stone quoins up its
    corners. Its stone cornice starts above a span's railings, so it may
    overhang; a capstone over it carries a lit gas lamp, and a small team
    pennant flies from an iron staff at its back corner."""
    m = _mats()
    run = _Run("x", at)
    h = 0.215 if slim else POST_HALF
    _core(m, run, (-h, h), (-h, h), PIER_TOP)
    inset = 0.045 if slim else 0.055
    for k, (side, plane) in enumerate((("-u", -h), ("-v", -h), ("+u", h), ("+v", h))):
        face = run.face(side, plane)
        _plinth(m, face, -h, h, seed=seed * 13 + k)
        _brick(m, face, -h + inset, h - inset, PLINTH, PIER_TOP - 0.035, seed=seed * 13 + 4 + k)
    qlong, qshort = (0.09, 0.055) if slim else (0.12, 0.07)
    for su in (-1, 1):
        for sv in (-1, 1):
            x, y, _ = run.p(su * h, sv * h)
            quoins(x, y, PLINTH, PIER_TOP - 0.035, m["dressing"], dx=-su, dy=-sv, long=qlong, short=qshort, course=0.082, proud=0.013, seed=seed * 7 + su + 2 * sv)
    # The cap: a bed mould, a cornice overhanging, a capstone.
    run.box((-h - 0.012, h + 0.012), (-h - 0.012, h + 0.012), (PIER_TOP - 0.035, PIER_TOP), m["dressing"])
    c = h + (0.025 if slim else 0.03)
    run.box((-c, c), (-c, c), (PIER_TOP, PIER_TOP + 0.05), m["coping"])
    _capstone(m, run, 0.0, 0.0, c - 0.02, PIER_TOP + 0.05, 0.07)
    if not slim:
        x, y, _ = run.p(0.0, 0.0)
        _lamp(m, x, y, PIER_TOP + 0.12)
        if pennant:
            px, py, _ = run.p(-0.15, 0.15)
            _pennant(m, px, py, PIER_TOP + 0.07)


def wall_pier(at=(0.0, 0.0), seed=0):
    """A slim pier on inner tiles of a diagonal run (variant B): turned 45 deg
    so it sits square to both EW and NS diagonal walls."""
    mdl.rotated(lambda: post(at=at, seed=seed, pennant=False, slim=True), 45)


# Spans -------------------------------------------------------------------------


def _loophole(m, face, u, z=0.62):
    """A rifle loophole: a tall dark slot in a stone surround, with a sill
    and a lintel."""
    face.box(u, z, 0.07, 0.25, 0.01, m["dressing"], bevel=False)
    face.box(u, z, 0.022, 0.17, 0.02, m["window"], out=-0.008, bevel=False)
    face.box(u, z - 0.14, 0.1, 0.03, 0.022, m["coping"])
    face.box(u, z + 0.14, 0.1, 0.035, 0.018, m["coping"])


def span(axis="x", at=(0.0, 0.0), seed=0, cut=True, diag=False):
    """A length of brick curtain wall from the centre of one wall tile to the
    next along `axis`, anchored at the midpoint, between SPAN_FROM and
    SPAN_TO like the plain span (see walls.span): a rusticated stone plinth,
    brick pierced by two loopholes, a saddleback stone coping and a row of
    spear-topped cast-iron railings along its ridge, stopping clear of the
    posts. `cut` leaves its shadow out of the ground the next piece hides.
    With `diag=True`, runs from -√2/2 to +√2/2 (plus a hair of overlap) with
    continuous coping and railings for a diagonal run."""
    m = _mats()
    run = _Run(axis, at)
    if cut and not diag:
        _shadow_cut(run)
    if diag:
        a, b = -DIAG_HALF - DIAG_OVERLAP, DIAG_HALF + DIAG_OVERLAP
    else:
        a, b = SPAN_FROM, SPAN_TO
    t = SPAN_FACE
    pt = SPAN_HALF - 0.014  # its stones stand a little proud, to SPAN_HALF
    run.box((a, b), (-t, t), (0.0, COPING), tint(m["brick"], 0.7), bevel=False)
    run.box((a, b), (-pt, pt), (0.0, PLINTH - 0.035), tint(m["plinth"], 0.7), bevel=False)
    loophole_us = (-0.23, 0.23) if diag else (-0.12, 0.1)
    holes = [(u - 0.04, u + 0.04, 0.47, 0.78) for u in loophole_us]
    for k, (side, s) in enumerate((("-v", -1), ("+v", 1))):
        _plinth(m, run.face(side, s * pt), a, b, seed=seed * 11 + k)
        face = run.face(side, s * t)
        _brick(m, face, a, b, PLINTH, COPING, holes=holes, seed=seed * 11 + 2 + k)
        for u in loophole_us:
            _loophole(m, face, u)
    # The coping: a slab overhanging the brick, weathered to a ridge.
    run.box((a, b), (-SPAN_HALF, SPAN_HALF), (COPING, COPING + 0.035), m["coping"], bevel=False)
    mb = MeshBuilder("coping")
    z0 = COPING + 0.035
    mb.loft([[run.p(u, -SPAN_HALF + 0.012, z0), run.p(u, SPAN_HALF - 0.012, z0), run.p(u, 0.0, RIDGE)] for u in (a, b)], m["coping"])
    mb.finish()
    # Railings along the ridge: two rails, bars and spear heads.
    mb = MeshBuilder("railings")
    iron = m["cast_iron"]
    r0, r1 = (a, b) if diag else (a + TUCK + 0.012, b - 0.012)
    for z in (RIDGE + 0.006, SPIKES - 0.035):
        run.mbox(mb, (r0, r1), (-0.006, 0.006), (z - 0.006, z + 0.006), iron)
    if diag:
        n = 36
        bar_us = [-DIAG_HALF + (k + 0.5) * (2.0 * DIAG_HALF) / n for k in range(n)]
    else:
        n = 12
        bar_us = [r0 + (r1 - r0) * k / n for k in range(n + 1)]
    for u in bar_us:
        run.mbox(mb, (u - 0.0045, u + 0.0045), (-0.0045, 0.0045), (RIDGE - 0.01, SPIKES - 0.022), iron)
        mb.tube([run.p(u, 0.0, SPIKES - 0.026), run.p(u, 0.0, SPIKES)], 0.009, iron, sides=4, radius_end=0.001)
    mb.finish()


# Gates -------------------------------------------------------------------------


def _voussoirs(m, face, r_in, r_out, depth, seed=0):
    """The arch's stones: a ring of voussoirs in two shades round the
    passage's head, from its springing."""
    rng = random.Random(seed)
    mb = MeshBuilder("voussoirs")
    steps = 9
    shades = [m["dressing"], tint(m["dressing"], 0.93), tint(m["dressing"], 1.04)]
    for k in range(steps):
        a0, a1 = math.pi * k / steps + 0.012, math.pi * (k + 1) / steps - 0.012
        ro = r_out + (0.025 if k % 2 == 0 else 0.0)
        loop = []
        for o in (-0.004, depth):
            loop += [
                face.pt(r_in * math.cos(a0), SPRING + r_in * math.sin(a0), o),
                face.pt(ro * math.cos(a0), SPRING + ro * math.sin(a0), o),
                face.pt(ro * math.cos(a1), SPRING + ro * math.sin(a1), o),
                face.pt(r_in * math.cos(a1), SPRING + r_in * math.sin(a1), o),
            ]
        mb.hexa(loop, rng.choice(shades))
    mb.finish()
    face.box(0.0, SPRING + r_out + 0.01, 0.06, 0.1, depth + 0.008, tint(m["coping"], 1.04))  # keystone


def _jambs(m, face, half, depth, seed=0):
    """Long-and-short stone blocks up both sides of the passage, to an
    impost at the springing."""
    rng = random.Random(seed)
    rows = 4
    course = (SPRING - PLINTH) / rows
    for s in (-1, 1):
        for k in range(rows):
            w = 0.07 if (k + (s > 0)) % 2 == 0 else 0.045
            u = s * (half + w / 2)
            z = PLINTH + (k + 0.5) * course
            face.box(u, z, w, course - 0.012, depth, tint(m["dressing"], rng.choice((0.95, 1.0, 1.04))), bevel=False)
        face.box(s * (half + 0.04), SPRING - 0.015, 0.1, 0.03, depth + 0.01, m["coping"])


def _banner(m, face, z_top, w=0.15, h=0.3):
    """A team banner hanging from an iron rod with brass knobs, with a
    swallowtail hem and a gilt band."""
    face.box(0.0, z_top, w + 0.06, 0.016, 0.016, m["cast_iron"], out=0.03, bevel=False)
    for s in (-1, 1):
        sphere(0.014, face.pt(s * (w / 2 + 0.035), z_top, 0.038), m["gold"], subdiv=1)
    face.box(0.0, z_top - h / 2 + 0.02, w, h - 0.06, 0.014, m["team"], out=0.022)
    for s in (-1, 1):
        face.box(s * w / 4, z_top - h + 0.025, w / 2 - 0.01, 0.07, 0.014, m["team"], out=0.022, tilt=s * 0.35)
    face.box(0.0, z_top - 0.05, w, 0.018, 0.008, m["gold"], out=0.036, bevel=False)


def _iron_gate(m, run, s, v):
    """One leaf of wrought-iron gates, swung right open and folded back
    flat in front of a tower (side `s`), at v: a frame of rails and stiles,
    bars with gilt spear heads and a scrolled arc over the middle rail."""
    mb = MeshBuilder("iron_gate")
    iron = m["cast_iron"]
    u0, u1 = sorted((s * PASSAGE, s * (PASSAGE + LEAF)))
    t = 0.006
    for z0, z1 in ((0.03, 0.055), (0.24, 0.258), (0.47, 0.49)):
        run.mbox(mb, (u0, u1), (v - t, v + t), (z0, z1), iron)
    for u in (u0 + 0.008, u1 - 0.008):
        run.mbox(mb, (u - 0.008, u + 0.008), (v - t - 0.002, v + t + 0.002), (0.02, 0.5), iron)
    n = 6
    tips = []
    for k in range(1, n):
        u = u0 + (u1 - u0) * k / n
        top = 0.54 + 0.025 * math.sin(math.pi * k / n)
        run.mbox(mb, (u - 0.0035, u + 0.0035), (v - 0.0035, v + 0.0035), (0.04, top), iron)
        tips.append((u, top))
    # A scrolled arc between the middle and top rails.
    steps = 8
    mid, r = (u0 + u1) / 2, (u1 - u0) / 2 - 0.01
    for k in range(steps):
        a0, a1 = math.pi * k / steps, math.pi * (k + 1) / steps
        _bar(mb, run, (mid + r * math.cos(a0), v, 0.27 + 0.18 * math.sin(a0)), (mid + r * math.cos(a1), v, 0.27 + 0.18 * math.sin(a1)), 0.008, 0.008, iron)
    mb.finish()
    gilt = MeshBuilder("gate_tips")
    for u, top in tips:
        gilt.tube([run.p(u, v, top - 0.003), run.p(u, v, top + 0.035)], 0.01, m["gold"], sides=4, radius_end=0.001)
    gilt.finish()
    hx, hy, _ = run.p(s * (PASSAGE + 0.012), v - 0.012)
    for z in (0.1, 0.42):
        cylinder(0.009, 0.05, (hx, hy, z), iron, verts=6)


def gate(axis="x", at=(0.0, 0.0), seed=0, tier=0, wings=True, run_half=GATEHOUSE_RUN_HALF):
    """A brick gatehouse in a run of wall along `axis`, on the plain
    gatehouse's plan (see walls.gate): a passage straight through it,
    crossing the run, under a round arch dressed in pale stone, its
    wrought-iron gates folded back open against two square brick towers
    that flank the arch in front. The towers have stone quoins and caps,
    each with a lit gas lamp; a team banner hangs over the arch, and a
    stone pediment with a team roundel stands over the cornice. Where the
    spans meet it, it keeps to a post's width; the cornices that overhang
    start above the spans."""
    m = _mats()
    run = _Run(axis, at)
    brick, dressing = m["brick"], m["dressing"]
    g, d, p, f = POST_HALF, GATE_HALF, PASSAGE, FACADE
    ti, to, tf = TOWER_IN, TOWER_OUT, TOWER_FRONT
    # The piers, the block over the arch, the vault and the towers.
    for s in (-1, 1):
        _core(m, run, tuple(sorted((s * p, s * ti))), (-f, d), GATE_TOP, 0.62)
        _core(m, run, tuple(sorted((s * ti, s * g))), (-d, d), GATE_TOP, 0.62)
        _core(m, run, tuple(sorted((s * ti, s * to))), (-tf, -d), TOWER_TOP, 0.62)
    crown = SPRING + p + 0.03
    run.box((-p, p), (-f, d), (crown, GATE_TOP), tint(brick, 0.62), bevel=False)
    _passage_vault(run, tint(brick, 0.42))
    run.box((-p, p), (-f, d), (0.0, 0.012), m["paving"], bevel=False)

    # Faces: the facade round the arch, the back, the sides, the towers.
    # The brick stops at the passage; the stone jambs and voussoirs, proud
    # of it, cover its ragged edge.
    ring = 0.065
    opening = (-p, p, 0.0, SPRING + p)
    front = run.face("-v", -f)
    _plinth(m, front, -ti, ti, holes=((-p, p, 0.0, 1.0),), seed=seed * 5 + 1)
    _brick(m, front, -ti, ti, PLINTH, GATE_TOP, holes=(opening,), seed=seed * 5 + 2)
    _jambs(m, front, p, 0.014, seed=seed + 1)
    _voussoirs(m, front, p, p + ring, 0.018, seed=seed + 2)
    back = run.face("+v", d)
    _plinth(m, back, -g, g, holes=((-p, p, 0.0, 1.0),), seed=seed * 5 + 3)
    _brick(m, back, -g, g, PLINTH, GATE_TOP, holes=(opening,), seed=seed * 5 + 4)
    _jambs(m, back, p, 0.014, seed=seed + 3)
    _voussoirs(m, back, p, p + ring, 0.018, seed=seed + 4)
    # The passage walls, in shadow: darker brick over the plinth.
    for k, (side, plane) in enumerate((("+u", -p), ("-u", p))):
        face = run.face(side, plane)
        masonry(face, -f, d, 0.0, PLINTH - 0.035, tint(m["plinth"], 0.7), block=(0.2, 0.082), proud=0.006, seed=seed * 5 + 14 + k, shade=0.06)
        masonry(face, -f, d, PLINTH, SPRING, tint(brick, 0.72), block=(0.13, 0.055), proud=0.006, gap=0.011, seed=seed * 5 + 16 + k, shade=0.1, rough=0.08)
    for k, (side, plane) in enumerate((("-u", -g), ("+u", g))):
        face = run.face(side, plane)
        _plinth(m, face, -d, d, seed=seed * 5 + 5 + k)
        _brick(m, face, -d, d, PLINTH, GATE_TOP, seed=seed * 5 + 6 + k)
    for s in (-1, 1):
        a, b = sorted((s * ti, s * to))
        tfront = run.face("-v", -tf)
        _plinth(m, tfront, a, b, seed=seed * 5 + 8 + s)
        _brick(m, tfront, a, b, PLINTH, TOWER_TOP, seed=seed * 5 + 9 + s)
        outer = run.face("-u" if s < 0 else "+u", s * to)
        _plinth(m, outer, -tf, -d, seed=seed * 5 + 10 + s)
        _brick(m, outer, -tf, -d, PLINTH, TOWER_TOP, seed=seed * 5 + 11 + s)
        # Above the roof the tower's back and inner sides show too.
        _brick(m, run.face("+v", -d), a, b, GATE_TOP, TOWER_TOP, seed=seed * 5 + 12 + s)
        _brick(m, run.face("+u" if s < 0 else "-u", s * ti), -tf, -d, GATE_TOP, TOWER_TOP, seed=seed * 5 + 13 + s)
        x, y, _ = run.p(s * to, -tf)
        dx, dy = run.dirs(-s, 1)
        quoins(x, y, PLINTH, TOWER_TOP - 0.035, dressing, dx=dx, dy=dy, long=0.1, short=0.06, course=0.082, proud=0.013, seed=seed + s)
        # The towers' caps: a bed mould, a cornice, a capstone and a lamp.
        uu, vv = (ti + to) / 2 * s, (-tf - d) / 2
        run.box((a - 0.01, b + 0.01), (-tf - 0.01, -d + 0.01), (TOWER_TOP - 0.035, TOWER_TOP), dressing)
        run.box((a - 0.022, b + 0.022), (-tf - 0.022, -d + 0.022), (TOWER_TOP, TOWER_TOP + 0.045), m["coping"])
        _capstone(m, run, uu, vv, 0.075, TOWER_TOP + 0.045, 0.035)
        lx, ly, _ = run.p(uu, vv)
        _lamp(m, lx, ly, TOWER_TOP + 0.08, h=0.045)
        _iron_gate(m, run, s, -tf - 0.014)

    # The cornice round the gatehouse and its facade, a low blocking course
    # with a stone coping round a leaded roof, and the pediment.
    top = GATE_TOP
    run.box((-g - 0.012, g + 0.012), (-d - 0.012, d + 0.012), (top - 0.03, top), dressing)
    run.box((-ti + 0.005, ti - 0.005), (-f - 0.012, -d), (top - 0.03, top), dressing)
    run.box((-g - 0.026, g + 0.026), (-d - 0.026, d + 0.026), (top, top + 0.045), m["coping"])
    run.box((-ti + 0.005, ti - 0.005), (-f - 0.026, -d), (top, top + 0.045), m["coping"])
    deck = top + 0.045
    run.box((-g + 0.02, g - 0.02), (-d + 0.02, d - 0.02), (deck, deck + 0.01), m["lead"], bevel=False)
    pw, ph = 0.045, 0.05
    for s in (-1, 1):
        run.box((-g, g), tuple(sorted((s * d, s * (d - pw)))), (deck, deck + ph), tint(brick, 0.9))
        run.box(tuple(sorted((s * g, s * (g - pw)))), (-d + pw, d - pw), (deck, deck + ph), tint(brick, 0.9))
        run.box((-g - 0.006, g + 0.006), tuple(sorted((s * (d + 0.006), s * (d - pw - 0.006)))), (deck + ph, deck + ph + 0.016), m["coping"])
        run.box(tuple(sorted((s * (g + 0.006), s * (g - pw - 0.006)))), (-d, d), (deck + ph, deck + ph + 0.016), m["coping"])
    pf = -f - 0.022
    mb = MeshBuilder("pediment")
    rise = 0.17
    mb.loft([[run.p(-ti, v, deck), run.p(ti, v, deck), run.p(0.0, v, deck + rise)] for v in (pf, pf + 0.07)], m["coping"])
    # Its raking cornice, a little proud.
    for s in (-1, 1):
        _bar(mb, run, (s * (ti + 0.012), pf - 0.006, deck + 0.004), (0.0, pf - 0.006, deck + rise + 0.016), 0.022, 0.022, m["coping"])
    mb.finish()
    pface = run.face("-v", pf)
    rot = mdl._disc_rot(pface)
    x, y, z = pface.pt(0.0, deck + 0.065, 0.004)
    cylinder(0.036, 0.012, (x, y, z), m["team"], verts=16, rot=rot)
    x, y, z = pface.pt(0.0, deck + 0.065, 0.0)
    cylinder(0.046, 0.008, (x, y, z), m["gold"], verts=16, rot=rot)
    _banner(m, front, top - 0.06, w=0.15, h=0.3)
    if wings:
        rh = run_half
        for s in (-1, 1):
            a, b = sorted((s * POST_HALF, s * rh))
            _core(m, run, (a, b), (-d, d), GATE_TOP, 0.62)
            for k, (side, plane, ua, ub) in enumerate(
                (
                    ("-v", -d, a, b),
                    ("+v", d, a, b),
                    ("-u" if s < 0 else "+u", a if s < 0 else b, -d, d),
                )
            ):
                face = run.face(side, plane)
                _plinth(m, face, ua, ub, seed=seed * 5 + 20 + s * 3 + k)
                _brick(m, face, ua, ub, PLINTH, GATE_TOP, seed=seed * 5 + 21 + s * 3 + k)
            run.box((a - 0.012, b + 0.012), (-d - 0.012, d + 0.012), (top - 0.03, top), dressing)
            run.box((a - 0.026, b + 0.026), (-d - 0.026, d + 0.026), (top, top + 0.045), m["coping"])
            run.box((a + 0.02, b - 0.02), (-d + 0.02, d - 0.02), (deck, deck + 0.01), m["lead"], bevel=False)
    deck = GATE_TOP + 0.02
    if wings:
        if tier >= 1:
            run.box((-ti + 0.02, ti - 0.02), (-f - 0.22, -f - 0.02), (deck, deck + 0.12), m["wood"], bevel=False)
            run.box((-ti + 0.04, ti - 0.04), (-f - 0.2, -f - 0.04), (deck + 0.12, deck + 0.26), m["cast_iron"], bevel=False)
            for u in (-0.55, 0.0, 0.55):
                front.box(u, deck + 0.2, 0.2, 0.1, 0.04, m["cast_iron"], out=-0.03, bevel=False)
                front.box(u, deck + 0.1, 0.16, 0.05, 0.03, dressing, out=-0.02, bevel=False)
        if tier >= 2:
            run.box((-ti + 0.03, ti - 0.03), (-f - 0.06, -d + 0.06), (deck + 0.1, deck + 0.32), m["cast_iron"], bevel=False)
            for u in (-0.5, 0.0, 0.5):
                front.box(u, deck + 0.3, 0.1, 0.12, 0.035, m["cast_iron"], out=-0.02, bevel=False)
        if tier >= 3:
            run.box((-0.48, 0.48), (-f + 0.02, -d + 0.02), (deck + 0.32, deck + 0.48), m["cast_iron"], bevel=False)
            front.box(0.0, deck + 0.4, 0.2, 0.14, 0.05, m["cast_iron"], out=-0.02, bevel=False)
            cylinder(0.045, 0.24, run.p(0.0, -f - 0.1, deck + 0.42), m["cast_iron"], verts=12)
        if tier >= 4:
            run.box((-0.72, 0.72), (-f - 0.1, -d + 0.04), (deck + 0.32, deck + 0.58), tint(m["cast_iron"], 0.88), bevel=False)
            for s in (-1, 1):
                front.box(s * 0.62, deck + 0.46, 0.16, 0.2, 0.06, m["cast_iron"], out=-0.02, bevel=False)
                cylinder(0.04, 0.32, run.p(s * 0.62, -f - 0.12, deck + 0.5), m["cast_iron"], verts=10)
    else:
        g = GATE_HALF
        if tier >= 1:
            run.box((-g + 0.02, g - 0.02), (-f - 0.12, -f - 0.02), (deck, deck + 0.12), m["wood"], bevel=False)
            run.box((-g + 0.04, g - 0.04), (-f - 0.1, -f - 0.04), (deck + 0.12, deck + 0.22), m["cast_iron"], bevel=False)
        if tier >= 2:
            run.box((-g + 0.03, g - 0.03), (-f - 0.06, -d + 0.06), (deck + 0.1, deck + 0.28), m["cast_iron"], bevel=False)
            front.box(0.0, deck + 0.24, 0.1, 0.1, 0.035, m["cast_iron"], out=-0.02, bevel=False)
        if tier >= 3:
            run.box((-0.28, 0.28), (-f + 0.02, -d + 0.02), (deck + 0.28, deck + 0.42), m["cast_iron"], bevel=False)
            cylinder(0.035, 0.18, run.p(0.0, -f - 0.08, deck + 0.36), m["cast_iron"], verts=10)
        if tier >= 4:
            run.box((-g + 0.04, g - 0.04), (-f - 0.08, -d + 0.04), (deck + 0.28, deck + 0.48), tint(m["cast_iron"], 0.88), bevel=False)
            for s in (-1, 1):
                front.box(s * 0.2, deck + 0.38, 0.12, 0.16, 0.05, m["cast_iron"], out=-0.02, bevel=False)


# Sprites and portraits ---------------------------------------------------------


def wall_post():
    post()


def wall_span_x():
    span("x")


def wall_span_z():
    span("z")


def gate_x():
    gate("x")


def gate_z():
    gate("z")


def gate_x_w1():
    gate("x", tier=1)


def gate_z_w1():
    gate("z", tier=1)


def gate_x_w2():
    gate("x", tier=2)


def gate_z_w2():
    gate("z", tier=2)


def gate_x_w3():
    gate("x", tier=3)


def gate_z_w3():
    gate("z", tier=3)


def gate_x_w4():
    gate("x", tier=4)


def gate_z_w4():
    gate("z", tier=4)


def gate_small_x():
    gate("x", wings=False)


def gate_small_z():
    gate("z", wings=False)


def gate_small_x_w1():
    gate("x", tier=1, wings=False)


def gate_small_z_w1():
    gate("z", tier=1, wings=False)


def gate_small_x_w2():
    gate("x", tier=2, wings=False)


def gate_small_z_w2():
    gate("z", tier=2, wings=False)


def gate_small_x_w3():
    gate("x", tier=3, wings=False)


def gate_small_z_w3():
    gate("z", tier=3, wings=False)


def gate_small_x_w4():
    gate("x", tier=4, wings=False)


def gate_small_z_w4():
    gate("z", tier=4, wings=False)


def wall_span_screen_ew():
    mdl.rotated(lambda: span("x", seed=4, cut=False, diag=True), -45)


def wall_span_screen_ns():
    mdl.rotated(lambda: span("x", seed=5, cut=False, diag=True), 45)


def gate_diag_ew():
    mdl.rotated(lambda: gate("x", seed=11, run_half=math.sqrt(2.0)), -45)


def gate_diag_ns():
    mdl.rotated(lambda: gate("x", seed=12, run_half=math.sqrt(2.0)), 45)


def gate_small_ew():
    mdl.rotated(lambda: gate("x", seed=11, wings=False), -45)


def gate_small_ns():
    mdl.rotated(lambda: gate("x", seed=12, wings=False), 45)


def wall_portrait():
    """A short straight run: three piers and the two spans between them."""
    for k, x in enumerate((-1.0, 0.0, 1.0)):
        post(at=(x, 0.0), seed=k)
    for k, x in enumerate((-0.5, 0.5)):
        span("x", at=(x, 0.0), seed=k, cut=False)


def gate_portrait():
    """The gatehouse with a stretch of wall either side."""
    gate("x")
    for k, x in enumerate((-1.0, 1.0)):
        post(at=(x, 0.0), seed=k + 3)
    for k, x in enumerate((-0.5, 0.5)):
        span("x", at=(x, 0.0), seed=k + 3, cut=False)


LOOKS = {
    "wall_post": wall_post,
    "wall_pier": wall_pier,
    "wall_span_x": wall_span_x,
    "wall_span_z": wall_span_z,
    "wall_span_screen_ew": wall_span_screen_ew,
    "wall_span_screen_ns": wall_span_screen_ns,
    "gate_diag_ew": gate_diag_ew,
    "gate_diag_ns": gate_diag_ns,
    "gate_x": gate_x,
    "gate_z": gate_z,
    "gate_x_w1": gate_x_w1,
    "gate_z_w1": gate_z_w1,
    "gate_x_w2": gate_x_w2,
    "gate_z_w2": gate_z_w2,
    "gate_x_w3": gate_x_w3,
    "gate_z_w3": gate_z_w3,
    "gate_x_w4": gate_x_w4,
    "gate_z_w4": gate_z_w4,
    "gate_small_x": gate_small_x,
    "gate_small_z": gate_small_z,
    "gate_small_ew": gate_small_ew,
    "gate_small_ns": gate_small_ns,
    "gate_small_x_w1": gate_small_x_w1,
    "gate_small_z_w1": gate_small_z_w1,
    "gate_small_x_w2": gate_small_x_w2,
    "gate_small_z_w2": gate_small_z_w2,
    "gate_small_x_w3": gate_small_x_w3,
    "gate_small_z_w3": gate_small_z_w3,
    "gate_small_x_w4": gate_small_x_w4,
    "gate_small_z_w4": gate_small_z_w4,
}
PORTRAIT_LOOKS = {"wall": wall_portrait, "gate": gate_portrait}
