"""The Industrial era's horsemen (tier 3 of the Cavalry and the Mounted
Archer lines, about 1850-1910): one look for every culture, in the team
colour. `UNITS` maps each line's sheet to its rig; `render_all` renders it
as `<sheet>_industrial`, with the plain mounted units' animations, bounds
and rider portrait. See `render_all.py`, "Eras".

Both are army.py's `Mounted` re-dressed: the same `Horse`, in a darker coat
of its own and with a greatcoat rolled behind the saddle, and a rider on
the soldier's rig (`army._Armed`) in the saddle. The rider sits from the
hips (`_Rider._seat`) and holds the reins in the left hand, so they run
from the bit to that hand. Rowing, the rider sits alone in the citizen's
boat and the horse is left out; as with the plain cavalry, his sabre stays
behind (it is longer than the boat leaves room for), and the dragoon's
carbine is slung across his back.
"""

import math

import bpy
from mathutils import Euler, Vector

import army
from army import _aim, _clamp, _keys, _show
from industrial_units import Fusilier, uniform_mats
from kit import MeshBuilder, box, cylinder, empty, paint, ring, solid_emission, sphere
from models import rod, stretch


def _glow(name, colour, strength):
    """A flat emission material like the windows' `lit`, `strength` times
    as bright."""
    mat = solid_emission(name, colour)
    for node in mat.node_tree.nodes:
        if node.type == "EMISSION":
            node.inputs["Strength"].default_value = strength
    return mat


def mounted_mats():
    """What the era's horsemen wear and carry, and their horses' coats,
    under names of their own (`kit.paint` keeps one material per name)."""
    return {
        "cuirass": paint("indmnt_cuirass", (0.64, 0.67, 0.72), (0.42, 0.44, 0.49), scale=5, roughness=0.24, metallic=0.9),
        "brass": paint("indmnt_brass", (0.92, 0.72, 0.34), (0.68, 0.48, 0.18), scale=8, roughness=0.28, metallic=0.75),
        "buff": paint("indmnt_buff", (0.88, 0.83, 0.68), (0.72, 0.66, 0.5), scale=10),
        "jackboot": paint("indmnt_jackboot", (0.075, 0.068, 0.062), (0.03, 0.028, 0.026), scale=8, roughness=0.3),
        "riding_boot": paint("indmnt_riding_boot", (0.34, 0.2, 0.1), (0.2, 0.11, 0.05), scale=8, roughness=0.42),
        "belt": paint("indmnt_belt", (0.42, 0.26, 0.13), (0.27, 0.16, 0.07), scale=10, roughness=0.55),
        "breeches": paint("indmnt_breeches", (0.2, 0.21, 0.25), (0.12, 0.12, 0.15), scale=8),
        "greatcoat": paint("indmnt_greatcoat", (0.34, 0.35, 0.37), (0.22, 0.23, 0.25), scale=9),
        "coat_black": paint("indmnt_coat_black", (0.11, 0.085, 0.075), (0.045, 0.036, 0.032), scale=5, roughness=0.5),
        "coat_dark_bay": paint("indmnt_coat_dark_bay", (0.15, 0.07, 0.034), (0.08, 0.035, 0.016), scale=5, roughness=0.55),
        "smoke": paint("indmnt_smoke", (0.6, 0.6, 0.59), (0.44, 0.44, 0.43), scale=5, roughness=1.0),
        "flash": _glow("indmnt_flash", (1.0, 0.46, 0.08), 2.0),
        "flash_core": _glow("indmnt_flash_core", (1.0, 0.9, 0.6), 3.5),
    }


# Kit -------------------------------------------------------------------------


SABRE = 0.84  # hand to point


def _sabre(k, u, parent, blade=True):
    """A heavy cavalry sword along +X from the hand at the pivot: a straight
    blade, a steel bowl guard with a knuckle bow on the edge's side (-Z), a
    wired grip and a pommel. Without `blade`, only the hilt, as it shows
    above a scabbard's mouth."""
    steel = k["steel"]
    sphere(0.018, (-0.07, 0, 0), steel, scale=(1.25, 0.9, 0.9), parent=parent)  # pommel
    cylinder(0.014, 0.11, (-0.01, 0, 0), u["black_leather"], verts=8, radius_top=0.016, rot=(0, math.pi / 2, 0), parent=parent)  # grip
    sphere(0.054, (0.062, 0, -0.012), steel, scale=(0.26, 0.7, 1.0), parent=parent)  # bowl guard
    bow = MeshBuilder("knuckle_bow")
    bow.tube([(0.06, 0, -0.05), (0.02, 0, -0.058), (-0.03, 0, -0.052), (-0.064, 0, -0.022)], 0.0055, steel, sides=6)
    bow.finish(parent=parent)
    if not blade:
        return
    b = MeshBuilder("sabre_blade")
    b.loft(
        [
            [(0.07, 0.0045, -0.018), (0.07, 0.0045, 0.016), (0.07, -0.0045, 0.016), (0.07, -0.0045, -0.018)],
            [(0.72, 0.0035, -0.014), (0.72, 0.0035, 0.012), (0.72, -0.0035, 0.012), (0.72, -0.0035, -0.014)],
            [(SABRE, 0.001, -0.004), (SABRE, 0.001, 0.0), (SABRE, -0.001, 0.0), (SABRE, -0.001, -0.004)],
        ],
        k["edge"],
    )
    b.finish(parent=parent)


