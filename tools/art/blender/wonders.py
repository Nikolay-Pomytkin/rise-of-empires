"""The wonders: seven huge, one-of-a-kind buildings on a 6 x 6 tile
footprint (a town center is 4 x 4).

Each has one look for every culture, since any empire may raise any wonder.
Like the other buildings, each is built at the origin standing on Z = 0, with
its fronts toward -X and -Y (the faces the camera sees), and carries team
colour (banners, flags, trim) so the game can tint it for its owner.
"""

import math
import random

import flora
import models
from kit import MeshBuilder, Wall, box, cylinder, lumpy, masonry, paint, ring, sphere, tiled_gable, tiled_hip, tiled_pagoda, tint
from models import (
    _amphora,
    _arch,
    _brazier,
    _columns,
    _cypress,
    _door,
    _flag,
    _fountain,
    _glow,
    _med_walls,
    _nobori,
    _olive_tree,
    _path,
    _pine,
    _potted_shrub,
    _root,
    _standard,
    _wall_banner,
    _window,
    dirt_patch,
)

HALF = 3.0  # half the footprint, in tiles


def _mats():
    """The buildings' palette plus the wonders' own stones and metals."""
    m = models.BM()
    m.update(
        {
            "bronze": paint("bronze", (0.78, 0.52, 0.28), (0.5, 0.3, 0.14), scale=5, roughness=0.35, metallic=0.75),
            "limestone": paint("limestone", (0.93, 0.87, 0.7), (0.76, 0.68, 0.5), scale=6),
            "mudbrick": paint("mudbrick", (0.78, 0.6, 0.42), (0.6, 0.44, 0.29), scale=8),
            "terracotta": paint("terracotta", (0.66, 0.44, 0.32), (0.46, 0.29, 0.2), scale=10),
            "lead": paint("lead", (0.56, 0.59, 0.63), (0.4, 0.42, 0.46), scale=5, roughness=0.5, metallic=0.3),
            "ochre": paint("ochre", (0.9, 0.74, 0.58), (0.74, 0.56, 0.42), scale=5),
            "earth": paint("earth", (0.55, 0.42, 0.3), (0.4, 0.3, 0.2), scale=7),
            "sand": paint("sand", (0.86, 0.76, 0.55), (0.7, 0.6, 0.4), scale=6),
        }
    )
    return m


def _steps(m, x, y, w, rise, run, count, mat="cut_stone", axis="y", z0=0.0):
    """A flight of `count` steps climbing toward +axis from (x, y)."""
    for k in range(count):
        if axis == "y":
            box((w, run * (count - k), rise), (x, y + run * (count - k) / 2 + run * k, z0 + rise * (k + 0.5)), m[mat])
        else:
            box((run * (count - k), w, rise), (x + run * (count - k) / 2 + run * k, y, z0 + rise * (k + 0.5)), m[mat])


def _hedge_rim(m, x0, x1, y0, y1, z, rng, r=0.13):
    """Greenery spilling over the front and left edges of a terrace, with
    trailing vines and flowers."""
    flowers = (m["red_flower"], m["yellow_flower"])
    greens = (m["hedge"], m["leaf"], m["hedge"])
    for (ax, ay), (bx, by) in (((x0, y0), (x1, y0)), ((x0, y0), (x0, y1))):
        n = max(2, int(math.hypot(bx - ax, by - ay) / (r * 1.5)))
        for k in range(n + 1):
            t = k / n
            px, py = ax + (bx - ax) * t, ay + (by - ay) * t
            s = sphere(r * rng.uniform(0.8, 1.2), (px, py, z + r * 0.4), rng.choice(greens), scale=(1, 1, 0.75), subdiv=2)
            lumpy(s, strength=0.03, size=0.06, seed=rng.randrange(1000))
            if rng.random() < 0.45:  # a vine hanging down the face
                length = rng.uniform(0.25, 0.6)
                out = (0.0, -0.03) if ay == by else (-0.03, 0.0)
                box((0.06, 0.06, length), (px + out[0], py + out[1], z - length / 2), m["pine"])
            if rng.random() < 0.35:
                sphere(0.04, (px, py, z + r * 0.95), rng.choice(flowers), subdiv=1)


def _arcade_holes(u0, u1, z0, height, bays):
    """Where an arcade's openings cut a wall's courses (see `masonry`)."""
    span = (u1 - u0) / bays
    w = span * 0.55
    return tuple((u0 + span * (k + 0.5) - w / 2 - 0.05, u0 + span * (k + 0.5) + w / 2 + 0.05, z0, z0 + height + 0.05) for k in range(bays))


def _arcade(m, wall, u0, u1, z0, height, bays, mat="window"):
    """A row of dark arched openings along a wall."""
    span = (u1 - u0) / bays
    w = span * 0.55
    for k in range(bays):
        u = u0 + span * (k + 0.5)
        wall.box(u, z0 + (height - w / 2) / 2, w, height - w / 2, 0.02, m[mat], out=-0.01, bevel=False)
        _arch(wall, u, z0 + height - w / 2, 0.003, w / 2, 0.02, m[mat], out=-0.01)
        _arch(wall, u, z0 + height - w / 2, w / 2, w / 2 + 0.05, 0.04, m["cut_stone"])


