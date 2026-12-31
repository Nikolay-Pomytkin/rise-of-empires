"""Signature foot soldiers. The same actor plays the map clips and the HUD bust.

The stride, skinning, hand IK and boat come from the street and army rigs.
Equipment stays in the torso frame, including when falls.py rolls the actor.
Attack keys put the weapons in the facing frame (+X), measured from the
ground. The stance solver moves the hips between two planted soles.
"""

import math

from mathutils import Matrix, Vector

import army
import citizen_sculpt as sculpt
from citizen_sculpt import _loft
from era_people import Jog
from kit import MeshBuilder, box, empty, paint, ring, sphere
from medieval_people import breath_time, glance
from miniature_citizen import HEEL, TOE


FACE = (0, math.pi / 2, 0)
SIDES = (-1, 1)


def _blade(mesh, sections, metal):
    # The median ridge catches the key light independently of the bevels.
    mesh.loft([[(x, 0, z - width), (x, thick, z), (x, 0, z + width), (x, -thick, z)]
               for x, z, width, thick in sections], metal)


def _pole(parent, kit, length, pike=False):
    mesh = MeshBuilder("pike" if pike else "dory")
    ferrule = kit["steel"] if pike else kit["bronze"]
    neck = length - (.195 if pike else .239)
    mesh.tube([(.06, 0, 0), (neck, 0, 0)], .018, kit["ash"], sides=12, radius_end=.013)
    mesh.tube([(0, 0, 0), (.118, 0, 0)], .012 if pike else .003, ferrule, radius_end=.021)
    mesh.tube([(neck-.055, 0, 0), (neck+.048, 0, 0)], .019, ferrule, radius_end=.013)
    for x in (neck-.076, neck-.052, neck-.025, .123):
        mesh.tube([(x, 0, 0), (x+.014, 0, 0)], .020, kit["brass"])
    _blade(mesh, [(neck, 0, .014, .01), (neck+.057, 0, .03 if pike else .044, .013),
                  (length-.078, 0, .021, .008), (length, 0, .001, .001)], kit["edge"])
    if pike:
        for side in SIDES:
            mesh.tube([(neck-.31, .015*side, 0), (neck, .015*side, 0)], .003,
                      kit["steel"], radius_end=.008)
    return mesh.finish(parent=parent)


def _helmet(hat, metal, rim):
    _loft("beaten bowl", hat, metal, (
        (.115, .111, .098, -.011), (.159, .107, .095, -.011),
        (.192, .091, .082, -.014), (.220, .059, .054, -.014),
        (.231, .021, .019, -.014)), sides=36)
    _loft("rolled brow", hat, rim, (
        (.115, .114, .101, -.011), (.119, .117, .104, -.011),
        (.127, .114, .101, -.011)), sides=36)


def _guards(hat, metal, rim, greek=False):
    """Curved cheek plates. Leave the eye sockets open under the brim."""
    mesh = MeshBuilder("hinged cheeks")
    for side in SIDES:
        rows = []
        for z, inner, outer in ((.124, .8, 2.05), (.098, .75, 2.06),
                                (.081, .23 if greek else .61, 2.07),
                                (.047, .18 if greek else .45, 1.79),
                                (.011, .20 if greek else .45, 1.16)):
            angles = [inner + (outer-inner)*i/10 for i in range(11)]
            rows.append([(-.006 + r*math.cos(a), .90*r*math.sin(a)*side, z)
                         for r, arc in ((.112, angles), (.102, reversed(angles))) for a in arc])
        mesh.loft(rows, metal, smooth=True)
        mesh.tube([row[0] for row in rows] + rows[-1][1:11], .004, rim)
        sphere(.012, (.009, side*.103, .105), rim, scale=(1, .50, 1), parent=hat)
    mesh.finish(parent=hat)


def _crest(hat, team, trim, height, width):
    """A fanned horsehair brush, seated in an arched metal channel."""
    mesh = MeshBuilder("crest comb")
    def arc(u, tip, y):
        a = .67 + 2.27*u
        return (-.020 + (.130 + tip*width)*math.cos(a), y,
                .121 + (.118 + tip*height)*math.sin(a) - .066*u**3)

    mesh.tube([arc(i/24, 0, 0) for i in range(25)], .024, trim, radius_end=.015)
    for i in range(28):
        rows = []
        for u in (i/28, (i+1.12)/28):
            edge = 1 + .041*math.sin(5*i)
            rows.append([arc(u, 0, -.016), arc(u, edge, -.028),
                         arc(u, edge, .028), arc(u, 0, .016)])
        mesh.loft(rows, team if i < 25 else trim)
    mesh.finish(parent=hat)


