"""The Modern era's citizen (about 1940 to today), one look for every
culture: see modern.py and render_all.py, "Eras". `render_all` renders
`Citizen` as `citizen_modern`, with every citizen animation, and every
culture's citizens wear it in the era.

A worker on a site: a high-visibility vest in the team colour, with
reflective bands, over a charcoal T-shirt, jeans, tan work boots and a
yellow hard hat. The rig and the boat are the plain citizen's, and so are
the animations, by name, but the work is done with power tools (see
"Power tools" below): a chainsaw (`chop`), a jackhammer (`mine`), a seed
spreader cranked on the chest (`sow`), a brush cutter (`reap`), a circular
saw (`saw`) and a nail gun (`hammer`). The oil worker turns the same
valve (`service`) as the Industrial worker.
"""

import math
import random

import bpy
from mathutils import Euler, Vector

from industrial_units import _brim, _dome, _no_shadow
from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere
from models import _lerp, _smooth, show
from oil_service import OilWorker


def mats():
    """The worker's clothes, under names of their own (`kit.paint` keeps one
    material per name)."""
    return {
        "tee": paint("modcit_tshirt", (0.2, 0.21, 0.23), (0.12, 0.13, 0.14), scale=10),
        "denim": paint("modcit_denim", (0.23, 0.31, 0.46), (0.14, 0.19, 0.3), scale=22),
        "seam": paint("modcit_denim_seam", (0.62, 0.48, 0.26), (0.46, 0.34, 0.16), scale=10),
        "boots": paint("modcit_boots", (0.56, 0.38, 0.2), (0.4, 0.26, 0.12), scale=12, roughness=0.75),
        "sole": paint("modcit_sole", (0.1, 0.09, 0.08), (0.05, 0.05, 0.04), roughness=0.8),
        "belt": paint("modcit_belt", (0.16, 0.11, 0.07), (0.09, 0.06, 0.04), scale=8, roughness=0.5),
        "steel": paint("modcit_buckle", (0.66, 0.67, 0.68), (0.46, 0.47, 0.48), roughness=0.3, metallic=0.8),
        "reflective": paint("modcit_reflective", (0.56, 0.57, 0.58), (0.46, 0.47, 0.48), scale=40, roughness=0.22, metallic=0.55),
        "hard_hat": paint("modcit_hard_hat", (0.98, 0.68, 0.04), (0.86, 0.52, 0.02), scale=5, roughness=0.35),
        "tape": paint("modcit_tape_measure", (0.9, 0.72, 0.12), (0.7, 0.52, 0.06), roughness=0.4),
        "black": paint("modcit_black", (0.07, 0.07, 0.07), (0.03, 0.03, 0.03), roughness=0.5),
    }


def _band(name, points, normals, width, thickness, mat, parent):
    """A flat strap along `points`, lying on a surface whose outward normal
    at each point is in `normals`."""
    mb = MeshBuilder(name)
    pts = [Vector(p) for p in points]
    loops = []
    for k, p in enumerate(pts):
        d = (pts[min(k + 1, len(pts) - 1)] - pts[max(k - 1, 0)]).normalized()
        n = Vector(normals[k]).normalized()
        n = (n - d * n.dot(d)).normalized()
        w = n.cross(d).normalized() * (width / 2)
        t = n * thickness
        loops.append([p - w, p + w, p + w + t, p - w + t])
    mb.loft(loops, mat)
    return mb.finish(parent=parent)


