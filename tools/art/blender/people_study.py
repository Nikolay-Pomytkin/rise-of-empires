"""Generate the motion review inputs without touching the live art manifest."""

import math
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))

import bpy

import citizen_study
import kit
import medieval_people as people
import medieval_yards
from miniature_citizen import CitizenAsian
from stride_study import Runner


def verify(actor):
    kit.reset_scene()
    rig = actor()
    print(f"Checking {actor.__name__}")
    rig.verify_contact()
    if rig.BUILDS:
        rig.verify_surfaces()
    if isinstance(rig, people.Merchant):
        # Verify the actual evaluated staff and hand, including any reach
        # clamping in the shoulder solver.
        planted = []
        for i in range(64):
            t = i / 64
            rig.pose("walk", t)
            bpy.context.view_layer.update()
            hand = rig.wrists[0].matrix_world.translation
            tip = rig.staff.matrix_world.translation.copy()
            axis = rig.staff.matrix_world.to_3x3().col[2]
            if (hand - tip - axis * .803).length > .001:
                raise ValueError("The hand slipped off the walking stick")
            u = (t + .5) % 1
            if u < rig.STAFF_DOWN:
                tip.x += rig.GROUND * u
                planted.append(tip)
        if any(abs(v.z) > .001 or (v - planted[0]).length > .001 for v in planted):
            raise ValueError("The stick moved through its plant")


def render(out, name, actor, proof):
    folder = out / name
    folder.mkdir(exist_ok=True, parents=True)
    scene = kit.reset_scene()
    rig = actor()
    medieval_yards.workshop()
    citizen_study.lighting(scene)
    scene.world.node_tree.nodes["Background"].inputs["Strength"].default_value = .53

    def shoot(label, azimuth, elevation, height, anim, phase):
        rig.root.rotation_euler.z = math.radians(225 - azimuth)
        rig.pose(anim, phase)
        kit.frame_portrait(scene, (0, 0, .79), 1.90, 225, elevation, height)
        scene.camera.data.type = "ORTHO"
        scene.camera.data.ortho_scale = 1.90
        scene.render.resolution_x = height * 3 // 4
        kit.render_to(str(folder / (label + ".png")))

    shoot("standing", 28, 8, 800, "idle", .25)
    shoot("stride", 57, 10, 800, "walk", .35)
    if proof:
        return
    scene.cycles.samples = 10
    for label, angle, tilt in (("profile", 90, 5), ("approach", 28, 9),
                               ("away", 147, 13), ("map", 67.5, 30)):
        for i in range(16):
            shoot(f"{label}-{i}", angle, tilt, 320, "walk", i / 16)
    for i in range(16):
        shoot(f"turn-{i}", 67.5 + i*22.5, 30, 320, "walk", i / 16)
    for i in range(8):
        shoot(f"idle-{i}", 67.5, 30, 320, "idle", i / 8)
        if rig.BUILDS:
            shoot(f"work-{i}", 67.5, 30, 320, "hammer", i / 8)


if __name__ == "__main__":
    out, *args = sys.argv[sys.argv.index("--") + 1:]
    actors = dict(control=CitizenAsian, asian=Runner, european=people.European,
                  mediterranean=people.Mediterranean, scout=people.Scout, merchant=people.Merchant)
    if not (set(args) & ({"all"} | actors.keys())):
        raise SystemExit("Choose all or one or more subjects: " + ", ".join(actors))
    for name, actor in actors.items():
        if name in args or "all" in args:
            if "check" in args:
                verify(actor)
            else:
                render(Path(out).resolve(), name, actor, "proof" in args)
