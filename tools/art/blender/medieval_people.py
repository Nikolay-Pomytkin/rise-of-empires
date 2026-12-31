"""Medieval citizens, scout and merchant shared by the map, portraits and study."""

import math

from mathutils import Matrix, Vector

import citizen_sculpt as sculpt
import merchant
import people_finish
from citizen_sculpt import _dye, _loft, _pleats, _stroke
from kit import MeshBuilder, box, cylinder, empty, ring, sphere
from miniature_citizen import _cycle, _hermite
from stride_study import Runner


def breath_time(t):
    """Lift the chest a little faster than it settles. Keep the rest key at zero."""
    return t + .035 * (1 - math.cos(math.tau*t))


def glance(head, t, turn=.12):
    """Look a little farther to one side. Let the chin dip on the way back."""
    angle = math.tau*t
    side, dip = math.sin(angle), 1 - math.cos(angle)
    head.rotation_euler.x -= .018 * side
    head.rotation_euler.y += .021 * dip - .011 * side
    head.rotation_euler.z += turn * (side + .14*dip - .10*math.sin(2*angle))


def _locks(head, dye, count, radius, rear_only=False):
    for i in range(count):
        a = math.tau * i / count
        x, y = math.cos(a), math.sin(a)
        if rear_only and x > .32:
            continue
        z = .112 + .051 * x + .008 * math.sin(7 * a)
        sphere(radius, (.087 * x - .012, .070 * y, z), dye, parent=head,
               scale=(1, 1, 1.3 + .34 * math.sin(5 * a)))


def _beard(head, dye, length):
    # Follow the jaw back to the ears. Leave the upper lip free.
    curls = MeshBuilder("whiskers")
    for i in range(-13, 14):
        t = i / 13
        y = .064 * t
        x = .083 - .061 * t ** 2
        z = .032 + .045 * abs(t) ** 3
        _stroke(curls, dye, [(x, y, z), (x + .002, y, z - .019),
                             (x, y * .83, z - .024 - length * (1 - t * t) + .004 * math.cos(i * 2))],
                .011, .004)
    for side in (-1, 1):
        _stroke(curls, dye, [(.087, .002 * side, .049), (.091, .017 * side, .046),
                             (.084, .032 * side, .035)], .007, .011)
    curls.finish(parent=head)


def _brim(rig, fabric, radius, height):
    def turn(x, y, z, a):
        return x, y, z + .11 * x + .021 * math.cos(2 * a + .6) * (y / radius) ** 2

    _loft("turned brim", rig.hat_pivot, fabric, (
        (.149, radius * .98, radius * .94, 0), (.155, radius, radius * .96, 0),
        (.162, radius * .96, radius * .92, 0), (.171, .106, .095, -.006),
        (height - .009, .100, .088, -.017), (height, .087, .077, -.019),
        (height + .005, .055, .051, -.020)), turn, 48)
    _loft("hat ribbon", rig.hat_pivot, rig.team, (
        (.169, .109, .097, -.007), (.194, .106, .096, -.010)), turn, 48)


def _strap(rig, side):
    seams = MeshBuilder("leather harness")
    path = [(-.207, 1.10), (-.075, 1.137), (.016, 1.126), (.131, 1.044),
            (.142, .965), (.124, .842), (.063, .805)]
    _stroke(seams, rig.ink, [(x, .086 * side, z) for x, z in path], .016)
    _stroke(seams, rig.gold, [(.125, .086 * side, .93), (.129, .086 * side, .952)], .017)
    seams.finish(parent=rig.body)


