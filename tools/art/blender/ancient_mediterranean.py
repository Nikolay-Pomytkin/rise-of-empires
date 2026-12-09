"""Antiquity's Mediterranean buildings (the Greek, Roman and Spanish empires in the
Ancient and Classical Ages): the classical world, in pale limestone and
marble, warm stucco over a Pompeian-red dado, red terracotta tiles on
low-pitched gables with pediments and antefixes, Doric, Ionic and
Corinthian orders, bronze doors and fittings. Team colour goes on the
painted tympana and friezes, door curtains, awnings, banners, standards
and shields.

`render_all` registers each builder here under its building's name with
the culture's suffix and the era's key (`town_center_mediterranean_ancient`).
See `render_all.py`, "Eras".
"""

import math
import random

import fields
import models as mdl
from kit import (
    MeshBuilder,
    Wall,
    _cut_holes,
    box,
    cylinder,
    lumpy,
    masonry,
    paint,
    ring,
    sphere,
    tiled_gable,
    tiled_hip,
    tiled_lean_to,
    tint,
)

# Every look's height and portrait framing, named with the culture's suffix so
# the other cultures' modules in the era never change them.
TOPS = {
    "town_center_mediterranean": 3.55,
    "barracks_mediterranean": 2.2,
    "stable_mediterranean": 1.9,
    "siege_factory_mediterranean": 2.25,
    "farm_mediterranean": 1.15,
    "lumber_camp_mediterranean": 1.2,
    "mine_mediterranean": 1.6,
    "library_mediterranean": 2.9,
    "granary_mediterranean": 1.45,
    "lumber_mill_mediterranean": 1.3,
    "smelter_mediterranean": 1.6,
    "market_mediterranean": 2.3,
    "temple_mediterranean": 3.0,
    "university_mediterranean": 2.4,
}
PORTRAIT_FRAMING = {
    "town_center_mediterranean": ((0, 0, 1.45), 5.8),
    "barracks_mediterranean": ((0, 0, 0.85), 4.2),
    "stable_mediterranean": ((0, 0, 0.55), 4.0),
    "siege_factory_mediterranean": ((0, 0, 0.75), 4.1),
    "farm_mediterranean": ((0, 0, 0.25), 3.6),
    "lumber_camp_mediterranean": ((0, 0, 0.42), 2.4),
    "mine_mediterranean": ((0, 0, 0.45), 2.4),
    "library_mediterranean": ((0, 0, 1.1), 3.9),
    "granary_mediterranean": ((0, 0, 0.5), 2.4),
    "lumber_mill_mediterranean": ((0, 0, 0.45), 2.4),
    "smelter_mediterranean": ((0, 0, 0.55), 2.4),
    "market_mediterranean": ((0, 0, 0.8), 4.2),
    "temple_mediterranean": ((0, 0, 1.25), 4.6),
    "university_mediterranean": ((0.1, 0.1, 0.9), 4.3),
}


def mats():
    """The buildings' palette plus Antiquity's own materials, named
    `anc_med_*`: `kit.paint` keeps one material per name."""
    m = mdl.BM()
    m.update(
        {
            "lime": paint("anc_med_limestone", (0.8, 0.73, 0.59), (0.64, 0.57, 0.44), scale=6),
            "marble": paint("anc_med_marble", (0.95, 0.93, 0.88), (0.8, 0.78, 0.72), scale=5),
            "stucco": paint("anc_med_stucco", (0.9, 0.74, 0.52), (0.78, 0.6, 0.4), scale=4),
            "ochre": paint("anc_med_ochre", (0.85, 0.62, 0.35), (0.68, 0.47, 0.24), scale=4),
            "red": paint("anc_med_red", (0.56, 0.14, 0.09), (0.4, 0.08, 0.05), scale=5),
            "terra": paint("anc_med_terracotta", (0.7, 0.29, 0.15), (0.5, 0.18, 0.09), scale=5),
            "clay": paint("anc_med_clay", (0.74, 0.46, 0.29), (0.56, 0.32, 0.19), scale=6),
            "bronze": paint("anc_med_bronze", (0.66, 0.46, 0.22), (0.42, 0.27, 0.12), roughness=0.38, metallic=0.75, scale=6),
            "verdigris": paint("anc_med_verdigris", (0.38, 0.58, 0.5), (0.22, 0.4, 0.34), scale=6),
            "sand": paint("anc_med_sand", (0.62, 0.47, 0.28), (0.5, 0.37, 0.2), scale=7),
            "pave": paint("anc_med_paving", (0.4, 0.36, 0.3), (0.31, 0.27, 0.22), scale=7),
            "dark": paint("anc_med_dark", (0.08, 0.065, 0.055), (0.04, 0.035, 0.03)),
            "beam": paint("anc_med_beam", (0.44, 0.3, 0.18), (0.29, 0.19, 0.11), scale=10),
            "glyph": paint("anc_med_glyph", (0.14, 0.15, 0.2), (0.08, 0.08, 0.11), scale=5),
            "charcoal": paint("anc_med_charcoal", (0.12, 0.11, 0.1), (0.05, 0.05, 0.05), scale=9),
            "water": paint("anc_med_water", (0.3, 0.5, 0.54), (0.18, 0.34, 0.4), scale=4, roughness=0.15),
        }
    )
    m["fire"], m["hot"] = mdl._glow()
    return m


# Orders ------------------------------------------------------------------------


def doric(m, x, y, z0, h, r=0.07, mat="marble"):
    """A Doric column: no base, a fluted shaft (facets) tapering up, a
    cushion echinus and a square abacus."""
    cylinder(r, h - r * 0.75, (x, y, z0 + (h - r * 0.75) / 2), m[mat], verts=16, radius_top=r * 0.8, smooth=False)
    ring(r * 0.8, r * 0.08, (x, y, z0 + h - r * 0.8), m[mat], segments=14)
    cylinder(r * 0.82, r * 0.4, (x, y, z0 + h - r * 0.55), m[mat], verts=16, radius_top=r * 1.25)
    box((r * 2.7, r * 2.7, r * 0.35), (x, y, z0 + h - r * 0.17), m[mat])


def ionic(m, x, y, z0, h, r=0.06, mat="marble", along="x"):
    """An Ionic column: a moulded base, a slender fluted shaft and a capital
    with its volutes either side along `along`."""
    cylinder(r * 1.35, r * 0.3, (x, y, z0 + r * 0.15), m[mat], verts=16)
    ring(r * 1.15, r * 0.18, (x, y, z0 + r * 0.38), m[mat], segments=16)
    shaft = h - r * 1.3
    cylinder(r, shaft, (x, y, z0 + r * 0.5 + shaft / 2), m[mat], verts=20, radius_top=r * 0.87, smooth=False)
    zc = z0 + h - r * 0.45
    if along == "x":
        box((r * 2.6, r * 1.3, r * 0.3), (x, y, zc), m[mat])
    else:
        box((r * 1.3, r * 2.6, r * 0.3), (x, y, zc), m[mat])
    for s in (-1, 1):
        if along == "x":
            cylinder(r * 0.42, r * 1.5, (x + s * r * 1.15, y, zc - r * 0.15), m[mat], verts=12, rot=(math.pi / 2, 0, 0))
        else:
            cylinder(r * 0.42, r * 1.5, (x, y + s * r * 1.15, zc - r * 0.15), m[mat], verts=12, rot=(0, math.pi / 2, 0))
    box((r * 2.4, r * 2.4, r * 0.22), (x, y, z0 + h - r * 0.11), m[mat])


def corinthian(m, x, y, z0, h, r=0.07, mat="marble"):
    """A Corinthian column: a base, a fluted shaft and a tall bell capital
    ringed with acanthus leaves under a square abacus."""
    cylinder(r * 1.4, r * 0.35, (x, y, z0 + r * 0.17), m[mat], verts=16)
    ring(r * 1.15, r * 0.18, (x, y, z0 + r * 0.42), m[mat], segments=16)
    cap = r * 1.7
    shaft = h - cap - r * 0.55
    cylinder(r, shaft, (x, y, z0 + r * 0.55 + shaft / 2), m[mat], verts=20, radius_top=r * 0.88, smooth=False)
    zc = z0 + h - cap
    cylinder(r * 0.88, cap * 0.85, (x, y, zc + cap * 0.42), m[mat], verts=16, radius_top=r * 1.2)
    for row, (zz, rr) in enumerate(((0.2, 0.92), (0.5, 1.05))):
        for k in range(8):
            a = 2 * math.pi * (k + 0.5 * row) / 8
            sphere(r * 0.3, (x + r * rr * math.cos(a), y + r * rr * math.sin(a), zc + cap * zz), m[mat], scale=(0.8, 0.8, 1.5), subdiv=1)
    box((r * 2.7, r * 2.7, r * 0.28), (x, y, zc + cap * 0.92), m[mat])


def pier(m, x, y, z0, h, w=0.12, mat="lime"):
    """A square pier with a plain base and cap."""
    box((w + 0.04, w + 0.04, 0.05), (x, y, z0 + 0.025), m[mat])
    box((w, w, h - 0.09), (x, y, z0 + 0.05 + (h - 0.09) / 2), m[mat])
    box((w + 0.05, w + 0.05, 0.04), (x, y, z0 + h - 0.02), m[mat])


def entablature(m, x0, x1, y0, y1, z, frieze="team", glyphs=True, h=(0.08, 0.075, 0.045)):
    """Architrave, frieze and cornice over a colonnade from (x0, y0) to (x1,
    y1). A Doric frieze gets dark triglyphs, all round, between metopes
    painted `frieze`. Returns the top."""
    ha, hf, hc = h
    w, d = x1 - x0, y1 - y0
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    box((w, d, ha), (cx, cy, z + ha / 2), m["marble"])
    box((w - 0.01, d - 0.01, hf), (cx, cy, z + ha + hf / 2), m[frieze])
    if glyphs:
        for wall, a, b in ((Wall("-y", y0 + 0.005), x0, x1), (Wall("-x", x0 + 0.005), y0, y1), (Wall("+y", y1 - 0.005), x0, x1), (Wall("+x", x1 - 0.005), y0, y1)):
            if b - a < 0.1:
                continue
            n = max(2, round((b - a) / 0.13))
            for k in range(n + 1):
                wall.box(a + 0.02 + (b - a - 0.04) * k / n, z + ha + hf / 2, 0.035, hf, 0.012, m["glyph"], bevel=False)
            wall.box((a + b) / 2, z + ha - 0.012, b - a, 0.018, 0.012, m["marble"], bevel=False)  # taenia
    box((w + 0.08, d + 0.08, hc), (cx, cy, z + ha + hf + hc / 2), m["marble"])
    return z + ha + hf + hc


def pediment_roof(m, cx, cy, w, d, z, pitch=0.3, facing="y", tympanum="team", overhang=0.08, seed=0, acroteria=True, antefixes=True, disc=True):
    """A low gable of terracotta under-and-over tiles on a block `w` by `d`
    at height `z`, its pediments facing `facing` (`y`: at -y and +y; `x`:
    at -x and +x). The tympana are painted `tympanum`, framed by a raking
    marble cornice, with gilt acroteria at the apex and the corners, a gilt
    disc in the middle, and palmette antefixes along the eaves. Returns
    the ridge's height."""
    span, length = (w, d) if facing == "y" else (d, w)
    h = span * pitch
    root = mdl._root(cx, cy, z, math.pi / 2 if facing == "y" else 0.0)
    tiled_gable(length, span, h, (0, 0, 0), m["terra"], style="barrel", overhang=overhang, thickness=0.04, end_mat=m[tympanum], trim=None, ridge_mat=tint(m["terra"], 0.85), seed=seed, parent=root)
    # Each end: the tympanum flush with the roof's end, a raking cornice up
    # its two sides and a horizontal cornice under it.
    half = span / 2 + overhang
    slope = h / half
    mb = MeshBuilder("pediments")
    for s in (-1, 1):
        x_in, x_out = s * (length / 2 - 0.01), s * (length / 2 + overhang - 0.015)
        prof = [(-span / 2, 0.0), (span / 2, 0.0), (0.0, h - 0.04)]
        mb.loft([[(x_in, y, zz) for y, zz in prof], [(x_out, y, zz) for y, zz in prof]], m[tympanum])
        xa, xb = s * (length / 2 + overhang - 0.05), s * (length / 2 + overhang + 0.012)
        for t in (-1, 1):
            e0 = (t * (half + 0.02), -0.05 - slope * 0.02)
            e1 = (0.0, h + 0.03)
            pts = []
            for x in (xa, xb):
                pts.append([(x, e0[0], e0[1]), (x, e1[0], e1[1]), (x, e1[0], e1[1] + 0.07), (x, e0[0], e0[1] + 0.07)])
            mb.hexa(pts[0] + pts[1], m["marble"])
        mb.box((s * (length / 2 + overhang - 0.02), 0, -0.01), (0.075, 2 * half + 0.04, 0.05), m["marble"])
    mb.finish(parent=root)
    for s in (-1, 1):
        e = s * (length / 2 + overhang)
        if disc:
            cylinder(min(0.065, h * 0.22), 0.02, (e - s * 0.01, 0, h * 0.32), m["gold"], verts=16, rot=(0, math.pi / 2, 0), parent=root)
        if acroteria:
            sphere(0.05, (e - s * 0.02, 0, h + 0.15), m["gold"], scale=(0.4, 1.0, 1.3), subdiv=2, parent=root)
            box((0.04, 0.06, 0.06), (e - s * 0.02, 0, h + 0.09), m["marble"], parent=root)
            for t in (-1, 1):
                sphere(0.035, (e - s * 0.02, t * (half - 0.01), 0.08), m["gold"], scale=(0.4, 1.0, 1.3), subdiv=1, parent=root)
    if antefixes:
        n = max(2, int(length / 0.13))
        for t in (-1, 1):
            for k in range(n):
                u = -length / 2 + (k + 0.5) * length / n
                box((0.035, 0.012, 0.055), (u, t * (span / 2 + overhang + 0.005), 0.0), m["terra"], parent=root)
    return z + h


