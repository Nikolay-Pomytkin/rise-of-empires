"""The Modern era's buildings (about 1940 to today): one look for every
culture, in concrete, steel and glass under flat roofs. Team colour goes
on flags, signage, canopies and painted stripes.

`render_all` registers each builder here under its building's name with
the era's key (`town_center_modern`); a building this module doesn't
define keeps the plain look in the Modern era. See `render_all.py`,
"Eras".
"""

import math
import random

import models as mdl
from kit import Wall, box, cylinder, paint, ring, solid_emission, sphere, tint

# Heights of the looks that stand taller than the plain ones (`render_all`).
TOPS = {"town_center": 4.7}
# Portrait framing where the look differs: look-at target and framed size.
PORTRAIT_FRAMING = {"town_center": ((0, 0, 1.6), 6.0)}


def mats():
    """The buildings' palette plus the era's own materials. Names are the
    era's own: `kit.paint` keeps one material per name."""
    m = mdl.BM()
    m.update(
        {
            "concrete": paint("mod_concrete", (0.63, 0.62, 0.59), (0.48, 0.47, 0.45), scale=7),
            "dark_concrete": paint("mod_dark_concrete", (0.5, 0.5, 0.49), (0.38, 0.38, 0.37), scale=7),
            "render": paint("mod_render", (0.84, 0.83, 0.8), (0.7, 0.69, 0.66), scale=5),
            "curtain": paint("mod_curtain", (0.3, 0.4, 0.48), (0.16, 0.22, 0.28), scale=3, roughness=0.15, metallic=0.3),
            "mullion": paint("mod_mullion", (0.62, 0.64, 0.66), (0.44, 0.46, 0.48), roughness=0.35, metallic=0.6),
            "steel": paint("mod_steel", (0.42, 0.44, 0.47), (0.28, 0.3, 0.32), roughness=0.45, metallic=0.5),
            "asphalt": paint("mod_asphalt", (0.25, 0.25, 0.26), (0.17, 0.17, 0.18), scale=9),
            "gravel_roof": paint("mod_gravel_roof", (0.56, 0.55, 0.52), (0.42, 0.41, 0.39), scale=14),
            "plaza": paint("mod_plaza", (0.46, 0.45, 0.43), (0.34, 0.33, 0.32), scale=6),
            "modern_brick": paint("mod_brick", (0.6, 0.36, 0.28), (0.44, 0.25, 0.19), scale=9),
            "rubber": paint("mod_rubber", (0.08, 0.08, 0.09), (0.04, 0.04, 0.05), roughness=0.6),
            "car_paint": paint("mod_car_paint", (0.16, 0.26, 0.46), (0.09, 0.15, 0.3), roughness=0.3, metallic=0.5),
            "car_paint_red": paint("mod_car_paint_red", (0.56, 0.12, 0.1), (0.36, 0.06, 0.05), roughness=0.3, metallic=0.5),
            "lamp": solid_emission("mod_lamp", (1.0, 0.92, 0.75)),
        }
    )
    return m


# Pieces -----------------------------------------------------------------------


def curtain_wall(m, wall, u0, u1, z0, z1, cols=6, rows=3, lit=()):
    """A glass curtain wall from u0..u1 and z0..z1: panes behind slim
    aluminium mullions and transoms. Panes in `lit` ((col, row) pairs)
    glow warm from inside."""
    w, h = (u1 - u0) / cols, (z1 - z0) / rows
    for c in range(cols):
        for r in range(rows):
            pane = m["lit"] if (c, r) in lit else m["curtain"]
            wall.box(u0 + w * (c + 0.5), z0 + h * (r + 0.5), w - 0.01, h - 0.01, 0.015, pane, out=-0.01, bevel=False)
    for c in range(cols + 1):
        wall.box(u0 + w * c, (z0 + z1) / 2, 0.022, z1 - z0, 0.035, m["mullion"], bevel=False)
    for r in range(rows + 1):
        wall.box((u0 + u1) / 2, z0 + h * r, u1 - u0, 0.022, 0.04, m["mullion"], bevel=False)


