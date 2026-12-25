"""Shared Blender helpers for the Rise of Empires art pipeline.

Camera, lighting, painterly materials, primitive builders, and framing math.
Runs inside Blender (bpy). See tools/art/README.md.

Coordinate convention: Blender X = sim grid x, Blender Y = sim grid z,
Blender Z = up. One Blender unit = one sim grid tile.
"""

import math

import bpy
from mathutils import Euler, Vector

# Screen projection of one grid step, in world pixels (client/src/iso.rs).
TILE_W = 64.0
TILE_H = 32.0

# Camera: 2:1 dimetric. Pitch 60 deg from vertical (30 deg elevation) gives
# tiles twice as wide as tall; yaw -45 deg looks toward +X +Y.
CAM_ROT = Euler((math.radians(60.0), 0.0, math.radians(-45.0)))
CAM_RIGHT = CAM_ROT.to_matrix() @ Vector((1.0, 0.0, 0.0))
CAM_UP = CAM_ROT.to_matrix() @ Vector((0.0, 1.0, 0.0))
CAM_FWD = CAM_ROT.to_matrix() @ Vector((0.0, 0.0, -1.0))

# One grid step along X moves TILE_W / 2 px right; that step is cos(45 deg)
# long in the image plane, so image-plane units -> world px is:
PX_PER_UNIT = (TILE_W / 2.0) / math.cos(math.radians(45.0))

# The sun: tilted this far from straight down (so about 56 degrees above the
# horizon, late morning) and turned to light the scene from the upper left
# of the screen. Shadows fall the other way, about two thirds as long as
# things are tall.
SUN_TILT = math.radians(34.0)
SUN_TURN = math.radians(-100.0)
SUN_ROT = Euler((SUN_TILT, 0.0, SUN_TURN))
# Where the sunlight travels, and so how far a point's shadow lands from its
# foot per unit of height, along the ground.
SUN_DIR = SUN_ROT.to_matrix() @ Vector((0.0, 0.0, -1.0))
SHADOW_PER_HEIGHT = Vector((SUN_DIR.x / -SUN_DIR.z, SUN_DIR.y / -SUN_DIR.z, 0.0))


def reset_scene(size_px=(256, 256)):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    _materials.clear()  # the reset deleted every material
    scene = bpy.context.scene
    scene.render.engine = "BLENDER_EEVEE"
    scene.render.film_transparent = True
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA"
    scene.render.resolution_percentage = 100
    scene.render.resolution_x, scene.render.resolution_y = size_px
    # Filmic tone mapping: highlights roll off instead of clipping, as in a
    # photograph.
    for transform in ("AgX", "Filmic", "Standard"):
        try:
            scene.view_settings.view_transform = transform
            break
        except TypeError:
            continue
    scene.view_settings.look = "AgX - Medium High Contrast" if scene.view_settings.view_transform == "AgX" else "None"
    scene.eevee.taa_render_samples = 64
    scene.eevee.use_shadows = True
    # Soft occlusion and bounce light in corners and under eaves, which give
    # small forms depth. Screen-space, so it costs little.
    eevee = scene.eevee
    for name, value in (
        ("use_raytracing", True),
        ("ray_tracing_method", "SCREEN"),
        ("use_fast_gi", True),
        ("fast_gi_method", "GLOBAL_ILLUMINATION"),
        ("fast_gi_distance", 0.6),
        ("shadow_resolution_scale", 1.0),
    ):
        if hasattr(eevee, name):
            try:
                setattr(eevee, name, value)
            except (TypeError, ValueError):
                pass
    _setup_world(scene)
    _setup_lights(scene)
    _setup_camera(scene)
    return scene


def _setup_world(scene):
    world = bpy.data.worlds.new("atlas_world")
    scene.world = world
    world.use_nodes = True
    bg = world.node_tree.nodes["Background"]
    # Daylight sky: a soft, slightly blue fill from every side.
    bg.inputs["Color"].default_value = (0.56, 0.64, 0.78, 1.0)
    bg.inputs["Strength"].default_value = 0.75


def _setup_lights(scene):
    # The sun, from the upper left of the screen: near-white daylight with a
    # small disc, so shadows are crisp near their caster and soften away
    # from it.
    key = bpy.data.lights.new("key", "SUN")
    key.energy = 4.2
    key.color = (1.0, 0.95, 0.88)
    key.angle = math.radians(3.0)
    key_obj = bpy.data.objects.new("key", key)
    key_obj.rotation_euler = SUN_ROT
    scene.collection.objects.link(key_obj)

    # Light bounced off the sunlit ground, from below on the sun's side.
    bounce = bpy.data.lights.new("bounce", "SUN")
    bounce.energy = 0.3
    bounce.color = (0.9, 0.84, 0.72)
    bounce.use_shadow = False
    bounce_obj = bpy.data.objects.new("bounce", bounce)
    bounce_obj.rotation_euler = Euler((math.radians(150.0), 0.0, SUN_TURN))
    scene.collection.objects.link(bounce_obj)


def _setup_camera(scene):
    cam = bpy.data.cameras.new("iso")
    cam.type = "ORTHO"
    cam.clip_start = 0.1
    cam.clip_end = 200.0
    obj = bpy.data.objects.new("iso", cam)
    obj.rotation_euler = CAM_ROT
    scene.collection.objects.link(obj)
    scene.camera = obj


