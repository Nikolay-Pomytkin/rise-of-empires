"""The airfield and the anti-air gun as they first are, in the Industrial Age,
which both open in: one look for every culture. See render_all.py, "Aircraft".

- `airfield` (5x5): a brick hangar under slate, its team-painted doors slid
  open on a biplane, and a roundel on its roof to be found by from the air; a
  watch tower with a glazed lantern under a copper cap; a cinder strip with a
  white landing circle; and a paved apron before the doors, left clear: the
  game stands the squadrons that are at home there (`STANDS`).
- `anti_air_gun` (2x2): a quick-firing gun with two barrels on a team-painted
  mount, in a round brick emplacement with a grassed parapet, as the corners
  of the era's castle have.

They are built on the lot of the late quarters (`quarter_late.Lot`), in the
same brick, stone, slate, copper and cast iron.
"""

import math
import random

import bpy
from mathutils import Vector

import aircraft
import building_finish
import industrial as ind
import industrial_military as mil
import kit
import models as mdl
import quarter_late
from kit import MeshBuilder, Wall, box, cylinder, empty, quoins, ring, sphere, tiled_gable, tint
from workshop_foundation import _Ground

# Where the game stands the squadrons that are at home, and which way they
# face: (x, y, degrees from +X). The same for both looks.
STANDS = ((-1.5, -0.5, 246.0), (0.12, -0.24, 246.0), (1.62, -0.5, 246.0))

BOUNDS = ((-2.62, -2.62, 0), (2.62, 2.62, 2.45))
GUN_BOUNDS = ((-1.08, -1.08, 0), (1.08, 1.08, 1.3))


# Pieces both looks share -------------------------------------------------------


def windsock(m, x, y, h=1.3, length=0.62, base="dressing", pole="frame"):
    """A striped windsock on its mast, out along +Y as the flags fly."""
    orange = kit.paint("air_windsock_orange", (0.86, 0.25, 0.04), (0.62, 0.15, 0.02), scale=14)
    canvas = kit.paint("air_windsock_white", (0.93, 0.9, 0.82), (0.78, 0.74, 0.64), scale=14)
    rust = kit.paint("air_mast_rust", (0.45, 0.19, 0.08), (0.3, 0.11, 0.04), scale=14)
    box((0.2, 0.2, 0.05), (x, y, 0.025), m[base])
    cylinder(0.022, h, (x, y, h / 2), m[pole], verts=10, radius_top=0.017)
    for z, t in ((0.1, 0.07), (h * 0.55, 0.03), (h - 0.3, 0.025)):
        cylinder(0.0235, t, (x, y, z), rust, verts=10)
    sphere(0.032, (x, y, h + 0.02), m[pole], subdiv=2)
    mb = MeshBuilder("sock")
    # The hoop that holds its mouth open, on two arms.
    zc, r0, r1 = h - 0.16, 0.098, 0.045
    mouth = y + 0.075
    for dz in (r0, -r0):
        mb.tube([(x, y + 0.01, zc + dz), (x, mouth, zc + dz * 0.98)], 0.008, m["cast_iron"], sides=5)
    ring(r0, 0.0085, (x, mouth, zc), m["cast_iron"], rot=(math.pi / 2, 0, 0), segments=20)
    stripes, steps, sides = 6, 2, 16
    n = stripes * steps

    def loop(k):
        u = k / n
        r = r0 + (r1 - r0) * u
        # It sags a little toward its end, and flutters.
        zz = zc - 0.085 * u * u
        xx = x + 0.02 * math.sin(3.0 * u + 0.4) * u
        return [(xx + r * math.cos(math.tau * i / sides), mouth + length * u, zz + r * math.sin(math.tau * i / sides)) for i in range(sides)]

    for s in range(stripes):
        mb.loft([loop(s * steps + j) for j in range(steps + 1)], orange if s % 2 == 0 else canvas, smooth=True, cap=s in (0, stripes - 1))
    # The dark of its mouth.
    mb.loft([[(px, py - 0.002, pz) for px, py, pz in loop(0)], [(x, mouth - 0.0015, zc)] * sides], m["window"], cap=False)
    mb.finish()


def ground_ring(mb, x, y, z, r_in, r_out, mat, high=0.006, segs=44):
    """A flat ring painted on the ground."""
    for k in range(segs):
        a, b = math.tau * k / segs, math.tau * (k + 1) / segs
        pts = [(x + r * math.cos(t), y + r * math.sin(t)) for r, t in ((r_in, a), (r_out, a), (r_out, b), (r_in, b))]
        mb.hexa([(px, py, z) for px, py in pts] + [(px, py, z + high) for px, py in pts], mat)


def roof_disc(at, normal, r, mat, out, thick=0.014):
    """A round marking lying on a roof."""
    obj = cylinder(r, thick, tuple(Vector(at) + Vector(normal).normalized() * out), mat, verts=40)
    obj.rotation_euler = Vector(normal).to_track_quat("Z", "Y").to_euler()
    return obj