def hanging_gardens():
    """Three terraces of brick, each overflowing with palms, cypresses,
    hedges and flowers, with a waterfall down the front, a grand stair, and
    a pavilion on top flying the owner's flag."""
    m = _mats()
    rng = random.Random(71)
    dirt_patch(HALF, HALF, seed=71)
    box((5.6, 5.6, 0.24), (0, 0, 0.12), tint(m["stone"], 0.72))
    for side in ("-x", "-y"):
        masonry(Wall(side, -2.8), -2.8, 2.8, 0.0, 0.24, m["stone"], block=(0.34, 0.12), seed=71)

    tiers = ((4.8, 0.24, 1.0), (3.6, 1.24, 0.9), (2.4, 2.14, 0.8))
    for k, (size, z0, height) in enumerate(tiers):
        h = size / 2
        cx = cy = 0.15 * k  # each tier steps back a little toward the rear
        box((size, size, height), (cx, cy, z0 + height / 2), m["mudbrick"])
        front, left = Wall("-y", cy - h), Wall("-x", cx - h)
        for wall, (a, b) in ((front, (cx - h, cx + h)), (left, (cy - h, cy + h))):
            bays = max(3, int(size / 0.55))
            holes = _arcade_holes(a + 0.25, b - 0.25, z0 + 0.12, height * 0.62, bays)
            masonry(wall, a, b, z0, z0 + height - 0.08, m["mudbrick"], block=(0.26, 0.1), seed=71 + k, shade=0.08, holes=holes)
            wall.box((a + b) / 2, z0 + height - 0.04, b - a + 0.06, 0.08, 0.05, m["cut_stone"])
            _arcade(m, wall, a + 0.25, b - 0.25, z0 + 0.12, height * 0.62, bays)
        # A lawn on top, beds of shrubs, and greenery round its edge.
        box((size - 0.08, size - 0.08, 0.04), (cx, cy, z0 + height + 0.02), m["grass"])
        _hedge_rim(m, cx - h + 0.08, cx + h - 0.1, cy - h + 0.08, cy + h - 0.1, z0 + height + 0.04, rng)
        greens = (m["hedge"], m["leaf"], m["pine"])
        for _ in range(int(size * 4)):
            # Along the strip the next terrace leaves open, front and left.
            along = rng.uniform(-h + 0.2, h - 0.2)
            into = rng.uniform(0.25, 0.6)
            px, py = (cx + along, cy - h + into) if rng.random() < 0.5 else (cx - h + into, cy + along)
            bush = sphere(rng.uniform(0.08, 0.15), (px, py, z0 + height + 0.08), rng.choice(greens), scale=(1, 1, 0.8), subdiv=2)
            lumpy(bush, strength=0.03, size=0.05, seed=rng.randrange(1000))
        # Team banners hung from each terrace's front and side.
        for wall, u in ((front, cx - h * 0.55), (front, cx + h * 0.55), (left, cy + h * 0.5)):
            _wall_banner(m, wall, u, z0 + height - 0.12, w=0.22, h=0.5)

    # Trees on the terraces: palms and cypresses on the first, olives on
    # the second, shrubs round the pavilion on the third.
    first, second, third = (z0 + height + 0.04 for _, z0, height in tiers)
    _lifted(first, lambda: flora.palm(rng, base=(-2.05, 1.6), height=1.35, lean=(0.1, -0.05), name="palm_g1"))
    _lifted(first, lambda: flora.palm(rng, base=(1.65, -2.05), height=1.25, lean=(-0.08, 0.1), name="palm_g2"))
    for k, (x, y) in enumerate(((-2.1, -0.4), (-2.1, 0.6), (0.4, -2.1), (-0.8, -2.1), (2.15, 2.1))):
        _lifted(first, lambda x=x, y=y, k=k: _cypress(m, x, y, h=0.75, seed=70 + k))
    for k, (x, y) in enumerate(((-1.35, 1.2), (1.2, -1.35), (-1.3, -0.2))):
        _lifted(second, lambda x=x, y=y, k=k: _olive_tree(m, x, y, s=0.9, seed=80 + k))
    for k, (x, y) in enumerate(((-0.65, -0.6), (0.5, -0.7), (-0.7, 0.55))):
        _lifted(third, lambda x=x, y=y, k=k: _potted_shrub(m, x, y, r=0.12, tall=k == 1, seed=90 + k))

    # The waterfall: down the middle of each tier's front into a pool.
    for k, (size, z0, height) in enumerate(tiers):
        c = 0.15 * k
        box((0.34, 0.03, height), (c, c - size / 2 - 0.02, z0 + height / 2), m["water"], bevel=False)
        box((0.34, 0.25, 0.03), (c, c - size / 2 + 0.1, z0 + height + 0.045), m["water"], bevel=False)
    box((0.9, 0.4, 0.12), (0, -2.62, 0.3), m["cut_stone"])
    box((0.8, 0.32, 0.02), (0, -2.62, 0.36), m["water"], bevel=False)

    # A grand stair up the left face to the first terrace.
    _steps(m, -2.6, -1.7, 0.4, 0.125, 0.14, 8, z0=0.24)

    # The pavilion on top: columns under a hipped roof with team trim.
    top = 0.3
    z = tiers[-1][1] + tiers[-1][2] + 0.04
    _columns(m, [top - 0.5, top + 0.5], top - 0.5, 0.7, z0=z, radius=0.05)
    _columns(m, [top - 0.5, top + 0.5], top + 0.5, 0.7, z0=z, radius=0.05)
    box((1.2, 1.2, 0.08), (top, top, z + 0.76), m["marble"])
    tiled_hip(1.2, 1.2, 0.4, (top, top, z + 0.8), m["roof_tile"], style="barrel", overhang=0.12, ridge=0.1, trim=m["team"], seed=72)
    _lifted(z, lambda: _fountain(m, top, top, r=0.22))
    _flag(m, top, top, z + 1.18, pole=0.5)


