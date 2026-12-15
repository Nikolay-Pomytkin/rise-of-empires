"""The Industrial era's looks, one for every culture: see industrial.py and
render_all.py, "Eras".

The military buildings and the dockyard, about 1850-1910, in the era's
brick, pale stone dressings, slate and cast iron:

- `barracks`: a two-storey brick barrack block with a pedimented centre,
  a gravel parade ground behind railings, sentry boxes at the gate, a
  flagstaff and the men's rifles piled in pyramids.
- `stable`: a cavalry depot: a long brick stable range with arched stall
  doors, a hay loft and a louvred ventilation cupola, saddled troop horses
  at a hitching rail, a pump and trough, hay and tack.
- `siege_factory`: an arsenal and gun foundry: a brick casting hall with a
  clerestory and a tall chimney, an open gun shed, a field gun on its
  carriage, shot piled in pyramids, powder barrels and cast barrels.
- `castle`: a small star fort: four arrowhead bastions faced in brick under
  a stone cordon and a grassed earth parapet, guns at its embrasures, a
  stone gatehouse flying the flag, and a brick barrack keep inside.
- `dockyard`: a brick quay and pier with a steam crane, an iron ship's
  frames on the slipway, a moored steam launch and a brick office. Built
  with the water toward +X; every side is detailed, since it is shown
  turned four ways.

Team colour goes on flags, doors, roof trim, the sentry boxes, the gun
carriages, saddle cloths and the launch's funnel band.
"""

import math
import random

import army
import bpy
from mathutils import Vector

import industrial as ind
import models as mdl
import siege
from kit import (
    MeshBuilder,
    Wall,
    box,
    cylinder,
    empty,
    masonry,
    paint,
    quoins,
    ring,
    sphere,
    tiled_gable,
    tiled_hip,
    tiled_lean_to,
    tint,
    variants,
)

# Heights of the looks that stand taller than the plain ones (`render_all`).
TOPS = {"castle": 2.6}
# Portrait framing where the look differs: look-at target and framed size.
PORTRAIT_FRAMING = {
    "siege_factory": ((0, 0.1, 1.0), 4.7),  # the chimney
    "castle": ((0.1, 0.1, 0.72), 5.7),  # a low, wide fort
}


def _mats():
    """The era's palette plus this module's own materials (`indmil_`)."""
    m = ind.mats()
    m.update(
        {
            "gravel": paint("indmil_gravel", (0.5, 0.45, 0.36), (0.36, 0.32, 0.25), scale=16),
            "cinders": paint("indmil_cinders", (0.31, 0.29, 0.27), (0.2, 0.19, 0.18), scale=14),
            "turf": paint("indmil_turf", (0.18, 0.32, 0.08), (0.11, 0.21, 0.05), scale=5),
            "gun": paint("indmil_gun_iron", (0.18, 0.19, 0.2), (0.08, 0.08, 0.09), scale=8, roughness=0.4, metallic=0.6),
            "bronze": paint("indmil_gun_bronze", (0.66, 0.48, 0.24), (0.44, 0.3, 0.13), scale=6, roughness=0.35, metallic=0.65),
            "steel": paint("indmil_steel", (0.56, 0.58, 0.61), (0.36, 0.37, 0.4), scale=8, roughness=0.35, metallic=0.65),
            "brass": paint("indmil_brass", (0.86, 0.66, 0.3), (0.62, 0.44, 0.16), scale=6, roughness=0.3, metallic=0.7),
            "red_lead": paint("indmil_red_lead", (0.58, 0.23, 0.14), (0.4, 0.14, 0.08), scale=8, roughness=0.6),
            "plate": paint("indmil_plate", (0.44, 0.45, 0.47), (0.3, 0.31, 0.33), scale=6, roughness=0.45, metallic=0.45),
            "granite": paint("indmil_granite", (0.62, 0.61, 0.59), (0.45, 0.44, 0.43), scale=12),
            "setts": paint("indmil_setts", (0.5, 0.48, 0.45), (0.35, 0.33, 0.31), scale=22),
            "olive": paint("indmil_olive", (0.36, 0.38, 0.26), (0.24, 0.26, 0.17), scale=8),
        }
    )
    return m


# Pieces -----------------------------------------------------------------------


def _lifted(z, build):
    """Run `build` and raise everything it made by `z` (for helpers that
    stand their pieces on the ground, put on a pier or a rampart)."""
    before = {o.name for o in bpy.context.scene.objects}
    build()
    lift = empty("lift", (0.0, 0.0, z))
    for obj in list(bpy.context.scene.objects):
        if obj.name not in before and obj is not lift and obj.parent is None:
            obj.parent = lift
    return lift


def _railing(m, a, b, z=0.0, h=0.2):
    """Iron railings from a to b standing at height z: spear-topped bars
    between two rails, a post at each end."""
    (ax, ay), (bx, by) = a, b
    ln = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    mb = MeshBuilder("railing")
    n = max(4, int(ln / 0.055))
    for k in range(n + 1):
        t = k / n
        x, y = ax + (bx - ax) * t, ay + (by - ay) * t
        mb.tube([(x, y, z), (x, y, z + h)], 0.006, m["cast_iron"], sides=4)
        mb.tube([(x, y, z + h), (x, y, z + h + 0.03)], 0.011, m["cast_iron"], sides=4, radius_end=0.001)
    for zz in (z + h * 0.15, z + h * 0.85):
        mb.box(((ax + bx) / 2, (ay + by) / 2, zz), (ln, 0.012, 0.012), m["cast_iron"], rot=(0, 0, ang))
    mb.finish()
    for x, y in (a, b):
        box((0.03, 0.03, h + 0.04), (x, y, z + (h + 0.04) / 2), m["cast_iron"])


def _pier(m, x, y, h=0.46, w=0.15):
    """A brick gate pier with a stone cap and a ball finial."""
    box((w, w, h), (x, y, h / 2), tint(m["brick"], 0.75))
    for side, plane, a, b in (("-y", y - w / 2, x - w / 2, x + w / 2), ("-x", x - w / 2, y - w / 2, y + w / 2), ("+y", y + w / 2, x - w / 2, x + w / 2), ("+x", x + w / 2, y - w / 2, y + w / 2)):
        ind.brickwork(m, Wall(side, plane), a, b, 0.0, h - 0.02, seed=int(abs(x * 31 + y * 17)))
    box((w + 0.05, w + 0.05, 0.04), (x, y, h + 0.02), m["dressing"])
    box((w - 0.01, w - 0.01, 0.03), (x, y, h + 0.055), m["dressing"])
    sphere(0.045, (x, y, h + 0.11), m["dressing"], subdiv=2)


def _dwarf_wall(m, a, b, h=0.1, rail=0.2):
    """A low brick wall with a stone coping, iron railings along its top."""
    (ax, ay), (bx, by) = a, b
    ln = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    mid = ((ax + bx) / 2, (ay + by) / 2)
    box((ln, 0.08, h), (mid[0], mid[1], h / 2), m["brick"], rot=(0, 0, ang))
    box((ln, 0.11, 0.03), (mid[0], mid[1], h + 0.015), m["dressing"], rot=(0, 0, ang))
    _railing(m, a, b, z=h + 0.03, h=rail)


def _wavy_flag(m, x, y, z_top, w=0.42, h=0.26, amp=0.035, droop=0.025, n=12, phase=0.6):
    """A team flag flying toward +Y from a staff at (x, y), its hoist from
    z_top down, rippling more toward its fly."""
    mb = MeshBuilder("flag")
    t = 0.006
    rings = []
    for k in range(n + 1):
        u = k / n
        off = amp * u * math.sin(2 * math.pi * 1.3 * u + phase)
        yy = y + 0.018 + w * u
        top = z_top - droop * u * u
        bot = top - h + droop * 0.4 * u * u
        rings.append([(x + off - t, yy, top), (x + off + t, yy, top), (x + off + t, yy, bot), (x + off - t, yy, bot)])
    mb.loft(rings, m["team"], smooth=True)
    cloth = mb.finish()
    cloth["wind_panel"] = (*rings[0][0], *rings[-1][0], h)
    return cloth


def _flagstaff(m, x, y, z0=0.0, h=1.6, w=0.42, fh=0.27, base=True):
    """A white-painted flagstaff on a stepped stone base, with a gilt truck,
    a halyard and the team flag at the top. Returns the staff's top."""
    z1 = z0
    if base:
        box((0.17, 0.17, 0.05), (x, y, z0 + 0.025), m["dressing"])
        box((0.11, 0.11, 0.07), (x, y, z0 + 0.085), m["dressing"])
        z1 = z0 + 0.12
    cylinder(0.019, h, (x, y, z1 + h / 2), m["frame"], verts=10, radius_top=0.011)
    cylinder(0.024, 0.02, (x, y, z1 + h + 0.005), m["frame"], verts=10)
    sphere(0.024, (x, y, z1 + h + 0.032), m["gold"], subdiv=1)
    mdl.stretch(mdl.rod(0.0028, m["rope"]), (x + 0.024, y, z1 + 0.32), (x + 0.012, y, z1 + h))
    box((0.012, 0.03, 0.012), (x + 0.02, y, z1 + 0.3), m["cast_iron"], bevel=False)  # the cleat
    _wavy_flag(m, x, y, z1 + h - 0.03, w, fh)
    return z1 + h


def _sentry_box(m, x, y, rot=0.0):
    """A timber sentry box, open at the front (local -Y), painted white with
    team stripes and a team pyramid roof."""
    root = mdl._root(x, y, 0.0, rot)
    w, d, h = 0.24, 0.22, 0.52
    z = 0.04
    box((w + 0.05, d + 0.05, z), (0, 0, z / 2), m["dressing"], parent=root)
    box((w - 0.05, d - 0.04, h - 0.04), (0, 0.012, z + h / 2 - 0.02), m["window"], parent=root, bevel=False)
    for s in (-1, 1):
        box((0.025, d, h), (s * (w / 2 - 0.0125), 0, z + h / 2), m["frame"], parent=root)
        for k in (-1, 1):
            box((0.006, 0.045, h - 0.07), (s * (w / 2 + 0.001), k * 0.055, z + h / 2 - 0.01), m["team"], parent=root, bevel=False)
    box((w, 0.025, h), (0, d / 2 - 0.0125, z + h / 2), m["frame"], parent=root)
    for k in (-1, 1):
        box((0.045, 0.006, h - 0.07), (k * 0.06, d / 2 + 0.001, z + h / 2 - 0.01), m["team"], parent=root, bevel=False)
    box((w, 0.03, 0.08), (0, -d / 2 + 0.015, z + h - 0.04), m["frame"], parent=root)
    box((w + 0.03, d + 0.03, 0.025), (0, 0, z + h + 0.012), m["frame"], parent=root)
    cylinder(0.205, 0.16, (0, 0, z + h + 0.1), m["team"], verts=4, radius_top=0.01, rot=(0, 0, math.pi / 4), parent=root, smooth=False)
    sphere(0.02, (0, 0, z + h + 0.19), m["gold"], subdiv=1, parent=root)
    return root


def _rifle(mb, m, butt, muzzle, bayonet=0.07):
    """A rifle from its butt to its muzzle: wooden stock and fore-end, the
    barrel, and a fixed bayonet beyond the muzzle."""
    b, t = Vector(butt), Vector(muzzle)
    d = t - b
    ln = d.length
    dn = d.normalized()
    stock = tint(m["timber"], 1.25, warm=0.1)
    mb.tube([b, b + dn * ln * 0.32], 0.017, stock, sides=6, radius_end=0.01)
    mb.tube([b + dn * ln * 0.32, b + dn * ln * 0.86], 0.0105, stock, sides=6)
    mb.tube([b + dn * ln * 0.3, t], 0.0065, m["gun"], sides=6)
    for k in (0.5, 0.8):
        mb.tube([b + dn * ln * (k - 0.012), b + dn * ln * (k + 0.012)], 0.012, m["brass"], sides=6)
    mb.tube([t, t + dn * bayonet], 0.004, m["steel"], sides=4, radius_end=0.0008)


def _piled_arms(m, x, y, n=3, rot=0.0, h=0.38, r=0.13):
    """Rifles piled in a pyramid, their bayonets crossed at the top."""
    mb = MeshBuilder("piled_arms")
    top = Vector((x, y, h))
    for k in range(n):
        a = rot + 2 * math.pi * k / n
        out = Vector((math.cos(a), math.sin(a), 0.0))
        butt = Vector((x, y, 0.0)) + out * r
        cross = top - out * 0.022
        muzzle = butt + (cross - butt) * 1.12
        _rifle(mb, m, butt, muzzle)
    mb.finish()


