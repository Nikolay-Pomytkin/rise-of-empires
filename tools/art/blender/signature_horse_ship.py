"""France's Gendarme and Korea's Turtle Ship. Both face down +X."""

from math import acos, atan2, cos, pi, sin, tau

from mathutils import Vector

import army
import era_people
from citizen_sculpt import _loft
from kit import MeshBuilder, cylinder, empty, paint, ring, solid_emission, sphere, tint
from models import Hull, M, Oar, boat_mats, rod, stretch, wake, water_cut
from siege import _keyframes
from woodcutting import palm_offset


class _Pennon:
    """A split silk flag. Both tongues and the gold binding share the wind."""

    def __init__(self, parent, at, length, height, cloth, trim):
        mesh = MeshBuilder("forked silk")
        for side in (-1, 1):
            cloth_rows, edge = [], []
            for i in range(13):
                u = i / 12
                x = -length * u
                z = -height / 2
                hem = z + side * height * (.5 - .08 * u)
                cut = z + side * height * (.41 * max(0., (u - .66) / .34) + .001)
                cloth_rows.append([(x, -.005, hem), (x, .005, hem),
                                   (x, .005, cut), (x, -.005, cut)])
                edge.append((x, 0, hem))
            mesh.loft(cloth_rows, cloth, smooth=True)
            mesh.tube(edge, .009, trim, radius_end=.005, sides=5)
        self.flag = mesh.finish(parent=parent, loc=at)
        self.rest = [(v.co.copy(), -v.co.x / length) for v in self.flag.data.vertices]
        self.length = length

    def fly(self, t, speed, slope):
        for v, (p, u) in zip(self.flag.data.vertices, self.rest):
            wave = tau * (t - .95 * u)
            v.co = p + self.length * u * Vector((
                .055 * sin(wave)**2, speed * sin(wave), slope + .076 * cos(wave)))
        self.flag.data.update()


