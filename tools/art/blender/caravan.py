"""The caravan: a trader's two-wheeled cart drawn by a mule, the trader on a
bench at the front of it with the reins. One look for every culture, and
these animations:

- `idle`: standing, the mule shifting its weight over its hooves, resting a
  hind leg, nodding, turning an ear and swishing its tail; the trader at
  ease, the reins slack in his lap.
- `walk`: the mule trotting, diagonal pairs of legs together, each hoof
  planted while it bears weight and moving back with the ground; the wheels
  rolling half a turn (three of their six spokes) a cycle, which is the
  ground a cycle covers, so they neither skid nor seem to turn backward; the
  cart pitching a little as the mule's back rises and falls, the trader
  riding it, the reins in his hands, and the pennant flying.

- `row`: across water (once its owner has a dockyard) the trader rows the
  citizen's little boat with a team-cloth bale of goods behind him; the mule
  and cart are left out, as a horseman's horse is.

It never fights, so it has no `attack`.

Team colour is the cloth lashed over the load, the mule's saddle pad, the
trader's scarf and hat band and the pennant at the back of the cart.

Built at the origin facing +X, standing on Z = 0, with a `root`,
`face(direction)` and `pose(anim, t)` for render_all.py.
"""

import math

import bpy
from mathutils import Vector

import citizen_sculpt as sculpt
from army import _drape, _seg, _show, kit_mats
from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere, tint
from models import BM, Citizen, _barrel, _sack, rod, stretch
from siege import _pennant, _wheel
from woodcutting import palm_offset

# The client plays the walk at WALK_CYCLE_SPEED (2 tiles a second, sped up
# or slowed to the unit's own pace) for its 8 frames at WALK_FPS, which
# post.UNIT_CFG must give it too, and the map draws the caravan at
# render_all.CITIZEN_SCALE: so one cycle covers this much ground, in model
# units, whatever its speed. At 16 fps the mule's short quick steps come as
# often on screen as a jogging citizen's.
WALK_FPS = 16.0
MAP_SCALE = 0.85
GROUND = 2.0 * (8 / WALK_FPS) / MAP_SCALE
# The wheels roll half a turn a cycle, so this is their size.
WHEEL_R = GROUND / math.pi


def _ang(v):
    return math.atan2(v[1], v[0])


def _turn(v, theta):
    """An (x, z) vector turned as a rotation of `theta` about Y turns it."""
    x, z = v
    return (x * math.cos(theta) + z * math.sin(theta), -x * math.sin(theta) + z * math.cos(theta))


def _clamp(v, lo, hi):
    return lo if v < lo else hi if v > hi else v