class _Soldier(army._Armed):
    BUILDS = False
    HIP_Y, NECK = .064, 1.15
    UPPER = army.Citizen.ELBOW
    stride_tiles = Jog.STRIDE_TILES
    free_arms = False
    bare_legs = False
    culture = "european"

    def __init__(self):
        self.bindings, self.hands = [], []
        super().__init__(self.culture)
        self.stride = Jog(self)

    def _torso(self, m):
        sculpt.wardrobe(self)
        self.kit.update(
            bronze=paint("burnished bronze", (.87,.495,.133), (.38,.155,.044),
                         scale=13, metallic=.53, roughness=.37),
            dark=paint("blued iron", (.135,.160,.218), (.034,.039,.064),
                       scale=16, metallic=.48, roughness=.42),
            ash=paint("ash wood", (.69,.40,.17), (.35,.16,.056), scale=17),
        )
        if self.bare_legs:
            self.skin = self.trouser = self.linen = sculpt._dye(
                "olive", (.70,.34,.16), (.36,.145,.061), 5)
        elif self.culture == "asian":
            self.skin = sculpt._dye("ochre", (.74,.405,.228), (.46,.184,.099), 5)
        _loft("tunic", self.body, self.team, sculpt._JACKET, sculpt._pleats, 36)
        _loft("bound hem", self.body, self.kit["brass"], (
            (.620, .149, .168, 0), (.636, .149, .168, -.002)), sculpt._pleats, 36)
        _loft("belt", self.body, self.kit["strap"], (
            (.731, .117, .142, .006), (.753, .114, .14, .01), (.794, .117, .143, .011)))
        box((.022,.066,.053), (.129,0,.763), self.kit["brass"], parent=self.body)
        box((.009,.047,.030), (.141,0,.763), self.ink, parent=self.body)
        self._armour()

    def _head(self, m):
        sculpt.head(self, m, lambda head, hair: self._helm(self.hat_pivot))
        self.head.scale = (1.03, 1.06, 1.)

    def _legs(self, m):
        sculpt.legs(self, m, self._shoe)

    def _shoe(self, ankle, m):
        sculpt.foot(self, ankle, dict(m, straw=m["leather"]), HEEL[0], TOE[0])
        if self.bare_legs:
            for z, r in ((-.278,.035), (-.219,.044), (-.179,.05)):
                ring(r, .006, (-.006,0,z), self.ink, rot=(0,.17,0), parent=ankle.parent)

    def _arms(self, m):
        sculpt.arms(self, m)
        for elbow in self.elbows:
            _loft("leather guard", elbow, self.kit["strap"], (
                (-.190,.030,.029,.003), (-.153,.036,.033,.005), (-.089,.046,.041,.005)))
            for z, r in ((-.186,.031), (-.096,.044)):
                ring(r, .004, (.005,0,z), self.kit["brass"], parent=elbow)

    def _tool(self, m):
        self.tool = []
        self.weapon = empty("weapon hand", parent=self.body)
        self.carried = [self.weapon]

    def _plant(self, hip, shift, lean, yaw, feet, width=.105):
        """Solve in the plane from each hip to its foot, then level the sole."""
        self._sit(hip, lean, yaw)
        self.body.location.x += shift
        for i, side in enumerate(SIDES):
            leg = self.legs[i]
            leg.location = (shift, self.HIP_Y*side, hip)
            spread = side*(width-self.HIP_Y)
            a, b = self._leg_to(feet[i]-shift, -math.hypot(hip, spread))
            plane = Matrix.Rotation(math.atan2(spread, hip), 3, 'X')
            leg.rotation_euler = (plane @ Matrix.Rotation(a, 3, 'Y')).to_euler()
            self.knees[i].rotation_euler = (0, b, 0)
            self.ankles[i].rotation_euler = (plane @ Matrix.Rotation(a+b, 3, 'Y')).transposed().to_euler()
        self.head.rotation_euler = (0, -.74*lean, -.85*yaw)

    def _grip(self, point, pitch, yaw=0, pole=(-.31,-.60,.56), roll=0):
        hand = self._ik(-1, point, pole)
        self._hold(self.weapon, hand, (roll, pitch, yaw))

    def _guard(self, point, yaw, tilt=-.15):
        hand = self._ik(1, point, (-.28,.65,.54))
        self._hold(self.shield, hand, (0, tilt, yaw))

    def pose(self, anim, t):
        self.stride._reset_extras()
        super().pose("row" if anim == "row" else "idle", t)
        for item in self.carried:
            army._show(item, anim != "row")
        for closed, loose in self.hands:
            closed.hide_render, loose.hide_render = False, True
        if anim == "attack":
            self._attack(t)
        elif anim != "row":
            walking = anim == "walk"
            phase = breath_time(t) if anim == "idle" else t
            s, c = math.sin(math.tau*phase), math.cos(math.tau*phase)
            if walking:
                self.stride._run(t)
            else:
                self._plant(*self.rest)
                self.body.location.z += .005*s
                glance(self.head, t)
            # Remove shoulder twist from the carry. A long shaft should
            # bob with the hips without sweeping the next rank on each step.
            offset = self.body.matrix_basis @ Vector((0, 0, self.HIP_Z))
            offset.z -= self.HIP_Z
            self._carry(walking, s, c, offset)
        sculpt.deform(self)


