"""Run with blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/test_driver.py"""

import os
import sys

import bpy
from mathutils import Vector
from mathutils.bvhtree import BVHTree

sys.path.insert(0, os.path.dirname(__file__))
import caravan
import kit
import woodcutting


def surface(parent, name):
    part = next(child for child in parent.children_recursive
                if child.type == "MESH" and child.name.startswith(name))
    return BVHTree.FromPolygons([part.matrix_world @ v.co for v in part.data.vertices],
                                [p.vertices[:] for p in part.data.polygons])


def check_cart():
    kit.reset_scene()
    cart = caravan.Caravan()
    driver = cart.trader
    # Check the rendered surfaces, not just the skeleton. Dressing the driver
    # before bending the arms leaves his wrists in place but gaps in the mesh.
    for action, frames in (("idle", 12), ("walk", 16)):
        for frame in range(2 * frames + 1):
            cart.pose(action, frame / (2 * frames))
            bpy.context.view_layer.update()
            for i, side in enumerate((-1, 1)):
                where = (action, frame / 2, side)
                sleeve = surface(driver.arms[i], "forearm")
                palm = surface(driver.elbows[i], "palm")
                assert sleeve.overlap(palm), (*where, "detached hand")
                trousers = surface(driver.legs[i], "trousers")
                calf = surface(driver.knees[i], "calf bindings")
                assert trousers.overlap(calf), (*where, "detached calf")
                rein = cart.reins[i].matrix_world
                socket = driver.wrists[i].matrix_world @ woodcutting.palm_offset(side)
                assert (rein.translation - socket).length < .0001, (*where, "lost rein")
                end = rein @ Vector((0, 0, 1))
                assert (end - cart.mule.bit(side)).length < .0001, (*where, "missed bit")
        print(action, "driver joints and reins passed")


if __name__ == "__main__":
    check_cart()
