"""Antiquity's Asian buildings (the `ancient` era, which covers the Ancient
and Classical Ages): early imperial East Asia, older and plainer than the
curved-eave Asian look of later ages. Rammed-earth walls and terraces in
pale loess, timber halls of oxblood posts and lime-washed walls on stamped
earth platforms, under straight hipped or gabled roofs of grey round tiles
or thick thatch; simple bracket sets, straight-barred windows, paired gate
towers (que), granaries raised on stilts, a bronze-casting yard, a thatched
shrine on posts. Team colour goes on banners, lacquered door leaves,
hangings and shields.

`render_all` registers each builder here under its building's name with
the culture and the era (`town_center_asian` -> `town_center_asian_ancient`).
See `render_all.py`, "Eras". Materials are named `anc_as_*`, since
`kit.paint` keeps one material per name.
"""

import math
import random

import fields
import kit
import models as mdl
from mathutils import Vector
from mathutils import noise as mnoise
from kit import (
    MeshBuilder,
    RoofFace,
    Wall,
    box,
    cylinder,
    lumpy,
    masonry,
    paint,
    ring,
    sphere,
    tiled_gable,
    tiled_hip,
    tiled_lean_to,
    tint,
)

# Heights of the looks that stand taller than the plain ones (`render_all`).
TOPS = {}
# Portrait framing where the look differs: look-at target and framed size.
PORTRAIT_FRAMING = {}


def mats():
    """The buildings' palette plus Antiquity's Asian materials."""
    m = mdl.BM()
    m.update(
        {
            "loess": paint("anc_as_loess", (0.5, 0.37, 0.21), (0.36, 0.26, 0.14), scale=6),
            "earth": paint("anc_as_earth", (0.6, 0.41, 0.22), (0.42, 0.28, 0.14), scale=7),
            "lime": paint("anc_as_lime", (0.86, 0.83, 0.75), (0.72, 0.68, 0.58), scale=5),
            "post": paint("anc_as_post", (0.42, 0.15, 0.09), (0.28, 0.09, 0.06), scale=8, roughness=0.7),
            "beam": paint("anc_as_beam", (0.34, 0.23, 0.15), (0.21, 0.14, 0.08), scale=10),
            "plank": paint("anc_as_plank", (0.5, 0.38, 0.25), (0.34, 0.25, 0.15), scale=12),
            "tile": paint("anc_as_tile", (0.13, 0.13, 0.14), (0.07, 0.07, 0.08), scale=6, roughness=0.7),
            "thatch": _streaked(paint("anc_as_thatch", (0.34, 0.25, 0.12), (0.19, 0.14, 0.07), scale=38, roughness=0.95)),
            "bronze": paint("anc_as_bronze", (0.45, 0.37, 0.2), (0.24, 0.32, 0.24), scale=6, roughness=0.45, metallic=0.5),
            "clay": paint("anc_as_clay", (0.58, 0.34, 0.21), (0.4, 0.22, 0.13), scale=7),
            "grey_clay": paint("anc_as_grey_clay", (0.46, 0.44, 0.41), (0.32, 0.31, 0.29), scale=7),
            "slip": paint("anc_as_slip", (0.74, 0.62, 0.38), (0.56, 0.45, 0.25), scale=20),
            "stone": paint("anc_as_stone", (0.6, 0.58, 0.54), (0.44, 0.43, 0.4), scale=6),
            "black": paint("anc_as_black", (0.07, 0.06, 0.06), (0.03, 0.03, 0.03), scale=6, roughness=0.5),
            "wattle": paint("anc_as_wattle", (0.48, 0.38, 0.24), (0.3, 0.23, 0.14), scale=18),
        }
    )
    return m


def _streaked(mat):
    """Stretch a material's noise up and down, so thatch shows its straws
    running down the slope."""
    if mat.get("streaked"):
        return mat
    tree = mat.node_tree
    coord = next(n for n in tree.nodes if n.type == "TEX_COORD")
    mapping = tree.nodes.new("ShaderNodeMapping")
    mapping.inputs["Scale"].default_value = (1.0, 1.0, 0.14)
    tree.links.new(coord.outputs["Object"], mapping.inputs["Vector"])
    for node in tree.nodes:
        if node.type == "TEX_NOISE":
            tree.links.new(mapping.outputs["Vector"], node.inputs["Vector"])
    mat["streaked"] = 1
    return mat


# Pieces -----------------------------------------------------------------------


def thatch_roof(m, kind, w, d, h, loc, overhang=0.2, ridge=None, parent=None, seed=0, end_mat=None, thick=0.1):
    """A thick thatched roof, `hip` or `gable` (ridge along X): a deep,
    gently lumpy coat of straw whose cut edge shows along the eaves, a
    rolled ridge (and rolled hips), the gable ends filled with `end_mat`."""
    W, D = w / 2 + overhang, d / 2 + overhang
    if kind == "hip":
        r = ridge if ridge is not None else max(0.0, w - d) + 0.1
        rx, ry = (0.0, min(r / 2, D * 0.9)) if d > w else (min(r / 2, W * 0.9), 0.0)
        faces = kit._hip_faces(W, D, h, rx, ry)
    else:
        rx, ry = W, 0.0
        faces = [RoofFace((-W, -D, 0), (W, -D, 0), (-W, 0, h), (W, 0, h)), RoofFace((W, D, 0), (-W, D, 0), (W, 0, h), (-W, 0, h))]
    mat = m["thatch"]
    under = tint(mat, 0.5)
    mb = MeshBuilder("thatch")
    off = Vector((seed * 1.7, seed * 0.3, 0.0))
    for f in faces:
        ns, nt = 18, 8
        top, bot = [], []
        for j in range(nt + 1):
            t = min(j / nt, 0.995)
            lo, hi = f.span(t)
            rt, rb = [], []
            for i in range(ns + 1):
                u = lo + (hi - lo) * i / ns
                p = f.at(u, t)
                n = f.normal(u, t)
                lump = mnoise.noise(p * 5.0 + off) * 0.018 + mnoise.noise(p * 13.0 + off) * 0.008
                rt.append(mb.bm.verts.new(tuple(p + n * (thick + lump))))
                rb.append(mb.bm.verts.new(tuple(p - n * 0.01)))
            top.append(rt)
            bot.append(rb)
        it, ib = mb._slot(mat), mb._slot(under)
        for j in range(nt):
            for i in range(ns):
                mb._face([top[j][i], top[j][i + 1], top[j + 1][i + 1], top[j + 1][i]], it, True)
                mb._face([bot[j][i], bot[j + 1][i], bot[j + 1][i + 1], bot[j][i + 1]], ib, False)
        for i in range(ns):  # the cut eave
            mb._face([top[0][i], bot[0][i], bot[0][i + 1], top[0][i + 1]], it, False)
        for j in range(nt):  # the barge edges
            mb._face([top[j][0], top[j + 1][0], bot[j + 1][0], bot[j][0]], it, False)
            mb._face([top[j][ns], bot[j][ns], bot[j + 1][ns], top[j + 1][ns]], it, False)
    roll = tint(mat, 0.8)
    kit._hip_caps(mb, faces, h, rx, ry, thick * 0.95, roll, thick * 0.55)
    if kind == "gable" and end_mat is not None:
        dd = d / 2
        z_wall = h * overhang / D
        prof = [(-dd, 0.0), (dd, 0.0), (dd, z_wall), (0.0, h - 0.02), (-dd, z_wall)]
        x_in = w / 2 - 0.01
        mb.loft([[(-x_in, y, z) for y, z in prof], [(x_in, y, z) for y, z in prof]], end_mat)
    return mb.finish(loc, parent)


def earth(m, wall, a, b, z0, z1, seed=0, mat="earth"):
    """The tamped layers of a rammed-earth face, a hand's depth each."""
    masonry(wall, a, b, z0, z1, m[mat], block=(1.1, 0.065), proud=0.005, gap=0.007, seed=seed, shade=0.06, rough=0.5, name="rammed")


def earth_block(m, x, y, w, d, z0, z1, seed=0, sides=("-x", "-y"), mat="earth"):
    """A rammed-earth block (a terrace, a platform, a wall), its layers
    shown on `sides`."""
    box((w, d, z1 - z0), (x, y, (z0 + z1) / 2), tint(m[mat], 0.82), bevel=False)
    for side in sides:
        if side[1] == "y":
            plane = y + (d / 2 if side[0] == "+" else -d / 2)
            earth(m, Wall(side, plane), x - w / 2, x + w / 2, z0, z1, seed=seed, mat=mat)
        else:
            plane = x + (w / 2 if side[0] == "+" else -w / 2)
            earth(m, Wall(side, plane), y - d / 2, y + d / 2, z0, z1, seed=seed + 1, mat=mat)
        seed += 2


def terrace(m, x, y, w, d, h, seed=0, sides=("-x", "-y"), steps=None):
    """A stamped-earth platform with a grey kerb along its top: the base
    every hall stands on. `steps` is (side, u, width) for a flight up its
    face."""
    earth_block(m, x, y, w, d, 0.0, h, seed=seed, sides=sides, mat="earth")
    box((w + 0.03, d + 0.03, 0.035), (x, y, h - 0.0175), m["grey_clay"])
    if steps:
        side, u, sw = steps
        n = max(2, round(h / 0.09))
        for k in range(n):
            rise = h * (k + 1) / n
            run = (n - k) * 0.085
            if side == "-y":
                box((sw, run, rise), (u, y - d / 2 - run / 2, rise / 2), m["grey_clay"])
            else:
                box((run, sw, rise), (x - w / 2 - run / 2, u, rise / 2), m["grey_clay"])


def wall_run(m, a, b, h=0.5, t=0.16, seed=0, coping=True):
    """A rammed-earth wall along X or Y from a to b, layered on both faces,
    capped by a little roof of grey round tiles."""
    (ax, ay), (bx, by) = a, b
    along_x = abs(by - ay) < 1e-6
    ln = abs(bx - ax) if along_x else abs(by - ay)
    cx, cy = (ax + bx) / 2, (ay + by) / 2
    if along_x:
        earth_block(m, cx, cy, ln, t, 0.0, h, seed=seed, sides=("-y", "+y"))
    else:
        earth_block(m, cx, cy, t, ln, 0.0, h, seed=seed, sides=("-x", "+x"))
    if coping:
        root = mdl._root(cx, cy, h, 0.0 if along_x else math.pi / 2)
        tiled_gable(ln, t, 0.07, (0, 0, 0), m["tile"], style="barrel", overhang=0.05, thickness=0.025, seed=seed, parent=root)


def bar_window(m, wall, u, z, w=0.26, h=0.2, lit=False):
    """A window of straight upright bars in a plain frame (the barred window
    of early halls, before lattice)."""
    wall.box(u, z, w, h, 0.02, m["lit"] if lit else m["window"], out=-0.012, bevel=False)
    f = 0.03
    for s in (-1, 1):
        wall.box(u + s * (w / 2 + f / 2), z, f, h + 2 * f, 0.035, m["beam"])
        wall.box(u, z + s * (h / 2 + f / 2), w + 2 * f, f, 0.035, m["beam"])
    n = max(3, round(w / 0.045))
    for k in range(1, n):
        wall.box(u - w / 2 + w * k / n, z, 0.016, h, 0.022, m["beam"], bevel=False)


def door(m, wall, u, z0, w=0.34, h=0.5, team=True, open_=False):
    """Double doors of lacquered planks (team colour) studded in rows, each
    leaf with a bronze ring knocker, in a timber frame with a threshold."""
    wall.box(u, z0 + h / 2, w + 0.01, h, 0.02, m["window"], out=-0.014, bevel=False)
    leaf = m["team"] if team else m["plank"]
    rot = mdl._disc_rot(wall)
    if not open_:
        for s in (-1, 1):
            lu = u + s * w / 4
            wall.box(lu, z0 + h / 2, w / 2 - 0.008, h, 0.03, leaf, out=-0.01)
            for r in range(4):
                for c in (-1, 1):
                    wall.box(lu + c * w * 0.09, z0 + h * (0.2 + 0.2 * r), 0.016, 0.016, 0.012, m["bronze"], out=0.018, bevel=False)
            ring(0.026, 0.006, wall.pt(u + s * w * 0.07, z0 + h * 0.5, 0.03), m["bronze"], rot=rot, segments=12)
            wall.box(u + s * w * 0.07, z0 + h * 0.56, 0.035, 0.035, 0.014, m["bronze"], out=0.018)
    f = 0.045
    for s in (-1, 1):
        wall.box(u + s * (w / 2 + f / 2), z0 + h / 2, f, h, 0.05, m["post"])
    wall.box(u, z0 + h + f / 2, w + 2 * f + 0.06, f, 0.055, m["beam"])
    wall.box(u, z0 + 0.015, w + 2 * f, 0.03, 0.06, m["beam"])


