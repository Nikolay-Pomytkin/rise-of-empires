"""Surfaces for the medieval street citizen. Local +X faces forward.

Each profile is a sequence of (height, fore/aft radius, half width,
forward offset) sections. Distances use the work rig's model units.
"""

import math

from mathutils import Quaternion, Vector

from kit import MeshBuilder, cylinder, empty, paint, ring, sphere


def _profile(rows, z):
    """Interpolate a section between the two nearest landmarks."""
    for a, b in zip(rows, rows[1:]):
        if z <= b[0]:
            t = max(0, (z - a[0]) / (b[0] - a[0]))
            return tuple(x + t * (y - x) for x, y in zip(a[1:], b[1:]))
    return rows[-1][1:]


def _loops(rows, sides=20, shape=None):
    result = []
    for z, rx, ry, cx in rows:
        loop = []
        for i in range(sides):
            a = math.tau * i / sides
            x, y = cx + rx * math.cos(a), ry * math.sin(a)
            loop.append(shape(x, y, z, a) if shape else (x, y, z))
        result.append(loop)
    return result


def _loft(name, parent, mat, rows, shape=None, sides=20):
    mesh = MeshBuilder(name)
    mesh.loft(_loops(rows, sides, shape), mat, smooth=True)
    return mesh.finish(parent=parent)


def _stroke(mesh, mat, path, r, end=None):
    mesh.tube(path, r, mat, sides=8, radius_end=end)


def _dye(name, light, dark, grain=8):
    # Keep the weave finer than a facial plane or knuckle. The standard
    # paint relief is intended for buildings many times larger.
    mat = paint("street_" + name, light, dark, scale=grain)
    mat.node_tree.nodes["Bump"].inputs["Distance"].default_value = 0.0012
    return mat


def _falloff(a, b):
    return math.exp(-a * a - b * b)


# From the chin through the angle of the mandible, cheek and temple to
# the crown. The head pivot sits at the base of the skull.
_SKULL = (
    (0.000, .021, .024, .053), (.007, .035, .035, .046),
    (.020, .054, .049, .027), (.031, .065, .056, .020),
    (.048, .072, .062, .011), (.067, .079, .067, .003),
    (.084, .083, .071, -.001), (.104, .084, .072, -.004),
    (.120, .089, .073, -.005), (.151, .087, .074, -.006),
    (.175, .078, .068, -.009), (.196, .058, .055, -.011),
    (.210, .018, .020, -.010),
)


def _face_x(y, z):
    rx, ry, cx = _profile(_SKULL, z)
    u = abs(y)
    # A broader facial plane than the occiput. Build the sockets into
    # the same surface as the cheekbones, bridge, nostril wings and chin.
    x = cx + rx * max(0, 1 - (u / ry) ** 2) ** .38
    x += .006 * _falloff((u - .044) / .018, (z - .082) / .015)
    x -= .008 * _falloff((u - .028) / .018, (z - .102) / .010)
    x += .005 * _falloff((u - .031) / .024, (z - .117) / .008)
    x += .014 * _falloff(y / .010, (z - .090) / .028)
    x += .021 * _falloff(y / .011, (z - .069) / .010)
    x += .010 * _falloff((u - .012) / .006, (z - .065) / .006)
    x += .004 * _falloff(y / .022, (z - .041) / .012)
    x -= .002 * _falloff(y / .004, (z - .052) / .006)
    return x


