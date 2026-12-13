"""The heavy warship's plain look (the Middle Ages): a galleon, one look for
every culture, in the team colour. See render_all.py and README.md.

`Galleon` is a three-masted sailing warship of our own design, about 2.9
tiles from the stern lantern to the tip of the bowsprit and broader than
the war galley (`models.Warship`) it outranks:
- a deep, beamy hull of warm planking with dark wales, a team rubbing
  strake and a row of gilt-framed team panels along the waist;
- a high stern castle in two tiers that follows the hull's lines, with
  windows down its sides, a gallery of lit windows across the stern,
  gilt rails and three lanterns; a lower forecastle and a beakhead under a
  long, steeply raked bowsprit;
- a foremast and a taller mainmast, each with a fighting top and two
  square sails (a team course under a canvas topsail), and a mizzen with a
  team lateen sail; shrouds, stays and a team pennant at every masthead;
- the team ensign at the stern, a ship's boat, a capstan and casks in the
  waist.

It has the warship's `idle` (sails slack, rocking gently) and `sail` (the
sails full and drawing, pitching, a bow wave and wake), floating on the
water line (Z = 0) with a holdout disc hiding what dips below.

Materials are named `galleon_*` (`kit.paint` keeps one material per name).
"""

import math

from mathutils import Vector

from industrial_engines import _Flag
from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere, tint
from models import BM, Hull, Streamer, boat_mats, rod, sail_cloth, stretch, wake, water_cut


def _mats():
    m = BM()
    m.update(
        {
            "galleon_wale": paint("galleon_wale", (0.12, 0.1, 0.09), (0.07, 0.06, 0.05), scale=10, roughness=0.6),
            "galleon_castle": paint("galleon_castle", (0.38, 0.24, 0.13), (0.25, 0.15, 0.08), scale=12),
            "galleon_trim": paint("galleon_gilt", (0.86, 0.66, 0.28), (0.6, 0.42, 0.14), scale=8, roughness=0.35, metallic=0.7),
            "galleon_canvas": paint("galleon_canvas", (0.9, 0.86, 0.74), (0.72, 0.66, 0.52), scale=10),
        }
    )
    return m


def lateen(a, b, c, depth, mat, seams=None, parent=None, nu=10, nv=7, name="lateen"):
    """A triangular sail with its luff along a yard from `a` (the tack, low
    and forward) to `b` (the peak) and its clew at `c`, bellied toward +Y by
    `depth`: scale the object's Y to fill or slacken it. Built round the
    middle of the yard, which is the object's origin."""
    a, b, c = Vector(a), Vector(b), Vector(c)
    o = (a + b) / 2
    mb = MeshBuilder(name)
    t = 0.01

    def surface(u, v):
        p = (1 - v) * (a + (b - a) * u) + v * c - o
        belly = depth * math.sin(math.pi * u) ** 0.8 * math.sin(math.pi * min(v * 0.8, 0.999)) ** 0.8 * (1 - v) ** 0.3
        return Vector((p.x, p.y + belly, p.z))

    rows = []
    for j in range(nv + 1):
        v = j / nv * 0.999
        front = [surface(i / nu, v) for i in range(nu + 1)]
        rows.append([tuple(p + Vector((0, t / 2, 0))) for p in front] + [tuple(p - Vector((0, t / 2, 0))) for p in reversed(front)])
    mb.loft(rows, mat)
    if seams is not None:
        for u in (0.33, 0.66):
            mb.tube([tuple(surface(u, j / nv * 0.999) + Vector((0, 0.008, 0))) for j in range(nv + 1)], 0.005, seams, sides=4)
        mb.tube([tuple(surface(i / nu, 0.999)) for i in range(nu + 1)], 0.009, seams, sides=5)
    return mb.finish(loc=tuple(o), parent=parent)


