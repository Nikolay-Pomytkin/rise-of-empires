"""Spain's Churruca and Japan's Yamato. Bows face +X, water is Z=0."""

from math import cos, pi, sin, tau

from industrial_engines import _Flag, _ShotSmoke, _flash, _mats as engine_paints, _show
from kit import MeshBuilder, cylinder, empty, paint, ring, sphere, tint
from modern_navy import Destroyer, _Hull, _mats, _plan
from siege import _keyframes
from signature_horse_ship import _Pennon


def _deck(mesh, mat, x, length, width, bottom, top, taper=0.):
    """A deck or sloping cabin with the two forward corners cut away."""
    a, b = x-length/2, x+length/2
    w = width/2
    cut = min(length, width)*.22
    mesh.loft([_plan(a, b, w, cut, bottom),
               _plan(a, b-taper, w-taper*.5, cut, top)], mat)


class _Turret:
    """The gun shield turns with its sights. Only the barrels slide back."""

    def __init__(self, ship, x, z, scale, triple, aft, delay):
        m = ship.m
        self.aft, self.delay = aft, delay
        self.house = empty("battery", (x, 0, z), parent=ship.float)
        self.house.scale = (scale,)*3
        mesh = MeshBuilder("armoured hood")
        mesh.tube([(0, 0, -.025), (0, 0, .048)], .145, m["gun"], sides=24)
        _deck(mesh, m["grey"], 0, .332, .324, .035, .18, .058)
        _deck(mesh, m["team"], -.024, .255, .25, .178, .196)
        for side in (-1, 1):
            y = side*.132
            mesh.box((-.097, y, .18), (.076, .042, .057), m["grey"])
            mesh.box((-.058, y, .193), (.004, .031, .017), m["glass"])
        # Dark joint under the ivory canvas on each barrel.
        offsets = (-.082, 0, .082) if triple else (0,)
        barrel = MeshBuilder("sliding barrels")
        for y in offsets:
            mesh.box((.131, y, .105), (.057, .071, .109), m["black"])
            mesh.tube([(.153, y, .105), (.213, y, .119)], .04, m["bag"], radius_end=.031)
            barrel.tube([(.148, y, 0), (.58, y, 0)], .03, m["gun"], radius_end=.021, sides=12)
            barrel.tube([(.31, y, 0), (.337, y, 0)], .031, m["grey"], sides=12)
            barrel.tube([(.555, y, 0), (.582, y, 0)], .025, m["grey"], sides=12)
            barrel.tube([(.581, y, 0), (.585, y, 0)], .017, m["bore"], sides=12)
        mesh.finish(parent=self.house)
        self.cradle = empty("elevation", (0, 0, .069), parent=self.house)
        self.barrel = barrel.finish(parent=self.cradle)
        if not aft:
            # One shell leaves the centre of the first mount in the client.
            # Side flashes widen the triple salvo without obscuring the tower.
            tip = (.585, 0, 0)
            self.flashes = []
            for y in offsets:
                self.flashes += _flash(m, self.barrel, (.585, y, 0), (1, 0, 0),
                                        .82 if y else 1.08)
            self.smoke = _ShotSmoke(self.cradle, m["smoke"], tip, (1, 0, 0),
                                    1.16, count=12, seed=int(x*100))

    def pose(self, firing, t):
        wave = sin(tau*t)
        self.house.rotation_euler.z = pi-.26+.21*wave if self.aft else (0 if firing else .14*wave)
        age = t-self.delay
        shot = firing and not self.aft and age >= 0
        # The buffer stops the barrels before the next mount fires.
        # Return to battery more slowly as the smoke clears.
        kick = _keyframes([(0., 0.), (.0625, 1.), (.14, .93), (.5, 0.)], age) if shot else 0.
        self.cradle.rotation_euler.y = -.235-.113*kick
        self.barrel.location.x = -.174*kick
        if not self.aft:
            _show(self.flashes, shot and age < .06)
            self.smoke.shot(age if shot else None, back=.174*kick)


