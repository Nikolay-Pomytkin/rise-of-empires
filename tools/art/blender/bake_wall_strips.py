"""Bake seamlessly tileable straight-on side and top textures for curved walls
across all three eras (classical, industrial, modern) from the same Blender
materials and masonry used by `walls.py`, `industrial_walls.py`, and
`modern_walls.py`.

Usage (from the repo root):
    blender -b --factory-startup -P tools/art/blender/bake_wall_strips.py -- [classical|industrial|modern|all]
    python3 tools/art/buildings.py --strips
"""

import math
import os
import random
import sys

import bpy
from mathutils import Euler

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import building_finish  # noqa: E402
import industrial_walls as iw  # noqa: E402
import kit  # noqa: E402
import modern_walls as mw  # noqa: E402
import walls as cw  # noqa: E402
from kit import MeshBuilder, tint  # noqa: E402
from walls import SPAN_HALF, _Run  # noqa: E402

PERIOD = 2.0  # tiles per horizontal texture repeat
WALL_HEIGHT = iw.COPING + 0.035  # 1.015 tiles (matches curved_walls.rs)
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
        for rep in (-1, 0, 1):
            for k in range(n_per_period):
                rng = random.Random(seed * 97 + r * 31 + k)
                u0 = (rep - 0.5) * PERIOD + k * bw + off + gap * 0.5
                u1 = u0 + bw - gap
                p = proud * (1.0 + rough * (rng.random() * 2.0 - 1.0))
                m_block = rng.choice(shades)
                cz = (rz0 + rz1) * 0.5
                cu = (u0 + u1) * 0.5
                w = u1 - u0
                h = rz1 - rz0
                face.mbox(mb, cu, cz, w, h, p, m_block)
    mb.finish()


def _build_classical_wall():
    m = cw._mats()
    u_lo, u_hi = -PERIOD * 1.5, PERIOD * 1.5
    run = _Run("x", (0.0, 0.0))
    stone, dressed = m["wall_stone"], m["wall_dressed"]
    t = SPAN_HALF
    top_z = WALL_HEIGHT
    cornice_z = top_z - 0.055

    # Core + darker stone footing across all 3 periods
    run.box((u_lo, u_hi), (-t, t), (0.0, cornice_z), tint(stone, 0.72), bevel=False)
    run.box((u_lo, u_hi), (-t - 0.015, t + 0.015), (0.0, 0.11), m["wall_footing"], bevel=False)

    # Coursed ashlar grey stone blocks (12 blocks per 2.0 tiles)
    bface = run.face("-v", -t)
    _periodic_courses(
        bface,
        0.11,
        cornice_z,
        stone,
        n_per_period=12,
        course_h=0.085,
        proud=0.011,
        gap=0.010,
        shade=0.14,
        rough=0.14,
        seed=17,
    )
    # Dressed stone string course under the parapet
    bface.box(0.0, cornice_z + 0.027, u_hi - u_lo, 0.054, 0.018, dressed, bevel=False)

    # Top wall-walk: recessed flagged stone deck between two dressed parapet lips
    run.box((u_lo, u_hi), (-HALF_W - 0.08, HALF_W + 0.08), (cornice_z, top_z), tint(stone, 0.88), bevel=False)
    mb = MeshBuilder("classical_top")
    for rep in (-1, 0, 1):
        for k in range(6):
            bw = PERIOD / 6.0
            a = (rep - 0.5) * PERIOD + k * bw + 0.006
            b = a + bw - 0.012
            # Flagged walkway in centre
            mat = tint(stone, 0.82 + 0.05 * ((k * 5 + 1) % 3))
            mb.box(((a + b) / 2.0, 0.0, top_z + 0.002), (b - a, HALF_W * 1.18, 0.006), mat)
            # Dressed parapet kerbs on both edges (extending cleanly past HALF_W)
            for s in (-1.0, 1.0):
                km = tint(dressed, 0.96 + 0.04 * (k % 2))
                mb.box(
                    ((a + b) / 2.0, s * (HALF_W - 0.01), top_z + 0.016),
                    (b - a + 0.004, 0.12, 0.026),
                    km,
                )
    mb.finish()


def _build_industrial_wall():
    m = iw._mats()
    u_lo, u_hi = -PERIOD * 1.5, PERIOD * 1.5
    run = _Run("x", (0.0, 0.0))
    t = iw.SPAN_FACE
    pt = SPAN_HALF - 0.014

    run.box((u_lo, u_hi), (-t, t), (0.0, iw.COPING), tint(m["brick"], 0.68), bevel=False)
    run.box((u_lo, u_hi), (-pt, pt), (0.0, iw.PLINTH - 0.035), tint(m["plinth"], 0.72), bevel=False)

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
    pface.box(0.0, iw.PLINTH - 0.018, u_hi - u_lo, 0.034, 0.014, m["coping"], bevel=False)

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

    run.box((u_lo, u_hi), (-HALF_W - 0.03, HALF_W + 0.03), (iw.COPING, WALL_HEIGHT), m["coping"], bevel=False)
    mb = MeshBuilder("coping_top")
    for rep in (-1, 0, 1):
        for k in range(4):
            a = (rep - 0.5) * PERIOD + k * 0.5 + 0.005
            b = a + 0.5 - 0.010
            mat = tint(m["coping"], 0.97 + 0.022 * ((k * 3 + 1) % 3))
            mb.box(((a + b) / 2.0, 0.0, WALL_HEIGHT + 0.004), (b - a, (HALF_W + 0.04) * 2.0, 0.008), mat)
    mb.finish()