def _scabbard(u, d, parent, loc, rot, belt, sling):
    """A steel scabbard on the hip, in the sabre's own frame (+X toward the
    point, the hilt's place at the pivot), with a brass locket and the two
    rings its slings hang from. It hangs from the rig's root, not the body:
    the hips carry it, and they don't lean or twist with the shoulders.
    Two slings run up from its rings to `belt` (its height and radius), in
    the `sling` material. Returns its pivot."""
    s = empty("scabbard", loc, parent=parent)
    s.rotation_euler = rot
    sheath = cylinder(0.018, SABRE - 0.06, ((SABRE + 0.07) / 2, 0, -0.002), d["cuirass"], verts=10, radius_top=0.014, rot=(0, math.pi / 2, 0), parent=s)
    sheath.scale = (1.0, 0.6, 1.0)
    cylinder(0.02, 0.05, (0.09, 0, -0.002), d["brass"], verts=10, rot=(0, math.pi / 2, 0), parent=s).scale = (1.0, 0.65, 1.0)  # locket
    sphere(0.016, (SABRE + 0.01, 0, -0.002), d["cuirass"], scale=(1.4, 0.7, 1.0), parent=s)  # drag
    back = Euler(rot).to_matrix().inverted()
    z, r = belt
    for x, a in ((0.12, 1.95), (0.34, 2.45)):
        ring(0.014, 0.003, (x, 0, 0.018), u["barrel"], rot=(math.pi / 2, 0, 0), segments=10, parent=s)
        # Its sling, up to the belt behind the hip (in the scabbard's frame).
        to = back @ (Vector((r * math.cos(a), r * math.sin(a), z)) - Vector(loc))
        stretch(rod(0.006, sling, parent=s, verts=4), (x, 0, 0.03), to)
    return s


def carbine(k, u, parent, length=0.8):
    """A breech-loading cavalry carbine along +X from its butt at the pivot:
    a short walnut stock with a deep butt, a steel barrel held by one band,
    the breech and its hammer, a trigger guard, a saddle bar and ring on the
    left, and sights. Returns the muzzle's distance from the butt (the bore
    is 0.018 above the pivot)."""
    stock = MeshBuilder("carbine_stock")
    rings = []
    for x, hy, lo, hi in ((0.0, 0.019, -0.064, 0.022), (0.2, 0.016, -0.03, 0.016), (0.25, 0.014, -0.022, 0.014), (0.36, 0.016, -0.024, 0.012), (length - 0.16, 0.012, -0.014, 0.01)):
        rings.append([(x, hy, lo), (x, hy, hi), (x, -hy, hi), (x, -hy, lo)])
    stock.loft(rings, u["stock"])
    stock.finish(parent=parent)
    cylinder(0.0095, length - 0.3, (0.3 + (length - 0.3) / 2, 0, 0.018), u["barrel"], verts=10, rot=(0, math.pi / 2, 0), parent=parent)
    box((0.1, 0.03, 0.034), (0.33, 0, 0.012), u["barrel"], parent=parent)  # the breech
    box((0.03, 0.008, 0.03), (0.285, -0.012, 0.03), u["barrel"], rot=(0, -0.4, 0), parent=parent, bevel=False)  # hammer
    ring(0.016, 0.004, (length - 0.17, 0, 0.008), u["barrel"], rot=(0, math.pi / 2, 0), segments=10, parent=parent)  # band
    box((0.006, 0.04, 0.088), (0.002, 0, -0.021), k["brass"], parent=parent, bevel=False)  # butt plate
    box((0.05, 0.005, 0.024), (0.27, 0, -0.038), k["brass"], parent=parent, bevel=False)  # trigger guard
    box((0.12, 0.004, 0.006), (0.36, 0.021, 0.0), u["barrel"], parent=parent, bevel=False)  # saddle bar
    ring(0.014, 0.003, (0.36, 0.025, -0.004), u["barrel"], rot=(math.pi / 2, 0, 0), segments=10, parent=parent)  # saddle ring
    box((0.012, 0.004, 0.014), (length - 0.02, 0, 0.032), u["barrel"], parent=parent, bevel=False)  # foresight
    box((0.03, 0.014, 0.01), (0.44, 0, 0.03), u["barrel"], parent=parent, bevel=False)  # rear sight
    return length


def _muzzle_flash(d, parent, at):
    """The flash of a shot along +X from the muzzle at `at`: a white-hot
    ball, a tongue of flame and a ring of short spikes. It casts no shadow,
    and is hidden until the frame it fires."""
    flash = empty("muzzle_flash", at, parent=parent)
    sphere(0.045, (0.03, 0, 0), d["flash_core"], scale=(1.3, 1.0, 1.0), subdiv=2, parent=flash)
    cylinder(0.048, 0.24, (0.15, 0, 0), d["flash"], verts=12, radius_top=0.0, rot=(0, math.pi / 2, 0), parent=flash)
    cylinder(0.026, 0.16, (0.11, 0, 0), d["flash_core"], verts=8, radius_top=0.0, rot=(0, math.pi / 2, 0), parent=flash)
    for i in range(5):
        a = 2 * math.pi * i / 5 + 0.3
        spike = empty("spike", parent=flash)
        _aim(spike, (0.03, 0, 0), (0.5, 0.86 * math.cos(a), 0.86 * math.sin(a)))
        cylinder(0.016, 0.1, (0, 0, 0.05), d["flash"], verts=6, radius_top=0.0, parent=spike)
    for obj in (flash, *flash.children_recursive):
        if hasattr(obj, "visible_shadow"):
            obj.visible_shadow = False
    _show(flash, False)
    return flash


def _puff(d, parent, seed):
    """A puff of powder smoke: three balls of a unit's size, scaled to the
    puff's size each frame. Hidden until a shot."""
    puff = empty("smoke", parent=parent)
    for dx, dy, dz, r in ((0.0, 0.0, 0.0, 1.0), (0.55, 0.3, 0.25, 0.72), (-0.45, -0.35, 0.3, 0.66)):
        sphere(r, (dx, dy, dz), d["smoke"], subdiv=2, parent=puff)
    puff.rotation_euler = (1.3 * seed, 0.7 * seed, 2.1 * seed)
    _show(puff, False)
    return puff


