"""Render every asset to raw supersampled PNGs plus team masks.

Usage (from the repo root):
    blender -b --factory-startup -P tools/art/blender/render_all.py -- <out_dir> [name ...]

Writes <out_dir>/<name>.png (+ _mask.png for team-coloured assets), citizen
and unit animation frames under <out_dir>/<sheet>/, HUD portraits under
<out_dir>/portrait/, and <out_dir>/meta.json. Pass `portraits` as a name to
render only the portraits, `leaders` for only the leader portraits, `units`
for the animated units other than citizens, or
`portrait:<name>` for one portrait (e.g. `portrait:granary_asian`), or
`doodads` for the small ground details (under <out_dir>/doodads/). Then run
tools/art/post.py to filter, tint, and pack them into client/assets.
"""

import json
import math
import os
import sys
import time
from functools import partial
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import bpy  # noqa: E402
import companies  # noqa: E402
import army  # noqa: E402
import building_finish  # noqa: E402
import caravan  # noqa: E402
import construction  # noqa: E402
import doodads  # noqa: E402
import siege  # noqa: E402
import fields  # noqa: E402
import galleon  # noqa: E402
import flora  # noqa: E402
import kit  # noqa: E402
import leaders  # noqa: E402
import merchant  # noqa: E402
import era_people  # noqa: E402
import unit_finish  # noqa: E402
import medieval_people as people  # noqa: E402
import people_finish  # noqa: E402
import heading_grid  # noqa: E402
import models  # noqa: E402
import woodcutting  # noqa: E402
import medieval_asian  # noqa: E402
import rares  # noqa: E402
import terra  # noqa: E402
import transport  # noqa: E402
import walls  # noqa: E402
import wonders  # noqa: E402
import wonders_enlightenment  # noqa: E402
import wonders_gunpowder  # noqa: E402
import wonders_industrial  # noqa: E402
import wonders_information  # noqa: E402
import wonders_modern  # noqa: E402

# The later ages' wonders, two to an age, each module listing its own
# (builder, height, portrait framing).
LATER_WONDERS = {}
for _module in (wonders_gunpowder, wonders_enlightenment, wonders_industrial, wonders_modern, wonders_information):
    LATER_WONDERS.update(_module.WONDERS)

SUPERSAMPLE = 2  # rendered at 2x the final size; post.py filters and downsamples
DENSITY = 3  # final texture pixels per world pixel (sprites stay sharp when zoomed in)

# name -> (builder, world bounds lo, hi, has team colour)
STATIC = {
    "town_center": (models.town_center, (-2.1, -2.1, 0), (2.1, 2.1, 4.45), True),
    "barracks": (models.barracks, (-1.9, -1.45, 0), (1.9, 1.45, 2.3), True),
    "stable": (models.stable, (-1.9, -1.9, 0), (1.9, 1.9, 1.9), True),
    "siege_factory": (models.siege_factory, (-1.9, -1.9, 0), (1.9, 1.9, 2.1), True),
    "castle": (models.castle, (-2.1, -2.1, 0), (2.1, 2.1, 3.45), True),
    # Trees: six groves per biome (flora.py), `tree_<n>` temperate and
    # `tree_<n>_<biome>` for the others.
    **{
        f"tree_{n}{'' if biome == 'temperate' else '_' + biome}": (
            lambda n=n, biome=biome: flora.grove(n, biome),
            (-lo, -lo, 0),
            (lo, lo, hi),
            False,
        )
        for biome, (lo, hi) in (("temperate", (1.75, 2.8)), ("winter", (1.55, 3.0)), ("desert", (2.0, 2.8)))
        for n in range(6)
    },
    "stone_quarry": (models.stone_quarry, (-1.15, -1.1, 0), (1.15, 1.1, 1.0), False),
    "fish": (models.fish, (-0.8, -0.8, 0), (0.8, 0.8, 0.65), False),
    "ancient_ruins": (rares.ancient_ruins, (-1.15, -1.15, 0), (1.15, 1.15, 2.3), False),
    "oil_seep": (models.oil_seep, (-1.6, -1.6, 0), (1.6, 1.6, 0.3), False),
    # Mountain peaks: 2x2-tile resource nodes, clustered into ranges; one
    # rock per biome (terra.py), named like the trees.
    **{
        f"mountain_{n}{'' if biome == 'temperate' else '_' + biome}": (
            lambda n=n, biome=biome: terra.mountain(n, biome),
            (-2.05, -2.05, 0),
            (2.05, 2.05, 5.0),
            False,
        )
        for biome in ("temperate", "winter", "desert")
        for n in range(3)
    },
    "farm": (models.farm, (-1.6, -1.6, 0), (1.6, 1.6, 0.95), True),
    "lumber_camp": (models.lumber_camp, (-1.1, -1.1, 0), (1.1, 1.1, 1.2), True),
    "mine": (models.mine, (-1.1, -1.1, 0), (1.1, 1.1, 1.25), True),
    "oil_well": (models.oil_well, (-1.6, -1.6, 0), (1.6, 1.6, 3.1), True),
    "refinery": (models.refinery, (-1.6, -1.6, 0), (1.6, 1.6, 2.75), True),
    "library": (models.library, (-1.6, -1.6, 0), (1.6, 1.6, 2.5), True),
    "granary": (models.granary, (-1.1, -1.1, 0), (1.1, 1.1, 1.45), True),
    "lumber_mill": (models.lumber_mill, (-1.1, -1.1, 0), (1.1, 1.1, 1.3), True),
    "smelter": (models.smelter, (-1.1, -1.1, 0), (1.1, 1.1, 1.55), True),
    "university": (models.university, (-1.6, -1.6, 0), (1.6, 1.6, 3.1), True),
    "university_mediterranean": (models.university_mediterranean, (-1.6, -1.6, 0), (1.6, 1.6, 3.2), True),
    "university_asian": (models.university_asian, (-1.6, -1.6, 0), (1.6, 1.6, 2.6), True),
    "market": (models.market, (-1.6, -1.6, 0), (1.6, 1.6, 2.7), True),
    "temple": (models.temple, (-1.6, -1.6, 0), (1.6, 1.6, 3.4), True),
    **{
        f"scaffold_{stage}_{n}": (
            lambda n=n, stage=stage: construction.site(n, framed=stage == "frame"),
            (-n / 2 - 0.4, -n / 2 - 0.4, 0),
            (n / 2 + 0.1, n / 2 + 0.1, n * 0.27 + 0.35),
            False,
        )
        for stage in ("foundation", "frame")
        for n in range(2, 7)
    },
    "scaffold_2": (lambda: models.scaffold(2), (-1.25, -1.25, 0), (1.1, 1.1, 1.35), False),
    "scaffold_3": (lambda: models.scaffold(3), (-1.75, -1.75, 0), (1.6, 1.6, 1.95), False),
    "scaffold_4": (lambda: models.scaffold(4), (-2.25, -2.25, 0), (2.1, 2.1, 2.55), False),
    "scaffold_5": (lambda: models.scaffold(5), (-2.75, -2.75, 0), (2.6, 2.6, 3.15), False),
    "scaffold_6": (lambda: models.scaffold(6), (-3.25, -3.25, 0), (3.1, 3.1, 3.75), False),
    # A merchant camped beside a rare site (merchant.py): a stall about a
    # tile across, one look for every culture and era.
    "merchant_camp": (merchant.camp, (-0.75, -0.75, 0), (0.75, 0.75, 1.0), True),
}

# Wonders (wonders.py): 6 x 6 tiles, one look for every culture, so they sit
# outside the culture loop below. name -> (builder, height).
WONDERS = {
    "hanging_gardens": (wonders.hanging_gardens, 4.8),
    "great_library": (wonders.great_library, 3.9),
    "colossus": (wonders.colossus, 7.4),
    "great_pyramid": (wonders.great_pyramid, 3.9),
    "terracotta_army": (wonders.terracotta_army, 2.6),
    "great_wall": (wonders.great_wall, 3.0),
    "hagia_sophia": (wonders.hagia_sophia, 4.3),
}
WONDERS.update({_name: (_builder, _top) for _name, (_builder, _top, _) in LATER_WONDERS.items()})
for _name, (_builder, _top) in WONDERS.items():
    STATIC[_name] = (_builder, (-3.1, -3.1, 0), (3.1, 3.1, _top), True)

# Rare resource sites (rares.py): 2 x 2 tile patches nobody owns, so no
# team colour, like the oil seep. name -> (builder, height, portrait).
for _name, (_builder, _top, _) in rares.RARES.items():
    STATIC[_name] = (_builder, (-1.1, -1.1, 0), (1.1, 1.1, _top), False)

