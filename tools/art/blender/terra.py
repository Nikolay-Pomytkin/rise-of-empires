"""Realistic mountain peaks: dense rock meshes shaped by layered noise, under
a rock material per biome.

The peaks keep the game's layouts (`models._MOUNTAINS` and friends: each
peak fills a 2x2-tile diamond so neighbours join into a range). Each crag is
a ring-and-column mesh narrowing to its tip, pushed in and out by fractal
noise and cut by ridged gullies, then shaded smooth. The material decides
the biome:

- temperate: grey granite with grassy feet and snow only on high summits;
- winter: the same rock under snow wherever the slope lets it lie;
- desert: banded sandstone in warm reds and ochres, no snow.
"""

import math
import random

import bmesh
import bpy
from mathutils import Vector, noise

import kit
import models

ROCK = {
    "temperate": ((0.36, 0.34, 0.31), (0.08, 0.075, 0.07)),
    "winter": ((0.32, 0.32, 0.33), (0.07, 0.07, 0.08)),
    "desert": ((0.6, 0.34, 0.19), (0.24, 0.11, 0.06)),
}
# The scree and earth round a mountain's foot: (colour, darker tone).
SCREE = {
    "temperate": ((0.25, 0.23, 0.19), (0.16, 0.15, 0.12)),
    "winter": ((0.38, 0.4, 0.42), (0.24, 0.25, 0.27)),
    "desert": ((0.45, 0.29, 0.17), (0.32, 0.2, 0.12)),
}
# Snow from this height up (world units), or never.
SNOW_LINE = {"temperate": 3.1, "winter": 2.1, "desert": None}
# A peak node is three tiles across; the layouts in models are for two.
SCALE = 1.5


