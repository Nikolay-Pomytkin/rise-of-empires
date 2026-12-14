"""Bake the eight compass views of one pose in a single orthographic pass."""

import math

import bpy

import kit

COLUMNS = 4
ROWS = 2
COUNT = COLUMNS * ROWS


def setup(scene, ground):
    """Instance the rig, including its changing meshes and hidden props.

    All instances sit on the same Z=0 shadow catcher. Project one cell
    down the screen by moving along the ground, not down through it.
    The light sources must be directional so all copies see the same sky.
    """
    group = bpy.data.collections.new("heading")
    scene.collection.children.link(group)
    # Reins, riders and other attachments can be constrained in world
    # space or reparented in pose(). Instance those in every heading too.
    for obj in list(scene.objects):
        if obj == ground or obj.type not in {"MESH", "CURVE", "EMPTY"}:
            continue
        for collection in list(obj.users_collection):
            collection.objects.unlink(obj)
        group.objects.link(obj)

    render = scene.render
    camera = scene.camera
    w, h = render.resolution_x, render.resolution_y
    pixel = camera.data.ortho_scale / max(w, h)
    across = kit.CAM_RIGHT * (w * pixel)
    down = -kit.CAM_UP
    down.z = 0
    down *= h * pixel / down.length_squared
    copies = []
    for i in range(1, COUNT):
        obj = kit.empty("heading")
        obj.instance_type = "COLLECTION"
        obj.instance_collection = group
        obj.location = across * (i % COLUMNS) + down * (i // COLUMNS)
        copies.append(obj)
    camera.location += (across * (COLUMNS - 1) + down * (ROWS - 1)) / 2
    render.resolution_x *= COLUMNS
    render.resolution_y *= ROWS
    camera.data.ortho_scale = max(render.resolution_x, render.resolution_y) * pixel
    return copies


def bake(scene, rig, copies, anim, count, directions, folder, ground, motion=None):
    if directions % COUNT:
        raise ValueError(f"{anim} needs complete grids of {COUNT} headings")
    for i, obj in enumerate(copies, 1):
        obj.rotation_euler.z = math.tau * i / directions
    for start in range(0, directions, COUNT):
        rig.face(start * 8 / directions)
        for f in range(count):
            (motion or rig).pose(anim, f / count)
            stem = str(folder / f"{anim}_grid{start}_{f}")
            scene.eevee.taa_render_samples = 16
            kit.render_to(stem + ".png")
            scene.eevee.taa_render_samples = 4
            kit.render_mask_to(stem + "_mask.png")
            if ground is not None:
                scene.eevee.taa_render_samples = 8
                kit.render_shadow_to(stem + "_shadow.png", ground)
