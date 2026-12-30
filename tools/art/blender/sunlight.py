"""Per-lot lighting data, rendered from the production meshes.

blender -b --factory-startup -P tools/art/blender/sunlight.py -- client/assets/sunlight
World X/Y/Z are the same as kit.py. No camera or ground pad from the beauty
render is baked here. Each PNG is one linear data texture, never sRGB.
"""

from pathlib import Path
import json
import math
import sys
import struct
import zlib

sys.path.insert(0, str(Path(__file__).resolve().parent))

import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

import kit
import render_all


# The runtime uses the same names as the world sprites. Omit animated
# classroom overlays, fish, flat deposits and the separately drawn rare sites.
SUBJECTS = sorted(
    key
    for key in render_all.STATIC
    if not key.startswith(("university_class_", "rare_"))
    and key not in ("fish", "stone_quarry", "oil_seep", "missile_rocket_modern")
)

# Light glass and paper selectively. Dark panes between lit ones preserve
# the frame and floor rhythm on large office and apartment facades.
PANES = {
    "quarter_window": 0.44,
    "quarter_glass": 0.43,
    "river_paper": 0.66,
    "river_silk": 1.0,
    "window": 0.20,
    "glass": 0.28,
    "ind_glass": 0.18,
    "district_sky": 0.44,
    "mod_curtain": 0.16,
    "modtrade_tinted_glass": 0.22,
    "info_glass": 0.25,
    "indmerch_lamp_glass": 0.85,
    "ind_clock": 0.35,
    # A clock is backlit across the dial. Keep its hands legible and avoid
    # projecting a pool of lamplight from the tower onto the classroom.
    "campus_dial": 0.24,
    "institute skylight": 0.065,
    "market_pavilion_glass": 0.23,
    "market_arcade_glass": 0.10,
    "market_arcade_shop": 0.46,
    # Light the continuous strips without projecting a pool from every panel.
    "market_arcade_sign": 0.76,
}


def radiance(material):
    if not material or not material.node_tree or material.get("team"):
        return 0.0
    name = material.name.partition(".")[0]
    if name in PANES:
        return PANES[name]
    if name.startswith("modciv_shop_"):
        return 0.49
    # Lit panes, gas lamps, furnaces, braziers and electric floodlights
    # use kit.solid_emission on the actual model.
    return float(any(node.type == "EMISSION" for node in material.node_tree.nodes))


# Small hanging oil lights tucked under the open arcades. Add only the
# emitting cores in this pass, so daylight sprites and portraits stay intact.
ARCADE_LIGHTS = {
    "market": [(-0.9, 0.52, 0.75), (0.61, 0.52, 0.75)],
    "university": [(-1.02, 0.53, 0.81), (0.19, 0.53, 0.81), (0.60, -0.69, 0.81)],
    "barracks": [(0.58, 0.17, 0.49)],
    "barracks_mediterranean": [(-0.81, 0.07, 0.61), (0.58, 0.17, 0.49)],
    **{
        "castle" + c: [(-0.42, -1.73, 0.91), (0.42, -1.73, 0.91)]
        for c in ("", "_mediterranean", "_asian")
    },
    **{
        "stable" + c: [(-0.85, 0.31, 0.76), (0.63, 0.31, 0.76)]
        for c in ("", "_mediterranean", "_ancient", "_mediterranean_ancient")
    },
    **{
        "university" + c: [(-0.88, 0.38, 0.86), (0.59, -0.57, 0.74)]
        for c in ("_ancient", "_mediterranean_ancient")
    },
    **{
        "library" + c: [(-0.74, 0.35, 0.91), (0.47, 0.35, 0.91)]
        for c in ("_ancient", "_mediterranean_ancient")
    },
    **{"siege_factory" + c: [(-0.75, 0.34, 0.82)] for c in ("", "_mediterranean")},
    **{"lumber_camp" + c: [(0.66, 0.05, 0.62)] for c in ("", "_mediterranean")},
    **{"lumber_mill" + c: [(0.29, -0.25, 0.72)] for c in ("", "_mediterranean")},
    "market_ancient": [(0.56, -0.29, 0.51)],
    "market_mediterranean_industrial": [(0.15, -0.36, 0.76), (-0.61, -0.76, 0.56)],
    "market_mediterranean_modern": [(0.37, -0.81, 0.54)],
    "market_asian_modern": [(-1.31, 0.12, 0.51), (0.57, -0.84, 0.48)],
    "market_mediterranean_ancient": [(-0.76, 0.70, 1.23), (0.91, 0.70, 1.23)],
    "market_mediterranean": [
        (-0.86, 0.64, 0.76),
        (0.35, 0.64, 0.76),
        (0.95, 0.64, 0.76),
    ],
    "university_mediterranean": [
        (-1.05, 0.65, 0.72),
        (0.0, 0.65, 0.72),
        (0.69, -0.46, 0.72),
    ],
    "library_mediterranean": [(-0.67, 0.55, 0.89), (0.54, -0.74, 0.89)],
    "library_mediterranean_industrial": [(0.51, -0.86, 0.98)],
    "library_mediterranean_modern": [(0.56, -0.82, 0.99)],
}


