"""Bake tight, looping insets in the same projection as the production buildings.

blender -b --factory-startup -t 3 --python-exit-code 1 -P tools/art/blender/activity.py -- target/activity [look ...]
Then use tools/art/pack_activity.py with the same output directory.
"""

import json
import sys
from math import cos, pi, sin, tau
from pathlib import Path

import bpy
from mathutils import Matrix, Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
import citizen_sculpt
import kit
import models
import render_all


def ease(x, a, b):
    t = min(1, max(0, (x - a) / (b - a)))
    return t * t * (3 - 2 * t)


def hold(x, a, b, c, d):
    return ease(x, a, b) - ease(x, c, d)


def pigs(scene, name):
    """Root, push the dirt aside, then lift to sniff. Work from the bind
    pose each time so the herd can be sampled in any order."""
    pen = scene.objects["pigs"]
    mesh = pen.data
    rest = [v.co.copy() for v in mesh.vertices]
    herd = pen["herd"]
    # Turn the snouts toward the nearer ends of the trough. The original
    # builder already offsets the two animals slightly along its length.
    feeders = [p for p in herd if p["pose"] == "feed"]
    if feeders:
        first, second = feeders
        gap = Vector(first["neck"]) - Vector(second["neck"])
        a = first["heading"]
        offset = gap.dot(Vector((-sin(a), cos(a), 0)))
        direction = 1 if offset > 0 else -1
        reach = 0.91 - 2.5 * abs(offset)

    # Tiny dark marks only visible as a pig lifts its face out of the mud.
    eye = kit.paint("pig_eye", (0.023, 0.012, 0.009), roughness=0.36)
    nostril = kit.paint("nostril", (0.16, 0.042, 0.033))

    def face(pig):
        a, size = pig["heading"], pig["size"]
        for side in (-1, 1):
            across = Vector((-sin(a), cos(a), 0)) * (side * size)
            nose = Vector(pig["nose"]) + across * 0.010
            yield kit.sphere(0.006 * size, nose, nostril, subdiv=1), nose
            if pig["pose"] != "lie":
                at = Vector(pig["brow"]) + across * 0.039
                yield kit.sphere(0.009 * size, at, eye, subdiv=1), at

    rigs = [(pig, list(face(pig))) for pig in herd]

    def pose(pig, features, t):
        body, head, left, right, legs, tail, end = pig["parts"]
        neck = Vector(pig["neck"])
        a, size, seed = pig["heading"], pig["size"], pig["seed"]
        forward = Vector((cos(a), sin(a), 0))
        across = Vector((-sin(a), cos(a), 0))
        u = (t + seed * 0.382) % 1
        phase = tau * u
        # A second, shorter nose push while down.
        down = hold(u, 0.04, 0.23, 0.54 + 0.05 * (seed % 3), 0.82)
        push = hold(u, 0.32, 0.42, 0.47, 0.58)
        pitch = -0.12 + 0.53 * down + 0.075 * push
        turn = 0.32 * sin(phase + 0.35) + 0.11 * cos(2 * phase)
        # Settle onto the forelegs before lowering the snout. Push back
        # out of the trough a little before the head lifts again.
        weight = hold(u, 0.00, 0.19, 0.50 + 0.05 * (seed % 3), 0.78)
        shift = forward * (0.016 * weight + 0.008 * push - 0.01) + across * (0.009 * sin(phase))
        shift.z = 0.005 * cos(phase) - 0.003 * weight - 0.002 * push
        if pig["pose"] == "root":
            pitch -= 0.47
        elif pig["pose"] == "feed":
            pitch = -0.63 + 0.35 * down + 0.08 * push
            turn = direction * (reach + 0.09 * sin(phase))
            shift -= forward * 0.016
        elif pig["pose"] == "lie":
            # A breath and a sleepy lift of the chin.
            pitch = -0.19 * (1 - down)
            turn *= 0.32
            shift = Vector((0, 0, 0.005 * sin(phase)))
        shift *= size

        for i in range(body, head):
            mesh.vertices[i].co = rest[i] + shift
        for i in range(legs, tail):
            # The top of each thigh follows the weight, trotters stay planted.
            mesh.vertices[i].co = rest[i] + shift * ease((rest[i].z - pig["z"]) / size, 0.035, 0.08)
        nod = Matrix.Rotation(turn, 3, "Z") @ Matrix.Rotation(pitch, 3, across)
        for i in range(head, left):
            # Tuck the open first ring of the neck inside the shoulders.
            offset = rest[i] - neck
            if i < head + 8:
                offset *= 0.76
            mesh.vertices[i].co = neck + shift + nod @ offset
        for feature, point in features:
            feature.location = neck + shift + nod @ (point - neck)
        for side, start, stop in ((-1, left, right), (1, right, legs)):
            hinge = (rest[start] + rest[start + 1]) / 2
            flick = hold((u + side * 0.06) % 1, 0.65, 0.73, 0.77, 0.9)
            perk = Matrix.Rotation(-0.22 - 0.98 * flick, 3, across)
            for i in range(start, stop):
                ear = hinge + perk @ (rest[i] - hinge)
                mesh.vertices[i].co = neck + shift + nod @ (ear - neck)
        swish = Matrix.Rotation(0.78 * sin(phase * 2) * down, 3, forward)
        for i in range(tail, end):
            mesh.vertices[i].co = rest[tail] + shift + swish @ (rest[i] - rest[tail])

    def animate(t):
        for pig, features in rigs:
            pose(pig, features, t)
        mesh.update()

    return animate