def frame_bounds(scene, lo, hi, supersample, density, pad_px=6):
    """Fit the camera to the world-space box lo..hi.

    Returns the anchor: pixel position of the world origin in the final
    (post-downsample) image, measured from the left and from the bottom.
    """
    corners = [
        Vector((x, y, z)) for x in (lo[0], hi[0]) for y in (lo[1], hi[1]) for z in (lo[2], hi[2])
    ]
    # Room for the shadows the sun casts on the ground.
    corners += [Vector((c.x, c.y, 0.0)) + SHADOW_PER_HEIGHT * c.z for c in corners if c.z > 0]
    rs = [c.dot(CAM_RIGHT) for c in corners]
    us = [c.dot(CAM_UP) for c in corners]
    scale = PX_PER_UNIT * density * supersample
    pad = pad_px * supersample
    # Round to whole final pixels so frames stay aligned after downsampling.
    width = int(math.ceil(((max(rs) - min(rs)) * scale + 2 * pad) / supersample)) * supersample
    height = int(math.ceil(((max(us) - min(us)) * scale + 2 * pad) / supersample)) * supersample
    scene.render.resolution_x, scene.render.resolution_y = width, height

    r_lo = min(rs) - pad / scale
    u_lo = min(us) - pad / scale
    r_mid = r_lo + width / scale / 2.0
    u_mid = u_lo + height / scale / 2.0
    cam = scene.camera
    cam.data.ortho_scale = max(width, height) / scale
    cam.location = CAM_RIGHT * r_mid + CAM_UP * u_mid - CAM_FWD * 60.0

    anchor_x = (0.0 - r_lo) * scale / supersample
    anchor_y = (0.0 - u_lo) * scale / supersample
    return (round(anchor_x, 2), round(anchor_y, 2)), (width // supersample, height // supersample)


def frame_portrait(scene, target, size, azimuth, elevation, px, lens=85.0):
    """Point a perspective camera at `target` for a square HUD portrait.

    `size` is the world-space height (and width) framed at the target;
    `azimuth` and `elevation` (degrees) place the camera around it. An azimuth
    of 225 looks from the same side as the game camera, so the key light
    falls the same way as on the map sprites.
    """
    scene.render.resolution_x = scene.render.resolution_y = px
    cam = scene.camera
    cam.data.type = "PERSP"
    cam.data.lens = lens
    cam.data.sensor_width = 36.0
    fov = 2.0 * math.atan(18.0 / lens)
    dist = (size / 2.0) / math.tan(fov / 2.0)
    az, el = math.radians(azimuth), math.radians(elevation)
    offset = Vector((math.cos(el) * math.cos(az), math.cos(el) * math.sin(az), math.sin(el))) * dist
    cam.location = Vector(target) + offset
    cam.rotation_euler = (-offset).to_track_quat("-Z", "Y").to_euler()


# -----------------------------------------------------------------------------
# Materials
# -----------------------------------------------------------------------------

_materials = {}


def paint(name, base, shade=None, scale=6.0, roughness=0.85, team=False, metallic=0.0):
    """A material: `base` colour varied by soft noise part of the way toward
    `shade` (weathering, grain, uneven dye), with a fine bump for its surface.

    Team materials are painted neutral grey; post-processing tints them
    using the mask pass.
    """
    key = (name, team)
    if key in _materials:
        return _materials[key]
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nodes = mat.node_tree.nodes
    links = mat.node_tree.links
    bsdf = nodes["Principled BSDF"]
    bsdf.inputs["Roughness"].default_value = roughness
    bsdf.inputs["Metallic"].default_value = metallic
    if team:
        base, shade = (0.78, 0.78, 0.78), (0.6, 0.6, 0.6)
    shade = shade or tuple(c * 0.7 for c in base)
    # Real surfaces vary less than painted ones: only part of the way to the
    # shade tone.
    shade = tuple(b + (s - b) * 0.55 for b, s in zip(base, shade))

    coord = nodes.new("ShaderNodeTexCoord")
    noise = nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = scale
    noise.inputs["Detail"].default_value = 3.0
    noise.inputs["Roughness"].default_value = 0.55
    ramp = nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.interpolation = "LINEAR"
    ramp.color_ramp.elements[0].position = 0.2
    ramp.color_ramp.elements[0].color = (*shade, 1.0)
    ramp.color_ramp.elements[1].position = 0.85
    ramp.color_ramp.elements[1].color = (*base, 1.0)
    links.new(coord.outputs["Object"], noise.inputs["Vector"])
    links.new(noise.outputs["Fac"], ramp.inputs["Fac"])
    links.new(ramp.outputs["Color"], bsdf.inputs["Base Color"])

    # Fine surface relief (grain, chisel marks, weave) so close-up surfaces
    # read as made of something.
    grain = nodes.new("ShaderNodeTexNoise")
    grain.inputs["Scale"].default_value = scale * 9.0
    grain.inputs["Detail"].default_value = 4.0
    grain.inputs["Roughness"].default_value = 0.6
    bump = nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = 0.22
    bump.inputs["Distance"].default_value = 0.02
    links.new(coord.outputs["Object"], grain.inputs["Vector"])
    links.new(grain.outputs["Fac"], bump.inputs["Height"])
    links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])

    mat["team"] = 1 if team else 0
    _materials[key] = mat
    return mat


def solid_emission(name, color):
    mat = bpy.data.materials.get(name) or bpy.data.materials.new(name)
    mat.use_nodes = True
    nodes = mat.node_tree.nodes
    nodes.clear()
    out = nodes.new("ShaderNodeOutputMaterial")
    emit = nodes.new("ShaderNodeEmission")
    emit.inputs["Color"].default_value = (*color, 1.0)
    emit.inputs["Strength"].default_value = 1.0
    mat.node_tree.links.new(emit.outputs["Emission"], out.inputs["Surface"])
    return mat


def holdout(name="holdout"):
    """A material that cuts its pixels out of the render (alpha 0). A plane
    of it at the water line hides whatever dips below the surface, such as
    oar blades and the bottom of a hull, while the game draws the water."""
    mat = bpy.data.materials.get(name) or bpy.data.materials.new(name)
    mat.use_nodes = True
    nodes = mat.node_tree.nodes
    nodes.clear()
    out = nodes.new("ShaderNodeOutputMaterial")
    cut = nodes.new("ShaderNodeHoldout")
    mat.node_tree.links.new(cut.outputs[0], out.inputs["Surface"])
    return mat


# -----------------------------------------------------------------------------
# Primitive builders (all return the new object)
# -----------------------------------------------------------------------------


def _finish(obj, mat, parent=None, smooth=False):
    obj.data.materials.append(mat)
    if smooth:
        for poly in obj.data.polygons:
            poly.use_smooth = True
    if parent is not None:
        obj.parent = parent
    return obj


def box(size, loc, mat, rot=(0, 0, 0), parent=None, bevel=True):
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=loc, rotation=rot)
    obj = bpy.context.active_object
    obj.scale = size
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    if bevel:
        bevel_edges(obj, min(size) * 0.18)
    return _finish(obj, mat, parent)


def bevel_edges(obj, width, cap=0.018):
    """Round off hard edges a little so they catch the light (at most `cap`
    tiles, and never more than `width`)."""
    width = min(width, cap)
    if width <= 0.0015:
        return
    mod = obj.modifiers.new("bevel", "BEVEL")
    mod.width = width
    mod.segments = 2
    mod.limit_method = "ANGLE"


def cylinder(radius, depth, loc, mat, verts=12, radius_top=None, rot=(0, 0, 0), parent=None, smooth=True):
    if radius_top is None:
        bpy.ops.mesh.primitive_cylinder_add(
            vertices=verts, radius=radius, depth=depth, location=loc, rotation=rot
        )
    else:
        bpy.ops.mesh.primitive_cone_add(
            vertices=verts, radius1=radius, radius2=radius_top, depth=depth, location=loc, rotation=rot
        )
    return _finish(bpy.context.active_object, mat, parent, smooth)


def ring(major, minor, loc, mat, rot=(0, 0, 0), parent=None, segments=24):
    """Torus lying flat (axis along Z) unless rotated: crowns, bands, collars."""
    bpy.ops.mesh.primitive_torus_add(
        major_radius=major,
        minor_radius=minor,
        major_segments=segments,
        minor_segments=8,
        location=loc,
        rotation=rot,
    )
    return _finish(bpy.context.active_object, mat, parent, smooth=True)


def sphere(radius, loc, mat, scale=(1, 1, 1), subdiv=2, parent=None, smooth=True):
    bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=subdiv, radius=radius, location=loc)
    obj = bpy.context.active_object
    obj.scale = scale
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    return _finish(obj, mat, parent, smooth)


def lumpy(obj, strength=0.12, size=0.4, seed=0):
    """Displace a mesh with cloud noise for organic, hand-made shapes."""
    tex = bpy.data.textures.new(f"lump{seed}", "CLOUDS")
    # Vary the noise scale per seed so neighbouring blobs don't match.
    tex.noise_scale = size * (1.0 + 0.13 * (seed % 5))
    mod = obj.modifiers.new("lump", "DISPLACE")
    mod.texture = tex
    mod.strength = strength
    mod.texture_coords = "GLOBAL"
    return obj


