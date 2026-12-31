"""The airfield and the anti-air gun of the Modern Age, one look for every
culture. See render_all.py, "Aircraft".

- `airfield` (5x5): an asphalt runway with its number, threshold and lamps;
  a hangar under a barrel vault of ribbed zinc, its steel doors run out to
  either side of a jet; and a concrete control tower with a glazed cab and a
  turning aerial on its roof. The apron before the doors is left clear, as on
  the Industrial one: the game stands the squadrons that are at home there
  (`industrial_air.STANDS`).
- `anti_air_gun` (2x2): four barrels on one mount in a concrete ring crowned
  with sandbags, as the corners of the era's castle are.

They are built on the lot of the late quarters (`quarter_late.Lot`), in the
same concrete, zinc, blue-green glass and olive drab.
"""

import math
import random

import bpy
from mathutils import Vector

import aircraft
import building_finish
import industrial_air as first
import kit
import models as mdl
import modern
import modern_military as mil
import quarter_late
from kit import MeshBuilder, Wall, box, cylinder, empty, ring, sphere, tint
from workshop_foundation import _Ground

STANDS = first.STANDS
BOUNDS = ((-2.62, -2.62, 0), (2.62, 2.62, 2.95))
GUN_BOUNDS = ((-1.08, -1.08, 0), (1.08, 1.08, 1.45))


def _mats():
    """The era's palette, with the names the shared pieces ask for."""
    m = mil._mil(modern.mats())
    m["cast_iron"] = m["iron"]
    m["frame"] = m["white"]
    m["window"] = m["interior"]
    return m


# The airfield ------------------------------------------------------------------

# A digit's strokes, as on a runway: (x, y, w, h) of a cell 1 wide and 1 high.
_S = 0.24
_STROKES = {
    "a": (0.5, 1 - _S / 2, 1, _S),
    "b": (1 - _S / 2, 0.75, _S, 0.5),
    "c": (1 - _S / 2, 0.25, _S, 0.5),
    "d": (0.5, _S / 2, 1, _S),
    "e": (_S / 2, 0.25, _S, 0.5),
    "f": (_S / 2, 0.75, _S, 0.5),
    "g": (0.5, 0.5, 1, _S),
}
_DIGITS = {"0": "abcdef", "9": "abcdfg", "2": "abged", "7": "abc"}


def _number(mb, text, x, y, way, mat, high=0.3, wide=0.17):
    """A runway's number, read by someone flying toward `way` (+1: +X)."""
    for k, digit in enumerate(text):
        # Across the runway, the first digit to the pilot's left.
        side = (k - (len(text) - 1) / 2) * (wide + 0.06)
        for s in _DIGITS[digit]:
            u, v, w, h = _STROKES[s]
            along, across = (v - 0.5) * high, side + (u - 0.5) * wide
            mb.box((x + way * along, y - way * across, mil.GROUND + 0.004), (h * high, w * wide, 0.006), mat)


def _runway(p, m, mb):
    y0, y1 = -2.42, -1.2
    mid = (y0 + y1) / 2
    white, top = m["tarmac_line"], mil.GROUND + 0.004
    p.mesh.box((0, mid, mil.GROUND / 2), (4.92, y1 - y0, mil.GROUND), m["tarmac"])
    # Tarred joints, and the rubber left where they touch down.
    seam = tint(m["tarmac"], 0.55)
    for x in (-1.22, 0.01, 1.24):
        mb.box((x, mid, mil.GROUND + 0.001), (0.012, y1 - y0, 0.002), seam)
    for x, half in ((-1.0, 0.62), (0.95, 0.7)):
        for dy in (-0.15, 0.15):
            streak = kit.fading_pad(half, 0.05, kit.paint("air_tyre_marks", (0.035, 0.035, 0.04), (0.02, 0.02, 0.024), scale=9), fade=0.05, opacity=0.75, z=mil.GROUND + 0.002, name="streak")
            streak.location.x, streak.location.y = x, mid + dy
            del streak["pad"]
    for y in (y0 + 0.07, y1 - 0.07):
        mb.box((0, y, top), (4.72, 0.028, 0.006), white)
    for s, text in ((-1, "09"), (1, "27")):
        for k in range(8):
            mb.box((s * 2.18, mid + (k - 3.5) * 0.125, top), (0.34, 0.066, 0.006), white)
        _number(mb, text, s * 1.74, mid, -s, white)
    for k in range(5):
        mb.box(((k - 2) * 0.58, mid, top), (0.32, 0.036, 0.006), white)
    # Lamps along both edges: white, and red at the ends.
    for y in (y0 + 0.02, y1 - 0.02):
        for k in range(9):
            x = (k - 4) * 0.59
            cylinder(0.026, 0.02, (x, y, 0.028), m["yellow"], verts=10)
            sphere(0.022, (x, y, 0.046), m["fuel_red"] if k in (0, 8) else m["lamp"], subdiv=1)


def _apron(p, m, mb):
    """Slabs of concrete with tarred joints, and yellow lines on to each
    stand."""
    rng = random.Random(12)
    shades = [tint(p.mat["cobble"], f, warm=w) for f, w in ((0.95, 0.0), (1.0, 0.02), (1.05, 0.0), (0.98, -0.01), (0.9, 0.01))]
    for x, y, w, d, cols, rows in ((0.0, -0.3, 4.86, 1.76, 9, 3), (-0.9, 1.5, 0.84, 1.8, 2, 3), (-1.93, 0.86, 1.1, 0.5, 2, 1), (2.22, 1.5, 0.44, 1.8, 1, 3)):
        for i in range(cols):
            for j in range(rows):
                p.block(x + w * ((i + 0.5) / cols - 0.5), y + d * ((j + 0.5) / rows - 0.5), 0.004, w / cols - 0.011, d / rows - 0.011, rng.uniform(0.018, 0.021), rng.choice(shades))
    line, z = m["yellow"], 0.03

    def stroke(points, w=0.032):
        for a, b in zip(points, points[1:]):
            mil._seg(mb, a, b, z, w, 0.006, line)

    for sx, sy, deg in STANDS:
        a = math.radians(deg)
        c, s = math.cos(a), math.sin(a)
        at = lambda u, v: (sx + u * c - v * s, sy + u * s + v * c)  # noqa: E731, B023
        stroke([at(-0.42, 0), at((sy + 1.04) / -s, 0)])
        stroke([at(0.36, -0.11), at(0.36, 0.11)], 0.036)
        for v in (-0.2, 0.2):
            mb.box((*at(0.1, v), 0.045), (0.05, 0.08, 0.036), m["yellow"], rot=(0, 0, a))
    # The way out of the hangar, and along the strip to the holding line.
    stroke([(0.76, 0.6), (0.76, 0.2), (0.7, 0.0), (0.56, -0.14)])
    stroke([(-2.3, -1.04), (2.3, -1.04)], 0.026)


