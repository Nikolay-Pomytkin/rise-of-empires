"""Pose checks only. Run from the repository root with
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/test_rider_bow.py
"""

import math
import os
import sys


def check_bow(where, actor):
    from mathutils import Vector

    step = where[1]
    loaded = 16 <= step < 36  # Nock at 8/18, release at 0.
    assert all(obj.hide_render != loaded for obj in (actor.arrow, *actor.arrow.children_recursive)), where
    rest = Vector((-actor.BRACE, 0, 0))
    nock = actor.arrow.location if loaded else rest
    assert abs(nock.y) + abs(nock.z) < .0001, where
    for cord, (limb, tip, _) in zip(actor.strings, actor.limbs):
        assert (cord.location - limb.matrix_basis @ tip).length < .0001, where
        assert (cord.matrix_basis @ Vector((0, 0, 1)) - nock).length < .0001, where
        assert abs(cord.scale.z - (tip-rest).length) < .0001, where
    return -nock.x


def check_attack(name, unit):
    from mathutils import Vector

    actor = getattr(unit, "rider", getattr(unit, "archer", unit))
    sword = hasattr(actor, "sword")
    joints = (*actor.arms, *actor.elbows, *actor.wrists, actor.body, actor.head)
    poses, reach, draw, fingers = [], [], [], []
    worst, seam, grip_error, right_arm = 0, 0, 0, 0
    for step in range(37):
        # Sample the actual dressed rig, every half pose through the seam.
        unit.pose("attack", step / 36)
        where = (name, step)
        body = actor.body.matrix_basis
        if not sword:
            draw.append(check_bow(where, actor))
        turns = [part.matrix_basis.to_quaternion() for part in joints]
        for offset in (1, 2):
            if step < offset:
                continue
            for joint, a, b in zip(joints, poses[-offset], turns):
                angle = math.degrees(2 * math.acos(min(1, abs(a.dot(b)))))
                assert angle < 20 * offset, (where, joint.name, offset, angle)
                if offset == 2:
                    worst = max(worst, angle)
                    if joint == actor.arms[0]:
                        right_arm = max(right_arm, angle)
                    if step == 36:
                        seam = max(seam, angle)
        poses.append(turns)
        for i in range(2):
            # The skin blends along the shorter arc. Don't cross 180°
            # between the upper and lower arm or the sleeve will flip.
            assert min(abs(turns[i].w), abs(turns[2+i].w)) > .06, where
            assert turns[4+i].angle < math.radians(60), where
            assert not actor.hands[i][0].hide_render, where
            hand = actor.arms[i].matrix_basis @ actor.elbows[i].matrix_basis @ actor.wrists[i].matrix_basis
            if sword:
                if i:
                    shield = actor.shield.matrix_basis
                    target = shield @ Vector((-actor.SHIELD_GRIP, 0, 0))
                    axis = shield.to_3x3().col[1]
                else:
                    blade = actor.sword.matrix_basis
                    target, axis = blade.translation, blade.to_3x3().col[0]
                    tip = body @ blade @ Vector((.58, 0, 0))
                    assert tip.y < -.2, where
                    reach.append(tip.x)
            else:
                bow = actor.bow.matrix_basis
                axis = bow.to_3x3().col[2]
                target = bow.translation
                if not i:
                    fingers.append((body @ hand).translation)
                    if actor.arrow.hide_render:
                        continue
                    target = bow @ actor.arrow.location
            assert (hand.translation - target).length < .0001, where
            error = (hand.to_3x3().col[0] - axis).length
            assert error < .0001, (where, i, error)
            grip_error = max(grip_error, error)

    assert all(abs(a.dot(b)) > .99999 for a, b in zip(poses[0], poses[-1])), name
    assert seam < 20, name
    if sword:
        assert reach[18] == max(reach[::2]) and reach[18] - reach[0] > .65, name
        assert len({round(x, 5) for x in reach[:-1:2]}) == 18, name
    else:
        assert abs(draw[16] - actor.BRACE) < .0001, name
        assert all(draw[i] < draw[i+1] for i in range(16, 32)), name
        assert draw[34] > .44 and abs(draw[34] - draw[32]) < .0001, name
        assert fingers[6].x < fingers[0].x - .12 and (fingers[34] - fingers[0]).length < .035, name
    print(f"{name} passed, peak joint step {worst:.1f}°, right upper arm {right_arm:.1f}°, "
          f"seam {seam:.1f}°, grip axis error {grip_error:.2g}", flush=True)


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import render_all

    for key in sorted(render_all.BOW_SHOTS | render_all.SWORD_RIDERS):
        render_all.kit.reset_scene()
        check_attack(key, render_all.UNITS[key][0]())
