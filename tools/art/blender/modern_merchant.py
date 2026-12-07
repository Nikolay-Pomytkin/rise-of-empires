"""The Modern era's merchant (about 1940 to today), one look for every
culture: see merchant.py, and render_all.py, "Eras". `render_all` renders
`UNITS["merchant"]` as the sheet `merchant_modern` (the plain merchant's
animations, bounds, scale and bust) and `LOOKS["merchant_camp"]` as the
static sprite `merchant_camp_modern`. Every design here is generic: no real
make or brand.

`Trader`: the plain merchant's rig and motion (`merchant.Merchant`, through
`industrial_merchant._Laden`) dressed for the road today: a team baseball
cap, a short beard, a charcoal puffer vest over a grey hoodie, jeans and
white trainers. On his back a big external-frame rucksack: an aluminium
frame rising over his head, a pack bag in the team colour with a lid, a
front pocket and side pockets, a bottle in one, on a padded hip belt and
shoulder straps; a rolled foam mat strapped under it and two taped
cardboard boxes lashed on top with orange bungee cords; a steel mug swings
on a carabiner at its left. A trekking pole takes the staff's place in his
right hand, planted as the staff is (the hand on its grip); his left is on
a shoulder strap.

`camp`: a shipping container made into a shop, about a tile across, no
people: the container in the team colour, its long side opened with the
roller shutter raised over a counter and shelves of goods lit from inside,
a short awning over it, a team A-board before it; a solar panel, a
satellite dish and an antenna on its roof; a pallet of shrink-wrapped
boxes, a small generator with its cable, stacked crates and a table under
a team parasol about it.

Team colour: the cap, the pack bag and a band on the pole; at the camp the
container, the awning's valance, the A-board and the parasol.

Materials are named `modmerch_*` (`kit.paint` keeps one material per name).
"""

import math
import random

import bpy

import modern
from industrial_merchant import _Laden, sleeved_arms
from industrial_units import _dome
from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere, tint
from merchant import _bundle
from modern_citizen import _band
from models import BM, _root

# Materials ---------------------------------------------------------------------


def mats():
    """The trader's clothes and load, on top of the buildings' palette."""
    m = BM()
    m.update(
        {
            "denim": paint("modmerch_denim", (0.24, 0.32, 0.47), (0.14, 0.2, 0.31), scale=22),
            "seam": paint("modmerch_denim_seam", (0.62, 0.48, 0.26), (0.46, 0.34, 0.16), scale=10),
            "hoodie": paint("modmerch_hoodie", (0.55, 0.55, 0.56), (0.42, 0.42, 0.43), scale=16),
            "rib": paint("modmerch_hoodie_rib", (0.46, 0.46, 0.47), (0.36, 0.36, 0.37), scale=30),
            "vest": paint("modmerch_puffer", (0.14, 0.17, 0.23), (0.08, 0.1, 0.14), scale=6, roughness=0.42),
            "white": paint("modmerch_trainer", (0.92, 0.92, 0.9), (0.8, 0.8, 0.78), scale=8, roughness=0.55),
            "sole": paint("modmerch_sole", (0.66, 0.65, 0.62), (0.52, 0.51, 0.48), scale=8, roughness=0.7),
            "stripe": paint("modmerch_trainer_stripe", (0.14, 0.15, 0.18), (0.08, 0.08, 0.1), scale=6),
            "sock": paint("modmerch_sock", (0.2, 0.2, 0.21), (0.12, 0.12, 0.13), scale=12),
            "beard": paint("modmerch_beard", (0.24, 0.16, 0.1), (0.14, 0.09, 0.06), scale=16),
            "black": paint("modmerch_black", (0.07, 0.07, 0.08), (0.035, 0.035, 0.04), scale=8, roughness=0.6),
            "alu": paint("modmerch_aluminium", (0.76, 0.78, 0.8), (0.56, 0.58, 0.6), scale=6, roughness=0.3, metallic=0.8),
            "nylon": paint("modmerch_nylon", (0, 0, 0), team=True, roughness=0.5),
            "cardboard": paint("modmerch_cardboard", (0.68, 0.52, 0.33), (0.52, 0.38, 0.22), scale=10),
            "tape": paint("modmerch_tape", (0.8, 0.68, 0.46), (0.66, 0.54, 0.34), scale=8, roughness=0.22),
            "label": paint("modmerch_label", (0.95, 0.95, 0.93), (0.85, 0.85, 0.83), scale=6),
            "foam": paint("modmerch_foam_mat", (0.2, 0.46, 0.54), (0.12, 0.32, 0.38), scale=20),
            "bungee": paint("modmerch_bungee", (0.9, 0.38, 0.1), (0.7, 0.24, 0.05), scale=14),
            "steel": paint("modmerch_steel", (0.62, 0.63, 0.65), (0.44, 0.45, 0.47), roughness=0.32, metallic=0.75),
            "bottle": paint("modmerch_bottle", (0.86, 0.54, 0.12), (0.66, 0.38, 0.06), scale=6, roughness=0.35),
            "tip": paint("modmerch_carbide", (0.2, 0.2, 0.22), (0.1, 0.1, 0.11), roughness=0.4, metallic=0.6),
        }
    )
    m["coat"] = m["hoodie"]
    return m


# The trader --------------------------------------------------------------------


