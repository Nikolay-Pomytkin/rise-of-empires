# Art pipeline

The game's world art is rendered from 3D and baked to 2D sprites. Buildings, resource nodes and citizens are 3D models. Blender renders them from the game's fixed isometric camera, with the sun's shadows caught on a ground plane, then a Python pass adds the shadows and team colours and packs them for Bevy. Terrain textures are generated in the Python pass.

Rendering everything from one camera with one set of lights keeps perspective and lighting consistent between buildings and units, and the game only ever draws sprites and a few terrain meshes, which keeps the WebGL2 build light.

The same pass also renders the HUD portraits: close-ups of each unit, building and resource from the game camera's side, on a painted sky.

## Requirements

- Blender 5.x (`brew install --cask blender`). It runs headless; Eevee works on a Mac's built-in GPU.
- Python 3 with `numpy` and `Pillow`.

## Review units

See [Unit review](../../docs/miniatures.md) for the full roster, in-game checks and browser packing checks.

### Signature units

The nine keys in `shared::SignatureArt` name both the field rig and its portrait. The models live in `signature_blades.py`, `signature_ranged.py` and `signature_horse_ship.py`. Register them after the regional costumes. A shot starts on the release frame. Check the weapon tip against `client/src/arrows.rs` if you change a bow, gun or prow.

To rebuild just the Legionary from the repository root, use fresh output directories. Pass the same key to both fall commands to preserve other units in the index. Skip the fall commands for ships.

```sh
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/render_all.py -- target/legion infantry_romans portrait:infantry_romans
python3 tools/art/post.py target/legion --only infantry_romans portrait:infantry_romans
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/falls.py -- target/legion-falls infantry_romans
python3 tools/art/blender/falls.py target/legion-falls infantry_romans
python3 tools/art/roster_review.py target/roster.html --check
```

The [slow-motion comparison](../../docs/human-motion.png) shows the old and new worker and infantry poses. Each row plays one complete cycle in the same time.

Before baking changes to arms or weapons, check all worker and foot melee poses, including the midpoints and the loop seam. These checks run without rendering.

```sh
blender -b --factory-startup --threads 1 --python-exit-code 1 -P tools/art/blender/test_citizen_work.py
blender -b --factory-startup --threads 1 --python-exit-code 1 -P tools/art/blender/test_melee.py
```

### Horses

The riding and chariot teams, paddocks, stall heads and rare horse sites share the contours in `blender/horse_model.py`. Keep the soles on the trot targets and the bridle rings at the ends of the reins. The stable animation turns each ear independently. Check both stride lengths after changing a joint.

```sh
blender -b --factory-startup -t 1 --python-exit-code 1 -P tools/art/blender/test_horse_model.py
```

### Vehicles on land

The [travel comparison](../../docs/vehicle-motion.webp) uses the packed sheets on a moving road. The left column samples the previous animation clock and the right column samples the same travel by distance. The [recoil comparison](../../docs/vehicle-recoil.webp) plays at half speed.

A rig with `roll_distance` reports the ground covered by one loop in model units. `render_sheet` applies the map scale to get the walk's `stride` in tiles and sets `rolling: true`. The client selects the nearest pose from signed travel. The wheels can stop at any angle. For guns that rock about the axle, subtract the carriage pitch from the wheel rotation. For tracks, use a whole number of links per loop and choose the spacing to match a road wheel revolution.

After packing, check axle heights, wheel rotation, track contact and recoil against the saved metadata without rendering.

```sh
blender -b -t 2 --factory-startup --python-exit-code 1 -P tools/art/blender/test_running_gear.py
```

### Resting units

Land units use 12 idle poses per heading. Soldiers and citizens play at 12 fps, traders at 8 fps. Ships play 18 at 12 fps. These are the base rates before the client varies the pauses of waiting workers, merchants and mules. The first pose of a heading can be halfway across an atlas row. Read the column count separately from the number of poses in the heading.

Check the loop boundary, hands and grips on the human rigs and the return to travel or fire on the engines.

```sh
blender -b -t 2 --factory-startup --python-exit-code 1 -P tools/art/blender/test_idles.py
```

### Casualties

After changing a person, horse or land vehicle, bake the one-shot clips in a fresh output folder. The Blender step skips already completed headings by rig, so remove the changed rig's raw subfolder before reusing a folder. Keep every rig in this folder when packing the complete index.

```sh
blender -b -t 2 --factory-startup --python-exit-code 1 -P tools/art/blender/test_falls.py
blender -b -t 2 --factory-startup --python-exit-code 1 -P tools/art/blender/test_wrecks.py
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/falls.py -- target/falls
python3 tools/art/blender/falls.py target/falls
python3 tools/art/roster_review.py target/roster.html --check
```

The generated `client/assets/data/falls.json` uses the same sheet keys as `art.roe`. Each entry adds two textures when its living look loads. The [review gallery](../../docs/reviews/graphics-200/) includes windowless capture commands.

Each fall plays 15 poses at 26 fps. Kneeling workers and gunners have seven extra poses per heading. They play these first and join the standing fall at pose 7. Both paths reach the ground at pose 14 after 7/13 of a second. In the roster viewer, choose **Fall**, **Fall from work** or **Fall from aim**. When leaving a job alive, the saw and drill workers play their kneeling clip backwards before walking.

The siege engines, tanks and armoured car use the same fall sheets. In `wrecks.py` the near wheel breaks loose on a wheeled carriage and a turret slips off its ring on a tracked vehicle. The client fades the markings and adds smoke for the rest of the five seconds the wreck can stay in view. If the sheet is still loading, the last visible sprite tilts and smokes instead.

## Ranged combat

Run `python3 tools/art/combat/bake.py` from the repository root to rebuild `client/assets/sprites/combat.png`. The sheet packs 24-frame siege, shell and water impacts, smaller strike and discharge clips, a shell's burst among aircraft, what a burning aircraft trails, and five projectile stills. Keep the layout in sync with `client/src/arrows/effects.rs`. Each frame has a three-pixel transparent margin for linear sampling.

The ground or contact point is halfway across and 70% down each cell. The burst in the air and the burning have no ground, and their middle is the cell's. The muzzle flash points right from a quarter of the way across and halfway down. Land guns already fire in their attack sheets. If the models change, check their first-frame barrel positions in `client/src/arrows.rs` against the baked art.

## Building activity

The map keeps the original building sprite and its pick bounds. Blender moves the horse rig, tagged wheel vertices, cloth and people in the actual lot so the fences, eaves and shadows cover them correctly. The packer keeps a soft mask around the full range of motion, with two transparent texels around each animation cell. The furnace glow and plume sheets are shared across eras.

