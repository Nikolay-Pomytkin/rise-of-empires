"""The Information Age's wonders: Large Hadron Collider and Cosmodrome.

Built like the wonders in `wonders.py`: at the origin on Z = 0, 6 x 6 tiles
(`HALF` = 3), fronts toward -X and -Y, one look for every culture, with team
colour somewhere on each.
"""

import math
import random

from kit import MeshBuilder, Wall, box, cylinder, paint, ring, solid_emission, sphere, tint
from models import _flag, _wall_banner, dirt_patch
from wonders import HALF, _mats

TAU = math.tau


def _info_mats():
    """The wonders' palette plus this age's metals, glass and concrete.
    Names start `info_`: `kit.paint` keeps one material per name."""
    m = _mats()
    m.update(
        {
            "white": paint("info_white", (0.93, 0.93, 0.91), (0.8, 0.8, 0.79), scale=4, roughness=0.45),
            "concrete": paint("info_concrete", (0.7, 0.69, 0.65), (0.55, 0.54, 0.51), scale=7),
            "dark_concrete": paint("info_dark_concrete", (0.5, 0.5, 0.48), (0.38, 0.38, 0.37), scale=7),
            "pit": paint("info_pit", (0.16, 0.16, 0.17), (0.09, 0.09, 0.1), scale=6),
            "magnet": paint("info_magnet", (0.14, 0.38, 0.82), (0.08, 0.24, 0.6), scale=4, roughness=0.35, metallic=0.25),
            "steel": paint("info_steel", (0.72, 0.74, 0.77), (0.52, 0.54, 0.57), scale=4, roughness=0.35, metallic=0.6),
            "dark_steel": paint("info_dark_steel", (0.32, 0.34, 0.37), (0.2, 0.21, 0.23), roughness=0.45, metallic=0.5),
            "glass": paint("info_glass", (0.34, 0.5, 0.62), (0.2, 0.3, 0.4), scale=3, roughness=0.12, metallic=0.3),
            "red": paint("info_red", (0.78, 0.2, 0.16), (0.56, 0.12, 0.1), scale=4, roughness=0.4),
            "yellow": paint("info_yellow", (0.98, 0.78, 0.18), (0.82, 0.6, 0.1), scale=4, roughness=0.4),
            "orange": paint("info_orange", (0.86, 0.44, 0.16), (0.64, 0.3, 0.1), scale=5, roughness=0.5, metallic=0.2),
            "black": paint("info_black", (0.12, 0.12, 0.13), (0.06, 0.06, 0.07), scale=4, roughness=0.4),
            "lawn": paint("info_lawn", (0.42, 0.6, 0.28), (0.3, 0.46, 0.2), scale=6),
            "berm": paint("info_berm", (0.5, 0.68, 0.32), (0.36, 0.52, 0.22), scale=8),
            "steppe": paint("info_steppe", (0.76, 0.68, 0.46), (0.6, 0.52, 0.34), scale=7),
            "scorch": paint("info_scorch", (0.3, 0.27, 0.24), (0.18, 0.16, 0.15), scale=5),
            "beam": solid_emission("info_beam", (0.55, 0.85, 1.0)),
        }
    )
    return m


def _axis_rot(theta):
    """Euler angles that lay a cylinder's (or torus's) axis horizontal,
    pointing along the heading `theta` in the XY plane."""
    return (math.pi / 2, 0.0, theta - math.pi / 2)


# Large Hadron Collider ----------------------------------------------------------


def _ring_point(c, r, a, z=0.0):
    return (c[0] + r * math.cos(a), c[1] + r * math.sin(a), z)


def _berm(m, c, r, a0, a1, steps):
    """A grassy mound over the buried ring from angle a0 to a1, with a pale
    service road along its crest."""
    profile = ((-0.36, 0.0), (-0.26, 0.17), (-0.1, 0.25), (0.1, 0.25), (0.26, 0.17), (0.36, 0.0))
    mb = MeshBuilder("berm")
    rings = []
    for k in range(steps + 1):
        a = a0 + (a1 - a0) * k / steps
        rings.append([_ring_point(c, r + d, a, z) for d, z in profile])
    mb.loft(rings, m["berm"], smooth=True)
    road = []
    for k in range(steps + 1):
        a = a0 + (a1 - a0) * k / steps
        road.append([_ring_point(c, r + d, a, z) for d, z in ((-0.09, 0.247), (0.09, 0.247), (0.09, 0.262), (-0.09, 0.262))])
    mb.loft(road, m["concrete"])
    mb.finish()


