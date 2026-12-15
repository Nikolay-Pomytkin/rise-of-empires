"""The Industrial era's workplaces (about 1850-1910), one look for every
culture: the farm, the lumber camp, the mine, the granary, the lumber mill
and the smelter. Brick and slate where they are built to last, tarred
boards and corrugated iron where they are not, cast iron and steam
everywhere. Team colour goes on doors, painted signs, gates, a reaper and a
pithead's wheels.

`render_all` renders each builder here under its building's name with the
era's key (`mine_industrial`), with the plain building's bounds unless
`TOPS` raises them. See `render_all.py`, "Eras".
"""

import math
import random

from mathutils import Euler, Matrix, Vector

import fields
import industrial as ind
import models as mdl
from kit import (
    MeshBuilder,
    Wall,
    box,
    cylinder,
    lumpy,
    masonry,
    paint,
    quoins,
    ring,
    sphere,
    tiled_gable,
    tint,
    variants,
)

# Heights of the looks that stand taller than the plain ones (`render_all`).
TOPS = {"mine": 1.76, "smelter": 1.98}
# Portrait framing where the look differs: look-at target and framed size.
PORTRAIT_FRAMING = {
    "farm": ((0.0, 0.0, 0.2), 3.9),
    "mine": ((0, 0, 0.72), 2.95),
    "smelter": ((0, 0, 0.8), 3.05),
    "lumber_camp": ((0, 0, 0.48), 2.5),
    "granary": ((0.0, 0.12, 0.55), 2.6),
    "lumber_mill": ((0, 0, 0.48), 2.55),
}


def mats():
    """The era's palette (`industrial.mats`) plus what works and yards are
    made of. Names are this module's own: `kit.paint` keeps one material
    per name."""
    m = ind.mats()
    m.update(
        {
            "tin": paint("indwrk_tin", (0.6, 0.62, 0.63), (0.42, 0.44, 0.46), scale=7, roughness=0.5, metallic=0.35),
            "rust": paint("indwrk_rust", (0.5, 0.27, 0.15), (0.32, 0.15, 0.08), scale=7, roughness=0.75),
            "brass": paint("indwrk_brass", (0.86, 0.66, 0.3), (0.62, 0.44, 0.16), scale=5, roughness=0.3, metallic=0.75),
            "steel": paint("indwrk_steel", (0.74, 0.76, 0.78), (0.52, 0.54, 0.57), scale=6, roughness=0.3, metallic=0.75),
            "plate": paint("indwrk_plate", (0.3, 0.3, 0.31), (0.17, 0.17, 0.18), scale=6, roughness=0.5, metallic=0.4),
            "firebrick": paint("indwrk_firebrick", (0.8, 0.66, 0.46), (0.6, 0.46, 0.3), scale=8),
            "slag": paint("indwrk_slag", (0.11, 0.12, 0.14), (0.05, 0.055, 0.065), scale=7, roughness=0.3),
            "cinder": paint("indwrk_cinder", (0.18, 0.165, 0.15), (0.1, 0.092, 0.085), scale=7),
            "coal": paint("indwrk_coal", (0.045, 0.043, 0.042), (0.02, 0.02, 0.02), scale=8, roughness=0.45),
            "ore": paint("indwrk_ore", (0.3, 0.14, 0.08), (0.17, 0.075, 0.045), scale=8),
            "bark": paint("indwrk_bark", (0.22, 0.15, 0.095), (0.12, 0.085, 0.055), scale=14),
            "sand": paint("indwrk_sand", (0.3, 0.25, 0.19), (0.19, 0.155, 0.12), scale=9),
            "hearth": paint("indwrk_hearth", (0.42, 0.38, 0.33), (0.27, 0.24, 0.21), scale=6),
            "sawn": paint("indwrk_sawn", (0.82, 0.66, 0.45), (0.64, 0.49, 0.31), scale=10),
            "seasoned": paint("indwrk_seasoned", (0.6, 0.54, 0.45), (0.43, 0.38, 0.31), scale=10),
            "tarred": paint("indwrk_tarred", (0.16, 0.14, 0.13), (0.09, 0.08, 0.07), scale=10),
            "concrete": paint("indwrk_concrete", (0.7, 0.68, 0.64), (0.55, 0.53, 0.5), scale=6),
            "belt": paint("indwrk_belt", (0.16, 0.09, 0.05), (0.09, 0.05, 0.03), scale=12, roughness=0.55),
            "shale": paint("indwrk_shale", (0.14, 0.135, 0.13), (0.075, 0.072, 0.07), scale=8),
            "stone_heap": paint("indwrk_stone_heap", (0.42, 0.4, 0.37), (0.28, 0.27, 0.25), scale=8),
        }
    )
    return m


# Pieces ------------------------------------------------------------------------


def _bar(mb, a, b, r, mat, sides=4):
    """A rod or girder from a to b, added to a MeshBuilder."""
    mb.tube([Vector(a), Vector(b)], r, mat, sides=sides, smooth=False)


def _obox(mb, center, size, mat, matrix):
    """A box of `size` at `center`, turned by a 3x3 matrix."""
    c = Vector(center)
    hx, hy, hz = (s / 2.0 for s in size)
    corners = [(-hx, -hy, -hz), (hx, -hy, -hz), (hx, hy, -hz), (-hx, hy, -hz)]
    pts = [c + matrix @ Vector(p) for p in corners] + [c + matrix @ Vector((p[0], p[1], hz)) for p in corners]
    mb.hexa(pts, mat)


def _strip(mb, a, b, w, t, mat, up=(0.0, 0.0, 1.0)):
    """A flat strip (a belt, a board) from a to b, `w` wide across `up`'s
    side and `t` thick."""
    a, b = Vector(a), Vector(b)
    x = (b - a).normalized()
    y = Vector(up).cross(x)
    if y.length < 1e-6:
        y = Vector((0.0, 1.0, 0.0))
    y.normalize()
    z = x.cross(y)
    _obox(mb, (a + b) / 2, ((b - a).length, w, t), mat, Matrix((x, y, z)).transposed())


def _wheel(m, center, r, width=0.03, spokes=4, rim="iron", spoke="iron", axis="y", parent=None, hub=None):
    """A spoked wheel turning about Y (standing in the X-Z plane) or X:
    a tyre, 2 x `spokes` spokes and a hub."""
    rot = (math.pi / 2, 0, 0) if axis == "y" else (0, math.pi / 2, 0)
    tyre = ring(r - 0.009, 0.01, center, m[rim], rot=rot, parent=parent, segments=22)
    tyre.scale = (1.0, 1.0, max(1.0, width / 0.02))
    for k in range(spokes):
        a = math.pi * k / spokes + 0.2
        srot = (0, a, 0) if axis == "y" else (a, 0, 0)
        box((0.009, 0.009, 2 * (r - 0.012)), center, m[spoke], rot=srot, parent=parent, bevel=False)
    cylinder(hub or min(0.03, r * 0.28), width + 0.02, center, m["cast_iron"], verts=10, rot=rot, parent=parent)


def _tin_slope(mb, e0, e1, r0, mats_, sheet=0.26, pitch=0.042, amp=0.009, t=0.006, seed=0):
    """Corrugated iron sheets laid over a slope: eave edge e0 -> e1, up to
    the top edge from r0 (the slope's corner above e0). Sheets overlap a
    little and differ in weathering."""
    rng = random.Random(seed)
    e0, e1, r0 = Vector(e0), Vector(e1), Vector(r0)
    u = e1 - e0
    width = u.length
    u.normalize()
    v = r0 - e0
    n = u.cross(v).normalized()
    if n.z < 0:
        n = -n
    count = max(1, round(width / sheet))
    sw = width / count
    for k in range(count):
        mat = rng.choice(mats_)
        u0, u1 = max(0.0, k * sw - 0.006), min(width, (k + 1) * sw + 0.006)
        steps = max(4, int((u1 - u0) / (pitch / 6)))
        lift = 0.003 * (k % 2)
        top, bottom = [], []
        for i in range(steps + 1):
            uu = u0 + (u1 - u0) * i / steps
            off = amp * 0.5 * (1.0 + math.sin(math.tau * uu / pitch)) + lift
            top.append(u * uu + n * (off + t))
            bottom.append(u * uu + n * off)
        prof = top + list(reversed(bottom))
        mb.loft([[e0 + p for p in prof], [e0 + v + p for p in prof]], mat)


def _tin_mats(m):
    return [m["tin"], tint(m["tin"], 0.9), tint(m["tin"], 1.06, warm=0.03), tint(m["tin"], 0.82, warm=0.12)]


def _tin_gable(m, x0, x1, y0, y1, z, rise, overhang=0.07, seed=0):
    """A corrugated iron gable roof over x0..x1, y0..y1 from eaves at `z`,
    its ridge along X with a rolled ridge cap."""
    yc = (y0 + y1) / 2
    xa, xb = x0 - overhang, x1 + overhang
    run = (y1 - y0) / 2
    drop = rise * overhang / run
    za = z - drop
    mb = MeshBuilder("tin_roof")
    tins = _tin_mats(m)
    _tin_slope(mb, (xa, y0 - overhang, za), (xb, y0 - overhang, za), (xa, yc, z + rise), tins, seed=seed)
    _tin_slope(mb, (xb, y1 + overhang, za), (xa, y1 + overhang, za), (xb, yc, z + rise), tins, seed=seed + 1)
    mb.tube([(xa - 0.01, yc, z + rise + 0.012), (xb + 0.01, yc, z + rise + 0.012)], 0.02, m["tin"], sides=8)
    mb.finish()


def _tin_lean_to(m, x0, x1, y_low, y_high, z_low, z_high, overhang=0.06, seed=0):
    """A corrugated iron roof falling from y_high (at z_high) to y_low."""
    d = Vector((0.0, y_low - y_high, z_low - z_high)).normalized()
    lo = Vector((0.0, y_low, z_low)) + d * overhang
    hi = Vector((0.0, y_high, z_high)) - d * 0.02
    mb = MeshBuilder("tin_lean_to")
    _tin_slope(mb, (x0 - overhang, lo.y, lo.z), (x1 + overhang, lo.y, lo.z), (x0 - overhang, hi.y, hi.z), _tin_mats(m), seed=seed)
    mb.finish()


def _boards(m, wall, u0, u1, z0, z1, mat="tarred", board=0.065):
    """Weatherboarding: lapped horizontal boards, each a little proud of the
    one above."""
    mb = MeshBuilder("boards")
    shades = variants(m[mat], 0.08)
    rows = max(1, round((z1 - z0) / board))
    bh = (z1 - z0) / rows
    for r in range(rows):
        wall.mbox(mb, (u0 + u1) / 2, z0 + bh * (r + 0.5), u1 - u0, bh - 0.006, 0.014 + 0.006 * (r % 2), shades[r % len(shades)])
    mb.finish()


def _brick_gable(m, wall, uc, half, z0, rise, seed=0, holes=()):
    """Brick courses up a gable end: half-width `half` at z0, narrowing to
    nothing at the ridge `rise` above (the roof's overhang hides the steps)."""
    rows = max(1, int(rise / 0.055))
    bh = rise / rows
    for r in range(rows):
        za = z0 + r * bh
        hw = half * (1.0 - (r + 1) / rows) + 0.03
        if hw < 0.05:
            continue
        masonry(wall, uc - hw, uc + hw, za, za + bh, m["brick"], block=(0.13, bh), proud=0.008, gap=0.011, holes=holes, seed=seed + r, shade=0.12, rough=0.08)


