"""Run with blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/test_lancer.py"""

import math
import os
import sys


def check_lance():
    from mathutils import Vector
    from mathutils.bvhtree import BVHTree
    from signature_horse_ship import Gendarme
    from woodcutting import palm_offset

    unit = Gendarme()
    rider = unit.rider
    weapon = next(o for o in rider.lance.children if o.name.startswith("lance"))
    armour = [o for o in rider.arms[0].children_recursive
              if o.name.startswith(("vambrace", "pauldron", "forearm", "Torus"))]
    assert len(armour) >= 5

    def local(part):
        if part.parent == rider.body:
            return part.matrix_basis
        return local(part.parent) @ part.matrix_basis

    def mesh(part):
        frame = local(part)
        return BVHTree.FromPolygons([frame @ v.co for v in part.data.vertices],
                                    [tuple(p.vertices) for p in part.data.polygons])

    reach, poses = [], []
    joints = (*rider.arms, *rider.elbows, *rider.wrists, rider.lance, rider.body)
    for i in range(37):
        unit.pose("attack", i / 36)
        hand = local(rider.wrists[0])
        lance = rider.lance.matrix_basis
        assert (hand @ palm_offset(-1) - lance.translation).length < .0001, i
        assert (hand.to_3x3().col[0] - lance.to_3x3().col[0]).length < .0001, i
        assert rider.wrists[0].matrix_basis.to_quaternion().angle < math.radians(30), i
        stave = mesh(weapon)
        for part in armour:
            assert not stave.overlap(mesh(part)), (i, part.name)
        body = unit.horse.body.matrix_basis @ rider.root.matrix_basis @ rider.body.matrix_basis
        reach.append((body @ lance @ Vector((1.581, 0., 0.))).x)
        pose = [joint.matrix_basis.to_quaternion() for joint in joints]
        if poses:
            for joint, a, b in zip(joints, poses[-1], pose):
                assert abs(a.dot(b)) > math.cos(math.radians(7.5)), (i, joint.name)
        poses.append(pose)
    assert all(abs(a.dot(b)) > .99999 for a, b in zip(poses[0], poses[-1]))
    assert reach[18] == max(reach[::2]) and reach[18] - reach[0] > .85
    print("Gendarme grip, armour clearance, strike and recovery passed")


def check_trot():
    import army
    import ancient_units
    import kit
    from mathutils import Vector

    horse = army.Horse(kit.empty("riding horse"))
    for stride in (army.Mounted.stride_tiles, ancient_units.GROUND * .85):
        horse.stride_tiles = stride
        travel = stride / .85
        stance = min(.31, .58 / travel)
        heights = []
        for i in range(128):
            t = i / 128
            horse.pose("walk", t)
            heights.append(horse.body.location.z)
            for upper, lower, front, side in horse.legs:
                phase = (t + (0 if front == (side > 0) else .5)) % 1.
                if phase > stance:
                    continue
                tip = Vector((.035, 0, -.36 if front else -.4))
                hoof = horse.body.matrix_basis @ upper.matrix_basis @ lower.matrix_basis @ tip
                planted = upper.location + lower.location + tip
                planted.x += travel * (stance / 2 - phase)
                assert (hoof - planted).length < .0001, (stride, i, front, side)
        # Each diagonal supports the horse once per cycle.
        dips = [i for i, z in enumerate(heights) if heights[i-1] > z <= heights[(i+1) % 128]]
        assert len(dips) == 2 and dips[1] - dips[0] == 64, (stride, dips)
        assert abs(dips[0] / 128 - stance / 2) < 1 / 128
    print("Riding horse and chariot trot passed")


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import kit
    kit.reset_scene()
    check_lance()
    check_trot()