class _Warship(Destroyer):
    """Use the fleet's steel hull, waterline, wash and exhaust rig."""

    def __init__(self, hull):
        self.hull = hull
        self.root = empty(type(self).__name__)
        self.float = empty("float", parent=self.root)
        m = self.m = _mats()
        effects = engine_paints()
        for name in ("flash", "flash_core", "halo", "smoke"):
            m[name] = effects[name]
        self.funnels, self.haze, self.guns = [], [], []

    def _plating(self, end=.996):
        self._build_hull()
        h, m = self.hull, self.m
        mesh = MeshBuilder("painted sheer and fairleads")
        # Split at the same stations and heights as the hull mesh so the
        # recognition stripe follows the pronounced flare under the bow.
        for lo, hi, colour in ((.4, .45, "white"), (.45, .65, "team"),
                               (.65, .82, "team"), (.82, .88, "white")):
            h.band(mesh, m[colour], lo, hi, .002, end, out=.004)
        mesh.box((h.stern(.635)-.001, 0, .635*h.deck(0)), (.009, 2*h.half(0, .635), .37*h.deck(0)),
                 m["team"], rot=(0, -.035/h.deck(0), 0))
        for side in (-1, 1):
            for x in (-.91, -.41, .28, .82):
                y = side*(h.deck_half(x)-.028)
                for dx in (-.021, .021):
                    z = h.deck_z(x+dx)
                    mesh.tube([(x+dx, y, z), (x+dx, y, z+.034)], .011, m["gun"])
            x = .86*h.L/2
            z = h.deck_z(x)
            mesh.tube([(x, side*.059, z), (x, side*.059, z+.041)], .022, m["gun"])
            mesh.tube([(x, side*.059, z+.026), (x+.12, side*.069, h.deck_z(x+.12)+.008)],
                      .007, m["black"], sides=5)
        mesh.finish(parent=self.float)

    def _mount(self, x, scale, *, raised=0., aft=False, triple=False):
        z = self.hull.deck_z(x)
        if raised:
            cylinder(.149*scale, raised+.035, (x, 0, z+(raised-.035)/2),
                     self.m["hull"], verts=24, parent=self.float)
        self.guns.append(_Turret(self, x, z+raised+.012, scale, triple, aft, .125 if raised else 0.))

    def _mast(self, x, foot, z, span):
        m = self.m
        mesh = MeshBuilder("signal yard")
        mesh.tube([(x+.053, 0, foot), (x, 0, z)], .017, m["gun"], radius_end=.009)
        for side in (-1, 1):
            mesh.tube([(x-.043, side*.102, foot), (x+.02, 0, z-.2)], .009, m["grey"])
            mesh.tube([(x+.018, 0, z-.18), (x+.018, side*span, z-.18)], .01, m["gun"])
            mesh.tube([(x+.018, side*span, z-.18), (x+.02, side*.105, foot)], .0035, m["black"])
        mesh.finish(parent=self.float)
        sphere(.021, (x, 0, z), m["gold"], parent=self.float)
        self.pennant = _Pennon(self.float, (x, 0, z-.018), .45, .147, m["team"], m["gold"])

    def pose(self, anim, t):
        sail, firing = anim == "sail", anim == "attack"
        if sail:
            self.wash.pose(t)
        else:
            self.wash.clear()
        phase = tau*t
        # Both forward mounts load the hull. The bow settles through the
        # waterline once, then rocks back to its ordinary pitch.
        kick = _keyframes([(0., 0.), (.21, 1.), (.5, -.22), (.69, .055), (.875, 0.)], t) if firing else 0.
        self.float.location = (-.064*kick, 0, .009*sin(phase))
        self.float.rotation_euler = (self.ROLL*sin(phase), -.015*sail-.013*sin(phase)-.041*kick, 0)
        self._exhaust(t, -1.07 if sail else -.29, .32 if sail else .45, .14)
        self.pennant.fly(t, .16 if sail else .24, .032 if sail else -.18)
        self.ensign.pose(t+.3, amp=.22 if sail else .32, droop=-.03 if sail else -.36)
        for gun in self.guns:
            gun.pose(firing, t)


