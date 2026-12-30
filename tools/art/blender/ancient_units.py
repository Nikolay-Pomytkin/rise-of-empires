"""Antiquity's soldiers (tier 1 of each line): one look for every culture,
in the team colour. `UNITS` maps each line's sheet to its rig; `render_all`
renders it as `<sheet>_ancient` with the plain one's animations, bounds and
portrait pose. See `render_all.py`, "Eras".

- `Hoplite` (infantry): a bronze helmet that hides the face but for the eyes,
  under a tall team crest; a white linen cuirass with team borders over a
  team tunic, bronze greaves and sandals; a big dished round shield faced in
  the team colour, and a long spear with a bronze butt spike. He grounds it
  standing, carries it sloped, and one loop of `attack` is one overhand
  thrust over the shield's rim.
- `Slinger` (archer): a light skirmisher in a team tunic, a felt cap and
  sandals, with a satchel of stones on his hip and a sling. One loop of
  `attack` whirls it overhead, lets fly where the plain archer looses (the
  game draws the missile in flight, so the stone leaves the pouch then),
  and takes a new stone from the satchel.
- `Pathfinder` (scout): a runner in a short team tunic under an undyed
  hooded cloak, the hood down, a traveller's broad felt hat, a long staff
  and a horn at his hip.
- `Horseman` (cavalry): a light horseman with no saddle and no stirrups, on
  a team saddle cloth, his legs hanging: a flared bronze helmet, a team
  cloak streaming from his shoulders, a small round team shield with spare
  javelins behind it, and a spear thrust overhand past the horse's neck.
- `ChariotArcher` (mounted_archer): a light two-wheeled chariot drawn by a
  pair of grey horses under a yoke, its car sided in the team colour; a
  driver with the reins and an archer in bronze scale who shoots past the
  horses. The wheels roll and the horses trot for `walk`; across water the
  archer rows the citizen's boat alone, as a horseman does.
"""

import math

import bpy
from mathutils import Euler, Matrix, Vector

import army
import models
from army import _drape, _keys, _show
from industrial_units import _brim, _dome
from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere
from models import rod, stretch

TAU = 2 * math.pi


def mats():
    """Antiquity's materials, under names of their own (`kit.paint` keeps
    one material per name)."""
    return {
        "bronze": paint("anc_bronze", (0.82, 0.58, 0.28), (0.52, 0.34, 0.14), scale=7, roughness=0.3, metallic=0.85),
        "bronze_dull": paint("anc_bronze_dull", (0.62, 0.44, 0.22), (0.4, 0.27, 0.12), scale=7, roughness=0.5, metallic=0.6),
        "scale": paint("anc_scale", (0.76, 0.55, 0.28), (0.36, 0.23, 0.1), scale=60, roughness=0.4, metallic=0.75),
        "iron": paint("anc_iron", (0.58, 0.58, 0.6), (0.36, 0.36, 0.38), scale=8, roughness=0.35, metallic=0.7),
        "linen": paint("anc_linen", (0.92, 0.89, 0.8), (0.74, 0.7, 0.6), scale=10),
        "leather": paint("anc_leather", (0.45, 0.29, 0.16), (0.29, 0.18, 0.09), scale=10, roughness=0.6),
        "dark_leather": paint("anc_dark_leather", (0.24, 0.15, 0.09), (0.14, 0.09, 0.05), scale=10, roughness=0.55),
        "felt": paint("anc_felt", (0.7, 0.58, 0.4), (0.5, 0.4, 0.25), scale=8),
        "wool": paint("anc_wool", (0.42, 0.36, 0.28), (0.27, 0.22, 0.16), scale=14),
        "ash": paint("anc_ash", (0.62, 0.46, 0.28), (0.42, 0.3, 0.17), scale=12),
        "timber": paint("anc_timber", (0.46, 0.3, 0.16), (0.3, 0.19, 0.09), scale=12),
        "cord": paint("anc_cord", (0.86, 0.8, 0.64), (0.66, 0.6, 0.44), scale=20),
        "pebble": paint("anc_pebble", (0.7, 0.68, 0.62), (0.48, 0.46, 0.42), scale=6),
        "horn": paint("anc_horn", (0.9, 0.84, 0.66), (0.5, 0.4, 0.26), scale=5, roughness=0.4),
        "eye_slot": paint("anc_eye_slot", (0.05, 0.04, 0.03), (0.02, 0.02, 0.02)),
        "hair": paint("anc_hair", (0.16, 0.11, 0.08), (0.08, 0.05, 0.04), scale=12),
        "coat_dun": paint("anc_coat_dun", (0.8, 0.54, 0.24), (0.56, 0.34, 0.13), scale=5),
        "coat_grey": paint("anc_coat_grey", (0.6, 0.58, 0.55), (0.34, 0.33, 0.32), scale=9),
    }


# Shared parts --------------------------------------------------------------


def _short_arms(rig, m, sleeve, hem):
    """`army._Armed`'s bending arms, bare below a short sleeve."""
    skin = m["skin"]
    rig.arms, rig.elbows = [], []
    for side in (-1, 1):
        p = empty(f"shoulder{side}", (0, rig.SHOULDER_Y * side, rig.SHOULDER_Z), parent=rig.body)
        cylinder(0.041, 0.11, (0, 0, -0.045), sleeve, verts=12, radius_top=0.046, parent=p)
        ring(0.04, 0.008, (0, 0, -0.098), hem, parent=p)
        cylinder(0.03, 0.17, (0, 0, -0.165), skin, verts=12, radius_top=0.035, parent=p)  # upper arm
        sphere(0.03, (0, 0, -rig.UPPER), skin, parent=p)  # elbow
        e = empty(f"elbow{side}", (0, 0, -rig.UPPER), parent=p)
        cylinder(0.026, 0.23, (0, 0, -0.115), skin, verts=12, radius_top=0.031, parent=e)  # forearm
        rig._bracer(m, e, side)
        sphere(0.032, (0.003, 0, -rig.LOWER), skin, scale=(0.75, 0.55, 1.3), parent=e)  # hand
        sphere(0.013, (0.024, -0.01 * side, -rig.LOWER + 0.017), skin, scale=(1.0, 1.0, 1.3), parent=e)  # thumb
        rig.arms.append(p)
        rig.elbows.append(e)


def _bare_legs(rig, m, a, greaves=False, boots=None):
    """Bare legs that bend at the knee, in laced sandals; with `greaves`,
    bronze greaves from the knee to the ankle, with `boots` (a material)
    soft boots to mid-shin instead of sandals."""
    rig.legs, rig.knees = [], []
    skin = m["skin"]
    K = lambda z: z + rig.KNEE  # noqa: E731
    for side in (-1, 1):
        p = empty(f"hip{side}", (0, 0.062 * side, rig.HIP_Z), parent=rig.root)
        k = empty(f"knee{side}", (0, 0, -rig.KNEE), parent=p)
        cylinder(0.046, 0.31, (0, 0, -0.155), skin, verts=12, radius_top=0.056, parent=p)  # thigh
        sphere(0.043, (0, 0, 0), skin, parent=k)  # knee
        cylinder(0.033, 0.3, (0, 0, K(-0.46)), skin, verts=12, radius_top=0.043, parent=k)  # calf
        if greaves:
            cylinder(0.045, 0.27, (0.004, 0, -0.15), a["bronze"], verts=16, radius_top=0.052, parent=k)
            sphere(0.05, (0.012, 0, -0.01), a["bronze"], scale=(0.85, 1.0, 0.9), parent=k)  # over the knee
        if boots is not None:
            cylinder(0.042, 0.2, (0.004, 0, K(-0.53)), boots, verts=12, radius_top=0.046, parent=k)
            ring(0.046, 0.01, (0.004, 0, K(-0.43)), boots, parent=k)
            box((0.13, 0.058, 0.05), (0.03, 0, K(-0.625)), boots, parent=k)
            sphere(0.03, (0.085, 0, K(-0.628)), boots, scale=(1.1, 1.0, 0.75), parent=k)
            box((0.15, 0.064, 0.016), (0.035, 0, K(-0.652)), a["dark_leather"], parent=k)
        else:
            box((0.15, 0.064, 0.018), (0.03, 0, K(-0.651)), a["leather"], parent=k)  # sole
            box((0.1, 0.05, 0.036), (0.025, 0, K(-0.626)), skin, parent=k)  # foot
            sphere(0.026, (0.078, 0, K(-0.628)), skin, scale=(1.0, 1.0, 0.65), parent=k)  # toes
            box((0.016, 0.056, 0.022), (0.06, 0, K(-0.622)), a["leather"], parent=k)  # toe strap
            if not greaves:
                for z in (-0.59, -0.55, -0.51):  # laces up the ankle
                    ring(0.035 + 0.006 * (z + 0.62) / 0.13, 0.007, (0, 0, K(z)), a["leather"], parent=k)
        rig.legs.append(p)
        rig.knees.append(k)