def block(m, cx, cy, w, d, z0, z1, mat="stucco", dado="red", holes_front=(), holes_left=(), ashlar=False, seed=0, cornice=True, all_round=False):
    """A walled block: a plain base, a painted dado, the wall (stuccoed, or
    `ashlar` courses), and a cornice, detailed on the faces the camera sees
    (every face, `all_round`). Returns the front (-y) and left (-x) walls."""
    box((w, d, z1 - z0), (cx, cy, (z0 + z1) / 2), tint(m[mat], 0.95))
    faces = [(Wall("-y", cy - d / 2), cx - w / 2, cx + w / 2, holes_front), (Wall("-x", cx - w / 2), cy - d / 2, cy + d / 2, holes_left)]
    if all_round:
        faces += [(Wall("+y", cy + d / 2), cx - w / 2, cx + w / 2, ()), (Wall("+x", cx + w / 2), cy - d / 2, cy + d / 2, ())]
    for wall, a, b, holes in faces:
        if ashlar:
            masonry(wall, a, b, z0 + 0.06, z1 - 0.05, m[mat], block=(0.26, 0.1), proud=0.008, gap=0.01, holes=holes, seed=seed, shade=0.05)
        wall.box((a + b) / 2, z0 + 0.03, b - a + 0.03, 0.06, 0.03, m["lime"])
        if dado:
            for pa, pb in _cut_holes(a, b, z0 + 0.06, z0 + 0.22, holes):
                wall.box((pa + pb) / 2, z0 + 0.14, pb - pa, 0.16, 0.006, m[dado], bevel=False)
            for pa, pb in _cut_holes(a, b, z0 + 0.22, z0 + 0.24, holes):
                wall.box((pa + pb) / 2, z0 + 0.23, pb - pa, 0.015, 0.009, m["ochre"], bevel=False)
        if cornice:
            wall.box((a + b) / 2, z1 - 0.025, b - a + 0.04, 0.05, 0.035, m["marble"])
    return faces[0][0], faces[1][0]


def steps(m, cx, front, w, z_top, n=3, tread=0.1, mat="marble", facing="y"):
    """`n` steps up to `z_top`, rising away from the front edge at `front`
    (y, or x with `facing` x), `w` wide and centred on `cx`."""
    rise = z_top / n
    for k in range(n):
        depth = tread * (n - k)
        if facing == "y":
            box((w, depth, rise), (cx, front + tread * k + depth / 2, rise * (k + 0.5)), m[mat])
        else:
            box((depth, w, rise), (front + tread * k + depth / 2, cx, rise * (k + 0.5)), m[mat])


def doorway(m, wall, u, w=0.32, h=0.56, z0=0.0, kind="bronze", frame="marble"):
    """A square-headed doorway: a dark opening with bronze double doors, or
    a team curtain drawn back, in a moulded frame with a cornice over it."""
    wall.box(u, z0 + h / 2, w, h, 0.02, m["dark"], out=-0.012, bevel=False)
    if kind == "bronze":
        for s in (-1, 1):
            lu = u + s * w / 4
            wall.box(lu, z0 + h / 2, w / 2 - 0.008, h - 0.01, 0.02, m["bronze"], out=-0.008)
            for zz in (0.3, 0.72):
                wall.box(lu, z0 + h * zz, w / 2 - 0.06, h * 0.3, 0.008, tint(m["bronze"], 0.8), out=0.01, bevel=False)
            for zz in (0.15, 0.5, 0.88):
                sphere(0.01, wall.pt(lu - s * 0.03, z0 + h * zz, 0.016), m["gold"], subdiv=1)
    elif kind == "curtain":
        wall.box(u, z0 + h - 0.05, w, 0.1, 0.012, m["team"], out=-0.004)  # valance
        for s in (-1, 1):
            cw = w * 0.3
            wall.box(u + s * (w / 2 - cw / 2), z0 + h * 0.55, cw, h * 0.9, 0.015, m["team"], out=-0.002)
            wall.box(u + s * (w / 2 - cw / 2 - 0.01), z0 + h * 0.4, cw * 0.5, 0.025, 0.02, m["gold"], out=0.004, bevel=False)  # tie
    f = 0.045
    for s in (-1, 1):
        wall.box(u + s * (w / 2 + f / 2), z0 + h / 2, f, h, 0.04, m[frame])
    wall.box(u, z0 + h + f / 2, w + 2 * f + 0.05, f, 0.045, m[frame])
    wall.box(u, z0 + h + f + 0.02, w + 2 * f + 0.12, 0.03, 0.06, m[frame])


def opening(m, wall, u, z, w=0.1, h=0.14, frame="marble", grille=True):
    """A small square window: dark, barred in bronze, in a stone frame."""
    wall.box(u, z, w, h, 0.02, m["dark"], out=-0.012, bevel=False)
    if grille:
        for k in (-1, 0, 1):
            wall.box(u + k * w / 3.2, z, 0.008, h, 0.008, m["bronze"], out=-0.004, bevel=False)
    wall.box(u, z - h / 2 - 0.015, w + 0.05, 0.03, 0.04, m[frame])
    wall.box(u, z + h / 2 + 0.015, w + 0.06, 0.03, 0.04, m[frame])


def aspis(m, wall, u, z, r=0.1, out=0.0):
    """A round hoplite shield on a wall: a team face with a bronze rim and a
    pale painted device."""
    rot = mdl._disc_rot(wall)
    cylinder(r, 0.02, wall.pt(u, z, out + 0.012), m["team"], verts=20, rot=rot)
    ring(r, 0.012, wall.pt(u, z, out + 0.022), m["bronze"], rot=rot, segments=20)
    cylinder(r * 0.3, 0.006, wall.pt(u, z, out + 0.024), m["marble"], verts=10, rot=rot)


def standard(m, x, y, height=1.5, w=0.24, h=0.26, facing="y"):
    """A Roman standard: a pole with a crossbar hanging a square team
    vexillum with a gilt fringe, gilt discs on the pole, and a gilt wreath
    and eagle on top."""
    cylinder(0.02, height, (x, y, height / 2), m["beam"], verts=8)
    cylinder(0.03, 0.05, (x, y, 0.025), m["bronze"], verts=8)
    top = height + 0.02
    wall = Wall("-y", y - 0.025) if facing == "y" else Wall("-x", x - 0.025)
    u = x if facing == "y" else y
    wall.box(u, height - 0.1, w + 0.06, 0.022, 0.022, m["beam"], out=-0.02)
    wall.box(u, height - 0.11 - h / 2, w, h, 0.012, m["team"])
    wall.box(u, height - 0.11 - h - 0.01, w, 0.025, 0.012, m["gold"], bevel=False)
    for k in range(5):
        wall.box(u - w / 2 + w * k / 4, height - 0.13 - h - 0.02, 0.012, 0.04, 0.008, m["gold"], bevel=False)
    for zz in (0.45, 0.55):
        cylinder(0.045, 0.025, (x, y, height * zz), m["gold"], verts=12)
    ring(0.055, 0.01, (x, y, top), m["gold"], rot=(math.pi / 2, 0, 0) if facing == "y" else (0, math.pi / 2, 0), segments=14)
    sphere(0.03, (x, y, top + 0.08), m["gold"], scale=(1.0, 0.7, 0.9), subdiv=1)
    for s in (-1, 1):
        if facing == "y":
            box((0.07, 0.012, 0.035), (x + s * 0.05, y, top + 0.1), m["gold"], rot=(0, s * 0.6, 0))
        else:
            box((0.012, 0.07, 0.035), (x, y + s * 0.05, top + 0.1), m["gold"], rot=(-s * 0.6, 0, 0))


def statue(m, x, y, z, s=1.0, mat="bronze", rot=0.0, spear=True):
    """A standing figure on (x, y, z), facing -Y before `rot`: legs, a
    draped body, a head, one arm raised with a spear, the other lowered."""
    root = mdl._root(x, y, z, rot)
    root.scale = (s, s, s)
    q = m[mat]
    for dx in (-0.035, 0.035):
        cylinder(0.026, 0.3, (dx, 0, 0.15), q, verts=8, radius_top=0.032, parent=root)
    cylinder(0.075, 0.28, (0, 0, 0.42), q, verts=10, radius_top=0.065, parent=root)
    cylinder(0.085, 0.14, (0, 0, 0.3), q, verts=10, radius_top=0.075, parent=root)  # the drape
    sphere(0.06, (0, 0, 0.6), q, scale=(1.0, 1.0, 0.85), subdiv=2, parent=root)
    sphere(0.045, (0, -0.01, 0.66), q, subdiv=2, parent=root)
    box((0.03, 0.03, 0.22), (0.095, 0, 0.67), q, rot=(0, 0.25, 0), parent=root)
    box((0.03, 0.03, 0.22), (-0.09, -0.01, 0.4), q, rot=(0, -0.12, 0), parent=root)
    if spear:
        cylinder(0.008, 0.85, (0.13, 0.0, 0.6), q, verts=5, parent=root)
        cylinder(0.016, 0.05, (0.13, 0.0, 1.05), q, verts=5, radius_top=0.0, parent=root)
    return root


def pedestal(m, x, y, w=0.24, h=0.32, mat="marble"):
    """A moulded pedestal. Returns its top."""
    box((w + 0.05, w + 0.05, 0.05), (x, y, 0.025), m[mat])
    box((w, w, h - 0.1), (x, y, 0.05 + (h - 0.1) / 2), m[mat])
    box((w + 0.05, w + 0.05, 0.05), (x, y, h - 0.025), m[mat])
    return h


def altar(m, x, y, w=0.36, d=0.24, h=0.26, fire=True, rot=0.0):
    """A marble altar with a red band, bolsters on top and a fire."""
    root = mdl._root(x, y, 0.0, rot)
    box((w + 0.06, d + 0.06, 0.05), (0, 0, 0.025), m["marble"], parent=root)
    box((w, d, h - 0.08), (0, 0, 0.05 + (h - 0.08) / 2), m["marble"], parent=root)
    box((w + 0.006, d + 0.006, 0.05), (0, 0, h * 0.55), m["red"], parent=root)
    box((w + 0.05, d + 0.05, 0.04), (0, 0, h - 0.01), m["marble"], parent=root)
    for s in (-1, 1):
        cylinder(0.028, d + 0.04, (s * (w / 2 - 0.02), 0, h + 0.03), m["marble"], verts=10, rot=(math.pi / 2, 0, 0), parent=root)
    if fire:
        sphere(0.07, (0, 0, h + 0.03), m["fire"], scale=(1.4, 1.0, 0.6), subdiv=1, parent=root)
        sphere(0.04, (0, 0, h + 0.07), m["hot"], scale=(1, 1, 1.4), subdiv=1, parent=root)


def pithos(m, x, y, h=0.4, sunk=0.0, lid=True):
    """A big clay storage jar with a rolled rim, sunk `sunk` into the
    ground, its lid on."""
    sphere(h * 0.36, (x, y, h * 0.42 - sunk), m["clay"], scale=(1, 1, 1.35), subdiv=3)
    ring(h * 0.3, 0.012, (x, y, h * 0.55 - sunk), tint(m["clay"], 0.8), segments=18)
    cylinder(h * 0.17, h * 0.12, (x, y, h * 0.88 - sunk), m["clay"], verts=14)
    ring(h * 0.18, 0.018, (x, y, h * 0.94 - sunk), m["clay"], segments=16)
    if lid:
        cylinder(h * 0.19, 0.02, (x, y, h * 0.955 - sunk), m["clay"], verts=14, radius_top=h * 0.13)


def amphorae(m, x, y, n=3, rot=0.0, h=0.28):
    """Amphorae standing in a row, alternately clay and a darker slip."""
    for k in range(n):
        dx = (k - (n - 1) / 2) * h * 0.5
        mdl._amphora(m, x + dx * math.cos(rot), y + dx * math.sin(rot), h=h - 0.03 * (k % 2), mat="clay" if k % 2 == 0 else "terra")


def herm(m, x, y, h=0.5):
    """A herm: a square marble shaft with a bearded head on top."""
    box((0.14, 0.14, 0.04), (x, y, 0.02), m["lime"])
    box((0.08, 0.08, h - 0.12), (x, y, 0.04 + (h - 0.12) / 2), m["marble"])
    sphere(0.055, (x, y, h - 0.03), m["marble"], scale=(1, 1, 1.15), subdiv=2)
    sphere(0.035, (x - 0.02, y - 0.03, h - 0.08), m["marble"], subdiv=1)


def awning(m, x0, x1, y_wall, y_out, z_wall, z_out, posts=True, valance=0.05, along="x"):
    """A team cloth awning from a wall at y_wall (z_wall) out to y_out
    (z_out), on poles at its outer corners. With `along` y, x and y swap
    (x0..x1 run along y, the wall is at x = y_wall)."""
    def p(a, b, z):
        return (a, b, z) if along == "x" else (b, a, z)

    corners = (p(x0, y_out, z_out), p(x1, y_out, z_out), p(x0, y_wall, z_wall), p(x1, y_wall, z_wall))
    mdl._sheet(corners, [m["team"]], sag=0.02, nu=6, nv=2, valance=valance, name="awning")
    if posts:
        for a in (x0 + 0.02, x1 - 0.02):
            q = p(a, y_out, 0)
            cylinder(0.014, z_out, (q[0], q[1], z_out / 2), m["beam"], verts=6)


def paving(m, cx, cy, w, d, z=0.0, h=0.03, mat="pave", joints=0.24):
    """Square paving slabs with dark joints."""
    box((w, d, h), (cx, cy, z + h / 2), m[mat], bevel=False)
    joint = tint(m[mat], 0.8)
    nx, ny = max(1, round(w / joints)), max(1, round(d / joints))
    for k in range(1, nx):
        box((0.01, d, h + 0.004), (cx - w / 2 + w * k / nx, cy, z + h / 2), joint, bevel=False)
    for k in range(1, ny):
        box((w, 0.01, h + 0.004), (cx, cy - d / 2 + d * k / ny, z + h / 2), joint, bevel=False)


def podium(m, cx, cy, w, d, h, mat="lime", seed=0, all_round=False):
    """A raised base of ashlar with a moulded top."""
    box((w, d, h), (cx, cy, h / 2), tint(m[mat], 0.85))
    faces = [(Wall("-y", cy - d / 2), cx - w / 2, cx + w / 2), (Wall("-x", cx - w / 2), cy - d / 2, cy + d / 2)]
    if all_round:
        faces += [(Wall("+y", cy + d / 2), cx - w / 2, cx + w / 2), (Wall("+x", cx + w / 2), cy - d / 2, cy + d / 2)]
    for wall, a, b in faces:
        masonry(wall, a, b, 0.0, h - 0.04, m[mat], block=(0.3, min(0.12, h / 2)), proud=0.01, seed=seed, shade=0.06)
    box((w + 0.04, d + 0.04, 0.04), (cx, cy, h - 0.02), m["marble"])


