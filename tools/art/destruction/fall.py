"""Collapse dust and airborne fragments, sampled in normalized time.

The lot is a diamond with half-diagonals 0.32 and 0.16 in cell units.
Coordinates below are relative to its ground centre, with positive y up.
"""

from functools import lru_cache
from math import cos, exp, pi, sin, sqrt
from random import Random

import numpy as np
from PIL import Image, ImageDraw


def _smooth(lo, hi, a):
    u = np.clip((a - lo) / (hi - lo), 0, 1)
    return u * u * (3 - 2 * u)


@lru_cache(maxsize=1)
def _lattice():
    return np.random.default_rng(1203).uniform(-1, 1, (128, 128)).astype(np.float32)


def _noise(x, y):
    grid = _lattice()
    i, j = np.floor(x).astype(np.int32), np.floor(y).astype(np.int32)
    u, v = x - i, y - j
    u, v = u * u * (3 - 2 * u), v * v * (3 - 2 * v)
    a, b, c, d = i & 127, (i + 1) & 127, j & 127, (j + 1) & 127
    return (1 - v) * (grid[c, a] * (1 - u) + grid[c, b] * u) + v * (
        grid[d, a] * (1 - u) + grid[d, b] * u
    )


def _over(dst, color, opacity):
    alpha = np.clip(opacity, 0, 1)[..., None]
    dst *= 1 - alpha
    dst[..., :3] += color * alpha
    dst[..., 3:] += alpha


def _puff(x, y, cx, cy, r, h):
    return np.maximum(0, 1 - ((x - cx) / r) ** 2 - ((y - cy) / h) ** 2) ** 2