class Galleon:
    """A three-masted galleon, bow toward +X (see the module's notes).
    Animations: idle and sail."""

    BRACE = math.radians(20)

    def __init__(self):
        m = self.m = _mats()
        bm = dict(boat_mats(m))
        bm["hull"] = [
            paint("galleon_plank", (0.42, 0.27, 0.15), (0.27, 0.17, 0.09), scale=12),
            paint("galleon_plank_b", (0.36, 0.23, 0.13), (0.23, 0.14, 0.08), scale=12),
            paint("galleon_plank_c", (0.46, 0.3, 0.17), (0.3, 0.19, 0.1), scale=12),
        ]
        bm["tar"] = m["galleon_wale"]
        self.bm = bm
        self.root = empty("galleon")
        f = self.float = empty("float", parent=self.root)
        hull = self.hull = Hull(2.5, 0.82, 0.4, rise=(0.32, 0.18), transom=0.55, rake=(0.9, 0.8), deck=(0.3, 0.22), floor=0.34, wall=0.035, x0=-0.08, n=40)
        _, foam = hull.build(m, bm, parent=f, strakes=6, rail=m["team"], cap=m["galleon_wale"], ribs=(), name="galleon")
        foam.parent = self.root
        water_cut(parent=self.root)
        self.wake = wake(hull, bm["foam"], parent=self.root, bow=0.9, stern=0.75, spread=0.34, width=0.09)
        gilt, team = m["galleon_trim"], m["team"]
        xb, xs = hull.stations[-1][0], hull.stations[0][0]
        self.z_deck = z_deck = hull.floor(0.0)

        # Dark wales along the sides, and gilt-framed team panels between
        # them along the waist.
        mb = MeshBuilder("wales")
        for side in (1, -1):
            for zf in (0.2, 0.29):
                pts = []
                for st in hull.stations[2:-2]:
                    y = hull._out_y(st, zf)
                    pts.append((st[0], side * (y + 0.012), zf))
                mb.tube(pts, 0.012, m["galleon_wale"], sides=6)
        mb.finish(parent=f)
        for side in (1, -1):
            for k in range(7):
                x = -0.42 + k * 0.15
                st = min(hull.stations, key=lambda s, x=x: abs(s[0] - x))
                z = 0.33
                y = side * (hull._out_y(st, z) + 0.01)
                rot = (math.radians(90), 0, 0)
                box((0.085, 0.07, 0.008), (x, y, z), team, rot=rot, parent=f)
                ring(0.045, 0.006, (x, y + side * 0.004, z), gilt, rot=rot, segments=4, parent=f).rotation_euler = (math.radians(90), math.radians(45), 0)

        # The stern castle in two tiers, its walls following the hull.
        self._castle(xs + 0.02, -0.5, 0.74, 0.012, "stern_castle")
        self._castle(xs + 0.04, -0.9, 0.92, 0.07, "poop")
        # Windows down the castle's sides, gilt rails along its tops.
        mb = MeshBuilder("castle_windows")
        for side in (1, -1):
            for x in (-1.12, -0.98, -0.84, -0.7, -0.6):
                y = side * (hull.half(x) - 0.012)
                mb.box((x, y, 0.62), (0.06, 0.012, 0.07), m["window"])
                mb.box((x, y + side * 0.002, 0.62), (0.072, 0.008, 0.082), gilt)
            for x in (-1.12, -1.0):
                y = side * (hull.half(x) - 0.07)
                mb.box((x, y, 0.82), (0.06, 0.012, 0.06), m["window"])
            for zr, x0, x1, inset in ((0.76, xs + 0.04, -0.5, 0.02), (0.94, xs + 0.06, -0.9, 0.08)):
                pts = [(x0 + (x1 - x0) * k / 10, side * (hull.half(x0 + (x1 - x0) * k / 10) - inset), zr) for k in range(11)]
                mb.tube(pts, 0.009, gilt, sides=6)
        mb.finish(parent=f)
        # The stern: a gallery of lit windows across it, gilt framing, and
        # three lanterns.
        tw = hull.half(xs + 0.02)
        box((0.02, tw * 1.9, 0.36), (xs - 0.004, 0, 0.6), m["galleon_castle"], parent=f)
        for k in range(5):
            y = -tw * 0.72 + tw * 1.44 * k / 4
            box((0.012, 0.055, 0.075), (xs - 0.016, y, 0.66), m["lit"], parent=f, bevel=False)
            box((0.008, 0.07, 0.09), (xs - 0.012, y, 0.66), gilt, parent=f, bevel=False)
        box((0.016, tw * 1.95, 0.02), (xs - 0.018, 0, 0.6), gilt, parent=f, bevel=False)
        box((0.016, tw * 1.6, 0.05), (xs - 0.018, 0, 0.82), team, parent=f, bevel=False)
        for y, z in ((0.0, 1.08), (tw * 0.7, 1.02), (-tw * 0.7, 1.02)):
            cylinder(0.006, 0.08, (xs + 0.02, y, z - 0.06), m["iron"], verts=6, parent=f)
            cylinder(0.03, 0.06, (xs + 0.02, y, z), m["lit"], verts=8, parent=f)
            cylinder(0.034, 0.025, (xs + 0.02, y, z + 0.04), gilt, verts=8, radius_top=0.005, parent=f)

        # The forecastle and the beakhead, the bowsprit raked over it.
        self._castle(0.62, xb - 0.02, 0.66, 0.012, "forecastle")
        mb = MeshBuilder("forecastle_rail")
        for side in (1, -1):
            pts = [(0.62 + (xb - 0.1 - 0.62) * k / 8, side * (hull.half(0.62 + (xb - 0.1 - 0.62) * k / 8) - 0.02), 0.68) for k in range(9)]
            mb.tube(pts, 0.009, gilt, sides=6)
        mb.finish(parent=f)
        top_b = hull.top(xb)
        mb = MeshBuilder("beakhead")
        mb.tube([(xb - 0.05, 0, top_b - 0.12), (xb + 0.12, 0, top_b - 0.1), (xb + 0.28, 0, top_b - 0.05)], 0.05, m["galleon_castle"], radius_end=0.022)
        mb.finish(parent=f)
        sphere(0.04, (xb + 0.3, 0, top_b - 0.03), gilt, subdiv=2, parent=f)
        bs0 = Vector((xb - 0.25, 0, 0.66))
        rake = math.radians(28)
        bs1 = bs0 + Vector((math.cos(rake), 0, math.sin(rake))) * 0.72
        mb = MeshBuilder("bowsprit")
        mb.tube([tuple(bs0), tuple(bs1)], 0.03, m["wood"], radius_end=0.016)
        mb.finish(parent=f)
        self.bowsprit = bs1

        # The waist: a ship's boat on chocks, a capstan, casks and a hatch.
        boat_bm = {"hull": bm["hull"], "tar": m["galleon_wale"], "inner": bm["inner"], "deck": bm["deck"], "foam": bm["foam"]}
        holder = empty("boat", (0.3, 0.0, z_deck + 0.03), parent=f)
        Hull(0.4, 0.15, 0.07, rise=(0.02, 0.03), rake=(0.75, 0.7), deck=(0.06, 0.08), floor=0.012, wall=0.008, n=14).build(
            m, boat_bm, parent=holder, strakes=2, ribs=(), tar=False, foam=False, stem=False, name="ship_boat"
        )
        cylinder(0.05, 0.07, (-0.32, 0, z_deck + 0.035), m["timber"], verts=12, parent=f)
        for k in range(4):
            a = k * math.pi / 4
            box((0.18, 0.012, 0.012), (-0.32, 0, z_deck + 0.06), m["wood"], rot=(0, 0, a), parent=f)
        for x, y in ((-0.18, 0.2), (-0.12, 0.25), (0.06, -0.24)):
            cylinder(0.04, 0.08, (x, y, z_deck + 0.04), m["wood"], verts=12, parent=f)
            ring(0.041, 0.005, (x, y, z_deck + 0.02), m["iron"], segments=12, parent=f)
            ring(0.041, 0.005, (x, y, z_deck + 0.06), m["iron"], segments=12, parent=f)
        box((0.2, 0.18, 0.025), (-0.02, 0, z_deck + 0.012), m["timber"], parent=f)

        # Masts: fore, main and mizzen, each with a fighting top; the square
        # sails' yards braced round together, the lateen's along the ship.
        self.sails, self.pennants = [], []
        self._mast(0.6, 0.66, 2.02, top_at=1.32, courses=((1.24, 1.12, 0.52, team), (1.86, 0.82, 0.44, m["galleon_canvas"])))
        self._mast(0.0, z_deck, 2.42, top_at=1.56, courses=((1.5, 1.36, 0.66, team), (2.22, 0.98, 0.54, m["galleon_canvas"])))
        self._mast(-0.74, 0.92, 1.86, top_at=1.5, courses=())
        self.lateen_yard = empty("lateen_yard", (-0.74, 0, 0), parent=f)
        self.lateen_yard.rotation_euler = (0, 0, -0.08)
        mb = MeshBuilder("lateen_spar")
        a, b = Vector((-0.34 + 0.74, 0, 1.08)), Vector((-1.18 + 0.74, 0, 1.78))
        mb.tube([tuple(a - (b - a) * 0.05), tuple(b + (b - a) * 0.04)], 0.014, m["wood"], radius_end=0.009)
        mb.finish(parent=self.lateen_yard)
        self.lateen = lateen(a + Vector((0, 0, -0.02)), b + Vector((0, 0, -0.02)), (-1.16 + 0.74, 0, 1.0), 0.24, team, seams=m["galleon_canvas"], parent=self.lateen_yard)

        # Stays from the mastheads fore and aft, and down to the bowsprit.
        mb = MeshBuilder("stays")
        for p, q in (((0.6, 0, 1.96), tuple(self.bowsprit)), ((0.6, 0, 1.3), (xb - 0.05, 0, top_b + 0.08)), ((0.0, 0, 2.36), (0.6, 0, 1.96)), ((0.0, 0, 1.5), (0.6, 0, 1.3)), ((-0.74, 0, 1.8), (0.0, 0, 1.56))):
            mb.tube([p, q], 0.005, m["rope"], sides=4)
        mb.finish(parent=f)

        # The team ensign at the stern.
        sx = xs + 0.08
        staff = empty("staff", (sx, 0, 0.92), parent=f)
        staff.rotation_euler = (0, -0.25, 0)
        cylinder(0.009, 0.5, (0, 0, 0.25), m["timber"], verts=8, parent=staff)
        sphere(0.014, (0, 0, 0.505), gilt, subdiv=1, parent=staff)
        self.ensign = _Flag(team, staff, (-0.005, 0, 0.49), 0.3, 0.19, segments=5)
        self.pose("idle", 0.0)

    def _castle(self, x0, x1, z_top, inset, name):
        """A deckhouse from x0 to x1 up to z_top whose sides follow the
        hull's (in by `inset`), with a planked top."""
        m, f, hull = self.m, self.float, self.hull
        mb = MeshBuilder(name)
        n = 12
        rings, deck = [], []
        for k in range(n + 1):
            x = x0 + (x1 - x0) * k / n
            h = max(hull.half(x) - inset, 0.02)
            z0 = hull.floor(x) - 0.01
            rings.append([(x, -h, z0), (x, h, z0), (x, h, z_top), (x, -h, z_top)])
            deck.append([(x, -h + 0.01, z_top), (x, h - 0.01, z_top), (x, h - 0.01, z_top + 0.008), (x, -h + 0.01, z_top + 0.008)])
        mb.loft(rings, m["galleon_castle"])
        mb.loft(deck, self.bm["deck"])
        mb.finish(parent=f)

    def _mast(self, x, z0, top, top_at, courses):
        """A mast at x from z0 to `top`: a lower mast up to its fighting top
        at `top_at`, a topmast above, shrouds to the rail, a team pennant;
        and for each (yard height, width, depth, material) in `courses` a
        yard and its square sail on a braced frame."""
        m, f, hull = self.m, self.float, self.hull
        cylinder(0.042, top_at - z0, (x, 0, (top_at + z0) / 2), m["wood"], verts=12, radius_top=0.034, parent=f)
        cylinder(0.025, top - top_at + 0.06, (x, 0, (top + top_at) / 2), m["wood"], verts=10, radius_top=0.016, parent=f)
        cylinder(0.1, 0.03, (x, 0, top_at), m["timber"], verts=16, parent=f)
        ring(0.1, 0.012, (x, 0, top_at + 0.025), m["timber"], segments=16, parent=f)
        sphere(0.02, (x, 0, top + 0.03), m["galleon_trim"], subdiv=1, parent=f)
        self.pennants.append(Streamer(m["team"], f, (x, 0, top), length=0.46, height=0.1, segments=5))
        mb = MeshBuilder("shrouds")
        for side in (1, -1):
            for dx in (-0.14, -0.04, 0.06):
                xx = x + dx
                mb.tube([(x, side * 0.08, top_at), (xx, side * (hull.half(xx) + 0.01), hull.top(xx) + 0.01)], 0.0045, m["rope"], sides=4)
            mb.tube([(x, side * 0.02, top - 0.08), (x - 0.03, side * 0.095, top_at + 0.02)], 0.0035, m["rope"], sides=4)
        mb.finish(parent=f)
        for z, width, height, mat in courses:
            yard = empty("yard", (x, 0, 0), parent=f)
            yard.rotation_euler = (0, 0, self.BRACE)
            mb = MeshBuilder("yard")
            mb.tube([(0.04, -width / 2 - 0.06, z + 0.03), (0.04, 0.0, z), (0.04, width / 2 + 0.06, z + 0.03)], 0.016, m["wood"], radius_end=0.01)
            mb.finish(parent=yard)
            sail = sail_cloth(width, height, 0.24, mat, seams=self.bm["sailcloth"] if mat is m["team"] else tint(mat, 0.8), parent=yard, loc=(0.06, 0, z - 0.01), nu=12, nv=8, name="galleon_sail")
            self.sails.append(sail)

    def face(self, direction):
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def pose(self, anim, t):
        s = math.sin(2 * math.pi * t)
        f = self.float
        sailing = anim == "sail"
        for o in [self.wake] + list(self.wake.children_recursive):
            o.hide_render = not sailing
        if sailing:
            f.location = (0, 0, 0.012 * s)
            f.rotation_euler = (0.006 * math.sin(2 * math.pi * t + 0.8), -0.014 * math.cos(2 * math.pi * t), 0)
            fill = 0.88 + 0.12 * (0.5 + 0.5 * s)
            for sail in self.sails:
                sail.scale = (fill, 1, 1)
            self.lateen.scale = (1, fill, 1)
            for k, p in enumerate(self.pennants):
                p.pose(t + 0.15 * k, amp=0.15)
            self.ensign.pose(t, amp=0.18, droop=-0.08)
        else:
            f.location = (0, 0, 0.008 * s)
            f.rotation_euler = (0.018 * math.sin(2 * math.pi * t + 1.0), 0.006 * s, 0)
            slack = 0.32 + 0.08 * s
            for sail in self.sails:
                sail.scale = (slack, 1, 1)
            self.lateen.scale = (1, slack, 1)
            for k, p in enumerate(self.pennants):
                p.pose(t + 0.15 * k, amp=0.3, droop=0.3)
            self.ensign.pose(t, amp=0.25, droop=-0.55)
