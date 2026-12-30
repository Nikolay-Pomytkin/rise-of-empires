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

The catapult line's plain sheet is the Middle Ages' `Bombard`, a gun that
fires on the first frame of `attack` (README "Guns"); the `Catapult` here
is its Antiquity look (`ancient_engines.py`).
"""

import math

from mathutils import Vector

from kit import box, cylinder, empty, paint, ring, solid_emission, sphere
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


class Bombard(_Engine):
    """A great bombard of the Middle Ages: a short, fat gun of wrought-iron
    staves bound by close iron hoops, its narrow powder chamber at the back
    and its wide mouth for a stone ball at the front, strapped down into a
    heavy timber bed. The bed rides a low sled on four small plank wheels,
    with a baulk at its tail to take the recoil, a wedge under the muzzle to
    raise it, stone balls and a powder keg behind, a rammer and a linstock.
    Team colour is on the painted sides of the bed and the pennant.

    Like the field gun (industrial_engines.py, README "Guns"), `attack`
    fires on frame 0: a flash at the mouth and a burst of powder smoke; the
    whole bed jumps back and its front kicks up, then it settles back to
    its place by the last frame, which the game holds until the next shot.
    Its four plank wheels turn once per distance cycle.

    Materials are named `bomb_*` (`kit.paint` keeps one material per name);
    the flash and the smoke are the Industrial guns' (`industrial_engines`),
    imported when one is built, since that module builds on this one."""

    RADIUS = .12
    roll_distance = math.tau * RADIUS
    ELEV = math.radians(7)
    TRUNNION = (-0.05, 0.0, 0.36)  # where the bore's axis crosses the bed's middle
    MUZZLE = 0.62  # from there along the bore
    BLAST = 0.95

    def __init__(self):
        super().__init__("bombard")
        import industrial_engines as ie
        from running_gear import scuff

        self._ie = ie
        m, b = self.m, self.body
        m.update(
            {
                "bomb_iron": paint("bomb_wrought_iron", (0.19, 0.18, 0.18), (0.1, 0.095, 0.09), scale=7, roughness=0.55, metallic=0.45),
                "bomb_hoop": paint("bomb_hoop_iron", (0.26, 0.24, 0.23), (0.14, 0.12, 0.11), scale=9, roughness=0.5, metallic=0.5),
                "bomb_rust": paint("bomb_rust", (0.2, 0.13, 0.09), (0.11, 0.07, 0.05), scale=9, roughness=0.8),
                "bomb_bore": paint("bomb_bore", (0.03, 0.03, 0.03), (0.01, 0.01, 0.01), roughness=0.7),
                "bomb_oak": paint("bomb_oak", (0.42, 0.29, 0.17), (0.27, 0.18, 0.1), scale=10),
                "bomb_ball": paint("bomb_ball", (0.5, 0.48, 0.44), (0.34, 0.33, 0.3), scale=7),
                "bomb_ember": solid_emission("bomb_ember", (1.0, 0.45, 0.1)),
                "smoke": ie._haze("bomb_powder_smoke", (0.86, 0.85, 0.82), (0.55, 0.55, 0.55)),
                "flash": ie._glow("bomb_flash", (1.0, 0.42, 0.04), 2.2),
                "halo": ie._halo("bomb_flash_halo", (1.0, 0.36, 0.03), 1.3),
                "flash_core": ie._glow("bomb_flash_core", (1.0, 0.92, 0.7), 20.0),
            }
        )
        oak, iron, hoop = m["bomb_oak"], m["bomb_iron"], m["bomb_hoop"]

        # The sled: two runners on cross bearers, with low plank wheels.
        for y in (-0.27, 0.27):
            box((1.42, 0.1, 0.09), (-0.05, y, 0.16), m["timber"], parent=b)
        for x in (-0.62, -0.25, 0.15, 0.5):
            box((0.1, 0.64, 0.07), (x, 0, 0.17), m["timber"], parent=b)
        for x in (-0.48, 0.38):
            cylinder(0.026, 0.8, (x, 0, 0.12), iron, verts=8, rot=(math.pi / 2, 0, 0), parent=b)
            for y in (-0.36, 0.36):
                self.wheels.append(self._plank_wheel(m, b, (x, y, self.RADIUS), self.RADIUS, 0.07))
        self.road_marks = [
            scuff(w, math.copysign(.042, w.location.y), self.RADIUS, offset=w.location.x * 2.)
            for w in self.wheels
        ]

        # The bed: a deep trough of oak, its sides painted, iron-strapped.
        tilt = (0, -self.ELEV, 0)
        bed = empty("bed", self.TRUNNION, parent=b)
        bed.rotation_euler = tilt
        for y in (-0.17, 0.17):
            box((1.22, 0.09, 0.2), (-0.02, y, -0.08), oak, parent=bed)
            box((1.0, 0.012, 0.11), (-0.06, y * 1.3, -0.07), m["team"], parent=bed, bevel=False)
        box((1.22, 0.36, 0.07), (-0.02, 0, -0.16), oak, parent=bed)
        for x in (-0.55, -0.12, 0.3):
            box((0.05, 0.4, 0.24), (x, 0, -0.07), hoop, parent=bed)
        # The wedge under the front of the bed and the baulk behind it.
        box((0.26, 0.42, 0.06), (0.4, 0, 0.23), oak, rot=(0, -0.2, 0), parent=b)
        box((0.16, 0.56, 0.2), (-0.72, 0, 0.3), m["timber"], parent=b)
        for y in (-0.2, 0.2):
            stretch(rod(0.026, m["timber"], parent=b), (-0.66, y, 0.36), (-0.5, y, 0.26))

        # The gun: the chamber behind, the hooped flight in front.
        gun = self.gun = empty("gun", self.TRUNNION, parent=b)
        gun.rotation_euler = tilt
        along = (0, math.pi / 2, 0)
        cylinder(0.1, 0.36, (-0.42, 0, 0.0), iron, verts=16, rot=along, parent=gun)
        cylinder(0.104, 0.03, (-0.615, 0, 0), hoop, verts=16, rot=along, parent=gun)
        sphere(0.06, (-0.63, 0, 0), iron, scale=(0.6, 1, 1), parent=gun)
        cylinder(0.12, 0.06, (-0.22, 0, 0), hoop, verts=18, radius_top=0.16, rot=along, parent=gun)
        cylinder(0.16, 0.82, (0.2, 0, 0), iron, verts=24, radius_top=0.165, rot=along, parent=gun)
        # Staves: a dark, rusty seam down the flight between each pair.
        for k in range(12):
            a = 2 * math.pi * (k + 0.5) / 12
            box((0.82, 0.008, 0.008), (0.2, 0.163 * math.cos(a), 0.163 * math.sin(a)), m["bomb_rust"], rot=(a, 0, 0), parent=gun, bevel=False)
        for x in [-0.17 + 0.085 * k for k in range(9)]:
            ring(0.163 + 0.0006 * (x + 0.2) * 10, 0.013, (x, 0, 0), hoop, rot=along, segments=24, parent=gun)
        for x in (-0.54, -0.45, -0.36, -0.28):
            ring(0.103, 0.011, (x, 0, 0), hoop, rot=along, segments=18, parent=gun)
        ring(0.17, 0.024, (0.6, 0, 0), hoop, rot=along, segments=24, parent=gun)
        cylinder(0.132, 0.01, (self.MUZZLE + 0.0, 0, 0), m["bomb_bore"], verts=20, rot=along, parent=gun)
        # Lifting rings and the touch hole.
        for x in (-0.05, 0.42):
            ring(0.04, 0.009, (x, 0, 0.18), hoop, rot=(0, 0, 0), segments=10, parent=gun).rotation_euler = (math.pi / 2, 0, 0)
        cylinder(0.014, 0.02, (-0.5, 0, 0.1), m["bomb_bore"], verts=8, parent=gun)

        # Stores on the sled behind: stone balls, a powder keg, the rammer
        # and a linstock with its match smouldering.
        for k, (x, y) in enumerate(((-0.42, -0.2), (-0.56, 0.22), (-0.4, 0.24))):
            sphere(0.075, (x, y, 0.28), m["bomb_ball"], subdiv=2, parent=b)
        cylinder(0.06, 0.13, (-0.55, -0.2, 0.27), oak, verts=12, parent=b)
        for z in (0.23, 0.31):
            ring(0.061, 0.006, (-0.55, -0.2, z), hoop, segments=12, parent=b)
        stretch(rod(0.012, m["wood"], parent=b), (-0.6, -0.3, 0.22), (0.45, -0.31, 0.22))
        sphere(0.035, (0.45, -0.31, 0.22), m["sack"], scale=(1.6, 1, 1), parent=b)
        stretch(rod(0.01, m["wood"], parent=b), (-0.68, 0.3, 0.2), (-0.75, 0.3, 0.62))
        sphere(0.012, (-0.75, 0.3, 0.63), m["bomb_ember"], subdiv=1, parent=b)
        self.pennant = _pennant(m, b, (-0.72, -0.24, 0.4), 0.62)

        # The shot: a flash at the mouth and a cloud of powder smoke, which
        # stays where it was fired while the gun jumps back.
        axis = Vector((math.cos(self.ELEV), 0.0, math.sin(self.ELEV)))
        muzzle = Vector(self.TRUNNION) + axis * self.MUZZLE
        self.axis = axis
        self.flash = ie._flash(m, b, muzzle + axis * 0.01, axis, self.BLAST * 1.1)
        self.smoke = ie._ShotSmoke(self.root, m["smoke"], muzzle, axis, self.BLAST, count=16, seed=9)
        self.pose("idle", 0.0)

    @staticmethod
    def _plank_wheel(m, parent, at, r, width):
        """A small solid wheel of three planks, cleated across, in an iron
        tyre, turning about Y."""
        hub = empty("wheel", at, parent=parent)
        oak = m["bomb_oak"]
        cylinder(r - 0.01, width, (0, 0, 0), oak, verts=20, rot=(math.pi / 2, 0, 0), parent=hub)
        ring(r - 0.006, 0.012, (0, 0, 0), m["bomb_hoop"], rot=(math.pi / 2, 0, 0), segments=24, parent=hub)
        for side in (-1, 1):
            for x in (-0.04, 0.04):
                box((0.008, 0.006, 2 * r - 0.04), (x, side * width / 2, 0), m["timber"], parent=hub, bevel=False)
            box((2 * r - 0.06, 0.008, 0.03), (0, side * (width / 2 + 0.002), 0), m["timber"], parent=hub, bevel=False)
            cylinder(0.03, 0.02, (0, side * (width / 2 + 0.008), 0), m["bomb_hoop"], verts=10, rot=(math.pi / 2, 0, 0), parent=hub)
        return hub

    def pose(self, anim, t):
        ie = self._ie
        ie._show(self.flash, False)
        self.smoke.shot(None)
        if anim == "walk":
            self._still()
            for wheel in self.wheels:
                wheel.rotation_euler.y = math.tau * t
            self._stir(t, 0.4)
            return
        self._still()
        self._stir(t)
        if anim != "attack":
            return
        # Fired on the first frame: the bed jumps back and its front kicks
        # up, then it settles back to its place.
        back = _keyframes([(0., .14), (.125, 1.), (.24, .97), (.81, 0.)], t)
        kick = _keyframes([(0., .1), (.12, 1.), (.31, 0.), (.39, .12), (.52, 0.)], t)
        ie._tilt_about(self.body, -.046 * kick, (-.48, 0, self.RADIUS))
        self.body.location.x -= .14 * back
        for wheel in self.wheels:
            wheel.rotation_euler.y = -.14 * back / self.RADIUS - self.body.rotation_euler.y
        ie._show(self.flash, t < 0.06)
        self.smoke.shot(t, 0.0)