def bracket(m, wall, u, z, out=0.0):
    """A simple bracket set on a post head: a bearing block, one arm along
    the wall and three small blocks carrying the eave purlin."""
    wall.box(u, z + 0.03, 0.1, 0.06, 0.1, m["beam"], out=out)
    wall.box(u, z + 0.085, 0.32, 0.05, 0.06, m["beam"], out=out + 0.02)
    for du in (-0.13, 0.0, 0.13):
        wall.box(u + du, z + 0.13, 0.055, 0.04, 0.07, tint(m["beam"], 0.85), out=out + 0.015)


def hall(m, x, y, w, d, z0, z1, bays=(3, 2), doors=(("-y", 1),), windows=None, lit=(), sides=("-y", "-x"), brackets=True, wall_mat="lime"):
    """A timber hall: lime-washed walls between oxblood posts, a sill and a
    lintel beam, a bracket set on every post head on the sides shown, doors
    and barred windows in the bays. `doors` and `windows` are (side, bay)
    pairs; with windows None every bay without a door has one. Returns the
    top of the bracket band, where the roof sits."""
    box((w, d, z1 - z0), (x, y, (z0 + z1) / 2), m[wall_mat], bevel=False)
    hz = z1 - z0
    for side in sides:
        along = side[1] == "x"
        n = bays[1] if along else bays[0]
        if along:
            wall = Wall(side, x + (w / 2 if side[0] == "+" else -w / 2))
            a, b = y - d / 2, y + d / 2
        else:
            wall = Wall(side, y + (d / 2 if side[0] == "+" else -d / 2))
            a, b = x - w / 2, x + w / 2
        bw = (b - a) / n
        for k in range(n + 1):
            wall.box(a + bw * k, (z0 + z1) / 2, 0.085, hz, 0.05, m["post"], out=-0.01)
            if brackets:
                bracket(m, wall, a + bw * k, z1, out=0.0)
        wall.box((a + b) / 2, z1 - 0.04, b - a + 0.06, 0.08, 0.055, m["post"])
        wall.box((a + b) / 2, z0 + 0.035, b - a + 0.04, 0.07, 0.045, m["beam"])
        for k in range(n):
            u = a + bw * (k + 0.5)
            if (side, k) in doors:
                door(m, wall, u, z0 + 0.03, w=min(bw - 0.16, 0.42), h=hz * 0.78)
            elif windows is None or (side, k) in windows:
                bar_window(m, wall, u, z0 + hz * 0.58, w=min(bw - 0.2, 0.3), h=hz * 0.3, lit=(side, k) in lit)
    band = 0.17 if brackets else 0.0
    if band:
        box((w + 0.02, d + 0.02, band), (x, y, z1 + band / 2), tint(m["beam"], 0.7), bevel=False)
    return z1 + band


def roof(m, kind, w, d, h, loc, mat=None, style="barrel", overhang=0.24, ridge=None, parent=None, seed=0, end_mat=None, ends=True, faces=("-y", "-x")):
    """A straight roof: `hip` or `gable` (ridge along X), grey round tiles
    by default, with plain upturned blocks at the ridge ends and round eave
    tiles along the eaves on `faces`."""
    if style == "thatch":
        return thatch_roof(m, kind, w, d, h, loc, overhang=overhang, ridge=ridge, parent=parent, seed=seed, end_mat=end_mat or m["wattle"])
    mat = mat or m["tile"]
    x, y, z = loc
    if kind == "hip":
        r = ridge if ridge is not None else max(0.0, w - d) + 0.2
        tiled_hip(w, d, h, loc, mat, style=style, overhang=overhang, ridge=r, thickness=0.05, ridge_mat=tint(mat, 0.75), seed=seed, parent=parent)
        rx = min(r / 2, w / 2 + overhang) if w >= d else 0.0
    else:
        tiled_gable(w, d, h, loc, mat, style=style, overhang=overhang, thickness=0.05, end_mat=end_mat or m["lime"], ridge_mat=tint(mat, 0.75), seed=seed, parent=parent)
        rx = w / 2 + overhang
    if ends and style != "thatch" and rx > 0.05:
        for s in (-1, 1):
            box((0.07, 0.07, 0.1), (x + s * rx, y, z + h + 0.07), tint(mat, 0.7), rot=(0, s * 0.35, 0), parent=parent)
    if style == "thatch":
        return
    # Round eave tiles, their faces toward the camera.
    ex, ey = w / 2 + overhang, d / 2 + overhang
    mb = MeshBuilder("eave_tiles")
    cap = tint(mat, 0.8)
    for side in faces:
        if side == "-y":
            n = max(2, int(2 * ex / 0.13))
            for k in range(n):
                px = x - ex + 2 * ex * (k + 0.5) / n
                mb.box((px, y - ey - 0.012, z - 0.01), (0.05, 0.02, 0.05), cap)
        elif side == "-x" and kind == "hip":
            n = max(2, int(2 * ey / 0.13))
            for k in range(n):
                py = y - ey + 2 * ey * (k + 0.5) / n
                mb.box((x - ex - 0.012, py, z - 0.01), (0.02, 0.05, 0.05), cap)
    mb.finish(parent=parent)


def banner(m, x, y, height=1.3, w=0.2, h=None, toward=1):
    """A war banner: a pole with a spearhead and a dark tassel, the team
    cloth flying from it toward +Y (or -Y), its outer edge cut in flames,
    two streamers hanging from its foot."""
    h = h or height * 0.42
    cylinder(0.018, height, (x, y, height / 2), m["beam"], verts=8)
    cylinder(0.022, 0.09, (x, y, height + 0.04), m["bronze"], verts=6, radius_top=0.002)
    sphere(0.035, (x, y, height - 0.03), m["black"], scale=(1, 1, 1.3), subdiv=1)
    top = height - 0.1
    yc = y + toward * (w / 2 + 0.015)
    box((0.02, w, h), (x, yc, top - h / 2), m["team"])
    for k in range(4):  # flame teeth along the free edge
        box((0.018, 0.06, 0.06), (x, y + toward * (w + 0.03), top - h * (k + 0.5) / 4), m["team"], rot=(math.radians(45), 0, 0))
    for s in (0.25, 0.75):
        box((0.015, 0.04, h * 0.4), (x, y + toward * (0.015 + w * s), top - h - h * 0.2), m["team"], rot=(toward * 0.12, 0, 0))
    box((0.025, w + 0.02, 0.02), (x, yc, top), m["beam"])


def drum(m, x, y, rot=0.0, r=0.14, pole=1.0):
    """A standing drum: a barrel drum pierced by a tall pole on a cross
    foot, team streamers at the top of the pole."""
    root = mdl._root(x, y, 0.0, rot)
    for a in (0.0, math.pi / 2):
        box((0.36, 0.05, 0.05), (0, 0, 0.025), m["beam"], rot=(0, 0, a), parent=root)
    cylinder(0.02, pole, (0, 0, pole / 2), m["post"], verts=8, parent=root)
    zc = pole * 0.5
    cylinder(r, r * 1.5, (0, 0, zc), m["post"], verts=16, rot=(0, math.pi / 2, 0), parent=root)
    for s in (-1, 1):
        cylinder(r * 0.93, 0.01, (s * r * 0.75, 0, zc), m["canvas"], verts=16, rot=(0, math.pi / 2, 0), parent=root)
        ring(r * 0.95, 0.008, (s * r * 0.72, 0, zc), m["bronze"], rot=(0, math.pi / 2, 0), parent=root, segments=16)
    box((0.06, 0.06, 0.06), (0, 0, pole + 0.02), m["bronze"], parent=root)
    for s in (-1, 1):
        box((0.02, 0.05, 0.3), (0, s * 0.04, pole - 0.12), m["team"], rot=(s * 0.25, 0, 0), parent=root)
    for s in (-1, 1):  # two sticks resting on the foot
        cylinder(0.008, 0.2, (r + 0.05, s * 0.04, 0.06), m["beam"], verts=5, rot=(0, math.pi / 2, s * 0.2), parent=root)
    return root


def ding(m, x, y, s=1.0):
    """A bronze tripod cauldron with upright loop handles."""
    for a in (0.5, 2.6, 4.7):
        cylinder(0.02 * s, 0.14 * s, (x + 0.08 * s * math.cos(a), y + 0.08 * s * math.sin(a), 0.07 * s), m["bronze"], verts=6, radius_top=0.026 * s)
    sphere(0.12 * s, (x, y, 0.22 * s), m["bronze"], scale=(1, 1, 0.72), subdiv=2)
    ring(0.1 * s, 0.014 * s, (x, y, 0.29 * s), tint(m["bronze"], 0.8), segments=16)
    cylinder(0.095 * s, 0.01 * s, (x, y, 0.285 * s), m["coal"], verts=14)
    for sd in (-1, 1):
        ring(0.035 * s, 0.009 * s, (x + sd * 0.085 * s, y, 0.35 * s), m["bronze"], rot=(0, math.radians(90), 0), segments=10)


def jar(m, x, y, z=0.0, h=0.22, mat="grey_clay"):
    """A storage jar: a broad shoulder, a short neck and a lid."""
    sphere(h * 0.42, (x, y, z + h * 0.42), m[mat], scale=(1, 1, 1.05), subdiv=2)
    cylinder(h * 0.2, h * 0.14, (x, y, z + h * 0.86), m[mat], verts=10)
    cylinder(h * 0.23, h * 0.04, (x, y, z + h * 0.94), tint(m[mat], 0.8), verts=10)


def que(m, x, y, h=1.45, s=1.0, side=1, seed=0):
    """A gate tower (que) of a pair: a tall pillar of rammed earth on a
    stone plinth, a timber stage of brackets under a straight hipped roof,
    and a lower wing (`side`: toward +X or -X) under its own roof."""
    w, d = 0.34 * s, 0.3 * s
    box((w + 0.08, d + 0.08, 0.1), (x, y, 0.05), m["stone"])
    earth_block(m, x, y, w, d, 0.1, h * 0.72, seed=seed)
    z = h * 0.72
    box((w + 0.06, d + 0.06, 0.12), (x, y, z + 0.06), m["beam"])
    for wall, u in ((Wall("-y", y - d / 2 - 0.03), x), (Wall("-x", x - w / 2 - 0.03), y)):
        for du in (-w * 0.3, w * 0.3):
            wall.box(u + du, z + 0.06, 0.05, 0.1, 0.04, m["post"])
        wall.box(u, z + 0.12, w, 0.03, 0.03, m["post"])
    box((w + 0.12, d + 0.12, 0.06), (x, y, z + 0.15), tint(m["beam"], 0.7))
    roof(m, "hip", w + 0.1, d + 0.1, h * 0.17, (x, y, z + 0.18), overhang=0.14, ridge=0.1, seed=seed)
    # The wing: a lower pillar against its side.
    wx = x + side * (w / 2 + 0.1 * s)
    ww, wd = 0.2 * s, 0.24 * s
    earth_block(m, wx, y, ww, wd, 0.0, h * 0.45, seed=seed + 5)
    box((ww + 0.04, wd + 0.04, 0.06), (wx, y, h * 0.45 + 0.03), m["beam"])
    roof(m, "hip", ww + 0.02, wd + 0.02, h * 0.1, (wx, y, h * 0.45 + 0.06), overhang=0.1, ridge=0.04, seed=seed + 1, ends=False)


def watchtower(m, x, y, storeys=3, base=0.7, seed=0, team_hangings=True):
    """A watchtower of several storeys: a rammed-earth ground floor with a
    door, then timber storeys each with a railed balcony and a skirt roof,
    narrowing as they rise, under a straight hipped roof. Returns its top."""
    w = base
    earth_block(m, x, y, w, w, 0.0, 0.7, seed=seed)
    door(m, Wall("-y", y - w / 2), x, 0.0, w=0.22, h=0.38, team=True)
    z = 0.7
    for k in range(storeys - 1):
        sw = w - 0.08 * (k + 1)
        # Balcony floor and railing.
        box((sw + 0.22, sw + 0.22, 0.05), (x, y, z + 0.025), m["beam"])
        for side, plane, a, b in (("-y", y - sw / 2 - 0.1, x - sw / 2 - 0.1, x + sw / 2 + 0.1), ("-x", x - sw / 2 - 0.1, y - sw / 2 - 0.1, y + sw / 2 + 0.1)):
            wall = Wall(side, plane)
            wall.box((a + b) / 2, z + 0.14, b - a, 0.025, 0.025, m["post"])
            n = 5
            for j in range(n + 1):
                wall.box(a + (b - a) * j / n, z + 0.09, 0.018, 0.1, 0.018, m["post"], bevel=False)
        sh = 0.5
        top = hall(m, x, y, sw, sw, z + 0.05, z + sh, bays=(2, 2), doors=(), windows={("-y", 0), ("-y", 1), ("-x", 0), ("-x", 1)}, lit={("-y", 1)} if k == 0 else (), brackets=False)
        box((sw + 0.03, sw + 0.03, 0.06), (x, y, top + 0.03), m["beam"])
        if team_hangings and k == 0:
            for wall, u in ((Wall("-y", y - sw / 2), x), (Wall("-x", x - sw / 2), y)):
                wall.box(u, z + 0.34, 0.08, 0.22, 0.012, m["team"], out=0.02)
        z = top + 0.06
        if k < storeys - 2:
            roof(m, "hip", sw, sw, 0.14, (x, y, z), overhang=0.2, ridge=sw * 0.95, seed=seed + k, ends=False)
            z += 0.08
    tw = w - 0.08 * (storeys - 1)
    roof(m, "hip", tw, tw, 0.36, (x, y, z), overhang=0.22, ridge=0.08, seed=seed + 9)
    return z + 0.36


