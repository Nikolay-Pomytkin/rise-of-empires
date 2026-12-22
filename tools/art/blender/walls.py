"""Walls and gates: dressed grey stone, one look for every culture and era.

A wall is laid a tile at a time, and the game draws it from separate
sprites that have to line up exactly:

- `wall_post`, at the centre of every wall tile: a squat square pillar
  2 * POST_HALF tiles across, crenellated, with a small team pennant.
- `wall_span_x` / `wall_span_z`, the curtain wall between the centres of
  two neighbouring wall tiles along grid +x / +z (Blender +X / +Y),
  anchored at the midpoint between those centres.
- `gate_x` / `gate_z`, a gatehouse in a run along +x / +z, anchored at its
  tile's centre in place of the post. Its passage crosses the run.

The game draws everything nearer the camera (lower x + z of the anchor)
over what is further, so each piece is shaped to come out right drawn in
that order, with no seam and nothing showing where it shouldn't:

- A span is drawn over the piece at its +x end (that one is further), so it
  stops flush with that piece's face (POST_HALF from its centre): anything
  it put inside would show on the face.
- The piece at a span's -x end is nearer and drawn over it, so the span
  reaches TUCK into it, out of sight, which hides the joint.
- So a gate, like a post, keeps its -x side (the side a span comes in from,
  in front) to POST_HALF; its towers stand out in front of the wall, where
  they can reach a little further toward -x without the span from that
  side being drawn over them.

- A span's baked shadow would fall on the piece at its +x end, which it is
  drawn over, and darken its faces; its shadow pass leaves that ground out
  (`_shadow_cut`).

So a gatehouse can't be a whole tile long along its run: where the spans
meet it, it is a post's width, with its towers in front reaching 0.32 each
way. It is about 0.76 deep, the towers' fronts 0.455 in front of the run.

A run along z is the run along x mirrored across the diagonal x = y: its
near end is -z, and the face of a gate the camera sees is -x.
"""

import math
import random

import bpy
import models
from kit import MeshBuilder, Wall, box, cylinder, holdout, lumpy, masonry, paint, quoins, sphere, tint
from models import _arch, _wall_banner

POST_HALF = 0.275  # a post is 0.55 tiles across, and a gate as long along its run
# A 3-tile gatehouse spans this far along its run from its anchor at the centre tile.
GATEHOUSE_RUN_HALF = 1.5 - POST_HALF
DIAG_HALF = math.sqrt(2.0) / 2.0  # half a diagonal step (centre to centre is √2)
DIAG_OVERLAP = 0.03  # a hair of overlap so consecutive diagonal sections meet with no seam
TUCK = 0.025  # how far a span reaches into the piece at its -x (-z) end
SPAN_HALF = 0.2  # a span is 0.4 tiles thick
WALK = 0.96  # the span's wall-walk; its merlons stand to 1.13
SPAN_FROM = -0.5 + POST_HALF - TUCK  # a span runs from here...
SPAN_TO = 0.5 - POST_HALF  # ...to here, along its run, from its anchor
POST_BODY = 1.1  # where a post's corbelled cap starts; its merlons stand to 1.34
GATE_HALF = 0.3  # the gatehouse's back face, across the run (its front is the facade)
FACADE = 0.44  # the face the arch is in, between the towers, in front (-v)
TOWER_IN, TOWER_OUT = 0.19, 0.32  # the front towers, either side of the arch
TOWER_FRONT = 0.455  # the towers' fronts, a little proud of the facade
LEAF = 0.15  # each door leaf's width (half the passage)
PASSAGE = 0.15  # half the passage's width
SPRING = 0.5  # where the passage's arch springs
GATE_BODY = 1.24  # where the gatehouse's cap starts; its merlons stand to 1.46
TOWER_BODY = 1.42  # where the towers' caps start; their merlons stand to 1.64

# Bounds for render_all.STATIC (lo, hi): each piece with its pennant or
# towers, before the shadow room the camera adds.
POST_BOUNDS = ((-0.33, -0.33, 0.0), (0.33, 0.4, 1.7))
SPAN_X_BOUNDS = ((SPAN_FROM - 0.01, -0.27, 0.0), (SPAN_TO + 0.01, 0.27, 1.16))
SPAN_Z_BOUNDS = ((-0.27, SPAN_FROM - 0.01, 0.0), (0.27, SPAN_TO + 0.01, 1.16))
GATE_X_BOUNDS = ((-1.42, -0.52, 0.0), (1.42, 0.36, 1.7))
GATE_Z_BOUNDS = ((-0.52, -1.42, 0.0), (0.36, 1.42, 1.7))
GATE_SMALL_X_BOUNDS = ((-0.5, -0.88, 0.0), (0.5, 0.36, 2.15))
GATE_SMALL_Z_BOUNDS = ((-0.88, -0.5, 0.0), (0.36, 0.5, 2.15))
GATE_SMALL_DIAG_BOUNDS = ((-.94, -.94, 0.0), (.62, .62, 2.15))
SPAN_DIAG_BOUNDS = ((-0.85, -0.85, 0.0), (0.85, 0.85, 1.18))
PIER_BOUNDS = ((-0.4, -0.4, 0.0), (0.4, 0.4, 1.55))
GATE_DIAG_BOUNDS = ((-1.55, -1.55, 0.0), (1.55, 1.55, 1.75))