def _trench(m, c, r, a0, a1, steps):
    """The ring opened up: a concrete trench from a0 to a1 with the blue
    magnet line lying in it, banded by steel joints, a beam glowing in it."""
    mb = MeshBuilder("trench")
    floor, inner, outer, pipe, glow = [], [], [], [], []
    for k in range(steps + 1):
        a = a0 + (a1 - a0) * k / steps
        floor.append([_ring_point(c, r + d, a, z) for d, z in ((-0.3, 0.0), (0.3, 0.0), (0.3, 0.03), (-0.3, 0.03))])
        inner.append([_ring_point(c, r + d, a, z) for d, z in ((-0.36, 0.0), (-0.28, 0.0), (-0.28, 0.3), (-0.36, 0.3))])
        outer.append([_ring_point(c, r + d, a, z) for d, z in ((0.28, 0.0), (0.36, 0.0), (0.36, 0.22), (0.28, 0.22))])
        pipe.append(_ring_point(c, r, a, 0.17))
    mb.loft(floor, m["dark_concrete"])
    mb.loft(inner, m["concrete"])
    mb.loft(outer, m["concrete"])
    mb.tube(pipe, 0.13, m["magnet"], sides=14)
    mb.finish()
    # Steel joints between the magnets, on cradles.
    n = int(abs(a1 - a0) * r / 0.42)
    for k in range(1, n):
        a = a0 + (a1 - a0) * k / n
        x, y, _ = _ring_point(c, r, a)
        heading = a + math.pi / 2
        cylinder(0.15, 0.07, (x, y, 0.17), m["steel"], verts=16, rot=_axis_rot(heading))
        box((0.06, 0.24, 0.06), (x, y, 0.06), m["dark_steel"], rot=(0, 0, a), bevel=False)
    # A yellow stripe along the top of each magnet: where they're joined.
    for k in range(n):
        a = a0 + (a1 - a0) * (k + 0.5) / n
        x, y, _ = _ring_point(c, r, a)
        box((0.03, 0.2, 0.012), (x, y, 0.3), m["yellow"], rot=(0, 0, a), bevel=False)


def _portal(m, c, r, a):
    """A concrete tunnel mouth where the ring goes under its mound."""
    x, y, _ = _ring_point(c, r, a)
    box((0.12, 0.82, 0.38), (x, y, 0.19), m["concrete"], rot=(0, 0, a))
    cylinder(0.15, 0.13, (x, y, 0.17), m["pit"], verts=16, rot=_axis_rot(a + math.pi / 2))
    box((0.16, 0.86, 0.05), (x, y, 0.4), m["dark_concrete"], rot=(0, 0, a))


def _detector(m, x, y, z, s=1.0):
    """The giant round detector, its face toward -Y: an eight-sided red
    yoke round rings of silver, gold and blue modules, with radial struts
    and the beam pipe through its heart."""
    face = _axis_rot(-math.pi / 2)  # axis along Y
    octa = (math.pi / 2, math.pi / 8, 0.0)
    cylinder(0.82 * s, 0.9, (x, y + 0.4, z), m["red"], verts=8, rot=octa, smooth=False)
    cylinder(0.84 * s, 0.07, (x, y - 0.05, z), tint(m["red"], 0.8), verts=8, rot=octa, smooth=False)
    cylinder(0.66 * s, 0.1, (x, y - 0.08, z), m["steel"], verts=24, rot=face)
    cylinder(0.52 * s, 0.14, (x, y - 0.12, z), m["gold"], verts=24, rot=face)
    cylinder(0.38 * s, 0.18, (x, y - 0.15, z), m["magnet"], verts=24, rot=face)
    cylinder(0.22 * s, 0.22, (x, y - 0.18, z), m["steel"], verts=20, rot=face)
    cylinder(0.1 * s, 0.26, (x, y - 0.2, z), m["dark_steel"], verts=16, rot=face)
    # Radial struts across the rings, and modules between them.
    for k in range(8):
        a = TAU * k / 8 + math.pi / 8
        rr = 0.6 * s
        box((0.05, 0.05, 0.62 * s), (x + rr * 0.55 * math.cos(a), y - 0.16, z + rr * 0.55 * math.sin(a)), m["dark_steel"], rot=(0, a - math.pi / 2, 0), bevel=False)
        box((0.05, 0.05, 0.2 * s), (x + 0.74 * s * math.cos(a), y - 0.1, z + 0.74 * s * math.sin(a)), m["yellow"], rot=(0, a - math.pi / 2, 0), bevel=False)
    for k in range(16):
        a = TAU * (k + 0.5) / 16
        box((0.07, 0.04, 0.07), (x + 0.45 * s * math.cos(a), y - 0.2, z + 0.45 * s * math.sin(a)), m["red"], bevel=False)
    # Feet.
    for dx in (-0.5, 0.5):
        box((0.22, 0.9, 0.2), (x + dx * s, y + 0.4, 0.1), m["yellow"])


