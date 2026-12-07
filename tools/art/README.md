# Art pipeline

The game's world art is rendered from 3D and baked to 2D sprites. Buildings, resource nodes and citizens are 3D models. Blender renders them from the game's fixed isometric camera, with the sun's shadows caught on a ground plane, then a Python pass adds the shadows and team colours and packs them for Bevy. Terrain textures are generated in the Python pass.

Rendering everything from one camera with one set of lights keeps perspective and lighting consistent between buildings and units, and the game only ever draws sprites and a few terrain meshes, which keeps the WebGL2 build light.

The same pass also renders the HUD portraits: close-ups of each unit, building and resource from the game camera's side, on a painted sky.

## Requirements

- Blender 5.x (`brew install --cask blender`). It runs headless; Eevee works on a Mac's built-in GPU.
- Python 3 with `numpy` and `Pillow`.

## Run it

From the repo root:

```bash
# 1. Render raw supersampled images and team masks (about 1 minute).
/Applications/Blender.app/Contents/MacOS/Blender -b --factory-startup \
  -P tools/art/blender/render_all.py -- target/art/raw

# 2. Shadows, team colours, packing and terrain textures.
python3 tools/art/post.py target/art/raw

# 3. Optional: compose a test scene without starting the game.
python3 tools/art/preview.py   # writes target/art/preview_scene.png
```

To re-render only some assets, list them after the output folder, e.g. `-- target/art/raw town_center tree_0`, or `-- target/art/raw portraits` for just the portraits. `portrait:<name>` renders a single portrait, e.g. `-- target/art/raw granary portrait:granary`. A plain `post.py` run rebuilds everything from the raw folder, which then needs every render (it takes half an hour and several gigabytes). To process only what you re-rendered, name it: `python3 tools/art/post.py target/art/raw --only granary granary_asian portrait:granary` (a unit by its sheet key, e.g. `catapult`). That writes only those images and replaces or adds only their lines in `art.roe`, so it also works with a raw folder holding nothing but them.

**Eras.** The game has four eras (`techs.roe`), and art may have a look per era: the era's `art` key goes after the culture (`town_center_asian_industrial`, `barracks_modern`, `infantry_ancient`). Today's art is the Middle Ages' look, whose key is none. Anything without a look of its own in an era is drawn with the plain one, so an era's art can come one building at a time.

Each era's looks are built in modules of their own, listed under the era's key in `ERA_MODULES` in `render_all.py` (`industrial.py` for buildings, `industrial_units.py` for units). A module defines only what the era has:

- **Buildings:** a builder named for the building (`town_center`, a `farm(stage)`, a `dockyard` built with the water toward +X) is the look every culture shares in the era, rendered once as `town_center_industrial`; one with a culture's suffix (`town_center_asian`) is that culture's own (`town_center_asian_industrial`). The game draws a culture's own look first, then the era's shared one, then the culture's plain look. `TOPS` gives a taller look its height, and `PORTRAIT_FRAMING` its portrait's target and size.
- **Units:** `UNITS` maps a line's sheet (`infantry`) to the era's rig, rendered as `infantry_industrial` with the plain one's animations, bounds and portrait pose (`UNIT_BOUNDS` and `UNIT_ANIMS` where they differ). `Citizen` is the rig every culture's citizens wear in the era (`citizen_industrial`).
- **Materials:** an era's palette (`industrial.mats()`) names its materials its own way (`ind_brick`), because `kit.paint` keeps one material per name: asking for `brick` with other colours would return the old one.

Render and process era looks by name like any other: `-- target/art/raw town_center_industrial infantry_industrial portrait:town_center_industrial`, then `post.py target/art/raw --only town_center_industrial infantry_industrial citizen_industrial portrait:town_center_industrial`. `post.py` takes an era look's settings from its plain one (`asset_cfg`, `unit_cfg`), crops a farm's stages per culture and era, and writes era citizens under `citizens` by what their name adds (`industrial`).

Raw renders go to `target/art/` (ignored by git). The outputs that ship are committed:

- `client/assets/sprites/{buildings,resources,units,terrain,ui,portraits}/*.png`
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
| Facing | 8 directions, 0 = +x, counter-clockwise | `Citizen.face`, `presentation::direction_index` |
| Team colours | any: a `team` layer tinted at runtime (eight to choose from) | `post.team_layer`, `render::TEAM_RGB` |
| Water line | Z = 0; boats are modelled above it, and a holdout disc hides what dips below (oar blades, a sinking net) | `models.water_cut`, `kit.holdout` |

