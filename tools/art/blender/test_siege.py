"""Check poses, sling travel and the stone handed off to the client.

blender -b -t 2 --factory-startup --python-exit-code 1 -P tools/art/blender/test_siege.py
"""

import math
import os
import sys


# First empty pose, in the units of presentation/siege.rs: forward tiles,
# vertical world pixels and stone radius in world pixels.
RELEASE = {
    "catapult_ancient": (-0.0250, 40.892, 3.847),
    "trebuchet_ancient": (-0.0479, 57.629, 3.847),
    "trebuchet": (-0.3392, 110.570, 4.616),
}


def check_throw(key, rig, scale):
    from mathutils import Vector
    import kit
    import siege

    assert len(rig.ARM_ANGLES) == siege.THROW_FRAMES == 24
    rig.root.scale = (scale,) * 3
    turns, cranks, stones = [], [], []
    for step in range(49):
        # Include halfway poses, then the join with the next throw.
        frame = step / 2
        rig.pose("attack", frame / 24)
        where = (key, frame)
        assert rig.stone.hide_render == (8 <= frame < 22), where
        angle = rig.arm.rotation_euler.y
        tip = rig.arm.matrix_basis @ Vector((0, 0, rig.HAUL))
        assert (rig.rope.matrix_basis @ Vector((0, 0, 1)) - tip).length < .0001, where
        assert (rig.rope.location - rig.winch.location).length < .08, where
        if hasattr(rig, "pouch"):
            assert len(rig.SLING_ANGLES) == siege.THROW_FRAMES
            tip = rig.arm.matrix_basis @ Vector((0, 0, rig.LONG if hasattr(rig, "weight") else rig.ARM))
            assert rig.pouch.location.z >= .4199, where
            distance = (rig.pouch.location - tip).length
            assert distance <= rig.SLING + .0001, where
            if 4 <= frame <= 18:
                assert abs(distance - rig.SLING) < .0001, where
            assert rig.stone.parent == rig.pouch, where
        else:
            assert rig.stone.parent == rig.arm, where
        if hasattr(rig, "weight"):
            assert abs(angle + rig.weight.rotation_euler.y) < .0001, where
        if step % 2:
            continue
        turns.append(math.degrees(angle))
        cranks.append(math.degrees(rig.winch.rotation_euler.y))
        # Include the chassis kick, heading and final render scale, even
        # when the stone mesh itself has just become hidden.
        for heading in range(8):
            rig.face(heading)
            base = rig.root.matrix_basis @ rig.body.matrix_basis
            stone = base @ rig.stone.parent.matrix_basis @ rig.stone.matrix_basis
            pos = stone.translation
            if heading == 0:
                stones.append(pos)
            if frame == 8:
                reach, height, radius = RELEASE[key]
                theta = heading * math.pi / 4
                x, y = reach * math.cos(theta), reach * math.sin(theta)
                screen = Vector((pos.dot(kit.CAM_RIGHT), pos.dot(kit.CAM_UP))) * kit.PX_PER_UNIT
                expected = Vector(((x - y) * 32, (x + y) * 16 + height))
                assert (screen - expected).length < .01, (where, heading, screen, expected)
                measured = max((stone @ v.co - pos).length for v in rig.stone.data.vertices)
                assert abs(measured * kit.PX_PER_UNIT - radius) < .01, where

    peak = max(abs(b - a) for a, b in zip(turns, turns[1:]))
    assert peak <= 22.01, (key, peak)
    assert all(a < b for a, b in zip(turns, turns[1:rig.IMPACT + 1])), key
    assert all(a >= b for a, b in zip(cranks[14:], cranks[15:])), key
    assert max(cranks) > 175 and cranks[0] == cranks[23] == 0, key
    assert (stones[0] - stones[23]).length < .0001, key
    assert stones[8].x > stones[7].x and stones[8].z > stones[7].z, key
    for anim in ("idle", "walk"):
        rig.pose(anim, 0.)
        assert not rig.stone.hide_render and abs(rig.arm.rotation_euler.y - rig.COCKED) < .0001, key
    print(f"{key}: peak arm step {peak:.1f}°, seam {abs(turns[23] - turns[0]):.1f}°, release {RELEASE[key]}")


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import render_all

    for name in RELEASE:
        render_all.kit.reset_scene()
        make, _, _, scale = render_all.UNITS[name]
        check_throw(name, make(), scale)