def _features(h, skin):
    eyes = _dye("iris", (.042, .020, .012), (.011, .006, .003))
    white = _dye("eye", (.68, .49, .35), (.49, .34, .22))
    brow = _dye("brow", (.052, .025, .014), (.016, .009, .006))
    lips = _dye("lips", (.49, .185, .099), (.32, .108, .052))
    shade = _dye("crease", (.18, .055, .031), (.09, .027, .016))
    mesh = MeshBuilder("lids, brows and mouth")

    def point(y, z, depth=.001):
        return (_face_x(y, z) + depth, y, z)

    for side in (-1, 1):
        # The eye opening follows the curved socket. The upper lid
        # overlaps the iris and narrows at both corners.
        top, bottom, arch, aperture = [], [], [], []
        for i in range(17):
            t = i / 16
            y = side * (.015 + .028 * t)
            span = math.sin(math.pi * t)
            mid = .100 + .0018 * t
            high = mid + .0043 * span
            low = mid - .003 * span
            top.append(point(y, high, .0026))
            bottom.append(point(y, low, .0017))
            aperture.append([point(y, high, .002), point(y, low, .002),
                             point(y, low, -.001), point(y, high, -.001)])
            arch.append(point(side * (.012 + .041 * t), .113 + .005 * span - .002 * t))
        mesh.loft(aperture, white, smooth=True)
        _stroke(mesh, brow, top, .0009, .0016)
        _stroke(mesh, skin, bottom, .0010)
        _stroke(mesh, brow, arch[:10], .0024, .0031)
        _stroke(mesh, brow, arch[9:], .0031, .0006)
        sphere(.0044, point(.028 * side, .101, .0025), eyes, scale=(.51, 1, .90), parent=h)
        sphere(.0009, point(.028 * side - .0014, .1025, .0046), white, parent=h)
        sphere(.0028, point(.009 * side, .062, .0003), shade, scale=(.6, 1, .54), parent=h)
        sphere(.015, (-.011, .069 * side, .078), skin, scale=(.82, .63, 1.52), parent=h)
        sphere(.009, (-.008, .075 * side, .079), lips, scale=(.7, .43, 1.36), parent=h)
        _stroke(mesh, skin, [(-.005, side * .077, .070), (-.006, side * .079, .083),
                             (-.014, side * .078, .092), (-.020, side * .075, .086)], .0025)
        upper, line, lower = [], [], []
        for i in range(11):
            t = i / 10
            y = side * .021 * t
            mid = .039 + .0004 * t ** 2
            upper.append(point(y, mid + .0017 + .0013 * math.sin(t * math.tau), .0009))
            lower.append(point(y, mid - .0023, .0009))
            line.append(point(y, mid, .0027 * (1 - t) + .0006))
        _stroke(mesh, lips, upper, .0020, .0003)
        _stroke(mesh, lips, lower, .0025, .0004)
        _stroke(mesh, shade, line, .00085, .0006)
    mesh.finish(parent=h)


def head(rig, m, dress=None, hair=None):
    b, skin = rig.body, rig.skin
    rig.head = h = empty("head", (0.012, 0, rig.NECK), parent=b)
    rig.hat_pivot = empty("hat", parent=h)
    neck = _loft("neck", b, skin, (
        (1.054, .077, .084, -.008), (1.111, .059, .055, -.003),
        (1.146, .051, .049, .003), (1.185, .054, .046, .011),
        (1.212, .056, .047, .013)))
    neck.location.z += rig.NECK - 1.15
    face = MeshBuilder("jaw, cheeks and cranium")
    rings = []
    for j in range(85):
        z = .210 * j / 84
        rx, ry, cx = _profile(_SKULL, z)
        loop = []
        for i in range(96):
            a = math.tau * i / 96
            y = ry * math.sin(a)
            x = _face_x(y, z) if math.cos(a) > 0 else cx + rx * math.cos(a)
            loop.append((x, y, z))
        rings.append(loop)
    face.loft(rings, skin, smooth=True)
    face.finish(parent=h)
    _features(h, skin)

    # Hairline climbs above the brow and drops behind the ears.
    hair = hair or _dye("hair", (.042, .023, .018), (.012, .008, .007))
    cap = MeshBuilder("swept hair")
    rows = []
    for j in range(13):
        row = []
        for i in range(48):
            a = math.tau * i / 48
            edge = .045 + .101 * ((1 + math.cos(a)) / 2) ** .68 + .004 * math.sin(5 * a)
            z = edge + (.208 - edge) * j / 12
            rx, ry, cx = _profile(_SKULL, z)
            row.append((cx + (rx + .010) * math.cos(a) - .003, (ry + .006) * math.sin(a), z))
        rows.append(row)
    cap.loft(rows, hair, smooth=True, cap=False)
    for side in (-1, 1):
        _stroke(cap, hair, [(.024, side * .065, .133), (.018, side * .069, .108),
                            (.012, side * .070, .083)], .013, .004)
    cap.finish(parent=h)
    if dress:
        dress(h, hair)
        return
    sphere(.047, (-.099, 0, .115), hair, scale=(1.0, 1.12, .87), parent=h)
    _loft("headcloth", h, rig.ink, ((.133, .095, .079, -.008), (.138, .099, .081, -.008),
                                    (.158, .097, .082, -.008), (.168, .093, .078, -.008)))
    hat = rig.hat_pivot
    cane = _dye("cane", (.50, .246, .068), (.23, .115, .033), 20)
    straw = _dye("straw", (.87, .55, .205), (.55, .277, .084), 34)
    # Open underside seats the crown around the head.
    weave = MeshBuilder("woven sun hat")
    weave.loft(_loops(((.158, .181, .181, 0), (.169, .166, .166, 0),
                       (.226, .064, .064, 0), (.240, .018, .018, 0)), 48), straw, smooth=True, cap=False)
    for i in range(24):
        a = math.tau * i / 24
        _stroke(weave, cane, [(r * math.cos(a), r * math.sin(a), z)
                              for r, z in ((.181, .158), (.166, .169), (.064, .226), (.014, .240))],
                .0015, .0008)
    weave.finish(parent=hat)
    for radius, z in ((.181, .158), (.172, .164), (.079, .219)):
        ring(radius, .003 if radius == .181 else .0017, (0, 0, z), cane, segments=48, parent=hat)
    cylinder(.136, .014, (0, 0, .195), m["team"], verts=40, radius_top=.111, parent=hat)
    cylinder(.020, .008, (0, 0, .241), cane, verts=20, radius_top=.013, parent=hat)


