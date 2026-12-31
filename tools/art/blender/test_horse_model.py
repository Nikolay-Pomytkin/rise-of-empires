"""Check the moving surfaces of the shared horse.

blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/test_horse_model.py
"""

import sys
from pathlib import Path

import bpy
from mathutils.bvhtree import BVHTree

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ancient_units
import army
import kit


def part(joint, name):
    return next(o for o in joint.children if o.name.split(".")[0] == name)


def surface(obj):
    return BVHTree.FromPolygons([obj.matrix_world @ v.co for v in obj.data.vertices],
                                [p.vertices[:] for p in obj.data.polygons])


def check_trot(horse, stride):
    horse.stride_tiles = stride
    travel = stride / .85
    stance = min(.31, .58 / travel)
    rings = sorted((o for o in horse.head.children if o.name.startswith("Torus")), key=lambda o: o.location.y)
    assert len(rings) == len(horse.reins) == 2
    assert len(horse.legs) == 4
    planted = {}
    # Check each of the 16 poses, its midpoint and the loop seam.
    for step in range(33):
        t = step / 32
        horse.pose("walk", t)
        horse.place_reins()
        bpy.context.view_layer.update()
        where = stride, step / 2
        for ring, rein in zip(rings, horse.reins):
            gap = (ring.matrix_world.translation - rein.matrix_world.translation).length
            assert gap < .01, (*where, "missed bit", gap)
        barrel = surface(part(horse.body, "barrel"))
        for upper, lower, front, side in horse.legs:
            limb = surface(part(upper, "forearm" if front else "thigh"))
            hoof = part(lower, "cannon and hoof")
            assert barrel.overlap(limb), (*where, "detached leg", upper.name)
            assert limb.overlap(surface(hoof)), (*where, "open joint", lower.name)
            phase = (t + (0 if front == (side > 0) else .5)) % 1
            if phase <= stance:
                # Follow the flat bottom of the model through stance. Its centre
                # sits just ahead of the point the leg solver keeps planted.
                sole = min(hoof.data.polygons, key=lambda p: p.center.z)
                foot = hoof.matrix_world @ sole.center
                assert abs(foot.z) < .004, (*where, "sole off ground", lower.name, foot.z)
                foot.x += travel * phase
                start = planted.setdefault(lower.name, foot)
                assert (foot - start).length < .006, (*where, "sliding hoof", lower.name)
    assert len(planted) == 4


if __name__ == "__main__":
    kit.reset_scene()
    horse = army.Horse()
    # Paddock horses flick these two pivots independently.
    ears = [o for o in horse.head.children if o.location.z > .09]
    assert len(ears) == 2 and ears[0].location.y * ears[1].location.y < 0
    for stride in (army.Mounted.stride_tiles, ancient_units.GROUND * .85):
        check_trot(horse, stride)
    print("Riding and harness horse joints, soles, bits and ears passed")
