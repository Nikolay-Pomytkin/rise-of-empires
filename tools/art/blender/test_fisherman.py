"""Check the cast without rendering. From the repository root run
blender -b -t 2 --factory-startup --python-exit-code 1 -P tools/art/blender/test_fisherman.py
"""

import math
import os
import sys


def check():
    import bpy
    import kit
    import models
    import unit_finish
    from mathutils import Vector

    kit.reset_scene()
    boat = models.FishingBoat()
    motion = unit_finish.Swell(boat, "fishing_boat")
    man = boat.man
    joints = (man.body, *man.arms, *man.elbows)

    def pose(name, t):
        motion.pose(name, t)
        bpy.context.view_layer.update()

    def seated(name):
        pose(name, .25)
        assert boat.line.hide_render and all(net.hide_render for net in boat.nets.values())
        return [part.matrix_world.copy() for part in (*joints, *man.legs, *man.knees)]

    before = {name: seated(name) for name in ("idle", "sail")}
    positions, turns, soles = [], [], []
    stages = set()
    # Include in-between poses and the wrap to the next cast.
    for i in range(37):
        pose("fish", i / 36)
        hip = (man.legs[0].matrix_world.translation + man.legs[1].matrix_world.translation) * .5
        waist = man.body.matrix_world @ Vector((0, 0, man.HIP_Z))
        assert (hip - waist).length < 1e-5, ("separated waist", i)
        for j, knee in enumerate(man.knees):
            planted = boat.float.matrix_world.inverted() @ knee.matrix_world @ Vector((0, 0, -man.SHIN))
            if not i:
                soles.append(planted)
            assert abs(planted.z - .045) < 1e-5 and (planted - soles[j]).length < 1e-5, ("foot slip", i)

        # The centre of each mitten is on the bent forearm. In the air
        # and water the visible hand line must start at the right mitten.
        (stage, net), = [(k, v) for k, v in boat.nets.items() if not v.hide_render]
        stages.add(stage)
        hands = [elbow.matrix_world @ Vector((.003, 0, man.ELBOW - .505)) for elbow in man.elbows]
        if boat.line.hide_render:
            assert stage in ("bunch", "lift")
            assert max((p - net.matrix_world.translation).length for p in hands) < .085, ("net grip", i)
        else:
            assert (hands[0] - boat.line.matrix_world.translation).length < .006, ("line grip", i)
            end = boat.line.matrix_world @ Vector((0, 0, 1))
            if stage == "air":
                apex = net.matrix_world @ Vector((0, 0, .11))
                assert (end - apex).length < 1e-5, ("line misses airborne net", i)
            else:
                assert (end - net.matrix_world.translation).length < .06, ("line misses net", i)

        positions.append(man.body.matrix_world @ Vector((0, 0, man.HEAD)))
        turns.append([p.matrix_basis.to_quaternion() for p in joints])
        if i:
            for a, b in zip(turns[i - 1], turns[i]):
                assert abs(a.dot(b)) > math.cos(math.radians(20) / 2), ("arm jump", i)

    assert stages == set(boat.nets)
    assert (positions[0] - positions[-1]).length < 1e-5
    steps = [(b - a).length * kit.PX_PER_UNIT for a, b in zip(positions[::2], positions[2::2])]
    assert max(steps) < 6 and steps[-1] < 3.5, ("head jump", steps)
    for name, start in before.items():
        assert seated(name) == start, ("cast leaked into", name)
    print(f"Fisherman passed. Head travel at most {max(steps):.2f} world pixels, {steps[-1]:.2f} at wrap.")


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    check()
