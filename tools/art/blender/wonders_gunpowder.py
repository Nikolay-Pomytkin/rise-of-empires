"""The Gunpowder Age's wonders: Taj Mahal and Grand Bazaar.

Built like the wonders in `wonders.py`: at the origin on Z = 0, 6 x 6 tiles
(`HALF` = 3), fronts toward -X and -Y, one look for every culture, with team
colour somewhere on each.
"""

import math
import random

from kit import MeshBuilder, Wall, box, cylinder, lumpy, masonry, paint, ring, sphere, tint
from models import _awning_stall, _crate, _cypress, _flag, _market_mats, _sack, _sheet, _wall_banner, _window, dirt_patch
from wonders import HALF, _mats


def _gp_mats():
    """The wonders' palette plus this age's own stones."""
    m = _mats()
    m.update(
        {
            "gp_inlay": paint("gp_inlay", (0.66, 0.6, 0.52), (0.5, 0.45, 0.38), scale=6),
            "gp_recess": paint("gp_recess", (0.78, 0.76, 0.72), (0.6, 0.58, 0.55), scale=5),
            "gp_sandstone": paint("gp_sandstone", (0.7, 0.38, 0.28), (0.52, 0.26, 0.19), scale=6),
            "gp_wall": paint("gp_wall", (0.84, 0.6, 0.4), (0.64, 0.42, 0.26), scale=6),
            "gp_brick": paint("gp_brick", (0.64, 0.36, 0.26), (0.46, 0.24, 0.17), scale=9),
            "gp_rug": paint("gp_rug", (0.62, 0.16, 0.14), (0.42, 0.08, 0.08), scale=14),
            "gp_rug_blue": paint("gp_rug_blue", (0.2, 0.28, 0.5), (0.12, 0.16, 0.32), scale=14),
            "gp_spice": paint("gp_spice", (0.86, 0.5, 0.16), (0.64, 0.32, 0.08), scale=10),
            "gp_spice_red": paint("gp_spice_red", (0.7, 0.2, 0.12), (0.5, 0.1, 0.06), scale=10),
        }
    )
    return m


class _Face:
    """A flat vertical face from (x0, y0) to (x1, y1), any heading. `u` runs
    along it from the first point; `out` is away from the building (the
    face is walked counter-clockwise seen from above)."""

    def __init__(self, x0, y0, x1, y1):
        self.x0, self.y0 = x0, y0
        length = math.hypot(x1 - x0, y1 - y0)
        self.dx, self.dy = (x1 - x0) / length, (y1 - y0) / length
        self.nx, self.ny = self.dy, -self.dx
        self.length = length
        self.angle = math.atan2(self.dy, self.dx)

    def pt(self, u, z, out=0.0):
        return (self.x0 + self.dx * u + self.nx * out, self.y0 + self.dy * u + self.ny * out, z)

    def box(self, u, z, w, h, d, mat, out=0.0, bevel=True):
        return box((w, d, h), self.pt(u, z, out + d / 2), mat, rot=(0, 0, self.angle), bevel=bevel)

    def prism(self, mb, outline, out0, out1, mat):
        """A slab whose face is the convex `outline` of (u, z) points,
        standing from `out0` to `out1` off the face."""
        bm = mb.bm
        idx = mb._slot(mat)
        a = [bm.verts.new(self.pt(u, z, out0)) for u, z in outline]
        b = [bm.verts.new(self.pt(u, z, out1)) for u, z in outline]
        n = len(outline)
        mb._face(a, idx, False)
        mb._face(list(reversed(b)), idx, False)
        for i in range(n):
            j = (i + 1) % n
            mb._face([a[i], b[i], b[j], a[j]], idx, False)


def _pointed(u, z0, w, h, sharp=1.25, steps=7):
    """The outline of a pointed arch `w` wide and `h` tall overall,
    standing on z0 (counter-clockwise in (u, z))."""
    a = w / 2
    r = max(a * sharp, a * 1.0001)
    rise = math.sqrt(r * r - (r - a) ** 2)
    zs = z0 + max(0.0, h - rise)
    top = math.acos((a - r) / r)
    pts = [(u - a, z0), (u + a, z0)]
    for k in range(steps + 1):  # right side, up to the apex
        t = top * k / steps
        pts.append((u + a - r + r * math.cos(t), zs + r * math.sin(t)))
    for k in range(steps - 1, -1, -1):  # left side, back down
        t = top * k / steps
        pts.append((u - a + r - r * math.cos(t), zs + r * math.sin(t)))
    # Drop the duplicate apex and any repeats.
    clean = []
    for p in pts:
        if not clean or math.hypot(p[0] - clean[-1][0], p[1] - clean[-1][1]) > 1e-5:
            clean.append(p)
    if math.hypot(clean[0][0] - clean[-1][0], clean[0][1] - clean[-1][1]) < 1e-5:
        clean.pop()
    return clean


def _niche(mb, m, face, u, z0, w, h, depth=0.03, frame=0.035, inner="gp_recess", trim="gp_inlay", door=None):
    """A pointed niche: a framed arch sunk into the face, with an
    optional dark doorway or window inside it."""
    face.prism(mb, _pointed(u, z0 - frame * 0.4, w + 2 * frame, h + frame * 1.6), 0.0, 0.006, m[trim])
    face.prism(mb, _pointed(u, z0, w, h), 0.0, 0.012, m[inner])
    if door:
        dw, dh = door
        face.prism(mb, _pointed(u, z0, w * dw, h * dh), 0.0, 0.016, m["window"])


