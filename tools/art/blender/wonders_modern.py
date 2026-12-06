"""The Modern Age's wonders: Hoover Dam and Kremlin.

Built like the wonders in `wonders.py`: at the origin on Z = 0, 6 x 6 tiles
(`HALF` = 3), fronts toward -X and -Y, one look for every culture, with team
colour somewhere on each.
"""

import math
import random

import bpy

from kit import MeshBuilder, Wall, box, cylinder, lumpy, masonry, paint, ring, sphere, tiled_hip, tint
from models import _flag, _wall_banner, dirt_patch
from wonders import HALF, _mats

SQ = math.sqrt(0.5)
DIAG = math.pi / 4  # a box turned to run along the canyon


def _modern_mats():
    """The wonders' palette plus this file's own concrete, rock, water,
    brick and roofs."""
    m = _mats()
    m.update(
        {
            "dam_concrete": paint("dam_concrete", (0.8, 0.76, 0.68), (0.66, 0.62, 0.55), scale=4),
            "dam_rock": paint("dam_rock", (0.6, 0.29, 0.15), (0.42, 0.18, 0.1), scale=3),
            "dam_rock_pale": paint("dam_rock_pale", (0.74, 0.47, 0.27), (0.55, 0.32, 0.17), scale=3),
            "dam_rock_dark": paint("dam_rock_dark", (0.48, 0.23, 0.13), (0.32, 0.15, 0.08), scale=3),
            "dam_water": paint("dam_water", (0.14, 0.38, 0.5), (0.08, 0.26, 0.38), scale=3, roughness=0.15),
            "dam_foam": paint("dam_foam", (0.92, 0.95, 0.96), (0.74, 0.82, 0.86), scale=8, roughness=0.4),
            "dam_asphalt": paint("dam_asphalt", (0.3, 0.3, 0.32), (0.2, 0.2, 0.22), scale=8),
            "dam_scrub": paint("dam_scrub", (0.52, 0.56, 0.3), (0.34, 0.38, 0.2), scale=6),
            "krem_brick": paint("krem_brick", (0.66, 0.2, 0.14), (0.46, 0.12, 0.09), scale=9),
            "krem_green": paint("krem_green", (0.14, 0.42, 0.28), (0.08, 0.28, 0.18), scale=5, roughness=0.5),
            "krem_star": paint("krem_star", (0.95, 0.12, 0.1), (0.7, 0.05, 0.05), scale=4, roughness=0.25, metallic=0.2),
            "krem_white": paint("krem_white", (0.96, 0.94, 0.88), (0.84, 0.81, 0.74), scale=5),
            "krem_yellow": paint("krem_yellow", (0.95, 0.84, 0.56), (0.8, 0.67, 0.42), scale=5),
            "krem_blue": paint("krem_blue", (0.24, 0.42, 0.72), (0.14, 0.27, 0.52), scale=5, roughness=0.5),
            "krem_red": paint("krem_red", (0.82, 0.2, 0.16), (0.6, 0.12, 0.1), scale=5, roughness=0.5),
            "krem_silver": paint("krem_silver", (0.82, 0.84, 0.86), (0.6, 0.62, 0.66), scale=5, roughness=0.3, metallic=0.6),
            "krem_paving": paint("krem_paving", (0.46, 0.43, 0.38), (0.36, 0.33, 0.29), scale=6),
        }
    )
    return m


# Shared helpers ---------------------------------------------------------------


def _prism(poly, z0, z1, mat, name="prism", top=None, smooth=False):
    """A solid standing on a polygon (xy points, either way round) from z0 to
    z1; the polygon may be concave. `top` is a second loop of the same length
    for the top (a slab with sloping sides)."""
    import bmesh

    top = top or poly
    bm = bmesh.new()
    lo = [bm.verts.new((x, y, z0)) for x, y in poly]
    hi = [bm.verts.new((x, y, z1)) for x, y in top]
    n = len(poly)
    faces = [bm.faces.new(list(reversed(lo))), bm.faces.new(hi)]
    for i in range(n):
        j = (i + 1) % n
        bm.faces.new((lo[i], lo[j], hi[j], hi[i]))
    bmesh.ops.triangulate(bm, faces=faces)
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    for f in bm.faces:
        f.smooth = smooth
    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    obj.data.materials.append(mat)
    return obj


def _star(m, x, y, z, r=0.12, depth=0.04):
    """A red five-pointed star standing upright, its face to the camera, on a
    gilt rim."""
    mb = MeshBuilder("star")
    face = (-SQ, -SQ)  # toward the camera
    side = (SQ, -SQ)
    for mat, rr, d in ((m["gold"], r * 1.12, depth), (m["krem_star"], r, depth * 1.6)):
        loops = []
        for o in (-d / 2, d / 2):
            loop = []
            for k in range(10):
                a = math.pi / 2 + k * math.pi / 5
                q = rr if k % 2 == 0 else rr * 0.42
                u, w = q * math.cos(a), q * math.sin(a)
                loop.append((x + side[0] * u + face[0] * o, y + side[1] * u + face[1] * o, z + w))
            loops.append(loop)
        # A star is concave: build it as ten wedges from the middle.
        for k in range(10):
            j = (k + 1) % 10
            c0 = (x + face[0] * -d / 2, y + face[1] * -d / 2, z)
            c1 = (x + face[0] * d / 2, y + face[1] * d / 2, z)
            mb.hexa((c0, loops[0][k], loops[0][j], c0, c1, loops[1][k], loops[1][j], c1), mat)
    mb.finish()


# Hoover Dam -------------------------------------------------------------------


def _uv(u, v):
    """The canyon's frame: u runs up the river toward the far corner (+X+Y),
    v across it toward the right corner (+X-Y)."""
    return ((u + v) * SQ, (u - v) * SQ)