def _drape(mb, points, on, mat, thick=0.012, cuts=7):
    """A flat shape laid over a curved roof: `points` round its rim about its
    middle at (0, 0), and `on(u, v, out)` where a point lies on the roof."""
    n = len(points)
    for k in range(n):
        a, b = points[k], points[(k + 1) % n]
        at = lambda i, j: tuple((a[d] * i + b[d] * j) / cuts for d in (0, 1))  # noqa: E731, B023
        for i in range(cuts):
            for j in range(cuts - i):
                tris = [((i, j), (i + 1, j), (i, j + 1))]
                if i + j < cuts - 1:
                    tris.append(((i + 1, j), (i + 1, j + 1), (i, j + 1)))
                for tri in tris:
                    mb.loft([[on(*at(*q), 0.0) for q in tri], [on(*at(*q), thick) for q in tri]], mat, smooth=False)


def _hangar(p, m, mb):
    """A barrel vault of ribbed zinc over low walls, its front all door."""
    x0, x1, y0, y1 = -0.46, 1.98, 0.66, 2.36
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    eave, rise, over = 0.56, 0.74, 0.07
    half = (x1 - x0) / 2 + over
    R = (half**2 + rise**2) / (2 * rise)
    zc = eave + rise - R
    top = math.asin(half / R)
    door_w, door_h = 1.86, 0.74
    front, left = Wall("-y", y0), Wall("-x", x0)
    dark = m["interior"]

    def arc(t, r=R):
        """A point of the vault at the angle t from its crown, + toward -X."""
        return cx - r * math.sin(t), zc + r * math.cos(t)

    # Floor, back and side walls, dark inside.
    box((x1 - x0, y1 - y0, 0.03), (cx, cy, 0.015), tint(m["apron"], 0.62), bevel=False)
    for x, s in ((x0 + 0.045, 1), (x1 - 0.045, -1)):
        box((0.09, y1 - y0, eave + 0.02), (x, cy, eave / 2), m["cladding"], bevel=False)
        box((0.01, y1 - y0 - 0.16, eave), (x + s * 0.052, cy, eave / 2), dark, bevel=False)
    # The end walls follow the vault, the front one open for the door.
    steps = 26
    ends = MeshBuilder("ends")
    for y, d, z_low, mat in ((y1 - 0.06, 0.06, 0.0, m["cladding"]), (y1 - 0.075, 0.012, 0.0, dark), (y0 + 0.05, 0.05, door_h, m["ink"] if "ink" in m else dark)):
        for k in range(steps):
            a = x0 + (x1 - x0) * k / steps
            b = x0 + (x1 - x0) * (k + 1) / steps
            za, zb = (zc + math.sqrt(R * R - (u - cx) ** 2) - 0.02 for u in (a, b))
            ends.hexa([(a, y, z_low), (b, y, z_low), (b, y, zb), (a, y, za)] + [(a, y + d, z_low), (b, y + d, z_low), (b, y + d, zb), (a, y + d, za)], mat)
    for a, b in ((x0, cx - door_w / 2), (cx + door_w / 2, x1)):
        box((b - a, 0.14, door_h), ((a + b) / 2, y0 + 0.07, door_h / 2), m["concrete"])
    ends.finish()
    for x in (cx - 0.55, cx + 0.55):
        box((0.3, 0.06, 0.03), (x, y0 + 0.55, 0.92), m["lamp"], bevel=False)
        box((0.32, 0.1, 0.02), (x, y0 + 0.55, 0.945), m["steel"], bevel=False)

    # The front above the door: blue-green glass between zinc bars, under the
    # team's band round the arch.
    pane_w = 0.153
    n = int((x1 - x0) / pane_w)
    pane_w = (x1 - x0) / n
    glass = MeshBuilder("fanlight")
    low = door_h + 0.13
    for k in range(n):
        a, b = x0 + pane_w * k, x0 + pane_w * (k + 1)
        za, zb = (zc + math.sqrt(max(0.0, (R - 0.06) ** 2 - (u - cx) ** 2)) for u in (a + 0.008, b - 0.008))
        if min(za, zb) < low + 0.02:
            continue
        cut = low + 0.2
        for z_a0, z_b0, z_a1, z_b1, row in ((low, low, min(za, cut), min(zb, cut), 0), (cut + 0.016, cut + 0.016, za, zb, 1)):
            if min(z_a1 - z_a0, z_b1 - z_b0) < 0.012:
                continue
            pane = p.mat[("deep", "curtain", "sky", "curtain", "deep")[(k - row) % 5]]
            if (k, row) in ((4, 0), (5, 0), (10, 0)):
                pane = m["lit"]
            glass.hexa(
                [(a + 0.008, y0 + 0.045, z_a0), (b - 0.008, y0 + 0.045, z_b0), (b - 0.008, y0 + 0.045, z_b1), (a + 0.008, y0 + 0.045, z_a1)]
                + [(a + 0.008, y0 + 0.02, z_a0), (b - 0.008, y0 + 0.02, z_b0), (b - 0.008, y0 + 0.02, z_b1), (a + 0.008, y0 + 0.02, z_a1)],
                pane,
            )
        front.mbox(glass, b, (low + zb) / 2, 0.016, max(0.02, zb - low), 0.03, p.mat["zinc"], out=-0.045)
    front.mbox(glass, cx, low + 0.208, 2 * math.sqrt((R - 0.08) ** 2 - (low + 0.208 - zc) ** 2), 0.018, 0.03, p.mat["zinc"], out=-0.045)
    glass.finish()
    # The beam the doors hang from, in the team colour, with a pair of white
    # wings.
    front.box(cx, door_h + 0.062, x1 - x0 + 0.05, 0.125, 0.09, m["team"], out=-0.02)
    front.box(cx, door_h + 0.005, x1 - x0 + 0.52, 0.026, 0.13, m["steel"], out=-0.02, bevel=False)
    front.box(cx, door_h + 0.036, x1 - x0 + 0.5, 0.036, 0.04, m["steel"], out=0.03, bevel=False)
    for s in (-1, 1):
        for k in range(3):
            front.mbox(mb, cx + s * (0.19 + 0.02 * k), door_h + 0.092 - 0.026 * k, 0.24 - 0.055 * k, 0.017, 0.012, m["white"], out=0.07)
    disc = mdl._disc_rot(front)
    cylinder(0.05, 0.014, front.pt(cx, door_h + 0.066, 0.077), m["white"], verts=20, rot=disc)

    # Two leaves a side, one behind the other, run out past the corners.
    leaf_w = 0.5
    for s in (-1, 1):
        for j, out in ((0, 0.075), (1, 0.03)):
            u = cx + s * (door_w / 2 + leaf_w / 2 - 0.02 - 0.12 * j)
            leaf = MeshBuilder("leaf")
            z0, h = 0.04, door_h - 0.05
            front.mbox(leaf, u, z0 + h / 2, leaf_w, h, 0.03, m["door_steel"], out=out)
            for k in range(9):
                front.mbox(leaf, u + leaf_w * ((k + 0.5) / 9 - 0.5), z0 + h * 0.3, 0.014, h * 0.56, 0.01, tint(m["door_steel"], 0.86), out=out + 0.028)
            front.mbox(leaf, u, z0 + h * 0.76, leaf_w - 0.08, 0.13, 0.012, p.mat["curtain"], out=out + 0.026)
            for k in range(4):
                front.mbox(leaf, u + (leaf_w - 0.08) * (k / 3 - 0.5), z0 + h * 0.76, 0.014, 0.15, 0.014, p.mat["zinc"], out=out + 0.028)
            front.mbox(leaf, u, z0 + h * 0.585, leaf_w, 0.055, 0.01, m["team"], out=out + 0.034)
            # The meeting edge, striped.
            for k in range(9):
                front.mbox(leaf, u - s * (leaf_w / 2 - 0.02), z0 + h * (k + 0.5) / 9, 0.04, h / 9, 0.038, m["yellow"] if k % 2 else m["boot_top"], out=out)
            leaf.finish()
    box((x1 - x0 + 0.66, 0.1, 0.012), (cx, y0 - 0.05, 0.022), m["steel"], bevel=False)

    # The side: cladding between concrete posts, under a band of glass.
    for k in range(5):
        u = y0 + 0.07 + (y1 - y0 - 0.14) * k / 4
        left.box(u, eave / 2, 0.075, eave, 0.05, m["concrete"])
    left.box(cy, 0.06, y1 - y0, 0.12, 0.035, m["concrete"])
    mil._ribs(mb, left, y0 + 0.04, y1 - 0.04, 0.12, 0.3, tint(m["cladding"], 1.1), pitch=0.05, w=0.018, d=0.012)
    for k in range(4):
        a = y0 + 0.07 + (y1 - y0 - 0.14) * k / 4 + 0.05
        b = y0 + 0.07 + (y1 - y0 - 0.14) * (k + 1) / 4 - 0.05
        modern.ribbon_windows(m, left, a, b, 0.41, h=0.16, panes=3, lit=(1,) if k in (1,) else ())

    # The vault: a skin in two tones of zinc, arched ribs over the joints, and
    # panes let in low on its flank.
    skin = MeshBuilder("vault")
    bays, turns = 11, 18
    ya, yb = y0 - 0.1, y1 + 0.06
    zincs = [tint(p.mat["zinc"], f) for f in (0.96, 1.06, 1.0)]
    for i in range(bays):
        a, b = ya + (yb - ya) * i / bays, ya + (yb - ya) * (i + 1) / bays
        for k in range(turns):
            t0, t1 = top - 2 * top * k / turns, top - 2 * top * (k + 1) / turns
            light = k == 1 and i % 2 == 1
            mat = p.mat["deep"] if light else zincs[(i * 2 + k // 6) % 3]
            r = R + (0.012 if light else 0.0)
            o, q = arc(t0, r), arc(t1, r)
            oi, qi = arc(t0, R - 0.035), arc(t1, R - 0.035)
            skin.hexa([(o[0], a, o[1]), (o[0], b, o[1]), (q[0], b, q[1]), (q[0], a, q[1])] + [(oi[0], a, oi[1]), (oi[0], b, oi[1]), (qi[0], b, qi[1]), (qi[0], a, qi[1])], mat)
    for i in range(bays + 1):
        y = ya + (yb - ya) * i / bays
        pts = [(arc(t, R + 0.006)[0], y, arc(t, R + 0.006)[1]) for t in (top - 2 * top * k / 24 for k in range(25))]
        skin.tube(pts, 0.0135, p.mat["zinc"], sides=6)
    # The rim of the front, in the team colour, and gutters along the eaves.
    for k in range(28):
        t0, t1 = top - 2 * top * k / 28, top - 2 * top * (k + 1) / 28
        pts = [arc(t0, R + 0.022), arc(t1, R + 0.022), arc(t1, R - 0.075), arc(t0, R - 0.075)]
        skin.hexa([(x, ya - 0.045, z) for x, z in pts] + [(x, ya + 0.02, z) for x, z in pts], m["team"])
    for s in (-1, 1):
        gx, gz = arc(s * top)
        skin.tube([(gx, ya, gz - 0.012), (gx, yb, gz - 0.012)], 0.024, m["steel"], sides=8)
    skin.finish()

    # The mark for those looking for it from above, laid over the flank.
    mark = MeshBuilder("mark")
    tm = math.radians(31)

    def on(u, v, out):
        # u up the roof, v along it.
        t = tm - u / R
        r = R + 0.02 + out
        return (cx - r * math.sin(t), cy - 0.04 + v, zc + r * math.cos(t))

    around = lambda r, k=44: [(r * math.cos(math.tau * i / k), r * math.sin(math.tau * i / k)) for i in range(k)]  # noqa: E731
    _drape(mark, around(0.42), lambda u, v, out: on(u, v, out * 0.8), m["team"], cuts=5)
    _drape(mark, around(0.357), lambda u, v, out: on(u, v, 0.004 + out), m["white"], cuts=5)
    star = [((0.3 if k % 2 == 0 else 0.124) * math.cos(math.pi * k / 5), (0.3 if k % 2 == 0 else 0.124) * math.sin(math.pi * k / 5)) for k in range(10)]
    _drape(mark, star, lambda u, v, out: on(u, v, 0.009 + out), m["team"], cuts=5)
    mark.finish()
    # Ventilators along the crown.
    for y in (y0 + 0.3, cy + 0.02, y1 - 0.26):
        cylinder(0.055, 0.09, (cx, y, eave + rise + 0.04), m["steel"], verts=14)
        cylinder(0.095, 0.05, (cx, y, eave + rise + 0.105), p.mat["zinc"], verts=16, radius_top=0.03)
        ring(0.08, 0.008, (cx, y, eave + rise + 0.078), m["steel"], segments=16)
    # A machine in the doorway.
    aircraft.parked(aircraft.Jet, cx, y0 + 0.62, math.radians(270), 0.03)


def _control_tower(p, m, mb):
    """A concrete shaft on the flight office, and on top of it a cab of raked
    glass under a white roof with the field's aerials."""
    x, y = -1.72, 1.62
    # The office: one storey, a ribbon of windows, the door to the apron.
    hx, hy, H = 0.52, 0.56, 0.52
    box((2 * hx + 0.06, 2 * hy + 0.06, 0.06), (x, y, 0.03), m["dark_concrete"])
    box((2 * hx, 2 * hy, H), (x, y, H / 2 + 0.02), m["buff"])
    front, left = Wall("-y", y - hy), Wall("-x", x - hx)
    for wall, c, h in ((front, x, hx), (left, y, hy)):
        for s in (-1, 1):
            wall.box(c + s * (h - 0.02), H / 2 + 0.02, 0.06, H, 0.02, m["concrete"])
    modern.ribbon_windows(m, left, y - 0.42, y + 0.42, 0.33, h=0.17, panes=6, lit=(2, 3))
    modern.ribbon_windows(m, front, x - 0.42, x - 0.04, 0.33, h=0.17, panes=3)
    front.box(x + 0.24, 0.24, 0.2, 0.38, 0.02, m["door_steel"], out=-0.004)
    front.box(x + 0.24, 0.36, 0.11, 0.09, 0.012, p.mat["curtain"], out=0.012, bevel=False)
    front.box(x + 0.24, 0.24, 0.25, 0.43, 0.012, m["team"], out=-0.004, bevel=False)
    box((0.36, 0.2, 0.03), (x + 0.24, y - hy - 0.1, 0.47), m["concrete"])
    box((0.364, 0.012, 0.045), (x + 0.24, y - hy - 0.2, 0.47), m["team"], bevel=False)
    box((0.34, 0.16, 0.04), (x + 0.24, y - hy - 0.09, 0.02), m["concrete"])
    box((2 * hx + 0.07, 2 * hy + 0.07, 0.045), (x, y, H + 0.04), m["concrete"])
    box((2 * hx - 0.06, 2 * hy - 0.06, 0.02), (x, y, H + 0.06), m["gravel_roof"], bevel=False)
    for dx, dy, w, d, h in ((0.33, -0.36, 0.22, 0.16, 0.12), (-0.36, 0.38, 0.16, 0.18, 0.1)):
        box((w, d, h), (x + dx, y + dy, H + 0.07 + h / 2), m["steel"])
        cylinder(min(w, d) * 0.36, 0.014, (x + dx, y + dy, H + 0.077 + h), m["rubber"], verts=12)

    # The shaft, cast in lifts, a slot of glass up two sides.
    s0, s1, zt = 0.3, 0.255, 1.52
    lifts = 6
    for k in range(lifts):
        za, zb = H + 0.05 + (zt - H - 0.05) * k / lifts, H + 0.05 + (zt - H - 0.05) * (k + 1) / lifts
        wa, wb = (s0 + (s1 - s0) * (z - H) / (zt - H) for z in (za, zb))
        p.mesh.hexa([(x + sx * wa, y + sy * wa, za + 0.004) for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))] + [(x + sx * wb, y + sy * wb, zb - 0.004) for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))], tint(m["concrete"], 1.0 + 0.03 * (k % 2)))
    box((2 * s1 - 0.02, 2 * s1 - 0.02, zt - H), (x, y, (zt + H) / 2), m["dark_concrete"], bevel=False)
    for z in (0.74, 0.98, 1.22):
        w = s0 + (s1 - s0) * (z - H) / (zt - H)
        for wall, c in ((Wall("-y", y - w), x), (Wall("-x", x - w), y)):
            wall.box(c, z, 0.13, 0.17, 0.03, p.mat["curtain"], out=-0.012, bevel=False)
            for du in (-0.065, 0.065):
                wall.box(c + du, z, 0.014, 0.19, 0.03, p.mat["zinc"], out=-0.006, bevel=False)
            wall.box(c, z + 0.095, 0.16, 0.018, 0.045, m["concrete"], out=-0.01, bevel=False)
    # The team's band under the gallery.
    w = s0 + (s1 - s0) * (1.4 - H) / (zt - H)
    box((2 * w + 0.02, 2 * w + 0.02, 0.1), (x, y, 1.41), m["team"], bevel=False)

    # The gallery and the cab: eight panes leaning out, so the sky doesn't
    # shine back at those inside.
    def octagon(r, z, turn=math.pi / 8):
        return [(x + r * math.cos(turn + math.tau * k / 8), y + r * math.sin(turn + math.tau * k / 8), z) for k in range(8)]

    p.mesh.loft([octagon(0.3, zt - 0.06), octagon(0.5, zt + 0.03), octagon(0.5, zt + 0.07)], m["concrete"])
    rail = octagon(0.475, zt + 0.07)
    for a, b in zip(rail, rail[1:] + rail[:1]):
        mil._railing(mb, m, [a[:2], b[:2]], zt + 0.07, h=0.1, post=0.12)
    z0, z1 = zt + 0.13, zt + 0.5
    p.mesh.loft([octagon(0.37, zt + 0.06), octagon(0.37, z0)], m["render"])
    cab = MeshBuilder("cab")
    r0, r1 = 0.36, 0.45
    low, high = octagon(r0, z0), octagon(r1, z1)
    cab.loft([octagon(r0 - 0.02, z0), octagon(r1 - 0.02, z1)], m["interior"])
    for k in range(8):
        a, b, c, d = low[k], low[(k + 1) % 8], high[(k + 1) % 8], high[k]
        pane = p.mat[("curtain", "sky", "deep")[k % 3]]
        inner = [tuple(q[i] + (0.012 * (q[i] - (x, y, 0)[i]) / 0.4 if i < 2 else 0) for i in range(3)) for q in (a, b, c, d)]
        cab.hexa([a, b, c, d] + inner, pane)
        cab.tube([a, d], 0.0145, p.mat["zinc"], sides=6)
    # Somebody is in: a lit strip along the desks.
    for k in (3, 4, 5):
        a, b = low[k], low[(k + 1) % 8]
        lift = lambda q, z: (x + (q[0] - x) * 1.05, y + (q[1] - y) * 1.05, z)  # noqa: E731
        cab.hexa([lift(a, z0 + 0.01), lift(b, z0 + 0.01), lift(b, z0 + 0.045), lift(a, z0 + 0.045)] + [(*q[:2], z) for q, z in ((a, z0 + 0.01), (b, z0 + 0.01), (b, z0 + 0.045), (a, z0 + 0.045))], m["lit"])
    cab.finish()
    p.mesh.loft([octagon(0.4, z0 - 0.012), octagon(0.4, z0 + 0.01)], p.mat["zinc"])
    p.mesh.loft([octagon(0.545, z1), octagon(0.56, z1 + 0.075)], m["team"])
    p.mesh.loft([octagon(0.575, z1 + 0.066), octagon(0.575, z1 + 0.1), octagon(0.5, z1 + 0.115)], p.mat["chalk"])

    # On the roof: the aerial that turns, a red lamp, two whips.
    zr = z1 + 0.115
    cylinder(0.075, 0.05, (x, y, zr + 0.025), m["steel"], verts=14)
    cylinder(0.028, 0.16, (x, y, zr + 0.12), m["steel"], verts=10)
    dish = empty("aerial", (x, y, zr + 0.29))
    dish.rotation_euler = (0, 0, math.radians(216))
    net = MeshBuilder("aerial")
    wide, tall, rows, cols = 0.76, 0.27, 6, 13

    def bowl(u, v):
        # A shallow trough, open toward +X.
        return (0.42 * u * u * wide - 0.05 + 0.5 * v * v * tall, u * wide, v * tall)

    for j in range(rows + 1):
        net.tube([bowl(i / cols - 0.5, j / rows - 0.5) for i in range(cols + 1)], 0.0085, p.mat["chalk"], sides=5)
    for i in range(cols + 1):
        net.tube([bowl(i / cols - 0.5, j / rows - 0.5) for j in range(rows + 1)], 0.0075, p.mat["chalk"], sides=5)
    for u in (-0.36, 0.36, 0.0):
        net.tube([bowl(u, -0.5), (0.27, 0, -0.03)], 0.0075, p.mat["red"], sides=5)
    net.box((0.28, 0, -0.03), (0.05, 0.13, 0.05), p.mat["red"])
    net.tube([(-0.06, 0, -0.16), (-0.03, 0, 0.0)], 0.02, m["steel"], sides=8)
    net.finish(parent=dish)
    for dx, dy, h in ((0.33, 0.2, 0.46), (-0.3, 0.28, 0.36)):
        cylinder(0.0065, h, (x + dx, y + dy, zr + h / 2), m["steel"], verts=5)
    cylinder(0.022, 0.05, (x - 0.33, y - 0.18, zr + 0.02), m["steel"], verts=10)
    sphere(0.03, (x - 0.33, y - 0.18, zr + 0.06), p.mat["ember"], subdiv=2)


