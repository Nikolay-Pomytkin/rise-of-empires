"""Pose checks only. Run from the repository root with
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/test_melee.py
"""

import os
import sys


def check_attack(name, rig):
    from mathutils import Vector

    # Check the baked poses and the halfway points, including the loop seam.
    reach, feet, previous = [], [], None
    for step in range(37):
        rig.pose("attack", step / 36)
        where = (name, step)
        assert not hasattr(rig, "mallet"), (*where, "soldier carrying citizen mallet")
        weapon = rig.spear if hasattr(rig, "spear") else rig.weapon
        frame = weapon.matrix_basis
        reach.append((rig.body.matrix_basis @ frame).translation.x)
        for i in range(2):
            sole = rig.legs[i].matrix_basis @ rig.knees[i].matrix_basis @ rig.ankles[i].matrix_basis
            if step == 0:
                feet.append(sole.translation)
            assert abs(sole.translation.z) < .0001 and (sole.translation - feet[i]).length < .0001, where
            assert sole.to_3x3().col[2].z > .9999, where

            upper, elbow, wrist = rig.arms[i], rig.elbows[i], rig.wrists[i]
            hand = upper.matrix_basis @ elbow.matrix_basis @ wrist.matrix_basis
            assert not rig.hands[i][0].hide_render, where
            # Sleeve and forearm skinning use the short rotation about
            # each joint. Crossing 180 degrees flips the intermediate rings.
            assert abs(elbow.rotation_euler.to_quaternion().w) > .06, where
            grip, axis = frame.translation, frame.to_3x3().col[0]
            if i and hasattr(rig, "shield"):
                shield = rig.shield.matrix_basis
                grip = shield @ Vector((-getattr(rig, "SHIELD_GRIP", 0), 0, 0))
                axis = shield.to_3x3().col[1]
            elif i:
                spacing = (hand.translation - grip).dot(axis)
                if name == "infantry_japanese":
                    assert abs(spacing + .127) < .0001, where
                else:
                    assert .35 < spacing < .52, where
                grip += spacing * axis
            assert (hand.translation - grip).length < .0001, where
            assert hand.to_3x3().col[0].dot(axis) > .9999, where

        turns = [joint.rotation_euler.to_quaternion() for joint in (*rig.arms, *rig.elbows, *rig.wrists)]
        if previous:
            assert all(abs(a.dot(b)) > .94 for a, b in zip(previous, turns)), where
        previous = turns
    assert abs(reach[0] - reach[-1]) < .0001, name
    assert max(reach) - min(reach) > .35 and 17 <= reach.index(max(reach)) <= 22, name
    assert len({round(x, 5) for x in reach[:-1:2]}) == 18, name


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import render_all

    for key in sorted(render_all.MELEE_FOOT):
        render_all.kit.reset_scene()
        check_attack(key, render_all.UNITS[key][0]())
        print(f"{key} attack passed")
