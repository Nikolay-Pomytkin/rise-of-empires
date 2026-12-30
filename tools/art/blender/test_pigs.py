"""Check every pen's animated geometry without rendering.

blender -b --factory-startup -t 2 --python-exit-code 1 -P tools/art/blender/test_pigs.py
"""

import sys
from pathlib import Path


def check_pen(name, count, motion):
    import kit
    import render_all

    scene = kit.reset_scene()
    render_all.STATIC[name][0]()
    pen = scene.objects["pigs"]
    vertices = pen.data.vertices
    herd = pen["herd"]
    fixed = set(range(len(vertices)))
    for pig in herd:
        body, _, _, _, legs, tail, end = pig["parts"]
        fixed.difference_update(range(body, end))
        if pig["pose"] != "lie":
            feet = [i for i in range(legs, tail) if vertices[i].co.z < pig["z"] + 0.01]
            assert feet, (name, pig["seed"], "missing trotters")
            fixed.update(feet)
    rest = {i: vertices[i].co.copy() for i in fixed}
    animate = motion(scene, name)
    heights = [[] for _ in herd]
    ears = [[] for _ in herd]
    # Include subframes and the seam, and check the actual shared mesh.
    for step in range(2 * count + 1):
        animate(step / (2 * count))
        for i, position in rest.items():
            assert vertices[i].co == position, (name, step, i, "drifting pen or hoof")
        if not step:
            start = [v.co.copy() for v in vertices]
        for pig, nose, ear in zip(herd, heights, ears):
            _, _, left, right, *_ = pig["parts"]
            tip = vertices[left - 1].co  # centre of the snout's flat end
            nose.append(tip.z / pig["size"])
            # A change relative to the snout needs more than a rigid head turn.
            ear.append((vertices[right - 1].co - tip).length / pig["size"])
    assert all((v.co - p).length < 1e-5 for v, p in zip(vertices, start)), (name, "loop seam")
    for pig, nose, ear in zip(herd, heights, ears):
        lift = 0.015 if pig["pose"] == "lie" else 0.045
        assert max(nose) - min(nose) > lift, (name, pig["seed"], "stiff neck")
        assert max(ear) - min(ear) > 0.01, (name, pig["seed"], "stiff ear")
    feeds = [h.index(min(h)) for p, h in zip(herd, heights) if p["pose"] == "feed"]
    assert len(set(feeds)) == 2, (name, "synchronized feeding")
    print(f"{name}: {len(herd)} pigs, {count} poses")


if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import activity

    pens = {name: (count, motion) for name, _, _, count, _, motion in activity.clips() if motion is activity.pigs}
    buildings = Path(__file__).resolve().parents[3] / "client/assets/sprites/buildings"
    assert set(pens) == {p.stem.removesuffix("_base") for p in buildings.glob("farm_pigs*_base.png")}
    for name, args in pens.items():
        check_pen(name, *args)
