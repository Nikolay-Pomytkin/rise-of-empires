"""Bake shell bursts and stone impacts in the isometric ground plane.

Coordinates are fractions of a frame, with +y upward from the strike. Fixed
seed particle paths and advected noise allow sampling at any time, in any order.
"""

from functools import lru_cache
from math import cos, exp, pi, sin
from random import Random

import numpy as np
from PIL import Image, ImageDraw


def _step(lo, hi, x):
    v = np.clip((x - lo) / (hi - lo), 0, 1)
    return v * v * (3 - 2 * v)


def _mix(a, b, t):
    return np.asarray(a, np.float32) + t[..., None] * (
        np.asarray(b, np.float32) - np.asarray(a, np.float32)
    )


@lru_cache(maxsize=1)
def _lattice():
    return np.random.default_rng(1768).uniform(-1, 1, (128, 128)).astype(np.float32)


def _noise(x, y):
    grid = _lattice()
    i, j = np.floor(x).astype(np.int32), np.floor(y).astype(np.int32)
    u, v = x - i, y - j
    u, v = u * u * (3 - 2 * u), v * v * (3 - 2 * v)
    a, b = i & 127, (i + 1) & 127
    c, d = j & 127, (j + 1) & 127
    return (1 - v) * (grid[c, a] * (1 - u) + grid[c, b] * u) + v * (
        grid[d, a] * (1 - u) + grid[d, b] * u
    )


def _puff(x, y, rx, ry):
    return np.maximum(0, 1 - (x / rx) ** 2 - (y / ry) ** 2) ** 2


def _over(dst, color, opacity):
    a = np.clip(opacity, 0, 1)[..., None]
    dst *= 1 - a
    dst[..., :3] += a * color
    dst[..., 3:] += a


def _fragments(size, t, fire):
    """Short ballistic splinters and incandescent streaks, drawn at 3x."""
    scale = size * 3
    im = Image.new("RGBA", (scale, scale))
    draw = ImageDraw.Draw(im)
    rand = Random(863 if fire else 493).uniform
    for i in range(50 if fire else 43):
        spark = fire and i < 35
        angle = rand(0, 2 * pi)
        speed = rand(0.34, 1.26) * (1.8 if spark else 1)
        vx, vy = cos(angle) * speed, sin(angle) * speed * 0.46
        lift, gravity = rand(0.71, 1.79), rand(2.05, 2.60)
        start = rand(-0.05, 0.06)
        age = t - start
        radius = rand(0.006, 0.018) * (1.26 if i < 18 and not fire else 0.72)
        spin = rand(-12, 12)
        tone = rand(0.68, 1.25)
        end = rand(0.18, 0.47) if spark else lift / gravity
        if age < 0 or age > end:
            continue
        # Sparks rapidly lose speed in air. Debris follows a parabola until
        # its first ground contact on the foreshortened plane.
        s = (1 - exp(-4.8 * age)) / 4.8 if spark else age
        x = vx * s
        y = vy * s + (
            lift * 1.7 * s - 0.48 * age**2 if spark else age * (lift - gravity * age)
        )
        px, py = scale * (0.5 + x), scale * (0.70 - y)
        opacity = int(
            255
            * _step(end, 0.60 * end, age)
            * (_step(0, 0.18, np.hypot(x, y)) if fire else 1)
        )
        if spark:
            # Fade the tail along the actual flight tangent. Points cool
            # from cream to copper as the initial pressure wave passes.
            streak = min(age, 0.055 * tone) * scale
            tx = vx * exp(-4.8 * age) * streak
            ty = ((vy + 1.7 * lift) * exp(-4.8 * age) - 0.96 * age) * streak
            for frac, green, width in [
                (1, 103, 0.5),
                (0.73, 180, 0.74),
                (0.32, 239, 0.89),
            ]:
                tail = px - tx * frac, py + ty * frac
                tint = (255, int(green - age * 145), 84, int(opacity * (1.3 - frac)))
                draw.line([tail, (px, py)], tint, max(1, int(scale * radius * width)))
        else:
            a = angle + age * spin
            dx, dy = scale * radius * cos(a), scale * radius * sin(a)
            points = [
                (px + dx * u - dy * v, py + dy * u + dx * v)
                for u, v in [(-1, 0.28), (-0.43, -0.66), (1.14, -0.25), (0.51, 0.54)]
            ]
            dark, light = (
                ((75, 47, 26), (165, 122, 73))
                if fire
                else ((84, 65, 48), (226, 206, 164))
            )
            draw.polygon(points, tuple(int(v * tone) for v in dark) + (opacity,))
            draw.polygon(
                points[:3], tuple(min(255, int(v * tone)) for v in light) + (opacity,)
            )
    return (
        np.asarray(im.resize((size, size), Image.Resampling.LANCZOS), np.float32) / 255
    )


