"""Walls and gates in the Modern era (about 1940 to today), one look for
every culture: precast concrete, steel, razor wire and floodlights. See
walls.py for how the game puts a wall together from these pieces and why
they meet where they do, and render_all.py, "Eras".

- `wall_post`: a square concrete pillar on a dark footing, streaked by the
  rain, a plain team band a little below its thin cap slab, and a pair of
  floodlights on a steel mast, lit and aimed down at the ground in front.
- `wall_span_x` / `wall_span_z`: precast concrete panels standing on a
  footing, the seams between them dark, under a capping beam with steel
  brackets carrying a coil of dark razor wire along the top.
- `gate_x` / `gate_z`: a checkpoint: a concrete gatehouse with a square
  passage under a beam carrying a team sign, two concrete blockhouses in
  front with slit windows, team bands and floodlights, a boom barrier
  striped team and white raised before one of them, razor wire along the
  roof's front and the team flag on a mast behind.

The pieces keep the plain ones' joining geometry: a span runs from
`walls.SPAN_FROM` to `walls.SPAN_TO` and is no thicker than
`walls.SPAN_HALF`, and up to the top of a span's wire nothing of a post or
gate reaches past `walls.POST_HALF` along the run; the caps that overhang
start above it. Team colour is only on the posts' bands and the gate's
sign, bands, boom and flag.
"""

import math
import random

import modern
import modern_military
from kit import MeshBuilder, box, cylinder, paint, solid_emission, sphere, tint
from models import _root, rotated
from walls import (
    DIAG_HALF,
    DIAG_OVERLAP,
    FACADE,
    GATE_HALF,
    GATEHOUSE_RUN_HALF,
    GATE_X_BOUNDS,
    GATE_Z_BOUNDS,
    PASSAGE,
    POST_HALF,
    SPAN_FROM,
    SPAN_TO,
    TOWER_FRONT,
    TOWER_IN,
    TOWER_OUT,
    TUCK,
    _Run,
    _shadow_cut,
)

FOOTING = 0.06  # the top of the dark concrete footing, on every piece
PANEL_HALF = 0.14  # a span's panels, from its middle (its footing reaches 0.17)
PANEL_TOP = 0.96  # where a span's panels stop, under the capping beam
CAPPING = 0.995  # the top of the capping beam
WIRE_Z, WIRE_R = 1.076, 0.07  # the razor wire coil's axis and radius
WIRE = 0.0075  # the wire's own radius
PILLAR_TOP = 1.2  # a post's pillar stops here, its cap above (clear of the wire)
PASS_TOP = 0.62  # the top of the gate's passage
GATE_TOP = 1.16  # the gatehouse's walls stop here, its coping above (clear of the wire)
TOWER_TOP = 1.34  # the blockhouses' walls stop here

# The boom barrier stands out in front of the gate (to 0.54 tiles from its
# middle), a little past the plain gate's bounds.
LOOK_BOUNDS = {
    "gate_x": GATE_X_BOUNDS,
    "gate_z": GATE_Z_BOUNDS,
}


