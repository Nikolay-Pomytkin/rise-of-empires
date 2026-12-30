"""Modern signature miniatures. Local +X points downrange.

The two cavalry rigs ride the Modern tank ferry. The field carriage and
self-propelled gun use the siege lines' shared transport sheet in post.py.
Only the flash and smoke are baked here. The client draws the projectile.
"""

import math

from industrial_engines import _tilt_about
from kit import MeshBuilder, cylinder, empty, paint, ring
from models import Streamer
from modern_vehicles import (
    _Blast,
    _Exhaust,
    _Ferry,
    _Running,
    _Vehicle,
    _bag,
    _disc,
    _headlight,
    _jerrycan,
    _lofted_shell,
    _prism,
    _roll,
    _shell_band,
    _tank_shot,
    _tyre,
)
from running_gear import scuff
from siege import _keyframes


def _pennant(m, parent, at, height, length=.29):
    x, y, z = at
    cylinder(.021, .052, (x, y, z + .02), m["black"], verts=8, parent=parent)
    cylinder(.007, height, (x, y, z + height / 2), m["steel"], verts=6, parent=parent)
    return Streamer(m["team"], parent, (x, y, z + height), length=length, height=.12)


def _cupola(mb, m, x, y, z, r):
    """A dark ribbon of windows, an overlapping lid and its grab handle."""
    for lo, hi, width, mat in ((-.02, .043, r, "olive_dark"), (.04, .076, r * .92, "glass"),
                               (.076, .096, r, "olive"), (.096, .108, r * .81, "olive_dark")):
        mb.tube([(x, y, z + lo), (x, y, z + hi)], width, m[mat], sides=16)
    for i in range(8):
        a = math.tau * i / 8
        mb.box((x + r * .91 * math.cos(a), y + r * .91 * math.sin(a), z + .06),
               (.014, .028, .04), m["olive"], rot=(0, 0, a))
    mb.tube([(x + dx, y, z + dz) for dx, dz in ((-.04, .1), (-.04, .13), (.04, .13), (.04, .1))],
            .008, m["steel"], sides=6)


def _vent(mb, m, x, y, z, width, depth, slats):
    mb.box((x, y, z), (width, depth, .025), m["black"])
    for i in range(slats):
        offset = width * ((i + .5) / slats - .5)
        mb.box((x + offset, y, z + .014), (.52 * width / slats, depth * .94, .018),
               m["olive_dark"], rot=(0, -.33, 0))


def _chamfer(x0, x1, half, cut, z):
    """Plan of a welded turret with clipped corners."""
    return [(x, y, z) for x, y in (
        (x1, -half + cut), (x1, half - cut), (x1 - cut, half), (x0 + cut, half),
        (x0, half - cut), (x0, -half + cut), (x0 + cut, -half), (x1 - cut, -half),
    )]