def _curls(rig, a, h, front=True):
    """Short dark curls over the citizen's hair cap."""
    for i in range(11):
        ang = math.pi * (0.25 + 1.5 * i / 10)
        if not front and math.cos(ang) > 0.85:
            continue
        sphere(0.025, (-0.015 + 0.075 * math.cos(ang), 0.07 * math.sin(ang), h + 0.045), a["hair"], subdiv=1, parent=rig.body)
    for i in range(6):
        ang = math.pi * (0.65 + 0.7 * i / 5)
        sphere(0.024, (-0.015 + 0.08 * math.cos(ang), 0.075 * math.sin(ang), h - 0.02), a["hair"], subdiv=1, parent=rig.body)


def _beard(rig, a, h):
    """A short dark beard round the jaw."""
    sphere(0.052, (0.04, 0, h - 0.065), a["hair"], scale=(0.9, 1.15, 0.75), parent=rig.body)
    for side in (-1, 1):
        sphere(0.03, (0.02, 0.05 * side, h - 0.04), a["hair"], scale=(0.8, 0.6, 1.0), parent=rig.body)


def _to_root(rig, p):
    """A point in the rig's body coordinates, in its root's."""
    return rig.body.matrix_basis @ Vector(p)


# The hoplite --------------------------------------------------------------------


class Hoplite(army.Infantry):
    """A heavy spearman: a bronze helmet with eye slots, cheek pieces and a
    tall team crest; a linen cuirass with shoulder flaps and team borders,
    a skirt of linen strips over a team tunic; bronze greaves and sandals;
    a big round shield, dished and rimmed in bronze, faced in the team
    colour; a spear longer than he is tall, with a bronze butt spike.

    `idle` grounds the spear by the right foot, the shield resting low;
    `walk` carries it sloped forward; one loop of `attack` is one overhand
    thrust over the shield's rim (drawn back, driven, recovered), on the
    plain spearman's timing."""

    SPEAR = 2.1  # butt to point
    GRIP_REST = 0.9  # standing, from the butt: the butt on the ground
    GRIP_WALK = 0.8
    GRIP_FIGHT = 0.95  # overhand, a little behind the balance
    SHIELD = 0.3
    SHIELD_GRIP = .05

    def __init__(self, culture="european", mounted=False):
        self.anc = mats()
        super().__init__(culture, mounted)

    def _torso(self, m):
        b, team, a = self.body, m["team"], self.anc
        linen = a["linen"]
        cylinder(0.146, 0.17, (0, 0, 0.655), team, verts=20, radius_top=0.13, parent=b)  # tunic skirt
        ring(0.146, 0.009, (0, 0, 0.573), team, parent=b)  # its hem
        # Pteruges: linen strips hanging from the cuirass, in two rows.
        for row, (r, z, n) in enumerate(((0.14, 0.715, 12), (0.147, 0.67, 12))):
            for i in range(n):
                ang = (i + 0.5 * row) * TAU / n
                box((0.012, 0.064, 0.12), (r * math.cos(ang), r * math.sin(ang), z), linen, rot=(0, -0.16, ang), parent=b)
        cylinder(0.134, 0.3, (0, 0, 0.935), linen, verts=20, radius_top=0.12, parent=b)  # the cuirass
        sphere(0.12, (0, 0, 1.055), linen, scale=(0.84, 1.42, 0.45), parent=b)  # shoulders
        for z in (0.8, 1.0):  # its team borders
            ring(0.133 - (z - 0.79) * 0.05, 0.011, (0, 0, z), team, parent=b)
        cylinder(0.137, 0.04, (0, 0, 0.83), a["leather"], verts=20, parent=b)  # girdle
        for side in (-1, 1):
            # Shoulder flaps tied down to the chest, team-edged.
            box((0.2, 0.07, 0.024), (0.015, 0.082 * side, 1.1), linen, rot=(0, 0.42, 0), parent=b)
            box((0.012, 0.07, 0.03), (0.1, 0.082 * side, 1.045), team, rot=(0, 0.42, 0), parent=b)
        sphere(0.022, (0.128, 0.0, 0.92), a["bronze"], scale=(0.4, 1, 1), parent=b)  # a bronze boss on the chest
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        # A short sword at the left hip.
        sheath = empty("scabbard", (-0.03, 0.15, 0.72), parent=b)
        sheath.rotation_euler = (0.14, 0.55, 0)
        cylinder(0.022, 0.26, (0, 0, -0.05), a["dark_leather"], verts=8, radius_top=0.016, parent=sheath).scale = (1.5, 0.7, 1)
        cylinder(0.011, 0.07, (0, 0, 0.11), a["dark_leather"], verts=6, parent=sheath)
        sphere(0.017, (0, 0, 0.155), a["bronze"], parent=sheath)

    def _hat(self, m):
        b, h, a, team = self.body, self.HEAD, self.anc, m["team"]
        bronze = a["bronze"]
        sphere(0.1, (-0.012, 0, h + 0.022), bronze, scale=(1.06, 0.98, 1.02), parent=b)  # the bowl
        # The face plate: cheek pieces down to the jaw, and a nose guard.
        for side in (-1, 1):
            box((0.05, 0.016, 0.12), (0.058, 0.058 * side, h - 0.035), bronze, rot=(0.12 * side, -0.08, 0.5 * side), parent=b)
            box((0.012, 0.03, 0.018), (0.097, 0.03 * side, h + 0.012), a["eye_slot"], rot=(0.15 * side, 0, 0), parent=b, bevel=False)
        box((0.018, 0.024, 0.07), (0.095, 0, h - 0.025), bronze, parent=b)  # nose guard
        # The neck guard, flaring out behind.
        flare = sphere(0.085, (-0.072, 0, h - 0.045), bronze, scale=(0.75, 1.15, 0.7), parent=b)
        flare.rotation_euler = (0, -0.3, 0)
        ring(0.1, 0.008, (-0.012, 0, h - 0.01), bronze, rot=(0, -0.12, 0), parent=b)  # the rim
        # The crest: a team horsehair fan from the brow over the top and down
        # the back, on a bronze holder.
        box((0.16, 0.022, 0.03), (-0.02, 0, h + 0.12), bronze, parent=b)
        crest = MeshBuilder("crest")
        pts = []
        for i in range(11):
            u = i / 10
            ang = math.pi * (0.06 + 0.86 * u)
            pts.append((-0.03 + 0.13 * math.cos(ang), 0, h + 0.12 + 0.1 * math.sin(ang) - 0.06 * u * u))
        crest.tube(pts, 0.052, team, sides=10, radius_end=0.03)
        crest.finish(parent=b).scale = (1.0, 0.42, 1.0)
        # Plumes of it falling behind.
        tail = sphere(0.05, (-0.17, 0, h + 0.03), team, scale=(0.55, 0.38, 1.4), parent=b)
        tail.rotation_euler = (0, 0.4, 0)

    def _arms(self, m):
        _short_arms(self, m, m["team"], self.anc["linen"])

    def _bracer(self, m, elbow, side):
        pass

    def _legs(self, m):
        _bare_legs(self, m, self.anc, greaves=True)

    def _tool(self, m):
        a = self.anc
        self.tool = []
        self.spear = empty("spear", parent=self.body)
        self.shaft = empty("shaft", parent=self.spear)
        L = self.SPEAR
        cylinder(0.0145, L - 0.32, (0.13 + (L - 0.32) / 2, 0, 0), a["ash"], verts=8, rot=(0, math.pi / 2, 0), parent=self.shaft)
        # The butt spike, and the leaf-shaped head on its socket.
        cylinder(0.019, 0.15, (0.07, 0, 0), a["bronze"], verts=8, radius_top=0.004, rot=(0, -math.pi / 2, 0), parent=self.shaft)
        cylinder(0.018, 0.07, (L - 0.2, 0, 0), a["bronze"], verts=8, radius_top=0.012, rot=(0, math.pi / 2, 0), parent=self.shaft)
        sphere(0.075, (L - 0.085, 0, 0), a["iron"], scale=(1.55, 0.42, 0.14), parent=self.shaft)
        ring(0.016, 0.005, (0.82, 0, 0), a["leather"], rot=(0, math.pi / 2, 0), segments=10, parent=self.shaft)  # the grip
        self.shield = empty("shield", parent=self.body)
        self._aspis(m, self.shield)
        self.back_shield = empty("back_shield", (-0.17, 0.0, 0.86), parent=self.body)
        self.back_shield.rotation_euler = (0, -0.12, math.pi)
        self._aspis(m, self.back_shield)
        self.carried = [self.spear, self.shield]

    def _aspis(self, m, parent):
        """The shield facing +X in its pivot: a dished bowl faced in the
        team colour inside a broad bronze rim."""
        a, r = self.anc, self.SHIELD
        face = (0, math.pi / 2, 0)
        sphere(r - 0.02, (0.0, 0, 0), m["team"], scale=(0.2, 1, 1), subdiv=3, parent=parent)
        ring(r - 0.012, 0.02, (-0.012, 0, 0), a["bronze"], rot=face, segments=36, parent=parent).scale = (0.6, 1, 1)
        ring(0.07, 0.008, (0.056, 0, 0), a["bronze_dull"], rot=face, segments=20, parent=parent)  # the device
        sphere(0.03, (0.058, 0, 0), a["bronze_dull"], scale=(0.4, 1, 1), parent=parent)
        cylinder(0.012, 0.14, (-0.05, 0, 0), a["leather"], verts=6, rot=(math.pi / 2, 0, 0), parent=parent)  # grip

    def _shield_at(self, centre, yaw, tilt=-0.08):
        """The shield on the left forearm, its face turned `yaw` from
        straight ahead (root coordinates)."""
        n = Euler((0, tilt, yaw)).to_matrix() @ Vector((1, 0, 0))
        grip = Vector(centre) - n * 0.075
        self._ik(1, grip, Vector(centre) + Vector((-0.25, 0.35, -0.35)))
        self.shield.location = self._local(centre)
        self.shield.rotation_euler = self._turn((0, tilt, yaw))

    def pose(self, anim, t):
        self._straighten()
        army.Citizen.pose(self, anim, t)  # the boat, and rowing
        self._weapons(anim != "row")
        if anim == "row":
            return
        self._unbend_knees()
        s = math.sin(TAU * t)
        if anim == "idle":
            self._set_legs(0.0, 0.0)
            self._set_body(0.005 * s)
            self._spear_at((0.1, -0.22, 0.9 + 0.005 * s), -1.5, 0.0, self.GRIP_REST)
            self._shield_at((0.15, 0.25, 0.78 + 0.005 * s), 0.7, tilt=-0.18)
        elif anim == "walk":
            swing = math.radians(24) * s
            self._set_legs(swing, -swing)
            bob = 0.03 * abs(math.cos(TAU * t))
            self._set_body(bob, math.radians(4))
            self._spear_at((0.13 - 0.04 * s, -0.22, 0.9 + bob), -1.25, 0.0, self.GRIP_WALK)
            self._shield_at((0.2, 0.24, 0.85 + bob), 0.6)
        elif anim == "attack":
            # Keep the shaft outside the helmet. Let the shield fall away
            # as the point comes down over its rim.
            self._thrust(army._melee_keys([
                (0, dict(body=(.597,0,.052,-.15), shaft=(.092,-.264,1.275,.091,.09), shield=(.29,.222,.883,.4))),
                (.26, dict(body=(.57,-.06,-.052,-.4), shaft=(-.19,-.296,1.333,.03,.065), shield=(.388,.17,.965,.2))),
                (.37, dict(body=(.558,-.005,.085,-.23), shaft=(.013,-.298,1.296,.088,.087), shield=(.396,.215,.93,.3))),
                (.50, dict(body=(.544,.096,.242,.165), shaft=(.585,-.215,1.158,.192,.12), shield=(.339,.315,.814,.64))),
                (.58, dict(body=(.535,.11,.27,.232), shaft=(.652,-.188,1.108,.215,.13), shield=(.308,.346,.781,.69))),
                (.79, dict(body=(.574,.023,.114,-.078), shaft=(.213,-.269,1.224,.133,.102), shield=(.358,.249,.895,.44))),
            ], t), (-.15, -1.22, .47))