def roof_star(at, normal, r, m, out):
    """The marking on a hangar's roof: a star in the team colour on a white
    field, in a ring."""
    roof_disc(at, normal, r, m["team"], out)
    roof_disc(at, normal, r * 0.85, m["frame"], out + 0.007)
    turn = Vector(normal).to_track_quat("Z", "Y")
    top = Vector(at) + Vector(normal).normalized() * (out + 0.018)
    # Its first point toward the ridge.
    up = Vector((0, 0, 1)) - Vector(normal).normalized() * Vector(normal).normalized().z
    local = turn.inverted() @ up
    first = math.atan2(local.y, local.x)
    mb = MeshBuilder("star")
    tips = [r * (0.7 if k % 2 == 0 else 0.29) for k in range(10)]
    pts = [turn @ Vector((q * math.cos(first + math.pi * k / 5), q * math.sin(first + math.pi * k / 5), 0)) for k, q in enumerate(tips)]
    lift = Vector(normal).normalized() * 0.008
    mb.loft([[top + q - lift for q in pts], [top + q for q in pts]], m["team"])
    mb.finish()


def bomb_trolley(m, x, y, rot=0.0, frame="timber", wheel="cast_iron"):
    """A low hand trolley with four bombs side by side."""
    air = aircraft.materials()
    root = mdl._root(x, y, 0.0, rot)
    mb = MeshBuilder("trolley")
    mb.box((0, 0, 0.1), (0.4, 0.3, 0.022), m[frame])
    for sy in (-0.13, 0.13):
        mb.box((0, sy, 0.124), (0.42, 0.02, 0.03), m[frame])
    mb.tube([(0.2, 0.05, 0.1), (0.42, 0.0, 0.19)], 0.009, m["cast_iron"], sides=6)
    mb.tube([(0.2, -0.05, 0.1), (0.42, 0.0, 0.19)], 0.009, m["cast_iron"], sides=6)
    mb.tube([(0.42, -0.06, 0.19), (0.42, 0.06, 0.19)], 0.01, m["cast_iron"], sides=6)
    for k in range(4):
        aircraft._bomb(mb, air, (0.0, (k - 1.5) * 0.064, 0.148), 0.3, 0.031)
    mb.finish(parent=root)
    for wx in (-0.13, 0.13):
        for sy in (-1, 1):
            cylinder(0.056, 0.024, (wx, sy * 0.165, 0.056), m[wheel], verts=14, rot=(math.pi / 2, 0, 0), parent=root)
            cylinder(0.02, 0.034, (wx, sy * 0.168, 0.056), m["frame"], verts=10, rot=(math.pi / 2, 0, 0), parent=root)
    return root


def kerb(p, a, b, mat="stone", size=0.21, seed=0):
    """A row of kerb stones from a to b, some sunk, some lost."""
    rng = random.Random(seed)
    (ax, ay), (bx, by) = a, b
    ln = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    shades = kit.variants(p.mat[mat], 0.16)
    n = max(1, round(ln / size))
    for k in range(n):
        if rng.random() < 0.08:
            continue
        t = (k + 0.5) / n
        p.mesh.box(
            (ax + (bx - ax) * t, ay + (by - ay) * t, rng.uniform(0.012, 0.022)),
            (ln / n - 0.012, 0.078, 0.05),
            rng.choice(shades),
            rot=(0, 0, ang + rng.uniform(-0.03, 0.03)),
        )


# The airfield ------------------------------------------------------------------


def _strip(p, m):
    """The landing strip along the front: rolled cinders between whitewashed
    stones, wheel ruts, and the white circle that says "land here"."""
    y0, y1 = -2.4, -1.2
    mid = (y0 + y1) / 2
    cinders = kit.paint("air_strip_cinders", (0.235, 0.2, 0.17), (0.135, 0.112, 0.095), scale=5)
    rut = kit.paint("air_strip_rut", (0.125, 0.105, 0.09), (0.08, 0.066, 0.056), scale=9)
    lime = kit.paint("air_whitewash", (0.93, 0.92, 0.86), (0.76, 0.75, 0.68), scale=18)
    rng = random.Random(7)
    p.mesh.box((0, mid, 0.011), (4.86, y1 - y0, 0.018), cinders)
    # Rolled and rutted: two soft tracks down the middle, and one where they
    # swing out of the apron.
    for x, y, half_x, half_y, turn in (
        (0.0, mid - 0.2, 2.2, 0.075, 0.0),
        (0.0, mid + 0.2, 2.2, 0.075, 0.0),
        (-0.5, mid, 1.3, 0.2, 0.0),
        (1.45, mid + 0.32, 0.75, 0.06, 0.34),
        (1.2, mid + 0.33, 0.75, 0.06, 0.34),
    ):
        track = kit.fading_pad(half_x, half_y, rut, fade=half_y * 0.95, opacity=0.62, z=0.017, name="track")
        track.location.x, track.location.y = x, y
        track.rotation_euler = (0, 0, turn)
        del track["pad"]
    ground_ring(p.mesh, 0.0, mid, 0.019, 0.33, 0.42, lime)
    p.mesh.box((0.0, mid, 0.022), (0.2, 0.07, 0.006), lime)
    p.mesh.box((0.0, mid, 0.022), (0.07, 0.2, 0.006), lime)
    for y in (y0 + 0.05, y1 - 0.03):
        k = 0
        x = -2.36
        while x < 2.4:
            p.mesh.box((x, y, 0.024), (0.15, 0.058, 0.04), lime if k % 2 == 0 else p.mat["stone"], rot=(0, 0, rng.uniform(-0.08, 0.08)))
            x += 0.196
            k += 1
    # Corner boards, and oil lamps for landing by night.
    for sx in (-1, 1):
        for y, sy in ((y0 + 0.17, 1), (y1 - 0.15, -1)):
            p.mesh.box((sx * 2.22, y, 0.022), (0.24, 0.05, 0.006), lime)
            p.mesh.box((sx * 2.32, y + sy * 0.075, 0.022), (0.05, 0.2, 0.006), lime)
    for x in (-1.75, -0.6, 0.6, 1.75):
        p.lantern(x, y1 - 0.03, 0.045, 0.036)
        p.lantern(x, y0 + 0.05, 0.045, 0.036)