class Mule:
    """A mule in cart harness: a grey-brown coat with a mealy muzzle and
    belly, a dark stripe down the back, long ears, a short upright mane and
    a tufted tail, on slim legs that bend at the knee and the hock. A leg is
    posed by putting its hoof somewhere (`_hoof`), so hooves stay where they
    are put on the ground while they bear weight.

    Harness: a padded collar, a small saddle on a team pad, the girth, the
    tugs the cart's shafts run through, the breeching round the quarters and
    a bridle."""

    # Per leg pair: front?, pivot (elbow or stifle) (x, z), its distance
    # from the middle, the upper and lower bones at rest (x, z; the lower
    # ends at the sole), and which way the joint folds (-1: the hoof back,
    # as a knee; 1: forward, as a hock). The legs are a little longer than
    # the pivots are high, so they stand a little flexed.
    LEGS = (
        (True, (0.27, 0.58), 0.095, (0.0, -0.27), (0.0, -0.33), -1),
        (False, (-0.28, 0.62), 0.085, (-0.07, -0.25), (0.03, -0.39), 1),
    )
    STANCE = 0.32  # of a trot's cycle, each hoof on the ground
    TUG = (0.06, 0.215, 0.68)  # where the shafts run through the tugs (x, |y|, z)

    def __init__(self, parent=None):
        m, k = BM(), kit_mats()
        self.k = k
        coat = paint("mule_coat", (0.4, 0.33, 0.27), (0.26, 0.21, 0.17), scale=5)
        legs = tint(coat, 0.78)
        pale = paint("mule_mealy", (0.84, 0.78, 0.66), (0.66, 0.6, 0.48), scale=5)
        dark = paint("mule_dark", (0.17, 0.13, 0.11), (0.09, 0.07, 0.06), scale=10)
        self.root = empty("mule", parent=parent)
        self.body = b = empty("mule_body", parent=self.root)
        # Barrel, chest and quarters; a pale belly and a dark stripe.
        sphere(0.21, (0.0, 0, 0.7), coat, scale=(1.8, 0.82, 0.92), subdiv=3, parent=b)
        sphere(0.17, (0.27, 0, 0.73), coat, scale=(1.0, 0.92, 1.12), subdiv=3, parent=b)
        sphere(0.19, (-0.29, 0, 0.74), coat, scale=(1.05, 0.86, 1.0), subdiv=3, parent=b)
        sphere(0.16, (0.0, 0, 0.6), pale, scale=(1.9, 0.8, 0.45), subdiv=2, parent=b)
        sphere(0.09, (0.37, 0, 0.66), coat, scale=(0.85, 1.2, 1.1), parent=b)  # breast
        sphere(0.2, (-0.05, 0, 0.885), dark, scale=(2.05, 0.14, 0.1), parent=b)  # the stripe
        for side in (-1, 1):
            sphere(0.085, (0.28, 0.085 * side, 0.63), coat, scale=(1.1, 0.6, 1.4), parent=b)  # shoulder
            sphere(0.1, (-0.31, 0.075 * side, 0.69), coat, scale=(1.15, 0.6, 1.2), parent=b)  # thigh
        # Neck, with a short upright mane, and the head.
        self.neck = empty("neck", (0.35, 0, 0.8), parent=b)
        _seg((-0.04, 0, -0.06), (0.21, 0, 0.27), 0.12, 0.072, coat, parent=self.neck, verts=14, flat=0.72)
        mane = MeshBuilder("mane")
        for j in range(8):
            u = j / 7
            mane.box((-0.075 + 0.25 * u, 0, 0.06 + 0.28 * u), (0.05, 0.03, 0.075), dark, rot=(0, -0.65, 0))
        mane.finish(parent=self.neck)
        self.head = h = empty("head", (0.22, 0, 0.29), parent=self.neck)
        sphere(0.07, (0, 0, 0), coat, scale=(1.1, 0.85, 0.95), parent=h)  # skull
        _seg((0.02, 0, -0.01), (0.24, 0, -0.2), 0.066, 0.05, coat, parent=h, verts=12, flat=0.8)  # face
        sphere(0.054, (0.245, 0, -0.21), pale, scale=(1.05, 0.88, 0.95), parent=h)  # muzzle
        sphere(0.05, (0.06, 0, -0.07), coat, scale=(1.0, 0.95, 0.9), parent=h)  # cheeks
        self.ears = []
        for side in (-1, 1):
            sphere(0.021, (0.055, 0.05 * side, -0.005), pale, scale=(0.6, 0.5, 1.0), parent=h)  # pale round the eye
            sphere(0.014, (0.065, 0.054 * side, -0.005), k["eye"], parent=h)
            sphere(0.011, (0.285, 0.026 * side, -0.215), dark, parent=h)  # nostril
            ear = empty("ear", (-0.015, 0.035 * side, 0.055), parent=h)
            outer = cylinder(0.03, 0.19, (0, 0, 0.095), coat, verts=8, radius_top=0.01, parent=ear)
            outer.scale = (0.55, 1.0, 1.0)
            inner = cylinder(0.018, 0.15, (0.01, 0, 0.085), pale, verts=8, radius_top=0.006, parent=ear)
            inner.scale = (0.4, 1.0, 1.0)
            sphere(0.012, (0, 0, 0.19), dark, parent=ear)  # dark tip
            self.ears.append((ear, side))
        self._bridle(h, k)
        # Tail: a cow's, thin and bare down to a dark tuft.
        self.tail = empty("tail", (-0.47, 0, 0.82), parent=b)
        _seg((0.02, 0, 0.0), (-0.05, 0, -0.08), 0.034, 0.026, coat, parent=self.tail)
        _seg((-0.05, 0, -0.08), (-0.08, 0, -0.32), 0.026, 0.017, coat, parent=self.tail)
        _seg((-0.075, 0, -0.27), (-0.09, 0, -0.46), 0.026, 0.045, dark, parent=self.tail, flat=0.7)
        # Legs: [{up, low, ...}], each pivoting at the elbow or stifle and
        # bending at the knee or hock.
        self.legs = []
        for front, (px, pz), py, upper, lower, bend in self.LEGS:
            for side in (-1, 1):
                up = empty("leg", (px, py * side, pz), parent=b)
                ux, uz = upper
                if front:
                    _seg((0, 0, 0.06), (ux, 0, uz), 0.056, 0.034, coat, parent=up)  # forearm
                else:
                    _seg((0.02, 0, 0.06), (ux, 0, uz), 0.07, 0.038, coat, parent=up)  # gaskin
                low = empty("joint", (ux, 0, uz), parent=up)
                sphere(0.035, (0, 0, 0), legs, scale=(1.1, 0.85, 1.0), parent=low)
                lx, lz = lower
                fx, fz = lx * 0.7, lz * 0.7
                _seg((0, 0, 0), (fx, 0, fz), 0.027, 0.024, legs, parent=low)  # cannon
                sphere(0.029, (fx, 0, fz), legs, parent=low)  # fetlock
                _seg((fx, 0, fz), (lx * 0.88, 0, lz * 0.88), 0.025, 0.026, legs, parent=low)  # pastern
                cylinder(0.031, 0.06, (lx, 0, lz + 0.03), dark, verts=12, radius_top=0.025, parent=low)  # a mule's narrow hoof
                self.legs.append({"up": up, "low": low, "front": front, "side": side, "pivot": (px, pz), "upper": upper, "lower": lower, "bend": bend})
        self._harness(m, k)

    def _bridle(self, h, k):
        nose = ring(0.058, 0.009, (0.19, 0, -0.15), k["strap"], rot=(0, math.pi / 2 + 0.7, 0), parent=h, segments=16)
        nose.scale = (1.0, 0.85, 1.0)
        brow = ring(0.066, 0.008, (0.0, 0, 0.02), k["strap"], rot=(0, math.pi / 2 - 0.3, 0), parent=h, segments=16)
        brow.scale = (1.0, 0.95, 1.0)
        for side in (-1, 1):
            _seg((0.02, 0.058 * side, 0.02), (0.19, 0.05 * side, -0.16), 0.008, 0.008, k["strap"], parent=h, verts=4)
            ring(0.016, 0.005, (0.21, 0.05 * side, -0.18), k["steel"], rot=(math.pi / 2, 0, 0), parent=h, segments=10)

    def _harness(self, m, k):
        b = self.body
        leather = k["saddle"]
        # A padded collar round the base of the neck, with brass knobs on
        # the hames.
        collar = ring(0.122, 0.034, (0.39, 0, 0.84), leather, rot=(0, 0.66, 0), parent=b, segments=24)
        collar.scale = (1.15, 0.86, 1.0)
        for side in (-1, 1):
            sphere(0.02, (0.33, 0.07 * side, 0.98), k["brass"], parent=b)
        # A team pad over the back under a small saddle, and the girth.
        profile = [(0.188 * math.sin(a), 0.7 + 0.2 * math.cos(a)) for a in (-1.45 + 2.9 * j / 10 for j in range(11))]
        profile = [(profile[0][0], 0.58)] + profile + [(profile[-1][0], 0.58)]
        _drape(profile, -0.07, 0.2, 0.012, m["team"], 0.7, parent=b, name="saddle_pad")
        sphere(0.11, (self.TUG[0], 0, 0.9), leather, scale=(1.0, 1.25, 0.32), parent=b)
        girth = ring(0.2, 0.013, (self.TUG[0], 0, 0.7), k["strap"], rot=(0, math.pi / 2, 0), parent=b, segments=24)
        girth.scale = (0.99, 0.9, 1.0)
        for side in (-1, 1):
            x, y, z = self.TUG
            ring(0.032, 0.009, (x, y * side, z), leather, rot=(0, math.pi / 2, 0), parent=b, segments=12)
            _seg((x, 0.17 * side, 0.86), (x, y * side, z + 0.03), 0.009, 0.009, k["strap"], parent=b, verts=4)
        # The breeching, round the quarters to the shafts.
        mb = MeshBuilder("breeching")
        pts = []
        for j in range(13):
            a = math.pi / 2 + math.pi * j / 12
            pts.append((-0.27 + 0.25 * math.cos(a), 0.18 * math.sin(a), 0.66))
        mb.tube(pts, 0.012, k["strap"], sides=6)
        for side in (-1, 1):
            mb.tube([(-0.27, 0.18 * side, 0.66), (-0.05, 0.2 * side, 0.67)], 0.01, k["strap"], sides=6)
        mb.finish(parent=b)

    def bit(self, side):
        """Where a rein meets the bit (world coordinates; needs the scene
        updated first)."""
        return self.head.matrix_world @ Vector((0.21, 0.052 * side, -0.18))

    def _hoof(self, leg, x, z):
        """Bend `leg` to put its sole at (x, z) in the mule's root
        coordinates (out of reach, it points there)."""
        bx, bz = self.body.location.x, self.body.location.z
        lx, lz = _turn((x - bx, z - bz), -self.body.rotation_euler[1])
        px, pz = leg["pivot"]
        target = (lx - px, lz - pz)
        upper, lower = leg["upper"], leg["lower"]
        a, b = math.hypot(*upper), math.hypot(*lower)
        d = _clamp(math.hypot(*target), abs(a - b) + 1e-3, a + b - 1e-4)
        bend = leg["bend"] * math.acos(_clamp((d * d - a * a - b * b) / (2 * a * b), -1.0, 1.0))
        knee = (_ang(lower) - _ang(upper)) - bend
        turned = _turn(lower, knee)
        reach = (upper[0] + turned[0], upper[1] + turned[1])
        leg["up"].rotation_euler = (0, _ang(reach) - _ang(target), 0)
        leg["low"].rotation_euler = (0, knee, 0)

    @staticmethod
    def _rest_x(leg):
        return leg["pivot"][0] + leg["upper"][0] + leg["lower"][0]

    def pose(self, anim, t):
        if anim == "walk":
            self._trot(t)
        else:
            self._stand(t)

    def _stand(self, t):
        """Standing: rocking its weight back and forth over its hooves, a
        hind leg resting on the toe, the head dropping and rising, an ear
        turning back and the tail swishing."""
        s = math.sin(2 * math.pi * t)
        self.body.location = (0.014 * s, 0, -0.006 + 0.004 * math.cos(2 * math.pi * t))
        self.body.rotation_euler = (0, 0.008 * s, 0)
        for leg in self.legs:
            x = self._rest_x(leg)
            if not leg["front"] and leg["side"] < 0:
                self._hoof(leg, x + 0.07, 0.03)
            else:
                self._hoof(leg, x, 0.0)
        self.neck.rotation_euler = (0, 0.12 + 0.07 * math.sin(2 * math.pi * t + 0.6), 0)
        self.head.rotation_euler = (0, 0.06 * math.sin(2 * math.pi * t + 1.4), 0)
        turn = math.exp(-(((t - 0.5) / 0.14) ** 2))
        for ear, side in self.ears:
            back = 0.6 * turn if side < 0 else 0.1 * turn
            ear.rotation_euler = (-0.28 * side, -0.25 - back, 0.15 * side * turn)
        self.tail.rotation_euler = (0, 0.06, 0.4 * s)

    def _trot(self, t):
        """A trot: the left fore with the right hind, then the other pair,
        each hoof on the ground for STANCE of the cycle and moving back at
        the ground's speed while it is, then lifted, the fore knee folding,
        and swung through; a moment with all four off the ground between
        pairs. The body is lowest as a pair takes its weight."""
        beta = self.STANCE
        stride = GROUND * beta
        phase = 4 * math.pi * (t - beta / 2)
        self.body.location = (0, 0, -0.012 - 0.014 * math.cos(phase))
        self.body.rotation_euler = (0, 0.012 * math.sin(phase), 0)
        for leg in self.legs:
            diagonal = leg["front"] == (leg["side"] > 0)
            u = (t + (0.0 if diagonal else 0.5)) % 1.0
            x0 = self._rest_x(leg) + (0.02 if leg["front"] else 0.0)
            if u < beta:
                x, z = x0 + stride / 2 - stride * u / beta, 0.0
            else:
                w = (u - beta) / (1 - beta)
                e = 0.5 - 0.5 * math.cos(math.pi * w)
                x = x0 - stride / 2 + stride * e
                z = (0.15 if leg["front"] else 0.11) * math.sin(math.pi * w) ** 0.8
                if leg["front"]:
                    x -= 0.05 * math.sin(math.pi * w) * (1 - w)  # tucked back as the knee folds
            self._hoof(leg, x, z)
        self.neck.rotation_euler = (0, 0.06 + 0.04 * math.sin(phase + 1.0), 0)
        self.head.rotation_euler = (0, -0.03 * math.sin(phase + 1.0), 0)
        for ear, side in self.ears:
            ear.rotation_euler = (-0.25 * side, -0.32 + 0.06 * math.sin(phase + 1.6), 0)
        self.tail.rotation_euler = (0, 0.2 + 0.05 * math.sin(2 * math.pi * t), 0.2 * math.sin(2 * math.pi * t + 0.5))