def _lathe(profile, loc, mat, sides=28, name="lathe"):
    """A solid of revolution from (radius, z) pairs, bottom to top."""
    x, y, z = loc
    mb = MeshBuilder(name)
    rings = []
    for r, zz in profile:
        r = max(r, 0.002)
        rings.append([(x + r * math.cos(math.tau * i / sides), y + r * math.sin(math.tau * i / sides), z + zz) for i in range(sides)])
    mb.loft(rings, mat, smooth=True)
    return mb.finish()


def _onion(r, h, loc, mat, neck=0.86, sides=32):
    """An onion dome on a drum of radius `r`: it swells out, then draws in
    to a point, `h` tall."""
    prof = []
    for k in range(17):
        t = k / 16
        # Swell to about 1.18 r at a third of the height, then taper with an
        # S-curve to the tip.
        if t < 0.35:
            s = t / 0.35
            rr = r * neck + (r * 1.18 - r * neck) * math.sin(s * math.pi / 2)
        else:
            s = (t - 0.35) / 0.65
            rr = r * 1.18 * (math.cos(s * math.pi / 2) ** 1.25) * (1 - 0.18 * math.sin(s * math.pi))
        prof.append((rr, h * t))
    return _lathe(prof, loc, mat, sides=sides, name="onion")


def _finial(m, x, y, z, s=1.0):
    """A gilded finial: stacked balls and a crescent-like disc on a rod."""
    cylinder(0.018 * s, 0.34 * s, (x, y, z + 0.17 * s), m["gold"], verts=8)
    for k, r in enumerate((0.05, 0.04, 0.03)):
        sphere(r * s, (x, y, z + (0.06 + 0.08 * k) * s), m["gold"], subdiv=2)
    ring(0.04 * s, 0.008 * s, (x, y, z + 0.34 * s), m["gold"], rot=(math.radians(90), 0, math.radians(-45)), segments=12)


def _chattri(m, x, y, z, r=0.2, post=0.32):
    """A little domed pavilion: a base, slim posts, a lip and an onion."""
    cylinder(r * 1.15, 0.06, (x, y, z + 0.03), m["marble"], verts=8)
    for k in range(8):
        a = math.tau * (k + 0.5) / 8
        cylinder(0.018, post, (x + r * 0.95 * math.cos(a), y + r * 0.95 * math.sin(a), z + 0.06 + post / 2), m["marble"], verts=6)
    cylinder(r * 0.75, post * 0.9, (x, y, z + 0.06 + post * 0.45), m["window"], verts=8)
    cylinder(r * 1.25, 0.04, (x, y, z + 0.08 + post), m["marble"], verts=8)
    _onion(r * 0.85, r * 1.7, (x, y, z + 0.1 + post), m["marble"], neck=0.95, sides=20)
    _finial(m, x, y, z + 0.08 + post + r * 1.7, s=0.5)


def _minaret(m, x, y, z, h=2.4):
    """A tapering minaret with three balconies and a chattri on top."""
    cylinder(0.2, 0.12, (x, y, z + 0.06), m["marble"], verts=8)
    cylinder(0.15, h, (x, y, z + 0.12 + h / 2), m["marble"], verts=16, radius_top=0.115)
    for k, t in enumerate((0.36, 0.68, 1.0)):
        zz = z + 0.12 + h * t
        rr = 0.15 - 0.035 * t
        cylinder(rr + 0.06, 0.05, (x, y, zz - 0.01), m["marble"], verts=16, radius_top=rr + 0.09)
        ring(rr + 0.085, 0.012, (x, y, zz + 0.05), m["marble"], segments=18)
        ring(rr + 0.002, 0.008, (x, y, zz - 0.07), m["gp_inlay"], segments=16)
    _chattri(m, x, y, z + 0.12 + h + 0.03, r=0.12, post=0.2)


