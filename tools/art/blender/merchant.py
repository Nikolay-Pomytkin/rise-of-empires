"""The merchant: a travelling trader on foot, trained at the market, who
walks to a rare resource (horses, spices, gems...) and sets up shop beside
it. One look for every culture and era.

On foot (`Merchant`, the unit sheets `merchant`) he is the citizen's rig in
a long umber coat, under a tall wooden pack frame that rises above his
wide-brimmed hat, loaded with a chest and a big bundle in the team cloth, a
rolled rug across its top and a copper kettle swinging at its side, a long walking staff in his right hand, his
left on a shoulder strap. The pack, the staff and the hat tell him from a
citizen (straw hat, team tunic), a scout (team hooded cape) and the
caravan (a mule and cart) at a glance. Animations:

- `idle`: standing, leaning on the planted staff, shifting under the load
  and looking about.
- `walk`: a laden walk, not the citizen's jog: each foot planted by IK
  while it is down and moving back at the ground's speed (`GROUND`), a low
  swing between, the hips rising over each planted leg; the staff planted
  with the left foot and swung forward with the right; the pack settling
  and the kettle swinging each step. It is drawn for `WALK_FPS`, which
  post.UNIT_CFG must give it too: at 16 fps a stride is a walker's, not a
  runner's.
- `row`: across water (once his owner has a dockyard) he rows the
  citizen's little boat as the scout does, the pack still on his back and
  its chest standing in the stern, which is cleared of the citizen's sack,
  keg and stern thwart to make room; the staff is stowed out of sight.

He never fights, so he has no `attack`.

Deployed, he packs down into a small camp beside the site (`camp`, the
static sprite `merchant_camp`): a striped awning on four poles over a
trestle counter of goods, a canvas back cloth, crates, sacks and a barrel,
a rug of spice baskets in front, his bales in the team cloth beside it
and a pennant on a tall pole. No people.

Team colour: the sash, the hat band and the cloth over the pack; at the
camp the awning's stripes and valance, the pennant and the bales.

Built at the origin facing +X, standing on Z = 0. The rig has a `root`,
`face(direction)` and `pose(anim, t)` for render_all.py.
"""

import math

import bpy
from mathutils import Vector

from army import _aim
from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere, tint
from models import BM, Citizen, _barrel, _crate, _root, _sack, show

# The client plays the walk at WALK_CYCLE_SPEED (2 tiles a second, sped up
# or slowed to the unit's own pace) for its 8 frames at WALK_FPS, which
# post.UNIT_CFG must give it too, and the map draws him at
# render_all.CITIZEN_SCALE: so one cycle (two steps) covers this much
# ground, in model units, whatever his speed.
WALK_FPS = 16.0
MAP_SCALE = 0.85
GROUND = 2.0 * (8 / WALK_FPS) / MAP_SCALE
STANCE = 0.58  # of the cycle, each foot on the ground (a walk: both down a while)
STRIDE = GROUND * STANCE  # how far a planted foot moves back under the hip
LIFT = 0.075  # how high a foot swings
REACH = 0.652  # a straight leg, hip to sole (just short of KNEE + SHIN)
CARRY_HIP = 0.6  # hip height over a planted leg: knees a little bent under the load
LEAN = 0.17  # forward, against the pack

STAFF_LEN = 1.62
STAFF_Y = -0.3  # the staff's tip, off to his right
STAFF_DOWN = 0.4  # of the cycle, the staff on the ground
STAFF_SPAN = GROUND * STAFF_DOWN  # so it moves this far back while down
STAFF_AHEAD = 0.3  # where it comes down, ahead of the hips

# render_all.UNITS: the pack and the staff rise well above his head.
BOUNDS = ((-1.0, -1.0, 0.0), (1.0, 1.0, 2.0))