def well(m, x, y, sweep=True):
    """A square well kerb of grey brick with a well sweep: a counterweighted
    pole pivoting on a forked post, its bucket hanging over the well."""
    box((0.3, 0.3, 0.2), (x, y, 0.1), m["grey_clay"])
    box((0.22, 0.22, 0.01), (x, y, 0.2), m["water"])
    for k in range(4):
        a = k * math.pi / 2
        box((0.32, 0.05, 0.04), (x + 0.135 * math.cos(a), y + 0.135 * math.sin(a), 0.21), m["beam"], rot=(0, 0, a + math.pi / 2))
    if not sweep:
        return
    px, py = x - 0.32, y - 0.05
    cylinder(0.03, 0.62, (px, py, 0.31), m["beam"], verts=8)
    for s in (-1, 1):
        box((0.025, 0.025, 0.1), (px, py + s * 0.03, 0.66), m["beam"])
    a, b = (px - 0.4, py, 0.86), (x + 0.04, y, 0.5)
    mdl.stretch(mdl.rod(0.016, m["bamboo"]), a, b)
    box((0.12, 0.1, 0.1), (a[0] + 0.03, a[1], a[2] - 0.06), m["stone"])
    cylinder(0.004, 0.22, (x + 0.04, y, 0.39), m["rope"], verts=4)
    cylinder(0.04, 0.06, (x + 0.04, y, 0.27), m["plank"], verts=10, radius_top=0.045)


# Town center ---------------------------------------------------------------------


def town_center_asian():
    """A walled compound: rammed-earth walls capped with grey tiles, entered
    between a pair of gate towers; inside, the magistrate's hall on a
    stamped-earth terrace under a straight hipped roof, a side wing, a
    watchtower of four storeys in the corner, a bronze cauldron, a well
    with a sweep, a drum and team banners."""
    m = mats()
    mdl.dirt_patch(2.0, 2.0, seed=71, mat=m["loess"])
    e = 1.86
    # The compound wall, with the gate gap in the front.
    wall_run(m, (-e, -e), (-0.42, -e), seed=1)
    wall_run(m, (0.42, -e), (e, -e), seed=2)
    wall_run(m, (-e, -e + 0.08), (-e, e), seed=3)
    wall_run(m, (-e + 0.08, e), (e, e), seed=4)
    wall_run(m, (e, -e + 0.08), (e, e - 0.08), seed=5)
    # Gate towers either side of the way in, and a roofed gate between.
    que(m, -0.62, -e, h=1.5, side=-1, seed=11)
    que(m, 0.62, -e, h=1.5, side=1, seed=12)
    for s in (-1, 1):
        box((0.07, 0.07, 0.72), (s * 0.4, -e, 0.36), m["post"])
    box((0.9, 0.1, 0.08), (0, -e, 0.72), m["beam"])
    roof(m, "gable", 0.82, 0.22, 0.12, (0, -e, 0.76), overhang=0.08, seed=13)
    for s in (-1, 1):  # leaves standing open
        leaf = mdl._root(s * 0.38, -e + 0.02, 0.0, 0.0)
        leaf.rotation_euler = (0, 0, s * math.radians(-100))
        box((0.34, 0.03, 0.64), (-s * 0.17, 0, 0.33), m["team"], parent=leaf)
        for r in range(3):
            box((0.3, 0.036, 0.02), (-s * 0.17, 0, 0.12 + r * 0.22), m["bronze"], parent=leaf)
    mdl._path(m, [(0, -2.0), (0, -0.4)], seed=71, r=0.09, mat="stone")

    # The magistrate's hall on its terrace, at the back.
    hx, hy, hw, hd = 0.22, 0.9, 2.3, 1.2
    terrace(m, hx, hy, hw + 0.3, hd + 0.3, 0.3, seed=21, steps=("-y", hx, 0.6))
    top = hall(m, hx, hy, hw, hd, 0.3, 1.08, bays=(5, 3), doors={("-y", 2)}, lit={("-y", 1), ("-x", 1)})
    roof(m, "hip", hw, hd, 0.72, (hx, hy, top), overhang=0.3, seed=22)

    # A wing down the right side.
    wx, wy = 1.38, -0.62
    terrace(m, wx, wy, 0.7, 1.4, 0.14, seed=31)
    wtop = hall(m, wx, wy, 0.56, 1.24, 0.14, 0.72, bays=(1, 3), doors={("-x", 1)}, brackets=False)
    rroot = mdl._root(wx, wy, wtop, math.pi / 2)
    roof(m, "gable", 1.24, 0.56, 0.3, (0, 0, 0), overhang=0.16, parent=rroot, seed=32, faces=())

    # The watchtower in the back corner.
    watchtower(m, -1.28, 1.28, storeys=4, base=0.8, seed=41)

    # The court: a cauldron, a well with a sweep, jars, banners, a drum.
    ding(m, 0.22, -0.2, s=1.1)
    well(m, -1.2, -0.55)
    for k, (jx, jy) in enumerate(((-1.55, 0.35), (-1.42, 0.2), (-1.58, 0.08))):
        jar(m, jx, jy, h=0.2 + 0.03 * (k % 2))
    banner(m, -0.95, -1.55, 1.5)
    banner(m, 0.95, -1.55, 1.5)
    drum(m, 0.95, -0.15, rot=0.3, pole=0.9)


# Military -------------------------------------------------------------------------


def ji(m, x, y, z=0.0, h=1.0, lean=0.0, rot=0.0):
    """A dagger-axe halberd: a shaft with a spear point and a bronze blade
    standing out sideways below it."""
    root = mdl._root(x, y, z, rot)
    root.rotation_euler = (lean, 0, rot)
    cylinder(0.011, h, (0, 0, h / 2), m["beam"], verts=6, parent=root)
    cylinder(0.016, 0.1, (0, 0, h + 0.05), m["bronze"], verts=4, radius_top=0.001, parent=root)
    box((0.12, 0.01, 0.03), (0.06, 0, h - 0.08), m["bronze"], rot=(0, -0.2, 0), parent=root)
    box((0.02, 0.012, 0.08), (0.0, 0, h - 0.07), m["bronze"], parent=root)
    return root


def weapon_rack(m, x, y, rot=0.0, n=5, length=0.8):
    """A rack of dagger-axes and spears between two posts."""
    root = mdl._root(x, y, 0.0, rot)
    for s in (-1, 1):
        box((0.05, 0.05, 0.62), (s * length / 2, 0, 0.31), m["post"], parent=root)
    box((length + 0.1, 0.05, 0.05), (0, 0, 0.56), m["post"], parent=root)
    box((length + 0.06, 0.08, 0.04), (0, 0.03, 0.1), m["beam"], parent=root)
    for k in range(n):
        dx = -length / 2 + 0.08 + k * (length - 0.16) / max(n - 1, 1)
        r = ji(m, dx, 0.05, 0.08, h=1.0 + 0.06 * (k % 2), lean=-0.1)
        r.parent = root
        if k % 2:
            r.rotation_euler = (-0.1, 0, math.pi)
    return root


def shield(m, x, y, z=0.0, rot=0.0, lean=0.25, h=0.42, w=0.22):
    """A tall shield with a team face, a waisted outline and a bronze boss,
    leaning back."""
    root = mdl._root(x, y, z, rot)
    root.rotation_euler = (lean, 0, rot)
    box((w, 0.03, h * 0.62), (0, 0, h * 0.31), m["team"], parent=root)
    for s in (-1, 1):  # the narrower waist, then a broader rounded top
        box((w * 0.86, 0.03, h * 0.2), (0, 0, h * 0.68), m["team"], parent=root)
    sphere(w * 0.5, (0, 0, h * 0.8), m["team"], scale=(1, 0.07, 0.42), subdiv=2, parent=root)
    box((w + 0.012, 0.02, 0.02), (0, -0.01, h * 0.08), m["plank"], parent=root)
    sphere(0.03, (0, -0.02, h * 0.48), m["bronze"], scale=(1, 0.5, 1), subdiv=1, parent=root)
    return root


def butt(m, x, y, rot=0.0):
    """A straw archery butt on a trestle, its face painted in rings."""
    root = mdl._root(x, y, 0.0, rot)
    for s in (-1, 1):
        box((0.035, 0.18, 0.4), (s * 0.15, 0.04, 0.2), m["beam"], rot=(-0.3, 0, 0), parent=root)
    cylinder(0.17, 0.1, (0, 0, 0.32), m["straw"], verts=16, rot=(math.pi / 2, 0, 0), parent=root)
    for r, mat in ((0.13, m["lime"]), (0.09, m["black"]), (0.045, m["lacquer"])):
        cylinder(r, 0.01, (0, -0.05 - (0.14 - r) * 0.02, 0.32), mat, verts=16, rot=(math.pi / 2, 0, 0), parent=root)
    for k in range(3):
        cylinder(0.004, 0.2, (-0.03 + 0.03 * k, -0.12, 0.33 + 0.02 * k), m["beam"], verts=4, rot=(math.pi / 2 + 0.1, 0, 0.1 * k), parent=root)
    return root


def barracks_asian():
    """A garrison: a long hall with team doors and barred windows under a
    straight gabled roof of grey tiles, on a stamped-earth terrace, behind a
    beaten drill yard with racks of dagger-axes, team shields, a straw
    archery butt, a standing drum and war banners, walled in rammed earth
    on the left."""
    m = mats()
    mdl.dirt_patch(1.5, 1.5, seed=72, mat=m["loess"])
    hx, hy, hw, hd = 0.08, 0.62, 2.5, 1.0
    terrace(m, hx, hy, hw + 0.22, hd + 0.22, 0.2, seed=72, steps=("-y", hx - 0.5, 0.5))
    top = hall(m, hx, hy, hw, hd, 0.2, 0.86, bays=(5, 2), doors={("-y", 1), ("-y", 3)}, lit={("-x", 0)})
    roof(m, "gable", hw, hd, 0.52, (hx, hy, top), overhang=0.26, seed=73, end_mat=m["lime"])
    mdl._wall_banner(m, Wall("-y", hy - hd / 2), hx + 0.0, 0.82, w=0.16, h=0.42, out=0.05)
    # The drill yard.
    wall_run(m, (-1.45, -1.45), (-1.45, 0.0), h=0.42, seed=74)
    wall_run(m, (-1.45, -1.45), (-0.2, -1.45), h=0.42, seed=75)
    weapon_rack(m, -1.12, -0.55, rot=math.pi / 2, n=5, length=0.85)
    for k, (sx, sy) in enumerate(((-0.75, -0.1), (-0.48, -0.1), (-0.21, -0.1))):
        shield(m, sx, sy, rot=0.0, lean=0.3)
    butt(m, 1.05, -0.95, rot=math.radians(-40))
    drum(m, 0.38, -0.78, rot=0.4, pole=0.95)
    # A straw dummy on a post.
    cylinder(0.03, 0.72, (-0.4, -1.05, 0.36), m["beam"], verts=8)
    dummy = cylinder(0.075, 0.34, (-0.4, -1.05, 0.5), m["straw"], verts=10)
    lumpy(dummy, strength=0.01, size=0.03, seed=7)
    box((0.36, 0.03, 0.03), (-0.4, -1.05, 0.6), m["beam"])
    for z in (0.38, 0.62):
        ring(0.077, 0.01, (-0.4, -1.05, z), m["rope"], segments=10)
    banner(m, 1.3, -0.25, 1.5)
    banner(m, -1.25, 0.9, 1.5)
    banner(m, 0.0, -1.35, 1.35, toward=-1)
    jar(m, 1.3, 0.1, h=0.2)
    jar(m, 1.42, -0.04, h=0.17)


