"""Modern signature soldiers, dressed directly on the signature infantry rig.

Weapon pivots sit in the right palm. The support hand follows the stock even
when the shoulders turn independently of the barrel. +X faces the target.
"""

import math

from mathutils import Vector

import army
import citizen_sculpt as sculpt
import modern_units as modern
from citizen_sculpt import _dye, _loft
from kit import MeshBuilder, box, empty, paint, ring, sphere
from signature_blades import SIDES, _Soldier, _blade


class _FieldSoldier(_Soldier):
    """Short service coat, coloured shoulders, leather boots and waist kit."""

    def _torso(self, m):
        sculpt.wardrobe(self)
        self.gear = modern.gear_mats()
        self.wood = _dye("oiled cherry wood", (.48, .223, .105), (.18, .063, .031), 13)
        self.trouser = self._cloth()
        self.linen = self.gear["boots"]
        b, k = self.body, self.kit
        _loft("service coat", b, self.trouser, sculpt._JACKET, sculpt._pleats, 36)
        _loft("turnover collar", b, self.team, (
            (1.073, .093, .113, 0), (1.105, .093, .115, -.004), (1.138, .065, .074, 0)),
            lambda x, y, z, a: (x, y, z-.026*max(0, math.cos(a))**6))
        for z in (.83, .88, .93, .98, 1.03):
            rx, _, cx = sculpt._profile(sculpt._JACKET, z)
            sphere(.009, (cx+rx, 0, z), k["brass"], scale=(.64, 1, 1), parent=b)
        _loft("leather belt", b, k["strap"], (
            (.728, .118, .141, .005), (.745, .116, .139, .007), (.794, .115, .138, .011)))
        box((.021, .066, .046), (.129, 0, .761), k["brass"], parent=b)
        box((.008, .048, .027), (.14, 0, .761), self.ink, parent=b)
        for side in SIDES:
            a = side*.67
            x, y = .133*math.cos(a)+.01, .159*math.sin(a)
            box((.049, .089, .083), (x, y, .739), k["saddle"], (0, 0, a), parent=b)
            box((.058, .094, .033), (x, y, .776), k["strap"], (0, 0, a), parent=b)
            sphere(.008, (x+.024, y+.019*side, .772), k["brass"], parent=b)
        self._equipment()

    def _arms(self, m):
        self.sleeve = self.trouser
        sculpt.arms(self, m)
        for elbow in self.elbows:
            _loft("button cuff", elbow, self.team, (
                (-.199, .030, .030, .003), (-.158, .034, .032, .003), (-.152, .036, .034, .003)))
            ring(.032, .004, (.003, 0, -.16), self.ink, parent=elbow)

    def _shoe(self, ankle, m):
        super()._shoe(ankle, m)
        _loft("boot top", ankle, self.gear["boots"], (
            (.031, .046, .037, .003), (.066, .043, .039, -.004), (.093, .043, .041, -.003)))
        ring(.041, .005, (-.003, 0, .091), self.ink, parent=ankle)

    def _brace(self, side, mat):
        y = .082*side
        path = [(.098, y, .793), (.106, y, .907), (.112, y, .99), (.087, y, 1.065),
                (.016, y, 1.119), (-.059, y, 1.102), (-.103, y, .995), (-.088, y, .781)]
        modern._band("shoulder brace", path, [(x, y*.58, max(0, z-.99)) for x, y, z in path],
                     .032, .009, mat, self.body)
        box((.017, .044, .033), (.117, y, .984), self.kit["brass"], (0, 0, .39*side), parent=self.body)

    def _hands(self, point, pitch, yaw, support):
        self._grip(point, pitch, yaw)
        frame = self.body.matrix_basis @ self.weapon.matrix_basis
        self._ik(1, frame @ Vector(support), (-.15, .55, .43))
        return frame