def _hangar(p, m):
    """A gabled brick shed for two or three machines, its front all door."""
    x0, x1, y0, y1 = -0.46, 1.98, 0.66, 2.36
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    H, rise = 0.86, 0.62
    door_w, door_h = 1.84, 0.76
    t = 0.09
    dark = tint(m["brick"], 0.34)
    floor = kit.paint("air_hangar_floor", (0.2, 0.18, 0.16), (0.13, 0.115, 0.1), scale=10)
    # Floor, back and sides, dark inside.
    box((x1 - x0, y1 - y0, 0.03), (cx, cy, 0.015), floor, bevel=False)
    box((x1 - x0, t, H), (cx, y1 - t / 2, H / 2), dark, bevel=False)
    for x, s in ((x0 + t / 2, 1), (x1 - t / 2, -1)):
        box((t, y1 - y0, H), (x, cy, H / 2), tint(m["brick"], 0.72), bevel=False)
        box((0.01, y1 - y0 - 0.2, H - 0.04), (x + s * (t / 2 + 0.006), cy, H / 2), dark, bevel=False)
    # Lamps hang inside over the machines.
    for x in (cx - 0.5, cx + 0.5):
        cylinder(0.05, 0.04, (x, y0 + 0.5, 0.68), m["cast_iron"], verts=10, radius_top=0.012)
        sphere(0.03, (x, y0 + 0.5, 0.655), m["lit"], subdiv=2)

    # The front: a pier either side of the doorway, an iron beam over it.
    front, left = Wall("-y", y0), Wall("-x", x0)
    for a, b, dx, seed in ((x0, cx - door_w / 2, 1, 61), (cx + door_w / 2, x1, -1, 62)):
        box((b - a, 0.16, H), ((a + b) / 2, y0 + 0.08, H / 2), tint(m["brick"], 0.72))
        ind.brickwork(m, front, a, b, 0.1, H - 0.02, seed=seed)
        front.box((a + b) / 2, 0.05, b - a + 0.03, 0.1, 0.03, m["dressing"])
    box((x1 - x0, 0.14, H - door_h), (cx, y0 + 0.09, (H + door_h) / 2), tint(m["brick"], 0.72))
    beam = MeshBuilder("beam")
    front.mbox(beam, cx, door_h + 0.045, x1 - x0 + 0.62, 0.055, 0.05, m["cast_iron"])
    front.mbox(beam, cx, door_h + 0.045, x1 - x0 + 0.66, 0.012, 0.075, m["cast_iron"])
    for k in range(22):
        front.mbox(beam, x0 - 0.2 + (x1 - x0 + 0.4) * k / 21, door_h + 0.045, 0.014, 0.014, 0.012, p.mat["brass"], out=0.05)
    beam.finish()
    quoins(x0, y0, 0.1, H, m["dressing"], long=0.14, short=0.08, course=0.105, seed=63)
    quoins(x1, y0, 0.1, H, m["dressing"], dx=-1, long=0.14, short=0.08, course=0.105, seed=64)
    quoins(x0, y1, 0.1, H, m["dressing"], dy=-1, long=0.14, short=0.08, course=0.105, seed=65)

    # The doors: tall framed leaves on wheels, slid back past the corners.
    leaf_w = 0.62
    for u, face in ((cx - door_w / 2 - leaf_w / 2 + 0.05, -1), (cx + door_w / 2 + leaf_w / 2 - 0.05, 1)):
        mb = MeshBuilder("leaf")
        z0, h = 0.045, door_h - 0.05
        for k in range(6):
            front.mbox(mb, u + leaf_w * ((k + 0.5) / 6 - 0.5), z0 + h / 2, leaf_w / 6 - 0.006, h, 0.03, m["team"], out=0.06)
        for uu, zz, w, hh, tilt in (
            (u, z0 + 0.03, leaf_w, 0.055, 0),
            (u, z0 + h - 0.03, leaf_w, 0.055, 0),
            (u - leaf_w / 2 + 0.028, z0 + h / 2, 0.055, h, 0),
            (u + leaf_w / 2 - 0.028, z0 + h / 2, 0.055, h, 0),
            (u, z0 + h / 2, math.hypot(leaf_w, h) - 0.09, 0.045, face * math.atan2(h, leaf_w)),
        ):
            front.mbox(mb, uu, zz, w, hh, 0.02, m["frame"], out=0.09, tilt=tilt)
        for uu in (u - leaf_w * 0.3, u + leaf_w * 0.3):
            front.mbox(mb, uu, z0 + h + 0.03, 0.05, 0.09, 0.02, m["cast_iron"], out=0.09)
        mb.finish()
    box((x1 - x0 + 0.62, 0.04, 0.012), (cx, y0 - 0.08, 0.02), m["cast_iron"], bevel=False)

    # The gable: boarded, with a pair of brass wings round the team's disc.
    gable = MeshBuilder("gable")
    half, boards = (x1 - x0) / 2, 20
    timber = tint(p.mat["pine"], 1.0)
    for k in range(boards):
        a, b = -half + 2 * half * k / boards, -half + 2 * half * (k + 1) / boards
        za, zb = (rise * (1 - abs(v) / half) for v in (a, b))
        pts = [(a + 0.004, 0.0), (b - 0.004, 0.0), (b - 0.004, max(zb, 0.004)), (a + 0.004, max(za, 0.004))]
        gable.hexa([(cx + u, y0 + 0.02, H + z) for u, z in pts] + [(cx + u, y0 + 0.07, H + z) for u, z in pts], timber)
    gable.box((cx, y0 + 0.005, H + 0.012), (2 * half, 0.05, 0.045), m["dressing"])
    gable.finish()
    face = Wall("-y", y0 + 0.02)
    emblem = MeshBuilder("wings")
    for s in (-1, 1):
        for k in range(6):
            # Feathers, shorter toward the tip, under a spread arm.
            u = s * (0.15 + 0.062 * k)
            h = 0.15 - 0.018 * k
            face.mbox(emblem, cx + u, H + 0.245 + 0.012 * k - h / 2 + 0.05, 0.05, h, 0.03, m["frame"], tilt=s * 0.3)
        face.mbox(emblem, cx + s * 0.29, H + 0.33, 0.42, 0.038, 0.04, m["frame"], tilt=s * 0.17)
    emblem.finish()
    rot = mdl._disc_rot(face)
    cylinder(0.125, 0.04, face.pt(cx, H + 0.265, 0.02), p.mat["brass"], verts=28, rot=rot)
    cylinder(0.102, 0.02, face.pt(cx, H + 0.265, 0.045), m["team"], verts=28, rot=rot)

    # The side: tall iron windows between buttresses.
    wins = [y0 + 0.31 + 0.36 * k for k in range(4)]
    ind.brickwork(m, left, y0, y1, 0.1, H - 0.06, holes=[(u - 0.17, u + 0.17, 0.16, 0.78) for u in wins], seed=66)
    left.box(cy, 0.05, y1 - y0 + 0.03, 0.1, 0.03, m["dressing"])
    left.box(cy, H - 0.035, y1 - y0 + 0.02, 0.05, 0.05, m["dressing"])
    for k, u in enumerate(wins):
        mil._iron_window(m, left, u, 0.22, 0.2, 0.46, cols=3, rows=5, lit=k in (1, 2))
    for u in [u + 0.18 for u in wins[:-1]]:
        left.box(u, 0.38, 0.075, 0.76, 0.06, tint(m["brick"], 0.9))
        left.box(u, 0.775, 0.1, 0.04, 0.08, m["dressing"])

    # Slates, and the roundel for those looking for it from above.
    root = mdl._root(cx, cy, H, math.pi / 2)
    tiled_gable(y1 - y0, x1 - x0, rise, (0, 0, 0), m["slate"], style="slate", overhang=0.1, trim=m["team"], seed=67, parent=root)
    span = half + 0.1
    normal = (-rise, 0.0, span)
    at = (cx - span * 0.47, cy + 0.02, H + rise * 0.53)
    roof_star(at, normal, 0.43, m, 0.05)
    for y in (y0 + 0.42, y1 - 0.42):
        mil._louvre_lantern(m, cx, y, H + rise - 0.03, w=0.2, h=0.13, roof_h=0.12, cap="verdigris", vane=y > cy)
    # A machine in the doorway.
    aircraft.parked(aircraft.Biplane, cx, y0 + 0.52, math.radians(270), 0.03)