def _mats():
    """The era's palette and the military one, plus the walls' own
    (`modwall_`)."""
    m = modern_military._mil(modern.mats())
    m.update(
        {
            # The walls' own concrete: a mid, slightly warm grey, darker
            # than the medieval stone and the Industrial dressings.
            "panel": paint("modwall_panel", (0.29, 0.275, 0.25), (0.215, 0.2, 0.18), scale=6),
            "pillar": paint("modwall_pillar", (0.27, 0.26, 0.24), (0.2, 0.19, 0.175), scale=7),
            "cap": paint("modwall_cap", (0.33, 0.32, 0.295), (0.25, 0.24, 0.22), scale=7),
            "beam": paint("modwall_beam", (0.2, 0.195, 0.185), (0.15, 0.145, 0.135), scale=7),
            "roof": paint("modwall_roof", (0.3, 0.29, 0.27), (0.22, 0.21, 0.2), scale=14),
            "footing": paint("modwall_footing", (0.17, 0.165, 0.155), (0.12, 0.115, 0.11), scale=8),
            "flood": solid_emission("modwall_flood", (1.0, 0.86, 0.48)),
            "joint": paint("modwall_joint", (0.07, 0.07, 0.07), (0.05, 0.05, 0.05), scale=10),
            "bunker_wall": paint("modwall_bunker", (0.235, 0.23, 0.215), (0.175, 0.17, 0.16), scale=6),
            "wire": paint("modwall_wire", (0.07, 0.07, 0.08), (0.04, 0.04, 0.05), scale=20, roughness=0.45, metallic=0.4),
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


def _coil(m, run, u0, u1, v, z, r, pitch=0.03, name="razor_wire"):
    """A coil of razor wire along u from u0 to u1, round the line (v, z):
    a helix of dark steel wire, which at the game's scale reads as a dark
    coiled line along the wall's top."""
    turns = max(1, round((u1 - u0) / pitch))
    n = turns * 14
    pts = []
    for k in range(n + 1):
        t = k / n
        a = 2 * math.pi * turns * t
        pts.append(run.p(u0 + (u1 - u0) * t, v + r * math.cos(a), z + r * math.sin(a)))
    mb = MeshBuilder(name)
    mb.tube(pts, WIRE, m["wire"], sides=4, smooth=False)
    return mb.finish()


def _band(m, run, u, v, z0, z1):
    """A plain band of team colour painted round a block over u = (u0, u1),
    v = (v0, v1) (barely proud of its faces)."""
    mb = MeshBuilder("band")
    zc, h = (z0 + z1) / 2, z1 - z0
    for side, plane, (a, b) in (("-u", u[0], v), ("+u", u[1], v), ("-v", v[0], u), ("+v", v[1], u)):
        run.face(side, plane).mbox(mb, (a + b) / 2, zc, b - a, h, 0.0055, m["team"], out=-0.004)
    return mb.finish()


def _floodlight(m, x, y, z, mast=0.24, lamps=2, turn=-math.pi / 4):
    """A steel mast with a bar of floodlights at the top, their lit faces
    aimed down toward `turn` (toward the camera by default)."""
    cylinder(0.032, 0.025, (x, y, z + 0.0125), m["steel"], verts=8)
    cylinder(0.013, mast, (x, y, z + mast / 2), m["steel"], verts=8, radius_top=0.01)
    head = _root(x, y, z + mast, turn)
    pitch = 0.094
    box((0.03 + pitch * lamps, 0.016, 0.016), (0, 0.0, 0.0), m["steel"], parent=head, bevel=False)
    for k in range(lamps):
        lamp = _root((k - (lamps - 1) / 2) * pitch, 0.0, -0.008, 0.0)
        lamp.parent = head
        lamp.rotation_euler = (0.3, 0.0, 0.0)
        box((0.086, 0.04, 0.072), (0, -0.022, 0.0), m["steel"], parent=lamp)
        box((0.074, 0.006, 0.06), (0, -0.044, 0.0), m["flood"], parent=lamp, bevel=False)
    return head


# Posts -------------------------------------------------------------------------


def post(at=(0.0, 0.0), seed=0):
    """A square concrete pillar POST_HALF either side of its middle on a
    dark footing, with a construction joint across it, streaked by the
    rain. A plain team band runs round it a little below a thin cap slab,
    which starts above a span's wire and may overhang; a mast with a pair
    of floodlights, the highest thing on it, stands on the cap."""
    m = _mats()
    run = _Run("x", at)
    h = POST_HALF
    run.box((-h, h), (-h, h), (0.0, FOOTING), m["footing"], bevel=False)
    run.box((-h, h), (-h, h), (FOOTING, PILLAR_TOP), m["pillar"])
    mb = MeshBuilder("joints")
    for side, plane in (("-u", -h), ("-v", -h), ("+u", h), ("+v", h)):
        face = run.face(side, plane)
        face.mbox(mb, 0.0, 0.58, 2 * h - 0.03, 0.009, 0.004, m["joint"], out=-0.003)
        # Form-tie holes either side of the joint.
        for u in (-0.13, 0.13):
            for z in (0.34, 0.82):
                face.mbox(mb, u, z, 0.016, 0.016, 0.004, m["joint"], out=-0.003)
    mb.finish()
    # Rain has streaked it down from the cap.
    rng = random.Random(seed + 5)
    mb = MeshBuilder("streaks")
    for side, plane in (("-u", -h), ("-v", -h), ("+u", h), ("+v", h)):
        face = run.face(side, plane)
        for _ in range(4):
            u, ln = rng.uniform(-h + 0.04, h - 0.04), rng.uniform(0.15, 0.5)
            face.mbox(mb, u, PILLAR_TOP - 0.06 - ln / 2, rng.uniform(0.015, 0.035), ln, 0.004, tint(m["pillar"], rng.uniform(0.66, 0.76)), out=-0.003)
    mb.finish()
    _band(m, run, (-h, h), (-h, h), PILLAR_TOP - 0.13, PILLAR_TOP - 0.065)
    c = h + 0.012
    cap = PILLAR_TOP + 0.032
    run.box((-c, c), (-c, c), (PILLAR_TOP, cap), m["cap"])
    x, y, _ = run.p(0.0, 0.0)
    _floodlight(m, x, y, cap, mast=0.3)


# Spans -------------------------------------------------------------------------


def span(axis="x", at=(0.0, 0.0), seed=0, cut=True, diag=False):
    """A length of precast concrete wall from the centre of one wall tile to
    the next along `axis`, anchored at the midpoint, between SPAN_FROM and
    SPAN_TO like the plain span (see walls.span): three panels standing on
    a dark footing with dark seams between them, a capping beam, and steel
    brackets carrying a coil of razor wire, which stops clear of the posts.
    `cut` leaves its shadow out of the ground the next piece hides."""
    m = _mats()
    run = _Run(axis, at)
    if cut and not diag:
        _shadow_cut(run)
    if diag:
        a, b = -DIAG_HALF - DIAG_OVERLAP, DIAG_HALF + DIAG_OVERLAP
    else:
        a, b = SPAN_FROM, SPAN_TO
    t = PANEL_HALF
    run.box((a, b), (-0.17, 0.17), (0.0, FOOTING), m["footing"], bevel=False)
    run.box((a, b), (-t + 0.01, t - 0.01), (FOOTING, PANEL_TOP), m["joint"], bevel=False)
    # The panels: the first reaches into the post at the -x end, the last
    # stops flush with the next one's face.
    seams = [a + TUCK + (b - a - TUCK) * k / 3 for k in (1, 2)]
    edges = [a, *seams, b]
    mb = MeshBuilder("panels")
    for k in range(3):
        u0 = edges[k] + (0.0 if k == 0 else 0.005)
        u1 = edges[k + 1] - (0.0 if k == 2 else 0.005)
        shade = tint(m["panel"], (0.97, 1.03, 0.99)[(k + seed) % 3])
        run.mbox(mb, (u0, u1), (-t, t), (FOOTING, PANEL_TOP), shade)
        # A lifting anchor's recess near the top of each panel, and weep
        # stains under it.
        for s in (-1, 1):
            face = run.face("-v" if s < 0 else "+v", s * t)
            face.mbox(mb, (u0 + u1) / 2, PANEL_TOP - 0.07, 0.03, 0.022, 0.003, m["joint"], out=-0.002)
    mb.finish()
    run.box((a, b), (-t - 0.012, t + 0.012), (PANEL_TOP, CAPPING), m["cap"], bevel=False)
    # Brackets at the seams, and the coil over them.
    mb = MeshBuilder("brackets")
    r0, r1 = a + TUCK + 0.012, b - 0.012
    for u in (r0 + 0.01, *seams, r1 - 0.01):
        run.mbox(mb, (u - 0.006, u + 0.006), (-0.006, 0.006), (CAPPING, WIRE_Z + WIRE_R - 0.012), m["steel"])
        run.mbox(mb, (u - 0.006, u + 0.006), (-0.04, 0.04), (CAPPING, CAPPING + 0.012), m["steel"])
    for z in (WIRE_Z - 0.01, WIRE_Z + 0.03):
        run.mbox(mb, (r0, r1), (-0.003, 0.003), (z - 0.003, z + 0.003), m["wire"])
    mb.finish()
    _coil(m, run, r0, r1, 0.0, WIRE_Z, WIRE_R)


def _wing_wall(m, run, a, b, d, seed):
    """Curtain wing with the same panel face and cap as a span."""
    t = PANEL_HALF
    run.box((a, b), (-d, d), (0.0, FOOTING), m["footing"], bevel=False)
    mb = MeshBuilder("wing_panels")
    shade = tint(m["panel"], (0.97, 1.03, 0.99)[seed % 3])
    run.mbox(mb, (a + TUCK * 0.5, b - 0.005), (-t, t), (FOOTING, PANEL_TOP), shade)
    mb.finish()
    run.box((a, b), (-t - 0.012, t + 0.012), (PANEL_TOP, CAPPING), m["cap"], bevel=False)
    _band(m, run, (a, b), (-d, d), PANEL_TOP - 0.13, PANEL_TOP - 0.065)


def wall_span_screen_ew():
    rotated(lambda: span("x", seed=4, cut=False, diag=True), -45)


def wall_span_screen_ns():
    rotated(lambda: span("x", seed=5, cut=False, diag=True), 45)


# Gates -------------------------------------------------------------------------


def _slit(m, face, u, z, w=0.075):
    """A firing slit: a dark slot under a concrete hood."""
    face.box(u, z, w, 0.036, 0.02, m["interior"], out=-0.012, bevel=False)
    face.box(u, z + 0.03, w + 0.04, 0.018, 0.028, m["cap"])
    face.box(u, z - 0.024, w + 0.02, 0.012, 0.016, m["cap"], bevel=False)


def _boom(m, run, u, v, lift=1.36, length=0.44):
    """A boom barrier raised to `lift` radians: a steel housing, the arm
    striped in team colour and white rising from its pivot over the
    passage, and its counterweight."""
    run.box((u - 0.032, u + 0.032), (v - 0.026, v + 0.026), (0.0, 0.16), m["steel"])
    run.box((u - 0.04, u + 0.04), (v - 0.032, v + 0.032), (0.16, 0.172), m["iron"])
    pz, pv = 0.135, v - 0.04
    mb = MeshBuilder("boom")
    ca, sa = math.cos(lift), math.sin(lift)
    n = 8
    seg = length / n
    for k in range(n):
        s0, s1 = 0.03 + seg * k + 0.001, 0.03 + seg * (k + 1) - 0.001
        _bar(mb, run, (u + ca * s0, pv, pz + sa * s0), (u + ca * s1, pv, pz + sa * s1), 0.024, 0.03, m["team"] if k % 2 == 0 else m["white"])
    _bar(mb, run, (u - ca * 0.09, pv, pz - sa * 0.09), (u + ca * 0.03, pv, pz + sa * 0.03), 0.034, 0.045, m["iron"])
    mb.finish()
    x, y, _ = run.p(u, pv)
    cylinder(0.014, 0.02, (x, y, pz), m["steel"], verts=8, rot=(0, math.pi / 2, 0) if run.swap else (math.pi / 2, 0, 0))


def gate(axis="x", at=(0.0, 0.0), seed=0, tier=0, wings=True):
    """A checkpoint in a run of wall along `axis`, on the plain gatehouse's
    plan (see walls.gate): a concrete gatehouse with a square passage
    straight through it, crossing the run, under a beam carrying a team
    sign; two concrete blockhouses in front either side of it, with slit
    windows, team bands and floodlights on their roof slabs; a boom
    barrier raised before the left one; razor wire along the roof's front
    and the team flag on a mast behind. Where the spans meet it, it keeps
    to a post's width; the copings that overhang start above the spans."""
    m = _mats()
    run = _Run(axis, at)
    import building_finish

    building_finish.gate_lights(run, TOWER_FRONT, 2)
    g, d, p, f = POST_HALF, GATE_HALF, PASSAGE, FACADE
    ti, to, tf = TOWER_IN, TOWER_OUT, TOWER_FRONT
    conc, dark = m["pillar"], m["beam"]
    foot = m["footing"]
    # The walls either side of the passage, the beam over it, the blockhouses.
    for s in (-1, 1):
        run.box(tuple(sorted((s * p, s * ti))), (-f, d), (0.0, GATE_TOP), conc, bevel=False)
        run.box(tuple(sorted((s * ti, s * g))), (-d, d), (0.0, GATE_TOP), conc, bevel=False)
        run.box(tuple(sorted((s * ti, s * to))), (-tf, -d), (0.0, TOWER_TOP), m["bunker_wall"], bevel=False)
    run.box((-p, p), (-f, d), (PASS_TOP, GATE_TOP), conc, bevel=False)
    # Footings round it all.
    for s in (-1, 1):
        run.box(tuple(sorted((s * p, s * g))), (-d - 0.006, d + 0.006), (0.0, FOOTING), foot, bevel=False)
        run.box(tuple(sorted((s * p, s * (to + 0.006)))), (-tf - 0.006, -d), (0.0, FOOTING), foot, bevel=False)
    # The passage: a dark soffit, darker walls, a tarmac floor with kerbs.
    run.box((-p, p), (-f, d), (PASS_TOP - 0.012, PASS_TOP), tint(dark, 0.6), bevel=False)
    run.box((-p, p), (-f - 0.02, d + 0.01), (0.0, 0.012), m["tarmac"], bevel=False)
    mb = MeshBuilder("passage")
    for s in (-1, 1):
        face = run.face("+u" if s < 0 else "-u", s * p)
        face.mbox(mb, (-f + d) / 2, (FOOTING + PASS_TOP) / 2, f + d, PASS_TOP - FOOTING, 0.004, tint(conc, 0.7), out=-0.003)
        for k in range(6):
            v = -f + (f + d) * (k + 0.5) / 6
            run.mbox(mb, tuple(sorted((s * p, s * (p - 0.025)))), (v - (f + d) / 12 + 0.003, v + (f + d) / 12 - 0.003), (0.0, 0.035), m["yellow"] if k % 2 == 0 else m["tarmac"])
    mb.finish()

    # The facade: seams, the beam over the passage, the team sign on it.
    front = run.face("-v", -f)
    mb = MeshBuilder("facade")
    for u in (-p - 0.004, p + 0.004):
        front.mbox(mb, u, (PASS_TOP + GATE_TOP) / 2, 0.008, GATE_TOP - PASS_TOP, 0.004, m["joint"], out=-0.003)
    front.mbox(mb, 0.0, PASS_TOP + 0.03, 2 * ti, 0.06, 0.024, dark)
    mb.finish()
    front.box(0.0, 0.83, 0.3, 0.17, 0.008, m["white"], out=0.006, bevel=False)
    front.box(0.0, 0.83, 0.28, 0.15, 0.01, m["team"], out=0.008, bevel=False)
    for z in (0.855, 0.805):  # its lettering, in white
        front.box(0.0, z, 0.2 if z > 0.83 else 0.14, 0.016, 0.004, m["white"], out=0.016, bevel=False)
    for s in (-1, 1):
        front.box(s * 0.11, 0.97, 0.01, 0.1, 0.01, m["steel"], out=0.004, bevel=False)
    # Seams down the gatehouse's sides.
    mb = MeshBuilder("seams")
    for side, plane in (("-u", -g), ("+u", g)):
        face = run.face(side, plane)
        for v in (-0.1, 0.1):
            face.mbox(mb, v, (FOOTING + GATE_TOP) / 2, 0.008, GATE_TOP - FOOTING, 0.004, m["joint"], out=-0.003)
    mb.finish()

    # The blockhouses: slits, a team band, a roof slab and a floodlight.
    for s in (-1, 1):
        a, b = sorted((s * ti, s * to))
        tfront = run.face("-v", -tf)
        _slit(m, tfront, (a + b) / 2, 0.98, w=0.085)
        _slit(m, run.face("-u" if s < 0 else "+u", s * to), (-tf - d) / 2, 0.98, w=0.09)
        _band(m, run, (a, b), (-tf, -d), TOWER_TOP - 0.13, TOWER_TOP - 0.065)
        run.box((a - 0.014, b + 0.014), (-tf - 0.014, -d + 0.014), (TOWER_TOP, TOWER_TOP + 0.034), m["cap"])
        x, y, _ = run.p((a + b) / 2, (-tf - d) / 2)
        _floodlight(m, x, y, TOWER_TOP + 0.034, mast=0.14, lamps=1)

    # The gatehouse's roof: a coping round it, razor wire along its front
    # between the blockhouses, and the flag on a mast at the back.
    top = GATE_TOP
    run.box((-g - 0.014, g + 0.014), (-d - 0.014, d + 0.014), (top, top + 0.04), m["cap"])
    run.box((-ti + 0.004, ti - 0.004), (-f - 0.014, -d), (top, top + 0.04), m["cap"])
    run.box((-g + 0.03, g - 0.03), (-d + 0.03, d - 0.03), (top + 0.04, top + 0.045), m["roof"], bevel=False)
    mb = MeshBuilder("roof_wire")
    for u in (-ti + 0.02, 0.0, ti - 0.02):
        run.mbox(mb, (u - 0.006, u + 0.006), (-f + 0.006, -f + 0.018), (top + 0.04, top + 0.15), m["steel"])
    mb.finish()
    _coil(m, run, -ti + 0.012, ti - 0.012, -f + 0.012, top + 0.1, 0.052, name="roof_wire_coil")
    fu, fv = 0.08, -0.04
    mx, my, _ = run.p(fu, fv)
    cylinder(0.035, 0.03, (mx, my, top + 0.055), m["cap"], verts=10)
    mast = 0.42
    cylinder(0.009, mast, (mx, my, top + 0.06 + mast / 2), m["mullion"], verts=8, radius_top=0.007)
    sphere(0.013, (mx, my, top + 0.06 + mast + 0.008), m["gold"], subdiv=1)
    fz = top + 0.06 + mast - 0.025
    mb = MeshBuilder("flag")
    run.mbox(mb, (fu - 0.004, fu + 0.004), (fv + 0.01, fv + 0.2), (fz - 0.11, fz), m["team"])
    mb.finish()

    if wings:
        rh = GATEHOUSE_RUN_HALF
        for s in (-1, 1):
            a, b = sorted((s * POST_HALF, s * rh))
            _wing_wall(m, run, a, b, d, seed + s)
    deck = GATE_TOP + 0.04
    if wings:
        if tier >= 1:
            _boom(m, run, -0.255, -tf - 0.03)
        if tier >= 2:
            run.box((-ti + 0.02, ti - 0.02), (-f - 0.06, -d + 0.06), (deck, deck + 0.22), m["steel"], bevel=False)
            for s in (-1, 1):
                _slit(m, run.face("-v", -f), s * 0.72, 0.88, w=0.16)
        if tier >= 3:
            run.box((-0.46, 0.46), (-f + 0.02, -d + 0.02), (deck + 0.22, deck + 0.38), m["steel"], bevel=False)
            run.box((-0.06, 0.06), (-f - 0.18, -f - 0.04), (deck + 0.3, deck + 0.42), m["mullion"], bevel=False)
        if tier >= 4:
            run.box((-0.68, 0.68), (-f - 0.08, -d + 0.06), (deck + 0.22, deck + 0.52), m["concrete"], bevel=False)
            run.box((-0.12, 0.12), (-f - 0.16, -f - 0.02), (deck + 0.46, deck + 0.58), m["steel"], bevel=False)
            for u in (-0.48, 0.48):
                run.box((u - 0.07, u + 0.07), (-d + 0.02, d - 0.02), (0.9, 1.04), m["steel"], bevel=False)
    else:
        g = GATE_HALF
        if tier >= 1:
            _boom(m, run, -0.12, -f - 0.03)
        if tier >= 2:
            run.box((-g + 0.02, g - 0.02), (-f - 0.06, -d + 0.06), (deck, deck + 0.18), m["steel"], bevel=False)
            _slit(m, run.face("-v", -f), 0.0, 0.88, w=0.12)
        if tier >= 3:
            run.box((-0.26, 0.26), (-f + 0.02, -d + 0.02), (deck + 0.18, deck + 0.32), m["steel"], bevel=False)
            run.box((-0.05, 0.05), (-f - 0.14, -f - 0.04), (deck + 0.26, deck + 0.36), m["mullion"], bevel=False)
        if tier >= 4:
            run.box((-g + 0.04, g - 0.04), (-f - 0.06, -d + 0.04), (deck + 0.18, deck + 0.44), m["concrete"], bevel=False)
            run.box((-0.1, 0.1), (-f - 0.14, -f - 0.02), (deck + 0.38, deck + 0.48), m["steel"], bevel=False)
    # Yellow bollards guarding the passage's corners.
    for s in (-1, 1):
        x, y, _ = run.p(s * (p + 0.02), -tf - 0.03)
        cylinder(0.016, 0.12, (x, y, 0.06), m["yellow"], verts=10)
        cylinder(0.017, 0.02, (x, y, 0.1), m["tarmac"], verts=10)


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


def gate_small_ew():
    rotated(lambda: gate("x", seed=11, wings=False), -45)


def gate_small_ew_w1():
    rotated(lambda: gate("x", seed=11, tier=1, wings=False), -45)


def gate_small_ew_w2():
    rotated(lambda: gate("x", seed=11, tier=2, wings=False), -45)


def gate_small_ew_w3():
    rotated(lambda: gate("x", seed=11, tier=3, wings=False), -45)


def gate_small_ew_w4():
    rotated(lambda: gate("x", seed=11, tier=4, wings=False), -45)


def wall_portrait():
    """A short straight run: three pillars and the two spans between them."""
    for k, x in enumerate((-1.0, 0.0, 1.0)):
        post(at=(x, 0.0), seed=k)
    for k, x in enumerate((-0.5, 0.5)):
        span("x", at=(x, 0.0), seed=k, cut=False)


def gate_portrait():
    """The checkpoint with a stretch of wall either side."""
    gate("x")
    for k, x in enumerate((-1.0, 1.0)):
        post(at=(x, 0.0), seed=k + 3)
    for k, x in enumerate((-0.5, 0.5)):
        span("x", at=(x, 0.0), seed=k + 3, cut=False)


LOOKS = {
    "wall_post": wall_post,
    "gate_small_x": gate_small_x,
    "gate_small_z": gate_small_z,
    "gate_small_ew": gate_small_ew,
    "gate_small_x_w1": gate_small_x_w1,
    "gate_small_z_w1": gate_small_z_w1,
    "gate_small_ew_w1": gate_small_ew_w1,
    "gate_small_x_w2": gate_small_x_w2,
    "gate_small_z_w2": gate_small_z_w2,
    "gate_small_ew_w2": gate_small_ew_w2,
    "gate_small_x_w3": gate_small_x_w3,
    "gate_small_z_w3": gate_small_z_w3,
    "gate_small_ew_w3": gate_small_ew_w3,
    "gate_small_x_w4": gate_small_x_w4,
    "gate_small_z_w4": gate_small_z_w4,
    "gate_small_ew_w4": gate_small_ew_w4,
}
PORTRAIT_LOOKS = {"wall": wall_portrait, "gate": gate_portrait}
