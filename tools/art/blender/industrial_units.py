"""The Industrial era's units (tier 3 of each line, about 1850-1910): one
look for every culture, in the team colour. `UNITS` maps each line's sheet
to its rig; `render_all` renders it as `<sheet>_industrial`. A line this
module doesn't list keeps its plain look in the Industrial era. See
`render_all.py`, "Eras".

- `Fusilier` (infantry): a line infantryman with a bayonet on his musket.
- `Rifleman` (archer): a skirmisher with a breech-loading rifle, who kneels
  to fire.
- `Explorer` (scout): a traveller in a pith helmet and a khaki field
  jacket, with field glasses.
"""

import math

from mathutils import Vector

import army
import models
from army import _show
from kit import MeshBuilder, box, cylinder, empty, paint, ring, solid_emission, sphere


def uniform_mats():
    """What the era's soldiers wear and carry, under names of their own
    (`kit.paint` keeps one material per name)."""
    return {
        "felt": paint("ind_shako_felt", (0.1, 0.1, 0.11), (0.05, 0.05, 0.06), scale=10),
        "pipeclay": paint("ind_pipeclay", (0.93, 0.92, 0.88), (0.78, 0.77, 0.72), scale=10),
        "trousers": paint("ind_trousers", (0.17, 0.18, 0.22), (0.1, 0.1, 0.13), scale=8),
        "stock": paint("ind_gunstock", (0.42, 0.24, 0.12), (0.28, 0.15, 0.07), scale=12, roughness=0.5),
        "barrel": paint("ind_gun_barrel", (0.3, 0.31, 0.33), (0.16, 0.17, 0.18), roughness=0.35, metallic=0.7),
        "black_leather": paint("ind_black_leather", (0.08, 0.07, 0.07), (0.03, 0.03, 0.03), roughness=0.4),
    }


def musket(k, u, parent, length=1.12, bayonet=0.34):
    """A rifled musket along +X from its butt at the pivot: a wooden stock
    and fore-end, a steel barrel with bands, a lock, a sling, and a socket
    bayonet. Returns the muzzle's distance from the butt."""
    stock = MeshBuilder("stock")
    stock.loft(
        [
            [(0.0, 0.018, -0.05), (0.0, 0.018, 0.02), (0.0, -0.018, 0.02), (0.0, -0.018, -0.05)],
            [(0.3, 0.016, -0.026), (0.3, 0.016, 0.016), (0.3, -0.016, 0.016), (0.3, -0.016, -0.026)],
            [(0.34, 0.014, -0.016), (0.34, 0.014, 0.014), (0.34, -0.014, 0.014), (0.34, -0.014, -0.016)],
            [(length - 0.06, 0.012, -0.012), (length - 0.06, 0.012, 0.01), (length - 0.06, -0.012, 0.01), (length - 0.06, -0.012, -0.012)],
        ],
        u["stock"],
    )
    stock.finish(parent=parent)
    cylinder(0.009, length - 0.3, (0.3 + (length - 0.3) / 2, 0, 0.018), u["barrel"], verts=8, rot=(0, math.pi / 2, 0), parent=parent)
    for x in (0.5, 0.72, length - 0.08):
        ring(0.016, 0.004, (x, 0, 0.006), k["brass"], rot=(0, math.pi / 2, 0), segments=10, parent=parent)
    box((0.07, 0.012, 0.03), (0.34, -0.018, 0.01), u["barrel"], parent=parent)  # lock
    box((0.03, 0.004, 0.03), (0.33, 0, -0.04), u["barrel"], parent=parent, bevel=False)  # trigger guard
    box((length * 0.55, 0.006, 0.012), (0.42, 0.016, -0.07), u["pipeclay"], parent=parent, bevel=False)  # sling
    # The bayonet: a socket on the muzzle and a triangular blade.
    cylinder(0.013, 0.06, (length + 0.01, 0, 0.018), u["barrel"], verts=8, rot=(0, math.pi / 2, 0), parent=parent)
    blade = MeshBuilder("bayonet")
    x0, x1 = length + 0.03, length + bayonet
    blade.loft(
        [
            [(x0, 0.004, -0.004), (x0, 0.004, 0.012), (x0, -0.004, 0.012), (x0, -0.004, -0.004)],
            [(x1, 0.001, 0.0), (x1, 0.001, 0.001), (x1, -0.001, 0.001), (x1, -0.001, 0.0)],
        ],
        k["edge"],
    )
    blade.finish(loc=(0, 0, 0.032), parent=parent)
    return length


