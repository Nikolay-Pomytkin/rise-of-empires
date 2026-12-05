"""The Modern era's military buildings (about 1940 to today), one look for
every culture: a concrete barracks block, a motor pool, an armaments
plant, a concrete fortress and a naval yard, in concrete, steel and olive
drab. Team colour goes on flags, signs, barrier arms, painted stripes and
vehicle markings.

`render_all` registers each builder here under its building's name with
the era's key (`barracks_modern`); see `render_all.py`, "Eras". The
vehicles and guns standing about are generic, of no real make.
"""

import math
import random

import models as mdl
import modern
from kit import MeshBuilder, Wall, box, cylinder, paint, ring, sphere, tint
from models import _root, rod, stretch

# Heights of the looks that stand taller than the plain ones (`render_all`).
TOPS = {}
# Portrait framing where the look differs: look-at target and framed size.
PORTRAIT_FRAMING = {
    "barracks": ((-0.1, 0.2, 0.65), 3.6),
    "stable": ((-0.05, 0.1, 0.45), 3.6),
    "siege_factory": ((0.0, 0.1, 0.75), 3.9),
    "castle": ((0.1, 0.1, 1.3), 5.4),
}


def _mil(m):
    """The era palette plus this module's own materials."""
    m.update(
        {
            "olive": paint("modmil_olive", (0.22, 0.24, 0.14), (0.15, 0.16, 0.09), scale=6, roughness=0.65),
            "olive_canvas": paint("modmil_olive_canvas", (0.3, 0.3, 0.2), (0.21, 0.21, 0.13), scale=12),
            "track": paint("modmil_track", (0.2, 0.19, 0.18), (0.12, 0.11, 0.1), scale=10, roughness=0.6, metallic=0.3),
            "sandbag": paint("modmil_sandbag", (0.62, 0.55, 0.4), (0.45, 0.39, 0.27), scale=16),
            "white": paint("modmil_white", (0.9, 0.9, 0.87), (0.78, 0.78, 0.75), scale=8, roughness=0.6),
            "yellow": paint("modmil_yellow", (0.86, 0.66, 0.13), (0.68, 0.48, 0.07), scale=6, roughness=0.5),
            "cladding": paint("modmil_cladding", (0.34, 0.4, 0.35), (0.25, 0.3, 0.26), scale=5, roughness=0.5, metallic=0.3),
            "roofing": paint("modmil_roofing", (0.27, 0.28, 0.29), (0.19, 0.2, 0.21), scale=6, roughness=0.6, metallic=0.2),
            "apron": paint("modmil_apron", (0.37, 0.365, 0.35), (0.28, 0.275, 0.26), scale=8),
            "tarmac": paint("modmil_tarmac", (0.11, 0.11, 0.115), (0.07, 0.07, 0.075), scale=9),
            "bunker": paint("modmil_bunker", (0.3, 0.31, 0.29), (0.22, 0.23, 0.21), scale=5),
            "buff": paint("modmil_buff", (0.6, 0.5, 0.36), (0.48, 0.39, 0.27), scale=6),
            "door_steel": paint("modmil_door_steel", (0.64, 0.65, 0.64), (0.5, 0.51, 0.5), scale=5, roughness=0.45, metallic=0.4),
            "block": paint("modmil_block", (0.68, 0.67, 0.64), (0.54, 0.53, 0.5), scale=9),
            "interior": paint("modmil_interior", (0.08, 0.08, 0.09), (0.05, 0.05, 0.06)),
            "hull_grey": paint("modmil_hull_grey", (0.52, 0.55, 0.58), (0.39, 0.42, 0.45), scale=4, roughness=0.55, metallic=0.25),
            "antifoul": paint("modmil_antifoul", (0.52, 0.17, 0.12), (0.36, 0.1, 0.07), scale=6),
            "boot_top": paint("modmil_boot_top", (0.12, 0.12, 0.13), (0.07, 0.07, 0.08), scale=6),
            "deck_grey": paint("modmil_deck_grey", (0.36, 0.38, 0.4), (0.27, 0.29, 0.3), scale=6),
            "radome": paint("modmil_radome", (0.93, 0.93, 0.91), (0.8, 0.8, 0.78), scale=4, roughness=0.5),
            "brass": paint("modmil_brass", (0.82, 0.64, 0.32), (0.6, 0.44, 0.18), roughness=0.35, metallic=0.7),
            "cont_red": paint("modmil_cont_red", (0.54, 0.21, 0.14), (0.38, 0.13, 0.09), scale=5, roughness=0.6),
            "cont_blue": paint("modmil_cont_blue", (0.18, 0.31, 0.47), (0.11, 0.2, 0.32), scale=5, roughness=0.6),
            "cont_green": paint("modmil_cont_green", (0.25, 0.41, 0.32), (0.16, 0.28, 0.21), scale=5, roughness=0.6),
            "cont_grey": paint("modmil_cont_grey", (0.66, 0.67, 0.66), (0.52, 0.53, 0.52), scale=5, roughness=0.6),
            "fuel_red": paint("modmil_fuel_red", (0.62, 0.16, 0.12), (0.44, 0.09, 0.07), scale=6, roughness=0.5),
            "tarmac_line": paint("modmil_tarmac_line", (0.86, 0.86, 0.82), (0.7, 0.7, 0.66), scale=20, roughness=0.8),
        }
    )
    return m


# Small pieces ----------------------------------------------------------------

# The top of a paved surface laid over the ground pad (which is 0.012 thick).
GROUND = 0.018