def _lifted(dz, build):
    """Run `build` (a prop that stands on the ground) and raise what it
    made by `dz`, onto a terrace."""
    import bpy

    before = set(bpy.context.scene.objects)
    build()
    for obj in bpy.context.scene.objects:
        if obj not in before and obj.parent is None:
            obj.location.z += dz


def great_library():
    """A marble hall ringed by columns on a stepped platform, under a tiled
    gable roof with a pediment, with statues, braziers and scroll stands."""
    m = _mats()
    dirt_patch(HALF, HALF, seed=73)
    # The stepped platform (crepidoma).
    for k, (w, d) in enumerate(((5.6, 4.8), (5.3, 4.5), (5.0, 4.2))):
        box((w, d, 0.15), (0, 0.3, 0.075 + 0.15 * k), m["marble"] if k else tint(m["stone"], 0.8))
        for side, plane, a, b in (("-y", 0.3 - d / 2, -w / 2, w / 2), ("-x", -w / 2, 0.3 - d / 2, 0.3 + d / 2)):
            masonry(Wall(side, plane), a, b, 0.15 * k, 0.15 * (k + 1), m["marble"], block=(0.4, 0.15), proud=0.006, seed=73 + k, shade=0.04)
    z0 = 0.45
    # The hall itself.
    door = (-0.35, 0.35, z0, z0 + 1.15)
    front, left = _med_walls(m, 0.1, 0.4, 3.4, 2.8, z0, z0 + 1.7, seed=73, holes_front=(door,))
    _door(m, front, 0.0, w=0.6, h=1.0, z0=z0, frame="stone", planks=6, arch=False, step=None)
    for u in (-1.1, -0.55, 0.55, 1.1):
        _wall_banner(m, front, u + 0.1, z0 + 1.55, w=0.24, h=0.7)
    for u in (-0.4, 0.4, 1.2):
        _window(m, left, u + 0.4, z0 + 1.0, w=0.2, h=0.4, frame="stone", lit=u > 0, arch=True, shutters=False)
    # The peristyle: columns all round, carrying the entablature.
    height = 1.75
    xs = [-2.25 + 0.5 * k for k in range(10)]
    ys = [-1.6 + 0.475 * k for k in range(9)]
    for y in (ys[0], ys[-1]):
        _columns(m, xs, y, height, z0=z0, radius=0.09)
    for y in ys[1:-1]:
        _columns(m, [-2.25, 2.25], y, height, z0=z0, radius=0.09)
    zt = z0 + height + 0.03
    box((4.9, 4.2, 0.16), (0, 0.3, zt + 0.08), m["marble"])
    Wall("-y", -1.8).box(0.0, zt + 0.08, 4.9, 0.06, 0.02, m["team"], bevel=False)  # frieze band
    Wall("-x", -2.45).box(0.3, zt + 0.08, 4.2, 0.06, 0.02, m["team"], bevel=False)
    box((5.0, 4.3, 0.06), (0, 0.3, zt + 0.19), m["marble"])
    # The roof, its gable (pediment) toward -X, the side the camera sees.
    tiled_gable(4.9, 4.2, 0.75, (0, 0.3, zt + 0.22), m["roof_tile"], style="tile", overhang=0.1, end_mat=m["marble"], trim=m["marble"], seed=74)
    # Acroteria and a gilded disc on the pediment.
    for y in (0.3 - 2.15, 0.3 + 2.15):
        sphere(0.07, (-2.5, y, zt + 0.32), m["gold"], subdiv=1)
    sphere(0.09, (-2.5, 0.3, zt + 1.0), m["gold"], subdiv=1)
    cylinder(0.22, 0.03, (-2.56, 0.3, zt + 0.5), m["team"], verts=20, rot=(0, math.radians(90), 0))

    # Before the steps: a wide stair, two gilded statues, braziers, scroll
    # stands and cypresses.
    _steps(m, 0, -2.58, 1.6, 0.15, 0.16, 3)
    for x in (-1.3, 1.3):
        box((0.36, 0.36, 0.5), (x, -2.5, 0.25), m["marble"])
        _statue(m, x, -2.5, 0.5, scale=0.3, mat="gold")
    for x in (-0.95, 0.95):
        _brazier(m, x, -2.75, h=0.35)
    for k, (x, y) in enumerate(((-2.75, -2.6), (2.7, -2.7))):
        _cypress(m, x, y, h=1.0, seed=73 + k)
    for x, y in ((-2.72, -1.4), (-2.72, -1.2)):
        _amphora(m, x, y, z=0.15, h=0.24)
    _flag(m, 0.1, 0.3, zt + 0.95, pole=0.6)