def _pediment(m, x, y, w, z0, h, depth=0.08, crest=True):
    """A stone pediment on a wall facing -Y at y: a brick tympanum framed by
    raking and level cornices, with a team roundel in a stone wreath."""
    mb = MeshBuilder("pediment")
    prof = [(x - w / 2, z0), (x + w / 2, z0), (x, z0 + h)]
    mb.loft([[(px, y, pz) for px, pz in prof], [(px, y + depth, pz) for px, pz in prof]], tint(m["brick"], 0.85))
    mb.finish()
    wall = Wall("-y", y)
    ang = math.atan2(h, w / 2)
    ln = math.hypot(w / 2, h) + 0.07
    for s in (-1, 1):
        wall.box(x + s * w / 4, z0 + h / 2 + 0.02, ln, 0.055, 0.06, m["dressing"], out=-0.005, tilt=-s * ang)
    wall.box(x, z0 + 0.02, w + 0.08, 0.05, 0.065, m["dressing"], out=-0.005)
    if crest:
        rot = mdl._disc_rot(wall)
        cz = z0 + h * 0.4
        r = min(h * 0.27, 0.09)
        cylinder(r + 0.025, 0.02, wall.pt(x, cz, 0.01), m["dressing"], verts=20, rot=rot)
        cylinder(r, 0.02, wall.pt(x, cz, 0.022), m["team"], verts=20, rot=rot)
        sphere(r * 0.28, wall.pt(x, cz, 0.032), m["gold"], subdiv=1, scale=(1, 1, 1))
    # Acroteria: small stone blocks at the corners and apex.
    for px, pz in ((x - w / 2, z0 + 0.05), (x + w / 2, z0 + 0.05), (x, z0 + h + 0.04)):
        box((0.06, depth * 0.8, 0.06), (px, y + depth * 0.45, pz + 0.02), m["dressing"])


def _louvre_lantern(m, x, y, z, w=0.24, h=0.2, roof_h=0.16, cap="slate", vane=True):
    """A square louvred ventilator: corner posts round tilted slats, a
    pyramid cap, a ball finial and a weathervane. Stands from z up."""
    box((w - 0.03, w - 0.03, h), (x, y, z + h / 2), tint(m["frame"], 0.45))
    box((w + 0.03, w + 0.03, 0.035), (x, y, z + 0.017), m["frame"])
    for dx in (-1, 1):
        for dy in (-1, 1):
            box((0.03, 0.03, h), (x + dx * (w / 2 - 0.015), y + dy * (w / 2 - 0.015), z + h / 2), m["frame"])
    mb = MeshBuilder("louvres")
    n = max(3, int((h - 0.05) / 0.032))
    for k in range(n):
        zz = z + 0.05 + (h - 0.07) * (k + 0.5) / n
        for s in (-1, 1):
            mb.box((x, y + s * (w / 2 - 0.01), zz), (w - 0.05, 0.028, 0.007), m["frame"], rot=(s * 0.7, 0, 0))
            mb.box((x + s * (w / 2 - 0.01), y, zz), (0.028, w - 0.05, 0.007), m["frame"], rot=(0, -s * 0.7, 0))
    mb.finish()
    box((w + 0.04, w + 0.04, 0.03), (x, y, z + h + 0.015), m["frame"])
    r = (w / 2 + 0.05) / math.cos(math.pi / 4)
    cylinder(r, roof_h, (x, y, z + h + 0.03 + roof_h / 2), m[cap], verts=4, radius_top=0.008, rot=(0, 0, math.pi / 4), smooth=False)
    top = z + h + 0.03 + roof_h
    sphere(0.022, (x, y, top + 0.01), m["gold"], subdiv=1)
    if vane:
        cylinder(0.005, 0.2, (x, y, top + 0.1), m["cast_iron"], verts=5)
        box((0.09, 0.006, 0.006), (x, y, top + 0.1), m["cast_iron"], bevel=False)
        box((0.006, 0.09, 0.006), (x, y, top + 0.1), m["cast_iron"], bevel=False)
        box((0.15, 0.006, 0.012), (x + 0.01, y, top + 0.17), m["gold"], bevel=False)
        box((0.04, 0.004, 0.04), (x - 0.06, y, top + 0.17), m["gold"], bevel=False)
        cylinder(0.018, 0.03, (x + 0.08, y, top + 0.17), m["gold"], verts=4, radius_top=0.0, rot=(0, math.pi / 2, 0))
    return top


def _vent_window(m, wall, u, z, w=0.14, h=0.12):
    """A small barred opening high in a stable wall, with stone lintel and sill."""
    wall.box(u, z, w, h, 0.02, m["window"], out=-0.012, bevel=False)
    for k in range(1, 4):
        wall.box(u - w / 2 + w * k / 4, z, 0.012, h, 0.012, m["cast_iron"], out=-0.004, bevel=False)
    wall.box(u, z + h / 2 + 0.03, w + 0.08, 0.05, 0.04, m["dressing"])
    wall.box(u, z - h / 2 - 0.018, w + 0.06, 0.035, 0.05, m["dressing"])


def _oculus(m, wall, u, z, r=0.09):
    """A round window in a stone ring, with iron bars across it."""
    rot = mdl._disc_rot(wall)
    cylinder(r, 0.02, wall.pt(u, z, 0.0), m["window"], verts=20, rot=rot)
    ring(r + 0.018, 0.022, wall.pt(u, z, 0.012), m["dressing"], rot=rot, segments=20)
    for k in range(4):
        wall.box(u, z, 2 * r, 0.011, 0.012, m["cast_iron"], out=0.004, tilt=k * math.pi / 4, bevel=False)


def _iron_window(m, wall, u, z, w=0.26, h=0.46, cols=4, rows=6, lit=False):
    """A tall round-headed cast-iron window of small panes, its bottom at z:
    glazing bars, radial bars in the head, a stone arch and sill."""
    pane = m["lit"] if lit else m["glass"]
    rect = h - w / 2
    wall.box(u, z + rect / 2, w, rect, 0.02, pane, out=-0.014, bevel=False)
    mdl._arch(wall, u, z + rect, 0.003, w / 2, 0.02, pane, out=-0.014)
    for k in range(1, cols):
        wall.box(u - w / 2 + w * k / cols, z + rect / 2, 0.009, rect, 0.012, m["cast_iron"], out=-0.004, bevel=False)
    for k in range(1, rows):
        wall.box(u, z + rect * k / rows, w, 0.009, 0.012, m["cast_iron"], out=-0.004, bevel=False)
    for k in range(1, 4):
        a = math.pi * k / 4
        wall.box(u + w / 4 * math.cos(a), z + rect + w / 4 * math.sin(a), w / 2, 0.009, 0.012, m["cast_iron"], out=-0.004, tilt=a, bevel=False)
    mdl._arch(wall, u, z + rect, w / 2 - 0.014, w / 2, 0.016, m["cast_iron"], out=-0.004)
    for s in (-1, 1):
        wall.box(u + s * (w / 2 + 0.012), z + rect / 2, 0.024, rect, 0.016, m["cast_iron"], out=-0.004, bevel=False)
    mdl._arch(wall, u, z + rect, w / 2 + 0.004, w / 2 + 0.06, 0.03, m["dressing"])
    wall.box(u, z + rect + w / 2 + 0.05, 0.05, 0.08, 0.04, m["dressing"])  # keystone
    wall.box(u, z - 0.02, w + 0.08, 0.04, 0.06, m["dressing"])


def _window_hole(u, z, w, h, arch=False):
    """The brickwork hole round a sash window centred at (u, z)."""
    top = z + h / 2 + (w / 2 + 0.08 if arch else 0.09)
    return (u - w / 2 - 0.035, u + w / 2 + 0.035, z - h / 2 - 0.04, top)


def _shot_pile(m, x, y, base=4, r=0.04, mat=None):
    """Round shot stacked in a square pyramid."""
    mat = mat or m["cast_iron"]
    for level in range(base):
        n = base - level
        z = r + level * r * math.sqrt(2)
        for i in range(n):
            for j in range(n):
                sphere(r, (x + (i - (n - 1) / 2) * 2 * r, y + (j - (n - 1) / 2) * 2 * r, z), mat, subdiv=2)


def _gun_tube(m, x, y, z, rot, length=0.5, r=0.045, mat=None, tilt=0.0):
    """A cast gun barrel lying along local +X (muzzle), its trunnions at the
    pivot: tapered chase, breech reinforce, muzzle swell and cascabel."""
    mat = mat or m["gun"]
    root = mdl._root(x, y, z, rot)
    root.rotation_euler = (0.0, -tilt, rot)
    cylinder(r, length, (length / 2 - 0.12, 0, 0), mat, verts=16, radius_top=r * 0.72, rot=(0, math.pi / 2, 0), parent=root)
    cylinder(r * 1.12, 0.14, (-0.06, 0, 0), mat, verts=16, rot=(0, math.pi / 2, 0), parent=root)
    ring(r * 1.1, 0.008, (0.02, 0, 0), mat, rot=(0, math.pi / 2, 0), parent=root, segments=16)
    cylinder(r * 0.86, 0.04, (length - 0.14, 0, 0), mat, verts=16, rot=(0, math.pi / 2, 0), parent=root)
    cylinder(r * 0.7, 0.03, (-0.145, 0, 0), mat, verts=14, rot=(0, math.pi / 2, 0), parent=root)
    sphere(r * 0.42, (-0.18, 0, 0), mat, subdiv=2, parent=root)
    for s in (-1, 1):
        cylinder(r * 0.34, 0.05, (0.06, s * (r + 0.02), 0), mat, verts=10, rot=(math.pi / 2, 0, 0), parent=root)
    return root


def _field_gun(m, x, y, rot=0.0, s=1.0):
    """A field gun on its carriage, muzzle toward local +X: spoked wheels
    with iron tyres, a team-painted carriage whose trail rests on the
    ground, a bronze barrel on trunnions, an elevating screw and a rammer."""
    root = mdl._root(x, y, 0.0, rot)
    root.scale = (s, s, s)
    r = 0.17
    paint_ = m["team"]
    for side in (-1, 1):
        siege._wheel(m, root, (0.0, side * 0.165, r), r, 0.04, spokes=12)
    cylinder(0.02, 0.37, (0, 0, r), m["iron"], verts=8, rot=(math.pi / 2, 0, 0), parent=root)
    box((0.07, 0.24, 0.05), (0.0, 0, r + 0.035), paint_, parent=root)  # axle-tree bed
    for side in (-1, 1):
        box((0.36, 0.024, 0.09), (-0.04, side * 0.06, r + 0.06), paint_, rot=(0, 0.1, 0), parent=root)  # cheeks
        for sx in (-0.17, 0.08):
            box((0.03, 0.006, 0.07), (sx, side * 0.073, r + 0.05), m["iron"], parent=root, bevel=False)  # straps
    ln = 0.6
    ang = math.atan2(r + 0.02 - 0.035, ln)
    box((ln, 0.08, 0.06), (-0.12 - ln / 2, 0, (r + 0.02 + 0.035) / 2), paint_, rot=(0, -ang, 0), parent=root)
    box((0.06, 0.1, 0.035), (-0.72, 0, 0.02), m["iron"], parent=root)  # trail eye and spade
    ring(0.025, 0.006, (-0.74, 0, 0.055), m["iron"], parent=root, segments=10)
    # Ammunition boxes on the axle, team lids.
    for side in (-1, 1):
        box((0.1, 0.08, 0.06), (0.0, side * 0.105, r + 0.09), m["wood"], parent=root)
        box((0.11, 0.09, 0.012), (0.0, side * 0.105, r + 0.125), paint_, parent=root, bevel=False)
    # The barrel on its trunnions, a little elevated.
    tube = _gun_tube(m, 0.0, 0.0, r + 0.12, 0.0, length=0.58, r=0.04, mat=m["bronze"], tilt=0.06)
    tube.parent = root
    cylinder(0.01, 0.1, (-0.17, 0, r + 0.07), m["iron"], verts=6, parent=root)  # elevating screw
    cylinder(0.022, 0.012, (-0.17, 0, r + 0.12), m["iron"], verts=8, parent=root)
    # A rammer and sponge laid along the trail.
    cylinder(0.008, 0.6, (-0.4, 0.07, 0.11), m["wood"], verts=6, rot=(0, math.pi / 2 - 0.12, 0), parent=root)
    cylinder(0.022, 0.06, (-0.12, 0.07, 0.15), m["sack"], verts=8, rot=(0, math.pi / 2 - 0.12, 0), parent=root)
    return root