class Citizen(OilWorker):
    """`models.Citizen`, always on its European branch, dressed as a worker
    of today."""

    def __init__(self, culture="european"):
        self.dress = mats()
        super().__init__("european")

    def _torso(self, m):
        b, team, d = self.body, m["team"], self.dress
        # Jeans up to the waist, round the seat, with a belt.
        cylinder(0.128, 0.18, (0, 0, 0.73), d["denim"], verts=20, radius_top=0.122, parent=b)
        sphere(0.127, (0, 0, 0.665), d["denim"], scale=(0.96, 1.0, 0.5), parent=b)
        cylinder(0.125, 0.034, (0, 0, 0.8), d["belt"], verts=20, parent=b)
        box((0.012, 0.046, 0.04), (0.126, 0, 0.8), d["steel"], parent=b)  # buckle
        for side in (-1, 1):
            # Back pockets, stitched.
            box((0.012, 0.06, 0.07), (-0.124, 0.05 * side, 0.72), d["denim"], rot=(0, 0.08, 0), parent=b)
            ring(0.124, 0.0025, (0, 0, 0.765), d["seam"], parent=b)
        # A tape measure clipped to the belt on the right hip.
        box((0.05, 0.026, 0.05), (0.02, -0.136, 0.77), d["tape"], parent=b)
        cylinder(0.012, 0.03, (0.02, -0.15, 0.77), d["black"], verts=10, rot=(math.pi / 2, 0, 0), parent=b)
        # The T-shirt, its sleeves and shoulders showing past the vest.
        cylinder(0.117, 0.28, (0, 0, 0.955), d["tee"], verts=20, radius_top=0.11, parent=b)
        sphere(0.116, (0, 0, 1.055), d["tee"], scale=(0.82, 1.42, 0.42), parent=b)
        # The vest, over it and the top of the jeans, sleeveless on wide
        # straps over the shoulders, the T-shirt showing at the neck.
        cylinder(0.127, 0.29, (0, 0, 0.93), team, verts=24, radius_top=0.118, parent=b)
        for side in (-1, 1):
            y = 0.072 * side
            pts = [(0.122, y, 1.04), (0.09, y, 1.086), (0.0, y, 1.1), (-0.09, y, 1.086), (-0.122, y, 1.04)]
            normals = [(p[0], 0, p[2] - 0.98) for p in pts]
            _band("vest_strap", pts, normals, 0.066, 0.012, team, b)
            # Reflective bands up the front, over the shoulders and down the back.
            pts = [(0.129, y, 0.93), (0.127, y, 1.0), (0.126, y, 1.045), (0.096, y, 1.094), (0.0, y, 1.111), (-0.096, y, 1.094), (-0.126, y, 1.045), (-0.127, y, 1.0), (-0.129, y, 0.93)]
            normals = [(p[0], 0, max(0.0, p[2] - 0.98)) for p in pts]
            _band("vest_band", pts, normals, 0.026, 0.006, d["reflective"], b)
        # Reflective bands round the body.
        for z in (0.85, 0.92):
            cylinder(0.1295, 0.026, (0, 0, z), d["reflective"], verts=24, parent=b)
        box((0.008, 0.008, 0.2), (0.127, -0.004, 0.9), d["black"], rot=(0, -0.04, 0), parent=b, bevel=False)  # zip
        # A pen in a chest pocket.
        box((0.012, 0.044, 0.05), (0.12, 0.032, 0.99), team, rot=(0, -0.08, 0), parent=b)
        cylinder(0.005, 0.05, (0.126, 0.044, 1.02), d["black"], verts=6, parent=b)
        # Neck, and the T-shirt's round collar.
        cylinder(0.034, 0.08, (0, 0, 1.14), m["skin"], verts=12, parent=b)
        ring(0.042, 0.009, (0, 0, 1.112), d["tee"], parent=b)

    def _hat(self, m):
        # A hard hat: a domed shell with a ridge along its crown, a peak in
        # front and a narrow brim round the rest.
        b, h, d = self.body, self.HEAD, self.dress
        cx, z0 = -0.008, h + 0.03
        _dome("hard_hat", d["hard_hat"], b, cx, z0, 0.106, 0.105, stretch=1.13)

        def outer(a):
            return 0.12 + 0.05 * max(0.0, math.cos(a)) ** 3 + 0.016 * max(0.0, -math.cos(a)) ** 2

        _brim("hard_hat_brim", d["hard_hat"], b, cx, z0 + 0.006, 0.1, outer, lambda a: 0.01 + 0.008 * max(0.0, math.cos(a)), thickness=0.009)
        # The ridge: a raised strip following the crown from front to back.
        ridge = MeshBuilder("hard_hat_ridge")
        pts = []
        for k in range(-8, 9):
            u = 1.0 - (abs(k) / 8) * 0.78
            r = 0.106 * (1.0 - u**2.2) ** (1 / 2.2)
            pts.append((cx + 1.13 * r * (1 if k > 0 else -1), 0.0, z0 + 0.105 * u + 0.004))
        ridge.tube(pts, 0.011, d["hard_hat"], sides=6)
        ridge.finish(parent=b)

    def _legs(self, m):
        # Jeans down over the tops of tan work boots with thick soles.
        d = self.dress
        self.legs, self.knees = [], []
        for side in (-1, 1):
            p = empty(f"hip{side}", (0, 0.062 * side, self.HIP_Z), parent=self.root)
            k = empty(f"knee{side}", (0, 0, -self.KNEE), parent=p)
            K = lambda z: z + self.KNEE  # noqa: E731
            cylinder(0.05, 0.31, (0, 0, -0.155), d["denim"], verts=12, radius_top=0.057, parent=p)  # thigh
            box((0.006, 0.006, 0.28), (0.0, 0.052 * side, -0.16), d["seam"], parent=p, bevel=False)  # outside seam
            sphere(0.048, (0, 0, 0), d["denim"], parent=k)  # knee
            cylinder(0.042, 0.27, (0, 0, K(-0.44)), d["denim"], verts=12, radius_top=0.047, parent=k)
            cylinder(0.046, 0.03, (0, 0, K(-0.562)), d["denim"], verts=12, radius_top=0.043, parent=k)  # the hem, stacked on the boot
            boot = d["boots"]
            cylinder(0.044, 0.09, (0, 0, K(-0.6)), boot, verts=12, radius_top=0.044, parent=k)
            ring(0.044, 0.008, (0, 0, K(-0.556)), boot, parent=k)  # padded collar
            box((0.125, 0.062, 0.052), (0.032, 0, K(-0.622)), boot, parent=k)
            sphere(0.034, (0.085, 0, K(-0.627)), boot, scale=(1.1, 1.0, 0.75), parent=k)  # toe
            for z in (-0.6, -0.585):
                box((0.006, 0.036, 0.005), (0.07 - (z + 0.6) * 1.6, 0, K(z) - 0.004), d["sole"], parent=k, bevel=False)  # laces
            box((0.155, 0.07, 0.022), (0.036, 0, K(-0.652)), d["sole"], parent=k)  # sole
            self.legs.append(p)
            self.knees.append(k)

    def _arms(self, m):
        # The plain citizen's arms, in the T-shirt's short sleeves.
        d, skin = self.dress, m["skin"]
        self.arms, self.elbows = [], []
        for side in (-1, 1):
            p = empty(f"shoulder{side}", (0, self.SHOULDER_Y * side, self.SHOULDER_Z), parent=self.body)
            e = empty(f"elbow{side}", (0, 0, -self.ELBOW), parent=p)
            cylinder(0.04, 0.12, (0, 0, -0.05), d["tee"], verts=12, radius_top=0.043, parent=p)  # sleeve
            ring(0.038, 0.006, (0, 0, -0.108), d["tee"], parent=p)  # its hem
            cylinder(0.031, 0.16, (0, 0, -0.18), skin, verts=12, radius_top=0.034, parent=p)  # upper arm
            sphere(0.031, (0, 0, 0), skin, parent=e)  # elbow
            cylinder(0.026, 0.23, (0, 0, -0.11), skin, verts=12, radius_top=0.031, parent=e)  # forearm
            sphere(0.032, (0.003, 0, -0.25), skin, scale=(0.75, 0.55, 1.3), parent=e)  # hand
            sphere(0.013, (0.024, -0.01 * side, -0.233), skin, scale=(1.0, 1.0, 1.3), parent=e)  # thumb
            if side > 0:  # a watch on the left wrist
                ring(0.027, 0.006, (0, 0, -0.205), d["black"], parent=e)
            self.arms.append(p)
            self.elbows.append(e)

    # Power tools -----------------------------------------------------------
    #
    # The plain citizen's kits with the hand tools swapped for the era's.
    # The blocks, the plank and the trestle stay; each tool is in the
    # citizen's own frame (the spreader on the body), so it turns with them,
    # shows only in its own animation, and the hands follow it (`_work_arm`).

    def _kits(self, m):
        super()._kits(m)
        tm, root, body, kits = tool_mats(), self.root, self.body, self.kits
        rng = random.Random(41)
        # Out with the hand tools and what they threw.
        old = [part for name in ("chop", "mine", "sow", "reap") for part in kits[name]]
        gone = {self.saw.name, self.hammer.name} | {s.name for s, *_ in self.dust} | {s.name for s, _ in self.chips}
        fx, fy, fz = self.hammer_spot
        for name in ("saw", "hammer"):
            keep = []
            for part in kits[name]:
                loc = part.location
                nail = part.parent == root and abs(loc.x - fx) < 1e-4 and abs(loc.y - fy) < 1e-4 and loc.z > fz  # the nail going in
                (old if part.name in gone or nail else keep).append(part)
            kits[name] = keep
        for part in old:
            _drop(part)

        # Chop: the chainsaw, sawdust thrown back from the cut.
        self.chainsaw = chainsaw(tm, root)
        self.chop_dust = []
        for i in range(12):
            speck = sphere(rng.uniform(0.012, 0.018), (0, 0, 0), tm["sawdust"], subdiv=1, parent=root)
            velocity = Vector((rng.uniform(-0.9, -0.35), rng.uniform(-0.7, -0.15), rng.uniform(0.0, 0.5)))
            self.chop_dust.append((speck, CHOP_CUT + Vector((-0.03, -0.03, -0.03)), velocity, i / 12 + rng.uniform(0, 0.03), 0.3, 5.0))
        kits["chop"] = [self.chainsaw] + [s for s, *_ in self.chop_dust]

        # Mine: the jackhammer, chips bursting at the point in a cloud of dust.
        self.jackhammer = jackhammer(tm, root)
        self.mine_chips = []
        for i in range(10):
            speck = sphere(rng.uniform(0.014, 0.024), (0, 0, 0), tm["chip"], subdiv=1, parent=root)
            speck.scale = (1.0, 0.8, 0.7)
            velocity = Vector((rng.uniform(-0.7, 0.5), rng.uniform(-0.6, 0.6), rng.uniform(0.8, 1.4)))
            self.mine_chips.append((speck, JACK_TIP, velocity, (i % 8) / 8 + rng.uniform(0, 0.04), 0.2, 10.0))
        self.mine_dust = []
        for _ in JACK_DUST:
            puff = sphere(1.0, (0, 0, 0), tm["stone_dust"], subdiv=2, parent=root)
            _no_shadow(puff)
            self.mine_dust.append(puff)
        kits["mine"] = [self.jackhammer] + [s for s, *_ in self.mine_chips] + self.mine_dust

        # Sow: the spreader on the chest, seed flung out in a fan before him.
        parts, self.crank, self.spinner = spreader(tm, body)
        self.seeds = []
        for i in range(16):
            born = i / 16 + rng.uniform(0, 0.02)
            loc, turn = self._body_frame(*_sow_body(born))
            a = rng.uniform(-1.1, 1.1)
            start = loc + turn @ (Vector(SPREAD_DISC) + Vector((0.06 * math.cos(a), 0.06 * math.sin(a), 0.0)))
            velocity = turn @ Vector((math.cos(a), math.sin(a), 0.0)) * rng.uniform(1.3, 1.9) + Vector((0, 0, rng.uniform(0.2, 0.45)))
            speck = sphere(rng.uniform(0.011, 0.015), (0, 0, 0), tm["seed"], subdiv=1, parent=root)
            self.seeds.append((speck, start, velocity, born, 0.32, 5.0))
        kits["sow"] = parts + [s for s, *_ in self.seeds]

        # Reap: the brush cutter, chaff flying off the head.
        self.cutter, self.trimmer_line, self.cutter_grips = brush_cutter(tm, root)
        self.chaff = []
        head = Vector(CUT_HEAD)
        for i in range(10):
            born = i / 10 + rng.uniform(0, 0.03)
            spin = Euler((0, 0, _sweep(born))).to_matrix()
            ahead = 1.0 if math.cos(2 * math.pi * born) > 0 else -1.0
            tangent = (spin @ Vector((-head.y, head.x, 0.0))).normalized() * ahead
            out = (spin @ Vector((head.x, head.y, 0.0))).normalized()
            start = spin @ (head + Vector((0.07, rng.uniform(-0.05, 0.05), 0.03)))
            velocity = tangent * rng.uniform(0.5, 0.9) + out * rng.uniform(0.2, 0.5) + Vector((0, 0, rng.uniform(0.5, 0.9)))
            speck = box((0.045, 0.008, 0.008), (0, 0, 0), tm["chaff"], rot=(0, 0, rng.uniform(0, math.pi)), parent=root, bevel=False)
            self.chaff.append((speck, start, velocity, born, 0.3, 6.0))
        kits["reap"] = [self.cutter] + [s for s, *_ in self.chaff]

        # Saw: the circular saw run across the plank, sawdust from its port.
        self.circ_saw = circular_saw(tm, root)
        self.saw_dust = []
        for i in range(10):
            speck = sphere(rng.uniform(0.012, 0.018), (0, 0, 0), tm["sawdust"], subdiv=1, parent=root)
            velocity = Vector((rng.uniform(-0.8, -0.4), rng.uniform(-0.45, -0.1), rng.uniform(0.15, 0.45)))
            self.saw_dust.append((speck, Vector(CIRC_PORT), velocity, 0.04 + 0.6 * i / 10, 0.3, 5.0))
        kits["saw"] += [self.circ_saw] + [s for s, *_ in self.saw_dust]

        # Hammer: the nail gun, two nails a loop, a puff of dust at each.
        self.nailer = nail_gun(tm, root)
        spot = Vector(self.hammer_spot)
        kits["hammer"].append(self.nailer)
        for at in (spot, spot + Vector(NAIL_STEP)):
            kits["hammer"].append(cylinder(0.011, 0.004, at + Vector((0, 0, 0.002)), tm["nail"], verts=10, parent=root))  # its head, flush
        self.nail_chips = []
        for i in range(6):
            at = spot + Vector(NAIL_STEP) * (i % 2)
            a = rng.uniform(0, 2 * math.pi)
            velocity = Vector((0.45 * math.cos(a), 0.45 * math.sin(a), rng.uniform(0.5, 0.8)))
            speck = sphere(rng.uniform(0.01, 0.014), (0, 0, 0), tm["sawdust"], subdiv=1, parent=root)
            self.nail_chips.append((speck, at, velocity, 0.5 * (i % 2), 0.14, 6.0))
        kits["hammer"] += [s for s, *_ in self.nail_chips]

        for name in ("chop", "mine", "sow", "reap", "saw", "hammer"):
            for part in kits[name]:
                show(part, False)

    def _chop(self, t):
        # The bar in the cut, rocking about it as it bites, the body leaning
        # into the saw.
        s, c = math.sin(2 * math.pi * t), math.cos(2 * math.pi * t)
        turn = Euler((0, 0.08 + 0.05 * s, 0.36 + 0.02 * c)).to_matrix()
        grip = CHOP_CUT + turn @ Vector((0.012 * math.sin(2 * math.pi * t + 1.0), 0, 0)) - turn @ Vector(SAW_EDGE)
        self._stand(0.58 + 0.006 * s, 0.3 + 0.025 * s, 0.08, feet=(-0.12, 0.16))
        if hasattr(self, "head"):
            self.head.rotation_euler = (0, 0.39 - 0.025 * s, 0.16)
        self.chainsaw.location = grip
        self.chainsaw.rotation_euler = turn.to_euler()
        self._work_arm(-1, grip, turn.col[0], (0.2, -1, -0.15))
        self._work_arm(1, grip + turn @ Vector(SAW_LEFT), -turn.col[1])
        self._specks(t, self.chop_dust)

    def _mine(self, t):
        # The breaker hammering on the point, shaking the tool and the arms.
        phase = (t % 1.0) * len(JACK_SHAKE)
        k = int(phase)
        a, b = JACK_SHAKE[k], JACK_SHAKE[(k + 1) % len(JACK_SHAKE)]
        lift, tilt, roll = (_lerp(x, y, _smooth(phase - k)) for x, y in zip(a, b))
        turn = Euler((roll, JACK_TILT + tilt, 0))
        tip = JACK_TIP + Vector((0, 0, lift))
        self._stand(0.62 + 0.4 * lift, 0.2 + 0.4 * tilt, 0.0, feet=(-0.12, 0.14))
        if hasattr(self, "head"):
            self.head.rotation_euler = (0, 0.56, -0.04)
        self.jackhammer.location = tip
        self.jackhammer.rotation_euler = turn
        frame = self.jackhammer.matrix_basis
        for side in (-1, 1):
            grip = frame @ Vector((0, JACK_GRIP * side, JACK_HANDLE))
            self._work_arm(side, grip, -side * frame.to_3x3().col[1])
        self._specks(t, self.mine_chips)
        for puff, (dx, dy, offset, r) in zip(self.mine_dust, JACK_DUST):
            age = (phase + offset) % 4
            puff.location = JACK_TIP + Vector((dx * (1 + 0.5 * age), dy * (1 + 0.5 * age), 0.015 + 0.012 * age))
            size = r * (0.6 + 0.35 * age)
            puff.scale = (size * 1.2, size * 1.2, size * 0.5)

    def _sow(self, t):
        # Turning the spreader's crank, the left hand on its lip, rocking a
        # little from foot to foot.
        hip, lean, twist = _sow_body(t)
        self._stand(hip, lean, twist, feet=(-0.06, 0.12))
        if hasattr(self, "head"):
            self.head.rotation_euler = (0, 0.16, -twist)
        self.crank.rotation_euler = (0, -2 * math.pi * t, 0)
        self.spinner.rotation_euler = (0, 0, 3 * math.pi * t)
        frame = self.body.matrix_basis
        self._work_arm(-1, frame @ (self.crank.matrix_basis @ Vector(SPREAD_KNOB)), frame.to_3x3().col[1])
        self._work_arm(1, frame @ Vector(SPREAD_HOLD))
        self._specks(t, self.seeds)

    def _reap(self, t):
        # Sweeping the cutter's head from side to side through the crop,
        # the body turning with it.
        turn = _sweep(t)
        self._stand(0.6, 0.2, 0.8 * turn, feet=(-0.1, 0.16))
        if hasattr(self, "head"):
            self.head.rotation_euler = (0, 0.52, 0.2 * turn)
        self.cutter.rotation_euler = (0, 0, turn)
        self.trimmer_line.rotation_euler = (0, 0, 3 * math.pi * t)
        frame = self.cutter.matrix_basis
        for side, (grip, inward) in zip((-1, 1), self.cutter_grips):
            self._work_arm(side, frame @ grip, frame.to_3x3() @ inward)
        self._specks(t, self.chaff)

    def _circ_at(self, t):
        """Where the circular saw sits `t` through a stroke: run across the
        plank, then lifted and brought back. Also how far through it is."""
        kx, ky, _ = self.SAW_KERF
        near, far = kx - 0.16, kx + 0.08
        if t < 0.7:
            k = _smooth(t / 0.7)
            return Vector((_lerp(near, far, k), ky, self.SAW_TOP)), k
        k = _smooth((t - 0.7) / 0.3)
        return Vector((_lerp(far, near, k), ky, self.SAW_TOP + 0.035 * math.sin(math.pi * k))), 1 - k

    def _saw(self, t):
        # Kneeling, as with the hand saw, the right hand running the saw
        # across the plank's end, the left pressing the plank down.
        at, push = self._circ_at(t)
        self._sit(self.SAW_HIP, 0.57 + 0.1 * push)
        if hasattr(self, "head"):
            self.head.rotation_euler = (0, 0.28 - 0.05 * push, -0.23)
        self.legs[0].rotation_euler = (0, 0.2, 0)
        self.knees[0].rotation_euler = (0, 1.47, 0)
        thigh, knee = self._leg_to(0.3, -self.SAW_HIP)
        self.legs[1].rotation_euler = (0, thigh, 0)
        self.knees[1].rotation_euler = (0, knee, 0)
        self.circ_saw.location = at
        self.circ_saw.rotation_euler = (0, 0, 0)
        self._work_arm(-1, self.circ_saw.matrix_basis @ Vector(CIRC_GRIP), (1, 0, 0), (-0.2, -1, 0))
        self._work_arm(1, self.SAW_HOLD)
        for speck, port, velocity, born, life, gravity in self.saw_dust:
            age = (t - born) % 1.0
            spot = self._circ_at(born)[0] + port + velocity * age + Vector((0, 0, -0.5 * gravity * age * age))
            speck.location = spot
            speck.hide_render = age > life or spot.z < -0.005

    def _nailer_at(self, t):
        """The nail gun's spot on the plank, its lift and its kick, `t`
        through a loop of two nails: one at the plain nail's spot, carried
        along the plank, one there, and back."""
        a = Vector(self.hammer_spot)
        b = a + Vector(NAIL_STEP)

        def kick(u):
            return max(0.0, 1.0 - u / 0.15)

        if t < 0.2:
            return a, 0.0, kick(t)
        if t < 0.45:
            k = _smooth((t - 0.2) / 0.25)
            return a.lerp(b, k), 0.03 * math.sin(math.pi * k), 0.0
        if t < 0.5:
            return b, 0.0, 0.0
        if t < 0.7:
            return b, 0.0, kick(t - 0.5)
        if t < 0.95:
            k = _smooth((t - 0.7) / 0.25)
            return b.lerp(a, k), 0.03 * math.sin(math.pi * k), 0.0
        return a, 0.0, 0.0

    def _hammer(self, t):
        # At the trestle, the left hand on the plank: each shot kicks the
        # gun up and back a little.
        spot, lift, kick = self._nailer_at(t % 1.0)
        self._hammer_stance(0.3 - 0.03 * kick)
        if hasattr(self, "head"):
            self.head.rotation_euler = (0, 0.34, -0.19)
        self.nailer.location = spot + Vector((0, 0, lift + 0.022 * kick))
        self.nailer.rotation_euler = (0, -0.2 - 0.16 * kick, 0)
        frame = self.nailer.matrix_basis
        self._work_arm(-1, frame @ Vector(NAIL_GRIP), frame.to_3x3().col[0], (0, -1, -0.35))
        self._work_arm(1, self.hammer_hold)
        self._specks(t, self.nail_chips)


