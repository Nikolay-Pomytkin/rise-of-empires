"""Check each dressed Fusilier, Rifleman and Dragoon at half-frame intervals.

blender -b -t 3 --factory-startup --python-exit-code 1 -P tools/art/blender/test_industrial_attacks.py
"""

import math
import os
import sys


def check_attack(key, unit, scale):
    from mathutils import Vector
    import bpy
    import kit

    actor = getattr(unit, "rider", unit)
    mounted = actor != unit
    firing = hasattr(actor, "flash")
    feet, poses, tips = [], [], []
    joints = (*actor.arms, *actor.elbows, *actor.wrists, actor.body, actor.head)
    worst = 0
    for step in range(37):
        unit.pose("attack", step/36)
        where = key, step
        frame = step/2 % 18
        if mounted:
            weapon = actor.spear.matrix_basis @ actor.shaft.matrix_basis
            support = (actor.GRIP + actor.FORE, 0, -.008)
        elif firing:
            weapon = actor.rifle.matrix_basis
            support = (actor.SUPPORT, 0, -.009)
        else:
            weapon = actor.spear.matrix_basis
            support = (actor.FORE, 0, 0)

        for i in (0, 1):
            hand = actor.arms[i].matrix_basis @ actor.elbows[i].matrix_basis @ actor.wrists[i].matrix_basis
            assert not actor.hands[i][0].hide_render, where
            assert hand.to_3x3().col[0].dot(weapon.to_3x3().col[0]) > .9999, where
            if i:
                target = weapon @ Vector(support)
            elif not firing:
                target = weapon.translation
            elif mounted:
                if frame == 9:
                    target = Vector(actor.CARTRIDGES)
                elif frame in (6, 12):
                    target = weapon @ Vector((.305 if frame == 6 else .313, 0, -.007))
                elif frame <= 2 or frame >= 16:
                    target = weapon @ Vector((actor.GRIP, 0, -.007))
                else:
                    continue
            elif 4 <= frame <= 6 or 11 <= frame <= 13:
                target = weapon @ actor.bolt.matrix_basis @ Vector((-.025, -.056, -.01))
            elif frame == 9:
                target = Vector(actor.POUCH)
            elif frame <= 2 or frame >= 15:
                target = weapon @ Vector((actor.GRIP, 0, -.012))
            else:
                continue
            assert (target-hand.translation).length < .0001, (where, i, "grip")

        for i in (0, 1):
            foot = actor.legs[i].matrix_basis @ actor.knees[i].matrix_basis @ actor.ankles[i].matrix_basis
            if not step:
                feet.append(foot.translation)
            assert (foot.translation-feet[i]).length < .0001, (where, i, "slip")
            if not mounted and (i or not firing):
                assert abs(foot.translation.z) < .0001 and foot.to_3x3().col[2].z > .9999, where

        turns = [joint.matrix_basis.to_quaternion() for joint in joints]
        assert all(abs(q.w) > .06 for q in turns[:4]), (where, "sleeve flip")
        if step:
            for joint, a, b in zip(joints, poses[-1], turns):
                angle = math.degrees(2 * math.acos(min(1, abs(a.dot(b)))))
                assert angle < 22, (where, joint.name, angle)
                worst = max(worst, angle)
        poses.append(turns)

        if firing:
            assert all(o.hide_render == (frame >= 1) for o in (actor.flash, *actor.flash.children_recursive)), where
            if not mounted:
                travel = .3 - actor.bolt.location.x
                if 6 <= frame <= 11:
                    assert abs(travel-.065) < .0001, where
                if frame <= 4 or frame >= 13:
                    assert abs(travel) < .0001, where
            if not step:
                # Including saddle height and the horse's transform.
                bpy.context.view_layer.update()
                x, y, z = actor.flash.matrix_world.translation * (scale * kit.PX_PER_UNIT)
                tip = (z*kit.CAM_UP.z, x, y)
                expected = (50.59, 33.11, -6.23) if mounted else (28.25, 40.73, -6.28)
                assert all(abs(a-b) < .01 for a, b in zip(tip, expected)), (where, tip)
            end = actor.flash.location
        else:
            end = Vector((actor.MUSKET - actor.GRIP_FIGHT, 0, .032))
        tips.append(actor.body.matrix_basis @ weapon @ end)

    assert all(abs(a.dot(b)) > .99999 for a, b in zip(poses[0], poses[-1])), key
    assert len({tuple(round(x, 5) for x in tip) for tip in tips[:-1:2]}) == 18, key
    if firing:
        assert tips[4].z > tips[0].z + .1 and (tips[34]-tips[0]).length < .012, key
        unit.pose("idle", 0)
        assert actor.flash.hide_render, key
    else:
        assert tips[18].x - tips[8].x > .45 and max(p.x for p in tips)-tips[18].x < .02, key
    print(f"{key} passed, largest half-frame turn {worst:.1f}°")


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import render_all

    for name in sorted(render_all.BAYONETS | render_all.MARKSMEN):
        if name.endswith("_industrial"):
            render_all.kit.reset_scene()
            make, _, _, size = render_all.UNITS[name]
            check_attack(name, make(), size)