# The slinger -------------------------------------------------------------------


SLING = 0.4  # the hand to the pouch


class Slinger(army._Armed):
    """A slinger: a team tunic, a pointed felt cap over dark curls, bare
    arms and legs, sandals, and a satchel of stones on the left hip on a
    strap from the right shoulder. The sling, two cords and a pouch, hangs
    from his right hand.

    Release on frame zero, follow through, take a stone from the satchel
    and load the sling before winding up for the next throw."""

    def __init__(self, culture="european", mounted=False):
        self.anc = mats()
        super().__init__(culture, mounted)

    def _torso(self, m):
        b, team, a = self.body, m["team"], self.anc
        cylinder(0.148, 0.18, (0, 0, 0.66), team, verts=20, radius_top=0.122, parent=b)  # tunic skirt
        cylinder(0.122, 0.34, (0, 0, 0.91), team, verts=20, radius_top=0.112, parent=b)  # tunic
        sphere(0.118, (0, 0, 1.055), team, scale=(0.82, 1.42, 0.42), parent=b)  # shoulders
        for i in range(10):  # folds
            ang = (i + 0.5) * TAU / 10
            cylinder(0.012, 0.15, (0.138 * math.cos(ang), 0.138 * math.sin(ang), 0.65), team, verts=6, radius_top=0.003, rot=(0, -0.2, ang), parent=b)
        ring(0.148, 0.01, (0, 0, 0.573), a["linen"], parent=b)  # hem
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        cylinder(0.127, 0.035, (0, 0, 0.8), a["leather"], verts=20, parent=b)  # belt
        # The satchel's strap, from the right shoulder to the left hip.
        strap = MeshBuilder("satchel_strap")
        strap.tube([(0.0, -0.13, 1.1), (0.1, -0.09, 1.04), (0.128, -0.0, 0.95), (0.125, 0.09, 0.85), (0.06, 0.15, 0.78)], 0.009, a["leather"], sides=5)
        strap.tube([(0.0, -0.13, 1.1), (-0.1, -0.08, 1.03), (-0.126, 0.0, 0.93), (-0.11, 0.1, 0.83), (-0.05, 0.15, 0.78)], 0.009, a["leather"], sides=5)
        strap.finish(parent=b)
        # The satchel: a full linen bag on the left hip, its mouth open on
        # a few stones.
        bag = empty("satchel", (0.0, 0.175, 0.71), parent=b)
        bag.rotation_euler = (0.12, 0, 0)
        sphere(0.085, (0, 0, 0), a["linen"], scale=(1.0, 0.55, 1.0), parent=bag)
        ring(0.042, 0.009, (0, 0, 0.065), a["leather"], parent=bag)
        for dx, dy in ((0.015, 0.0), (-0.02, 0.01), (0.0, -0.01)):
            sphere(0.019, (dx, dy, 0.07), a["pebble"], subdiv=1, parent=bag)
        # A spare sling wound round the waist.
        ring(0.131, 0.006, (0, 0, 0.775), a["cord"], parent=b)

    def _hat(self, m):
        b, h, a = self.body, self.HEAD, self.anc
        _curls(self, a, h)
        # A pilos: a pointed felt cap, rolled at the brow.
        cylinder(0.094, 0.19, (-0.012, 0, h + 0.13), a["felt"], verts=20, radius_top=0.018, parent=b)
        sphere(0.092, (-0.012, 0, h + 0.05), a["felt"], scale=(1.04, 1.0, 0.55), parent=b)
        ring(0.093, 0.012, (-0.012, 0, h + 0.042), a["felt"], parent=b)

    def _arms(self, m):
        _short_arms(self, m, m["team"], self.anc["linen"])

    def _legs(self, m):
        _bare_legs(self, m, self.anc)

    def _tool(self, m):
        a = self.anc
        self.tool = []
        root = self.root
        self.cords = [rod(0.0085, a["cord"], parent=root, verts=5) for _ in range(2)]
        self.loose_end = rod(0.0085, a["cord"], parent=root, verts=5)
        self.pouch = empty("pouch", parent=root)
        sphere(0.034, (0, 0, 0), a["leather"], scale=(1.6, 0.9, 0.55), parent=self.pouch)
        self.stone = sphere(0.024, (0, 0, 0), a["pebble"], subdiv=1, parent=root)
        self.held_stone = sphere(0.024, (0, 0, 0), a["pebble"], subdiv=1, parent=root)
        self.sling = [*self.cords, self.loose_end, self.pouch, self.stone, self.held_stone]

    def _hang(self, hand, pouch):
        """Carry the loaded sling during idle and travel."""
        hand, pouch = Vector(hand), Vector(pouch)
        d = pouch - hand
        side = d.cross(Vector((0, 0, 1)))
        if side.length < 1e-4:
            side = Vector((0, 1, 0))
        side = side.normalized() * 0.03
        self.pouch.location = pouch
        self.pouch.rotation_mode = "QUATERNION"
        self.pouch.rotation_quaternion = side.to_track_quat("X", "Z")
        stretch(self.cords[0], hand, pouch + side)
        stretch(self.cords[1], hand, pouch - side)
        _show(self.loose_end, False)
        self.stone.location = pouch + Vector((0, 0, 0.012))

    def _hand(self, side, target, pole):
        """Put a hand at `target` and say where it went, in root coordinates."""
        return _to_root(self, self._ik(side, target, pole))

    def pose(self, anim, t):
        self._straighten()
        super().pose(anim, t)  # the boat, and rowing
        for obj in self.sling:
            _show(obj, anim != "row")
        self.held_stone.hide_render = True
        if anim == "row":
            return
        self._unbend_knees()
        s = math.sin(TAU * t)
        if anim == "idle":
            self._set_legs(0.0, 0.0)
            self._set_body(0.005 * s)
            hand = self._hand(-1, (0.05, -0.21, 0.63), (-0.3, -0.4, 0.8))
            self._ik(1, (0.02, 0.2, 0.8 + 0.004 * s), (-0.3, 0.5, 0.9))  # on the satchel
            self._hang(hand, hand + Vector((0.02 + 0.02 * s, -0.01, -SLING)))
        elif anim == "walk":
            swing = math.radians(28) * s
            self._set_legs(swing, -swing)
            bob = 0.03 * abs(math.cos(TAU * t))
            self._set_body(bob, math.radians(4))
            hand = self._hand(-1, (0.04 - 0.16 * s, -0.21, 0.62 + bob), (-0.3, -0.4, 0.8))
            self._ik(1, (0.04 + 0.12 * s, 0.21, 0.66 + bob), (-0.3, 0.4, 0.8))
            # The pouch lags behind the swinging hand.
            lag = -0.1 * math.cos(TAU * t)
            self._hang(hand, hand + Vector((lag, -0.01, -SLING + abs(lag) * 0.15)))
        elif anim == "attack":
            self._shoot(t % 1.0)

    @staticmethod
    def _sling_frame(t, tilt):
        """One overhand turn, quickest as the stone passes over the fist.
        Local +Z points down the cords, +X along the leather pouch. Tilt
        the loop in for the reload and out to clear the throwing arm."""
        angle = TAU*t + .68*math.sin(TAU*t)
        return Matrix.Rotation(angle, 3, "Y") @ Matrix.Rotation(-tilt, 3, "X")

    def _shoot(self, t):
        # The stone starts in the left fingers. At frame 8 the fingers
        # meet the exact seat of the stone on the inside of the pouch.
        carry = Vector((0, .028, .024))
        load = Vector((.277, -.29, 1.16))
        seat = Vector((0, 0, SLING - .025))
        transfer = load + self._sling_frame(8/18, .68) @ seat + carry
        k = army._melee_keys([
            (0,     dict(body=(.607, .14, .22), hand=(.41,-.27,1.175), left=(.08,.249,.899), sling=(0, 0))),
            (2/18,  dict(body=(.594, .235, .36), hand=(.555,-.203,1.027), left=(.017,.217,.801), sling=(.015, 1.17))),
            (3/18,  dict(body=(.596, .222, .31), hand=(.533,-.19,1.003), left=(-.003,.203,.759), sling=(.08, 1.68))),
            (5/18,  dict(body=(.613, .173, .167), hand=(.379,-.236,1.09), left=(.158,.162,.836), sling=(.41, 1.1))),
            (7/18,  dict(body=(.621, .108, .031), hand=(.285,-.284,1.154), left=(.29,.042,.89), sling=(.66, 0))),
            (8/18,  dict(body=(.622, .095, 0), hand=load, left=transfer, sling=(.68, 0))),
            (10/18, dict(body=(.616, .047,-.161), hand=(.226,-.306,1.12), left=(.316,.068,.934), sling=(.34, 0))),
            (13/18, dict(body=(.608,-.064,-.397), hand=(.035,-.35,1.148), left=(.312,.19,1.015), sling=(-.78, 0))),
            (15/18, dict(body=(.616,-.048,-.328), hand=(.09,-.357,1.245), left=(.262,.227,.987), sling=(-.88, 0))),
            (16/18, dict(body=(.622, .002,-.149), hand=(.177,-.339,1.279), left=(.208,.248,.964), sling=(-.47, 0))),
        ], t)
        self._stand(*k["body"], feet=(-.145, .173))
        if hasattr(self, "wrists"):
            _, lean, yaw = k["body"]
            self.head.rotation_euler = (0, -.73*lean, -.86*yaw)
        hand, left = Vector(k["hand"]), Vector(k["left"])
        self._work_arm(-1, hand, pole=(-.64, -.8, .11))
        self._work_arm(1, left, pole=(-.67, .8, -.45))

        tilt, lag = k["sling"]
        frame = self._sling_frame(t, tilt)
        pouch = hand + SLING*frame.col[2]
        self.pouch.location = pouch
        self.pouch.rotation_mode = "QUATERNION"
        self.pouch.rotation_quaternion = frame.to_quaternion()
        side = .03*frame.col[0]
        stretch(self.cords[0], hand, pouch - side)
        # The released cord unrolls from the leading edge. Keep both
        # halves at full length as the tip curls back into the grip.
        start = pouch + side
        half = .5*(hand - start)
        bend = start + Matrix.Rotation(-1.24*lag, 3, frame.col[1]) @ half
        tip = bend + Matrix.Rotation(-.76*lag, 3, frame.col[1]) @ half
        stretch(self.cords[1], start, bend)
        stretch(self.loose_end, bend, tip)

        # At frame zero the client takes over at (.41, -.27, 1.55).
        self.held_stone.location = left - carry
        self.held_stone.hide_render = not (3/18 <= t < 8/18)
        self.stone.location = hand + frame @ seat
        self.stone.hide_render = t < 8/18