# Power tools ----------------------------------------------------------------


def tool_mats():
    """The tools' materials, under names of their own."""
    return {
        "orange": paint("modcit_tool_orange", (0.96, 0.42, 0.06), (0.82, 0.3, 0.03), scale=6, roughness=0.45),
        "dark": paint("modcit_tool_dark", (0.13, 0.13, 0.14), (0.07, 0.07, 0.08), scale=8, roughness=0.55),
        "steel": paint("modcit_tool_steel", (0.72, 0.74, 0.76), (0.52, 0.54, 0.56), roughness=0.3, metallic=0.75),
        "chain": paint("modcit_saw_chain", (0.3, 0.3, 0.32), (0.18, 0.18, 0.2), scale=60, roughness=0.4, metallic=0.6),
        "hose": paint("modcit_hose", (0.09, 0.09, 0.1), (0.05, 0.05, 0.05), roughness=0.6),
        "canvas": paint("modcit_spreader_canvas", (0.52, 0.5, 0.38), (0.36, 0.34, 0.24), scale=14),
        "line": paint("modcit_trimmer_line", (0.96, 0.8, 0.2), (0.8, 0.62, 0.1), roughness=0.4),
        "nail": paint("modcit_nail", (0.62, 0.62, 0.64), (0.42, 0.42, 0.44), roughness=0.35, metallic=0.7),
        "sawdust": paint("modcit_sawdust", (0.98, 0.88, 0.62), (0.86, 0.72, 0.46), scale=20, roughness=0.95),
        "stone_dust": paint("modcit_stone_dust", (0.68, 0.64, 0.58), (0.56, 0.52, 0.47), scale=6, roughness=1.0),
        "chip": paint("modcit_rock_chip", (0.64, 0.6, 0.54), (0.46, 0.43, 0.39), scale=10),
        "seed": paint("modcit_seed", (0.92, 0.8, 0.46), (0.74, 0.6, 0.3), scale=12),
        "chaff": paint("modcit_chaff", (0.88, 0.76, 0.4), (0.66, 0.52, 0.24), scale=16),
    }