def _hall(m, x0, x1, y0, y1, h, c, r):
    """The detector hall: three walls of blue-grey cladding under a roof
    that stops short of the open front (-Y), a yellow crane under it, the
    detector inside and the beam line running in through the front."""
    w, d = x1 - x0, y1 - y0
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    t = 0.08
    clad = paint("info_cladding", (0.78, 0.8, 0.8), (0.62, 0.64, 0.65), scale=5, roughness=0.5)
    cut = 0.95  # the front of the left wall is cut away
    box((t, d - cut, h), (x0 + t / 2, (y0 + cut + y1) / 2, h / 2), clad)
    box((t, d, h), (x1 - t / 2, cy, h / 2), clad)
    box((w, t, h), (cx, y1 - t / 2, h / 2), clad)
    box((w, d, 0.05), (cx, cy, 0.025), m["dark_concrete"], bevel=False)
    # Ribs on the left wall, a glass band and the team stripe along the top.
    left = Wall("-x", x0)
    ly0 = y0 + cut
    for k in range(5):
        v = ly0 + 0.05 + (y1 - ly0 - 0.1) * k / 4
        left.box(v, h / 2, 0.05, h, 0.04, tint(clad, 0.85))
    lc = (ly0 + y1) / 2
    left.box(lc, h * 0.3, y1 - ly0 - 0.2, 0.16, 0.02, m["glass"], out=0.01, bevel=False)
    _wall_banner(m, left, lc, h - 0.22, w=0.34, h=0.7, out=0.03)
    # The open corner: a steel post and lintels along both open sides, with
    # the team stripe on them.
    box((0.12, 0.12, h), (x0 + 0.06, y0 + 0.06, h / 2), m["dark_steel"])
    box((0.14, 0.16, h), (x1 - 0.07, y0 + 0.08, h / 2), m["dark_steel"])
    box((w + 0.04, 0.16, 0.2), (cx, y0 + 0.08, h - 0.1), m["dark_steel"])
    box((0.16, cut + 0.04, 0.2), (x0 + 0.08, y0 + cut / 2, h - 0.1), m["dark_steel"])
    box((w - 0.1, 0.03, 0.1), (cx, y0, h - 0.1), m["team"], bevel=False)
    box((0.03, d - 0.1, 0.1), (x0 - 0.005, cy, h - 0.1), m["team"], bevel=False)
    # The roof: back two thirds, with a skylight and plant on it.
    rd = d * 0.5
    box((w + 0.12, rd, 0.1), (cx, y1 - rd / 2 + 0.03, h + 0.05), m["dark_concrete"])
    box((w * 0.5, rd * 0.5, 0.06), (cx, y1 - rd / 2, h + 0.12), m["glass"], bevel=False)
    box((0.3, 0.25, 0.18), (x1 - 0.3, y1 - 0.3, h + 0.19), m["steel"])
    # Open trusses over the front third.
    for k in range(3):
        ty = y0 + 0.15 + (d - rd) * k / 2.5
        box((w, 0.05, 0.08), (cx, ty, h + 0.02), m["dark_steel"], bevel=False)
    # The crane rails and bridge.
    for px in (x0 + 0.12, x1 - 0.12):
        box((0.06, d - 0.2, 0.06), (px, cy, h - 0.3), m["dark_steel"], bevel=False)
    box((w - 0.2, 0.12, 0.1), (cx, y0 + d * 0.42, h - 0.24), m["yellow"])
    box((0.16, 0.16, 0.12), (cx + 0.1, y0 + d * 0.42, h - 0.36), m["yellow"])
    cylinder(0.01, 0.4, (cx + 0.1, y0 + d * 0.42, h - 0.62), m["dark_steel"], verts=6)
    # The detector, filling the hall.
    _detector(m, cx, y0 + 0.42, 0.84, s=0.85)


def _cryo_tank(m, x, y, r, h):
    """A tall white cryogenic tank on a concrete foot with a domed top."""
    cylinder(r + 0.05, 0.12, (x, y, 0.06), m["concrete"], verts=20)
    cylinder(r, h, (x, y, 0.12 + h / 2), m["white"], verts=24)
    sphere(r, (x, y, 0.12 + h), m["white"], scale=(1, 1, 0.45), subdiv=3)
    for z in (0.35, h - 0.1):
        ring(r + 0.005, 0.018, (x, y, 0.12 + z), m["steel"], segments=24)
    cylinder(0.025, h, (x - r * 0.75, y - r * 0.75, 0.12 + h / 2), m["steel"], verts=8)


def _lab(m, x0, x1, y0, y1, h, seed=0):
    """A low lab block of glass and white panels under a flat roof."""
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    box((x1 - x0, y1 - y0, h), (cx, cy, h / 2), m["white"])
    for wall, a, b in ((Wall("-y", y0), x0, x1), (Wall("-x", x0), y0, y1)):
        n = max(2, int((b - a) / 0.22))
        wall.box((a + b) / 2, h * 0.5, b - a - 0.12, h * 0.55, 0.02, m["glass"], out=0.005, bevel=False)
        for k in range(n + 1):
            wall.box(a + 0.06 + (b - a - 0.12) * k / n, h * 0.5, 0.02, h * 0.55, 0.03, m["steel"], bevel=False)
        wall.box((a + b) / 2, h - 0.05, b - a, 0.06, 0.02, m["team"], out=0.012, bevel=False)
    box((x1 - x0 + 0.06, y1 - y0 + 0.06, 0.05), (cx, cy, h + 0.025), m["dark_concrete"])
    rng = random.Random(seed)
    box((0.22, 0.18, 0.12), (cx + rng.uniform(-0.1, 0.1), cy + 0.05, h + 0.11), m["steel"])