class TurtleShip:
    """The dragon's open jaws house the bow gun. The oars run under the guns."""

    def __init__(self):
        m = M()
        bm = boat_mats(m)
        team, gold = m["team"], m["gold"]
        pine = paint("Korean pine plank", (.57, .275, .095), (.22, .083, .031), scale=14)
        iron = paint("blue iron", (.23, .34, .40), (.09, .13, .18), roughness=.47, metallic=.52)
        bm["hull"] = [pine, tint(pine, .72), tint(pine, 1.22)]
        self.root = empty("turtle ship")
        f = self.float = empty("float", parent=self.root)
        hull = Hull(2.22, .81, .29, rise=(.052, .062), transom=.68, rake=(.91, .85),
                    floor=.2, wall=.03, x0=-.065, n=36)
        _, foam = hull.build(m, bm, parent=f, strakes=4, cap=bm["tar"], stem=False)
        foam.parent = self.root
        water_cut(parent=self.root)
        self.wake = wake(hull, bm["foam"], parent=self.root, bow=.65, stern=.44,
                         spread=.19, width=.065)
        self._shell(hull, pine, iron, team, gold, bm["tar"])
        self._dragon(m, gold, bm["tar"])
        # Keep the roof exposed. Command flags stream over the stern.
        self.flags = []
        for x, z, length, height in ((-.48, 1.43, .63, .32), (-1., .94, .43, .19)):
            cylinder(.022, z-.4, (x, 0, (z+.4)/2), pine, radius_top=.014, parent=f)
            sphere(.034, (x, 0, z+.012), gold, parent=f)
            self.flags.append(_Pennon(f, (x, 0, z-.022), length, height, team, gold))
        self.oars = []
        for side in (-1, 1):
            for i in range(7):
                x = .663 - .24*i
                y = side * (hull.half(x) - .008)
                lock = (x, y, .174)
                sphere(.041, lock, bm["tar"], scale=(1.2, .52, .96), parent=f)
                oar = Oar(m, lock, side, .83, .07, blade=(.195, .084), r=.016,
                          parent=f, wood=bm["deck"], blade_mat=pine)
                self.oars.append((oar, i))

    def _shell(self, hull, pine, iron, team, gold, tar):
        """A flared timber casemate, curved eaves and a ridge of team lacquer."""
        mesh = MeshBuilder("gun deck and turtle shell")

        def width(x):
            return hull.half(x) + .043

        def arch(x, v):
            # v follows the arc from -1 at the starboard eave to 1 at port.
            end = abs((x + .095) / .975)**3
            return Vector((x, width(x) * sin(1.49*v),
                           .482 + (.282 - .234*end) * cos(1.49*v) + .015*end))

        xs = [-1.07 + 1.95*i/24 for i in range(25)]
        for lo, hi, overhang, mat in ((.254, .309, -.014, pine), (.309, .46, 0, team),
                                      (.46, .482, .018, gold), (.482, .502, .024, tar)):
            mesh.loft([[(x, side * (width(x)+overhang), z)
                        for side, z in ((1, lo), (1, hi), (-1, hi), (-1, lo))]
                       for x in xs], mat)
        for side in (-1, 1):
            for x in (-.82, -.54, -.26, .02, .30, .58, .79):
                # Dark square ports and protruding bronze-ringed muzzles.
                y = side * width(x)
                mesh.box((x, y, .385), (.119, .071, .104), tar)
                mesh.tube([(x, y, .385), (x, y+side*.079, .385)], .037, iron)
                mesh.tube([(x, y+side*.061, .385), (x, y+side*.08, .385)], .04, gold)
                mesh.tube([(x, y+side*.08, .385), (x, y+side*.083, .385)], .027, tar)

        # The dark backing shows through the joints between armoured plates.
        mesh.loft([[arch(x, j/10) for j in range(-10, 11)] for x in xs], tar)
        for side in (-1, 1):
            mesh.tube([arch(x, .165*side) + Vector((0, 0, .016)) for x in xs], .013, gold)
        for j, (a, b) in enumerate(zip((-1, -.6, -.165, .165, .6), (-.6, -.165, .165, .6, 1))):
            for i in range(8):
                x = -1.07 + 1.95*(i+.5)/8
                plate = team if j == 2 else tint(iron, (1., .86, 1.12)[(i+2*j) % 3])
                rings = []
                for dx, inset in ((-.117, .06), (-.085, .01), (.085, .01), (.117, .06)):
                    edge = [arch(x+dx, v) for v in (a+inset, (a+b)/2, b-inset)]
                    rings.append([p + Vector((0, 0, .019)) for p in edge] +
                                 [p - Vector((0, 0, .01)) for p in reversed(edge)])
                mesh.loft(rings, plate)
                if j != 2 and (i+j) % 2 == 0:
                    v = (a+b)/2
                    base = arch(x, v)
                    direction = Vector((.02*x, .091*v, .119))
                    mesh.tube([base, base + direction*.32], .043, tar, radius_end=.034)
                    mesh.tube([base + direction*.26, base + direction], .034,
                              tint(iron, 2.1), radius_end=.002, sides=6, smooth=False)
        mesh.finish(parent=self.float)

    def _dragon(self, m, gold, dark):
        """Gilded carving with a jade mane, swept horns and a vermilion jaw."""
        f = self.float
        jade = paint("dragon mane", (.085, .34, .26), (.026, .11, .09))
        mesh = MeshBuilder("dragon prow")
        mesh.tube([(.81, 0, .32), (.97, 0, .458), (1., 0, .65), (1.1, 0, .727)],
                  .167, gold, radius_end=.126, sides=12)
        mesh.tube([(1.11, 0, .693), (1.315, 0, .693)], .055, dark)
        mesh.tube([(1.275, 0, .693), (1.309, 0, .693)], .064, gold)
        mesh.tube([(1.04, 0, .648), (1.21, 0, .594), (1.31, 0, .617)], .067,
                  m["lacquer"], radius_end=.027)
        for side in (-1, 1):
            for i in range(4):
                x, z = .926 + i*.046, .535 + i*.092
                mesh.tube([(x, side*.071, z), (x-.13, side*.133, z+.088),
                           (x-.21, side*.156, z+.072)], .061, jade, radius_end=.005)
            mesh.tube([(1.083, side*.064, .832), (.938, side*.108, .952),
                       (.836, side*.13, 1.01)], .037, m["straw"], radius_end=.003)
            mesh.tube([(1.25, side*.063, .755), (1.216, side*.17, .695),
                       (1.088, side*.211, .666), (1.007, side*.218, .713)],
                      .016, gold, radius_end=.005)
            mesh.tube([(1.28, side*.058, .748), (1.263, side*.062, .674)],
                      .017, m["paper"], radius_end=.002)
            sphere(.036, (1.172, side*.11, .811), dark, parent=f)
            sphere(.018, (1.194, side*.13, .811), m["paper"], parent=f)
            sphere(.016, (1.326, side*.05, .819), dark, parent=f)
        mesh.finish(parent=f)
        sphere(.149, (1.089, 0, .774), gold, scale=(1.1, .94, .91), parent=f)
        sphere(.096, (1.251, 0, .788), gold, scale=(1.19, 1, .68), parent=f)
        self.flash = empty("bow gun", (1.32, 0, .693), parent=f)
        fire = MeshBuilder("powder flash")
        orange = solid_emission("dragon fire", (4., .45, .026))
        hot = solid_emission("dragon spark", (7., 4., 1.3))
        fire.tube([(0, 0, 0), (.125, 0, 0), (.332, 0, .023)], .072, hot, radius_end=.003)
        for side in (-1, 1):
            fire.tube([(.021, 0, 0), (.19, .043*side, .116*side)], .063, orange, radius_end=.004)
        fire.finish(parent=self.flash)

    def face(self, direction):
        self.root.rotation_euler.z = direction*pi/4

    def pose(self, anim, t):
        sailing = anim == "sail"
        firing = anim == "attack"
        p = tau*t
        # The bow lifts on the blast, dips a little past level and settles.
        kick = _keyframes([(0., 0.), (.14, 1.), (.41, -.24), (.61, .06), (.81, 0.)], t) if firing else 0.
        self.float.location = (-.075*kick, 0, .012*sin(p-.8))
        self.float.rotation_euler = (.018*sin(p+.42), -.019*cos(p)-.055*kick, 0)
        self.wake.hide_render = not sailing
        army._show(self.flash, firing and t < .125)
        self.flash.scale = (1. - .8*min(1., t/.125),) * 3
        for i, flag in enumerate(self.flags):
            flag.fly(t+.29*i, .13 if sailing else .21, .023 if sailing else -.13)
        for oar, i in self.oars:
            # The catch travels aft. Turn each blade flat as it clears the
            # water and square it again just before the next pull.
            phase = p - .181*i
            if sailing:
                depth = army._smooth(.5 + 1.68*sin(phase))
                oar.pose(-.51*cos(phase), .04+.31*depth, 1.-depth)
            else:
                oar.pose(.34+.046*cos(phase), .135+.03*sin(phase-.45), .85)


