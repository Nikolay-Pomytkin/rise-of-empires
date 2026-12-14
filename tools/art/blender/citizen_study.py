"""Save the sculpt as an editable, self-contained Blender motion study.

Run with factory settings as documented in docs/miniatures.md. The map
bake uses the same actor and pose functions but never loads this file.
"""

import math
import os
import sys

import bpy
from mathutils import Vector

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import kit
from miniature_citizen import CitizenAsian


def lighting(scene):
    """A broad fill under the hat, with the normal map key and sky."""
    fill = bpy.data.lights.new("Window", "AREA")
    fill.energy = 58
    fill.shape = "DISK"
    fill.size = 1.8
    window = bpy.data.objects.new("Window", fill)
    window.location = (-.65, -1.8, 1.36)
    window.rotation_euler = (Vector((0, 0, 1.08)) - window.location).to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(window)
    bpy.data.lights["key"].angle = math.radians(12)
    bpy.data.lights["key"].energy = 2.8
    # The production pass tints the grey team layer after rendering.
    # Tint just these study materials so the .blend needs no game client.
    for mat in bpy.data.materials:
        if mat.get("team"):
            for stop in mat.node_tree.nodes["Color Ramp"].color_ramp.elements:
                value = stop.color[0]
                stop.color = (.063 * value, .22 * value, .68 * value, 1)
        if mat.node_tree:
            ramp = mat.node_tree.nodes.get("Color Ramp")
            if ramp:
                mat.diffuse_color = ramp.color_ramp.evaluate(.5)


def bake(scene, rig):
    # Save the joint transforms as quaternion keys, and each deforming
    # surface in its own local coordinates. Capture before keying so a
    # previous key never influences the next sample.
    count = 2 * rig.WALK_FRAMES
    rig.pose("idle", .25)
    parts = [obj for obj in rig.root.children_recursive if not obj.hide_render]
    joints = [obj for obj in parts if obj.type == "EMPTY"]
    surfaces = [entry[0] for entry in rig.bindings + rig.skirt]
    meshes = [obj for obj in parts if obj.data in surfaces]
    transforms = []
    shapes = []
    for frame in range(count + 1):
        if frame:
            rig.pose("walk", (frame - 1) / count)
        transforms.append([obj.matrix_basis.copy() for obj in joints])
        shapes.append([[v.co.copy() for v in obj.data.vertices] for obj in meshes])

    for obj in list(scene.objects):
        if obj.hide_render:
            bpy.data.objects.remove(obj, do_unlink=True)
    for j, obj in enumerate(joints):
        obj.rotation_mode = "QUATERNION"
        previous = None
        for frame, pose in enumerate(transforms):
            pos, rot, scale = pose[j].decompose()
            if previous is not None and previous.dot(rot) < 0:
                rot.negate()
            obj.location, obj.rotation_quaternion, obj.scale = pos, rot, scale
            obj.keyframe_insert(data_path="location", frame=frame)
            obj.keyframe_insert(data_path="rotation_quaternion", frame=frame)
            previous = rot
    for j, obj in enumerate(meshes):
        for frame, pose in enumerate(shapes):
            key = obj.shape_key_add(name=f"Run {frame:02d}" if frame else "Basis", from_mix=False)
            for point, coord in zip(key.data, pose[j]):
                point.co = coord
            if frame:
                for moment, value in ((frame - 1, 0.), (frame, 1.), (frame + 1, 0.)):
                    key.value = value
                    key.keyframe_insert(data_path="value", frame=moment)

    scene.frame_start, scene.frame_end = 1, count
    scene.render.fps = 50
    scene.render.fps_base = scene.render.fps * rig.STRIDE_TILES / (count * 3.5)
    scene.timeline_markers.new("At rest", frame=0)
    scene.timeline_markers.new("Right strike", frame=1)
    scene.timeline_markers.new("Left strike", frame=1 + count // 2)
    scene.frame_set(1)


def main(path):
    scene = kit.reset_scene()
    rig = CitizenAsian()
    rig.root.rotation_euler.z = math.radians(188)
    lighting(scene)
    bake(scene, rig)
    kit.frame_portrait(scene, (0, 0, .72), 1.64, 225, 7, 1024, lens=120)
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 24
    scene.cycles.use_denoising = True
    # Keep joint widgets and lights out of the first view. They are
    # editable from the Outliner or by re-enabling overlays.
    for screen in bpy.data.screens:
        for area in screen.areas:
            if area.type == "VIEW_3D":
                space = area.spaces.active
                space.overlay.show_overlays = False
                space.region_3d.view_location = (0, 0, .72)
                space.region_3d.view_distance = 2.4
                space.region_3d.view_rotation = scene.camera.rotation_euler.to_quaternion()
                space.region_3d.view_perspective = "ORTHO"
                space.shading.color_type = "MATERIAL"
                space.shading.show_cavity = True
    os.makedirs(os.path.dirname(os.path.abspath(path)), exist_ok=True)
    bpy.ops.wm.save_as_mainfile(filepath=os.path.abspath(path), compress=True)


if __name__ == "__main__":
    main(sys.argv[sys.argv.index("--") + 1])