def _doors(m, wall, u, z0, w, h, frame="dressing", leaves=2, arch=False, open_=False, frame_w=0.045):
    """Ledged and braced doors painted in the team colour, in a stone frame
    with iron hinges. `open_` folds them back flat against the wall."""
    wall.box(u, z0 + h / 2, w + 0.01, h, 0.02, m["window"], out=-0.014, bevel=False)
    lw = w / leaves
    for i in range(leaves):
        uu = u - w / 2 + lw * (i + 0.5)
        if open_:
            side = -1 if uu < u else 1
            uu = u + side * (w / 2 + 0.05 + lw / 2)
        wall.box(uu, z0 + h / 2, lw - 0.012, h - 0.01, 0.026, m["team"], out=-0.006 if not open_ else 0.004)
        out = 0.018 if not open_ else 0.028
        for zz in (0.18, 0.82):
            wall.box(uu, z0 + h * zz, lw - 0.03, 0.034, 0.012, m["team"], out=out)
        ln = math.hypot(lw - 0.04, h * 0.64)
        tilt = math.atan2(h * 0.64, lw - 0.04) * (1 if i % 2 == 0 else -1)
        wall.box(uu, z0 + h / 2, ln, 0.026, 0.01, m["team"], out=out, tilt=tilt)
        for zz in (0.18, 0.82):
            hinge = uu - (lw / 2 - 0.05) * (1 if i == 0 else -1)
            wall.box(hinge, z0 + h * zz, 0.08, 0.014, 0.008, m["cast_iron"], out=out + 0.01, bevel=False)
    f = frame_w
    fm = m[frame]
    for s in (-1, 1):
        wall.box(u + s * (w / 2 + f / 2), z0 + h / 2, f, h, 0.05, fm)
    if arch:
        mdl._arch(wall, u, z0 + h, w / 2, w / 2 + f, 0.05, fm)
        mdl._arch(wall, u, z0 + h, 0.003, w / 2, 0.02, m["window"], out=-0.014)
    else:
        wall.box(u, z0 + h + 0.035, w + 2 * f + 0.06, 0.07, 0.055, fm)


def _barred(m, wall, u, z, w=0.13, h=0.18):
    """A small warehouse window: dark panes behind iron bars, under a
    segmental arch of dark brick on end, on a thin stone sill."""
    wall.box(u, z, w, h, 0.02, m["glass"], out=-0.014, bevel=False)
    for k in range(4):
        wall.box(u - w / 2 + w * (k + 0.5) / 4, z, 0.01, h, 0.012, m["cast_iron"], out=-0.004, bevel=False)
    arch = tint(m["brick"], 0.62)
    for k in range(5):
        du = (k - 2) * (w + 0.04) / 5
        wall.box(u + du, z + h / 2 + 0.03 - 0.006 * abs(k - 2), (w + 0.04) / 5 - 0.008, 0.055, 0.016, arch)
    wall.box(u, z - h / 2 - 0.016, w + 0.05, 0.025, 0.045, m["dressing"])


def _sign(m, wall, u, z, w, h=0.08, out=0.03):
    """A painted signboard in the team colour, in a pale moulded frame."""
    wall.box(u, z, w, h, 0.016, m["team"], out=out)
    for dz in (-h / 2, h / 2):
        wall.box(u, z + dz, w + 0.02, 0.014, 0.024, m["frame"], out=out)
    for du in (-w / 2, w / 2):
        wall.box(u + du, z, 0.014, h + 0.02, 0.024, m["frame"], out=out)


def _pattress(m, wall, u, z, out=0.0):
    """A round iron tie-plate where a floor's tie rod comes through."""
    cylinder(0.022, 0.012, wall.pt(u, z, out + 0.006), m["cast_iron"], verts=10, rot=mdl._disc_rot(wall))


def _tall_stack(m, x, y, z0, z1, w=0.2, seed=0, bands=()):
    """A square brick chimney stack with stone bands, a corbelled cap and a
    soot-blackened top."""
    box((w, w, z1 - z0), (x, y, (z0 + z1) / 2), tint(m["brick"], 0.7))
    for side, plane, a, b in (("-y", y - w / 2, x - w / 2, x + w / 2), ("-x", x - w / 2, y - w / 2, y + w / 2)):
        ind.brickwork(m, Wall(side, plane), a, b, z0, z1 - 0.18, seed=seed)
    for z in bands:
        box((w + 0.03, w + 0.03, 0.035), (x, y, z), m["dressing"])
    box((w + 0.012, w + 0.012, 0.12), (x, y, z1 - 0.15), m["soot"])
    box((w + 0.05, w + 0.05, 0.045), (x, y, z1 - 0.068), tint(m["soot"], 1.2))
    box((w + 0.08, w + 0.08, 0.045), (x, y, z1 - 0.022), m["soot"])
    box((w - 0.06, w - 0.06, 0.02), (x, y, z1 + 0.002), m["window"], bevel=False)


def _plank_stack(m, x, y, length, width, layers, mat="sawn", along="x", stickers=True, seed=0):
    """Sawn boards stacked on bearers, with thin stickers across between the
    layers to let the air through as they season. Returns the top's
    height."""
    rng = random.Random(seed)
    shades = variants(m[mat], 0.1)
    mb = MeshBuilder("planks")

    def put(a, b, z, sa, sb, sz, mt):
        if along == "x":
            mb.box((x + a, y + b, z), (sa, sb, sz), mt)
        else:
            mb.box((x + b, y + a, z), (sb, sa, sz), mt)

    for a in (-length * 0.38, 0.0, length * 0.38):
        put(a, 0.0, 0.025, 0.06, width + 0.06, 0.05, m["timber"])
    z = 0.05
    n = max(2, int(width / 0.09))
    bw = width / n
    for level in range(layers):
        for i in range(n):
            b = -width / 2 + bw * (i + 0.5)
            put(rng.uniform(-0.025, 0.025), b, z + 0.015, length + rng.uniform(-0.05, 0.03), bw - 0.012, 0.03, rng.choice(shades))
        z += 0.03
        if stickers and level < layers - 1:
            for a in (-length * 0.38, 0.0, length * 0.38):
                put(a, 0.0, z + 0.008, 0.022, width + 0.02, 0.016, m["timber"])
            z += 0.016
    mb.finish()
    return z


def _heap(mat, x, y, r, h, seed, chunks=0, chunk_mat=None, lump=0.035):
    """A tipped heap of something loose: a rough mound covered in broken
    lumps, and a few more rolled off its foot."""
    heap = sphere(r, (x, y, 0.0), mat, scale=(1.0, 0.9, h / r), subdiv=3, smooth=False)
    lumpy(heap, strength=r * 0.16, size=r * 0.3, seed=seed)
    rng = random.Random(seed)
    shades = variants(mat, 0.14)
    mb = MeshBuilder("lumps")
    count = int(26 * (r / 0.2) ** 2) + 6
    for k in range(count + chunks):
        a = rng.uniform(0, math.tau)
        if k < count:
            t = math.sqrt(rng.uniform(0.0, 0.85))
            z = h * math.sqrt(max(0.0, 1.0 - t * t)) * 0.92
        else:
            t, z = rng.uniform(1.0, 1.25), 0.012
        s = lump * rng.uniform(0.6, 1.4)
        rot = Euler((rng.uniform(0, 3), rng.uniform(0, 3), rng.uniform(0, 3))).to_matrix()
        c = (x + r * t * math.cos(a), y + r * t * math.sin(a) * 0.9, z)
        _obox(mb, c, (s, s * rng.uniform(0.6, 1.0), s * rng.uniform(0.5, 0.9)), rng.choice(shades) if k < count or chunk_mat is None else chunk_mat, rot)
    mb.finish()


def _railing_at(m, mb, a, b, z, h=0.12, posts=None):
    """Iron handrails from a to b standing on a deck at height z."""
    a, b = Vector(a), Vector(b)
    n = posts or max(2, int((b - a).length / 0.14))
    for k in range(n + 1):
        p = a.lerp(b, k / n)
        _bar(mb, (p.x, p.y, z), (p.x, p.y, z + h), 0.006, m["cast_iron"])
    for zz in (z + h * 0.5, z + h):
        _bar(mb, (a.x, a.y, zz), (b.x, b.y, zz), 0.006, m["cast_iron"])


def _flag(m, x, y, z, pole=0.42, w=0.3, h=0.18):
    """An iron flagstaff with a team flag flying toward +Y."""
    cylinder(0.014, pole, (x, y, z + pole / 2), m["cast_iron"], verts=8)
    sphere(0.024, (x, y, z + pole + 0.015), m["brass"], subdiv=1)
    fz = z + pole - h / 2 - 0.03
    cloth = box((0.02, w, h), (x, y + 0.012 + w / 2, fz), m["team"])
    cloth["wind_panel"] = (0., -w / 2, h / 2, 0., w / 2, h / 2, h)


def _barrow(m, x, y, rot=0.0, load=None, seed=0):
    """An iron wheelbarrow, its legs on the ground and handles back."""
    root = mdl._root(x, y, 0.0, rot)
    mb = MeshBuilder("barrow")
    mb.loft(
        [
            [(-0.08, -0.07, 0.1), (0.06, -0.06, 0.08), (0.06, 0.06, 0.08), (-0.08, 0.07, 0.1)],
            [(-0.11, -0.09, 0.2), (0.12, -0.08, 0.2), (0.12, 0.08, 0.2), (-0.11, 0.09, 0.2)],
        ],
        m["plate"],
    )
    for s in (-1, 1):
        _bar(mb, (0.15, s * 0.04, 0.07), (-0.32, s * 0.09, 0.2), 0.01, m["timber"])
        _bar(mb, (-0.08, s * 0.07, 0.1), (-0.1, s * 0.07, 0.0), 0.008, m["cast_iron"])
    mb.finish(parent=root)
    _wheel(m, (0.17, 0.0, 0.07), 0.07, width=0.02, spokes=3, parent=root)
    if load is not None:
        lump = sphere(0.1, (0.0, 0.0, 0.19), load, scale=(1.1, 0.8, 0.45), subdiv=2, parent=root)
        lumpy(lump, strength=0.02, size=0.04, seed=seed)
    return root


# Farm --------------------------------------------------------------------------
#
# The field grows exactly as the plain European farm's (fields.wheat_field,
# the same rows, seed and stooks), so its stages swap in place under the
# citizens working it. Only two corners are left bare: the back one for a
# hand pump and trough, the front one for a parked machine. The client
# draws a farm under everything that stands, so all of it stays about
# knee-high, but for the signpost at the front corner, nearest the camera.

_STOOKS = ((-0.85, -0.7), (0.05, 0.05), (0.95, 0.8), (-0.2, 1.05), (1.05, -0.3), (-1.05, 0.0), (0.4, -0.55), (0.6, 0.35))
# Bare corners (x0, x1, y0, y1), clear of the two workers' spots (sim
# work_spot: about (-1.0, 0.65) and (0.55, -1.0)) and of the stooks.
_PUMP_PLOT = (0.94, 1.42, 0.98, 1.42)
_MACHINE_PLOT = (-1.42, -0.72, -1.42, -0.88)


class _Unsown:
    """Takes a plant's parts and keeps none: a plant on a bare plot still
    draws its random numbers, so every other plant grows as on the plain
    farm."""

    def tube(self, *args, **kwargs):
        pass

    blade = spindle = bead = tube


