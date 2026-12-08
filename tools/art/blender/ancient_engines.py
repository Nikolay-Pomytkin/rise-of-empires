"""Antiquity's engines of war (tier 1 of the catapult, trebuchet and warship
lines): one look for every culture, in the team colour. See render_all.py,
"Eras", and siege.py for the engines' animations.

- The Catapult (the catapult's line) is `siege.Catapult`: a torsion
  catapult throwing from a bucket, an engine of Antiquity already. (The
  plain `catapult` sheet is the Middle Ages' Bombard, `siege.Bombard`.)
- `Onager` (the trebuchet's line): a single arm sprung from one great
  rope skein, twisted by iron washers on the outside of a heavy timber
  frame on low wheels, a sling at the arm's end, and a tall braced buffer
  with a team cushion that stops the arm. `idle` and `walk` are wound back
  and loaded; `attack` is one shot, the first frame the arm mid-swing with
  the stone still in the sling (the game looses it then), the sling
  whipped over and empty by the second, and the last frame wound back down
  with a new stone.
- `Trireme` (the warship's line): a long, low, black-pitched war galley
  rowed by three banks of oars a side (the upper bank from an outrigger
  with a team band), a three-finned bronze ram at the water line, a big
  painted eye on each bow, a curling fan at the stern over a steering
  deck, two steering oars, and a short mast with a wide square team sail.
  It has the plain warship's `idle` (oars held level, the sail slack) and
  `sail` (all three banks sweeping together, the sail full, a wake).

Materials are named `anc_*` (`kit.paint` keeps one material per name).
"""

import math

from mathutils import Matrix, Vector

from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere, tint
from models import BM, Hull, Oar, Streamer, boat_mats, rod, sail_cloth, stretch, wake, water_cut
from siege import Catapult, _Engine, _keyframes, _pennant, _wheel


def _mats():
    m = BM()
    m.update(
        {
            "anc_oak": paint("anc_oak", (0.44, 0.3, 0.18), (0.28, 0.18, 0.1), scale=10),
            "anc_beam": paint("anc_beam", (0.34, 0.22, 0.13), (0.22, 0.14, 0.08), scale=10),
            "anc_bronze": paint("anc_bronze", (0.7, 0.5, 0.24), (0.45, 0.3, 0.12), scale=8, roughness=0.35, metallic=0.65),
            "anc_sinew": paint("anc_sinew", (0.62, 0.52, 0.38), (0.42, 0.34, 0.22), scale=24),
            "anc_hide": paint("anc_hide", (0.56, 0.42, 0.28), (0.38, 0.27, 0.16), scale=8),
            "anc_stone": paint("anc_stone", (0.58, 0.55, 0.5), (0.4, 0.38, 0.34), scale=7),
        }
    )
    return m


# The onager ----------------------------------------------------------------------