def mats():
    """The merchant's own materials, on top of the buildings' palette."""
    m = BM()
    m.update(
        {
            "coat": paint("merchant_coat", (0.34, 0.24, 0.16), (0.2, 0.13, 0.08), scale=8),
            "facing": paint("merchant_facing", (0.52, 0.38, 0.24), (0.36, 0.25, 0.14), scale=10),
            "felt": paint("merchant_felt", (0.2, 0.16, 0.12), (0.11, 0.08, 0.06), scale=10),
            "copper": paint("merchant_copper", (0.78, 0.45, 0.25), (0.52, 0.26, 0.13), scale=6, roughness=0.35, metallic=0.7),
            "brass": paint("merchant_brass", (0.86, 0.66, 0.3), (0.62, 0.44, 0.16), roughness=0.35, metallic=0.6),
            "frame": paint("merchant_frame", (0.62, 0.46, 0.28), (0.44, 0.3, 0.16), scale=12),
            "madder": paint("merchant_madder", (0.5, 0.14, 0.1), (0.32, 0.07, 0.05), scale=10),
            "ochre": paint("merchant_ochre", (0.84, 0.6, 0.2), (0.62, 0.4, 0.1), scale=10),
            "indigo": paint("merchant_indigo", (0.18, 0.2, 0.38), (0.1, 0.11, 0.22), scale=10),
            "cream": paint("merchant_cream", (0.92, 0.87, 0.74), (0.74, 0.68, 0.54), scale=10),
            "beard": paint("merchant_beard", (0.42, 0.3, 0.2), (0.26, 0.18, 0.11), scale=14),
            "saffron": paint("spice_saffron", (0.96, 0.58, 0.1), (0.78, 0.4, 0.05), scale=18),
            "paprika": paint("spice_paprika", (0.74, 0.18, 0.08), (0.52, 0.1, 0.04), scale=18),
            "turmeric": paint("spice_turmeric", (0.98, 0.8, 0.22), (0.8, 0.6, 0.1), scale=18),
            "herb": paint("spice_herb", (0.42, 0.52, 0.2), (0.26, 0.34, 0.12), scale=18),
            "basket": paint("merchant_basket", (0.7, 0.54, 0.3), (0.5, 0.36, 0.18), scale=24),
        }
    )
    return m


def _smooth(w):
    return w * w * (3 - 2 * w)


def _rolled_rug(m, parent, loc, length, r, axis="y"):
    """A rolled rug: madder, ochre and indigo bands round a roll lying
    along `axis`, its fringe at the ends."""
    rot = (math.pi / 2, 0, 0) if axis == "y" else (0, math.pi / 2, 0)
    roll = empty("rug_roll", loc, parent=parent)
    roll.rotation_euler = rot
    bands = (m["madder"], m["ochre"], m["madder"], m["indigo"], m["madder"], m["ochre"], m["madder"])
    for k, mat in enumerate(bands):
        seg = length / len(bands)
        cylinder(r, seg + 0.002, (0, 0, -length / 2 + seg * (k + 0.5)), mat, verts=14, parent=roll)
    for s in (-1, 1):
        cylinder(r * 0.55, 0.004, (0, 0, s * (length / 2 + 0.002)), m["cream"], verts=12, parent=roll)  # the spiral's end
        cylinder(r * 0.9, 0.03, (0, 0, s * (length / 2 + 0.015)), m["cream"], verts=12, radius_top=r * 0.7, parent=roll)  # fringe
    return roll


def _kettle(m, parent, loc, r=0.05):
    """A copper kettle hanging from its bail, which hooks on at `loc`
    (its empty swings about X)."""
    hook = empty("kettle", loc, parent=parent)
    sphere(r, (0, 0, -0.09), m["copper"], scale=(1.0, 1.0, 0.8), parent=hook)
    cylinder(r * 0.7, 0.03, (0, 0, -0.045), m["copper"], verts=12, radius_top=r * 0.45, parent=hook)  # shoulder
    sphere(r * 0.3, (0, 0, -0.03), m["iron"], subdiv=1, parent=hook)  # lid knob
    spout = cylinder(0.008, 0.06, (r * 0.95, 0, -0.085), m["copper"], verts=6, radius_top=0.005, rot=(0, 0.9, 0), parent=hook)
    spout.name = "spout"
    ring(r * 0.7, 0.004, (0, 0, -0.04), m["iron"], rot=(math.pi / 2, 0, 0), parent=hook, segments=12)  # bail
    return hook


def _bundle(size, loc, mat, parent=None, soft=0.04, rot=(0, 0, 0)):
    """A soft bundle wrapped in cloth: a box with well rounded edges."""
    obj = box(size, loc, mat, rot=rot, parent=parent, bevel=False)
    mod = obj.modifiers.new("soft", "BEVEL")
    mod.width = min(soft, min(size) * 0.45)
    mod.segments = 3
    return obj