def pack(m, parent, loc=(0, 0, 0), tilt=-0.08):
    """The trader's rucksack (see the module's docstring): an aluminium
    frame, the team bag on it, the foam mat strapped under it and the boxes
    on top, a mug (returned, to swing) on the left. Built against the
    frame's back at x = 0, the load toward -X, its foot at z = 0, leaning
    back by `tilt`. Returns (pack empty, mug)."""
    p = empty("pack", loc, parent=parent)
    p.rotation_euler = (0, tilt, 0)
    alu, black, team = m["alu"], m["black"], m["nylon"]
    # The frame: two bent uprights, a hoop over the top, cross-bars and the
    # mesh band that rests on his back.
    tubes = MeshBuilder("frame")
    for y in (-0.15, 0.15):
        tubes.tube([(-0.02, y, 0.0), (0.006, y, 0.2), (0.012, y, 0.5), (0.0, y * 0.98, 0.85), (-0.03, y * 0.94, 1.0)], 0.011, alu, sides=8)
    tubes.tube([(-0.03, -0.141, 1.0), (-0.034, -0.1, 1.04), (-0.036, 0.0, 1.052), (-0.034, 0.1, 1.04), (-0.03, 0.141, 1.0)], 0.011, alu, sides=8)
    for z in (0.12, 0.5, 0.82):
        tubes.tube([(0.01, -0.15, z), (0.01, 0.15, z)], 0.009, alu, sides=6)
    tubes.finish(parent=p)
    box((0.016, 0.28, 0.2), (0.022, 0, 0.6), black, parent=p)  # the back band
    # The bag in the team colour: the main body, a lid, a front pocket and
    # side pockets, its zips and compression straps black.
    x0, x1, y0, y1, z0, z1 = -0.27, -0.015, -0.18, 0.18, 0.17, 0.63
    _bundle((x1 - x0, y1 - y0, z1 - z0), ((x0 + x1) / 2, 0, (z0 + z1) / 2), team, parent=p, soft=0.05)
    _bundle((0.3, 0.37, 0.08), (-0.14, 0, z1 + 0.025), team, parent=p, soft=0.03)  # the lid
    _bundle((0.06, 0.25, 0.24), (x0 - 0.02, 0, 0.34), team, parent=p, soft=0.025)  # front pocket
    for s in (-1, 1):
        _bundle((0.14, 0.05, 0.2), (-0.15, s * (y1 + 0.012), 0.3), team, parent=p, soft=0.02)
        box((0.012, 0.02, z1 - z0 - 0.05), (x0 - 0.002, s * 0.15, (z0 + z1) / 2), black, parent=p, bevel=False)  # compression straps
        box((0.16, 0.012, 0.018), (-0.15, s * (y1 + 0.004), 0.5), black, parent=p, bevel=False)
        box((0.014, 0.02, 0.1), (x0 - 0.008, s * 0.1, z1 - 0.01), black, parent=p, bevel=False)  # the lid's straps
        box((0.012, 0.03, 0.022), (x0 - 0.012, s * 0.1, z1 - 0.07), black, parent=p)  # their buckles
    box((0.006, 0.2, 0.008), (x0 - 0.051, 0, 0.44), black, parent=p, bevel=False)  # front pocket zip
    box((0.006, 0.07, 0.035), (x0 - 0.051, 0, 0.36), m["label"], parent=p, bevel=False)  # a reflective patch
    # A bottle in the right side pocket.
    cylinder(0.026, 0.17, (-0.15, -(y1 + 0.012), 0.42), m["bottle"], verts=12, parent=p)
    cylinder(0.014, 0.03, (-0.15, -(y1 + 0.012), 0.52), black, verts=10, parent=p)
    # The foam mat rolled across under the bag, on two straps.
    roll = empty("mat_roll", (-0.13, 0, 0.1), parent=p)
    roll.rotation_euler = (math.pi / 2, 0, 0)
    cylinder(0.066, 0.36, (0, 0, 0), m["foam"], verts=20, parent=roll)
    for k in range(-3, 4):
        ring(0.066, 0.005, (0, 0, k * 0.05), tint(m["foam"], 0.8), parent=roll, segments=20)
    for z in (-0.11, 0.11):
        ring(0.069, 0.008, (0, 0, z), black, parent=roll, segments=20)
    # Two taped boxes lashed on top, under orange bungee cords.
    tops = []
    for (bx, by, bz, w, d, h, rot) in ((-0.15, -0.01, z1 + 0.065, 0.27, 0.31, 0.18, 0.04), (-0.155, 0.01, z1 + 0.245, 0.2, 0.23, 0.13, -0.09)):
        b = _root(0, 0, 0, 0)
        b.parent = p
        b.location = (bx, by, bz)
        b.rotation_euler = (0, 0, rot)
        box((w, d, h), (0, 0, h / 2), m["cardboard"], parent=b)
        box((0.034, d + 0.004, 0.004), (0, 0, h + 0.001), m["tape"], parent=b, bevel=False)  # along the top
        for s in (-1, 1):
            box((0.034, 0.004, h * 0.5), (0, s * (d / 2 + 0.001), h * 0.75), m["tape"], parent=b, bevel=False)  # down the ends
        box((0.004, 0.06, 0.045), (-w / 2 - 0.001, -d * 0.2, h * 0.55), m["label"], parent=b, bevel=False)  # a label
        tops.append((bx, by, bz, w, d, h))
    cords = MeshBuilder("bungees")
    (ax, _, az, aw, _, ah), (bx, _, bz, bw, _, bh) = tops
    for y in (-0.07, 0.07):
        cords.tube(
            [
                (-0.03, y, 0.86),
                (-0.03, y, bz + bh + 0.01),
                (bx - bw / 2 - 0.004, y, bz + bh + 0.008),
                (bx - bw / 2 - 0.008, y, bz + 0.01),
                (ax - aw / 2 - 0.008, y, az + ah - 0.005),
                (ax - aw / 2 - 0.01, y, z1 - 0.02),
            ],
            0.0065,
            m["bungee"],
            sides=6,
        )
        sphere(0.009, (ax - aw / 2 - 0.012, y, z1 - 0.025), black, subdiv=1, parent=p)  # its hook
    cords.finish(parent=p)
    # A steel mug on a carabiner at the left.
    hook = empty("mug", (-0.07, y1 + 0.05, 0.6), parent=p)
    ring(0.014, 0.0035, (0, 0, -0.012), m["alu"], rot=(math.pi / 2, 0, 0), parent=hook, segments=12)
    cylinder(0.027, 0.05, (0, 0, -0.06), m["steel"], verts=14, parent=hook)
    ring(0.016, 0.004, (0, 0.03, -0.055), m["steel"], rot=(0, math.pi / 2, 0), parent=hook, segments=12)  # its handle
    box((0.01, 0.03, 0.01), (-0.07, y1 + 0.03, 0.6), black, parent=p, bevel=False)
    return p, hook


