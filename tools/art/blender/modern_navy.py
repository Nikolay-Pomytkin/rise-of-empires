"""The Modern era's warship and heavy warship (tier 4 of both lines, about
1940 to today): one look for every culture, in the team colour. See modern.py and
render_all.py, "Eras".

`Destroyer` is a mid-century destroyer of our own design, about 2.56 tiles
long:
- a long, low grey hull with a raked, flared bow, a sheer rising to it, a
  transom stern, a black boot-topping at the water line and a white hull
  number on the bow;
- two twin gun houses forward (the second firing over the first) and one
  aft, their roofs painted with a team recognition panel;
- a bridge with a band of windows, an open bridge with wings and a gun
  director over it;
- a tripod mast with a yard, a turning air-search radar, a surface radar
  and wire and whip aerials;
- two raked funnels with black caps and team bands, breathing a thin
  exhaust haze;
- two quadruple torpedo tube mounts amidships, light AA guns in tubs, motor
  boats in davits, life rafts and depth charge racks at the stern;
- the team ensign at the stern, the jack at the bow and a commissioning
  pennant at the masthead.

It has the plain warship's `idle` and `sail`, floating on the water line
(Z = 0) with a holdout disc hiding what dips below. Under way it throws a
bow wave and leaves a wake (flat foam flowing aft), its haze streams aft
and its flags fly. The radar turns half a turn each loop: the antenna looks
the same either way round, so the loop is seamless.

`Battleship` (the heavy warship's look) is the destroyer's rig on a hull 3
tiles long and half again as broad, with three of its gun houses scaled up
(the second raised over the first), a five-level tower bridge under a tall
mast with the turning radar, one broad funnel and a team landing circle on
the quarterdeck.

Materials are named `modnav_*` (`kit.paint` keeps one material per name).
"""

import math

import bpy
from mathutils import Vector

from industrial_engines import _Flag, _Smoke, _froth, _haze
from kit import MeshBuilder, box, cylinder, empty, paint, ring, tint
from models import BM, Hull, Streamer, rod, stretch, water_cut
from siege import _smooth

# Materials ---------------------------------------------------------------------


def _mats():
    """The buildings' palette plus the destroyer's own materials."""
    m = BM()
    m.update(
        {
            "team": paint("modnav_team", (0, 0, 0), team=True, roughness=0.7),
            "hull": paint("modnav_hull_grey", (0.3, 0.32, 0.35), (0.23, 0.245, 0.27), scale=6, roughness=0.62, metallic=0.1),
            "grey": paint("modnav_upper_grey", (0.34, 0.36, 0.39), (0.27, 0.285, 0.31), scale=6, roughness=0.6, metallic=0.1),
            "deck": paint("modnav_deck", (0.16, 0.17, 0.19), (0.115, 0.12, 0.14), scale=11, roughness=0.85),
            "boot": paint("modnav_boot_topping", (0.07, 0.07, 0.08), (0.04, 0.04, 0.05), scale=8, roughness=0.6),
            "gun": paint("modnav_gunmetal", (0.25, 0.26, 0.28), (0.15, 0.16, 0.17), scale=8, roughness=0.4, metallic=0.5),
            "black": paint("modnav_black", (0.07, 0.07, 0.075), (0.04, 0.04, 0.045), scale=8, roughness=0.55),
            "bore": paint("modnav_bore", (0.03, 0.03, 0.03), (0.01, 0.01, 0.01), roughness=0.6),
            "glass": paint("modnav_glass", (0.07, 0.09, 0.11), (0.03, 0.04, 0.05), scale=4, roughness=0.1, metallic=0.3),
            "white": paint("modnav_white", (0.93, 0.93, 0.91), (0.84, 0.84, 0.82), scale=6, roughness=0.6),
            "canvas": paint("modnav_canvas", (0.5, 0.5, 0.45), (0.38, 0.38, 0.34), scale=10),
            "bag": paint("modnav_blast_bag", (0.82, 0.8, 0.74), (0.66, 0.64, 0.58), scale=10),
            "raft": paint("modnav_raft", (0.74, 0.7, 0.6), (0.58, 0.55, 0.46), scale=8),
            "foam": paint("modnav_foam", (0.93, 0.96, 0.98), (0.76, 0.85, 0.9), scale=9, roughness=0.6),
            "froth": _froth("modnav_froth", (0.95, 0.97, 0.98)),
            "exhaust": _haze("modnav_exhaust", (0.66, 0.64, 0.61), (0.45, 0.44, 0.43)),
        }
    )
    return m


def _sheet(mb, grid, mat, smooth=True):
    """Quads joining rows of points, without closing the rows into loops
    (a hull side, a transom)."""
    idx = mb._slot(mat)
    vs = [[mb.bm.verts.new(tuple(p)) for p in row] for row in grid]
    for a, b in zip(vs, vs[1:]):
        for i in range(len(a) - 1):
            mb._face([a[i], a[i + 1], b[i + 1], b[i]], idx, smooth)


def _plan(l0, l1, w, cham, z, r=0.015):
    """The outline of a gun house at height z: rear corners rounded by r,
    the front corners cut back by `cham`."""
    return [
        (l0 + r, w, z),
        (l1 - cham, w, z),
        (l1, w - cham, z),
        (l1, -w + cham, z),
        (l1 - cham, -w, z),
        (l0 + r, -w, z),
        (l0, -w + r, z),
        (l0, w - r, z),
    ]


# The hull ------------------------------------------------------------------------


