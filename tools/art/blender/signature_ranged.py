"""Three foot archers. Each weapon is built and posed in its wielder's frame.

The shared costume supplies the sculpted joints, running stride and boat.
The shot cycles use the same two-hand solver as the rest of the army.
"""

import math

from mathutils import Euler, Vector

import army
import era_people
from army import _show
from citizen_sculpt import _loft, _pleats
from industrial_units import _muzzle_flash, _no_shadow
from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere
from medieval_people import _beard
from models import rod, stretch


class _Marksman(army._Armed):
    BUILDS = False
    UPPER = army._Armed.ELBOW
    LOWER = army._Armed.FOREARM

    def _belt(self, m):
        b, k = self.body, self.kit
        _loft("belt", b, k["strap"], (
            (.750, .132, .153, 0), (.767, .131, .152, 0), (.796, .130, .150, 0)))
        box((.016, .063, .048), (.131, 0, .773), k["brass"], parent=b)
        box((.014, .044, .029), (.135, 0, .773), k["strap"], parent=b)
        for side in (-1, 1):
            sphere(.007, (.116, .072*side, .772), k["brass"], parent=b)

    def _skirt(self, m):
        _loft("flared coat", self.body, m["team"], (
            (.543, .175, .189, 0), (.562, .171, .186, 0), (.66, .156, .176, 0),
            (.74, .129, .153, 0), (.763, .124, .15, 0)), _pleats, 48)
        _loft("bound hem", self.body, self.kit["linen"], (
            (.543, .177, .191, 0), (.56, .175, .189, 0)), _pleats, 48)
        self._belt(m)

    def pose(self, anim, t):
        # The costume moves the entire upper body after these carry poses.
        self._straighten()
        super().pose("row" if anim == "row" else "idle", t)
        _show(self.weapon, anim != "row")
        if anim == "attack":
            # The projectile leaves on the strike. Start at release, reload,
            # and hold the last frame at the ready until the next strike.
            self._shoot(t % 1)
        elif anim != "row":
            self._carry(anim == "walk", math.sin(math.tau*t))

    def _brace(self, hip, lean, twist, gaze, shift=0):
        # Transfer weight between the feet without moving either sole.
        self._stand(hip, lean, twist, feet=(-.147-shift, .182-shift))
        self.body.location.x += shift
        for leg in self.legs:
            leg.location.x = shift
        self.head.rotation_euler = (0, gaze - lean, -twist)