def _pole(m, parent):
    """A trekking pole built along +Z from its tip: a carbide tip, a small
    basket, an aluminium lower section, a team upper one, a foam grip and
    a wrist strap."""
    cylinder(0.006, 0.04, (0, 0, 0.02), m["tip"], verts=8, radius_top=0.008, parent=parent)
    cylinder(0.024, 0.008, (0, 0, 0.065), m["black"], verts=12, radius_top=0.016, parent=parent)  # basket
    cylinder(0.0075, 0.44, (0, 0, 0.26), m["alu"], verts=8, parent=parent)
    ring(0.0105, 0.0035, (0, 0, 0.47), m["black"], parent=parent, segments=10)  # the lock
    cylinder(0.0095, 0.26, (0, 0, 0.6), m["team"], verts=8, parent=parent)
    cylinder(0.016, 0.15, (0, 0, 0.8), m["black"], verts=10, radius_top=0.017, parent=parent)  # grip
    sphere(0.018, (0, 0, 0.88), m["black"], scale=(1.0, 1.0, 0.7), parent=parent)
    strap = MeshBuilder("pole_strap")
    strap.tube([(0, 0.012, 0.87), (0.02, 0.03, 0.83), (0.035, 0.03, 0.77), (0.02, 0.015, 0.75)], 0.005, m["black"], sides=4)
    strap.finish(parent=parent)


