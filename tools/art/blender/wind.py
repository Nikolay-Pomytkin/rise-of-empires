"""Register cloth on the same camera as the game, without rendering new textures.

blender -b --factory-startup -t 3 --python-exit-code 1 -P tools/art/blender/wind.py -- client/assets/data/wind.json
"""
import json
from pathlib import Path
import sys

import bpy
from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kit
import render_all


def cloth_points(obj):
    """Pin, fly, bottom, and a point on the cloth at each (u, v)."""
    # Standalone flags store the two top corners and drop in local units.
    if "wind_panel" in obj:
        coords = obj["wind_panel"]
        pin = obj.matrix_world @ Vector(coords[:3])
        fly = obj.matrix_world @ Vector(coords[3:6])
        drop = obj.matrix_world.to_3x3() @ Vector((0, 0, coords[6]))
        yield pin, fly, pin - drop, lambda u, v: pin.lerp(fly, u) - v * drop
    if "wind_cloth" not in obj.data.attributes:
        return
    tags = obj.data.attributes["wind_cloth"].data
    cloth = [obj.matrix_world @ v.co for v in obj.data.vertices if tags[v.index].value]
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

        yield verts[0], verts[-stride + 1], verts[stride - 1], point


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
        for pinned, tip, bottom, point in cloth_points(obj):
            across = tip - pinned
            if abs(across.dot(kit.CAM_RIGHT) * kit.PX_PER_UNIT) < 4.5:
                continue  # Almost edge-on.
            # Skip poles behind the roof, or shorten a partially hidden hem.
            if sum(visible(point((i + 0.5) / 10, 0.45)) for i in range(10)) < 7:
                continue
            height = (pinned - bottom).dot(kit.CAM_UP)
            if sum(visible(point((i + 0.5) / 10, 0.93)) for i in range(10)) < 5:
                height *= 0.65
            yield [round(n * kit.PX_PER_UNIT, 2) for n in (
                pinned.dot(kit.CAM_RIGHT), pinned.dot(kit.CAM_UP),
                across.dot(kit.CAM_RIGHT), across.dot(kit.CAM_UP), height,
            )]


def main(out):
    catalog = {}
    for name, (build, _, _, team) in sorted(render_all.STATIC.items()):
        if not team or name in render_all.WONDERS or name.startswith((
                "gate", "wall", "scaffold_", "farm", "university_class_", "rare_")):
            continue
        scene = kit.reset_scene()
        build()
        flags = list(panels(scene))
        if flags:
            print(name, flags, flush=True)
            catalog[name] = flags
    print(f"{sum(map(len, catalog.values()))} flags on {len(catalog)} buildings", flush=True)
    out.write_text("{\n" + ",\n".join(f'    "{k}": {json.dumps(v)}' for k, v in catalog.items()) + "\n}\n")


if __name__ == "__main__":
    main(Path(sys.argv[-1]))