def chariot(m, x, y, rot=0.0):
    """A two-wheeled chariot standing with its pole propped: a light box on
    the axle under a round team canopy on a pole."""
    root = mdl._root(x, y, 0.0, rot)
    r = 0.24
    for s in (-1, 1):
        ring(r, 0.016, (0, s * 0.26, r), m["beam"], rot=(math.pi / 2, 0, 0), parent=root, segments=20)
        cylinder(0.04, 0.08, (0, s * 0.26, r), m["bronze"], verts=10, rot=(math.pi / 2, 0, 0), parent=root)
        for k in range(8):
            a = k * math.pi / 8
            box((2 * r, 0.012, 0.012), (0, s * 0.26, r), m["beam"], rot=(0, a, 0), parent=root, bevel=False)
    cylinder(0.014, 0.66, (0, 0, r), m["beam"], verts=6, rot=(math.pi / 2, 0, 0), parent=root)
    box((0.3, 0.4, 0.03), (0.0, 0, r + 0.04), m["plank"], parent=root)
    for s in (-1, 1):
        box((0.3, 0.02, 0.14), (0, s * 0.2, r + 0.12), m["post"], parent=root)
    box((0.02, 0.4, 0.14), (-0.15, 0, r + 0.12), m["post"], parent=root)
    pole = mdl.rod(0.016, m["beam"], parent=root)
    mdl.stretch(pole, (0.12, 0, r + 0.05), (0.85, 0, 0.12))
    box((0.04, 0.4, 0.03), (0.82, 0, 0.14), m["beam"], parent=root)  # the yoke
    cylinder(0.01, 0.5, (0.02, 0, r + 0.3), m["beam"], verts=6, parent=root)
    cylinder(0.2, 0.03, (0.02, 0, r + 0.56), m["team"], verts=16, radius_top=0.04, parent=root)
    return root


def wattle_fence(m, a, b, h=0.3):
    """A low fence of stakes woven with withies."""
    (ax, ay), (bx, by) = a, b
    ln = math.hypot(bx - ax, by - ay)
    ang = math.atan2(by - ay, bx - ax)
    n = max(2, int(ln / 0.2) + 1)
    for k in range(n):
        t = k / (n - 1)
        cylinder(0.016, h + 0.05, (ax + (bx - ax) * t, ay + (by - ay) * t, (h + 0.05) / 2), m["beam"], verts=6)
    for j in range(4):
        box((ln, 0.022, 0.045), ((ax + bx) / 2, (ay + by) / 2, 0.08 + j * (h - 0.1) / 3), tint(m["wattle"], 0.9 + 0.08 * (j % 2)), rot=(0, 0, ang))


def stable_asian():
    """A long stable of rammed earth under a thick thatched hip roof, its
    front open on oxblood posts over stalls with team half doors and horses
    looking out; a paddock in a woven fence, a chariot under a team canopy,
    a trough, hay and a banner."""
    m = mats()
    mdl.dirt_patch(1.5, 1.5, seed=76, mat=m["loess"])
    x0, x1, y0, y1 = -1.3, 1.3, 0.05, 1.15
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    z0, H = 0.1, 0.78
    terrace(m, cx, cy, x1 - x0 + 0.12, y1 - y0 + 0.12, z0, seed=76)
    earth_block(m, cx, y1 - 0.08, x1 - x0, 0.16, z0, H, seed=77, sides=("-y",))
    earth_block(m, x0 + 0.08, cy, 0.16, y1 - y0, z0, H, seed=78, sides=("-x",))
    box((x1 - x0, y1 - y0 - 0.16, H - z0), (cx, cy + 0.08, (z0 + H) / 2), tint(m["beam"], 0.5), bevel=False)
    front = Wall("-y", y0)
    stalls = (-0.97, -0.32, 0.32, 0.97)
    for u in (x0 + 0.04, -0.645, 0.0, 0.645, x1 - 0.04):
        front.box(u, (z0 + H) / 2, 0.08, H - z0, 0.08, m["post"])
    front.box(cx, H - 0.04, x1 - x0 + 0.06, 0.08, 0.08, m["post"])
    for i, u in enumerate(stalls):
        mdl._stall_door(m, front, u, w=0.32, h=0.5, z0=z0, open_top=True, frame="beam")
    mdl._horse_peek(front, stalls[0], z0 + 0.44, "bay", turn=0.15)
    mdl._horse_peek(front, stalls[2], z0 + 0.44, "grey", turn=-0.2)
    for u in (0.3, 0.8):
        bar_window(m, Wall("-x", x0), u, 0.5, w=0.2, h=0.14)
    roof(m, "hip", x1 - x0, y1 - y0, 0.5, (cx, cy, H), mat=m["thatch"], style="thatch", overhang=0.24, ridge=1.6, seed=79)
    # A paddock in a woven fence, a horse, a trough.
    wattle_fence(m, (-1.45, -1.45), (0.25, -1.45))
    wattle_fence(m, (-1.45, -1.45), (-1.45, -0.3))
    wattle_fence(m, (0.25, -1.45), (0.25, -1.0))
    mdl._paddock_horse(-0.75, -0.95, math.radians(30), "chestnut", t=0.1, graze=True)
    mdl._trough(m, -1.25, -0.7, rot=math.pi / 2, length=0.44, mat="plank")
    # The yard: a chariot, hay and a banner.
    chariot(m, 0.85, -0.6, rot=math.radians(-70))
    mdl._hay_pile(m, 0.05, -0.55, r=0.16, seed=76)
    mdl._hay_pile(m, -0.1, -0.3, r=0.12, seed=77)
    mdl._bucket(m, -1.18, -1.2)
    banner(m, 1.32, -1.2, 1.4)
    jar(m, 1.38, 0.0, h=0.18)


def siege_factory_asian():
    """An engine workshop: a long open shed of oxblood posts under a
    straight gabled roof of grey tiles, its back walled in rammed earth, an
    engine's frame on the stocks inside; in the yard a finished engine, a
    great frame crossbow, stones, timber and war banners."""
    m = mats()
    mdl.dirt_patch(1.5, 1.5, seed=81, mat=m["loess"])
    x0, x1, y0, y1 = -1.35, 0.75, 0.28, 1.32
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    z0, H = 0.12, 0.92
    terrace(m, cx, cy, x1 - x0 + 0.12, y1 - y0 + 0.12, z0, seed=81)
    earth_block(m, cx, y1 - 0.07, x1 - x0, 0.14, z0, H, seed=82, sides=("-y",))
    earth_block(m, x0 + 0.07, cy, 0.14, y1 - y0, z0, H, seed=83, sides=("-x",))
    front = Wall("-y", y0)
    for u in (x0 + 0.04, x0 + (x1 - x0) / 3, x0 + 2 * (x1 - x0) / 3, x1 - 0.04):
        front.box(u, (z0 + H) / 2, 0.08, H - z0, 0.08, m["post"])
        bracket(m, front, u, H)
    front.box(cx, H - 0.04, x1 - x0 + 0.06, 0.08, 0.08, m["post"])
    box((x1 - x0 + 0.02, y1 - y0 + 0.02, 0.17), (cx, cy, H + 0.085), tint(m["beam"], 0.7), bevel=False)
    roof(m, "gable", x1 - x0, y1 - y0, 0.48, (cx, cy, H + 0.17), overhang=0.24, seed=84, end_mat=m["earth"])
    mdl._wall_banner(m, Wall("-x", x0), cy, H - 0.06, w=0.16, h=0.4, out=0.02)
    mdl._siege_engine("catapult", -0.32, 0.8, math.radians(180), s=0.72, built=False)
    # The yard.
    mdl._siege_engine("catapult", 0.42, -0.72, math.radians(215), s=0.68)
    crossbow(m, -0.8, -0.65, rot=math.radians(-120))
    mdl._stone_pile(m, 1.15, 0.0, seed=85)
    mdl._log_stack(m, 1.2, 0.85, rows=(2, 1), length=0.6, rot=math.pi / 2)
    for k in range(4):
        box((0.9, 0.08, 0.04), (-0.55, -1.3 + k * 0.012, 0.02 + 0.04 * k), m["plank"], rot=(0, 0, 0.03 * k))
    banner(m, 1.3, -1.2, 1.45)
    banner(m, -1.38, 0.0, 1.45)


def crossbow(m, x, y, rot=0.0, s=1.0):
    """A great crossbow on a wheeled trestle: a long stock, a bow of
    lashed staves and its string, a winch at the back, a bolt laid."""
    root = mdl._root(x, y, 0.0, rot)
    root.scale = (s, s, s)
    for dx in (-0.22, 0.22):
        for dy in (-0.14, 0.14):
            box((0.04, 0.04, 0.32), (dx, dy, 0.16), m["beam"], parent=root)
    for dy in (-0.14, 0.14):
        box((0.5, 0.04, 0.04), (0, dy, 0.3), m["beam"], parent=root)
        ring(0.08, 0.012, (-0.22, dy * 1.25, 0.08), m["beam"], rot=(math.pi / 2, 0, 0), parent=root, segments=12)
    box((0.72, 0.08, 0.06), (0.05, 0, 0.36), m["plank"], parent=root)
    bow = MeshBuilder("bow")
    pts = [(0.36 - 0.12 * (t / 4) ** 2, 0.5 * t / 4, 0.4) for t in range(-4, 5)]
    bow.tube(pts, 0.018, m["beam"], sides=6)
    bow.finish(parent=root)
    for sd in (-1, 1):
        mdl.stretch(mdl.rod(0.004, m["rope"], parent=root), (0.24, sd * 0.5, 0.4), (-0.12, 0, 0.4))
    cylinder(0.035, 0.24, (-0.28, 0, 0.36), m["beam"], verts=8, rot=(math.pi / 2, 0, 0), parent=root)
    cylinder(0.008, 0.6, (0.1, 0, 0.405), m["beam"], verts=5, rot=(0, math.pi / 2, 0), parent=root)
    cylinder(0.014, 0.06, (0.43, 0, 0.405), m["bronze"], verts=4, radius_top=0.001, rot=(0, math.pi / 2, 0), parent=root)
    return root


# Granary, lumber, mine ----------------------------------------------------------------


def round_granary(m, x, y, r=0.24, h=0.5, z=0.3, seed=0):
    """A round granary on short stilts: a drum of plastered wattle on a
    timber floor, a conical thatched cap and a little hatch."""
    for a in range(5):
        ang = a * 2 * math.pi / 5 + 0.3
        px, py = x + r * 0.72 * math.cos(ang), y + r * 0.72 * math.sin(ang)
        box((0.05, 0.05, z), (px, py, z / 2), m["beam"])
        box((0.09, 0.09, 0.03), (px, py, 0.015), m["stone"])
    cylinder(r + 0.05, 0.05, (x, y, z + 0.025), m["plank"], verts=16)
    cylinder(r, h, (x, y, z + 0.05 + h / 2), m["lime"], verts=18, radius_top=r * 1.05)
    for k in range(3):
        ring(r + 0.004 + 0.004 * k, 0.01, (x, y, z + 0.12 + k * h * 0.33), m["rope"], segments=18)
    cap = cylinder(r * 1.45, h * 0.62, (x, y, z + 0.05 + h + h * 0.29), m["thatch"], verts=18, radius_top=0.03)
    lumpy(cap, strength=0.012, size=0.06, seed=seed)
    cylinder(r * 1.45, 0.04, (x, y, z + 0.05 + h + 0.01), tint(m["thatch"], 0.8), verts=18, radius_top=r * 1.42)
    sphere(0.035, (x, y, z + 0.05 + h * 1.6), m["thatch"], subdiv=1)
    wall = Wall("-y", y - r)
    wall.box(x - r * 0.25, z + 0.05 + h * 0.62, 0.12, 0.12, 0.04, m["team"], out=0.0)
    wall.box(x - r * 0.25, z + 0.05 + h * 0.62, 0.15, 0.15, 0.02, m["beam"], out=-0.01)
    return z + 0.05 + h


