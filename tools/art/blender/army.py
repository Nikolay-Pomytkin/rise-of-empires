"""Soldiers: infantry, archers, cavalry and mounted archers, and the horse.

The foot soldiers are the citizen's rig (`models.Citizen`) in other clothes,
like the scout, with one look for every culture. Their arms bend at the
elbow (`_Armed`), so a hand can hold a spear, a shield or a drawn bowstring
where it has to be: each pose names where the hands go and `_ik` bends the
arm to put them there. Held things (spear, sword, shield, bow) hang off the
body, not the hand, and are placed at the hand each frame.

The mounted units are a `Horse` with one of those soldiers sitting in its
saddle (`Mounted`). Rowing across water, the rider sits in the citizen's
rowing boat and the horse is left out.

Every rig is built at the origin facing +X, standing on Z = 0, and has a
`root` empty, `face(direction)` and `pose(anim, t)` for render_all.py.
"""

import math

import bpy
from mathutils import Euler, Matrix, Vector

from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere
from miniature_citizen import _hermite
from models import Citizen, M, rod, stretch


def _clamp(v, lo, hi):
    return lo if v < lo else hi if v > hi else v


def _smooth(e):
    e = _clamp(e, 0.0, 1.0)
    return e * e * (3.0 - 2.0 * e)


def _keys(keys, t):
    """Blend between keyframes [(t, {name: value})], easing in and out of
    each, looping from the last key back to the first. Values are numbers or
    tuples of numbers."""
    t %= 1.0
    keys = list(keys) + [(1.0 + keys[0][0], keys[0][1])]
    for (t0, a), (t1, b) in zip(keys, keys[1:]):
        if t0 <= t < t1:
            e = _smooth((t - t0) / (t1 - t0))
            out = {}
            for name, va in a.items():
                vb = b[name]
                if isinstance(va, tuple):
                    out[name] = tuple(x + (y - x) * e for x, y in zip(va, vb))
                else:
                    out[name] = va + (vb - va) * e
            return out
    return dict(keys[0][1])


def _melee_keys(keys, t):
    """Periodic Hermite curves through the guard, strike and recovery.

    Carry velocity through passing poses. Stop each channel only where it
    reverses, so neither the hands nor the planted stance overshoot a key.
    """
    t %= 1
    i = max(i for i, (time, _) in enumerate(keys) if time <= t)
    (t0, a), (t1, b), (t2, c), (t3, d) = [keys[j % len(keys)] for j in range(i-1, i+3)]
    before, span, after = (t1-t0) % 1, (t2-t1) % 1, (t3-t2) % 1
    u = (t-t1) / span

    def slope(x, y):
        return 2*x*y/(x+y) if x*y > 0 else 0

    def sample(w, x, y, z):
        v = (y-x) / span
        return _hermite(x, y, span*slope((x-w)/before, v), span*slope(v, (z-y)/after), u)

    return {key: tuple(map(sample, a[key], b[key], c[key], d[key])) for key in b}


def _show(obj, shown):
    for o in (obj, *obj.children_recursive):
        o.hide_render = not shown


def _seg(a, b, r0, r1, mat, parent=None, verts=10, flat=1.0):
    """A tapered rod from a (radius r0) to b (radius r1). `flat` squashes it
    sideways (a horse's neck, a tail)."""
    a, b = Vector(a), Vector(b)
    d = b - a
    obj = cylinder(r0, d.length, (0, 0, 0), mat, verts=verts, radius_top=r1, parent=parent)
    obj.location = (a + b) / 2
    obj.rotation_mode = "QUATERNION"
    obj.rotation_quaternion = d.normalized().to_track_quat("Z", "Y")
    obj.scale = (flat, 1.0, 1.0)
    return obj


def _aim(obj, a, d):
    """Place `obj` (built along +Z from its origin) at a, pointing along d."""
    obj.location = Vector(a)
    obj.rotation_mode = "QUATERNION"
    obj.rotation_quaternion = Vector(d).normalized().to_track_quat("Z", "Y")


def _drape(profile, x0, x1, thickness, mat, centre_z, parent=None, name="drape"):
    """A sheet of cloth along X from x0 to x1, its cross-section the
    polyline `profile` of (y, z) points, `thickness` thick, away from the
    axis at height `centre_z` it is draped round."""
    mb = MeshBuilder(name)
    pts = [Vector((0.0, y, z)) for y, z in profile]
    for k in range(len(pts) - 1):
        p, q = pts[k], pts[k + 1]
        d = (q - p).normalized()
        n = Vector((0.0, d.z, -d.y))
        if n.dot(Vector((0.0, p.y + q.y, p.z + q.z - 2 * centre_z))) < 0:
            n = -n
        lo = [Vector((x0, p.y, p.z)), Vector((x1, p.y, p.z)), Vector((x1, q.y, q.z)), Vector((x0, q.y, q.z))]
        hi = [v + n * thickness for v in lo]
        mb.hexa(lo + hi, mat)
    return mb.finish(parent=parent)


def kit_mats():
    """Materials the soldiers and the horse share."""
    return {
        "mail": paint("mail", (0.56, 0.58, 0.6), (0.34, 0.35, 0.38), scale=40, roughness=0.45, metallic=0.55),
        "steel": paint("soldier_steel", (0.7, 0.72, 0.75), (0.46, 0.48, 0.52), scale=8, roughness=0.35, metallic=0.65),
        "edge": paint("soldier_edge", (0.9, 0.92, 0.95), (0.72, 0.75, 0.8), roughness=0.25, metallic=0.6),
        "brass": paint("soldier_brass", (0.86, 0.66, 0.3), (0.62, 0.44, 0.16), roughness=0.35, metallic=0.6),
        "strap": paint("strap", (0.3, 0.19, 0.11), (0.2, 0.12, 0.07), scale=10),
        "linen": paint("linen", (0.86, 0.82, 0.72), (0.68, 0.63, 0.52), scale=10),
        "felt": paint("archer_felt", (0.36, 0.42, 0.24), (0.22, 0.27, 0.13), scale=8),
        "fur": paint("fur", (0.46, 0.34, 0.22), (0.28, 0.2, 0.13), scale=30),
        "feather": paint("feather", (0.92, 0.9, 0.84), (0.72, 0.7, 0.64), scale=20),
        "bow": paint("bow_wood", (0.56, 0.36, 0.18), (0.38, 0.23, 0.11), scale=12),
        "string": paint("bowstring", (0.9, 0.86, 0.74), (0.75, 0.7, 0.58), scale=20),
        "coat_bay": paint("coat_bay", (0.42, 0.22, 0.11), (0.27, 0.13, 0.06), scale=5),
        "coat_chestnut": paint("coat_chestnut", (0.56, 0.27, 0.11), (0.4, 0.18, 0.07), scale=5),
        "coat_grey": paint("coat_grey", (0.82, 0.8, 0.76), (0.62, 0.6, 0.58), scale=5),
        "mane": paint("mane", (0.12, 0.09, 0.08), (0.06, 0.05, 0.04), scale=14),
        "hoof": paint("hoof", (0.22, 0.2, 0.19), (0.12, 0.11, 0.1), roughness=0.5),
        "blaze": paint("blaze", (0.94, 0.92, 0.88), (0.8, 0.78, 0.74), scale=6),
        "eye": paint("horse_eye", (0.06, 0.05, 0.05), (0.02, 0.02, 0.02), roughness=0.25),
        "saddle": paint("saddle", (0.36, 0.2, 0.11), (0.22, 0.12, 0.06), scale=8, roughness=0.6),
    }


