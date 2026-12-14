"""Medieval locomotion experiment. CMU 09_01, samples 41..128 (zero based).

The data used in this project was obtained from mocap.cs.cmu.edu.
The database was created with funding from NSF EIA-0196217.

Each row is a joint channel in degrees sampled at sixteenths of a stride.
After ASF forward kinematics, use (Z, X, Y) as (forward, left, up).
Segment pitch = atan2(forward, -up), spread = asin(left / length).
The chest runs from hip midpoint to shoulder midpoint. Twist is the
heading perpendicular to the line between the two shoulders.
"""

import math

from mathutils import Matrix

from miniature_citizen import CitizenAsian, _cycle, _smooth


YAW = (-12.7, -9.5, -7.5, -0.9, 2.7, 5.3, 6.8, 6.4, 5.2, 3.9, 1.6, -4.3, -8.4, -10.2, -11.1, -11.1)
LEAN = (4.1, 5.0, 6.1, 5.4, 4.4, 2.4, 2.5, 2.7, 1.9, 2.7, 4.3, 4.4, 3.7, 3.1, 2.2, 1.6)
ROLL = (2.2, 1.3, 0.8, -0.1, 0.1, -0.2, -1.3, -2.1, -2.5, -2.3, -2.4, -1.1, -1.3, -1.0, -0.1, 0.7)
THIGH = (22.5, 22.1, 11.7, -3.2, -17.0, -34.8, -31.6, -23.8, -13.4, -0.4, 19.7, 32.6, 37.5, 38.2, 33.6, 28.4)
KNEE = (24.2, 39.8, 41.7, 33.9, 22.5, 0.0, 19.5, 46.3, 71.3, 92.5, 104.7, 98.1, 81.9, 60.0, 31.9, 18.6)
PITCH = (-17.4, -22.0, -27.2, -38.4, -58.8, -84.0, -98.3, -116.5, -128.6, -134.7, -124.4, -97.3, -69.7, -44.7, -23.1, -14.1)

# Upper arm and forearm pitches, then their lateral angles.
RIGHT = (
    (-38.7, -29.7, -16.9, -10.1, -8.0, -8.2, -9.9, -14.3, -17.7, -23.1, -31.1, -36.7, -41.1, -45.2, -47.6, -45.6),
    (43.3, 57.7, 74.5, 88.3, 94.2, 95.2, 91.4, 80.2, 68.8, 59.2, 50.4, 47.3, 44.8, 42.6, 41.2, 45.6),
    (-0.4, -3.5, -7.0, -9.2, -11.0, -13.5, -15.6, -16.2, -16.1, -13.4, -9.9, -7.5, -5.3, -2.3, 0.4, 0.5),
    (-12.9, -8.2, -0.8, 8.0, 14.7, 20.8, 25.4, 23.9, 18.1, 9.1, 0.6, -3.4, -6.2, -8.9, -10.3, -9.4),
)

# Upper arm and forearm pitches, then their lateral angles.
LEFT = (
    (-16.6, -24.9, -35.0, -40.3, -43.8, -46.3, -45.8, -39.9, -31.7, -19.7, -4.6, 2.6, 5.6, 7.1, 4.9, -2.1),
    (84.7, 70.9, 59.1, 56.6, 56.7, 57.0, 60.6, 66.5, 75.7, 89.5, 105.2, 118.3, 126.4, 132.8, 132.7, 120.8),
    (16.7, 15.3, 12.4, 9.9, 6.6, 2.8, -0.2, -0.9, 0.7, 2.9, 4.7, 4.5, 4.8, 6.3, 8.4, 10.4),
    (-32.1, -24.6, -16.2, -11.9, -7.1, -2.6, 0.0, -0.7, -4.5, -10.4, -17.0, -20.9, -24.4, -28.9, -32.9, -34.1),
)


class Runner(CitizenAsian):
    """The control's exact geometry, with projected motion on its short stride."""

    def _trunk(self, t):
        return tuple(math.radians(_cycle(t, c)) for c in (ROLL, LEAN, YAW))

    def _run_arm(self, i, q, side, body):
        t = q - i * .5
        upper, lower, elbow, wrist = (_cycle(t, c) for c in (RIGHT, LEFT)[i])

        def bone(pitch, spread):
            return (Matrix.Rotation(-math.radians(pitch), 3, 'Y')
                    @ Matrix.Rotation(math.radians(spread), 3, 'X'))

        # Move the elbows clear of the wider sleeves. Keep the two hands
        # independent, including the higher left hand in this performance.
        arm = bone(upper, elbow + side * 5)
        forearm = bone(lower, wrist)
        self.arms[i].rotation_euler = (body.transposed() @ arm).to_euler()
        self.elbows[i].rotation_euler = (arm.transposed() @ forearm).to_euler()
        self.wrists[i].rotation_euler = (.12 * side, .06, -.16 * side)

    def _leg_angles(self, q):
        base = super()._leg_angles(q)
        if q <= self.STANCE:
            return base
        # The source foot rolls off later. Map its recovery to the available
        # flight window, blending into the IK solution at both contacts.
        u = (q - self.STANCE) / (1 - self.STANCE)
        t = .31 + .69 * u
        swing = (-_cycle(t, THIGH), _cycle(t, KNEE), _cycle(t, PITCH) + 24)
        weight = .86 * _smooth(min(u / .26, (1 - u) / .22, 1))
        return tuple(a + weight * (math.radians(b) - a) for a, b in zip(base, swing))
