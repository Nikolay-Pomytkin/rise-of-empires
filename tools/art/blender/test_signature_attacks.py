"""Check the dressed repeater and matchlock rigs through both shot cycles.

blender -b -t 3 --factory-startup --python-exit-code 1 -P tools/art/blender/test_signature_attacks.py
"""

import math
import os
import sys


def check_repeater(actor, step):
    from mathutils import Vector

    # The live projectile takes over on frame zero. Only the next bolt
    # belongs on the rail, from the front stop back to the firing position.
    loaded = 20 <= step < 36
    assert actor.bolt.hide_render != loaded, step
    nock = actor.bolt.location
    if loaded:
        assert abs(nock.x-actor.magazine.location.x - (.425-.283-.155*math.sin(.57))) < .0001, step
    else:
        assert abs(nock.x-.425) < .0001, step
    for arm, side, cord in actor.prods:
        tip = arm.matrix_basis @ Vector((-.127, side*.426, 0))
        assert (cord.location-tip).length < .0001, step
        assert (cord.matrix_basis @ Vector((0, 0, 1))-nock).length < .0001, step
        assert abs(cord.scale.z-.426) < .0001, step

    stock = actor.weapon.matrix_basis
    lever = stock @ actor.lever.matrix_basis
    grips = ((lever, (0, -.098, .27), 1), (stock, (.311, .018, -.077), 0))
    tip = actor.body.matrix_basis @ stock @ Vector((.593, 0, .034))
    return grips, tip, .425-nock.x


def check_matchlock(actor, step):
    from mathutils import Vector

    for effect, shown in ((actor.flash, step % 36 < 2), (actor.smoke, 2 <= step < 16)):
        assert all(o.hide_render != shown for o in (effect, *effect.children_recursive)), step
    weapon = actor.weapon.matrix_basis
    axe = weapon @ actor.axe.matrix_basis
    gun = weapon @ actor.gun.matrix_basis
    rest = actor.body.matrix_basis @ axe
    assert (rest.translation-Vector((.466, -.162, 0))).length < .0001, step
    assert (rest @ Vector((0, -.06, 1.055))-actor.FORK).length < .0001, step
    # Recoil lifts the fore-end free before it settles onto the same rest.
    fork = (actor.body.matrix_basis @ gun).inverted() @ actor.FORK
    assert abs(fork.y) < .0001, step
    if not step or step >= 12:
        assert abs(fork.z) < .0001, step
    grips = ((gun, (.242, -.041, -.055), 2), (axe, (-.01, .006, .799), 2))
    tip = actor.body.matrix_basis @ gun @ actor.flash.location
    return grips, tip, -fork.z


def check_attack(key, actor, scale, check_weapon, attachment):
    from mathutils import Vector
    import kit

    joints = (*actor.arms, *actor.elbows, *actor.wrists, actor.body, actor.head)
    feet, poses, travel, tips = [], [], [], []
    peak = 0
    for step in range(37):
        # Include all in-between poses and both sides of the loop seam.
        actor.pose("attack", step/36)
        grips, tip, action = check_weapon(actor, step)
        tips.append(tip)
        travel.append(action)
        turns = [part.matrix_basis.to_quaternion() for part in joints]
        for i, (frame, point, axis) in enumerate(grips):
            where = (key, step, i)
            sole = actor.legs[i].matrix_basis @ actor.knees[i].matrix_basis @ actor.ankles[i].matrix_basis
            if not step:
                feet.append(sole.translation)
            assert abs(sole.translation.z) < .0001 and (sole.translation-feet[i]).length < .0001, where
            assert sole.to_3x3().col[2].z > .9999, where
            hand = actor.arms[i].matrix_basis @ actor.elbows[i].matrix_basis @ actor.wrists[i].matrix_basis
            assert not actor.hands[i][0].hide_render, where
            assert (hand.translation - frame @ Vector(point)).length < .0001, where
            assert hand.to_3x3().col[0].dot(frame.to_3x3().col[axis]) > .9999, where
            # The skinned shoulder and elbow blend along the shortest
            # rotation. Crossing 180° would turn the sleeve inside out.
            assert min(abs(turns[i].w), abs(turns[2+i].w)) > .06, where
            assert turns[4+i].angle < math.radians(35), where

        for offset in (1, 2):
            if step < offset:
                continue
            for joint, a, b in zip(joints, poses[-offset], turns):
                delta = math.degrees(2 * math.acos(min(1, abs(a.dot(b)))))
                assert delta < 12 * offset, (key, step, joint.name, delta)
                if offset == 2:
                    peak = max(peak, delta)
        poses.append(turns)

    assert all(abs(a.dot(b)) > .99999 for a, b in zip(poses[0], poses[-1])), key
    assert len({tuple(round(x, 5) for x in pose[6]) for pose in poses[:-1:2]}) == 18, key
    assert (tips[34]-tips[0]).length < .006 and (tips[36]-tips[0]).length < .0001, key
    if key == "archer_chinese":
        assert all(a < b for a, b in zip(travel[20:34], travel[21:35])) and travel[34] > .16, key
    else:
        assert travel[4] > .1 and tips[4].z > tips[0].z + .2, key

    # Project into the height/forward/lateral convention of arrows.rs.
    x, y, z = tips[0] * (scale * kit.PX_PER_UNIT)
    projected = (z * kit.CAM_UP.z, x, y)
    assert all(abs(a-b) < .5 for a, b in zip(projected, attachment)), (key, projected)
    print(f"{key} passed, peak joint step {peak:.1f}°, release {tuple(round(v, 2) for v in projected)}")


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import render_all

    for key, check, attachment in (
        ("archer_chinese", check_repeater, (33, 28, -3.5)),
        ("archer_russians", check_matchlock, (36, 54, -8.5)),
    ):
        render_all.kit.reset_scene()
        make, _, _, scale = render_all.UNITS[key]
        check_attack(key, make(), scale, check, attachment)