def _fortress_gun(m, x, y, z, ang):
    """A garrison gun on an iron carriage over a timber traversing slide,
    its muzzle toward `ang`."""
    root = mdl._root(x, y, z, ang)
    box((0.5, 0.14, 0.035), (0.02, 0, 0.018), m["timber"], parent=root)
    for s in (-1, 1):
        box((0.5, 0.02, 0.02), (0.02, s * 0.05, 0.045), m["iron"], parent=root, bevel=False)
    cylinder(0.035, 0.03, (0.22, 0, 0.018), m["iron"], verts=10, parent=root)  # the pivot
    for s in (-1, 1):
        mb = MeshBuilder("cheek")
        prof = [(-0.13, 0.05), (0.12, 0.05), (0.12, 0.17), (0.02, 0.17), (-0.04, 0.12), (-0.13, 0.12)]
        mb.loft([[(px, s * 0.07 - 0.012, pz) for px, pz in prof], [(px, s * 0.07 + 0.012, pz) for px, pz in prof]], m["cast_iron"])
        mb.finish(parent=root)
        for xx in (-0.1, 0.09):
            cylinder(0.03, 0.018, (xx, s * 0.085, 0.06), m["cast_iron"], verts=12, rot=(math.pi / 2, 0, 0), parent=root)
    box((0.2, 0.16, 0.02), (0.0, 0, 0.06), m["cast_iron"], parent=root)
    tube = _gun_tube(m, 0.06, 0.0, 0.18, 0.0, length=0.48, r=0.05, mat=m["gun"], tilt=0.03)
    tube.parent = root
    return root


