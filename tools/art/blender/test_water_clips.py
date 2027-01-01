"""Check fishing gear and siege crossings without rendering.

blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/test_water_clips.py
"""
import math
import os
import sys


def check_haul():
    import bpy
    from mathutils import Matrix, Vector
    import render_all as art

    scene = art.kit.reset_scene()
    make, _, bounds, _ = art.UNITS["fishing_boat_industrial"]
    boat = make()
    (ax, ay), (w, h) = art.kit.frame_bounds(scene, *bounds, 1, art.DENSITY)
    scale = art.kit.PX_PER_UNIT * art.DENSITY
    copies = art.heading_grid.setup(scene, None)
    first = []
    for i in range(19):
        boat.pose("fish", i / 18)
        bpy.context.view_layer.update()
        assert boat.curtain.users_collection == (copies[0].instance_collection,), "missing net on other headings"
        # A float which escapes its cell appears beside another heading.
        for d in range(8):
            face = Matrix.Rotation(math.tau * d / 8, 4, "Z")
            for part in (boat.headrope, *boat.ripples):
                if part.hide_render:
                    continue
                transform = face @ part.matrix_world
                for corner in part.bound_box:
                    p = transform @ Vector(corner)
                    x = ax + scale * art.kit.CAM_RIGHT.dot(p)
                    y = ay + scale * art.kit.CAM_UP.dot(p)
                    assert 2 < x < w - 2 and 2 < y < h - 2, (i, d, part.name, x, y)
        # At the seam each float and fish takes its neighbour's place.
        if i in (0, 18):
            gear = [*boat.floats, *boat.ripples, *boat.fish]
            visible = [p.matrix_basis.copy() for p in gear if not p.hide_render]
            if not i:
                first = visible
            else:
                assert len(visible) == len(first) > 0
                for start, end in zip(first, visible):
                    assert all((a - b).length < .0001 for a, b in zip(start, end)), "jump at loop seam"
    boat.pose("sail", 0.)
    assert boat.curtain.hide_render


def check_transport():
    import render_all as art

    art.kit.reset_scene()
    ship = art.transport.Transport()
    poses = []
    for step in range(19):
        ship.pose("row", step / 18)
        poses.append(tuple(round(v, 5) for v in ship.float.rotation_euler))
    assert len(set(poses[:-1])) == 18 and poses[0] == poses[-1]


def check_ferries():
    import render_all as art

    for key in ("catapult_modern", "trebuchet_modern", "catapult_type63", "trebuchet_k9"):
        art.kit.reset_scene()
        make, actions, _, _ = art.UNITS[key]
        assert "row" in actions, key
        rig = make()
        rig.pose("attack", 0.)
        poses = []
        for i in range(19):
            rig.pose("row", i / 18)
            deck = rig.ferry.root
            assert not deck.hide_render and not rig.ferry.cut.hide_render, key
            # The barrel or rack stays fixed above the moving deck, even
            # after a shot. Check the whole chain down to the wheels.
            weapon = getattr(rig, "rack", None) or rig.gun
            transform = weapon.matrix_basis.copy()
            while weapon.parent != rig.root:
                weapon = weapon.parent
                transform = weapon.matrix_basis @ transform
            local = deck.matrix_basis.inverted() @ transform
            if not i:
                start = local
            assert local.translation.z > rig.ferry.DECK + .35, key
            assert all((a - b).length < .0001 for a, b in zip(start, local)), (key, i)
            poses.append(tuple(round(v, 5) for v in deck.rotation_euler))
        assert len(set(poses[:-1])) == 18 and poses[0] == poses[-1], key
        rig.pose("walk", .25)
        assert deck.hide_render and rig.ferry.cut.hide_render, key
        assert weapon.location.length < .0001 and all(abs(a) < .0001 for a in weapon.rotation_euler), key


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    check_haul()
    check_transport()
    check_ferries()
    print("Fishing gear, siege ship and powered ferries passed")
