"""The Modern era's fishing boat (about 1960 to today), one look for every
culture: see modern.py and render_all.py, "Eras". The fishing boat has one
tier, so it is drawn in its owner's era.

`Trawler` is a small steel stern trawler of our own design, about 1.7
tiles long:
- a beamy hull with a raked, flared bow and a wide transom, its topsides
  and bulwark painted in the team colour over a black boot-topping, a
  white rail along the bulwark;
- a white deckhouse forward with a wheelhouse on it, wrapped in dark
  windows, a mast on its roof with a turning radar and lights, and an
  exhaust stack behind it breathing a thin haze;
- a goalpost mast amidships carrying two outrigger booms, standing up in a
  V while the boat lies or steams and lowered out over each side while it
  fishes, with a trawl door hanging from each;
- an orange A-frame gantry over the stern ramp, and a net drum wound with
  green net before it; fish boxes, a hatch and a life raft.

It has the plain fishing boat's animations: `idle` (lying on the water,
the radar turning, the haze rising), `sail` (under way: a bow wave and a
wake, the haze streaming aft) and `fish`: the booms out, a warp from each
running aft into the water with foam where it enters, the net drum
turning, and the bag of the catch swinging from the gantry, dripping. The
radar turns half a turn a loop (its bar looks the same either way round)
and the drum a fifth (five ribs), so every loop joins up. No crew, like
the era's other ships.

Materials are named `modf_*` (`kit.paint` keeps one material per name).
"""

import math

import bpy
from mathutils import Vector

from industrial_engines import _IronHull, _froth, _haze
from industrial_fishing import _Boat
from kit import MeshBuilder, box, cylinder, empty, lumpy, paint, ring, sphere, tint
from models import BM, _fish, boat_mats, rod, stretch


def _mats():
    m = BM()
    bm = boat_mats(m)
    m.update(
        {
            "modf_boot": paint("modf_boot_top", (0.07, 0.07, 0.075), (0.04, 0.04, 0.045), scale=8, roughness=0.5),
            "modf_white": paint("modf_white", (0.9, 0.9, 0.88), (0.76, 0.76, 0.74), scale=6, roughness=0.5),
            "modf_deck": paint("modf_deck_green", (0.36, 0.44, 0.38), (0.24, 0.3, 0.26), scale=8, roughness=0.7),
            "modf_orange": paint("modf_gantry", (0.93, 0.46, 0.12), (0.72, 0.32, 0.08), scale=8, roughness=0.5),
            "modf_steel": paint("modf_steel", (0.5, 0.52, 0.54), (0.32, 0.33, 0.35), scale=8, roughness=0.45, metallic=0.5),
            "modf_dark": paint("modf_dark_steel", (0.16, 0.16, 0.17), (0.08, 0.08, 0.09), scale=8, roughness=0.5, metallic=0.4),
            "modf_window": paint("modf_window", (0.06, 0.08, 0.1), (0.03, 0.04, 0.05), scale=6, roughness=0.15, metallic=0.3),
            "modf_net": paint("modf_net_green", (0.2, 0.42, 0.3), (0.12, 0.28, 0.18), scale=26),
            "modf_net_orange": paint("modf_net_orange", (0.86, 0.42, 0.14), (0.62, 0.28, 0.08), scale=26),
            "modf_box": paint("modf_fish_box", (0.25, 0.48, 0.72), (0.16, 0.33, 0.52), scale=8, roughness=0.5),
            "modf_raft": paint("modf_raft", (0.92, 0.92, 0.9), (0.74, 0.74, 0.72), scale=6, roughness=0.5),
            "modf_red": paint("modf_light_red", (0.85, 0.12, 0.1), (0.6, 0.06, 0.05), scale=6, roughness=0.4),
            "modf_green": paint("modf_light_green", (0.12, 0.7, 0.25), (0.06, 0.5, 0.15), scale=6, roughness=0.4),
            "smoke": _haze("modf_exhaust", (0.5, 0.5, 0.5), (0.32, 0.32, 0.32)),
            "froth": _froth("modf_froth", (0.95, 0.97, 0.98)),
            "foam": bm["foam"],
        }
    )
    return m, bm