# Soldiers on foot ------------------------------------------------------------


class _Armed(Citizen):
    """The citizen's rig with arms that bend at the elbow. Poses say where
    each hand goes (in the rig's root coordinates) and `_ik` bends the arm
    to put it there; the citizen's own animations (rowing) keep the arms
    straight. `mounted` sits the soldier astride a saddle instead (see
    `Mounted`)."""

    UPPER = 0.25  # shoulder to elbow
    LOWER = 0.255  # elbow to the middle of the hand

    def __init__(self, culture="european", mounted=False):
        self.kit = kit_mats()
        self.mounted = mounted
        super().__init__(culture)

    def _sleeve(self, m):
        return m["team"]

    def _bracer(self, m, elbow, side):
        pass

    def _arms(self, m):
        trim, skin = self.trim, m["skin"]
        sleeve = self._sleeve(m)
        self.arms, self.elbows = [], []
        for side in (-1, 1):
            p = empty(f"shoulder{side}", (0, self.SHOULDER_Y * side, self.SHOULDER_Z), parent=self.body)
            cylinder(0.035, 0.25, (0, 0, -0.12), sleeve, verts=12, radius_top=0.041, parent=p)
            sphere(0.034, (0, 0, -self.UPPER), sleeve, parent=p)  # the elbow, so a bend leaves no gap
            e = empty(f"elbow{side}", (0, 0, -self.UPPER), parent=p)
            ring(0.033, 0.01, (0, 0, -0.012), trim, parent=e)  # cuff
            cylinder(0.026, 0.23, (0, 0, -0.115), skin, verts=12, radius_top=0.031, parent=e)  # forearm
            self._bracer(m, e, side)
            sphere(0.032, (0.003, 0, -self.LOWER), skin, scale=(0.75, 0.55, 1.3), parent=e)  # hand
            sphere(0.013, (0.024, -0.01 * side, -self.LOWER + 0.017), skin, scale=(1.0, 1.0, 1.3), parent=e)  # thumb
            self.arms.append(p)
            self.elbows.append(e)

    # Posing helpers. Points and turns are in the rig root's coordinates.

    def _straighten(self):
        """Back to the citizen's straight arms and legs."""
        for e in self.elbows:
            e.rotation_euler = (0, 0, 0)
        self._set_legs(0.0, 0.0)

    def _unbend_knees(self):
        """The citizen's jog bends the knees; a soldier's own poses swing
        straight legs from the hip (and sit them astride a saddle)."""
        for knee in getattr(self, "knees", ()):
            knee.rotation_euler = (0, 0, 0)

    def _set_body(self, z=0.0, lean=0.0, yaw=0.0, x=0.0):
        self.body.location = (x, 0, z)
        self.body.rotation_euler = (0, lean, yaw)

    def _set_legs(self, right, left, drop=0.0, spread=0.0, roll=0.0):
        for leg, angle, side in ((self.legs[0], right, -1), (self.legs[1], left, 1)):
            leg.location = (0, (0.062 + spread) * side, self.HIP_Z - drop)
            leg.rotation_euler = (roll * side, angle, 0)

    def _astride(self, lean=0.0, yaw=0.0, bob=0.0):
        """Astride a saddle: legs apart, down the horse's flanks."""
        self._set_legs(-0.2, -0.2, spread=0.08, roll=0.4)
        self._set_body(bob, lean, yaw)

    def _local(self, p):
        return self.body.matrix_basis.inverted() @ Vector(p)

    def _turn(self, euler):
        """A rotation given in root coordinates, as seen from the body."""
        return (self.body.matrix_basis.to_3x3().inverted() @ Euler(euler).to_matrix()).to_euler()

    def _ik(self, side, target, pole, grip_axis=None, upper_roll=0):
        """Bend the arm on `side` (-1 right, 1 left) so the hand reaches
        `target`, the elbow bowing toward `pole`. Returns where the hand
        lands, in body coordinates."""
        i = 0 if side < 0 else 1
        s = Vector((0, self.SHOULDER_Y * side, self.SHOULDER_Z))
        t, pole = self._local(target), self._local(pole)
        d = t - s
        # The fitted sculpt and legacy cylinders have different elbow pivots.
        gripping = grip_axis is not None and hasattr(self, "wrists")
        if gripping:
            a, b = self.elbows[i].location.length, self.wrists[i].location.length
        else:
            a, b = self.UPPER, self.LOWER
        dist = _clamp(d.length, 0.05, a + b - 1e-4)
        n = d.normalized()
        cos_a = _clamp((a * a + dist * dist - b * b) / (2 * a * dist), -1.0, 1.0)
        q = pole - s
        perp = q - n * q.dot(n)
        if perp.length < 1e-5:
            perp = Vector((0, 0, -1)) - n * -n.z
        perp.normalize()
        elbow = s + n * a * cos_a + perp * a * math.sqrt(1 - cos_a * cos_a)
        u = (elbow - s).normalized()
        arm = self.arms[i]
        hand = s + n * dist
        if gripping:
            # Swing the sleeve cap without rolling it over the shoulder.
            # The fingers close around local X. Turn the forearm to the
            # handle, leaving only the final pitch for the wrist.
            upper = Vector((0, 0, -1)).rotation_difference(u).to_matrix()
            if upper_roll:
                upper = upper @ Matrix.Rotation(upper_roll, 3, "Z")
            z = (elbow - hand).normalized()
            y = z.cross(grip_axis).normalized()
            forearm = Matrix((y.cross(z), y, z)).transposed()
            arm.rotation_euler = upper.to_euler()
            self.elbows[i].rotation_euler = (upper.transposed() @ forearm).to_euler()
            self.wrists[i].rotation_euler = (0, -math.asin(_clamp(z.dot(grip_axis), -1, 1)), 0)
            return hand
        arm.rotation_euler = (math.asin(_clamp(u.y, -1, 1)), math.atan2(-u.x, -u.z), 0)
        f = arm.rotation_euler.to_matrix().inverted() @ (hand - elbow).normalized()
        self.elbows[i].rotation_euler = (math.asin(_clamp(f.y, -1, 1)), math.atan2(-f.x, -f.z), 0)
        return hand

    def _strike(self, weapon, point, pitch, yaw, pole, roll=0, support=None):
        weapon.rotation_euler = self._turn((roll, pitch, yaw))
        axis = weapon.rotation_euler.to_matrix().col[0]
        weapon.location = self._ik(-1, point, pole, axis)
        if support is not None:
            other = self.body.matrix_basis @ (weapon.location + support*axis)
            # Lead with the left elbow so it clears the cuirass on a cross-body cut.
            self._ik(1, other, (.5, .87, .38), axis)

    def _shield_grip(self, point, yaw, offset=0):
        self.shield.rotation_euler = self._turn((0, -.15, yaw))
        frame = self.shield.rotation_euler.to_matrix()
        hand = self._ik(1, point, (-.28, .65, .54), frame.col[1])
        self.shield.location = hand + offset*frame.col[0]

    def _hold(self, pivot, hand, euler):
        """Put a held thing's pivot in the hand, turned `euler` (root
        coordinates)."""
        pivot.location = hand
        pivot.rotation_euler = self._turn(euler)