def horses(scene, name):
    """Pivot the neck at the withers. Keep the feet planted and counter-rotate
    the poll as the neck lowers so the nose stays ahead of the front legs."""

    def child(obj, name):
        return next(o for o in obj.children if o.name.split(".")[0] == name)

    rigs = []
    reins = [o for o in scene.objects if "hitch" in o]
    for body in scene.objects:
        if body.name.split(".")[0] == "horse_body":
            # The riding rig carries the legs with its barrel. In the yard
            # only the shoulders and haunches should shift over the hooves.
            for leg in body.children:
                if leg.name.split(".")[0] == "leg":
                    leg.parent = body.parent
                    leg.location += body.location
            neck = child(body, "neck")
            head = child(neck, "head")
            ears = [(o, o.rotation_euler.copy()) for o in head.children if o.location.z > 0.09]
            back = body.parent.parent.location.y > -0.8 if reins else neck.rotation_euler.y > 1
            rigs.append((body, neck, head, child(body, "tail"), ears, back, body.location.copy()))
    assert len(rigs) == 2

    def animate(t):
        for body, neck, head, tail, ears, back, rest in rigs:
            u = (t + (0.49 if back else 0)) % 1
            phase = tau * u
            lower = hold(u, 0.045, 0.23, 0.60, 0.79)
            sniff = hold(u, 0.255, 0.32, 0.395, 0.47)
            glance = hold(u, 0.74, 0.82, 0.88, 0.985)
            chew = sin(phase * 9) * lower
            pitch = 0.085 + (1.65 if back else 1.35) * lower + 0.21 * sniff - 0.09 * glance
            if reins:
                pitch = 0.17 + 0.33 * lower + 0.21 * sniff - 0.11 * glance
            neck.rotation_euler = (
                0,
                pitch + 0.036 * sin(phase * 3),
                0.12 * cos(phase * 2) + 0.32 * glance - 0.13 * sniff,
            )
            head.rotation_euler = (
                0.07 * sin(phase * 3),
                0.14 - 0.62 * pitch + 0.15 * lower + 0.062 * chew,
                0.19 * glance,
            )
            # Transfer weight to the front legs just ahead of the nod.
            weight = hold(u, 0.01, 0.2, 0.565, 0.76)
            body.location = rest + Vector((0.020 * weight, 0.008 * sin(phase), 0.006 * cos(phase * 3) - 0.009 * weight))
            flick = sin((u - 0.38) * tau * 5) * hold(u, 0.34, 0.425, 0.52, 0.63)
            tail.rotation_euler = (
                0.12 * cos(phase * 2) + 0.83 * flick,
                0.16 + 0.28 * flick**2,
                0.13 * sin(phase * 3),
            )
            for i, (ear, angle) in enumerate(ears):
                ear.rotation_euler.y = angle.y - 0.58 * hold(
                    u, 0.69 + 0.02 * i, 0.73 + 0.02 * i, 0.76 + 0.02 * i, 0.81 + 0.02 * i
                )

        if reins:
            bpy.context.view_layer.update()
            for r in reins:
                bit = r["poll"].matrix_world @ Vector((0.2, 0.052 * r["side"], -0.17))
                models.stretch(r, bit, r["hitch"])

    return animate