def _glass_dome(m, x, y, r):
    """A round pavilion: a glass dome under steel ribs on a white drum."""
    cylinder(r + 0.08, 0.08, (x, y, 0.04), m["concrete"], verts=28)
    cylinder(r, 0.22, (x, y, 0.19), m["white"], verts=28)
    sphere(r, (x, y, 0.3), m["glass"], scale=(1, 1, 0.85), subdiv=3)
    for k in range(10):
        a = TAU * k / 10
        pts = [(x + r * 1.01 * math.cos(t) * math.cos(a), y + r * 1.01 * math.cos(t) * math.sin(a), 0.3 + r * 0.86 * math.sin(t)) for t in [i * math.pi / 2 / 8 for i in range(9)]]
        rib = MeshBuilder("dome_rib")
        rib.tube(pts, 0.014, m["steel"], sides=6)
        rib.finish()
    for z in (0.3 + r * 0.45, 0.3 + r * 0.75):
        rr = r * math.sqrt(max(0.0, 1 - ((z - 0.3) / (r * 0.85)) ** 2)) * 1.01
        ring(rr, 0.012, (x, y, z), m["steel"], segments=28)


def _tree(m, x, y, s=1.0, seed=0):
    """A rounded broadleaf tree."""
    rng = random.Random(seed)
    cylinder(0.04 * s, 0.3 * s, (x, y, 0.15 * s), m["bark"], verts=8)
    for _ in range(3):
        sphere(0.17 * s * rng.uniform(0.85, 1.1), (x + rng.uniform(-0.07, 0.07) * s, y + rng.uniform(-0.07, 0.07) * s, 0.42 * s + rng.uniform(0, 0.12) * s), m["leaf"], subdiv=2)


def hadron_collider():
    """A particle collider: the ring as a grassy mound with a service road on
    top, opened along the front into a trench where the blue magnet line
    lies; it runs into a detector hall open at the front, showing the huge
    round detector inside. Cryogenic tanks, glass labs and a glass dome
    pavilion round it, flying the owner's flags."""
    m = _info_mats()
    dirt_patch(HALF, HALF, seed=101, mat=m["lawn"])
    c, r = (0.35, 0.3), 2.2
    # The hall straddles the ring on the left, its open front to -Y.
    hx0, hx1, hy0, hy1, hh = c[0] - r - 0.85, c[0] - r + 0.85, c[1] - 0.75, c[1] + 1.15, 1.75
    # The trench runs from the hall's open front round the front of the ring.
    a_start = math.pi + math.asin((c[1] - hy0) / r)
    a_end = math.radians(318)
    a_back = math.pi - math.asin((hy1 - c[1]) / r)
    _trench(m, c, r, a_start, a_end, 40)
    _portal(m, c, r, a_end)
    _berm(m, c, r, a_end, a_back + TAU, 70)
    # The beam line inside the hall, from the trench to the detector.
    mb = MeshBuilder("hall_pipe")
    hx = c[0] - r
    mb.tube([(hx, hy0 - 0.05, 0.17), (hx, hy0 + 0.25, 0.17)], 0.13, m["magnet"], sides=14)
    mb.finish()
    _hall(m, hx0, hx1, hy0, hy1, hh, c, r)
    # Inside the ring: labs, cryogenic tanks and a compressor house.
    _lab(m, -0.55, 0.85, -1.15, -0.45, 0.45, seed=3)
    for k, (x, y, rr, h) in enumerate(((1.15, 1.15, 0.28, 1.25), (0.55, 1.6, 0.24, 1.05), (1.6, 0.5, 0.22, 0.95))):
        _cryo_tank(m, x, y, rr, h)
    # Pipes from the tanks toward the ring.
    pipes = MeshBuilder("cryo_pipes")
    pipes.tube([(1.15, 1.15, 0.5), (1.15, 1.15, 0.62), (1.95, 1.95, 0.62), (1.95, 1.95, 0.2)], 0.03, m["steel"], sides=6)
    pipes.tube([(0.55, 1.6, 0.4), (0.0, 1.6, 0.4), (-0.6, 1.2, 0.4)], 0.03, m["steel"], sides=6)
    pipes.finish()
    # A compressor house with fans by the tanks.
    box((0.7, 0.5, 0.4), (1.45, -0.25, 0.2), m["concrete"])
    for k in range(2):
        cylinder(0.12, 0.03, (1.3 + 0.3 * k, -0.25, 0.415), m["dark_steel"], verts=16)
        cylinder(0.1, 0.035, (1.3 + 0.3 * k, -0.25, 0.42), m["black"], verts=16)
    _lab(m, -0.5, 0.25, 0.25, 1.0, 0.55, seed=4)
    _tree(m, 0.0, -0.1, s=1.0, seed=1)
    _tree(m, 0.55, 0.0, s=0.85, seed=2)
    # Outside the ring: the glass dome pavilion at the front corner, flags.
    _glass_dome(m, -2.05, -2.05, 0.5)
    _flag(m, -2.65, -1.25, 0.0, pole=1.0)
    _flag(m, -1.25, -2.65, 0.0, pole=1.0)
    _lab(m, 1.75, 2.75, -2.75, -2.05, 0.4, seed=5)
    _tree(m, -2.6, 2.6, s=1.1, seed=6)
    _tree(m, 2.55, 2.5, s=1.0, seed=7)
    _tree(m, 2.65, -1.6, s=0.8, seed=8)


