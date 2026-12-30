"""The Modern era's caravan (about 1940 to today): a trader's box truck, one
look for every culture. See modern.py and render_all.py, "Eras". No real
make is copied.

`Truck`: a cab-over-engine box truck: a white cab with a wraparound team
stripe, a big tinted windscreen, mirrors on arms and amber marker lamps on
the roof; a black grille and bumper with headlamps; a front axle under the
cab and a tandem behind, on rubber tyres and steel disc wheels; the box body
ribbed in aluminium with team panels down its sides and roll-up doors at
the back; an exhaust stack behind the cab, a fuel tank and side guards.

Animations, as the caravan has them (`render_all.CARAVAN_ANIMS`):

- `idle`: the engine running, the truck shaking a little on its springs, a
  wisp of exhaust from the stack.
- `walk`: half a wheel turn, with two opposed patches of road dust and
  a sprung chassis. Twelve poses keep the spokes or nuts within half
  their 36-degree spacing per sample.
- `row`: across water (once its owner has a dockyard) the truck rides the
  tank's powered pontoon ferry (`modern_vehicles._Ferry`), shortened to
  its length.

Team colour is the box's side panels and the cab's stripe.

Built at the origin facing +X, standing on Z = 0, with a `root`,
`face(direction)` and `pose(anim, t)` for render_all.py.

Materials are named `modtrade_*` (`kit.paint` keeps one material per name).
"""

import math

from industrial_trade import WHEEL_R
from kit import MeshBuilder, box, cylinder, empty, paint
from modern_vehicles import TAU, _disc, _Exhaust, _Ferry, _lofted_shell, _mats as _vehicle_mats, _shell_band, _tyre
from running_gear import scuff

NUTS = 10


def _mats():
    """The Modern vehicles' palette plus the truck's own materials."""
    m = _vehicle_mats()
    m.update(
        {
            "cab": paint("modtrade_cab_white", (0.86, 0.87, 0.86), (0.7, 0.71, 0.7), scale=5, roughness=0.35),
            "alu": paint("modtrade_aluminium", (0.7, 0.72, 0.74), (0.5, 0.52, 0.54), scale=10, roughness=0.35, metallic=0.7),
            "chrome": paint("modtrade_chrome", (0.82, 0.83, 0.85), (0.6, 0.61, 0.63), scale=6, roughness=0.15, metallic=0.9),
            "rim": paint("modtrade_wheel_steel", (0.6, 0.61, 0.62), (0.42, 0.43, 0.44), scale=8, roughness=0.4, metallic=0.5),
            "grille": paint("modtrade_grille", (0.1, 0.1, 0.11), (0.05, 0.05, 0.06), scale=8, roughness=0.5),
            "tint": paint("modtrade_tinted_glass", (0.1, 0.14, 0.18), (0.05, 0.07, 0.1), scale=4, roughness=0.08, metallic=0.5),
            "amber": paint("modtrade_amber", (0.95, 0.55, 0.1), (0.75, 0.38, 0.05), scale=4, roughness=0.25),
        }
    )
    return m