class Trader(Citizen):
    """The caravan's trader, on the citizen's rig: a brown travelling coat,
    a team scarf, a short beard and a broad felt hat with a team band. One
    look for every culture."""

    BUILDS = False

    def __init__(self):
        self.coat = paint("trader_coat", (0.38, 0.24, 0.14), (0.24, 0.15, 0.08), scale=8)
        self.felt = paint("trader_felt", (0.27, 0.2, 0.14), (0.16, 0.12, 0.08), scale=10)
        super().__init__("european", boat=True)
        # His goods in the boat, behind the rowing thwart: a bale under the
        # team cloth, roped down (shown with the boat, only in `row`).
        m, root = BM(), self.root
        self.boat.append(box((0.17, 0.3, 0.12), (-0.25, 0.0, 0.1), m["sack"], parent=root))
        self.boat.append(box((0.19, 0.32, 0.05), (-0.25, 0.0, 0.17), m["team"], parent=root))
        for y in (-0.08, 0.08):
            self.boat.append(box((0.2, 0.012, 0.012), (-0.25, y, 0.197), m["rope"], parent=root))

    def _torso(self, m):
        b, coat, team = self.body, self.coat, m["team"]
        cylinder(0.15, 0.2, (0, 0, 0.66), coat, verts=20, radius_top=0.124, parent=b)  # skirts of the coat
        cylinder(0.124, 0.34, (0, 0, 0.91), coat, verts=20, radius_top=0.114, parent=b)
        sphere(0.12, (0, 0, 1.055), coat, scale=(0.82, 1.42, 0.42), parent=b)  # shoulders
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        box((0.012, 0.022, 0.42), (0.122, 0.0, 0.8), m["door"], parent=b)  # where the coat closes
        cylinder(0.128, 0.045, (0, 0, 0.8), m["leather"], verts=20, parent=b)  # belt
        box((0.012, 0.05, 0.044), (0.128, 0.0, 0.8), m["gold"], parent=b)  # buckle
        sphere(0.04, (0.05, -0.135, 0.74), m["leather"], scale=(1.0, 0.7, 1.2), parent=b)  # purse
        sphere(0.012, (0.07, -0.16, 0.775), m["gold"], parent=b)
        # The scarf, wound round the neck, an end hanging down the front.
        ring(0.052, 0.022, (0, 0, 1.11), team, parent=b)
        box((0.02, 0.05, 0.16), (0.105, 0.035, 1.02), team, rot=(0.0, -0.2, 0), parent=b)

    def _hat(self, m):
        b, felt = self.body, self.felt
        H, R = self._hz, (lambda r: r * self._HAT)
        sphere(0.05, (0.04, 0, self.HEAD - 0.065), self.hair, scale=(0.9, 1.2, 0.85), parent=b)  # beard
        cylinder(R(0.25), R(0.025), (0, 0, H(1.215)), felt, verts=28, parent=b)  # broad brim
        ring(R(0.248), R(0.012), (0, 0, H(1.222)), felt, segments=32, parent=b)
        cylinder(R(0.118), R(0.1), (0, 0, H(1.27)), felt, verts=20, radius_top=R(0.1), parent=b)  # crown
        sphere(R(0.1), (0, 0, H(1.32)), felt, scale=(1.0, 1.0, 0.3), parent=b)
        cylinder(R(0.12), R(0.03), (0, 0, H(1.245)), m["team"], verts=20, parent=b)  # band

    def _arms(self, m):
        # Sleeves of the coat, not the team colour.
        super()._arms({**m, "team": self.coat})

    def hand(self, side):
        """Rein socket inside the closed fingers, after the scene updates."""
        return self.wrists[0 if side < 0 else 1].matrix_world @ palm_offset(side)

    def ride(self, seat, lean, hands, feet, twist=0.0):
        """Sit with the hips `seat` above the root, leaning `lean`, the
        hands at `hands` (right, left) and the soles at `feet` (from the
        hips), all in the root's coordinates."""
        self._sit(seat, lean, twist)
        for i, side in enumerate((-1, 1)):
            thigh, knee = self._leg_to(*feet)
            self.legs[i].rotation_euler = (0.06 * side, thigh, 0)
            self.knees[i].rotation_euler = (0, knee, 0)
            self._work_arm(side, hands[i])
        # The costume was fitted to the standing pose before the trader
        # sat down. Bend the sleeves and trousers around the final joints.
        sculpt.deform(self)