class Trader(_Laden):
    """The Modern merchant (see the module's docstring)."""

    # The hand round the grip.
    GRIP = (0.0, 0.0, 0.8)

    def _mats(self):
        return mats()

    def _pack(self, m, parent, loc):
        return pack(m, parent, loc)

    def _stick(self, m, parent):
        _pole(m, parent)

    def _straps(self, m):
        # Padded shoulder straps down the front of the vest, a sternum
        # strap, webbing back under the arms, and a padded hip belt.
        b, black = self.body, m["black"]
        for side in (-1, 1):
            y = 0.074 * side
            pts = [(-0.2, y, 1.1), (-0.1, y, 1.13), (0.0, y, 1.135), (0.1, y, 1.1), (0.15, y, 1.01), (0.158, y, 0.9), (0.152, y * 1.15, 0.83)]
            _band("pack_strap", pts, [(px, 0, max(0.0, pz - 0.98)) for px, _, pz in pts], 0.046, 0.014, black, b)
            web = MeshBuilder("webbing")
            web.tube([(0.15, 0.085 * side, 0.83), (0.06, 0.15 * side, 0.8), (-0.1, 0.15 * side, 0.74), (-0.19, 0.13 * side, 0.66)], 0.008, black, sides=5)
            web.finish(parent=b)
        box((0.012, 0.15, 0.018), (0.162, 0, 0.99), black, parent=b, bevel=False)  # sternum strap
        box((0.016, 0.03, 0.026), (0.166, 0, 0.99), m["nylon"], parent=b)  # its buckle
        cylinder(0.152, 0.05, (0, 0, 0.775), black, verts=28, parent=b)  # hip belt
        for s in (-1, 1):
            pad = sphere(0.07, (-0.03, s * 0.13, 0.775), black, scale=(1.3, 0.45, 0.55), parent=b)
            pad.rotation_euler = (0, 0, -0.5 * s)
        box((0.02, 0.05, 0.034), (0.153, 0, 0.775), m["nylon"], parent=b)  # buckle

    # Clothes ----------------------------------------------------------------

    def _torso(self, m):
        m = self.m
        b, grey, vest = self.body, m["hoodie"], m["vest"]
        # Jeans round the seat, a belt.
        cylinder(0.128, 0.18, (0, 0, 0.73), m["denim"], verts=20, radius_top=0.122, parent=b)
        sphere(0.127, (0, 0, 0.665), m["denim"], scale=(0.96, 1.0, 0.5), parent=b)
        # The hoodie: its body, the shoulders past the vest, a ribbed hem,
        # the hood down behind the neck and its cords.
        cylinder(0.121, 0.34, (0, 0, 0.91), grey, verts=20, radius_top=0.113, parent=b)
        sphere(0.118, (0, 0, 1.055), grey, scale=(0.82, 1.42, 0.42), parent=b)
        ring(0.124, 0.014, (0, 0, 0.75), m["rib"], parent=b, segments=24)
        sphere(0.062, (-0.07, 0, 1.13), grey, scale=(0.8, 1.35, 0.55), parent=b)
        for s in (-1, 1):
            cylinder(0.0035, 0.07, (0.112, 0.022 * s, 1.07), m["white"], verts=5, parent=b)
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        # The puffer vest: quilted rolls round the body, sleeveless shoulders
        # narrower than the hoodie's, a stand-up collar and a zip.
        cylinder(0.128, 0.3, (0, 0, 0.93), vest, verts=24, radius_top=0.118, parent=b)
        for k in range(5):
            z = 0.8 + k * 0.058
            r = 0.121 - (z - 0.78) * 0.027
            ring(r + 0.006, 0.025, (0, 0, z), vest, parent=b, segments=28)
        sphere(0.124, (0, 0, 1.058), vest, scale=(0.86, 1.27, 0.44), parent=b)
        collar = cylinder(0.054, 0.05, (-0.004, 0, 1.12), vest, verts=18, radius_top=0.056, parent=b)
        collar.scale = (1.0, 1.12, 1.0)
        box((0.006, 0.008, 0.33), (0.153, 0, 0.94), m["black"], rot=(0, -0.05, 0), parent=b, bevel=False)  # zip

    def _hat(self, m):
        m = self.m
        b, h, team = self.body, self.HEAD, m["team"]
        # A short beard and moustache.
        sphere(0.052, (0.032, 0, h - 0.068), m["beard"], scale=(1.02, 1.22, 0.78), parent=b)
        sphere(0.017, (0.08, 0, h - 0.032), m["beard"], scale=(0.6, 1.9, 0.5), parent=b)
        # The baseball cap: a domed crown with a button, a curved peak and a
        # small white badge on the front.
        cx, z0 = -0.01, h + 0.03
        _dome("cap_crown", team, b, cx, z0, 0.1, 0.09, stretch=1.07, power=2.0)
        sphere(0.009, (cx, 0, z0 + 0.09), team, subdiv=1, parent=b)
        peak = MeshBuilder("cap_peak")
        loops = []
        for k, (x, half, drop) in enumerate(((0.082, 0.085, 0.0), (0.118, 0.08, 0.008), (0.15, 0.066, 0.015), (0.168, 0.042, 0.02))):
            loop = []
            for j in range(7):
                u = -1 + 2 * j / 6
                zz = z0 + 0.008 - drop - 0.016 * u * u
                loop.append((x - 0.012 * u * u * k, u * half, zz))
            loops.append(loop + [(px, py, pz + 0.008) for px, py, pz in reversed(loop)])
        peak.loft(loops, team, smooth=True)
        peak.finish(parent=b)
        box((0.004, 0.036, 0.022), (0.1, 0, z0 + 0.045), m["label"], rot=(0, -0.55, 0), parent=b, bevel=False)

    def _arms(self, m):
        sleeved_arms(self, self.m["hoodie"], m["skin"], self.m["rib"])

    def _legs(self, m):
        # Jeans over white trainers.
        d = self.m
        self.legs, self.knees = [], []
        for side in (-1, 1):
            p = empty(f"hip{side}", (0, 0.062 * side, self.HIP_Z), parent=self.root)
            k = empty(f"knee{side}", (0, 0, -self.KNEE), parent=p)
            cylinder(0.05, 0.31, (0, 0, -0.155), d["denim"], verts=12, radius_top=0.057, parent=p)  # thigh
            box((0.006, 0.006, 0.28), (0.0, 0.052 * side, -0.16), d["seam"], parent=p, bevel=False)  # outside seam
            sphere(0.048, (0, 0, 0), d["denim"], parent=k)  # knee
            cylinder(0.043, 0.27, (0, 0, -0.135), d["denim"], verts=12, radius_top=0.047, parent=k)
            cylinder(0.046, 0.026, (0, 0, -0.272), d["denim"], verts=12, radius_top=0.044, parent=k)  # the hem
            cylinder(0.034, 0.03, (0, 0, -0.295), d["sock"], verts=10, parent=k)
            box((0.13, 0.064, 0.046), (0.03, 0, -0.318), d["white"], parent=k)
            sphere(0.032, (0.087, 0, -0.322), d["white"], scale=(1.12, 1.0, 0.72), parent=k)  # toe
            for s in (-1, 1):
                box((0.07, 0.004, 0.012), (0.03, s * 0.033, -0.318), d["stripe"], rot=(0, 0.45, 0), parent=k, bevel=False)
            box((0.158, 0.07, 0.022), (0.036, 0, -0.339), d["sole"], parent=k)
            self.legs.append(p)
            self.knees.append(k)


# The camp ----------------------------------------------------------------------

# The container: x from its open side (facing -X) to its back, y from its
# door end (facing -Y) to the other, its height; the opening in its side.
CX0, CX1, CY0, CY1, CH = -0.06, 0.4, -0.48, 0.48, 0.52
OY0, OY1, OZ0, OZ1 = -0.31, 0.31, 0.05, 0.45
FLOOR = 0.05  # the floor's top, on its beams

# Goods on the shelves: name and colour.
GOODS = (
    ("modmerch_goods_red", (0.7, 0.16, 0.12)),
    ("modmerch_goods_blue", (0.16, 0.32, 0.62)),
    ("modmerch_goods_yellow", (0.92, 0.74, 0.18)),
    ("modmerch_goods_green", (0.22, 0.52, 0.3)),
    ("modmerch_goods_white", (0.9, 0.9, 0.88)),
    ("modmerch_goods_orange", (0.92, 0.48, 0.14)),
    ("modmerch_goods_purple", (0.42, 0.24, 0.52)),
    ("modmerch_goods_black", (0.12, 0.12, 0.13)),
)