def _mats():
    """The buildings' palette plus the walls' grey stones."""
    m = models.BM()
    m.update(
        {
            "wall_stone": paint("wall_stone", (0.4, 0.4, 0.39), (0.29, 0.29, 0.29), scale=5),
            "wall_dressed": paint("wall_dressed", (0.5, 0.49, 0.47), (0.38, 0.37, 0.36), scale=7),
            "wall_footing": paint("wall_footing", (0.3, 0.3, 0.29), (0.22, 0.22, 0.22), scale=6),
            "wall_flags": paint("wall_flags", (0.33, 0.32, 0.31), (0.25, 0.24, 0.24), scale=8),
            "wall_moss": paint("wall_moss", (0.24, 0.3, 0.15), (0.14, 0.2, 0.1), scale=9),
        }
    )
    return m


class _Face(Wall):
    """A `Wall` face of a piece placed off the origin: `u` along the face is
    measured from the piece's own origin."""

    def __init__(self, side, plane, shift):
        super().__init__(side, plane)
        self.shift = shift

    def pt(self, u, z, out=0.0):
        return super().pt(u + self.shift, z, out)


class _Run:
    """Places a piece laid along grid x or z: `u` along its run, `v` across
    it, in tiles from `at`. Along z, u is Blender Y and v Blender X (the
    mirror of the run along x across x = y)."""

    def __init__(self, axis="x", at=(0.0, 0.0)):
        self.swap = axis == "z"
        self.x0, self.y0 = at

    def p(self, u, v, z=0.0):
        if self.swap:
            u, v = v, u
        return (self.x0 + u, self.y0 + v, z)

    def size(self, su, sv, sz):
        return (sv, su, sz) if self.swap else (su, sv, sz)

    def dirs(self, du, dv):
        """A direction (signs) in (u, v) as one in Blender's (X, Y)."""
        return (dv, du) if self.swap else (du, dv)

    def box(self, u, v, z, mat, bevel=True):
        """A box over the ranges u = (u0, u1), v = (v0, v1), z = (z0, z1)."""
        return box(
            self.size(u[1] - u[0], v[1] - v[0], z[1] - z[0]),
            self.p((u[0] + u[1]) / 2, (v[0] + v[1]) / 2, (z[0] + z[1]) / 2),
            mat,
            bevel=bevel,
        )

    def mbox(self, mb, u, v, z, mat):
        """`box`, added to a MeshBuilder."""
        mb.box(self.p((u[0] + u[1]) / 2, (v[0] + v[1]) / 2, (z[0] + z[1]) / 2), self.size(u[1] - u[0], v[1] - v[0], z[1] - z[0]), mat)

    def face(self, side, plane):
        """The face facing `side` ("-u", "+u", "-v" or "+v") at u (or v) =
        `plane`. Its own u runs along +v on a u face and +u on a v face."""
        real = "x" if (side[1] == "u") != self.swap else "y"
        base, shift = (self.x0, self.y0) if real == "x" else (self.y0, self.x0)
        return _Face(side[0] + real, base + plane, shift)


def _moss(m, run, u0, u1, v, rng, count=3):
    """A few tufts of moss at the foot of a wall face (v = its plane)."""
    for _ in range(count):
        u = rng.uniform(u0, u1)
        tuft = sphere(rng.uniform(0.018, 0.03), run.p(u, v, rng.uniform(0.02, 0.06)), m["wall_moss"], scale=(1.4, 1.4, 0.7), subdiv=1)
        lumpy(tuft, strength=0.01, size=0.02, seed=rng.randrange(1000))


# Posts -------------------------------------------------------------------------


def _merlon_square(m, run, half, z, h=0.12, size=0.13, depth=0.07, mat=None):
    """Merlons round a square top `half` across from its centre: one at each
    corner and one in the middle of each side."""
    mb = MeshBuilder("merlons")
    mat = mat or m["wall_stone"]
    c = half - size / 2
    for su in (-1, 1):
        for sv in (-1, 1):
            run.mbox(mb, (su * c - size / 2, su * c + size / 2), (sv * c - size / 2, sv * c + size / 2), (z, z + h), tint(mat, 1.0 + 0.04 * su * sv))
    e = half - depth / 2
    for s in (-1, 1):
        run.mbox(mb, (-size / 2, size / 2), (s * e - depth / 2, s * e + depth / 2), (z, z + h), mat)
        run.mbox(mb, (s * e - depth / 2, s * e + depth / 2), (-size / 2, size / 2), (z, z + h), mat)
    return mb.finish()


def _pennant(m, x, y, z):
    """A short pole on a post's deck flying a small team pennant toward +Y."""
    pole = 0.36
    cylinder(0.009, pole, (x, y, z + pole / 2), m["timber"], verts=8)
    sphere(0.016, (x, y, z + pole + 0.01), m["gold"], subdiv=1)
    mb = MeshBuilder("pennant")
    top, t = z + pole - 0.015, 0.005
    # Tapering from the pole to a point, with a little droop.
    pts = []
    for dx in (-t, t):
        pts += [(x + dx, y, top - 0.07), (x + dx, y + 0.13, top - 0.048), (x + dx, y + 0.13, top - 0.036), (x + dx, y, top)]
    mb.hexa(pts[:4] + pts[4:], m["team"])
    mb.finish()