DAM_C = -2.45  # the dam's centre of curvature, downstream, along u
DAM_R = 2.85  # radius of its upstream face
DAM_H = 1.7  # crest height
DAM_A = 0.66  # half the angle it spans (its ends bury in the rock)
CLIFF = 1.55  # the canyon walls stand at |v| = CLIFF
POOL = 1.52  # the reservoir's surface


def _dam_pt(a, r, z):
    x, y = _uv(DAM_C + r * math.cos(a), r * math.sin(a))
    return (x, y, z)


def _dam_thick(z):
    """The dam's thickness at height z: broad at the foot, thin at the crest."""
    t = 1.0 - z / DAM_H
    return 0.26 + 0.7 * t**1.7


def _jitter_poly(poly, rng, step=0.28, amount=0.06, clamp=HALF - 0.12):
    """Break a polygon's straight edges into wandering ones, kept inside the
    footprint."""
    out = []
    n = len(poly)
    for i in range(n):
        (ax, ay), (bx, by) = poly[i], poly[(i + 1) % n]
        length = math.hypot(bx - ax, by - ay)
        pieces = max(1, int(length / step))
        nx, ny = (-(by - ay) / max(length, 1e-6), (bx - ax) / max(length, 1e-6))
        for k in range(pieces):
            t = k / pieces
            d = 0.0 if k == 0 else rng.uniform(-amount, amount)
            px = min(clamp, max(-clamp, ax + (bx - ax) * t + nx * d))
            py = min(clamp, max(-clamp, ay + (by - ay) * t + ny * d))
            out.append((px, py))
    return out


def _rock_layer(poly, z0, z1, mat, seed, inset=0.05):
    """One stratum of canyon rock: a slab with ragged sides that lean in a
    little, roughened all over."""
    rng = random.Random(seed)
    lo = _jitter_poly(poly, rng)
    cx = sum(p[0] for p in lo) / len(lo)
    cy = sum(p[1] for p in lo) / len(lo)
    hi = []
    for x, y in lo:
        d = math.hypot(cx - x, cy - y) or 1.0
        k = inset * rng.uniform(0.5, 1.5) / d
        hi.append((x + (cx - x) * k, y + (cy - y) * k))
    obj = _prism(lo, z0, z1, mat, name="rock", top=hi)
    sub = obj.modifiers.new("sub", "SUBSURF")
    sub.subdivision_type = "SIMPLE"
    sub.levels = sub.render_levels = 3
    lumpy(obj, strength=0.07, size=0.25, seed=seed)
    return obj


def _canyon_side(m, sign, seed):
    """The canyon wall on one side (sign -1: the left corner, -X+Y; +1: the
    right corner, +X-Y), in terraced strata stepping back from the camera,
    with a sheer cliff over the river."""
    e = HALF - 0.12
    layers = (
        (0.0, 0.62, 0.0, 0.0, "dam_rock"),
        (0.62, 1.2, 0.04, 0.3, "dam_rock_pale"),
        (1.2, 1.78, 0.1, 0.62, "dam_rock"),
        (1.78, 2.08, 0.24, 1.05, "dam_rock_dark"),
    )
    for k, (z0, z1, cliff, outer, mat) in enumerate(layers):
        # The cliff line: x - y = sign * (CLIFF + cliff) * sqrt(2).
        c = sign * (CLIFF + cliff) / SQ
        o = e - outer
        if sign < 0:  # bounded by x >= -o (the left face) and y <= e
            poly = [(-o, -o - c), (e + c, e), (-o, e)]
            if e + c < -o:
                continue
        else:  # bounded by y >= -o (the right face) and x <= e
            poly = [(-o + c, -o), (e, -o), (e, e - c)]
        _rock_layer(poly, z0, z1, m[mat], seed + k)
    # Boulders fallen at the foot of the cliff, and scrub on the ledges.
    rng = random.Random(seed + 9)
    for k in range(7):
        u = rng.uniform(-3.4, -0.9)
        v = sign * (CLIFF - rng.uniform(0.0, 0.12))
        x, y = _uv(u, v)
        if max(abs(x), abs(y)) > e - 0.1:
            continue
        b = sphere(rng.uniform(0.07, 0.14), (x, y, 0.04), m["dam_rock_dark"], scale=(1, 1, 0.7), subdiv=2)
        lumpy(b, strength=0.04, size=0.06, seed=seed + 20 + k)
    for k in range(10):
        layer = rng.choice(((0.62, 0.3), (1.2, 0.62), (1.78, 1.05)))
        o = e - layer[1] + rng.uniform(0.04, 0.2)
        t = rng.uniform(0.05, 0.6)
        x, y = (-o, e - t * 2.6) if sign < 0 else (e - t * 2.6, -o)
        if (x - y) * sign * SQ < CLIFF + 0.15:
            continue
        s = sphere(rng.uniform(0.05, 0.08), (x, y, layer[0] + 0.03), m["dam_scrub"], scale=(1, 1, 0.65), subdiv=2)
        lumpy(s, strength=0.02, size=0.04, seed=seed + 40 + k)