def _camp_mats():
    m = modern.mats()
    m.update({k: v for k, v in mats().items() if k not in m})
    m.update(
        {
            "liner": paint("modmerch_liner", (0.86, 0.86, 0.84), (0.74, 0.74, 0.72), scale=5),
            "corner": paint("modmerch_corner_casting", (0.3, 0.3, 0.31), (0.2, 0.2, 0.21), scale=6, roughness=0.5, metallic=0.4),
            "strip": bpy.data.materials.get("modmerch_strip_light") or _glow("modmerch_strip_light", (1.0, 0.95, 0.84), 2.5),
            "awning": paint("modmerch_awning", (0.84, 0.84, 0.82), (0.7, 0.7, 0.68), scale=10, roughness=0.7),
            "solar": paint("modmerch_solar", (0.1, 0.14, 0.26), (0.05, 0.07, 0.15), scale=4, roughness=0.15, metallic=0.4),
            "dish": paint("modmerch_dish", (0.9, 0.9, 0.88), (0.78, 0.78, 0.76), scale=4, roughness=0.45),
            "gen_yellow": paint("modmerch_generator", (0.9, 0.66, 0.1), (0.72, 0.48, 0.05), scale=5, roughness=0.4),
            "crate_blue": paint("modmerch_crate_blue", (0.14, 0.34, 0.6), (0.08, 0.22, 0.42), scale=5, roughness=0.5),
            "wrap": _film("modmerch_shrink_wrap"),
            "pallet": paint("modmerch_pallet", (0.66, 0.52, 0.34), (0.5, 0.38, 0.22), scale=12),
            "sleeper": paint("modmerch_sleeper", (0.34, 0.26, 0.18), (0.22, 0.16, 0.1), scale=10),
            "chalk": paint("modmerch_chalkboard", (0.12, 0.14, 0.13), (0.07, 0.08, 0.08), scale=6),
            "cable": paint("modmerch_cable", (0.08, 0.08, 0.09), (0.04, 0.04, 0.05), roughness=0.5),
        }
    )
    for name, colour in GOODS:
        m[name] = paint(name, colour, tuple(c * 0.7 for c in colour), scale=6, roughness=0.45)
    return m


def _glow(name, colour, strength):
    from industrial_units import _emission

    return _emission(name, colour, strength)


def _film(name):
    """Shrink wrap: clear, glossy film that shows the boxes through it."""
    mat = bpy.data.materials.get(name)
    if mat is not None:
        return mat
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (0.9, 0.92, 0.94, 1.0)
    bsdf.inputs["Roughness"].default_value = 0.12
    bsdf.inputs["Alpha"].default_value = 0.16
    if hasattr(mat, "surface_render_method"):
        mat.surface_render_method = "DITHERED"
    if hasattr(mat, "use_transparent_shadow"):
        mat.use_transparent_shadow = True
    mat["team"] = 0
    return mat


def _ribs_along_y(mb, mat, x, y0, y1, z0, z1, out, pitch=0.036):
    """Vertical corrugations on a face at x = `x` (out toward -X)."""
    n = max(1, int((y1 - y0) / pitch))
    for k in range(n):
        y = y0 + (y1 - y0) * (k + 0.5) / n
        mb.box((x + out, y, (z0 + z1) / 2), (0.01, 0.016, z1 - z0), mat)


def _ribs_along_x(mb, mat, y, x0, x1, z0, z1, out, pitch=0.036):
    """Vertical corrugations on a face at y = `y` (out toward -Y)."""
    n = max(1, int((x1 - x0) / pitch))
    for k in range(n):
        x = x0 + (x1 - x0) * (k + 0.5) / n
        mb.box((x, y + out, (z0 + z1) / 2), (0.016, 0.01, z1 - z0), mat)


def _container(m):
    """The container in the team colour, its open side toward -X: walls,
    corrugations, the roof, the corner castings, the doors at -Y, the
    roller shutter rolled up over the opening."""
    team = m["team"]
    mb = MeshBuilder("container")
    t = 0.022
    # The floor, the roof, the back, the far end.
    mb.box(((CX0 + CX1) / 2, (CY0 + CY1) / 2, FLOOR - 0.012), (CX1 - CX0, CY1 - CY0, 0.024), team)
    mb.box(((CX0 + CX1) / 2, (CY0 + CY1) / 2, CH - t / 2), (CX1 - CX0, CY1 - CY0, t), team)
    mb.box((CX1 - t / 2, (CY0 + CY1) / 2, (FLOOR + CH) / 2), (t, CY1 - CY0, CH - FLOOR), team)
    mb.box(((CX0 + CX1) / 2, CY1 - t / 2, (FLOOR + CH) / 2), (CX1 - CX0, t, CH - FLOOR), team)
    # The open side: corrugated panels either side of the opening, a
    # header over it and a sill under it.
    for y0, y1 in ((CY0, OY0), (OY1, CY1)):
        mb.box((CX0 + t / 2, (y0 + y1) / 2, (FLOOR + CH) / 2), (t, y1 - y0, CH - FLOOR), team)
        _ribs_along_y(mb, team, CX0, y0 + 0.03, y1 - 0.03, FLOOR + 0.03, CH - 0.035, -0.004)
    mb.box((CX0 + t / 2, 0, (OZ1 + CH) / 2), (t, OY1 - OY0, CH - OZ1), team)
    # The roof's dents, across it.
    for k in range(int((CY1 - CY0) / 0.07)):
        y = CY0 + 0.05 + k * 0.07
        mb.box(((CX0 + CX1) / 2, y, CH + 0.003), (CX1 - CX0 - 0.06, 0.03, 0.006), team)
    # The door end: two leaves, their corrugations, four locking bars with
    # their handles, the hinges.
    mb.box(((CX0 + CX1) / 2, CY0 + t / 2, (FLOOR + CH) / 2), (CX1 - CX0, t, CH - FLOOR), team)
    _ribs_along_x(mb, team, CY0, CX0 + 0.03, CX1 - 0.03, FLOOR + 0.06, CH - 0.05, -0.004, pitch=0.05)
    mb.box(((CX0 + CX1) / 2, CY0 - 0.006, (FLOOR + CH) / 2), (0.006, 0.006, CH - FLOOR - 0.04), m["corner"])  # where they meet
    for k in range(4):
        x = CX0 + 0.06 + k * (CX1 - CX0 - 0.12) / 3
        mb.box((x, CY0 - 0.012, (FLOOR + CH) / 2), (0.008, 0.008, CH - FLOOR - 0.02), m["steel"])
        mb.box((x + 0.02, CY0 - 0.016, (FLOOR + CH) / 2 - 0.05), (0.04, 0.008, 0.01), m["steel"])
    # The frame: corner posts, the rails, and the castings at the corners.
    for x in (CX0, CX1):
        for y in (CY0, CY1):
            mb.box((x + (0.014 if x == CX0 else -0.014), y + (0.014 if y == CY0 else -0.014), (CH + FLOOR - 0.03) / 2), (0.03, 0.03, CH - FLOOR + 0.03), team)
            for z in (FLOOR - 0.012, CH - 0.013):
                mb.box((x + (0.016 if x == CX0 else -0.016), y + (0.016 if y == CY0 else -0.016), z), (0.036, 0.036, 0.028), m["corner"])
    for z in (FLOOR - 0.01, CH - 0.012):
        mb.box((CX0 + 0.012, (CY0 + CY1) / 2, z), (0.026, CY1 - CY0, 0.026), team)
        mb.box(((CX0 + CX1) / 2, CY0 + 0.012, z), (CX1 - CX0, 0.026, 0.026), team)
    # The roller shutter rolled up in its box over the opening, its guides
    # down the sides.
    mb.box((CX0 - 0.012, 0, OZ1 + 0.02), (0.036, OY1 - OY0 + 0.04, 0.036), m["steel"])
    for y in (OY0 - 0.012, OY1 + 0.012):
        mb.box((CX0 - 0.01, y, (OZ0 + OZ1) / 2), (0.022, 0.018, OZ1 - OZ0), m["steel"])
    mb.box((CX0 - 0.03, 0, OZ1 + 0.002), (0.012, OY1 - OY0, 0.014), m["mullion"])  # the shutter's bottom bar
    mb.finish()


