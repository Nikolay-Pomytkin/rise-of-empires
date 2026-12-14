"""Pack Blender motion studies into a portable review and an animated PR sample."""

import argparse
import base64
import io
import json
from pathlib import Path

from PIL import Image, ImageDraw

SPRITES = Path(__file__).resolve().parents[2] / "client/assets/sprites"
CAST = ("asian", "european", "mediterranean", "scout", "merchant", "control")
CLIPS = ("profile", "approach", "away", "map", "turn", "idle", "work")


def url(image):
    data = io.BytesIO()
    image.save(data, "WEBP", quality=87, method=4)
    return "data:image/webp;base64," + base64.b64encode(data.getvalue()).decode()


def read_frame(path, size):
    frame = Image.open(path)
    bounds = frame.getbbox()
    if frame.size != size or not bounds:
        raise ValueError(f"Unexpected size or empty frame: {path}")
    left, top, right, bottom = bounds
    if min(left, top, frame.width - right, frame.height - bottom) < 1:
        raise ValueError(f"Figure touches the crop: {path}")
    return frame


def sheets(folder):
    # Split each 16-pose loop over two rows to stay below 2048.
    sheet = Image.new("RGBA", (1920, 1920 * 2))
    for row, clip in enumerate(CLIPS):
        if clip == "work" and folder.name in ("merchant", "scout"):
            continue
        for i in range(8 if clip in ("idle", "work") else 16):
            frame = read_frame(folder / f"{clip}-{i}.png", (240, 320))
            x = i % 8 * 240
            y = (row * 2 + i // 8 if row < 6 else 11) * 320
            sheet.paste(frame, (x, y))
    return [url(sheet.crop((0, y, 1920, y + 1920))) for y in (0, 1920)]


def stills(folder):
    return [url(read_frame(folder / f"{pose}.png", (600, 800))) for pose in ("standing", "stride")]


def pack(raw, output, previous=None):
    photos = {}
    for name in CAST:
        folder = raw / name
        photos[name] = sheets(folder) + stills(folder)
    if previous:
        photos["former"] = sheets(previous / "merchant")
        for name in CAST[:-1]:
            photos["old_" + name] = stills(previous / name)
    for name in ("barracks_asian", "stable_asian"):
        photos[name] = [url(Image.open(SPRITES / "buildings" / f"{name}_{layer}.png")) for layer in ("base", "team")]
    photos["grass"] = [url(Image.open(SPRITES / "terrain/grass.png").resize((512, 512)))]
    template = Path(__file__).with_suffix(".html").read_text()
    output.parent.mkdir(exist_ok=True, parents=True)
    output.write_text(template.replace("__ART__", json.dumps(photos, separators=(",", ":"))))


def sample(raw, output):
    # A synchronized turntable, deliberately independent of travel speed.
    frames = []
    for i in range(16):
        stage = Image.new("RGB", (1200, 320), "#e4ddcd")
        draw = ImageDraw.Draw(stage)
        for j, name in enumerate(CAST[:-1]):
            image = Image.open(raw / name / f"turn-{i}.png")
            x = 240 * j
            draw.ellipse((x + 60, 268, x + 180, 286), fill="#cdc4b2")
            stage.paste(image, (x, 0), image)
        frames.append(stage)
    output.parent.mkdir(exist_ok=True, parents=True)
    frames[0].save(output, "WEBP", save_all=True, append_images=frames[1:], duration=145, loop=0, quality=86)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("raw", type=Path)
    parser.add_argument("review", type=Path)
    parser.add_argument("poster", type=Path, nargs="?")
    parser.add_argument("--previous", type=Path, help="Original five-person renders from aba72ea")
    args = parser.parse_args()
    pack(args.raw, args.review, args.previous)
    if args.poster:
        sample(args.raw, args.poster)