def back_lean_to(m, cx, y, z, w, depth, rise, seed=0):
    """A lean-to like `tiled_lean_to` that slopes down toward +Y."""
    root = mdl._root(cx, y, z, math.pi)
    tiled_lean_to(w, depth, rise, (0, 0, 0), m["terra"], style="barrel", trim=m["marble"], seed=seed, parent=root)


# Town center ---------------------------------------------------------------------


def town_center_mediterranean():
    """A civic basilica on a podium: a clerestoried nave over lower aisles
    under terracotta, an Ionic stoa along its front and a projecting
    tetrastyle porch with a team pediment up a flight of steps; in the
    forum before it an honorific column with a gilt statue, two team
    standards, an altar, a fountain basin, a well-head and cypresses."""
    m = mats()
    mdl.dirt_patch(2.0, 2.0, seed=31, mat=m["pave"])
    paving(m, 0, 0, 3.96, 3.96, h=0.025, joints=0.33)
    P = 0.3
    podium(m, -0.2, 0.72, 3.1, 2.14, P, seed=31)
    podium(m, -0.1, -0.56, 1.0, 0.44, P, seed=32)
    steps(m, -0.1, -1.08, 0.9, P, n=3, tread=0.1)

    # The hall: aisle walls, the nave's clerestory above them.
    hx0, hx1, hy0, hy1 = -1.6, 1.2, 0.25, 1.7
    hcx = (hx0 + hx1) / 2
    doors = ((-1.12, -0.82, 0.0, 1.0), (0.42, 0.72, 0.0, 1.0))
    front, left = block(m, hcx, (hy0 + hy1) / 2, hx1 - hx0, hy1 - hy0, P, 1.36, holes_front=doors, holes_left=((0.75, 0.95, 0.0, 2.0), (1.2, 1.4, 0.0, 2.0)))
    for u in (-0.97, 0.57):
        doorway(m, front, u, w=0.28, h=0.5, z0=P, kind="curtain")
    for u in (0.85, 1.3):
        opening(m, left, u, 1.0, w=0.12, h=0.18)
    ny0, ny1 = 0.62, 1.33
    nave_w = hx1 - hx0 - 0.2
    _, nleft = block(m, hcx, (ny0 + ny1) / 2, nave_w, ny1 - ny0, 1.36, 2.22, dado=None)
    nfront = Wall("-y", ny0)
    for k in range(7):
        opening(m, nfront, hx0 + 0.3 + k * (nave_w - 0.4) / 6 + 0.1, 2.0, w=0.11, h=0.15, grille=False)
    for u in (0.85, 1.1):
        opening(m, nleft, u, 2.0, w=0.11, h=0.15, grille=False)
    pediment_roof(m, hcx, (ny0 + ny1) / 2, nave_w, ny1 - ny0, 2.22, facing="x", seed=31)
    # The aisles' roofs: the front one runs on over the stoa.
    tiled_lean_to(hx1 - hx0 + 0.05, ny0 + 0.22, 0.44, (hcx, ny0, 1.8), m["terra"], style="barrel", trim=m["marble"], seed=32)
    back_lean_to(m, hcx, ny1, 1.8, hx1 - hx0 + 0.05, hy1 - ny1, 0.42, seed=33)
    box((0.04, ny0 + 0.24, 0.06), (hx0 - 0.04, ny0 / 2 - 0.1, 1.4), m["marble"])

    # The stoa: Ionic columns carrying the front aisle's roof.
    for k in range(9):
        x = hx0 + 0.08 + k * (hx1 - hx0 - 0.16) / 8
        if -0.6 < x < 0.4:
            continue
        ionic(m, x, -0.2, P, 0.86, r=0.055)
    entablature(m, hx0, hx1, -0.27, -0.13, P + 0.86, frieze="marble", glyphs=False, h=(0.06, 0.06, 0.04))
    Wall("-y", -0.275).box(hcx, P + 0.86 + 0.09, hx1 - hx0 - 0.04, 0.05, 0.008, m["team"], bevel=False)

    # The porch: four Ionic columns under a team pediment.
    px0, px1 = -0.62, 0.42
    for k in range(4):
        ionic(m, px0 + 0.1 + k * (px1 - px0 - 0.2) / 3, -0.7, P, 1.12, r=0.065)
    for x in (px0 + 0.1, px1 - 0.1):
        ionic(m, x, -0.32, P, 1.12, r=0.065)
    top = entablature(m, px0, px1, -0.78, 0.15, P + 1.12, frieze="team")
    pediment_roof(m, (px0 + px1) / 2, -0.31, px1 - px0, 0.94, top, facing="y", seed=34)
    doorway(m, front, -0.1, w=0.36, h=0.66, z0=P, kind="bronze")
    for u in (-0.42, 0.22):
        mdl._wall_banner(m, front, u, 1.12, w=0.14, h=0.42)

    # The forum.
    ped = pedestal(m, 1.45, -1.25, w=0.34, h=0.5)
    doric(m, 1.45, -1.25, ped, 1.75, r=0.13)
    statue(m, 1.45, -1.25, ped + 1.75, s=0.95, mat="gold", rot=math.radians(-35))
    standard(m, -0.82, -1.05, height=1.45)
    standard(m, 0.62, -1.05, height=1.45)
    altar(m, -0.1, -1.55)
    # A fountain basin with a spout in a marble back.
    box((0.62, 0.36, 0.18), (-1.45, -1.45, 0.09), m["marble"])
    box((0.54, 0.28, 0.01), (-1.45, -1.45, 0.175), m["water"], bevel=False)
    box((0.62, 0.08, 0.38), (-1.45, -1.25, 0.19), m["marble"])
    sphere(0.04, (-1.45, -1.3, 0.3), m["bronze"], subdiv=1)
    # Beside the hall: a well-head, amphorae, a bench, cypresses.
    cylinder(0.16, 0.24, (1.65, 0.95, 0.12), m["marble"], verts=18)
    ring(0.16, 0.025, (1.65, 0.95, 0.24), m["marble"], segments=18)
    cylinder(0.12, 0.01, (1.65, 0.95, 0.22), m["dark"], verts=14)
    amphorae(m, 1.62, 0.25, n=3, rot=math.pi / 2)
    amphorae(m, 1.78, 0.35, n=2, rot=math.pi / 2, h=0.25)
    box((0.14, 0.5, 0.05), (-1.82, -0.35, 0.17), m["marble"])
    for dy in (-0.18, 0.18):
        box((0.1, 0.1, 0.15), (-1.82, -0.35 + dy, 0.075), m["marble"])
    mdl._cypress(m, -1.85, 0.35, h=1.05, seed=31)
    mdl._cypress(m, 1.82, 1.75, h=1.0, seed=32)
    mdl._cypress(m, 1.85, -0.3, h=0.9, seed=33)


# Military ------------------------------------------------------------------------


def merlons(m, a, b, y, z, mat="lime", along="x", size=0.11, gap=0.08, h=0.12, depth=0.1):
    """Square merlons along a wall top from a to b at y (x, with `along` y)."""
    n = max(1, int((b - a + gap) / (size + gap)))
    span = n * size + (n - 1) * gap
    start = (a + b) / 2 - span / 2 + size / 2
    for k in range(n):
        u = start + k * (size + gap)
        if along == "x":
            box((size, depth, h), (u, y, z + h / 2), m[mat])
        else:
            box((depth, size, h), (y, u, z + h / 2), m[mat])


def side_lean_to(m, x, cy, z, length, depth, rise, seed=0):
    """A lean-to against a wall at x, sloping down toward -X."""
    root = mdl._root(x, cy, z, -math.pi / 2)
    tiled_lean_to(length, depth, rise, (0, 0, 0), m["terra"], style="barrel", trim=m["marble"], seed=seed, parent=root)


def palus(m, x, y, h=0.55):
    """A training post, hacked about, in a ring of trodden sand."""
    cylinder(0.12, 0.01, (x, y, 0.005), m["sand"], verts=14)
    cylinder(0.045, h, (x, y, h / 2), m["beam"], verts=8)
    for k in range(3):
        box((0.1, 0.01, 0.012), (x - 0.02, y - 0.045, h * (0.4 + 0.18 * k)), m["wood"], rot=(0, 0.3 * (k - 1), 0.3), bevel=False)


def leaning_shields(m, x, y, n=3, rot=0.0):
    """Hoplite shields leaning one on another, faces out."""
    root = mdl._root(x, y, 0.0, rot)
    for k in range(n):
        dx = (k - (n - 1) / 2) * 0.09
        tilt = math.radians(70)
        cylinder(0.1, 0.02, (dx, -0.02 * k, 0.1), m["team"], verts=20, rot=(tilt, 0, 0), parent=root)
        ring(0.1, 0.011, (dx, -0.02 * k - 0.008, 0.1), m["bronze"], rot=(tilt, 0, 0), parent=root, segments=20)


def barracks_mediterranean():
    """A legion's fort gate: an ashlar curtain wall with merlons between two
    square towers under terracotta pyramids, team shields on their faces,
    a double gateway with a team banner and tablet over it; a barrack block
    with a timber veranda and team door curtains down one side; and the
    drill yard with training posts, a weapon rack, shields and the
    standard."""
    m = mats()
    mdl.dirt_patch(1.5, 1.45, seed=33)
    box((2.9, 2.8, 0.015), (0, 0, 0.0075), m["sand"], bevel=False)

    # The curtain wall and its gateway.
    wy, wd, wh = 0.86, 0.3, 0.95
    gate = (-0.3, 0.3, 0.0, 0.7)
    front, left = block(m, 0, wy, 2.8, wd, 0.0, wh, mat="lime", dado=None, ashlar=True, seed=33, cornice=False, holes_front=(gate,))
    merlons(m, -1.4, -0.82, wy - wd / 2 + 0.05, wh)
    merlons(m, 0.82, 1.4, wy - wd / 2 + 0.05, wh)
    merlons(m, -0.28, 0.28, wy - wd / 2 + 0.05, wh)
    for u in (-0.14, 0.14):
        front.box(u, 0.22, 0.2, 0.44, 0.02, m["dark"], out=-0.012, bevel=False)
        mdl._arch(front, u, 0.44, 0.003, 0.1, 0.02, m["dark"], out=-0.012)
        mdl._arch(front, u, 0.44, 0.1, 0.15, 0.04, m["marble"])
        front.box(u - 0.075, 0.22, 0.03, 0.44, 0.1, m["beam"], out=-0.1)  # the leaves, folded back
    front.box(0, 0.22, 0.08, 0.44, 0.06, m["lime"])
    front.box(0, 0.8, 0.5, 0.14, 0.03, m["marble"])  # the tablet
    for k in range(5):
        front.box(-0.18 + k * 0.09, 0.8, 0.06, 0.016, 0.006, m["red"], out=0.03, bevel=False)
    # The towers.
    for tx in (-0.56, 0.56):
        tf, tl = block(m, tx, wy - 0.06, 0.5, 0.56, 0.0, 1.5, mat="lime", dado=None, ashlar=True, seed=34 + int(tx * 10), cornice=False)
        aspis(m, tf, tx, 0.98, r=0.12)
        for u in (tx - 0.13, tx + 0.13):
            opening(m, tf, u, 1.3, w=0.06, h=0.12, grille=False)
        opening(m, tl, wy - 0.06, 1.3, w=0.06, h=0.12, grille=False)
        box((0.56, 0.62, 0.05), (tx, wy - 0.06, 1.5), m["marble"])
        tiled_hip(0.5, 0.56, 0.28, (tx, wy - 0.06, 1.52), m["terra"], style="barrel", overhang=0.06, ridge=0.0, thickness=0.035, trim=m["team"], seed=35)
        sphere(0.03, (tx, wy - 0.06, 1.83), m["gold"], subdiv=1)
    mdl._wall_banner(m, front, 0.0, wh - 0.02, w=0.2, h=0.36, out=0.01)

    # The barrack block down the right side, its veranda facing the yard.
    bx, by, bw, bd, bh = 1.2, -0.25, 0.46, 1.6, 0.7
    doors = tuple((u - 0.11, u + 0.11, 0.0, 0.6) for u in (-0.75, -0.25, 0.25))
    bfront, bleft = block(m, bx, by, bw, bd, 0.0, bh, holes_left=doors)
    for u in (-0.75, -0.25, 0.25):
        doorway(m, bleft, by + u + 0.25, w=0.18, h=0.42, kind="curtain", frame="lime")
    opening(m, bfront, bx, 0.45, w=0.1, h=0.12)
    pediment_roof(m, bx, by, bw, bd, bh, facing="y", seed=36, overhang=0.06)
    for k in range(5):
        y = by - bd / 2 + 0.08 + k * (bd - 0.16) / 4
        cylinder(0.03, 0.62, (bx - bw / 2 - 0.22, y, 0.31), m["beam"], verts=8)
    side_lean_to(m, bx - bw / 2, by, 0.68, bd, 0.26, 0.08, seed=37)

    # The drill yard.
    standard(m, 0.45, -0.55, height=1.45)
    for x, y in ((-0.95, -0.85), (-0.55, -1.15), (-1.25, -0.4)):
        palus(m, x, y)
    mdl._weapon_rack(m, -1.25, 0.32, length=0.7, rot=0.0, spear="bronze", shields=2)
    leaning_shields(m, 0.5, 0.55, n=3)
    mdl._brazier(m, -0.42, 0.45)
    mdl._brazier(m, 0.42, 0.45)
    amphorae(m, 1.0, -1.25, n=3)