def part(scene, name):
    mesh = next(o.data for o in scene.objects if o.type == "MESH" and name in o.data.attributes)
    tags = mesh.attributes[name].data
    return mesh, [(v, v.co.copy()) for v in mesh.vertices if tags[v.index].value]


def mill(scene, name):
    ancient = name.endswith("_ancient")
    mesh, rotor = part(scene, "mill_rotor")
    axle = Vector((-0.662, 0.081, 0.521) if ancient else (-0.647, -0.028, 0.631))
    foam = kit.paint("spray", (0.73, 0.95, 0.97))
    drops = [kit.sphere(0.015 + i % 3 * 0.005, axle, foam) for i in range(10)]

    def animate(t):
        # Half a revolution repeats both the spokes (10/12) and the 16 buckets.
        turn = Matrix.Rotation(pi * t, 3, "X")
        for v, rest in rotor:
            v.co = axle + turn @ (rest - axle)
        mesh.update()
        for i, drop in enumerate(drops):
            u = (t * (5 + i % 3) + i * 0.618) % 1
            drop.location = (
                axle.x - 0.085 + 0.059 * (i % 4) - 0.036 * u,
                axle.y - 0.205 - (0.17 + 0.05 * (i % 3)) * u,
                0.05 + (0.38 + i % 4 * 0.092) * u * (1 - u),
            )
            drop.scale = (sin(u * pi),) * 3

    return animate


def person(name, x, y, facing, cloth, height=0.68):
    """Reuse the human sculpt and the game's sleeve/shoulder deformation."""
    culture = next((key for key in render_all.CITIZENS if key in name), "european")
    key = "citizen" + name[name.index("_") :] if "_" in name else "citizen"
    # The late markets have regional architecture but share their era's clothes.
    if name.endswith(("_industrial", "_modern")):
        key = "citizen_" + name.rsplit("_", 1)[1]
    rig = render_all.ERA_CITIZENS.get(key, render_all.CITIZENS[culture])()
    rig.root.location = (x, y, 0.042)
    rig.root.rotation_euler.z = facing
    rig.root.scale = (height,) * 3
    dye = kit.paint("homespun_" + str(cloth), cloth, tuple(v * 0.48 for v in cloth), scale=20)
    if name.endswith("_modern") or name == "barracks_industrial":
        # Swap work helmets and civilian hats for short peaked caps.
        for obj in rig.hat_pivot.children_recursive:
            obj.hide_render = True
        band = kit.paint("cap band", (0.094, 0.081, 0.07))
        kit.cylinder(0.116, 0.093, (-0.004, 0, 0.196), dye, radius_top=0.123, parent=rig.hat_pivot)
        kit.cylinder(0.117, 0.029, (-0.004, 0, 0.154), band, parent=rig.hat_pivot)
        kit.sphere(0.097, (0.106, 0, 0.145), band, scale=(0.76, 1, 0.094), parent=rig.hat_pivot)
    for obj in rig.root.children_recursive:
        for slot in obj.material_slots:
            if slot.material and slot.material.get("team"):
                slot.material = dye
    rig.pose("idle", 0)
    return rig