def _drop(obj):
    """Delete an object and everything parented to it."""
    for o in list(obj.children_recursive) + [obj]:
        bpy.data.objects.remove(o, do_unlink=True)


# The chainsaw: the top of its wrap handle (the left hand) and the point on
# the bar's lower edge that cuts, in its frame; where that meets the trunk,
# low on it where the axe bit higher.
SAW_LEFT = (0.165, 0.016, 0.118)
SAW_EDGE = (0.47, -0.035, -0.058)
CHOP_CUT = Vector((0.7, 0.18, 0.56))


def chainsaw(tm, parent):
    """A chainsaw along +X from its rear handle at the pivot: the engine
    housing, a wrap-round top handle with the chain brake's guard before
    it, and the guide bar on the right with its chain."""
    s = empty("chainsaw", parent=parent)
    o, d = tm["orange"], tm["dark"]
    grip = MeshBuilder("chainsaw_handle")
    grip.tube([(0.07, 0.0, 0.0), (-0.05, 0.0, 0.0), (-0.065, 0.0, -0.03), (-0.03, 0.0, -0.06), (0.07, 0.0, -0.06)], 0.016, d, sides=8)
    grip.finish(parent=s)
    box((0.03, 0.022, 0.016), (0.01, 0.0, -0.018), o, parent=s)  # throttle trigger
    box((0.23, 0.11, 0.13), (0.175, 0.0, -0.005), o, parent=s)  # housing
    box((0.17, 0.1, 0.03), (0.16, 0.0, 0.07), d, parent=s)  # top cover
    cylinder(0.04, 0.02, (0.17, 0.062, -0.01), d, verts=16, rot=(math.pi / 2, 0, 0), parent=s)  # starter cover
    box((0.02, 0.03, 0.012), (0.15, 0.078, 0.012), d, parent=s)  # pull handle
    cylinder(0.014, 0.012, (0.08, 0.03, 0.068), d, verts=10, parent=s)  # fuel cap
    wrap = MeshBuilder("chainsaw_wrap")
    wrap.tube([(0.12, 0.066, -0.06), (0.14, 0.066, 0.06), (0.165, 0.035, 0.118), (0.165, -0.035, 0.118), (0.14, -0.066, 0.06), (0.12, -0.075, -0.06)], 0.014, d, sides=8)
    wrap.finish(parent=s)
    box((0.008, 0.12, 0.07), (0.235, 0.0, 0.085), d, rot=(0, -0.35, 0), parent=s)  # chain brake
    box((0.05, 0.03, 0.05), (0.27, -0.03, -0.03), d, parent=s)  # clutch cover
    box((0.36, 0.006, 0.056), (0.45, -0.035, -0.03), tm["chain"], parent=s, bevel=False)
    box((0.35, 0.01, 0.04), (0.445, -0.035, -0.03), tm["steel"], parent=s, bevel=False)
    cylinder(0.028, 0.006, (0.63, -0.035, -0.03), tm["chain"], verts=16, rot=(math.pi / 2, 0, 0), parent=s)
    cylinder(0.02, 0.01, (0.625, -0.035, -0.03), tm["steel"], verts=16, rot=(math.pi / 2, 0, 0), parent=s)
    return s


