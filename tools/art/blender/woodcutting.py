"""Two-handed axe strokes for the Ancient and Medieval citizens.

The client repeats the first 16 frames (shoulder chop), occasionally
substituting the other 24 (a shoulder chop and short clearing cut).
Either segment starts on precisely the same contact pose.
"""

import math
import random
from mathutils import Vector, Matrix, Euler
from kit import paint, cylinder, sphere, MeshBuilder


FRAMES = 40
FPS = 12.5


def _smooth(t):
    t = min(1, max(t, 0))
    return t * t * (3 - 2 * t)


# The eye is on local X. The bit leads in +Y, rotated down for a sloping cut.
EDGE = Vector((0.705, 0.137, 0))
LEFT = 0.065
# back hand at apex, yaw pitch roll, leading hand along the haft,
# hip height, forward lean, chest rotation. Radians.
DRAW = {
    "high": ((0.138, -0.235, 1.003), -2.53, 1.012, -0.18, 0.372, 0.635, 0.044, -0.77),
    "short": ((0.185, -0.184, 0.822), -1.74, -0.16, 0.17, 0.229, 0.580, 0.230, -0.60),
}
# Keep the contact point on the front-right quadrant of one trunk.
HIT = {
    "high": ((1.014, -0.097, 0.680), -0.254, -0.141, -0.740, 0.162, 0.587, 0.310, 0.145),
    "short": ((1.007, -0.093, 0.608), -0.29, -0.055, 0.160, 0.184, 0.571, 0.334, 0.135),
}


def matrix(yaw, pitch, roll):
    return Euler((roll, -pitch, yaw)).to_matrix()


def impact(cut):
    pt, *v = HIT[cut]
    return (Vector(pt) - matrix(*v[:3]) @ EDGE, *v)


def phase(t):
    frame = (t % 1) * FRAMES
    # The shoulder lands at 0 and 16, the low cut at 26. Travel from
    # the last bite to the next, measuring chip flight in real seconds.
    if frame < 16:
        return frame / 16, "high", "high", frame / FPS
    if frame < 26:
        return (frame - 16) / 10, "high", "short", (frame - 16) / FPS
    return (frame - 26) / 14, "short", "high", (frame - 26) / FPS


def stroke(u, last, nxt):
    # Release the bit, take up the handle, load the back leg. On the
    # return the chest leads and the axe head accelerates into the cut.
    peak = 0.62 if nxt == "high" else 0.57
    a = impact(last)
    b = (Vector(DRAW[nxt][0]), *DRAW[nxt][1:])
    c = impact(nxt)

    def joint(i, lead=0):
        crest = peak - lead
        if u < crest:
            k = _smooth((u - 0.043) / (crest - 0.043))
            return a[i] + (b[i] - a[i]) * k
        v = (u - crest) / (1 - crest)
        # Angular motion trails the shoulders. Never interpolate past impact.
        k = v**1.87 if lead == 0 else _smooth(v**1.4)
        return b[i] + (c[i] - b[i]) * k

    butt = joint(0, 0.035)
    if u < peak:
        out = math.sin(math.pi * max(0.0, (u - 0.035) / (peak - 0.035)))
        butt += Vector((-0.047, -0.036, -0.058)) * out
    else:
        out = math.sin(math.pi * (u - peak) / (1 - peak))
        butt += Vector((0.035, -0.005, 0.051 if nxt != "short" else -0.031)) * out
    yaw = joint(1)
    if u >= peak:
        v = (u - peak) / (1 - peak)
        # Unwind through contact. Yaw leads the descending edge in the high cut.
        w = 0.48 if nxt == "high" else 0.12
        k = (1 - w) * v**1.50 + w * _smooth(v**1.24)
        yaw = b[1] + (c[1] - b[1]) * k
    turn = matrix(yaw, joint(2), joint(3))
    return butt, turn, joint(4, 0.055), joint(5, 0.06), joint(6, 0.065), joint(7, 0.078)


def bone(vec, pole):
    z = -vec.normalized()
    x = (pole - z * z.dot(pole)).normalized()
    return Matrix((x, z.cross(x), z)).transposed()


def palm_offset(side):
    return Vector((0, -side * 0.014, -0.021))


def hold(rig, i, point, axis):
    side = 2 * i - 1
    shoulder = rig.arms[i].location.copy()
    line = point - shoulder
    pole = Vector((-0.32, 0.78 * side, -1.0))
    palm = palm_offset(side)
    # Fit shoulder and elbow, then take the actual finger socket back
    # out of the target. This keeps both thumbs on the head side.
    for _ in range(7):
        if side == 1:
            # Clear the left elbow around the chest as the haft comes up.
            angle = -rig.axe.rotation_euler.z
            lift = 1.15 * _smooth((angle - 0.175) / 1.23) - 0.33 * _smooth((angle - 1.49) / 1.08)
            aim = Vector((1.0, 0.68, -0.88 + lift))
        else:
            aim = pole + axis * (axis.dot(line.normalized()) * 1.24)
        out = (aim - aim.project(line)).normalized()
        upper = line * 0.5 + out * math.sqrt(max(0, rig.ELBOW**2 - line.length_squared * 0.25))
        lower = line - upper
        y = axis.cross(lower).normalized()
        hand = Matrix((axis, y, axis.cross(y))).transposed()
        line = point - hand @ palm - shoulder
    arm = bone(upper, -out)
    fore = bone(lower, axis)
    rig.arms[i].rotation_euler = arm.to_euler()
    rig.elbows[i].rotation_euler = (arm.transposed() @ fore).to_euler()
    rig.wrists[i].rotation_euler = (fore.transposed() @ hand).to_euler()


