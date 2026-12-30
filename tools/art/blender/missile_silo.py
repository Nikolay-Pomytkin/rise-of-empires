"""The striped drum, its open lid and the low blockhouse share one lot.

Only the launching owner swaps to the empty drum and airborne rocket.
Both renders use the same camera and ground anchor as the whole lot.
"""

import math

import bpy

import building_finish
import models
import modern
import modern_air
import modern_military as mil
import quarter_late
from kit import cylinder, ring, sphere


SOCKET = (-0.44, -0.09)


def _drum(p, m, loaded):
    x, y = SOCKET

    def course(z, h, r, colour, tip=None):
        cylinder(r, h, (x, y, z + h / 2), m[colour], verts=48, radius_top=tip)

    course(0.025, 0.09, 0.858, "dark_concrete")
    course(0.115, 0.26, 0.817, "concrete", 0.73)
    course(0.375, 0.065, 0.752, "steel")
    course(0.44, 0.022, 0.737, "rubber")
    course(0.462, 0.018, 0.573, "iron")
    course(0.48, 0.012, 0.477, "interior")
    for r, z, mat in ((0.735, 0.464, "steel"), (0.541, 0.484, "steel"), (0.469, 0.499, "rubber")):
        ring(r, 0.015, (x, y, z), m[mat], segments=48)
    for i in range(24):
        a = i * math.tau / 24
        u, v = math.cos(a), math.sin(a)
        p.block(x + 0.651 * u, y + 0.651 * v, 0.46, 0.151, 0.079, 0.009, m["yellow"], a + 0.31)
        p.post(x + 0.511 * u, y + 0.511 * v, 0.478, 0.02, 0.013, m["concrete"])
        if i % 2 == 0:
            p.block(x + 0.785 * u, y + 0.785 * v, 0.102, 0.113, 0.117, 0.268, m["dark_concrete"], a)
            p.block(x + 0.791 * u, y + 0.791 * v, 0.185, 0.114, 0.12, 0.089, m["team"], a)

    if loaded:
        _missile(p, m, x, y)

    # The inside of the lid catches a crescent of daylight behind the drum.
    tilt = math.radians(67)
    rot = (tilt, 0, 0)
    for r, h, offset, material in ((0.56, 0.12, 0, "steel"), (0.517, 0.04, 0.06, "olive"),
                                    (0.44, 0.023, 0.08, "cladding"), (0.205, 0.052, 0.09, "steel")):
        at = (x, 0.746 - offset * math.sin(tilt), 0.935 + offset * math.cos(tilt))
        cylinder(r, h, at, m[material], verts=40, rot=rot)
    ring(0.508, 0.018, (x, 0.66, 0.972), m["white"], rot=rot, segments=40)
    for side in (-1, 1):
        a = x + side * 0.387
        p.block(a, 0.593, 0.132, 0.135, 0.225, 0.351, m["steel"])
        p.rod((a, 0.436, 0.425), (a, 0.638, 0.95), 0.03, m["iron"])


def _missile(p, m, x, y):
    def course(z, h, r, colour, tip=None):
        cylinder(r, h, (x, y, z + h / 2), m[colour], verts=48, radius_top=tip)

    # A broad band of team colour is visible even in the training portrait.
    course(0.49, 0.94, 0.217, "white")
    course(0.56, 0.18, 0.224, "steel")
    course(0.76, 0.245, 0.221, "team")
    course(1.378, 0.05, 0.224, "iron")
    course(1.428, 0.15, 0.217, "white", 0.175)
    course(1.578, 0.12, 0.175, "fuel_red", 0.159)
    course(1.698, 0.43, 0.159, "fuel_red", 0.026)
    sphere(0.026, (x, y, 2.128), m["fuel_red"])
    for z in (0.746, 1.015, 1.345):
        ring(0.217, 0.007, (x, y, z), m["iron"])
    for i in range(4):
        a = math.tau * (i + 0.5) / 4
        u, v = math.cos(a), math.sin(a)
        p.block(x + 0.218 * u, y + 0.218 * v, 1.046, 0.009, 0.062, 0.25, m["interior"], a)


def rocket():
    p = quarter_late.Lot(True)
    _missile(p, modern_air._mats(), *SOCKET)
    p.finish()
    building_finish.finish(bpy.context.scene)