Materials from `kit.paint` carry a fine bump, and `kit.box` bevels its edges a little so they catch the light. Building helpers (tiled roofs, masonry, windows, doors, props) live in `kit.py` and the Buildings section of `models.py`.

Anchors in `art.roe` give the pixel where the model's ground origin lands, so the client places each sprite exactly on its sim position. Each sprite also has a `footprint`: the selection-ring width, derived from the ground radius in `post.ASSETS_CFG`. Make that radius cover anything baked onto the ground (like dirt patches), or the ring hides under the sprite. Everything that stands on the map shares one depth order (closer to the camera draws in front), so units walk behind buildings and trees correctly.

## The look

The art aims to look like photographs of models: real proportions, real materials and real shadows, without a paint filter.

- **Materials** (`kit.paint`) vary each colour gently with noise toward a darker tone and give it a fine bump, as weathering, grain and uneven dye do.
- **Shadows**: every land asset is rendered a third time over a white ground plane (`kit.shadow_ground`, `kit.render_shadow_to`). `post.cast_shadow` compares the plane with its unshaded brightness and lays the difference under the sprite as a soft, cool shadow, at most 0.45 opaque. That keeps it under the client's occlusion test, which wants alpha over 0.5. Things on the water (`render_all.NO_SHADOW`) cast none. Each sprite's own bounds, without its shadow, go in `art.roe` as `pick`, so clicks pick the building and not its shadow.
- **Ground pads** (`kit.fading_pad`): the trodden earth under a building covers its footprint and no further, softened just inside the walls, since the game runs a ring of road right up to them; the scree round a mountain's foot fades out raggedly into the terrain. The mask pass marks them in green (team colour stays white), and the shadow pass hides them, so the shadow beneath a pad's faded edge is still measured. A sprite's `pick` box leaves its pad out. The mask pass renders with the Standard view transform: tone mapping would turn its flat white into 0.81 and weaken team colour.
- **Farm fields** (`blender/fields.py`): furrowed soil and real crop geometry (wheat stalks and ears, rice hills and panicles, vines with leaf cards and grapes, an olive tree), in the five stages of a season (`fields.STAGES`). `farm` is the ripe field; the other stages add their name (`farm_sprouting_asian`). `post.py` crops every stage of a culture's farm to one shared frame (`frame_group`) so the game can swap them in place. Crops stay about knee-high: the game draws a field flat under the units standing in it.
- **Trees** (`blender/flora.py`): limbs under thousands of small leaf cards, alpha-cut into leaves, needles or palm leaflets, with per-card tint and snow on upward faces in winter. Three species per biome: oak, birch and spruce (temperate), snowy conifers (winter), date palm, acacia and a pair of palms (desert). A forest tile's sprite is a grove of two or three of them (`flora.grove`, `GROVES`): `tree_<n>`, `tree_<n>_winter`, `tree_<n>_desert`, the biggest at the back and smaller ones in front, so a forest closes into one canopy.
- **Mountains** (`blender/terra.py`): a peak is three tiles across (`terra.SCALE` stretches the layouts in `models`, drawn for two), taller than a town center; the same peak layouts as dense crags shaped by fractal noise and ridged gullies, under a rock material per biome: granite with snowy summits, snow-covered rock, or banded sandstone (`mountain_<n>`, `mountain_<n>_winter`, `mountain_<n>_desert`).
- **Citizens** (`models.Citizen`): seven and a half heads tall, on the same rig and clothing as the stockier `ToyCitizen` the scholar's portrait still uses, with knees and elbows: each shin hangs off a knee pivot and each forearm off an elbow pivot, posed by two-bone IK (`_leg_to`, `_arm_to`) or by angle.
  - The walk is a jog (`_jog`): each foot planted by IK while it is down, moving back at the ground's speed (`JOG_GROUND`, which assumes the client's `WALK_CYCLE_SPEED` and the walk's 8 frames at 12 fps), then kicked up and swung through, knee high, with a moment in the air between steps and the arms pumping, bent near a right angle.
  - Builders do one of two animations: `saw`, kneeling on one knee and sawing the end off a plank laid across two blocks, with sawdust falling from the cut; or `hammer`, standing at a trestle, the left hand on its plank, nailing it. The client picks one per builder and site (`presentation::builder_anim`).
  - Workers: `chop` swings an axe flat into a trunk from the right side, chips flying; `mine` brings a pickaxe down overhead, rock chips bursting where it lands; `sow` throws seed from a bag on the hip in wide sweeps; `reap` mows with a scythe, chaff flying off the blade. The client picks by the workplace's resource, and on a farm by its season (`presentation::work_anim`).
  - Each tool is its own object on a path of its own (`_chop_at`, `_mine_at`, `_sow_at`, `_reap_at`), and the hands follow it by IK; the props and the bits thrown (`_specks`) are parented to the citizen, so they turn with them, and show only in their own animation (`Citizen.kits`).