def _taj_block(m, cx, cy, z0, w, c, h):
    """The mausoleum's body: a square with chamfered corners, a great iwan
    on each face the camera sees, stacked niches beside it and on the
    chamfers, and a parapet."""
    hw = w / 2
    # Octagon corners, counter-clockwise from the -Y face's left end.
    pts = [(cx - hw + c, cy - hw), (cx + hw - c, cy - hw), (cx + hw, cy - hw + c), (cx + hw, cy + hw - c), (cx + hw - c, cy + hw), (cx - hw + c, cy + hw), (cx - hw, cy + hw - c), (cx - hw, cy - hw + c)]
    body = MeshBuilder("taj_body")
    body.loft([[(px, py, z0) for px, py in pts], [(px, py, z0 + h) for px, py in pts]], m["marble"])
    body.loft([[(px + (px - cx) * 0.02, py + (py - cy) * 0.02, z0 + h) for px, py in pts], [(px + (px - cx) * 0.02, py + (py - cy) * 0.02, z0 + h + 0.05) for px, py in pts]], m["marble"])
    body.finish()
    detail = MeshBuilder("taj_detail")
    faces = [_Face(*pts[i], *pts[(i + 1) % 8]) for i in range(8)]
    seen = {0: "front", 7: "chamfer", 6: "front", 1: "chamfer", 5: "chamfer"}
    for i, face in enumerate(faces):
        kind = seen.get(i)
        if kind is None:
            continue
        L = face.length
        # A plinth course and a band under the parapet.
        detail.box(face.pt(L / 2, z0 + 0.05, 0.015), (L, 0.03, 0.1), m["gp_inlay"], rot=(0, 0, face.angle))
        detail.box(face.pt(L / 2, z0 + h - 0.06, 0.012), (L, 0.024, 0.04), m["gp_inlay"], rot=(0, 0, face.angle))
        if kind == "chamfer":
            nw = L * 0.56
            _niche(detail, m, face, L / 2, z0 + 0.16, nw, h * 0.4, door=(0.55, 0.62))
            _niche(detail, m, face, L / 2, z0 + 0.16 + h * 0.45, nw, h * 0.34, door=(0.5, 0.55))
            continue
        # The pishtaq: a tall framed portal standing proud and above the roof.
        pw = L * 0.6
        ph = h + 0.24
        face.prism(detail, [(L / 2 - pw / 2, z0), (L / 2 + pw / 2, z0), (L / 2 + pw / 2, z0 + ph), (L / 2 - pw / 2, z0 + ph)], 0.0, 0.07, m["marble"])
        fr = 0.045
        for du in (-pw / 2 + fr / 2 + 0.03, pw / 2 - fr / 2 - 0.03):
            detail.box(face.pt(L / 2 + du, z0 + ph / 2 + 0.02, 0.075), (fr, 0.01, ph - 0.12), m["gp_inlay"], rot=(0, 0, face.angle))
        detail.box(face.pt(L / 2, z0 + ph - 0.07, 0.075), (pw - 0.06, 0.01, fr), m["gp_inlay"], rot=(0, 0, face.angle))
        face.prism(detail, [(L / 2 - pw / 2 - 0.015, z0 + ph), (L / 2 + pw / 2 + 0.015, z0 + ph), (L / 2 + pw / 2 + 0.015, z0 + ph + 0.04), (L / 2 - pw / 2 - 0.015, z0 + ph + 0.04)], -0.01, 0.085, m["marble"])
        # The great arch, sunk deep, with a door and a window inside.
        aw, ah = pw * 0.68, ph * 0.74
        face.prism(detail, _pointed(L / 2, z0 + 0.02, aw + 0.07, ah + 0.06), 0.07, 0.078, m["gp_inlay"])
        face.prism(detail, _pointed(L / 2, z0 + 0.02, aw, ah), 0.07, 0.083, tint(m["gp_recess"], 0.82))
        face.prism(detail, _pointed(L / 2, z0 + 0.02, aw * 0.5, ah * 0.48, sharp=1.1), 0.07, 0.088, m["window"])
        face.prism(detail, _pointed(L / 2, z0 + 0.06 + ah * 0.52, aw * 0.36, ah * 0.28, sharp=1.1), 0.07, 0.088, m["window"])
        detail.box(face.pt(L / 2, z0 + 0.04 + ah * 0.5, 0.088), (aw * 0.62, 0.01, 0.02), m["marble"], rot=(0, 0, face.angle))
        # Slim pinnacles at the portal's corners.
        for du in (-pw / 2, pw / 2):
            px, py, _ = face.pt(L / 2 + du, 0, 0.035)
            cylinder(0.03, 0.34, (px, py, z0 + ph + 0.17), m["marble"], verts=8)
            cylinder(0.035, 0.1, (px, py, z0 + ph + 0.39), m["marble"], verts=8, radius_top=0.0)
        # Two stacked niches in each side bay.
        side = (L - pw) / 2
        for u in (side / 2, L - side / 2):
            nw = side * 0.62
            _niche(detail, m, face, u, z0 + 0.16, nw, h * 0.4, door=(0.55, 0.62))
            _niche(detail, m, face, u, z0 + 0.16 + h * 0.45, nw, h * 0.34, door=(0.5, 0.55))
    detail.finish()
    return pts


