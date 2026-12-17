"""Draw a broken foundation and heaps of masonry, shingles and charred beams."""

from math import cos, exp, pi, sin
from random import Random

import numpy as np
from PIL import Image, ImageDraw


def rubble(size, variant):
    rng = Random(423 + variant)
    timber = variant >= 2
    rand = rng.uniform
    scale = size * 3
    # The vanished walls leave a ragged soot impression on the ground.
    v, u = (np.indices((size, size), dtype=np.float32) + 0.5) / size - 0.5
    rng_np = np.random.default_rng(500 + variant)
    grit = 0.0
    for frequency, weight in ((18, 0.60), (45, 0.48), (114, 0.33), (size, 0.22)):
        n = rng_np.standard_normal((frequency, frequency), dtype=np.float32)
        grit += weight * np.array(
            Image.fromarray(n).resize((size, size), Image.Resampling.BICUBIC)
        )
    r = abs(u) + 2 * abs(v)
    shadow = np.zeros((size, size, 4), np.float32)
    shadow[..., :3] = [46, 35, 27] + (grit * 11)[..., None]
    shadow[..., 3] = 250 * np.clip((0.457 - r + 0.026 * grit) * 7, 0, 0.96)
    ash = Image.fromarray(np.clip(shadow, 0, 255).astype(np.uint8))
    layer = Image.new("RGBA", (scale, scale))
    draw = ImageDraw.Draw(layer)
    bits = []

    def project(x, z, h):
        return scale * (0.5 + 0.232 * (x - z)), scale * (
            0.5 - 0.116 * (x + z) - 0.225 * h
        )

    def block(x, z, h, a, length, width, height, color, tilt=0):
        # Sorting by depth and height seats the broken timbers on the heaps.
        bits.append((h * 2 - x - z, x, z, h, a, length, width, height, color, tilt))

    buff = [(157, 132, 108), (174, 153, 123), (123, 110, 95), (94, 83, 78)]
    roof = [(132, 72, 45), (98, 61, 43), (84, 73, 68)]
    beams = [(97, 62, 35), (122, 86, 56), (54, 43, 37)]
    # Uneven courses of foundation stone with two surviving corners.
    for side in range(4):
        a = side * pi / 2
        for i in range(9):
            count = max(
                0, int(rand(-0.55, 1.8) + 1.8 * (i == 0 or i == 8) - (side > 1) * 0.64)
            )
            for j in range(count):
                u, v = (i - 4) * 0.17 + 0.06 * (j % 2), 0.76
                x, z = u * cos(a) - v * sin(a), u * sin(a) + v * cos(a)
                block(
                    x,
                    z,
                    j * 0.085,
                    a + rand(-0.08, 0.08),
                    0.162,
                    0.101,
                    0.081,
                    rng.choice(buff),
                )
    piles = [(-0.37, 0.49), (0.6, 0.3), (-0.25, -0.44), (0.29, -0.21)]
    for i in range(840):
        x, z = rand(-0.91, 0.91), rand(-0.91, 0.91)
        pile = sum(0.34 * exp(-11 * ((x - p) ** 2 + (z - q) ** 2)) for p, q in piles)
        if i > 500 and pile < rand(0.03, 0.19):
            continue
        w = rand(0.019, 0.104) * (0.42 if i < 500 else 1)
        color = rng.choice(beams if timber and i % 2 else roof if i % 4 == 1 else buff)
        block(
            x,
            z,
            pile * rand(0, 1),
            rand(0, pi),
            w * rand(1, 1.9),
            w,
            w * rand(0.6, 1.12),
            color,
            rand(-0.5, 0.5) * w,
        )
    for i in range(28 if timber else 14):
        x, z = rand(-0.65, 0.65), rand(-0.67, 0.67)
        block(
            x,
            z,
            0.09,
            rand(0, pi),
            rand(0.27, 0.70),
            rand(0.032, 0.08),
            0.05,
            rng.choice(beams),
            rand(-0.11, 0.17),
        )

    for _, x, z, h, a, length, width, height, color, tilt in sorted(bits):
        shade = rand(0.70, 1.16)

        def tint(f):
            return tuple(min(255, round(c * f * shade)) for c in color)

        def face(lift):
            return [
                project(
                    x + 0.5 * (p * length * cos(a) - q * width * sin(a)),
                    z + 0.5 * (p * length * sin(a) + q * width * cos(a)),
                    h + lift + p * tilt,
                )
                for p, q in [(-1, -1), (1, -1), (1, 1), (-1, 1)]
            ]

        base, top = face(0), face(height)
        draw.polygon(
            [(u + length * scale * 0.036, v + height * scale * 0.08) for u, v in base],
            (36, 25, 20, 196),
        )
        for i in range(4):
            j = (i + 1) % 4
            if base[j][0] > base[i][0]:
                light = 0.46 + 0.19 * cos(a + i * pi / 2)
                draw.polygon([base[i], base[j], top[j], top[i]], tint(light))
        draw.polygon(top, tint(1.03))
        draw.line(top[:2], tint(1.34), width=2)
    ash.alpha_composite(layer.resize((size, size), Image.Resampling.LANCZOS))
    data = np.array(ash)
    data[:, :, :3] = np.clip(data[:, :, :3] + (grit * 8)[..., None], 0, 255)
    data[data[..., 3] < 3] = 0
    data[:3] = data[-3:] = data[:, :3] = data[:, -3:] = 0
    return Image.fromarray(data)