def _dam_body(m):
    """The arch: a thin curved wall bowed toward the reservoir, its concave
    face toward the camera, thickening down to its foot."""
    steps = 40
    zs = [DAM_H * k / 8 for k in range(9)]
    rings = []
    for i in range(steps + 1):
        a = -DAM_A + 2 * DAM_A * i / steps
        loop = [_dam_pt(a, DAM_R, 0.0), _dam_pt(a, DAM_R, DAM_H)]
        for z in reversed(zs):
            loop.append(_dam_pt(a, DAM_R - _dam_thick(z), z))
        rings.append(loop)
    mb = MeshBuilder("dam")
    mb.loft(rings, m["dam_concrete"])
    # Faint lifts of the pour across the face, for scale.
    lift = tint(m["dam_concrete"], 0.9)
    for z in (0.35, 0.7, 1.05, 1.38):
        r = DAM_R - _dam_thick(z)
        band = []
        for i in range(steps + 1):
            a = -DAM_A + 2 * DAM_A * i / steps
            band.append([_dam_pt(a, r + 0.01, z - 0.012), _dam_pt(a, r - 0.012, z - 0.012), _dam_pt(a, r - 0.012, z + 0.012), _dam_pt(a, r + 0.01, z + 0.012)])
        mb.loft(band, lift)
    # The crest: a road between two parapets.
    inner, outer = DAM_R - _dam_thick(DAM_H) - 0.04, DAM_R + 0.02
    road, para_dn, para_up = [], [], []
    for i in range(steps + 1):
        a = -DAM_A + 2 * DAM_A * i / steps
        road.append([_dam_pt(a, inner + 0.06, DAM_H), _dam_pt(a, outer - 0.06, DAM_H), _dam_pt(a, outer - 0.06, DAM_H + 0.012), _dam_pt(a, inner + 0.06, DAM_H + 0.012)])
        para_dn.append([_dam_pt(a, inner, DAM_H - 0.05), _dam_pt(a, inner + 0.05, DAM_H - 0.05), _dam_pt(a, inner + 0.05, DAM_H + 0.07), _dam_pt(a, inner, DAM_H + 0.07)])
        para_up.append([_dam_pt(a, outer - 0.05, DAM_H - 0.02), _dam_pt(a, outer, DAM_H - 0.02), _dam_pt(a, outer, DAM_H + 0.06), _dam_pt(a, outer - 0.05, DAM_H + 0.06)])
    mb.loft(road, m["dam_asphalt"])
    mb.loft(para_dn, m["dam_concrete"])
    mb.loft(para_up, m["dam_concrete"])
    mb.finish()


def _crest_tower(m, a, seed):
    """A stepped Art Deco tower on the crest's downstream side, flying the
    owner's flag."""
    r = DAM_R - _dam_thick(DAM_H) - 0.06
    x, y, _ = _dam_pt(a, r, 0)
    turn = DIAG + a
    box((0.2, 0.2, 0.62), (x, y, DAM_H - 0.12), m["dam_concrete"], rot=(0, 0, turn))
    box((0.16, 0.16, 0.14), (x, y, DAM_H + 0.26), tint(m["dam_concrete"], 0.95), rot=(0, 0, turn))
    box((0.11, 0.11, 0.08), (x, y, DAM_H + 0.37), m["dam_concrete"], rot=(0, 0, turn))
    # Dark vertical slits down its front.
    fx, fy = -math.cos(turn), -math.sin(turn)  # its downstream face
    box((0.014, 0.13, 0.36), (x + fx * 0.105, y + fy * 0.105, DAM_H - 0.02), m["team"], rot=(0, 0, turn), bevel=False)
    box((0.016, 0.15, 0.025), (x + fx * 0.11, y + fy * 0.11, DAM_H + 0.16), m["gold"], rot=(0, 0, turn), bevel=False)
    _flag(m, x, y, DAM_H + 0.41, pole=0.42, w=0.32, h=0.2)


def _intake_tower(m, a, r):
    """A round intake tower standing in the reservoir: fluted shaft, a
    crown of dark windows and a cap, joined to the crest by a footbridge."""
    x, y, _ = _dam_pt(a, r, 0)
    top = DAM_H + 0.38
    cylinder(0.14, top - 0.4, (x, y, 0.4 + (top - 0.4) / 2), m["dam_concrete"], verts=20)
    for k in range(10):
        t = math.tau * k / 10
        box((0.03, 0.03, top - POOL - 0.12), (x + 0.14 * math.cos(t), y + 0.14 * math.sin(t), (POOL + top - 0.12) / 2), tint(m["dam_concrete"], 0.92), rot=(0, 0, t))
    cylinder(0.165, 0.06, (x, y, top - 0.15), m["dam_concrete"], verts=20)
    cylinder(0.15, 0.1, (x, y, top - 0.07), m["window"], verts=20)
    cylinder(0.17, 0.05, (x, y, top + 0.0), m["dam_concrete"], verts=20)
    cylinder(0.12, 0.08, (x, y, top + 0.06), tint(m["dam_concrete"], 0.95), verts=20, radius_top=0.05)
    ring(0.145, 0.012, (x, y, top - 0.18), m["team"], segments=20)
    # The footbridge back to the crest.
    x0, y0, _ = _dam_pt(a, DAM_R, 0)
    mx, my = (x + x0) / 2, (y + y0) / 2
    length = math.hypot(x - x0, y - y0)
    box((length, 0.06, 0.04), (mx, my, DAM_H + 0.02), m["dam_concrete"], rot=(0, 0, math.atan2(y - y0, x - x0)))


def _diag_banner(m, x, y, z_top, w=0.2, h=0.4):
    """A team banner hanging on a wall that faces the camera down the canyon
    (normal -X-Y)."""
    for dz, ww, hh, mat, out in ((0.0, w + 0.06, 0.025, m["timber"], 0.03), (-h / 2, w, h, m["team"], 0.02), (-0.06, w, 0.022, m["gold"], 0.035)):
        box((ww, 0.016, hh), (x - SQ * out, y - SQ * out, z_top + dz), mat, rot=(0, 0, -DIAG), bevel=False)
    for s in (-1, 1):  # two tails
        box((w / 2 - 0.01, 0.016, 0.07), (x - SQ * 0.02 + s * SQ * w / 4, y - SQ * 0.02 - s * SQ * w / 4, z_top - h - 0.02), m["team"], rot=(-s * 0.35 * SQ, s * 0.35 * SQ, -DIAG), bevel=False)


