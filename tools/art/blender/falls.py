"""One-shot casualty sheets. Run both commands from the repository root.

blender -b --factory-startup -P tools/art/blender/falls.py -- target/falls
python3 tools/art/blender/falls.py target/falls

Append rig keys after the folder on both commands for a partial bake.
Keep these separate from the looping clips so a rebake never changes their
density, atlas layout or stride. Only visible land casualties use them.
"""

import json
import math
import sys
from pathlib import Path

# Fourteen intervals at 26 fps reach the ground at the old 7/13 s.
# The penultimate pose now catches the rebound before the body settles.
FRAMES = 15
FPS = 26
# Kneeling gunners and workers have seven more poses after the standing fall.
# Both paths share poses 7..14, so no second sheet or fetch is needed.
LOW_ENTRY = 7
KNEELING = {
    f"archer{region}_{era}"
    for era in ("industrial", "modern")
    for region in ("", "_asian", "_mediterranean")
} | {"archer_legion_gunner"}
DENSITY = 1.5


def ease(t):
    u = min(1, max(0, t))
    return u * u * (3 - 2 * u)


def fall(actor, t, mounted):
    """The legs give first. Roll from the hip onto the shoulder, then settle."""
    from mathutils import Matrix, Vector

    # Start each pose in local space. In particular, a rider's reins are
    # positioned from world transforms and must not inherit the last roll.
    actor.root.location = (0, 0, 0)
    actor.root.rotation_euler.x = 0
    actor.pose("idle", 0)
    fold = ease(t * 2.25)
    roll = ease((t - 0.20) * 1.43)
    recoil = math.sin(math.pi * min(1, t * 1.6))
    bounce = math.sin(math.pi * max(0, t - 0.86) / 0.14)
    tilt = 1.54 * roll - 0.09 * bounce
    if mounted:
        for upper, lower, front, _ in actor.horse.legs:
            upper.rotation_euler.y += (0.73 if front else -0.49) * fold
            lower.rotation_euler.y += (-1.19 if front else 0.70) * fold
        actor.rider.body.rotation_euler.y += 0.40 * fold
        actor.rider.body.location.x -= 0.24 * fold
        actor.horse.body.rotation_euler.y += 0.16 * recoil
        pivot, rest, drop = 0.67, 0.24, 0.22
    else:
        pivot, rest, drop = 0.635, 0.135, 0.31
        # Work in the same parent coordinates as the actor's existing IK.
        if hasattr(actor, "knees"):
            for i, (leg, knee) in enumerate(zip(actor.legs, actor.knees)):
                leg.rotation_euler.y -= (0.98 if i else 0.58) * fold
                knee.rotation_euler.y += (1.69 if i else 1.12) * fold
            # Idle poses finish skinning before this extra knee bend.
            # Update the trouser cloth to follow the new calf angle.
            if hasattr(actor, "bindings"):
                import citizen_sculpt

                citizen_sculpt.deform(actor)
        if hasattr(actor, "body"):
            bend = 0.38 * recoil + 0.16 * roll
            center = Vector((0, 0, pivot))
            actor.body.matrix_basis = (
                Matrix.Translation(center)
                @ Matrix.Rotation(bend, 4, "Y")
                @ Matrix.Translation(-center)
                @ actor.body.matrix_basis
            )
    # Pivot compensation keeps the lower flank on the ground at impact.
    actor.root.rotation_euler.x = tilt
    actor.root.location = (
        0.13 * fold,
        -0.29 * roll + pivot * math.sin(tilt),
        -drop * fold * math.cos(tilt) + rest * roll + 0.03 * bounce,
    )

    # Except on the French lancer, reins are rods in world space. Attach
    # them after the root has tilted or they stay in the air above the bit.
    if mounted:
        if hasattr(actor, "reins"):
            import bpy
            from ancient_units import _bits
            from models import stretch

            bpy.context.view_layer.update()
            hand = actor.rider.rein_hand("idle")
            for rein, bit in zip(actor.reins, _bits(actor.horse)):
                stretch(rein, bit, hand)
        elif hasattr(actor.rider, "rein_hands"):
            actor.horse.place_reins(actor.rider.rein_hands())
        else:
            actor.horse.place_reins()


def grips(actor, weapon):
    """Both hand frames in stock coordinates, including the weapon's roll."""
    inverse = weapon.matrix_basis.inverted()
    return [
        inverse @ arm.matrix_basis @ elbow.matrix_basis @ wrist.matrix_basis
        for arm, elbow, wrist in zip(actor.arms, actor.elbows, actor.wrists)
    ]