# The jackhammer: where its point rests on the rock (where the pickaxe
# struck), how far it leans back toward the worker, and its T-handle's
# height and grips. Each frame shakes it: (lift, tilt, roll).
JACK_TIP = Vector((0.6, -0.03, 0.2))
JACK_TILT = -0.3
JACK_HANDLE = 0.7
JACK_GRIP = 0.14
JACK_SHAKE = [(0.0, 0.0, 0.0), (0.016, 0.022, -0.018), (0.004, -0.016, 0.016), (0.014, 0.018, 0.012), (0.002, -0.02, -0.014), (0.015, 0.01, 0.02), (0.005, -0.01, -0.018), (0.013, 0.016, 0.008)]
# Dust round the point: (out, out, the frame it starts on, size).
JACK_DUST = [(0.04, 0.03, 0, 0.035), (-0.03, 0.04, 1, 0.03), (0.02, -0.05, 2, 0.032), (-0.04, -0.03, 3, 0.028)]


def jackhammer(tm, parent):
    """A pneumatic breaker standing on its point at the pivot, along +Z: the
    chisel, the cylinder, a T-handle with rubber grips and a throttle, and
    the air hose trailing off to the left."""
    j = empty("jackhammer", parent=parent)
    st, o, d = tm["steel"], tm["orange"], tm["dark"]
    cylinder(0.002, 0.04, (0, 0, 0.02), st, verts=8, radius_top=0.012, parent=j)  # the point
    cylinder(0.012, 0.19, (0, 0, 0.135), st, verts=8, parent=j)  # the chisel
    cylinder(0.026, 0.04, (0, 0, 0.245), d, verts=12, parent=j)  # its retainer
    cylinder(0.05, 0.32, (0, 0, 0.42), o, verts=18, parent=j)
    for z in (0.3, 0.38, 0.46, 0.54):
        ring(0.05, 0.006, (0, 0, z), d, segments=18, parent=j)
    cylinder(0.044, 0.08, (0, 0, 0.62), d, verts=16, parent=j)
    cylinder(0.016, 0.36, (0, 0, JACK_HANDLE), d, verts=10, rot=(math.pi / 2, 0, 0), parent=j)
    for y in (-JACK_GRIP, JACK_GRIP):
        cylinder(0.022, 0.1, (0, y, JACK_HANDLE), tm["hose"], verts=10, rot=(math.pi / 2, 0, 0), parent=j)
    box((0.03, 0.05, 0.012), (0.012, -JACK_GRIP, JACK_HANDLE - 0.028), o, parent=j)  # throttle
    hose = MeshBuilder("air_hose")
    hose.tube([(-0.045, 0.02, 0.58), (-0.08, 0.09, 0.5), (-0.1, 0.2, 0.3), (-0.08, 0.3, 0.1), (-0.15, 0.48, -0.06), (-0.35, 0.62, -0.05)], 0.014, tm["hose"], sides=8)
    hose.finish(parent=j)
    return j


