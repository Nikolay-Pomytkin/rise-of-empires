"""Inspect the packed game assets, including per-clip scale and shared transport."""

import argparse
import json
import os
from pathlib import Path
import re

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
ASSETS = ROOT / "client/assets"
ERAS = ("ancient", "medieval", "industrial", "modern")


def definitions():
    data = (ROOT / "assets/data/units.roe").read_text()
    result = {}
    for entry in re.findall(r'^        \(\n(.*?)^        \),', data, re.M | re.S):
        name = re.search(r'name: "(.+?)"', entry)[1]
        role = re.search(r'unit_type: (\w+)', entry)[1]
        role = re.sub(r'(?<!^)([A-Z])', r'_\1', role).lower()
        tier = re.search(r'\btier: (\d+)', entry)
        first = re.search(r'first_era: (\d+)', entry)
        era = ERAS[(int(first[1]) if first else 1) + (int(tier[1]) if tier else 1) - 2]
        speed = float(re.search(r'speed: ([\d.]+)', entry)[1])
        result[role, era] = (name, speed)
    return result


def roster(assets):
    # Read just the fields emitted by post.py. Shared transport overrides
    # the sheet path, and movement can override density and direction count.
    source = (assets / "data/art.roe").read_text()
    falls = json.loads((assets / "data/falls.json").read_text())
    defs = definitions()
    signatures = {}
    # The same empire can supply several different models in one unit line.
    models = dict(re.findall(r'Self::(\w+) => "(\w+)"', (ROOT / "shared/src/empires.rs").read_text()))
    for path in (ROOT / "assets/data/empires").glob("*.roe"):
        card = path.read_text().split("unique_units:", 1)[1].split("]", 1)[0]
        for entry in card.split('name: "')[1:]:
            name = entry.split('"')[0]
            key = models[re.search(r'art: (\w+)', entry)[1]]
            role = re.sub(r'(?<!^)([A-Z])', r'_\1', re.search(r'replaces: (\w+)', entry)[1]).lower()
            era = ERAS[int(re.search(r'tier: (\d+)', entry)[1]) - 1]
            signatures[key] = (name, era, defs[role, era][1])
    entries = {}
    for block in source.split('sheet: "sprites/units/')[1:]:
        key = block.split('_{anim}_')[0]
        header, animations = block.split('animations: {', 1)
        density = re.search(r'density: Some\(([\d.]+)\)', header)
        default = float(density[1]) if density else float(re.search(r'density: ([\d.]+)', source)[1])
        directions = int(re.search(r'directions: (\d+)', header)[1])
        clips = {}
        rows = re.split(r'^\s*},', animations, maxsplit=1, flags=re.M)[0]
        flies = '"fly"' in rows
        for action, row in re.findall(r'"(\w+)": \((.*)\),', rows):
            count, fps, width, height, x, y = map(float, re.findall(r'[\d.]+', row)[:6])
            extra = dict(re.findall(r'(\w+): Some\(([\d.]+)\)', row))
            custom = re.search(r'sheet: Some\("sprites/units/(\w+)_\{layer\}', row)
            # An aircraft's columns are headings too, between those of the
            # rows: up to four, and that again for each angle it leans at.
            steps = min(int(count), 4) if flies else 1
            clips[action] = dict(path=custom[1] if custom else f"{key}_{action}",
                                 frames=int(count) // steps, steps=steps, fps=fps, w=int(width), h=int(height), x=x, y=y,
                                 columns=int(extra.get("columns", count)),
                                 density=float(extra.get("density", default)),
                                 rows=int(extra.get("directions", directions)), stride=float(extra.get("stride", 0)))
        fall = falls.pop(f"sprites/units/{key}_{{anim}}_{{layer}}.png", None)
        if fall:
            w, h = fall["frame"]
            x, y = fall["anchor"]
            clips["fall"] = dict(path=f"{key}_fall", frames=fall["frames"], steps=1, fps=fall["fps"],
                                 w=w, h=h, x=x, y=y, density=fall["density"],
                                 columns=fall.get("columns", fall["frames"]),
                                 rows=fall["directions"], stride=0)
        entries[key] = clips
    if missing := signatures.keys() - entries.keys():
        raise ValueError(f"Missing signature sheets {sorted(missing)}")
    if falls:
        raise ValueError(f"Unreferenced falls {sorted(falls)}")
    for suffix in ("", "_asian", "_mediterranean"):
        entries["scholar" + suffix] = {}
    result = []
    for key, clips in entries.items():
        if key in signatures:
            # The team-tinted portrait is also the training emblem.
            name, era, speed = signatures[key]
            result.append(dict(key=key, era=era, name=name, icon=None, speed=speed, clips=clips))
            continue
        era = next((s for s in ERAS if key.endswith("_" + s)), "medieval")
        role = key.removesuffix("_" + era).removesuffix("_asian").removesuffix("_mediterranean")
        name, speed = defs.get((role, era)) or defs[role, ERAS[0]]
        variant = f"{role}_asian" + ("" if era == "medieval" else "_" + era)
        culture = "Asian" if "_asian" in key else "Mediterranean" if "_mediterranean" in key else (
            "European" if variant in entries else "")
        if role in ("merchant", "fishing_boat", "caravan") and era == "medieval":
            era = "early"
        if role == "scholar":
            era = "portraits"
        result.append(dict(key=key, era=era, name=" ".join(filter(None, (culture, name))),
                           icon=re.sub(r"\W+", "_", name.lower()), speed=speed, clips=clips))
    return sorted(result, key=lambda unit: (("early", *ERAS, "portraits").index(unit["era"]), unit["name"]))