def rock_material(biome):
    name = f"rock_{biome}"
    mat = bpy.data.materials.get(name)
    if mat:
        return mat
    light, dark = ROCK[biome]
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    nodes, links = nt.nodes, nt.links
    bsdf = nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = 0.9

    coord = nodes.new("ShaderNodeTexCoord")
    geo = nodes.new("ShaderNodeNewGeometry")
    pos = nodes.new("ShaderNodeSeparateXYZ")
    links.new(geo.outputs["Position"], pos.inputs["Vector"])
    nrm = nodes.new("ShaderNodeSeparateXYZ")
    links.new(geo.outputs["Normal"], nrm.inputs["Vector"])

    # Rock colour: broad patches and fine grain.
    patches = nodes.new("ShaderNodeTexNoise")
    patches.inputs["Scale"].default_value = 3.0
    patches.inputs["Detail"].default_value = 8.0
    patches.inputs["Roughness"].default_value = 0.6
    links.new(coord.outputs["Object"], patches.inputs["Vector"])
    ramp = nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].position = 0.38
    ramp.color_ramp.elements[0].color = (*dark, 1.0)
    ramp.color_ramp.elements[1].position = 0.62
    ramp.color_ramp.elements[1].color = (*light, 1.0)
    links.new(patches.outputs["Fac"], ramp.inputs["Fac"])
    color = ramp.outputs["Color"]

    if biome == "desert":
        # Horizontal strata, slightly wavy.
        warp = nodes.new("ShaderNodeTexNoise")
        warp.inputs["Scale"].default_value = 1.5
        links.new(coord.outputs["Object"], warp.inputs["Vector"])
        bands = nodes.new("ShaderNodeTexWave")
        bands.wave_type = "BANDS"
        bands.bands_direction = "Z"
        bands.inputs["Scale"].default_value = 1.1
        bands.inputs["Distortion"].default_value = 5.0
        bands.inputs["Detail"].default_value = 4.0
        links.new(coord.outputs["Object"], bands.inputs["Vector"])
        strata = nodes.new("ShaderNodeValToRGB")
        strata.color_ramp.elements[0].color = (0.45, 0.22, 0.12, 1.0)
        strata.color_ramp.elements[1].color = (0.78, 0.55, 0.32, 1.0)
        links.new(bands.outputs["Fac"], strata.inputs["Fac"])
        mix = nodes.new("ShaderNodeMix")
        mix.data_type = "RGBA"
        mix.blend_type = "OVERLAY"
        mix.inputs["Factor"].default_value = 0.5
        links.new(color, mix.inputs["A"])
        links.new(strata.outputs["Color"], mix.inputs["B"])
        color = mix.outputs["Result"]

    line = SNOW_LINE[biome]
    if line is not None:
        # Snow lies above the line where the slope is gentle enough, ragged
        # with noise.
        height = nodes.new("ShaderNodeMapRange")
        height.inputs["From Min"].default_value = line - 0.3
        height.inputs["From Max"].default_value = line + 0.3
        links.new(pos.outputs["Z"], height.inputs["Value"])
        slope = nodes.new("ShaderNodeMapRange")
        slope.inputs["From Min"].default_value = -0.15
        slope.inputs["From Max"].default_value = 0.3
        links.new(nrm.outputs["Z"], slope.inputs["Value"])
        ragged = nodes.new("ShaderNodeTexNoise")
        # Fine, so the snow's edge is ragged without leaving big blotches.
        ragged.inputs["Scale"].default_value = 16.0
        ragged.inputs["Detail"].default_value = 5.0
        links.new(coord.outputs["Object"], ragged.inputs["Vector"])
        both = nodes.new("ShaderNodeMath")
        both.operation = "MULTIPLY"
        links.new(height.outputs["Result"], both.inputs[0])
        links.new(slope.outputs["Result"], both.inputs[1])
        weak = nodes.new("ShaderNodeMath")
        weak.operation = "MULTIPLY"
        weak.inputs[1].default_value = 0.5
        links.new(ragged.outputs["Fac"], weak.inputs[0])
        rough = nodes.new("ShaderNodeMath")
        rough.operation = "ADD"
        links.new(both.outputs[0], rough.inputs[0])
        links.new(weak.outputs[0], rough.inputs[1])
        cover = nodes.new("ShaderNodeMapRange")
        cover.inputs["From Min"].default_value = 0.5
        cover.inputs["From Max"].default_value = 0.7
        links.new(rough.outputs[0], cover.inputs["Value"])
        mix = nodes.new("ShaderNodeMix")
        mix.data_type = "RGBA"
        mix.inputs["B"].default_value = (0.86, 0.89, 0.94, 1.0)
        links.new(cover.outputs["Result"], mix.inputs["Factor"])
        links.new(color, mix.inputs["A"])
        color = mix.outputs["Result"]

    links.new(color, bsdf.inputs["Base Color"])
    # Fractures (Voronoi edges on noise-warped coordinates, so they wander)
    # and grain, as relief only.
    warp = nodes.new("ShaderNodeTexNoise")
    warp.inputs["Scale"].default_value = 4.0
    links.new(coord.outputs["Object"], warp.inputs["Vector"])
    warped = nodes.new("ShaderNodeMix")
    warped.data_type = "VECTOR"
    warped.inputs["Factor"].default_value = 0.35
    links.new(coord.outputs["Object"], warped.inputs["A"])
    links.new(warp.outputs["Color"], warped.inputs["B"])
    cracks = nodes.new("ShaderNodeTexVoronoi")
    cracks.feature = "DISTANCE_TO_EDGE"
    cracks.inputs["Scale"].default_value = 6.0
    links.new(warped.outputs["Result"], cracks.inputs["Vector"])
    grain = nodes.new("ShaderNodeTexNoise")
    grain.inputs["Scale"].default_value = 40.0
    grain.inputs["Detail"].default_value = 4.0
    links.new(coord.outputs["Object"], grain.inputs["Vector"])
    height_sum = nodes.new("ShaderNodeMath")
    height_sum.operation = "ADD"
    links.new(cracks.outputs["Distance"], height_sum.inputs[0])
    links.new(grain.outputs["Fac"], height_sum.inputs[1])
    bump = nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = 0.6
    bump.inputs["Distance"].default_value = 0.05
    links.new(height_sum.outputs[0], bump.inputs["Height"])
    links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])
    mat["team"] = 0
    return mat