def _round_shield(m, k, parent, r=0.21):
    """A round shield facing +X in its pivot: team-coloured boards, an iron
    rim and boss, and a grip behind."""
    face = (0, math.pi / 2, 0)
    cylinder(r, 0.028, (0, 0, 0), m["team"], verts=28, rot=face, parent=parent)
    ring(r - 0.004, 0.012, (0.012, 0, 0), k["steel"], rot=face, segments=28, parent=parent)
    ring(r * 0.55, 0.006, (0.014, 0, 0), m["team"], rot=face, segments=20, parent=parent)  # a raised band
    sphere(0.05, (0.016, 0, 0), k["steel"], scale=(0.75, 1, 1), parent=parent)  # boss
    cylinder(0.012, 0.12, (-0.03, 0, 0), m["wood"], verts=6, rot=(math.pi / 2, 0, 0), parent=parent)  # grip


def _helmet(m, k, body, h, crest=True):
    """A steel cap with a rim, a nose guard, a mail neck guard and a crest
    of horsehair in the team colour along the top."""
    sphere(0.097, (-0.03, 0, h + 0.042), k["steel"], scale=(1.04, 0.98, 0.98), parent=body)
    ring(0.094, 0.011, (-0.03, 0, h + 0.036), k["steel"], parent=body)  # rim
    cylinder(0.03, 0.05, (-0.03, 0, h + 0.14), k["steel"], verts=10, radius_top=0.008, parent=body)  # point
    cylinder(0.009, 0.07, (0.07, 0, h + 0.01), k["steel"], verts=6, parent=body).scale = (0.6, 1.4, 1)  # nasal
    sphere(0.07, (-0.07, 0, h - 0.04), k["mail"], scale=(0.7, 1.25, 0.9), parent=body)  # neck guard
    if crest:
        sphere(0.06, (-0.05, 0, h + 0.15), m["team"], scale=(1.7, 0.32, 0.6), parent=body)


class Infantry(_Armed):
    """A spearman: a quilted coat in the team colour over mail, a steel cap
    with a team crest, a round team shield and a spear. One loop of
    `attack` is one thrust: draw back, lunge, recover."""

    SPEAR = 1.62  # butt to point
    GRIP_REST = 0.72  # where the hand holds it standing (from the butt)
    GRIP_FIGHT = 0.98  # and fighting, further up so the thrust stays short
    SHIELD_GRIP = .03

    def _torso(self, m):
        b, team, k = self.body, m["team"], self.kit
        cylinder(0.144, 0.1, (0, 0, 0.62), k["mail"], verts=20, radius_top=0.134, parent=b)  # mail below the coat
        cylinder(0.152, 0.17, (0, 0, 0.715), team, verts=20, radius_top=0.127, parent=b)  # coat skirt
        cylinder(0.128, 0.34, (0, 0, 0.93), team, verts=20, radius_top=0.117, parent=b)  # quilted coat
        sphere(0.12, (0, 0, 1.055), team, scale=(0.84, 1.42, 0.45), parent=b)  # shoulders
        for z in (0.88, 0.96, 1.03):  # quilting
            ring(0.128 - (z - 0.76) * 0.035, 0.007, (0, 0, z), team, parent=b)
        for i in range(10):  # slits and folds in the skirt
            a = (i + 0.5) * 2.0 * math.pi / 10
            cylinder(0.011, 0.13, (0.142 * math.cos(a), 0.142 * math.sin(a), 0.7), team, verts=6, radius_top=0.003, rot=(0, -0.18, a), parent=b)
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        ring(0.05, 0.02, (0, 0, 1.125), k["mail"], parent=b)  # mail collar
        cylinder(0.133, 0.045, (0, 0, 0.8), k["strap"], verts=20, parent=b)  # belt
        cylinder(0.014, 0.05, (0.133, 0, 0.8), k["brass"], verts=8, rot=(0, math.pi / 2, 0), parent=b)
        for side in (-1, 1):  # steel shoulder plates
            sphere(0.068, (-0.005, 0.15 * side, 1.075), k["steel"], scale=(1.15, 0.95, 0.55), parent=b)
        # A short sword at the left hip, in its scabbard.
        sheath = empty("scabbard", (-0.02, 0.15, 0.66), parent=b)
        sheath.rotation_euler = (0.12, 0.5, 0)
        cylinder(0.02, 0.32, (0, 0, -0.06), k["strap"], verts=8, parent=sheath).scale = (1.6, 0.7, 1)
        cylinder(0.012, 0.08, (0, 0, 0.14), k["strap"], verts=6, parent=sheath)
        sphere(0.018, (0, 0, 0.19), k["brass"], parent=sheath)

    def _hat(self, m):
        _helmet(m, self.kit, self.body, self.HEAD)

    def _bracer(self, m, elbow, side):
        cylinder(0.032, 0.12, (0, 0, -0.13), self.kit["strap"], verts=10, radius_top=0.034, parent=elbow)

    def _tool(self, m):
        k = self.kit
        self.tool = []
        # The spear: a pivot that goes in the hand, and the shaft on it,
        # slid along to change the grip.
        self.spear = empty("spear", parent=self.body)
        self.shaft = empty("shaft", parent=self.spear)
        length = self.SPEAR - 0.2
        cylinder(0.0135, length, (length / 2, 0, 0), m["wood"], verts=8, rot=(0, math.pi / 2, 0), parent=self.shaft)
        cylinder(0.017, 0.05, (0.02, 0, 0), k["steel"], verts=8, rot=(0, math.pi / 2, 0), parent=self.shaft)  # butt cap
        cylinder(0.018, 0.07, (length + 0.02, 0, 0), k["steel"], verts=8, radius_top=0.012, rot=(0, math.pi / 2, 0), parent=self.shaft)  # socket
        sphere(0.06, (length + 0.11, 0, 0), k["edge"], scale=(1.75, 0.5, 0.16), parent=self.shaft)  # leaf blade
        sphere(0.012, (length + 0.05, 0, 0), k["steel"], scale=(1, 1, 1.4), parent=self.shaft)
        # The shield on the left arm, and slung on the back while rowing.
        self.shield = empty("shield", parent=self.body)
        _round_shield(m, k, self.shield)
        self.back_shield = empty("back_shield", (-0.16, 0.0, 0.88), parent=self.body)
        self.back_shield.rotation_euler = (0, -0.12, math.pi)
        _round_shield(m, k, self.back_shield)
        self.carried = [self.spear, self.shield]

    def _weapons(self, shown):
        for obj in self.carried:
            _show(obj, shown)
        _show(self.back_shield, not shown)

    def _shield_at(self, centre, yaw, tilt=-0.08):
        """Hold the shield up on the left arm, its face turned `yaw` from
        straight ahead (root coordinates)."""
        n = Euler((0, tilt, yaw)).to_matrix() @ Vector((1, 0, 0))
        grip = Vector(centre) - n * 0.045
        self._ik(1, grip, Vector(centre) + Vector((-0.25, 0.35, -0.35)))
        self.shield.location = self._local(centre)
        self.shield.rotation_euler = self._turn((0, tilt, yaw))

    def _spear_at(self, hand, pitch, yaw, grip, pole=(-0.3, -0.55, 0.5)):
        h = self._ik(-1, hand, pole)
        self._hold(self.spear, h, (0, pitch, yaw))
        self.shaft.location = (-grip, 0, 0)

    def _thrust(self, pose, pole):
        hip, shift, lean, turn = pose["body"]
        self._sit(hip, lean, turn)
        self.body.location.x += shift
        # Keep both soles on the same patch of ground as weight passes
        # from the rear leg to the bent front knee.
        for i, foot in enumerate((-.215, .23)):
            leg = self.legs[i]
            leg.location = (shift, (-.09, .09)[i], hip)
            thigh, knee = self._leg_to(foot-shift, -hip)
            leg.rotation_euler = (0, thigh, 0)
            self.knees[i].rotation_euler = (0, knee, 0)
        if hasattr(self, "wrists"):
            self.head.rotation_euler = (0, -.74*lean, -.85*turn)
        shaft, shield = pose["shaft"], pose["shield"]
        self._strike(self.spear, shaft[:3], shaft[3], shaft[4], pole)
        self.shaft.location.x = -self.GRIP_FIGHT
        self._shield_grip(shield[:3], shield[3], self.SHIELD_GRIP)

    def pose(self, anim, t):
        self._straighten()
        super().pose(anim, t)  # the boat, and rowing
        self._weapons(anim != "row")
        if anim == "row":
            return
        self._unbend_knees()
        s = math.sin(2 * math.pi * t)
        if self.mounted:
            return self._ride(anim, t)
        if anim == "idle":
            self._set_legs(0.0, 0.0)
            self._set_body(0.005 * s)
            self._spear_at((0.11, -0.22, 0.72 + 0.005 * s), -1.47, 0.0, self.GRIP_REST)
            self._shield_at((0.14, 0.27, 0.8 + 0.005 * s), 0.85)
        elif anim == "walk":
            swing = math.radians(26) * s
            self._set_legs(swing, -swing)
            bob = 0.03 * abs(math.cos(2 * math.pi * t))
            self._set_body(bob, math.radians(4))
            self._spear_at((0.13 - 0.04 * s, -0.22, 0.75 + bob), -1.33, 0.0, self.GRIP_REST)
            self._shield_at((0.16, 0.27, 0.82 + bob), 0.8)
        elif anim == "attack":
            # Underarm thrust. The shield leads, then opens a lane for
            # the point as the right shoulder comes through.
            self._thrust(_melee_keys([
                (0, dict(body=(.603,0,.07,-.12), shaft=(.213,-.264,.89,-.22,.10), shield=(.31,.21,.89,.36))),
                (.26, dict(body=(.574,-.063,-.024,-.42), shaft=(-.06,-.307,.817,-.14,.08), shield=(.39,.18,.95,.23))),
                (.36, dict(body=(.553,-.014,.082,-.26), shaft=(.063,-.316,.838,-.10,.11), shield=(.38,.22,.914,.32))),
                (.50, dict(body=(.549,.093,.244,.20), shaft=(.592,-.214,.961,-.045,.14), shield=(.373,.318,.839,.61))),
                (.58, dict(body=(.537,.105,.263,.25), shaft=(.658,-.184,.94,.012,.15), shield=(.357,.33,.812,.68))),
                (.77, dict(body=(.572,.027,.121,-.07), shaft=(.302,-.255,.843,-.06,.12), shield=(.344,.249,.866,.43))),
            ], t), (-.13, -1.04, 1.36))

    def _ride(self, anim, t):
        """Cavalry ride with sword and shield; see `Swordsman`."""


