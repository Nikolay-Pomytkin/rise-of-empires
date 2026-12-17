"""Directional muzzle fire, powder smoke, glancing strikes and missiles."""

from math import cos, exp, sin
from random import Random

import numpy as np
from PIL import Image, ImageDraw

from siege import _mix, _noise, _over, _step


def _plane(size, pivot=(0.5, 0.7)):
    y, x = (np.indices((size, size), dtype=np.float32) + 0.5) / size
    return np.zeros((size, size, 4), np.float32), x - pivot[0], pivot[1] - y


def _finish(im):
    im[..., :3] /= np.maximum(1e-6, im[..., 3:])
    return Image.fromarray(np.clip(im * 255 + 0.5, 0, 255).astype(np.uint8))


def flash(t, size):
    # Bore is on the left. A few thin jets escape alongside the main cone.
    im, x, y = _plane(size, (0.25, 0.5))
    s = (0.66 + 0.35 * sin(7 * t)) * (1 - 0.38 * t)
    u, v = x / s, y / s
    d = np.hypot(u - 0.11, v)
    _over(im, [1, 0.53, 0.09], 0.72 * np.exp(-13 * d**2))
    flame = np.zeros_like(x)
    for a, length, r in [
        (0, 0.62, 0.10),
        (0.69, 0.37, 0.038),
        (-0.82, 0.34, 0.045),
        (-0.27, 0.5, 0.045),
        (0.21, 0.47, 0.041),
    ]:
        along = (u * cos(a) + v * sin(a)) / length
        across = (v * cos(a) - u * sin(a)) / r
        core = 1 - ((along - 0.48) / 0.54) ** 2 - (across * (0.65 + along)) ** 2
        flame = np.maximum(flame, core)
    flame *= 1 + 0.59 * _noise(u * 17 - t * 5, v * 21)
    _over(im, _mix([1, 0.42, 0.04], [1, 1, 0.91], _step(0.04, 0.67, flame)), flame * 5)
    im *= _step(0.91, 0.16, t)
    return _finish(im)


def _cloud(im, x, y, t, dust):
    # Advect the detail with the rising gas, stretching the upper wisps.
    spread = 0.065 + 0.20 * (1 - exp(-4 * t))
    u = (x - t * 0.09) / spread
    v = (y - t * (0.11 if dust else 0.39)) / spread
    n = _noise(3 * u + 17, 3 * v + 4 + t * 1.7)
    n += _noise(8 * u + n - t, 8 * v - n) * 0.48
    density = 1 - u**2 - v**2 + n * 0.83
    shade = _step(-1, 0.8, v - 0.46 * u + n)
    color = (
        _mix([0.34, 0.2, 0.12], [1, 0.86, 0.63], shade)
        if dust
        else _mix([0.37, 0.36, 0.36], [0.92, 0.92, 0.91], shade)
    )
    _over(im, color, _step(-0.65, 0.9, density) * _step(0.98, 0.01, t) * 0.83)


def smoke(t, size):
    im, x, y = _plane(size)
    _cloud(im, x, y, t, False)
    return _finish(im)


def _strike(t, size, sparks):
    im, x, y = _plane(size)
    _cloud(im, x, y, t, True)
    if sparks:
        _over(
            im, [1, 0.72, 0.29], 2 * np.exp(-92 * (x * x + y * y)) * _step(0.28, 0, t)
        )
    rand = Random(131 if sparks else 80).uniform
    for i in range(11 if sparks else 7):
        a, speed = rand(-1.52, 1.52), rand(0.32, 0.66)
        age = t + 0.052
        reach = speed * (1 - exp(-3.1 * age)) if sparks else speed * age * 1.4
        dx = x - sin(a) * reach
        dy = y - cos(a) * reach + age * (age - 0.43) * 0.81
        angle = a + (0 if sparks else t * rand(-11, 11))
        p = dx * sin(angle) + dy * cos(angle)
        q = dx * cos(angle) - dy * sin(angle)
        shade = (
            [1, 0.98 - 0.78 * t, 0.56]
            if sparks
            else ([1, 0.88, 0.61] if i % 2 else [0.25, 0.14, 0.08])
        )
        length = (0.109 - 0.098 * t) if sparks else 0.048
        alpha = _step(0.66 if sparks else 0.88, 0.26, t)
        _over(
            im, shade, _step(1.15, 0.35, (p / length) ** 2 + (q / 0.019) ** 2) * alpha
        )
    return _finish(im)


def spark(t, size):
    return _strike(t, size, True)


def chip(t, size):
    return _strike(t, size, False)


def projectiles(size):
    shaft = Image.new("RGBA", (80, 80))
    draw = ImageDraw.Draw(shaft)
    draw.rectangle((9, 36, 64, 44), "#462a19")
    draw.rectangle((9, 36, 64, 38), "#cd9854")
    draw.polygon([(56, 29), (76, 40), (56, 51), (60, 40)], "#242328")
    draw.polygon([(56, 29), (76, 40), (60, 40)], "#d9dddc")
    for d in (-10, 10):
        draw.polygon([(6, 40 + d), (18, 40 + d), (27, 40), (14, 40)], "#e2ca99")
    yield shaft
    im, x, y = _plane(size, (0.5, 0.5))
    _over(im, [1, 0.48, 0.08], np.exp(-3 * (x - 0.21) ** 2 - 50 * y * y))
    _over(im, [1, 0.95, 0.73], _step(-0.48, 0.17, x) * _step(0.12, 0.05, abs(y)))
    yield _finish(im)
    for stone in (True, False):
        im, x, y = _plane(size, (0.5, 0.5))
        u, v = x / 0.43, y / 0.43
        roughness = _noise(x * 12, y * 12) if stone else 0
        r2 = u**2 + v**2 + 0.16 * roughness
        z = np.sqrt(np.maximum(0, 1 - r2))
        light = _step(0, 1, -0.42 * u + 0.68 * v + 0.49 * z + roughness * 0.42)
        tone = (
            _mix([0.16, 0.12, 0.10], [0.74, 0.69, 0.61], light)
            if stone
            else (_mix([0.055, 0.05, 0.045], [0.67, 0.66, 0.63], light**4))
        )
        _over(im, tone, _step(1.04, 0.96, r2))
        yield _finish(im)
