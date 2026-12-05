"""The Industrial era's buildings (about 1850-1910): one look for every
culture, in brick with pale stone dressings, slate roofs, cast iron and
glass. Team colour goes on doors, banners, flags and roof trim.

`render_all` registers each builder here under its building's name with
the era's key (`town_center_industrial`); a building this module doesn't
define keeps the plain look in the Industrial era. See `render_all.py`,
"Eras".
"""

import math

import models as mdl
from kit import (
    MeshBuilder,
    Wall,
    box,
    cylinder,
    masonry,
    paint,
    quoins,
    ring,
    sphere,
    tiled_hip,
    tint,
)

# Heights of the looks that stand taller than the plain ones (`render_all`).
TOPS = {"town_center": 4.95}
# Portrait framing where the look differs: look-at target and framed size.
PORTRAIT_FRAMING = {"town_center": ((0, 0, 2.05), 6.4)}


def mats():
    """The buildings' palette plus the era's own materials. Names are the
    era's own: `kit.paint` keeps one material per name."""
    m = mdl.BM()
    m.update(
        {
            "brick": paint("ind_brick", (0.55, 0.24, 0.17), (0.37, 0.14, 0.1), scale=9),
            "dressing": paint("ind_dressing", (0.86, 0.8, 0.68), (0.68, 0.61, 0.49), scale=6),
            "slate": paint("ind_slate", (0.27, 0.29, 0.34), (0.18, 0.19, 0.23), scale=5),
            "cast_iron": paint("ind_cast_iron", (0.13, 0.14, 0.14), (0.06, 0.06, 0.07), roughness=0.5, metallic=0.4),
            "frame": paint("ind_frame", (0.92, 0.9, 0.84), (0.76, 0.74, 0.68), scale=6),
            "clock": paint("ind_clock", (0.96, 0.95, 0.9), (0.85, 0.83, 0.77), scale=4),
            "verdigris": paint("ind_verdigris", (0.38, 0.62, 0.54), (0.22, 0.42, 0.36), scale=6),
            "paving": paint("ind_paving", (0.47, 0.45, 0.41), (0.34, 0.32, 0.29), scale=7),
            "glass": paint("ind_glass", (0.17, 0.21, 0.26), (0.09, 0.11, 0.14), roughness=0.25),
            "soot": paint("ind_soot", (0.23, 0.21, 0.2), (0.12, 0.11, 0.1), scale=6),
        }
    )
    return m


# Pieces -----------------------------------------------------------------------


def brickwork(m, wall, u0, u1, z0, z1, holes=(), seed=0):
    """Courses of brick on a wall face, skipping `holes` (u0, u1, z0, z1)."""
    masonry(wall, u0, u1, z0, z1, m["brick"], block=(0.13, 0.055), proud=0.008, gap=0.011, holes=holes, seed=seed, shade=0.12, rough=0.08)


def sash(m, wall, u, z, w=0.2, h=0.34, arch=False, lit=False, keystone=True):
    """A tall sash window: panes behind painted glazing bars in a frame, a
    stone lintel (or round arch) with a keystone, and a stone sill."""
    pane = m["lit"] if lit else m["glass"]
    f = 0.028
    wall.box(u, z, w + 0.01, h, 0.02, pane, out=-0.014, bevel=False)
    for s in (-1, 1):
        wall.box(u + s * (w / 2 + f / 2), z, f, h + f, 0.035, m["frame"])
    wall.box(u, z, 0.016, h, 0.024, m["frame"])  # the meeting of the sashes
    wall.box(u, z + h * 0.02, w, 0.022, 0.03, m["frame"])
    for dz in (-h * 0.26, h * 0.26):
        wall.box(u, z + dz, w, 0.012, 0.022, m["frame"], bevel=False)
    top = z + h / 2
    if arch:
        mdl._arch(wall, u, top, 0.003, w / 2 + 0.003, 0.02, pane, out=-0.014)
        mdl._arch(wall, u, top, w / 2, w / 2 + f, 0.035, m["frame"])
        mdl._arch(wall, u, top, w / 2 + f, w / 2 + f + 0.05, 0.03, m["dressing"])
        if keystone:
            wall.box(u, top + w / 2 + f + 0.03, 0.05, 0.08, 0.04, m["dressing"])
    else:
        wall.box(u, top + 0.04, w + 2 * f + 0.08, 0.07, 0.035, m["dressing"])
        if keystone:
            wall.box(u, top + 0.045, 0.05, 0.09, 0.045, m["dressing"])
    wall.box(u, z - h / 2 - 0.022, w + 2 * f + 0.06, 0.035, 0.065, m["dressing"])


