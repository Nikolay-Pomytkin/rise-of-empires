"""Register cloth on the same camera as the game, without rendering new textures.

blender -b --factory-startup -t 3 --python-exit-code 1 -P tools/art/blender/wind.py -- client/assets/data/wind.json

Name some buildings after the file to look at only those and keep the rest.
"""
import json
import math
from pathlib import Path
import sys

import bpy
from mathutils import Vector
from mathutils.bvhtree import BVHTree

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kit
import render_all


def cloth_points(obj):
    """Corners, a sampler and the flag surface for cloth sharing a mesh with the lot."""
    # Standalone flags store the two top corners and drop in local units.
    if "wind_panel" in obj:
        coords = obj["wind_panel"]
        pin = obj.matrix_world @ Vector(coords[:3])
        fly = obj.matrix_world @ Vector(coords[3:6])
        drop = obj.matrix_world.to_3x3() @ Vector((0, 0, coords[6]))
        yield pin, fly, pin - drop, lambda u, v: pin.lerp(fly, u) - v * drop, None
    if "wind_cloth" not in obj.data.attributes:
        return
    tags = obj.data.attributes["wind_cloth"].data
    indices = [v.index for v in obj.data.vertices if tags[v.index].value]
    cloth = [obj.matrix_world @ obj.data.vertices[i].co for i in indices]
    # Lot.flag has ten panels of four strips with eight corners per strip.
    # Use actual surface points for the occlusion rays on undulating cloth.
    stride = 4 * 8
    length = stride * 10
    assert len(cloth) % length == 0
    for start in range(0, len(cloth), length):
        verts = cloth[start:start + length]

        def point(u, v, verts=verts):
            i = int(u * 10) * stride + (8 if v < 0.82 else 24)
            return sum(verts[i:i + 8], Vector()) / 8

        # Use Blender's triangulation of the curved quads for exact depth.
        local = {v: i for i, v in enumerate(indices[start:start + length])}
        faces = [[local[v] for v in tri.vertices] for tri in obj.data.loop_triangles if tri.vertices[0] in local]
        surface = BVHTree.FromPolygons(verts, faces, all_triangles=True)
        yield verts[0], verts[-stride + 1], verts[stride - 1], point, surface


def cloth_rows(scene, deps, obj, cloth, panel):
    """One bit per world pixel, bottom up. Only the foremost fabric counts.

    The sprite has no paint behind the flag. Pin an extra ring of vertices
    so even the triangles adjoining a moving vertex stay inside its outline.
    """
    x, y, dx, dy, h = panel
    left, right = math.floor(min(x, x + dx)), math.ceil(max(x, x + dx))
    bottom, top = math.floor(min(y, y + dy) - h), math.ceil(max(y, y + dy))
    assert right - left < 32

    def fabric(i, j):
        p = (kit.CAM_RIGHT * i + kit.CAM_UP * j) / kit.PX_PER_UNIT
        eye = p - 16 * kit.CAM_FWD
        if cloth is not None:
            flag, *_ = cloth.ray_cast(eye, kit.CAM_FWD)
            if flag is None:
                return False
        hit, pos, _, _, front, _ = scene.ray_cast(deps, eye, kit.CAM_FWD)
        if not hit or front != obj:
            return False
        if cloth is None:
            return True  # A separate flag object.
        # The same lot mesh also contains the roof, mast and other flags.
        # Allow for ray precision, but reject even shallow intersections
        # with the eaves (notably the ancient Mediterranean stable).
        return (flag - pos).length < 0.001

    rows = []
    for j in range(bottom, top + 1):
        row = sum(1 << (i - left) for i in range(left, right + 1) if fabric(i, j))
        rows.append(row & (row << 1) & (row >> 1))
    return [0] + [a & b & c for a, b, c in zip(rows, rows[1:], rows[2:])] + [0]


def panels(scene):
    """Pole top, edge relative to pole, and drop in ground-relative world pixels."""
    bpy.context.view_layer.update()
    deps = bpy.context.evaluated_depsgraph_get()

    def visible(center):
        hit, pos, *_ = scene.ray_cast(deps, center - 12 * kit.CAM_FWD, kit.CAM_FWD)
        return hit and (pos - center).length < 0.05

    for obj in scene.objects:
        if obj.type != "MESH":
            continue
        for pinned, tip, bottom, point, cloth in cloth_points(obj):
            across = tip - pinned
            if abs(across.dot(kit.CAM_RIGHT) * kit.PX_PER_UNIT) < 4.5:
                continue  # Almost edge-on.
            # Skip poles behind the roof, or shorten a partially hidden hem.
            if sum(visible(point((i + 0.5) / 10, 0.45)) for i in range(10)) < 7:
                continue
            height = (pinned - bottom).dot(kit.CAM_UP)
            if sum(visible(point((i + 0.5) / 10, 0.93)) for i in range(10)) < 5:
                height *= 0.65
            panel = [round(n * kit.PX_PER_UNIT, 2) for n in (
                pinned.dot(kit.CAM_RIGHT), pinned.dot(kit.CAM_UP),
                across.dot(kit.CAM_RIGHT), across.dot(kit.CAM_UP), height,
            )]
            yield panel, cloth_rows(scene, deps, obj, cloth, panel)


def write_catalog(out, catalog):
    records = {
        name: [{"frame": panel, "rows": rows} for panel, rows in flags]
        for name, flags in sorted(catalog.items())
    }
    out.write_text("{\n" + ",\n".join(f'    "{k}": {json.dumps(v)}' for k, v in records.items()) + "\n}\n")


def main(out, names):
    catalog = {}
    if names:
        catalog = {
            name: [(flag["frame"], flag["rows"]) for flag in flags]
            for name, flags in json.loads(out.read_text()).items()
            if name not in names
        }
    for name, (build, _, _, team) in sorted(render_all.STATIC.items()):
        if names and name not in names:
            continue
        if not team or name in render_all.WONDERS or name.startswith((
                "gate", "wall", "scaffold_", "farm", "university_class_", "rare_")):
            continue
        scene = kit.reset_scene()
        build()
        flags = list(panels(scene))
        if flags:
            print(name, [sum(r.bit_count() for r in rows) for _, rows in flags], flush=True)
            catalog[name] = flags
    print(f"{sum(map(len, catalog.values()))} flags on {len(catalog)} buildings", flush=True)
    write_catalog(out, catalog)


if __name__ == "__main__":
    path, *only = sys.argv[sys.argv.index("--") + 1:]
    main(Path(path), only)