class Caravan:
    """The cart and the mule, and the trader on the cart."""

    AXLE = -0.74  # where the axle is, along the caravan
    MULE = 0.4  # where the mule stands
    BED = (0.4, 0.32)  # half the cart bed's length and width
    FLOOR = 0.15  # top of the cart's floor, above the axle
    BENCH = (0.14, 0.33)  # the trader's bench (x, top), from the axle

    def __init__(self):
        m, k = BM(), kit_mats()
        self.root = empty("caravan")
        self.mule = Mule(parent=self.root)
        self.mule.root.location = (self.MULE, 0, 0)
        self.cart = c = empty("cart", (self.AXLE, 0, WHEEL_R), parent=self.root)
        r, f = WHEEL_R, self.FLOOR
        L, W = self.BED
        # Running gear: the axle and two spoked wheels with iron tyres.
        cylinder(0.026, 2 * W + 0.3, (0, 0, 0), m["iron"], verts=8, rot=(math.pi / 2, 0, 0), parent=c)
        self.wheels = [_wheel(m, c, (0, y, 0), r, 0.07, spokes=6) for y in (-W - 0.1, W + 0.1)]
        # The bed: a plank floor on two beams that run forward into the
        # shafts, plank sides on stakes, and a front and a tail board.
        for y in (-0.25, 0.25):
            box((2 * L + 0.04, 0.06, 0.07), (0.0, y, f - 0.07), m["timber"], parent=c)
        planks = 5
        for kx in range(planks):
            box((2 * L / planks - 0.008, 2 * W, 0.03), (-L + 2 * L * (kx + 0.5) / planks, 0, f - 0.015), tint(m["wood"], 0.95 + 0.06 * (kx % 2)), parent=c)
        for y in (-W, W):
            for z in (f + 0.05, f + 0.13):
                box((2 * L, 0.025, 0.06), (0.0, y, z), m["wood"], parent=c)
            for x in (-L + 0.02, -L / 3, L / 3, L - 0.02):
                box((0.035, 0.035, 0.22), (x, y * 1.04, f + 0.08), m["timber"], parent=c)
        box((0.03, 2 * W, 0.14), (-L, 0, f + 0.07), m["wood"], parent=c)  # tail board
        box((0.03, 2 * W, 0.16), (L, 0, f + 0.08), m["wood"], parent=c)  # front board
        box((0.1, 2 * W - 0.12, 0.025), (L + 0.06, 0, f - 0.01), m["timber"], parent=c)  # foot rest
        # The shafts, from under the bed forward through the mule's tugs.
        tx, ty, tz = self.MULE + Mule.TUG[0] - self.AXLE, Mule.TUG[1], Mule.TUG[2] - r
        for side in (-1, 1):
            a = Vector((-L + 0.02, 0.25 * side, f - 0.08))
            tug = Vector((tx, (ty + 0.012) * side, tz))
            stretch(rod(0.026, m["timber"], parent=c, verts=8), a, a + (tug - a) * 1.14)
        # The trader's bench across the front of the bed.
        bx, bz = self.BENCH
        box((0.14, 2 * W - 0.06, 0.03), (bx, 0, bz - 0.015), m["wood"], parent=c)
        for y in (-W + 0.07, W - 0.07):
            box((0.1, 0.04, bz - f), (bx, y, (bz + f) / 2), m["timber"], parent=c)
        # The load: bales under a team cloth roped down over them, a barrel
        # and sacks behind, and the pennant at the back.
        x0, x1 = -0.22, 0.06
        for y in (-0.14, 0.14):
            box((x1 - x0 - 0.02, 0.26, 0.2), ((x0 + x1) / 2, y, f + 0.1), m["sack"], parent=c)
        box((x1 - x0 - 0.04, 0.26, 0.15), ((x0 + x1) / 2, 0, f + 0.26), m["sack"], parent=c)
        profile = [(-W - 0.005, f + 0.03)]
        for j in range(13):
            a = -1.45 + 2.9 * j / 12
            profile.append((math.copysign((W + 0.005) * abs(math.sin(a)) ** 0.75, a), f + 0.05 + 0.33 * math.cos(a) ** 0.8))
        profile.append((W + 0.005, f + 0.03))
        _drape(profile, x0 - 0.02, x1 + 0.02, 0.014, m["team"], f + 0.1, parent=c, name="load_cloth")
        mb = MeshBuilder("lashing")
        for x in (x0 + 0.05, x1 - 0.05):
            pts = []
            for y, z in profile:
                d = Vector((0.0, y, z - (f + 0.1)))
                d.normalize()
                pts.append(Vector((x, y, z)) + d * 0.016)
            mb.tube(pts, 0.008, m["rope"], sides=5)
        mb.finish(parent=c)
        _barrel(m, -L + 0.1, 0.15, z=f, r=0.07, h=0.2).parent = c
        _sack(m, -L + 0.1, -0.13, z=f, rot=0.4, r=0.075).parent = c
        _sack(m, -L + 0.12, 0.0, z=f + 0.13, rot=1.2, r=0.06).parent = c
        self.pennant = _pennant(m, c, (-L + 0.02, -W + 0.02, f), 0.62, w=0.24, h=0.14)
        # The trader, and the reins from his hands to the bit.
        from era_people import costume
        self.trader = costume(Trader, "driver")()
        self.trader.mounted = True
        self.stride_tiles = GROUND * MAP_SCALE
        self.trader.root.parent = c
        self.trader.root.location = (bx, 0, bz)
        self.reins = [rod(0.006, k["strap"], verts=4) for _ in range(2)]
        self.pose("idle", 0.0)

    def face(self, direction):
        """Direction index 0..7, counter-clockwise from +X in 45 degree steps."""
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def pose(self, anim, t):
        mule, c, trader = self.mule, self.cart, self.trader
        rowing = anim == "row"
        # Rowing, the trader sits in his boat on his own; otherwise he rides
        # the cart. (Showing the cart's tree shows his boat too, which his
        # own pose hides again.)
        trader.root.parent = self.root if rowing else c
        trader.root.location = (0, 0, 0) if rowing else (self.BENCH[0], 0, self.BENCH[1])
        _show(mule.root, not rowing)
        _show(c, not rowing)
        for rein in self.reins:
            rein.hide_render = rowing
        if rowing:
            trader.pose("row", t)
            return
        mule.pose(anim, t)
        # The cart pitches about its axle to keep its shafts in the tugs
        # as the mule's back rises and falls.
        reach = self.MULE + Mule.TUG[0] - self.AXLE
        c.rotation_euler = (0, -math.atan2(mule.body.location.z, reach), 0)
        trader.pose("idle", t)
        s = math.sin(2 * math.pi * t)
        if anim == "walk":
            for wheel in self.wheels:
                wheel.rotation_euler = (0, math.pi * t, 0)
            jolt = 0.008 * abs(math.sin(4 * math.pi * t))
            trader.ride(
                0.06 + jolt,
                0.14,
                ((0.33, -0.08, 0.3 + jolt), (0.33, 0.08, 0.3 + jolt)),
                (0.34, -0.235),
            )
            self.pennant.rotation_euler = (0, 0, math.pi + 0.3 * math.sin(2 * math.pi * t))
        else:
            for wheel in self.wheels:
                wheel.rotation_euler = (0, 0, 0)
            trader.ride(
                0.06,
                0.06 + 0.02 * s,
                ((0.27, -0.1, 0.2), (0.27, 0.1, 0.2)),
                (0.34, -0.235),
                twist=0.12 * math.sin(2 * math.pi * t + 0.8),
            )
            self.pennant.rotation_euler = (0, 0, math.pi - 0.5 + 0.15 * s)
        bpy.context.view_layer.update()
        for side, rein in zip((-1, 1), self.reins):
            stretch(rein, trader.hand(side), mule.bit(side))