class European(Runner):
    CULTURE = "european"
    WIDTH = 1.04
    SHOULDER_Y = .155
    HEAD_SCALE = (.99, .98, 1.06)
    SKIN = ((.88, .50, .32), (.61, .257, .125))

    def __init__(self):
        self.hands = []
        super().__init__()

    def pose(self, anim, t):
        super().pose(anim, t)
        for grip, relaxed in self.hands:
            grip.hide_render = anim == "idle" or (anim == "kneel" and t == 0)
            relaxed.hide_render = not grip.hide_render

    def _drape(self, twist, lift):
        super()._drape(twist, lift)
        # Push the skirt out over the leading quadriceps. The two panels
        # follow their respective thighs independently as the body twists.
        inv = self.body.matrix_basis.inverted()
        for leg in self.legs:
            thigh = inv @ leg.matrix_basis
            centre = thigh @ Vector((0, 0, -.115))
            # Raise the leading edge along the thigh normal when a high
            # knee would otherwise push through the front of the coat.
            forward = thigh.to_3x3().col[0]
            for mesh, rest in self.skirt:
                for index, p in rest:
                    v = mesh.vertices[index].co
                    if p.x < -.02 or p.z > .72:
                        continue
                    rr = ((v.y - centre.y) / .098)**2 + ((v.z - centre.z) / .145)**2
                    if rr < 1:
                        v.x = max(v.x, centre.x + .109 * math.sqrt(1 - rr))
                    if forward.z > .35 and p.x > .03:
                        side = (v.y - centre.y) / .098
                        if abs(side) < 1:
                            surface = .093 * math.sqrt(1 - side*side)
                            gap = surface - forward.dot(v - centre)
                            if gap > 0:
                                v += forward * gap
                mesh.update()

    def _head(self, m):
        sculpt.head(self, m, self._dress)
        self.head.scale = self.HEAD_SCALE

    def _dress(self, head, hair):
        chestnut = _dye("chestnut", (.245, .079, .028), (.072, .024, .008))
        _locks(head, chestnut, 17, .020, True)
        straw = _dye("rushes", (.83, .509, .152), (.37, .16, .031), 32)
        _brim(self, straw, .165, .224)
        # One spray of rye tucked behind the band.
        rye = MeshBuilder("rye")
        for j in range(3):
            _stroke(rye, self.gold, [(.035, -.096, .173), (-.041, -.095, .206),
                                     (-.101 - .009 * j, -.089, .223 + .017 * j)], .004, .009)
        rye.finish(parent=self.hat_pivot)

    def _torso(self, m):
        sculpt.wardrobe(self)
        self.skin = _dye(type(self).__name__ + "_skin", *self.SKIN, 5)
        self.ink = _dye("harness", (.162, .062, .028), (.043, .016, .008))
        self.edge = _dye("welt", (.405, .19, .066), (.156, .067, .027))
        self.gold = _dye("honey", (.99, .602, .136), (.53, .212, .028))
        self.cream = _dye("flax", (.94, .81, .59), (.67, .46, .28), 14)
        self.rust = _dye("clay", (.56, .105, .044), (.241, .032, .01))
        self._tailor()
        people_finish.belt(self)
        b = self.body
        w = self.WIDTH
        _loft("belt", b, self.ink, ((.744, .109*w, .132*w, .012),
                                    (.795, .109*w, .132*w, .012)))
        box((.014, .061, .040), (.014 + .11*w, 0, .767), self.gold, parent=b)
        box((.017, .043, .024), (.014 + .11*w, 0, .767), self.ink, parent=b)

    def _tunic(self, cloth, border, drop):
        w = self.WIDTH
        # Extra cross sections above the cinch let the fabric gather
        # diagonally over the belt and release again over the ribs.
        levels = sorted({z for z, *_ in sculpt._JACKET} | {.795+i*.008 for i in range(22)})
        rows = []
        for z in levels:
            rx, ry, x = sculpt._profile(sculpt._JACKET, z)
            rows.append((z - drop * max(0, (.75 - z) / .125), rx*w, ry*w, x))

        def folds(x, y, z, a):
            x, y, z = _pleats(x, y, z, a)
            pull = z - .855 + .034*math.sin(a-.9) + .017*math.cos(3*a)
            amplitude = .008 * math.exp(-((z-.858)/.079)**2)
            crease = amplitude * (math.cos(92*pull) + .32*math.cos(185*pull))
            return x + crease*math.cos(a), y + crease*math.sin(a), z
        # Use a single skin for the band and coat so stretching the
        # garment over a knee can never separate the two edges.
        coat = _loft("fitted tunic", self.body, cloth, rows, folds, 40)
        mesh = coat.data
        mesh.materials.append(border)
        for face in mesh.polygons:
            if max(face.vertices) < 80:
                face.material_index = 1
        self.skirt = [(mesh, [(v.index, v.co.copy()) for v in mesh.vertices if v.co.z < .75])]

    def _tailor(self):
        self.linen = self.ink
        self.trouser = _dye("hose", (.334, .209, .118), (.102, .066, .034))
        self._tunic(self.team, self.rust, .049)
        _loft("folded collar", self.body, self.cream, (
            (1.065, .139, .161, -.003), (1.110, .109, .141, -.003),
            (1.141, .068, .072, 0)), lambda x, y, z, a: (x, y, z - .049 * max(0, math.cos(a))**6))
        ties = MeshBuilder("neck lacing")
        for i in range(3):
            for side in (-1, 1):
                _stroke(ties, self.gold, [(.136, .018*side, 1.022 - .024*i),
                                          (.137, -.018*side, .999 - .024*i)], .003)
        ties.finish(parent=self.body)
        pouch = empty("belt pouch", (.093, -.106, .706), parent=self.body)
        pouch.rotation_euler.z = -.66
        _loft("leather pouch", pouch, self.ink, (
            (-.055, .024, .040, .002), (-.047, .038, .056, 0),
            (.013, .039, .061, 0), (.044, .022, .051, 0)))
        _loft("flap", pouch, self.edge, (
            (.001, .042, .061, .002), (.028, .039, .063, .002), (.047, .022, .052, 0)),
            lambda x,y,z,a: (x, y, z - .016*max(0,math.cos(a))**3))
        box((.009, .020, .047), (.044, 0, .001), self.ink, parent=pouch)
        sphere(.007, (.05, 0, -.012), self.gold, parent=pouch)