def _lashing(m, mb, x0, x1, y0, y1, z0, z1, along="z", at=0.5):
    """A rope round a soft bundle (x0..x1, y0..y1, z0..z1): a band round
    it at `at` of its height (`along` z), or over the top and down its
    sides at `at` of its depth (`along` x)."""
    t, c = 0.006, 0.03  # off the cloth, and how far its corners are rounded
    if along == "z":
        z = z0 + (z1 - z0) * at
        pts = [
            (x0 + c, y0 - t, z),
            (x1 - c, y0 - t, z),
            (x1 + t, y0 + c, z),
            (x1 + t, y1 - c, z),
            (x1 - c, y1 + t, z),
            (x0 + c, y1 + t, z),
            (x0 - t, y1 - c, z),
            (x0 - t, y0 + c, z),
            (x0 + c, y0 - t, z),
        ]
    else:
        x = x0 + (x1 - x0) * at
        pts = [(x, y0 - t, z0 + c), (x, y0 - t, z1 - c), (x, y0 + c, z1 + t), (x, y1 - c, z1 + t), (x, y1 + t, z1 - c), (x, y1 + t, z0 + c)]
    mb.tube(pts, 0.009, m["rope"], sides=5)


def pack(m, parent, loc=(0, 0, 0), tilt=-0.08):
    """The merchant's pack: a frame of two uprights and cross-bars with a
    shelf at the foot, loaded with an iron-bound chest and over it a big
    soft bundle in the team cloth, roped on, a rolled rug across the top, a
    lantern on its right side and a kettle (returned, to swing) on its
    left. Built against its uprights at x = 0, the load toward -X, the
    shelf at z = 0, leaning back by `tilt`. Returns (pack empty, kettle)."""
    p = empty("pack", loc, parent=parent)
    p.rotation_euler = (0, tilt, 0)
    wood, team = m["frame"], m["team"]
    top = 1.02
    for y in (-0.12, 0.12):
        box((0.034, 0.03, top), (0, y, top / 2), wood, parent=p)
        sphere(0.024, (0, y, top + 0.012), wood, subdiv=1, parent=p)  # knobs
    for z in (0.06, 0.42, 0.78, top - 0.05):
        box((0.026, 0.27, 0.026), (0.004, 0, z), wood, parent=p)
    box((0.29, 0.3, 0.026), (-0.13, 0, 0.0), wood, parent=p)  # the shelf
    for y in (-0.12, 0.12):  # its braces
        mb = MeshBuilder("brace")
        mb.tube([(-0.26, y, 0.01), (-0.01, y, 0.3)], 0.01, wood, sides=5)
        mb.finish(parent=p)
    # The chest on the shelf: planks, iron bands and corners.
    cx0, cx1, cw, ch = -0.265, -0.025, 0.3, 0.2
    box((cx1 - cx0, cw, ch), ((cx0 + cx1) / 2, 0, 0.013 + ch / 2), m["wood"], parent=p)
    for y in (-0.08, 0.08):
        box((cx1 - cx0 + 0.008, 0.022, ch + 0.008), ((cx0 + cx1) / 2, y, 0.013 + ch / 2), m["iron"], parent=p)
    box((0.006, 0.05, 0.045), (cx0 - 0.003, 0, 0.013 + ch * 0.7), m["brass"], parent=p, bevel=False)  # its lock
    # Over it the big bundle in the team cloth, bulging past the frame,
    # roped on.
    x0, x1, y0, y1, z0, z1 = -0.29, -0.015, -0.18, 0.18, ch + 0.013, 0.76
    _bundle((x1 - x0, y1 - y0, z1 - z0), ((x0 + x1) / 2, 0, (z0 + z1) / 2), team, parent=p, soft=0.05)
    lash = MeshBuilder("lashing")
    for at in (0.25, 0.72):
        _lashing(m, lash, x0, x1, y0, y1, z0, z1, "z", at)
    _lashing(m, lash, x0, x1, y0, y1, z0, z1, "x", 0.5)
    lash.finish(parent=p)
    # The rolled rug across the top, on the uprights' knobs.
    _rolled_rug(m, p, (-0.13, 0, 0.83), 0.46, 0.064)
    # A lantern on the right upright, a pair of cups and a kettle on the left.
    lantern = empty("lantern", (-0.05, -0.225, 0.62), parent=p)
    box((0.06, 0.06, 0.08), (0, 0, -0.06), m["glass"], parent=lantern)
    cylinder(0.042, 0.02, (0, 0, -0.012), m["iron"], verts=8, radius_top=0.015, parent=lantern)
    box((0.07, 0.07, 0.012), (0, 0, -0.1), m["iron"], parent=lantern)
    ring(0.018, 0.004, (0, 0, 0.01), m["iron"], rot=(math.pi / 2, 0, 0), parent=lantern, segments=10)
    for z in (0.3, 0.36):
        cylinder(0.022, 0.04, (-0.04, 0.205, z), m["copper"], verts=10, radius_top=0.026, parent=p)
    kettle = _kettle(m, p, (-0.1, 0.235, 0.6))
    return p, kettle