def bowser(m, x, y, rot=0.0):
    """A fuel lorry, nose toward +X: a short cab, a long tank with the team's
    band round it, and its hose reel at the back."""
    root = mdl._root(x, y, 0.0, rot)
    olive = m["olive"]
    box((0.66, 0.13, 0.035), (0.0, 0, 0.075), m["iron"], parent=root)
    for wx in (0.22, -0.1, -0.225):
        for s in (-1, 1):
            mil._wheel(m, wx, s * 0.1, 0.055, 0.055, 0.045, parent=root)
            box((0.13, 0.05, 0.009), (wx, s * 0.1, 0.119), olive, parent=root, bevel=False)
    # The cab.
    box((0.2, 0.22, 0.1), (0.235, 0, 0.145), olive, parent=root)
    box((0.15, 0.2, 0.09), (0.21, 0, 0.235), m["curtain"], parent=root)
    box((0.17, 0.215, 0.02), (0.205, 0, 0.288), olive, parent=root)
    for s in (-1, 1):
        for dx in (0.13, 0.283):
            box((0.014, 0.014, 0.1), (dx, s * 0.098, 0.235), olive, parent=root, bevel=False)
        box((0.08, 0.006, 0.05), (0.225, s * 0.112, 0.15), m["team"], parent=root, bevel=False)
        cylinder(0.017, 0.012, (0.337, s * 0.07, 0.14), m["lamp"], verts=10, rot=(0, math.pi / 2, 0), parent=root)
    box((0.012, 0.14, 0.05), (0.336, 0, 0.14), m["iron"], parent=root)
    box((0.03, 0.22, 0.03), (0.345, 0, 0.095), m["yellow"], parent=root)
    # The tank.
    tank = MeshBuilder("tank")

    def hoop(xx, k=1.0):
        return [(xx, 0.115 * k * math.copysign(abs(math.cos(a)) ** 0.75, math.cos(a)), 0.215 + 0.092 * k * math.copysign(abs(math.sin(a)) ** 0.75, math.sin(a))) for a in (math.tau * i / 20 for i in range(20))]

    tank.loft([hoop(-0.345, 0.82), hoop(-0.33), hoop(0.1), hoop(0.115, 0.82)], olive, smooth=True)
    tank.loft([hoop(-0.165, 1.02), hoop(-0.055, 1.02)], m["team"], smooth=True)
    for xx in (-0.3, -0.19, -0.03, 0.075):
        tank.loft([hoop(xx - 0.005, 1.035), hoop(xx + 0.005, 1.035)], tint(olive, 0.75), smooth=True)
    tank.box((-0.11, 0, 0.312), (0.36, 0.06, 0.012), m["steel"])
    for xx in (-0.22, 0.0):
        tank.tube([(xx, 0, 0.3), (xx, 0, 0.335)], 0.03, m["steel"], sides=12, smooth=False)
    tank.finish(parent=root)
    ring(0.04, 0.011, (-0.36, 0, 0.16), m["rubber"], rot=(0, math.pi / 2, 0), segments=16, parent=root)
    return root


