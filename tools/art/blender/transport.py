"""The transport: a broad, deep-bellied merchant sailing ship that carries
soldiers, horsemen and siege engines across the water and puts them ashore.
One look for every culture and era, and these animations:

- `idle`: riding at rest, bobbing and rolling a little, the sail brailed
  half up and hanging slack, the pennant and the stern flag drooping.
- `sail`: under sail, the sail full, heeling a little to leeward and
  pitching, a bow wave and a wake on the water, pennant and flag streaming.

It never fights. Those aboard are hidden while they are carried, so it has
no crew or passengers: only cargo in its open hold.

The look, told apart from the fishing boat (small and open) and the war
galley (long, low and dark, oars, ram and shields): a short, beamy hull of
pale oak, high-sided and round in the belly, with a flat transom stern
under a raised stern castle and a stern rudder; a stout mast with a crow's
nest and one big square sail; through-beams across an open hold heaped
with crates, barrels, sacks and a pair of cart wheels; a gangplank stowed
on the beams along the port side; a bowsprit and an anchor at the bow.

Team colour is the sail, the masthead pennant, the stern flag, the band
round the stern castle and the crow's nest, the wale along the hull and a
bale of cloth in the hold.

Built at the origin, bow toward +X, floating on the water line (Z = 0),
with a `root`, `face(direction)` and `pose(anim, t)` for render_all.py.
"""

import math

from mathutils import Matrix, Vector

from kit import MeshBuilder, box, cylinder, empty, lumpy, paint, ring, sphere, tint
from models import BM, Hull, Streamer, boat_mats, rod, sail_cloth, stretch, wake, water_cut
from siege import _wheel

# About two tiles long and nearly one across.
LENGTH = 2.0
BEAM = 0.94
SHEER = 0.3  # the gunwale above the water amidships
CASTLE_DECK = 0.58  # the stern castle's deck
CASTLE_RAIL = 0.1  # its bulwark above the deck
MAST_X = 0.14
MAST_TOP = 1.95
YARD_Z = 1.5
SAIL_W, SAIL_H = 1.32, 0.92
BRACE = math.radians(22)

# render_all.UNITS: bounds that hold it in every direction, with its wake.
BOUNDS = ((-1.4, -1.4, 0.0), (1.4, 1.4, 2.2))


class RoundHull(Hull):
    """A merchant's hull: fuller ends than the boats' (a blunt bow and a
    broad flat transom), nearly upright sides that bulge a little below the
    gunwale, and thin walls round a wide open hold."""

    def __init__(self, length, beam, sheer, rise, transom, rake, deck, floor, wall, flare, bulge, full=(3.2, 2.6), n=40):
        self.length, self.beam, self.wall, self.x0 = length, beam, wall, 0.0
        self.transom, self.bulge = transom, bulge
        self.stations = []
        for i in range(n + 1):
            u = -math.cos(math.pi * i / n)
            bow = u > 0
            a = abs(u)
            t = 0.0 if bow else transom
            fine = full[1] if bow else full[0]
            half = beam / 2 * (t + (1 - t) * math.sqrt(max(0.0, 1 - a**fine)))
            top = sheer + (rise[1] if bow else rise[0]) * a**2.2
            rk = rake[1] if bow else rake[0]
            bottom = 0.0 if a <= rk else top * (a - rk) / (1 - rk) * (1.0 if t == 0 else 0.55)
            dk = deck[1] if bow else deck[0]
            fl = max(floor, bottom + 0.02) if a < 1 - dk else top - 0.016
            self.stations.append((u * length / 2, half, half * flare, bottom, top, fl))

    def _y(self, st, s):
        _, half, wl, _, _, _ = st
        return wl + (half - wl) * math.cos(math.pi * s / 2) + self.bulge * half * math.sin(math.pi * s)

    def _out(self, st, s):
        return self._y(st, s), st[4] - (st[4] - st[3]) * s

    def _out_y(self, st, z):
        _, half, _, bottom, top, _ = st
        if top - bottom < 1e-6:
            return half
        return self._y(st, min(1.0, max(0.0, (top - z) / (top - bottom))))

    def _in(self, st, s):
        top, fl = st[4], st[5]
        z = top - (top - fl) * s
        return max(self._out_y(st, z) - self.wall, 0.0006), z

    def inner_half(self, x, z):
        st = min(self.stations, key=lambda s: abs(s[0] - x))
        return max(self._out_y(st, z) - self.wall, 0.0)