def _statue(m, x, y, z, scale=1.0, mat="bronze", turn=-45.0, torch=False):
    """A standing figure in a short tunic with a cloak over the left arm, a
    crown of rays, the right arm raised (with a torch, if asked), facing
    the camera."""
    root = _root(x, y, z, math.radians(turn))
    root.scale = (scale,) * 3
    s = m[mat]
    body = MeshBuilder("statue")
    for side in (-1, 1):
        hip, knee, ankle = (side * 0.16, 0.0, 1.72), (side * 0.19, -0.04, 0.95), (side * 0.2, 0.0, 0.14)
        body.tube([hip, knee], 0.15, s, sides=12, radius_end=0.11)
        body.tube([knee, ankle], 0.11, s, sides=12, radius_end=0.07)
        body.box((side * 0.2, -0.06, 0.06), (0.15, 0.32, 0.12), s)
    # The torso, from the waist up to the shoulders, as rings of an ellipse.
    def ellipse(z, rx, ry, dy=0.0):
        return [(rx * math.cos(a), dy + ry * math.sin(a), z) for a in (math.tau * k / 18 for k in range(18))]

    body.loft([ellipse(1.95, 0.27, 0.19), ellipse(2.3, 0.3, 0.21), ellipse(2.62, 0.37, 0.23, -0.01), ellipse(2.88, 0.42, 0.2), ellipse(3.0, 0.24, 0.14)], s, smooth=True)
    # The right arm raised, the left bent forward under the cloak.
    body.tube([(0.42, 0, 2.86), (0.56, -0.04, 3.45), (0.62, -0.08, 4.05)], 0.11, s, sides=10, radius_end=0.085)
    body.tube([(-0.42, 0, 2.86), (-0.5, -0.02, 2.3), (-0.44, -0.34, 2.06)], 0.11, s, sides=10, radius_end=0.085)
    body.tube([(0, 0, 2.95), (0, -0.01, 3.16)], 0.095, s, sides=10)
    body.finish(parent=root)
    for side in (-1, 1):
        sphere(0.15, (side * 0.41, 0, 2.85), s, subdiv=2, parent=root)  # shoulders
        sphere(0.15, (side * 0.15, -0.17, 2.62), s, scale=(1.0, 0.55, 0.75), subdiv=2, parent=root)  # chest
        sphere(0.12, (side * 0.19, -0.05, 0.95), s, subdiv=2, parent=root)  # knees
    sphere(0.29, (0, 0, 1.86), s, scale=(1.1, 0.8, 0.6), subdiv=2, parent=root)  # hips
    # The tunic's skirt, flaring to its hem, and a belt.
    cylinder(0.4, 0.5, (0, 0, 1.68), s, verts=20, radius_top=0.29, parent=root)
    ring(0.285, 0.03, (0, 0, 1.96), s, segments=20, parent=root)
    # Head, hair and the crown of rays.
    sphere(0.17, (0, -0.01, 3.34), s, scale=(0.86, 0.95, 1.12), subdiv=3, parent=root)
    sphere(0.175, (0, 0.03, 3.38), s, scale=(0.9, 0.95, 1.0), subdiv=2, parent=root)
    box((0.04, 0.05, 0.08), (0, -0.17, 3.32), s, parent=root)  # nose
    for k in range(9):
        a = math.pi * (0.1 + 0.8 * k / 8)
        dx, dz = math.cos(a), math.sin(a)
        cylinder(0.024, 0.24, (0.19 * dx, 0.02, 3.44 + 0.18 * dz), s, verts=6, radius_top=0.004, rot=(0, math.atan2(dx, dz), 0), parent=root)
    # The cloak: over the left shoulder, down the back, over the forearm.
    drape = MeshBuilder("cloak")
    drape.loft(
        [
            [(-0.5, 0.06, 2.95), (-0.25, 0.22, 2.95), (0.2, 0.22, 2.92), (0.3, 0.12, 2.92)],
            [(-0.58, 0.04, 2.3), (-0.3, 0.3, 2.2), (0.15, 0.3, 2.1), (0.3, 0.22, 2.1)],
            [(-0.62, -0.1, 1.5), (-0.4, 0.3, 1.25), (0.05, 0.36, 1.3), (0.22, 0.3, 1.4)],
        ],
        s,
        smooth=True,
        cap=False,
    )
    drape.loft(
        [
            [(-0.36, -0.42, 2.06), (-0.52, -0.3, 2.06), (-0.6, -0.1, 2.06)],
            [(-0.38, -0.46, 1.4), (-0.56, -0.32, 1.35), (-0.64, -0.1, 1.45)],
        ],
        s,
        smooth=True,
        cap=False,
    )
    obj = drape.finish(parent=root)
    if obj is not None:
        mod = obj.modifiers.new("thick", "SOLIDIFY")
        mod.thickness = 0.05
    sphere(0.075, (0.62, -0.08, 4.1), s, subdiv=1, parent=root)
    if torch:
        cylinder(0.05, 0.4, (0.62, -0.08, 4.3), s, verts=8, radius_top=0.07, parent=root)
        cylinder(0.14, 0.1, (0.62, -0.08, 4.52), s, verts=12, radius_top=0.19, parent=root)
        fire, hot = _glow()
        sphere(0.16, (0.62, -0.08, 4.66), fire, scale=(1, 1, 1.4), subdiv=2, parent=root)
        sphere(0.09, (0.62, -0.08, 4.66), hot, scale=(1, 1, 1.5), subdiv=1, parent=root)
    return root