def post(at=(0.0, 0.0), seed=0, pennant=True, slim=False):
    """A squat square pillar of coursed grey stone with dressed quoins, a
    corbelled cap with merlons at its corners and sides, and a small team
    pennant. It stands at the centre of every wall tile: alone, as a joint
    where spans meet, or at a corner or a T."""
    m = _mats()
    run = _Run("x", at)
    rng = random.Random(seed + 7)
    stone, dressed = m["wall_stone"], m["wall_dressed"]
    h = 0.215 if slim else POST_HALF
    run.box((-h, h), (-h, h), (0.0, POST_BODY), tint(stone, 0.7), bevel=False)
    run.box((-h - 0.018, h + 0.018), (-h - 0.018, h + 0.018), (0.0, 0.08), m["wall_footing"], bevel=False)
    for k, (side, plane) in enumerate((("-u", -h), ("-v", -h), ("+u", h), ("+v", h))):
        masonry(run.face(side, plane), -h + 0.05, h - 0.05, 0.08, POST_BODY, stone, block=(0.15, 0.085), proud=0.01, seed=seed * 13 + k, shade=0.12)
    for su in (-1, 1):
        for sv in (-1, 1):
            x, y, _ = run.p(su * h, sv * h)
            quoins(x, y, 0.08, POST_BODY, dressed, dx=-su, dy=-sv, long=0.13, short=0.075, course=0.085, proud=0.012, seed=seed * 7 + su + 2 * sv)
    # The cap: two corbelled courses, a parapet round a flagged deck, merlons.
    run.box((-h - 0.012, h + 0.012), (-h - 0.012, h + 0.012), (POST_BODY - 0.04, POST_BODY), dressed)
    c = h + 0.025
    run.box((-c, c), (-c, c), (POST_BODY, POST_BODY + 0.06), dressed)
    deck = POST_BODY + 0.06
    t = 0.06
    for s in (-1, 1):
        run.box((-c, c), (s * (c - t / 2) - t / 2, s * (c - t / 2) + t / 2), (deck, deck + 0.05), stone)
        run.box((s * (c - t / 2) - t / 2, s * (c - t / 2) + t / 2), (-c + t, c - t), (deck, deck + 0.05), stone)
    run.box((-c + t, c - t), (-c + t, c - t), (deck - 0.01, deck + 0.005), m["wall_flags"], bevel=False)
    _merlon_square(m, run, c, deck + 0.05, h=0.13, size=0.14, depth=t)
    if pennant and not slim:
        x, y, _ = run.p(0.0, 0.0)
        _pennant(m, x, y, deck)
    if not slim:
        for side, v in (("-v", -h - 0.02), ("-u", -h - 0.02)):
            if side == "-v":
                _moss(m, run, -h, h, v, rng, count=2)
            else:
                _moss(m, _Run("z", at), -h, h, v, rng, count=2)


# Spans -------------------------------------------------------------------------


def _shadow_cut(run):
    """A holdout over the ground that the piece at the span's +x (+z) end
    hides from the camera: its footprint, swept away from the camera. The
    span is drawn over that piece, so any of its baked shadow falling there
    would darken the piece's faces; cut out, the shadow pass leaves it out
    (see post.cast_shadow). Inset a hair, so the shadow still reaches the
    piece's foot."""
    c, h, sweep = 0.5, POST_HALF - 0.008, 1.2
    pts = [(c - h, -h), (c + h, -h), (c + h + sweep, -h + sweep), (c + h + sweep, h + sweep), (c - h + sweep, h + sweep), (c - h, h)]
    verts = [run.p(u, v, 0.002) for u, v in pts]
    if run.swap:
        verts.reverse()  # keep the face looking up
    mesh = bpy.data.meshes.new("shadow_cut")
    mesh.from_pydata(verts, [], [list(range(len(verts)))])
    obj = bpy.data.objects.new("shadow_cut", mesh)
    bpy.context.scene.collection.objects.link(obj)
    obj.data.materials.append(holdout("holdout_wall"))
    return obj