- **Soldiers** (`blender/army.py`): the citizen's rig with arms of their own (`army._Armed`): a pose says where each hand goes and `_ik` bends the arm to put it there, and the legs swing straight from the hip (`_unbend_knees` undoes the citizen's jog), and what they hold (spear, sword, shield, bow) is placed at the hand each frame. `Infantry` (quilted team coat over mail, steel cap with a team crest, round team shield, spear) and `Archer` (team tunic, felt cap, quiver, a bow whose limbs flex and whose string follows the drawing hand; the arrow on the string vanishes at the loose, because the game draws it in flight). The mounted units (`Mounted`: `Cavalry`, `MountedArcher`) seat a rider in the saddle of a `Horse`: a body of rounded parts on four two-jointed legs that trots with diagonal pairs together, with a team saddle cloth. Rowing, the rider sits in the citizen's boat and the horse is left out. The stables' horses are the same `Horse`, shrunk to the buildings' scale.
- **Siege engines** (`blender/siege.py`): wheeled timber engines with no crew, one look for every culture. `Catapult` throws from a bucket on an arm sprung from a rope skein, stopped by a padded team crossbar; `Trebuchet` swings a beam on an A-frame, with a team counterweight on the short end and a sling on the long one. Each has `idle` (wound back, loaded), `walk` (wheels turning a spoke a cycle) and `attack`: the first frame is mid-throw with the stone still in, the stone is gone by the second (the game draws it in flight), and the last frame is wound back with a new stone, which the game holds until the next shot. They don't row. The siege factories show them too: a finished engine in the yard and a bare frame on the stocks (`models._siege_engine`).
- **Markets** (`models.market`, `market_mediterranean`, `market_asian`), 3 × 3 like the library: a timber-framed market hall, its jettied upper floor over an open ground floor of posts, with team shutters and flag, three stalls under striped team awnings and a well in the square; an agora, a two-storey stoa with a team frieze and banners behind stalls under team cloth awnings, a fountain and amphorae; a market street, a merchant's house hung with team noren behind stalls under small curved roofs with team eaves, red lanterns strung between them.
- **The caravan** (`blender/caravan.py`), one look for every culture: a `Mule` in harness pulling a two-wheeled cart loaded under a roped team cloth, with a `Trader` (the citizen's rig, team scarf and hat band) on the bench holding the reins. It has `idle`, `walk` and `row` (the trader rows his boat with a team bale; mule and cart are left out), and never fights. The mule trots in diagonal pairs, each hoof placed where it should be so it stays planted while it carries weight, and the wheels roll half a turn a cycle; that is timed to the walk's frame rate, so `caravan.WALK_FPS` must equal the walk fps in `post.UNIT_CFG`. Its sheets are too wide for 2048 px at full density and are shrunk, like the cavalry's.
  - In the Industrial era it is a motor lorry (`blender/industrial_trade.py`: `Lorry`), and in the Modern era a cab-over box truck (`blender/modern_trade.py`: `Truck`), each at the scale of its era's other vehicles. Team colour is the lorry's tarpaulin, pennant and driver's neckerchief, and the truck's box panels and cab stripe. Their wheels turn once a cycle, which is the ground a cycle covers (`industrial_trade.WHEEL_R`), and have ten spokes or nuts, so each frame turns them a little past one and they seem to roll slowly forward. Across water the lorry rides a timber barge with a little steam engine (`_Barge`), the truck the tank's pontoon ferry (`modern_vehicles._Ferry`), so both have wider bounds (`UNIT_BOUNDS`).
- **The transport** (`blender/transport.py`), one look for every culture and era: a short, beamy merchant ship, told apart from the fishing boat and the galley by its shape. Its `RoundHull` has fuller ends and a flat transom, upright sides that bulge below the gunwale and thin walls round an open hold; over the stern a raised castle (a team band round it, a lantern and a team flag) with a stern rudder; a stout mast with a crow's nest and one big team square sail; beams across the hold, their ends through the planking, with a gangplank stowed on them, over crates, barrels, sacks, a team bale and two cart wheels; a bowsprit and an anchor. It never fights and carries no figures (those aboard are hidden). Like the warship it has `idle` (the sail brailed half up and slack) and `sail` (full, heeling, a wake), and its sheets are shrunk to fit 2048 px.
- **Terrain**: one seamless square texture per layer and biome (`grass`, `sand`, `water`, `grass_winter`, `sand_winter`, `grass_desert`, `sand_desert`): spectral noise and short grass-blade strokes mapped through natural palettes, snow lying patchily over winter grass, wind-rippled desert sand with dry scrub. Water has one near-white texture for every biome. The client maps the textures onto its terrain meshes in grid space, repeating every 12 tiles, and adds what they leave out on purpose:
  - broad light, dark and dry patches, as a tint that never repeats;
  - soft fades where sand meets grass and water, and between biomes;
  - water depth, as a colour from shallows to deep sea, colder in winter and more turquoise in the desert. The water moves: `client/assets/shaders/water.wgsl` drifts two copies of the ripple texture across each other, with glints where their crests meet.
- **Portraits**: rendered with a perspective camera over a sky, lightly vignetted. The citizen bust adds a face the map sprite doesn't need.
- **Wonders** (`blender/wonders.py`): seven 6 × 6 tile buildings with one look for every culture, in the player's colour on banners, flags and trim: the Hanging Gardens (three terraces of brick and arcades, overflowing with palms, cypresses, olives and hedges, a waterfall down the front and a pavilion on top), the Great Library (a marble temple ringed by columns on a stepped platform), the Colossus (a bronze figure with a crown of rays holding a torch high, `wonders._statue`, on a pedestal over a quay), the Great Pyramid (stepped limestone courses under a gilded capstone, with obelisks and a valley temple), the Terracotta Army (rows of clay soldiers in earth trenches before a gate hall), the Great Wall (a crenellated wall turning a corner, with watchtowers and a gatehouse) and the Hagia Sophia (a ribbed dome on a ring of windows, half domes and four minarets). They are listed in `render_all.WONDERS`, outside the culture loop, and go up inside `scaffold_6`. Being the biggest sprites, and loaded for every match, they are kept at 2 texture pixels per world pixel instead of 3 (`post.SPRITE_DENSITY`, written as the sprite's own `density` in `art.roe`).
- **The Industrial and Modern eras** have one look for every culture (see "Eras" above), with team colour on flags, banners, doors, awnings, signs and painted bands:
  - **Industrial** (about 1850–1910): buildings in brick with pale stone dressings under slate, cast iron and glass (`industrial.py`, `industrial_civic.py`, `industrial_works.py`, `industrial_military.py`); the Fusilier, Rifleman and Explorer (`industrial_units.py`), the Cuirassier and Dragoon (`industrial_mounted.py`), the field gun, siege cannon and ironclad (`industrial_engines.py`), and a citizen in a flat cap and waistcoat working with period tools: a bow saw, a sledge and drill steel, a seed fiddle, a cradled scythe (`industrial_citizen.py`).
  - **Modern** (about 1940 to today): concrete, steel and glass under flat roofs (`modern.py`, `modern_civic.py`, `modern_works.py`, `modern_military.py`); the infantryman, machine gunner and commando (`modern_units.py`), the tank, armoured car, towed gun and self-propelled howitzer (`modern_vehicles.py`; on water the tank rides a pontoon ferry and the car swims), the destroyer (`modern_navy.py`), and a citizen in a hard hat and hi-vis vest with power tools: a chainsaw, a jackhammer, a circular saw, a nail gun, a seed spreader, a brush cutter (`modern_citizen.py`).
  - **Era citizens** keep every animation's name, so the game picks their work as it does a plain citizen's; only the tools and poses change.
  - **Guns** fire on frame 0 of `attack` (a baked muzzle flash, then smoke and recoil), because the game plays one attack per blow and launches the bullet or shell then, and holds the last frame, which is the ready pose.
  - **Farms** stay knee-high everywhere but the front corner: the game draws a farm under everything standing, so anything tall at its back would be drawn under the units behind it.
  - **Smoke, dust and wakes** widen the attack and sail frames, so the guns' and ships' sheets are shrunk to fit 2048 px.
