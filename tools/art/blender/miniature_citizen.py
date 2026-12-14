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

from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere
from models import Citizen, _lerp, _smooth

# Sole points in the ankle frame, on the ground plane (z = 0). Positive x is
# forward. The pivot is the kinematic end of the shin, so a zero ankle angle
# leaves work poses planted the way `Citizen._leg_to` always has.
HEEL = (-0.050, 0.0)
BALL = (0.052, 0.0)
TOE = (0.098, 0.0)
SOLE = (HEEL, BALL, TOE, (-0.02, 0.0), (0.02, 0.0))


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

    def __init__(self):
        super().__init__("asian")

    # Body -----------------------------------------------------------------

    def _section(self, rx, ry, z, x0=0.0, front=0.0, n=8):
        """An ellipse. `front` drops the +X side (the chest) to open a neckline."""
        ring = []
        for i in range(n):
            a = 2.0 * math.pi * i / n
            c, s = math.cos(a), math.sin(a)
            ring.append((x0 + rx * c, ry * s, z + front * max(c, 0.0)))
        return ring

    def _loft(self, name, parent, sections, mat):
        mb = MeshBuilder(name)
        mb.loft([self._section(*s) for s in sections], mat, smooth=True)
        return mb.finish(parent=parent)

    def _torso(self, m):
        b, team, trim = self.body, m["team"], self.trim
        # Wrapped hip-length jacket: narrow back at the waist, wider shoulders,
        # open neck. The +X shift at the waist pulls the back in.
        jacket = self._loft(
            "jacket",
            b,
            (
                (0.126, 0.164, 0.640, 0.006, 0.015),
                (0.123, 0.158, 0.691, 0.006, 0.0),
                (0.090, 0.105, 0.80, 0.020, 0.0),  # waist
                (0.098, 0.119, 0.92, 0.010, 0.0),
                (0.105, 0.132, 1.02, 0.006, 0.0),  # armpit, so the sleeve can clear
                (0.088, 0.163, 1.08, 0.0, -0.01),  # shoulders
                (0.049, 0.057, 1.135, 0.008, -0.016),  # neckline dips in front
            ),
            team,
        )
        # Overlap and lapel: a cloth band from the wearer's left shoulder
        # across the chest, with a dark edge so the wrap reads at game size.
        self._band(
            "lapel",
            b,
            ((0.04, 0.060, 1.11), (0.098, 0.023, 1.035), (0.106, -0.017, 0.953), (0.092, -0.062, 0.808)),
            0.031,
            m["sack"],
        )
        self._band(
            "lapel_edge",
            b,
            ((0.044, 0.046, 1.11), (0.103, 0.006, 1.035), (0.103, -0.034, 0.953), (0.083, -0.079, 0.808)),
            0.016,
            trim,
        )
        # Waist tie, flat, with one short end. No flask.
        self._loft(
            "tie",
            b,
            (
                (0.101, 0.116, 0.766, 0.016, 0.0),
                (0.098, 0.113, 0.810, 0.016, 0.0),
            ),
            trim,
        )
        box((0.028, 0.04, 0.036), (0.09, 0.09, 0.79), trim, parent=b)
        box((0.012, 0.016, 0.055), (0.09, 0.11, 0.75), trim, rot=(0.25, 0, 0), parent=b)
        # Rounded shoulder caps bridge the sleeve pivot at every arm angle.
        for side in (-1, 1):
            sphere(0.067, (0, 0.131 * side, 1.066), team, scale=(1.03, 0.92, 0.92), parent=b)
        ring(0.052, 0.012, (0.006, 0, 1.119), trim, parent=b)
        # Narrow contrasting hem and a knotted sash with two loose ends.
        hem = self._loft("jacket hem", b, (
            (0.130, 0.166, 0.634, 0.006, 0.015),
            (0.129, 0.165, 0.656, 0.006, 0.015),
        ), trim)
        # The lower jacket follows the pelvis while the lapels follow
        # the shoulders. Keep rest coordinates so posing is order independent.
        self.skirt = [(obj.data, [(v.index, v.co.copy()) for v in obj.data.vertices if v.co.z < 0.78])
                      for obj in (jacket, hem)]
        for side in (-1, 1):
            box((0.016, 0.026, 0.120), (0.105, 0.070+side*0.018, 0.728), trim,
                rot=(0.18*side, -0.24, 0), parent=b)

    def _band(self, name, parent, path, width, mat):
        mb = MeshBuilder(name)
        rings = []
        pts = [Vector(p) for p in path]
        for i, p in enumerate(pts):
            d = pts[min(i + 1, len(pts) - 1)] - pts[max(i - 1, 0)]
            if d.length < 1e-6:
                d = Vector((0, 0, -1))
            d.normalize()
            side = d.cross(Vector((1.0, 0.0, 0.0)))
            if side.length < 1e-4:
                side = d.cross(Vector((0.0, 1.0, 0.0)))
            side.normalize()
            n = side.cross(d).normalized()
            hw, ht = width * 0.5, max(width * 0.12, 0.006)
            rings.append((p - side * hw, p + side * hw, p + side * hw + n * ht, p - side * hw + n * ht))
        mb.loft(rings, mat, smooth=True)
        return mb.finish(parent=parent)

    def _head(self, m):
        """Cranium, jaw, brow, nose and ear under the hat. Pivot is the neck."""
        skin = m["skin"]
        hair = self.hair
        face = paint("cit_face_warm", (0.90, 0.67, 0.51), (0.74, 0.50, 0.38), scale=3.5, roughness=0.55)
        eye = paint("cit_eye", (0.10, 0.08, 0.07), (0.04, 0.03, 0.03), roughness=0.35)
        white = paint("cit_sclera", (0.84, 0.80, 0.74), (0.70, 0.66, 0.60), scale=2, roughness=0.5)
        lip = paint("cit_lip", (0.62, 0.36, 0.32), (0.48, 0.26, 0.24), scale=3, roughness=0.55)
        self.head = empty("head", (0.0, 0.0, self.NECK), parent=self.body)
        self.hat_pivot = empty("hat", parent=self.head)
        h = self.head
        z = self._head_z

        cylinder(0.046, 0.115, (0.005, 0, z(1.153)), skin, verts=14, radius_top=0.04, parent=h)
        # One contour from chin through cheeks and temples to crown. The
        # eyes and mouth follow this surface when the head counter-rotates.
        self._loft("face", h, (
            (0.032, 0.034, z(1.159), 0.038),
            (0.056, 0.056, z(1.188), 0.021),
            (0.078, 0.070, z(1.233), 0.003),
            (0.083, 0.071, z(1.268), -0.003),
            (0.078, 0.069, z(1.305), -0.006),
            (0.050, 0.053, z(1.338), -0.016),
        ), face)
        sphere(0.016, (0.076, 0, z(1.243)), face, scale=(0.88, 0.68, 1.60), parent=h)
        sphere(0.012, (0.086, 0, z(1.230)), face, scale=(1.0, 1.05, 0.76), parent=h)
        sphere(0.014, (0.077, 0, z(1.201)), lip, scale=(0.38, 1.31, 0.28), parent=h)
        for side in (-1, 1):
            sphere(0.018, (-0.006, 0.070 * side, z(1.235)), face, scale=(0.7, 0.44, 1.21), parent=h)
            sphere(0.012, (0.068, 0.028 * side, z(1.255)), white, scale=(0.52, 1, 0.56), parent=h)
            sphere(0.007, (0.073, 0.027 * side, z(1.255)), eye, scale=(0.70, 0.86, 0.86), parent=h)
            brow = sphere(0.014, (0.068, 0.030 * side, z(1.272)), hair, scale=(0.44, 1.16, 0.29), parent=h)
            brow.rotation_euler = (0.1 * side, 0, -0.3 * side)
            sphere(0.024, (-0.007, 0.060 * side, z(1.271)), hair, scale=(1.12, 0.60, 1.42), parent=h)
        sphere(0.088, (-0.017, 0, z(1.302)), hair, scale=(1.0, 0.91, 0.76), parent=h)
        sphere(0.068, (-0.045, 0, z(1.246)), hair, scale=(0.75, 1.0, 1.08), parent=h)
        self._hat(m)

    def _head_z(self, z):
        return z - self.NECK

    def _hat(self, m):
        """Straw cone and a team band, brim above the brow so the face takes light."""
        hat = self.hat_pivot
        z = self._head_z
        straw = m["straw"]
        dark = paint("cit_straw_dark", (0.58, 0.44, 0.22), (0.40, 0.28, 0.12), scale=14)
        # Bottom of the cone sits just above the brow (brow ~1.30).
        cylinder(0.168, 0.10, (0.0, 0.0, z(1.405)), straw, verts=18, radius_top=0.012, parent=hat)
        ring(0.166, 0.0055, (0.0, 0.0, z(1.358)), dark, segments=22, parent=hat)
        # Bound ribs run up the cone. The ribbon sits on its surface.
        ribs = MeshBuilder("woven ribs")
        for i in range(12):
            a = math.tau * i / 12
            ribs.tube([(r * math.cos(a), r * math.sin(a), z(h))
                       for r, h in ((0.166, 1.358), (0.012, 1.457))], 0.0028, dark, sides=5)
        ribs.finish(parent=hat)
        cylinder(0.125, 0.014, (0, 0, z(1.394)), m["team"], verts=24, radius_top=0.103, parent=hat)
        sphere(0.017, (0, 0, z(1.456)), dark, scale=(1, 1, 0.6), parent=hat)

    def _limb(self, name, parent, samples, mat, n=8):
        """`samples` are (z, rx, ry) along the bone's -Z."""
        rings = []
        for z, rx, ry in samples:
            ring = []
            for i in range(n):
                a = 2.0 * math.pi * i / n
                ring.append((rx * math.cos(a), ry * math.sin(a), z))
            rings.append(ring)
        mb = MeshBuilder(name)
        mb.loft(rings, mat, smooth=True)
        return mb.finish(parent=parent)

    def _legs(self, m):
        self.legs, self.knees, self.ankles = [], [], []
        cloth = m["indigo"]
        for side in (-1, 1):
            hip = empty(f"hip{side}", (0.0, self.HIP_Y * side, self.HIP_Z), parent=self.root)
            knee = empty(f"knee{side}", (0.0, 0.0, -self.KNEE), parent=hip)
            ankle = empty(f"ankle{side}", (0.0, 0.0, -self.SHIN), parent=knee)
            # Thigh volume, overlapping the knee so the joint is not a bead.
            self._limb(
                "thigh",
                hip,
                ((0.008, 0.048, 0.054), (-0.10, 0.066, 0.069), (-0.22, 0.050, 0.054), (-0.33, 0.044, 0.046)),
                cloth,
            )
            self._limb(
                "shin",
                knee,
                ((0.018, 0.046, 0.048), (-0.04, 0.046, 0.046), (-0.14, 0.050, 0.046), (-0.26, 0.035, 0.034), (-0.32, 0.025, 0.026)),
                cloth,
            )
            sphere(0.049, (0, 0, 0), cloth, scale=(1, 0.98, 1.15), parent=knee)
            self._limb("leggings", knee, ((-0.15, 0.052, 0.048), (-0.25, 0.041, 0.039),
                                           (-0.326, 0.032, 0.033)), m["sack"])
            for h, r in ((-0.165, 0.050), (-0.295, 0.034)):
                ring(r, 0.006, (0, 0, h), self.trim, parent=knee)
            sphere(0.032, (0, 0, -0.323), self.trim, scale=(1.0, 1.02, 0.8), parent=knee)
            self._foot(ankle, m)
            self.legs.append(hip)
            self.knees.append(knee)
            self.ankles.append(ankle)

    def _foot(self, ankle, m):
        straw = m["straw"]
        # Heel and tip coincide with the roll pivots. A rounded cloth
        # upper bridges the ankle and toe, with the thin straw sole visible.
        box((TOE[0] - HEEL[0], 0.068, 0.014), (0.024, 0, 0.007), straw, parent=ankle)
        sphere(0.047, (0.022, 0, 0.032), self.trim, scale=(1.57, 0.77, 0.50), parent=ankle)
        sphere(0.036, (-0.007, 0, 0.042), self.trim, scale=(1.05, 0.92, 0.92), parent=ankle)

    def _arms(self, m):
        self.arms, self.elbows, self.wrists = [], [], []
        team, trim, skin = m["team"], self.trim, m["skin"]
        for side in (-1, 1):
            shoulder = empty(f"shoulder{side}", (0.0, self.SHOULDER_Y * side, self.SHOULDER_Z), parent=self.body)
            elbow = empty(f"elbow{side}", (0.0, 0.0, -self.ELBOW), parent=shoulder)
            wrist = empty(f"wrist{side}", (0.0, 0.0, -self.FOREARM), parent=elbow)
            # Sleeve, wide enough to read as cloth, ending in an overlapping cuff.
            self._limb(
                "sleeve",
                shoulder,
                ((0.022, 0.041, 0.044), (-0.022, 0.059, 0.055), (-0.12, 0.052, 0.051), (-0.26, 0.046, 0.045)),
                team,
            )
            self._limb(
                "cuff",
                elbow,
                ((0.022, 0.046, 0.045), (-0.025, 0.046, 0.044), (-0.07, 0.041, 0.040)),
                trim,
            )
            self._limb(
                "forearm",
                elbow,
                ((-0.04, 0.030, 0.028), (-0.14, 0.026, 0.024), (-0.24, 0.022, 0.022)),
                skin,
            )
            sphere(0.046, (0, 0, 0), trim, parent=elbow)
            self._hand(wrist, side, skin)
            self.arms.append(shoulder)
            self.elbows.append(elbow)
            self.wrists.append(wrist)

    def _hand(self, wrist, side, skin):
        sphere(0.027, (0, 0, -0.010), skin, scale=(0.90, 0.87, 1.35), parent=wrist)
        sphere(0.024, (0.010, 0, -0.030), skin, scale=(0.89, 0.96, 0.74), parent=wrist)
        sphere(0.013, (0.018, -0.013 * side, -0.014), skin, scale=(1, 1, 1.55), parent=wrist)

    # Poses ----------------------------------------------------------------

    def _drape(self, twist, lift):
        for mesh, rest in self.skirt:
            for index, p in rest:
                weight = _smooth((0.78 - p.z) / 0.12)
                co = Matrix.Rotation(weight * twist, 3, 'Z') @ p
                # A rising knee picks up the front edge of the jacket.
                if twist or lift:
                    co.z += weight * max(p.x, 0) * (0.09 + lift * p.y)
                mesh.vertices[index].co = co
            mesh.update()

    def _reset_extras(self):
        for i, side in enumerate((-1, 1)):
            leg = self.legs[i]
            leg.location.x = 0.0
            leg.location.y = self.HIP_Y * side
            self.ankles[i].rotation_euler = (0.0, 0.0, 0.0)
            self.wrists[i].rotation_euler = (0.0, 0.0, 0.0)
            self.wrists[i].scale = (1, 1, 1)
            self.elbows[i].scale = (1, 1, 1)
        self.head.rotation_euler = (0.0, 0.0, 0.0)
        self.hat_pivot.rotation_euler = (0.0, 0.0, 0.0)

    def pose(self, anim, t):
        self._reset_extras()
        super().pose(anim, t)
        if anim == "walk":
            self._run(t)
        else:
            self._drape(0, 0)
            if anim == "idle":
                self._breathe(t)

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
        # Foreshorten the exposed forearm and give the closed hand a
        # fuller profile. Work clips keep their exact tool grip and reach.
        self.elbows[i].scale = (1.12, 1.12, 0.915)
        self.wrists[i].scale = (1.2, 1.18, 1.34)
        self.wrists[i].rotation_euler = (0.14 * side, 0.09, -0.25 * side)

    def _run(self, t):
        t %= 1.0
        hip = self._hip_height(t)
        lean = _cycle(t * 2, (0.125, 0.150, 0.116, 0.093))
        yaw = -0.155 * math.cos(math.tau * (t + 0.055))
        roll = 0.034 * math.cos(math.tau * (t - 0.025))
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
                contact.x += q * self.GROUND
                points.setdefault((foot, pivot), []).append(contact)
            if sample % 20 == 0 and not planted:
                airborne += 1

        if len(points) != 6:
            raise ValueError("Each foot must contact heel, ball and toe")
        drift = [max(max(v[i] for v in group) - min(v[i] for v in group)
                     for group in points.values()) * self.MODEL_SCALE for i in range(3)]
        print(f"{samples} poses, {airborne}/{self.WALK_FRAMES} airborne frames, "
              f"minimum knee bend {minimum_knee:.4f} radians, lowest sole {minimum_z:.6f}")
        print("Contact drift in grid tiles (travel, lateral, vertical)", drift)
        if minimum_z < -0.0001 or minimum_knee < 0.2 or not 0 < airborne < self.WALK_FRAMES:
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
        CitizenAsian().verify_contact()