class _Rifleman(_FieldSoldier):
    """Wooden stocks with iron shoes. The shorter carbine carries a blade."""

    def _tool(self, m):
        super()._tool(m)
        g, parent = self.gear, self.weapon
        length = .566 if self.bayonet else .739
        modern._stock("shaped stock", self.wood, parent, (
            (-.285, -.086, .012, .026), (-.19, -.064, .02, .024), (-.064, -.026, .016, .018),
            (.015, -.02, .018, .018), (.089, -.026, .022, .026),
            (length-.14, -.014, .025, .019), (length-.085, -.009, .024, .016)))
        parts = MeshBuilder("bolt action")
        parts.box((-.28, 0, -.036), (.024, .059, .106), g["gunmetal"])
        parts.box((.095, 0, .026), (.204, .056, .045), g["gunmetal"])
        parts.box((.109, 0, -.039), (.083, .042, .058), g["gunmetal"])
        parts.tube([(.012, 0, -.014), (.028, 0, -.052), (.076, 0, -.046), (.08, 0, -.02)],
                   .006, g["gunmetal"])
        parts.tube([(.017, -.025, .029), (.045, -.065, .022)], .006, self.kit["steel"])
        sphere(.013, (.045, -.065, .022), g["gunmetal"], parent=parent)
        parts.tube([(.171, 0, .032), (length, 0, .032)], .017, g["gunmetal"], radius_end=.013)
        parts.box((length-.042, 0, .055), (.028, .017, .034), g["gunmetal"])
        for x in (.202, length-.116):
            parts.box((x, 0, .014), (.028, .051, .065), g["gunmetal"])
        if self.bayonet:
            parts.box((length-.021, 0, .003), (.022, .042, .087), g["gunmetal"])
            _blade(parts, ((length-.021, -.015, .024, .008), (length+.115, -.015, .021, .008),
                           (length+.202, .001, .001, .001)), self.kit["edge"])
        parts.finish(parent=parent)
        if not self.bayonet:
            modern._band("rifle sling", [(-.198, 0, -.054), (.021, 0, -.143),
                         (.23, 0, -.15), (.441, 0, -.092), (.584, 0, -.009)],
                         [(0, 0, -1)]*5, .026, .009, self.kit["strap"], parent)

    def _rifle(self, point, pitch, yaw):
        self._hands(point, pitch, yaw, (.269, 0, .002))

    def _strike_rifle(self, key, right, left, roll):
        # The bolt-action stocks run through both palms along local X.
        # Keep the wrist axes there even while the shoulders turn.
        self._hold(self.weapon, self._local(key["hand"]), (0, *key["aim"]))
        axis = self.weapon.matrix_basis.to_3x3().col[0]
        support = self.body.matrix_basis @ self.weapon.matrix_basis @ Vector((.269, 0, .002))
        self._ik(-1, key["hand"], right, axis, upper_roll=roll)
        self._ik(1, support, left, axis, upper_roll=.9)