# In world pixels around the lot origin. The pagoda's spire reaches +195.
# Expand the working frame for tall and broad silhouettes. Only the
# illuminated region is written to disk.
def frame_for(vertices):
    xyz = np.asarray(vertices, dtype=np.float32)
    px = xyz @ np.asarray(kit.CAM_RIGHT[:], dtype=np.float32) * kit.PX_PER_UNIT
    py = xyz @ np.asarray(kit.CAM_UP[:], dtype=np.float32) * kit.PX_PER_UNIT
    h = xyz[:, 2] * kit.PX_PER_UNIT

    # Include the flattest sun, the furthest ground projection and the
    # downward glow. Multiples of 16 align at every bake resolution.
    def extent(distance):
        return math.ceil((distance + 48) / 16) * 16

    w = extent(np.max(abs(px) + 1.45 * abs(h)))
    v = py - 0.8660254 * h
    top = extent(max(np.max(py), np.max(v + 0.21 * h)))
    bottom = extent(max(-np.min(py), -np.min(v - 0.21 * abs(h))))
    return 2 * w, top + bottom, -bottom


RIGHT = Vector((0.707107, -0.707107, 0.0))
FRONT = Vector((-0.707107, -0.707107, 0.0))
UP = Vector((0.0, 0.0, 1.0))
KEYS = [
    (-1.45, 0.16),
    (-0.86, 0.39),
    (-0.4, 0.42),
    (0.0, 0.32),
    (0.4, 0.42),
    (0.86, 0.39),
    (1.45, 0.16),
]


def geometry():
    """Use evaluated vertex coordinates, including any bevels and instancing."""
    bpy.context.view_layer.update()
    vertices, faces, emission, pigments = [], [], [], []
    for obj in bpy.context.evaluated_depsgraph_get().objects:
        if obj.type != "MESH" or obj.hide_render or obj.get("pad"):
            continue
        mesh = obj.data
        offset = len(vertices)
        vertices.extend(obj.matrix_world @ v.co for v in mesh.vertices)
        lights, paint = [], []
        for material in mesh.materials:
            lights.append(radiance(material))
            # The rippling image needs just the underlying warm and cool pigments.
            ramp = (
                material.node_tree.nodes.get("Color Ramp")
                if material and material.node_tree
                else None
            )
            rgb = ramp.color_ramp.elements[-1].color if ramp else (0.21, 0.18, 0.16)
            paint.append((rgb[0], rgb[2]))
        for polygon in mesh.polygons:
            faces.append([i + offset for i in polygon.vertices])
            emission.append(lights[polygon.material_index] if lights else 0.0)
            pigments.append(paint[polygon.material_index] if paint else (0.21, 0.16))
    return (
        BVHTree.FromPolygons(vertices, faces, epsilon=0.00001),
        emission,
        vertices,
        pigments,
    )