def _blockhouse(p, m):
    p.block(0.91, 0.25, 0.024, 0.891, 1.92, 0.129, m["dark_concrete"])
    p.block(0.91, 0.25, 0.15, 0.803, 1.853, 0.521, m["concrete"])
    for y in (-0.6, -0.152, 0.295, 0.742, 1.124):
        p.block(0.915, y, 0.11, 0.879, 0.084, 0.529, m["dark_concrete"])
    p.block(0.91, 0.25, 0.596, 0.901, 1.926, 0.091, m["team"])
    p.block(0.91, 0.25, 0.686, 0.934, 1.958, 0.079, m["steel"])
    p.block(0.91, 0.25, 0.76, 0.865, 1.879, 0.02, m["gravel_roof"])
    # Deep continuous ribbon of glass on the two visible sides.
    for i in range(5):
        p.block(0.91, -0.685, 0.429, 0.71, 0.032, 0.127, m["interior"])
        p.block(0.638 + 0.136 * i, -0.704, 0.44, 0.118, 0.015, 0.103, m["curtain"])
    for i in range(4):
        p.block(0.501, -0.38 + 0.448 * i, 0.403, 0.026, 0.355, 0.138, m["curtain"])
    for i in range(3):
        p.block(0.91, -0.899 + 0.071 * i, 0.029, 0.564, 0.245, 0.044 * (i + 1), m["concrete"])
    p.block(0.91, -0.69, 0.151, 0.334, 0.029, 0.268, m["door_steel"])
    p.block(0.91, -0.71, 0.153, 0.012, 0.02, 0.26, m["steel"])
    p.block(0.91, -0.736, 0.39, 0.473, 0.131, 0.025, m["iron"])
    for side in (-1, 1):
        p.block(0.91 + side * 0.268, -0.705, 0.317, 0.051, 0.038, 0.05, m["lamp"])
    for i in range(2):
        y = -0.473 + i * 0.339
        p.block(0.912, y, 0.771, 0.55, 0.286, 0.08, m["cladding"])
        for j in range(8):
            p.block(0.688 + j * 0.064, y, 0.851, 0.034, 0.235, 0.014, m["iron"])
    cylinder(0.152, 0.28, (0.91, 0.75, 0.911), m["concrete"], verts=20)
    cylinder(0.264, 0.067, (0.91, 0.75, 1.066), m["team"], verts=28)
    sphere(0.244, (0.91, 0.75, 1.26), m["radome"], subdiv=3, smooth=False)
    cylinder(0.009, 0.184, (0.91, 0.75, 1.578), m["iron"], verts=6)
    sphere(0.024, (0.91, 0.75, 1.674), m["fuel_red"])


def build(loaded=True):
    p = quarter_late.Lot(True)
    m = modern_air._mats()
    models.dirt_patch(1.5, 1.5, seed=248, mat=m["apron"])
    for i in range(6):
        for j in range(6):
            p.block((i - 2.5) * 0.467, (j - 2.5) * 0.467, 0, 0.46, 0.46, 0.031, m["apron"])
    _drum(p, m, loaded)
    _blockhouse(p, m)
    mil.fence(p.mesh, m, [(-0.802, -1.35), (-1.353, -1.35), (-1.353, 1.35),
                          (1.351, 1.35), (1.351, -1.35), (0.576, -1.35)], h=0.27)
    for x in (-0.737, 0.493):
        p.block(x, -1.343, 0, 0.087, 0.089, 0.29, m["dark_concrete"])
        p.block(x, -1.343, 0.29, 0.091, 0.093, 0.089, m["team"])
        p.block(x, -1.343, 0.38, 0.076, 0.078, 0.043, m["lamp"])
    for i in range(10):
        p.block(-0.669 + i * 0.121, -1.348, 0.256, 0.122, 0.03, 0.054, m["fuel_red" if i % 2 else "white"])
    mil.light_mast(m, -1.251, 0.794, h=1.08, turn=math.radians(-25), lamps=2)
    modern.flagpole(m, 1.241, -1.201, h=1.114, w=0.392, fh=0.238)
    p.finish()
    building_finish.finish(bpy.context.scene)
