"""Street approaches to the reading courts, in tiles. Both visible sides face -X or -Y."""

from math import cos, pi, sin, tau
from random import Random

import kit


def _course(p, side, a, b, reach, depth, bottom, top, stones):
    """A short run of dressed blocks, measured along one face of the lot."""
    pitch = (b - a) / len(stones)
    for i, mat in enumerate(stones):
        u = a + (i + 0.5) * pitch
        x, y = (-reach, u) if side else (u, -reach)
        p.block(x, y, bottom, pitch - 0.006, depth, top - bottom, mat, side * pi / 2)


def _reading_court(p, modern):
    """The two wings share a level floor with the writing desk at z = 0.30."""
    # Step both street sides back together. Keep the rear corner under the
    # archive at (+1.36, +1.36) on every course.
    rng = Random(313)
    stone = "chalk" if modern else "stone"
    for i in range(3):
        reach = 1.40 - i * 0.13
        centre = (1.36 - reach) / 2
        width = 1.36 + reach
        z = 0.012 + i * 0.086
        p.block(centre, centre, z, width, width, 0.058, "cobble")
        p.block(centre, centre, z + 0.058, width + 0.016, width + 0.016, 0.028, stone)

    # A continuous border frames the manuscript. The smaller Industrial
    # flagstones give way to wider slabs in the Modern era.
    n = 7 if modern else 10
    pitch = 2.50 / n
    paving = kit.variants(p.mat[stone], 0.115 if modern else 0.19)
    for row in range(n):
        for col in range(n):
            p.block(
                -1.14 + (col + 0.5) * pitch,
                -1.14 + (row + 0.5) * pitch,
                0.27,
                pitch - 0.006,
                pitch - 0.006,
                0.03,
                rng.choice(paving),
            )
    trim = {"european": "slate", "mediterranean": "aqua", "asian": "jade"}[p.culture]
    for side in (False, True):
        for edge in (-1.047, 0.225):
            x, y = (edge, -0.411) if side else (-0.411, edge)
            p.block(x, y, 0.3, 1.297, 0.026, 0.005, trim, side * pi / 2)
        for end in (-1.047, 0.225):
            x, y = (-1.047, end) if side else (0.225, end)
            p.block(x, y, 0.305, 0.074, 0.074, 0.006, "gilt", pi / 4)


def _finial(p, x, y, bottom, culture, rng):
    """Carved bowls, glazed jardinières or low granite caps beside the entry."""
    if culture == "asian":
        p.block(x, y, bottom, 0.157, 0.157, 0.093, "jade")
        p.block(x, y, bottom + 0.091, 0.216, 0.216, 0.045, "stone")
        p.post(x, y, bottom + 0.133, 0.049, 0.044, "bronze")
        return
    bowl = "stone" if culture == "european" else "ochre"
    for z, radius, height in ((0, 0.081, 0.044), (0.04, 0.062, 0.049), (0.088, 0.117, 0.077)):
        p.post(x, y, bottom + z, height, radius, bowl)
    p.post(x, y, bottom + 0.158, 0.026, 0.124, "chalk")
    for i in range(12):
        a = tau * i / 12
        s = rng.uniform(0.043, 0.114)
        tip = (x + s * cos(a), y + s * sin(a), bottom + 0.41 - s + rng.uniform(-0.05, 0.045))
        p.rod((x, y, bottom + 0.17), tip, 0.039, "grass" if i % 3 else "jade", 0.019)


def build(p, era, culture):
    if era in ("industrial", "modern"):
        _reading_court(p, era == "modern")

    # Wrap the existing terraced floor. Narrow steps below the first riser
    # preserve the tree, lamps, team trim and reading desk at their authored height.
    ancient = era == "ancient"
    cap, stone, accent = {
        "european": ("stone", "cobble", "pine" if ancient else "stone"),
        "mediterranean": ("chalk", "stone", "rose" if not ancient else "terra"),
        "asian": ("stone", "cobble", "jade"),
    }[culture]
    rng = Random(261)
    shades = kit.variants(p.mat[stone], 0.23 if ancient else 0.16)
    coping = kit.variants(p.mat[cap], 0.10)
    for side in (0, 1):
        # The runestone marks the west face of the northern hall of lore.
        wall = side and ancient and culture == "european"
        start = -1.235 if wall else -0.265
        if not wall:
            for i, top in enumerate((0.083, 0.046)):
                _course(
                    p,
                    side,
                    -1.133 - i * 0.025,
                    start + i * 0.025,
                    1.45 + i * 0.089,
                    0.098,
                    0.006,
                    top,
                    rng.choices(coping, k=3 + i),
                )
        for row in range(2):
            _course(
                p,
                side,
                start,
                1.35,
                1.402,
                0.19,
                0.008 + 0.104 * row,
                0.11 + 0.104 * row,
                rng.choices(shades, k=round((1.35 - start) / 0.301) + row),
            )
        _course(p, side, start, 1.35, 1.4, 0.222, 0.211, 0.259, rng.choices(coping, k=round((1.35 - start) / 0.4)))
        if culture != "european" or not ancient:
            for i in range(4):
                u = 0.041 + i * 0.31
                _course(p, side, u, u + 0.207, 1.501, 0.013, 0.125, 0.19, [accent])
        for u in (-0.202, 1.304):
            x, y = (-1.394, u) if side else (u, -1.394)
            p.block(x, y, 0.01, 0.19, 0.19, 0.28, stone)
            p.block(x, y, 0.288, 0.227, 0.227, 0.051, cap)
            if u < 0 and not ancient:
                _finial(p, x, y, 0.339, culture, rng)
    p.block(-1.328, -1.328, 0.01, 0.365, 0.365, 0.182, stone)
    p.block(-1.328, -1.328, 0.19, 0.392, 0.392, 0.057, cap)
    _finial(p, -1.328, -1.328, 0.247, culture, rng)
