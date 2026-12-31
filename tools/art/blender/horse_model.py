"""Contours shared by the riding, harness and paddock horses.

Each section runs from the dorsal edge to the underside in the horse's
sagittal plane, with a half-width on either side. Keep the moving parts
separate at the poll, withers, dock and leg joints.
"""

from math import cos, sin, tau

from kit import MeshBuilder, paint, ring, sphere


def _shape(mesh, hide, sections, sides=16):
    rings = []
    for x, z, u, v, width in sections:
        loop = []
        for j in range(sides):
            angle = j * tau / sides
            t = (1.0 - cos(angle)) / 2
            loop.append((x + (u-x)*t, width*sin(angle), z + (v-z)*t))
        rings.append(loop)
    mesh.loft(rings, hide, smooth=True)


def barrel(body, hide):
    # One continuous back from dock to withers. The waist tucks up just
    # in front of the stifle. Leave clearance for the saddle and blanket.
    mesh = MeshBuilder("barrel")
    _shape(mesh, hide, [
        (-.568, .914, -.565, .777, .072),
        (-.526, 1.002, -.535, .664, .157),
        (-.437, 1.056, -.425, .618, .211),
        (-.331, 1.061, -.319, .627, .218),
        (-.258, 1.041, -.253, .656, .196),
        (-.175, 1.018, -.191, .634, .189),
        (-.062, 1.008, -.112, .584, .211),
        (.053, 1.021, .019, .552, .218),
        (.158, 1.055, .154, .549, .212),
        (.227, 1.087, .224, .567, .201),
        (.307, 1.091, .319, .585, .213),
        (.397, 1.062, .407, .608, .199),
        (.495, .996, .501, .675, .151),
        (.542, .928, .541, .758, .072),
        (.551, .875, .549, .825, .027),
    ], 24)
    mesh.finish(parent=body)


def neck(neck, hide, hair):
    mesh = MeshBuilder("crest")
    _shape(mesh, hide, [
        (-.162, .022, .018, -.196, .113),
        (-.153, .109, .115, -.089, .144),
        (-.097, .180, .164, .034, .145),
        (-.040, .272, .175, .140, .139),
        (.033, .356, .197, .223, .121),
        (.112, .419, .222, .265, .100),
        (.193, .449, .258, .289, .082),
        (.255, .445, .285, .334, .064),
    ])
    # A continuous ridge behind the ears, with uneven locks falling
    # down the side. The outline must read even at one pixel per lock.
    crest = [(-.144, .110), (-.088, .207), (-.023, .301),
             (.057, .390), (.143, .445), (.213, .465), (.266, .453)]
    _shape(mesh, hair, [(x-.018, z+.012, x+.038, z-.051, .045) for x, z in crest], 10)
    for i, ((x, z), (u, v)) in enumerate(zip(crest, crest[1:])):
        for j in range(4):
            t = j / 4
            a, b = x+(u-x)*t, z+(v-z)*t
            n = i*4+j
            side = .84 if n%4 == 0 else -1
            length = .098 + .026*sin(n*1.7) + .017*cos(i)
            y = side*(.136-.012*i)
            mesh.tube([(a, 0, b), (a-.017, y*.40, b+.005),
                       (a-.037, y*.81, b-length*.45), (a-.046, y, b-length)],
                      .026, hair, radius_end=.003, sides=7)
    mesh.finish(parent=neck)


def tail(tail, hair):
    mesh = MeshBuilder("tail hair")
    _shape(mesh, hair, [
        (.040, .034, .043, -.055, .044),
        (-.056, .014, .001, -.12, .058),
        (-.119, -.064, -.017, -.163, .066),
        (-.154, -.194, -.052, -.243, .070),
        (-.170, -.359, -.066, -.395, .062),
        (-.186, -.535, -.104, -.540, .046),
        (-.198, -.644, -.158, -.637, .017),
    ], 12)
    for j in range(13):
        x, y = cos(tau*j/13), sin(tau*j/13)
        mesh.tube([(-.044, .021*y, -.033), (-.083+.045*x, .055*y, -.131),
                   (-.115+.050*x, .062*y, -.352), (-.14+.042*x, .052*y, -.514),
                   (-.18+.043*x+.015*sin(j), .039*y, -.640+.049*cos(j*2.3))],
                  .024, hair, radius_end=.003, sides=6)
    mesh.finish(parent=tail)


