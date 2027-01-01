"""The Modern era's fighting vehicles (tier 4 of the Cavalry, Mounted Archer,
Catapult and Trebuchet lines, about 1940 to today): one look for every
culture, in olive paint with the team colour on markings, bands and
pennants. None is a copy of a real make. See modern.py and render_all.py,
"Eras".

- `Tank` (the Cavalry's line): a medium tank on two tracks of steel links
  over six rubber-tyred road wheels, a rear drive sprocket and a front
  idler; a cast turret with a long gun, a bore evacuator, a commander's
  cupola with its hatch open, a loader's machine gun, smoke dischargers, a
  bustle rack of kit and a team band; tools, cable and bins on the hull.
- `ArmouredCar` (the Mounted Archer's line): a six-wheeled amphibious
  armoured car with a boat bow and a trim vane, and a small turret with an
  autocannon.
- `Artillery` (the Catapult's line): a towed field gun on rubber tyres,
  with a split trail, a shield and a muzzle brake. It rolls by itself, like
  the plain engines (`industrial_engines._Gun`).
- `Howitzer` (the Trebuchet's line): a self-propelled howitzer, a big
  turret on a seven-wheeled tracked chassis, its long gun raised.

Animations:

- `idle`: the engine running, a wisp of exhaust and a little shake, the
  pennant stirring.
- `walk`: the tracks run, each link carried round the loop of wheels
  (`_Running`), the road wheels, sprocket and idler turning; the car's
  wheels roll. The links and wheels advance a whole number of their
  repeats a cycle, so the loop joins up.
- `attack`: one shot (the car: one burst). The game plays it once a blow
  and holds the last frame, so the first frame fires (flash and blast), the
  barrel recoils and the hull rocks while the smoke drifts and thins, and
  the last frame is at rest. The game draws the shell, so there is none.
- `row`: the tank and both guns ride a powered pontoon ferry with a
  bow wave and the wash of its two drives;
  the car swims, its trim vane up, the water over its wheels.

Materials are named `modveh_*` (`kit.paint` keeps one material per name).
"""

import bisect
import math
import random

import bpy
from mathutils import Euler, Matrix, Vector

from industrial_engines import (
    _Gun,
    _ShotSmoke,
    _Smoke,
    _flash,
    _froth,
    _glow,
    _halo,
    _haze,
    _quiet,
    _show,
    _tilt_about,
    _toward,
)
from kit import MeshBuilder, box, cylinder, empty, lumpy, paint, ring, sphere
from models import BM, Streamer, water_cut
from running_gear import scuff
from siege import _keyframes, _smooth

TAU = 2 * math.pi


# Materials ---------------------------------------------------------------------


def _mats():
    """The buildings' palette plus the vehicles' own materials."""
    m = BM()
    m.update(
        {
            "olive": paint("modveh_olive", (0.15, 0.165, 0.075), (0.1, 0.112, 0.05), scale=5, roughness=0.6),
            "olive_dark": paint("modveh_olive_dark", (0.1, 0.11, 0.055), (0.065, 0.072, 0.036), scale=6, roughness=0.66),
            "grime": paint("modveh_grime", (0.33, 0.31, 0.23), (0.22, 0.2, 0.15), scale=9, roughness=0.9),
            "track": paint("modveh_track", (0.24, 0.22, 0.2), (0.13, 0.12, 0.11), scale=12, roughness=0.6, metallic=0.4),
            "worn": paint("modveh_worn_steel", (0.5, 0.49, 0.47), (0.32, 0.31, 0.3), scale=12, roughness=0.35, metallic=0.75),
            "rubber": paint("modveh_rubber", (0.085, 0.085, 0.09), (0.045, 0.045, 0.05), scale=8, roughness=0.75),
            "steel": paint("modveh_gun_steel", (0.2, 0.21, 0.22), (0.11, 0.12, 0.13), scale=8, roughness=0.4, metallic=0.6),
            "black": paint("modveh_black", (0.09, 0.09, 0.1), (0.05, 0.05, 0.055), scale=8, roughness=0.5, metallic=0.3),
            "bore": paint("modveh_bore", (0.02, 0.02, 0.02), (0.01, 0.01, 0.01), roughness=0.7),
            "canvas": paint("modveh_canvas", (0.3, 0.28, 0.17), (0.2, 0.19, 0.11), scale=12),
            "khaki": paint("modveh_khaki", (0.42, 0.37, 0.24), (0.3, 0.26, 0.16), scale=12),
            "glass": paint("modveh_glass", (0.15, 0.22, 0.27), (0.08, 0.11, 0.14), scale=4, roughness=0.12, metallic=0.4),
            "lens": paint("modveh_lens", (0.86, 0.86, 0.8), (0.7, 0.7, 0.64), scale=4, roughness=0.12),
            "red": paint("modveh_tail_red", (0.62, 0.08, 0.06), (0.42, 0.05, 0.04), scale=4, roughness=0.3),
            "brass": paint("modveh_brass", (0.86, 0.66, 0.3), (0.6, 0.42, 0.16), scale=8, roughness=0.3, metallic=0.75),
            "raft": paint("modveh_raft", (0.4, 0.42, 0.37), (0.28, 0.3, 0.26), scale=5, roughness=0.55, metallic=0.2),
            "deck": paint("modveh_deck", (0.27, 0.28, 0.27), (0.18, 0.19, 0.18), scale=24, roughness=0.9),
            "foam": paint("modveh_foam", (0.93, 0.96, 0.98), (0.76, 0.85, 0.9), scale=9, roughness=0.6),
            "froth": _froth("modveh_froth", (0.95, 0.97, 0.98)),
            "smoke": _haze("modveh_gun_smoke", (0.84, 0.82, 0.78), (0.58, 0.57, 0.55)),
            "dust": _haze("modveh_dust", (0.74, 0.67, 0.54), (0.5, 0.45, 0.35)),
            "exhaust": _haze("modveh_exhaust", (0.36, 0.36, 0.37), (0.18, 0.18, 0.19)),
            "flash": _glow("modveh_flash", (1.0, 0.45, 0.06), 2.2),
            "halo": _halo("modveh_flash_halo", (1.0, 0.38, 0.04), 1.3),
            "flash_core": _glow("modveh_flash_core", (1.0, 0.92, 0.7), 20.0),
        }
    )
    return m


# Shapes ------------------------------------------------------------------------


def _disc(mb, r, y0, y1, mat, x=0.0, z=0.0, segs=24, r1=None):
    """A short cylinder about Y from y0 to y1, centred on (x, z), with the
    radius `r` at y0 and `r1` at y1."""
    r1 = r if r1 is None else r1
    mb.loft(
        [[(x + rr * math.sin(TAU * k / segs), y, z + rr * math.cos(TAU * k / segs)) for k in range(segs)] for y, rr in ((y0, r), (y1, r1))],
        mat,
    )


def _band(mb, r_in, r_out, y0, y1, mat, segs=32, x=0.0, z=0.0):
    """A flat band round the Y axis (a tyre, a rim)."""
    rings = []
    for k in range(segs + 1):
        a = TAU * k / segs
        s, c = math.sin(a), math.cos(a)
        rings.append([(x + r * s, y, z + r * c) for r, y in ((r_in, y0), (r_out, y0), (r_out, y1), (r_in, y1))])
    mb.loft(rings, mat, smooth=True, cap=False)


def _tyre(mb, r, y0, y1, mat, segs=36, bead=0.06):
    """A rubber tyre round the Y axis: rounded shoulders on a flat tread."""
    w = y1 - y0
    sh = min(0.018, w * 0.2)
    rings = []
    for k in range(segs + 1):
        a = TAU * k / segs
        s, c = math.sin(a), math.cos(a)
        sec = [(r - bead, y0), (r - sh, y0), (r, y0 + sh), (r, y1 - sh), (r - sh, y1), (r - bead, y1)]
        rings.append([(rr * s, y, rr * c) for rr, y in sec])
    mb.loft(rings, mat, smooth=True, cap=False)


def _prism(mb, profile, y0, y1, mat):
    """The convex outline `profile` ((x, z) points in order) standing from
    y0 to y1."""
    mb.loft([[(x, y0, z) for x, z in profile], [(x, y1, z) for x, z in profile]], mat)


def _round_rect(front, rear, half, n=2.4, segs=32):
    """A rounded oblong in plan (x, y): `front` ahead of the centre, `rear`
    behind it, `half` to either side, squarer as `n` grows."""
    pts = []
    for k in range(segs):
        a = TAU * k / segs
        c, s = math.cos(a), math.sin(a)
        x = (front if c >= 0 else rear) * math.copysign(abs(c) ** (2.0 / n), c)
        pts.append((x, half * math.copysign(abs(s) ** (2.0 / n), s)))
    return pts


def _lofted_shell(mb, levels, mat, n=2.4, segs=32, smooth=True):
    """A rounded casting through plan outlines at heights: `levels` is
    (z, front, rear, half) from the bottom up."""
    rings = [[(x, y, z) for x, y in _round_rect(f, r, h, n, segs)] for z, f, r, h in levels]
    mb.loft(rings, mat, smooth=smooth)


def _shell_band(mb, levels, z0, z1, mat, a0, a1, n=2.4, out=1.008, segs=32):
    """A painted band on a `_lofted_shell` (of `segs` sides) between heights
    z0 and z1, from angle a0 round to a1 (0 is straight ahead,
    counter-clockwise), its corners on the shell's own so no facet shows
    through."""

    def size(z):
        for (za, *pa), (zb, *pb) in zip(levels, levels[1:]):
            if za <= z <= zb:
                f = (z - za) / (zb - za)
                return [p + (q - p) * f for p, q in zip(pa, pb)]
        return list(levels[-1][1:])

    def point(z, a, k):
        fr, re, hf = size(z)
        c, s = math.cos(a), math.sin(a)
        x = (fr if c >= 0 else re) * math.copysign(abs(c) ** (2.0 / n), c)
        y = hf * math.copysign(abs(s) ** (2.0 / n), s)
        return (x * k, y * k, z)

    rings = []
    for i in range(math.ceil(a0 / TAU * segs), math.floor(a1 / TAU * segs) + 1):
        a = TAU * i / segs
        rings.append([point(z0, a, out), point(z1, a, out), point(z1, a, 0.99), point(z0, a, 0.99)])
    mb.loft(rings, mat)


def _copies(src, count, parent):
    """`src` and count - 1 more objects sharing its mesh."""
    objs = [src]
    for _ in range(count - 1):
        o = src.copy()
        bpy.context.scene.collection.objects.link(o)
        o.parent = parent
        objs.append(o)
    return objs


def _hide_tree(objs, hidden):
    """Hide objects and everything under them (hiding a parent doesn't hide
    its children)."""
    for o in objs:
        for obj in (o, *o.children_recursive):
            obj.hide_render = hidden


# Kit ---------------------------------------------------------------------------


def _jerrycan(mb, m, at, rot=0.0, mat=None):
    """A jerrycan standing at `at`, its handles on top, turned `rot` about Z."""
    turn = Euler((0, 0, rot)).to_matrix()
    c = Vector(at)
    mat = mat or m["olive_dark"]

    def p(x, y, z):
        return tuple(c + turn @ Vector((x, y, z)))

    mb.box(p(0, 0, 0.07), (0.05, 0.1, 0.14), mat, rot=(0, 0, rot))
    for dx in (-0.016, 0.0, 0.016):
        mb.box(p(dx, -0.012, 0.148), (0.008, 0.06, 0.016), mat, rot=(0, 0, rot))
    mb.box(p(0, 0.035, 0.15), (0.02, 0.02, 0.022), m["black"], rot=(0, 0, rot))  # spout
    mb.box(p(0.026, 0, 0.07), (0.003, 0.07, 0.1), mat, rot=(0, 0, rot))  # a pressed panel on its face


def _bag(m, parent, at, size, seed, mat=None):
    """A stuffed canvas kitbag."""
    o = sphere(1.0, at, mat or m["canvas"], scale=size, subdiv=2, parent=parent)
    lumpy(o, strength=0.012, size=0.06, seed=seed)
    return o


def _roll(m, parent, at, length, r, mat=None):
    """A rolled tarpaulin along Y, tied twice."""
    o = cylinder(r, length, at, mat or m["khaki"], verts=14, rot=(math.pi / 2, 0, 0), parent=parent)
    for dy in (-length * 0.3, length * 0.3):
        ring(r + 0.002, 0.005, (at[0], at[1] + dy, at[2]), m["black"], rot=(math.pi / 2, 0, 0), parent=parent, segments=14)
    return o


def _headlight(m, parent, at, guard=True):
    """A headlamp facing +X in a wire guard."""
    x, y, z = at
    cylinder(0.026, 0.035, (x, y, z), m["olive_dark"], verts=14, rot=(0, math.pi / 2, 0), parent=parent)
    cylinder(0.021, 0.004, (x + 0.018, y, z), m["lens"], verts=14, rot=(0, math.pi / 2, 0), parent=parent)
    if guard:
        mb = MeshBuilder("guard")
        mb.tube([(x - 0.01, y - 0.034, z - 0.03), (x + 0.03, y - 0.034, z - 0.02), (x + 0.035, y - 0.034, z + 0.03), (x - 0.01, y - 0.034, z + 0.04)], 0.004, m["black"], sides=5)
        mb.tube([(x - 0.01, y + 0.034, z - 0.03), (x + 0.03, y + 0.034, z - 0.02), (x + 0.035, y + 0.034, z + 0.03), (x - 0.01, y + 0.034, z + 0.04)], 0.004, m["black"], sides=5)
        mb.tube([(x + 0.035, y - 0.034, z + 0.03), (x + 0.035, y + 0.034, z + 0.03)], 0.004, m["black"], sides=5)
        mb.finish(parent=parent)


