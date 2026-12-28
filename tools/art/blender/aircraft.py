"""The aircraft of a squadron: one look for every culture, in the team colour.
None is a copy of a real make. See render_all.py, "Aircraft".

- `Biplane` (from the Industrial Age): linen wings on spruce struts braced
  with wire, a varnished plywood body, a rotary engine in a team-painted
  cowling, the airscrew a blur, and a pilot in the open with his scarf out
  behind him.
- `Jet` (the Modern Age's Fighter-Bomber): a swept-wing jet in bare metal
  with an open nose, a bubble canopy, and two bombs under each wing.

Both carry the team colour on the nose, the outer wings, the tail and a band
round the body, so whose they are can be told from above.

A plane is about a tile and a half across. It is modelled about the middle of
its height, nose along +X, so that it turns and banks about its own middle:
`Biplane.WHEELS` is how far below that its wheels stand, for one that is
parked (`parked`, with its airscrew still).

`BiplaneSheet` and `JetSheet` are what `render_all.UNITS` renders. The clips
hold every way a plane is seen, and the game picks the frame by itself, as
`client/src/aircraft.rs` says. Each has the usual row for each of 8 headings,
and the frames in it turn on from there to the next:

- `idle`: parked, in 2 steps, so at 16 headings.
- `fly`: level, in 4 steps, so at 32.
- `left` and `right`: leaning into a turn, 4 steps at each bank in `BANKS`.
- `spin`: coming down out of control, nose down, one turn of a spiral in 2
  steps a heading.
- `wreck`: what is left of it on the ground.

One sheet each for flying level and for either turn keeps them as sharp as
everything else on the map: no sheet may be wider than 2048 pixels.

`planform` is the plane from straight above: the shape of its shadow on the
ground far below it.
"""

import math
import random

import bmesh
import bpy
from mathutils import Matrix, Vector

import kit
from industrial_engines import _halo, _quiet
from kit import MeshBuilder, cylinder, empty, paint, ring, sphere, tint

TAU = math.tau

# How far a plane leans into a turn, in degrees.
BANKS = (16.0, 32.0)
# Headings in the air from one row of a sheet to the next.
STEPS = 4
# Room for every pose, about the middle of a plane or the ground under it.
BOUNDS = ((-1.02, -1.02, -0.5), (1.02, 1.02, 0.72))
# How much ground a planform shows, in tiles a side.
PLANFORM = 1.8


def _clear(name, colour, alpha, rough=0.4):
    """Something seen through: the airscrew's disc, hot air."""
    mat = bpy.data.materials.get(name)
    if mat is not None:
        return mat
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    if hasattr(mat, "surface_render_method"):
        mat.surface_render_method = "BLENDED"
    bsdf = mat.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (*colour, 1.0)
    bsdf.inputs["Roughness"].default_value = rough
    bsdf.inputs["Alpha"].default_value = alpha
    mat["team"] = 0
    return mat


def _veil(obj):
    """Seen through: it casts no shadow, and hides no team colour."""
    _quiet(obj)["veil"] = 1
    return obj


def materials():
    return {
        "team": paint("air_team_paint", (0, 0, 0), team=True, roughness=0.6),
        "linen": paint("air_linen_cloth", (0.8, 0.69, 0.48), (0.64, 0.53, 0.34), scale=9, roughness=0.8),
        "seam": paint("air_seam_cloth", (0.58, 0.47, 0.3), (0.45, 0.36, 0.22), scale=9),
        "varnish": paint("air_varnished_wood", (0.5, 0.235, 0.09), (0.33, 0.14, 0.05), scale=9, roughness=0.42),
        "spruce": paint("air_spruce_wood", (0.68, 0.42, 0.17), (0.5, 0.28, 0.1), scale=10, roughness=0.5),
        "black": paint("air_blacked_iron", (0.1, 0.1, 0.11), (0.05, 0.05, 0.055), scale=8, roughness=0.45, metallic=0.4),
        "steel": paint("air_steel", (0.42, 0.43, 0.45), (0.27, 0.28, 0.3), scale=8, roughness=0.35, metallic=0.6),
        "brass": paint("air_brass", (0.86, 0.64, 0.27), (0.6, 0.41, 0.14), scale=8, roughness=0.3, metallic=0.7),
        "rubber": paint("air_rubber", (0.09, 0.09, 0.095), (0.05, 0.05, 0.055), scale=8, roughness=0.8),
        "leather": paint("air_leather", (0.33, 0.17, 0.08), (0.2, 0.1, 0.05), scale=12, roughness=0.6),
        "skin": paint("air_face", (0.86, 0.6, 0.45), (0.7, 0.45, 0.32), scale=8),
        "metal": paint("air_bare_metal", (0.66, 0.68, 0.7), (0.5, 0.52, 0.55), scale=3, roughness=0.36, metallic=0.55),
        "panel": paint("air_panel_metal", (0.42, 0.44, 0.47), (0.32, 0.34, 0.37), scale=5, roughness=0.4, metallic=0.55),
        "burnt": paint("air_burnt_metal", (0.3, 0.24, 0.2), (0.16, 0.13, 0.12), scale=9, roughness=0.45, metallic=0.6),
        "olive": paint("air_bomb_olive", (0.2, 0.22, 0.1), (0.13, 0.145, 0.065), scale=6, roughness=0.6),
        "yellow": paint("air_bomb_ring", (0.9, 0.66, 0.1), (0.72, 0.5, 0.06), scale=6, roughness=0.5),
        "white": paint("air_white", (0.93, 0.92, 0.88), (0.8, 0.79, 0.74), scale=6, roughness=0.5),
        "glass": paint("air_canopy", (0.1, 0.36, 0.44), (0.04, 0.17, 0.24), scale=3, roughness=0.1, metallic=0.35),
        "bore": paint("air_bore", (0.025, 0.025, 0.03), (0.01, 0.01, 0.012), roughness=0.7),
        "blur": _clear("air_airscrew_blur", (0.62, 0.36, 0.15), 0.17),
        "blade_blur": _clear("air_airscrew_blade_blur", (0.66, 0.36, 0.13), 0.5),
        "ember": _halo("air_jet_ember", (1.0, 0.3, 0.03), 2.6),
        "heat": _halo("air_jet_heat", (1.0, 0.36, 0.06), 0.55),
    }