def granary_asian():
    """A granary yard: two round bins of plastered wattle raised on stilts
    under conical thatch, and a square storehouse on posts under a straight
    gabled roof of grey tiles, with a notched-log ladder, team hatches,
    sacks of millet, jars and a winnowing basket."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=86, mat=m["loess"])
    # The square storehouse on posts at the back.
    sx, sy, sw, sd = 0.32, 0.42, 0.82, 0.74
    for px in (sx - sw / 2 + 0.06, sx, sx + sw / 2 - 0.06):
        for py in (sy - sd / 2 + 0.06, sy + sd / 2 - 0.06):
            box((0.07, 0.07, 0.36), (px, py, 0.18), m["post"])
            box((0.12, 0.12, 0.03), (px, py, 0.015), m["stone"])
    box((sw + 0.08, sd + 0.08, 0.05), (sx, sy, 0.385), m["plank"])
    top = hall(m, sx, sy, sw, sd, 0.41, 0.86, bays=(2, 2), doors={("-y", 0)}, windows={("-x", 1)}, brackets=False, wall_mat="lime")
    roof(m, "gable", sw, sd, 0.32, (sx, sy, top), overhang=0.15, seed=87)
    # A notched log for a ladder up to the door.
    lad = mdl.rod(0.035, m["beam"])
    mdl.stretch(lad, (sx - 0.2, sy - sd / 2 - 0.42, 0.0), (sx - 0.2, sy - sd / 2 - 0.02, 0.42))
    for k in range(4):
        box((0.08, 0.05, 0.02), (sx - 0.2, sy - sd / 2 - 0.36 + k * 0.1, 0.06 + k * 0.105), tint(m["beam"], 1.2))
    # Two round bins.
    round_granary(m, -0.55, 0.5, seed=88)
    round_granary(m, 0.58, -0.45, r=0.2, h=0.42, seed=89)
    # Sacks, jars and a winnowing basket in the yard.
    for k, (dx, dy, dz, rot) in enumerate(((-0.55, -0.42, 0.0, 0.2), (-0.36, -0.5, 0.0, -0.3), (-0.47, -0.45, 0.14, 0.6))):
        mdl._sack(m, dx, dy, z=dz, rot=rot, r=0.1)
    jar(m, -0.82, -0.05, h=0.22)
    jar(m, -0.72, -0.2, h=0.18, mat="clay")
    cylinder(0.16, 0.04, (0.0, -0.72, 0.02), m["wattle"], verts=16, radius_top=0.18)
    sphere(0.12, (0.0, -0.72, 0.035), m["wheat"], scale=(1, 1, 0.2), subdiv=2)
    banner(m, 0.88, 0.85, 1.15, w=0.16)


def lumber_camp_asian():
    """A woodcutters' camp: an open shed of rough posts under a thick
    thatched gable, logs stacked under it, bamboo poles in an A-frame rack,
    a log on trestles with a frame saw in the cut, a chopping block and a
    banner."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=90, mat=m["loess"])
    sx, sy, sw, sd, sh = 0.25, 0.45, 1.0, 0.7, 0.62
    for px in (sx - sw / 2, sx + sw / 2):
        for py in (sy - sd / 2, sy + sd / 2):
            cylinder(0.04, sh, (px, py, sh / 2), m["bark"], verts=8)
    for py in (sy - sd / 2, sy + sd / 2):
        box((sw + 0.1, 0.07, 0.07), (sx, py, sh - 0.02), m["beam"])
    roof(m, "gable", sw, sd, 0.36, (sx, sy, sh + 0.02), mat=m["thatch"], style="thatch", overhang=0.14, seed=91)
    mdl._log_stack(m, sx, sy, rows=(3, 2), length=0.85, r=0.085)
    mdl._log_stack(m, -0.45, -0.5, rows=(3, 2, 1), length=0.72)
    # An A-frame rack of bamboo poles.
    rx, ry = -0.72, 0.42
    for dy in (-0.3, 0.3):
        for s in (-1, 1):
            box((0.035, 0.035, 0.62), (rx + s * 0.09, ry + dy, 0.29), m["beam"], rot=(0, s * 0.3, 0))
    box((0.035, 0.66, 0.035), (rx, ry, 0.56), m["beam"])
    for k in range(9):
        lean = -0.32 if k % 2 else 0.32
        cylinder(0.016, 1.0, (rx + lean * 0.35, ry - 0.24 + k * 0.06, 0.45), m["bamboo"], verts=6, rot=(0, lean, 0))
    # A log on trestles with a two-man frame saw in the cut.
    tx, ty = 0.38, -0.5
    for dx in (-0.25, 0.25):
        for s in (-1, 1):
            box((0.035, 0.035, 0.36), (tx + dx, ty + s * 0.06, 0.16), m["beam"], rot=(s * 0.35, 0, 0))
    cylinder(0.08, 0.78, (tx, ty, 0.35), m["bark"], verts=10, rot=(0, math.pi / 2, 0))
    cylinder(0.072, 0.012, (tx + 0.39, ty, 0.35), tint(m["wood"], 1.3), verts=10, rot=(0, math.pi / 2, 0))
    saw = mdl._root(tx + 0.08, ty, 0.35, 0.0)
    for dy in (-0.22, 0.22):
        box((0.02, 0.02, 0.3), (0, dy, 0.02), m["beam"], parent=saw)
    box((0.012, 0.46, 0.006), (0, 0, -0.06), m["metal"], parent=saw)
    box((0.02, 0.46, 0.02), (0, 0, 0.16), m["beam"], parent=saw)
    mdl._wood_chips(m, tx + 0.08, ty - 0.05, seed=90, r=0.22)
    mdl._chopping_block(m, -0.05, -0.75)
    banner(m, 0.88, -0.85, 1.1, w=0.15)


def windlass(m, x, y, rot=0.0):
    """A windlass over a shaft: two forked posts carrying a drum with
    cranks, a rope down the shaft and a basket hauled up to the lip."""
    root = mdl._root(x, y, 0.0, rot)
    box((0.42, 0.42, 0.06), (0, 0, 0.03), m["beam"], parent=root)
    box((0.3, 0.3, 0.065), (0, 0, 0.035), m["black"], parent=root, bevel=False)
    for s in (-1, 1):
        box((0.05, 0.05, 0.48), (s * 0.24, 0, 0.24), m["beam"], parent=root)
        box((0.05, 0.12, 0.04), (s * 0.24, 0, 0.47), m["beam"], parent=root)
        box((0.08, 0.03, 0.16), (s * 0.3, 0, 0.42), m["beam"], parent=root, rot=(0.5, 0, 0))
    cylinder(0.06, 0.46, (0, 0, 0.47), m["plank"], verts=10, rot=(0, math.pi / 2, 0), parent=root)
    for k in range(3):
        ring(0.062, 0.01, (-0.12 + 0.12 * k, 0, 0.47), m["rope"], rot=(0, math.pi / 2, 0), parent=root, segments=10)
    cylinder(0.005, 0.3, (0.0, -0.06, 0.3), m["rope"], verts=4, parent=root)
    cylinder(0.07, 0.1, (0.0, -0.06, 0.12), m["wattle"], verts=10, radius_top=0.08, parent=root)
    sphere(0.06, (0.0, -0.06, 0.17), m["copper"], scale=(1, 1, 0.4), subdiv=1, parent=root)
    return root