def _dischargers(m, parent, at, side, tubes=4, tilt=0.6):
    """A rack of smoke grenade launchers on a turret's flank, their tubes
    pointing forward, up and out."""
    x, y, z = at
    box((0.08, 0.03, 0.06), (x, y, z), m["olive_dark"], parent=parent)
    d = Vector((0.55, side * 0.55, tilt)).normalized()
    rot = _toward(d)
    for k in range(tubes):
        dx = (k % 2 - 0.5) * 0.034
        dz = (k // 2 - 0.5) * 0.032 + 0.01
        c = Vector((x + dx, y + side * 0.02, z + dz)) + d * 0.025
        cylinder(0.013, 0.07, tuple(c), m["olive"], verts=10, rot=rot, parent=parent)
        cylinder(0.009, 0.004, tuple(c + d * 0.036), m["bore"], verts=8, rot=rot, parent=parent)


# Smoke, dust and foam ----------------------------------------------------------


class _Exhaust:
    """Diesel exhaust puffing from outlets and drifting along `direction`,
    rising and thinning; it loops with the animation."""

    def __init__(self, m, parent, outlets, direction, per=9, seed=7):
        self.outlets = [Vector(o) for o in outlets]
        self.dir = Vector(direction).normalized()
        self.per = per
        self.smoke = _Smoke(parent, m["exhaust"], per * len(self.outlets), seed=seed, lumps=0.3)

    def pose(self, t, strength, drift=0.35, rise=0.3, size=1.0):
        if strength <= 0.0:
            self.smoke.clear()
            return
        n = self.per
        for j, o in enumerate(self.outlets):
            for i in range(n):
                age = (t + (i + 0.37 * j) / n) % 1.0
                at = o + self.dir * (0.02 + drift * age**0.8) + Vector((0.0, 0.0, rise * age**1.2))
                at.y += 0.07 * math.sin(i * 2.4 + t * math.tau) * age
                radius = size * (0.019 + 0.093 * age**0.8)
                alpha = 0.55 * strength * _smooth(age / 0.12) * (1.0 - age) ** 1.6
                self.smoke.put(j * n + i, at, radius, alpha)


class _Dust:
    """Dust a gun's blast throws up off the ground: puffs bursting out from
    under the muzzle, swelling, rising a little and settling away."""

    def __init__(self, m, parent, centre, reach, count=13, seed=5, arc=2.7):
        rng = random.Random(seed)
        self.centre = Vector(centre)
        self.smoke = _Smoke(parent, m["dust"], count, seed=seed, lumps=0.34)
        self.plan = []
        for i in range(count):
            a = -arc / 2 + arc * (i + rng.uniform(0.2, 0.8)) / count
            d = Vector((math.cos(a), math.sin(a), 0.0)) * reach * rng.uniform(0.5, 1.0)
            self.plan.append((d, reach * rng.uniform(0.18, 0.28), rng.uniform(0.0, 0.05), rng.uniform(0.55, 0.75)))

    def pose(self, t):
        if t is None:
            self.smoke.clear()
            return
        for i, (d, r1, delay, life) in enumerate(self.plan):
            age = t - delay + 0.03
            if age <= 0.0:
                self.smoke.put(i, self.centre, 0.0, 0.0)
                continue
            out = 1.0 - math.exp(-age / 0.1)
            at = self.centre + d * out + Vector((0.0, 0.0, r1 * 0.25 + 0.1 * age))
            radius = r1 * (0.35 + 0.65 * out) * (1.0 + 0.6 * age)
            alpha = 0.6 * _smooth(age / 0.08) * max(0.0, 1.0 - age / life) ** 1.3
            self.smoke.put(i, at, radius, alpha, shape=(1.35, 1.35, 0.6))


def _waterline(mb, outline, mat, inner=0.012, outer=0.035):
    """A ring of foam where a hull meets the water: `outline` is the hull's
    (x, y) outline at the water, closed, counter-clockwise."""
    n = len(outline)
    rings = []
    for k in range(n + 1):
        p = Vector((*outline[k % n], 0.0))
        a = Vector((*outline[(k - 1) % n], 0.0))
        b = Vector((*outline[(k + 1) % n], 0.0))
        d = (b - a).normalized()
        out = Vector((d.y, -d.x, 0.0))
        rings.append([tuple(p - out * inner), tuple(p + out * outer), tuple(p + out * outer + Vector((0, 0, 0.006))), tuple(p - out * inner + Vector((0, 0, 0.009)))])
    mb.loft(rings, mat, smooth=True, cap=False)


class _Wake:
    """Foam of a craft under way, as soft flat patches on the water: a wave
    pushed up at the bow and peeling back along both sides, and the wash of
    its drives (`jets`: (x, y) of each) streaming aft."""

    ROW = 6

    def __init__(self, m, parent, bow, stern, half, jets, push=0.14, peel=0.5, wash=0.32, seed=31):
        self.bow, self.stern, self.half, self.jets, self.push = bow, stern, half, jets, push
        self.peel, self.wash = peel, wash
        self.foam = _Smoke(parent, m["froth"], 1 + self.ROW * (2 + len(jets)), seed=seed, flat=True)

    def pose(self, t):
        foam, n, z = self.foam, self.ROW, 0.004
        foam.put(0, (self.bow + 0.03, 0.0, z), self.push, 1.0, (0.8, self.half / self.push * 1.05, 1.0))
        i = 1
        for k in range(n):
            q = (k + t) / n
            fade = _smooth(q / 0.12) * (1.0 - q) ** 1.2
            x = self.bow - 0.02 - self.peel * q
            for sgn in (1, -1):
                y = sgn * (self.half + 0.02 + 0.15 * q)
                foam.put(i, (x, y, z), 0.06 + 0.05 * q, fade, (2.0, 0.8, 1.0))
                i += 1
            for jx, jy in self.jets:
                x = jx - 0.06 - self.wash * q
                foam.put(i, (x, jy * (1.0 + 0.2 * q), z), 0.06 + 0.06 * q, fade, (1.7, 1.0, 1.0))
                i += 1

    def clear(self):
        self.foam.clear()


def _shorten(smoke, k):
    """A `_ShotSmoke` whose puffs blow out only `k` as far."""
    smoke.plan = [(d, reach * k, *rest) for d, reach, *rest in smoke.plan]
    return smoke


class _Blast:
    """A gun's shot: the flash at the muzzle (on the barrel, so it rides
    back with it), the smoke blown out along the bore and, with a muzzle
    brake, out to the sides, and the dust kicked up off the ground."""

    def __init__(self, m, gun, muzzle, mount, at, axis, size, seed, brake=0.0, dust=None, reach=0.5, fire=1.0):
        """`gun` carries the flash at `muzzle` (its coordinates, firing
        along its +X); `mount` holds the smoke at `at` going `axis` (its
        coordinates); `dust` is (parent, centre, reach) or None; `fire`
        swells the flash about the bore without lengthening it. The smoke
        billows out only `reach` as far as `_ShotSmoke` would blow it:
        every frame of the attack is cropped to the furthest puff, so a
        cloud hanging round the muzzle keeps the sheet small."""
        self.flash = _flash(m, gun, muzzle, (1.0, 0.0, 0.0), size)
        self.flash[0].parent.scale = (fire, fire, 1.0)
        if brake:
            # The brake throws fire out to both sides, and a little back.
            holder = empty("brake_flash", muzzle, parent=gun)
            for sgn in (1, -1):
                d = Vector((-0.15, sgn, 0.12)).normalized()
                for ln, r, mat in ((0.2, 0.05, m["flash"]), (0.15, 0.034, m["flash_core"])):
                    ln, r = ln * brake, r * brake
                    o = cylinder(r, ln, tuple(d * (ln / 2 - 0.02 * brake)), mat, verts=12, radius_top=0.003, rot=_toward(d), parent=holder)
                    self.flash.append(_quiet(o))
                self.flash.append(_quiet(sphere(0.07 * brake, tuple(d * 0.03 * brake), m["halo"], scale=(1.0, 1.0, 1.0), subdiv=2, parent=holder)))
        for p in self.flash:
            p.hide_render = True
        self.smoke = _shorten(_ShotSmoke(mount, m["smoke"], at, axis, size, seed=seed), reach)
        self.side = None
        if brake:
            axis = Vector(axis).normalized()
            side = axis.cross(Vector((0, 0, 1))).normalized()
            self.side = []
            for sgn in (1, -1):
                s = _ShotSmoke(mount, m["smoke"], at, side * sgn + axis * 0.15, size * 0.5 * brake, count=5, seed=seed + 3 + sgn)
                self.side.append(_shorten(s, reach))
        self.dust = _Dust(m, dust[0], dust[1], dust[2], seed=seed + 11) if dust else None

    def pose(self, t, back=0.0, flash=None):
        """`t` into the attack loop (0 the shot), the barrel `back` from its
        rest; None clears it."""
        shown = t is not None and (t < 0.06 if flash is None else flash)
        _show(self.flash, shown)
        self.smoke.shot(t, back)
        for s in self.side or ():
            s.shot(t, back)
        if self.dust is not None:
            self.dust.pose(t)


# Running gear ------------------------------------------------------------------


class _Loop:
    """The path a track's links follow in side view (x, z): round the
    outside of its wheels, given clockwise from the front road wheel
    (bottom run toward -X, top run toward +X), as (cx, cz, radius) of each
    link centre line's circle."""

    def __init__(self, circles):
        n = len(circles)
        normals = []
        for i in range(n):
            (ax, az, ar), (bx, bz, br) = circles[i], circles[(i + 1) % n]
            dx, dz = bx - ax, bz - az
            ln = math.hypot(dx, dz)
            ux, uz = dx / ln, dz / ln
            vx, vz = -uz, ux  # the outside, to the left going clockwise
            a = (ar - br) / ln
            b = math.sqrt(max(0.0, 1.0 - a * a))
            normals.append((a * ux + b * vx, a * uz + b * vz))
        pts = []
        for i in range(n):
            (ax, az, ar), (bx, bz, br) = circles[i], circles[(i + 1) % n]
            nx, nz = normals[i]
            pts.append((ax + ar * nx, az + ar * nz))
            pts.append((bx + br * nx, bz + br * nz))
            a0 = math.atan2(nz, nx)
            a1 = math.atan2(*reversed(normals[(i + 1) % n]))
            sweep = (a0 - a1) % TAU
            steps = max(1, int(sweep / 0.05))
            for k in range(1, steps):
                a = a0 - sweep * k / steps
                pts.append((bx + br * math.cos(a), bz + br * math.sin(a)))
        self.pts = pts
        self.cum = [0.0]
        for p, q in zip(pts, pts[1:] + pts[:1]):
            self.cum.append(self.cum[-1] + math.hypot(q[0] - p[0], q[1] - p[1]))
        self.length = self.cum[-1]

    def at(self, s):
        s %= self.length
        i = min(bisect.bisect_right(self.cum, s) - 1, len(self.pts) - 1)
        p, q = self.pts[i], self.pts[(i + 1) % len(self.pts)]
        seg = self.cum[i + 1] - self.cum[i]
        f = (s - self.cum[i]) / seg if seg > 1e-9 else 0.0
        return p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f


class _Running:
    """A tracked vehicle's running gear, both sides: road wheels in pairs of
    rubber-tyred discs, a toothed drive sprocket, an idler, return rollers
    and a track of steel links (each a shoe with a grouser outside and a
    guide horn inside, one mesh shared by all) carried round them.

    One cycle is a full road wheel revolution. Choose the link count
    so that a whole number of links travels that far, to within a
    fraction of a pixel. The exact link travel drives the sheet."""

    LIFT = 0.008  # the grousers under the bottom run

    def __init__(self, m, parent, road_x, road_r, track_y, width, sprocket, idler, rollers, pitch=0.06, link_t=0.022, teeth=12):
        self.m, self.parent = m, parent
        self.y, self.width = track_y, width
        lift = self.LIFT
        self.wheel_z = wz = lift + link_t + road_r
        rc = road_r + link_t / 2
        r_s = teeth * pitch / TAU
        sx, sz = sprocket
        ix, iz, ir = idler
        ends = sorted([(sx, sz, r_s), (ix, iz, ir + link_t / 2)])
        self.loop = _Loop([(max(road_x), wz, rc), (min(road_x), wz, rc), ends[0], ends[-1]])
        circumference = TAU * road_r
        self.advance = round(circumference / pitch)
        count = round(self.loop.length * self.advance / circumference)
        self.spacing = self.loop.length / count
        self.wheels = []  # (empty, turn a cycle)
        self.travel = self.advance * self.spacing
        self.marks = []
        for side in (1, -1):
            for x in road_x:
                hub = self._road_wheel((x, side * track_y, wz), road_r, side)
                self.wheels.append((hub, TAU))
                self.marks.append(scuff(hub, side * .088, road_r, offset=x * 4.))
            hub = self._sprocket((sx, side * track_y, sz), r_s, side, teeth)
            self.wheels.append((hub, self.advance * TAU / teeth))
            hub = self._idler((ix, side * track_y, iz), ir, side)
            self.wheels.append((hub, self._whole(self.travel / ir, 6)))
            for x in rollers:
                top = self._top_z(x) - link_t / 2
                self._roller((x, side * track_y, top - 0.034), 0.034, side)
        self.links = self._links(count, link_t)
        self._shoe_marks(max(road_x) - min(road_x), count)
        self.run(0.0)

    @staticmethod
    def _whole(turn, repeats):
        """`turn` rounded to a whole number (at least one) of a wheel's
        repeats, so the loop joins up."""
        period = TAU / repeats
        return max(1, round(turn / period)) * period

    def _top_z(self, x):
        """The height of the link centre line on the top run at x."""
        pts = self.loop.pts
        for (px, pz), (qx, qz) in zip(pts, pts[1:] + pts[:1]):
            if min(pz, qz) > self.wheel_z and min(px, qx) <= x <= max(px, qx) and qx != px:
                return pz + (qz - pz) * (x - px) / (qx - px)
        return max(pz for _, pz in pts)

    def _road_wheel(self, at, r, side, gap=0.05, w=0.068):
        m = self.m
        hub = empty("road_wheel", at, parent=self.parent)
        mb = MeshBuilder("road_wheel")
        for dy in (-gap, gap):
            _disc(mb, r - 0.022, dy - w / 2 + 0.004, dy + w / 2 - 0.004, m["olive"], segs=28)
            _band(mb, r - 0.026, r, dy - w / 2, dy + w / 2, m["rubber"], segs=32)
        # The outer face: a dished disc with eight lightening holes, a hub
        # with eight nuts and a cap.
        face = side * (gap + w / 2 - 0.004)
        _disc(mb, r - 0.03, face, face + side * 0.006, m["olive"], segs=28, r1=r * 0.5)
        for k in range(8):
            a = TAU * (k + 0.5) / 8
            _disc(mb, 0.014, face + side * 0.004, face + side * 0.006, m["black"], x=math.sin(a) * r * 0.58, z=math.cos(a) * r * 0.58, segs=10)
        _disc(mb, r * 0.32, face, face + side * 0.018, m["olive_dark"], segs=18)
        for k in range(8):
            a = TAU * k / 8
            mb.box((math.sin(a) * r * 0.22, face + side * 0.021, math.cos(a) * r * 0.22), (0.011, 0.008, 0.011), m["black"], rot=(0, a, 0))
        _disc(mb, r * 0.12, face + side * 0.018, face + side * 0.03, m["worn"], segs=12, r1=r * 0.08)
        mb.finish(parent=hub)
        return hub

    def _sprocket(self, at, r, side, teeth):
        m = self.m
        hub = empty("sprocket", at, parent=self.parent)
        mb = MeshBuilder("sprocket")
        for dy in (-0.056, 0.056):
            _disc(mb, r - 0.016, dy - 0.016, dy + 0.016, m["olive_dark"], segs=36)
            for k in range(teeth):
                a = TAU * (k + 0.5) / teeth
                rr = r - 0.006
                mb.box((math.sin(a) * rr, dy, math.cos(a) * rr), (0.024, 0.03, 0.03), m["worn"], rot=(0, a, 0))
        face = side * 0.072
        _disc(mb, r * 0.45, face - side * 0.02, face + side * 0.02, m["olive"], segs=24, r1=r * 0.38)
        for k in range(12):
            a = TAU * k / 12
            mb.box((math.sin(a) * r * 0.3, face + side * 0.022, math.cos(a) * r * 0.3), (0.012, 0.01, 0.012), m["black"], rot=(0, a, 0))
        _disc(mb, r * 0.16, face + side * 0.02, face + side * 0.036, m["worn"], segs=12, r1=r * 0.1)
        mb.finish(parent=hub)
        return hub

    def _idler(self, at, r, side, gap=0.05, w=0.06):
        m = self.m
        hub = empty("idler", at, parent=self.parent)
        mb = MeshBuilder("idler")
        for dy in (-gap, gap):
            _disc(mb, r, dy - w / 2, dy + w / 2, m["olive_dark"], segs=28)
            _band(mb, r - 0.012, r + 0.002, dy - w / 2, dy + w / 2, m["worn"], segs=28)
        face = side * (gap + w / 2)
        for k in range(6):
            a = TAU * (k + 0.5) / 6
            _disc(mb, 0.017, face, face + side * 0.003, m["black"], x=math.sin(a) * r * 0.56, z=math.cos(a) * r * 0.56, segs=10)
        _disc(mb, r * 0.3, face, face + side * 0.02, m["olive"], segs=16)
        _disc(mb, r * 0.12, face + side * 0.02, face + side * 0.032, m["worn"], segs=10)
        mb.finish(parent=hub)
        return hub

    def _roller(self, at, r, side):
        m = self.m
        mb = MeshBuilder("roller")
        x, y, z = at
        for dy in (-0.05, 0.05):
            _disc(mb, r, y + dy - 0.03, y + dy + 0.03, m["rubber"], x=x, z=z, segs=16)
        _disc(mb, 0.016, y - side * 0.1, y + side * 0.08, m["olive_dark"], x=x, z=z, segs=10)
        mb.finish(parent=self.parent)

    def _links(self, count, t):
        m = self.m
        w = self.width
        mb = MeshBuilder("track_link")
        sp = self.spacing
        mb.box((0, 0, 0), (sp * 0.84, w, t), m["track"])
        mb.box((sp * 0.08, 0, t / 2 + 0.004), (0.016, w * 0.92, 0.008), m["worn"])  # grouser
        for sy in (-1, 1):
            mb.box((sp / 2, sy * (w / 2 + 0.004), 0), (0.022, 0.012, t * 0.95), m["worn"])  # end connectors
        mb.box((0, 0, -t / 2 - 0.013), (0.022, 0.022, 0.026), m["track"])  # guide horn
        src = mb.finish(parent=self.parent)
        links = _copies(src, 2 * count, self.parent)
        return links

    def _shoe_marks(self, base, count):
        # Individual shoes can cross a whole pixel between samples. Pick
        # out a run of three worn connectors once per wheel revolution.
        # Wrap the pattern on the hidden upper return, where it fades out.
        mid = (base + self.loop.length) / 2
        seam = round((mid - self.travel / 2) / self.spacing)
        self.connectors = []
        for i in range(count):
            if (i - seam) % count % self.advance >= 3:
                continue
            for side, j in ((1, i), (-1, i + count)):
                link = self.links[j]
                mark = box((.9 * self.spacing, .015, .032),
                           (0, side * (self.width / 2 + .01), 0),
                           self.m["lens"], parent=link, bevel=False)
                mark.hide_render = True
                self.marks.append(mark)
                self.connectors.append((mark, link))

    def run(self, t):
        count = len(self.links) // 2
        sp = self.spacing
        for i in range(count):
            s = (i + self.advance * t) * sp
            x0, z0 = self.loop.at(s - sp / 2)
            x1, z1 = self.loop.at(s + sp / 2)
            loc = ((x0 + x1) / 2, (z0 + z1) / 2)
            ang = math.atan2(-(z1 - z0), x1 - x0)
            for k, side in enumerate((1, -1)):
                link = self.links[i + k * count]
                link.location = (loc[0], side * self.y, loc[1])
                link.rotation_euler = (0, ang, 0)
        for mark, link in self.connectors:
            mark.scale = (_smooth((self.wheel_z + .06 - link.location.z) / .09),) * 3
        for hub, turn in self.wheels:
            hub.rotation_euler = (0, turn * t, 0)

    def still(self):
        self.run(0.0)


def _tank_shot(hull, pivot, t, recoil, pitch, settle):
    """The buffer arrests the barrel before the sprung hull reaches the
    top of its arc. One shallow rebound, then ease back into battery.
    """
    rock = pitch * _keyframes([(0., -.08), (.135, -1.), (.35, .25), (.55, -.07), (.75, 0.)], t)
    _tilt_about(hull, rock, pivot)
    # Load the rear springs without translating the tracks.
    hull.location.z += .45 * rock
    return recoil * _keyframes([(0., .17), (.0625, 1.), (.16, .96), (settle, 0.)], t)


# The ferry ---------------------------------------------------------------------


class _Ferry:
    """A powered pontoon ferry for tanks, trucks and guns: bays of steel
    pontoon with a non-skid deck between kerbs, a team stripe along each
    side, a ramp folded up at the bow, two drive units at the stern and a
    team pennant on a staff. Its deck is at `DECK`; it floats on the water
    line, a holdout disc hiding what is below. `pose(t)` bobs it under way,
    with its bow wave and wash."""

    DECK = 0.15

    def __init__(self, m, parent, length=2.5, beam=1.26, x0=-0.07):
        self.root = f = empty("ferry", parent=parent)
        self.parts = [f]
        L, B, D = length, beam, self.DECK
        xb, xs = x0 + L / 2, x0 - L / 2
        self.bow, self.stern = xb, xs
        mb = MeshBuilder("ferry")
        # The pontoons: raked under the bow and the stern.
        bow_rake, stern_rake = ((xb - 0.16, -0.14), (xb, D - 0.04)), ((xs + 0.14, -0.14), (xs, D - 0.06))
        _prism(mb, [stern_rake[0], bow_rake[0], *bow_rake[1:], (xb, D), (xs, D), stern_rake[1]], -B / 2, B / 2, m["raft"])
        # Seams between the bays, down the sides and across the deck.
        bays = 6
        for k in range(1, bays):
            x = xs + L * k / bays
            for sgn in (1, -1):
                mb.box((x, sgn * (B / 2 + 0.002), D / 2 - 0.03), (0.012, 0.006, D + 0.04), m["black"])
            mb.box((x, 0, D + 0.009), (0.014, B - 0.1, 0.004), m["black"])
        mb.box(((xs + xb) / 2, 0, D + 0.004), (L - 0.06, B - 0.08, 0.008), m["deck"])
        for sgn in (1, -1):
            # Kerbs, the team stripe, and a fender rope.
            mb.box(((xs + xb) / 2, sgn * (B / 2 - 0.03), D + 0.026), (L - 0.08, 0.04, 0.05), m["raft"])
            mb.box(((xs + xb) / 2, sgn * (B / 2 + 0.004), 0.065), (L - 0.5, 0.006, 0.05), m["team"])
            mb.tube([(xs + 0.25, sgn * (B / 2 + 0.012), D - 0.01), (xb - 0.3, sgn * (B / 2 + 0.012), D - 0.01)], 0.009, m["rope"], sides=6)
            for x in (xs + 0.12, xb - 0.12, (xs + xb) / 2):
                mb.box((x, sgn * (B / 2 - 0.09), D + 0.035), (0.04, 0.04, 0.05), m["black"])  # bollards
        # The bow ramps, one under each track, folded up.
        ramp = 0.22
        a = math.radians(35)
        for y0, y1 in ((-B / 2 + 0.08, -0.08), (0.08, B / 2 - 0.08)):
            p0 = (xb - 0.02, D)
            p1 = (xb - 0.02 + ramp * math.cos(a), D + ramp * math.sin(a))
            mb.hexa(
                [(p0[0], y0, p0[1]), (p1[0], y0, p1[1]), (p1[0], y1, p1[1]), (p0[0], y1, p0[1])]
                + [(p0[0] - 0.02, y0, p0[1] + 0.012), (p1[0] - 0.02, y0, p1[1] + 0.012), (p1[0] - 0.02, y1, p1[1] + 0.012), (p0[0] - 0.02, y1, p0[1] + 0.012)],
                m["raft"],
            )
            for j in range(4):
                u = (j + 0.5) / 4
                mb.box((p0[0] - 0.012 + (p1[0] - p0[0]) * u, (y0 + y1) / 2, p0[1] + 0.016 + (p1[1] - p0[1]) * u), (0.01, y1 - y0 - 0.02, 0.006), m["worn"], rot=(0, -a, 0))
        # The drive units at the stern: a housing on the deck, a leg into the water.
        self.jets = []
        for sgn in (1, -1):
            y = sgn * 0.4
            mb.box((xs + 0.13, y, D + 0.07), (0.2, 0.16, 0.12), m["olive_dark"])
            mb.box((xs + 0.13, y, D + 0.135), (0.18, 0.14, 0.012), m["raft"])
            mb.tube([(xs + 0.06, y + sgn * 0.05, D + 0.12), (xs + 0.06, y + sgn * 0.05, D + 0.24)], 0.012, m["black"], sides=8)  # exhaust
            mb.box((xs - 0.03, y, D - 0.02), (0.08, 0.07, 0.08), m["olive_dark"])
            mb.tube([(xs - 0.05, y, D - 0.03), (xs - 0.05, y, -0.22)], 0.024, m["olive_dark"], sides=10)
            self.jets.append((xs - 0.05, y))
        mb.finish(parent=f)
        # The pennant, on a staff at the stern.
        sx = xs + 0.1
        cylinder(0.008, 0.46, (sx, 0.0, D + 0.23), m["black"], verts=6, parent=f)
        sphere(0.012, (sx, 0.0, D + 0.465), m["gold"], subdiv=1, parent=f)
        self.pennant = Streamer(m["team"], f, (sx, 0.0, D + 0.45), length=0.24, height=0.1, segments=4)
        # Foam where the pontoons meet the water.
        fb = MeshBuilder("ferry_foam")
        h = B / 2

        def at_water(rake):
            (x0, z0), (x1, z1) = rake
            return x0 + (x1 - x0) * -z0 / (z1 - z0)

        xw_b, xw_s = at_water(bow_rake), at_water(stern_rake)
        _waterline(fb, [(xw_s, -h), (xw_b, -h), (xw_b + 0.02, 0.0), (xw_b, h), (xw_s, h), (xw_s - 0.02, 0.0)], m["foam"], outer=0.04)
        foam = fb.finish(parent=parent)
        self.parts.append(foam)
        self.wake = _Wake(m, parent, xw_b, xw_s, h, self.jets, push=0.12)
        self.cut = water_cut(parent=parent)
        self.exhaust = _Exhaust(m, f, [(xs + 0.06, sgn * 0.45, D + 0.25) for sgn in (1, -1)], (-0.6, 0.0, 1.0), per=4, seed=19)

    def show(self, shown):
        _hide_tree(self.parts, not shown)
        self.cut.hide_render = not shown
        if not shown:
            self.wake.clear()
            self.exhaust.pose(0.0, 0.0)

    def carry(self, load, anim, t):
        """Keep the load fixed to the deck as it pitches and rolls."""
        self.show(anim == "row")
        if anim == "row":
            self.pose(t)
            load.location = self.root.matrix_basis @ Vector((0, 0, self.DECK + .008))
            load.rotation_euler = self.root.rotation_euler
        else:
            load.location = (0, 0, 0)
            load.rotation_euler = (0, 0, 0)

    def pose(self, t):
        """Under way: bobbing, the wake running, the pennant streaming.
        Returns the deck's lift and pitch, for what rides on it."""
        bob = 0.008 * math.sin(TAU * t)
        pitch = -0.006 * math.cos(TAU * t)
        self.root.location = (0.0, 0.0, bob)
        self.root.rotation_euler = (0.004 * math.sin(TAU * t + 0.8), pitch, 0.0)
        self.wake.pose(t)
        self.pennant.pose(t, amp=0.16, droop=-0.04)
        self.exhaust.pose(t, 0.5, drift=0.45, rise=0.22)
        return bob, pitch


# Vehicles ----------------------------------------------------------------------


class _Vehicle:
    """A root that turns to face, and the materials."""

    def __init__(self, name):
        self.m = _mats()
        self.root = empty(name)

    def face(self, direction):
        """Direction index 0..7, counter-clockwise from +X in 45 degree steps."""
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)