def crag(
    base_r,
    height,
    loc,
    mats,
    seed=0,
    sides=10,
    rings=6,
    profile=1.0,
    lean=(0.0, 0.0),
    snow=1.0,
    gullies=3,
    parent=None,
):
    """Faceted rock spire: jittered rings narrowing to a tip, flat shaded.

    `mats` is (stone, slate, crevice, snow): faces mix stone and slate in
    patches, a few vertex columns are pushed in as dark gullies, and faces
    above `snow` (fraction of the height, ragged per column) take the snow
    material. `profile` > 1 gives a spiky concave peak, < 1 a rounded massif.
    The base ring sits on Z = 0 so nothing shows below the ground.
    """
    import random

    import bmesh

    stone, slate, crevice, snow_mat = range(4)
    rng = random.Random(seed)
    phase = rng.uniform(0.0, 2.0 * math.pi)
    step = 2.0 * math.pi / sides
    gully = set(rng.sample(range(sides), gullies))
    col_snow = [snow + rng.uniform(-0.08, 0.08) for _ in range(sides)]

    mesh = bpy.data.meshes.new("crag")
    bm = bmesh.new()
    grid = []
    for k in range(rings):
        t = k / rings
        if k > 0:
            t += rng.uniform(-0.25, 0.25) / rings
        r_ring = base_r * (1.0 - t) ** profile
        cx, cy = lean[0] * t**1.5, lean[1] * t**1.5
        ring_verts = []
        for i in range(sides):
            a = phase + step * i + rng.uniform(-0.25, 0.25) * step
            rr = r_ring * rng.uniform(0.82, 1.12)
            z = 0.0
            if k > 0:
                if i in gully:
                    rr *= 0.62
                z = height * (t + rng.uniform(-0.04, 0.04))
            ring_verts.append(bm.verts.new((cx + rr * math.cos(a), cy + rr * math.sin(a), z)))
        grid.append(ring_verts)
    tip = bm.verts.new(
        (lean[0] + rng.uniform(-0.04, 0.04) * base_r, lean[1] + rng.uniform(-0.04, 0.04) * base_r, height)
    )

    for k in range(rings - 1):
        t_mid = (k + 0.5) / rings
        for i in range(sides):
            j = (i + 1) % sides
            a0, a1, b0, b1 = grid[k][i], grid[k][j], grid[k + 1][i], grid[k + 1][j]
            patch = slate if rng.random() < 0.45 else stone
            for face_verts, col in (((a0, a1, b1), j), ((a0, b1, b0), i)):
                face = bm.faces.new(face_verts)
                if t_mid >= col_snow[col]:
                    face.material_index = snow_mat
                elif col in gully:
                    face.material_index = crevice
                else:
                    face.material_index = patch
    for i in range(sides):
        j = (i + 1) % sides
        face = bm.faces.new((grid[-1][i], grid[-1][j], tip))
        face.material_index = snow_mat if snow < 1.0 else (crevice if i in gully else stone)
    bm.faces.new(list(reversed(grid[0])))
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    bm.to_mesh(mesh)
    bm.free()

    obj = bpy.data.objects.new("crag", mesh)
    obj.location = loc
    bpy.context.scene.collection.objects.link(obj)
    for mat in mats:
        obj.data.materials.append(mat)
    if parent is not None:
        obj.parent = parent
    return obj


def roof_hip(width, depth, height, loc, mat, overhang=0.15, ridge=0.35, parent=None):
    """Hipped roof: a frustum whose top is a short ridge."""
    import bmesh

    w, d = width / 2 + overhang, depth / 2 + overhang
    r = ridge / 2
    mesh = bpy.data.meshes.new("roof")
    bm = bmesh.new()
    base = [bm.verts.new(v) for v in [(-w, -d, 0), (w, -d, 0), (w, d, 0), (-w, d, 0)]]
    # The ridge runs along the longer side.
    if depth > width:
        top = [bm.verts.new(v) for v in [(0, -r, height), (0, r, height)]]
        bm.faces.new([base[0], base[1], top[0]])
        bm.faces.new([base[1], base[2], top[1], top[0]])
        bm.faces.new([base[2], base[3], top[1]])
        bm.faces.new([base[3], base[0], top[0], top[1]])
    else:
        top = [bm.verts.new(v) for v in [(-r, 0, height), (r, 0, height)]]
        bm.faces.new([base[0], base[1], top[1], top[0]])
        bm.faces.new([base[1], base[2], top[1]])
        bm.faces.new([base[2], base[3], top[0], top[1]])
        bm.faces.new([base[3], base[0], top[0]])
    bm.faces.new(list(reversed(base)))
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new("roof", mesh)
    obj.location = loc
    bpy.context.scene.collection.objects.link(obj)
    return _finish(obj, mat, parent)


def roof_gable(width, depth, height, loc, mat, overhang=0.12, parent=None):
    """Gabled roof with the ridge along X."""
    import bmesh

    w, d = width / 2 + overhang, depth / 2 + overhang
    mesh = bpy.data.meshes.new("gable")
    bm = bmesh.new()
    v = [bm.verts.new(p) for p in [(-w, -d, 0), (w, -d, 0), (w, d, 0), (-w, d, 0), (-w, 0, height), (w, 0, height)]]
    bm.faces.new([v[0], v[1], v[5], v[4]])
    bm.faces.new([v[2], v[3], v[4], v[5]])
    bm.faces.new([v[0], v[4], v[3]])
    bm.faces.new([v[1], v[2], v[5]])
    bm.faces.new([v[3], v[2], v[1], v[0]])
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new("gable", mesh)
    obj.location = loc
    bpy.context.scene.collection.objects.link(obj)
    return _finish(obj, mat, parent)


def roof_pagoda(width, depth, height, loc, mat, overhang=0.25, flare=0.18, ridge=0.3, parent=None):
    """East Asian hip roof: the eave corners sweep up by `flare` above the
    middle of each eave, and a short ridge runs along X."""
    import bmesh

    w, d = width / 2 + overhang, depth / 2 + overhang
    r = min(ridge, w * 0.8)
    mesh = bpy.data.meshes.new("pagoda_roof")
    bm = bmesh.new()
    V = bm.verts.new
    corners = [V((-w, -d, flare)), V((w, -d, flare)), V((w, d, flare)), V((-w, d, flare))]
    mids = [V((0, -d, 0)), V((w, 0, 0)), V((0, d, 0)), V((-w, 0, 0))]
    left, right = V((-r, 0, height)), V((r, 0, height))
    # Front and back: two triangles from the corners to the eave middle, and
    # a triangle up to the ridge.
    for c0, mid, c1, a, b in (
        (corners[0], mids[0], corners[1], left, right),
        (corners[2], mids[2], corners[3], right, left),
    ):
        bm.faces.new([c0, mid, a])
        bm.faces.new([mid, c1, b])
        bm.faces.new([mid, b, a])
    # Ends: hips up to the ridge ends.
    bm.faces.new([corners[1], mids[1], right])
    bm.faces.new([mids[1], corners[2], right])
    bm.faces.new([corners[3], mids[3], left])
    bm.faces.new([mids[3], corners[0], left])
    bm.normal_update()
    bm.to_mesh(mesh)
    bm.free()
    obj = bpy.data.objects.new("pagoda_roof", mesh)
    obj.location = loc
    bpy.context.scene.collection.objects.link(obj)
    return _finish(obj, mat, parent)