def _wheat_field(stage, h, soil, bare):
    grow = fields.wheat
    unsown = _Unsown()

    def wheat(plants, rng, base, st):
        skip = any(x0 <= base.x <= x1 and y0 <= base.y <= y1 for x0, x1, y0, y1 in bare)
        grow(unsown if skip else plants, rng, base, st)

    fields.wheat = wheat
    try:
        fields.wheat_field(stage, -h + 0.12, h - 0.12, -h + 0.16, h - 0.14, seed=11, soil=soil, stooks=_STOOKS)
    finally:
        fields.wheat = grow


def _estate_fence(m, mb, a, b, h=0.3, bars=4, spacing=0.26):
    """Continuous bar fencing: flat iron uprights with round bars run
    through them."""
    ax, ay = a
    bx, by = b
    ln = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    n = max(1, round(ln / spacing))
    for k in range(n + 1):
        t = k / n
        x, y = ax + (bx - ax) * t, ay + (by - ay) * t
        mb.box((x, y, h / 2 + 0.005), (0.022, 0.011, h + 0.01), m["cast_iron"], rot=(0, 0, ang))
    for j in range(bars):
        z = 0.06 + (h - 0.07) * j / (bars - 1)
        r = 0.007 if j < bars - 1 else 0.009
        _bar(mb, (ax, ay, z), (bx, by, z), r, m["cast_iron"], sides=6)


def _fence_post(m, mb, x, y, h=0.31):
    mb.box((x, y, h / 2), (0.034, 0.034, h), m["cast_iron"])
    mb.box((x, y, h + 0.008), (0.046, 0.046, 0.016), m["cast_iron"])


def _gate_leaf(m, x, y, w, rot, h=0.22):
    """One leaf of an iron field gate painted in the team colour, hung at
    (x, y) and reaching `w` along its heading."""
    root = mdl._root(x, y, 0.0, rot)
    mb = MeshBuilder("gate")
    t = m["team"]
    mb.box((0.015, 0, 0.03 + h / 2), (0.026, 0.026, h), t)
    mb.box((w - 0.012, 0, 0.03 + h / 2), (0.02, 0.02, h - 0.02), t)
    for z in (0.05, 0.11, 0.17):
        mb.box((w / 2, 0, z + 0.01), (w, 0.012, 0.014), t)
    mb.box((w / 2, 0, h + 0.03), (w + 0.01, 0.02, 0.022), t)
    ln = math.hypot(w - 0.03, h - 0.06)
    _obox(mb, (w / 2, 0, 0.03 + h / 2), (ln, 0.01, 0.014), t, Matrix.Rotation(-math.atan2(h - 0.06, w - 0.03), 3, "Y"))
    for z in (0.08, h - 0.02):  # hinge straps
        mb.box((0.03, 0, z), (0.05, 0.03, 0.014), m["cast_iron"])
    mb.finish(parent=root)


def _gate_pier(m, x, y, h=0.24):
    """A dressed-stone gate pier with a capping stone and a ball."""
    stone = tint(m["dressing"], 0.78)
    box((0.1, 0.1, h), (x, y, h / 2), stone)
    box((0.13, 0.13, 0.025), (x, y, h + 0.0125), tint(m["dressing"], 0.7))
    sphere(0.03, (x, y, h + 0.052), stone, subdiv=2)


def _hand_pump(m, x, y):
    """A cast-iron hand pump on a stone slab, its handle down and its spout
    over a stone trough, with milk churns by it. Everything knee-high."""
    box((0.2, 0.2, 0.04), (x, y, 0.02), tint(m["dressing"], 0.72))
    cylinder(0.032, 0.22, (x, y, 0.15), m["cast_iron"], verts=12)
    ring(0.034, 0.006, (x, y, 0.1), m["cast_iron"], segments=12)
    sphere(0.036, (x, y, 0.27), m["cast_iron"], scale=(1, 1, 0.7), subdiv=1)
    sphere(0.012, (x, y, 0.3), m["brass"], subdiv=1)
    mb = MeshBuilder("pump_handle")
    mb.tube([Vector((x, y + 0.02, 0.25)), Vector((x, y + 0.12, 0.24)), Vector((x, y + 0.2, 0.17))], 0.008, m["cast_iron"], sides=5)
    _bar(mb, (x - 0.02, y, 0.2), (x - 0.11, y, 0.18), 0.012, m["cast_iron"], sides=6)  # the spout
    mb.finish()
    tx = x - 0.17
    trough = tint(m["dressing"], 0.7)
    box((0.13, 0.3, 0.1), (tx, y, 0.05), trough)
    box((0.09, 0.26, 0.01), (tx, y, 0.096), m["water"], bevel=False)
    for k, (cx, cy) in enumerate(((x + 0.06, y - 0.16), (x + 0.13, y - 0.11))):
        cylinder(0.04, 0.1, (cx, cy, 0.05), m["steel"], verts=12, radius_top=0.034)
        cylinder(0.02, 0.03, (cx, cy, 0.115), m["steel"], verts=10)
        cylinder(0.026, 0.012, (cx, cy, 0.134), m["steel"], verts=10)


def _signpost(m, x, y, h=0.62):
    """An iron post at the field's front corner with the farm's painted
    sign, in the team colour, turned to the road."""
    cylinder(0.016, h, (x, y, h / 2), m["cast_iron"], verts=8)
    sphere(0.022, (x, y, h + 0.01), m["cast_iron"], subdiv=1)
    turn = (0, 0, -math.pi / 4)
    box((0.3, 0.014, 0.16), (x, y, h - 0.13), m["team"], rot=turn)
    box((0.32, 0.01, 0.18), (x + 0.004, y + 0.004, h - 0.13), m["frame"], rot=turn)
    box((0.34, 0.016, 0.02), (x, y, h - 0.04), m["cast_iron"], rot=turn)  # the bar it hangs from


def _reaper(m, x, y, rot=0.0, s=0.9):
    """A horse-drawn reaper, unhitched: a big drive wheel under a team-
    painted frame, the cutter bar and slatted platform to one side with a
    grain wheel at its end, the reel above them, a sprung iron seat, and
    the pole resting on the ground. Built heading +X, platform toward -Y,
    at scale `s`."""
    root = mdl._root(x, y, 0.0, rot)
    root.scale = (s, s, s)
    t = m["team"]
    _wheel(m, (0.0, 0.03, 0.13), 0.13, width=0.04, spokes=5, parent=root, hub=0.032)
    fr = MeshBuilder("reaper_frame")
    fr.box((0.0, -0.035, 0.2), (0.36, 0.035, 0.04), t)
    fr.box((0.13, -0.1, 0.19), (0.035, 0.17, 0.035), t)
    fr.box((-0.12, -0.08, 0.19), (0.035, 0.12, 0.035), t)
    fr.box((0.03, -0.04, 0.15), (0.12, 0.05, 0.08), m["cast_iron"])  # gear case
    # Platform: slats on two bearers, the cutter bar along its front.
    for k in range(6):
        fr.box((0.07 - 0.0, -0.13 - k * 0.05, 0.055), (0.26, 0.04, 0.012), m["sawn"])
    for xx in (-0.04, 0.18):
        fr.box((xx, -0.27, 0.042), (0.025, 0.32, 0.02), m["timber"])
    fr.box((0.21, -0.27, 0.04), (0.03, 0.34, 0.014), m["steel"])
    for k in range(12):
        fr.box((0.245, -0.11 - k * 0.028, 0.038), (0.05, 0.008, 0.01), m["steel"])
    fr.box((0.24, -0.45, 0.05), (0.08, 0.03, 0.05), t)  # divider
    # Reel posts and the reel: arms at each end joined by bats.
    _bar(fr, (0.1, -0.05, 0.2), (0.1, -0.12, 0.27), 0.01, t)
    _bar(fr, (0.1, -0.12, 0.27), (0.1, -0.42, 0.27), 0.008, m["timber"])
    rr = 0.11
    for k in range(5):
        a = math.tau * k / 5 + 0.4
        dx, dz = rr * math.cos(a), rr * math.sin(a)
        for yy in (-0.15, -0.4):
            _bar(fr, (0.1, yy, 0.27), (0.1 + dx, yy, 0.27 + dz), 0.007, t)
        fr.box((0.1 + dx, -0.275, 0.27 + dz), (0.03, 0.3, 0.014), t)
    # The seat on its spring.
    fr.tube([Vector((-0.08, -0.04, 0.2)), Vector((-0.17, -0.03, 0.27)), Vector((-0.25, -0.03, 0.33))], 0.008, m["cast_iron"], sides=5)
    # The pole, resting on the ground, and a singletree beside it.
    _bar(fr, (0.17, -0.04, 0.19), (0.42, -0.04, 0.02), 0.014, m["timber"], sides=6)
    fr.box((0.4, 0.03, 0.012), (0.03, 0.22, 0.02), m["timber"], rot=(0, 0, 0.4))
    fr.finish(parent=root)
    cylinder(0.05, 0.016, (-0.26, -0.03, 0.34), m["cast_iron"], verts=14, radius_top=0.056, parent=root)
    _wheel(m, (0.07, -0.46, 0.06), 0.06, width=0.02, spokes=3, parent=root)


def _seed_drill(m, x, y, rot=0.0, s=0.9):
    """A horse-drawn seed drill, unhitched: a team-painted hopper between two
    wheels, its seed tubes running down to the coulters, and the pole on the
    ground. Built heading +X, its width along -Y, at scale `s`."""
    root = mdl._root(x, y, 0.0, rot)
    root.scale = (s, s, s)
    t = m["team"]
    for yy in (0.05, -0.45):
        _wheel(m, (0.0, yy, 0.12), 0.12, width=0.025, spokes=5, parent=root)
    dr = MeshBuilder("drill")
    _bar(dr, (0.0, 0.07, 0.12), (0.0, -0.47, 0.12), 0.012, m["cast_iron"], sides=6)
    dr.loft(
        [
            [(-0.04, -0.03, 0.19), (0.04, -0.03, 0.19), (0.04, -0.37, 0.19), (-0.04, -0.37, 0.19)],
            [(-0.075, -0.02, 0.3), (0.075, -0.02, 0.3), (0.075, -0.38, 0.3), (-0.075, -0.38, 0.3)],
        ],
        t,
    )
    dr.box((0.0, -0.2, 0.31), (0.165, 0.38, 0.018), t)  # the lid
    for yy in (-0.02, -0.38):
        dr.box((0.0, yy, 0.22), (0.03, 0.02, 0.2), t)
    for k in range(7):
        yy = -0.04 - k * 0.053
        dr.tube([Vector((-0.02, yy, 0.19)), Vector((-0.07, yy, 0.1)), Vector((-0.13, yy, 0.03))], 0.007, m["tin"], sides=5)
        dr.box((-0.14, yy, 0.025), (0.05, 0.012, 0.05), m["steel"])
    _bar(dr, (0.06, -0.2, 0.18), (0.42, -0.2, 0.02), 0.014, m["timber"], sides=6)
    dr.finish(parent=root)