def low_fall(actor, frame, worker):
    """Fold a low stance into the same shoulder roll, in rig space."""
    import citizen_sculpt

    actor.root.location = (0, 0, 0)
    actor.root.rotation_euler.x = 0
    if worker:
        # Saw and drill share the planted right knee and forward left foot.
        # Let go of the tool with both hands as the prop disappears.
        actor.pose("saw", 0)
    else:
        # Take the sighted pose after the burst. Let the ordinary fall select
        # visible props so no flash, cartridge or smoke is carried into death.
        actor.pose("attack", 17 / 18)
        # On the Legion Gunner the barrel is a child of the carried weapon.
        weapon = getattr(actor, "weapon", None) or getattr(actor, "rifle", None) or actor.gun
        firing = grips(actor, weapon)
    start_pose = [
        (joint, joint.matrix_basis.copy())
        for joint in [actor.root, *actor.root.children_recursive]
    ]
    # Aim directly for the first shared, fully folded pose. Blending via
    # the early upright poses still lifts the head and unplants the knee.
    fall(actor, LOW_ENTRY / (FRAMES - 1), False)
    if not worker:
        folded = grips(actor, weapon)
    weight = (frame / LOW_ENTRY) ** 1.5
    for joint, start in start_pose:
        if start != joint.matrix_basis:
            joint.matrix_basis = start.lerp(joint.matrix_basis, weight)
    if worker:
        # Carry the chest over the front knee before rolling onto the hip.
        # A straight blend lifts the head as the back leg folds.
        from mathutils import Matrix

        hip = Matrix.Translation((0, 0, actor.HIP_Z))
        dip = .56 * weight * (1 - weight)
        actor.body.matrix_basis @= hip @ Matrix.Rotation(dip, 4, "Y") @ hip.inverted()
    else:
        # Rotating the gun and arms separately pulls the palms off the barrel.
        # Slide the grips along the stock and use the blended elbows as poles.
        body = actor.body.matrix_basis
        for i, (start, end) in enumerate(zip(firing, folded)):
            hand = weapon.matrix_basis @ start.lerp(end, weight)
            elbow = actor.arms[i].matrix_basis @ actor.elbows[i].matrix_basis
            actor._ik(2 * i - 1, body @ hand.translation, body @ elbow.translation, hand.to_3x3().col[0])
    citizen_sculpt.deform(actor)


class Motion:
    def __init__(self, actor, mounted, count, worker=False):
        self.actor = actor
        self.mounted = mounted
        self.count = count
        self.worker = worker

    def pose(self, anim, phase):
        frame = round(phase * self.count)
        if frame >= FRAMES:
            low_fall(self.actor, frame - FRAMES, self.worker)
        else:
            fall(self.actor, frame / (FRAMES - 1), self.mounted)


def frame_count(key):
    return FRAMES + LOW_ENTRY if key in KNEELING or key.startswith("citizen") else FRAMES


def render(folder, only):
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import army
    import heading_grid
    import kit
    import render_all as art
    import unit_finish
    import wrecks

    vehicles = {key for key in art.UNITS if key.startswith(("catapult", "trebuchet"))}
    vehicles.update(("cavalry_modern", "cavalry_t34", "cavalry_churchill", "mounted_archer_modern"))

    rigs = {
        key: cls
        for key, (cls, *_) in art.UNITS.items()
        if key.startswith(("infantry", "archer", "scout", "merchant"))
        or issubclass(cls, army.Mounted) or key in vehicles
    }
    rigs.update(art.ERA_CITIZENS)
    for culture, cls in art.CITIZENS.items():
        rigs["citizen" + ("" if culture == "european" else "_" + culture)] = cls
    if only - rigs.keys():
        raise ValueError(f"Unknown land rigs: {sorted(only - rigs.keys())}")
    for key, cls in rigs.items():
        if only and key not in only:
            continue
        out = folder / key
        out.mkdir(parents=True, exist_ok=True)
        stamp = out / "meta.json"
        count = frame_count(key)
        if stamp.exists() and json.loads(stamp.read_text())["animations"]["fall"] == count:
            continue
        print("Fall", key, flush=True)
        scene = kit.reset_scene()
        actor = cls()
        mounted = isinstance(actor, army.Mounted)
        actor.root.scale = (art.CITIZEN_SCALE,) * 3
        if key in vehicles:
            motion = wrecks.Wreck(actor, count)
        else:
            motion = Motion(actor, mounted, count, key.startswith("citizen"))
        ground = kit.shadow_ground()
        unit_finish.finish(scene)
        anchor, size = kit.frame_bounds(
            scene, (-1.85, -1.85, 0), (1.85, 1.85, 2.1), 1, DENSITY
        )
        copies = heading_grid.setup(scene, ground)

        heading_grid.bake(
            scene, actor, copies, "fall", count, 8, out, ground, motion
        )
        stamp.write_text(
            json.dumps(
                {
                    "anchor": anchor,
                    "size": size,
                    "grid": [4, 2],
                    "directions": 8,
                    "animations": {"fall": count},
                    "supersample": 1,
                }
            )
        )


def pack(folder, only):
    sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
    import post

    index = {}
    stamps = {p.parent.name: p for p in folder.glob("*/meta.json")}
    if only - stamps.keys():
        raise ValueError(f"Missing renders: {sorted(only - stamps.keys())}")
    for key in sorted(only or stamps):
        stamp = stamps[key]
        info = json.loads(stamp.read_text())
        if info["animations"]["fall"] != frame_count(key):
            raise ValueError(f"Render {key} again before packing its fall")
        # 120 cells fill a 10 × 12 sheet, and 176 fill an 11 × 16 sheet.
        columns = 11 if frame_count(key) == FRAMES + LOW_ENTRY else 10
        info["animation_extra"] = {"fall": {"columns": columns, "fps": FPS}}
        data = post.citizen_sheets(str(folder), key, info, 1, DENSITY)
        clip = data["animations"]["fall"]
        clip["directions"] = 8
        clip.setdefault("density", data.get("density", DENSITY))
        clip["frame"] = list(map(int, clip["frame"]))
        index[data["sheet"]] = clip
    if not index:
        raise ValueError(f"No completed rigs in {folder}")
    manifest = Path(post.ASSETS) / "data/falls.json"
    if only:
        index = {**json.loads(manifest.read_text()), **index}
    # Keep the full bake's rig order even when only a subset was replaced.
    ordered = sorted(index, key=lambda sheet: sheet.partition("_{anim}")[0])
    manifest.write_text(json.dumps({key: index[key] for key in ordered}, indent=2) + "\n")


if __name__ == "__main__":
    if "--" in sys.argv:
        folder, *keys = sys.argv[sys.argv.index("--") + 1:]
        render(Path(folder), set(keys))
    else:
        pack(Path(sys.argv[1]), set(sys.argv[2:]))
