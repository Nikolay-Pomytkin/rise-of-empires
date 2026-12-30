"""Measure the rigs and their shipped walk metadata without rendering.

blender -b -t 2 --factory-startup --python-exit-code 1 -P tools/art/blender/test_running_gear.py
"""

import math
from pathlib import Path
import re
import sys

VEHICLES = (
    "caravan_industrial", "caravan_modern", "mounted_archer_modern",
    "catapult", "catapult_industrial", "catapult_modern", "catapult_type63",
    "trebuchet_industrial", "cavalry_modern", "cavalry_churchill",
    "cavalry_t34", "trebuchet_modern", "trebuchet_k9",
)


def in_rig(part, root):
    transform = part.matrix_basis.copy()
    while part.parent != root:
        part = part.parent
        transform = part.matrix_basis @ transform
    return transform


def check_roll(key, rig, stride, scale, frames):
    """Positive Y rotation makes the bottom of a wheel travel toward -X."""
    from mathutils import Vector

    gear = getattr(rig, "gear", None)
    wheels = [hub for hub, _ in gear.wheels if hub.name.startswith("road_wheel")] if gear else rig.wheels
    for sample in range(frames + 1):
        t = sample / frames
        rig.pose("walk", t)
        where = (key, sample)
        centers = [in_rig(wheel, rig.root).translation for wheel in wheels]
        if not sample:
            start = centers
        for wheel, center, initial in zip(wheels, centers, start):
            assert (center - initial).length < 1e-5, (*where, "axle lift")
            # The ground radius includes the gun's scale and any metal shoes.
            radius = center.z - (.03 if gear else 0.)
            angle = stride * t / (scale * radius)
            top = in_rig(wheel, rig.root).to_3x3().col[2].normalized()
            ideal = Vector((math.sin(angle), 0, math.cos(angle)))
            # A closed track has an integer number of links. Its road
            # wheels may differ by less than 1% of a revolution.
            tolerance = .01 * math.tau if gear else 1e-5
            assert (top - ideal).length < tolerance, (*where, "wheel slip", top, ideal)

        if gear:
            # Sample a shoe that runs backwards on the bottom straight the entire
            # cycle. Its contact must stay at the same point on the road.
            shoe = gear.links[1].location.copy()
            if not sample:
                first = shoe
                marks = visible_marks(gear)
            if sample:
                assert abs((first.x - shoe.x) * scale - stride * t) < 1e-5, (*where, "tread slip")
                assert abs(first.z - shoe.z) < 1e-5, (*where, "tread lift")
            if sample == frames:
                assert marks and marks == visible_marks(gear), (*where, "shoe pattern jumped")


def visible_marks(gear):
    return sorted(tuple(round(x, 4) for x in link.location)
                  for mark, link in gear.connectors if mark.scale.x > .01)


def check_recoil(key, rig, frames):
    if hasattr(rig, "gear"):
        body = rig.hull
    else:
        body = rig.body
    # The Bombard has a fixed barrel. Its whole carriage recoils.
    # The Type 63 has a rocket rack that rocks on the carriage.
    recoiling = body if key == "catapult" else getattr(rig, "gun", None)
    pitch, travel = [], []
    for i in range(frames):
        rig.pose("attack", i / frames)
        pitch.append(body.rotation_euler.y)
        travel.append(-recoiling.location.x if recoiling else rig.rack.rotation_euler.z)
    assert min(pitch) < -.01 and abs(pitch[-1]) < 1e-5, (key, "recoil did not settle")
    assert max(travel) > 0 and abs(travel[-1]) < 1e-5, (key, "gun out of battery")
    if hasattr(rig, "gear"):
        assert travel.index(max(travel)) == 1 < pitch.index(min(pitch)), (key, "hull led barrel")
        assert max(pitch) < -.3 * min(pitch), (key, "rebound")


if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import render_all as art

    manifest = Path("client/assets/data/art.roe").read_text()
    for name in VEHICLES:
        art.kit.reset_scene()
        actor, actions, _, factor = art.UNITS[name]
        model = actor()
        block = manifest.split(f'sheet: "sprites/units/{name}_{{anim}}_', 1)[1].split("},\n", 1)[0]
        walk = next(line for line in block.splitlines() if '"walk":' in line)
        distance = float(re.search(r"stride: Some\(([\d.]+)\)", walk)[1])
        assert "rolling: true" in walk and "frames: 12," in walk
        assert abs(model.roll_distance * factor - distance) < 1e-6, (name, "stale stride")
        check_roll(name, model, distance, factor, 12)
        if "attack" in actions:
            check_recoil(name, model, int(re.search(r'"attack": \(frames: (\d+)', block)[1]))
        print(f"{name} passed at {distance:g} tiles per cycle", flush=True)