Run from the repository root. Keep the raw directory until you have packed every look.

```bash
blender -b --factory-startup -t 2 --python-exit-code 1 -P tools/art/blender/test_towns.py
blender -b --factory-startup -t 3 --python-exit-code 1 -P tools/art/blender/activity.py -- target/activity
python3 tools/art/pack_activity.py target/activity
cargo test --locked -p client render::activity
```

For a retake, append individual look names such as `market_asian_modern` to the Blender command. Pass the same names after `--only` to the packer to preserve the other entries in `client/assets/activity/clips.json`. The client reads the manifest at compile time. It advances clips on the match clock, requests sheets on first sight and uses the original art when scenery is off.

Both windsocks and the shared smoke plume loop in 80 ticks. The Modern airfield's aerial turns in 96. Each tick shows a different pose. Keep the windsocks clear of the parked aircraft and against a solid background so the inset covers the resting pose. To retake just these clips, render `airfield airfield_modern airfield_modern_aerial` and pass `--only airfield airfield_modern airfield_modern_aerial smelters` to the packer. The packer draws the smoke and hearth itself.

Pigs, market workers and stable horses advance one pose per match tick. Their loops last 48, 112 and 144 ticks respectively. `fields.pig` records each animal's joints and vertex ranges in the pen mesh. `activity.pigs` moves only those ranges and adds the small facial details. The packer includes the original pose in the mask and reserves separate palette entries for opaque pixels and the soft perimeter, so the old pigs stay covered. Rebuild all eight looks without touching the static farms with these commands.

```bash
pens=(farm_pigs{,_asian,_mediterranean,_ancient,_asian_ancient,_mediterranean_ancient,_industrial,_modern})
blender -b --factory-startup -t 2 --python-exit-code 1 -P tools/art/blender/test_pigs.py
blender -b --factory-startup -t 2 --python-exit-code 1 -P tools/art/blender/activity.py -- target/pens "${pens[@]}"
python3 tools/art/pack_activity.py target/pens --only "${pens[@]}"
```

An anti-air gun is an inset too, but its 32 cells are headings, and the client shows the one toward what the gun shoots at, scenery or not. It lies over a picture of the emplacement alone (`anti_air_gun_pit`, in the same frame as `anti_air_gun`, which is the whole of it for a site being placed). Its moving part wears team colours, so it has a second sheet for them, `<name>_team.png`. It is packed at three pixels to the world's, as sharp as the emplacement, where the others have two.

## Rebuild the building sets

Rebuild a set with Bash from the repository root. Choose `ancient`, `medieval`, `late`, `cities`, `sites`, `walls`, `aircraft` (the airfield and the anti-air gun) or `wonders`. The cities set covers all 27 combinations of architecture and size. The `sites` group includes the foundation, timber frame and full scaffold for each footprint from 2×2 through 6×6.

```bash
set -e
group=medieval
names=($(python3 tools/art/buildings.py "$group"))
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/render_all.py \
  -- "target/architecture/$group" "${names[@]}"
python3 tools/art/post.py "target/architecture/$group" --only "${names[@]}"
python3 tools/art/check_buildings.py client/assets
```

For changed buildings or worksites, rebuild the lighting maps for the same keys as the map sprites. For changes to flag geometry or lot orientation, regenerate the wind coordinates as well.

```bash
sites=($(python3 tools/art/buildings.py sites | grep '^scaffold_'))
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/sunlight.py \
  -- client/assets/sunlight "${sites[@]}"
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/wind.py \
  -- client/assets/data/wind.json
```

`Lot.flag` tags the cloth vertices before the lot mesh is finished. A separate flag object can store `wind_panel` with its two top corners and drop in object-local coordinates. The exporter projects both styles from the game camera. Each panel in `wind.json` stores its projected frame and a bottom-up bit mask of visible cloth, one bit per world pixel starting at the left of the frame. A vertex moves only when it and all eight neighbours hit that flag. This pins the outline and any foreground objects. Keep wall-mounted trim rigid.

Both the base and team layer use the same mesh, with a one-pixel grid across each panel. Keep a fixed row and column on each side so triangles cannot pull on the surrounding building. The match clock drives folds and shading. Rebuild the wind data if a change affects what sits in front of a flag.

The street edge belongs to the building mesh. `medieval_asian.Lot.foundation` chooses the builder before the mesh is finished. The two cameras, moving shadows and harbour reflections see the same details.

- `cities.late` builds the Industrial and Modern districts with `city_european`, `city_mediterranean` and `city_asian`. Keep the streets, fountain and two flag sockets in place as each skyline grows through Small, Large and Major. Only the first two sizes have medieval counterparts.
- `cities._forecourt` works on the outer five-tile block once the houses and market are in place. Keep both approaches open at all three city sizes. The smaller regional hall inside the block has its own ground.
- The late European markets use the halls in `industrial_civic` and `modern_civic` with details from `quarter_late`. The other two cultures use `market_asian` and `market_mediterranean`. Keep the street open at the coordinates in `activity.AISLES` so the two traders can face each other.
- `render_all._register_regional_yards` registers the late libraries in `library_european`, `library_mediterranean` and `library_asian` for both cameras. Rest the desk and shelves on the floor at z = 0.30 in `library_foundation._reading_court`. Leave the two street sides open so players can see the book, atlas or scroll.
- The late campus modules `university_european`, `university_mediterranean` and `university_asian` build around `civic_foundation._lecture_court`. Keep both wings behind the seats. Check the empty benches and the six readers from the game camera.
- Libraries, markets and stables use individual foundation modules. `civic_foundation.py` also dresses temple steps.
- `yard_foundation.py` follows the training lanes, workshop doors and fortress walls. `workshop_foundation.py` covers fields and resource buildings. Use an independent seed for the field edge so the bank stays fixed when the crop changes.
- `quay_foundation.py` handles the dockyard, oil well and refinery. Keep the loading edge landward of the slip. The registry rotates the finished dock into four orientations.

Keep walking surfaces level with the existing actors. When changing ground visible in an activity sheet, rebake that sheet with the building so the moving parts blend into the floor. Check the full lot in the selection portrait, including the nearest step and the roof overhang.

The model registry applies the quarter builders after resolving inherited looks. Each builder receives a manifest key and a callable for the original local model. Some lots use that model as a starting point for new structures, others replace it. The same builder supplies the portrait. `TOPS` and `PORTRAIT_FRAMING` can adjust the two cameras independently. Model a dock with water toward +X, then let the registry rotate the entire assembly. Keep the six seasonal farm frames together for a common crop. All university models use `medieval_asian.BENCHES` at a seat height of 0.289 tiles.