class Onager(_Engine):
    """A heavy torsion engine with one arm and a sling. Built facing +X: the
    arm springs from a skein of sinew rope across the middle of the frame,
    twisted tight by two iron washers with levers on the outside of the side
    beams; wound back, it lies over the rear of the frame, its sling and
    stone in a trough; loosed, it swings up into the team cushion of the
    buffer frame in front, and the sling whips the stone over the top."""

    SPOKES = 8
    PIVOT = (-0.05, 0.0, 0.34)
    ARM = 0.98
    SLING = 0.46
    COCKED = math.radians(-76)
    STRUCK = math.radians(14)
    DRUM = (-0.98, 0.0, 0.4)

    def __init__(self):
        super().__init__("onager")
        m = self.m = _mats()
        b = self.body
        oak, beam, iron, bronze = m["anc_oak"], m["anc_beam"], m["iron"], m["anc_bronze"]
        px, _, pz = self.PIVOT

        # The frame: two great side beams on cross beams, iron-strapped at
        # the joints, on four low spoked wheels.
        for y in (-0.3, 0.3):
            box((2.02, 0.14, 0.17), (-0.15, y, 0.27), beam, parent=b)
            for x in (-1.0, -0.45, 0.35, 0.72):
                box((0.05, 0.15, 0.18), (x, y, 0.27), iron, parent=b)
        for x in (-1.08, -0.62, 0.45, 0.78):
            box((0.12, 0.74, 0.1), (x, 0, 0.27), beam, parent=b)
        for x in (-0.68, 0.5):
            cylinder(0.03, 0.92, (x, 0, 0.17), iron, verts=8, rot=(math.pi / 2, 0, 0), parent=b)
            for y in (-0.44, 0.44):
                self.wheels.append(_wheel(m, b, (x, y, 0.17), 0.17, 0.08, spokes=self.SPOKES))

        # The skein, through both beams, and the washers twisting it.
        cylinder(0.09, 0.76, self.PIVOT, m["anc_sinew"], verts=16, rot=(math.pi / 2, 0, 0), parent=b)
        for k in range(7):
            ring(0.088, 0.01, (px, -0.27 + 0.09 * k, pz), tint(m["anc_sinew"], 0.75), rot=(math.pi / 2, 0, 0), segments=16, parent=b)
        for y in (-0.39, 0.39):
            ring(0.11, 0.03, (px, y, pz), bronze, rot=(math.pi / 2, 0, 0), segments=20, parent=b)
            box((0.3, 0.04, 0.035), (px, y * 1.06, pz), iron, rot=(0, 0.6, 0), parent=b)
            box((0.035, 0.04, 0.24), (px, y * 1.06, pz), iron, rot=(0, 0.6, 0), parent=b)
            box((0.06, 0.05, 0.08), (px - 0.13, y * 1.06, pz + 0.12), iron, parent=b)  # the pawl

        # The buffer: two raked posts braced forward, a crossbeam and a team
        # cushion stuffed with straw, which the arm strikes.
        bx, bz = 0.24, 0.92
        for y in (-0.24, 0.24):
            post = rod(0.05, beam, parent=b, verts=8)
            stretch(post, (bx - 0.04, y, 0.32), (bx + 0.06, y, bz + 0.12))
            brace = rod(0.035, beam, parent=b, verts=8)
            stretch(brace, (bx + 0.03, y, bz - 0.08), (0.76, y, 0.34))
        box((0.13, 0.62, 0.12), (bx + 0.06, 0, bz + 0.07), beam, parent=b)
        sphere(0.11, (bx - 0.04, 0, bz - 0.01), m["team"], scale=(0.6, 2.3, 0.9), parent=b)
        for y in (-0.15, 0.0, 0.15):
            ring(0.075, 0.008, (bx - 0.04, y, bz - 0.01), m["rope"], rot=(math.pi / 2, 0, 0), segments=12, parent=b).scale = (0.75, 1.0, 1.15)

        # The trough the sling lies in, and the windlass at the back.
        box((0.6, 0.2, 0.03), (-0.78, 0, 0.37), oak, parent=b)
        for y in (-0.1, 0.1):
            box((0.6, 0.02, 0.06), (-0.78, y, 0.4), oak, parent=b)
        cylinder(0.07, 0.6, self.DRUM, oak, verts=12, rot=(math.pi / 2, 0, 0), parent=b)
        for y in (-0.33, 0.33):
            box((0.12, 0.06, 0.2), (self.DRUM[0], y, self.DRUM[2] - 0.08), beam, parent=b)
            for k in range(2):
                box((0.024, 0.024, 0.34), (self.DRUM[0], y * 1.12, self.DRUM[2]), m["wood"], rot=(0, k * math.pi / 2 + 0.3, 0), parent=b)

        # The arm, bound with rope and iron, and its sling.
        self.arm = empty("arm", self.PIVOT, parent=b)
        cylinder(0.055, self.ARM, (0, 0, self.ARM / 2), oak, verts=10, radius_top=0.04, parent=self.arm)
        for z in (0.12, 0.3, 0.5, 0.7):
            ring(0.054 - z * 0.015, 0.011, (0, 0, z), m["rope"] if z < 0.4 else iron, segments=12, parent=self.arm)
        box((0.05, 0.05, 0.08), (0, 0, self.ARM - 0.02), iron, parent=self.arm)
        self.sling = [rod(0.007, m["rope"], parent=b), rod(0.007, m["rope"], parent=b)]
        self.pouch = empty("pouch", parent=b)
        sphere(0.07, (0, 0, -0.02), m["anc_hide"], scale=(1.25, 1.1, 0.55), parent=self.pouch)
        self.stone = sphere(0.068, (0, 0, 0.03), m["anc_stone"], subdiv=2, parent=self.pouch)
        self.rope = rod(0.009, m["rope"], parent=b)
        # Spare stones on the frame.
        for x, y in ((-0.5, 0.2), (-0.4, 0.22), (-0.46, -0.2)):
            sphere(0.06, (x, y, 0.4), m["anc_stone"], subdiv=2, parent=b)
        self.pennant = _pennant(m, b, (0.76, -0.3, 0.36), 0.8)
        self.pose("idle", 0.0)

    def _point(self, angle, reach):
        return Vector(self.PIVOT) + Vector((math.sin(angle), 0, math.cos(angle))) * reach

    def _cocked_pouch(self):
        tip = self._point(self.COCKED, self.ARM)
        return Vector((tip.x + 0.3, 0, 0.42))

    def _set_arm(self, angle, pouch, loaded, hauled):
        self.arm.rotation_euler = (0, angle, 0)
        tip = self._point(angle, self.ARM)
        self.pouch.location = pouch
        d = Vector(pouch) - tip
        # The pouch's two cords, either side of the stone.
        for cord, y in zip(self.sling, (-0.05, 0.05)):
            stretch(cord, tip, Vector(pouch) + Vector((0, y, 0)))
        self.pouch.rotation_euler = (0, math.atan2(d.x, d.z) + math.pi / 2 if d.length > 1e-6 else 0, 0)
        self.stone.hide_render = not loaded
        stretch(self.rope, Vector(self.DRUM) + Vector((0, 0, 0.06)), self._point(angle, self.ARM * 0.75))
        self.rope.hide_render = not hauled

    def pose(self, anim, t):
        if anim == "walk":
            self._roll(t)
            self._set_arm(self.COCKED, self._cocked_pouch(), True, True)
            self._stir(t, 0.4)
            return
        self._still()
        if anim != "attack":
            self._set_arm(self.COCKED, self._cocked_pouch(), True, True)
            self._stir(t)
            return
        # One shot: the arm flies up into the cushion, the sling whipping
        # the stone over the top; a rebound, then wound back down and a new
        # stone laid in the sling.
        angle = _keyframes(
            [
                (0.0, math.radians(-22)),
                (0.12, self.STRUCK),
                (0.22, math.radians(-8)),
                (0.32, math.radians(2)),
                (0.85, self.COCKED),
            ],
            t,
        )
        tip = self._point(angle, self.ARM)
        if t < 0.06:
            # Trailing behind the arm, still full.
            pouch = tip + Vector((math.sin(angle - 2.0), 0, math.cos(angle - 2.0))) * self.SLING
        elif t < 0.2:
            # Whipped over the top, empty.
            pouch = tip + Vector((math.sin(angle + 0.7), 0, math.cos(angle + 0.7))) * self.SLING
        elif t < 0.8:
            pouch = tip + Vector((0.04, 0, -self.SLING))
        else:
            pouch = self._cocked_pouch()
        pouch.z = max(pouch.z, 0.08)
        self._set_arm(angle, pouch, t < 0.06 or t > 0.8, t > 0.34)
        jolt = math.exp(-((t - 0.12) / 0.06) ** 2)
        self.body.rotation_euler = (0, 0.035 * jolt, 0)
        self.body.location = (0, 0, 0.02 * jolt)
        self._stir(t, 0.35)