class Swordsman(Infantry):
    """The cavalry's rider: the spearman's coat, cap and shield, with a
    sword. One loop of `attack` is one cut, from over the shoulder down
    past the horse's neck."""

    def _tool(self, m):
        super()._tool(m)
        k = self.kit
        for obj in (self.spear, *self.spear.children_recursive):
            bpy.data.objects.remove(obj, do_unlink=True)
        self.sword = empty("sword", parent=self.body)
        sphere(0.022, (-0.07, 0, 0), k["brass"], parent=self.sword)  # pommel
        cylinder(0.015, 0.1, (-0.015, 0, 0), k["strap"], verts=8, rot=(0, math.pi / 2, 0), parent=self.sword)  # grip
        cylinder(0.012, 0.15, (0.04, 0, 0), k["brass"], verts=8, rot=(0, 0, 0), parent=self.sword).scale = (1, 1.2, 1)  # cross guard
        blade = MeshBuilder("blade")
        blade.loft(
            [
                [(0.05, 0.004, -0.022), (0.05, 0.004, 0.022), (0.05, -0.004, 0.022), (0.05, -0.004, -0.022)],
                [(0.5, 0.004, -0.017), (0.5, 0.004, 0.017), (0.5, -0.004, 0.017), (0.5, -0.004, -0.017)],
                [(0.58, 0.001, -0.001), (0.58, 0.001, 0.001), (0.58, -0.001, 0.001), (0.58, -0.001, -0.001)],
            ],
            k["edge"],
        )
        blade.finish(parent=self.sword)
        self.carried = [self.sword, self.shield]

    def _ride(self, anim, t):
        s = math.sin(2 * math.pi * t)
        if anim == "attack":
            # Turn from the seat, leading with the shield. The cutting
            # edge trails the elbow, passes the hand at contact (9/18),
            # then carries down outside the horse's right shoulder.
            k = _melee_keys([
                (0,    dict(body=(.045,-.08,.68), sword=(.196,-.274,.945,-1.24,.09), shield=(.235,.298,.972,.64))),
                (3/18, dict(body=(-.033,-.34,.93), sword=(.119,-.342,1.175,-1.68,.17), shield=(.32,.267,1.017,.41))),
                (5/18, dict(body=(-.094,-.48,1.16), sword=(.088,-.36,1.314,-2.165,.24), shield=(.347,.248,1.021,.30))),
                (6/18, dict(body=(-.016,-.30,1.28), sword=(.193,-.389,1.343,-1.935,.22), shield=(.343,.266,1.007,.36))),
                (8/18, dict(body=(.22,.20,1.43), sword=(.481,-.376,1.01,-.749,.15), shield=(.263,.337,.913,.68))),
                (9/18, dict(body=(.294,.37,1.46), sword=(.547,-.338,.875,-.23,.135), shield=(.216,.364,.87,.83))),
                (11/18, dict(body=(.284,.36,1.47), sword=(.408,-.322,.71,.363,.135), shield=(.17,.376,.84,.93))),
                (14/18, dict(body=(.139,.12,1.04), sword=(.227,-.305,.744,-.078,-.15), shield=(.184,.352,.907,.84))),
            ], t)
            lean, turn, elbow = k["body"]
            self._set_legs(-.2, -.2, spread=.08, roll=.4)
            self._sit(self.HIP_Z, lean, turn)
            if hasattr(self, "wrists"):
                self.head.rotation_euler = (0, -.72*lean, -.8*turn)
            sword, shield = k["sword"], k["shield"]
            self._strike(self.sword, sword[:3], sword[3], sword[4], (-.06, -.88, elbow))
            self._shield_grip(shield[:3], shield[3], self.SHIELD_GRIP)
            return
        bob = 0.004 * s if anim == "idle" else 0.012 * math.cos(4 * math.pi * t)
        self._astride(0.04 if anim == "idle" else 0.08, 0.0, bob)
        h = self._ik(-1, (0.16, -0.24, 0.9 + bob), (-0.2, -0.6, 0.6))
        self._hold(self.sword, h, (0, -1.25, 0.0))
        self._shield_at((0.14, 0.3, 0.95 + bob), 1.0)