class Bersagliere(_Rifleman):
    """A running step, carbine high. A dip of the plume leads the thrust."""

    rest = (.631, 0, .061, -.157, (-.141, .137))
    bayonet = True

    def _cloth(self):
        return _dye("eucalyptus serge", (.354, .412, .342), (.139, .188, .173), 13)

    def _equipment(self):
        b, g = self.body, self.gear
        box((.145, .24, .251), (-.173, 0, .899), g["webbing"], parent=b)
        box((.049, .253, .104), (-.232, 0, .954), self.team, parent=b)
        roll = MeshBuilder("bedroll")
        roll.tube([(-.171, -.172, 1.053), (-.171, .172, 1.053)], .061, g["cover"], sides=18)
        roll.finish(parent=b)
        for side in SIDES:
            self._brace(side, self.kit["strap"])
            ring(.059, .009, (-.171, .093*side, 1.053), self.kit["strap"],
                 rot=(math.pi/2, 0, 0), parent=b)

    def _helm(self, hat):
        shell = modern._Shell(-.012, .121, .107, .113, stretch=1.13)
        shell.build("rolled steel helmet", self.gear["helmet"], hat)
        shell.band("helmet ribbon", self.team, hat, .359, .62)
        # Each vane has a shallow central ridge and tapers away from its
        # curved quill. Stagger the tips so the fan reads against the sky.
        self.plume = empty("plume socket", (.008, -.102, .163), parent=hat)
        sphere(.026, (0, 0, 0), self.kit["brass"], parent=self.plume)
        black = paint("raven", (.084, .097, .131), (.013, .014, .023), roughness=.39)
        sheen = paint("raven sheen", (.075, .147, .147), (.014, .031, .043), roughness=.32)
        fan = MeshBuilder("swept feathers")
        for i in range(13):
            spread = i/12
            length = .286 + .097*math.sin(math.pi*spread) + .026*math.sin(4*i)
            rows = []
            for j in range(11):
                u = j/10
                x = -length*u
                y = -u*(.061+.056*math.cos(5*i))
                z = (.154-.306*spread)*u + .084*math.sin(math.pi*u)
                w = .003+.025*math.sin(math.pi*u)**.55
                rows.append([(x, y+.48*w*a+w*b, z+w*a) for a, b in
                             ((-1, 0), (0, -.39), (1, 0), (0, .27))])
            fan.loft(rows, sheen if i%4 == 1 else black, smooth=True)
            fan.tube([row[1] for row in rows], .0029, sheen, radius_end=.0008)
        fan.finish(parent=self.plume)

    def _carry(self, walking, s, c, offset):
        if walking:
            self._rifle(offset+Vector((.158-.052*c, -.181, .881+.032*s)), -.304+.083*c, .65+.09*s)
        else:
            self._rifle(offset+Vector((.194, -.152, .834+.011*s)), -.767+.025*s, 1.17)

    def _attack(self, t):
        k = army._melee_keys([
            (0, dict(stance=(.591, 0, .110, -.490), hand=(.127, -.205, .824), aim=(-.240, .310))),
            (3/18, dict(stance=(.558, -.065, .039, -.620), hand=(.003, -.243, .761), aim=(-.305, .390))),
            (4.5/18, dict(stance=(.540, -.087, .053, -.670), hand=(-.047, -.257, .743), aim=(-.297, .416))),
            (6/18, dict(stance=(.527, -.018, .208, -.610), hand=(.079, -.247, .794), aim=(-.263, .349))),
            (9/18, dict(stance=(.501, .159, .343, -.487), hand=(.461, -.246, .900), aim=(-.082, .099))),
            (10/18, dict(stance=(.505, .147, .329, -.465), hand=(.439, -.243, .901), aim=(-.055, .106))),
            (12/18, dict(stance=(.531, .069, .274, -.426), hand=(.223, -.231, .852), aim=(-.129, .199))),
            (14.5/18, dict(stance=(.557, -.015, .118, -.522), hand=(.085, -.217, .802), aim=(-.141, .269))),
        ], t)
        self._plant(*k["stance"], (-.215, .249))
        self._strike_rifle(k, (.130, -.970, .970), (.570, .440, .500), -.900)

    def pose(self, anim, t):
        super().pose(anim, t)
        flutter = {"attack": .203, "walk": .111}.get(anim, .029)
        self.plume.rotation_euler.y = flutter*math.sin(math.tau*t*(2 if anim == "walk" else 1)-.65)