def empty(name, loc=(0, 0, 0), parent=None):
    obj = bpy.data.objects.new(name, None)
    obj.location = loc
    if parent is not None:
        obj.parent = parent
    bpy.context.scene.collection.objects.link(obj)
    return obj


# -----------------------------------------------------------------------------
# Crafted detail
#
# Tiled roofs, masonry, quoins and wall-face placement. Each builder makes one
# mesh out of many small closed solids (MeshBuilder), which is much quicker
# than one Blender object per tile or stone.
# -----------------------------------------------------------------------------


def tint(mat, factor, warm=0.0):
    """A copy of a `paint` material, lighter (factor > 1) or darker, nudged
    warmer (warm > 0) or cooler. Team materials come back unchanged so the
    mask pass still finds them."""
    if mat.get("team", 0) == 1 or (factor == 1.0 and warm == 0.0):
        return mat
    key = ("tint", mat.name, round(factor, 3), round(warm, 3))
    if key in _materials:
        return _materials[key]
    new = mat.copy()
    new.name = f"{mat.name}_tint"
    hue = (factor * (1.0 + warm), factor, factor * (1.0 - warm))
    if new.node_tree is not None:
        for node in new.node_tree.nodes:
            if node.type == "VALTORGB":
                for el in node.color_ramp.elements:
                    c = el.color
                    el.color = tuple(min(1.0, c[i] * hue[i]) for i in range(3)) + (c[3],)
    _materials[key] = new
    return new


def variants(mat, spread=0.08):
    """A few tints of one material, for stone-to-stone and tile-to-tile
    variation that reads as hand-made."""
    if spread <= 0.0:
        return [mat]
    return [
        mat,
        tint(mat, 1.0 + spread),
        tint(mat, 1.0 - spread),
        tint(mat, 1.0 - spread * 0.5, warm=spread * 0.6),
        tint(mat, 1.0 + spread * 0.5, warm=-spread * 0.4),
    ]


class MeshBuilder:
    """Collects many small closed parts into one mesh object. Each part
    names its material; slots are added as they come."""

    def __init__(self, name="detail"):
        import bmesh

        self.name = name
        self.bm = bmesh.new()
        self.mats = []

    def _slot(self, mat):
        for i, m in enumerate(self.mats):
            if m is mat:
                return i
        self.mats.append(mat)
        return len(self.mats) - 1

    def mark_part(self, name, start):
        """Tag vertices since start for articulated renders. No change to the static mesh."""
        layer = self.bm.verts.layers.int.get(name) or self.bm.verts.layers.int.new(name)
        self.bm.verts.ensure_lookup_table()
        for i in range(start, len(self.bm.verts)):
            self.bm.verts[i][layer] = 1

    def _face(self, verts, idx, smooth):
        face = self.bm.faces.new(verts)
        face.material_index = idx
        face.smooth = smooth
        return face

    def hexa(self, pts, mat, smooth=False):
        """A six-sided solid from 8 corners: one loop b0..b3, then the
        opposite loop t0..t3 in the same order."""
        v = [self.bm.verts.new(tuple(p)) for p in pts]
        idx = self._slot(mat)
        for f in ((0, 3, 2, 1), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)):
            self._face([v[i] for i in f], idx, smooth)

    def loft(self, rings, mat, smooth=False, cap=True):
        """Join equal-length vertex loops in order (a tube or a prism)."""
        idx = self._slot(mat)
        vs = [[self.bm.verts.new(tuple(p)) for p in ring] for ring in rings]
        n = len(vs[0])
        for a, b in zip(vs, vs[1:]):
            for i in range(n):
                j = (i + 1) % n
                self._face([a[i], a[j], b[j], b[i]], idx, smooth)
        if cap:
            self._face(list(reversed(vs[0])), idx, False)
            self._face(vs[-1], idx, False)

    def box(self, center, size, mat, rot=(0.0, 0.0, 0.0)):
        """A box of `size` at `center`, turned by the Euler angles `rot`."""
        m = Euler(rot).to_matrix()
        c = Vector(center)
        hx, hy, hz = (s / 2.0 for s in size)
        corners = [(-hx, -hy, -hz), (hx, -hy, -hz), (hx, hy, -hz), (-hx, hy, -hz)]
        pts = [c + m @ Vector(p) for p in corners] + [c + m @ Vector((p[0], p[1], hz)) for p in corners]
        self.hexa(pts, mat)

    def tube(self, points, radius, mat, sides=8, radius_end=None, smooth=True):
        """A round rod along a polyline, tapering to `radius_end`."""
        rings = []
        n = len(points)
        r_end = radius if radius_end is None else radius_end
        for k, p in enumerate(points):
            p = Vector(p)
            a = Vector(points[max(k - 1, 0)])
            b = Vector(points[min(k + 1, n - 1)])
            d = (b - a).normalized()
            side = d.cross(Vector((0.0, 0.0, 1.0)))
            if side.length < 1e-4:
                side = Vector((1.0, 0.0, 0.0))
            side.normalize()
            up = side.cross(d).normalized()
            r = radius + (r_end - radius) * (k / max(n - 1, 1))
            rings.append(
                [p + r * (math.cos(2 * math.pi * i / sides) * side + math.sin(2 * math.pi * i / sides) * up) for i in range(sides)]
            )
        self.loft(rings, mat, smooth=smooth)

    def finish(self, loc=(0.0, 0.0, 0.0), parent=None):
        import bmesh

        if not self.bm.faces:
            self.bm.free()
            return None
        bmesh.ops.recalc_face_normals(self.bm, faces=self.bm.faces)
        mesh = bpy.data.meshes.new(self.name)
        self.bm.to_mesh(mesh)
        self.bm.free()
        obj = bpy.data.objects.new(self.name, mesh)
        obj.location = loc
        bpy.context.scene.collection.objects.link(obj)
        for mat in self.mats:
            obj.data.materials.append(mat)
        if parent is not None:
            obj.parent = parent
        return obj


class RoofFace:
    """One roof plane from its eave edge (e0 -> e1) up to its ridge edge
    (r0 -> r1; the same point for a hip's triangular end). `lift(s, t)` adds
    to Z for curved roofs (s across the face 0..1, t up the slope 0..1).

    Points are addressed by `u`, a distance along the eave line from e0, so
    tiles line up across faces and are cut off cleanly at the hips."""

    def __init__(self, e0, e1, r0, r1, lift=None):
        self.e0, self.e1, self.r0, self.r1 = (Vector(p) for p in (e0, e1, r0, r1))
        self.lift = lift
        self.u = (self.e1 - self.e0).normalized()
        self.length = (self.e1 - self.e0).length

    def span(self, t):
        a = (self.e0.lerp(self.r0, t) - self.e0).dot(self.u)
        b = (self.e1.lerp(self.r1, t) - self.e0).dot(self.u)
        return a, b

    def at(self, u, t, out=0.0):
        a = self.e0.lerp(self.r0, t)
        b = self.e1.lerp(self.r1, t)
        lo, hi = self.span(t)
        s = 0.5 if hi - lo < 1e-6 else (u - lo) / (hi - lo)
        p = a.lerp(b, s)
        if self.lift is not None:
            p.z += self.lift(s, t)
        if out:
            p = p + self.normal(u, t) * out
        return p

    def normal(self, u, t):
        eps = 1e-3
        t = min(max(t, 0.0), 1.0 - 2 * eps)
        p = self.at(u, t)
        n = (self.at(u + eps, t) - p).cross(self.at(u, t + eps) - p)
        if n.length < 1e-9:
            return Vector((0.0, 0.0, 1.0))
        n.normalize()
        return n if n.z >= 0 else -n

    def slope_length(self):
        return ((self.e0 + self.e1) / 2 - (self.r0 + self.r1) / 2).length