class Fusilier(army.Infantry):
    """A line infantryman: a team-coloured coatee with pipeclayed
    crossbelts, a cartridge box and brass buttons, dark trousers, a black
    shako with a brass plate and a team pompom, and a rifled musket with a
    fixed bayonet. He stands at the order, carries it at the slope, and one
    loop of `attack` is one bayonet thrust with both hands on the musket.
    Rowing, the musket is slung across his back."""

    MUSKET = 1.12 + 0.34
    GRIP_REST = 0.74  # the right hand on the barrel, the butt by the foot
    GRIP_FIGHT = 0.36  # the right hand at the wrist of the stock
    FORE = 0.29  # the left hand, this far up the musket from the right

    def __init__(self, culture="european", mounted=False):
        self.uniform = uniform_mats()
        super().__init__(culture, mounted)

    def _torso(self, m):
        b, team, k, u = self.body, m["team"], self.kit, self.uniform
        cylinder(0.138, 0.16, (0, 0, 0.7), team, verts=20, radius_top=0.126, parent=b)  # skirts
        cylinder(0.126, 0.34, (0, 0, 0.93), team, verts=20, radius_top=0.114, parent=b)  # coatee
        sphere(0.118, (0, 0, 1.055), team, scale=(0.84, 1.42, 0.45), parent=b)  # shoulders
        # Turnbacks: the tails behind, faced with pipeclay.
        for side in (-1, 1):
            box((0.05, 0.07, 0.2), (-0.12, 0.06 * side, 0.66), team, rot=(0.1 * side, 0.12, 0), parent=b)
            box((0.012, 0.05, 0.16), (-0.146, 0.06 * side, 0.67), u["pipeclay"], rot=(0.1 * side, 0.12, 0), parent=b)
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        cylinder(0.046, 0.05, (0, 0, 1.13), u["black_leather"], verts=12, parent=b)  # stock collar
        for z in (0.84, 0.9, 0.96, 1.02):  # brass buttons down the front
            sphere(0.011, (0.122 - (z - 0.76) * 0.03, 0.0, z), k["brass"], subdiv=1, parent=b)
        cylinder(0.13, 0.04, (0, 0, 0.8), u["pipeclay"], verts=20, parent=b)  # waist belt
        box((0.012, 0.04, 0.03), (0.13, 0, 0.8), k["brass"], parent=b)
        # Crossbelts over both shoulders, crossing on the chest at a brass
        # plate, to the cartridge box behind and the bayonet scabbard.
        for side in (-1, 1):
            box((0.012, 0.03, 0.34), (0.118, 0.0, 0.94), u["pipeclay"], rot=(0.62 * side, 0, 0), parent=b)
            box((0.012, 0.03, 0.34), (-0.118, 0.0, 0.94), u["pipeclay"], rot=(0.62 * side, 0, 0), parent=b)
        box((0.012, 0.036, 0.036), (0.128, 0, 0.95), k["brass"], parent=b)
        box((0.07, 0.15, 0.1), (-0.14, 0.04, 0.82), u["black_leather"], parent=b)  # cartridge box
        sheath = empty("scabbard", (-0.03, 0.14, 0.7), parent=b)
        sheath.rotation_euler = (0.1, 0.35, 0)
        cylinder(0.012, 0.22, (0, 0, -0.04), u["black_leather"], verts=8, parent=sheath)

    def _hat(self, m):
        b, h, k, u, team = self.body, self.HEAD, self.kit, self.uniform, m["team"]
        cylinder(0.088, 0.15, (-0.008, 0, h + 0.1), u["felt"], verts=20, radius_top=0.096, parent=b)  # the shako
        cylinder(0.096, 0.012, (-0.008, 0, h + 0.18), u["felt"], verts=20, parent=b)  # its crown
        ring(0.09, 0.006, (-0.008, 0, h + 0.035), u["black_leather"], parent=b)
        peak = MeshBuilder("peak")
        peak.loft(
            [
                [(0.07, -0.07, h + 0.03), (0.07, 0.07, h + 0.03), (0.07, 0.07, h + 0.04), (0.07, -0.07, h + 0.04)],
                [(0.14, -0.055, h + 0.005), (0.14, 0.055, h + 0.005), (0.14, 0.055, h + 0.014), (0.14, -0.055, h + 0.014)],
            ],
            u["black_leather"],
        )
        peak.finish(parent=b)
        box((0.01, 0.06, 0.07), (0.088, 0, h + 0.1), k["brass"], parent=b)  # plate
        sphere(0.028, (0.07, 0, h + 0.21), team, scale=(1, 1, 1.2), parent=b)  # pompom
        cylinder(0.004, 0.11, (0.04, 0, h - 0.02), k["brass"], verts=4, rot=(0.0, 0.3, 0), parent=b)  # chin scales

    def _legs(self, m):
        super()._legs({**m, "trousers": self.uniform["trousers"], "leather": self.uniform["black_leather"]})

    def _sleeve(self, m):
        return m["team"]

    def _bracer(self, m, elbow, side):
        ring(0.035, 0.012, (0, 0, -0.018), self.uniform["pipeclay"], parent=elbow)  # cuff

    def _tool(self, m):
        k, u = self.kit, self.uniform
        self.tool = []
        # The musket: a pivot for the hand and the gun on it, slid along to
        # change the grip, like the spear it stands in for.
        self.spear = empty("musket", parent=self.body)
        self.shaft = empty("gun", parent=self.spear)
        musket(k, u, self.shaft)
        # Slung across the back for rowing.
        self.back_shield = empty("slung", (-0.16, -0.2, 0.6), parent=self.body)
        self.back_shield.rotation_euler = _along((-0.05, 0.62, 0.6))
        musket(k, u, self.back_shield)
        self.shield = None
        self.carried = [self.spear]

    def _weapons(self, shown):
        _show(self.spear, shown)
        _show(self.back_shield, not shown)

    def pose(self, anim, t):
        self._straighten()
        army.Citizen.pose(self, anim, t)  # the boat, and rowing
        self._weapons(anim != "row")
        if anim == "row":
            return
        self._unbend_knees()
        s = math.sin(2 * math.pi * t)
        if anim == "idle":
            # At the order: upright by the right foot.
            self._set_legs(0.0, 0.0)
            self._set_body(0.004 * s)
            self._spear_at((.08, -.2, .72 + .004*s), -1.5, 0, self.GRIP_REST, pole=(-.3, -.55, .3))
        elif anim == "walk":
            # At the slope: on the left shoulder, butt forward in the hand.
            swing = math.radians(26) * s
            self._set_legs(swing, -swing)
            bob = 0.03 * abs(math.cos(2 * math.pi * t))
            self._set_body(bob, math.radians(4))
            self._ik(1, (0.12, 0.2, 0.86 + bob), (0.0, 0.6, 0.5))
            self.spear.location = self._local((0.12, 0.2, 0.86 + bob))
            self.spear.rotation_euler = self._turn((0, -2.1, 0.12))
            self.shaft.location = (-0.12, 0, 0)
            self._ik(-1, (0.06 - 0.06 * s, -0.22, 0.66 + bob), (-0.3, -0.5, 0.3))
        elif anim == "attack":
            # Drive the bayonet from the rear boot. The left shoulder leads
            # throughout, so the support hand can stay on the same band.
            k = army._melee_keys([
                (0, dict(body=(.601, 0, .071, -.44), hand=(.106, -.213, .841, -.223, .215))),
                (4/18, dict(body=(.561, -.085, -.035, -.65), hand=(-.082, -.269, .771, -.272, .301))),
                (6/18, dict(body=(.545, -.033, .106, -.61), hand=(.043, -.258, .784, -.164, .221))),
                (9/18, dict(body=(.526, .122, .307, -.47), hand=(.373, -.226, .884, -.085, .182))),
                (10/18, dict(body=(.521, .128, .321, -.453), hand=(.36, -.222, .883, -.064, .187))),
                (12/18, dict(body=(.544, .066, .201, -.405), hand=(.214, -.216, .829, -.025, .195))),
                (15/18, dict(body=(.577, -.018, .05, -.501), hand=(.066, -.22, .803, -.153, .241))),
            ], t)
            hip, shift, lean, turn = k["body"]
            self._sit(hip, lean, turn)
            self.body.location.x += shift
            for i, foot in enumerate((-.21, .24)):
                leg = self.legs[i]
                leg.location = (shift, (-.095, .095)[i], hip)
                thigh, knee = self._leg_to(foot-shift, -hip)
                leg.rotation_euler = (0, thigh, 0)
                self.knees[i].rotation_euler = (0, knee, 0)
            if hasattr(self, "head"):
                self.head.rotation_euler = (0, -.82*lean, -.87*turn)
            x, y, z, pitch, yaw = k["hand"]
            self._hold(self.spear, self._local((x, y, z)), (0, pitch, yaw))
            axis = self.spear.matrix_basis.to_3x3().col[0]
            left = self.body.matrix_basis @ (self.spear.location + self.FORE*axis)
            self._ik(-1, (x, y, z), (-.14, -.91, .84), axis, upper_roll=-.85)
            self._ik(1, left, (.57, .48, .51), axis, upper_roll=.85)
            self.shaft.location.x = -self.GRIP_FIGHT