def _slab(x0, x1, y0, y1, z0, z1, mat, bevel=True, parent=None):
    """A box between two corners."""
    return box((x1 - x0, y1 - y0, z1 - z0), ((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2), mat, bevel=bevel, parent=parent)


def _seg(mb, a, b, z, w, h, mat):
    """A bar `w` wide and `h` tall from (x, y) `a` to `b`, centred at `z`."""
    (ax, ay), (bx, by) = a, b
    length = math.hypot(bx - ax, by - ay)
    mb.box(((ax + bx) / 2, (ay + by) / 2, z), (length, w, h), mat, rot=(0, 0, math.atan2(by - ay, bx - ax)))


def _ribs(mb, wall, u0, u1, z0, z1, mat, pitch=0.035, w=0.012, d=0.008, out=0.0):
    """Corrugations: vertical ribs along a wall face."""
    n = max(1, int((u1 - u0) / pitch))
    for k in range(n + 1):
        wall.mbox(mb, u0 + (u1 - u0) * k / n, (z0 + z1) / 2, w, z1 - z0, d, mat, out=out)


def _wheel(m, x, y, z, r, w, parent=None, hub=None):
    """A tyre on a steel hub, turning about Y."""
    rot = (math.pi / 2, 0, 0)
    cylinder(r, w, (x, y, z), m["rubber"], verts=18, rot=rot, parent=parent)
    cylinder(r * 0.56, w + 0.008, (x, y, z), hub or m["olive"], verts=10, rot=rot, parent=parent)
    cylinder(r * 0.2, w + 0.016, (x, y, z), m["iron"], verts=8, rot=rot, parent=parent)


def _pillow(mb, c, length, width, height, ang, mat):
    """A filled sandbag lying along `ang`: a soft pillow, flat underneath."""
    ca, sa = math.cos(ang), math.sin(ang)
    rings = []
    for f, s in ((-0.5, 0.5), (-0.42, 0.86), (-0.22, 1.0), (0.22, 1.0), (0.42, 0.86), (0.5, 0.5)):
        pts = []
        for i in range(8):
            a = 2 * math.pi * i / 8
            ly = math.cos(a) * width / 2 * s
            lz = math.sin(a) * height / 2 * s
            if lz < 0:
                lz *= 0.6
            lx = f * length
            pts.append((c[0] + lx * ca - ly * sa, c[1] + lx * sa + ly * ca, c[2] + lz))
        rings.append(pts)
    mb.loft(rings, mat, smooth=True)


def sandbags(m, pts, rows=3, z0=0.0, thick=2, seed=0, closed=False):
    """A wall of sandbags along the polyline `pts`, `rows` high, laid in
    bond and `thick` bags deep."""
    rng = random.Random(seed)
    mb = MeshBuilder("sandbags")
    shades = [m["sandbag"], tint(m["sandbag"], 0.9), tint(m["sandbag"], 1.08), tint(m["sandbag"], 0.95, warm=0.05)]
    L, W, H = 0.1, 0.055, 0.036
    legs = list(zip(pts, pts[1:] + (pts[:1] if closed else [])))
    for (ax, ay), (bx, by) in legs:
        length = math.hypot(bx - ax, by - ay)
        ang = math.atan2(by - ay, bx - ax)
        nx, ny = -math.sin(ang), math.cos(ang)
        n = max(1, int(round(length / (L * 0.92))))
        for r in range(rows):
            off = 0.5 * (r % 2)
            for k in range(n):
                t = (k + 0.5 + off) / n
                if t > 1.0:
                    continue
                for j in range(thick):
                    dj = (j - (thick - 1) / 2) * W * 0.95
                    cx = ax + (bx - ax) * t + nx * dj + rng.uniform(-0.006, 0.006)
                    cy = ay + (by - ay) * t + ny * dj + rng.uniform(-0.006, 0.006)
                    cz = z0 + H * 0.4 + r * H * 0.82
                    _pillow(mb, (cx, cy, cz), L * rng.uniform(0.92, 1.02), W, H, ang + rng.uniform(-0.1, 0.1), rng.choice(shades))
    return mb.finish()


def sandbag_ring(m, x, y, r, rows=3, z0=0.0, gap=None, seed=0):
    """A ring of sandbags round a gun pit, open over the arc `gap` (a, b)
    in radians if given."""
    n = max(6, int(2 * math.pi * r / 0.09))
    pts = []
    for k in range(n + 1):
        a = 2 * math.pi * k / n
        if gap and gap[0] < a < gap[1]:
            if len(pts) > 1:
                sandbags(m, pts, rows=rows, z0=z0, seed=seed + k)
            pts = []
            continue
        pts.append((x + r * math.cos(a), y + r * math.sin(a)))
    if len(pts) > 1:
        sandbags(m, pts, rows=rows, z0=z0, seed=seed)


def jersey(mb, m, x, y, rot=0.0, length=0.3):
    """A precast concrete road barrier."""
    prof = [(-0.045, 0.0), (0.045, 0.0), (0.042, 0.018), (0.017, 0.045), (0.013, 0.09), (-0.013, 0.09), (-0.017, 0.045), (-0.042, 0.018)]
    ca, sa = math.cos(rot), math.sin(rot)
    rings = []
    for lx in (-length / 2, length / 2):
        rings.append([(x + lx * ca - ly * sa, y + lx * sa + ly * ca, z) for ly, z in prof])
    mb.loft(rings, m["concrete"])


def drum(m, x, y, z=0.0, mat=None, lying=False, rot=0.0):
    """A steel oil drum with two rolling hoops and a bung in the lid."""
    mat = mat or m["olive"]
    r, h = 0.045, 0.13
    root = _root(x, y, z, rot)
    if lying:
        root.rotation_euler = (0.0, math.radians(90), rot)
        root.location.z = z + r
    zb = -h / 2 if lying else 0.0
    cylinder(r, h, (0, 0, zb + h / 2), mat, verts=16, parent=root)
    for f in (0.33, 0.67):
        ring(r + 0.001, 0.0045, (0, 0, zb + h * f), mat, segments=16, parent=root)
    ring(r - 0.002, 0.004, (0, 0, zb + h - 0.002), tint(mat, 0.85), segments=16, parent=root)
    cylinder(0.008, 0.008, (0.022, 0.0, zb + h + 0.002), m["iron"], verts=6, parent=root)
    return root


def drums(m, x, y, mats, seed=0, pallet=True):
    """Drums standing in twos on a pallet."""
    rng = random.Random(seed)
    z = 0.0
    if pallet:
        _pallet(m, x, y, rot=rng.uniform(-0.1, 0.1))
        z = 0.035
    for k, (dx, dy) in enumerate(((-0.05, -0.05), (0.05, -0.05), (-0.05, 0.05), (0.05, 0.05))):
        if k < len(mats):
            drum(m, x + dx, y + dy, z, mats[k], rot=rng.uniform(0, 3))


def _pallet(m, x, y, z=0.0, rot=0.0, w=0.2, d=0.2):
    root = _root(x, y, z, rot)
    wood = tint(m["wood"], 1.15)
    for k in range(5):
        box((w, d / 5 - 0.008, 0.008), (0, -d / 2 + d / 5 * (k + 0.5), 0.031), wood, parent=root, bevel=False)
    for dx in (-w / 2 + 0.012, 0.0, w / 2 - 0.012):
        box((0.024, d, 0.027), (dx, 0, 0.0135), wood, parent=root, bevel=False)
    return root


def ammo_crate(m, x, y, z=0.0, rot=0.0, parent=None, length=0.16, width=0.09, height=0.07):
    """An olive ammunition box with rope handles, a lid seam and a yellow
    stencilled band."""
    root = _root(x, y, z, rot)
    if parent is not None:
        root.parent = parent
    o = m["olive"]
    box((length, width, height), (0, 0, height / 2), o, parent=root)
    box((length + 0.004, width + 0.004, 0.008), (0, 0, height - 0.014), tint(o, 0.8), parent=root, bevel=False)
    box((0.04, width + 0.003, 0.012), (length * 0.22, 0, height * 0.45), m["yellow"], parent=root, bevel=False)
    for s in (-1, 1):
        box((0.006, width * 0.45, 0.01), (s * (length / 2 + 0.004), 0, height * 0.62), m["rope"], parent=root, bevel=False)
    return root


def crate_stack(m, x, y, rot=0.0, layout=((0, 0, 0), (0, 1, 0), (0, 0, 1)), seed=0):
    """Ammunition boxes stacked on a pallet; `layout` gives (column, row,
    level) of each box."""
    rng = random.Random(seed)
    root = _pallet(m, x, y, rot=rot, w=0.34, d=0.22)
    for col, row, lvl in layout:
        ammo_crate(m, -0.08 + col * 0.17, -0.05 + row * 0.1, 0.035 + lvl * 0.072, rng.uniform(-0.04, 0.04), parent=root)
    return root


def light_mast(m, x, y, h=1.3, turn=0.0, lamps=3):
    """A floodlight mast: a steel pole with a bar of lamps at the top."""
    cylinder(0.04, 0.05, (x, y, 0.025), m["concrete"], verts=10)
    cylinder(0.018, h, (x, y, h / 2), m["steel"], verts=8, radius_top=0.011)
    head = _root(x, y, h, turn)
    box((0.03 + 0.07 * lamps, 0.016, 0.016), (0, 0, 0), m["steel"], parent=head, bevel=False)
    for k in range(lamps):
        dx = (k - (lamps - 1) / 2) * 0.07
        lamp = _root(dx, 0.0, -0.005, 0.0)
        lamp.parent = head
        lamp.rotation_euler = (-0.55, 0, 0)
        box((0.05, 0.03, 0.04), (0, -0.02, 0), m["steel"], parent=lamp)
        box((0.042, 0.004, 0.032), (0, -0.036, 0), m["lamp"], parent=lamp, bevel=False)
    return head


def barrier_arm(m, x, y, rot=0.0, length=0.62, lift=0.0):
    """A boom gate: a steel housing and a striped arm in the team colour
    and white, resting on a fork post at its far end."""
    root = _root(x, y, 0.0, rot)
    _slab(-0.04, 0.04, -0.04, 0.04, 0.0, 0.16, m["steel"], parent=root)
    box((0.09, 0.09, 0.012), (0, 0, 0.165), m["iron"], parent=root)
    pivot = _root(0.0, 0.0, 0.135, 0.0)
    pivot.parent = root
    pivot.rotation_euler = (0, -lift, 0)
    mb = MeshBuilder("boom")
    n = 8
    seg = length / n
    for k in range(n):
        mb.box((0.03 + seg * (k + 0.5), 0.05, 0.0), (seg - 0.002, 0.022, 0.024), m["team"] if k % 2 == 0 else m["white"])
    mb.box((-0.06, 0.05, 0.0), (0.08, 0.035, 0.04), m["iron"])
    mb.finish(parent=pivot)
    if lift < 0.1:
        post = _root(length + 0.03, 0.05, 0.0, 0.0)
        post.parent = root
        box((0.02, 0.02, 0.12), (0, 0, 0.06), m["white"], parent=post)
        for s in (-1, 1):
            box((0.01, 0.008, 0.035), (0, s * 0.017, 0.13), m["white"], parent=post, bevel=False)
    return root


def guard_booth(m, x, y, rot=0.0, door="+y"):
    """A glazed guard booth on a concrete step, its roof slab trimmed in the
    team colour, a lamp over the door."""
    root = _root(x, y, 0.0, rot)
    w, d, h = 0.28, 0.24, 0.34
    box((w + 0.05, d + 0.05, 0.03), (0, 0, 0.015), m["concrete"], parent=root)
    box((w, d, 0.13), (0, 0, 0.095), m["render"], parent=root)
    box((w - 0.012, d - 0.012, h - 0.16), (0, 0, (0.16 + h) / 2), m["curtain"], parent=root)
    box((w * 0.5, 0.006, h - 0.19), (0.04, -d / 2 + 0.004, (0.165 + h) / 2 - 0.01), m["lit"], parent=root, bevel=False)
    for dx in (-1, 1):
        for dy in (-1, 1):
            box((0.018, 0.018, h - 0.16), (dx * (w / 2 - 0.006), dy * (d / 2 - 0.006), (0.16 + h) / 2), m["mullion"], parent=root, bevel=False)
    box((0.012, d + 0.004, h - 0.16), (0, 0, (0.16 + h) / 2), m["mullion"], parent=root, bevel=False)
    box((w + 0.004, 0.012, h - 0.16), (0, 0, (0.16 + h) / 2), m["mullion"], parent=root, bevel=False)
    box((w + 0.006, d + 0.006, 0.014), (0, 0, 0.165), m["mullion"], parent=root, bevel=False)
    box((w + 0.09, d + 0.09, 0.03), (0, 0, h + 0.026), m["concrete"], parent=root)
    box((w + 0.094, d + 0.094, 0.016), (0, 0, h + 0.02), m["team"], parent=root, bevel=False)
    sx = 1 if door[0] == "+" else -1
    if door[1] == "y":
        box((0.1, 0.008, h - 0.04), (-0.06, sx * (d / 2 + 0.002), (h - 0.04) / 2 + 0.02), m["door_steel"], parent=root, bevel=False)
        box((0.05, 0.03, 0.02), (-0.06, sx * (d / 2 + 0.03), h - 0.01), m["lamp"], parent=root, bevel=False)
    else:
        box((0.008, 0.1, h - 0.04), (sx * (w / 2 + 0.002), -0.04, (h - 0.04) / 2 + 0.02), m["door_steel"], parent=root, bevel=False)
        box((0.03, 0.05, 0.02), (sx * (w / 2 + 0.03), -0.04, h - 0.01), m["lamp"], parent=root, bevel=False)
    cylinder(0.006, 0.18, (w / 2 - 0.03, d / 2 - 0.03, h + 0.13), m["steel"], verts=5, parent=root)
    return root


def _line(mb, m, a, b, w=0.018):
    """A painted line on the ground."""
    _seg(mb, a, b, GROUND + 0.0015, w, 0.003, m["tarmac_line"])


def _ladder(mb, m, a, z0, z1, axis="x", w=0.08, mat=None):
    """A steel ladder standing at (x, y) `a`, its rungs across `axis`."""
    mat = mat or m["steel"]
    x, y = a
    for s in (-1, 1):
        dx, dy = (s * w / 2, 0) if axis == "x" else (0, s * w / 2)
        mb.box((x + dx, y + dy, (z0 + z1) / 2), (0.01, 0.01, z1 - z0), mat)
    k = z0 + 0.05
    while k < z1:
        mb.box((x, y, k), (w, 0.006, 0.006) if axis == "x" else (0.006, w, 0.006), mat)
        k += 0.05


def _railing(mb, m, pts, z, h=0.09, post=0.12, mat=None):
    """A steel handrail along `pts` at deck height `z`, with posts."""
    mat = mat or m["steel"]
    for (ax, ay), (bx, by) in zip(pts, pts[1:]):
        length = math.hypot(bx - ax, by - ay)
        n = max(1, int(round(length / post)))
        for k in range(n + 1):
            t = k / n
            mb.box((ax + (bx - ax) * t, ay + (by - ay) * t, z + h / 2), (0.008, 0.008, h), mat)
        for zz in (z + h, z + h * 0.5):
            _seg(mb, (ax, ay), (bx, by), zz, 0.008, 0.008, mat)


def fence(mb, m, pts, h=0.3, pitch=0.24):
    """A wire fence on steel posts along `pts`, with barbed wire on arms
    leaning out to the right of the run at the top."""
    for (ax, ay), (bx, by) in zip(pts, pts[1:]):
        length = math.hypot(bx - ax, by - ay)
        ang = math.atan2(by - ay, bx - ax)
        ox, oy = math.sin(ang), -math.cos(ang)
        n = max(1, int(round(length / pitch)))
        for k in range(n + 1):
            t = k / n
            px, py = ax + (bx - ax) * t, ay + (by - ay) * t
            mb.box((px, py, h / 2), (0.014, 0.014, h), m["steel"])
            mb.box((px, py, 0.012), (0.04, 0.04, 0.024), m["concrete"])
            mb.tube([(px, py, h - 0.01), (px + ox * 0.05, py + oy * 0.05, h + 0.05)], 0.004, m["steel"], sides=4)
        for z in (0.06, 0.13, 0.2, h - 0.02):
            _seg(mb, (ax, ay), (bx, by), z, 0.004, 0.004, m["steel"])
        for f in (0.02, 0.04):
            _seg(mb, (ax + ox * f, ay + oy * f), (bx + ox * f, by + oy * f), h + f * 0.95, 0.005, 0.005, m["iron"])


def roller_door(m, mb, wall, u, w, h, z0=0.0, shut=1.0):
    """A roller shutter door in a wall: the dark opening, the slatted
    curtain down to `shut` of the way, its guides and the roll box."""
    wall.box(u, z0 + h / 2, w, h, 0.02, m["interior"], out=-0.016, bevel=False)
    dh = h * shut
    if dh > 0.01:
        wall.box(u, z0 + h - dh / 2, w, dh, 0.012, m["door_steel"], out=-0.008, bevel=False)
        k = 0.02
        while k < dh - 0.01:
            wall.mbox(mb, u, z0 + h - k, w, 0.005, 0.004, tint(m["door_steel"], 0.78), out=0.004)
            k += 0.028
        wall.box(u, z0 + h - dh + 0.012, w, 0.022, 0.018, m["iron"], out=-0.004, bevel=False)
    for s in (-1, 1):
        wall.box(u + s * (w / 2 + 0.012), z0 + h / 2, 0.024, h, 0.03, m["steel"])
    wall.box(u, z0 + h + 0.04, w + 0.07, 0.08, 0.06, m["cladding"])


def _bay_bollard(m, x, y, h=0.14):
    """A yellow steel post guarding a door jamb."""
    cylinder(0.022, h, (x, y, h / 2), m["yellow"], verts=10)
    for z in (h * 0.45, h * 0.8):
        ring(0.023, 0.005, (x, y, z), m["boot_top"], segments=10)


def _gas_bottles(m, x, y, n=4, seed=0):
    """Gas cylinders chained in a row against a rack."""
    rng = random.Random(seed)
    for k in range(n):
        mat = m["cont_green"] if k % 3 else m["fuel_red"]
        bx = x + k * 0.05
        cylinder(0.02, 0.15, (bx, y + rng.uniform(-0.004, 0.004), 0.075), mat, verts=10)
        sphere(0.02, (bx, y, 0.15), mat, scale=(1, 1, 0.6), subdiv=1)
        cylinder(0.008, 0.03, (bx, y, 0.17), m["brass"], verts=6)
    box((n * 0.05 + 0.02, 0.01, 0.02), (x + (n - 1) * 0.025, y + 0.028, 0.11), m["steel"])
    for s in (0, 1):
        box((0.012, 0.012, 0.16), (x - 0.03 + s * (n * 0.05 + 0.01), y + 0.03, 0.08), m["steel"])


def _tyres(m, x, y, n=4, r=0.045):
    """Spare tyres stacked flat."""
    for k in range(n):
        ring(r - 0.012, 0.014, (x + 0.004 * (k % 2), y, 0.014 + k * 0.026), m["rubber"], segments=16)


# Vehicles and guns -------------------------------------------------------------


def jeep(m, x, y, rot=0.0, z=0.0):
    """A light utility vehicle, nose toward +X: an open cab behind a
    windscreen, a canvas tilt over the back, a spare wheel and a jerrycan,
    a whip aerial and team markings on the doors and bonnet."""
    root = _root(x, y, z, rot)
    o = m["olive"]
    box((0.34, 0.11, 0.03), (0.0, 0, 0.055), m["iron"], parent=root)
    box((0.22, 0.15, 0.075), (-0.06, 0, 0.1), o, parent=root)
    box((0.13, 0.13, 0.06), (0.115, 0, 0.105), o, parent=root)
    box((0.012, 0.11, 0.055), (0.184, 0, 0.1), m["iron"], parent=root)
    for k in range(5):
        box((0.004, 0.006, 0.045), (0.191, -0.04 + 0.02 * k, 0.1), o, parent=root, bevel=False)
    box((0.05, 0.05, 0.004), (0.115, 0, 0.136), m["team"], parent=root, bevel=False)
    for s in (-1, 1):
        for wx in (0.115, -0.115):
            box((0.11, 0.042, 0.008), (wx + 0.005, s * 0.086, 0.104 if wx < 0 else 0.128), o, parent=root, bevel=False)
            _wheel(m, wx, s * 0.09, 0.042, 0.042, 0.034, parent=root)
        cylinder(0.012, 0.008, (0.189, s * 0.05, 0.113), m["lamp"], verts=10, rot=(0, math.pi / 2, 0), parent=root)
        box((0.055, 0.004, 0.035), (-0.03, s * 0.0765, 0.1), m["team"], parent=root, bevel=False)
        box((0.05, 0.05, 0.016), (0.0, s * 0.04, 0.145), m["olive_canvas"], parent=root)
        box((0.014, 0.05, 0.05), (-0.026, s * 0.04, 0.168), m["olive_canvas"], parent=root)
        box((0.01, 0.01, 0.075), (0.048, s * 0.073, 0.172), o, rot=(0, -0.25, 0), parent=root, bevel=False)
    box((0.006, 0.14, 0.064), (0.05, 0, 0.172), m["curtain"], rot=(0, -0.25, 0), parent=root, bevel=False)
    box((0.012, 0.156, 0.01), (0.04, 0, 0.21), o, rot=(0, -0.25, 0), parent=root, bevel=False)
    ring(0.018, 0.003, (0.03, 0.04, 0.17), m["rubber"], rot=(0, 1.1, 0), segments=12, parent=root)
    box((0.12, 0.156, 0.08), (-0.11, 0, 0.178), m["olive_canvas"], parent=root)
    for dx in (-0.16, -0.06):
        box((0.008, 0.16, 0.084), (dx, 0, 0.178), tint(m["olive_canvas"], 0.85), parent=root, bevel=False)
    cylinder(0.04, 0.03, (-0.188, -0.03, 0.12), m["rubber"], verts=16, rot=(0, math.pi / 2, 0), parent=root)
    cylinder(0.022, 0.034, (-0.188, -0.03, 0.12), o, verts=10, rot=(0, math.pi / 2, 0), parent=root)
    box((0.022, 0.04, 0.055), (-0.185, 0.055, 0.115), o, parent=root)
    cylinder(0.0025, 0.32, (-0.165, -0.075, 0.27), m["iron"], verts=4, rot=(0.12, -0.08, 0), parent=root)
    return root


def tank(m, x, y, rot=0.0, turret=0.0):
    """A main battle tank, nose toward +X: tracks over road wheels under
    fenders and stowage bins, a hull with a sloped glacis, and a faceted
    turret with a long gun, a cupola and a team band round it."""
    root = _root(x, y, 0.0, rot)
    o = m["olive"]
    mb = MeshBuilder("tank")
    for s in (-1, 1):
        yy = s * 0.125
        prof = []
        for i in range(10):
            a = -math.pi / 2 + math.pi * i / 9
            prof.append((0.27 + 0.05 * math.cos(a), 0.058 + 0.05 * math.sin(a)))
        for i in range(10):
            a = math.pi / 2 + math.pi * i / 9
            prof.append((-0.26 + 0.05 * math.cos(a), 0.058 + 0.05 * math.sin(a)))
        mb.loft([[(px, yy - 0.042, pz) for px, pz in prof], [(px, yy + 0.042, pz) for px, pz in prof]], m["track"])
        for k in range(36):
            mb.box((-0.26 + 0.53 * k / 35, yy, 0.109), (0.007, 0.086, 0.005), m["track"])
        mb.box((0.02, yy + s * 0.003, 0.118), (0.62, 0.094, 0.012), o)
        for xb in (-0.18, 0.06):
            mb.box((xb, yy + s * 0.02, 0.144), (0.13, 0.065, 0.04), o)
        for k in range(5):
            cylinder(0.038, 0.016, (-0.2 + 0.1 * k, yy + s * 0.04, 0.045), o, verts=14, rot=(math.pi / 2, 0, 0), parent=root)
            cylinder(0.014, 0.02, (-0.2 + 0.1 * k, yy + s * 0.04, 0.045), m["iron"], verts=8, rot=(math.pi / 2, 0, 0), parent=root)
        for xe in (-0.26, 0.27):
            cylinder(0.034, 0.016, (xe, yy + s * 0.04, 0.062), m["iron"], verts=12, rot=(math.pi / 2, 0, 0), parent=root)
    mb.box((0.0, 0, 0.08), (0.5, 0.17, 0.06), o)
    b = [(-0.29, -0.12, 0.105), (0.31, -0.12, 0.105), (0.31, 0.12, 0.105), (-0.29, 0.12, 0.105)]
    t = [(-0.285, -0.115, 0.165), (0.14, -0.115, 0.165), (0.14, 0.115, 0.165), (-0.285, 0.115, 0.165)]
    mb.hexa(b + t, o)
    b = [(0.2, -0.1, 0.05), (0.27, -0.1, 0.05), (0.27, 0.1, 0.05), (0.2, 0.1, 0.05)]
    t = [(0.2, -0.12, 0.106), (0.31, -0.12, 0.106), (0.31, 0.12, 0.106), (0.2, 0.12, 0.106)]
    mb.hexa(b + t, o)
    for k in range(6):
        mb.box((-0.25 + 0.022 * k, 0, 0.167), (0.012, 0.2, 0.006), m["iron"])
    for s in (-1, 1):
        mb.box((0.3, s * 0.12, 0.11), (0.012, 0.03, 0.018), m["lamp"])
        mb.box((-0.292, s * 0.07, 0.12), (0.016, 0.05, 0.02), m["iron"])
    mb.finish(parent=root)
    tr = _root(-0.03, 0.0, 0.165, turret)
    tr.parent = root
    tm = MeshBuilder("turret")
    poly = [(0.17, 0.0), (0.115, 0.13), (-0.1, 0.145), (-0.19, 0.095), (-0.19, -0.095), (-0.1, -0.145), (0.115, -0.13)]
    tm.loft([_facet_ring(poly, 0.0, 0.085, 0.84, -0.012, 0.0), _facet_ring(poly, 0.085, 0.085, 0.84, -0.012, 0.0)], o)
    tm.loft([_facet_ring(poly, 0.02, 0.085, 0.84, -0.012, 0.004), _facet_ring(poly, 0.048, 0.085, 0.84, -0.012, 0.004)], m["team"])
    tm.box((-0.22, 0, 0.04), (0.05, 0.22, 0.05), m["iron"])
    tm.box((0.17, 0, 0.042), (0.05, 0.11, 0.06), o)
    tm.tube([(0.18, 0, 0.045), (0.6, 0, 0.047)], 0.015, o, sides=10, radius_end=0.013)
    tm.tube([(0.36, 0, 0.046), (0.42, 0, 0.0465)], 0.022, o, sides=10)
    tm.tube([(0.58, 0, 0.047), (0.615, 0, 0.047)], 0.018, m["iron"], sides=8)
    tm.finish(parent=tr)
    cylinder(0.038, 0.03, (-0.07, 0.055, 0.098), o, verts=12, parent=tr)
    cylinder(0.033, 0.008, (-0.07, 0.055, 0.116), tint(o, 0.85), verts=12, parent=tr)
    box((0.07, 0.008, 0.008), (-0.03, 0.055, 0.13), m["iron"], parent=tr, bevel=False)
    box((0.045, 0.032, 0.028), (0.0, -0.065, 0.095), o, parent=tr)
    cylinder(0.0025, 0.36, (-0.15, -0.07, 0.25), m["iron"], verts=4, parent=tr)
    return root


def _facet_ring(poly, z, height, taper, shift, grow, z0=0.0):
    """A ring round a faceted turret whose outline `poly` shrinks by
    `taper` and moves by `shift` over `height`: at `z` up it, pushed out
    by `grow`."""
    f = z / height
    k = 1.0 - (1.0 - taper) * f
    out = []
    for px, py in poly:
        r = math.hypot(px, py) or 1.0
        out.append((px * k + shift * f + px / r * grow, py * k + py / r * grow, z0 + z))
    return out


def armoured_car(m, x, y, rot=0.0):
    """A six-wheeled armoured car, nose toward +X: an angular hull over
    big tyres, a trim vane on the bow, a small turret with a cannon."""
    root = _root(x, y, 0.0, rot)
    o = m["olive"]
    for xk in (-0.16, 0.0, 0.16):
        for s in (-1, 1):
            _wheel(m, xk, s * 0.1, 0.048, 0.048, 0.04, parent=root)
    mb = MeshBuilder("armoured_car")
    b = [(-0.25, -0.07, 0.05), (0.22, -0.07, 0.05), (0.22, 0.07, 0.05), (-0.25, 0.07, 0.05)]
    t = [(-0.27, -0.118, 0.115), (0.29, -0.118, 0.115), (0.29, 0.118, 0.115), (-0.27, 0.118, 0.115)]
    mb.hexa(b + t, o)
    b = t
    t = [(-0.25, -0.088, 0.185), (0.12, -0.088, 0.185), (0.12, 0.088, 0.185), (-0.25, 0.088, 0.185)]
    mb.hexa(b + t, o)
    mb.box((0.27, 0, 0.13), (0.012, 0.2, 0.05), o, rot=(0, -0.7, 0))
    for s in (-1, 1):
        for xk in (-0.16, 0.0, 0.16):
            mb.box((xk, s * 0.118, 0.113), (0.11, 0.05, 0.008), o)
        mb.box((0.0, s * 0.11, 0.15), (0.06, 0.006, 0.035), m["team"], rot=(s * 0.4, 0, 0))
        mb.box((0.27, s * 0.08, 0.118), (0.012, 0.025, 0.016), m["lamp"])
        mb.box((-0.1, s * 0.095, 0.16), (0.06, 0.05, 0.035), tint(o, 0.9), rot=(s * 0.4, 0, 0))
        mb.box((0.1, s * 0.05, 0.19), (0.02, 0.02, 0.012), m["curtain"])
    mb.finish(parent=root)
    tr = _root(-0.05, 0.0, 0.185, 0.25)
    tr.parent = root
    tm = MeshBuilder("ac_turret")
    poly = [(0.09, 0.0), (0.06, 0.07), (-0.06, 0.075), (-0.09, 0.04), (-0.09, -0.04), (-0.06, -0.075), (0.06, -0.07)]
    tm.loft([[(px, py, 0.0) for px, py in poly], [(px * 0.82, py * 0.82, 0.05) for px, py in poly]], o)
    tm.tube([(0.08, 0, 0.026), (0.28, 0, 0.028)], 0.009, o, sides=8)
    tm.tube([(0.26, 0, 0.028), (0.29, 0, 0.028)], 0.012, m["iron"], sides=8)
    tm.box((0.08, 0, 0.026), (0.03, 0.05, 0.035), o)
    tm.finish(parent=tr)
    cylinder(0.022, 0.01, (-0.03, 0.025, 0.055), tint(o, 0.85), verts=10, parent=tr)
    cylinder(0.0025, 0.3, (-0.2, 0.06, 0.33), m["iron"], verts=4, parent=root)
    return root


def field_gun(m, x, y, rot=0.0, elevation=8.0):
    """A towed field gun, muzzle toward +X: two wheels on an axle, a gun
    shield trimmed in the team colour, a long barrel with a muzzle brake
    on a cradle, and split trails with spades dug in behind."""
    root = _root(x, y, 0.0, rot)
    o = m["olive"]
    for s in (-1, 1):
        _wheel(m, 0.0, s * 0.135, 0.068, 0.068, 0.04, parent=root)
    cylinder(0.012, 0.25, (0, 0, 0.068), m["iron"], rot=(math.pi / 2, 0, 0), parent=root)
    mb = MeshBuilder("gun_carriage")
    mb.box((0.0, 0, 0.1), (0.12, 0.12, 0.05), o)
    for s in (-1, 1):
        mb.tube([(-0.03, s * 0.045, 0.09), (-0.52, s * 0.18, 0.025)], 0.018, o, sides=4)
        mb.box((-0.53, s * 0.184, 0.025), (0.015, 0.075, 0.06), o, rot=(0, 0.45, s * 0.35))
        mb.box((-0.46, s * 0.164, 0.05), (0.04, 0.012, 0.012), m["iron"], rot=(0, 0, s * 0.27))
    mb.box((0.05, 0, 0.175), (0.012, 0.31, 0.17), o, rot=(0, -0.22, 0))
    mb.box((0.031, 0, 0.255), (0.018, 0.314, 0.024), m["team"], rot=(0, -0.22, 0))
    for s in (-1, 1):
        mb.box((0.03, s * 0.17, 0.16), (0.012, 0.07, 0.13), o, rot=(0, -0.22, s * 0.55))
    mb.box((0.06, -0.06, 0.2), (0.016, 0.03, 0.03), m["interior"], rot=(0, -0.22, 0))
    el = math.radians(elevation)
    p0 = (-0.12, 0.0, 0.165)
    p1 = (-0.12 + 0.6 * math.cos(el), 0.0, 0.165 + 0.6 * math.sin(el))
    mb.tube([p0, p1], 0.0145, o, sides=10, radius_end=0.012)
    q1 = (-0.06 + 0.26 * math.cos(el), 0.0, 0.14 + 0.26 * math.sin(el))
    mb.tube([(-0.06, 0, 0.14), q1], 0.019, o, sides=10)
    mb.box((p1[0] - 0.015, 0, p1[2]), (0.04, 0.045, 0.028), m["iron"], rot=(0, -el, 0))
    mb.box((-0.14, 0, 0.162), (0.06, 0.055, 0.055), tint(o, 0.85))
    mb.box((0.0, -0.055, 0.2), (0.04, 0.012, 0.03), m["iron"])
    mb.finish(parent=root)
    return root


def forklift(m, x, y, rot=0.0, lift=0.1, load=True):
    """A yellow forklift truck, forks toward +X, an ammunition box on
    them."""
    root = _root(x, y, 0.0, rot)
    yl = m["yellow"]
    box((0.2, 0.13, 0.06), (-0.02, 0, 0.07), yl, parent=root)
    box((0.065, 0.14, 0.1), (-0.13, 0, 0.09), tint(yl, 0.85), parent=root)
    box((0.07, 0.11, 0.012), (-0.135, 0, 0.145), m["boot_top"], parent=root, bevel=False)
    for s in (-1, 1):
        _wheel(m, 0.06, s * 0.062, 0.036, 0.036, 0.03, parent=root, hub=m["steel"])
        _wheel(m, -0.12, s * 0.062, 0.03, 0.03, 0.028, parent=root, hub=m["steel"])
    box((0.05, 0.06, 0.02), (-0.06, 0, 0.11), m["rubber"], parent=root)
    box((0.012, 0.06, 0.05), (-0.088, 0, 0.135), m["rubber"], parent=root)
    for px in (-0.1, 0.05):
        for s in (-1, 1):
            box((0.01, 0.01, 0.17), (px, s * 0.056, 0.185), m["iron"], parent=root, bevel=False)
    box((0.165, 0.122, 0.008), (-0.025, 0, 0.272), m["iron"], parent=root, bevel=False)
    for k in range(4):
        box((0.008, 0.12, 0.012), (-0.08 + 0.035 * k, 0, 0.278), m["iron"], parent=root, bevel=False)
    ring(0.018, 0.003, (0.025, 0, 0.15), m["rubber"], rot=(0, 1.0, 0), segments=12, parent=root)
    for s in (-1, 1):
        box((0.016, 0.016, 0.34), (0.095, s * 0.045, 0.17), m["steel"], parent=root, bevel=False)
    box((0.016, 0.106, 0.016), (0.095, 0, 0.33), m["steel"], parent=root, bevel=False)
    box((0.012, 0.12, 0.07), (0.11, 0, lift + 0.035), m["iron"], parent=root, bevel=False)
    for s in (-1, 1):
        box((0.16, 0.018, 0.008), (0.19, s * 0.035, lift), m["iron"], parent=root, bevel=False)
    if load:
        ammo_crate(m, 0.19, 0.0, lift + 0.004, 0.0, parent=root, length=0.14, width=0.1, height=0.08)
    return root


def _shell(m, x, y, z=0.0, r=0.018, h=0.1, parent=None):
    """An artillery shell standing on its base: a brass case and an olive
    projectile with a copper band."""
    cylinder(r, h * 0.55, (x, y, z + h * 0.275), m["brass"], verts=12, parent=parent)
    cylinder(r * 0.98, h * 0.2, (x, y, z + h * 0.65), m["olive"], verts=12, parent=parent)
    cylinder(r * 1.04, 0.008, (x, y, z + h * 0.56), tint(m["brass"], 0.75, warm=0.15), verts=12, parent=parent)
    cylinder(r * 0.98, h * 0.26, (x, y, z + h * 0.88), m["olive"], verts=12, radius_top=r * 0.2, parent=parent)


def shell_pallet(m, x, y, rot=0.0, cols=4, rows=3):
    """Shells standing in rows on a pallet, held by a strap."""
    root = _pallet(m, x, y, rot=rot, w=cols * 0.045 + 0.02, d=rows * 0.045 + 0.02)
    for i in range(cols):
        for j in range(rows):
            _shell(m, -(cols - 1) * 0.0225 + i * 0.045, -(rows - 1) * 0.0225 + j * 0.045, 0.035, parent=root)
    box((cols * 0.045 + 0.006, rows * 0.045 + 0.006, 0.01), (0, 0, 0.09), m["yellow"], parent=root, bevel=False)
    return root


def container(m, x, y, z=0.0, rot=0.0, mat=None, length=0.6, width=0.24, height=0.26, doors="+x"):
    """A shipping container: corrugated sides and roof, corner posts and
    rails, and at one end the doors with their locking bars."""
    mat = mat or m["cont_red"]
    frame = tint(mat, 0.72)
    root = _root(x, y, z, rot)
    mb = MeshBuilder("container")
    L, W, H = length, width, height
    mb.box((0, 0, H / 2), (L - 0.02, W - 0.02, H - 0.02), mat)
    n = int(L / 0.032)
    for s in (-1, 1):
        for k in range(n):
            u = -L / 2 + 0.03 + (L - 0.06) * (k + 0.5) / n
            mb.box((u, s * (W / 2 - 0.009), H / 2), (0.013, 0.01, H - 0.05), mat)
    for k in range(int(L / 0.05)):
        mb.box((-L / 2 + 0.04 + k * 0.05, 0, H - 0.007), (0.02, W - 0.04, 0.006), mat)
    for sx in (-1, 1):
        for sy in (-1, 1):
            mb.box((sx * (L / 2 - 0.012), sy * (W / 2 - 0.012), H / 2), (0.024, 0.024, H), frame)
            for z in (0.012, H - 0.012):
                mb.box((sx * (L / 2 - 0.012), sy * (W / 2 - 0.012), z), (0.03, 0.03, 0.026), tint(mat, 0.6))
        for z in (0.012, H - 0.012):
            mb.box((sx * (L / 2 - 0.012), 0, z), (0.024, W, 0.024), frame)
    for sy in (-1, 1):
        for z in (0.012, H - 0.012):
            mb.box((0, sy * (W / 2 - 0.012), z), (L, 0.024, 0.024), frame)
    dx = L / 2 - 0.005 if doors == "+x" else -(L / 2 - 0.005)
    sgn = 1 if doors == "+x" else -1
    mb.box((dx, 0, H / 2), (0.01, W - 0.04, H - 0.04), tint(mat, 0.9))
    mb.box((dx + sgn * 0.003, 0, H / 2), (0.006, 0.006, H - 0.05), frame)
    for k in range(4):
        mb.box((dx + sgn * 0.008, -W / 2 + 0.035 + k * (W - 0.07) / 3, H / 2), (0.006, 0.007, H - 0.04), m["steel"])
    for k in range(4):
        mb.box((dx + sgn * 0.009, -W / 2 + 0.035 + k * (W - 0.07) / 3, H * 0.45), (0.01, 0.012, 0.02), m["steel"])
    # The other end: corrugated too.
    ex = -dx
    for k in range(6):
        mb.box((ex, -W / 2 + 0.03 + k * (W - 0.06) / 5, H / 2), (0.012, 0.012, H - 0.05), mat)
    mb.finish(parent=root)
    return root


def _mooring_bollard(m, x, y, z=0.0):
    """A cast steel mooring bollard: a stout post with a cap."""
    cylinder(0.05, 0.012, (x, y, z + 0.006), m["iron"], verts=12)
    cylinder(0.03, 0.07, (x, y, z + 0.045), m["iron"], verts=12)
    cylinder(0.043, 0.016, (x, y, z + 0.085), m["iron"], verts=12)
    ring(0.031, 0.004, (x, y, z + 0.06), m["yellow"], segments=12)


def _life_ring(m, x, y, rot=0.0, z=0.0):
    """A life ring on its post."""
    root = _root(x, y, z, rot)
    box((0.02, 0.02, 0.22), (0, 0, 0.11), m["steel"], parent=root)
    box((0.08, 0.016, 0.1), (0, 0.012, 0.16), m["white"], parent=root)
    ring(0.032, 0.01, (0, 0.03, 0.16), m["fuel_red"], rot=(math.pi / 2, 0, 0), segments=16, parent=root)


# Buildings ---------------------------------------------------------------------


def barracks():
    """A Modern barracks: a two-storey concrete block with bands of
    windows, a glazed stair tower at the entrance under a team-edged
    canopy, a steel fire escape on its end, an armoury beside it; before
    it a drill square marked out on asphalt with the colours at its head,
    and a guard post with a striped barrier on the drive, a utility
    vehicle parked inside it."""
    m = _mil(modern.mats())
    mdl.dirt_patch(1.5, 1.5, seed=2, mat=m["apron"])
    mb = MeshBuilder("barracks_detail")

    # The block.
    x0, x1, y0, y1 = -1.2, 1.02, 0.12, 1.3
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    H1, H2 = 0.54, 1.02
    _slab(x0 - 0.03, x1 + 0.03, y0 - 0.03, y1 + 0.03, 0.0, 0.07, m["dark_concrete"])
    _slab(x0, x1, y0, y1, 0.07, H2, m["buff"])
    front, left = Wall("-y", y0), Wall("-x", x0)
    back, right = Wall("+y", y1), Wall("+x", x1)
    core0, core1 = -0.64, -0.22
    for wall, a, b in ((front, x0, x1), (left, y0, y1), (back, x0, x1), (right, y0, y1)):
        for u in (a + 0.015, b - 0.015):
            wall.box(u, (0.07 + H2) / 2, 0.05, H2 - 0.07, 0.02, m["concrete"])
        wall.box((a + b) / 2, H2 - 0.03, b - a + 0.03, 0.06, 0.025, m["concrete"])
    for wall, a, b in ((front, x0, x1), (left, y0, y1), (back, x0, x1), (right, y0, y1)):
        wall.box((a + b) / 2, H1, b - a + 0.03, 0.05, 0.025, m["concrete"])
        wall.box((a + b) / 2, 0.085, b - a + 0.02, 0.03, 0.012, m["dark_concrete"], bevel=False)
    # Ribbon windows either side of the stair tower; the end walls get
    # shorter bands.
    for z, lit in ((0.31, (1, 7)), (0.79, (3, 9))):
        ribbon_l = (x0 + 0.1, core0 - 0.06)
        ribbon_r = (core1 + 0.06, x1 - 0.1)
        modern.ribbon_windows(m, front, *ribbon_l, z, h=0.17, panes=4, lit=lit[:1])
        modern.ribbon_windows(m, front, *ribbon_r, z, h=0.17, panes=10, lit=lit[1:])
        modern.ribbon_windows(m, back, x0 + 0.1, x1 - 0.1, z, h=0.17, panes=16, lit=(5,))
        modern.ribbon_windows(m, left, y0 + 0.12, y0 + 0.6, z, h=0.17, panes=3)
        modern.ribbon_windows(m, right, y0 + 0.1, y1 - 0.1, z, h=0.17, panes=6, lit=(2,))
    # Concrete fins between the bays along the front.
    for k in range(6):
        u = core1 + 0.06 + (x1 - 0.1 - core1 - 0.06) * k / 5
        front.box(u, (0.12 + H2) / 2, 0.035, H2 - 0.12, 0.05, m["concrete"])
    for k in range(3):
        u = x0 + 0.1 + (core0 - 0.06 - x0 - 0.1) * k / 2
        front.box(u, (0.12 + H2) / 2, 0.035, H2 - 0.12, 0.05, m["concrete"])
    modern.flat_roof(m, x0, x1, y0, y1, H2, seed=5, units=2)
    modern.sign(m, front, 0.42, 0.955, w=0.9, h=0.075)
    for u in (x0 + 0.03, x1 - 0.03):
        front.box(u, H2 / 2, 0.025, H2, 0.025, m["steel"], out=0.005)
    # The siren on its mast and an aerial on the roof.
    cylinder(0.012, 0.3, (0.65, 0.95, H2 + 0.2), m["steel"], verts=6)
    cylinder(0.04, 0.05, (0.65, 0.95, H2 + 0.37), m["steel"], verts=12)
    for a in range(4):
        ang = a * math.pi / 2 + 0.4
        cylinder(0.022, 0.05, (0.65 + 0.05 * math.cos(ang), 0.95 + 0.05 * math.sin(ang), H2 + 0.37), m["steel"], verts=10, radius_top=0.03, rot=(0, math.pi / 2, ang))
    dish = _root(-0.25, 1.05, H2 + 0.05, math.radians(-140))
    box((0.04, 0.04, 0.1), (0, 0, 0.05), m["steel"], parent=dish)
    cylinder(0.09, 0.04, (0.0, 0, 0.13), m["white"], verts=20, radius_top=0.02, rot=(0, math.radians(-55), 0), parent=dish)
    cylinder(0.006, 0.7, (-0.95, 1.1, H2 + 0.4), m["steel"], verts=5)
    for dz in (0.35, 0.5, 0.65):
        box((0.1, 0.006, 0.006), (-0.95, 1.1, H2 + dz), m["steel"], bevel=False)

    # The stair tower: a glazed slot up its face, the entrance at its foot.
    cz = H2 + 0.2
    _slab(core0, core1, y0 - 0.14, y0 + 0.2, 0.07, cz, m["render"])
    cf = Wall("-y", y0 - 0.14)
    modern.curtain_wall(m, cf, core0 + 0.1, core1 - 0.1, 0.62, cz - 0.1, cols=2, rows=4, lit={(0, 1), (1, 3)})
    cf.box((core0 + core1) / 2, 0.29, 0.26, 0.38, 0.02, m["curtain"], out=0.0)
    cf.box((core0 + core1) / 2, 0.29, 0.016, 0.38, 0.03, m["mullion"], out=0.0, bevel=False)
    cf.box((core0 + core1) / 2, 0.48, 0.28, 0.02, 0.03, m["mullion"], out=0.0, bevel=False)
    Wall("-x", core0).box(y0 - 0.07, (0.07 + cz) / 2, 0.08, cz - 0.2, 0.015, m["curtain"], out=0.0)
    _slab(core0 - 0.02, core1 + 0.02, y0 - 0.16, y0 + 0.22, cz, cz + 0.05, m["concrete"])
    # The canopy over the doors, edged in the team colour, and the steps.
    _slab(core0 - 0.12, core1 + 0.12, y0 - 0.46, y0 - 0.14, 0.52, 0.56, m["concrete"])
    _slab(core0 - 0.122, core1 + 0.122, y0 - 0.465, y0 - 0.44, 0.515, 0.565, m["team"], bevel=False)
    for u in (core0 - 0.08, core1 + 0.08):
        cylinder(0.014, 0.5, (u, y0 - 0.42, 0.27), m["mullion"], verts=8)
    for k, d in enumerate((0.3, 0.2, 0.1)):
        _slab(core0 - 0.05, core1 + 0.05, y0 - 0.14 - d, y0 - 0.14, 0.0, 0.025 + 0.022 * k, m["concrete"])

    # The fire escape down the end wall.
    fx = x0 - 0.09
    _slab(fx - 0.08, x0, 0.88, 1.18, H1 - 0.02, H1, m["steel"], bevel=False)
    left.box(1.03, H1 + 0.18, 0.12, 0.32, 0.02, m["door_steel"], out=-0.004, bevel=False)
    n = 10
    ya, yb = 0.88, 0.24
    for k in range(n):
        t = (k + 0.5) / n
        mb.box((fx, ya + (yb - ya) * t, H1 * (1 - t)), (0.15, 0.05, 0.01), m["steel"])
    for s in (-1, 1):
        mb.tube([(fx + s * 0.075, ya, H1), (fx + s * 0.075, yb, 0.0)], 0.007, m["steel"], sides=4)
        mb.tube([(fx + s * 0.075, ya, H1 + 0.1), (fx + s * 0.075, yb, 0.1)], 0.005, m["steel"], sides=4)
        for t in (0.0, 0.5, 1.0):
            mb.box((fx + s * 0.075, ya + (yb - ya) * t, H1 * (1 - t) + 0.05), (0.008, 0.008, 0.1), m["steel"])
    _railing(mb, m, [(x0, 0.88), (fx - 0.08, 0.88), (fx - 0.08, 1.18), (x0, 1.18)], H1, mat=m["steel"])
    for yy in (0.9, 1.16):
        mb.box((fx - 0.07, yy, H1 / 2), (0.012, 0.012, H1), m["steel"])
    # A team panel on the end wall over the ground-floor windows.
    left.box(0.95, 0.27, 0.36, 0.26, 0.012, m["team"], out=0.004)
    left.box(0.95, 0.27, 0.38, 0.28, 0.008, m["white"], out=0.0, bevel=False)

    # The armoury: a low windowless store with a steel door.
    ax0, ax1, ay0, ay1, ah = x1 + 0.08, 1.46, 0.22, 1.1, 0.48
    _slab(ax0, ax1, ay0, ay1, 0.0, ah, m["block"])
    for k in range(int(ah / 0.06)):
        for wall, a, b in ((Wall("-y", ay0), ax0, ax1), (Wall("+x", ax1), ay0, ay1), (Wall("+y", ay1), ax0, ax1)):
            wall.mbox(mb, (a + b) / 2, 0.06 * (k + 1), b - a, 0.005, 0.004, tint(m["block"], 0.85))
    _slab(ax0 - 0.03, ax1 + 0.03, ay0 - 0.04, ay1 + 0.03, ah, ah + 0.04, m["concrete"])
    af = Wall("-y", ay0)
    af.box((ax0 + ax1) / 2, 0.19, 0.18, 0.36, 0.02, m["door_steel"], out=-0.006, bevel=False)
    af.box((ax0 + ax1) / 2, 0.19, 0.2, 0.38, 0.012, m["team"], out=-0.009, bevel=False)
    for k in range(4):
        af.mbox(mb, (ax0 + ax1) / 2, 0.05 + 0.09 * k, 0.18, 0.006, 0.004, tint(m["door_steel"], 0.8), out=0.014)
    af.box((ax0 + ax1) / 2, 0.42, 0.1, 0.03, 0.03, m["lamp"], out=0.0, bevel=False)
    Wall("+x", ax1).box(0.66, 0.38, 0.1, 0.05, 0.04, m["steel"])
    sandbags(m, [(ax0 + 0.02, ay0 - 0.08), (ax0 + 0.02, ay0 - 0.3), (ax0 + 0.11, ay0 - 0.3)], rows=3, seed=8)

    # The drill square: asphalt marked out with a border and rows of spots.
    sx0, sx1, sy0, sy1 = -0.12, 1.4, -1.38, -0.4
    _slab(sx0, sx1, sy0, sy1, 0.0, GROUND, m["tarmac"], bevel=False)
    e = 0.06
    for a, b in (((sx0 + e, sy0 + e), (sx1 - e, sy0 + e)), ((sx1 - e, sy0 + e), (sx1 - e, sy1 - e)), ((sx1 - e, sy1 - e), (sx0 + e, sy1 - e)), ((sx0 + e, sy1 - e), (sx0 + e, sy0 + e))):
        _line(mb, m, a, b)
    for i in range(6):
        for j in range(4):
            px, py = sx0 + 0.32 + i * 0.17, sy0 + 0.22 + j * 0.14
            mb.box((px, py, GROUND + 0.0015), (0.03, 0.03, 0.003), m["tarmac_line"])
    _line(mb, m, (sx0 + 0.18, sy1 - 0.2), (sx1 - 0.18, sy1 - 0.2), w=0.012)
    # The colours on a stepped plinth at the head of the square.
    _slab(0.38, 0.72, -0.36, -0.12, 0.0, 0.05, m["concrete"])
    _slab(0.44, 0.66, -0.32, -0.16, 0.05, 0.09, m["concrete"])
    modern.flagpole(m, 0.55, -0.24, h=1.85, w=0.48, fh=0.28)
    for x in (0.4, 0.7):
        modern.planter(m, x, -0.04, sx=0.2, sy=0.12, seed=int(x * 10))

    # The drive and the guard post.
    dx0, dx1 = -1.25, -0.68
    _slab(dx0, dx1, -1.5, -0.25, 0.0, GROUND, m["tarmac"], bevel=False)
    for k in range(5):
        _line(mb, m, ((dx0 + dx1) / 2, -1.4 + 0.24 * k), ((dx0 + dx1) / 2, -1.28 + 0.24 * k), w=0.014)
    _line(mb, m, (dx0 + 0.03, -0.98), (dx1 - 0.03, -0.98), w=0.03)
    guard_booth(m, -0.5, -1.16, rot=0.0, door="-x")
    barrier_arm(m, -0.66, -1.0, rot=math.pi, length=0.5)
    sandbags(m, [(-0.64, -1.38), (-0.36, -1.38), (-0.36, -1.3)], rows=3, seed=3)
    jeep(m, -0.97, -0.58, rot=math.radians(-90))
    for y in (-1.36, -1.06):
        jersey(mb, m, -1.4, y, rot=math.pi / 2, length=0.24)
    light_mast(m, -1.45, -0.35, h=1.1, turn=math.radians(-60), lamps=2)
    modern.street_light(m, 1.45, -1.45, turn=math.radians(135))
    for k in range(3):
        modern.bollard(m, -0.6, -0.45 - 0.2 * k)
    # The wire fence round the base, topped with barbed wire.
    fence(mb, m, [(-0.3, -1.47), (1.47, -1.47), (1.47, 0.12)])
    fence(mb, m, [(-0.6, 1.47), (-1.47, 1.47), (-1.47, -0.15)])
    mdl._bench(m, 1.2, -0.25)
    # A notice board by the entrance.
    box((0.24, 0.02, 0.16), (0.05, -0.08, 0.22), m["door_steel"])
    box((0.2, 0.012, 0.12), (0.05, -0.092, 0.22), m["white"], bevel=False)
    for dx in (-0.1, 0.2):
        box((0.015, 0.015, 0.3), (0.05 + dx, -0.07, 0.15), m["steel"], bevel=False)
    mb.finish()


def _gable_shed(m, mb, x0, x1, y0, y1, eave, ridge, plinth=0.22):
    """A steel-framed shed: block walls to `plinth`, corrugated cladding
    above, and a low-pitched corrugated roof with its ridge along X."""
    cy = (y0 + y1) / 2

    def end(x):
        return [(x, y0, 0.0), (x, y1, 0.0), (x, y1, eave), (x, cy, ridge), (x, y0, eave)]

    mb.loft([end(x0), end(x1)], m["cladding"])
    _slab(x0 - 0.01, x1 + 0.01, y0 - 0.01, y1 + 0.01, 0.0, plinth, m["block"])
    for wall, a, b in ((Wall("-y", y0 - 0.01), x0, x1), (Wall("-x", x0 - 0.01), y0, y1), (Wall("+y", y1 + 0.01), x0, x1), (Wall("+x", x1 + 0.01), y0, y1)):
        for k in range(int(plinth / 0.055)):
            wall.mbox(mb, (a + b) / 2, 0.055 * (k + 1), b - a + 0.02, 0.004, 0.004, tint(m["block"], 0.82))
        wall.mbox(mb, (a + b) / 2, plinth + 0.01, b - a + 0.03, 0.02, 0.02, m["steel"])
    ov = 0.07
    slope = (ridge - eave) / (cy - y0)
    ang = math.atan(slope)
    th = 0.022
    for s in (-1, 1):
        ye = y0 - ov if s < 0 else y1 + ov
        ze = eave - ov * slope
        b = [(x0 - ov, ye, ze), (x1 + ov, ye, ze), (x1 + ov, cy, ridge), (x0 - ov, cy, ridge)]
        mb.hexa(b + [(px, py, pz + th) for px, py, pz in b], m["roofing"])
        n = int((x1 - x0 + 2 * ov) / 0.045)
        run = math.hypot(cy - ye, ridge - ze)
        for k in range(n + 1):
            px = x0 - ov + (x1 - x0 + 2 * ov) * k / n
            mb.box((px, (ye + cy) / 2, (ze + ridge) / 2 + th + 0.004), (0.012, run, 0.008), m["roofing"], rot=(-s * ang, 0, 0))
        mb.box(((x0 + x1) / 2, ye + s * 0.015, ze - 0.012), (x1 - x0 + 2 * ov, 0.035, 0.03), m["steel"])
    mb.box(((x0 + x1) / 2, cy, ridge + th + 0.012), (x1 - x0 + 2 * ov, 0.09, 0.024), m["steel"])
    for k in range(3):
        px = x0 + (x1 - x0) * (k + 0.5) / 3
        for s in (-1, 1):
            f = 0.45
            yy = cy + s * (cy - y0) * f
            zz = ridge - (ridge - eave) * f + th + 0.006
            mb.box((px, yy, zz), (0.3, (cy - y0) * 0.4, 0.008), m["curtain"], rot=(-s * ang, 0, 0))
        mb.box((px, cy, ridge + th + 0.05), (0.14, 0.12, 0.05), m["steel"])
        mb.box((px, cy, ridge + th + 0.08), (0.17, 0.15, 0.012), m["steel"])
    for gx, sgn in ((x0, -1), (x1, 1)):
        for s in (-1, 1):
            mb.tube([(gx + sgn * ov, cy, ridge + 0.03), (gx + sgn * ov, cy + s * (cy - y0 + ov), eave - ov * slope + 0.02)], 0.012, m["steel"], sides=4)


def _gable_ribs(mb, m, wall, u0, u1, z0, eave, ridge, uc):
    """Cladding ribs up a gable end, reaching the roof line."""
    n = int((u1 - u0) / 0.035)
    for k in range(n + 1):
        u = u0 + (u1 - u0) * k / n
        top = eave + (ridge - eave) * (1 - abs(u - uc) / (uc - u0)) - 0.02
        wall.mbox(mb, u, (z0 + top) / 2, 0.012, top - z0, 0.008, m["cladding"])


def stable():
    """The Modern stable is a motor pool: a steel vehicle shed with roller
    doors, one up with an armoured car rolling out, a tank on the apron,
    a utility vehicle up on an inspection ramp, fuel drums and jerrycans,
    tyres, a fuel bowser and floodlights."""
    m = _mil(modern.mats())
    mdl.dirt_patch(1.5, 1.5, seed=41, mat=m["apron"])
    mb = MeshBuilder("motor_pool_detail")

    x0, x1, y0, y1 = -1.38, 1.3, 0.28, 1.38
    cy = (y0 + y1) / 2
    eave, ridge = 0.74, 0.92
    _gable_shed(m, mb, x0, x1, y0, y1, eave, ridge)
    front, left = Wall("-y", y0), Wall("-x", x0)
    back, right = Wall("+y", y1), Wall("+x", x1)
    bays = (-0.86, -0.04, 0.78)
    dw, dh = 0.62, 0.56
    # Cladding ribs between and over the doors.
    edges = [x0 + 0.02] + [b for u in bays for b in (u - dw / 2 - 0.03, u + dw / 2 + 0.03)] + [x1 - 0.02]
    for a, b in zip(edges[0::2], edges[1::2]):
        _ribs(mb, front, a, b, 0.24, eave - 0.01, m["cladding"])
    _ribs(mb, front, x0 + 0.02, x1 - 0.02, dh + 0.1, eave - 0.01, m["cladding"])
    for wall, a, b in ((back, x0 + 0.02, x1 - 0.02),):
        _ribs(mb, wall, a, b, 0.24, eave - 0.01, m["cladding"])
    for wall in (left, right):
        _gable_ribs(mb, m, wall, y0 + 0.02, y1 - 0.02, 0.24, eave, ridge, cy)
    for u, shut in zip(bays, (1.0, 0.0, 0.45)):
        roller_door(m, mb, front, u, dw, dh, shut=shut)
        for s in (-1, 1):
            _bay_bollard(m, u + s * (dw / 2 + 0.06), y0 - 0.07)
        front.box(u, dh + 0.14, 0.12, 0.08, 0.012, m["white"], out=0.02, bevel=False)
        front.box(u, dh + 0.14, 0.08, 0.05, 0.012, m["team"], out=0.024, bevel=False)
    for u in (x0 + 0.03, x1 - 0.03):
        front.box(u, eave / 2, 0.022, eave, 0.022, m["steel"], out=0.004)
    # Yellow lines on the apron in front of each door.
    for u in bays:
        for s in (-1, 1):
            _line(mb, m, (u + s * (dw / 2 + 0.01), y0 - 0.15), (u + s * (dw / 2 + 0.01), -0.42), w=0.02)
    # The gable end: a door, a window, a louvre in the gable and the colours.
    left.box(0.55, 0.26, 0.16, 0.4, 0.02, m["door_steel"], out=-0.004, bevel=False)
    left.box(0.55, 0.47, 0.22, 0.03, 0.06, m["concrete"])
    left.box(1.0, 0.45, 0.28, 0.16, 0.015, m["curtain"], out=0.004, bevel=False)
    left.box(1.0, 0.45, 0.3, 0.18, 0.01, m["mullion"], out=0.002, bevel=False)
    left.box(1.0, 0.45, 0.012, 0.16, 0.02, m["mullion"], out=0.004, bevel=False)
    left.box(cy, eave + 0.04, 0.24, 0.1, 0.015, m["steel"], out=0.01)
    for k in range(4):
        left.box(cy, eave + 0.005 + k * 0.024, 0.22, 0.008, 0.02, tint(m["steel"], 0.7), out=0.014, bevel=False, tilt=0.0)
    left.box(0.78, 0.5, 0.06, 0.04, 0.04, m["lamp"], out=0.0, bevel=False)
    modern.sign(m, left, 0.8, 0.62, w=0.5, h=0.06)
    box((0.03, 0.05, 0.08), (x0 - 0.02, 0.38, 0.32), m["fuel_red"])
    modern.flagpole(m, x0 - 0.1, 0.24, h=1.4, w=0.36, fh=0.22)

    # The vehicles.
    armoured_car(m, -0.04, -0.06, rot=math.radians(-90))
    tank(m, 0.78, -0.82, rot=math.radians(-70), turret=math.radians(-25))
    # The inspection ramp with a utility vehicle up on it.
    rx0, rx1, ry = -1.42, -0.5, -0.48
    rz = 0.16
    for s in (-1, 1):
        yy = ry + s * 0.085
        b = [(rx0, yy - 0.032, 0.0), (rx0 + 0.24, yy - 0.032, rz - 0.01), (rx0 + 0.24, yy + 0.032, rz - 0.01), (rx0, yy + 0.032, 0.0)]
        mb.hexa(b + [(px, py, pz + 0.012) for px, py, pz in b], m["yellow"])
        mb.box(((rx0 + 0.24 + rx1) / 2, yy, rz - 0.004), (rx1 - rx0 - 0.24, 0.07, 0.012), m["steel"])
        for k in range(4):
            px = rx0 + 0.28 + k * (rx1 - rx0 - 0.3) / 3
            mb.box((px, yy, rz / 2 - 0.005), (0.025, 0.025, rz - 0.01), m["steel"])
        mb.box((rx1 - 0.01, yy, rz + 0.02), (0.02, 0.07, 0.03), m["yellow"])
    jeep(m, (rx0 + 0.24 + rx1) / 2 - 0.02, ry, rot=0.0, z=rz + 0.003)
    box((0.12, 0.08, 0.1), (-0.32, -0.68, 0.05), m["fuel_red"])
    for k in range(3):
        box((0.11, 0.006, 0.02), (-0.32, -0.722, 0.025 + k * 0.03), tint(m["fuel_red"], 0.7), bevel=False)
    # Fuel: drums on pallets and a bowser.
    drums(m, -1.18, -1.2, (m["fuel_red"], m["olive"], m["olive"], m["fuel_red"]), seed=1)
    drums(m, -0.92, -1.22, (m["olive"], m["olive"], m["fuel_red"]), seed=2)
    drum(m, -0.72, -1.3, mat=m["olive"], lying=True, rot=0.3)
    drum(m, -0.74, -1.17, mat=m["olive"], lying=True, rot=0.1)
    bow = _root(-0.12, -1.18, 0.0, math.radians(15))
    cylinder(0.08, 0.34, (0, 0, 0.14), m["olive"], verts=18, rot=(0, math.pi / 2, 0), parent=bow)
    for dx in (-0.17, 0.17):
        sphere(0.08, (dx, 0, 0.14), m["olive"], scale=(0.3, 1, 1), subdiv=2, parent=bow)
    for s in (-1, 1):
        _wheel(m, 0.0, s * 0.09, 0.045, 0.045, 0.03, parent=bow)
    box((0.3, 0.012, 0.012), (0.33, 0, 0.06), m["iron"], rot=(0, 0.15, 0), parent=bow)
    cylinder(0.025, 0.02, (0.0, 0, 0.225), m["iron"], verts=10, parent=bow)
    box((0.1, 0.005, 0.03), (0, -0.081, 0.15), m["team"], parent=bow, bevel=False)
    # Jerrycans by the door pier, tyres, a toolbox, lights.
    for k in range(5):
        box((0.022, 0.05, 0.06), (-1.15 + k * 0.03, y0 - 0.06, 0.03), m["olive"] if k % 2 else tint(m["olive"], 0.85))
    _tyres(m, 1.42, 0.15, n=4)
    _tyres(m, 1.42, -0.02, n=2)
    box((0.14, 0.07, 0.08), (1.4, -0.3, 0.04), m["fuel_red"])
    light_mast(m, 1.45, -1.45, h=1.2, turn=math.radians(135))
    light_mast(m, -1.47, -0.12, h=1.0, turn=math.radians(-45), lamps=2)
    mb.finish()


def _sawtooth(m, mb, x0, x1, y0, y1, wall_h, rise, teeth):
    """A sawtooth roof of north lights: each tooth a glazed upright face
    toward -Y and a roof slope falling away behind it."""
    d = (y1 - y0) / teeth
    for k in range(teeth):
        ya, yb = y0 + d * k, y0 + d * (k + 1)
        tri = [(ya, wall_h), (yb, wall_h), (ya, wall_h + rise)]
        mb.loft([[(x0, py, pz) for py, pz in tri], [(x1, py, pz) for py, pz in tri]], m["modern_brick"])
        glaze = Wall("-y", ya)
        modern.curtain_wall(m, glaze, x0 + 0.04, x1 - 0.04, wall_h + 0.03, wall_h + rise - 0.03, cols=14, rows=1, lit={(3, 0), (9, 0)})
        glaze.mbox(mb, (x0 + x1) / 2, wall_h + rise - 0.012, x1 - x0 + 0.02, 0.03, 0.05, m["concrete"])
        ang = math.atan2(rise, d)
        run = math.hypot(rise, d)
        th = 0.022
        b = [(x0 - 0.04, ya, wall_h + rise), (x1 + 0.04, ya, wall_h + rise), (x1 + 0.04, yb + 0.02, wall_h - 0.012), (x0 - 0.04, yb + 0.02, wall_h - 0.012)]
        mb.hexa(b + [(px, py, pz + th) for px, py, pz in b], m["roofing"])
        n = int((x1 - x0) / 0.12)
        for i in range(n + 1):
            px = x0 + (x1 - x0) * i / n
            mb.box((px, (ya + yb) / 2, wall_h + rise / 2 + th + 0.003), (0.01, run, 0.008), m["roofing"], rot=(-ang, 0, 0))
        for gx, side in ((x0, "-x"), (x1, "+x")):
            sgn = -1 if side == "-x" else 1
            mb.tube([(gx + sgn * 0.02, ya, wall_h + rise + 0.012), (gx + sgn * 0.02, yb, wall_h + 0.005)], 0.014, m["concrete"], sides=4)
        mb.box(((x0 + x1) / 2, yb - 0.02, wall_h + 0.01), (x1 - x0, 0.05, 0.03), m["steel"])


def siege_factory():
    """The Modern siege factory is an armaments plant: a brick factory hall
    under a sawtooth roof of north lights, a boiler house with its stack,
    a gantry crane over the stockyard; on the apron a towed gun ready to
    go, a barrel on trestles, shells and ammunition boxes on pallets and a
    forklift."""
    m = _mil(modern.mats())
    mdl.dirt_patch(1.5, 1.5, seed=51, mat=m["apron"])
    mb = MeshBuilder("plant_detail")
    x0, x1, y0, y1 = -1.38, 0.96, 0.0, 1.38
    wh, rise, teeth = 0.74, 0.26, 4
    _slab(x0 - 0.02, x1 + 0.02, y0 - 0.02, y1 + 0.02, 0.0, 0.06, m["dark_concrete"])
    _slab(x0, x1, y0, y1, 0.06, wh, m["modern_brick"])
    front, left = Wall("-y", y0), Wall("-x", x0)
    back, right = Wall("+y", y1), Wall("+x", x1)
    _sawtooth(m, mb, x0, x1, y0, y1, wh, rise, teeth)
    # The gable profile on the end walls: a concrete coping up each tooth.
    for wall, a, b in ((front, x0, x1), (left, y0, y1), (back, x0, x1), (right, y0, y1)):
        wall.box((a + b) / 2, wh - 0.02, b - a + 0.03, 0.04, 0.025, m["concrete"])
        wall.box((a + b) / 2, 0.075, b - a + 0.02, 0.03, 0.012, m["concrete"], bevel=False)
    # Tall steel windows between brick piers; a sliding door on the front.
    door_u, door_w, door_h = 0.38, 0.62, 0.6
    piers = [x0 + 0.06 + (x1 - x0 - 0.12) * k / 8 for k in range(9)]
    for a, b in zip(piers, piers[1:]):
        u = (a + b) / 2
        if abs(u - door_u) < door_w / 2 + 0.1:
            continue
        modern.curtain_wall(m, front, a + 0.05, b - 0.05, 0.2, wh - 0.14, cols=2, rows=3, lit={(1, 1)} if u < -0.5 else ())
    for u in piers:
        if door_u - door_w / 2 - 0.02 < u < door_u + door_w / 2 + 0.02:
            continue
        front.box(u, (0.06 + wh) / 2, 0.05, wh - 0.06, 0.025, tint(m["modern_brick"], 0.9))
    lp = [y0 + 0.08 + k * 0.305 for k in range(5)]
    for i, (a, b) in enumerate(zip(lp, lp[1:])):
        if i == 1:
            left.box((a + b) / 2, 0.25, 0.16, 0.38, 0.02, m["door_steel"], out=-0.004, bevel=False)
            left.box((a + b) / 2, 0.47, 0.22, 0.03, 0.05, m["concrete"])
            continue
        modern.curtain_wall(m, left, a + 0.05, b - 0.05, 0.2, wh - 0.14, cols=2, rows=3, lit={(0, 2)} if i == 2 else ())
    for u in lp:
        left.box(u, (0.06 + wh) / 2, 0.05, wh - 0.06, 0.025, tint(m["modern_brick"], 0.9))
    for wall, a, b in ((back, x0, x1), (right, y0, y1)):
        n = 7 if wall is back else 4
        for k in range(n):
            u = a + (b - a) * (k + 0.5) / n
            wall.box(u, 0.42, 0.14, 0.4, 0.02, m["curtain"], out=-0.004, bevel=False)
    # The big door, slid half open on its track, team-striped.
    front.box(door_u, door_h / 2 + 0.03, door_w, door_h, 0.02, m["interior"], out=-0.012, bevel=False)
    front.box(door_u + door_w * 0.52, door_h / 2 + 0.03, door_w * 0.55, door_h, 0.02, m["door_steel"], out=0.012)
    for k in range(5):
        front.mbox(mb, door_u + door_w * 0.52, 0.08 + k * 0.12, door_w * 0.55, 0.008, 0.006, tint(m["door_steel"], 0.8), out=0.03)
    front.box(door_u + door_w * 0.52, door_h - 0.06, door_w * 0.55, 0.05, 0.004, m["team"], out=0.032, bevel=False)
    front.box(door_u + door_w * 0.15, door_h + 0.07, door_w * 1.3, 0.03, 0.04, m["steel"], out=0.01)
    modern.sign(m, front, -0.6, wh - 0.09, w=0.9, h=0.07)
    # The boiler house and its stack, team-banded.
    bx0, bx1, by0, by1, bh = x1, 1.45, 0.62, 1.38, 0.52
    _slab(bx0, bx1, by0, by1, 0.0, bh, m["modern_brick"])
    _slab(bx0 - 0.02, bx1 + 0.03, by0 - 0.03, by1 + 0.03, bh, bh + 0.04, m["concrete"])
    bf = Wall("-y", by0)
    bf.box(1.22, 0.2, 0.14, 0.34, 0.02, m["door_steel"], out=-0.004, bevel=False)
    Wall("+x", bx1).box(1.0, 0.32, 0.3, 0.12, 0.015, m["curtain"], out=-0.004, bevel=False)
    sx, sy = 1.22, 1.08
    cylinder(0.09, 0.1, (sx, sy, bh + 0.09), m["concrete"], verts=14)
    cylinder(0.06, 1.95 - bh, (sx, sy, (bh + 1.95) / 2), m["steel"], verts=16, radius_top=0.05)
    for z in (1.65, 1.82):
        cylinder(0.054, 0.06, (sx, sy, z), m["team"], verts=16)
    ring(0.052, 0.008, (sx, sy, 1.95), m["iron"], segments=16)
    for z in (0.9, 1.3):
        ring(0.058, 0.006, (sx, sy, z), m["iron"], segments=16)
    mb.tube([(sx - 0.05, sy, 1.4), (sx - 0.3, sy - 0.25, bh + 0.04)], 0.006, m["steel"], sides=4)
    mb.tube([(sx + 0.04, sy + 0.03, 1.4), (sx + 0.2, sy + 0.25, bh + 0.04)], 0.006, m["steel"], sides=4)
    _gas_bottles(m, 1.0, 0.45, n=4, seed=5)

    # The gantry crane over the stockyard, on rails along Y.
    gx0, gx1, gy = 0.68, 1.5, -0.62
    gz = 1.02
    for gxr in (gx0, gx1):
        mb.box((gxr, -0.55, 0.008), (0.05, 1.7, 0.016), m["steel"])
    for gxr in (gx0, gx1):
        for s in (-1, 1):
            mb.tube([(gxr, gy + s * 0.2, 0.06), (gxr, gy + s * 0.04, gz - 0.04)], 0.022, m["yellow"], sides=6)
        mb.box((gxr, gy, 0.04), (0.06, 0.5, 0.06), m["yellow"])
        mb.box((gxr, gy, gz * 0.45), (0.03, 0.2, 0.025), m["yellow"])
        for s in (-1, 1):
            cylinder(0.025, 0.04, (gxr, gy + s * 0.2, 0.025), m["iron"], verts=10, rot=(0, math.pi / 2, 0))
    mb.box(((gx0 + gx1) / 2, gy, gz), (gx1 - gx0 + 0.12, 0.08, 0.1), m["yellow"])
    for s in (-1, 1):
        mb.box(((gx0 + gx1) / 2 + 0.05, gy + s * 0.0415, gz), (0.3, 0.004, 0.05), m["team"])
    mb.box((1.18, gy, gz + 0.07), (0.12, 0.12, 0.05), m["steel"])
    mb.box((gx1 - 0.05, gy - 0.1, gz - 0.14), (0.1, 0.09, 0.1), m["yellow"])
    mb.box((gx1 - 0.1, gy - 0.1, gz - 0.14), (0.004, 0.07, 0.06), m["curtain"])
    hook_z = 0.42
    for dy in (-0.02, 0.02):
        mb.box((1.18, gy + dy, (gz + hook_z) / 2), (0.004, 0.004, gz - hook_z), m["iron"])
    mb.box((1.18, gy, hook_z), (0.04, 0.05, 0.05), m["yellow"])
    for s in (-1, 1):
        mb.tube([(1.18, gy, hook_z - 0.02), (1.18 + s * 0.25, gy, hook_z - 0.12)], 0.003, m["iron"], sides=4)
    mb.tube([(1.18 - 0.28, gy, hook_z - 0.13), (1.18 + 0.28, gy, hook_z - 0.13)], 0.022, m["steel"], sides=12)
    mb.tube([(1.18 + 0.28, gy, hook_z - 0.13), (1.18 + 0.32, gy, hook_z - 0.13)], 0.03, m["steel"], sides=12)
    # Under the gantry: steel billets and shells.
    for k in range(3):
        for j in range(3 - k):
            mb.tube([(0.82, -1.25 + j * 0.06 + k * 0.03, 0.03 + k * 0.05), (1.36, -1.25 + j * 0.06 + k * 0.03, 0.03 + k * 0.05)], 0.027, m["steel"], sides=8)
    shell_pallet(m, 1.25, -0.2, rot=0.1)
    shell_pallet(m, 0.98, -0.18, rot=-0.05, cols=3)

    # The apron: a gun ready to go, a barrel on trestles, boxes and shells.
    field_gun(m, -0.42, -0.76, rot=math.radians(-110))
    for x in (-1.22, -0.86):
        box((0.04, 0.12, 0.1), (x, -0.28, 0.05), m["yellow"])
        box((0.06, 0.13, 0.015), (x, -0.28, 0.1), m["steel"], bevel=False)
    mb.tube([(-1.38, -0.28, 0.13), (-0.68, -0.28, 0.13)], 0.024, m["steel"], sides=12, radius_end=0.02)
    mb.tube([(-1.38, -0.28, 0.13), (-1.28, -0.28, 0.13)], 0.04, m["steel"], sides=12)
    crate_stack(m, -1.2, -1.15, rot=0.05, layout=((0, 0, 0), (0, 1, 0), (1, 0, 0), (1, 1, 0), (0, 0, 1), (1, 1, 1), (0, 1, 1)), seed=1)
    crate_stack(m, -0.85, -1.3, rot=-0.1, layout=((0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1)), seed=2)
    shell_pallet(m, 0.05, -0.35, rot=0.0)
    forklift(m, 0.38, -1.02, rot=math.radians(140))
    drums(m, -0.12, -1.3, (m["olive"], m["olive"], m["fuel_red"], m["olive"]), seed=4)
    light_mast(m, -1.46, -1.46, h=1.15, turn=math.radians(45), lamps=2)
    for x in (door_u - door_w / 2 - 0.06, door_u + door_w / 2 + 0.06):
        _bay_bollard(m, x, -0.07)
    mb.finish()


# The fortress ------------------------------------------------------------------


def _octagon(S, c):
    """An octagon (counter-clockwise) inside a square of half side S with its
    corners cut back by c."""
    return [(-S + c, -S), (S - c, -S), (S, -S + c), (S, S - c), (S - c, S), (-S + c, S), (-S, S - c), (-S, -S + c)]


def _inset(poly, t):
    """`poly` (counter-clockwise) moved in by `t`, its corners mitred."""
    n = len(poly)
    normals = []
    for i in range(n):
        (ax, ay), (bx, by) = poly[i], poly[(i + 1) % n]
        L = math.hypot(bx - ax, by - ay)
        normals.append(((by - ay) / L, -(bx - ax) / L))
    out = []
    for i in range(n):
        n0, n1 = normals[i - 1], normals[i]
        k = 1.0 + n0[0] * n1[0] + n0[1] * n1[1]
        mx, my = (n0[0] + n1[0]) / k, (n0[1] + n1[1]) / k
        out.append((poly[i][0] - mx * t, poly[i][1] - my * t))
    return out, normals


def _gun_port(mb, m, base, n, d, z, H, bat, w=0.16):
    """An embrasure in a battered wall: a dark slit set in its sloping face
    under a concrete hood. `base` is the face's foot under the port, `n` its
    outward normal, `d` its direction."""
    alpha = math.atan2(bat, H)
    ang = math.atan2(d[1], d[0])
    k = bat * z / H
    fx, fy = math.cos(alpha), math.sin(alpha)
    cx, cy = base[0] - n[0] * k, base[1] - n[1] * k
    rot = (-alpha, 0.0, ang)
    mb.box((cx + n[0] * 0.002 * fx, cy + n[1] * 0.002 * fx, z + 0.002 * fy), (w, 0.022, 0.05), m["interior"], rot=rot)
    hood = 0.03
    mb.box((cx + n[0] * hood * fx - n[0] * 0.006, cy + n[1] * hood * fx - n[1] * 0.006, z + 0.045), (w + 0.06, 0.06, 0.025), m["dark_concrete"], rot=(0, 0, ang))
    for s in (-1, 1):
        mb.box((cx + d[0] * s * (w / 2 + 0.018) + n[0] * 0.006, cy + d[1] * s * (w / 2 + 0.018) + n[1] * 0.006, z), (0.03, 0.03, 0.07), m["dark_concrete"], rot=rot)


def _turret(m, x, y, z, rot=0.0, twin=True):
    """A gun turret on a concrete drum: a faceted armoured house turning on
    a steel ring, twin guns, a sight hood, and a team band."""
    root = _root(x, y, z, rot)
    o = m["olive"]
    cylinder(0.23, 0.04, (0, 0, 0.02), m["steel"], verts=24, parent=root)
    tm = MeshBuilder("turret")
    poly = [(0.22, 0.0), (0.15, 0.17), (-0.12, 0.2), (-0.24, 0.12), (-0.24, -0.12), (-0.12, -0.2), (0.15, -0.17)]
    tm.loft([_facet_ring(poly, 0.0, 0.15, 0.8, -0.02, 0.0, z0=0.04), _facet_ring(poly, 0.15, 0.15, 0.8, -0.02, 0.0, z0=0.04)], o)
    tm.loft([_facet_ring(poly, 0.035, 0.15, 0.8, -0.02, 0.005, z0=0.04), _facet_ring(poly, 0.065, 0.15, 0.8, -0.02, 0.005, z0=0.04)], m["team"])
    tm.box((0.2, 0, 0.11), (0.06, 0.2, 0.08), o)
    for s in ((-1, 1) if twin else (0,)):
        dy = s * 0.055
        tm.tube([(0.22, dy, 0.11), (0.68, dy, 0.13)], 0.017, o, sides=10, radius_end=0.014)
        tm.tube([(0.65, dy, 0.128), (0.7, dy, 0.13)], 0.021, m["iron"], sides=8)
    tm.box((-0.05, 0.1, 0.205), (0.06, 0.05, 0.035), o)
    tm.box((-0.02, 0.1, 0.205), (0.004, 0.04, 0.02), m["curtain"])
    tm.box((-0.24, 0, 0.12), (0.05, 0.22, 0.07), m["iron"])
    tm.finish(parent=root)
    cylinder(0.045, 0.02, (-0.1, -0.08, 0.2), tint(o, 0.85), verts=12, parent=root)
    cylinder(0.003, 0.3, (-0.18, -0.1, 0.34), m["iron"], verts=4, parent=root)
    return root


def _aa_mount(m, x, y, z, rot=0.0):
    """A twin anti-aircraft gun on a pedestal, barrels raised, with the
    gunner's seat and ammunition boxes."""
    root = _root(x, y, z, rot)
    o = m["olive"]
    cylinder(0.12, 0.03, (0, 0, 0.015), m["steel"], verts=16, parent=root)
    cylinder(0.05, 0.12, (0, 0, 0.09), o, verts=12, parent=root)
    mb = MeshBuilder("aa")
    mb.box((0, 0, 0.17), (0.12, 0.2, 0.06), o)
    el = math.radians(45)
    for s in (-1, 1):
        mb.box((0.0, s * 0.09, 0.22), (0.1, 0.03, 0.08), o)
        mb.tube([(-0.05, s * 0.09, 0.22), (-0.05 + 0.45 * math.cos(el), s * 0.09, 0.22 + 0.45 * math.sin(el))], 0.012, o, sides=8)
        mb.tube([(-0.05 + 0.4 * math.cos(el), s * 0.09, 0.22 + 0.4 * math.sin(el)), (-0.05 + 0.47 * math.cos(el), s * 0.09, 0.22 + 0.47 * math.sin(el))], 0.017, m["iron"], sides=8)
        mb.box((-0.06, s * 0.09, 0.3), (0.06, 0.04, 0.05), m["olive_canvas"])
    mb.box((-0.12, 0, 0.17), (0.06, 0.08, 0.02), m["rubber"])
    mb.box((-0.15, 0, 0.2), (0.012, 0.08, 0.06), m["rubber"])
    mb.box((0.02, 0, 0.27), (0.012, 0.16, 0.1), o, rot=(0, -0.3, 0))
    mb.finish(parent=root)
    return root


def _radar(m, x, y, z0, h=1.3, r=0.16, dome=0.3):
    """A concrete radar tower: a round shaft, a railed gallery, and a white
    faceted dome over the scanner."""
    cylinder(r, h, (x, y, z0 + h / 2), m["concrete"], verts=24)
    for k in range(3):
        cylinder(r + 0.006, 0.012, (x, y, z0 + 0.3 + k * 0.35), m["dark_concrete"], verts=24)
    box((0.08, 0.012, 0.24), (x - 0.05, y - r - 0.004, z0 + h * 0.6), m["door_steel"], bevel=False)
    top = z0 + h
    cylinder(r + 0.12, 0.04, (x, y, top + 0.02), m["concrete"], verts=28)
    mb = MeshBuilder("radar_rail")
    n = 18
    rr = r + 0.11
    for k in range(n):
        a = 2 * math.pi * k / n
        mb.box((x + rr * math.cos(a), y + rr * math.sin(a), top + 0.085), (0.008, 0.008, 0.09), m["steel"])
    pts = [(x + rr * math.cos(2 * math.pi * k / 36), y + rr * math.sin(2 * math.pi * k / 36), top + 0.13) for k in range(37)]
    mb.tube(pts, 0.005, m["steel"], sides=4)
    mb.finish()
    cylinder(dome * 0.75, 0.06, (x, y, top + 0.07), m["steel"], verts=24)
    sphere(dome, (x, y, top + 0.06 + dome * 0.88), m["radome"], subdiv=3, smooth=False)
    ring(dome * 0.48, 0.008, (x, y, top + 0.1), m["team"], segments=28)
    cylinder(0.004, 0.14, (x, y, top + 0.06 + dome * 1.88 + 0.06), m["iron"], verts=4)
    sphere(0.012, (x, y, top + 0.06 + dome * 1.88 + 0.13), m["fuel_red"], subdiv=1)


def _watchtower(m, x, y, h=2.0, base=0.42, top=0.24):
    """A steel lattice watchtower: four legs braced in X's, a ladder, a
    glazed cab with a searchlight on its roof."""
    mb = MeshBuilder("watchtower")
    levels = 4
    corners = lambda z: [(x + sx * (base + (top - base) * z / h) / 2, y + sy * (base + (top - base) * z / h) / 2) for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))]  # noqa: E731
    c0, c1 = corners(0), corners(h)
    for (ax, ay), (bx, by) in zip(c0, c1):
        mb.tube([(ax, ay, 0), (bx, by, h)], 0.018, m["steel"], sides=6)
        mb.box((ax, ay, 0.03), (0.08, 0.08, 0.06), m["concrete"])
    for lv in range(levels):
        za, zb = h * lv / levels, h * (lv + 1) / levels
        ca, cb = corners(za), corners(zb)
        for i in range(4):
            j = (i + 1) % 4
            mb.tube([(*ca[i], za), (*cb[j], zb)], 0.007, m["steel"], sides=4)
            mb.tube([(*ca[j], za), (*cb[i], zb)], 0.007, m["steel"], sides=4)
            mb.tube([(*cb[i], zb), (*cb[j], zb)], 0.009, m["steel"], sides=4)
    _ladder(mb, m, (x - 0.03, y - base / 2 - 0.02), 0.0, h, axis="x", w=0.07)
    mb.finish()
    cw, ch = 0.4, 0.26
    _slab(x - cw / 2 - 0.04, x + cw / 2 + 0.04, y - cw / 2 - 0.04, y + cw / 2 + 0.04, h, h + 0.025, m["concrete"])
    _slab(x - cw / 2, x + cw / 2, y - cw / 2, y + cw / 2, h + 0.025, h + 0.1, m["render"])
    _slab(x - cw / 2 + 0.008, x + cw / 2 - 0.008, y - cw / 2 + 0.008, y + cw / 2 - 0.008, h + 0.1, h + ch, m["curtain"], bevel=False)
    for sx in (-1, 0, 1):
        for sy in (-1, 1):
            box((0.014, 0.014, ch - 0.1), (x + sx * (cw / 2 - 0.007), y + sy * (cw / 2 - 0.007), h + 0.1 + (ch - 0.1) / 2), m["mullion"], bevel=False)
            box((0.014, 0.014, ch - 0.1), (x + sy * (cw / 2 - 0.007), y + sx * (cw / 2 - 0.007), h + 0.1 + (ch - 0.1) / 2), m["mullion"], bevel=False)
    box((cw * 0.4, 0.006, 0.1), (x - 0.05, y - cw / 2 + 0.006, h + 0.17), m["lit"], bevel=False)
    _slab(x - cw / 2 - 0.06, x + cw / 2 + 0.06, y - cw / 2 - 0.06, y + cw / 2 + 0.06, h + ch, h + ch + 0.035, m["concrete"])
    _slab(x - cw / 2 - 0.062, x + cw / 2 + 0.062, y - cw / 2 - 0.062, y + cw / 2 + 0.062, h + ch + 0.006, h + ch + 0.024, m["team"], bevel=False)
    z = h + ch + 0.035
    cylinder(0.03, 0.04, (x - 0.06, y - 0.06, z + 0.02), m["steel"], verts=10)
    light = _root(x - 0.06, y - 0.06, z + 0.07, math.radians(-135))
    light.rotation_euler = (0, 0.25, math.radians(-135))
    cylinder(0.045, 0.08, (0.0, 0, 0), m["steel"], verts=14, rot=(0, math.pi / 2, 0), parent=light)
    cylinder(0.04, 0.006, (0.042, 0, 0), m["lamp"], verts=14, rot=(0, math.pi / 2, 0), parent=light)
    cylinder(0.004, 0.45, (x + 0.12, y + 0.12, z + 0.22), m["iron"], verts=4)


