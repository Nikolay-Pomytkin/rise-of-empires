"""Surface treatment for the medieval people and the studio study.

Work in local cloth coordinates. Using the world position for dye noise
would make it slide across an arm or pack on every frame.
"""

import math

import bpy

from kit import MeshBuilder, box, ring, sphere


def _fabric(mat):
    nodes = mat.node_tree.nodes
    links = mat.node_tree.links
    bsdf = nodes.get("Principled BSDF")
    ramp = nodes.get("Color Ramp")
    if not bsdf or not ramp:
        return
    # Dye pools in the coarse weave. Keep most of the contrast in the
    # body of the cloth so it survives reduction to the map projection.
    dye = ramp.inputs["Fac"].links[0].from_node
    dye.inputs["Scale"].default_value = 24
    dye.inputs["Detail"].default_value = 4
    dye.inputs["Roughness"].default_value = .74
    low, high = ramp.color_ramp.elements
    low.position, high.position = .25, .75
    low.color = tuple(v*.69 for v in low.color[:3]) + (1,)
    high.color = tuple(v*.99 for v in high.color[:3]) + (1,)
    bump = nodes["Bump"]
    bump.inputs["Distance"].default_value = .0031
    bump.inputs["Strength"].default_value = .47
    grain = bump.inputs["Height"].links[0].from_node
    grain.inputs["Scale"].default_value = 96
    grain.inputs["Detail"].default_value = 1.5
    # Remap the fine yarn relief into the colour too. This is subtle at
    # portrait resolution and averages away cleanly at map size.
    mix = nodes.new("ShaderNodeMixRGB")
    mix.blend_type = "MULTIPLY"
    mix.inputs[0].default_value = .30
    links.new(ramp.outputs["Color"], mix.inputs[1])
    links.new(grain.outputs["Fac"], mix.inputs[2])
    links.new(mix.outputs["Color"], bsdf.inputs["Base Color"])


def finish(scene, rig, *, grid=False):
    # The control and the measured run share exactly the same lighting.
    scene.world.node_tree.nodes["Background"].inputs["Strength"].default_value = .32
    if grid:
        # A fixed area light would favour the nearest heading. Use the
        # same front fill direction at every cell of the map bake.
        fill = bpy.data.lights.new("Face fill", "SUN")
        fill.energy = 1.1
        fill.use_shadow = False
        lamp = bpy.data.objects.new("Face fill", fill)
        lamp.rotation_euler = (math.radians(78), 0, math.radians(-26))
        scene.collection.objects.link(lamp)
    else:
        bpy.data.lights["Window"].energy = 24
    bpy.data.lights["key"].energy = 4.45
    bpy.data.lights["key"].angle = math.radians(8)
    bpy.data.lights["bounce"].energy = .18
    rim = bpy.data.lights.new("Cool skylight", "SUN")
    rim.energy = 1.7
    rim.use_shadow = not grid
    rim.color = (.62, .75, 1.0)
    rim.angle = math.radians(18)
    source = bpy.data.objects.new("Cool skylight", rim)
    source.rotation_euler = (math.radians(65), 0, math.radians(138))
    scene.collection.objects.link(source)
    woven = {rig.team, rig.trouser, rig.linen, rig.ink}
    for m in bpy.data.materials:
        if m in woven or m.get("team") or m.name.startswith((
            "street_flax", "street_clay", "street_wine", "street_rushes",
            "street_straw", "street_pine", "merchant_frame", "merchant_madder",
        )):
            _fabric(m)


def belt(rig):
    """Raised welts, a keeper and punched eyelets around the waist."""
    trim = MeshBuilder("burnished edges")
    w = rig.WIDTH
    for z in (.75, .789):
        trim.tube([(.012 + .109*w*math.cos(i*math.pi/32), .132*w*math.sin(i*math.pi/32), z)
                   for i in range(65)], .0024, rig.edge, sides=6)
    trim.finish(parent=rig.body)
    box((.011, .016, .062), (.014 + .103*w, .046, .77), rig.edge, rot=(0, 0, .29), parent=rig.body)
    for a in (-.37, -.54, -.71):
        sphere(.004, (.012 + .109*w*math.cos(a), .132*w*math.sin(a), .768), rig.gold, parent=rig.body)


def cargo(rig, m):
    """Keep the existing frame, bind the roll and lash the side items to it."""
    p = rig.pack
    cords = MeshBuilder("pack straps")
    for side in (-1, 1):
        for z in (.053, .175):
            box((.24, .008, .017), (-.145, .15*side, z), m["iron"], parent=p)
        for x in (-.245, -.048):
            for z in (.055, .174):
                sphere(.006, (x, .157*side, z), m["brass"], parent=p)
        ring(.065, .009, (-.13, .145*side, .83), rig.ink,
             rot=(math.pi/2, 0, 0), parent=p)
        cords.tube([(-.13, .144*side, .886), (-.02, .123*side, .934),
                    (0, .123*side, .91), (-.074, .149*side, .785)], .008, rig.ink)
        # The upright pegs have a contrasting bound end.
        for z in (.94, .961, .982):
            ring(.021, .005, (0, .12*side, z), rig.ink, parent=p)
        cords.tube([(-.023, .141*side, .782), (-.111, .19*side, .70),
                    (-.265, .185*side, .391), (-.279, .161*side, .236)], .008, m["rope"])
        cords.tube([(0, .132*side, .64), (-.055, .232*side, .644),
                    (-.105, .236*side, .60)], .007, rig.ink)
    cords.tube([(-.035, .175, .451), (-.04, .203, .385), (-.04, .203, .29)], .005, rig.ink)
    cords.finish(parent=p)