def _tower(p, m):
    """The watch office: two storeys of brick, and over them a gallery round a
    glazed lantern, where the field is watched from."""
    x, y, half, H = -1.72, 1.62, 0.39, 1.24
    box((2 * half, 2 * half, H), (x, y, H / 2), tint(m["brick"], 0.74))
    box((2 * half + 0.07, 2 * half + 0.07, 0.12), (x, y, 0.06), m["dressing"])
    front, left = Wall("-y", y - half), Wall("-x", x - half)
    ind.brickwork(m, front, x - half, x + half, 0.12, H - 0.05, holes=[(x - 0.17, x + 0.17, 0.12, 0.62), (x - 0.17, x + 0.17, 0.78, 1.18)], seed=71)
    ind.brickwork(m, left, y - half, y + half, 0.12, H - 0.05, holes=[(y - 0.17, y + 0.17, 0.2, 0.62), (y - 0.17, y + 0.17, 0.78, 1.18)], seed=72)
    for wall, u in ((front, x), (left, y)):
        wall.box(u, 0.69, 2 * half + 0.03, 0.05, 0.04, m["dressing"])
        ind.sash(m, wall, u, 0.95, w=0.17, h=0.26, arch=True, lit=wall is front)
    ind.sash(m, left, y, 0.4, w=0.17, h=0.28, lit=True)
    mdl._door(m, front, x, w=0.24, h=0.42, z0=0.1, arch=True, frame="dressing", step=None)
    box((0.4, 0.16, 0.06), (x, y - half - 0.08, 0.03), m["dressing"])
    quoins(x - half, y - half, 0.12, H - 0.05, m["dressing"], long=0.13, short=0.075, course=0.1, seed=73)
    quoins(x + half, y - half, 0.12, H - 0.05, m["dressing"], dx=-1, long=0.13, short=0.075, course=0.1, seed=74)
    quoins(x - half, y + half, 0.12, H - 0.05, m["dressing"], dy=-1, long=0.13, short=0.075, course=0.1, seed=75)
    # The gallery on its brackets.
    g = half + 0.15
    box((2 * g, 2 * g, 0.05), (x, y, H + 0.025), m["dressing"])
    box((2 * g + 0.03, 2 * g + 0.03, 0.022), (x, y, H + 0.036), m["team"])
    brackets = MeshBuilder("brackets")
    for wall, u in ((front, x), (left, y)):
        for du in (-0.3, 0.0, 0.3):
            wall.mbox(brackets, u + du, H - 0.05, 0.035, 0.11, 0.11, m["cast_iron"])
    brackets.finish()
    corners = [(x - g + 0.03, y - g + 0.03), (x + g - 0.03, y - g + 0.03), (x + g - 0.03, y + g - 0.03), (x - g + 0.03, y + g - 0.03)]
    for a, b in zip(corners, corners[1:] + corners[:1]):
        mil._railing(m, a, b, z=H + 0.05, h=0.13)
    p.lantern(x, y, H + 0.045, 0.32)
    # A cup anemometer on its cap, and a brass bell by the door for "scramble".
    top = H + 0.045 + 2.86 * 0.32
    p.post(x, y, top - 0.08, 0.2, 0.0075, "ink")
    for k in range(3):
        a = math.tau * k / 3 + 0.5
        tip = (x + 0.075 * math.cos(a), y + 0.075 * math.sin(a), top + 0.1)
        p.rod((x, y, top + 0.1), tip, 0.005, "ink")
        sphere(0.02, tip, p.mat["brass"], subdiv=1)
    bx = x + half + 0.17
    for s in (-1, 1):
        p.post(bx + s * 0.07, y - half - 0.05, 0.01, 0.42, 0.012, "beam")
    p.rod((bx - 0.09, y - half - 0.05, 0.42), (bx + 0.09, y - half - 0.05, 0.42), 0.014, "beam")
    p.drum(bx, y - half - 0.05, 0.3, 0.05, 0.085, "brass", 0.026, 14)