def _powerhouse_wing(m, sign):
    """One wing of the powerhouse at the dam's foot, beside the river: a
    long block with tall windows facing the water, a stepped roof and
    transformers."""
    u0, u1, v, w, h = -2.15, -0.72, sign * 0.86, 0.46, 0.5
    cx, cy = _uv((u0 + u1) / 2, v)
    length = u1 - u0
    box((length, w, h), (cx, cy, h / 2), m["dam_concrete"], rot=(0, 0, DIAG))
    box((length - 0.2, w - 0.16, 0.12), (*_uv((u0 + u1) / 2 + 0.1, v + sign * 0.03), h + 0.06), tint(m["dam_concrete"], 0.94), rot=(0, 0, DIAG))
    box((length + 0.02, w + 0.02, 0.03), (cx, cy, h + 0.0), tint(m["dam_concrete"], 0.85), rot=(0, 0, DIAG))
    # Tall windows on the side over the river.
    side = v - sign * w / 2
    for k in range(6):
        u = u0 + 0.16 + k * (length - 0.3) / 5
        x, y = _uv(u, side - sign * 0.005)
        box((0.07, 0.02, 0.3), (x, y, 0.24), m["glass"], rot=(0, 0, DIAG), bevel=False)
    # Its front end: windows and the owner's banner.
    fx, fy = _uv(u0 - 0.005, v)
    _diag_banner(m, fx, fy, h - 0.04, w=0.18, h=0.32)
    # Transformers on the roof.
    for k in range(3):
        x, y = _uv(u0 + 0.35 + k * 0.38, v + sign * 0.08)
        box((0.12, 0.1, 0.1), (x, y, h + 0.17), m["dark_stone"], rot=(0, 0, DIAG))
        for s in (-0.03, 0.03):
            cylinder(0.008, 0.08, (x + s * SQ, y - s * SQ, h + 0.26), m["metal"], verts=6)


def _river(m):
    """The river leaving the foot of the dam: a broad pool between the
    powerhouse wings narrowing down the canyon, white water at the outflows."""
    e = HALF - 0.2
    toe_u = DAM_C + DAM_R - _dam_thick(0.0)
    pts = []
    for k in range(9):  # along the dam's foot
        a = -0.22 + 0.44 * k / 8
        x, y, _ = _dam_pt(a, DAM_R - _dam_thick(0.0) + 0.03, 0)
        pts.append((x, y))
    right = [_uv(-2.3, 0.5), _uv(toe_u - 0.3, 0.62)]
    left = [_uv(toe_u - 0.3, -0.62), _uv(-2.3, -0.5)]
    # Down to the footprint's edge toward the front corner, where |v| = 0.5.
    end_l = (-e, -e + 0.5 / SQ)
    end_r = (-e + 0.5 / SQ, -e)
    poly = list(reversed(pts)) + left + [end_l, (-e, -e), end_r] + right
    _prism(poly, 0.0, 0.035, m["dam_water"], name="river")
    rng = random.Random(7)
    for sign in (-1, 1):
        for k in range(5):
            x, y = _uv(toe_u - 0.25 - k * 0.12 + rng.uniform(-0.04, 0.04), sign * (0.42 - k * 0.04) + rng.uniform(-0.05, 0.05))
            f = sphere(rng.uniform(0.06, 0.1) * (1 - k * 0.12), (x, y, 0.035), m["dam_foam"], scale=(1.4, 1.4, 0.3), subdiv=2)
            lumpy(f, strength=0.02, size=0.04, seed=70 + k + sign * 10)
    # Banks of sand between the water and the cliffs.
    for sign in (-1, 1):
        bank = [_uv(-1.6, sign * 0.55), _uv(-1.6, sign * (CLIFF + 0.05)), _uv(-4.3, sign * (CLIFF + 0.05)), _uv(-4.3, sign * 0.52)]
        bank = [(min(e, max(-e, x)), min(e, max(-e, y))) for x, y in bank]
        _prism(bank, 0.0, 0.025, m["sand"], name="bank")


def _reservoir(m):
    """Lake Mead in miniature: still water high behind the dam, filling the
    canyon to the far corner."""
    e = HALF - 0.12
    arc = []
    for i in range(25):
        a = -DAM_A + 2 * DAM_A * i / 24
        x, y, _ = _dam_pt(a, DAM_R - 0.04, 0)
        arc.append((x, y))
    # Arc from the left end (a < 0: v < 0, the left corner) to the right.
    y_r = arc[-1][1]
    x_l = arc[0][0]
    poly = arc + [(e, y_r), (e, e), (x_l, e)]
    _prism(poly, 0.3, POOL, m["dam_water"], name="reservoir")


def _rim(m):
    """Low rock shores round the far edges, holding the reservoir in."""
    e = HALF - 0.12
    for k, poly in enumerate((
        [(e - 0.45, -0.9), (e, -0.9), (e, e), (e - 0.45, e - 0.45)],
        [(-0.9, e - 0.45), (e - 0.45, e - 0.45), (e, e), (-0.9, e)],
    )):
        _rock_layer(poly, 0.3, POOL + 0.22, m["dam_rock"], 300 + k, inset=0.12)


def hoover_dam():
    """Hoover Dam: a curved concrete arch across a slice of red-rock canyon,
    the reservoir high behind it with intake towers standing in the water,
    Art Deco towers on the crest flying the owner's flags, and the
    powerhouse at its foot with the river flowing out toward the camera."""
    m = _modern_mats()
    dirt_patch(HALF, HALF, seed=110, mat=m["sand"])
    _canyon_side(m, -1, 111)
    _canyon_side(m, 1, 121)
    _reservoir(m)
    _dam_body(m)
    for a in (-0.3, 0.3):
        _crest_tower(m, a, 130)
    for a in (-0.42, -0.2, 0.2, 0.42):
        _intake_tower(m, a, DAM_R + 0.42)
    for sign in (-1, 1):
        _powerhouse_wing(m, sign)
    _river(m)
    _rim(m)


# Kremlin ----------------------------------------------------------------------

WALL_H = 0.55
WALL_T = 0.26
EDGE = 2.4  # the walls' outer faces


