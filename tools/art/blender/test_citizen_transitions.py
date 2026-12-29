"""Check the dressed actors without rendering. From the repository root run
blender -b --factory-startup --threads 1 --python-exit-code 1 -P tools/art/blender/test_citizen_transitions.py
"""

import math
import os
import sys


def pose_state(rig):
    # Include every visible prop and both the open and closed hand meshes.
    return {obj: obj.matrix_basis for obj in (rig.root, *rig.root.children_recursive) if not obj.hide_render}


def same_pose(rig, expected, where):
    actual = pose_state(rig)
    assert actual.keys() == expected.keys(), (*where, "prop visibility")
    for obj, frame in actual.items():
        assert all((a - b).length < .0001 for a, b in zip(frame, expected[obj])), (*where, obj.name)


def check_limbs(rig, previous, where):
    joints = (*rig.legs, *rig.knees, *rig.ankles, rig.body, rig.head, *rig.arms, *rig.elbows, *rig.wrists)
    turns = [joint.rotation_euler.to_quaternion() for joint in joints]
    for j, turn in enumerate(turns):
        # Blended rings flip at a half turn. A baked step stays under 28°.
        assert abs(turn.w) > .06, (*where, joints[j].name, "flip")
        if previous:
            assert abs(previous[j].dot(turn)) > math.cos(math.radians(14)), (*where, joints[j].name, "jump")
    for i, side in enumerate((-1, 1)):
        upper = rig.arms[i].matrix_basis
        fore = upper @ rig.elbows[i].matrix_basis
        assert fore.translation.y * side > .08, (*where, side, "elbow in torso")
        assert upper.col[2].angle(fore.col[2]) < math.radians(145), (*where, side, "folded elbow")
        assert rig.wrists[i].rotation_euler.to_quaternion().angle < math.radians(60), (*where, side, "wrist")
    return turns


def palm(rig, i):
    return rig.body.matrix_basis @ rig.arms[i].matrix_basis @ rig.elbows[i].matrix_basis @ rig.wrists[i].matrix_basis


def sole(rig, i):
    return rig.legs[i].matrix_basis @ rig.knees[i].matrix_basis @ rig.ankles[i].matrix_basis


def check_kneel(key, rig, anim, work):
    from mathutils import Vector
    from modern_citizen import CIRC_GRIP
    from woodcutting import palm_offset

    drill = work == "mine"
    circular = hasattr(rig, "circ_saw")
    if drill:
        tool, grip, axis = rig.jack, (.045, 0, 0), 0
    elif circular:
        tool, grip, axis = rig.circ_saw, CIRC_GRIP, 0
    else:
        tool, grip, axis = rig.saw, rig.SAW_GRIP, 2
    toe = Vector((.098, 0, 0))
    rig.pose("walk", .375)
    walk = pose_state(rig)
    rig.pose("idle", 0)
    idle = pose_state(rig)
    plant = sole(rig, 0) @ toe
    rig.pose(work, 0)
    end = pose_state(rig)
    brace = sole(rig, 1).translation
    previous, before, poses = None, 1, []
    # The ninth pose belongs to the work loop. Check quarter frames too,
    # particularly during the transfer of weight onto the front foot.
    for step in range(33):
        where = (key, anim, step / 4)
        rig.pose(anim, step / 32)
        turns = check_limbs(rig, previous, where)
        if step % 4 == 0:
            previous = turns
            poses.append(pose_state(rig))
        hip = rig.legs[0].location.z
        assert hip < before, (*where, "hip reversal")
        before = hip
        rear, front = sole(rig, 0) @ toe, sole(rig, 1).translation
        assert min((rear - plant).length, (front - brace).length) < .0001, (*where, "sliding support")
        assert min(rear.z, front.z) > -.0001, (*where, "foot through ground")
        if not step:
            same_pose(rig, idle, where)
            continue
        frame = tool.matrix_basis
        right = palm(rig, 0)
        assert not tool.hide_render and not any(obj.hide_render for obj in tool.children_recursive), where
        assert (right @ palm_offset(-1) - frame @ Vector(grip)).length < .0001, (*where, "lost grip")
        assert right.col[0].dot(frame.col[axis]) > .9999, (*where, "turned grip")
        left = palm(rig, 1) @ palm_offset(1)
        knee = (rig.legs[1].matrix_basis @ rig.knees[1].matrix_basis).translation
        assert (left - knee).length > .10, (*where, "hand through knee")
        if not drill and not circular:
            # Teeth crossing the board before the blade reaches the cut.
            x, y, _ = rig.SAW_KERF
            for i in range(5, 49):
                p = frame @ Vector((i / 100, 0, 0))
                if abs(p.x - x) <= .07 and abs(p.y + .05) <= .36 and abs(p.y - y) > .01:
                    assert p.z > rig.SAW_TOP, (*where, "saw through plank")
    same_pose(rig, end, (key, anim, "work contact"))
    for i in reversed(range(8)):
        rig.pose(anim, i / 8)
        same_pose(rig, poses[i], (key, anim, i, "reverse"))
        rig.pose("walk", .375)
        same_pose(rig, walk, (key, anim, i, "interrupt"))


def check_service(key, rig):
    from mathutils import Vector
    from woodcutting import palm_offset

    previous, heights = None, []
    for step in range(37):
        where = (key, "service", step / 2)
        rig.pose("service", step / 36)
        turns = check_limbs(rig, previous, where)
        if step % 2 == 0:
            previous = turns
        if not step:
            first = pose_state(rig)
            feet = [sole(rig, i).translation for i in (0, 1)]
            hub = rig.wheel.location.copy()
        wheel = rig.wheel.matrix_basis
        assert (wheel.translation - hub).length < .0001, (*where, "moving spindle")
        assert all(not obj.hide_render for obj in rig.wheel.children), where
        assert all(obj.hide_render for obj in rig.kits["chop"]), (*where, "woodcutting prop")
        for i, side in enumerate((-1, 1)):
            assert (sole(rig, i).translation - feet[i]).length < .0001, (*where, side, "sliding foot")
            grip = wheel @ Vector((0, side * rig.WHEEL_RADIUS, 0))
            hand = palm(rig, i)
            assert (hand @ palm_offset(side) - grip).length < .0001, (*where, side, "lost rim")
            assert hand.col[0].dot(wheel.col[2]) > .9999, (*where, side, "turned grip")
            if not i:
                heights.append(grip.z)
    assert max(heights) - min(heights) > .18, (key, "frozen valve")
    same_pose(rig, first, (key, "service seam"))
    rig.pose("idle", 0)
    assert all(obj.hide_render for obj in rig.kits["service"][0].children_recursive), (key, "stray valve")


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import render_all as art

    actors = {**art.CITIZENS, **art.ERA_CITIZENS}
    assert len(actors) == 8
    for key, actor in actors.items():
        art.kit.reset_scene()
        rig = actor()
        rig.face(3)
        check_kneel(key, rig, "kneel", "saw")
        if key == "citizen_industrial":
            check_kneel(key, rig, "drill_kneel", "mine")
        if key in ("citizen_industrial", "citizen_modern"):
            check_service(key, rig)
        print(f"{key} transitions passed", flush=True)
