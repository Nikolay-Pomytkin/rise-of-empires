"""Check the packed building layers in a native or web assets directory."""

from pathlib import Path
import re
import sys

from PIL import Image


def check(assets):
    manifest = (assets / "data/art.roe").read_text()
    portraits = dict(re.findall(r'"(\w+)": "(sprites/portraits/[^"]+)"', manifest))
    checked = set()
    fields = {}

    def check_image(path, expected):
        for layer in ("base", "team") if "{layer}" in path else ("base",):
            file = assets / path.replace("{layer}", layer)
            if file.with_suffix(".webp").is_file():
                file = file.with_suffix(".webp")
            if (file, expected) in checked:
                continue
            with Image.open(file) as image:
                if image.size != expected or not image.convert("RGBA").getchannel("A").getbbox():
                    raise ValueError(f"{file} should be a nonempty {expected} image")
            checked.add((file, expected))

    for line in manifest.splitlines():
        if '(path: "sprites/buildings/' not in line:
            continue
        name, path = re.findall(r'"([^"]+)"', line)[:2]
        w, h = map(int, re.search(r"size: \((\d+), (\d+)\)", line).groups())
        check_image(path, (w, h))
        pick = re.search(r"pick: Some\(\((\d+), (\d+), (\d+), (\d+)", line)
        if pick:
            left, top, right, bottom = map(int, pick.groups())
            if not 0 <= left < right <= w or not 0 <= top < bottom <= h:
                raise ValueError(f"Invalid pick bounds for {name}")
        if name.startswith(("scaffold_", "merchant_camp", "university_class_")):
            continue
        portrait = re.sub(r"^dockyard_[np][xz]", "dockyard", name)
        # An emplacement is drawn without its gun, and is told by the whole.
        portrait = portrait.replace("anti_air_gun_pit", "anti_air_gun")
        # The empty pad shares the silo's portrait during launch.
        if name == "missile_silo_empty_modern":
            portrait = "missile_silo"
        if name.startswith("farm"):
            portrait = re.sub(r"^farm_(growing|tilled|sprouting|harvested|pigs)", "farm", name)
            anchor = re.search(r"anchor: \(([^)]+)\)", line).group(1)
            fields.setdefault(portrait, []).append((w, h, anchor))
        if name.startswith(("wall_post", "gate_small_")):
            era = next((s for s in ("_industrial", "_modern") if name.endswith(s)), "")
            portrait = ("wall" if name.startswith("wall_post") else "gate") + era
        check_image(portraits[portrait], (192, 192))

    for name, stages in fields.items():
        if len(stages) != 6 or len(set(stages)) != 1:
            raise ValueError(f"{name} needs six aligned field stages")
    for suffix in ("", "_industrial", "_modern"):
        for side, height in (("side", 128), ("top", 64)):
            check_image(f"sprites/buildings/wall_strip_{side}{suffix}.png", (256, height))
    print(f"Checked {len(checked)} building and portrait layers")


if __name__ == "__main__":
    check(Path(sys.argv[1]))