def mine_asian():
    """A copper mine: a square timber adit into the hill, its lintel hung
    with a team cloth; a windlass over a shaft, a thatched lean-to for the
    tools, baskets of green ore, a crushing stone and a banner."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=93, mat=m["loess"])
    mdl._mine_mound(m, seed=12)
    # Green streaks of ore on the hill.
    rng = random.Random(93)
    for k in range(7):
        a = rng.uniform(0.6, 2.4)
        sphere(0.06, (0.25 + 0.55 * math.cos(a), 0.35 + 0.5 * math.sin(a), 0.32 + rng.uniform(0, 0.25)), m["copper"], scale=(1.6, 1, 0.4), subdiv=1)
    box((0.5, 0.3, 0.6), (0, -0.15, 0.3), m["window"], bevel=False)
    for k, dy in enumerate((0.1, 0.0)):
        mat = tint(m["beam"], 0.6 + 0.25 * k)
        for x in (-0.24, 0.24):
            box((0.08, 0.08, 0.6), (x, -0.25 + dy, 0.3), mat)
        box((0.6, 0.09, 0.09), (0, -0.25 + dy, 0.64), mat)
    front = Wall("-y", -0.3)
    front.box(0.0, 0.53, 0.34, 0.14, 0.012, m["team"], out=0.0)
    for u in (-0.12, 0.0, 0.12):
        front.box(u, 0.42, 0.08, 0.1, 0.012, m["team"], out=0.0)
    windlass(m, 0.55, -0.4, rot=0.2)
    # A thatched lean-to with tools against the hill.
    for px in (-0.78, -0.38):
        box((0.04, 0.04, 0.46), (px, -0.4, 0.23), m["beam"])
    tiled_lean_to(0.5, 0.36, 0.14, (-0.58, -0.05, 0.56), m["thatch"], style="thatch", overhang=0.05, thickness=0.04, seed=94)
    mdl._lean_tool(m, Wall("-y", -0.36), -0.68, "pick", h=0.44)
    mdl._lean_tool(m, Wall("-y", -0.36), -0.5, "shovel", h=0.44)
    for k, (bx, by) in enumerate(((-0.2, -0.75), (0.02, -0.82))):
        cylinder(0.09, 0.14, (bx, by, 0.07), m["wattle"], verts=12, radius_top=0.11)
        sphere(0.085, (bx, by, 0.14), m["copper"], scale=(1, 1, 0.45), subdiv=1)
    box((0.3, 0.26, 0.12), (-0.72, -0.78, 0.06), m["stone"])
    sphere(0.07, (-0.7, -0.78, 0.15), m["rock"], subdiv=1)
    mdl._boulders(m, seed=95, spots=((0.82, -0.05, 0.09), (-0.85, 0.2, 0.07)))
    banner(m, 0.75, 0.6, 1.3, w=0.16)


# Farm --------------------------------------------------------------------------------


def farm_asian(stage="ripe"):
    """Two rice paddies behind an earth bund and a strip of millet before
    them, at one stage of the season, in a woven fence; in the front corner
    a farmstead of rammed earth under thatch, a well with its sweep, a team
    banner, and at harvest the rice hung to dry and the millet in stooks.
    Everything but the front corner stays knee-high."""
    m = mats()
    h = mdl.FARM_HALF
    e = h - 0.05
    mdl.dirt_patch(h, h, seed=96, mat=m["loess"])
    box((2 * h - 0.1, 2 * h - 0.1, 0.04), (0, 0, 0.02), m["soil"])
    rng = random.Random(96)
    pigs = stage == fields.PIGS
    stage = fields.crop_stage(stage)
    if stage == "harvested":
        floor = fields.soil_material("paddy_mud", (0.2, 0.15, 0.1), (0.1, 0.075, 0.05), roughness=0.45, scale=9.0)
    else:
        floor = fields.paddy_water()
    plants = fields.Plants(f"anc_as_rice_{stage}")
    side = 1.2
    py = 0.74
    for px in (-0.67, 0.67):
        box((side, side, 0.02), (px, py, 0.065), floor, bevel=False)
        fields.paddy(plants, rng, px, py, side / 2 - 0.03, 0.075, stage)
    bund = tint(m["soil"], 1.12)
    box((2 * h - 0.1, 0.12, 0.08), (0, 0.08, 0.06), bund)
    box((0.12, 1.36, 0.08), (0, 0.76, 0.06), bund)
    if stage == "harvested":
        # Sheaves of rice hung over a bamboo rail at the back.
        x0, x1, y = 0.12, 1.2, h - 0.2
        for x in (x0, (x0 + x1) / 2, x1):
            for lean in (-0.12, 0.12):
                cylinder(0.012, 0.36, (x, y + lean * 0.5, 0.17), m["bamboo"], verts=6, rot=(lean * 2.5, 0, 0))
        cylinder(0.012, x1 - x0 + 0.06, ((x0 + x1) / 2, y, 0.31), m["bamboo"], verts=6, rot=(0, math.pi / 2, 0))
        k = 0
        while x0 + 0.07 + k * 0.13 < x1 - 0.04:
            fields.rice_sheaf(plants, rng, x0 + 0.07 + k * 0.13, y, 0.31)
            k += 1
    plants.finish()
    # Millet before the paddies.
    soil = fields.soil_material("anc_as_field_soil", (0.36, 0.25, 0.14), (0.2, 0.13, 0.07))
    if pigs:
        fields.pig_pen(-0.1, h - 0.14, -h + 0.16, -0.06, seed=97, pigs=5)
    else:
        fields.wheat_field(stage, -0.1, h - 0.14, -h + 0.16, -0.06, seed=97, soil=soil, stooks=((0.3, -0.5), (0.95, -0.9), (0.85, -0.3)))
    # A woven fence along the back.
    wattle_fence(m, (-e, e), (e, e), h=0.2)
    wattle_fence(m, (e, -e), (e, e), h=0.2)
    # The farmstead in the front corner.
    fx, fy, fw, fd = -1.05, -0.78, 0.58, 0.5
    earth_block(m, fx, fy, fw, fd, 0.0, 0.42, seed=98)
    door(m, Wall("-y", fy - fd / 2), fx + 0.08, 0.0, w=0.18, h=0.32, team=True)
    bar_window(m, Wall("-x", fx - fw / 2), fy + 0.05, 0.27, w=0.14, h=0.1)
    roof(m, "hip", fw, fd, 0.3, (fx, fy, 0.42), mat=m["thatch"], style="thatch", overhang=0.13, ridge=0.2, seed=99)
    well(m, -0.32, -1.18)
    mdl._sack(m, -1.32, -1.25, rot=0.4, r=0.08)
    mdl._sack(m, -1.18, -1.32, rot=1.1, r=0.075)
    jar(m, -1.38, -0.38, h=0.16)
    banner(m, -e + 0.04, -e + 0.04, 1.05, w=0.15)


# Library, university ---------------------------------------------------------------


def slip_book(m, x, y, z, rot=0.0, r=0.035, ln=0.16, open_=False):
    """A book of bamboo slips: rolled up and tied, or laid open flat."""
    if open_:
        root = mdl._root(x, y, z, rot)
        for k in range(9):
            box((0.018, ln, 0.006), (-0.08 + k * 0.02, 0, 0.003), tint(m["slip"], 0.95 + 0.06 * (k % 2)), parent=root, bevel=False)
        for dy in (-ln * 0.3, ln * 0.3):
            box((0.19, 0.006, 0.008), (0, dy, 0.006), m["rope"], parent=root, bevel=False)
        return root
    cylinder(r, ln, (x, y, z + r), m["slip"], verts=12, rot=(0, math.pi / 2, rot))
    ring(r + 0.002, 0.004, (x, y, z + r), m["rope"], rot=(0, math.pi / 2, rot), segments=12)
    return None


def slip_rack(m, x, y, rot=0.0, w=0.5, levels=3):
    """Open shelves of rolled slip books."""
    root = mdl._root(x, y, 0.0, rot)
    hh = 0.13 * levels + 0.06
    for s in (-1, 1):
        box((0.03, 0.18, hh), (s * w / 2, 0, hh / 2), m["beam"], parent=root)
    for k in range(levels + 1):
        box((w, 0.18, 0.02), (0, 0, 0.04 + k * 0.13), m["beam"], parent=root)
    rng = random.Random(int(x * 100 + y * 10))
    for k in range(levels):
        n = 5
        for j in range(n):
            c = cylinder(0.028, 0.15, (-w / 2 + 0.06 + j * (w - 0.12) / (n - 1), 0, 0.08 + k * 0.13), tint(m["slip"], rng.uniform(0.85, 1.1)), verts=10, rot=(math.pi / 2, 0, 0), parent=root)
    return root


def stele(m, x, y, h=0.6, w=0.26, rot=0.0, base=True, mat="stone"):
    """An upright stone tablet on a low plinth, columns of carved lines
    down its face, and a round head."""
    root = mdl._root(x, y, 0.0, rot)
    if base:
        box((w + 0.12, 0.2, 0.08), (0, 0, 0.04), m["stone"], parent=root)
    z0 = 0.08 if base else 0.0
    face = tint(m[mat], 0.92)
    box((w, 0.07, h), (0, 0, z0 + h / 2), face, parent=root)
    sphere(w / 2, (0, 0, z0 + h), face, scale=(1, 0.27, 0.55), subdiv=2, parent=root)
    for k in range(5):
        box((0.012, 0.075, h * 0.7), (-w * 0.34 + k * w * 0.17, 0, z0 + h * 0.45), tint(m[mat], 0.55), parent=root, bevel=False)
    return root


def library_asian():
    """An archive tower: a two-storey hall on a high terrace of rammed
    earth, its lower storey walled in earth with team doors, its upper one a
    timber hall with a railed gallery under a straight hipped roof; below,
    slip books laid out to air on mats, racks of them under a lean-to, a
    stone tablet and a banner."""
    m = mats()
    mdl.dirt_patch(1.5, 1.5, seed=101, mat=m["loess"])
    tx, ty, tw, td = 0.22, 0.32, 2.1, 1.9
    T = 0.5
    terrace(m, tx, ty, tw, td, T, seed=101, steps=("-y", tx, 0.6))
    # Lower storey of earth, with doors.
    lw, ld = 1.5, 1.3
    earth_block(m, tx, ty + 0.05, lw, ld, T, T + 0.62, seed=102)
    door(m, Wall("-y", ty + 0.05 - ld / 2), tx, T, w=0.34, h=0.48)
    bar_window(m, Wall("-x", tx - lw / 2), ty + 0.05, T + 0.36, w=0.3, h=0.14)
    for wall, u in ((Wall("-y", ty + 0.05 - ld / 2), tx - 0.45), (Wall("-y", ty + 0.05 - ld / 2), tx + 0.45)):
        bar_window(m, wall, u, T + 0.36, w=0.2, h=0.14)
    z = T + 0.62
    box((lw + 0.04, ld + 0.04, 0.08), (tx, ty + 0.05, z + 0.04), m["beam"])
    roof(m, "hip", lw, ld, 0.16, (tx, ty + 0.05, z + 0.08), overhang=0.22, ridge=lw * 0.9, seed=103, ends=False)
    # The upper storey, a timber hall with a railed gallery.
    z += 0.2
    uw, ud = 1.12, 0.94
    box((uw + 0.24, ud + 0.24, 0.05), (tx, ty + 0.05, z + 0.025), m["beam"])
    for side, plane, a, b in (("-y", ty + 0.05 - ud / 2 - 0.12, tx - uw / 2 - 0.12, tx + uw / 2 + 0.12), ("-x", tx - uw / 2 - 0.12, ty + 0.05 - ud / 2 - 0.12, ty + 0.05 + ud / 2 + 0.12)):
        wall = Wall(side, plane)
        wall.box((a + b) / 2, z + 0.15, b - a, 0.025, 0.025, m["post"])
        for j in range(8):
            wall.box(a + (b - a) * j / 7, z + 0.1, 0.018, 0.1, 0.018, m["post"], bevel=False)
    top = hall(m, tx, ty + 0.05, uw, ud, z + 0.05, z + 0.58, bays=(3, 3), doors={("-y", 1)}, lit={("-y", 0), ("-x", 1)})
    roof(m, "hip", uw, ud, 0.52, (tx, ty + 0.05, top), overhang=0.3, ridge=0.35, seed=104)
    for wall, u in ((Wall("-y", ty + 0.05 - ud / 2), tx - 0.37), (Wall("-y", ty + 0.05 - ud / 2), tx + 0.37)):
        wall.box(u, z + 0.42, 0.1, 0.3, 0.012, m["team"], out=0.04)
    # Slip books airing on mats, a rack of them under a lean-to.
    for k, (bx, by) in enumerate(((-0.75, -1.1), (-0.35, -1.18))):
        box((0.34, 0.26, 0.012), (bx, by, 0.006), m["straw"], bevel=False)
        slip_book(m, bx, by, 0.012, rot=0.1 * k, open_=True)
    slip_book(m, -1.05, -0.85, 0.0, rot=0.6)
    slip_book(m, -1.0, -0.98, 0.0, rot=0.2)
    rx = -1.3
    for py in (-0.55, 0.55):
        box((0.04, 0.04, 0.62), (rx + 0.12, py, 0.31), m["beam"])
    tiled_lean_to(1.15, 0.32, 0.12, (rx - 0.02, 0.0, 0.66), m["tile"], style="barrel", overhang=0.05, thickness=0.03, seed=105, parent=None)
    slip_rack(m, rx, -0.22, rot=math.pi / 2, w=0.5)
    slip_rack(m, rx, 0.32, rot=math.pi / 2, w=0.5)
    stele(m, 1.1, -1.05, h=0.55, rot=0.0)
    banner(m, 1.35, -0.35, 1.45)


def gnomon(m, x, y, rot=0.0):
    """A sun gnomon: an upright bronze post at the end of a long stone
    scale laid north, marked off along its length."""
    root = mdl._root(x, y, 0.0, rot)
    box((0.9, 0.12, 0.06), (0.4, 0, 0.03), m["stone"], parent=root)
    for k in range(9):
        box((0.008, 0.1, 0.004), (0.05 + k * 0.1, 0, 0.062), m["black"], parent=root, bevel=False)
    box((0.06, 0.06, 0.62), (0.0, 0, 0.37), m["bronze"], parent=root)
    box((0.12, 0.14, 0.08), (0.0, 0, 0.06), m["stone"], parent=root)
    return root


def university_asian():
    """An academy: a lecture hall with team doors on a stamped-earth terrace
    under a straight hipped roof of grey tiles; down the side a long roofed
    gallery sheltering a row of stone tablets carved with the classics; in
    the court a sun gnomon, mats with slip books, a cauldron, and a gate of
    two posts in a low rammed-earth wall."""
    m = mats()
    mdl.dirt_patch(1.5, 1.5, seed=111, mat=m["loess"])
    # The lecture hall along the back.
    hx, hy, hw, hd = -0.3, 0.88, 2.0, 1.0
    terrace(m, hx, hy, hw + 0.24, hd + 0.24, 0.26, seed=111, steps=("-y", hx, 0.5))
    top = hall(m, hx, hy, hw, hd, 0.26, 0.98, bays=(5, 2), doors={("-y", 2)}, lit={("-y", 1), ("-y", 3), ("-x", 0)})
    roof(m, "hip", hw, hd, 0.62, (hx, hy, top), overhang=0.28, seed=112)
    mdl._plaque(m, Wall("-y", hy - hd / 2), hx, 1.02, w=0.36, h=0.11, out=0.06)
    # The gallery of tablets down the right side.
    gx, gy, gl = 1.12, -0.32, 1.9
    terrace(m, gx, gy, 0.6, gl, 0.1, seed=113)
    for py in (gy - gl / 2 + 0.06, gy - gl / 6, gy + gl / 6, gy + gl / 2 - 0.06):
        for px in (gx - 0.22, gx + 0.22):
            box((0.06, 0.06, 0.8), (px, py, 0.5), m["post"])
    for px in (gx - 0.22, gx + 0.22):
        box((0.07, gl, 0.07), (px, gy, 0.92), m["beam"])
    groot = mdl._root(gx, gy, 0.96, math.pi / 2)
    roof(m, "gable", gl, 0.5, 0.26, (0, 0, 0), overhang=0.14, parent=groot, seed=114, faces=())
    for k in range(6):
        stele(m, gx, gy - gl / 2 + 0.2 + k * (gl - 0.4) / 5, h=0.56, w=0.24, rot=math.pi / 2, base=True, mat="dark_stone").location.z = 0.1
    # The court.
    gnomon(m, -0.95, -0.5, rot=math.pi / 2)
    for k, (bx, by) in enumerate(((-0.3, -0.35), (0.15, -0.45))):
        box((0.34, 0.26, 0.012), (bx, by, 0.006), m["straw"], bevel=False)
        slip_book(m, bx, by, 0.012, rot=0.15 * k, open_=True)
    ding(m, 0.35, 0.05, s=0.85)
    # The low wall in front, and the gate.
    wall_run(m, (-1.45, -1.42), (-0.62, -1.42), h=0.34, t=0.12, seed=115)
    wall_run(m, (-0.02, -1.42), (0.75, -1.42), h=0.34, t=0.12, seed=116)
    wall_run(m, (-1.45, -1.36), (-1.45, 0.2), h=0.34, t=0.12, seed=117)
    for s in (-0.56, -0.08):
        box((0.08, 0.08, 0.78), (s, -1.42, 0.39), m["post"])
    box((0.68, 0.1, 0.07), (-0.32, -1.42, 0.7), m["beam"])
    box((0.8, 0.12, 0.06), (-0.32, -1.42, 0.79), m["post"])
    box((0.3, 0.03, 0.12), (-0.32, -1.48, 0.6), m["team"])
    banner(m, -1.25, -1.15, 1.4)
    mdl._pine(m, -1.2, 0.0, s=0.9, seed=111)


# Lumber mill, smelter -----------------------------------------------------------------


def lumber_mill_asian():
    """A sawyers' shed: an open hall of oxblood posts on a low earth plinth
    under a straight gabled roof of grey tiles; under it a log on a raised
    sawing frame with a long frame saw in the cut, and around it planks
    stacked crosswise to season, a handcart of boards, adzes and a banner."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=121, mat=m["loess"])
    # The shed at the back, planks stacked under it.
    sx, sy, sw, sd = 0.32, 0.48, 1.0, 0.72
    terrace(m, sx, sy, sw + 0.12, sd + 0.12, 0.1, seed=121)
    earth_block(m, sx, sy + sd / 2 - 0.06, sw, 0.12, 0.1, 0.72, seed=122, sides=("-y",))
    for px in (sx - sw / 2 + 0.04, sx + sw / 2 - 0.04):
        box((0.07, 0.07, 0.62), (px, sy - sd / 2 + 0.04, 0.41), m["post"])
    box((0.07, 0.07, 0.62), (sx - sw / 2 + 0.04, sy + 0.1, 0.41), m["post"])
    box((sw + 0.06, 0.08, 0.08), (sx, sy - sd / 2 + 0.04, 0.72), m["post"])
    box((0.08, sd, 0.08), (sx - sw / 2 + 0.04, sy, 0.72), m["post"])
    roof(m, "gable", sw, sd, 0.36, (sx, sy, 0.76), overhang=0.15, seed=123, end_mat=m["lime"])
    mdl._planks(m, sx + 0.05, sy + 0.02, levels=5, length=0.7)
    # The sawing frame in the yard: two trestles raising a squared log
    # sawn half way into boards, a long frame saw standing in the cut.
    fx, fy = -0.28, -0.3
    for dx in (-0.3, 0.3):
        for s2 in (-1, 1):
            box((0.035, 0.035, 0.44), (fx + dx, fy + s2 * 0.08, 0.2), m["beam"], rot=(s2 * 0.3, 0, 0))
        box((0.06, 0.26, 0.04), (fx + dx, fy, 0.41), m["beam"])
    box((0.5, 0.17, 0.15), (fx - 0.2, fy, 0.505), tint(m["wood"], 1.05))
    cylinder(0.075, 0.012, (fx - 0.455, fy, 0.505), tint(m["wood"], 1.35), verts=10, rot=(0, math.pi / 2, 0))
    for k in range(3):
        box((0.42, 0.17, 0.035), (fx + 0.26, fy, 0.45 + k * 0.05), tint(m["wood"], 1.2 + 0.05 * k))
    saw = mdl._root(fx + 0.05, fy, 0.5, 0.0)
    for dy in (-0.16, 0.16):
        box((0.022, 0.022, 0.7), (0, dy, 0.02), m["beam"], parent=saw)
    box((0.006, 0.024, 0.68), (0, 0, 0.02), m["metal"], parent=saw)
    box((0.022, 0.36, 0.022), (0, 0, 0.36), m["beam"], parent=saw)
    box((0.022, 0.36, 0.022), (0, 0, -0.32), m["beam"], parent=saw)
    mdl._sawdust(m, fx + 0.05, fy - 0.05, r=0.14, seed=121)
    # Planks seasoning, a handcart of boards, an axe.
    mdl._planks(m, 0.55, -0.55, levels=4, length=0.62)
    cart = mdl._root(-0.62, 0.42, 0.0, math.radians(100))
    for s2 in (-1, 1):
        ring(0.13, 0.02, (0, s2 * 0.17, 0.13), m["beam"], rot=(math.pi / 2, 0, 0), parent=cart, segments=14)
    box((0.42, 0.3, 0.03), (0, 0, 0.2), m["plank"], parent=cart)
    for k in range(3):
        box((0.55, 0.08, 0.025), (0.04, -0.09 + k * 0.09, 0.23), tint(m["wood"], 1.1 + 0.05 * k), parent=cart)
    for s2 in (-1, 1):
        box((0.4, 0.03, 0.03), (-0.38, s2 * 0.12, 0.2), m["beam"], parent=cart)
    mdl._chopping_block(m, -0.72, -0.72)
    banner(m, 0.85, 0.85, 1.15, w=0.15)