def _stores(p, m):
    """What stands about: fuel, bombs, a ladder, crates."""
    # Petrol at the end of the apron, behind the last stand: drums on a rack,
    # more standing, and a hand pump.
    for k in range(3):
        for j in range(3 - k):
            yy = -0.08 + 0.17 * (j + k / 2)
            p.rod((2.08, yy, 0.105 + 0.145 * k), (2.38, yy, 0.105 + 0.145 * k), 0.078, "red" if (j + k) % 3 else "patina")
            for x in (2.12, 2.23, 2.34):
                p.rod((x - 0.006, yy, 0.105 + 0.145 * k), (x + 0.006, yy, 0.105 + 0.145 * k), 0.082, "ink")
    for x, y, col in ((2.2, 0.46, "red"), (2.36, 0.58, "patina"), (2.17, 0.66, "red")):
        p.drum(x, y, 0.012, 0.074, 0.2, col, sides=16)
        for z in (0.03, 0.105, 0.19):
            p.drum(x, y, z, 0.079, 0.014, "ink", sides=16)
    px, py = 2.36, -0.3
    p.block(px, py, 0.012, 0.2, 0.18, 0.05, "stone")
    p.post(px, py, 0.06, 0.34, 0.035, "red")
    p.drum(px, py, 0.4, 0.05, 0.035, "brass", 0.02)
    p.rod((px, py, 0.33), (px - 0.14, py - 0.07, 0.27), 0.013, "ink")
    p.rod((px, py, 0.36), (px + 0.12, py + 0.07, 0.45), 0.013, "ink")
    bomb_trolley(m, -0.82, 0.92, rot=math.radians(262))
    # Crates of ammunition and a trestle by the hangar's corner.
    for x, y, s, a in ((-0.68, 1.62, 0.17, 0.1), (-0.72, 1.82, 0.15, -0.15), (-0.69, 1.71, 0.13, 0.4)):
        z = 0.0 if s > 0.14 else 0.165
        mdl._crate(m, x, y, s=s, rot=a, z=z)
    ladder = MeshBuilder("ladder")
    a0, b0 = Vector((-0.74, 2.12, 0.0)), Vector((-0.49, 2.12, 0.86))
    for dy in (-0.05, 0.05):
        ladder.tube([a0 + Vector((0, dy, 0)), b0 + Vector((0, dy, 0))], 0.011, m["timber"], sides=6)
    for k in range(1, 8):
        q = a0 + (b0 - a0) * k / 8
        ladder.tube([q + Vector((0, -0.055, 0)), q + Vector((0, 0.055, 0))], 0.007, m["timber"], sides=5)
    ladder.finish()
    # Chocks where each machine stands.
    for sx, sy, deg in STANDS:
        a = math.radians(deg)
        for s in (-1, 1):
            u, v = 0.27, s * 0.2
            p.block(sx + u * math.cos(a) - v * math.sin(a), sy + u * math.sin(a) + v * math.cos(a), 0.03, 0.045, 0.075, 0.032, "ochre", a)