def rock(base_r, height, loc, mat, seed=0, profile=1.0, lean=(0.0, 0.0), sides=48, rings=28):
    """A crag: rings narrowing to a tip, displaced by fractal noise and cut
    by ridged gullies, shaded smooth. Its base sits on Z = 0."""
    rng = random.Random(seed)
    offset = Vector((rng.uniform(0, 100), rng.uniform(0, 100), rng.uniform(0, 100)))
    bm = bmesh.new()
    grid = []
    for k in range(rings + 1):
        t = k / rings
        r_ring = base_r * (1.0 - t) ** profile
        cx, cy = lean[0] * t**1.5, lean[1] * t**1.5
        row = []
        for i in range(sides):
            a = math.tau * i / sides
            d = Vector((math.cos(a), math.sin(a), 0.0))
            p = Vector((d.x * base_r, d.y * base_r, t * height)) * 0.9 + offset
            bulge = noise.fractal(p * 1.1, 0.6, 2.1, 4)  # about -1..1
            detail = noise.fractal(p * 3.5, 0.7, 2.0, 3)
            gully = noise.ridged_multi_fractal(p * Vector((2.2, 2.2, 0.7)), 0.8, 2.0, 3, 0.9, 2.0)
            rr = r_ring * (1.0 + 0.2 * bulge + 0.04 * detail - 0.08 * gully)
            z = t * height + (0.04 * height * noise.noise(p * 2.0) if 0 < k < rings else 0.0)
            row.append(bm.verts.new((cx + d.x * rr, cy + d.y * rr, max(z, 0.0))))
        grid.append(row)
    for k in range(rings):
        for i in range(sides):
            j = (i + 1) % sides
            bm.faces.new((grid[k][i], grid[k][j], grid[k + 1][j], grid[k + 1][i]))
    bm.faces.new(list(reversed(grid[0])))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    mesh = bpy.data.meshes.new("rock")
    bm.to_mesh(mesh)
    bm.free()
    for poly in mesh.polygons:
        poly.use_smooth = True
    obj = bpy.data.objects.new("rock", mesh)
    obj.location = loc
    bpy.context.scene.collection.objects.link(obj)
    obj.data.materials.append(mat)
    return obj


def boulder(r, loc, mat, seed):
    obj = kit.sphere(r, loc, mat, scale=(1.0, 0.9, 0.7), subdiv=3)
    kit.lumpy(obj, strength=0.3 * r, size=0.5 * r, seed=seed)
    return obj


def mountain(variant, biome="temperate"):
    """Peak `variant` (0, 1 or 2) in a biome's rock."""
    mat = rock_material(biome)
    rng = random.Random(500 + variant)
    crags = models._MOUNTAINS[variant] + models._MOUNTAIN_SPURS[variant] + models._MOUNTAIN_CORNERS
    for i, (x, y, r, h, profile, lean, _snow) in enumerate(crags):
        big = h > 1.5
        x, y, r = x * SCALE, y * SCALE, r * SCALE
        # Rounded massifs rather than spires: broad and domed (a profile
        # under 1 bulges out before it closes over the top), and tall
        # enough to stand over a town center.
        # The lesser crags gain the most, so a peak keeps several heads.
        rock(
            r,
            min(0.9 * h + 0.55, 4.0),
            (x, y, 0),
            mat,
            seed=200 + variant * 20 + i,
            profile=min(profile, 1.0) * 0.55,
            lean=(lean[0] * 0.4, lean[1] * 0.4),
            sides=48 if big else 28,
            rings=28 if big else 12,
        )
    # Scree and bare earth round the foot, fading into the terrain.
    apron = kit.paint(f"scree_{biome}", *SCREE[biome], scale=9)
    kit.fading_pad(2.3, 2.3, apron, fade=0.9, opacity=0.9, round_=True, name="scree")
    # Boulders and scree around the foot.
    for k in range(20):
        a = rng.uniform(0, math.tau)
        d = rng.uniform(0.75, 1.05) * SCALE
        boulder(rng.uniform(0.07, 0.18), (d * math.cos(a), d * math.sin(a), 0.03), mat, seed=900 + variant * 50 + k)
