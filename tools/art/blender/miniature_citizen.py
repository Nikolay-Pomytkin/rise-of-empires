"""The medieval Asian citizen: one sculpted actor and a run authored for it.

Isolated subclass of `models.Citizen`. Culture, tools, boat and the work
poses stay on the shared skeleton (`KNEE`, `SHIN`, `ELBOW`, `FOREARM`), so
saw, hammer, chop, mine, sow, reap and row still reach. Only this look is
rebuilt: the wrapped jacket, the head under the straw hat, and the walk.

The walk is one two-foot stride of `STRIDE_TILES` simulation tiles. The
model is drawn at 0.85, so the feet cover `STRIDE_TILES / 0.85` model units
per cycle. Nominal timing stays 2 tiles/s: 16 poses at `WALK_FPS`. The
client plays the clip by distance, so a faster pace (3.5 tiles/s) shortens
the same poses instead of inventing a quicker step.

A stride that long cannot keep a 0.66-unit leg planted for half the cycle
without locking the knee. Contact is held only while the ankle stays inside
a soft knee, the sole rolls heel to toe at ground speed, and the rest of
the stride is flight with the knee leading the heel.
"""

import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from mathutils import Matrix, Vector

import citizen_sculpt as sculpt

from models import Citizen, _lerp, _smooth

# Sole points in the ankle frame, on the ground plane (z = 0). Positive x is
# forward. The pivot is the kinematic end of the shin, so a zero ankle angle
# leaves work poses planted the way `Citizen._leg_to` always has.
HEEL = (-0.050, 0.0)
BALL = (0.052, 0.0)
TOE = (0.098, 0.0)
SOLE = (HEEL, BALL, TOE, (-0.02, 0.0), (0.02, 0.0))


def _sole(rig, i):
    return rig.legs[i].matrix_basis @ rig.knees[i].matrix_basis @ rig.ankles[i].matrix_basis


def _right_hand(rig):
    return rig.body.matrix_basis @ rig.arms[0].matrix_basis @ rig.elbows[0].matrix_basis @ rig.wrists[0].matrix_basis


def _turn(joint, parent, axis, angle):
    """Rotate around an axis in the citizen's frame, about this joint."""
    basis = parent.to_3x3()
    turn = basis.transposed() @ Matrix.Rotation(angle, 3, axis) @ basis
    joint.rotation_euler = (turn @ joint.matrix_basis.to_3x3()).to_euler()


def take_knee(rig, t, work):
    """A reversible step down. Sample the dressed actor's two actual poses:
    both the stance at rest and the tool sockets vary between costumes."""
    rig.pose("idle", 0)
    if t <= 0:
        return
    joints = (rig.head, *rig.arms, *rig.elbows, *rig.wrists)
    start = [joint.rotation_euler.to_quaternion() for joint in joints]
    hip, lean = rig.legs[0].location.z, rig.body.rotation_euler.y
    front = _sole(rig, 1).translation.x
    toe = Vector((TOE[0], 0, 0))
    back = _sole(rig, 0) @ toe

    rig.pose(work, 0)
    if t >= 1:
        return
    if work == "mine":
        tool, spray = rig.jack, rig.jack_specks
    elif hasattr(rig, "circ_saw"):
        tool, spray = rig.circ_saw, rig.saw_dust
    else:
        tool, spray = rig.saw, rig.dust
    for speck, *_ in spray:
        speck.hide_render = True
    socket = _right_hand(rig).inverted() @ tool.matrix_basis
    rear_foot, front_foot = _sole(rig, 0), _sole(rig, 1)

    # Turn at the hips, keeping the leg roots attached. Carry the tool in
    # the right hand as the free hand reaches for the plank or drill steel.
    down = _smooth(t)
    hip = _lerp(hip, rig.legs[0].location.z, down)
    rig._sit(hip, _lerp(lean, rig.body.rotation_euler.y, down))
    for joint, initial in zip(joints, start):
        joint.rotation_euler = initial.slerp(joint.rotation_euler.to_quaternion(), down).to_euler()
    body = rig.body.matrix_basis
    if work == "mine":
        # Reach over the raised knee before closing on the drill steel.
        _turn(rig.elbows[1], body @ rig.arms[1].matrix_basis, "Y", -.265 * math.sin(math.pi * t) ** 2)
    elif not hasattr(rig, "circ_saw"):
        # Swing the long blade outside the plank, lift it clear, then
        # lower the teeth into the kerf. The circular saw has a short shoe.
        lift = .46 * _smooth(t / .5) * _smooth((1 - t) / .33)
        out = .18 * _smooth(t / .3) * _smooth((.6 - t) / .3)
        _turn(rig.elbows[0], body @ rig.arms[0].matrix_basis, "Y", -lift)
        _turn(rig.arms[0], body, "X", -out)
    carried = _right_hand(rig) @ socket
    tool.location = carried.translation
    tool.rotation_euler = carried.to_euler()

    # The left foot steps forward first. Keep the right toe planted
    # through the weight transfer, then sweep it back under the bent knee.
    def step(i, x, z, pitch):
        thigh, knee = rig._leg_to(x, z - hip)
        rig.legs[i].rotation_euler.y = thigh
        rig.knees[i].rotation_euler.y = knee
        rig.ankles[i].rotation_euler.y = pitch - thigh - knee

    land = .38
    left = _smooth(t / land)
    right = _smooth((t - land) / (1 - land))
    step(1, _lerp(front, front_foot.translation.x, left), .096 * left * (1 - left), front_foot.to_euler().y * down)
    pitch = rear_foot.to_euler().y * _smooth((t - .17) / .83)
    ankle = back.lerp(rear_foot @ toe, right) - Matrix.Rotation(pitch, 3, "Y") @ toe
    step(0, ankle.x, ankle.z + .092 * right * (1 - right), pitch)
    if hasattr(rig, "skirt"):
        rig._drape(0, 0)
    sculpt.deform(rig)