def ribbon_windows(m, wall, u0, u1, z, h=0.18, panes=6, lit=()):
    """A band of windows along a wall, the frames flush with the face."""
    w = (u1 - u0) / panes
    wall.box((u0 + u1) / 2, z, u1 - u0, h, 0.015, m["curtain"], out=-0.008, bevel=False)
    for k in range(panes):
        if k in lit:
            wall.box(u0 + w * (k + 0.5), z, w - 0.02, h - 0.02, 0.012, m["lit"], out=-0.004, bevel=False)
    for k in range(panes + 1):
        wall.box(u0 + w * k, z, 0.018, h, 0.03, m["mullion"], bevel=False)
    for dz in (-h / 2, h / 2):
        wall.box((u0 + u1) / 2, z + dz, u1 - u0, 0.02, 0.035, m["mullion"], bevel=False)


def flat_roof(m, x0, x1, y0, y1, z, parapet=0.08, seed=0, units=2):
    """A flat roof: gravel inside a concrete parapet, with rooftop plant
    (air handlers with fan grilles) and a vent or two."""
    rng = random.Random(seed)
    box((x1 - x0, y1 - y0, 0.04), ((x0 + x1) / 2, (y0 + y1) / 2, z + 0.02), m["gravel_roof"], bevel=False)
    t = 0.05
    for (cx, cy, sx, sy) in (
        ((x0 + x1) / 2, y0 + t / 2, x1 - x0, t),
        ((x0 + x1) / 2, y1 - t / 2, x1 - x0, t),
        (x0 + t / 2, (y0 + y1) / 2, t, y1 - y0),
        (x1 - t / 2, (y0 + y1) / 2, t, y1 - y0),
    ):
        box((sx, sy, parapet), (cx, cy, z + parapet / 2), m["concrete"])
        box((sx + 0.02, sy + 0.02, 0.015), (cx, cy, z + parapet + 0.007), m["mullion"], bevel=False)
    for k in range(units):
        ux = x0 + (x1 - x0) * rng.uniform(0.3, 0.75)
        uy = y0 + (y1 - y0) * (0.3 + 0.4 * k / max(1, units - 1))
        box((0.3, 0.22, 0.16), (ux, uy, z + 0.12), m["steel"])
        cylinder(0.07, 0.02, (ux + 0.06, uy, z + 0.205), m["rubber"], verts=12)
        for dx in (-0.1, 0.0):
            box((0.004, 0.18, 0.12), (ux + dx - 0.05, uy, z + 0.12), m["mullion"], bevel=False)
    cylinder(0.025, 0.12, (x0 + 0.25, y1 - 0.25, z + 0.1), m["steel"], verts=8)


def flagpole(m, x, y, h=1.2, w=0.36, fh=0.22):
    """A tall steel flagpole with the team flag flying toward +Y."""
    cylinder(0.04, 0.05, (x, y, 0.025), m["concrete"], verts=10)
    cylinder(0.014, h, (x, y, h / 2), m["mullion"], verts=8, radius_top=0.01)
    sphere(0.018, (x, y, h + 0.01), m["gold"], subdiv=1)
    cloth = box((0.012, w, fh), (x, y + w / 2 + 0.01, h - fh / 2 - 0.03), m["team"], bevel=False)
    cloth["wind_panel"] = (0., -w / 2, fh / 2, 0., w / 2, fh / 2, fh)


def street_light(m, x, y, h=0.9, turn=0.0):
    """A slim steel street light with its head reaching out over the way."""
    cylinder(0.03, 0.04, (x, y, 0.02), m["concrete"], verts=8)
    cylinder(0.012, h, (x, y, h / 2), m["steel"], verts=8, radius_top=0.009)
    ox, oy = math.cos(turn) * 0.12, math.sin(turn) * 0.12
    box((0.15, 0.012, 0.012), (x + ox / 2, y + oy / 2, h), m["steel"], rot=(0, 0, turn), bevel=False)
    box((0.09, 0.04, 0.025), (x + ox, y + oy, h - 0.01), m["steel"], rot=(0, 0, turn))
    box((0.07, 0.03, 0.006), (x + ox, y + oy, h - 0.025), m["lamp"], rot=(0, 0, turn), bevel=False)


