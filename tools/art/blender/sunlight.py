"""Experimental per-lot lighting data, rendered from the production meshes.

blender -b --factory-startup -P tools/art/blender/sunlight.py -- client/assets/sunlight
World X/Y/Z are the same as kit.py. No camera or ground pad from the beauty
render is baked here. Each PNG is one linear data texture, never sRGB.
"""

from pathlib import Path
import json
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


NAMES = "town_center_large town_center library temple stable barracks university market granary".split()
# In world pixels around the lot origin. The pagoda's spire reaches +195.
W, H, BOTTOM = 864, 384, -128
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
    vertices, faces, emission = [], [], []
    for obj in bpy.context.evaluated_depsgraph_get().objects:
        if obj.type != "MESH" or obj.hide_render or obj.get("pad"):
            continue
        mesh = obj.data
        offset = len(vertices)
        vertices.extend(obj.matrix_world @ v.co for v in mesh.vertices)
        lights = []
        for material in mesh.materials:
            name = material.name.split(".")[0] if material else ""
            lights.append(
                {"river_paper": 0.66, "river_silk": 1.0, "lit panes": 1.0}.get(
                    name, 0.0
                )
            )
        for polygon in mesh.polygons:
            faces.append([i + offset for i in polygon.vertices])
            emission.append(lights[polygon.material_index] if lights else 0.0)
    return BVHTree.FromPolygons(vertices, faces, epsilon=0.00001), emission, vertices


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


def surface(bvh, emission, vertices):
    # Two direct-light terms for the visible surface. The blue channel below
    # stores indirect light. Alpha distinguishes air, opaque faces and lights.
    density = 1.5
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


def shadows(bvh, vertices, density=0.75):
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
    bvh, lights, vertices = geometry()
    tree = name.startswith("tree_")
    density = 0.375 if tree else 0.75
    ground = shadows(bvh, vertices, density)
    west, east = np.hsplit(ground, 2)
    active = np.maximum(west.max(axis=2), east.max(axis=2))
    if not tree:
        faces = surface(bvh, lights, vertices)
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
    for name in names or [s + "_asian" for s in NAMES] + ["tree_0", "tree_1", "tree_2"]:
        frames[name] = bake(name, path)
        index.write_text(json.dumps(frames, sort_keys=True, indent=2) + "\n")