class _Tracked(_Vehicle):
    """Shared running gear, with independent track, sprung hull, turret and gun."""

    FERRY = None
    ELEV = 0.
    BRAKE = 0.
    BLAST = .88

    def __init__(self):
        super().__init__(type(self).__name__)
        m = self.m
        m["olive"] = paint("signature_" + self.LIVERY, *self.PAINT, scale=5, roughness=.57)
        self.ride = empty("ride", parent=self.root)
        self.gear = _Running(m, self.ride, **self.GEAR)
        self.roll_distance = self.gear.travel
        self.road_marks = self.gear.marks
        self.hull = empty("hull", parent=self.ride)
        self.turret = empty("turret", self.TURRET, parent=self.hull)
        self.cradle = empty("cradle", self.PIVOT, parent=self.turret)
        self.gun = empty("gun", parent=self.cradle)
        self._build_hull()
        self._build_turret()
        self._barrel()
        # Smoke follows the cradle, while the flash rides the sliding tube.
        tip = (self.LENGTH, 0, 0)
        self.blast = _Blast(m, self.gun, tip, self.cradle, tip, (1, 0, 0),
                            self.BLAST, seed=31, brake=self.BRAKE, fire=1.5,
                            dust=(self.root, (1.02, 0, 0), .36), reach=.42)
        self.exhaust = _Exhaust(m, self.hull, self.OUTLETS, self.DRIFT, per=6)
        self.ferry = _Ferry(m, self.root, **self.FERRY) if self.FERRY else None
        self.pose("idle", 0.)

    def _barrel(self):
        m, tip, r = self.m, self.LENGTH, self.RADIUS
        sleeve = MeshBuilder("mantlet")
        sleeve.tube([(.02, 0, 0), (.23, 0, 0)], r * 1.92, m["olive"], 16, radius_end=r * 1.5)
        sleeve.tube([(.196, 0, 0), (.24, 0, 0)], r * 1.62, m["olive_dark"], 16)
        sleeve.finish(parent=self.cradle)
        mb = MeshBuilder("gun")
        mb.tube([(.1, 0, 0), (tip, 0, 0)], r * 1.18, m["olive"], 16, radius_end=r * .88)
        mb.tube([(.12, 0, 0), (.34, 0, 0)], r * 1.23, m["steel"], 16)
        if self.BRAKE:
            mb.tube([(.86, 0, 0), (1.13, 0, 0)], r * 1.44, m["olive_dark"], 16)
            for x in (.87, 1.1, 1.46):
                mb.tube([(x, 0, 0), (x + .024, 0, 0)], r * 1.48, m["steel"], 16)
            mb.box((tip - .102, 0, 0), (.192, .2, .138), m["olive_dark"])
            for s in (-1, 1):
                for x in (tip - .068, tip - .145):
                    mb.box((x, s * .1, 0), (.044, .008, .087), m["bore"], rot=(0, .21, 0))
        else:
            mb.tube([(tip - .154, 0, 0), (tip - .09, 0, 0)], r * 1.01, m["team"], 16)
        mb.tube([(tip - .07, 0, 0), (tip, 0, 0)], r * 1.19, m["steel"], 16)
        mb.tube([(tip, 0, 0), (tip + .003, 0, 0)], r * .82, m["bore"], 16)
        mb.finish(parent=self.gun)

    def pose(self, anim, t):
        walking, shooting = anim == "walk", anim == "attack"
        afloat = self.ferry is not None and anim == "row"
        swing = math.tau * t
        self.gear.run(t if walking else 0.)
        if self.ferry:
            self.ferry.show(afloat)
        if afloat:
            bob, _ = self.ferry.pose(t)
            self.ride.location.z = self.ferry.DECK + .008 + bob
            self.ride.rotation_euler = self.ferry.root.rotation_euler
        else:
            self.ride.location.z = 0.
            self.ride.rotation_euler = (0, 0, 0)

        self.hull.location = (0, 0, 0)
        self.hull.rotation_euler = (0, 0, 0)
        self.turret.rotation_euler.z = 0.
        self.cradle.rotation_euler.y = -self.ELEV
        back = whip = 0.
        if shooting:
            back = _tank_shot(self.hull, (-.78, 0, .29), t, *self.KICK)
            whip = math.exp(-((t - .13) / .12) ** 2)
        elif walking:
            bounce, roll, lag = self.RIDE
            wave = math.sin(swing + lag)
            self.hull.location.z = bounce * math.sin(swing)
            self.hull.rotation_euler = (roll * math.sin(swing), bounce * 1.5 * wave, 0)
            self.cradle.rotation_euler.y -= bounce * math.sin(swing + lag - .5)
        elif not afloat:
            self.turret.rotation_euler.z = self.SCAN * math.sin(swing)
            self.hull.location.z = .003 * math.sin(2 * swing)
        self.gun.location.x = -back
        self.blast.pose(t if shooting else None, back)
        self.exhaust.pose(t, 0. if afloat else .78 if walking else .41,
                          drift=.42 if walking else .19, rise=.24 if walking else .33)
        self.pennant.pose(t, amp=.21 if walking or afloat else .34 + .45 * whip,
                          droop=-.06 if walking or afloat else .2 - .41 * whip)


