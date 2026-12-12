"""Bake seamlessly tileable straight-on side and top textures for curved
industrial walls from the same Blender materials and masonry used by
`industrial_walls.py`.

Usage (from the repo root):
    blender -b --factory-startup -P tools/art/blender/bake_wall_strips.py
"""

import math
import os
import random
import sys

import bpy
from mathutils import Euler

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import industrial_walls as iw  # noqa: E402
import kit  # noqa: E402
from kit import MeshBuilder, tint  # noqa: E402
from walls import SPAN_HALF, _Run  # noqa: E402

PERIOD = 2.0  # tiles per horizontal texture repeat
WALL_HEIGHT = iw.COPING + 0.035  # 1.015 tiles (top of coping slab)
HALF_W = 0.22  # half thickness of curved wall (0.44 tiles thick)
SUPERSAMPLE = 2
SIDE_SIZE = (256, 128)
TOP_SIZE = (256, 64)


def _setup_even_scene(size_px):
    scene = kit.reset_scene(size_px)
    for obj in list(bpy.data.objects):
        if obj.type == "LIGHT":
            bpy.data.objects.remove(obj, do_unlink=True)
    bg = scene.world.node_tree.nodes["Background"]
    bg.inputs["Color"].default_value = (1.0, 1.0, 1.0, 1.0)
    bg.inputs["Strength"].default_value = 1.0
    return scene


def _add_even_fill(scene, rot_deg, energy):
    light = bpy.data.lights.new("fill", "SUN")
    light.energy = energy
    light.color = (1.0, 0.97, 0.93)
    light.use_shadow = True
    light.angle = math.radians(18.0)
    obj = bpy.data.objects.new("fill", light)
    obj.rotation_euler = Euler(tuple(math.radians(a) for a in rot_deg))
    scene.collection.objects.link(obj)


def _periodic_courses(face, z0, z1, mat, n_per_period, course_h, proud, gap, shade, rough, seed):
    """Running-bond courses spanning [-3, +3] that repeat identically every PERIOD."""
    bw = PERIOD / n_per_period
    rows = max(1, round((z1 - z0) / course_h))
    rh = (z1 - z0) / rows
    shades = [tint(mat, 1.0 + shade * s) for s in (-1.0, -0.5, 0.0, 0.5, 1.0)]
    mb = MeshBuilder(f"periodic_{seed}")
    for r in range(rows):
        rz0 = z0 + r * rh + gap * 0.5
        rz1 = z0 + (r + 1) * rh - gap * 0.5
        off = 0.5 * bw if (r % 2 == 1) else 0.0
        # Span 3 full periods: [-PERIOD * 1.5, +PERIOD * 1.5]
        for rep in (-1, 0, 1):
            for k in range(n_per_period):
                rng = random.Random(seed * 97 + r * 31 + k)
                u0 = (rep - 0.5) * PERIOD + k * bw + off + gap * 0.5
                u1 = u0 + bw - gap
                p = proud * (1.0 + rough * (rng.random() * 2.0 - 1.0))
                m_block = rng.choice(shades)
                # Build block on face
                cz = (rz0 + rz1) * 0.5
                cu = (u0 + u1) * 0.5
                w = u1 - u0
                h = rz1 - rz0
                face.mbox(mb, cu, cz, w, h, p, m_block)
    mb.finish()


def _build_periodic_wall():
    m = iw._mats()
    u_lo, u_hi = -PERIOD * 1.5, PERIOD * 1.5
    run = _Run("x", (0.0, 0.0))
    t = iw.SPAN_FACE
    pt = SPAN_HALF - 0.014

    # Continuous mortar / plinth core across all 3 periods (no seam at ±1.0)
    run.box((u_lo, u_hi), (-t, t), (0.0, iw.COPING), tint(m["brick"], 0.68), bevel=False)
    run.box((u_lo, u_hi), (-pt, pt), (0.0, iw.PLINTH - 0.035), tint(m["plinth"], 0.72), bevel=False)

    # Rusticated plinth: 10 blocks per 2.0 tiles (0.20 wide, 2 courses)
    pface = run.face("-v", -pt)
    _periodic_courses(
        pface,
        0.0,
        iw.PLINTH - 0.035,
        m["plinth"],
        n_per_period=10,
        course_h=0.082,
        proud=0.009,
        gap=0.008,
        shade=0.07,
        rough=0.1,
        seed=42,
    )
    # Continuous weathered plinth top course
    pface.box(0.0, iw.PLINTH - 0.018, u_hi - u_lo, 0.034, 0.014, m["coping"], bevel=False)

    # Running-bond red brick: 16 bricks per 2.0 tiles (0.125 wide, 0.055 tall)
    bface = run.face("-v", -t)
    _periodic_courses(
        bface,
        iw.PLINTH,
        iw.COPING,
        m["brick"],
        n_per_period=16,
        course_h=0.055,
        proud=0.008,
        gap=0.011,
        shade=0.12,
        rough=0.12,
        seed=99,
    )

    # Continuous coping overhang slab
    run.box((u_lo, u_hi), (-HALF_W - 0.03, HALF_W + 0.03), (iw.COPING, WALL_HEIGHT), m["coping"], bevel=False)
    # Subtle coping stone joints on top (4 stones per 2.0 tiles, extending full width)
    mb = MeshBuilder("coping_top")
    for rep in (-1, 0, 1):
        for k in range(4):
            a = (rep - 0.5) * PERIOD + k * 0.5 + 0.005
            b = a + 0.5 - 0.010
            mat = tint(m["coping"], 0.97 + 0.022 * ((k * 3 + 1) % 3))
            mb.box(((a + b) / 2.0, 0.0, WALL_HEIGHT + 0.004), (b - a, (HALF_W + 0.04) * 2.0, 0.008), mat)
    mb.finish()


def bake_side():
    w, h = SIDE_SIZE[0] * SUPERSAMPLE, SIDE_SIZE[1] * SUPERSAMPLE
    scene = _setup_even_scene((w, h))
    _add_even_fill(scene, (62.0, 0.0, 0.0), 2.2)
    _build_periodic_wall()

    cam = scene.camera
    cam.data.type = "ORTHO"
    cam.data.ortho_scale = PERIOD
    cam.location = (0.0, -10.0, WALL_HEIGHT / 2.0)
    cam.rotation_euler = Euler((math.radians(90.0), 0.0, 0.0))
    scene.render.pixel_aspect_y = WALL_HEIGHT / (PERIOD * (h / w))

    scene.render.filepath = "/tmp/bake_wall_side_raw.png"
    bpy.ops.render.render(write_still=True)


def bake_top():
    w, h = TOP_SIZE[0] * SUPERSAMPLE, TOP_SIZE[1] * SUPERSAMPLE
    scene = _setup_even_scene((w, h))
    _add_even_fill(scene, (20.0, 0.0, -45.0), 2.4)
    _build_periodic_wall()

    cam = scene.camera
    cam.data.type = "ORTHO"
    cam.data.ortho_scale = PERIOD
    cam.location = (0.0, 0.0, 10.0)
    cam.rotation_euler = Euler((0.0, 0.0, 0.0))
    scene.render.pixel_aspect_y = (2.0 * HALF_W) / (PERIOD * (h / w))

    scene.render.filepath = "/tmp/bake_wall_top_raw.png"
    bpy.ops.render.render(write_still=True)


if __name__ == "__main__":
    bake_side()
    bake_top()