def soften(a, radius):
    """Separable box filter with an empty gutter around each projected lot."""
    for axis in (0, 1):
        a = np.swapaxes(a, axis, 0)
        padding = [(radius + 1, radius)] + [(0, 0)] * (a.ndim - 1)
        c = np.pad(a, padding).cumsum(axis=0, dtype=np.float64)
        k = radius * 2 + 1
        a = np.swapaxes((c[k:] - c[:-k]) / k, axis, 0)
    return a


def sunlight(x, y):
    return (UP + RIGHT * x + FRONT * y).normalized()


def surface(bvh, emission, vertices, frame, density):
    W, H, BOTTOM = frame
    # Two direct-light terms for the visible surface. The blue channel below
    # stores indirect light. Alpha distinguishes air, opaque faces and lights.
    image = np.zeros((int(H * density), int(W * density), 4), np.float32)
    left, right = sunlight(-1.3, 0.4), sunlight(1.3, 0.4)
    eye = -kit.CAM_FWD
    scale = kit.PX_PER_UNIT * density
    origin = eye * 20.0
    ax, ay = kit.CAM_RIGHT / scale, kit.CAM_UP / scale

    def bounds(axis, start, size):
        values = [p.dot(axis) * scale + start for p in vertices]
        return range(max(0, int(min(values)) - 1), min(size, int(max(values)) + 2))

    xs = bounds(kit.CAM_RIGHT, W * density / 2, image.shape[1])
    ys = bounds(kit.CAM_UP, -BOTTOM * density, image.shape[0])
    # Project visible silk lanterns vertically onto the floor. Store height
    # as well, so their pools stop at higher roofs.
    heights = np.zeros(image.shape[:2], np.float32)
    lanterns = {}
    for j in ys:
        base = origin + ay * (j + 0.5 + BOTTOM * density)
        for i in xs:
            p, n, index, _ = bvh.ray_cast(
                base + ax * (i + 0.5 - W * density / 2), kit.CAM_FWD
            )
            if p is None:
                continue
            heights[j, i] = p.z
            if emission[index] > 0.9:
                key = (round(p.x * 2), round(p.y * 2), round(p.z * 2))
                lanterns.setdefault(key, []).append(p)
            if n.dot(eye) < 0:
                n = -n
            sample = p + n * 0.004
            a, b = max(0, n.dot(left)), max(0, n.dot(right))
            if a > 0 and bvh.ray_cast(sample, left)[0] is not None:
                a *= 0.08
            if b > 0 and bvh.ray_cast(sample, right)[0] is not None:
                b *= 0.08
            image[j, i] = a, b, emission[index], 0.5 + 0.5 * emission[index]
    # Occluded paper and hidden lights cannot seed the glow. Spread more
    # vertically towards the ground than above the lanterns.
    hot = image[:, :, 2]
    print(f"visible lit pixels {np.count_nonzero(hot)}", flush=True)
    core = soften(soften(hot, 3), 4)
    air = soften(soften(hot, 12), 13)
    pool = np.roll(soften(soften(hot, 20), 22), -27, axis=0)
    pool[-27:, :] = 0
    floor = np.zeros_like(hot)
    for points in lanterns.values():
        if len(points) < 5:
            continue
        center = sum(points, Vector((0.0, 0.0, 0.0))) / len(points)
        pos = Vector((center.x, center.y, 0.0))
        x = W * density * 0.5 + scale * pos.dot(kit.CAM_RIGHT)
        y = -BOTTOM * density + scale * pos.dot(kit.CAM_UP)
        v, u = np.ogrid[: floor.shape[0], : floor.shape[1]]
        radius = density * (29 + min(center.z, 1.5) * 13)
        r2 = ((u - x) / radius) ** 2 + ((v - y) * 1.9 / radius) ** 2
        bounce = np.maximum(0.0, 1.0 - r2) ** 3 * (heights < center.z * 0.65)
        np.maximum(floor, bounce, out=floor)
    image[:, :, 2] = np.minimum(
        1, core * 0.98 + air * 1.06 + pool * 1.05 + floor * 0.31
    )
    return image[::-1]