class Longbowman(era_people.costume(_Marksman, "archer_longbowman")):
    """Quilted jack, hood with a trailing point and a two-tone yew stave."""

    def _torso(self, m):
        b, k = self.body, self.kit
        self._skirt(m)

        def quilting(x, y, z, a):
            puff = .009 * math.sin(10*a)**2
            return x + puff*math.cos(a), y + puff*math.sin(a), z

        _loft("quilted jack", b, k["linen"], (
            (.766, .117, .14, 0), (.866, .122, .137, .004),
            (.984, .134, .157, .01), (1.06, .118, .173, 0),
            (1.104, .086, .117, 0)), quilting, 80)
        sling = MeshBuilder("quiver sling")
        sling.tube([(.087, .105, .786), (.138, .035, .911), (.141, -.065, 1.017),
                    (.03, -.109, 1.107), (-.139, -.091, 1.035)], .019, k["strap"])
        sling.finish(parent=b)
        _loft("hood mantle", b, m["team"], (
            (1.016, .164, .198, -.005), (1.063, .155, .208, -.004),
            (1.123, .125, .149, 0), (1.152, .096, .104, 0),
            (1.171, .082, .093, .001)), _pleats, 40)
        sphere(.024, (.154, 0, 1.041), k["brass"], scale=(.39, 1, 1), parent=b)

        q = empty("back quiver", (-.179, -.041, .903), parent=b)
        q.rotation_euler = (.48, -.16, 0)
        _loft("tooled hide", q, k["saddle"], (
            (-.274, .047, .048, 0), (-.26, .054, .053, 0),
            (.196, .066, .065, 0), (.22, .073, .071, 0)))
        for z, radius in ((-.248, .054), (.16, .065), (.212, .071)):
            ring(radius, .008, (0, 0, z), k["brass"], parent=q)
        feathers = MeshBuilder("goose flights")
        for i in range(6):
            a = math.tau*i/6
            x, y = .041*math.cos(a), .041*math.sin(a)
            z = .39 + .023*math.sin(3.9*i)
            feathers.tube([(x, y, .208), (1.6*x, 1.6*y, z)], .006, k["bow"])
            for side in (-1, 1):
                feathers.tube([(1.31*x, 1.31*y, z-.091),
                               (1.47*x+.012*side, 1.47*y, z-.038),
                               (1.6*x+.015*side, 1.6*y, z-.011)],
                              .005, k["feather"], radius_end=.011)
        feathers.finish(parent=q)

    def _hat(self, m):
        h, k = self.hat_pivot, self.kit
        _beard(self.head, self.hair, .024)
        # Open at the face, projecting over the brow and gathered at the nape.
        hood = MeshBuilder("hunter's hood")
        loops = []
        for x, z, width, height, lip in (
            (.055, .076, .080, .084, .047), (.05, .093, .102, .113, .041),
            (.005, .096, .113, .143, .019), (-.065, .101, .106, .147, 0),
            (-.122, .131, .081, .11, 0), (-.164, .17, .049, .065, 0),
            (-.194, .17, .031, .039, 0), (-.219, .11, .018, .027, 0),
            (-.23, .076, .003, .006, 0),
        ):
            loops.append([(x + lip*max(0, math.sin(a)), width*math.cos(a),
                           z + height*math.sin(a)) for a in (math.tau*i/32 for i in range(32))])
        hood.loft(loops, k["felt"], cap=False, smooth=True)
        hood.tube([*loops[0], loops[0][0]], .009, k["linen"])
        hood.finish(parent=h)

    def _tool(self, m):
        self.tool = []
        k, arm = self.kit, self.elbows[1]
        _loft("archer's bracer", arm, k["saddle"], (
            (-.208, .03, .028, 0), (-.175, .034, .031, .004),
            (-.106, .046, .04, .003), (-.053, .048, .042, .003)))
        for z, r in ((-.197, .031), (-.122, .043), (-.067, .046)):
            ring(r, .005, (.003, 0, z), k["brass"], parent=arm)
        self.weapon = bow = empty("longbow", parent=self.body)
        cylinder(.021, .119, (0, 0, 0), k["strap"], parent=bow)
        for z in (-.052, .052):
            ring(.021, .005, (0, 0, z), k["brass"], parent=bow)
        self.limbs = []
        sapwood = paint("yew sapwood", (.96, .68, .32), (.55, .309, .118), scale=17)
        for sign in (-1, 1):
            stave = MeshBuilder("yew")
            for x, radius, wood in ((0, .019, k["bow"]), (.012, .009, sapwood)):
                stave.tube([(x, 0, sign*(.045 + .72*i/16)) for i in range(17)],
                           radius, wood, radius_end=.007)
            mesh = stave.finish(parent=bow).data
            rest = [v.co.copy() for v in mesh.vertices]
            tip = sphere(.013, (0, 0, 0), self.ink, parent=bow)
            self.limbs.append((sign, mesh, rest, tip, rod(.004, k["string"], parent=bow)))
        shaft = MeshBuilder("bodkin arrow")
        shaft.tube([(0, 0, 0), (.641, 0, 0)], .0065, k["bow"])
        shaft.tube([(.62, 0, 0), (.677, 0, 0)], .016, k["edge"], sides=4, radius_end=.001)
        for d in (-1, 1):
            shaft.tube([(.022, 0, .012*d), (.093, 0, 0)], .012, k["feather"], radius_end=.006)
        self.arrow = shaft.finish(parent=bow)

    def _bend_bow(self, draw, loaded):
        # Bend each section along a circular arc of fixed length, including
        # the sapwood on the outside. Both string ends follow the horn nocks.
        angle = .398 + .48*draw
        radius = .72/angle
        nock = Vector((radius*(math.cos(angle)-1) - .254*draw, 0, .042))
        for sign, mesh, rest, tip, string in self.limbs:
            for v, p in zip(mesh.vertices, rest):
                a = (abs(p.z) - .045)/radius
                r = radius + p.x
                v.co = (r*math.cos(a) - radius, p.y, sign*(.045 + r*math.sin(a)))
            mesh.update()
            tip.location = (radius*(math.cos(angle)-1), 0, sign*(.045 + radius*math.sin(angle)))
            stretch(string, tip.location, nock)
        self.arrow.hide_render = not loaded
        self.arrow.location = nock
        self.arrow.rotation_euler.z = -.018/abs(nock.x)
        return self.body.matrix_basis @ (self.weapon.matrix_basis @ nock)

    def _carry(self, walk, s):
        if walk:
            grip = (.189+.074*s, .28, .819+.025*s)
            tilt = (.21, .54+.108*s, -.91)
            free = (.072-.177*s, -.239, .705+.062*s*s)
        else:
            grip = (.198, .248, .836+.011*s)
            tilt = (-.035, .108+.026*s, -.94)
            free = (.101, -.147, .756+.006*s)
        hand = self._ik(1, grip, (-.236, .47, .75))
        self._hold(self.weapon, hand, tilt)
        self._bend_bow(0, False)
        self._ik(-1, free, (-.254, -.44, .82))

    def _shoot(self, t):
        # The next arrow is at anchor on 16–17.
        aim, level = (.58, -.157, 1.134), (-.05, -.024, .067)
        rest, low = (.401, -.035, 1.014), (.344, -.114, .124)
        loose, pickup = (.015, -.204, 1.165), (.257, -.067, 1.04)
        k = army._melee_keys([
            (0,     dict(body=(.036, -1.01), grip=aim, turn=level, hand=loose)),
            (2/18,  dict(body=(.02, -.836), grip=(.525, -.03, 1.119), turn=(.18, .025, .06),
                         hand=(-.057, -.203, 1.217))),
            (.15,   dict(body=(.043, -.76), grip=(.5, .003, 1.089), turn=(.262, .077, .07),
                         hand=(-.116, -.21, 1.257))),
            (6/18,  dict(body=(.082, -.65), grip=(.39, -.02, .97), turn=(.373, .133, .064),
                         hand=(.169, -.181, 1.124))),
            (8/18,  dict(body=(.045, -.6), grip=rest, turn=low, hand=pickup)),
            (10/18, dict(body=(.044, -.6), grip=(.425, .004, 1.035), turn=(.304, -.15, .108),
                         hand=pickup)),
            (13/18, dict(body=(.055, -.84), grip=(.531, -.021, 1.114), turn=(-.066, -.064, .465),
                         hand=loose)),
            (16/18, dict(body=(.036, -1.0), grip=aim, turn=level, hand=loose)),
            (17/18, dict(body=(.036, -1.01), grip=aim, turn=level, hand=loose)),
        ], t)
        lean, twist = k["body"]
        self._brace(.622, lean, twist, .035)
        self.weapon.rotation_euler = self._turn(k["turn"])
        axis = self.weapon.rotation_euler.to_matrix().col[2]
        self.weapon.location = self._ik(1, k["grip"], (.15, .42, 1.05), axis)
        loaded = t >= 8/18
        draw = army._smooth((18*t-8)/8)
        nock = self._bend_bow(draw, loaded)

        # Bring the elbow forward around the quilted jack. Rotate the
        # empty hand back towards the quiver, then align it with the
        # string at nocking and keep the fingers on the moving nock.
        aiming = army._smooth((18*t-10)/6) if loaded else 1-army._smooth(6*t)
        pole = (.09 - .84*aiming, -.87, 1.06 + .16*aiming)
        if not loaded:
            reach = army._smooth(6*t) * army._smooth((8-18*t)/6)
            roll, pitch, yaw = k["turn"]
            axis = self._turn((roll, pitch - 1.49*reach, yaw)).to_matrix().col[2]
        self._ik(-1, nock if loaded else k["hand"], pole, axis)