def farm(stage="ripe"):
    """The plain farm's wheat field at one stage of its season, in iron
    estate fencing with team-painted gates between low stone piers, a hand
    pump and trough in the back corner, the farm's team sign on a post at
    the front corner, and a horse-drawn machine parked beside it: a seed
    drill while the field is sown, a reaper from when the wheat is up."""
    m = mats()
    h = mdl.FARM_HALF
    mdl.dirt_patch(h, h, seed=11)
    box((2 * h - 0.1, 2 * h - 0.1, 0.04), (0, 0, 0.02), m["soil"])
    soil = fields.soil_material("field_soil", (0.25, 0.18, 0.11), (0.13, 0.09, 0.055))
    if stage == fields.PIGS:
        fields.pig_pen(-h + 0.12, h - 0.12, -h + 0.16, h - 0.14, seed=11, clear=(_PUMP_PLOT, _MACHINE_PLOT))
    else:
        _wheat_field(stage, h, soil, (_PUMP_PLOT, _MACHINE_PLOT))

    # The fence, with an opening at the front for the gates.
    e = h - 0.05
    fence = MeshBuilder("fence")
    _estate_fence(m, fence, (-e, -e), (-e, e))
    _estate_fence(m, fence, (-e, e), (e, e))
    _estate_fence(m, fence, (e, e), (e, -e))
    _estate_fence(m, fence, (-e, -e), (-0.33, -e))
    _estate_fence(m, fence, (0.33, -e), (e, -e))
    for cx, cy in ((-e, -e), (e, -e), (e, e), (-e, e)):
        _fence_post(m, fence, cx, cy)
    fence.finish()
    for s in (-1, 1):
        _gate_pier(m, s * 0.28, -e)
    _gate_leaf(m, -0.225, -e, 0.215, -0.3)
    _gate_leaf(m, 0.225, -e, 0.215, math.pi)

    _hand_pump(m, 1.24, 1.2)
    _signpost(m, -e + 0.09, -e + 0.09)
    if stage == fields.PIGS:
        # Feed for the pigs, in sacks by the gate.
        for k, (sx, sy) in enumerate(((-1.2, -1.1), (-1.05, -1.2), (-1.18, -0.95))):
            mdl._sack(m, sx, sy, rot=0.4 + k * 0.7, r=0.075)
    elif stage in ("tilled", "sprouting"):
        _seed_drill(m, -1.16, -0.93)
        mdl._sack(m, -0.82, -1.32, rot=0.4, r=0.07)
        mdl._sack(m, -0.95, -1.34, rot=1.1, r=0.065)
    else:
        _reaper(m, -1.14, -0.93)


# Lumber camp ---------------------------------------------------------------------


def _portable_engine(m, x, y, rot=0.0):
    """A portable steam engine on four wheels: a boiler in team-painted
    lagging with brass bands, the firebox at the back with its door aglow,
    a tall chimney on the smokebox, the cylinder and crankshaft on top, a
    governor, and the flywheel on the -Y side. Built with the firebox
    toward -X."""
    root = mdl._root(x, y, 0.0, rot)
    zc = 0.36
    cylinder(0.1, 0.44, (0.0, 0.0, zc), m["plate"], verts=20, rot=(0, math.pi / 2, 0), parent=root)
    for k in range(5):  # lagging strakes
        cylinder(0.106, 0.072, (-0.16 + k * 0.08, 0.0, zc), m["team"], verts=20, rot=(0, math.pi / 2, 0), parent=root)
    for xx in (-0.2, -0.12, -0.04, 0.04, 0.12, 0.2):
        ring(0.107, 0.006, (xx, 0.0, zc), m["brass"], rot=(0, math.pi / 2, 0), parent=root, segments=20)
    # Smokebox and chimney.
    cylinder(0.112, 0.1, (0.27, 0.0, zc), m["cast_iron"], verts=20, rot=(0, math.pi / 2, 0), parent=root)
    cylinder(0.09, 0.02, (0.325, 0.0, zc), m["cast_iron"], verts=20, rot=(0, math.pi / 2, 0), parent=root)
    box((0.012, 0.02, 0.012), (0.34, 0.0, zc), m["brass"], parent=root)
    cylinder(0.034, 0.66, (0.27, 0.0, 0.76), m["cast_iron"], verts=12, parent=root)
    cylinder(0.034, 0.07, (0.27, 0.0, 1.11), m["cast_iron"], verts=12, radius_top=0.05, parent=root)
    ring(0.05, 0.008, (0.27, 0.0, 1.145), m["brass"], parent=root, segments=14)
    cylinder(0.04, 0.012, (0.27, 0.0, 1.146), m["soot"], verts=12, parent=root)
    # Firebox, its door and the glow of the fire under it.
    box((0.18, 0.22, 0.32), (-0.29, 0.0, 0.33), m["plate"], parent=root)
    box((0.2, 0.24, 0.03), (-0.29, 0.0, 0.5), m["cast_iron"], parent=root)
    box((0.012, 0.1, 0.08), (-0.385, 0.0, 0.33), m["cast_iron"], parent=root)
    box((0.006, 0.07, 0.016), (-0.393, 0.0, 0.31), m["lit"], parent=root, bevel=False)
    glow, hot = mdl._glow()
    box((0.006, 0.16, 0.025), (-0.386, 0.0, 0.2), glow, parent=root, bevel=False)
    box((0.07, 0.24, 0.025), (-0.43, 0.0, 0.2), m["plate"], parent=root)  # footplate
    # Whistle and safety valve on the firebox.
    cylinder(0.012, 0.07, (-0.29, 0.06, 0.55), m["brass"], verts=8, parent=root)
    sphere(0.016, (-0.29, 0.06, 0.6), m["brass"], subdiv=1, parent=root)
    cylinder(0.018, 0.05, (-0.25, -0.05, 0.54), m["brass"], verts=8, parent=root)
    # Cylinder, guides and crankshaft on top; the governor between them.
    cylinder(0.042, 0.15, (0.1, 0.0, 0.5), m["plate"], verts=14, rot=(0, math.pi / 2, 0), parent=root)
    for xx in (0.025, 0.175):
        cylinder(0.05, 0.015, (xx, 0.0, 0.5), m["cast_iron"], verts=14, rot=(0, math.pi / 2, 0), parent=root)
    box((0.06, 0.08, 0.06), (0.1, 0.0, 0.45), m["cast_iron"], parent=root)
    for s in (-1, 1):
        box((0.2, 0.012, 0.012), (-0.06, s * 0.03, 0.5), m["steel"], parent=root, bevel=False)
    for s in (-1, 1):
        box((0.04, 0.03, 0.1), (-0.2, s * 0.08, 0.5), m["cast_iron"], parent=root)
    cylinder(0.014, 0.42, (-0.2, -0.09, 0.53), m["steel"], verts=8, rot=(math.pi / 2, 0, 0), parent=root)
    cylinder(0.008, 0.1, (-0.04, 0.05, 0.53), m["brass"], verts=6, parent=root)
    for s in (-1, 1):
        sphere(0.016, (-0.04 + s * 0.03, 0.05, 0.56), m["brass"], subdiv=1, parent=root)
    # The flywheel.
    fw = (-0.2, -0.28, 0.53)
    ring(0.14, 0.02, fw, m["cast_iron"], rot=(math.pi / 2, 0, 0), parent=root, segments=24).scale = (1, 1, 1.6)
    for k in range(3):
        box((0.014, 0.014, 0.26), fw, m["cast_iron"], rot=(0, math.pi * k / 3, 0), parent=root)
    cylinder(0.03, 0.05, fw, m["cast_iron"], verts=10, rot=(math.pi / 2, 0, 0), parent=root)
    # Wheels: big ones under the firebox, small ones on the fore-carriage.
    for s in (-1, 1):
        _wheel(m, (-0.25, s * 0.165, 0.15), 0.15, width=0.035, spokes=5, parent=root)
        _wheel(m, (0.24, s * 0.14, 0.11), 0.11, width=0.03, spokes=5, parent=root)
    cylinder(0.014, 0.36, (-0.25, 0.0, 0.15), m["cast_iron"], verts=8, rot=(math.pi / 2, 0, 0), parent=root)
    box((0.06, 0.24, 0.05), (0.24, 0.0, 0.2), m["timber"], parent=root)
    return (x + fw[0], y + fw[1], fw[2])  # the flywheel's centre (rot 0)


def _saw_bench(m, x, y, length=0.8, arbor_to=None):
    """A circular saw bench along X: a timber table on legs, a steel blade
    standing through it with its teeth set, a log on the carriage feeding
    in from -X, and the arbor running out -Y to a pulley for the belt."""
    top = 0.3
    x0, x1 = x - length / 2, x + length / 2
    mb = MeshBuilder("saw_bench")
    for xx in (x0 + 0.05, (x0 + x1) / 2, x1 - 0.05):
        for s in (-1, 1):
            mb.box((xx, y + s * 0.08, top / 2), (0.05, 0.05, top), m["timber"])
        mb.box((xx, y, 0.08), (0.04, 0.18, 0.035), m["timber"])
    mb.box((x, y, top - 0.02), (length, 0.22, 0.04), m["wood"])
    for s in (-1, 1):  # carriage rails
        mb.box((x0 + length * 0.3, y + s * 0.07, top + 0.008), (length * 0.6, 0.015, 0.016), m["iron"])
    mb.finish()
    bx, bz, br = x + length * 0.12, top - 0.045, 0.15
    cylinder(br, 0.006, (bx, y, bz), m["steel"], verts=40, rot=(math.pi / 2, 0, 0))
    teeth = MeshBuilder("teeth")
    for k in range(32):
        a = math.tau * k / 32
        c = (bx + (br + 0.004) * math.cos(a), y, bz + (br + 0.004) * math.sin(a))
        _obox(teeth, c, (0.02, 0.009, 0.011), m["steel"], Matrix.Rotation(-a + 0.6, 3, "Y"))
    teeth.finish()
    cylinder(0.03, 0.014, (bx, y - 0.006, bz), m["cast_iron"], verts=10, rot=(math.pi / 2, 0, 0))
    # The log on the carriage and a slab already off it.
    cylinder(0.075, length * 0.45, (x0 + length * 0.25, y, top + 0.085), m["bark"], verts=12, rot=(0, math.pi / 2, 0))
    cylinder(0.068, 0.012, (x0 + length * 0.025 - 0.003, y, top + 0.085), tint(m["sawn"], 1.05), verts=12, rot=(0, math.pi / 2, 0))
    box((0.17, 0.1, 0.02), (x1 - 0.1, y + 0.02, top + 0.012), m["sawn"])
    box((0.15, 0.08, 0.02), (x1 - 0.1, y + 0.01, top + 0.034), tint(m["sawn"], 0.92))
    # The arbor out to the pulley, on a bearing post.
    py = arbor_to if arbor_to is not None else y - 0.3
    cylinder(0.012, y - py, (bx, (y + py) / 2, bz), m["steel"], verts=8, rot=(math.pi / 2, 0, 0))
    cylinder(0.06, 0.05, (bx, py, bz), m["cast_iron"], verts=16, rot=(math.pi / 2, 0, 0))
    box((0.05, 0.05, bz), (bx, py + 0.06, bz / 2), m["timber"])
    box((0.07, 0.06, 0.05), (bx, py + 0.06, bz), m["cast_iron"])
    return (bx, py, bz)


def _belt(m, a, ra, b, rb, w=0.03):
    """A drive belt round two pulleys in the X-Z plane: its two straight
    runs."""
    mb = MeshBuilder("belt")
    a, b = Vector(a), Vector(b)
    d = (b - a).normalized()
    n = Vector((-d.z, 0.0, d.x))  # perpendicular in the X-Z plane, upward
    if n.z < 0:
        n = -n
    for s in (1, -1):
        _strip(mb, a + n * s * ra, b + n * s * rb, w, 0.005, m["belt"])
    mb.finish()


