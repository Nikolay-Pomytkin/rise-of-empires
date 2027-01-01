#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Turn raw Blender renders into game-ready painterly sprites.

Usage (from the repo root, after render_all.py):
    python3 tools/art/post.py target/art/raw
    python3 tools/art/post.py target/art/raw --only oil_well oil_seep portrait:oil_well

With `--only`, just the named sprites (and the rest of their frame group),
units and citizen looks (such as `citizen_asian`), portraits (`portrait:<name>`)
and the ground details' atlases (`doodads`) are processed, and their entries
in art.roe are replaced or added; the rest
of the manifest and every other image stay as they are. A full run rebuilds
everything, and takes a long while and much memory.

Steps per asset: team tint (from the mask pass), Kuwahara paint filter,
colour grade, downsample, soft ground shadow, painted outline, crop. Citizen
and unit frames are packed into one sheet per animation and layer. Terrain
tiles are generated here from tileable noise and projected to 2:1 diamonds.

Outputs go to client/assets/sprites/** and client/assets/data/art.roe.
Requires numpy and Pillow.
"""

from contextlib import ExitStack
import json
import math
import os
import shutil
import sys

import numpy as np
from PIL import Image

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
ASSETS = os.path.join(REPO, "client", "assets")

TILE_W, TILE_H = 64, 32
PX_PER_UNIT = (TILE_W / 2) / math.cos(math.radians(45))

# Player colours; index matches PlayerId order in the client.
# Art in a player's colour is written in layers the game composes: the base
# (team parts painted a neutral grey) and a team layer the game tints with
# the player's colour at runtime, so any colour works without a sprite per
# colour. The team layer is grey shading, divided by TEAM_SHADE_MAX so it
# fits in a texture; the game multiplies it back. Citizens also get a
# silhouette: a flat light cut-out with a dark rim, tinted and drawn when
# the citizen is behind a building, tree or mountain.
TEAM_NEUTRAL = (0.55, 0.55, 0.58)
TEAM_SHADE_MAX = 1.3
# The landing page (site/index.html) shows a few portraits as plain images,
# so these also get a copy painted in a fixed colour: `<name>_showcase.png`.
SHOWCASE_PORTRAITS = ("citizen", "town_center")
SHOWCASE_COLOR = (0.3, 0.46, 0.78)
SILHOUETTE_FILL = 0.45  # fill opacity
SILHOUETTE_RIM = 0.35  # rim brightness (the tint is darkened to this)

# Rare resource sites (`RARES` in blender/rares.py), and what a site looks
# like before its age reveals it.
RARE_SITES = tuple(
    f"rare_{rare}"
    for rare in (
        "horses",
        "salt",
        "spices",
        "copper",
        "marble",
        "papyrus",
        "furs",
        "cotton",
        "gems",
        "wine",
        "silk",
        "iron",
        "sulphur",
        "coal",
        "rubber",
        "uranium",
        "hidden",
    )
)

# Per-asset settings: output folder, Kuwahara radius (render pixels), ground
# shadow radius in tiles (0 = none), and ground radius in tiles. The ground
# radius covers anything baked onto the ground (dirt patches), so selection
# rings drawn under the sprite stay visible around it.
ASSETS_CFG = {
    "town_center": ("buildings", 6, 0.0, 2.5),
    "town_center_large": ("buildings", 6, 0.0, 2.5),
    "barracks": ("buildings", 6, 0.0, 1.75),
    "stable": ("buildings", 6, 0.0, 1.75),
    "siege_factory": ("buildings", 6, 0.0, 1.75),
    "castle": ("buildings", 6, 0.0, 2.0),
    **{
        f"tree_{n}{suffix}": ("resources", 0, 0.0, 0.45)
        for suffix in ("", "_winter", "_desert")
        for n in range(6)
    },
    "stone_quarry": ("resources", 4, 0.0, 1.05),
    "fish": ("resources", 3, 0.0, 0.62),
    "oil_seep": ("resources", 3, 0.0, 1.5),
    "ancient_ruins": ("resources", 3, 0.0, 1.0),
    # Rare resource sites (blender/rares.py): 2 x 2 tile patches with no
    # team colour, like the oil seep; the ring goes round the footprint.
    **{name: ("resources", 3, 0.0, 1.0) for name in RARE_SITES},
    **{
        f"mountain_{n}{suffix}": ("resources", 0, 0.0, 1.5)
        for suffix in ("", "_winter", "_desert")
        for n in range(3)
    },
    "farm": ("buildings", 5, 0.0, 1.5),
    "lumber_camp": ("buildings", 5, 0.0, 1.0),
    "mine": ("buildings", 5, 0.0, 1.0),
    "oil_well": ("buildings", 5, 0.0, 1.5),
    "refinery": ("buildings", 6, 0.0, 1.5),
    "library": ("buildings", 6, 0.0, 1.5),
    "granary": ("buildings", 5, 0.0, 1.0),
    "lumber_mill": ("buildings", 5, 0.0, 1.0),
    "smelter": ("buildings", 5, 0.0, 1.0),
    "university": ("buildings", 6, 0.0, 1.5),
    "market": ("buildings", 6, 0.0, 1.5),
    "temple": ("buildings", 6, 0.0, 1.5),
    **{
        f"scaffold_{stage}_{n}": ("buildings", 3, 0.0, n / 2)
        for stage in ("foundation", "frame")
        for n in range(2, 7)
    },
    # Aircraft (blender/industrial_air.py, modern_air.py).
    "airfield": ("buildings", 6, 0.0, 2.5),
    "missile_silo": ("buildings", 6, 0.0, 1.5),
    "anti_air_gun": ("buildings", 5, 0.0, 1.0),
    "anti_air_gun_pit": ("buildings", 5, 0.0, 1.0),
    "scaffold_2": ("buildings", 3, 0.0, 1.0),
    "scaffold_3": ("buildings", 3, 0.0, 1.5),
    "scaffold_4": ("buildings", 3, 0.0, 2.0),
    "scaffold_5": ("buildings", 3, 0.0, 2.5),
    "scaffold_6": ("buildings", 3, 0.0, 3.0),
    # A merchant's camp beside a rare site: one look for every culture.
    "merchant_camp": ("buildings", 5, 0.0, 0.6),
    # Walls and gates (blender/walls.py), one look for every culture: a
    # tile each, composed by the game from these pieces.
    **{
        name: ("buildings", 4, 0.0, 0.5)
        for name in (
            "wall_post",
            "gate_small_x",
            "gate_small_z",
            "gate_small_ew",
            "gate_small_x_w1",
            "gate_small_z_w1",
            "gate_small_ew_w1",
            "gate_small_x_w2",
            "gate_small_z_w2",
            "gate_small_ew_w2",
            "gate_small_x_w3",
            "gate_small_z_w3",
            "gate_small_ew_w3",
            "gate_small_x_w4",
            "gate_small_z_w4",
            "gate_small_ew_w4",
        )
    },
    # Wonders: one look for every culture.
    **{
        name: ("buildings", 6, 0.0, 3.0)
        for name in (
            "hanging_gardens",
            "great_library",
            "colossus",
            "great_pyramid",
            "terracotta_army",
            "great_wall",
            "hagia_sophia",
            "taj_mahal",
            "grand_bazaar",
            "royal_observatory",
            "versailles",
            "eiffel_tower",
            "statue_of_liberty",
            "hoover_dam",
            "kremlin",
            "hadron_collider",
            "cosmodrome",
        )
    },
}
# Sprites kept at fewer texture pixels per world pixel than `density`: the
# wonders, which are the biggest sprites and load for every match, and
# their scaffold. They are a little softer at full zoom-in, for under half
# the texture memory. Written as the sprite's own `density` in art.roe.
SPRITE_DENSITY = {
    name: 2.0
    for name in (
        "scaffold_6",
        "scaffold_foundation_6",
        "scaffold_frame_6",
        "hanging_gardens",
        "great_library",
        "colossus",
        "great_pyramid",
        "terracotta_army",
        "great_wall",
        "hagia_sophia",
        "taj_mahal",
        "grand_bazaar",
        "royal_observatory",
        "versailles",
        "eiffel_tower",
        "statue_of_liberty",
        "hoover_dam",
        "kremlin",
        "hadron_collider",
        "cosmodrome",
    )
}
# The rare sites too: small, low patches, many of them on a map.
SPRITE_DENSITY.update({name: 2.0 for name in RARE_SITES})


def at_density(images, anchor, scale):
    """`images` (a sprite's layers, and its `_subject` coverage) and their
    ground anchor resampled by `scale`."""
    if scale == 1.0:
        return images, anchor
    out = {}
    for layer, img in images.items():
        h, w = img.shape[:2]
        size = (max(1, round(w * scale)), max(1, round(h * scale)))
        if img.ndim == 2:
            out[layer] = resize(np.repeat(img[..., None], 4, axis=2), size)[..., 3]
        else:
            out[layer] = resize(img, size)
    return out, (anchor[0] * scale, anchor[1] * scale)


# Culture variants share their European counterpart's settings.
CULTURES = ("mediterranean", "asian")
# Buildings with one look for every culture that are listed for each of them
# all the same, from one file: a building with a look per culture comes with a
# match, where one without comes with the game (`group_of` in
# client/src/render/art.rs).
ONE_LOOK = ("airfield", "anti_air_gun", "anti_air_gun_pit")
# Portraits that also stand for a thing where no era's own does: a squadron,
# seen in an era before there are any.
PLAIN_PORTRAIT = {"squadron_industrial": "squadron"}
MAJOR_CITIES = {"town_center_major", *(f"town_center_major_{c}" for c in CULTURES)}
for _culture in CULTURES:
    for _building in (
        "town_center",
        "town_center_large",
        "barracks",
        "stable",
        "siege_factory",
        "castle",
        "farm",
        "lumber_camp",
        "mine",
        "oil_well",
        "refinery",
        "library",
        "granary",
        "lumber_mill",
        "smelter",
        "university",
        "market",
        "temple",
    ):
        ASSETS_CFG[f"{_building}_{_culture}"] = ASSETS_CFG[_building]
# Farms through the season: every stage of a culture's farm like the farm.
FARM_STAGES = ("tilled", "sprouting", "growing", "harvested", "pigs")  # and ripe: `farm`
for _culture in ("", *(f"_{c}" for c in CULTURES)):
    for _stage in FARM_STAGES:
        ASSETS_CFG[f"farm_{_stage}{_culture}"] = ASSETS_CFG["farm"]
# Dockyards: one sprite per side the water is on (px, pz, nx, nz), each culture.
# The ground radius covers the land part; the jetty reaches out beyond it.
DOCK_TURNS = ("px", "pz", "nx", "nz")
for _culture in ("", *(f"_{c}" for c in CULTURES)):
    for _turn in DOCK_TURNS:
        ASSETS_CFG[f"dockyard_{_turn}{_culture}"] = ("buildings", 5, 0.0, 1.5)

# Eras with looks of their own: the `art` keys of `eras` in
# assets/data/techs.roe. An era's look adds its key last
# (`town_center_asian_industrial`) and takes the settings of the plain one.
ERAS = ("ancient", "industrial", "modern")


# Cropped classroom overlays, one per occupied university count.
for _count in range(1, 7):
    ASSETS_CFG[f"university_class_{_count}_asian"] = ("buildings", 2, 0.0, 1.5)


def strip_era(name):
    """`name` without its era key, and the key (None for the plain look)."""
    for era in ERAS:
        if name.endswith(f"_{era}"):
            return name[: -len(era) - 1], era
    return name, None


def asset_cfg(name):
    """A sprite's settings: its own, or its plain look's."""
    base, era = strip_era(name)
    # Major cities have no plain (medieval) sprite to process in a full bake.
    if base in MAJOR_CITIES and era in ("industrial", "modern"):
        return ASSETS_CFG["town_center"]
    # Only a Modern player can order a launch. Earlier ages need no launch art.
    if name == "missile_silo_empty_modern":
        return ASSETS_CFG["missile_silo"]
    if name == "missile_rocket_modern":
        return ("ui", 6, 0.0, 0.22)
    return ASSETS_CFG.get(name) or ASSETS_CFG.get(base)


def unit_cfg(name):
    """A unit sheet's settings: its own, or its plain look's."""
    return UNIT_CFG.get(name) or UNIT_CFG.get(strip_era(name)[0])


CITIZEN_KUWAHARA = 3
CITIZEN_SHADOW = 0.26
CITIZEN_GROUND = 0.32

# The selection ring's brightest line sits at 86% of its half-width; this
# margin puts it just outside the ground radius.
RING_MARGIN = 1.25

# Default playback for eight frames (the two-handed axe has its own rate):
# a pickaxe blow 0.73 s, a throw of seed or a saw stroke (push and pull) a
# second, a scythe stroke 0.9 s, a hammer blow 0.8 s and a soldier's blow
# 0.67 s. The walk's stride is drawn for 12 fps (models.Citizen.JOG_GROUND).
ANIM_FPS = {
    "idle": 6.0,
    "walk": 12.0,
    "chop": 12.0,
    "mine": 11.0,
    "sow": 8.0,
    "reap": 9.0,
    "saw": 8.0,
    "hammer": 10.0,
    "row": 10.0,
    "sail": 8.0,
    "fish": 5.0,
    # A soldier's blow: one loop is one strike.
    "attack": 12.0,
}

# Animated units other than citizens (render_all.UNITS), with the citizen's
# sheet layout: Kuwahara radius, ground shadow radius and ground radius in
# tiles (both before the render scale), and per-animation fps overrides.
# Boats get no ground shadow: foam at the water line seats them instead.
UNIT_CFG = {
    "fishing_boat": (3, 0.0, 0.55, {"idle": 4.0}),
    "warship": (3, 0.0, 0.95, {"idle": 4.0}),
    "heavy_warship": (3, 0.0, 1.1, {"idle": 4.0}),
    # On foot, like a citizen: the same filter, shadow and ring.
    "scout": (CITIZEN_KUWAHARA, CITIZEN_SHADOW, CITIZEN_GROUND, None),
    # Soldiers on foot: the citizen's filter, shadow and ring too.
    "infantry": (CITIZEN_KUWAHARA, CITIZEN_SHADOW, CITIZEN_GROUND, None),
    "archer": (CITIZEN_KUWAHARA, CITIZEN_SHADOW, CITIZEN_GROUND, None),
    # Mounted: a horse is about a tile long, so a wider shadow and ring.
    "cavalry": (CITIZEN_KUWAHARA, 0.5, 0.62, None),
    "mounted_archer": (CITIZEN_KUWAHARA, 0.5, 0.62, None),
    # Siege engines: a cart's footprint, and a slow throw then a long wind
    # back (the game holds the last frame until the next shot).
    "catapult": (CITIZEN_KUWAHARA, 0.55, 0.68, {"attack": 9.0, "walk": 10.0}),
    "trebuchet": (CITIZEN_KUWAHARA, 0.8, 0.95, {"attack": 7.0, "walk": 9.0}),
    # The caravan: a mule and its cart, as long as a trebuchet. The walk is
    # drawn for 16 fps (caravan.WALK_FPS: its wheels roll and its hooves
    # stay planted at that ground per cycle); standing, the mule shifts
    # slowly.
    "caravan": (CITIZEN_KUWAHARA, 0.8, 0.95, {"idle": 4.0, "walk": 16.0}),
    # The merchant: on foot, with the citizen's filter, shadow and a ring a
    # little wider for his pack. His walk is a walker's stride, drawn for
    # 16 fps (merchant.WALK_FPS); standing, he shifts slowly under the load.
    "merchant": (CITIZEN_KUWAHARA, CITIZEN_SHADOW, 0.36, {"idle": 4.0, "walk": 16.0}),
    # Era looks take their plain one's settings (`unit_cfg`), except where
    # they are another shape: a tank and an armoured car are longer than a
    # horse, and so is a chariot behind its pair.
    "mounted_archer_ancient": (CITIZEN_KUWAHARA, 0.7, 0.85, None),
    "cavalry_modern": (CITIZEN_KUWAHARA, 0.75, 0.85, None),
    "mounted_archer_modern": (CITIZEN_KUWAHARA, 0.65, 0.75, None),
}
for _role in ("infantry", "cavalry", "archer", "mounted_archer"):
    for _culture in CULTURES:
        UNIT_CFG[f"{_role}_{_culture}"] = UNIT_CFG[_role]
for _key in (
    "infantry_romans", "infantry_greeks", "infantry_japanese", "infantry_spanish",
    "archer_british", "archer_chinese", "archer_russians", "cavalry_french", "warship_koreans",
    "infantry_bersagliere", "infantry_evzone", "archer_legion_gunner",
    "catapult_type63", "trebuchet_k9", "warship_churruca",
):
    UNIT_CFG[_key] = UNIT_CFG[_key.split("_")[0]]
UNIT_CFG["heavy_warship_yamato"] = UNIT_CFG["heavy_warship"]
for _key in ("cavalry_churchill", "cavalry_t34"):
    UNIT_CFG[_key] = UNIT_CFG["cavalry_modern"]
# Aircraft (blender/aircraft.py): nothing on the map stands before one in the
# air, so they have no silhouettes, and the frames of their clips are not
# steps in time. Each also gets the shape of its shadow (`planform`).
AIRCRAFT = ("squadron_industrial", "squadron_modern")
for _name in AIRCRAFT:
    UNIT_CFG[_name] = (3, 0.0, 0.85, None)


OUTLINE = np.array([0.16, 0.11, 0.08])

# The largest texture side WebGL2 is sure to support (its minimum
# MAX_TEXTURE_SIZE). A unit whose sheets would be bigger is resampled to fit,
# and the manifest gives it its own, lower density so it keeps its size on
# screen.
MAX_SHEET = 2048

# Units kept at fewer texture pixels per world pixel than their sheets'
# limit allows, every era's look of the line alike: the heavy warships,
# whose four looks would otherwise weigh as much again as the warship's.
# Written as the unit's own `density` in art.roe, so they keep their size
# on screen.
UNIT_MAX_DENSITY = {"heavy_warship": 1.2}


# -----------------------------------------------------------------------------
# Image helpers (float arrays, premultiplied RGBA in [0, 1])
# -----------------------------------------------------------------------------


def load(path, premultiply=True):
    image = path if isinstance(path, Image.Image) else Image.open(path)
    a = np.asarray(image.convert("RGBA"), dtype=np.float64) / 255.0
    if premultiply:
        a[..., :3] *= a[..., 3:4]
    return a


def shift(arr, dy, dx):
    """Shift an array by (dy, dx), filling with zeros instead of wrapping."""
    out = np.zeros_like(arr)
    h, w = arr.shape[:2]
    ys, yd = (slice(0, h - dy), slice(dy, h)) if dy >= 0 else (slice(-dy, h), slice(0, h + dy))
    xs, xd = (slice(0, w - dx), slice(dx, w)) if dx >= 0 else (slice(-dx, w), slice(0, w + dx))
    out[yd, xd] = arr[ys, xs]
    return out


def bleed(rgb, alpha, iterations=6):
    """Spread colour into fully transparent pixels (alpha stays 0).

    GPUs filter straight-alpha textures by blending RGB with neighbours; if
    transparent pixels are black, every sprite edge gets a dark fringe.
    """
    rgb = rgb.copy()
    known = alpha > 1e-4
    for _ in range(iterations):
        acc = np.zeros_like(rgb)
        count = np.zeros(alpha.shape)
        for dy, dx in ((-1, 0), (1, 0), (0, -1), (0, 1)):
            shifted_known = shift(known, dy, dx)
            acc += shift(rgb, dy, dx) * shifted_known[..., None]
            count += shifted_known
        grow = ~known & (count > 0)
        rgb[grow] = acc[grow] / count[grow][..., None]
        known = known | grow
    return rgb


def finalize(img):
    """Premultiplied RGBA -> straight RGBA with colour bled into transparency.

    Run per frame or per tile, before packing, so colour never bleeds from
    one frame into its neighbour in the sheet.
    """
    out = img.copy()
    alpha = out[..., 3:4]
    out[..., :3] = np.where(alpha > 1e-4, out[..., :3] / np.maximum(alpha, 1e-4), 0.0)
    out[..., :3] = bleed(out[..., :3], out[..., 3])
    return out


def write_png(straight, path):
    """Write a straight-alpha RGBA array (already finalized) to a PNG."""
    img = Image.fromarray((np.clip(straight, 0, 1) * 255 + 0.5).astype(np.uint8))
    os.makedirs(os.path.dirname(path), exist_ok=True)
    img.save(path, optimize=True)


def save(img, path):
    write_png(finalize(img), path)


def luminance(rgb):
    return rgb[..., 0] * 0.299 + rgb[..., 1] * 0.587 + rgb[..., 2] * 0.114


def kuwahara(img, r):
    """Classic 4-quadrant Kuwahara filter: flat painted patches, sharp edges."""
    if r <= 0:
        return img
    h, w, c = img.shape
    lum = luminance(img[..., :3])
    data = np.concatenate([img, lum[..., None], (lum**2)[..., None]], axis=2)
    pad = np.pad(data, ((r, r), (r, r), (0, 0)), mode="edge")
    integral = np.zeros((pad.shape[0] + 1, pad.shape[1] + 1, pad.shape[2]))
    integral[1:, 1:] = pad.cumsum(0).cumsum(1)
    n = (r + 1) ** 2
    best_var = np.full((h, w), np.inf)
    out = np.zeros_like(img)
    for dy in (0, r):
        for dx in (0, r):
            y0, x0 = dy, dx
            y1, x1 = y0 + r + 1, x0 + r + 1
            s = (
                integral[y1 : y1 + h, x1 : x1 + w]
                - integral[y0 : y0 + h, x1 : x1 + w]
                - integral[y1 : y1 + h, x0 : x0 + w]
                + integral[y0 : y0 + h, x0 : x0 + w]
            ) / n
            var = s[..., c + 1] - s[..., c] ** 2
            better = var < best_var
            best_var = np.where(better, var, best_var)
            out = np.where(better[..., None], s[..., :c], out)
    return out


def grade(img, saturation=1.15, warmth=0.03):
    """Lift saturation and push highlights warm, shadows cool."""
    rgb = img[..., :3]
    alpha = img[..., 3:4]
    straight = np.where(alpha > 1e-4, rgb / np.maximum(alpha, 1e-4), 0)
    lum = luminance(straight)[..., None]
    straight = lum + (straight - lum) * saturation
    straight[..., 0] += warmth * lum[..., 0]
    straight[..., 2] -= warmth * lum[..., 0] * 0.5
    straight[..., 2] += warmth * (1 - lum[..., 0]) * 0.6
    out = img.copy()
    out[..., :3] = np.clip(straight, 0, 1) * alpha
    return out


def tint(img, mask, color):
    """Recolour team parts: keep their painted shading, swap the hue."""
    m = mask[..., None]
    alpha = img[..., 3:4]
    straight = np.where(alpha > 1e-4, img[..., :3] / np.maximum(alpha, 1e-4), 0)
    lum = luminance(straight)[..., None]
    # Spread the neutral grey's shading (about 0.45..0.85) around the team
    # colour so folds and shadows survive the recolour.
    shade = np.clip((lum - 0.62) * 1.6 + 1.0, 0.35, 1.3)
    tinted = np.clip(np.array(color) * shade, 0, 1)
    out = img.copy()
    out[..., :3] = (straight * (1 - m) + tinted * m) * alpha
    return out


def team_layer(img, mask):
    """The team layer: the shading `tint` would colour, as grey over
    TEAM_SHADE_MAX, where the mask is (premultiplied)."""
    alpha = img[..., 3:4]
    straight = np.where(alpha > 1e-4, img[..., :3] / np.maximum(alpha, 1e-4), 0)
    lum = luminance(straight)[..., None]
    shade = np.clip((lum - 0.62) * 1.6 + 1.0, 0.35, 1.3) / TEAM_SHADE_MAX
    cover = mask[..., None] * alpha
    out = np.zeros_like(img)
    out[..., :3] = shade * cover
    out[..., 3:4] = cover
    return out


def silhouette(alpha, rim_radius=2):
    """A flat cut-out of `alpha`: a light fill and a dark rim around it
    (premultiplied)."""
    rim = np.clip(dilate(alpha, rim_radius) - alpha, 0, 1)
    fill = alpha * SILHOUETTE_FILL
    a = rim + fill * (1 - rim)
    out = np.zeros(alpha.shape + (4,))
    out[..., :3] = (SILHOUETTE_RIM * rim + 1.0 * fill * (1 - rim))[..., None]
    out[..., 3] = a
    return out


def downsample(img, factor):
    if factor == 1:
        return img
    h, w = img.shape[0] // factor, img.shape[1] // factor
    return img[: h * factor, : w * factor].reshape(h, factor, w, factor, 4).mean(axis=(1, 3))


def resize(img, size):
    """Resample a premultiplied RGBA float image to `size` (width, height)."""
    channels = [
        np.asarray(Image.fromarray(img[..., c].astype(np.float32)).resize(size, Image.LANCZOS))
        for c in range(4)
    ]
    return np.clip(np.stack(channels, axis=-1).astype(np.float64), 0.0, 1.0)


def over(top, bottom):
    a = top[..., 3:4]
    return top + bottom * (1 - a)


def dilate(alpha, radius=1):
    out = alpha.copy()
    for dy in range(-radius, radius + 1):
        for dx in range(-radius, radius + 1):
            out = np.maximum(out, shift(alpha, dy, dx))
    return out


def outline(img, strength=0.55):
    alpha = img[..., 3]
    ring = np.clip(dilate(alpha) - alpha, 0, 1) * strength
    under = np.zeros_like(img)
    under[..., :3] = OUTLINE * ring[..., None]
    under[..., 3] = ring
    return over(img, under)


def shadow(shape, anchor, radius_tiles, density, alpha=0.32):
    """Soft iso ellipse under the anchor (anchor measured from the bottom)."""
    h, w = shape[:2]
    rx = radius_tiles * PX_PER_UNIT * density
    ry = rx * 0.5
    ys, xs = np.mgrid[0:h, 0:w]
    cx, cy = anchor[0], h - anchor[1]
    d = ((xs + 0.5 - cx) / rx) ** 2 + ((ys + 0.5 - cy) / ry) ** 2
    a = np.clip(1.15 - d, 0, 1) ** 1.6 * alpha
    out = np.zeros((h, w, 4))
    out[..., :3] = np.array([0.08, 0.07, 0.1]) * a[..., None]
    out[..., 3] = a
    return out


# Cast shadows: how dark they get at their darkest (kept under half opacity,
# so the client's occlusion test, which wants alpha over 0.5, never takes a
# shadow for the thing casting it), and their colour, the cool blue of a
# shadow lit only by the sky.
SHADOW_STRENGTH = 0.48
SHADOW_COLOR = np.array([0.04, 0.06, 0.1])
# How much darker the ground plane is in full shadow than in sun. The sky
# still lights it there (to about three quarters of full sun, measured on
# the renders), so this is full shadow, and the scale shadows are measured
# against: anything this dark gets the full SHADOW_STRENGTH.
UMBRA = 0.24
# Darkening under this is render noise, not shadow.
SHADOW_FLOOR = 0.012


def cast_shadow(raw_dir, stem, alpha, pad=None, ground=None):
    """The shadow the subject casts on the ground, from its shadow pass
    (`<stem>_shadow.png`: the same render with a white ground plane and its
    pads hidden), as a premultiplied layer at the render's scale. `alpha`
    is the subject's own coverage, and `pad` where its front surface is a
    pad (faded ground cover, from the mask pass), under whose faded edge
    the ground still needs its shadow. None if there is no shadow pass."""
    if ground is None:
        ground = os.path.join(raw_dir, stem + "_shadow.png")
        if not os.path.exists(ground):
            return None
    ground = load(ground, premultiply=False)
    lum = luminance(ground[..., :3])
    # Ground showing (not cut away by a holdout) and not covered by the
    # subject itself.
    plane = ground[..., 3] > 0.99
    pad = np.zeros(alpha.shape, dtype=bool) if pad is None else pad
    free = plane & ((alpha < 0.01) | pad)
    if not free.any():
        return None
    # Most of the ground is in full sun: that is its unshaded brightness.
    lit = max(np.percentile(lum[free], 90), 1e-4)
    dark = np.where(free, np.clip(1.0 - lum / lit, 0.0, 1.0), 0.0)
    # Under the subject's soft edges, carry the shadow in from beside it, so
    # the edge doesn't pick up a halo from the subject's own colours.
    edge = (alpha >= 0.01) & (alpha < 0.99) & ~pad
    dark = np.where(edge, dilate(dark, 2), dark)
    a = np.clip((dark - SHADOW_FLOOR) / (UMBRA - SHADOW_FLOOR), 0.0, 1.0) * SHADOW_STRENGTH
    out = np.zeros(alpha.shape + (4,))
    out[..., :3] = SHADOW_COLOR * a[..., None]
    out[..., 3] = a
    return out


def alpha_bbox(alpha, threshold=0.01):
    ys, xs = np.nonzero(alpha > threshold)
    return xs.min(), ys.min(), xs.max() + 1, ys.max() + 1


# -----------------------------------------------------------------------------
# Pipeline
# -----------------------------------------------------------------------------


def process(raw_dir, stem, ss, density, radius, shadow_r, anchor, team, outline_cut=False, subject=False, cell=None):
    """Finish one render: the photographic render as it is, over the shadow
    it casts on the ground. Returns {layer or None: image} at final scale:
    `base` and `team` for team-coloured art (plus `silhouette` if
    `outline_cut`), or None for plain art. (`radius` and `shadow_r` are
    kept for the callers; the painterly filter and the painted ground
    shadow they set are gone.) With `subject`, also returns the subject's
    own coverage, without its shadow, as `_subject`."""
    if cell is None:
        color_path = os.path.join(raw_dir, stem + ".png")
        mask_path = os.path.join(raw_dir, stem + "_mask.png")
        marks = load(mask_path, premultiply=False) if os.path.exists(mask_path) else None
        ground = None
    else:
        color_path, mask, ground = cell
        marks = load(mask, premultiply=False)
    color = load(color_path)
    # The mask pass: team colour in red (and green), pads in green alone.
    pad = None if marks is None else (marks[..., 1] > 0.5) & (marks[..., 0] < 0.5)
    cast = cast_shadow(raw_dir, stem, color[..., 3], pad, ground)
    # The subject's own extent leaves its pads out, so clicks pick the
    # building and not the ground round it.
    solid = color[..., 3] if pad is None else np.where(pad, 0.0, color[..., 3])
    extra = {"_subject": downsample(np.dstack([color[..., :3], solid]), ss)[..., 3]} if subject else {}
    if not team:
        img = color if cast is None else over(color, cast)
        return {None: downsample(img, ss), **extra}
    # Straight (not premultiplied) so edge pixels keep their full team weight.
    mask = marks[..., 0]
    base = downsample(tint(color, mask, TEAM_NEUTRAL), ss)
    out = {"team": downsample(team_layer(color, mask), ss)}
    if outline_cut:
        out["silhouette"] = silhouette(base[..., 3])
    if cast is not None:
        base = over(base, downsample(cast, ss))
    out["base"] = base
    out.update(extra)
    return out


def _crop_union(union, anchor, margin=2):
    """The crop box `crop` would return for frames whose alpha is `union`."""
    x0, y0, x1, y1 = alpha_bbox(union)
    h, w = union.shape
    x0, y0 = max(0, x0 - margin), max(0, y0 - margin)
    x1, y1 = min(w, x1 + margin), min(h, y1 + margin)
    new_anchor = (round(anchor[0] - x0, 2), round(anchor[1] - (h - y1), 2))
    return (x0, y0, x1, y1), new_anchor


def crop(images, anchor, margin=2):
    """Crop a set of same-size frames to their shared alpha bounds."""
    union = np.zeros(next(iter(images)).shape[:2])
    for img in images:
        union = np.maximum(union, img[..., 3])
    return _crop_union(union, anchor, margin)


def frame_group(name):
    """Sprites that must share one frame: a farm's stages (in a culture and
    an era), which the game swaps in place as its crops grow, and a gun and
    its emplacement alone. Returns the group's key."""
    plain, era = strip_era(name)
    if plain == "anti_air_gun_pit":
        return name.replace("_pit", "")
    if plain == "farm" or plain.startswith("farm_"):
        culture = next((c for c in CULTURES if plain.endswith(f"_{c}")), None)
        key = "farm" if culture is None else f"farm_{culture}"
        return key if era is None else f"{key}_{era}"
    return name


def era_names(meta, animated):
    """The era looks rendered into `meta` whose plain look has settings:
    sprites, or (`animated`) unit and citizen sheets."""
    names = []
    for name, info in meta.items():
        if name.startswith("_") or name == "portraits" or strip_era(name)[1] is None:
            continue
        if ("animations" in info) != animated:
            continue
        known = (name.startswith("citizen_") or unit_cfg(name) is not None) if animated else asset_cfg(name) is not None
        if known:
            names.append(name)
    return sorted(names)


def ron_str(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def main():
    args = sys.argv[1:]
    if not args or (len(args) > 1 and args[1] != "--only"):
        sys.exit(__doc__)
    raw = os.path.abspath(args[0])
    only = set(args[2:]) if len(args) > 1 else None
    with open(os.path.join(raw, "meta.json")) as f:
        meta = json.load(f)
    ss = meta["_config"]["supersample"]
    density = meta["_config"]["density"]
    manifest_sprites = []

    groups = {}
    for name in [*ASSETS_CFG, *era_names(meta, animated=False)]:
        groups.setdefault(frame_group(name), []).append(name)
    for members in groups.values():
        if only is not None and not any(name in only for name in members):
            continue
        # Every sprite of a group is cropped to their shared bounds, so they
        # can stand in for one another in place.
        done = {}
        own = SPRITE_DENSITY.get(strip_era(members[0])[0], density)
        for name in members:
            folder, radius, shadow_r, ground = asset_cfg(name)
            info = meta[name]
            images = process(raw, name, ss, density, radius, shadow_r, info["anchor"], info["team"], subject=True)
            done[name], start = at_density(images, info["anchor"], own / density)
        everything = [img for images in done.values() for layer, img in images.items() if layer != "_subject"]
        box, anchor = crop(everything, start)
        for name in members:
            folder, radius, shadow_r, ground = asset_cfg(name)
            info = meta[name]
            images = done[name]
            subject = images.pop("_subject")
            for layer, img in images.items():
                suffix = f"_{layer}" if layer else ""
                save(img[box[1] : box[3], box[0] : box[2]], os.path.join(ASSETS, "sprites", folder, f"{name}{suffix}.png"))
            path = f"sprites/{folder}/{name}" + ("_{layer}" if info["team"] else "") + ".png"
            size = (box[2] - box[0], box[3] - box[1])
            # The subject's own bounds in the sprite (its shadow left out),
            # from the left and from the bottom like the anchor: what a
            # click picks.
            sx0, sy0, sx1, sy1 = alpha_bbox(subject[box[1] : box[3], box[0] : box[2]], threshold=0.5)
            pick = (sx0, size[1] - sy1, sx1, size[1] - sy0)
            manifest_sprites.append((name, path, size, anchor, ring_width(ground, own), pick, own if own != density else None))
            print(f"[post] {name}: {size[0]}x{size[1]}")

    manifest_sprites += [(f"{name}_{culture}", *rest) for name, *rest in manifest_sprites if name in ONE_LOOK for culture in CULTURES]

    # Earlier siege engines share one crossing clip. Bake it once, independently
    # of their land rigs, and propagate its crop to all of them together.
    afloat = None
    if only is None or "afloat" in only:
        ship = citizen_sheets(raw, "afloat", meta["afloat"], ss, density, 3, 0., .9)
        afloat = ship["animations"]["row"]
        afloat["sheet"] = AFLOAT_SHEET
        afloat.setdefault("density", density)
    animated = list(dict.fromkeys([*UNIT_CFG, *era_names(meta, animated=True)]))
    citizen_looks = [n for n in animated if n.startswith("citizen")]
    if only is not None:
        units = {
            name: citizen_sheets(raw, name, meta[name], ss, density, *unit_cfg(name))
            for name in animated
            if name not in citizen_looks and (name in only or f"units.{name}" in only)
        }
        citizens = {
            name.removeprefix("citizen_"): citizen_sheets(raw, name, meta[name], ss, density)
            for name in [*(f"citizen_{culture}" for culture in CULTURES), *citizen_looks]
            if name in only
        }
        default = citizen_sheets(raw, "citizen", meta["citizen"], ss, density) if "citizen" in only else None
        wanted = {n.split(":", 1)[1] for n in only if n.startswith("portrait:")}
        # A raw folder of only units or buildings has no portraits at all.
        rendered = meta.get("portraits", {}).get("subjects", {})
        subjects = {n: s for n, s in rendered.items() if n in wanted}
        missing = wanted - subjects.keys()
        if missing:
            sys.exit(f"no raw portraits for {sorted(missing)}")
        portraits = portrait_images(raw, {"subjects": subjects}, ss)
        update_manifest(manifest_sprites, units, portraits, citizens, default, afloat)
        if "doodads" in only:
            update_doodads(doodad_atlases(raw, meta))
        return

    manifest_sprites.append(selection_ring(density))
    manifest_sprites.append(selection_square(density))
    citizen = citizen_sheets(raw, "citizen", meta["citizen"], ss, density)
    # Each culture's citizens, and each era's (`citizen_industrial`), keyed
    # by what their name adds to `citizen`.
    variants = {
        key: citizen_sheets(raw, f"citizen_{key}", meta[f"citizen_{key}"], ss, density)
        for key in (*CULTURES, *(n.removeprefix("citizen_") for n in citizen_looks))
        if f"citizen_{key}" in meta
    }
    units = {}
    for name in animated:
        if name not in citizen_looks:
            units[name] = citizen_sheets(raw, name, meta[name], ss, density, *unit_cfg(name))
    for name, look in units.items():
        if uses_transport(name):
            look["animations"]["row"] = afloat
    terrain = terrain_textures()
    doodads = doodad_atlases(raw, meta)
    portraits = portrait_images(raw, meta["portraits"], ss)

    write_manifest(density, manifest_sprites, citizen, variants, units, terrain, doodads, portraits)


def direction_count(info, anim):
    """Headings for one clip. The look stays at `info['directions']`."""
    custom = info.get("animation_directions") or {}
    if anim in custom:
        return int(custom[anim])
    return int(info["directions"])


def fmt_num(n):
    """Compact decimal that keeps a trailing .0: 12 stays 12.0, 2.25 stays 2.25."""
    text = f"{float(n):.6f}".rstrip("0").rstrip(".")
    if "." not in text:
        text += ".0"
    return text


def animation_frames(raw, key, info, anim, count, directions, ss):
    """Yield one pose at a time. Decode each grid only once across its headings."""
    if "grid" not in info:
        for d in range(directions):
            for f in range(count):
                yield d, f, os.path.join(key, f"{anim}_{d}_{f}"), None
        return
    columns, rows = info["grid"]
    batch = columns * rows
    if columns <= 0 or rows <= 0 or directions % batch:
        raise ValueError(f"{key}/{anim}: incomplete heading grid")
    w, h = (n * ss for n in info["size"])
    for start in range(0, directions, batch):
        for f in range(count):
            stem = os.path.join(key, f"{anim}_grid{start}_{f}")
            shadow = info.get("shadow", True) and anim in info.get("grounded", (anim,))
            suffixes = ("", "_mask", "_shadow") if shadow else ("", "_mask")
            with ExitStack() as stack:
                images = [stack.enter_context(Image.open(os.path.join(raw, stem + suffix + ".png")))
                          for suffix in suffixes]
                if any(im.size != (columns*w, rows*h) for im in images):
                    raise ValueError(f"{stem}: grid size does not match meta.json")
                for i in range(batch):
                    x, y = i % columns * w, i // columns * h
                    cell = tuple(im.crop((x, y, x + w, y + h)) for im in images)
                    yield start + i, f, stem, cell if len(cell) == 3 else (*cell, None)


def sheet_grid(frames, directions, extra):
    """Direction-major cells can wrap onto extra rows for longer clips."""
    columns = extra.get("columns", frames)
    if columns < 1 or (frames * directions) % columns:
        raise ValueError("animation must fill whole atlas rows")
    return columns, frames * directions // columns


def citizen_sheets(raw, key, info, ss, density, kuwahara=CITIZEN_KUWAHARA, shadow_r=CITIZEN_SHADOW, ground=CITIZEN_GROUND, fps=None):
    """Pack one citizen look's (or unit's) frames (`raw/<key>/`) into
    per-animation, per-layer sheets named `<key>_<anim>_<layer>.png` (base,
    team and silhouette).

    Frames are cropped before packing. A clip with its own grid
    (such as a 16-direction jog or a wrapped axe swing) does not pull the other
    clips' scale down; if its sheet would pass 2048 px it gets its own
    `density` instead.
    """
    # How much render_all.py shrank the model; the shadow and ring follow.
    ss = info.get("supersample", ss)
    scale = info.get("scale", 1.0)
    outlined = key not in AIRCRAFT
    counts = info["animations"]
    dirs_of = {anim: direction_count(info, anim) for anim in counts}
    crops = {}
    # Keep only the visible part of each finished frame. A dense 16 x 16
    # clip would otherwise retain several GiB of empty render margins.
    frames = {}
    for anim, count in counts.items():
        union = None
        for d, f, stem, cell in animation_frames(raw, key, info, anim, count, dirs_of[anim], ss):
            per = process(raw, stem, ss, density, kuwahara, shadow_r * scale, info["anchor"], True,
                          outline_cut=outlined, cell=cell)
            if union is None:
                union = np.zeros(next(iter(per.values())).shape[:2])
            alpha = np.maximum.reduce([img[..., 3] for img in per.values()])
            np.maximum(union, alpha, out=union)
            x0, y0, x1, y1 = alpha_bbox(alpha, threshold=0)
            frames[anim, d, f] = (x0, y0, {
                layer: img[y0:y1, x0:x1].copy() for layer, img in per.items()
            })
        crops[anim] = _crop_union(union, info["anchor"])
        del union
    # Preserve the common scale of the normal one-row-per-heading clips.
    extras = info.get("animation_extra") or {}
    fit = 1.0
    for anim, count in counts.items():
        if dirs_of[anim] != info["directions"] or "columns" in extras.get(anim, {}):
            continue
        (x0, y0, x1, y1), _ = crops[anim]
        fit = min(fit, MAX_SHEET / ((x1 - x0) * count), MAX_SHEET / ((y1 - y0) * dirs_of[anim]))
    cap = UNIT_MAX_DENSITY.get(strip_era(key)[0])
    if cap is not None:
        fit = min(fit, cap / density)
    sheets = {}
    own = []
    for anim, count in counts.items():
        box, anchor = crops[anim]
        cw, ch = box[2] - box[0], box[3] - box[1]
        dirs = dirs_of[anim]
        extra = extras.get(anim, {})
        columns, rows = sheet_grid(count, dirs, extra)
        anim_fit = min(fit, MAX_SHEET / (cw * columns), MAX_SHEET / (ch * rows))
        fw = cw if anim_fit == 1.0 else max(1, int(cw * anim_fit))
        fh = ch if anim_fit == 1.0 else max(1, int(ch * anim_fit))
        rate = float(extra.get("fps", (fps or {}).get(anim, ANIM_FPS.get(anim, 10.0))))
        # These rates describe an eight-pose cycle. Denser sampling must
        # leave the swing, work rhythm and wheel speed unchanged. Explicit
        # timings (e.g. the long woodcutting sequence) take precedence.
        if (anim in ("walk", "attack", "chop", "mine", "sow", "reap", "saw", "hammer")
                and info.get("grid") and "fps" not in extra):
            rate *= count / 8
        for layer in ("base", "team", "silhouette") if outlined and anim != "fall" else ("base", "team"):
            sheet = np.zeros((fh * rows, fw * columns, 4))
            for d in range(dirs):
                for f in range(count):
                    x, y, layers = frames[anim, d, f]
                    tile = layers.pop(layer)
                    # The shared crop can trim faint pixels at its edges.
                    dx, dy = x - box[0], y - box[1]
                    left, top = max(0, dx), max(0, dy)
                    right, bottom = min(cw, dx + tile.shape[1]), min(ch, dy + tile.shape[0])
                    img = np.zeros((ch, cw, 4))
                    img[top:bottom, left:right] = tile[top - dy : bottom - dy, left - dx : right - dx]
                    if anim_fit < 1.0:
                        img = resize(img, (fw, fh))
                    row, col = divmod(d * count + f, columns)
                    sheet[row * fh : (row + 1) * fh, col * fw : (col + 1) * fw] = finalize(img)
            write_png(sheet, os.path.join(ASSETS, "sprites", "units", f"{key}_{anim}_{layer}.png"))
            del sheet
        entry = {
            "frames": count,
            "fps": rate,
            "frame": (fw, fh),
            "anchor": (anchor[0] * fw / cw, anchor[1] * fh / ch),
        }
        if dirs != info["directions"]:
            entry["directions"] = dirs
        if columns != count:
            entry["columns"] = columns
        if "stride" in extra:
            entry["stride"] = float(extra["stride"])
        if extra.get("rolling"):
            entry["rolling"] = True
        if anim_fit < fit - 1e-4:
            entry["density"] = density * anim_fit
            own.append(anim)
        sheets[anim] = entry
    frames_note = ", ".join(f"{anim} {s['frame'][0]}x{s['frame'][1]}" for anim, s in sheets.items())
    note = f" (shrunk to {fit:.3f} to fit {MAX_SHEET} px sheets)" if fit < 1.0 else ""
    if own:
        note += f"; {', '.join(own)} packed on its own density"
    print(f"[post] {key}: {frames_note}{note}")
    unit = {
        "sheet": f"sprites/units/{key}_{{anim}}_{{layer}}.png",
        "footprint": ring_width(ground * scale, density * fit),
        "directions": info["directions"],
        "animations": sheets,
    }
    if fit < 1.0:
        unit["density"] = density * fit
    if not outlined:
        unit["silhouette"] = False
        planform(raw, key)
    return unit


def planform(raw, key, px=160):
    """The shape of an aircraft's shadow, soft at its edge, nose to the right:
    `sprites/aircraft/<key>_shadow.png`."""
    alpha = load(os.path.join(raw, key, "planform.png"))[..., 3]
    soft = blur(np.repeat(alpha[..., None], 4, axis=2), 5)
    img = resize(soft, (px, px))
    img[..., :3] = 0.0
    save(img, os.path.join(ASSETS, "sprites", "aircraft", f"{key}_shadow.png"))


def ring_width(ground_tiles, density):
    """Selection ring width in texture pixels for a ground radius in tiles."""
    return 2 * ground_tiles * PX_PER_UNIT * density * RING_MARGIN


def selection_ring(density):
    """White 2:1 ground ellipse ring with a soft painted edge; tinted in-game."""
    w, h = 64 * density, 32 * density
    ys, xs = np.mgrid[0:h, 0:w]
    d = np.sqrt(((xs + 0.5 - w / 2) / (w / 2 - 2)) ** 2 + ((ys + 0.5 - h / 2) / (h / 2 - 2)) ** 2)
    a = np.clip(1 - np.abs(d - 0.86) / 0.11, 0, 1) ** 1.3
    img = np.zeros((h, w, 4))
    img[..., :3] = a[..., None]
    img[..., 3] = a
    save(img, os.path.join(ASSETS, "sprites", "ui", "selection_ring.png"))
    return ("selection_ring", "sprites/ui/selection_ring.png", (w, h), (w / 2, h / 2), float(w))


def selection_square(density):
    """White 2:1 ground diamond ring (a square on the map's grid) with the
    same soft painted edge as the round one; tinted in-game. The line runs
    at 0.9 of the half-diagonal, so the client can size it to a building's
    footprint."""
    w, h = 64 * density, 32 * density
    ys, xs = np.mgrid[0:h, 0:w]
    d = np.abs((xs + 0.5 - w / 2) / (w / 2 - 2)) + np.abs((ys + 0.5 - h / 2) / (h / 2 - 2))
    a = np.clip(1 - np.abs(d - SQUARE_LINE) / 0.07, 0, 1) ** 1.3
    img = np.zeros((h, w, 4))
    img[..., :3] = a[..., None]
    img[..., 3] = a
    save(img, os.path.join(ASSETS, "sprites", "ui", "selection_square.png"))
    return ("selection_square", "sprites/ui/selection_square.png", (w, h), (w / 2, h / 2), float(w))


# Where the square selection ring's line runs, as a share of its sprite's
# half-width. The client sizes the sprite by it (`render::SQUARE_RING_LINE`).
SQUARE_LINE = 0.9


# -----------------------------------------------------------------------------
# Terrain
# -----------------------------------------------------------------------------

TERRAIN_TILES = 12  # terrain textures repeat every 12 tiles
TEXELS_PER_TILE = 120
# Sizes below are in texels, tuned at 80 texels per tile and scaled by this,
# so the painted look stays the same if the density changes.
TERRAIN_SCALE = TEXELS_PER_TILE / 80.0


def tileable_noise(n, beta, rng):
    """Periodic fractal noise via spectral synthesis (wraps seamlessly)."""
    white = rng.standard_normal((n, n))
    freq = np.fft.fftfreq(n)
    k = np.sqrt(freq[None, :] ** 2 + freq[:, None] ** 2)
    k[0, 0] = 1.0
    spectrum = np.fft.fft2(white) / k**beta
    spectrum[0, 0] = 0
    field = np.real(np.fft.ifft2(spectrum))
    field -= field.min()
    return field / field.max()


def band_noise(n, rng, shortest, longest):
    """Periodic noise with features between `shortest` and `longest` texels
    across, and nothing broader, so patches don't line up into a visible
    repeat."""
    white = rng.standard_normal((n, n))
    freq = np.fft.fftfreq(n)
    k = np.sqrt(freq[None, :] ** 2 + freq[:, None] ** 2)
    lo, hi = 1.0 / longest, 1.0 / shortest
    # Soft-edged band: no ringing from a hard cut-off.
    band = np.clip((k - lo) / (0.3 * lo), 0, 1) * np.clip((hi - k) / (0.3 * hi), 0, 1)
    field = np.real(np.fft.ifft2(np.fft.fft2(white) * band))
    field -= field.min()
    return field / field.max()


def stroke_noise(n, rng, angle, length=9):
    """Noise smeared along one direction, like short brush strokes."""
    base = tileable_noise(n, 0.9, rng)
    dx, dy = math.cos(angle), math.sin(angle)
    steps = int(round(length * TERRAIN_SCALE))
    acc = np.zeros_like(base)
    for i in range(-steps, steps + 1):
        acc += np.roll(np.roll(base, int(round(i * dy)), 0), int(round(i * dx)), 1)
    acc -= acc.min()
    return acc / acc.max()


def palette_map(v, stops):
    """Map v in [0, 1] through colour stops [(pos, (r, g, b)), ...]."""
    out = np.zeros(v.shape + (3,))
    for (p0, c0), (p1, c1) in zip(stops, stops[1:]):
        t = np.clip((v - p0) / (p1 - p0), 0, 1)[..., None]
        sel = ((v >= p0) & (v <= p1))[..., None]
        out = np.where(sel, np.array(c0) * (1 - t) + np.array(c1) * t, out)
    return out


def smoothstep(e0, e1, x):
    t = np.clip((x - e0) / (e1 - e0), 0, 1)
    return t * t * (3 - 2 * t)


def soft_disc(radius, squash=1.0, soft=0.8):
    """Anti-aliased disc (or ellipse, `squash` < 1 flattens it) as alpha."""
    k = int(math.ceil(radius + 2 * soft))
    yy, xx = np.mgrid[-k : k + 1, -k : k + 1].astype(float)
    d = np.sqrt(xx**2 + (yy / squash) ** 2)
    return np.clip((radius - d) / soft + 0.5, 0, 1)


def gaussian_dot(radius, dy=0.0, dx=0.0):
    k = int(math.ceil(radius * 2.5 + max(abs(dy), abs(dx))))
    yy, xx = np.mgrid[-k : k + 1, -k : k + 1].astype(float)
    return np.exp(-((xx - dx) ** 2 + (yy - dy) ** 2) / (2 * radius**2))


def stamp(field, ys, xs, kernel):
    """Add `kernel` centred on every (y, x), wrapping round the edges, so
    stamped detail stays seamless."""
    n0, n1 = field.shape
    k0, k1 = kernel.shape[0] // 2, kernel.shape[1] // 2
    for dy in range(-k0, k0 + 1):
        for dx in range(-k1, k1 + 1):
            v = kernel[dy + k0, dx + k1]
            if v > 1e-3:
                np.add.at(field, ((ys + dy) % n0, (xs + dx) % n1), v)
    return field


def dab(rgb, y, x, alpha, color):
    """Paint one soft dab of `color` (alpha kernel) at (y, x), wrapping."""
    n0, n1 = rgb.shape[:2]
    k0, k1 = alpha.shape[0] // 2, alpha.shape[1] // 2
    iy = (np.arange(-k0, k0 + 1) + y) % n0
    ix = (np.arange(-k1, k1 + 1) + x) % n1
    idx = np.ix_(iy, ix)
    a = alpha[..., None]
    rgb[idx] = rgb[idx] * (1 - a) + np.asarray(color) * a


def scatter(n, rng, clusters, per_cluster, spread, singles=0):
    """Wrapped positions: loose clusters plus scattered singles."""
    cy, cx = rng.integers(0, n, clusters), rng.integers(0, n, clusters)
    counts = rng.integers(per_cluster[0], per_cluster[1] + 1, clusters)
    ys = np.concatenate([np.repeat(cy, counts) + rng.normal(0, spread, counts.sum()), rng.integers(0, n, singles)])
    xs = np.concatenate([np.repeat(cx, counts) + rng.normal(0, spread, counts.sum()), rng.integers(0, n, singles)])
    return np.round(ys).astype(int) % n, np.round(xs).astype(int) % n


def paint_tileable(rgb, saturation=1.0):
    """The finished texture, opaque. (It used to run a paint filter; the
    terrain is photographic now, so detail stays as generated.)"""
    n = rgb.shape[0]
    return np.concatenate([np.clip(rgb, 0, 1), np.ones((n, n, 1))], axis=2)


def blades(n, rng):
    """Grass blades: many short strokes at a spread of angles, finer than a
    texel or two, so close up the ground reads as a lawn of blades."""
    acc = np.zeros((n, n))
    for angle in (-75, -60, -100, -50, -115):
        acc += stroke_noise(n, rng, math.radians(angle), length=2.2) ** 2
    fine = rng.random((n, n))
    acc = acc / acc.max()
    return np.clip(0.75 * acc + 0.25 * fine, 0, 1)


def grass_ground(rng, palette, lush=(0.1, 0.22, 0.1), dry=(0.55, 0.5, 0.3)):
    """Grassland: blades over broad and middling variation, lusher and
    drier patches a tile or two across, and specks of bare earth."""
    n = TERRAIN_TILES * TEXELS_PER_TILE
    s, tile = TERRAIN_SCALE, TEXELS_PER_TILE
    big = tileable_noise(n, 2.4, rng)
    mid = tileable_noise(n, 1.6, rng)
    v = 0.2 * big + 0.25 * mid + 0.55 * blades(n, rng)
    v = np.clip((v - 0.08) / 0.84, 0, 1)
    rgb = palette_map(v, palette)
    wet = smoothstep(0.5, 0.8, band_noise(n, rng, 0.8 * tile, 3.0 * tile))[..., None]
    rgb = rgb * (1 - 0.22 * wet) + np.array(lush) * 0.22 * wet
    parched = smoothstep(0.66, 0.86, band_noise(n, rng, 0.5 * tile, 2.0 * tile))[..., None]
    rgb = rgb * (1 - 0.28 * parched) + np.array(dry) * 0.28 * parched
    # Bare earth and small stones, here and there.
    img = rgb.copy()
    ys, xs = scatter(n, rng, clusters=80, per_cluster=(2, 6), spread=0.2 * tile, singles=300)
    for y, x in zip(ys, xs):
        r = rng.uniform(0.6, 1.6) * s
        dab(img, y, x, 0.55 * soft_disc(r, squash=rng.uniform(0.5, 0.9)), (0.3, 0.24, 0.16))
    return paint_tileable(img)


TEMPERATE_GRASS = [
    (0.0, (0.07, 0.12, 0.04)),
    (0.35, (0.15, 0.25, 0.07)),
    (0.65, (0.24, 0.35, 0.11)),
    (0.88, (0.34, 0.43, 0.16)),
    (1.0, (0.45, 0.5, 0.24)),
]


def snow_ground(rng):
    """Drift relief, snow cover and straw grain for land.wesl, in RGB.

    Each field wraps at the tile boundary, including the displacement and
    the derivatives. The shader sets the snow line at world scale so the
    bare patches do not repeat every twelve tiles.
    """
    n = TERRAIN_TILES * 64
    freq = np.fft.fftfreq(n) * n / TERRAIN_TILES

    def normalize(a):
        return (a - a.mean()) / a.std()

    def noise(along, across, angle=-0.68):
        # Directional band-pass noise, measured in tiles along/across the wind.
        u = freq[None, :] * math.cos(angle) + freq[:, None] * math.sin(angle)
        v = freq[:, None] * math.cos(angle) - freq[None, :] * math.sin(angle)
        r2 = (u * along) ** 2 + (v * across) ** 2
        band = (1 - np.exp(-8 * r2)) * np.exp(-0.85 * r2)
        spectrum = np.fft.fft2(rng.standard_normal((n, n)))
        return normalize(np.fft.ifft2(spectrum * band).real)

    def warp(field, x, y):
        i, j = np.floor(x).astype(int), np.floor(y).astype(int)
        tx, ty = x - i, y - j
        i0, i1 = i % n, (i + 1) % n
        j0, j1 = j % n, (j + 1) % n
        top = (1 - tx) * field[j0, i0] + tx * field[j0, i1]
        bottom = (1 - tx) * field[j1, i0] + tx * field[j1, i1]
        return (1 - ty) * top + ty * bottom

    y, x = np.indices((n, n))
    dx = 21 * noise(5.2, 3.6) + 4 * noise(1.3, 0.9)
    dy = 20 * noise(6, 3.5) + 3.9 * noise(1.5, 0.96)
    bank = warp(noise(6.2, 3.9), x + dx, y + dy)
    combs = warp(noise(2.8, 0.87), x + dx, y + dy)
    ridge = normalize(0.9 * bank + 0.19 * combs)
    height = 0.64 * ridge + 0.34 * np.tanh((ridge - 0.49) * 2.7)
    slope = normalize(
        np.roll(height, 1, 0) - np.roll(height, -1, 0)
        + 0.82 * (np.roll(height, 1, 1) - np.roll(height, -1, 1))
    )
    drift = warp(noise(1.17, 0.21), x + 10 * noise(3.2, 1.3), y + 7 * noise(4, 1.46))
    grain = noise(0.14, 0.087)
    rough = noise(0.55, 0.29)
    fine = noise(0.059, 0.049)
    ripples = warp(noise(0.81, 0.12), x + 0.21 * dx, y + 0.21 * dy)
    facet = normalize(
        0.38 * bank + 0.11 * combs + 0.22 * slope + 0.09 * drift
        + 0.039 * ripples + 0.083 * grain + 0.043 * fine
    )
    cover = normalize(0.70 * bank + 0.44 * noise(4.5, 3.5) + 0.17 * rough + 0.1 * grain + 0.074 * fine)
    straw = normalize(
        0.43 * noise(0.63, 0.42) + 0.57 * grain + 0.37 * fine + 0.21 * noise(0.35, 0.07, 1.2)
    )
    linear = np.clip(0.5 + np.stack((facet * 0.148, cover * 0.165, straw * 0.191), axis=-1), 0, 1)
    # The land sampler decodes sRGB into the original linear values.
    return np.where(linear < 0.0031308, 12.92 * linear, 1.055 * linear ** (1 / 2.4) - 0.055)


def frozen_shore(rng):
    """A winter shore: cold grey-brown gravel and sand, frosted."""
    n = TERRAIN_TILES * TEXELS_PER_TILE
    base = sand_texture(rng)[..., :3]
    lum = base.mean(axis=2, keepdims=True)
    cold = lum * np.array([0.82, 0.84, 0.9]) * 0.9
    frost = smoothstep(0.45, 0.7, tileable_noise(n, 1.4, rng))[..., None]
    rgb = cold * (1 - 0.45 * frost) + np.array([0.82, 0.85, 0.9]) * 0.45 * frost
    return paint_tileable(rgb)


def desert_ground(rng):
    """Desert: wind-rippled sand in warm ochres, darker where the ground is
    firmer, with sparse dry scrub and stones."""
    n = TERRAIN_TILES * TEXELS_PER_TILE
    s, tile = TERRAIN_SCALE, TEXELS_PER_TILE
    big = tileable_noise(n, 2.3, rng)
    grain = rng.random((n, n))
    yy, xx = np.mgrid[0:n, 0:n] / n
    wobble = tileable_noise(n, 2.2, rng) - 0.5
    phase = 9 * xx + 26 * yy + 4.0 * wobble
    f = phase % 1.0
    ripple = np.where(f < 0.75, f / 0.75, (1.0 - f) / 0.25)
    where = 0.3 + 0.7 * smoothstep(0.3, 0.7, band_noise(n, rng, 1.0 * tile, 4.0 * tile))
    v = np.clip(0.55 * big + 0.15 * grain + 0.3 * where * ripple, 0, 1)
    rgb = palette_map(
        v,
        [(0.0, (0.5, 0.36, 0.2)), (0.4, (0.66, 0.5, 0.3)), (0.75, (0.77, 0.62, 0.4)), (1.0, (0.86, 0.74, 0.52))],
    )
    firm = smoothstep(0.6, 0.85, band_noise(n, rng, 0.6 * tile, 2.5 * tile))[..., None]
    rgb = rgb * (1 - 0.2 * firm) + np.array([0.45, 0.33, 0.21]) * 0.2 * firm
    img = rgb.copy()
    # Dry scrub: small dark olive tufts with a shadow.
    ys, xs = scatter(n, rng, clusters=40, per_cluster=(2, 5), spread=0.3 * tile, singles=90)
    for y, x in zip(ys, xs):
        r = rng.uniform(1.2, 2.8) * s
        dab(img, y, x, 0.35 * gaussian_dot(r, dy=0.7 * r, dx=0.5 * r), (0.3, 0.2, 0.1))
        dab(img, y, x, 0.8 * soft_disc(r, squash=0.7), np.array((0.33, 0.3, 0.16)) * rng.uniform(0.8, 1.15))
    ys, xs = scatter(n, rng, clusters=30, per_cluster=(2, 5), spread=0.15 * tile, singles=150)
    for y, x in zip(ys, xs):
        r = rng.uniform(0.6, 1.5) * s
        dab(img, y, x, soft_disc(r, squash=0.7), np.array((0.5, 0.42, 0.33)) * rng.uniform(0.8, 1.1))
    return paint_tileable(img)


def desert_shore(rng):
    """Pale sand where desert meets the water."""
    base = sand_texture(rng)[..., :3]
    return paint_tileable(np.clip(base * np.array([1.06, 1.0, 0.9]) + 0.03, 0, 1))


def grass_texture(rng):
    """Meadow grass: brushy tonal variation, darker lush patches and lighter
    dry ones, tufts with a shaded foot and lit tips, and clusters of small
    wildflowers painted on top."""
    n = TERRAIN_TILES * TEXELS_PER_TILE
    s, tile = TERRAIN_SCALE, TEXELS_PER_TILE
    big = tileable_noise(n, 2.4, rng)
    mid = tileable_noise(n, 1.6, rng)
    strokes = stroke_noise(n, rng, math.radians(-30))
    # Broad light and dark patches would repeat visibly every TERRAIN_TILES
    # tiles; the client adds those as a non-repeating tint instead, so the
    # texture keeps patches of a tile or two and finer detail.
    v = 0.22 * big + 0.42 * mid + 0.36 * strokes

    # Tufts: a dark foot and a lit top per clump, clustered in places.
    ys, xs = scatter(n, rng, clusters=220, per_cluster=(3, 8), spread=0.25 * tile, singles=800)
    dark = stamp(np.zeros((n, n)), ys, xs, gaussian_dot(2.6 * s, dy=1.5 * s))
    lit = stamp(np.zeros((n, n)), ys, xs, gaussian_dot(1.7 * s, dy=-1.2 * s))
    v = v - 0.17 * np.clip(dark, 0, 1.0) + 0.22 * np.clip(lit, 0, 1.0)
    v = np.clip((v - 0.02) / 0.98, 0, 1)
    rgb = palette_map(
        v,
        [
            (0.0, (0.16, 0.29, 0.13)),
            (0.3, (0.25, 0.43, 0.18)),
            (0.55, (0.37, 0.55, 0.22)),
            (0.78, (0.5, 0.62, 0.27)),
            (1.0, (0.64, 0.67, 0.36)),
        ],
    )
    # Darker, lusher patches and dry, yellowed ones, a tile or two across.
    lush = smoothstep(0.5, 0.8, band_noise(n, rng, 0.8 * tile, 3.0 * tile))[..., None]
    rgb = rgb * (1 - 0.18 * lush) + np.array([0.1, 0.22, 0.1]) * 0.18 * lush
    dry = smoothstep(0.66, 0.86, band_noise(n, rng, 0.5 * tile, 2.0 * tile))[..., None]
    rgb = rgb * (1 - 0.3 * dry) + np.array([0.62, 0.58, 0.32]) * 0.3 * dry
    painted = paint_tileable(rgb, saturation=1.08)

    # Wildflowers after the paint filter, so they stay crisp: four petals
    # round a centre, with a soft shadow, in single-colour clusters.
    img = painted[..., :3].copy()
    petal_r, petal_off = 1.25 * s, 1.5 * s
    k = int(math.ceil(petal_off + petal_r + 2))
    petals = np.zeros((2 * k + 1, 2 * k + 1))
    disc = soft_disc(petal_r)
    d = disc.shape[0] // 2
    for oy, ox in ((-1, 0), (1, 0), (0, -1), (0, 1)):
        cy, cx = k + int(round(oy * petal_off)), k + int(round(ox * petal_off))
        petals[cy - d : cy + d + 1, cx - d : cx + d + 1] = np.maximum(
            petals[cy - d : cy + d + 1, cx - d : cx + d + 1], disc
        )
    shade = 0.35 * gaussian_dot(2.2 * s, dy=1.2 * s, dx=0.6 * s)
    centre = soft_disc(0.85 * s)
    colours = (
        ((0.97, 0.96, 0.9), (0.96, 0.82, 0.3), 14),  # daisies
        ((0.98, 0.86, 0.3), (0.84, 0.6, 0.18), 12),  # buttercups
        ((0.74, 0.55, 0.88), (0.98, 0.9, 0.5), 6),  # violets
        ((0.96, 0.62, 0.72), (0.98, 0.9, 0.55), 5),  # pinks
        ((0.56, 0.7, 0.96), (0.98, 0.94, 0.7), 4),  # cornflowers
    )
    for petal, middle, clusters in colours:
        ys, xs = scatter(n, rng, clusters=clusters, per_cluster=(4, 9), spread=0.14 * tile, singles=clusters // 4)
        for y, x in zip(ys, xs):
            dab(img, y, x, shade, (0.1, 0.2, 0.08))
            dab(img, y, x, petals, petal)
            dab(img, y, x, centre, middle)
    painted[..., :3] = img
    return painted


def sand_texture(rng):
    """Beach sand: warm tans, wind ripples that come and go, and pebbles
    and shell bits with a lit top and a soft shadow."""
    n = TERRAIN_TILES * TEXELS_PER_TILE
    s, tile = TERRAIN_SCALE, TEXELS_PER_TILE
    big = tileable_noise(n, 2.2, rng)
    strokes = stroke_noise(n, rng, math.radians(-20))
    v = 0.6 * big + 0.4 * strokes

    # Ripples: periodic wave trains (whole cycles across the texture, so they
    # wrap), wobbled by noise. A gentle lit rise and a short shaded drop.
    yy, xx = np.mgrid[0:n, 0:n] / n
    wobble = tileable_noise(n, 2.2, rng) - 0.5
    phase = 12 * xx + 34 * yy + 3.0 * wobble  # about 0.33 tiles crest to crest
    f = phase % 1.0
    ripple = np.where(f < 0.7, f / 0.7, (1.0 - f) / 0.3)  # height, 0..1
    light = np.where(f < 0.7, 0.45, -1.0)  # facing the light, or away
    light = light * smoothstep(0.0, 0.12, f) * smoothstep(0.0, 0.12, 1.0 - f) + 0.3 * (ripple - 0.5)
    where = 0.25 + 0.75 * smoothstep(0.35, 0.7, band_noise(n, rng, 1.0 * tile, 4.0 * tile))
    v = np.clip(v + 0.11 * where * light, 0, 1)
    rgb = palette_map(
        v,
        [
            (0.0, (0.6, 0.5, 0.33)),
            (0.42, (0.75, 0.65, 0.44)),
            (0.78, (0.85, 0.77, 0.56)),
            (1.0, (0.92, 0.86, 0.68)),
        ],
    )
    painted = paint_tileable(rgb, saturation=1.02)

    # Pebbles after the paint filter so they keep a clear shape.
    img = painted[..., :3].copy()
    stones = (
        (0.5, 0.47, 0.43),
        (0.42, 0.4, 0.38),
        (0.6, 0.55, 0.47),
        (0.55, 0.42, 0.32),
        (0.7, 0.67, 0.6),
    )
    ys, xs = scatter(n, rng, clusters=60, per_cluster=(3, 8), spread=0.15 * tile, singles=500)
    for y, x in zip(ys, xs):
        r = rng.uniform(1.0, 2.6) * s
        squash = rng.uniform(0.55, 0.9)
        dab(img, y, x, 0.4 * gaussian_dot(r * 0.9, dy=0.6 * r, dx=0.3 * r), (0.4, 0.31, 0.2))
        if rng.random() < 0.12:
            color = (0.96, 0.93, 0.86)  # shell fragment
        else:
            color = np.array(stones[rng.integers(len(stones))]) * rng.uniform(0.9, 1.1)
        dab(img, y, x, soft_disc(r, squash=squash), color)
        hy, hx = y - int(round(0.3 * r * squash)), x - int(round(0.25 * r))
        dab(img, hy, hx, 0.45 * soft_disc(0.45 * r, squash=squash), np.minimum(np.array(color) * 1.3 + 0.08, 1))
    painted[..., :3] = img
    return painted


def water_texture(rng):
    """Seamless linear data, not albedo. RG are slopes of the wind-driven
    surface, B is a caustic, A is the density of churned foam. The shader
    crosses two swells and drifts the smaller capillary waves separately."""
    n = 384
    # Each frequency is a whole number of wind waves across the repeating
    # tile. A broad directional spread breaks long crests into short facets.
    k = np.fft.fftfreq(n) * n
    spectrum = np.fft.fft2(rng.standard_normal((n, n)))
    wave = np.hypot(k[None, :] * 2.5, k[:, None])
    envelope = np.exp(-0.5 * ((wave - 21.) / 9.) ** 2)
    envelope += 0.15 * np.exp(-0.5 * ((wave - 44.) / 14.) ** 2)
    sea = np.fft.ifft2(spectrum * envelope).real

    def slope(field, axis):
        delta = np.roll(field, -1, axis) - np.roll(field, 1, axis)
        return delta / delta.std()

    # Trace sunlight through a periodic surface into a shallow pool.
    # Count rays per texel, then soften the concentrated ridges over one
    # pixel. Oversampling avoids pinholes where the rays spread apart.
    size = 4 * n
    swell = band_noise(size, rng, size / 20, size / 6)
    y, x = np.indices((size, size))
    xx = np.floor(x / 4 - 5.2 * slope(swell, 1)).astype(int) % n
    yy = np.floor(y / 4 - 5.2 * slope(swell, 0)).astype(int) % n
    light = np.bincount((yy * n + xx).ravel(), minlength=n*n).reshape(n, n) / 16.
    for axis in (0, 1):
        light = 0.6 * light + 0.2 * (np.roll(light, 1, axis) + np.roll(light, -1, axis))
    caustic = 1 - np.exp(-0.52 * np.maximum(light - 0.63, 0))
    bubbles = band_noise(n, rng, 3, 15)
    holes = band_noise(n, rng, 12, 52)
    foam = 0.52 * holes + 0.34 * bubbles + 0.14 * tileable_noise(n, 1.2, rng)
    return np.stack((0.5 + 0.16 * slope(sea, 1), 0.5 + 0.16 * slope(sea, 0),
                     caustic, 0.5 + 1.9 * (foam - foam.mean())), axis=-1)


# Terrain layers, in manifest order. Each gets its own atlas with the same layout.
# The biome variants (`<layer>_<biome>`) are drawn by the client where
# the map's biome calls for them; water has no variant (the client tints it).
TERRAIN_LAYERS = ("grass", "sand", "water", "grass_winter", "sand_winter", "grass_desert", "sand_desert")


def terrain_textures():
    """Seamless square textures, one per terrain layer.

    The client maps them straight onto its terrain mesh in grid space (one
    texture repeat every TERRAIN_TILES tiles), so no diamond atlas is needed
    and neighbouring tiles share vertices with no seams.
    """
    # Separate generators, so adding layers never changes the others.
    textures = {
        "grass": grass_ground(np.random.default_rng(20261130), TEMPERATE_GRASS),
        "sand": sand_texture(np.random.default_rng(20261201)),
        "water": water_texture(np.random.default_rng(20261202)),
        "grass_winter": snow_ground(np.random.default_rng(910024)),
        "sand_winter": frozen_shore(np.random.default_rng(20261204)),
        "grass_desert": desert_ground(np.random.default_rng(20261205)),
        "sand_desert": desert_shore(np.random.default_rng(20261206)),
    }
    for name in TERRAIN_LAYERS:
        write_png(textures[name], os.path.join(ASSETS, "sprites", "terrain", f"{name}.png"))
    print(f"[post] terrain: {', '.join(TERRAIN_LAYERS)}; repeats every {TERRAIN_TILES} tiles")
    return {"tiles": TERRAIN_TILES}


# -----------------------------------------------------------------------------
# Ground details (blender/doodads.py)
# -----------------------------------------------------------------------------

# Small, low things the game scatters over the land and draws flat on the
# ground: one atlas per biome, in manifest order.
DOODAD_BIOMES = ("temperate", "winter", "desert")
# Their cast shadows are fainter than a building's (at most this much of
# SHADOW_STRENGTH) and softened a little, as small things' shadows are on
# uneven ground.
DOODAD_SHADOW = 0.75
DOODAD_SHADOW_BLUR = 2  # render pixels
# Transparent pixels round each item inside its rect, and bled colour round
# each rect, so linear filtering never reaches a neighbour.
DOODAD_MARGIN = 2
DOODAD_GUTTER = 2
DOODAD_MAX_ATLAS = 1024


def blur(img, radius):
    """A soft box blur (two passes) of a premultiplied image."""
    out = img
    for _ in range(2):
        acc = np.zeros_like(out)
        for dy in range(-radius, radius + 1):
            for dx in range(-radius, radius + 1):
                acc += shift(out, dy, dx)
        out = acc / (2 * radius + 1) ** 2
    return out


def pack_shelves(sizes, gap):
    """Places for rects of `sizes` [(w, h)], `gap` apart, in rows on the
    narrowest power-of-two width no less than the height they need.
    Returns (positions [(x, y)] in the input order, (width, height))."""
    order = sorted(range(len(sizes)), key=lambda i: (-sizes[i][1], -sizes[i][0], i))
    width = 64
    while True:
        places, x, y, row = {}, gap, gap, 0
        for i in order:
            w, h = sizes[i]
            if x + w + gap > width:
                x, y, row = gap, y + row + gap, 0
            places[i] = (x, y)
            x += w + gap
            row = max(row, h)
        height = y + row + gap
        height += -height % 4
        if height <= width or width >= DOODAD_MAX_ATLAS:
            break
        width *= 2
    if width > DOODAD_MAX_ATLAS or height > DOODAD_MAX_ATLAS or any(sizes[i][0] + 2 * gap > width for i in order):
        sys.exit(f"doodads don't fit in {DOODAD_MAX_ATLAS} px")
    return [places[i] for i in range(len(sizes))], (width, height)


def doodad_atlases(raw, meta):
    """Each biome's ground details, finished like the land sprites (the
    render over its cast shadow) and packed into one atlas per biome:
    `sprites/doodads/doodads_<biome>.png`. Returns {biome: (path, size,
    density, [(name, rect, anchor)])}, rects in atlas pixels from the top
    left, anchors from the left and bottom of the rect."""
    if "doodads" not in meta:
        sys.exit("no doodads in the raw folder: render them with `-- <raw> doodads`")
    ss = meta["_config"]["supersample"]
    info = meta["doodads"]
    density = float(info["density"])
    out = {}
    for biome in DOODAD_BIOMES:
        tiles = []
        for item in info["biomes"][biome]:
            stem = os.path.join("doodads", f"{biome}_{item['name']}")
            color = load(os.path.join(raw, stem + ".png"))
            cast = cast_shadow(raw, stem, color[..., 3])
            img = color
            if cast is not None:
                img = over(color, blur(cast, DOODAD_SHADOW_BLUR) * DOODAD_SHADOW)
            img = downsample(img, ss)
            # Nothing fainter than the crop's threshold: the margin stays clear.
            img[img[..., 3] < 0.01] = 0.0
            box, anchor = crop([img], item["anchor"], margin=DOODAD_MARGIN)
            tile = img[box[1] : box[3], box[0] : box[2]]
            g = DOODAD_GUTTER
            # Bleed each item on its own, into its gutter too.
            tiles.append((item["name"], finalize(np.pad(tile, ((g, g), (g, g), (0, 0)))), anchor))
        places, (width, height) = pack_shelves([(t.shape[1], t.shape[0]) for _, t, _ in tiles], 0)
        atlas = np.zeros((height, width, 4))
        items = []
        for (name, tile, anchor), (x, y) in zip(tiles, places):
            h, w = tile.shape[:2]
            atlas[y : y + h, x : x + w] = tile
            g = DOODAD_GUTTER
            items.append((name, (x + g, y + g, w - 2 * g, h - 2 * g), anchor))
        path = f"sprites/doodads/doodads_{biome}.png"
        write_png(atlas, os.path.join(ASSETS, path))
        out[biome] = (path, (width, height), density, items)
        print(f"[post] doodads {biome}: {len(items)} items, {width}x{height}")
    return out


def doodad_lines(doodads):
    """The `doodads` section of art.roe."""
    lines = ["    doodads: {"]
    for biome, (path, size, density, items) in doodads.items():
        lines.append(f"        {ron_str(biome)}: (path: {ron_str(path)}, size: ({size[0]}, {size[1]}), density: {density:.1f}, items: [")
        for name, rect, anchor in items:
            lines.append(f"            (rect: ({rect[0]}, {rect[1]}, {rect[2]}, {rect[3]}), anchor: ({anchor[0]:.2f}, {anchor[1]:.2f})), // {name}")
        lines.append("        ]),")
    lines.append("    },")
    return lines


def update_doodads(doodads):
    """Replace the `doodads` section of the art.roe already written, or add
    it after `terrain`, and leave the rest alone."""
    path = os.path.join(ASSETS, "data", "art.roe")
    with open(path) as f:
        lines = f.read().split("\n")
    if "    doodads: {" in lines:
        start = lines.index("    doodads: {")
        end = next(i for i in range(start + 1, len(lines)) if lines[i] == "    },") + 1
    else:
        terrain = lines.index("    terrain: (")
        start = end = next(i for i in range(terrain + 1, len(lines)) if lines[i] == "    ),") + 1
    lines[start:end] = doodad_lines(doodads)
    with open(path, "w") as f:
        f.write("\n".join(lines))
    print(f"[post] updated {os.path.relpath(path, REPO)}: doodads")


# Painted sky behind portraits: cool blue overhead to a warm haze at the horizon.
PORTRAIT_SKY_TOP = np.array([0.42, 0.55, 0.7])
PORTRAIT_SKY_HORIZON = np.array([0.86, 0.8, 0.66])
LEADER_PAINTINGS = os.path.join(REPO, "tools", "art", "leader_portraits")


def portrait_images(raw, info, ss):
    """Square HUD portraits: the render over a sky, lightly vignetted.

    Returns {name: manifest path}.
    """
    paths = {}
    for name, subject in info["subjects"].items():
        # Prefer a painting even when packing a raw cache from before its import.
        if name.startswith("leader_"):
            painting = os.path.join(LEADER_PAINTINGS, name + ".png")
            if subject.get("painted") or os.path.isfile(painting):
                with Image.open(painting) as image:
                    if image.format != "PNG" or image.size != (192, 192):
                        raise ValueError(f"{painting}: expected a 192 × 192 PNG")
                paths[name] = f"sprites/portraits/{name}.png"
                dest = os.path.join(ASSETS, paths[name])
                os.makedirs(os.path.dirname(dest), exist_ok=True)
                shutil.copyfile(painting, dest)
                print(f"[post] painting {name}")
                continue
        stem = os.path.join(raw, "portrait", name)
        color = load(stem + ".png")
        h, w = color.shape[:2]
        sky = np.ones((h, w, 4))
        t = (np.arange(h) / (h - 1))[:, None, None] ** 0.8
        if subject.get("aloft"):
            t *= 0.4  # nothing but sky behind it, and the haze far below
        sky[..., :3] = PORTRAIT_SKY_TOP * (1 - t[..., 0:1]) + PORTRAIT_SKY_HORIZON * t[..., 0:1]

        if subject["team"]:
            mask = load(stem + "_mask.png", premultiply=False)[..., 0]
            variants = {"base": tint(color, mask, TEAM_NEUTRAL), "team": team_layer(color, mask)}
            if name in SHOWCASE_PORTRAITS:
                variants["showcase"] = tint(color, mask, SHOWCASE_COLOR)
        else:
            variants = {None: color}

        # Darken toward the corners so the subject pops inside the HUD frame.
        ys, xs = np.mgrid[0:h, 0:w]
        d = np.hypot((xs + 0.5) / w - 0.5, (ys + 0.5) / h - 0.5) / 0.7071
        vignette = (1.0 - 0.45 * np.clip(d - 0.35, 0, 1) ** 1.4)[..., None]

        for layer, img in variants.items():
            if layer == "team":
                # Over nothing: the game draws it over the base.
                img = downsample(img, ss)
            else:
                img = downsample(over(img, sky), ss)
            img[..., :3] *= downsample(np.repeat(vignette, 4, axis=2), ss)[..., :3]
            suffix = f"_{layer}" if layer else ""
            save(img, os.path.join(ASSETS, "sprites", "portraits", f"{name}{suffix}.png"))
        looks = [name, *(f"{name}_{culture}" for culture in CULTURES if name in ONE_LOOK)]
        for look in [*looks, PLAIN_PORTRAIT.get(name, name)]:
            paths[look] = f"sprites/portraits/{name}" + ("_{layer}" if subject["team"] else "") + ".png"
        print(f"[post] portrait {name}")
    return paths


def clip_line(anim, s, indent):
    pad = " " * indent
    extra = ""
    if "sheet" in s:
        extra += f", sheet: Some({ron_str(s['sheet'])})"
    if "density" in s:
        extra += f", density: Some({fmt_num(s['density'])})"
    if "directions" in s:
        extra += f", directions: Some({int(s['directions'])})"
    if "columns" in s:
        extra += f", columns: Some({s['columns']})"
    if "stride" in s:
        extra += f", stride: Some({fmt_num(s['stride'])})"
    if s.get("rolling"):
        extra += ", rolling: true"
    return (
        f"{pad}{ron_str(anim)}: (frames: {s['frames']}, fps: {fmt_num(s['fps'])}, "
        f"frame: ({s['frame'][0]}, {s['frame'][1]}), anchor: ({s['anchor'][0]:.2f}, {s['anchor'][1]:.2f}){extra}),"
    )


def citizen_block(citizen, indent):
    pad = " " * indent
    lines = [
        f"{pad}sheet: {ron_str(citizen['sheet'])},",
        f"{pad}silhouette: {str(citizen.get('silhouette', True)).lower()},",
        *([f"{pad}density: Some({citizen['density']:.4f}),"] if "density" in citizen else []),
        f"{pad}footprint: {citizen['footprint']:.1f},",
        f"{pad}directions: {citizen['directions']},",
        f"{pad}animations: {{",
    ]
    for anim, s in citizen["animations"].items():
        lines.append(clip_line(anim, s, indent + 4))
    lines.append(f"{pad}}},")
    return lines


def sprite_line(name, path, size, anchor, footprint, *rest):
    """One sprite's line in art.roe."""
    pick = f", pick: Some(({rest[0][0]}, {rest[0][1]}, {rest[0][2]}, {rest[0][3]}))" if rest else ""
    own = f", density: Some({rest[1]:.1f})" if len(rest) > 1 and rest[1] else ""
    return (
        f"        {ron_str(name)}: (path: {ron_str(path)}, size: ({size[0]}, {size[1]}), "
        f"anchor: ({anchor[0]:.2f}, {anchor[1]:.2f}), footprint: {footprint:.1f}{pick}{own}),"
    )


AFLOAT_SHEET = "sprites/units/afloat_row_{layer}.png"


def uses_transport(name):
    base, era = strip_era(name)
    return base in ("catapult", "trebuchet") and era != "modern"


def update_manifest(sprites, units, portraits, citizens=None, default_citizen=None, afloat=None):
    """Replace or add these entries in the art.roe already written, and
    leave everything else in it alone (`--only`). `citizens` are citizen
    looks other than the European, by what their name adds to `citizen`."""
    path = os.path.join(ASSETS, "data", "art.roe")
    with open(path) as f:
        lines = f.read().split("\n")

    def block(header):
        start = lines.index(header)
        end = next(i for i in range(start + 1, len(lines)) if lines[i] == "    },")
        return start, end

    def replace_lines(header, entries):
        for key, new in entries:
            start, end = block(header)
            prefix = f"        {ron_str(key)}: "
            at = next((i for i in range(start + 1, end) if lines[i].startswith(prefix)), None)
            if at is None:
                lines[end:end] = new
                continue
            # A one-line entry, or a block up to its closing line.
            stop = at + 1
            if lines[at].endswith("("):
                stop = next(i for i in range(at + 1, end) if lines[i] == "        ),") + 1
            lines[at:stop] = new

    if default_citizen is not None:
        # The European citizen has its own top-level block, outside the
        # culture variants. Use the same formatter as a full rebuild.
        start = lines.index("    citizen: (") + 1
        stop = lines.index("    ),", start)
        lines[start:stop] = citizen_block(default_citizen, 8)

    # A partial siege bake has no ship frames. Reuse the last published
    # clip line, or replace every reference if the ship itself was baked.
    if afloat is not None:
        row = clip_line("row", afloat, 16)
        lines = [row if AFLOAT_SHEET in line else line for line in lines]
    else:
        row = next((line for line in lines if AFLOAT_SHEET in line), None)

    def unit_lines(name, unit):
        result = citizen_block(unit, 12)
        if uses_transport(name):
            if row is None:
                raise ValueError("Render and pack afloat before adding the first siege engine")
            result.insert(-1, row)
        return [f"        {ron_str(name)}: (", *result, "        ),"]

    replace_lines("    sprites: {", [(entry[0], [sprite_line(*entry)]) for entry in sprites])
    replace_lines(
        "    units: {",
        [(name, unit_lines(name, unit)) for name, unit in units.items()],
    )
    replace_lines(
        "    portraits: {",
        [(name, [f"        {ron_str(name)}: {ron_str(p)},"]) for name, p in portraits.items()],
    )
    replace_lines(
        "    citizens: {",
        [(key, [f"        {ron_str(key)}: (", *citizen_block(c, 12), "        ),"]) for key, c in (citizens or {}).items()],
    )
    with open(path, "w") as f:
        f.write("\n".join(lines))
    print(
        f"[post] updated {os.path.relpath(path, REPO)}: {len(sprites)} sprites, {len(units)} units, "
        f"{len(portraits)} portraits, {len(citizens or {}) + int(default_citizen is not None)} citizen looks"
    )


def write_manifest(density, sprites, citizen, variants, units, terrain, doodads, portraits):
    lines = [
        "// Generated by tools/art/post.py. Do not edit by hand.",
        "// Sizes and anchors are in texture pixels; divide by `density` for world pixels",
        "// (a sprite's own `density` where it is kept smaller, a unit's where its sheets",
        f"// were shrunk to fit {MAX_SHEET} px).",
        "// Anchors are measured from the left and from the bottom of the image.",
        "// `{layer}` in a path: `base`, and `team` (tinted with the player's colour at",
        "// runtime); citizen sheets also have a `silhouette`.",
        "(",
        f"    density: {density:.1f},",
        "    sprites: {",
    ]
    for entry in sprites:
        lines.append(sprite_line(*entry))
    lines += ["    },", "    citizen: ("]
    lines += citizen_block(citizen, 8)
    lines += [
        "    ),",
        "    // The same layout per culture, and per era with a dress of its own;",
        "    // European is `citizen` above.",
        "    citizens: {",
    ]
    for culture, variant in variants.items():
        lines.append(f"        {ron_str(culture)}: (")
        lines += citizen_block(variant, 12)
        lines.append("        ),")
    lines += ["    },", "    // Other animated units, laid out like the citizen sheets.", "    units: {"]
    for name, unit in units.items():
        lines.append(f"        {ron_str(name)}: (")
        lines += citizen_block(unit, 12)
        lines.append("        ),")
    lines += [
        "    },",
        "    terrain: (",
        "        layers: {",
        *[f'            {ron_str(name)}: "sprites/terrain/{name}.png",' for name in TERRAIN_LAYERS],
        "        },",
        f"        tiles: {terrain['tiles']},",
        "    ),",
        *doodad_lines(doodads),
        "    portraits: {",
        *[f"        {ron_str(name)}: {ron_str(path)}," for name, path in portraits.items()],
        "    },",
        ")",
        "",
    ]
    path = os.path.join(ASSETS, "data", "art.roe")
    with open(path, "w") as f:
        f.write("\n".join(lines))
    print(f"[post] wrote {os.path.relpath(path, REPO)}")


if __name__ == "__main__":
    main()