class ChuKoNu(era_people.costume(_Marksman, "archer_asian_repeater")):
    """A cheekless iron helm and a repeating crossbow worked from the hip."""

    def __init__(self):
        self.iron = paint("blue iron", (.27, .34, .424), (.085, .099, .145), metallic=.54)
        self.lacquer = paint("oxblood lacquer", (.55, .132, .045), (.226, .027, .014), roughness=.39)
        super().__init__("asian")

    def _torso(self, m):
        b, k = self.body, self.kit
        self._skirt(m)
        _loft("padded coat", b, m["team"], (
            (.766, .118, .143, 0), (.937, .129, .155, 0),
            (1.045, .123, .178, 0), (1.102, .105, .135, 0),
            (1.135, .073, .081, 0)), _pleats, 40)
        # Stagger four overlapping rows. Curved plate ends expose the bright
        # knots of the lacing against the dark iron.
        plates = MeshBuilder("laced lamellae")
        for j in range(4):
            z = .799 + .064*j
            rx, ry = .131 + .006*min(j, 2), .15 + .009*j
            for i in range(18):
                a = math.tau*(i + .5*(j % 2))/18
                loops = []
                for h, width, s in ((0, .123, .009), (.009, .168, .009), (.074, .167, 0)):
                    loops.append([((rx+s+d)*math.cos(a+w), (ry+s+d)*math.sin(a+w), z+h)
                                  for d, w in ((-.012, -width), (0, -width), (0, width), (-.012, width))])
                plates.loft(loops, self.iron if i % 4 else k["mail"])
                plates.tube([((rx+.01)*math.cos(a+w), (ry+.01)*math.sin(a+w), z+.022)
                             for w in (-.068, .068)], .005, k["brass"])
        plates.finish(parent=b)
        _loft("standing collar", b, self.lacquer, (
            (1.097, .097, .116, 0), (1.126, .081, .087, 0), (1.147, .073, .078, 0)))

    def _hat(self, m):
        h, k = self.hat_pivot, self.kit
        _loft("iron war hat", h, self.iron, (
            (.119, .169, .156, -.007), (.128, .17, .158, -.007),
            (.151, .119, .112, -.006), (.185, .099, .09, -.006),
            (.228, .052, .05, -.008), (.249, .019, .018, -.008)),
            lambda x, y, z, a: (x, y, z+.092*x), 48)
        _loft("gilt rim", h, k["brass"], (
            (.118, .17, .157, -.007), (.127, .173, .16, -.007)),
            lambda x, y, z, a: (x, y, z+.092*x), 48)
        _loft("hat cord", h, m["team"], (
            (.148, .13, .122, -.007), (.173, .112, .104, -.007)))
        tuft = MeshBuilder("horsehair tassel")
        for i in range(13):
            a = math.tau*i/13
            tuft.tube([(-.008, 0, .248), (-.06, .03*math.sin(a), .314+.034*math.cos(a)),
                       (-.155, .04*math.sin(a), .303+.038*math.cos(a)),
                       (-.242+.045*math.cos(a), .033*math.sin(a), .212+.045*math.cos(a))],
                      .016, self.lacquer, radius_end=.006)
        tuft.finish(parent=h)
        cylinder(.031, .054, (-.008, 0, .252), k["brass"], radius_top=.023, parent=h)

    def _tool(self, m):
        self.tool = []
        k = self.kit
        self.weapon = w = empty("repeating crossbow", parent=self.body)
        for elbow in self.elbows:
            _loft("wrist guard", elbow, self.iron, (
                (-.204, .029, .026, .002), (-.121, .039, .036, .003),
                (-.058, .047, .041, .004)))
            ring(.031, .006, (0, 0, -.19), k["brass"], parent=elbow)
        stock = MeshBuilder("crossbow stock")
        stock.loft([[(x, y, h) for y, h in ((d, z), (d, .023), (-d, .023), (-d, z))]
                    for x, d, z in ((.083, .035, -.067), (.16, .026, -.041),
                                    (.41, .031, -.032), (.593, .026, -.021))], k["bow"])
        stock.box((.095, 0, -.022), (.024, .076, .096), self.iron)
        stock.box((.55, 0, .004), (.063, .084, .064), k["brass"])
        stock.box((.351, 0, -.043), (.145, .06, .042), k["strap"])
        stock.finish(parent=w)

        # The magazine slides on the top rail. Paired uprights straddle its
        # sides, with the grip spanning them and the pivot through the stock.
        self.magazine = empty("bolt magazine", parent=w)
        mag = MeshBuilder("lacquer bolt box")
        for side in (-1, 1):
            y = .041*side
            mag.box((0, y, .118), (.247, .014, .15), self.lacquer)
            for x in (-.105, .105):
                mag.box((x, y, .118), (.017, .024, .153), k["brass"])
            mag.box((0, y, .19), (.259, .022, .02), self.iron)
            mag.box((0, y, .057), (.255, .022, .017), k["brass"])
        for z in (.093, .115, .137, .159, .181):
            mag.tube([(-.123, 0, z), (.125, 0, z)], .011, k["bow"])
            mag.tube([(.11, 0, z), (.146, 0, z)], .012, k["steel"], radius_end=.001)
        mag.finish(parent=self.magazine)
        self.lever = empty("cocking lever", (.283, 0, -.01), parent=w)
        lever = MeshBuilder("paired levers")
        for side in (-1, 1):
            lever.box((0, side*.067, .14), (.033, .024, .296), k["strap"])
        for z, width, mat in ((0, .094, k["brass"]), (.155, .085, k["brass"]), (.27, .126, k["bow"])):
            lever.tube([(0, -width, z), (0, width, z)], .017, mat)
        lever.finish(parent=self.lever)

        self.prods = []
        for side in (-1, 1):
            arm = empty("crossbow limb", (.552, 0, .034), parent=w)
            prod = MeshBuilder("horn and sinew")
            prod.tube([(0, 0, 0), (-.021, .16*side, 0), (-.081, .31*side, 0),
                       (-.147, .372*side, 0), (-.127, .426*side, 0)],
                      .026, self.iron, radius_end=.014)
            prod.tube([(-.147, .372*side, 0), (-.127, .426*side, 0)],
                      .018, k["brass"], radius_end=.012)
            prod.finish(parent=arm)
            self.prods.append((arm, side, rod(.005, k["string"], parent=w)))
        quarrel = MeshBuilder("quarrel")
        quarrel.tube([(0, 0, 0), (.27, 0, 0)], .008, k["linen"])
        quarrel.tube([(.247, 0, 0), (.286, 0, 0)], .014, k["steel"], radius_end=.001)
        self.bolt = quarrel.finish(parent=w)

    def _pump(self, butt, pitch, yaw, stroke, caught, firing=False):
        self._hold(self.weapon, self._local(butt), (0, pitch, yaw))
        frame = self.body.matrix_basis @ self.weapon.matrix_basis
        self.lever.rotation_euler.y = .57 - 1.14*stroke
        self.magazine.location.x = .283 + .155*math.sin(self.lever.rotation_euler.y)
        # The catch moves with the magazine. Swing each limb just far
        # enough to keep the cord taut at its resting length.
        travel = .283 + .155*math.sin(.57) - self.magazine.location.x if caught else 0
        nock = Vector((.425-travel, 0, .034))
        span = .552-nock.x
        along = (.127**2 + span**2)/(2*span)
        bend = math.asin(along/math.hypot(.127, .426)) - math.atan2(.127, .426)
        for arm, side, cord in self.prods:
            arm.rotation_euler.z = side*bend
            stretch(cord, arm.matrix_basis @ Vector((-.127, side*.426, 0)), nock)
        self.bolt.hide_render = not caught
        self.bolt.location = nock
        grip = self.lever.matrix_basis @ Vector((0, -.098 if firing else -.077, .27))
        stock = frame @ Vector((.311, .018, -.077))
        if firing:
            axes = self.weapon.matrix_basis.to_3x3().col
            self._ik(-1, frame @ grip, (.01, -.33, .72), axes[1])
            self._ik(1, stock, (.5, .13, .55), axes[0])
        else:
            self._ik(-1, frame @ grip, (.025, -.515, .893))
            self._ik(1, stock, (.01, .329, .56))

    def _carry(self, walk, s):
        if walk:
            self._pump((.151, -.228, .785+.023*s), -.276+.071*s, 1.04+.07*s, .47, False)
        else:
            self._pump((.145, -.233, .792+.009*s), -.356-.029*s, .94, .35, False)

    def _shoot(self, t):
        # Let the prod snap open as the client releases the bolt. Rock
        # forward over the box to scoop the cord, then draw the lever back
        # with the shoulder while the stock comes back up to the target.
        k = army._melee_keys([
            (0,     dict(body=(.616, .158, -.48, .045, .027), pump=(.135, .908, -.066, .064, 1))),
            (2/18,  dict(body=(.611, .112, -.51, .029, .016), pump=(.115, .934, -.153, .055, .992))),
            (4/18,  dict(body=(.602, .124, -.46, .059, .013), pump=(.119, .885, -.138, .066, .933))),
            (7/18,  dict(body=(.585, .215, -.25, .131, .032), pump=(.127, .841, -.098, .135, .502))),
            (10/18, dict(body=(.566, .296, -.10, .167, .056), pump=(.147, .824, .047, .141, 0))),
            (11/18, dict(body=(.568, .289, -.12, .153, .055), pump=(.15, .824, .054, .122, .041))),
            (14/18, dict(body=(.593, .194, -.39, .085, .041), pump=(.141, .872, -.023, .085, .654))),
            (16/18, dict(body=(.612, .159, -.47, .05, .029), pump=(.136, .902, -.063, .065, .956))),
            (17/18, dict(body=(.615, .161, -.478, .046, .028), pump=(.135, .907, -.065, .064, 1))),
        ], t)
        self._brace(*k["body"])
        x, z, pitch, yaw, stroke = k["pump"]
        self._pump((x, -.128, z), pitch, yaw, stroke, t >= 10/18, firing=True)