# Jacket over a rib cage that is deeper at the sternum and slightly
# hollow above the belt. The drop from trapezius to deltoid is visible
# against the sky even when the actor is only a few dozen pixels tall.
_JACKET = (
    (.625, .146, .165, .000), (.644, .142, .164, -.003),
    (.670, .132, .159, -.005), (.704, .115, .144, -.003),
    (.752, .097, .118, .012), (.789, .096, .117, .014),
    (.810, .106, .130, .013), (.824, .112, .132, .013),
    (.842, .105, .129, .013), (.869, .104, .128, .013),
    (.910, .108, .135, .011), (.966, .116, .149, .009),
    (1.005, .116, .157, .009), (1.035, .110, .166, .002),
    (1.064, .099, .175, -.005), (1.085, .088, .160, -.008),
    (1.103, .079, .127, -.009), (1.121, .065, .092, -.006),
    (1.141, .053, .055, -.002),
)


def _pleats(x, y, z, a):
    # Vertical flutes below the sash and diagonal tension across the ribs.
    wave = .006 * math.cos(9 * a + 2 * z) * max(0, (.756 - z) / .17)
    wave += .003 * math.sin(5 * a + 38 * z) * _falloff((z - .884) / .10, 0)
    return x + wave * math.cos(a), y + wave * math.sin(a), z


def _lapel(mesh, mat, start, end, width, height):
    """A curved strip lying on the chest, with a bound raised edge."""
    rows = []
    for j in range(27):
        u = j / 26
        z = start[1] * (1 - u) + end[1] * u
        mid = start[0] * (1 - u) + end[0] * u
        rx, ry, cx = _profile(_JACKET, z)
        row = []
        for f, relief in ((-.5, 0), (-.5, 1), (0, 1.3), (.5, 1), (.5, 0)):
            y = mid + width * f
            x = cx + rx * math.sqrt(max(0, 1 - (y / ry) ** 2))
            row.append((x + height + .004 * relief, y, z))
        rows.append(row)
    mesh.loft(rows, mat, smooth=True)


def wardrobe(rig):
    rig.skin = _dye("skin", (.71, .353, .190), (.49, .186, .090), 5)
    rig.ink = _dye("ink", (.080, .088, .124), (.023, .029, .050))
    rig.linen = _dye("linen", (.83, .632, .39), (.52, .342, .195), 16)
    rig.trouser = _dye("twill", (.135, .171, .218), (.069, .076, .121), 14)
    rig.team = paint("street_coat", (1, 1, 1), scale=13, team=True)
    rig.team.node_tree.nodes["Bump"].inputs["Distance"].default_value = .002