def span(axis="x", at=(0.0, 0.0), seed=0, cut=True, diag=False):
    """A length of curtain wall from the centre of one wall tile to the next
    along `axis`, anchored at the midpoint: coursed grey stone on a darker
    footing, an arrow slit through it, and a flagged wall-walk between two
    crenellated parapets. Its -x (-z) end reaches TUCK into the post there;
    its +x (+z) end stops flush with the next post's face (see the module
    doc). The merlons stop short of both posts. `cut` leaves its shadow
    out of the ground the next piece hides (`_shadow_cut`); a scene with
    that piece in it, like a portrait, doesn't need it."""
    m = _mats()
    run = _Run(axis, at)
    if cut and not diag:
        _shadow_cut(run)
    rng = random.Random(seed + 3)
    stone, dressed = m["wall_stone"], m["wall_dressed"]
    if diag:
        a, b = -DIAG_HALF - DIAG_OVERLAP, DIAG_HALF + DIAG_OVERLAP
    else:
        a, b = SPAN_FROM, SPAN_TO
    t = SPAN_HALF
    run.box((a, b), (-t, t), (0.0, WALK), tint(stone, 0.7), bevel=False)
    run.box((a, b), (-t - 0.02, t + 0.02), (0.0, 0.08), m["wall_footing"], bevel=False)
    slit_us = (-0.23, 0.23) if diag else (0.0,)
    holes = tuple((u - 0.03, u + 0.03, 0.44, 0.7) for u in slit_us)
    for k, (side, plane) in enumerate((("-v", -t), ("+v", t))):
        face = run.face(side, plane)
        masonry(face, a, b, 0.08, WALK - 0.05, stone, block=(0.15, 0.08), proud=0.01, seed=seed * 11 + k, shade=0.12, holes=holes)
        # A course of dressed stone under the parapet.
        face.box((a + b) / 2, WALK - 0.025, b - a, 0.05, 0.016, dressed, bevel=False)
        for u in slit_us:
            # The arrow slit, with dressed jambs and head.
            face.box(u, 0.57, 0.026, 0.24, 0.02, m["window"], out=-0.006, bevel=False)
            for s in (-1, 1):
                face.box(u + s * 0.032, 0.57, 0.026, 0.28, 0.018, dressed, bevel=False)
            face.box(u, 0.72, 0.09, 0.03, 0.018, dressed, bevel=False)
            face.box(u, 0.42, 0.09, 0.03, 0.02, dressed, bevel=False)
        _moss(m, run, a + 0.05, b - 0.05, -t - 0.022 if side == "-v" else t + 0.022, rng, count=2)
    # The wall-walk and its parapets, merlons standing clear of the posts.
    p = 0.065
    run.box((a, b), (-t + p, t - p), (WALK - 0.012, WALK + 0.004), m["wall_flags"], bevel=False)
    mb = MeshBuilder("merlons")
    merlon_us = (-0.53, -0.175, 0.175, 0.53) if diag else (-0.105, 0.105)
    for s in (-1, 1):
        v0, v1 = sorted((s * t, s * (t - p)))
        run.mbox(mb, (a, b), (v0, v1), (WALK, WALK + 0.06), stone)
        for k, u in enumerate(merlon_us):
            run.mbox(mb, (u - 0.05, u + 0.05), (v0 - 0.002, v1 + 0.002), (WALK + 0.06, WALK + 0.17), tint(stone, 1.03 if (k + s) % 2 else 0.97))
    mb.finish()


# Gates -------------------------------------------------------------------------


def _passage_vault(run, mat):
    """The stone over the passage's round arch, from the arch up to the
    block above it, through the whole gatehouse."""
    mb = MeshBuilder("vault")
    top = SPRING + PASSAGE + 0.03
    steps = 12
    for k in range(steps):
        a0, a1 = math.pi * k / steps, math.pi * (k + 1) / steps
        loops = []
        for v in (-FACADE, GATE_HALF):
            loops += [
                run.p(PASSAGE * math.cos(a0), v, SPRING + PASSAGE * math.sin(a0)),
                run.p(PASSAGE * math.cos(a1), v, SPRING + PASSAGE * math.sin(a1)),
                run.p(PASSAGE * math.cos(a1), v, top),
                run.p(PASSAGE * math.cos(a0), v, top),
            ]
        mb.hexa(loops, mat)
    return mb.finish()


def _arch_face(m, face, half, seed, ring):
    """Coursed stone round the passage's arch on a face `half` either side
    of it, with dressed jambs, voussoirs `ring` deep and a keystone."""
    stone, dressed = m["wall_stone"], m["wall_dressed"]
    hole = (-PASSAGE - 0.012, PASSAGE + 0.012, 0.0, SPRING + PASSAGE + 0.02)
    masonry(face, -half, half, 0.08, GATE_BODY, stone, block=(0.14, 0.085), proud=0.01, seed=seed, shade=0.12, holes=(hole,))
    for s in (-1, 1):
        face.box(s * (PASSAGE + ring / 2), (SPRING + 0.08) / 2, ring, SPRING - 0.08, 0.026, dressed)
        face.box(s * (PASSAGE + ring / 2 + 0.005), SPRING - 0.02, ring + 0.01, 0.04, 0.032, dressed)  # impost
    _arch(face, 0.0, SPRING, PASSAGE, PASSAGE + ring, 0.026, dressed, steps=9)
    face.box(0.0, SPRING + PASSAGE + ring / 2 + 0.005, 0.055, ring + 0.03, 0.034, tint(dressed, 1.05))  # keystone


def _crenels(m, run, u, v, z, h=0.12, size=0.12):
    """A parapet's merlons round the rectangle u = (u0, u1), v = (v0, v1):
    one at each corner, and one in the middle of each side long enough."""
    mb = MeshBuilder("merlons")
    stone = m["wall_stone"]
    depth = 0.06
    corners = [(cu, cv) for cu in ((u[0], u[0] + size), (u[1] - size, u[1])) for cv in ((v[0], v[0] + size), (v[1] - size, v[1]))]
    for k, (cu, cv) in enumerate(corners):
        run.mbox(mb, cu, cv, (z, z + h), tint(stone, 0.97 + 0.02 * k))
    mid_u, mid_v = (u[0] + u[1]) / 2, (v[0] + v[1]) / 2
    if u[1] - u[0] > 3.2 * size:
        for cv in ((v[0], v[0] + depth), (v[1] - depth, v[1])):
            run.mbox(mb, (mid_u - size / 2, mid_u + size / 2), cv, (z, z + h), stone)
    if v[1] - v[0] > 3.2 * size:
        for cu in ((u[0], u[0] + depth), (u[1] - depth, u[1])):
            run.mbox(mb, cu, (mid_v - size / 2, mid_v + size / 2), (z, z + h), stone)
    return mb.finish()


