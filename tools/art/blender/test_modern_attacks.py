"""Check both firing rates and the three close combat attacks on the dressed actor.

blender -b -t 3 --factory-startup --python-exit-code 1 -P tools/art/blender/test_modern_attacks.py
"""

import math
import os
import sys


def check_attack(name, actor, scale):
    from mathutils import Vector
    from miniature_citizen import TOE
    import kit
    import modern_units as modern

    firing = hasattr(actor, "bipod")
    if firing:
        shots = (0, 5, 9) if name == "archer_legion_gunner" else (0, 2, 5)
        flashes = actor.flashes if hasattr(actor, "flashes") else [actor.flash]
        assert len(actor.cases) == len(shots)
        contacts = ((.27, 0, -.07), (.523, 0, -.032))
    elif hasattr(actor, "gun"):
        contacts = ((.27, 0, -.064), (.55, 0, -.034))
        tip = Vector((1.01, 0, -.015))
    else:
        contacts = ((0, 0, 0), (.269, 0, .002))
        # Bersagliere leads with the blade and Evzone with the butt plate.
        tip = Vector((.768, 0, .001) if actor.bayonet else (-.28, 0, -.036))

    def body_frame(obj):
        if obj.parent == actor.body:
            return obj.matrix_basis
        return body_frame(obj.parent) @ obj.matrix_basis

    feet, pads, reach, heights = [], [], [], []
    previous, worst = None, 0
    for step in range(37):
        actor.pose("attack", step / 36)
        where = name, step
        weapon = body_frame(actor.gun if hasattr(actor, "gun") else actor.weapon)
        world = actor.body.matrix_basis @ weapon
        reach.append(world.translation.x if firing else (world @ tip).x)
        for i in (0, 1):
            hand = body_frame(actor.wrists[i])
            assert (hand.translation - weapon @ Vector(contacts[i])).length < .0001, (where, i, "contact")
            assert not actor.hands[i][0].hide_render, (where, i, "closed grip")
            axis = weapon.to_3x3().col[0]
            if not i and hasattr(actor, "gun"):
                angle = .3 if firing else .32
                axis = weapon.to_3x3() @ Vector((math.sin(angle), 0, math.cos(angle)))
            assert hand.to_3x3().col[0].dot(axis) > .9999, (where, i, "grip axis")
            assert abs(actor.wrists[i].rotation_euler.y) < math.radians(52), (where, i, "wrist")
            foot = actor.legs[i].matrix_basis @ actor.knees[i].matrix_basis @ actor.ankles[i].matrix_basis
            toe = foot @ Vector((TOE[0], 0, 0))
            if not step:
                feet.append(toe)
            assert abs(toe.z) < .0001 and (toe - feet[i]).length < .0001, (where, i, "foot", toe)
            if i or not firing:
                assert foot.to_3x3().col[2].z > .9999, (where, i, "flat sole")

        joints = (*actor.arms, *actor.elbows, *actor.wrists)
        turns = [joint.matrix_basis.to_quaternion() for joint in joints]
        # Shortest-arc skinning must never cross a half turn at the elbow.
        for joint, q in zip(joints, turns):
            assert abs(q.w) > .06, (where, joint.name, "skin flip")
        if previous:
            for joint, a, b in zip(joints, previous, turns):
                angle = math.degrees(2 * math.acos(min(1, abs(a.dot(b)))))
                assert angle < 20, (where, joint.name, angle)
                worst = max(worst, angle)
        previous = turns

        if firing:
            for i, (leg, _) in enumerate(actor.bipod):
                pad = world @ leg.matrix_basis @ Vector((.26, 0, 0))
                if not step:
                    pads.append(pad)
                assert abs(pad.z - .012) < .0001 and (pad - pads[i]).length < .0001, (where, "pad", pad)
            muzzle = world @ Vector((modern.LMG, 0, .008))
            if not step:
                # Both gunners share the same attachment in arrows.rs.
                x, y, z = muzzle * (scale * kit.PX_PER_UNIT)
                projected = (z*kit.CAM_UP.z, x, y)
                expected = (26.28, 41.07, -8.07)
                assert all(abs(a-b) < .01 for a, b in zip(projected, expected)), (where, projected)
            heights.append(muzzle.z)
            age = step / 2 % 18
            lit = [f for f in flashes if not f.hide_render]
            assert len(lit) == int(math.floor(age) in shots), where
            for flash in lit:
                assert (world @ flash.location - muzzle).length < .0001, (where, "muzzle")
            for case, shot in zip(actor.cases, shots):
                if age == shot:
                    assert not case.hide_render and (case.location - world @ Vector(modern.PORT)).length < .0001, where
                if age == 17:
                    assert case.hide_render, where

    assert len({round(x, 6) for x in reach[:-1:2]}) == 18, (name, reach)
    assert abs(reach[0] - reach[-1]) < .0001
    if firing:
        for shot in shots:
            assert heights[2 * shot + 2] > heights[2 * shot] + .025, (name, shot, "kick")
        assert abs(heights[34] - heights[0]) < .005, (name, "aim")
        actor.pose("idle", 0)
        assert all(obj.hide_render for obj in [*flashes, *actor.cases])
        assert all(leg.scale.x == 1 for leg, _ in actor.bipod)
    else:
        assert max(reach) - min(reach) > .35 and reach.index(max(reach)) == 18, (name, reach)
    print(f"{name} passed, largest half-frame joint turn {worst:.1f}°")


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import render_all

    selected = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else [
        "archer_modern", "archer_asian_modern", "archer_mediterranean_modern", "archer_legion_gunner",
        "infantry_modern", "infantry_asian_modern", "infantry_mediterranean_modern",
        "infantry_bersagliere", "infantry_evzone",
    ]
    for key in selected:
        render_all.kit.reset_scene()
        make, _, _, scale = render_all.UNITS[key]
        check_attack(key, make(), scale)