# Walls and gates (walls.py), one look for every culture and era. The game
# composes a wall from these pieces: `wall_post` and `gate_x`/`gate_z` are
# anchored at a wall tile's centre, `wall_span_x`/`wall_span_z` at the
# midpoint between two neighbouring tiles' centres. Only the post's pennant
# and the gate's banner take team colour.
for _name, (_builder, (_lo, _hi)) in walls.SPRITES.items():
    STATIC[_name] = (_builder, _lo, _hi, not _name.startswith("wall_span"))

# Cultures. European art uses the plain names above; the others add a suffix:
# town_center_mediterranean, citizen_asian, ...
CULTURES = ("mediterranean", "asian")
CULTURE_BUILDINGS = (
    "town_center",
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
    "market",
    "temple",
)
for _culture in CULTURES:
    for _building, _top in (
        ("town_center", 3.6),
        ("barracks", 2.2),
        ("stable", 1.9),
        ("siege_factory", 2.1),
        ("castle", 3.45),
        ("farm", 1.15),
        ("lumber_camp", 1.2),
        ("mine", 1.6),
        ("oil_well", 3.1),
        ("refinery", 2.75),
        ("library", 2.9),
        ("granary", 1.45),
        ("lumber_mill", 1.3),
        ("smelter", 1.6),
        ("market", 2.3),
        ("temple", 3.0),
    ):
        _, _lo, _hi, _team = STATIC[_building]
        STATIC[f"{_building}_{_culture}"] = (
            getattr(models, f"{_building}_{_culture}"),
            _lo,
            (_hi[0], _hi[1], _top),
            _team,
        )

# Farms through the season (fields.STAGES): `farm` is the ripe field, which
# the portrait, the build menu and placement show; the other stages add
# their name (`farm_sprouting`, `farm_sprouting_asian`), and so does a farm
# that keeps pigs (`farm_pigs`). Every stage of a
# culture shares one frame, so the game swaps them in place.
for _suffix in ("", *(f"_{c}" for c in CULTURES)):
    _, _lo, _hi, _team = STATIC[f"farm{_suffix}"]
    for _stage in (*fields.STAGES, fields.PIGS):
        if _stage != "ripe":
            STATIC[f"farm_{_stage}{_suffix}"] = (
                lambda st=_stage, c=_suffix: getattr(models, f"farm{c}")(st),
                _lo,
                _hi,
                _team,
            )

# Dockyards stand on land with water along one side: one sprite per side,
# named by where the water is (px: +x, pz: +z, which is Blender +Y, nx, nz),
# made by turning the whole model, which is built with the water toward +X.
DOCK_TURNS = {"px": 0, "pz": 90, "nx": 180, "nz": 270}
DOCK_REACH = 3.3  # how far the jetty and slipway reach over the water


def _dock_bounds(turn):
    lo, hi = [-1.6, -1.6, 0.0], [1.6, 1.6, 2.0]
    axis = 0 if turn in ("px", "nx") else 1
    if turn[0] == "p":
        hi[axis] = DOCK_REACH
    else:
        lo[axis] = -DOCK_REACH
    return tuple(lo), tuple(hi)


for _culture in ("european", *CULTURES):
    _suffix = "" if _culture == "european" else f"_{_culture}"
    for _turn, _deg in DOCK_TURNS.items():
        STATIC[f"dockyard_{_turn}{_suffix}"] = (
            lambda c=_culture, d=_deg: models.rotated(getattr(models, "dockyard" + ("" if c == "european" else f"_{c}")), d),
            *_dock_bounds(_turn),
            True,
        )

# Citizen animations: name -> frame count. `walk` is a jog; builders
# `saw` (kneeling) or `hammer` (standing); workers `chop` wood, `mine` stone,
# and `sow` or `reap` a farm, by its season.
CITIZEN_ANIMS = {
    "idle": 6,
    "walk": 8,
    "chop": 8,
    "mine": 8,
    "sow": 8,
    "reap": 8,
    "saw": 8,
    "hammer": 8,
    "row": 8,
}
CITIZEN_BOUNDS = ((-1.0, -1.0, 0.0), (1.0, 1.0, 1.85))
# Map citizens are drawn at this size relative to the model (portraits use the
# full-size model). post.py shrinks their selection ring and shadow to match.
CITIZEN_SCALE = 0.85

SOLDIER_ANIMS = {"idle": 6, "walk": 8, "attack": 8, "row": 8}
MELEE_FOOT = {
    "infantry", "infantry_asian", "infantry_mediterranean",
    "infantry_ancient", "infantry_asian_ancient", "infantry_mediterranean_ancient",
    "infantry_romans", "infantry_greeks", "infantry_japanese", "infantry_spanish",
}
SWORD_RIDERS = {"cavalry", "cavalry_asian", "cavalry_mediterranean"}
MOUNTED_STRIKES = {
    "cavalry_ancient", "cavalry_asian_ancient", "cavalry_mediterranean_ancient",
    "cavalry_industrial", "cavalry_asian_industrial", "cavalry_mediterranean_industrial",
    "cavalry_french",
}
SLINGERS = {"archer_ancient", "archer_asian_ancient", "archer_mediterranean_ancient"}
BOW_SHOTS = {
    "archer", "archer_asian", "archer_mediterranean",
    "mounted_archer", "mounted_archer_asian", "mounted_archer_mediterranean",
    "mounted_archer_ancient",
}
BAYONETS = {
    f"infantry{region}_{era}"
    for era in ("industrial", "modern")
    for region in ("", "_asian", "_mediterranean")
} | {"infantry_bersagliere", "infantry_evzone"}
MARKSMEN = {
    f"{role}{region}_{era}"
    for role, era in (("archer", "industrial"), ("archer", "modern"), ("mounted_archer", "industrial"))
    for region in ("", "_asian", "_mediterranean")
} | {"archer_chinese", "archer_russians", "archer_legion_gunner"}
SOLDIER_BOUNDS = ((-1.4, -1.4, 0.0), (1.4, 1.4, 2.0))
MOUNTED_BOUNDS = ((-1.5, -1.5, 0.0), (1.5, 1.5, 2.3))
# Siege engines (siege.py) roll and throw. They have no row render: on the
# water, post.py points their `row` animation at the shared ship sheet.
# One loop of `attack` is one shot.
SIEGE_ANIMS = {"idle": 6, "walk": 8, "attack": 8}
CATAPULT_BOUNDS = ((-1.0, -1.0, 0.0), (1.0, 1.0, 1.35))
# The beam swings high and the sling whips out well past the frame.
TREBUCHET_BOUNDS = ((-1.7, -1.7, 0.0), (1.7, 1.7, 2.7))
# The caravan (caravan.py): a mule and its cart, about two and a half tiles
# long before the map's scale, with the trader on the cart. It never fights,
# so no `attack`; across water the trader rows a boat (`row`).
CARAVAN_ANIMS = {"idle": 6, "walk": 8, "row": 8}
CARAVAN_BOUNDS = ((-1.25, -1.25, 0.0), (1.25, 1.25, 1.5))
# The merchant (merchant.py) walks with his pack and staff, and rows the
# citizen's boat with his pack aboard (`row`); he never fights.
MERCHANT_ANIMS = {"idle": 6, "walk": 8, "row": 8}