def _brick_block(m, x0, x1, y0, y1, z0, z1, faces=("-y", "-x"), holes=None, plinth=0.1, string=None, cornice=True, seed=0):
    """A brick block from z0 to z1 with a stone plinth, brickwork, a string
    course and a cornice on the listed faces. Returns {side: Wall}."""
    box((x1 - x0, y1 - y0, z1 - z0), ((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2), tint(m["brick"], 0.72))
    spec = {
        "-y": (Wall("-y", y0), x0, x1),
        "+y": (Wall("+y", y1), x0, x1),
        "-x": (Wall("-x", x0), y0, y1),
        "+x": (Wall("+x", x1), y0, y1),
    }
    walls = {}
    for k, side in enumerate(faces):
        wall, a, b = spec[side]
        hs = tuple((holes or {}).get(side, ()))
        if plinth:
            masonry(wall, a, b, z0, z0 + plinth, tint(m["dressing"], 0.84), block=(0.24, plinth), proud=0.028, holes=hs, seed=seed + k, shade=0.06)
        ind.brickwork(m, wall, a, b, z0 + plinth, z1 - (0.08 if cornice else 0.0), holes=hs, seed=seed + 10 + k)
        if string is not None:
            wall.box((a + b) / 2, string, b - a + 0.02, 0.045, 0.045, m["dressing"])
        if cornice:
            wall.box((a + b) / 2, z1 - 0.045, b - a + 0.05, 0.09, 0.07, m["dressing"])
        walls[side] = wall
    return walls


def _ammo_box(m, x, y, z=0.0, rot=0.0, s=0.16):
    """A painted ammunition box with rope handles and a team lid."""
    root = mdl._root(x, y, z, rot)
    box((s, s * 0.6, s * 0.5), (0, 0, s * 0.25), m["olive"], parent=root)
    box((s + 0.01, s * 0.6 + 0.01, 0.014), (0, 0, s * 0.5 + 0.004), m["team"], parent=root, bevel=False)
    for sx in (-1, 1):
        ring(0.016, 0.004, (sx * (s / 2 + 0.004), 0, s * 0.32), m["rope"], rot=(0, math.pi / 2, 0), parent=root, segments=8)
    return root


# Buildings ---------------------------------------------------------------------


def barracks():
    """A two-storey brick barrack block under a slate hip roof: sash windows
    in long rows, a pedimented centre with the team crest over an arched
    door, chimneys and a louvred bell cupola. Before it a gravel parade
    ground behind railings, sentry boxes either side of the gate, a white
    flagstaff with the colours and the men's rifles piled in pyramids."""
    m = _mats()
    mdl.dirt_patch(1.5, 1.5, seed=21, mat=m["gravel"])
    x0, x1, y0, y1 = -1.4, 1.4, 0.05, 1.22
    plinth, string, eaves = 0.18, 0.76, 1.34
    p0, p1, py = -0.42, 0.42, -0.19  # the pavilion: its sides and its front

    # Windows first, so the brickwork can leave room for them.
    wings = (0.6, 0.875, 1.15)
    front_w = [(s * u, 0.47, 0.13, 0.32, False) for s in (-1, 1) for u in wings] + [(s * u, 1.04, 0.13, 0.28, False) for s in (-1, 1) for u in wings]
    left_w = [(u, 0.47, 0.13, 0.32, False) for u in (0.33, 0.98)] + [(u, 1.04, 0.13, 0.28, False) for u in (0.33, 0.655, 0.98)]
    door_l = (0.655, 0.18, 0.2, 0.44)
    walls = _brick_block(
        m, x0, x1, y0, y1, 0.0, eaves, string=string, seed=21,
        holes={
            "-y": [_window_hole(u, z, w, h, a) for u, z, w, h, a in front_w],
            "-x": [_window_hole(u, z, w, h, a) for u, z, w, h, a in left_w] + [(door_l[0] - 0.15, door_l[0] + 0.15, 0.0, 0.72)],
        },
        plinth=plinth,
    )
    front, left = walls["-y"], walls["-x"]
    for k, (u, z, w, h, a) in enumerate(front_w):
        ind.sash(m, front, u, z, w=w, h=h, arch=a, lit=k in (4, 7))
    for k, (u, z, w, h, a) in enumerate(left_w):
        ind.sash(m, left, u, z, w=w, h=h, arch=a, lit=k == 3)
    mdl._door(m, left, door_l[0], w=door_l[2], h=door_l[3], z0=0.18, frame="dressing", planks=3, step=None)
    box((0.12, 0.34, 0.06), (x0 - 0.06, door_l[0], 0.03), m["dressing"])
    box((0.07, 0.28, 0.06), (x0 - 0.035, door_l[0], 0.09), m["dressing"])
    box((0.03, 0.24, 0.06), (x0 - 0.015, door_l[0], 0.15), m["dressing"])
    for x, y, dx, dy in ((x0, y0, 1, 1), (x1, y0, -1, 1), (x0, y1, 1, -1)):
        quoins(x, y, plinth, eaves - 0.09, m["dressing"], dx=dx, dy=dy, long=0.14, short=0.08, course=0.11, seed=22)

    # The pavilion, standing forward of the middle, with the door.
    pw = _brick_block(
        m, p0, p1, py, y0 + 0.02, 0.0, eaves, faces=("-y", "-x"), string=string, seed=31,
        holes={"-y": [(-0.2, 0.2, 0.0, 0.76), _window_hole(0.0, 0.97, 0.15, 0.26, True)]},
        plinth=plinth,
    )
    pfront = pw["-y"]
    for x in (p0, p1):
        quoins(x, py, plinth, eaves - 0.09, m["dressing"], dx=1 if x < 0 else -1, dy=1, long=0.13, short=0.08, course=0.11, seed=23)
    door_m = dict(m, door=m["team"])
    mdl._door(door_m, pfront, 0.0, w=0.26, h=0.5, z0=plinth, frame="dressing", planks=4, arch=True, step=None)
    ind.sash(m, pfront, 0.0, 0.97, w=0.15, h=0.26, arch=True, lit=True)
    pfront.box(0.0, 0.8, 0.3, 0.05, 0.05, m["dressing"], out=0.02)  # a hood over the door
    for k, (w, d) in enumerate(((0.52, 0.24), (0.44, 0.16), (0.36, 0.08))):
        box((w, d, 0.06), (0.0, py - d / 2, 0.03 + 0.06 * k), m["dressing"])
    _pediment(m, 0.0, py, p1 - p0 + 0.08, eaves - 0.02, 0.34)

    # Roofs: a slate hip with team fascia, the pavilion's gable running back
    # into it, chimney stacks and the bell cupola on the ridge.
    tiled_hip(x1 - x0, y1 - y0, 0.52, (0, (y0 + y1) / 2, eaves), m["slate"], style="slate", overhang=0.1, ridge=1.8, trim=m["team"], seed=21)
    proof = mdl._root(0.0, (py + 0.62) / 2, eaves, math.pi / 2)
    tiled_gable(0.62 - py, p1 - p0, 0.32, (0, 0, 0), m["slate"], style="slate", overhang=0.03, trim=m["team"], seed=22, parent=proof)
    for x, seed in ((-0.95, 24), (0.95, 25)):
        ind.stack(m, x, 0.86, eaves + 0.2, eaves + 0.72, seed=seed)
    cz = eaves + 0.5
    _louvre_lantern(m, 0.0, (y0 + y1) / 2 + 0.05, cz, w=0.22, h=0.2, roof_h=0.15)
    box((0.28, 0.28, 0.2), (0.0, (y0 + y1) / 2 + 0.05, cz - 0.08), m["slate"])

    # The parade ground: railings on a dwarf wall along the front with gate
    # piers, sentry boxes at the gate, lamps by the steps, the flagstaff
    # and piled arms.
    gy = -1.42
    for a, b in (((-1.42, gy), (-0.32, gy)), ((0.32, gy), (1.42, gy)), ((-1.42, gy), (-1.42, -0.15)), ((1.42, gy), (1.42, -0.15))):
        _dwarf_wall(m, a, b)
    for x in (-0.25, 0.25):
        _pier(m, x, gy, h=0.48)
    for x in (-1.42, 1.42):
        _pier(m, x, gy, h=0.36, w=0.12)
    for x in (-0.52, 0.52):
        _sentry_box(m, x, -1.16)
    for x in (-0.36, 0.36):
        ind.gas_lamp(m, x, py - 0.3, h=0.66)
    _flagstaff(m, -0.92, -0.62, h=1.7, w=0.44, fh=0.28)
    for k, x in enumerate((0.38, 0.72, 1.06)):
        _piled_arms(m, x, -0.74, n=3, rot=0.4 + k * 0.7)
    # A drum by the flagstaff, ammunition boxes and a barrel by the wall.
    drum = mdl._root(-0.7, -0.78, 0.0, 0.3)
    cylinder(0.055, 0.07, (0, 0, 0.035), m["brass"], verts=16, parent=drum)
    for z in (0.006, 0.064):
        ring(0.056, 0.008, (0, 0, z), m["team"], parent=drum, segments=16)
    cylinder(0.05, 0.004, (0, 0, 0.071), m["canvas"], verts=16, parent=drum)
    _ammo_box(m, 1.18, -0.22, rot=0.1)
    _ammo_box(m, 1.2, -0.04, rot=-0.08)
    _ammo_box(m, 1.19, -0.13, z=0.08, rot=0.25, s=0.14)
    mdl._barrel(m, 1.25, -0.42, r=0.07, h=0.18)
    mdl._bench(m, -0.95, -0.08, length=0.5)


def _hitching_rail(m, a, b, h=0.3, posts=3):
    """An iron hitching rail on posts with ball tops, rings for the reins."""
    (ax, ay), (bx, by) = a, b
    for k in range(posts):
        t = k / (posts - 1)
        x, y = ax + (bx - ax) * t, ay + (by - ay) * t
        cylinder(0.03, 0.03, (x, y, 0.015), m["cast_iron"], verts=10)
        cylinder(0.016, h, (x, y, h / 2), m["cast_iron"], verts=8)
        sphere(0.024, (x, y, h + 0.012), m["cast_iron"], subdiv=1)
    mb = MeshBuilder("rail")
    mb.tube([(ax, ay, h - 0.02), (bx, by, h - 0.02)], 0.011, m["cast_iron"], sides=8)
    mb.finish()


def _pump(m, x, y, rot=0.0):
    """A cast-iron hand pump: a column with a domed cap, a spout toward
    local +X and a long curved handle behind."""
    root = mdl._root(x, y, 0.0, rot)
    ci = m["cast_iron"]
    box((0.12, 0.12, 0.04), (0, 0, 0.02), m["dressing"], parent=root)
    cylinder(0.034, 0.44, (0, 0, 0.26), ci, verts=12, radius_top=0.028, parent=root)
    for z in (0.1, 0.3):
        ring(0.035, 0.007, (0, 0, z), ci, parent=root, segments=12)
    sphere(0.036, (0, 0, 0.49), ci, scale=(1, 1, 0.75), parent=root)
    sphere(0.014, (0, 0, 0.53), ci, subdiv=1, parent=root)
    mb = MeshBuilder("pump")
    mb.tube([(0.02, 0, 0.34), (0.1, 0, 0.34), (0.13, 0, 0.3)], 0.014, ci, sides=8, radius_end=0.011)
    mb.tube([(-0.02, 0, 0.44), (-0.12, 0, 0.5), (-0.24, 0, 0.5), (-0.3, 0, 0.45)], 0.008, ci, sides=6)
    mb.finish(parent=root)
    return root


def _iron_trough(m, x, y, rot=0.0, length=0.6, w=0.18, h=0.15):
    """A cast-iron horse trough with a rolled rim on short feet, full."""
    root = mdl._root(x, y, 0.0, rot)
    ci = m["cast_iron"]
    z0 = 0.04
    for s in (-1, 1):
        box((length, 0.02, h), (0, s * w / 2, z0 + h / 2), ci, parent=root)
        box((0.02, w, h), (s * length / 2, 0, z0 + h / 2), ci, parent=root)
        box((length + 0.02, 0.03, 0.022), (0, s * w / 2, z0 + h), ci, parent=root)
        box((0.03, w + 0.02, 0.022), (s * length / 2, 0, z0 + h), ci, parent=root)
        for t in (-1, 1):
            box((0.05, 0.05, z0), (s * (length / 2 - 0.05), t * (w / 2 - 0.03), z0 / 2), ci, parent=root)
    box((length, w, 0.02), (0, 0, z0 + 0.01), ci, parent=root)
    box((length - 0.03, w - 0.03, 0.01), (0, 0, z0 + h - 0.025), m["water"], parent=root, bevel=False)
    return root


def _big_door(m, wall, u, w, h, swing=0.35, leaves=True):
    """A big round-headed doorway in `wall`, dark inside, in a stone
    surround with a keystone, its two team-painted leaves swung open."""
    rect = h - w / 2
    wall.box(u, rect / 2, w, rect, 0.02, m["window"], out=-0.012, bevel=False)
    mdl._arch(wall, u, rect, 0.003, w / 2, 0.02, m["window"], out=-0.012)
    mdl._arch(wall, u, rect, w / 2, w / 2 + 0.06, 0.04, m["dressing"])
    wall.box(u, rect + w / 2 + 0.05, 0.06, 0.09, 0.05, m["dressing"])
    if not leaves:
        return rect
    # Which way the leaves turn: outward, then back toward their own side.
    n = (wall.sign, 0.0) if wall.axis == "x" else (0.0, wall.sign)
    t = (0.0, 1.0) if wall.axis == "x" else (1.0, 0.0)
    out_ang = math.atan2(n[1], n[0])
    sigma = 1.0 if n[0] * t[1] - n[1] * t[0] > 0 else -1.0
    for s in (-1, 1):
        wall.box(u + s * (w / 2 + 0.03), rect / 2, 0.06, rect, 0.04, m["dressing"])
        x, y, _ = wall.pt(u + s * (w / 2 - 0.01), 0.0, 0.03)
        leaf = mdl._root(x, y, 0.0, out_ang + s * sigma * swing)
        box((w / 2, 0.025, rect - 0.02), (w / 4, 0, rect / 2), m["team"] if leaves else m["door"], parent=leaf)
        for zz in (0.12, rect - 0.12):
            box((w / 2 - 0.02, 0.032, 0.026), (w / 4, 0, zz), m["iron"], parent=leaf, bevel=False)
        box((math.hypot(w / 2, rect) - 0.08, 0.03, 0.03), (w / 4, 0, rect / 2), m["timber"], rot=(0, -s * math.atan2(rect, w / 2), 0), parent=leaf)
    return rect


def stable():
    """A cavalry depot: a long single-storey brick stable range under slate,
    a row of arched stall doors with team lower leaves and horses looking
    out, barred vents between them, a louvred ventilation cupola on the
    ridge, and a carriage door and hay loft in the gable. In the cobbled
    yard two saddled troop horses stand at an iron hitching rail, with a
    pump and trough, a saddle rack, a mounting block, hay bales and a hay
    cart."""
    m = _mats()
    mdl.dirt_patch(1.5, 1.5, seed=41, mat=m["setts"])
    x0, x1, y0, y1 = -1.4, 1.4, 0.18, 1.26
    cy = (y0 + y1) / 2
    plinth, H = 0.1, 0.88
    stalls = (-1.05, -0.35, 0.35, 1.05)
    vents = (-0.7, 0.0, 0.7)
    dw, dh, dz = 0.3, 0.6, 0.02
    gu, gw, gh = cy, 0.44, 0.7
    walls = _brick_block(
        m, x0, x1, y0, y1, 0.0, H, plinth=plinth, seed=41,
        holes={
            "-y": [(u - dw / 2 - 0.05, u + dw / 2 + 0.05, 0.0, dz + dh + 0.07) for u in stalls] + [(u - 0.1, u + 0.1, 0.5, 0.72) for u in vents],
            "-x": [(gu - gw / 2 - 0.07, gu + gw / 2 + 0.07, 0.0, gh + 0.1)],
        },
    )
    front, left = walls["-y"], walls["-x"]
    for x, y, dx, dy in ((x0, y0, 1, 1), (x1, y0, -1, 1), (x0, y1, 1, -1)):
        quoins(x, y, plinth, H - 0.09, m["dressing"], dx=dx, dy=dy, long=0.13, short=0.08, course=0.105, seed=42)
    for i, u in enumerate(stalls):
        mdl._stall_door(m, front, u, w=dw, h=dh, z0=dz, open_top=i != 3, frame="dressing", arch=True, leaf="team")
        front.box(u, dz + dh + 0.075, 0.06, 0.08, 0.045, m["dressing"])  # keystone
    mdl._horse_peek(front, stalls[0], 0.5, "bay", turn=-0.25)
    mdl._horse_peek(front, stalls[2], 0.5, "grey", turn=0.3)
    for u in vents:
        _vent_window(m, front, u, 0.6)
    _big_door(m, left, gu, gw, gh)
    box((0.3, gw + 0.16, 0.03), (x0 - 0.14, gu, 0.015), m["granite"])  # a stone apron before it

    # Slate roof with team barge boards; the hay loft in the gable, its
    # hoist beam, and the cupola on the ridge.
    tiled_gable(x1 - x0, y1 - y0, 0.55, (0, cy, H), m["slate"], style="slate", overhang=0.12, end_mat=tint(m["brick"], 0.72), trim=m["team"], seed=41)
    gable = Wall("-x", x0)
    ind.brickwork(m, gable, cy - 0.3, cy + 0.3, H, H + 0.2, holes=((cy - 0.16, cy + 0.16, H, H + 0.4),), seed=43)
    gable.box(cy, H + 0.15, 0.2, 0.22, 0.02, m["window"], out=-0.012, bevel=False)
    for s in (-1, 1):
        gable.box(cy + s * 0.12, H + 0.15, 0.04, 0.27, 0.04, m["dressing"])
        door = mdl._root(x0 - 0.01, cy + s * 0.1, H + 0.04, math.pi - s * 0.5)
        box((0.1, 0.02, 0.21), (0.05, 0, 0.11), m["wood"], parent=door)
    gable.box(cy, H + 0.03, 0.3, 0.04, 0.06, m["dressing"])
    hay = sphere(0.1, gable.pt(cy, H + 0.09, 0.02), m["straw"], scale=(0.7, 1.1, 0.6), subdiv=3)
    mdl.lumpy(hay, strength=0.025, size=0.05, seed=41)
    gable.box(cy, H + 0.36, 0.05, 0.05, 0.34, m["timber"])
    sphere(0.025, gable.pt(cy, H + 0.33, 0.3), m["iron"], subdiv=1)
    mdl.stretch(mdl.rod(0.004, m["rope"]), gable.pt(cy, H + 0.33, 0.3), gable.pt(cy, H - 0.1, 0.3))
    ring(0.02, 0.004, gable.pt(cy, H - 0.12, 0.3), m["iron"], rot=(math.pi / 2, 0, 0), segments=8)
    _flagstaff(m, x0 + 0.06, cy, z0=H + 0.48, h=0.55, w=0.34, fh=0.21, base=False)
    _louvre_lantern(m, 0.0, cy, H + 0.48, w=0.3, h=0.24, roof_h=0.2, cap="verdigris")
    box((0.36, 0.36, 0.24), (0.0, cy, H + 0.38), m["slate"])
    ind.stack(m, 0.95, cy + 0.2, H + 0.3, H + 0.72, w=0.18, seed=44)

    # The yard: horses at the rail, the pump and trough, tack and hay.
    rx = -1.28
    _hitching_rail(m, (rx, -1.32), (rx, -0.3))
    for (y, coat, t) in ((-1.02, "bay", 0.2), (-0.56, "chestnut", 0.6)):
        root = mdl._root(-0.92, y, 0.0, math.pi)
        root.scale = (mdl.STABLE_HORSE,) * 3
        horse = army.Horse(parent=root, coat=coat, saddle=True)
        horse.pose("idle", t)
        horse.neck.rotation_euler = (0, 0.3, 0)
        tie = (rx + 0.01, y + 0.03, 0.28)
        ends = [Vector(tie), Vector((tie[0], tie[1] - 0.06, tie[2]))]
        horse.place_reins(hands=ends)
        for side, rein, end in zip((-1, 1), horse.reins, ends):
            rein["hitch"] = end
            rein["poll"] = horse.head
            rein["side"] = side
    _iron_trough(m, 0.0, -0.32, length=0.56)
    _pump(m, 0.38, -0.32, rot=math.pi)
    mdl._bucket(m, -0.38, -0.3)
    mdl._bucket(m, 0.55, -0.48, rot=0.6)
    mdl._saddle_rack(m, 0.62, -0.82, rot=0.25)
    for k, (w, d) in enumerate(((0.22, 0.26), (0.22, 0.17), (0.22, 0.08))):
        box((w, d, 0.07), (-0.45, -1.3 + d / 2, 0.035 + 0.07 * k), m["granite"])  # mounting block
    mdl._cart(m, 1.02, -1.05, rot=math.radians(205), load="hay", seed=42)
    for (x, y, z, r) in ((1.22, -0.3, 0.0, 0.2), (1.22, -0.5, 0.0, -0.1), (1.22, -0.4, 0.14, 0.05), (1.0, -0.38, 0.0, 1.5)):
        mdl._hay_bale(m, x, y, z, rot=math.pi / 2 + r)
    mdl._hay_pile(m, 0.25, -1.2, r=0.16, seed=41)
    ind.gas_lamp(m, -1.28, -0.08, h=0.66)


def _clerestory(m, x0, x1, y, z, w=0.26, h=0.17):
    """A raised louvred ventilator along a ridge from x0 to x1, under its
    own slate roof."""
    cx = (x0 + x1) / 2
    box((x1 - x0, w - 0.05, h), (cx, y, z + h / 2), tint(m["frame"], 0.4))
    mb = MeshBuilder("clerestory")
    n = max(2, int((h - 0.04) / 0.03))
    for k in range(n):
        zz = z + 0.03 + (h - 0.05) * (k + 0.5) / n
        for s in (-1, 1):
            mb.box((cx, y + s * (w / 2 - 0.02), zz), (x1 - x0 - 0.02, 0.026, 0.007), m["frame"], rot=(s * 0.7, 0, 0))
    posts = max(2, int((x1 - x0) / 0.22) + 1)
    for k in range(posts):
        x = x0 + (x1 - x0) * k / (posts - 1)
        for s in (-1, 1):
            mb.box((x, y + s * (w / 2 - 0.015), z + h / 2), (0.025, 0.03, h), m["frame"])
    mb.finish()
    box((x1 - x0 + 0.03, w, 0.03), (cx, y, z + 0.015), m["frame"])
    box((0.025, w - 0.04, h), (x0, y, z + h / 2), m["frame"])
    tiled_gable(x1 - x0, w, 0.1, (cx, y, z + h), m["slate"], style="slate", overhang=0.05, thickness=0.03, end_mat=m["frame"], seed=55)


def _brick_chimney(m, x, y, z1, w=0.3, seed=0):
    """A tall square brick chimney on a stone plinth: stone bands, a
    corbelled cap and sooted brick toward the top."""
    pw, pz = w + 0.12, 0.36
    box((pw, pw, pz), (x, y, pz / 2), tint(m["dressing"], 0.8))
    for side, plane, a, b in (("-y", y - pw / 2, x - pw / 2, x + pw / 2), ("-x", x - pw / 2, y - pw / 2, y + pw / 2)):
        masonry(Wall(side, plane), a, b, 0.0, pz, m["dressing"], block=(0.2, 0.09), proud=0.02, seed=seed, shade=0.06)
    box((pw + 0.03, pw + 0.03, 0.05), (x, y, pz + 0.01), m["dressing"])
    box((w, w, z1 - pz), (x, y, (z1 + pz) / 2), tint(m["brick"], 0.72))
    sooty = tint(m["brick"], 0.42)
    for k, (side, plane, a, b) in enumerate((("-y", y - w / 2, x - w / 2, x + w / 2), ("-x", x - w / 2, y - w / 2, y + w / 2), ("+y", y + w / 2, x - w / 2, x + w / 2), ("+x", x + w / 2, y - w / 2, y + w / 2))):
        wall = Wall(side, plane)
        ind.brickwork(m, wall, a, b, pz + 0.04, z1 - 0.42, seed=seed + k)
        masonry(wall, a, b, z1 - 0.42, z1 - 0.1, sooty, block=(0.13, 0.055), proud=0.008, gap=0.011, seed=seed + 5 + k, shade=0.15, rough=0.08)
    for z in (1.35, z1 - 0.46):
        box((w + 0.035, w + 0.035, 0.045), (x, y, z), m["dressing"])
    box((w + 0.07, w + 0.07, 0.05), (x, y, z1 - 0.075), sooty)
    box((w + 0.11, w + 0.11, 0.06), (x, y, z1 - 0.025), tint(m["dressing"], 0.55))
    box((w - 0.08, w - 0.08, 0.02), (x, y, z1 + 0.0), tint(m["soot"], 0.3), bevel=False)


def siege_factory():
    """An arsenal and gun foundry: a brick casting hall under slate with a
    louvred clerestory along its ridge, tall round-headed iron windows and
    a big doorway glowing from the furnace within; a tall square chimney;
    an open gun shed on cast-iron columns, with barrels on trestles and
    spare wheels. In the yard a field gun on its team carriage, round shot
    piled in pyramids, powder barrels, cast barrels on skids and coal."""
    m = _mats()
    mdl.dirt_patch(1.5, 1.5, seed=51, mat=m["cinders"])
    x0, x1, y0, y1 = -1.42, 0.44, 0.3, 1.36
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    H = 1.0
    du, dw, dh = -0.49, 0.42, 0.76
    ww, wh, wz = 0.26, 0.5, 0.24
    fwins = (-1.11, 0.13)
    lwins = (y0 + 0.27, y1 - 0.27)
    walls = _brick_block(
        m, x0, x1, y0, y1, 0.0, H, plinth=0.12, seed=51,
        holes={
            "-y": [(u - ww / 2 - 0.07, u + ww / 2 + 0.07, wz - 0.05, wz + wh + 0.1) for u in fwins] + [(du - dw / 2 - 0.08, du + dw / 2 + 0.08, 0.0, dh + 0.12)],
            "-x": [(u - 0.11 - 0.07, u + 0.11 + 0.07, wz - 0.05, wz + 0.46 + 0.1) for u in lwins],
        },
    )
    front, left = walls["-y"], walls["-x"]
    for u in (-0.8, -0.18):
        front.box(u, (0.12 + H - 0.09) / 2, 0.1, H - 0.21, 0.035, m["brick"])  # pilasters
        front.box(u, H - 0.13, 0.13, 0.05, 0.05, m["dressing"])
    quoins(x0, y0, 0.12, H - 0.09, m["dressing"], long=0.13, short=0.08, course=0.105, seed=52)
    quoins(x1, y0, 0.12, H - 0.09, m["dressing"], dx=-1, long=0.13, short=0.08, course=0.105, seed=53)
    quoins(x0, y1, 0.12, H - 0.09, m["dressing"], dy=-1, long=0.13, short=0.08, course=0.105, seed=54)
    for k, u in enumerate(fwins):
        _iron_window(m, front, u, wz, ww, wh, lit=k == 1)
    for k, u in enumerate(lwins):
        _iron_window(m, left, u, wz, 0.22, 0.46, lit=k == 0)
    # The doorway: the furnace glowing deep inside, the leaves swung open.
    rect = _big_door(m, front, du, dw, dh)
    glow, hot = mdl._glow()
    front.box(du, 0.12, 0.2, 0.2, 0.006, glow, out=0.004, bevel=False)
    mdl._arch(front, du, 0.22, 0.002, 0.1, 0.006, glow, out=0.004)
    front.box(du, 0.1, 0.11, 0.1, 0.006, hot, out=0.006, bevel=False)
    box((dw + 0.1, 0.2, 0.025), (du, y0 - 0.1, 0.012), m["granite"])
    # A stone tablet over the door with the team roundel.
    front.box(du, dh + 0.14, 0.3, 0.12, 0.03, m["dressing"])
    rot = mdl._disc_rot(front)
    cylinder(0.04, 0.012, front.pt(du, dh + 0.14, 0.034), m["team"], verts=16, rot=rot)

    # Roof, clerestory, the gable's round window and the flag.
    tiled_gable(x1 - x0, y1 - y0, 0.5, (cx, cy, H), m["slate"], style="slate", overhang=0.1, end_mat=tint(m["brick"], 0.72), trim=m["team"], seed=51)
    _clerestory(m, x0 + 0.32, x1 - 0.32, cy, H + 0.42)
    gable = Wall("-x", x0)
    ind.brickwork(m, gable, cy - 0.32, cy + 0.32, H, H + 0.16, seed=56)
    _oculus(m, gable, cy, H + 0.2, r=0.08)
    _flagstaff(m, x0 + 0.06, cy, z0=H + 0.43, h=0.6, w=0.36, fh=0.22, base=False)

    # The chimney behind, its flue running from the hall.
    chx, chy = 0.8, 1.06
    _brick_chimney(m, chx, chy, 2.5, seed=57)
    box((0.22, 0.2, 0.3), (x1 + 0.1, chy, 0.15), tint(m["brick"], 0.75))
    box((0.24, 0.24, 0.04), (x1 + 0.1, chy, 0.31), m["dressing"])

    # The gun shed: open to the front on cast-iron columns.
    sx0, sx1, sy0, sy1 = 0.6, 1.45, -0.1, 0.72
    box((sx1 - sx0, 0.08, 0.7), ((sx0 + sx1) / 2, sy1 - 0.04, 0.35), tint(m["brick"], 0.72))
    ind.brickwork(m, Wall("-y", sy1 - 0.08), sx0, sx1 - 0.08, 0.0, 0.66, seed=58)
    box((0.08, sy1 - sy0, 0.7), (sx1 - 0.04, (sy0 + sy1) / 2, 0.35), tint(m["brick"], 0.72))
    ind.brickwork(m, Wall("-x", sx1 - 0.08), sy0, sy1 - 0.08, 0.0, 0.66, seed=59)
    for x, y in ((sx0 + 0.03, sy0 + 0.03), ((sx0 + sx1) / 2, sy0 + 0.03), (sx0 + 0.03, sy1 - 0.06)):
        cylinder(0.04, 0.05, (x, y, 0.025), m["cast_iron"], verts=10)
        cylinder(0.022, 0.62, (x, y, 0.33), m["cast_iron"], verts=10)
        cylinder(0.04, 0.04, (x, y, 0.64), m["cast_iron"], verts=10, radius_top=0.024)
    box((sx1 - sx0, 0.06, 0.06), ((sx0 + sx1) / 2, sy0 + 0.03, 0.68), m["cast_iron"])
    box((0.06, sy1 - sy0, 0.06), (sx0 + 0.03, (sy0 + sy1) / 2, 0.68), m["cast_iron"])
    tiled_lean_to(sx1 - sx0, sy1 - sy0 + 0.04, 0.17, ((sx0 + sx1) / 2, sy1 + 0.02, 0.88), m["slate"], style="slate", overhang=0.06, trim=m["team"], seed=58)
    for x in (0.82, 1.22):
        for y in (0.12, 0.42):
            box((0.05, 0.05, 0.16), (x, y, 0.08), m["timber"])
        box((0.06, 0.4, 0.04), (x, 0.27, 0.18), m["timber"])
    for y in (0.18, 0.36):
        _gun_tube(m, 1.0, y, 0.245, 0.0, length=0.6, r=0.045)
    wheels = mdl._root(0.0, sy1 - 0.12, 0.0, 0.0)
    wheels.rotation_euler = (-0.14, 0, 0)
    for k, x in enumerate((0.78, 0.92, 1.3)):
        siege._wheel(m, wheels, (x, -0.02 * k, 0.17), 0.17, 0.04, spokes=12)

    # The yard.
    _field_gun(m, -0.32, -0.62, rot=math.radians(205), s=1.15)
    _shot_pile(m, 0.5, -1.05, base=4, r=0.045)
    _shot_pile(m, 0.98, -0.82, base=3, r=0.045)
    _shot_pile(m, 0.12, -1.28, base=3, r=0.035)
    for x, y, r in ((-1.22, -1.22, 0.0), (-1.05, -1.3, 0.4), (-1.24, -1.02, 0.8)):
        mdl._barrel(m, x, y, r=0.075, h=0.2, rot=r)
    mdl._barrel(m, -0.98, -1.06, r=0.07, h=0.19, lying=True, rot=0.5)
    for x in (-1.3, -0.82):
        box((0.06, 0.46, 0.05), (x, -0.08, 0.025), m["timber"])
    for k, y in enumerate((-0.24, -0.08, 0.08)):
        _gun_tube(m, -1.08, y, 0.095, math.pi if k == 1 else 0.0, length=0.58, r=0.045)
    coal = sphere(0.2, (0.3, 0.06, 0.02), m["coal"], scale=(1.1, 0.8, 0.5), subdiv=3)
    mdl.lumpy(coal, strength=0.04, size=0.06, seed=51)
    mdl._lean_tool(m, front, 0.32, "shovel", out=0.02, h=0.42)
    mdl._crate(m, 1.25, -1.2, s=0.16, rot=0.3)
    mdl._crate(m, 1.3, -1.02, s=0.14, rot=-0.2)


def _star_trace(c=1.12, a=0.5, f=0.35, s=1.82):
    """The outline of a four-bastioned fort, counter-clockwise from above:
    on each side a curtain (|x| < a at distance c), flanks out to c + f,
    and faces running to the salients on the diagonals at (+-s, +-s)."""
    side = [(-a, -c - f), (-a, -c), (a, -c), (a, -c - f), (s, -s)]
    poly = []
    for k in range(4):
        ca, sa = (1, 0, -1, 0)[k], (0, 1, 0, -1)[k]
        poly += [(x * ca - y * sa, x * sa + y * ca) for x, y in side]
    return poly


def _offset(poly, d):
    """A counter-clockwise polygon moved inward by d (outward if d < 0),
    its corners mitred."""
    n = len(poly)
    lines = []
    for i in range(n):
        (ax, ay), (bx, by) = poly[i], poly[(i + 1) % n]
        ln = math.hypot(bx - ax, by - ay)
        tx, ty = (bx - ax) / ln, (by - ay) / ln
        lines.append(((ax - ty * d, ay + tx * d), (tx, ty)))
    out = []
    for i in range(n):
        (p, t), (q, u) = lines[i - 1], lines[i]
        den = t[0] * u[1] - t[1] * u[0]
        if abs(den) < 1e-9:
            out.append(q)
            continue
        k = ((q[0] - p[0]) * u[1] - (q[1] - p[1]) * u[0]) / den
        out.append((p[0] + k * t[0], p[1] + k * t[1]))
    return out


def _lerp2(p, q, t):
    return (p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t)


def castle():
    """A small star fort: four arrowhead bastions whose battered brick
    scarps rise to a stone cordon under a grassed earth parapet, a gun at
    an embrasure in each bastion face, a rusticated stone gatehouse with
    team doors and the flag on a tall staff, and inside on the gravelled
    terreplein a two-storey brick barrack keep under slate, a turfed powder
    magazine, shot and lamps."""
    m = _mats()
    mdl.dirt_patch(2.0, 2.0, seed=61, mat=m["gravel"])
    H, bat = 0.48, 0.06
    poly = _star_trace()
    n = len(poly)
    foot = _offset(poly, -bat)
    rng = random.Random(61)

    # The scarp: a battered core faced in brick, stone quoins at its
    # salients and shoulders, a stone cordon along its top.
    mb = MeshBuilder("scarp")
    mb.loft([[(x, y, 0.0) for x, y in foot], [(x, y, H) for x, y in poly]], tint(m["brick"], 0.7))
    mb.finish()
    tilt = math.atan2(bat, H)
    for i in range(n):
        (ax, ay), (bx, by) = foot[i], foot[(i + 1) % n]
        face = empty("scarp_face", (ax, ay, 0.0))
        face.rotation_euler = (-tilt, 0.0, math.atan2(by - ay, bx - ax))
        obj = masonry(Wall("-y", 0.0), 0.0, math.hypot(bx - ax, by - ay), 0.0, math.hypot(bat, H) - 0.02, m["brick"], block=(0.13, 0.055), proud=0.008, gap=0.011, seed=61 + i, shade=0.12, rough=0.08)
        obj.parent = face
    qb = MeshBuilder("salients")
    shades = variants(m["dressing"], 0.06)
    rows = 5
    course = (H - 0.05) / rows
    for i in range(n):
        if i % 5 not in (0, 3, 4):
            continue
        p, q = foot[i], poly[i]
        prev, nxt = poly[i - 1], poly[(i + 1) % n]
        dirs = []
        for (ax, ay), (bx, by), sgn in ((q, nxt, 1.0), (prev, q, -1.0)):
            ln = math.hypot(bx - ax, by - ay)
            dirs.append(((bx - ax) / ln, (by - ay) / ln, sgn))
        for k in range(rows):
            z0, z1 = k * course + 0.006, (k + 1) * course - 0.006
            zc = (z0 + z1) / 2
            cx, cy = _lerp2(p, q, zc / H)
            for j, (tx, ty, sgn) in enumerate(dirs):
                ln = 0.15 if (k + j) % 2 == 0 else 0.09
                c = (cx + sgn * tx * ln / 2 + ty * 0.006, cy + sgn * ty * ln / 2 - tx * 0.006, zc)
                qb.box(c, (ln, 0.042, z1 - z0), rng.choice(shades), rot=(0, 0, math.atan2(ty, tx)))
    qb.finish()
    co, ci = _offset(poly, -0.04), _offset(poly, 0.07)
    cb = MeshBuilder("cordon")
    for i in range(n):
        j = (i + 1) % n
        bot = [(*co[i], H - 0.06), (*co[j], H - 0.06), (*ci[j], H - 0.06), (*ci[i], H - 0.06)]
        cb.hexa(bot + [(x, y, H + 0.004) for x, y, _ in bot], m["dressing"])
    cb.finish()
    tp = _offset(poly, 0.02)
    tb = MeshBuilder("terreplein")
    tb.loft([[(x, y, H - 0.01) for x, y in tp], [(x, y, H + 0.012) for x, y in tp]], tint(m["gravel"], 1.06))
    tb.finish()

    # The parapet: grassed earth, an embrasure in each bastion face with a
    # gun behind it.
    prof = [(0.012, 0.0), (0.06, 0.2), (0.19, 0.235), (0.34, 0.0)]
    rings = [_offset(poly, o) for o, _ in prof]
    emb = {}
    for k in range(4):
        emb[5 * k + 3] = 0.32
        emb[5 * k + 4] = 0.68
    pb = MeshBuilder("parapet")
    turf = m["turf"]

    def section(i, taus):
        j = (i + 1) % n
        return [(*_lerp2(rings[k][i], rings[k][j], taus[k]), H + 0.012 + prof[k][1]) for k in range(4)]

    guns = []
    for i in range(n):
        if i in emb:
            j = (i + 1) % n
            ln = math.hypot(poly[j][0] - poly[i][0], poly[j][1] - poly[i][1])
            tc = emb[i]
            hw = (0.13, 0.12, 0.065, 0.06)
            pb.loft([section(i, [0.0] * 4), section(i, [tc - h / ln for h in hw])], turf)
            pb.loft([section(i, [tc + h / ln for h in hw]), section(i, [1.0] * 4)], turf)
            outer = _lerp2(rings[0][i], rings[0][j], tc)
            inner = _lerp2(rings[3][i], rings[3][j], tc)
            d = (outer[0] - inner[0], outer[1] - inner[1])
            dl = math.hypot(*d)
            d = (d[0] / dl, d[1] / dl)
            guns.append(((inner[0] - d[0] * 0.15, inner[1] - d[1] * 0.15), math.atan2(d[1], d[0]), d))
        else:
            pb.loft([section(i, [0.0] * 4), section(i, [1.0] * 4)], turf)
    pb.finish()
    tz = H + 0.012
    for k, ((gx, gy), ang, d) in enumerate(guns):
        _fortress_gun(m, gx, gy, tz, ang)
        if k % 2 == 0:
            sx, sy = gx - d[1] * 0.2 - d[0] * 0.06, gy + d[0] * 0.2 - d[1] * 0.06
            _lifted(tz, lambda sx=sx, sy=sy: _shot_pile(m, sx, sy, base=3, r=0.026))

    # The gatehouse, in the -Y curtain: rusticated stone, the team doors
    # under a voussoired arch, an entablature, an attic with the team crest,
    # and the flagstaff over it.
    gx0, gx1, gy0, gy1, gz = -0.3, 0.3, -1.24, -0.76, 0.86
    box((gx1 - gx0, gy1 - gy0, gz), (0.0, (gy0 + gy1) / 2, gz / 2), tint(m["dressing"], 0.78))
    gfront, gleft = Wall("-y", gy0), Wall("-x", gx0)
    gw, gh = 0.26, 0.46
    masonry(gfront, gx0, gx1, 0.0, 0.7, m["dressing"], block=(0.19, 0.078), proud=0.03, holes=((-gw / 2 - 0.13, gw / 2 + 0.13, 0.0, gh + 0.15),), seed=71, shade=0.07)
    masonry(gleft, gy0, gy1, 0.0, 0.7, m["dressing"], block=(0.19, 0.078), proud=0.03, seed=72, shade=0.07)
    mdl._door(dict(m, door=m["team"]), gfront, 0.0, w=gw, h=gh, z0=0.0, frame="dressing", planks=4, arch=True, step=None)
    mdl._arch(gfront, 0.0, gh - gw / 2, gw / 2 + 0.05, gw / 2 + 0.13, 0.05, m["granite"])
    gfront.box(0.0, gh + 0.11, 0.08, 0.13, 0.065, m["dressing"])
    for s in (-1, 1):
        gfront.box(s * (gw / 2 + 0.09), (gh - gw / 2) / 2, 0.08, gh - gw / 2, 0.05, m["granite"])
    gfront.box(0.0, 0.73, gx1 - gx0 + 0.04, 0.06, 0.06, m["dressing"])
    gfront.box(0.0, 0.785, gx1 - gx0 + 0.08, 0.05, 0.1, m["dressing"])
    gleft.box((gy0 + gy1) / 2, 0.73, gy1 - gy0 + 0.04, 0.06, 0.06, m["dressing"])
    gleft.box((gy0 + gy1) / 2, 0.785, gy1 - gy0 + 0.08, 0.05, 0.1, m["dressing"])
    box((0.26, 0.08, 0.16), (0.0, gy0 + 0.03, gz + 0.06), m["dressing"])  # the attic panel
    box((0.3, 0.1, 0.03), (0.0, gy0 + 0.03, gz + 0.15), m["dressing"])
    rot = mdl._disc_rot(gfront)
    cylinder(0.05, 0.012, (0.0, gy0 - 0.016, gz + 0.06), m["team"], verts=16, rot=rot)
    ring(0.052, 0.008, (0.0, gy0 - 0.02, gz + 0.06), m["gold"], rot=rot, segments=16)
    box((gx1 - gx0 - 0.04, gy1 - gy0 - 0.04, 0.02), (0.0, (gy0 + gy1) / 2, gz + 0.01), m["slate"])
    _flagstaff(m, 0.0, -0.98, z0=gz, h=1.45, w=0.5, fh=0.31)
    box((0.36, 0.8, 0.012), (0.0, -1.64, 0.006), m["granite"], bevel=False)  # the approach
    for x in (-0.38, 0.38):
        ind.gas_lamp(m, x, -1.36, h=0.62)

    # The keep: a brick barrack block of two storeys on the terreplein.
    kx0, kx1, ky0, ky1 = -0.32, 0.64, -0.14, 0.64
    kz0, kz1 = tz, tz + 1.4
    rows = ((0.27, 0.26), (0.71, 0.24), (1.12, 0.22))
    fwin = [(u, kz0 + z, h) for u in (-0.1, 0.44) for z, h in rows[:1]] + [(u, kz0 + z, h) for u in (-0.1, 0.17, 0.44) for z, h in rows[1:]]
    lwin = [(u, kz0 + z, h) for u in (0.08, 0.42) for z, h in rows]
    kdoor = 0.17
    kw = _brick_block(
        m, kx0, kx1, ky0, ky1, kz0, kz1, plinth=0.08, string=kz0 + 0.5, seed=81,
        holes={
            "-y": [_window_hole(u, z - kz0, 0.13, h) for u, z, h in fwin] + [(kdoor - 0.13, kdoor + 0.13, 0.0, 0.46)],
            "-x": [_window_hole(u, z - kz0, 0.13, h) for u, z, h in lwin],
        },
    )
    for side, (a, b) in (("-y", (kx0, kx1)), ("-x", (ky0, ky1))):
        kw[side].box((a + b) / 2, kz0 + 0.93, b - a + 0.02, 0.04, 0.045, m["dressing"])
    for k, (u, z, h) in enumerate(fwin):
        ind.sash(m, kw["-y"], u, z, w=0.12, h=h, lit=k in (3, 6), keystone=False)
    for k, (u, z, h) in enumerate(lwin):
        ind.sash(m, kw["-x"], u, z, w=0.12, h=h, lit=k == 1, keystone=False)
    mdl._door(dict(m, door=m["team"]), kw["-y"], kdoor, w=0.18, h=0.36, z0=kz0 + 0.08, frame="dressing", planks=3, arch=True, step=None)
    for k, (w, dd) in enumerate(((0.36, 0.16), (0.28, 0.08))):
        box((w, dd, 0.04), (kdoor, ky0 - dd / 2, kz0 + 0.02 + 0.04 * k), m["dressing"])
    kcx, kcy = (kx0 + kx1) / 2, (ky0 + ky1) / 2
    tiled_hip(kx1 - kx0, ky1 - ky0, 0.42, (kcx, kcy, kz1), m["slate"], style="slate", overhang=0.08, ridge=0.36, trim=m["team"], seed=81)
    ind.stack(m, kx0 + 0.16, ky1 - 0.2, kz1 + 0.1, kz1 + 0.6, w=0.18, seed=83)
    ind.stack(m, kx1 - 0.16, ky1 - 0.2, kz1 + 0.1, kz1 + 0.6, w=0.18, seed=84)
    _louvre_lantern(m, kcx, kcy, kz1 + 0.36, w=0.18, h=0.16, roof_h=0.13)
    box((0.22, 0.22, 0.14), (kcx, kcy, kz1 + 0.31), m["slate"])
    _lifted(tz, lambda: ind.gas_lamp(m, kdoor + 0.26, ky0 - 0.12, h=0.55))

    # The powder magazine: stone, under a vault of turf, an iron door and a
    # lightning rod.
    mx, my, mw, md = -0.62, 0.36, 0.3, 0.5
    box((mw, md, 0.24), (mx, my, tz + 0.12), tint(m["dressing"], 0.8))
    for wall, a, b, seed in ((Wall("-y", my - md / 2), mx - mw / 2, mx + mw / 2, 91), (Wall("-x", mx - mw / 2), my - md / 2, my + md / 2, 92)):
        masonry(wall, a, b, tz, tz + 0.24, m["dressing"], block=(0.12, 0.06), proud=0.015, seed=seed, shade=0.07)
    cylinder(mw / 2 + 0.03, md + 0.04, (mx, my, tz + 0.24), turf, verts=20, rot=(math.pi / 2, 0, 0))
    mfront = Wall("-y", my - md / 2)
    mfront.box(mx, tz + 0.1, 0.1, 0.17, 0.02, m["cast_iron"], out=0.005)
    mdl._arch(mfront, mx, tz + 0.24, 0.002, mw / 2 + 0.03, 0.03, m["dressing"], out=0.0)
    cylinder(0.005, 0.32, (mx + 0.06, my + 0.1, tz + 0.5), m["cast_iron"], verts=5)

    # About the terreplein: a cart by the magazine, barrels and shot.
    _lifted(tz, lambda: mdl._cart(m, -0.6, -0.15, rot=math.radians(100), load="sacks", seed=61))
    for x, y in ((-0.36, 0.62), (-0.24, 0.7)):
        _lifted(tz, lambda x=x, y=y: mdl._barrel(m, x, y, r=0.06, h=0.16))
    _lifted(tz, lambda: _shot_pile(m, 0.5, -0.36, base=3, r=0.03))
    _lifted(tz, lambda: ind.gas_lamp(m, -0.4, -0.55, h=0.55))

    # Before the walls: barrels and a crate by the gate.
    mdl._barrel(m, 0.5 + 0.2, -1.62, r=0.065, h=0.17)
    mdl._barrel(m, 0.58 + 0.2, -1.74, r=0.06, h=0.16)
    mdl._crate(m, -0.62, -1.72, s=0.14, rot=0.3)


# The dockyard ------------------------------------------------------------------


def _iron_bollard(m, x, y, z=0.0):
    """A cast-iron bollard: a waisted post with a domed head."""
    ci = m["cast_iron"]
    cylinder(0.048, 0.02, (x, y, z + 0.01), ci, verts=12)
    cylinder(0.034, 0.1, (x, y, z + 0.07), ci, verts=12, radius_top=0.028)
    sphere(0.04, (x, y, z + 0.12), ci, scale=(1, 1, 0.6))
    ring(0.033, 0.006, (x, y, z + 0.05), ci, segments=12)


def _steam_crane(m, x, y, rot=0.0, reach=0.95, tip_z=1.2, hang=0.72):
    """A steam crane on the quay, its jib toward local +X: a turntable on a
    granite base, a deck with a vertical boiler and chimney, a winding drum,
    a counterweight, a cab roof in the team colour on four posts, a lattice
    jib held by tie rods from an A-frame, and a steel plate on its hook."""
    root = mdl._root(x, y, 0.0, rot)
    ci, iron = m["cast_iron"], m["gun"]
    cylinder(0.27, 0.06, (0, 0, 0.03), m["granite"], verts=20, parent=root)
    cylinder(0.2, 0.04, (0, 0, 0.08), ci, verts=20, parent=root)
    box((0.52, 0.34, 0.04), (-0.06, 0, 0.12), ci, parent=root)
    # Boiler and chimney at the back, the counterweight behind them.
    bx = -0.2
    cylinder(0.085, 0.38, (bx, 0, 0.33), iron, verts=16, parent=root)
    for z in (0.2, 0.44):
        ring(0.087, 0.008, (bx, 0, z), m["brass"], parent=root, segments=16)
    sphere(0.085, (bx, 0, 0.52), iron, scale=(1, 1, 0.45), parent=root)
    cylinder(0.028, 0.5, (bx, 0, 0.78), ci, verts=10, radius_top=0.032, parent=root)
    ring(0.036, 0.01, (bx, 0, 1.03), ci, parent=root, segments=10)
    sphere(0.012, (bx + 0.06, 0, 0.56), m["brass"], subdiv=1, parent=root)  # the whistle
    box((0.1, 0.3, 0.2), (-0.36, 0, 0.24), ci, parent=root)
    # The engine and its drum, rope wound on it.
    for s in (-1, 1):
        box((0.22, 0.02, 0.16), (0.03, s * 0.12, 0.22), ci, parent=root)
        cylinder(0.03, 0.12, (0.0, s * 0.1, 0.18), iron, verts=10, rot=(0, math.pi / 2, 0), parent=root)
    cylinder(0.065, 0.2, (0.05, 0, 0.24), iron, verts=16, rot=(math.pi / 2, 0, 0), parent=root)
    cylinder(0.07, 0.14, (0.05, 0, 0.24), m["rope"], verts=16, rot=(math.pi / 2, 0, 0), parent=root)
    # The cab: posts and a team roof.
    for px in (-0.29, 0.16):
        for py in (-0.15, 0.15):
            box((0.025, 0.025, 0.5), (px, py, 0.39), m["timber"], parent=root)
    box((0.56, 0.4, 0.025), (-0.06, 0, 0.65), m["team"], parent=root)
    box((0.58, 0.02, 0.05), (-0.06, -0.2, 0.63), m["team"], parent=root)
    box((0.58, 0.02, 0.05), (-0.06, 0.2, 0.63), m["team"], parent=root)
    # The A-frame, the jib and its ties.
    apex = Vector((0.0, 0.0, 0.9))
    mb = MeshBuilder("crane_frame")
    for s in (-1, 1):
        mb.tube([(-0.02, s * 0.13, 0.14), apex], 0.014, ci, sides=6)
    foot = Vector((0.18, 0.0, 0.18))
    tip = Vector((reach, 0.0, tip_z))
    d = (tip - foot).normalized()
    ln = (tip - foot).length
    up = Vector((-d.z, 0.0, d.x))
    side = Vector((0.0, 1.0, 0.0))

    def chord(sy, sz, t):
        w = 0.07 + (0.025 - 0.07) * t
        h = 0.05 + (0.02 - 0.05) * t
        return foot + d * ln * t + side * sy * w + up * sz * h

    for sy in (-1, 1):
        for sz in (-1, 1):
            mb.tube([chord(sy, sz, 0.0), chord(sy, sz, 1.0)], 0.009, ci, sides=5)
    lace = 10
    for k in range(lace):
        t0, t1 = k / lace, (k + 1) / lace
        a, b = (1, -1) if k % 2 == 0 else (-1, 1)
        for sy in (-1, 1):
            mb.tube([chord(sy, a, t0), chord(sy, b, t1)], 0.005, ci, sides=4)
        mb.tube([chord(-1, 1, t1), chord(1, 1, t1)], 0.004, ci, sides=4)
    for s in (-1, 1):
        mb.tube([apex, tip + side * s * 0.02], 0.006, ci, sides=4)
    mb.tube([chord(-1, -1, 0.0), chord(1, -1, 0.0)], 0.02, ci, sides=8)  # the jib's foot pin
    mb.finish(parent=root)
    cylinder(0.035, 0.03, tuple(tip), ci, verts=12, rot=(math.pi / 2, 0, 0), parent=root)
    mdl.stretch(mdl.rod(0.004, m["rope"], parent=root), (0.05, 0, 0.3), tuple(tip))
    hook = Vector((reach, 0.0, hang))
    mdl.stretch(mdl.rod(0.004, m["rope"], parent=root), tuple(tip), tuple(hook))
    box((0.03, 0.03, 0.05), (reach, 0, hang - 0.02), m["iron"], parent=root)
    for s in (-1, 1):
        mdl.stretch(mdl.rod(0.003, m["iron"], parent=root), (reach, 0, hang - 0.04), (reach + s * 0.14, 0, hang - 0.17))
    box((0.34, 0.016, 0.22), (reach, 0, hang - 0.28), m["plate"], parent=root)
    return root


def _plates(m, x, y, n=6, w=0.62, d=0.3, rot=0.0, seed=0):
    """Ship's plates stacked flat on timber bearers."""
    rng = random.Random(seed)
    root = mdl._root(x, y, 0.0, rot)
    shades = variants(m["plate"], 0.1) + [m["red_lead"]]
    for dx in (-w * 0.35, w * 0.35):
        box((0.06, d + 0.06, 0.05), (dx, 0, 0.025), m["timber"], parent=root)
    for k in range(n):
        box((w + rng.uniform(-0.03, 0.03), d + rng.uniform(-0.02, 0.0), 0.016), (rng.uniform(-0.015, 0.015), rng.uniform(-0.01, 0.01), 0.058 + k * 0.019), rng.choice(shades), rot=(0, 0, rng.uniform(-0.04, 0.04)), parent=root, bevel=False)
    return root


def _angle_iron(m, x, y, n=5, length=0.7, rot=0.0):
    """A bundle of angle-iron bars on two blocks."""
    root = mdl._root(x, y, 0.0, rot)
    for dx in (-length * 0.3, length * 0.3):
        box((0.05, 0.2, 0.04), (dx, 0, 0.02), m["timber"], parent=root)
    for k in range(n):
        yy = (k - (n - 1) / 2) * 0.034
        z = 0.045 + (0.022 if k % 2 else 0.0)
        box((length, 0.028, 0.004), (0, yy, z), m["red_lead"], parent=root, bevel=False)
        box((length, 0.004, 0.028), (0, yy - 0.012, z + 0.012), m["red_lead"], parent=root, bevel=False)
    return root


def _rivet_forge(m, x, y):
    """A riveter's portable forge: a pan of glowing coals on three legs,
    a hand-cranked blower and tongs."""
    glow, hot = mdl._glow()
    for a in (0.5, 2.6, 4.7):
        box((0.02, 0.02, 0.32), (x + 0.08 * math.cos(a), y + 0.08 * math.sin(a), 0.15), m["cast_iron"], rot=(0.2 * math.sin(a), -0.2 * math.cos(a), 0))
    cylinder(0.12, 0.05, (x, y, 0.32), m["cast_iron"], verts=16)
    sphere(0.08, (x, y, 0.34), glow, scale=(1.3, 1.3, 0.3), subdiv=1)
    sphere(0.035, (x, y, 0.36), hot, subdiv=1)
    cylinder(0.06, 0.04, (x - 0.1, y - 0.12, 0.26), m["cast_iron"], verts=12, rot=(math.pi / 2, 0, 0))
    box((0.012, 0.012, 0.1), (x - 0.1, y - 0.15, 0.22), m["cast_iron"], bevel=False)
    cylinder(0.005, 0.26, (x + 0.08, y + 0.02, 0.36), m["iron"], verts=4, rot=(0, math.radians(70), 0.4))


def _scotch_boiler(m, x, y, rot=0.0, r=0.15, length=0.4):
    """A ship's boiler waiting to go aboard: a riveted drum on timber chocks,
    furnace doors in its front (local -X)."""
    root = mdl._root(x, y, 0.0, rot)
    z = r + 0.06
    for dx in (-length * 0.3, length * 0.3):
        box((0.08, r * 1.7, 0.08), (dx, 0, 0.04), m["timber"], parent=root)
    cylinder(r, length, (0, 0, z), m["gun"], verts=24, rot=(0, math.pi / 2, 0), parent=root)
    for dx in (-length / 2 + 0.02, -length / 6, length / 6, length / 2 - 0.02):
        ring(r + 0.002, 0.008, (dx, 0, z), m["cast_iron"], rot=(0, math.pi / 2, 0), parent=root, segments=24)
    for dy in (-r * 0.42, r * 0.42):
        cylinder(r * 0.28, 0.02, (-length / 2 - 0.005, dy, z - r * 0.3), m["cast_iron"], verts=14, rot=(0, math.pi / 2, 0), parent=root)
    box((0.02, r * 0.9, r * 0.5), (-length / 2 - 0.005, 0, z + r * 0.42), m["cast_iron"], parent=root)
    cylinder(0.04, 0.08, (0, 0, z + r + 0.03), m["cast_iron"], verts=10, parent=root)
    return root


def _propeller(m, x, y, rot=0.0, r=0.22):
    """A bronze four-bladed screw propeller standing in a timber cradle."""
    root = mdl._root(x, y, 0.0, rot)
    z = r + 0.05
    for dy in (-0.1, 0.1):
        box((0.1, 0.05, 0.1), (0, dy, 0.05), m["timber"], parent=root)
    cylinder(0.05, 0.12, (0, 0, z), m["bronze"], verts=14, rot=(0, math.pi / 2, 0), parent=root)
    sphere(0.05, (0.06, 0, z), m["bronze"], scale=(0.8, 1, 1), parent=root)
    for k in range(4):
        blade = empty("blade", (0, 0, z), parent=root)
        blade.rotation_euler = (k * math.pi / 2 + 0.4, 0, 0)
        b = sphere(1.0, (0, 0, r * 0.55), m["bronze"], scale=(0.012, 0.075, r * 0.5), subdiv=2, parent=blade)
        b.rotation_euler = (0, 0, 0.55)
    return root


def _steam_winch(m, x, y, rot=0.0):
    """A small steam winch at the head of the slip: a vertical boiler, its
    chimney, and a drum wound with the hauling chain."""
    root = mdl._root(x, y, 0.0, rot)
    ci = m["cast_iron"]
    box((0.44, 0.3, 0.04), (-0.02, 0, 0.02), m["granite"], parent=root)
    for s in (-1, 1):
        box((0.2, 0.02, 0.2), (0.08, s * 0.1, 0.14), ci, parent=root)
    cylinder(0.06, 0.18, (0.08, 0, 0.16), m["gun"], verts=14, rot=(math.pi / 2, 0, 0), parent=root)
    cylinder(0.064, 0.12, (0.08, 0, 0.16), m["iron"], verts=14, rot=(math.pi / 2, 0, 0), parent=root)
    cylinder(0.075, 0.3, (-0.13, 0, 0.19), m["gun"], verts=14, parent=root)
    ring(0.077, 0.007, (-0.13, 0, 0.26), m["brass"], parent=root, segments=14)
    sphere(0.075, (-0.13, 0, 0.34), m["gun"], scale=(1, 1, 0.4), parent=root)
    cylinder(0.022, 0.42, (-0.13, 0, 0.56), ci, verts=8, radius_top=0.026, parent=root)
    return root


def _quay(m, x0, x1, y0, y1, z, ends=("-y", "+y"), seed=0):
    """A stretch of brick quay along the shore at x1: brick to the water
    and at its ends, a granite coping and kerb, setts on top, timber
    fenders down its face."""
    cy = (y0 + y1) / 2
    box((x1 - x0, y1 - y0, z), ((x0 + x1) / 2, cy, z / 2), tint(m["brick"], 0.72))
    ind.brickwork(m, Wall("+x", x1), y0, y1, 0.0, z - 0.025, seed=seed)
    for k, side in enumerate(ends):
        plane = y0 if side == "-y" else y1
        ind.brickwork(m, Wall(side, plane), x0, x1, 0.0, z - 0.025, seed=seed + 1 + k)
    box((0.09, y1 - y0, 0.035), (x1 - 0.03, cy, z + 0.0), m["granite"])
    box((0.07, y1 - y0, 0.03), (x0 + 0.035, cy, z - 0.003), m["granite"])
    box((x1 - x0 - 0.14, y1 - y0 - 0.02, 0.012), ((x0 + x1) / 2 - 0.01, cy, z - 0.006), m["paving"], bevel=False)
    n = max(1, int((y1 - y0) / 0.4))
    for k in range(n):
        y = y0 + (y1 - y0) * (k + 0.5) / n
        box((0.035, 0.05, z + 0.02), (x1 + 0.016, y, (z + 0.02) / 2), m["timber"])


def dockyard():
    """An iron shipyard on a brick quay, built with the water toward +X: an
    iron ship's frames in red lead on the stocks of a granite slipway that
    runs into the water, half plated, with staging along her sides; a steam
    crane swinging a plate over her; a steam winch at the head of the slip;
    a brick pier with bollards and a lamp, a steam launch with a team band on
    her funnel moored beside it; a two-storey brick office with a clock and
    the flag; and plates, angle iron, a rivet forge, a ship's boiler, a
    propeller, an anchor, crates and barrels about the yard."""
    m = _mats()
    bm = mdl.boat_mats(m)
    mdl.dirt_patch(1.5, 1.5, seed=101, mat=m["paving"])
    qz = 0.12
    sy, sw = 0.55, 0.78  # the slipway's centre line and width
    _quay(m, 1.08, 1.5, -1.5, sy - sw / 2, qz, seed=101)
    _quay(m, 1.08, 1.5, sy + sw / 2, 1.5, qz, seed=104)
    for y in (-0.62, 0.0, 1.32):
        _iron_bollard(m, 1.4, y, qz)

    # The slipway: a granite slip with kerbs, timber ways down it and on
    # into the water on piles, the hull on the stocks, staging alongside.
    x0, x1 = -0.72, 3.08
    box((1.5 - x0, sw, 0.03), ((x0 + 1.5) / 2, sy, 0.015), m["granite"])
    for s in (-1, 1):
        box((1.5 - x0, 0.05, 0.05), ((x0 + 1.5) / 2, sy + s * (sw / 2 - 0.025), 0.025), tint(m["granite"], 0.9))
    for k in range(int((x1 - 1.5) / 0.22) + 1):
        x = 1.58 + k * 0.22
        z = 0.05 - 0.02 * (x - 1.5) / (x1 - 1.5)
        box((0.07, 0.56, 0.04), (x, sy, z), tint(m["timber"], 0.85), rot=(0, 0, 0.03 * ((k % 3) - 1)))
        for dy in (-0.24, 0.24):
            mdl._pile(m, x, sy + dy, z - 0.02, r=0.032)
    slope = math.atan2(0.03, x1 - x0)
    for dy in (-0.17, 0.17):
        box((x1 - x0, 0.06, 0.05), ((x0 + x1) / 2, sy + dy, 0.065), m["wood"], rot=(0, slope, 0))
    hull = mdl.Hull(2.25, 0.66, 0.42, rise=(0.12, 0.16), rake=(0.72, 0.68), transom=0.0, x0=0.0, n=24)
    stocks = mdl._root(1.35, sy, 0.14, 0.0)
    stocks.rotation_euler = (0, slope, 0)
    iron = dict(m, timber=m["red_lead"], wood=m["plate"])
    mdl._hull_frame(iron, bm, hull, stocks, planked=0.4, frames_every=0.13, ribbands=(0.18, 0.5))
    for x in (-0.85, -0.4, 0.05, 0.5, 0.92):
        box((0.12, 0.2, 0.1), (x, 0, -0.05), m["timber"], parent=stocks)
    for x in (-0.55, 0.35):
        for sgn in (1, -1):
            shore = mdl.rod(0.018, m["wood"], parent=stocks)
            st = min(hull.stations, key=lambda s: abs(s[0] - x))
            yb, zb = hull._out(st, 0.55)
            mdl.stretch(shore, (x, sgn * (yb + 0.28), -0.12), (x, sgn * (yb + 0.01), zb))
    for s in (-1, 1):
        yy = sy + s * 0.47
        for x in (0.45, 0.95, 1.95, 2.45):
            box((0.03, 0.03, 0.74), (x, yy, 0.37), m["timber"])
        box((2.08, 0.025, 0.03), (1.45, yy, 0.62), m["wood"])
        box((2.08, 0.12, 0.022), (1.45, yy - s * 0.06, 0.36), tint(m["wood"], 1.1))
        for x in (0.45, 0.95, 1.95, 2.45):
            box((0.025, 0.14, 0.025), (x, yy - s * 0.06, 0.34), m["timber"])
    _steam_winch(m, -1.04, sy, rot=0.0)
    mdl.stretch(mdl.rod(0.008, m["iron"]), (-0.96, sy, 0.16), (0.2, sy, 0.16))

    # The steam crane on the quay, swinging a plate over the hull.
    _steam_crane(m, 1.18, -0.36, rot=math.radians(74), reach=0.95, tip_z=1.2, hang=0.98)

    # The pier, its bollards, ladder and lamp, and the launch beside it.
    px0, px1, py0, py1 = 1.5, 2.95, -1.3, -0.92
    pcy = (py0 + py1) / 2
    box((px1 - px0, py1 - py0, qz), ((px0 + px1) / 2, pcy, qz / 2), tint(m["brick"], 0.72))
    for side, plane, a, b in (("-y", py0, px0, px1), ("+y", py1, px0, px1), ("+x", px1, py0, py1)):
        ind.brickwork(m, Wall(side, plane), a, b, 0.0, qz - 0.025, seed=107 + len(side))
    for y in (py0 + 0.03, py1 - 0.03):
        box((px1 - px0, 0.08, 0.035), ((px0 + px1) / 2, y, qz), m["granite"])
    box((0.08, py1 - py0, 0.035), (px1 - 0.03, pcy, qz), m["granite"])
    box((px1 - px0, py1 - py0 - 0.14, 0.012), ((px0 + px1) / 2, pcy, qz - 0.006), m["paving"], bevel=False)
    for x in (2.0, 2.6):
        for y in (py0 + 0.07, py1 - 0.07):
            _iron_bollard(m, x, y, qz)
    for dx in (-0.06, 0.06):
        box((0.018, 0.018, qz + 0.12), (2.3 + dx, py1 + 0.012, (qz + 0.12) / 2), m["cast_iron"])
    for k in range(4):
        box((0.12, 0.012, 0.012), (2.3, py1 + 0.012, 0.03 + k * 0.05), m["cast_iron"], bevel=False)
    _lifted(qz, lambda: ind.gas_lamp(m, 2.86, pcy, h=0.6))
    _lifted(qz, lambda: mdl._rope_coil(m, 2.25, pcy - 0.04))
    _lifted(qz, lambda: mdl._crate(m, 1.75, pcy + 0.02, s=0.15, rot=0.25))
    for s in (-1, 1):
        box((0.035, 0.05, qz + 0.02), (px1 + 0.016, pcy + s * 0.12, (qz + 0.02) / 2), m["timber"])
    boat = mdl._root(2.3, -0.52, 0.0, math.radians(180))
    launch = mdl.Hull(1.15, 0.4, 0.17, rise=(0.05, 0.08), transom=0.4, rake=(0.86, 0.8), deck=(0.16, 0.24))
    launch.build(m, bm, parent=boat, rail=m["team"], ribs=(-0.2, 0.0, 0.2), foam=False)
    box((0.2, 0.2, 0.12), (0.06, 0, 0.17), m["gun"], parent=boat)
    cylinder(0.034, 0.34, (0.06, 0, 0.38), m["gun"], verts=14, parent=boat)
    cylinder(0.036, 0.07, (0.06, 0, 0.44), m["team"], verts=14, parent=boat)
    cylinder(0.036, 0.04, (0.06, 0, 0.53), m["cast_iron"], verts=14, parent=boat)
    for px in (-0.14, -0.4):
        for py in (-0.12, 0.12):
            cylinder(0.006, 0.22, (px, py, 0.27), m["brass"], verts=5, parent=boat)
    box((0.32, 0.3, 0.012), (-0.27, 0, 0.385), m["canvas"], parent=boat)
    for px in (-0.2, -0.36):
        w = launch.inner_half(px, 0.12) * 2 + 0.01
        box((0.07, w, 0.02), (px, 0, 0.12), bm["deck"], parent=boat)
    mdl.stretch(mdl.rod(0.005, m["rope"]), (2.82, -0.55, 0.2), (2.6, py1 - 0.07, qz + 0.1))
    mdl.stretch(mdl.rod(0.005, m["rope"]), (1.8, -0.5, 0.2), (2.0, py1 - 0.07, qz + 0.1))

    # The office: two storeys of brick, detailed all round, its door and a
    # clock toward the yard, the flag beside it.
    ox0, ox1, oy0, oy1 = -1.42, -0.72, -1.42, -0.68
    oz, ostr = 0.8, 0.43
    ocx, ocy = (ox0 + ox1) / 2, (oy0 + oy1) / 2
    wins = {
        "-y": [(u, z) for u in (ox0 + 0.2, ox1 - 0.2) for z in (0.25, 0.62)],
        "+y": [(u, z) for u in (ox0 + 0.2, ox1 - 0.2) for z in (0.25, 0.62)],
        "-x": [(u, z) for u in (oy0 + 0.2, oy1 - 0.2) for z in (0.25, 0.62)],
        "+x": [(u, z) for u in (oy0 + 0.17, oy1 - 0.17) for z in (0.25, 0.62)],
    }
    holes = {side: [_window_hole(u, z, 0.12, 0.22 if z < 0.5 else 0.2) for u, z in ws] for side, ws in wins.items()}
    holes["+x"].append((ocy - 0.12, ocy + 0.12, 0.0, 0.52))
    ow = _brick_block(m, ox0, ox1, oy0, oy1, 0.0, oz, faces=("-y", "+y", "-x", "+x"), holes=holes, plinth=0.08, string=ostr, seed=111)
    for side, ws in wins.items():
        for k, (u, z) in enumerate(ws):
            ind.sash(m, ow[side], u, z, w=0.12, h=0.22 if z < 0.5 else 0.2, lit=(k + len(side)) % 3 == 0)
    mdl._door(dict(m, door=m["team"]), ow["+x"], ocy, w=0.17, h=0.36, z0=0.08, frame="dressing", planks=3, arch=True, step=None)
    box((0.1, 0.32, 0.04), (ox1 + 0.05, ocy, 0.02), m["dressing"])
    box((0.05, 0.26, 0.04), (ox1 + 0.025, ocy, 0.06), m["dressing"])
    ind.clock_face(m, ow["+x"], ocy, 0.64, r=0.085)
    tiled_hip(ox1 - ox0, oy1 - oy0, 0.34, (ocx, ocy, oz), m["slate"], style="slate", overhang=0.07, ridge=0.08, trim=m["team"], seed=111)
    ind.stack(m, ocx - 0.12, ocy + 0.14, oz + 0.12, oz + 0.5, w=0.15, seed=113)
    _flagstaff(m, -0.56, -1.3, h=1.3, w=0.4, fh=0.25)
    ind.gas_lamp(m, -0.56, -0.56, h=0.62)

    # About the yard.
    _plates(m, -0.25, 1.22, n=7, rot=0.05, seed=101)
    _plates(m, 0.5, 1.24, n=5, w=0.55, rot=-0.08, seed=102)
    _angle_iron(m, -1.12, 1.22, rot=math.pi / 2 + 0.1)
    _rivet_forge(m, 1.0, 1.18)
    for k in range(3):
        for j in range(2):
            box((0.3, 0.1, 0.08), (-0.75 + (j - 0.5) * 0.1 * (k % 2) + 0.0, 1.0 + (j - 0.5) * 0.14 * (1 - k % 2), 0.04 + 0.08 * k), m["timber"], rot=(0, 0, (k % 2) * math.pi / 2))
    _scotch_boiler(m, -0.18, -0.98, rot=0.15)
    _propeller(m, 0.34, -0.28, rot=math.radians(40))
    mdl._anchor(m, -0.5, -0.28, rot=math.radians(30))
    for k in range(9):
        ring(0.03, 0.009, (-0.36 + 0.045 * k, -0.42 - 0.01 * (k % 2), 0.01), m["iron"], rot=(0, (k % 2) * math.pi / 2, 0.1), segments=10)
    mdl._crate(m, 0.62, -1.28, s=0.17, rot=0.2)
    mdl._crate(m, 0.62, -1.06, s=0.15, rot=-0.15)
    mdl._crate(m, 0.6, -1.17, s=0.14, rot=0.5, z=0.17)
    for x, y in ((0.36, -1.32), (0.4, -1.12)):
        mdl._barrel(m, x, y, r=0.07, h=0.19)
    mdl._barrel(m, 0.85, -0.82, r=0.07, h=0.19, lying=True, rot=0.3)