def castle():
    """The Modern castle is a concrete fortress: battered bunker walls on
    an octagon, gun ports in every face, a gun turret and an anti-aircraft
    mount on drums at the corners ringed with sandbags, a gated entrance
    between pillboxes with a boom gate and guard booth before it, a
    command block with a radar dome on its tower, a lattice watchtower,
    a helipad and the colours on a tall staff."""
    m = _mil(modern.mats())
    mdl.dirt_patch(2.0, 2.0, seed=61, mat=m["apron"])
    mb = MeshBuilder("fortress_detail")
    S, c, H, bat, T = 1.72, 0.52, 0.58, 0.12, 0.3
    outer = _octagon(S, c)
    top_out, normals = _inset(outer, bat)
    inner, _ = _inset(outer, T)
    lip_in, _ = _inset(outer, bat + 0.05)
    gx, gw = -0.1, 0.5
    n = len(outer)
    walls = MeshBuilder("walls")
    shades = [m["bunker"], tint(m["bunker"], 0.95), tint(m["bunker"], 1.05)]
    for i in range(n):
        j = (i + 1) % n
        nx, ny = normals[i]
        pieces = [(0.0, 1.0)]
        (ax, ay), (bx, by) = outer[i], outer[j]
        L = math.hypot(bx - ax, by - ay)
        if i == 0:
            g0 = (gx - gw / 2 - ax) / L
            g1 = (gx + gw / 2 - ax) / L
            pieces = [(0.0, g0), (g1, 1.0)]
        for t0, t1 in pieces:
            def at(poly, t, off):
                (px, py), (qx, qy) = poly[i], poly[j]
                if t in (0.0, 1.0):
                    return (px, py) if t == 0.0 else (qx, qy)
                bx_, by_ = ax + (bx - ax) * t, ay + (by - ay) * t
                return (bx_ - nx * off, by_ - ny * off)

            o0, o1 = at(outer, t0, 0.0), at(outer, t1, 0.0)
            i0, i1 = at(inner, t0, T), at(inner, t1, T)
            u0, u1 = at(top_out, t0, bat), at(top_out, t1, bat)
            b = [(*o0, 0.0), (*o1, 0.0), (*i1, 0.0), (*i0, 0.0)]
            t = [(*u0, H), (*u1, H), (*i1, H), (*i0, H)]
            walls.hexa(b + t, shades[i % 3])
            l0, l1 = at(lip_in, t0, bat + 0.05), at(lip_in, t1, bat + 0.05)
            b = [(*u0, H), (*u1, H), (*l1, H), (*l0, H)]
            walls.hexa(b + [(px, py, H + 0.06) for px, py, _ in b], m["dark_concrete"])
            # A footing course along the base.
            f0, f1 = (o0[0] + nx * 0.03, o0[1] + ny * 0.03), (o1[0] + nx * 0.03, o1[1] + ny * 0.03)
            b = [(*f0, 0.0), (*f1, 0.0), (*o1, 0.0), (*o0, 0.0)]
            walls.hexa(b + [(px, py, 0.05) for px, py, _ in b], m["dark_concrete"])
            # Gun ports along the face, and form-tie lines.
            seg_len = L * (t1 - t0)
            ports = max(1, int(seg_len / 0.6))
            for k in range(ports):
                tt = t0 + (t1 - t0) * (k + 0.5) / ports
                base = (ax + (bx - ax) * tt, ay + (by - ay) * tt)
                _gun_port(mb, m, base, (nx, ny), ((bx - ax) / L, (by - ay) / L), 0.34, H, bat)
    walls.finish()
    # Steps and doors on the inner faces the camera sees across the yard.
    for i, at_ in ((2, 0.62), (3, 0.5)):
        (ax, ay), (bx, by) = inner[i], inner[(i + 1) % n]
        nx, ny = normals[i]
        L = math.hypot(bx - ax, by - ay)
        dx, dy = (bx - ax) / L, (by - ay) / L
        ang = math.atan2(dy, dx)
        mx, my = ax + (bx - ax) * at_, ay + (by - ay) * at_
        mb.box((mx - nx * 0.006, my - ny * 0.006, 0.17), (0.14, 0.012, 0.3), m["door_steel"], rot=(0, 0, ang))
        mb.box((mx - nx * 0.012, my - ny * 0.012, 0.34), (0.18, 0.03, 0.03), m["dark_concrete"], rot=(0, 0, ang))
        mb.box((mx - nx * 0.03, my - ny * 0.03, 0.37), (0.05, 0.03, 0.02), m["lamp"], rot=(0, 0, ang))
        if i == 2:
            for k in range(9):
                f = (k + 1) / 9
                px, py = ax + dx * (0.1 + 0.045 * k) - nx * 0.09, ay + dy * (0.1 + 0.045 * k) - ny * 0.09
                mb.box((px, py, H * f / 2), (0.045, 0.16, H * f), m["concrete"], rot=(0, 0, ang))
            rx, ry = -nx * 0.17, -ny * 0.17
            mb.tube([(ax + dx * 0.08 + rx, ay + dy * 0.08 + ry, 0.12), (ax + dx * 0.5 + rx, ay + dy * 0.5 + ry, H + 0.12)], 0.006, m["steel"], sides=4)
            for f in (0.08, 0.29, 0.5):
                mb.box((ax + dx * f + rx, ay + dy * f + ry, H * (f - 0.08) / 0.42 / 2 + 0.06), (0.008, 0.008, H * (f - 0.08) / 0.42 + 0.12), m["steel"])

    # The courtyard floor.
    yard, _ = _inset(outer, T - 0.02)
    floor = MeshBuilder("yard")
    floor.loft([[(px, py, 0.0) for px, py in yard], [(px, py, GROUND) for px, py in yard]], m["tarmac"])
    floor.finish()

    # Drums at the corners with the guns on them, ringed with sandbags.
    for (px, py), kind in (((-1.36, -1.36), "turret"), ((1.36, -1.36), "aa")):
        r = 0.38
        cylinder(r, H + 0.06, (px, py, (H + 0.06) / 2), m["bunker"], verts=28)
        cylinder(r + 0.025, 0.05, (px, py, H + 0.06), m["dark_concrete"], verts=28)
        for k in range(3):
            a = math.atan2(py, px) + (k - 1) * 0.6
            _gun_port(mb, m, (px + r * math.cos(a), py + r * math.sin(a)), (math.cos(a), math.sin(a)), (-math.sin(a), math.cos(a)), 0.32, H, 0.001, w=0.12)
        if kind == "turret":
            _turret(m, px, py, H + 0.085, rot=math.radians(-130))
            sandbag_ring(m, px, py, r - 0.06, rows=2, z0=H + 0.085, gap=(math.radians(20), math.radians(70)), seed=11)
        else:
            _aa_mount(m, px, py, H + 0.085, rot=math.radians(-60))
            sandbag_ring(m, px, py, r - 0.06, rows=3, z0=H + 0.085, gap=(math.radians(110), math.radians(160)), seed=12)
            for k in range(3):
                ammo_crate(m, px + 0.12 + 0.02 * k, py + 0.1 - 0.06 * k, H + 0.085, rot=0.3)

    # The gate: two pillboxes over the wall, a beam with the team sign, a
    # sliding gate half open; outside, a boom gate, a guard booth and
    # barriers in a chicane.
    for s in (-1, 1):
        px = gx + s * (gw / 2 + 0.18)
        _slab(px - 0.18, px + 0.18, -S - 0.08, -S + 0.36, 0.0, 0.82, m["bunker"])
        _slab(px - 0.2, px + 0.2, -S - 0.1, -S + 0.38, 0.82, 0.88, m["dark_concrete"])
        pf = Wall("-y", -S - 0.08)
        pf.box(px, 0.6, 0.2, 0.045, 0.02, m["interior"], out=-0.008, bevel=False)
        pf.box(px, 0.645, 0.26, 0.025, 0.05, m["dark_concrete"])
        Wall("-x" if s < 0 else "+x", px + s * 0.18).box(-S + 0.1, 0.6, 0.16, 0.045, 0.02, m["interior"], out=-0.008, bevel=False)
        sandbags(m, [(px - 0.14, -S - 0.04), (px + 0.14, -S - 0.04), (px + 0.14, -S + 0.3)], rows=2, z0=0.88, seed=20 + s)
    _slab(gx - gw / 2 - 0.02, gx + gw / 2 + 0.02, -S - 0.06, -S + 0.3, 0.66, 0.78, m["bunker"])
    Wall("-y", -S - 0.06).box(gx, 0.72, gw - 0.04, 0.07, 0.012, m["team"], out=0.0, bevel=False)
    gate = MeshBuilder("gate")
    gl = 0.34
    gxc = gx + 0.05 + gl / 2
    gate.box((gxc, -S + 0.2, 0.3), (gl, 0.025, 0.04), m["steel"])
    gate.box((gxc, -S + 0.2, 0.04), (gl, 0.025, 0.04), m["steel"])
    for k in range(9):
        gate.box((gxc - gl / 2 + gl * (k + 0.5) / 9, -S + 0.2, 0.17), (0.012, 0.012, 0.28), m["steel"])
    gate.box((gxc - gl / 2 + 0.02, -S + 0.2, 0.17), (0.03, 0.03, 0.3), m["team"])
    gate.finish()
    _slab(gx - gw / 2 + 0.02, gx + gw / 2 - 0.02, -2.0, -S + 0.2, 0.0, GROUND + 0.002, m["tarmac"], bevel=False)
    barrier_arm(m, gx - gw / 2 - 0.06, -1.9, rot=0.0, length=gw + 0.02)
    guard_booth(m, 0.74, -1.88, rot=0.0, door="-x")
    for x in (-0.62, -0.9):
        jersey(mb, m, x, -1.9, rot=0.0, length=0.26)

    # The command block: battered plinth, slit windows, armoured door
    # behind a blast wall, the radar tower and aerials on its roof.
    kx0, kx1, ky0, ky1, kh = -0.55, 1.22, 0.02, 1.32, 1.12
    b = [(kx0 - 0.08, ky0 - 0.08, 0.0), (kx1 + 0.08, ky0 - 0.08, 0.0), (kx1 + 0.08, ky1 + 0.08, 0.0), (kx0 - 0.08, ky1 + 0.08, 0.0)]
    t = [(kx0, ky0, 0.26), (kx1, ky0, 0.26), (kx1, ky1, 0.26), (kx0, ky1, 0.26)]
    mb.hexa(b + t, m["dark_concrete"])
    _slab(kx0, kx1, ky0, ky1, 0.2, kh, tint(m["concrete"], 0.82))
    kf, kl = Wall("-y", ky0), Wall("-x", kx0)
    for wall, a, b_ in ((kf, kx0, kx1), (kl, ky0, ky1), (Wall("+y", ky1), kx0, kx1), (Wall("+x", kx1), ky0, ky1)):
        for z in (0.52, 0.86):
            nwin = int((b_ - a) / 0.3)
            for k in range(nwin):
                u = a + (b_ - a) * (k + 0.5) / nwin
                if wall is kf and abs(u - 0.0) < 0.2 and z < 0.6:
                    continue
                wall.box(u, z, 0.12, 0.06, 0.02, m["lit"] if (k * 7 + int(z * 10)) % 5 == 0 else m["interior"], out=-0.008, bevel=False)
                wall.mbox(mb, u, z + 0.05, 0.18, 0.025, 0.04, m["dark_concrete"])
        wall.box((a + b_) / 2, 0.7, b_ - a + 0.02, 0.03, 0.015, m["dark_concrete"], bevel=False)
    modern.flat_roof(m, kx0, kx1, ky0, ky1, kh, seed=9, units=1)
    modern.sign(m, kf, 0.55, kh - 0.1, w=0.8, h=0.07)
    kf.box(0.0, 0.42, 0.18, 0.34, 0.02, m["door_steel"], out=-0.004, bevel=False)
    kf.box(0.0, 0.42, 0.21, 0.37, 0.012, m["team"], out=-0.008, bevel=False)
    kf.box(0.0, 0.64, 0.08, 0.03, 0.03, m["lamp"], out=0.0, bevel=False)
    for k, d in enumerate((0.24, 0.16, 0.08)):
        _slab(-0.16, 0.16, ky0 - 0.08 - d, ky0 - 0.08, 0.0, 0.07 + 0.065 * k, m["concrete"])
    _slab(-0.32, 0.32, ky0 - 0.52, ky0 - 0.42, 0.0, 0.42, m["concrete"])
    _slab(-0.34, 0.34, ky0 - 0.54, ky0 - 0.4, 0.42, 0.45, m["dark_concrete"])
    _radar(m, 0.86, 0.98, kh, h=1.35, r=0.15, dome=0.3)
    # A sandbagged lookout on the roof's front corner, a ladder up the side.
    sandbags(m, [(kx0 + 0.08, ky0 + 0.42), (kx0 + 0.08, ky0 + 0.08), (kx0 + 0.42, ky0 + 0.08)], rows=3, z0=kh + 0.04, seed=41)
    cylinder(0.006, 0.18, (kx0 + 0.2, ky0 + 0.2, kh + 0.13), m["iron"], verts=5)
    _ladder(mb, m, (kx1 + 0.015, 0.6), 0.26, kh + 0.12, axis="y", w=0.07)
    for k in range(3):
        Wall("-x", kx0).mbox(mb, ky0 + 0.15 + 0.5 * k, (0.26 + kh) / 2, 0.02, kh - 0.26, 0.02, m["steel"])
    cylinder(0.008, 0.9, (-0.38, 0.62, kh + 0.45), m["steel"], verts=5)
    for dz in (0.4, 0.6, 0.8):
        box((0.14, 0.006, 0.006), (-0.38, 0.62, kh + dz), m["steel"], bevel=False)
    dish = _root(0.2, 1.08, kh + 0.06, math.radians(-150))
    box((0.04, 0.04, 0.12), (0, 0, 0.06), m["steel"], parent=dish)
    cylinder(0.12, 0.05, (0.0, 0, 0.16), m["radome"], verts=20, radius_top=0.025, rot=(0, math.radians(-60), 0), parent=dish)
    cylinder(0.004, 0.12, (0.05, 0, 0.2), m["steel"], verts=4, rot=(0, math.radians(30), 0), parent=dish)

    # The watchtower in the far left corner, and the colours.
    _watchtower(m, -1.0, 1.0, h=1.95)
    modern.flagpole(m, -0.9, -0.05, h=2.3, w=0.52, fh=0.3)
    cylinder(0.12, 0.05, (-0.9, -0.05, 0.025), m["concrete"], verts=16)

    # The yard: a helipad, a utility vehicle, boxes and drums, sandbags.
    hx, hy, hr = 0.62, -0.78, 0.38
    hp = MeshBuilder("helipad")
    nseg = 40
    for k in range(nseg):
        a0, a1 = 2 * math.pi * k / nseg, 2 * math.pi * (k + 1) / nseg
        _seg(hp, (hx + hr * math.cos(a0), hy + hr * math.sin(a0)), (hx + hr * math.cos(a1), hy + hr * math.sin(a1)), GROUND + 0.002, 0.03, 0.004, m["tarmac_line"])
    for s in (-1, 1):
        _seg(hp, (hx + s * 0.1, hy - 0.15), (hx + s * 0.1, hy + 0.15), GROUND + 0.002, 0.04, 0.004, m["tarmac_line"])
    _seg(hp, (hx - 0.1, hy), (hx + 0.1, hy), GROUND + 0.002, 0.04, 0.004, m["tarmac_line"])
    hp.finish()
    for k in range(6):
        a = 2 * math.pi * k / 6
        cylinder(0.014, 0.012, (hx + (hr + 0.08) * math.cos(a), hy + (hr + 0.08) * math.sin(a), GROUND + 0.004), m["lamp"], verts=8)
    jeep(m, -0.95, -0.82, rot=math.radians(60))
    crate_stack(m, -1.18, 0.35, rot=math.pi / 2, layout=((0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1)), seed=6)
    drums(m, -1.18, 0.66, (m["olive"], m["fuel_red"], m["olive"]), seed=7)
    mb.finish()


