"""Bake six seated readers independently, each on a 48-pose loop.

blender -b --factory-startup -P tools/art/blender/readers.py -- client/assets/sunlight

Render all poses directly onto one transparent orthographic sheet. Each pose
stands on the same ground plane. At runtime this lets a reader join mid-lesson
without replacing a neighbour or resetting the others' animation clocks.
"""

import json
import sys
from math import cos, pi, sin
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import kit
from medieval_asian import BENCHES, SEATS, Lot

POSES, COLS = 48, 18
WIDTH, HEIGHT, OFFSET, DENSITY = 40, 48, 18, 2.0
ROWS = len(SEATS) * POSES // COLS


def ease(a, b, x):
    t = min(1.0, max(0.0, (x - a) / (b - a)))
    return t * t * (3.0 - 2.0 * t)


def pose(p, i, f):
    row, seat = SEATS[i]
    # Invert the game's projection at the point under the reader's hips.
    slot = i * POSES + f
    # The scroll projects to the left. Leave room for its moving edge.
    sx = WIDTH * (slot % COLS + 0.5 - COLS / 2) + 5
    sy = HEIGHT * (ROWS / 2 - slot // COLS - 0.5) - OFFSET
    x, y = sx / 64 + sy / 32, sy / 32 - sx / 64
    t = f / POSES
    # The gaze leads the body on the way up. On return the reader draws
    # the scroll closer before settling back over it. Never move the pelvis.
    attend = ease(0.04, 0.23, t) - ease(0.43, 0.68, t)
    straighten = ease(0.09, 0.32, t) - ease(0.50, 0.76, t)
    read = ease(0.52, 0.69, t) - ease(0.76, 0.98, t)
    breath = sin(4 * pi * t)
    nod = ease(0.27, 0.36, t) - ease(0.36, 0.44, t)
    lean = 0.101 + 0.012 * breath - 0.137 * straighten + 0.03 * nod
    yaw = 0.26 * seat + 0.14 * row + 0.06 * (i % 2) + 0.09 * straighten
    turn = (0.28 * seat + 0.12 * (-1) ** i) * attend + 0.072 * sin(6 * pi * t)
    bent = -0.054 + 0.048 * straighten

    def at(u, v, z):
        return x + u * cos(yaw) - v * sin(yaw), y + u * sin(yaw) + v * cos(yaw), z

    def cloth(stations, mat):
        p.mesh.loft(
            [
                [at(w * cos(k * pi / 7), v + d * sin(k * pi / 7), z) for k in range(14)]
                for z, v, w, d in stations
            ],
            p.mat[mat],
            smooth=True,
        )

    # Underskirt over the knees. A sash fixes the robe to the waist.
    robe = "chalk" if i % 3 == 1 else "silk"
    cloth(
        [
            (0.064, 0.23, 0.14, 0.072),
            (0.30, 0.203, 0.133, 0.089),
            (0.374, 0.163, 0.128, 0.080),
            (0.399, 0.14, 0.105, 0.048),
        ],
        robe,
    )
    cloth(
        [
            (0.274, 0.071, 0.15, 0.171),
            (0.351, 0.074, 0.154, 0.194),
            (0.42, 0.022, 0.121, 0.086),
            (0.49, lean * 0.46, 0.122, 0.079),
            (0.576 + bent * 0.38, lean, 0.16, 0.085),
            (0.629 + bent * 0.44, lean, 0.106, 0.072),
            (0.65 + bent * 0.44, lean, 0.062, 0.052),
        ],
        robe,
    )
    cloth([(0.416, 0.019, 0.124, 0.097), (0.463, lean * 0.37, 0.126, 0.094)], "jade")
    neck = 0.723 + bent - 0.035 * nod
    head = lean + 0.054 - 0.061 * attend
    p.rod(at(0, lean, 0.59), at(0, head, neck), 0.054, "skin")
    cloth(
        [
            (neck - 0.083, head, 0.055, 0.055),
            (neck, head, 0.089, 0.1),
            (neck + 0.074, head, 0.078, 0.074),
        ],
        "skin",
    )
    cloth(
        [
            (neck - 0.028, head - 0.028, 0.089, 0.077),
            (neck + 0.053, head - 0.029, 0.102, 0.102),
            (neck + 0.09, head, 0.078, 0.073),
        ],
        "cap",
    )
    tilt = -0.43 + 0.51 * attend - 0.26 * nod
    for dz, w, d, h in [(0.064, 0.207, 0.196, 0.058), (0.126, 0.163, 0.14, 0.078)]:
        p.mesh.box(
            at(0, head - sin(tilt) * dz, neck + cos(tilt) * dz),
            (w, d, h),
            p.mat["cap"],
            (tilt, 0, yaw + turn),
        )
    lift = 0.524 + 0.061 * read - 0.084 * straighten
    reach = 0.314 - 0.047 * read
    # Elbow and sleeve follow the roll in each hand. The far edge is higher.
    p.mesh.box(at(0, reach, lift), (0.3, 0.152, 0.014), p.mat["canvas"], (0.47, 0, yaw))
    for sign in (-1, 1):
        p.rod(at(sign * 0.078, 0.21, 0.067), at(sign * 0.078, 0.32, 0.06), 0.04, "cap")
        p.rod(
            at(sign * 0.07, head - 0.08, neck + 0.06),
            at(sign * 0.065 + turn * 0.05, lean - 0.119, neck - 0.143),
            0.015,
            "cap",
        )
        elbow = at(sign * 0.175, 0.084 + lean * 0.55, 0.436 - 0.022 * straighten)
        wrist = at(sign * 0.142, reach - 0.044, lift - 0.024)
        p.rod(at(sign * 0.116, lean, 0.569), elbow, 0.067, robe, 0.078)
        p.rod(elbow, wrist, 0.084, robe, 0.05)
        p.rod(wrist, at(sign * 0.138, reach, lift), 0.04, "skin", 0.03)
        p.rod(
            at(sign * 0.15, reach - 0.078, lift - 0.039),
            at(sign * 0.15, reach + 0.078, lift + 0.039),
            0.016,
            "chalk",
        )


def bake(out):
    out.mkdir(parents=True, exist_ok=True)
    w, h = WIDTH * COLS, HEIGHT * ROWS
    scene = kit.reset_scene((int(w * DENSITY), int(h * DENSITY)))
    scene.camera.location = -kit.CAM_FWD * 60.0
    scene.camera.data.ortho_scale = max(w, h) / kit.PX_PER_UNIT
    scene.eevee.taa_render_samples = 24
    for i in range(len(SEATS)):
        p = Lot(87, half=None)
        p.mat.update(
            skin=kit.paint("skin", (0.7, 0.369, 0.206)),
            silk=kit.paint("robe", (0.238, 0.49, 0.465)),
            cap=kit.paint("cap", (0.023, 0.019, 0.022)),
        )
        for f in range(POSES):
            pose(p, i, f)
        p.finish()
    kit.render_to(str(out / "readers.png"))
    positions = [
        [round(BENCHES[row][0] + seat * 0.598, 4), BENCHES[row][1]]
        for row, seat in SEATS
    ]
    (out / "seats.json").write_text(json.dumps(positions) + "\n")


if __name__ == "__main__":
    bake(Path(sys.argv[-1]).resolve())
