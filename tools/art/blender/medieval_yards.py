"""Medieval Asian street. A drum tower, paired field tents and a stable.

Models face the two visible sides of the map, -X and -Y. The light wells
and stone lanterns are also the registration points for the dusk pass.
"""

import math
import random

import bpy

import models
from kit import MeshBuilder, Wall, box, cylinder, fading_pad, paint, ring, sphere, tiled_pagoda, tint


def workshop():
    """Warm key, cool sky and contact shade in the carved wood and tiles."""
    scene = bpy.context.scene
    # Bake bounce from ochre soil into the canvas and leave the interiors
    # dark. Only the colour pass needs ray tracing. The masks use the same
    # camera and the pipeline's normal shadow catcher.
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 24
    scene.cycles.max_bounces = 3
    scene.cycles.use_denoising = True
    scene.world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.42
    bpy.data.lights["key"].color = (1.0, 0.86, 0.68)
    bpy.data.lights["key"].angle = math.radians(7)
    scene.view_settings.look = "AgX - High Contrast"
    m = models.BM()
    m.update({
        "timber": paint("smoked elm", (0.155, 0.067, 0.032), (0.038, 0.014, 0.009), 13),
        "wood": paint("oiled cedar", (0.37, 0.163, 0.061), (0.115, 0.036, 0.015), 16),
        "lacquer": paint("cinnabar", (0.57, 0.064, 0.026), (0.21, 0.013, 0.009), 12, roughness=0.56),
        "tile": paint("kiln ash", (0.175, 0.184, 0.192), (0.046, 0.05, 0.066), 18),
        "cap": paint("ash glaze", (0.285, 0.283, 0.272), (0.09, 0.104, 0.126), 13),
        "stone": paint("foundation", (0.55, 0.47, 0.36), (0.23, 0.19, 0.16), 9),
        "cut_stone": paint("limestone", (0.79, 0.705, 0.56), (0.42, 0.365, 0.27), 9),
        "bamboo": paint("split cane", (0.76, 0.51, 0.21), (0.34, 0.19, 0.06), 13),
        "gold": paint("brass", (0.98, 0.56, 0.15), (0.56, 0.23, 0.05), 11, metallic=0.4),
        "dark": paint("recess", (0.045, 0.021, 0.015)),
    })
    for name in ("tile", "cap", "wood", "timber", "stone"):
        for node in m[name].node_tree.nodes:
            if node.type == "VALTORGB":
                node.color_ramp.elements[0].position = 0.373
                node.color_ramp.elements[1].position = 0.631
    return m


def _yard(m, seed):
    """Raked earth and scattered chaff. Leave a frayed edge against the grass."""
    earth = paint("ochre earth", (0.54, 0.363, 0.205), (0.17, 0.096, 0.045), scale=5)
    fading_pad(1.46, 1.44, earth, fade=0.32, z=0.001)
    stones = MeshBuilder("grit")
    rng = random.Random(seed)
    for _ in range(185):
        x, y = rng.uniform(-1.34, 1.34), rng.uniform(-1.34, -0.15)
        size = rng.uniform(0.009, 0.035)
        stones.box((x, y, 0.008), (size, size * 0.57, 0.005), rng.choice(
            (m["stone"], m["straw"], m["dirt"])), rot=(0, 0, rng.random() * math.pi))
    stones.finish()


def _drum(m, cx, cy):
    """Bulging red barrel with laced hide on a crossed trestle."""
    root = models._root(cx, cy, 1.23, 0.68)
    ivory = paint("drum_ivory", (0.96, 0.768, 0.445), (0.59, 0.32, 0.13), 18)
    axis = (0, math.pi / 2, 0)
    for side in (-1, 1):
        box((0.072, 0.64, 0.054), (side * 0.143, 0, 0.03), m["timber"], parent=root)
        for slant in (-1, 1):
            box((0.055, 0.055, 0.44), (side * 0.143, slant * 0.025, 0.19), m["wood"],
                rot=(slant * 0.96, 0, 0), parent=root)
    z = 0.56
    shell = MeshBuilder("drum staves")
    angles = [math.tau * i / 48 for i in range(48)]
    shell.loft([[(x, r * math.cos(a), z + r * math.sin(a)) for a in angles]
                for x, r in ((-0.22, 0.29), (-0.155, 0.316), (0, 0.337), (0.155, 0.316), (0.22, 0.29))],
               m["lacquer"], smooth=True)
    shell.finish(parent=root)
    # The cylinder caps the ends of the barrel, keeping both heads flat.
    for side in (-1, 1):
        x = side * 0.226
        cylinder(0.289, 0.042, (x, 0, z), ivory, verts=48, rot=axis, parent=root)
        ring(0.289, 0.017, (x, 0, z), m["timber"], rot=axis, parent=root, segments=48)
        for i in range(24):
            a = math.tau * i / 24
            sphere(0.012, (x * 1.107, 0.27 * math.sin(a), z + 0.27 * math.cos(a)), m["gold"], parent=root, subdiv=1)
    for x in (-0.155, 0.155):
        ring(0.318, 0.012, (x, 0, z), m["gold"], rot=axis, parent=root, segments=40)