class Merchant(Citizen):
    """The merchant on the citizen's rig (see the module's docstring)."""

    BUILDS = False

    def __init__(self):
        self.m = mats()
        self.coat = self.m["coat"]
        super().__init__("european", boat=True)
        m = self.m
        # His pack rides in the stern while he rows: clear the citizen's
        # stern thwart and the sack and keg on it.
        for part in [p for p in self.boat if p.location.x < -0.38]:
            self.boat.remove(part)
            for obj in (*part.children_recursive, part):
                bpy.data.objects.remove(obj, do_unlink=True)
        # The pack, against his back, and its straps over his shoulders.
        self.pack, self.kettle = pack(m, self.body, (-0.19, 0, 0.6))
        straps = MeshBuilder("straps")
        for s in (-1, 1):
            straps.tube(
                [
                    (-0.19, 0.11 * s, 1.1),
                    (-0.08, 0.105 * s, 1.135),
                    (0.03, 0.1 * s, 1.12),
                    (0.105, 0.09 * s, 1.04),
                    (0.122, 0.095 * s, 0.93),
                    (0.11, 0.115 * s, 0.85),
                    (0.0, 0.135 * s, 0.79),
                    (-0.13, 0.125 * s, 0.7),
                    (-0.195, 0.12 * s, 0.64),
                ],
                0.013,
                m["leather"],
                sides=5,
            )
        straps.finish(parent=self.body)
        # The staff, built from its foot up along +Z (posed by `_aim`).
        self.staff = empty("staff", parent=self.root)
        cylinder(0.017, STAFF_LEN, (0, 0, STAFF_LEN / 2), m["timber"], verts=8, radius_top=0.014, parent=self.staff)
        cylinder(0.02, 0.05, (0, 0, 0.025), m["iron"], verts=8, radius_top=0.018, parent=self.staff)  # ferrule
        sphere(0.028, (0, 0, STAFF_LEN + 0.01), m["timber"], subdiv=1, scale=(1.0, 1.0, 1.3), parent=self.staff)
        ring(0.019, 0.006, (0, 0, STAFF_LEN - 0.12), m["leather"], parent=self.staff, segments=10)  # grip wrap
        self.pose("idle", 0.0)

    # Clothes ----------------------------------------------------------------

    def _torso(self, m):
        m = self.m
        b, coat, team = self.body, self.coat, m["team"]
        # The long coat: skirts flaring to just above the knee, the body and
        # the shoulders, with a darker hem and turned-back cuffs (`_arms`).
        cylinder(0.172, 0.37, (0, 0, 0.615), coat, verts=24, radius_top=0.13, parent=b)
        ring(0.17, 0.011, (0, 0, 0.435), tint(coat, 0.75), parent=b, segments=28)
        cylinder(0.126, 0.3, (0, 0, 0.93), coat, verts=20, radius_top=0.115, parent=b)
        sphere(0.12, (0, 0, 1.055), coat, scale=(0.82, 1.42, 0.42), parent=b)
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        # A linen shirt at the throat, under a stand-up collar of the facing.
        ring(0.042, 0.014, (0.004, 0, 1.112), m["cream"], parent=b, segments=16)
        collar = cylinder(0.062, 0.05, (-0.006, 0, 1.125), m["facing"], verts=16, radius_top=0.066, parent=b)
        collar.scale = (1.0, 1.15, 1.0)
        # Where the coat closes, and its buttons.
        for z, r in ((0.88, 0.126), (0.95, 0.123), (1.02, 0.119)):
            sphere(0.011, (r + 0.002, 0.012, z), m["brass"], subdiv=1, parent=b)
        box((0.01, 0.016, 0.3), (0.125, -0.006, 0.92), tint(coat, 0.7), parent=b, bevel=False)
        # The team sash round the waist, knotted on the left hip with its
        # ends hanging.
        cylinder(0.136, 0.075, (0, 0, 0.8), team, verts=24, parent=b)
        sphere(0.03, (0.05, 0.13, 0.795), team, scale=(1.0, 0.8, 0.9), parent=b)
        box((0.03, 0.022, 0.17), (0.055, 0.145, 0.7), team, rot=(0.12, 0.08, 0), parent=b)
        box((0.03, 0.022, 0.14), (0.02, 0.15, 0.71), team, rot=(0.2, -0.05, 0), parent=b)
        # A fat purse on the right hip, under the sash.
        sphere(0.04, (0.06, -0.14, 0.72), m["leather"], scale=(0.9, 0.7, 1.15), parent=b)
        ring(0.016, 0.005, (0.06, -0.14, 0.765), m["brass"], parent=b, segments=10)

    def _hat(self, m):
        m = self.m
        b, felt = self.body, m["felt"]
        H, R = self._hz, (lambda r: r * self._HAT)
        # A full beard and moustache.
        sphere(0.055, (0.04, 0, self.HEAD - 0.06), m["beard"], scale=(0.85, 1.2, 0.9), parent=b)
        sphere(0.02, (0.082, 0, self.HEAD - 0.034), m["beard"], scale=(0.6, 1.8, 0.5), parent=b)
        # A wide felt brim that droops toward its edge, a low round crown
        # and a team band, the whole hat pushed back a little so the face
        # shows under it.
        hat = empty("hat", (0, 0, H(1.2)), parent=b)
        hat.rotation_euler = (0, -0.16, 0)
        z = lambda v: H(v) - H(1.2)  # noqa: E731
        cylinder(R(0.31), R(0.05), (0, 0, z(1.205)), felt, verts=32, radius_top=R(0.14), parent=hat)
        ring(R(0.305), R(0.01), (0, 0, z(1.181)), felt, segments=36, parent=hat)
        cylinder(R(0.12), R(0.12), (0, 0, z(1.28)), felt, verts=20, radius_top=R(0.105), parent=hat)
        sphere(R(0.106), (0, 0, z(1.335)), felt, scale=(1.0, 1.0, 0.42), parent=hat)
        cylinder(R(0.123), R(0.04), (0, 0, z(1.245)), m["team"], verts=20, parent=hat)

    def _arms(self, m):
        # Coat sleeves, not the team colour.
        super()._arms({**m, "team": self.coat})
        # The coat's sleeves go down to the wrist (the citizen's are rolled
        # up), with turned-back cuffs of the facing.
        for e in self.elbows:
            sphere(0.037, (0, 0, 0), self.coat, parent=e)
            cylinder(0.04, 0.2, (0, 0, -0.1), self.coat, verts=12, radius_top=0.037, parent=e)
            ring(0.04, 0.014, (0, 0, -0.195), self.m["facing"], parent=e, segments=14)

    def _tool(self, m):
        self.tool = []

    # Posing -----------------------------------------------------------------

    def _body_point(self, p):
        """A point in the body's frame, in the root's coordinates."""
        return Vector(self.body.location) + self.body.rotation_euler.to_matrix() @ Vector(p)

    def _place_staff(self, tip, hand):
        """Put the staff's foot at `tip` and the right hand on it at `hand`."""
        _aim(self.staff, tip, Vector(hand) - Vector(tip))
        self._arm_to(-1, hand)

    @staticmethod
    def _foot(q):
        """A foot `q` of the way through its cycle from landing: how far
        ahead of the hip it is, how high, and whether it is down."""
        q %= 1.0
        half = STRIDE / 2
        if q < STANCE:
            return half - GROUND * q, 0.0, True
        w = (q - STANCE) / (1 - STANCE)
        return -half + STRIDE * _smooth(w), LIFT * math.sin(math.pi * w) ** 0.8, False

    def _walk(self, t):
        feet = [self._foot(t), self._foot(t + 0.5)]  # right lands at 0, left at 0.5
        # The hips ride over the planted legs, highest over an upright one.
        hip = CARRY_HIP
        for x, _, down in feet:
            if down:
                hip = min(hip, math.sqrt(REACH * REACH - x * x))
        step = 4 * math.pi * t
        self._sit(hip, LEAN + 0.02 * math.cos(step), twist=0.06 * math.sin(2 * math.pi * t))
        for i, (x, z, _) in enumerate(feet):
            thigh, knee = self._leg_to(x, z - hip)
            self.legs[i].rotation_euler = (0, thigh, 0)
            self.knees[i].rotation_euler = (0, knee, 0)
        # The staff comes down with the left foot and is swung forward with
        # the right.
        u = (t - 0.5) % 1.0
        if u < STAFF_DOWN:
            sx, sz, lift = STAFF_AHEAD - GROUND * u, 0.0, 0.0
        else:
            w = (u - STAFF_DOWN) / (1 - STAFF_DOWN)
            sx = STAFF_AHEAD - STAFF_SPAN + STAFF_SPAN * _smooth(w)
            lift = math.sin(math.pi * w)
            sz = 0.08 * lift
        # The hand goes with the staff a little, the elbow at his side.
        self._place_staff((sx, STAFF_Y, sz), (0.35 + 0.3 * (sx - STAFF_AHEAD), -0.22, 0.75 + 0.04 * lift))
        # The left hand on the strap; the load settles each step and the
        # kettle swings.
        self._arm_to(1, self._body_point((0.15, 0.1, 0.93)))
        self.pack.rotation_euler = (0, -0.08 - 0.025 * math.cos(step), 0)
        self.kettle.rotation_euler = (0.25 * math.sin(2 * math.pi * t), 0.15 * math.sin(step + 0.6), 0)

    def _idle(self, t):
        """Leaning on the planted staff, shifting under the load and
        looking about."""
        s = math.sin(2 * math.pi * t)
        hip = 0.635 + 0.004 * math.cos(2 * math.pi * t)
        self._stand(hip, 0.12 + 0.025 * s, twist=0.08 * math.sin(2 * math.pi * t + 0.9), feet=(-0.08, 0.1))
        for i, side in enumerate((-1, 1)):
            self.legs[i].rotation_euler = (0.05 * side, self.legs[i].rotation_euler[1], 0)
        self._place_staff((0.36, STAFF_Y, 0.0), (0.31, -0.24, 0.8 + 0.012 * s))
        self._arm_to(1, self._body_point((0.15, 0.1, 0.93)))
        self.pack.rotation_euler = (0, -0.08 - 0.012 * s, 0)
        self.kettle.rotation_euler = (0.06 * math.sin(2 * math.pi * t + 0.5), 0, 0)

    def pose(self, anim, t):
        rowing = anim == "row"
        for joint in self.knees + self.elbows + self.arms + self.legs:
            joint.rotation_euler = (0, 0, 0)
        for leg in self.legs:
            leg.location.z = self.HIP_Z
        # The boat and its oars show only in `row`, the staff everywhere else.
        for part in self.boat:
            show(part, rowing)
        for oar in self.oars:
            oar.hide(not rowing)
        show(self.staff, not rowing)
        if rowing:
            # The citizen's stroke (`ToyCitizen._row`), the load swaying
            # with it.
            self._row(t)
            self.pack.rotation_euler = (0, -0.08 + 0.03 * math.sin(2 * math.pi * t), 0)
            self.kettle.rotation_euler = (0.15 * math.sin(2 * math.pi * t + 0.8), 0, 0)
        elif anim == "walk":
            self._walk(t)
        else:
            self._idle(t)


