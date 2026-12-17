"""Isometric shot impacts. Coordinates are fractions of a cell, with +y toward the viewer."""

from math import cos, hypot, pi, sin
from random import Random

import numpy as np
from PIL import Image


def _saturate(x):
    return np.clip(x, 0.0, 1.0)


def _mix(lo, hi, weight):
    return lo + (np.asarray(hi, np.float32) - lo) * weight[..., None]


def _surface(t, x, y, small):
    # Both wave fronts follow the same wind chop, fixed in world space.
    r = np.hypot(x, 2 * y)
    a = np.arctan2(2 * y, x)
    chop = np.sin(130 * y + 8 * np.sin(22 * x))
    chop = 0.55 * chop + 0.45 * np.cos(42 * x - 61 * y)
    foam = np.sin(286 * y + 64 * x + 4 * chop) * np.sin(
        135 * x - 173 * y + 2 * np.cos(57 * x)
    )
    wave = r + 0.009 * chop + 0.005 * np.cos(7 * a - t)
    radius = (0.37 if small else 0.41) * (1 - max(0, 1 - t) ** 1.4)
    width = (0.031 if small else 0.023) * (1 - 0.45 * t)

    def band(at, spread):
        return np.exp(-(((wave - at) / spread) ** 2))

    # A hollow in the water, then a turbulent patch of aerated water.
    swell = 0.08 + 0.23 * t
    hollow = band(0, 0.105) * max(0, 1 - 1.8 * t)
    pool = (
        band(0, swell)
        * min(1, 4 * t)
        * (1 - t**1.8)
        * (0.89 + 0.44 * chop + 0.32 * foam)
    )
    body = _mix([7, 53, 78], [219, 253, 255], _saturate(1.1 * pool - hollow))
    alpha = _saturate(hollow * 1.3 + pool)
    # Specular breaks on the up-light side, a deeper trough just behind.
    crest = band(radius, width) + 0.53 * band(radius * 0.66, width * 0.8)
    trough = band(radius - width * 1.4, width * 1.6)
    glints = _saturate(
        0.59
        + 0.47 * chop
        + 0.27 * foam
        - 0.16 * np.cos(a - 1)
        + 0.26 * np.sin(9 * a + 2 * np.cos(3 * a))
    )
    alpha = _saturate(alpha + 0.43 * trough + 0.89 * crest * glints) * _saturate(
        (radius + 0.065 - r) * 20
    )
    body = _mix(body, [235, 255, 255], _saturate(1.34 * crest * glints))
    return body, alpha


def _spray(t, n, small):
    # Each jet launches a thin sheet which stretches and breaks into beads.
    # Every frame samples the very same trajectories, including after landing.
    rng = Random(538)
    pick = rng.uniform
    density = np.zeros((n, n), np.float32)
    grid = np.arange(n, dtype=np.float32) + 0.5

    def drop(x, y, radius, vx, vy):
        cx, cy = (0.5 + x) * n, (0.7 + y) * n
        radius *= n
        # Stretch the blob along its projected velocity, retaining a round tip at the apex.
        extent = radius * (1 + hypot(vx, vy))
        x0, x1 = max(0, int(cx - extent)), int(cx + extent + 1)
        y0, y1 = max(0, int(cy - extent)), int(cy + extent + 1)
        dx = (grid[x0:x1] - cx) / radius
        dy = (grid[y0:y1] - cy) / radius
        along = dx * vx + dy[:, None] * vy
        r2 = dx**2 + dy[:, None] ** 2 - along**2 / (1 + vx * vx + vy * vy)
        density[y0:y1, x0:x1] += np.maximum(0, 1 - r2) ** 2

    jets = 5 if small else 27
    for j in range(jets):
        # High, slower core jets surrounded by the lower, faster crown.
        angle = 2 * pi * (j + pick(-0.4, 0.4)) / jets
        core = j % 3 == 0
        peak = pick(0.20, 0.57) if core else pick(0.10, 0.28)
        reach = pick(0.09, 0.25) if core else pick(0.22, 0.37)
        duration = (peak / 0.54) ** 0.5 * (0.60 if small else 0.70)
        lag = pick(0.00, 0.09) if core else pick(0.0, 0.04)
        for _ in range(2 if small else 6):
            direction = angle + pick(-0.32, 0.32)
            ray = reach * pick(0.65, 1.10)
            strength = pick(0.7, 1.03)
            # Slower, larger droplets follow the escaping spray.
            for i in range(13):
                speed = strength * (1 - i * 0.057) * pick(0.95, 1.04)
                time = (t - lag - i * 0.019) / duration
                distance = (0.018 + ray * time) * speed
                height = 4 * peak * time * (speed - time)
                size = (0.008 + 0.0013 * i) * pick(0.6, 1.5)
                if time < 0 or height <= 0:
                    continue
                size *= min(1, 0.5 + 55 * height, 1.35 - 0.91 * time)
                dx = distance * cos(direction) - 0.19 * height
                dy = distance * sin(direction) * 0.5 - height
                vz = 4 * peak * (speed - 2 * time)
                vx = speed * ray * cos(direction) - 0.19 * vz
                vy = speed * ray * sin(direction) * 0.5 - vz
                stretch = 1.5 if vz > 0 else 0.90
                drop(dx, dy, size * (1.84 if small else 1), stretch * vx, stretch * vy)

    # Light the relief of the overlapping spray, with a soft shadow on the
    # underside and white glints on sunlit free droplets.
    depth = np.log1p(density)
    sy, sx = np.gradient(depth)
    light = _saturate(0.48 + 0.18 * depth + (sx + sy) * (0.0032 * n))
    spray = _mix([48, 158, 184], [255, 255, 255], light)
    return spray, _saturate(2.7 * density)


def _frame(t, size, small):
    if t >= 1:
        return Image.new("RGBA", (size, size))
    n = size * 3
    grid = (np.arange(n, dtype=np.float32) + 0.5) / n
    water, opacity = _surface(t, grid - 0.5, grid[:, None] - 0.7, small)
    spray, cover = _spray(t, n, small)
    opacity *= 1 - cover
    alpha = opacity + cover
    rgb = (water * opacity[..., None] + spray * cover[..., None]) / np.maximum(
        1e-6, alpha[..., None]
    )
    alpha *= _saturate((1 - t) / 0.42)
    rgba = np.dstack((rgb, alpha * 255)).astype(np.uint8)
    return Image.fromarray(rgba).resize((size, size), Image.Resampling.LANCZOS)


def splash(t: float, size: int) -> Image.Image:
    """Cannon shot, 24 cells."""
    return _frame(0.05 + t, size, False)


def skip(t: float, size: int) -> Image.Image:
    """Quick arrow or small-arms strike, 12 cells."""
    return _frame(0.09 + t, size, True)
