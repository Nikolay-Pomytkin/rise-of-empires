"""The Industrial era's caravan (about 1850-1910): a trader's motor lorry, one
look for every culture. See industrial.py and render_all.py, "Eras". No real
make is copied.

`Lorry`: an early motor lorry, its driver in a flat cap under the canopy of
an open cab; a long green bonnet behind a brass radiator, brass lamps,
mudguards over the front wheels and running boards; artillery wheels of oak
with solid rubber tyres, the rear ones driven by chains; a stake-sided bed
with the goods under a roped team tarpaulin, and a team pennant at its back
corner.

Animations, as the caravan has them (`render_all.CARAVAN_ANIMS`):

- `idle`: the engine running, the lorry shaking a little on its springs, a
  wisp of exhaust from the tail pipe, the driver at the wheel.
- `walk`: half a wheel turn, with two opposed patches of road dust and
  a sprung chassis. Twelve poses keep the spokes or nuts within half
  their 36-degree spacing per sample.
- `row`: across water (once its owner has a dockyard) the lorry rides a
  timber barge pushed by a little steam engine, its funnel smoking, a bow
  wave and the screw's wash behind.

Team colour is the tarpaulin, the pennant and the driver's neckerchief.

Built at the origin facing +X, standing on Z = 0, with a `root`,
`face(direction)` and `pose(anim, t)` for render_all.py.

Materials are named `indtrade_*` (`kit.paint` keeps one material per name).
"""

import math

from mathutils import Vector

from army import _drape
from caravan import GROUND
from industrial_engines import _hoop, _mats as _engine_mats
from kit import MeshBuilder, box, cylinder, empty, paint, ring, sphere, tint
from models import _barrel, _sack, water_cut
from modern_vehicles import _Exhaust, _Wake, _hide_tree, _prism, _waterline
from running_gear import scuff
from siege import _pennant

TAU = 2 * math.pi

WHEEL_R = GROUND / TAU
SPOKES = 10


# Materials ---------------------------------------------------------------------


def _mats():
    """The Industrial engines' palette plus the lorry's own materials."""
    m = _engine_mats()
    m["exhaust"] = m["smoke"]
    m.update(
        {
            "body": paint("indtrade_coach_green", (0.13, 0.25, 0.17), (0.07, 0.15, 0.1), scale=6, roughness=0.45),
            "rubber": paint("indtrade_solid_rubber", (0.08, 0.08, 0.085), (0.04, 0.04, 0.045), scale=8, roughness=0.8),
            "core": paint("indtrade_radiator_core", (0.12, 0.1, 0.08), (0.05, 0.04, 0.03), scale=40, roughness=0.6),
            "seat": paint("indtrade_seat_leather", (0.33, 0.17, 0.1), (0.2, 0.1, 0.06), scale=10, roughness=0.55),
            "hood": paint("indtrade_canopy", (0.12, 0.11, 0.1), (0.07, 0.06, 0.06), scale=14, roughness=0.75),
            "glass": paint("indtrade_glass", (0.42, 0.5, 0.52), (0.28, 0.34, 0.36), scale=4, roughness=0.1, metallic=0.3),
            "lens": paint("indtrade_lens", (0.93, 0.9, 0.78), (0.8, 0.76, 0.6), scale=4, roughness=0.15),
            "plank": paint("indtrade_bed_plank", (0.52, 0.38, 0.24), (0.36, 0.25, 0.15), scale=12),
            "crate": paint("indtrade_crate", (0.62, 0.48, 0.3), (0.45, 0.33, 0.19), scale=12),
            "coat": paint("indtrade_driver_coat", (0.24, 0.22, 0.2), (0.15, 0.14, 0.13), scale=10),
            "cap": paint("indtrade_tweed", (0.36, 0.31, 0.24), (0.24, 0.2, 0.15), scale=30),
            "barge": paint("indtrade_barge_tar", (0.17, 0.13, 0.1), (0.09, 0.07, 0.05), scale=8, roughness=0.7),
        }
    )
    return m


# The driver --------------------------------------------------------------------