# The naval yard ---------------------------------------------------------------


def _resample(pts, n):
    """`n` points evenly spaced along the polyline `pts`."""
    d = [0.0]
    for a, b in zip(pts, pts[1:]):
        d.append(d[-1] + math.hypot(b[0] - a[0], b[1] - a[1]))
    out = []
    for k in range(n):
        s = d[-1] * k / (n - 1)
        for i in range(len(pts) - 1):
            if d[i] <= s <= d[i + 1] + 1e-9:
                f = (s - d[i]) / max(d[i + 1] - d[i], 1e-9)
                out.append((pts[i][0] + (pts[i + 1][0] - pts[i][0]) * f, pts[i][1] + (pts[i + 1][1] - pts[i][1]) * f))
                break
    return out


def _hull_section(b, top, r):
    """One side of a hull section, deck edge to keel (y, z), for half
    beam `b` (at the waterline; the deck flares out a little), depth `top`
    and bilge radius `r`."""
    pts = [(b * 1.04, top), (b, top * 0.6), (b, r)]
    for k in range(1, 4):
        a = math.pi / 2 * k / 4
        pts.append((b - r + r * math.cos(a), r - r * math.sin(a)))
    pts.append((b - r, 0.0))
    pts.append((0.0, 0.0))
    return pts