# The pathfinder -----------------------------------------------------------------


class Pathfinder(models.Citizen):
    """The scout of Antiquity: a runner in a short team tunic, bare-armed
    and bare-legged, in laced sandals, under an undyed wool cloak pinned at
    the right shoulder with its hood down on his back; a broad felt
    traveller's hat with a team band, a long staff in his right hand and a
    horn on a cord at his left hip. It rows like a citizen (the staff
    stowed) and carries no tool."""

    BUILDS = False
    STAFF = 1.78  # foot to head
    STAFF_GRIP = 1.05  # where the hand holds it, from the foot
    LEAN = Vector((0.36, 0.0, 0.93)).normalized()  # carried, the head forward

    def __init__(self, culture="european"):
        self.anc = mats()
        super().__init__("mediterranean")  # bare arms and legs, sandals

    def _torso(self, m):
        b, team, a = self.body, m["team"], self.anc
        wool = a["wool"]
        cylinder(0.14, 0.15, (0, 0, 0.675), team, verts=20, radius_top=0.12, parent=b)  # tunic skirt
        cylinder(0.122, 0.34, (0, 0, 0.91), team, verts=20, radius_top=0.112, parent=b)  # tunic
        sphere(0.118, (0, 0, 1.055), team, scale=(0.82, 1.42, 0.42), parent=b)  # shoulders
        for i in range(10):
            ang = (i + 0.5) * TAU / 10
            cylinder(0.011, 0.13, (0.132 * math.cos(ang), 0.132 * math.sin(ang), 0.665), team, verts=6, radius_top=0.003, rot=(0, -0.2, ang), parent=b)
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        cylinder(0.126, 0.035, (0, 0, 0.8), a["leather"], verts=20, parent=b)  # belt
        # The cloak: over both shoulders, pinned at the right one, down the
        # back to the thighs and open in front.
        sphere(0.13, (-0.05, 0, 1.07), wool, scale=(0.7, 1.42, 0.42), parent=b)
        sphere(0.145, (-0.088, 0, 0.9), wool, scale=(0.36, 1.12, 1.4), parent=b)
        sphere(0.12, (-0.1, 0, 0.72), wool, scale=(0.32, 1.2, 0.85), parent=b)  # its hem, flaring
        for side in (-1, 1):  # down the sides
            sphere(0.09, (-0.05, 0.122 * side, 0.92), wool, scale=(0.6, 0.3, 1.6), parent=b)
        sphere(0.02, (0.06, -0.12, 1.1), a["bronze"], parent=b)  # the pin
        # The hood, down: bunched on the back below the neck.
        sphere(0.085, (-0.1, 0, 1.1), wool, scale=(0.75, 1.05, 0.62), parent=b)
        ring(0.06, 0.016, (-0.085, 0, 1.12), wool, rot=(0, 0.9, 0), parent=b)
        # A drinking skin on the right hip, and a pouch.
        sphere(0.05, (-0.02, -0.14, 0.7), a["leather"], scale=(0.8, 0.6, 1.2), parent=b)
        box((0.05, 0.03, 0.05), (0.06, -0.128, 0.75), a["dark_leather"], parent=b)
        # The horn, on a cord at the left hip: a curved ox horn with bronze
        # bands and mouthpiece.
        horn = MeshBuilder("horn")
        pts = [(0.0, 0.0, 0.0), (0.06, 0.0, -0.02), (0.11, 0.0, -0.06), (0.14, 0.0, -0.12), (0.145, 0.0, -0.17)]
        horn.tube(pts, 0.032, a["horn"], sides=10, radius_end=0.008)
        hobj = horn.finish(loc=(-0.06, 0.16, 0.8), parent=b)
        hobj.rotation_euler = (0, 0, 0.35)
        for x, z, r in ((0.03, -0.004, 0.028), (0.1, -0.045, 0.022)):
            ring(r, 0.005, (x, 0, z), a["bronze"], rot=(0, math.pi / 2 - 0.4, 0), segments=12, parent=hobj)
        sphere(0.011, (0.145, 0, -0.17), a["bronze"], subdiv=1, parent=hobj)
        cord = MeshBuilder("horn_cord")
        cord.tube([(0.0, -0.13, 1.1), (0.1, -0.06, 1.02), (0.13, 0.06, 0.9), (0.05, 0.16, 0.81)], 0.006, a["cord"], sides=4)
        cord.finish(parent=b)

    def _hat(self, m):
        b, h, a = self.body, self.HEAD, self.anc
        _curls(self, a, h, front=False)
        _beard(self, a, h)
        # A petasos: a low felt crown and a broad brim, a team band round it.
        cx, z0 = -0.01, h + 0.045
        _dome("petasos_crown", a["felt"], b, cx, z0, 0.085, 0.075, stretch=1.05)
        cylinder(0.087, 0.03, (cx, 0, z0 + 0.012), m["team"], verts=24, parent=b)

        def outer(ang):
            return 0.2 + 0.01 * math.cos(2 * ang)

        _brim("petasos_brim", a["felt"], b, cx, z0, 0.08, outer, lambda ang: 0.02 + 0.012 * math.cos(ang), thickness=0.012)
        for side in (-1, 1):  # chin cords
            cylinder(0.004, 0.13, (0.03, 0.075 * side, h - 0.02), a["cord"], verts=4, rot=(0.2 * side, 0.2, 0), parent=b)

    def _tool(self, m):
        a = self.anc
        self.tool = []
        # The staff, built along +Z from its foot.
        self.staff = empty("staff", parent=self.root)
        cylinder(0.017, self.STAFF, (0, 0, self.STAFF / 2), a["timber"], verts=8, radius_top=0.014, parent=self.staff)
        sphere(0.026, (0, 0, self.STAFF), a["timber"], subdiv=1, scale=(1, 1, 1.3), parent=self.staff)  # a knob
        cylinder(0.02, 0.05, (0, 0, 0.02), a["bronze"], verts=8, parent=self.staff)  # a ferrule
        ring(0.021, 0.006, (0, 0, self.STAFF - 0.08), a["leather"], segments=10, parent=self.staff)

    def _right_hand(self):
        """Where the right hand is (root coordinates), from the joints."""
        local = Vector((0.003, 0, -(0.505 - self.ELBOW)))
        return self.body.matrix_basis @ (self.arms[0].matrix_basis @ (self.elbows[0].matrix_basis @ local))

    def pose(self, anim, t):
        super().pose(anim, t)
        _show(self.staff, anim != "row")
        if anim == "row":
            return
        self.staff.rotation_mode = "QUATERNION"
        if anim == "idle":
            # Leaning a little on the staff, planted by the right foot.
            s = math.sin(TAU * t)
            foot = Vector((0.16, -0.3, 0.0))
            d = Vector((-0.04, 0.05, 1.0)).normalized()
            self._arm_to(-1, foot + d * self.STAFF_GRIP + Vector((0, 0, 0.004 * s)))
            self.staff.location = foot
            self.staff.rotation_quaternion = d.to_track_quat("Z", "Y")
            return
        # Running, the staff carried in the hand, swinging with it.
        hand = self._right_hand()
        self.staff.location = hand - self.LEAN * (self.STAFF_GRIP - 0.2)
        self.staff.rotation_quaternion = self.LEAN.to_track_quat("Z", "Y")


