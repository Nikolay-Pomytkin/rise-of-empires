"""Siege engines: the catapult and the trebuchet, built at a siege factory.

Each is a wheeled timber engine with no crew, one look for every culture,
and these animations:

- `idle`: wound back and loaded, a team pennant stirring.
- `walk`: rolling, its wheels turning a spoke a cycle and the frame rocking
  a little over the ground.
- `attack`: one shot. The game plays it once for each blow and holds the
  last frame until the next, so the first frame is the arm mid-throw (the
  stone leaves as the game looses it) and the last is wound back down with
  a new stone, ready.

Team colour is on the catapult's crossbar pad and the trebuchet's
counterweight, and on both pennants. Built at the origin facing +X,
standing on Z = 0, each has a `root`, `face(direction)` and
`pose(anim, t)` for render_all.py, and can also stand still in a scene (the
siege factory's yard).
"""

import math

from mathutils import Vector

from kit import box, cylinder, empty, ring, sphere
from models import BM, rod, stretch


def _smooth(e):
    e = max(0.0, min(1.0, e))
    return e * e * (3.0 - 2.0 * e)


def _keyframes(keys, t):
    """Ease between (t, value) keys within one shot (no looping back)."""
    if t <= keys[0][0]:
        return keys[0][1]
    for (t0, a), (t1, b) in zip(keys, keys[1:]):
        if t0 <= t <= t1:
            return a + (b - a) * _smooth((t - t0) / (t1 - t0))
    return keys[-1][1]