def chariot(m, x, y, rot=0.0, s=1.0):
    """A two-horse war chariot, unhitched, facing -X before `rot`: a light
    car with a team-painted breastwork, two six-spoked wheels on an axle at
    its back, and the pole and yoke resting on a block."""
    root = mdl._root(x, y, 0.0, rot)
    root.scale = (s, s, s)
    r = 0.15
    zc = r
    box((0.24, 0.3, 0.025), (-0.02, 0, zc + 0.04), m["wood"], parent=root)
    # The breastwork: a curved front and low sides, painted.
    mb = MeshBuilder("car")
    for k in range(9):
        a0, a1 = math.pi * (0.5 + k / 9), math.pi * (0.5 + (k + 1) / 9)
        foot = [(0.1 * math.cos(a), 0.15 * math.sin(a)) for a in (a0, a1)]
        loop = [(foot[0][0], foot[0][1], zc + 0.05), (foot[1][0], foot[1][1], zc + 0.05), (foot[1][0] + 0.015, foot[1][1], zc + 0.05), (foot[0][0] + 0.015, foot[0][1], zc + 0.05)]
        top = zc + 0.05 + 0.24 * (0.55 + 0.45 * abs(math.cos((a0 + a1) / 2)))
        mb.hexa(loop + [(px, py, top) for px, py, _ in loop], m["team"])
    mb.finish(parent=root)
    ring(0.15, 0.012, (-0.02, 0, zc + 0.3), m["bronze"], parent=root, segments=16).scale = (0.75, 1.0, 1.0)
    for sy in (-1, 1):
        ring(r, 0.016, (0.08, sy * 0.19, zc), m["beam"], rot=(math.pi / 2, 0, 0), parent=root, segments=20)
        for k in range(3):
            box((0.012, 0.012, 2 * r), (0.08, sy * 0.19, zc), m["wood"], rot=(0, math.pi * k / 3, 0), parent=root)
        cylinder(0.03, 0.05, (0.08, sy * 0.19, zc), m["bronze"], verts=10, rot=(math.pi / 2, 0, 0), parent=root)
    cylinder(0.012, 0.42, (0.08, 0, zc), m["beam"], verts=6, rot=(math.pi / 2, 0, 0), parent=root)
    pole = MeshBuilder("pole")
    pole.tube([(0.0, 0, zc + 0.04), (-0.4, 0, zc + 0.02), (-0.7, 0, 0.1)], 0.016, m["beam"], sides=6)
    pole.finish(parent=root)
    box((0.04, 0.36, 0.03), (-0.66, 0, 0.12), m["beam"], parent=root)  # the yoke
    box((0.08, 0.08, 0.06), (-0.7, 0, 0.03), m["wood"], parent=root)
    return root


def stable_mediterranean():
    """A stuccoed stable with a pedimented roof and team tympana, its stalls
    opening under a veranda of square limestone piers, horses looking out
    over team half-curtains; a sanded paddock within a low red-coped wall
    where a grey grazes, a racing chariot in team colours by the stable, a
    trough, hay, amphorae, a herm and the standard."""
    m = mats()
    mdl.dirt_patch(1.5, 1.5, seed=42)
    x0, x1, y0, y1 = -1.35, 1.35, 0.35, 1.25
    H = 0.78
    stalls = (-0.95, -0.32, 0.32, 0.95)
    holes = tuple((u - 0.17, u + 0.17, 0.0, 0.6) for u in stalls)
    front, left = block(m, 0, (y0 + y1) / 2, x1 - x0, y1 - y0, 0.0, H, holes_front=holes, holes_left=((0.65, 0.95, 0.3, 0.55),))
    for i, u in enumerate(stalls):
        front.box(u, 0.29, 0.32, 0.58, 0.02, m["dark"], out=-0.012, bevel=False)
        front.box(u, 0.13, 0.3, 0.26, 0.025, m["team"], out=-0.006)  # the half-curtain below
        front.box(u, 0.135, 0.3, 0.02, 0.03, m["gold"], out=0.0, bevel=False)
        front.box(u, 0.62, 0.42, 0.05, 0.05, m["lime"])  # lintel
    mdl._horse_peek(front, stalls[0], 0.5, "grey", turn=-0.2)
    mdl._horse_peek(front, stalls[2], 0.5, "bay", turn=0.25)
    mdl._horse_peek(front, stalls[3], 0.5, "chestnut", turn=-0.1)
    opening(m, left, 0.8, 0.45, w=0.12, h=0.12)
    aspis(m, left, 0.45, 0.48, r=0.09)
    pediment_roof(m, 0, (y0 + y1) / 2, x1 - x0, y1 - y0, H, facing="x", pitch=0.28, seed=42)
    # The veranda.
    for k in range(6):
        pier(m, x0 + 0.08 + k * (x1 - x0 - 0.16) / 5, 0.08, 0.0, 0.62, w=0.08)
    tiled_lean_to(x1 - x0 + 0.04, 0.32, 0.1, (0, y0, 0.74), m["terra"], style="barrel", trim=m["team"], seed=43)

    # The paddock: sand inside a low stuccoed wall coped in red.
    px0, px1, py0, py1 = -1.42, -0.15, -1.42, -0.3
    box((px1 - px0, py1 - py0, 0.012), ((px0 + px1) / 2, (py0 + py1) / 2, 0.006), m["sand"], bevel=False)
    for (a, b) in (((px0, py0), (px1, py0)), ((px0, py0), (px0, py1)), ((px1, py0), (px1, py1 - 0.35)), ((px0, py1), (px1 - 0.4, py1))):
        (ax, ay), (bx, by) = a, b
        ln = math.hypot(bx - ax, by - ay)
        ang = math.atan2(by - ay, bx - ax)
        box((ln + 0.08, 0.08, 0.2), ((ax + bx) / 2, (ay + by) / 2, 0.1), m["stucco"], rot=(0, 0, ang))
        box((ln + 0.1, 0.1, 0.03), ((ax + bx) / 2, (ay + by) / 2, 0.215), m["red"], rot=(0, 0, ang))
    mdl._paddock_horse(-0.85, -0.9, math.radians(-30), "grey", t=0.6, graze=True)
    mdl._trough(m, -1.25, -0.55, rot=math.pi / 2, mat="lime", length=0.4)
    mdl._hay_pile(m, -0.45, -1.2, r=0.13, seed=42)

    # The yard: the chariot, the standard, a herm, amphorae and hay.
    chariot(m, 0.55, -0.55, rot=math.radians(205), s=1.05)
    standard(m, 1.25, -0.15, height=1.3)
    herm(m, 0.0, -0.2, h=0.48)
    amphorae(m, 1.3, -1.2, n=3, rot=0.6, h=0.26)
    mdl._hay_bale(m, 1.05, -0.75, rot=0.3)
    mdl._hay_bale(m, 1.07, -0.75, z=0.14, rot=0.1)
    mdl._cypress(m, 1.5, 1.45, h=0.95, seed=42)


def ballista(m, x, y, rot=0.0, s=1.0):
    """A bolt-thrower on a trestle, aimed toward -X before `rot`: two
    torsion springs in a bronze-capped frame painted team, the bow arms
    drawn back on their string, the slider with a bolt in it."""
    root = mdl._root(x, y, 0.0, rot)
    root.scale = (s, s, s)
    for a in (0.0, 2.1, 4.2):
        box((0.03, 0.03, 0.36), (0.1 + 0.12 * math.cos(a), 0.12 * math.sin(a), 0.16), m["beam"], rot=(0.3 * math.sin(a), -0.3 * math.cos(a), 0), parent=root)
    box((0.05, 0.05, 0.12), (0.1, 0, 0.36), m["beam"], parent=root)
    box((0.6, 0.06, 0.04), (0.08, 0, 0.44), m["beam"], parent=root, ).rotation_euler = (0, math.radians(-6), 0)
    # The spring frame.
    box((0.08, 0.3, 0.035), (-0.12, 0, 0.5), m["team"], parent=root)
    box((0.08, 0.3, 0.035), (-0.12, 0, 0.33), m["team"], parent=root)
    for sy in (-1, 1):
        cylinder(0.03, 0.2, (-0.12, sy * 0.1, 0.415), m["rope"], verts=10, parent=root)
        for zz in (0.52, 0.31):
            cylinder(0.036, 0.02, (-0.12, sy * 0.1, zz), m["bronze"], verts=10, parent=root)
        arm = MeshBuilder("arm")
        arm.tube([(-0.12, sy * 0.1, 0.415), (-0.06, sy * 0.24, 0.42), (0.02, sy * 0.33, 0.43)], 0.014, m["beam"], sides=5)
        arm.finish(parent=root)
        string = MeshBuilder("string")
        string.tube([(0.02, sy * 0.33, 0.43), (0.24, 0.0, 0.47)], 0.004, m["rope"], sides=4)
        string.finish(parent=root)
    cylinder(0.008, 0.5, (0.02, 0, 0.47), m["wood"], verts=6, rot=(0, math.pi / 2 - math.radians(6), 0), parent=root)
    cylinder(0.014, 0.06, (-0.24, 0, 0.485), m["bronze"], verts=6, radius_top=0.0, rot=(0, -math.pi / 2 - math.radians(6), 0), parent=root)
    return root


def treadwheel_crane(m, x, y, rot=0.0, h=1.75):
    """A Roman treadwheel crane, its boom leaning toward -X before `rot`: two
    timbers in an A, guyed back, with a pulley block at the head, a big
    treadwheel at the foot winding the rope, and a column drum hanging."""
    root = mdl._root(x, y, 0.0, rot)
    lean = 0.38
    head = (-lean, 0.0, h)
    boom = MeshBuilder("boom")
    for sy in (-1, 1):
        boom.tube([(0.05, sy * 0.24, 0.0), head], 0.03, m["beam"], sides=6)
    for k in range(3):
        t = 0.25 + 0.22 * k
        boom.tube([(0.05 - (0.05 + lean) * t, -0.24 * (1 - t), h * t), (0.05 - (0.05 + lean) * t, 0.24 * (1 - t), h * t)], 0.015, m["beam"], sides=5)
    boom.tube([head, (0.75, 0.0, 0.02)], 0.008, m["rope"], sides=4)  # the guy
    boom.finish(parent=root)
    box((0.12, 0.6, 0.08), (0.05, 0, 0.04), m["beam"], parent=root)
    box((0.08, 0.06, 0.08), (head[0], 0, h - 0.02), m["wood"], parent=root)
    # The treadwheel, standing beside the boom's foot.
    wc = (0.42, 0.0, 0.42)
    for sy in (-0.1, 0.1):
        ring(0.38, 0.02, (wc[0], sy, wc[2]), m["wood"], rot=(math.pi / 2, 0, 0), parent=root, segments=28)
        for k in range(4):
            box((0.018, 0.018, 0.74), (wc[0], sy, wc[2]), m["beam"], rot=(0, math.pi * k / 4, 0), parent=root)
    for k in range(18):
        a = 2 * math.pi * k / 18
        box((0.04, 0.22, 0.015), (wc[0] + 0.38 * math.cos(a), 0, wc[2] + 0.38 * math.sin(a)), m["wood"], rot=(0, -a, 0), parent=root)
    cylinder(0.04, 0.5, wc, m["beam"], verts=10, rot=(math.pi / 2, 0, 0), parent=root)
    for sy in (-1, 1):
        box((0.05, 0.05, 0.46), (wc[0], sy * 0.24, 0.23), m["beam"], parent=root)
    rope = MeshBuilder("rope")
    rope.tube([(wc[0], 0.0, wc[2]), (head[0], 0.0, h - 0.05)], 0.006, m["rope"], sides=4)
    rope.tube([(head[0], 0.0, h - 0.05), (head[0], 0.0, 0.75)], 0.006, m["rope"], sides=4)
    rope.finish(parent=root)
    cylinder(0.13, 0.16, (head[0], 0.0, 0.66), m["marble"], verts=16, parent=root)  # a column drum
    return root


def siege_factory_mediterranean():
    """An engineers' yard: a stuccoed workshop with a wide doorway under a
    beam lintel and a team pediment, a catapult on the stocks before it; a
    treadwheel crane lifting a column drum, a bolt-thrower in team colours,
    a finished catapult, stone shot, timbers and amphorae."""
    m = mats()
    mdl.dirt_patch(1.5, 1.5, seed=52)
    x0, x1, y0, y1 = -1.38, 0.55, 0.38, 1.32
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    H = 0.9
    opening_ = (-1.05, 0.25, 0.0, 0.72)
    front, left = block(m, cx, cy, x1 - x0, y1 - y0, 0.0, H, holes_front=(opening_,))
    front.box(-0.4, 0.36, 1.3, 0.72, 0.02, m["dark"], out=-0.012, bevel=False)
    front.box(-0.4, 0.76, 1.42, 0.08, 0.07, m["beam"])
    for u in (-1.08, 0.28):
        front.box(u, 0.36, 0.07, 0.72, 0.06, m["lime"])
        mdl._wall_banner(m, front, u, H - 0.06, w=0.1, h=0.36, out=0.03)
    opening(m, left, 0.85, 0.5, w=0.12, h=0.14)
    aspis(m, left, 0.55, 0.52, r=0.09)
    pediment_roof(m, cx, cy, x1 - x0, y1 - y0, H, facing="x", pitch=0.28, seed=52)

    mdl._siege_engine("catapult", -0.45, -0.05, math.radians(180), s=0.75, built=False)
    mdl._siege_engine("catapult", 0.15, -1.05, math.radians(215), s=0.8)
    treadwheel_crane(m, 1.05, 0.55, rot=math.radians(-90), h=1.8)
    ballista(m, -1.0, -0.8, rot=math.radians(-25), s=1.1)
    mdl._stone_pile(m, -0.45, -1.2, seed=53)
    mdl._stone_pile(m, 0.95, -0.4, n=4, seed=54)
    mdl._log_stack(m, 1.15, -1.0, rows=(2, 1), length=0.6, rot=math.pi / 2)
    amphorae(m, -1.3, -0.25, n=3, rot=math.pi / 2, h=0.26)


# Economy ------------------------------------------------------------------------


def threshing_floor(m, x, y, r, stage):
    """A round paved threshing floor kerbed with stones; heaped with grain
    and chaff after the harvest, sheaves waiting on it when the wheat is
    ripe, and the threshing sledge leaning on its kerb before."""
    rng = random.Random(7)
    cylinder(r, 0.03, (x, y, 0.015), m["pave"], verts=28)
    for k in range(22):
        a = 2 * math.pi * k / 22
        st = sphere(0.05, (x + r * math.cos(a), y + r * math.sin(a), 0.03), m["lime"], scale=(1.2, 1.0, 0.7), subdiv=1)
        st.rotation_euler = (0, 0, a + rng.uniform(-0.3, 0.3))
    if stage == "harvested":
        heap = sphere(0.22, (x + 0.05, y, 0.03), m["wheat"], scale=(1.2, 1.0, 0.45), subdiv=3)
        lumpy(heap, strength=0.02, size=0.06, seed=3)
        sphere(0.13, (x - 0.2, y + 0.14, 0.03), m["straw"], scale=(1.1, 1.0, 0.5), subdiv=2)
    elif stage == "ripe":
        plants = fields.Plants("threshing_sheaves")
        for k in range(3):
            a = 0.6 + k * 1.9
            fields.sheaf(plants, rng, mdl.Vector((x + 0.18 * math.cos(a), y + 0.18 * math.sin(a), 0.03)), mdl.Vector((0.2, 0.05, 0.0)), height=0.2)
        plants.finish()
    else:
        sledge = box((0.32, 0.18, 0.03), (x - r - 0.02, y + 0.1, 0.1), m["wood"])
        sledge.rotation_euler = (0, math.radians(60), 0)