def _shop(m):
    """Inside the opening: a white liner, a strip light, shelves of goods
    standing just inside, and a counter across the opening's foot."""
    box((CX1 - CX0 - 0.06, OY1 - OY0 + 0.04, 0.01), ((CX0 + CX1) / 2, 0, OZ1 + 0.02), m["liner"], bevel=False)  # ceiling
    box((0.01, OY1 - OY0, OZ1 - FLOOR), (CX0 + 0.15, 0, (FLOOR + OZ1) / 2), m["liner"], bevel=False)  # back of the shelves
    box((0.02, OY1 - OY0 - 0.06, 0.008), (CX0 + 0.05, 0, OZ1 + 0.012), m["strip"], bevel=False)
    goods = MeshBuilder("goods")
    rng = random.Random(11)
    names = [n for n, _ in GOODS]
    shelf_x = CX0 + 0.1
    for z in (0.215, 0.3, 0.385):
        goods.box((shelf_x, 0, z), (0.09, OY1 - OY0, 0.01), m["steel"])
        y = OY0 + 0.012
        while y < OY1 - 0.02:
            w = rng.uniform(0.022, 0.04)
            h = rng.uniform(0.04, 0.072)
            goods.box((shelf_x - rng.uniform(0.0, 0.015), y + w / 2, z + 0.005 + h / 2), (0.05, w, h), m[rng.choice(names)])
            y += w + rng.uniform(0.003, 0.008)
    for y in (OY0 + 0.01, 0.0, OY1 - 0.01):
        goods.box((shelf_x, y, (FLOOR + 0.45) / 2), (0.014, 0.014, 0.45 - FLOOR), m["steel"])
    goods.finish()
    # The counter: a white front with a team band, a steel top reaching out
    # past the shutter's guides, and goods on it.
    ctop = 0.17
    box((0.02, OY1 - OY0 - 0.02, ctop - FLOOR), (CX0 + 0.03, 0, (FLOOR + ctop) / 2), m["liner"], bevel=False)
    box((0.022, OY1 - OY0 - 0.02, 0.03), (CX0 + 0.028, 0, ctop - 0.035), m["team"], bevel=False)
    box((0.11, OY1 - OY0 + 0.01, 0.012), (CX0 + 0.0, 0, ctop + 0.006), m["steel"])
    for k, (y, name) in enumerate(((-0.2, "modmerch_goods_yellow"), (-0.15, "modmerch_goods_red"), (0.18, "modmerch_goods_blue"))):
        box((0.05, 0.04, 0.05 + 0.02 * (k % 2)), (CX0 - 0.01, y, ctop + 0.037 + 0.01 * (k % 2)), m[name])
    # A till.
    box((0.05, 0.06, 0.03), (CX0 + 0.0, 0.03, ctop + 0.027), m["black"])
    box((0.008, 0.05, 0.035), (CX0 + 0.012, 0.03, ctop + 0.055), m["black"], rot=(0, -0.3, 0))


def _awning(m):
    """A short awning on folding arms over the opening, its valance in the
    team colour."""
    x0, x1 = CX0 - 0.13, CX0
    y0, y1 = OY0 - 0.04, OY1 + 0.04
    z_back, z_front = CH + 0.004, CH - 0.03
    mb = MeshBuilder("awning")
    t = 0.008
    lo = [(x1, y0, z_back), (x0, y0, z_front), (x0, y1, z_front), (x1, y1, z_back)]
    mb.hexa(lo + [(x, y, z + t) for x, y, z in lo], m["awning"])
    mb.box((x0 - 0.002, (y0 + y1) / 2, z_front - 0.025), (0.006, y1 - y0, 0.05), m["team"])
    for y in (y0 + 0.04, y1 - 0.04):
        mb.tube([(x1 - 0.01, y, z_back - 0.09), (x0 + 0.03, y, z_front - 0.006)], 0.0055, m["steel"], sides=5)
    mb.finish()
    box((0.024, y1 - y0 + 0.02, 0.026), (x1 - 0.012, (y0 + y1) / 2, z_back + 0.006), m["steel"])  # its cassette