def furnace(m, x, y, r=0.2, h=0.95):
    """A round shaft furnace of clay, tapering, banded with straw rope, a
    glowing tap hole at its foot and a clay pipe from the bellows."""
    glow, hot = mdl._glow()
    cylinder(r + 0.06, 0.12, (x, y, 0.06), tint(m["clay"], 0.8), verts=16)
    body = cylinder(r, h, (x, y, h / 2 + 0.1), m["clay"], verts=16, radius_top=r * 0.6)
    lumpy(body, strength=0.008, size=0.08, seed=3)
    for z in (0.35, 0.65):
        ring(r - (r * 0.4) * (z - 0.1) / h + 0.004, 0.012, (x, y, z), m["rope"], segments=16)
    ring(r * 0.6, 0.02, (x, y, h + 0.1), tint(m["clay"], 0.6), segments=14)
    cylinder(r * 0.5, 0.012, (x, y, h + 0.1), hot, verts=12)
    wall = Wall("-y", y - r)
    wall.box(x, 0.2, 0.1, 0.1, 0.03, glow, out=-0.01, bevel=False)
    wall.box(x, 0.2, 0.05, 0.05, 0.035, hot, out=-0.008, bevel=False)
    sphere(0.06, (x, y - r - 0.06, 0.03), hot, scale=(1.2, 1, 0.3), subdiv=1)
    return body


def bag_bellows(m, x, y, rot=0.0):
    """A pair of leather bag bellows on a frame, their pipes to the
    furnace."""
    root = mdl._root(x, y, 0.0, rot)
    box((0.36, 0.28, 0.06), (0, 0, 0.03), m["beam"], parent=root)
    for s in (-1, 1):
        sphere(0.11, (0, s * 0.07, 0.15), m["leather"], scale=(1.4, 0.6, 0.7), subdiv=2, parent=root)
        box((0.32, 0.12, 0.02), (0, s * 0.07, 0.23), m["plank"], parent=root, rot=(0, 0.12 * s, 0))
    cylinder(0.02, 0.3, (0.3, 0, 0.12), m["clay"], verts=8, rot=(0, math.pi / 2, 0), parent=root)
    return root


def bells(m, x, y, rot=0.0):
    """A rack of cast bronze bells in a row, largest to smallest, hung from
    a crossbeam between two posts."""
    root = mdl._root(x, y, 0.0, rot)
    for s in (-1, 1):
        box((0.05, 0.05, 0.62), (s * 0.34, 0, 0.31), m["post"], parent=root)
        box((0.05, 0.16, 0.04), (s * 0.34, 0, 0.02), m["post"], parent=root)
    box((0.8, 0.05, 0.05), (0, 0, 0.6), m["post"], parent=root)
    for k in range(5):
        r = 0.075 - 0.009 * k
        bx = -0.24 + k * 0.12
        cylinder(0.004, 0.08, (bx, 0, 0.55), m["rope"], verts=4, parent=root)
        cylinder(r, r * 2.0, (bx, 0, 0.5 - r), m["bronze"], verts=12, radius_top=r * 0.6, parent=root)
    return root


def smelter_asian():
    """A bronze-casting yard: a round clay shaft furnace aglow at its foot,
    fed by leather bag bellows, beside an open shed of oxblood posts under a
    straight hipped roof of grey tiles; clay moulds and a crucible, a rack
    of new-cast bells, a cauldron, ingots, ore and charcoal."""
    m = mats()
    mdl.dirt_patch(1.0, 1.0, seed=131, mat=m["loess"])
    # The open shed at the back.
    sx, sy, sw, sd = 0.35, 0.45, 0.95, 0.75
    terrace(m, sx, sy, sw + 0.1, sd + 0.1, 0.1, seed=131)
    earth_block(m, sx, sy + sd / 2 - 0.06, sw, 0.12, 0.1, 0.66, seed=132, sides=("-y",))
    for px in (sx - sw / 2 + 0.04, sx + sw / 2 - 0.04):
        for py in (sy - sd / 2 + 0.04,):
            box((0.07, 0.07, 0.56), (px, py, 0.38), m["post"])
    box((0.07, 0.07, 0.56), (sx - sw / 2 + 0.04, sy + 0.1, 0.38), m["post"])
    box((sw + 0.06, 0.08, 0.08), (sx, sy - sd / 2 + 0.04, 0.66), m["post"])
    box((0.08, sd, 0.08), (sx - sw / 2 + 0.04, sy, 0.66), m["post"])
    roof(m, "hip", sw, sd, 0.32, (sx, sy, 0.7), overhang=0.15, ridge=0.35, seed=133)
    bells(m, sx + 0.05, sy + 0.05, rot=0.0)
    # The furnace and bellows, out in the open.
    furnace(m, -0.52, 0.32, r=0.2, h=0.95)
    bag_bellows(m, -0.6, -0.12, rot=math.radians(70))
    # Moulds, a crucible, ingots, the cast cauldron.
    for k, (mx, my) in enumerate(((0.05, -0.45), (0.22, -0.55))):
        cylinder(0.08, 0.14, (mx, my, 0.07), m["clay"], verts=12, radius_top=0.06)
        cylinder(0.04, 0.01, (mx, my, 0.142), m["black"], verts=10)
    cylinder(0.07, 0.1, (-0.2, -0.62, 0.05), m["grey_clay"], verts=12, radius_top=0.08)
    mdl._ingots(m, 0.55, -0.35, mat="bronze")
    ding(m, 0.6, -0.7, s=0.75)
    mdl._ore_heap(m, -0.78, -0.62, seed=133, radius=0.18)
    sphere(0.16, (-0.88, -0.25, 0.02), m["coal"], scale=(1, 0.9, 0.4), subdiv=2)
    banner(m, -0.88, 0.88, 1.2, w=0.15)


# Market, temple ----------------------------------------------------------------------


def shop_row(m, g, x0, x1, y, depth=0.42, h=0.62, seed=0, goods=()):
    """A row of shop stalls under a lean-to of grey tiles, their backs in
    rammed earth, open toward -Y on posts, each bay with team hangings and
    its goods out on a low counter."""
    w = x1 - x0
    earth_block(m, (x0 + x1) / 2, y + depth / 2 - 0.05, w, 0.1, 0.0, h + 0.1, seed=seed, sides=("-y", "-x"))
    n = len(goods)
    for k in range(n + 1):
        box((0.05, 0.05, h), (x0 + w * k / n, y - depth / 2 + 0.03, h / 2), m["post"])
    box((w + 0.04, 0.06, 0.06), ((x0 + x1) / 2, y - depth / 2 + 0.03, h - 0.03), m["post"])
    tiled_lean_to(w, depth, 0.14, ((x0 + x1) / 2, y + depth / 2 - 0.05, h + 0.12), m["tile"], style="barrel", overhang=0.08, thickness=0.03, seed=seed)
    wall = Wall("-y", y - depth / 2 + 0.02)
    for k, kind in enumerate(goods):
        u = x0 + w * (k + 0.5) / n
        bw = w / n
        for j in range(2):
            wall.box(u - bw / 4 + j * bw / 2, h - 0.12, bw / 2 - 0.03, 0.14, 0.01, m["team"], out=0.0)
        box((bw - 0.1, 0.16, 0.16), (u, y - depth / 2 - 0.06, 0.08), m["plank"])
        if kind == "jars":
            for dx in (-0.08, 0.06):
                jar(m, u + dx, y - depth / 2 - 0.06, z=0.16, h=0.12, mat="clay")
        elif kind == "cloth":
            for j in range(3):
                box((0.14, 0.08, 0.04), (u, y - depth / 2 - 0.06, 0.18 + j * 0.04), m["team"] if j == 1 else tint(m["canvas"], 0.9 + 0.1 * j))
        else:
            mdl._heap(m, u, y - depth / 2 - 0.06, 0.16, g.get(kind) or m[kind], r=0.07, tray="basket", seed=seed + k)