def _recoat(horse, coat):
    """Give the horse a coat of `coat`: every part built in the bay's."""
    for obj in horse.parts:
        for slot in obj.material_slots:
            if slot.material is not None and slot.material.name == "coat_bay":
                slot.material = coat


def _pack(horse, d, u):
    """A greatcoat rolled and strapped behind the saddle."""
    b = horse.body
    cylinder(0.052, 0.42, (-0.3, 0, 1.11), d["greatcoat"], verts=16, rot=(math.pi / 2, 0, 0), parent=b)
    for y in (-0.21, 0.21):  # the rolled ends
        sphere(0.05, (-0.3, y, 1.11), d["greatcoat"], scale=(1.0, 0.25, 1.0), parent=b)
    for y in (-0.12, 0.12):
        ring(0.054, 0.007, (-0.3, y, 1.11), u["black_leather"], rot=(math.pi / 2, 0, 0), segments=16, parent=b)
    horse.parts = [horse.root, *horse.root.children_recursive, *horse.reins]


# Riders ----------------------------------------------------------------------


class _Rider:
    """What both riders share: a seat that leans from the hips, the reins in
    the left hand, and legs in breeches and tall boots."""

    BRIDLE = (0.22, 0.07, 0.87)  # the rein hand, over the pommel (root coordinates)

    def _seat(self, lean=0.0, yaw=0.0, bob=0.0):
        """Astride the saddle, legs apart down the horse's flanks, the body
        leaning `lean` and turned `yaw` about the hips."""
        if self.mounted:
            self._set_legs(-0.2, -0.2, spread=0.08, roll=0.4)
        else:
            self._set_legs(0.0, 0.0)
        hip = Vector((0, 0, self.HIP_Z))
        self.body.location = hip - Euler((0, lean, yaw)).to_matrix() @ hip + Vector((0, 0, bob))
        self.body.rotation_euler = (0, lean, yaw)

    def _bridle(self, bob=0.0):
        """The left hand holding the reins."""
        x, y, z = self.BRIDLE
        z += bob
        self._ik(1, (x, y, z), (x - 0.3, y + 0.35, z - 0.35))
        self.holding_reins = True

    def rein_hands(self):
        """Where the reins run to (world points, for `Horse.place_reins`):
        the left hand, or None when it has let go of them."""
        if not getattr(self, "holding_reins", False):
            return None
        bpy.context.view_layer.update()
        hand = self.elbows[1].matrix_world @ Vector((0.012, 0.0, -self.LOWER + 0.012))
        return [hand, hand]

    def _riding_legs(self, breeches, boot, sole, spur, over_knee):
        """Legs in breeches and tall riding boots, the boot's stiff top
        flaring over the knee (`over_knee`) or ending just under it, with a
        spur at the heel."""
        self.legs, self.knees = [], []
        K = lambda z: z + self.KNEE  # noqa: E731
        for side in (-1, 1):
            p = empty(f"hip{side}", (0, 0.062 * side, self.HIP_Z), parent=self.root)
            k = empty(f"knee{side}", (0, 0, -self.KNEE), parent=p)
            cylinder(0.05, 0.31, (0, 0, -0.155), breeches, verts=12, radius_top=0.058, parent=p)  # thigh
            if over_knee:
                cylinder(0.053, 0.14, (0.006, 0, -0.27), boot, verts=14, radius_top=0.066, parent=p)  # the boot's top
                ring(0.064, 0.007, (0.006, 0, -0.2), boot, parent=p)
                sphere(0.049, (0, 0, 0), boot, parent=k)  # knee
                top = 0.0
            else:
                sphere(0.048, (0, 0, 0), breeches, parent=k)  # knee
                top = -0.06
                ring(0.048, 0.008, (0, 0, top), boot, parent=k)
            cylinder(0.04, top + 0.3, (0, 0, (top - 0.3) / 2), boot, verts=12, radius_top=0.048, parent=k)  # leg of the boot
            box((0.125, 0.058, 0.05), (0.03, 0, K(-0.625)), boot, parent=k)  # foot
            sphere(0.031, (0.084, 0, K(-0.628)), boot, scale=(1.1, 1.0, 0.75), parent=k)  # toe
            box((0.15, 0.064, 0.016), (0.035, 0, K(-0.652)), sole, parent=k)  # sole
            box((0.036, 0.054, 0.03), (-0.03, 0, K(-0.638)), sole, parent=k)  # heel
            cylinder(0.005, 0.05, (-0.065, 0, K(-0.625)), spur, verts=6, rot=(0, math.pi / 2, 0), parent=k)  # spur
            cylinder(0.012, 0.004, (-0.09, 0, K(-0.625)), spur, verts=8, rot=(math.pi / 2, 0, 0), parent=k)  # rowel
            self.legs.append(p)
            self.knees.append(k)


# The cuirass's shape, bottom to top: (height, half its depth, half its
# width, how far the breastplate swells forward).
CUIRASS = (
    (0.772, 0.146, 0.148, 0.0),
    (0.8, 0.132, 0.136, 0.03),
    (0.87, 0.128, 0.13, 0.1),
    (0.94, 0.13, 0.126, 0.15),
    (1.0, 0.126, 0.116, 0.14),
    (1.045, 0.112, 0.104, 0.1),
    (1.078, 0.088, 0.086, 0.06),
)


def _cuirass_point(a, z, out=0.0):
    """The point on the cuirass at angle `a` round the body (0 = front) and
    height z, `out` outside it."""
    levels = CUIRASS
    z = _clamp(z, levels[0][0], levels[-1][0])
    for lo, hi in zip(levels, levels[1:]):
        if lo[0] <= z <= hi[0]:
            e = (z - lo[0]) / (hi[0] - lo[0])
            hx, hy, swell = (lo[i] + (hi[i] - lo[i]) * e for i in (1, 2, 3))
            break
    c, s = math.cos(a), math.sin(a)
    return Vector((c * (hx * (1 + swell * max(c, 0.0)) + out), s * (hy + out), z))