# Roof covering styles. course: height of one row of tiles up the slope;
# tile: width of a tile along the eave (None = one piece per course); lip:
# thickness of a course at its lower edge; gap: between tiles; ribs: spacing
# of round cover tiles running down the slope (None = none); shade: colour
# spread between tiles; jitter: how uneven the courses are.
ROOF_STYLES = {
    "tile": dict(course=0.115, tile=0.14, lip=0.03, gap=0.016, ribs=None, shade=0.1, jitter=0.25),
    "slate": dict(course=0.11, tile=0.17, lip=0.024, gap=0.016, ribs=None, shade=0.12, jitter=0.2),
    "shingle": dict(course=0.095, tile=0.1, lip=0.026, gap=0.012, ribs=None, shade=0.14, jitter=0.35),
    "barrel": dict(course=0.13, tile=None, lip=0.016, gap=0.0, ribs=0.13, rib_r=0.034, shade=0.09, jitter=0.0),
    "pagoda": dict(course=0.11, tile=None, lip=0.012, gap=0.0, ribs=0.1, rib_r=0.027, shade=0.06, jitter=0.0),
    "thatch": dict(course=0.13, tile=0.26, lip=0.05, gap=0.0, ribs=None, shade=0.08, jitter=0.45),
}


def _clamp(v, lo, hi):
    return lo if v < lo else hi if v > hi else v


def _roof_slab(mb, face, thickness, mat, ns=1, nt=1):
    """The roof deck under the tiles; its eave edge shows the thickness."""
    rows = []
    for j in range(nt + 1):
        t = min(j / nt, 0.998)
        lo, hi = face.span(t)
        row = []
        for i in range(ns + 1):
            u = lo + (hi - lo) * i / ns
            p = face.at(u, t)
            row.append((p, p - face.normal(u, t) * thickness))
        rows.append(row)
    top = [[mb.bm.verts.new(tuple(p)) for p, _ in row] for row in rows]
    bot = [[mb.bm.verts.new(tuple(q)) for _, q in row] for row in rows]
    idx = mb._slot(mat)
    for j in range(nt):
        for i in range(ns):
            mb._face([top[j][i], top[j][i + 1], top[j + 1][i + 1], top[j + 1][i]], idx, False)
            mb._face([bot[j][i], bot[j + 1][i], bot[j + 1][i + 1], bot[j][i + 1]], idx, False)
    for i in range(ns):  # eave and ridge edges
        mb._face([top[0][i], bot[0][i], bot[0][i + 1], top[0][i + 1]], idx, False)
        mb._face([top[nt][i], top[nt][i + 1], bot[nt][i + 1], bot[nt][i]], idx, False)
    for j in range(nt):  # sides
        mb._face([top[j][0], top[j + 1][0], bot[j + 1][0], bot[j][0]], idx, False)
        mb._face([top[j][ns], bot[j][ns], bot[j + 1][ns], top[j + 1][ns]], idx, False)


def roof_cover(mb, faces, style, mat, seed=0, thickness=0.05, deck=None):
    """Courses of tiles (or thatch, or round cover tiles) over roof faces,
    on a deck `thickness` deep. The deck is a darker tone, so the joints
    between tiles read as grooves."""
    import random

    st = ROOF_STYLES[style]
    rng = random.Random(seed)
    shades = variants(mat, st["shade"])
    deck = deck or tint(mat, 0.62)
    curved = any(f.lift is not None for f in faces)
    for f in faces:
        _roof_slab(mb, f, thickness, deck, ns=8 if curved else 1, nt=6 if curved else 1)
        rows = max(3, round(f.slope_length() / st["course"]))
        lo_all, hi_all = f.span(0.0)
        mid = (lo_all + hi_all) / 2.0
        for i in range(rows):
            t0, t1 = i / rows, (i + 1) / rows
            if i > 0 and st["jitter"]:
                t0 += rng.uniform(-0.12, 0.12) * st["jitter"] / rows
            l0, r0 = f.span(t0)
            l1, r1 = f.span(t1)
            lo, hi = min(l0, l1), max(r0, r1)
            if st["tile"] is None:
                pieces = max(1, int((hi - lo) / 0.3) + 1) if curved else 1
                cuts = [(lo + (hi - lo) * k / pieces, lo + (hi - lo) * (k + 1) / pieces) for k in range(pieces)]
            else:
                w = st["tile"]
                off = mid + (w * 0.5 if i % 2 else 0.0)
                k0 = int(math.floor((lo - off) / w)) - 1
                k1 = int(math.ceil((hi - off) / w)) + 1
                cuts = []
                for k in range(k0, k1):
                    a = off + k * w
                    b = a + w - st["gap"]
                    if st["jitter"]:
                        b += rng.uniform(0.0, w * 0.3) * st["jitter"]
                    cuts.append((a, b))
            for ua, ub in cuts:
                a0, b0 = _clamp(ua, l0, r0), _clamp(ub, l0, r0)
                a1, b1 = _clamp(ua, l1, r1), _clamp(ub, l1, r1)
                if b0 - a0 < 0.02:
                    continue
                if b1 - a1 < 0.01:
                    c = (a1 + b1) / 2.0
                    a1, b1 = c - 0.005, c + 0.005
                lip = st["lip"] * (1.0 + rng.uniform(-0.5, 0.5) * st["jitter"])
                thin = 0.005
                bottom = [f.at(a0, t0), f.at(b0, t0), f.at(b1, t1), f.at(a1, t1)]
                outs = (lip, lip, thin, thin)
                params = ((a0, t0), (b0, t0), (b1, t1), (a1, t1))
                top = [p + f.normal(u, t) * o for p, (u, t), o in zip(bottom, params, outs)]
                mb.hexa(bottom + top, rng.choice(shades))
        if st["ribs"]:
            _roof_ribs(mb, f, st, rows, mid, shades, rng)