def _wheel(m, parent, at, r, width, spokes=6):
    """A spoked wheel with an iron tyre, turning about Y (its empty's)."""
    hub = empty("wheel", at, parent=parent)
    ring(r - 0.022, 0.024, (0, 0, 0), m["timber"], rot=(math.pi / 2, 0, 0), parent=hub, segments=28)
    ring(r - 0.004, 0.012, (0, 0, 0), m["iron"], rot=(math.pi / 2, 0, 0), parent=hub, segments=28)
    cylinder(0.045, width, (0, 0, 0), m["wood"], verts=10, rot=(math.pi / 2, 0, 0), parent=hub)
    for k in range(spokes // 2):
        box((0.024, 0.02, 2 * r - 0.05), (0, 0, 0), m["wood"], rot=(0, k * 2 * math.pi / spokes, 0), parent=hub)
    return hub


def _pennant(m, parent, at, pole, w=0.26, h=0.15):
    """A pole with a team pennant that can stir (its `flag` empty)."""
    cylinder(0.014, pole, (at[0], at[1], at[2] + pole / 2), m["wood"], verts=6, parent=parent)
    sphere(0.022, (at[0], at[1], at[2] + pole + 0.01), m["gold"], subdiv=1, parent=parent)
    flag = empty("pennant", (at[0], at[1], at[2] + pole - 0.03), parent=parent)
    box((w, 0.012, h), (w / 2 + 0.01, 0, -h / 2), m["team"], parent=flag, bevel=False)
    box((w * 0.35, 0.012, h * 0.55), (w + 0.04, 0, -h * 0.5), m["team"], rot=(0, 0.25, 0), parent=flag, bevel=False)
    return flag


class _Engine:
    """What both engines share: a root, a body that rocks, wheels and a
    pennant."""

    SPOKES = 6

    def __init__(self, name):
        self.m = BM()
        self.root = empty(name)
        self.body = empty("body", parent=self.root)
        self.wheels = []
        self.pennant = None

    def face(self, direction):
        """Direction index 0..7, counter-clockwise from +X in 45 degree steps."""
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def _roll(self, t):
        """Wheels a spoke further round each cycle (so the loop joins up),
        and the frame rocking a little as it goes."""
        turn = 2 * math.pi / self.SPOKES * t
        for wheel in self.wheels:
            wheel.rotation_euler = (0, turn, 0)
        self.body.location = (0, 0, 0.012 * abs(math.sin(2 * math.pi * t)))
        self.body.rotation_euler = (0.012 * math.sin(2 * math.pi * t), 0, 0)

    def _still(self):
        for wheel in self.wheels:
            wheel.rotation_euler = (0, 0, 0)
        self.body.location = (0, 0, 0)
        self.body.rotation_euler = (0, 0, 0)

    def _stir(self, t, amount=0.25):
        if self.pennant is not None:
            self.pennant.rotation_euler = (0, 0, amount * math.sin(2 * math.pi * t) - 0.3)


class Catapult(_Engine):
    """A torsion catapult on four wheels: a throwing arm sprung from a twisted
    skein of rope at the back, a bucket at its end, and a padded crossbar
    between two uprights that stops it; a winch at the back hauls it down."""

    PIVOT = (0.05, 0.0, 0.42)
    ARM = 0.82
    COCKED = math.radians(-80)  # lying back over the frame, the bucket up
    STRUCK = math.radians(12)  # just past upright, against the crossbar
    DRUM = (-0.56, 0.0, 0.42)

    def __init__(self):
        super().__init__("catapult")
        m, b = self.m, self.body
        # Chassis: two side rails on cross beams.
        for y in (-0.3, 0.3):
            box((1.36, 0.09, 0.1), (0.0, y, 0.26), m["timber"], parent=b)
        for x in (-0.6, -0.25, 0.05, 0.6):
            box((0.09, 0.7, 0.08), (x, 0, 0.26), m["timber"], parent=b)
        box((0.5, 0.5, 0.03), (-0.3, 0, 0.3), m["wood"], parent=b)  # a deck the arm lies over
        for x in (-0.42, 0.42):
            cylinder(0.03, 0.86, (x, 0, 0.18), m["iron"], verts=8, rot=(math.pi / 2, 0, 0), parent=b)
            for y in (-0.4, 0.4):
                self.wheels.append(_wheel(m, b, (x, y, 0.18), 0.18, 0.06))
        # The skein the arm springs from, between two cheek blocks.
        for y in (-0.21, 0.21):
            box((0.2, 0.08, 0.26), (self.PIVOT[0], y, 0.42), m["timber"], parent=b)
            ring(0.075, 0.016, (self.PIVOT[0], y * 1.18, 0.42), m["iron"], rot=(math.pi / 2, 0, 0), parent=b)
        cylinder(0.07, 0.36, self.PIVOT, m["rope"], verts=14, rot=(math.pi / 2, 0, 0), parent=b)
        # Uprights with the padded crossbar, braced back to the chassis.
        stop_x = 0.27
        for y in (-0.27, 0.27):
            box((0.08, 0.08, 0.78), (stop_x, y, 0.69), m["timber"], parent=b)
            brace = rod(0.024, m["timber"], parent=b)
            stretch(brace, (stop_x + 0.03, y, 0.95), (0.62, y, 0.3))
        box((0.1, 0.62, 0.1), (stop_x, 0, 1.04), m["timber"], parent=b)
        sphere(0.1, (stop_x - 0.06, 0, 1.0), m["team"], scale=(0.55, 2.4, 0.75), parent=b)
        # The winch at the back: a drum with spoked handles.
        cylinder(0.06, 0.5, self.DRUM, m["wood"], verts=12, rot=(math.pi / 2, 0, 0), parent=b)
        for y in (-0.27, 0.27):
            box((0.12, 0.04, 0.22), (self.DRUM[0], y, self.DRUM[2] - 0.07), m["timber"], parent=b)
            for k in range(2):
                box((0.02, 0.02, 0.3), (self.DRUM[0], y * 1.08, self.DRUM[2]), m["wood"], rot=(0, k * math.pi / 2 + 0.4, 0), parent=b)
        # The arm, its bucket and the stone.
        self.arm = empty("arm", self.PIVOT, parent=b)
        box((0.07, 0.07, self.ARM), (0, 0, self.ARM / 2), m["wood"], parent=self.arm)
        for z in (0.25, 0.6):
            ring(0.05, 0.01, (0, 0, z), m["iron"], parent=self.arm)
        cylinder(0.1, 0.06, (0.05, 0, self.ARM - 0.02), m["wood"], verts=14, radius_top=0.12, rot=(0, math.pi / 2, 0), parent=self.arm)
        ring(0.11, 0.012, (0.08, 0, self.ARM - 0.02), m["iron"], rot=(0, math.pi / 2, 0), parent=self.arm)
        self.stone = sphere(0.075, (0.13, 0, self.ARM - 0.02), m["rock"], subdiv=2, parent=self.arm)
        self.rope = rod(0.008, m["rope"], parent=b)
        self.pennant = _pennant(m, b, (0.6, 0.3, 0.3), 0.75)
        self.pose("idle", 0.0)

    def _set_arm(self, angle, loaded, hauled):
        self.arm.rotation_euler = (0, angle, 0)
        self.stone.hide_render = not loaded
        tip = Vector(self.PIVOT) + Vector((math.sin(angle), 0, math.cos(angle))) * (self.ARM - 0.05)
        stretch(self.rope, Vector(self.DRUM) + Vector((0, 0, 0.05)), tip)
        self.rope.hide_render = not hauled

    def pose(self, anim, t):
        if anim == "walk":
            self._roll(t)
            self._set_arm(self.COCKED, True, True)
            self._stir(t, 0.4)
            return
        self._still()
        if anim != "attack":
            self._set_arm(self.COCKED, True, True)
            self._stir(t)
            return
        # One shot: flung up against the crossbar, a rebound, then wound
        # back down and a stone set in the bucket.
        angle = _keyframes(
            [
                (0.0, math.radians(-25)),
                (0.12, self.STRUCK),
                (0.25, math.radians(-2)),
                (0.33, math.radians(-6)),
                (0.85, self.COCKED),
            ],
            t,
        )
        self._set_arm(angle, t < 0.06 or t > 0.8, t > 0.3)
        # The whole frame jolts as the arm hits.
        jolt = math.exp(-((t - 0.13) / 0.06) ** 2)
        self.body.rotation_euler = (0, -0.03 * jolt, 0)
        self._stir(t, 0.35)


class Trebuchet(_Engine):
    """A counterweight trebuchet on a wheeled sled: two A-frames carry an
    axle, the beam swings on it, a box of stones hangs from the short end
    and a sling from the long one; a winch at the back hauls the long end
    down."""

    PIVOT = (0.0, 0.0, 1.35)
    LONG = 1.5
    SHORT = 0.4
    SLING = 0.5
    COCKED = math.radians(-129)  # the long end down behind, the sling in its trough
    RELEASE = math.radians(40)  # as far as the beam swings over
    DRUM = (-0.82, 0.0, 0.42)

    def __init__(self):
        super().__init__("trebuchet")
        m, b = self.m, self.body
        # The sled and its wheels.
        for y in (-0.42, 0.42):
            box((2.05, 0.11, 0.12), (0, y, 0.28), m["timber"], parent=b)
        for x in (-0.9, -0.3, 0.3, 0.9):
            box((0.1, 0.94, 0.1), (x, 0, 0.28), m["timber"], parent=b)
        for x in (-0.65, 0.65):
            cylinder(0.034, 1.12, (x, 0, 0.22), m["iron"], verts=8, rot=(math.pi / 2, 0, 0), parent=b)
            for y in (-0.53, 0.53):
                self.wheels.append(_wheel(m, b, (x, y, 0.22), 0.22, 0.07))
        # Two A-frames to the axle, cross-braced.
        top = self.PIVOT[2]
        for y in (-0.36, 0.36):
            for x0 in (-0.62, 0.62):
                leg = rod(0.045, m["timber"], parent=b)
                stretch(leg, (x0, y, 0.32), (0.0, y, top + 0.04))
            box((0.09, 0.09, top - 0.3), (0, y, (top + 0.3) / 2), m["timber"], parent=b)
            box((0.9, 0.07, 0.07), (0, y, 0.78), m["timber"], parent=b)
        cylinder(0.05, 0.92, self.PIVOT, m["iron"], verts=10, rot=(math.pi / 2, 0, 0), parent=b)
        # The beam, the counterweight and the sling.
        self.arm = empty("beam", self.PIVOT, parent=b)
        span = self.LONG + self.SHORT
        box((0.09, 0.09, span), (0, 0, (self.LONG - self.SHORT) / 2), m["wood"], parent=self.arm)
        for z in (-0.25, 0.4, 1.0):
            ring(0.065, 0.012, (0, 0, z), m["iron"], parent=self.arm)
        self.weight = empty("weight", (0, 0, -self.SHORT), parent=self.arm)
        for y in (-0.2, 0.2):
            stretch(rod(0.012, m["iron"], parent=self.weight), (0, y, 0), (0, y * 0.6, -0.12))
        box((0.42, 0.5, 0.36), (0, 0, -0.32), m["wood"], parent=self.weight)
        for x in (-0.215, 0.215):
            box((0.012, 0.42, 0.28), (x, 0, -0.32), m["team"], parent=self.weight, bevel=False)
        for z in (-0.17, -0.47):
            box((0.44, 0.52, 0.03), (0, 0, z), m["iron"], parent=self.weight)
        self.sling = rod(0.009, m["rope"], parent=b)
        self.pouch = empty("pouch", parent=b)
        sphere(0.07, (0, 0, 0), m["sack"], scale=(1.2, 1.0, 0.6), parent=self.pouch)
        self.stone = sphere(0.075, (0, 0, 0.04), m["rock"], subdiv=2, parent=self.pouch)
        self.rope = rod(0.009, m["rope"], parent=b)
        # The winch, and a trough the sling lies in when wound back.
        cylinder(0.07, 0.7, self.DRUM, m["wood"], verts=12, rot=(math.pi / 2, 0, 0), parent=b)
        for y in (-0.38, 0.38):
            ring(0.17, 0.018, (self.DRUM[0], y, self.DRUM[2]), m["wood"], rot=(math.pi / 2, 0, 0), parent=b)
        box((1.2, 0.16, 0.04), (-0.35, 0, 0.36), m["wood"], parent=b)
        self.pennant = _pennant(m, b, (0.0, 0.0, top + 0.06), 0.5)
        self.pose("idle", 0.0)

    def _point(self, angle, reach):
        """A point `reach` along the beam from the axle, at `angle`."""
        return Vector(self.PIVOT) + Vector((math.sin(angle), 0, math.cos(angle))) * reach

    def _set_beam(self, angle, pouch, loaded, hauled):
        self.arm.rotation_euler = (0, angle, 0)
        # The counterweight hangs plumb.
        self.weight.rotation_euler = (0, -angle, 0)
        tip = self._point(angle, self.LONG)
        self.pouch.location = pouch
        stretch(self.sling, tip, pouch)
        self.stone.hide_render = not loaded
        stretch(self.rope, Vector(self.DRUM) + Vector((0, 0, 0.06)), tip)
        self.rope.hide_render = not hauled

    def _cocked_pouch(self):
        tip = self._point(self.COCKED, self.LONG)
        return Vector((tip.x + self.SLING, 0, 0.42))

    def pose(self, anim, t):
        if anim == "walk":
            self._roll(t)
            self._set_beam(self.COCKED, self._cocked_pouch(), True, True)
            self._stir(t, 0.4)
            return
        self._still()
        if anim != "attack":
            self._set_beam(self.COCKED, self._cocked_pouch(), True, True)
            self._stir(t)
            return
        # One shot: the weight drops and the beam swings up, the sling
        # whipping over to let the stone go; the beam rocks and settles
        # upright, and is wound back down with a new stone in the sling.
        angle = _keyframes(
            [
                (0.0, math.radians(-30)),
                (0.12, self.RELEASE),
                (0.25, math.radians(14)),
                (0.36, math.radians(-4)),
                (0.85, self.COCKED),
            ],
            t,
        )
        tip = self._point(angle, self.LONG)
        if t < 0.06:
            # Trailing behind the beam as it swings up, still full.
            pouch = tip + Vector((math.sin(angle - 2.2), 0, math.cos(angle - 2.2))) * self.SLING
        elif t < 0.2:
            # Whipped over the top, empty.
            pouch = tip + Vector((math.sin(angle + 0.5), 0, math.cos(angle + 0.5))) * self.SLING
        elif t < 0.8:
            # Hanging from the beam.
            pouch = tip + Vector((0, 0, -self.SLING))
        else:
            pouch = self._cocked_pouch()
        pouch.z = max(pouch.z, 0.06)
        self._set_beam(angle, pouch, t < 0.06 or t > 0.8, t > 0.38)
        jolt = math.exp(-((t - 0.1) / 0.07) ** 2)
        self.body.rotation_euler = (0, 0.02 * jolt, 0)
        self._stir(t, 0.35)