def _dust(dst, density, grain, occlusion, fade):
    # A filtered density slope catches light on the upper left edges of
    # overlapping dust lobes. A darker underside grounds the heavier dust.
    size = len(dst)
    density *= np.maximum(0, 1 + 0.78 * grain)
    relief = np.log1p(density)
    # Low pass before differentiation to avoid crosshatch highlights.
    for delta in (1, max(1, size // 92)):
        for axis in (0, 1):
            relief = (
                np.roll(relief, delta, axis)
                + 2 * relief
                + np.roll(relief, -delta, axis)
            ) / 4
    gy, gx = np.gradient(relief)
    light = _smooth(
        -0.27, 0.28, (gx + 1.4 * gy) * (size / 256) + grain * 0.24 - occlusion
    )
    color = np.asarray([68, 50, 36]) + light[..., None] * [169, 164, 146]
    _over(dst, color / 255, (1 - np.exp(-1.4 * density)) * fade)


def _shards(size, t):
    """Gravity acts on elevation independently of the isometric ground plane."""
    scale = size * 3
    im = Image.new("RGBA", (scale, scale))
    draw = ImageDraw.Draw(im)
    rand = Random(5541).uniform
    for i in range(90):
        ember = i < 12
        timber = 12 <= i < 19
        side = 1 if i % 2 else -1
        x = side * rand(0.007, 0.26)
        y = rand(-1, 0.46) * (0.16 - abs(x) * 0.5)
        height = rand(0.081, 0.25)
        launch = rand(0.055, 0.33)
        vx = rand(-0.81, 0.64) * side
        vy, lift = rand(-0.72, 0.21), rand(0.30, 1.57)
        angle, spin = rand(0, 2 * pi), rand(-16, 16)
        radius = rand(0.003, 0.014)
        value = rand(0.68, 1.15)
        age = t - launch
        gravity = 5.8
        end = (lift + sqrt(lift * lift + 4 * gravity * height)) / (2 * gravity)
        if not 0 < age < end:
            continue
        # Fragments fall mostly inward, with the odd chip kicked clear.
        px = (0.5 + x + vx * age) * scale
        py = (0.65 - y - vy * age - height - age * (lift - gravity * age)) * scale
        alpha = int(
            (245 if ember or timber else 207)
            * _smooth(0, 0.027, age)
            * _smooth(end, end * 0.68, age)
        )
        if ember:
            tail = (
                px - vx * 0.020 * scale,
                py + (vy + lift - 2 * gravity * age) * 0.020 * scale,
            )
            draw.line([tail, (px, py)], (255, 193, 92, alpha), max(1, scale // 280))
            continue
        length = radius * (3.7 if timber else 1) * scale
        width = radius * (0.33 if timber else 0.70) * scale
        theta = angle + spin * age
        ux, uy = cos(theta), sin(theta)
        points = [
            (
                px + ux * length * u - uy * width * v,
                py + uy * length * u + ux * width * v,
            )
            for u, v in [(-1, 0.76), (-0.7, -1), (1, -0.58), (0.86, 0.88)]
        ]
        dark, lit = (
            ((54, 32, 20), (154, 104, 60))
            if timber
            else ((70, 52, 35), (211, 190, 156))
        )
        draw.polygon(points, tuple(int(v * value) for v in dark) + (alpha,))
        draw.polygon(points[:3], tuple(int(v * value) for v in lit) + (alpha,))
    return (
        np.asarray(im.resize((size, size), Image.Resampling.LANCZOS), np.float32) / 255
    )


def collapse(t: float, size: int) -> Image.Image:
    """Render the overlay only. The building and rubble are separate sprites."""
    y, x = (np.indices((size, size), dtype=np.float32) + 0.5) / size
    x, y = x - 0.50, 0.65 - y
    image = np.zeros((size, size, 4), np.float32)
    # Carry broad folds and finer whorls on the rising air.
    u, v = x - t * 0.065, y - t * 0.32
    roll = _noise(u * 11 + 23 + 3.6 * t, v * 12)
    curl = _noise(u * 14 + 7, v * 14 + 37 - 3.2 * t)
    eddy = _noise(36 * u + roll, 36 * v + 0.65 * curl)
    wisps = _noise(63 * u - 0.4 * curl, 60 * v + 0.6 * roll)
    grain = (
        roll * 0.35
        + curl * 0.24
        + eddy * 0.32
        + wisps * 0.18
        + _noise(121 * u, 117 * v) * 0.12
    )
    dx = x + curl * 0.034 + eddy * 0.009
    dy = y + roll * 0.035 + wisps * 0.008
    # Deep contact shadows stay under the walls as the structure crumples.
    lot = np.abs(x) + 2 * np.abs(y)
    _over(
        image,
        np.array([45, 31, 18]) / 255,
        _smooth(0.43, 0.20, lot) * _smooth(0, 0.14, t) * _smooth(0.76, 0.28, t) * 0.5,
    )

    # First the rear wall, then the roof and finally a smaller aftershock.
    # Puffs sweep towards the centre before the pressure vents upwards.
    rand = Random(364).uniform
    plume = np.zeros_like(x)
    for i in range(32):
        side = 1 if i % 2 else -1
        offset = rand(0, 0.26) * side
        if i < 13:
            start = rand(0.026, 0.131)
        elif i < 25:
            start = rand(0.076, 0.194)
        else:
            start = rand(0.230, 0.34)
        y0 = (0.16 - abs(offset) * 0.5) * (0.58 if i < 13 else rand(-0.54, 0.4))
        height = rand(0.066, 0.226)
        radius = rand(0.096, 0.185)
        life = rand(0.60, 0.80)
        age = t - start
        if not 0 < age < life:
            continue
        expand = 1 - exp(-8.3 * age)
        cx = offset * (1 - 0.32 * expand) + age * 0.096
        cy = y0 + height * expand + 0.20 * age
        r = radius * (0.25 + expand * 0.80 + 0.42 * age)
        plume += (
            _puff(dx, dy, cx, cy, r, r * 1.14)
            * _smooth(0, 0.06, age)
            * _smooth(life, 0.18, age)
        )
    # The last part of the roof raises thin streamer-like puffs behind it.
    for _ in range(11):
        start = rand(0.145, 0.30)
        x0 = rand(-0.23, 0.24)
        height = rand(0.18, 0.42)
        radius = rand(0.038, 0.069)
        age = t - start
        if age <= 0:
            continue
        spread = 1 - exp(-6.8 * age)
        plume += (
            _puff(
                dx,
                dy,
                x0 + age * 0.085,
                height * spread + age * 0.104,
                radius * (0.71 + 1.2 * age),
                0.072 + 0.081 * spread,
            )
            * _smooth(0, 0.13, age)
            * _smooth(0.70, 0.25, age)
        )
    _dust(image, plume, grain, -0.24 * dy + 0.12 * dx + 0.031, _smooth(1, 0.34, t))

    fragments = _shards(size, t)
    _over(image, fragments[..., :3], fragments[..., 3])

    # Compressing floors throw a low, rolling curtain along the two front
    # facades, where it obscures the bases of the falling walls and rafters.
    rand = Random(881).uniform
    foot = np.zeros_like(x)
    for i in range(42):
        offset = (i % 14 - 6.5) / 6.5 * 0.303
        start = [-0.032, 0.05, 0.248][i // 14] + rand(0, 0.095)
        height = rand(0.038, 0.137)
        radius = rand(0.103, 0.174)
        life = rand(0.34, 0.54)
        age = t - start
        if not 0 < age < life:
            continue
        expand = 1 - exp(-13 * age)
        cx = offset * (1 + (0.040 if i < 28 else 0.20) * expand)
        cy = (
            abs(offset) * 0.50
            - 0.16
            + height * expand
            + age * 0.072
            - (0.050 if i >= 28 else 0)
        )
        r = radius * (0.22 + 0.86 * expand + age * 0.31)
        foot += (
            _puff(dx, dy, cx, cy, r, r * 0.87)
            * _smooth(0, 0.072, age)
            * _smooth(life, 0.10, age)
        )
    _dust(
        image,
        foot,
        grain + wisps * 0.14,
        0.10 * dx - 0.29 * dy + 0.023,
        _smooth(0.78, 0.40, t),
    )

    # Convert premultiplied intermediates to a straight-alpha atlas cell.
    alpha = image[..., 3]
    image[..., :3] /= np.maximum(1e-6, alpha[..., None])
    alpha *= _smooth(0.48, 0.42, np.maximum(abs(x), abs(y - 0.15)))
    alpha *= _smooth(0.55, 0.44, y)
    result = np.rint(np.clip(image, 0, 1) * 255).astype(np.uint8)
    result[:3] = result[-3:] = result[:, :3] = result[:, -3:] = 0
    result[result[..., 3] == 0] = 0
    return Image.fromarray(result)