def _driver(m, parent, hips, hands, coat, hat, neck=None):
    """A driver sitting at `hips` (on the seat), facing +X, the size of the
    era's vehicles (about half a citizen's), with the hands on the wheel at
    `hands` (right, left). `hat(m, parent, top)` puts a hat on the head,
    whose top is at `top`; `neck` is the neckerchief's material. Returns the
    head, which can nod."""
    x, y, z = hips
    skin, legs = m["skin"], m["trousers"]
    figure = empty("driver", (x, y, z), parent=parent)
    mb = MeshBuilder("driver_body")
    # Thighs along the seat and shins down to the pedals.
    for side in (-1, 1):
        knee = (0.13, side * 0.035, 0.02)
        mb.tube([(0.0, side * 0.035, 0.03), knee], 0.024, legs, sides=8)
        mb.tube([knee, (0.15, side * 0.04, -0.13)], 0.019, legs, sides=8)
        mb.box((0.17, side * 0.04, -0.14), (0.05, 0.022, 0.018), m["leather"])
    # Body, leaning a little forward to the wheel, and the shoulders.
    mb.tube([(-0.005, 0.0, 0.02), (0.02, 0.0, 0.2)], 0.052, coat, sides=14, radius_end=0.058)
    mb.finish(parent=figure)
    sphere(0.06, (0.022, 0.0, 0.215), coat, scale=(0.8, 1.35, 0.5), parent=figure)
    if neck is not None:
        ring(0.026, 0.01, (0.025, 0.0, 0.245), neck, parent=figure, segments=14)
    head = empty("head", (0.03, 0.0, 0.25), parent=figure)
    cylinder(0.016, 0.03, (0, 0, 0.01), skin, verts=10, parent=head)
    sphere(0.04, (0.005, 0.0, 0.05), skin, scale=(1.0, 0.9, 1.08), parent=head)
    sphere(0.01, (0.042, 0.0, 0.047), skin, parent=head)  # nose
    hat(m, head, 0.09)
    # Arms from the shoulders to the hands on the wheel.
    ab = MeshBuilder("driver_arms")
    for side, hand in zip((-1, 1), hands):
        shoulder = Vector((0.02, side * 0.068, 0.2))
        h = Vector(hand) - Vector(hips)
        elbow = (shoulder + h) / 2 + Vector((-0.02, side * 0.03, -0.05))
        ab.tube([shoulder, elbow, h], 0.017, coat, sides=8)
        sphere(0.015, tuple(h), skin, parent=figure)
    ab.finish(parent=figure)
    return head


def _flat_cap(m, head, top):
    """A tweed flat cap with its peak forward."""
    sphere(0.047, (0.008, 0.0, top - 0.025), m["cap"], scale=(1.12, 1.0, 0.42), parent=head)
    box((0.05, 0.07, 0.008), (0.05, 0.0, top - 0.034), m["cap"], rot=(0, 0.25, 0), parent=head)


# Wheels ------------------------------------------------------------------------


def _artillery_wheel(m, parent, at, r, width, side):
    """An oak artillery wheel with a solid rubber tyre turning about Y: ten
    spokes into a steel hub, an oak felloe, the tyre on a steel band, and on
    a rear wheel (`side` outward) the drive chain's sprocket inside."""
    hub = empty("wheel", at, parent=parent)
    mb = MeshBuilder("lorry_wheel")
    _hoop(mb, r - 0.034, r, width, m["rubber"])
    _hoop(mb, r - 0.05, r - 0.032, width * 0.8, m["black"])
    _hoop(mb, r - 0.075, r - 0.048, width * 0.7, m["spokes"])
    nave = 0.034
    length = r - 0.072 - nave
    for k in range(SPOKES):
        a = TAU * k / SPOKES
        mid = nave + length / 2
        mb.box((math.sin(a) * mid, 0.0, math.cos(a) * mid), (0.018, 0.016, length + 0.02), m["spokes"], rot=(0, a, 0))
    mb.finish(parent=hub)
    cylinder(nave, width * 1.2, (0, 0, 0), m["black"], verts=14, rot=(math.pi / 2, 0, 0), parent=hub)
    cylinder(nave * 0.6, width * 0.5, (0, side * width * 0.75, 0), m["brass"], verts=12, rot=(math.pi / 2, 0, 0), parent=hub)
    return hub


