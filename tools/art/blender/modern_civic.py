"""The Modern era's looks, one for every culture: see modern.py and
render_all.py, "Eras".

The civic buildings: the library (a glass reading room beside a brick book
stack), the university (a concrete faculty slab, a drum-shaped lecture
hall and a stair tower round a forecourt) and the market (a shopping
arcade round a glass-vaulted galleria, with a car park). Team colour goes
on signs, flags, awnings and parasols."""

import math
import random

import bpy
import models as mdl
import modern
from kit import MeshBuilder, Wall, box, cylinder, lumpy, masonry, paint, ring, solid_emission, sphere, tint, variants
from modern import bollard, car, concrete_frame, curtain_wall, flagpole, flat_roof, planter, ribbon_windows, sign, street_light

# Portrait framing where the look differs: look-at target and framed size.
PORTRAIT_FRAMING = {
    "library": ((-0.15, 0.15, 1.0), 4.1),
    "market": ((-0.03, 0.03, 0.6), 3.7),
}

# Book spines (and the goods on shop shelves): name and colour.
SPINES = (
    ("modciv_spine_red", (0.52, 0.14, 0.11)),
    ("modciv_spine_navy", (0.15, 0.2, 0.36)),
    ("modciv_spine_green", (0.2, 0.36, 0.24)),
    ("modciv_spine_ochre", (0.8, 0.58, 0.22)),
    ("modciv_spine_cream", (0.88, 0.84, 0.72)),
    ("modciv_spine_teal", (0.16, 0.42, 0.44)),
    ("modciv_spine_plum", (0.42, 0.2, 0.33)),
    ("modciv_spine_black", (0.13, 0.13, 0.14)),
)


def _clear_glass():
    """Clear glass: what stands behind it shows through, a little blue and
    catching the sky."""
    name = "modciv_clear_glass"
    mat = bpy.data.materials.get(name)
    if mat is not None:
        return mat
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (0.2, 0.28, 0.33, 1.0)
    bsdf.inputs["Roughness"].default_value = 0.08
    bsdf.inputs["Alpha"].default_value = 0.22
    if "Specular IOR Level" in bsdf.inputs:
        bsdf.inputs["Specular IOR Level"].default_value = 0.25
    if hasattr(mat, "surface_render_method"):
        mat.surface_render_method = "DITHERED"
    if hasattr(mat, "use_transparent_shadow"):
        mat.use_transparent_shadow = True
    mat["team"] = 0
    return mat


def _mats():
    """The era's palette plus what these buildings need of their own."""
    m = modern.mats()
    m.update(
        {
            "clear": _clear_glass(),
            "oak": paint("modciv_oak", (0.68, 0.52, 0.34), (0.52, 0.38, 0.23), scale=12),
            "cedar": paint("modciv_cedar", (0.56, 0.38, 0.24), (0.4, 0.25, 0.15), scale=16),
            "corten": paint("modciv_corten", (0.52, 0.27, 0.14), (0.34, 0.15, 0.08), scale=7, roughness=0.75),
            "zinc": paint("modciv_zinc", (0.56, 0.6, 0.62), (0.44, 0.47, 0.49), scale=6, roughness=0.45, metallic=0.4),
            "interior": paint("modciv_interior", (0.9, 0.88, 0.82), (0.8, 0.77, 0.7), scale=4),
            "terrazzo": paint("modciv_terrazzo", (0.8, 0.78, 0.74), (0.66, 0.64, 0.6), scale=30),
            "paver": paint("modciv_paver", (0.62, 0.6, 0.56), (0.5, 0.48, 0.45), scale=10),
            "line": paint("modciv_line", (0.93, 0.92, 0.88), (0.82, 0.81, 0.76), scale=20),
            "upholstery": paint("modciv_upholstery", (0.8, 0.56, 0.2), (0.62, 0.4, 0.13), scale=8),
            "mortar": paint("modciv_mortar", (0.7, 0.68, 0.64), (0.58, 0.56, 0.53), scale=8),
            "sedum": paint("modciv_sedum", (0.2, 0.32, 0.11), (0.42, 0.25, 0.14), scale=9),
            "cladding": paint("modciv_cladding", (0.34, 0.35, 0.37), (0.27, 0.28, 0.3), scale=5, roughness=0.5, metallic=0.3),
            "pv": paint("modciv_pv", (0.1, 0.13, 0.22), (0.07, 0.09, 0.16), scale=4, roughness=0.2, metallic=0.4),
            "glow": solid_emission("modciv_glow", (0.98, 0.9, 0.72)),
            "shop_books": solid_emission("modciv_shop_books", (0.78, 0.64, 0.46)),
            "shop_fashion": solid_emission("modciv_shop_fashion", (0.82, 0.78, 0.76)),
            "shop_grocer": solid_emission("modciv_shop_grocer", (0.72, 0.78, 0.6)),
            "shop_cafe": solid_emission("modciv_shop_cafe", (0.84, 0.68, 0.48)),
            "car_white": paint("modciv_car_white", (0.86, 0.86, 0.84), (0.72, 0.72, 0.7), roughness=0.3, metallic=0.3),
            "car_silver": paint("modciv_car_silver", (0.6, 0.62, 0.64), (0.44, 0.46, 0.48), roughness=0.3, metallic=0.6),
            "car_green": paint("modciv_car_green", (0.2, 0.36, 0.3), (0.12, 0.22, 0.18), roughness=0.3, metallic=0.5),
        }
    )
    m["spines"] = [paint(n, c, tuple(v * 0.7 for v in c), scale=10) for n, c in SPINES]
    return m


# Pieces -----------------------------------------------------------------------


