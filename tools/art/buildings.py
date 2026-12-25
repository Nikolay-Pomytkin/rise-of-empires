"""Select complete sets of map and HUD renders for a building art pass.

    python3 tools/art/buildings.py ancient   # one argument per line

Use the same list for render_all.py and post.py --only. All the stages of
each farm need to be in the same bake to share a stable frame.
"""

from pathlib import Path
import re
import sys

MANIFEST = Path(__file__).resolve().parents[2] / "client/assets/data/art.roe"
WONDERS = {
    re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()
    for name in re.findall(
        r"building_type: (\w+),\s+category: Wonder,",
        (MANIFEST.parents[3] / "assets/data/buildings.roe").read_text(),
    )
}


def batch(name):
    if name.startswith("town_center"):
        return "cities"
    if name.startswith(("gate_small_", "wall_post")):
        return "walls"
    if name.startswith(("merchant_camp", "scaffold_")):
        return "sites"
    if name in WONDERS:
        return "wonders"
    if name.startswith(("airfield", "anti_air_gun")):
        return "aircraft"
    if name.endswith("_ancient"):
        return "ancient"
    if name.endswith(("_industrial", "_modern")):
        return "late"
    return "medieval"


def groups():
    src = MANIFEST.read_text()
    portraits = set(re.findall(r'"(\w+)": "sprites/portraits/', src))
    result = {}
    # A look that cultures share is listed for each, from one file.
    for name in re.findall(r'"(\w+)": \(path: "sprites/buildings/\1(?:_\{layer\})?\.png', src):
        group = result.setdefault(batch(name), [])
        group.append(name)
        if name in portraits:
            group.append("portrait:" + name)
        if name.startswith("dockyard_px"):
            group.append("portrait:" + name.replace("dockyard_px", "dockyard"))
    for suffix in ("", "_industrial", "_modern"):
        result["walls"].extend("portrait:" + name + suffix for name in ("wall", "gate"))
    return result


def pack_strips():
    from PIL import Image

    for suffix in ("", "_industrial", "_modern"):
        for plane, height in (("top", 64), ("side", 128)):
            name = f"wall_strip_{plane}{suffix}.png"
            with Image.open(Path("target/wall_strips") / name) as raw:
                raw.resize((256, height), Image.Resampling.LANCZOS).save(
                    MANIFEST.parents[1] / "sprites/buildings" / name
                )


if __name__ == "__main__":
    if sys.argv[1:] == ["--strips"]:
        pack_strips()
        sys.exit(0)
    batches = groups()
    if not sys.argv[1:]:
        sys.exit(f"Choose from {', '.join(batches)}")
    for key in sys.argv[1:]:
        print(*batches[key], sep="\n")