# Site the trade in the open aisle of each plan. Left and rear stalls are
# often under the team's painted canvas and would obscure the exchange.
AISLES = {
    "market_ancient": (-0.57, -1.10, -0.12, 0.59),
    "market_asian_ancient": (0.605, -1.13, -0.10, 0.51),
    # Trade beside the fountain, clear of the foreground stall's striped awning.
    "market_mediterranean_ancient": (-1.24, 0.07, -1.52, 0.53),
    "market_industrial": (0.026, -1.25, -0.12, 0.48),
    "market_modern": (-1.115, -0.686, -0.08, 0.39),
    # Both new street plans leave the south side of the court open for trade.
    "market_asian_industrial": (-0.40, -1.15, -0.10, 0.53),
    "market_asian_modern": (-0.40, -1.10, -0.10, 0.53),
    "market_mediterranean_industrial": (-0.40, -1.15, -0.10, 0.53),
    "market_mediterranean_modern": (-0.40, -1.15, -0.10, 0.53),
}


def market(scene, name):
    # A draper holds out a folded length of saffron cloth for inspection.
    x, y, angle, h = AISLES.get(name, (0.344, -1.244, -0.09, 0.68))
    seller = person(name, x, y, angle, (0.09, 0.45, 0.41), h)
    gap, scale = 1.02, 0.94
    buyer = person(
        name, x + gap * h * cos(angle), y + gap * h * sin(angle), pi + angle, (0.76, 0.27, 0.105), h * scale
    )
    bundle = kit.empty("sample", parent=seller.root)
    gold = kit.paint("saffron", (1.0, 0.56, 0.07))
    braid = kit.paint("border", (0.53, 0.097, 0.046))
    for i in range(3):
        kit.box((0.185, 0.34, 0.042), (0, 0, 0.035 * i), gold, parent=bundle)
        kit.box((0.189, 0.022, 0.043), (0, -0.10, 0.035 * i), braid, parent=bundle)
    mesh, linen = part(scene, "linen") if name not in AISLES else (None, ())

    def animate(t):
        phase = tau * t
        show = hold(t, 0.07, 0.28, 0.69, 0.84)
        inspect = hold(t, 0.235, 0.38, 0.56, 0.72)
        nod = hold(t, 0.56, 0.605, 0.62, 0.68)
        turn = 1 - hold(t, 0.02, 0.19, 0.8, 0.965)
        breath = sin(2 * phase)
        seller._stand(0.64 - 0.035 * show, 0.075 + 0.28 * show + 0.021 * breath, 0.56 * turn)
        seller.head.rotation_euler = (0, 0.10 - 0.19 * show + 0.15 * inspect, -0.28 * turn)
        bundle.location = (0.255 + 0.28 * show, 0.21 * turn, 0.765 + 0.119 * show + 0.012 * breath)
        for side in (-1, 1):
            seller._work_arm(side, bundle.location + Vector((0, side * 0.122, -0.04)))
        buyer._stand(0.635 - 0.037 * inspect, 0.048 + 0.39 * inspect + 0.018 * cos(2 * phase), -0.12 * inspect)
        buyer.head.rotation_euler = (0.08 * inspect, 0.19 * show - 0.32 * inspect + 0.21 * nod, 0.67 * turn)
        # Use the hand nearest the camera. Reach over the fold, feel along the braid,
        # and clear the cloth before the draper takes it back. The buyer
        # faces the other way and has a slightly shorter reach.
        stroke = hold(t, 0.38, 0.46, 0.48, 0.56)
        touch = Vector((gap - bundle.location.x - 0.065 + 0.095 * stroke, 0.10, bundle.location.z + 0.113)) / scale
        hand = Vector((0.105, 0.181, 0.635)).lerp(touch, inspect)
        hand.z += 0.69 * inspect * (1 - inspect)
        buyer._work_arm(1, hand)
        buyer._work_arm(-1, (0.145 + 0.178 * inspect, -0.174, 0.683 + 0.158 * show))
        for rig in (seller, buyer):
            citizen_sculpt.deform(rig)
        # Let the free edge lift in successive ripples. Keep its seam pinned.
        for v, rest in linen:
            w = ease(-rest.y, 0.47, 1.20) ** 2
            ripple = (0.036 * sin(2 * tau * t - 4 * rest.x) + 0.017 * sin(3 * tau * t - 8 * rest.x)) * w
            v.co = rest + Vector((0.26 * ripple, -0.57 * ripple, ripple))
        if mesh is not None:
            mesh.update()

    return animate