class Churchill(_Tracked):
    """Long high track shoulders with painted breaks and a square slab turret."""

    LIVERY = "moss"
    PAINT = ((.195, .204, .12), (.105, .123, .066))
    GEAR = dict(road_x=tuple(.2 * k for k in range(-4, 5)), road_r=.085, track_y=.425,
                width=.246, sprocket=(-1., .33), idler=(1., .33, .13),
                rollers=(-.6, 0., .6), pitch=.071)
    FERRY = dict(length=2.82, beam=1.34, x0=-.084)
    TURRET = (.12, 0, .574)
    PIVOT = (.36, 0, .159)
    LENGTH, RADIUS = .89, .041
    OUTLETS = [(-1.092, y, .56) for y in (-.17, .17)]
    DRIFT = (-1., 0., .5)
    KICK = (.114, .025, .68)
    RIDE = (.006, .005, .75)
    SCAN = .04

    def _build_hull(self):
        m = self.m
        b = MeshBuilder("churchill")
        _prism(b, [(-1.02, .15), (.82, .15), (1., .34), (.95, .44), (.75, .572),
                   (-.91, .572), (-1.02, .45)], -.314, .314, m["olive"])
        b.box((.71, 0, .513), (.12, .58, .13), m["olive"])
        b.box((.777, -.136, .521), (.021, .18, .052), m["black"])
        b.box((.793, -.136, .521), (.018, .132, .022), m["glass"])
        for s in (-1, 1):
            y = .425 * s
            # Armour inset between the two runs of each track.
            _prism(b, [(-.96, .216), (.94, .216), (.99, .37), (.88, .453),
                       (-.87, .453), (-.99, .36)], y - .102, y + .102, m["olive_dark"])
            b.box((0, y, .511), (1.87, .265, .045), m["olive"])
            for i in range(-3, 4):
                x = i * .26
                mat = m["team"] if abs(i) == 2 else m["olive"]
                b.box((x, s * .547, .372), (.248, .024, .298), mat)
                b.box((x, y, .54), (.248, .265, .022), mat)
                for dx in (-.09, .09):
                    b.box((x + dx, s * .564, .47), (.018, .013, .018), m["steel"])
            # Bulky side hatches, with a rim and two hinge knuckles.
            for width, depth, mat in ((.324, .23, "olive_dark"), (.287, .195, "olive")):
                r = .568 if mat == "olive_dark" else .583
                b.box((0, s * r, .363), (width, .023, depth), m[mat])
            for x in (-.09, .09):
                b.box((x, s * .601, .44), (.054, .019, .063), m["steel"])
            b.box((.87, y, .557), (.11, .263, .016), m["team"])
            _headlight(m, self.hull, (.94, s * .243, .45))
            _vent(b, m, -.712, s * .154, .574, .348, .237, 7)
            b.tube([(-.89, s * .17, .558), (-1.09, s * .17, .558)], .048, m["steel"], 12)
            b.tube([(-1.086, s * .17, .558), (-1.095, s * .17, .558)], .036, m["bore"], 12)
            b.box((-.827, s * .439, .558), (.115, .144, .027), m["khaki"])
        b.box((-.985, 0, .375), (.22, .553, .159), m["olive_dark"])
        b.box((-1.1, 0, .375), (.021, .272, .105), m["team"])
        b.finish(parent=self.hull)
        _roll(m, self.hull, (-.421, 0, .63), .614, .062)

    def _build_turret(self):
        m = self.m
        b = MeshBuilder("churchill_turret")
        b.tube([(0, 0, -.025), (0, 0, .047)], .31, m["black"], 24)
        b.loft([_chamfer(-.41, .377, .343, .085, .025),
                _chamfer(-.409, .377, .343, .085, .304),
                _chamfer(-.39, .353, .318, .076, .337)], m["olive"])
        b.loft([_chamfer(-.416, .383, .349, .086, .093),
                _chamfer(-.416, .383, .349, .086, .234)], m["team"])
        for s in (-1, 1):
            b.box((.167, s * .18, .343), (.244, .168, .018), m["team"])
            for k in range(5):
                b.box((-.269 + .13 * k, s * .348, .275), (.021, .021, .021), m["worn"])
            b.box((.395, s * .215, .167), (.047, .083, .244), m["olive_dark"])
        b.box((-.442, 0, .174), (.139, .514, .19), m["olive_dark"])
        b.box((-.447, 0, .272), (.145, .529, .024), m["olive"])
        b.box((-.517, 0, .17), (.014, .208, .135), m["team"])
        _cupola(b, m, -.145, -.126, .337, .123)
        b.box((-.132, .127, .345), (.197, .173, .026), m["olive_dark"])
        b.box((-.122, .127, .363), (.027, .084, .023), m["steel"])
        b.finish(parent=self.turret)
        self.pennant = _pennant(m, self.turret, (-.314, .214, .33), .34)
        cylinder(.13, .324, (.373, 0, .159), m["olive"], verts=16,
                 rot=(math.pi / 2, 0, 0), parent=self.turret)


