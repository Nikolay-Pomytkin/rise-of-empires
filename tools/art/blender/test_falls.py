"""Check the casualty poses before rendering their eight headings.

blender -b -t 2 --factory-startup --python-exit-code 1 -P tools/art/blender/test_falls.py
"""

import math
import sys
from pathlib import Path


def check_roll(key, actor, mounted):
    import bpy
    import citizen_sculpt
    from ancient_units import _bits

    count = falls.frame_count(key)
    motion = falls.Motion(actor, mounted, count)
    angles = []
    for step in range(falls.FRAMES):
        motion.pose("fall", step / count)
        angles.append(actor.root.rotation_euler.x)
        if mounted:
            bpy.context.view_layer.update()
            reins = getattr(actor, "reins", actor.horse.reins)
            assert len(reins) == 2, key
            for rein, bit in zip(reins, _bits(actor.horse)):
                assert (rein.matrix_world.translation - bit).length < 1e-4, (key, step, "rein")
        elif step == 7:
            # Idle skinning must not survive the extra knee bend.
            points = [(mesh, i, mesh.vertices[i].co.copy())
                      for mesh, joint, _, weights in actor.bindings if joint in actor.knees
                      for _, group in weights for i, _ in group]
            citizen_sculpt.deform(actor)
            assert points and all((mesh.vertices[i].co - p).length < 1e-5
                                  for mesh, i, p in points), (key, "trouser knee")

    assert abs(angles[0]) < 1e-5 and angles[14] > 1.5, (key, angles)
    assert all(0 <= b - a < .25 for a, b in zip(angles, angles[1:13])), (key, angles)
    assert .04 < angles[12] - angles[13] < .1, (key, "rebound", angles)
    assert .04 < angles[14] - angles[13] < .1, (key, "settle", angles)


def check_entry(key, actor):
    # Work in shot order. The low poses are appended only for storage.
    count = falls.frame_count(key)
    motion = falls.Motion(actor, False, count)
    weapon = getattr(actor, "weapon", None) or getattr(actor, "rifle", None) or actor.gun
    actor.pose("attack", 17 / 18)
    firing = falls.grips(actor, weapon)
    actor.root.scale = (art.CITIZEN_SCALE,) * 3
    head = (actor.root.matrix_basis @ actor.body.matrix_basis @ actor.head.matrix_basis).translation
    heights = []
    for step, cell in enumerate([*range(15, 22), *range(7, 15)]):
        motion.pose("fall", cell / count)
        where = (key, step)
        position = (actor.root.matrix_basis @ actor.body.matrix_basis @ actor.head.matrix_basis).translation
        if step == 0:
            assert (position - head).length < 1e-4, (where, "lost firing stance")
        heights.append(position.z)
        if step <= 7:
            # Neither hand can float away from its stock as it rotates.
            for start, now in zip(firing, falls.grips(actor, weapon)):
                assert abs(now.translation.y) < .006, (where, "grip", now.translation)
                assert abs(now.translation.z - start.translation.z) < .03, (where, "grip", now.translation)
            assert all(abs(j.rotation_euler.y) < math.radians(60) for j in actor.wrists), where
            assert all(abs(j.matrix_basis.to_quaternion().w) > .025 for j in actor.elbows), where
    assert all(-.14 < b - a <= .001 for a, b in zip(heights, heights[1:13])), (key, heights)
    assert heights[-1] < .22, (key, heights)


def check_worker(key, actor):
    import bpy

    def joints():
        bpy.context.view_layer.update()
        return [joint.matrix_world.translation for joint in (actor.head, *actor.knees, *actor.wrists)]

    count = falls.frame_count(key)
    assert count == 22, key
    motion = falls.Motion(actor, False, count, worker=True)
    actor.root.scale = (art.CITIZEN_SCALE,) * 3
    actor.pose("saw", 0)
    start = joints()
    if key == "citizen_industrial":
        actor.pose("mine", 0)
        # The drill has different grips but the same stance.
        assert all((a - b).length < .01 for a, b in zip(start[:3], joints())), key
    heights = []
    for step, cell in enumerate([*range(15, 22), *range(7, 15)]):
        motion.pose("fall", cell / count)
        pose = joints()
        if step == 0:
            assert all((a - b).length < 1e-4 for a, b in zip(start, pose)), key
        if step <= 7:
            assert pose[1].z < .1, (key, step, "lifted knee")
        heights.append(pose[0].z)
    # No head lift before the shoulder hits the ground and rebounds.
    assert all(-.14 < b - a <= .001 for a, b in zip(heights, heights[1:13])), (key, heights)
    assert heights[-1] < .22, (key, heights)


if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import falls
    import render_all as art

    assert falls.FRAMES == 15 and (falls.FRAMES - 1) / falls.FPS == 7 / 13
    for key in sorted(falls.KNEELING):
        art.kit.reset_scene()
        check_entry(key, art.UNITS[key][0]())
        print(key, "low entry passed")
    workers = dict(art.ERA_CITIZENS)
    for culture, make in art.CITIZENS.items():
        workers["citizen" + ("" if culture == "european" else "_" + culture)] = make
    for key, make in workers.items():
        art.kit.reset_scene()
        check_worker(key, make())
        print(key, "worker entry passed")
    for key, make in [("citizen", art.CITIZENS["european"]),
                      ("infantry", art.UNITS["infantry"][0]),
                      ("cavalry", art.UNITS["cavalry"][0]),
                      ("cavalry_ancient", art.UNITS["cavalry_ancient"][0]),
                      ("cavalry_industrial", art.UNITS["cavalry_industrial"][0])]:
        art.kit.reset_scene()
        check_roll(key, make(), key.startswith("cavalry"))
        print(key, "roll passed")