class Archer(_Armed):
    """A bowman in light clothes: a team tunic over linen sleeves, a felt
    cap with a feather, a quiver on the back and a bow in the left hand.
    One loop of `attack` is one shot: loose, nock, draw to the cheek. The
    game draws the arrow in flight, so the arrow on the string vanishes at
    the loose."""

    BOW = 0.43  # half the bow's length
    BRACE = .115  # distance from the grip to the relaxed string
    CAP = "felt"

    def _sleeve(self, m):
        return self.kit["linen"]

    def _bracer(self, m, elbow, side):
        if side > 0:  # the bow arm's bracer
            cylinder(0.031, 0.11, (0, 0, -0.14), self.kit["strap"], verts=10, radius_top=0.034, parent=elbow)

    def _torso(self, m):
        b, team, k, trim = self.body, m["team"], self.kit, self.trim
        cylinder(0.142, 0.17, (0, 0, 0.67), team, verts=20, radius_top=0.12, parent=b)  # skirt
        cylinder(0.122, 0.34, (0, 0, 0.91), team, verts=20, radius_top=0.112, parent=b)  # tunic
        sphere(0.118, (0, 0, 1.055), team, scale=(0.82, 1.42, 0.42), parent=b)  # shoulders
        for i in range(10):
            a = (i + 0.5) * 2.0 * math.pi / 10
            cylinder(0.012, 0.14, (0.132 * math.cos(a), 0.132 * math.sin(a), 0.66), team, verts=8, radius_top=0.003, rot=(0, -0.2, a), parent=b)
        ring(0.142, 0.011, (0, 0, 0.592), trim, parent=b)  # hem
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)  # neck
        cylinder(0.06, 0.03, (0, 0, 1.105), k["linen"], verts=12, parent=b)  # shirt collar
        cylinder(0.126, 0.04, (0, 0, 0.8), k["strap"], verts=20, parent=b)  # belt
        for x in (0.118, -0.118):  # the quiver's strap, across the chest and back
            box((0.012, 0.03, 0.4), (x, 0.0, 0.93), k["strap"], rot=(0.62 if x > 0 else -0.62, 0, 0), parent=b)
        # A knife on the right hip.
        cylinder(0.014, 0.12, (0.03, -0.135, 0.72), k["strap"], verts=6, parent=b)
        # The quiver, high on the back over the right shoulder, full of
        # arrows fletched in white.
        q = empty("quiver", (-0.15, -0.04, 0.92), parent=b)
        q.rotation_euler = (0.32, -0.12, 0)
        cylinder(0.05, 0.4, (0, 0, 0), k["strap"], verts=12, radius_top=0.056, parent=q)
        ring(0.056, 0.01, (0, 0, 0.2), k["brass"], parent=q)
        ring(0.052, 0.008, (0, 0, -0.12), k["brass"], parent=q)
        for j, (dx, dy) in enumerate(((0.02, 0.02), (-0.02, 0.02), (0.02, -0.02), (-0.02, -0.02), (0.0, 0.0))):
            cylinder(0.005, 0.12, (dx, dy, 0.25), m["wood"], verts=4, parent=q)
            for fa in (0.0, 2.1, 4.2):
                sphere(0.016, (dx + 0.008 * math.cos(fa), dy + 0.008 * math.sin(fa), 0.29 + 0.01 * (j % 2)), k["feather"], scale=(0.4, 0.4, 2.2), subdiv=1, parent=q)

    def _hat(self, m):
        b, k, h = self.body, self.kit, self.HEAD
        if self.CAP == "steppe":
            # A pointed felt cap with a fur brim turned up.
            cylinder(0.09, 0.15, (-0.02, 0, h + 0.1), m["team"], verts=16, radius_top=0.025, parent=b)
            sphere(0.088, (-0.02, 0, h + 0.04), m["team"], scale=(1.05, 1.0, 0.7), parent=b)
            ring(0.092, 0.026, (-0.02, 0, h + 0.04), k["fur"], parent=b)
            return
        # A felt cap, its brim turned up behind and peaked in front, and a
        # long feather swept back.
        sphere(0.094, (-0.022, 0, h + 0.045), k["felt"], scale=(1.12, 1.0, 0.8), parent=b)
        brim = cylinder(0.11, 0.025, (-0.01, 0, h + 0.03), k["felt"], verts=20, radius_top=0.1, parent=b)
        brim.scale = (1.25, 0.95, 1.0)
        brim.rotation_euler = (0, 0.18, 0)
        ring(0.096, 0.009, (-0.022, 0, h + 0.05), m["team"], parent=b)  # band
        plume = sphere(0.075, (-0.08, 0.07, h + 0.12), k["feather"], scale=(1.5, 0.16, 0.32), parent=b)
        plume.rotation_euler = (0.2, 0.55, 0.2)

    def _tool(self, m):
        k = self.kit
        self.tool = []
        L = self.BOW
        # The bow: two limbs pivoting at the grip so they flex as it is
        # drawn. The bow's +X faces the target, its limbs run along Z, and
        # the string is on the -X side.
        self.bow = empty("bow", parent=self.body)
        cylinder(0.022, 0.1, (0, 0, 0), k["strap"], verts=10, parent=self.bow)  # grip
        self.limbs = []
        recurve = self.CAP == "steppe"
        for sign in (1, -1):
            limb = empty("limb", parent=self.bow)
            pts = [(0.0, 0, 0.04), (-0.025, 0, 0.18), (-0.06, 0, 0.32), (-0.08, 0, L)]
            if recurve:
                pts = [(0.0, 0, 0.04), (-0.03, 0, 0.14), (-0.07, 0, 0.24), (-0.07, 0, L - 0.05), (-0.035, 0, L)]
            mb = MeshBuilder("limb")
            mb.tube([(x, y, z * sign) for x, y, z in pts], 0.016, k["bow"], sides=8, radius_end=0.008)
            mb.finish(parent=limb)
            if recurve:  # horn tips
                sphere(0.012, (-0.035, 0, L * sign), k["linen"], parent=limb)
            self.limbs.append((limb, Vector((pts[-1][0], 0, L * sign)), sign))
        self.strings = [rod(0.0045, k["string"], parent=self.bow, verts=4) for _ in range(2)]
        # The arrow on the string, built along +Z from its nock.
        self.arrow = empty("arrow", parent=self.bow)
        cylinder(0.0065, 0.62, (0, 0, 0.31), m["wood"], verts=5, parent=self.arrow)
        cylinder(0.014, 0.05, (0, 0, 0.64), k["steel"], verts=6, radius_top=0.0, parent=self.arrow)
        for fa in (0.0, 2.1, 4.2):
            sphere(0.02, (0.009 * math.cos(fa), 0.009 * math.sin(fa), 0.06), k["feather"], scale=(0.35, 0.35, 2.0), subdiv=1, parent=self.arrow)

    def _bow_at(self, hand, euler, draw_hand=None):
        """Hold the bow in the left hand at `hand` (body coordinates),
        turned `euler` (root coordinates). With `draw_hand` (body
        coordinates) the string is pulled back to it."""
        self._hold(self.bow, hand, euler)
        nock = Vector((-self.BRACE, 0, 0))
        flex = 0
        loaded = draw_hand is not None
        if loaded:
            # Each half of the string keeps its resting length. Solve
            # the grip-tip-nock triangle as the hand draws along bow X.
            tip = self.limbs[0][1]
            length = (tip - nock).length
            nock = self.bow.matrix_basis.inverted() @ Vector(draw_hand)
            a, b = tip.length, nock.length
            cosine = (a*a + b*b - length*length) / (2*a*b)
            flex = math.atan2(tip.z, -tip.x) - math.acos(_clamp(cosine, -1, 1))
        for string, (limb, tip, sign) in zip(self.strings, self.limbs):
            limb.rotation_euler = (0, -flex * sign, 0)
            stretch(string, limb.matrix_basis @ tip, nock)
        _show(self.arrow, loaded)
        if loaded:
            _aim(self.arrow, nock, Vector((0, .027, .042)) - nock)

    def pose(self, anim, t):
        self._straighten()
        super().pose(anim, t)
        _show(self.bow, anim != "row")
        if anim == "row":
            _show(self.arrow, False)
            return
        self._unbend_knees()
        s = math.sin(2 * math.pi * t)
        if self.mounted:
            return self._ride(anim, t)
        if anim == "idle":
            self._set_legs(0.0, 0.0)
            self._set_body(0.005 * s)
            self._ik(-1, (0.03, -0.21, 0.6), (-0.3, -0.4, 0.8))
            h = self._ik(1, (0.07, 0.22, 0.63 + 0.004 * s), (-0.3, 0.4, 0.8))
            self._bow_at(h, (0.06, 0.12, 0.0))
        elif anim == "walk":
            swing = math.radians(28) * s
            self._set_legs(swing, -swing)
            bob = 0.03 * abs(math.cos(2 * math.pi * t))
            self._set_body(bob, math.radians(4))
            self._ik(-1, (0.04 - 0.16 * s, -0.2, 0.6 + bob), (-0.3, -0.4, 0.8))
            h = self._ik(1, (0.1 + 0.04 * s, 0.22, 0.65 + bob), (-0.3, 0.4, 0.8))
            self._bow_at(h, (0.06, 0.2, 0.0))
        elif anim == "attack":
            self._shoot(t, (.571, -.13, 1.12), (.23, .02, .07), .465, feet=(-.15, .175))

    def _shoot(self, t, aim, bow_turn, draw, feet=None):
        """Loose at frame zero. Only the string springs forward: the
        drawing hand follows through past the ear, returning to the
        resting string at frame 8. Finish with the next arrow at anchor."""
        t %= 1
        anchor = Vector(aim) - draw * Euler(bow_turn).to_matrix().col[0]
        rest = (.36, -.032, 1.018)
        # Tip the new shaft up over the horse's neck while nocking.
        low = (.4, -.10, .06)
        pickup = Vector(rest) - self.BRACE * Euler(low).to_matrix().col[0]
        released = anchor + Vector((-.024, -.009, .006))
        k = _melee_keys([
            (0,     dict(body=(.035,-.97), grip=aim, turn=bow_turn, hand=released)),
            (2/18,  dict(body=(.012,-.79), grip=(.512,.006,1.145), turn=(.26,.074,.09), hand=(-.039,-.138,1.222))),
            (3/18,  dict(body=(.046,-.72), grip=(.462,.016,1.084), turn=(.36,.108,.04), hand=(-.089,-.122,1.26))),
            (6/18,  dict(body=(.096,-.64), grip=(.37,-.005,.977), turn=(.39,.21,.03), hand=(.144,-.106,1.123))),
            (8/18,  dict(body=(.043,-.62), grip=rest, turn=low, hand=pickup)),
            (10/18, dict(body=(.049,-.57), grip=(.405,.01,1.025), turn=(.38,-.16,.06), hand=pickup)),
            (13/18, dict(body=(.066,-.82), grip=(.514,.021,1.101), turn=(.258,-.04,.312), hand=anchor)),
            (16/18, dict(body=(.036,-.961), grip=aim, turn=bow_turn, hand=anchor)),
            (17/18, dict(body=(.035,-.97), grip=aim, turn=bow_turn, hand=anchor)),
        ], t)
        lean, twist = k["body"]
        if feet:
            self._stand(.626, lean, twist, feet)
            for leg, knee, ankle in zip(self.legs, self.knees, getattr(self, "ankles", ())):
                ankle.rotation_euler.y = -leg.rotation_euler.y - knee.rotation_euler.y
        else:
            self._set_legs(-.2, -.2, spread=.08, roll=.4)
            self._sit(self.HIP_Z, lean, twist)
        if hasattr(self, "wrists"):
            self.head.rotation_euler = (0, -.7*lean, -.93*twist)
        frame = self._turn(k["turn"]).to_matrix()
        h = self._ik(1, k["grip"], (.15, .42, .89), frame.col[2])
        held = t >= 8/18
        pull = self.BRACE + (draw-self.BRACE)*_smooth((18*t-8)/8)
        point = self.body.matrix_basis @ (h - pull*frame.col[0]) if held else k["hand"]
        # Bring the elbow around to pick up the string, then drive it
        # back. Rotate the raised sleeve out so the elbow stays on the
        # same side of the skin's 180-degree blend throughout recovery.
        aiming = _smooth((18*t-10)/6) if held else 1-_smooth(6*t)
        pole = (.09 - .84*aiming, -.87, 1.06 + .16*aiming)
        hand = self._ik(-1, point, pole, frame.col[2], upper_roll=-math.pi/2)
        self._bow_at(h, k["turn"], hand if held else None)

    def _ride(self, anim, t):
        s = math.sin(2 * math.pi * t)
        if anim == "attack":
            self._shoot(t, (.575, .065, 1.165), (.417, .03, .39), .507)
            return
        bob = 0.004 * s if anim == "idle" else 0.012 * math.cos(4 * math.pi * t)
        self._astride(0.04 if anim == "idle" else 0.08, 0.0, bob)
        self._ik(-1, (0.12, -0.2, 0.78 + bob), (-0.3, -0.5, 0.8))
        h = self._ik(1, (0.24, 0.12, 0.86 + bob), (-0.3, 0.5, 0.6))
        self._bow_at(h, (0.3, -0.5, 0.0))


