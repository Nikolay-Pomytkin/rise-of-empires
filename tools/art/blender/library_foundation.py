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


def _plaza(p, modern):
    """Keep the cast-iron fence, book drop, tree grates and flagpoles in place."""
    paving = kit.variants(p.mat["cobble"], 0.085 if modern else 0.17)
    border = "chalk" if modern else "stone"
    trim = "zinc" if modern else "ink"
    rng = Random(313)
    for side in (0, 1):
        # The broad landing continues the existing flight to the pavement.
        _course(
            p,
            side,
            -1.48 if not side else -1.12,
            1.46,
            1.297,
            0.36,
            0.002,
            0.023,
            rng.choices(paving, k=8 if modern else 12),
        )
        _course(p, side, -1.49 if not side else -1.41, 1.47, 1.472, 0.079, 0.009, 0.037, [border] * 8)
        if not modern:
            # Rusticated footing under the ironwork. Leave the full gateway open.
            for a, b in [(-1.34, 1.31)] if side else [(-1.5, -0.856), (0.856, 1.453)]:
                _course(p, side, a, b, 1.434, 0.156, 0.024, 0.106, rng.choices(paving, k=round((b - a) / 0.26)))
                _course(p, side, a, b, 1.434, 0.172, 0.106, 0.151, [border] * round((b - a) / 0.38))
    if modern:
        # Bench-height return at the corner, staggered to leave the doors clear.
        for x, y, w, d in ((-1.347, -1.282, 0.193, 0.39), (0.938, -1.217, 0.788, 0.102)):
            p.block(x, y, 0.018, w, d, 0.105, "ink")
            p.block(x, y, 0.121, w + 0.032, d + 0.032, 0.058, border)
            p.block(x, y, 0.175, w - 0.008, d - 0.008, 0.027, "pine")
    else:
        for x in (-1.434, -0.89, 0.89, 1.434):
            p.block(x, -1.434, 0.022, 0.164, 0.164, 0.169, "stone")
            p.block(x, -1.434, 0.19, 0.185, 0.185, 0.042, border)
    # A flush drainage grille across the threshold.
    center, width = (-0.554, 0.43) if modern else (0, 0.878)
    p.block(center, -1.389, 0.022, width, 0.061, 0.008, "ink")
    _course(p, 0, center - width / 2, center + width / 2, 1.389, 0.059, 0.03, 0.037, [trim] * round(width / 0.04))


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
        _plaza(p, era == "modern")
        return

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
