"""The Industrial era's heavy warship (the heavy warship line's tier 3, about
1850-1910): one look for every culture, in the team colour. See
industrial.py and render_all.py, "Eras".

`Dreadnought` is a big steam battleship of our own design, about 2.95
tiles long and broader than the ironclad (`industrial_engines.Ironclad`),
whose hull, wake, flags and smoke it builds on:
- a long grey steel hull with a straight stem, a round stern, a dark
  boot-topping, a team band under the deck edge and a planked deck;
- three big armoured turret houses with plain short barrels, the second
  raised over the first on a barbette and the third aft, team roof bands;
- a high stepped bridge with a round conning tower, a tall tripod
  foremast with a spotting top and a team pennant, a pole mainmast aft;
- two broad funnels with team bands and black tops, smoking;
- boats on the skid beams between the funnels, cowl ventilators, the team
  ensign at the stern and a jack at the bow.

It has the plain warship's `idle` and `sail`, floating on the water line
(Z = 0) with a holdout disc hiding what dips below.

Materials are named `indnav_*` (`kit.paint` keeps one material per name).
"""

import math

from mathutils import Vector

from industrial_engines import _Flag, _IronHull, _mats as _engine_mats, _Smoke, _Wake
from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere, tint
from models import Hull, Streamer, rod, stretch, water_cut
from siege import _smooth


def _mats():
    m = _engine_mats()
    m.update(
        {
            "grey": paint("indnav_hull_grey", (0.36, 0.37, 0.38), (0.26, 0.27, 0.28), scale=6, roughness=0.6, metallic=0.15),
            "upper": paint("indnav_upper_grey", (0.46, 0.47, 0.47), (0.34, 0.35, 0.35), scale=6, roughness=0.6, metallic=0.1),
            "boot": paint("indnav_boot", (0.24, 0.09, 0.07), (0.15, 0.05, 0.04), scale=8, roughness=0.6),
        }
    )
    return m