# Cosmodrome ---------------------------------------------------------------------


def _rocket(m, x, y, z0):
    """A tall white rocket: a core stage with four strap-on boosters that
    taper in to it, an upper stage, and a pointed fairing, banded in team
    colour. Returns the height of its tip."""
    core_r = 0.3
    core_top = z0 + 4.1
    # Engines under the core and boosters.
    cylinder(0.18, 0.25, (x, y, z0 - 0.06), m["dark_steel"], verts=14, radius_top=0.1)
    cylinder(core_r, 4.1, (x, y, z0 + 2.05), m["white"], verts=28)
    # The boosters: cylinders with long cones leaning into the core.
    for k in range(4):
        a = TAU * k / 4 + math.pi / 4
        bx, by = x + 0.44 * math.cos(a), y + 0.44 * math.sin(a)
        bh = 2.4
        cylinder(0.19, bh, (bx, by, z0 + bh / 2), m["white"], verts=20)
        cylinder(0.24, 0.32, (bx, by, z0 + 0.16), m["white"], verts=20, radius_top=0.19)
        tip = (x + 0.3 * math.cos(a), y + 0.3 * math.sin(a))
        cone = MeshBuilder("booster_nose")
        n = 16
        base_c = (bx, by, z0 + bh)
        rings = []
        for t in (0.0, 0.5, 1.0):
            cxx = base_c[0] + (tip[0] - base_c[0]) * t
            cyy = base_c[1] + (tip[1] - base_c[1]) * t
            rr = 0.19 * (1 - t) + 0.05 * t
            zz = z0 + bh + 1.25 * t
            rings.append([(cxx + rr * math.cos(TAU * i / n), cyy + rr * math.sin(TAU * i / n), zz) for i in range(n)])
        cone.loft(rings, m["white"], smooth=True)
        cone.finish()
        # Black roll stripes and fins on the booster.
        box((0.05, 0.03, 0.9), (bx + 0.19 * math.cos(a + 0.6), by + 0.19 * math.sin(a + 0.6), z0 + 1.4), m["black"], rot=(0, 0, a + 0.6), bevel=False)
        box((0.36, 0.03, 0.34), (bx + 0.28 * math.cos(a), by + 0.28 * math.sin(a), z0 + 0.2), m["dark_steel"], rot=(0, 0, a))
        cylinder(0.12, 0.2, (bx, by, z0 - 0.08), m["dark_steel"], verts=12, radius_top=0.07)
        ring(0.19, 0.02, (bx, by, z0 + 0.9), m["team"], segments=20)
    # Core stage markings and the team band.
    for z in (z0 + 3.0, z0 + 3.15):
        ring(core_r, 0.015, (x, y, z), m["dark_steel"], segments=28)
    cylinder(core_r + 0.012, 0.32, (x, y, z0 + 3.55), m["team"], verts=28)
    # The interstage lattice and the upper stage.
    cylinder(core_r, 0.22, (x, y, core_top + 0.11), m["dark_steel"], verts=28)
    up_r = 0.27
    cylinder(up_r, 1.0, (x, y, core_top + 0.72), m["white"], verts=28)
    cylinder(up_r + 0.01, 0.12, (x, y, core_top + 0.9), m["black"], verts=28)
    # The fairing: wider than the upper stage, then an ogive point.
    fz = core_top + 1.22
    cylinder(0.33, 0.1, (x, y, fz + 0.05), m["white"], verts=28, radius_top=0.34)
    cylinder(0.34, 0.75, (x, y, fz + 0.475), m["white"], verts=28)
    cylinder(0.345, 0.16, (x, y, fz + 0.5), m["team"], verts=28)
    prof = [(0.34, 0.0), (0.32, 0.22), (0.26, 0.45), (0.17, 0.66), (0.07, 0.82), (0.0, 0.9)]
    nose = MeshBuilder("fairing_nose")
    base = fz + 0.85
    n = 28
    rings = [[(x + rr * math.cos(TAU * i / n), y + rr * math.sin(TAU * i / n), base + zz) for i in range(n)] for rr, zz in prof[:-1]]
    rings.append([(x + 0.005 * math.cos(TAU * i / n), y + 0.005 * math.sin(TAU * i / n), base + prof[-1][1]) for i in range(n)])
    nose.loft(rings, m["white"], smooth=True)
    nose.finish()
    cylinder(0.008, 0.16, (x, y, base + 0.95), m["dark_steel"], verts=6)
    return base + 1.03