def _dome(cx, z0, rx, ry, height, mat, parent, tilt=0.0, n=8, sides=24, name="dome"):
    """An ellipsoidal bowl from its rim at z0 up to its crown, centred on
    (cx, 0): a helmet's skull. `tilt` lifts the rim in front and drops it
    behind."""
    rings = []
    for i in range(n + 1):
        th = 0.5 * math.pi * min(i / n, 0.96)
        c, s = math.cos(th), math.sin(th)
        rings.append(
            [
                (cx + rx * c * math.cos(a), ry * c * math.sin(a), z0 + height * s + tilt * math.cos(a) * (1 - s))
                for a in (2 * math.pi * j / sides for j in range(sides))
            ]
        )
    mb = MeshBuilder(name)
    mb.loft(rings, mat, smooth=True)
    return mb.finish(parent=parent)


def _brim(cx, a0, a1, top, bottom, mat, parent, ry=1.0, n=10, thick=0.006, name="brim"):
    """A strip of a cone round a vertical axis through (cx, 0), between the
    angles a0 and a1 (0 = front): from `top` (radius, height) down and out
    to `bottom`. A helmet's peak or neck guard."""
    mb = MeshBuilder(name)

    def p(a, rz):
        r, z = rz
        return Vector((cx + r * math.cos(a), ry * r * math.sin(a), z))

    for i in range(n):
        u0, u1 = a0 + (a1 - a0) * i / n, a0 + (a1 - a0) * (i + 1) / n
        lo = [p(u0, top), p(u1, top), p(u1, bottom), p(u0, bottom)]
        mb.hexa(lo + [v + Vector((0, 0, thick)) for v in lo], mat)
    return mb.finish(parent=parent)