# Shared pieces -----------------------------------------------------------------


def _emission(name, colour, strength):
    """A glowing material, `strength` times as bright as `solid_emission`'s."""
    mat = solid_emission(name, colour)
    node = next(n for n in mat.node_tree.nodes if n.type == "EMISSION")
    node.inputs["Strength"].default_value = strength
    return mat


def _no_shadow(obj):
    """Cast no shadow: light and smoke, not solid things."""
    for o in (obj, *obj.children_recursive):
        if hasattr(o, "visible_shadow"):
            o.visible_shadow = False


def _along(d):
    """The turn (0, pitch, yaw) that points a thing built along +X along `d`."""
    d = Vector(d).normalized()
    return (0.0, -math.asin(max(-1.0, min(1.0, d.z))), math.atan2(d.y, d.x))


def _brim(name, mat, parent, cx, z, inner, outer, drop, thickness=0.012, segs=32):
    """A hat's brim round (cx, 0, z): from `inner` out to `outer(a)`, its
    edge `drop(a)` below the inside (negative turns it up), `a` the angle
    from the front (+X) toward the left (+Y)."""
    mb = MeshBuilder(name)

    def edge(a):
        ro, dz = outer(a), drop(a)
        c, s = math.cos(a), math.sin(a)
        lo_in = Vector((cx + inner * c, inner * s, z))
        lo_out = Vector((cx + ro * c, ro * s, z - dz))
        # Thickness across the sheet, so a brim turned up stays as thick.
        dr, dzz = ro - inner, -dz
        n = Vector((-dzz * c, -dzz * s, dr))
        n.normalize()
        return lo_in, lo_out, lo_in + n * thickness, lo_out + n * thickness

    for i in range(segs):
        a0, a1 = 2 * math.pi * i / segs, 2 * math.pi * (i + 1) / segs
        i0, o0, i0t, o0t = edge(a0)
        i1, o1, i1t, o1t = edge(a1)
        mb.hexa([i0, o0, o1, i1, i0t, o0t, o1t, i1t], mat)
    return mb.finish(parent=parent)


def _dome(name, mat, parent, cx, z0, radius, height, stretch=1.0, segs=20, rings=8, power=2.2):
    """A rounded dome from a ring at height z0 up to its crown, longer front
    to back by `stretch` (a helmet's shell)."""
    mb = MeshBuilder(name)
    loops = []
    for j in range(rings + 1):
        u = j / rings
        r = max(0.004, radius * (1.0 - u**power) ** (1.0 / power))
        loops.append([(cx + stretch * r * math.cos(2 * math.pi * i / segs), r * math.sin(2 * math.pi * i / segs), z0 + height * u) for i in range(segs)])
    mb.loft(loops, mat, smooth=True)
    return mb.finish(parent=parent)


RIFLE = 0.98  # butt plate to muzzle