def colossus():
    """A giant bronze figure with a crown of rays, holding a torch high,
    on a stepped marble pedestal over a harbour quay."""
    m = _mats()
    dirt_patch(HALF, HALF, seed=75)
    # The quay and a strip of harbour water behind it.
    box((5.6, 5.6, 0.2), (0, 0, 0.1), tint(m["stone"], 0.78))
    for side in ("-x", "-y"):
        masonry(Wall(side, -2.8), -2.8, 2.8, 0.0, 0.2, m["stone"], block=(0.36, 0.1), seed=75)
    box((5.4, 1.1, 0.02), (0, 2.15, 0.21), m["water"], bevel=False)
    for x in (-2.7, 2.7):
        box((0.12, 1.2, 0.3), (x, 2.15, 0.25), m["cut_stone"])
    # The pedestal: three marble steps and a tall block with team banners.
    for k, (w, h, z) in enumerate(((3.4, 0.3, 0.2), (2.8, 0.3, 0.5))):
        box((w, w, h), (0, 0, z + h / 2), m["marble"])
        for side in ("-x", "-y"):
            masonry(Wall(side, -w / 2), -w / 2, w / 2, z, z + h, m["marble"], block=(0.4, 0.15), proud=0.006, seed=75 + k, shade=0.04)
    box((2.0, 2.0, 1.0), (0, 0, 1.3), m["marble"])
    for side in ("-x", "-y"):
        wall = Wall(side, -1.0)
        masonry(wall, -1.0, 1.0, 0.8, 1.7, m["marble"], block=(0.4, 0.18), proud=0.006, seed=77, shade=0.04)
        wall.box(0.0, 1.76, 2.1, 0.12, 0.06, m["cut_stone"])
        for u in (-0.5, 0.5):
            _wall_banner(m, wall, u, 1.62, w=0.3, h=0.7)
    box((2.1, 2.1, 0.12), (0, 0, 1.76), m["cut_stone"])
    _statue(m, 0.0, 0.0, 1.82, scale=1.1, mat="bronze", torch=True)
    # The quay: braziers, mooring posts, amphorae and a crane.
    for x, y in ((-1.9, -1.9), (1.9, -1.9), (-1.9, 1.3)):
        _brazier(m, x, y, h=0.5)
    for x in (-2.0, -1.0, 1.0, 2.0):
        cylinder(0.06, 0.25, (x, 1.55, 0.32), m["dark_stone"], verts=10)
    for k, (x, y) in enumerate(((2.3, -0.4), (2.45, -0.25), (2.35, -0.1), (2.5, 0.05))):
        _amphora(m, x, y, z=0.2, h=0.28 - 0.04 * (k % 2))
    _flag(m, -2.4, 1.3, 0.2, pole=1.1)
    _flag(m, 2.4, 1.3, 0.2, pole=1.1)


def great_pyramid():
    """A pyramid of stepped limestone courses under a gilded capstone, with
    a temple at its foot, a causeway, obelisks and palms."""
    m = _mats()
    rng = random.Random(77)
    dirt_patch(HALF, HALF, seed=77, mat=m["sand"])
    base, height, courses = 4.9, 3.5, 24
    mb = MeshBuilder("pyramid")
    shades = [tint(m["limestone"], f) for f in (0.92, 0.97, 1.0)]
    for k in range(courses):
        w = base * (1 - k / courses)
        mb.box((0.2, 0.2, height / courses * (k + 0.5)), (w, w, height / courses), rng.choice(shades))
    mb.finish()
    cap = MeshBuilder("capstone")
    w = base / courses
    z = height * (1 - 1 / courses) + height / courses
    cap.loft([[(0.2 + w / 2 * sx, 0.2 + w / 2 * sy, z) for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))], [(0.2, 0.2, z + 0.3)] * 4], m["gold"])
    cap.finish()
    # The valley temple at the foot, and the causeway up to it.
    box((1.6, 0.6, 0.55), (0.2, -2.6, 0.275), m["limestone"])
    front = Wall("-y", -2.9)
    masonry(front, -0.6, 1.0, 0.0, 0.55, m["limestone"], block=(0.3, 0.14), seed=77, shade=0.05, holes=((0.03, 0.37, 0.0, 0.46),))
    front.box(0.2, 0.22, 0.3, 0.44, 0.02, m["window"], out=-0.005, bevel=False)
    front.box(0.2, 0.47, 0.42, 0.06, 0.04, m["cut_stone"])
    box((1.7, 0.7, 0.06), (0.2, -2.6, 0.58), m["cut_stone"])
    for x in (-0.35, 0.75):
        _wall_banner(m, front, x, 0.52, w=0.2, h=0.42)
    # Obelisks with gilded tips.
    for x, y in ((-2.55, -2.55), (2.6, -2.55), (-2.55, 1.9)):
        box((0.3, 0.3, 0.12), (x, y, 0.06), m["cut_stone"])
        ob = MeshBuilder("obelisk")
        ob.loft([[(x + 0.1 * sx, y + 0.1 * sy, 0.12) for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))], [(x + 0.065 * sx, y + 0.065 * sy, 1.5) for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))]], m["limestone"])
        ob.finish()
        tip = MeshBuilder("pyramidion")
        tip.loft([[(x + 0.065 * sx, y + 0.065 * sy, 1.5) for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))], [(x, y, 1.62)] * 4], m["gold"])
        tip.finish()
    _standard(m, -0.75, -2.95, height=1.2)
    _standard(m, 1.15, -2.95, height=1.2)
    flora.palm(rng, base=(2.55, -1.2), height=1.6, lean=(0.1, -0.1), name="palm_p1")
    flora.palm(rng, base=(-2.6, -0.6), height=1.4, lean=(-0.1, 0.05), name="palm_p2")