def shadows(bvh, vertices, frame, density):
    W, H, BOTTOM = frame
    size = (int(H * density), int(W * density))
    atlas = np.zeros((*size, 8), np.float32)
    for k, (u, v) in enumerate(KEYS + [(0.0, 0.0)]):
        ray = sunlight(u, v)

        def bounds(axis, start, width):
            values = [
                (p - ray * (p.z / ray.z)).dot(axis) * density + start for p in vertices
            ]
            return range(max(0, int(min(values)) - 1), min(width, int(max(values)) + 2))

        xs = bounds(kit.CAM_RIGHT * kit.PX_PER_UNIT, W * density / 2, size[1])
        ys = bounds(kit.CAM_UP * kit.PX_PER_UNIT, -BOTTOM * density, size[0])
        for j in ys:
            y = (j + 0.5) / density + BOTTOM
            for i in xs:
                x = (i + 0.5) / density - W * 0.5
                p = Vector((x / 64 + y / 32, y / 32 - x / 64, 0.032))
                if bvh.ray_cast(p, ray)[0] is not None:
                    atlas[j, i, k] = 1.0
        s = atlas[:, :, k]
        if k == 7:
            s[:] = soften(soften(s, 5), 6)
        else:
            s[:] = soften(s, 1) * 0.6 + soften(soften(s, 2), 2) * 0.4
    return np.hstack((atlas[:, :, :4], atlas[:, :, 4:]))[::-1]


def reflection(bvh, emission, pigments, frame, density, name):
    """Trace the virtual camera under the sea upward from the water plane.

    This sees the undersides of the pier and the slip, and keeps the piles
    fixed at their feet. The client disturbs these rays before drawing sand.
    """
    W, H, BOTTOM = frame
    pixels = np.zeros((int(H * density), int(W * density * 2), 4), np.float32)
    ray = kit.CAM_FWD.reflect(UP)
    sun = sunlight(-0.6, 0.3)
    for j in range(pixels.shape[0]):
        y = (j + 0.5) / density + BOTTOM
        for i in range(pixels.shape[1]):
            x = (i + 0.5) / (2 * density) - W / 2
            p = Vector((x / 64 + y / 32, y / 32 - x / 64, 0.001))
            hit, n, index, _ = bvh.ray_cast(p, ray)
            if hit is None:
                continue
            r, b = pigments[index]
            shade = 0.26 + 0.58 * max(0, n.dot(sun))
            pixels[j, i] = r * shade, b * shade, 1.0, emission[index]
    # The cap under the jetty lamp blocks the flat-water ray. Sloped waves
    # still catch the flame. Project its centre (models._dockyard_common)
    # beneath the water and let the runtime break it into separate glints.
    if name.endswith("_modern"):
        # The electric floodlights are on the shore, not the end of the pier.
        return pixels[::-1]
    turn = name.split("_")[1]
    angle = math.radians(render_all.DOCK_TURNS[turn])
    c, s = math.cos(angle), math.sin(angle)
    if name.endswith("_industrial"):
        lx, ly, height = 2.86, -1.11, 0.73
    elif name.endswith("_ancient"):
        if "asian" in name or "mediterranean" in name:
            return pixels[::-1]
        lx, ly, height = 3.0, -1.36, 0.54
    else:
        lx, ly, height = 3.21, -1.34, 0.65
    lamp = Vector((lx * c - ly * s, lx * s + ly * c, -height)) * kit.PX_PER_UNIT
    u = (W / 2 + lamp.dot(kit.CAM_RIGHT)) * 2 * density
    v = (lamp.dot(kit.CAM_UP) - BOTTOM) * density
    y, x = np.ogrid[: pixels.shape[0], : pixels.shape[1]]
    streak = (
        np.maximum(
            0, 1 - ((x - u) / (12 * density)) ** 2 - ((y - v) / (22 * density)) ** 2
        )
        ** 2
    )
    hot = pixels[:, :, 3]
    hot[:] = np.maximum(hot, streak)
    return pixels[::-1]