def rifle(k, u, parent, length=RIFLE):
    """A breech-loading rifle along +X from its butt at the pivot: a wooden
    butt and fore-end, a blued barrel held by two bands, a receiver whose
    bolt slides back (an empty, returned), sights, a trigger guard and a
    leather sling. Returns the bolt and the muzzle's point."""
    stock = MeshBuilder("rifle_stock")
    butt = [(0.0, -0.064, 0.016, 0.021), (0.06, -0.058, 0.019, 0.02), (0.2, -0.034, 0.016, 0.016), (0.25, -0.032, 0.013, 0.014), (0.3, -0.018, 0.012, 0.015)]
    stock.loft([[(x, w, z0), (x, w, z1), (x, -w, z1), (x, -w, z0)] for x, z0, z1, w in butt], u["stock"])
    fore = [(0.4, -0.02, 0.016, 0.016), (0.62, -0.016, 0.016, 0.015), (length - 0.1, -0.008, 0.014, 0.012)]
    stock.loft([[(x, w, z0), (x, w, z1), (x, -w, z1), (x, -w, z0)] for x, z0, z1, w in fore], u["stock"])
    stock.finish(parent=parent)
    steel = u["barrel"]
    box((0.008, 0.044, 0.082), (0.003, 0, -0.024), steel, parent=parent, bevel=False)  # butt plate
    cylinder(0.0095, length - 0.36, (0.36 + (length - 0.36) / 2, 0, 0.02), steel, verts=8, rot=(0, math.pi / 2, 0), parent=parent)
    box((0.13, 0.032, 0.04), (0.345, 0, 0.01), steel, parent=parent)  # receiver
    box((0.05, 0.006, 0.024), (0.3, 0, -0.03), steel, parent=parent, bevel=False)  # trigger guard
    for x in (0.6, length - 0.13):
        ring(0.024, 0.004, (x, 0, 0.007), steel, rot=(0, math.pi / 2, 0), segments=10, parent=parent)
    box((0.035, 0.014, 0.012), (0.46, 0, 0.032), steel, parent=parent)  # rear sight
    box((0.01, 0.004, 0.012), (length - 0.012, 0, 0.034), steel, parent=parent, bevel=False)  # front sight
    sling = MeshBuilder("sling")
    sling.tube([(0.12, 0, -0.05), (0.38, 0, -0.085), (0.64, 0, -0.03)], 0.0055, k["strap"], sides=4)
    sling.finish(parent=parent)
    # The bolt, its handle out to the right with a round knob.
    bolt = empty("bolt", (0.3, 0, 0.026), parent=parent)
    cylinder(0.009, 0.08, (0, 0, 0), steel, verts=8, rot=(0, math.pi / 2, 0), parent=bolt)
    cylinder(0.0055, 0.05, (-0.025, -0.028, -0.006), steel, verts=6, rot=(math.pi / 2, 0, 0), parent=bolt)
    sphere(0.011, (-0.025, -0.056, -0.01), steel, subdiv=1, parent=bolt)
    return bolt, Vector((length + 0.004, 0, 0.02))


def _muzzle_flash(parent, muzzle):
    """The flash of a shot at the muzzle, along +X: a hot yellow core in a
    tongue of orange fire, with short jets out to the sides."""
    core = _emission("indfoot_flash_core", (1.0, 0.82, 0.4), 1.6)
    fire = _emission("indfoot_flash_fire", (1.0, 0.36, 0.04), 1.0)
    f = empty("flash", muzzle, parent=parent)
    sphere(0.068, (0.11, 0, 0), fire, scale=(1.9, 0.8, 0.8), subdiv=2, parent=f)
    sphere(0.04, (0.06, 0, 0), core, scale=(1.7, 0.85, 0.85), subdiv=2, parent=f)
    for a in (0.4, 2.0, 3.6, 5.2):
        out = Vector((0.5, math.cos(a), math.sin(a))).normalized()
        jet = cylinder(0.02, 0.09, Vector((0.015, 0, 0)) + out * 0.045, fire, verts=6, radius_top=0.0, parent=f)
        jet.rotation_euler = out.to_track_quat("Z", "Y").to_euler()
    _no_shadow(f)
    return f


# The Rifleman ------------------------------------------------------------------


def rifleman_mats():
    return {
        "felt": paint("indfoot_slouch_felt", (0.25, 0.22, 0.18), (0.15, 0.13, 0.1), scale=10),
        "facing": paint("indfoot_facing", (0.13, 0.15, 0.13), (0.07, 0.08, 0.07), scale=8),
        "trousers": paint("indfoot_rifle_trousers", (0.3, 0.29, 0.27), (0.19, 0.18, 0.17), scale=8),
        "leather": paint("indfoot_brown_leather", (0.36, 0.22, 0.12), (0.22, 0.13, 0.07), scale=10, roughness=0.55),
        "canvas": paint("indfoot_canvas", (0.72, 0.67, 0.54), (0.55, 0.5, 0.38), scale=12),
        "smoke": paint("indfoot_smoke", (0.56, 0.56, 0.55), (0.42, 0.42, 0.42), scale=4, roughness=1.0),
    }


# Smoke after a shot: (how far along the barrel from the muzzle, out to the
# side, up, radius), a frame after it; they spread and grow a frame later.
PUFFS = [(0.02, 0.0, 0.0, 0.042), (0.08, 0.02, 0.012, 0.048), (0.14, -0.012, 0.02, 0.042), (0.05, -0.026, 0.03, 0.036), (0.11, 0.03, -0.006, 0.034), (0.18, 0.0, 0.03, 0.032)]


# The rifle recoils against the shoulder before the barrel tips up to load.
# The right hand reaches the knob *before* it moves, leaves the bolt open
# while fetching a round, and stays with it until the breech is closed.
# Body lean and twist, butt in body space, pitch and yaw in root space,
# then bolt travel, weight on the bolt handle and weight on the pouch.
_AIM = dict(body=(.18, -.52), butt=(.068, -.104, 1.108), aim=(-.03, 0), load=(0, 0, 0))
SHOT = [
    (0, _AIM),
    (1/18, dict(body=(.126, -.545), butt=(.044, -.108, 1.116), aim=(-.112, .014), load=(0, 0, 0))),
    (2/18, dict(body=(.091, -.553), butt=(.056, -.111, 1.12), aim=(-.148, .022), load=(0, 0, 0))),
    (4/18, dict(body=(.125, -.49), butt=(.076, -.147, .97), aim=(-.31, .169), load=(0, 1, 0))),
    (6/18, dict(body=(.164, -.443), butt=(.045, -.17, .844), aim=(-.473, .343), load=(.065, 1, 0))),
    (9/18, dict(body=(.232, -.398), butt=(.052, -.173, .809), aim=(-.512, .381), load=(.065, 0, 1))),
    (11/18, dict(body=(.204, -.406), butt=(.054, -.168, .843), aim=(-.481, .363), load=(.065, 1, 0))),
    (13/18, dict(body=(.166, -.441), butt=(.079, -.157, .902), aim=(-.405, .279), load=(0, 1, 0))),
    (15/18, dict(body=(.158, -.501), butt=(.081, -.12, 1.044), aim=(-.178, .093), load=(0, 0, 0))),
    (17/18, dict(body=(.178, -.519), butt=(.069, -.105, 1.107), aim=(-.035, .002), load=(0, 0, 0))),
]