class Churruca(_Warship):
    """Long, fine bow, four single shields and two slim, swept stacks."""

    RAKE = .255
    ROLL = .031
    NUMBER = "CH"

    def __init__(self):
        super().__init__(_Hull(length=2.64, beam=.44, freeboard=.177, rake=.19,
                               sheer=(.012, .126), transom=(.37, .51)))
        m, f = self.m, self.float
        m["hull"] = paint("churruca blue grey", (.40, .49, .53), (.19, .26, .31))
        m["grey"] = paint("churruca pearl grey", (.61, .65, .63), (.29, .39, .43))
        m["deck"] = paint("churruca slate", (.14, .205, .24), (.08, .13, .18))
        self._plating(end=.758)  # Leave the bow clear for the white CH monogram.
        self._mount(.845, .64)
        self._mount(.571, .64, raised=.13)
        self._mount(-.997, .58, aft=True)
        self._mount(-.756, .58, raised=.125, aft=True)

        mesh = MeshBuilder("pilot house and bridge wings")
        _deck(mesh, m["grey"], .19, .53, .257, .17, .324, .044)
        _deck(mesh, m["team"], .175, .508, .261, .32, .361)
        _deck(mesh, m["grey"], .24, .319, .22, .353, .46, .056)
        _deck(mesh, m["white"], .22, .33, .394, .451, .48)
        _deck(mesh, m["glass"], .237, .285, .243, .478, .543)
        _deck(mesh, m["grey"], .23, .33, .277, .541, .566)
        _deck(mesh, m["team"], .23, .286, .234, .565, .573)
        for i in range(-2, 3):
            mesh.box((.38, i*.031, .51), (.01, .008, .064), m["white"])
        for side in (-1, 1):
            for x in (.15, .23, .31):
                mesh.box((x, side*.122, .51), (.011, .011, .064), m["grey"])
            mesh.box((.2, side*.188, .502), (.206, .016, .058), m["grey"])
            mesh.tube([(.205, side*.121, .328), (.205, side*.19, .455)], .013, m["grey"])
            ring(.036, .01, (.347, side*.14, .268), m["lacquer"],
                 rot=(pi/2, 0, 0), parent=f, segments=14)
            mesh.tube([(.076, side*.213, 1.), (-.692, side*.034, .67)], .003, m["black"])
        self._mast(.058, .46, 1.18, .213)
        mesh.tube([(-.576, 0, .19), (-.692, 0, .72)], .011, m["gun"], radius_end=.007)
        self.ensign = _Flag(m["team"], f, (-.69, 0, .716), .347, .195)
        # Paired red and ochre identification rings below the black tops.
        self.l1 = .276
        for i, x in enumerate((-.092, -.467)):
            _deck(mesh, m["grey"], x, .197, .184, .165, self.l1)
            top = .814-.059*i
            self._funnel(x, self.l1, top, seed=83+i)
            hoops = MeshBuilder("funnel bands")
            height = (top-self.l1)/cos(self.RAKE)
            for a, b, col in ((.46, .513, "lacquer"), (.513, .593, "gold"), (.593, .645, "lacquer")):
                hoops.tube([(0, 0, a*height), (0, 0, b*height)], .047, m[col], sides=20)
            band = hoops.finish(parent=f, loc=(x, 0, self.l1))
            band.rotation_euler.y = -self.RAKE
            band.scale = (1.5, .86, 1.)
        mesh.finish(parent=f)
        for side in (-1, 1):
            self._boat(-.081, side)
            self._tub(-.49, side*.152, self.hull.deck_z(-.49), side*1.18)
        self._tubes(-.289)
        self.pose("idle", 0.)