# Other animated units: name -> (rig factory, animations {name: frames},
# world bounds (lo, hi), scale). Each gets the citizen's sheet layout.
# Scholars have only portraits: they work inside their university and are
# never drawn on the map.
UNITS = {
    "fishing_boat": (models.FishingBoat, {"idle": 6, "sail": 8, "fish": 8}, ((-1.05, -1.05, 0.0), (1.05, 1.05, 1.25)), models.FISHING_BOAT_SCALE),
    "warship": (models.Warship, {"idle": 6, "sail": 8}, ((-1.45, -1.45, 0.0), (1.45, 1.45, 2.1)), 1.0),
    # The heavy warship (galleon.py): broader and taller than the warship,
    # the oars of its Antiquity look reaching furthest out.
    "heavy_warship": (galleon.Galleon, {"idle": 6, "sail": 8}, ((-1.8, -1.8, 0.0), (1.8, 1.8, 2.65)), 1.0),
    # One look for every culture. It doesn't work, so it has no `gather`.
    "scout": (people.Scout, {"idle": 6, "walk": 8, "row": 8}, CITIZEN_BOUNDS, CITIZEN_SCALE),
    # Soldiers (army.py), one look for every culture. On foot they are the
    # citizen's size; the spear's thrust and the drawn bow reach further,
    # so they get wider bounds. One loop of `attack` is one strike.
    "infantry": (army.Infantry, SOLDIER_ANIMS, SOLDIER_BOUNDS, CITIZEN_SCALE),
    "archer": (army.Archer, SOLDIER_ANIMS, SOLDIER_BOUNDS, CITIZEN_SCALE),
    # Mounted: the rider is the citizen's size, so the horse makes them
    # bigger. Rowing, the rider sits in the boat without the horse.
    "cavalry": (army.Cavalry, SOLDIER_ANIMS, MOUNTED_BOUNDS, CITIZEN_SCALE),
    "mounted_archer": (army.MountedArcher, SOLDIER_ANIMS, MOUNTED_BOUNDS, CITIZEN_SCALE),
    "catapult": (siege.Bombard, SIEGE_ANIMS, CATAPULT_BOUNDS, CITIZEN_SCALE),
    "trebuchet": (siege.Trebuchet, SIEGE_ANIMS, TREBUCHET_BOUNDS, CITIZEN_SCALE),
    "caravan": (caravan.Caravan, CARAVAN_ANIMS, CARAVAN_BOUNDS, CITIZEN_SCALE),
    "merchant": (people.Merchant, MERCHANT_ANIMS, merchant.BOUNDS, CITIZEN_SCALE),
}

# HUD portraits: square close-ups at PORTRAIT_PX final pixels.
PORTRAIT_PX = 192
PORTRAIT_AZIMUTH = 225.0  # the game camera's side, so lighting matches the map


CITIZENS = {"european": people.European, "mediterranean": people.Mediterranean, "asian": people.Runner}


def _people_bust(actor):
    rig = actor()
    rig.root.rotation_euler.z = math.radians(200)
    rig.pose("idle", 0.0)
    unit_finish.studio()
    people_finish.finish(bpy.context.scene, rig, grid=True)
    rig.hat_pivot.rotation_euler.y = -.083
    rig.head.rotation_euler.z = .108
    rig.head.rotation_euler.y = -.054


def _citizen_bust(culture="european"):
    _people_bust(CITIZENS[culture])


def _soldier_bust(rig_type, heading=200):
    """A soldier on foot in a three-quarter view."""
    rig = rig_type()
    rig.root.rotation_euler = (0, 0, math.radians(heading))
    rig.pose("idle", 0.0)


def _rider(rig_type, heading=290):
    """A horseman in a three-quarter view."""
    rig = rig_type()
    rig.root.rotation_euler = (0, 0, math.radians(heading))
    rig.pose("idle", 0.0)


def _engine(rig_type, heading=160):
    """A siege engine in a three-quarter view, wound back and loaded."""
    rig = rig_type()
    rig.root.rotation_euler = (0, 0, math.radians(heading))
    rig.pose("idle", 0.0)


def _scholar_bust(culture):
    """The scholar in a three-quarter view, reading."""
    class Reader(models.Scholar):
        NECK = 1.012

        def _head(self, m):
            era_people.sculpt.wardrobe(self)
            # Keep the laurel, tassel and court cap. The old bust used
            # a larger head, centred below the standing actor's neck.
            def dress(head, hair):
                self._hat(m)
                era_people._beard(head, self.beard, .135 if self.culture == "asian" else .085)

            era_people.sculpt.head(self, m, dress, hair=self.hair)
            self.head.scale = (1.16, 1.23, 1.14)
            self.head.rotation_euler.y = .082

    rig = Reader(culture)
    rig.root.rotation_euler = (0, 0, math.radians(200))
    rig.pose("idle", 0.0)


def _no_cut():
    """Remove the holdout water-line discs, so portrait water shows."""
    for obj in list(models.bpy.context.scene.objects):
        if obj.type == "MESH" and any(s.material is not None and s.material.name.startswith("holdout") for s in obj.material_slots):
            models.bpy.data.objects.remove(obj, do_unlink=True)


def _boat_scene(rig_type, anim, t, heading):
    """A boat posed for its portrait, turned `heading` degrees."""
    rig = rig_type()
    rig.root.rotation_euler = (0, 0, math.radians(heading))
    rig.pose(anim, t)
    _no_cut()


def _dockyard_scene(suffix):
    """The dockyard with its water toward +X, and water beyond the shore."""
    getattr(models, "dockyard" + suffix)()
    models.portrait_water(1.5)


# name -> (builder, look-at target, framed size in tiles, camera elevation in degrees, team colour)
PORTRAITS = {
    "citizen": (_citizen_bust, (0, 0, 1.12), 0.72, 6, True),
    "town_center": (models.town_center, (0, 0, 1.75), 5.6, 20, True),
    "barracks": (models.barracks, (0, 0, 0.95), 4.4, 20, True),
    "stable": (models.stable, (0, 0, 0.6), 4.0, 20, True),
    "siege_factory": (models.siege_factory, (0, 0, 0.7), 4.0, 20, True),
    "castle": (models.castle, (0, 0, 1.4), 6.3, 20, True),
    "tree": (lambda: flora.tree(0), (0, 0, 1.45), 3.1, 12, False),
    "farm": (models.farm, (0, 0, 0.25), 3.6, 32, True),
    "lumber_camp": (models.lumber_camp, (0, 0, 0.45), 2.4, 22, True),
    "mine": (models.mine, (0, 0, 0.45), 2.4, 22, True),
    "oil_well": (models.oil_well, (0.1, 0.1, 0.9), 4.2, 20, True),
    "refinery": (models.refinery, (0.1, 0.1, 0.9), 4.4, 20, True),
    "oil_seep": (models.oil_seep, (0, 0, 0.05), 3.0, 32, False),
    "library": (models.library, (0, 0, 1.05), 3.6, 20, True),
    "granary": (models.granary, (0, 0, 0.55), 2.4, 22, True),
    "lumber_mill": (models.lumber_mill, (0, 0, 0.5), 2.4, 22, True),
    "smelter": (models.smelter, (0, 0, 0.6), 2.4, 22, True),
    "stone_quarry": (models.stone_quarry, (0, 0, 0.42), 2.4, 22, False),
    "mountain": (lambda: terra.mountain(0), (0, 0, 1.65), 5.0, 12, False),
    "fish": (models.fish, (0.05, -0.03, 0.13), 1.3, 26, False),
    "university": (models.university, (0.1, 0.1, 1.3), 4.3, 18, True),
    "university_mediterranean": (models.university_mediterranean, (0.1, 0.1, 1.3), 4.3, 18, True),
    "university_asian": (models.university_asian, (0.1, 0.1, 1.05), 4.0, 18, True),
    "market": (models.market, (0, 0, 0.8), 4.2, 20, True),
    "temple": (models.temple, (0, 0, 1.2), 4.6, 20, True),
    "dockyard": (lambda: _dockyard_scene(""), (0.45, -0.45, 0.45), 5.0, 22, True),
    "dockyard_mediterranean": (lambda: _dockyard_scene("_mediterranean"), (0.45, -0.45, 0.45), 5.0, 22, True),
    "dockyard_asian": (lambda: _dockyard_scene("_asian"), (0.45, -0.45, 0.45), 5.0, 22, True),
    "fishing_boat": (lambda: _boat_scene(models.FishingBoat, "idle", 0.0, 155), (0.14, -0.06, 0.5), 2.15, 14, True),
    "warship": (lambda: _boat_scene(models.Warship, "sail", 0.25, 150), (0.0, 0.0, 0.92), 3.4, 14, True),
    "heavy_warship": (lambda: _boat_scene(galleon.Galleon, "sail", 0.25, 150), (0.0, 0.0, 1.05), 3.9, 14, True),
    "scholar": (lambda: _scholar_bust("european"), (0, 0, 0.98), 0.8, 6, True),
    "scout": (lambda: _people_bust(people.Scout), (0, 0, 1.12), 0.76, 6, True),
    "infantry": (lambda: _soldier_bust(army.Infantry), (0, 0, 1.14), 0.82, 6, True),
    "archer": (lambda: _soldier_bust(army.Archer), (0, 0, 1.2), 0.84, 6, True),
    "cavalry": (lambda: _rider(army.Cavalry), (0.08, 0, 1.3), 1.75, 10, True),
    "mounted_archer": (lambda: _rider(army.MountedArcher), (0.08, 0, 1.3), 1.75, 10, True),
    "catapult": (lambda: _engine(siege.Bombard), (0.0, 0, 0.38), 1.95, 14, True),
    "trebuchet": (lambda: _engine(siege.Trebuchet), (0.0, 0, 1.1), 3.0, 12, True),
    "caravan": (lambda: _engine(caravan.Caravan, 265), (0.0, 0, 0.7), 2.5, 12, True),
    # Low enough to see his face under the brim, wide enough for the pack.
    "merchant": (lambda: _people_bust(people.Merchant), (0, 0, 1.16), 0.95, 3, True),
}
# Wonders, framed a little wider than a town center (look-at height, size).
for _name, (_z, _size) in {
    "hanging_gardens": (1.7, 7.2),
    "great_library": (1.4, 7.0),
    "colossus": (3.5, 8.8),
    "great_pyramid": (1.8, 7.8),
    "terracotta_army": (0.5, 6.6),
    "great_wall": (1.1, 7.0),
    "hagia_sophia": (2.0, 8.0),
    **{_name: _framing for _name, (_, _, _framing) in LATER_WONDERS.items()},
}.items():
    PORTRAITS[_name] = (WONDERS[_name][0], (0, 0, _z), _size, 22, True)