def beehives(m, x, y):
    """Clay hives laid on their sides in two rows on a low stone stand."""
    box((0.42, 0.24, 0.06), (x, y, 0.03), m["lime"])
    for k in range(3):
        cylinder(0.055, 0.22, (x - 0.13 + k * 0.13, y, 0.115), m["clay"], verts=12, rot=(math.pi / 2, 0, 0))
        cylinder(0.04, 0.01, (x - 0.13 + k * 0.13, y - 0.112, 0.115), m["dark"], verts=10, rot=(math.pi / 2, 0, 0))
    for k in range(2):
        cylinder(0.055, 0.22, (x - 0.065 + k * 0.13, y, 0.22), m["clay"], verts=12, rot=(math.pi / 2, 0, 0))


def ard(m, x, y, rot=0.0):
    """A wooden ard plough lying on the ground: a share, a stilt and a long
    beam."""
    root = mdl._root(x, y, 0.0, rot)
    tool = MeshBuilder("ard")
    tool.tube([(0.0, 0, 0.02), (0.18, 0, 0.03)], 0.02, m["beam"], sides=5)
    tool.tube([(0.02, 0, 0.02), (-0.05, 0, 0.2)], 0.014, m["beam"], sides=5)
    tool.tube([(0.1, 0, 0.03), (0.55, 0.0, 0.12)], 0.016, m["beam"], sides=5)
    tool.finish(parent=root)
    box((0.07, 0.03, 0.015), (0.2, 0, 0.03), m["iron"], parent=root)


def farm_mediterranean(stage="ripe"):
    """A wheat field at one stage of its season, its back sides closed by a
    low stuccoed wall coped in red; a round threshing floor and clay
    beehives at the side; and in the front corner a little farmhouse with a
    team pediment and door curtain, storage jars, an ard and the farm's
    team pennant."""
    m = mats()
    h = mdl.FARM_HALF
    e = h - 0.06
    mdl.dirt_patch(h, h, seed=35)
    box((2 * h - 0.1, 2 * h - 0.1, 0.04), (0, 0, 0.02), m["soil"])
    soil = fields.soil_material("anc_med_field_soil", (0.4, 0.29, 0.18), (0.22, 0.15, 0.09))
    if stage == fields.PIGS:
        fields.pig_pen(-0.36, e - 0.06, -e + 0.06, e - 0.06, seed=44)
    else:
        fields.wheat_field(stage, -0.36, e - 0.06, -e + 0.06, e - 0.06, seed=44, soil=soil, stooks=((0.1, -0.8), (0.75, 0.1), (0.2, 0.85), (1.0, -1.0)))
    stage = fields.crop_stage(stage)
    # The back walls.
    for (a, b) in (((-e, e), (e, e)), ((e, -e), (e, e))):
        (ax, ay), (bx, by) = a, b
        ln = math.hypot(bx - ax, by - ay)
        ang = math.atan2(by - ay, bx - ax)
        box((ln + 0.08, 0.08, 0.14), ((ax + bx) / 2, (ay + by) / 2, 0.07), m["stucco"], rot=(0, 0, ang))
        box((ln + 0.1, 0.1, 0.025), ((ax + bx) / 2, (ay + by) / 2, 0.152), m["red"], rot=(0, 0, ang))
    # The side yard: threshing floor, hives, a path.
    box((0.95, 2.05, 0.012), (-0.95, 0.45, 0.046), tint(m["dirt"], 1.2), bevel=False)
    threshing_floor(m, -0.92, 0.88, 0.4, stage)
    beehives(m, -1.08, 0.1)
    mdl._path(m, [(-0.75, -0.6), (-0.8, 0.0), (-0.65, 0.45)], seed=35, r=0.06, mat="lime")

    # The farmhouse in the front corner.
    fx, fy, fw, fd, fh = -1.1, -1.12, 0.62, 0.52, 0.46
    front, left = block(m, fx, fy, fw, fd, 0.0, fh, holes_front=((fx - 0.08, fx + 0.12, 0.0, 0.4),))
    doorway(m, front, fx + 0.02, w=0.16, h=0.32, kind="curtain", frame="lime")
    opening(m, left, fy + 0.05, 0.3, w=0.08, h=0.08)
    pediment_roof(m, fx, fy, fw, fd, fh, facing="x", pitch=0.32, seed=36, overhang=0.06)
    pithos(m, -0.62, -1.32, h=0.34)
    pithos(m, -0.55, -1.08, h=0.3)
    ard(m, -1.38, -0.7, rot=math.radians(80))
    mdl._pennant(m, -0.48, -e + 0.03, 0.72)


def basket(m, x, y, fill="ore", r=0.09):
    """A wicker basket heaped with `fill`."""
    cylinder(r * 0.85, r * 1.3, (x, y, r * 0.65), m["straw"], verts=12, radius_top=r)
    ring(r, 0.01, (x, y, r * 1.3), m["straw"], segments=14)
    heap = sphere(r * 0.95, (x, y, r * 1.3), m[fill], scale=(1, 1, 0.5), subdiv=2)
    lumpy(heap, strength=0.02, size=0.04, seed=int(x * 50 + y * 30))


def pit_saw(m, x, y, rot=0.0):
    """A sawpit along X before `rot`: the dark pit, a log across trestles
    over it, and the frame saw standing in its cut."""
    root = mdl._root(x, y, 0.0, rot)
    box((0.7, 0.24, 0.012), (0, 0, 0.006), m["dark"], parent=root, bevel=False)
    for sy in (-1, 1):
        box((0.74, 0.04, 0.04), (0, sy * 0.14, 0.02), m["beam"], parent=root)
    for dx in (-0.25, 0.25):
        box((0.05, 0.34, 0.05), (dx, 0, 0.22), m["beam"], parent=root)
        for sy in (-1, 1):
            box((0.04, 0.04, 0.22), (dx, sy * 0.15, 0.1), m["beam"], parent=root)
    cylinder(0.08, 0.86, (0.0, 0, 0.32), m["bark"], verts=10, rot=(0, math.pi / 2, 0), parent=root)
    cylinder(0.07, 0.01, (-0.435, 0, 0.32), tint(m["wood"], 1.35, warm=0.05), verts=10, rot=(0, math.pi / 2, 0), parent=root)
    box((0.3, 0.02, 0.012), (0.12, 0, 0.34), tint(m["wood"], 1.3), parent=root, bevel=False)  # the cut
    # The frame saw upright in the cut.
    fx = 0.12
    for zz in (0.08, 0.78):
        box((0.03, 0.26, 0.03), (fx, 0, zz), m["beam"], parent=root)
    for sy in (-1, 1):
        box((0.025, 0.025, 0.72), (fx, sy * 0.12, 0.43), m["beam"], parent=root)
    box((0.006, 0.04, 0.7), (fx, 0, 0.43), m["metal"], parent=root, bevel=False)


def lumber_camp_mediterranean():
    """A woodcutters' camp: a timber shelter under a tiled roof with a team
    tympanum over a sawpit where a frame saw stands in a log; a log stack,
    an ox cart of logs, a chopping block, and a herm by the path."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=37)
    sx, sy, sw, sd = 0.3, 0.42, 1.0, 0.8
    for x in (sx - sw / 2 + 0.05, sx + sw / 2 - 0.05):
        for y in (sy - sd / 2 + 0.05, sy + sd / 2 - 0.05):
            cylinder(0.04, 0.64, (x, y, 0.32), m["bark"], verts=8)
            box((0.12, 0.12, 0.04), (x, y, 0.02), m["lime"])
    for y in (sy - sd / 2 + 0.05, sy + sd / 2 - 0.05):
        box((sw + 0.04, 0.07, 0.07), (sx, y, 0.66), m["beam"])
    pediment_roof(m, sx, sy, sw, sd, 0.69, facing="x", pitch=0.3, seed=37, overhang=0.06, acroteria=False, antefixes=False)
    pit_saw(m, sx, sy, rot=0.0)
    mdl._log_stack(m, -0.45, -0.45, rows=(3, 2, 1), length=0.72)
    mdl._cart(m, 0.45, -0.5, rot=math.radians(10), load="logs", seed=37)
    mdl._chopping_block(m, -0.55, 0.3)
    mdl._wood_chips(m, -0.5, 0.3, seed=37)
    herm(m, -0.82, -0.85, h=0.5)
    amphorae(m, 0.88, 0.62, n=2, rot=math.pi / 2, h=0.24)
    mdl._pennant(m, 0.88, -0.88, 1.0)


def mine_mediterranean():
    """A silver mine: a trabeated limestone adit into the hill, a shaft with
    a windlass over it, an ore-washing table with its channel and cistern
    under a team awning, baskets of ore, a bronze lamp-stand and amphorae
    of water."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=39)
    mdl._mine_mound(m, seed=8, x=0.3, y=0.42)
    # The adit.
    ax, ay = 0.05, -0.12
    box((0.36, 0.3, 0.5), (ax, ay + 0.12, 0.25), m["dark"], bevel=False)
    for s in (-1, 1):
        box((0.12, 0.14, 0.52), (ax + s * 0.24, ay, 0.26), m["lime"])
    box((0.62, 0.16, 0.13), (ax, ay, 0.58), m["lime"])
    box((0.66, 0.18, 0.03), (ax, ay, 0.66), m["marble"])
    box((0.3, 0.005, 0.05), (ax, ay - 0.083, 0.58), m["red"], bevel=False)
    mdl._rails(m, ax, ay - 0.08, -0.75, sleeper="beam")
    # The shaft and its windlass.
    wx, wy = 0.62, -0.42
    box((0.34, 0.34, 0.12), (wx, wy, 0.06), m["lime"])
    box((0.22, 0.22, 0.01), (wx, wy, 0.121), m["dark"], bevel=False)
    for s in (-1, 1):
        box((0.04, 0.04, 0.42), (wx, wy + s * 0.2, 0.21), m["beam"])
    cylinder(0.04, 0.42, (wx, wy, 0.4), m["wood"], verts=10, rot=(math.pi / 2, 0, 0))
    box((0.02, 0.02, 0.14), (wx - 0.06, wy - 0.23, 0.36), m["beam"])
    cylinder(0.005, 0.26, (wx, wy - 0.05, 0.27), m["rope"], verts=4)
    basket(m, wx, wy - 0.05, r=0.05)
    # The washery under a team awning.
    tx, ty = -0.52, -0.42
    box((0.44, 0.26, 0.16), (tx, ty, 0.08), m["stucco"])
    box((0.4, 0.2, 0.012), (tx, ty, 0.165), m["water"], bevel=False)
    cylinder(0.13, 0.18, (tx - 0.05, ty + 0.3, 0.09), m["stucco"], verts=16)
    cylinder(0.11, 0.01, (tx - 0.05, ty + 0.3, 0.175), m["water"], verts=16)
    mdl._sheet(((tx - 0.3, ty - 0.24, 0.52), (tx + 0.3, ty - 0.24, 0.52), (tx - 0.3, ty + 0.5, 0.62), (tx + 0.3, ty + 0.5, 0.62)), [m["team"]], sag=0.03, valance=0.06)
    for x in (tx - 0.28, tx + 0.28):
        cylinder(0.014, 0.52, (x, ty - 0.24, 0.26), m["beam"], verts=6)
        cylinder(0.014, 0.62, (x, ty + 0.5, 0.31), m["beam"], verts=6)
    basket(m, -0.15, -0.78)
    basket(m, 0.08, -0.86, fill="rock")
    mdl._ore_heap(m, 0.78, 0.05, seed=40, radius=0.16)
    # A bronze lamp-stand, amphorae of water, a pick.
    cylinder(0.04, 0.03, (-0.72, 0.15, 0.015), m["bronze"], verts=10)
    cylinder(0.01, 0.6, (-0.72, 0.15, 0.32), m["bronze"], verts=6)
    cylinder(0.04, 0.03, (-0.72, 0.15, 0.62), m["bronze"], verts=10, radius_top=0.05)
    sphere(0.02, (-0.72, 0.15, 0.66), m["hot"], scale=(1, 1, 1.6), subdiv=1)
    amphorae(m, -0.82, -0.05, n=2, rot=math.pi / 2, h=0.24)
    mdl._lean_tool(m, Wall("-y", ay - 0.07), ax + 0.42, "pick", h=0.44)
    mdl._pennant(m, 0.85, -0.85, 1.05)