def _stores(p, m, mb):
    """Fuel, bombs and what else stands about, off the stands."""
    bowser(m, -0.9, 0.98, rot=math.radians(263))
    first.bomb_trolley(m, 2.22, 0.36, rot=math.radians(258), frame="olive", wheel="rubber")
    # Drums by the hangar's far corner, a fire point at the near one.
    mil.drums(m, 2.24, 0.92, (m["fuel_red"], m["olive"], m["fuel_red"], m["olive"]), seed=3)
    mil.drums(m, 2.24, 1.18, (m["olive"], m["fuel_red"], m["olive"]), seed=4)
    mil.crate_stack(m, -0.78, 1.72, rot=math.radians(84), layout=((0, 0, 0), (1, 0, 0), (0, 1, 0), (1, 1, 0), (0, 0, 1), (1, 0, 1)), seed=5)
    mil.crate_stack(m, -0.8, 2.14, rot=math.radians(95), layout=((0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1)), seed=6)
    box((0.13, 0.04, 0.17), (-0.6, 0.6, 0.135), m["fuel_red"])
    for s in (-1, 1):
        box((0.014, 0.014, 0.3), (-0.6 + s * 0.055, 0.622, 0.15), m["steel"], bevel=False)
    box((0.15, 0.05, 0.02), (-0.6, 0.6, 0.3), m["white"], bevel=False)


