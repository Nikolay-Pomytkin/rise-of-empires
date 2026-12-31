"""The Industrial era's fishing boat (about 1880-1910), one look for every
culture: see industrial.py and render_all.py, "Eras". The fishing boat has
one tier, so it is drawn in its owner's era.

`Drifter` is a steam drifter of our own design, about 1.6 tiles long: a
black wooden hull with a team sheer strake, a low bulwark, a tall thin
funnel with a team band breathing coal smoke, a small wheelhouse aft, a
mizzen mast with a tan-bark sail, a foremast with a team pennant, a steam
capstan forward and nets heaped in the hold, with cork floats and canvas
buoys on deck.

It has the plain fishing boat's animations: `idle` (lying on the water,
smoke rising), `sail` (steaming, the mizzen full, a wake, the smoke
streaming aft) and `fish`: lying to her nets, a line of floats on the
water to port drawn in toward a roller on the bow while the capstan turns,
the net coming up out of the water over the rail with fish in its meshes.
Floats and fish are evenly spaced and move one space a loop, so the loop
joins up. There is no crew: like the era's other ships, the boat works by
itself.

`modern_fishing.py` builds its trawler on the same pieces (`_Boat`).

Materials are named `indf_*` (`kit.paint` keeps one material per name).
"""

import math

import bpy
from mathutils import Vector

from industrial_engines import _IronHull, _Smoke, _Wake, _froth, _haze, _show
from kit import MeshBuilder, box, cylinder, empty, lumpy, paint, ring, sphere, tint
from models import BM, Streamer, _fish, boat_mats, rod, sail_cloth, stretch, water_cut
from siege import _smooth


def _mats():
    m = BM()
    bm = boat_mats(m)
    m.update(
        {
            "indf_tar": paint("indf_tarred_hull", (0.11, 0.1, 0.095), (0.06, 0.055, 0.05), scale=10, roughness=0.6),
            "indf_seam": paint("indf_hull_seam", (0.05, 0.045, 0.04), (0.03, 0.03, 0.03), scale=10),
            "indf_deck": paint("indf_deck", (0.6, 0.5, 0.36), (0.42, 0.33, 0.22), scale=14),
            "indf_varnish": paint("indf_varnish", (0.5, 0.3, 0.15), (0.32, 0.18, 0.08), scale=10, roughness=0.45),
            "indf_white": paint("indf_white", (0.88, 0.87, 0.82), (0.72, 0.71, 0.66), scale=6, roughness=0.6),
            "indf_black": paint("indf_black", (0.08, 0.08, 0.085), (0.04, 0.04, 0.045), scale=8, roughness=0.5),
            "indf_iron": paint("indf_iron", (0.22, 0.22, 0.23), (0.12, 0.12, 0.13), scale=8, roughness=0.5, metallic=0.4),
            "indf_brass": paint("indf_brass", (0.86, 0.66, 0.3), (0.6, 0.42, 0.16), scale=8, roughness=0.3, metallic=0.75),
            "indf_bark": paint("indf_tan_bark", (0.6, 0.32, 0.18), (0.42, 0.2, 0.1), scale=10),
            "indf_buoy": paint("indf_buoy", (0.86, 0.8, 0.66), (0.66, 0.58, 0.44), scale=9),
            "indf_lifebuoy": paint("indf_lifebuoy", (0.9, 0.42, 0.2), (0.7, 0.28, 0.12), scale=8),
            "smoke": _haze("indf_coal_smoke", (0.34, 0.33, 0.32), (0.17, 0.17, 0.17)),
            "froth": _froth("indf_froth", (0.95, 0.97, 0.98)),
            "foam": bm["foam"],
            "net": bm["net"],
            "cork": bm["cork"],
        }
    )
    return m, bm