def _tower(m):
    """Square plastered watch room and oversailing red gallery."""
    x, y = -0.825, 0.461
    models._platform(m, x, y, 1.06, 1.08, 0.18, seed=41)
    box((0.94, 0.94, 0.91), (x, y, 0.635), m["plaster"])
    for wall, u in ((Wall("-x", x - 0.47), y), (Wall("-y", y - 0.47), x)):
        for offset in (-0.46, 0, 0.46):
            wall.box(u + offset, 0.645, 0.072, 0.96, 0.055, m["timber"])
            for z in (0.23, 0.99):
                wall.box(u + offset, z, 0.084, 0.068, 0.065, m["wood"])
                sphere(0.014, wall.pt(u + offset, z, 0.066), m["gold"])
            wall.box(u + offset, 1.056, 0.094, 0.08, 0.175, m["timber"])
        for center in (u - 0.23, u + 0.23):
            wall.box(center, 0.63, 0.327, 0.69, 0.023, m["team"], out=0.021)
            for z in (0.328, 0.933):
                wall.box(center, z, 0.328, 0.012, 0.008, m["gold"], out=0.044)
            for z in (0.285, 0.978):
                wall.box(center, z, 0.369, 0.021, 0.032, m["wood"], out=0.03)
    for w, z, h, mat in ((1.10, 1.102, 0.055, "wood"), (1.19, 1.152, 0.055, "lacquer"),
                          (1.21, 1.186, 0.015, "gold"), (1.18, 1.209, 0.034, "timber")):
        box((w, w, h), (x, y, z), m[mat])
    for i in range(11):
        box((1.16, 0.102, 0.02), (x, y + (i - 5) * 0.105, 1.228), m["wood"])
    corners = [(x + i * 0.55, y + j * 0.55) for i, j in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    for a, b in zip(corners, corners[1:] + corners[:1]):
        models._railing(m, a, b, z=1.235, h=0.209, posts=5)
        box((0.057, 0.057, 0.275), (*a, 1.37), m["lacquer"])
        cylinder(0.04, 0.038, (*a, 1.516), m["gold"], verts=8)
    _drum(m, x, y)


def barracks():
    m = workshop()
    _yard(m, 34)
    _tower(m)
    models._platform(m, 0.49, 0.435, 1.395, 1.145, 0.18, seed=34)
    models._asian_walls(m, 0.45, 0.43, 1.32, 1.04, 0.18, 0.91, bays_front=3,
                        bays_left=2, door_bay=1, lit=((True, 0),), post="timber")
    tiled_pagoda(1.32, 1.04, 0.355, (0.45, 0.43, 0.91), m["tile"], overhang=0.19,
                 flare=0.16, ridge=0.4, trim=m["team"], ridge_mat=m["cap"], seed=34)
    for i in range(3):
        box((0.57 - 0.037 * i, 0.142, 0.064 * (i + 1)), (0.45, -0.42 + i * 0.112, 0.032 * (i + 1)), m["stone"])
    for i in range(4):
        box((0.283, 0.405, 0.043), (0.28 + 0.145 * (i % 2) * 2, -0.78 - 0.423 * (i // 2), 0.012), m["stone"])
    # Short rails keep the court open in front of the door.
    for a, b in (((-1.28, -0.23), (-1.28, -1.29)), ((-1.28, -1.29), (0.005, -1.29)),
                 ((0.9, -1.29), (1.3, -1.29)), ((1.3, -1.29), (1.3, 0.01))):
        models._railing(m, a, b, h=0.24, mat="timber", posts=4)
        box((0.064, 0.064, 0.307), (*a, 0.154), m["wood"])
    for x in (0.0, 0.91):
        box((0.138, 0.138, 0.12), (x, -1.27, 0.06), m["stone"])
        models._nobori(m, x, -1.27, height=1.19)
    models._crate(m, -0.66, -0.508, s=0.241, rot=0.07)
    models._rice_bales(m, -1.015, -0.73, rot=0.18)
    models._stone_lantern(m, -0.5, -1.04, s=0.9)


def _horse(m):
    """Small bay bending to a spill of straw in front of the stall doors."""
    import army

    root = models._root(0.05, -0.81, 0, math.radians(166))
    root.scale = (0.61,) * 3
    horse = army.Horse(parent=root, coat="bay", saddle=False, blaze=True)
    horse.pose("idle", 0.42)
    # Round the neck into the shoulder and carry the mane down to the poll.
    hide = tint(horse.k["coat_bay"], 0.57, warm=0.12)
    for obj in root.children_recursive:
        for slot in obj.material_slots:
            if slot.material == horse.k["coat_bay"]:
                slot.material = hide
    throat = sphere(0.136, (0.088, 0, 0.125), hide, scale=(0.94, 0.77, 2.05), parent=horse.neck)
    throat.rotation_euler.y = 0.62
    sphere(0.131, (0.395, 0, 0.96), hide, parent=horse.body)
    horse.neck.rotation_euler = (0, 2.07, 0)
    horse.head.rotation_euler = (0.08, -1.30, 0.025)
    horse._leg(1, -0.30, 0.18)
    horse._leg(0, 0.25, 0.08)
    horse._leg(3, 0.06, -0.1)
    horse._leg(2, 0.12, -0.46)
    sphere(0.115, (-0.31, -0.71, 0.027), m["straw"], scale=(1.25, 0.87, 0.41))


def stable():
    m = workshop()
    _yard(m, 43)
    # An open aisle with recessed half-doors. No solid wall across the stalls.
    models._platform(m, 0, 0.54, 2.70, 1.25, 0.117, seed=43)
    box((2.56, 0.088, 0.70), (0, 1.08, 0.462), m["timber"])
    box((0.07, 1.12, 0.72), (-1.27, 0.53, 0.474), m["plaster"])
    left = Wall("-x", -1.30)
    for y in (0, 0.532, 1.065):
        left.box(y, 0.475, 0.063, 0.731, 0.046, m["timber"])
    for z in (0.168, 0.697):
        left.box(0.536, z, 1.135, 0.048, 0.052, m["wood"])
    for y in (0.267, 0.797):
        models._shoji(m, left, y - 0.15, y + 0.15, 0.407, 0.631, cols=3, rows=2, mat="wood")
    for i in range(5):
        x = (i - 2) * 0.638
        box((0.048, 0.932, 0.63), (x, 0.57, 0.43), m["wood"])
        cylinder(0.044, 0.714, (x, -0.07, 0.474), m["lacquer"])
        for w, h, z, mat in ((0.105, 0.086, 0.157, "stone"), (0.121, 0.052, 0.714, "wood"),
                             (0.096, 0.029, 0.22, "gold"), (0.181, 0.045, 0.759, "lacquer")):
            box((w, w, h), (x, -0.07, z), m[mat])
        if i == 4:
            continue
        u = x + 0.319
        front = Wall("-y", 0.095)
        for j in range(6):
            front.box(u + (j - 2.5) * 0.092, 0.283, 0.09, 0.32, 0.034, m["team"])
        for slope in (-0.478, 0.478):
            front.box(u, 0.288, 0.593, 0.033, 0.03, m["timber"], out=0.038, tilt=slope)
        for z in (0.14, 0.431):
            front.box(u, z, 0.583, 0.047, 0.044, m["wood"], out=0.037)
    box((2.79, 0.112, 0.089), (0, -0.078, 0.794), m["timber"])
    tiled_pagoda(2.64, 1.13, 0.27, (0, 0.521, 0.811), tint(m["tile"], 0.83, warm=0.16),
                 overhang=0.218, flare=0.104, ridge=1.23, trim=m["team"], ridge_mat=m["cap"], seed=41)
    for i in range(17):
        box((0.049, 0.269, 0.047), ((i - 8) * 0.164, -0.145, 0.747), m["wood"])
    # Split cane fencing follows the yard, leaving an opening by the tack.
    for a, b in (((-1.375, -0.68), (-1.375, -1.385)), ((-1.375, -1.385), (1.027, -1.385)),
                 ((1.027, -1.385), (1.027, -0.55))):
        models._bamboo_fence(m, a, b, h=0.214)
        cylinder(0.032, 0.27, (*a, 0.135), m["wood"])
    for x in (-1., 0., 1.):
        cylinder(0.009, 0.171, (x, -0.27, 0.727), m["timber"])
        models._paper_lantern(m, x, -0.27, 0.64, r=0.057)
    _horse(m)
    models._nobori(m, -1.405, -0.24, height=1.27)
    models._saddle_rack(m, -1.091, -0.491, rot=-0.31)
    models._rice_bales(m, 0.713, -0.544, rot=-0.09)
    models._stone_lantern(m, 1.20, -1.15, s=0.85)


def _pavilion(m, x, y, scale, yaw):
    """Square campaign quarters, open at the front, with tensioned silk hips.

    Cut one skirt into each side of the roof. The ropes pull the corners
    high, leaving a scallop and a narrow gilt border between them.
    """
    root = models._root(x, y, 0, yaw)
    root.scale = (scale,) * 3
    cloth = paint("hemp", (0.93, 0.744, 0.452), (0.44, 0.259, 0.105), scale=18)
    canvas = MeshBuilder("silk")
    line = MeshBuilder("tension lines")
    box((0.886, 0.884, 0.044), (0, 0, 0.026), m["timber"], parent=root)
    box((0.83, 0.86, 0.021), (0, -0.035, 0.056), m["team"], parent=root)
    box((0.67, 0.461, 0.133), (0, 0.176, 0.133), m["wood"], parent=root)
    for i in range(3):
        cylinder(0.074, 0.53, (0, 0.292 - i * 0.142, 0.254), m["straw"], verts=16,
                 rot=(0, math.pi / 2, 0), parent=root)

    def panel(a, b, c, d, mat):
        canvas._face([canvas.bm.verts.new(p) for p in (a, b, c, d)], canvas._slot(mat), False)

    for side in range(4):
        def face(u, d, z):
            return ((u, -d, z), (d, u, z), (-u, d, z), (-d, -u, z))[side]

        def top(u, t):
            d = 0.047 + 0.542 * t
            folds = math.cos(math.pi * u * 6) * 0.009
            z = 1.327 - 0.579 * t + 0.092 * t ** 2 * u ** 2 - 0.114 * math.sin(t * math.pi) + folds * t
            return face(u * d, d, z)

        def curtain(u, t):
            d = 0.455 + (0.065 + 0.013 * math.cos(u * 7 * math.pi)) * (1 - t)
            gap = (0.56 - 0.41 * t) if side == 0 else 0
            across = math.copysign(gap + abs(u) * (1 - gap), u)
            return face(across * d, d, 0.024 + t * 0.748)

        for j in range(24):
            u, v = j / 12 - 1, (j + 1) / 12 - 1
            # Split the two entrance flaps at the centre.
            if j == 11:
                v = -0.00001
            for a, b in zip((0, 0.082, 0.107, 0.175), (0.082, 0.107, 0.175, 1)):
                mat = m["team"] if a == 0.107 or (side == 0 and j in (11, 12)) else cloth
                panel(curtain(u, a), curtain(v, a), curtain(v, b), curtain(u, b), mat)
            for k in range(8):
                a, b = k / 8, (k + 1) / 8
                mat = m["team"] if j in (0, 23) or k == 0 else cloth
                panel(top(u, a), top(v, a), top(v, b), top(u, b), mat)
            def fringe(q, h):
                px, py, pz = top(q, 1)
                return (px, py, pz - h - 0.024 * abs(math.sin(math.pi * q * 3)))
            panel(fringe(u, -0.026), fringe(v, -0.026), fringe(v, 0.071), fringe(u, 0.071), m["team"])
            line.tube([fringe(u, 0.071), fringe(v, 0.071)], 0.008, m["gold"], sides=5)
        line.tube([top(1., k / 8) for k in range(9)], 0.011, m["gold"])
        line.tube([face(0.46, 0.46, 0.02), top(1, 1)], 0.018, m["wood"])
        line.tube([top(1, 1), face(0.64, 0.64, 0.031)], 0.006, m["rope"])
        cylinder(0.022, 0.126, face(0.64, 0.64, 0.063), m["timber"], parent=root)
        sphere(0.027, top(1, 1), m["gold"], parent=root)
    canvas.finish(parent=root)
    line.finish(parent=root)
    cylinder(0.087, 0.161, (0, 0, 1.355), m["lacquer"], radius_top=0.025, verts=12, parent=root)
    sphere(0.041, (0, 0, 1.45), m["gold"], parent=root)


def encampment():
    """Two pavilions facing the evening cook pot, with a small tiled store."""
    m = workshop()
    _yard(m, 88)
    _pavilion(m, -0.816, 0.582, 0.942, -0.068)
    _pavilion(m, 0.48, 0.733, 1.014, -0.164)
    # Slatted store at right angles to the tents.
    root = models._root(1.016, -0.613, 0, -math.pi / 2)
    for s in (-1, 1):
        for t in (-1, 1):
            box((0.066, 0.066, 0.594), (s * 0.442, t * 0.254, 0.302), m["lacquer"], parent=root)
        for i in range(6):
            box((0.042, 0.081, 0.557), (s * 0.444, (i - 2.5) * 0.084, 0.28), m["wood"], parent=root)
        box((0.94, 0.043, 0.081), (0, s * 0.26, 0.536), m["timber"], parent=root)
    box((0.89, 0.044, 0.554), (0, 0.266, 0.279), m["wood"], parent=root)
    tiled_pagoda(0.938, 0.526, 0.198, (0, 0, 0.594), m["tile"], overhang=0.104,
                 flare=0.078, ridge=0.32, trim=m["team"], ridge_mat=m["cap"], seed=64, parent=root)
    models._rice_bales(m, 0.879, -0.542)
    models._crate(m, 0.916, -0.899, s=0.286)
    models._barrel(m, 0.542, -0.819, r=0.13, h=0.306)
    models._barrel(m, 0.67, -1.223, r=0.116, h=0.297, rot=0.28, lying=True)
    # Hearth and a pot suspended over the embers.
    for j in range(12):
        a = j * math.tau / 12
        sphere(0.065, (-0.087 + 0.223 * math.cos(a), -0.236 + 0.223 * math.sin(a), 0.052),
               m["stone"], scale=(1.08, 0.907, 0.783), subdiv=1)
    for j in range(3):
        a = 0.348 + j * math.tau / 3
        box((0.316, 0.062, 0.064), (-0.087, -0.236, 0.055 + 0.027 * j), m["timber"], rot=(0, 0.09, a))
        pole = MeshBuilder("tripod")
        pole.tube([(-0.087 + 0.299 * math.cos(a), -0.236 + 0.299 * math.sin(a), 0),
                   (-0.087 - 0.054 * math.cos(a), -0.236 - 0.054 * math.sin(a), 0.605)], 0.018, m["wood"])
        pole.finish()
    ember = models.solid_emission("ember", (1.8, 0.268, 0.032))
    for j in range(7):
        a = j * math.tau / 7
        cylinder(0.042, 0.105 + 0.02 * (j % 3), (-0.087 + 0.072 * math.cos(a), -0.236 + 0.072 * math.sin(a), 0.158),
                 ember, radius_top=0.003, verts=7)
    iron = tint(m["iron"], 0.29)
    sphere(0.135, (-0.087, -0.236, 0.273), iron, scale=(1, 1, 0.826))
    cylinder(0.12, 0.024, (-0.087, -0.236, 0.347), m["dark"])
    ring(0.117, 0.015, (-0.087, -0.236, 0.359), iron)
    cylinder(0.011, 0.161, (-0.087, -0.236, 0.436), iron)
    # Folded dispatches on a trestle. Keep a clean gap to the lamp.
    for x in (-1.185, -0.732):
        box((0.064, 0.233, 0.213), (x, -0.548, 0.112), m["timber"])
    box((0.659, 0.344, 0.049), (-0.96, -0.548, 0.243), m["wood"])
    box((0.359, 0.26, 0.01), (-0.986, -0.553, 0.274), m["paper"], rot=(0, 0, 0.134))
    for x in (-1.15, -0.814):
        cylinder(0.026, 0.28, (x, -0.553, 0.289), m["canvas"], rot=(math.pi / 2, 0, 0.134))
    for x in (-1.158, -0.842):
        box((0.202, 0.168, 0.145), (x, -0.971, 0.084), m["timber"])
        box((0.214, 0.19, 0.045), (x, -0.971, 0.165), m["lacquer"])
    models._stone_lantern(m, -0.5, -1.04, s=0.9)
    models._crate(m, 0.07, -1.161, s=0.247, rot=0.19)
