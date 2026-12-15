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
COSTUMES = {
    "asian": ("silk", "chalk", "silk") * 2,
    "mediterranean": ("indigo", "chalk", "madder", "chalk", "indigo", "silk"),
    "european": ("madder", "indigo", "cap", "indigo", "madder", "cap"),
    "asian_ancient": ("ochre", "indigo", "canvas", "silk", "madder", "canvas"),
    "mediterranean_ancient": ("canvas", "chalk", "chalk") * 2,
    "ancient": ("silk", "madder", "ochre", "indigo", "silk", "canvas"),
    "industrial": ("cap", "indigo", "indigo") * 2,
    "modern": ("indigo", "madder", "chalk", "ochre", "cap", "silk"),
}


def ease(a, b, x):
    t = min(1.0, max(0.0, (x - a) / (b - a)))
    return t * t * (3.0 - 2.0 * t)


def pose(p, i, f, look):
    row, seat = SEATS[i]
    # Invert the game's projection at the point under the reader's hips.
    slot = i * POSES + f
    # The reading material projects left. Leave room for its moving edge.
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
    robe = COSTUMES[look][i]
    tailored = look in ("industrial", "modern")
    book = tailored or look in ("mediterranean", "european")
    if tailored:
        for s in (-1, 1):
            knee = at(s * 0.082, 0.227, 0.33)
            p.rod(at(s * 0.082, 0, 0.326), knee, 0.075, "indigo", 0.067)
            p.rod(knee, at(s * 0.078, 0.205, 0.065), 0.065, "indigo", 0.042)
    else:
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
    if tailored:
        cloth(
            [
                (0.592 + bent * 0.44, lean, 0.137, 0.096),
                (0.65 + bent * 0.44, lean, 0.068, 0.066),
            ],
            "chalk",
        )
    else:
        cloth(
            [(0.416, 0.019, 0.124, 0.097), (0.463, lean * 0.37, 0.126, 0.094)], "jade"
        )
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
    if look == "mediterranean":
        # Folded linen cap, narrow contrasting band and a shoulder mantle.
        linen = "chalk" if i % 3 != 1 else "madder"
        cloth(
            [
                (neck + z, head - sin(tilt) * z, r, r)
                for z, r in (
                    (0.012, 0.103),
                    (0.048, 0.126),
                    (0.093, 0.108),
                    (0.13, 0.082),
                    (0.15, 0.027),
                )
            ],
            linen,
        )
        cloth(
            [
                (neck + z, head - sin(tilt) * z, r, r)
                for z, r in ((0.035, 0.123), (0.055, 0.129), (0.069, 0.124))
            ],
            "ochre",
        )
        cloth(
            [
                (0.52 + bent, lean - 0.018, 0.181, 0.107),
                (0.59 + bent, lean - 0.009, 0.19, 0.098),
                (0.646 + bent, lean, 0.105, 0.082),
            ],
            linen,
        )
    elif look == "asian":
        for dz, w, d, h in [(0.064, 0.207, 0.196, 0.058), (0.126, 0.163, 0.14, 0.078)]:
            p.mesh.box(
                at(0, head - sin(tilt) * dz, neck + cos(tilt) * dz),
                (w, d, h),
                p.mat["cap"],
                (tilt, 0, yaw + turn),
            )
    elif look == "industrial":
        p.mesh.box(
            at(0, head - 0.105 * sin(tilt), neck + 0.105 * cos(tilt)),
            (0.272, 0.272, 0.024),
            p.mat["cap"],
            (tilt, 0, yaw + turn),
        )
        p.rod(
            at(0.118, head, neck + 0.108),
            at(0.127, head - 0.04, neck - 0.02),
            0.011,
            "ochre",
            0.018,
        )
    elif look == "modern":
        if i % 2:
            p.rod(
                at(0, head - 0.093, neck + 0.038),
                at(0.035 * sin(turn), head - 0.136, neck - 0.108),
                0.054,
                "cap",
                0.031,
            )
    elif look == "asian_ancient":
        p.rod(
            at(0, head - 0.05, neck + 0.063),
            at(0, head - 0.035, neck + 0.159),
            0.053,
            "cap",
            0.037,
        )
        p.rod(
            at(-0.072, head - 0.04, neck + 0.102),
            at(0.083, head - 0.04, neck + 0.116),
            0.012,
            "ochre",
        )
    elif look == "european":
        # A folded hood, the point hanging down between the shoulder blades.
        lining = "ochre" if i % 2 else "chalk"
        cloth(
            [
                (0.505 + bent, lean - 0.04, 0.164, 0.115),
                (0.59 + bent, lean - 0.014, 0.196, 0.124),
                (0.65 + bent, lean, 0.105, 0.087),
            ],
            lining,
        )
        p.rod(
            at(0, lean - 0.11, 0.586 + bent), at(0, -0.102, 0.405), 0.092, robe, 0.017
        )
        cloth(
            [
                (neck + 0.014, head, 0.106, 0.108),
                (neck + 0.092, head, 0.115, 0.11),
                (neck + 0.136, head - 0.02, 0.046, 0.056),
            ],
            robe,
        )
    else:
        # A mantle fastened over one shoulder. Laurel in the southern court.
        fold = (
            ("madder", "indigo", "silk")[i % 3]
            if look == "mediterranean_ancient"
            else "canvas"
        )
        p.rod(
            at(-0.114, lean, 0.576 + bent * 0.4),
            at(0.112, lean * 0.53 - 0.086, 0.456),
            0.065,
            fold,
            0.036,
        )
        if look == "mediterranean_ancient":
            cloth(
                [
                    (neck + 0.022, head - 0.018, 0.106, 0.112),
                    (neck + 0.053, head - 0.012, 0.109, 0.114),
                ],
                "jade",
            )
    lift = 0.524 + 0.061 * read - 0.084 * straighten
    reach = 0.314 - 0.047 * read
    # Elbow and sleeve follow the roll in each hand. The far edge is higher.
    if book:
        # Twin leaves on a leather spine. The right leaf crosses the
        # gutter at the end of the reading gesture, below the eyes.
        p.mesh.box(
            at(0, reach, lift), (0.337, 0.209, 0.037), p.mat["pine"], (0.47, 0, yaw)
        )
        for sign in (-1, 1):
            p.mesh.box(
                at(sign * 0.079, reach, lift + 0.026),
                (0.15, 0.193, 0.017),
                p.mat["chalk"],
                (0.47, -sign * 0.09, yaw),
            )
        turn_angle = pi * ease(0.68, 0.85, t)
        p.mesh.box(
            at(0.074 * cos(turn_angle), reach, lift + 0.041 + 0.074 * sin(turn_angle)),
            (0.148, 0.182, 0.006),
            p.mat["canvas"],
            (0.47, -turn_angle, yaw),
        )
    else:
        p.mesh.box(
            at(0, reach, lift), (0.3, 0.152, 0.014), p.mat["canvas"], (0.47, 0, yaw)
        )
    for sign in (-1, 1):
        p.rod(at(sign * 0.078, 0.21, 0.067), at(sign * 0.078, 0.32, 0.06), 0.04, "cap")
        if look == "asian":
            p.rod(
                at(sign * 0.07, head - 0.08, neck + 0.06),
                at(sign * 0.065 + turn * 0.05, lean - 0.119, neck - 0.143),
                0.015,
                "cap",
            )
        elbow = at(sign * 0.175, 0.084 + lean * 0.55, 0.436 - 0.022 * straighten)
        wrist = at(sign * 0.142, reach - 0.044, lift - 0.024)
        hand = at(sign * 0.138, reach, lift)
        if book and sign == 1:
            # Pinch the right corner, guide it past vertical, then let go.
            pinch = ease(0.62, 0.68, t) - ease(0.78, 0.89, t)
            follow = min(turn_angle, 1.9)
            dx = pinch * (0.115 * cos(follow) - 0.138)
            dz = pinch * (0.031 + 0.115 * sin(follow))
            elbow = at(
                0.175 + dx * 0.37,
                0.084 + lean * 0.55,
                0.436 + dz * 0.43 - 0.022 * straighten,
            )
            wrist = at(0.142 + dx * 0.82, reach - 0.044, lift - 0.024 + dz)
            hand = at(0.138 + dx, reach - 0.016 * pinch, lift + dz)
        p.rod(at(sign * 0.116, lean, 0.569), elbow, 0.067, robe, 0.078)
        p.rod(elbow, wrist, 0.084, robe, 0.05)
        p.rod(wrist, hand, 0.04, "skin", 0.03)
        if not book:
            p.rod(
                at(sign * 0.15, reach - 0.078, lift - 0.039),
                at(sign * 0.15, reach + 0.078, lift + 0.039),
                0.016,
                "chalk",
            )