def _roof_kit(m):
    """On the roof: a solar panel, a satellite dish and an antenna mast."""
    # The solar panel, tilted toward -Y on a steel frame.
    panel = _root(0.17, -0.12, CH + 0.03, 0.0)
    panel.rotation_euler = (math.radians(18), 0, 0)
    box((0.3, 0.42, 0.014), (0, 0, 0.05), m["solar"], parent=panel)
    for k in range(1, 6):
        box((0.3, 0.004, 0.016), (0, -0.21 + k * 0.07, 0.05), m["mullion"], parent=panel, bevel=False)
    box((0.004, 0.42, 0.016), (0, 0, 0.05), m["mullion"], parent=panel, bevel=False)
    box((0.31, 0.43, 0.01), (0, 0, 0.042), m["mullion"], parent=panel, bevel=False)
    for y in (-0.18, 0.18):
        box((0.02, 0.02, 0.08 if y > 0 else 0.03), (0, y, 0.01 if y < 0 else 0.03), m["steel"], parent=panel)
    # The dish on a short mast at the back corner.
    dx, dy = CX1 - 0.08, CY1 - 0.1
    cylinder(0.008, 0.1, (dx, dy, CH + 0.05), m["steel"], verts=8)
    dish = _root(dx, dy, CH + 0.12, math.radians(-150))
    cylinder(0.075, 0.028, (0.0, 0, 0.0), m["dish"], verts=24, radius_top=0.03, rot=(0, math.radians(-62), 0), parent=dish)
    arm = MeshBuilder("dish_arm")
    arm.tube([(0.0, 0, -0.02), (0.07, 0, 0.03)], 0.004, m["steel"], sides=5)
    arm.finish(parent=dish)
    box((0.02, 0.018, 0.018), (0.075, 0, 0.034), m["corner"], parent=dish)
    # The antenna: a mast with a few cross elements.
    ax, ay = CX1 - 0.06, CY0 + 0.1
    cylinder(0.007, 0.42, (ax, ay, CH + 0.21), m["steel"], verts=8)
    for k, w in enumerate((0.12, 0.1, 0.08, 0.06)):
        box((0.005, w, 0.005), (ax, ay, CH + 0.3 + k * 0.035), m["steel"], bevel=False)


def _pallet(m, x, y, rot=0.0, w=0.24, d=0.2):
    """A pallet: deck boards on three runners."""
    root = _root(x, y, 0.0, rot)
    for k in range(5):
        box((w, d / 5 - 0.008, 0.01), (0, -d / 2 + d / 5 * (k + 0.5), 0.035), m["pallet"], parent=root, bevel=False)
    for dx in (-w / 2 + 0.014, 0.0, w / 2 - 0.014):
        box((0.028, d, 0.03), (dx, 0, 0.015), tint(m["pallet"], 0.85), parent=root, bevel=False)
    return root


def _wrapped_stack(m, x, y, rot=0.0, layers=3, seed=0):
    """Cardboard boxes stacked on a pallet under shrink wrap."""
    root = _pallet(m, x, y, rot)
    rng = random.Random(seed)
    w, d, h = 0.24, 0.2, 0.075
    mb = MeshBuilder("stack")
    for layer in range(layers):
        for i in range(2):
            for j in range(2):
                bx = -w / 4 + i * w / 2 + rng.uniform(-0.004, 0.004)
                by = -d / 4 + j * d / 2 + rng.uniform(-0.004, 0.004)
                bz = 0.04 + layer * h + h / 2
                mb.box((bx, by, bz), (w / 2 - 0.006, d / 2 - 0.006, h - 0.004), m["cardboard"])
                mb.box((bx, by, bz + h / 2 - 0.001), (0.016, d / 2 - 0.004, 0.003), m["tape"])
    mb.finish(parent=root)
    top = 0.04 + layers * h
    box((w + 0.008, d + 0.008, top - 0.03), (0, 0, (top + 0.03) / 2 + 0.002), m["wrap"], parent=root, bevel=False)
    box((0.004, 0.09, 0.06), (-w / 2 - 0.006, 0.03, top - 0.06), m["label"], parent=root, bevel=False)
    return root


def _generator(m, x, y, rot=0.0):
    """A small open-frame generator: a black tube frame round a grey engine,
    a yellow tank on top, its exhaust and a socket panel."""
    root = _root(x, y, 0.0, rot)
    frame = MeshBuilder("gen_frame")
    w, d, h = 0.2, 0.14, 0.15
    for sx in (-1, 1):
        frame.tube([(sx * w / 2, -d / 2, 0.006), (sx * w / 2, -d / 2, h), (sx * w / 2, d / 2, h), (sx * w / 2, d / 2, 0.006)], 0.007, m["black"], sides=6)
    for sy in (-1, 1):
        frame.tube([(-w / 2, sy * d / 2, 0.006), (w / 2, sy * d / 2, 0.006)], 0.007, m["black"], sides=6)
        frame.tube([(-w / 2, sy * d / 2, h), (w / 2, sy * d / 2, h)], 0.007, m["black"], sides=6)
    frame.finish(parent=root)
    box((0.12, 0.1, 0.09), (-0.02, 0, 0.06), m["steel"], parent=root)  # the engine
    cylinder(0.04, 0.03, (0.06, 0, 0.07), m["black"], verts=14, rot=(0, math.pi / 2, 0), parent=root)  # the alternator
    box((0.15, 0.11, 0.045), (0, 0, h - 0.01), m["gen_yellow"], parent=root)  # tank
    cylinder(0.014, 0.012, (-0.04, 0, h + 0.018), m["black"], verts=10, parent=root)  # its cap
    box((0.008, 0.06, 0.05), (w / 2 + 0.002, 0.0, 0.07), m["gen_yellow"], parent=root)  # sockets
    cylinder(0.012, 0.05, (-w / 2 + 0.02, -d / 2 + 0.02, h + 0.03), m["steel"], verts=8, parent=root)  # exhaust
    return root