def _hermite(a, b, da, db, u):
    """Cubic segment with endpoint velocities in units per segment."""
    return _lerp(a, b, _smooth(u)) + u * (1 - u) * ((1 - u) * da - u * db)


def _cycle(phase, keys):
    """Uniform periodic cubic spline, including across the loop seam."""
    x = phase % 1.0 * len(keys)
    k = int(x)
    a, b = keys[k], keys[(k + 1) % len(keys)]
    return _hermite(a, b, (b - keys[k - 1]) / 2, (keys[(k + 2) % len(keys)] - a) / 2, x - k)


def _ry(pitch, x, z):
    """Ankle-space point after a toe-up pitch. Positive pitch lifts the toe.

    The ankle's Y rotation is `-pitch`, matching Blender's right-handed Y.
    """
    a = -pitch
    c, s = math.cos(a), math.sin(a)
    return c * x + s * z, -s * x + c * z


class CitizenAsian(Citizen):
    """Plain medieval Asian citizen. Not the ancient, industrial or modern look."""

    # One complete two-foot stride, in simulation tiles. The bake divides by
    # the 0.85 draw scale when it moves the feet.
    STRIDE_TILES = 2.25
    MODEL_SCALE = 0.85
    WALK_FRAMES = 16
    HEADINGS = 16
    # Nominal 2 tiles/s. 16 / (2.25 / 2) = 128/9.
    WALK_FPS = WALK_FRAMES * 2.0 / STRIDE_TILES
    GROUND = STRIDE_TILES / MODEL_SCALE

    # Release before the leg reaches full extension on this stride.
    STANCE = 0.233
    LAND = 0.145  # heel's forward plant, model units
    LAT_AMP = 0.013
    HIP_Y = 0.064
    SHOULDER_Y = 0.145
    NECK = 1.15

    CULTURE = "asian"
    GROUNDED = False
    ROW_GRIP = True

    def __init__(self):
        self.bindings = []
        super().__init__(self.CULTURE)

    _torso = sculpt.torso
    _head = sculpt.head
    _legs = sculpt.legs
    _arms = sculpt.arms

    def _foot(self, ankle, materials):
        sculpt.foot(self, ankle, materials, HEEL[0], TOE[0])

    # Poses ----------------------------------------------------------------

    def _drape(self, twist, lift):
        for mesh, rest in self.skirt:
            for index, p in rest:
                weight = _smooth((0.78 - p.z) / 0.12)
                co = Matrix.Rotation(weight * twist, 3, 'Z') @ p
                # A rising knee picks up the front edge of the jacket.
                # Roll up the parted sides above each moving thigh.
                co.z += weight * (0.065 * abs(p.y) + max(p.x, 0) * (0.10 + lift * p.y))
                mesh.vertices[index].co = co
            mesh.update()

    def _reset_extras(self):
        for i, side in enumerate((-1, 1)):
            leg = self.legs[i]
            leg.location.x = 0.0
            leg.location.y = self.HIP_Y * side
            self.ankles[i].rotation_euler = (0.0, 0.0, 0.0)
            self.wrists[i].rotation_euler = (0.0, 0.0, 0.0)
        self.head.rotation_euler = (0.0, 0.0, 0.0)
        self.hat_pivot.rotation_euler = (0.0, 0.0, 0.0)

    def pose(self, anim, t):
        if anim == "kneel":
            return take_knee(self, t, "saw")
        self._reset_extras()
        super().pose(anim, t)
        if anim == "walk":
            self._run(t)
        else:
            self._drape(0, 0)
            if anim == "idle":
                self._breathe(t)
        sculpt.deform(self)

    def _stand(self, hip, lean, twist=0.0, feet=(-0.1, 0.12)):
        super()._stand(hip, lean, twist, feet)
        for leg, knee, ankle in zip(self.legs, self.knees, self.ankles):
            ankle.rotation_euler.y = -(leg.rotation_euler.y + knee.rotation_euler.y)

    def _breathe(self, t):
        """Both feet down. The chest rises a few millimetres; the legs do not bob."""
        breath = 0.0045 * math.sin(2.0 * math.pi * t)
        self._stand(0.640, 0.03, feet=(-0.052, 0.062))
        self.body.location.z += breath
        sway = 0.025 * math.sin(2.0 * math.pi * t)
        for i, side in enumerate((-1, 1)):
            self.arms[i].rotation_euler = (0.113 * side, 0.11 + sway * side, 0.0)
            self.elbows[i].rotation_euler = (0.0, -0.31, 0.0)
            self.wrists[i].rotation_euler = (0.0, -0.12, 0.04 * side)
        self.head.rotation_euler = (0.0, -0.02, 0.0)
        self.hat_pivot.rotation_euler = (0.0, 0.012 * math.sin(2.0 * math.pi * t), 0.0)

    def _contact_local(self, q):
        u = q / self.STANCE
        if u < 0.18:
            return HEEL
        if u < 0.58:
            return BALL
        return TOE

    def _foot_pitch(self, u):
        """Toe-up angle across the stance. `u` is 0 at heel strike and 1 at toe-off."""
        if u < 0.18:
            return _lerp(0.09, 0.0, _smooth(u / 0.18))
        if u < 0.58:
            return 0.0
        return _hermite(0.0, -0.91, 0.0, -0.90, (u - 0.58) / 0.42)

    def _pivot_on(self, contact_x, pitch, point):
        ox, oz = _ry(pitch, point[0], point[1])
        return contact_x - ox, -oz

    def _stance_ankle(self, s):
        """World x, world z and toe-up pitch while this foot is down.

        The live contact (heel, then ball, then toe) travels at `-GROUND`.
        Switching contact keeps that point where the foot already put it.
        """
        stance = self.STANCE
        u = s / stance
        pitch = self._foot_pitch(u)
        g = self.GROUND
        flat_at = 0.18 * stance
        toe_at = 0.58 * stance
        if s <= flat_at:
            ax, az = self._pivot_on(self.LAND - g * s, pitch, HEEL)
            return ax, az, pitch
        pitch_f = self._foot_pitch(0.18)
        heel_x = self.LAND - g * flat_at
        ax_f, _ = self._pivot_on(heel_x, pitch_f, HEEL)
        ball_x = ax_f + _ry(pitch_f, BALL[0], BALL[1])[0]
        if s <= toe_at:
            ax, az = self._pivot_on(ball_x - g * (s - flat_at), pitch, BALL)
            return ax, az, pitch
        pitch_t = self._foot_pitch(0.58)
        ball_x = ball_x - g * (toe_at - flat_at)
        ax_t, _ = self._pivot_on(ball_x, pitch_t, BALL)
        toe_x = ax_t + _ry(pitch_t, TOE[0], TOE[1])[0]
        ax, az = self._pivot_on(toe_x - g * (s - toe_at), pitch, TOE)
        return ax, az, pitch

    def _hip_height(self, t):
        # The body falls into contact and bottoms out *after* the foot
        # arrives. Rise through push-off, then coast over the flight apex.
        return _cycle(t * 2, (0.612, 0.582, 0.568, 0.574, 0.592, 0.621, 0.638, 0.634))

    def _hip_drop(self, q):
        # The unsupported hip dips a little as the planted leg takes weight.
        return 0.005 * math.cos(math.tau * (q - 0.11))

    def _hip_x(self, q):
        return 0.014 * math.cos(math.tau * (q + 0.15))

    def _ankle_offset(self, q):
        # Inward from the hip to a narrow track. Hold the planted foot
        # still even as the pelvis moves over it, then open in recovery.
        swing = max(0.0, (q - self.STANCE) / (1 - self.STANCE))
        track = 0.031 + 0.049 * math.sin(math.pi * swing) ** 2
        sway = self.LAT_AMP * math.cos(math.tau * (q - 0.11))
        return track - (self.HIP_Y + sway)

    def _stance_angles(self, q):
        ax, az, pitch = self._stance_ankle(q)
        rise = self._hip_height(q) + self._hip_drop(q) - az
        thigh, knee = self._leg_to(ax - self._hip_x(q), -math.hypot(rise, self._ankle_offset(q)))
        return thigh, knee, pitch

    def _leg_angles(self, q):
        if q <= self.STANCE:
            return self._stance_angles(q)
        # From toe-off to the next strike. The thigh starts to return
        # while the shin still folds, then the heel passes UNDER the hip.
        # First and last samples come from the planted leg's IK.
        start, end = self._stance_angles(self.STANCE), self._stance_angles(0.0)
        swing = (
            # thigh forward, knee flexion, toe up (degrees)
            (-28,  38, -68), (-21,  59, -84), (-11,  79, -95),
            (  1,  96, -99), ( 16, 109, -93), ( 31, 111, -77),
            ( 41, 100, -55), ( 45,  81, -32), ( 43,  59, -14),
            ( 38,  38,   0), ( 34,  24,   7),
        )
        keys = [start]
        keys.extend((math.radians(-a), math.radians(b), math.radians(c)) for a, b, c in swing)
        keys.append(end)
        u = (q - self.STANCE) / (1.0 - self.STANCE) * (len(keys) - 1)
        k = int(u)
        # Continue the stance velocity at both ends, so neither toe-off
        # nor landing introduces a freeze or a hard change of direction.
        h = 0.001
        step = (1 - self.STANCE) / (len(keys) - 1)
        before = self._stance_angles(self.STANCE - h)
        after = self._stance_angles(h)

        def angle(i):
            a, b = keys[k][i], keys[k + 1][i]
            da = (a - before[i]) * step / h if k == 0 else (b - keys[k - 1][i]) / 2
            db = (after[i] - b) * step / h if k + 2 == len(keys) else (keys[k + 2][i] - a) / 2
            return _hermite(a, b, da, db, u - k)

        return tuple(angle(i) for i in range(3))

    def _run_arm(self, i, q, side, body):
        # World-space paths, informed by a side and front study of CMU
        # run 09_01. The elbow swings out as the hand comes in. The
        # forearm reaches its high point before the opposite leg lands.
        upper = _cycle(q, (-41, -19, -1, 2, -9, -27, -43, -49))
        lower = _cycle(q, (47, 80, 102, 106, 83, 58, 44, 40))
        elbow_out = _cycle(q, (4, 9, 13, 16, 15, 10, 6, 4))
        wrist_out = _cycle(q, (9, 1, -20, -33, -25, -4, 6, 9))

        def segment(forward, outward):
            # Local X sets the lateral angle independently of forward swing.
            return (Matrix.Rotation(-math.radians(forward), 3, 'Y')
                    @ Matrix.Rotation(math.radians(side * outward), 3, 'X'))

        humerus = segment(upper, elbow_out)
        forearm = segment(lower, wrist_out)
        self.arms[i].rotation_euler = (body.transposed() @ humerus).to_euler()
        self.elbows[i].rotation_euler = (humerus.transposed() @ forearm).to_euler()
        self.wrists[i].rotation_euler = (0.14 * side, 0.09, -0.25 * side)

    def _trunk(self, t):
        lean = _cycle(t * 2, (0.125, 0.150, 0.116, 0.093))
        yaw = -0.155 * math.cos(math.tau * (t + 0.055))
        roll = 0.034 * math.cos(math.tau * (t - 0.025))
        return roll, lean, yaw

    def _run(self, t):
        t %= 1.0
        hip = self._hip_height(t)
        roll, lean, yaw = self._trunk(t)
        self.body.rotation_euler = (roll, lean, yaw)
        body = self.body.rotation_euler.to_matrix()
        lat = -self.LAT_AMP * math.cos(math.tau * (t - 0.11))
        self.body.location = Vector((0, lat, hip)) - body @ Vector((0, 0, self.HIP_Z))
        for i, side in enumerate((-1, 1)):
            q = (t + i * 0.5) % 1.0
            self.legs[i].location = (self._hip_x(q), self.HIP_Y * side + lat, hip + self._hip_drop(q))
            thigh, knee, pitch = self._leg_angles(q)
            # Tilt the entire leg plane toward the support foot, then
            # counter-rotate the shoe so its sole is level across the road.
            reach = self.KNEE * math.cos(thigh) + self.SHIN * math.cos(thigh + knee)
            tilt = math.asin(side * self._ankle_offset(q) / reach)
            plane = Matrix.Rotation(tilt, 3, 'X')
            self.legs[i].rotation_euler = (plane @ Matrix.Rotation(thigh, 3, 'Y')).to_euler()
            self.knees[i].rotation_euler = (0, knee, 0)
            shin = plane @ Matrix.Rotation(thigh + knee, 3, 'Y')
            self.ankles[i].rotation_euler = (shin.transposed() @ Matrix.Rotation(-pitch, 3, 'Y')).to_euler()
            self._run_arm(i, q, side, body)
        twist = math.atan2(self._hip_x(t), self.HIP_Y) - yaw
        self._drape(twist, -0.86 * math.cos(math.tau * (t + 0.20)))
        self.head.rotation_euler = (-roll * 0.88, -lean * 0.72, -yaw * 0.86)
        self.hat_pivot.rotation_euler = (0, 0.016 * math.sin(2 * math.tau * t - 0.9), 0)

    def verify_surfaces(self):
        """A previous pose must never carry into the next baked image."""
        import bpy

        meshes = [entry[0] for entry in self.bindings + self.skirt]
        objects = [obj for obj in self.root.children_recursive if obj.data in meshes]

        def vertices(action):
            self.pose(action, .375)
            bpy.context.view_layer.update()
            return [obj.matrix_world @ vertex.co for obj in objects for vertex in obj.data.vertices]

        for action in ("idle", "chop", "mine", "sow", "reap", "saw", "hammer", "row"):
            rest = vertices(action)
            self.pose("walk", .28)
            repeated = vertices(action)
            if any(not (a - b).length < 1e-5 for a, b in zip(rest, repeated)):
                raise ValueError(f"Deformed mesh changed after switching from walk to {action}")
        print(f"Checked {len(objects)} deforming surfaces across eight pose transitions")

    def verify_contact(self):
        """Check the posed skeleton between keyframes as well as on the sheet.

        A planted heel, ball or toe should stay in the same place on the
        road as the body advances. At each pivot change, measure the new
        point separately. The hips can sway without moving that foot.
        """
        import bpy

        samples = self.WALK_FRAMES * 20
        points = {}
        minimum_z = math.inf
        minimum_knee = math.inf
        airborne = 0
        for sample in range(samples):
            t = sample / samples
            self.pose("walk", t)
            bpy.context.view_layer.update()
            planted = False
            for foot in (0, 1):
                q = (t + foot * 0.5) % 1.0
                matrix = self.ankles[foot].matrix_world
                for x, z in SOLE:
                    minimum_z = min(minimum_z, (matrix @ Vector((x, 0, z))).z)
                # Interpolation can overextend the knee just after toe-off,
                # even when every baked pose and planted sample is valid.
                minimum_knee = min(minimum_knee, self.knees[foot].rotation_euler.y)
                if q > self.STANCE:
                    continue
                planted = True
                pivot = self._contact_local(q)
                contact = matrix @ Vector((pivot[0], 0, pivot[1]))
                if abs(contact.z) > .0001:
                    raise ValueError(f"Raised support foot at phase {t}")
                contact.x += q * self.GROUND
                points.setdefault((foot, pivot), []).append(contact)
            if self.GROUNDED and not planted:
                raise ValueError(f"Unsupported step at phase {t}")
            if sample % 20 == 0 and not planted:
                airborne += 1

        if len(points) != 6:
            raise ValueError("Each foot must contact heel, ball and toe")
        drift = [max(max(v[i] for v in group) - min(v[i] for v in group)
                     for group in points.values()) * self.MODEL_SCALE for i in range(3)]
        print(f"{samples} poses, {airborne}/{self.WALK_FRAMES} airborne frames, "
              f"minimum knee bend {minimum_knee:.4f} radians, lowest sole {minimum_z:.6f}")
        print("Contact drift in grid tiles (travel, lateral, vertical)", drift)
        invalid_flight = not self.GROUNDED and not 0 < airborne < self.WALK_FRAMES
        if minimum_z < -0.0001 or minimum_knee < 0.2 or invalid_flight:
            raise ValueError("Check ground contact, knee extension and flight")
        if max(drift) > 0.001:
            raise ValueError("The planted foot slides or lifts")