def market_asian():
    """A walled market: a two-storey market tower in the middle, a drum
    under its roof and a team flag above, rows of shop stalls under lean-to
    roofs along two sides, goods, jars and carts, inside a low rammed-earth
    wall with a gate of two posts."""
    m = mats()
    g = mdl._market_mats()
    mdl.dirt_patch(1.5, 1.5, seed=141, mat=m["loess"])
    # Shop rows along the back and the right.
    shop_row(m, g, -0.95, 1.0, 1.1, seed=142, goods=("persimmon", "jars", "cloth", "grain"))
    _rotated_row(m, g)
    # The market tower.
    tx, ty, tw = -0.15, 0.0, 0.72
    earth_block(m, tx, ty, tw, tw, 0.0, 0.72, seed=145)
    door(m, Wall("-y", ty - tw / 2), tx, 0.0, w=0.24, h=0.42)
    box((tw + 0.24, tw + 0.24, 0.05), (tx, ty, 0.745), m["beam"])
    for side, plane, a, b in (("-y", ty - tw / 2 - 0.12, tx - tw / 2 - 0.12, tx + tw / 2 + 0.12), ("-x", tx - tw / 2 - 0.12, ty - tw / 2 - 0.12, ty + tw / 2 + 0.12)):
        wall = Wall(side, plane)
        wall.box((a + b) / 2, 0.9, b - a, 0.025, 0.025, m["post"])
        for j in range(6):
            wall.box(a + (b - a) * j / 5, 0.84, 0.018, 0.1, 0.018, m["post"], bevel=False)
    uw = tw - 0.1
    for px in (tx - uw / 2, tx + uw / 2):
        for py in (ty - uw / 2, ty + uw / 2):
            box((0.06, 0.06, 0.56), (px, py, 1.05), m["post"])
    box((uw + 0.06, uw + 0.06, 0.08), (tx, ty, 1.33), m["post"])
    drum_root = mdl._root(tx, ty, 0.77, 0.0)
    for s in (-1, 1):
        box((0.04, 0.04, 0.36), (s * 0.16, 0, 0.18), m["beam"], parent=drum_root)
    cylinder(0.14, 0.2, (0, 0, 0.32), m["post"], verts=16, rot=(math.pi / 2, 0, 0), parent=drum_root)
    for s in (-1, 1):
        cylinder(0.13, 0.01, (0, s * 0.1, 0.32), m["canvas"], verts=16, rot=(math.pi / 2, 0, 0), parent=drum_root)
    box((uw + 0.04, uw + 0.04, 0.15), (tx, ty, 1.44), tint(m["beam"], 0.7))
    roof(m, "hip", uw, uw, 0.4, (tx, ty, 1.52), overhang=0.26, ridge=0.1, seed=146)
    cylinder(0.014, 0.42, (tx, ty, 2.0 + 0.0), m["beam"], verts=6)
    box((0.02, 0.26, 0.16), (tx, ty + 0.14, 2.1), m["team"])
    # Goods in the open: a cart, sacks, jars, a balance.
    mdl._cart(m, 0.65, -0.55, rot=math.radians(30), load="sacks", seed=141)
    for k, (jx, jy) in enumerate(((-0.95, -0.35), (-1.08, -0.22), (-0.9, -0.15))):
        jar(m, jx, jy, h=0.24 - 0.03 * k, mat="clay" if k % 2 else "grey_clay")
    mdl._rice_bales(m, -0.75, 0.45, rot=0.2)
    # The low wall and the gate.
    wall_run(m, (-1.45, -1.42), (-0.5, -1.42), h=0.34, t=0.12, seed=147)
    wall_run(m, (0.2, -1.42), (1.45, -1.42), h=0.34, t=0.12, seed=148)
    wall_run(m, (-1.45, -1.36), (-1.45, 1.42), h=0.34, t=0.12, seed=149)
    for s in (-0.44, 0.14):
        box((0.08, 0.08, 0.8), (s, -1.42, 0.4), m["post"])
    box((0.74, 0.1, 0.07), (-0.15, -1.42, 0.74), m["beam"])
    box((0.32, 0.03, 0.1), (-0.15, -1.48, 0.62), m["team"])
    banner(m, -1.25, -1.15, 1.3)
    banner(m, 1.3, -1.2, 1.3)


def _rotated_row(m, g):
    """The shop row down the right side: built along X, then turned."""
    import bpy

    before = set(bpy.context.scene.objects)
    shop_row(m, g, -0.82, 0.88, 0.0, seed=143, goods=("radish", "jars", "cabbage"))
    turn = mdl._root(1.12, 0.0, 0.0, -math.pi / 2)
    for obj in set(bpy.context.scene.objects) - before:
        if obj is not turn and obj.parent is None:
            obj.parent = turn


def chigi(m, x, y, z, s=1.0, rot=0.0):
    """Crossed boards rising from a gable end, past the ridge."""
    root = mdl._root(x, y, z, rot)
    for sd in (-1, 1):
        box((0.04 * s, 0.05 * s, 0.5 * s), (0, sd * 0.09 * s, 0.05 * s), m["beam"], rot=(sd * 0.62, 0, 0), parent=root)
    return root


def temple_asian():
    """A shrine: a hall of bare timber raised on posts under a steep, thick
    thatched gable, crossed boards rising from its gable ends and short logs
    laid across its ridge, a railed veranda and stairs up the front; it
    stands in a court fenced in timber, before it a round altar of stamped
    earth in three tiers with a bronze cauldron, and team banners at the
    gate."""
    m = mats()
    mdl.dirt_patch(1.5, 1.5, seed=151, mat=m["loess"])
    gravel = paint("anc_as_gravel", (0.5, 0.47, 0.4), (0.38, 0.35, 0.29), scale=30)
    box((2.3, 2.0, 0.02), (0.15, 0.5, 0.01), gravel, bevel=False)
    # The shrine, its ridge along X.
    sx, sy, sw, sd = 0.22, 0.7, 1.46, 0.92
    F = 0.46  # floor
    RH = 0.95  # the roof's rise
    for px in (sx - sw / 2, sx - sw / 6, sx + sw / 6, sx + sw / 2):
        for py in (sy - sd / 2, sy + sd / 2):
            cylinder(0.045, F, (px, py, F / 2), m["plank"], verts=10)
    for px in (sx - sw / 2 - 0.12, sx + sw / 2 + 0.12):  # the ridge posts outside the gables
        cylinder(0.05, F + 0.62 + RH, (px, sy, (F + 0.62 + RH) / 2), m["plank"], verts=10)
    box((sw + 0.36, sd + 0.36, 0.05), (sx, sy, F + 0.025), m["plank"])
    for side, plane, a, b in (("-y", sy - sd / 2 - 0.17, sx - sw / 2 - 0.17, sx - 0.2), ("-y", sy - sd / 2 - 0.17, sx + 0.2, sx + sw / 2 + 0.17), ("-x", sx - sw / 2 - 0.17, sy - sd / 2 - 0.17, sy + sd / 2 + 0.17)):
        wall = Wall(side, plane)
        wall.box((a + b) / 2, F + 0.17, b - a, 0.025, 0.025, m["plank"])
        n = max(2, int((b - a) / 0.14))
        for j in range(n + 1):
            wall.box(a + (b - a) * j / n, F + 0.11, 0.022, 0.12, 0.022, m["plank"], bevel=False)
    z1 = F + 0.62
    box((sw, sd, z1 - F), (sx, sy, (F + z1) / 2), m["plank"], bevel=False)
    front, left = Wall("-y", sy - sd / 2), Wall("-x", sx - sw / 2)
    for wall, a, b in ((front, sx - sw / 2, sx + sw / 2), (left, sy - sd / 2, sy + sd / 2)):
        n = int((b - a) / 0.09)
        for k in range(n + 1):
            wall.box(a + (b - a) * k / n, (F + z1) / 2, 0.012, z1 - F, 0.008, tint(m["plank"], 0.75), bevel=False)
        wall.box((a + b) / 2, z1 - 0.04, b - a + 0.06, 0.07, 0.04, m["beam"])
        wall.box((a + b) / 2, F + 0.04, b - a + 0.04, 0.06, 0.04, m["beam"])
    door(m, front, sx, F + 0.02, w=0.34, h=0.46)
    front.box(sx, z1 + 0.02, 0.44, 0.12, 0.01, m["team"], out=0.03)
    # Stairs up to the veranda.
    for k in range(4):
        box((0.36, 0.1, 0.03), (sx, sy - sd / 2 - 0.22 - k * 0.1, F - 0.02 - k * 0.1), m["plank"])
    for s in (-1, 1):
        mdl.stretch(mdl.rod(0.018, m["plank"]), (sx + s * 0.2, sy - sd / 2 - 0.62, 0.0), (sx + s * 0.2, sy - sd / 2 - 0.17, F + 0.2))
    # The thatched gable, steep and thick, with its crossed boards and logs.
    roof(m, "gable", sw + 0.06, sd, RH, (sx, sy, z1), mat=m["thatch"], style="thatch", overhang=0.26, end_mat=m["plank"], seed=152)
    rz = z1 + RH
    box((sw + 0.4, 0.16, 0.1), (sx, sy, rz + 0.1), m["beam"])
    for k in range(5):
        cylinder(0.065, 0.3, (sx - sw / 2 + 0.15 + k * (sw - 0.3) / 4, sy, rz + 0.2), m["beam"], verts=12, rot=(math.pi / 2, 0, 0))
    for s in (-1, 1):
        chigi(m, sx + s * (sw / 2 + 0.3), sy, rz + 0.05, s=1.15, rot=0.0)
    # The round altar and its cauldron.
    ax, ay = -0.55, -0.55
    for k, (r, hh) in enumerate(((0.48, 0.1), (0.36, 0.2), (0.24, 0.3))):
        cylinder(r, hh, (ax, ay, hh / 2), tint(m["earth"], 0.85 + 0.06 * k), verts=24)
        ring(r, 0.01, (ax, ay, hh), m["grey_clay"], segments=24)
    ding(m, ax, ay, s=0.6)
    # The fence round the court, and the gate.
    for a, b in (((-1.42, -1.42), (-0.25, -1.42)), ((0.55, -1.42), (1.42, -1.42)), ((-1.42, -1.42), (-1.42, 1.42)), ((-1.42, 1.42), (1.42, 1.42)), ((1.42, -1.42), (1.42, 1.42))):
        mdl._fence(m, a, b, posts=max(3, int(math.hypot(b[0] - a[0], b[1] - a[1]) / 0.3)), h=0.32, mat="plank", rail="plank")
    for s in (-0.22, 0.52):
        cylinder(0.04, 0.82, (s, -1.42, 0.41), m["plank"], verts=10)
    box((0.94, 0.08, 0.06), (0.15, -1.42, 0.82), m["plank"])
    box((0.8, 0.06, 0.05), (0.15, -1.42, 0.68), m["plank"])
    banner(m, -0.38, -1.3, 1.3, toward=-1)
    banner(m, 0.68, -1.3, 1.3)
    mdl._pine(m, 1.15, -0.9, s=1.0, seed=151)


# Dockyard ----------------------------------------------------------------------------


def dockyard_asian():
    """A shipyard with the water toward +X: a boathouse of oxblood posts on
    a rammed-earth plinth under a thick thatched gable, open toward the
    slipway, bamboo poles and oars stored inside, a team banner, jars and a
    bronze cauldron of pitch beside the shared quay, hull and jetty."""
    m = mats()

    def shed(m, seed):
        x, y, w, d = -0.8, 0.55, 1.2, 1.25
        z0, z1 = 0.16, 0.9
        sides = ("-x", "-y", "+x", "+y")
        earth_block(m, x, y, w + 0.12, d + 0.12, 0.0, z0, seed=seed, sides=sides)
        # Earth back wall (-X), posts all round, open toward the slipway.
        earth_block(m, x - w / 2 + 0.07, y, 0.14, d, z0, z1, seed=seed + 3, sides=("-x", "+x"))
        bar_window(m, Wall("-x", x - w / 2), y - 0.3, 0.6, w=0.22, h=0.14)
        door(m, Wall("-x", x - w / 2), y + 0.25, z0, w=0.28, h=0.5)
        for px in (x - w / 2 + 0.04, x - w / 6, x + w / 6, x + w / 2 - 0.04):
            for py in (y - d / 2 + 0.04, y + d / 2 - 0.04):
                box((0.07, 0.07, z1 - z0), (px, py, (z0 + z1) / 2), m["post"])
        for py in (y - d / 2 + 0.04, y + d / 2 - 0.04):
            box((w + 0.06, 0.08, 0.08), (x, py, z1), m["post"])
        box((0.08, d, 0.08), (x + w / 2 - 0.04, y, z1), m["post"])
        # Wattle screens between the posts on the long sides, low.
        for py in (y - d / 2 + 0.04, y + d / 2 - 0.04):
            box((w - 0.1, 0.04, 0.3), (x, py, z0 + 0.15), m["wattle"])
        roof_root = mdl._root(x, y, z1 + 0.04, math.pi / 2)
        roof(m, "gable", d, w, 0.62, (0, 0, 0), mat=m["thatch"], style="thatch", overhang=0.2, end_mat=m["wattle"], parent=roof_root, seed=seed)
        mdl._wall_banner(m, Wall("+x", x + w / 2), y, z1 - 0.05, w=0.2, h=0.42, out=0.04)
        # Stored inside: bamboo poles and oars.
        for k in range(5):
            cylinder(0.018, 1.0, (x - 0.05, y - 0.3 + k * 0.045, z0 + 0.02 + 0.02 * (k % 2)), m["bamboo"], verts=6, rot=(0, math.radians(90), 0))
        for k in range(3):
            cylinder(0.014, 0.9, (x + 0.05, y + 0.35 + k * 0.05, z0 + 0.03), m["plank"], verts=6, rot=(0, math.radians(90), 0))
        # Beside it: jars, a cauldron of pitch over a fire, a banner.
        for k, (jx, jy) in enumerate(((x + 0.82, y + 0.6), (x + 0.95, y + 0.48), (x - 0.4, y - d / 2 - 0.2))):
            jar(m, jx, jy, h=0.22 - 0.03 * (k % 2), mat="clay" if k else "grey_clay")
        ding(m, x + 0.35, y - d / 2 - 0.22, s=0.7)
        banner(m, x + w / 2 + 0.14, y - d / 2 - 0.12, 1.45)
        banner(m, x - w / 2 - 0.12, y + d / 2 + 0.1, 1.45, toward=-1)

    mdl._dockyard_common(m, "asian", shed)