class _Charger(army.Horse):
    """A bay under steel and silk. The reins end together at the left fist."""

    def __init__(self, parent, rider):
        super().__init__(parent=parent, saddle=False, blaze=False)
        self.rider = rider
        self.dress_for_travel()
        self.reins = [rod(.008, self.k["strap"], parent=self.body) for _ in (-1, 1)]
        self._caparison(M()["team"])
        self._barding()
        self.parts = [self.root, *self.root.children_recursive]

    def _caparison(self, team):
        k = self.k
        # Draw one continuous cloth over the back, with five scallops on
        # each flank. The braid follows the folds all the way to the hem.
        mesh = MeshBuilder("scalloped caparison")
        rows, braid = [], []
        for i in range(61):
            u = i/60
            a = 2*u-1
            x = -.592 + 1.132*u
            w = .246 - .135*a**6
            top = 1.085 - .164*a**8
            hem = .526 + .08*a*a - .098*abs(sin(5*pi*u))
            folds = .016*cos(20*pi*u)
            side = [(w+folds, hem), (w+folds, hem+.073), (w+.38*folds, .817)]
            back = [(w*sin(j*pi/16), .817+(top-.817)*cos(j*pi/16)) for j in range(7, -8, -1)]
            outer = side + back + [(-y, z) for y, z in reversed(side)]
            rows.append([(x, y, z) for y, z in outer] +
                        [(x, .943*y, z-.012) for y, z in reversed(outer)])
            braid.append((x, w+folds, hem))
        mesh.loft(rows, team, smooth=True)
        for sign in (-1, 1):
            mesh.tube([(x, sign*y, z) for x, y, z in braid], .014, k["brass"])
            mesh.tube([(x, sign*y, z+.042) for x, y, z in braid], .008, k["linen"])
            # Embroidered lily on the free quarter behind the rider.
            y = sign*.258
            mesh.tube([(-.36, y, .656), (-.36, y, .82), (-.36, y, .89)],
                      .026, k["brass"], radius_end=.002)
            for dx in (-1, 1):
                mesh.tube([(-.36, y, .712), (-.36+.046*dx, y, .794),
                           (-.36+.078*dx, y, .768), (-.36+.058*dx, y, .741)],
                          .018, k["brass"], radius_end=.006)
            mesh.box((-.36, y, .706), (.088, .014, .018), k["brass"])
        mesh.finish(parent=self.body)
        sphere(.16, (-.049, 0, 1.067), k["saddle"], scale=(1.35, 1.01, .32), parent=self.body)
        sphere(.072, (-.225, 0, 1.11), k["steel"], scale=(.52, 1.68, 1), parent=self.body)

    def _barding(self):
        k = self.k
        # A fan of fluted steel sweeps over the chest and shoulders.
        mesh = MeshBuilder("fluted peytral")
        rims = []
        for z, rx, ry in ((.687, .263, .274), (.74, .282, .281),
                          (.87, .31, .273), (.969, .247, .229), (1.05, .157, .168)):
            rim = []
            for i in range(41):
                a = 1.89*(i/20-1)
                flute = 1 + .028*cos(i*pi/2)
                rim.append((.29 + rx*flute*cos(a), ry*flute*sin(a), z-.038*cos(a)))
            rims.append(rim)
        mesh.loft(rims, k["steel"])
        for rim in (rims[0], rims[-1]):
            mesh.tube(rim, .014, k["brass"])
        mesh.finish(parent=self.body)

        # The crinet turns with the neck. The chamfron has a raised midrib
        # and cutaway sides so the eyes and muzzle remain visible.
        mesh = MeshBuilder("neck lames")
        for i in range(4):
            u = i/4
            x, z = .015+.226*u, .021+.338*u
            a, b = (x, 0, z), (x+.061, 0, z+.093)
            mesh.tube([a, b], .157-.049*u, k["steel"], radius_end=.14-.048*u, sides=14)
            mesh.tube([a, (x+.011, 0, z+.016)], .162-.049*u, k["brass"], sides=14)
        mesh.finish(parent=self.neck)
        mesh = MeshBuilder("chamfron")
        ribs = []
        for x, z, width, height in ((.002, .008, .073, .103), (.069, -.044, .049, .099),
                                    (.125, -.093, .068, .086), (.198, -.153, .056, .069)):
            rib = []
            for j in range(-6, 7):
                u = j/6
                h = height*(1.-.63*u*u) + .007*cos(j*pi/2)
                rib.append((x+.618*h, width*u, z+.786*h))
            ribs.append(rib)
        mesh.loft(ribs, k["steel"])
        for j in (0, 6, -1):
            mesh.tube([rib[j] for rib in ribs], .008, k["brass"])
        mesh.tube(ribs[-1], .009, k["brass"])
        mesh.tube([ribs[1][6], (.217, 0, .112)], .024, k["edge"], radius_end=.001)
        mesh.finish(parent=self.head)

    def place_reins(self):
        # Local matrices also work while falls.py bends the rider out of
        # the saddle and before heading_grid has evaluated the new pose.
        r = self.rider
        hand = (r.root.matrix_basis @ r.body.matrix_basis @ r.arms[1].matrix_basis
                @ r.elbows[1].matrix_basis @ Vector((0, 0, -r.LOWER)))
        poll = self.neck.matrix_basis @ self.head.matrix_basis
        for side, rein in zip((-1, 1), self.reins):
            stretch(rein, poll @ Vector((.20, .059*side, -.17)), hand)

    def _hoof(self, i, inverse, dx, lift):
        """Solve the knee or hock against a target in the ground plane."""
        up, low, front, _ = self.legs[i]
        tip = Vector((.035, 0, -.36 if front else -.4))
        neutral = up.location + low.location + tip
        a, b = low.location.length, tip.length
        rest = atan2(-low.location.x, -low.location.z)
        # The first solution gives the hoof angle. Raise the pivot enough
        # to plant the edge of the tilted sole, keeping its path in X.
        sole = 0.
        for _ in range(2):
            target = inverse @ (neutral + Vector((dx, 0, lift+sole))) - up.location
            bend = acos(army._clamp((target.length_squared-a*a-b*b)/(2*a*b), -1., 1.))
            if not front:
                bend = -bend
            hip = atan2(-target.x, -target.z) - atan2(b*sin(bend), a+b*cos(bend))
            upper = hip-rest
            lower = bend + rest - atan2(-tip.x, -tip.z)
            sole = .042*abs(sin(self.body.rotation_euler.y+upper+lower))
        self._leg(i, upper, lower)

    def _trot(self, t):
        """Four-beat gallop, followed by a collected moment of suspension."""
        phase = tau*(t-.31)
        pitch = .102*sin(phase)
        self.body.rotation_euler = (0, pitch, 0)
        self.body.location = (-.7*sin(pitch), 0, -.071-.051*cos(phase))
        self.neck.rotation_euler = (0, .131-.1*cos(phase-.56), 0)
        self.head.rotation_euler = (0, -.077*sin(phase-.61), 0)
        self.tail.rotation_euler = (0, .601+.19*cos(phase-.78), .186*sin(phase))
        inverse = self.body.matrix_basis.inverted()
        travel, stance = Gendarme.stride_tiles/.85, .185
        for i, (_, _, front, side) in enumerate(self.legs):
            u = (t - (.342 if front else 0.) - (.145 if side == 1 else 0.)) % 1.
            # While grounded a hoof travels back exactly as fast as the map.
            # Blend the stride back in during recovery, lifting the toe first.
            w = max(0., (u-stance)/(1.-stance))
            x = travel*(stance/2-u + army._smooth(w))
            z = (.284 if front else .213) * sin(pi*w)**.78
            self._hoof(i, inverse, x, z)

    def pose(self, anim, t):
        super().pose(anim, t)
        p = tau*t
        if anim == "idle":
            self.neck.rotation_euler.z = .126*sin(p-.6)
            self.head.rotation_euler.z = .083*sin(p-.83)
            self.tail.rotation_euler.x = .236*sin(p)*sin(p/2)**4
        elif anim == "attack":
            # Step into the drive, and brace as the rider frees the point.
            drive = sin(pi*army._clamp((t-.19)/.59, 0, 1))**2
            self.body.location = (.082*drive, 0, -.038*drive)
            self.body.rotation_euler.y = .058*drive
            self.neck.rotation_euler.y = -.173*drive
            self.head.rotation_euler.y = .185*drive
            inverse = self.body.matrix_basis.inverted()
            for i in (0, 2, 3):
                self._hoof(i, inverse, 0, 0)
            self._hoof(1, inverse, .19*drive, .092*sin(pi*drive))