def torso(rig, m):
    wardrobe(rig)
    b, trim = rig.body, rig.ink
    coat = _loft("crossed jacket", b, rig.team, _JACKET, _pleats, 36)
    hem = _loft("bound hem", b, trim, ((.620, .147, .168, .000), (.627, .149, .169, .000),
                                      (.642, .146, .168, -.003)), _pleats, 36)
    rig.skirt = [(obj.data, [(v.index, v.co.copy()) for v in obj.data.vertices if v.co.z < .75])
                 for obj in (coat, hem)]

    # The near panel folds over the far one. The two light lines meet
    # just below the clavicles and disappear under the belt.
    collar = MeshBuilder("cross collar")
    _lapel(collar, trim, (-.035, 1.133), (.006, 1.068), .039, .001)
    _lapel(collar, rig.linen, (-.029, 1.133), (.012, 1.068), .016, .004)
    _lapel(collar, trim, (.040, 1.133), (-.084, .774), .044, .004)
    _lapel(collar, rig.linen, (.033, 1.133), (-.093, .778), .016, .009)
    collar.finish(parent=b)
    _loft("collar stand", b, trim, ((1.108, .064, .077, 0), (1.135, .063, .063, -.001),
                                   (1.143, .058, .060, -.002)))
    _loft("waist wrap", b, trim, ((.740, .110, .132, .012), (.749, .111, .134, .012),
                                 (.781, .108, .128, .012), (.802, .111, .133, .013)))
    ox = _dye("madder", (.408, .075, .033), (.188, .032, .015))
    _loft("sash", b, ox, ((.756, .113, .135, .011), (.768, .112, .135, .011),
                          (.777, .111, .134, .011)), lambda x, y, z, a: (x, y, z + .012 * math.sin(a)))
    sphere(.022, (.104, -.084, .758), ox, scale=(.96, 1.29, .91), parent=b)
    tie = MeshBuilder("sash ends")
    for sign in (-1, 1):
        tie.loft([[(x + dx, y + dy, z) for dx, dy in ((0, -.014), (.007, -.014), (.007, .014), (0, .014))]
                  for x, y, z in ((.106, -.084, .758), (.105, -.090 + sign * .014, .718),
                                  (.114, -.090 + sign * .023, .68 + .014 * sign))], ox, smooth=True)
    tie.finish(parent=b)


def _bend(rig, parent, joint, name, mat, profile, shape=None):
    """Bind cross sections to the neighboring bones across a hinge.

    Rest coordinates and weights are kept in the parent bone's frame.
    Each ring turns by a fraction of the joint rotation, keeping its
    volume through deep knee and elbow flexion. Rigid sections beyond
    the bend follow the child exactly.
    """
    rows = [row[:4] for row in profile]
    sides = 20
    obj = _loft(name, parent, mat, rows, shape, sides)
    pivot = joint.location.copy()
    weights = []
    for i, row in enumerate(profile):
        if row[4] == 0:
            continue
        group = [(v.index, v.co - pivot) for v in obj.data.vertices[i * sides:(i + 1) * sides]]
        weights.append((row[4], group))
    rig.bindings.append((obj.data, joint, pivot, weights))


def deform(rig):
    for mesh, joint, pivot, weights in rig.bindings:
        rotation = joint.rotation_euler.to_quaternion()
        for weight, group in weights:
            turn = Quaternion().slerp(rotation, weight).to_matrix()
            for index, offset in group:
                mesh.vertices[index].co = pivot + turn @ offset
        mesh.update()


def _fold(x, y, z, a):
    ripple = .003 * math.cos(5 * a - z * 16)
    return x + ripple * math.cos(a), y + ripple * math.sin(a), z + .004 * math.sin(3 * a + z * 30)