class Dreadnought:
    """A steam battleship, bow toward +X, on the water line Z = 0 (see the
    module's notes). Animations: idle and sail."""

    RAKE = 0.05
    FUNNELS = (0.12, -0.2)
    FUNNEL_TOP = 1.02

    def __init__(self):
        m = self.m = _mats()
        self.root = empty("dreadnought")
        f = self.float = empty("float", parent=self.root)
        hull = self.hull = _IronHull(2.95, 0.74, 0.19, ram=0.03, counter=0.09, sheer=(0.02, 0.08), n=40)

        # The hull: grey plating, a red boot-topping, a team band and a
        # planked deck with seams.
        mb = MeshBuilder("dn_hull")
        mb.loft([hull.ring(s) for s in (-0.4, 0.0, 0.2, 0.4, 0.6, 0.8, 0.92, 1.0)], m["grey"], smooth=True, cap=False)
        rings = []
        for u in hull.us:
            x, h, z = hull.x(u, 1.0), hull.half(u, 1.0), hull.deck(u)
            rings.append([(x, -h, z - 0.02), (x, h, z - 0.02), (x, h, z + 0.003), (x, -h, z + 0.003)])
        mb.loft(rings, m["deck"])
        hull.band(mb, m["boot"], -0.05, 0.16, 0.0, 1.0)
        hull.band(mb, m["paint"], 0.72, 0.86, 0.04, 0.97)
        seam = tint(m["deck"], 0.6)
        for k in range(-5, 6):
            y = k * 0.06
            xs = [hull.x(u, 1.0) for u in hull.us if hull.half(u, 1.0) > abs(y) + 0.02]
            if len(xs) > 1:
                mb.box(((xs[0] + xs[-1]) / 2, y, hull.deck(0.5) + 0.004), (xs[-1] - xs[0], 0.004, 0.002), seam)
        # Rows of portholes along the sides.
        for side in (1, -1):
            for k in range(22):
                u = 0.08 + k * 0.04
                p = hull.at(u, 0.55, side, 0.002)
                mb.tube([p, (p[0], p[1] + side * 0.003, p[2])], 0.006, m["bore"], sides=8)
        mb.finish(parent=f)
        water_cut(parent=self.root)

        fb = MeshBuilder("foam")
        for side in (1, -1):
            rings = []
            for u in hull.us:
                x, h = hull.x(u, 0.0), hull.half(u, 0.0)
                w = 0.024 + 0.045 * max(0.0, 2 * u - 1) ** 2
                rings.append([(x, side * (h - 0.01), 0.0), (x, side * (h + w), 0.0), (x, side * (h + w), 0.006), (x, side * (h - 0.01), 0.008)])
            fb.loft(rings, m["foam"])
        fb.finish(parent=self.root)
        self.wake = _Wake(hull, m["froth"], self.root)

        # Turret houses: A forward, B raised over it, X aft.
        dz = hull.deck_z
        self._turret(1.0, dz(1.0), 0.0)
        box((0.36, 0.36, 0.1), (0.68, 0, dz(0.68) + 0.05), m["armour"], parent=f)
        cylinder(0.185, 0.1, (0.68, 0, dz(0.68) + 0.05), m["armour"], verts=32, parent=f)
        self._turret(0.68, dz(0.68) + 0.1, 0.0)
        self._turret(-1.0, dz(-1.0), math.pi)

        # The superstructure: a deckhouse from the bridge to the after mast,
        # a shelter deck over it.
        z0 = dz(0.0)
        self.zh = zh = z0 + 0.12
        box((1.0, 0.44, 0.12), (-0.08, 0, z0 + 0.06), m["upper"], parent=f)
        box((1.04, 0.5, 0.014), (-0.08, 0, zh + 0.007), m["deck"], parent=f)
        mb = MeshBuilder("deckhouse_ports")
        for side in (1, -1):
            for x in (-0.48, -0.36, -0.24, 0.0, 0.24, 0.32):
                mb.tube([(x, side * 0.22, z0 + 0.07), (x, side * 0.223, z0 + 0.07)], 0.008, m["bore"], sides=8)
        mb.finish(parent=f)
        zh += 0.014
        # The bridge: a conning tower and three stepped decks, a chart
        # house with windows, wings out to the sides.
        bx = 0.42
        cylinder(0.075, 0.14, (bx + 0.06, 0, zh + 0.07), m["armour"], verts=20, parent=f)
        box((0.1, 0.03, 0.012), (bx + 0.1, 0, zh + 0.13), m["bore"], parent=f, bevel=False)
        levels = ((0.24, 0.34, 0.09), (0.2, 0.28, 0.08), (0.16, 0.2, 0.08))
        z = zh
        for k, (w, d, h) in enumerate(levels):
            box((w, d, h), (bx - 0.02 * k, 0, z + h / 2), m["white"], parent=f)
            box((w + 0.02, d + (0.16 if k == 1 else 0.02), 0.012), (bx - 0.02 * k, 0, z + h + 0.006), m["deck"], parent=f)
            box((0.004, d - 0.04, 0.025), (bx - 0.02 * k + w / 2 + 0.001, 0, z + h * 0.62), m["glass"], parent=f, bevel=False)
            z += h + 0.012
        self.z_bridge = z

        # The tripod foremast behind the bridge, with a spotting top, a yard
        # and a topmast with the team pennant.
        mx = bx - 0.12
        foot = zh
        top = 1.72
        spot = 1.42
        mb = MeshBuilder("tripod")
        mb.tube([(mx, 0, foot), (mx, 0, spot)], 0.026, m["white"], sides=12)
        for side in (1, -1):
            mb.tube([(mx - 0.24, side * 0.17, foot), (mx, side * 0.012, spot - 0.04)], 0.016, m["white"], sides=10)
        mb.tube([(mx, 0, spot + 0.08), (mx, 0, top)], 0.012, m["timber"], sides=8, radius_end=0.008)
        mb.tube([(mx + 0.01, -0.3, spot - 0.1), (mx + 0.01, 0.3, spot - 0.1)], 0.008, m["timber"], sides=6)
        mb.finish(parent=f)
        box((0.18, 0.18, 0.09), (mx, 0, spot + 0.04), m["white"], parent=f)
        box((0.2, 0.2, 0.012), (mx, 0, spot - 0.006), m["upper"], parent=f)
        box((0.004, 0.14, 0.022), (mx + 0.091, 0, spot + 0.05), m["glass"], parent=f, bevel=False)
        box((0.185, 0.185, 0.018), (mx, 0, spot + 0.09), m["paint"], parent=f)
        self.pennant = Streamer(m["paint"], f, (mx, 0, top - 0.02), length=0.44, height=0.07, segments=5)

        # Two broad funnels, team bands, black tops, smoking.
        self.funnel_tops, self.smokes = [], []
        for k, fx in enumerate(self.FUNNELS):
            fun = empty("funnel", (fx, 0, zh), parent=f)
            fun.rotation_euler = (0, -self.RAKE, 0)
            h = self.FUNNEL_TOP - zh
            for r, a, b, mat in ((0.075, 0.0, h * 0.7, m["upper"]), (0.078, h * 0.58, h * 0.72, m["paint"]), (0.077, h * 0.72, h, m["black"]), (0.088, 0.0, 0.05, m["upper"])):
                cylinder(r, b - a, (0, 0, (a + b) / 2), mat, verts=24, parent=fun).scale = (1.35, 0.95, 1.0)
            cylinder(0.068, 0.01, (0, 0, h - 0.004), m["bore"], verts=20, parent=fun).scale = (1.35, 0.95, 1.0)
            ring(0.079, 0.008, (0, 0, h), m["black"], parent=fun, segments=24).scale = (1.35, 0.95, 1.0)
            cylinder(0.01, h + 0.05, (-0.115, 0, (h + 0.05) / 2), m["upper"], verts=8, parent=fun)
            self.funnel_tops.append(Vector((fx - math.sin(self.RAKE) * h, 0, zh + math.cos(self.RAKE) * h)))
            self.smokes.append(_Smoke(f, m["coal_smoke"], 10, seed=23 + 7 * k, lumps=0.3))

        # Boats on the skid beams between the funnels, ventilators.
        bm = {"hull": [m["white"], tint(m["white"], 0.95), tint(m["white"], 1.04)], "tar": m["white"], "inner": m["wood"], "deck": m["wood"], "foam": m["foam"]}
        for side in (1, -1):
            holder = empty("boat", (-0.04, side * 0.15, zh + 0.03), parent=f)
            Hull(0.26, 0.085, 0.045, rise=(0.012, 0.018), rake=(0.75, 0.7), deck=(0.06, 0.06), floor=0.008, wall=0.006, n=14).build(
                m, bm, parent=holder, strakes=2, ribs=(), tar=False, foam=False, stem=False, name="ship_boat"
            )
            for x in (-0.12, 0.04):
                box((0.02, 0.07, 0.03), (x, side * 0.15, zh + 0.012), m["wood"], parent=f)
            for vx in (-0.38, 0.2):
                vy = side * 0.17
                cylinder(0.016, 0.09, (vx, vy, zh + 0.045), m["white"], verts=10, parent=f)
                cowl = empty("cowl", (vx, vy, zh + 0.1), parent=f)
                cowl.rotation_euler = (0, 0, math.pi if side > 0 else 0.0)
                cylinder(0.027, 0.045, (0.01, 0, 0.0), m["white"], verts=12, radius_top=0.032, rot=(0, math.pi / 2 - 0.5, 0), parent=cowl)
                cylinder(0.025, 0.01, (0.027, 0, 0.011), m["bore"], verts=12, rot=(0, math.pi / 2 - 0.5, 0), parent=cowl)

        # The after superstructure and pole mainmast.
        ax = -0.52
        box((0.2, 0.26, 0.1), (ax, 0, zh + 0.05), m["white"], parent=f)
        box((0.22, 0.3, 0.012), (ax, 0, zh + 0.106), m["deck"], parent=f)
        cylinder(0.02, 1.3 - zh, (ax - 0.04, 0, (1.3 + zh) / 2), m["white"], verts=10, radius_top=0.014, parent=f)
        cylinder(0.008, 0.4, (ax - 0.04, 0, 1.12), m["timber"], verts=6, rot=(math.pi / 2, 0, 0), parent=f)
        mb = MeshBuilder("rigging")
        bow_x = hull.x(1.0, 1.0)
        for p, q in (((mx, 0, top - 0.05), (bow_x - 0.06, 0, hull.deck(1.0) + 0.02)), ((mx, 0, spot + 0.1), (ax - 0.04, 0, 1.28)), ((ax - 0.04, 0, 1.28), (hull.x(0.0, 1.0) + 0.1, 0, hull.deck(0.0)))):
            mb.tube([p, q], 0.0035, m["rope"], sides=4)
        for side in (1, -1):
            mb.tube([(mx, side * 0.29, spot - 0.1), (mx - 0.06, side * 0.05, spot - 0.25)], 0.0025, m["rope"], sides=4)
        mb.finish(parent=f)

        # The jack at the bow, the ensign at the stern.
        jx = bow_x - 0.06
        jz = hull.deck(1.0)
        cylinder(0.007, 0.22, (jx, 0, jz + 0.11), m["timber"], verts=6, parent=f)
        self.jack = _Flag(m["paint"], f, (jx - 0.005, 0, jz + 0.215), 0.12, 0.08, segments=3)
        sx = hull.x(0.0, 1.0) + 0.06
        staff = empty("staff", (sx, 0, hull.deck(0.0)), parent=f)
        staff.rotation_euler = (0, -0.22, 0)
        cylinder(0.009, 0.46, (0, 0, 0.23), m["timber"], verts=8, parent=staff)
        sphere(0.012, (0, 0, 0.465), m["gold"], subdiv=1, parent=staff)
        self.ensign = _Flag(m["paint"], staff, (-0.005, 0, 0.45), 0.28, 0.18, segments=5)
        self.pose("idle", 0.0)

    def _turret(self, x, z, facing):
        """A big armoured turret house: a rounded face, sloped roof, a team
        band round its roof edge, two plain short barrels."""
        m = self.m
        t = empty("turret", (x, 0, z), parent=self.float)
        t.rotation_euler = (0, 0, facing)
        cylinder(0.18, 0.03, (0, 0, 0.015), m["armour"], verts=32, parent=t)
        mb = MeshBuilder("turret_house")
        n = 16
        lower, upper = [], []
        for k in range(n):
            a = 2 * math.pi * k / n
            cx, cy = math.cos(a), math.sin(a)
            rx = 0.2 if cx > 0 else 0.17
            lower.append((rx * cx, 0.16 * cy, 0.02))
            upper.append((rx * cx * 0.88 - 0.01, 0.16 * cy * 0.92, 0.13))
        mb.loft([lower, upper], m["armour"], smooth=True)
        band = [(p[0] * 0.98, p[1] * 0.98, 0.13) for p in upper]
        mb.loft([band, [(p[0], p[1], 0.142) for p in band]], m["paint"])
        mb.box((-0.03, 0, 0.15), (0.08, 0.08, 0.035), m["armour"])
        mb.finish(parent=t)
        for y in (-0.055, 0.055):
            cylinder(0.024, 0.28, (0.29, y, 0.075), m["steel"], verts=12, radius_top=0.02, rot=(0, math.pi / 2, 0), parent=t)
            cylinder(0.011, 0.006, (0.432, y, 0.075), m["bore"], verts=10, rot=(0, math.pi / 2, 0), parent=t)
        return t

    def face(self, direction):
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def _smoke(self, t, drift, rise, spread):
        for k, (top, smoke) in enumerate(zip(self.funnel_tops, self.smokes)):
            n = len(smoke.puffs)
            for i in range(n):
                age = (t + (i + 0.5 * k) / n) % 1.0
                wob = 0.025 * math.sin(2 * math.pi * (age * 1.5 + i * 0.37 + k * 0.3))
                at = top + Vector((drift * age**0.9, wob, rise * age**0.8))
                radius = 0.045 + spread * age**0.7
                alpha = 0.7 * _smooth(age / 0.12) * (1.0 - age) ** 1.5
                smoke.put(i, at, radius, alpha)

    def pose(self, anim, t):
        s = math.sin(2 * math.pi * t)
        f = self.float
        if anim == "sail":
            self.wake.pose(t)
            f.location = (0, 0, 0.009 * s)
            f.rotation_euler = (0.005 * math.sin(2 * math.pi * t + 0.8), -0.01 * math.cos(2 * math.pi * t), 0)
            self._smoke(t, -0.85, 0.38, 0.12)
            self.pennant.pose(t, amp=0.15)
            self.ensign.pose(t, amp=0.18, droop=-0.08)
            self.jack.pose(t + 0.3, amp=0.2, droop=-0.05)
        else:
            self.wake.clear()
            f.location = (0, 0, 0.006 * s)
            f.rotation_euler = (0.013 * math.sin(2 * math.pi * t + 1.0), 0.005 * s, 0)
            self._smoke(t, -0.2, 0.55, 0.1)
            self.pennant.pose(t, amp=0.3, droop=0.3)
            self.ensign.pose(t, amp=0.25, droop=-0.55)
            self.jack.pose(t + 0.3, amp=0.25, droop=-0.5)


PORTRAIT_FRAMING = {"heavy_warship": ((0.0, 0.0, 0.55), 3.3)}

UNITS = {"heavy_warship": Dreadnought}