def clock_face(m, wall, u, z, r=0.17):
    """A round clock face in a stone surround: twelve marks and two hands."""
    rot = mdl._disc_rot(wall)
    cylinder(r + 0.035, 0.03, wall.pt(u, z, 0.015), m["dressing"], verts=24, rot=rot)
    cylinder(r, 0.02, wall.pt(u, z, 0.035), m["clock"], verts=24, rot=rot)
    ring(r, 0.008, wall.pt(u, z, 0.045), m["cast_iron"], rot=rot, segments=24)
    for k in range(12):
        a = k * math.pi / 6
        wall.box(u + 0.82 * r * math.cos(a), z + 0.82 * r * math.sin(a), 0.016, 0.016, 0.01, m["cast_iron"], out=0.045, bevel=False)
    wall.box(u, z + 0.045, 0.014, 0.1, 0.008, m["cast_iron"], out=0.048, bevel=False)  # minute hand at twelve
    wall.box(u + 0.035, z - 0.02, 0.075, 0.014, 0.008, m["cast_iron"], out=0.05, tilt=-0.5, bevel=False)  # hour hand
    sphere(0.012, wall.pt(u, z, 0.055), m["gold"], subdiv=1)


def gas_lamp(m, x, y, h=0.78):
    """A cast-iron gas lamp: a fluted post on a base, a ladder bar and a
    glass lantern lit warm."""
    cylinder(0.05, 0.08, (x, y, 0.04), m["cast_iron"], verts=10, radius_top=0.035)
    cylinder(0.018, h, (x, y, h / 2), m["cast_iron"], verts=8, radius_top=0.014)
    ring(0.024, 0.008, (x, y, h * 0.35), m["cast_iron"], segments=10)
    box((0.14, 0.014, 0.014), (x, y, h - 0.08), m["cast_iron"], bevel=False)  # ladder bar
    box((0.07, 0.07, 0.1), (x, y, h + 0.04), m["lit"], bevel=False)
    for dx in (-0.036, 0.036):
        for dy in (-0.036, 0.036):
            box((0.01, 0.01, 0.11), (x + dx, y + dy, h + 0.04), m["cast_iron"], bevel=False)
    cylinder(0.065, 0.05, (x, y, h + 0.115), m["cast_iron"], verts=8, radius_top=0.012)
    sphere(0.014, (x, y, h + 0.15), m["cast_iron"], subdiv=1)


def railing(m, a, b, h=0.2, posts=6):
    """Iron railings from a to b: posts with spear tops and two rails."""
    ax, ay = a
    bx, by = b
    ln = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    n = max(posts, int(ln / 0.06))
    for k in range(n + 1):
        t = k / n
        x, y = ax + (bx - ax) * t, ay + (by - ay) * t
        cylinder(0.006, h, (x, y, h / 2), m["cast_iron"], verts=5)
        cylinder(0.012, 0.03, (x, y, h + 0.012), m["cast_iron"], verts=5, radius_top=0.001)
    for z in (h * 0.15, h * 0.85):
        box((ln, 0.012, 0.012), ((ax + bx) / 2, (ay + by) / 2, z), m["cast_iron"], rot=(0, 0, ang), bevel=False)


def pillar_box(m, x, y):
    """A cast-iron post box in the team colour."""
    cylinder(0.07, 0.36, (x, y, 0.18), m["team"], verts=14)
    sphere(0.07, (x, y, 0.36), m["team"], scale=(1, 1, 0.45))
    ring(0.072, 0.01, (x, y, 0.3), m["team"], segments=14)
    box((0.012, 0.07, 0.016), (x - 0.07, y, 0.28), m["cast_iron"], bevel=False)  # the slot