class Legionary(_Soldier):
    """A short sword behind a curved wall. The shield strikes first."""

    bare_legs = True
    rest = (.632, 0, .038, -.117, (-.12,.116))

    def _armour(self):
        k, b = self.kit, self.body
        # Overlapping hoops meet at the brass lacing along the breastbone.
        for i in range(5):
            z = .79 + .045*i
            r = .122 + .004*i
            _loft("lorica", b, k["steel"], (
                (z,r,.153+.004*i,.008), (z+.007,r+.002,.154+.004*i,.008),
                (z+.053,r-.004,.150+.004*i,.007)))
            _loft("shadow under plate", b, k["dark"], (
                (z-.005,r-.002,.152+.004*i,.008), (z+.003,r+.001,.154+.004*i,.008)))
            for side in SIDES:
                sphere(.008, (r+.008,.021*side,z+.021), k["brass"], parent=b)
        _loft("yoke", b, k["steel"], (
            (.999,.141,.171,.007), (1.053,.125,.184,0), (1.102,.093,.141,-.005),
            (1.121,.071,.087,0)))
        _loft("scarf", b, self.team, ((1.091,.094,.127,0), (1.109,.096,.121,-.005),
                                       (1.148,.069,.074,0)))
        mesh = MeshBuilder("studded apron")
        for i in range(-2, 3):
            y = i*.032
            mesh.box((.142,y,.675), (.014,.027,.166), k["strap"], (0,-.22,0))
            for j in range(4):
                mesh.box((.135+j*.009,y,.733-j*.042), (.010,.017,.016), k["brass"])
        mesh.finish(parent=b)

    def _arms(self, m):
        super()._arms(m)
        for arm in self.arms:
            for i in range(3):
                z = .023 - .041*i
                _loft("shoulder lames", arm, self.kit["steel"], (
                    (z-.044,.088,.086,-.004), (z-.031,.089,.086,-.003),
                    (z+.021,.074 if i else .044,.075 if i else .046,-.005)))

    def _helm(self, hat):
        k = self.kit
        _helmet(hat, k["steel"], k["brass"])
        _guards(hat, k["steel"], k["brass"])
        _loft("neck flange", hat, k["steel"], (
            (.023,.102,.110,-.073), (.039,.099,.109,-.072),
            (.078,.067,.098,-.059), (.135,.073,.092,-.054)))
        mesh = MeshBuilder("brow reinforcement")
        for side in SIDES:
            mesh.tube([(.101,0,.145), (.096,side*.036,.157), (.065,side*.072,.153),
                       (.018,side*.098,.13)], .009, k["brass"], radius_end=.004)
        mesh.finish(parent=hat)
        _crest(hat, self.team, k["brass"], .087, .052)

    def _tool(self, m):
        super()._tool(m)
        k = self.kit
        gladius = MeshBuilder("gladius")
        gladius.tube([(-.067,0,0), (.073,0,0)], .016, k["linen"])
        gladius.tube([(.051,0,0), (.081,0,0)], .052, k["brass"], radius_end=.034)
        _blade(gladius, [(.076,0,.037,.010), (.26,0,.029,.009),
                         (.395,0,.033,.009), (.506,0,.001,.001)], k["edge"])
        gladius.finish(parent=self.weapon)
        sphere(.036, (-.076,0,0), k["brass"], parent=self.weapon)
        self.shield = empty("scutum", parent=self.body)
        self.carried.append(self.shield)
        mesh = MeshBuilder("bent wood, binding and thunderbolts")

        def arc(y, z, relief=0):
            return (.093 - 1.97*y*y + relief, y, z)

        span = [.243*(i/12-1) for i in range(25)]
        mesh.loft([[arc(y,z,h) for z,h in ((-.375,-.024), (.375,-.024), (.375,0), (-.375,0))]
                   for y in span], self.team)
        for side in SIDES:
            mesh.tube([arc(y,.375*side) for y in span], .016, k["brass"])
            mesh.tube([arc(.243*side,z) for z in (-.375,.375)], .016, k["brass"])
            # Each feather and each bolt follows the shield's curvature.
            for i in range(4):
                mesh.loft([[arc(side*y, z, h) for z,h in ((base,.004), (base+w,.004),
                                                           (base+w,.013), (base,.013))]
                           for y,base,w in ((.044,.033-.031*i,.031), (.115,.083-.039*i,.03),
                                            (.221-.014*i,.160-.062*i,.004))], k["brass"])
            for sign in SIDES:
                mesh.loft([[arc(side*y, sign*z, h) for y,h in ((a,.005),(b,.005),(b,.014),(a,.014))]
                           for z,a,b in ((.054,0,.028), (.16,.055,.099), (.174,.025,.070),
                                         (.305,.134,.139))], k["brass"])
        mesh.tube([(0,-.104,0), (0,.104,0)], .015, k["strap"])
        for side in SIDES:
            mesh.tube([(0,.10*side,0), (.063,.10*side,0)], .011, k["dark"])
        mesh.finish(parent=self.shield)
        box((.026,.158,.154), (.096,0,0), k["brass"], parent=self.shield)
        sphere(.069, (.106,0,0), k["dark"], scale=(.81,1,1), parent=self.shield)
        ring(.067,.007,(.111,0,0),k["edge"],rot=FACE,parent=self.shield)

    def _carry(self, walking, s, c, offset):
        if walking:
            self._grip(offset + Vector((.145-.117*c,-.281,.829+.041*s)), -.77+.21*c, -.18)
            self._guard(offset + Vector((.251+.05*c,.266,.855-.028*s)), .67-.13*c)
        else:
            self._grip(offset + Vector((.154,-.26,.814+.019*s)), -1.22-.075*s, .085)
            self._guard(offset + Vector((.205,.256,.794+.011*s)), .74+.045*s)

    def _attack(self, t):
        # Hide the blade behind the returning shield until it clears the rim.
        k = army._melee_keys([
            (0, dict(body=(.605,0,.09,-.16), shield=(.28,.19,.87,.36), blade=(.165,-.26,.84,-.41))),
            (.235, dict(body=(.577,.04,.18,-.40), shield=(.59,.13,.93,.14), blade=(-.096,-.31,.817,-.12))),
            (.35, dict(body=(.567,.02,.16,-.18), shield=(.39,.249,.89,.38), blade=(.082,-.312,.799,-.05))),
            (.50, dict(body=(.554,.109,.287,.24), shield=(.354,.315,.846,.65), blade=(.64,-.179,.921,-.157))),
            (.56, dict(body=(.548,.12,.31,.29), shield=(.346,.326,.824,.7), blade=(.715,-.161,.94,-.127))),
            (.79, dict(body=(.58,.04,.13,-.14), shield=(.391,.16,.92,.25), blade=(.266,-.259,.82,-.04))),
        ], t)
        self._plant(*k["body"], (-.21,.229))
        self._shield_grip(k["shield"][:3], k["shield"][3])
        self._strike(self.weapon, k["blade"][:3], k["blade"][3], .062, (-.13,-1.04,1.36), roll=.51)