class Tank(_Vehicle):
    """A medium tank about two tiles long, its gun toward +X.

    The ride (`ride`) carries the running gear and the hull, and is lifted
    onto the ferry for `row`; the hull rocks on its suspension over the
    tracks; the turret holds the cradle, and the barrel (`gun`) slides back
    through the mantlet as it fires."""

    TURRET = (-0.1, 0.0, 0.535)
    TRUNNION = (0.42, 0.0, 0.11)  # in the turret
    BARREL = 1.16  # trunnion to muzzle
    RECOIL = 0.13
    ROCK = (-0.72, 0.0, 0.3)  # what the hull rocks about as it fires
    TURRET_LEVELS = [
        (0.0, 0.44, 0.47, 0.35),
        (0.03, 0.47, 0.5, 0.375),
        (0.12, 0.48, 0.52, 0.385),
        (0.17, 0.45, 0.51, 0.37),
        (0.21, 0.36, 0.46, 0.32),
        (0.235, 0.23, 0.34, 0.21),
    ]

    def __init__(self):
        super().__init__("tank")
        m = self.m
        self.ride = empty("ride", parent=self.root)
        self.gear = _Running(
            m,
            self.ride,
            road_x=(-0.7, -0.42, -0.14, 0.14, 0.42, 0.7),
            road_r=0.115,
            track_y=0.38,
            width=0.2,
            sprocket=(-0.9, 0.25),
            idler=(0.92, 0.24, 0.1),
            rollers=(-0.45, 0.0, 0.45),
        )
        self.roll_distance = self.gear.travel
        self.road_marks = self.gear.marks
        self.hull = empty("hull", parent=self.ride)
        self._build_hull()
        self.turret = empty("turret", self.TURRET, parent=self.hull)
        self._build_turret()
        muzzle = Vector(self.TRUNNION) + Vector((self.BARREL, 0, 0))
        self.blast = _Blast(
            m,
            self.gun,
            (self.BARREL + 0.005, 0, 0),
            self.turret,
            tuple(muzzle),
            (1, 0, 0),
            0.9,
            seed=7,
            dust=(self.root, (0.98, 0.0, 0.0), 0.36),
            reach=0.42,
            fire=1.6,
        )
        self.exhaust = _Exhaust(m, self.hull, [(-1.06, sgn * 0.36, 0.45) for sgn in (1, -1)], (-1.0, 0.0, 0.35), seed=13)
        self.ferry = _Ferry(m, self.root)
        self.pose("idle", 0.0)

    def _build_hull(self):
        m, h = self.m, self.hull
        mb = MeshBuilder("hull")
        # The lower hull between the tracks, and the upper hull over them
        # with a long sloping glacis and the engine deck behind.
        _prism(mb, [(-0.95, 0.12), (0.8, 0.12), (1.0, 0.32), (1.0, 0.41), (-1.0, 0.41), (-1.0, 0.2)], -0.27, 0.27, m["olive"])
        _prism(mb, [(-1.0, 0.4), (1.02, 0.4), (1.02, 0.43), (0.6, 0.535), (-0.86, 0.535), (-1.0, 0.47)], -0.49, 0.49, m["olive"])
        slope = math.atan2(0.105, 0.42)

        def glacis_z(x):
            return 0.43 + (1.02 - x) * 0.25

        # Mudguards over the idlers and flaps behind the sprockets.
        for sgn in (1, -1):
            y0, y1 = sgn * 0.28, sgn * 0.49
            mb.hexa(
                [(1.0, y0, 0.418), (1.12, y0, 0.385), (1.12, y1, 0.385), (1.0, y1, 0.418), (1.0, y0, 0.43), (1.12, y0, 0.397), (1.12, y1, 0.397), (1.0, y1, 0.43)],
                m["olive"],
            )
            mb.box((-1.035, sgn * 0.385, 0.35), (0.008, 0.2, 0.13), m["rubber"])
            mb.box((-1.03, sgn * 0.385, 0.43), (0.03, 0.21, 0.03), m["olive_dark"])
        # Bolted seam where the glacis meets the nose; lifting eyes.
        mb.box((1.02, 0, 0.415), (0.012, 0.98, 0.016), m["olive_dark"])
        for sgn in (1, -1):
            mb.box((0.66, sgn * 0.4, 0.54), (0.03, 0.012, 0.03), m["olive_dark"])
            mb.box((-0.84, sgn * 0.4, 0.54), (0.03, 0.012, 0.03), m["olive_dark"])
        # Spare track shoes on the glacis, and the team marking.
        for k in range(3):
            x = 0.92 - k * 0.07
            mb.box((x, 0.22, glacis_z(x) + 0.012), (0.05, 0.2, 0.02), m["track"], rot=(0, slope, 0))
            mb.box((x + 0.008, 0.22, glacis_z(x) + 0.025), (0.012, 0.18, 0.008), m["worn"], rot=(0, slope, 0))
        mb.box((0.84, -0.26, glacis_z(0.84) + 0.004), (0.31, 0.30, 0.004), m["team"], rot=(0, slope, 0))
        # The driver's hatch under the gun, with periscopes ahead of it.
        mb.box((0.47, 0.0, 0.545), (0.15, 0.2, 0.02), m["olive_dark"])
        mb.box((0.47, 0.11, 0.548), (0.04, 0.02, 0.02), m["black"])  # hinge
        for dy in (-0.06, 0.0, 0.06):
            mb.box((0.565, dy, 0.545), (0.022, 0.04, 0.024), m["olive_dark"])
            mb.box((0.577, dy, 0.548), (0.003, 0.032, 0.014), m["glass"])
        # The engine deck: two louvred grilles and access plates.
        for sgn in (1, -1):
            gy = sgn * 0.19
            mb.box((-0.7, gy, 0.542), (0.3, 0.26, 0.016), m["olive_dark"])
            for k in range(7):
                mb.box((-0.83 + k * 0.043, gy, 0.553), (0.012, 0.24, 0.01), m["black"])
            mb.box((-0.36, gy, 0.54), (0.16, 0.2, 0.012), m["olive"])
            mb.box((-0.36, gy + sgn * 0.06, 0.55), (0.04, 0.012, 0.012), m["black"])
        # The tail: exhausts, lamps, a bin with the team marking, jerrycans
        # in a rack and a towing pintle.
        for sgn in (1, -1):
            mb.box((-1.02, sgn * 0.36, 0.45), (0.05, 0.12, 0.07), m["black"])
            for k in range(3):
                mb.box((-1.046, sgn * 0.36, 0.43 + k * 0.02), (0.004, 0.1, 0.008), m["olive_dark"])
            mb.box((-1.005, sgn * 0.45, 0.49), (0.012, 0.03, 0.02), m["red"])
            _jerrycan(mb, m, (-1.05, sgn * 0.15, 0.22), rot=math.pi / 2)
            mb.box((-1.03, sgn * 0.15, 0.36), (0.03, 0.12, 0.012), m["black"])  # strap
        mb.box((-1.035, 0.0, 0.475), (0.06, 0.36, 0.1), m["olive"])
        mb.box((-1.066, 0.0, 0.475), (0.004, 0.36, 0.105), m["team"])
        mb.box((-1.03, 0.0, 0.18), (0.05, 0.06, 0.04), m["black"])
        # Kit on the track guards: tools on the left, bins and the tow cable
        # on the right.
        z = 0.535
        mb.tube([(-0.28, 0.44, z + 0.012), (0.08, 0.44, z + 0.012)], 0.009, m["wood"], sides=6)  # shovel
        mb.box((0.14, 0.44, z + 0.008), (0.12, 0.075, 0.008), m["olive_dark"])
        mb.tube([(0.14, 0.44, z + 0.014), (0.52, 0.44, z + 0.014)], 0.011, m["wood"], sides=6)  # pick
        mb.box((0.5, 0.44, z + 0.016), (0.022, 0.15, 0.018), m["steel"])
        mb.tube([(-0.82, 0.465, z + 0.008), (-0.36, 0.465, z + 0.008)], 0.007, m["steel"], sides=6)  # crowbar
        mb.tube([(-0.86, 0.41, z + 0.011), (-0.5, 0.41, z + 0.011)], 0.01, m["wood"], sides=6)  # sledge
        mb.box((-0.5, 0.41, z + 0.016), (0.04, 0.05, 0.03), m["steel"])
        for x in (-0.7, -0.2, 0.3):
            mb.box((x, 0.445, z + 0.006), (0.018, 0.08, 0.012), m["black"])  # clamps
        for x in (-0.58, 0.18):
            mb.box((x, -0.445, z + 0.035), (0.26, 0.09, 0.07), m["olive"])
            mb.box((x, -0.445, z + 0.072), (0.27, 0.1, 0.008), m["olive_dark"])
            mb.box((x, -0.492, z + 0.045), (0.03, 0.006, 0.02), m["black"])
        cable = [(-0.88, -0.475, z + 0.012)]
        cable += [(x, -0.475, z + 0.012) for x in (-0.7, -0.2, 0.3, 0.52)]
        mb.tube(cable, 0.011, m["black"], sides=6)
        for x in (-0.9, 0.55):
            mb.tube([(x, -0.475 + 0.02 * math.sin(a), z + 0.012 + 0.025 * math.cos(a)) for a in (i * TAU / 8 for i in range(9))], 0.006, m["black"], sides=5)
        # Tow shackles on the nose.
        mb.finish(parent=h)
        for sgn in (1, -1):
            ring(0.024, 0.007, (1.01, sgn * 0.2, 0.33), m["black"], rot=(math.pi / 2, 0, 0), parent=h, segments=12)
            _headlight(m, h, (1.03, sgn * 0.41, 0.43))

    def _build_turret(self):
        m, t = self.m, self.turret
        shell = MeshBuilder("turret_shell")
        _lofted_shell(shell, self.TURRET_LEVELS, m["olive"])
        # The team band round the flanks and the back.
        _shell_band(shell, self.TURRET_LEVELS, 0.033, 0.197, m["team"], math.radians(23), math.radians(337))
        shell.finish(parent=t)
        cylinder(0.35, 0.03, (0, 0, -0.005), m["olive_dark"], verts=32, parent=t)  # turret ring collar

        kit = MeshBuilder("turret_kit")
        # The gunner's sight.
        kit.box((0.25, -0.19, 0.215), (0.11, 0.08, 0.06), m["olive_dark"])
        kit.box((0.307, -0.19, 0.22), (0.004, 0.06, 0.03), m["glass"])
        # The commander's cupola: vision blocks round it, its hatch open.
        cx, cy, cz = -0.12, -0.17, 0.235
        kit.loft(
            [[(cx + r * math.cos(TAU * k / 20), cy + r * math.sin(TAU * k / 20), z) for k in range(20)] for z, r in ((cz - 0.02, 0.1), (cz + 0.045, 0.095), (cz + 0.05, 0.085))],
            m["olive"],
        )
        for k in range(6):
            a = TAU * (k + 0.5) / 6 + 0.3
            kit.box((cx + 0.094 * math.cos(a), cy + 0.094 * math.sin(a), cz + 0.025), (0.012, 0.032, 0.018), m["glass"], rot=(0, 0, a))
        kit.loft([[(cx + 0.066 * math.cos(TAU * k / 16), cy + 0.066 * math.sin(TAU * k / 16), z) for k in range(16)] for z in (cz + 0.045, cz + 0.052)], m["bore"])
        # The loader's hatch, shut, and his machine gun on a pintle.
        lx, ly = -0.05, 0.18
        kit.loft([[(lx + r * math.cos(TAU * k / 16), ly + r * math.sin(TAU * k / 16), z) for k in range(16)] for z, r in ((0.225, 0.078), (0.246, 0.072), (0.25, 0.062))], m["olive_dark"])
        kit.tube([(0.06, 0.22, 0.23), (0.06, 0.22, 0.34)], 0.008, m["black"], sides=6)
        kit.box((0.07, 0.22, 0.355), (0.11, 0.024, 0.034), m["black"])
        kit.tube([(0.12, 0.22, 0.358), (0.28, 0.22, 0.358)], 0.007, m["black"], sides=6)
        kit.box((0.05, 0.248, 0.34), (0.045, 0.03, 0.035), m["olive_dark"])  # ammunition box
        kit.box((0.005, 0.22, 0.345), (0.035, 0.012, 0.03), m["black"])  # grips
        # The antenna base.
        kit.box((-0.4, 0.22, 0.2), (0.04, 0.04, 0.03), m["black"])
        # The bustle rack: rails round the back, kitbags and a tarpaulin.
        for z in (0.05, 0.17):
            kit.tube([(-0.44, 0.32, z), (-0.68, 0.32, z), (-0.7, 0.29, z), (-0.7, -0.29, z), (-0.68, -0.32, z), (-0.44, -0.32, z)], 0.008, m["olive_dark"], sides=6)
        for x, y in ((-0.68, 0.32), (-0.68, -0.32), (-0.7, 0.0), (-0.56, 0.32), (-0.56, -0.32)):
            kit.tube([(x, y, 0.05), (x, y, 0.17)], 0.007, m["olive_dark"], sides=6)
        _jerrycan(kit, m, (-0.62, -0.22, 0.04), rot=0.0)
        kit.finish(parent=t)
        hinge = empty("hatch", (cx - 0.085, cy, cz + 0.05), parent=t)
        hinge.rotation_euler = (0, -0.35, 0)
        cylinder(0.078, 0.014, (0.0, 0, 0.078), m["olive"], verts=20, rot=(0, math.pi / 2, 0), parent=hinge)
        box((0.01, 0.04, 0.02), (0.012, 0, 0.125), m["black"], parent=hinge)
        _bag(m, t, (-0.6, 0.15, 0.12), (0.08, 0.11, 0.07), seed=3)
        _bag(m, t, (-0.62, -0.02, 0.11), (0.07, 0.08, 0.065), seed=4, mat=m["khaki"])
        _roll(m, t, (-0.54, 0.0, 0.2), 0.52, 0.045)
        for sgn in (1, -1):
            _dischargers(m, t, (0.28, sgn * 0.345, 0.11), sgn)
        cylinder(0.005, 0.55, (-0.4, 0.22, 0.48), m["black"], verts=6, parent=t)
        self.pennant = Streamer(m["team"], t, (-0.4, 0.22, 0.745), length=0.27, height=0.125, segments=4)

        # The cradle: mantlet and sleeve; the barrel slides in it.
        self.cradle = c = empty("cradle", self.TRUNNION, parent=t)
        box((0.15, 0.3, 0.15), (0.07, 0, 0.0), m["olive"], parent=c)
        cylinder(0.055, 0.1, (0.18, 0, 0), m["olive"], verts=20, rot=(0, math.pi / 2, 0), parent=c)
        cylinder(0.012, 0.05, (0.16, 0.1, -0.02), m["black"], verts=8, rot=(0, math.pi / 2, 0), parent=c)  # coaxial gun
        self.gun = g = empty("gun", parent=c)
        steel = m["olive"]
        cylinder(0.032, 0.48, (0.38, 0, 0), steel, verts=18, radius_top=0.03, rot=(0, math.pi / 2, 0), parent=g)
        cylinder(0.03, 0.04, (0.6, 0, 0), steel, verts=18, radius_top=0.046, rot=(0, math.pi / 2, 0), parent=g)
        cylinder(0.046, 0.1, (0.67, 0, 0), steel, verts=20, rot=(0, math.pi / 2, 0), parent=g)  # bore evacuator
        cylinder(0.046, 0.04, (0.74, 0, 0), steel, verts=18, radius_top=0.028, rot=(0, math.pi / 2, 0), parent=g)
        cylinder(0.028, 0.42, (0.95, 0, 0), steel, verts=16, radius_top=0.026, rot=(0, math.pi / 2, 0), parent=g)
        cylinder(0.03, 0.04, (self.BARREL - 0.02, 0, 0), m["olive_dark"], verts=16, rot=(0, math.pi / 2, 0), parent=g)
        cylinder(0.019, 0.004, (self.BARREL + 0.001, 0, 0), m["bore"], verts=12, rot=(0, math.pi / 2, 0), parent=g)
        for x, r in ((0.3, 0.033), (0.5, 0.032), (0.85, 0.029), (1.05, 0.028)):
            ring(r, 0.004, (x, 0, 0), m["olive_dark"], rot=(0, math.pi / 2, 0), parent=g, segments=16)

    def pose(self, anim, t):
        rowing = anim == "row"
        self.ferry.show(rowing)
        self.gun.location = (0, 0, 0)
        self.hull.location = (0, 0, 0)
        self.hull.rotation_euler = (0, 0, 0)
        self.blast.pose(None)
        if rowing:
            bob, pitch = self.ferry.pose(t)
            self.ride.location = (0, 0, _Ferry.DECK + 0.008 + bob)
            self.ride.rotation_euler = (0, pitch, 0)
            self.gear.still()
            self.exhaust.pose(t, 0.0)
            self.pennant.pose(t, amp=0.18, droop=-0.06)
            return
        self.ride.location = (0, 0, 0)
        self.ride.rotation_euler = (0, 0, 0)
        if anim == "walk":
            self.gear.run(t)
            self.hull.location = (0, 0, 0.007 * math.sin(TAU * t))
            self.hull.rotation_euler = (0.003 * math.sin(TAU * t), 0.009 * math.sin(TAU * t - 1.1), 0)
            self.exhaust.pose(t, 0.75, drift=0.5, rise=0.2)
            self.pennant.pose(t, amp=0.22, droop=-0.08)
            return
        self.gear.still()
        if anim != "attack":
            # Idling: the engine's shudder and a wisp of exhaust.
            self.hull.location = (0, 0, 0.003 * math.sin(2 * TAU * t + 0.4))
            self.hull.rotation_euler = (0.0015 * math.sin(TAU * t), 0.002 * math.sin(2 * TAU * t), 0)
            self.exhaust.pose(t, 0.45, drift=0.22, rise=0.35)
            self.pennant.pose(t, amp=0.3, droop=0.25)
            return
        # One shot: the barrel goes back as it fires and runs out again; the
        # hull rears on its suspension and settles.
        back = _tank_shot(self.hull, self.ROCK, t, self.RECOIL, .034, .7)
        self.gun.location = (-back, 0, 0)
        self.blast.pose(t, back)
        self.exhaust.pose(t, 0.45, drift=0.22, rise=0.35)
        whip = math.exp(-((t - 0.1) / 0.12) ** 2)
        self.pennant.pose(t * 2.0, amp=0.3 + 0.4 * whip, droop=0.25 - 0.5 * whip)


