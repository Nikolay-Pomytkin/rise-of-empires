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
    scene.view_settings.view_transform = "Standard"
    scene.view_settings.look = "None"
    scene.eevee.taa_render_samples = 32
    scene.eevee.use_shadows = True
    _setup_world(scene)
    _setup_lights(scene)
    _setup_camera(scene)
    return scene


def _setup_world(scene):
    world = bpy.data.worlds.new("atlas_world")
    scene.world = world
    world.use_nodes = True
    bg = world.node_tree.nodes["Background"]
    # Cool sky fill so shadow sides read blue-violet, as in painted art.
    bg.inputs["Color"].default_value = (0.42, 0.48, 0.62, 1.0)
    bg.inputs["Strength"].default_value = 0.55


def _setup_lights(scene):
    # Warm key light from the upper left of the screen.
    key = bpy.data.lights.new("key", "SUN")
    key.energy = 3.2
    key.color = (1.0, 0.9, 0.74)
    key.angle = math.radians(12.0)
    key_obj = bpy.data.objects.new("key", key)
    key_obj.rotation_euler = Euler((math.radians(48.0), 0.0, math.radians(-100.0)))
    scene.collection.objects.link(key_obj)

    # Faint warm bounce from below-right to keep shadows from going black.
    bounce = bpy.data.lights.new("bounce", "SUN")
    bounce.energy = 0.35
    bounce.color = (0.95, 0.78, 0.6)
    bounce.use_shadow = False
    bounce_obj = bpy.data.objects.new("bounce", bounce)
    bounce_obj.rotation_euler = Euler((math.radians(110.0), 0.0, math.radians(60.0)))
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
    """Painterly material: base colour broken up by soft noise toward `shade`.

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

    coord = nodes.new("ShaderNodeTexCoord")
    noise = nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = scale
    noise.inputs["Detail"].default_value = 3.0
    noise.inputs["Roughness"].default_value = 0.55
    ramp = nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.interpolation = "EASE"
    ramp.color_ramp.elements[0].position = 0.35
    ramp.color_ramp.elements[0].color = (*shade, 1.0)
    ramp.color_ramp.elements[1].position = 0.7
    ramp.color_ramp.elements[1].color = (*base, 1.0)
    links.new(coord.outputs["Object"], noise.inputs["Vector"])
    links.new(noise.outputs["Fac"], ramp.inputs["Fac"])
    links.new(ramp.outputs["Color"], bsdf.inputs["Base Color"])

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


def box(size, loc, mat, rot=(0, 0, 0), parent=None):
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=loc, rotation=rot)
    obj = bpy.context.active_object
    obj.scale = size
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    return _finish(obj, mat, parent)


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
# Rendering
# -----------------------------------------------------------------------------


def render_to(path):
    scene = bpy.context.scene
    scene.render.filepath = path
    bpy.ops.render.render(write_still=True)


def render_mask_to(path):
    """Second pass: team materials white, everything else black, no lighting."""
    white = solid_emission("mask_white", (1.0, 1.0, 1.0))
    black = solid_emission("mask_black", (0.0, 0.0, 0.0))
    saved = []
    for obj in bpy.context.scene.objects:
        if obj.type != "MESH":
            continue
        for slot in obj.material_slots:
            saved.append((slot, slot.material))
            is_team = slot.material is not None and slot.material.get("team", 0) == 1
            slot.material = white if is_team else black
    render_to(path)
    for slot, mat in saved:
        slot.material = mat