class Hoplite(_Soldier):
    """A heavy aspis on the left arm and a high, descending spear thrust."""

    bare_legs = True
    culture = "mediterranean"
    rest = (.62, -.012, .043, -.22, (-.155,.143))

    def _armour(self):
        b, k = self.body, self.kit
        _loft("bell cuirass", b, k["bronze"], (
            (.796,.144,.171,.01), (.827,.129,.154,.013), (.864,.119,.142,.015),
            (.944,.133,.161,.012), (1.01,.133,.167,.009), (1.07,.112,.162,-.006),
            (1.10,.097,.144,-.008), (1.127,.075,.094,0)))
        border = MeshBuilder("shoulder straps and linen tabs")
        for side in SIDES:
            sphere(.076, (.098,side*.068,1.011), k["bronze"], scale=(.68,1,.87), parent=b)
            border.loft([[(x+dx,y*side,z+dz) for dx,y,dz in
                          ((0,.047,0),(.014,.047,.014),(.014,.119,.014),(0,.119,0))]
                         for x,z in ((.127,1.031), (.087,1.093), (.014,1.119),
                                     (-.061,1.103), (-.112,1.039))], k["linen"])
            sphere(.015, (.145,side*.085,1.044), k["brass"], parent=b)
        for i in range(16):
            a = math.tau*i/16
            border.box((.149*math.cos(a),.170*math.sin(a),.711), (.015,.049,.146),
                       k["linen"], (0,-.265,a))
        border.finish(parent=b)
        # The mantle spreads below the shoulders and leaves the sword arm free.
        mantle = MeshBuilder("chlamys")
        rows = []
        for z, x, w in ((.591,-.211,.186), (.72,-.174,.163), (.99,-.157,.148),
                        (1.084,-.113,.17), (1.119,-.069,.107)):
            rows.append([(x+.042*u*u+.013*math.cos(12*u)+h, w*u, z+.02*u*u)
                         for h, steps in ((0,range(-12,13)),(.016,range(12,-13,-1)))
                         for u in (i/12 for i in steps)])
        mantle.loft(rows, self.team, smooth=True)
        mantle.tube(rows[0][:25], .008, k["brass"])
        mantle.finish(parent=b)

    def _legs(self, m):
        super()._legs(m)
        for knee in self.knees:
            _loft("greave", knee, self.kit["bronze"], (
                (-.264,.043,.040,.001), (-.177,.064,.056,0),
                (-.107,.071,.063,-.004), (-.049,.063,.059,.002),
                (-.002,.056,.055,.009)),
                lambda x,y,z,a: (x+.008*max(math.cos(a),0)**7, y, z+.03*math.cos(a)))
            ring(.059, .006, (.009,0,-.008), self.kit["brass"], rot=(0,-.45,0), parent=knee)

    def _helm(self, hat):
        k = self.kit
        _helmet(hat, k["bronze"], k["brass"])
        _guards(hat, k["bronze"], k["brass"], greek=True)
        _loft("Corinthian nasal", hat, k["bronze"], (
            (.046,.012,.011,.111), (.062,.015,.019,.114), (.095,.014,.009,.109),
            (.128,.012,.018,.098), (.143,.009,.026,.091)))
        _loft("nape", hat, k["bronze"], ((.005,.085,.112,-.066), (.064,.076,.101,-.05),
                                         (.126,.071,.099,-.049)))
        mesh = MeshBuilder("arched eyes")
        for side in SIDES:
            mesh.tube([(.106,0,.114), (.097,side*.032,.128), (.072,side*.065,.122),
                       (.052,side*.081,.098), (.073,side*.064,.081), (.100,side*.026,.081)],
                      .008, k["brass"], radius_end=.004)
        mesh.finish(parent=hat)
        _crest(hat, self.team, k["dark"], .164, .089)

    def _tool(self, m):
        super()._tool(m)
        self.shaft = _pole(self.weapon, self.kit, 2.245)
        self.shield = empty("aspis", parent=self.body)
        self.carried.append(self.shield)
        k = self.kit
        mesh = MeshBuilder("raised bronze lip, painted bowl and lambda")

        def face(y, z, relief=0):
            return (.125-.86*(y*y+z*z)+relief, y, z)

        # Spin a closed bowl. The recessed back is visible from the rear rank.
        for i in range(48):
            arcs = [math.tau*j/48 for j in (i,i+1)]
            for r0, r1, mat in ((0,.084,self.team), (.084,.157,self.team),
                                (.157,.219,self.team), (.219,.266,self.team), (.266,.336,k["bronze"])):
                mesh.loft([[face(r*math.cos(a), r*math.sin(a), h) for r,h in
                            ((max(.001,r0),0),(r1,0),(r1,-.025),(max(.001,r0),-.025))]
                           for a in arcs], mat)
        for side in SIDES:
            for width, lift, mat in ((.042,.004,k["dark"]), (.031,.013,k["brass"])):
                mesh.loft([[face(.16*side*u+y, .172-.312*u, lift+h)
                            for y,h in ((-width,0),(width,0),(width,.01),(-width,.01))]
                           for u in (i/12 for i in range(13))], mat)
            mesh.tube([(0,.111*side,0), (.092,.111*side,0)], .012, k["bronze"])
        mesh.tube([(0,-.12,0),(0,.12,0)], .014, k["strap"])
        mesh.finish(parent=self.shield)
        for r, width in ((.26,.008),(.28,.005),(.33,.016)):
            ring(r, width, (face(r,0)[0],0,0), k["brass"], rot=FACE, segments=48, parent=self.shield)

    def _carry(self, walking, s, c, offset):
        if walking:
            self._grip(offset + Vector((.132-.09*c,-.262,.954+.042*s)), -1.154+.14*c, -.07)
            self.shaft.location.x = -.812
            self._guard(offset + Vector((.23+.074*c,.265,.893-.025*s)), .62-.10*c)
        else:
            pitch = -1.49+.029*s
            self._grip(offset + Vector((.139,-.276,.934+.018*s)), pitch)
            z = (self.body.matrix_basis @ self.weapon.location).z
            self.shaft.location.x = z/math.sin(pitch)
            self._guard(offset + Vector((.181,.271,.797+.014*s)), .86+.04*s, -.22)

    def _attack(self, t):
        # Cock the point up and draw the elbow behind the ear. The butt
        # passes well outside the crest as the point drops over the rim.
        k = army._melee_keys([
            (0, dict(body=(.588,0,.071,-.24), shaft=(.053,-.254,1.251,-.263), guard=(.316,.236,.898,.42))),
            (.18, dict(body=(.581,-.064,-.043,-.44), shaft=(-.153,-.285,1.328,-.131), guard=(.34,.159,.957,.24))),
            (.278, dict(body=(.57,-.052,.015,-.39), shaft=(-.24,-.31,1.321,.032), guard=(.412,.184,.96,.19))),
            (.38, dict(body=(.554,.014,.113,-.19), shaft=(.045,-.294,1.283,.108), guard=(.406,.23,.923,.34))),
            (.5, dict(body=(.543,.103,.264,.186), shaft=(.61,-.208,1.151,.211), guard=(.366,.319,.795,.69))),
            (.594, dict(body=(.53,.124,.309,.26), shaft=(.709,-.186,1.064,.259), guard=(.31,.35,.749,.75))),
            (.828, dict(body=(.571,.023,.115,-.076), shaft=(.224,-.264,1.192,.018), guard=(.37,.256,.927,.42))),
        ], t)
        self._plant(*k["body"], (-.23,.22), width=.121)
        self._shield_grip(k["guard"][:3], k["guard"][3])
        self._strike(self.weapon, k["shaft"][:3], k["shaft"][3], .107, (-.15,-1.22,.47))
        self.shaft.location.x = -1.132