class ArmouredCar(_Vehicle):
    """A six-wheeled amphibious armoured car about 1.8 tiles long: a welded
    hull with a boat bow and a trim vane folded on the glacis, wheels under
    flared guards, a small turret with an autocannon and a coaxial gun,
    team markings on the turret and the hull's flanks.

    For `row` it swims: the body sinks to its guards, the trim vane swings
    up and the water jets at the stern churn a wake."""

    WHEELS = (-0.56, -0.04, 0.48)
    WHEEL_R = 0.16
    roll_distance = TAU * WHEEL_R
    TRACK = 0.37
    SINK = 0.335
    TURRET = (0.02, 0.0, 0.6)
    TRUNNION = (0.15, 0.0, 0.07)  # in the turret
    BARREL = 0.95
    RECOIL = 0.045
    ROUNDS = (0.0, 0.125)
    # Cross-sections: x, the bottom (z, half width), the side up to the
    # guards (z), the guards' edge (z, half width), the roof (z, half width).
    STATIONS = [
        (-0.93, 0.21, 0.23, 0.33, 0.37, 0.42, 0.55, 0.32),
        (-0.88, 0.15, 0.27, 0.33, 0.38, 0.45, 0.6, 0.34),
        (0.52, 0.15, 0.27, 0.33, 0.38, 0.45, 0.6, 0.34),
        (0.8, 0.17, 0.27, 0.34, 0.39, 0.45, 0.5, 0.32),
        (0.98, 0.31, 0.21, 0.38, 0.41, 0.4, 0.44, 0.29),
    ]

    def __init__(self):
        super().__init__("armoured_car")
        m = self.m
        self.ride = empty("ride", parent=self.root)
        self.body = b = empty("body", parent=self.ride)
        mb = MeshBuilder("car_hull")
        rings = []
        for x, zb, wb, z1, zm, wm, zt, wt in self.STATIONS:
            rings.append([(x, -wb, zb), (x, wb, zb), (x, wb, z1), (x, wm, zm), (x, wt, zt), (x, -wt, zt), (x, -wm, zm), (x, -wb, z1)])
        mb.loft(rings, m["olive"])
        self._hull_kit(mb)
        mb.finish(parent=b)
        for sgn in (1, -1):
            _headlight(m, b, (0.93, sgn * 0.33, 0.455))
            ring(0.022, 0.006, (0.95, sgn * 0.12, 0.3), m["black"], rot=(math.pi / 2, 0, 0), parent=b, segments=12)
        # The trim vane, folded back on the glacis.
        self.vane = empty("trim_vane", (0.965, 0, 0.445), parent=b)
        vb = MeshBuilder("vane")
        vb.box((0.009, 0, 0.15), (0.012, 0.58, 0.3), m["olive"])
        for dy in (-0.2, 0.0, 0.2):
            vb.box((0.018, dy, 0.15), (0.01, 0.02, 0.26), m["olive_dark"])
        vb.finish(parent=self.vane)
        # Wheels.
        self.wheels = []
        for side in (1, -1):
            for x in self.WHEELS:
                self.wheels.append(self._wheel((x, side * self.TRACK, self.WHEEL_R), side))
        self.road_marks = [
            scuff(w, math.copysign(.056, w.location.y), self.WHEEL_R, offset=w.location.x * 2.)
            for w in self.wheels
        ]
        self.turret = empty("turret", self.TURRET, parent=b)
        self._build_turret()
        muzzle = Vector(self.TRUNNION) + Vector((self.BARREL, 0, 0))
        self.blasts = [
            _Blast(m, self.gun, (self.BARREL + 0.005, 0, 0), self.turret, tuple(muzzle), (1, 0, 0), 0.5, seed=17 + k, reach=0.45)
            for k in range(len(self.ROUNDS))
        ]
        # The second round's flash is a little different: rolled about the
        # bore, so its jets come out between the first one's, and shorter.
        holder = self.blasts[1].flash[0].parent
        holder.rotation_euler = (holder.rotation_euler.to_matrix() @ Matrix.Rotation(math.pi / 6, 3, "Z")).to_euler()
        holder.scale = (1.0, 1.0, 0.8)
        self.exhaust = _Exhaust(m, b, [(-0.66, 0.44, 0.43)], (-0.5, 0.8, 0.5), per=5, seed=23)
        # Swimming: the foam round the hull, the wake, the water line.
        fb = MeshBuilder("car_foam")
        h = 0.31
        _waterline(fb, [(-0.9, -h), (0.84, -h), (0.94, -0.18), (0.96, 0.0), (0.94, 0.18), (0.84, h), (-0.9, h), (-0.93, 0.0)], m["foam"], outer=0.035)
        self.swim = [fb.finish(parent=self.root)]
        self.wake = _Wake(m, self.root, 0.95, -0.9, h, [(-0.95, 0.15), (-0.95, -0.15)], push=0.1, peel=0.42, wash=0.26, seed=37)
        self.cut = water_cut(parent=self.root)
        self.pose("idle", 0.0)

    def _hull_kit(self, mb):
        m = self.m
        # Vision blocks along the top of the glacis, the driver's and
        # commander's hatches, the roof hatch at the back.
        for dy in (-0.2, -0.1, 0.1, 0.2):
            mb.box((0.53, dy, 0.592), (0.03, 0.06, 0.028), m["olive_dark"])
            mb.box((0.546, dy, 0.594), (0.004, 0.05, 0.016), m["glass"])
        for x, y in ((0.4, 0.17), (0.4, -0.17), (-0.55, 0.0)):
            mb.box((x, y, 0.606), (0.16, 0.14, 0.014), m["olive_dark"])
            mb.box((x - 0.06, y, 0.615), (0.02, 0.06, 0.012), m["black"])
        # Side doors and the team panels on the flanks, sloping in with them.
        for sgn in (1, -1):
            tilt = sgn * math.atan2(0.11, 0.22)

            def side_pt(x, f, out=0.004):
                y = 0.45 + (0.34 - 0.45) * f
                z = 0.38 + (0.6 - 0.38) * f
                n = Vector((0.0, 0.894, 0.447))
                return (x, sgn * (y + n.y * out), z + n.z * out)

            mb.box(side_pt(0.22, 0.45), (0.41, 0.006, 0.163), m["team"], rot=(tilt, 0, 0))
            mb.box(side_pt(-0.32, 0.45, 0.003), (0.22, 0.006, 0.17), m["olive_dark"], rot=(tilt, 0, 0))
            mb.box(side_pt(-0.4, 0.45, 0.01), (0.012, 0.012, 0.05), m["black"], rot=(tilt, 0, 0))
            # Wheel guards' lips over each wheel.
            for x in self.WHEELS:
                mb.box((x, sgn * 0.44, 0.373), (0.36, 0.03, 0.012), m["olive_dark"])
        # The exhaust on the left flank, and a shovel and a pick on the roof.
        mb.box((-0.66, 0.41, 0.43), (0.16, 0.06, 0.07), m["black"])
        for k in range(4):
            mb.box((-0.72 + k * 0.04, 0.441, 0.43), (0.01, 0.004, 0.06), m["olive_dark"])
        mb.tube([(-0.8, 0.27, 0.612), (-0.35, 0.27, 0.612)], 0.009, m["wood"], sides=6)
        mb.box((-0.31, 0.27, 0.608), (0.1, 0.07, 0.008), m["olive_dark"])
        mb.tube([(-0.8, -0.27, 0.612), (-0.4, -0.27, 0.612)], 0.01, m["wood"], sides=6)
        mb.box((-0.42, -0.27, 0.615), (0.02, 0.13, 0.016), m["steel"])
        # The tail: water-jet ports, lamps, jerrycans.
        for sgn in (1, -1):
            mb.loft(
                [[(x, sgn * 0.15 + 0.055 * math.sin(TAU * k / 16), 0.29 + 0.055 * math.cos(TAU * k / 16)) for k in range(16)] for x in (-0.93, -0.95)],
                m["black"],
            )
            mb.box((-0.94, sgn * 0.3, 0.5), (0.012, 0.03, 0.02), m["red"])
            _jerrycan(mb, m, (-0.97, sgn * 0.29, 0.25), rot=math.pi / 2)

    def _wheel(self, at, side):
        m = self.m
        r, w = self.WHEEL_R, 0.11
        hub = empty("wheel", at, parent=self.ride)
        mb = MeshBuilder("car_wheel")
        _tyre(mb, r, -w / 2, w / 2, m["rubber"], bead=0.055)
        # Tread lugs, two staggered rows of chevrons.
        for k in range(24):
            a = TAU * k / 24
            for row in (-1, 1):
                aa = a + row * TAU / 96
                mb.box((math.sin(aa) * (r + 0.002), row * w * 0.23, math.cos(aa) * (r + 0.002)), (0.022, w * 0.42, 0.012), m["rubber"], rot=(0, aa, row * 0.35))
        face = side * w * 0.32
        _disc(mb, r - 0.05, -face, face, m["olive"], segs=24)
        _disc(mb, r - 0.052, face, face + side * 0.012, m["olive"], segs=24, r1=r * 0.45)
        for k in range(8):
            a = TAU * k / 8
            mb.box((math.sin(a) * r * 0.3, face + side * 0.016, math.cos(a) * r * 0.3), (0.013, 0.012, 0.013), m["black"], rot=(0, a, 0))
        _disc(mb, r * 0.17, face + side * 0.012, face + side * 0.034, m["olive_dark"], segs=12, r1=r * 0.11)
        mb.finish(parent=hub)
        return hub

    def _build_turret(self):
        m, t = self.m, self.turret
        levels = [(0.0, 0.22, 0.24, 0.21), (0.1, 0.19, 0.22, 0.19), (0.135, 0.14, 0.19, 0.15)]
        sh = MeshBuilder("car_turret")
        _lofted_shell(sh, levels, m["olive"], n=2.0, segs=12, smooth=False)
        _shell_band(sh, levels, 0.016, 0.112, m["team"], math.radians(40), math.radians(320), n=2.0, out=1.012, segs=12)
        sh.loft([[(0.24 * math.cos(TAU * k / 24) * 0.95, 0.22 * math.sin(TAU * k / 24), z) for k in range(24)] for z in (-0.02, 0.005)], m["olive_dark"])
        # Commander's hatch, sight, periscopes, the antenna base.
        sh.loft([[(-0.06 + r * math.cos(TAU * k / 14), -0.04 + r * math.sin(TAU * k / 14), z) for k in range(14)] for z, r in ((0.13, 0.07), (0.15, 0.065), (0.155, 0.055))], m["olive_dark"])
        sh.box((0.06, 0.09, 0.15), (0.08, 0.06, 0.05), m["olive_dark"])
        sh.box((0.1, 0.09, 0.15), (0.004, 0.045, 0.025), m["glass"])
        for k in range(4):
            a = TAU * (k + 0.5) / 4 + 0.4
            sh.box((-0.06 + 0.075 * math.cos(a), -0.04 + 0.075 * math.sin(a), 0.14), (0.01, 0.026, 0.016), m["glass"], rot=(0, 0, a))
        sh.box((-0.17, 0.1, 0.12), (0.03, 0.03, 0.03), m["black"])
        sh.finish(parent=t)
        for sgn in (1, -1):
            _dischargers(m, t, (-0.04, sgn * 0.205, 0.06), sgn, tubes=4, tilt=0.8)
        _bag(m, t, (-0.24, 0.0, 0.07), (0.06, 0.13, 0.05), seed=9)
        cylinder(0.004, 0.5, (-0.17, 0.1, 0.38), m["black"], verts=6, parent=t)
        self.pennant = Streamer(m["team"], t, (-0.17, 0.1, 0.62), length=0.18, height=0.07, segments=4)
        # The cradle and its mantlet; the autocannon and the coaxial gun.
        self.cradle = c = empty("cradle", self.TRUNNION, parent=t)
        c.rotation_euler = (0, -math.radians(3), 0)
        box((0.08, 0.15, 0.09), (0.03, 0.0, 0.0), m["olive"], parent=c)
        cylinder(0.026, 0.1, (0.11, 0.0, 0.0), m["olive"], verts=14, rot=(0, math.pi / 2, 0), parent=c)
        cylinder(0.008, 0.1, (0.11, 0.06, -0.01), m["black"], verts=8, rot=(0, math.pi / 2, 0), parent=c)
        self.gun = g = empty("gun", parent=c)
        gb = MeshBuilder("autocannon")
        gb.tube([(0.1, 0, 0), (0.24, 0, 0)], 0.019, m["olive_dark"], sides=12)
        gb.tube([(0.24, 0, 0), (self.BARREL - 0.06, 0, 0)], 0.012, m["steel"], sides=10, radius_end=0.011)
        gb.tube([(self.BARREL - 0.07, 0, 0), (self.BARREL, 0, 0)], 0.018, m["steel"], sides=12)
        for x in (self.BARREL - 0.05, self.BARREL - 0.025):
            for sgn in (1, -1):
                gb.box((x, sgn * 0.016, 0), (0.012, 0.006, 0.022), m["bore"])
        gb.finish(parent=g)
        cylinder(0.008, 0.004, (self.BARREL + 0.002, 0, 0), m["bore"], verts=10, rot=(0, math.pi / 2, 0), parent=g)

    def _roll(self, t):
        turn = TAU * t
        for w in self.wheels:
            w.rotation_euler = (0, turn, 0)

    def pose(self, anim, t):
        b = self.body
        rowing = anim == "row"
        _hide_tree(self.swim, not rowing)
        self.cut.hide_render = not rowing
        if not rowing:
            self.wake.clear()
        self.gun.location = (0, 0, 0)
        for blast in self.blasts:
            blast.pose(None)
        b.location = (0, 0, 0)
        b.rotation_euler = (0, 0, 0)
        self.ride.location = (0, 0, 0)
        self.ride.rotation_euler = (0, 0, 0)
        self.vane.rotation_euler = (0, -1.2, 0)
        self._roll(0.0)
        if rowing:
            self.vane.rotation_euler = (0, 0.5, 0)
            self.ride.location = (0, 0, -self.SINK + 0.008 * math.sin(TAU * t))
            self.ride.rotation_euler = (0.005 * math.sin(TAU * t + 0.8), -0.03 - 0.006 * math.cos(TAU * t), 0)
            self.wake.pose(t)
            self.exhaust.pose(t, 0.55, drift=0.35, rise=0.25)
            self.pennant.pose(t, amp=0.18, droop=-0.06)
            return
        if anim == "walk":
            self._roll(t)
            b.location = (0, 0, 0.009 * math.sin(TAU * t))
            b.rotation_euler = (0.004 * math.sin(TAU * t), 0.011 * math.sin(TAU * t - 1.1), 0)
            self.exhaust.pose(t, 0.7, drift=0.45, rise=0.18)
            self.pennant.pose(t, amp=0.22, droop=-0.08)
            return
        if anim != "attack":
            b.location = (0, 0, 0.002 * math.sin(2 * TAU * t))
            self.exhaust.pose(t, 0.4, drift=0.2, rise=0.3)
            self.pennant.pose(t, amp=0.3, droop=0.25)
            return
        # The autocannon cycles between the two flashes. The suspension
        # takes both impulses before rebounding, with the wheels planted.
        back = self.RECOIL * _keyframes([
            (0., .18), (.0625, 1.), (.125, .18), (.1875, 1.), (.375, 0.)
        ], t)
        self.gun.location.x = -back
        for blast, start in zip(self.blasts, self.ROUNDS):
            if t >= start:
                blast.pose(t - start, back)
        jolt = 0.018 * _keyframes([
            (0., -.12), (.1, -.72), (.23, -1.), (.4, .25), (.56, -.07), (.75, 0.)
        ], t)
        b.rotation_euler = (0, jolt, 0)
        self.exhaust.pose(t, 0.4, drift=0.2, rise=0.3)
        self.pennant.pose(t, amp=0.3, droop=0.25)