def airfield():
    p = quarter_late.Lot(False)
    m = mil._mats()
    mdl.dirt_patch(2.5, 2.5, seed=81, mat=m["cinders"])
    _strip(p, m)
    # The apron: big worn slabs from the strip to the doors, and a path on to
    # the tower.
    p.path(0.0, -0.36, 4.78, 1.56, 15, 5, z=0.008)
    p.path(0.76, 0.52, 2.5, 0.2, 9, 1, z=0.008)
    p.path(-1.72, 0.86, 0.5, 0.78, 2, 3, z=0.008)
    _hangar(p, m)
    _tower(p, m)
    _stores(p, m)
    windsock(m, 2.32, -1.02, h=1.32)

    # The edge of the lot: a railed wall by the tower, lamps, a bed of flowers,
    # and weeds along the kerb.
    mil._dwarf_wall(m, (-2.4, 0.86), (-2.4, 2.4))
    mil._pier(m, -2.4, 0.78, h=0.36, w=0.13)
    p.bed(-2.14, 2.24, 0.012, 0.3, 0.26)
    p.bed(-1.02, 2.2, 0.012, 0.4, 0.24)
    for x, y in ((-2.32, 0.4), (2.36, 0.86), (-0.86, 0.5)):
        ind.gas_lamp(m, x, y, h=0.6)
    kerb(p, (-2.46, -2.46), (2.46, -2.46), seed=1)
    kerb(p, (-2.46, -2.4), (-2.46, 0.66), seed=2)
    g = _Ground("airfield", "industrial", "shared")
    for x, ln in ((-1.6, 0.6), (0.5, 0.45), (1.7, 0.5)):
        g.bank(x, -2.475, ln)
    for y, ln in ((-1.5, 0.5), (-0.3, 0.42), (1.5, 0.7)):
        g.bank(-2.475, y, ln, west=True)
    g.mesh.finish()
    p.finish()
    building_finish.finish(bpy.context.scene)


# The gun -----------------------------------------------------------------------


def _gun(p, m):
    """A pair of quick-firing guns on one mount, raised at the sky: water
    jackets of gunmetal, belts of brass, team-painted cradle and shield."""
    air = aircraft.materials()
    # Across the view, so that the length of the barrels shows.
    aim = math.radians(303)
    root = empty("mount", (0.0, 0.0, 0.1))
    root.rotation_euler = (0, 0, aim)
    root.scale = (1.36,) * 3
    mb = MeshBuilder("mount")
    # The pedestal: a bolted ring, a cone, and the head that turns on it.
    for z, h, r0, r1, mat in ((0.0, 0.035, 0.27, 0.27, "cast_iron"), (0.035, 0.02, 0.24, 0.235, "gun"), (0.055, 0.19, 0.17, 0.095, "gun"), (0.245, 0.04, 0.115, 0.115, "team")):
        mb.tube([(0, 0, z), (0, 0, z + h)], r0, m[mat], sides=24, radius_end=r1, smooth=False)
    for k in range(10):
        a = math.tau * k / 10
        mb.tube([(0.25 * math.cos(a), 0.25 * math.sin(a), 0.03), (0.25 * math.cos(a), 0.25 * math.sin(a), 0.05)], 0.015, p.mat["brass"], sides=6)
    # The yoke.
    trunnion = 0.46
    for s in (-1, 1):
        mb.hexa(
            [(x, s * 0.135, z) for x, z in ((-0.09, 0.28), (0.09, 0.28), (0.04, trunnion + 0.045), (-0.04, trunnion + 0.045))]
            + [(x, s * 0.17, z) for x, z in ((-0.09, 0.28), (0.09, 0.28), (0.04, trunnion + 0.045), (-0.04, trunnion + 0.045))],
            m["team"],
        )
        mb.tube([(0, s * 0.125, trunnion), (0, s * 0.195, trunnion)], 0.034, p.mat["brass"], sides=14)
    mb.box((0, 0, 0.29), (0.2, 0.36, 0.035), m["team"])
    # Seats for the two who lay it, either side at the back, and the wheels
    # they turn.
    for s in (-1, 1):
        mb.tube([(-0.08, s * 0.12, 0.27), (-0.27, s * 0.17, 0.25)], 0.014, m["cast_iron"], sides=6)
        mb.box((-0.29, s * 0.17, 0.262), (0.1, 0.1, 0.018), m["timber"])
        mb.box((-0.335, s * 0.17, 0.315), (0.016, 0.1, 0.075), m["timber"], rot=(0, -0.2, 0))
    mb.finish(parent=root)
    for s in (-1, 1):
        ring(0.052, 0.008, (-0.12, s * 0.2, 0.4), p.mat["brass"], rot=(math.pi / 2, 0, 0), parent=root, segments=18)
        for a in (0.4, 1.97):
            box((0.1, 0.006, 0.008), (-0.12, s * 0.2, 0.4), m["cast_iron"], rot=(0, a, 0), parent=root, bevel=False)
        cylinder(0.008, 0.06, (-0.12, s * 0.175, 0.4), m["cast_iron"], verts=6, rot=(math.pi / 2, 0, 0), parent=root)

    # The guns in their cradle, at 52 degrees.
    cradle = empty("cradle", (0, 0, trunnion), parent=root)
    cradle.rotation_euler = (0, -math.radians(52), 0)
    gb = MeshBuilder("guns")
    gb.box((0.02, 0, -0.035), (0.34, 0.21, 0.035), m["team"])
    for s in (-1, 1):
        y = s * 0.064
        gb.box((-0.12, y, 0.0), (0.2, 0.072, 0.086), m["gun"])  # breech
        gb.box((-0.12, y, 0.047), (0.13, 0.05, 0.016), p.mat["brass"])
        for x, h, r0, r1, mat in (
            (-0.03, 0.36, 0.042, 0.042, "brass"),
            (-0.032, 0.022, 0.048, 0.048, "cast_iron"),
            (0.13, 0.016, 0.0465, 0.0465, "cast_iron"),
            (0.315, 0.026, 0.048, 0.048, "cast_iron"),
            (0.33, 0.2, 0.021, 0.0185, "gun"),
            (0.515, 0.05, 0.027, 0.032, "cast_iron"),
        ):
            gb.tube([(x, y, 0), (x + h, y, 0)], r0, p.mat[mat] if mat == "brass" else m[mat], sides=16, radius_end=r1, smooth=False)
        gb.tube([(0.564, y, 0), (0.567, y, 0)], 0.016, air["bore"], sides=10)
        # The belt, up from its box and into the side.
        gb.box((-0.12, s * 0.185, -0.045), (0.14, 0.085, 0.1), m["team"])
        for k in range(7):
            u = k / 6
            yy = s * (0.17 - 0.066 * u)
            zz = 0.012 + 0.052 * math.sin(math.pi * (0.15 + 0.75 * u))
            gb.tube([(-0.165, yy, zz), (-0.085, yy, zz)], 0.0105, p.mat["brass"], sides=6)
        gb.box((-0.245, y, -0.004), (0.05, 0.02, 0.05), m["timber"])  # grips
    # The sight over the top.
    gb.tube([(-0.03, 0, 0.03), (-0.03, 0, 0.12)], 0.007, m["cast_iron"], sides=5)
    gb.finish(parent=cradle)
    ring(0.05, 0.0065, (0.22, 0, 0.105), m["cast_iron"], rot=(0, math.pi / 2, 0), parent=cradle, segments=20)
    cylinder(0.006, 0.075, (0.22, 0, 0.055), m["cast_iron"], verts=5, parent=cradle)
    # A shield of two plates with a slot between for the barrels.
    shield = empty("shield", (0.13, 0, 0.42), parent=root)
    shield.rotation_euler = (0, -0.32, 0)
    sb = MeshBuilder("shield")
    for s in (-1, 1):
        sb.hexa(
            [(0.0, s * a, z) for a, z in ((0.115, -0.1), (0.27, -0.08), (0.25, 0.11), (0.115, 0.15))]
            + [(0.02, s * a, z) for a, z in ((0.115, -0.1), (0.27, -0.08), (0.25, 0.11), (0.115, 0.15))],
            m["team"],
        )
        for a, z in ((0.145, -0.06), (0.235, -0.045), (0.222, 0.08), (0.145, 0.11)):
            sb.tube([(-0.004, s * a, z), (0.026, s * a, z)], 0.0095, p.mat["brass"], sides=6)
        sb.tube([(0.01, s * 0.115, 0.15), (0.01, s * 0.25, 0.11), (0.01, s * 0.27, -0.08)], 0.009, m["cast_iron"], sides=6)
        sb.tube([(0.0, s * 0.17, -0.06), (-0.13, s * 0.15, -0.02)], 0.01, m["cast_iron"], sides=6)
    sb.finish(parent=shield)