def _swallowtails(mb, m, wall, a, b, z, every=0.2):
    """Swallowtail merlons along a parapet: each a block with a V cut in
    its top."""
    n = max(2, int(abs(b - a) / every))
    for k in range(n + 1):
        u = a + (b - a) * k / n
        wall.mbox(mb, u, z + 0.05, 0.11, 0.1, 0.1, m["krem_brick"], out=-0.1)
        for s in (-1, 1):
            wall.mbox(mb, u + s * 0.033, z + 0.13, 0.045, 0.08, 0.1, m["krem_brick"], out=-0.1, tilt=-s * 0.35)


def _tent(m, x, y, base, w, h, verts=4, star=True):
    """A tall green tent roof over a tower, with a gilt spire and a red
    star."""
    turn = math.pi / verts
    cylinder(w * 0.72 if verts == 4 else w * 0.55, h, (x, y, base + h / 2), m["krem_green"], verts=verts, radius_top=0.0, rot=(0, 0, turn), smooth=False)
    top = base + h
    cylinder(0.012, 0.16, (x, y, top + 0.06), m["gold"], verts=6)
    sphere(0.03, (x, y, top + 0.02), m["gold"], subdiv=1)
    if star:
        _star(m, x, y, top + 0.24, r=0.1)
    return top + 0.36


def _square_tower(m, x, y, w, h, tent_h, seed, star=True):
    """A square brick wall tower: its body, a white-trimmed upper storey,
    then a tall green tent."""
    box((w, w, h), (x, y, h / 2), m["krem_brick"])
    for side, plane, c in (("-y", y - w / 2, x), ("-x", x - w / 2, y)):
        wall = Wall(side, plane)
        masonry(wall, c - w / 2, c + w / 2, 0.0, h, m["krem_brick"], block=(0.12, 0.05), seed=seed, shade=0.08)
        wall.box(c, h * 0.62, 0.05, 0.12, 0.02, m["window"], out=-0.005, bevel=False)
    box((w + 0.06, w + 0.06, 0.05), (x, y, h + 0.025), m["krem_white"])
    _swallowtail_ring(m, x, y, w, h + 0.05, seed)
    u = w * 0.72
    box((u, u, 0.26), (x, y, h + 0.18), m["krem_brick"])
    for side, plane, c in (("-y", y - u / 2, x), ("-x", x - u / 2, y)):
        wall = Wall(side, plane)
        for s in (-0.07, 0.07):
            wall.box(c + s * u * 3, h + 0.18, 0.045, 0.13, 0.02, m["window"], out=-0.005, bevel=False)
    box((u + 0.05, u + 0.05, 0.035), (x, y, h + 0.31), m["krem_white"])
    return _tent(m, x, y, h + 0.33, u, tent_h, star=star)


def _swallowtail_ring(m, x, y, w, z, seed):
    mb = MeshBuilder("merlons")
    for side, plane, c in (("-y", y - w / 2, x), ("-x", x - w / 2, y), ("+y", y + w / 2, x), ("+x", x + w / 2, y)):
        _swallowtails(mb, m, Wall(side, plane), c - w / 2 + 0.06, c + w / 2 - 0.06, z, every=0.14)
    mb.finish()


def _round_tower(m, x, y, r, h, tent_h, seed):
    """A round corner tower: a brick drum with a white band, an octagonal
    lantern, then a tall eight-sided green tent with a star."""
    cylinder(r, h, (x, y, h / 2), m["krem_brick"], verts=24)
    cylinder(r * 1.08, 0.12, (x, y, 0.06), tint(m["krem_brick"], 0.85), verts=24)
    ring(r * 1.0, 0.02, (x, y, h * 0.5), m["krem_white"], segments=24)
    cylinder(r + 0.03, 0.05, (x, y, h + 0.025), m["krem_white"], verts=24)
    mb = MeshBuilder("merlons")
    for k in range(14):
        t = math.tau * k / 14
        mb.box((x + r * math.cos(t), y + r * math.sin(t), h + 0.1), (0.1, 0.07, 0.1), m["krem_brick"], rot=(0, 0, t + math.pi / 2))
        for s in (-1, 1):
            px, py = x + r * math.cos(t) - math.sin(t) * s * 0.03, y + r * math.sin(t) + math.cos(t) * s * 0.03
            mb.box((px, py, h + 0.18), (0.04, 0.07, 0.07), m["krem_brick"], rot=(0, s * 0.0, t + math.pi / 2))
    mb.finish()
    lr = r * 0.62
    cylinder(lr, 0.3, (x, y, h + 0.2), m["krem_brick"], verts=8, smooth=False)
    for k in range(8):
        t = math.tau * (k + 0.5) / 8
        box((0.04, 0.02, 0.12), (x + lr * 0.93 * math.cos(t), y + lr * 0.93 * math.sin(t), h + 0.22), m["window"], rot=(0, 0, t + math.pi / 2), bevel=False)
    cylinder(lr + 0.04, 0.035, (x, y, h + 0.36), m["krem_white"], verts=8, smooth=False)
    return _tent(m, x, y, h + 0.375, lr * 1.3, tent_h, verts=8)