# The spreader, in the body's frame: the crank's axle, the knob on its arm,
# the spinner under the hopper and the hopper's lip.
SPREAD_CRANK = (0.215, -0.122, 0.87)
SPREAD_KNOB = (0.06, -0.028, 0.0)
SPREAD_DISC = (0.245, 0.0, 0.745)
SPREAD_HOLD = (0.235, 0.11, 0.962)


def _sow_body(t):
    """Hips, lean and turn of the body `t` through a loop of sowing."""
    return 0.645 + 0.006 * math.cos(4 * math.pi * t), 0.08, 0.07 * math.sin(2 * math.pi * t)


def spreader(tm, body):
    """A broadcast seed spreader worn on the chest: a canvas hopper in a
    black frame on straps over the shoulders, a crank on its right side and
    a disc under it that spins the seed out. Returns its parts, the crank
    and the spinner."""
    o, d = tm["orange"], tm["dark"]
    parts = [
        box((0.12, 0.21, 0.15), (0.215, 0.0, 0.88), tm["canvas"], parent=body),
        sphere(0.1, (0.22, 0.0, 0.93), tm["canvas"], scale=(0.62, 1.06, 0.4), parent=body),  # its full top
        box((0.13, 0.22, 0.016), (0.215, 0.0, 0.962), d, parent=body),  # the frame's rim
        cylinder(0.034, 0.04, (0.245, 0, 0.785), d, verts=14, radius_top=0.05, parent=body),  # the funnel
        cylinder(0.009, 0.03, (0.215, -0.11, 0.87), d, verts=8, rot=(math.pi / 2, 0, 0), parent=body),  # the axle
    ]
    for y in (-0.1, 0.1):
        parts.append(box((0.014, 0.014, 0.17), (0.276, y, 0.875), d, parent=body))
    straps = MeshBuilder("spreader_straps")
    for y in (-0.085, 0.085):
        straps.tube([(0.16, y, 0.95), (0.11, y, 1.06), (0.0, y, 1.118), (-0.1, y, 1.07), (-0.128, y, 0.95), (-0.13, y * 0.3, 0.86)], 0.009, d, sides=5)
    parts.append(straps.finish(parent=body))
    spinner = empty("spinner", SPREAD_DISC, parent=body)
    cylinder(0.058, 0.006, (0, 0, 0), d, verts=20, parent=spinner)
    for k in range(4):
        a = k * math.pi / 2
        box((0.05, 0.006, 0.012), (0.028 * math.cos(a), 0.028 * math.sin(a), 0.008), o, rot=(0, 0, a), parent=spinner, bevel=False)
    crank = empty("crank", SPREAD_CRANK, parent=body)
    box((0.07, 0.01, 0.014), (0.03, 0, 0), d, parent=crank)
    cylinder(0.011, 0.045, (0.06, -0.025, 0), o, verts=10, rot=(math.pi / 2, 0, 0), parent=crank)  # the knob
    return parts + [spinner, crank], crank, spinner