def _warrior(m, x, y, rng, scale=0.32):
    """A terracotta soldier standing to attention, each a little different."""
    root = _root(x, y, 0.0, math.radians(-90 + rng.uniform(-6, 6)))
    root.scale = (scale,) * 3
    clay = m["terracotta"]
    mb = MeshBuilder("warrior")
    for side in (-1, 1):
        mb.tube([(side * 0.12, 0, 0.05), (side * 0.12, 0, 0.55)], 0.075, clay, sides=8)
        mb.box((side * 0.12, -0.04, 0.03), (0.12, 0.2, 0.06), clay)
    mb.tube([(0, 0, 0.5), (0, 0, 1.05)], 0.2, clay, sides=10, radius_end=0.23)
    mb.box((0, 0, 0.85), (0.44, 0.3, 0.32), tint(clay, 0.85))  # armour
    for side in (-1, 1):
        mb.tube([(side * 0.26, 0, 1.0), (side * 0.29, -0.04, 0.72), (side * 0.24, -0.16, 0.6)], 0.06, clay, sides=8)
    mb.finish(parent=root)
    sphere(0.12, (0, 0, 1.2), clay, scale=(0.9, 1, 1.1), subdiv=2, parent=root)
    sphere(0.06, (0.05, 0.03, 1.33), tint(clay, 0.8), subdiv=1, parent=root)  # top knot


def terracotta_army():
    """Rows of clay soldiers in rammed-earth trenches, guarded by a gate
    hall under a curved roof, with banners and stone lanterns."""
    m = _mats()
    rng = random.Random(79)
    dirt_patch(HALF, HALF, seed=79, mat=m["earth"])
    # The pit: an earth bank round it, partitions between the trenches.
    x0, x1, y0, y1 = -2.7, 2.7, -2.7, 1.3
    bank = tint(m["earth"], 0.85)
    for (cx, cy, w, d) in (((x0 + x1) / 2, y0, x1 - x0 + 0.3, 0.3), ((x0 + x1) / 2, y1, x1 - x0 + 0.3, 0.3), (x0, (y0 + y1) / 2, 0.3, y1 - y0), (x1, (y0 + y1) / 2, 0.3, y1 - y0)):
        box((w, d, 0.32), (cx, cy, 0.16), bank)
    for side, plane, a, b in (("-y", y0 - 0.15, x0 - 0.15, x1 + 0.15), ("-x", x0 - 0.15, y0, y1)):
        masonry(Wall(side, plane), a, b, 0.0, 0.32, m["earth"], block=(0.3, 0.08), proud=0.006, seed=79, shade=0.08)
    rows = 5
    pitch = (y1 - y0) / rows
    for k in range(1, rows):
        box((x1 - x0 - 0.5, 0.16, 0.24), ((x0 + x1) / 2 + 0.1, y0 + pitch * k, 0.12), bank)
        # Roof beams across the partitions, a few left in place.
        for x in (-1.6, 0.4, 1.9):
            box((0.08, pitch, 0.05), (x, y0 + pitch * (k - 0.5), 0.26), m["timber"])
    for r in range(rows):
        y = y0 + pitch * (r + 0.5)
        for c in range(11):
            x = x0 + 0.42 + c * 0.43
            if rng.random() < 0.06:
                continue
            _warrior(m, x + rng.uniform(-0.03, 0.03), y + rng.uniform(-0.04, 0.04), rng)

    # The gate hall behind, on a stone platform under a curved roof.
    box((4.0, 1.3, 0.3), (0.4, 2.3, 0.15), m["stone"])
    masonry(Wall("-y", 1.65), -1.6, 2.4, 0.0, 0.3, m["stone"], block=(0.3, 0.15), seed=80)
    box((3.4, 0.9, 1.0), (0.4, 2.35, 0.8), m["plaster"])
    front = Wall("-y", 1.9)
    for u in (-1.15, -0.35, 0.45, 1.25, 2.05):
        front.box(u, 0.8, 0.09, 1.0, 0.06, m["lacquer"])
    front.box(0.45, 0.68, 0.5, 0.75, 0.02, m["door"], out=-0.005, bevel=False)
    for u in (-0.75, 1.65):
        _wall_banner(m, front, u, 1.2, w=0.26, h=0.6)
    tiled_pagoda(3.6, 1.1, 0.7, (0.4, 2.35, 1.3), m["tile_dark"], overhang=0.3, trim=m["team"], seed=81)
    _flag(m, 0.4, 2.35, 1.95, pole=0.5)
    for x in (-2.6, 2.6):
        _nobori(m, x, 1.75, height=1.3)
    _pine(m, 2.6, 2.6, s=1.2, seed=82)
    _pine(m, -2.6, 2.55, s=1.0, seed=83)


def _crenels(m, a, b, z, axis, plane, mat, every=0.28, size=(0.16, 0.12, 0.18)):
    """Merlons along a parapet from a to b at height z."""
    n = max(2, int(abs(b - a) / every))
    for k in range(n + 1):
        u = a + (b - a) * k / n
        loc = (u, plane, z + size[2] / 2) if axis == "x" else (plane, u, z + size[2] / 2)
        dims = size if axis == "x" else (size[1], size[0], size[2])
        box(dims, loc, mat)


def _tower(m, x, y, w, h, seed=0, roof=False):
    """A square watchtower with a crenellated top and arrow slits."""
    box((w, w, h), (x, y, h / 2), m["stone"])
    for side, plane, c in (("-y", y - w / 2, x), ("-x", x - w / 2, y)):
        wall = Wall(side, plane)
        masonry(wall, c - w / 2, c + w / 2, 0.0, h, m["stone"], block=(0.24, 0.1), seed=seed)
        for z in (h * 0.45, h * 0.75):
            wall.box(c, z, 0.05, 0.16, 0.02, m["window"], out=-0.005, bevel=False)
    box((w + 0.08, w + 0.08, 0.06), (x, y, h + 0.03), m["cut_stone"])
    for plane in (y - w / 2, y + w / 2):
        _crenels(m, x - w / 2, x + w / 2, h + 0.06, "x", plane, m["stone"])
    for plane in (x - w / 2, x + w / 2):
        _crenels(m, y - w / 2, y + w / 2, h + 0.06, "y", plane, m["stone"])
    if roof:
        box((w * 0.62, w * 0.62, 0.45), (x, y, h + 0.29), m["plaster"])
        for side, plane, c in (("-y", y - w * 0.31, x), ("-x", x - w * 0.31, y)):
            Wall(side, plane).box(c, h + 0.3, 0.16, 0.24, 0.02, m["window"], out=-0.005, bevel=False)
        tiled_pagoda(w * 0.62, w * 0.62, 0.4, (x, y, h + 0.52), m["tile_dark"], overhang=0.2, trim=m["team"], seed=seed)