# Rare sites, framed close: the game shows them as small icons in lists and
# tooltips. `rare_hidden` has none.
for _name, (_builder, _, _framing) in rares.RARES.items():
    if _framing is not None:
        PORTRAITS[_name] = (_builder, *_framing, False)
# Walls: a short straight run of wall, and the gatehouse with wall either side.
for _name, (_builder, _target, _size, _elevation) in walls.PORTRAITS.items():
    PORTRAITS[_name] = (_builder, _target, _size, _elevation, True)
# Portraits on water instead of grass.
WATER_PORTRAITS = {"fish", "fishing_boat", "warship", "heavy_warship"}
# Culture variants of the building and citizen portraits.
for _culture in CULTURES:
    PORTRAITS[f"citizen_{_culture}"] = (
        lambda c=_culture: _citizen_bust(c),
        *PORTRAITS["citizen"][1:],
    )
    PORTRAITS[f"scholar_{_culture}"] = (
        lambda c=_culture: _scholar_bust(c),
        *PORTRAITS["scholar"][1:],
    )
    for _building in CULTURE_BUILDINGS:
        _, _target, _size, _elevation, _team = PORTRAITS[_building]
        _builder = getattr(models, f"{_building}_{_culture}")
        # Asian roofs stand taller: frame a little more.
        _grow = 1.15 if _culture == "asian" and _building in ("town_center", "library") else 1.0
        PORTRAITS[f"{_building}_{_culture}"] = (
            _builder,
            (_target[0], _target[1], _target[2] * _grow),
            _size * _grow,
            _elevation,
            _team,
        )

# One bust per leader in assets/data/empires/*.roe (see leaders.py).
for _leader in leaders.LEADERS:
    _z, _size = leaders.framing(_leader)
    PORTRAITS[f"leader_{_leader}"] = (lambda lid=_leader: leaders.bust(lid), (0, 0, _z), _size, 6, False)


# Things on the water cast no shadow on the ground (the game draws foam
# where they meet the water instead).
NO_SHADOW = {"afloat", "fish", "fishing_boat", "warship", "heavy_warship", "missile_rocket_modern"}


# -----------------------------------------------------------------------------
# Eras. Art may have a look per era (README "Eras"): the era's key from
# `eras` in assets/data/techs.roe goes last, after the culture
# (`town_center_industrial`, `town_center_asian_ancient`). Each era's looks
# are built in modules of its own, listed here under its key. A module
# defines what it has: a builder named for a building (`town_center`, a
# farm taking its stage, `dockyard` built with the water toward +X) is the
# look every culture shares in that era, one with a culture's suffix
# (`town_center_asian`) that culture's own. Optional tables:
# - `TOPS`: {look: height} where it stands taller than the plain one;
# - `LOOKS`: {plain sprite: builder} for static sprites outside the
#   buildings above (the walls' pieces, the merchant's camp), framed like the
#   plain one (`wall_post` -> `wall_post_industrial`), or by `LOOK_BOUNDS`
#   {plain sprite: (lo, hi)} where it needs more room;
# - `PORTRAIT_LOOKS`: {plain portrait: builder} for their portraits (`wall`,
#   `gate`), framed like the plain one unless `PORTRAIT_FRAMING` says;
# - `PORTRAIT_FRAMING`: {look or unit sheet: (look-at target, framed size)};
# - `UNITS`: {unit sheet: rig class} (`infantry`: the line's look in the era);
# - `UNIT_BOUNDS`, `UNIT_ANIMS`: {unit sheet: ...} where they differ;
# - `Citizen`: the rig every culture's citizens wear in the era, or the
#   European one's where `Citizen_<culture>` gives another culture its own
#   (`citizen_ancient`, `citizen_mediterranean_ancient`).
# Anything an era doesn't have is drawn with the plain art.
import ancient_asian  # noqa: E402
import ancient_citizens  # noqa: E402
import ancient_engines  # noqa: E402
import ancient_european  # noqa: E402
import ancient_mediterranean  # noqa: E402
import ancient_navy  # noqa: E402
import ancient_units  # noqa: E402
import industrial  # noqa: E402
import industrial_citizen  # noqa: E402
import industrial_civic  # noqa: E402
import industrial_engines  # noqa: E402
import industrial_fishing  # noqa: E402
import industrial_merchant  # noqa: E402
import industrial_military  # noqa: E402
import industrial_mounted  # noqa: E402
import industrial_navy  # noqa: E402
import industrial_trade  # noqa: E402
import industrial_units  # noqa: E402
import industrial_walls  # noqa: E402
import industrial_works  # noqa: E402
import modern  # noqa: E402
import modern_citizen  # noqa: E402
import modern_civic  # noqa: E402
import modern_fishing  # noqa: E402
import modern_merchant  # noqa: E402
import modern_military  # noqa: E402
import modern_navy  # noqa: E402
import modern_trade  # noqa: E402
import modern_units  # noqa: E402
import modern_vehicles  # noqa: E402
import modern_walls  # noqa: E402
import modern_works  # noqa: E402

ERA_MODULES = {
    "ancient": (
        ancient_european,
        ancient_mediterranean,
        ancient_asian,
        ancient_units,
        ancient_engines,
        ancient_navy,
        ancient_citizens,
    ),
    "industrial": (
        industrial,
        industrial_civic,
        industrial_works,
        industrial_military,
        industrial_units,
        industrial_mounted,
        industrial_engines,
        industrial_navy,
        industrial_fishing,
        industrial_trade,
        industrial_merchant,
        industrial_walls,
        industrial_citizen,
    ),
    "modern": (
        modern,
        modern_civic,
        modern_works,
        modern_military,
        modern_units,
        modern_vehicles,
        modern_navy,
        modern_fishing,
        modern_trade,
        modern_merchant,
        modern_walls,
        modern_citizen,
    ),
}


def _era_attr(modules, name):
    """`name` from the first of an era's modules that defines it."""
    return next((getattr(m, name) for m in modules if hasattr(m, name)), None)


def _era_table(modules, name):
    """An optional table, merged over an era's modules."""
    table = {}
    for module in modules:
        table.update(getattr(module, name, {}))
    return table


# How each unit's portrait is posed: a bust, a rider, an engine (heading),
# or a boat (animation, time, heading).
UNIT_PORTRAITS = {
    "scout": ("bust",),
    "infantry": ("bust",),
    "archer": ("bust",),
    "cavalry": ("rider",),
    "mounted_archer": ("rider",),
    "catapult": ("engine", 160),
    "trebuchet": ("engine", 160),
    "caravan": ("engine", 265),
    "merchant": ("bust",),
    "warship": ("boat", "sail", 0.25, 150),
    "heavy_warship": ("boat", "sail", 0.25, 150),
    "fishing_boat": ("boat", "idle", 0.0, 155),
}


def _unit_portrait(base, rig):
    style = UNIT_PORTRAITS[base]
    if style[0] == "bust":
        return lambda: _soldier_bust(rig)
    if style[0] == "rider":
        return lambda: _rider(rig)
    if style[0] == "engine":
        return lambda: _engine(rig, style[1])
    return lambda: _boat_scene(rig, *style[1:])


def _citizen_era_bust(rig):
    def bust():
        citizen = rig()
        citizen.root.rotation_euler = (0, 0, math.radians(200))
        citizen.pose("idle", 0.0)

    return bust