def _roof_ribs(mb, f, st, rows, mid, shades, rng):
    """Round cover tiles running straight down the slope, one per course,
    each overlapping the one below; cut off where they meet a hip."""
    spacing, radius, lift = st["ribs"], st["rib_r"], st["lip"]
    lo, hi = f.span(0.0)
    k0 = int(math.floor((lo - mid) / spacing))
    k1 = int(math.ceil((hi - mid) / spacing))

    def inside(u, t):
        a, b = f.span(t)
        return a + radius * 0.8 <= u <= b - radius * 0.8

    half = 6
    for k in range(k0, k1 + 1):
        u = mid + (k + 0.5) * spacing
        mat = rng.choice(shades)
        for i in range(rows):
            t0 = max(0.0, (i - 0.25) / rows)
            t1 = (i + 1) / rows
            if not inside(u, max(t0, 0.0)):
                break
            if not inside(u, t1):
                a, b = t0, t1
                for _ in range(12):
                    m = (a + b) / 2
                    a, b = (m, b) if inside(u, m) else (a, m)
                t1 = a
                if t1 - t0 < 0.15 / rows:
                    break
            rings = []
            for t, r in ((t0, radius * 1.1), (t1, radius * 0.9)):
                c = f.at(u, t)
                n = f.normal(u, t)
                c = c + n * lift
                side = f.u
                rings.append([c + r * (math.cos(math.pi * j / half) * side + math.sin(math.pi * j / half) * n) for j in range(half + 1)])
            mb.loft(rings, mat, smooth=True)


def ridge_line(mb, a, b, radius, mat, pieces=None, sides=8):
    """Ridge or hip cap: overlapping round tiles from `a` to `b`."""
    a, b = Vector(a), Vector(b)
    n = pieces or max(1, round((b - a).length / 0.16))
    for k in range(n):
        p = a.lerp(b, k / n)
        q = a.lerp(b, min(1.0, (k + 1.15) / n))
        mb.tube([p, q], radius * 1.08, mat, sides=sides, radius_end=radius * 0.92)


def _eave_board(mb, f, height, depth, mat, t=0.0):
    """A board along a face's eave line (a fascia), e.g. a team trim."""
    lo, hi = f.span(t)
    steps = 8 if f.lift is not None else 1
    pts = [f.at(lo + (hi - lo) * k / steps, t) for k in range(steps + 1)]
    out = f.u.cross(Vector((0.0, 0.0, 1.0))).normalized()  # away from the roof
    inward = -out
    if (f.at((lo + hi) / 2, 0.5) - f.at((lo + hi) / 2, 0.0)).dot(out) > 0:
        out, inward = inward, out
    for k in range(steps):
        p, q = pts[k], pts[k + 1]
        z_up = Vector((0.0, 0.0, 0.012))
        z_dn = Vector((0.0, 0.0, -height))
        o = out * depth
        mb.hexa([p + z_dn, q + z_dn, q + z_dn + o, p + z_dn + o, p + z_up, q + z_up, q + z_up + o, p + z_up + o], mat)


def _finish_roof(mb, loc, parent):
    obj = mb.finish(loc, parent)
    return obj


def tiled_gable(
    width,
    depth,
    height,
    loc,
    mat,
    style="tile",
    overhang=0.12,
    thickness=0.05,
    end_mat=None,
    trim=None,
    ridge_mat=None,
    seed=0,
    parent=None,
):
    """Gabled roof (ridge along X) covered in courses of `style`, with a
    ridge cap, barge boards (`trim`, also run along the eaves) and gable
    ends filled with `end_mat`."""
    w, d = width / 2 + overhang, depth / 2 + overhang
    h = height
    faces = [
        RoofFace((-w, -d, 0), (w, -d, 0), (-w, 0, h), (w, 0, h)),
        RoofFace((w, d, 0), (-w, d, 0), (w, 0, h), (-w, 0, h)),
    ]
    mb = MeshBuilder("roof")
    roof_cover(mb, faces, style, mat, seed=seed, thickness=thickness)
    lip = ROOF_STYLES[style]["lip"]
    ridge_r = 0.075 if style == "thatch" else 0.045
    ridge_line(mb, (-w - 0.02, 0, h + lip * 0.6), (w + 0.02, 0, h + lip * 0.6), ridge_r, ridge_mat or tint(mat, 0.85))
    if end_mat is not None:
        dd = depth / 2
        z_wall = h * overhang / d - thickness * 1.6
        prof = [(-dd, 0.0), (dd, 0.0), (dd, z_wall), (0.0, h - thickness * 1.6), (-dd, z_wall)]
        x_in = width / 2 - 0.01
        mb.loft([[(-x_in, y, z) for y, z in prof], [(x_in, y, z) for y, z in prof]], end_mat)
    if trim is not None:
        for sx in (-1, 1):
            x = sx * (w + 0.012)
            for sy in (-1, 1):
                e = Vector((x, sy * (d + 0.02), -thickness - 0.01))
                r = Vector((x, 0.0, h + 0.005))
                n = Vector((0.0, sy * h, d)).normalized()
                lo, hi = -thickness - 0.012, lip + 0.03
                pts = [e + n * lo, r + n * lo, r + n * hi, e + n * hi]
                off = Vector((sx * 0.03, 0, 0))
                mb.hexa([p - off * 0.5 for p in pts] + [p + off * 0.5 for p in pts], trim)
        for f in faces:
            _eave_board(mb, f, thickness + 0.02, 0.025, trim)
    return _finish_roof(mb, loc, parent)


def _hip_faces(w, d, h, rx, ry, lift=None):
    return [
        RoofFace((-w, -d, 0), (w, -d, 0), (-rx, -ry, h), (rx, -ry, h), lift),
        RoofFace((w, -d, 0), (w, d, 0), (rx, -ry, h), (rx, ry, h), lift),
        RoofFace((w, d, 0), (-w, d, 0), (rx, ry, h), (-rx, ry, h), lift),
        RoofFace((-w, d, 0), (-w, -d, 0), (-rx, ry, h), (-rx, -ry, h), lift),
    ]


def _hip_caps(mb, faces, h, rx, ry, radius, mat, lift_z, tip=0.0):
    """Ridge cap plus one cap down each hip (sampled from the faces, so they
    follow curved roofs). `tip` sweeps the lower ends up and out."""
    if rx > 0.01 or ry > 0.01:
        ridge_line(mb, (-rx - 0.02, -ry, h + lift_z), (rx + 0.02, ry, h + lift_z), radius * 1.15, mat)
    for f in faces:
        steps = 6 if f.lift is not None else 1
        pts = []
        for k in range(steps + 1):
            t = k / steps
            p = f.at(f.span(t)[1], t)
            pts.append(p + Vector((0.0, 0.0, lift_z)))
        for p, q in zip(pts, pts[1:]):
            ridge_line(mb, p, q, radius, mat, pieces=max(1, round((q - p).length / 0.16)))
        if tip > 0.0:
            c = pts[0]
            out = Vector((c.x, c.y, 0.0)).normalized()
            end = c + out * tip * 0.8 + Vector((0.0, 0.0, tip * 0.7))
            mb.tube([c, end], radius * 1.05, mat, radius_end=radius * 0.55)


