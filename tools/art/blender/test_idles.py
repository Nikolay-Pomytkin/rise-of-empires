"""Check soldiers, scouts, traders and siege engines at rest.

blender -b -t 1 --factory-startup --python-exit-code 1 -P tools/art/blender/test_idles.py
"""

import math
import os
import sys


def check_lorry(unit):
    # The driver's head can be hidden from behind. The springs should
    # still move between the two halves of each exhaust cycle.
    rolls = []
    for step in range(13):
        unit.pose("idle", step / 12)
        rolls.append(unit.body.rotation_euler.x)
    assert abs(rolls[0] - rolls[6]) > .001
    assert abs(rolls[0] - rolls[-1]) < .0001


def check_engine(name, unit):
    from industrial_engines import _Gun

    gun = isinstance(unit, _Gun)
    poses = []
    for step in range(13):
        unit.pose("idle", step / 12)
        assert unit.body.location.length < .0001, (name, step, "carriage moved")
        if gun:
            angle = unit.cradle.rotation_euler.y
            assert -unit.ELEV - .033 < angle < -unit.ELEV + .0001, (name, step, "elevation")
            assert unit.gun.location.length < .0001 and all(f.hide_render for f in unit.flash)
            poses.append(round(angle, 5))
        else:
            flag = unit.pennant
            if hasattr(unit, "stone"):
                assert not unit.stone.hide_render and abs(unit.arm.rotation_euler.y - unit.COCKED) < .0001
            poses.append((round(flag.rotation_euler.z, 5), round(flag["tip"].rotation_euler.z, 5)))
    assert len(set(poses[:-1])) == 12, (name, "repeated pose")
    assert poses[0] == poses[-1], (name, "seam")
    for action in ("attack", "walk"):
        unit.pose("idle", .5)
        unit.pose(action, 0)
        if gun:
            assert abs(unit.cradle.rotation_euler.y + unit.ELEV) < .0001, (name, action, "elevation")
        else:
            assert abs(unit.pennant["tip"].rotation_euler.z) < .0001, (name, action, "flag")


def check_idle(name, unit):
    from mathutils import Vector
    import modern_units
    import signature_blades

    # The bowman stands on the chariot. The other riders sit in a saddle.
    rig = unit.archer if name == "mounted_archer_ancient" else getattr(unit, "rider", unit)
    joints = (rig.head, rig.body, *rig.arms, *rig.elbows, *rig.wrists)
    feet, poses = [], []
    for step in range(25):
        unit.pose("idle", step / 24)
        where = name, step / 2
        assert all(grip.hide_render != relaxed.hide_render for grip, relaxed in rig.hands), where
        for i in range(2):
            foot = rig.legs[i].matrix_basis @ rig.knees[i].matrix_basis @ rig.ankles[i].matrix_basis
            if not step:
                feet.append(foot.translation)
            if rig is unit:
                assert (foot.translation - feet[i]).length < .001, (*where, "slid a foot")

            # Test the fitted wrist against the handle after both the
            # shoulder rise and the separate weapon motion have run.
            hand = rig.arms[i].matrix_basis @ rig.elbows[i].matrix_basis @ rig.wrists[i].matrix_basis
            if isinstance(rig, modern_units._Trooper):
                grip = (rig.FORE, 0, -rig.UNDER) if i else (rig.GRIP, 0, -rig.LIFT)
                target = rig.gun.matrix_basis @ Vector(grip)
                assert (hand.translation - target).length < .006, (*where, "gun grip", i)
            elif isinstance(rig, signature_blades._Soldier) and not i:
                assert (hand.translation - rig.weapon.location).length < .006, (*where, "weapon grip")

        pose = [joint.matrix_basis.copy() for joint in joints]
        if step >= 2:
            for joint, before, after in zip(joints, poses[-2], pose):
                turn = abs(before.to_quaternion().dot(after.to_quaternion()))
                assert turn > math.cos(math.radians(15 / 2)), (*where, joint.name, "jump")
        poses.append(pose)

    # A single sine wave gives only seven different poses in twelve slots.
    looks = {tuple(round(x, 4) for x in pose[0].to_quaternion()) for pose in poses[:-1:2]}
    assert len(looks) == 12, (name, "repeated glance")
    for joint, start, end in zip(joints, poses[0], poses[-1]):
        assert all((a - b).length < .0001 for a, b in zip(start, end)), (name, joint.name, "seam")


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import render_all as art

    vehicles = {"cavalry_modern", "mounted_archer_modern", "cavalry_churchill", "cavalry_t34"}
    roles = ("infantry", "archer", "cavalry", "mounted_archer", "scout", "merchant")
    actors = [key for key in art.UNITS if key.startswith(roles) and key not in vehicles]
    assert len(actors) == 58
    engines = ["catapult_ancient", "trebuchet_ancient", "catapult", "trebuchet",
               "catapult_industrial", "trebuchet_industrial", "catapult_modern"]
    selected = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else engines + actors + ["caravan_industrial"]
    for key in selected:
        art.kit.reset_scene()
        unit = art.UNITS[key][0]()
        if key == "caravan_industrial":
            check_lorry(unit)
        elif key in engines:
            check_engine(key, unit)
        else:
            check_idle(key, unit)
        print(f"{key} idle passed", flush=True)