def _lattice(mb, m, x0, y0, w, z0, z1, mat, bay=0.5, leg=0.045, brace=0.018):
    """A square steel lattice tower from z0 to z1, legs at its corners,
    with a horizontal frame and an X of braces in every bay."""
    xs, ys = (x0, x0 + w), (y0, y0 + w)
    corners = [(xs[0], ys[0]), (xs[1], ys[0]), (xs[1], ys[1]), (xs[0], ys[1])]
    for cx, cy in corners:
        mb.box((cx, cy, (z0 + z1) / 2), (leg * 2, leg * 2, z1 - z0), mat)
    n = max(1, round((z1 - z0) / bay))
    for k in range(n + 1):
        z = z0 + (z1 - z0) * k / n
        for (ax, ay), (bx, by) in zip(corners, corners[1:] + corners[:1]):
            mb.box(((ax + bx) / 2, (ay + by) / 2, z), (abs(bx - ax) + brace * 2, abs(by - ay) + brace * 2, brace * 2.2), mat)
        if k < n:
            za, zb = z, z0 + (z1 - z0) * (k + 1) / n
            for (ax, ay), (bx, by) in zip(corners, corners[1:] + corners[:1]):
                mb.tube([(ax, ay, za), (bx, by, zb)], brace, mat, sides=4, smooth=False)
                mb.tube([(bx, by, za), (ax, ay, zb)], brace, mat, sides=4, smooth=False)


def _truss_arm(mb, a, b, mat, depth=0.16, width=0.14):
    """A boxy truss from point a to point b (level), its chords and rungs."""
    ax, ay, az = a
    bx, by, bz = b
    dx, dy = bx - ax, by - ay
    length = math.hypot(dx, dy)
    ux, uy = dx / length, dy / length
    px, py = -uy * width / 2, ux * width / 2
    for sx, sz in ((1, 0), (-1, 0), (1, -depth), (-1, -depth)):
        mb.tube([(ax + px * sx, ay + py * sx, az + sz), (bx + px * sx, by + py * sx, bz + sz)], 0.018, mat, sides=4, smooth=False)
    n = max(2, int(length / 0.18))
    for k in range(n + 1):
        t = k / n
        cx, cy = ax + dx * t, ay + dy * t
        mb.tube([(cx + px, cy + py, az), (cx + px, cy + py, az - depth)], 0.012, mat, sides=4, smooth=False)
        mb.tube([(cx - px, cy - py, az), (cx - px, cy - py, az - depth)], 0.012, mat, sides=4, smooth=False)
        if k < n:
            t2 = (k + 1) / n
            mb.tube([(cx + px, cy + py, az - depth), (ax + dx * t2 + px, ay + dy * t2 + py, az)], 0.01, mat, sides=4, smooth=False)


def _sphere_tank(m, x, y, r):
    """A white spherical fuel tank on steel legs."""
    leg_h = 0.35
    for k in range(6):
        a = TAU * k / 6
        cylinder(0.025, leg_h + r, (x + r * 0.8 * math.cos(a), y + r * 0.8 * math.sin(a), (leg_h + r) / 2), m["steel"], verts=6)
    sphere(r, (x, y, leg_h + r), m["white"], subdiv=3)
    ring(r * 0.99, 0.02, (x, y, leg_h + r), m["steel"], segments=28)
    cylinder(0.1, 0.04, (x, y, leg_h + 2 * r), m["steel"], verts=10)


def _radar(m, x, y, s=1.0):
    """A tracking dish on a pedestal, tipped up toward the sky."""
    cylinder(0.2 * s, 0.1, (x, y, 0.05), m["concrete"], verts=16)
    cylinder(0.07 * s, 0.6 * s, (x, y, 0.1 + 0.3 * s), m["white"], verts=12)
    box((0.22 * s, 0.18 * s, 0.14 * s), (x, y, 0.75 * s), m["white"])
    tilt = (math.radians(50), 0, math.radians(-135))
    dish = MeshBuilder("dish")
    n = 24
    rings = []
    for rr, zz in ((0.02, 0.0), (0.2, 0.03), (0.38, 0.11), (0.5, 0.2)):
        rings.append([(rr * s * math.cos(TAU * i / n), rr * s * math.sin(TAU * i / n), zz * s) for i in range(n)])
    dish.loft(rings, m["white"], smooth=True, cap=True)
    dish.tube([(0, 0, 0), (0, 0, 0.42 * s)], 0.012 * s, m["dark_steel"], sides=6)
    obj = dish.finish(loc=(x, y, 0.9 * s))
    obj.rotation_euler = tilt
    sphere(0.035 * s, (0, 0, 0), m["dark_steel"], subdiv=1, parent=obj).location = (0, 0, 0.44 * s)