# Citizen sheets of an era's own look: key -> rig class.
ERA_CITIZENS = {}
for _era, _modules in ERA_MODULES.items():
    _tops = _era_table(_modules, "TOPS")
    _framing = _era_table(_modules, "PORTRAIT_FRAMING")
    for _building in ("university", *CULTURE_BUILDINGS):
        for _suffix in ("", *(f"_{c}" for c in CULTURES)):
            _look = f"{_building}{_suffix}"
            _builder = _era_attr(_modules, _look)
            if _builder is None:
                continue
            _, _lo, _hi, _team = STATIC[_look]
            _hi = (_hi[0], _hi[1], _tops.get(_look, _tops.get(_building, _hi[2])))
            if _building == "farm":
                # Every stage of the season, the ripe field as the farm.
                STATIC[f"{_look}_{_era}"] = (lambda b=_builder: b("ripe"), _lo, _hi, _team)
                for _stage in (*fields.STAGES, fields.PIGS):
                    if _stage != "ripe":
                        STATIC[f"farm_{_stage}{_suffix}_{_era}"] = (lambda b=_builder, st=_stage: b(st), _lo, _hi, _team)
                _portrait_builder = lambda b=_builder: b("ripe")  # noqa: E731
            else:
                STATIC[f"{_look}_{_era}"] = (_builder, _lo, _hi, _team)
                _portrait_builder = _builder
            _, _target, _size, _elevation, _pteam = PORTRAITS[_look]
            _target, _size = _framing.get(_look, _framing.get(_building, (_target, _size)))
            PORTRAITS[f"{_look}_{_era}"] = (_portrait_builder, _target, _size, _elevation, _pteam)
    for _suffix in ("", *(f"_{c}" for c in CULTURES)):
        _builder = _era_attr(_modules, f"dockyard{_suffix}")
        if _builder is None:
            continue
        for _turn, _deg in DOCK_TURNS.items():
            STATIC[f"dockyard_{_turn}{_suffix}_{_era}"] = (
                lambda b=_builder, d=_deg: models.rotated(b, d),
                *_dock_bounds(_turn),
                True,
            )

        def _dock_scene(b=_builder):
            b()
            models.portrait_water(1.5)

        PORTRAITS[f"dockyard{_suffix}_{_era}"] = (_dock_scene, *PORTRAITS[f"dockyard{_suffix}"][1:])
    _look_bounds = _era_table(_modules, "LOOK_BOUNDS")
    for _name, _builder in _era_table(_modules, "LOOKS").items():
        _, _lo, _hi, _team = STATIC[_name]
        _lo, _hi = _look_bounds.get(_name, (_lo, (_hi[0], _hi[1], _tops.get(_name, _hi[2]))))
        STATIC[f"{_name}_{_era}"] = (_builder, _lo, _hi, _team)
    for _name, _builder in _era_table(_modules, "PORTRAIT_LOOKS").items():
        _, _target, _size, _elevation, _team = PORTRAITS[_name]
        _target, _size = _framing.get(_name, (_target, _size))
        PORTRAITS[f"{_name}_{_era}"] = (_builder, _target, _size, _elevation, _team)
    _bounds = _era_table(_modules, "UNIT_BOUNDS")
    _anims = _era_table(_modules, "UNIT_ANIMS")
    for _base, _rig in _era_table(_modules, "UNITS").items():
        _, _base_anims, _base_bounds, _scale = UNITS[_base]
        _key = f"{_base}_{_era}"
        UNITS[_key] = (_rig, _anims.get(_base, _base_anims), _bounds.get(_base, _base_bounds), _scale)
        _, _target, _size, _elevation, _team = PORTRAITS[_base]
        _target, _size = _framing.get(_base, (_target, _size))
        PORTRAITS[_key] = (_unit_portrait(_base, _rig), _target, _size, _elevation, _team)
        if _base in NO_SHADOW:
            NO_SHADOW.add(_key)
        if _base in WATER_PORTRAITS:
            WATER_PORTRAITS.add(_key)
    for _culture in ("european", *CULTURES):
        _suffix = "" if _culture == "european" else f"_{_culture}"
        _citizen = _era_attr(_modules, f"Citizen{_suffix}")
        if _citizen is not None:
            ERA_CITIZENS[f"citizen{_suffix}_{_era}"] = _citizen
            PORTRAITS[f"citizen{_suffix}_{_era}"] = (
                _citizen_era_bust(_citizen),
                *PORTRAITS[f"citizen{_suffix}"][1:],
            )


# Bounds and portrait framing for the medieval river city only. Apply these
# after other eras have inherited the default bounds and camera.
for _name, (_top, _aim, _width) in {
    "town_center_asian": (3.45, 1.34, 5.53),
    "library_asian": (2.92, 1.10, 4.84),
    "university_asian": (2.85, 1.00, 4.52),
    "barracks_asian": (2.41, 0.79, 4.16),
    "stable_asian": (2.12, 0.76, 4.66),
    "temple_asian": (4.78, 1.96, 6.04),
}.items():
    _builder = STATIC[_name][0]
    _radius = 2.12 if _name == "town_center_asian" else 1.63
    STATIC[_name] = (_builder, (-_radius, -_radius, 0), (_radius, _radius, _top), True)
    PORTRAITS[_name] = (_builder, (0, 0, _aim), _width, 21, True)

# Small transparent seated groups share the university's world origin.
for _count in range(1, len(medieval_asian.SEATS) + 1):
    _name = f"university_class_{_count}_asian"
    STATIC[_name] = (
        lambda n=_count: medieval_asian.classroom(n),
        (-1.63, -1.63, 0), (1.63, 1.63, 1.1), False,
    )


# Regional kit uses the same weapons, choreography and atlas contract.
for _role in ("infantry", "cavalry", "archer", "mounted_archer"):
    _base_rig, *_opts = UNITS[_role]
    for _culture in ("european", *CULTURES):
        _key = _role if _culture == "european" else f"{_role}_{_culture}"
        UNITS[_key] = (companies.regiment(_base_rig, _culture, _role), *_opts)
        PORTRAITS[_key] = PORTRAITS[_role]


for _era, _mounted in (
    ("ancient", ("cavalry",)),
    ("industrial", ("cavalry", "mounted_archer")),
    ("modern", ()),
):
    for _role in ("infantry", "archer", *_mounted):
        _source = f"{_role}_{_era}"
        _base_rig, *_opts = UNITS[_source]
        for _culture in CULTURES:
            _key = f"{_role}_{_culture}_{_era}"
            UNITS[_key] = (companies.field_uniform(_base_rig, _culture, _era), *_opts)
            PORTRAITS[_key] = PORTRAITS[_source]


# Fit the same actor for the map and the HUD, after era-specific choices
# of clothes, props and camera framing have been resolved.
for _key, _rig in ERA_CITIZENS.items():
    _actor = era_people.costume(_rig, _key)
    ERA_CITIZENS[_key] = _actor
    PORTRAITS[_key] = (_citizen_era_bust(_actor), *PORTRAITS[_key][1:])
for _key, (_rig, *_settings) in UNITS.items():
    _base = "mounted_archer" if _key.startswith("mounted_archer") else _key.split("_")[0]
    if issubclass(_rig, army.Mounted):
        class _Mounted(_rig):
            RIDER = era_people.costume(_rig.RIDER, _key)

            def __init__(self, *args, **kwargs):
                super().__init__(*args, **kwargs)
                self.horse.dress_for_travel()

        UNITS[_key] = (_Mounted, *_settings)
        PORTRAITS[_key] = (_unit_portrait(_base, _Mounted), *PORTRAITS[_key][1:])
    elif _base in ("archer", "infantry", "scout", "merchant") and _key not in ("scout", "merchant"):
        _actor = era_people.costume(_rig, _key)
        UNITS[_key] = (_actor, *_settings)
        PORTRAITS[_key] = (_unit_portrait(_base, _actor), *PORTRAITS[_key][1:])