def airfield():
    p = quarter_late.Lot(True)
    m = _mats()
    mdl.dirt_patch(2.5, 2.5, seed=91, mat=m["apron"])
    mb = MeshBuilder("airfield_detail")
    _runway(p, m, mb)
    _apron(p, m, mb)
    _hangar(p, m, mb)
    _control_tower(p, m, mb)
    _stores(p, m, mb)
    first.windsock(m, -2.32, -0.06, h=1.9, base="concrete", pole="steel")
    # Floodlights over the apron, wire round the tower, precast kerbs.
    mil.light_mast(m, 2.42, 0.02, h=1.35, turn=math.radians(128))
    mil.light_mast(m, -2.32, 0.52, h=1.35, turn=math.radians(-20), lamps=2)
    mil.fence(mb, m, [(-0.5, 2.43), (-2.43, 2.43), (-2.43, 0.76)])
    first.kerb(p, (-2.46, -2.47), (2.46, -2.47), mat="chalk", size=0.31, seed=4)
    first.kerb(p, (-2.47, -2.4), (-2.47, 0.62), mat="chalk", size=0.31, seed=5)
    for y in (-0.34, -0.66):
        mil.jersey(mb, m, 2.43, y, rot=math.pi / 2, length=0.28)
    g = _Ground("airfield", "modern", "shared")
    for x, ln in ((-1.9, 0.5), (-0.4, 0.36), (1.2, 0.5)):
        g.bank(x, -2.5, ln)
    for y, ln in ((-1.7, 0.42), (-0.1, 0.36), (1.6, 0.8)):
        g.bank(-2.5, y, ln, west=True)
    g.mesh.finish()
    mb.finish()
    p.finish()
    building_finish.finish(bpy.context.scene)