def legs(rig, m, shoe=None):
    rig.legs, rig.knees, rig.ankles = [], [], []
    for side in (-1, 1):
        hip = empty(f"hip{side}", (0, rig.HIP_Y * side, rig.HIP_Z), parent=rig.root)
        knee = empty(f"knee{side}", (0, 0, -rig.KNEE), parent=hip)
        ankle = empty(f"ankle{side}", (0, 0, -rig.SHIN), parent=knee)
        rig.legs.append(hip)
        rig.knees.append(knee)
        rig.ankles.append(ankle)
        # Full seat, high quadriceps and a narrowing inside knee. Gather
        # the cloth into the wraps just above the fullest part of the calf.
        _bend(rig, hip, knee, "trousers", rig.trouser, (
            (.042, .049, .046, -.012, 0), (-.014, .078, .068, -.010, 0),
            (-.063, .083, .071, -.005, 0), (-.117, .081, .071, .004, 0),
            (-.18, .073, .064, .007, 0), (-.22, .062, .058, .004, .02),
            (-.255, .060, .055, .002, .08), (-.274, .057, .054, .004, .17),
            (-.298, .055, .052, .007, .36), (-.318, .054, .051, .007, .55),
            (-.34, .052, .051, .002, .79), (-.366, .052, .052, -.003, .94),
            (-.398, .057, .053, -.008, 1), (-.418, .061, .055, -.010, 1),
            (-.436, .056, .051, -.012, 1), (-.455, .047, .043, -.010, 1)), _fold)
        _loft("calf bindings", knee, rig.linen, (
            (-.127, .057, .054, -.010), (-.151, .057, .051, -.010),
            (-.189, .050, .046, -.009), (-.235, .041, .039, -.005),
            (-.279, .033, .034, -.003), (-.31, .032, .032, 0)))
        for z, r, x in ((-.144, .055, -.010), (-.171, .051, -.010), (-.269, .035, -.004)):
            ring(r, .004, (x, 0, z), rig.ink, segments=24, rot=(side * .11, .08, 0), parent=knee)
        _bend(rig, knee, ankle, "ankle cloth", rig.ink, (
            (-.275, .036, .035, 0, 0), (-.29, .035, .035, 0, .1),
            (-.306, .032, .032, 0, .45), (-.318, .033, .033, -.005, .84),
            (-.329, .033, .030, 0, 1)))
        (shoe or rig._foot)(ankle, m)


def foot(rig, ankle, m, heel, toe):
    # The support surface spans exactly the solver's heel and toe
    # pivots. Narrow through the arch, broad across the metatarsals.
    def sole(x, y, z, a):
        return x, y * (1 - .22 * _falloff((x - .004) / .023, 0)), z

    mid, half = (toe + heel) / 2, (toe - heel) / 2
    _loft("braided sole", ankle, m["straw"], ((0, half, .040, mid), (.009, half, .041, mid),
                                              (.014, half - .002, .040, mid)), sole, 28)
    _loft("cloth shoe", ankle, rig.ink, (
        (.012, half - .001, .040, mid), (.026, .073, .039, .024),
        (.037, .064, .038, .017), (.042, .052, .035, .007),
        (.056, .039, .033, -.005), (.069, .035, .032, -.007)), sole, 28)


def _hand(rig, elbow, wrist, side):
    # The grip socket lies in the palm. Blend across the carpus so a
    # bent wrist still flows from the two bones of the forearm.
    skin = rig.skin
    _bend(rig, elbow, wrist, "palm", skin, (
        (-.178, .022, .021, .002, 0), (-.198, .023, .023, .002, 0),
        (-.212, .023, .022, .002, .18), (-.225, .026, .022, .002, .54),
        (-.241, .033, .023, .002, .91), (-.256, .035, .022, .002, 1),
        (-.267, .033, .019, .003, 1), (-.277, .028, .012, .003, 1)))

    grip = _fingers(wrist, side, skin)
    if hasattr(rig, "hands"):
        rig.hands.append((grip, _fingers(wrist, side, skin, relaxed=True)))


