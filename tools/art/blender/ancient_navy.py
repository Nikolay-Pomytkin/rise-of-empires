"""Antiquity's heavy warship (the heavy warship line's tier 1): one look for
every culture, in the team colour. See render_all.py, "Eras", and
galleon.py for the line's plain look.

`WarGalley` is a big oared flagship of our own design, about 2.8 tiles long
and half again as broad as the trireme (`ancient_engines.Trireme`), whose
rig it builds on:
- a deep, beamy hull with ochre-red upper strakes over a pitch-black bottom,
  a bronze-sheathed stem curling back into a volute over a heavy ram, and a
  big painted eye on each bow;
- a covered fighting deck the length of the ship behind a bulwark of team
  panels hung with round shields;
- two banks of long oars a side through ports in the hull;
- a timber fighting tower on the foredeck and a lower one aft, both with
  team-painted sides and merlons;
- a tall mainmast with a wide square team sail, and a little foremast raked
  over the bow with a canvas sail;
- a tall curling stern fan over a steering deck under a team canopy, with
  two steering oars.

It has the plain warship's `idle` (oars held level, sails slack) and `sail`
(both banks sweeping together, the sails full, a wake), floating on the
water line (Z = 0) with a holdout disc hiding what dips below.

Materials are named `ancnav_*` (`kit.paint` keeps one material per name).
"""

import math

from mathutils import Vector

from ancient_engines import Trireme, _mats as _engine_mats
from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere, tiled_gable
from models import Hull, Oar, Streamer, _root, boat_mats, rod, sail_cloth, stretch, wake, water_cut


def _mats():
    m = _engine_mats()
    m.update(
        {
            "ancnav_tower": paint("ancnav_tower", (0.5, 0.36, 0.22), (0.33, 0.22, 0.13), scale=10),
            "ancnav_dark": paint("ancnav_dark_beam", (0.26, 0.17, 0.1), (0.16, 0.1, 0.06), scale=10),
        }
    )
    return m