def tiled_hip(
    width, depth, height, loc, mat, style="tile", overhang=0.15, ridge=0.35, thickness=0.05, trim=None, ridge_mat=None, seed=0, parent=None
):
    """Hipped roof covered in courses of `style`, with ridge and hip caps.
    `trim` runs a board along every eave."""
    w, d = width / 2 + overhang, depth / 2 + overhang
    r = ridge / 2
    rx, ry = (0.0, min(r, d * 0.9)) if depth > width else (min(r, w * 0.9), 0.0)
    faces = _hip_faces(w, d, height, rx, ry)
    mb = MeshBuilder("roof")
    roof_cover(mb, faces, style, mat, seed=seed, thickness=thickness)
    lip = ROOF_STYLES[style]["lip"]
    _hip_caps(mb, faces, height, rx, ry, 0.075 if style == "thatch" else 0.04, ridge_mat or tint(mat, 0.85), lip * 0.6)
    if trim is not None:
        for f in faces:
            _eave_board(mb, f, thickness + 0.02, 0.025, trim)
    return _finish_roof(mb, loc, parent)


def tiled_pagoda(
    width,
    depth,
    height,
    loc,
    mat,
    style="pagoda",
    overhang=0.25,
    flare=0.18,
    ridge=0.3,
    sag=0.12,
    thickness=0.06,
    trim=None,
    ridge_mat=None,
    ornaments=True,
    seed=0,
    parent=None,
):
    """East Asian hip roof: rows of round tiles on a concave slope whose
    eave corners sweep up by `flare`, with heavy ridge and hip caps whose
    ends curl up. `trim` (e.g. lacquer or team colour) runs along the eaves.
    Same footprint arguments as `roof_pagoda`."""
    w, d = width / 2 + overhang, depth / 2 + overhang
    r = min(ridge, w * 0.8)

    def lift(s, t):
        return flare * (2.0 * s - 1.0) ** 2 * (1.0 - t) ** 2 - sag * height * 4.0 * t * (1.0 - t)

    faces = _hip_faces(w, d, height, r, 0.0, lift)
    mb = MeshBuilder("pagoda_roof")
    roof_cover(mb, faces, style, mat, seed=seed, thickness=thickness)
    cap = ridge_mat or tint(mat, 0.75)
    lip = ROOF_STYLES[style]["lip"]
    size = min(width, depth)
    radius = _clamp(0.03 + size * 0.012, 0.03, 0.055)
    _hip_caps(mb, faces, height, r, 0.0, radius, cap, lip + radius * 0.5, tip=min(0.16, 0.02 + size * 0.07))
    if ornaments and r > 0.05:
        for sx in (-1, 1):  # curled ridge-end ornaments
            base = Vector((sx * (r + 0.02), 0.0, height + lip + radius))
            mb.tube(
                [base, base + Vector((sx * 0.02, 0, radius * 2.2)), base + Vector((sx * 0.07, 0, radius * 3.0))],
                radius * 1.3,
                cap,
                radius_end=radius * 0.6,
            )
    if trim is not None:
        for f in faces:
            _eave_board(mb, f, thickness + 0.025, 0.03, trim)
    return _finish_roof(mb, loc, parent)


def tiled_lean_to(width, depth, rise, loc, mat, style="tile", overhang=0.08, thickness=0.04, trim=None, seed=0, parent=None):
    """A single-slope roof `width` along X, sloping down toward -Y by `rise`
    over `depth`; `loc` is its high back edge (centre). For porches and
    lean-to sheds against a wall."""
    w = width / 2 + overhang
    face = RoofFace((-w, -depth - overhang, -rise - overhang * rise / depth), (w, -depth - overhang, -rise - overhang * rise / depth), (-w, 0, 0), (w, 0, 0))
    mb = MeshBuilder("lean_to")
    roof_cover(mb, [face], style, mat, seed=seed, thickness=thickness)
    if trim is not None:
        _eave_board(mb, face, thickness + 0.02, 0.025, trim)
    return mb.finish(loc, parent)


class Wall:
    """One flat wall face, for placing details on it. `side` is the way it
    faces ("-x", "-y", "+x" or "+y"; the camera sees -x and -y) and `plane`
    its X (or Y) coordinate. `u` runs along the wall in +Y (or +X)."""

    def __init__(self, side, plane):
        self.axis = side[1]
        self.sign = -1.0 if side[0] == "-" else 1.0
        self.plane = plane

    def pt(self, u, z, out=0.0):
        p = self.plane + self.sign * out
        return (p, u, z) if self.axis == "x" else (u, p, z)

    def size(self, w, h, d):
        return (d, w, h) if self.axis == "x" else (w, d, h)

    def rot(self, tilt):
        # Positive tilt rises toward +u on either axis.
        return (tilt, 0.0, 0.0) if self.axis == "x" else (0.0, -tilt, 0.0)

    def box(self, u, z, w, h, d, mat, out=0.0, tilt=0.0, bevel=True):
        """A box `w` along the wall, `h` tall (centred on `z`), `d` deep,
        standing `out` proud of the face; `tilt` turns it in the wall plane."""
        return box(self.size(w, h, d), self.pt(u, z, out + d / 2), mat, rot=self.rot(tilt), bevel=bevel)

    def mbox(self, mb, u, z, w, h, d, mat, out=0.0, tilt=0.0):
        """`box`, added to a MeshBuilder instead of as its own object."""
        mb.box(self.pt(u, z, out + d / 2), self.size(w, h, d), mat, rot=self.rot(tilt))


def _cut_holes(a, b, za, zb, holes, min_w=0.03):
    pieces = [(a, b)]
    for hu0, hu1, hz0, hz1 in holes:
        if zb <= hz0 or za >= hz1:
            continue
        nxt = []
        for pa, pb in pieces:
            if pb <= hu0 or pa >= hu1:
                nxt.append((pa, pb))
                continue
            if hu0 - pa >= min_w:
                nxt.append((pa, hu0))
            if pb - hu1 >= min_w:
                nxt.append((hu1, pb))
        pieces = nxt
    return pieces


def masonry(
    wall, u0, u1, z0, z1, mat, block=(0.22, 0.1), proud=0.012, gap=0.014, holes=(), seed=0, shade=0.1, name="masonry", rough=0.25
):
    """Courses of stones (or bricks) set slightly proud of a wall face from
    u0..u1 and z0..z1, skipping `holes` (u0, u1, z0, z1) for doors and
    windows. The wall behind shows through the joints as mortar."""
    import random

    rng = random.Random(seed)
    shades = variants(mat, shade)
    mb = MeshBuilder(name)
    rows = max(1, round((z1 - z0) / block[1]))
    bh = (z1 - z0) / rows
    for r in range(rows):
        za, zb = z0 + r * bh + gap / 2, z0 + (r + 1) * bh - gap / 2
        u = u0 - (block[0] * rng.uniform(0.3, 0.7) if r % 2 else 0.0)
        while u < u1 - 0.01:
            w = block[0] * rng.uniform(1.0 - rough, 1.0 + rough)
            a, b = max(u, u0) + gap / 2, min(u + w, u1) - gap / 2
            u += w
            for pa, pb in _cut_holes(a, b, za, zb, holes):
                if pb - pa < 0.025:
                    continue
                d = proud * rng.uniform(0.6, 1.4)
                dz = rng.uniform(-0.15, 0.15) * gap
                wall.mbox(mb, (pa + pb) / 2, (za + zb) / 2 + dz, pb - pa, zb - za, d + 0.004, rng.choice(shades), out=-0.004)
    return mb.finish()