def taj_mahal():
    """The white marble mausoleum: a square, chamfered body with a great
    arched iwan on each face, an onion dome on a tall drum, four chattris,
    four minarets at the corners of its raised plinth, and before it a
    garden of cypresses and long reflecting pools."""
    m = _gp_mats()
    rng = random.Random(101)
    dirt_patch(HALF, HALF, seed=101)
    # The garden terrace: red sandstone with marble kerbs, lawns and pools.
    box((5.5, 5.5, 0.12), (0, 0, 0.06), m["gp_sandstone"])
    for side in ("-x", "-y"):
        masonry(Wall(side, -2.75), -2.75, 2.75, 0.0, 0.12, m["gp_sandstone"], block=(0.3, 0.06), seed=101, shade=0.06)
    zg = 0.12
    cx = cy = 0.55
    ps = 3.5  # the plinth's side
    ph = 0.36
    lo = cx - ps / 2  # -1.2

    # Lawns in the L before the plinth, split by the two canals.
    cw = 0.46  # canal width
    lawns = []
    for (x0, x1), (y0, y1) in (
        ((-2.6, lo - 0.18), (-2.6, cy - cw / 2 - 0.14)),
        ((-2.6, lo - 0.18), (cy + cw / 2 + 0.14, 2.6)),
        ((-2.6 + 0.0, cx - cw / 2 - 0.14), (-2.6, lo - 0.18)),
        ((cx + cw / 2 + 0.14, 2.6), (-2.6, lo - 0.18)),
    ):
        lawns.append((x0, x1, y0, y1))
        box((x1 - x0, y1 - y0, 0.04), ((x0 + x1) / 2, (y0 + y1) / 2, zg + 0.02), m["grass"])
    # Lawns behind and beside the plinth.
    box((0.5, 5.2, 0.04), (2.6 - 0.25 + 0.0, 0, zg + 0.02), m["grass"])
    box((5.2, 0.5, 0.04), (0, 2.6 - 0.25, zg + 0.02), m["grass"])
    # The canals, one to each iwan, with marble kerbs and fountain jets.
    for axis in ("x", "y"):
        a0, a1 = -2.75, lo
        mid = (a0 + a1) / 2
        length = a1 - a0
        if axis == "y":
            kerb = ((cw + 0.12, length, 0.06), (cx, mid, zg + 0.03))
            water = ((cw, length - 0.08, 0.02), (cx, mid + 0.02, zg + 0.058))
        else:
            kerb = ((length, cw + 0.12, 0.06), (mid, cy, zg + 0.03))
            water = ((length - 0.08, cw, 0.02), (mid + 0.02, cy, zg + 0.058))
        box(kerb[0], kerb[1], m["marble"])
        box(water[0], water[1], tint(m["water"], 0.8), bevel=False)
        for k in range(5):
            t = a0 + 0.3 + k * (length - 0.5) / 4
            p = (cx, t) if axis == "y" else (t, cy)
            cylinder(0.012, 0.14, (p[0], p[1], zg + 0.12), tint(m["water"], 1.5), verts=6)
            sphere(0.025, (p[0], p[1], zg + 0.19), tint(m["water"], 1.6), subdiv=1)
        # Cypresses in a row down each side of the canal.
        for k in range(3):
            t = a0 + 0.55 + k * (length - 0.85) / 2
            for s in (-1, 1):
                off = s * (cw / 2 + 0.36)
                p = (cx + off, t) if axis == "y" else (t, cy + off)
                _cypress(m, p[0], p[1], h=0.5 + rng.uniform(-0.04, 0.04), seed=rng.randrange(1000))
        # Team banners on tall poles at the garden's end of each canal.
        for s in (-1, 1):
            off = s * (cw / 2 + 0.1)
            p = (cx + off, -2.55) if axis == "y" else (-2.55, cy + off)
            cylinder(0.018, 0.95, (p[0], p[1], zg + 0.475), m["wood"], verts=8)
            sphere(0.03, (p[0], p[1], zg + 0.97), m["gold"], subdiv=1)
            if axis == "y":
                box((0.2, 0.025, 0.42), (p[0] + s * 0.11, p[1], zg + 0.68), m["team"])
                box((0.24, 0.03, 0.025), (p[0] + s * 0.11, p[1], zg + 0.9), m["gold"])
            else:
                box((0.025, 0.2, 0.42), (p[0], p[1] + s * 0.11, zg + 0.68), m["team"])
                box((0.03, 0.24, 0.025), (p[0], p[1] + s * 0.11, zg + 0.9), m["gold"])
    # The corner: a raised marble lotus pool with a fountain.
    fx = fy = -1.95
    box((0.9, 0.9, 0.12), (fx, fy, zg + 0.06), m["marble"])
    box((0.72, 0.72, 0.02), (fx, fy, zg + 0.115), m["water"], bevel=False)
    cylinder(0.12, 0.12, (fx, fy, zg + 0.18), m["marble"], verts=8, radius_top=0.16)
    cylinder(0.012, 0.22, (fx, fy, zg + 0.34), tint(m["water"], 1.5), verts=6)
    sphere(0.04, (fx, fy, zg + 0.46), tint(m["water"], 1.6), subdiv=1)
    for k, (bx, by) in enumerate(((-2.6, -1.3), (-1.3, -2.6), (-2.6, -2.6))):
        bush = sphere(0.13, (bx, by, zg + 0.1), m["hedge"], scale=(1, 1, 0.8), subdiv=2)
        lumpy(bush, strength=0.03, size=0.05, seed=k)
    for k, (bx, by) in enumerate(((2.55, 2.55), (2.55, -2.0), (-2.0, 2.55), (2.55, 0.2), (0.2, 2.55))):
        _cypress(m, bx, by, h=0.8, seed=200 + k)

    # The plinth: white marble with a row of blind arches round it.
    z0 = zg
    box((ps, ps, ph), (cx, cy, z0 + ph / 2), m["marble"])
    box((ps + 0.04, ps + 0.04, 0.03), (cx, cy, z0 + ph - 0.015), m["marble"])
    arches = MeshBuilder("plinth_arches")
    for face in (_Face(lo, cy - ps / 2, lo + ps, cy - ps / 2), _Face(lo, cy + ps / 2, lo, cy - ps / 2)):
        n = 11
        for k in range(n):
            u = ps * (k + 0.5) / n
            face.prism(arches, _pointed(u, z0 + 0.05, 0.16, 0.22), 0.0, 0.008, m["gp_recess"])
        arches.box(face.pt(ps / 2, z0 + 0.02, 0.01), (ps, 0.02, 0.04), m["gp_inlay"], rot=(0, 0, face.angle))
    arches.finish()
    # Steps up the middle of each front face.
    for k in range(3):
        box((0.5, 0.12 * (3 - k), 0.12), (cx, lo - 0.12 * (3 - k) / 2, z0 + 0.06 + 0.12 * k - 0.0), m["marble"])
        box((0.12 * (3 - k), 0.5, 0.12), (lo - 0.12 * (3 - k) / 2, cy, z0 + 0.06 + 0.12 * k), m["marble"])
    zt = z0 + ph

    # The mausoleum.
    w, c, h = 2.5, 0.5, 1.25
    _taj_block(m, cx, cy, zt, w, c, h)
    zr = zt + h + 0.05
    # The drum, the onion dome and its finial.
    cylinder(0.66, 0.42, (cx, cy, zr + 0.21), m["marble"], verts=40)
    ring(0.665, 0.02, (cx, cy, zr + 0.06), m["gp_inlay"], segments=40)
    ring(0.665, 0.02, (cx, cy, zr + 0.36), m["gp_inlay"], segments=40)
    cylinder(0.7, 0.04, (cx, cy, zr + 0.44), m["marble"], verts=40)
    dome_h = 1.45
    _onion(0.66, dome_h, (cx, cy, zr + 0.44), m["marble"], neck=0.98, sides=48)
    # A lotus crown at the tip.
    zd = zr + 0.44 + dome_h
    for k in range(10):
        a = math.tau * k / 10
        sphere(0.05, (cx + 0.08 * math.cos(a), cy + 0.08 * math.sin(a), zd - 0.12), m["marble"], scale=(1, 1, 1.6), subdiv=1)
    _finial(m, cx, cy, zd - 0.06, s=1.3)
    # Four chattris round the drum.
    for sx in (-1, 1):
        for sy in (-1, 1):
            _chattri(m, cx + sx * 0.82, cy + sy * 0.82, zr - 0.02, r=0.24, post=0.34)
    # Four minarets at the plinth's corners.
    for sx in (-1, 1):
        for sy in (-1, 1):
            _minaret(m, cx + sx * (ps / 2 - 0.22), cy + sy * (ps / 2 - 0.22), zt, h=2.3)
    # The owner's flag on the roof, behind the front chattri.
    _flag(m, cx - 0.35, cy - 1.05, zr - 0.02, pole=0.75, w=0.4, h=0.24)


