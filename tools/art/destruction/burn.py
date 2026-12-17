"""Looping, windblown damage plumes. Height is measured up from the ignition point."""

from math import cos, sin, tau
from random import Random

import numpy as np
from PIL import Image


def _clip(x):
    return np.clip(x, 0, 1)


def _ease(x):
    return x * x * (3 - 2 * x)


def _mix(a, b, amount):
    return a + (np.asarray(b, np.float32) - a) * amount[..., None]


# Wrap one axis so wisps keep travelling upwards through the loop seam.
_rng = Random(841)
_LATTICE = np.array([_rng.uniform(-1, 1) for _ in range(64 * 64)], np.float32).reshape(
    64, 64
)


def _noise(x, height, period, seed):
    x = x + seed
    y = height * period
    i, j = np.floor(x), np.floor(y)
    fx, fy = _ease(x - i), _ease(y - j)
    i, j = i.astype(np.int32), j.astype(np.int32)

    def row(k):
        k = (k % period + seed) % 64
        return _LATTICE[k, i % 64] * (1 - fx) + _LATTICE[k, (i + 1) % 64] * fx

    return row(j) * (1 - fy) + row(j + 1) * fy


def _plume(x, h, t):
    # Heat rises quickly from the ignition point, then leans into the wind.
    a = h - t
    gust = np.sin(tau * (a * 2 + 0.17)) + 0.55 * np.sin(tau * (a * 4 - t))
    drift = 0.35 * h**2 + (0.012 + 0.034 * h) * gust
    wind = _noise(6 * x, a, 6, 12)
    roll = _noise(13 * x, a + 0.03 * wind, 11, 37)
    u = x - drift + (0.017 + h * 0.045) * roll
    v = a + 0.040 * wind
    grain = _noise(32 * u, v, 30, 4)
    detail = _noise(69 * u, v + 0.009 * grain, 64, 22)
    width = 0.034 + 0.16 * h
    broad = 0.8 + 0.7 * wind + 0.48 * roll - (u / np.maximum(0.02, width)) ** 2
    cloud = broad + 0.45 * grain + 0.18 * detail
    density = _ease(_clip((cloud + 0.6) / 2.5))
    # Raking light on the upper left, soft shadows in the dense folds.
    y_slope, x_slope = np.gradient(_ease(_clip((broad + 0.65) * 0.4)))
    light = _clip(0.52 - 0.40 * density + 0.026 * len(x) * (x_slope + y_slope))
    rgb = _mix([38, 34, 35], [164, 163, 161], light)
    alpha = (0.87 * density) * _ease(_clip((h + 0.045) / 0.08))
    alpha *= _ease(_clip((0.78 - h) / 0.34))
    return rgb, alpha


def _flame(x, h, t):
    # Advect several wavelengths of hot gas through a fanning, curling core.
    lean = 0.36 * np.maximum(0, h) ** 1.5
    u = x - lean
    gust = _noise(8 * u, h - t, 6, 15)
    sway = _noise(16 * u, h - 2 * t, 8, 17)
    u += (0.009 + 0.17 * h) * gust + 0.020 * sway
    v = h - t + 0.025 * sway
    flicker = _noise(41 * u, v, 9, 8)
    wisp = _noise(86 * u, v, 31, 45)
    fuel = 1.12 - np.hypot(u / 0.128, (h - 0.028) / 0.246)
    fuel += 0.16 * gust + 0.19 * sway + 0.37 * flicker + 0.18 * wisp
    fuel -= np.maximum(0, -h) * 9
    temp = _clip(fuel)
    rgb = _mix([170, 26, 6], [255, 125, 13], _clip(temp * 2.7))
    rgb = _mix(rgb, [255, 228, 91], _clip((temp - 0.33) * 2.8))
    rgb = _mix(rgb, [255, 251, 209], _clip((temp - 0.7) * 3.5))
    return rgb, _ease(_clip((fuel + 0.13) * 2.8)) * _ease(
        _clip((h + 0.05 + 0.022 * wisp) / 0.10)
    )


def _over(under, top):
    bg, a = under
    fg, b = top
    alpha = a * (1 - b) + b
    return _mix(bg, fg, b / np.maximum(1e-7, alpha)), alpha


def _blaze(x, h, t):
    pulse = 1 + 0.10 * cos(3 * tau * t) + 0.08 * sin(5 * tau * t)
    glow = np.exp(-((x / 0.17) ** 2 + ((h - 0.08) / 0.125) ** 2))
    under = _over(_plume(x, h, t), ([255, 93, 4], glow * 0.8 * pulse))
    # A broken bed of embers stays close to the point of ignition.
    coal = _noise(x * 66, h - t, 28, 17)
    bed = np.exp(-((x / 0.112) ** 2 + (h / 0.031) ** 2))
    under = _over(under, ([255, 126, 14], _clip((1.4 + coal) * bed)))
    flame = _over(under, _flame(x, h, t))
    # Individual motes rise in the updraft, drift downwind and burn out.
    rng = Random(3606)
    sparks = np.zeros_like(x)
    for i in range(11):
        age = (t * 2 + rng.random()) % 1
        dy = age * rng.uniform(0.32, 0.54) + 0.025
        dx = rng.uniform(-0.13, 0.13) + dy**2 * 0.7 + 0.014 * sin(tau * age * 2 + i)
        r = rng.uniform(0.005, 0.012)
        sparks += np.exp(-(((x - dx) / r) ** 2 + ((h - dy) / (r * 1.5)) ** 2)) * sin(
            age * np.pi
        )
    return _over(flame, ([255, 204, 78], _clip(sparks * 1.6)))


def _frame(t, size, effect):
    n = 2 * size
    grid = (np.arange(n, dtype=np.float32) + 0.5) / n
    x, h = np.meshgrid(grid - 0.5, 0.83 - grid)
    rgb, alpha = effect(x, h, t % 1)
    edge = np.minimum.reduce([x + 0.5, 0.5 - x, 0.83 - h, 0.17 + h])
    alpha *= _ease(_clip((edge - 0.04) / 0.05))
    raw = np.dstack((rgb, 255 * alpha)).astype(np.uint8)
    return Image.fromarray(raw).resize((size, size), Image.Resampling.LANCZOS)


def fire(t: float, size: int) -> Image.Image:
    """Burning roof, including its smoke and drifting embers."""
    return _frame(t, size, _blaze)


def smoke(t: float, size: int) -> Image.Image:
    """Smouldering roof before flames take hold."""
    return _frame(t, size, _plume)
