"""Check the drifter's working gear and the siege ship's loop without rendering.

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


if __name__ == "__main__":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    check_haul()
    check_transport()
    print("Fishing gear and siege transport passed")