def great_wall():
    """A stretch of great wall across the land, turning a corner, with
    watchtowers and a gatehouse under a two-tiered roof."""
    m = _mats()
    dirt_patch(HALF, HALF, seed=85)
    wall_h, thick = 1.0, 0.6
    y = -0.6
    # The long run, left to right, and the arm running back on the left.
    for (cx, cy, w, d) in ((0.1, y, 5.6, thick), (-2.4, 1.15, thick, 3.5)):
        box((w, d, wall_h), (cx, cy, wall_h / 2), m["stone"])
        box((w + 0.04, d + 0.04, 0.05), (cx, cy, wall_h + 0.025), m["cut_stone"])
    front = Wall("-y", y - thick / 2)
    masonry(front, -2.7, 2.9, 0.0, wall_h, m["stone"], block=(0.3, 0.12), seed=85, holes=((-0.38, 0.38, 0.0, 0.75),))
    left = Wall("-x", -2.7)
    masonry(left, y - thick / 2, 2.9, 0.0, wall_h, m["stone"], block=(0.3, 0.12), seed=86)
    for plane in (y - thick / 2, y + thick / 2):
        _crenels(m, -2.7, 2.9, wall_h + 0.05, "x", plane, m["stone"])
    for plane in (-2.7, -2.1):
        _crenels(m, y + thick / 2, 2.9, wall_h + 0.05, "y", plane, m["stone"])
    # Watchtowers at the ends and the corner.
    _tower(m, 2.45, y, 0.95, 1.55, seed=87)
    _tower(m, -2.4, y, 1.0, 1.6, seed=88, roof=True)
    _tower(m, -2.4, 2.45, 0.95, 1.5, seed=89)
    # The gatehouse over an arched passage.
    gw, gd, gh = 1.5, 1.0, 1.5
    box((gw, gd, gh), (0, y, gh / 2), m["stone"])
    gfront = Wall("-y", y - gd / 2)
    masonry(gfront, -gw / 2, gw / 2, 0.0, gh, m["stone"], block=(0.28, 0.12), seed=90, holes=((-0.3, 0.3, 0.0, 0.85),))
    masonry(Wall("-x", -gw / 2), y - gd / 2, y + gd / 2, 0.0, gh, m["stone"], block=(0.28, 0.12), seed=91)
    gfront.box(0.0, 0.42, 0.56, 0.84, 0.02, m["window"], out=-0.005, bevel=False)
    _arch(gfront, 0.0, 0.84, 0.003, 0.28, 0.02, m["window"], out=-0.005)
    _arch(gfront, 0.0, 0.84, 0.28, 0.36, 0.05, m["cut_stone"])
    for u in (-0.52, 0.52):
        _wall_banner(m, gfront, u, 1.3, w=0.22, h=0.6)
    box((gw + 0.08, gd + 0.08, 0.06), (0, y, gh + 0.03), m["cut_stone"])
    # Its hall: lacquered posts under two tiers of curved roof.
    box((1.2, 0.75, 0.55), (0, y, gh + 0.33), m["plaster"])
    hall = Wall("-y", y - 0.375)
    for u in (-0.5, -0.17, 0.17, 0.5):
        hall.box(u, gh + 0.33, 0.06, 0.55, 0.04, m["lacquer"])
    hall.box(0.0, gh + 0.3, 0.22, 0.32, 0.02, m["window"], out=-0.005, bevel=False)
    tiled_pagoda(1.3, 0.85, 0.35, (0, y, gh + 0.6), m["tile_dark"], overhang=0.25, trim=m["team"], seed=92)
    box((0.8, 0.5, 0.25), (0, y, gh + 0.9), m["plaster"])
    tiled_pagoda(0.9, 0.6, 0.38, (0, y, gh + 1.02), m["tile_dark"], overhang=0.2, trim=m["team"], seed=93)
    _flag(m, 2.45, y, 1.61, pole=0.6)
    _flag(m, -2.4, 2.45, 1.56, pole=0.6)
    # A road through the gate, and pines on the far side.
    _path(m, [(0.0, -1.3), (0.05, -2.2), (-0.2, -2.9)], seed=85, r=0.12)
    for k, (x, yy) in enumerate(((1.4, 1.2), (0.3, 2.2), (1.9, 2.4), (-1.0, 1.0))):
        _pine(m, x, yy, s=1.2, seed=94 + k)
    for x in (-1.3, 1.3):
        _nobori(m, x, -1.2, height=1.1)