class _SteelHull(_IronHull):
    """`_IronHull` with a wide, square transom instead of a counter."""

    def half(self, u, s):
        a = 2 * u - 1
        if a >= 0:
            f = max(0.0, 1 - a**1.7) ** 0.75
        else:
            f = 0.72 + 0.28 * max(0.0, 1 - (-a) ** 2.4) ** 0.5
        return self.B / 2 * f * (1 - 0.04 * max(s, 0.0) ** 2) * (0.92 + 0.08 * max(s, 0.0))


class Trawler(_Boat):
    """A steel stern trawler: see the module's notes."""

    MAST = -0.02  # the goalpost mast carrying the booms
    BOOM = 0.72
    PIVOT_Z = 0.42
    STACK = (0.06, 0.0)

    def __init__(self):
        m, bm = _mats()
        hull = _SteelHull(1.7, 0.6, 0.22, ram=-0.07, counter=0.0, sheer=(0.02, 0.1), n=30)
        super().__init__("trawler", m, bm, hull)
        f = self.float
        team = m["team"]

        # The hull: boot-topping, team topsides, the deck, a team bulwark
        # with a white rail and white inside.
        mb = MeshBuilder("trawler_hull")
        mb.loft([hull.ring(s) for s in (-0.4, 0.0, 0.25, 0.5, 0.75, 1.0)], team, smooth=True, cap=False)
        hull.band(mb, m["modf_boot"], -0.2, 0.28, 0.0, 1.0, out=0.003)
        hull.band(mb, m["modf_white"], 0.9, 1.0, 0.03, 0.97, out=0.004)
        self.deck_rings(mb, m["modf_deck"])
        self.bulwark(mb, team, 0.055, cap=m["modf_white"], inner=m["modf_white"])
        # The transom, and the stern ramp cut into it.
        mb.finish(parent=f)
        zd = hull.deck(0.5)
        xs = hull.x(0.0, 1.0)
        zs = hull.deck(0.0)
        box((0.2, 0.24, 0.02), (xs + 0.1, 0, zs + 0.0), m["modf_dark"], rot=(0, 0.25, 0), parent=f)

        # The deckhouse forward and the wheelhouse on it.
        hx0, hx1 = 0.12, 0.5
        hw = 0.4
        box((hx1 - hx0, hw, 0.15), ((hx0 + hx1) / 2, 0, zd + 0.075), m["modf_white"], parent=f)
        for side in (1, -1):
            for x in (0.2, 0.32, 0.44):
                box((0.05, 0.006, 0.035), (x, side * (hw / 2 + 0.002), zd + 0.1), m["modf_window"], parent=f, bevel=False)
        box((0.012, 0.07, 0.11), (hx0 - 0.002, 0.1, zd + 0.06), m["modf_dark"], parent=f, bevel=False)  # door aft
        wx0, wx1, wz = 0.2, 0.47, zd + 0.15
        box((wx1 - wx0, 0.34, 0.13), ((wx0 + wx1) / 2, 0, wz + 0.065), m["modf_white"], parent=f)
        # Windows all round: a slanted band forward, bands down the sides.
        front = empty("front", (wx1 + 0.004, 0, wz + 0.085), parent=f)
        front.rotation_euler = (0, 0.25, 0)
        box((0.008, 0.32, 0.055), (0, 0, 0), m["modf_window"], parent=front, bevel=False)
        for y in (-0.1, 0.0, 0.1):
            box((0.012, 0.008, 0.058), (0.002, y + 0.05, 0), m["modf_white"], parent=front, bevel=False)
        for side in (1, -1):
            box((wx1 - wx0 - 0.04, 0.008, 0.05), ((wx0 + wx1) / 2 + 0.01, side * 0.171, wz + 0.088), m["modf_window"], parent=f, bevel=False)
        box((0.008, 0.26, 0.05), (wx0 - 0.002, 0, wz + 0.088), m["modf_window"], parent=f, bevel=False)
        box((wx1 - wx0 + 0.08, 0.4, 0.016), ((wx0 + wx1) / 2 + 0.02, 0, wz + 0.138), m["modf_white"], parent=f)
        # Rails round the roof; the mast with radar and lights.
        rz = wz + 0.146
        for side in (1, -1):
            stretch(rod(0.004, m["modf_white"], parent=f), (wx0 - 0.02, side * 0.19, rz + 0.04), (wx1 + 0.05, side * 0.19, rz + 0.04))
            for x in (wx0 - 0.02, (wx0 + wx1) / 2, wx1 + 0.05):
                stretch(rod(0.004, m["modf_white"], parent=f), (x, side * 0.19, rz), (x, side * 0.19, rz + 0.04))
        mx = 0.3
        cylinder(0.014, 0.3, (mx, 0, rz + 0.15), m["modf_white"], verts=8, radius_top=0.01, parent=f)
        box((0.02, 0.16, 0.012), (mx, 0, rz + 0.2), m["modf_white"], parent=f)
        for y, mat in ((0.075, m["modf_green"]), (-0.075, m["modf_red"])):
            sphere(0.012, (mx, y, rz + 0.215), mat, subdiv=1, parent=f)
        sphere(0.012, (mx, 0, rz + 0.31), m["modf_white"], subdiv=1, parent=f)
        cylinder(0.02, 0.03, (mx + 0.08, 0, rz + 0.015), m["modf_white"], verts=10, parent=f)
        self.radar = empty("radar", (mx + 0.08, 0, rz + 0.04), parent=f)
        box((0.03, 0.2, 0.018), (0, 0, 0.0), m["modf_dark"], parent=self.radar)
        # The exhaust stack behind the wheelhouse: white, black-topped.
        sx, sy = self.STACK
        stack = empty("stack", (sx, sy, zd + 0.15), parent=f)
        stack.rotation_euler = (0, -0.12, 0)
        box((0.08, 0.1, 0.26), (0, 0, 0.13), m["modf_white"], parent=stack)
        box((0.084, 0.104, 0.05), (0, 0, 0.255), m["modf_boot"], parent=stack)
        box((0.06, 0.06, 0.01), (0, 0, 0.28), m["window"], parent=stack, bevel=False)
        self.stack = stack

        # The goalpost mast and the outrigger booms, each with a trawl door.
        gx = self.MAST
        top = zd + 0.62
        for side in (1, -1):
            cylinder(0.02, top - zd, (gx, side * 0.17, (top + zd) / 2), m["modf_orange"], verts=10, parent=f)
        box((0.04, 0.38, 0.04), (gx, 0, top), m["modf_orange"], parent=f)
        cylinder(0.01, 0.22, (gx, 0, top + 0.11), m["modf_white"], verts=6, parent=f)
        sphere(0.012, (gx, 0, top + 0.225), m["modf_white"], subdiv=1, parent=f)
        self.booms = []
        for side in (1, -1):
            pivot = empty("boom", (gx, side * 0.2, zd + self.PIVOT_Z - 0.2), parent=f)
            cylinder(0.014, self.BOOM, (0, 0, self.BOOM / 2), m["modf_orange"], verts=8, radius_top=0.009, parent=pivot)
            box((0.03, 0.03, 0.03), (0, 0, self.BOOM), m["modf_dark"], parent=pivot)
            stay = rod(0.0035, m["modf_steel"], parent=f)
            door = empty("door", parent=f)
            box((0.1, 0.012, 0.07), (0, 0, -0.04), m["modf_dark"], parent=door)
            box((0.1, 0.016, 0.012), (0, 0, -0.005), m["modf_orange"], parent=door)
            hang = rod(0.003, m["modf_steel"], parent=f)
            warp = rod(0.004, m["modf_steel"], parent=self.root)
            self.booms.append((side, pivot, stay, door, hang, warp))
        self.foams = [ring(0.05, 0.008, (0, 0, 0), m["foam"], segments=16, parent=self.root) for _ in range(4)]

        # The stern: the net drum and the A-frame gantry over the ramp.
        dx = -0.45
        for side in (1, -1):
            box((0.1, 0.02, 0.16), (dx, side * 0.17, zd + 0.08), m["modf_orange"], parent=f)
        self.drum = empty("drum", (dx, 0, zd + 0.11), parent=f)
        cylinder(0.075, 0.32, (0, 0, 0), m["modf_net"], verts=20, rot=(math.pi / 2, 0, 0), parent=self.drum)
        for y in (-0.16, 0.16):
            cylinder(0.1, 0.012, (0, y, 0), m["modf_steel"], verts=20, rot=(math.pi / 2, 0, 0), parent=self.drum)
        for k in range(5):
            a = 2 * math.pi * k / 5
            box((0.016, 0.3, 0.016), (0.078 * math.cos(a), 0, 0.078 * math.sin(a)), m["modf_net_orange"], parent=self.drum, bevel=False)
        ax = xs + 0.08
        gz = zs + 0.48
        for side in (1, -1):
            stretch(rod(0.02, m["modf_orange"], parent=f), (ax + 0.06, side * 0.26, zs), (ax - 0.03, side * 0.17, gz))
        box((0.05, 0.4, 0.05), (ax - 0.03, 0, gz), m["modf_orange"], parent=f)
        sphere(0.025, (ax - 0.04, 0, gz - 0.04), m["modf_dark"], subdiv=1, parent=f)
        self.block = Vector((ax - 0.04, 0, gz - 0.06))
        # The catch: a bag of net full of fish, hanging from the gantry.
        self.bag = empty("bag", parent=f)
        blob = sphere(0.085, (0, 0, -0.08), m["modf_net"], scale=(1.0, 0.95, 1.25), subdiv=2, parent=self.bag)
        lumpy(blob, strength=0.03, size=0.05, seed=4)
        for k in range(6):
            a = 2 * math.pi * k / 6
            _fish(bm, (0.07 * math.cos(a), 0.07 * math.sin(a), -0.07 - 0.03 * (k % 2)), rot=a + 1.4, size=0.06, parent=self.bag, tilt=0.6)
        self.bag_line = rod(0.004, m["modf_steel"], parent=f)
        self.drips = [sphere(0.012, (0, 0, 0), m["foam"], subdiv=1, parent=f) for _ in range(3)]

        # Fish boxes, a hatch, a life raft canister and a buoy.
        for k, (x, y) in enumerate(((-0.22, 0.17), (-0.15, 0.17), (-0.22, -0.17))):
            box((0.06, 0.09, 0.04), (x, y, zd + 0.02 + 0.042 * (k == 1)), m["modf_box"], parent=f)
        box((0.14, 0.14, 0.025), (-0.2, 0, zd + 0.012), m["modf_dark"], parent=f)
        cylinder(0.035, 0.1, (0.05, -0.17, wz + 0.02), m["modf_raft"], verts=12, rot=(0, math.pi / 2, 0), parent=f)
        sphere(0.03, (0.62, 0.12, hull.deck_z(0.62) + 0.03), m["modf_net_orange"], subdiv=2, parent=f)
        ring(0.03, 0.009, (0.55, -0.14, hull.deck_z(0.55) + 0.01), m["rope"], segments=12, parent=f)

        self.make_smoke((sx - 0.035, sy, zd + 0.45), count=10, seed=23)
        self.pose("idle", 0.0)

    def _booms(self, angle, fishing):
        """Swing the booms out by `angle` from upright; their doors hang
        from their tips, and while fishing a warp runs aft into the water."""
        bpy.context.view_layer.update()
        for k, (side, pivot, stay, door, hang, warp) in enumerate(self.booms):
            pivot.rotation_euler = (-side * angle, 0, 0)
            bpy.context.view_layer.update()
            tip = pivot.matrix_local @ Vector((0, 0, self.BOOM))
            mast_top = Vector((self.MAST, side * 0.17, self.hull.deck(0.5) + 0.62))
            stretch(stay, mast_top, tip)
            # The door hangs under the tip, a little way down.
            drop = 0.12 if not fishing else 0.06
            door.location = tip - Vector((0, 0, drop))
            door.rotation_euler = (0, 0, 0)
            stretch(hang, tip, door.location)
            warp.hide_render = not fishing
            if fishing:
                world_tip = self.float.matrix_local @ (door.location + Vector((0, 0, -0.07)))
                entry = Vector((world_tip.x - 0.5, world_tip.y + side * 0.06, 0.0))
                stretch(warp, world_tip, entry)
                self.entries[k] = entry

    def pose(self, anim, t):
        s = math.sin(2 * math.pi * t)
        f = self.float
        fishing = anim == "fish"
        if anim == "sail":
            self.wake.pose(t)
        else:
            self.wake.clear()
        self.radar.rotation_euler = (0, 0, math.pi * t)
        self.entries = [None, None]
        if anim == "sail":
            f.location = (0, 0, 0.01 * s)
            f.rotation_euler = (0.006 * s, -0.016 * math.cos(2 * math.pi * t), 0)
            self.puff(t, -0.7, 0.25, 0.07, size=0.02, alpha=0.4)
        elif fishing:
            f.location = (0, 0, 0.006 * s)
            f.rotation_euler = (0.012 * math.sin(2 * math.pi * t + 0.6), -0.01, 0)
            self.puff(t, -0.25, 0.35, 0.06, size=0.02, alpha=0.35)
        else:
            f.location = (0, 0, 0.007 * s)
            f.rotation_euler = (0.016 * math.sin(2 * math.pi * t + 1.0), 0.006 * s, 0)
            self.puff(t, -0.12, 0.4, 0.06, size=0.02, alpha=0.35)
        self._booms(math.radians(72) if fishing else math.radians(14), fishing)
        # The drum hauls a fifth of a turn a loop while fishing.
        self.drum.rotation_euler = (0, -2 * math.pi / 5 * t if fishing else 0.0, 0)
        # The bag of the catch swings from the gantry while fishing.
        for o in [self.bag, self.bag_line] + list(self.bag.children_recursive) + self.drips:
            o.hide_render = not fishing
        for o in self.foams:
            o.hide_render = not fishing
        if fishing:
            swing = 0.18 * math.sin(2 * math.pi * t)
            hang = 0.22
            at = self.block + Vector((math.sin(swing) * hang * 0.6, 0.0, -math.cos(swing) * hang))
            self.bag.location = at
            self.bag.rotation_euler = (0, swing, 0)
            stretch(self.bag_line, self.block, at)
            for k, drop in enumerate(self.drips):
                q = (t * 2 + k / 3) % 1.0
                drop.location = at + Vector((0.02 * (k - 1), 0.02 * math.sin(k * 2.0), -0.2 - 0.25 * q * q))
                drop.hide_render = drop.location.z < 0.02
            for k, entry in enumerate(self.entries):
                for j in range(2):
                    rip = self.foams[2 * k + j]
                    q = (t + j * 0.5) % 1.0
                    rip.location = entry + Vector((-0.04 * q, 0, 0.0))
                    rip.scale = (1.0 + 1.2 * q, 0.7 + 0.8 * q, 0.3)


# The booms reach out over each side while it fishes, and the haze rises.
UNIT_BOUNDS = {"fishing_boat": ((-1.15, -1.15, 0.0), (1.15, 1.15, 1.5))}

PORTRAIT_FRAMING = {"fishing_boat": ((0.0, 0.0, 0.45), 2.0)}

UNITS = {"fishing_boat": Trawler}