def granary_mediterranean():
    """A horreum on a raised floor: stuccoed walls with tall vent slits over
    a dark underfloor between limestone piers, a team pediment and a team
    door curtain up the loading steps; in the yard big storage jars sunk
    in the ground, sacks under a team cloth, a bronze grain measure, a cart
    and amphorae."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=52)
    gx, gy, gw, gd = -0.15, 0.4, 1.3, 0.85
    x0, y0 = gx - gw / 2, gy - gd / 2
    box((gw, gd, 0.22), (gx, gy, 0.11), m["dark"], bevel=False)
    for k in range(8):
        pier(m, x0 + 0.04 + k * (gw - 0.08) / 7, y0 + 0.04, 0.0, 0.22, w=0.07)
    for k in range(1, 5):
        pier(m, x0 + 0.04, y0 + 0.04 + k * (gd - 0.08) / 4, 0.0, 0.22, w=0.07)
    box((gw + 0.06, gd + 0.06, 0.05), (gx, gy, 0.245), m["lime"])
    vents = tuple((x0 + 0.15 + k * 0.25 - 0.025, x0 + 0.15 + k * 0.25 + 0.025, 0.0, 2.0) for k in (0, 2, 4))
    door = (gx + 0.1, gx + 0.34, 0.0, 2.0)
    front, left = block(m, gx, gy, gw, gd, 0.27, 0.98, holes_front=vents + (door,))
    for k in (0, 2, 4):
        front.box(x0 + 0.15 + k * 0.25, 0.68, 0.05, 0.36, 0.02, m["dark"], out=-0.012, bevel=False)
    for u in (gy - 0.2, gy + 0.05, gy + 0.3):
        left.box(u, 0.68, 0.05, 0.36, 0.02, m["dark"], out=-0.012, bevel=False)
    doorway(m, front, gx + 0.22, w=0.2, h=0.44, z0=0.27, kind="curtain")
    for k in range(3):
        box((0.36, 0.09, 0.09 * (k + 1)), (gx + 0.22, y0 - 0.3 + k * 0.09 + 0.045, 0.045 * (k + 1)), m["lime"])
    box((0.36, 0.12, 0.27), (gx + 0.22, y0 - 0.03, 0.135), m["lime"])
    pediment_roof(m, gx, gy, gw, gd, 0.98, facing="x", pitch=0.3, seed=52, overhang=0.06)
    # The yard.
    for k, (x, y) in enumerate(((-0.7, -0.35), (-0.42, -0.45), (-0.72, -0.72), (-0.42, -0.78))):
        cylinder(0.15, 0.015, (x, y, 0.008), tint(m["clay"], 0.7), verts=16)
        pithos(m, x, y, h=0.36, sunk=0.1, lid=k != 1)
    for k, (x, y) in enumerate(((0.42, -0.55), (0.58, -0.45), (0.5, -0.68))):
        mdl._sack(m, x, y, rot=k * 0.7, r=0.08)
    mdl._sheet(((0.3, -0.82, 0.12), (0.72, -0.82, 0.12), (0.3, -0.32, 0.2), (0.72, -0.32, 0.2)), [m["team"]], sag=-0.05, valance=0.0)
    cylinder(0.07, 0.12, (0.05, -0.62, 0.06), m["bronze"], verts=14, radius_top=0.06)  # the modius
    ring(0.065, 0.01, (0.05, -0.62, 0.12), m["bronze"], segments=14)
    amphorae(m, 0.8, 0.15, n=3, rot=math.pi / 2, h=0.26)
    mdl._pennant(m, 0.86, -0.86, 1.05)


def spoked_wheel(m, x, y, z=0.0, r=0.14, rot=0.0, lean=0.25):
    """A finished cart wheel standing on its rim, leaning back `lean`."""
    root = mdl._root(x, y, z + r, rot)
    root.rotation_euler = (lean, 0, rot)
    ring(r, 0.016, (0, 0, 0), m["wood"], rot=(math.pi / 2, 0, 0), parent=root, segments=20)
    for k in range(4):
        box((0.012, 0.012, 2 * r), (0, 0, 0), m["beam"], rot=(0, math.pi * k / 4, 0), parent=root)
    cylinder(0.03, 0.06, (0, 0, 0), m["beam"], verts=10, rot=(math.pi / 2, 0, 0), parent=root)


def frame_saw_bench(m, x, y, rot=0.0):
    """A beam on two trestles along X before `rot`, half sawn into planks by
    a big two-man frame saw standing in the cut."""
    root = mdl._root(x, y, 0.0, rot)
    for dx in (-0.3, 0.3):
        box((0.05, 0.3, 0.04), (dx, 0, 0.3), m["beam"], parent=root)
        for sy in (-1, 1):
            box((0.04, 0.04, 0.32), (dx, sy * 0.11, 0.15), m["beam"], rot=(sy * 0.25, 0, 0), parent=root)
    box((0.95, 0.12, 0.12), (0.0, 0, 0.38), m["wood"], parent=root)
    for dz in (-0.03, 0.03):
        box((0.4, 0.125, 0.006), (0.27, 0, 0.38 + dz), tint(m["wood"], 0.7), parent=root, bevel=False)
    fx = 0.05
    for zz in (0.12, 0.66):
        box((0.03, 0.38, 0.03), (fx, 0, zz), m["beam"], parent=root)
    for sy in (-1, 1):
        box((0.025, 0.025, 0.58), (fx, sy * 0.17, 0.39), m["beam"], parent=root)
        box((0.02, 0.1, 0.02), (fx, sy * 0.24, 0.66), m["beam"], parent=root)  # handles
    box((0.006, 0.04, 0.54), (fx, 0, 0.39), m["metal"], parent=root, bevel=False)
    mdl._sawdust(m, x, y, r=0.12, seed=3)


def lumber_mill_mediterranean():
    """A carpenters' workshop: a stuccoed shop with a team pediment, a team
    awning on poles over a beam being sawn into planks on trestles with a
    two-man frame saw; stacked planks, finished cart wheels leaning on the
    wall, a log stack and an amphora."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=55)
    wx, wy, ww, wd, wh = 0.25, 0.48, 1.1, 0.75, 0.62
    door = (wx + 0.12, wx + 0.42, 0.0, 0.5)
    front, left = block(m, wx, wy, ww, wd, 0.0, wh, holes_front=(door,))
    front.box(wx + 0.27, 0.23, 0.3, 0.46, 0.02, m["dark"], out=-0.012, bevel=False)
    front.box(wx + 0.27, 0.49, 0.42, 0.06, 0.05, m["beam"])
    opening(m, front, wx - 0.3, 0.4, w=0.12, h=0.12)
    opening(m, left, wy + 0.1, 0.4, w=0.12, h=0.12)
    pediment_roof(m, wx, wy, ww, wd, wh, facing="x", pitch=0.3, seed=55, overhang=0.06)
    awning(m, wx - 0.5, wx + 0.05, wy - wd / 2, -0.35, wh - 0.05, 0.5)
    frame_saw_bench(m, -0.15, -0.38, rot=0.0)
    mdl._planks(m, 0.62, -0.55, levels=4, length=0.6)
    for k in range(2):
        spoked_wheel(m, -0.75 + 0.02 * k, 0.15 + k * 0.22, rot=math.pi / 2, lean=0.2)
    mdl._log_stack(m, -0.62, -0.75, rows=(2, 1), length=0.42, r=0.07, rot=math.pi / 2)
    mdl._amphora(m, 0.88, 0.0, h=0.24, mat="clay")
    mdl._pennant(m, 0.86, -0.86, 1.05)


def oxhide_ingots(m, x, y, n=5, rot=0.0):
    """Copper ingots cast in the oxhide shape, a flat slab with its four
    corners drawn out, stacked crosswise."""
    root = mdl._root(x, y, 0.0, rot)
    cu = m["copper_ingot"]
    for k in range(n):
        layer = mdl._root(0, 0, 0.012 + k * 0.026, (k % 2) * 0.35)
        layer.parent = root
        box((0.2, 0.11, 0.022), (0, 0, 0), cu, parent=layer)
        for sx in (-1, 1):
            for sy in (-1, 1):
                box((0.06, 0.04, 0.022), (sx * 0.11, sy * 0.06, 0), cu, rot=(0, 0, sx * sy * 0.6), parent=layer)


def shaft_furnace(m, x, y, h=0.62):
    """A clay shaft furnace: a tapering daubed stack, glowing at the top and
    at its tapping hole."""
    body = cylinder(0.2, h, (x, y, h / 2), m["clay"], verts=16, radius_top=0.11)
    lumpy(body, strength=0.012, size=0.05, seed=int(x * 100))
    cylinder(0.09, 0.02, (x, y, h + 0.003), m["fire"], verts=12)
    sphere(0.05, (x, y, h + 0.03), m["hot"], scale=(1, 1, 0.6), subdiv=1)
    box((0.08, 0.04, 0.07), (x - 0.02, y - 0.18, 0.08), m["fire"], bevel=False)
    cylinder(0.04, 0.12, (x + 0.16, y - 0.08, 0.14), m["clay"], verts=8, rot=(0, math.radians(70), 0.5))


def smelter_mediterranean():
    """A bronze foundry: a stuccoed back wall with a team banner under a
    tiled lean-to on posts, shaft furnaces glowing beneath it with bellows;
    in the yard a casting pit where a bronze statue stands half freed from
    its clay mould, a crucible of molten metal, oxhide copper ingots,
    charcoal and amphorae."""
    m = mats()
    m["copper_ingot"] = paint("anc_med_copper", (0.7, 0.36, 0.2), (0.46, 0.2, 0.1), roughness=0.45, metallic=0.6, scale=8)
    mdl.dirt_patch(1.0, 1.0, seed=58)
    box((1.8, 0.16, 0.82), (0.0, 0.82, 0.41), tint(m["stucco"], 0.95))
    back = Wall("-y", 0.74)
    back.box(0.0, 0.03, 1.82, 0.06, 0.03, m["lime"])
    back.box(0.0, 0.14, 1.8, 0.16, 0.006, m["red"], bevel=False)
    box((0.16, 0.16, 0.82), (-0.9, 0.82, 0.41), m["stucco"])
    mdl._wall_banner(m, back, -0.45, 0.74, w=0.18, h=0.4, out=0.0)
    mdl._wall_banner(m, back, 0.45, 0.74, w=0.18, h=0.4, out=0.0)
    for x in (-0.85, 0.0, 0.85):
        pier(m, x, 0.32, 0.0, 0.7, w=0.08)
    box((1.82, 0.08, 0.06), (0.0, 0.32, 0.73), m["beam"])
    tiled_lean_to(1.8, 0.5, 0.16, (0.0, 0.8, 0.92), m["terra"], style="barrel", trim=m["team"], seed=58)
    shaft_furnace(m, -0.52, 0.08, h=0.6)
    shaft_furnace(m, 0.2, 0.12, h=0.54)
    mdl._bellows(m, -0.18, 0.0, rot=math.pi)
    sphere(0.18, (0.62, 0.15, 0.0), m["charcoal"], scale=(1.2, 1.0, 0.6), subdiv=2)
    for k, x in enumerate((-0.5, -0.2, 0.2, 0.5)):
        cylinder(0.035, 0.14, (x, 0.6, 0.07), m["clay"], verts=10, radius_top=0.045)  # moulds waiting
    # The casting pit and its statue.
    px, py = -0.4, -0.5
    cylinder(0.26, 0.012, (px, py, 0.006), m["dark"], verts=20)
    ring(0.27, 0.03, (px, py, 0.02), m["clay"], segments=20)
    statue(m, px, py, 0.0, s=0.95, rot=math.radians(-20), spear=False)
    mould = cylinder(0.13, 0.28, (px, py, 0.14), m["clay"], verts=14, radius_top=0.11)
    lumpy(mould, strength=0.015, size=0.05, seed=5)
    cylinder(0.07, 0.08, (0.15, -0.3, 0.04), m["clay"], verts=12, radius_top=0.08)  # the crucible
    cylinder(0.065, 0.01, (0.15, -0.3, 0.075), m["hot"], verts=12)
    oxhide_ingots(m, 0.55, -0.6, n=5, rot=0.3)
    oxhide_ingots(m, 0.3, -0.78, n=3, rot=-0.4)
    amphorae(m, -0.85, -0.35, n=2, rot=math.pi / 2, h=0.24)
    mdl._pennant(m, 0.86, -0.86, 1.05)


# Civic ---------------------------------------------------------------------------


def _profile(kind, a, b, n=10):
    """A pediment's outline in (u, z): a triangle, or a segment of an
    ellipse, `a` half wide and `b` high."""
    if kind == "triangle":
        return [(-a, 0.0), (a, 0.0), (0.0, b)]
    return [(-a, 0.0), (a, 0.0)] + [(a * math.cos(math.pi * k / n), b * math.sin(math.pi * k / n)) for k in range(1, n)]


def aedicula_top(m, x, y_front, z, w, kind="triangle", depth=0.16):
    """An entablature block across a pair of columns at x, its front at
    y_front, with a team frieze, crowned by a triangular or segmental
    pediment with a team tympanum."""
    box((w + 0.06, depth, 0.12), (x, y_front + depth / 2, z + 0.06), m["marble"])
    Wall("-y", y_front).box(x, z + 0.065, w, 0.04, 0.006, m["team"], bevel=False)
    mb = MeshBuilder("aedicula")
    zp = z + 0.12
    outer = _profile(kind, w / 2 + 0.05, w * 0.3 + 0.04)
    inner = _profile(kind, w / 2 - 0.03, w * 0.3 - 0.04)
    mb.loft([[(x + u, y_front, zp + v) for u, v in outer], [(x + u, y_front + depth, zp + v) for u, v in outer]], m["marble"])
    mb.loft([[(x + u, y_front - 0.008, zp + 0.025 + v) for u, v in inner], [(x + u, y_front + 0.01, zp + 0.025 + v) for u, v in inner]], m["team"])
    mb.finish()
    sphere(0.035, (x, y_front + 0.02, zp + w * 0.3 + 0.08), m["gold"], scale=(1.0, 0.5, 1.3), subdiv=1)


def library_mediterranean():
    """A library behind a two-storey columned façade up a broad flight of
    steps: paired Corinthian columns on pedestals, statues in niches
    between them, bronze and team-curtained doors, and above, three
    aediculae with triangular and segmental pediments in team colour round
    barred windows, under a low tiled roof; scroll boxes, a bench and
    cypresses before it."""
    m = mats()
    mdl.dirt_patch(1.5, 1.5, seed=41)
    P = 0.32
    podium(m, 0, 0.45, 2.6, 1.85, P, seed=41)
    steps(m, 0, -0.95, 2.3, P, n=4, tread=0.1)
    bx0, bx1, by0, by1 = -1.12, 1.12, -0.12, 1.25
    Z1, Z2 = P + 0.95, P + 1.72
    door_u = ((-0.6, 0.24), (0.0, 0.32), (0.6, 0.24))
    holes = tuple((u - w / 2 - 0.05, u + w / 2 + 0.05, 0.0, P + 0.75) for u, w in door_u)
    front, left = block(m, 0, (by0 + by1) / 2, bx1 - bx0, by1 - by0, P, Z2 + 0.12, mat="stucco", seed=42, cornice=False, holes_front=holes)
    front.box(0.0, P + 0.86, bx1 - bx0, 1.72, 0.012, m["marble"], bevel=False)  # the façade's marble face
    for u, w in door_u:
        doorway(m, front, u, w=w, h=0.5 if w < 0.3 else 0.6, z0=P, kind="bronze" if w > 0.3 else "curtain")
    # The lower order: column pairs on pedestals, a niche with a statue
    # between each pair, the entablature broken forward over them.
    yc = by0 - 0.2
    for k, x in enumerate((-0.92, -0.3, 0.3, 0.92)):
        box((0.36, 0.26, 0.16), (x, yc + 0.02, P + 0.08), m["marble"])
        for s in (-1, 1):
            corinthian(m, x + s * 0.1, yc, P + 0.16, 0.8, r=0.05)
        front.box(x, P + 0.52, 0.12, 0.42, 0.02, m["dark"], out=-0.012, bevel=False)
        statue(m, x, by0 - 0.04, P + 0.3, s=0.62, mat="marble", spear=False)
        box((0.36, 0.3, 0.08), (x, yc + 0.04, Z1 + 0.04), m["marble"])
        Wall("-y", yc - 0.11).box(x, Z1 + 0.04, 0.34, 0.04, 0.006, m["team"], bevel=False)
        box((0.4, 0.34, 0.04), (x, yc + 0.04, Z1 + 0.1), m["marble"])
    front.box(0.0, Z1 + 0.06, bx1 - bx0, 0.12, 0.04, m["marble"])
    # The upper order: three aediculae straddling the pairs below.
    yu = by0 - 0.14
    for k, (x, kind) in enumerate(((-0.61, "segment"), (0.0, "triangle"), (0.61, "segment"))):
        for s in (-1, 1):
            ionic(m, x + s * 0.2, yu, Z1 + 0.12, 0.56, r=0.042)
        opening(m, front, x, Z1 + 0.42, w=0.16, h=0.24)
        aedicula_top(m, x, yu - 0.08, Z1 + 0.68, 0.46, kind=kind)
    for x in (-0.31, 0.31):
        mdl._wall_banner(m, front, x, Z1 + 0.62, w=0.1, h=0.36, out=0.0)
    front.box(0.0, Z2 + 0.08, bx1 - bx0 + 0.06, 0.08, 0.06, m["marble"])
    for u in (0.25, 0.75):
        opening(m, left, u, Z1 + 0.42, w=0.12, h=0.2)
        opening(m, left, u, P + 0.45, w=0.12, h=0.2)
    tiled_hip(bx1 - bx0, by1 - by0, 0.3, (0, (by0 + by1) / 2, Z2 + 0.12), m["terra"], style="barrel", overhang=0.06, ridge=0.9, trim=m["marble"], seed=41)
    # Before it.
    mdl._capsa(m, 1.3, -1.0, seed=41)
    mdl._capsa(m, 1.12, -1.18, n=4, seed=42)
    box((0.14, 0.5, 0.05), (-1.32, -0.95, 0.17), m["marble"])
    for dy in (-0.18, 0.18):
        box((0.1, 0.1, 0.15), (-1.32, -0.95 + dy, 0.075), m["marble"])
    mdl._cypress(m, -1.42, 0.75, h=1.05, seed=41)
    mdl._cypress(m, 1.42, 1.25, h=1.0, seed=42)
    mdl._cypress(m, 1.45, 0.35, h=0.9, seed=43)