def _shop_front(m, face, u, z0, w=0.3, h=0.46, awning=True, seed=0):
    """One shop in the outer arcade: a dark pointed opening framed by
    voussoirs of brick and stone, with a striped awning over it."""
    mb = MeshBuilder("shop")
    face.prism(mb, _pointed(u, z0 - 0.01, w + 0.08, h + 0.06), 0.0, 0.01, m["gp_brick"])
    face.prism(mb, _pointed(u, z0 - 0.01, w + 0.04, h + 0.03), 0.0, 0.014, m["cut_stone"])
    face.prism(mb, _pointed(u, z0, w, h), 0.0, 0.018, m["window"])
    mb.finish()
    if awning:
        za = z0 + h * 0.72
        reach = 0.26
        _sheet(
            (face.pt(u - w / 2 - 0.05, za - 0.12, reach), face.pt(u + w / 2 + 0.05, za - 0.12, reach), face.pt(u - w / 2 - 0.05, za, 0.02), face.pt(u + w / 2 + 0.05, za, 0.02)),
            (m["team"], m["canvas"]),
            sag=0.01,
            nu=4,
            nv=1,
            valance=0.04,
        )


def _small_dome(m, x, y, z, r, drum=0.06, mat="lead"):
    """A low dome on a square drum, as roofs a shop hall."""
    box((r * 2.2, r * 2.2, drum), (x, y, z + drum / 2), m["gp_wall"])
    cylinder(r * 1.02, drum * 0.6, (x, y, z + drum + drum * 0.3), m["gp_wall"], verts=16)
    sphere(r, (x, y, z + drum * 1.6), m[mat], scale=(1, 1, 0.72), subdiv=3)
    cylinder(0.012, 0.08, (x, y, z + drum * 1.6 + r * 0.72 + 0.03), m["gold"], verts=6)