class _TwoHands(_Soldier):
    """Solve the second wrist from the first grip and the shaft direction."""

    def _two_hands(self, point, pitch, yaw, spacing, roll=0):
        self._grip(point, pitch, yaw, roll=roll)
        support = self.weapon.matrix_basis @ Vector((spacing,0,0))
        self._ik(1, self.body.matrix_basis @ support, (-.16,.54,.49))


class Samurai(_TwoHands):
    """Two hands on a curved sword. A rising guard opens into a diagonal cut."""

    culture = "asian"
    rest = (.598, 0, .09, .107, (.151,-.162), .157)

    def _armour(self):
        b, k = self.body, self.kit
        for i in range(7):
            z = .784 + i*.044
            r = .121 + .017*math.sin(i*.47)
            w = r+.032
            _loft("breast scales", b, k["dark"], (
                (z,r,w,.009), (z+.009,r+.003,w+.003,.009),
                (z+.059,r-.003,w-.003,.007)))
            _loft("silk lacing", b, self.team, (
                (z+.014,r+.004,w+.005,.009), (z+.032,r+.003,w+.003,.009)))
        _loft("gorget", b, k["dark"], ((1.073,.127,.169,0), (1.117,.10,.121,0),
                                        (1.146,.084,.088,0)))
        # Six overlapping hip guards hang separately, with narrow open slits.
        mesh = MeshBuilder("kusazuri")
        for i in range(6):
            a = math.tau*i/6
            for j in range(4):
                r = .145 + j*.018
                z = .769 - j*.047
                def edge(u, h, v):
                    angle = a+u*.488
                    return ((r+h+.020*v)*math.cos(angle), (r+.021+h+.020*v)*math.sin(angle),
                            z-.058*v+.013*u*u)
                mesh.loft([[edge(u,h,v) for h,v in ((0,0),(0,1),(.014,1),(.014,0))]
                           for u in (t/4 for t in range(-4,5))], k["dark"])
                mesh.tube([edge(t/4,.014,.8) for t in range(-4,5)], .008,
                          k["brass"] if j == 3 else self.team)
        mesh.finish(parent=b)
        # The empty scabbard clears the rear leg as the body turns.
        sheath = MeshBuilder("saya")
        sheath.tube([(.115,.188,.781),(-.16,.202,.716),(-.392,.221,.636),(-.558,.236,.551)],
                    .022, k["dark"], radius_end=.017)
        for x in (-.029,.029,.080):
            sheath.tube([(x,.193,.757+.23*x),(x+.019,.193,.762+.23*x)], .026, k["brass"])
        self.scabbard = sheath.finish(parent=b)

    def _arms(self, m):
        super()._arms(m)
        for side, arm in zip(SIDES,self.arms):
            # Broad, flared sode move with each upper arm. Brass studs sit
            # on top of the silk cords tying the overlapping rows together.
            mesh = MeshBuilder("sode")
            for j in range(5):
                y = .056 + .018*j
                z = .053 - .047*j
                def edge(u,h,v):
                    return (.110*u, side*(y+h+.023*v-.028*u*u), z-.056*v+.007*u*u)
                mesh.loft([[edge(u,h,v) for h,v in ((0,0),(0,1),(.013,1),(.013,0))]
                           for u in (i/4 for i in range(-4,5))], self.kit["dark"])
                mesh.tube([edge(i/4,.013,.8) for i in range(-4,5)], .009,
                          self.kit["brass"] if j in (0,4) else self.team)
                for u in (-.79,0,.79):
                    mesh.tube([edge(u,.015,.22),edge(u,.015,.71)], .008, self.team)
                    mesh.box(edge(u,.023,.31),(.010,.008,.009),self.kit["brass"])
            mesh.finish(parent=arm)

    def _helm(self, hat):
        k = self.kit
        _helmet(hat, k["dark"], k["brass"])
        mesh = MeshBuilder("kabuto ribs, visor and neck plates")
        for i in range(12):
            a = math.tau*i/12
            mesh.tube([(x+r*math.cos(a), .91*r*math.sin(a), z) for x,r,z in
                       ((-.011,.109,.137), (-.011,.108,.162), (-.014,.092,.193),
                        (-.014,.06,.221), (-.014,.019,.232))], .004, k["steel"])
        for j in range(3):
            r = .121 + .018*j
            z = .133 - .047*j
            def edge(a,h,v):
                return (-.012+(r+h+.02*v)*math.cos(a), (r+h+.02*v)*math.sin(a),
                        z-.059*v+.024*math.cos(a))
            arc = [.93+(math.tau-1.86)*i/32 for i in range(33)]
            mesh.loft([[edge(a,h,v) for h,v in ((0,0), (0,1), (.009,1), (.009,0))]
                       for a in arc], k["dark"])
            mesh.tube([edge(a,.009,.88) for a in arc], .006, self.team)
        mesh.loft([[(.139-.049*u*u+dx,.105*u,.122+.014*u*u+dz)
                    for dx,dz in ((0,0),(0,.009),(-.067,.021),(-.067,.009))]
                   for u in (i/10 for i in range(-10,11))], k["dark"])
        mesh.finish(parent=hat)
        ring(.021,.006,(-.014,0,.232),k["brass"],parent=hat)
        # The maedate is an open crescent with a bevel, pointed at both ends.
        gold = MeshBuilder("gilt crescent")
        gold.loft([[(.122+x-.026*u*u, .201*u, .150+.147*u*u+h*(1.01-u*u))
                    for x,h in ((0,0),(.013,.009),(.015,.033),(.007,.047),(0,.042))]
                   for u in (i/24 for i in range(-24,25))], k["brass"])
        gold.finish(parent=hat)
        sphere(.025, (.122,0,.161), self.team, scale=(.9,1,1), parent=hat)

    def _tool(self, m):
        super()._tool(m)
        self.carried.append(self.scabbard)
        k = self.kit
        mesh = MeshBuilder("katana")
        mesh.tube([(-.199,0,0),(.055,0,0)], .016, k["dark"])
        for i in range(12):
            x = -.195+i*.021
            mesh.tube([(x,0,0),(x+.009,0,0)], .017, k["linen"])
        mesh.tube([(.046,0,0),(.061,0,0)], .059, k["brass"], sides=24)
        mesh.tube([(.061,0,0),(.085,0,0)], .022, k["bronze"])
        spine = [(.078,0,.025,.008), (.297,.003,.024,.008), (.48,.016,.021,.007),
                 (.63,.043,.020,.007), (.709,.064,.017,.006), (.775,.091,.001,.001)]
        _blade(mesh, spine, k["edge"])
        mesh.tube([(x,0,z+w) for x,z,w,h in spine], .005, k["steel"], radius_end=.001)
        mesh.finish(parent=self.weapon)

    def _carry(self, walking, s, c, offset):
        if walking:
            self._two_hands(offset+Vector((.304+.037*c,-.082+.066*s,.937+.043*s)),
                            -.71-.122*s, -.40+.164*c, -.127)
        else:
            self._two_hands(offset+Vector((.318,-.082,.957+.022*s)), -.536-.095*s, -.19, -.127)

    def _attack(self, t):
        # The hips initiate the cut. Let the point trail the hands on
        # the way up, then pass through the target without pausing there.
        k = army._melee_keys([
            (0, dict(body=(.589,0,.084,.12), hands=(.329,-.073,.902), blade=(-.53,-.2,.07))),
            (.16, dict(body=(.596,-.018,.041,-.23), hands=(.264,-.142,1.124), blade=(-1.21,-.52,.09))),
            (.30, dict(body=(.574,-.052,-.019,-.49), hands=(.155,-.192,1.277), blade=(-1.85,-.71,.19))),
            (.419, dict(body=(.568,.012,.11,-.26), hands=(.388,-.134,1.201), blade=(-1.05,-.56,.34))),
            (.52, dict(body=(.552,.085,.239,.19), hands=(.569,.009,.98), blade=(-.027,.022,.72))),
            (.668, dict(body=(.541,.108,.252,.604), hands=(.438,.21,.758), blade=(.409,1.06,1.06))),
            (.79, dict(body=(.556,.062,.172,.423), hands=(.388,.147,.787), blade=(.29,.785,.82))),
        ], t)
        self._plant(*k["body"], (.202,-.202), width=.183)
        pitch,yaw,roll = k["blade"]
        self._strike(self.weapon, k["hands"], pitch, yaw, (-.15,-1.22,.47), roll, support=-.127)