class Yamato(_Warship):
    """Three triple mounts, teak decks, a pagoda bridge and a gilded flower."""

    RAKE = .16
    ROLL = .009

    def __init__(self):
        super().__init__(_Hull(length=3.23, beam=.815, freeboard=.225, rake=.216,
                               sheer=(.02, .108), transom=(.38, .54), n=56))
        m, f = self.m, self.float
        m["hull"] = paint("yamato armour plate", (.207, .25, .303), (.118, .143, .165))
        m["grey"] = paint("yamato grey", (.35, .40, .44), (.16, .21, .249))
        m["deck"] = paint("yamato teak deck", (.58, .38, .225), (.29, .168, .083), scale=16)
        m["boot"] = paint("yamato oxide", (.31, .066, .038), (.12, .035, .027))
        self._plating()
        self._mount(.987, 1., triple=True)
        self._mount(.588, 1., raised=.212, triple=True)
        self._mount(-.957, 1., aft=True, triple=True)
        self._tower()
        self._stern()
        self._mast(-.435, .522, 1.227, .277)
        self._funnel(-.133, .395, .978, seed=91)
        funnel = next(o for o in f.children if o.name.startswith("funnel"))
        funnel.scale = (1.94, 2.68, 1.)
        for side in (-1, 1):
            for i, x in enumerate((-.524, -.31, -.082, .146, .355)):
                tub = self._tub(x, side*.317, self.hull.deck_z(x), side*(1.97-.26*i))
                tub.scale = (1.61,)*3
        self.pose("idle", 0.)

    def _hull_number(self, side, x, z, height):
        # Gilt bows in place of the other ships' lettering.
        h, m = self.hull, self.m
        mesh = MeshBuilder("gilt trailboard")
        mesh.tube([h.at(u, .92, side, .009) for u in h.us if u > .85],
                  .007, m["gold"], radius_end=.019)
        mesh.finish(parent=self.float)
        if side == 1:
            self._flower()

    def _flower(self):
        m = self.m
        emblem = empty("chrysanthemum", (1.618, 0, .291), parent=self.float)
        emblem.rotation_euler.y = -.45
        cylinder(.112, .046, (-.015, 0, 0), m["black"], verts=32,
                 rot=(0, pi/2, 0), parent=emblem)
        gold = tint(m["gold"], 1.25, .16)
        for i in range(16):
            a = i*pi/8
            petal = sphere(.048, (.018, .065*cos(a), .065*sin(a)), gold,
                           scale=(.48, 1., .27), parent=emblem, subdiv=2)
            petal.rotation_euler.x = a
        sphere(.036, (.036, 0, 0), gold, parent=emblem)

    def _tower(self):
        m = self.m
        mesh = MeshBuilder("pagoda bridge")
        _deck(mesh, m["hull"], -.119, 1.076, .49, .218, .369, .04)
        _deck(mesh, m["team"], -.122, 1.038, .475, .363, .399)
        _deck(mesh, m["grey"], -.483, .265, .355, .393, .537)
        # Each lookout projects beyond its narrower support. Dark undersides
        # separate the decks even under the soft fill used in portraits.
        z = .393
        for i, (length, width, height) in enumerate(((.415, .423, .122), (.318, .296, .11),
                                                      (.273, .252, .116), (.244, .225, .127),
                                                      (.213, .21, .105), (.201, .182, .115))):
            x = .188-.012*i
            _deck(mesh, m["grey"], x, length, width, z, z+height, .022)
            z += height
            if i in (1, 3, 5):
                _deck(mesh, m["glass"], x, length+.01, width+.006, z-.058, z)
                for j in range(-2, 3):
                    mesh.box((x+length/2+.005, j*.032, z-.026), (.012, .008, .058), m["grey"])
            rim = width+.07 if i % 2 == 0 else width+.18
            _deck(mesh, m["gun"], x, length+.053, rim, z-.008, z+.012)
            _deck(mesh, m["team" if i in (1, 4) else "grey"], x, length+.062, rim+.02, z+.012, z+.041)
            for side in (-1, 1):
                y = side*rim/2
                mesh.tube([(x, y*.92, z+.018), (x, y*.92, z+.08)], .03, m["grey"])
                mesh.tube([(x, y*.92, z+.077), (x, y*.92, z+.093)], .025, m["bag"])
            z += .041
        mesh.tube([(.126, 0, z), (.126, 0, z+.053)], .086, m["gun"], sides=20)
        mesh.box((.126, 0, z+.094), (.166, .169, .106), m["grey"])
        mesh.box((.126, 0, z+.149), (.166, .169, .019), m["team"])
        mesh.box((.126, 0, z+.093), (.076, .507, .052), m["gun"])
        for side in (-1, 1):
            mesh.box((.126, side*.247, z+.093), (.101, .045, .079), m["grey"])
            mesh.box((.179, side*.247, z+.093), (.009, .034, .049), m["glass"])
            mesh.tube([(.084, side*.056, z+.143), (.075, side*.062, 1.637)], .006, m["gun"])
        mesh.finish(parent=self.float)

    def _stern(self):
        m, f = self.m, self.float
        mesh = MeshBuilder("quarterdeck rails and crane")
        # Side rails and lifting gear leave room for the after battery.
        for side in (-1, 1):
            for y in (.193, .235):
                mesh.tube([(-1.5, side*y, .252), (-1.085, side*y, .246)], .009, m["gun"])
            for i in range(7):
                mesh.box((-1.49+.064*i, side*.214, .252), (.009, .078, .01), m["grey"])
        mesh.tube([(-1.391, .198, .242), (-1.391, .198, .585)], .029, m["grey"], radius_end=.018)
        mesh.tube([(-1.391, .198, .543), (-1.61, .135, .673)], .016, m["gun"])
        mesh.tube([(-1.391, .198, .342), (-1.61, .135, .673)], .01, m["grey"])
        mesh.tube([(-1.61, .135, .673), (-1.61, .135, .523)], .004, m["black"])
        mesh.tube([(-1.51, -.131, .243), (-1.559, -.131, .717)], .011, m["gun"])
        self.ensign = _Flag(m["team"], f, (-1.559, -.131, .706), .328, .196)
        mesh.finish(parent=f)