def _bunker(m, x, y, w, d, h):
    """A low control bunker: concrete half buried under steppe earth, with
    slit windows and a team stripe on its front."""
    box((w + 0.5, d + 0.5, h * 0.5), (x, y, h * 0.25), m["steppe"])
    for k, (sw, sd) in enumerate(((w + 0.35, d + 0.35), (w + 0.18, d + 0.18))):
        box((sw, sd, h * (0.55 + 0.25 * k)), (x, y, h * (0.55 + 0.25 * k) / 2), m["earth"] if k == 0 else m["steppe"])
    box((w, d, h), (x, y, h / 2), m["concrete"])
    box((w + 0.06, d + 0.06, 0.06), (x, y, h + 0.03), m["dark_concrete"])
    for wall, a, b in ((Wall("-y", y - d / 2), x - w / 2, x + w / 2), (Wall("-x", x - w / 2), y - d / 2, y + d / 2)):
        n = max(2, int((b - a) / 0.3))
        for k in range(n):
            wall.box(a + (b - a) * (k + 0.5) / n, h * 0.72, (b - a) / n * 0.6, 0.07, 0.02, m["glass"], out=0.005, bevel=False)
        wall.box((a + b) / 2, h * 0.45, b - a, 0.07, 0.02, m["team"], out=0.01, bevel=False)
    # Antennae on the roof.
    cylinder(0.012, 0.6, (x + w * 0.25, y + d * 0.2, h + 0.3), m["dark_steel"], verts=6)
    cylinder(0.01, 0.4, (x - w * 0.2, y + d * 0.25, h + 0.2), m["dark_steel"], verts=6)
    box((0.12, 0.012, 0.12), (x - w * 0.2, y + d * 0.25, h + 0.32), m["dark_steel"], bevel=False)


def _mast(m, x, y, h):
    """A slim lightning mast of steel lattice with a red light on top."""
    mb = MeshBuilder("mast")
    _lattice(mb, m, x - 0.06, y - 0.06, 0.12, 0.0, h, m["white"], bay=0.35, leg=0.012, brace=0.006)
    mb.finish()
    for k in range(int(h / 0.7)):
        box((0.14, 0.14, 0.1), (x, y, 0.35 + 0.7 * k), m["red"], bevel=False)
    cylinder(0.008, 0.35, (x, y, h + 0.17), m["dark_steel"], verts=6)


def _tufts(m, rng, n, avoid):
    """Tufts of dry steppe grass scattered over the ground."""
    dry = (m["steppe"], tint(m["steppe"], 0.85), m["straw"])
    placed = 0
    while placed < n:
        x, y = rng.uniform(-2.9, 2.9), rng.uniform(-2.9, 2.9)
        if any(abs(x - ax) < aw and abs(y - ay) < ad for ax, ay, aw, ad in avoid):
            continue
        sphere(rng.uniform(0.05, 0.08), (x, y, 0.02), rng.choice(dry), scale=(1, 1, 0.6), subdiv=1)
        placed += 1