def lumber_camp():
    """A steam sawmill in the woods: a portable engine driving a circular
    saw bench by a long belt, an open shed of tarred boards under
    corrugated iron with sawn planks stacked inside and a team sign on its
    eaves, round logs waiting, slabs for the firebox and sawdust about."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=12)
    rng = random.Random(12)
    dust = tint(m["sawn"], 1.15, warm=0.05)
    for _ in range(26):
        a, d = rng.uniform(0, math.tau), rng.uniform(0.0, 0.5)
        box((0.05, 0.03, 0.006), (-0.05 + d * math.cos(a), -0.25 + d * math.sin(a) * 0.7, 0.01), dust, rot=(0, 0, rng.uniform(0, 3)), bevel=False)

    # The shed: posts, eaves beams, a boarded back and gable, a tin roof.
    x0, x1, y0, y1, eaves = -0.88, 0.22, 0.24, 0.88, 0.6
    sh = MeshBuilder("shed_frame")
    for xx in (x0, (x0 + x1) / 2, x1):
        for yy in (y0, y1):
            sh.box((xx, yy, eaves / 2), (0.07, 0.07, eaves), m["timber"])
        sh.box((xx, (y0 + y1) / 2, eaves - 0.03), (0.06, y1 - y0 + 0.08, 0.06), m["timber"])
        for s in (-1, 1):  # knee braces
            _bar(sh, (xx + s * 0.16, y0, eaves - 0.04), (xx, y0, eaves - 0.2), 0.016, m["timber"])
    for yy in (y0, y1):
        sh.box(((x0 + x1) / 2, yy, eaves - 0.03), (x1 - x0 + 0.1, 0.075, 0.07), m["timber"])
    sh.finish()
    _boards(m, Wall("-y", y1 - 0.04), x0, x1, 0.0, eaves - 0.06)
    _boards(m, Wall("-x", x1 - 0.04), y0 + 0.04, y1, 0.0, eaves - 0.06)
    gable = MeshBuilder("gable")
    yc, rise = (y0 + y1) / 2, 0.2
    for gx in (x0 - 0.01, x1 + 0.01):
        gable.loft([[(gx - 0.01, y0, eaves), (gx - 0.01, y1, eaves), (gx - 0.01, yc, eaves + rise)], [(gx + 0.01, y0, eaves), (gx + 0.01, y1, eaves), (gx + 0.01, yc, eaves + rise)]], m["tarred"])
    gable.finish()
    _tin_gable(m, x0, x1, y0, y1, eaves + 0.02, rise, seed=3)
    _sign(m, Wall("-y", y0 - 0.04), (x0 + x1) / 2 - 0.05, eaves - 0.03, 0.46, h=0.075, out=0.005)
    # Stored under it: sawn boards seasoning, and slabs on end at the back.
    _plank_stack(m, -0.5, 0.58, 0.55, 0.3, 5, mat="sawn", seed=4)
    _plank_stack(m, 0.0, 0.6, 0.3, 0.28, 3, mat="seasoned", along="y", seed=5)
    for k in range(6):
        box((0.03, 0.08, 0.5), (-0.84 + k * 0.035, 0.78, 0.25), tint(m["bark"], 0.9 + 0.04 * (k % 3)), rot=(0.12, 0, 0))

    # The saw bench, the engine and the belt between them.
    pulley = _saw_bench(m, -0.33, -0.12, length=0.8, arbor_to=-0.42)
    fly = _portable_engine(m, 0.6, -0.14)
    _belt(m, pulley, 0.06, fly, 0.145)
    mdl._sawdust(m, -0.3, 0.07, r=0.14, seed=6)
    mdl._sawdust(m, -0.15, -0.55, r=0.1, seed=7)

    # Round logs at the front, more at the back right; slabs for the fire.
    mdl._log_stack(m, -0.62, -0.72, rows=(3, 2, 1), length=0.55, r=0.075)
    mdl._log_stack(m, 0.62, 0.58, rows=(3, 2), length=0.6, r=0.085, rot=math.pi / 2)
    for k in range(5):
        box((0.36, 0.07, 0.025), (0.16, -0.78 + k * 0.012, 0.013 + 0.025 * k), tint(m["bark"], 0.95 + 0.04 * (k % 2)), rot=(0, 0, 0.25 + 0.05 * k))
    mdl._barrel(m, 0.88, 0.12, r=0.075, h=0.2)
    cylinder(0.062, 0.01, (0.88, 0.12, 0.2), m["water"], verts=12)
    mdl._crate(m, 0.85, -0.82, s=0.15, rot=0.3)


# Mine --------------------------------------------------------------------------


def _headframe(m, xs, ys, zs, rs, feet_x, top=1.3):
    """An iron headframe over a two-compartment shaft: four legs braced in
    panels up to a deck, two back legs raking toward the winding engine,
    and two sheave wheels with team-painted rims."""
    mb = MeshBuilder("headframe")
    iron = m["cast_iron"]
    tx0, tx1, ty0, ty1 = xs - 0.17, xs + 0.11, ys - 0.21, ys + 0.21
    bx0, bx1, by0, by1 = xs - 0.38, xs + 0.15, ys - 0.33, ys + 0.33
    legs = [
        (Vector((bx0, by0, 0.04)), Vector((tx0, ty0, top))),
        (Vector((bx1, by0, 0.04)), Vector((tx1, ty0, top))),
        (Vector((bx1, by1, 0.04)), Vector((tx1, ty1, top))),
        (Vector((bx0, by1, 0.04)), Vector((tx0, ty1, top))),
    ]
    for a, b in legs:
        _bar(mb, a, b, 0.022, iron)
    levels = (0.0, 0.3, 0.55, 0.78, 1.0)
    for t0, t1 in zip(levels, levels[1:]):
        for i in range(4):
            l0, l1 = legs[i], legs[(i + 1) % 4]
            p0a, p0b = l0[0].lerp(l0[1], t0), l0[0].lerp(l0[1], t1)
            p1a, p1b = l1[0].lerp(l1[1], t0), l1[0].lerp(l1[1], t1)
            _bar(mb, p0b, p1b, 0.014, iron)
            _bar(mb, p0a, p1b, 0.007, iron)
            _bar(mb, p1a, p0b, 0.007, iron)
    # Back legs and their ties.
    for yy in (ty0, ty1):
        a = Vector((tx1, yy, top))
        b = Vector((feet_x, yy + (0.06 if yy > ys else -0.06), 0.04))
        _bar(mb, a, b, 0.022, iron)
        _bar(mb, a.lerp(b, 0.5), (bx1 + (tx1 - bx1) * 0.4, yy + (0.04 if yy > ys else -0.04), top * 0.4), 0.01, iron)
        box((0.09, 0.09, 0.06), (b.x, b.y, 0.03), m["concrete"])
    _bar(mb, (feet_x - (feet_x - tx1) * 0.5, ty0 - 0.03, top * 0.5), (feet_x - (feet_x - tx1) * 0.5, ty1 + 0.03, top * 0.5), 0.01, iron)
    # The deck at the top with handrails.
    mb.box(((tx0 + tx1) / 2, ys, top + 0.015), (tx1 - tx0 + 0.08, ty1 - ty0 + 0.08, 0.03), m["plate"])
    _railing_at(m, mb, (tx0 - 0.04, ty0 - 0.04), (tx1 + 0.04, ty0 - 0.04), top + 0.03, h=0.11)
    _railing_at(m, mb, (tx0 - 0.04, ty0 - 0.04), (tx0 - 0.04, ty1 + 0.04), top + 0.03, h=0.11)
    _railing_at(m, mb, (tx0 - 0.04, ty1 + 0.04), (tx1 + 0.04, ty1 + 0.04), top + 0.03, h=0.11)
    mb.finish()
    # Sheaves on their bearings.
    for k, yy in enumerate((ys - 0.1, ys + 0.1)):
        _wheel(m, (xs, yy, zs), rs, width=0.03, spokes=4, rim="team", parent=None, hub=0.03)
        ring(rs - 0.03, 0.007, (xs, yy, zs), m["team"], rot=(math.pi / 2, 0, 0), segments=20)
    cylinder(0.014, 0.4, (xs, ys, zs), m["steel"], verts=8, rot=(math.pi / 2, 0, 0))
    for yy in (ys - 0.18, ys, ys + 0.18):
        box((0.06, 0.03, zs - top - 0.01), (xs, yy, top + (zs - top) / 2 + 0.01), m["cast_iron"])


def _cage(m, x, y, z, tub=True, seed=0):
    """A pit cage: an iron frame with a roof and a stone tub on its deck."""
    mb = MeshBuilder("cage")
    for sx in (-1, 1):
        for sy in (-1, 1):
            mb.box((x + sx * 0.08, y + sy * 0.07, z + 0.15), (0.016, 0.016, 0.3), m["cast_iron"])
    for zz in (z + 0.01, z + 0.3):
        mb.box((x, y, zz), (0.18, 0.16, 0.02), m["plate"])
    for zz in (z + 0.1, z + 0.2):
        for sy in (-1, 1):
            mb.box((x, y + sy * 0.075, zz), (0.17, 0.01, 0.012), m["cast_iron"])
    mb.finish()
    if tub:
        box((0.14, 0.11, 0.08), (x, y, z + 0.08), m["plate"])
        for k in range(4):
            box((0.05, 0.045, 0.035), (x - 0.03 + 0.04 * (k % 2), y - 0.02 + 0.04 * (k // 2), z + 0.13), m["cut_stone"], rot=(0, 0, k * 0.5))


def _engine_house(m, x0, x1, y0, y1, eaves=0.72, rise=0.3, rope_ys=(), rope_z=0.82):
    """The winding-engine house: brick on a stone plinth under a slate
    gable, its gable end toward -X where the ropes come in, tall arched
    windows, a team door and sign on the long side."""
    plinth = 0.12
    box((x1 - x0, y1 - y0, eaves), ((x0 + x1) / 2, (y0 + y1) / 2, eaves / 2), tint(m["brick"], 0.75))
    front, end = Wall("-y", y0), Wall("-x", x0)
    yc = (y0 + y1) / 2
    win_y = yc
    end_holes = [(win_y - 0.12, win_y + 0.12, 0.2, 0.68)]
    rope_holes = [(ry - 0.05, ry + 0.05, rope_z - 0.05, rope_z + 0.05) for ry in rope_ys]
    front_holes = [(x0 + 0.1, x0 + 0.3, 0.0, 0.58), (x1 - 0.26, x1 - 0.1, 0.24, 0.66)]
    for wall, (a, b), holes, seed in ((front, (x0, x1), front_holes, 31), (end, (y0, y1), end_holes, 32)):
        masonry(wall, a, b, 0.0, plinth, m["dressing"], block=(0.24, 0.06), proud=0.016, seed=seed)
        ind.brickwork(m, wall, a + 0.02, b - 0.02, plinth, eaves - 0.07, holes=holes, seed=seed + 5)
        wall.box((a + b) / 2, eaves - 0.035, b - a + 0.04, 0.07, 0.05, m["dressing"])
    quoins(x0, y0, plinth, eaves - 0.07, m["dressing"], long=0.14, short=0.08, course=0.1)
    _brick_gable(m, end, yc, (y1 - y0) / 2, eaves, rise, seed=33, holes=rope_holes)
    tiled_gable(x1 - x0, y1 - y0, rise, ((x0 + x1) / 2, yc, eaves), m["slate"], style="slate", overhang=0.08, thickness=0.035, end_mat=tint(m["brick"], 0.72), seed=34)
    ind.sash(m, end, win_y, 0.42, w=0.16, h=0.4, arch=True, lit=True)
    for ry in rope_ys:
        end.box(ry, rope_z, 0.08, 0.08, 0.02, m["window"], out=-0.012, bevel=False)
        end.box(ry, rope_z + 0.06, 0.13, 0.04, 0.035, m["dressing"])
    _doors(m, front, x0 + 0.2, 0.0, 0.15, 0.4, leaves=1, arch=True, frame_w=0.03)
    ind.sash(m, front, x1 - 0.18, 0.42, w=0.12, h=0.3, arch=True)


def mine():
    """A pithead: an iron headframe over the shaft with its two sheaves,
    the ropes running back to a brick winding-engine house with a tall
    stack, a cage up at the bank with a tub of stone, tubs on rails out to
    the front, a spoil heap behind, stone and coal heaps, and a lamp."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=13, mat=m["cinder"])
    xs, ys, zs, rs = -0.34, -0.12, 1.44, 0.13
    xc = xs - rs  # the ropes drop into the shaft here

    # The spoil heap behind, and the bank round the shaft.
    _heap(m["shale"], -0.62, 0.62, 0.36, 0.34, seed=13, chunks=6, lump=0.045)
    box((0.62, 0.78, 0.05), (xc + 0.02, ys - 0.03, 0.025), m["timber"])
    deck = MeshBuilder("bank")
    shades = variants(m["wood"], 0.1)
    for k in range(12):
        deck.box((xc + 0.02, ys - 0.41 + k * 0.065, 0.055), (0.6, 0.058, 0.012), shades[k % len(shades)])
    deck.finish()
    for yy in (ys - 0.1, ys + 0.1):
        box((0.2, 0.17, 0.02), (xc, yy, 0.065), m["window"], bevel=False)
        for sx in (-1, 1):  # cage guides
            box((0.025, 0.025, 0.9), (xc + sx * 0.1, yy, 0.5), m["timber"])
    _cage(m, xc, ys - 0.1, 0.07)
    _headframe(m, xs, ys, zs, rs, feet_x=0.24)
    # The ropes: down into the shaft, and back to the drums.
    ropes = MeshBuilder("ropes")
    rope_z = 0.82
    for k, yy in enumerate((ys - 0.1, ys + 0.1)):
        _bar(ropes, (xc, yy, zs), (xc, yy, 0.38 if k == 0 else 0.05), 0.005, m["iron"], sides=5)
        _bar(ropes, (xs + rs * 0.6, yy, zs + rs * 0.8), (0.34, yy, rope_z), 0.005, m["iron"], sides=5)
    ropes.finish()

    # The winding-engine house and its stack.
    _engine_house(m, 0.34, 0.96, -0.5, 0.26, rope_ys=(ys - 0.1, ys + 0.1), rope_z=rope_z)
    _tall_stack(m, 0.82, 0.12, 0.6, 1.66, w=0.2, seed=35, bands=(1.12,))

    # Rails from the bank out to the front, with a tub on them.
    for dx in (-0.12, 0.12):
        box((0.026, 0.35, 0.02), (xc + dx, ys - 0.25, 0.07), m["iron"], bevel=False)
    mdl._rails(m, xc, -0.5, -0.98)
    mdl._ore_cart(m, xc, -0.74, load="stone", seed=13)
    # Stone tipped at the front, coal for the boiler, a barrow, a lamp.
    _heap(m["stone_heap"], -0.84, -0.4, 0.16, 0.14, seed=14, chunks=5, chunk_mat=m["cut_stone"], lump=0.045)
    mdl._boulders(m, seed=15, spots=((-0.88, -0.75, 0.07), (-0.86, -0.92, 0.05)))
    _heap(m["coal"], 0.55, -0.72, 0.2, 0.14, seed=16, chunks=4)
    _barrow(m, 0.18, -0.72, rot=0.6, load=m["coal"], seed=17)
    ind.gas_lamp(m, -0.05, -0.9, h=0.7)
    mdl._barrel(m, 0.88, -0.66, r=0.07, h=0.19)
    mdl._crate(m, 0.86, -0.88, s=0.14, rot=0.2)