def _fingers(wrist, side, skin, relaxed=False):
    fingers = MeshBuilder("fingers")
    for j, x in enumerate((.025, .010, -.005, -.019)):
        tip = (-.039, -.044, -.042, -.035)[j]
        # A finger bends in the YZ plane. Keep the transverse axis
        # fixed even where the first phalanx points straight down.
        path = [(.007, -.007, .010), (.011, -.017, .010),
                (.010, tip + .010, .009), (.006, tip + .003, .0088),
                (-.004, tip, .0084), (-.016, tip + .001, .0081),
                (-.023, tip + .006, .0077), (-.026, tip + .014, .0073),
                (-.025, tip + .020, .006), (-.024, tip + .023, .003)]
        if relaxed:
            path = [(.007, -.007, .010), (.010, -.019, .010),
                    (.006, tip + .003, .009), (.002, tip - .006, .008),
                    (-.006, tip - .018, .0075), (-.016, tip - .027, .007),
                    (-.024, tip - .031, .006), (-.028, tip - .032, .003)]
        loops = []
        for k, (y, z, radius) in enumerate(path):
            prev = path[max(0, k - 1)]
            nxt = path[min(k + 1, len(path) - 1)]
            across = Vector((0, nxt[1] - prev[1], side * (prev[0] - nxt[0]))).normalized()
            center = Vector((x, side * y, z))
            r = radius * (1 - j * .044)
            loops.append([center + Vector((r * math.cos(a), 0, 0)) + r * math.sin(a) * across
                          for a in (math.tau * i / 10 for i in range(10))])
        fingers.loft(loops, skin, smooth=True)
    _stroke(fingers, skin, [(.018, -side * .008, .023), (.028, -side * .016, .014),
                           (.032, -side * .022, .005), (.028, -side * .029, -.005),
                           (.021, -side * .033, -.010), (.012, -side * .031, -.013)], .014, .009)
    return fingers.finish(parent=wrist)


def arms(rig, m):
    rig.arms, rig.elbows, rig.wrists = [], [], []
    for side in (-1, 1):
        shoulder = empty(f"shoulder{side}", (0, side * rig.SHOULDER_Y, rig.SHOULDER_Z), parent=rig.body)
        elbow = empty(f"elbow{side}", (0, 0, -rig.ELBOW), parent=shoulder)
        wrist = empty(f"wrist{side}", (0, 0, -rig.FOREARM), parent=elbow)
        rig.arms.append(shoulder)
        rig.elbows.append(elbow)
        rig.wrists.append(wrist)
        # Sleeve cap is skinned to the torso at the collar and to the
        # arm at the biceps, so the shoulder never becomes a ball joint.
        cap = ((.034, .040, .044, -.009, 0), (.021, .059, .057, -.009, .15),
               (-.003, .071, .067, -.008, .36), (-.036, .072, .068, -.006, .67),
               (-.080, .068, .063, -.006, .90), (-.128, .064, .061, -.006, 1),
               (-.154, .060, .056, 0, 1), (-.173, .064, .059, .002, 1),
               (-.194, .054, .052, .002, 1))

        def sleeve(x, y, z, a):
            x, y, z = _fold(x, y, z, a)
            slope = max(0, (z + .045) / .08)
            return x, y + side * (rig.SHOULDER_Y - .025 * slope), z + rig.SHOULDER_Z - side * y * .29 * slope

        _bend(rig, rig.body, shoulder, "gathered sleeve", rig.team, cap, sleeve)
        _loft("rolled cuff", shoulder, rig.ink, (
            (-.170, .063, .058, .001), (-.182, .064, .060, .001),
            (-.195, .060, .056, .003), (-.207, .059, .055, .003),
            (-.218, .054, .052, .002)), _fold)
        # Continuous elbow, proximal muscle mass, then the paired bones
        # of the forearm narrowing toward the wrist.
        _bend(rig, shoulder, elbow, "forearm", getattr(rig, "sleeve", rig.skin), (
            (-.185, .043, .042, .003, 0), (-.214, .041, .040, .003, .035),
            (-.233, .038, .037, .001, .20), (-.251, .037, .036, -.003, .43),
            (-.267, .038, .036, -.003, .66), (-.289, .041, .036, .002, .91),
            (-.317, .043, .037, .005, 1), (-.342, .041, .035, .005, 1),
            (-.378, .034, .029, .004, 1), (-.425, .024, .023, .002, 1),
            (-.451, .023, .023, .002, 1), (-.463, .021, .020, .002, 1)))
        _hand(rig, elbow, wrist, side)