def leg(upper, lower, front, hide, k, sock):
    # Slide the muscular top of the leg under the shoulder or croup.
    limb = MeshBuilder("forearm" if front else "thigh")
    if front:
        _shape(limb, hide, [
            (-.04, .321, .067, .313, .048),
            (-.090, .230, .135, .187, .098),
            (-.117, .104, .118, .096, .105),
            (-.099, .032, .074, .020, .086),
            (-.068, -.070, .053, -.063, .064),
            (-.037, -.205, .034, -.204, .035),
            (-.043, -.291, .037, -.285, .039),
        ])
    else:
        _shape(limb, hide, [
            (-.116, .246, .055, .25, .065),
            (-.191, .164, .104, .157, .110),
            (-.160, .070, .127, -.008, .108),
            (-.124, -.024, .098, -.063, .097),
            (-.099, -.087, .045, -.131, .066),
            (-.097, -.182, -.018, -.198, .046),
            (-.144, -.291, -.055, -.298, .038),
        ])
    limb.finish(parent=upper)
    # Keep the sole centred on the trot solver's contact point. The
    # pastern slopes forward from the fetlock and flares into the hoof.
    sole = -.36 if front else -.40
    mesh = MeshBuilder("cannon and hoof")
    _shape(mesh, hide, [
        (-.03, .046, .031, .044, .026),
        (-.047 if front else -.060, .004, .042, .002, .044),
        (-.026, -.064, .031, -.064, .028),
    ], 12)
    _shape(mesh, k["mane"], [
        (-.033, -.045, .037, -.045, .034),
        (-.028, -.095, .031, -.095, .027),
        (-.032, sole+.178, .028, sole+.178, .026),
        (-.046, sole+.146, .038, sole+.146, .037),
        (-.038, sole+.118, .041, sole+.118, .034),
        (-.012, sole+.065, .057, sole+.065, .031),
        (-.012, sole+.041, .067, sole+.041, .037),
    ], 12)
    if sock:
        _shape(mesh, k["blaze"], [
            (-.026, sole+.119, .034, sole+.146, .031),
            (-.031, sole+.097, .050, sole+.119, .037),
            (-.011, sole+.062, .063, sole+.065, .036),
            (-.011, sole+.042, .069, sole+.042, .038),
        ], 12)
    _shape(mesh, k["hoof"], [
        (-.004, sole+.054, .064, sole+.059, .034),
        (-.015, sole+.039, .074, sole+.04, .044),
        (-.018, sole+.004, .094, sole+.004, .049),
        (-.012, sole, .088, sole, .044),
    ], 12)
    mesh.finish(parent=lower)


def head(head, hide, k, blaze=True):
    mesh = MeshBuilder("head and muzzle")
    _shape(mesh, hide, [
        (-.072, .049, -.076, -.015, .036),
        (-.021, .082, -.045, -.103, .077),
        (.058, .071, .004, -.144, .089),
        (.117, .024, .072, -.154, .074),
        (.161, -.027, .115, -.157, .061),
        (.211, -.084, .155, -.193, .053),
        (.250, -.119, .191, -.222, .055),
        (.273, -.139, .205, -.237, .050),
    ])
    muzzle = paint("soft muzzle", (.205, .14, .112), (.055, .041, .032), scale=14)
    _shape(mesh, muzzle, [
        (.247, -.128, .189, -.216, .046),
        (.283, -.149, .209, -.243, .062),
        (.311, -.175, .239, -.256, .057),
        (.319, -.209, .268, -.252, .034),
    ])
    if blaze:
        _shape(mesh, k["blaze"], [
            (.047, .068, .047, .047, .020),
            (.079, .061, .067, .033, .029),
            (.128, .017, .114, -.005, .017),
            (.185, -.043, .164, -.074, .012),
            (.26, -.122, .24, -.138, .018),
        ], 10)
    for side in (-1, 1):
        # Ears remain individual pivots for the paddock flick.
        ear = MeshBuilder("ear")
        _shape(ear, hide, [(-.028, -.056, .018, -.052, .018),
                           (-.036, -.009, .013, -.015, .028),
                           (-.025, .034, .009, .024, .022),
                           (-.007, .063, .001, .061, .003)], 10)
        ear.tube([(.008, 0, -.023), (.012, 0, .013), (-.001, 0, .05)],
                 .016, k["mane"], radius_end=.002)
        obj = ear.finish((-.014, side*.047, .102), parent=head)
        obj.rotation_euler = (-.33*side, .18, 0)
        sphere(.017, (.078, side*.081, -.016), k["eye"], scale=(1.15,.67,1.), parent=head)
        mesh.tube([(.049, side*.08, .002), (.076, side*.088, .007), (.103, side*.074, -.009)],
                  .011, hide, radius_end=.004)
        sphere(.012, (.291, side*.045, -.185), k["eye"], scale=(1.3,.58,1.), parent=head)
        mesh.tube([(.244, side*.048, -.22), (.268, side*.053, -.23), (.305, side*.026, -.232)],
                  .006, k["eye"], radius_end=.003)
    for j in range(7):
        y = (j-3)*.012
        mesh.tube([(-.037, y, .055), (.023, y, .092), (.06, y-.01, .081),
                   (.091+.024*cos(j*2.), y-.034, .027+.019*sin(j))],
                  .02, k["mane"], radius_end=.001)
    # The bit stays at the common rein and hitch point.
    for side in (-1, 1):
        mesh.tube([(-.046, side*.060, .062), (.022, side*.092, -.021),
                   (.109, side*.069, -.115), (.2, side*.056, -.17)], .011, k["strap"])
        mesh.tube([(.02, side*.092, -.021), (.08, side*.078, .033),
                   (.09, side*.038, .058), (.09, 0, .059)], .009, k["strap"])
        mesh.tube([(.185, side*.012, -.217), (.213, side*.06, -.163),
                   (.238, side*.042, -.115), (.24, 0, -.095)], .011, k["strap"])
        ring(.021, .006, (.2, side*.058, -.17), k["brass"], rot=(tau/4, 0, 0), parent=head, segments=12)
        sphere(.014, (.026, side*.101, -.02), k["brass"], parent=head)
    mesh.finish(parent=head)