def cosmodrome():
    """A launch pad on the steppe: a tall white rocket with four strap-on
    boosters stands over the flame pit on a raised concrete pad, held by a
    steel gantry tower with service arms. Fuel tanks, a half-buried
    control bunker, a tracking dish and lightning masts round it."""
    m = _info_mats()
    rng = random.Random(111)
    dirt_patch(HALF, HALF, seed=111, mat=m["steppe"])
    # The pad: a raised concrete deck with a flame trench cut out toward -Y.
    pz = 0.42
    px0, px1, py0, py1 = -1.6, 1.6, -1.5, 1.6
    rx, ry = -0.35, 0.25  # the rocket
    tw = 0.9  # the trench's width
    box((rx - tw / 2 - px0, py1 - py0, pz), ((px0 + rx - tw / 2) / 2, (py0 + py1) / 2, pz / 2), m["concrete"])
    box((px1 - rx - tw / 2, py1 - py0, pz), ((rx + tw / 2 + px1) / 2, (py0 + py1) / 2, pz / 2), m["concrete"])
    box((tw, py1 - ry - 0.45, pz), (rx, (ry + 0.45 + py1) / 2, pz / 2), m["concrete"])
    # The trench: a dark floor sloping out to the front, soot round its mouth.
    box((tw, ry + 0.45 - py0, 0.04), (rx, (py0 + ry + 0.45) / 2, 0.02), m["pit"], bevel=False)
    box((tw + 0.5, 1.2, 0.02), (rx, py0 - 0.45, 0.012), m["scorch"], bevel=False)
    box((tw + 0.2, 0.6, 0.02), (rx, py0 - 1.1, 0.01), m["scorch"], bevel=False)
    # Deck edging and a yellow-black safety line round the pit.
    for wall, a, b in ((Wall("-y", py0), px0, px1), (Wall("-x", px0), py0, py1)):
        wall.box((a + b) / 2, pz - 0.03, b - a, 0.06, 0.02, m["dark_concrete"], out=0.005, bevel=False)
    for sx in (-1, 1):
        box((0.05, ry + 0.45 - py0, 0.012), (rx + sx * (tw / 2 + 0.04), (py0 + ry + 0.45) / 2, pz + 0.006), m["yellow"], bevel=False)
    # Steps up to the deck.
    for k in range(4):
        box((0.5, 0.14 * (4 - k), 0.105), (0.9, py0 - 0.14 * (4 - k) / 2, 0.105 * (k + 0.5)), m["concrete"])
    # Hold-down arms round the boosters.
    for k in range(4):
        a = TAU * k / 4 + math.pi / 4
        x, y = rx + 0.8 * math.cos(a), ry + 0.8 * math.sin(a)
        box((0.16, 0.16, 0.2), (x, y, pz + 0.1), m["dark_steel"])
        box((0.38, 0.07, 0.07), (rx + 0.65 * math.cos(a), ry + 0.65 * math.sin(a), pz + 0.5), m["orange"], rot=(0, math.radians(-50), a + math.pi), bevel=False)
    top = _rocket(m, rx, ry, pz + 0.35)
    # The gantry tower beside it, with service arms reaching across.
    gx, gy, gw = 0.55, -0.6, 0.62
    gh = 6.1
    mb = MeshBuilder("gantry")
    _lattice(mb, m, gx - gw / 2, gy - gw / 2, gw, pz, gh, m["orange"], bay=0.5)
    # Platforms and the arms at three levels.
    for z, reach in ((2.1, 0.0), (3.9, 0.0), (5.6, 0.0)):
        mb.box((gx, gy, z), (gw + 0.18, gw + 0.18, 0.05), m["dark_steel"])
        a = (gx - gw / 2 + 0.02, gy + gw / 2 - 0.02, z + 0.08)
        d = math.hypot(rx - a[0], ry - a[1])
        stop = (d - 0.38 - reach) / d
        b = (a[0] + (rx - a[0]) * stop, a[1] + (ry - a[1]) * stop, z + 0.08)
        _truss_arm(mb, a, b, m["orange"])
    # The crane on top, its jib reaching over the rocket.
    mb.box((gx, gy, gh + 0.15), (gw * 0.7, gw * 0.7, 0.3), m["orange"])
    _truss_arm(mb, (gx + 0.35, gy - 0.35, gh + 0.45), (rx - 0.1, ry + 0.1, gh + 0.45), m["orange"], depth=0.12, width=0.1)
    mb.box((gx, gy, gh + 0.42), (0.1, 0.1, 0.25), m["dark_steel"])
    mb.finish()
    # A white room on the top arm, round the fairing, and a lift car.
    ax, ay = gx - gw / 2, gy + gw / 2
    box((0.36, 0.36, 0.42), (ax - 0.12, ay + 0.12, 5.6 + 0.3), m["white"])
    box((0.22, 0.24, 0.32), (gx, gy, 3.1), m["dark_steel"])
    _flag(m, gx, gy, gh + 0.55, pole=0.55)
    # The fuel line from the tanks.
    pipe = MeshBuilder("fuel_line")
    pipe.tube([(-2.0, 1.95, 0.25), (-1.0, 1.95, 0.25), (-0.3, 1.2, 0.25), (-0.3, 1.2, pz)], 0.05, m["steel"], sides=8)
    pipe.tube([(2.15, 0.5, 0.25), (1.6, 0.5, 0.25), (1.6, 0.5, 0.3)], 0.05, m["steel"], sides=8)
    pipe.finish()
    _sphere_tank(m, -2.25, 1.4, 0.42)
    _sphere_tank(m, -1.5, 2.35, 0.36)
    # A long horizontal tank on saddles behind the pad on the right.
    for dy in (-0.45, 0.45):
        box((0.36, 0.1, 0.3), (2.2, 1.0 + dy, 0.15), m["concrete"])
    cylinder(0.26, 1.4, (2.2, 1.0, 0.45), m["white"], verts=24, rot=(math.pi / 2, 0, 0))
    for dy in (-0.7, 0.7):
        sphere(0.26, (2.2, 1.0 + dy, 0.45), m["white"], scale=(1, 0.4, 1), subdiv=2)
    ring(0.262, 0.02, (2.2, 1.0, 0.45), m["team"], rot=(math.pi / 2, 0, 0), segments=24)
    # The control bunker at the front left, a flag, the dish, the masts.
    _bunker(m, -2.0, -1.9, 0.9, 0.75, 0.45)
    _flag(m, -1.35, -2.6, 0.0, pole=1.0)
    _flag(m, -2.65, -1.2, 0.0, pole=1.0)
    _radar(m, 2.2, 2.3, s=1.0)
    _radar(m, 2.3, -2.1, s=0.7)
    _mast(m, 1.85, -1.0, 3.6)
    _mast(m, -2.1, 0.0, 3.6)
    # A road to the pad, and dry grass.
    box((0.5, 1.0, 0.015), (0.9, -2.45, 0.008), m["dark_concrete"], bevel=False)
    _tufts(m, rng, 60, ((0.0, 0.0, 1.9, 1.9), (-2.0, -1.9, 0.8, 0.7), (-0.35, -2.0, 0.8, 1.0), (2.2, 1.0, 0.45, 0.85)))
    return top


# name -> (builder, height of its top in tiles, (portrait look-at height,
# portrait size)). render_all.py registers these.
WONDERS = {
    "hadron_collider": (hadron_collider, 2.2, (0.4, 6.9)),
    "cosmodrome": (cosmodrome, 8.1, (3.3, 9.1)),
}