class WarGalley(Trireme):
    """A broad two-banked war galley with fighting towers, bow toward +X (see
    the module's notes). It keeps the trireme's rig contract (`face`, `pose`,
    the sheets and the oars' dip) and adds the foremast's sail to the pose."""

    def __init__(self):
        m = self.m = _mats()
        bm = dict(boat_mats(m))
        bm["hull"] = [
            paint("ancnav_ochre", (0.44, 0.17, 0.1), (0.28, 0.1, 0.06), scale=12, roughness=0.6),
            paint("ancnav_ochre_b", (0.38, 0.15, 0.09), (0.24, 0.09, 0.05), scale=12, roughness=0.6),
            paint("ancnav_ochre_c", (0.48, 0.2, 0.12), (0.31, 0.12, 0.07), scale=12, roughness=0.6),
        ]
        bm["tar"] = paint("ancnav_pitch", (0.085, 0.075, 0.07), (0.05, 0.045, 0.04), scale=10, roughness=0.55)
        self.bm = bm
        self.root = empty("war_galley")
        f = self.float = empty("float", parent=self.root)
        hull = self.hull = Hull(2.8, 0.74, 0.34, rise=(0.26, 0.1), rake=(0.86, 0.9), deck=(0.12, 0.1), floor=0.3, wall=0.035, x0=-0.05, n=44)
        _, foam = hull.build(m, bm, parent=f, strakes=6, rail=m["anc_beam"], cap=m["anc_beam"], ribs=(), name="war_galley")
        foam.parent = self.root
        water_cut(parent=self.root)
        self.wake = wake(hull, bm["foam"], parent=self.root, bow=0.9, stern=0.8, spread=0.36, width=0.09)
        bronze, gold, team = m["anc_bronze"], m["gold"], m["team"]
        xb, xs = hull.stations[-1][0], hull.stations[0][0]
        self.xb, self.xs = xb, xs

        # The ram: a heavy three-finned bronze beak at the water line, a
        # second above it, and the stem sheathed in bronze, curling back
        # into a volute.
        x_ram = xb - 0.06
        cylinder(0.09, 0.42, (x_ram + 0.2, 0, 0.06), bronze, verts=8, radius_top=0.016, rot=(0, math.radians(90), 0), parent=f)
        for z, w in ((0.02, 0.24), (0.07, 0.3), (0.12, 0.24)):
            cylinder(w / 2, 0.36, (x_ram + 0.18, 0, z), bronze, verts=4, radius_top=0.004, rot=(0, math.radians(90), 0), parent=f).scale = (1, 1.0, 0.1)
        box((0.26, 0.07, 0.2), (x_ram + 0.06, 0, 0.11), bronze, parent=f)
        top_b = hull.top(xb)
        cylinder(0.04, 0.2, (xb + 0.08, 0, top_b - 0.05), bronze, verts=8, radius_top=0.01, rot=(0, math.radians(90), 0), parent=f)
        mb = MeshBuilder("stem_volute")
        pts = [(xb - 0.01, 0, top_b - 0.06), (xb + 0.04, 0, top_b + 0.06), (xb + 0.03, 0, top_b + 0.2), (xb - 0.04, 0, top_b + 0.27), (xb - 0.11, 0, top_b + 0.23), (xb - 0.1, 0, top_b + 0.16), (xb - 0.05, 0, top_b + 0.17)]
        mb.tube(pts, 0.036, bronze, radius_end=0.016)
        mb.finish(parent=f)
        for side in (1, -1):
            x = xb - 0.3
            y = side * (hull.half(x) + 0.014)
            z = hull.top(x) - 0.12
            rot = (math.radians(90), 0, 0)
            cylinder(0.08, 0.01, (x, y, z), m["marble"], verts=20, rot=rot, parent=f).scale = (1.6, 1, 0.7)
            ring(0.081, 0.007, (x, y + side * 0.004, z), bronze, rot=rot, segments=20, parent=f).scale = (1.6, 0.7, 1)
            cylinder(0.04, 0.014, (x + 0.014, y + side * 0.004, z), m["window"], verts=14, rot=rot, parent=f)

        # Two banks of oars a side, through ports in the hull: the upper in
        # leather sleeves under the bulwark, the lower near the water.
        self.oars = []
        span = (-0.92, 0.78)
        for bank, (n, z, length, shift) in enumerate(((12, 0.25, 1.12, 0.0), (11, 0.15, 0.98, 0.07))):
            for side in (1, -1):
                for k in range(n):
                    x = span[0] + shift + (span[1] - span[0] - shift) * k / (n - 1)
                    st = min(hull.stations, key=lambda s, x=x: abs(s[0] - x))
                    y = side * (hull._out_y(st, z) + 0.004)
                    cylinder(0.026, 0.016, (x, y, z), m["leather"] if bank else m["window"], verts=10, rot=(math.radians(90), 0, 0), parent=f)
                    self.oars.append((Oar(m, (x, y, z), side, length, 0.08, blade=(0.17, 0.055), r=0.013, parent=f), "upper" if bank == 0 else "lower"))

        # The fighting deck: planked over the rowers from end to end, with a
        # bulwark of team panels between posts and shields hung over it.
        z_deck = self.z_deck = hull.top(0.0) + 0.01
        x0, x1 = -1.0, 0.98
        mb = MeshBuilder("fighting_deck")
        n = 24
        rings = []
        for k in range(n + 1):
            x = x0 + (x1 - x0) * k / n
            h = hull.half(x) - 0.01
            z = max(z_deck, hull.top(x) - 0.01)
            rings.append([(x, -h, z - 0.025), (x, h, z - 0.025), (x, h, z + 0.005), (x, -h, z + 0.005)])
        mb.loft(rings, bm["deck"])
        for side in (1, -1):
            panel, cap = [], []
            for k in range(n + 1):
                x = x0 + (x1 - x0) * k / n
                h = side * (hull.half(x) + 0.006)
                z = max(z_deck, hull.top(x) - 0.01)
                panel.append([(x, h, z + 0.1), (x, h, z), (x, h - side * 0.016, z), (x, h - side * 0.016, z + 0.1)])
                cap.append((x, h - side * 0.008, z + 0.105))
            mb.loft(panel, team)
            mb.tube(cap, 0.013, m["anc_beam"], sides=6)
            for k in range(0, n + 1, 3):
                x = x0 + (x1 - x0) * k / n
                h = side * (hull.half(x) + 0.004)
                z = max(z_deck, hull.top(x) - 0.01)
                mb.box((x, h, z + 0.05), (0.024, 0.03, 0.11), m["anc_beam"])
        mb.finish(parent=f)
        for side in (1, -1):
            for k in range(10):
                x = -0.86 + k * 0.19
                y = side * (hull.half(x) + 0.03)
                z = max(z_deck, hull.top(x) - 0.01) + 0.06
                rot = (math.radians(90), 0, 0)
                cylinder(0.062, 0.016, (x, y, z), m["anc_hide"] if k % 2 else team, verts=16, rot=rot, parent=f)
                ring(0.062, 0.008, (x, y + side * 0.008, z), bronze, rot=rot, segments=16, parent=f)
                sphere(0.018, (x, y + side * 0.014, z), bronze, subdiv=1, parent=f)

        # Fighting towers: a tall one on the foredeck, a lower one aft.
        self._tower(0.6, 0.3, 0.42)
        self._tower(-0.62, 0.26, 0.28)
        # Amphorae and coiled rope on deck.
        for x, y in ((0.28, 0.16), (0.34, 0.2), (-0.32, -0.18)):
            sphere(0.04, (x, y, z_deck + 0.05), m["roof_tile"], scale=(1, 1, 1.3), subdiv=2, parent=f)
            cylinder(0.014, 0.035, (x, y, z_deck + 0.11), m["roof_tile"], verts=8, parent=f)
        ring(0.05, 0.013, (0.24, -0.2, z_deck + 0.02), m["rope"], segments=12, parent=f)

        # The stern: a tall fan of curling timbers, gilt, over the steering
        # deck and its team canopy, and two steering oars.
        top_s = hull.top(xs)
        for k, dy in enumerate((-0.08, -0.04, 0.0, 0.04, 0.08)):
            mb = MeshBuilder("aplustre")
            h = 0.66 + 0.06 * (k in (1, 2, 3)) + 0.04 * (k == 2)
            mb.tube([(xs + 0.06, dy * 0.3, top_s - 0.05), (xs - 0.08, dy * 0.6, top_s + 0.18), (xs - 0.07, dy, top_s + h * 0.75), (xs + 0.06, dy * 1.4, top_s + h), (xs + 0.18, dy * 1.6, top_s + h - 0.09)], 0.036, bm["hull"][1], radius_end=0.012)
            mb.finish(parent=f)
            sphere(0.02, (xs + 0.18, dy * 1.6, top_s + h - 0.09), gold, subdiv=1, parent=f)
        xc0, xc1 = xs + 0.2, xs + 0.5
        zc = hull.top(xc0 + 0.1) + 0.0
        for x in (xc0, xc1):
            for side in (1, -1):
                cylinder(0.014, 0.3, (x, side * (hull.half(x) - 0.06), zc + 0.15), m["anc_beam"], verts=6, parent=f)
        canopy = _root((xc0 + xc1) / 2, 0, zc + 0.31)
        canopy.parent = f
        tiled_gable(xc1 - xc0 + 0.06, (hull.half(xc1) - 0.04) * 2, 0.11, (0, 0, 0), team, style="thatch", overhang=0.03, thickness=0.02, seed=11, parent=canopy)
        for side in (1, -1):
            xo = xs + 0.34
            lock = (xo, side * (hull.half(xo) + 0.06), hull.top(xo) + 0.04)
            blade_end = (xo - 0.4, side * (hull.half(xo) + 0.18), -0.05)
            stretch(rod(0.018, m["wood"], parent=f), lock, blade_end)
            d = (Vector(blade_end) - Vector(lock)).normalized()
            c = Vector(blade_end) - d * 0.1
            box((0.22, 0.012, 0.09), tuple(c), m["wood"], parent=f).rotation_euler = (0, math.atan2(-d.z, -d.x) * -1, 0)
            box((0.05, 0.05, 0.05), lock, m["anc_beam"], parent=f)

        # The mainmast, its yard and the big team sail, stays and shrouds,
        # and a long team streamer.
        mx = 0.0
        top = 2.0
        cylinder(0.042, top - z_deck, (mx, 0, (top + z_deck) / 2), m["wood"], verts=12, radius_top=0.028, parent=f)
        box((0.07, 0.07, 0.08), (mx, 0, top - 0.02), m["anc_beam"], parent=f)
        self.pennant = Streamer(team, f, (mx, 0, top + 0.02), length=0.5, height=0.13, segments=5)
        for p in ((xb - 0.05, 0, top_b + 0.2), (xs + 0.12, 0, top_s + 0.3)):
            stretch(rod(0.006, m["rope"], parent=f), (mx, 0, top - 0.05), p)
        for side in (1, -1):
            for x in (mx - 0.14, mx + 0.12):
                stretch(rod(0.005, m["rope"], parent=f), (mx, 0, top - 0.14), (x, side * hull.half(x), z_deck + 0.1))
        self.brace_angle = math.radians(20)
        self.yard = empty("yard", (mx, 0, 0), parent=f)
        self.yard.rotation_euler = (0, 0, self.brace_angle)
        self.yard_z = yard_z = top - 0.14
        mb = MeshBuilder("yard")
        mb.tube([(0.05, -0.92, yard_z + 0.05), (0.05, 0.0, yard_z), (0.05, 0.92, yard_z + 0.05)], 0.021, m["wood"], radius_end=0.012)
        mb.finish(parent=self.yard)
        self.sail_h = 0.98
        self.sail = sail_cloth(1.7, self.sail_h, 0.3, team, seams=bm["sailcloth"], parent=self.yard, loc=(0.08, 0, yard_z - 0.01), nu=12, nv=9, name="galley_mainsail")
        self.sheets = [(rod(0.005, m["rope"], parent=f), s_) for s_ in (-1, 1)]

        # The foremast, raked out over the bow, with a small canvas sail.
        fx, fz = 0.9, hull.top(0.9) + 0.01
        fore = empty("foremast", (fx, 0, fz), parent=f)
        fore.rotation_euler = (0, math.radians(32), 0)
        cylinder(0.024, 0.78, (0, 0, 0.39), m["wood"], verts=10, radius_top=0.016, parent=fore)
        self.foreyard = empty("foreyard", (0, 0, 0.7), parent=fore)
        self.foreyard.rotation_euler = (0, math.radians(-32), self.brace_angle)
        mb = MeshBuilder("foreyard")
        mb.tube([(0.03, -0.36, 0.02), (0.03, 0.0, 0.0), (0.03, 0.36, 0.02)], 0.012, m["wood"], radius_end=0.008)
        mb.finish(parent=self.foreyard)
        self.foresail = sail_cloth(0.66, 0.4, 0.16, bm["sailcloth"], parent=self.foreyard, loc=(0.04, 0, -0.01), nu=8, nv=6, name="galley_foresail")
        rake = math.radians(32)
        stretch(rod(0.005, m["rope"], parent=f), (mx, 0, top - 0.3), (fx + math.sin(rake) * 0.74, 0, fz + math.cos(rake) * 0.74))

    def _tower(self, x, w, h):
        """A square timber fighting tower on the deck at x: corner posts,
        team-painted sides with a dark frame, a walk round its top behind
        merlons, and a team pennant."""
        m, f = self.m, self.float
        z = self.z_deck
        box((w, w, h), (x, 0, z + h / 2), m["ancnav_tower"], parent=f)
        for side in (1, -1):
            box((w - 0.05, 0.006, h - 0.08), (x, side * (w / 2 + 0.002), z + h / 2), m["team"], parent=f, bevel=False)
            box((0.006, w - 0.05, h - 0.08), (x + side * (w / 2 + 0.002), 0, z + h / 2), m["team"], parent=f, bevel=False)
        for sx in (1, -1):
            for sy in (1, -1):
                box((0.03, 0.03, h + 0.02), (x + sx * w / 2, sy * w / 2, z + h / 2 + 0.01), m["ancnav_dark"], parent=f)
        box((w + 0.05, w + 0.05, 0.025), (x, 0, z + h + 0.0125), m["ancnav_dark"], parent=f)
        mw = (w + 0.05) / 5
        for k in range(5):
            if k % 2:
                continue
            u = -(w + 0.05) / 2 + mw * (k + 0.5)
            for side in (1, -1):
                box((mw, 0.025, 0.06), (x + u, side * (w + 0.025) / 2, z + h + 0.055), m["ancnav_tower"], parent=f)
                box((0.025, mw, 0.06), (x + side * (w + 0.025) / 2, u, z + h + 0.055), m["ancnav_tower"], parent=f)
        cylinder(0.008, 0.28, (x, 0, z + h + 0.14), m["timber"], verts=6, parent=f)
        self.tower_flags = getattr(self, "tower_flags", [])
        self.tower_flags.append(Streamer(m["team"], f, (x, 0, z + h + 0.27), length=0.2, height=0.07, segments=4))

    def pose(self, anim, t):
        super().pose(anim, t)
        self.foresail.scale = self.sail.scale
        for k, flag in enumerate(self.tower_flags):
            if anim == "sail":
                flag.pose(t + 0.2 * (k + 1), amp=0.18)
            else:
                flag.pose(t + 0.2 * (k + 1), amp=0.3, droop=0.3)


# Portrait framing (look-at target, framed size) and render bounds: the
# heavy warship is broader and taller than the warship.
PORTRAIT_FRAMING = {"heavy_warship": ((0.0, 0.0, 0.75), 3.5)}

UNITS = {"heavy_warship": WarGalley}