def anti_air_gun(gun=True):
    p = quarter_late.Lot(False)
    m = mil._mats()
    mdl.dirt_patch(1.0, 1.0, seed=83, mat=m["cinders"])
    # The emplacement: brick outside under a stone cordon, a bank of turf on
    # top sloping in and out, and a paved floor inside.
    r_out, r_in, wall_h, sides = 0.9, 0.56, 0.24, 28
    gate = math.radians(238)  # open where the gun looks, toward the front
    half_gate = 0.31
    ring_mesh = MeshBuilder("emplacement")
    bricks = MeshBuilder("bricks")
    shades = kit.variants(m["brick"], 0.12)
    stones = kit.variants(m["dressing"], 0.08)
    turf = kit.variants(m["turf"], 0.16)
    rng = random.Random(11)
    span = math.tau - 2 * half_gate
    pt = lambda r, a, z: (r * math.cos(a), r * math.sin(a), z)  # noqa: E731
    for k in range(sides):
        a, b = (gate + half_gate + span * (k + j) / sides for j in (0, 1))
        ring_mesh.hexa(
            [pt(r_out - 0.015, a, 0), pt(r_out - 0.015, b, 0), pt(r_in + 0.03, b, 0), pt(r_in + 0.03, a, 0)]
            + [pt(r_out - 0.015, a, wall_h), pt(r_out - 0.015, b, wall_h), pt(r_in + 0.03, b, wall_h), pt(r_in + 0.03, a, wall_h)],
            tint(m["brick"], 0.72),
        )
        for face, r, sgn in (("out", r_out, 1), ("in", r_in, -1)):
            for row in range(4):
                z0 = 0.012 + row * 0.056
                cuts = 2 if face == "out" else 1
                for c in range(cuts + (row % 2)):
                    lo = a + (b - a) * max(0.0, (c - 0.5 * (row % 2)) / cuts)
                    hi = a + (b - a) * min(1.0, (c + 1 - 0.5 * (row % 2)) / cuts)
                    if hi - lo < 0.02:
                        continue
                    lo, hi = lo + 0.0065 / r, hi - 0.0065 / r
                    q = r + sgn * rng.uniform(0.0, 0.006)
                    back = r - sgn * 0.03
                    bricks.hexa([pt(q, lo, z0), pt(q, hi, z0), pt(back, hi, z0), pt(back, lo, z0)] + [pt(q, lo, z0 + 0.046), pt(q, hi, z0 + 0.046), pt(back, hi, z0 + 0.046), pt(back, lo, z0 + 0.046)], rng.choice(shades))
        # The cordon, stone by stone, and the turf over it.
        for r0, r1 in ((r_out + 0.03, r_out - 0.07), (r_in + 0.065, r_in - 0.025)):
            lo, hi = a + 0.004, b - 0.004
            ring_mesh.hexa([pt(r0, lo, wall_h), pt(r0, hi, wall_h), pt(r1, hi, wall_h), pt(r1, lo, wall_h)] + [pt(r0, lo, wall_h + 0.045), pt(r0, hi, wall_h + 0.045), pt(r1, hi, wall_h + 0.045), pt(r1, lo, wall_h + 0.045)], rng.choice(stones))
        prof = ((r_out - 0.055, wall_h + 0.03), (r_out - 0.13, wall_h + 0.13), (r_in + 0.13, wall_h + 0.13), (r_in + 0.05, wall_h + 0.03))
        ring_mesh.hexa([pt(r, a, z) for r, z in prof] + [pt(r, b, z) for r, z in prof], rng.choice(turf))
    ring_mesh.finish()
    bricks.finish()
    # Stone cheeks either side of the way in, each with its ball.
    for s in (-1, 1):
        a = gate + s * (half_gate - 0.035)
        mid = (r_out + r_in) / 2
        cheek = box((r_out - r_in + 0.06, 0.1, wall_h + 0.12), pt(mid, a, (wall_h + 0.12) / 2), m["dressing"])
        cheek.rotation_euler = (0, 0, a)
        cap = box((r_out - r_in + 0.1, 0.14, 0.03), pt(mid, a, wall_h + 0.13), tint(m["dressing"], 1.05))
        cap.rotation_euler = (0, 0, a)
        sphere(0.05, pt(r_out - 0.05, a, wall_h + 0.185), m["dressing"], subdiv=2)
    # The floor: flags round a raised ring, and flags leading in.
    p.drum(0, 0, 0.004, r_in + 0.03, 0.026, "cobble", sides=40)
    flags = kit.variants(p.mat["cobble"], 0.22)
    for k in range(14):
        a, b = math.tau * k / 14 + 0.012, math.tau * (k + 1) / 14 - 0.012
        p.mesh.hexa([pt(r, t, 0.026) for r, t in ((0.33, a), (0.33, b), (0.545, b), (0.545, a))] + [pt(r, t, 0.038) for r, t in ((0.33, a), (0.33, b), (0.545, b), (0.545, a))], rng.choice(flags))
    p.drum(0, 0, 0.03, 0.33, 0.07, "stone", sides=36)
    ring(0.33, 0.012, (0, 0, 0.1), p.mat["brass"], segments=44)
    for k, r in enumerate((0.66, 0.8, 0.94)):
        slab = box((0.13, 0.42 + 0.04 * k, 0.026), pt(r, gate, 0.02), rng.choice(flags))
        slab.rotation_euler = (0, 0, gate)
    if gun:
        _gun(p, m)

    # Ready ammunition along the wall inside, a lamp, buckets of sand, and a
    # telescope on its tripod to find them with.
    for deg, r in ((62, 0.47), (88, 0.47), (113, 0.47)):
        a = math.radians(deg)
        x, y, _ = pt(r, a, 0)
        crate = box((0.15, 0.09, 0.08), (x, y, 0.078), m["timber"])
        crate.rotation_euler = (0, 0, a + math.pi / 2)
        for j in (-1, 0, 1):
            px, py = x - j * 0.042 * math.sin(a), y + j * 0.042 * math.cos(a)
            p.drum(px, py, 0.115, 0.014, 0.05, "brass", 0.012, 8)
            p.drum(px, py, 0.165, 0.012, 0.03, "ink", 0.002, 8)
    a = math.radians(158)
    x, y, _ = pt(0.72, a, 0)
    ind.gas_lamp(m, x, y, h=0.62)
    a = math.radians(318)
    x, y, _ = pt(0.45, a, 0)
    for k in range(3):
        t = math.tau * k / 3 + 0.4
        p.rod((x + 0.075 * math.cos(t), y + 0.075 * math.sin(t), 0.035), (x, y, 0.32), 0.009, "beam")
    p.rod((x + 0.08, y + 0.03, 0.27), (x - 0.12, y - 0.05, 0.42), 0.022, "brass", 0.03)
    for deg in (198, 281):
        a = math.radians(deg)
        x, y, _ = pt(0.49, a, 0)
        p.drum(x, y, 0.036, 0.034, 0.06, "red", 0.042, 12)
        p.drum(x, y, 0.09, 0.036, 0.008, "canvas", sides=12)
    # Whose it is, over the back wall.
    mil._flagstaff(m, *pt(0.73, math.radians(52), 0)[:2], z0=wall_h + 0.1, h=0.62, w=0.32, fh=0.2, base=False)
    g = _Ground("anti_air_gun", "industrial", "shared")
    for deg in (150, 186, 288, 322):
        x, y, _ = pt(0.97, math.radians(deg), 0)
        g.scatter(x, y, 0.09, 0.09, g.leaf, r=0.05)
    g.mesh.finish()
    p.finish()
    building_finish.finish(bpy.context.scene)


def stand_squadrons(kind):
    """One of each squadron that is at home, on its stand."""
    for x, y, deg in STANDS:
        aircraft.parked(kind, x, y, math.radians(deg), 0.03)


def airfield_busy():
    """The airfield with a squadron on each stand, for its portrait."""
    airfield()
    stand_squadrons(aircraft.Biplane)


STUDY = {"airfield": (airfield, *BOUNDS), "anti_air_gun": (anti_air_gun, *GUN_BOUNDS), "airfield_busy": (airfield_busy, *BOUNDS)}