class Mediterranean(European):
    CULTURE = "mediterranean"
    WIDTH = .965
    SHOULDER_Y = .141
    HEAD_SCALE = (1.015, 1.08, .966)
    SKIN = ((.583, .254, .125), (.327, .123, .048))

    def _dress(self, head, hair):
        _locks(head, hair, 21, .021)
        _beard(head, hair, .026)
        sphere(.086, (-.019, 0, .168), hair, scale=(1.05, 1.04, .72), parent=head)
        for i in range(14):
            a = i * math.tau / 14
            sphere(.025, (.072 * math.cos(a) - .012, .067 * math.sin(a), .196 + .009 * math.sin(4*a)),
                   hair, parent=head)
        for z, angle, cloth in ((.141, .13, self.cream), (.155, -.19, self.team), (.173, .10, self.cream)):
            _loft("wound linen", self.hat_pivot, cloth, (
                (z-.011, .110, .094, -.009), (z, .116, .10, -.009), (z+.011, .111, .095, -.009)),
                lambda x, y, z, a: (x, y, z + angle*y + .021*x), 36)

    def _tailor(self):
        self._tunic(self.cream, self.team, .075)
        self.trouser = self.linen
        # Map concentric pleats to sections of the chest. The bias runs
        # from the shoulder on the right down to the opposite hip.
        bands = MeshBuilder("draped shoulder cloth")

        def loop(offset):
            for j in range(64):
                angle = math.tau * j / 64
                x, y = math.cos(angle), math.sin(angle)
                z = .968 - .154*y + offset
                rx, ry, cx = sculpt._profile(sculpt._JACKET, z)
                fold = .014 + .003 * math.sin(201 * offset + 3 * x)
                yield cx + (rx*self.WIDTH + fold)*x, (ry*self.WIDTH + fold)*y, z

        for i in range(20):
            a, b = (i - 10) * .005, (i - 9) * .005
            mat = self.gold if i in (1, 18) else self.team
            bands.loft([list(loop(a)), list(loop(b))], mat, smooth=True, cap=False)
        bands.finish(parent=self.body)
        sphere(.023, (.116, -.071, 1.043), self.gold, scale=(.48, 1, 1), parent=self.body)