def chop(rig, t):
    u, cut, nxt, dt = phase(t)
    butt, turn, slide, seat, lean, twist = stroke(u, cut, nxt)
    rig._stand(seat, lean, twist, feet=(-0.155, 0.165))
    if hasattr(rig, "head"):
        rig.head.rotation_euler = (0, 0.245 - lean * 0.46, -0.79 * twist - 0.08)
    rig.axe.location = butt
    rig.axe.rotation_euler = turn.to_euler()
    inv = rig.body.matrix_basis.inverted()
    shaft = turn.col[0]
    for i, along in enumerate((slide, LEFT)):
        p = butt + along * shaft
        if hasattr(rig, "wrists"):
            hold(rig, i, inv @ p, inv.to_3x3() @ shaft)
        else:
            rig._arm_to(2 * i - 1, p)
    bite = Vector(HIT[cut][0])
    for speck, v, spin, delay in rig.splinters:
        s = dt - delay
        speck.location = bite + v * s + Vector((0, 0, -3.75 * s * s))
        speck.rotation_euler = (spin * s, spin * 2.4 * s, spin * 0.2)
        speck.hide_render = s < 0 or s > 0.41 or speck.location.z < 0.018


def kit_for(rig):
    axe = rig.axe
    stick = paint("hickory", (0.62, 0.30, 0.093), (0.32, 0.122, 0.038), 18)
    leather = paint("bindings", (0.19, 0.071, 0.028), (0.081, 0.032, 0.015), 14)
    steel = paint("axe iron", (0.225, 0.246, 0.26), (0.064, 0.071, 0.09), 6, roughness=0.36, metallic=0.53)
    bright = paint("honed steel", (0.84, 0.862, 0.91), (0.53, 0.61, 0.69), 6, roughness=0.23, metallic=0.42)
    chips = paint("split ash", (0.981, 0.609, 0.243), (0.788, 0.391, 0.141))
    wood = MeshBuilder("felling haft")
    wood.loft(
        [
            [(x, math.cos(a) * r, math.sin(a) * 0.84 * r) for a in (i * math.pi / 8 for i in range(16))]
            for x, r in (
                (0, 0.018),
                (0.01, 0.023),
                (0.027, 0.022),
                (0.045, 0.017),
                (0.43, 0.017),
                (0.555, 0.019),
                (0.64, 0.023),
                (0.755, 0.024),
            )
        ],
        stick,
        True,
    )
    wood.finish(parent=axe)
    for x, width, r in ((0.036, 0.023, 0.021), (0.595, 0.016, 0.024), (0.624, 0.032, 0.025)):
        cylinder(r, width, (x, 0, 0), leather, verts=14, rot=(0, math.pi / 2, 0), parent=axe)
    head = MeshBuilder("Forged axe")

    def cheek(y, x1, x2, z):
        return [
            (x1, y, -z * 0.77),
            (x1, y, z * 0.77),
            (x1 + 0.008, y, z),
            (x2 - 0.007, y, z),
            (x2, y, z * 0.74),
            (x2, y, -z * 0.74),
            (x2 - 0.007, y, -z),
            (x1 + 0.008, y, -z),
        ]

    edge = cheek(EDGE.y, 0.590, 0.786, 0.004)
    head.loft(
        [
            cheek(-0.065, 0.661, 0.747, 0.027),
            cheek(-0.018, 0.659, 0.75, 0.035),
            cheek(0.028, 0.651, 0.751, 0.032),
            cheek(0.075, 0.64, 0.758, 0.022),
            cheek(0.122, 0.598, 0.779, 0.013),
        ],
        steel,
    )
    head.loft([cheek(0.122, 0.598, 0.779, 0.013), edge], bright)
    head.finish(parent=axe)
    rig.splinters = []
    rig.kits["chop"] = [axe]
    rng = random.Random(9)
    for _ in range(7):
        speck = sphere(
            rng.uniform(0.013, 0.021),
            (0, 0, 0),
            chips,
            scale=(1.67, 0.42, 0.80),
            subdiv=1,
            parent=axe.parent,
            smooth=False,
        )
        vel = Vector((rng.uniform(-1.07, -0.3), rng.uniform(-1.05, -0.12), rng.uniform(0.15, 1.01)))
        rig.splinters.append((speck, vel, rng.uniform(-13, 17), rng.uniform(0, 0.037)))
        rig.kits["chop"].append(speck)
