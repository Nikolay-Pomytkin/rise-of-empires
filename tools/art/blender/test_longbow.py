"""Check the English Longbowman's release, reload and draw on the dressed rig.

blender -b -t 2 --factory-startup --python-exit-code 1 -P tools/art/blender/test_longbow.py
"""

import math
import os
import sys


def check_attack(actor):
    from mathutils.bvhtree import BVHTree

    def body_frame(obj):
        if obj.parent == actor.body:
            return obj.matrix_basis
        return body_frame(obj.parent) @ obj.matrix_basis

    def surface(obj):
        frame = body_frame(obj)
        return BVHTree.FromPolygons([frame @ v.co for v in obj.data.vertices],
                                    [tuple(p.vertices) for p in obj.data.polygons])

    # The elbow solver can reach the nock while still burying the forearm
    # in the jacket. Check the skinned geometry, including the right palm.
    def meshes(parent, names):
        return [o for o in parent.children_recursive if o.type == "MESH" and o.name.startswith(names)]

    jacket = meshes(actor.body, ("quilted jack", "quiver sling", "hood mantle", "hunter's hood"))
    drawing = [*meshes(actor.arms[0], ("forearm", "palm")), actor.hands[0][0]]
    assert len(jacket) == 4 and len(drawing) == 3
    joints = (*actor.arms, *actor.elbows, *actor.wrists, actor.body, actor.head)
    poses, draw, fingers = [], [], []
    worst, shoulder, seam = 0, 0, 0
    for step in range(37):
        actor.pose("attack", step/36)
        loaded = 16 <= step < 36
        assert actor.arrow.hide_render != loaded, step
        bow = actor.weapon.matrix_basis
        draw.append(-actor.arrow.location.x)
        for i, wrist in enumerate(actor.wrists):
            hand = body_frame(wrist)
            assert not actor.hands[i][0].hide_render, step
            assert wrist.matrix_basis.to_quaternion().angle < math.radians(35), step
            if not i:
                fingers.append((actor.body.matrix_basis @ hand).translation)
                if not loaded:
                    continue
            target = bow.translation if i else bow @ actor.arrow.location
            assert (hand.translation - target).length < .0001, (step, i, "grip")
            assert (hand.to_3x3().col[0] - bow.to_3x3().col[2]).length < .0001, (step, i, "alignment")

        cloth = [(piece, surface(piece)) for piece in jacket]
        for part in drawing:
            arm = surface(part)
            for piece, coat in cloth:
                assert not arm.overlap(coat), (step, part.name, piece.name)

        turns = [part.matrix_basis.to_quaternion() for part in joints]
        # A joint at 180 degrees can flip the shortest rotation used by
        # the sleeve's blend even if consecutive joint angles are small.
        assert all(abs(q.w) > .06 for q in turns[:4]), step
        for offset in (1, 2):
            if step < offset:
                continue
            for joint, a, b in zip(joints, poses[-offset], turns):
                delta = math.degrees(2 * math.acos(min(1, abs(a.dot(b)))))
                assert delta < 20 * offset, (step, joint.name, delta)
                if offset == 2:
                    worst = max(worst, delta)
                    if joint == actor.arms[0]:
                        shoulder = max(shoulder, delta)
                    if step == 36:
                        seam = max(seam, delta)
        poses.append(turns)

    assert all(abs(a.dot(b)) > .99999 for a, b in zip(poses[0], poses[-1]))
    assert seam < 20
    assert (fingers[34] - fingers[0]).length < .035
    assert all(draw[i] < draw[i+1] for i in range(16, 32))
    assert draw[32] > .54 and abs(draw[34] - draw[32]) < .0001
    assert abs(draw[0] - draw[16]) < .0001
    print(f"Longbowman passed, peak joint step {worst:.1f}°, drawing arm {shoulder:.1f}°, seam {seam:.1f}°")


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import render_all

    render_all.kit.reset_scene()
    check_attack(render_all.UNITS["archer_british"][0]())
