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


def _lumps(x, y, t, seed, grow):
    """Noise in three sizes that swells and turns with the smoke it is in."""
    u, v = x / grow, y / grow
    n = _noise(2.6 * u + seed, 2.6 * v + seed * 1.7 - t * 1.3)
    m = _noise(6.1 * u + n + seed, 6.1 * v - n + t * 1.9)
    return n + 0.5 * m + 0.25 * _noise(13 * u - m, 13 * v + n + seed)


def flak(t, size):
    """A shell bursting among aircraft: a flash, and a ball of dark smoke
    thrown out in lumps, with splinters trailing smoke of their own. It hangs
    there, loosens and thins."""
    im, x, y = _plane(size, (0.5, 0.5))
    out = 1 - exp(-11 * t)
    rand = Random(52).uniform
    # How deep inside the smoke a point is, below nought outside it: the
    # heart of it and the lumps round that, each a ball.
    deep = np.full_like(x, -1.0)
    for i in range(10):
        a = i * 2.399 + rand(-0.3, 0.3)
        reach = 0.0 if i == 0 else rand(0.1, 0.18) * out + 0.03 * t
        r = (0.17 if i == 0 else rand(0.08, 0.13)) * (0.35 + 0.65 * out) + 0.05 * t
        dx, dy = x - reach * cos(a) - 0.03 * t, y - reach * sin(a) * 0.86 - 0.035 * t
        deep = np.maximum(deep, 1 - (dx * dx + dy * dy) / (r * r))
    n = _lumps(x, y, t, 7.3, 0.36 + 0.2 * t)
    thick = _step(-0.12, 0.5, deep + 0.4 * n * (0.6 + 0.7 * t))
    # Spikes where splinters tore through.
    for i in range(8):
        a = i * 0.7854 + rand(-0.22, 0.22)
        along, across = x * cos(a) + y * sin(a), y * cos(a) - x * sin(a)
        length = rand(0.25, 0.41) * out + 1e-3
        width = 0.036 * np.clip(1 - along / length, 0, 1) + 1e-3
        spike = np.clip(1.3 - np.abs(across) / width, 0, 1) * (along > 0) * (along < length)
        thick = np.maximum(thick, spike * 0.8 * _step(0.5, 0.06, t))
    # Lit from the upper left, sooty underneath and brown where the fire was.
    light = _step(-0.9, 1.15, (0.62 * y - 0.5 * x) / 0.2 + 0.8 * n)
    tone = _mix([0.035, 0.032, 0.033], [0.36, 0.325, 0.295], light)
    _over(im, tone, thick * _step(1.0, 0.4, t) * (0.96 - 0.3 * t))
    d2 = x * x + y * y
    _over(im, [0.98, 0.42, 0.08], np.exp(-60 * d2) * _step(0.24, 0.02, t) * (0.8 + 0.5 * n))
    _over(im, [1, 0.93, 0.68], np.exp(-150 * d2 * (1 + 6 * t)) * _step(0.17, 0.0, t) * 1.5)
    return _finish(im)


def burning(t, size):
    """What a burning aircraft leaves behind it: a lick of flame for a moment,
    and black smoke that swells, rises and thins. Many are drawn over each
    other, turned every way, so no one of them is thick."""
    im, x, y = _plane(size, (0.5, 0.5))
    rise = 0.13 * t
    r = 0.105 + 0.24 * (1 - exp(-3.2 * t))
    u, v = (x - 0.035 * t) / r, (y - rise) / r
    n = _lumps(x, y - rise, t, 2.9, 0.4 + 0.25 * t)
    body = _step(-0.15, 0.7, 1 - u * u - v * v + 0.6 * n)
    light = _step(-0.9, 1.15, 0.7 * v - 0.55 * u + 0.8 * n)
    tone = _mix([0.03, 0.028, 0.03], [0.28, 0.265, 0.26], light)
    _over(im, tone, body * _step(1.0, 0.2, t) * _step(0.0, 0.1, t) * 0.6)
    # Tongues of flame, red at their edges and nearly white at the heart.
    heat = 1.05 - (u * u + 0.7 * v * v) * (1.25 + 7.1 * t) + 0.95 * _lumps(x, y - 0.9 * t, 3 * t, 5.1, 0.25)
    fire = _step(0.2, 0.05, t)
    colour = _mix([0.72, 0.1, 0.01], [1, 0.45, 0.06], _step(0.0, 0.55, heat))
    colour = colour + (np.array([1, 0.9, 0.55], np.float32) - colour) * _step(0.6, 1.5, heat)[..., None]
    _over(im, colour, _step(0.0, 0.6, heat) * fire * 0.95)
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
    yield _bomb(size)


def _bomb(size):
    """One let fall from an aircraft, its nose to the right."""
    im, x, y = _plane(size, (0.5, 0.5))
    s = np.clip((x + 0.44) / 0.86, 0, 1)
    # A fat round nose and a long taper to the fins.
    half = 0.145 * np.where(
        s > 0.62,
        np.sqrt(np.maximum(0, 1 - ((s - 0.62) / 0.38) ** 2)),
        0.3 + 0.7 * _step(0.1, 0.62, s),
    )
    inside = _step(1.06, 0.9, np.abs(y) / np.maximum(half, 1e-3)) * (x > -0.44) * (x < 0.42)
    round_ = np.clip(y / np.maximum(half, 1e-3), -1, 1)
    light = _step(-0.9, 1.05, round_ + 0.12 * _noise(x * 21, y * 21))
    # Four fins, seen as two standing out and one edge on.
    fin = 0.165 * np.clip((-0.15 - x) / 0.17, 0, 1)
    fins = (x > -0.46) * (x < -0.15) * np.clip((fin - np.abs(y)) * 60, 0, 1)
    _over(im, _mix([0.07, 0.08, 0.035], [0.36, 0.39, 0.2], _step(-0.1, 0.1, y)), fins)
    _over(im, [0.12, 0.13, 0.06], fins * (np.abs(y) < 0.018))
    _over(im, _mix([0.07, 0.08, 0.03], [0.5, 0.53, 0.29], light), inside)
    band = inside * (np.abs(x - 0.16) < 0.032)
    _over(im, _mix([0.4, 0.25, 0.02], [1, 0.8, 0.24], light), band)
    return _finish(im)