def drill(scene, name):
    # A short call-and-response drill, two high steps and a salute.
    lane = "asian" in name or "ancient" in name
    spots = ((-0.205, -1.174), (0.309, -0.28)) if lane else ((-0.072, -0.915), (0.56, -1.225))
    height = 0.67
    if name == "barracks_industrial":
        spots, height = ((0.08, -0.78), (0.855, -0.9)), 0.50
    if name == "barracks_modern":
        spots, height = ((0.19, -0.9), (0.66, -0.9), (1.12, -0.9)), 0.48
    recruits = [person(name, x, y, -1.99, (0.26, 0.32, 0.43), height) for x, y in spots]

    def animate(t):
        for i, rig in enumerate(recruits):
            u = (t - i * 0.025) % 1
            salute = hold(u, 0.61, 0.705, 0.84, 0.945)
            lift = [hold(u, a, a + 0.094, a + 0.131, a + 0.227) for a in (0.039, 0.307)]
            step = lift[0] - lift[1]
            rig._stand(0.635 - 0.019 * abs(step), -0.015, -0.151 * step, feet=(-0.036, 0.035))
            for j, side in enumerate((-1, 1)):
                rig.legs[j].rotation_euler.y -= 1.05 * lift[j]
                rig.knees[j].rotation_euler.y += 0.95 * lift[j]
                rig.arms[j].rotation_euler = (0.14 * side, 0.135 - 0.87 * step * side, 0)
                rig.elbows[j].rotation_euler.y = -0.28 - 0.32 * max(step * side, 0)
            if salute:
                rig._arm_to(
                    -1, (0.13 + 0.19 * sin(pi * salute), -0.205 - 0.185 * sin(pi * salute), 0.619 + 0.65 * salute)
                )
            rig.head.rotation_euler = (0, -0.06 * salute, 0.27 * salute + 0.094 * step)
            citizen_sculpt.deform(rig)

    return animate


def aims(scene, name):
    """The gun turned to each heading in turn, from +X round to the left. The
    game picks the frame by where it aims, not by the clock."""
    mount = scene.objects["mount"]

    def animate(t):
        mount.rotation_euler.z = tau * t

    return animate


def aerial(scene, name):
    """The control tower's aerial, going round."""
    dish = scene.objects["aerial"]
    start = dish.rotation_euler.z

    def animate(t):
        dish.rotation_euler.z = start - tau * t

    return animate


def windsock(scene, name):
    """The windsock on a wind that comes and goes, its mouth held open."""
    mesh = scene.objects["sock"].data
    cloth = [(v, v.co.copy()) for v in mesh.vertices]
    mouth, end = (f(co.y for _, co in cloth) for f in (min, max))
    x = sum(co.x for _, co in cloth) / len(cloth)

    def animate(t):
        swing = 0.13 * sin(tau * t) + 0.05 * sin(2 * tau * t + 1)
        for v, rest in cloth:
            u = (rest.y - mouth) / (end - mouth)
            along = rest.y - mouth
            v.co = (
                rest.x + along * sin(swing) + 0.03 * u * sin(3 * tau * t - 5 * u),
                mouth + along * cos(swing),
                rest.z + 0.045 * u * sin(2 * tau * t - 4 * u) - 0.02 * u * cos(tau * t),
            )
        mesh.update()

    return animate