# The camp ----------------------------------------------------------------------


def _awning(m, x0, x1, y0, y1, z_back, z_front, stripes=7, sag=0.025):
    """A canvas awning from its back edge (x1, high) down to its front
    (x0, low), across y0..y1, sagging a little between, in stripes of team
    colour and canvas, with a scalloped team valance along the front."""
    mb = MeshBuilder("awning")
    t = 0.012
    n = 6

    def at(u, v):
        x = x1 + (x0 - x1) * u
        z = z_back + (z_front - z_back) * u - sag * math.sin(math.pi * u) * (0.6 + 0.4 * math.sin(math.pi * v))
        return Vector((x, y0 + (y1 - y0) * v, z))

    for k in range(stripes):
        mat = m["team"] if k % 2 == 0 else m["canvas"]
        v0, v1 = k / stripes, (k + 1) / stripes
        for j in range(n):
            u0, u1 = j / n, (j + 1) / n
            lo = [at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)]
            hi = [p + Vector((0, 0, t)) for p in lo]
            mb.hexa(lo + hi, mat)
    # The valance: a band hanging from the front edge, scalloped below.
    scallops = stripes * 2
    for k in range(scallops):
        v0, v1 = k / scallops, (k + 1) / scallops
        a, b = at(1.0, v0), at(1.0, v1)
        depth = 0.075
        lo = [a + Vector((-0.004, 0, -depth)), b + Vector((-0.004, 0, -depth)), b + Vector((-0.004, 0, t)), a + Vector((-0.004, 0, t))]
        hi = [p + Vector((-0.01, 0, 0)) for p in lo]
        mb.hexa(lo + hi, m["team"])
        mid = (a + b) / 2
        tip = [mid + Vector((-0.004, -0.018, -depth)), mid + Vector((-0.004, 0.018, -depth)), mid + Vector((-0.004, 0.006, -depth - 0.03)), mid + Vector((-0.004, -0.006, -depth - 0.03))]
        mb.hexa(tip + [p + Vector((-0.01, 0, 0)) for p in tip], m["team"])
    return mb.finish()