class Artillery(_Gun):
    """A towed field gun of no real make: a long barrel with a double-baffle
    muzzle brake on a cradle with recoil cylinders over and under it; a top
    carriage on two rubber-tyred road wheels; a shield in front with a team
    band; and a split trail of two box-section legs spread wide to their
    spades, each with a team stripe. It rolls by itself, trail spread, like
    the plain engines (`industrial_engines._Gun` does the rest)."""

    GROUNDED_CLIPS = ("idle", "walk", "attack")
    SECTORS = 2  # half a turn on eight lug nuts
    SPOKED = False
    FACE = .051
    SIZE = 1.0
    ELEV = math.radians(9)
    AXLE = (0.0, 0.0, 0.2)
    WHEEL = 0.2
    TRACK = 0.36
    TRUNNION = (0.02, 0.0, 0.42)
    MUZZLE = 1.05
    RECOIL = 0.24
    SPADE = (-1.0, 0.0, 0.0)
    KICK = 0.03
    BLAST = 0.72

    def __init__(self):
        super().__init__("artillery")
        self.m = m = _mats()
        b = self.body
        ax, _, az = self.AXLE
        for side in (-1, 1):
            self.wheels.append(self._wheel((ax, side * self.TRACK, az), side))
        cylinder(0.025, 2 * self.TRACK - 0.08, self.AXLE, m["black"], verts=10, rot=(math.pi / 2, 0, 0), parent=b)

        mb = MeshBuilder("carriage")
        tx, _, tz = self.TRUNNION
        # The top carriage: a saddle over the axle with cheeks up to the
        # trunnions.
        mb.box((ax - 0.02, 0, az + 0.07), (0.32, 0.36, 0.08), m["olive"])
        for sgn in (1, -1):
            y0, y1 = sgn * 0.09, sgn * 0.115
            _prism(mb, [(ax - 0.16, az + 0.1), (ax + 0.14, az + 0.1), (tx + 0.08, tz + 0.04), (tx - 0.1, tz + 0.04)], min(y0, y1), max(y0, y1), m["olive"])
            mb.box((tx, sgn * 0.125, tz), (0.08, 0.02, 0.08), m["olive_dark"])  # trunnion cap
        # Equilibrators: spring cylinders from the carriage up to the cradle.
        for sgn in (1, -1):
            mb.tube([(ax - 0.12, sgn * 0.14, az + 0.12), (tx + 0.3, sgn * 0.14, tz + 0.02)], 0.022, m["olive_dark"], sides=10)
            mb.tube([(ax - 0.13, sgn * 0.14, az + 0.115), (ax - 0.02, sgn * 0.14, az + 0.22)], 0.028, m["olive"], sides=10)
        # Handwheels: elevation on the left, traverse on the right; the
        # panoramic sight on the left.
        for sgn, r, x in ((1, 0.05, -0.12), (-1, 0.04, -0.1)):
            hw = (x, sgn * 0.17, az + 0.18)
            mb.tube([(hw[0], sgn * 0.11, hw[2]), (hw[0], sgn * 0.17, hw[2])], 0.006, m["black"], sides=6)
            mb.tube([(hw[0] + r * math.sin(a), hw[1], hw[2] + r * math.cos(a)) for a in (TAU * k / 14 for k in range(15))], 0.006, m["black"], sides=5)
        mb.tube([(tx - 0.12, 0.13, tz + 0.02), (tx - 0.12, 0.19, tz + 0.1)], 0.01, m["black"], sides=6)
        mb.box((tx - 0.12, 0.2, tz + 0.13), (0.06, 0.04, 0.05), m["olive_dark"])
        mb.box((tx - 0.09, 0.2, tz + 0.14), (0.004, 0.025, 0.02), m["glass"])

        # The split trail: two box-section legs from hinges behind the axle
        # out to the spades, a team stripe on each, lifting handles.
        self.trail_ends = []
        for sgn in (1, -1):
            a = Vector((ax - 0.14, sgn * 0.1, az + 0.06))
            e = Vector((self.SPADE[0] + 0.04, sgn * 0.44, 0.08))
            d = e - a
            along = d.normalized()
            across = Vector((-along.y, along.x, 0.0)).normalized()
            rings = []
            for k in range(6):
                s = k / 5
                p = a + d * s
                w, hgt = 0.085 - 0.03 * s, 0.11 - 0.05 * s
                rings.append([tuple(p + across * (sw * w / 2) + Vector((0, 0, sh * hgt / 2))) for sw, sh in ((-1, -1), (1, -1), (1, 1), (-1, 1))])
            mb.loft(rings, m["olive"])
            for s in (0.7, 0.76):
                p = a + d * s
                w, hgt = 0.085 - 0.03 * s + 0.008, 0.11 - 0.05 * s + 0.008
                mb.box(tuple(p), (0.05, w, hgt), m["team"], rot=(0, -math.atan2(d.z, d.xy.length), math.atan2(d.y, d.x)))
            # The spade, dug in, and a float plate over it.
            mb.box(tuple(e + Vector((-0.02, 0, -0.03))), (0.03, 0.16, 0.13), m["olive_dark"], rot=(0, 0.45, math.atan2(d.y, d.x)))
            mb.box(tuple(e + Vector((0.03, 0, 0.03))), (0.12, 0.12, 0.012), m["olive_dark"], rot=(0, 0, math.atan2(d.y, d.x)))
            hp = a + d * 0.86
            mb.tube([tuple(hp + across * (sgn * 0.03) + Vector((0, 0, 0.03))), tuple(hp + across * (sgn * 0.08) + Vector((0, 0, 0.05))), tuple(hp + across * (sgn * 0.08) + along * 0.08 + Vector((0, 0, 0.05))), tuple(hp + across * (sgn * 0.03) + along * 0.08 + Vector((0, 0, 0.03)))], 0.007, m["black"], sides=5)
            self.trail_ends.append(e)
        # A hinge block where the legs meet, and an ammunition box on the left leg.
        mb.box((ax - 0.15, 0, az + 0.06), (0.1, 0.24, 0.08), m["olive_dark"])
        mid = (Vector((ax - 0.14, 0.1, az + 0.06)) + Vector((self.SPADE[0] + 0.04, 0.44, 0.08))) * 0.5
        mb.box(tuple(mid + Vector((0, 0, 0.075))), (0.16, 0.08, 0.06), m["olive_dark"], rot=(0, 0, math.atan2(0.34, -0.9)))
        mb.finish(parent=b)
        # The lunette (towing eye) at the left leg's end.
        e = self.trail_ends[1]
        ring(0.03, 0.008, tuple(e + Vector((0.05, -0.04, 0.09))), m["black"], parent=b, segments=12)

        # The shield: side plates and a top across, the slot for the barrel,
        # a team band along its top edge.
        shield = empty("shield", (ax + 0.17, 0, 0), parent=b)
        shield.rotation_euler = (0, -0.12, 0)
        sb = MeshBuilder("shield")
        for sgn in (1, -1):
            sb.box((0, sgn * 0.29, 0.43), (0.014, 0.3, 0.4), m["olive"])
            sb.box((0.009, sgn * 0.29, 0.6), (0.004, 0.3, 0.05), m["team"])
            for z in (0.3, 0.52):
                sb.box((-0.012, sgn * 0.29, z), (0.01, 0.26, 0.014), m["olive_dark"])  # stiffeners
        sb.box((0, 0, 0.62), (0.014, 0.28, 0.08), m["olive"])
        sb.box((0.009, 0, 0.6), (0.004, 0.28, 0.05), m["team"])
        sb.box((0, 0, 0.28), (0.014, 0.28, 0.12), m["olive"])
        sb.tube([(0.0, -0.44, 0.632), (0.0, 0.44, 0.632)], 0.008, m["olive_dark"], sides=6)
        sb.box((0.0, 0.1, 0.5), (0.02, 0.05, 0.04), m["olive_dark"])  # sight port
        sb.finish(parent=shield)

        # The cradle: a trough under the barrel, recoil cylinders over and
        # under it, and a sleeve at the front.
        c = self.cradle
        cb = MeshBuilder("cradle")
        cb.box((0.08, 0, -0.06), (0.72, 0.11, 0.05), m["olive"])
        for y, z in ((-0.035, 0.055), (0.035, 0.055)):
            cb.tube([(-0.28, y, z), (0.44, y, z)], 0.022, m["olive"], sides=10)
        cb.tube([(-0.22, 0, -0.09), (0.4, 0, -0.09)], 0.026, m["olive_dark"], sides=10)
        cb.tube([(0.42, 0, 0), (0.52, 0, 0)], 0.05, m["olive"], sides=16)
        cb.tube([(0, -0.13, 0), (0, 0.13, 0)], 0.03, m["olive_dark"], sides=10)  # trunnions
        cb.finish(parent=c)

        # The barrel: breech ring and block, the tube, the muzzle brake.
        g = self.gun
        gb = MeshBuilder("barrel")
        gb.box((-0.26, 0, 0), (0.18, 0.13, 0.13), m["olive_dark"])
        gb.box((-0.36, 0, 0.0), (0.03, 0.1, 0.1), m["steel"])
        gb.tube([(-0.38, 0.05, -0.02), (-0.42, 0.11, -0.08)], 0.008, m["black"], sides=6)  # breech lever
        gb.tube([(-0.17, 0, 0), (0.95, 0, 0)], 0.037, m["olive"], sides=18, radius_end=0.03)
        gb.tube([(0.95, 0, 0), (self.MUZZLE, 0, 0)], 0.034, m["olive_dark"], sides=16)
        for x in (0.965, 1.025):
            gb.box((x, 0, 0), (0.026, 0.12, 0.085), m["olive_dark"])
        gb.box((0.995, 0, 0.0), (0.035, 0.09, 0.07), m["olive_dark"])
        gb.finish(parent=g)
        cylinder(0.022, 0.004, (self.MUZZLE + 0.001, 0, 0), m["bore"], verts=12, rot=(0, math.pi / 2, 0), parent=g)
        for x in (0.2, 0.6):
            ring(0.036, 0.004, (x, 0, 0), m["olive_dark"], rot=(0, math.pi / 2, 0), parent=g, segments=16)

        self._blast_parts(seed=29)
        _shorten(self.smoke, 0.5)
        # The brake throws fire out to both sides.
        brake = empty("brake_flash", (self.MUZZLE - 0.05, 0, 0), parent=g)
        for sgn in (1, -1):
            d = Vector((-0.1, sgn, 0.1)).normalized()
            for ln, r, mat in ((0.2, 0.045, m["flash"]), (0.14, 0.03, m["flash_core"])):
                o = cylinder(r, ln, tuple(d * (ln / 2)), mat, verts=12, radius_top=0.003, rot=_toward(d), parent=brake)
                self.flash.append(_quiet(o))
        self.ferry = _Ferry(m, self.root, length=2.44, x0=-.14)
        self.pose("idle", 0.0)

    def pose(self, anim, t):
        super().pose(anim, t)
        self.ferry.carry(self.size, anim, t)

    def _wheel(self, at, side):
        """A road wheel: a pressed steel disc with eight nuts in a lugged
        rubber tyre."""
        m, r, w = self.m, self.WHEEL, 0.1
        hub = empty("wheel", at, parent=self.body)
        mb = MeshBuilder("gun_tyre")
        _tyre(mb, r, -w / 2, w / 2, m["rubber"], bead=0.07)
        for k in range(16):
            a = TAU * k / 16
            for row in (-1, 1):
                aa = a + row * TAU / 64
                mb.box((math.sin(aa) * (r + 0.002), row * w * 0.22, math.cos(aa) * (r + 0.002)), (0.03, w * 0.4, 0.012), m["rubber"], rot=(0, aa, row * 0.3))
        face = side * w * 0.3
        _disc(mb, r - 0.065, -face, face, m["olive"], segs=24)
        _disc(mb, r - 0.066, face, face + side * 0.012, m["olive"], segs=24, r1=r * 0.4)
        for k in range(8):
            a = TAU * k / 8
            mb.box((math.sin(a) * r * 0.26, face + side * 0.016, math.cos(a) * r * 0.26), (0.013, 0.012, 0.013), m["black"], rot=(0, a, 0))
        _disc(mb, r * 0.15, face + side * 0.012, face + side * 0.036, m["olive_dark"], segs=12, r1=r * 0.1)
        mb.finish(parent=hub)
        return hub