class Rifleman(army._Armed):
    """A rifleman, a skirmisher of the line that once had bows: a jacket in
    the team colour with dark facings, a slouch hat pinned up on the left
    with a team band, a brown belt with cartridge pouches, a haversack, and
    a breech-loading rifle with a bolt.

    He stands with the rifle across his body at the port, walks with it at
    the trail, and kneels to fire. The client plays `attack` once from each
    shot, when it sends the bullet off, and holds its last frame until the
    next: so the shot is the first frame (a muzzle flash), the smoke
    drifts off while the rifle kicks up and comes down,
    he works the bolt and loads a cartridge from a pouch, and the last frame
    is the aim again. Rowing, the rifle is slung across his back."""

    BUILDS = False
    GRIP = 0.25  # the right hand at the wrist of the stock, from the butt
    FORE = 0.56  # the left hand under the fore-end
    BALANCE = 0.44  # where it is held at the trail
    KNEEL = 0.37  # hip height, kneeling on the right knee
    SUPPORT = .416  # the first band of wood ahead of the receiver
    POUCH = (0.17, -0.085, 0.8)  # a cartridge pouch, in the body's frame

    def __init__(self, culture="european", mounted=False):
        self.uniform = uniform_mats()
        self.dress = rifleman_mats()
        super().__init__(culture, mounted)

    def _torso(self, m):
        b, team, k, d = self.body, m["team"], self.kit, self.dress
        cylinder(0.142, 0.15, (0, 0, 0.69), team, verts=20, radius_top=0.127, parent=b)  # skirts of the jacket
        cylinder(0.126, 0.34, (0, 0, 0.925), team, verts=20, radius_top=0.114, parent=b)  # jacket
        sphere(0.118, (0, 0, 1.055), team, scale=(0.84, 1.42, 0.45), parent=b)  # shoulders
        ring(0.141, 0.007, (0, 0, 0.618), d["facing"], parent=b)  # edging at the hem
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        cylinder(0.047, 0.045, (0, 0, 1.125), d["facing"], verts=14, parent=b)  # stand collar
        for z in (0.86, 0.92, 0.98, 1.04):  # buttons down the front
            sphere(0.01, (0.124 - (z - 0.76) * 0.03, 0.0, z), k["brass"], subdiv=1, parent=b)
        for side in (-1, 1):
            # Breast pockets with buttoned flaps, and dark shoulder straps.
            box((0.012, 0.056, 0.06), (0.117, 0.058 * side, 0.965), team, rot=(0, -0.08, 0), parent=b)
            box((0.016, 0.062, 0.022), (0.12, 0.058 * side, 0.998), d["facing"], rot=(0, -0.08, 0), parent=b)
            sphere(0.007, (0.129, 0.058 * side, 0.99), k["brass"], subdiv=1, parent=b)
            box((0.1, 0.034, 0.012), (-0.005, 0.112 * side, 1.094), d["facing"], rot=(0.42 * side, 0, 0), parent=b)
        # A brown belt with a brass buckle and four cartridge pouches.
        cylinder(0.132, 0.042, (0, 0, 0.8), d["leather"], verts=20, parent=b)
        box((0.012, 0.05, 0.046), (0.133, 0, 0.8), k["brass"], parent=b)
        for a in (-0.95, -0.45, 0.45, 0.95):
            x, y = 0.146 * math.cos(a), 0.146 * math.sin(a)
            box((0.04, 0.066, 0.06), (x, y, 0.79), d["leather"], rot=(0, 0, a), parent=b)
            box((0.046, 0.07, 0.022), (x + 0.003 * math.cos(a), y + 0.003 * math.sin(a), 0.816), d["leather"], rot=(0, 0, a), parent=b)
            sphere(0.006, (x + 0.024 * math.cos(a), y + 0.024 * math.sin(a), 0.8), k["brass"], subdiv=1, parent=b)
        # A haversack on the left hip, behind, on a strap from the right
        # shoulder.
        box((0.12, 0.05, 0.11), (-0.06, 0.135, 0.71), d["canvas"], rot=(0, 0, 0.35), parent=b)
        box((0.124, 0.054, 0.04), (-0.06, 0.137, 0.75), d["canvas"], rot=(0, 0, 0.35), parent=b)  # flap
        strap = MeshBuilder("haversack_strap")
        strap.tube([(0.0, -0.13, 1.1), (0.1, -0.08, 1.04), (0.128, 0.0, 0.94), (0.12, 0.08, 0.84), (0.04, 0.14, 0.76)], 0.008, d["canvas"], sides=5)
        strap.tube([(0.0, -0.13, 1.1), (-0.1, -0.08, 1.03), (-0.126, 0.0, 0.93), (-0.12, 0.08, 0.84), (-0.1, 0.13, 0.77)], 0.008, d["canvas"], sides=5)
        strap.finish(parent=b)

    def _hat(self, m):
        # A slouch hat: a dented felt crown with a team band, the brim
        # drooping a little all round and pinned up on the left with a
        # brass badge.
        b, h, d, k = self.body, self.HEAD, self.dress, self.kit
        cx = -0.008
        cylinder(0.097, 0.1, (cx, 0, h + 0.09), d["felt"], verts=20, radius_top=0.084, parent=b)
        sphere(0.084, (cx, 0, h + 0.14), d["felt"], scale=(1.0, 1.0, 0.3), parent=b)
        box((0.12, 0.012, 0.02), (cx, 0, h + 0.158), d["felt"], parent=b, bevel=False)  # the crease
        cylinder(0.099, 0.026, (cx, 0, h + 0.058), m["team"], verts=20, parent=b)  # band

        def up(a):
            return max(0.0, math.cos(a - math.pi / 2)) ** 3

        _brim("slouch_brim", d["felt"], b, cx, h + 0.045, 0.092, lambda a: 0.19 - 0.075 * up(a), lambda a: 0.02 * (1 - up(a)) - 0.13 * up(a))
        sphere(0.016, (cx + 0.01, 0.104, h + 0.1), k["brass"], scale=(1, 0.5, 1), parent=b)  # badge

    def _legs(self, m):
        super()._legs({**m, "trousers": self.dress["trousers"], "leather": self.uniform["black_leather"]})

    def _sleeve(self, m):
        return m["team"]

    def _bracer(self, m, elbow, side):
        ring(0.035, 0.012, (0, 0, -0.02), self.dress["facing"], parent=elbow)  # cuff

    def _tool(self, m):
        k, u = self.kit, self.uniform
        self.tool = []
        self.rifle = empty("rifle", parent=self.body)
        self.bolt, self.muzzle = rifle(k, u, self.rifle)
        self.flash = _muzzle_flash(self.rifle, self.muzzle)
        # Slung across the back for rowing, from the right hip up behind
        # the left shoulder.
        self.slung = empty("slung", (-0.155, -0.2, 0.62), parent=self.body)
        self.slung.rotation_euler = _along((-0.04, 0.6, 0.62))
        rifle(k, u, self.slung)
        # Smoke from the shot, placed in the root's frame (it stays where
        # the shot was as the rifle comes down).
        self.puffs = []
        for _ in PUFFS:
            puff = sphere(1.0, (0, 0, 0), self.dress["smoke"], subdiv=2, parent=self.root)
            _no_shadow(puff)
            self.puffs.append(puff)

    def _rifle_at(self, butt, pitch, yaw, bolt=0.0):
        """The rifle's butt at `butt`, turned (pitch, yaw) (root
        coordinates), the bolt drawn back `bolt`. Returns the rifle's frame
        in the root's coordinates."""
        self.rifle.location = self._local(butt)
        self.rifle.rotation_euler = self._turn((0, pitch, yaw))
        self.bolt.location = (0.3 - bolt, 0, 0.026)
        return self.body.matrix_basis @ self.rifle.matrix_basis

    def _hands(self, frame, right=None, fore=FORE):
        """The right hand at the wrist of the stock or at `right` (root
        coordinates), the left under the fore-end `fore` along it (or free,
        with None)."""
        hand = Vector(right) if right is not None else frame @ Vector((self.GRIP, 0, -0.035))
        self._ik(-1, hand, hand + Vector((-0.15, -0.42, -0.2)))
        if fore is not None:
            grip = frame @ Vector((fore, 0, -0.03))
            self._ik(1, grip, grip + Vector((-0.08, 0.25, -0.45)))

    def _place(self, butt, pitch, yaw, right=None, fore=FORE):
        self._hands(self._rifle_at(butt, pitch, yaw), right, fore)

    def _kneel(self, lean, twist):
        """Down on the right knee, the left foot forward, the body leaning
        and turned about the hips."""
        self._sit(self.KNEEL, lean, twist)
        self.legs[0].rotation_euler = (0, 0.18, 0)
        self.knees[0].rotation_euler = (0, 1.5, 0)  # shin back along the ground
        thigh, knee = self._leg_to(0.3, -self.KNEEL)
        self.legs[1].rotation_euler = (0, thigh, 0)
        self.knees[1].rotation_euler = (0, knee, 0)

    def _shoot(self, t):
        # Where the muzzle was at the shot, for the smoke.
        self._kneel(*_AIM["body"])
        frame = self._rifle_at(self.body.matrix_basis @ Vector(_AIM["butt"]), *_AIM["aim"])
        muzzle = frame @ self.muzzle
        ahead = frame.to_3x3().col[0]
        side = ahead.cross(Vector((0, 0, 1))).normalized()
        k = army._melee_keys(SHOT, t)
        self._kneel(*k["body"])
        bolt, handle, reload = k["load"]
        if hasattr(self, "head"):
            lean, twist = k["body"]
            self.head.rotation_euler = (-.086, -.79*lean + .22*handle + .39*reload, -.92*twist - .26*reload)
        frame = self._rifle_at(self.body.matrix_basis @ Vector(k["butt"]), *k["aim"], bolt)
        axis = self.rifle.matrix_basis.to_3x3().col[0]
        stock = frame @ Vector((self.GRIP, 0, -.012))
        knob = frame @ (self.bolt.matrix_basis @ Vector((-.025, -.056, -.01)))
        pouch = self.body.matrix_basis @ Vector(self.POUCH)
        right = stock*(1-handle-reload) + knob*handle + pouch*reload
        self._ik(-1, right, right + Vector((-.16, -.52, -.33)), axis)
        left = frame @ Vector((self.SUPPORT, 0, -.009))
        self._ik(1, left, left + Vector((-.09, .26, -.42)), axis)
        # Keep the smoke drifting at the original rate in the denser clip.
        pose = (t % 1.0) * 18
        age = pose * 8/18
        _show(self.flash, pose < 1)
        for puff, (along, out, up, r) in zip(self.puffs, PUFFS):
            shown = 1 <= pose < 6
            puff.hide_render = not shown
            if shown:
                puff.location = muzzle + ahead * (along * (0.7 + 0.5 * age)) + side * (out * age) + Vector((0, 0, up + 0.03 * age))
                puff.scale = (r * (0.55 + 0.45 * age),) * 3

    def pose(self, anim, t):
        self._straighten()
        super().pose(anim, t)  # the boat, and rowing
        _show(self.rifle, anim != "row")
        _show(self.slung, anim == "row")
        _show(self.flash, False)
        for puff in self.puffs:
            puff.hide_render = True
        if anim == "row":
            return
        self._unbend_knees()
        s = math.sin(2 * math.pi * t)
        if anim == "idle":
            # At the port: across the body, the butt by the right hip and
            # the muzzle up past the left shoulder.
            self._set_legs(0.0, 0.0, spread=0.01, roll=0.05)
            bob = 0.004 * s
            self._set_body(bob)
            self._place((0.12, -0.2, 0.64 + bob), -0.84 + 0.01 * s, 1.22)
        elif anim == "walk":
            # At the trail: in the right hand at the arm's length, level,
            # the muzzle forward; the left arm swinging.
            swing = math.radians(26) * s
            self._set_legs(swing, -swing)
            bob = 0.03 * abs(math.cos(2 * math.pi * t))
            self._set_body(bob, math.radians(4))
            hand = Vector((0.05 + 0.05 * s, -0.22, 0.6 + bob))
            pitch = -0.2
            along = Vector((math.cos(pitch), 0, -math.sin(pitch)))
            self._place(hand - along * self.BALANCE, pitch, 0.0, right=hand, fore=None)
            self._ik(1, (0.04 - 0.16 * s, 0.21, 0.62 + bob), (-0.3, 0.4, 0.8))
        elif anim == "attack":
            self._shoot(t)