def _show(obj, shown):
    for o in [obj] + list(obj.children_recursive):
        o.hide_render = not shown


def _barrel(m, parent, at, r=0.055, h=0.15, lying=None):
    """A hooped barrel standing at `at`, or lying with its axis turned
    `lying` radians about Z from +X."""
    root = empty("barrel", at, parent=parent)
    if lying is not None:
        root.location = (at[0], at[1], at[2] + r)
        root.rotation_euler = (0.0, math.radians(90), lying)
        zb = -h / 2
    else:
        zb = 0.0
    wood = m["wood"]
    cylinder(r * 0.86, h / 2, (0, 0, zb + h / 4), wood, verts=14, radius_top=r, parent=root)
    cylinder(r, h / 2, (0, 0, zb + 3 * h / 4), wood, verts=14, radius_top=r * 0.86, parent=root)
    for zz in (0.14, 0.5, 0.86):
        ring(r * (0.9 if zz != 0.5 else 1.0) + 0.004, 0.007, (0, 0, zb + h * zz), m["iron"], parent=root, segments=16)
    cylinder(r * 0.8, 0.01, (0, 0, zb + h - 0.004), tint(wood, 1.2), verts=14, parent=root)
    return root


def _crate(m, parent, at, s=0.16, rot=0.0, mat=None):
    """A strapped crate standing at `at`."""
    root = empty("crate", at, parent=parent)
    root.rotation_euler = (0, 0, rot)
    box((s, s, s * 0.9), (0, 0, s * 0.45), mat or m["wood"], parent=root)
    t = 0.018
    for zz in (t / 2 + 0.002, s * 0.9 - t / 2 - 0.002):
        box((s + 0.01, s + 0.01, t), (0, 0, zz), m["timber"], parent=root)
    for dx in (-1, 1):
        for dy in (-1, 1):
            box((t, t, s * 0.9), (dx * (s / 2 - t / 2 + 0.005), dy * (s / 2 - t / 2 + 0.005), s * 0.45), m["timber"], parent=root)
    return root


def _sack(m, parent, at, r=0.07, rot=0.0, lying=False):
    root = empty("sack", at, parent=parent)
    root.rotation_euler = (0, 0, rot)
    if lying:
        body = sphere(r, (0, 0, r * 0.62), m["sack"], scale=(1.45, 0.95, 0.62), parent=root)
        lumpy(body, strength=r * 0.12, size=r * 0.8, seed=int(at[0] * 100) % 7)
        ring(r * 0.32, 0.01, (r * 1.38, 0, r * 0.62), m["rope"], rot=(0, math.radians(90), 0), parent=root, segments=10)
        sphere(r * 0.34, (r * 1.62, 0, r * 0.62), m["sack"], scale=(0.8, 0.9, 0.8), parent=root)
    else:
        sphere(r, (0, 0, r * 0.8), m["sack"], scale=(1.0, 0.8, 0.9), parent=root)
        sphere(r * 0.42, (0, 0, r * 1.55), m["sack"], scale=(0.8, 0.8, 0.9), parent=root)
        ring(r * 0.3, 0.01, (0, 0, r * 1.45), m["rope"], parent=root, segments=10)
    return root


def _coil(m, parent, at, r=0.06):
    for k in range(3):
        ring(r * (1 - 0.22 * k), 0.012, (at[0], at[1], at[2] + 0.011 + k * 0.016), m["rope"], parent=parent, segments=14)


def _bale(m, parent, at, size=(0.22, 0.17, 0.12), rot=0.0):
    """A bale of cloth in the team colour, corded both ways."""
    root = empty("bale", at, parent=parent)
    root.rotation_euler = (0, 0, rot)
    sx, sy, sz = size
    box(size, (0, 0, sz / 2), m["team"], parent=root)
    for dx in (-sx * 0.28, sx * 0.28):
        box((0.014, sy + 0.008, sz + 0.008), (dx, 0, sz / 2), m["rope"], parent=root, bevel=False)
    box((sx + 0.008, 0.014, sz + 0.008), (0, 0, sz / 2), m["rope"], parent=root, bevel=False)
    return root