# Granary -----------------------------------------------------------------------


def granary():
    """A brick grain warehouse of three low floors under a slate roof: on
    its gable end, team-painted taking-in doors one above another under a
    hoist beam with a sack on the chain; on its long side, barred windows
    between pilasters, iron tie-plates, a team signboard and loading doors
    over a stone dock stacked with sacks; a cart and a sack truck."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=51, mat=m["paving"])
    x0, x1, y0, y1 = -0.55, 0.62, -0.22, 0.7
    plinth, eaves, rise = 0.12, 1.0, 0.32
    yc = (y0 + y1) / 2
    box((x1 - x0, y1 - y0, plinth), ((x0 + x1) / 2, yc, plinth / 2), tint(m["dressing"], 0.85))
    box((x1 - x0 - 0.04, y1 - y0 - 0.04, eaves - plinth), ((x0 + x1) / 2, yc, (plinth + eaves) / 2), tint(m["brick"], 0.75))
    front, end = Wall("-y", y0 + 0.02), Wall("-x", x0 + 0.02)

    # The long side: three bays between pilasters.
    bays = (-0.36, 0.035, 0.43)
    door_u = bays[1]
    front_holes = [(door_u - 0.17, door_u + 0.17, 0.12, 0.6)]
    for u in (bays[0], bays[2]):
        front_holes.append((u - 0.08, u + 0.08, 0.2, 0.42))
    for u in bays:
        front_holes.append((u - 0.08, u + 0.08, 0.5, 0.74))
    masonry(front, x0, x1, 0.0, plinth, m["dressing"], block=(0.26, 0.06), proud=0.016, seed=52)
    ind.brickwork(m, front, x0 + 0.02, x1 - 0.02, plinth, eaves - 0.07, holes=front_holes, seed=53)
    for u in (x0 + 0.04, -0.165, 0.235, x1 - 0.04):
        front.box(u, (plinth + eaves) / 2, 0.07, eaves - plinth - 0.06, 0.03, tint(m["brick"], 0.85))
        for z in (0.47, 0.79):
            _pattress(m, front, u, z, out=0.03)
    front.box((x0 + x1) / 2, eaves - 0.035, x1 - x0 + 0.05, 0.07, 0.06, m["dressing"])
    for a, b in ((x0, door_u - 0.2), (door_u + 0.2, x1)):
        front.box((a + b) / 2, 0.465, b - a, 0.035, 0.04, m["dressing"])
    _doors(m, front, door_u, 0.15, 0.28, 0.42, frame="dressing")
    for u in (bays[0], bays[2]):
        _barred(m, front, u, 0.31, w=0.12, h=0.17)
    for u in bays:
        _barred(m, front, u, 0.62, w=0.12, h=0.18)
    _sign(m, front, door_u, 0.875, 0.7, h=0.085, out=0.035)
    # The loading dock: a stone platform with steps, sacks waiting on it.
    box((0.5, 0.22, 0.15), (door_u, y0 - 0.11, 0.075), m["dressing"])
    for k, (dx, hh) in enumerate(((0.3, 0.1), (0.37, 0.05))):
        box((0.08, 0.22, hh), (door_u + dx, y0 - 0.11, hh / 2), m["dressing"])
    for k, (dx, dy, dz, rot) in enumerate(((-0.16, -0.08, 0.15, 0.2), (-0.05, -0.12, 0.15, -0.3), (-0.11, -0.1, 0.29, 0.6))):
        mdl._sack(m, door_u + dx, y0 + dy, z=dz, rot=rot, r=0.07)

    # The gable end: taking-in doors one above another, barred windows,
    # brick up into the gable, and the hoist beam at the top.
    end_holes = [(yc - 0.16, yc + 0.16, 0.12, 1.0)]
    for v in (y0 + 0.17, y1 - 0.17):
        end_holes += [(v - 0.08, v + 0.08, 0.2, 0.42), (v - 0.08, v + 0.08, 0.5, 0.74)]
    masonry(end, y0, y1, 0.0, plinth, m["dressing"], block=(0.26, 0.06), proud=0.016, seed=54)
    ind.brickwork(m, end, y0 + 0.02, y1 - 0.02, plinth, eaves - 0.07, holes=end_holes, seed=55)
    end.box(yc, eaves - 0.035, y1 - y0 + 0.05, 0.07, 0.06, m["dressing"])
    end.box(yc, 0.465, y1 - y0, 0.035, 0.04, m["dressing"])
    _brick_gable(m, end, yc, (y1 - y0) / 2, eaves, rise, seed=56, holes=((yc - 0.12, yc + 0.12, eaves, eaves + 0.22),))
    for v in (y0 + 0.17, y1 - 0.17):
        _barred(m, end, v, 0.31, w=0.11, h=0.17)
        _barred(m, end, v, 0.62, w=0.11, h=0.18)
    _doors(m, end, yc, plinth, 0.26, 0.32, frame="dressing")
    _doors(m, end, yc, 0.53, 0.24, 0.3, frame="dressing")
    _doors(m, end, yc, eaves - 0.03, 0.16, 0.18, frame="dressing", open_=True)
    end.box(yc, eaves + 0.06, 0.16, 0.015, 0.02, m["cast_iron"], out=0.02, bevel=False)  # guard bar
    quoins(x0 + 0.02, y0 + 0.02, plinth, eaves - 0.07, m["dressing"], long=0.14, short=0.08, course=0.1)

    tiled_gable(x1 - x0, y1 - y0, rise, ((x0 + x1) / 2, yc, eaves), m["slate"], style="slate", overhang=0.08, thickness=0.035, end_mat=tint(m["brick"], 0.72), seed=57)
    # The hoist: an iron beam out of the gable over the loft door, with a
    # pulley block and the chain and a sack on it.
    hz = eaves + 0.25
    hx = x0 - 0.34
    box((0.4, 0.045, 0.06), (x0 - 0.15, yc, hz), m["cast_iron"])
    cylinder(0.035, 0.02, (hx, yc, hz - 0.06), m["cast_iron"], verts=12, rot=(math.pi / 2, 0, 0))
    box((0.02, 0.04, 0.06), (hx, yc, hz - 0.03), m["cast_iron"])
    cylinder(0.005, hz - 0.92, (hx - 0.03, yc, (hz + 0.92) / 2 - 0.03), m["iron"], verts=4)
    box((0.03, 0.03, 0.02), (hx - 0.03, yc, 0.9), m["iron"])
    mdl._sack(m, hx - 0.03, yc, z=0.74, rot=0.4, r=0.075)

    # The yard: a cart unloading, a sack truck, sacks, a lamp.
    mdl._cart(m, 0.72, -0.64, rot=math.radians(80), load="sacks", seed=58)
    root = mdl._root(-0.32, -0.52, 0.0, 0.3)
    mb = MeshBuilder("sack_truck")
    for s in (-1, 1):
        _bar(mb, (0.0, s * 0.07, 0.04), (-0.12, s * 0.07, 0.42), 0.01, m["cast_iron"])
    mb.box((0.03, 0.0, 0.02), (0.08, 0.16, 0.012), m["cast_iron"])
    mb.finish(parent=root)
    for s in (-1, 1):
        _wheel(m, (-0.02, s * 0.1, 0.05), 0.05, width=0.018, spokes=3, parent=root)
    mdl._sack(m, -0.36, -0.52, z=0.04, rot=0.3, r=0.07)
    mdl._grain_sacks(m, -0.8, -0.42)
    ind.gas_lamp(m, -0.8, 0.86, h=0.72)
    mdl._barrel(m, 0.86, 0.1, r=0.075, h=0.2)


# Lumber mill -------------------------------------------------------------------


def _gantry(m, xa, xb, yc, top=1.02, crab_x=0.0, hang=0.5, span_y=0.28):
    """A timber-yard gantry crane: two trestle legs on wheels on rails, a
    team-painted girder across, a crab on it with a chain and a sling of
    planks being lowered."""
    mb = MeshBuilder("gantry")
    for x in (xa, xb):
        for s in (-1, 1):
            _bar(mb, (x, yc + s * span_y, 0.08), (x, yc + s * 0.04, top - 0.04), 0.025, m["timber"])
        _bar(mb, (x, yc - span_y * 0.62, 0.38), (x, yc + span_y * 0.62, 0.38), 0.016, m["timber"])
        mb.box((x, yc, 0.07), (0.07, 2 * span_y + 0.1, 0.06), m["timber"])  # sill
        for s in (-1, 1):
            mb.box((x, yc + s * span_y, 0.05), (0.04, 0.07, 0.05), m["cast_iron"])
    mb.box(((xa + xb) / 2, yc, top), (xb - xa + 0.14, 0.07, 0.08), m["team"])
    mb.box(((xa + xb) / 2, yc, top + 0.045), (xb - xa + 0.16, 0.09, 0.012), m["cast_iron"])
    mb.box(((xa + xb) / 2, yc, top - 0.045), (xb - xa + 0.1, 0.09, 0.012), m["cast_iron"])
    # The crab and its tackle.
    mb.box((crab_x, yc, top + 0.085), (0.12, 0.13, 0.07), m["cast_iron"])
    _bar(mb, (crab_x, yc - 0.02, top - 0.05), (crab_x, yc - 0.02, hang + 0.13), 0.006, m["iron"], sides=5)
    mb.box((crab_x, yc - 0.02, hang + 0.11), (0.04, 0.03, 0.05), m["cast_iron"])
    for s in (-1, 1):
        _bar(mb, (crab_x, yc - 0.02, hang + 0.09), (crab_x + s * 0.2, yc - 0.02, hang + 0.02), 0.004, m["rope"], sides=4)
    _bar(mb, (crab_x + 0.06, yc + 0.05, top - 0.05), (crab_x + 0.06, yc + 0.05, 0.28), 0.004, m["iron"], sides=4)  # hand chain
    mb.finish()
    for x in (xa, xb):
        for s in (-1, 1):
            cylinder(0.035, 0.02, (x, yc + s * span_y, 0.045), m["cast_iron"], verts=10, rot=(0, math.pi / 2, 0))
    # The bundle in its sling.
    shades = variants(m["seasoned"], 0.1)
    for k in range(6):
        box((0.46, 0.055, 0.025), (crab_x, yc - 0.02 + (k % 3 - 1) * 0.058, hang + 0.012 - 0.027 * (k // 3)), shades[k % len(shades)])


def lumber_mill():
    """A timber yard: a brick saw shed under slate with team doors open on a
    log coming in on a trolley, a tall stack and a louvred ventilator; an
    open drying shed under corrugated iron full of stickered stacks; a
    gantry crane lowering a sling of planks onto a stack; logs waiting."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=54)
    # The saw shed, its gable toward -Y.
    x0, x1, y0, y1, eaves, rise = -0.92, -0.08, 0.06, 0.86, 0.56, 0.3
    xc = (x0 + x1) / 2
    plinth = 0.08
    box((x1 - x0, y1 - y0, eaves), (xc, (y0 + y1) / 2, eaves / 2), tint(m["brick"], 0.75))
    gable, side = Wall("-y", y0), Wall("-x", x0)
    door_w, door_h = 0.32, 0.44
    gable_holes = ((xc - door_w / 2 - 0.05, xc + door_w / 2 + 0.05, 0.0, door_h + 0.08),)
    side_holes = tuple((v - 0.12, v + 0.12, 0.12, 0.46) for v in (0.28, 0.64))
    for wall, (a, b), holes, seed in ((gable, (x0, x1), gable_holes, 61), (side, (y0, y1), side_holes, 62)):
        masonry(wall, a, b, 0.0, plinth, m["dressing"], block=(0.24, 0.08), proud=0.016, seed=seed)
        ind.brickwork(m, wall, a + 0.02, b - 0.02, plinth, eaves - 0.06, holes=holes, seed=seed + 4)
        wall.box((a + b) / 2, eaves - 0.03, b - a + 0.04, 0.06, 0.05, m["dressing"])
    quoins(x0, y0, plinth, eaves - 0.06, m["dressing"], long=0.14, short=0.08, course=0.1)
    _brick_gable(m, gable, xc, (x1 - x0) / 2, eaves, rise, seed=63, holes=((xc - 0.07, xc + 0.07, eaves + 0.06, eaves + 0.2),))
    cylinder(0.06, 0.03, gable.pt(xc, eaves + 0.13, 0.0), m["window"], verts=16, rot=mdl._disc_rot(gable))
    ring(0.07, 0.016, gable.pt(xc, eaves + 0.13, 0.016), m["dressing"], rot=mdl._disc_rot(gable), segments=16)
    _doors(m, gable, xc, 0.0, door_w, door_h, open_=True)
    gable.box(xc + 0.09, 0.32, 0.04, 0.05, 0.008, m["lit"], out=-0.004, bevel=False)  # a lamp inside
    for v in (0.28, 0.64):
        ind.sash(m, side, v, 0.3, w=0.16, h=0.28, arch=True, lit=v > 0.5)
    roof = mdl._root(xc, (y0 + y1) / 2, eaves, math.pi / 2)
    tiled_gable(y1 - y0, x1 - x0, rise, (0, 0, 0), m["slate"], style="slate", overhang=0.07, thickness=0.035, end_mat=tint(m["brick"], 0.72), seed=64, parent=roof)
    # A louvred ventilator on the ridge, and the engine's stack behind.
    vz = eaves + rise + 0.02
    box((0.14, 0.2, 0.1), (xc, 0.5, vz + 0.04), m["tarred"])
    for k in range(3):
        box((0.15, 0.012, 0.02), (xc, 0.4 - 0.005, vz + 0.01 + k * 0.03), m["tarred"], rot=(0.5, 0, 0))
    vroof = mdl._root(xc, 0.5, vz + 0.09, math.pi / 2)
    tiled_gable(0.24, 0.18, 0.06, (0, 0, 0), m["slate"], style="slate", overhang=0.02, thickness=0.02, seed=65, parent=vroof)
    _tall_stack(m, -0.22, 0.72, 0.5, 1.24, w=0.16, seed=66)
    # A log coming in on a trolley, its rails running out of the door.
    for dx in (-0.08, 0.08):
        box((0.02, 0.5, 0.016), (xc + dx, y0 - 0.2, 0.01), m["iron"], bevel=False)
    for k in range(5):
        box((0.24, 0.045, 0.014), (xc, y0 - 0.02 - k * 0.11, 0.007), m["timber"])
    box((0.22, 0.26, 0.04), (xc, -0.2, 0.08), m["timber"])
    for sx in (-1, 1):
        for sy in (-1, 1):
            cylinder(0.035, 0.02, (xc + sx * 0.09, -0.2 + sy * 0.08, 0.04), m["cast_iron"], verts=10, rot=(0, math.pi / 2, 0))
    cylinder(0.08, 0.6, (xc, -0.16, 0.18), m["bark"], verts=12, rot=(math.pi / 2, 0, 0))
    cylinder(0.072, 0.012, (xc, -0.465, 0.18), tint(m["sawn"], 1.05), verts=12, rot=(math.pi / 2, 0, 0))
    ring(0.035, 0.005, (xc, -0.472, 0.18), tint(m["sawn"], 0.85), rot=(math.pi / 2, 0, 0), segments=10)

    # The drying shed: open, a boarded back, a tin roof falling forward.
    sx0, sx1, sy0, sy1 = 0.12, 0.94, 0.46, 0.9
    sh = MeshBuilder("drying_shed")
    for xx in (sx0, (sx0 + sx1) / 2, sx1):
        sh.box((xx, sy0, 0.29), (0.06, 0.06, 0.58), m["timber"])
        sh.box((xx, sy1, 0.37), (0.06, 0.06, 0.74), m["timber"])
        _bar(sh, (xx, sy0, 0.57), (xx, sy1, 0.73), 0.02, m["timber"])
    sh.box(((sx0 + sx1) / 2, sy0, 0.56), (sx1 - sx0 + 0.08, 0.06, 0.05), m["timber"])
    sh.finish()
    _boards(m, Wall("-y", sy1 - 0.03), sx0, sx1, 0.0, 0.7)
    _tin_lean_to(m, sx0, sx1, sy0, sy1, 0.6, 0.76, seed=67)
    _plank_stack(m, 0.33, 0.68, 0.36, 0.34, 6, mat="seasoned", along="y", seed=68)
    _plank_stack(m, 0.74, 0.68, 0.36, 0.34, 5, mat="seasoned", along="y", seed=69)

    # The gantry over a stack in the open yard.
    _plank_stack(m, 0.52, -0.42, 0.62, 0.36, 4, mat="sawn", seed=70)
    for x in (0.1, 0.92):
        for dy in (-0.03, 0.03):
            box((0.018, 1.3, 0.016), (x + dy, -0.3, 0.01), m["iron"], bevel=False)
    _gantry(m, 0.1, 0.92, -0.42, top=1.02, crab_x=0.52, hang=0.5)

    # Logs waiting at the front, sawdust, a sawhorse.
    mdl._log_stack(m, -0.62, -0.7, rows=(3, 2, 1), length=0.56, r=0.07)
    mdl._sawdust(m, -0.08, -0.1, r=0.12, seed=71)
    mdl._sawhorse(m, -0.25, -0.86, log=False)
    mdl._barrel(m, -0.88, -0.12, r=0.07, h=0.19)