class T34(_Tracked):
    """Five tall road wheels beneath a wedge hull, with rolled kit on the flanks."""

    LIVERY = "pine"
    PAINT = ((.122, .207, .095), (.064, .111, .058))
    GEAR = dict(road_x=(-.63, -.315, 0, .315, .63), road_r=.15, track_y=.393, width=.224,
                sprocket=(-.882, .257), idler=(.885, .262, .093), rollers=(), pitch=.064)
    FERRY = dict(length=2.52, beam=1.276, x0=-.055)
    TURRET = (.104, 0, .55)
    PIVOT = (.352, 0, .121)
    LENGTH, RADIUS = 1.14, .035
    OUTLETS = [(-1.043, y, .353) for y in (-.157, .157)]
    DRIFT = (-1., 0., .1)
    KICK = (.155, .044, .54)
    RIDE = (.009, .008, .32)
    SCAN = .075

    def _build_hull(self):
        m = self.m
        b = MeshBuilder("t34")
        _prism(b, [(-.84, .128), (.732, .128), (1.017, .37), (.99, .428),
                   (-.95, .428), (-.997, .367)], -.285, .285, m["olive_dark"])
        # Sides and bow lean in on the same shoulder line.
        b.loft([_chamfer(-1., 1.035, .482, .048, .39),
                _chamfer(-.83, .585, .322, .048, .552)], m["olive"])
        slope = math.atan2(.162, .45)
        b.box((.774, .152, .495), (.263, .185, .023), m["olive_dark"], rot=(0, slope, 0))
        for y in (.105, .202):
            b.box((.828, y, .498), (.071, .048, .044), m["steel"], rot=(0, slope, 0))
        b.box((.789, -.19, .488), (.343, .194, .012), m["team"], rot=(0, slope, 0))
        for s in (-1, 1):
            y = s * .402
            b.box((0, y, .411), (2.046, .238, .028), m["olive_dark"])
            b.box((1.055, y, .395), (.135, .24, .029), m["olive"], rot=(0, .339, 0))
            b.box((.863, y, .433), (.113, .24, .018), m["team"])
            _vent(b, m, -.656, s * .144, .553, .322, .203, 8)
            b.tube([(-.922, s * .157, .386), (-1.044, s * .157, .353)], .041, m["black"], 12)
            b.box((-.992, s * .276, .411), (.028, .054, .029), m["red"])
            # Strapped cylindrical packs and a long grab rail.
            y = s * .487
            b.tube([(-.94, y, .504), (-.336, y, .504)], .081, m["olive"], 16)
            for x in (-.866, -.449):
                b.tube([(x, y, .504), (x + .03, y, .504)], .088, m["steel"], 16)
            b.tube([(-.943, y, .504), (-.956, y, .504)], .065, m["olive_dark"], 16)
            b.tube([(-.24, y, .424), (-.24, y, .484), (.459, y, .484), (.459, y, .424)],
                   .011, m["steel"], 6)
        _headlight(m, self.hull, (.913, .32, .468))
        _jerrycan(b, m, (.31, -.441, .428), math.pi / 2)
        b.finish(parent=self.hull)
        for seed, x in enumerate((-.163, .049, .251)):
            _bag(m, self.hull, (x, .454, .506), (.116, .072, .081),
                 seed=41 + seed, mat=m["canvas" if seed % 2 else "khaki"])
        _roll(m, self.hull, (-.983, 0, .219), .58, .053, m["wood"])

    def _build_turret(self):
        m = self.m
        b = MeshBuilder("t34_casting")
        levels = [(.0, .336, .407, .302), (.06, .411, .503, .372),
                  (.167, .376, .474, .349), (.226, .298, .41, .293),
                  (.259, .17, .29, .208)]
        _lofted_shell(b, levels, m["olive"], n=2.12)
        _shell_band(b, levels, .062, .167, m["team"], .42, math.tau - .42, n=2.12)
        _shell_band(b, levels, .167, .202, m["team"], .42, math.tau - .42, n=2.12)
        b.tube([(0, 0, -.017), (0, 0, .024)], .32, m["olive_dark"], 24)
        _cupola(b, m, -.112, .113, .254, .105)
        b.tube([(-.099, -.119, .24), (-.099, -.119, .276)], .114, m["olive_dark"], 18)
        b.tube([(-.099, -.119, .276), (-.099, -.119, .285)], .099, m["team"], 18)
        b.box((.141, 0, .248), (.076, .124, .055), m["olive_dark"])
        b.box((.181, 0, .262), (.008, .094, .021), m["glass"])
        for s in (-1, 1):
            b.tube([(-.205, s * .253, .215), (-.205, s * .296, .237),
                    (.087, s * .296, .237), (.087, s * .252, .215)], .009, m["steel"], 6)
        b.finish(parent=self.turret)
        _roll(m, self.turret, (-.485, 0, .201), .421, .065)
        self.pennant = _pennant(m, self.turret, (-.305, -.126, .229), .275, .265)
        cylinder(.108, .284, (.365, 0, .123), m["olive_dark"], verts=18,
                 rot=(math.pi / 2, 0, 0), parent=self.turret)