def _cap(m, run, u, v, z, h=0.12, size=0.12):
    """A corbelled cap on the block u = (u0, u1), v = (v0, v1) whose walls
    stop at `z`: two courses stepping out, a low parapet round a flagged
    roof, and merlons. Returns the roof's height."""
    stone, dressed = m["wall_stone"], m["wall_dressed"]
    run.box((u[0] - 0.012, u[1] + 0.012), (v[0] - 0.012, v[1] + 0.012), (z - 0.04, z), dressed)
    cu, cv = (u[0] - 0.022, u[1] + 0.022), (v[0] - 0.022, v[1] + 0.022)
    run.box(cu, cv, (z, z + 0.06), dressed)
    deck, t = z + 0.06, 0.055
    run.box(cu, (cv[0], cv[0] + t), (deck, deck + 0.04), stone)
    run.box(cu, (cv[1] - t, cv[1]), (deck, deck + 0.04), stone)
    run.box((cu[0], cu[0] + t), (cv[0] + t, cv[1] - t), (deck, deck + 0.04), stone)
    run.box((cu[1] - t, cu[1]), (cv[0] + t, cv[1] - t), (deck, deck + 0.04), stone)
    run.box((cu[0] + t, cu[1] - t), (cv[0] + t, cv[1] - t), (deck - 0.01, deck + 0.004), m["wall_flags"], bevel=False)
    _crenels(m, run, cu, cv, deck + 0.04, h=h, size=size)
    return deck


def emplacement(run, tier, base, rail, facing, iron, *, late=False):
    """The fitted gate is visible from either side. Build on the roof so
    even an end-on view shows a parapet, firing platform or gun carriage."""
    if not tier:
        return
    brass = paint("gate_bronze", (.62, .38, .14), (.26, .13, .05))
    dark = tint(iron, .43)
    y = -.18

    def beam(a, b, radius, mat):
        mesh = MeshBuilder("gate_arm")
        mesh.tube([run.p(*a), run.p(*b)], radius, mat, sides=10)
        mesh.finish()

    # Cantilevered watch platform with bronze fasteners and an open rail.
    for u in (-.29, .29):
        beam((u, -.37, base-.14), (u, -.55, base+.13), .027, rail)
    for i in range(6):
        v = -.55 + i*.108
        run.box((-.35, .35), (v, v+.102), (base+.11, base+.18), tint(rail, .88+.06*(i%3)))
    if tier == 1:
        for u in (-.30, -.10, .10, .30):
            run.box((u-.022, u+.022), (-.54, -.49), (base+.18, base+.38), rail)
            sphere(.025, run.p(u, -.546, base+.32), brass)
        run.box((-.36, .36), (-.56, -.48), (base+.32, base+.37), rail)
        return

    # Raised stone apron and individual corbels cast shadows on the facade.
    run.box((-.37, .37), (-.57, .08), (base+.18, base+.25), facing)
    for i in range(5):
        u = -.30 + .15*i
        run.box((u-.058, u+.058), (-.59, -.47), (base+.12, base+.22), facing)
        if tier == 2:
            run.box((u-.07, u+.07), (-.57, -.39),
                    (base+.25, base+(.49 if i%2 == 0 else .32)), tint(facing, .94+.06*(i%3)))
    deck = base+(.32 if tier == 2 else .25)
    cylinder(.26, .09, run.p(0, y, deck+.045), dark, verts=16)
    cylinder(.24, .045, run.p(0, y, deck+.11), brass, verts=16)
    h = deck+.22
    if tier == 2:
        # Bow limbs and taut cord, a bolt protruding past the stock.
        run.box((-.065, .065), (-.68, .19), (h-.10, h), rail)
        for side in (-1, 1):
            beam((0, -.45, h), (side*.43, -.25, h+.08), .045, rail)
            beam((side*.43, -.25, h+.08), (0, .10, h+.03), .013, brass)
        beam((0, .06, h+.025), (0, -.78, h+.07), .023, iron)
        sphere(.045, run.p(0, -.79, h+.07), brass)
        return
    # Gun ports (3) give way to a pair of shielded machine guns (4).
    for u in ((-.19, .19) if tier == 4 else (0.,)):
        run.box((u-.125, u+.125), (-.37, .05), (h-.11, h+.055), iron if late else rail)
        radius = .083 if tier == 3 else .044
        if tier == 4:
            run.box((u-.146, u+.146), (-.39, -.31), (h-.084, h+.196), iron)
            run.box((u-.15, u+.15), (-.402, -.30), (h+.176, h+.204), brass)
        beam((u, 0, h+.04), (u, -.77, h+.19), radius, iron)
        for v in (-.34, -.71):
            beam((u, v+.035, h+.04-.195*v), (u, v-.035, h+.04-.195*v), radius*1.15, brass)
        beam((u, -.769, h+.19), (u, -.785, h+.193), radius*.80, dark)