def _gate(m, face, wall, u, z0, w, h, depth=0.14):
    """A grand gate: a tall portal standing proud, banded in brick and
    stone, a great pointed arch over the way in, a gilded roundel and
    merlons along the top, and the owner's banners either side."""
    mb = MeshBuilder("gate")
    face.prism(mb, [(u - w / 2, z0), (u + w / 2, z0), (u + w / 2, z0 + h), (u - w / 2, z0 + h)], 0.0, depth, m["gp_wall"])
    for k in range(5):  # brick bands
        zz = z0 + 0.2 + k * (h - 0.3) / 4
        face.prism(mb, [(u - w / 2 - 0.005, zz), (u + w / 2 + 0.005, zz), (u + w / 2 + 0.005, zz + 0.035), (u - w / 2 - 0.005, zz + 0.035)], depth - 0.01, depth + 0.004, m["gp_brick"])
    face.prism(mb, [(u - w / 2 - 0.03, z0 + h), (u + w / 2 + 0.03, z0 + h), (u + w / 2 + 0.03, z0 + h + 0.05), (u - w / 2 - 0.03, z0 + h + 0.05)], -0.02, depth + 0.03, m["cut_stone"])
    aw, ah = w * 0.66, h * 0.7
    face.prism(mb, _pointed(u, z0, aw + 0.1, ah + 0.07), depth, depth + 0.008, m["gp_brick"])
    face.prism(mb, _pointed(u, z0, aw + 0.05, ah + 0.035), depth, depth + 0.012, m["cut_stone"])
    face.prism(mb, _pointed(u, z0, aw, ah), depth, depth + 0.016, tint(m["gp_wall"], 0.7))
    face.prism(mb, _pointed(u, z0, aw * 0.7, ah * 0.72, sharp=1.1), depth, depth + 0.02, m["window"])
    # Merlons along the top.
    n = 7
    for k in range(n):
        uu = u - w / 2 + w * (k + 0.5) / n
        face.prism(mb, [(uu - 0.04, z0 + h + 0.05), (uu + 0.04, z0 + h + 0.05), (uu + 0.04, z0 + h + 0.13), (uu, z0 + h + 0.17), (uu - 0.04, z0 + h + 0.13)], 0.0, depth, m["gp_wall"])
    mb.finish()
    # The gilded roundel (the sultan's seal) over the arch.
    px, py, pz = face.pt(u, z0 + ah + 0.16, depth + 0.012)
    rot = (math.radians(90), 0, face.angle)
    cylinder(0.09, 0.02, (px, py, pz), m["gold"], verts=20, rot=rot)
    ring(0.095, 0.012, (px, py, pz), m["gold"], rot=rot, segments=20)
    # Banners on the face either side of the arch, and a pair of lanterns.
    for s in (-1, 1):
        bx, by, _ = face.pt(u + s * (w / 2 - 0.1), 0, 0)
        _wall_banner(m, wall, by if wall.axis == "x" else bx, z0 + h - 0.12, w=0.13, h=0.5, out=depth)
    # Corner turrets with little domes.
    for s in (-1, 1):
        px, py, _ = face.pt(u + s * (w / 2 + 0.02), 0, depth * 0.5)
        cylinder(0.07, h + 0.15, (px, py, z0 + (h + 0.15) / 2), m["gp_wall"], verts=10)
        ring(0.075, 0.012, (px, py, z0 + h + 0.15), m["cut_stone"], segments=12)
        sphere(0.07, (px, py, z0 + h + 0.15), m["lead"], scale=(1, 1, 1.4), subdiv=2)
        cylinder(0.008, 0.08, (px, py, z0 + h + 0.28), m["gold"], verts=6)


def _vault(m, axis, a0, a1, c, z_top, width, mat="lead"):
    """A street hall: a clerestory with windows under a long lead barrel
    vault, running along `axis` from a0 to a1, centred on c across."""
    length = a1 - a0
    mid = (a0 + a1) / 2
    h = 0.32
    if axis == "x":
        box((length, width, h), (mid, c, z_top + h / 2), m["gp_wall"])
        cylinder(width / 2 + 0.02, length + 0.04, (mid, c, z_top + h), m[mat], verts=24, rot=(0, math.radians(90), 0))
        win = Wall("-y", c - width / 2)
        ribs = [(a0 + length * (k + 0.5) / max(1, round(length / 0.4)), c) for k in range(max(1, round(length / 0.4)))]
    else:
        box((width, length, h), (c, mid, z_top + h / 2), m["gp_wall"])
        cylinder(width / 2 + 0.02, length + 0.04, (c, mid, z_top + h), m[mat], verts=24, rot=(math.radians(90), 0, 0))
        win = Wall("-x", c - width / 2)
        ribs = [(c, a0 + length * (k + 0.5) / max(1, round(length / 0.4))) for k in range(max(1, round(length / 0.4)))]
    for rx, ry in ribs:
        u = rx if axis == "x" else ry
        _window(m, win, u, z_top + h * 0.5, w=0.1, h=0.14, frame="cut_stone", arch=True, shutters=False, sill=None, mullion=False)
    win.box((a0 + a1) / 2, z_top + h - 0.01, length, 0.03, 0.03, m["cut_stone"])