class CuirassierRider(_Rider, army.Swordsman):
    """The cuirassier: a polished steel cuirass, breast and back plates
    joined by brass shoulder scales and riveted round the edges, over a
    team-coloured tunic; a steel helmet with a brass comb, a horsehair crest
    in the team colour falling down the back, and brass chin scales; buff
    gauntlets and breeches, and black jackboots over the knee. He carries a
    straight heavy sabre and no shield. Mounted, he holds it at the carry,
    upright against the right shoulder, and one loop of `attack` is one cut
    from over the shoulder down past the horse's neck. The sabre's scabbard
    hangs empty at his left hip."""

    SCABBARD = ((-0.04, 0.155, 0.74), (0.0, 1.012, 2.795))  # pivot and turn: back and down along the flank

    def __init__(self, culture="european", mounted=False):
        self.dress = mounted_mats()
        self.uniform = uniform_mats()
        super().__init__(culture, mounted)

    def _torso(self, m):
        b, team, d = self.body, m["team"], self.dress
        # The tunic: its skirts under the cuirass, turned-back tails, and
        # its body showing at the arm holes and collar.
        cylinder(0.142, 0.15, (0, 0, 0.695), team, verts=20, radius_top=0.13, parent=b)
        cylinder(0.124, 0.34, (0, 0, 0.93), team, verts=20, radius_top=0.113, parent=b)
        sphere(0.118, (0, 0, 1.055), team, scale=(0.84, 1.42, 0.45), parent=b)  # shoulders
        for side in (-1, 1):
            box((0.05, 0.07, 0.17), (-0.125, 0.055 * side, 0.65), team, rot=(0.1 * side, 0.14, 0), parent=b)
            box((0.012, 0.05, 0.14), (-0.151, 0.055 * side, 0.66), d["buff"], rot=(0.1 * side, 0.14, 0), parent=b)
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        cylinder(0.047, 0.05, (0, 0, 1.125), team, verts=14, parent=b)  # stand collar
        ring(0.047, 0.005, (0, 0, 1.15), d["buff"], parent=b)
        # The cuirass.
        rings = [[_cuirass_point(2 * math.pi * j / 24, z) for j in range(24)] for z, *_ in CUIRASS]
        shell = MeshBuilder("cuirass")
        shell.loft(rings, d["cuirass"], smooth=True)
        shell.finish(parent=b)
        ridge = MeshBuilder("cuirass_ridge")  # the breastplate's ridge down the middle
        ridge.tube([_cuirass_point(0.0, z, -0.002) for z in (0.81, 0.87, 0.94, 1.0, 1.05)], 0.005, d["cuirass"], sides=6)
        ridge.finish(parent=b)
        for a in (-0.95, -0.5, 0.0, 0.5, 0.95):  # rivets round the neck
            sphere(0.008, _cuirass_point(a, 1.062, 0.002), d["brass"], subdiv=1, parent=b)
        for i in range(7):  # and along the lip
            sphere(0.008, _cuirass_point(-1.2 + 0.4 * i, 0.792, 0.002), d["brass"], subdiv=1, parent=b)
        for side in (-1, 1):  # brass scales over the shoulders, joining the plates
            scales = MeshBuilder("shoulder_scales")
            scales.tube([(-0.088, 0.088 * side, 1.07), (-0.03, 0.098 * side, 1.106), (0.03, 0.098 * side, 1.106), (0.088, 0.088 * side, 1.07)], 0.016, d["brass"], sides=6)
            scales.finish(parent=b)
        # The sword belt, under the lip.
        cylinder(0.134, 0.028, (0, 0, 0.762), d["buff"], verts=20, parent=b)
        box((0.012, 0.034, 0.03), (0.135, 0, 0.762), d["brass"], parent=b)

    def _hat(self, m):
        b, h, d, team = self.body, self.HEAD, self.dress, m["team"]
        steel = d["cuirass"]
        cx = -0.012
        _dome(cx, h + 0.022, 0.104, 0.095, 0.125, steel, b, tilt=0.012, name="helmet")
        ring(0.1, 0.008, (cx, 0, h + 0.03), d["brass"], parent=b).scale = (1.04, 0.95, 1.0)  # band
        _brim(cx, -1.1, 1.1, (0.1, h + 0.034), (0.15, h + 0.008), steel, b, ry=0.92, name="peak")
        _brim(cx, math.pi - 1.4, math.pi + 1.4, (0.096, h + 0.024), (0.128, h - 0.045), steel, b, ry=0.95, name="neck_guard")
        # The comb: a brass ridge from the brow over the crown, and the
        # crest of team horsehair along it and down the back.
        comb, crest = MeshBuilder("comb"), MeshBuilder("crest")
        cr, ct = [], []
        n = 12
        for i in range(n + 1):
            x = 0.085 - 0.2 * i / n
            e = _clamp((x - cx) / 0.104, -0.98, 0.98)
            z = h + 0.022 + 0.125 * math.sqrt(1 - e * e) - 0.01
            rise = 0.022 + 0.022 * math.sin(math.pi * i / n) + 0.01 * i / n
            cr.append([(x, 0.009, z), (x, 0.009, z + rise), (x, -0.009, z + rise), (x, -0.009, z)])
            if i >= 2:
                ct.append([(x, 0.02, z + rise - 0.006), (x, 0.016, z + rise + 0.03), (x, -0.016, z + rise + 0.03), (x, -0.02, z + rise - 0.006)])
        comb.loft(cr, d["brass"])
        comb.finish(parent=b)
        crest.loft(ct, team, smooth=True)
        crest.finish(parent=b)
        sphere(0.016, (0.09, 0, h + 0.1), d["brass"], scale=(0.8, 1.0, 1.2), parent=b)  # the comb's boss
        tail = MeshBuilder("horsehair")
        tail.tube([(-0.095, 0, h + 0.15), (-0.14, 0, h + 0.115), (-0.165, 0, h + 0.03), (-0.165, 0, h - 0.06), (-0.15, 0, h - 0.14)], 0.04, team, sides=12, radius_end=0.018)
        tail.finish(parent=b).scale = (1.0, 0.8, 1.0)
        for side in (-1, 1):  # chin scales
            cylinder(0.006, 0.1, (0.03, 0.072 * side, h - 0.03), d["brass"], verts=4, rot=(0.25 * side, 0.4, 0), parent=b)
        # A moustache under the peak.
        for side in (-1, 1):
            tuft = sphere(0.016, (0.082, 0.017 * side, h - 0.03), m["hair"], scale=(0.55, 1.5, 0.5), parent=b)
            tuft.rotation_euler = (0.3 * side, 0, 0)

    def _legs(self, m):
        d = self.dress
        self._riding_legs(d["buff"], d["jackboot"], self.uniform["black_leather"], self.kit["steel"], over_knee=True)

    def _bracer(self, m, elbow, side):
        buff = self.dress["buff"]
        cylinder(0.03, 0.13, (0, 0, -0.065), m["team"], verts=12, radius_top=0.036, parent=elbow)  # sleeve
        cylinder(0.031, 0.11, (0, 0, -0.17), buff, verts=12, radius_top=0.047, parent=elbow)  # gauntlet cuff
        sphere(0.034, (0.003, 0, -self.LOWER), buff, scale=(0.78, 0.6, 1.3), parent=elbow)  # gloved hand
        sphere(0.0145, (0.024, -0.01 * side, -self.LOWER + 0.017), buff, scale=(1.0, 1.0, 1.3), parent=elbow)

    def _tool(self, m):
        k, u, d = self.kit, self.uniform, self.dress
        self.tool = []
        self.sword = empty("sabre", parent=self.body)
        _sabre(k, u, self.sword)
        self.sheath = _scabbard(u, d, self.root, *self.SCABBARD, belt=(0.765, 0.135), sling=d["buff"])
        self.shield = self.back_shield = None
        self.carried = [self.sword, self.sheath]

    def _weapons(self, shown):
        for obj in self.carried:
            _show(obj, shown)

    def _ride(self, anim, t):
        self.holding_reins = False
        if anim == "attack":
            # Lift from the carry. Lead the long blade with the elbow,
            # cutting down through frame 9 and circling out to recover.
            k = army._melee_keys([
                (0,     dict(body=(.04,0,.68), sword=(.157,-.255,.914,-1.77,0))),
                (3/18,  dict(body=(-.033,-.34,.93), sword=(.119,-.342,1.175,-1.91,.17))),
                (5/18,  dict(body=(-.094,-.48,1.16), sword=(.088,-.36,1.314,-2.165,.24))),
                (6/18,  dict(body=(-.016,-.30,1.28), sword=(.193,-.389,1.343,-1.935,.22))),
                (8/18,  dict(body=(.22,.20,1.44), sword=(.466,-.376,1.01,-.749,.15))),
                (9/18,  dict(body=(.294,.37,1.465), sword=(.522,-.355,.869,-.164,.119))),
                (11/18, dict(body=(.284,.36,1.496), sword=(.365,-.348,.721,.253,.111))),
                (14/18, dict(body=(.139,.12,1.04), sword=(.223,-.305,.751,-.161,-.15))),
            ], t)
            lean, turn, elbow = k["body"]
            self._seat(lean, turn)
            sword = k["sword"]
            self._strike(self.sword, sword[:3], sword[3], sword[4], (.26*turn, -.88, elbow))
            if hasattr(self, "wrists"):
                self.head.rotation_euler = (0, -.72*lean, -.8*turn)
                # Roll the knuckle bow with the closed fist around the blade axis.
                forearm = self.arms[0].matrix_basis @ self.elbows[0].matrix_basis
                self.sword.matrix_basis = forearm @ self.wrists[0].matrix_basis
            # Carry the rein hand ahead of the cuirass as the rider turns.
            body = self.body.matrix_basis
            hand = body @ Vector((.26-.045*turn, .165-.043*turn, .9-.042*turn))
            self._ik(1, hand, body @ Vector((-.109, .67, .662)), Vector((0, 0, 1)))
            self.holding_reins = True
            return
        s = math.sin(2 * math.pi * t)
        bob = 0.004 * s if anim == "idle" else 0.012 * math.cos(4 * math.pi * t)
        self._seat(0.04 if anim == "idle" else 0.08, 0.0, bob)
        h = self._ik(-1, (0.14, -0.25, 0.9 + bob), (-0.2, -0.6, 0.6))
        # Clear any rounding left by Blender decomposing the attack grip.
        self.sword.scale = (1, 1, 1)
        self._hold(self.sword, h, (0, -1.85, 0.0))
        self._bridle(bob)