class Truck:
    """The box truck, about two tiles long, its cab toward +X. The `body`
    (everything on the springs) shakes over the wheels; the `ride` carries
    the body and the wheels, and is lifted onto the ferry for `row`."""

    FRONT = 0.56  # the front axle, under the cab
    REAR = (-0.36, -0.69)  # the tandem
    roll_distance = math.pi * WHEEL_R
    TRACK = 0.3  # half the distance between the wheels
    RAIL = 0.27  # top of the chassis rails
    CAB = (0.36, 0.86, 0.41, 0.97, 0.35)  # back, front, bottom, roof, half its width
    BOX = (-0.98, 0.31, 0.42, 1.02, 0.37)  # back, front, floor, roof, half its width

    def __init__(self):
        self.m = m = _mats()
        self.root = empty("truck")
        self.ride = empty("ride", parent=self.root)
        self.body = b = empty("body", parent=self.ride)
        self.wheels = []
        for side in (1, -1):
            for x in (self.FRONT, *self.REAR):
                self.wheels.append(self._wheel((x, side * self.TRACK, WHEEL_R), side, 0.08 if x == self.FRONT else 0.1))
        self.road_marks = [
            scuff(wheel, math.copysign(.041 if wheel.location.x > 0 else .051, wheel.location.y),
                  WHEEL_R, repeats=2, offset=wheel.location.x * 1.2)
            for wheel in self.wheels
        ]
        self._chassis(b)
        self._cab(b)
        self._box(b)
        self.exhaust = _Exhaust(m, b, [(0.33, -0.3, 1.13)], (-0.9, 0.0, 0.5), per=6, seed=17)
        self.ferry = _Ferry(m, self.root, length=2.3, beam=1.02, x0=-0.12)
        self.pose("idle", 0.0)

    def _wheel(self, at, side, width):
        """A rubber tyre on a steel disc wheel turning about Y: a ring of
        ten nuts round the hub, and the hub cap."""
        m = self.m
        r = WHEEL_R
        hub = empty("wheel", at, parent=self.ride)
        mb = MeshBuilder("truck_wheel")
        _tyre(mb, r, -width / 2, width / 2, m["rubber"], bead=0.05)
        # Tread: a ring of blocks across the tyre.
        for k in range(30):
            a = TAU * k / 30
            mb.box((math.sin(a) * (r + 0.002), 0.0, math.cos(a) * (r + 0.002)), (0.014, width * 0.85, 0.008), m["rubber"], rot=(0, a, 0))
        face = side * width * 0.3
        _disc(mb, r - 0.05, -face, face, m["rim"], segs=24)
        _disc(mb, r - 0.055, face, face + side * 0.01, m["rim"], segs=24, r1=r * 0.42)
        for k in range(NUTS):
            a = TAU * k / NUTS
            mb.box((math.sin(a) * r * 0.27, face + side * 0.014, math.cos(a) * r * 0.27), (0.012, 0.012, 0.012), m["black"], rot=(0, a, 0))
        _disc(mb, r * 0.15, face + side * 0.01, face + side * 0.03, m["chrome"], segs=12, r1=r * 0.1)
        mb.finish(parent=hub)
        return hub

    def _chassis(self, b):
        m = self.m
        mb = MeshBuilder("truck_chassis")
        rail = self.RAIL
        for y in (-0.2, 0.2):
            mb.box((-0.08, y, rail - 0.035), (1.86, 0.04, 0.07), m["black"])
        for x in (self.FRONT, *self.REAR):
            mb.box((x, 0.0, WHEEL_R), (0.04, 2 * self.TRACK - 0.06, 0.04), m["black"])
            for y in (-0.2, 0.2):
                mb.box((x, y, rail - 0.085), (0.24, 0.035, 0.03), m["black"])  # springs
        # Mudguards over the tandem, the fuel tank and battery box, side
        # guards between the axles, the rear under-run bar and tail lamps.
        x0 = self.BOX[0]
        for sgn in (1, -1):
            mb.box(((self.REAR[0] + self.REAR[1]) / 2, sgn * self.TRACK, self.BOX[2] - 0.015), (0.66, 0.13, 0.02), m["black"])
            mb.box((0.06, sgn * 0.35, rail - 0.02), (0.34, 0.016, 0.022), m["alu"])
            mb.box((0.06, sgn * 0.35, rail - 0.08), (0.34, 0.016, 0.022), m["alu"])
            mb.box((x0 + 0.02, sgn * 0.32, 0.29), (0.05, 0.08, 0.04), m["red"])
            mb.box((x0 + 0.02, sgn * 0.24, 0.29), (0.05, 0.05, 0.04), m["amber"])
        mb.box((x0 + 0.02, 0.0, 0.22), (0.04, 0.6, 0.04), m["alu"])
        mb.finish(parent=b)
        cylinder(0.065, 0.26, (0.06, -0.27, 0.23), m["alu"], verts=16, rot=(0, math.pi / 2, 0), parent=b)
        box((0.16, 0.1, 0.1), (0.06, 0.27, 0.23), m["black"], parent=b)
        # The exhaust stack, up the back of the cab.
        cylinder(0.022, 0.75, (0.33, -0.3, 0.73), m["chrome"], verts=12, parent=b)
        cylinder(0.03, 0.2, (0.33, -0.3, 0.82), m["black"], verts=12, parent=b)  # heat shield
        cylinder(0.024, 0.04, (0.33, -0.3, 1.11), m["black"], verts=12, parent=b)

    def _cab(self, b):
        """The cab over the front axle: a rounded white shell with the team
        stripe, glass, grille, lamps, mirrors and a step under each door."""
        m = self.m
        x0, x1, z0, z1, W = self.CAB
        mid, half = (x0 + x1) / 2, (x1 - x0) / 2
        cab = empty("cab", (mid, 0.0, 0.0), parent=b)
        levels = [(z0, half, half, W), (0.62, half, half, W), (z1 - 0.06, half - 0.03, half, W - 0.01), (z1, half - 0.06, half - 0.01, W - 0.04)]
        sh = MeshBuilder("cab_shell")
        _lofted_shell(sh, levels, m["cab"], n=5.0, segs=40)
        _shell_band(sh, levels, 0.5, 0.56, m["team"], -math.pi * 0.62, math.pi * 0.62, n=5.0, out=1.012, segs=40)
        sh.finish(parent=cab)
        # The windscreen, raked back a little, and the side windows.
        rake = math.atan2(0.03, 0.29)
        box((0.008, 2 * W - 0.1, 0.25), (half - 0.012, 0.0, 0.8), m["tint"], rot=(0, -rake, 0), parent=cab)
        box((0.012, 2 * W - 0.08, 0.02), (half - 0.004, 0.0, 0.67), m["black"], parent=cab)
        for sgn in (1, -1):
            box((0.26, 0.008, 0.2), (0.04, sgn * (W + 0.002), 0.79), m["tint"], parent=cab)
            # The door's shut line and handle.
            box((0.006, 0.006, 0.42), (-0.15, sgn * (W + 0.003), 0.62), m["grille"], parent=cab)
            box((0.05, 0.01, 0.014), (-0.1, sgn * (W + 0.006), 0.66), m["black"], parent=cab)
            # Steps, and the wheel arch's flap.
            box((0.12, 0.07, 0.018), (-0.21, sgn * (W - 0.02), z0 - 0.06), m["black"], parent=cab)
            box((0.32, 0.12, 0.02), (self.FRONT - mid, sgn * self.TRACK, z0 - 0.01), m["black"], parent=cab)
            # A mirror on an arm.
            arm = MeshBuilder("mirror_arm")
            arm.tube([(half - 0.05, sgn * W, 0.72), (half - 0.02, sgn * (W + 0.1), 0.74), (half - 0.03, sgn * (W + 0.11), 0.8)], 0.007, m["black"], sides=5)
            arm.finish(parent=cab)
            box((0.03, 0.04, 0.12), (half - 0.03, sgn * (W + 0.115), 0.79), m["black"], parent=cab)
        # Marker lamps along the front of the roof.
        for y in (-0.2, 0.0, 0.2):
            box((0.03, 0.04, 0.02), (half - 0.07, y, z1 + 0.008), m["amber"], parent=cab)
        # Grille, bumper and lamps below the windscreen.
        gx = half + 0.004
        box((0.012, 0.46, 0.16), (gx, 0.0, 0.5), m["grille"], parent=cab)
        for k in range(5):
            box((0.006, 0.42, 0.012), (gx + 0.006, 0.0, 0.44 + 0.03 * k), m["alu"], parent=cab)
        box((0.07, 2 * W + 0.02, 0.1), (half + 0.02, 0.0, z0 - 0.02), m["grille"], parent=cab)
        for sgn in (1, -1):
            box((0.012, 0.11, 0.05), (half + 0.056, sgn * (W - 0.09), z0 - 0.015), m["lens"], parent=cab)
            box((0.012, 0.04, 0.05), (half + 0.056, sgn * (W - 0.01), z0 - 0.015), m["amber"], parent=cab)

    def _box(self, b):
        """The box body: an aluminium frame, ribbed team panels down the
        sides, a white roof, roll-up doors at the back."""
        m = self.m
        x0, x1, z0, z1, W = self.BOX
        rail = self.RAIL
        mb = MeshBuilder("box_body")
        # Cross-members on the rails, and the floor.
        for k in range(6):
            x = x0 + 0.08 + (x1 - x0 - 0.16) * k / 5
            mb.box((x, 0.0, (rail + z0) / 2), (0.04, 0.44, z0 - rail), m["black"])
        mb.box(((x0 + x1) / 2, 0.0, z0 + 0.015), (x1 - x0, 2 * W, 0.03), m["alu"])
        # The box itself: white, the team panels set into its sides.
        mb.box(((x0 + x1) / 2, 0.0, (z0 + z1) / 2 + 0.015), (x1 - x0 - 0.02, 2 * W - 0.02, z1 - z0 - 0.03), m["cab"])
        for sgn in (1, -1):
            mb.box(((x0 + x1) / 2, sgn * (W - 0.006), (z0 + z1) / 2 + 0.01), (x1 - x0 - 0.08, 0.008, z1 - z0 - 0.12), m["team"])
            # Ribs down the sides, and the top and bottom rails.
            for k in range(7):
                x = x0 + 0.04 + (x1 - x0 - 0.08) * k / 6
                mb.box((x, sgn * (W - 0.001), (z0 + z1) / 2 + 0.015), (0.025, 0.012, z1 - z0 - 0.02), m["alu"])
            for z in (z0 + 0.03, z1 - 0.012):
                mb.box(((x0 + x1) / 2, sgn * (W - 0.002), z), (x1 - x0, 0.016, 0.03), m["alu"])
        # Corner posts and the roof's edge.
        for x in (x0 + 0.012, x1 - 0.012):
            for y in (-W + 0.012, W - 0.012):
                mb.box((x, y, (z0 + z1) / 2 + 0.015), (0.03, 0.03, z1 - z0), m["alu"])
        for y in (-W + 0.01, W - 0.01):
            mb.box(((x0 + x1) / 2, y, z1 + 0.005), (x1 - x0, 0.02, 0.02), m["alu"])
        # When viewed straight from behind the side panels disappear.
        # Continue the livery over the roof lip and onto two door slats.
        mb.box((x0 + .115, 0., z1 + .003), (.17, 2*W - .062, .006), m["team"])
        # The roll-up door at the back: slats, a handle, a step.
        for k in range(8):
            z = z0 + 0.06 + (z1 - z0 - 0.1) * (k + 0.5) / 8
            finish = m["team"] if z > z1 - .22 else m["alu"]
            mb.box((x0 - 0.004, 0.0, z), (0.008, 2 * W - 0.07, (z1 - z0 - 0.1) / 8 - 0.008), finish)
        mb.box((x0 - 0.012, 0.0, z0 + 0.1), (0.016, 0.16, 0.025), m["black"])
        mb.box((x0 + 0.02, 0.0, z0 - 0.06), (0.06, 0.3, 0.02), m["black"])
        mb.finish(parent=b)

    def face(self, direction):
        """Direction index 0..7, counter-clockwise from +X in 45 degree steps."""
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def _roll(self, turn):
        for wheel in self.wheels:
            wheel.rotation_euler = (0, turn, 0)

    def pose(self, anim, t):
        rowing = anim == "row"
        self.ferry.show(rowing)
        b = self.body
        b.location = (0, 0, 0)
        b.rotation_euler = (0, 0, 0)
        if rowing:
            bob, pitch = self.ferry.pose(t)
            self.ride.location = (0, 0, _Ferry.DECK + 0.008 + bob)
            self.ride.rotation_euler = (0, pitch, 0)
            self._roll(0.0)
            self.exhaust.pose(t, 0.0)
            return
        self.ride.location = (0, 0, 0)
        self.ride.rotation_euler = (0, 0, 0)
        if anim == "walk":
            self._roll(math.pi * t)
            b.location = (0, 0, 0.008 * math.sin(TAU * t))
            b.rotation_euler = (0.003 * math.sin(TAU * t), 0.009 * math.sin(TAU * t - 1.1), 0)
            self.exhaust.pose(t, 0.6, drift=0.5, rise=0.18)
            return
        # Idling: the engine's shudder and a wisp from the stack.
        self._roll(0.0)
        b.location = (0, 0, 0.0025 * math.sin(2 * TAU * t))
        b.rotation_euler = (0.0015 * math.sin(TAU * t), 0.0015 * math.sin(2 * TAU * t + 0.4), 0)
        self.exhaust.pose(t, 0.4, drift=0.2, rise=0.32)


# Portraits framed for this look, with the rig turned as render_all turns the
# caravan's (265 degrees): look-at target and framed size.
PORTRAIT_FRAMING = {"caravan": ((0.0, 0.0, 0.5), 2.2)}

# The ferry reaches past the caravan's bounds.
UNIT_BOUNDS = {"caravan": ((-1.45, -1.45, 0.0), (1.45, 1.45, 1.5))}

UNITS = {"caravan": Truck}
