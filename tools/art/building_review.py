"""Build a local or preview-only catalogue directly from the packed building art."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re

from PIL import Image

from buildings import MANIFEST, batch

SETS = {"_asian": "East Asian", "": "European", "_mediterranean": "Mediterranean"}
ERAS = {"": "Medieval", "_ancient": "Ancient", "_industrial": "Industrial", "_modern": "Modern"}
ORDER = "town_center library university temple market farm granary lumber_camp lumber_mill mine smelter oil_well refinery dockyard barracks stable siege_factory castle".split()


def description(name):
    group = batch(name)
    if group == "wonders":
        return "Wonders", name, ""
    base = name
    era = next((s for s in ERAS if s and base.endswith(s)), "")
    base = base.removesuffix(era)
    if group == "walls":
        tier = int(base[-1]) if re.search(r"_w\d$", base) else 0
        label = "Wall post" if base == "wall_post" else "Gate " + base.split("_")[2].upper()
        return "Walls · " + ERAS[era], label, f"Level {tier + 1}" if "Gate" in label else ""
    if group == "sites":
        return "Construction & trade", base, ERAS[era] if base == "merchant_camp" else ""
    culture = next((s for s in SETS if s and base.endswith(s)), "")
    base = base.removesuffix(culture)
    label = ERAS[era] + (" · " + SETS[culture] if era in ("", "_ancient") else "")
    if base == "temple" and era in ("_modern", "_industrial"):
        return label, base, SETS[culture]
    if base.startswith("farm"):
        return label, "farm", base.removeprefix("farm_") if base != "farm" else "ripe"
    if base.startswith("dockyard_"):
        turn = base.split("_")[1]
        return label, "dockyard", ("+" if turn[0] == "p" else "−") + turn[1].upper()
    return label, base, ""


def roster(assets, check):
    src = (assets / "data/art.roe").read_text()
    portraits = dict(re.findall(r'"(\w+)": "(sprites/portraits/[^"]+)"', src))
    frames, pages, used = {}, {}, set()

    def sources(path, size):
        urls = []
        for layer in ("base", "team") if "{layer}" in path else ("base",):
            rel = path.replace("{layer}", layer)
            file = assets / rel
            if check and file not in used:
                with Image.open(file) as image:
                    if image.size != size or not image.getchannel("A").getbbox():
                        raise ValueError(f"{file} should be a nonempty {size} sprite")
                used.add(file)
            urls.append(rel + "?v=" + hashlib.sha256(file.read_bytes()).hexdigest()[:12])
        return urls

    for line in src.splitlines():
        if '(path: "sprites/buildings/' not in line:
            continue
        name, path = re.findall(r'"([^"]+)"', line)[:2]
        w, h, x, y = map(float, re.search(r"size: \((\d+), (\d+)\), anchor: \(([-.\d]+), ([-.\d]+)\)", line).groups())
        frame = dict(url=sources(path, (w, h)), w=w, h=h, x=x, y=y, density=2 if "density: Some(2.0)" in line else 3)
        frames[name] = frame
        if name.startswith("university_class_"):
            continue
        page, title, variant = description(name)
        group = pages.setdefault(page, {}).setdefault(title, [])
        group.append([variant, name])
        portrait = re.sub(r"^dockyard_[np][xz]", "dockyard", name)
        if title == "farm":
            portrait = re.sub(r"^farm_(growing|tilled|sprouting|harvested|pigs)", "farm", name)
        if page.startswith("Walls"):
            portrait = ("wall" if title == "Wall post" else "gate") + next(
                (k for k in ERAS if k and name.endswith(k)), ""
            )
        if portrait in portraits:
            frame["portrait"] = sources(portraits[portrait], (192, 192))
        elif page != "Construction & trade":
            raise ValueError(f"Missing portrait for {name}")
        if check and "pick: Some" in line:
            left, top, right, bottom = map(int, re.search(r"pick: Some\(\((\d+), (\d+), (\d+), (\d+)", line).groups())
            if not 0 <= left < right <= w or not 0 <= top < bottom <= h:
                raise ValueError(f"Invalid pick bounds for {name}")

    if check:
        for suffix in ("", "_industrial", "_modern"):
            for side, height in (("side", 128), ("top", 64)):
                sources(f"sprites/buildings/wall_strip_{side}{suffix}.png", (256, height))
    for page, entries in pages.items():
        pages[page] = dict(
            sorted(entries.items(), key=lambda pair: ORDER.index(pair[0]) if pair[0] in ORDER else len(ORDER))
        )
        for title, group in entries.items():
            if title == "temple" and page in ("Industrial", "Modern"):
                if {label for label, _ in group} != set(SETS.values()):
                    raise ValueError(f"{page} needs a temple per culture")
                group.sort(key=lambda pair: ["European", "Mediterranean", "East Asian"].index(pair[0]))
            if title == "farm":
                if len(group) != 6 or len({tuple(frames[n][k] for k in ("w", "h", "x", "y")) for _, n in group}) != 1:
                    raise ValueError(f"{page} needs six aligned field stages")
                group.sort(
                    key=lambda pair: ["ripe", "tilled", "sprouting", "growing", "harvested", "pigs"].index(pair[0])
                )
            if title == "dockyard" and len(group) != 4:
                raise ValueError(f"{page} needs all four dockyard directions")
    print(f"{len(frames)} building frames, {len(pages)} groups, {len(used)} files checked")
    return dict(frames=frames, pages=pages)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--assets", type=Path, default=MANIFEST.parents[1])
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    data = roster(args.assets, args.check)
    data["base"] = Path(os.path.relpath(args.assets, args.output.parent)).as_posix() + "/"
    html = Path(__file__).with_suffix(".html").read_text()
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(html.replace("ROSTER_JSON", json.dumps(data, separators=(",", ":"))))