class HorseArcher(Archer):
    """The mounted archer's rider: a short recurved bow and a pointed felt
    cap with a fur brim."""

    BOW = 0.34
    CAP = "steppe"


# The horse --------------------------------------------------------------------


class Horse:
    """A saddled horse, about a man's shoulder high at the withers, on four
    two-jointed legs. `pose` walks it at a trot (diagonal pairs of legs
    together), stands it, or tosses its head and paws for `attack`.

    The body is an empty everything hangs from; the legs pivot at the elbow
    and stifle and bend at the knee and hock. `saddle` adds the tack: a
    saddle cloth in the team colour, saddle, girth, breast strap and bridle.
    """

    def __init__(self, parent=None, coat="bay", saddle=True, blaze=True):
        m, k = M(), kit_mats()
        self.k = k
        self.root = empty("horse", parent=parent)
        self.body = b = empty("horse_body", parent=self.root)
        hide = k[f"coat_{coat}"]
        dark = k["mane"]
        # Barrel, chest and hindquarters.
        sphere(0.25, (0.0, 0, 0.79), hide, scale=(1.75, 0.84, 0.92), subdiv=3, parent=b)
        sphere(0.22, (0.31, 0, 0.82), hide, scale=(1.0, 0.92, 1.12), subdiv=3, parent=b)
        sphere(0.24, (-0.33, 0, 0.83), hide, scale=(1.08, 0.9, 0.98), subdiv=3, parent=b)
        sphere(0.12, (0.4, 0, 0.73), hide, scale=(0.8, 1.2, 1.1), parent=b)  # breast
        for side in (-1, 1):
            sphere(0.1, (0.3, 0.1 * side, 0.7), hide, scale=(1.1, 0.6, 1.4), parent=b)  # shoulder and upper arm
            sphere(0.12, (-0.35, 0.09 * side, 0.77), hide, scale=(1.15, 0.6, 1.2), parent=b)  # thigh
        # Neck and head.
        self.neck = empty("neck", (0.4, 0, 0.96), parent=b)
        _seg((-0.04, 0, -0.06), (0.25, 0, 0.36), 0.15, 0.08, hide, parent=self.neck, verts=14, flat=0.72)
        mane = MeshBuilder("mane")
        for j in range(9):
            u = j / 8
            p = Vector((-0.06 + 0.29 * u, 0, 0.06 + 0.38 * u))
            mane.box(p, (0.08, 0.035, 0.07), dark, rot=(0, -0.65 + 0.15 * math.sin(j * 1.7), 0))
        mane.finish(parent=self.neck)
        self.head = empty("head", (0.27, 0, 0.38), parent=self.neck)
        horse_head(self.head, hide, k, blaze=blaze)
        # Tail.
        self.tail = empty("tail", (-0.55, 0, 0.93), parent=b)
        _seg((0.02, 0, 0.02), (-0.07, 0, -0.06), 0.045, 0.04, hide, parent=self.tail)
        _seg((-0.04, 0, 0.0), (-0.13, 0, -0.3), 0.045, 0.065, dark, parent=self.tail, flat=0.6)
        _seg((-0.13, 0, -0.3), (-0.15, 0, -0.6), 0.065, 0.02, dark, parent=self.tail, flat=0.6)
        # Legs: [(upper pivot, lower pivot, front?)].
        self.legs = []
        for front in (True, False):
            for side in (-1, 1):
                x, z = (0.31, 0.66) if front else (-0.36, 0.7)
                up = empty("leg", (x, 0.11 * side, z), parent=b)
                if front:
                    _seg((0, 0, 0.06), (0, 0, -0.3), 0.062, 0.04, hide, parent=up)  # forearm
                    low = empty("knee", (0, 0, -0.3), parent=up)
                    sphere(0.042, (0, 0, 0), hide, scale=(1.0, 0.9, 1.1), parent=low)
                    tip = (0.035, 0, -0.36)
                    cannon = -0.21
                else:
                    _seg((0.0, 0, 0.04), (-0.1, 0, -0.3), 0.08, 0.045, hide, parent=up)  # gaskin
                    low = empty("hock", (-0.1, 0, -0.3), parent=up)
                    sphere(0.044, (0, 0, 0), hide, scale=(1.2, 0.85, 1.0), parent=low)
                    tip = (0.035, 0, -0.4)
                    cannon = -0.25
                _seg((0, 0, 0), (0, 0, cannon), 0.033, 0.03, dark, parent=low)  # cannon
                sphere(0.036, (0, 0, cannon - 0.01), dark, parent=low)  # fetlock
                _seg((0, 0, cannon - 0.01), (tip[0] - 0.005, 0, tip[2] + 0.05), 0.03, 0.03, dark, parent=low)  # pastern
                cylinder(0.042, 0.06, (tip[0], 0, tip[2] + 0.03), k["hoof"], verts=12, radius_top=0.033, parent=low)
                self.legs.append((up, low, front, side))
        self.reins = []
        if saddle:
            self._tack(m, k)
        self.parts = [self.root, *self.root.children_recursive, *self.reins]

    def dress_for_travel(self):
        """Wind-combed guard hairs along the poll and a divided tail."""
        mane = MeshBuilder("guard hairs")
        for i in range(18):
            u = i/18
            x, z = -.065 + .29*u, .08 + .38*u
            side = (-1 if i % 2 else 1) * (.05 + .012*math.sin(i))
            mane.tube([(x, 0, z), (x-.035, side*.62, z+.01),
                       (x-.073, side, z-.04), (x-.095, side, z-.112+.018*math.cos(i))],
                      .023, self.k["mane"], radius_end=.002, sides=6)
        self.parts.append(mane.finish(parent=self.neck))
        sweep = MeshBuilder("tail locks")
        for i in range(7):
            y = .015*(i-3)
            sweep.tube([(-.047, 0, -.023), (-.127, y, -.23),
                        (-.148, y, -.4), (-.205+.035*math.sin(i), y, -.58+.055*math.cos(i))],
                       .024, self.k["mane"], radius_end=.004, sides=6)
        self.parts.append(sweep.finish(parent=self.tail))

    def _tack(self, m, k):
        b = self.body
        # Saddle cloth over the back, hanging below the saddle flaps, in the
        # team colour with a pale hem.
        profile = []
        for j in range(13):
            a = -1.62 + 3.24 * j / 12
            profile.append((0.222 * math.sin(a), 0.79 + 0.245 * math.cos(a)))
        profile = [(profile[0][0], 0.6)] + profile + [(profile[-1][0], 0.6)]
        _drape(profile, -0.27, 0.17, 0.012, m["team"], 0.79, parent=b, name="saddle_cloth")
        for side in (-1, 1):
            cylinder(0.012, 0.44, (-0.05, side * 0.236, 0.605), k["linen"], verts=6, rot=(0, math.pi / 2, 0), parent=b)
        # Saddle: the seat, a high pommel and cantle, flaps and stirrups.
        sphere(0.17, (-0.04, 0, 1.03), k["saddle"], scale=(1.35, 0.95, 0.28), parent=b)
        sphere(0.06, (0.12, 0, 1.07), k["saddle"], scale=(0.8, 1.2, 1.0), parent=b)  # pommel
        sphere(0.07, (-0.2, 0, 1.08), k["saddle"], scale=(0.6, 1.5, 1.0), parent=b)  # cantle
        for side in (-1, 1):
            flap = sphere(0.1, (-0.02, side * 0.215, 0.9), k["saddle"], scale=(1.2, 0.18, 1.3), parent=b)
            flap.rotation_euler = (side * 0.25, 0, 0)
        # Girth and breast strap.
        girth = ring(0.24, 0.016, (0.08, 0, 0.8), k["strap"], rot=(0, math.pi / 2, 0), parent=b, segments=24)
        girth.scale = (1, 0.92, 1.03)
        breast = ring(0.23, 0.014, (0.33, 0, 0.84), k["strap"], rot=(0, math.pi / 2 + 0.45, 0), parent=b, segments=24)
        breast.scale = (1.0, 0.95, 1.05)
        # Reins, from the bit to the pommel (placed each frame).
        self.reins = [rod(0.007, k["strap"], verts=4) for _ in range(2)]

    def show(self, shown):
        for obj in self.parts:
            obj.hide_render = not shown

    def place_reins(self, hands=None):
        """Run the reins from the bit to the pommel (or to `hands`, world
        points). Needs the scene updated first."""
        if not self.reins:
            return
        bpy.context.view_layer.update()
        for side, r in zip((-1, 1), self.reins):
            bit = self.head.matrix_world @ Vector((0.2, 0.052 * side, -0.17))
            end = hands[0 if side < 0 else 1] if hands else self.body.matrix_world @ Vector((0.11, 0.06 * side, 1.06))
            stretch(r, bit, end)

    def _leg(self, i, upper, lower):
        up, low, _, _ = self.legs[i]
        up.rotation_euler = (0, upper, 0)
        low.rotation_euler = (0, lower, 0)

    def pose(self, anim, t):
        s = math.sin(2 * math.pi * t)
        self.tail.rotation_euler = (0, 0.1 + 0.08 * s, 0.25 * math.sin(2 * math.pi * t + 0.8))
        if anim == "walk":
            self._trot(t)
            return
        for i in range(4):
            self._leg(i, 0.0, 0.0)
        if anim == "attack":
            # Rears its head and paws the ground with the near fore.
            k = math.sin(math.pi * _clamp((t - 0.25) / 0.5, 0, 1))
            self.body.location = (0, 0, 0.0)
            self.body.rotation_euler = (0, -0.05 * k, 0)
            self.neck.rotation_euler = (0, -0.25 * k, 0)
            self.head.rotation_euler = (0, 0.15 * k, 0)
            self._leg(1, -0.55 * k, 1.3 * k)
            self._leg(0, 0.0, 0.0)
            return
        # Standing: breathing, a slow nod, ears and tail moving.
        self.body.location = (0, 0, 0.003 * s)
        self.body.rotation_euler = (0, 0, 0)
        self.neck.rotation_euler = (0, 0.06 + 0.05 * math.sin(2 * math.pi * t + 1.0), 0)
        self.head.rotation_euler = (0, 0.05 * s, 0)
        self._leg(3, 0.0, -0.08)  # resting a hind leg

    def _trot(self, t):
        """Track a diagonal pair of hooves in ground space, then recover.

        The chariot team takes shorter, more frequent steps than a rider.
        The turn of the wheel and the stance therefore cover the same arc.
        """
        travel = getattr(self, "stride_tiles", Mounted.stride_tiles) / .85
        stance = min(.31, .58 / travel)
        phase = 4 * math.pi * (t - stance/2)
        # One compression per supporting diagonal. Keep enough travel at
        # touchdown and toe-off for the planted hooves to reach the ground.
        drop = .092 + .033*math.cos(phase)
        self.body.location = (0, 0, -drop)
        self.body.rotation_euler = (0, .012*math.sin(phase), 0)
        self.neck.rotation_euler = (0, .086 + .061*math.cos(phase-.54), 0)
        self.head.rotation_euler = (0, -.039*math.cos(phase-.84), 0)
        body = self.body.matrix_basis.inverted()
        for i, (up, low, front, side) in enumerate(self.legs):
            u = (t + (0 if front == (side > 0) else .5)) % 1.
            x = travel * (stance/2 - u)
            z = 0.
            if u > stance:
                w = (u - stance) / (1 - stance)
                # Smoothstep adds exactly one stride without a discontinuity
                # in speed at toe-off or touchdown.
                x += travel*w*w*(3 - 2*w)
                z = (.238 if front else .183) * math.sin(math.pi*w) ** .77
            tip = Vector((.035, 0, -.36 if front else -.4))
            neutral = up.location + low.location + tip
            target = body @ (neutral + Vector((x, 0, z))) - up.location
            a, b = low.location.length, tip.length
            cos_knee = (target.length_squared - a*a - b*b) / (2*a*b)
            bend = (1 if front else -1) * math.acos(_clamp(cos_knee, -1., 1.))
            hip = math.atan2(-target.x, -target.z) - math.atan2(b*math.sin(bend), a + b*math.cos(bend))
            rest = math.atan2(-low.location.x, -low.location.z)
            self._leg(i, hip-rest, bend + rest - math.atan2(-tip.x, -tip.z))