def _slab(mat, x0, x1, y0, y1, z0, z1, bevel=True):
    """A box from its extents."""
    return box((x1 - x0, y1 - y0, z1 - z0), ((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2), mat, bevel=bevel)


def _facing(x, y, facing):
    """For something standing at (x, y) and facing `facing` ("-x", "+y"...):
    plan position from (u along its front, v out of it), and a size from
    (along, deep)."""
    s = -1.0 if facing[0] == "-" else 1.0
    if facing[1] == "y":
        return (lambda u, v: (x + u, y + s * v)), (lambda a, b: (a, b))
    return (lambda u, v: (x + s * v, y + u)), (lambda a, b: (b, a))


def _glazing(m, wall, u0, u1, z0, z1, cols, transoms=(), fin=0.04):
    """Clear glass from u0..u1 and z0..z1 between slim aluminium mullions,
    with a sill and a head, and transoms at the heights in `transoms`."""
    wall.box((u0 + u1) / 2, (z0 + z1) / 2, u1 - u0, z1 - z0, 0.008, m["clear"], out=-0.004, bevel=False)
    for c in range(cols + 1):
        wall.box(u0 + (u1 - u0) * c / cols, (z0 + z1) / 2, 0.016, z1 - z0, fin, m["mullion"], out=-fin / 2, bevel=False)
    for z in (z0 + 0.012, z1 - 0.012, *transoms):
        wall.box((u0 + u1) / 2, z, u1 - u0, 0.022, fin, m["mullion"], out=-fin / 2, bevel=False)


def _glass_doors(m, wall, u, z0, w=0.26, h=0.4):
    """A pair of glass doors: steel frames over the glass, push bars."""
    for s in (-1, 1):
        c = u + s * w / 4
        for e in (-1, 1):
            wall.box(c + e * (w / 4 - 0.008), z0 + h / 2, 0.016, h, 0.02, m["steel"], out=0.0, bevel=False)
        wall.box(c, z0 + 0.012, w / 2, 0.024, 0.02, m["steel"], out=0.0, bevel=False)
        wall.box(c, z0 + h - 0.008, w / 2, 0.016, 0.02, m["steel"], out=0.0, bevel=False)
        wall.box(c, z0 + h * 0.45, w / 2 - 0.04, 0.01, 0.012, m["mullion"], out=0.02, bevel=False)


def _letters(m, wall, u, z, w, h, seed=0, out=0.03, mat=None):
    """A word of block letters across a sign: lettering at a glance."""
    rng = random.Random(seed)
    mat = mat or m["line"]
    gap = h * 0.3
    widths, total = [], 0.0
    while True:
        lw = h * rng.choice((0.42, 0.56, 0.62, 0.7))
        if total + lw > w:
            break
        widths.append(lw)
        total += lw + gap
    total -= gap
    at = u - total / 2
    for k, lw in enumerate(widths):
        lh = h if k == 0 else h * 0.78
        wall.box(at + lw / 2, z - (h - lh) / 2, lw, lh, 0.006, mat, out=out, bevel=False)
        at += lw + gap


def _shelving(m, mb, x, y, z0, w, h, facing, d=0.07, shelves=4, seed=0, frame=None, items=None, widths=(0.008, 0.016), heights=(0.6, 0.88)):
    """Shelves standing at (x, y) facing `facing`, filled with books (or
    with goods, given other `items`, `widths` and `heights`)."""
    at, size = _facing(x, y, facing)
    rng = random.Random(seed)
    fr = frame or m["oak"]
    items = items or m["spines"]
    t = 0.01

    def put(u, v, z, su, sv, sz, mat):
        px, py = at(u, v)
        a, b = size(su, sv)
        mb.box((px, py, z), (a, b, sz), mat)

    put(0.0, -d / 2 + t / 2, z0 + h / 2, w, t, h, fr)
    for s in (-1, 1):
        put(s * (w / 2 - t / 2), 0.0, z0 + h / 2, t, d, h, fr)
    gap = (h - t) / shelves
    for k in range(shelves + 1):
        put(0.0, 0.0, z0 + t / 2 + k * gap, w, d, t, fr)
    for k in range(shelves):
        zb = z0 + t + k * gap
        u = -w / 2 + t
        while u < w / 2 - t - widths[0]:
            if rng.random() < 0.06:
                u += rng.uniform(0.01, 0.03)
                continue
            bw = min(rng.uniform(*widths), w / 2 - t - u)
            bh = (gap - t) * rng.uniform(*heights)
            put(u + bw / 2, 0.003, zb + bh / 2, bw - 0.0015, d - 0.018, bh, rng.choice(items))
            u += bw


def _table(m, mb, x, y, w, d, z0, h=0.14, chairs=(), lamps=0):
    """A table w along x and d along y, top at z0 + h, with chairs at the
    plan offsets in `chairs` ((dx, dy, facing angle)) and reading lamps."""
    mb.box((x, y, z0 + h - 0.006), (w, d, 0.012), m["oak"])
    for sx in (-1, 1):
        for sy in (-1, 1):
            mb.box((x + sx * (w / 2 - 0.015), y + sy * (d / 2 - 0.015), z0 + (h - 0.012) / 2), (0.012, 0.012, h - 0.012), m["steel"])
    for dx, dy, a in chairs:
        cx, cy = x + dx, y + dy
        mb.box((cx, cy, z0 + 0.08), (0.06, 0.06, 0.012), m["oak"], rot=(0, 0, a))
        bx, by = cx - 0.03 * math.cos(a), cy - 0.03 * math.sin(a)
        mb.box((bx, by, z0 + 0.12), (0.008, 0.06, 0.08), m["oak"], rot=(0, 0, a))
        mb.box((cx, cy, z0 + 0.04), (0.04, 0.04, 0.074), m["steel"], rot=(0, 0, a))
    for k in range(lamps):
        if w >= d:
            lx, ly = x - w / 2 + w * (k + 0.5) / lamps, y
        else:
            lx, ly = x, y - d / 2 + d * (k + 0.5) / lamps
        mb.box((lx, ly, z0 + h + 0.004), (0.03, 0.02, 0.008), m["steel"])
        mb.box((lx, ly, z0 + h + 0.03), (0.006, 0.006, 0.05), m["steel"])
        mb.box((lx, ly, z0 + h + 0.058), (0.05, 0.026, 0.014), m["glow"])


def _pendant(m, x, y, z_top, z):
    """A pendant lamp hanging on a rod."""
    cylinder(0.003, z_top - z, (x, y, (z_top + z) / 2), m["steel"], verts=4, smooth=False)
    cylinder(0.05, 0.04, (x, y, z), m["steel"], verts=16, radius_top=0.012)
    cylinder(0.045, 0.004, (x, y, z - 0.02), m["lamp"], verts=16)


def _tree(m, x, y, h=0.8, r=0.2, seed=0):
    """A street tree: a slim trunk forking under a broad, broken crown of
    leafy clumps."""
    rng = random.Random(seed)
    leaves = variants(tint(m["leaf"], 0.78), 0.1)
    cz = h - r * 0.95
    fork = cz - r * 0.55
    cylinder(0.018, fork, (x, y, fork / 2), m["bark"], verts=8, radius_top=0.013)
    crown = [(x, y, cz + 0.15 * r, 0.6 * r)]
    for k in range(6):
        a = 2 * math.pi * k / 6 + rng.uniform(-0.35, 0.35)
        d = r * rng.uniform(0.42, 0.62)
        crown.append((x + d * math.cos(a), y + d * math.sin(a), cz + r * rng.uniform(-0.35, 0.3), r * rng.uniform(0.45, 0.58)))
    mb = MeshBuilder("limbs")
    for cx, cy, cz_, _ in crown[1:]:
        mb.tube([(x, y, fork - 0.03), ((x + cx) / 2, (y + cy) / 2, fork + 0.03), (cx, cy, cz_)], 0.009, m["bark"], sides=6, radius_end=0.004)
    mb.finish()
    for k, (cx, cy, cz_, cr) in enumerate(crown):
        mdl._leaf_cluster(cx, cy, cz_, cr, leaves[k % len(leaves)], seed * 7 + k, squash=0.82)


def _planted_mat(mat, x0, x1, y0, y1, z, strength=0.03, size=0.04, seed=31):
    """Low planting (sedum, moss) over a flat roof: a fine grid pushed up
    and down in clumps by noise."""
    bpy.ops.mesh.primitive_grid_add(x_subdivisions=max(2, round((x1 - x0) / 0.012)), y_subdivisions=max(2, round((y1 - y0) / 0.012)), size=1.0, location=((x0 + x1) / 2, (y0 + y1) / 2, z))
    obj = bpy.context.active_object
    obj.scale = (x1 - x0, y1 - y0, 1.0)
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    obj.data.materials.append(mat)
    lumpy(obj, strength=strength, size=size, seed=seed)
    return obj


def _tree_grate(m, x, y, s=0.2):
    """A steel grate round a tree's foot in the paving."""
    box((s, s, 0.012), (x, y, 0.018), m["iron"], bevel=False)
    box((s * 0.5, s * 0.5, 0.004), (x, y, 0.025), m["soil"], bevel=False)


def _bench(m, x, y, rot=0.0, length=0.34):
    """A bench: cedar slats on two concrete blocks."""
    root = mdl._root(x, y, 0.0, rot)
    for dx in (-length * 0.36, length * 0.36):
        box((0.04, 0.1, 0.07), (dx, 0, 0.035), m["concrete"], parent=root)
    for k in range(4):
        box((length, 0.02, 0.012), (0, -0.036 + k * 0.024, 0.077), m["cedar"], parent=root, bevel=False)
    return root


def _bike(m, x, y, rot=0.0, paint_mat=None):
    """A bicycle standing on its wheels, pointing along `rot`."""
    root = mdl._root(x, y, 0.0, rot)
    fm = paint_mat or m["car_paint"]
    for dx in (-0.056, 0.056):
        ring(0.04, 0.005, (dx, 0, 0.045), m["rubber"], rot=(math.radians(90), 0, 0), parent=root, segments=16)
    mb = MeshBuilder("bike")
    rear, crank, seat, head, front = (-0.056, 0, 0.045), (0.0, 0, 0.042), (-0.018, 0, 0.1), (0.04, 0, 0.1), (0.056, 0, 0.045)
    for a, b in ((rear, crank), (crank, seat), (seat, head), (head, crank), (rear, seat), (head, front)):
        mb.tube([a, b], 0.0042, fm, sides=6)
    mb.tube([(0.036, -0.026, 0.118), (0.04, 0, 0.112), (0.036, 0.026, 0.118)], 0.0035, m["steel"], sides=6)
    mb.box((-0.022, 0, 0.106), (0.034, 0.014, 0.008), m["rubber"])
    mb.finish(parent=root)
    return root


def _bike_rack(m, x, y, n=3, gap=0.14, rot=0.0, paints=None):
    """Steel hoops in a row along +Y (turned by `rot`) with bicycles locked
    to some of them."""
    root = mdl._root(x, y, 0.0, rot)
    mb = MeshBuilder("rack")
    for k in range(n):
        dy = (k - (n - 1) / 2) * gap
        mb.tube([(-0.05, dy, 0.0), (-0.05, dy, 0.07), (-0.035, dy, 0.09), (0.035, dy, 0.09), (0.05, dy, 0.07), (0.05, dy, 0.0)], 0.005, m["steel"], sides=6)
    mb.finish(parent=root)
    paints = paints or ()
    for k, p in enumerate(paints):
        if p is None:
            continue
        dy = (k - (n - 1) / 2) * gap + 0.03
        bike = _bike(m, 0.0, dy, 0.0, paint_mat=p)
        bike.parent = root
    return root


def _book_return(m, x, y, rot=0.0):
    """A steel book return box with a team-coloured lid and a slot."""
    root = mdl._root(x, y, 0.0, rot)
    box((0.1, 0.08, 0.14), (0, 0, 0.07), m["steel"], parent=root)
    box((0.11, 0.09, 0.025), (0, 0, 0.15), m["team"], parent=root)
    box((0.06, 0.004, 0.012), (0, -0.041, 0.12), m["rubber"], parent=root, bevel=False)
    return root


def _clock(m, wall, u, z, r=0.1):
    """A plain clock face on a wall: a steel rim, ticks and hands."""
    rot = mdl._disc_rot(wall)
    cylinder(r + 0.012, 0.02, wall.pt(u, z, 0.01), m["steel"], verts=28, rot=rot)
    cylinder(r, 0.02, wall.pt(u, z, 0.016), m["line"], verts=28, rot=rot)
    for k in range(12):
        a = 2 * math.pi * k / 12
        wall.box(u + 0.82 * r * math.cos(a), z + 0.82 * r * math.sin(a), 0.014, 0.014, 0.006, m["rubber"], out=0.026, bevel=False)
    for a, length in ((math.radians(150), 0.5 * r), (math.radians(60), 0.75 * r)):
        wall.box(u + length / 2 * math.cos(a), z + length / 2 * math.sin(a), length, 0.012, 0.006, m["rubber"], out=0.03, tilt=a, bevel=False)


def _crest(m, wall, u, z, s=0.3, out=0.0):
    """A square team panel with a white emblem: a ring round three bars
    under a lintel."""
    wall.box(u, z, s, s, 0.02, m["team"], out=out)
    wall.box(u, z, s + 0.02, s + 0.02, 0.012, m["mullion"], out=out - 0.006, bevel=False)
    p = wall.pt(u, z, out + 0.022)
    rot = (0, math.radians(90), 0) if wall.axis == "x" else (math.radians(90), 0, 0)
    ring(s * 0.36, 0.008, p, m["line"], rot=rot, segments=32)
    for k in (-1, 0, 1):
        wall.box(u + k * s * 0.14, z - s * 0.02, s * 0.06, s * 0.36, 0.006, m["line"], out=out + 0.02, bevel=False)
    wall.box(u, z + s * 0.2, s * 0.44, s * 0.05, 0.006, m["line"], out=out + 0.02, bevel=False)
    wall.box(u, z - s * 0.22, s * 0.44, s * 0.04, 0.006, m["line"], out=out + 0.02, bevel=False)


def _awning(m, wall, u0, u1, z_back, z_front, reach, stripes=False):
    """A shop awning out from a wall: team cloth (striped with white, or
    plain) on folding steel arms, with a valance."""
    corners = (
        wall.pt(u0, z_front, reach),
        wall.pt(u1, z_front, reach),
        wall.pt(u0, z_back, 0.01),
        wall.pt(u1, z_back, 0.01),
    )
    mats = (m["team"], m["canvas"]) if stripes else (m["team"],)
    mdl._sheet(corners, mats, sag=0.006, nu=max(4, round((u1 - u0) / 0.06)), nv=2, valance=0.035)
    wall.box((u0 + u1) / 2, z_back + 0.015, u1 - u0 + 0.02, 0.03, 0.03, m["steel"], bevel=False)
    mb = MeshBuilder("awning_arms")
    for u in (u0 + 0.02, u1 - 0.02):
        mb.tube([wall.pt(u, z_back - 0.06, 0.0), wall.pt(u, z_front + 0.005, reach - 0.02)], 0.004, m["steel"], sides=6)
    mb.finish()


def _trolley(m, mb, x, y, rot=0.0, handle=None):
    """A shopping trolley: a wire basket on a wheeled chassis, the handle
    at the back (-X before `rot`). Added to `mb`, the handle as its own
    team-coloured part."""
    c, s = math.cos(rot), math.sin(rot)

    def at(px, py, pz):
        return (x + px * c - py * s, y + px * s + py * c, pz)

    wire, frame = m["mullion"], m["steel"]
    L, W, zb, zt = 0.1, 0.066, 0.055, 0.118

    def put(px, py, pz, sx, sy, sz, mat):
        mb.box(at(px, py, pz), (sx, sy, sz), mat, rot=(0, 0, rot))

    put(0, 0, zb, L, W, 0.004, wire)
    # The basket's sides: a grid of wires.
    for k in range(6):
        px = -L / 2 + L * k / 5
        for sy in (-1, 1):
            put(px, sy * W / 2, (zb + zt) / 2, 0.003, 0.003, zt - zb, wire)
    for k in range(4):
        py = -W / 2 + W * k / 3
        for sx in (-1, 1):
            put(sx * L / 2, py, (zb + zt) / 2, 0.003, 0.003, zt - zb, wire)
    for z in (zb + 0.02, zb + 0.04, zt):
        for sy in (-1, 1):
            put(0, sy * W / 2, z, L, 0.004, 0.004, wire)
        for sx in (-1, 1):
            put(sx * L / 2, 0, z, 0.004, W, 0.004, wire)
    # The chassis and the wheels.
    for sy in (-1, 1):
        put(0, sy * 0.022, 0.024, L + 0.01, 0.006, 0.006, frame)
        for px in (-0.04, 0.045):
            put(px, sy * 0.024, 0.01, 0.018, 0.007, 0.018, m["rubber"])
        put(-L / 2 - 0.006, sy * W / 2, (zb + zt + 0.02) / 2, 0.005, 0.005, zt - zb + 0.02, frame)
    put(0.0, 0.0, 0.04, 0.004, 0.004, 0.032, frame)
    put(-L / 2 - 0.012, 0, zt + 0.012, 0.014, W + 0.012, 0.014, handle or m["team"])


def _trolleys(m, x, y, n, rot=0.0, step=0.032):
    """A row of trolleys nested into each other, the first at (x, y)."""
    mb = MeshBuilder("trolleys")
    for k in range(n):
        _trolley(m, mb, x - k * step * math.cos(rot), y - k * step * math.sin(rot), rot)
    mb.finish()


def _parasol(m, x, y, h=0.32, r=0.13):
    """A café table under a team parasol, two chairs at it."""
    cylinder(0.035, 0.008, (x, y, 0.1), m["steel"], verts=14)
    cylinder(0.004, 0.1, (x, y, 0.05), m["steel"], verts=6)
    cylinder(0.005, h, (x, y, h / 2), m["mullion"], verts=6)
    cylinder(r, 0.06, (x, y, h - 0.02), m["team"], verts=8, radius_top=0.008, smooth=False)
    for a in (0.3, 0.3 + math.pi):
        cx, cy = x + 0.065 * math.cos(a), y + 0.065 * math.sin(a)
        box((0.04, 0.04, 0.008), (cx, cy, 0.06), m["steel"], rot=(0, 0, a), bevel=False)
        box((0.006, 0.04, 0.04), (cx + 0.02 * math.cos(a), cy + 0.02 * math.sin(a), 0.085), m["steel"], rot=(0, 0, a), bevel=False)
        cylinder(0.003, 0.056, (cx, cy, 0.028), m["steel"], verts=4, smooth=False)


# Buildings ---------------------------------------------------------------------


def library():
    """A public library: a reading room two storeys tall in clear glass
    under a thin cantilevered roof, its shelves, gallery, stair and reading
    tables showing through; a solid brick book stack beside it with slit
    windows and the sign; an entrance canopy folded like an open book in
    the team colour; flags, benches, planters, bicycles, trees and a book
    return about the paving."""
    m = _mats()
    mdl.dirt_patch(1.5, 1.5, seed=31, mat=m["plaza"])
    # The podium the reading room and the stack stand on, a flight of
    # steps across its front.
    _slab(m["concrete"], -1.16, 1.42, -0.88, 1.42, 0.0, 0.1)
    _slab(m["paver"], 0.45, 1.4, -0.86, -0.2, 0.1, 0.108, bevel=False)
    for k, (y0, y1) in enumerate(((-0.98, -0.88), (-1.08, -0.98))):
        _slab(m["concrete"], -0.78, 1.38, y0, y1, 0.0, 0.1 - 0.033 * (k + 1))

    # The reading room.
    X0, X1, Y0, Y1 = -1.1, 0.45, -0.8, 1.3
    F, H, G = 0.12, 1.28, 0.72  # floor, roof, gallery floor
    _slab(m["oak"], X0, X1, Y0, Y1, 0.1, F, bevel=False)
    _slab(m["interior"], X0, X1, Y1 - 0.03, Y1, F, H)
    _slab(m["interior"], X1 - 0.02, X1, -0.2, Y1, F, H)
    # The gallery along the back, its glass balustrade and the stair up.
    GY = 0.55
    _slab(m["render"], X0, X1 - 0.02, GY, Y1 - 0.03, G - 0.05, G)
    _slab(m["clear"], X0 + 0.02, 0.2, GY - 0.006, GY + 0.006, G, G + 0.11, bevel=False)
    cylinder(0.006, 0.2 - X0, ((X0 + 0.2) / 2, GY, G + 0.115), m["steel"], verts=6, rot=(0, math.radians(90), 0))
    mb = MeshBuilder("stair")
    steps, y_bot = 12, -0.32
    run, rise = (GY - y_bot) / steps, (G - F) / steps
    for k in range(steps):
        mb.box((0.32, y_bot + run * (k + 0.5), F + rise * (k + 1) - 0.006), (0.2, run + 0.006, 0.012), m["oak"])
    for x in (0.22, 0.42):
        mb.box((x, (y_bot + GY) / 2, (F + G) / 2 - 0.02), (0.012, math.hypot(GY - y_bot, G - F), 0.04), m["steel"], rot=(math.atan2(G - F, GY - y_bot), 0, 0))
    mb.tube([(0.215, y_bot, F + 0.16), (0.215, GY, G + 0.16)], 0.005, m["steel"])
    # Shelves on both floors along the back and up the stack's wall, low
    # shelves in rows on the floor, a long reading table and armchairs.
    for k, x in enumerate((-0.84, -0.37, 0.1)):
        _shelving(m, mb, x, Y1 - 0.068, F, 0.46, G - 0.06 - F, "-y", shelves=4, seed=10 + k)
        _shelving(m, mb, x, Y1 - 0.068, G, 0.46, H - 0.05 - G, "-y", shelves=4, seed=20 + k)
    _shelving(m, mb, X1 - 0.055, 0.92, G, 0.62, H - 0.05 - G, "-x", shelves=4, seed=30)
    for k, x in enumerate((-0.45, -0.12)):
        for f in ("-x", "+x"):
            dx = -0.035 if f == "-x" else 0.035
            _shelving(m, mb, x + dx, -0.12, F, 0.8, 0.3, f, shelves=2, seed=40 + 2 * k + (f == "+x"))
        mb.box((x, -0.12, F + 0.305), (0.15, 0.82, 0.012), m["render"])
    chairs = [(s * 0.1, dy, 0.0 if s < 0 else math.pi) for s in (-1, 1) for dy in (-0.3, -0.1, 0.1, 0.3)]
    _table(m, mb, -0.82, -0.12, 0.16, 0.86, F, chairs=chairs, lamps=3)
    for x in (-0.98, -0.72):
        mb.box((x, -0.64, F + 0.04), (0.14, 0.13, 0.06), m["upholstery"])
        mb.box((x, -0.58, F + 0.1), (0.14, 0.03, 0.12), m["upholstery"])
    mb.box((-0.85, -0.69, F + 0.003), (0.42, 0.18, 0.006), m["spines"][5])
    mb.finish()
    for x, y in ((-0.6, -0.3), (-0.6, GY), (0.1, GY)):
        cylinder(0.016, H - F, (x, y, (F + H) / 2), m["steel"], verts=10)
    for y in (-0.42, -0.12, 0.18):
        _pendant(m, -0.82, y, H, 0.98)
    for y in (-0.3, 0.1):
        _pendant(m, -0.28, y, H, 1.02)
    # The glass: clear, in a grid of slim mullions; doors under the canopy.
    left, front = Wall("-x", X0), Wall("-y", Y0)
    _glazing(m, left, Y0, Y1, F, H, cols=8, transoms=(G,))
    _glazing(m, front, X0, X1, F, H, cols=6, transoms=(G,))
    _glazing(m, Wall("+x", X1), Y0, -0.2, F, H, cols=2, transoms=(G,))
    cx = X0 + (X1 - X0) * 2.5 / 6
    _glass_doors(m, front, cx, F, w=0.24, h=0.4)
    box((0.04, 0.04, H - F), (X0, Y0, (F + H) / 2), m["mullion"], bevel=False)
    # The roof: a thin slab reaching out over the glass.
    RX0, RY0 = -1.38, -1.12
    _slab(m["render"], RX0, X1, RY0, 1.42, H, H + 0.07)
    # A green roof: sedum in clumps inside a gravel margin.
    _slab(m["gravel_roof"], RX0 + 0.05, X1 - 0.02, RY0 + 0.05, 1.37, H + 0.07, H + 0.082, bevel=False)
    _planted_mat(m["sedum"], RX0 + 0.14, X1 - 0.1, RY0 + 0.14, 1.28, H + 0.098)
    for x0, x1, y0, y1 in ((RX0, X1, RY0, RY0 + 0.03), (RX0, RX0 + 0.03, RY0, 1.42)):
        _slab(m["mullion"], x0, x1, y0, y1, H + 0.07, H + 0.09, bevel=False)
    for x, y in ((-0.82, -0.25), (-0.82, 0.35), (-0.25, 0.05)):
        _slab(m["concrete"], x - 0.17, x + 0.17, y - 0.12, y + 0.12, H + 0.07, H + 0.12)
        _slab(m["curtain"], x - 0.15, x + 0.15, y - 0.1, y + 0.1, H + 0.12, H + 0.14, bevel=False)
        for k in range(3):
            _slab(m["mullion"], x - 0.15 + 0.1 * k + 0.045, x - 0.15 + 0.1 * k + 0.055, y - 0.1, y + 0.1, H + 0.14, H + 0.148, bevel=False)

    # The entrance canopy, folded like an open book: white pages on a
    # team-coloured cover, spine out from the wall, on one slim column.
    cz, cl, half, tilt = 0.6, 0.48, 0.2, math.radians(13)
    cy = Y0 - cl / 2 + 0.02
    for s in (-1, 1):
        rot = (0, -s * tilt, 0)
        cover = half + 0.035
        box((cover, cl + 0.04, 0.014), (cx + s * cover / 2 * math.cos(tilt), cy - 0.01, cz + cover / 2 * math.sin(tilt)), m["team"], rot=rot)
        box((half, cl, 0.03), (cx + s * half / 2 * math.cos(tilt), cy, cz + half / 2 * math.sin(tilt) + 0.022), m["render"], rot=rot)
    cylinder(0.016, cl + 0.04, (cx, cy - 0.01, cz + 0.004), m["team"], verts=10, rot=(math.radians(90), 0, 0))
    cylinder(0.018, cz, (cx, Y0 - cl + 0.07, cz / 2), m["steel"], verts=10)
    cylinder(0.04, 0.02, (cx, Y0 - cl + 0.07, 0.01), m["concrete"], verts=12)

    # The book stack: brick, with staggered slit windows, a glazed ground
    # floor showing its shelves, and the sign.
    SX0, SX1, SY0, SY1, SH = X1, 1.42, -0.2, 1.42, 2.05
    _slab(m["mortar"], SX0, SX1, SY0 + 0.12, SY1, 0.1, SH)
    _slab(m["mortar"], SX0, SX1, SY0, SY0 + 0.12, 0.5, SH)
    for x0, x1 in ((SX0, 0.52), (1.36, SX1)):
        _slab(m["mortar"], x0, x1, SY0, SY0 + 0.12, 0.1, 0.5)
    sfront, sleft = Wall("-y", SY0), Wall("-x", SX0)
    slits = [(u, 0.62, 1.12) for u in (0.6, 0.82, 1.04, 1.26)] + [(u, 1.26, 1.76) for u in (0.71, 0.93, 1.15)]
    holes = [(u - 0.035, u + 0.035, z0, z1) for u, z0, z1 in slits] + [(0.52, 1.36, 0.2, 0.48)]
    masonry(sfront, SX0, SX1, 0.2, SH - 0.02, m["modern_brick"], block=(0.09, 0.03), proud=0.006, gap=0.007, holes=holes, seed=31, shade=0.08, rough=0.08)
    sfront.box((SX0 + SX1) / 2, 0.15, SX1 - SX0 + 0.02, 0.1, 0.03, m["concrete"])
    lit = {1, 4, 5}
    for k, (u, z0, z1) in enumerate(slits):
        sfront.box(u, (z0 + z1) / 2, 0.07, z1 - z0, 0.006, m["lit"] if k in lit else m["curtain"], out=0.0, bevel=False)
        for e in (-1, 1):
            sfront.box(u + e * 0.04, (z0 + z1) / 2, 0.012, z1 - z0 + 0.02, 0.03, m["concrete"], bevel=False)
        sfront.box(u, z0 - 0.01, 0.092, 0.02, 0.035, m["concrete"], bevel=False)
        sfront.box(u, z1 + 0.008, 0.092, 0.016, 0.03, m["concrete"], bevel=False)
    # The ground floor's window: shelves of books behind clear glass.
    _slab(m["interior"], 0.52, 1.36, SY0 + 0.1, SY0 + 0.12, 0.1, 0.5)
    mb = MeshBuilder("stack_shelves")
    for k, x in enumerate((0.73, 1.15)):
        _shelving(m, mb, x, SY0 + 0.075, 0.2, 0.38, 0.27, "-y", d=0.05, shelves=2, seed=50 + k, frame=m["render"])
    mb.finish()
    _slab(m["oak"], 0.52, 1.36, SY0, SY0 + 0.11, 0.1, 0.2, bevel=False)
    _glazing(m, sfront, 0.52, 1.36, 0.2, 0.48, cols=4)
    sfront.box(0.94, 0.5, 0.88, 0.04, 0.05, m["concrete"])
    sign(m, sfront, (SX0 + SX1) / 2, 1.9, w=0.8, h=0.12)
    _letters(m, sfront, (SX0 + SX1) / 2, 1.9, 0.68, 0.07, seed=3)
    # Its side above the reading room's roof.
    side_slits = [(u, 1.46, 1.8) for u in (0.0, 0.25, 0.5, 0.75, 1.0, 1.25)]
    holes = [(u - 0.035, u + 0.035, z0, z1) for u, z0, z1 in side_slits]
    masonry(sleft, SY0, SY1, H + 0.09, SH - 0.02, m["modern_brick"], block=(0.09, 0.03), proud=0.006, gap=0.007, holes=holes, seed=32, shade=0.08, rough=0.08)
    for k, (u, z0, z1) in enumerate(side_slits):
        sleft.box(u, (z0 + z1) / 2, 0.07, z1 - z0, 0.006, m["lit"] if k == 2 else m["curtain"], out=0.0, bevel=False)
        for e in (-1, 1):
            sleft.box(u + e * 0.04, (z0 + z1) / 2, 0.012, z1 - z0 + 0.02, 0.03, m["concrete"], bevel=False)
        sleft.box(u, z0 - 0.01, 0.092, 0.02, 0.035, m["concrete"], bevel=False)
    sign(m, sleft, 0.62, 1.92, w=0.9, h=0.1)
    _letters(m, sleft, 0.62, 1.92, 0.76, 0.06, seed=4)
    flat_roof(m, SX0, SX1, SY0, SY1, SH, seed=31, units=2)

    # The paving: flags, planters, benches, bicycles, trees, a book return
    # and a street light.
    for x in (0.72, 0.98, 1.24):
        flagpole(m, x, -1.32, h=1.15, w=0.3, fh=0.19)
    planter(m, -0.98, -1.24, seed=31)
    planter(m, 0.22, -1.26, sx=0.26, seed=32)
    _book_return(m, -0.14, -1.24)
    for x in (-0.3, 0.42):
        bollard(m, x, -1.36)
    _bench(m, 0.78, -0.52)
    _bench(m, 1.16, -0.52)
    planter(m, 1.24, -0.32, sx=0.24, sy=0.14, seed=33)
    _bike_rack(m, -1.32, -0.25, n=4, gap=0.13, paints=(m["car_paint_red"], None, m["car_green"], m["car_paint"]))
    for y, seed in ((0.42, 34), (1.08, 35)):
        _tree_grate(m, -1.32, y)
        _tree(m, -1.33, y, h=0.82, r=0.19, seed=seed)
    _bench(m, -1.32, -0.78, rot=math.radians(90))
    street_light(m, -1.38, 1.38, turn=math.radians(-45))


def university():
    """A modern campus block on a raised forecourt: a concrete-framed
    faculty slab with ribbon windows on pilotis along the back, a slender
    stair tower with clocks and a team crown at its end, a round lecture
    hall in brick and concrete fins under a zinc dome, a brick teaching
    wing bearing the crest, and a forecourt with flags, a weathering-steel
    sculpture, benches and trees above a flight of steps."""
    m = _mats()
    mdl.dirt_patch(1.5, 1.5, seed=41, mat=m["plaza"])
    P = 0.12  # the forecourt's height
    _slab(m["concrete"], -1.42, 1.42, -1.0, 1.42, 0.0, P)
    _slab(m["paver"], -1.4, 1.4, -0.98, 1.4, P, P + 0.008, bevel=False)
    for k in range(3):
        y1 = -1.0 - 0.08 * k
        _slab(m["concrete"], -0.14, 0.62, y1 - 0.08, y1, 0.0, P - 0.03 * (k + 1))
    for x0, x1, y0, y1 in ((-1.4, -1.14, -0.98, 0.62), (-1.4, -0.2, -1.4, -1.02)):
        _slab(m["grass"], x0, x1, y0, y1, P if y0 > -1.0 else 0.0, (P if y0 > -1.0 else 0.0) + 0.016, bevel=False)
    _slab(m["concrete"], -1.4, -0.16, -1.04, -1.0, 0.0, P + 0.04)

    # The faculty slab: a glazed lobby on pilotis, three floors of ribbon
    # windows in a concrete frame above.
    FX0, FX1, FY0, FY1 = -1.0, 1.42, 0.5, 1.42
    G = 0.55
    T = G + 3 * 0.4
    _slab(tint(m["concrete"], 0.8), FX0 + 0.02, FX1, FY0 + 0.2, FY1, P, G)
    lobby = Wall("-y", FY0 + 0.2)
    curtain_wall(m, lobby, FX0 + 0.04, FX1 - 0.02, P, G - 0.02, cols=12, rows=2, lit={(2, 0), (5, 0), (6, 0), (9, 1), (7, 1)})
    _glass_doors(m, lobby, 0.14, P, w=0.26, h=0.3)
    for x in (-0.86, -0.46, -0.06, 0.34, 0.74, 1.14):
        cylinder(0.04, G - P, (x, FY0 + 0.06, (P + G) / 2), m["concrete"], verts=14)
    _slab(tint(m["concrete"], 0.85), FX0, FX1, FY0, FY1, G, T)
    front, end = Wall("-y", FY0), Wall("-x", FX0)
    for f in range(3):
        z = G + 0.4 * f
        front.box((FX0 + FX1) / 2, z + 0.08, FX1 - FX0, 0.16, 0.02, m["render"])
        ribbon_windows(m, front, FX0 + 0.03, FX1 - 0.03, z + 0.27, h=0.2, panes=14, lit={(3 + 5 * f) % 14, (8 + 3 * f) % 14})
    concrete_frame(m, front, FX0, FX1, G, T, bays=6, floors=3)
    front.box(0.4, G + 0.88, 1.1, 0.11, 0.02, m["team"], out=0.055)
    front.box(0.4, G + 0.88, 1.12, 0.13, 0.012, m["mullion"], out=0.05, bevel=False)
    _letters(m, front, 0.4, G + 0.88, 0.96, 0.06, seed=5, out=0.075)
    for f in range(3):
        z = G + 0.4 * f
        for u0, u1 in ((FY0 + 0.02, 0.7), (1.12, FY1 - 0.02)):
            end.box((u0 + u1) / 2, z + 0.08, u1 - u0, 0.16, 0.02, m["render"])
            ribbon_windows(m, end, u0 + 0.02, u1, z + 0.27, h=0.2, panes=1 if u1 - u0 < 0.25 else 2)
    flat_roof(m, FX0, FX1, FY0, FY1, T, seed=41, units=3)

    # The stair tower at the slab's end, rising above it: board-marked
    # concrete, a tall slot of glass up the stair, clocks and a team crown.
    tx0, tx1, ty0, ty1, th = -1.38, -1.0, 0.7, 1.12, 2.72
    _slab(m["dark_concrete"], tx0, tx1, ty0, ty1, P, th)
    tleft, tfront = Wall("-x", tx0), Wall("-y", ty0)
    for wall, a, b in ((tleft, ty0, ty1), (tfront, tx0, tx1)):
        for k in range(1, int((th - P) / 0.1)):
            wall.box((a + b) / 2, P + 0.1 * k, b - a - 0.02, 0.006, 0.004, tint(m["dark_concrete"], 0.85), out=-0.002, bevel=False)
    slot = (ty0 + ty1) / 2
    tleft.box(slot, 1.3, 0.1, 1.8, 0.012, m["curtain"], out=0.0, bevel=False)
    for k in range(10):
        z = 0.41 + 0.19 * k
        tleft.box(slot, z, 0.12, 0.02, 0.03, m["mullion"], bevel=False)
        if k in (2, 5, 7):
            tleft.box(slot, z + 0.095, 0.08, 0.16, 0.006, m["lit"], out=0.012, bevel=False)
    for e in (-1, 1):
        tleft.box(slot + e * 0.06, 1.3, 0.02, 1.82, 0.035, m["mullion"], bevel=False)
    _glass_doors(m, tfront, (tx0 + tx1) / 2, P, w=0.2, h=0.3)
    for wall, u in ((tleft, slot), (tfront, (tx0 + tx1) / 2)):
        _clock(m, wall, u, th - 0.32, r=0.1)
    _slab(m["team"], tx0 - 0.01, tx1 + 0.01, ty0 - 0.01, ty1 + 0.01, th - 0.14, th - 0.06, bevel=False)
    for wall, u in ((tleft, slot), (tfront, (tx0 + tx1) / 2)):
        _letters(m, wall, u, th - 0.1, 0.3, 0.04, seed=6, out=0.01)
    _slab(m["concrete"], tx0 - 0.04, tx1 + 0.04, ty0 - 0.04, ty1 + 0.04, th - 0.06, th)
    cylinder(0.008, 0.2, ((tx0 + tx1) / 2, (ty0 + ty1) / 2, th + 0.1), m["steel"], verts=6)

    # The lecture hall: a drum of brick between concrete fins, a band of
    # clerestory glass, a team fascia and a shallow zinc dome; a glass link
    # to the slab.
    dx, dy, r, dz = -0.55, -0.38, 0.56, 0.88
    cylinder(r - 0.006, dz - P, (dx, dy, (P + dz) / 2), m["mortar"], verts=48)
    mb = MeshBuilder("drum_bricks")
    bricks, rng = variants(m["modern_brick"], 0.08), random.Random(41)
    courses = round((dz - P) / 0.032)
    ch, n = (dz - P) / courses, round(2 * math.pi * r / 0.09)
    for c in range(courses):
        for k in range(n):
            a = 2 * math.pi * (k + 0.5 * (c % 2)) / n
            mb.box((dx + r * math.cos(a), dy + r * math.sin(a), P + ch * (c + 0.5)), (0.014, 2 * math.pi * r / n - 0.007, ch - 0.007), rng.choice(bricks), rot=(0, 0, a))
    mb.finish()
    cylinder(r - 0.01, 0.13, (dx, dy, dz + 0.065), m["curtain"], verts=48)
    for k in range(24):
        a = 2 * math.pi * k / 24
        box((0.012, 0.012, 0.13), (dx + r * math.cos(a), dy + r * math.sin(a), dz + 0.065), m["mullion"], rot=(0, 0, a), bevel=False)
    for k in range(16):
        a = 2 * math.pi * (k + 0.5) / 16
        box((0.07, 0.03, dz - P + 0.13), (dx + (r + 0.02) * math.cos(a), dy + (r + 0.02) * math.sin(a), (P + dz + 0.13) / 2), m["concrete"], rot=(0, 0, a))
    cylinder(r + 0.08, 0.05, (dx, dy, dz + 0.155), m["team"], verts=48)
    cylinder(r + 0.05, 0.03, (dx, dy, dz + 0.195), m["concrete"], verts=48)
    sphere(r - 0.04, (dx, dy, dz + 0.2), m["zinc"], scale=(1, 1, 0.34), subdiv=4)
    for k in range(12):
        ring(r - 0.04, 0.005, (dx, dy, dz + 0.2), tint(m["zinc"], 0.85), rot=(math.radians(90), 0, math.pi * k / 12), segments=40).scale = (1, 0.34, 1)
    cylinder(0.08, 0.06, (dx, dy, dz + 0.37), m["curtain"], verts=16)
    cylinder(0.095, 0.02, (dx, dy, dz + 0.41), m["concrete"], verts=16)
    # Its doors toward the forecourt, under a team canopy.
    a = math.radians(-45)
    ex, ey = dx + (r + 0.005) * math.cos(a), dy + (r + 0.005) * math.sin(a)
    box((0.02, 0.16, 0.3), (ex, ey, P + 0.15), m["curtain"], rot=(0, 0, a), bevel=False)
    box((0.03, 0.012, 0.3), (ex, ey, P + 0.15), m["steel"], rot=(0, 0, a), bevel=False)
    cx2, cy2 = dx + (r + 0.12) * math.cos(a), dy + (r + 0.12) * math.sin(a)
    box((0.26, 0.34, 0.03), (cx2, cy2, P + 0.36), m["concrete"], rot=(0, 0, a))
    box((0.27, 0.35, 0.012), (cx2, cy2, P + 0.34), m["team"], rot=(0, 0, a), bevel=False)
    _slab(tint(m["concrete"], 0.8), -0.72, -0.38, 0.12, FY0 + 0.2, P, 0.52)
    curtain_wall(m, Wall("-x", -0.72), 0.14, FY0 + 0.2, P, 0.52, cols=3, rows=1, lit={(1, 0)})
    _slab(m["render"], -0.76, -0.34, 0.1, FY0 + 0.2, 0.52, 0.56)

    # The teaching wing down the side: brick, two floors of ribbon windows,
    # the crest on its end.
    WX0, WX1, WY0, WY1, WH = 0.62, 1.42, -0.95, FY0, 1.0
    _slab(m["mortar"], WX0, WX1, WY0, WY1, P, WH)
    wleft, wfront = Wall("-x", WX0), Wall("-y", WY0)
    bands = ((0.25, 0.45), (0.68, 0.88))
    holes = [(WY0 + 0.06, WY1 - 0.04, z0, z1) for z0, z1 in bands]
    masonry(wleft, WY0, WY1, P, WH, m["modern_brick"], block=(0.09, 0.03), proud=0.006, gap=0.007, holes=holes, seed=42, shade=0.08, rough=0.08)
    holes = [(WX0 + 0.06, WX1 - 0.06, 0.25, 0.45), (1.15, 1.38, 0.62, 0.92)]
    masonry(wfront, WX0, WX1, P, WH, m["modern_brick"], block=(0.09, 0.03), proud=0.006, gap=0.007, holes=holes, seed=43, shade=0.08, rough=0.08)
    for z0, z1 in bands:
        ribbon_windows(m, wleft, WY0 + 0.06, WY1 - 0.04, (z0 + z1) / 2, h=z1 - z0, panes=8, lit=(2, 5) if z0 < 0.5 else (6,))
        wleft.box((WY0 + WY1) / 2 + 0.01, z0 - 0.02, WY1 - WY0 - 0.08, 0.03, 0.04, m["concrete"])
    ribbon_windows(m, wfront, WX0 + 0.06, WX1 - 0.06, 0.35, h=0.2, panes=4, lit=(1,))
    wfront.box((WX0 + WX1) / 2, 0.23, WX1 - WX0 - 0.1, 0.03, 0.04, m["concrete"])
    ribbon_windows(m, wfront, 1.15, 1.38, 0.77, h=0.3, panes=2)
    _crest(m, wfront, 0.86, 0.75, s=0.3)
    for wall, a, b in ((wleft, WY0, WY1), (wfront, WX0, WX1)):
        wall.box((a + b) / 2, WH - 0.03, b - a + 0.02, 0.06, 0.02, m["concrete"])
    flat_roof(m, WX0, WX1, WY0, WY1, WH, seed=43, units=1)

    # The forecourt: flags at the head of the steps, a sculpture, benches,
    # trees, bicycles and a street light.
    for x in (0.0, 0.24, 0.48):
        flagpole(m, x, -0.88, h=1.2, w=0.28, fh=0.18)
    # The sculpture: two weathering-steel rings locked into each other.
    box((0.16, 0.16, 0.06), (0.24, -0.38, P + 0.03), m["concrete"])
    for turn in (-45, 45):
        ring(0.14, 0.02, (0.24, -0.38, P + 0.21), m["corten"], rot=(math.radians(90), 0, math.radians(turn)), segments=36)
    for y in (-0.05, 0.25):
        _bench(m, 0.05, y, rot=math.radians(90))
        _bench(m, 0.5, y, rot=math.radians(90))
    for y, seed in ((-0.72, 44), (0.34, 45)):
        _tree(m, -1.27, y, h=0.85 + 0.05 * (y > 0), r=0.19, seed=seed)
    _tree(m, -1.22, -1.22, h=0.72, r=0.17, seed=46)
    hedge = box((1.1, 0.1, 0.12), (-0.78, -1.11, 0.06), m["hedge"])
    lumpy(hedge, strength=0.02, size=0.05, seed=47)
    _bike_rack(m, 1.0, -1.2, n=4, gap=0.12, rot=math.radians(90), paints=(m["car_paint"], m["car_paint_red"], None, m["car_green"]))
    for x in (0.7, 1.3):
        bollard(m, x, -1.38)
    street_light(m, 1.36, -1.36, turn=math.radians(135))


def _door(m, wall, u, z0, w=0.11, h=0.32):
    """A shop's glass door: a steel frame round clear glass, a pull."""
    for e in (-1, 1):
        wall.box(u + e * (w / 2 - 0.008), z0 + h / 2, 0.016, h, 0.022, m["steel"], bevel=False)
    for z in (z0 + 0.012, z0 + h - 0.008):
        wall.box(u, z, w, 0.016 if z > z0 + 0.1 else 0.024, 0.022, m["steel"], bevel=False)
    wall.box(u + w / 2 - 0.03, z0 + h * 0.5, 0.008, 0.08, 0.012, m["mullion"], out=0.022, bevel=False)


def _shop(m, wall, u0, u1, depth, kind, seed=0, stripes=False):
    """One shop's front on a wall: clear glass with a door, the shop inside
    lit and stocked by `kind` (None: the glass looks into a shop whose
    front is on another wall), a sign on the fascia and a team awning."""
    rng = random.Random(seed)
    zf, zg, zt = 0.035, 0.44, 0.6  # floor, top of the glass, top of the fascia
    mid, w = (u0 + u1) / 2, u1 - u0
    facing = ("-" if wall.sign < 0 else "+") + wall.axis
    if kind is not None:
        # Inside: a lit back wall, then the stock.
        wall.box(mid, (zf + zt) / 2, w, zt - zf, 0.01, m[f"shop_{kind}"], out=-depth, bevel=False)
        mb = MeshBuilder("shop")
        bx, by, _ = wall.pt(mid, 0.0, -depth + 0.05)
        goods = m["spines"]
        if kind == "books":
            _shelving(m, mb, bx, by, zf, w - 0.06, 0.38, facing, d=0.06, shelves=3, seed=seed)
            p = wall.pt(mid, zf + 0.06, -depth * 0.4)
            mb.box(p, (0.1, 0.24, 0.12) if wall.axis == "x" else (0.24, 0.1, 0.12), m["oak"])
        elif kind == "fashion":
            _shelving(m, mb, bx, by, zf, w - 0.06, 0.38, facing, d=0.06, shelves=2, seed=seed, frame=m["render"], widths=(0.03, 0.05), heights=(0.2, 0.4))
            for k, f in enumerate((0.3, 0.7)):
                uu = u0 + w * f
                mb.tube([wall.pt(uu - 0.08, 0.27, -depth * 0.45), wall.pt(uu + 0.08, 0.27, -depth * 0.45)], 0.004, m["steel"], sides=6)
                for e in (-1, 1):
                    p = wall.pt(uu + e * 0.08, zf + 0.12, -depth * 0.45)
                    mb.box(p, (0.006, 0.006, 0.24), m["steel"])
                for j in range(7):
                    q = wall.pt(uu - 0.065 + 0.13 * j / 6, 0.19, -depth * 0.45)
                    size = (0.008, 0.05, 0.14) if wall.axis == "y" else (0.05, 0.008, 0.14)
                    mb.box(q, size, goods[(j * 3 + k) % len(goods)])
        elif kind == "grocer":
            _shelving(m, mb, bx, by, zf, w - 0.06, 0.36, facing, d=0.07, shelves=3, seed=seed, frame=m["render"], widths=(0.02, 0.035), heights=(0.5, 0.8))
        elif kind == "cafe":
            p = wall.pt(mid, zf + 0.07, -depth + 0.1)
            mb.box(p, (0.08, w - 0.12, 0.14) if wall.axis == "x" else (w - 0.12, 0.08, 0.14), m["oak"])
            for k in range(3):
                q = wall.pt(u0 + w * (k + 1) / 4, zf + 0.34, -depth + 0.012)
                mb.box(q, (0.006, 0.12, 0.08) if wall.axis == "x" else (0.12, 0.006, 0.08), m["rubber"])
            for f in (0.25, 0.75):
                _table(m, mb, *wall.pt(u0 + w * f, 0.0, -depth * 0.35)[:2], 0.08, 0.08, zf, h=0.13)
        mb.finish()
    # The front: clear glass, a door, the fascia and its sign, the awning.
    _glazing(m, wall, u0, u1, zf, zg, cols=max(2, round(w / 0.16)))
    if kind is not None:
        _door(m, wall, u0 + 0.08 if rng.random() < 0.5 else u1 - 0.08, zf)
    wall.box(mid, (zg + zt) / 2, w + 0.02, zt - zg, 0.03, m["dark_concrete"], out=-0.01)
    sign(m, wall, mid, 0.53, w=w * 0.74, h=0.09)
    _letters(m, wall, mid, 0.53, w * 0.62, 0.05, seed=seed)
    _awning(m, wall, u0 + 0.015, u1 - 0.015, 0.47, 0.41, 0.16, stripes=stripes)


def _vault_strip(mb, x0, x1, y, zs, r, mat, a0, a1, t=0.012):
    """A strip of a barrel vault along X between angles a0 and a1."""
    p0 = (y - r * math.cos(a0), zs + r * math.sin(a0))
    p1 = (y - r * math.cos(a1), zs + r * math.sin(a1))
    q0 = (y - (r + t) * math.cos(a0), zs + (r + t) * math.sin(a0))
    q1 = (y - (r + t) * math.cos(a1), zs + (r + t) * math.sin(a1))
    inner = [(x0, p0[0], p0[1]), (x1, p0[0], p0[1]), (x1, p1[0], p1[1]), (x0, p1[0], p1[1])]
    outer = [(x0, q0[0], q0[1]), (x1, q0[0], q0[1]), (x1, q1[0], q1[1]), (x0, q1[0], q1[1])]
    mb.hexa(inner + outer, mat)


def _galleria_vault(m, x0, x1, y, zs, r, ribs=8, segs=12):
    """A glass barrel vault along X from x0 to x1 centred on y, springing
    at zs: panes between steel ribs, purlins and a ridge, and a glazed
    half-round end at x0 (the end the camera sees)."""
    mb = MeshBuilder("vault")
    for k in range(segs):
        _vault_strip(mb, x0, x1, y, zs, r, m["curtain"], math.pi * k / segs, math.pi * (k + 1) / segs)
    arc = [(y - (r + 0.014) * math.cos(math.pi * k / 24), zs + (r + 0.014) * math.sin(math.pi * k / 24)) for k in range(25)]
    for k in range(ribs + 1):
        x = x0 + (x1 - x0) * k / ribs
        mb.tube([(x, py, pz) for py, pz in arc], 0.008, m["mullion"], sides=6)
    for k in (2, 4, 6, 8, 10):
        a = math.pi * k / 12
        py, pz = y - (r + 0.016) * math.cos(a), zs + (r + 0.016) * math.sin(a)
        mb.tube([(x0, py, pz), (x1, py, pz)], 0.006, m["mullion"], sides=6)
    # The half-round end: glass strips with slanted tops under the rib.
    cols = 8
    for k in range(cols):
        ua, ub = y - r + 2 * r * k / cols, y - r + 2 * r * (k + 1) / cols
        za = zs + math.sqrt(max(0.0, r * r - (ua - y) ** 2))
        zb = zs + math.sqrt(max(0.0, r * r - (ub - y) ** 2))
        pts = [(x0 - 0.004, ua, zs), (x0 - 0.004, ub, zs), (x0 - 0.004, ub, zb), (x0 - 0.004, ua, za)]
        mb.hexa(pts + [(x0 + 0.008, p[1], p[2]) for p in pts], m["curtain"])
        if 0 < k:
            mb.box((x0 - 0.008, ua, (zs + za) / 2), (0.016, 0.012, za - zs), m["mullion"])
    for k in range(1, 3):
        zz = zs + r * k / 3
        half = math.sqrt(max(0.0, r * r - (zz - zs) ** 2))
        mb.box((x0 - 0.008, y, zz), (0.016, 2 * half, 0.012), m["mullion"])
    mb.finish()


def market():
    """A shopping arcade: two storeys of shops round a galleria under a
    glass barrel vault, its tall arched glass front facing the plaza under
    a team canopy; along the car park a row of shopfronts, each with its
    own team sign and awning (a bookshop, a grocer, a fashion shop, a
    café), the goods showing through the glass; café tables under team
    parasols, a trolley shelter, parked cars, a pylon sign, trees and
    street lights."""
    m = _mats()
    mdl.dirt_patch(1.5, 1.5, seed=51, mat=m["plaza"])
    BX0, BX1, BY0, BY1 = -0.62, 1.42, -0.42, 1.42
    G, T, D = 0.6, 1.12, 0.3  # top of the shops, the roof, the shops' depth

    # The ground: a car park in front, pavements and a plaza to the side.
    _slab(m["asphalt"], -1.4, 1.4, -1.4, -0.62, 0.0, 0.014, bevel=False)
    _slab(m["paver"], -0.82, BX1, -0.6, BY0, 0.0, 0.035)
    _slab(m["paver"], -1.4, BX0, -0.6, 1.4, 0.0, 0.035)
    _slab(m["concrete"], -1.4, 1.4, -0.64, -0.6, 0.0, 0.04)
    for k in range(7):
        x = -0.55 + 0.27 * k
        _slab(m["line"], x - 0.006, x + 0.006, -1.1, -0.66, 0.014, 0.017, bevel=False)
    _slab(m["line"], -0.55, 1.07, -1.106, -1.094, 0.014, 0.017, bevel=False)

    # The building: shops along two sides at the foot, offices above.
    _slab(m["terrazzo"], BX0, BX1, BY0, BY0 + D, 0.0, 0.035, bevel=False)
    _slab(m["terrazzo"], BX0, BX0 + D, BY0 + D, BY1, 0.0, 0.035, bevel=False)
    _slab(tint(m["concrete"], 0.8), BX0 + D, BX1, BY0 + D, BY1, 0.0, G)
    _slab(tint(m["dark_concrete"], 0.6), BX0, BX1, BY0, BY1, G, T)
    front, left = Wall("-y", BY0), Wall("-x", BX0)
    bays = [-0.62, -0.11, 0.4, 0.91, 1.42]
    kinds = ("cafe", "books", "grocer", "fashion")
    for k in range(4):
        _shop(m, front, bays[k] + 0.025, bays[k + 1] - 0.025, D, kinds[k], seed=60 + k, stripes=k % 2 == 1)
    for u in bays:
        _slab(m["render"], max(u - 0.025, BX0), min(u + 0.025, BX1), BY0, BY0 + D, 0.035, G)
    gy0, gy1 = 0.4, 0.96  # the galleria's front
    _shop(m, left, BY0 + 0.025, BY0 + D - 0.025, D, None, seed=64)
    _shop(m, left, BY0 + D + 0.025, gy0 - 0.05, D, "fashion", seed=65, stripes=True)
    _shop(m, left, gy1 + 0.05, BY1 - 0.05, D, "books", seed=66)
    for u0, u1 in ((BY0 + D - 0.025, BY0 + D + 0.025), (gy0 - 0.05, gy0), (gy1, gy1 + 0.05), (BY1 - 0.05, BY1)):
        _slab(m["render"], BX0, BX0 + D, u0, u1, 0.035, G)
    # The offices: a ribbon of windows behind aluminium fins, the arcade's
    # name in a big sign.
    for wall, u0, u1 in ((front, BX0 + 0.06, 0.4), (left, BY0 + 0.06, gy0 - 0.06), (left, gy1 + 0.06, BY1 - 0.06)):
        ribbon_windows(m, wall, u0, u1, 0.86, h=0.2, panes=max(1, round((u1 - u0) / 0.16)), lit=(1, 4))
        n = max(2, round((u1 - u0) / 0.08))
        for k in range(n + 1):
            wall.box(u0 + (u1 - u0) * k / n, 0.86, 0.012, 0.26, 0.06, m["mullion"], bevel=False)
    for wall, a, b, holes in (
        (front, BX0, BX1, ((BX0 + 0.04, 0.42, 0.75, 0.97), (0.48, 1.38, 0.75, 0.97))),
        (left, BY0, BY1, ((BY0 + 0.04, gy0 - 0.04, 0.75, 0.97), (gy0 - 0.05, gy1 + 0.05, G, T), (gy1 + 0.04, BY1 - 0.04, 0.75, 0.97))),
    ):
        masonry(wall, a, b, G + 0.03, T, m["cladding"], block=(0.26, 0.14), proud=0.008, gap=0.006, holes=holes, seed=52, shade=0.05, rough=0.0)
    sign(m, front, 0.93, 0.86, w=0.86, h=0.18)
    _letters(m, front, 0.93, 0.86, 0.72, 0.1, seed=7)
    for wall, a, b in ((front, BX0, BX1), (left, BY0, BY1)):
        wall.box((a + b) / 2, G + 0.01, b - a + 0.02, 0.03, 0.03, m["concrete"])
    flat_roof(m, BX0, BX1, BY0, BY1, T, seed=51, units=0)
    # Solar panels in rows on the roof beside the vault, tilted to the sun.
    mb = MeshBuilder("solar")
    for y in (-0.24, 0.0, 0.22):
        for x0, x1 in ((-0.5, 0.36), (0.46, 1.32)):
            z = T + 0.11
            mb.box(((x0 + x1) / 2, y, z), (x1 - x0, 0.17, 0.012), m["pv"], rot=(math.radians(20), 0, 0))
            for k in range(1, 6):
                xx = x0 + (x1 - x0) * k / 6
                mb.box((xx, y, z + 0.007), (0.006, 0.168, 0.003), m["mullion"], rot=(math.radians(20), 0, 0))
            mb.box(((x0 + x1) / 2, y - 0.083 * math.cos(math.radians(20)), z - 0.03), (x1 - x0, 0.01, 0.012), m["mullion"])
            for xx in (x0 + 0.06, x1 - 0.06):
                mb.box((xx, y + 0.05, T + 0.08), (0.012, 0.012, 0.09), m["steel"])
                mb.box((xx, y - 0.05, T + 0.055), (0.012, 0.012, 0.04), m["steel"])
    mb.finish()
    for x, y in ((0.3, 1.2), (1.1, 1.22)):
        box((0.3, 0.22, 0.16), (x, y, T + 0.12), m["steel"])
        cylinder(0.07, 0.02, (x + 0.06, y, T + 0.205), m["rubber"], verts=12)

    # The galleria: a tall arched glass front under a team canopy, the
    # glass vault running back over the roof.
    gy, gr, zs = (gy0 + gy1) / 2, (gy1 - gy0) / 2, T + 0.08
    curtain_wall(m, left, gy0, gy1, 0.035, zs, cols=4, rows=4, lit={(1, 0), (2, 0), (1, 1), (2, 1)})
    _glass_doors(m, left, gy, 0.035, w=0.26, h=0.3)
    for u in (gy0 - 0.025, gy1 + 0.025):
        left.box(u, (zs + 0.0) / 2, 0.05, zs, 0.05, m["concrete"])
    for y0, y1 in ((gy0 - 0.05, gy0), (gy1, gy1 + 0.05)):
        _slab(m["concrete"], BX0, 1.2, y0, y1, T, zs)
    _galleria_vault(m, BX0, 1.2, gy, zs, gr)
    # The canopy over the doors: concrete, edged in the team colour, the
    # arcade's name along its front.
    cx0, cy0, cy1 = BX0 - 0.34, gy0 - 0.08, gy1 + 0.08
    _slab(m["concrete"], cx0, BX0, cy0, cy1, 0.5, 0.54)
    _slab(m["team"], cx0 - 0.012, cx0 + 0.02, cy0 - 0.012, cy1 + 0.012, 0.48, 0.56)
    for y0, y1 in ((cy0 - 0.012, cy0), (cy1, cy1 + 0.012)):
        _slab(m["team"], cx0, BX0, y0, y1, 0.48, 0.56, bevel=False)
    _letters(m, Wall("-x", cx0 - 0.012), gy, 0.52, 0.5, 0.045, seed=8, out=0.0)

    # The car park: cars in some bays, a stray trolley, the trolley shelter,
    # the pylon sign and street lights.
    for k, p in ((0, m["car_paint_red"]), (1, m["car_white"]), (3, m["car_paint"]), (5, m["car_silver"])):
        car(m, -0.415 + 0.27 * k, -0.86, rot=math.radians(90 if k % 2 else -90), paint_mat=p)
    mb = MeshBuilder("stray")
    _trolley(m, mb, 0.14, -0.95, rot=math.radians(70))
    mb.finish()
    # The shelter: a glass roof on steel posts with a team sign, trolleys
    # nested under it.
    sx0, sx1, sy = -1.32, -0.74, -0.95
    for x in (sx0 + 0.02, sx1 - 0.02):
        for y in (sy - 0.06, sy + 0.06):
            cylinder(0.008, 0.2, (x, y, 0.1), m["steel"], verts=6)
    _slab(m["curtain"], sx0, sx1, sy - 0.08, sy + 0.08, 0.2, 0.212, bevel=False)
    _slab(m["team"], sx0, sx1, sy - 0.09, sy - 0.08, 0.19, 0.225, bevel=False)
    _trolleys(m, sx1 - 0.08, sy, 12, rot=0.0, step=0.034)
    # The pylon sign at the corner of the car park.
    px, py = 1.28, -0.88
    box((0.2, 0.12, 0.06), (px, py, 0.03), m["concrete"])
    box((0.16, 0.07, 1.36), (px, py, 0.06 + 0.68), m["render"])
    pfront, pleft = Wall("-y", py - 0.035), Wall("-x", px - 0.08)
    for wall, u in ((pfront, px), (pleft, py)):
        w = 0.16 if wall is pfront else 0.07
        wall.box(u, 1.2, w + 0.004, 0.36, 0.01, m["team"], out=0.0, bevel=False)
        for k in range(3):
            wall.box(u, 0.5 + 0.17 * k, w - 0.03, 0.12, 0.008, m["line"], out=0.0, bevel=False)
            wall.box(u, 0.5 + 0.17 * k, (w - 0.03) * 0.6, 0.03, 0.004, m["team"], out=0.008, bevel=False)
    p = pfront.pt(px, 1.24, 0.012)
    ring(0.04, 0.009, p, m["line"], rot=(math.radians(90), 0, 0), segments=24)
    _letters(m, pfront, px, 1.1, 0.12, 0.035, seed=9, out=0.01)
    for x in (-0.3, 0.8):
        street_light(m, x, -1.36, turn=math.radians(90))

    # The plaza: café tables under team parasols, planters, a bench,
    # bicycles, bollards and trees.
    for x, y in ((-1.02, -0.36), (-1.02, -0.06), (-1.26, -0.2)):
        _parasol(m, x, y)
    for y in (0.26, 1.1):
        planter(m, -0.95, y, sx=0.18, sy=0.24, seed=int(y * 10) + 51)
    for y in (0.5, 0.68, 0.86):
        bollard(m, -1.12, y)
    _bench(m, -1.3, 0.95, rot=math.radians(90))
    _bike_rack(m, -1.0, 1.3, n=3, gap=0.12, paints=(m["car_paint"], None, m["car_paint_red"]))
    for y, seed in ((0.3, 52), (1.3, 53)):
        _tree_grate(m, -1.3, y)
        _tree(m, -1.3, y, h=0.8, r=0.19, seed=seed)
    street_light(m, -1.36, -0.5, turn=math.radians(0))