def _arc(mb, centre, r, a0, a1, y0, y1, thick, mat, segs=10):
    """A mudguard: a curved strip round the Y axis through `centre`, from
    angle a0 to a1 (0 is straight up, positive toward +X), between y0 and
    y1, `thick` thick."""
    cx, cz = centre
    rings = []
    for k in range(segs + 1):
        a = a0 + (a1 - a0) * k / segs
        s, c = math.sin(a), math.cos(a)
        rings.append([(cx + rr * s, y, cz + rr * c) for rr, y in ((r, y0), (r + thick, y0), (r + thick, y1), (r, y1))])
    mb.loft(rings, mat, cap=True)


# The barge ---------------------------------------------------------------------


class _Barge:
    """A timber barge the lorry rides across water: a tarred scow with
    raked ends, a plank deck between low coamings, a team stripe along each
    side, bollards, and at the stern a little vertical boiler whose funnel
    smokes, driving a screw under a rudder. Its deck is at `DECK`; it floats
    on the water line, a holdout disc hiding what is below."""

    DECK = 0.13

    def __init__(self, m, parent, bow=1.02, stern=-1.32, beam=0.9):
        self.root = b = empty("barge", parent=parent)
        self.parts = [b]
        D, h = self.DECK, beam / 2
        mb = MeshBuilder("barge")
        # The hull, raked up under the bow and the stern.
        _prism(
            mb,
            [(stern + 0.16, -0.12), (bow - 0.2, -0.12), (bow, D - 0.03), (bow, D), (stern, D), (stern, D - 0.04)],
            -h,
            h,
            m["barge"],
        )
        for sgn in (1, -1):
            # A rubbing strake, the team stripe, and the coaming.
            mb.box(((stern + bow) / 2, sgn * (h + 0.008), D - 0.025), (bow - stern - 0.04, 0.016, 0.03), m["black"])
            mb.box(((stern + bow) / 2 - 0.05, sgn * (h + 0.003), 0.05), (bow - stern - 0.5, 0.006, 0.045), m["team"])
            mb.box(((stern + bow) / 2, sgn * (h - 0.02), D + 0.02), (bow - stern - 0.06, 0.03, 0.04), m["timber"])
            for x in (stern + 0.1, bow - 0.12, (stern + bow) / 2):
                mb.box((x, sgn * (h - 0.07), D + 0.035), (0.04, 0.04, 0.05), m["black"])
        # Deck planks.
        planks = 9
        for k in range(planks):
            y = -h + 0.04 + (2 * h - 0.08) * (k + 0.5) / planks
            mb.box(((stern + bow) / 2, y, D + 0.004), (bow - stern - 0.06, (2 * h - 0.08) / planks - 0.006, 0.008), tint(m["deck"], 0.94 + 0.04 * (k % 3)))
        # The engine at the stern: a vertical boiler with brass bands, a
        # tall funnel, and the rudder post and tiller.
        ex = stern + 0.15
        mb.finish(parent=b)
        cylinder(0.085, 0.3, (ex, 0.0, D + 0.15), m["black"], verts=18, parent=b)
        for z in (D + 0.06, D + 0.24):
            ring(0.087, 0.008, (ex, 0.0, z), m["brass"], parent=b, segments=18)
        sphere(0.085, (ex, 0.0, D + 0.3), m["black"], scale=(1.0, 1.0, 0.45), parent=b)
        cylinder(0.026, 0.42, (ex, 0.0, D + 0.5), m["black"], verts=12, parent=b)
        ring(0.03, 0.008, (ex, 0.0, D + 0.7), m["brass"], parent=b, segments=12)
        cylinder(0.012, 0.18, (stern + 0.02, 0.0, D + 0.06), m["timber"], verts=8, parent=b)
        box((0.22, 0.02, 0.02), (stern + 0.12, 0.08, D + 0.15), m["timber"], rot=(0, 0, 0.35), parent=b)
        # Foam where the hull meets the water, the wake, the water line,
        # and the funnel's coal smoke.
        fb = MeshBuilder("barge_foam")
        # Where the raked ends meet the water.
        xb = bow - 0.2 + 0.2 * 0.12 / (D - 0.03 + 0.12)
        xs = stern + 0.16 - 0.16 * 0.12 / (D - 0.04 + 0.12)
        _waterline(fb, [(xs, -h), (xb, -h), (xb + 0.02, 0.0), (xb, h), (xs, h), (xs - 0.02, 0.0)], m["foam"], outer=0.035)
        self.parts.append(fb.finish(parent=parent))
        self.wake = _Wake(m, parent, xb, xs, h, [(stern - 0.02, 0.0)], push=0.11, peel=0.45, wash=0.34, seed=41)
        self.cut = water_cut(parent=parent)
        self.smoke = _Exhaust({"exhaust": m["coal_smoke"]}, b, [(ex, 0.0, D + 0.72)], (-0.7, 0.0, 0.7), per=6, seed=29)

    def show(self, shown):
        _hide_tree(self.parts, not shown)
        self.cut.hide_render = not shown
        if not shown:
            self.wake.clear()
            self.smoke.pose(0.0, 0.0)

    def pose(self, t):
        """Under way: bobbing, the wake running, the funnel smoking. Returns
        the deck's lift and pitch, for what rides on it."""
        bob = 0.008 * math.sin(TAU * t)
        pitch = -0.006 * math.cos(TAU * t)
        self.root.location = (0.0, 0.0, bob)
        self.root.rotation_euler = (0.004 * math.sin(TAU * t + 0.8), pitch, 0.0)
        self.wake.pose(t)
        self.smoke.pose(t, 0.8, drift=0.5, rise=0.3, size=1.3)
        return bob, pitch