def tholos(m, x, y, r=0.42, h=0.85, fountain=True):
    """A round pavilion: a stepped base, a ring of Ionic columns, a round
    entablature with a team frieze, a conical roof of tiles and a gilt
    finial; a fountain basin inside."""
    cylinder(r + 0.14, 0.07, (x, y, 0.035), m["marble"], verts=28)
    cylinder(r + 0.07, 0.07, (x, y, 0.105), m["marble"], verts=28)
    z0 = 0.14
    n = 8
    for k in range(n):
        a = 2 * math.pi * (k + 0.5) / n
        ionic(m, x + r * math.cos(a), y + r * math.sin(a), z0, h, r=0.045)
    z = z0 + h
    cylinder(r + 0.06, 0.07, (x, y, z + 0.035), m["marble"], verts=28)
    cylinder(r + 0.055, 0.06, (x, y, z + 0.1), m["team"], verts=28)
    cylinder(r + 0.1, 0.04, (x, y, z + 0.15), m["marble"], verts=28)
    roof = cylinder(r + 0.13, 0.42, (x, y, z + 0.38), m["terra"], verts=28, radius_top=0.03)
    for k in range(14):
        a = 2 * math.pi * k / 14
        rr = r + 0.13
        mb = MeshBuilder("rib")
        mb.tube([(x + rr * math.cos(a), y + rr * math.sin(a), z + 0.17), (x + 0.03 * math.cos(a), y + 0.03 * math.sin(a), z + 0.59)], 0.018, tint(m["terra"], 0.85), sides=5)
        mb.finish()
        box((0.03, 0.012, 0.05), (x + (rr + 0.005) * math.cos(a), y + (rr + 0.005) * math.sin(a), z + 0.19), m["terra"], rot=(0, 0, a + math.pi / 2))
    cylinder(0.05, 0.06, (x, y, z + 0.62), m["gold"], verts=10)
    sphere(0.045, (x, y, z + 0.7), m["gold"], subdiv=2)
    if fountain:
        cylinder(r * 0.6, 0.14, (x, y, z0 + 0.07), m["marble"], verts=20)
        cylinder(r * 0.52, 0.01, (x, y, z0 + 0.13), m["water"], verts=20)
        cylinder(0.035, 0.3, (x, y, z0 + 0.2), m["marble"], verts=10)
        cylinder(0.1, 0.04, (x, y, z0 + 0.35), m["bronze"], verts=12, radius_top=0.12)
    return roof


def shop_front(m, wall, u, z0=0.0, w=0.44, h=0.56, goods="amphorae", g=None, inward=1.0):
    """A shop (taberna) open onto the street: a dark interior behind a
    masonry counter with goods on it, a beam lintel over the opening."""
    wall.box(u, z0 + h / 2, w, h, 0.02, m["dark"], out=-0.012, bevel=False)
    wall.box(u, z0 + h + 0.03, w + 0.1, 0.06, 0.05, m["beam"])
    wall.box(u - w / 4, z0 + 0.13, w / 2, 0.26, 0.12, m["stucco"], out=-0.02)
    wall.box(u - w / 4, z0 + 0.27, w / 2 + 0.02, 0.025, 0.14, m["marble"], out=-0.02)
    p = wall.pt(u - w / 4, z0 + 0.28, 0.05)
    if goods == "amphorae":
        for k in range(2):
            q = wall.pt(u - w / 4 - 0.06 + k * 0.12, z0 + 0.28, 0.05)
            mdl._amphora(m, q[0], q[1], z=q[2], h=0.18, mat="clay")
    else:
        mdl._heap(m, p[0], p[1], p[2], g[goods], r=0.07, seed=int(u * 10), tray="basket")


def mensa_ponderaria(m, x, y, rot=0.0):
    """The market's table of measures: a marble slab on two legs with round
    hollows of each size cut in it."""
    root = mdl._root(x, y, 0.0, rot)
    for dx in (-0.16, 0.16):
        box((0.06, 0.18, 0.26), (dx, 0, 0.13), m["marble"], parent=root)
    box((0.48, 0.24, 0.06), (0, 0, 0.29), m["marble"], parent=root)
    for k, r in enumerate((0.05, 0.04, 0.03)):
        cylinder(r, 0.01, (-0.13 + k * 0.12, 0, 0.32), m["dark"], verts=12, parent=root)


def market_mediterranean():
    """A macellum: a paved court with a round tholos in the middle, its
    Ionic columns round a fountain under a cone of tiles; rows of shops
    along two sides, open onto the court under team awnings and tiled
    lean-tos, their counters set with amphorae and baskets; stalls, a
    table of measures and amphorae in the court."""
    m = mats()
    g = mdl._market_mats()
    mdl.dirt_patch(1.5, 1.5, seed=82, mat=m["pave"])
    paving(m, 0, 0, 2.94, 2.94, h=0.025, joints=0.3)
    # The back row of shops, open toward -y.
    bx0, bx1, by0, by1 = -1.45, 1.45, 0.9, 1.45
    us = (-1.05, -0.4, 0.25, 0.9)
    holes = tuple((u - 0.22, u + 0.22, 0.0, 0.6) for u in us)
    front, left = block(m, (bx0 + bx1) / 2, (by0 + by1) / 2, bx1 - bx0, by1 - by0, 0.0, 0.82, holes_front=holes)
    for u, goods in zip(us, ("amphorae", "lemon", "amphorae", "grape")):
        shop_front(m, front, u, goods=goods, g=g)
        awning(m, u - 0.26, u + 0.26, by0, by0 - 0.3, 0.74, 0.62, posts=False, valance=0.05)
    opening(m, left, 1.2, 0.5, w=0.12, h=0.14)
    tiled_lean_to(bx1 - bx0 + 0.04, by1 - by0, 0.2, (0, by1, 1.0), m["terra"], style="barrel", trim=m["marble"], seed=82)
    # The side row, open toward -x.
    sx0, sx1, sy0, sy1 = 0.92, 1.45, -1.45, 0.88
    us = (-1.05, -0.45, 0.15, 0.65)
    holes = tuple((u - 0.2, u + 0.2, 0.0, 0.6) for u in us)
    sfront, sleft = block(m, (sx0 + sx1) / 2, (sy0 + sy1) / 2, sx1 - sx0, sy1 - sy0, 0.0, 0.82, holes_left=holes)
    for u, goods in zip(us, ("fig", "amphorae", "cheese", "bread")):
        shop_front(m, sleft, u, w=0.4, goods=goods, g=g)
        awning(m, u - 0.24, u + 0.24, sx0, sx0 - 0.3, 0.74, 0.62, posts=False, valance=0.05, along="y")
    opening(m, sfront, (sx0 + sx1) / 2, 0.5, w=0.12, h=0.14)
    side_lean_to(m, sx1, (sy0 + sy1) / 2, 1.0, sy1 - sy0, sx1 - sx0, 0.2, seed=83)
    # The tholos.
    tholos(m, -0.3, -0.15)
    # The court.
    mdl._awning_stall(m, g, -1.05, -1.05, rot=math.radians(-45), goods=("fish", "lemon", "fig"), stock="amphorae", seed=82)
    mensa_ponderaria(m, 0.35, -1.0, rot=math.radians(10))
    amphorae(m, -1.3, 0.35, n=3, rot=math.pi / 2, h=0.27)
    amphorae(m, -1.15, 0.45, n=2, rot=math.pi / 2, h=0.24)
    mdl._sack(m, 0.5, -0.45, r=0.08)
    mdl._sack(m, 0.6, -0.35, rot=0.5, r=0.07)
    mdl._cypress(m, -1.4, 1.0 - 0.15, h=0.9, seed=82)


def temple_mediterranean():
    """A Roman temple on a high podium: a flight of steps between cheek walls
    topped by bronze statues up to a deep porch of tall Corinthian columns,
    a cella with half-columns along its side, a team frieze and a team
    pediment with gilt acroteria; an altar with its fire, a bronze tripod
    and cypresses round it."""
    m = mats()
    mdl.dirt_patch(1.5, 1.5, seed=95, mat=m["pave"])
    paving(m, 0, 0, 2.94, 2.94, h=0.02, joints=0.36)
    P = 0.55
    px0, px1, py0, py1 = -0.74, 0.74, -0.55, 1.36
    podium(m, 0, (py0 + py1) / 2, px1 - px0, py1 - py0, P, seed=95)
    box((px1 - px0 + 0.08, py1 - py0 + 0.08, 0.08), (0, (py0 + py1) / 2, 0.04), m["marble"])
    steps(m, 0, -1.22, 1.08, P, n=6, tread=0.112)
    for s in (-1, 1):
        box((0.16, 0.68, P), (s * 0.62, -0.88, P / 2), tint(m["lime"], 0.9))
        box((0.2, 0.72, 0.04), (s * 0.62, -0.88, P + 0.02), m["marble"])
        pedestal_top = P + 0.04
        box((0.16, 0.16, 0.12), (s * 0.62, -1.08, pedestal_top + 0.06), m["marble"])
        statue(m, s * 0.62, -1.08, pedestal_top + 0.12, s=0.7, mat="bronze", rot=math.radians(s * 20))
    # The cella with half-columns along its side.
    cx0, cx1, cy0, cy1 = -0.6, 0.6, 0.12, 1.28
    H = 1.32
    front, left = block(m, 0, (cy0 + cy1) / 2, cx1 - cx0, cy1 - cy0, P, P + H, mat="marble", dado=None, ashlar=True, seed=96, cornice=False, holes_front=((-0.2, 0.2, 0.0, 3.0),))
    doorway(m, front, 0.0, w=0.32, h=0.76, z0=P, kind="bronze")
    for k in range(4):
        corinthian(m, cx0 - 0.015, cy0 + 0.22 + k * 0.3, P, H, r=0.055)
    # The porch.
    for x in (-0.54, -0.18, 0.18, 0.54):
        corinthian(m, x, -0.44, P, H, r=0.068)
    for x in (-0.54, 0.54):
        corinthian(m, x, -0.08, P, H, r=0.068)
    top = entablature(m, px0 + 0.06, px1 - 0.06, -0.54, 1.3, P + H, frieze="team", glyphs=False, h=(0.1, 0.09, 0.05))
    pediment_roof(m, 0, (-0.54 + 1.3) / 2, px1 - px0 - 0.12, 1.84, top, facing="y", pitch=0.3, seed=95)
    # The precinct.
    altar(m, -1.05, -1.05, rot=math.radians(90))
    tripod = (1.05, -1.0)
    for a in (0.0, 2.1, 4.2):
        box((0.02, 0.02, 0.5), (tripod[0] + 0.07 * math.cos(a), tripod[1] + 0.07 * math.sin(a), 0.24), m["bronze"], rot=(0.15 * math.sin(a), -0.15 * math.cos(a), 0))
    cylinder(0.12, 0.1, (tripod[0], tripod[1], 0.53), m["bronze"], verts=16, radius_top=0.15)
    for k in range(3):
        a = 2 * math.pi * k / 3
        ring(0.035, 0.008, (tripod[0] + 0.13 * math.cos(a), tripod[1] + 0.13 * math.sin(a), 0.62), m["bronze"], rot=(math.pi / 2, 0, a + math.pi / 2), segments=10)
    for (x, y, hh, sd) in ((-1.25, 0.9, 1.05, 95), (1.25, 1.2, 1.0, 96), (-1.3, 0.1, 0.9, 97), (1.3, 0.3, 0.95, 98)):
        mdl._cypress(m, x, y, h=hh, seed=sd)