def grand_bazaar():
    """A vast covered market: two vaulted streets crossing under a great
    dome, quarters of shop halls each under its own little lead dome, a
    raised domed hall for treasures, an arcade of shops with striped
    awnings all along its outer walls, a grand gate on each front, and
    stalls, rugs and spice sacks outside."""
    m = _gp_mats()
    g = _market_mats()
    rng = random.Random(113)
    dirt_patch(HALF, HALF, seed=113)
    box((5.5, 5.5, 0.12), (0, 0, 0.06), tint(m["stone"], 0.78))
    for side in ("-x", "-y"):
        masonry(Wall(side, -2.75), -2.75, 2.75, 0.0, 0.12, m["stone"], block=(0.32, 0.06), seed=113, shade=0.06)
    z0 = 0.12
    x0, x1 = -1.75, 2.55  # the market's walls
    sc = 0.4  # where the two streets run
    zw = z0 + 0.82  # top of the outer walls

    # The body of the market, with brick bands and a cornice on the fronts.
    box((x1 - x0, x1 - x0, zw - z0), ((x0 + x1) / 2, (x0 + x1) / 2, (z0 + zw) / 2), m["gp_wall"])
    fronts = ((_Face(0.0, x0, 1.0, x0), Wall("-y", x0)), (_Face(x0, 0.0, x0, -1.0), Wall("-x", x0)))
    for face, wall in fronts:
        wall.box((x0 + x1) / 2, z0 + 0.05, x1 - x0 + 0.02, 0.1, 0.03, m["stone"])
        for zz in (z0 + 0.62, z0 + 0.7):
            wall.box((x0 + x1) / 2, zz, x1 - x0, 0.03, 0.012, m["gp_brick"], bevel=False)
        wall.box((x0 + x1) / 2, zw - 0.03, x1 - x0 + 0.06, 0.06, 0.05, m["cut_stone"])
        # Shops along the wall, leaving room for the gate.
        n = 10
        for k in range(n):
            u = x0 + 0.22 + (x1 - x0 - 0.44) * k / (n - 1)
            if abs(u - sc) < 0.62:
                continue
            uu = u if face.dx else -u
            _shop_front(m, face, uu, z0 + 0.06, awning=True, seed=k)
    gy = Wall("-y", x0)
    gx = Wall("-x", x0)
    _gate(m, fronts[0][0], gy, sc, z0, 1.1, 1.75)
    _gate(m, fronts[1][0], gx, -sc, z0, 1.1, 1.75)

    # The two vaulted streets and the great dome where they cross.
    sw = 0.62
    _vault(m, "x", x0 + 0.1, x1, sc, zw, sw)
    _vault(m, "y", x0 + 0.1, x1, sc, zw, sw)
    cylinder(0.5, 0.36, (sc, sc, zw + 0.5), m["gp_wall"], verts=24)
    for k in range(12):
        a = math.tau * k / 12
        if math.cos(a) > 0.4 and math.sin(a) > 0.4:
            continue
        box((0.03, 0.1, 0.16), (sc + 0.505 * math.cos(a), sc + 0.505 * math.sin(a), zw + 0.5), m["window"], rot=(0, 0, a), bevel=False)
    ring(0.51, 0.025, (sc, sc, zw + 0.68), m["cut_stone"], segments=28)
    sphere(0.5, (sc, sc, zw + 0.68), m["lead"], scale=(1, 1, 0.75), subdiv=4)
    cylinder(0.14, 0.12, (sc, sc, zw + 1.08), m["gp_wall"], verts=12)
    sphere(0.14, (sc, sc, zw + 1.14), m["lead"], scale=(1, 1, 0.8), subdiv=2)
    cylinder(0.014, 0.18, (sc, sc, zw + 1.3), m["gold"], verts=6)
    ring(0.04, 0.008, (sc, sc, zw + 1.4), m["gold"], rot=(math.radians(90), 0, math.radians(-45)), segments=12)

    # The quarters: shop halls under rows of little domes.
    cells = []
    for qx0, qx1 in ((x0, sc - sw / 2), (sc + sw / 2, x1)):
        for qy0, qy1 in ((x0, sc - sw / 2), (sc + sw / 2, x1)):
            if qx0 > 0 and qy0 > 0:
                continue  # the bedesten stands there
            nx = max(1, round((qx1 - qx0) / 0.58))
            ny = max(1, round((qy1 - qy0) / 0.58))
            for i in range(nx):
                for j in range(ny):
                    cells.append((qx0 + (qx1 - qx0) * (i + 0.5) / nx, qy0 + (qy1 - qy0) * (j + 0.5) / ny, (qx1 - qx0) / nx))
    for cx, cy, size in cells:
        _small_dome(m, cx, cy, zw, size * 0.36)
    # The bedesten: a raised hall of treasures with big domes.
    bx0, bx1 = sc + sw / 2, x1
    bz = zw + 0.38
    bc = (bx0 + bx1) / 2
    box((bx1 - bx0, bx1 - bx0, bz - zw), (bc, bc, (zw + bz) / 2), m["gp_wall"])
    for wall in (Wall("-y", bx0), Wall("-x", bx0)):
        wall.box(bc, bz - 0.03, bx1 - bx0 + 0.04, 0.05, 0.04, m["cut_stone"])
        wall.box(bc, zw + 0.14, bx1 - bx0, 0.03, 0.01, m["gp_brick"], bevel=False)
        for u in (bx0 + (bx1 - bx0) * 0.25, bx0 + (bx1 - bx0) * 0.75):
            _window(m, wall, u, zw + 0.2, w=0.1, h=0.16, frame="cut_stone", arch=True, shutters=False, sill=None, mullion=False)
    half = (bx1 - bx0) / 2
    for i in (0, 1):
        for j in (0, 1):
            _small_dome(m, bx0 + half * (i + 0.5), bx0 + half * (j + 0.5), bz, half * 0.4, drum=0.08)
    _flag(m, bx1 - 0.25, bx1 - 0.25, bz, pole=0.75)

    # Outside: stalls, hanging rugs, spice sacks, a fountain and trees.
    _awning_stall(m, g, -0.85, -2.3, rot=0.0, w=0.6, goods=("apple", "lemon", "onion"), seed=1)
    _awning_stall(m, g, 1.65, -2.3, rot=0.0, w=0.6, goods=("grape", "fig", "pear"), stock="barrels", seed=2)
    _awning_stall(m, g, -2.3, 1.55, rot=-math.pi / 2, w=0.6, goods=("bread", "cheese", "apple"), seed=3)
    _awning_stall(m, g, -2.3, -0.6, rot=-math.pi / 2, w=0.6, goods=("lemon", "grape", "onion"), stock="barrels", seed=4)
    # Rugs hung out on frames.
    for k, (x, y, along) in enumerate(((0.75, -2.45, "x"), (-2.45, 0.85, "y"))):
        for d in (-0.13, 0.13):
            px, py = (x + d * 2.2, y) if along == "x" else (x, y + d * 2.2)
            cylinder(0.015, 0.6, (px, py, z0 + 0.3), m["timber"], verts=6)
        size = (0.56, 0.02, 0.44) if along == "x" else (0.02, 0.56, 0.44)
        box((size[0] + (0.04 if along == "x" else 0.01), size[1] + (0.01 if along == "x" else 0.04), 0.02), (x, y, z0 + 0.58), m["timber"])
        box(size, (x, y, z0 + 0.34), m["gp_rug"] if k == 0 else m["gp_rug_blue"])
        inner = (size[0] * 0.7 or 0.022, 0.024, size[2] * 0.6) if along == "x" else (0.024, size[1] * 0.7, size[2] * 0.6)
        box(inner, (x, y, z0 + 0.34), m["gp_rug_blue"] if k == 0 else m["gp_rug"])
        box(tuple(v * 0.5 if v > 0.03 else v + 0.002 for v in inner), (x, y, z0 + 0.34), m["yellow_flower"])
    # Open sacks of spice.
    for k, (x, y) in enumerate(((-0.25, -2.15), (-0.05, -2.2), (-2.15, -0.05), (-2.2, 0.15), (2.3, -2.15))):
        cylinder(0.075, 0.12, (x, y, z0 + 0.06), m["sack"], verts=12, radius_top=0.085)
        heap = sphere(0.075, (x, y, z0 + 0.12), m["gp_spice"] if k % 2 else m["gp_spice_red"], scale=(1, 1, 0.5), subdiv=2)
        lumpy(heap, strength=0.01, size=0.03, seed=k)
    for x, y in ((0.0, -2.55), (-2.55, 0.35)):
        _crate(m, x, y, s=0.14, rot=0.3, z=z0)
        _sack(m, x + 0.12, y + 0.05, z=z0, r=0.07)
    # The corner: a domed fountain kiosk and two plane trees.
    fx = fy = -2.2
    box((0.5, 0.5, 0.06), (fx, fy, z0 + 0.03), m["cut_stone"])
    cylinder(0.2, 0.3, (fx, fy, z0 + 0.21), m["marble"], verts=8)
    face = MeshBuilder("sebil")
    for k in range(8):
        a = math.tau * (k + 0.5) / 8
        if not (math.cos(a) < 0.3 or math.sin(a) < 0.3):
            continue
        f = _Face(fx + 0.2 * math.cos(a - math.pi / 8), fy + 0.2 * math.sin(a - math.pi / 8), fx + 0.2 * math.cos(a + math.pi / 8), fy + 0.2 * math.sin(a + math.pi / 8))
        f.prism(face, _pointed(f.length / 2, z0 + 0.1, 0.09, 0.18), 0.0, 0.006, m["window"])
    face.finish()
    cylinder(0.24, 0.03, (fx, fy, z0 + 0.37), m["marble"], verts=8)
    sphere(0.19, (fx, fy, z0 + 0.38), m["lead"], scale=(1, 1, 0.8), subdiv=3)
    cylinder(0.01, 0.1, (fx, fy, z0 + 0.6), m["gold"], verts=6)
    for k, (x, y) in enumerate(((-2.45, -1.45), (-1.45, -2.5))):
        cylinder(0.04, 0.4, (x, y, z0 + 0.2), m["bark"], verts=8)
        crown = sphere(0.28, (x, y, z0 + 0.6), m["leaf"], scale=(1, 1, 0.8), subdiv=3)
        lumpy(crown, strength=0.05, size=0.08, seed=k + 7)
    for k, (x, y) in enumerate(((2.65, 2.65), (2.65, -1.1), (-1.1, 2.65))):
        _cypress(m, x, y, h=0.75, seed=120 + k)


# name -> (builder, height of its top in tiles, (portrait look-at height,
# portrait size)). render_all.py registers these.
WONDERS = {
    "taj_mahal": (taj_mahal, 4.3, (1.9, 7.6)),
    "grand_bazaar": (grand_bazaar, 2.6, (1.0, 6.8)),
}