def _spasskaya(m, x, y, seed):
    """The great gate tower on the front wall: a brick block over an arched
    gate, a white-laced storey with a clock face to each side, an open
    octagon, and the tallest green spire with its star."""
    w, h = 0.6, 1.15
    box((w, w + 0.2, h), (x, y, h / 2), m["krem_brick"])
    front = Wall("-y", y - (w + 0.2) / 2)
    masonry(front, x - w / 2, x + w / 2, 0.0, h, m["krem_brick"], block=(0.12, 0.05), seed=seed, shade=0.08, holes=((x - 0.13, x + 0.13, 0.0, 0.42),))
    front.box(x, 0.2, 0.24, 0.4, 0.02, m["window"], out=-0.005, bevel=False)
    sphere(0.12, front.pt(x, 0.4, -0.005), m["window"], scale=(1, 0.15, 0.9), subdiv=2)
    masonry(Wall("-x", x - w / 2), y - (w + 0.2) / 2, y + (w + 0.2) / 2, 0.0, h, m["krem_brick"], block=(0.12, 0.05), seed=seed + 1, shade=0.08)
    for u in (x - 0.2, x + 0.2):
        _wall_banner(m, front, u, h - 0.12, w=0.13, h=0.42)
    box((w + 0.06, w + 0.26, 0.05), (x, y, h + 0.025), m["krem_white"])
    _swallowtail_ring(m, x, y, w, h + 0.05, seed)
    # The clock storey.
    c, ch = 0.46, 0.5
    z0 = h + 0.05
    box((c, c, ch), (x, y, z0 + ch / 2), m["krem_brick"])
    for k, (sx, sy) in enumerate(((-1, -1), (1, -1), (-1, 1), (1, 1))):
        cylinder(0.025, ch + 0.18, (x + sx * c / 2, y + sy * c / 2, z0 + (ch + 0.18) / 2), m["krem_white"], verts=8)
        sphere(0.035, (x + sx * c / 2, y + sy * c / 2, z0 + ch + 0.2), m["gold"], subdiv=1)
        cylinder(0.006, 0.06, (x + sx * c / 2, y + sy * c / 2, z0 + ch + 0.25), m["gold"], verts=4)
    for wall, u in ((Wall("-y", y - c / 2), x), (Wall("-x", x - c / 2), y)):
        disc = (math.radians(90), 0, 0) if wall.axis == "y" else (0, math.radians(90), 0)
        cylinder(0.15, 0.02, wall.pt(u, z0 + ch / 2, 0.01), m["gold"], verts=24, rot=disc)
        cylinder(0.125, 0.02, wall.pt(u, z0 + ch / 2, 0.02), m["krem_white"], verts=24, rot=disc)
        wall.box(u, z0 + ch / 2 + 0.04, 0.015, 0.09, 0.01, m["iron"], out=0.03, bevel=False)
        wall.box(u + 0.03, z0 + ch / 2, 0.07, 0.015, 0.01, m["iron"], out=0.03, bevel=False)
    box((c + 0.06, c + 0.06, 0.04), (x, y, z0 + ch + 0.02), m["krem_white"])
    # The open octagon, its arches dark, then the spire.
    o = 0.3
    z1 = z0 + ch + 0.04
    cylinder(o / 2 + 0.02, 0.36, (x, y, z1 + 0.18), m["krem_brick"], verts=8, smooth=False)
    for k in range(8):
        t = math.tau * (k + 0.5) / 8
        box((0.05, 0.02, 0.2), (x + (o / 2 + 0.01) * math.cos(t), y + (o / 2 + 0.01) * math.sin(t), z1 + 0.18), m["window"], rot=(0, 0, t + math.pi / 2), bevel=False)
    cylinder(o / 2 + 0.05, 0.035, (x, y, z1 + 0.37), m["krem_white"], verts=8, smooth=False)
    return _tent(m, x, y, z1 + 0.39, o * 1.2, 1.25, verts=8)


def _onion(m, x, y, z, r, mat, h=None, stripes=None, cross=True):
    """An onion dome on a slim drum: swelling past the drum, then drawn up
    into a point, with a gilt cross. `stripes` paints alternate bands of
    gores in a second material."""
    h = h or r * 2.3
    prof = [(0.0, 0.78), (0.12, 0.96), (0.28, 1.05), (0.42, 1.0), (0.56, 0.82), (0.7, 0.52), (0.82, 0.26), (0.92, 0.1), (1.0, 0.02)]
    segs = 16
    mb = MeshBuilder("onion")
    for k in range(segs):
        mat_k = stripes if stripes is not None and k % 2 else mat
        t0, t1 = math.tau * k / segs, math.tau * (k + 1) / segs
        for (z0, a0), (z1, a1) in zip(prof, prof[1:]):
            p = [
                (x + r * a0 * math.cos(t0), y + r * a0 * math.sin(t0), z + h * z0),
                (x + r * a0 * math.cos(t1), y + r * a0 * math.sin(t1), z + h * z0),
                (x + r * a1 * math.cos(t1), y + r * a1 * math.sin(t1), z + h * z1),
                (x + r * a1 * math.cos(t0), y + r * a1 * math.sin(t0), z + h * z1),
            ]
            mb._face([mb.bm.verts.new(q) for q in p], mb._slot(mat_k), True)
    obj = mb.finish()
    import bmesh  # weld the gores so the dome shades smoothly

    bm = bmesh.new()
    bm.from_mesh(obj.data)
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-5)
    bm.to_mesh(obj.data)
    bm.free()
    top = z + h
    if cross:
        cylinder(0.008, 0.16, (x, y, top + 0.07), m["gold"], verts=6)
        box((0.07, 0.012, 0.012), (x, y, top + 0.1), m["gold"], rot=(0, 0, -DIAG), bevel=False)
    return top


def _drum_dome(m, x, y, z, r, drum_h, mat, stripes=None):
    """A drum with dark slit windows carrying an onion dome."""
    cylinder(r * 0.82, drum_h, (x, y, z + drum_h / 2), m["krem_white"], verts=16)
    for k in range(8):
        t = math.tau * (k + 0.5) / 8
        if math.cos(t) > 0.3 and math.sin(t) > 0.3:
            continue
        box((0.02, 0.012, drum_h * 0.5), (x + r * 0.82 * math.cos(t), y + r * 0.82 * math.sin(t), z + drum_h * 0.52), m["window"], rot=(0, 0, t + math.pi / 2), bevel=False)
    ring(r * 0.82, 0.01, (x, y, z + drum_h), m["krem_white"], segments=16)
    return _onion(m, x, y, z + drum_h, r, mat, stripes=stripes)