- **Leader portraits** (`blender/leaders.py`): one bust per leader in `assets/data/empires/*.roe`, dressed from a table of skin, hair, beard, clothing and period headwear. They are stylized game portraits, not likenesses. The HUD shows them clipped to a circle, so they're framed tight on the face.

## Team colours

Parts that should take the player's colour (tunics, banners, shutters, hat bands) use the `team=True` material. Blender renders a second mask pass where those parts are white. `post.py` writes two layers: `*_base.png`, with those parts painted a neutral grey, and `*_team.png`, their shading as grey (divided by `TEAM_SHADE_MAX`) where the mask is. The client draws the team layer over the base, tinted with the player's colour, so any colour works. Citizen sheets also get `*_silhouette.png` (a light cut-out with a dark rim), drawn over buildings and trees when a citizen is behind one. The landing page can't compose layers, so `SHOWCASE_PORTRAITS` also get a ready-coloured `*_showcase.png`.

## Adding or replacing a model

The models in `blender/models.py` are procedural placeholders built from primitives. To add an asset:

1. Write a builder that places it at the origin, standing on Z = 0. Mark team-coloured materials with `team=True`.
2. Add it to `STATIC` in `render_all.py` with world bounds that contain it, and to `ASSETS_CFG` in `post.py` (output folder and ground radius; the other two numbers are unused since the paint filter went).
3. Map the entity type to its sprite name in `client/src/render/art.rs` (`ArtAssets::for_entity`).
4. For a HUD portrait, add it to `PORTRAITS` in `render_all.py` (look-at target, framed size, camera elevation) and map it in `ArtAssets::portrait`.

