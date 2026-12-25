# Lighting and occupied buildings

The day and night cycle is on by default, including for players with an older settings file. Its only input is the match tick and tick rate. Pausing stops the sun, replay seeks restore the same light and players joining late see the same time of day. Lighting has no effect on visibility rules, production, combat or the network protocol.

| Match time | Local light | Duration |
| --- | --- | --- |
| 0:00 to 7:00 | 07:30 to 16:30 | 7 minutes |
| 7:00 to 8:00 | Sunset to 19:30 | 1 minute |
| 8:00 to 9:00 | Night to 04:30 | 1 minute |
| 9:00 to 10:00 | Dawn to 07:30 | 1 minute |

Switch off **Day and night cycle** in Settings to stay at 16:48. Enabling it again rejoins the current match time. Turn off **Scenery and building effects** as well to skip the local lighting passes and colour grade. The interface and minimap stay independent of the world lighting.

## Native captures

The first row shows the same occupied courtyard at the start of the day and during sunset. The other scenes compare local light sources, the waterline and player markings. All are staged views rendered by the native client.

| Morning at 07:30 | Dusk at 18:42 |
| --- | --- |
| ![Asian courtyard in morning light](district-light/east-am.webp) | ![The same courtyard with lit paper screens](district-light/east-pm.webp) |
| **Ancient Mediterranean lecture court** | **Medieval European district** |
| ![Oil lamps by the stone arcade](district-light/ancient-med.webp) | ![Church windows and half-timbered houses after dark](district-light/europe.webp) |
| **Industrial city** | **Modern city** |
| ![Gaslight and lit factory windows](district-light/steam.webp) | ![Cool electric light at midnight](district-light/modern.webp) |
| **Mediterranean waterfront** | **Eight player colours at midnight** |
| ![Lantern reflection at the end of a pier](district-light/harbor.webp) | ![Citizens, scouts and cavalry in all eight colours](district-light/colors.webp) |

## Review in the client

Run `cargo run --locked -p client`. In native debug builds F6 hides the lighting or returns to the saved settings. F7 holds the clock one hour later. F8 runs or holds an accelerated 60-second day. F9 toggles lamps. These inspection controls leave saved preferences alone.

For repeatable native images, the existing debug capture command writes both a map shot and a closer view. Use a different output stem for each run.

```sh
ROE_SCENERY=1 cargo run --locked -p client -- --dev-capture courtyard /tmp/control.png 1280x800
ROE_SCENERY=1 ROE_HOUR=16.8 cargo run --locked -p client -- --dev-capture courtyard /tmp/afternoon.png 1280x800
ROE_SCENERY=1 ROE_HOUR=18.6 cargo run --locked -p client -- --dev-capture courtyard /tmp/dusk.png 1280x800
ROE_SCENERY=1 ROE_HOUR=18.6 ROE_NO_LAMPS=1 cargo run --locked -p client -- --dev-capture courtyard /tmp/unlit.png 1280x800
ROE_SCENERY=1 ROE_HOUR=12 cargo run --locked -p client -- --dev-capture army_afloat /tmp/harbor.png 1280x800
ROE_SCENERY=1 ROE_HOUR=18.6 cargo run --locked -p client -- --dev-capture waterfront /tmp/quay.png 1280x800
ROE_SCENERY=1 ROE_HOUR=21 cargo run --locked -p client -- --dev-capture team_colors /tmp/teams.png 1280x800
```

Hours are decimals. 16.8 means 16:48 and 18.6 means 18:36. Omit `ROE_HOUR` to capture the same layout with the lighting off.

- `courtyard` stages a medieval Asian district with a Large City and five occupied seats.
- `waterfront` puts a Mediterranean university with three readers, a library, market, temple and city above a west-facing dockyard on a fixed Islands shore. `army_afloat` still places the entire army at sea.
- `team_colors` lines up citizens, scouts and cavalry from all eight players. It writes far, normal and close views at 1.6, 1.0 and 0.46 camera scale.

These layouts use the existing native debug capture command. No separate demo, video recorder or benchmark harness ships with this branch.

## Art

Run these from the workspace root with Blender on the path. These scripts use the production meshes, projection and bench addresses. They write only to `client/assets/sunlight`.

```sh
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/sunlight.py -- client/assets/sunlight
blender -b --factory-startup --python-exit-code 1 -P tools/art/blender/readers.py -- client/assets/sunlight
cargo test --locked -p client render::sunlight
```

The light baker also accepts individual sprite keys after the output directory. It traces visible mesh surfaces and projects shadows onto the ground at seven angles. A separate overhead sample provides contact shading. Each building packs the surface above two sets of four ground channels. Trees need only the ground channels. Load these PNGs as linear RGBA8. Keep all four channels, even RGB where alpha is zero. The atlas crop includes the longest shadow and a three-texel gutter. Rebuild the client after changing the JSON registration files.

Only dockyards have a fourth row. A mirrored camera traces the pier from below. The shader breaks up this image with crossing waves, then the shoreline covers it. The waterline mesh on a moving boat carries the smoothed direction and speed of its displayed position in a mesh tag. A stop lets the foam subside. A discontinuity or loss of visibility clears the wake.

The reader sheets are colour textures. To bake one, pass `ancient`, `asian_ancient`, `mediterranean_ancient`, `european`, `asian`, `mediterranean`, `industrial` or `modern` after the output directory. Each sheet holds six seats and 288 poses in an 18 × 16 grid of 80 × 96 texels. Each person is positioned relative to the existing university anchor. The game keeps the original occupancy sprite until the matching sheet loads. Changing the number of occupied seats leaves the other readers on their own clocks.

Team masks, selection rings and occlusion silhouettes use a Bevy sprite material extension, and health bars have a material of their own. Both keep the original RGB blend and reduce map alpha by their visible coverage. Ordinary scenery and fog painted over them restore alpha. The final grade can then retain some of the original colour on player markings without brightening similarly coloured plaster or roof tiles. Lamps share this signal. The HUD is drawn separately.

## Scope and limits

- All 289 world building sprites have maps, including the three city sizes, 17 wonders, farm stages, scaffolds and 32 dockyard views. The other 18 maps cover trees and mountains in all three biomes. The catalog test checks the key set against `art.roe`. Flat deposits and rare sites receive the overall grade. Open fields and unlit structures can cast shadows without emitting light.
- Lights come from visible surfaces, including paper screens, windows, hanging lamps and furnaces. Modern electric lighting is steadier and cooler than firelight. The medieval Asian temple adds a small moving plume above its incense tripod. Trees use a lower resolution than buildings. The client shares materials by artwork and releases unused maps and reader sheets when occupants leave or styles change.
- The ground treatment covers temperate fields, snow, dry coastal soil, beaches and unsealed roads. The new date palms are regular tree assets. Their foliage comes from `flora.py`. Rebuild the tree sprites through the normal art pipeline and their shadows with the light baker after changing the geometry.
- The dockyard's decorative vessel remains part of its sprite. Moving hulls make short wakes, with no persistent trail or fluid simulation. The clock blends baked directions. Strong low sunlight can leave paired shadow edges, and some original highlights remain fixed.
- Use F6 on a fixed camera for a control when profiling dense forests or crowded cities. The cost depends on the visible sprite count and map resolution. Check WebGL2 separately from native.