def _cathedral(m, x, y, w, d, h, domes, seed):
    """A white cathedral: a block with rounded gables (zakomary) along its
    top, tall slit windows, and domes on drums."""
    box((w, d, h), (x, y, h / 2), m["krem_white"])
    for side, plane, c, span in (("-y", y - d / 2, x, w), ("-x", x - w / 2, y, d)):
        wall = Wall(side, plane)
        bays = 3 if span > 0.6 else 2
        for k in range(bays):
            u = c - span / 2 + span * (k + 0.5) / bays
            wall.box(u, h * 0.55, 0.05, h * 0.36, 0.02, m["window"], out=-0.005, bevel=False)
            disc = (math.radians(90), 0, 0) if wall.axis == "y" else (0, math.radians(90), 0)
            cylinder(span / bays / 2 - 0.01, 0.03, wall.pt(u, h, 0.0), m["krem_white"], verts=16, rot=disc)
            cylinder(span / bays / 2 - 0.04, 0.02, wall.pt(u, h, 0.02), tint(m["krem_white"], 0.88), verts=16, rot=disc)
        for k in range(bays + 1):
            u = c - span / 2 + span * k / bays
            wall.box(u, h / 2, 0.03, h, 0.02, tint(m["krem_white"], 0.9))
    box((w - 0.04, d - 0.04, 0.08), (x, y, h + 0.04), m["krem_silver"])
    tops = []
    for dx, dy, r, dh, mat, stripes in domes:
        tops.append(_drum_dome(m, x + dx, y + dy, h + 0.06, r, dh, m[mat], None if stripes is None else m[stripes]))
    return max(tops)


def _bell_tower(m, x, y):
    """Ivan the Great: a tall white bell tower in stepped octagonal tiers,
    each opened in dark arches, with a gilt onion on top."""
    tiers = ((0.27, 0.0, 0.85), (0.23, 0.85, 0.6), (0.19, 1.45, 0.55), (0.15, 2.0, 0.35))
    for k, (r, z0, h) in enumerate(tiers):
        cylinder(r, h, (x, y, z0 + h / 2), m["krem_white"], verts=8, smooth=False)
        cylinder(r + 0.03, 0.04, (x, y, z0 + h - 0.02), tint(m["krem_white"], 0.9), verts=8, smooth=False)
        n_open = k > 0
        for j in range(8):
            t = math.tau * (j + 0.5) / 8
            if math.cos(t) > 0.3 and math.sin(t) > 0.3:
                continue
            oh = h * (0.5 if n_open else 0.25)
            box((r * 0.42, 0.02, oh), (x + r * 0.93 * math.cos(t), y + r * 0.93 * math.sin(t), z0 + h * 0.5), m["window"], rot=(0, 0, t + math.pi / 2), bevel=False)
        if k > 0:
            # A bell in the arches.
            cylinder(r * 0.4, 0.1, (x, y, z0 + h * 0.4), m["bronze"], verts=10, radius_top=r * 0.2)
    top = 2.35
    cylinder(0.12, 0.2, (x, y, top + 0.1), m["krem_white"], verts=12)
    ring(0.12, 0.012, (x, y, top + 0.2), m["gold"], segments=16)
    return _onion(m, x, y, top + 0.2, 0.15, m["gold"], h=0.36)


def _palace(m, x, y, w, d, h):
    """The Grand Palace along the back: a long pale-yellow front of white-
    framed windows in two rows, a green roof, a little gilt-domed lantern
    flying the owner's flag."""
    box((w, d, h), (x, y, h / 2), m["krem_yellow"])
    for side, plane, c, span in (("-y", y - d / 2, x, w), ("-x", x - w / 2, y, d)):
        wall = Wall(side, plane)
        n = max(2, int(span / 0.2))
        for k in range(n):
            u = c - span / 2 + span * (k + 0.5) / n
            for z, wh in ((h * 0.3, 0.16), (h * 0.7, 0.13)):
                wall.box(u, z, 0.09, wh + 0.04, 0.012, m["krem_white"], bevel=False)
                wall.box(u, z, 0.06, wh, 0.012, m["glass"], out=0.004, bevel=False)
        wall.box(c, h * 0.5, span + 0.02, 0.03, 0.02, m["krem_white"], bevel=False)
        wall.box(c, h - 0.03, span + 0.04, 0.06, 0.03, m["krem_white"])
    front = Wall("-y", y - d / 2)
    for u in (x - w * 0.3, x + w * 0.3):
        _wall_banner(m, front, u, h - 0.08, w=0.14, h=0.36, out=0.03)
    tiled_hip(w, d, 0.32, (x, y, h), m["krem_green"], style="slate", overhang=0.05, ridge=w * 0.7, seed=141)
    # The lantern: a drum and a gilt cupola, with the flag above.
    cylinder(0.15, 0.22, (x, y, h + 0.36), m["krem_yellow"], verts=16)
    sphere(0.15, (x, y, h + 0.47), m["krem_green"], scale=(1, 1, 0.8), subdiv=3)
    _flag(m, x, y, h + 0.58, pole=0.5, w=0.34, h=0.2)