def _impact(t, size, fire):
    y, x = (np.indices((size, size), dtype=np.float32) + 0.5) / size
    x, y = x - 0.5, 0.7 - y
    image = np.zeros((size, size, 4), np.float32)
    spread = 1 - exp(-7 * (t + 0.034))
    # Billows carry their turbulence with them as the plume rises and rolls.
    wind = t * (0.105 if fire else 0.063)
    rise = t * (0.31 if fire else 0.115)
    u, v = (x - wind) / (0.65 + 0.55 * spread), (y - rise) / (0.65 + 0.55 * spread)
    roll = _noise(u * 12 + 5, v * 12 + 54 + t * 3.5)
    curl = _noise(u * 13 + 17 - t * 3.1, v * 13 + 32)
    fleck = _noise(u * 37 + curl * 0.69, v * 37 + roll * 0.69 - t * 2.2)
    wrinkle = _noise(u * 27 + roll, v * 29 + curl * 0.36 + 9)
    grit = _noise(u * 90, v * 90)
    grain = roll * 0.35 + curl * 0.22 + fleck * 0.29 + grit * 0.14
    # Ground shock. A broken dust lip lifts off an elliptical pressure shadow.
    r = np.hypot(x, y * 2.1)
    edge = r - (0.410 if fire else 0.374) * spread + 0.051 * grain
    shadow = _puff(x, y, 0.16 + 0.22 * spread, 0.079 + 0.1 * spread)
    _over(image, np.array([39, 27, 19]) / 255, shadow * (1 - t) * 0.60)
    rim = np.maximum(0, 1 - (edge / (0.014 + 0.034 * spread)) ** 2)
    _over(
        image,
        np.array([255, 220, 164]) / 255,
        rim * (0.52 + grain) * _step(0.37, 0.0, t),
    )
    # Ejecta roll along the ground. Keep this layer low under the plume.
    dust = np.zeros_like(x)
    rand = Random(33 if fire else 2691).uniform
    for i in range(22):
        a = i * 2 * pi / 22 + rand(-0.10, 0.10)
        d = spread * rand(0.17, 0.38)
        radius = rand(0.065, 0.15) * (0.25 + spread)
        dust += rand(0.42, 1.0) * _puff(
            x - d * cos(a) + 0.034 * grain,
            y - d * 0.46 * sin(a) - 0.03 * spread + 0.032 * grain,
            radius,
            radius * rand(0.34, 0.74),
        )
    dust_tone = _mix([98, 73, 52], [238, 206, 158], _step(-0.60, 0.66, grain + 1.2 * y))
    _over(image, dust_tone / 255, (1 - np.exp(-dust)) * _step(0.84, 0.06, t))

    # Overlapping smoke lobes. Local density gradients approximate sunlight
    # catching the top left of each ridge in the swirling column.
    dx = x - wind + spread * (0.047 * curl + 0.014 * fleck)
    dy = y - rise + spread * (0.049 * roll + 0.014 * wrinkle)
    body = np.zeros_like(x)
    rand = Random(176 if fire else 711).uniform
    for _ in range(18):
        a = rand(0, pi) + t * rand(-0.4, 0.4)
        d = spread * rand(0.055, 0.24)
        radius = rand(0.09, 0.164) * (0.36 + spread * 0.60 + t * 0.28)
        body += rand(0.55, 1.0) * _puff(
            dx - d * cos(a),
            dy - d * sin(a) * (1.12 if fire else 0.80),
            radius,
            radius * rand(0.82, 1.38),
        )
    # Material is blown in low lateral fans by a stone and jets upward
    # when ignited. Behind each leading front a narrow trail breaks up.
    px = x + grain * 0.018
    py = (y + wrinkle * 0.015 - 0.06 * t) * (0.87 if fire else 1.22)
    for _ in range(8):
        a = rand(0.22, pi - 0.22)
        d = rand(0.24, 0.41) * (1 - exp(-10 * (t + 0.023)))
        axis = px * cos(a) + py * sin(a)
        cross = -px * sin(a) + py * cos(a)
        jet = _puff(
            axis - d * 0.61, cross, d * 0.47, (0.014 + 0.07 * t) * rand(0.8, 1.7)
        )
        body += jet * rand(0.55, 1.2) * _step(0.39, 0.08, t)
    density = body * np.maximum(0, 1.0 + grain * (0.80 + 1.3 * t))
    relief = np.log1p(density)
    delta = max(1, size // 80)
    for axis in (0, 1):
        relief = (
            np.roll(relief, delta, axis) + 2 * relief + np.roll(relief, -delta, axis)
        ) * 0.25
    gy, gx = np.gradient(relief)
    lit = _step(
        -0.28, 0.30, (gx + gy * 1.28) * (size / 160) + grain * 0.28 + (dy - dx) * 0.36
    )
    shade, sun = (
        ((53, 43, 40), (180, 162, 138)) if fire else ((110, 83, 60), (245, 225, 187))
    )
    smoke = _mix(shade, sun, lit) / 255
    _over(image, smoke, (1 - np.exp(-density * 1.28)) * _step(1, 0.23, t))

    if fire:
        # Hot core diffuses into the turbulent smoke before cooling at the edges.
        fireball = _puff(
            dx, dy - 0.055 * spread, 0.12 + 0.18 * spread, 0.11 + 0.20 * spread
        )
        # The fire splashes along the ground before the plume detaches.
        contact = _puff(
            x + 0.038 * grain, y - 0.012 + 0.022 * wrinkle, 0.14 + 0.18 * spread, 0.073
        ) * _step(0.30, 0, t)
        fireball *= _step(-0.078, -0.027, y + grain * 0.048)
        fireball += 1.13 * contact
        heat = (
            0.59 * fireball
            + np.minimum(1.4, body) * 0.38
            + grain * 0.66
            + wrinkle * 0.12
        ) * _step(0.48, 0.03, t)
        heat += 0.86 * _puff(x, y, 0.17, 0.082) * _step(0.19, 0, t)
        flame = _mix([165, 43, 15], [255, 146, 22], _step(0.15, 0.60, heat))
        flame = _mix(flame, [255, 249, 176], _step(0.51, 0.92, heat))
        flame = _mix(flame, [255, 255, 247], _step(0.93, 1.50, heat))
        _over(
            image,
            flame / 255,
            _step(0.085, 0.46, heat) * _step(0.05, 0.3, body + fireball),
        )
        _over(
            image,
            np.array([255, 171, 60]) / 255,
            _puff(x, y - 0.05, 0.42, 0.32) * _step(0.27, 0, t) * 0.29,
        )
    shards = _fragments(size, t, fire)
    if fire:
        # The hot gas outshines sparks and earth near the point of ignition.
        shards[..., 3] *= 1 - _step(0.52, 0.88, heat)
    _over(image, shards[..., :3], shards[..., 3])
    alpha = image[..., 3]
    image[..., :3] /= np.maximum(1e-6, alpha[..., None])
    alpha *= _step(0.48, 0.41, np.maximum(np.abs(x), np.abs(y - 0.2)))
    alpha *= _step(1, 0.77, t)
    result = np.rint(np.clip(image, 0, 1) * 255).astype(np.uint8)
    result[:3] = result[-3:] = result[:, :3] = result[:, -3:] = 0
    result[result[..., 3] == 0] = 0
    return Image.fromarray(result)


def blast(t: float, size: int) -> Image.Image:
    """A fiery artillery hit over one normalized lifetime."""
    return _impact(t, size, True)


def stone(t: float, size: int) -> Image.Image:
    """A trebuchet impact with dry earth and chalk, without ignition."""
    return _impact(t, size, False)