def _gate_tier_ornaments(m, run, tier, ti, to, tf, f, d, dressed, stone):
    """Weapon-tier fittings: each tier is a different silhouette at map zoom."""
    wood = m["door"]
    iron = m["iron"]
    if tier < 1:
        return
    deck = GATE_BODY + 0.06
    # Tier 1: timber hoarding only, braced to the facade.
    run.box((-ti + 0.02, ti - 0.02), (-f - 0.16, -f - 0.02), (deck, deck + 0.1), tint(wood, 0.95), bevel=False)
    for u in (-0.7, 0.0, 0.7):
        run.box((u - 0.035, u + 0.035), (-f - 0.19, -f - 0.06), (deck + 0.1, deck + 0.32), tint(wood, 1.0), bevel=False)
    run.box((-ti, ti), (-f - 0.21, -f - 0.05), (deck + 0.28, deck + 0.34), tint(wood, 1.08), bevel=False)
    if tier >= 2:
        # Tier 2: stone machicolations over the gate (no extra timber above).
        run.box((-ti + 0.03, ti - 0.03), (-f - 0.08, -d + 0.06), (deck + 0.34, deck + 0.52), tint(stone, 0.58), bevel=False)
        for u in (-0.55, 0.0, 0.55):
            run.box((u - 0.06, u + 0.06), (-f - 0.11, -f - 0.01), (deck + 0.5, deck + 0.64), dressed, bevel=False)
        for s in (-1, 1):
            face = run.face("-v", -tf if s < 0 else -f)
            face.box(s * (ti + to) / 2, 1.02, 0.06, 0.34, 0.03, m["window"], out=-0.01, bevel=False)
    if tier >= 3:
        # Tier 3: ballista on the main roof, braced from the tower caps.
        plat = deck + 0.52
        run.box((-0.42, 0.42), (-f + 0.02, -d + 0.02), (plat, plat + 0.1), dressed, bevel=False)
        for s in (-1, 1):
            run.box((s * 0.22, s * 0.42), (-tf + 0.02, -f + 0.02), (deck + 0.34, plat + 0.06), dressed, bevel=False)
        run.box((-0.1, 0.1), (-f - 0.1, -f - 0.02), (plat, plat + 0.14), iron, bevel=False)
        cylinder(0.032, 0.16, run.p(0.0, -f - 0.08, plat + 0.08), iron, verts=10)
    if tier >= 4:
        # Tier 4: twin cannon housings flanking the arch.
        run.box((-0.78, 0.78), (-f - 0.12, -d + 0.04), (deck + 0.34, deck + 0.62), tint(stone, 0.52), bevel=False)
        for s in (-1, 1):
            run.box(tuple(sorted((s * 0.38, s * 0.72))), (-f - 0.14, -f - 0.01), (0.88, 1.14), iron, bevel=False)
            run.box(tuple(sorted((s * 0.42, s * 0.68))), (-f - 0.2, -f - 0.08), (0.72, 0.9), tint(stone, 0.55), bevel=False)
            cylinder(0.052, 0.46, run.p(s * 0.55, -f - 0.12, 1.0), iron, verts=12)


