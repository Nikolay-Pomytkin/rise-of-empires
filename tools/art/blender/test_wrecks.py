"""Check all land vehicle failures without baking textures.

blender -b -t 2 --factory-startup --python-exit-code 1 -P tools/art/blender/test_wrecks.py
"""

import sys
from pathlib import Path


def check(key, actor):
    count = falls.frame_count(key)
    assert count == 15
    wreck = wrecks.Wreck(actor, count)
    turret = []
    for step in range(count):
        wreck.pose("fall", step / count)
        where = (key, step)
        if step in (0, count - 1):
            assert all(p.hide_render for p in wreck.fire + wreck.smoke), where
        if step == 2:
            assert any(not p.hide_render for p in wreck.fire), where
        if wreck.tank:
            turret.append(actor.turret.location.z)
        if hasattr(wreck, "wheel"):
            wheel = wreck.wheel
            if step == 0:
                assert (wheel.location - wreck.hub).length < 1e-5, where
            if step == 5:
                assert wheel.location.z > wreck.hub.z + .2, where
            if step == count - 1:
                assert abs(wheel.location.z - .05) < 1e-5, where
                assert wheel.location.y < wreck.hub.y - .7, where

    if wreck.tank:
        assert max(turret) > turret[0] + .25 and abs(turret[-1] - turret[0]) < 1e-5, key
        assert abs(actor.turret.rotation_euler.z) > .7, key
        assert wreck.chassis.location.z < 0, key
    else:
        assert actor.body.rotation_euler.x > .05, key
    if wreck.wood:
        assert actor.rope.hide_render and actor.arm.rotation_euler.y < wreck.rest - .1, key
    else:
        assert wreck.mount.rotation_euler.y > .19, key
    for part, _, _, hot in wreck.fragments:
        assert part.hide_render == hot and abs(part.location.z - .04) < 1e-5, key


if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import falls
    import render_all as art
    import wrecks

    for key in sorted(wrecks.keys(art.UNITS)):
        art.kit.reset_scene()
        check(key, art.UNITS[key][0]())
        print(key, "wreck passed")