# Shapes ------------------------------------------------------------------------


def _oval(x, half_y, half_z, zc=0.0, n=2.0, segs=20):
    """A closed loop round the X axis at x: an ellipse, squarer with `n`."""
    pts = []
    for k in range(segs):
        a = TAU * k / segs
        c, s = math.cos(a), math.sin(a)
        e = 2.0 / n
        pts.append((x, half_y * math.copysign(abs(c) ** e, c), zc + half_z * math.copysign(abs(s) ** e, s)))
    return pts


def _section(y, lead, chord, z, thick, camber=0.045, segs=7):
    """A wing's section at y: the leading edge at x = `lead`, `chord` back to
    the trailing edge, over the top and back along the bottom."""

    def at(s, side):
        # Thickest a third of the way back, and arched a little.
        body = 1.4845 * math.sqrt(s) - 0.63 * s - 1.758 * s**2 + 1.4215 * s**3 - 0.5075 * s**4
        arch = 4 * camber * s * (1 - s)
        return (lead - chord * s, y, z + chord * arch + side * thick * body)

    s = [(k / segs) ** 1.6 for k in range(segs + 1)]
    return [at(v, 1) for v in s] + [at(v, -1) for v in reversed(s[1:-1])]


class _Wing:
    """One side's wing: straight in plan from root to tip, its tip rounded.
    `at` gives a section's lead, chord, height and thickness at `y`."""

    def __init__(self, root, tip, side=1, round_=0.1):
        self.root, self.tip, self.side, self.round = root, tip, side, round_

    def at(self, y):
        (y0, *a), (y1, *b) = self.root, self.tip
        t = (y - y0) / (y1 - y0)
        lead, chord, z, thick = (p + (q - p) * t for p, q in zip(a, b))
        short = 1.0
        if y > y1 - self.round:
            u = min(1.0, (y - (y1 - self.round)) / self.round)
            short = max(0.24, math.sqrt(1.0 - u * u * 0.97))
        cut = chord * (1.0 - short)
        return lead - cut * 0.45, chord * short, z, thick * (0.35 + 0.65 * short)

    def skin(self, mb, y0, y1, mat, camber=0.045, step=0.03):
        """The stretch of it from y0 to y1."""
        n = max(1, math.ceil((y1 - y0) / step))
        mb.loft(
            [_section(self.side * y, *self.at(y), camber) for y in (y0 + (y1 - y0) * k / n for k in range(n + 1))],
            mat,
            smooth=True,
        )

    def top(self, y, s, camber=0.045):
        """The point of its upper side a share `s` of the chord back."""
        lead, chord, z, thick = self.at(y)
        body = 1.4845 * math.sqrt(s) - 0.63 * s - 1.758 * s**2 + 1.4215 * s**3 - 0.5075 * s**4
        return Vector((lead - chord * s, self.side * y, z + chord * 4 * camber * s * (1 - s) + thick * body))

    def chord_strip(self, mb, y, mat, width=0.007, high=0.004, s0=0.04, s1=0.95, camber=0.045):
        """A narrow strip over its upper side from front to back: a rib under
        the cloth, a seam between panels."""
        n = 6
        rings = []
        for k in range(n + 1):
            p = self.top(y, s0 + (s1 - s0) * k / n, camber)
            rings.append([(p.x, p.y - width / 2, p.z - 0.004), (p.x, p.y + width / 2, p.z - 0.004), (p.x, p.y + width / 2, p.z + high), (p.x, p.y - width / 2, p.z + high)])
        mb.loft(rings, mat)

    def span_strip(self, mb, s, y0, y1, mat, width=0.007, high=0.003, camber=0.045):
        """And one along it, `s` of the chord back: a spar, a hinge."""
        n = 6
        rings = []
        for k in range(n + 1):
            p = self.top(y0 + (y1 - y0) * k / n, s, camber)
            rings.append([(p.x - width / 2, p.y, p.z - 0.004), (p.x + width / 2, p.y, p.z - 0.004), (p.x + width / 2, p.y, p.z + high), (p.x - width / 2, p.y, p.z + high)])
        mb.loft(rings, mat)

    def disc(self, mb, y, s, r, mat, lift=0.004, inner=0.0, camber=0.045, segs=28):
        """A round marking lying on its upper side, or a ring."""
        centre = self.top(y, s, camber)
        lead, chord, *_ = self.at(y)

        def at(a, rr):
            x, yy = centre.x + rr * math.cos(a), y + rr * math.sin(a)
            here_lead, here_chord, *_ = self.at(yy)
            share = min(0.98, max(0.02, (here_lead - x) / here_chord))
            p = self.top(yy, share, camber)
            return p + Vector((0, 0, lift))

        idx = mb._slot(mat)
        rings = [r] if not inner else [r, inner]
        rims = [[mb.bm.verts.new(tuple(at(TAU * k / segs, rr))) for k in range(segs)] for rr in rings]
        if inner:
            for k in range(segs):
                j = (k + 1) % segs
                mb._face([rims[0][k], rims[0][j], rims[1][j], rims[1][k]], idx, True)
        else:
            mid = mb.bm.verts.new(tuple(centre + Vector((0, 0, lift))))
            for k in range(segs):
                mb._face([rims[0][k], rims[0][(k + 1) % segs], mid], idx, True)


def _plate(mb, outline, half, mat):
    """An upright plate in the XZ plane, `half` thick either side of y = 0,
    thinner at its edge: a fin, a rudder."""
    inner = Vector((sum(x for x, _ in outline) / len(outline), 0, sum(z for _, z in outline) / len(outline)))
    rings = []
    for y, k in ((-half * 0.35, 1.0), (-half, 0.9), (half, 0.9), (half * 0.35, 1.0)):
        rings.append([(inner.x + (x - inner.x) * k, y, inner.z + (z - inner.z) * k) for x, z in outline])
    mb.loft(rings, mat)