class _Boat:
    """What the later fishing boats share: a decked hull on the water line
    with a bulwark, foam round it and a wake under way, funnel smoke, and
    the hauling of a net: floats on the water drawn in toward the boat and
    the net rising over a roller with fish in it."""

    FLOATS = 7
    FISH = 5

    def __init__(self, name, m, bm, hull):
        self.m, self.bm, self.hull = m, bm, hull
        self.root = empty(name)
        self.float = empty("float", parent=self.root)
        water_cut(parent=self.root)
        fb = MeshBuilder("foam")
        for side in (1, -1):
            rings = []
            for u in hull.us:
                x, h = hull.x(u, 0.0), hull.half(u, 0.0)
                w = 0.02 + 0.035 * max(0.0, 2 * u - 1) ** 2
                rings.append([(x, side * (h - 0.01), 0.0), (x, side * (h + w), 0.0), (x, side * (h + w), 0.006), (x, side * (h - 0.01), 0.008)])
            fb.loft(rings, m["foam"])
        fb.finish(parent=self.root)
        self.wake = _Wake(hull, m["froth"], self.root)
        self.smoke = None

    def face(self, direction):
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def deck_rings(self, mb, mat):
        hull = self.hull
        rings = []
        for u in hull.us:
            x, h, z = hull.x(u, 1.0), hull.half(u, 1.0), hull.deck(u)
            rings.append([(x, -h, z - 0.02), (x, h, z - 0.02), (x, h, z + 0.003), (x, -h, z + 0.003)])
        mb.loft(rings, mat)

    def bulwark(self, mb, mat, height, cap=None, inner=None):
        """A low wall round the deck's edge, with a rail on top."""
        hull = self.hull
        for side in (1, -1):
            rings = []
            for u in hull.us:
                x, h, z = hull.x(u, 1.0), hull.half(u, 1.0), hull.deck(u)
                rings.append([(x, side * h, z - 0.01), (x, side * h, z + height), (x, side * (h - 0.014), z + height), (x, side * (h - 0.014), z - 0.01)])
            mb.loft(rings, mat)
            if inner is not None:
                rings = []
                for u in hull.us[1:-1]:
                    x, h, z = hull.x(u, 1.0), hull.half(u, 1.0), hull.deck(u)
                    rings.append([(x, side * (h - 0.015), z), (x, side * (h - 0.015), z + height - 0.004), (x, side * (h - 0.017), z + height - 0.004), (x, side * (h - 0.017), z)])
                mb.loft(rings, inner)
            if cap is not None:
                pts = [(hull.x(u, 1.0), side * (hull.half(u, 1.0) - 0.007), hull.deck(u) + height + 0.004) for u in hull.us[1:-1]]
                mb.tube(pts, 0.011, cap, sides=5)

    # Smoke ---------------------------------------------------------------------

    def make_smoke(self, top, count=12, seed=21):
        self.smoke_top = Vector(top)
        self.smoke = _Smoke(self.float, self.m["smoke"], count, seed=seed, lumps=0.3)

    def puff(self, t, drift, rise, spread, size=0.03, alpha=0.7):
        n = len(self.smoke.puffs)
        for i in range(n):
            age = (t + i / n) % 1.0
            wob = 0.02 * math.sin(2 * math.pi * (age * 1.5 + i * 0.37))
            at = self.smoke_top + Vector((drift * age**0.9, wob, rise * age**0.8))
            self.smoke.put(i, at, size + spread * age**0.7, alpha * _smooth(age / 0.12) * (1.0 - age) ** 1.5)

    # Hauling a net ---------------------------------------------------------------

    def make_haul(self, roller, out, spacing=0.17, net_w=0.12, fish_size=0.085):
        """The gear for `fish`: floats strung out from `roller` (in the
        float's frame, at the rail) along `out` (a direction on the water),
        a curtain of net from the roller down to the water, fish in it."""
        m, bm = self.m, self.bm
        self.roller = Vector(roller)
        self.out = Vector((out[0], out[1], 0.0)).normalized()
        self.spacing = spacing
        self.haul = empty("haul", parent=self.root)
        self.floats = []
        for _ in range(self.FLOATS):
            e = empty("buoy", parent=self.haul)
            sphere(0.032, (0, 0, 0.012), m["cork"], scale=(1.3, 1.0, 0.7), subdiv=2, parent=e)
            # Each float takes its neighbour's place when the loop wraps.
            sphere(0.025, (0, 0, 0.026), m["indf_buoy"], subdiv=2, parent=e)
            self.floats.append(e)
        self.ripples = [ring(0.045, 0.0045, (0, 0, 0.0), m["foam"], segments=16, parent=self.haul) for _ in range(self.FLOATS)]
        self.net_w = net_w
        self.curtain = None
        self.headrope = rod(0.006, m["rope"], parent=self.haul)
        self.fish = [_fish(bm, (0, 0, 0), size=fish_size, parent=self.haul) for _ in range(self.FISH)]
        self.splash = [sphere(0.03, (0, 0, 0), m["foam"], scale=(1, 1, 0.5), subdiv=1, parent=self.haul) for _ in range(3)]

    def _curtain(self, a, b):
        """Rebuild the net between the roller `a` and the water at `b`."""
        mb = MeshBuilder("net_curtain")
        a, b = Vector(a), Vector(b)
        side = (b - a).cross(Vector((0, 0, 1)))
        side = side.normalized() * (self.net_w / 2) if side.length > 1e-6 else Vector((self.net_w / 2, 0, 0))
        n = 16
        pts = []
        for k in range(n + 1):
            s = k / n
            p = a + (b - a) * s
            p.z -= 0.05 * math.sin(math.pi * s)  # it sags
            pts.append(p)
        mat = self.m["net"]
        # Diamond meshes: cords crossing each other along the band.
        lanes = 6
        for j in range(-lanes, lanes + 1):
            line = []
            for k, p in enumerate(pts):
                # A zigzag from edge to edge and back.
                w = abs(((j + k) % (2 * lanes)) - lanes) / lanes * 2 - 1
                line.append(p + side * w)
            mb.tube(line, 0.0028, mat, sides=4)
        for sgn in (-1, 1):
            mb.tube([p + side * sgn for p in pts], 0.006, self.m["rope"], sides=4)
        curtain = mb.finish(parent=self.haul)
        # New meshes start in the scene. Keep the net in the same
        # collection as its boat so all eight heading instances see it.
        if self.curtain is None:
            self.curtain = curtain
            for collection in tuple(curtain.users_collection):
                collection.objects.unlink(curtain)
            for collection in self.haul.users_collection:
                collection.objects.link(curtain)
        else:
            old = self.curtain.data
            self.curtain.data = curtain.data
            bpy.data.objects.remove(curtain, do_unlink=True)
            bpy.data.meshes.remove(old)

    def pose_haul(self, t):
        """`t` through the loop: every float and fish one space nearer."""
        bpy.context.view_layer.update()
        _show([self.haul] + list(self.haul.children_recursive), True)
        roller = self.float.matrix_local @ self.roller
        entry = Vector((roller.x, roller.y, 0.0)) + self.out * 0.12
        self._curtain(roller, entry)
        sp = self.spacing
        for k, (e, rip) in enumerate(zip(self.floats, self.ripples)):
            place = k + 1 - t
            s = place * sp
            at = entry + self.out * s
            e.location = (at.x, at.y, 0.004 * math.sin(math.tau * (t + place * 0.3)))
            e.rotation_euler = (0, 0, math.atan2(self.out.y, self.out.x))
            # The far float comes into sight, the near one goes under the
            # roller.
            grow = min(1.0, (self.FLOATS - place) / 0.6, place / 0.6)
            shown = grow > 0.05
            for o in [e] + list(e.children_recursive):
                o.hide_render = not shown
            e.scale = (max(grow, 0.05),) * 3
            spread = grow * (1.15 + 0.15 * math.sin(math.tau * (t + place * 0.4)))
            rip.location = (at.x, at.y, 0.0)
            rip.scale = (spread, spread, 0.3)
            rip.hide_render = not shown
        far = entry + self.out * (self.FLOATS * sp)
        stretch(self.headrope, entry + Vector((0, 0, 0.01)), far + Vector((0, 0, 0.01)))
        # Fish rise up the net to the roller.
        n = len(self.fish)
        across = (roller - entry).cross(Vector((0, 0, 1))).normalized()
        for k, fish in enumerate(self.fish):
            q = ((k + t) / n) % 1.0
            p = entry + (roller - entry) * q
            p.z -= 0.05 * math.sin(math.pi * q)
            fish.location = p + across * (0.035 * math.sin(q * n * 2.1))
            fish.rotation_euler = (0.4 * math.sin(q * n + math.tau * t), 1.2, q * n * 1.3)
            shown = 0.08 < q < 0.92
            for o in [fish] + list(fish.children_recursive):
                o.hide_render = not shown
        for k, drop in enumerate(self.splash):
            a = 2 * math.pi * (k / 3 + t)
            drop.location = entry + Vector((0.05 * math.cos(a), 0.05 * math.sin(a), 0.01))
            drop.scale = (0.6 + 0.4 * ((t * 2 + k / 3) % 1.0),) * 2 + (0.5,)

    def hide_haul(self):
        _show([self.haul] + list(self.haul.children_recursive), False)