def _spice_basket(m, x, y, spice, r=0.06):
    """A shallow round basket heaped with a cone of spice."""
    cylinder(r * 0.85, 0.045, (x, y, 0.03), m["basket"], verts=16, radius_top=r, smooth=True)
    ring(r, 0.008, (x, y, 0.052), m["basket"], segments=18)
    cylinder(r * 0.92, r * 0.85, (x, y, 0.05 + r * 0.42), m[spice], verts=16, radius_top=0.006)


def _bolt(m, x, y, z, mat, length=0.2, r=0.03, rot=0.0):
    """A bolt of cloth lying on its side."""
    cylinder(r, length, (x, y, z + r), mat, verts=12, rot=(math.pi / 2, 0, rot))


def _jar(m, x, y, z=0.0, h=0.09, mat="roof_tile"):
    sphere(h * 0.42, (x, y, z + h * 0.42), m[mat], scale=(1, 1, 1.1), subdiv=2)
    cylinder(h * 0.16, h * 0.22, (x, y, z + h * 0.92), m[mat], verts=10)
    ring(h * 0.17, 0.006, (x, y, z + h * 1.02), m[mat], segments=10)


def _scales(m, x, y, z):
    """A merchant's balance on the counter."""
    cylinder(0.006, 0.12, (x, y, z + 0.06), m["brass"], verts=6)
    box((0.006, 0.14, 0.006), (x, y, z + 0.12), m["brass"], bevel=False)
    for s in (-1, 1):
        cylinder(0.002, 0.05, (x, y + 0.07 * s, z + 0.095), m["brass"], verts=4)
        cylinder(0.03, 0.008, (x, y + 0.07 * s, z + 0.07), m["brass"], verts=12, radius_top=0.024)
    cylinder(0.03, 0.01, (x, y, z + 0.005), m["timber"], verts=12)