class _Hull:
    """A destroyer's hull, bow toward +X, built as levels from below the
    water line (s < 0) up to the deck edge (s = 1): a raked stem reaching
    furthest forward at the deck, sections flaring out toward it at the
    bow, a broad transom stern, and a sheer rising to the bow."""

    LEVELS = (-0.45, -0.2, 0.0, 0.1, 0.25, 0.45, 0.65, 0.82, 0.93, 1.0)

    def __init__(self, length=2.56, beam=0.44, freeboard=0.15, rake=0.17, sheer=(0.016, 0.13), transom=(0.46, 0.64), n=44):
        self.L, self.B, self.F = length, beam, freeboard
        self.rake, self.sheer, self.transom = rake, sheer, transom
        self.us = [(1 - math.cos(math.pi * i / n)) / 2 for i in range(n + 1)]

    def bow(self, s):
        return self.L / 2 - self.rake * (1.0 - s) ** 1.5

    def stern(self, s):
        return -self.L / 2 + 0.035 * (1.0 - s)

    def x(self, u, s):
        a, b = self.stern(s), self.bow(s)
        return a + (b - a) * u

    def half(self, u, s):
        a = 2 * u - 1
        k = min(max(s, 0.0), 1.0)
        if a >= 0:
            # Fine at the water, flaring out to a full deck at the bow.
            wl = max(0.0, 1 - a**2.0) ** 0.85
            dk = max(0.0, 1 - a**2.9) ** 0.5
            f = wl + (dk - wl) * k**1.4
        else:
            t = self.transom[0] + (self.transom[1] - self.transom[0]) * k
            f = 1 - (1 - t) * (-a) ** 2.4
        if s < 0:
            f *= 1 + 0.5 * s  # the bilge turning under
        return self.B / 2 * f * (0.97 + 0.03 * k)

    def deck(self, u):
        a = 2 * u - 1
        return self.F + (self.sheer[1] * a**2.2 if a > 0 else self.sheer[0] * a * a)

    def at(self, u, s, side=1, out=0.0):
        return (self.x(u, s), side * (self.half(u, s) + out), s * self.deck(u))

    def u_of(self, x):
        """The station fraction at deck level for x."""
        return min(1.0, max(0.0, (x - self.stern(1.0)) / (self.bow(1.0) - self.stern(1.0))))

    def deck_z(self, x):
        return self.deck(self.u_of(x))

    def deck_half(self, x):
        return self.half(self.u_of(x), 1.0)

    def water_u(self, x):
        """The station fraction at the water line for x."""
        return min(1.0, max(0.0, (x - self.stern(0.0)) / (self.bow(0.0) - self.stern(0.0))))

    def side_y(self, x, z):
        """The half beam of the hull's side at x and height z."""
        u = self.u_of(x)
        for _ in range(8):
            s = z / self.deck(u)
            a, b = self.stern(s), self.bow(s)
            u = min(1.0, max(0.0, (x - a) / (b - a)))
        return self.half(u, z / self.deck(u))

    def side_frame(self, x, z, side):
        """A point on the side at x, z and the heading of its outward normal."""
        k = (self.side_y(x + 0.01, z) - self.side_y(x - 0.01, z)) / 0.02
        y = self.side_y(x, z)
        return Vector((x, side * y, z)), math.atan2(side, -k)

    def band(self, mb, mat, s0, s1, u0, u1, out=0.0015, inset=0.004):
        """A strip on both sides between levels s0 and s1, stations u0..u1."""
        us = [u for u in self.us if u0 <= u <= u1]
        for side in (1, -1):
            rings = []
            for u in us:
                rings.append([self.at(u, s1, side, out), self.at(u, s0, side, out), self.at(u, s0, side, -inset), self.at(u, s1, side, -inset)])
            mb.loft(rings, mat)


class _Wash:
    """The foam of a destroyer under way, as soft flat patches on the water
    flowing aft and thinning: white water at the stem, the bow wave peeling
    off both sides at an angle, quarter waves off the stern, and the screws'
    churned track behind the transom."""

    ROW = 7

    def __init__(self, hull, mat, parent):
        self.hull = hull
        self.foam = _Smoke(parent, mat, 5 + 7 * self.ROW, seed=47, flat=True)

    def _put(self, i, at, radius, alpha, shape, heading):
        self.foam.put(i, at, radius * .79, alpha, shape)
        self.foam.puffs[i].rotation_euler = (0, 0, heading)

    def pose(self, t):
        hull, n = self.hull, self.ROW
        xb, xs = hull.x(1.0, 0.0), hull.x(0.0, 0.0)
        tw = hull.half(0.0, 0.0)
        z = 0.004
        # White water piled up at the stem (a bone in her teeth), and
        # churned up under the transom.
        self._put(0, (xb - 0.02, 0.0, z), 0.07, 1.0, (1.9, 0.9, 1.0), 0.0)
        for j, sgn in ((1, 1), (2, -1)):
            x = xb - 0.12
            y = sgn * (hull.half(hull.water_u(x), 0.0) + 0.012)
            self._put(j, (x, y, z), 0.075, 1.0, (2.2, 0.6, 1.0), -sgn * 0.22)
        self._put(3, (xs - 0.03, 0.0, z), tw * 1.05, 1.0, (1.3, 1.0, 1.0), 0.0)
        self._put(4, (xs - 0.16, 0.0, z), tw * 1.15, 0.85, (1.6, 1.0, 1.0), 0.0)
        i = 5
        for k in range(n):
            q = (k + t) / n
            fade = _smooth(q / 0.1) * (1.0 - q) ** 1.1
            # The bow wave, out along both sides.
            x = xb - 0.1 - 0.95 * q
            u = hull.water_u(x)
            for sgn in (1, -1):
                y = sgn * (hull.half(u, 0.0) + 0.016 + 0.3 * q)
                self._put(i, (x, y, z), 0.055 + 0.06 * q, fade, (2.3, 0.7, 1.0), -sgn * 0.3)
                i += 1
            # Quarter waves off the stern.
            x = xs + 0.14 - 0.55 * q
            for sgn in (1, -1):
                y = sgn * (tw + 0.035 + 0.24 * q)
                self._put(i, (x, y, z), 0.045 + 0.05 * q, fade * 0.75, (2.1, 0.7, 1.0), -sgn * 0.42)
                i += 1
            # The screws' track: a broad churned path aft.
            x = xs - 0.1 - 0.5 * q
            for sgn in (1, 0, -1):
                y = sgn * (tw * 0.55 + 0.05 * q)
                self._put(i, (x, y, z), 0.07 + 0.06 * q, fade * (0.85 if sgn else 1.0), (1.8, 1.0, 1.0), sgn * 0.08)
                i += 1

    def clear(self):
        self.foam.clear()


# The ship ------------------------------------------------------------------------