# Smelter -----------------------------------------------------------------------


def _pig_bed(m, x0, x1, y_sow, pigs, glow=True):
    """A sow channel in the casting sand along X with pig moulds off it
    toward -Y: running with iron (aglow) or set and cooling."""
    hot, bright = mdl._glow()
    metal = hot if glow else m["plate"]
    box((x1 - x0, 0.04, 0.01), ((x0 + x1) / 2, y_sow, 0.035), metal, bevel=False)
    for k in range(pigs):
        x = x0 + 0.04 + (x1 - x0 - 0.08) * k / max(1, pigs - 1)
        box((0.028, 0.15, 0.01), (x, y_sow - 0.095, 0.034), metal if (glow or k % 3) else tint(m["plate"], 1.3), bevel=False)
    if glow:
        box((x1 - x0 - 0.1, 0.016, 0.004), ((x0 + x1) / 2, y_sow, 0.041), bright, bevel=False)


def _furnace(m, x, y):
    """A small blast furnace: a stone hearth with arched tap and tuyere
    openings, an iron-cased stack banded with rivets, the bustle pipe ring
    with its tuyeres, and the charging deck on top with handrails, a cone
    hopper and the gas uptake."""
    hb, hh = 0.31, 0.38
    box((2 * hb, 2 * hb, hh), (x, y, hh / 2), tint(m["hearth"], 0.75))
    front, left = Wall("-y", y - hb), Wall("-x", x - hb)
    for wall, c, seed in ((front, x, 81), (left, y, 82)):
        holes = ((c - 0.11, c + 0.11, 0.0, 0.34),)
        masonry(wall, c - hb, c + hb, 0.0, hh, m["hearth"], block=(0.2, 0.09), proud=0.018, seed=seed, holes=holes)
        wall.box(c, 0.11, 0.2, 0.22, 0.02, m["window"], out=-0.016, bevel=False)
        mdl._arch(wall, c, 0.22, 0.003, 0.1, 0.02, m["window"], out=-0.016)
        mdl._arch(wall, c, 0.22, 0.1, 0.14, 0.05, m["firebrick"])
        wall.box(c, hh - 0.02, 2 * hb + 0.04, 0.05, 0.05, tint(m["hearth"], 0.8))
    quoins(x - hb, y - hb, 0.0, hh - 0.05, tint(m["hearth"], 1.1), long=0.16, short=0.09, course=0.1)
    # The tap hole in the front arch, glowing, with the iron running out.
    glow, hot = mdl._glow()
    front.box(x, 0.08, 0.1, 0.08, 0.02, m["lit"], out=-0.004, bevel=False)
    front.box(x, 0.075, 0.05, 0.04, 0.02, hot, out=0.0, bevel=False)
    front.box(x, 0.15, 0.16, 0.025, 0.03, m["cast_iron"], out=0.0)
    # Tuyere arch on the left: the blast pipe's nozzle in the dark.
    left.box(y, 0.12, 0.05, 0.05, 0.02, glow, out=-0.01, bevel=False)
    # The stack: riveted plate, tapering.
    # Bosh, belly, then the stack narrowing to the throat.
    prof = ((0.0, 0.2), (0.12, 0.25), (0.74, 0.17))
    for (z0, r0), (z1, r1) in zip(prof, prof[1:]):
        cylinder(r0, z1 - z0, (x, y, hh + (z0 + z1) / 2), m["plate"], verts=28, radius_top=r1)
    for k in range(4):
        z = 0.08 + k * 0.2
        r = next(r0 + (r1 - r0) * (z - z0) / (z1 - z0) for (z0, r0), (z1, r1) in zip(prof, prof[1:]) if z0 <= z <= z1)
        ring(r + 0.003, 0.007, (x, y, hh + z), m["cast_iron"], segments=28)
    # Bustle pipe and tuyeres.
    ring(0.36, 0.035, (x, y, hh + 0.1), m["plate"], segments=32)
    tu = MeshBuilder("tuyeres")
    for k in range(6):
        a = math.tau * k / 6 + 0.3
        p = Vector((x + 0.36 * math.cos(a), y + 0.36 * math.sin(a), hh + 0.1))
        q = Vector((x + 0.27 * math.cos(a), y + 0.27 * math.sin(a), hh + 0.01))
        _bar(tu, p, q, 0.014, m["cast_iron"], sides=6)
    tu.finish()
    top = hh + 0.74
    return top