# The horseman ------------------------------------------------------------------


def _recoat(horse, coat):
    """Give the horse a coat of `coat`: every part built in the bay's."""
    for obj in horse.parts:
        for slot in obj.material_slots:
            if slot.material is not None and slot.material.name == "coat_bay":
                slot.material = coat


def _cloth(horse, m, a, x0, x1, hang, fringe=True):
    """A team cloth over the horse's back from x0 to x1, hanging to `hang`,
    with a linen fringe along its lower edges."""
    profile = []
    for j in range(13):
        ang = -1.62 + 3.24 * j / 12
        profile.append((0.224 * math.sin(ang), 0.79 + 0.248 * math.cos(ang)))
    profile = [(profile[0][0], hang)] + profile + [(profile[-1][0], hang)]
    _drape(profile, x0, x1, 0.012, m["team"], 0.79, parent=horse.body, name="cloth")
    if fringe:
        n = int((x1 - x0) / 0.04)
        for side in (-1, 1):
            for i in range(n + 1):
                x = x0 + (x1 - x0) * i / n
                box((0.012, 0.01, 0.05), (x, side * 0.238, hang - 0.02), a["linen"], parent=horse.body, bevel=False)


def _reins(n, a):
    return [rod(0.007, a["leather"], verts=4) for _ in range(n)]


def _bits(horse):
    """Each side's bit ring, in world space (needs the scene updated)."""
    return [horse.head.matrix_world @ Vector((0.2, 0.052 * side, -0.17)) for side in (-1, 1)]