def quoins(x, y, z0, z1, mat, dx=1, dy=1, long=0.24, short=0.13, course=0.15, proud=0.022, seed=0, shade=0.06):
    """Alternating long and short corner stones up the outside corner at
    (x, y); the building lies toward +X if dx = 1 (else -X), +Y if dy = 1."""
    import random

    rng = random.Random(seed)
    shades = variants(mat, shade)
    mb = MeshBuilder("quoins")
    rows = max(1, round((z1 - z0) / course))
    h = (z1 - z0) / rows
    for k in range(rows):
        lx, ly = (long, short) if k % 2 == 0 else (short, long)
        xa, xb = x - dx * proud, x + dx * lx
        ya, yb = y - dy * proud, y + dy * ly
        za, zb = z0 + k * h + 0.007, z0 + (k + 1) * h - 0.007
        mb.box(((xa + xb) / 2, (ya + yb) / 2, (za + zb) / 2), (abs(xb - xa), abs(yb - ya), zb - za), rng.choice(shades))
    return mb.finish()


# -----------------------------------------------------------------------------
# Rendering
# -----------------------------------------------------------------------------


def render_to(path):
    scene = bpy.context.scene
    scene.render.filepath = path
    bpy.ops.render.render(write_still=True)


def fading_pad(half_x, half_y, mat, fade=0.55, opacity=0.85, round_=False, z=0.006, name="pad"):
    """Ground cover under something (trodden earth under a building, scree
    round a mountain's foot) that fades out toward its edge, broken up by
    noise, so it blends into the terrain the game draws instead of ending in
    a hard line. Square (half sides in tiles) or, with `round_`, an ellipse.
    It is tagged `pad`: the mask pass marks it, and the shadow pass hides
    it so the shadow beneath its faded edge can be measured."""
    pad_mat = mat.copy()
    pad_mat.name = f"{mat.name}_{name}_{half_x:.2f}_{half_y:.2f}_{int(round_)}"
    if hasattr(pad_mat, "surface_render_method"):
        pad_mat.surface_render_method = "DITHERED"
    nt = pad_mat.node_tree
    nodes, links = nt.nodes, nt.links
    bsdf = nodes["Principled BSDF"]
    coord = nodes.new("ShaderNodeTexCoord")
    split = nodes.new("ShaderNodeSeparateXYZ")
    links.new(coord.outputs["Object"], split.inputs["Vector"])

    def math(op, a, b=None):
        node = nodes.new("ShaderNodeMath")
        node.operation = op
        for i, v in enumerate((a, b)):
            if v is None:
                continue
            if isinstance(v, (int, float)):
                node.inputs[i].default_value = v
            else:
                links.new(v, node.inputs[i])
        return node.outputs[0]

    if round_:
        # Distance inside the ellipse, in tiles along its shorter axis. The
        # disc is a unit circle in its own coordinates, scaled to size.
        x, y = split.outputs["X"], split.outputs["Y"]
        r = math("SQRT", math("ADD", math("MULTIPLY", x, x), math("MULTIPLY", y, y)))
        inside = math("MULTIPLY", math("SUBTRACT", 1.0, r), min(half_x, half_y))
    else:
        # Distance inside the nearer edge, in tiles.
        dx = math("SUBTRACT", half_x, math("ABSOLUTE", split.outputs["X"]))
        dy = math("SUBTRACT", half_y, math("ABSOLUTE", split.outputs["Y"]))
        inside = math("MINIMUM", dx, dy)
    ragged = nodes.new("ShaderNodeTexNoise")
    ragged.inputs["Scale"].default_value = 2.5
    ragged.inputs["Detail"].default_value = 4.0
    links.new(coord.outputs["Object"], ragged.inputs["Vector"])
    # Noise moves the edge in and out by up to half the fade.
    wobble = math("MULTIPLY", math("SUBTRACT", ragged.outputs["Fac"], 0.5), fade)
    t = math("DIVIDE", math("ADD", inside, wobble), fade)
    ramp = nodes.new("ShaderNodeMapRange")
    ramp.interpolation_type = "SMOOTHSTEP"
    ramp.inputs["From Min"].default_value = 0.0
    ramp.inputs["From Max"].default_value = 1.0
    ramp.inputs["To Max"].default_value = opacity
    links.new(t, ramp.inputs["Value"])
    links.new(ramp.outputs["Result"], bsdf.inputs["Alpha"])
    pad_mat["team"] = 0

    if round_:
        obj = cylinder(1.0, 0.012, (0, 0, z), pad_mat, verts=48, smooth=False)
        obj.scale = (half_x, half_y, 1.0)
    else:
        obj = box((2.0 * half_x, 2.0 * half_y, 0.012), (0, 0, z), pad_mat, bevel=False)
    obj.name = name
    obj["pad"] = 1
    return obj


def shadow_ground(size=40.0):
    """A white ground plane at Z = 0 to catch shadows, left out of renders
    until `render_shadow_to` shows it."""
    mat = bpy.data.materials.get("shadow_ground") or bpy.data.materials.new("shadow_ground")
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (0.8, 0.8, 0.8, 1.0)
    bsdf.inputs["Roughness"].default_value = 1.0
    bpy.ops.mesh.primitive_plane_add(size=size, location=(0, 0, 0))
    plane = bpy.context.active_object
    plane.name = "shadow_ground"
    plane.data.materials.append(mat)
    plane.hide_render = True
    return plane


def render_shadow_to(path, plane):
    """Render with the shadow-catching ground showing and the pads hidden,
    so the ground under a pad's faded edge shows its shadow too. post.py
    compares the ground's brightness with its unshaded brightness to find
    the shadow."""
    pads = [o for o in bpy.context.scene.objects if o.get("pad") and not o.hide_render]
    for pad in pads:
        pad.hide_render = True
    plane.hide_render = False
    render_to(path)
    plane.hide_render = True
    for pad in pads:
        pad.hide_render = False


def has_pads():
    return any(o.get("pad") and not o.hide_render for o in bpy.context.scene.objects)


def render_mask_to(path):
    """Second pass: team materials white, pads green (see `fading_pad`),
    everything else black, no lighting. What is marked `veil` can be seen
    through (a turning airscrew), so it hides no team colour and is left
    out."""
    white = solid_emission("mask_white", (1.0, 1.0, 1.0))
    black = solid_emission("mask_black", (0.0, 0.0, 0.0))
    green = solid_emission("mask_pad", (0.0, 1.0, 0.0))
    # Flat colours exactly as they are: tone mapping (AgX) would turn white
    # into 0.81 and green into a pale green with some red, and the post pass
    # reads them as weights.
    scene = bpy.context.scene
    transform = (scene.view_settings.view_transform, scene.view_settings.look)
    scene.view_settings.view_transform, scene.view_settings.look = "Standard", "None"
    veils = [o for o in scene.objects if o.get("veil") and not o.hide_render]
    for veil in veils:
        veil.hide_render = True
    saved = []
    for obj in bpy.context.scene.objects:
        if obj.type != "MESH":
            continue
        for slot in obj.material_slots:
            saved.append((slot, slot.material))
            is_team = slot.material is not None and slot.material.get("team", 0) == 1
            slot.material = white if is_team else (green if obj.get("pad") else black)
    render_to(path)
    scene.view_settings.view_transform, scene.view_settings.look = transform
    for slot, mat in saved:
        slot.material = mat
    for veil in veils:
        veil.hide_render = False