class Scout(European):
    BUILDS = False
    WIDTH = .93
    SHOULDER_Y = .14
    HEAD_SCALE = (.97, .95, 1.02)
    SKIN = ((.68, .336, .19), (.39, .15, .066))
    STRIDE_TILES = 3.30
    GROUND = STRIDE_TILES / Runner.MODEL_SCALE
    WALK_FPS = Runner.WALK_FRAMES * 2 / STRIDE_TILES
    STANCE = Runner.STANCE * Runner.GROUND / GROUND

    def _dress(self, head, hair):
        # Open crescent sections, cut well back at the cheek. Extend the
        # crown behind the head and turn its point down over the bedroll.
        hood = MeshBuilder("hood and lining")
        panels = []
        for z, rx, ry, cx, gap in (
            (-.067, .146, .176, -.016, .04), (-.008, .122, .126, -.035, .36),
            (.040, .130, .115, -.031, .70), (.093, .144, .111, -.026, .74),
            (.148, .147, .110, -.017, .45), (.173, .144, .109, -.014, .02),
            (.209, .122, .098, -.028, .001), (.237, .093, .066, -.052, .001),
            (.243, .066, .040, -.092, .001), (.221, .033, .025, -.151, .001),
            (.184, .009, .008, -.184, .001)):
            panels.append([(cx + rx * math.cos(a), ry * math.sin(a), z + .009*math.cos(3*a))
                           for a in (gap + (math.tau - 2*gap)*i/32 for i in range(33))])
        hood.loft([row + [(x-.004, y*.96, z) for x, y, z in reversed(row)]
                   for row in panels], self.team, smooth=True)
        _stroke(hood, self.gold, [row[0] for row in panels[:6]] + [row[-1] for row in panels[5::-1]], .004)
        hood.finish(parent=head)

    def _tailor(self):
        forest = _dye("pine", (.087, .154, .113), (.021, .043, .032))
        self.linen = self.ink
        self.trouser = forest
        self._tunic(forest, self.ink, 0)
        _loft("mantle", self.body, self.team, (
            (1.007, .134, .216, -.007), (1.08, .122, .205, -.014),
            (1.117, .114, .140, -.011), (1.146, .091, .093, -.008)))
        self.cape = empty("cloak", (-.105, 0, 1.085), parent=self.body)
        cloth = MeshBuilder("pleated travelling cloak")
        for k, material in enumerate((self.team, self.gold, self.team)):
            panels = []
            for u in ((0, .28, .56, .76, .91), (.91, .934), (.934, 1))[k]:
                edge = []
                for j in range(29):
                    v = j/14 - 1
                    x = .076*v*v - .139*u + (.009 + .012*u)*math.sin(13*v)
                    y = (.175 + .088*u)*v
                    z = -.566*u + .068*u*v*v + .009*math.sin(9*v)
                    edge.append((x, y, z))
                panels.append(edge + [(x+.009, y, z) for x, y, z in reversed(edge)])
            cloth.loft(panels, material, smooth=True)
        cloth_mesh = cloth.finish(parent=self.cape).data
        self.cloth = cloth_mesh, [v.co.copy() for v in cloth_mesh.vertices]
        for side in (-1, 1):
            _strap(self, side)
        box((.126, .201, .245), (-.244, 0, .96), self.ink, parent=self.body)
        merchant._rolled_rug(merchant.mats(), self.body, (-.226, 0, 1.146), .388, .068)
        for side in (-1, 1):
            ring(.069, .010, (-.226, side*.111, 1.146), self.ink,
                 rot=(math.pi/2, 0, 0), parent=self.body)

    def _hip_height(self, t):
        return _cycle(t * 2, (.609, .565, .573, .614, .650, .665, .662, .643))

    def _trunk(self, t):
        roll, lean, yaw = super()._trunk(t)
        return roll, lean + .15, yaw * 1.12

    def pose(self, anim, t):
        super().pose(anim, breath_time(t) if anim == "idle" else t)
        # A wave travels from the shoulders to the hem. Use the same
        # continuous function across all three material strips.
        mesh, rest = self.cloth
        for v, p in zip(mesh.vertices, rest):
            length = max(0, -p.z/.566)
            phase = math.tau*t - 3.7*length + 4*p.y
            amp = length**2 * (1 if anim == "walk" else .16)
            v.co = p + Vector((.048*amp*math.sin(phase), .012*amp*math.cos(phase),
                               .024*amp*math.sin(phase*2)))
        mesh.update()
        if anim == "walk":
            self.cape.rotation_euler = (.098*math.sin(math.tau*t), .44 + .11*math.sin(2*math.tau*t-.8),
                                        .15*math.sin(math.tau*t-.4))
        else:
            self.cape.rotation_euler = (0, .055, 0)
            if anim == "idle":
                glance(self.head, t, .35)