# The trireme ---------------------------------------------------------------------


class Trireme:
    """A trireme about 2.7 tiles long, bow toward +X: a long, narrow hull
    pitched black, the upper oars worked from an outrigger along each side
    (team band), the middle and lower banks through ports in the hull, the
    lowest just above the water in leather sleeves; a three-finned bronze
    ram with a smaller ram above it, painted eyes, a curling stern fan over
    a steering deck with two steering oars, a deck down the middle, and a
    short mast with a wide square team sail."""

    def __init__(self):
        m = self.m = _mats()
        bm = dict(boat_mats(m))
        bm["hull"] = [
            paint("anc_pitch", (0.085, 0.075, 0.07), (0.05, 0.045, 0.04), scale=12, roughness=0.55),
            paint("anc_pitch_b", (0.1, 0.085, 0.075), (0.06, 0.05, 0.045), scale=12, roughness=0.55),
            paint("anc_pitch_c", (0.12, 0.1, 0.085), (0.07, 0.06, 0.05), scale=12, roughness=0.55),
        ]
        bm["tar"] = paint("anc_hull_tar", (0.09, 0.08, 0.07), (0.05, 0.04, 0.04), scale=10)
        self.bm = bm
        self.root = empty("trireme")
        f = self.float = empty("float", parent=self.root)
        hull = self.hull = Hull(2.7, 0.5, 0.26, rise=(0.2, 0.06), rake=(0.86, 0.92), deck=(0.1, 0.08), floor=0.19, wall=0.03, x0=-0.05, n=44)
        body, foam = hull.build(m, bm, parent=f, strakes=5, rail=None, cap=m["anc_beam"], ribs=(), name="trireme")
        foam.parent = self.root
        water_cut(parent=self.root)
        self.wake = wake(hull, bm["foam"], parent=self.root, bow=0.8, stern=0.7, spread=0.3, width=0.08)
        bronze, gold, team = m["anc_bronze"], m["gold"], m["team"]
        xb, xs = hull.stations[-1][0], hull.stations[0][0]

        # The ram: a three-finned bronze beak at the water line, and a
        # smaller one above it on the stem.
        x_ram = xb - 0.06
        cylinder(0.07, 0.36, (x_ram + 0.18, 0, 0.05), bronze, verts=8, radius_top=0.014, rot=(0, math.radians(90), 0), parent=f)
        for z, w in ((0.02, 0.2), (0.06, 0.24), (0.1, 0.2)):
            cylinder(w / 2, 0.3, (x_ram + 0.16, 0, z), bronze, verts=4, radius_top=0.004, rot=(0, math.radians(90), 0), parent=f).scale = (1, 1.0, 0.1)
        box((0.22, 0.05, 0.16), (x_ram + 0.06, 0, 0.09), bronze, parent=f)
        top_b = hull.top(xb)
        cylinder(0.03, 0.16, (xb + 0.06, 0, top_b - 0.03), bronze, verts=8, radius_top=0.008, rot=(0, math.radians(90), 0), parent=f)
        mb = MeshBuilder("stem_head")
        mb.tube([(xb - 0.01, 0, top_b - 0.05), (xb + 0.03, 0, top_b + 0.05), (xb + 0.01, 0, top_b + 0.14), (xb - 0.04, 0, top_b + 0.17)], 0.028, bm["hull"][1], radius_end=0.014)
        mb.finish(parent=f)
        # The eyes: an almond of white with a dark iris and a bronze ring.
        for side in (1, -1):
            x = xb - 0.24
            y = side * (hull.half(x) + 0.012)
            z = hull.top(x) - 0.09
            rot = (math.radians(90), 0, 0)
            cylinder(0.065, 0.01, (x, y, z), m["marble"], verts=20, rot=rot, parent=f).scale = (1.6, 1, 0.7)
            ring(0.066, 0.006, (x, y + side * 0.004, z), m["lacquer"], rot=rot, segments=20, parent=f).scale = (1.6, 0.7, 1)
            cylinder(0.034, 0.014, (x + 0.012, y + side * 0.004, z), m["window"], verts=14, rot=rot, parent=f)

        # The outrigger along each side, its face painted in the team
        # colour, with the upper bank's thole pins on it.
        self.oars = []
        x0, x1 = -0.95, 0.88
        z_out = lambda x: hull.top(x) + 0.03  # noqa: E731
        for side in (1, -1):
            pts_face, pts_top = [], []
            for k in range(13):
                x = x0 + (x1 - x0) * k / 12
                y = side * (hull.half(x) + 0.075)
                pts_face.append((x, y, z_out(x)))
            mb = MeshBuilder("outrigger")
            mb.tube(pts_face, 0.032, team, sides=6)
            mb.finish(parent=f)
            for x in (x0, -0.35, 0.3, x1):
                stretch(rod(0.014, m["anc_beam"], parent=f), (x, side * (hull.half(x) - 0.02), hull.top(x) - 0.01), (x, side * (hull.half(x) + 0.075), z_out(x)))

        # Oar ports for the middle and lower banks.
        n_upper, n_mid, n_low = 11, 11, 10
        span = (-0.85, 0.78)

        def xs_of(n, shift):
            return [span[0] + shift + (span[1] - span[0]) * k / (n - 1) for k in range(n)]

        for side in (1, -1):
            for x in xs_of(n_upper, 0.0):
                lock = (x, side * (hull.half(x) + 0.075), z_out(x) + 0.02)
                self.oars.append((Oar(m, lock, side, 0.98, 0.12, blade=(0.15, 0.05), r=0.011, parent=f), "upper"))
            for x in xs_of(n_mid, 0.07):
                st = min(hull.stations, key=lambda s: abs(s[0] - x))
                z = 0.19
                y = side * (hull._out_y(st, z) + 0.004)
                cylinder(0.022, 0.01, (x, y, z), m["window"], verts=10, rot=(math.radians(90), 0, 0), parent=f)
                self.oars.append((Oar(m, (x, y, z), side, 0.86, 0.06, blade=(0.15, 0.05), r=0.011, parent=f), "middle"))
            for x in xs_of(n_low, 0.035 + 0.08):
                st = min(hull.stations, key=lambda s: abs(s[0] - x))
                z = 0.105
                y = side * (hull._out_y(st, z) + 0.004)
                cylinder(0.026, 0.016, (x, y, z), m["leather"], verts=10, rot=(math.radians(90), 0, 0), parent=f)
                self.oars.append((Oar(m, (x, y, z), side, 0.72, 0.05, blade=(0.14, 0.05), r=0.011, parent=f), "lower"))

        # The deck down the middle, with a raised steering deck aft.
        z_deck = hull.top(0.0) + 0.0
        box((1.9, 0.26, 0.025), (-0.05, 0, z_deck), bm["deck"], parent=f)
        for x in (-0.8, -0.3, 0.2, 0.7):
            box((0.04, 0.3, 0.05), (x, 0, z_deck - 0.03), m["anc_beam"], parent=f)
        for k, (x, y) in enumerate(((0.55, 0.06), (0.62, -0.05), (-0.62, 0.07))):
            sphere(0.04, (x, y, z_deck + 0.055), m["roof_tile"], scale=(1, 1, 1.3), subdiv=2, parent=f)
            cylinder(0.014, 0.035, (x, y, z_deck + 0.115), m["roof_tile"], verts=8, parent=f)
        ring(0.045, 0.012, (0.4, -0.07, z_deck + 0.02), m["rope"], segments=12, parent=f)
        # Round bronze-rimmed shields along the deck's edge.
        for side in (1, -1):
            for x in (-0.55, -0.25, 0.05, 0.35):
                y = side * 0.13
                cylinder(0.06, 0.016, (x, y, z_deck + 0.06), team, verts=16, rot=(math.radians(90) - side * 0.25, 0, 0), parent=f)
                ring(0.06, 0.008, (x, y + side * 0.01, z_deck + 0.06), bronze, rot=(math.radians(90) - side * 0.25, 0, 0), segments=16, parent=f)

        # The stern: a fan of curling timbers, gilt, over the steering deck,
        # and the two steering oars.
        top_s = hull.top(xs)
        for k, dy in enumerate((-0.06, -0.02, 0.02, 0.06)):
            mb = MeshBuilder("aplustre")
            h = 0.52 + 0.05 * (k in (1, 2))
            mb.tube([(xs + 0.05, dy * 0.3, top_s - 0.05), (xs - 0.07, dy * 0.6, top_s + 0.15), (xs - 0.06, dy, top_s + h * 0.75), (xs + 0.05, dy * 1.4, top_s + h), (xs + 0.15, dy * 1.6, top_s + h - 0.08)], 0.034, bm["hull"][1], radius_end=0.012)
            mb.finish(parent=f)
            sphere(0.018, (xs + 0.15, dy * 1.6, top_s + h - 0.08), gold, subdiv=1, parent=f)
        xd = xs + 0.35
        box((0.34, hull.half(xd) * 1.7, 0.03), (xd, 0, hull.top(xd) + 0.02), bm["deck"], parent=f)
        for side in (1, -1):
            xo = xs + 0.3
            lock = (xo, side * (hull.half(xo) + 0.06), hull.top(xo) + 0.04)
            blade_end = (xo - 0.36, side * (hull.half(xo) + 0.16), -0.05)
            stretch(rod(0.016, m["wood"], parent=f), lock, blade_end)
            d = (Vector(blade_end) - Vector(lock)).normalized()
            c = Vector(blade_end) - d * 0.1
            box((0.2, 0.012, 0.08), tuple(c), m["wood"], parent=f).rotation_euler = (0, math.atan2(-d.z, -d.x) * -1, 0)
            box((0.05, 0.05, 0.05), lock, m["anc_beam"], parent=f)

        # The mast, its yard and the sail; stays, and a team streamer.
        mx = 0.12
        top = 1.5
        cylinder(0.034, top - z_deck, (mx, 0, (top + z_deck) / 2), m["wood"], verts=12, radius_top=0.024, parent=f)
        box((0.06, 0.06, 0.07), (mx, 0, top - 0.02), m["anc_beam"], parent=f)
        self.pennant = Streamer(team, f, (mx, 0, top + 0.02), length=0.42, height=0.11, segments=5)
        for p in ((xb - 0.05, 0, top_b + 0.12), (xs + 0.12, 0, top_s + 0.2)):
            stretch(rod(0.005, m["rope"], parent=f), (mx, 0, top - 0.05), p)
        for side in (1, -1):
            stretch(rod(0.005, m["rope"], parent=f), (mx, 0, top - 0.1), (mx, side * hull.half(mx), hull.top(mx)))
        self.brace_angle = math.radians(22)
        self.yard = empty("yard", (mx, 0, 0), parent=f)
        self.yard.rotation_euler = (0, 0, self.brace_angle)
        self.yard_z = yard_z = top - 0.12
        mb = MeshBuilder("yard")
        mb.tube([(0.04, -0.8, yard_z + 0.04), (0.04, 0.0, yard_z), (0.04, 0.8, yard_z + 0.04)], 0.018, m["wood"], radius_end=0.011)
        mb.finish(parent=self.yard)
        self.sail_h = 0.74
        self.sail = sail_cloth(1.46, self.sail_h, 0.26, team, seams=bm["sailcloth"], parent=self.yard, loc=(0.07, 0, yard_z - 0.01), nu=12, nv=8, name="trireme_sail")
        self.sheets = [(rod(0.005, m["rope"], parent=f), s_) for s_ in (-1, 1)]

    def face(self, direction):
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def _set_sheets(self, full):
        for sheet, s_ in self.sheets:
            clew = Matrix.Rotation(self.brace_angle, 3, "Z") @ Vector((0.07 + 0.12 * full, s_ * 0.7, 0)) + Vector((0.12, 0, self.yard_z - self.sail_h))
            x_to = -0.55 if s_ < 0 else 0.7
            stretch(sheet, clew, (x_to, s_ * self.hull.half(x_to), self.hull.top(x_to)))

    @staticmethod
    def _dip(oar, depth):
        """How far an oar's loom tips down: so its blade just reaches the
        water at `depth` 1, and is held clear of it at 0."""
        reach = oar.out - oar.blade_len * 0.45
        h = oar.lock.z
        bite = math.asin(min(0.95, (h + 0.03) / reach))
        clear = math.asin(max(-0.2, min(0.95, (h - 0.07) / reach)))
        return clear + (bite - clear) * depth

    def pose(self, anim, t):
        s = math.sin(2 * math.pi * t)
        f = self.float
        sailing = anim == "sail"
        for o in [self.wake] + list(self.wake.children_recursive):
            o.hide_render = not sailing
        if sailing:
            # All three banks together: a stroke in the water, then lift
            # and swing forward.
            if t < 0.5:
                e = 0.5 - 0.5 * math.cos(math.pi * t / 0.5)
                sweep = -0.45 + 0.85 * e
            else:
                e = 0.5 - 0.5 * math.cos(math.pi * (t - 0.5) / 0.5)
                sweep = 0.4 - 0.85 * e
            depth = max(0.0, min(1.0, (t + 0.07) / 0.12, (0.55 - t) / 0.1))
            for oar, _ in self.oars:
                oar.pose(sweep, self._dip(oar, depth), 0.0 if depth > 0.2 else 1.0)
            f.location = (0, 0, 0.01 * s)
            f.rotation_euler = (0.0, -0.01 * math.cos(2 * math.pi * t), 0)
            self.sail.scale = (0.85 + 0.15 * (0.5 + 0.5 * s), 1, 1)
            self.pennant.pose(t, amp=0.15)
            self._set_sheets(1.0)
        else:
            for k, (oar, _) in enumerate(self.oars):
                oar.pose(0.05, self._dip(oar, 0.0) + 0.01 * math.sin(2 * math.pi * t + k * 0.3), 1.0)
            f.location = (0, 0, 0.007 * s)
            f.rotation_euler = (0.018 * math.sin(2 * math.pi * t + 1.0), 0.006 * s, 0)
            self.sail.scale = (0.35 + 0.08 * s, 1, 1)
            self.pennant.pose(t, amp=0.3, droop=0.3)
            self._set_sheets(0.35)


# Portraits framed for these looks (the plain trebuchet's framing is for a
# taller engine): look-at target and framed size. The catapult keeps the
# framing it had as the plain catapult, now the bombard's.
PORTRAIT_FRAMING = {
    "catapult": ((0.0, 0.0, 0.6), 2.5),
    "trebuchet": ((0.0, 0.0, 0.5), 2.3),
    "warship": ((0.0, 0.0, 0.62), 3.0),
}

# The onager is smaller than the trebuchet it comes before.
UNIT_BOUNDS = {"trebuchet": ((-1.3, -1.3, 0.0), (1.3, 1.3, 1.75))}

UNITS = {"catapult": Catapult, "trebuchet": Onager, "warship": Trireme}