def _register_signatures():
    # These rigs dress themselves. Keep them out of the culture costume pass.
    import signature_blades as blades
    import signature_horse_ship as mounted
    import signature_ranged as ranged

    def soldier(key, actor, bounds=SOLDIER_BOUNDS, height=1.14, size=0.86, heading=200):
        UNITS[key] = (actor, SOLDIER_ANIMS, bounds, CITIZEN_SCALE)
        PORTRAITS[key] = (partial(_soldier_bust, actor, heading), (0, 0, height), size, 6, True)

    soldier("infantry_romans", blades.Legionary)
    soldier("infantry_greeks", blades.Hoplite, ((-1.6, -1.6, 0), (1.6, 1.6, 2.1)), 1.17, 0.90, 214)
    soldier("infantry_japanese", blades.Samurai, height=1.095, size=0.84)
    soldier("infantry_spanish", blades.Tercio, ((-1.65, -1.65, 0), (1.65, 1.65, 2.55)), 1.13, 0.87)
    soldier("archer_british", ranged.Longbowman, height=1.16)
    soldier("archer_chinese", ranged.ChuKoNu, height=1.15, size=0.88)
    soldier("archer_russians", ranged.Streltsy, height=1.12, size=0.89)

    rider = "cavalry_french"
    UNITS[rider] = (mounted.Gendarme, SOLDIER_ANIMS, ((-1.9, -1.9, 0), (1.9, 1.9, 2.30)), CITIZEN_SCALE)
    PORTRAITS[rider] = (partial(_rider, mounted.Gendarme, 289), (0.105, -0.105, 1.587), 2.26, 10, True)

    ship = "warship_koreans"
    UNITS[ship] = (mounted.TurtleShip, {"idle": 6, "sail": 8, "attack": 8},
                   ((-1.67, -1.67, 0), (1.67, 1.67, 1.52)), 1.0)
    PORTRAITS[ship] = (partial(_boat_scene, mounted.TurtleShip, "sail", 0.25, 280),
                       (0, 0, 0.56), 2.78, 20, True)
    NO_SHADOW.add(ship)
    WATER_PORTRAITS.add(ship)

    import modern_signature_foot as foot
    import modern_signature_ships as fleet
    import modern_signature_vehicles as mech

    soldier("infantry_bersagliere", foot.Bersagliere, height=1.105, size=0.87, heading=251)
    soldier("infantry_evzone", foot.Evzone, height=1.085, size=0.84, heading=247)
    soldier("archer_legion_gunner", foot.LegionGunner, height=1.09, size=0.86, heading=199)

    for key, actor, half, top, heading, target, size, elevation in (
        ("warship_churruca", fleet.Churruca, 1.64, 1.42, 161, (-0.045, 0.045, 0.41), 2.91, 19),
        ("heavy_warship_yamato", fleet.Yamato, 1.97, 1.69, 282, (0.04, -0.04, 0.55), 3.46, 18),
    ):
        UNITS[key] = (actor, {"idle": 6, "sail": 8, "attack": 8},
                      ((-half, -half, 0), (half, half, top)), 1.0)
        PORTRAITS[key] = (partial(_boat_scene, actor, "sail", 0.25, heading),
                          target, size, elevation, True)
        NO_SHADOW.add(key)
        WATER_PORTRAITS.add(key)

    for key, actor, clips, half, top, heading, target, size, elevation in (
        ("cavalry_churchill", mech.Churchill, SOLDIER_ANIMS, 1.88, 1.25, 279, (0.014, -0.089, 0.542), 2.62, 15),
        ("cavalry_t34", mech.T34, SOLDIER_ANIMS, 1.86, 1.12, 170, (-0.436, 0.077, 0.47), 2.47, 14),
        ("catapult_type63", mech.Type63, SIEGE_ANIMS, 1.24, 1.30, 259, (-0.11, -0.05, 0.51), 1.79, 15),
        ("trebuchet_k9", mech.K9, SIEGE_ANIMS, 1.91, 2.20, 166, (-0.475, 0.118, 0.798), 2.94, 15),
    ):
        UNITS[key] = (actor, clips, ((-half, -half, 0), (half, half, top)), CITIZEN_SCALE)
        PORTRAITS[key] = (partial(_engine, actor, heading), target, size, elevation, True)


_register_signatures()


# Install one builder for both cameras, after era and culture inheritance.
# Each port is dressed facing the sea (+X), then turned as a complete scene.
def _register_quarters():
    import quarter_ancient
    import quarter_late
    import quarter_medieval
    import sanctuaries

    stages = [f"farm_{stage}" for stage in (*fields.STAGES, fields.PIGS) if stage != "ripe"]
    for age, module in (
        ("", quarter_medieval),
        ("ancient", quarter_ancient),
        ("industrial", quarter_late),
        ("modern", quarter_late),
    ):
        for culture in ("", "_mediterranean", "_asian"):
            suffix = culture + (f"_{age}" if age else "")
            if module is quarter_late:
                # Unlike the shared workshops, places of worship keep local
                # traditions through both later eras.
                def temple(c=culture, modern=age == "modern"):
                    sanctuaries.build(c[1:] or "european", modern)
                    building_finish.finish(bpy.context.scene)

                name = "temple" + suffix
                height = 4.6 if culture == "_asian" else 4.23 if not culture else 3.68
                STATIC[name] = (temple, (-1.61, -1.61, 0), (1.61, 1.61, height), True)
                aim, width = sanctuaries.PORTRAIT_FRAMING[name]
                PORTRAITS[name] = (temple, (0, 0, aim), width, 21, True)
            for kind in (*CULTURE_BUILDINGS, "university", *stages):
                name = kind + suffix
                if name not in STATIC:
                    continue
                if module is quarter_late and kind == "temple":
                    continue
                if suffix == "_asian" and kind in quarter_medieval.KEEP:
                    continue
                original, lo, hi, team = STATIC[name]
                top = max(hi[2], getattr(module, "TOPS", {}).get(name, 0))
                hi = (*hi[:2], top)

                def model(m=module, n=name, b=original):
                    m.build(n, b)
                    building_finish.finish(bpy.context.scene)

                STATIC[name] = (model, lo, hi, team)
                if name in PORTRAITS:
                    _, aim, width, elevation, tint = PORTRAITS[name]
                    aim, width = getattr(module, "PORTRAIT_FRAMING", {}).get(name, (aim, width))
                    PORTRAITS[name] = (model, aim, width, elevation, tint)

            name = "dockyard" + suffix
            if name not in PORTRAITS:
                continue
            local_name = "dockyard" + culture
            base = _era_attr(ERA_MODULES[age], local_name) if age else getattr(models, local_name)

            def dock(m=module, n=name, b=base):
                m.build(n, b)
                building_finish.finish(bpy.context.scene)

            def harbour(build=dock):
                build()
                models.portrait_water(1.5)

            for turn, degrees in DOCK_TURNS.items():
                key = f"dockyard_{turn}{suffix}"
                _, lo, hi, team = STATIC[key]
                top = max(hi[2], getattr(module, "TOPS", {}).get(name, 0))
                STATIC[key] = (lambda b=dock, d=degrees: models.rotated(b, d), lo, (*hi[:2], top), team)
            _, aim, width, elevation, tint = PORTRAITS[name]
            aim, width = getattr(module, "PORTRAIT_FRAMING", {}).get(name, (aim, width))
            PORTRAITS[name] = (harbour, aim, width, elevation, tint)


def _register_regional_yards():
    """Late libraries, universities and markets with open courts."""
    import library_asian
    import library_european
    import library_mediterranean
    import market_asian
    import market_mediterranean
    import quarter_late
    import university_asian
    import university_european
    import university_mediterranean
    from quarter_medieval import Yard

    def build(kind, culture, age, module, seed):
        p = Yard(culture, seed, 1.5)
        module.build(p, age == "modern")
        p.finish(kind, era=age)
        building_finish.finish(bpy.context.scene)

    # Height limit and deterministic dressing seeds for both eras.
    bounds = {
        "library": (3.4, 327, 527),
        "university": (3.6, 338, 538),
        "market": (2.8, 312, 513),
    }
    # European markets keep the clock hall and galleria in the civic modules.
    for kind, culture, module in (
        ("library", "european", library_european),
        ("library", "mediterranean", library_mediterranean),
        ("library", "asian", library_asian),
        ("university", "european", university_european),
        ("university", "mediterranean", university_mediterranean),
        ("university", "asian", university_asian),
        ("market", "mediterranean", market_mediterranean),
        ("market", "asian", market_asian),
    ):
        suffix = "" if culture == "european" else f"_{culture}"
        height, industrial_seed, modern_seed = bounds[kind]
        for age, seed in (("industrial", industrial_seed), ("modern", modern_seed)):
            name = f"{kind}{suffix}_{age}"
            model = partial(build, kind, culture, age, module, seed)
            STATIC[name] = (model, (-1.61, -1.61, 0), (1.61, 1.61, height), True)
            aim, width = quarter_late.PORTRAIT_FRAMING[name]
            PORTRAITS[name] = (model, aim, width, 21, True)


