"""Check the dressed slingers without rendering. From the repository root run
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/test_slinger.py
"""

import math
import os
import sys


def mesh(obj):
    from mathutils.bvhtree import BVHTree

    return BVHTree.FromPolygons([obj.matrix_world @ v.co for v in obj.data.vertices],
                                [face.vertices[:] for face in obj.data.polygons])


def check_attack(name, rig):
    import bpy
    from mathutils import Vector
    from ancient_units import SLING
    from woodcutting import palm_offset

    def end(rod):
        return rod.matrix_basis @ Vector((0, 0, 1))

    kept, released = rig.cords
    tip = rig.loose_end
    length = math.hypot(SLING, .03)
    joints = (*rig.arms, *rig.elbows, *rig.wrists, rig.body, rig.head)
    poses, pouches, tips = [], [], []
    peak, travel = 0, 0
    for step in range(37):
        # Baked poses, in-betweens and the wrap from 17 to 0.
        rig.pose("attack", step / 36)
        bpy.context.view_layer.update()
        where = (name, step / 2)
        pouch = rig.pouch.matrix_basis
        grip = rig.wrists[0].matrix_world @ palm_offset(-1)
        assert (kept.matrix_world.translation - grip).length < .0001, where
        assert mesh(kept).overlap(mesh(rig.hands[0][0])), where
        assert (end(kept) - pouch @ Vector((-.03, 0, 0))).length < .0001, where
        assert (released.location - pouch @ Vector((.03, 0, 0))).length < .0001, where
        assert (end(released) - tip.location).length < .0001, where
        assert abs(kept.scale.z - length) < .0001, where
        assert abs(released.scale.z + tip.scale.z - length) < .0001, where
        if step == 6:
            assert (end(tip) - kept.location).length > .45, where
        if step == 0 or step >= 14:
            assert (end(tip) - kept.location).length < .0001, where

        # The new stone touches the bag and the fingers at pickup. The
        # very same point must meet the loaded sling on the handoff.
        assert rig.held_stone.hide_render != (6 <= step < 16), where
        assert rig.stone.hide_render != (16 <= step < 36), where
        if 6 <= step <= 16:
            held = mesh(rig.held_stone)
            assert held.overlap(mesh(rig.hands[1][0])), where
            if step == 6:
                bag = next(o for o in rig.body.children if o.name == "satchel")
                assert any(held.overlap(mesh(o)) for o in bag.children), where
            if step == 16:
                assert (rig.held_stone.location - rig.stone.location).length < .0001, where
        if step >= 16:
            assert (rig.stone.location - pouch @ Vector((0, 0, -.025))).length < .0001, where
        if step in (0, 36):
            assert (rig.stone.location - Vector((.41, -.27, 1.55))).length < .0001, where

        turns = [joint.matrix_basis.to_quaternion() for joint in joints]
        assert all(abs(q.w) > .06 for q in turns), (where, "skin flip")
        for offset in (1, 2):
            if step < offset:
                continue
            angle = max(math.degrees(2*math.acos(min(1, abs(a.dot(b)))))
                        for a, b in zip(poses[-offset], turns))
            distance = (pouch.translation - pouches[-offset]).length
            assert angle < 14*offset, (where, angle)
            assert distance < .185*offset, (where, distance)
            assert (end(tip) - tips[-offset]).length < .23*offset, where
            if offset == 2:
                peak, travel = max(peak, angle), max(travel, distance)
        poses.append(turns)
        pouches.append(pouch.translation.copy())
        tips.append(end(tip))

    assert all(abs(a.dot(b)) > .99999 for a, b in zip(poses[0], poses[-1])), name
    assert (pouches[0] - pouches[-1]).length < .0001, name
    assert len({tuple(p) for p in pouches[:-1:2]}) == 18, name
    assert pouches[-3].x < pouches[0].x < pouches[2].x, name
    print(f"{name} passed, peak joint step {peak:.1f}°, pouch step {travel:.3f}", flush=True)


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import render_all

    for key in sorted(render_all.SLINGERS):
        render_all.kit.reset_scene()
        check_attack(key, render_all.UNITS[key][0]())