def _hide(root, hidden):
    root.hide_render = hidden
    for obj in root.children_recursive:
        obj.hide_render = hidden


def preview(out):
    """Side, front and rear walks, plus the old jog over the same clock."""
    import kit
    import models
    import render_all as pipeline

    os.makedirs(out, exist_ok=True)
    scene = kit.reset_scene()
    rig = CitizenAsian()
    rig.root.scale = (pipeline.CITIZEN_SCALE,) * 3
    old = models.Citizen("asian")
    old.root.scale = (pipeline.CITIZEN_SCALE,) * 3
    _hide(old.root, True)
    kit.frame_bounds(scene, *pipeline.CITIZEN_BOUNDS, pipeline.SUPERSAMPLE, pipeline.DENSITY)
    scene.eevee.taa_render_samples = 8
    # 16-heading indices: rear, side and front relative to the game camera.
    for name, direction in (("rear", 2), ("side", 6), ("front", 10)):
        rig.face(direction * 8 / 16)
        for frame in range(CitizenAsian.WALK_FRAMES):
            rig.pose("walk", frame / CitizenAsian.WALK_FRAMES)
            path = os.path.join(out, f"walk_{name}_{frame:02d}.png")
            kit.render_to(path)
            print(f"[preview] {path}", flush=True)
    rig.face(10 * 8 / 16)
    rig.pose("idle", 0.25)
    kit.render_to(os.path.join(out, "idle_front.png"))
    rig.pose("saw", 0.35)
    kit.render_to(os.path.join(out, "saw_front.png"))
    _hide(rig.root, True)
    _hide(old.root, False)
    old.face(6 * 8 / 16)
    for frame in range(CitizenAsian.WALK_FRAMES):
        clock = (frame / CitizenAsian.WALK_FRAMES) * (CitizenAsian.STRIDE_TILES / 3.5)
        phase = (clock * (3.5 / 2.0) * (12.0 / 8.0)) % 1.0
        old.pose("walk", phase)
        path = os.path.join(out, f"before_side_{frame:02d}.png")
        kit.render_to(path)
        print(f"[preview] {path}", flush=True)


def _argv():
    if "--" in sys.argv:
        return sys.argv[sys.argv.index("--") + 1 :]
    return []


if __name__ == "__main__":
    cmd = _argv()
    if cmd and cmd[0] == "preview":
        preview(cmd[1] if len(cmd) > 1 else os.path.join("target", "miniatures", "people", "preview"))
    else:
        actor = CitizenAsian()
        actor.verify_contact()
        actor.verify_surfaces()