# The brush cutter, laid out facing ahead (it is turned about the
# citizen's vertical as it sweeps): its engine hung at the right hip and the
# head over the crop.
CUT_ENGINE = (-0.1, -0.24, 0.8)
CUT_HEAD = (0.72, 0.02, 0.1)


def _sweep(t):
    """How far the brush cutter is turned, `t` through a loop."""
    return 0.6 * math.sin(2 * math.pi * t)


def brush_cutter(tm, parent):
    """A petrol brush cutter: an engine with its tank and starter, a long
    shaft down to a cutting head of whirling line under a guard, and bike
    handlebars on a riser. Returns it, the line (to spin) and the grips of
    the right and the left hand, in its frame."""
    c = empty("brush_cutter", parent=parent)
    o, d, st = tm["orange"], tm["dark"], tm["steel"]
    e, h = Vector(CUT_ENGINE), Vector(CUT_HEAD)
    axis = (h - e).normalized()
    flat = Vector((axis.x, axis.y, 0.0)).normalized()
    left = Vector((-flat.y, flat.x, 0.0))
    yaw = math.atan2(flat.y, flat.x)
    gear = h + Vector((0, 0, 0.05))
    shaft = MeshBuilder("cutter_shaft")
    shaft.tube([e + axis * 0.07, gear], 0.013, st, sides=8)
    # Handlebars on a riser, part way down.
    root = e.lerp(gear, 0.48)
    top = root + Vector((0, 0.05, 0.13))
    ends = [top + Vector((0, 0.25 * side, 0.04)) for side in (-1, 1)]
    shaft.tube([root, top], 0.012, d, sides=6)
    shaft.tube([ends[0], top, ends[1]], 0.011, st, sides=6)
    grips = []
    for end in ends:
        inward = (top - end).normalized()
        shaft.tube([end, end + inward * 0.09], 0.017, d, sides=8)
        grips.append((end + inward * 0.04, inward))
    shaft.finish(parent=c)
    box((0.03, 0.02, 0.016), grips[0][0] + Vector((0, 0, -0.02)), o, rot=(0, 0, yaw), parent=c)  # throttle
    # The engine, its tank and starter, and the muffler.
    box((0.15, 0.13, 0.13), e, o, rot=(0, 0, yaw), parent=c)
    box((0.11, 0.12, 0.05), e + Vector((0, 0, -0.085)), d, rot=(0, 0, yaw), parent=c)
    cylinder(0.045, 0.02, e - flat * 0.085, d, verts=16, rot=(0, math.pi / 2, yaw), parent=c)
    box((0.06, 0.03, 0.05), e - left * 0.075, d, rot=(0, 0, yaw), parent=c)
    # The head: a gearbox, the spool and its line, and a guard on the near side.
    sphere(0.028, gear, d, parent=c)
    cylinder(0.034, 0.03, h + Vector((0, 0, 0.015)), d, verts=14, parent=c)
    line = empty("trimmer_line", h, parent=c)
    box((0.2, 0.005, 0.005), (0, 0, 0), tm["line"], parent=line, bevel=False)
    guard = MeshBuilder("cutter_guard")
    back = math.atan2(-flat.y, -flat.x)

    def at(a, r, z):
        return h + Vector((r * math.cos(a), r * math.sin(a), z))

    for i in range(10):
        a0, a1 = back - 1.5 + 0.3 * i, back - 1.2 + 0.3 * i
        guard.hexa([at(a0, 0.03, 0.036), at(a0, 0.115, 0.036), at(a1, 0.115, 0.036), at(a1, 0.03, 0.036), at(a0, 0.03, 0.044), at(a0, 0.115, 0.044), at(a1, 0.115, 0.044), at(a1, 0.03, 0.044)], o)
        guard.hexa([at(a0, 0.11, 0.0), at(a0, 0.118, 0.0), at(a1, 0.118, 0.0), at(a1, 0.11, 0.0), at(a0, 0.11, 0.044), at(a0, 0.118, 0.044), at(a1, 0.118, 0.044), at(a1, 0.11, 0.044)], o)
    guard.finish(parent=c)
    return c, line, grips