class Howitzer(_Vehicle):
    """A self-propelled howitzer of no real make: a big welded turret at
    the back of a seven-wheeled tracked chassis (the drive sprockets at the
    front, by the engine), its long gun raised, with a bore evacuator and a
    double-baffle muzzle brake; a commander's cupola with a machine gun,
    stowage baskets, smoke dischargers, a team band round the turret and a
    team pennant; a travel lock folded on the glacis and a recoil spade
    folded up at the tail."""

    GROUNDED_CLIPS = ("idle", "walk", "attack")
    TURRET = (-0.3, 0.0, 0.58)
    TRUNNION = (0.46, 0.0, 0.27)  # in the turret
    ELEV = math.radians(28)
    BARREL = 1.7
    RECOIL = 0.3
    ROCK = (-1.0, 0.0, 0.3)

    def __init__(self):
        super().__init__("howitzer")
        m = self.m
        self.ride = empty("ride", parent=self.root)
        self.gear = _Running(
            m,
            self.ride,
            road_x=tuple(-0.84 + 0.28 * k for k in range(7)),
            road_r=0.115,
            track_y=0.44,
            width=0.22,
            sprocket=(1.02, 0.27),
            idler=(-1.04, 0.25, 0.1),
            rollers=(-0.5, 0.0, 0.5),
        )
        self.roll_distance = self.gear.travel
        self.road_marks = self.gear.marks
        self.hull = empty("hull", parent=self.ride)
        self._build_hull()
        self.turret = empty("turret", self.TURRET, parent=self.hull)
        self._build_turret()
        axis = Vector((math.cos(self.ELEV), 0.0, math.sin(self.ELEV)))
        muzzle = Vector(self.TRUNNION) + axis * self.BARREL
        self.blast = _Blast(
            m,
            self.gun,
            (self.BARREL + 0.005, 0, 0),
            self.turret,
            tuple(muzzle),
            tuple(axis),
            1.0,
            seed=41,
            brake=1.15,
            dust=(self.root, (1.22, 0.0, 0.0), 0.4),
            reach=0.45,
        )
        self.exhaust = _Exhaust(m, self.hull, [(0.55, -0.56, 0.52)], (-0.35, -0.6, 0.7), per=6, seed=43)
        self.ferry = _Ferry(m, self.root, length=2.8, beam=1.42, x0=-.1)
        self.pose("idle", 0.0)

    def _build_hull(self):
        m, h = self.m, self.hull
        mb = MeshBuilder("sph_hull")
        _prism(mb, [(-1.12, 0.12), (0.95, 0.12), (1.15, 0.32), (1.15, 0.41), (-1.15, 0.41), (-1.15, 0.15)], -0.31, 0.31, m["olive"])
        _prism(mb, [(-1.15, 0.4), (1.19, 0.4), (1.19, 0.44), (0.7, 0.58), (-1.15, 0.58)], -0.56, 0.56, m["olive"])
        slope = math.atan2(0.14, 0.49)

        def glacis_z(x):
            return 0.44 + (1.19 - x) * 0.14 / 0.49

        for sgn in (1, -1):
            y0, y1 = sgn * 0.32, sgn * 0.56
            mb.hexa(
                [(1.17, y0, 0.425), (1.27, y0, 0.395), (1.27, y1, 0.395), (1.17, y1, 0.425), (1.17, y0, 0.437), (1.27, y0, 0.407), (1.27, y1, 0.407), (1.17, y1, 0.437)],
                m["olive"],
            )
            mb.box((-1.18, sgn * 0.44, 0.34), (0.008, 0.22, 0.13), m["rubber"])
            mb.box((-1.17, sgn * 0.44, 0.42), (0.03, 0.23, 0.03), m["olive_dark"])
        # The engine at the front: louvred grilles on the deck, the driver's
        # hatch beside them, the exhaust on the right flank.
        for k in range(2):
            gx = 0.5 - k * 0.32
            mb.box((gx, 0.12, 0.587), (0.28, 0.34, 0.014), m["olive_dark"])
            for j in range(6):
                mb.box((gx - 0.11 + j * 0.044, 0.12, 0.597), (0.012, 0.32, 0.01), m["black"])
        mb.box((0.6, -0.3, 0.588), (0.18, 0.18, 0.016), m["olive_dark"])
        for dy in (-0.36, -0.3, -0.24):
            mb.box((0.71, dy, 0.592), (0.022, 0.04, 0.026), m["olive_dark"])
            mb.box((0.723, dy, 0.595), (0.003, 0.032, 0.016), m["glass"])
        mb.box((0.55, -0.565, 0.5), (0.24, 0.025, 0.09), m["black"])
        for k in range(5):
            mb.box((0.46 + k * 0.045, -0.58, 0.5), (0.012, 0.006, 0.08), m["olive_dark"])
        # The travel lock folded on the glacis, the team marking, spare
        # shoes, tow shackles.
        for sgn in (1, -1):
            mb.tube([(0.98, sgn * 0.09, glacis_z(0.98) + 0.015), (0.76, sgn * 0.06, glacis_z(0.76) + 0.015)], 0.016, m["olive_dark"], sides=8)
        mb.box((0.74, 0, glacis_z(0.74) + 0.03), (0.06, 0.2, 0.05), m["olive_dark"], rot=(0, slope, 0))
        mb.box((1.0, 0.36, glacis_z(1.0) + 0.004), (0.14, 0.15, 0.004), m["team"], rot=(0, slope, 0))
        for k in range(3):
            x = 1.06 - k * 0.065
            mb.box((x, -0.3, glacis_z(x) + 0.012), (0.05, 0.2, 0.02), m["track"], rot=(0, slope, 0))
        # Kit along the track guards: tools on the left, bins on the right.
        z = 0.58
        mb.tube([(-0.95, 0.5, z + 0.012), (-0.5, 0.5, z + 0.012)], 0.01, m["wood"], sides=6)
        mb.box((-0.44, 0.5, z + 0.008), (0.12, 0.075, 0.008), m["olive_dark"])
        mb.tube([(0.1, 0.52, z + 0.008), (0.6, 0.52, z + 0.008)], 0.007, m["steel"], sides=6)
        for x in (-0.95, -0.55):
            mb.box((x + 0.1, -0.49, z + 0.05), (0.3, 0.12, 0.1), m["olive"])
            mb.box((x + 0.1, -0.49, z + 0.102), (0.31, 0.13, 0.008), m["olive_dark"])
        cable = [(x, -0.535, z + 0.012) for x in (-1.05, -0.5, 0.1, 0.35)]
        mb.tube(cable, 0.012, m["black"], sides=6)
        # The tail: the recoil spade folded up, lamps, jerrycans.
        mb.box((-1.19, 0, 0.36), (0.04, 0.6, 0.18), m["olive_dark"])
        for dy in (-0.2, 0.0, 0.2):
            mb.box((-1.215, dy, 0.36), (0.012, 0.02, 0.17), m["olive"])
        for sgn in (1, -1):
            mb.box((-1.16, sgn * 0.5, 0.53), (0.012, 0.03, 0.02), m["red"])
            _jerrycan(mb, m, (-1.2, sgn * 0.44, 0.15), rot=math.pi / 2)
            mb.tube([(-1.17, sgn * 0.3, 0.45), (-1.25, sgn * 0.3, 0.46), (-1.25, sgn * 0.3, 0.26), (-1.17, sgn * 0.3, 0.27)], 0.01, m["olive_dark"], sides=6)  # spade arms
        mb.finish(parent=h)
        for sgn in (1, -1):
            ring(0.026, 0.008, (1.16, sgn * 0.22, 0.33), m["black"], rot=(math.pi / 2, 0, 0), parent=h, segments=12)
            _headlight(m, h, (1.2, sgn * 0.47, 0.44))

    def _build_turret(self):
        m, t = self.m, self.turret
        tb = MeshBuilder("sph_turret")

        def plan(xf, xr, yh, c):
            return [(xf, -yh * 0.6), (xf, yh * 0.6), (xf - c, yh), (xr, yh), (xr, -yh), (xf - c, -yh)]

        levels = [(0.0, plan(0.58, -0.8, 0.5, 0.2)), (0.3, plan(0.52, -0.8, 0.48, 0.2)), (0.42, plan(0.4, -0.77, 0.44, 0.18))]
        tb.loft([[(x, y, z) for x, y in pts] for z, pts in levels], m["olive"])
        # The team band round the flanks and back.
        def band_ring(z, k):
            xf, xr, yh = 0.58 - 0.2 * z, -0.8, 0.5 - 0.05 * z
            return [(xf - 0.2, yh * k), (xr * k, yh * k), (xr * k, -yh * k), (xf - 0.2, -yh * k)]

        for z0, z1 in ((0.16, 0.22),):
            outer0, outer1 = band_ring(z0, 1.006), band_ring(z1, 1.006)
            inner0, inner1 = band_ring(z0, 0.99), band_ring(z1, 0.99)
            rings = [[(o0[0], o0[1], z0), (o1[0], o1[1], z1), (i1[0], i1[1], z1), (i0[0], i0[1], z0)] for o0, o1, i0, i1 in zip(outer0, outer1, inner0, inner1)]
            tb.loft(rings, m["team"])
        # Hatches, the commander's cupola, sights, vents, the rear door.
        tb.box((-0.35, 0.22, 0.428), (0.22, 0.2, 0.016), m["olive_dark"])
        tb.box((-0.42, 0.22, 0.438), (0.03, 0.12, 0.012), m["black"])
        cx, cy = -0.15, -0.24
        tb.loft([[(cx + r * math.cos(TAU * k / 18), cy + r * math.sin(TAU * k / 18), z) for k in range(18)] for z, r in ((0.41, 0.11), (0.48, 0.1), (0.495, 0.085))], m["olive"])
        for k in range(6):
            a = TAU * (k + 0.5) / 6
            tb.box((cx + 0.1 * math.cos(a), cy + 0.1 * math.sin(a), 0.455), (0.012, 0.035, 0.02), m["glass"], rot=(0, 0, a))
        tb.tube([(cx + 0.06, cy, 0.495), (cx + 0.06, cy, 0.56)], 0.008, m["black"], sides=6)
        tb.box((cx + 0.08, cy, 0.575), (0.12, 0.026, 0.036), m["black"])
        tb.tube([(cx + 0.14, cy, 0.577), (cx + 0.32, cy, 0.577)], 0.008, m["black"], sides=6)
        tb.box((cx + 0.06, cy + 0.03, 0.56), (0.045, 0.03, 0.035), m["olive_dark"])
        tb.box((0.28, 0.3, 0.44), (0.12, 0.09, 0.06), m["olive_dark"])
        tb.box((0.341, 0.3, 0.445), (0.004, 0.07, 0.035), m["glass"])
        tb.box((-0.6, -0.05, 0.445), (0.14, 0.1, 0.05), m["olive_dark"])
        for k in range(3):
            tb.box((-0.65 + k * 0.05, -0.05, 0.472), (0.012, 0.09, 0.006), m["black"])
        tb.box((-0.805, 0.0, 0.2), (0.012, 0.3, 0.28), m["olive_dark"])
        tb.box((-0.815, 0.1, 0.2), (0.012, 0.012, 0.06), m["black"])
        # Stowage baskets on the flanks, with kit in them.
        for sgn in (1, -1):
            y = sgn * 0.56
            for z in (0.1, 0.24):
                tb.tube([(-0.72, sgn * 0.5, z), (-0.72, y, z), (0.0, y, z), (0.0, sgn * 0.5, z)], 0.008, m["olive_dark"], sides=6)
            for x in (-0.72, -0.48, -0.24, 0.0):
                tb.tube([(x, y, 0.1), (x, y, 0.24)], 0.007, m["olive_dark"], sides=6)
            tb.box((-0.36, sgn * 0.53, 0.1), (0.72, 0.06, 0.01), m["olive_dark"])
        tb.finish(parent=t)
        _bag(m, t, (-0.55, 0.53, 0.18), (0.13, 0.04, 0.08), seed=21)
        _bag(m, t, (-0.25, 0.53, 0.17), (0.1, 0.04, 0.07), seed=22, mat=m["khaki"])
        cylinder(0.05, 0.36, (-0.42, -0.53, 0.17), m["khaki"], verts=14, rot=(0, math.pi / 2, 0), parent=t)
        _bag(m, t, (-0.12, -0.53, 0.16), (0.09, 0.04, 0.07), seed=23)
        for sgn in (1, -1):
            _dischargers(m, t, (0.36, sgn * 0.47, 0.28), sgn, tubes=4)
        for x, y in ((-0.7, 0.36), (-0.7, -0.36)):
            cylinder(0.02, 0.03, (x, y, 0.435), m["black"], verts=8, parent=t)
            cylinder(0.005, 0.7, (x, y, 0.8), m["black"], verts=6, parent=t)
        self.pennant = Streamer(m["team"], t, (-0.7, 0.36, 1.13), length=0.24, height=0.09, segments=4)

        # The cradle: a deep mantlet, recoil cylinders; the barrel.
        self.cradle = c = empty("cradle", self.TRUNNION, parent=t)
        c.rotation_euler = (0, -self.ELEV, 0)
        box((0.2, 0.4, 0.3), (0.02, 0, 0), m["olive"], parent=c)
        box((0.06, 0.3, 0.24), (0.14, 0, 0), m["olive"], parent=c)
        for z in (-0.08, 0.08):
            cylinder(0.035, 0.4, (0.32, 0, z), m["olive_dark"], verts=12, rot=(0, math.pi / 2, 0), parent=c)
        cylinder(0.075, 0.14, (0.22, 0, 0), m["olive"], verts=20, rot=(0, math.pi / 2, 0), parent=c)
        self.gun = g = empty("gun", parent=c)
        gb = MeshBuilder("sph_barrel")
        gb.tube([(0.1, 0, 0), (0.85, 0, 0)], 0.052, m["olive"], sides=20, radius_end=0.048)
        gb.tube([(0.85, 0, 0), (0.9, 0, 0), (1.05, 0, 0), (1.1, 0, 0)], 0.05, m["olive"], sides=20)
        gb.tube([(0.88, 0, 0), (0.92, 0, 0)], 0.05, m["olive"], sides=20, radius_end=0.068)
        gb.tube([(0.92, 0, 0), (1.04, 0, 0)], 0.068, m["olive"], sides=20)  # bore evacuator
        gb.tube([(1.04, 0, 0), (1.08, 0, 0)], 0.068, m["olive"], sides=20, radius_end=0.046)
        gb.tube([(1.08, 0, 0), (self.BARREL - 0.16, 0, 0)], 0.046, m["olive"], sides=18, radius_end=0.042)
        bx = self.BARREL - 0.16
        gb.tube([(bx, 0, 0), (self.BARREL, 0, 0)], 0.056, m["olive_dark"], sides=18)
        for x in (bx + 0.04, bx + 0.11):
            gb.box((x, 0, 0), (0.04, 0.2, 0.12), m["olive_dark"])
            for sgn in (1, -1):
                gb.box((x + 0.035, sgn * 0.075, 0), (0.03, 0.05, 0.09), m["bore"])
        gb.finish(parent=g)
        cylinder(0.04, 0.004, (self.BARREL + 0.002, 0, 0), m["bore"], verts=14, rot=(0, math.pi / 2, 0), parent=g)
        for x in (0.5, 1.2, 1.42):
            ring(0.048, 0.005, (x, 0, 0), m["olive_dark"], rot=(0, math.pi / 2, 0), parent=g, segments=18)

    def pose(self, anim, t):
        self.ferry.carry(self.ride, anim, t)
        self.gun.location = (0, 0, 0)
        self.hull.location = (0, 0, 0)
        self.hull.rotation_euler = (0, 0, 0)
        self.blast.pose(None)
        if anim == "walk":
            self.gear.run(t)
            self.hull.location = (0, 0, 0.007 * math.sin(TAU * t))
            self.hull.rotation_euler = (0.003 * math.sin(TAU * t), 0.009 * math.sin(TAU * t - 1.1), 0)
            self.exhaust.pose(t, 0.75, drift=0.45, rise=0.25)
            self.pennant.pose(t, amp=0.22, droop=-0.08)
            return
        self.gear.still()
        if anim == "row":
            self.exhaust.pose(t, 0.)
            self.pennant.pose(t, amp=.22, droop=-.08)
            return
        if anim != "attack":
            self.hull.location = (0, 0, 0.003 * math.sin(2 * TAU * t + 0.4))
            self.exhaust.pose(t, 0.45, drift=0.2, rise=0.35)
            self.pennant.pose(t, amp=0.3, droop=0.25)
            return
        back = _tank_shot(self.hull, self.ROCK, t, self.RECOIL, .037, .78)
        self.gun.location = (-back, 0, 0)
        self.blast.pose(t, back)
        self.exhaust.pose(t, 0.45, drift=0.2, rise=0.35)
        whip = math.exp(-((t - 0.1) / 0.12) ** 2)
        self.pennant.pose(t * 2.0, amp=0.3 + 0.4 * whip, droop=0.25 - 0.5 * whip)


# Portraits framed for these looks (the plain framing is for a rider or a
# timber engine): look-at target and framed size. The targets are in the
# portrait's world, with the rig turned as render_all turns it (a rider to
# 290 degrees, an engine to 160): each centres on the turret and gun and
# lets the back of a long hull run out of the frame.
PORTRAIT_FRAMING = {
    "cavalry": ((0.17, -0.47, 0.45), 2.3),
    "mounted_archer": ((0.09, -0.24, 0.42), 2.0),
    "catapult": ((-0.09, 0.03, 0.33), 2.1),
    "trebuchet": ((-0.33, 0.12, 0.75), 3.0),
}

UNITS = {"cavalry": Tank, "mounted_archer": ArmouredCar, "catapult": Artillery, "trebuchet": Howitzer}

# Leave room for the stern wash on the smaller field gun.
UNIT_BOUNDS = {"catapult": ((-1.65, -1.65, 0), (1.65, 1.65, 1.35))}
UNIT_ANIMS = {key: {"idle": 6, "walk": 8, "attack": 8, "row": 8} for key in ("catapult", "trebuchet")}