class Destroyer:
    """A mid-century destroyer, bow toward +X, on the water line Z = 0 (see
    the module's notes). Animations: idle and sail."""

    RAKE = 0.17  # the funnels' rake aft
    NUMBER = "47"

    def __init__(self):
        self.m = _mats()
        self.root = empty("destroyer")
        self.float = empty("float", parent=self.root)
        self.hull = _Hull()
        self._build_hull()
        self._build_foredeck()
        self._build_bridge()
        self._build_mast()
        self._build_funnels()
        self._build_amidships()
        self._build_quarterdeck()
        self.pose("idle", 0.0)

    # Hull ----------------------------------------------------------------------

    def _build_hull(self):
        m, f, hull = self.m, self.float, self.hull
        mb = MeshBuilder("dd_hull")
        for side in (1, -1):
            _sheet(mb, [[hull.at(u, s, side) for u in hull.us] for s in hull.LEVELS], m["hull"])
        _sheet(mb, [[hull.at(0.0, s, -1), hull.at(0.0, s, 1)] for s in hull.LEVELS], m["hull"], smooth=False)
        # The deck, a dark slab inside the deck edge.
        rings = []
        for u in hull.us:
            x, h, z = hull.x(u, 1.0), max(hull.half(u, 1.0) - 0.0015, 0.0005), hull.deck(u)
            rings.append([(x, -h, z - 0.02), (x, h, z - 0.02), (x, h, z + 0.002), (x, -h, z + 0.002)])
        mb.loft(rings, m["deck"])
        # Boot-topping at the water line, round the transom too.
        hull.band(mb, m["boot"], -0.05, 0.13, 0.0, 0.997)
        xs, tw = hull.x(0.0, 0.05), hull.half(0.0, 0.05)
        mb.box((xs - 0.002, 0.0, 0.006), (0.006, 2 * tw + 0.004, 0.026), m["boot"], rot=(0, 0.035, 0))
        # A degaussing cable along both sides under the deck edge.
        for side in (1, -1):
            pts = [hull.at(u, 0.86, side, 0.002) for u in hull.us if 0.06 <= u <= 0.93]
            mb.tube(pts, 0.0025, tint(m["hull"], 0.85), sides=6)
        # A bulwark round the bow, flaring with it.
        for side in (1, -1):
            rings = []
            for u in hull.us:
                if hull.x(u, 1.0) < 0.95:
                    continue
                x, h, z = hull.x(u, 1.0), hull.half(u, 1.0), hull.deck(u)
                rings.append([(x, side * h, z - 0.004), (x, side * h, z + 0.024), (x, side * max(h - 0.005, 0.0), z + 0.024), (x, side * max(h - 0.005, 0.0), z - 0.004)])
            mb.loft(rings, m["hull"])
        # Guard rails: stanchions and two wires along the deck edges and
        # across the stern.
        xs0 = hull.x(0.0, 1.0) + 0.012
        stations = [xs0 + k * 0.072 for k in range(int((0.98 - xs0) / 0.072) + 1)]
        for side in (1, -1):
            for x in stations:
                y = side * (hull.deck_half(x) - 0.006)
                mb.box((x, y, hull.deck_z(x) + 0.017), (0.004, 0.004, 0.034), m["grey"])
            xs_fine = [xs0 + (0.98 - xs0) * k / 60 for k in range(61)]
            for dz in (0.018, 0.034):
                mb.tube([(x, side * (hull.deck_half(x) - 0.006), hull.deck_z(x) + dz) for x in xs_fine], 0.0017, m["grey"], sides=4)
        h0 = hull.deck_half(xs0) - 0.006
        for dz in (0.018, 0.034):
            mb.tube([(xs0, -h0, hull.deck_z(xs0) + dz), (xs0, h0, hull.deck_z(xs0) + dz)], 0.0017, m["grey"], sides=4)
        mb.finish(parent=f)
        water_cut(parent=self.root)

        # Foam round the water line (it stays on the water as the ship bobs).
        fb = MeshBuilder("dd_foam")
        for side in (1, -1):
            rings = []
            for u in hull.us:
                x, h = hull.x(u, 0.0), hull.half(u, 0.0)
                w = 0.018 + 0.035 * max(0.0, 2 * u - 1) ** 3
                rings.append([(x, side * (h - 0.01), 0.0), (x, side * (h + w), 0.0), (x, side * (h + w), 0.005), (x, side * (h - 0.01), 0.007)])
            fb.loft(rings, m["foam"])
        x0 = hull.x(0.0, 0.0)
        fb.box((x0 - 0.012, 0.0, 0.003), (0.035, 2 * hull.half(0.0, 0.0) + 0.03, 0.006), m["foam"])
        fb.finish(parent=self.root)
        self.wash = _Wash(hull, m["froth"], self.root)

        # The hull number on both bows, hawse pipes and anchors, portholes.
        for side in (1, -1):
            self._hull_number(side, 0.84, 0.108, 0.092)
            p, heading = hull.side_frame(1.02, 0.165, side)
            a = empty("hawse", p, parent=f)
            a.rotation_euler = (0, 0, heading)
            cylinder(0.016, 0.008, (0.0, 0, 0), m["bore"], verts=14, rot=(0, math.pi / 2, 0), parent=a)
            ring(0.016, 0.003, (0.002, 0, 0), m["gun"], rot=(0, math.pi / 2, 0), parent=a, segments=14)
            box((0.006, 0.009, 0.05), (0.004, 0, -0.035), m["gun"], parent=a, bevel=False)
            box((0.008, 0.044, 0.01), (0.005, 0, -0.062), m["gun"], parent=a, bevel=False)
            for x in (0.18, 0.26, 0.34, 0.42, 0.5, 0.58):
                p, heading = hull.side_frame(x, 0.12, side)
                cylinder(0.0065, 0.004, tuple(p), m["bore"], verts=10, rot=(0, math.pi / 2, heading), parent=f)

    def _hull_number(self, side, x, z, height):
        """The hull number in white on the side, laid onto the hull's curve."""
        m, f, hull = self.m, self.float, self.hull
        curve = bpy.data.curves.new("hull_number", "FONT")
        curve.body = self.NUMBER
        curve.size = 1.0
        curve.offset = 0.05  # bold strokes
        curve.space_character = 1.06
        obj = bpy.data.objects.new("hull_number_text", curve)
        bpy.context.scene.collection.objects.link(obj)
        depsgraph = bpy.context.evaluated_depsgraph_get()
        mesh = bpy.data.meshes.new_from_object(obj.evaluated_get(depsgraph))
        bpy.data.objects.remove(obj, do_unlink=True)
        bpy.data.curves.remove(curve)
        xs = [v.co.x for v in mesh.vertices]
        ys = [v.co.y for v in mesh.vertices]
        scale = height / (max(ys) - min(ys))
        cx, cy = (max(xs) + min(xs)) / 2, (max(ys) + min(ys)) / 2
        for v in mesh.vertices:
            # Read from outboard: toward the stern on the port side (+Y).
            px = x - side * (v.co.x - cx) * scale
            pz = z + (v.co.y - cy) * scale
            v.co = (px, side * (hull.side_y(px, pz) + 0.0025), pz)
        mesh.materials.append(m["white"])
        o = bpy.data.objects.new("hull_number", mesh)
        bpy.context.scene.collection.objects.link(o)
        o.parent = f
        return o

    # Fittings ------------------------------------------------------------------

    def _gun_house(self, x, z, facing=0.0, elev=0.07):
        """A twin gun house: a sloped front and chamfered corners, a team
        recognition panel on the roof, sighting hoods, two barrels in white
        blast bags."""
        m = self.m
        t = empty("gun_house", (x, 0, z), parent=self.float)
        t.rotation_euler = (0, 0, facing)
        cylinder(0.068, 0.03, (0, 0, 0.0), m["grey"], verts=28, parent=t)
        h, z0 = 0.07, 0.012
        mb = MeshBuilder("gun_house")
        mb.loft([_plan(-0.085, 0.075, 0.06, 0.03, z0), _plan(-0.08, 0.035, 0.053, 0.022, z0 + h)], m["grey"])
        mb.loft([_plan(-0.072, 0.026, 0.046, 0.017, z0 + h - 0.001, 0.01), _plan(-0.072, 0.026, 0.046, 0.017, z0 + h + 0.004, 0.01)], m["team"])
        for y in (-0.038, 0.038):
            mb.box((0.012, y, z0 + h + 0.007), (0.03, 0.014, 0.014), m["grey"])
            mb.box((0.028, y, z0 + h + 0.008), (0.002, 0.01, 0.006), m["glass"])
        mb.box((-0.086, 0.0, z0 + 0.034), (0.004, 0.03, 0.05), tint(m["grey"], 0.8))
        mb.finish(parent=t)
        guns = empty("guns", (0.055, 0, z0 + 0.03), parent=t)
        guns.rotation_euler = (0, -elev, 0)
        for y in (-0.022, 0.022):
            cylinder(0.0155, 0.032, (0.0, y, 0), m["bag"], verts=12, rot=(0, math.pi / 2, 0), parent=guns)
            cylinder(0.0095, 0.17, (0.1, y, 0), m["gun"], verts=12, radius_top=0.0078, rot=(0, math.pi / 2, 0), parent=guns)
            cylinder(0.0055, 0.004, (0.1855, y, 0), m["bore"], verts=10, rot=(0, math.pi / 2, 0), parent=guns)
        return t

    def _tubes(self, x):
        """A quadruple torpedo tube mount on a turntable, trained fore and aft."""
        m, f = self.m, self.float
        t = empty("tubes", (x, 0, self.hull.deck_z(x)), parent=f)
        cylinder(0.042, 0.03, (0, 0, 0.012), m["grey"], verts=20, parent=t)
        mb = MeshBuilder("torpedo_tubes")
        mb.box((0.0, 0.0, 0.034), (0.15, 0.118, 0.012), m["grey"])
        for k in range(4):
            y = (k - 1.5) * 0.027
            mb.tube([(-0.098, y, 0.058), (0.098, y, 0.058)], 0.0125, m["grey"], sides=12)
            mb.tube([(0.096, y, 0.058), (0.106, y, 0.058)], 0.0136, m["gun"], sides=12)
            mb.tube([(-0.108, y, 0.058), (-0.09, y, 0.058)], 0.0142, m["gun"], sides=12)
        for xx in (-0.05, 0.03):
            mb.box((xx, 0.0, 0.058), (0.012, 0.122, 0.03), m["grey"])
        mb.box((-0.07, 0.07, 0.066), (0.034, 0.026, 0.04), m["grey"])
        mb.box((-0.055, 0.07, 0.078), (0.004, 0.02, 0.008), m["glass"])
        mb.finish(parent=t)
        return t

    def _tub(self, x, y, z, aim):
        """An open gun tub with a twin light AA gun, aimed `aim` and raised."""
        m, f = self.m, self.float
        t = empty("tub", (x, y, z), parent=f)
        t.rotation_euler = (0, 0, aim)
        n, r0, r1, hh = 20, 0.04, 0.034, 0.032
        mb = MeshBuilder("gun_tub")
        rings = []
        for r, zz in ((r0, 0.0), (r0, hh), (r1, hh), (r1, 0.004)):
            rings.append([(r * math.cos(2 * math.pi * k / n), r * math.sin(2 * math.pi * k / n), zz) for k in range(n)])
        mb.loft(rings, m["grey"], smooth=True, cap=False)
        mb.box((0.0, 0.0, 0.006), (0.06, 0.06, 0.004), m["deck"])
        mb.box((0.0, 0.0, 0.03), (0.03, 0.03, 0.022), m["gun"])
        mb.box((0.012, 0.0, 0.038), (0.014, 0.034, 0.03), m["grey"])
        lift = 0.45
        for yy in (-0.01, 0.01):
            a = Vector((0.015, yy, 0.04))
            b = a + Vector((math.cos(lift), 0.0, math.sin(lift))) * 0.075
            mb.tube([tuple(a), tuple(b)], 0.0035, m["gun"], sides=6)
            mb.tube([tuple(b - (b - a) * 0.12), tuple(b)], 0.0055, m["gun"], sides=6)
        mb.finish(parent=t)
        return t

    # Forward -------------------------------------------------------------------

    def _build_foredeck(self):
        m, f, hull = self.m, self.float, self.hull
        dz = hull.deck_z
        # The jack on its staff at the stem.
        jx = hull.x(1.0, 1.0) - 0.04
        jz = hull.deck_z(jx)
        cylinder(0.005, 0.22, (jx, 0, jz + 0.11), m["grey"], verts=6, parent=f)
        self.jack = _Flag(m["team"], f, (jx - 0.004, 0, jz + 0.215), 0.11, 0.075, segments=3)
        # Windlass, capstans, chain to the hawse pipes, bollards.
        mb = MeshBuilder("foredeck")
        z = dz(0.98)
        mb.box((0.97, 0.0, z + 0.014), (0.05, 0.1, 0.028), m["grey"])
        for side in (1, -1):
            mb.tube([(0.97, side * 0.04, z + 0.006), (0.97, side * 0.04, z + 0.045)], 0.018, m["gun"], sides=12)
            mb.tube([(0.98, side * 0.04, z + 0.004), (1.04, side * 0.1, dz(1.04) + 0.004)], 0.006, m["black"], sides=5)
            for x in (0.9, 0.32, -0.36, -1.12):
                y = side * (hull.deck_half(x) - 0.03)
                for dx in (-0.012, 0.012):
                    mb.tube([(x + dx, y, dz(x)), (x + dx, y, dz(x) + 0.018)], 0.006, m["gun"], sides=8)
        # A V-shaped breakwater ahead of the forward gun.
        for side in (1, -1):
            a, b = Vector((0.86, 0.0)), Vector((0.79, side * 0.16))
            mid, d = (a + b) / 2, b - a
            mb.box((mid.x, mid.y, dz(mid.x) + 0.012), (d.length, 0.008, 0.03), m["hull"], rot=(0, 0, math.atan2(d.y, d.x)))
        # Ready-use lockers by the guns.
        for x, y in ((0.55, 0.15), (0.55, -0.15)):
            mb.box((x, y, dz(x) + 0.015), (0.05, 0.03, 0.03), m["grey"])
        mb.finish(parent=f)
        self._gun_house(0.66, dz(0.66))

    def _build_bridge(self):
        """The forward superstructure: a long deckhouse carrying the second
        gun, the bridge and the first funnel, then the bridge block with its
        windows, the open bridge with wings and windscreen, and the gun
        director with its rangefinder."""
        m, f, hull = self.m, self.float, self.hull
        l1 = self.l1 = hull.deck_z(0.53) + 0.085
        l2 = self.l2 = l1 + 0.1
        x0, x1, hw = -0.29, 0.53, 0.1
        box((x1 - x0, 2 * hw, l1 - 0.12), ((x0 + x1) / 2, 0, (l1 + 0.12) / 2), m["grey"], parent=f)
        box((x1 - x0 - 0.02, 2 * hw - 0.02, 0.004), ((x0 + x1) / 2, 0, l1 + 0.001), m["deck"], parent=f, bevel=False)
        mb = MeshBuilder("deckhouse")
        # Doors and portholes along the deckhouse.
        for side in (1, -1):
            for x in (-0.05, 0.27):
                mb.box((x, side * (hw + 0.001), 0.2), (0.03, 0.004, 0.05), tint(m["grey"], 0.75))
            for x in (0.06, 0.12, 0.18, 0.36, 0.42):
                mb.tube([(x, side * hw, l1 - 0.03), (x, side * (hw + 0.002), l1 - 0.03)], 0.0055, m["bore"], sides=8)
        mb.finish(parent=f)
        # Life rafts against the deckhouse.
        for side in (1, -1):
            for x in (0.37, 0.47):
                o = ring(0.026, 0.0075, (x, side * (hw + 0.009), l1 - 0.042), m["raft"], rot=(math.pi / 2, 0, 0), parent=f, segments=16)
                o.scale = (1.5, 1.0, 1.0)
        self._gun_house(0.43, l1)

        # The bridge block, its front chamfered, with a band of windows
        # round the front; the open bridge on its roof, wings out over the
        # deck edges and a windscreen round them.
        bx0, bx1, bw, ch = 0.06, 0.31, 0.092, 0.045
        mb = MeshBuilder("bridge")
        mb.loft([_plan(bx0, bx1, bw, ch, l1, 0.01), _plan(bx0, bx1, bw, ch, l2, 0.01)], m["grey"])
        mb.loft([_plan(bx0 + 0.008, bx1 - 0.006, bw - 0.008, ch - 0.004, l2, 0.008), _plan(bx0 + 0.008, bx1 - 0.006, bw - 0.008, ch - 0.004, l2 + 0.003, 0.008)], m["deck"])
        wz = l2 - 0.034
        for k in range(4):
            mb.box((bx1 + 0.0012, -0.039 + 0.026 * k, wz), (0.004, 0.021, 0.03), m["glass"])
        for side in (1, -1):
            a, b = Vector((bx1 - ch, side * bw)), Vector((bx1, side * (bw - ch)))
            d = b - a
            n = side * Vector((-d.y, d.x)).normalized()
            for k in (0.28, 0.72):
                c = a + d * k + n * 0.0012
                mb.box((c.x, c.y, wz), (d.length * 0.38, 0.004, 0.03), m["glass"], rot=(0, 0, math.atan2(d.y, d.x)))
            for x in (0.2, 0.235):
                mb.box((x, side * (bw + 0.0012), wz), (0.026, 0.004, 0.03), m["glass"])
        wx0, wx1, ww = 0.2, 0.285, 0.19
        mb.box(((wx0 + wx1) / 2, 0.0, l2 - 0.002), (wx1 - wx0, 2 * ww, 0.012), m["grey"])
        for side in (1, -1):
            yc = side * (bw - ch * (wx1 - (bx1 - ch)) / ch)
            rim = [(wx0, side * ww), (wx1, side * ww), (wx1, yc), (bx1, side * (bw - ch)), (bx1, 0.0)]
            for (ax, ay), (bx_, by_) in zip(rim, rim[1:]):
                d = Vector((bx_ - ax, by_ - ay))
                mb.box(((ax + bx_) / 2, (ay + by_) / 2, l2 + 0.016), (d.length + 0.006, 0.006, 0.03), m["grey"], rot=(0, 0, math.atan2(d.y, d.x)))
            mb.box((0.13, side * (bw - 0.003), l2 + 0.012), (0.14, 0.006, 0.022), m["grey"])
            # Brackets under the wings.
            mb.box((0.245, side * 0.15, l2 - 0.025), (0.008, 0.07, 0.04), m["grey"], rot=(side * 0.6, 0, 0))
        # The director: a pedestal, a house with a sloped front, the
        # rangefinder across it and a fire-control radar on top.
        dx = 0.14
        mb.tube([(dx, 0, l2), (dx, 0, l2 + 0.05)], 0.034, m["grey"], sides=16)
        mb.hexa(
            [
                (dx - 0.05, -0.045, l2 + 0.05),
                (dx + 0.055, -0.045, l2 + 0.05),
                (dx + 0.055, 0.045, l2 + 0.05),
                (dx - 0.05, 0.045, l2 + 0.05),
                (dx - 0.05, -0.04, l2 + 0.105),
                (dx + 0.03, -0.04, l2 + 0.105),
                (dx + 0.03, 0.04, l2 + 0.105),
                (dx - 0.05, 0.04, l2 + 0.105),
            ],
            m["grey"],
        )
        mb.tube([(dx + 0.005, -0.1, l2 + 0.085), (dx + 0.005, 0.1, l2 + 0.085)], 0.011, m["grey"], sides=12)
        for side in (1, -1):
            mb.box((dx + 0.005, side * 0.1, l2 + 0.085), (0.026, 0.012, 0.026), m["grey"])
            mb.box((dx + 0.018, side * 0.1, l2 + 0.085), (0.002, 0.008, 0.012), m["glass"])
        mb.box((dx + 0.0425, 0.0, l2 + 0.075), (0.002, 0.05, 0.012), m["glass"])
        mb.tube([(dx - 0.01, 0, l2 + 0.105), (dx - 0.01, 0, l2 + 0.13)], 0.006, m["gun"], sides=8)
        mb.box((dx + 0.0, 0.0, l2 + 0.145), (0.008, 0.075, 0.035), m["gun"])
        for k in range(5):
            mb.box((dx + 0.006, -0.03 + 0.015 * k, l2 + 0.145), (0.004, 0.002, 0.03), m["grey"])
        # Whip aerials from the wings.
        for side in (1, -1):
            mb.tube([(0.22, side * 0.18, l2), (0.2, side * 0.22, l2 + 0.38)], 0.0035, m["gun"], sides=5, radius_end=0.0015)
        mb.finish(parent=f)

    def _build_mast(self):
        """A tripod mast aft of the bridge: a platform with the surface
        radar, a yard with signal halyards and wire aerials, the air-search
        radar turning at the top, a pole with a light and the pennant."""
        m, f = self.m, self.float
        l1, l2 = self.l1, self.l2
        mx, top = 0.02, 0.86

        def leg_x(z):
            return mx - 0.03 * (z - l1) / (top - l1)

        stretch(rod(0.009, m["grey"], parent=f, verts=8), (mx, 0, l1), (leg_x(top), 0, top))
        for side in (1, -1):
            stretch(rod(0.0065, m["grey"], parent=f, verts=8), (mx - 0.13, side * 0.085, l1), (leg_x(0.64), 0, 0.64))
        mb = MeshBuilder("mast")
        pz = 0.62
        mb.tube([(leg_x(pz), 0, pz - 0.01), (leg_x(pz), 0, pz + 0.002)], 0.055, m["grey"], sides=18)
        mb.box((leg_x(pz) + 0.035, 0, pz + 0.012), (0.018, 0.018, 0.024), m["gun"])
        mb.box((leg_x(pz) + 0.04, 0, pz + 0.04), (0.012, 0.085, 0.032), m["gun"], rot=(0, -0.25, 0))
        mb.tube([(leg_x(pz) + 0.04, 0, pz + 0.024), (leg_x(pz) + 0.075, 0, pz + 0.04)], 0.003, m["gun"], sides=5)
        yz = 0.74
        mb.tube([(leg_x(yz), -0.18, yz), (leg_x(yz), 0.18, yz)], 0.005, m["grey"], sides=8)
        for side in (1, -1):
            mb.box((leg_x(yz), side * 0.18, yz - 0.012), (0.012, 0.012, 0.016), m["black"])
        mb.tube([(leg_x(top), 0, top - 0.02), (leg_x(top), 0, top + 0.02)], 0.03, m["grey"], sides=14)
        mb.tube([(leg_x(top), 0, top + 0.02), (leg_x(top) - 0.01, 0, 1.13)], 0.005, m["grey"], sides=6, radius_end=0.003)
        mb.box((leg_x(top) - 0.01, 0, 1.135), (0.012, 0.012, 0.012), m["glass"])
        mb.finish(parent=f)
        # Halyards to the bridge wings, aerial wires aft.
        for side in (1, -1):
            stretch(rod(0.0018, m["black"], parent=f, verts=4), (leg_x(yz), side * 0.175, yz), (0.27, side * 0.18, l2 + 0.03))
            stretch(rod(0.0018, m["black"], parent=f, verts=4), (leg_x(yz), side * 0.17, yz), (-0.72, side * 0.025, 0.7))
        # The air-search radar: a bedspring array turning on its pedestal.
        self.radar = empty("radar", (leg_x(top), 0, top + 0.05), parent=f)
        rb = MeshBuilder("air_radar")
        rb.tube([(0, 0, -0.03), (0, 0, 0.01)], 0.012, m["gun"], sides=10)
        w, h, zc = 0.27, 0.11, 0.07
        for k in range(7):
            y = -w / 2 + w * k / 6
            rb.box((0, y, zc), (0.006, 0.005, h), m["gun"])
        for z in (zc - h / 2, zc, zc + h / 2):
            rb.box((0, 0, z), (0.006, w + 0.005, 0.005), m["gun"])
        for k in range(12):
            y = -w / 2 + w * (k + 0.5) / 12
            for z in (zc - h / 4, zc + h / 4):
                rb.box((0, y, z), (0.004, 0.018, 0.003), m["grey"])
        for side in (1, -1):
            rb.tube([(0, 0, 0.01), (0, side * 0.06, zc - h / 2)], 0.003, m["gun"], sides=5)
        rb.finish(parent=self.radar)
        self.pennant = Streamer(m["team"], f, (leg_x(top) - 0.01, 0, 1.1), length=0.3, height=0.05, segments=5)

    def _funnel(self, x, z0, top, seed):
        """A raked oval funnel: grey, a team band under a black cap, a rim
        and a steam pipe and siren up its sides; returns where its haze
        leaves."""
        m, f, r, sx, sy = self.m, self.float, 0.045, 1.5, 0.86
        fun = empty("funnel", (x, 0, z0), parent=f)
        fun.rotation_euler = (0, -self.RAKE, 0)
        h = (top - z0) / math.cos(self.RAKE)
        grey = tint(m["grey"], 0.78)
        for rr, a, b, mat in (
            (r * 1.16, -0.01, 0.03, grey),
            (r, 0.0, h * 0.66, grey),
            (r * 1.025, h * 0.66, h * 0.83, m["team"]),
            (r * 1.02, h * 0.83, h, m["black"]),
        ):
            cylinder(rr, b - a, (0, 0, (a + b) / 2), mat, verts=28, parent=fun).scale = (sx, sy, 1.0)
        ring(r * 1.035, 0.006, (0, 0, h), m["black"], parent=fun, segments=28).scale = (sx, sy, 1.0)
        cylinder(r * 0.92, 0.01, (0, 0, h - 0.006), m["bore"], verts=24, parent=fun).scale = (sx, sy, 1.0)
        # A raked cap plate on struts above the opening, a grille across it.
        for k in (-1, 0, 1):
            box((r * sx * 1.9, 0.004, 0.004), (0, k * r * sy * 0.5, h + 0.004), m["black"], parent=fun, bevel=False)
        cylinder(0.006, h + 0.04, (-r * sx - 0.008, 0, (h + 0.04) / 2), grey, verts=8, parent=fun)
        cylinder(0.005, h * 0.9, (r * sx + 0.006, 0, h * 0.45), grey, verts=8, parent=fun)
        cylinder(0.009, 0.02, (r * sx + 0.006, 0, h * 0.9 + 0.01), m["gun"], verts=10, parent=fun)
        self.funnels.append(Vector((x - math.sin(self.RAKE) * h, 0, z0 + math.cos(self.RAKE) * h)))
        self.haze.append(_Smoke(f, m["exhaust"], 14, seed=seed, lumps=0.32))

    def _build_funnels(self):
        m, f, hull = self.m, self.float, self.hull
        self.funnels, self.haze = [], []
        self._funnel(-0.17, self.l1, 0.6, seed=61)
        # The second funnel on its casing, with a pole for the aerials.
        cx, cz = -0.6, hull.deck_z(-0.6) + 0.075
        box((0.14, 0.11, cz - 0.12), (cx, 0, (cz + 0.12) / 2), m["grey"], parent=f)
        box((0.125, 0.095, 0.004), (cx, 0, cz + 0.001), m["deck"], parent=f, bevel=False)
        self._funnel(cx, cz, 0.57, seed=67)
        stretch(rod(0.0055, m["grey"], parent=f, verts=6), (cx - 0.08, 0, cz), (-0.72, 0, 0.72))

    # Amidships and aft ---------------------------------------------------------

    def _boat(self, x, side):
        """A motor boat hanging in its davits beside the deckhouse."""
        m, f, hull = self.m, self.float, self.hull
        z = self.l1 - 0.05
        holder = empty("boat", (x, side * 0.163, z), parent=f)
        bm = {
            "hull": [m["grey"], tint(m["grey"], 0.95), tint(m["grey"], 1.05)],
            "tar": m["grey"],
            "inner": m["deck"],
            "deck": m["grey"],
            "foam": m["foam"],
        }
        Hull(0.21, 0.066, 0.042, rise=(0.01, 0.016), rake=(0.75, 0.7), deck=(0.08, 0.12), floor=0.008, wall=0.005, n=14).build(
            m, bm, parent=holder, strakes=2, ribs=(), tar=False, foam=False, stem=False, name="motor_boat"
        )
        box((0.11, 0.054, 0.012), (-0.03, 0, 0.044), m["canvas"], parent=holder)
        box((0.045, 0.044, 0.026), (0.04, 0, 0.05), m["grey"], parent=holder)
        box((0.002, 0.034, 0.01), (0.063, 0, 0.056), m["glass"], parent=holder, bevel=False)
        mb = MeshBuilder("davits")
        for dx in (-0.08, 0.08):
            xx = x + dx
            base = hull.deck_z(xx)
            yo = side * (hull.deck_half(xx) - 0.014)
            pts = [(xx, yo, base), (xx, yo, z + 0.075), (xx, yo - side * 0.012, z + 0.1), (xx, side * 0.163, z + 0.104)]
            mb.tube(pts, 0.0055, m["grey"], sides=8)
            mb.tube([(xx, side * 0.163, z + 0.1), (xx - dx * 0.1, side * 0.163, z + 0.045)], 0.0016, m["rope"], sides=4)
        mb.finish(parent=f)

    def _build_amidships(self):
        m, f, hull = self.m, self.float, self.hull
        for side in (1, -1):
            self._boat(-0.17, side)
            self._tub(-0.6, side * 0.152, hull.deck_z(-0.6), side * 0.9)
        self._tubes(-0.41)
        self._tubes(-0.82)
        mb = MeshBuilder("vents")
        for x, y in ((-0.33, 0.13), (-0.33, -0.13), (-0.7, 0.14), (-0.7, -0.14), (0.0, 0.14)):
            z = hull.deck_z(x)
            mb.tube([(x, y, z), (x, y, z + 0.05)], 0.011, m["grey"], sides=10)
            mb.tube([(x, y, z + 0.05), (x, y, z + 0.06)], 0.02, m["grey"], sides=12)
        mb.finish(parent=f)

    def _build_quarterdeck(self):
        """The after gun, depth charge racks over the stern, and the ensign."""
        m, f, hull = self.m, self.float, self.hull
        dz = hull.deck_z
        self._gun_house(-1.03, dz(-1.03), facing=math.pi)
        mb = MeshBuilder("depth_charges")
        x0, x1 = -1.255, -1.13
        for side in (1, -1):
            y = side * 0.105
            z = dz(x1)
            for dy in (-0.022, 0.022):
                mb.box(((x0 + x1) / 2, y + dy, z + 0.03), (x1 - x0, 0.005, 0.006), m["grey"], rot=(0, -0.08, 0))
                for x in (x0 + 0.01, x1 - 0.01):
                    mb.box((x, y + dy, z + 0.015), (0.006, 0.006, 0.03), m["grey"])
            for k in range(4):
                x = x0 + 0.022 + k * 0.03
                mb.tube([(x, y - 0.018, z + 0.05 - 0.0025 * k), (x, y + 0.018, z + 0.05 - 0.0025 * k)], 0.0145, m["black"], sides=12)
        mb.finish(parent=f)
        sx = hull.x(0.0, 1.0) + 0.02
        staff = empty("staff", (sx, 0, dz(sx)), parent=f)
        staff.rotation_euler = (0, -0.2, 0)
        cylinder(0.0055, 0.36, (0, 0, 0.18), m["grey"], verts=8, parent=staff)
        self.ensign = _Flag(m["team"], staff, (-0.005, 0, 0.35), 0.22, 0.145, segments=5)

    # Rig contract --------------------------------------------------------------

    def face(self, direction):
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def _exhaust(self, t, drift, rise, spread):
        """The funnels' thin haze: puffs leaving each cap, growing and
        thinning as they drift."""
        for k, (top, smoke) in enumerate(zip(self.funnels, self.haze)):
            n = len(smoke.puffs)
            for i in range(n):
                # Each puff its own size and path, so the haze stays loose.
                size = 0.75 + 0.5 * ((i * 0.618 + k * 0.31) % 1.0)
                side = ((i * 0.382 + k * 0.5) % 1.0) - 0.5
                age = (t + (i + 0.5 * k) / n) % 1.0
                wob = 0.046 * math.sin(2 * math.pi * (age * 1.3 + i * 0.37 + k * 0.2)) + 0.18 * side * age
                at = top + Vector((drift * age**0.9 + 0.03 * side * age, wob, 0.015 + rise * age**0.8 * (0.85 + 0.3 * size - 0.15)))
                radius = (0.018 + spread * age**0.8) * size
                alpha = 0.2 * _smooth(age / 0.1) * (1.0 - age) ** 1.4
                smoke.put(i, at, radius, alpha, (1.0, 1.0, 0.8))

    def pose(self, anim, t):
        s = math.sin(2 * math.pi * t)
        f = self.float
        if anim == "sail":
            self.wash.pose(t)
            f.location = (0, 0, 0.008 * s)
            f.rotation_euler = (0.005 * math.sin(2 * math.pi * t + 0.8), -0.006 - 0.008 * math.cos(2 * math.pi * t), 0)
            self._exhaust(t, -1.18, 0.32, 0.13)
            self.pennant.pose(t, amp=0.15)
            self.ensign.pose(t, amp=0.18, droop=-0.06)
            self.jack.pose(t + 0.3, amp=0.2, droop=-0.04)
        else:
            self.wash.clear()
            f.location = (0, 0, 0.006 * s)
            f.rotation_euler = (0.014 * math.sin(2 * math.pi * t + 1.0), 0.005 * s, 0)
            self._exhaust(t, -0.16, 0.46, 0.09)
            self.pennant.pose(t, amp=0.3, droop=0.3)
            self.ensign.pose(t, amp=0.25, droop=-0.55)
            self.jack.pose(t + 0.3, amp=0.25, droop=-0.5)
        self.radar.rotation_euler = (0, 0, math.pi * t)


