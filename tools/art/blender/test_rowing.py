"""Check the dressed rowers without rendering, from the repository root.
blender -b -t 2 --factory-startup --python-exit-code 1 -P tools/art/blender/test_rowing.py
"""

import math
import os
import sys


def check_row(name, actor):
    import bpy
    from mathutils import Vector
    from woodcutting import palm_offset

    if name == "caravan":
        rig = actor.trader
    elif name == "mounted_archer_ancient":
        rig = actor.archer  # Only the bowman boards from the chariot.
    else:
        rig = getattr(actor, "rider", actor)
    joints = (*rig.arms, *rig.elbows, *rig.wrists)
    meshes = {part.data: part for part in rig.body.children_recursive if part.type == "MESH"}
    skin = [(mesh, hinge, pivot, rings[-1][1]) for mesh, hinge, pivot, rings
            in rig.bindings if hinge in joints]
    assert {hinge for _, hinge, _, _ in skin} == set(joints)
    fingers = [pair[0] for pair in rig.hands] if hasattr(rig, "hands") else [w.children[0] for w in rig.wrists]
    assert len(fingers) == len(rig.oars) == 2

    # Check all 18 poses, their midpoints, and the wrap back to the catch.
    turns, depths, sweeps = [], [], []
    for step in range(37):
        where = (name, step / 2)
        actor.pose("row", step / 36)
        bpy.context.view_layer.update()
        assert all(not hand.hide_render for hand in fingers), (*where, "hidden grip")
        for mesh, hinge, pivot, ring in skin:
            # The far edge of each sleeve, forearm and palm follows the
            # joint fully. Check actual vertices after the costume update.
            assert not meshes[mesh].hide_render, (*where, mesh.name)
            index, offset = ring[0]
            expected = pivot + hinge.matrix_basis.to_3x3() @ offset
            assert (mesh.vertices[index].co - expected).length < .0001, (*where, mesh.name)

        for oar in rig.oars:
            i = 0 if oar.side < 0 else 1
            shaft = oar.pivot.matrix_world
            grip = shaft @ Vector((0, .05 - oar.inboard, 0))
            axis = -shaft.to_3x3().col[1].normalized()
            hand = rig.wrists[i].matrix_world
            assert (hand @ palm_offset(oar.side) - grip).length < .0001, (*where, i, "lost contact")
            assert hand.to_3x3().col[0].normalized().dot(axis) > .9999, (*where, i, "twisted hand")
            assert abs(rig.wrists[i].matrix_basis.to_quaternion().w) > math.cos(math.radians(35 / 2))
            elbow = rig.arms[i].matrix_basis @ rig.elbows[i].matrix_basis
            assert oar.side * elbow.translation.y > .18, (*where, i, "elbow through coat")
            depths.append(oar.blade_tip().z)

        pose = [joint.matrix_basis.to_quaternion() for joint in (*joints, rig.body)]
        if step >= 2:
            assert all(abs(a.dot(b)) > math.cos(math.radians(12 / 2))
                       for a, b in zip(pose, turns[-2])), (*where, "joint jump")
        turns.append(pose)
        if step % 2 == 0:
            sweeps.append(round(rig.oars[0].blade_tip().x, 5))
    assert len(set(sweeps[:-1])) == 18, (name, "repeated oar pose")
    assert sweeps[0] == sweeps[-1], (name, "oar seam")
    assert min(depths) < 0 and max(depths) > .1, (name, "blade must dip and lift")
    assert all(abs(a.dot(b)) > .99999 for a, b in zip(turns[0], turns[-1])), (name, "seam")


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import render_all as art

    actors = {**art.CITIZENS, **art.ERA_CITIZENS}
    # The armoured car swims. Tanks and motor caravans use a ferry.
    vehicles = {"caravan_industrial", "caravan_modern", "cavalry_modern",
                "mounted_archer_modern", "cavalry_churchill", "cavalry_t34"}
    for key, (make, clips, *_) in art.UNITS.items():
        if "row" in clips and key not in vehicles:
            actors[key] = make
    assert len(actors) == 67  # 12 civilian looks and 55 scouts, foot soldiers and riders.
    for key, make in actors.items():
        art.kit.reset_scene()
        check_row(key, make())
        print(f"{key} rowing passed", flush=True)