class Evzone(_Rifleman):
    """Mountain khaki, wool puttees, a scarlet side cap and long silk tassel."""

    rest = (.602, 0, .083, -.065, (-.17, .172), .133)
    bayonet = False

    def _cloth(self):
        return _dye("mountain khaki", (.661, .526, .315), (.316, .237, .147), 12)

    def _equipment(self):
        b, k = self.body, self.kit
        self.linen = k["linen"]
        _loft("pleated kilt", b, self.trouser, (
            (.539, .177, .197, 0), (.571, .165, .193, 0), (.665, .147, .172, 0), (.746, .117, .139, 0)),
            lambda x, y, z, a: (x+.012*math.sin(19*a)*math.cos(a),
                             y+.012*math.sin(19*a)*math.sin(a), z), 96)
        _loft("woven sash", b, self.team, (
            (.682, .155, .173, 0), (.696, .154, .172, 0), (.748, .133, .154, .004)))
        path = [(.105, -.096, .786), (.136, -.048, .867), (.142, .012, .952),
                (.111, .074, 1.047), (.008, .10, 1.116), (-.097, .073, 1.048),
                (-.122, .016, .953), (-.113, -.043, .864), (-.089, -.097, .783)]
        modern._band("bandolier", path, [(x, y*.57, max(0, z-1)) for x, y, z in path],
                     .071, .012, k["saddle"], b)
        loops = MeshBuilder("cartridge loops")
        for p, d in modern._loop_along(path, .025):
            if p.z < .809 or p.z > 1.038:
                continue
            n = Vector((p.x, .45*p.y, 0)).normalized()
            across = n.cross(d).normalized()
            c = p+n*.018
            loops.tube([c-.035*across, c+.033*across], .009, k["brass"])
            loops.tube([c-.017*across, c+.017*across], .012, k["strap"])
        loops.finish(parent=b)

    def _legs(self, m):
        super()._legs(m)
        for knee in self.knees:
            for z, r in ((-.19, .048), (-.216, .043), (-.243, .038)):
                ring(r, .004, (-.006, 0, z), self.trouser, rot=(0, .21, 0), parent=knee)

    def _helm(self, hat):
        red = _dye("scarlet felt", (.877, .125, .082), (.382, .023, .017), 14)
        _loft("folded side cap", hat, red, (
            (.118, .114, .094, -.012), (.161, .119, .103, -.014), (.217, .103, .088, -.024),
            (.246, .084, .065, -.044), (.265, .053, .039, -.063)),
            lambda x, y, z, a: (x, y-.39*(z-.118), z+.132*x), 36)
        _loft("cap braid", hat, self.ink, (
            (.116, .117, .098, -.011), (.134, .12, .101, -.013)),
            lambda x, y, z, a: (x, y, z+.132*x), 36)
        cord = MeshBuilder("black silk cord")
        cord.tube([(-.056, -.051, .259), (-.125, -.083, .252), (-.164, -.112, .192)],
                  .013, self.ink)
        cord.finish(parent=hat)
        self.tassel = empty("tassel", (-.164, -.112, .192), parent=hat)
        sphere(.024, (0, 0, -.023), self.ink, parent=self.tassel)
        ring(.021, .006, (0, 0, -.041), self.kit["brass"], parent=self.tassel)
        _loft("silk fringe", self.tassel, self.ink, (
            (-.174, .044, .032, -.018), (-.126, .039, .034, -.009), (-.044, .021, .022, 0)),
            lambda x, y, z, a: (x, y, z+.011*math.cos(11*a)), 44)

    def _carry(self, walking, s, c, offset):
        if walking:
            self._rifle(offset+Vector((.195+.026*c, -.188, .853+.015*s)), .212+.053*s, .718)
        else:
            self._rifle(offset+Vector((.202, -.147, .826+.009*s)), .088+.031*s, 1.24)

    def _attack(self, t):
        # Swing the barrel out to the left, driving the iron shoe up and
        # across. The right leg bears the weight at the end of the turn.
        k = army._melee_keys([
            (0, dict(stance=(.579, 0, .101, .059), hand=(.190, -.163, .782), aim=(.190, 1.117))),
            (4/18, dict(stance=(.537, -.062, .122, -.383), hand=(.095, -.218, .740), aim=(-.202, .941))),
            (6/18, dict(stance=(.534, .015, .156, .027), hand=(.254, -.182, .831), aim=(.036, 1.449))),
            (9/18, dict(stance=(.539, .117, .240, .558), hand=(.580, -.068, 1.029), aim=(.314, 2.200))),
            (10/18, dict(stance=(.531, .115, .248, .562), hand=(.549, -.058, 1.008), aim=(.298, 2.230))),
            (12/18, dict(stance=(.534, .079, .223, .418), hand=(.448, -.089, .935), aim=(.253, 1.963))),
            (15/18, dict(stance=(.562, .008, .123, .162), hand=(.257, -.121, .795), aim=(.219, 1.404))),
        ], t)
        self._plant(*k["stance"], (.238, -.209), width=.141)
        self._strike_rifle(k, (.070, -.260, .420), (.190, .320, .230), .900)

    def pose(self, anim, t):
        super().pose(anim, t)
        swing = {"attack": .39, "walk": .276}.get(anim, .08)
        self.tassel.rotation_euler = (-.145, .153+swing*math.sin(math.tau*t-.31), 0)