class Drifter(_Boat):
    """A steam drifter: see the module's notes."""

    FUNNEL = (-0.12, 0.0)
    FUNNEL_TOP = 1.02

    def __init__(self):
        m, bm = _mats()
        hull = _IronHull(1.6, 0.5, 0.2, ram=-0.035, counter=0.09, sheer=(0.03, 0.09), n=30)
        super().__init__("drifter", m, bm, hull)
        f = self.float

        # The hull: tarred planking, its seams, a team sheer strake, a
        # white line over it, the deck and a bulwark capped in varnish.
        mb = MeshBuilder("drifter_hull")
        mb.loft([hull.ring(s) for s in (-0.4, 0.0, 0.2, 0.4, 0.6, 0.8, 0.92, 1.0)], m["indf_tar"], smooth=True, cap=False)
        for s in (0.2, 0.38, 0.56):
            hull.band(mb, m["indf_seam"], s, s + 0.025, 0.02, 0.98, out=0.002)
        hull.band(mb, m["team"], 0.7, 0.96, 0.03, 0.98, out=0.004)
        hull.band(mb, m["indf_white"], 0.96, 1.0, 0.02, 0.99, out=0.005)
        self.deck_rings(mb, m["indf_deck"])
        self.bulwark(mb, m["indf_tar"], 0.05, cap=m["indf_varnish"])
        seam = tint(m["indf_deck"], 0.6)
        for k in range(-3, 4):
            y = k * 0.06
            xs = [hull.x(u, 1.0) for u in hull.us if hull.half(u, 1.0) > abs(y) + 0.03]
            if len(xs) > 1:
                mb.box(((xs[0] + xs[-1]) / 2, y, hull.deck(0.5) + 0.004), (xs[-1] - xs[0], 0.004, 0.002), seam)
        mb.finish(parent=f)
        zd = hull.deck(0.5)

        # The engine casing and the funnel: tall and thin, black-topped,
        # with a team band and a steam pipe.
        fx, fy = self.FUNNEL
        box((0.32, 0.22, 0.08), (fx - 0.04, 0, zd + 0.04), m["indf_varnish"], parent=f)
        box((0.18, 0.14, 0.03), (fx - 0.1, 0, zd + 0.095), m["glass"], parent=f)
        h = self.FUNNEL_TOP - zd
        for r, z0, z1, mat in ((0.042, 0.06, h * 0.78, m["indf_black"]), (0.045, h * 0.56, h * 0.72, m["team"]), (0.044, h * 0.78, h, m["indf_black"])):
            cylinder(r, z1 - z0, (fx, fy, zd + (z0 + z1) / 2), mat, verts=18, parent=f)
        ring(0.045, 0.006, (fx, fy, zd + h), m["indf_black"], segments=18, parent=f)
        cylinder(0.034, 0.01, (fx, fy, zd + h - 0.003), m["window"], verts=14, parent=f)
        cylinder(0.008, h - 0.02, (fx - 0.055, 0, zd + h / 2), m["indf_brass"], verts=6, parent=f)
        for side in (1, -1):
            stretch(rod(0.003, m["rope"], parent=f), (fx, side * 0.03, zd + h * 0.8), (fx - 0.08, side * 0.2, zd + 0.05))

        # The wheelhouse aft: varnished, windowed, a white roof, a lifebuoy.
        wx = -0.46
        box((0.2, 0.22, 0.2), (wx, 0, zd + 0.1), m["indf_varnish"], parent=f)
        for side in (1, -1):
            for x in (wx - 0.05, wx + 0.05):
                box((0.06, 0.006, 0.06), (x, side * 0.111, zd + 0.14), m["glass"], parent=f, bevel=False)
        for y in (-0.06, 0.0, 0.06):
            box((0.006, 0.05, 0.06), (wx + 0.101, y, zd + 0.14), m["glass"], parent=f, bevel=False)
        box((0.25, 0.27, 0.02), (wx, 0, zd + 0.21), m["indf_white"], parent=f)
        ring(0.035, 0.012, (wx, -0.113, zd + 0.07), m["indf_lifebuoy"], rot=(math.pi / 2, 0, 0), segments=14, parent=f)
        cylinder(0.006, 0.04, (wx + 0.04, 0.0, zd + 0.24), m["indf_brass"], verts=6, parent=f)  # the whistle

        # The steam capstan forward, and the roller on the bow rail.
        cx = 0.36
        cylinder(0.06, 0.05, (cx, 0, zd + 0.025), m["indf_iron"], verts=16, parent=f)
        self.capstan = empty("capstan", (cx, 0, zd + 0.05), parent=f)
        cylinder(0.04, 0.09, (0, 0, 0.045), m["indf_iron"], verts=12, radius_top=0.034, parent=self.capstan)
        for k in range(6):
            a = 2 * math.pi * k / 6
            box((0.012, 0.02, 0.07), (0.037 * math.cos(a), 0.037 * math.sin(a), 0.045), m["indf_black"], rot=(0, 0, a), parent=self.capstan)
        cylinder(0.042, 0.012, (0, 0, 0.095), m["indf_brass"], verts=12, parent=self.capstan)
        rx = 0.48
        roller = (rx, hull.deck_half(rx) + 0.01, hull.deck_z(rx) + 0.07)
        cylinder(0.018, 0.12, roller, m["indf_white"], verts=10, rot=(0, math.pi / 2, 0), parent=f)
        for dx in (-0.065, 0.065):
            box((0.012, 0.03, 0.05), (rx + dx, roller[1] - 0.01, roller[2] - 0.015), m["indf_iron"], parent=f)

        # The nets in the hold, floats and buoys on deck, baskets of fish.
        heap = sphere(0.16, (0.12, 0.0, zd + 0.02), m["net"], scale=(1.3, 0.85, 0.35), subdiv=2, parent=f)
        lumpy(heap, strength=0.05, size=0.08, seed=5)
        for k in range(9):
            a = 2 * math.pi * k / 9
            sphere(0.02, (0.12 + 0.17 * math.cos(a), 0.11 * math.sin(a), zd + 0.05), m["cork"], scale=(1.2, 1.0, 0.8), subdiv=1, parent=f)
        for x, y in ((0.0, 0.17), (0.08, 0.18), (-0.22, -0.17)):
            sphere(0.04, (x, y, zd + 0.04), m["indf_buoy"], subdiv=2, parent=f)
        for x, y in ((-0.3, 0.14), (-0.3, -0.14)):
            cylinder(0.045, 0.06, (x, y, zd + 0.03), m["indf_varnish"], verts=12, radius_top=0.05, parent=f)
            for j in range(3):
                _fish(bm, (x + 0.02 * math.cos(j * 2.1), y + 0.02 * math.sin(j * 2.1), zd + 0.065), rot=j * 2.1, size=0.06, parent=f, tilt=0.2)

        # The foremast and the mizzen: a tan-bark sail sheeted to a bumkin.
        fmx, fmz = 0.56, 1.18
        cylinder(0.018, fmz - zd, (fmx, 0, (fmz + zd) / 2), m["indf_varnish"], verts=10, radius_top=0.013, parent=f)
        self.pennant = Streamer(m["team"], f, (fmx, 0, fmz + 0.01), length=0.26, height=0.07, segments=4)
        stretch(rod(0.003, m["rope"], parent=f), (fmx, 0, fmz - 0.05), (hull.x(1.0, 1.0) + 0.02, 0, hull.deck(1.0) + 0.02))
        stretch(rod(0.003, m["rope"], parent=f), (fmx, 0, fmz - 0.05), (fx, 0, zd + h))
        for side in (1, -1):
            stretch(rod(0.003, m["rope"], parent=f), (fmx, 0, fmz - 0.08), (fmx - 0.04, side * hull.deck_half(fmx), zd + 0.05))
        mmx, mmz = -0.66, 1.02
        zm = hull.deck_z(mmx)
        cylinder(0.016, mmz - zm, (mmx, 0, (mmz + zm) / 2), m["indf_varnish"], verts=10, radius_top=0.012, parent=f)
        bump = hull.x(0.0, 1.0) - 0.16
        cylinder(0.008, 0.22, (bump + 0.08, 0, zm + 0.06), m["indf_varnish"], verts=6, rot=(0, math.pi / 2, 0), parent=f)
        self.mizzen = empty("mizzen", (mmx, 0, mmz - 0.06), parent=f)
        self.mizzen_sail = sail_cloth(0.38, 0.62, 0.08, m["indf_bark"], seams=tint(m["indf_bark"], 0.7), parent=self.mizzen, loc=(-0.19, 0, 0), nu=6, nv=8, name="mizzen")
        self.mizzen_sail.rotation_euler = (0, 0, math.pi / 2)
        self.sheet = rod(0.003, m["rope"], parent=f)
        self.bumkin = Vector((bump - 0.03, 0, zm + 0.06))
        for side in (1, -1):
            stretch(rod(0.003, m["rope"], parent=f), (mmx, 0, mmz - 0.04), (mmx + 0.03, side * hull.deck_half(mmx), zm + 0.05))

        self.make_smoke((fx, fy, self.FUNNEL_TOP + 0.02))
        self.make_haul((rx, roller[1] + 0.02, roller[2]), (0.45, 1.0))
        self.pose("idle", 0.0)

    def _sail_set(self, fill, swing):
        self.mizzen.rotation_euler = (0, 0, swing)
        self.mizzen_sail.scale = (fill, 1, 1)
        bpy.context.view_layer.update()
        clew = self.mizzen.matrix_local @ Vector((-0.38, 0, -0.6))
        stretch(self.sheet, clew, self.bumkin)

    def pose(self, anim, t):
        s = math.sin(2 * math.pi * t)
        f = self.float
        if anim == "sail":
            self.wake.pose(t)
        else:
            self.wake.clear()
        self.capstan.rotation_euler = (0, 0, 0)
        if anim == "sail":
            f.location = (0, 0, 0.01 * s)
            f.rotation_euler = (0.02 + 0.006 * s, -0.014 * math.cos(2 * math.pi * t), 0)
            self.pennant.pose(t, amp=0.15)
            self._sail_set(1.0, 0.18)
            self.puff(t, -0.8, 0.35, 0.1)
            self.hide_haul()
        elif anim == "fish":
            f.location = (0, 0, 0.006 * s)
            f.rotation_euler = (0.03 + 0.012 * math.sin(2 * math.pi * t + 0.6), 0.008 * s, 0)
            self.pennant.pose(t, amp=0.25, droop=0.3)
            self._sail_set(0.5, 0.05)
            self.puff(t, -0.18, 0.5, 0.09, alpha=0.55)
            # The capstan turns a sixth of a turn a loop (it has six whelps).
            self.capstan.rotation_euler = (0, 0, 2 * math.pi / 6 * t)
            self.pose_haul(t)
        else:
            f.location = (0, 0, 0.007 * s)
            f.rotation_euler = (0.016 * math.sin(2 * math.pi * t + 1.0), 0.006 * s, 0)
            self.pennant.pose(t, amp=0.3, droop=0.3)
            self._sail_set(0.45, 0.04)
            self.puff(t, -0.2, 0.55, 0.09)
            self.hide_haul()


# Leave room for the drifter's line of floats, even broadside on
# the heading grid, as well as the smoke above the funnel.
UNIT_BOUNDS = {"fishing_boat": ((-1.38, -1.38, 0.0), (1.38, 1.38, 1.6))}

PORTRAIT_FRAMING = {"fishing_boat": ((0.05, -0.05, 0.5), 2.1)}

UNITS = {"fishing_boat": Drifter}