`building_finish.py` sets the architecture's daylight, material variation and grain at bake time. `landmarks.py` adds details to each wonder. The curved wall strips use the same materials in even light. When changing wall materials, also run the two commands listed in `blender/bake_wall_strips.py`.

The university workplace supplies the number of occupied seats. The empty benches belong to the building. Six transparent groups at the same ground origin show occupancy while animated readers are loading or when both the day cycle and scenery are off. Each late era shares one animated sheet across the three cultures. When moving the benches, rebuild all six groups and rerun `blender -b --factory-startup -P tools/art/blender/readers.py -- client/assets/sunlight` for the animated sheets and seat positions.

## Run it

From the repo root:

```bash
# 1. Render raw supersampled images and team masks.
/Applications/Blender.app/Contents/MacOS/Blender -b --factory-startup \
  -P tools/art/blender/render_all.py -- target/art/raw

# 2. Shadows, team colours, packing and terrain textures.
python3 tools/art/post.py target/art/raw

# 3. Optional: compose a test scene without starting the game.
python3 tools/art/preview.py   # writes target/art/preview_scene.png
```

To re-render only some assets, list them after the output folder, e.g. `-- target/art/raw town_center tree_0`, or `-- target/art/raw portraits` for just the portraits, or `-- target/art/raw doodads` for the ground details. `portrait:<name>` renders a single portrait, e.g. `-- target/art/raw granary portrait:granary`. A plain `post.py` run rebuilds everything from the raw folder, which then needs every render. To process only what you re-rendered, name it: `python3 tools/art/post.py target/art/raw --only granary granary_asian portrait:granary` (a unit by its sheet key, e.g. `catapult`). That writes only those images and replaces or adds only their lines in `art.roe`, so it also works with a raw folder holding nothing but them. `--only doodads` rebuilds the three ground-detail atlases and the `doodads` section of `art.roe`.

**Eras.** The game has four eras (`techs.roe`), and art may have a look per era: the era's `art` key goes after the culture (`town_center_asian_industrial`, `barracks_modern`, `infantry_ancient`). Today's art is the Middle Ages' look, whose key is none. Anything without a look of its own in an era is drawn with the plain one, so an era's art can come one building at a time.

Each era's looks are built in modules of their own, listed under the era's key in `ERA_MODULES` in `render_all.py` (`industrial.py` for buildings, `industrial_units.py` for units). A module defines only what the era has:

- **Buildings:** an era with a single model for a building uses the plain key (`barracks_industrial`) for all cultures. When regional models exist, the plain key (`town_center_industrial`) is European and the other two include the culture before the era (`town_center_asian_industrial`, `town_center_mediterranean_industrial`). The game draws a culture's own look first, then the era's shared one, then the culture's plain look. `TOPS` gives a taller look its height, and `PORTRAIT_FRAMING` its portrait's target and size.
- **Units:** `UNITS` maps a line's sheet (`infantry`) to the era's rig, rendered as `infantry_industrial` with the plain one's animations, bounds and portrait pose (`UNIT_BOUNDS` and `UNIT_ANIMS` where they differ). `Citizen` is the rig every culture's citizens wear in the era (`citizen_industrial`); `Citizen_mediterranean` and `Citizen_asian` are a culture's own dress (`citizen_mediterranean_ancient`), as in Antiquity, whose modules (`ancient_european.py`, `ancient_mediterranean.py`, `ancient_asian.py`, `ancient_units.py`, `ancient_engines.py`, `ancient_citizens.py`) give every culture its own buildings and citizens.
- **Other sprites:** `LOOKS` maps a static sprite outside the buildings (a wall's pieces, the merchant's camp) to the era's builder, rendered as `wall_post_industrial` in the plain one's bounds (`LOOK_BOUNDS`, or `TOPS`, where it needs more room) and with its team layer or none, and `PORTRAIT_LOOKS` does the same for portraits (`wall`, `gate`). The game draws them in their owner's era, every culture alike, and loads them with the era.
- **Materials:** an era's palette (`industrial.mats()`) names its materials its own way (`ind_brick`), because `kit.paint` keeps one material per name: asking for `brick` with other colours would return the old one.

Render and process era looks by name like any other: `-- target/art/raw town_center_industrial infantry_industrial portrait:town_center_industrial`, then `post.py target/art/raw --only town_center_industrial infantry_industrial citizen_industrial portrait:town_center_industrial`. `post.py` takes an era look's settings from its plain one (`asset_cfg`, `unit_cfg`), crops a farm's stages per culture and era, and writes era citizens under `citizens` by what their name adds (`industrial`).

Raw renders go to `target/art/` (ignored by git). The outputs that ship are committed:

- `client/assets/sprites/{buildings,resources,units,terrain,doodads,ui,portraits}/*.png`
- `client/assets/data/art.roe`: the manifest the client reads (sizes, anchors, sheet layout). It is generated, so don't edit it by hand. `cargo test -p client` checks that it parses and that every image it lists exists.

## How it fits the game