def write_texture(path, pixels):
    # A plain RGBA8 PNG, including RGB values under zero alpha.
    def chunk(kind, data):
        return (
            struct.pack(">I", len(data))
            + kind
            + data
            + struct.pack(">I", zlib.crc32(kind + data))
        )

    h, w = pixels.shape[:2]
    header = struct.pack(">2I5B", w, h, 8, 6, 0, 0, 0)
    raw = b"".join(
        b"\0" + row.tobytes() for row in np.rint(pixels * 255).astype("uint8")
    )
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def bake(name, output):
    print("Lighting", name, flush=True)
    scene = kit.reset_scene()
    render_all.STATIC[name][0]()
    render_all._building_pass(scene, name)
    for point in ARCADE_LIGHTS.get(name, ()):
        kit.sphere(
            0.055,
            point,
            kit.solid_emission("arcade_lamp", (1.0, 0.72, 0.36)),
            scale=(1, 1, 1.35),
        )
    bvh, lights, vertices, pigments = geometry()
    frame = frame_for(vertices)
    W, H, BOTTOM = frame
    tree = name.startswith("tree_")
    density = (
        0.375
        if tree
        else 0.5
        if name in render_all.WONDERS
        or name.startswith(("mountain_", "farm", "scaffold_"))
        else 0.75
    )
    ground = shadows(bvh, vertices, frame, density)
    west, east = np.hsplit(ground, 2)
    for group in (west, east):
        if np.any(group.max(axis=(0, 1)) < 0.5 / 255):
            raise ValueError(f"{name} has an empty shadow channel")
    active = np.maximum(west.max(axis=2), east.max(axis=2))
    quay = name.startswith("dockyard_")
    if quay:
        mirror = reflection(bvh, lights, pigments, frame, density, name)
        if not np.any(mirror[:, :, 2]):
            raise ValueError(f"{name} has no visible reflection")
        active = np.maximum(
            active, mirror.reshape(*active.shape, 2, 4).max(axis=(2, 3))
        )
    if not tree:
        faces = surface(bvh, lights, vertices, frame, density * 2)
        if name in ARCADE_LIGHTS and not np.any(faces[:, :, 3] > 0.5):
            raise ValueError(f"{name} has no visible arcade light")
        # Work in shadow texels. Every shadow texel covers 2×2 face texels.
        support = faces.reshape(*[n for d in active.shape for n in (d, 2)], 4)
        active = np.maximum(active, support.max(axis=(1, 3, 4)))
    y, x = np.where(active >= 0.5 / 255)
    x0, y0, x1, y1 = (
        int(x.min()) - 3,
        int(y.min()) - 3,
        int(x.max()) + 4,
        int(y.max()) + 4,
    )
    if min(x0, y0) < 0 or x1 > active.shape[1] or y1 > active.shape[0]:
        raise ValueError(f"{name} needs a larger light frame: {(x0, y0, x1, y1)}")
    strip = np.hstack((west[y0:y1, x0:x1], east[y0:y1, x0:x1]))
    maps = (
        strip if tree else np.vstack((faces[y0 * 2 : y1 * 2, x0 * 2 : x1 * 2], strip))
    )
    if quay:
        maps = np.vstack((maps, mirror[y0:y1, x0 * 2 : x1 * 2]))
    write_texture(output / (name + ".png"), maps)
    # Offset from the ground anchor and extent, all in game world pixels.
    return [
        round(x, 5)
        for x in (
            (x0 + x1) * 0.5 / density - W * 0.5,
            H + BOTTOM - (y0 + y1) * 0.5 / density,
            (x1 - x0) / density,
            (y1 - y0) / density,
        )
    ]


if __name__ == "__main__":
    out, *names = sys.argv[sys.argv.index("--") + 1 :]
    path = Path(out)
    path.mkdir(parents=True, exist_ok=True)
    index = path / "frames.json"
    frames = json.loads(index.read_text()) if names and index.exists() else {}
    for name in names or SUBJECTS:
        frames[name] = bake(name, path)
        index.write_text(json.dumps(frames, sort_keys=True, indent=2) + "\n")