def steel_hull(m, length, beam, depth, parent, wl=0.4, n=24, deck=True):
    """A steel hull, bow toward +X, keel at Z = 0: flat sides, a round
    bilge, a fine flared bow and a transom; grey topsides over a black
    boot top and red antifouling below `wl` (a share of the depth)."""
    stations = []
    for i in range(n + 1):
        u = -1.0 + 2.0 * i / n
        half = beam / 2
        if u > 0.15:
            half *= math.sqrt(max(0.0, 1.0 - ((u - 0.15) / 0.85) ** 2))
        elif u < -0.85:
            half *= 0.86 + 0.14 * (u + 1.0) / 0.15
        half = max(half, 0.006)
        top = depth + 0.05 * max(0.0, u) ** 2 * depth * 3
        keel = 0.0 if u < 0.75 else depth * 0.3 * ((u - 0.75) / 0.25) ** 2
        if u < -0.8:
            keel = depth * 0.12 * ((-0.8 - u) / 0.2)
        stations.append((u * length / 2, half, top, keel))
    rings_full, rings_low, rings_band = [], [], []
    for x, half, top, keel in stations:
        r = min(half, depth) * 0.35
        side = _hull_section(half, top - keel, r)
        side = [(y, z + keel) for y, z in side]
        pts = _resample(side, 9)
        full = pts + [(-y, z) for y, z in reversed(pts[:-1])]
        rings_full.append([(x, y, z) for y, z in full])
        cut = depth * wl
        low = [(y, z) for y, z in side if z <= cut]
        if len(low) < 2 or keel >= cut:
            low = [(0.004, keel + 0.002), (0.0, keel)]
        else:
            # Where the side crosses the waterline.
            for (ya, za), (yb, zb) in zip(side, side[1:]):
                if za >= cut >= zb:
                    f = (za - cut) / max(za - zb, 1e-9)
                    low = [(ya + (yb - ya) * f, cut)] + low
                    break
        lp = _resample(low, 7)
        lp = [(y * 1.012 + (0.002 if y > 0 else 0), z - 0.001) for y, z in lp]
        xl = x - 0.003 if x == stations[0][0] else x + 0.003 if x == stations[-1][0] else x
        rings_low.append([(xl, y, z) for y, z in lp + [(-y, z) for y, z in reversed(lp[:-1])]])
        bh = cut + 0.03
        hb = half * 1.012 + 0.002
        if keel < cut:
            rings_band.append([(x, hb, cut - 0.004), (x, hb, bh), (x, -hb, bh), (x, -hb, cut - 0.004)])
        else:
            rings_band.append([(x, 0.003, keel), (x, 0.003, keel + 0.002), (x, -0.003, keel + 0.002), (x, -0.003, keel)])
    mb = MeshBuilder("hull")
    mb.loft(rings_full, m["hull_grey"], smooth=True)
    mb.loft(rings_low, m["antifoul"], smooth=True)
    mb.loft(rings_band, m["boot_top"], smooth=False)
    if deck and length > 1.5:
        for s in (-1, 1):
            ax_ = length / 2 * 0.62
            half, top = stations[0][1], depth
            for st in stations:
                if st[0] >= ax_:
                    half, top = st[1], st[2]
                    break
            y = s * (half * 1.02 + 0.004)
            mb.box((ax_, y, top - 0.08), (0.07, 0.008, 0.06), m["boot_top"], rot=(0, 0, -s * 0.25))
            mb.box((ax_ - 0.005, y + s * 0.004, top - 0.09), (0.05, 0.01, 0.045), m["iron"], rot=(0, 0, -s * 0.25))
            for k in range(5):
                px = -length / 2 * 0.5 + k * 0.12
                hb_ = beam / 2 + 0.002
                mb.box((px, s * hb_, depth * 0.78), (0.022, 0.006, 0.022), m["boot_top"])
    if deck:
        # A flat deck plate inside a gunwale on each side.
        plate, guns = [], {1: [], -1: []}
        for x, half, top, keel in stations:
            e = half * 1.04
            plate.append([(x, e * 0.97, top - 0.012), (x, e * 0.97, top + 0.003), (x, -e * 0.97, top + 0.003), (x, -e * 0.97, top - 0.012)])
            for s in (1, -1):
                guns[s].append([(x, s * (e + 0.003), top - 0.02), (x, s * (e + 0.003), top + 0.014), (x, s * (e - 0.012), top + 0.014), (x, s * (e - 0.012), top - 0.02)])
        mb.loft(plate, m["deck_grey"])
        for s in (1, -1):
            mb.loft(guns[s], m["hull_grey"])
    mb.finish(parent=parent)
    return stations