| Setting | Value | Where |
|---|---|---|
| Grid step on screen | 64 × 32 world px (2:1) | `client/src/iso.rs`, `kit.TILE_W/H` |
| Camera | orthographic, pitch 60°, yaw −45° | `kit.CAM_ROT` |
| Axes | Blender X = sim x, Blender Y = sim z, Z = up, 1 unit = 1 tile | |
| Texture density | 3 texture px per world px (crisp at full zoom-in) | `render_all.DENSITY` |
| Largest sheet | 2048 px a side (WebGL2's guaranteed texture size); a unit whose sheets would be bigger (the warship, the soldiers) is resampled to fit and gets its own lower `density` in `art.roe` | `post.MAX_SHEET` |
| Portraits | 192 px square | `render_all.PORTRAIT_PX` |
| Terrain | 120 texels per tile, repeating every 12 tiles | `post.TEXELS_PER_TILE` |
| Lighting | sun about 56° up from the upper left (shadows two thirds as long as things are tall), daylight sky fill, bounce, screen-space ambient occlusion; AgX tone mapping | `kit.SUN_ROT`, `kit.reset_scene` |
| Supersampling | rendered at 2× then filtered down | `render_all.SUPERSAMPLE` |
| Facing | 16 directions for movement, 8 for other clips, 0 = +x, counter-clockwise | `Citizen.face`, `presentation::direction_index` |
| Team colours | any: a `team` layer tinted at runtime (eight to choose from) | `post.team_layer`, `render::TEAM_RGB` |
| Water line | Z = 0; boats are modelled above it, and a holdout disc hides what dips below (oar blades, a sinking net) | `models.water_cut`, `kit.holdout` |

Materials from `kit.paint` carry a fine bump, and `kit.box` bevels its edges a little so they catch the light. Building helpers (tiled roofs, masonry, windows, doors, props) live in `kit.py` and the Buildings section of `models.py`.

Anchors in `art.roe` give the pixel where the model's ground origin lands, so the client places each sprite exactly on its sim position. Each sprite also has a `footprint`: the selection-ring width, derived from the ground radius in `post.ASSETS_CFG`. Make that radius cover anything baked onto the ground (like dirt patches), or the ring hides under the sprite. Everything that stands on the map shares one depth order (closer to the camera draws in front), so units walk behind buildings and trees correctly.

## The look

The art aims to look like photographs of models: real proportions, real materials and real shadows, without a paint filter.

- **Materials** (`kit.paint`) vary each colour gently with noise toward a darker tone and give it a fine bump, as weathering, grain and uneven dye do.
- **Shadows**: every land asset is rendered a third time over a white ground plane (`kit.shadow_ground`, `kit.render_shadow_to`). `post.cast_shadow` compares the plane with its unshaded brightness and lays the difference under the sprite as a soft, cool shadow, at most 0.45 opaque. That keeps it under the client's occlusion test, which wants alpha over 0.5. Things on the water (`render_all.NO_SHADOW`) cast none. Each sprite's own bounds, without its shadow, go in `art.roe` as `pick`, so clicks pick the building and not its shadow.
- **Ground pads** (`kit.fading_pad`): the trodden earth under a building covers its footprint and no further, softened just inside the walls, since the game runs a ring of road right up to them; the scree round a mountain's foot fades out raggedly into the terrain. The mask pass marks them in green (team colour stays white), and the shadow pass hides them, so the shadow beneath a pad's faded edge is still measured. A sprite's `pick` box leaves its pad out. The mask pass renders with the Standard view transform: tone mapping would turn its flat white into 0.81 and weaken team colour.
- **Farm fields** (`blender/fields.py`): furrowed soil and real crop geometry (wheat stalks and ears, rice hills and panicles, vines with leaf cards and grapes, an olive tree), in the five stages of a season (`fields.STAGES`). `farm` is the ripe field; the other stages add their name (`farm_sprouting_asian`). `post.py` crops every stage of a culture's farm to one shared frame (`frame_group`) so the game can swap them in place. A farm that keeps pigs (`farm_pigs`, `farm_pigs_asian_ancient`…) is a sixth look in the same frame, not a stage: each farm builder, asked for `fields.PIGS`, draws `fields.pig_pen` where its crop would be (churned mud, a wallow or two, a low plank sty in the back corner, a feed trough, a bed of straw with a sow and her piglets, and pink, pale, ginger and black pigs standing, rooting and lying, drawn a little bigger than life, `PIG_SIZE`, kept off the farm's own things and its two workers' spots), and anything else it grows (vines, rice) growing. Crops stay about knee-high: the game draws a field flat under the units standing in it.
- **Trees** (`blender/flora.py`): limbs under thousands of small leaf cards, alpha-cut into leaves, needles or palm leaflets, with per-card tint and snow on upward faces in winter. Three species per biome: oak, birch and spruce (temperate), snowy conifers (winter), date palm, acacia and a pair of palms (desert). A forest tile's sprite is a grove of two or three of them (`flora.grove`, `GROVES`): `tree_<n>`, `tree_<n>_winter`, `tree_<n>_desert`, the biggest at the back and smaller ones in front, so a forest closes into one canopy.
- **Mountains** use three profiles on the same three-tile resource footprint. In `blender/alpine.py`, crest and spur profiles form connected ridges, with fractured rock faces, scree and small conifers at the foot. Slope, shelter and elevation control the snow on temperate and winter peaks. The desert keeps the banded sandstone crags in `blender/terra.py`. Rebuild the sunlight maps along with the sprites whenever the geometry changes.
- **Rare sites** (`blender/rares.py`, listed in its `RARES`): sixteen 2 × 2 tile patches a merchant camps beside, one look everywhere and no team colour, each kept inside its footprint and low (under half a tile, about a tile and a half for the papyrus and rubber trees), and told apart at a glance mostly by colour and shape: a rail-fenced paddock with a bay, a chestnut and a grey horse (`rare_horses`), white salt pans and cones of salt with a rake (`rare_salt`), chilli rows bright with red and orange pods and two baskets of ground spice (`rare_spices`), brown rock streaked with verdigris and lumps of copper (`rare_copper`), a white veined outcrop cut into blocks (`rare_marble`), papyrus round a dark pool (`rare_papyrus`), pelts laced in pole frames and a heap of furs (`rare_furs`), cotton bursting white (`rare_cotton`), dark rock with violet and blue crystals (`rare_gems`), staked vines with purple bunches and barrels (`rare_wine`), mulberry bushes and woven trays of cocoons (`rare_silk`), rust-red rock and dark ore (`rare_iron`), pale rock crusted yellow round two vents (`rare_sulphur`), a black seam and heaps of coal (`rare_coal`), tapped rubber trees with their cups (`rare_rubber`) and grey rock crusted yellow-green, with no glow (`rare_uranium`). `rare_hidden`, plain grey rubble, is a site before a player's age reveals it. Rocks and minerals mix a crust into the rock material by noise (`rares._crusted`, `_marble`, `_seam`); the many small parts (pods, bolls, grapes, cocoons, lumps, crystals) are one mesh each, coloured per part (`rares.Batch`). Each site has a ground pad and a cast shadow like the oil seep, is kept at 2 texture pixels per world pixel (`post.SPRITE_DENSITY`, `post.RARE_SITES`), and, all but the hidden one, a portrait framed close for the game's icons and tooltips.
- **People** use the surfaces in `blender/citizen_sculpt.py` and the stride solver in `blender/stride_study.py`. The [five medieval figures](../../docs/medieval-people.md) are built in `blender/medieval_people.py`. The other eras and riders fit these surfaces to their own clothing, tools and poses in `blender/era_people.py`. Rebuild the matching portrait with each map look.
  - `blender/heading_grid.py` renders eight views of a pose at once. Each movement pose takes two grids. The raw metadata records the supersampling and heading count for each bake. The packer keeps one common crop across a clip's base, team and silhouette layers.
  - `blender/unit_finish.py` adds warm key light, cool sky light, wood grain and textile shading. Ships carry a waterline wake independent of their roll. Wheeled vehicles throw a few grains of gravel as they move.
  - Builders do one of two animations: `saw`, kneeling on one knee and sawing the end off a plank laid across two blocks, with sawdust falling from the cut; or `hammer`, standing at a trestle, the left hand on its plank, nailing it. The client picks one per builder and site (`presentation::builder_anim`).
  - A citizen in combat raises a short wooden mallet and guards with the free hand. Every look uses the same `attack` timing as foot melee. The mallet lands on frame 9 of 18 at 27 fps. Check grip, contact, planted feet and hidden work tools with `test_citizen_work.py`.
  - Ancient and Medieval workers use the shoulder chop and double cut in `blender/woodcutting.py`. The leading hand slides down the handle as the head accelerates. Both clips start at contact. The client plays three 16-frame swings and one 24-frame double cut at 12.5 fps, with a different starting point per worker. The second bite is ten frames after the first. Run `blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/check_woodcutting.py` to check grip, foot placement and blade contact on all six rigs.
  - `mine` brings a pickaxe down overhead, rock chips bursting where it lands; `sow` throws seed from a bag on the hip in wide sweeps; `reap` mows with a scythe, chaff flying off the blade. The client picks by the workplace's resource, and on a farm by its season (`presentation::work_anim`).
  - Each tool is its own object on a path of its own (`woodcutting.stroke`, `_mine_at`, `_sow_at`, `_reap_at`), and the hands follow it by IK; the props and the bits thrown (`_specks`) are parented to the citizen, so they turn with them, and show only in their own animation (`Citizen.kits`).
  - Citizen idle uses 12 poses per second. Work loops other than the double cut use 18 poses at the original duration. Aim each grip at the centre of the closed hand. `Citizen._work_arm` accounts for the distance from wrist to palm when it bends the elbow.
- **Soldiers** use the foot solver during a jog. Early infantry attack with planted feet and 18 poses at 27 fps. Each thrust or cut lasts two thirds of a second. Wide thrusts pack into nine columns, overhead cuts and raised pikes into twelve. Riders share a ground-space trot solver with the shorter-striding chariot team. The two legs of a diagonal pair support the moving body together. The solver accounts for body pitch before bending the leg at the knee or hock.
- **The heavy warship** (`blender/galleon.py`, `Galleon`), one look for every culture: a three-masted galleon broader and taller than the war galley it outranks, with a high two-tier stern castle following the hull's lines (side windows, a lit stern gallery, gilt rails, three lanterns), a forecastle and beakhead under a long raked bowsprit, team courses under canvas topsails on the fore and main masts, a team lateen on the mizzen, a team rubbing strake and gilt-framed team panels along the waist, a pennant at every masthead and the team ensign. It has the warship's `idle` (sails slack) and `sail` (sails full, pitching, a wake), and the warship's settings in `post.py` with a wider ring. Its era looks are each a bigger ship than that era's warship:
  - Antiquity (`blender/ancient_navy.py`: `WarGalley`, built on the trireme's rig): a beamy ochre-red galley with two banks of long oars, a covered fighting deck behind a bulwark of team panels and shields, a tall fighting tower forward and a lower one aft, a big team mainsail and a small foresail on a foremast raked over the bow, a bronze ram and volute, and a tall stern fan over a team canopy.
  - Industrial (`blender/industrial_navy.py`: `Dreadnought`, on the ironclad's hull, wake, flags and smoke): a grey steel battleship with three big turret houses (the second raised over the first) with team roof bands, a stepped bridge and conning tower, a tall tripod mast with a spotting top, two broad funnels with team bands, smoking, and boats amidships.
  - Modern (`blender/modern_navy.py`: `Battleship`, a subclass of the destroyer): its hull 3 tiles long and half again as broad, three of its gun houses scaled up, a five-level tower bridge under a tall mast with the turning radar, one broad funnel, and a team landing circle on the quarterdeck.
  - None of them details its guns: the turret houses carry plain short barrels.
- **Siege engines** (`blender/siege.py`, `blender/ancient_engines.py`). The Catapult (`catapult_ancient`) throws from a bucket, the Onager (`trebuchet_ancient`) from a sling and the Trebuchet (`trebuchet`) from a longer sling driven by a counterweight. Their 24-pose attacks occupy two rows of 12 cells per heading. The client starts the loaded arm on a confirmed strike, plays frames 0–7 at 32 fps, then plays frames 8–23 at 16 fps through recoil and winding. The first empty pose is frame 8. Measure the hidden stone there, including the chassis kick and model scale, to set the launch position and radius in `client/src/presentation/siege.rs`. Run `blender -b -t 2 --factory-startup --python-exit-code 1 -P tools/art/blender/test_siege.py` to check all eight headings. The last frame and the first are both wound back and loaded. The plain `catapult` sheet belongs to the Bombard.
- **Markets** (`models.market`, `market_mediterranean`, `market_asian`), 3 × 3 like the library: a timber-framed market hall, its jettied upper floor over an open ground floor of posts, with team shutters and flag, three stalls under striped team awnings and a well in the square; an agora, a two-storey stoa with a team frieze and banners behind stalls under team cloth awnings, a fountain and amphorae; a market street, a merchant's house hung with team noren behind stalls under small curved roofs with team eaves, red lanterns strung between them.
- **The caravan** (`blender/caravan.py`), one look for every culture: a `Mule` in harness pulling a two-wheeled cart loaded under a roped team cloth, with a `Trader` (the citizen's rig, team scarf and hat band) on the bench holding the reins. It has `idle`, `walk` and `row` (the trader rows his boat with a team bale; mule and cart are left out), and never fights. The mule trots in diagonal pairs, each hoof placed where it should be so it stays planted while it carries weight, and the wheels roll half a turn a cycle; that is timed to the walk's frame rate, so `caravan.WALK_FPS` must equal the walk fps in `post.UNIT_CFG`. Its sheets are too wide for 2048 px at full density and are shrunk, like the cavalry's.
  - In the Industrial era it is a motor lorry (`blender/industrial_trade.py`: `Lorry`), and in the Modern era a cab-over box truck (`blender/modern_trade.py`: `Truck`), each at the scale of its era's other vehicles. Team colour is the lorry's tarpaulin, pennant and driver's neckerchief, and the truck's box panels and cab stripe. Their wheels cover half a turn in twelve poses. Each pose advances 15 degrees, less than half the 36 degrees between spokes or nuts. Two opposing dust marks stand out when frames are skipped. Across water the lorry rides a timber barge with a little steam engine (`_Barge`), the truck the tank's pontoon ferry (`modern_vehicles._Ferry`), so both have wider bounds (`UNIT_BOUNDS`).
- **Crossings** use 18 poses over 0.8 seconds. Scouts, foot soldiers and dismounted riders share the citizen's grip. Run `blender -b -t 2 --factory-startup --python-exit-code 1 -P tools/art/blender/test_rowing.py` to check both hands, the recovery stroke and the loop seam.
- **Siege engines afloat** share a cargo ship through the Industrial era (`blender/transport.py`). Its sail has an 18-pose, one-second cycle. Render `afloat` and run `post.py <raw> --only afloat` to update those six looks. Packing just an early land rig keeps the current ship. Each Modern gun (`catapult_modern`, `trebuchet_modern`, `catapult_type63`, `trebuchet_k9`) has its own `row` clip on the tank's powered ferry. Render and pack the unit to update its ferry. The deck carries the gun through 18 poses in 0.8 seconds. The wash stays at water level.
- **Fishing boats** haul their catch in 18 poses over 1.6 seconds. The drifter's floats travel one space per loop. Keep the entire net inside one heading cell. Check the rig, the cargo ship and the loaded ferries with `blender -b -t 2 --factory-startup --python-exit-code 1 -P tools/art/blender/test_water_clips.py`.
- **The merchant** wears a pack with a rolled rug, chest and kettle. The early eras use `blender/medieval_people.py` and the pack from `blender/merchant.py`. One two-step walk covers 1.68 tiles. The staff stays in the hand during travel and is hidden when rowing. The boat leaves the stern clear for the pack. Deployed beside a rare site he is the static sprite `merchant_camp` (`merchant.camp`, about a tile across, no people): an awning striped in team colour and canvas with a scalloped team valance on four poles, over a trestle counter of cloth, jars, scales and a coin chest, crates behind, a rug of spice baskets in front, his team bales roped beside it and a team pennant.
  - In the Industrial era he is a pedlar (`blender/industrial_merchant.py`: `Pedlar`): a bowler with a team band, mutton chops, a check frock coat over a waistcoat and watch chain, a team necktie, a crooked cane for the staff, and on his frame two sample trunks and a hatbox under a roped team oilcloth, an umbrella strapped up its side and a hurricane lamp swinging from it. His camp (`merchant_camp_industrial`) is a timber kiosk in team colour under a corrugated-iron lean-to, with a team signboard and shutter over a counter of scales, jars and tins, crates, a barrel, sacks, a sack truck and a gas lamp.
  - In the Modern era he is a trader (`blender/modern_merchant.py`: `Trader`): a team cap, a puffer vest over a hoodie, jeans and trainers, a trekking pole with a team band, and a big team rucksack on an aluminium frame with taped boxes bungeed on top and a rolled mat. His camp (`merchant_camp_modern`) is a shipping container in team colour opened into a shop, its shutter rolled up over a lit counter and shelves under a team-valanced awning, a solar panel, dish and antenna on its roof, shrink-wrapped pallets, a generator, an A-board and a table under a team parasol.
  - The two later rigs use `industrial_merchant._Laden` and the older, clock-driven `merchant.Merchant` motion.
- **Walls** (`blender/walls.py`, listed in its `SPRITES`), one look for every culture: dressed grey stone in courses with a little moss, which the game puts together a tile at a time from five pieces. `wall_post` (a squat crenellated pillar 0.55 across with a small team pennant) and the gatehouse `gate_x`/`gate_z` are anchored at a wall tile's centre; `wall_span_x`/`wall_span_z` (curtain wall 0.4 thick with an arrow slit and a merlon each side, a little lower than the posts) at the midpoint between two neighbouring tiles' centres. Drawn far to near by their anchors' x + z like everything else, the pieces meet without gaps in runs, corners and T-junctions: a span reaches right to the face of the piece at its +x (+z) end, which it is drawn over, and tucks a little under the one at its −x (−z) end, which is drawn over it, and nothing of a post or gate within the span's thickness reaches further than the post's half-width (`walls.POST_HALF`), so the gate keeps the post's width where the spans meet it. Its towers stand out in front, toward −z for `gate_x` and −x for `gate_z` (the `_z` pieces mirror the `_x` ones across x = z), around an arched passage with the doors folded back open, a raised portcullis and a team banner over the arch. A span's shadow pass leaves out the ground the next piece hides (`walls._shadow_cut`), so its baked shadow never darkens that piece's faces. The `wall` and `gate` portraits are a short run, and the gate with wall either side.
  - In the Industrial era (`blender/industrial_walls.py`) the pieces are red brick on a stone plinth with long-and-short stone quoins: a post with a stone cornice, a pyramid capstone, a lit gas lamp and a team pennant; a span with rifle loopholes under a stone coping and spear-topped railings; a gatehouse with a stone-dressed round arch, wrought-iron gates folded back against its towers, gas lamps, a team banner and a team roundel in its pediment.
  - In the Modern era (`blender/modern_walls.py`) they are mid-grey concrete: a post with a solid team band under a thin cap slab and a floodlight mast; a span of precast panels with dark seams under a capping beam, with razor wire coiled along the top; a checkpoint gate between two blockhouses with slit windows and team bands, a team sign over a square passage, a raised boom barrier striped team and white, bollards and a team flag (`LOOK_BOUNDS` gives its gate a little more room in front for the barrier).
  - Both keep `walls.py`'s joining geometry (`POST_HALF`, the spans' ends, the gate's plan, `_shadow_cut`), so a wall joins the same way in every era, even with pieces of two eras side by side.
- **Terrain** uses one seamless square texture per layer and biome, repeated every 12 tiles. The land shader combines these textures with world-space variation. All climates share the same linear wave texture.
  - `post.snow_ground` packs drift relief, snow cover and grain into the red, green and blue channels of `grass_winter.png`. The texture is sRGB encoded for the land sampler. Pack it losslessly for the web so that the channels stay independent. The shader sets the melt line in world space and colours the exposed ground.
  - On winter and temperate grass, `GroundCover` supplies tree and rock proximity in the red and blue vertex channels. Green holds brightness and alpha blends climates. This tints the forest floor and the foot of each ridge without extra draw calls.
  - The coast field softens the edges between grass, sand and water.
  - Water shifts from colder hues in winter to turquoise in the desert. `post.water_texture` bakes a periodic field of wave slopes in RG, refracted light in B and foam density in A. Keep all four channels linear and lossless. The alpha channel holds data even where a viewer shows transparency. The water shader crosses two moving samples of this field over a fixed seabed.
- **Shore details** come from `python3 tools/art/blender/tideline.py`. This standalone Blender bake writes `sprites/doodads/shore.png`. Rows follow `shared::Biome` order. The eight columns in each row hold three rock clusters, two shingle patches and three reed beds. Each cell covers 48 × 36 world pixels at triple density. Keep the anchor at (24, 12) from the bottom left and leave the transparent margins clear.
- **Ground details** (`blender/doodads.py`, listed in its `DOODADS`): small, low things the game scatters over the land so it doesn't look empty between buildings, eight per biome. Placement keeps inland details at least three tiles apart across chunk and biome boundaries. Shore details have their own placement rules. Temperate land has a cluster of pebbles, a mossy stone, a lush tuft and a taller clump of grass gone to seed, wildflowers, fallen twigs, a fern and a ring of mushrooms; the desert has warm pebbles, a sandstone slab, a dry scrub, a tuft of straw-coloured grass, a patch of cracked mud plates, bleached bones, a succulent and a wind-worn rock; winter has snow-capped stones, frost-pale grass in a little snow, twigs and a fallen branch under snow, a drift, icy pebbles, a dead bush and a snowy rock. The game draws them flat on the ground, under roads, fields, buildings and units, without depth sorting, so each stays within about 0.6 of a tile across and a quarter of a tile tall (tufts a little more): builders model them at about their real size and `doodads.build` scales each one to its `across` and `top`. They have no team colour and no ground pad, since they sit straight on the terrain texture. Their colours are kept close to the terrain's and not much darker: the sun, the sky fill and AgX tone mapping lift colours a long way, so their albedos are much darker than they look. Snow under them fades out at its foot (`doodads._soft_snow`) so it melts into the terrain's own snow. They get the land sprites' cast shadow, at three quarters of its strength and softened a little (`post.DOODAD_SHADOW`). `post.py` packs each biome's details into one atlas (`sprites/doodads/doodads_<biome>.png`, at 2 texture pixels per world pixel like the rare sites), each item bled on its own with transparent pixels round it, and lists them in `art.roe` under `doodads` with the atlas's `size`, each item's `rect` (texture pixels from the atlas's top left) and `anchor` (its ground origin, from the left and bottom of its rect). The game picks them by index, so new ones go at the end of a biome's list.
- **Portraits** use a perspective camera over a sky with a light vignette. The medieval Asian citizen uses the same face and hat on the map and in the portrait.
- **Wonders** (`blender/wonders.py`): seven 6 × 6 tile buildings with one look for every culture, in the player's colour on banners, flags and trim: the Hanging Gardens (three terraces of brick and arcades, overflowing with palms, cypresses, olives and hedges, a waterfall down the front and a pavilion on top), the Great Library (a marble temple ringed by columns on a stepped platform), the Colossus (a bronze figure with a crown of rays holding a torch high, `wonders._statue`, on a pedestal over a quay), the Great Pyramid (stepped limestone courses under a gilded capstone, with obelisks and a valley temple), the Terracotta Army (rows of clay soldiers in earth trenches before a gate hall), the Great Wall (a crenellated wall turning a corner, with watchtowers and a gatehouse) and the Hagia Sophia (a ribbed dome on a ring of windows, half domes and four minarets). They are listed in `render_all.WONDERS`, outside the culture loop, and go up inside `scaffold_6`. Being the biggest sprites, and loaded for every match, they are kept at 2 texture pixels per world pixel instead of 3 (`post.SPRITE_DENSITY`, written as the sprite's own `density` in `art.roe`).
- **The Industrial and Modern eras** share most building designs. Cities, temples, markets, libraries and universities keep their regional architecture. Flags, banners, doors, awnings, signs and painted bands carry team colour.
  - **Industrial** (about 1850–1910): buildings in brick with pale stone dressings under slate, cast iron and glass (`industrial.py`, `industrial_civic.py`, `industrial_works.py`, `industrial_military.py`); the Fusilier, Rifleman and Explorer (`industrial_units.py`), the Cuirassier and Dragoon (`industrial_mounted.py`), the field gun, siege cannon and ironclad (`industrial_engines.py`), and a citizen in a flat cap and waistcoat working with period tools: a bow saw, a sledge and drill steel, a seed fiddle, a cradled scythe (`industrial_citizen.py`).
  - **Modern** (about 1940 to today): concrete, steel and glass under flat roofs (`modern.py`, `modern_civic.py`, `modern_works.py`, `modern_military.py`); the infantryman, machine gunner and commando (`modern_units.py`), the tank, armoured car, towed gun and self-propelled howitzer (`modern_vehicles.py`; on water the tank and guns ride pontoon ferries and the car swims), the destroyer (`modern_navy.py`), and a citizen in a hard hat and hi-vis vest with power tools: a chainsaw, a jackhammer, a circular saw, a nail gun, a seed spreader, a brush cutter (`modern_citizen.py`).
  - **Era citizens** keep every animation's name, so the game picks their work as it does a plain citizen's; only the tools and poses change.
  - **The Armoured Car, Turtle Ship, Churruca and Yamato** fire in 16 poses at 24 fps. The car and the two modern ships fire on frames 0 and 2. Check the recoil and recovery with `blender -b -t 2 --factory-startup --python-exit-code 1 -P tools/art/blender/test_vehicle_attacks.py`.
  - **Guns** fire on frame 0 of `attack` (a baked muzzle flash, then smoke and recoil), because the game plays one attack per blow and launches the bullet or shell then, and holds the last frame, which is the ready pose.
  - **Soldier attacks** in these two eras use 18 poses at 27 fps. Bayonets and the Evzone’s butt strike make contact on frame 9. The Chu Ko Nu releases on frame 0 and feeds the next bolt on frame 10. The Machine Gunner flashes on frames 0, 2 and 5, the Legion Gunner on 0, 5 and 9. Both bursts represent one confirmed strike. The rifleman and gunners start their kneeling falls from the last aim pose, so rebake the matching `falls.py` entries whenever that pose changes. Check all three sets with `blender -b -t 3 --factory-startup --python-exit-code 1 -P tools/art/blender/test_industrial_attacks.py` and the adjacent `test_modern_attacks.py` and `test_signature_attacks.py`.
  - **Farms** stay knee-high everywhere but the front corner: the game draws a farm under everything standing, so anything tall at its back would be drawn under the units behind it.
  - **Smoke, dust and wakes** widen the attack and sail frames, so the guns' and ships' sheets are shrunk to fit 2048 px.
- **Leader portraits** use [painted portraits](#painted-leader-portraits) where available. The other leaders use the busts in `blender/leaders.py`. The game draws the circular crop and gold rim.

## Building damage and collapse

Run `python3 tools/art/destruction/bake.py` to rebuild `client/assets/sprites/destruction.png`. The first four rows of 256-pixel cells hold the collapse cloud. The next four rows of 128-pixel cells hold two matching smoke and flame loops. The final row has four 512-pixel masonry and timber rubble variations.

The client chooses ignition points from opaque patches of the actual building and fractures the textured surface into rigid sections at runtime. If the atlas layout changes, update `client/src/presentation/destruction.rs` too.

## Team colours

Parts that should take the player's colour (tunics, banners, shutters, hat bands) use the `team=True` material. Blender renders a second mask pass where those parts are white. `post.py` writes two layers: `*_base.png`, with those parts painted a neutral grey, and `*_team.png`, their shading as grey (divided by `TEAM_SHADE_MAX`) where the mask is. The client draws the team layer over the base, tinted with the player's colour, so any colour works. Citizen sheets also get `*_silhouette.png` (a light cut-out with a dark rim), drawn over buildings and trees when a citizen is behind one. The landing page can't compose layers, so `SHOWCASE_PORTRAITS` also get a ready-coloured `*_showcase.png`.

## Adding or replacing a model

The models in `blender/models.py` are procedural placeholders built from primitives. To add an asset:

1. Write a builder that places it at the origin, standing on Z = 0. Mark team-coloured materials with `team=True`.
2. Add it to `STATIC` in `render_all.py` with world bounds that contain it, and to `ASSETS_CFG` in `post.py` (output folder and ground radius; the other two numbers are unused since the paint filter went).
3. Map the entity type to its sprite name in `client/src/render/art.rs` (`ArtAssets::for_entity`).
4. For a HUD portrait, add it to `PORTRAITS` in `render_all.py` (look-at target, framed size, camera elevation) and map it in `ArtAssets::portrait`.

Unit sheets are one PNG per animation and layer (`citizen_walk_base.png`), normally a row per direction. For long clips, `columns` wraps the same sequence across rows. The axe packs 40 frames for each of eight directions into 16 columns and 20 rows. Each animation is cropped to its own bounds, so `art.roe` gives every animation its own `frame` and `anchor`; clips with extra headings or wrapped rows can set their own density to fit within 2048 px without shrinking the others. The game loads them for drawing only (no copy kept in main memory), and a culture's citizens and buildings only while a match has a player of that culture, since every pixel of every sheet sits in texture memory: keep frames tight and animations few.

Animated units other than citizens (boats, the scout, the soldiers) go in `UNITS` in `render_all.py` (rig, animations, bounds, scale) and `UNIT_CFG` in `post.py`; they get the citizen's sheet layout and are listed under `units` in `art.roe`. The scout is the citizen's rig in other clothes (`models.Scout`), with one look for every culture and the citizen's bounds, scale, shadow and ring. The soldiers (`army.py`) work the same way, with an `attack` animation (one loop is one strike) besides `idle`, `walk` and `row` (earlier siege engines borrow `row` from the cargo ship, and the caravan has no `attack`); the mounted ones get wider bounds and a larger shadow and ring. A spear's, a bow's or a horse's long cast shadow can make a soldier's sheet too big, and then all of that unit's animations are shrunk together and carry their own `density`. A rig needs a `root` empty, `face(direction)` and `pose(anim, t)`. Re-render only them with `-- target/art/raw units`. Scholars have only portraits: they stay inside their university, so nothing draws them on the map.

The dockyard stands with water along one side, so it is built with the water toward +X and rendered turned four ways (`DOCK_TURNS`), named by where the water is: `dockyard_px`, `_pz` (Blender +Y), `_nx`, `_nz`, each with the culture suffix after it. Every side of it can face the camera, so it carries detail all round. Ground and water are left to the game: only the land part gets a dirt patch, and piles stop at the water line.

### Aircraft

`blender/aircraft.py` has the Biplane and the Fighter-Bomber, one plane each. Their sheets hold poses, not steps in time, because the game picks the frame itself (`client/src/aircraft.rs`). Every sheet has eight rows of headings, and along a row the plane turns on toward the next row's:

| Clip | Along a row |
|---|---|
| `fly` | level, 4 headings |
| `left`, `right` | leaning into a turn, 4 headings at 16 degrees and then 4 at 32 |
| `spin` | coming down out of control, 2 headings |
| `idle` | parked, with its shadow, 2 headings |
| `wreck` | what is left on the ground, 1 heading |

`STEPS` and `BANKS` there are the same as in the game's code, and a test compares them with `art.roe`. In the air the anchor is the plane's middle, on the ground it is the ground point. The shadow of a plane in the air is a picture of its own (`sprites/aircraft/<name>_shadow.png`): its shape from above, nose to the right, which the game lays on the ground under it. Nothing in the air has a silhouette or a shadow in its sheet.

```sh
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/render_all.py \
  -- target/aircraft squadron_industrial squadron_modern portrait:squadron_industrial portrait:squadron_modern
python3 tools/art/post.py target/aircraft --only squadron_industrial squadron_modern portrait:squadron_industrial portrait:squadron_modern
```

The airfield and the anti-air gun are in `blender/industrial_air.py` and `blender/modern_air.py`, built on the late quarters' lot (`quarter_late.Lot`) from the same materials. They look alike in every culture. The windsocks, the Modern tower's aerial and the gun on its mount move: see "Building activity". The airfield is rendered with empty stands; the game puts a parked plane on one for each squadron at home. So keep `STANDS` in `industrial_air.py` and in `client/src/aircraft.rs` the same, and nothing tall in front of them. The portraits show the airfield with its stands full.

New leaders need an entry in `LEADERS` in `blender/leaders.py`. `cargo test -p client` fails if any leader in the empire data has no portrait. Re-render just the leaders with `-- target/art/raw leaders`.

To use a hand-made or AI-generated model instead (e.g. a GLB from Tripo or Meshy), import it inside its builder with `bpy.ops.import_scene.gltf(filepath=...)`, scale it to tile units, and assign the `team` material to the cloth parts. Animated units need their animation driven per frame, as `Citizen.pose` does now.

### Painted leader portraits

Keep the original paintings outside the game. Export an opaque sRGB square to `tools/art/leader_portraits/leader_<id>.png` at 192 × 192 pixels, with the face inside the inscribed circle. Check it at 72 px in setup and 26 px in the compact HUD. Keep the background and leave out the frame.

For example, from the repository root, rebuild one leader with

```sh
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/render_all.py -- target/art/raw portrait:leader_augustus
python3 tools/art/post.py target/art/raw --only portrait:leader_augustus
```

Blender skips that bust and the packer copies the painting unchanged to `client/assets/sprites/portraits/`, even when packing an older raw render. Commit both files. They share one Git blob and only the client copy ships. The game, wiki and homepage all use that path. To restore a bust, remove the painting from `tools/art/leader_portraits/` and run both commands again.

## Licensing

The [Blender scripts and their shared postprocessor](blender/README.md) use
GPL-3.0-or-later. The original rendered game assets use CC BY-NC 4.0.
See the [licensing guide](../../LICENSING.md) for attribution, other tools
and Cinzel's separate font license. If you add third-party or AI-generated
material, record its source, terms and any required credits. Keep the tool,
plan and prompt for AI-generated models or textures for store disclosures.