class HorseRider(army.Infantry):
    """The horseman: a flared bronze helmet, a plain linen tunic with a team
    cloak pinned at the shoulder and streaming behind, bare legs hanging
    down the horse's flanks with no stirrups, in soft boots; a spear in the
    right hand and on the left arm a small round team shield with two spare
    javelins behind it, the reins in that hand. One loop of `attack` is one
    overhand thrust down past the horse's neck, on the plain cavalry's
    timing."""

    SPEAR = 1.6
    GRIP = 0.62
    JAVELIN_GRIP = .081  # below the inner shaft's pivot, behind the buckler

    def __init__(self, culture="european", mounted=False):
        self.anc = mats()
        super().__init__(culture, mounted)

    def _torso(self, m):
        b, team, a = self.body, m["team"], self.anc
        linen = a["linen"]
        cylinder(0.146, 0.16, (0, 0, 0.665), linen, verts=20, radius_top=0.124, parent=b)  # tunic skirt
        cylinder(0.124, 0.34, (0, 0, 0.91), linen, verts=20, radius_top=0.113, parent=b)
        sphere(0.12, (0, 0, 1.055), linen, scale=(0.82, 1.42, 0.42), parent=b)
        ring(0.146, 0.01, (0, 0, 0.587), team, parent=b)  # a team hem
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        cylinder(0.128, 0.04, (0, 0, 0.8), a["leather"], verts=20, parent=b)  # belt
        # The cloak: round the shoulders, pinned at the right one, and
        # streaming out behind.
        sphere(0.13, (-0.02, 0, 1.07), team, scale=(0.9, 1.45, 0.42), parent=b)
        sphere(0.022, (0.05, -0.12, 1.1), a["bronze"], parent=b)  # the pin
        cloak = MeshBuilder("cloak")
        rows = []
        for j in range(6):
            u = j / 5
            x = -0.11 - 0.24 * u
            z = 1.08 - 0.3 * u
            w = 0.15 + 0.07 * u
            wave = 0.03 * math.sin(3.0 * u * math.pi)
            rows.append([(x, -w, z + wave), (x, w, z - wave), (x - 0.015, w, z - wave), (x - 0.015, -w, z + wave)])
        cloak.loft(rows, team, smooth=True)
        self.cloak = cloak.finish(parent=b)
        # A sword at the left hip.
        sheath = empty("scabbard", (-0.03, 0.15, 0.73), parent=b)
        sheath.rotation_euler = (0.14, 0.55, 0)
        cylinder(0.02, 0.26, (0, 0, -0.05), a["dark_leather"], verts=8, radius_top=0.015, parent=sheath).scale = (1.5, 0.7, 1)
        sphere(0.017, (0, 0, 0.12), a["bronze"], parent=sheath)

    def _hat(self, m):
        b, h, a = self.body, self.HEAD, self.anc
        _beard(self, a, h)
        # A bronze helmet with a high round crown and a broad brim that
        # flares and falls in folds round the head, lower at the sides.
        cx, z0 = -0.012, h + 0.02
        _dome("helmet_crown", a["bronze"], b, cx, z0, 0.098, 0.14, stretch=1.08, power=2.6)

        def outer(ang):
            return 0.15 + 0.012 * math.cos(4 * ang) - 0.02 * math.cos(ang)

        _brim("helmet_brim", a["bronze"], b, cx, z0 + 0.012, 0.09, outer, lambda ang: 0.04 + 0.025 * abs(math.sin(ang)), thickness=0.01)
        ring(0.099, 0.008, (cx, 0, z0 + 0.03), a["bronze_dull"], parent=b).scale = (1.08, 1, 1)

    def _arms(self, m):
        _short_arms(self, m, self.anc["linen"], m["team"])

    def _bracer(self, m, elbow, side):
        pass

    def _legs(self, m):
        _bare_legs(self, m, self.anc, boots=self.anc["leather"])

    def _tool(self, m):
        a = self.anc
        self.tool = []
        self.spear = empty("spear", parent=self.body)
        self.shaft = empty("shaft", parent=self.spear)
        L = self.SPEAR
        cylinder(0.012, L - 0.16, ((L - 0.16) / 2, 0, 0), a["ash"], verts=8, rot=(0, math.pi / 2, 0), parent=self.shaft)
        cylinder(0.015, 0.05, (L - 0.15, 0, 0), a["iron"], verts=8, radius_top=0.01, rot=(0, math.pi / 2, 0), parent=self.shaft)
        sphere(0.06, (L - 0.07, 0, 0), a["iron"], scale=(1.5, 0.4, 0.14), parent=self.shaft)
        cylinder(0.014, 0.05, (0.0, 0, 0), a["bronze"], verts=8, rot=(0, math.pi / 2, 0), parent=self.shaft)
        self.shield = empty("shield", parent=self.body)
        self._buckler(m, self.shield, javelins=True)
        self.back_shield = empty("back_shield", (-0.16, 0.0, 0.88), parent=self.body)
        self.back_shield.rotation_euler = (0, -0.12, math.pi)
        self._buckler(m, self.back_shield)
        self.carried = [self.spear, self.shield]

    def _buckler(self, m, parent, javelins=False):
        """A small round shield facing +X in its pivot: team face, bronze rim
        and boss; with `javelins`, two spare javelins held behind it."""
        a, r = self.anc, 0.17
        face = (0, math.pi / 2, 0)
        sphere(r - 0.01, (0, 0, 0), m["team"], scale=(0.22, 1, 1), subdiv=3, parent=parent)
        ring(r - 0.008, 0.011, (-0.006, 0, 0), a["bronze"], rot=face, segments=28, parent=parent)
        sphere(0.04, (0.035, 0, 0), a["bronze"], scale=(0.6, 1, 1), parent=parent)
        if javelins:
            for dy, dz in ((0.03, 0.02), (-0.02, 0.05)):
                j = empty("javelin", (-0.07, dy, dz), parent=parent)
                j.rotation_euler = (0, -1.15, 0.0)
                if dy < 0:
                    self.inner_javelin = j
                cylinder(0.009, 1.2, (0.15, 0, 0), a["ash"], verts=6, rot=(0, math.pi / 2, 0), parent=j)
                cylinder(0.012, 0.09, (0.79, 0, 0), a["iron"], verts=6, radius_top=0.001, rot=(0, math.pi / 2, 0), parent=j)

    def _ride(self, anim, t):
        s = math.sin(TAU * t)
        if anim == "attack":
            # Lead with the buckler as the spear draws back, then turn
            # from the hips and drive the point down past the horse's neck.
            k = army._melee_keys([
                (0,     dict(body=(.04,-.08), shaft=(.134,-.286,1.221,.116,.065), shield=(.241,.27,.973,.87))),
                (3/18,  dict(body=(-.03,-.33), shaft=(-.024,-.31,1.298,.075,.04), shield=(.305,.256,1.004,.81))),
                (5/18,  dict(body=(-.08,-.45), shaft=(-.17,-.32,1.34,.033,.05), shield=(.331,.239,1.02,.80))),
                (6/18,  dict(body=(-.02,-.3), shaft=(-.003,-.34,1.31,.104,.063), shield=(.326,.249,1.011,.829))),
                (8/18,  dict(body=(.19,.21), shaft=(.415,-.311,1.176,.304,.061), shield=(.258,.323,.919,.86))),
                (9/18,  dict(body=(.263,.315), shaft=(.536,-.287,1.109,.388,.047), shield=(.222,.339,.87,.92))),
                (11/18, dict(body=(.244,.31), shaft=(.458,-.283,1.049,.521,.059), shield=(.191,.35,.865,1.0))),
                (14/18, dict(body=(.114,.054), shaft=(.228,-.302,1.135,.211,.047), shield=(.217,.31,.922,.938))),
            ], t)
            lean, turn = k["body"]
            self._set_legs(-.2, -.2, spread=.08, roll=.4)
            self._sit(self.HIP_Z, lean, turn)
            if hasattr(self, "wrists"):
                self.head.rotation_euler = (0, -.72*lean, -.8*turn)
            shaft, shield = k["shaft"], k["shield"]
            self._strike(self.spear, shaft[:3], shaft[3], shaft[4], (-.07, -1.13, .51))
            self.shaft.location.x = -self.GRIP
            # Grip the inner javelin. The elbow tracks behind the rim
            # while the rein passes inside it toward the bit.
            self.shield.rotation_euler = self._turn((0, -.31, shield[3]))
            frame = self.shield.rotation_euler.to_matrix()
            axis = frame @ self.inner_javelin.rotation_euler.to_matrix().col[0]
            hand = self._ik(1, shield[:3], (-.28, .429+.25*turn, .475), axis)
            self.shield.location = hand - frame @ self.inner_javelin.location + self.JAVELIN_GRIP*axis
            return
        bob = 0.004 * s if anim == "idle" else 0.014 * math.cos(2 * TAU * t)
        self._astride(0.04 if anim == "idle" else 0.08, 0.0, bob)
        self._spear_at((0.16, -0.24, 0.9 + bob), -1.05, 0.0, self.GRIP - 0.1, pole=(-0.2, -0.6, 0.6))
        self._shield_at((0.18, 0.28, 0.96 + bob), 0.95)

    def rein_hand(self, anim):
        """Where the left hand is, in world space (needs the scene updated)."""
        if anim == "attack" and hasattr(self, "wrists"):
            return self.wrists[1].matrix_world @ Vector((0, -.024, 0))
        return self.elbows[1].matrix_world @ Vector((0.01, 0.0, -self.LOWER + 0.01))


class Horseman(army.Mounted):
    """A light horseman on a dun with a dark mane, ridden bareback on a
    fringed team saddle cloth with a breast strap and a bronze disc on it,
    the reins running to the hand behind his shield."""

    RIDER = HorseRider
    SEAT = (-0.04, 1.04)

    def __init__(self, culture="european"):
        m, a = models.M(), mats()
        self.root = empty("mounted")
        self.horse = army.Horse(parent=self.root, coat="bay", saddle=False)
        _recoat(self.horse, a["coat_dun"])
        h = self.horse
        _cloth(h, m, a, -0.36, 0.16, 0.6)
        breast = ring(0.23, 0.014, (0.33, 0, 0.84), a["leather"], rot=(0, math.pi / 2 + 0.45, 0), parent=h.body, segments=24)
        breast.scale = (1.0, 0.95, 1.05)
        sphere(0.045, (0.5, 0, 0.74), a["bronze"], scale=(0.35, 1, 1), parent=h.body)  # a disc on the breast strap
        girth = ring(0.24, 0.014, (0.06, 0, 0.8), a["leather"], rot=(0, math.pi / 2, 0), parent=h.body, segments=24)
        girth.scale = (1, 0.93, 1.03)
        self.reins = _reins(2, a)
        h.parts = [h.root, *h.root.children_recursive, *self.reins]
        self.rider = self.RIDER(mounted=True)

    def pose(self, anim, t):
        super().pose(anim, t)
        if anim == "row":
            return
        bpy.context.view_layer.update()
        hand = self.rider.rein_hand(anim)
        for r, bit in zip(self.reins, _bits(self.horse)):
            stretch(r, bit, hand)


# The chariot -------------------------------------------------------------------


# The client plays the walk at WALK_CYCLE_SPEED (2 tiles a second) for its
# 8 frames at 12 fps (post.ANIM_FPS, the mounted units' walk), and the map
# draws units at render_all.CITIZEN_SCALE: so a cycle covers this much
# ground, in model units. The wheels roll three quarters of a turn a cycle,
# which sets their size; with four spokes, each frame turns a wheel 3/8 of
# a spoke on, so they seem to roll forward.
WALK_FPS = 12.0
GROUND = 2.0 * (8 / WALK_FPS) / 0.85
SPOKES = 4
TURN = 3 / 4
WHEEL_R = GROUND / (TAU * TURN)

HORSE_X, HORSE_Y = 0.3, 0.27  # where each horse stands
YOKE = (0.62, 1.06)  # the yoke over their withers (x, z)
AXLE_X = -0.82
FLOOR = WHEEL_R + 0.05  # the car's floor, over the axle
CAR_FRONT, CAR_BACK, CAR_HALF = -0.42, -0.93, 0.36
TRACK = 0.5  # each wheel from the middle
RAIL = 0.5  # the car's rail above its floor
ARCHER_AT = (-0.74, -0.15)
DRIVER_AT = (-0.68, 0.16)


def _car_curve(n=13, inset=0.0):
    """The car's D-shaped outline from its back right round the front to its
    back left: [(x, y)]."""
    pts = []
    for i in range(n):
        ang = -math.pi / 2 + math.pi * i / (n - 1)
        c = max(0.0, math.cos(ang))
        x = CAR_BACK + (CAR_FRONT - CAR_BACK - inset) * c**0.75
        y = (CAR_HALF - inset) * math.sin(ang)
        pts.append((x, y))
    return pts