def gate(axis="x", at=(0.0, 0.0), seed=0, tier=0, wings=True, run_half=GATEHOUSE_RUN_HALF):
    """A gatehouse in a run of wall along `axis`: a block of coursed stone
    with an arched passage straight through it, crossing the run, its
    heavy plank doors standing open against the passage walls and an iron
    portcullis raised in the arch. On the front (-v) face two square towers
    flank the arch and rise over the crenellated roof, and a team banner
    hangs between them. Where the spans meet it, it keeps to a post's width
    (see the module doc); the towers, standing out in front, reach a little
    further, and their faces are flush with the arch so neither hides it."""
    m = _mats()
    run = _Run(axis, at)
    import building_finish

    building_finish.gate_lights(run, TOWER_FRONT, 0)
    rng = random.Random(seed + 11)
    stone, dressed = m["wall_stone"], m["wall_dressed"]
    core = tint(stone, 0.62)
    g, d, p, f = POST_HALF, GATE_HALF, PASSAGE, FACADE
    ti, to, tf = TOWER_IN, TOWER_OUT, TOWER_FRONT
    # The piers either side of the passage, the block over the arch, and
    # the vault between: the gatehouse (v up to d) and its facade between
    # the towers (v down to -f).
    for s in (-1, 1):
        run.box(tuple(sorted((s * p, s * ti))), (-f, d), (0.0, GATE_BODY), core, bevel=False)
        run.box(tuple(sorted((s * ti, s * g))), (-d, d), (0.0, GATE_BODY), core, bevel=False)
        run.box(tuple(sorted((s * ti, s * to))), (-tf, -d), (0.0, TOWER_BODY), core, bevel=False)
    crown = SPRING + p + 0.03
    run.box((-p, p), (-f, d), (crown, GATE_BODY), core, bevel=False)
    _passage_vault(run, tint(stone, 0.45))
    foot = m["wall_footing"]
    for s in (-1, 1):
        run.box(tuple(sorted((s * p, s * (g + 0.016)))), (-d + 0.01, d + 0.016), (0.0, 0.08), foot, bevel=False)
        run.box(tuple(sorted((s * p, s * (to + 0.016)))), (-tf - 0.016, -d + 0.01), (0.0, 0.08), foot, bevel=False)
    # Faces: the facade round the arch, the back round the arch, the sides,
    # and the towers.
    _arch_face(m, run.face("-v", -f), ti, seed * 5 + 1, ring=ti - p)
    _arch_face(m, run.face("+v", d), g, seed * 5 + 2, ring=0.065)
    for k, (side, plane) in enumerate((("-u", -g), ("+u", g))):
        masonry(run.face(side, plane), -d, d, 0.08, GATE_BODY, stone, block=(0.14, 0.085), proud=0.01, seed=seed * 5 + 3 + k, shade=0.12)
    for s in (-1, 1):
        a, b = sorted((s * ti, s * to))
        masonry(run.face("-v", -tf), a, b, 0.08, TOWER_BODY, stone, block=(0.13, 0.085), proud=0.01, seed=seed * 5 + 4 + s, shade=0.12)
        masonry(run.face("-u" if s < 0 else "+u", s * to), -tf, -d, 0.08, TOWER_BODY, stone, block=(0.13, 0.085), proud=0.01, seed=seed * 5 + 5 + s, shade=0.12)
        masonry(run.face("+u" if s < 0 else "-u", s * ti), -tf, -f, 0.08, TOWER_BODY, stone, block=(0.13, 0.085), proud=0.008, seed=seed * 5 + 7 + s, shade=0.12)
        # Above the roof the tower's other sides show too.
        masonry(run.face("+v", -d), a, b, GATE_BODY, TOWER_BODY, stone, block=(0.13, 0.085), proud=0.008, seed=seed * 5 + 8 + s, shade=0.12)
        masonry(run.face("+u" if s < 0 else "-u", s * ti), -f, -d, GATE_BODY, TOWER_BODY, stone, block=(0.13, 0.085), proud=0.008, seed=seed * 5 + 9 + s, shade=0.12)
        x, y, _ = run.p(s * to, -tf)
        dx, dy = run.dirs(-s, 1)
        quoins(x, y, 0.08, TOWER_BODY, dressed, dx=dx, dy=dy, long=0.11, short=0.065, course=0.085, proud=0.01, seed=seed + s)
        # Arrow slits in the tower's front, over the door folded against it.
        face = run.face("-v", -tf)
        for z, h in ((1.06, 0.16), (0.8, 0.12)):
            face.box((a + b) / 2, z, 0.024, h, 0.02, m["window"], out=-0.006, bevel=False)
            face.box((a + b) / 2, z + h / 2 + 0.015, 0.07, 0.025, 0.016, dressed, bevel=False)
            face.box((a + b) / 2, z - h / 2 - 0.015, 0.07, 0.025, 0.018, dressed, bevel=False)
    # Corbels under the facade's cap, between the towers.
    face = run.face("-v", -f)
    for u in (-0.11, 0.0, 0.11):
        face.box(u, GATE_BODY - 0.07, 0.04, 0.06, 0.03, dressed)
    _wall_banner(m, face, 0.0, GATE_BODY - 0.07, w=0.15, h=0.4, out=0.0)
    # The passage walls, in shadow: rougher stone.
    for k, (side, plane) in enumerate((("+u", -p), ("-u", p))):
        masonry(run.face(side, plane), -f, d, 0.0, SPRING, tint(stone, 0.62), block=(0.14, 0.08), proud=0.006, seed=seed * 5 + 6 + k, shade=0.1)
    # Doors: two leaves of heavy planks with iron straps, swung right open
    # and folded back flat against the towers' fronts, so the dark passage
    # shows between them.
    planks = [tint(m["door"], k) for k in (1.0, 1.12, 0.9, 1.05)]
    leaf_h, n = SPRING + 0.1, 4
    for s in (-1, 1):
        a, b = sorted((s * p, s * (p + LEAF)))
        mb = MeshBuilder("door")
        for k in range(n):
            u0, u1 = a + (b - a) * k / n + 0.003, a + (b - a) * (k + 1) / n - 0.003
            run.mbox(mb, (u0, u1), (-TOWER_FRONT - 0.034, -TOWER_FRONT - 0.004), (0.004, leaf_h), planks[k % len(planks)])
        for z in (0.1, 0.3, 0.5):
            run.mbox(mb, (a + 0.008, b - 0.008), (-TOWER_FRONT - 0.042, -TOWER_FRONT - 0.03), (z, z + 0.024), m["iron"])
        mb.finish()
        hx, hy, _ = run.p(s * (p + LEAF * 0.72), -TOWER_FRONT - 0.045, 0.3)
        sphere(0.014, (hx, hy, 0.3), m["iron"], subdiv=1)
    # The portcullis, raised: its lowest bars and spikes show under the arch.
    mb = MeshBuilder("portcullis")
    v = -f + 0.025
    for k in range(5):
        u = -p + 2 * p * (k + 0.5) / 5
        top = SPRING + math.sqrt(max(p * p - u * u, 0.0))
        run.mbox(mb, (u - 0.008, u + 0.008), (v - 0.008, v + 0.008), (SPRING + 0.04, top), m["iron"])
        run.mbox(mb, (u - 0.005, u + 0.005), (v - 0.005, v + 0.005), (SPRING + 0.015, SPRING + 0.04), m["iron"])
    run.mbox(mb, (-p, p), (v - 0.007, v + 0.007), (SPRING + 0.07, SPRING + 0.086), m["iron"])
    mb.finish()
    # Crenellated tops: the roof over the gatehouse and facade, then the
    # two towers standing over it.
    _cap(m, run, (-g, g), (-d, d), GATE_BODY, h=0.12, size=0.12)
    run.box((-ti + 0.03, ti - 0.03), (-f - 0.022, -d), (GATE_BODY, GATE_BODY + 0.06), dressed)
    run.box((-ti + 0.03, ti - 0.03), (-f - 0.012, -d), (GATE_BODY - 0.04, GATE_BODY), dressed)
    mb = MeshBuilder("facade_merlons")
    run.mbox(mb, (-ti + 0.03, ti - 0.03), (-f - 0.022, -f + 0.033), (GATE_BODY + 0.06, GATE_BODY + 0.1), stone)
    run.mbox(mb, (-0.05, 0.05), (-f - 0.022, -f + 0.033), (GATE_BODY + 0.1, GATE_BODY + 0.22), stone)
    mb.finish()
    run.box((-ti + 0.03, ti - 0.03), (-f + 0.033, -d), (GATE_BODY + 0.05, GATE_BODY + 0.064), m["wall_flags"], bevel=False)
    for s in (-1, 1):
        _cap(m, run, tuple(sorted((s * ti, s * to))), (-tf, -d), TOWER_BODY, h=0.12, size=0.065)
    if wings:
        # Curtain wings to the ends of the 3-tile span (where spans meet at POST_HALF).
        rh = run_half
        for s in (-1, 1):
            a, b = sorted((s * POST_HALF, s * rh))
            run.box((a, b), (-d, d), (0.0, GATE_BODY * 0.95), core, bevel=False)
            masonry(run.face("-v", -d), a, b, 0.08, GATE_BODY, stone, block=(0.14, 0.085), proud=0.008, seed=seed * 9 + s, shade=0.1)
            masonry(run.face("+v", d), a, b, 0.08, GATE_BODY, stone, block=(0.14, 0.085), proud=0.008, seed=seed * 9 + 10 + s, shade=0.1)
            if axis == "x":
                end_plane = a if s < 0 else b
                end_side = "-u" if s < 0 else "+u"
            else:
                end_plane = b if s < 0 else a
                end_side = "+u" if s < 0 else "-u"
            masonry(run.face(end_side, end_plane), -d, d, 0.08, GATE_BODY, stone, block=(0.14, 0.085), proud=0.006, seed=seed * 9 + 12 + s, shade=0.1)
            _cap(m, run, (a, b), (-d, d), GATE_BODY * 0.95, h=0.1, size=0.07)
    if wings:
        _gate_tier_ornaments(m, run, tier, ti, to, tf, f, d, dressed, stone)
    else:
        emplacement(run, tier, GATE_BODY, m["door"], dressed, m["iron"])
    _moss(m, run, -ti, -p, -f - 0.02, rng, count=1)
    _moss(m, run, p, ti, -f - 0.02, rng, count=1)
    _moss(m, run, -to, -ti, -tf - 0.02, rng, count=2)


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
    """Curtain along grid (+x, −z); broad face toward the camera."""
    models.rotated(lambda: span("x", seed=4, cut=False, diag=True), -45)