def _register_cities():
    import cities

    def register(name, model, level):
        height = (3.0, 3.64, 4.75)[level]
        STATIC[name] = (model, (-2.67, -2.67, 0), (2.67, 2.67, height), True)
        PORTRAITS[name] = (model, (0, 0, (0.82, 1.0, 1.48)[level]), 7.1, 27, True)

    # Early cities grow around a regional hall. Later ones model the whole
    # district at once, keeping the same streets and landmarks at each size.
    stages = ("", "_large", "_major")
    for culture in ("european", *CULTURES):
        suffix = "" if culture == "european" else f"_{culture}"
        for key, count in ((suffix + "_ancient", 1), (suffix, 2)):
            hall = STATIC["town_center" + key][0]
            for level, stage in enumerate(stages[:count]):
                register("town_center" + stage + key, partial(cities.build, hall, key, level), level)
        for era in ("industrial", "modern"):
            for level, stage in enumerate(stages):
                model = partial(cities.late, culture, era, level)
                register(f"town_center{stage}{suffix}_{era}", model, level)


# Aircraft: a squadron's planes, the airfield they fly from and the gun that
# shoots at them, one look for every culture. They come with the Industrial
# Age, so that look goes by the plain name, and the Modern Age has its own
# (industrial_air.py, modern_air.py). The planes (aircraft.py) are named for
# the age of their tier. Their clips show them parked, in flight, falling and
# down; only the first and the last stand on the ground and cast a shadow.
# The game stands parked ones on the airfield's apron, which is why its own
# sprite has none there and only its portrait does. It also turns the gun
# toward what it shoots at (`aims` in activity.py), over a picture of its
# emplacement without it (`anti_air_gun_pit`).
SKY_PORTRAITS = set()


def _register_air():
    import aircraft
    import industrial_air
    import modern_air
    import missile_silo

    STATIC["missile_silo"] = (missile_silo.build, (-1.56, -1.56, 0), (1.56, 1.56, 2.4), True)
    STATIC["missile_silo_empty_modern"] = (partial(missile_silo.build, loaded=False), *STATIC["missile_silo"][1:])
    STATIC["missile_rocket_modern"] = (missile_silo.rocket, *STATIC["missile_silo"][1:])
    PORTRAITS["missile_silo"] = (missile_silo.build, (0, 0, 0.85), 3.92, 23, True)

    for suffix, place in (("", industrial_air), ("_modern", modern_air)):
        STATIC["airfield" + suffix] = (place.airfield, *place.BOUNDS, True)
        STATIC["anti_air_gun" + suffix] = (place.anti_air_gun, *place.GUN_BOUNDS, True)
        STATIC["anti_air_gun_pit" + suffix] = (partial(place.anti_air_gun, gun=False), *place.GUN_BOUNDS, True)
        PORTRAITS["airfield" + suffix] = (place.airfield_busy, (0, 0, 0.62), 6.6, 24, True)
        PORTRAITS["anti_air_gun" + suffix] = (place.anti_air_gun, (0, 0, 0.42), 2.75, 21, True)
    for era, sheet in (("industrial", aircraft.BiplaneSheet), ("modern", aircraft.JetSheet)):
        name = f"squadron_{era}"
        UNITS[name] = (sheet, sheet.CLIPS, aircraft.BOUNDS, 1.0)
        PORTRAITS[name] = (sheet.portrait, (0, 0, 0), 1.62, -9, True)
        SKY_PORTRAITS.add(name)


_register_quarters()
_register_regional_yards()
_register_cities()
_register_air()


def _building_pass(scene, name):
    if name in WONDERS:
        import landmarks

        landmarks.dress(name)
    if (
        name in WONDERS
        or name.startswith(("gate_small_", "wall_post", "scaffold_", "merchant_camp"))
        or name
        in {
            "gate",
            "wall",
            "gate_industrial",
            "wall_industrial",
            "gate_modern",
            "wall_modern",
        }
    ):
        building_finish.finish(scene)


def render_static(out, name, meta):
    builder, lo, hi, team = STATIC[name]
    scene = kit.reset_scene()
    engine = scene.render.engine
    builder()
    _building_pass(scene, name)
    shadow = name not in NO_SHADOW
    ground = kit.shadow_ground() if shadow else None
    anchor, size = kit.frame_bounds(scene, lo, hi, SUPERSAMPLE, DENSITY)
    kit.render_to(os.path.join(out, f"{name}.png"))
    scene.render.engine = engine
    # The mask marks team colour and pads (see kit.render_mask_to).
    if team or kit.has_pads():
        kit.render_mask_to(os.path.join(out, f"{name}_mask.png"))
    if shadow:
        kit.render_shadow_to(os.path.join(out, f"{name}_shadow.png"), ground)
    meta[name] = {"anchor": anchor, "size": size, "team": team, "shadow": shadow}


def render_sheet(out, meta, key, make_rig, anims, bounds, scale):
    """Render every animation of a rig to `out/<key>/`.

    Eight headings per action, except the new people's movement clip.
    Keep the stride with the raw frames so post.py can set its timing.
    """
    scene = kit.reset_scene()
    rig = make_rig()
    rig.root.scale = (scale,) * 3
    shadow = key not in NO_SHADOW
    ground = kit.shadow_ground() if shadow else None
    # TAA at full density for the large meshes. Their final sheets are
    # reduced to fit WebGL2. Keep the first people's 2x sampling.
    original = isinstance(rig, people.Runner)
    ss = SUPERSAMPLE if original else 1
    anchor, size = kit.frame_bounds(scene, *bounds, ss, DENSITY)
    frames_dir = Path(out) / key
    frames_dir.mkdir(parents=True, exist_ok=True)
    motion = None
    anim_directions = {}
    extra = {}
    anims = dict(anims)
    if original:
        anims["walk"] = rig.WALK_FRAMES
        anim_directions["walk"] = rig.HEADINGS
        extra["walk"] = {"fps": rig.WALK_FPS, "stride": rig.STRIDE_TILES}
        scene.view_settings.look = "AgX - High Contrast"
        people_finish.finish(scene, rig, grid=True)
    else:
        unit_finish.finish(scene)
        if hasattr(rig, "stride_tiles"):
            anim_directions["walk"] = 16
            anims["walk"] = 16
            extra["walk"] = {"fps": 32 / rig.stride_tiles, "stride": rig.stride_tiles}
        elif "walk" in anims:
            motion = unit_finish.Road(rig)
            anim_directions["walk"] = 16
            anims["walk"] = 12
            if hasattr(rig, "roll_distance"):
                # Distance in the rig's coordinates, including any local
                # scale inside the rig. The client advances by map tiles.
                stride = rig.roll_distance * scale
                extra["walk"] = {"fps": 24 / stride, "stride": stride, "rolling": True}
                if key.startswith("trebuchet_"):
                    # The elevated barrels and plumes need taller cells.
                    # 15 x 8 poses fit a 10 x 12 grid at map resolution.
                    anims["attack"] = 15
                    extra["attack"] = {"columns": 10}
                elif "attack" in anims:
                    anims["attack"] = 16
                    extra["attack"] = {"columns": 8}
        if "sail" in anims:
            motion = unit_finish.Swell(rig, key)
            anim_directions["sail"] = 16
            anims["sail"] = 12
            extra["sail"] = {"fps": 12.0}
            if "attack" in anims:
                anims["attack"] = 16
                extra["attack"] = {"columns": 8}
    # More samples over the same action. 18 poses × 8 views fill a 12 × 12
    # atlas. Wide thrusts fit at higher resolution in 9 × 16, while overhead
    # cuts and raised pikes need the extra height per cell.
    if key == "citizen" or key.startswith("citizen_"):
        for action in ("mine", "sow", "reap", "saw", "hammer", "chop"):
            anims[action] = 18
            extra[action] = {"columns": 12}
        # The same short transition plays backwards when standing up.
        anims["kneel"] = 8
        extra["kneel"] = {"fps": 24.0, "columns": 8}
        if key == "citizen_industrial":
            anims["drill_kneel"] = 8
            extra["drill_kneel"] = {"fps": 24.0, "columns": 8}
        if key in ("citizen_industrial", "citizen_modern"):
            anims["service"] = 18
            extra["service"] = {"fps": 27.0, "columns": 12}
    if key in ("catapult_ancient", "trebuchet_ancient", "trebuchet"):
        anims["attack"] = siege.THROW_FRAMES
        extra["attack"] = {"columns": 12, "fps": 16.0}
    if key in SWORD_RIDERS or key in BOW_SHOTS or key in MOUNTED_STRIKES or key in SLINGERS:
        anims["attack"] = 18
        extra["attack"] = {"columns": 12}
    if key in MARKSMEN or key in BAYONETS:
        anims["attack"] = 18
        extra["attack"] = {"columns": 12 if key.startswith("mounted_") else 9}
    if key in MELEE_FOOT:
        anims["attack"] = 18
        extra["attack"] = {"columns": 12 if key in ("infantry_japanese", "infantry_spanish") else 9}
    # Keep the original beat: a second for soldiers, a second and a
    # half for ships and traders. Wide land rigs get wider cells.
    if "sail" in anims:
        anims["idle"] = 18
        extra["idle"] = {"fps": 12.0, "columns": 12}
    elif "walk" in anims:
        trader = key.startswith(("merchant", "caravan"))
        wide = key.startswith(("cavalry", "mounted_archer", "caravan", "catapult", "trebuchet"))
        anims["idle"] = 12
        extra["idle"] = {"fps": 8.0 if trader else 12.0, "columns": 8 if wide else 12}
    if "fish" in anims:
        anims["fish"] = 18
        extra["fish"] = {"fps": 11.25, "columns": 12}
    if key == "archer_british":
        anims["attack"] = 18
        extra["attack"] = {"columns": 12}
    if "row" in anims:
        anims["row"] = 18
        # The shared siege transport has a one-second sail cycle.
        extra["row"] = {"fps": 18.0 if key == "afloat" else 22.5, "columns": 12}
    if "chop" in anims and type(rig)._chop is woodcutting.chop:
        anims["chop"] = woodcutting.FRAMES
        extra["chop"] = {"fps": woodcutting.FPS, "columns": 16}
    scene.render.image_settings.compression = 32
    copies = heading_grid.setup(scene, ground)
    # Aircraft cast a shadow only where they stand on the ground.
    grounded = getattr(rig, "GROUNDED_CLIPS", tuple(anims))
    for anim, count in anims.items():
        dirs = anim_directions.get(anim, 8)
        heading_grid.bake(scene, rig, copies, anim, count, dirs, frames_dir, ground if anim in grounded else None, motion)
    entry = {
        "anchor": anchor,
        "size": size,
        "team": True,
        "shadow": shadow,
        "directions": 8,
        "animations": anims,
        "scale": scale,
    }
    entry["supersample"] = ss
    entry["grid"] = [heading_grid.COLUMNS, heading_grid.ROWS]
    entry["animation_directions"] = anim_directions
    entry["animation_extra"] = extra
    if hasattr(rig, "GROUNDED_CLIPS"):
        entry["grounded"] = list(grounded)
    if hasattr(rig, "planform"):
        rig.planform(str(frames_dir / "planform.png"))
    meta[key] = entry


