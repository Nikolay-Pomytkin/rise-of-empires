"""Bake the shoreline details with the same camera and contact shadows as inland details.

From the repo root run python3 tools/art/blender/tideline.py. The atlas is
eight columns by three rows in the order of shared::Biome. Every cell is
48 x 36 world pixels with the ground origin at (24, 12) from bottom left.
"""

from pathlib import Path
import random
import subprocess
import sys
import tempfile


WIDTH, HEIGHT = 48, 36
DENSITY = 3
SS = 2


def rocks(climate, column, rng):
    import doodads
    import kit
    from rares import Batch, _tinted

    # These neighbours were split from the same bed. Keep their bedding
    # parallel and stagger their heights, then tumble the shingle below.
    colors = [
        ((0.135, 0.139, 0.144), (0.057, 0.066, 0.08)),
        ((0.132, 0.156, 0.19), (0.041, 0.053, 0.07)),
        ((0.31, 0.169, 0.077), (0.162, 0.072, 0.036)),
    ][climate]
    light, dark = colors
    stone = kit.paint(f"shore{climate}", light, dark, scale=13, roughness=0.58)
    if climate == 1:
        doodads._coat(stone, doodads.SNOW, 1.03, 1.26, scale=11)
    elif climate == 2:
        doodads._banded(stone, (0.44, 0.29, 0.148), spacing=0.042, strength=0.31)
    else:
        doodads._coat(stone, (0.111, 0.126, 0.07), 1.46, 1.65, scale=8)

    shelves = (
        [(-0.082, 0.062, 0.18), (0.132, -0.088, 0.119), (-0.153, -0.129, 0.069)],
        [(0.07, 0.01, 0.155), (-0.143, 0.082, 0.106), (-0.029, -0.158, 0.087)],
        [(-0.08, -0.034, 0.127), (0.102, -0.086, 0.085), (0.035, 0.129, 0.054)],
        [(-0.12, 0.059, 0.075), (0.107, -0.069, 0.039)],
        [(0.031, -0.09, 0.061)],
    )
    angle = (0.28, -1.61, -0.74, 0.9, 1.19)[column]
    for x, y, r in shelves[column]:
        z = (1.12, 0.75, 0.96, 0.64, 0.55)[column]
        obj = doodads._rock(
            (x, y, r * 0.23), r, (1.16, 0.81, z), stone, rng.randrange(10000),
            rough=0.31, freq=1.7, turn=angle + rng.uniform(-0.12, 0.12),
            flat_top=r * z, smooth=False, subdiv=2,
        )
        kit.bevel_edges(obj, r * 0.055)
    pebbles = Batch("Shingle")
    pale = doodads.SNOW if climate == 1 else (0.375, 0.30, 0.207)
    doodads._pebbles(
        pebbles, rng, 18 if column != 4 else 10, [dark, dark, light, pale],
        spread=0.30 if column != 4 else 0.21, r=(0.013, 0.046), flat=0.64,
    )
    pebbles.done(_tinted("shingle", roughness=0.47, spread=(0.81, 1.16), grain=48))


def rushes(climate, column, rng):
    import doodads
    import fields
    from mathutils import Vector
    from rares import Batch

    plants = Batch("Rushes")
    leaves = [
        ((0.039, 0.084, 0.013), (0.118, 0.179, 0.021), (0.198, 0.223, 0.033)),
        ((0.122, 0.086, 0.05), (0.283, 0.216, 0.103), (0.41, 0.32, 0.157)),
        ((0.082, 0.095, 0.023), (0.19, 0.151, 0.041), (0.344, 0.24, 0.084)),
    ][climate]
    # A low spreading skirt, single tall stems and the cigar-shaped heads
    # make a distinct silhouette even at one pixel per world pixel.
    beds = [
        [(0, 0, 1.0)],
        [(0.063, -0.038, 0.86), (-0.182, 0.11, 0.58)],
        [(-0.018, 0.047, 1.0), (-0.224, 0.134, 0.72), (0.147, -0.082, 0.57)],
    ]
    for x, y, scale in beds[column - 5]:
        doodads._tuft(
            plants, rng, (x, y), 26, lambda r: r.choice(leaves),
            length=(0.067 * scale, 0.128 * scale), rise=(2.55, 3.52), droop=(0.87, 1.92),
            width=(0.009, 0.016), spread=0.064,
        )
        for _ in range(2 if column != 5 else 3):
            root = Vector((x + rng.uniform(-0.067, 0.067), y + rng.uniform(-0.054, 0.054), 0))
            axis = Vector((rng.uniform(-0.24, 0.34), rng.uniform(-0.23, 0.16), 1.0)).normalized()
            height = rng.uniform(0.19, 0.33) * scale
            head = root + axis * height
            plants.tube([root, head, head + axis * 0.105], [0.011, 0.007, 0.002], leaves[1])
            color = (0.172, 0.073, 0.022) if climate == 0 else (0.324, 0.218, 0.105)
            plants.spindle(head, axis, rng.uniform(0.058, 0.089), 0.016, color, sides=7)
        if climate == 1:
            doodads._snow_mound((x, y, 0.005), 0.097 * scale, (1.07, 0.85, 0.38), rng.randrange(1000))
    plants.done(fields.crop_material())


def render(out):
    import kit
    from mathutils import Vector

    # One contact sheet in Blender, with all feet at ground level. The
    # dimetric camera foreshortens the depth axis by one half.
    scene = kit.reset_scene((8 * WIDTH * DENSITY * SS, 3 * HEIGHT * DENSITY * SS))
    scene.camera.data.ortho_scale = 8 * WIDTH / kit.PX_PER_UNIT
    scene.camera.location = -kit.CAM_FWD * 60.0
    back = Vector((1., 1., 0.)).normalized()
    for row in range(3):
        for col in range(8):
            before = set(scene.objects)
            rng = random.Random(9825 + row * 40 + col)
            (rocks if col < 5 else rushes)(row, col, rng)
            shift = kit.CAM_RIGHT * ((col - 3.5) * WIDTH) + back * (2 * ((1 - row) * HEIGHT - 6))
            for obj in set(scene.objects) - before:
                obj.location += shift / kit.PX_PER_UNIT
    ground = kit.shadow_ground()
    kit.render_to(str(out / "shore.png"))
    kit.render_shadow_to(str(out / "shore_shadow.png"), ground)


def bake():
    import numpy as np
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
    import post

    with tempfile.TemporaryDirectory() as work:
        subprocess.run([
            "blender", "-b", "--factory-startup", "-t", "3", "--python-exit-code", "1",
            "-P", str(Path(__file__).resolve()), "--", work,
        ], check=True)
        body = post.load(Path(work) / "shore.png")
        cast = post.cast_shadow(work, "shore", body[..., 3])
        layer = post.over(body, post.blur(cast, post.DOODAD_SHADOW_BLUR) * post.DOODAD_SHADOW)
        layer = post.downsample(layer, SS)
        layer[layer[..., 3] < 0.01] = 0.
        # Keep two transparent texels between each subject and its UV edge.
        for row in np.vsplit(layer, 3):
            for cell in np.hsplit(row, 8):
                assert cell[..., 3].max() > 0.9
                assert not cell[[0, 1, -2, -1], :, 3].any() and not cell[:, [0, 1, -2, -1], 3].any()
        post.write_png(post.finalize(layer), str(Path(post.ASSETS) / "sprites/doodads/shore.png"))


if __name__ == "__main__":
    if "--" in sys.argv:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        render(Path(sys.argv[-1]))
    else:
        bake()