# The circular saw: its grip and dust port in its frame, which sits on the
# plank with the blade in the cut.
CIRC_GRIP = (-0.06, 0.02, 0.15)
CIRC_PORT = (-0.09, -0.01, 0.05)


def circular_saw(tm, parent):
    """A circular saw on its shoe at the pivot, cutting along +X, the blade
    in the XZ plane under its guard, the motor on the left, a handle on top
    and a knob in front, and its cord."""
    s = empty("circular_saw", parent=parent)
    o, d = tm["orange"], tm["dark"]
    box((0.22, 0.11, 0.008), (0.0, 0.035, 0.004), tm["steel"], parent=s, bevel=False)  # the shoe
    cylinder(0.066, 0.003, (0, 0, 0.022), tm["steel"], verts=28, rot=(math.pi / 2, 0, 0), parent=s)  # the blade
    guard = MeshBuilder("saw_guard")
    half = [(0.075 * math.cos(math.pi * i / 14), 0.022 + 0.075 * math.sin(math.pi * i / 14)) for i in range(15)]
    guard.loft([[(x, -0.012, z) for x, z in half], [(x, 0.016, z) for x, z in half]], o)
    guard.finish(parent=s)
    cylinder(0.042, 0.075, (-0.015, 0.068, 0.062), o, verts=18, rot=(math.pi / 2, 0, 0), parent=s)  # motor
    cylinder(0.044, 0.014, (-0.015, 0.11, 0.062), d, verts=18, rot=(math.pi / 2, 0, 0), parent=s)
    cylinder(0.014, 0.03, (CIRC_PORT[0], 0.0, CIRC_PORT[2]), d, verts=10, rot=(0, math.pi / 2, 0), parent=s)  # dust port
    handle = MeshBuilder("saw_handle")
    handle.tube([(0.03, 0.02, 0.095), (-0.02, 0.02, 0.145), (-0.1, 0.02, 0.152), (-0.13, 0.02, 0.1), (-0.12, 0.02, 0.01)], 0.014, d, sides=8)
    handle.tube([(0.08, 0.05, 0.01), (0.08, 0.05, 0.08)], 0.008, d, sides=6)
    handle.tube([(-0.125, 0.02, 0.06), (-0.2, 0.03, 0.05), (-0.3, 0.06, -0.05), (-0.36, 0.1, -0.22)], 0.007, d, sides=6)  # cord
    handle.finish(parent=s)
    sphere(0.022, (0.08, 0.05, 0.09), d, parent=s)  # front knob
    return s


# The nail gun: its grip in its frame, and the step along the plank to the
# second nail.
NAIL_GRIP = (-0.09, 0.0, 0.175)
NAIL_STEP = (0.0, 0.07, 0.0)


def nail_gun(tm, parent):
    """A pneumatic nail gun standing on its nose at the pivot: the driver
    cylinder along +Z, the handle and trigger reaching back along -X, the
    strip of nails slanting under it, and the air hose."""
    g = empty("nail_gun", parent=parent)
    o, d = tm["orange"], tm["dark"]
    cylinder(0.011, 0.04, (0, 0, 0.02), tm["steel"], verts=10, parent=g)  # the nose
    cylinder(0.03, 0.15, (0, 0, 0.115), o, verts=16, parent=g)
    cylinder(0.037, 0.04, (0, 0, 0.21), d, verts=16, parent=g)
    box((0.15, 0.032, 0.042), (-0.09, 0, 0.175), d, parent=g)  # handle
    box((0.03, 0.01, 0.02), (-0.035, 0, 0.145), o, parent=g)  # trigger
    box((0.17, 0.024, 0.036), (-0.085, 0, 0.075), o, rot=(0, 0.42, 0), parent=g)  # magazine
    box((0.15, 0.027, 0.012), (-0.08, 0, 0.08), tm["nail"], rot=(0, 0.42, 0), parent=g, bevel=False)  # the nails in it
    hose = MeshBuilder("nail_hose")
    hose.tube([(-0.165, 0.0, 0.175), (-0.23, -0.03, 0.12), (-0.29, -0.08, -0.06), (-0.33, -0.13, -0.3), (-0.38, -0.2, -0.5), (-0.48, -0.28, -0.56), (-0.62, -0.3, -0.56)], 0.011, tm["hose"], sides=6)
    hose.finish(parent=g)
    return g