def _half_at(stations, x):
    """The hull's half beam and deck height at `x`."""
    for a, b in zip(stations, stations[1:]):
        if a[0] <= x <= b[0]:
            f = (x - a[0]) / max(b[0] - a[0], 1e-9)
            return a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f
    return stations[-1][1], stations[-1][2]


def _patrol_boat(m, x, y, rot=0.0):
    """A small grey patrol boat afloat: hull, a wheelhouse with a mast and
    radar, a gun forward and the team colour on its band and ensign."""
    root = _root(x, y, 0.0, rot)
    stations = steel_hull(m, 1.0, 0.28, 0.12, root, wl=0.0, n=16)
    deck_z = 0.12
    mb = MeshBuilder("patrol_boat")
    mb.box((-0.08, 0, deck_z + 0.07), (0.28, 0.18, 0.14), m["hull_grey"])
    mb.box((0.02, 0, deck_z + 0.18), (0.1, 0.17, 0.08), m["hull_grey"])
    mb.box((0.075, 0, deck_z + 0.18), (0.006, 0.15, 0.05), m["curtain"])
    for s in (-1, 1):
        mb.box((0.02, s * 0.087, deck_z + 0.18), (0.08, 0.004, 0.04), m["curtain"])
        mb.box((-0.08, s * 0.092, deck_z + 0.1), (0.22, 0.004, 0.02), m["team"])
    mb.box((0.02, 0, deck_z + 0.225), (0.12, 0.19, 0.012), m["deck_grey"])
    mb.tube([(-0.02, 0, deck_z + 0.23), (-0.02, 0, deck_z + 0.42)], 0.008, m["hull_grey"], sides=6)
    mb.box((-0.02, 0, deck_z + 0.36), (0.008, 0.12, 0.008), m["hull_grey"])
    mb.box((-0.02, 0, deck_z + 0.42), (0.03, 0.1, 0.012), m["steel"])
    mb.box((0.3, 0, deck_z + 0.04), (0.06, 0.06, 0.05), m["hull_grey"])
    mb.tube([(0.32, 0, deck_z + 0.05), (0.44, 0, deck_z + 0.07)], 0.008, m["hull_grey"], sides=6)
    mb.tube([(-0.48, 0, deck_z + 0.02), (-0.5, 0, deck_z + 0.2)], 0.004, m["steel"], sides=4)
    mb.box((-0.5, 0.04, deck_z + 0.17), (0.004, 0.07, 0.045), m["team"])
    for k in range(7):
        u = -0.42 + 0.14 * k
        half, top = _half_at(stations, u)
        for s in (-1, 1):
            mb.box((u, s * (half * 1.04 - 0.008), top + 0.04), (0.006, 0.006, 0.05), m["steel"])
    rail = [(-0.42 + 0.14 * k, *_half_at(stations, -0.42 + 0.14 * k)) for k in range(7)]
    for s in (-1, 1):
        mb.tube([(u, s * (h * 1.04 - 0.008), t + 0.065) for u, h, t in rail], 0.004, m["steel"], sides=4)
    mb.finish(parent=root)
    return root