def cavea(m, cx, cy, r0, r1, rows, facing=math.radians(45), spread=math.radians(95), rise=0.07):
    """A theatre's seating: `rows` stepped bands of stone from radius r0 to
    r1 round (cx, cy), opening `spread` either side of `facing`, with
    stairs of a paler stone up between the wedges."""
    mb = MeshBuilder("cavea")
    seat, riser = m["lime"], tint(m["lime"], 0.8)
    stair = m["marble"]
    dr = (r1 - r0) / rows
    n = 24
    for k in range(rows):
        ra, rb = r0 + k * dr, r0 + (k + 1) * dr
        z = rise * (k + 1)
        for j in range(n):
            a0 = facing - spread + 2 * spread * j / n
            a1 = facing - spread + 2 * spread * (j + 1) / n
            wedge = j in (5, 6, 11, 12, 17, 18)
            mat = stair if wedge and j % 2 == 0 else seat
            pts = [
                (cx + ra * math.cos(a0), cy + ra * math.sin(a0), 0.0),
                (cx + rb * math.cos(a0), cy + rb * math.sin(a0), 0.0),
                (cx + rb * math.cos(a1), cy + rb * math.sin(a1), 0.0),
                (cx + ra * math.cos(a1), cy + ra * math.sin(a1), 0.0),
            ]
            top = [(p[0], p[1], z) for p in pts]
            mb.hexa(pts + top, mat)
            # A shadowed riser line along each row's front edge.
            ri = [(cx + (ra + 0.004) * math.cos(a), cy + (ra + 0.004) * math.sin(a)) for a in (a0, a1)]
            mb.hexa([(ri[0][0], ri[0][1], z - 0.02), (ri[0][0], ri[0][1], z - 0.004), (ri[1][0], ri[1][1], z - 0.004), (ri[1][0], ri[1][1], z - 0.02),
                     (ri[0][0] - 0.004 * math.cos(a0), ri[0][1] - 0.004 * math.sin(a0), z - 0.02), (ri[0][0] - 0.004 * math.cos(a0), ri[0][1] - 0.004 * math.sin(a0), z - 0.004),
                     (ri[1][0] - 0.004 * math.cos(a1), ri[1][1] - 0.004 * math.sin(a1), z - 0.004), (ri[1][0] - 0.004 * math.cos(a1), ri[1][1] - 0.004 * math.sin(a1), z - 0.02)], riser)
    mb.finish()


def university_mediterranean():
    """A gymnasium and academy: an Ionic stoa along the back with a team
    frieze, team pediments and banners; a Doric colonnade down the side of
    a sanded palaestra with an athlete's bronze statue, a starting sill and
    a herm; and in the front corner a small theatre for lectures, its
    stepped seats round a paved orchestra with an altar."""
    m = mats()
    mdl.dirt_patch(1.5, 1.5, seed=81)
    # The back stoa.
    sx0, sx1, sy0, sy1 = -1.45, 1.45, 0.95, 1.45
    H = 0.98
    box((sx1 - sx0, sy1 - sy0, 0.08), (0, (sy0 + sy1) / 2, 0.04), m["marble"])
    bw, bl = block(m, 0, sy1 - 0.06, sx1 - sx0, 0.12, 0.08, 0.08 + H, holes_front=((-0.15, 0.15, 0.0, 2.0),))
    doorway(m, Wall("-y", sy1 - 0.12), 0.0, w=0.26, h=0.56, z0=0.08, kind="curtain")
    for u in (-0.9, -0.45, 0.45, 0.9):
        mdl._wall_banner(m, Wall("-y", sy1 - 0.12), u, 0.08 + H - 0.08, w=0.14, h=0.4, out=0.0)
    for k in range(10):
        ionic(m, sx0 + 0.1 + k * (sx1 - sx0 - 0.2) / 9, sy0 + 0.06, 0.08, H, r=0.05)
    for k in range(1, 3):
        ionic(m, sx0 + 0.1, sy0 + 0.06 + k * 0.14, 0.08, H, r=0.05, along="y")
    top = entablature(m, sx0, sx1, sy0 - 0.02, sy1, 0.08 + H, frieze="team")
    pediment_roof(m, 0, (sy0 + sy1) / 2 - 0.01, sx1 - sx0, sy1 - sy0 + 0.02, top, facing="x", pitch=0.36, seed=81, overhang=0.07)
    # The palaestra: sand, a Doric colonnade down its right side.
    box((1.2, 2.3, 0.014), (0.38, -0.28, 0.007), m["sand"], bevel=False)
    cx0, cx1 = 1.05, 1.45
    box((cx1 - cx0 + 0.05, 2.35, 0.06), ((cx0 + cx1) / 2, -0.28, 0.03), m["marble"])
    box((0.1, 2.35, 0.86), (cx1 - 0.05, -0.28, 0.43), tint(m["stucco"], 0.95))
    Wall("-x", cx1 - 0.1).box(-0.28, 0.14, 2.35, 0.16, 0.006, m["red"], bevel=False)
    for k in range(7):
        doric(m, cx0 + 0.06, -1.38 + k * 0.36, 0.06, 0.74, r=0.055)
    entablature(m, cx0 - 0.01, cx1, -1.45, 0.9, 0.8, frieze="red", h=(0.06, 0.06, 0.035))
    side_lean_to(m, cx1, -0.28, 1.12, 2.35, cx1 - cx0 + 0.04, 0.16, seed=82)
    ped = pedestal(m, 0.42, 0.25, w=0.2, h=0.28)
    statue(m, 0.42, 0.25, ped, s=0.9, rot=math.radians(-30), spear=False)
    box((0.9, 0.08, 0.03), (0.42, -1.2, 0.015), m["marble"])
    for k in range(6):
        box((0.008, 0.08, 0.032), (0.02 + k * 0.16, -1.2, 0.016), m["dark"], bevel=False)
    herm(m, -0.12, 0.75, h=0.5)
    herm(m, 0.9, 0.78, h=0.5)
    mdl._capsa(m, 0.75, -0.55, seed=81)
    # The theatre in the front corner.
    tc = (-0.98, -0.62)
    cavea(m, tc[0], tc[1], 0.3, 0.78, 5)
    cylinder(0.27, 0.02, (tc[0], tc[1], 0.01), m["pave"], verts=24)
    altar(m, tc[0] - 0.02, tc[1] - 0.02, w=0.14, d=0.1, h=0.14, fire=False)
    mdl._cypress(m, -1.38, 0.62, h=1.0, seed=81)
    mdl._cypress(m, -0.2, 0.62, h=0.85, seed=82)


# Dockyard ------------------------------------------------------------------------


def trireme(m, bm, x, y, z=0.0, pitch=0.0, length=2.3):
    """A trireme drawn up, bow toward +X: a long narrow hull with a team
    rail, oar ports along its side, painted eyes at the bow, a bronze ram
    at the waterline and the stern sweeping up into a curl."""
    root = mdl._root(x, y, z, 0.0)
    root.rotation_euler = (0, pitch, 0)
    hull = mdl.Hull(length, 0.42, 0.24, rise=(0.16, 0.08), transom=0.0, rake=(0.72, 0.86), deck=(0.16, 0.12), x0=0.0, n=26)
    hull.build(m, bm, parent=root, rail=m["team"], ribs=(-0.6, -0.3, 0.0, 0.3, 0.6), foam=False)
    half = length / 2
    for sy in (-1, 1):
        for k in range(14):
            px = -half * 0.62 + k * (half * 1.3) / 13
            box((0.03, 0.012, 0.022), (px, sy * (hull.half(px) * 0.98 + 0.012), 0.15), m["dark"], parent=root, bevel=False)
        ex = half * 0.8
        ey = sy * (hull.half(ex) + 0.008)
        cylinder(0.035, 0.008, (ex, ey, 0.19), m["marble"], verts=12, rot=(math.pi / 2, 0, 0), parent=root)
        cylinder(0.016, 0.01, (ex + 0.005, ey + sy * 0.002, 0.19), m["dark"], verts=10, rot=(math.pi / 2, 0, 0), parent=root)
    cylinder(0.05, 0.24, (half + 0.08, 0, 0.05), m["bronze"], verts=10, radius_top=0.012, rot=(0, math.pi / 2, 0), parent=root)
    for dz in (0.0, 0.05):
        box((0.06, 0.02, 0.016), (half + 0.01, 0, 0.05 + dz), m["bronze"], parent=root)
    curl = MeshBuilder("aphlaston")
    curl.tube([(-half + 0.04, 0, 0.36), (-half - 0.06, 0, 0.5), (-half - 0.02, 0, 0.63), (-half + 0.08, 0, 0.66), (-half + 0.1, 0, 0.6)], 0.03, m["team"], sides=6, radius_end=0.012)
    curl.finish(parent=root)
    # Steering oars and a stowed mast along the deck.
    for sy in (-1, 1):
        cylinder(0.014, 0.5, (-half * 0.82, sy * 0.2, 0.22), m["wood"], verts=6, rot=(0, math.radians(60), 0), parent=root)
    cylinder(0.022, length * 0.6, (0.0, 0.0, 0.3), m["wood"], verts=8, rot=(0, math.pi / 2, 0), parent=root)
    return hull, root


def dockyard_mediterranean():
    """Ship sheds (neosoikoi): two long bays roofed in terracotta on rows of
    limestone columns, team pediments at both ends, their stone slipways
    running down into the water; a trireme with a bronze ram and team rail
    drawn up in one, a new hull in its frames in the other; a stone mole
    with bollards and a moored boat, and on the quay a statue of the sea
    god, stone anchors, amphorae, timber and rope."""
    m = mats()
    bm = mdl.boat_mats(m)
    mdl.dirt_patch(1.5, 1.5, seed=111)
    # The sheds.
    rows = (-0.36, 0.44, 1.24)
    bays = (0.04, 0.84)
    x0, x1 = -1.32, 1.46
    H = 0.82
    box((0.14, 1.72, H + 0.04), (x0 - 0.02, 0.44, (H + 0.04) / 2), tint(m["stucco"], 0.95))  # the back wall
    for side, plane, a, b in (("-x", x0 - 0.09, -0.42, 1.3), ("+x", x0 + 0.05, -0.42, 1.3)):
        w = Wall(side, plane)
        w.box((a + b) / 2, 0.14, b - a, 0.16, 0.006, m["red"], bevel=False)
        w.box((a + b) / 2, 0.03, b - a + 0.02, 0.06, 0.03, m["lime"])
    for y in rows:
        for k in range(7):
            doric(m, x0 + 0.14 + k * (x1 - x0 - 0.2) / 6, y, 0.0, H, r=0.055, mat="lime")
        box((x1 - x0 + 0.04, 0.12, 0.08), ((x0 + x1) / 2, y, H + 0.04), m["lime"])
        for side, plane in (("-y", y - 0.061), ("+y", y + 0.061)):
            Wall(side, plane).box((x0 + x1) / 2, H + 0.045, x1 - x0, 0.035, 0.006, m["team"], bevel=False)
    for by in bays:
        pediment_roof(m, (x0 + x1) / 2, by, x1 - x0 + 0.04, 0.8, H + 0.08, facing="x", pitch=0.3, seed=111 + int(by * 10), overhang=0.04)
    # The slipways: stone ramps under the sheds, timber ways over the water.
    for by in bays:
        for k in range(12):
            xa = x0 + 0.05 + k * 0.235
            z = 0.1 - 0.075 * k / 11
            box((0.235, 0.6, 0.02), (xa + 0.117, by, z), tint(m["lime"], 0.95 + 0.05 * (k % 2)))
        for k in range(5):
            xa = 1.62 + k * 0.2
            box((0.07, 0.6, 0.03), (xa, by, 0.02), m["beam"])
            for dy in (-0.22, 0.22):
                mdl._pile(m, xa, by + dy, 0.02, r=0.03, mat="beam")
        for dy in (-0.16, 0.16):
            box((3.0, 0.05, 0.04), (0.2 + 0.05, by + dy, 0.06), m["beam"], rot=(0, math.atan2(0.08, 3.0), 0))
    # The trireme drawn up, and a new hull in its frames.
    trireme(m, bm, 0.78, bays[1], z=0.05, pitch=math.atan2(0.08, 3.0), length=2.3)
    hull = mdl.Hull(2.0, 0.42, 0.24, rise=(0.16, 0.08), transom=0.0, rake=(0.72, 0.86), x0=0.0, n=22)
    stocks = mdl._root(0.45, bays[0], 0.1, 0.0)
    mdl._hull_frame(m, bm, hull, stocks, planked=0.5)
    for x in (-0.7, -0.2, 0.3, 0.75):
        box((0.1, 0.18, 0.08), (x, 0, -0.04), m["beam"], parent=stocks)
    # The mole, its bollards and a moored boat.
    box((1.6, 0.42, 0.14), (2.25, -1.08, 0.07), tint(m["lime"], 0.85))
    for side, plane, a, b in (("-y", -1.29, 1.45, 3.05), ("+y", -0.87, 1.45, 3.05), ("+x", 3.05, -1.29, -0.87)):
        masonry(Wall(side, plane), a, b, 0.0, 0.14, m["lime"], block=(0.24, 0.07), proud=0.008, seed=112)
    box((1.62, 0.44, 0.03), (2.25, -1.08, 0.155), m["marble"])
    for x in (1.9, 2.5, 2.95):
        cylinder(0.04, 0.1, (x, -0.92, 0.22), m["lime"], verts=10)
    boat = mdl._root(2.35, -0.6, 0.0, math.radians(180))
    small = mdl.Hull(1.1, 0.4, 0.16, rise=(0.06, 0.08), transom=0.0, rake=(0.86, 0.8), deck=(0.1, 0.14))
    small.build(m, bm, parent=boat, rail=m["team"], ribs=(-0.2, 0.0, 0.2), foam=False)
    for s in (-1, 1):
        cylinder(0.01, 0.7, (0.0, s * 0.06, 0.14), m["wood"], verts=6, rot=(0, math.radians(90), s * 0.05), parent=boat)
    stretch_rope = MeshBuilder("mooring")
    stretch_rope.tube([(2.82, -0.62, 0.16), (2.95, -0.92, 0.25)], 0.006, m["rope"], sides=4)
    stretch_rope.finish()
    # The quay and the yard.
    box((0.12, 1.05, 0.12), (1.4, -1.0, 0.06), m["lime"])
    ped = pedestal(m, -1.05, -1.1, w=0.22, h=0.3)
    statue(m, -1.05, -1.1, ped, s=0.95, rot=math.radians(-40))
    for k in range(3):
        box((0.04, 0.16, 0.02), (-1.05 + 0.123 * 0.95 - 0.02, -1.1 + (k - 1) * 0.04, ped + 1.0), m["bronze"])
    for (x, y) in ((0.55, -1.25), (0.75, -1.12)):
        box((0.16, 0.06, 0.2), (x, y, 0.1), m["rock"])
        cylinder(0.025, 0.07, (x, y, 0.15), m["dark"], verts=8, rot=(math.pi / 2, 0, 0))
    amphorae(m, 1.15, -0.65, n=3, rot=0.0, h=0.26)
    amphorae(m, 1.2, -0.85, n=2, rot=0.0, h=0.24)
    mdl._log_stack(m, -0.35, -1.05, rows=(3, 2, 1), length=0.75, r=0.08, rot=math.pi / 2)
    mdl._planks(m, 0.15, -1.15, levels=3, length=0.6)
    mdl._rope_coil(m, 1.05, -1.35)
    mdl._tar_pot(m, -0.85, -0.6)
    mdl._cypress(m, -1.42, 1.42, h=0.95, seed=111)