class DragoonRider(_Rider, Fusilier):
    """The dragoon, a mounted rifleman: a team-coloured shell jacket with a
    dark collar and brass buttons, a brown bandolier of cartridges and a
    belt with a holster, a sabre at the left hip, a kepi with a team crown,
    dark breeches and brown riding boots, and a breech-loading carbine.

    Mounted, he holds the carbine at the advance, upright with its butt on
    his right thigh. The client plays `attack` once from each shot, when it
    sends the bullet off (the game draws it), and holds its last frame until
    the next. So the first frame is the shot, aimed from the shoulder with a
    flash at the muzzle; over the next two the carbine kicks up and comes
    down while the smoke hangs where it was fired and drifts off; he opens
    the breech, takes a cartridge from his bandolier and loads it; and the
    last frame is aimed again, ready. Rowing, the carbine is slung across
    his back."""

    CARBINE = 0.8
    GRIP = 0.21  # the right hand at the wrist of the stock, from the butt
    FORE = 0.17  # the left hand this much further up, under the fore-end
    POCKET = (0.1, -0.11, 1.2)  # the butt in the shoulder (body coordinates)
    REST = ((0.11, -0.25, 0.8), -1.3, 0.0)  # hand, pitch and yaw at the advance
    FIRE = 0.0  # when in the loop it fires: the first frame, when the game sends the bullet
    FLASH = 1.0 / 16  # how long the flash shows
    SMOKE = 0.3  # and the smoke after it
    SCABBARD = ((-0.04, 0.15, 0.73), (0.0, 1.012, 2.795))

    def __init__(self, culture="european", mounted=False):
        self.dress = mounted_mats()
        super().__init__(culture, mounted)

    def _torso(self, m):
        b, team, k, u, d = self.body, m["team"], self.kit, self.uniform, self.dress
        cylinder(0.142, 0.14, (0, 0, 0.7), team, verts=20, radius_top=0.13, parent=b)  # jacket skirt
        cylinder(0.126, 0.34, (0, 0, 0.93), team, verts=20, radius_top=0.114, parent=b)  # jacket
        sphere(0.118, (0, 0, 1.055), team, scale=(0.84, 1.42, 0.45), parent=b)  # shoulders
        ring(0.142, 0.006, (0, 0, 0.632), d["breeches"], parent=b)  # piped hem
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        cylinder(0.047, 0.05, (0, 0, 1.125), d["breeches"], verts=14, parent=b)  # dark collar
        for z in (0.83, 0.88, 0.93, 0.98, 1.03, 1.08):  # buttons down the front
            sphere(0.01, (0.123 - (z - 0.76) * 0.033, 0.0, z), k["brass"], subdiv=1, parent=b)
        for side in (-1, 1):  # shoulder straps
            box((0.12, 0.034, 0.012), (0.0, 0.1 * side, 1.103), d["breeches"], rot=(0.25 * side, 0, 0), parent=b)
            sphere(0.008, (0.05, 0.1 * side, 1.105), k["brass"], subdiv=1, parent=b)
        # The bandolier, over the left shoulder to the right hip, with a
        # row of cartridges across the chest.
        front = [(0.0, 0.11, 1.115), (0.085, 0.085, 1.06), (0.125, 0.02, 0.96), (0.12, -0.055, 0.86), (0.06, -0.12, 0.78)]
        back = [(0.0, 0.11, 1.115), (-0.09, 0.08, 1.05), (-0.128, 0.0, 0.94), (-0.11, -0.075, 0.84), (-0.05, -0.125, 0.78)]
        for path in (front, back):
            strap = MeshBuilder("bandolier")
            strap.tube(path, 0.013, d["belt"], sides=6)
            strap.finish(parent=b)
        for i in range(6):
            e = 0.15 + 0.13 * i
            p = Vector(front[1]).lerp(Vector(front[3]), e)
            p = Vector((p.x + 0.012, p.y, p.z))
            cylinder(0.006, 0.03, p, k["brass"], verts=6, rot=(0.6, 0.0, 0.0), parent=b)
        cylinder(0.131, 0.034, (0, 0, 0.79), d["belt"], verts=20, parent=b)  # waist belt
        box((0.012, 0.04, 0.034), (0.132, 0, 0.79), k["brass"], parent=b)
        box((0.07, 0.04, 0.1), (0.03, -0.145, 0.72), u["black_leather"], parent=b)  # holster
        box((0.074, 0.044, 0.03), (0.03, -0.146, 0.77), u["black_leather"], parent=b)
        self.sheath = _scabbard(u, d, self.root, *self.SCABBARD, belt=(0.79, 0.132), sling=d["belt"])
        _sabre(k, u, self.sheath, blade=False)

    def _hat(self, m):
        b, h, k, u, d, team = self.body, self.HEAD, self.kit, self.uniform, self.dress, m["team"]
        # The kepi: a stiff crown over a dark band, leaning forward so its
        # top slopes down to the front, a short flat leather peak, and the
        # chin strap worn up over the band.
        cx, n = -0.012, 28

        def loop(r, z, slope, ahead=0.0):
            """A ring round the head at height z, `slope` lower in front
            and higher behind, `ahead` forward."""
            return [(cx + ahead + r * math.cos(a), r * math.sin(a), z - slope * math.cos(a)) for a in (2 * math.pi * i / n for i in range(n))]

        band = MeshBuilder("kepi_band")
        band.loft([loop(0.093, h + 0.03, 0.008), loop(0.094, h + 0.068, 0.008)], d["breeches"], smooth=True)
        band.finish(parent=b)
        crown = MeshBuilder("kepi_crown")
        crown.loft([loop(0.092, h + 0.066, 0.008), loop(0.087, h + 0.1, 0.013, 0.005), loop(0.08, h + 0.12, 0.02, 0.011)], team, smooth=True)
        crown.finish(parent=b)
        ring(0.094, 0.0035, (cx, 0, h + 0.068), u["pipeclay"], rot=(0, 0.085, 0), segments=28, parent=b)  # piping
        ring(0.08, 0.0035, (cx + 0.011, 0, h + 0.12), u["pipeclay"], rot=(0, 0.245, 0), segments=28, parent=b)
        peak = MeshBuilder("peak")
        peak.loft(
            [
                [(0.074, -0.068, h + 0.02), (0.074, 0.068, h + 0.02), (0.074, 0.068, h + 0.028), (0.074, -0.068, h + 0.028)],
                [(0.128, -0.05, h + 0.008), (0.128, 0.05, h + 0.008), (0.128, 0.05, h + 0.014), (0.128, -0.05, h + 0.014)],
            ],
            u["black_leather"],
        )
        peak.finish(parent=b)
        box((0.006, 0.12, 0.008), (0.083, 0, h + 0.034), u["black_leather"], parent=b, bevel=False)  # chin strap
        box((0.006, 0.026, 0.028), (0.082, 0, h + 0.088), k["brass"], rot=(0, 0.2, 0), parent=b, bevel=False)  # badge
        for side in (-1, 1):
            sphere(0.008, (cx, 0.094 * side, h + 0.036), k["brass"], subdiv=1, parent=b)

    def _legs(self, m):
        d = self.dress
        self._riding_legs(d["breeches"], d["riding_boot"], self.uniform["black_leather"], self.kit["steel"], over_knee=False)

    def _bracer(self, m, elbow, side):
        cylinder(0.03, 0.2, (0, 0, -0.1), m["team"], verts=12, radius_top=0.036, parent=elbow)  # sleeve
        cylinder(0.032, 0.035, (0, 0, -0.19), self.dress["breeches"], verts=12, parent=elbow)  # cuff

    def _tool(self, m):
        k, u, d = self.kit, self.uniform, self.dress
        self.tool = []
        # The carbine: a pivot for the right hand and the gun on it, slid
        # along it to where the hand grips (as the spear it stands in for).
        self.spear = empty("carbine", parent=self.body)
        self.shaft = empty("gun", parent=self.spear)
        carbine(k, u, self.shaft, self.CARBINE)
        # The shot: a flash at the muzzle on the frame it fires, and the
        # smoke it leaves hanging there (in the rider's frame).
        self.flash = _muzzle_flash(d, self.shaft, (self.CARBINE + 0.004, 0, 0.018))
        self.smoke = [_puff(d, self.root, seed) for seed in range(5)]
        # Slung across the back for rowing, butt at the right hip.
        self.back_shield = empty("slung", (-0.165, -0.14, 0.66), parent=self.body)
        self.back_shield.rotation_euler = (0.0, -1.083, 1.743)
        carbine(k, u, self.back_shield, self.CARBINE)
        self.shield = None
        self.carried = [self.spear, self.sheath]

    def _weapons(self, shown):
        for obj in self.carried:
            _show(obj, shown)
        _show(self.back_shield, not shown)

    # The shot, one key per frame: the body's lean and turn, the butt (body
    # coordinates), the carbine's pitch and yaw (root coordinates), where
    # along it the right hand holds it (the wrist of the stock, or the
    # breech), and how far that hand has gone to the cartridges on the
    # bandolier. The left hand stays under the fore-end.
    SHOT_AIM = {"lean": 0.17, "turn": -0.32, "butt": POCKET, "pitch": 0.03, "yaw": 0.05, "at": 0.21, "pouch": 0.0}
    SHOT_KICK = {"lean": 0.1, "turn": -0.35, "butt": (0.085, -0.11, 1.215), "pitch": -0.15, "yaw": 0.07, "at": 0.21, "pouch": 0.0}
    SHOT_LOWER = {"lean": 0.12, "turn": -0.26, "butt": (0.11, -0.125, 1.05), "pitch": -0.42, "yaw": 0.18, "at": 0.21, "pouch": 0.0}
    SHOT_OPEN = {"lean": 0.14, "turn": -0.2, "butt": (0.12, -0.13, 0.92), "pitch": -0.6, "yaw": 0.32, "at": 0.31, "pouch": 0.0}
    SHOT_FETCH = {**SHOT_OPEN, "lean": 0.15, "pouch": 1.0}
    SHOT_CLOSE = {**SHOT_OPEN, "pitch": -0.58, "yaw": 0.3}
    SHOT_RAISE = {"lean": 0.15, "turn": -0.28, "butt": (0.1, -0.115, 1.1), "pitch": -0.2, "yaw": 0.12, "at": 0.21, "pouch": 0.0}
    SHOT = (
        (0.0, SHOT_AIM),  # fires: the flash
        (0.125, SHOT_KICK),  # the kick, smoke leaving the muzzle
        (0.25, SHOT_LOWER),  # coming down, the smoke drifting off
        (0.375, SHOT_OPEN),  # opens the breech
        (0.5, SHOT_FETCH),  # a cartridge from the bandolier
        (0.625, SHOT_CLOSE),  # in, and the breech closed
        (0.75, SHOT_RAISE),
        (0.875, SHOT_AIM),  # aimed again: the frame the game holds
    )
    CARTRIDGES = (0.16, 0.0, 0.95)  # where the right hand takes one (body coordinates)

    def _shot_pose(self, t):
        """Pose the shot at t. Returns the muzzle and the barrel's direction
        (rider root coordinates)."""
        k = _keys(self.SHOT, t)
        self._seat(k["lean"], k["turn"])
        pitch, yaw = k["pitch"], k["yaw"]
        along = Euler((0, pitch, yaw)).to_matrix() @ Vector((1, 0, 0))
        butt = self.body.matrix_basis @ Vector(k["butt"])
        # The carbine, by its butt; the left hand under the fore-end holds it.
        self.spear.location = self._local(butt + along * self.GRIP)
        self.spear.rotation_euler = self._turn((0, pitch, yaw))
        self.shaft.location = (-self.GRIP, 0, 0)
        left = butt + along * (self.GRIP + self.FORE)
        self._ik(1, left, left + Vector((-0.25, 0.4, -0.35)))
        right = (butt + along * k["at"]).lerp(self.body.matrix_basis @ Vector(self.CARTRIDGES), k["pouch"])
        self._ik(-1, right, right + Vector((-0.15, -0.6, -0.1)))
        muzzle = self.body.matrix_basis @ self.spear.matrix_basis @ self.shaft.matrix_basis @ Vector((self.CARBINE, 0, 0.018))
        return muzzle, along

    # The smoke's balls: how far along the shot from the muzzle, off to the
    # side and up, and how big, as the smoke leaves the barrel.
    PUFFS = ((0.01, 0.0, 0.0, 0.024), (0.06, 0.012, 0.008, 0.027), (0.12, -0.01, 0.005, 0.03), (0.18, 0.008, 0.014, 0.032), (0.24, -0.005, 0.02, 0.028))

    def _shoot(self, t):
        a = (t % 1.0) - self.FIRE
        smoke = self.FLASH <= a < self.SMOKE
        if smoke:
            muzzle, along = self._shot_pose(self.FIRE)
        self._shot_pose(t)
        _show(self.flash, 0.0 <= a < self.FLASH)
        for i, ((dist, dy, dz, r), puff) in enumerate(zip(self.PUFFS, self.smoke)):
            shown = smoke and not (i == 0 and a > 0.2)
            _show(puff, shown)
            if shown:
                grow = 1.0 + 3.0 * a
                puff.location = muzzle + along * (dist * (1.0 + 1.5 * a)) + Vector((0.0, dy * grow, dz * grow + 0.3 * a))
                puff.scale = (r * grow,) * 3

    def pose(self, anim, t):
        self._straighten()
        army.Citizen.pose(self, anim, t)  # the boat, and rowing
        self._weapons(anim != "row")
        _show(self.flash, False)
        for puff in self.smoke:
            _show(puff, False)
        self.holding_reins = False
        if anim == "row":
            return
        self._unbend_knees()
        if anim == "attack":
            self._shoot(t)
            return
        s = math.sin(2 * math.pi * t)
        bob = 0.004 * s if anim == "idle" else 0.012 * math.cos(4 * math.pi * t)
        self._seat(0.04 if anim == "idle" else 0.08, 0.0, bob)
        (x, y, z), pitch, yaw = self.REST
        self._spear_at((x, y, z + bob), pitch, yaw, self.GRIP, pole=(-0.3, -0.55, 0.5))
        self._bridle(bob)


