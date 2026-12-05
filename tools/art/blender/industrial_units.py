"""The Industrial era's units (tier 3 of each line, about 1850-1910): one
look for every culture, in the team colour. `UNITS` maps each line's sheet
to its rig; `render_all` renders it as `<sheet>_industrial`. A line this
module doesn't list keeps its plain look in the Industrial era. See
`render_all.py`, "Eras".
"""

import math

from mathutils import Euler, Vector

import army
from army import _show
from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere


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
    FORE = 0.36  # the left hand, this far up the musket from the right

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
        self.back_shield = empty("slung", (-0.15, 0.0, 0.9), parent=self.body)
        self.back_shield.rotation_euler = (0.0, math.radians(-62), 0.0)
        musket(k, u, self.back_shield)
        self.shield = None
        self.carried = [self.spear]

    def _weapons(self, shown):
        _show(self.spear, shown)
        _show(self.back_shield, not shown)

    def _gun_at(self, hand, pitch, yaw, grip, fore=None):
        """The right hand on the musket at `grip` from the butt, the musket
        turned (pitch, yaw); with `fore`, the left hand that far further up
        it."""
        self._spear_at(hand, pitch, yaw, grip, pole=(-0.3, -0.55, 0.3))
        if fore is not None:
            along = Euler((0, pitch, yaw)).to_matrix() @ Vector((1, 0, 0))
            target = Vector(hand) + along * fore
            self._ik(1, target, Vector(target) + Vector((-0.2, 0.45, -0.4)))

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
            self._gun_at((0.08, -0.2, 0.72 + 0.004 * s), -1.5, 0.0, self.GRIP_REST)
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
            guard = {"hand": (0.02, -0.18, 0.86), "pitch": -0.16, "yaw": 0.08, "lean": 0.05, "turn": 0.0, "drop": 0.04}
            back = {"hand": (-0.16, -0.2, 0.9), "pitch": -0.2, "yaw": 0.04, "lean": -0.05, "turn": -0.25, "drop": 0.05}
            out = {"hand": (0.18, -0.12, 0.94), "pitch": -0.02, "yaw": 0.1, "lean": 0.22, "turn": 0.28, "drop": 0.06}
            k = army._keys([(0.0, guard), (0.25, back), (0.36, back), (0.47, out), (0.62, out)], t)
            self._set_legs(0.3, -0.3, drop=k["drop"])
            self._set_body(-k["drop"], k["lean"], k["turn"])
            self._gun_at(k["hand"], k["pitch"], k["yaw"], self.GRIP_FIGHT, fore=self.FORE)


UNITS = {"infantry": Fusilier}