def middle(scene, name):
    """Where the middle of an object is on the picture, in world px from the
    lot's ground point."""
    obj = scene.objects[name]
    bpy.context.view_layer.update()
    at = obj.matrix_world.translation
    if obj.type == "MESH":
        at = obj.matrix_world @ (sum((Vector(c) for c in obj.bound_box), Vector()) / 8)
    return [round(at.dot(axis) * kit.PX_PER_UNIT) for axis in (kit.CAM_RIGHT, kit.CAM_UP)]


def bake(root, name, center, size, count, ticks, motion):
    model, look = SHARED.get(name, (name, name))
    path = root / name
    path.mkdir(parents=True, exist_ok=True)
    print("Baking", name, flush=True)
    w, h = size
    scene = kit.reset_scene((w * 4, h * 4))
    render_all.STATIC[model][0]()
    render_all._building_pass(scene, model)
    if isinstance(center, str):
        center, _, up = center.partition("+")
        center = middle(scene, center)
        center[1] += int(up or 0)
    scene.eevee.taa_render_samples = 12
    camera = scene.camera
    camera.location = (kit.CAM_RIGHT * center[0] + kit.CAM_UP * center[1]) / kit.PX_PER_UNIT - kit.CAM_FWD * 60
    camera.data.ortho_scale = max(size) / kit.PX_PER_UNIT
    kit.render_to(str(path / "rest.png"))
    animate = motion(scene, name)
    # Only what aims wears its owner's colours on the part that moves.
    painted = motion is aims
    if painted:
        kit.render_mask_to(str(path / "rest_mask.png"))
    for i in range(count):
        animate(i / count)
        kit.render_to(str(path / f"{i:03}.png"))
        if painted:
            kit.render_mask_to(str(path / f"{i:03}_mask.png"))
    meta = dict(center=center, size=size, frames=count, ticks=ticks, look=look, painted=painted)
    (path / "clip.json").write_text(json.dumps(meta))


# Clips that aren't named for the sprite they are of, or for the model they
# are taken of: that model, then that sprite. An airfield has two of them, and
# a gun is drawn over its emplacement alone.
SHARED = {
    "airfield_modern_aerial": ("airfield_modern", "airfield_modern"),
    "anti_air_gun_pit": ("anti_air_gun", "anti_air_gun_pit"),
    "anti_air_gun_pit_modern": ("anti_air_gun_modern", "anti_air_gun_pit_modern"),
}


def clips():
    for name in render_all.STATIC:
        if name.startswith("farm_pigs"):
            yield name, (0, 3), (184, 96), 48, 48, pigs
    for era in ("", "_ancient"):
        for culture in ("_asian", "", "_mediterranean"):
            suffix = culture + era
            yield "stable" + suffix, (16, 7), (120, 94), 144, 144, horses
            yield "lumber_mill" + suffix, (-14, 14), (76, 74), 48, 48, mill
            if not era:
                yield "market" + suffix, (56, 14), (84, 90), 112, 112, market
            yield "barracks" + suffix, (40, 6), (104, 82), 48, 48, drill
    yield "stable_industrial", (0, -10), (110, 84), 144, 144, horses
    for name, (x, y, angle, h) in AISLES.items():
        yield name, (round((x - y) * 32), round((x + y) * 16 + 15)), (98, 86), 112, 112, market
    for era in ("industrial", "modern"):
        yield "barracks_" + era, (47, 8), (104, 82), 48, 48, drill
    for suffix in ("", "_modern"):
        yield "airfield" + suffix, "sock", (60, 52), 40, 80, windsock
    yield "airfield_modern_aerial", "aerial", (64, 48), 48, 96, aerial
    # A picture for each heading. Nothing plays it: see `aims`.
    yield "anti_air_gun_pit", "mount+32", (88, 88), 32, 32, aims
    yield "anti_air_gun_pit_modern", "mount+38", (112, 100), 32, 32, aims


if __name__ == "__main__":
    folder, *looks = sys.argv[sys.argv.index("--") + 1 :]
    for clip in clips():
        if not looks or clip[0] in looks:
            bake(Path(folder).resolve(), *clip)