# The Explorer -------------------------------------------------------------------


def explorer_mats():
    return {
        "khaki": paint("indfoot_khaki", (0.66, 0.58, 0.4), (0.5, 0.43, 0.28), scale=8),
        "breeches": paint("indfoot_breeches", (0.56, 0.49, 0.35), (0.42, 0.36, 0.24), scale=8),
        "puttee": paint("indfoot_puttee", (0.44, 0.4, 0.29), (0.32, 0.28, 0.19), scale=14),
        "boots": paint("indfoot_brown_boots", (0.3, 0.18, 0.1), (0.18, 0.1, 0.05), scale=8, roughness=0.5),
        "pith": paint("indfoot_pith", (0.9, 0.87, 0.77), (0.74, 0.7, 0.6), scale=6),
        "glasses": paint("indfoot_field_glasses", (0.08, 0.08, 0.08), (0.03, 0.03, 0.03), roughness=0.45),
        "satchel": paint("indfoot_satchel", (0.46, 0.3, 0.17), (0.3, 0.19, 0.1), scale=10, roughness=0.6),
        "button": paint("indfoot_horn_button", (0.3, 0.22, 0.14), (0.18, 0.12, 0.07)),
    }


class Explorer(models.Scout):
    """The scout of the Industrial era: an explorer in a pith helmet with a
    team puggaree, a khaki field jacket with patch pockets, a team
    neckerchief and a team sash at the waist, breeches, puttees and brown
    boots, field glasses on a strap round the neck and a leather satchel on
    the left hip. Like the scout, it rows and carries no tool."""

    def __init__(self, culture="european"):
        self.dress = explorer_mats()
        super().__init__(culture)

    def _torso(self, m):
        b, team, d, khaki = self.body, m["team"], self.dress, self.dress["khaki"]
        cylinder(0.142, 0.16, (0, 0, 0.68), khaki, verts=20, radius_top=0.126, parent=b)  # skirts of the jacket
        cylinder(0.124, 0.34, (0, 0, 0.92), khaki, verts=20, radius_top=0.113, parent=b)  # jacket
        sphere(0.118, (0, 0, 1.055), khaki, scale=(0.82, 1.42, 0.43), parent=b)  # shoulders
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        ring(0.05, 0.014, (0, 0, 1.105), khaki, parent=b)  # turned-down collar
        for side in (-1, 1):
            box((0.012, 0.03, 0.04), (0.052, 0.03 * side, 1.09), khaki, rot=(0.5 * side, 0.6, 0), parent=b)  # collar points
            # Patch pockets: on the breast with flaps, and on the skirts.
            box((0.012, 0.054, 0.06), (0.116, 0.06 * side, 0.955), khaki, rot=(0, -0.08, 0), parent=b)
            box((0.016, 0.058, 0.02), (0.12, 0.06 * side, 0.987), khaki, rot=(0, -0.08, 0), parent=b)
            a = 0.5 * side
            box((0.012, 0.064, 0.07), (0.139 * math.cos(a), 0.139 * math.sin(a), 0.67), khaki, rot=(0, -0.12, a), parent=b)
            box((0.016, 0.068, 0.02), (0.14 * math.cos(a), 0.14 * math.sin(a), 0.71), khaki, rot=(0, -0.12, a), parent=b)
        for z in (0.86, 0.92, 0.98, 1.04):
            sphere(0.009, (0.123 - (z - 0.76) * 0.03, 0.0, z), d["button"], subdiv=1, parent=b)
        # A team sash round the waist, knotted at the front on the left with
        # the ends hanging.
        cylinder(0.134, 0.066, (0, 0, 0.79), team, verts=20, parent=b)
        for z in (0.77, 0.81):
            ring(0.134, 0.006, (0, 0, z), team, parent=b)
        a = 0.62
        sphere(0.03, (0.135 * math.cos(a), 0.135 * math.sin(a), 0.79), team, scale=(0.9, 1.1, 0.9), parent=b)
        box((0.016, 0.04, 0.13), (0.14 * math.cos(a), 0.14 * math.sin(a) - 0.012, 0.71), team, rot=(0.1, -0.12, a), parent=b)
        box((0.016, 0.036, 0.11), (0.142 * math.cos(a + 0.18), 0.142 * math.sin(a + 0.18), 0.72), team, rot=(-0.12, -0.14, a + 0.18), parent=b)
        # A team neckerchief, knotted at the throat, its point down the chest.
        ring(0.043, 0.014, (0, 0, 1.12), team, parent=b)
        sphere(0.017, (0.045, 0, 1.106), team, parent=b)
        box((0.012, 0.055, 0.055), (0.112, 0, 1.055), team, rot=(math.pi / 4, -0.25, 0), parent=b)
        # Field glasses on a strap round the neck, on the chest.
        glasses = empty("field_glasses", (0.15, -0.035, 0.9), parent=b)
        glasses.rotation_euler = (0, -0.12, 0)
        for y in (-0.019, 0.019):
            cylinder(0.017, 0.07, (0, y, 0), d["glasses"], verts=12, parent=glasses)
            cylinder(0.02, 0.02, (0, y, -0.036), d["glasses"], verts=12, parent=glasses)  # objective
            ring(0.019, 0.004, (0, y, -0.046), m["gold"], segments=12, parent=glasses)
            cylinder(0.011, 0.02, (0, y, 0.044), d["glasses"], verts=10, parent=glasses)  # eyepiece
        box((0.016, 0.03, 0.03), (0, 0, 0.02), d["glasses"], parent=glasses)  # hinge
        strap = MeshBuilder("glasses_strap")
        strap.tube([(0.146, -0.058, 0.95), (0.1, -0.07, 1.04), (0.03, -0.065, 1.11), (-0.035, -0.035, 1.125), (-0.045, 0.0, 1.125), (-0.035, 0.035, 1.125), (0.03, 0.055, 1.11), (0.1, 0.03, 1.03), (0.146, -0.012, 0.95)], 0.0055, d["satchel"], sides=4)
        strap.finish(parent=b)
        # A leather satchel behind the left hip, on a strap from the right
        # shoulder.
        box((0.12, 0.046, 0.1), (-0.07, 0.125, 0.72), d["satchel"], rot=(0, 0, 0.4), parent=b)
        box((0.124, 0.05, 0.05), (-0.07, 0.127, 0.75), d["satchel"], rot=(0, 0, 0.4), parent=b)  # flap
        sphere(0.008, (-0.04, 0.15, 0.735), m["gold"], subdiv=1, parent=b)  # buckle
        belt = MeshBuilder("satchel_strap")
        belt.tube([(0.0, -0.13, 1.1), (0.1, -0.09, 1.04), (0.126, -0.01, 0.97), (0.135, 0.08, 0.86), (0.07, 0.13, 0.78)], 0.007, d["satchel"], sides=5)
        belt.tube([(0.0, -0.13, 1.1), (-0.1, -0.08, 1.03), (-0.126, 0.0, 0.93), (-0.12, 0.08, 0.83), (-0.09, 0.12, 0.77)], 0.007, d["satchel"], sides=5)
        belt.finish(parent=b)

    def _hat(self, m):
        # A moustache, and a pith helmet: a tall cork shell, its brim
        # sloping down all round, longer behind, wound with a team puggaree.
        b, h, d = self.body, self.HEAD, self.dress
        for side in (-1, 1):
            tash = sphere(0.022, (0.082, 0.018 * side, h - 0.03), self.hair, scale=(0.6, 1.25, 0.5), parent=b)
            tash.rotation_euler = (0.35 * side, 0, 0)
        cx, z0 = -0.01, h + 0.03
        _dome("pith_dome", d["pith"], b, cx, z0, 0.1, 0.13, stretch=1.12)
        band = cylinder(0.1015, 0.042, (cx, 0, z0 + 0.024), m["team"], verts=24, radius_top=0.097, parent=b)
        band.scale = (1.12, 1.0, 1.0)
        for z in (z0 + 0.012, z0 + 0.036):  # the folds of the puggaree
            fold = ring(0.1, 0.004, (cx, 0, z), m["team"], segments=24, parent=b)
            fold.scale = (1.12, 1.0, 1.0)
        cylinder(0.012, 0.014, (cx, 0, z0 + 0.13), d["pith"], verts=10, parent=b)  # the vent on top

        def outer(a):
            return 0.142 - 0.014 * math.cos(a) + 0.024 * math.cos(2 * a)

        _brim("pith_brim", d["pith"], b, cx, z0 + 0.008, 0.098, outer, lambda a: 0.04 - 0.012 * math.cos(a), thickness=0.01)

    def _arms(self, m):
        models.Citizen._arms(self, {**m, "team": self.dress["khaki"]})

    def _legs(self, m):
        d = self.dress
        super()._legs({**m, "trousers": d["breeches"], "leather": d["boots"]})
        for side, hip, knee in zip((-1, 1), self.legs, self.knees):
            # Breeches full at the thigh, and puttees wound from the boot
            # to below the knee.
            sphere(0.058, (0.004, 0.01 * side, -0.14), d["breeches"], scale=(1.0, 1.12, 1.7), parent=hip)
            cylinder(0.044, 0.13, (0, 0, -0.095), d["puttee"], verts=12, radius_top=0.049, parent=knee)
            for z in (-0.14, -0.105, -0.07, -0.04):
                wrap = ring(0.046 + (z + 0.14) * 0.03, 0.005, (0, 0, z), d["puttee"], segments=14, parent=knee)
                wrap.rotation_euler = (0.22, 0, 0)


UNITS = {"infantry": Fusilier, "archer": Rifleman, "scout": Explorer}
