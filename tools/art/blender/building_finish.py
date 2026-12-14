"""Daylight and surface scale for the architecture, shared by icons and map sprites."""

import bpy

import kit


def materials():
    for mat in bpy.data.materials:
        if not mat.node_tree or mat.get("team") or "team" not in mat:
            continue
        nodes = mat.node_tree.nodes
        ramp, bump = nodes.get("Color Ramp"), nodes.get("Bump")
        if not ramp or not bump:
            continue
        dark, light = ramp.color_ramp.elements
        dark.position, light.position = 0.32, 0.69
        name = mat.name.lower()
        timber = any(word in name for word in ("timber", "wood", "plank", "oak", "deck", "cedar"))
        stone = any(word in name for word in ("stone", "slate", "dressed", "mortar", "plaster", "marble"))
        # Give stone a cool split face and timber a honey-coloured heart.
        split = (0.69, 0.76, 0.88) if stone else (0.8, 0.66, 0.55) if timber else (0.79, 0.79, 0.81)
        dark.color = (*(v * k for v, k in zip(dark.color, split)), 1.0)
        bump.inputs["Distance"].default_value = 0.012 if stone else 0.006
        if timber:
            stretch = nodes.new("ShaderNodeVectorMath")
            stretch.operation = "MULTIPLY"
            stretch.inputs[1].default_value = (0.42, 2.8, 3.7)
            mat.node_tree.links.new(nodes["Texture Coordinate"].outputs["Object"], stretch.inputs[0])
            mat.node_tree.links.new(stretch.outputs[0], nodes["Noise Texture"].inputs["Vector"])


def finish(scene):
    scene.view_settings.look = "AgX - High Contrast"
    scene.world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.38
    sun = bpy.data.lights["key"]
    sun.energy, sun.color, sun.angle = 4.9, (1.0, 0.884, 0.728), 0.10
    bpy.data.lights["bounce"].energy = 0.22
    materials()
    # All buildings render at twice output resolution in each dimension.
    scene.eevee.taa_render_samples = 24
    scene.render.image_settings.compression = 12


def gate_lights(run, front, era):
    """Paired entry lamps. A pitched copper cap gives way to enamel and a light bar."""
    metal = kit.paint("lamp housing", (0.095, 0.082, 0.065), metallic=0.46)
    glass = kit.solid_emission("lit panes", (3.6, 1.38, 0.26) if era < 2 else (1.7, 2.2, 2.65))
    cap = kit.paint("lamp crown", ((0.44, 0.21, 0.066), (0.09, 0.22, 0.21), (0.34, 0.37, 0.39))[era], metallic=0.33)
    for u in (-0.255, 0.255):

        def block(width, reach, bottom, top, material):
            run.box((u - width, u + width), (-front - reach, -front - 0.034), (bottom, top), material, bevel=False)

        run.box((u - 0.018, u + 0.018), (-front - 0.093, -front + 0.015), (0.42, 0.47), metal, bevel=False)
        block(0.048, 0.113, 0.46, 0.49, metal)
        block(0.038, 0.103, 0.49, 0.58, glass)
        block(0.057, 0.12, 0.58, 0.612, cap)
        if era != 2:
            block(0.031, 0.10, 0.612, 0.644, metal)
            block(0.013, 0.088, 0.644, 0.672, cap)