def stack(m, x, y, z0, z1, w=0.22, seed=0):
    """A brick chimney stack with a stone cap and pots, sooted at the top."""
    box((w, w, z1 - z0), (x, y, (z0 + z1) / 2), tint(m["brick"], 0.7))
    for side, plane, a, b in (("-y", y - w / 2, x - w / 2, x + w / 2), ("-x", x - w / 2, y - w / 2, y + w / 2)):
        brickwork(m, Wall(side, plane), a, b, z0, z1 - 0.05, seed=seed)
    box((w + 0.05, w + 0.05, 0.05), (x, y, z1 + 0.005), m["dressing"])
    for k, dx in enumerate((-w * 0.22, w * 0.22)):
        cylinder(0.034, 0.1, (x + dx, y, z1 + 0.08), m["roof_tile"], verts=10, radius_top=0.028)
        cylinder(0.026, 0.012, (x + dx, y, z1 + 0.135), m["soot"], verts=10)


# Buildings ---------------------------------------------------------------------


def town_center():
    """A brick town hall: two storeys of arched and sash windows over a
    rusticated stone plinth, under a slate hip roof with tall chimneys, and
    a clock tower over the door, its slate spire flying the flag. Gas lamps
    and railings line the paved square in front."""
    m = mats()
    mdl.dirt_patch(2.0, 2.0, seed=11, mat=m["paving"])
    x0, x1, y0, y1 = -1.3, 1.3, -0.7, 1.3
    plinth, string, eaves = 0.3, 1.02, 1.76

    # The block: a plinth of rusticated stone, then two storeys of brick.
    box((x1 - x0, y1 - y0, plinth), ((x0 + x1) / 2, (y0 + y1) / 2, plinth / 2), tint(m["dressing"], 0.85))
    box((x1 - x0 - 0.06, y1 - y0 - 0.06, eaves - plinth), ((x0 + x1) / 2, (y0 + y1) / 2, (plinth + eaves) / 2), tint(m["brick"], 0.75))
    front, left = Wall("-y", y0 + 0.03), Wall("-x", x0 + 0.03)
    tower_u = (-0.34, 0.34)
    for wall, (a, b), seed in ((front, (x0, x1), 1), (left, (y0, y1), 2)):
        masonry(wall, a, b, 0.0, plinth, m["dressing"], block=(0.3, 0.1), proud=0.02, seed=seed)
        holes = ((tower_u[0], tower_u[1], 0.0, eaves),) if wall is front else ()
        brickwork(m, wall, a + 0.03, b - 0.03, plinth, eaves - 0.08, holes=holes, seed=seed + 3)
        wall.box((a + b) / 2, string, b - a + 0.02, 0.05, 0.05, m["dressing"])  # string course
        wall.box((a + b) / 2, eaves - 0.04, b - a + 0.06, 0.1, 0.07, m["dressing"])  # cornice
    for x, y, dx, dy in ((x0, y0, 1, 1), (x1, y0, -1, 1), (x0, y1, 1, -1)):
        quoins(x + 0.03 * dx, y + 0.03 * dy, plinth, eaves - 0.09, m["dressing"], dx=dx, dy=dy, long=0.18, short=0.1, course=0.12)

    # Windows: arched below, sashes above, lit here and there.
    for u, lit in ((-1.0, False), (-0.66, True), (0.66, False), (1.0, True)):
        sash(m, front, u, 0.62, h=0.36, arch=True, lit=lit)
        sash(m, front, u, 1.36, h=0.32, lit=not lit)
    for u, lit in ((-0.42, False), (-0.04, True), (0.4, False), (0.88, False)):
        sash(m, left, u, 0.62, h=0.36, arch=True, lit=lit)
        sash(m, left, u, 1.36, h=0.32, lit=u > 0.6)
    # Team banners either side of the tower.
    for u in (-0.5, 0.5):
        mdl._wall_banner(m, front, u * 1.66, eaves - 0.12, w=0.16, h=0.46, out=0.03)

    # Slate hip roof with team fascia, and chimney stacks.
    tiled_hip(x1 - x0, y1 - y0, 0.68, ((x0 + x1) / 2, (y0 + y1) / 2, eaves), m["slate"], style="slate", overhang=0.12, ridge=0.7, trim=m["team"], seed=4)
    stack(m, -0.85, 0.75, eaves + 0.1, 2.75, seed=5)
    stack(m, 0.85, 0.75, eaves + 0.1, 2.75, seed=6)

    # The clock tower, standing out from the front over the door.
    tx0, tx1, ty0, ty1 = -0.34, 0.34, -1.06, -0.38
    top = 3.08
    box((tx1 - tx0, ty1 - ty0, top), (0, (ty0 + ty1) / 2, top / 2), tint(m["brick"], 0.75))
    tfront, tleft = Wall("-y", ty0), Wall("-x", tx0)
    for wall, (a, b), seed in ((tfront, (tx0, tx1), 7), (tleft, (ty0, ty1), 8)):
        masonry(wall, a, b, 0.0, plinth, m["dressing"], block=(0.22, 0.1), proud=0.02, seed=seed)
        holes = ((-0.16, 0.16, plinth, 0.95),) if wall is tfront else ()
        brickwork(m, wall, a, b, plinth, 2.5, holes=holes, seed=seed + 2)
        for z in (string, eaves - 0.04, 2.5):
            wall.box((a + b) / 2, z, b - a + 0.04, 0.06, 0.05, m["dressing"])
        # The clock stage: stone, with a face on each side.
        wall.box((a + b) / 2, 2.8, b - a, 0.56, 0.02, m["dressing"], out=-0.01)
        clock_face(m, wall, (a + b) / 2, 2.8)
        wall.box((a + b) / 2, top - 0.03, b - a + 0.1, 0.08, 0.08, m["dressing"])
    for x, y in ((tx0, ty0),):
        quoins(x, y, plinth, 2.47, m["dressing"], long=0.14, short=0.08, course=0.11)
    sash(m, tfront, 0.0, 1.38, w=0.18, h=0.36, arch=True, lit=True)
    sash(m, tleft, (ty0 + ty1) / 2, 1.38, w=0.16, h=0.36, arch=True)
    sash(m, tfront, 0.0, 2.08, w=0.14, h=0.26, arch=True)
    # The door: arched, team-painted, up stone steps, under a fanlight.
    mdl._door(m, tfront, 0.0, w=0.3, h=0.6, z0=plinth, arch=True, frame="dressing", step=None)
    for k, (w, d) in enumerate(((0.62, 0.34), (0.5, 0.24), (0.4, 0.14))):
        box((w, d, 0.1), (0, ty0 - d / 2, 0.05 + 0.1 * k), m["dressing"])
    # The spire: slate, with a lead finial and the flag.
    tiled_hip(tx1 - tx0 + 0.04, ty1 - ty0 + 0.04, 1.05, (0, (ty0 + ty1) / 2, top + 0.02), m["slate"], style="slate", overhang=0.08, ridge=0.0, thickness=0.03, trim=m["team"], seed=9)
    cylinder(0.02, 0.18, (0, (ty0 + ty1) / 2, top + 1.12), m["cast_iron"], verts=8)
    mdl._flag(m, 0, (ty0 + ty1) / 2, top + 1.18, pole=0.55, w=0.38, h=0.22)

    # The square: lamps by the steps, railings, a post box, a bench and a
    # cart unloading by the side.
    for x in (-0.58, 0.58):
        gas_lamp(m, x, -1.38)
    railing(m, (-1.85, -1.85), (-0.75, -1.85))
    railing(m, (0.75, -1.85), (1.85, -1.85))
    railing(m, (-1.85, -1.85), (-1.85, 0.6))
    pillar_box(m, 1.15, -1.25)
    mdl._bench(m, -1.15, -1.3)
    mdl._cart(m, -1.62, 0.95, rot=math.radians(80), load="sacks", seed=2)
    mdl._barrel(m, 1.6, 0.4)
    mdl._barrel(m, 1.62, 0.62, r=0.075, h=0.2)
    mdl._crate(m, 1.55, 0.92, rot=0.2)
    mdl._crate(m, 1.58, 0.9, s=0.13, rot=0.5, z=0.18)
