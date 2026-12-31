"""Check the horse and market rigs at every pose, midpoint and loop seam.

blender -b --factory-startup -t 1 --python-exit-code 1 -P tools/art/blender/test_towns.py
"""

import sys
from pathlib import Path
from unittest.mock import patch

from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
import activity
import kit
import render_all
import woodcutting


def world(joint):
    # Walk the transforms directly so tests don't need to render or evaluate the lot.
    return world(joint.parent) @ joint.matrix_basis if joint.parent else joint.matrix_basis


def check_horses(scene, name, count):
    render_all.STATIC[name][0]()
    animate = activity.horses(scene, name)
    # The Industrial stable also has two static heads peeking out of stalls.
    heads = [o for o in scene.objects if o.name.split(".")[0] == "head" and o.parent.name.startswith("neck")]
    legs = [o for o in scene.objects if o.name.split(".")[0] in ("knee", "hock")]
    assert len(heads) == 2 and len(legs) == 8, name

    def hoof(leg):
        return world(leg) @ Vector((0.035, 0, -0.36 if leg.name.startswith("knee") else -0.4))

    fixed = [hoof(leg) for leg in legs]
    heights = [[], []]
    for step in range(count * 2 + 1):
        animate(step / (count * 2))
        for leg, start in zip(legs, fixed):
            assert (hoof(leg) - start).length < 1e-5, (name, step, "drifting hoof")
        for head, samples in zip(heads, heights):
            samples.append((world(head) @ Vector((0.25, 0, -0.2))).z)
    for samples in heights:
        assert abs(samples[0] - samples[-1]) < 1e-5, (name, "loop seam")
        assert max(samples) - min(samples) > 0.05, (name, "frozen horse")
    assert len({s.index(min(s)) for s in heights}) == 2, (name, "synchronized horses")


def check_market(scene, name, count):
    # Omit the building and its hanging canvas. Keep both citizens in their
    # actual clothes, at their actual scale and angle to the stall.
    with patch.object(activity, "part", return_value=(None, ())):
        animate = activity.market(scene, name)
    bundle = scene.objects["sample"]
    wrists = [scene.objects[key] for key in ("wrist-1", "wrist1", "wrist1.001")]
    strokes = []
    for step in range(count * 2 + 1):
        t = step / (count * 2)
        animate(t)
        where = name, step / 2
        hands = [world(w) @ woodcutting.palm_offset(side) for w, side in zip(wrists, (-1, 1, 1))]
        if not step:
            first = hands
        else:
            assert all((p - q).length < 0.025 for p, q in zip(previous, hands)), (*where, "hand jumped")
        previous = hands
        relative = world(bundle).inverted()
        for palm, side in zip(hands, (-1, 1)):
            under = Vector((0, side * 0.122, -0.04))
            assert (relative @ palm - under).length < 0.001, (*where, "lost grip")
        x, y, z = relative @ hands[2]
        if abs(x) <= 0.093 and abs(y) <= 0.17:
            assert z >= 0.091, (*where, "hand through cloth")
        if 0.38 <= t <= 0.56:
            assert abs(y + 0.1) < 0.01 and 0.10 < z < 0.12, (*where, "missed braid")
            strokes.append(x)
    assert max(strokes) - min(strokes) > 0.08, (name, "no inspection")
    assert all((p - q).length < 1e-5 for p, q in zip(first, hands)), (name, "loop seam")


if __name__ == "__main__":
    for name, _, _, count, ticks, motion in activity.clips():
        if motion in (activity.horses, activity.market):
            assert count == ticks == (144 if motion is activity.horses else 112), name
            check = check_horses if motion is activity.horses else check_market
            check(kit.reset_scene(), name, count)
            print(f"{name}: {count} poses", flush=True)