class LegionGunner(_FieldSoldier):
    """A white kepi above a dark olive coat. The gun rests on two fixed feet."""

    rest = (.606, 0, .094, -.244, (-.159, .171), .129)
    SHOTS = (0, 5, 9)
    RECOIL = (
        (0, 0, 0), (1, 1, .59), (2, .79, .91), (4, .18, .49),
        (5, .08, .23), (6, 1.09, .78), (7, .82, 1), (9, .14, .36),
        (10, .96, .7), (11, .68, .92), (14, -.24, -.065), (16, -.087, -.11),
    )

    def _cloth(self):
        return _dye("olive drill", (.283, .32, .194), (.101, .135, .088), 15)

    def _equipment(self):
        b, k, g = self.body, self.kit, self.gear
        self._brace(1, g["cover"])
        _loft("linen neckcloth", b, k["linen"], (
            (1.098, .083, .096, .003), (1.116, .087, .096, .004), (1.151, .073, .071, .005)),
            lambda x, y, z, a: (x, y, z-.014*math.cos(2*a+.42)))
        sphere(.031, (.087, .009, 1.091), k["linen"], parent=b)
        for side in SIDES:
            modern._band("scarf end", [(.092, .008, 1.087), (.128, .025*side, 1.043),
                         (.133, .041*side, 1.001+.016*side)], [(1, 0, .42)]*3, .036, .009, k["linen"], b)
        # Spare rounds over the shoulder. Dark links divide the brass and
        # copper so the belt remains legible against the light neckcloth.
        belt = MeshBuilder("linked ammunition")
        for p, d in modern._loop_along(modern.BANDOLIER, .022):
            n = Vector((p.x, p.y, 2.1*max(0, p.z-1))).normalized()
            across = n.cross(d).normalized()
            c = p+n*.014
            belt.tube([c-.036*across, c+.018*across], .009, g["brass"])
            belt.tube([c+.018*across, c+.036*across], .008, g["copper"], radius_end=.002)
            belt.tube([c-.015*across, c-.002*across], .011, g["gunmetal"])
        belt.finish(parent=b)
        box((.093, .193, .152), (-.154, 0, .786), g["webbing"], parent=b)
        box((.038, .199, .066), (-.189, 0, .837), self.team, parent=b)

    def _helm(self, hat):
        white = self.kit["blaze"]
        _loft("white kepi", hat, white, (
            (.128, .109, .091, -.009), (.207, .115, .101, -.012), (.251, .12, .106, -.013),
            (.257, .116, .102, -.013)), sides=36)
        _loft("crown welt", hat, self.kit["linen"], (
            (.235, .121, .107, -.013), (.245, .121, .107, -.013)), sides=36)
        _loft("kepi band", hat, self.team, (
            (.121, .113, .097, -.009), (.159, .114, .098, -.009)), sides=36)
        peak = MeshBuilder("patent leather peak")
        rows = []
        for j in range(-12, 13):
            a = j*math.pi/24
            rows.append([((.089+.064*u)*math.cos(a), .093*math.sin(a),
                          .128-.013*u*math.cos(a)+z)
                         for u, z in ((0, 0), (1, 0), (1, .009), (0, .009))])
        peak.loft(rows, self.ink, smooth=True)
        peak.tube([(.11*math.cos(i*.1)-.009, .098*math.sin(i*.1), .14)
                   for i in range(-15, 16)], .006, self.gear["boots"])
        peak.finish(parent=hat)
        for side in SIDES:
            sphere(.011, (0, .098*side, .14), self.kit["brass"], parent=hat)

    def _tool(self, m):
        super()._tool(m)
        self.gun = empty("heavy gun", (-.27, 0, .07), parent=self.weapon)
        self.bipod, muzzle = modern.machine_gun(dict(self.gear, polymer=self.wood), self.gun)
        # A fluted cooling jacket over the long exposed part of the barrel.
        jacket = MeshBuilder("cooling ribs")
        for j in range(11):
            x = .723+j*.019
            jacket.tube([(x, 0, .008), (x+.012, 0, .008)], .029, self.gear["gunmetal"], sides=12)
        jacket.finish(parent=self.gun)
        self.flash = modern._flash(self.gun, muzzle, 1.32, .137)
        self.cases = []
        for _ in self.SHOTS:
            case = MeshBuilder("ejected brass")
            case.tube([(0, 0, 0), (.043, 0, 0)], .008, self.gear["brass"])
            self.cases.append(case.finish(parent=self.root))

    def _carry(self, walking, s, c, offset):
        if walking:
            hand, pitch, yaw = (.191-.021*s, -.181, .87+.02*c), -.064+.053*c, .884+.086*s
        else:
            hand, pitch, yaw = (.216, -.143, .878+.008*s), -.494+.027*s, 1.086
        self._hands(offset+Vector(hand), pitch, yaw, (.256, 0, .034))

    def _attack(self, t):
        age = modern._fire_burst(self, t)
        army._show(self.flash, False)
        for i, shot in enumerate(self.SHOTS):
            if shot <= age < shot + 1:
                army._show(self.flash, True)
                self.flash.rotation_euler.x = 1.14*i
                self.flash.scale = (1-.121*i,)*3

    def pose(self, anim, t):
        super().pose(anim, t)
        if anim != "attack":
            army._show(self.flash, False)
            for case in self.cases:
                case.hide_render = True
            for leg, side in self.bipod:
                leg.rotation_euler = (0, 3.013, .068*side)
                leg.scale.x = 1