def hagia_sophia():
    """A great domed church: a broad square hall, a ribbed main dome on a
    ring of windows, half domes, and four slender minarets."""
    m = _mats()
    dirt_patch(HALF, HALF, seed=95)
    box((5.2, 5.2, 0.2), (0, 0, 0.1), tint(m["stone"], 0.78))
    for side in ("-x", "-y"):
        masonry(Wall(side, -2.6), -2.6, 2.6, 0.0, 0.2, m["stone"], block=(0.34, 0.1), seed=95)
    z0 = 0.2
    # The hall, with buttresses and rows of arched windows.
    front, left = _med_walls(m, 0, 0, 3.8, 3.8, z0, z0 + 1.4, mat="ochre", seed=95, courses=False, holes_front=((-0.35, 0.35, z0, z0 + 0.9),))
    for wall in (front, left):
        for u in (-1.9, -0.95, 0.95, 1.9):
            wall.box(u, z0 + 0.7, 0.18, 1.4, 0.12, tint(m["ochre"], 0.92))
        for u in (-1.42, -0.48, 0.48, 1.42):
            if wall is front and abs(u) < 0.5:
                continue
            _window(m, wall, u, z0 + 0.6, w=0.16, h=0.3, frame="stone", arch=True, shutters=False)
            _window(m, wall, u, z0 + 1.12, w=0.12, h=0.2, frame="stone", arch=True, shutters=False, lit=u < 0)
    _door(m, front, 0.0, w=0.5, h=0.8, z0=z0, frame="stone", planks=4, arch=True, step=None)
    for u in (-0.7, 0.7):
        _wall_banner(m, front, u, z0 + 1.3, w=0.24, h=0.6)
    # The upper storey, and the blocks carrying the half domes.
    box((2.8, 2.8, 0.55), (0, 0, z0 + 1.68), m["ochre"])
    for sy in (-1, 1):
        box((1.6, 0.6, 0.55), (0, sy * 1.65, z0 + 1.68), m["ochre"])
    for wall in (Wall("-y", -1.4), Wall("-x", -1.4)):
        for u in (-0.9, 0.9):
            _window(m, wall, u, z0 + 1.7, w=0.14, h=0.24, frame="stone", arch=True, shutters=False)
    top = z0 + 1.95
    # Half domes front and back, and corner domes.
    for sy in (-1, 1):
        sphere(0.62, (0, sy * 1.4, top), m["lead"], scale=(1, 1, 0.6), subdiv=3)
    for sx in (-1, 1):
        for sy in (-1, 1):
            cylinder(0.3, 0.18, (sx * 1.1, sy * 1.1, top + 0.09), m["ochre"], verts=16)
            sphere(0.3, (sx * 1.1, sy * 1.1, top + 0.18), m["lead"], scale=(1, 1, 0.7), subdiv=2)
    # The drum: a ring of arched windows between piers.
    cylinder(1.12, 0.36, (0, 0, top + 0.18), m["ochre"], verts=40)
    for k in range(20):
        a = math.tau * k / 20
        x, y = 1.13 * math.cos(a), 1.13 * math.sin(a)
        if x > 0.3 and y > 0.3:
            continue  # out of sight
        box((0.05, 0.12, 0.2), (x, y, top + 0.18), m["window"], rot=(0, 0, a), bevel=False)
        box((0.07, 0.05, 0.36), (1.15 * math.cos(a + math.pi / 20), 1.15 * math.sin(a + math.pi / 20), top + 0.18), tint(m["ochre"], 0.9), rot=(0, 0, a))
    ring(1.13, 0.03, (0, 0, top + 0.37), m["cut_stone"], segments=40)
    # The main dome, ribbed, with a gilded finial.
    sphere(1.12, (0, 0, top + 0.36), m["lead"], scale=(1, 1, 0.62), subdiv=4)
    for k in range(16):
        a = math.tau * k / 16
        pts = [(1.125 * math.cos(t) * math.cos(a), 1.125 * math.cos(t) * math.sin(a), top + 0.36 + 0.7 * math.sin(t)) for t in [i * math.pi / 2 / 8 for i in range(8)]]
        rib = MeshBuilder("rib")
        rib.tube(pts, 0.02, tint(m["lead"], 0.85), sides=6)
        rib.finish()
    cylinder(0.03, 0.3, (0, 0, top + 1.12), m["gold"], verts=8)
    sphere(0.06, (0, 0, top + 1.2), m["gold"], subdiv=1)
    cylinder(0.12, 0.02, (0, 0, top + 1.32), m["gold"], verts=16, rot=(math.radians(90), 0, 0))
    # Minarets at the corners: slim shafts, balconies and pencil tops.
    for sx in (-1, 1):
        for sy in (-1, 1):
            x, y = sx * 2.45, sy * 2.45
            box((0.34, 0.34, 0.5), (x, y, 0.45), m["ochre"])
            cylinder(0.13, 2.8, (x, y, 2.1), m["ochre"], verts=14, radius_top=0.11)
            for z in (1.9, 3.0):
                cylinder(0.2, 0.06, (x, y, z), m["cut_stone"], verts=16)
                ring(0.19, 0.015, (x, y, z + 0.1), m["cut_stone"], segments=16)
            cylinder(0.12, 0.55, (x, y, 3.78), m["lead"], verts=14, radius_top=0.0)
            sphere(0.03, (x, y, 4.08), m["gold"], subdiv=1)
    _flag(m, -1.75, -1.75, z0 + 1.4, pole=0.7)
    # The courtyard: an ablution fountain, cypresses and a path.
    _fountain(m, -1.6, -2.45, r=0.28)
    for k, (x, y) in enumerate(((-2.6, -1.2), (-2.6, 0.9), (1.0, -2.55))):
        _cypress(m, x, y, h=1.0, seed=96 + k)
    _path(m, [(0.0, -2.15), (0.1, -2.95)], seed=95, r=0.11)