class ChariotBowman(army.Archer):
    """The chariot's archer: a bronze cap with cheek guards and a team
    plume, a coat of bronze scales over a team tunic, and a recurved bow.
    He stands in the car; one loop of `attack` is one shot on the plain
    archer's timing (the arrow vanishes at the loose)."""

    BOW = 0.4
    CAP = "steppe"  # a recurved bow; the cap is his own

    def __init__(self, culture="european", mounted=True):
        self.anc = mats()
        super().__init__(culture, mounted)

    def _sleeve(self, m):
        return m["team"]

    def _torso(self, m):
        b, team, a = self.body, m["team"], self.anc
        cylinder(0.146, 0.17, (0, 0, 0.66), team, verts=20, radius_top=0.124, parent=b)  # tunic skirt
        # The scale coat, to the hips.
        cylinder(0.14, 0.42, (0, 0, 0.9), a["scale"], verts=20, radius_top=0.122, parent=b)
        sphere(0.124, (0, 0, 1.06), a["scale"], scale=(0.84, 1.42, 0.45), parent=b)
        for z in (0.72, 0.84, 0.96):  # rows of scales
            ring(0.14 - (z - 0.69) * 0.06, 0.008, (0, 0, z), a["bronze_dull"], parent=b)
        ring(0.142, 0.012, (0, 0, 0.69), team, parent=b)  # team edging
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        cylinder(0.142, 0.035, (0, 0, 0.82), a["leather"], verts=20, parent=b)  # belt
        # The quiver, across his back.
        q = empty("quiver", (-0.15, -0.04, 0.95), parent=b)
        q.rotation_euler = (0.35, -0.12, 0)
        cylinder(0.05, 0.42, (0, 0, 0), a["leather"], verts=12, radius_top=0.058, parent=q)
        ring(0.058, 0.01, (0, 0, 0.2), team, parent=q)
        for dx, dy in ((0.02, 0.02), (-0.02, 0.02), (0.02, -0.02), (-0.02, -0.02)):
            cylinder(0.005, 0.12, (dx, dy, 0.26), a["ash"], verts=4, parent=q)
            sphere(0.016, (dx, dy, 0.3), a["linen"], scale=(0.4, 0.4, 2.0), subdiv=1, parent=q)

    def _hat(self, m):
        b, h, a = self.body, self.HEAD, self.anc
        _beard(self, a, h)
        sphere(0.097, (-0.018, 0, h + 0.035), a["bronze"], scale=(1.06, 0.98, 0.98), parent=b)
        ring(0.095, 0.01, (-0.018, 0, h + 0.012), a["bronze"], parent=b)
        for side in (-1, 1):
            box((0.05, 0.014, 0.09), (0.04, 0.072 * side, h - 0.035), a["bronze"], rot=(0.1 * side, 0, 0.3 * side), parent=b)
        sphere(0.06, (-0.07, 0, h - 0.04), a["bronze"], scale=(0.7, 1.2, 0.8), parent=b)  # neck guard
        cylinder(0.012, 0.05, (-0.02, 0, h + 0.14), a["bronze"], verts=8, parent=b)
        plume = sphere(0.06, (-0.06, 0, h + 0.19), m["team"], scale=(1.4, 0.5, 0.7), parent=b)
        plume.rotation_euler = (0, 0.4, 0)

    def _legs(self, m):
        _bare_legs(self, m, self.anc)

    def _ride(self, anim, t):
        s = math.sin(TAU * t)
        if anim == "attack":
            self._set_legs(0, 0, spread=.04)
            self._shoot(t, (.546, -.16, 1.152), (-.16, .02, -.045), .45, feet=(-.106, .119))
            # Turn out over the right rail to reload, keeping the stave
            # and elbow clear of the driver's rein hand. Aim ahead again.
            frame = 18 * (t % 1)
            turn = -.60 * army._smooth(min(frame, 17-frame)/4)
            self.body.matrix_basis = Matrix.Rotation(turn, 4, "Z") @ self.body.matrix_basis
            if hasattr(self, "wrists"):
                self.head.rotation_euler.z -= .7*turn
            return
        bob = 0.004 * s if anim == "idle" else 0.012 * abs(math.sin(2 * TAU * t))
        self._set_legs(0.08, -0.08, spread=0.04, drop=0.01)
        self._set_body(bob - 0.01, 0.03)
        self._ik(-1, (0.1, -0.22, 0.88 + bob), (-0.3, -0.5, 0.8))  # on the rail
        h = self._ik(1, (0.18, 0.18, 0.92 + bob), (-0.3, 0.5, 0.6))
        self._bow_at(h, (0.35, -0.6, 0.0))


class Charioteer(army._Armed):
    """The chariot's driver: a team tunic with a leather strap across it, a
    leather cap with a team band, and the reins in both hands."""

    def __init__(self, culture="european", mounted=False):
        self.anc = mats()
        super().__init__(culture, mounted)

    def _torso(self, m):
        b, team, a = self.body, m["team"], self.anc
        cylinder(0.146, 0.17, (0, 0, 0.66), team, verts=20, radius_top=0.122, parent=b)
        cylinder(0.122, 0.34, (0, 0, 0.91), team, verts=20, radius_top=0.112, parent=b)
        sphere(0.118, (0, 0, 1.055), team, scale=(0.82, 1.42, 0.42), parent=b)
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)
        cylinder(0.127, 0.06, (0, 0, 0.8), a["leather"], verts=20, parent=b)  # a broad belt
        strap = MeshBuilder("strap")
        strap.tube([(0.0, 0.13, 1.1), (0.1, 0.09, 1.04), (0.126, 0.0, 0.95), (0.124, -0.09, 0.86), (0.07, -0.13, 0.8)], 0.012, a["leather"], sides=5)
        strap.finish(parent=b)

    def _hat(self, m):
        b, h, a = self.body, self.HEAD, self.anc
        _curls(self, a, h, front=False)
        sphere(0.094, (-0.018, 0, h + 0.045), a["leather"], scale=(1.06, 1.0, 0.78), parent=b)
        ring(0.094, 0.013, (-0.018, 0, h + 0.03), m["team"], parent=b)

    def _arms(self, m):
        _short_arms(self, m, m["team"], self.anc["linen"])

    def _legs(self, m):
        _bare_legs(self, m, self.anc)

    def _tool(self, m):
        self.tool = []

    def pose(self, anim, t):
        """Standing braced, the reins in both hands."""
        self._straighten()
        army.Citizen.pose(self, "idle", t)
        self._unbend_knees()
        s = math.sin(TAU * t)
        walk = anim == "walk"
        bob = 0.012 * abs(math.sin(2 * TAU * t)) if walk else 0.004 * s
        self._set_legs(0.1, -0.1, spread=0.03, drop=0.015)
        self._set_body(bob - 0.015, 0.1 if walk else 0.05)
        pull = 0.03 * s if walk else 0.0
        self._ik(-1, (0.3 + pull, -0.1, 0.98 + bob), (-0.3, -0.5, 0.7))
        self._ik(1, (0.3 - pull, 0.1, 0.98 + bob), (-0.3, 0.5, 0.7))

    def rein_points(self):
        """Where the hands are, in world space (needs the scene updated)."""
        return [e.matrix_world @ Vector((0.012, 0.0, -self.LOWER + 0.012)) for e in self.elbows]