class Streltsy(era_people.costume(_Marksman, "archer_streltsy")):
    """A matchlock braced in the crook of a planted crescent axe."""

    MUZZLE = 1.31
    FORK = Vector((.466, -.222, 1.055))

    def _torso(self, m):
        b, k = self.body, self.kit
        _loft("kaftan", b, m["team"], (
            (.73, .13, .152, 0), (.818, .124, .143, .004),
            (.93, .131, .158, .009), (1.021, .126, .179, .01),
            (1.079, .107, .165, 0), (1.11, .076, .104, 0),
            (1.15, .074, .079, 0)), _pleats, 40)
        self._belt(m)
        cord = MeshBuilder("gold braid")
        for i, x in enumerate((.126, .134, .14, .141, .135, .122)):
            z = .825+.046*i
            span = .084+.005*i
            for side in (-1, 1):
                cord.tube([(x-.025*u*u, side*u*span, z+.012*u*u) for u in (0, .25, .5, .75, 1)],
                          .007, m["gold"])
                sphere(.011, (x-.026, side*span, z+.012), k["brass"], parent=b)
            sphere(.012, (x+.005, 0, z), m["gold"], parent=b)
        cord.finish(parent=b)
        _loft("sable collar", b, k["fur"], (
            (1.087, .112, .143, 0), (1.124, .095, .107, 0), (1.151, .086, .085, 0)))
        box((.082, .097, .113), (-.087, -.138, .727), k["strap"], parent=b)
        sphere(.016, (-.088, -.187, .739), k["brass"], parent=b)

        # Split up to the waist. Each half follows one thigh below the
        # belt, including the kick back in the run and the seated row.
        self.tails = []
        for side in (-1, 1):
            tail = MeshBuilder("split coat")
            rows = []
            for z, rx, ry in ((.283, .207, .224), (.302, .202, .223),
                              (.39, .189, .22), (.53, .171, .202), (.63, .158, .182),
                              (.69, .148, .169), (.766, .126, .149)):
                row = []
                for j in range(25):
                    a = math.pi*j/24
                    flute = .015*math.sin(6*a+z)**2*(.76-z)
                    row.append(((rx+flute)*math.cos(a), side*(ry+flute)*math.sin(a), z))
                rows.append(row)
            for j in range(24):
                tail.loft([[(x*.956, y*.956, z) for x, y, z in row[j:j+2]]
                           + list(reversed(row[j:j+2])) for row in rows], m["team"], smooth=True)
            tail.tube(rows[1], .008, k["brass"])
            tail.tube([row[0] for row in rows], .009, k["strap"])
            mesh = tail.finish(parent=b).data
            hip = Vector((0, side*self.HIP_Y, self.HIP_Z))
            self.tails.append((mesh, [(v.co.copy(), v.co-hip, army._smooth((.762-v.co.z)/.24))
                                      for v in mesh.vertices]))

    def _hat(self, m):
        h, k = self.hat_pivot, self.kit
        _beard(self.head, self.hair, .079)
        _loft("cloth cap", h, m["team"], (
            (.117, .111, .096, -.01), (.177, .102, .088, -.012),
            (.235, .09, .081, -.028), (.287, .06, .054, -.052),
            (.312, .022, .019, -.071)), _pleats, 36)
        _loft("fur brim", h, k["fur"], (
            (.105, .111, .102, -.007), (.121, .125, .109, -.007),
            (.153, .126, .11, -.011), (.186, .119, .106, -.013),
            (.196, .108, .097, -.014)),
            lambda x, y, z, a: (x, y, z+.175*x+.004*math.sin(18*a)), 54)
        for i in range(27):
            a = math.tau*i/27
            sphere(.018, (.111*math.cos(a)-.012, .098*math.sin(a), .15+.019*math.cos(a)),
                   k["fur"], scale=(1, 1, 2.16+.36*math.cos(6*a)), subdiv=1, parent=h)
        sphere(.019, (-.07, 0, .311), k["brass"], parent=h)
        sphere(.018, (.113, 0, .174), m["gold"], scale=(.6, 1., 1.58), parent=h)

    def _tool(self, m):
        self.tool = []
        k = self.kit
        for elbow, knee in zip(self.elbows, self.knees):
            _loft("coat sleeve", elbow, m["team"], (
                (-.205, .034, .032, 0), (-.174, .042, .04, 0),
                (-.124, .049, .044, 0), (-.067, .055, .05, 0), (-.008, .049, .046, 0)))
            ring(.034, .005, (0, 0, -.19), k["brass"], parent=elbow)
            _loft("high boot", knee, self.ink, (
                (-.301, .043, .04, 0), (-.198, .056, .05, -.009),
                (-.131, .067, .062, -.01), (-.073, .067, .063, -.006)))
            ring(.064, .007, (-.007, 0, -.08), k["strap"], parent=knee)

        self.weapon = empty("musket and rest", parent=self.body)
        self.axe = empty("bardiche", parent=self.weapon)
        self.gun = empty("matchlock", parent=self.weapon)
        self._bardiche(m)
        self._matchlock(m)

    def _bardiche(self, m):
        k = self.kit
        axe = MeshBuilder("crescent blade")
        axe.tube([(0, 0, 0), (0, 0, 1.07)], .017, k["bow"], radius_end=.023)
        axe.tube([(0, 0, .991), (0, -.125, .991), (0, -.139, 1.045)], .016, k["steel"])
        axe.tube([(0, 0, .986), (0, 0, 1.083)], .026, k["steel"])
        profile = ((.821, .005, .031), (.855, .046, .097), (.921, .083, .164),
                   (.983, .038, .196), (1.044, .004, .213), (1.102, .066, .214),
                   (1.201, .129, .193), (1.329, .142, .147))
        axe.loft([[(-.014, y, z), (.014, y, z), (.008, edge-.009, z), (-.008, edge-.009, z)]
                  for z, y, edge in profile], k["steel"])
        axe.loft([[(-.009, edge-.01, z), (.009, edge-.01, z), (0, edge+.014, z)]
                  for z, y, edge in profile], k["edge"])
        axe.tube([(.014, y+.009, z) for z, y, edge in profile], .005, k["brass"])
        axe.finish(parent=self.axe)
        for z in (.054, .669, .817, 1.006):
            ring(.021, .005, (0, 0, z), k["brass"], parent=self.axe)

    def _matchlock(self, m):
        k, g = self.kit, self.gun
        iron = paint("browned iron", (.32, .284, .266), (.094, .087, .085), metallic=.69)
        walnut = paint("walnut wood", (.56, .251, .095), (.263, .088, .035), scale=14)
        stock = MeshBuilder("walnut stock and lock")
        stock.loft([[(x, d, z), (x, d, top), (x, -d, top), (x, -d, z)]
                    for x, d, z, top in ((0, .023, -.119, -.025), (.08, .024, -.103, -.017),
                                         (.214, .021, -.061, -.008), (.29, .021, -.05, -.008),
                                         (.42, .024, -.048, -.009), (.956, .016, -.035, -.014),
                                         (1.198, .014, -.032, -.014))], walnut)
        stock.box((.009, 0, -.072), (.019, .053, .103), k["brass"])
        stock.tube([(.301, 0, 0), (self.MUZZLE, 0, 0)], .021, iron, radius_end=.016)
        stock.tube([(.486, 0, -.042), (1.232, 0, -.032)], .006, k["steel"])
        stock.box((.312, -.023, -.02), (.119, .017, .047), k["brass"])
        stock.tube([(.215, 0, -.045), (.229, 0, -.083), (.293, 0, -.077), (.31, 0, -.042)],
                   .006, iron)
        stock.finish(parent=g)
        for x, z, radius in ((.469, -.012, .036), (.837, -.012, .029),
                              (1.173, -.01, .027), (1.299, 0, .018)):
            ring(radius, .006, (x, 0, z), k["brass"], rot=(0, math.pi/2, 0), parent=g)
        self.match = empty("serpentine", (.279, -.038, -.011), parent=g)
        lock = MeshBuilder("slow match")
        lock.tube([(0, 0, 0), (.032, 0, .026), (.009, 0, .068)], .008, iron)
        lock.tube([(-.047, 0, .092), (.012, 0, .059), (.047, 0, .059)], .006, k["linen"])
        lock.finish(parent=self.match)
        self.flash = _muzzle_flash(g, (self.MUZZLE, 0, 0))
        smoke = paint("powder smoke", (.81, .79, .71), (.47, .458, .444), scale=5)
        self.smoke = empty("black powder smoke", parent=self.weapon)
        for i in range(6):
            sphere(.045+.005*i, (.049*i, .032*math.sin(i*2), .045*math.cos(i)), smoke,
                   subdiv=2, parent=self.smoke)
        _no_shadow(self.smoke)

    def pose(self, anim, t):
        super().pose(anim, t)
        inv = self.body.matrix_basis.inverted()
        for leg, (mesh, rest) in zip(self.legs, self.tails):
            frame = inv @ leg.matrix_basis
            for v, (p, offset, weight) in zip(mesh.vertices, rest):
                v.co = p.lerp(frame @ offset, weight)
            mesh.update()

    def _carry(self, walk, s):
        # At rest the butt and the heel touch the ground. Lift both clear
        # for the run, swinging the long weapons in opposite phases.
        if walk:
            gun, pitch = (.141-.103*s, -.32, .807+.035*s), -1.04-.083*s
            axe, slope = (.124+.108*s, .319, .824-.028*s), .241+.09*s
        else:
            gun, pitch = (.11, -.289, .739+.006*s), -1.512+.017*s
            axe, slope = (.11, .253, .777+.004*s), .064-.015*s
        for prop, hand, side, angle, along in (
            (self.gun, gun, -1, pitch, (.69, 0, .014)),
            (self.axe, axe, 1, slope, (-.014, 0, .737)),
        ):
            grip = self._ik(side, hand, (-.174, .46*side, .796))
            prop.rotation_euler = self._turn((0, angle, 0))
            prop.location = grip - prop.rotation_euler.to_matrix() @ Vector(along)
        self.match.rotation_euler.y = 0
        _show(self.flash, False)
        _show(self.smoke, False)

    def _shoot(self, t):
        # The first kick compresses the shoulder. Set the barrel back in
        # the crook, lower the stock to reset the match, then sight again.
        k = army._melee_keys([
            (0,     dict(body=(.582, .251, -.64, .124, .052), gun=(-.027, .374, 0, .82))),
            (1/18,  dict(body=(.586, .203, -.67, .093, .048), gun=(-.112, .423, .075, .82))),
            (2/18,  dict(body=(.595, .155, -.69, .065, .035), gun=(-.173, .437, .105, .791))),
            (4/18,  dict(body=(.601, .137, -.69, .097, .025), gun=(-.151, .411, .041, .668))),
            (6/18,  dict(body=(.596, .182, -.66, .135, .033), gun=(-.117, .388, 0, .31))),
            (9/18,  dict(body=(.612, .167, -.59, .198, .041), gun=(-.289, .36, 0, 0))),
            (11/18, dict(body=(.615, .159, -.585, .184, .04), gun=(-.282, .357, 0, 0))),
            (14/18, dict(body=(.591, .216, -.616, .146, .046), gun=(-.087, .37, 0, .056))),
            (16/18, dict(body=(.583, .248, -.636, .127, .051), gun=(-.033, .373, 0, .135))),
            (17/18, dict(body=(.582, .253, -.641, .124, .052), gun=(-.027, .374, 0, .199))),
        ], t)
        self._brace(*k["body"])
        self._hold(self.axe, self._local(self.FORK-Vector((0, -.06, 1.055))), (0, 0, 0))
        haft = self.body.matrix_basis @ self.axe.matrix_basis
        self._ik(1, haft @ Vector((-.01, .006, .799)), (.17, .33, .66),
                 self.axe.matrix_basis.to_3x3().col[2])
        pitch, slide, lift, match = k["gun"]
        butt = self.FORK + Vector((-slide*math.cos(pitch), 0, slide*math.sin(pitch)+lift))
        self._hold(self.gun, self._local(butt), (0, pitch, 0))
        stock = self.body.matrix_basis @ self.gun.matrix_basis
        # Wrap the fingers down the trigger guard as the gun tips up.
        self._ik(-1, stock @ Vector((.242, -.041, -.055)), (.16, -.65, .78),
                 self.gun.matrix_basis.to_3x3().col[2])
        self.match.rotation_euler.y = match
        _show(self.flash, t < 1/18)
        _show(self.smoke, 1/18 <= t < 8/18)
        # Drift from the muzzle at ignition, independent of the recoiling barrel.
        age = 18*t
        muzzle = self.FORK + Euler((0, -.027, 0)).to_matrix() @ Vector((self.MUZZLE-.374, 0, 0))
        self._hold(self.smoke, self._local(muzzle + Vector((age*.025, age*.008, age*.036))), (0, -.29, 0))
        self.smoke.scale = (.48+.131*age,)*3