Unit sheets are one PNG per animation and layer (`citizen_walk_base.png`), a row per direction. Each animation is cropped to its own bounds, so `art.roe` gives every animation its own `frame` and `anchor`; all of a unit's animations share one scale, shrunk together if any sheet would pass 2048 px. The game loads them for drawing only (no copy kept in main memory), and a culture's citizens and buildings only while a match has a player of that culture, since every pixel of every sheet sits in texture memory: keep frames tight and animations few.

Animated units other than citizens (boats, the scout, the soldiers) go in `UNITS` in `render_all.py` (rig, animations, bounds, scale) and `UNIT_CFG` in `post.py`; they get the citizen's sheet layout and are listed under `units` in `art.roe`. The scout is the citizen's rig in other clothes (`models.Scout`), with one look for every culture and the citizen's bounds, scale, shadow and ring. The soldiers (`army.py`) work the same way, with an `attack` animation (one loop is one strike) besides `idle`, `walk` and `row` (the siege engines in `siege.py` have no `row`, and the caravan in `caravan.py` neither `row` nor `attack`); the mounted ones get wider bounds and a larger shadow and ring. A spear's, a bow's or a horse's long cast shadow can make a soldier's sheet too big, and then all of that unit's animations are shrunk together and carry their own `density`. A rig needs a `root` empty, `face(direction)` and `pose(anim, t)`. Re-render only them with `-- target/art/raw units`. Scholars have only portraits: they stay inside their university, so nothing draws them on the map.

The dockyard stands with water along one side, so it is built with the water toward +X and rendered turned four ways (`DOCK_TURNS`), named by where the water is: `dockyard_px`, `_pz` (Blender +Y), `_nx`, `_nz`, each with the culture suffix after it. Every side of it can face the camera, so it carries detail all round. Ground and water are left to the game: only the land part gets a dirt patch, and piles stop at the water line.

New leaders need an entry in `LEADERS` in `blender/leaders.py`. `cargo test -p client` fails if any leader in the empire data has no portrait. Re-render just the leaders with `-- target/art/raw leaders`.

To use a hand-made or AI-generated model instead (e.g. a GLB from Tripo or Meshy), import it inside its builder with `bpy.ops.import_scene.gltf(filepath=...)`, scale it to tile units, and assign the `team` material to the cloth parts. Animated units need their animation driven per frame, as `Citizen.pose` does now.

## Licensing

Everything in this pipeline is generated by the scripts in this folder, with no third-party images or models. Cinzel (UI font) is SIL OFL; see `client/assets/fonts/Cinzel-OFL.txt`. If AI-generated models or textures are added later, record the tool, plan and prompt for each, because store pages (Steam, itch.io) require AI disclosure.