def check(assets, units):
    sprites = assets / "sprites"
    files = set()
    cells = 0
    for unit in units:
        key = unit["key"]
        portraits = [sprites / "portraits" / f"{key}_{layer}.png" for layer in ("base", "team")]
        if unit["icon"]:
            portraits.append(sprites / "unit_icons" / (unit["icon"] + ".png"))
        for path in portraits:
            with Image.open(path) as image:
                image.verify()
        clips = unit["clips"]
        if clips:
            travel = clips.get("walk") or clips.get("sail") or clips["fly"]
            headings = 32 if "fly" in clips else 16
            if travel["rows"] * travel["steps"] != headings or clips["idle"]["rows"] != 8:
                raise ValueError(f"Bad heading count for {key}")
        for action, clip in clips.items():
            w, h = clip["w"], clip["h"]
            count = clip["frames"] * clip["steps"]
            columns = clip.get("columns", count)
            poses = count * clip["rows"]
            if columns <= 0 or poses % columns:
                raise ValueError(f"Incomplete atlas row for {key} {action}")
            expected = w * columns, h * (poses // columns)
            # Nothing hides who is flat on the ground or up in the air.
            plain = action == "fall" or "fly" in clips
            for layer in (("base", "team") if plain else ("base", "team", "silhouette")):
                path = sprites / "units" / (clip["path"] + "_" + layer + ".png")
                if path in files:
                    continue
                files.add(path)
                with Image.open(path) as image:
                    if image.size != expected or max(image.size) > 2048:
                        raise ValueError(f"{path} is {image.size}, expected {expected}")
                    alpha = image.convert("RGBA").getchannel("A")
                    for y in range(0, image.height, h):
                        for x in range(0, image.width, w):
                            if not alpha.crop((x, y, x+w, y+h)).getbbox():
                                raise ValueError(f"Empty cell at {x}, {y} in {path}")
                            cells += layer == "base"
    unseen = set((sprites / "units").glob("*.png")) - files
    if unseen:
        raise ValueError(f"Unreferenced sheets {sorted(unseen)}")
    print(f"{len(units)} portraits, {len(set(u['icon'] for u in units if u['icon']))} icons, "
          f"{len(files)} sheets and {cells} unique poses checked")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--assets", type=Path, default=ASSETS)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    units = roster(args.assets)
    if args.check:
        check(args.assets, units)
    root = Path(os.path.relpath(args.assets / "sprites", args.output.parent)).as_posix()
    html = Path(__file__).with_suffix(".html").read_text()
    args.output.parent.mkdir(exist_ok=True, parents=True)
    args.output.write_text(html.replace("ROSTER_JSON", json.dumps(units)).replace("SPRITES_JSON", json.dumps(root)))