def wall_span_screen_ns():
    """Curtain along grid (+x, +z); seen end-on from the camera."""
    models.rotated(lambda: span("x", seed=5, cut=False, diag=True), 45)


def wall_pier(at=(0.0, 0.0), seed=0):
    models.rotated(lambda: post(at=at, seed=seed, pennant=False, slim=True), 45)


def gate_small_ew():
    models.rotated(lambda: gate("x", seed=11, wings=False), -45)


def gate_small_ew_w1():
    models.rotated(lambda: gate("x", seed=11, tier=1, wings=False), -45)


def gate_small_ew_w2():
    models.rotated(lambda: gate("x", seed=11, tier=2, wings=False), -45)


def gate_small_ew_w3():
    models.rotated(lambda: gate("x", seed=11, tier=3, wings=False), -45)


def gate_small_ew_w4():
    models.rotated(lambda: gate("x", seed=11, tier=4, wings=False), -45)


def wall_portrait():
    """A short straight run: three posts and the two spans between them."""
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


# name -> (builder, (lo, hi) bounds), for render_all.STATIC.
SPRITES = {
    "wall_post": (wall_post, POST_BOUNDS),
    "gate_small_x": (gate_small_x, GATE_SMALL_X_BOUNDS),
    "gate_small_z": (gate_small_z, GATE_SMALL_Z_BOUNDS),
    "gate_small_ew": (gate_small_ew, GATE_SMALL_DIAG_BOUNDS),
    "gate_small_x_w1": (gate_small_x_w1, GATE_SMALL_X_BOUNDS),
    "gate_small_z_w1": (gate_small_z_w1, GATE_SMALL_Z_BOUNDS),
    "gate_small_ew_w1": (gate_small_ew_w1, GATE_SMALL_DIAG_BOUNDS),
    "gate_small_x_w2": (gate_small_x_w2, GATE_SMALL_X_BOUNDS),
    "gate_small_z_w2": (gate_small_z_w2, GATE_SMALL_Z_BOUNDS),
    "gate_small_ew_w2": (gate_small_ew_w2, GATE_SMALL_DIAG_BOUNDS),
    "gate_small_x_w3": (gate_small_x_w3, GATE_SMALL_X_BOUNDS),
    "gate_small_z_w3": (gate_small_z_w3, GATE_SMALL_Z_BOUNDS),
    "gate_small_ew_w3": (gate_small_ew_w3, GATE_SMALL_DIAG_BOUNDS),
    "gate_small_x_w4": (gate_small_x_w4, GATE_SMALL_X_BOUNDS),
    "gate_small_z_w4": (gate_small_z_w4, GATE_SMALL_Z_BOUNDS),
    "gate_small_ew_w4": (gate_small_ew_w4, GATE_SMALL_DIAG_BOUNDS),
}
# name -> (builder, look-at target, framed size, camera elevation), for
# render_all.PORTRAITS.
PORTRAITS = {
    "wall": (wall_portrait, (0.0, 0.0, 0.62), 3.3, 20),
    "gate": (gate_portrait, (0.12, -0.2, 0.72), 3.3, 18),
}
