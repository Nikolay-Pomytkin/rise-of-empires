"""Bake the shared 1920 x 1440 combat atlas from the repository root."""

from pathlib import Path

import numpy as np
from PIL import Image

import powder
import siege
import water


def bake():
    sheet = Image.new("RGBA", (1920, 1440))

    def pack(frames, size, x, y):
        for i, frame in enumerate(frames):
            assert frame.size == (size, size) and frame.mode == "RGBA"
            # Clear the margin for linear filtering, including RGB under zero alpha.
            cell = np.array(frame)
            cell[:3] = cell[-3:] = cell[:, :3] = cell[:, -3:] = 0
            cell[cell[..., 3] == 0] = 0
            row, col = divmod(i, sheet.width // size)
            sheet.paste(Image.fromarray(cell), (x + size * col, y + size * row))

    # Large impacts each span two rows. Small clips share a row or take one.
    for i, render in enumerate([siege.blast, siege.stone, water.splash]):
        pack((render(j / 24, 160) for j in range(24)), 160, 0, i * 320)
    for i, render in enumerate([water.skip, powder.spark, powder.chip, powder.flash]):
        pack(
            (render(j / 12, 80) for j in range(12)), 80, i % 2 * 960, 960 + i // 2 * 80
        )
    pack((powder.smoke(j / 24, 80) for j in range(24)), 80, 0, 1120)
    pack(powder.projectiles(80), 80, 0, 1200)
    # For aircraft: a shell among them, and what a burning one trails.
    for i, render in enumerate([powder.flak, powder.burning]):
        pack((render(j / 24, 80) for j in range(24)), 80, 0, 1280 + i * 80)
    return sheet


if __name__ == "__main__":
    path = Path("client/assets/sprites/combat.png")
    bake().save(path, optimize=True)
    print(f"{path} ({path.stat().st_size:,} bytes)")
