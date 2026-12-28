"""Run with blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/check_woodcutting.py."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from mathutils import Vector
import render_all as art
import woodcutting as axe


def root_frame(rig, part):
    matrix = part.matrix_basis.copy()
    while part.parent != rig.root:
        part = part.parent
        matrix = part.matrix_basis @ matrix
    return matrix


def check(name, actor):
    art.kit.reset_scene()
    rig = actor()
    # Include recovery between the two cuts, both loop seams and the frames
    # between the painted poses. Measure the actual joints after costume posing.
    for sample in range(4 * axe.FRAMES + 1):
        t = sample / (4 * axe.FRAMES)
        rig.pose("chop", t)
        tool = root_frame(rig, rig.axe)
        u, last, following, _ = axe.phase(t)
        slide = axe.stroke(u, last, following)[2]
        for i, distance in enumerate((slide, axe.LEFT)):
            hand = root_frame(rig, rig.wrists[i])
            grip = hand @ axe.palm_offset(2 * i - 1)
            target = tool @ Vector((distance, 0, 0))
            assert (target - grip).length < 0.0001, (name, t, i, "lost grip")
            assert hand.col[0].dot(tool.col[0]) > 0.9999, (name, t, i, "turned wrist")
        feet = [root_frame(rig, ankle).translation for ankle in rig.ankles]
        if not sample:
            planted = feet
        assert all((a - b).length < 0.0001 for a, b in zip(feet, planted)), (name, t, "foot drift")
        if sample in (0, 16 * 4, 26 * 4):
            cut = "short" if sample == 26 * 4 else "high"
            assert (tool @ axe.EDGE - Vector(axe.HIT[cut][0])).length < 0.0001, (name, t, "miss")
    rig.pose("idle", 0)
    assert all(part.hide_render for part in rig.axe.children)
    assert all(part.hide_render for part, *_ in rig.splinters)
    print(f"{name} passed")


for name, rig in art.CITIZENS.items():
    check(name, rig)
for name, rig in art.ERA_CITIZENS.items():
    if name.endswith("_ancient"):
        check(name, rig)