class K9(_Tracked):
    """A stepped rear turret in broken olive and sand, with a high, long gun."""

    LIVERY = "sage"
    PAINT = ((.177, .217, .171), (.095, .122, .084))
    GEAR = dict(road_x=tuple(-.8 + .32 * k for k in range(6)), road_r=.135,
                track_y=.443, width=.239, sprocket=(1.033, .277),
                idler=(-1.037, .276, .106), rollers=(-.53, 0., .53), pitch=.067)
    TURRET = (-.363, 0, .582)
    PIVOT = (.534, 0, .267)
    LENGTH, RADIUS = 1.863, .051
    ELEV = math.radians(32)
    BRAKE, BLAST = 1.14, .982
    OUTLETS = [(.532, -.568, .496)]
    DRIFT = (-.48, -.65, .65)
    KICK = (.32, .039, .77)
    RIDE = (.008, .009, .91)
    SCAN = .021

    def _build_hull(self):
        m = self.m
        b = MeshBuilder("k9")
        _prism(b, [(-1.107, .14), (.893, .14), (1.161, .358), (1.161, .441),
                   (-1.107, .441)], -.326, .326, m["olive_dark"])
        _prism(b, [(-1.154, .435), (1.212, .435), (.689, .582),
                   (-1.154, .582)], -.57, .57, m["olive"])
        for s in (-1, 1):
            for i in range(5):
                x = -.922 + .374 * i
                mat = m[("olive_dark", "olive", "team", "olive_dark", "olive")[i]]
                b.box((x, s * .568, .411), (.361, .036, .161), mat)
                for dx in (-.132, .132):
                    b.box((x + dx, s * .592, .464), (.043, .024, .033), m["steel"])
            b.box((-1.174, s * .447, .378), (.026, .234, .244), m["rubber"])
            b.box((-1.162, s * .464, .519), (.026, .144, .052), m["red"])
            b.box((.97, s * .395, .512), (.247, .184, .017), m["team"], rot=(0, .274, 0))
            _headlight(m, self.hull, (1.17, s * .49, .463))
            b.box((1.19, s * .445, .429), (.127, .261, .037), m["olive_dark"], rot=(0, .22, 0))
            _jerrycan(b, m, (-1.17, s * .244, .24), math.pi / 2)
        _vent(b, m, .437, .239, .59, .441, .432, 11)
        b.box((.536, -.579, .525), (.298, .028, .077), m["black"])
        for i in range(6):
            b.box((.418 + .047 * i, -.597, .525), (.023, .013, .074), m["olive_dark"])
        b.box((.482, -.293, .596), (.239, .204, .038), m["olive_dark"])
        for y in (-.36, -.293, -.226):
            b.box((.604, y, .619), (.046, .054, .042), m["glass"])
        b.box((-1.148, 0, .336), (.089, .314, .313), m["olive_dark"])
        for i in range(3):
            b.box((-1.206, .106 * (i - 1), .336), (.034, .03, .287), m["olive"])
        b.finish(parent=self.hull)

    def _build_turret(self):
        m = self.m
        b = MeshBuilder("k9_turret")
        b.loft([_chamfer(-.748, .626, .489, .137, .0),
                _chamfer(-.748, .566, .489, .137, .326),
                _chamfer(-.72, .421, .438, .108, .452)], m["olive"])
        # Full-height canted recognition panels stand proud of each cheek.
        for s in (-1, 1):
            for x, w, mat in ((-.375, .272, "grime"), (-.14, .074, "olive_dark"), (.161, .288, "team")):
                b.box((x, s * .49, .178), (w, .016, .311), m[mat], rot=(0, -.242, 0))
            b.box((.161, s * .298, .457), (.289, .232, .015), m["team"])
            y = s * .568
            b.box((-.392, s * .522, .056), (.719, .12, .036), m["olive_dark"])
            for z in (.118, .207):
                b.tube([(-.707, s * .4, z), (-.707, y, z),
                        (-.036, y, z), (-.036, s * .479, z)], .012, m["steel"], 6)
            for x in (-.695, -.471, -.252, -.05):
                b.box((x, y, .147), (.016, .021, .176), m["olive_dark"])
            _bag(m, self.turret, (-.526, y * .93, .161), (.147, .061, .102),
                 seed=13 + s, mat=m["khaki"])
            _bag(m, self.turret, (-.231, y * .93, .143), (.129, .059, .084), seed=12 + s)
        b.box((-.758, 0, .217), (.032, .434, .356), m["olive_dark"])
        b.box((-.781, 0, .272), (.021, .413, .141), m["team"])
        b.box((-.8, .143, .122), (.016, .031, .089), m["steel"])
        _cupola(b, m, -.148, -.193, .452, .119)
        _vent(b, m, -.458, .147, .454, .237, .22, 5)
        b.box((-.117, .211, .496), (.161, .14, .089), m["olive_dark"])
        b.box((-.028, .211, .503), (.023, .106, .047), m["glass"])
        b.tube([(-.571, -.32, .435), (-.63, -.32, .99)], .009, m["black"], 6, radius_end=.005)
        b.finish(parent=self.turret)
        self.pennant = _pennant(m, self.turret, (-.577, .294, .448), .488)
        c = MeshBuilder("k9_mantlet")
        c.box((.039, 0, 0), (.265, .387, .31), m["olive_dark"])
        c.box((.153, 0, 0), (.115, .312, .258), m["olive"])
        for s in (-1, 1):
            c.tube([(.139, s * .101, -.074), (.527, s * .101, -.074)], .034, m["olive_dark"], 12)
        c.finish(parent=self.cradle)