def planter(m, x, y, sx=0.32, sy=0.18, seed=0):
    """A concrete planter with a clipped shrub."""
    box((sx, sy, 0.12), (x, y, 0.06), m["concrete"])
    box((sx - 0.03, sy - 0.03, 0.01), (x, y, 0.12), m["soil"], bevel=False)
    bush = sphere(min(sx, sy) * 0.42, (x, y, 0.19), m["hedge"], scale=(sx / min(sx, sy), 1.0, 0.7), subdiv=2)
    from kit import lumpy

    lumpy(bush, strength=0.02, size=0.05, seed=seed)


def bollard(m, x, y):
    cylinder(0.018, 0.1, (x, y, 0.05), m["steel"], verts=8)
    ring(0.018, 0.004, (x, y, 0.08), m["team"], segments=8)


def car(m, x, y, rot=0.0, paint_mat=None):
    """A small parked car: body, glasshouse, wheels and lights."""
    from models import _root

    root = _root(x, y, 0.0, rot)
    body = paint_mat or m["car_paint"]
    box((0.42, 0.19, 0.08), (0, 0, 0.075), body, parent=root)
    box((0.22, 0.17, 0.07), (-0.02, 0, 0.145), m["curtain"], parent=root)
    box((0.2, 0.175, 0.012), (-0.02, 0, 0.183), body, parent=root, bevel=False)
    for dx in (-0.13, 0.13):
        for dy in (-0.09, 0.09):
            cylinder(0.04, 0.03, (dx, dy, 0.04), m["rubber"], verts=12, rot=(math.radians(90), 0, 0), parent=root)
    for dy in (-0.06, 0.06):
        box((0.006, 0.03, 0.018), (0.212, dy, 0.085), m["lamp"], parent=root, bevel=False)
    return root


def concrete_frame(m, wall, u0, u1, z0, z1, bays=4, floors=3, depth=0.05):
    """The exposed grid of a concrete frame on a facade: columns and floor
    slabs standing proud of what lies between."""
    for k in range(bays + 1):
        wall.box(u0 + (u1 - u0) * k / bays, (z0 + z1) / 2, 0.06, z1 - z0, depth, m["concrete"])
    for k in range(floors + 1):
        wall.box((u0 + u1) / 2, z0 + (z1 - z0) * k / floors, u1 - u0 + 0.06, 0.05, depth + 0.01, m["concrete"])


def sign(m, wall, u, z, w=0.6, h=0.1):
    """A team-coloured sign band on a wall."""
    wall.box(u, z, w, h, 0.02, m["team"], out=0.01)
    wall.box(u, z, w + 0.02, h + 0.02, 0.012, m["mullion"], out=0.004, bevel=False)


# Buildings ---------------------------------------------------------------------