class _Lancer(army._Armed):
    """A closed armet over a ridged breastplate and articulated pauldrons."""

    BUILDS = False
    UPPER = army._Armed.ELBOW

    def _torso(self, m):
        b, k = self.body, self.kit
        _loft("skirt", b, m["team"], (
            (.608, .162, .176, 0), (.676, .142, .171, 0), (.81, .124, .143, 0)))
        _loft("girdle", b, k["strap"], ((.738, .143, .16, 0), (.786, .135, .15, 0)))
        _loft("cuirass", b, k["steel"], (
            (.781, .137, .146, 0), (.829, .128, .144, 0), (.918, .138, .158, .014),
            (.985, .146, .173, .014), (1.065, .121, .197, 0), (1.116, .106, .168, -.009),
            (1.152, .086, .1, -.007)))
        ring(.099, .017, (0, 0, 1.139), k["mail"], parent=b)
        mesh = MeshBuilder("gilt breastplate ridge")
        mesh.tube([(.136, 0, .779), (.129, 0, .829), (.16, 0, .983),
                   (.123, 0, 1.065), (.096, 0, 1.113)], .011, k["brass"])
        mesh.finish(parent=b)

    def _hat(self, m):
        h, k = self.hat_pivot, self.kit
        _loft("armet", h, k["steel"], (
            (-.009, .094, .089, .012), (.031, .116, .102, -.004), (.136, .123, .106, -.012),
            (.193, .109, .097, -.019), (.232, .074, .074, -.023), (.249, .02, .026, -.023)))
        _loft("visor opening", h, k["eye"], (
            (.083, .125, .109, -.002), (.125, .125, .108, -.002)))
        ring(.11, .01, (-.001, 0, .131), k["brass"], parent=h).scale.x = 1.14
        # Folded halves meet in a keel below the eye slit.
        mesh = MeshBuilder("visor")
        mesh.loft([[(x, 0, z), (.043, w, z), (0, w, z), (0, -w, z), (.043, -w, z)]
                   for z, x, w in ((.002, .099, .083), (.066, .169, .102), (.091, .151, .099))],
                  k["edge"])
        for side in (-1, 1):
            sphere(.022, (0, .107*side, .099), k["brass"], parent=h)
            for j in range(3):
                mesh.tube([(.131-.02*j, side*(.022+.016*j), .048),
                           (.143-.02*j, side*(.022+.016*j), .076)], .005, k["eye"], sides=5)
        mesh.finish(parent=h)
        cylinder(.033, .084, (-.048, 0, .252), k["brass"], radius_top=.043, parent=h)
        self.plume = empty("plume", (-.048, 0, .278), parent=h)
        mesh = MeshBuilder("ostrich feathers")
        for i in range(-2, 3):
            mat = k["feather"] if abs(i) == 1 else m["team"]
            rings = []
            for j in range(15):
                u = j/14
                a = 2.79*u
                x = -.165*(1.-cos(a)) + .04*u*i
                z = (.271-.035*abs(i))*sin(a) + .049*u
                radius = .006+.048*sin(pi*u)**.75
                rings.append([(x+radius*cos(a)*cos(v), .052*i*u+.64*radius*sin(v),
                               z+radius*sin(a)*cos(v)) for v in (n*tau/10 for n in range(10))])
            mesh.loft(rings, mat, smooth=True)
        mesh.finish(parent=self.plume)

    def _tool(self, m):
        self.tool = []
        k = self.kit
        for i in range(2):
            arm, elbow = self.arms[i], self.elbows[i]
            _loft("pauldron", arm, k["steel"], (
                (-.131, .092, .091, -.009), (-.054, .111, .107, -.009),
                (.032, .092, .09, -.009), (.074, .044, .049, -.009)))
            ring(.091, .01, (-.009, 0, -.127), k["brass"], parent=arm)
            sphere(.061, (0, 0, 0), k["steel"], parent=elbow)
            _loft("vambrace", elbow, k["steel"], (
                (-.227, .044, .039, 0), (-.164, .037, .036, 0),
                (-.113, .051, .045, 0), (-.041, .054, .046, 0)))
            ring(.043, .007, (0, 0, -.218), k["brass"], parent=elbow)
            sphere(.04, (0, 0, -.25), k["mail"], scale=(1., .77, 1.), parent=elbow)
            knee = self.knees[i]
            sphere(.076, (.026, 0, 0), k["steel"], scale=(.79, .98, 1.08), parent=knee)
            _loft("greave", knee, k["steel"], (
                (-.31, .042, .044, -.006), (-.203, .053, .052, -.008),
                (-.113, .072, .066, -.008), (-.035, .062, .063, 0)))
            sphere(.057, (.065, 0, .027), k["steel"], scale=(1.2, .8, .43), parent=self.ankles[i])

        self.lance = empty("lance in right hand", parent=self.body)
        mesh = MeshBuilder("lance")
        # A stout counterweight and a gilt vamplate behind a tapering stave.
        mesh.tube([(-.512, 0, 0), (.076, 0, 0)], .036, k["strap"], radius_end=.021)
        mesh.tube([(-.548, 0, 0), (-.472, 0, 0)], .041, k["brass"])
        mesh.tube([(.059, 0, 0), (.157, 0, 0)], .093, k["steel"], radius_end=.038, sides=14)
        mesh.tube([(.047, 0, 0), (.067, 0, 0)], .096, k["brass"], sides=14)
        mesh.tube([(.138, 0, 0), (1.359, 0, 0)], .041, m["straw"], radius_end=.016)
        for x, r in ((.14, .044), (.207, .042), (1.269, .024), (1.336, .024)):
            mesh.tube([(x, 0, 0), (x+.041, 0, 0)], r, k["brass"])
        mesh.loft([[(x, 0, w), (x, .48*w, 0), (x, 0, -w), (x, -.48*w, 0)]
                   for x, w in ((1.36, .018), (1.405, .048), (1.581, .002))], k["edge"])
        mesh.finish(parent=self.lance)
        self.pennon = _Pennon(self.lance, (1.31, 0, 0), .531, .217, m["team"], k["brass"])

    def pose(self, anim, t):
        self._straighten()
        super().pose("row" if anim == "row" else "idle", t)
        army._show(self.lance, anim != "row")
        p = tau*t
        self.plume.rotation_euler = (.125*sin(p), .112*cos(p-.8), 0)
        if anim == "row":
            return
        bob = .007*sin(p)
        lean, twist, pitch = .04, -.05, -.896+.023*sin(p+.41)
        grip = (.168, -.296, .922+bob)
        if anim == "walk":
            bob = .034*(1.-cos(p-1.45))
            lean = .203+.066*cos(p+.4)
            grip = (.181, -.302, .903+bob)
            pitch = -.57+.067*cos(p-.93)
        elif anim == "attack":
            # Lower the point outside the elbow, brace in the stirrups
            # and strike on pose nine. Lift more slowly on the return.
            k = army._melee_keys([
                (0., dict(hand=(.208, -.377, .902), seat=(.04, -.05, -.882), pole=(.48, -.34))),
                (5/18, dict(hand=(.108, -.423, .898), seat=(.128, -.145, -.091), pole=(.18, -.33))),
                (9/18, dict(hand=(.445, -.403, .960), seat=(.421, .246, .057), pole=(.53, -.31))),
                (12/18, dict(hand=(.213, -.415, .904), seat=(.21, .01, -.105), pole=(.33, -.36))),
                (14/18, dict(hand=(.143, -.405, .916), seat=(.115, -.074, -.384), pole=(.25, -.36))),
            ], t)
            grip = k["hand"]
            lean, twist, pitch = k["seat"]
        self._sit(self.HIP_Z+bob, lean, twist)
        self._set_legs(-.537, -.537, drop=-bob, spread=.091, roll=.46)
        for i, side in enumerate((-1, 1)):
            self.knees[i].rotation_euler = (-.381*side, .787, 0)
            self.ankles[i].rotation_euler.y = -.23
        gaze = .173*sin(p+.24) if anim == "idle" else 0.
        self.head.rotation_euler = (0, -.71*lean, gaze-.89*twist)
        self._ik(1, (.257+.19*lean, .061, .873+bob), (0, .419, .685))
        if anim == "attack":
            self._strike(self.lance, grip, pitch, .018, (*k["pole"], .47))
            hand = self.arms[0].matrix_basis @ self.elbows[0].matrix_basis @ self.wrists[0].matrix_basis
            self.lance.location = hand @ palm_offset(-1)
        else:
            hand = self._ik(-1, grip, (-.29, -.528, .694))
            self._hold(self.lance, hand, (0, pitch, .018))
        self.pennon.flag.rotation_euler.y = -pitch+.062
        self.pennon.fly(t, .182, -.125 if anim == "idle" else -.046)


class Gendarme(army.Mounted):
    """French heavy lancer. Mounted supplies the transitions into the boat."""

    stride_tiles = 2.35
    RIDER = era_people.costume(_Lancer, "cavalry_gendarme")
    SEAT = (-.043, 1.105)

    def __init__(self):
        self.root = empty("gendarme")
        self.rider = self.RIDER(mounted=True)
        self.horse = _Charger(self.root, self.rider)