def _kremlin_walls(m):
    """The four brick walls with swallowtail merlons and a white coping."""
    e = EDGE
    i = e - WALL_T
    runs = (
        ((0.0, -e + WALL_T / 2), (2 * e, WALL_T), "-y", -e, "x"),
        ((-e + WALL_T / 2, 0.0), (WALL_T, 2 * e), "-x", -e, "y"),
        ((0.0, e - WALL_T / 2), (2 * e, WALL_T), "+y", e, "x"),
        ((e - WALL_T / 2, 0.0), (WALL_T, 2 * e), "+x", e, "y"),
    )
    mb = MeshBuilder("merlons")
    for (cx, cy), (sx, sy), side, plane, axis in runs:
        box((sx, sy, WALL_H), (cx, cy, WALL_H / 2), m["krem_brick"])
        box((sx + 0.02, sy + 0.02, 0.03), (cx, cy, WALL_H + 0.015), tint(m["krem_brick"], 0.85))
        if side[0] == "-":
            masonry(Wall(side, plane), -e, e, 0.0, WALL_H, m["krem_brick"], block=(0.13, 0.05), seed=150 + len(side), shade=0.08)
            # A darker plinth along the foot.
            Wall(side, plane).box(0.0, 0.05, 2 * e, 0.1, 0.03, tint(m["krem_brick"], 0.8))
        outer = plane
        _swallowtails(mb, m, Wall(side, outer if side[0] == "-" else outer), -e + 0.1, e - 0.1, WALL_H + 0.03)
    mb.finish()
    # The wall walk.
    for (cx, cy), (sx, sy), _, _, _ in runs:
        box((sx - 0.06, sy - 0.06, 0.02), (cx, cy, WALL_H + 0.035), m["krem_paving"], bevel=False)
    return i


def _tree(m, x, y, s=1.0, seed=0):
    """A round courtyard tree (linden)."""
    cylinder(0.025 * s, 0.22 * s, (x, y, 0.11 * s), m["bark"], verts=6)
    rng = random.Random(seed)
    for k in range(3):
        b = sphere(0.13 * s * rng.uniform(0.85, 1.1), (x + rng.uniform(-0.05, 0.05) * s, y + rng.uniform(-0.05, 0.05) * s, (0.3 + 0.06 * k) * s), m["leaf"], scale=(1, 1, 0.85), subdiv=2)
        lumpy(b, strength=0.025, size=0.05, seed=seed + k)


def kremlin():
    """The Kremlin: red brick walls with swallowtail merlons, round corner
    towers and square wall towers under tall green tents with red stars, the
    great clock gate, and inside a yellow palace, white cathedrals under gilt
    and painted onion domes, and the white bell tower rising over all."""
    m = _modern_mats()
    dirt_patch(HALF, HALF, seed=150)
    e = EDGE
    box((2 * e + 0.2, 2 * e + 0.2, 0.08), (0, 0, 0.04), tint(m["stone"], 0.8))
    box((2 * e - 0.4, 2 * e - 0.4, 0.02), (0, 0, 0.09), m["krem_paving"], bevel=False)
    for (cx, cy, sx, sy) in ((-0.2, -1.6, 1.1, 0.6), (1.45, -1.3, 0.9, 0.95), (-1.5, 1.2, 0.95, 1.2)):
        box((sx, sy, 0.02), (cx, cy, 0.105), m["grass"], bevel=False)
    _kremlin_walls(m)
    # Towers: round at the corners, square along the walls, the clock gate
    # in the front wall and a second gate tower in the left.
    corner = e - 0.22
    for k, (x, y) in enumerate(((-corner, -corner), (corner, -corner), (-corner, corner), (corner, corner))):
        _round_tower(m, x, y, 0.32, 0.95, 0.85, 160 + k)
    for k, (x, y) in enumerate(((-1.35, -e + 0.13), (1.35, -e + 0.13), (-e + 0.13, -1.35), (-e + 0.13, 1.35), (e - 0.13, 0.0), (0.0, e - 0.13))):
        _square_tower(m, x, y, 0.38, 0.85, 0.62, 170 + k)
    _spasskaya(m, 0.2, -e + 0.13, 180)
    _square_tower(m, -e + 0.13, 0.15, 0.48, 1.0, 0.9, 185)
    # The palace along the back, the cathedrals round a square, the bell
    # tower.
    _palace(m, 0.35, 1.45, 2.8, 0.7, 0.72)
    _cathedral(m, -0.45, -0.15, 0.82, 0.72, 0.62, (
        (0.0, 0.0, 0.17, 0.26, "gold", None),
        (-0.22, -0.2, 0.11, 0.18, "gold", None),
        (0.22, -0.2, 0.11, 0.18, "gold", None),
        (-0.22, 0.2, 0.11, 0.18, "gold", None),
        (0.22, 0.2, 0.11, 0.18, "gold", None),
    ), 190)
    _cathedral(m, 0.95, -0.55, 0.6, 0.55, 0.5, (
        (0.0, 0.0, 0.14, 0.24, "krem_green", "gold"),
        (-0.16, -0.15, 0.09, 0.16, "gold", None),
        (0.16, 0.16, 0.09, 0.16, "krem_blue", "gold"),
    ), 191)
    # A many-domed church of painted onions, like the one on the square.
    _cathedral(m, -1.0, -0.95, 0.62, 0.62, 0.42, (
        (0.0, 0.0, 0.18, 0.5, "krem_red", "krem_green"),
        (-0.2, -0.2, 0.11, 0.18, "krem_blue", "krem_white"),
        (0.2, -0.2, 0.11, 0.2, "krem_green", "krem_yellow"),
        (-0.2, 0.2, 0.11, 0.2, "gold", "krem_red"),
        (0.2, 0.2, 0.1, 0.16, "krem_yellow", "krem_green"),
    ), 192)
    _bell_tower(m, 0.75, 0.45)
    for k, (x, y, s) in enumerate(((1.7, -1.55, 1.0), (1.25, -1.85, 0.8), (-1.75, 0.9, 1.0), (-1.4, 1.55, 0.9), (1.95, 0.5, 0.9), (-0.1, 0.75, 0.8))):
        _tree(m, x, y, s, seed=200 + k)


# name -> (builder, height of its top in tiles, (portrait look-at height,
# portrait size)). render_all.py registers these.
WONDERS = {
    "hoover_dam": (hoover_dam, 2.7, (0.9, 8.2)),
    "kremlin": (kremlin, 3.8, (1.5, 7.6)),
}