class Transport:
    """The transport's rig: see the module's docstring."""

    def __init__(self):
        m = BM()
        bm = dict(boat_mats(m))
        bm["hull"] = [
            paint("cog_plank", (0.65, 0.43, 0.22), (0.45, 0.28, 0.13), scale=12),
            paint("cog_plank_b", (0.58, 0.38, 0.2), (0.4, 0.25, 0.11), scale=12),
            paint("cog_plank_c", (0.69, 0.47, 0.25), (0.49, 0.32, 0.15), scale=12),
        ]
        self.m, self.bm = m, bm
        self.root = empty("transport")
        f = self.float = empty("float", parent=self.root)
        hull = self.hull = RoundHull(
            LENGTH,
            BEAM,
            SHEER,
            rise=(0.13, 0.15),
            transom=0.52,
            rake=(0.96, 0.8),
            deck=(0.14, 0.2),
            floor=0.07,
            wall=0.032,
            flare=0.9,
            bulge=0.07,
        )
        body, foam = hull.build(m, bm, parent=f, strakes=5, rail=m["team"], ribs=(-0.3, -0.1, 0.1, 0.32, 0.52), name="cog")
        foam.parent = self.root
        water_cut(parent=self.root)
        self.wake = wake(hull, bm["foam"], parent=self.root, bow=0.62, stern=0.45, spread=0.2, width=0.07)
        self.xb, self.xs = hull.stations[-1][0], hull.stations[0][0]

        self._castle(m, bm, f)
        self._rudder(m, bm, f)
        self._beams_and_plank(m, bm, f)
        self._cargo(m, bm, f)
        self._bow(m, bm, f)
        self._rig(m, bm, f)

    # -- The stern castle ---------------------------------------------------

    def _castle(self, m, bm, f):
        """A raised deck over the stern, walled with the hull's planking up
        from the gunwale, a team band round it, a bulkhead with a door
        toward the hold, and a lantern and a flag at the back."""
        hull, xs = self.hull, self.xs
        xc = -0.44  # the castle's front
        self.xc = xc
        zd, zr = CASTLE_DECK, CASTLE_DECK + CASTLE_RAIL
        t = 0.026
        aft = [st for st in hull.stations if st[0] <= xc + 1e-6]
        # Close the loft exactly at the front.
        front = (xc, hull.half(xc), 0, 0, hull.top(xc), 0)
        aft = aft + [front]
        mb = MeshBuilder("castle")
        # A shade darker than the hull, so the castle reads as its own block.
        planks = [tint(p, 0.78) for p in bm["hull"]]
        team = m["team"]
        # Walls: strakes of planking from the gunwale up to the rail.
        rows = 4
        for sgn in (1, -1):
            for j in range(rows):

                def edge(st, j=j):
                    y = st[1]
                    z0 = st[4] - 0.004
                    za = z0 + (zr - z0) * j / rows
                    zb = z0 + (zr - z0) * (j + 1) / rows
                    lap = 0.004 * (rows - j)
                    return [(y + lap, za), (y + lap, zb + 0.004), (y - t, zb + 0.004), (y - t, za)]

                mb.loft([[(st[0], sgn * yy, z) for yy, z in edge(st)] for st in aft], planks[j % len(planks)])
            # A team band below the rail, and the timber cap rail.
            mb.loft([[(st[0], sgn * yy, z) for yy, z in ((st[1] + 0.012, zd - 0.075), (st[1] + 0.012, zd - 0.015), (st[1], zd - 0.015), (st[1], zd - 0.075))] for st in aft], team)
            mb.loft([[(st[0], sgn * yy, z) for yy, z in ((st[1] + 0.012, zr), (st[1] + 0.012, zr + 0.022), (st[1] - t - 0.01, zr + 0.022), (st[1] - t - 0.01, zr))] for st in aft], m["timber"])
        # The back: the transom carried up to the rail, with the same band.
        hs = hull.half(xs)
        z_tr = hull.top(xs)
        mb.box((xs + 0.003, 0, (z_tr + zr) / 2), (0.024, hs * 2 + 0.01, zr - z_tr), planks[2])
        mb.box((xs - 0.012, 0, zd - 0.045), (0.014, hs * 2 + 0.03, 0.06), team)
        mb.box((xs - 0.003, 0, zr + 0.011), (0.04, hs * 2 + 0.03, 0.022), m["timber"])
        for y in (-0.11, 0.11):  # stern windows
            mb.box((xs - 0.014, y, zd - 0.13), (0.012, 0.07, 0.075), m["window"])
            mb.box((xs - 0.018, y, zd - 0.086), (0.016, 0.09, 0.014), m["timber"])
        # The deck, following the hull's shape.
        dk = [st for st in aft if st[0] >= xs + 0.01]
        mb.loft([[(st[0], -(st[1] - t), zd - 0.022), (st[0], st[1] - t, zd - 0.022), (st[0], st[1] - t, zd), (st[0], -(st[1] - t), zd)] for st in dk], bm["deck"])
        for k in range(1, 5):  # seams between the deck planks
            yk = -0.34 + k * 0.136
            pts = [(st[0], yk, zd + 0.001) for st in dk if abs(yk) < st[1] - t - 0.01]
            if len(pts) > 1:
                mb.tube(pts, 0.003, tint(bm["deck"], 0.6), sides=4)
        # The bulkhead under the castle's front, from the hold's floor, with
        # a door and two small windows, and an open rail over it.
        z_fl = hull.floor(xc)
        pts = []
        for k in range(9):
            z = z_fl + (hull.top(xc) - z_fl) * k / 8
            pts.append((hull.inner_half(xc, z), z))
        pts.append((hull.half(xc) - t, zd))
        outline = pts + [(-y, z) for y, z in reversed(pts)]
        mb.loft([[(xc - 0.012, y, z) for y, z in outline], [(xc + 0.012, y, z) for y, z in outline]], bm["deck"])
        mb.box((xc + 0.016, 0, z_fl + 0.13), (0.012, 0.13, 0.26), m["door"])
        mb.box((xc + 0.02, 0, z_fl + 0.27), (0.014, 0.16, 0.025), m["timber"])
        for y in (-0.22, 0.22):
            mb.box((xc + 0.016, y, zd - 0.1), (0.012, 0.07, 0.07), m["window"])
        mb.box((xc + 0.01, 0, zd - 0.01), (0.05, (hull.half(xc) - t) * 2, 0.04), m["timber"])  # the deck's front beam
        y_rail = hull.half(xc) - t - 0.01
        for k in range(9):
            y = -y_rail + 2 * y_rail * k / 8
            mb.box((xc + 0.01, y, zd + CASTLE_RAIL / 2), (0.02, 0.02, CASTLE_RAIL), m["timber"])
        mb.box((xc + 0.01, 0, zr + 0.011), (0.034, y_rail * 2 + 0.02, 0.022), m["timber"])
        mb.finish(parent=f)

        # A lantern at the back of the castle, and a flagstaff beside it.
        x_l = xs + 0.05
        cylinder(0.012, 0.12, (x_l, -0.12, zr + 0.06), m["timber"], verts=6, parent=f)
        box((0.05, 0.05, 0.07), (x_l, -0.12, zr + 0.155), m["lit"], parent=f)
        for dx in (-1, 1):
            for dy in (-1, 1):
                box((0.008, 0.008, 0.075), (x_l + dx * 0.026, -0.12 + dy * 0.026, zr + 0.155), m["iron"], parent=f, bevel=False)
        cylinder(0.034, 0.03, (x_l, -0.12, zr + 0.205), m["iron"], verts=8, radius_top=0.006, parent=f)
        pole = 0.42
        cylinder(0.012, pole, (x_l, 0.1, zr + pole / 2), m["wood"], verts=6, parent=f)
        sphere(0.018, (x_l, 0.1, zr + pole + 0.01), m["gold"], subdiv=1, parent=f)
        self.flag = Streamer(m["team"], f, (x_l, 0.1, zr + pole - 0.01), length=0.28, height=0.15, segments=4)

    def _rudder(self, m, bm, f):
        """A stern rudder hung on the sternpost, its tiller over the castle's
        back rail."""
        hull, xs = self.hull, self.xs
        z_tr = hull.top(xs)
        zr = CASTLE_DECK + CASTLE_RAIL
        box((0.04, 0.05, z_tr + 0.08), (xs - 0.012, 0, (z_tr + 0.08) / 2 - 0.04), m["timber"], parent=f)  # sternpost
        mb = MeshBuilder("rudder")
        x0 = xs - 0.04
        prof = [(x0, -0.1), (x0 - 0.17, -0.1), (x0 - 0.15, 0.18), (x0 - 0.05, z_tr + 0.02), (x0, z_tr + 0.02)]
        mb.loft([[(x, -0.016, z) for x, z in prof], [(x, 0.016, z) for x, z in prof]], m["wood"])
        for z in (0.06, 0.2, z_tr - 0.06):  # iron straps round the stock
            mb.box((x0 - 0.04, 0, z), (0.09, 0.04, 0.02), m["iron"])
        mb.tube([(x0 - 0.02, 0, z_tr), (x0 - 0.02, 0, zr + 0.07)], 0.02, m["timber"], sides=6)
        mb.tube([(x0 - 0.02, 0, zr + 0.07), (xs + 0.36, 0, zr + 0.04)], 0.014, m["wood"], sides=6, radius_end=0.01)
        mb.finish(parent=f)

    # -- The hold -----------------------------------------------------------

    def _beams_and_plank(self, m, bm, f):
        """Beams across the hold, their ends through the planking, and the
        gangplank stowed on them along the port side."""
        hull = self.hull
        mb = MeshBuilder("beams")
        z = SHEER - 0.05
        for x in (-0.2, MAST_X, 0.56):
            y = hull.half(x) + 0.04
            mb.box((x, 0, z), (0.045, 2 * y, 0.045), m["timber"])
        # The gangplank: a long board with battens across it and rope
        # lashings round the beams.
        z += 0.0225 + 0.011
        y = 0.28
        x0, x1 = -0.38, 0.72
        fresh = tint(m["wood"], 1.28, warm=0.05)
        mb.box(((x0 + x1) / 2, y, z), (x1 - x0, 0.14, 0.022), fresh)
        for k in range(8):
            mb.box((x0 + 0.08 + k * (x1 - x0 - 0.16) / 7, y, z + 0.016), (0.022, 0.13, 0.012), m["timber"])
        for x in (-0.2, 0.56):
            mb.box((x + 0.035, y, z - 0.01), (0.014, 0.16, 0.05), m["rope"])
        mb.finish(parent=f)

    def _cargo(self, m, bm, f):
        """Crates, barrels, sacks, a bale of team cloth, two cart wheels and
        coils of rope, heaped in the hold so they show over the gunwale."""
        fl = self.hull.floor(0.0)
        # Aft, to starboard: a stack of crates; to port, barrels.
        _crate(m, f, (-0.32, -0.2, fl), s=0.18, rot=0.05)
        _crate(m, f, (-0.31, -0.19, fl + 0.162), s=0.15, rot=0.3, mat=tint(m["wood"], 0.85))
        _crate(m, f, (-0.33, 0.02, fl), s=0.15, rot=-0.1, mat=tint(m["wood"], 1.1))
        for k, y in enumerate((0.15, 0.27)):
            _barrel(m, f, (-0.33 + 0.02 * k, y, fl), r=0.055, h=0.14)
        # Amidships: the bale and sacks by the mast, a coil at its foot.
        _bale(m, f, (-0.04, -0.2, fl), rot=0.08)
        _bale(m, f, (-0.05, -0.2, fl + 0.12), size=(0.18, 0.15, 0.1), rot=-0.2)
        _sack(m, f, (-0.02, 0.04, fl), r=0.07, rot=0.4, lying=True)
        _sack(m, f, (0.0, 0.2, fl), r=0.068, rot=-0.3)
        _sack(m, f, (-0.09, 0.27, fl), r=0.062, rot=0.8, lying=True)
        _coil(m, f, (MAST_X + 0.1, 0.12, fl), r=0.055)
        # Forward: two cart wheels leaning on a crate, barrels lying across.
        _crate(m, f, (0.34, -0.18, fl), s=0.17, rot=-0.05)
        _crate(m, f, (0.35, -0.19, fl + 0.153), s=0.13, rot=0.35, mat=tint(m["wood"], 1.12))
        for k, (x, y) in enumerate(((0.33, -0.06), (0.37, 0.0))):
            hub = _wheel(m, f, (x, y, fl + 0.105), 0.11, 0.04, spokes=6)
            hub.rotation_euler = (math.radians(25 - 6 * k), 0, math.radians(4 * k))
        for k, y in enumerate((-0.17, -0.04, 0.09, 0.22)):
            _barrel(m, f, (0.57, y, fl), r=0.052, h=0.15, lying=0.0)
        _crate(m, f, (0.66, 0.1, fl + 0.104), s=0.12, rot=0.2, mat=tint(m["wood"], 0.9))

    # -- Bow ----------------------------------------------------------------

    def _bow(self, m, bm, f):
        """A bowsprit over the stem, an anchor at the cathead and a coil of
        cable on the foredeck."""
        hull, xb = self.hull, self.xb
        top_b = hull.top(xb)
        self.sprit_tip = Vector((xb + 0.3, 0, top_b + 0.2))
        mb = MeshBuilder("bowsprit")
        mb.tube([(xb - 0.3, 0, hull.top(xb - 0.3) + 0.02), (xb, 0, top_b + 0.06), tuple(self.sprit_tip)], 0.026, m["wood"], sides=8, radius_end=0.014)
        mb.finish(parent=f)
        _coil(m, f, (xb - 0.24, 0.06, hull.top(xb - 0.24) - 0.016), r=0.05)
        # The anchor hangs on the starboard bow.
        x = xb - 0.3
        y = -(hull.half(x) + 0.05)
        z = hull.top(x)
        box((0.08, 0.03, 0.03), (x, y + 0.03, z + 0.01), m["timber"], parent=f)
        anchor = empty("anchor", (x + 0.02, y, z - 0.02), parent=f)
        anchor.rotation_euler = (0, 0.12, 0)
        box((0.022, 0.022, 0.26), (0, 0, -0.13), m["iron"], parent=anchor)
        ring(0.026, 0.007, (0, 0, 0.0), m["iron"], rot=(0, math.radians(90), 0), parent=anchor, segments=10)
        box((0.18, 0.024, 0.024), (0, 0, -0.03), m["wood"], parent=anchor)
        amb = MeshBuilder("flukes")
        amb.tube([(-0.09, 0, -0.17), (-0.06, 0, -0.24), (0, 0, -0.26), (0.06, 0, -0.24), (0.09, 0, -0.17)], 0.012, m["iron"], sides=5)
        amb.finish(parent=anchor)

    # -- Mast and sail ------------------------------------------------------

    def _rig(self, m, bm, f):
        hull = self.hull
        mx = MAST_X
        z_step = hull.floor(mx)
        cylinder(0.046, MAST_TOP - z_step, (mx, 0, (MAST_TOP + z_step) / 2), m["wood"], verts=12, radius_top=0.026, parent=f)
        for z in (0.7, 1.05):
            ring(0.042, 0.008, (mx, 0, z), m["rope"], segments=10, parent=f)
        # The crow's nest, banded in the team colour.
        z_n = 1.64
        cylinder(0.09, 0.11, (mx, 0, z_n), m["wood"], verts=16, radius_top=0.1, parent=f)
        cylinder(0.103, 0.04, (mx, 0, z_n + 0.015), m["team"], verts=16, parent=f)
        cylinder(0.084, 0.01, (mx, 0, z_n + 0.052), m["window"], verts=16, parent=f)
        ring(0.1, 0.011, (mx, 0, z_n + 0.056), m["timber"], segments=18, parent=f)
        for a in range(4):  # brackets under it
            ang = a * math.pi / 2 + math.pi / 4
            box((0.07, 0.016, 0.016), (mx + 0.05 * math.cos(ang), 0.05 * math.sin(ang), z_n - 0.07), m["timber"], rot=(0, -0.6, ang), parent=f)
        cylinder(0.012, 0.16, (mx, 0, MAST_TOP + 0.08), m["timber"], verts=6, parent=f)
        sphere(0.018, (mx, 0, MAST_TOP + 0.16), m["gold"], subdiv=1, parent=f)
        self.pennant = Streamer(m["team"], f, (mx, 0, MAST_TOP + 0.12), length=0.48, height=0.12, segments=5)

        # Shrouds down to the channels on each side, a forestay to the
        # bowsprit and a stay aft to the castle.
        for side in (1, -1):
            xs_ = (mx + 0.02, mx - 0.12, mx - 0.26)
            for x in xs_:
                y = side * (hull.half(x) + 0.035)
                stretch(rod(0.0055, m["rope"], parent=f), (mx, side * 0.03, z_n - 0.06), (x, y, hull.top(x) + 0.005))
                sphere(0.016, (x, y, hull.top(x) + 0.02), m["timber"], subdiv=1, parent=f)
            box((0.42, 0.04, 0.02), ((xs_[0] + xs_[-1]) / 2, side * (hull.half(mx - 0.12) + 0.03), hull.top(mx - 0.12) - 0.02), m["timber"], parent=f)
        stretch(rod(0.006, m["rope"], parent=f), (mx, 0, z_n + 0.02), tuple(self.sprit_tip))
        stretch(rod(0.005, m["rope"], parent=f), (mx, 0, z_n - 0.04), (self.xc + 0.02, 0, CASTLE_DECK + CASTLE_RAIL + 0.02))

        # The yard, braced round, hung below the crow's nest; the sail
        # bellies toward +X.
        self.yard = empty("yard", (mx, 0, 0), parent=f)
        self.yard.rotation_euler = (0, 0, BRACE)
        mb = MeshBuilder("yard")
        mb.tube([(0.055, -SAIL_W / 2 - 0.08, YARD_Z + 0.04), (0.055, 0.0, YARD_Z), (0.055, SAIL_W / 2 + 0.08, YARD_Z + 0.04)], 0.024, m["wood"], radius_end=0.013)
        mb.finish(parent=self.yard)
        self.sail = sail_cloth(SAIL_W, SAIL_H, 0.36, m["team"], seams=m["rope"], parent=self.yard, loc=(0.08, 0, YARD_Z - 0.01), nu=12, nv=9, name="cog_sail")
        # Slings from the masthead to the yard.
        for s_ in (-1, 1):
            stretch(rod(0.005, m["rope"], parent=self.yard), (0.0, 0.0, z_n - 0.06), (0.055, s_ * 0.3, YARD_Z + 0.02))
        self.sheets = [(rod(0.005, m["rope"], parent=f), s_) for s_ in (-1, 1)]

    def _set_sheets(self, full, drop):
        """Sheets from the clews (the sail's foot, `drop` of its height
        below the yard) down to the rail aft."""
        for sheet, s_ in self.sheets:
            clew_x = 0.08 + 0.36 * full * 0.4
            clew = Matrix.Rotation(BRACE, 3, "Z") @ Vector((clew_x, s_ * SAIL_W / 2, 0)) + Vector((MAST_X, 0, YARD_Z - 0.01 - SAIL_H * drop))
            x_to = -0.34 if s_ < 0 else 0.62
            stretch(sheet, clew, (x_to, s_ * self.hull.half(x_to), self.hull.top(x_to)))

    def face(self, direction):
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def pose(self, anim, t):
        s = math.sin(2 * math.pi * t)
        f = self.float
        sailing = anim == "sail"
        _show(self.wake, sailing)
        if sailing:
            # Heeled a little to leeward, pitching over the swell.
            f.location = (0, 0, 0.01 * s)
            f.rotation_euler = (0.035 + 0.008 * s, -0.014 * math.cos(2 * math.pi * t), 0)
            self.sail.scale = (0.86 + 0.14 * (0.5 + 0.5 * math.sin(2 * math.pi * t)), 1, 1)
            self.pennant.pose(t, amp=0.15)
            self.flag.pose(t + 0.3, amp=0.18)
            self._set_sheets(1.0, 1.0)
        else:
            # Riding at rest: the sail brailed half up and hanging slack.
            f.location = (0, 0, 0.006 * s)
            f.rotation_euler = (0.016 * math.sin(2 * math.pi * t + 1.0), 0.006 * s, 0)
            self.sail.scale = (0.3 + 0.06 * s, 1, 0.58)
            self.pennant.pose(t, amp=0.3, droop=0.3)
            self.flag.pose(t + 0.3, amp=0.25, droop=0.35)
            self._set_sheets(0.3, 0.58)