def town_center():
    """A modernist city hall: a glass-walled slab in a concrete frame on a
    raised podium, a cantilevered canopy over the entrance on slim columns,
    a low wing to the side, a row of team flags along a paved plaza with
    planters, street lights and cars by the kerb."""
    m = mats()
    mdl.dirt_patch(2.0, 2.0, seed=21, mat=m["plaza"])
    # The podium: a low concrete base the hall stands on, with steps.
    box((2.9, 2.3, 0.14), (0.15, 0.45, 0.07), m["concrete"])
    for k, d in enumerate((0.34, 0.24, 0.14)):
        box((1.3, d, 0.05), (0.0, -0.7 - d / 2, 0.025 + 0.045 * k), m["concrete"])

    # The slab: three storeys, glass between a concrete frame.
    x0, x1, y0, y1, z0, z1 = -1.1, 1.3, -0.2, 1.3, 0.14, 2.62
    box((x1 - x0 - 0.04, y1 - y0 - 0.04, z1 - z0), ((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2), tint(m["concrete"], 0.8))
    front, left = Wall("-y", y0), Wall("-x", x0)
    lit = {(1, 1), (4, 2), (2, 0), (5, 1)}
    curtain_wall(m, front, x0 + 0.04, x1 - 0.04, z0 + 0.04, z1 - 0.1, cols=8, rows=4, lit=lit)
    concrete_frame(m, front, x0, x1, z0, z1 - 0.06, bays=4, floors=4)
    curtain_wall(m, left, y0 + 0.04, y1 - 0.04, z0 + 0.04, z1 - 0.1, cols=5, rows=4, lit={(0, 3), (3, 1)})
    concrete_frame(m, left, y0, y1, z0, z1 - 0.06, bays=3, floors=4)
    box((x1 - x0 + 0.06, y1 - y0 + 0.06, 0.1), ((x0 + x1) / 2, (y0 + y1) / 2, z1 + 0.0), m["concrete"])
    flat_roof(m, x0, x1, y0, y1, z1 + 0.05, seed=3, units=3)
    sign(m, front, (x0 + x1) / 2, z1 - 0.05, w=1.2, h=0.09)
    # A plant room and the mast on the roof.
    box((0.5, 0.4, 0.3), (0.7, 0.9, z1 + 0.25), m["render"])
    cylinder(0.012, 1.0, (0.85, 1.0, z1 + 0.9), m["steel"], verts=6)
    for dz in (0.55, 0.75, 0.95):
        box((0.12, 0.008, 0.008), (0.85, 1.0, z1 + dz), m["steel"], bevel=False)

    # The low wing: white render with a band of windows.
    wx0, wx1, wy0, wy1, wz = -1.75, -1.1, -0.1, 1.2, 1.05
    box((wx1 - wx0, wy1 - wy0, wz - 0.14), ((wx0 + wx1) / 2, (wy0 + wy1) / 2, (wz + 0.14) / 2), m["render"])
    wleft, wfront = Wall("-x", wx0), Wall("-y", wy0)
    ribbon_windows(m, wleft, wy0 + 0.1, wy1 - 0.1, 0.62, h=0.22, panes=6, lit=(2,))
    ribbon_windows(m, wfront, wx0 + 0.08, wx1 - 0.08, 0.62, h=0.22, panes=2)
    flat_roof(m, wx0, wx1, wy0, wy1, wz, seed=4, units=1)

    # The entrance: a cantilevered canopy on slim columns, team edged.
    box((1.2, 0.62, 0.05), (0.1, -0.5, 0.86), m["concrete"])
    box((1.22, 0.02, 0.06), (0.1, -0.81, 0.86), m["team"], bevel=False)
    for dx in (-0.4, 0.6):
        cylinder(0.022, 0.72, (dx, -0.74, 0.5), m["mullion"], verts=10)
    for dx in (-0.12, 0.32):
        front.box(dx, 0.42, 0.24, 0.52, 0.02, m["curtain"], out=0.0)
        front.box(dx, 0.42, 0.02, 0.52, 0.03, m["mullion"], out=0.0, bevel=False)

    # The plaza: flags, planters, lights, benches and cars at the kerb.
    for k in range(4):
        flagpole(m, -1.3 + 0.32 * k, -1.55, h=1.25)
    for x in (-0.75, 0.95):
        planter(m, x, -1.05, seed=int(x * 10) + 7)
    street_light(m, 1.25, -1.72, turn=math.radians(200))
    street_light(m, -1.75, -0.65, turn=math.radians(-60))
    mdl._bench(m, 0.65, -1.5)
    for x in (0.35, 0.85, 1.35):
        bollard(m, x, -1.8)
    car(m, 1.62, -1.2, rot=math.radians(90))
    car(m, 1.62, -0.45, rot=math.radians(90), paint_mat=m["car_paint_red"])