class Merchant(European):
    BUILDS = False
    WIDTH = 1.155
    SHOULDER_Y = .17
    HEAD_SCALE = (1.06, 1.13, 1.03)
    SKIN = ((.674, .30, .14), (.34, .124, .067))
    STRIDE_TILES = 1.68
    GROUND = STRIDE_TILES / Runner.MODEL_SCALE
    WALK_FPS = Runner.WALK_FRAMES * 2 / STRIDE_TILES
    STANCE = .508
    LAND = .375
    STAFF_DOWN = .415
    GRIP_HEIGHT = .803
    PALM = Vector((0, .014, -.021))
    GROUNDED = True
    LAT_AMP = .021

    def _boat(self, m):
        super()._boat(m)
        # Leave the space behind the rower clear for the pack.
        for part in self.boat.copy():
            if part.location.x < -.38:
                self.boat.remove(part)
                merchant.show(part, False)

    def _hip_x(self, q):
        return .027 * math.cos(math.tau * q)

    def _foot_pitch(self, u):
        if u < .18:
            return _hermite(.21, 0, -.31, 0, u/.18)
        if u < .58:
            return 0
        return _hermite(0, -1.19, 0, -1.35, (u-.58)/.42)

    def _dress(self, head, hair):
        grey = _dye("pepper", (.31, .23, .183), (.095, .068, .042))
        _locks(head, grey, 19, .022, True)
        _beard(head, grey, .080)
        _brim(self, _dye("wine", (.26, .043, .056), (.102, .012, .018)), .195, .257)

    def _tailor(self):
        self._tunic(self.rust, self.gold, .051)
        self.trouser = self.ink
        _loft("standing collar", self.body, self.ink, (
            (1.102, .105, .132, -.005), (1.134, .079, .086, 0), (1.157, .070, .073, .003)))
        placket = MeshBuilder("bound coat opening")
        for y, mat, width in ((0, self.ink, .017), (-.014, self.gold, .0025), (.014, self.gold, .0025)):
            path = []
            for i in range(35):
                z = .787 + i*.010
                radius, _, centre = sculpt._profile(sculpt._JACKET, z)
                path.append((centre + radius*self.WIDTH + .006, y, z))
            _stroke(placket, mat, path, width)
        for z in (.924, .992, 1.060):
            r, _, cx = sculpt._profile(sculpt._JACKET, z)
            x = cx + r*self.WIDTH + .012
            _stroke(placket, self.edge, [(x-.011, -.045, z), (x+.014, 0, z),
                                         (x-.011, .045, z)], .006)
            sphere(.009, (x+.012, 0, z), self.gold, parent=self.body)
        placket.finish(parent=self.body)
        m = merchant.mats()
        m["frame"] = _dye("walnut", (.275, .132, .051), (.124, .048, .017))
        m["wood"] = _dye("cedar", (.425, .196, .055), (.167, .068, .023))
        self.pack, self.kettle = merchant.pack(m, self.body, (-.166, 0, .614))
        people_finish.cargo(self, m)
        self.pack.scale = (.93, .94, .92)
        for side in (-1, 1):
            _strap(self, side)
        self.staff = empty("walking stick", parent=self.root)
        cylinder(.016, 1.51, (0, 0, .755), m["timber"], radius_top=.013, parent=self.staff)
        for z in (.027, .932, 1.46):
            cylinder(.019, .05, (0, 0, z), self.gold, parent=self.staff)
        sphere(.026, (0, 0, 1.51), self.ink, parent=self.staff)

    def _hip_height(self, t):
        return _cycle(t*2, (.521, .535, .570, .590, .596, .592, .566, .535))

    def _leg_angles(self, q):
        if q <= self.STANCE:
            return self._stance_angles(q)
        # Let the heel rise quickly off the toe, then pass close to the
        # road under the pack. Avoid overreaching behind the planted foot.
        duration = 1 - self.STANCE
        u = (q - self.STANCE) / duration
        x0, z0, p0 = self._stance_ankle(self.STANCE)
        x1, z1, p1 = self._stance_ankle(0)
        dx = -self.GROUND * duration
        x = _hermite(x0, x1, -.09, dx * .74, u)
        z = _hermite(z0, z1, .41, -.38, u) - .064 * math.sin(math.pi*u)**2
        pitch = _hermite(p0, p1, -.62, -.51, u)
        rise = self._hip_height(q) + self._hip_drop(q) - z
        thigh, knee = self._leg_to(x - self._hip_x(q), -math.hypot(rise, self._ankle_offset(q)))
        return thigh, knee, pitch

    def _trunk(self, t):
        step = math.tau * t
        return (.056 * math.sin(step + .38), .238 + .018 * math.sin(2*step - .40),
                -.088 * math.cos(step + .12))

    def _run_arm(self, i, q, side, body):
        pass  # Both arms are solved against the load and walking stick below.

    def pose(self, anim, t):
        super().pose(anim, t)
        moving = anim == "walk"
        merchant.show(self.staff, anim != "row")
        if anim == "row":
            self.pack.location.z = .621
            self.pack.rotation_euler = (0, -.064, 0)
            self.kettle.rotation_euler = (0, 0, 0)
            return
        u = (t + .5) % 1
        down = self.STAFF_DOWN
        reach = .553
        if not moving:
            self._stand(.632, .14, .04*math.sin(math.tau*breath_time(t)), feet=(-.08, .11))
            if anim == "idle":
                glance(self.head, t, .16)
            x, lift = .366, 0
        elif u < down:
            x, lift = reach - self.GROUND*u, 0
        else:
            w = (u - down) / (1 - down)
            dx = -self.GROUND*(1-down)
            x = _hermite(reach - self.GROUND*down, reach, dx, dx, w)
            lift = .053*math.sin(math.pi*w)**2
        tip = Vector((x, -.278, lift))
        # A fixed point on the staff, including while lifting its tip.
        direction = Vector((.312 + .27*(x-.23), -.243, .793 + .55*lift)) - tip
        merchant._aim(self.staff, tip, direction)
        axis = direction.normalized()
        grip = tip + axis * self.GRIP_HEIGHT
        # The aperture through the curled fingers runs across the palm.
        # Align that axis with the shaft, keeping the thumb on top.
        toward_elbow = Vector((-1, .06, 0))
        y = toward_elbow.cross(axis).normalized()
        basis = Matrix((axis, y, axis.cross(y))).transposed()
        inv = self.body.matrix_basis.inverted()
        forearm = self._hold(0, inv @ (grip - basis @ self.PALM), Vector((-.44, -.28, -1)))
        self.wrists[0].rotation_euler = (forearm.inverted().to_matrix() @ inv.to_3x3() @ basis).to_euler()
        self._hold(1, Vector((.155, .102, .922)), Vector((-.20, .51, -1)))
        amplitude = 1 if moving else .22
        # Delay the pack relative to shoulder lift. Its bottom bears on
        # the belt, limiting the swing of the heavier lower chest.
        self.pack.location.z = .621 - amplitude*.012*math.sin(2*math.tau*t - .56)
        self.pack.rotation_euler = (-amplitude*.024*math.sin(math.tau*t-.56),
                                    -.064 - amplitude*.026*math.sin(2*math.tau*t-.97),
                                    amplitude*.043*math.cos(math.tau*t-.57))
        self.kettle.rotation_euler = (amplitude*.19*math.sin(math.tau*t), amplitude*.13*math.sin(2*math.tau*t+.65), 0)
        for closed, relaxed in self.hands:
            closed.hide_render, relaxed.hide_render = False, True
        sculpt.deform(self)

    def _hold(self, index, hand, pole):
        # Guide the elbow down and away from the ribs even when the
        # stick passes under the shoulder. Both arm segments are equal.
        shoulder = Vector((0, self.SHOULDER_Y * (2*index - 1), self.SHOULDER_Z))
        line = hand - shoulder
        pole = (pole - pole.project(line)).normalized()
        upper = line/2 + pole * math.sqrt(self.ELBOW**2 - line.length_squared/4)
        arm = upper.to_track_quat("-Z", "Y")
        self.arms[index].rotation_euler = arm.to_euler()
        forearm = (line - upper).to_track_quat("-Z", "X" if index else "Y")
        self.elbows[index].rotation_euler = (arm.inverted() @ forearm).to_euler()
        return forearm