def _bomb(mb, m, at, length, r):
    """A bomb hung nose forward from `at`: a round nose, a body with a ring
    of paint, and four fins."""
    x, y, z = at
    profile = [(0.5, 0.05), (0.46, 0.45), (0.36, 0.82), (0.2, 1.0), (-0.1, 1.0), (-0.32, 0.66), (-0.5, 0.3)]
    rings = [_oval(x + length * u, r * k, r * k, 0.0, segs=12) for u, k in profile]
    mb.loft([[(px, y + py, z + pz) for px, py, pz in loop] for loop in rings], m["olive"], smooth=True)
    band = [_oval(x + length * u, r * 1.05, r * 1.05, segs=12) for u in (0.22, 0.13)]
    mb.loft([[(px, y + py, z + pz) for px, py, pz in loop] for loop in band], m["yellow"], smooth=True)
    for k in range(4):
        a = TAU * (k + 0.5) / 4
        mb.box((x - length * 0.42, y + r * 0.85 * math.cos(a), z + r * 0.85 * math.sin(a)), (length * 0.24, r * 1.3, r * 0.16), m["olive"], rot=(a, 0, 0))


# Planes ------------------------------------------------------------------------


class _Plane:
    """What both share: a root that turns on the map, and the plane on it,
    which banks and dives about its middle."""

    # How far below its middle the ground is under one that is parked. One
    # that isn't `whole` has let its bombs go, and nobody is in it.
    WHEELS = 0.3

    def __init__(self, name):
        self.m = materials()
        self.root = empty(name)
        self.plane = empty("plane", parent=self.root)

    def face(self, direction):
        """Direction index 0..7, counter-clockwise from +X in 45 degree steps."""
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def lay(self, yaw=0.0, bank=0.0, dive=0.0):
        """Turned a little further left, rolled to the left and nose down, in
        radians."""
        turn = Matrix.Rotation(yaw, 3, "Z") @ Matrix.Rotation(dive, 3, "Y") @ Matrix.Rotation(-bank, 3, "X")
        self.plane.rotation_euler = turn.to_euler()

    def pose(self, anim, frame):
        turn = TAU / 8 / STEPS * (frame % STEPS)
        if anim == "spin":
            self.lay(TAU / 16 * frame, math.radians(64), math.radians(38))
        elif anim in ("left", "right"):
            bank = math.radians(BANKS[frame // STEPS])
            self.lay(turn, bank if anim == "left" else -bank)
        else:
            self.lay(turn)


class Biplane(_Plane):
    WHEELS = 0.415
    SPAN = 0.79  # to one tip

    def __init__(self, turning=True, whole=True):
        super().__init__("biplane")
        self.whole = whole
        self._wings()
        self._body()
        self._engine(turning)
        self._tail()
        if whole:
            self._pilot()
        self._wheels()

    def _wings(self):
        m, p = self.m, self.plane
        mb = MeshBuilder("wings")
        for s in (-1, 1):
            # (y, leading edge, chord, height, half thickness): the upper wing
            # a little ahead of the lower one, both rising toward the tips.
            upper = _Wing((0.0, 0.27, 0.34, 0.165, 0.021), (self.SPAN, 0.25, 0.31, 0.2, 0.014), s)
            lower = _Wing((0.05, 0.2, 0.32, -0.125, 0.021), (0.72, 0.18, 0.29, -0.085, 0.014), s)
            for wing, (a, b), end in ((upper, (0.34, 0.7), self.SPAN), (lower, (0.38, 0.64), 0.72)):
                start = wing.root[0]
                wing.skin(mb, start, a, m["linen"])
                wing.skin(mb, a, b, m["team"])
                wing.skin(mb, b, end, m["linen"])
                y = start + 0.045
                while y < end - 0.05:
                    if min(abs(y - a), abs(y - b)) > 0.02:
                        wing.chord_strip(mb, y, m["team"] if a < y < b else m["seam"])
                    y += 0.0735
                # Where the cloth is stitched to the spar, and the ailerons.
                wing.span_strip(mb, 0.24, start, a, m["seam"])
                wing.span_strip(mb, 0.72, a - 0.04, end - 0.07, m["black"], width=0.008)
                for edge in (a, b):
                    wing.chord_strip(mb, edge, m["black"], width=0.008)
            upper.disc(mb, 0.52, 0.44, 0.105, m["linen"], lift=0.007)
            upper.disc(mb, 0.52, 0.44, 0.052, m["team"], lift=0.0095)
            # Struts, their iron feet, and the wires between them.
            for y in (0.33, 0.62):
                for u, v in ((0.2, 0.16), (0.03, -0.02)):
                    a = Vector((v, s * y, lower.at(y)[2] + 0.02))
                    b = Vector((u, s * (y + 0.01), upper.at(y)[2] - 0.004))
                    mb.tube([a, b], 0.0125, m["spruce"], sides=8)
                    for q, d in ((a, 1), (b, -1)):
                        mb.tube([q, q + (b - a).normalized() * 0.022 * d], 0.017, m["black"], sides=8)
            for u, v in ((0.2, 0.16), (0.03, -0.02)):
                low, high = lower.at(0.33)[2] + 0.02, upper.at(0.33)[2]
                out_low, out_high = lower.at(0.62)[2] + 0.02, upper.at(0.62)[2]
                for a, b in (
                    ((v, s * 0.33, low), (u, s * 0.62, out_high)),
                    ((u, s * 0.33, high), (v, s * 0.62, out_low)),
                    ((v, s * 0.1, -0.1), (u, s * 0.33, high)),
                    ((u, s * 0.13, 0.15), (v, s * 0.33, low)),
                ):
                    mb.tube([a, b], 0.0036, m["steel"], sides=4)
            # The short struts that hold the upper wing over the body.
            for x, back in ((0.2, 0.02), (0.02, -0.03)):
                mb.tube([(x + back * 0.5, s * 0.075, 0.055), (x, s * 0.125, 0.165)], 0.011, m["spruce"], sides=8)
        mb.finish(parent=p)

    def _body(self):
        m, p = self.m, self.plane
        mb = MeshBuilder("body")
        # (x, half width, half height, middle): slab sided behind the engine
        # and narrowing to an upright edge at the tail.
        stations = [
            (0.25, 0.122, 0.122, -0.03),
            (0.12, 0.12, 0.125, -0.03),
            (-0.04, 0.112, 0.122, -0.03),
            (-0.2, 0.094, 0.11, -0.026),
            (-0.29, 0.079, 0.096, -0.022),
            (-0.37, 0.064, 0.083, -0.016),
            (-0.48, 0.042, 0.064, -0.006),
            (-0.62, 0.012, 0.036, 0.004),
        ]

        def loop(station, grow=0.0):
            x, w, h, zc = station
            return _oval(x, w + grow, h + grow, zc, n=2.7)

        mb.loft([loop(s) for s in stations], m["varnish"], smooth=True)
        # The band that says whose it is, edged in white.
        mb.loft([loop(s, 0.004) for s in stations[4:6]], m["team"], smooth=True)
        for a, b in ((4, 3), (5, 6)):
            here, on = stations[a], stations[b]
            edge = tuple(q + (r - q) * 0.17 for q, r in zip(here, on))
            mb.loft([loop(here, 0.0045), loop(edge, 0.0045)], m["white"], smooth=True)
        # Two guns over the engine, firing through the airscrew.
        for s in (-1, 1):
            mb.box((0.1, s * 0.035, 0.098), (0.13, 0.026, 0.036), m["black"])
            mb.tube([(0.16, s * 0.035, 0.102), (0.34, s * 0.035, 0.108)], 0.01, m["black"], sides=8)
        # Panels and the oil that runs back from the engine.
        for x in (0.235, 0.05):
            near = [s for s in stations if s[0] >= x][-1]
            mb.loft([[(x + dx, y, z) for _, y, z in _oval(0, near[1] + 0.003, near[2] + 0.003, near[3], n=2.7)] for dx in (0.004, -0.004)], m["black"], smooth=True)
        # Bombs in a row between the wheels, and one under each wing.
        for y in (-0.05, 0.05) if self.whole else ():
            _bomb(mb, m, (0.06, y, -0.19), 0.2, 0.031)
        for y in (-0.24, 0.24) if self.whole else ():
            mb.box((0.03, y, -0.15), (0.06, 0.014, 0.04), m["black"])
            _bomb(mb, m, (0.03, y, -0.19), 0.18, 0.028)
        mb.finish(parent=p)

    def _engine(self, turning):
        m, p = self.m, self.plane
        mb = MeshBuilder("engine")
        # The cowling, open in front: over the outside, round the lip, and
        # back in.
        outside = [(0.215, 0.124), (0.24, 0.138), (0.34, 0.142), (0.385, 0.134)]
        lip = [(0.385, 0.134), (0.402, 0.122), (0.396, 0.108)]
        inside = [(0.396, 0.108), (0.3, 0.104), (0.29, 0.02)]
        for run, mat in ((outside, "team"), (lip, "brass"), (inside, "bore")):
            mb.loft([_oval(x, r, r, -0.03, segs=28) for x, r in run], m[mat], smooth=True, cap=False)
        for k in range(9):
            a = TAU * k / 9 + 0.2
            c, s = math.cos(a), math.sin(a)
            mb.tube([(0.355, 0.03 * c, -0.03 + 0.03 * s), (0.355, 0.1 * c, -0.03 + 0.1 * s)], 0.0205, m["steel"], sides=8)
            mb.tube([(0.379, 0.034 * c, -0.03 + 0.034 * s), (0.379, 0.092 * c, -0.03 + 0.092 * s)], 0.005, m["brass"], sides=5)
        mb.finish(parent=p)
        cylinder(0.04, 0.05, (0.375, 0, -0.03), m["black"], verts=14, rot=(0, math.pi / 2, 0), parent=p)
        cylinder(0.026, 0.07, (0.42, 0, -0.03), m["brass"], verts=14, radius_top=0.019, rot=(0, math.pi / 2, 0), parent=p)
        sphere(0.021, (0.455, 0, -0.03), m["brass"], subdiv=2, parent=p)
        x, r = 0.435, 0.285
        blades = MeshBuilder("airscrew")
        if not turning:
            for s in (-1, 1):
                n = 7
                rings = []
                for k in range(n + 1):
                    u = k / n
                    w = 0.021 + 0.05 * math.sin(math.pi * min(1.0, u * 1.06)) ** 0.8
                    t = 0.014 * (1 - 0.7 * u)
                    turn = 0.9 - 0.65 * u
                    across = Vector((math.sin(turn), math.cos(turn), 0)) * w / 2
                    face = Vector((math.cos(turn), -math.sin(turn), 0)) * t / 2
                    centre = Vector((x, 0, -0.03 + s * (0.02 + (r - 0.02) * u)))
                    rings.append([tuple(centre + across * s + face), tuple(centre - across * s + face), tuple(centre - across * s - face), tuple(centre + across * s - face)])
                blades.loft(rings, m["spruce"])
            hub = empty("airscrew", parent=p)
            obj = blades.finish(parent=hub)
            pivot = Vector((0, 0, -0.03))
            hub.rotation_euler = (0.5, 0, 0)
            hub.location = pivot - Matrix.Rotation(0.5, 3, "X") @ pivot
            return
        # Turning, it is a disc with the two blades smeared round it.
        idx = blades._slot(m["blur"])
        rim = [blades.bm.verts.new((x, r * math.cos(TAU * k / 40), -0.03 + r * math.sin(TAU * k / 40))) for k in range(40)]
        blades._face(rim, idx, False)
        idx = blades._slot(m["blade_blur"])
        for start in (0.62, 0.62 + math.pi):
            for part in range(3):
                # Three sweeps one over the other, so its edges are soft.
                wide = 0.62 - 0.17 * part
                fan = [blades.bm.verts.new((x + 0.003 + 0.002 * part, 0.03 * math.cos(start), -0.03 + 0.03 * math.sin(start)))]
                for k in range(9):
                    a = start + wide * (k / 8 - 0.5)
                    fan.append(blades.bm.verts.new((x + 0.003 + 0.002 * part, r * math.cos(a), -0.03 + r * math.sin(a))))
                blades._face(fan, idx, False)
        _veil(blades.finish(parent=p))

    def _tail(self):
        m, p = self.m, self.plane
        mb = MeshBuilder("tail")
        for s in (-1, 1):
            plane = _Wing((0.0, -0.43, 0.2, 0.012, 0.012), (0.27, -0.47, 0.15, 0.02, 0.008), s, round_=0.08)
            plane.skin(mb, 0.0, 0.27, m["linen"], camber=0.0)
            for y in (0.07, 0.14, 0.2):
                plane.chord_strip(mb, y, m["seam"], s1=0.52, camber=0.0)
            # The elevator, in the team colour, on its hinge.
            n = 6
            rings = []
            for k in range(n + 1):
                y = 0.035 + 0.215 * k / n
                front, back = plane.top(y, 0.56, 0.0), plane.top(y, 0.97, 0.0)
                rings.append([(front.x, front.y, 0.029), (back.x, back.y, 0.025), (back.x, back.y, 0.009), (front.x, front.y, 0.005)])
            mb.loft(rings, m["team"])
            mb.tube([plane.top(0.03, 0.55, 0.0) + Vector((0, 0, 0.002)), plane.top(0.25, 0.55, 0.0) + Vector((0, 0, 0.002))], 0.005, m["black"], sides=5)
            mb.tube([(-0.5, s * 0.03, -0.03), (-0.52, s * 0.17, 0.008)], 0.005, m["steel"], sides=5)
            mb.tube([(-0.54, 0, 0.17), (-0.52, s * 0.19, 0.022)], 0.0033, m["steel"], sides=4)
        # Fin, and the rudder behind it in the team colour with a white edge.
        _plate(mb, [(-0.44, 0.03), (-0.55, 0.19), (-0.575, 0.2), (-0.575, 0.0)], 0.009, m["linen"])
        rudder = [(-0.575, -0.03), (-0.575, 0.22), (-0.61, 0.235), (-0.66, 0.215), (-0.692, 0.15), (-0.695, 0.06), (-0.67, -0.02), (-0.63, -0.045)]
        _plate(mb, rudder, 0.011, m["team"])
        _plate(mb, [(-0.625, 0.045), (-0.625, 0.165), (-0.645, 0.165), (-0.645, 0.045)], 0.0135, m["white"])
        mb.tube([(-0.5, 0, -0.05), (-0.6, 0, -0.115)], 0.011, m["spruce"], sides=6, radius_end=0.008)
        mb.finish(parent=p)

    def _pilot(self):
        m, p = self.m, self.plane
        at = (-0.155, 0.0, 0.085)
        rim = ring(0.066, 0.0125, at, m["leather"], parent=p, segments=22)
        rim.scale = (1.15, 0.95, 1.0)
        cylinder(0.06, 0.012, (at[0], 0, at[2] - 0.002), m["bore"], verts=18, parent=p)
        sphere(0.062, (at[0] - 0.004, 0, 0.083), m["leather"], scale=(0.75, 1.0, 0.7), parent=p)
        sphere(0.047, (at[0], 0, 0.158), m["leather"], scale=(1.05, 0.95, 1.02), parent=p)
        sphere(0.037, (at[0] + 0.018, 0, 0.15), m["skin"], scale=(0.9, 0.86, 0.9), parent=p)
        mb = MeshBuilder("pilot")
        for s in (-1, 1):
            mb.tube([(at[0] + 0.044, s * 0.018, 0.162), (at[0] + 0.055, s * 0.018, 0.162)], 0.0135, m["black"], sides=10)
        # A little windscreen, and the scarf, out behind him in the wind.
        mb.box((at[0] + 0.092, 0, 0.115), (0.006, 0.07, 0.05), m["glass"], rot=(0, -0.35, 0))
        for off in (-0.012, 0.012):
            rings = []
            for k in range(9):
                u = k / 8
                x = at[0] - 0.02 - 0.21 * u
                y = off + 0.03 * math.sin(4.3 * u + off * 60) * u
                z = 0.125 + 0.018 * math.sin(6.5 * u + 0.6 + off * 40)
                w = 0.014 + 0.006 * u
                rings.append([(x, y - w, z - 0.004), (x, y + w, z - 0.004), (x, y + w, z + 0.004), (x, y - w, z + 0.004)])
            mb.loft(rings, m["team"], smooth=True)
        mb.finish(parent=p)
        ring(0.034, 0.014, (at[0], 0, 0.122), m["team"], parent=p, segments=16)

    def _wheels(self):
        m, p = self.m, self.plane
        z, r = -self.WHEELS + 0.09, 0.09
        mb = MeshBuilder("undercarriage")
        for s in (-1, 1):
            for x in (0.235, 0.02):
                mb.tube([(x, s * 0.07, -0.13), (0.135, s * 0.155, z)], 0.0115, m["spruce"], sides=8)
            mb.tube([(0.235, s * 0.07, -0.13), (0.135, -s * 0.155, z)], 0.0033, m["steel"], sides=4)
        mb.tube([(0.135, -0.2, z), (0.135, 0.2, z)], 0.0095, m["black"], sides=8)
        mb.finish(parent=p)
        for s in (-1, 1):
            y = s * 0.195
            ring(r - 0.02, 0.0225, (0.135, y, z), m["rubber"], rot=(math.pi / 2, 0, 0), parent=p, segments=26)
            cylinder(r - 0.022, 0.026, (0.135, y, z), m["linen"], verts=24, rot=(math.pi / 2, 0, 0), parent=p)
            cylinder(0.022, 0.05, (0.135, y, z), m["team"], verts=12, rot=(math.pi / 2, 0, 0), parent=p)


class Jet(_Plane):
    WHEELS = 0.33
    SPAN = 0.75

    def __init__(self, turning=True, whole=True):
        super().__init__("jet")
        self.hot, self.whole = turning, whole
        self._body()
        self._wings()
        self._tail()
        self._canopy()
        if not turning:
            self._wheels()

    # (x, radius): the nose first.
    STATIONS = [
        (0.745, 0.079),
        (0.7, 0.092),
        (0.6, 0.11),
        (0.44, 0.128),
        (0.2, 0.138),
        (-0.05, 0.136),
        (-0.24, 0.126),
        (-0.34, 0.117),
        (-0.42, 0.108),
        (-0.55, 0.09),
        (-0.64, 0.077),
    ]

    def _radius(self, x):
        for (x0, r0), (x1, r1) in zip(self.STATIONS, self.STATIONS[1:]):
            if x0 >= x >= x1:
                return r0 + (r1 - r0) * (x0 - x) / (x0 - x1)
        return self.STATIONS[-1][1]

    def _hoop(self, mb, x0, x1, mat, grow=0.0035):
        xs = [x0, *(x for x, _ in self.STATIONS if x1 < x < x0), x1]
        mb.loft([_oval(x, self._radius(x) + grow, self._radius(x) + grow, segs=28) for x in xs], mat, smooth=True)

    def _body(self):
        m, p = self.m, self.plane
        mb = MeshBuilder("body")
        mb.loft([_oval(x, r, r, segs=28) for x, r in self.STATIONS], m["metal"], smooth=True, cap=False)
        # The open nose: a team-painted lip, and the dark behind it.
        lip = [(0.68, 0.0985), (0.745, 0.083), (0.758, 0.073), (0.748, 0.062)]
        mb.loft([_oval(x, r, r, segs=28) for x, r in lip], m["team"], smooth=True, cap=False)
        mb.loft([_oval(x, r, r, segs=28) for x, r in ((0.748, 0.062), (0.6, 0.058), (0.59, 0.004))], m["bore"], smooth=True, cap=False)
        # A band round the body behind the wings, edged in white.
        self._hoop(mb, -0.24, -0.36, m["team"], 0.004)
        for x in (-0.225, -0.36):
            self._hoop(mb, x, x - 0.017, m["white"], 0.0045)
        # Seams between its panels.
        for x in (0.56, 0.3, 0.02, -0.17, -0.47):
            self._hoop(mb, x, x - 0.0065, m["panel"], 0.0015)
        for a in (0.35, 2.79):
            mb.tube([(x, (r + 0.001) * math.cos(a), (r + 0.001) * math.sin(a)) for x, r in self.STATIONS[2:9]], 0.0028, m["panel"], sides=4)
        # Gun ports either side of the nose, streaked with smoke.
        for s in (-1, 1):
            for z in (-0.035, -0.008):
                y = s * math.sqrt(self._radius(0.62) ** 2 - z * z)
                mb.tube([(0.66, y * 0.93, z), (0.55, y * 1.03, z)], 0.0095, m["black"], sides=8)
        # The jet pipe.
        mb.loft([_oval(x, r, r, segs=24) for x, r in ((-0.6, 0.0875), (-0.66, 0.08), (-0.685, 0.074), (-0.68, 0.062), (-0.6, 0.056), (-0.595, 0.004))], m["burnt"], smooth=True, cap=False)
        # An aerial under the canopy's tail.
        mb.tube([(0.02, 0, 0.13), (-0.03, 0, 0.205)], 0.0045, m["black"], sides=5)
        mb.finish(parent=p)
        if self.hot:
            _veil(sphere(0.052, (-0.655, 0, 0), m["ember"], scale=(0.8, 1.0, 1.0), subdiv=3, parent=p))
            _veil(sphere(0.05, (-0.72, 0, 0), m["heat"], scale=(2.1, 0.86, 0.86), subdiv=3, parent=p))

    def _wings(self):
        m, p = self.m, self.plane
        mb = MeshBuilder("wings")
        for s in (-1, 1):
            wing = _Wing((0.08, 0.31, 0.54, -0.03, 0.026), (self.SPAN, -0.25, 0.21, 0.0, 0.01), s, round_=0.06)
            a, b = 0.42, 0.66
            wing.skin(mb, 0.08, a, m["metal"], camber=0.015)
            wing.skin(mb, a, b, m["team"], camber=0.015)
            wing.skin(mb, b, self.SPAN, m["metal"], camber=0.015)
            for y, mat, wide in ((0.2, "panel", 0.006), (0.31, "panel", 0.006), (a, "white", 0.016), (b, "white", 0.016)):
                wing.chord_strip(mb, y, m[mat], width=wide, camber=0.015, high=0.003)
            wing.span_strip(mb, 0.24, 0.13, a - 0.01, m["panel"], width=0.006, camber=0.015)
            # Flap and aileron.
            wing.span_strip(mb, 0.77, 0.15, self.SPAN - 0.05, m["black"], width=0.008, camber=0.015)
            wing.disc(mb, 0.54, 0.44, 0.085, m["white"], lift=0.005, camber=0.015)
            wing.disc(mb, 0.54, 0.44, 0.042, m["team"], lift=0.0075, camber=0.015)
            # Two bombs under each, on pylons.
            for y in (0.27, 0.4) if self.whole else ():
                lead, chord, z, _ = wing.at(y)
                x = lead - chord * 0.36
                mb.box((x, s * y, z - 0.034), (0.12, 0.012, 0.05), m["panel"])
                _bomb(mb, m, (x + 0.05, s * y, z - 0.085), 0.27, 0.037)
        mb.finish(parent=p)

    def _tail(self):
        m, p = self.m, self.plane
        mb = MeshBuilder("tail")
        for s in (-1, 1):
            plane = _Wing((0.03, -0.44, 0.21, 0.085, 0.011), (0.32, -0.63, 0.11, 0.095, 0.006), s, round_=0.04)
            plane.skin(mb, 0.03, 0.2, m["metal"], camber=0.0)
            plane.skin(mb, 0.2, 0.32, m["team"], camber=0.0)
            plane.span_strip(mb, 0.66, 0.05, 0.3, m["black"], width=0.007, camber=0.0)
        # A swept fin, team-painted above a white stripe.
        fin = lambda z: (-0.27 - 0.92 * (z - 0.1), -0.62 - 0.34 * (z - 0.1))  # noqa: E731
        for z0, z1, mat, thick in ((0.1, 0.19, "metal", 0.012), (0.19, 0.212, "white", 0.0125), (0.212, 0.4, "team", 0.012)):
            (a0, b0), (a1, b1) = fin(z0), fin(z1)
            mid = (a0 + b0 + a1 + b1) / 4
            rings = []
            for x, k in ((0, 0.16), (0.18, 1.0), (0.6, 0.9), (1, 0.16)):
                lo, hi = a0 + (b0 - a0) * x, a1 + (b1 - a1) * x
                rings.append([(lo, -thick * k, z0), (lo, thick * k, z0), (hi, thick * k, z1), (hi, -thick * k, z1)])
            mb.loft(rings, m[mat])
            del mid
        a, b = fin(0.115), fin(0.385)
        mb.tube([(a[1] + 0.085, 0.0, 0.115), (b[1] + 0.055, 0.0, 0.385)], 0.0135, m["black"], sides=4)
        mb.finish(parent=p)

    def _canopy(self):
        m, p = self.m, self.plane
        mb = MeshBuilder("canopy")
        # From the windscreen back: (x, half width, height over the body).
        shape = [(0.5, 0.03, 0.004), (0.465, 0.05, 0.03), (0.41, 0.064, 0.062), (0.34, 0.069, 0.076), (0.26, 0.066, 0.07), (0.17, 0.052, 0.048), (0.07, 0.026, 0.014)]
        rings = []
        for x, w, h in shape:
            base = self._radius(x) - 0.022
            rings.append([(x, w * math.cos(a), base + (h + 0.022) * math.sin(a)) for a in (math.pi * k / 10 for k in range(11))])
        mb.loft(rings, m["glass"], smooth=True)
        # Its frames.
        for k in (2, 4):
            x, w, h = shape[k]
            base = self._radius(x) - 0.022
            mb.tube([(x, (w + 0.002) * math.cos(a), base + (h + 0.024) * math.sin(a)) for a in (math.pi * j / 10 for j in range(11))], 0.0055, m["panel"], sides=5)
        for s in (-1, 1):
            mb.tube([(x, s * (w + 0.001), self._radius(x) - 0.012) for x, w, _ in shape], 0.006, m["panel"], sides=5)
        mb.finish(parent=p)
        # A glint along the top, as every pane in the game has.
        glint = sphere(0.02, (0.375, 0.022, self._radius(0.375) + 0.062), m["white"], scale=(1.5, 0.35, 0.3), parent=p)
        del glint

    def _wheels(self):
        """Down on its wheels, and nothing burning."""
        m, p = self.m, self.plane
        z = -self.WHEELS + 0.055
        for x, y in ((0.5, 0.0), (-0.06, 0.24), (-0.06, -0.24)):
            top = -0.09 if y == 0 else -0.03
            mb = MeshBuilder("leg")
            mb.tube([(x, y, top), (x, y, z)], 0.0115, m["steel"], sides=8)
            mb.finish(parent=p)
            ring(0.036, 0.0195, (x, y, z), m["rubber"], rot=(math.pi / 2, 0, 0), parent=p, segments=20)
            cylinder(0.034, 0.024, (x, y, z), m["white"], verts=16, rot=(math.pi / 2, 0, 0), parent=p)


def parked(kind, x, y, rot, z=0.0):
    """One standing at (x, y) with its engine off, its nose `rot` from +X.
    The biplane sits back on its tail skid."""
    rig = kind(turning=False)
    rig.root.location = (x, y, z + rig.WHEELS)
    rig.root.rotation_euler = (0, 0, rot)
    if kind is Biplane:
        # About its axle, until the skid is on the ground.
        axle = Vector((0.135, 0, -rig.WHEELS + 0.09))
        up = math.radians(-13.0)
        rig.plane.rotation_euler = (0, up, 0)
        rig.plane.location = axle - Matrix.Rotation(up, 3, "Y") @ axle
    return rig


# Down --------------------------------------------------------------------------


def _parts(rig):
    return [o for o in rig.root.children_recursive if o.type == "MESH"]


def _piece(rig, cuts, place, root, soot):
    """What lies inside `cuts` (a point, and the way out of there, each) of a
    plane, darkened, put down at `place` and cut off at the ground."""
    bpy.context.view_layer.update()
    inward = rig.plane.matrix_world.inverted()
    under = place.inverted()
    ground = (under @ Vector((0, 0, 0)), under.to_3x3() @ Vector((0, 0, -1)))
    for obj in _parts(rig):
        if obj.get("veil"):
            continue
        bm = bmesh.new()
        bm.from_mesh(obj.data)
        bm.transform(inward @ obj.matrix_world)
        torn = len(obj.data.materials)
        for at, out in (*cuts, ground):
            cut = bmesh.ops.bisect_plane(bm, geom=[*bm.verts, *bm.edges, *bm.faces], plane_co=at, plane_no=out, clear_outer=True)
            rim = [e for e in cut["geom_cut"] if isinstance(e, bmesh.types.BMEdge)]
            for face in bmesh.ops.holes_fill(bm, edges=rim)["faces"]:
                face.material_index, face.smooth = torn, False
        if bm.faces:
            mesh = bpy.data.meshes.new("piece")
            bm.to_mesh(mesh)
            for mat in obj.data.materials:
                mesh.materials.append(tint(mat, soot))
            mesh.materials.append(rig.m["bore"])
            left = bpy.data.objects.new("piece", mesh)
            bpy.context.scene.collection.objects.link(left)
            left.parent = root
            left.matrix_basis = place
        bm.free()


def _laid(x, y, z, turn=0.0, nose=0.0, roll=0.0):
    """Moved there, turned to the left, nose down and rolled to the right, in
    degrees."""
    turn, nose, roll = (math.radians(v) for v in (turn, nose, roll))
    return Matrix.Translation((x, y, z)) @ Matrix.Rotation(turn, 4, "Z") @ Matrix.Rotation(nose, 4, "Y") @ Matrix.Rotation(roll, 4, "X")


def wreck(kind):
    """What is left of one where it came down: its body with the nose in the
    ground, a wing torn off either side and the tail broken away, on scorched
    earth."""
    root = empty("wreck")
    rig = kind(turning=False, whole=False)
    left, right, fore, aft = (0, 1, 0), (0, -1, 0), (1, 0, 0), (-1, 0, 0)
    if kind is Biplane:
        side, back = 0.27, -0.33
        pieces = (
            ([((0, side, 0), left), ((0, -side, 0), right), ((back, 0, 0), aft)], _laid(0.06, 0.0, 0.2, 0, 25, 13), 0.26),
            ([((0, side, 0), right)], _laid(-0.12, 0.13, 0.12, 24, -4, -9), 0.46),
            ([((0, -side, 0), left)], _laid(0.1, -0.24, 0.27, -12, 6, 58), 0.3),
            ([((back, 0, 0), fore)], _laid(-0.19, -0.05, 0.14, 26, -20, 34), 0.42),
        )
    else:
        side, back = 0.3, -0.06
        pieces = (
            ([((0, side, 0), left), ((0, -side, 0), right), ((back, 0, 0), aft)], _laid(0.13, 0.02, 0.1, 6, 9, -17), 0.34),
            ([((0, side, 0), left), ((0, -side, 0), right), ((back, 0, 0), fore)], _laid(-0.16, -0.06, 0.13, -31, -7, 24), 0.22),
            ([((0, side, 0), right)], _laid(0.05, 0.2, 0.045, 22, 0, -3), 0.44),
            ([((0, -side, 0), left)], _laid(-0.02, -0.06, 0.32, -16, 0, 62), 0.3),
        )
    for cuts, place, soot in pieces:
        _piece(rig, cuts, place, root, soot)
    for obj in [*rig.root.children_recursive, rig.root]:
        bpy.data.objects.remove(obj, do_unlink=True)

    # Scorched earth, wider the way it slid, and splinters round it.
    char = paint("air_scorched_earth", (0.045, 0.038, 0.032), (0.02, 0.018, 0.016), scale=7)
    for x, half_x, half_y, name in ((-0.06, 0.96, 0.7, "scorch"), (0.08, 0.66, 0.5, "burn")):
        pad = kit.fading_pad(half_x, half_y, char, fade=half_y * 0.72, opacity=0.85, round_=True, z=0.004, name=name)
        pad.location.x = x
        pad.parent = root
    rng = random.Random(3 if kind is Biplane else 5)
    m = materials()
    bits = MeshBuilder("splinters")
    of = ("spruce", "linen", "black", "varnish") if kind is Biplane else ("metal", "panel", "black", "burnt")
    for _ in range(22):
        a, r = rng.uniform(0, TAU), rng.uniform(0.3, 0.88)
        size = (rng.uniform(0.03, 0.11), rng.uniform(0.012, 0.035), 0.01)
        at = (0.05 + r * math.cos(a), 0.74 * r * math.sin(a), 0.014)
        bits.box(at, size, tint(m[rng.choice(of)], rng.uniform(0.35, 0.8)), rot=(rng.uniform(-0.3, 0.3), rng.uniform(-0.3, 0.3), rng.uniform(0, TAU)))
    bits.finish(parent=root)
    return root


# Sheets ------------------------------------------------------------------------


class _Sheet:
    """A plane parked, in the air and lying where it came down, one of them
    shown at a time."""

    KIND = None
    CLIPS = {"idle": 2, "fly": STEPS, "left": STEPS * len(BANKS), "right": STEPS * len(BANKS), "spin": 2, "wreck": 1}
    # Those that stand on the ground and cast a shadow there.
    GROUNDED_CLIPS = ("idle", "wreck")

    def __init__(self):
        self.root = empty("squadron")
        self.up = self.KIND()
        self.still = parked(self.KIND, 0.0, 0.0, 0.0)
        down = wreck(self.KIND)
        self.on_ground = {"idle": self.still.root, "wreck": down}
        for root in (self.up.root, self.still.root, down):
            root.parent = self.root

    def face(self, direction):
        self.root.rotation_euler = (0, 0, direction * math.pi / 4)

    def pose(self, anim, t):
        shown = self.on_ground.get(anim, self.up.root)
        for root in (self.up.root, *self.on_ground.values()):
            for obj in root.children_recursive:
                obj.hide_render = root is not shown
        frame = round(t * self.CLIPS[anim])
        if anim == "idle":
            self.still.root.rotation_euler.z = TAU / 16 * frame
        elif shown is self.up.root:
            self.up.pose(anim, frame)

    @classmethod
    def portrait(cls):
        """One turning over the camera, for the card."""
        rig = cls.KIND()
        rig.root.rotation_euler = (0, 0, math.radians(cls.PORTRAIT[0]))
        rig.lay(0.0, *(math.radians(v) for v in cls.PORTRAIT[1:]))

    @classmethod
    def planform(cls, path, px=320):
        """The plane from straight above, nose to the right."""
        scene = kit.reset_scene()
        cls.KIND()
        cam = scene.camera
        cam.data.type, cam.data.ortho_scale = "ORTHO", PLANFORM
        cam.location, cam.rotation_euler = (0, 0, 30), (0, 0, 0)
        scene.render.resolution_x = scene.render.resolution_y = px
        for obj in scene.objects:
            if obj.get("veil"):
                obj.hide_render = True
        kit.render_to(path)


class BiplaneSheet(_Sheet):
    KIND = Biplane
    PORTRAIT = (212, 20, -10)


class JetSheet(_Sheet):
    KIND = Jet
    PORTRAIT = (181, -29, -17)