def _chair(m, x, y, rot):
    root = _root(x, y, 0.0, rot)
    box((0.07, 0.07, 0.008), (0, 0, 0.1), m["mullion"], parent=root, bevel=False)
    box((0.008, 0.07, 0.07), (-0.035, 0, 0.14), m["mullion"], parent=root, bevel=False)
    legs = MeshBuilder("chair_legs")
    for sx in (-1, 1):
        for sy in (-1, 1):
            legs.tube([(sx * 0.03, sy * 0.03, 0.1), (sx * 0.034, sy * 0.034, 0.0)], 0.004, m["steel"], sides=4)
    legs.finish(parent=root)


def _parasol_table(m, x, y):
    """A folding table under a team parasol, two chairs at it."""
    cylinder(0.075, 0.01, (x, y, 0.16), m["mullion"], verts=18)
    legs = MeshBuilder("table_legs")
    for a in (0.4, 0.4 + math.pi / 2, 0.4 + math.pi, 0.4 + 3 * math.pi / 2):
        legs.tube([(x + 0.05 * math.cos(a), y + 0.05 * math.sin(a), 0.155), (x + 0.065 * math.cos(a), y + 0.065 * math.sin(a), 0.0)], 0.005, m["steel"], sides=4)
    legs.finish()
    cylinder(0.006, 0.5, (x, y, 0.25), m["mullion"], verts=8)
    canopy = MeshBuilder("parasol")
    n, r, ztop, zrim = 8, 0.2, 0.52, 0.44
    for i in range(n):
        a0, a1 = 2 * math.pi * i / n, 2 * math.pi * (i + 1) / n
        p0 = (x + r * math.cos(a0), y + r * math.sin(a0), zrim)
        p1 = (x + r * math.cos(a1), y + r * math.sin(a1), zrim)
        top = (x, y, ztop)
        canopy.hexa([p0, p1, top, top, (p0[0], p0[1], p0[2] + 0.008), (p1[0], p1[1], p1[2] + 0.008), (x, y, ztop + 0.008), (x, y, ztop + 0.008)], m["team"])
        mid = (x + r * 0.98 * math.cos((a0 + a1) / 2), y + r * 0.98 * math.sin((a0 + a1) / 2), zrim - 0.02)
        canopy.hexa([p0, p1, mid, mid, (p0[0], p0[1], p0[2] - 0.003), (p1[0], p1[1], p1[2] - 0.003), mid, mid], m["team"])
    canopy.finish()
    sphere(0.01, (x, y, ztop + 0.014), m["mullion"], subdiv=1)
    for a in (2.4, 5.2):
        _chair(m, x + 0.12 * math.cos(a), y + 0.12 * math.sin(a), a + math.pi)


def _a_board(m, x, y, rot=0.0):
    """A sandwich board in the team colour, a chalk panel on each face."""
    root = _root(x, y, 0.0, rot)
    for s in (-1, 1):
        leaf = empty("a_board_leaf", (0, 0, 0.16), parent=root)
        leaf.rotation_euler = (0, 0.2 * s, 0)
        box((0.012, 0.11, 0.16), (0.0, 0, -0.08), m["team"], parent=leaf)
        box((0.004, 0.08, 0.11), (-0.008 * s, 0, -0.075), m["chalk"], parent=leaf, bevel=False)
        for z, w in ((-0.05, 0.05), (-0.075, 0.06), (-0.1, 0.04)):
            box((0.003, w, 0.008), (-0.011 * s, 0, z), m["label"], parent=leaf, bevel=False)


def camp():
    """The container shop (see the module's docstring), about a tile and a
    tenth long: the container along Y with its shop toward -X, the door end
    toward -Y (the two faces the game's camera sees), the props about it."""
    m = _camp_mats()
    # Beams under it.
    for y in (CY0 + 0.12, CY1 - 0.12):
        box((CX1 - CX0 + 0.06, 0.06, FLOOR - 0.02), ((CX0 + CX1) / 2, y, (FLOOR - 0.02) / 2), m["sleeper"])
    _container(m)
    _shop(m)
    _awning(m)
    _roof_kit(m)
    # Before the door end: a pallet of shrink-wrapped boxes and the
    # generator, its cable to the container.
    _wrapped_stack(m, -0.33, -0.52, rot=0.12, layers=3, seed=4)
    _wrapped_stack(m, 0.03, -0.6, rot=-0.08, layers=2, seed=9)
    _generator(m, 0.3, -0.6, rot=0.3)
    cable = MeshBuilder("cable")
    cable.tube([(0.2, -0.57, 0.07), (0.16, -0.53, 0.006), (0.18, -0.5, 0.006), (0.24, -0.49, 0.03), (0.3, CY0 - 0.004, 0.08)], 0.005, m["cable"], sides=5)
    cable.finish()
    # Before the shop: the A-board, crates, and the table under its parasol.
    _a_board(m, CX0 - 0.3, -0.12, rot=math.radians(-20))
    for k, (x, y, z) in enumerate(((CX0 - 0.16, OY1 + 0.11, 0.0), (CX0 - 0.16, OY1 + 0.11, 0.08), (CX0 - 0.3, OY1 + 0.06, 0.0))):
        crate = _root(x, y, z, 0.1 * k)
        box((0.14, 0.1, 0.08), (0, 0, 0.04), m["crate_blue"], parent=crate)
        box((0.12, 0.08, 0.004), (0, 0, 0.078), tint(m["crate_blue"], 0.7), parent=crate, bevel=False)
    _parasol_table(m, CX0 - 0.42, 0.42)


UNITS = {"merchant": Trader}
LOOKS = {"merchant_camp": camp}
PORTRAIT_LOOKS = {}