def bake(out, look):
    out.mkdir(parents=True, exist_ok=True)
    w, h = WIDTH * COLS, HEIGHT * ROWS
    scene = kit.reset_scene((int(w * DENSITY), int(h * DENSITY)))
    scene.camera.location = -kit.CAM_FWD * 60.0
    scene.camera.data.ortho_scale = max(w, h) / kit.PX_PER_UNIT
    scene.eevee.taa_render_samples = 24
    scene.render.image_settings.compression = 80
    for i in range(len(SEATS)):
        p = Lot(87, half=None)
        p.mat.update(
            skin=kit.paint("skin", (0.7, 0.369, 0.206)),
            silk=kit.paint("robe", (0.238, 0.49, 0.465)),
            cap=kit.paint("cap", (0.023, 0.019, 0.022)),
        )
        p.mat.update(
            indigo=kit.paint("indigo", (0.045, 0.095, 0.212)),
            madder=kit.paint("madder", (0.504, 0.058, 0.034)),
        )
        for f in range(POSES):
            pose(p, i, f, look)
        p.finish()
    kit.render_to(
        str(out / ("readers.png" if look == "asian" else f"readers_{look}.png"))
    )
    positions = [
        [round(BENCHES[row][0] + seat * 0.598, 4), BENCHES[row][1]]
        for row, seat in SEATS
    ]
    (out / "seats.json").write_text(json.dumps(positions) + "\n")


if __name__ == "__main__":
    dest, *names = sys.argv[sys.argv.index("--") + 1 :]
    for look in names or COSTUMES:
        bake(Path(dest).resolve(), look)