def horse_head(head, hide, k, blaze=True, bridle=True):
    """A horse's head on the empty `head` at the poll: skull, muzzle, ears,
    eyes and a forelock, with a bridle."""
    sphere(0.085, (0.0, 0, 0.0), hide, scale=(1.1, 0.8, 0.95), parent=head)  # skull
    _seg((0.02, 0, -0.01), (0.25, 0, -0.19), 0.08, 0.056, hide, parent=head, verts=12, flat=0.78)  # face
    sphere(0.06, (0.25, 0, -0.2), hide, scale=(1.05, 0.85, 0.9), parent=head)  # muzzle
    sphere(0.06, (0.07, 0, -0.08), hide, scale=(1.0, 0.95, 0.9), parent=head)  # cheeks
    for side in (-1, 1):
        sphere(0.016, (0.06, 0.06 * side, 0.0), k["eye"], parent=head)
        sphere(0.012, (0.29, 0.028 * side, -0.2), k["mane"], parent=head)  # nostril
        ear = cylinder(0.025, 0.09, (-0.01, 0.04 * side, 0.1), hide, verts=8, radius_top=0.004, parent=head)
        ear.rotation_euler = (-0.25 * side, -0.25, 0)
        ear.scale = (0.7, 1, 1)
    forelock = sphere(0.04, (0.04, 0, 0.06), k["mane"], scale=(1.5, 0.6, 0.6), parent=head)
    forelock.rotation_euler = (0, 0.6, 0)
    if blaze:
        stripe = sphere(0.04, (0.16, 0, -0.09), k["blaze"], scale=(2.6, 0.5, 0.25), parent=head)
        stripe.rotation_euler = (0, 0.66, 0)
    if bridle:
        nose = ring(0.06, 0.009, (0.19, 0, -0.15), k["strap"], rot=(0, math.pi / 2 + 0.66, 0), parent=head, segments=16)
        nose.scale = (1.0, 0.85, 1.0)
        brow = ring(0.07, 0.008, (0.0, 0, 0.02), k["strap"], rot=(0, math.pi / 2 - 0.3, 0), parent=head, segments=16)
        brow.scale = (1.0, 0.95, 1.0)
        for side in (-1, 1):
            _seg((0.02, 0.06 * side, 0.02), (0.19, 0.05 * side, -0.16), 0.008, 0.008, k["strap"], parent=head, verts=4)
            ring(0.016, 0.005, (0.21, 0.052 * side, -0.18), k["steel"], rot=(math.pi / 2, 0, 0), parent=head, segments=10)