def dockyard():
    """A Modern naval yard, water toward +X: a concrete quay with mooring
    bollards and fenders, a slipway down into the water with a grey hull
    on its keel blocks under a goliath gantry crane lifting a deckhouse
    on, a concrete pier with a patrol boat alongside, shipping containers
    (one in the team colour), a two-storey yard office with the colours,
    steel plates, gas bottles and floodlights."""
    m = _mil(modern.mats())
    mdl.dirt_patch(1.5, 1.5, seed=101, mat=m["apron"])
    mb = MeshBuilder("yard_detail")
    qx = 1.5  # the quay's face, over the water
    sy, sw = 0.35, 0.5  # the slipway's centre line and half width

    # The quay: a capping beam along the edge with a painted line, fenders
    # down its face, bollards along its top; gaps where the slipway goes.
    for ya, yb in ((-1.5, sy - sw), (sy + sw, 1.5)):
        _slab(qx - 0.22, qx, ya, yb, 0.0, 0.1, m["concrete"])
        _seg(mb, (qx - 0.05, ya + 0.02), (qx - 0.05, yb - 0.02), 0.1015, 0.025, 0.003, m["yellow"])
        k = ya + 0.12
        while k < yb - 0.08:
            mb.box((qx + 0.018, k, 0.05), (0.036, 0.07, 0.09), m["rubber"])
            k += 0.34
        Wall("-x", qx - 0.22).box((ya + yb) / 2, 0.05, yb - ya, 0.1, 0.004, m["dark_concrete"], out=0.0, bevel=False)
    for y in (-1.3, -0.55, 1.05, 1.4):
        _mooring_bollard(m, qx - 0.1, y, 0.1)
    for y in (-0.92, 1.25):
        _ladder(mb, m, (qx + 0.012, y), 0.0, 0.11, axis="y", w=0.06)

    # The slipway: a concrete ramp to the quay, then rails on piers out
    # over the water, keel blocks along it.
    sx0, sx1, sx2 = -0.45, qx, 3.15
    b = [(sx0, sy - sw + 0.04, 0.0), (sx1, sy - sw + 0.04, 0.0), (sx1, sy + sw - 0.04, 0.0), (sx0, sy + sw - 0.04, 0.0)]
    t = [(sx0, sy - sw + 0.04, 0.06), (sx1, sy - sw + 0.04, 0.012), (sx1, sy + sw - 0.04, 0.012), (sx0, sy + sw - 0.04, 0.06)]
    mb.hexa(b + t, m["dark_concrete"])
    for s in (-1, 1):
        mb.tube([(sx0, sy + s * 0.2, 0.066), (sx2, sy + s * 0.2, 0.02)], 0.012, m["steel"], sides=4)
        x = qx + 0.2
        while x < sx2:
            z = 0.066 - 0.046 * (x - sx0) / (sx2 - sx0)
            cylinder(0.03, z, (x, sy + s * 0.2, z / 2), m["concrete"], verts=10)
            x += 0.32
    x = qx + 0.2
    while x < sx2:
        z = 0.066 - 0.046 * (x - sx0) / (sx2 - sx0)
        mb.box((x, sy, z - 0.008), (0.04, 0.46, 0.022), m["concrete"])
        x += 0.32
    # The hull on its blocks, bow to the water, with a staging along it.
    hl, hb, hd = 2.3, 0.58, 0.36
    hx = 1.25
    tilt = math.atan2(0.046, sx2 - sx0)
    hull = _root(hx, sy, 0.0, 0.0)
    hull.location.z = 0.066 - 0.046 * (hx - sx0) / (sx2 - sx0) + 0.07
    hull.rotation_euler = (0, tilt, 0)
    steel_hull(m, hl, hb, hd, hull, wl=0.42, n=28)
    for k in range(7):
        bx = -hl / 2 + 0.2 + k * (hl - 0.5) / 6
        box((0.08, 0.16, 0.08), (bx, 0, -0.04), m["timber"], parent=hull)
        if hx + bx < qx - 0.1:
            for s in (-1, 1):
                stretch(rod(0.01, m["steel"], parent=hull), (bx, s * (hb / 2 + 0.1), -0.07), (bx, s * (hb / 2 - 0.01), 0.07))
    deck = MeshBuilder("hull_deck")
    deck.box((-0.3, 0, hd + 0.01), (0.9, hb * 0.9, 0.02), m["deck_grey"])
    for k in range(4):
        deck.box((-0.6 + 0.28 * k, 0, hd + 0.04), (0.012, hb * 0.86, 0.05), m["hull_grey"])
    deck.box((0.7, 0, hd + 0.06), (0.12, 0.12, 0.06), m["hull_grey"])
    deck.box((-1.05, 0, hd + 0.08), (0.18, hb * 0.7, 0.12), m["hull_grey"])
    deck.finish(parent=hull)
    for s in (-1, 1):
        stage = MeshBuilder("staging")
        yy = sy + s * (hb / 2 + 0.1)
        for k in range(5):
            px = hx - 0.95 + k * 0.4
            if px > qx - 0.05:
                continue
            for dy in (-0.04, 0.04):
                stage.box((px, yy + dy, 0.22), (0.01, 0.01, 0.44), m["steel"])
        stage.box((min(hx, qx - 0.05) - 0.45, yy, 0.22), (0.95, 0.1, 0.012), m["wood"])
        stage.box((min(hx, qx - 0.05) - 0.45, yy, 0.43), (0.95, 0.1, 0.012), m["wood"])
        stage.box((min(hx, qx - 0.05) - 0.45, yy + s * 0.05, 0.5), (0.95, 0.006, 0.006), m["yellow"])
        stage.finish()

    # The goliath crane straddling the slipway on rails, lifting a
    # deckhouse block on.
    gx, gz = 0.55, 1.55
    gy0, gy1 = sy - sw - 0.1, sy + sw + 0.1
    for gy in (gy0, gy1):
        mb.box((0.4, gy, 0.008), (1.7, 0.05, 0.016), m["steel"])
        for s in (-1, 1):
            mb.tube([(gx + s * 0.28, gy, 0.08), (gx + s * 0.05, gy, gz - 0.06)], 0.03, m["yellow"], sides=6)
            mb.box((gx + s * 0.28, gy, 0.05), (0.12, 0.08, 0.08), m["yellow"])
            cylinder(0.03, 0.05, (gx + s * 0.28, gy, 0.03), m["iron"], verts=10, rot=(math.pi / 2, 0, 0))
        mb.box((gx, gy, 0.05), (0.5, 0.05, 0.04), m["yellow"])
        mb.box((gx, gy, gz * 0.5), (0.32, 0.03, 0.03), m["yellow"])
        _ladder(mb, m, (gx + 0.0, gy + (0.04 if gy > sy else -0.04)), 0.1, gz - 0.1, axis="x", w=0.07)
    mb.box((gx, sy, gz), (0.16, gy1 - gy0 + 0.24, 0.14), m["yellow"])
    for s in (-1, 1):
        mb.box((gx + s * 0.081, sy - 0.15, gz), (0.004, 0.45, 0.08), m["team"])
        mb.box((gx + s * 0.081, sy + 0.3, gz), (0.004, 0.012, 0.12), m["yellow"])
    _railing(mb, m, [(gx - 0.08, gy0 - 0.12), (gx - 0.08, gy1 + 0.12)], gz + 0.07, h=0.06)
    _railing(mb, m, [(gx + 0.08, gy0 - 0.12), (gx + 0.08, gy1 + 0.12)], gz + 0.07, h=0.06)
    mb.box((gx, sy + 0.1, gz + 0.1), (0.2, 0.16, 0.06), m["steel"])
    mb.box((gx + 0.11, gy1 + 0.02, gz - 0.16), (0.12, 0.12, 0.12), m["yellow"])
    for s in (-1, 1):
        mb.box((gx + 0.11 + s * 0.061, gy1 + 0.02, gz - 0.15), (0.004, 0.09, 0.06), m["curtain"])
    mb.box((gx + 0.11, gy1 - 0.041, gz - 0.15), (0.09, 0.004, 0.06), m["curtain"])
    hz = 0.98
    for dx in (-0.03, 0.03):
        mb.box((gx + dx, sy + 0.1, (gz + hz) / 2), (0.004, 0.004, gz - hz), m["iron"])
    mb.box((gx, sy + 0.1, hz), (0.07, 0.06, 0.05), m["yellow"])
    for sx in (-1, 1):
        for sy_ in (-1, 1):
            mb.tube([(gx, sy + 0.1, hz - 0.02), (gx + sx * 0.14, sy + 0.1 + sy_ * 0.1, hz - 0.16)], 0.003, m["iron"], sides=4)
    blk = (gx, sy + 0.1, hz - 0.24)
    mb.box(blk, (0.32, 0.24, 0.16), m["hull_grey"])
    mb.box((blk[0], blk[1], blk[2] + 0.085), (0.34, 0.26, 0.012), m["deck_grey"])
    for s in (-1, 1):
        mb.box((blk[0] + s * 0.161, blk[1], blk[2] + 0.02), (0.004, 0.2, 0.05), m["curtain"])
        mb.box((blk[0], blk[1] + s * 0.121, blk[2] + 0.02), (0.28, 0.004, 0.05), m["curtain"])

    # The pier, a patrol boat alongside it.
    py, pw, pz = -1.12, 0.4, 0.11
    _slab(qx - 0.05, 3.15, py - pw / 2, py + pw / 2, pz - 0.035, pz, m["concrete"])
    x = qx + 0.25
    while x < 3.15:
        for s in (-1, 1):
            cylinder(0.035, pz - 0.035, (x, py + s * (pw / 2 - 0.05), (pz - 0.035) / 2), m["concrete"], verts=10)
        mb.box((x, py, pz - 0.05), (0.06, pw - 0.04, 0.03), m["concrete"])
        x += 0.42
    for s in (-1, 1):
        _seg(mb, (qx + 0.05, py + s * (pw / 2 - 0.025)), (3.1, py + s * (pw / 2 - 0.025)), pz + 0.0015, 0.02, 0.003, m["yellow"])
        k = qx + 0.2
        while k < 3.1:
            mb.box((k, py + s * (pw / 2 + 0.015), pz - 0.04), (0.08, 0.03, 0.07), m["rubber"])
            k += 0.36
    for x in (1.95, 2.55, 3.05):
        _mooring_bollard(m, x, py + 0.13, pz)
    _mooring_bollard(m, 3.05, py - 0.13, pz)
    modern.street_light(m, 3.08, py - 0.16, h=0.75, turn=math.radians(90))
    cylinder(0.014, 1.0, (2.98, py - 0.14, pz + 0.5), m["mullion"], verts=8)
    box((0.012, 0.3, 0.18), (2.98, py - 0.14 + 0.16, pz + 0.88), m["team"], bevel=False)
    _life_ring(m, 2.2, py - 0.15, rot=math.pi, z=pz)
    _ladder(mb, m, (3.165, py), 0.0, pz, axis="y", w=0.06)
    _patrol_boat(m, 2.45, -0.72, rot=math.radians(180))
    stretch(rod(0.004, m["rope"]), (2.9, -0.76, 0.17), (3.05, py + 0.13, pz + 0.08))
    stretch(rod(0.004, m["rope"]), (2.02, -0.78, 0.17), (1.95, py + 0.13, pz + 0.08))

    # Containers on the land side, one in the team colour.
    container(m, -1.12, -1.28, 0.0, 0.0, m["cont_red"], doors="-x")
    container(m, -1.12, -1.28, 0.26, 0.0, m["team"], doors="-x")
    container(m, -1.12, -0.98, 0.0, 0.0, m["cont_blue"], doors="-x")
    container(m, -0.42, -1.28, 0.0, 0.03, m["cont_green"], doors="+x")
    container(m, -1.35, 1.25, 0.0, math.pi / 2, m["cont_grey"], doors="+x", length=0.48)
    container(m, -1.05, 1.25, 0.0, math.pi / 2, m["cont_blue"], doors="-x", length=0.48)
    forklift(m, 0.05, -0.85, rot=math.radians(170), lift=0.05)
    drums(m, 0.4, -1.32, (m["fuel_red"], m["olive"], m["fuel_red"], m["fuel_red"]), seed=3)
    crate_stack(m, 0.75, -1.3, rot=0.1, layout=((0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1)), seed=4)

    # The yard office at the head of the slipway: two storeys, glazed all
    # round, an outside stair, a team sign and the colours.
    ox0, ox1, oy0, oy1, oh = -1.48, -0.66, -0.2, 0.62, 0.74
    _slab(ox0 - 0.02, ox1 + 0.02, oy0 - 0.02, oy1 + 0.02, 0.0, 0.05, m["dark_concrete"])
    _slab(ox0, ox1, oy0, oy1, 0.05, oh, m["render"])
    mid = 0.4
    for side, plane, a, b in (("-x", ox0, oy0, oy1), ("+x", ox1, oy0, oy1), ("-y", oy0, ox0, ox1), ("+y", oy1, ox0, ox1)):
        w = Wall(side, plane)
        w.box((a + b) / 2, mid, b - a + 0.025, 0.04, 0.02, m["concrete"])
        if side == "+x":
            modern.ribbon_windows(m, w, 0.32, b - 0.08, 0.24, h=0.16, panes=3)
        else:
            modern.ribbon_windows(m, w, a + 0.08, b - 0.08, 0.24, h=0.16, panes=5, lit=(1,) if side in ("-x", "+y") else ())
        a_up = a + 0.22 if side == "-y" else a + 0.08
        modern.ribbon_windows(m, w, a_up, b - 0.08, 0.58, h=0.16, panes=4 if side == "-y" else 5, lit=(3,) if side in ("-y", "+x") else ())
    modern.flat_roof(m, ox0, ox1, oy0, oy1, oh, seed=7, units=1)
    Wall("+x", ox1).box(0.2, 0.17, 0.14, 0.26, 0.02, m["door_steel"], out=-0.004, bevel=False)
    modern.sign(m, Wall("-x", ox0), (oy0 + oy1) / 2, oh - 0.06, w=0.6, h=0.06)
    modern.sign(m, Wall("+x", ox1), (oy0 + oy1) / 2, oh - 0.06, w=0.6, h=0.06)
    # The outside stair up the -Y end to a door on the upper floor.
    for k in range(8):
        f = (k + 0.5) / 8
        mb.box((ox1 - 0.08 - f * 0.55, oy0 - 0.09, mid * f), (0.05, 0.13, 0.01), m["steel"])
    for s in (-1, 1):
        mb.tube([(ox1 - 0.06, oy0 - 0.09 + s * 0.065, 0.0), (ox1 - 0.66, oy0 - 0.09 + s * 0.065, mid)], 0.006, m["steel"], sides=4)
    mb.tube([(ox1 - 0.06, oy0 - 0.155, 0.1), (ox1 - 0.66, oy0 - 0.155, mid + 0.1)], 0.005, m["steel"], sides=4)
    _slab(ox0 + 0.02, ox0 + 0.2, oy0 - 0.17, oy0, mid - 0.015, mid, m["steel"], bevel=False)
    Wall("-y", oy0).box(ox0 + 0.11, mid + 0.15, 0.11, 0.28, 0.02, m["door_steel"], out=-0.006, bevel=False)
    _railing(mb, m, [(ox0 + 0.02, oy0), (ox0 + 0.02, oy0 - 0.17), (ox0 + 0.2, oy0 - 0.17)], mid)
    modern.flagpole(m, -1.42, 0.85, h=1.3, w=0.34, fh=0.2)

    # Steel plates, gas bottles, a welding set and lights about the yard.
    for x in (-0.25, 0.0, 0.25):
        box((0.04, 0.32, 0.03), (x, 1.24, 0.015), m["timber"])
    for k in range(5):
        _slab(-0.35 + 0.006 * k, 0.35 + 0.006 * k, 1.1, 1.38, 0.03 + 0.018 * k, 0.046 + 0.018 * k, tint(m["steel"], 0.9 + 0.04 * (k % 2)), bevel=False)
    _gas_bottles(m, 0.55, 1.36, n=5, seed=9)
    box((0.12, 0.08, 0.1), (0.7, 1.15, 0.05), m["yellow"])
    for k in range(3):
        box((0.11, 0.004, 0.012), (0.7, 1.108, 0.03 + k * 0.025), m["boot_top"], bevel=False)
    light_mast(m, 1.2, 1.38, h=1.25, turn=math.radians(-135))
    light_mast(m, 1.22, -1.45, h=1.25, turn=math.radians(150))
    light_mast(m, -0.6, 1.4, h=1.15, turn=math.radians(-90), lamps=2)
    _life_ring(m, qx - 0.28, 1.2, rot=math.pi / 2)
    _life_ring(m, qx - 0.28, -0.32, rot=math.pi / 2)
    mb.finish()
