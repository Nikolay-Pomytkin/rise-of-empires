"""Check the map actors without rendering. Run from the repository root with
blender -b --factory-startup --threads 1 --python-exit-code 1 -P tools/art/blender/test_citizen_work.py
"""

import math
import os
import sys


def check_guard(rig, where, targets):
    from mathutils import Vector

    # The mallet is the only prop. Check the actual haft against the
    # fingers and the free hand against the front of the chest.
    for action, parts in rig.kits.items():
        for part in parts:
            for obj in (part, *part.children_recursive):
                assert obj.hide_render == (action != "attack"), (*where, "wrong kit", action)
    tool = rig.mallet.matrix_basis
    targets[-1] = tool.translation, tool.to_3x3().col[0]
    guard = targets[1][0]
    assert guard.z > .95 and guard.x > .30 and guard.y > .05, (*where, "dropped guard")
    for i, x in enumerate((-.166, .176)):
        sole = rig.legs[i].matrix_basis @ rig.knees[i].matrix_basis @ rig.ankles[i].matrix_basis
        planted = Vector((x, (2 * i - 1) * rig.HIP_Y, 0))
        assert (sole.translation - planted).length < .0001, (*where, "foot drift")
        assert sole.to_3x3().col[2].z > .9999, (*where, "tipped foot")
    return tool @ Vector((.34, 0, -.11))


def check_work(name, rig):
    from mathutils import Vector
    import woodcutting

    # The sleeve, exposed forearm and palm are skinned to separate joints.
    joints = (*rig.arms, *rig.elbows, *rig.wrists)
    parts = {obj.data: obj for obj in rig.body.children_recursive if obj.type == "MESH"}
    skin = {joint: parts[mesh] for mesh, joint, *_ in rig.bindings if joint in joints}
    assert set(skin) == set(joints), (name, "missing arm mesh")
    fingers = [pair[0] for pair in rig.hands] if hasattr(rig, "hands") else [w.children[0] for w in rig.wrists]

    # Record the tool's requested grip, then measure the actual fingers
    # after the costume has finished posing and deforming the meshes.
    solve = rig._work_arm
    targets = {}

    def record(side, target, axis=None, pole=None):
        targets[side] = Vector(target), None if axis is None else Vector(axis).normalized()
        solve(side, target, axis, pole)

    rig._work_arm = record
    for action in ("attack", "chop", "mine", "sow", "reap", "saw", "hammer"):
        axe = action == "chop" and type(rig)._chop is woodcutting.chop
        frames = woodcutting.FRAMES if axe else 18
        path, strikes = [], []
        # Sample each baked pose, the halfway points and the loop seam.
        for step in range(2 * frames + 1):
            t = step / (2 * frames)
            where = (name, action, step / 2)
            targets.clear()
            rig.pose(action, t)
            assert all(not part.hide_render for part in (*skin.values(), *fingers)), (*where, "hidden arm")
            if action == "attack":
                strikes.append(check_guard(rig, where, targets))
            else:
                assert all(part.hide_render for part in rig.mallet.children), (*where, "visible mallet")
            if axe:
                # The early axe uses its own solver with a sliding hand.
                shaft = rig.axe.matrix_basis
                slide = woodcutting.stroke(*woodcutting.phase(t)[:3])[2]
                for side, x in ((-1, slide), (1, woodcutting.LEFT)):
                    targets[side] = shaft @ Vector((x, 0, 0)), shaft.to_3x3().col[0]

            for i, side in enumerate((-1, 1)):
                upper = rig.arms[i].matrix_basis
                lower = upper @ rig.elbows[i].matrix_basis
                hand = rig.body.matrix_basis @ lower @ rig.wrists[i].matrix_basis
                point, axis = targets[side]
                palm = hand @ woodcutting.palm_offset(side)
                assert (palm - point).length < .0001, (*where, side, "lost grip")
                if side == -1:
                    path.append(palm)
                if axis is not None:
                    assert hand.to_3x3().col[0].dot(axis) > .9999, (*where, side, "turned grip")
                assert side * lower.translation.y > .08, (*where, side, "elbow inside torso")
                bend = upper.to_3x3().col[2].angle(lower.to_3x3().col[2])
                assert bend < math.radians(145), (*where, side, "folded elbow")
                assert rig.wrists[i].rotation_euler.to_quaternion().angle < math.radians(60), (*where, side, "wrist")

            turns = [joint.rotation_euler.to_quaternion() for joint in joints]
            # Rotating through 180 degrees flips the sleeve's blended rings.
            assert all(abs(q.w) > .06 for q in turns), (*where, "skin flip")
            if step == 0:
                first = turns
            else:
                assert all(abs(a.dot(b)) > .97 for a, b in zip(previous, turns)), (*where, "joint jump")
            previous = turns
        assert all(abs(a.dot(b)) > .99999 for a, b in zip(first, turns)), (name, action, "loop seam")
        assert (path[0] - path[-1]).length < .0001, (name, action, "hand drift")
        assert max((p - path[0]).length for p in path[::2]) > .01, (name, action, "frozen tool")
        if strikes:
            assert max(range(len(strikes)), key=lambda i: strikes[i].x) == 18, (name, "contact off frame 9")
            assert (strikes[18] - Vector((.96, -.02, 1.07))).length < .02, (name, "miss")
            assert strikes[10].z > 1.48 and strikes[22].z < .98, (name, "missing draw or follow-through")
    del rig._work_arm


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import render_all as art

    actors = {**art.CITIZENS, **art.ERA_CITIZENS}
    assert len(actors) == 8
    # An imported generic Citizen in a merchant module once shadowed the worker.
    assert issubclass(actors["citizen_industrial"], art.industrial_citizen.Citizen)
    assert issubclass(actors["citizen_modern"], art.modern_citizen.Citizen)
    for key, actor in actors.items():
        art.kit.reset_scene()
        check_work(key, actor())
        print(f"{key} work passed", flush=True)