# The gun -----------------------------------------------------------------------


def _quad(p, m):
    """Four quick-firing barrels, two over two, on a mount that turns."""
    air = aircraft.materials()
    olive, iron = m["olive"], m["iron"]
    aim = math.radians(303)
    root = empty("mount", (0.0, 0.0, 0.12))
    root.rotation_euler = (0, 0, aim)
    root.scale = (1.42,) * 3
    mb = MeshBuilder("mount")
    # The turntable, bolted down on its concrete drum.
    for z, h, r0, r1, mat in ((0.0, 0.04, 0.3, 0.3, olive), (0.04, 0.026, 0.262, 0.262, iron), (0.066, 0.05, 0.25, 0.235, olive), (0.09, 0.014, 0.256, 0.25, m["team"])):
        mb.tube([(0, 0, z), (0, 0, z + h)], r0, mat, sides=28, radius_end=r1, smooth=False)
    for k in range(8):
        a = math.tau * k / 8 + 0.2
        mb.box((0.285 * math.cos(a), 0.285 * math.sin(a), 0.045), (0.06, 0.05, 0.04), olive, rot=(0, 0, a))
    # Two trestles that hold the cradle, each a frame of three struts.
    trunnion = 0.36
    for s in (-1, 1):
        y = s * 0.158
        for x in (-0.15, 0.13):
            mb.hexa(
                [(x - 0.03, y - 0.018, 0.11), (x + 0.03, y - 0.018, 0.11), (0.03, y - 0.018, trunnion), (-0.03, y - 0.018, trunnion)]
                + [(x - 0.03, y + 0.018, 0.11), (x + 0.03, y + 0.018, 0.11), (0.03, y + 0.018, trunnion), (-0.03, y + 0.018, trunnion)],
                olive,
            )
        mb.box((-0.01, y, 0.13), (0.34, 0.05, 0.034), olive)
        for r, d, mat in ((0.062, 0.03, olive), (0.042, 0.044, iron), (0.018, 0.056, m["steel"])):
            mb.tube([(0, y + s * 0.012, trunnion), (0, y + s * (0.012 + d), trunnion)], r, mat, sides=18, smooth=False)
        # What drives it, on the outside.
        mb.box((-0.1, s * 0.235, 0.17), (0.17, 0.09, 0.12), olive)
        mb.box((-0.1, s * 0.283, 0.17), (0.12, 0.012, 0.08), tint(olive, 0.8))
    # The gunner's seat at the back.
    mb.tube([(-0.17, 0, 0.12), (-0.31, 0, 0.17)], 0.018, iron, sides=6)
    mb.box((-0.32, 0, 0.19), (0.1, 0.13, 0.022), m["rubber"])
    mb.box((-0.373, 0, 0.255), (0.022, 0.13, 0.12), m["rubber"], rot=(0, -0.16, 0))
    mb.box((-0.24, 0, 0.12), (0.2, 0.1, 0.012), m["steel"])
    mb.finish(parent=root)

    # The barrels in their cradle, at 50 degrees.
    cradle = empty("cradle", (0, 0, trunnion), parent=root)
    cradle.rotation_euler = (0, -math.radians(50), 0)
    gb = MeshBuilder("guns")
    gb.box((-0.02, 0, 0.0), (0.24, 0.27, 0.06), olive)
    gb.box((0.09, 0, 0.0), (0.05, 0.29, 0.15), olive)
    for s in (-1, 1):
        # A drum of shells between each pair.
        gb.tube([(-0.1, s * 0.142, 0.005), (-0.1, s * 0.232, 0.005)], 0.068, tint(olive, 0.86), sides=18, smooth=False)
        gb.tube([(-0.1, s * 0.226, 0.005), (-0.1, s * 0.238, 0.005)], 0.04, iron, sides=14, smooth=False)
        for z in (-0.052, 0.052):
            y = s * 0.082
            gb.box((-0.1, y, z), (0.26, 0.062, 0.066), iron)  # breech
            gb.box((-0.24, y, z), (0.03, 0.045, 0.045), olive)
            for x, h, r0, r1, mat in (
                (0.03, 0.12, 0.0295, 0.0295, olive),
                (0.15, 0.13, 0.0235, 0.0235, m["steel"]),
                (0.162, 0.012, 0.028, 0.028, iron),
                (0.196, 0.012, 0.028, 0.028, iron),
                (0.23, 0.012, 0.028, 0.028, iron),
                (0.26, 0.012, 0.028, 0.028, iron),
                (0.28, 0.4, 0.0185, 0.0155, iron),
                (0.5, 0.014, 0.0215, 0.0215, iron),
                (0.67, 0.07, 0.021, 0.027, iron),
            ):
                gb.tube([(x, y, z), (x + h, y, z)], r0, mat, sides=14, radius_end=r1, smooth=False)
            gb.tube([(0.738, y, z), (0.7415, y, z)], 0.0165, air["bore"], sides=10)
    # The sight over the top: two rings and an arm.
    gb.tube([(-0.12, 0, 0.03), (-0.12, 0, 0.13)], 0.009, iron, sides=6)
    gb.box((-0.06, 0, 0.13), (0.15, 0.03, 0.022), iron)
    gb.finish(parent=cradle)
    for r in (0.026, 0.052):
        ring(r, 0.0055, (0.03, 0, 0.145), iron, rot=(0, math.pi / 2, 0), parent=cradle, segments=20)

    # The shield: a plate either side of the barrels, bent back, with the
    # team's colour on it.
    for s in (-1, 1):
        plate = empty("shield", (0.13, s * 0.165, 0.33), parent=root)
        plate.rotation_euler = (0, -0.34, s * 0.42)
        sb = MeshBuilder("shield")
        rim = [(0.0, -0.15), (0.17, -0.12), (0.2, 0.05), (0.14, 0.165), (0.0, 0.165)]
        inner = [(0.022, -0.115), (0.15, -0.092), (0.174, 0.042), (0.125, 0.138), (0.022, 0.138)]
        sb.loft([[(0.0, s * a, z) for a, z in rim], [(0.02, s * a, z) for a, z in rim]], olive)
        sb.loft([[(0.019, s * a, z) for a, z in inner], [(0.0255, s * a, z) for a, z in inner]], m["team"])
        for a, z in ((0.02, -0.12), (0.155, -0.098), (0.18, 0.048), (0.13, 0.148), (0.02, 0.148)):
            sb.tube([(0.018, s * a, z), (0.031, s * a, z)], 0.0095, m["steel"], sides=6)
        sb.tube([(0.0, s * 0.05, 0.0), (-0.15, s * 0.0, -0.05)], 0.011, iron, sides=6)
        sb.finish(parent=plate)


