"""Dressed Horseman and Cuirassier poses, without rendering. From the repo root:
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/test_mounted_blades.py
"""

import math
import os
import sys


def mesh(obj):
    from mathutils.bvhtree import BVHTree

    return BVHTree.FromPolygons(
        [obj.matrix_world @ v.co for v in obj.data.vertices],
        [p.vertices[:] for p in obj.data.polygons],
    )


def check_clearance(where, rider, weapon, reins):
    # Check the deformed sleeve itself. A clear elbow centre can still
    # leave a patch of forearm sticking out through the shield or hilt.
    def forearm(i):
        return mesh(next(c for c in rider.arms[i].children if c.name.startswith("forearm")))

    right, left = forearm(0), forearm(1)
    for part in weapon.children_recursive:
        if part.type == "MESH":
            surface = mesh(part)
            assert not right.overlap(surface), (where, part.name)
            if part.name.startswith("knuckle_bow"):
                assert not mesh(rider.hands[0][0]).overlap(surface), where
    if rider.shield:
        for part in rider.shield.children_recursive:
            if part.type == "MESH":
                surface = mesh(part)
                assert not left.overlap(surface), (where, part.name)
                assert all(not mesh(rein).overlap(surface) for rein in reins), (where, part.name)
    else:
        for part in rider.body.children:
            if part.name.startswith("cuirass"):
                assert not left.overlap(mesh(part)), (where, part.name)


def check_attack(name, unit):
    import bpy
    from mathutils import Vector
    from industrial_mounted import SABRE

    rider = unit.rider
    if rider.shield:
        weapon, length = rider.spear, rider.SPEAR - rider.GRIP
        reins = unit.reins
    else:
        weapon, length = rider.sword, SABRE
        reins = unit.horse.reins
    joints = (*rider.arms, *rider.elbows, *rider.wrists, rider.body, rider.head)
    samples, reaches = [], []
    worst, seam = 0, 0
    for step in range(37):
        # Sample each of the 18 poses and its midpoint, including the loop.
        where = name, step / 2
        unit.pose("attack", step / 36)
        bpy.context.view_layer.update()
        check_clearance(where, rider, weapon, reins)
        blade = rider.body.matrix_basis @ weapon.matrix_basis
        tip = blade @ Vector((length, 0, 0))
        assert tip.y < -.2, where
        reaches.append(tip.x)
        turns = [part.matrix_basis.to_quaternion() for part in joints]
        turns.append(blade.to_quaternion())
        if rider.shield:
            turns.append((rider.body.matrix_basis @ rider.shield.matrix_basis).to_quaternion())
        for span in (1, 2):
            if step >= span:
                angle = max(math.degrees(2 * math.acos(min(1, abs(a.dot(b)))))
                            for a, b in zip(samples[-span], turns))
                assert angle < 20 * span, (where, span, angle)
                if span == 2:
                    worst = max(worst, angle)
                    if step == 36:
                        seam = angle
        samples.append(turns)
        for i, wrist in enumerate(rider.wrists):
            assert min(abs(turns[i].w), abs(turns[i+2].w)) > .06, where
            assert turns[i+4].angle < math.radians(50), where
            assert not rider.hands[i][0].hide_render, where
            if i:
                for rein in reins:
                    end = rein.matrix_world @ Vector((0, 0, 1))
                    assert (end - wrist.matrix_world.translation).length < .03, where
                if not rider.shield:
                    continue
                grip = rider.inner_javelin.matrix_world
                point = grip @ Vector((-rider.JAVELIN_GRIP, 0, 0))
            else:
                grip = weapon.matrix_world
                point = grip.translation
            assert (wrist.matrix_world.translation - point).length < .0001, (where, i)
            assert wrist.matrix_world.col[0].dot(grip.col[0]) > .9999, (where, i)

    assert len({round(x, 5) for x in reaches[:-1:2]}) == 18, name
    assert reaches[18] == max(reaches) and max(reaches) - min(reaches) > .6, name
    assert abs(reaches[0] - reaches[-1]) < .0001 and seam < 20, name
    assert all(abs(a.dot(b)) > .99999 for a, b in zip(samples[0], samples[-1])), name
    print(f"{name} passed, peak turn {worst:.1f}°, seam {seam:.1f}°", flush=True)


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import render_all

    for key in sorted(render_all.MOUNTED_STRIKES - {"cavalry_french"}):
        render_all.kit.reset_scene()
        check_attack(key, render_all.UNITS[key][0]())
