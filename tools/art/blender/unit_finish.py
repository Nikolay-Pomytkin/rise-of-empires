"""Lighting, materials and secondary motion for the roster at map scale."""

import math

import bpy

import kit


def studio():
    """A low warm bounce under the brim and a cooler sky above it."""
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 24
    scene.cycles.max_bounces = 3
    scene.cycles.use_denoising = True
    scene.world.node_tree.nodes["Background"].inputs["Strength"].default_value = .42
    bpy.data.lights["key"].color = (1., .86, .68)
    bpy.data.lights["key"].angle = math.radians(7)
    scene.view_settings.look = "AgX - High Contrast"


def finish(scene):
    """Deepen folds and recesses. Keep bright trim legible across headings."""
    scene.view_settings.look = "AgX - High Contrast"
    scene.world.node_tree.nodes["Background"].inputs["Strength"].default_value = .39
    bpy.data.lights["key"].color = (1., .895, .76)
    bpy.data.lights["key"].energy = 4.8
    bpy.data.lights["key"].angle = math.radians(7)
    bpy.data.lights["bounce"].energy = .24
    rim = bpy.data.lights.new("North window", "SUN")
    rim.energy = 1.85
    rim.color = (.56, .78, 1.)
    rim.use_shadow = False
    lamp = bpy.data.objects.new(rim.name, rim)
    lamp.rotation_euler = (math.radians(61), 0, math.radians(144))
    scene.collection.objects.link(lamp)
    for mat in bpy.data.materials:
        if mat.node_tree is None:
            continue
        nodes = mat.node_tree.nodes
        ramp = nodes.get("Color Ramp")
        if not ramp or not nodes.get("Bump"):
            continue
        a, b = ramp.color_ramp.elements[0], ramp.color_ramp.elements[-1]
        a.position, b.position = .34, .69
        name = mat.name.lower()
        warm = any(word in name for word in ("timber", "wood", "plank", "oak", "leather", "deck"))
        textile = mat.get("team") or any(word in name for word in ("cloth", "sail", "coat", "tunic"))
        metal = any(word in name for word in ("steel", "iron", "metal", "grey", "plate"))
        a.color = tuple(x*.76 for x in a.color[:3]) + (1.,)
        if warm and not mat.get("team"):
            b.color = (b.color[0]*1.08, b.color[1]*.91, b.color[2]*.74, 1.)
        elif metal and not mat.get("team"):
            b.color = (b.color[0]*.76, b.color[1]*.95, b.color[2]*1.15, 1.)
        nodes["Bump"].inputs["Distance"].default_value = .004 if textile else .008
        if textile:
            nodes["Noise Texture"].inputs["Scale"].default_value = 21
        elif warm:
            # Local-space grain runs along decks, axles and rails.
            noise = nodes["Noise Texture"]
            stretch = nodes.new("ShaderNodeVectorMath")
            stretch.operation = "MULTIPLY"
            stretch.inputs[1].default_value = (.29, 2.2, 2.65)
            mat.node_tree.links.new(noise.inputs["Vector"].links[0].from_socket, stretch.inputs[0])
            mat.node_tree.links.new(stretch.outputs[0], noise.inputs["Vector"])


class Swell:
    """Broken crests run aft while the vessel rolls through a slower swell."""

    def __init__(self, rig, key):
        self.rig = rig
        self.length, self.beam = ((1.42, .54) if key.startswith("fishing") else
                                  (2.78, .77) if key.startswith("heavy") else (2.1, .65))
        # Thin the rigid white waterline on every hull. Keep a translucent
        # contact under the animated crests, broken by object-space noise.
        for mat in bpy.data.materials:
            if "foam" not in mat.name.lower() or mat.node_tree is None:
                continue
            tree = mat.node_tree
            surface = tree.nodes.get("Principled BSDF")
            if surface is None or surface.inputs["Alpha"].is_linked:
                continue
            noise = tree.nodes.new("ShaderNodeTexNoise")
            noise.inputs["Scale"].default_value = 14
            tree.links.new(tree.nodes.new("ShaderNodeTexCoord").outputs["Object"], noise.inputs[0])
            coverage = tree.nodes.new("ShaderNodeMapRange")
            coverage.inputs["From Min"].default_value = .42
            coverage.inputs["From Max"].default_value = .66
            coverage.inputs["To Max"].default_value = .58
            tree.links.new(noise.outputs["Fac"], coverage.inputs[0])
            tree.links.new(coverage.outputs[0], surface.inputs["Alpha"])
        self.crests = []
        for side in (-1, 1):
            for i in range(5):
                mat = kit.paint("sea lace", (.84, .96, 1.), (.34, .65, .64)) if i % 2 == 0 else kit.paint(
                    "sea jade", (.29, .62, .59), (.09, .31, .36))
                mesh = kit.MeshBuilder("broken crest")
                for j in range(2):
                    def point(k):
                        u = (k + 5*j) / 9
                        return (-.16*u, side*.033*u*u, .006 + .007*math.sin(math.pi*u))
                    mesh.tube([point(k) for k in range(5)], .012 if not j else .009, mat,
                              radius_end=.003, sides=5)
                self.crests.append((side, i, mesh.finish(parent=rig.root)))

    def pose(self, anim, t):
        self.rig.pose(anim, t)
        # Keep foam at the water plane, independent of the hull.
        f = self.rig.float
        phase = math.tau*t
        f.rotation_euler.x += .023 * math.sin(phase + .34)
        f.rotation_euler.y += .012 * math.cos(phase + .62)
        f.location.z += .009 * math.sin(2*phase - .85)
        for side, i, obj in self.crests:
            obj.hide_render = anim != "sail"
            u = (t + (i + .24*side)/5) % 1
            strength = math.sin(math.pi*u)
            obj.location = (self.length*(.42 - .97*u),
                            side*self.beam*(.34 + .5*u + .078*math.sin(i*7.3)), .004)
            obj.scale = (strength*self.length*.53, strength*.72, strength*.72)


class Road:
    """Two staggered trails of ochre gravel kicked up under moving wheels."""

    def __init__(self, rig):
        self.rig = rig
        self.grit = []
        chalk = kit.paint("road chalk", (.61, .46, .29), (.38, .235, .11))
        for i in range(10):
            chip = kit.sphere(.022, (0, 0, 0), chalk, subdiv=1, parent=rig.root)
            self.grit.append(chip)

    def pose(self, anim, t):
        self.rig.pose(anim, t)
        for mark in getattr(self.rig, "road_marks", ()):
            mark.hide_render = anim != "walk"
        for i, chip in enumerate(self.grit):
            chip.hide_render = anim != "walk"
            u = (t + i*.38197) % 1.
            arc = math.sin(math.pi*u)
            side = 1 if i % 2 else -1
            chip.location = (-.38 - .44*u, side*(.30 + .12*u + .04*math.sin(i)),
                             .009 + arc*(.05 + .024*math.cos(i*4)))
            chip.scale = (arc*1.6, arc*.93, arc*.63)