class Type63(_Vehicle):
    """A compact fan of tube mouths above a two-wheel field carriage."""

    PIVOT = (.112, 0, .657)
    ELEV = math.radians(19)
    TIP = (.683, -.074, 0)
    AXLE = (.078, 0, .226)
    roll_distance = math.pi * AXLE[2]

    def __init__(self):
        super().__init__("Type63")
        m = self.m
        m["olive"] = paint("signature_reed", (.233, .253, .093), (.123, .14, .061), scale=7, roughness=.55)
        self.body = empty("carriage", parent=self.root)
        self.wheels = [self._wheel(s) for s in (-1, 1)]
        self.road_marks = [scuff(w, math.copysign(.062, w.location.y), self.AXLE[2], repeats=2)
                           for w in self.wheels]
        self._carriage()
        self.rack = empty("rack", self.PIVOT, parent=self.body)
        self._cluster()
        self.blast = _Blast(m, self.rack, self.TIP, self.rack, self.TIP, (1, 0, 0),
                            .82, seed=11, fire=1.54, reach=.6)
        self.pennant = _pennant(m, self.body, (-.21, .322, .49), .503, .248)
        self.pose("idle", 0.)

    def _wheel(self, s):
        m = self.m
        b = MeshBuilder("tyre")
        _tyre(b, .222, -.06, .06, m["rubber"], segs=32, bead=.086)
        for k in range(16):
            a = k * math.tau / 16
            b.box((.221 * math.sin(a), 0, .221 * math.cos(a)), (.043, .11, .016),
                  m["rubber"], rot=(0, a, .24 * (-1) ** k))
        _disc(b, .151, -.044, .044, m["olive"])
        _disc(b, .131, .044 * s, .057 * s, m["olive_dark"], r1=.091)
        _disc(b, .061, .052 * s, .087 * s, m["olive"], segs=16, r1=.053)
        _disc(b, .032, .087 * s, .096 * s, m["worn"], segs=12)
        for k in range(8):
            a = k * math.tau / 8
            b.box((.092 * math.sin(a), .054 * s, .092 * math.cos(a)),
                  (.024, .023, .047), m["olive"], rot=(0, a, 0))
        return b.finish((self.AXLE[0], s * .451, self.AXLE[2]), parent=self.body)

    def _carriage(self):
        m = self.m
        b = MeshBuilder("trails")
        b.tube([(.078, -.444, .226), (.078, .444, .226)], .046, m["steel"], 12)
        b.box((.066, 0, .303), (.327, .693, .097), m["olive_dark"])
        b.box((.081, 0, .363), (.302, .733, .044), m["olive"])
        for s in (-1, 1):
            y = .335 * s
            _prism(b, [(-.221, .357), (.24, .357), (.206, .654), (.084, .72), (-.014, .72),
                       (-.236, .512)], y - .027, y + .027, m["olive"])
            _disc(b, .071, y, s * .391, m["olive_dark"], x=.112, z=.657, segs=16)
            _disc(b, .044, .391 * s, .409 * s, m["team"], x=.112, z=.657, segs=12)
            b.box((-.129, y, .43), (.163, .084, .079), m["olive_dark"])
            # Splayed trails fall away from the axle, each ending in a flat shoe.
            def trail_ring(u, extra=0):
                x = -.041 - u * .944
                dy = s * (.196 + u * .226)
                z = .249 - u * .176
                return [(x, dy + a * (.058 - u * .018 + extra), z + h * (.063 - u * .028 + extra))
                        for a, h in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
            b.loft([trail_ring(0), trail_ring(1)], m["olive"])
            b.loft([trail_ring(.644, .005), trail_ring(.867, .005)], m["team"])
            b.box((-.971, s * .424, .029), (.152, .184, .05), m["steel"], rot=(0, 0, -.243 * s))
            b.box((-.984, s * .424, .089), (.046, .158, .109), m["olive_dark"], rot=(0, -.243, 0))
            b.tube([(-.54, .316 * s, .187), (-.54, .383 * s, .228),
                    (-.694, .419 * s, .203), (-.694, .354 * s, .148)], .012, m["black"], 6)
        # Hub and spokes of the small side wheel.
        _disc(b, .024, -.42, -.34, m["steel"], x=-.118, z=.504, segs=10)
        for i in range(3):
            a = math.tau * i / 3
            b.tube([(-.118, -.399, .504), (-.118 + .08 * math.cos(a), -.399, .504 + .08 * math.sin(a))],
                   .008, m["olive_dark"], 6)
        b.finish(parent=self.body)
        ring(.043, .011, (-1.045, .414, .107), m["black"], parent=self.body, segments=12)
        ring(.079, .01, (-.118, -.399, .504), m["steel"], rot=(math.pi / 2, 0, 0),
             parent=self.body, segments=16)

    def _cluster(self):
        m = self.m
        b = MeshBuilder("tube_bank")
        for i in range(4):
            y = (i - 1.5) * .148
            for z in (-.148, 0., .148):
                b.tube([(-.417, y, z), (.653, y, z)], .068, m["olive"], 14)
                # Bright rims and deep, dark centres keep the grid visible at map scale.
                for lo, hi, r, mat in ((.584, .62, .072, "olive_dark"), (.651, .679, .072, "grime"),
                                       (.679, self.TIP[0], .054, "bore"), (-.424, -.409, .069, "steel"),
                                       (-.43, -.424, .053, "olive_dark"), (-.433, -.43, .031, "black")):
                    b.tube([(lo, y, z), (hi, y, z)], r, m[mat], 14)
        for x, width, mat in ((-.313, .069, "olive_dark"), (.049, .173, "team"),
                              (.4, .063, "olive_dark"), (.469, .03, "team")):
            b.box((x, 0, 0), (width, .61, .452), m[mat])
            for s in (-1, 1):
                for z in (-.18, .18):
                    b.box((x, s * .308, z), (.024, .019, .024), m["worn"])
        for y in (-.195, .195):
            b.box((.04, y, -.228), (.824, .034, .022), m["steel"])
        b.finish(parent=self.rack)

    def pose(self, anim, t):
        rolling, firing = anim == "walk", anim == "attack"
        phase = math.tau * t
        jolt = _keyframes([(0., .12), (.125, 1.), (.31, -.18), (.46, .08), (.66, 0.)], t) if firing else 0.
        if rolling:
            _tilt_about(self.body, .055 + .012 * math.sin(phase), self.AXLE)
            pitch = -.087 + .009 * math.sin(phase - .8)
        else:
            _tilt_about(self.body, -.018 * jolt, (-.97, 0, .031))
            pitch = .039 * jolt if firing else .011 * math.sin(phase)
        for wheel in self.wheels:
            wheel.rotation_euler.y = (phase * .5 if rolling else -.018 * jolt) - self.body.rotation_euler.y
        self.rack.rotation_euler = (0, -self.ELEV - pitch, .013 * jolt)
        self.blast.pose(t if firing else None)
        self.pennant.pose(t, amp=.26 + .39 * abs(jolt), droop=-.09 if rolling else .22 - .33 * jolt)