def _build_modern_wall():
    m = mw._mats()
    u_lo, u_hi = -PERIOD * 1.5, PERIOD * 1.5
    run = _Run("x", (0.0, 0.0))
    t = mw.PANEL_HALF
    panel_top = WALL_HEIGHT - 0.055

    # Dark concrete footing + recessed dark expansion joint backing
    run.box((u_lo, u_hi), (-t - 0.025, t + 0.025), (0.0, 0.085), m["footing"], bevel=False)
    run.box((u_lo, u_hi), (-t + 0.01, t - 0.01), (0.085, panel_top), m["joint"], bevel=False)

    # 6 precast concrete panels per 2.0 tiles (~0.33 tiles wide, matching modern_walls.span)
    mb = MeshBuilder("modern_panels")
    n_panels = 6
    pw = PERIOD / n_panels
    for rep in (-1, 0, 1):
        for k in range(n_panels):
            u0 = (rep - 0.5) * PERIOD + k * pw + 0.006
            u1 = u0 + pw - 0.012
            shade = tint(m["panel"], (0.96, 1.03, 0.99, 1.01, 0.97, 1.02)[k % 6])
            run.mbox(mb, (u0, u1), (-t, t), (0.085, panel_top), shade)
            # Form-tie / lifting-anchor recesses and subtle horizontal joint
            face = run.face("-v", -t)
            uc = (u0 + u1) * 0.5
            face.mbox(mb, uc, panel_top - 0.08, 0.032, 0.022, 0.004, m["joint"], out=-0.002)
            face.mbox(mb, uc, 0.48, pw - 0.024, 0.008, 0.003, m["joint"], out=-0.002)
            # Subtle rain streak under lifting anchor
            face.mbox(mb, uc, panel_top - 0.24, 0.022, 0.28, 0.003, tint(m["panel"], 0.78), out=-0.002)
    mb.finish()

    # Light precast capping beam along the top
    run.box((u_lo, u_hi), (-HALF_W - 0.025, HALF_W + 0.025), (panel_top, WALL_HEIGHT), m["cap"], bevel=False)

    # Top view: concrete capping slab with dark steel wire rail down the centre
    mb_top = MeshBuilder("modern_top")
    for rep in (-1, 0, 1):
        for k in range(n_panels):
            a = (rep - 0.5) * PERIOD + k * pw + 0.005
            b = a + pw - 0.010
            cm = tint(m["cap"], 0.97 + 0.02 * (k % 2))
            mb_top.box(((a + b) / 2.0, 0.0, WALL_HEIGHT + 0.003), (b - a, (HALF_W + 0.03) * 2.0, 0.006), cm)
            # Steel bracket across each seam
            mb_top.box((a - 0.005, 0.0, WALL_HEIGHT + 0.012), (0.014, 0.14, 0.012), m["steel"])
    # Razor wire coil running along top centre (visible from isometric camera)
    mw._coil(m, run, u_lo, u_hi, 0.0, WALL_HEIGHT + 0.038, 0.055, pitch=0.042, name="modern_top_wire")
    mb_top.finish()


BUILDERS = {
    "classical": (_build_classical_wall, ""),
    "industrial": (_build_industrial_wall, "_industrial"),
    "modern": (_build_modern_wall, "_modern"),
}


def bake_era(era_name):
    builder, suffix = BUILDERS[era_name]
    out_dir = "target/wall_strips"
    os.makedirs(out_dir, exist_ok=True)

    # Side strip
    w, h = SIDE_SIZE[0] * SUPERSAMPLE, SIDE_SIZE[1] * SUPERSAMPLE
    scene = _setup_even_scene((w, h))
    _add_even_fill(scene, (62.0, 0.0, 0.0), 2.2)
    builder()
    building_finish.materials()
    scene.view_settings.look = "AgX - High Contrast"
    cam = scene.camera
    cam.data.type = "ORTHO"
    cam.data.ortho_scale = PERIOD
    cam.location = (0.0, -10.0, WALL_HEIGHT / 2.0)
    cam.rotation_euler = Euler((math.radians(90.0), 0.0, 0.0))
    scene.render.pixel_aspect_y = WALL_HEIGHT / (PERIOD * (h / w))
    side_raw = f"{out_dir}/wall_strip_side{suffix}.png"
    scene.render.filepath = side_raw
    bpy.ops.render.render(write_still=True)

    # Top strip
    w, h = TOP_SIZE[0] * SUPERSAMPLE, TOP_SIZE[1] * SUPERSAMPLE
    scene = _setup_even_scene((w, h))
    _add_even_fill(scene, (20.0, 0.0, -45.0), 2.4)
    builder()
    building_finish.materials()
    scene.view_settings.look = "AgX - High Contrast"
    cam = scene.camera
    cam.data.type = "ORTHO"
    cam.data.ortho_scale = PERIOD
    cam.location = (0.0, 0.0, 10.0)
    cam.rotation_euler = Euler((0.0, 0.0, 0.0))
    scene.render.pixel_aspect_y = (2.0 * HALF_W) / (PERIOD * (h / w))
    top_raw = f"{out_dir}/wall_strip_top{suffix}.png"
    scene.render.filepath = top_raw
    bpy.ops.render.render(write_still=True)


if __name__ == "__main__":
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else ["all"]
    targets = list(BUILDERS.keys()) if (not argv or argv == ["all"]) else argv
    for t in targets:
        bake_era(t)