def camp():
    """The merchant's camp (see the module's docstring), about 1.1 tiles
    across and under a tile tall. The awning opens toward -X, which the
    game's camera sees from the lower left, with its -Y side (lower right)
    open too; the tall things stand at the back (+X, +Y)."""
    m = mats()
    # The awning on four poles, high at the back, and the canvas back cloth.
    xb, xf, yl, yr = 0.3, -0.2, 0.36, -0.4
    zb, zf = 0.74, 0.58
    for x, z in ((xb, zb), (xf, zf)):
        for y in (yl, yr):
            cylinder(0.018, z + 0.03, (x, y, (z + 0.03) / 2), m["timber"], verts=8)
            sphere(0.022, (x, y, z + 0.035), m["timber"], subdiv=1)
    for y in (yl, yr):  # guy ropes to pegs
        mb = MeshBuilder("guys")
        mb.tube([(xf, y, zf), (xf - 0.16, y + 0.05 * (1 if y > 0 else -1), 0.0)], 0.005, m["rope"], sides=4)
        mb.finish()
        box((0.02, 0.02, 0.04), (xf - 0.16, y + 0.05 * (1 if y > 0 else -1), 0.015), m["wood"])
    _awning(m, xf - 0.06, xb + 0.04, yr - 0.04, yl + 0.04, zb + 0.03, zf - 0.02)
    # The back cloth, hanging behind the counter, and a side cloth on +Y.
    box((0.012, yl - yr, zb - 0.06), (xb + 0.01, (yl + yr) / 2, (zb - 0.06) / 2 + 0.04), m["canvas"])
    box((xb - xf - 0.02, 0.012, 0.5), ((xb + xf) / 2, yl + 0.012, 0.31), m["canvas"], rot=(0.02, 0, 0))
    # The counter: planks on two trestles, and its goods.
    cx, cw = 0.0, 0.2
    ctop = 0.3
    box((cw, 0.62, 0.025), (cx, -0.03, ctop - 0.0125), m["wood"])
    box((cw - 0.02, 0.6, 0.012), (cx, -0.03, ctop - 0.03), m["timber"])
    for y in (-0.27, 0.2):
        mb = MeshBuilder("trestle")
        for sx in (-1, 1):
            mb.tube([(cx + 0.03 * sx, y, ctop - 0.03), (cx + 0.08 * sx, y, 0.0)], 0.012, m["timber"], sides=5)
        mb.finish()
    _bolt(m, cx + 0.02, -0.24, ctop, m["indigo"], length=0.16, rot=0.2)
    _bolt(m, cx - 0.02, -0.2, ctop + 0.05, m["madder"], length=0.15, rot=-0.1)
    _bolt(m, cx + 0.04, -0.16, ctop, m["cream"], length=0.15, rot=0.1)
    _scales(m, cx, 0.0, ctop)
    for k, (y, mat) in enumerate(((0.12, "roof_tile"), (0.18, "copper"), (0.235, "roof_tile"))):
        _jar(m, cx + (0.03 if k % 2 else -0.03), y, ctop, h=0.09 + 0.02 * (k % 2), mat=mat)
    # A small open chest of coins at the counter's end.
    box((0.08, 0.1, 0.05), (cx - 0.04, -0.33, ctop + 0.025), m["timber"])
    box((0.07, 0.09, 0.012), (cx - 0.04, -0.33, ctop + 0.046), m["gold"], bevel=False)
    box((0.08, 0.012, 0.06), (cx - 0.02, -0.385, ctop + 0.08), m["timber"], rot=(0.5, 0, 0))
    # Stock behind it: crates and a barrel under the awning.
    _crate(m, 0.2, -0.24, s=0.16, rot=0.2)
    _crate(m, 0.21, -0.25, s=0.13, rot=-0.15, z=0.16)
    _crate(m, 0.2, 0.05, s=0.17, rot=-0.1)
    _sack(m, 0.21, 0.24, rot=0.5, r=0.08)
    _barrel(m, 0.17, 0.2, z=0.0, r=0.06, h=0.17)
    # Outside on the lower right: his bales in the team cloth, as they came
    # off his pack, roped, sacks and a barrel.
    for (x, y, rot), (w, d, h), z in (((0.1, -0.5, 0.3), (0.22, 0.27, 0.15), 0.0), ((0.11, -0.5, -0.25), (0.16, 0.2, 0.11), 0.15)):
        bale = _root(x, y, z, rot)
        _bundle((w, d, h), (0, 0, h / 2), m["team"], parent=bale, soft=0.035)
        mb = MeshBuilder("bale_rope")
        _lashing(m, mb, -w / 2, w / 2, -d / 2, d / 2, 0.0, h, "x", 0.3)
        _lashing(m, mb, -w / 2, w / 2, -d / 2, d / 2, 0.0, h, "x", 0.7)
        mb.finish(parent=bale)
    _sack(m, -0.1, -0.48, rot=0.3, r=0.075)
    _sack(m, -0.17, -0.41, rot=1.1, r=0.06)
    _barrel(m, 0.3, -0.45, r=0.065, h=0.19)
    # In front, a rug laid on the ground with baskets of spice, a jar and
    # a rolled carpet.
    rx0, rx1, ry0, ry1 = -0.52, -0.24, -0.34, 0.24
    box((rx1 - rx0, ry1 - ry0, 0.01), ((rx0 + rx1) / 2, (ry0 + ry1) / 2, 0.005), m["madder"], bevel=False)
    box((rx1 - rx0 - 0.06, ry1 - ry0 - 0.06, 0.012), ((rx0 + rx1) / 2, (ry0 + ry1) / 2, 0.006), m["indigo"], bevel=False)
    box((rx1 - rx0 - 0.12, ry1 - ry0 - 0.12, 0.014), ((rx0 + rx1) / 2, (ry0 + ry1) / 2, 0.007), m["ochre"], bevel=False)
    for (x, y), spice in zip(((-0.44, -0.22), (-0.44, -0.07), (-0.44, 0.08), (-0.32, -0.15), (-0.32, 0.01)), ("saffron", "paprika", "turmeric", "herb", "saffron")):
        _spice_basket(m, x, y, spice, r=0.055)
    _jar(m, -0.31, 0.16, h=0.12, mat="copper")
    _rolled_rug(m, None, (-0.47, 0.17, 0.045), 0.2, 0.04, axis="x").rotation_euler = (0, math.pi / 2, 0.4)
    # A team pennant on a tall pole at the back corner.
    px, py, pole = xb + 0.06, yl + 0.06, 0.95
    cylinder(0.016, pole, (px, py, pole / 2), m["timber"], verts=8)
    sphere(0.024, (px, py, pole + 0.01), m["brass"], subdiv=1)
    flag = _root(px, py, pole - 0.03, math.radians(110))
    box((0.24, 0.012, 0.14), (0.13, 0, -0.07), m["team"], parent=flag, bevel=False)
    box((0.1, 0.012, 0.08), (0.27, 0, -0.06), m["team"], rot=(0, 0.2, 0), parent=flag, bevel=False)
    # A lantern hung from the front right pole.
    cylinder(0.022, 0.012, (xf, yr - 0.04, zf - 0.08), m["iron"], verts=8)
    box((0.04, 0.04, 0.055), (xf, yr - 0.04, zf - 0.115), m["lit"])
    box((0.048, 0.048, 0.01), (xf, yr - 0.04, zf - 0.145), m["iron"])