# The lorry ---------------------------------------------------------------------


class Lorry:
    """The motor lorry, about 1.9 tiles long, its bonnet toward +X. The
    `body` (everything on the springs) shakes over the wheels; the `ride`
    carries the body and the wheels, and is lifted onto the barge for
    `row`."""

    FRONT = 0.5  # the front axle
    REAR = -0.47  # the rear axle
    roll_distance = math.pi * WHEEL_R
    TRACK = 0.29  # half the distance between the wheels
    RAIL = 0.25  # top of the chassis rails
    BED = (-0.93, 0.0, 0.3)  # the bed: back, front, half its width
    FLOOR = 0.43  # top of the bed's floor, on bolsters over the wheels
    SEAT = (0.17, -0.085, 0.425)  # the driver's hips
    WHEEL = (0.295, -0.085, 0.59)  # the steering wheel's middle

    def __init__(self):
        self.m = m = _mats()
        self.root = empty("lorry")
        self.ride = empty("ride", parent=self.root)
        self.body = b = empty("body", parent=self.ride)
        r = WHEEL_R
        self.wheels = []
        for side in (1, -1):
            self.wheels.append(_artillery_wheel(m, self.ride, (self.FRONT, side * self.TRACK, r), r, 0.05, side))
            self.wheels.append(_artillery_wheel(m, self.ride, (self.REAR, side * (self.TRACK + 0.01), r), r, 0.07, side))
        self.road_marks = [
            scuff(wheel, math.copysign(.026 if wheel.location.x > 0 else .036, wheel.location.y),
                  WHEEL_R, repeats=2, offset=wheel.location.x * 1.2)
            for wheel in self.wheels
        ]
        self._chassis(b)
        self._front(b)
        self._cab(b)
        self._bed(b)
        sx, sy, sz = self.SEAT
        wx, wy, wz = self.WHEEL
        self.head = _driver(
            m,
            b,
            self.SEAT,
            ((wx - 0.005, wy - 0.045, wz + 0.01), (wx - 0.005, wy + 0.045, wz + 0.01)),
            m["coat"],
            _flat_cap,
            neck=m["team"],
        )
        self.exhaust = _Exhaust(m, b, [(-0.94, -0.17, 0.17)], (-1.0, 0.0, 0.35), per=5, seed=13)
        self.barge = _Barge(m, self.root)
        self.pose("idle", 0.0)

    def _chassis(self, b):
        m = self.m
        mb = MeshBuilder("lorry_chassis")
        for y in (-0.19, 0.19):
            mb.box((-0.06, y, self.RAIL - 0.03), (1.74, 0.035, 0.06), m["black"])
        # Springs over the axles, and the axles.
        for x in (self.FRONT, self.REAR):
            for y in (-0.19, 0.19):
                for k in range(3):
                    mb.box((x, y, self.RAIL - 0.07 - 0.012 * k), (0.26 - 0.06 * k, 0.03, 0.01), m["black"])
            mb.box((x, 0.0, WHEEL_R), (0.035, 2 * self.TRACK, 0.035), m["black"])
        # The drive chains, from a countershaft to a sprocket on each rear
        # wheel, and the gearbox between the rails.
        for sgn in (1, -1):
            y = sgn * (self.TRACK - 0.05)
            for dz in (-0.04, 0.04):
                mb.tube([(-0.12, y, WHEEL_R + 0.03 + dz), (self.REAR, y, WHEEL_R + dz * 2.2)], 0.007, m["black"], sides=5)
            mb.box((-0.12, y, WHEEL_R + 0.03), (0.06, 0.02, 0.06), m["steel"])
        mb.box((-0.08, 0.0, 0.2), (0.2, 0.3, 0.1), m["black"])
        # Mudguards over the front wheels, and running boards back from
        # them under the cab. The bed covers the rear wheels.
        for sgn in (1, -1):
            mb.box((0.12, sgn * 0.3, 0.215), (0.32, 0.1, 0.014), m["black"])
            _arc(mb, (self.FRONT, WHEEL_R), WHEEL_R + 0.03, -1.2, 1.25, sgn * 0.25, sgn * 0.35, 0.012, m["black"])
        # The exhaust pipe under the bed, out at the back.
        mb.tube([(-0.2, -0.17, 0.2), (-0.92, -0.17, 0.17)], 0.014, m["black"], sides=8)
        mb.finish(parent=b)

    def _front(self, b):
        """Radiator, bonnet, lamps and the starting handle."""
        m = self.m
        rail = self.RAIL
        # The bonnet: a long box with a rounded top, louvres down its sides.
        mb = MeshBuilder("bonnet")
        prof = [(-0.15, rail), (0.15, rail), (0.15, 0.5)]
        for k in range(1, 8):
            a = math.pi * k / 8
            prof.append((0.15 * math.cos(a), 0.5 + 0.075 * math.sin(a)))
        prof.append((-0.15, 0.5))
        mb.loft([[(x, y, z) for y, z in prof] for x in (0.4, 0.73)], m["body"])
        for sgn in (1, -1):
            for k in range(5):
                mb.box((0.49 + 0.045 * k, sgn * 0.151, 0.41), (0.018, 0.004, 0.11), m["black"])
            mb.box((0.565, sgn * 0.151, 0.5), (0.33, 0.004, 0.008), m["brass"])  # the bonnet's hinge line
        mb.finish(parent=b)
        # The radiator: a brass shell round a dark core, its filler cap.
        box((0.05, 0.31, 0.37), (0.75, 0.0, 0.44), m["brass"], parent=b)
        box((0.012, 0.25, 0.3), (0.773, 0.0, 0.445), m["core"], parent=b)
        cylinder(0.022, 0.035, (0.75, 0.0, 0.64), m["brass"], verts=12, parent=b)
        # The starting handle, and the dumb irons the springs hang from.
        cylinder(0.01, 0.08, (0.8, 0.0, 0.26), m["steel"], verts=6, rot=(0, math.pi / 2, 0), parent=b)
        box((0.012, 0.012, 0.05), (0.84, 0.0, 0.24), m["steel"], parent=b)
        # Headlamps on brackets either side, and side lamps on the dash.
        for sgn in (1, -1):
            y = sgn * 0.205
            cylinder(0.045, 0.07, (0.78, y, 0.5), m["brass"], verts=16, rot=(0, math.pi / 2, 0), parent=b)
            cylinder(0.037, 0.006, (0.816, y, 0.5), m["lens"], verts=16, rot=(0, math.pi / 2, 0), parent=b)
            cylinder(0.008, 0.22, (0.76, y, 0.36), m["black"], verts=6, parent=b)
            box((0.04, 0.04, 0.05), (0.39, sgn * 0.2, 0.56), m["black"], parent=b)
            box((0.006, 0.026, 0.026), (0.412, sgn * 0.2, 0.565), m["lens"], parent=b)

    def _cab(self, b):
        """The dash and windscreen, the seat, the canopy on its posts and
        the steering wheel."""
        m = self.m
        rail = self.RAIL
        mb = MeshBuilder("cab")
        mb.box((0.39, 0.0, 0.44), (0.025, 0.42, 0.38), m["body"])  # the dash
        mb.box((0.215, 0.0, rail + 0.015), (0.36, 0.44, 0.03), m["plank"])  # floor
        mb.box((0.17, 0.0, 0.33), (0.14, 0.44, 0.13), m["body"])  # seat box
        mb.box((0.035, 0.0, 0.53), (0.03, 0.46, 0.56), m["body"])  # the back of the cab
        # The windscreen in its frame.
        mb.box((0.395, 0.0, 0.73), (0.008, 0.38, 0.18), m["glass"])
        for z in (0.635, 0.825):
            mb.box((0.395, 0.0, z), (0.02, 0.4, 0.014), m["black"])
        # The canopy, on posts at the corners.
        for x in (0.05, 0.395):
            for y in (-0.205, 0.205):
                mb.tube([(x, y, 0.63 if x > 0.2 else 0.8), (x, y, 0.88)], 0.009, m["black"], sides=6)
        mb.box((0.22, 0.0, 0.89), (0.5, 0.47, 0.022), m["hood"])
        for y in (-0.235, 0.235):
            mb.box((0.22, y, 0.875), (0.5, 0.012, 0.04), m["hood"])
        mb.finish(parent=b)
        # Seat cushions and the back rest.
        box((0.15, 0.4, 0.05), (0.17, 0.0, 0.4), m["seat"], parent=b)
        box((0.04, 0.4, 0.16), (0.07, 0.0, 0.5), m["seat"], parent=b)
        # The steering column and wheel, raked back to the driver.
        wx, wy, wz = self.WHEEL
        col = MeshBuilder("column")
        col.tube([(0.385, wy, 0.42), (wx, wy, wz)], 0.011, m["black"], sides=6)
        col.finish(parent=b)
        wheel = ring(0.05, 0.007, (wx, wy, wz), m["black"], rot=(0, 1.0, 0), parent=b, segments=18)
        wheel.scale = (1.0, 1.0, 1.0)

    def _bed(self, b):
        """The bed and its load: plank floor, stake sides, crates, a barrel
        and sacks under a roped team tarpaulin, the pennant at the back."""
        m = self.m
        x0, x1, W = self.BED
        f = self.FLOOR
        mb = MeshBuilder("bed")
        # Bolsters across the rails, holding the bed up over the wheels.
        for x in (x0 + 0.08, self.REAR, x1 - 0.07):
            mb.box((x, 0.0, (self.RAIL + f - 0.03) / 2), (0.05, 0.46, f - 0.03 - self.RAIL), m["timber"])
        planks = 6
        for k in range(planks):
            y = -W + 2 * W * (k + 0.5) / planks
            mb.box(((x0 + x1) / 2, y, f - 0.015), (x1 - x0, 2 * W / planks - 0.006, 0.03), tint(m["plank"], 0.95 + 0.05 * (k % 2)))
        for sgn in (1, -1):
            for z in (f + 0.04, f + 0.11):
                mb.box(((x0 + x1) / 2, sgn * W, z), (x1 - x0, 0.022, 0.05), m["plank"])
            for x in (x0 + 0.02, (2 * x0 + x1) / 3, (x0 + 2 * x1) / 3, x1 - 0.02):
                mb.box((x, sgn * (W + 0.012), f + 0.08), (0.03, 0.022, 0.18), m["timber"])
        mb.box((x0, 0.0, f + 0.07), (0.022, 2 * W, 0.14), m["plank"])  # tail board
        mb.box((x1 - 0.01, 0.0, f + 0.08), (0.022, 2 * W, 0.16), m["plank"])  # head board
        mb.finish(parent=b)
        # The load: crates, under the tarpaulin roped over them.
        lx0, lx1 = x0 + 0.08, x1 - 0.1
        for (cx, cy, cz, sx, sy, sz) in (
            (lx0 + 0.13, -0.13, 0.0, 0.24, 0.24, 0.2),
            (lx0 + 0.13, 0.13, 0.0, 0.24, 0.24, 0.22),
            (lx1 - 0.15, -0.12, 0.0, 0.28, 0.26, 0.24),
            (lx1 - 0.15, 0.14, 0.0, 0.28, 0.22, 0.2),
            (lx0 + 0.3, 0.0, 0.2, 0.3, 0.3, 0.14),
        ):
            box((sx, sy, sz), (cx, cy, f + cz + sz / 2), m["crate"], parent=b)
        profile = [(-W - 0.004, f + 0.06)]
        for j in range(13):
            a = -1.45 + 2.9 * j / 12
            profile.append((math.copysign((W + 0.004) * abs(math.sin(a)) ** 0.7, a), f + 0.08 + 0.3 * math.cos(a) ** 0.7))
        profile.append((W + 0.004, f + 0.06))
        _drape(profile, lx0 - 0.03, lx1 + 0.03, 0.014, m["team"], f + 0.1, parent=b, name="tarpaulin")
        lash = MeshBuilder("lashing")
        for x in (lx0 + 0.06, (lx0 + lx1) / 2, lx1 - 0.06):
            pts = []
            for y, z in profile:
                d = Vector((0.0, y, z - (f + 0.1)))
                d.normalize()
                pts.append(Vector((x, y, z)) + d * 0.016)
            lash.tube(pts, 0.007, m["rope"], sides=5)
        lash.finish(parent=b)
        # A barrel and a sack at the tail, and the pennant at the back corner.
        _barrel(m, x0 + 0.06, 0.2, z=f, r=0.06, h=0.17).parent = b
        _sack(m, x0 + 0.07, -0.18, z=f, rot=0.5, r=0.06).parent = b
        self.pennant = _pennant(m, b, (x0 + 0.02, -W + 0.02, f + 0.1), 0.5, w=0.2, h=0.12)

    def face(self, direction):
        """Direction index 0..7, counter-clockwise from +X in 45 degree steps."""
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def _roll(self, turn):
        for wheel in self.wheels:
            wheel.rotation_euler = (0, turn, 0)

    def pose(self, anim, t):
        rowing = anim == "row"
        self.barge.show(rowing)
        b = self.body
        b.location = (0, 0, 0)
        b.rotation_euler = (0, 0, 0)
        self.head.rotation_euler = (0, 0, 0)
        s = math.sin(TAU * t)
        if rowing:
            bob, pitch = self.barge.pose(t)
            self.ride.location = (0, 0, _Barge.DECK + 0.01 + bob)
            self.ride.rotation_euler = (0, pitch, 0)
            self._roll(0.0)
            self.exhaust.pose(t, 0.0)
            self.head.rotation_euler = (0, 0, 0.15 * s)
            self.pennant.rotation_euler = (0, 0, math.pi + 0.25 * s)
            return
        self.ride.location = (0, 0, 0)
        self.ride.rotation_euler = (0, 0, 0)
        if anim == "walk":
            self._roll(math.pi * t)
            b.location = (0, 0, 0.008 * math.sin(TAU * t))
            b.rotation_euler = (0.004 * math.sin(TAU * t), 0.009 * math.sin(TAU * t - 1.1), 0)
            self.exhaust.pose(t, 0.7, drift=0.45, rise=0.15)
            self.pennant.rotation_euler = (0, 0, math.pi + 0.3 * s)
            return
        # Idling: the engine's shudder, a wisp of exhaust, the driver looking
        # about.
        self._roll(0.0)
        b.location = (0, 0, 0.003 * math.sin(2 * TAU * t))
        # Let the springs lag the motor. From the back the cab hides
        # the driver, so the roll still reads between exhaust puffs.
        b.rotation_euler = (0.002 * math.sin(TAU * t - 0.5), 0.002 * math.sin(2 * TAU * t + 0.4), 0)
        self.exhaust.pose(t, 0.45, drift=0.22, rise=0.3)
        self.head.rotation_euler = (0, 0, 0.35 * math.sin(TAU * t + 0.6))
        self.pennant.rotation_euler = (0, 0, math.pi - 0.5 + 0.15 * s)


# Portraits framed for this look, with the rig turned as render_all turns the
# caravan's (265 degrees): look-at target and framed size.
PORTRAIT_FRAMING = {"caravan": ((0.0, 0.0, 0.42), 2.1)}

# The barge reaches past the caravan's bounds.
UNIT_BOUNDS = {"caravan": ((-1.45, -1.45, 0.0), (1.45, 1.45, 1.5))}

UNITS = {"caravan": Lorry}