def _stove(m, x, y, h=1.14, r=0.14):
    """A hot-blast stove: a riveted iron cylinder on a stone base under a
    dome, with a valve on its blast main."""
    box((2 * r + 0.06, 2 * r + 0.06, 0.08), (x, y, 0.04), m["dressing"])
    cylinder(r, h - 0.08, (x, y, 0.08 + (h - 0.08) / 2), m["plate"], verts=24)
    for k in range(5):
        ring(r + 0.003, 0.006, (x, y, 0.2 + k * 0.2), m["cast_iron"], segments=24)
    sphere(r, (x, y, h), m["plate"], scale=(1, 1, 0.6), subdiv=3)
    cylinder(0.025, 0.06, (x, y, h + r * 0.6), m["cast_iron"], verts=10)


def smelter():
    """A small ironworks: a blast furnace on a stone hearth, its tap hole
    glowing and iron running out into pig beds in the casting sand; a lift
    tower carrying barrows up to the charging deck, with the team flag on
    top, and the works' painted sign on the deck rail; two hot-blast stoves, the gas main from the furnace top, and a
    tall stack; heaps of ore, coal and slag about the yard."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=57, mat=m["cinder"])
    fx, fy = -0.14, 0.24
    top = _furnace(m, fx, fy)

    # The charging deck, the hopper and the gas uptake.
    deck = MeshBuilder("deck")
    d0x, d1x, d0y, d1y = fx - 0.32, fx + 0.32, fy - 0.32, fy + 0.32
    deck.box((fx, fy, top + 0.02), (d1x - d0x, d1y - d0y, 0.04), m["plate"])
    for k in range(4):
        a = math.tau * k / 4 + math.pi / 4
        _bar(deck, (fx + 0.3 * math.cos(a), fy + 0.3 * math.sin(a), 0.04), (fx + 0.3 * math.cos(a), fy + 0.3 * math.sin(a), top), 0.016, m["cast_iron"])
    _railing_at(m, deck, (d0x, d0y), (d1x, d0y), top + 0.04)
    _railing_at(m, deck, (d1x, d0y), (d1x, d1y), top + 0.04)
    _railing_at(m, deck, (d0x, d0y), (d0x, d1y - 0.18), top + 0.04)
    deck.finish()
    _sign(m, Wall("-y", d0y - 0.008), fx + 0.02, top + 0.1, 0.34, h=0.075, out=0.0)
    # The throat, open and flickering, with the bell's rod and lever over it.
    glow, hot = mdl._glow()
    cylinder(0.17, 0.1, (fx, fy, top + 0.09), m["plate"], verts=24)
    ring(0.17, 0.012, (fx, fy, top + 0.14), m["cast_iron"], segments=24)
    cylinder(0.145, 0.01, (fx, fy, top + 0.137), m["window"], verts=20)
    cylinder(0.08, 0.01, (fx, fy, top + 0.14), glow, verts=16)
    cylinder(0.01, 0.16, (fx, fy, top + 0.2), m["steel"], verts=6)
    box((0.34, 0.025, 0.025), (fx - 0.06, fy, top + 0.28), m["cast_iron"])
    box((0.04, 0.04, 0.16), (fx - 0.2, fy, top + 0.2), m["cast_iron"])
    gas = MeshBuilder("gas_main")
    up = (fx + 0.12, fy + 0.05, top + 0.04)
    bend = (fx + 0.12, fy + 0.05, top + 0.36)
    over = (0.36, 0.36, top + 0.36)
    down = (0.36, 0.36, 0.28)
    for a, b in ((up, bend), (bend, over), (over, down)):
        _bar(gas, a, b, 0.055, m["plate"], sides=12)
    gas.finish()
    for p in (bend, over):
        sphere(0.065, p, m["plate"], subdiv=2)
    cylinder(0.1, 0.24, (0.36, 0.36, 0.2), m["plate"], verts=18)  # dust catcher
    sphere(0.1, (0.36, 0.36, 0.32), m["plate"], scale=(1, 1, 0.5), subdiv=2)

    # Hot-blast stoves and the stack behind.
    _stove(m, 0.66, 0.66)
    _stove(m, 0.7, 0.24, h=1.06)
    blast = MeshBuilder("blast_main")
    _bar(blast, (0.56, 0.24, 0.5), (fx + 0.36, 0.24, 0.5), 0.035, m["plate"], sides=10)
    _bar(blast, (fx + 0.36, 0.24, 0.5), (fx + 0.36, 0.24, 0.48), 0.035, m["plate"], sides=10)
    _bar(blast, (0.66, 0.52, 0.42), (0.66, 0.36, 0.42), 0.03, m["plate"], sides=10)
    _bar(blast, (0.36, 0.36, 0.14), (0.56, 0.62, 0.14), 0.035, m["plate"], sides=10)
    blast.finish()
    _tall_stack(m, 0.28, 0.84, 0.0, 1.92, w=0.2, seed=83, bands=(0.6, 1.3))

    # The lift tower, its cage halfway up with a barrow, a bridge to the
    # deck, and the flag.
    lx, ly, lh = -0.72, 0.62, 1.38
    tw = MeshBuilder("lift")
    corners = [(lx + sx * 0.13, ly + sy * 0.13) for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    for cx, cy in corners:
        tw.box((cx, cy, lh / 2), (0.04, 0.04, lh), m["timber"])
    for z in (0.35, 0.7, 1.05, lh):
        for i in range(4):
            (ax, ay), (bx, by) = corners[i], corners[(i + 1) % 4]
            _bar(tw, (ax, ay, z), (bx, by, z), 0.014, m["timber"])
    for z0, z1 in ((0.0, 0.35), (0.35, 0.7), (0.7, 1.05), (1.05, lh)):
        for i in (0, 3):
            (ax, ay), (bx, by) = corners[i], corners[(i + 1) % 4]
            _bar(tw, (ax, ay, z0), (bx, by, z1), 0.009, m["timber"])
    tw.box((lx, ly, lh + 0.03), (0.32, 0.32, 0.04), m["timber"])
    _bar(tw, (lx, ly - 0.16, lh + 0.14), (lx, ly + 0.16, lh + 0.14), 0.01, m["steel"])
    # The bridge from the tower to the deck.
    tw.box(((lx + 0.13 + d0x) / 2, 0.52, top + 0.02), (d0x - lx - 0.1, 0.16, 0.03), m["timber"])
    _railing_at(m, tw, (lx + 0.13, 0.44), (d0x, 0.44), top + 0.035, posts=2)
    tw.finish()
    _wheel(m, (lx, ly, lh + 0.14), 0.1, width=0.025, spokes=3)
    cage_z = 0.62
    cg = MeshBuilder("lift_cage")
    for sx in (-1, 1):
        for sy in (-1, 1):
            cg.box((lx + sx * 0.08, ly + sy * 0.08, cage_z + 0.12), (0.014, 0.014, 0.24), m["cast_iron"])
    for zz in (cage_z, cage_z + 0.24):
        cg.box((lx, ly, zz), (0.18, 0.18, 0.016), m["plate"])
    _bar(cg, (lx, ly, cage_z + 0.25), (lx, ly, lh + 0.06), 0.004, m["iron"])
    cg.finish()
    box((0.13, 0.11, 0.07), (lx, ly, cage_z + 0.045), m["plate"])
    tub = sphere(0.07, (lx, ly, cage_z + 0.08), m["ore"], scale=(0.9, 0.75, 0.5), subdiv=2)
    lumpy(tub, strength=0.015, size=0.03, seed=84)
    _flag(m, lx + 0.12, ly - 0.12, lh + 0.05, pole=0.36)

    # The casting floor: sand, the runner from the tap hole, and two beds
    # of pigs, one running with iron, one set.
    glow, hot = mdl._glow()
    box((0.98, 0.66, 0.03), (-0.12, -0.6, 0.015), m["sand"])
    box((0.05, 0.42, 0.012), (fx, -0.27, 0.034), glow, bevel=False)
    box((0.016, 0.4, 0.004), (fx, -0.27, 0.041), hot, bevel=False)
    _pig_bed(m, -0.56, 0.32, -0.48, 9, glow=True)
    _pig_bed(m, -0.56, 0.32, -0.76, 9, glow=False)
    sphere(0.045, (fx - 0.04, fy - 0.36, 0.03), glow, scale=(1.4, 1.0, 0.3), subdiv=1)

    # Heaps: ore by the lift, coal beside it, slag at the front right.
    _heap(m["ore"], -0.78, 0.14, 0.2, 0.16, seed=85, chunks=4)
    _heap(m["coal"], -0.82, -0.32, 0.17, 0.13, seed=86, chunks=4)
    _heap(m["slag"], 0.72, -0.6, 0.22, 0.15, seed=87, chunks=5)
    _heap(tint(m["cut_stone"], 0.95), 0.72, -0.14, 0.12, 0.09, seed=88, chunks=3)  # limestone flux
    _barrow(m, -0.62, -0.1, rot=0.3, load=m["coal"], seed=89)
    mdl._ingots(m, 0.48, -0.86)
