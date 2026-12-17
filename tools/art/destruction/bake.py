"""Bake one 2048-square texture for the building damage and collapse sprites."""

from pathlib import Path
from PIL import Image

import burn
import fall
from rubble import rubble


def bake():
    sheet = Image.new("RGBA", (2048, 2048))
    for render, size, top in (
        (fall.collapse, 256, 0),
        (burn.smoke, 128, 1024),
        (burn.fire, 128, 1280),
    ):
        for i in range(32):
            row, col = divmod(i, 2048 // size)
            frame = render(i / 32, size)
            assert frame.size == (size, size) and frame.mode == "RGBA"
            sheet.paste(frame, (col * size, top + row * size))
    for i in range(4):
        sheet.paste(rubble(512, i), (i * 512, 1536))
    return sheet


if __name__ == "__main__":
    path = Path("client/assets/sprites/destruction.png")
    bake().save(path, optimize=True)
    print(f"{path} ({path.stat().st_size:,} bytes)")