def anti_air_gun(gun=True):
    p = quarter_late.Lot(True)
    m = _mats()
    mdl.dirt_patch(1.0, 1.0, seed=93, mat=m["apron"])
    mb = MeshBuilder("gun_detail")
    # A ring of concrete cast in eight lifts, leaning back a little, sandbags
    # along the top of it.
    r_out, r_in, wall_h, segs = 0.9, 0.6, 0.27, 48
    gate = math.radians(238)
    half_gate = 0.3
    span = math.tau - 2 * half_gate
    pt = lambda r, a, z: (r * math.cos(a), r * math.sin(a), z)  # noqa: E731
    shades = [tint(m["concrete"], f) for f in (0.96, 1.0, 1.05)]
    for k in range(segs):
        a, b = (gate + half_gate + span * (k + j) / segs for j in (0, 1))
        panel = k * 8 // segs
        gap = 0.012 if (k + 1) * 8 // segs != panel or k == 0 else 0.0
        b2 = b - gap
        p.mesh.hexa(
            [pt(r_out, a, 0), pt(r_out, b2, 0), pt(r_in, b2, 0), pt(r_in, a, 0)]
            + [pt(r_out - 0.055, a, wall_h), pt(r_out - 0.055, b2, wall_h), pt(r_in, b2, wall_h), pt(r_in, a, wall_h)],
            shades[panel % 3],
        )
        p.mesh.hexa(
            [pt(r_out - 0.02, a, 0), pt(r_out - 0.02, b, 0), pt(r_in + 0.02, b, 0), pt(r_in + 0.02, a, 0)]
            + [pt(r_out - 0.075, a, wall_h - 0.01), pt(r_out - 0.075, b, wall_h - 0.01), pt(r_in + 0.02, b, wall_h - 0.01), pt(r_in + 0.02, a, wall_h - 0.01)],
            m["dark_concrete"],
        )
        # A stripe in the team colour round the outside, and the coping.
        lean = lambda z: r_out - 0.055 * z / wall_h  # noqa: E731
        p.mesh.hexa(
            [pt(lean(0.15) + 0.006, a, 0.15), pt(lean(0.15) + 0.006, b, 0.15), pt(lean(0.15) - 0.02, b, 0.15), pt(lean(0.15) - 0.02, a, 0.15)]
            + [pt(lean(0.205) + 0.006, a, 0.205), pt(lean(0.205) + 0.006, b, 0.205), pt(lean(0.205) - 0.02, b, 0.205), pt(lean(0.205) - 0.02, a, 0.205)],
            m["team"],
        )
        p.mesh.hexa(
            [pt(r_out - 0.03, a, wall_h), pt(r_out - 0.03, b, wall_h), pt(r_in - 0.02, b, wall_h), pt(r_in - 0.02, a, wall_h)]
            + [pt(r_out - 0.03, a, wall_h + 0.028), pt(r_out - 0.03, b, wall_h + 0.028), pt(r_in - 0.02, b, wall_h + 0.028), pt(r_in - 0.02, a, wall_h + 0.028)],
            tint(m["concrete"], 1.08),
        )
    for k in range(16):
        # The holes the shuttering left.
        a = gate + half_gate + span * (k + 0.5) / 16
        for z in (0.075,):
            hole = cylinder(0.011, 0.012, pt(r_out - 0.055 * z / wall_h, a, z), m["interior"], verts=8)
            hole.rotation_euler = (0, math.pi / 2, a)
    # Cheeks at the way in, striped.
    for s in (-1, 1):
        a = gate + s * (half_gate - 0.03)
        mid = (r_out + r_in) / 2 - 0.01
        cheek = box((r_out - r_in + 0.02, 0.085, wall_h + 0.05), pt(mid, a, (wall_h + 0.05) / 2), tint(m["concrete"], 1.04))
        cheek.rotation_euler = (0, 0, a)
        for k in range(4):
            bar = box((0.012, 0.087, (wall_h + 0.05) / 4), pt(mid + (r_out - r_in + 0.02) / 2, a, (wall_h + 0.05) * (k + 0.5) / 4), m["yellow"] if k % 2 else m["boot_top"], bevel=False)
            bar.rotation_euler = (0, 0, a)
    # Sandbags: three bags deep, three high, bonded, the top row set back.
    for r, rows, seed in ((0.815, 2, 1), (0.75, 3, 2), (0.69, 2, 3)):
        n = int(span * r / 0.09)
        pts = [pt(r, gate + half_gate + 0.05 + (span - 0.1) * k / n, 0)[:2] for k in range(n + 1)]
        mil.sandbags(m, pts, rows=rows, z0=wall_h + 0.03, thick=1, seed=seed)

    # The floor, a drum of concrete under the mount, slabs leading in.
    p.drum(0, 0, 0.004, r_in + 0.02, 0.022, "cobble", sides=44)
    p.drum(0, 0, 0.02, 0.47, 0.1, "concrete", sides=40)
    p.drum(0, 0, 0.1, 0.475, 0.024, "chalk", sides=40)
    for k in range(20):
        a, b = math.tau * k / 20, math.tau * (k + 0.5) / 20
        mb.hexa([pt(q, t, 0.121) for q, t in ((0.44, a), (0.44, b), (0.475, b), (0.475, a))] + [pt(q, t, 0.1265) for q, t in ((0.44, a), (0.44, b), (0.475, b), (0.475, a))], m["yellow"])
    for k, r in enumerate((0.66, 0.82, 0.96)):
        slab = box((0.14, 0.4 + 0.03 * k, 0.026), pt(r, gate, 0.018), tint(m["concrete"], 0.94 + 0.05 * k))
        slab.rotation_euler = (0, 0, gate)
    if gun:
        _quad(p, m)

    # Boxes of shells inside the wall and outside it, a searchlight, a lamp.
    for deg in (70, 100, 128):
        x, y, _ = pt(0.535, math.radians(deg), 0)
        mil.ammo_crate(m, x, y, 0.026, math.radians(deg + 90), length=0.18, width=0.1, height=0.1)
        if deg != 100:
            mil.ammo_crate(m, x, y, 0.127, math.radians(deg + 96), length=0.16, width=0.09)
    mil.crate_stack(m, 0.82, -0.68, rot=math.radians(20), layout=((0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1)), seed=9)
    x, y, _ = pt(0.75, math.radians(150), 0)
    mil.light_mast(m, x, y, h=0.86, turn=math.radians(-20), lamps=2)
    # Whose it is, over the back wall.
    x, y, _ = pt(0.76, math.radians(52), 0)
    modern.flagpole(m, x, y, h=1.12, w=0.34, fh=0.21)
    g = _Ground("anti_air_gun", "modern", "shared")
    for deg in (152, 186, 292, 338):
        x, y, _ = pt(0.985, math.radians(deg), 0)
        g.scatter(x, y, 0.085, 0.085, g.leaf, r=0.05)
    g.mesh.finish()
    mb.finish()
    p.finish()
    building_finish.finish(bpy.context.scene)


def airfield_busy():
    """The airfield with a squadron on each stand, for its portrait."""
    airfield()
    first.stand_squadrons(aircraft.Jet)


STUDY = {"airfield": (airfield, *BOUNDS), "anti_air_gun": (anti_air_gun, *GUN_BOUNDS), "airfield_busy": (airfield_busy, *BOUNDS)}