# Horsemen ----------------------------------------------------------------------


class _Horseman(army.Mounted):
    """A rider of this era on a horse in a coat of its own (`COAT`, a key
    of `mounted_mats`), the reins running to his hand."""

    COAT = "coat_black"

    def __init__(self, culture="european"):
        d = mounted_mats()
        self.root = empty("mounted")
        self.horse = army.Horse(parent=self.root, coat="bay")
        _recoat(self.horse, d[self.COAT])
        _pack(self.horse, d, uniform_mats())
        self.rider = self.RIDER(mounted=True)

    def _pose_horse(self, anim, t):
        self.horse.pose(anim, t)

    def pose(self, anim, t):
        if anim == "row":
            return super().pose(anim, t)
        horse, rider = self.horse, self.rider
        horse.show(True)
        rider.root.parent = horse.body
        rider.root.location = (self.SEAT[0], 0, self.SEAT[1] - rider.HIP_Z)
        rider.mounted = True
        self._pose_horse(anim, t)
        rider.pose(anim, t)
        horse.place_reins(rider.rein_hands())


class Cuirassier(_Horseman):
    """A cuirassier with his sabre on a black horse."""

    RIDER = CuirassierRider
    COAT = "coat_black"


class Dragoon(_Horseman):
    """A dragoon with his carbine on a dark bay. The horse stands while he
    shoots, and throws its head up after the report."""

    RIDER = DragoonRider
    COAT = "coat_dark_bay"

    def _pose_horse(self, anim, t):
        if anim != "attack":
            return self.horse.pose(anim, t)
        self.horse.pose("idle", t)
        a = (t % 1.0) - DragoonRider.FIRE
        start = math.sin(math.pi * _clamp(a / 0.3, 0.0, 1.0)) if a >= 0.0 else 0.0
        neck, head = self.horse.neck.rotation_euler, self.horse.head.rotation_euler
        self.horse.neck.rotation_euler = (0, neck[1] - 0.12 * start, 0.08 * start)
        self.horse.head.rotation_euler = (0, head[1] + 0.1 * start, 0)


UNITS = {"cavalry": Cuirassier, "mounted_archer": Dragoon}