class Tercio(_TwoHands):
    """A pikeman at the shoulder, then braced with the left foot forward."""

    rest = (.637, 0, .021, -.048, (-.085,.087))

    def _armour(self):
        b, k = self.body, self.kit
        _loft("peascod breastplate", b, k["steel"], (
            (.788,.118,.148,.011), (.844,.143,.151,.027),
            (.923,.141,.157,.023), (.994,.132,.168,.014),
            (1.068,.112,.167,-.002), (1.109,.082,.126,-.003),
            (1.126,.069,.089,0)),
            lambda x,y,z,a: (x+.014*max(0,math.cos(a))**14,y,z), 48)
        trim = MeshBuilder("gilt fluting")
        trim.tube([(.142,0,.788), (.183,0,.844), (.178,0,.923), (.160,0,.994),
                   (.124,0,1.068), (.093,0,1.109)], .006, k["edge"])
        for side in SIDES:
            trim.tube([(.102,side*.093,1.034), (.095,side*.102,1.082),
                       (.043,side*.099,1.108), (-.029,side*.096,1.117),
                       (-.096,side*.093,1.073)], .015, k["strap"])
            trim.box((.111,side*.095,1.052),(.017,.038,.023),k["brass"], (0,.32,0))
        trim.finish(parent=b)
        # Folded white collar and a bright diagonally wrapped waist sash.
        _loft("ruff", b, k["linen"], (
            (1.101,.073,.089,0), (1.128,.109,.128,0),
            (1.139,.104,.118,0), (1.143,.074,.077,0)),
            lambda x,y,z,a: (x,y,z+.006*math.sin(24*a)), 96)
        _loft("waist sash", b, self.team, (
            (.730,.134,.151,.01), (.749,.139,.157,.01), (.787,.13,.15,.011),
            (.806,.135,.15,.012)), lambda x,y,z,a: (x,y,z+.035*math.sin(a)))
        sphere(.044, (-.047,.151,.782), self.team, scale=(.92,.93,1.22), parent=b)
        tails = MeshBuilder("sash tails")
        for j in range(2):
            tails.loft([[(x+u,y+v,z) for u,v in ((-.036,0),(0,.009),(.036,0),
                                                   (.036,-.009),(-.036,-.009))]
                        for x,y,z in ((-.052,.158,.783), (-.082-.032*j,.186,.667),
                                      (-.078-.122*j,.192,.493+.056*j))], self.team)
        tails.finish(parent=b)

    def _legs(self, m):
        super()._legs(m)
        for leg in self.legs:
            _loft("trunk hose", leg, self.team, (
                (-.19,.079,.074,.002), (-.154,.096,.078,.006), (-.088,.099,.082,.001),
                (-.023,.092,.078,-.005), (.023,.076,.06,-.011)), sculpt._fold)
            ring(.075,.012,(0,0,-.189), self.kit["dark"], parent=leg)

    def _head(self, m):
        super()._head(m)
        from medieval_people import _beard
        _beard(self.head, self.ink, .047)

    def _helm(self, hat):
        k = self.kit
        _helmet(hat, k["steel"], k["brass"])
        # The upturned points of the brim continue the line of the comb.
        mesh = MeshBuilder("morion")
        def brim(a, outer, lift):
            x = math.cos(a)
            return (-.011+(.105+outer*.078)*x, (.095+outer*.039)*math.sin(a),
                    .122+outer*(.078*x**4-.016)+lift)

        angles = [math.tau*i/48 for i in range(49)]
        mesh.loft([[brim(a,r,h) for r,h in ((0,0),(1,0),(1,.009),(0,.009))]
                   for a in angles], k["steel"])
        mesh.tube([brim(a,1,.007) for a in angles], .006, k["brass"])
        ridge = []
        for i in range(29):
            a = math.pi*i/28
            x,z = -.011+.127*math.cos(a), .149+.191*math.sin(a)
            ridge.append([(x,-.006,z), (x,.006,z), (x*.72,.019,.140), (x*.72,-.019,.140)])
        mesh.loft(ridge, k["steel"])
        mesh.tube([row[0] for row in ridge], .008, k["brass"])
        for side in SIDES:
            mesh.tube([(-.001,side*.102,.12), (.019,side*.082,.051),
                       (.044,side*.049,.005), (.042,0,-.004)], .006, k["strap"])
        mesh.finish(parent=hat)
        for i in range(12):
            a = i*math.tau/12
            sphere(.007, (-.011+.108*math.cos(a),.097*math.sin(a),.142), k["brass"], parent=hat)

    def _arms(self, m):
        self.sleeve = self.kit["linen"]
        super()._arms(m)
        for arm in self.arms:
            mesh = MeshBuilder("slashed and puffed doublet")
            for i in range(16):
                a = math.tau*i/16
                rows = []
                for z,r in ((.029,.042),(.002,.081),(-.054,.097),(-.107,.095),
                            (-.15,.08),(-.176,.06)):
                    t = a+z*1.1
                    rows.append([(w*math.cos(t+u),w*math.sin(t+u),z)
                                 for u,w in ((-.207,r-.024),(-.207,r-.005),(0,r),
                                             (.207,r-.005),(.207,r-.024))])
                mesh.loft(rows, self.team if i%2==0 else self.kit["linen"], smooth=True)
            mesh.finish(parent=arm)
            ring(.06,.007,(0,0,-.18),self.kit["brass"],parent=arm)

    def _tool(self, m):
        super()._tool(m)
        self.shaft = _pole(self.weapon, self.kit, 2.72, pike=True)

    def _carry(self, walking, s, c, offset):
        if walking:
            self._grip(offset+Vector((.142-.048*c,-.283,.982+.03*s)), -1.38+.1*c, -.076)
            self.shaft.location.x = -.79
            self._ik(1, offset+Vector((.089+.209*c,.269,.693+.045*s)), (-.27,.59,.45))
        else:
            pitch = -1.54+.026*s
            self._grip(offset+Vector((.131,-.27,.979+.018*s)), pitch)
            self.shaft.location.x = (self.body.matrix_basis @ self.weapon.location).z/math.sin(pitch)
            self._ik(1, offset+Vector((.074,.176,.775+.008*c)), (-.254,.47,.61))
        closed, loose = self.hands[1]
        closed.hide_render, loose.hide_render = True, False

    def _attack(self, t):
        # As the head comes down, take the shaft further forward. The rear
        # hand drives the pike under the arm while the front hand guides it.
        k = army._melee_keys([
            (0, dict(body=(.603,0,.047,-.244), grip=(.165,-.214,.905), shaft=(-1.065,.21,.406))),
            (.18, dict(body=(.573,-.047,.071,-.53), grip=(-.072,-.266,.792), shaft=(-.426,.278,.478))),
            (.302, dict(body=(.55,-.093,.015,-.683), grip=(-.205,-.285,.705), shaft=(-.152,.262,.515))),
            (.43, dict(body=(.544,.036,.194,-.546), grip=(.087,-.285,.765), shaft=(-.119,.251,.455))),
            (.56, dict(body=(.533,.123,.281,-.443), grip=(.337,-.246,.846), shaft=(-.046,.261,.36))),
            (.68, dict(body=(.535,.098,.22,-.477), grip=(.274,-.257,.807), shaft=(.035,.256,.392))),
            (.824, dict(body=(.567,-.018,.108,-.42), grip=(-.018,-.267,.795), shaft=(-.174,.266,.485))),
        ], t)
        self._plant(*k["body"], (-.232,.23), width=.125)
        pitch,yaw,spacing = k["shaft"]
        self._strike(self.weapon, k["grip"], pitch, yaw, (-.13,-1.04,1.36), support=spacing)
        self.shaft.location.x = -.98