def render_citizen(out, meta, culture="european"):
    key = "citizen" if culture == "european" else f"citizen_{culture}"
    render_sheet(out, meta, key, CITIZENS[culture], CITIZEN_ANIMS, CITIZEN_BOUNDS, CITIZEN_SCALE)


def render_doodads(out, meta):
    """Render every biome's ground details (doodads.py) to
    `out/doodads/<biome>_<name>.png`, each with its shadow pass and no
    mask: they have no team colour and no pads. They are rendered straight
    at their own density (`doodads.DENSITY`), all in one frame size."""
    folder = os.path.join(out, "doodads")
    os.makedirs(folder, exist_ok=True)
    biomes = {}
    for biome, items in doodads.DOODADS.items():
        biomes[biome] = []
        for name, builder, across, top in items:
            scene = kit.reset_scene()
            dims = doodads.build(builder, across, top)
            print(f"[art] doodad {biome}_{name}: " + " x ".join(f"{v:.2f}" for v in dims) + " tiles", flush=True)
            ground = kit.shadow_ground()
            anchor, size = kit.frame_bounds(scene, *doodads.BOUNDS, SUPERSAMPLE, doodads.DENSITY)
            stem = os.path.join(folder, f"{biome}_{name}")
            kit.render_to(stem + ".png")
            kit.render_shadow_to(stem + "_shadow.png", ground)
            biomes[biome].append({"name": name, "anchor": anchor, "size": size})
    meta["doodads"] = {"density": doodads.DENSITY, "biomes": biomes}


def render_portraits(out, meta, names=None):
    folder = os.path.join(out, "portrait")
    os.makedirs(folder, exist_ok=True)
    paintings = Path(__file__).resolve().parents[1] / "leader_portraits"
    # Merge with portraits rendered earlier, so a partial run keeps the rest.
    # Drop portraits whose subject no longer exists (removed leaders).
    info = {k: v for k, v in meta.get("portraits", {}).get("subjects", {}).items() if k in PORTRAITS}
    for name, (builder, target, size, elevation, team) in PORTRAITS.items():
        if names is not None and name not in names:
            continue
        if name.startswith("leader_") and (paintings / f"{name}.png").is_file():
            # post.py installs the finished painting, with no sky or team mask.
            info[name] = {"team": False, "painted": True}
            continue
        scene = kit.reset_scene()
        engine = scene.render.engine
        builder()
        _building_pass(scene, name)
        if (name in UNITS and name not in ("scout", "merchant")) or name in ERA_CITIZENS or name.startswith("scholar"):
            unit_finish.finish(scene)
        if name in WATER_PORTRAITS:
            _no_cut()
            models.portrait_water()
        elif name not in SKY_PORTRAITS:
            models.portrait_ground()
        kit.frame_portrait(scene, target, size, PORTRAIT_AZIMUTH, elevation, PORTRAIT_PX * SUPERSAMPLE)
        stem = os.path.join(folder, name)
        kit.render_to(stem + ".png")
        scene.render.engine = engine
        if team:
            kit.render_mask_to(stem + "_mask.png")
        info[name] = {"team": team}
        if name in SKY_PORTRAITS:
            info[name]["aloft"] = True
    meta["portraits"] = {"size": PORTRAIT_PX, "subjects": info}


def main():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    if not argv:
        sys.exit("usage: blender -b -P render_all.py -- <out_dir> [name ...]")
    out, only = os.path.abspath(argv[0]), set(argv[1:])
    os.makedirs(out, exist_ok=True)
    meta_path = os.path.join(out, "meta.json")
    meta = {}
    if os.path.exists(meta_path):
        with open(meta_path) as f:
            meta = json.load(f)
    meta["_config"] = {"supersample": SUPERSAMPLE, "density": DENSITY}

    for name in STATIC:
        if not only or name in only:
            started = time.time()
            render_static(out, name, meta)
            print(f"[art] {name}: {time.time() - started:.1f}s", flush=True)
    for culture in ("european", *CULTURES):
        key = "citizen" if culture == "european" else f"citizen_{culture}"
        if not only or key in only or "citizens" in only:
            started = time.time()
            render_citizen(out, meta, culture)
            print(f"[art] {key}: {time.time() - started:.1f}s", flush=True)
    for key, rig in ERA_CITIZENS.items():
        if not only or key in only or "citizens" in only:
            started = time.time()
            render_sheet(out, meta, key, rig, CITIZEN_ANIMS, CITIZEN_BOUNDS, CITIZEN_SCALE)
            print(f"[art] {key}: {time.time() - started:.1f}s", flush=True)
    if not only or "afloat" in only or "units" in only:
        render_sheet(out, meta, "afloat", transport.Transport, {"row": 18}, transport.BOUNDS, 1.0)
    for key, (make_rig, anims, bounds, scale) in UNITS.items():
        if not only or key in only or "units" in only:
            started = time.time()
            render_sheet(out, meta, key, make_rig, anims, bounds, scale)
            print(f"[art] {key}: {time.time() - started:.1f}s", flush=True)
    if not only or "doodads" in only:
        started = time.time()
        render_doodads(out, meta)
        print(f"[art] doodads: {time.time() - started:.1f}s", flush=True)
    # `portrait:<name>` renders one portrait; `leaders` all leader portraits.
    wanted = {n.split(":", 1)[1] for n in only if n.startswith("portrait:")}
    unknown = wanted - PORTRAITS.keys()
    if unknown:
        sys.exit(f"unknown portraits: {sorted(unknown)}")
    if "leaders" in only:
        wanted |= {n for n in PORTRAITS if n.startswith("leader_")}
    if not only or "portraits" in only or wanted:
        started = time.time()
        names = None if not only or "portraits" in only else wanted
        render_portraits(out, meta, names)
        print(f"[art] portraits: {time.time() - started:.1f}s", flush=True)

    with open(meta_path, "w") as f:
        json.dump(meta, f, indent=2, sort_keys=True)


if __name__ == "__main__":
    main()