# Mounted units ----------------------------------------------------------------


class Mounted:
    """A soldier in the saddle of a horse. Both turn and move together;
    the horse trots for `walk`, and for `row` the rider sits in the
    citizen's rowing boat and the horse is left out."""

    stride_tiles = 2.2
    RIDER = Swordsman
    COAT = "bay"
    SEAT = (-0.03, 1.05)  # where the rider's hips sit on the horse

    def __init__(self, culture="european"):
        self.root = empty("mounted")
        self.horse = Horse(parent=self.root, coat=self.COAT)
        self.rider = self.RIDER(mounted=True)

    def face(self, direction):
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def pose(self, anim, t):
        rider = self.rider
        if anim == "row":
            rider.root.parent = self.root
            rider.root.location = (0, 0, 0)
            self.horse.show(False)
            rider.mounted = False
            rider.pose("row", t)
            return
        self.horse.show(True)
        rider.root.parent = self.horse.body
        rider.root.location = (self.SEAT[0], 0, self.SEAT[1] - rider.HIP_Z)
        rider.mounted = True
        self.horse.pose(anim, t)
        rider.pose(anim, t)
        self.horse.place_reins()


class Cavalry(Mounted):
    """A horseman with sword and shield on a bay."""

    RIDER = Swordsman
    COAT = "bay"


class MountedArcher(Mounted):
    """A horse archer with a short bow on a chestnut."""

    RIDER = HorseArcher
    COAT = "chestnut"