class ChariotArcher:
    """A light chariot: a D-shaped car, open behind, with a bentwood rail
    and sides of team-dyed hide, on two four-spoked wheels at its back; a
    pole from under its floor up to a yoke over the withers of two grey
    horses, each with a team breast band and plume. A driver with the reins and
    an archer stand in the car. The horses trot and the wheels roll for
    `walk`; for `row` the archer rows the citizen's boat alone, and
    everything else is left out, as a horseman's horse is."""

    def __init__(self, culture="european"):
        m, a = models.M(), mats()
        self.m, self.a = m, a
        self.root = empty("chariot")
        self.stride_tiles = GROUND * .85
        self.horses = []
        for side in (-1, 1):
            spot = empty("pair", (HORSE_X, HORSE_Y * side, 0.0), parent=self.root)
            horse = army.Horse(parent=spot, coat="bay", saddle=False, blaze=side > 0)
            _recoat(horse, a["coat_grey"])
            self._harness(horse)
            horse.dress_for_travel()
            horse.stride_tiles = self.stride_tiles
            self.horses.append(horse)
        self.car = empty("car", parent=self.root)
        self._build_car()
        self.wheels = [self._wheel(side) for side in (-1, 1)]
        self._build_pole()
        from era_people import costume
        self.archer = costume(ChariotBowman, "mounted_archer_ancient")(mounted=True)
        self.driver = costume(Charioteer, "driver_ancient")(mounted=True)
        self.driver.root.parent = self.car
        self.driver.root.location = (DRIVER_AT[0], DRIVER_AT[1], FLOOR)
        self.reins = _reins(4, a)

    # Building -----------------------------------------------------------

    def _harness(self, horse):
        m, a = self.m, self.a
        b = horse.body
        # A team breast band, and a girth.
        breast = ring(0.23, 0.02, (0.33, 0, 0.84), m["team"], rot=(0, math.pi / 2 + 0.45, 0), parent=b, segments=24)
        breast.scale = (1.0, 0.95, 1.05)
        girth = ring(0.245, 0.016, (0.12, 0, 0.8), a["leather"], rot=(0, math.pi / 2, 0), parent=b, segments=24)
        girth.scale = (1, 0.93, 1.03)
        # A team plume on the head, between the ears.
        plume = sphere(0.05, (-0.02, 0, 0.12), m["team"], scale=(0.7, 0.45, 1.5), parent=horse.head)
        plume.rotation_euler = (0, -0.3, 0)
        cylinder(0.012, 0.05, (-0.005, 0, 0.06), a["bronze"], verts=8, parent=horse.head)
        horse.parts = [horse.root, *horse.root.children_recursive]

    def _build_car(self):
        a, team, car = self.a, self.m["team"], self.car
        outline = _car_curve()
        # The floor: a D of laced hide on a wooden frame.
        mb = MeshBuilder("floor")
        lo, hi = FLOOR - 0.03, FLOOR
        for (x0, y0), (x1, y1) in zip(outline, outline[1:]):
            mb.hexa([(CAR_BACK, 0, lo), (x0, y0, lo), (x1, y1, lo), (CAR_BACK, 0, lo), (CAR_BACK, 0, hi), (x0, y0, hi), (x1, y1, hi), (CAR_BACK, 0, hi)], a["timber"])
        mb.box((CAR_BACK, 0, FLOOR - 0.015), (0.04, 2 * CAR_HALF + 0.02, 0.04), a["timber"])  # the back bar
        mb.finish(parent=car)
        # The siding: team hide on the front and sides, up to the rail.
        side = MeshBuilder("siding")
        inner = _car_curve(inset=0.012)
        top = FLOOR + RAIL - 0.03
        for k in range(len(outline) - 1):
            (ox0, oy0), (ox1, oy1) = outline[k], outline[k + 1]
            (ix0, iy0), (ix1, iy1) = inner[k], inner[k + 1]
            side.hexa(
                [(ox0, oy0, FLOOR), (ox1, oy1, FLOOR), (ox1, oy1, top), (ox0, oy0, top), (ix0, iy0, FLOOR), (ix1, iy1, FLOOR), (ix1, iy1, top), (ix0, iy0, top)],
                team,
            )
        side.finish(parent=car)
        # The rail, a bentwood hoop over the siding, with posts at its ends
        # and front, and a bar along the bottom edge.
        rail = MeshBuilder("rail")
        rail.tube([(x, y, FLOOR + RAIL) for x, y in outline], 0.02, a["ash"], sides=8)
        for x, y in (outline[0], outline[len(outline) // 2], outline[-1]):
            rail.tube([(x, y, FLOOR), (x, y, FLOOR + RAIL)], 0.016, a["ash"], sides=6)
        rail.tube([(x, y, FLOOR + 0.02) for x, y in outline], 0.016, a["timber"], sides=6)
        rail.finish(parent=car)
        # Bronze studs, and a disc on the front.
        for i in (3, 5, 7, 9):
            x, y = outline[i]
            n = Vector((x - CAR_BACK, y, 0)).normalized()
            sphere(0.018, (x + n.x * 0.01, y + n.y * 0.01, FLOOR + RAIL - 0.08), a["bronze"], subdiv=1, parent=car)
        x, y = outline[len(outline) // 2]
        sphere(0.06, (x + 0.012, 0, FLOOR + 0.26), a["bronze"], scale=(0.3, 1, 1), parent=car)
        # A bow case and a quiver hung on the outside of the car.
        for s, length in ((1, 0.42), (-1, 0.5)):
            case = empty("case", (CAR_BACK + 0.2, s * (CAR_HALF + 0.035), FLOOR + 0.25), parent=car)
            case.rotation_euler = (0, 0.75 if s > 0 else -0.6, 0)
            cylinder(0.065 if s > 0 else 0.05, length, (0, 0, 0), a["dark_leather"], verts=10, radius_top=0.06, parent=case).scale = (1, 0.6, 1)
            ring(0.06, 0.008, (0, 0, length * 0.3), team, parent=case).scale = (1, 0.6, 1)
        # The axle under the back of the car.
        cylinder(0.024, 2 * TRACK + 0.08, (AXLE_X, 0, WHEEL_R), a["timber"], verts=10, rot=(math.pi / 2, 0, 0), parent=car)

    def _wheel(self, side):
        """A light wheel turning about Y: a bent felloe, four spokes and a
        long hub with a linchpin."""
        a, r = self.a, WHEEL_R
        hub = empty("wheel", (AXLE_X, side * TRACK, WHEEL_R), parent=self.root)
        felloe = ring(r - 0.018, 0.02, (0, 0, 0), a["timber"], rot=(math.pi / 2, 0, 0), parent=hub, segments=32)
        felloe.scale = (1, 1, 1.3)
        ring(r - 0.002, 0.008, (0, 0, 0), a["dark_leather"], rot=(math.pi / 2, 0, 0), parent=hub, segments=32)  # rawhide tyre
        cylinder(0.04, 0.16, (0, 0, 0), a["ash"], verts=12, radius_top=0.03, rot=(-side * math.pi / 2, 0, 0), parent=hub)  # hub
        cylinder(0.006, 0.07, (0, side * 0.09, 0), a["bronze"], verts=6, parent=hub)  # linchpin
        for k in range(SPOKES):
            spoke = empty("spoke", parent=hub)
            spoke.rotation_euler = (0, k * TAU / SPOKES, 0)
            box((0.024, 0.02, r - 0.03), (0, 0, (r - 0.03) / 2), a["ash"], parent=spoke)
        return hub

    def _build_pole(self):
        a = self.a
        x0, z0 = CAR_FRONT - 0.05, FLOOR - 0.04
        yx, yz = YOKE
        mb = MeshBuilder("pole")
        pts = [(AXLE_X, 0, FLOOR - 0.04), (x0, 0, z0)]
        for i in range(1, 7):
            u = i / 6
            pts.append((x0 + (yx - x0) * u, 0, z0 + (yz - 0.03 - z0) * u**1.8))
        pts.append((yx + 0.12, 0, yz + 0.04))  # its upturned end
        mb.tube(pts, 0.024, a["timber"], sides=8, radius_end=0.018)
        # The yoke across both horses' withers, with a saddle down each.
        mb.tube([(yx, -HORSE_Y - 0.2, yz + 0.04), (yx, -HORSE_Y, yz), (yx, 0, yz + 0.01), (yx, HORSE_Y, yz), (yx, HORSE_Y + 0.2, yz + 0.04)], 0.026, a["timber"], sides=8)
        for s in (-1, 1):
            for d in (-1, 1):
                mb.tube([(yx, s * HORSE_Y, yz), (yx - 0.01, s * HORSE_Y + d * 0.13, yz - 0.13)], 0.016, a["timber"], sides=6)
            mb.box((yx, s * HORSE_Y, yz + 0.03), (0.04, 0.04, 0.06), a["bronze"])  # the terrets
        self.pole = mb.finish(parent=self.root)

    # Posing -------------------------------------------------------------

    def face(self, direction):
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def _show(self, shown):
        for horse in self.horses:
            horse.show(shown)
        _show(self.car, shown)
        for w in self.wheels:
            _show(w, shown)
        self.pole.hide_render = not shown
        for r in self.reins:
            r.hide_render = not shown

    def pose(self, anim, t):
        archer = self.archer
        if anim == "row":
            self._show(False)
            archer.root.parent = self.root
            archer.root.location = (0, 0, 0)
            _show(archer.root, True)
            archer.mounted = False
            archer.pose("row", t)
            return
        archer.root.parent = self.car
        archer.root.location = (ARCHER_AT[0], ARCHER_AT[1], FLOOR)
        archer.mounted = True
        self._show(True)
        walk = anim == "walk"
        for i, horse in enumerate(self.horses):
            if walk:
                horse.pose("walk", t)
                continue
            horse.pose("idle", t + 0.37 * i)
            if anim == "attack":
                # Tossing their heads as the bow is loosed.
                k = math.sin(math.pi * army._clamp((t % 1.0 - 0.06 * i) / 0.35, 0.0, 1.0))
                horse.neck.rotation_euler = (0, horse.neck.rotation_euler[1] - 0.18 * k, 0.05 * k * (1 if i else -1))
        angle = TAU * TURN * t if walk else 0.0
        for w in self.wheels:
            w.rotation_euler = (0, angle, 0)
        self.car.location = (0, 0, 0.012 * abs(math.sin(2 * TAU * t)) if walk else 0.0)
        self.car.rotation_euler = (0, 0.012 * math.sin(2 * TAU * t) if walk else 0.0, 0)
        archer.pose(anim, t)
        self.driver.pose(anim, t)
        bpy.context.view_layer.update()
        hands = self.driver.rein_points()
        for i, horse in enumerate(self.horses):
            for j, bit in enumerate(_bits(horse)):
                stretch(self.reins[2 * i + j], bit, hands[i])


UNITS = {
    "infantry": Hoplite,
    "archer": Slinger,
    "scout": Pathfinder,
    "cavalry": Horseman,
    "mounted_archer": ChariotArcher,
}

# The hoplite's crest stands higher than the plain spearman's cap, and the
# chariot is longer than a horse: their portraits are framed wider.
PORTRAIT_FRAMING = {
    "infantry": ((0, 0, 1.24), 0.98),
    "mounted_archer": ((0.05, 0, 0.9), 2.9),
}