# The heavy warship -------------------------------------------------------------


class Battleship(Destroyer):
    """A modern battleship of our own design, the heavy warship line's tier 4:
    the destroyer's rig (hull, wash, gun houses, funnel, boats, haze and
    flags) on a hull 3 tiles long and half again as broad, with a stepped
    tower bridge, three big twin gun houses (the second raised over the
    first), one broad funnel, a tall mast with a turning radar and a team
    landing circle on the quarterdeck. Bow toward +X, on the water line
    Z = 0. Animations: idle and sail."""

    NUMBER = "62"
    RAKE = 0.1
    BIG = 1.75  # the gun houses, scaled up from the destroyer's

    def __init__(self):
        self.m = _mats()
        self.root = empty("battleship")
        self.float = empty("float", parent=self.root)
        self.hull = _Hull(length=3.0, beam=0.68, freeboard=0.19, rake=0.22, sheer=(0.02, 0.11), transom=(0.52, 0.68), n=48)
        self._build_hull()
        self._build_foredeck()
        self._build_bridge()
        self._build_mast()
        self._build_funnels()
        self._build_amidships()
        self._build_quarterdeck()
        self.pose("idle", 0.0)

    def _hull_number(self, side, x, z, height):
        # The destroyer's number sits on its bow; move it to this one's.
        return super()._hull_number(side, x + 0.3, z + 0.03, height * 1.3)

    def _big_gun(self, x, z, facing=0.0):
        t = self._gun_house(x, z, facing)
        t.scale = (self.BIG,) * 3
        return t

    def _build_foredeck(self):
        m, f, hull = self.m, self.float, self.hull
        dz = hull.deck_z
        jx = hull.x(1.0, 1.0) - 0.05
        jz = dz(jx)
        cylinder(0.006, 0.24, (jx, 0, jz + 0.12), m["grey"], verts=6, parent=f)
        self.jack = _Flag(m["team"], f, (jx - 0.004, 0, jz + 0.235), 0.12, 0.08, segments=3)
        mb = MeshBuilder("foredeck")
        z = dz(1.25)
        for side in (1, -1):
            mb.tube([(1.25, side * 0.05, z + 0.006), (1.25, side * 0.05, z + 0.045)], 0.02, m["gun"], sides=12)
            for x in (1.15, 0.45, -0.6, -1.2):
                y = side * (hull.deck_half(x) - 0.035)
                for dx in (-0.014, 0.014):
                    mb.tube([(x + dx, y, dz(x)), (x + dx, y, dz(x) + 0.02)], 0.007, m["gun"], sides=8)
            a, b = Vector((1.18, 0.0)), Vector((1.08, side * 0.22))
            mid, d = (a + b) / 2, b - a
            mb.box((mid.x, mid.y, dz(mid.x) + 0.014), (d.length, 0.01, 0.034), m["hull"], rot=(0, 0, math.atan2(d.y, d.x)))
        mb.finish(parent=f)
        self._big_gun(0.95, dz(0.95))
        # The second gun house on a barbette, firing over the first.
        bz = dz(0.66) + 0.08
        cylinder(0.13, 0.08, (0.66, 0, bz - 0.04), m["grey"], verts=32, parent=f)
        self._big_gun(0.66, bz)

    def _build_bridge(self):
        """A long deckhouse amidships and the stepped tower over its fore
        end: four levels narrowing upward, a band of bridge windows with
        wings, and a director on its roof."""
        m, f, hull = self.m, self.float, self.hull
        l1 = self.l1 = hull.deck_z(0.4) + 0.11
        x0, x1, hw = -0.62, 0.48, 0.125
        box((x1 - x0, 2 * hw, l1 - 0.14), ((x0 + x1) / 2, 0, (l1 + 0.14) / 2), m["grey"], parent=f)
        box((x1 - x0 - 0.02, 2 * hw - 0.02, 0.004), ((x0 + x1) / 2, 0, l1 + 0.001), m["deck"], parent=f, bevel=False)
        mb = MeshBuilder("deckhouse")
        for side in (1, -1):
            for x in (-0.5, -0.3, 0.05, 0.2, 0.38):
                mb.tube([(x, side * hw, l1 - 0.035), (x, side * (hw + 0.002), l1 - 0.035)], 0.006, m["bore"], sides=8)
        mb.finish(parent=f)
        bx = 0.3
        z = l1
        mb = MeshBuilder("tower")
        for k, (l, w, h) in enumerate(((0.32, 0.135, 0.1), (0.28, 0.125, 0.1), (0.24, 0.112, 0.095), (0.2, 0.1, 0.09), (0.17, 0.092, 0.085))):
            x0_, x1_ = bx - l / 2 - 0.02 * k, bx + l / 2 - 0.02 * k
            mb.loft([_plan(x0_, x1_, w, 0.04, z, 0.012), _plan(x0_, x1_, w, 0.04, z + h, 0.012)], m["grey"])
            mb.loft([_plan(x0_ - 0.006, x1_ + 0.006, w + 0.006, 0.042, z + h, 0.012), _plan(x0_ - 0.006, x1_ + 0.006, w + 0.006, 0.042, z + h + 0.008, 0.012)], m["deck"])
            if k in (1, 4):
                for j in range(5):
                    mb.box((x1_ + 0.0012, -w * 0.55 + w * 1.1 * j / 4, z + h * 0.62), (0.004, w * 0.2, 0.03), m["glass"])
                for side in (1, -1):
                    for xx in (x1_ - 0.06, x1_ - 0.12):
                        mb.box((xx, side * (w + 0.0012), z + h * 0.62), (0.035, 0.004, 0.03), m["glass"])
            if k == 3:
                mb.box((x1_ - 0.05, 0.0, z + h + 0.004), (0.08, 0.44, 0.012), m["grey"])
                for side in (1, -1):
                    mb.box((x1_ - 0.05, side * 0.22, z + h + 0.022), (0.08, 0.006, 0.034), m["grey"])
            z += h + 0.008
        self.l2 = z
        # The director on the roof, with a team band.
        dx = bx - 0.06
        mb.tube([(dx, 0, z), (dx, 0, z + 0.05)], 0.04, m["grey"], sides=16)
        mb.box((dx, 0, z + 0.08), (0.11, 0.1, 0.06), m["grey"])
        mb.box((dx, 0, z + 0.113), (0.104, 0.094, 0.008), m["team"])
        mb.box((dx + 0.056, 0, z + 0.085), (0.002, 0.06, 0.014), m["glass"])
        mb.finish(parent=f)

    def _build_mast(self):
        """A tall raked pole mast from the tower, a yard, a platform with a
        surface radar and the air-search radar turning at the top."""
        m, f = self.m, self.float
        mx, base, top = 0.12, self.l2 + 0.08, 1.6
        mb = MeshBuilder("mast")
        mb.tube([(mx + 0.03, 0, self.l2), (mx, 0, top)], 0.016, m["grey"], sides=10, radius_end=0.01)
        for side in (1, -1):
            mb.tube([(mx - 0.12, side * 0.1, self.l1), (mx + 0.012, 0, base + 0.25)], 0.009, m["grey"], sides=8)
        pz = base + 0.2
        mb.tube([(mx + 0.01, 0, pz - 0.01), (mx + 0.01, 0, pz + 0.004)], 0.07, m["grey"], sides=18)
        mb.box((mx + 0.06, 0, pz + 0.045), (0.014, 0.11, 0.04), m["gun"], rot=(0, -0.25, 0))
        yz = pz + 0.16
        mb.tube([(mx + 0.006, -0.24, yz), (mx + 0.006, 0.24, yz)], 0.006, m["grey"], sides=8)
        mb.finish(parent=f)
        self.radar = empty("radar", (mx, 0, top - 0.06), parent=f)
        rb = MeshBuilder("air_radar")
        rb.tube([(0, 0, -0.03), (0, 0, 0.01)], 0.014, m["gun"], sides=10)
        w, h, zc = 0.34, 0.13, 0.08
        for k in range(8):
            rb.box((0, -w / 2 + w * k / 7, zc), (0.007, 0.006, h), m["gun"])
        for z in (zc - h / 2, zc, zc + h / 2):
            rb.box((0, 0, z), (0.007, w + 0.006, 0.006), m["gun"])
        rb.finish(parent=self.radar)
        self.pennant = Streamer(m["team"], f, (mx - 0.004, 0, yz - 0.01), length=0.34, height=0.06, segments=5)
        for side in (1, -1):
            stretch(rod(0.002, m["black"], parent=f, verts=4), (mx, side * 0.23, yz), (-0.5, side * 0.03, 0.95))

    def _build_funnels(self):
        m, f = self.m, self.float
        self.funnels, self.haze = [], []
        x, z0 = -0.12, self.l1
        self._funnel(x, z0, 1.02, seed=71)
        funnel = [c for c in f.children if c.name.startswith("funnel")][-1]
        funnel.scale = (1.6, 1.9, 1.0)
        # The after mast on the deckhouse.
        stretch(rod(0.009, m["grey"], parent=f, verts=8), (-0.5, 0, self.l1), (-0.52, 0, 1.0))

    def _build_amidships(self):
        m, f, hull = self.m, self.float, self.hull
        for side in (1, -1):
            self._boat(-0.36, side)
            for x in (0.08, -0.56):
                self._tub(x, side * 0.215, hull.deck_z(x), side * 1.1)
        mb = MeshBuilder("vents")
        for x, y in ((-0.7, 0.16), (-0.7, -0.16), (0.52, 0.17), (0.52, -0.17)):
            z = hull.deck_z(x)
            mb.tube([(x, y, z), (x, y, z + 0.05)], 0.013, m["grey"], sides=10)
            mb.tube([(x, y, z + 0.05), (x, y, z + 0.062)], 0.023, m["grey"], sides=12)
        mb.finish(parent=f)

    def _build_quarterdeck(self):
        """The after gun house, a team landing circle on the quarterdeck and
        the ensign at the stern."""
        m, f, hull = self.m, self.float, self.hull
        dz = hull.deck_z
        self._big_gun(-0.9, dz(-0.9), facing=math.pi)
        cx = -1.27
        cz = dz(cx) + 0.004
        cylinder(0.14, 0.004, (cx, 0, cz), m["team"], verts=40, parent=f)
        ring(0.14, 0.006, (cx, 0, cz + 0.002), m["white"], segments=40, parent=f).scale = (1, 1, 0.3)
        for y in (-0.04, 0.04):
            box((0.11, 0.018, 0.004), (cx, y, cz + 0.003), m["white"], parent=f, bevel=False)
        box((0.018, 0.08, 0.004), (cx, 0, cz + 0.003), m["white"], parent=f, bevel=False)
        sx = hull.x(0.0, 1.0) + 0.02
        staff = empty("staff", (sx, 0, dz(sx)), parent=f)
        staff.rotation_euler = (0, -0.2, 0)
        cylinder(0.006, 0.4, (0, 0, 0.2), m["grey"], verts=8, parent=staff)
        self.ensign = _Flag(m["team"], staff, (-0.005, 0, 0.39), 0.26, 0.17, segments=5)


# The portraits are framed lower than the plain warship's (look-at target, size).
PORTRAIT_FRAMING = {"warship": ((0.03, -0.02, 0.4), 2.8), "heavy_warship": ((0.03, -0.02, 0.5), 3.4)}

UNITS = {"warship": Destroyer, "heavy_warship": Battleship}
